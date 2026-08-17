//! The camera, as JavaScript drives it.
//!
//! Orbit, pan, zoom, the projection, the six standard views, the wireframe
//! toggle and Zoom Extents. Every one of them is a call *into* Rust that moves
//! the f64 [`OrbitCamera`] and returns: nothing here crosses the boundary per
//! frame (invariant 6), because the render loop in
//! [`app`](super::app) reads the camera the next time it draws.
//!
//! **The camera is f64 and the exports are f64** — a JavaScript `number` is an
//! f64, so narrowing at the door would quantise an orbit at site scale and buy
//! nothing (`D30`).
//!
//! [`Aurora::zoom_to_fit`] is the one export here that reads geometry rather
//! than only the camera, and it is a *view* operation: it frames what the
//! document holds without touching it. `2.4` widened what "what the document
//! holds" means — meshes and curves both — so the framing cannot leave a drawn
//! line off screen with no way to find it.

use glam::DVec3;
use wasm_bindgen::prelude::*;

use crate::scene::{ObjectId, SceneExt};

use super::app::{App, Aurora};
use super::mirrors::{Projection, StandardView};

impl App {
    /// Frame everything the document can show — meshes and drawn curves — or
    /// fall back to a sensible default when there is nothing at all.
    ///
    /// On [`App`] rather than only on [`Aurora`] because it has two callers now:
    /// the exported [`Aurora::zoom_to_fit`] and the `ZoomExtents` command. A
    /// command that re-derived the camera itself would be a second copy of the
    /// render-space-to-model-space widening below, which is exactly the class of
    /// duplication that shows up as "the button and the command disagree".
    pub(super) fn zoom_to_fit(&mut self) {
        let aspect = self.renderer.aspect();
        // `Scene::bounds` measures what is on the GPU, so it is in **render**
        // space, while the camera lives in model space. Widening back through the
        // origin is the whole of the difference; skipping it would aim the camera
        // one offset away from the model and look, from inside the viewport,
        // exactly like an empty scene. It happens HERE, before the union below,
        // because the curves' box has never been through the origin subtraction —
        // unioning across the two spaces would frame that same one-offset-away
        // nowhere for every far-from-origin document.
        let origin = self.meshes.origin();
        let meshes = self
            .scene
            .bounds()
            .map(|(min, max)| (origin.to_model(min), origin.to_model(max)));
        // The curves' box, straight from the document and already model space
        // (`2.4`): a drawn curve is not in the scene — the scene mirrors meshes
        // (`2.3`) and [`App::draw_curves`] reads the document every frame — so
        // before this union a curves-only document took the empty arm below,
        // and an outlying curve stayed off screen with nothing able to
        // navigate to it.
        let curves = self.state.document.curve_bounds();
        let framed = match (meshes, curves) {
            (Some((a_lo, a_hi)), Some((b_lo, b_hi))) => Some((a_lo.min(b_lo), a_hi.max(b_hi))),
            (one, None) | (None, one) => one,
        };
        match framed {
            Some((min, max)) => self.camera.fit_bounds(min, max, aspect),
            None => {
                self.camera.target = DVec3::ZERO;
                self.camera.distance = 25.0;
            }
        }
    }

    /// The world point a wheel zoom should hold under the cursor (`0.7d`), from
    /// a cursor in device pixels.
    ///
    /// **What the pointer is over, and a stated fallback when it is over
    /// nothing**: the nearest drawn surface along the cursor ray, else the
    /// point where that ray meets the plane through the pivot facing the
    /// camera.
    ///
    /// The fallback is the pivot plane and not the ground plane, which is the
    /// other obvious candidate: a ray in an elevation view runs *parallel* to
    /// `z = 0`, so the ground plane has no answer exactly where an architect
    /// spends half their time, while the pivot plane is by construction
    /// perpendicular to the view and always has one. It also keeps a zoom over
    /// empty space feeling like today's — the pivot plane is the depth the old
    /// pivot-centred dolly already worked at, so only the lateral half of the
    /// behaviour changes there.
    ///
    /// Anchoring on the surface matters for more than accuracy: the eye travels
    /// *along* the cursor ray, so an anchor further away than the geometry under
    /// the cursor lets one wheel step carry the eye through a wall
    /// ([`OrbitCamera::zoom_toward`](aurora::camera::OrbitCamera::zoom_toward)
    /// spells the geometry out).
    ///
    /// `None` when the pixels are not usable — outside a viewport that has been
    /// sized, or not finite — which [`Aurora::zoom`] reads the same way it reads
    /// a caller that offered no cursor at all: with the pivot dolly.
    ///
    /// # The second render-space crossing
    ///
    /// [`App::object_at`](super::app::App) is the other, and it cannot be
    /// reused: it answers *which* object, discarding the distance that is the
    /// whole of what an anchor needs. The conversion is the same one and needs
    /// the same care — `Scene::raycast` intersects uploaded vertices, which
    /// carry the render origin, while the camera is model-space — and `t` is
    /// unaffected by it, because [`RenderOrigin::to_render`] is a translation
    /// and [`Ray`] directions are unit length. So the hit distance measured in
    /// render space is spent on the *model*-space ray, and no far-from-origin
    /// document sees a different anchor from the one it points at.
    pub(super) fn zoom_anchor(&self, x_px: f64, y_px: f64) -> Option<DVec3> {
        let ray = self.pointer_ray(x_px, y_px)?;

        let origin = self.meshes.origin();
        // `TOOL-226`: the ray stays in model space — the scene walks a
        // heightfield off its grid (model-space) and the flat meshes in
        // render space, converting there. The grid-pick pairing is the
        // same closure `object_at` builds.
        let grids = |id: ObjectId| {
            let grid_pick = self.scene.grid_pick_of(id)?.clone();
            let transform = self
                .solids
                .iter()
                .find(|entry| entry.object == Some(id))?
                .transform;
            Some((grid_pick, glam::DMat4::from(transform)))
        };
        let surface = self
            .scene
            .raycast(&ray, origin, &grids, &self.tol)
            .map(|hit| hit.hit().t());
        if let Some(t) = surface {
            return Some(ray.at(t));
        }

        let forward = self.camera.forward();
        let along = ray.direction().dot(forward);
        // Every orthographic ray travels with the view direction and every
        // perspective ray inside the frustum is within half the field of view of
        // it, so this is near 1 for any cursor actually on screen. Refused
        // rather than divided when a hand-assembled camera degenerates it, for
        // `Ray::new`'s reason: the alternative is an anchor at infinity, which
        // reads as a zoom that teleports.
        if along <= 1e-6 {
            return None;
        }
        let t = (self.camera.target - ray.origin()).dot(forward) / along;
        t.is_finite().then(|| ray.at(t))
    }
}

#[wasm_bindgen]
impl Aurora {
    /// Match the render targets to a new canvas size, in device pixels.
    ///
    /// The size is also kept, because the pointer path needs it: the renderer
    /// publishes its aspect ratio and not its dimensions, while an NDC
    /// conversion needs the width and the snap radius needs the height. This is
    /// the call that defines what a "pixel" means everywhere on this boundary —
    /// [`Aurora::pointer_move`] is in the same units.
    ///
    /// **The device pixel ratio is re-read here, from the DOM, not taken as an
    /// argument** (`3.9`). The chrome resizes the canvas on every dpr change —
    /// a window dragged to another display changes the device-px size it
    /// computes — so this is the moment the ratio can go stale, and reading
    /// `window.devicePixelRatio` at the one file allowed to name the DOM keeps
    /// the crossing to a single site. The alternatives both fail ownership: a
    /// third `resize` argument breaks the existing two-argument JS wrapper
    /// (`undefined` crosses as NaN, which the setter refuses, pinning 1.0
    /// forever), and a sibling export would ship with no caller in `src/`,
    /// which is exactly what `TOOL-53`'s dark-export test exists to refuse.
    pub fn resize(&self, width: u32, height: u32) {
        let mut app = self.inner.borrow_mut();
        app.renderer.resize(width, height);
        app.viewport_px = (f64::from(width), f64::from(height));
        if let Some(window) = web_sys::window() {
            app.acquire
                .set_device_pixel_ratio(window.device_pixel_ratio());
        }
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

    /// Zoom; positive moves closer. `x_px`/`y_px` are the cursor in **device
    /// pixels** within the canvas — the units [`Aurora::resize`] and
    /// [`Aurora::pointer_move`] already speak.
    ///
    /// The world point under that cursor keeps its place on screen, which is
    /// what every seat this product courts does (`0.7d`): before it, wheel zoom
    /// scaled the distance to the orbit pivot alone, so inspecting a corner of a
    /// site-scale model was zoom-then-pan-then-zoom. What the anchor *is* —
    /// the surface under the cursor, else the pivot plane — is
    /// [`App::zoom_anchor`]'s, and holding it is
    /// [`OrbitCamera::zoom_toward`](aurora::camera::OrbitCamera::zoom_toward)'s.
    ///
    /// **The cursor widens this call rather than arriving on a second export**,
    /// and the two reasons are the same reason: a `zoomAt` beside `zoom` would
    /// ship with no caller until the chrome grew one, which `TOOL-53`'s
    /// dark-export test exists to refuse — and it would leave two zooms whose
    /// meanings drift, when `zoom_toward` at the pivot is provably `zoom`
    /// (pinned in `camera.rs`).
    ///
    /// **The pair is `Option`, so the arguments are optional in TypeScript
    /// too**, and that is what makes the widening non-breaking rather than
    /// merely survivable: `zoom(amount)` still compiles against the generated
    /// `.d.ts`, which three bare `f64` parameters would refuse — the failure
    /// `0.7c` measured from the other side. "No cursor" is then a state the
    /// signature can say, instead of a NaN the callee has to recognise, and it
    /// keeps a programmatic zoom meaning exactly what it means today: the
    /// pivot-centred dolly.
    pub fn zoom(&self, amount: f64, x_px: Option<f64>, y_px: Option<f64>) {
        let mut app = self.inner.borrow_mut();
        let anchor = x_px
            .zip(y_px)
            .and_then(|(x_px, y_px)| app.zoom_anchor(x_px, y_px));
        match anchor {
            Some(anchor) => app.camera.zoom_toward(amount, anchor),
            None => app.camera.zoom(amount),
        }
    }

    /// Switch between perspective and orthographic.
    ///
    /// Takes the [`Projection`] mirror, not `camera::Projection`; the JS name
    /// and the accepted values are unchanged.
    #[wasm_bindgen(js_name = setProjection)]
    pub fn set_projection(&self, projection: Projection) {
        self.inner
            .borrow_mut()
            .camera
            .set_projection(projection.into());
    }

    /// Which projection the camera is using.
    ///
    /// A getter for [`Aurora::is_wireframe`]'s reason, and `F2` is what made it
    /// necessary rather than tidy: opening a document restores the camera the
    /// file was saved with, projection included, so a chrome holding its own
    /// copy of the toggle would show `Persp` over an orthographic viewport until
    /// something else changed it.
    #[wasm_bindgen(js_name = projection)]
    pub fn projection(&self) -> Projection {
        self.inner.borrow().camera.projection.into()
    }

    /// Jump to a canonical viewpoint. Takes the [`StandardView`] mirror.
    #[wasm_bindgen(js_name = setStandardView)]
    pub fn set_standard_view(&self, view: StandardView) {
        self.inner
            .borrow_mut()
            .camera
            .set_standard_view(view.into());
    }

    /// Outline every drawn solid with its face-boundary edges. On by default
    /// since TOOL-409 (shaded-with-edges is the launch look); this setter is
    /// how the user turns it off.
    ///
    /// A view mode, so it is a setter and not a per-frame argument: the next
    /// frame reads the flag, and nothing crosses this boundary while the render
    /// loop runs (invariant 6). What "an edge" means is
    /// [`MeshData::edges`](aurora::geometry::MeshData::edges) — face boundaries,
    /// not the triangulation.
    #[wasm_bindgen(js_name = setWireframe)]
    pub fn set_wireframe(&self, on: bool) {
        self.inner.borrow_mut().wireframe = on;
    }

    /// Whether the wireframe overlay is on.
    ///
    /// The chrome could hold its own copy of the flag, and then two things claim
    /// to know the view mode; this makes the app the one that does.
    #[wasm_bindgen(js_name = isWireframe)]
    pub fn is_wireframe(&self) -> bool {
        self.inner.borrow().wireframe
    }

    /// The always-on terrain contour rings (`TOOL-410`): on or off. **On by
    /// default at 1 m** — the row exists because a user who never typed
    /// `Contour` saw no ring on imported terrain, ever.
    ///
    /// A view mode like [`Aurora::set_wireframe`], so it is a setter and not
    /// a per-frame argument (invariant 6): the next frame reads the flag.
    /// Display only — the `Contour` command's minted curves (labels, DXF
    /// export) are a separate system this toggle never touches.
    #[wasm_bindgen(js_name = setContours)]
    pub fn set_contours(&self, on: bool) {
        self.inner.borrow_mut().renderer.contours_on = on;
    }

    /// The terrain contour interval, in **metres** (invariant 5, and f64 for
    /// `D30`'s reason: a JavaScript number is one). Rings redraw at the new
    /// spacing next frame; the heavier index contour stays every 5th ring,
    /// `Document::contour_index`'s convention.
    ///
    /// A non-finite or non-positive interval is refused and the previous
    /// value kept — the same door policy as the device pixel ratio: garbage
    /// from the boundary must not become a division the shader runs per
    /// fragment.
    #[wasm_bindgen(js_name = setContourInterval)]
    pub fn set_contour_interval(&self, interval_m: f64) {
        if !interval_m.is_finite() || interval_m <= 0.0 {
            return;
        }
        self.inner.borrow_mut().renderer.contour_interval = interval_m;
    }

    /// Frame the whole document — meshes and drawn curves — or fall back to a
    /// sensible default when it is empty.
    ///
    /// The same operation the `ZoomExtents` command runs, through the same
    /// [`App::zoom_to_fit`], so the toolbar button and the typed command cannot
    /// come to mean different things.
    #[wasm_bindgen(js_name = zoomToFit)]
    pub fn zoom_to_fit(&self) {
        self.inner.borrow_mut().zoom_to_fit();
    }
}
