//! The JavaScript-facing API.
//!
//! Exposes an `Aurora` handle rather than a fire-and-forget `start()`, so the UI
//! can drive the camera, resize the surface, and build geometry. Shared state
//! lives in an `Rc<RefCell<App>>` which the `requestAnimationFrame` closure and
//! every method both borrow.
//!
//! **Scalars crossing this boundary are `f64`.** A JavaScript `number` *is* an
//! f64, so the old `f32` parameters narrowed every coordinate on the way in and
//! bought nothing — TypeScript sees `number` either way, so widening them is
//! invisible to the chrome. Positions then reach the f64 camera and the f64
//! placement transform without a lossy hop.
//!
//! The one exception is `addExtrusion`'s footprint, which stays `&[f32]`
//! (`Float32Array` in TS). Widening it would change the generated TypeScript
//! type and break `state.svelte.ts:95`, a file this task does not own, and the
//! values feed `geometry::extrude`, which is f32 and slated for deletion at
//! `GATE` (D9). Recorded in `PLAN.md` as a seam for whoever rebuilds that path.

use std::cell::RefCell;
use std::rc::Rc;

use glam::{DMat4, DVec3, Vec2};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlCanvasElement;

use crate::camera::{OrbitCamera, Projection, StandardView};
use crate::geometry::{extrude, primitives};
use crate::renderer::Renderer;
use crate::scene::Scene;

/// Default colour applied to new objects (a neutral architectural grey).
const DEFAULT_COLOR: [f32; 3] = [0.72, 0.73, 0.76];

/// The `requestAnimationFrame` closure's own slot. It holds an `Rc` to this so
/// it can reschedule itself, which is what keeps it alive across frames.
type FrameCallback = Rc<RefCell<Option<Closure<dyn FnMut()>>>>;

struct App {
    renderer: Renderer,
    scene: Scene,
    camera: OrbitCamera,
    running: bool,
}

#[wasm_bindgen]
pub struct Aurora {
    inner: Rc<RefCell<App>>,
}

/// Create the renderer for `canvas`. Async because adapter and device requests
/// are promises; a plain function is used rather than an async constructor,
/// which `wasm_bindgen` handles awkwardly.
#[wasm_bindgen]
pub async fn create(canvas: HtmlCanvasElement) -> Result<Aurora, JsValue> {
    console_error_panic_hook::set_once();
    let _ = console_log::init_with_level(log::Level::Info);

    log::info!("aurora: initializing WebGPU renderer");

    let renderer = Renderer::new(canvas).await.map_err(js_err)?;
    let camera = OrbitCamera::default();

    Ok(Aurora {
        inner: Rc::new(RefCell::new(App {
            renderer,
            scene: Scene::new(),
            camera,
            running: false,
        })),
    })
}

#[wasm_bindgen]
impl Aurora {
    /// Begin the render loop. Subsequent calls are ignored.
    pub fn start(&self) -> Result<(), JsValue> {
        {
            let mut app = self.inner.borrow_mut();
            if app.running {
                return Ok(());
            }
            app.running = true;
        }

        let window = web_sys::window().ok_or_else(|| JsValue::from_str("no window"))?;
        let app = self.inner.clone();

        // The closure keeps itself alive by holding an `Rc` to its own slot.
        let callback: FrameCallback = Rc::new(RefCell::new(None));
        let scheduler = callback.clone();
        let win = window.clone();

        *scheduler.borrow_mut() = Some(Closure::new(move || {
            {
                let mut app = app.borrow_mut();
                let App {
                    renderer,
                    scene,
                    camera,
                    ..
                } = &mut *app;
                if let Err(err) = renderer.render(scene, camera) {
                    log::error!("aurora: render error: {err}");
                }
            }
            if let Some(cb) = callback.borrow().as_ref() {
                let _ = win.request_animation_frame(cb.as_ref().unchecked_ref());
            }
        }));

        window
            .request_animation_frame(
                scheduler
                    .borrow()
                    .as_ref()
                    .ok_or_else(|| JsValue::from_str("callback missing"))?
                    .as_ref()
                    .unchecked_ref(),
            )
            .map_err(|e| JsValue::from_str(&format!("requestAnimationFrame failed: {e:?}")))?;

        Ok(())
    }

    /// Match the render targets to a new canvas size, in device pixels.
    pub fn resize(&self, width: u32, height: u32) {
        self.inner.borrow_mut().renderer.resize(width, height);
    }

    /// Orbit the camera. Deltas are in radians.
    pub fn orbit(&self, delta_yaw: f64, delta_pitch: f64) {
        self.inner.borrow_mut().camera.orbit(delta_yaw, delta_pitch);
    }

    /// Pan the pivot. Deltas are fractions of the viewport height.
    pub fn pan(&self, dx: f64, dy: f64) {
        let mut app = self.inner.borrow_mut();
        let aspect = app.renderer.aspect();
        app.camera.pan(dx, dy, aspect);
    }

    /// Zoom; positive moves closer.
    pub fn zoom(&self, amount: f64) {
        self.inner.borrow_mut().camera.zoom(amount);
    }

    #[wasm_bindgen(js_name = setProjection)]
    pub fn set_projection(&self, projection: Projection) {
        self.inner.borrow_mut().camera.set_projection(projection);
    }

    #[wasm_bindgen(js_name = setStandardView)]
    pub fn set_standard_view(&self, view: StandardView) {
        self.inner.borrow_mut().camera.set_standard_view(view);
    }

    /// Frame the whole scene, or fall back to a sensible default when empty.
    #[wasm_bindgen(js_name = zoomToFit)]
    pub fn zoom_to_fit(&self) {
        let mut app = self.inner.borrow_mut();
        let aspect = app.renderer.aspect();
        match app.scene.bounds() {
            Some((min, max)) => app.camera.fit_bounds(min, max, aspect),
            None => {
                app.camera.target = DVec3::ZERO;
                app.camera.distance = 25.0;
            }
        }
    }

    /// Add a box whose base sits at `(x, y, z)`; `height` rises along +Z.
    /// All arguments are metres. Returns the new object's id.
    #[wasm_bindgen(js_name = addBox)]
    pub fn add_box(
        &self,
        x: f64,
        y: f64,
        z: f64,
        width: f64,
        depth: f64,
        height: f64,
    ) -> Option<usize> {
        // Position stays f64 all the way to the placement transform; the
        // dimensions narrow here because `geometry::primitives` builds f32 vertex
        // data. That asymmetry is invariant 2, not an oversight: where the object
        // is matters at site scale, how big its mesh is does not.
        let mesh = primitives::box_solid(width as f32, depth as f32, height as f32, DEFAULT_COLOR);
        self.place(mesh, "box", DVec3::new(x, y, z))
    }

    /// Extrude a footprint into a solid.
    ///
    /// `footprint` is a flat `[x0, y0, x1, y1, ...]` list of XY points in metres
    /// (a `Float32Array`; see the module note on why this one stays f32);
    /// winding does not matter. `height` extrudes along +Z from `base_z`.
    /// Returns the new object's id, or `None` if the input was degenerate.
    #[wasm_bindgen(js_name = addExtrusion)]
    pub fn add_extrusion(&self, footprint: &[f32], base_z: f64, height: f64) -> Option<usize> {
        if footprint.len() < 6 || !footprint.len().is_multiple_of(2) {
            log::warn!(
                "aurora: addExtrusion needs at least 3 XY pairs, got {} values",
                footprint.len()
            );
            return None;
        }
        let ring: Vec<Vec2> = footprint
            .chunks_exact(2)
            .map(|c| Vec2::new(c[0], c[1]))
            .collect();

        let mesh = extrude::extrude_polygon(&ring, base_z as f32, height as f32, DEFAULT_COLOR);
        self.place(mesh, "extrusion", DVec3::ZERO)
    }

    /// Add a regular prism (column) with its base at `(x, y, z)`.
    #[wasm_bindgen(js_name = addPrism)]
    pub fn add_prism(
        &self,
        x: f64,
        y: f64,
        z: f64,
        radius: f64,
        sides: u32,
        height: f64,
    ) -> Option<usize> {
        let mesh = primitives::prism(radius as f32, sides, height as f32, DEFAULT_COLOR);
        self.place(mesh, "prism", DVec3::new(x, y, z))
    }

    #[wasm_bindgen(js_name = clearObjects)]
    pub fn clear_objects(&self) {
        self.inner.borrow_mut().scene.clear_objects();
    }

    #[wasm_bindgen(js_name = objectCount)]
    pub fn object_count(&self) -> usize {
        self.inner.borrow().scene.objects.len()
    }

    /// Upload a mesh and place it at `translation`.
    fn place(
        &self,
        mesh: crate::geometry::MeshData,
        label: &str,
        translation: DVec3,
    ) -> Option<usize> {
        if mesh.is_empty() {
            log::warn!("aurora: refusing to add an empty {label} mesh");
            return None;
        }
        let mut app = self.inner.borrow_mut();
        let App {
            renderer, scene, ..
        } = &mut *app;
        let mesh_id = scene.add_mesh(&renderer.device, label, &mesh);
        Some(scene.add_object(
            mesh_id,
            DMat4::from_translation(translation),
            [1.0, 1.0, 1.0, 1.0],
        ))
    }
}

fn js_err(message: String) -> JsValue {
    JsValue::from_str(&message)
}
