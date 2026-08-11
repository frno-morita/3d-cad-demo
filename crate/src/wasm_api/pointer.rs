//! The pointer: what a move previews, what a click takes, and what is selected.
//!
//! Three things arrive through this module and they are deliberately one
//! domain, because each is the input to the next: a **pointer move** acquires a
//! point ([`App::acquire_at`]) under the snaps and constraints that are armed;
//! a **click** either feeds that point to a running tool or picks an object
//! ([`App::click`]); and what a pick resolves to is the **selection**
//! ([`App::select`]), which is what the gumball hangs on and what `2.5`'s
//! `Delete`, `Hide` and `Show` act on.
//!
//! **Pixels here are device pixels** — the unit [`Aurora::resize`] is called in
//! and the unit `snap::Snapper::radius_px` is documented in. `3.9` crossed the
//! device-pixel ratio exactly once, in `Acquire`, because two conversions in
//! one path is how the snap radius came to capture at half feel on a 2×
//! display.
//!
//! **The drafting settings live beside the pointer, not in the session**
//! (`D38`, and `3.1` says so): the session carries the active CPlane and the
//! last point, while Ortho, Planar and the armed snap kinds are the status
//! bar's, so they are fields of `Acquire` and the toggles for them are here.
//!
//! Selection is one object today and the exports are shaped so a *set* is
//! additive rather than a signature change (D12): [`Aurora::selection`] answers
//! with a handle the caller must not do arithmetic on, and a `selectMore` is a
//! new call rather than a changed one.

use glam::DVec3;
use wasm_bindgen::prelude::*;

use crate::camera::Ray;
use crate::command::acquire::{ndc_from_pixels, Acquired, PointerView};
use crate::command::session::{self, Answer};
use crate::kernel::tess::solid_bounds;
use crate::kernel::topo::SolidId;
use crate::pick::Aabb;
use crate::scene::ObjectId;

use super::app::{App, Aurora, DocumentSolid};
use super::mirrors::{PromptState, SnapKind};
use super::objects::{handle_parts, ObjectHandle};

impl App {
    /// Answer a point prompt with the point under the pointer, in device pixels.
    ///
    /// **Only while a point is being asked for.** Outside `AwaitingPoint` a
    /// click resolves to nothing this file may act on: `AwaitingNumber` would
    /// need a rule for turning a position into a distance, and an idle click is
    /// `2.3`'s selection. Both are additive and neither is guessed at here
    /// (`D12`) — the runner agrees, and answers a pick with nothing running by
    /// doing nothing at all.
    ///
    /// The preview is re-acquired rather than kept: [`App::answer`] has just
    /// moved `last_point`, so the rubber band's anchor and any Ortho pull are
    /// derived from a different reference than the one that produced the
    /// preview still on screen. Dropped outright when the pick ended the
    /// command, since there is then nothing left to preview.
    pub(super) fn click(&mut self, x_px: f64, y_px: f64) {
        match self.session.mode() {
            session::Mode::AwaitingPoint => {}
            // Nothing is being asked for, so the click is a **selection**
            // (`4.1`): Rhino's rule, and the one the gumball needs, since the
            // widget has to attach to something. A click on nothing clears it.
            session::Mode::Idle => {
                let object = self.object_at(x_px, y_px);
                self.select(object);
                return;
            }
            // A command is running and wants a number or a keyword. A click
            // answers neither, and selecting mid-command would change what the
            // running tool is about to operate on — so it does nothing at all.
            _ => return,
        }
        // Re-acquired here rather than read out of `self.preview`: a click may
        // arrive with no pointer move before it — a stylus tap, or a pointer
        // that entered the canvas already down — and answering with a stale
        // point would drop it where the cursor last *was*.
        let Some(acquired) = self.acquire_at(x_px, y_px) else {
            // The pointer is above the horizon with nothing in snap range. A
            // refusal, not a guess: any substitute is a point the user did not
            // indicate.
            return;
        };
        self.answer(&Answer::Point(acquired.point()));

        self.preview = if self.session.mode() == session::Mode::AwaitingPoint {
            self.acquire_at(x_px, y_px)
        } else {
            None
        };
    }

    /// Resolve a pointer position, in device pixels within the viewport, to the
    /// point a pick there would take.
    ///
    /// Everything this does that is not DOM-shaped is
    /// [`crate::command::acquire`]'s, which is where the snap-beats-Ortho
    /// precedence is written down and tested. What is left here is what only
    /// this file can do: read the viewport it was resized to, cast the ray from
    /// the camera it owns, and name the solids that are actually drawn.
    ///
    /// `None` when the pointer resolves to nothing — the pointer is above the
    /// horizon with no snap in range — which is a state the preview renders as
    /// "no rubber band" rather than as a point somewhere arbitrary.
    pub(super) fn acquire_at(&self, x_px: f64, y_px: f64) -> Option<Acquired> {
        let (width_px, height_px) = self.viewport_px;
        let ndc = ndc_from_pixels(x_px, y_px, width_px, height_px)?;
        let ray = self.camera.ray_from_ndc(ndc, self.renderer.aspect())?;
        // What the pointer may snap to is what the document draws, which is this
        // list — not everything the `Topology` happens to hold. A solid dropped
        // for failing to tessellate is not on screen, and snapping to a shape
        // nobody can see is indistinguishable from a snap misfiring.
        let solids: Vec<SolidId> = self.solids.iter().map(|entry| entry.solid).collect();
        self.acquire.point(
            &self.state.topology,
            &solids,
            &PointerView {
                ray: &ray,
                camera: &self.camera,
                viewport_height_px: height_px,
            },
            self.session.cplane(),
            self.session.last_point(),
            &self.tol,
        )
    }

    /// The pointer as a ray in **model** space, from device pixels.
    ///
    /// The camera is model-space — `renderer.rs` folds the render origin into
    /// the view-projection, and `zoom_to_fit` widens `Scene::bounds` back
    /// through the origin before handing it over — so this is what
    /// [`OrbitCamera::ray_from_ndc`] produces, and it is the space the gumball
    /// and the snapper both want. [`App::object_at`] is the one caller that
    /// needs the other space and converts there.
    pub(super) fn pointer_ray(&self, x_px: f64, y_px: f64) -> Option<Ray> {
        let (width_px, height_px) = self.viewport_px;
        let ndc = ndc_from_pixels(x_px, y_px, width_px, height_px)?;
        self.camera.ray_from_ndc(ndc, self.renderer.aspect())
    }

    /// The object under the pointer, or `None` for a click on nothing.
    ///
    /// **The one place the pointer ray crosses into render space**, and the
    /// conversion is the whole of the care needed: `Scene::raycast` intersects
    /// the CPU copies of the *uploaded* vertices through each object's
    /// [`RenderPlacement`], and those carry the render origin — while the camera
    /// this ray came from is model-space. Skipping the conversion picks nothing
    /// at all once a document sits far enough from the world origin to move the
    /// render origin, and picks perfectly until then.
    ///
    /// This is `2.2`'s first caller. The walk is `draw_order`, so what can be
    /// selected is exactly what is drawn — a hidden object is not pickable
    /// because it is not in the walk, rather than because a second filter agrees
    /// with the first.
    pub(super) fn object_at(&self, x_px: f64, y_px: f64) -> Option<ObjectId> {
        let ray = self.pointer_ray(x_px, y_px)?;
        let origin = self.meshes.origin();
        let ray = Ray::new(origin.to_render(ray.origin()), ray.direction())?;
        self.scene.raycast(&ray, &self.tol).map(|hit| hit.object())
    }

    /// Select whatever is under the pointer, or clear the selection when the
    /// click lands on nothing.
    ///
    /// Clearing on a miss is Rhino's rule and the one users rely on to *stop*
    /// operating on something; a click that only ever adds leaves the widget on
    /// screen with no way to dismiss it but a command.
    pub(super) fn select(&mut self, object: Option<ObjectId>) {
        self.selection = object;
        // Both are about the *old* selection: a highlight for a widget that no
        // longer exists, and a drag on an object that is no longer the subject.
        self.hover = None;
        // Discarded, not committed: the subject changed under the gesture, so
        // the gesture's own answer is no longer about the object the user is
        // holding. See [`App::cancel_drag`].
        self.cancel_drag();
    }

    /// Select the drawn object a `{index, generation}` pair names — the panel
    /// row's click (`2.6`), arriving through [`Aurora::select_object`].
    ///
    /// Resolution is a search of the live entries rather than a constructed
    /// [`ObjectId`]: the pair came from JavaScript, so it may be stale by an
    /// undo, a load or a slot reuse, and `geometry/objects.rs` deliberately
    /// offers no parts-to-id constructor while a search answers the question —
    /// finding the entry *is* the liveness check a constructor would still owe.
    /// A pair that resolves to no live entry — or to one that is not drawn,
    /// which is the selectability rule [`App::select_all`] states — clears the
    /// selection instead: the viewport's own click-on-nothing rule.
    pub(super) fn select_by_handle(&mut self, index: u32, generation: u32) {
        let target = self
            .solids
            .iter()
            .filter_map(|entry| entry.object)
            .find(|object| object.index() == index && object.generation() == generation)
            .filter(|&object| self.scene.object_is_drawn(object));
        self.select(target);
    }

    /// The entry for the selected object, if the selection still names one.
    ///
    /// **Every gumball read goes through this, which is what makes a stale
    /// selection harmless.** An [`ObjectId`] is generational, so a selection
    /// held across a `clearObjects`, an undo or a load resolves to nothing
    /// rather than to whatever took its slot (invariant 7) — and the widget then
    /// simply is not drawn, instead of appearing on an unrelated object.
    pub(super) fn selected_entry(&self) -> Option<&DocumentSolid> {
        let selection = self.selection?;
        self.solids
            .iter()
            .find(|entry| entry.object == Some(selection))
    }

    /// The selection's bounds in **model** space, with its drag transform
    /// applied.
    ///
    /// Model space, not render space, because that is the space the widget's
    /// frame, its hit test and its drag deltas are all in — the render origin
    /// enters exactly once, on the way to the overlay ([`App::draw_gumball`]).
    ///
    /// **Eight corners through the transform, not two.** Transforming `min` and
    /// `max` alone is right only for a translation: a rotated box's extremes are
    /// not the images of the old extremes, so the two-corner shortcut puts the
    /// widget off-centre the moment anything is turned, and does it silently.
    pub(super) fn selection_bounds(&self) -> Option<Aabb> {
        let entry = self.selected_entry()?;
        let (min, max) = solid_bounds(&self.state.topology, entry.solid)?;
        let corners = [
            DVec3::new(min.x, min.y, min.z),
            DVec3::new(max.x, min.y, min.z),
            DVec3::new(min.x, max.y, min.z),
            DVec3::new(max.x, max.y, min.z),
            DVec3::new(min.x, min.y, max.z),
            DVec3::new(max.x, min.y, max.z),
            DVec3::new(min.x, max.y, max.z),
            DVec3::new(max.x, max.y, max.z),
        ];
        Aabb::from_points(corners.map(|corner| entry.transform.transform_point3(corner)))
    }
}

#[wasm_bindgen]
impl Aurora {
    /// Tell the core where the pointer is, in **device pixels** within the
    /// viewport — the same units [`Aurora::resize`] takes.
    ///
    /// This is the acquisition loop's entry point: the ray is cast, object snaps
    /// are ranked, and — if nothing snapped — the point on the construction
    /// plane is pulled onto whatever Ortho and Planar allow. What comes of it is
    /// the rubber band and the snap marker the next frame draws.
    ///
    /// **Only while a point is being asked for.** Outside `AwaitingPoint` there
    /// is no reference to stretch a band from and no pick to preview, so the
    /// work is skipped and any previous preview is dropped. That is also what
    /// keeps this cheap: pointer moves are frequent, and orbiting the camera
    /// with no command running does no snap query at all.
    ///
    /// **Returns nothing, deliberately.** A `boolean` "did it snap" is the
    /// obvious extra and is exactly what `D12` says to reserve rather than
    /// spend: the marker is drawn on the Rust side where the point already is,
    /// and the useful answer later is *which kind* it snapped to, which a `bool`
    /// would have to be widened to carry. Adding a return value to a `void`
    /// function breaks no caller; changing one does.
    ///
    /// Invariant 6 holds: this rides the pointer events that already cross, and
    /// nothing here runs per frame.
    #[wasm_bindgen(js_name = pointerMove)]
    pub fn pointer_move(&self, x_px: f64, y_px: f64) {
        let mut app = self.inner.borrow_mut();
        // The gumball highlight tracks the pointer whatever the session is
        // doing, and before the early return below: the widget is on screen
        // while a command runs, and a handle that does not light up under the
        // cursor reads as one that cannot be grabbed. Costs a hit test against
        // twelve handles, and only while something is selected.
        let hover = app.gumball_pick(x_px, y_px).map(|(_, _, hit)| hit.handle());
        app.hover = hover;
        if app.session.mode() != session::Mode::AwaitingPoint {
            app.preview = None;
            return;
        }
        app.preview = app.acquire_at(x_px, y_px);
    }

    /// Pick: answer the pending point prompt with the point under the pointer,
    /// in **device pixels** — the same units [`Aurora::resize`] and
    /// [`Aurora::pointer_move`] take.
    ///
    /// This is the call that made every Phase 3 tool usable with a mouse. Before
    /// it, `3.4` resolved the pointer to a snapped, constrained world point and
    /// drew it as a rubber band, and nothing consumed it: the user watched the
    /// preview follow the cursor and still had to type the coordinates.
    ///
    /// **A click and a typed line are the same event by the time a tool sees
    /// one.** Both go through
    /// [`ToolRunner`](crate::command::tools::ToolRunner), so a command finished
    /// by a click takes exactly one undo record, a tool refuses a picked point
    /// on the same terms as a typed one, and `r5,0` after a click is relative to
    /// **the click**. No tool can tell the two apart, which is the seam `3.2`
    /// documented and this row is the first caller of.
    ///
    /// **Returns the [`PromptState`] the click left behind**, for the reason
    /// [`Aurora::command_input`] does: a pick usually changes the question, and
    /// the widget would ask for the new one immediately. Still a pull, not a
    /// push (**D1**).
    ///
    /// Does nothing outside `AwaitingPoint`, and nothing when the pointer
    /// resolves to no point at all — see [`App::click`]. The prompt still comes
    /// back, so a caller needs no second call to find out.
    #[wasm_bindgen(js_name = pointerClick)]
    pub fn pointer_click(&self, x_px: f64, y_px: f64) -> PromptState {
        let mut app = self.inner.borrow_mut();
        app.click(x_px, y_px);
        app.session.prompt_state().into()
    }

    /// Forget where the pointer was: the cursor left the canvas, or a camera
    /// drag started.
    ///
    /// Without it the last rubber band stays on screen, anchored to a cursor
    /// that is no longer there — and while orbiting it would swing around the
    /// model as though it were geometry.
    #[wasm_bindgen(js_name = clearPointer)]
    pub fn clear_pointer(&self) {
        self.inner.borrow_mut().preview = None;
    }

    /// The selected object, or `undefined` when nothing is selected (`4.1`).
    ///
    /// Selection happens through [`Aurora::pointer_click`] — while no command
    /// is running, a click selects what is under it and a click on nothing
    /// clears it — and, since `2.5`, through the typed `SelAll`/`SelNone`.
    /// This is the read that follows, for a chrome that wants to show which
    /// row of the object panel is current.
    ///
    /// A handle that no longer names a live object is reported as `undefined`
    /// rather than handed back: an [`ObjectId`] is generational, so a selection
    /// held across an undo or a `clearObjects` resolves to nothing rather than
    /// to whatever reused its slot.
    #[wasm_bindgen(js_name = selection)]
    pub fn selection(&self) -> Option<ObjectHandle> {
        self.inner
            .borrow()
            .selected_entry()
            .and_then(|entry| entry.object)
            .map(ObjectHandle::from)
    }

    /// Deselect everything, taking the gumball off screen.
    ///
    /// Escape's other job, and the one call the chrome needs to make a command
    /// button or a panel click mean "start again".
    #[wasm_bindgen(js_name = clearSelection)]
    pub fn clear_selection(&self) {
        self.inner.borrow_mut().select(None);
    }

    /// Select the object a panel row names, from the handle that row holds.
    ///
    /// The write that pairs with [`Aurora::selection`], and the object panel's
    /// click (`2.6`) — the first call to send an [`ObjectHandle`] *into* the
    /// boundary, the argument direction the handle's module header reserved
    /// room for. Selecting here is exactly a viewport click on the object: the
    /// gumball attaches, and a hover or live drag about the old selection is
    /// discarded ([`App::select`]).
    ///
    /// A handle that is malformed, no longer names a live object, or names one
    /// that is hidden **clears the selection** instead — the click-on-nothing
    /// rule, and [`App::select_all`]'s "what is selectable is what is drawn".
    /// The chrome re-reads [`Aurora::selection`] afterwards rather than
    /// assuming the argument took (D1: pull, never push).
    #[wasm_bindgen(js_name = selectObject)]
    pub fn select_object(&self, id: ObjectHandle) {
        let mut app = self.inner.borrow_mut();
        match handle_parts(&id) {
            Some((index, generation)) => app.select_by_handle(index, generation),
            None => app.select(None),
        }
    }

    /// Switch the Ortho constraint on or off.
    ///
    /// Ortho pulls the point onto the construction plane axis through the last
    /// picked point that it is nearest to — the plane's axes, not the world's.
    /// It does nothing before the first pick of a command, and it never moves a
    /// point an object snap produced (`crate/src/command/acquire.rs`).
    #[wasm_bindgen(js_name = setOrtho)]
    pub fn set_ortho(&self, on: bool) {
        self.inner
            .borrow_mut()
            .acquire
            .constraints_mut()
            .set_ortho(on);
    }

    /// Is Ortho on?
    ///
    /// A getter rather than a flag the chrome keeps, for the reason
    /// [`Aurora::is_wireframe`] is one: two copies of a toggle disagree the first
    /// time anything but a click changes it.
    #[wasm_bindgen(js_name = isOrtho)]
    pub fn is_ortho(&self) -> bool {
        self.inner.borrow().acquire.constraints().ortho()
    }

    /// Switch the Planar constraint on or off.
    ///
    /// Planar holds the point at the last picked point's height above the
    /// construction plane. It commutes with Ortho — `3.1` proved it — so the two
    /// toggles are independent and neither makes the other redundant.
    #[wasm_bindgen(js_name = setPlanar)]
    pub fn set_planar(&self, on: bool) {
        self.inner
            .borrow_mut()
            .acquire
            .constraints_mut()
            .set_planar(on);
    }

    /// Is Planar on?
    #[wasm_bindgen(js_name = isPlanar)]
    pub fn is_planar(&self) -> bool {
        self.inner.borrow().acquire.constraints().planar()
    }

    /// Arm or disarm one kind of object snap.
    ///
    /// Per kind rather than one master switch because that is what a snap bar
    /// is: `End` on and `Near` off is the state Rhino ships, and it is not
    /// expressible with a boolean. Turning every kind off *is* snapping off —
    /// there is no separate flag ([`SnapKindSet::EMPTY`](crate::snap::SnapKindSet::EMPTY)).
    #[wasm_bindgen(js_name = setSnapKind)]
    pub fn set_snap_kind(&self, kind: SnapKind, on: bool) {
        let mut app = self.inner.borrow_mut();
        let kinds = app.acquire.snap_kinds();
        let kind = kind.into();
        app.acquire.set_snap_kinds(if on {
            kinds.with(kind)
        } else {
            kinds.without(kind)
        });
        // The armed kinds changed under a stationary pointer, so what it would
        // snap to changed too. Dropped rather than recomputed: this call has no
        // pointer position, and the next move re-acquires.
        app.preview = None;
    }

    /// Is this kind of object snap armed?
    #[wasm_bindgen(js_name = isSnapKind)]
    pub fn is_snap_kind(&self, kind: SnapKind) -> bool {
        self.inner
            .borrow()
            .acquire
            .snap_kinds()
            .contains(kind.into())
    }
}
