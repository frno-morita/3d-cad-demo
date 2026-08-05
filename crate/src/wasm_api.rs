//! The JavaScript-facing API.
//!
//! Exposes an `Aurora` handle rather than a fire-and-forget `start()`, so the UI
//! can drive the camera, resize the surface, and build geometry. Shared state
//! lives in an `Rc<RefCell<App>>` which the `requestAnimationFrame` closure and
//! every method both borrow.

use std::cell::RefCell;
use std::rc::Rc;

use glam::{Mat4, Vec2, Vec3};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlCanvasElement;

use crate::camera::{OrbitCamera, Projection, StandardView};
use crate::geometry::{extrude, primitives};
use crate::renderer::Renderer;
use crate::scene::Scene;

/// Default colour applied to new objects (a neutral architectural grey).
const DEFAULT_COLOR: [f32; 3] = [0.72, 0.73, 0.76];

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
        let callback: Rc<RefCell<Option<Closure<dyn FnMut()>>>> = Rc::new(RefCell::new(None));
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
    pub fn orbit(&self, delta_yaw: f32, delta_pitch: f32) {
        self.inner.borrow_mut().camera.orbit(delta_yaw, delta_pitch);
    }

    /// Pan the pivot. Deltas are fractions of the viewport height.
    pub fn pan(&self, dx: f32, dy: f32) {
        let mut app = self.inner.borrow_mut();
        let aspect = app.renderer.aspect();
        app.camera.pan(dx, dy, aspect);
    }

    /// Zoom; positive moves closer.
    pub fn zoom(&self, amount: f32) {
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
                app.camera.target = Vec3::ZERO;
                app.camera.distance = 25.0;
            }
        }
    }

    /// Add a box whose base sits at `(x, y, z)`; `height` rises along +Z.
    /// All arguments are metres. Returns the new object's id.
    #[wasm_bindgen(js_name = addBox)]
    pub fn add_box(
        &self,
        x: f32,
        y: f32,
        z: f32,
        width: f32,
        depth: f32,
        height: f32,
    ) -> Option<usize> {
        let mesh = primitives::box_solid(width, depth, height, DEFAULT_COLOR);
        self.place(mesh, "box", Vec3::new(x, y, z))
    }

    /// Extrude a footprint into a solid.
    ///
    /// `footprint` is a flat `[x0, y0, x1, y1, ...]` list of XY points in metres;
    /// winding does not matter. `height` extrudes along +Z from `base_z`.
    /// Returns the new object's id, or `None` if the input was degenerate.
    #[wasm_bindgen(js_name = addExtrusion)]
    pub fn add_extrusion(&self, footprint: &[f32], base_z: f32, height: f32) -> Option<usize> {
        if footprint.len() < 6 || footprint.len() % 2 != 0 {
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

        let mesh = extrude::extrude_polygon(&ring, base_z, height, DEFAULT_COLOR);
        self.place(mesh, "extrusion", Vec3::ZERO)
    }

    /// Add a regular prism (column) with its base at `(x, y, z)`.
    #[wasm_bindgen(js_name = addPrism)]
    pub fn add_prism(
        &self,
        x: f32,
        y: f32,
        z: f32,
        radius: f32,
        sides: u32,
        height: f32,
    ) -> Option<usize> {
        let mesh = primitives::prism(radius, sides, height, DEFAULT_COLOR);
        self.place(mesh, "prism", Vec3::new(x, y, z))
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
        translation: Vec3,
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
            Mat4::from_translation(translation),
            [1.0, 1.0, 1.0, 1.0],
        ))
    }
}

fn js_err(message: String) -> JsValue {
    JsValue::from_str(&message)
}
