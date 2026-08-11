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
//! Selection is one **thing** today — one solid, or since `2.9` one drawn curve
//! — and the exports are shaped so a *set* is additive rather than a signature
//! change (D12): [`Aurora::selection`] answers with a handle the caller must not
//! do arithmetic on, and a `selectMore` is a new call rather than a changed one.
//! The two kinds are two slots on [`App`] with one writer each
//! ([`App::select`], [`App::select_curve`]), which is what keeps "at most one"
//! true without an enum `wasm_api/gumball.rs` would have to be edited to read;
//! `App::selected_curve`'s own note carries the whole decision.
//!
//! **What a move sends back is the pick's numbers** ([`PointerReadout`], `1.9`):
//! where the pointer resolved to, and how far and in what direction that is from
//! the rubber band's base point. It rides the move that computed them rather
//! than a second call, so invariant 6 is untouched — one crossing per pointer
//! event, none per frame — and every length in it is already in the document's
//! display unit, because the whole point of showing it is that it is the number
//! the user would type (`1.7`).

use glam::{DVec2, DVec3};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use crate::camera::Ray;
use crate::command::acquire::{ndc_from_pixels, Acquired, PointerView};
use crate::command::session::{self, Answer};
use crate::kernel::tess::solid_bounds;
use crate::kernel::tol::Tolerance;
use crate::kernel::topo::SolidId;
use crate::model::{DrawnCurve, DrawnCurveId};
use crate::pick::{raycast_curves, Aabb, CurveHit, DEFAULT_CURVE_RADIUS_PX};
use crate::scene::ObjectId;

use super::app::{App, Aurora, DocumentSolid};
use super::mirrors::{PromptState, SnapKind};
use super::objects::{handle_parts, ObjectHandle};

/// The TypeScript the chrome sees for [`PointerReadout`] (`1.9`).
///
/// Hand-written, and pinned the way `wasm_api/objects.rs` pins `ObjectSummary`'s
/// (`2.1a`): a plain object crossing to JS has an interface written here and a
/// builder written there, with no compiler between them, so
/// `crate/tests/purity.rs#every_hand_written_interface_matches_the_object_the_boundary_builds`
/// checks that every field named below is a key [`PointerReadout::new`] writes,
/// and back. A field renamed on one side reaches the chrome as `undefined`,
/// which renders as a blank rather than as an error.
#[wasm_bindgen(typescript_custom_section)]
const POINTER_READOUT_TS: &str = r#"
/**
 * Where the pointer resolved to while a command is asking for a point, as the
 * status bar reads it out: a plain value, with no `free()` and nothing to keep
 * alive.
 *
 * **Every length here is already in the document's display unit**, which is the
 * opposite of `ObjectSummary.extent` and is deliberate: this is the number the
 * user is about to type, so the one on screen has to be the one the command line
 * would read back (`1.7`). The chrome decides how many decimals and where they
 * sit; it converts nothing.
 */
export interface PointerReadout {
    /**
     * The resolved point as `[x, y, z]`, in the **construction plane's** frame
     * and in `unit` — the frame and the unit an unprefixed typed coordinate is
     * read in, so the readout and the keyboard agree about what `3,4` means.
     * With no CPlane set the frame is world, which is every document today.
     */
    readonly position: Float64Array;
    /** The display unit's abbreviation, and what `position` and `distance` are in. */
    readonly unit: string;
    /**
     * Straight-line distance from the rubber band's base point — the last point
     * the session took — in `unit`. `null` before the first pick of a command,
     * when there is no band to measure.
     *
     * The length of the band as drawn, in three dimensions. Equal to the polar
     * distance the command line takes (`5<45`) whenever both points lie in the
     * construction plane, which is every unsnapped pick; a snap to something
     * off the plane is the case where the two differ, and the honest number for
     * a line being drawn is the one it will actually be.
     */
    readonly distance: number | null;
    /**
     * Direction from that base point, in **degrees** counter-clockwise from the
     * construction plane's X axis about its Z: the angle `<45` means at the
     * command line, measured in the plane the same way. Degrees whatever the
     * display unit is, an angle being no kind of length.
     *
     * `null` when there is no base point, and when the two points differ by
     * less than the tolerance *within* the plane — a direction derived from a
     * vector that short is rounding noise, and a bar swinging through 360
     * degrees under a still cursor says less than a blank does.
     */
    readonly angle: number | null;
}
"#;

#[wasm_bindgen]
extern "C" {
    /// The pointer's numeric readout: `{position, unit, distance, angle}` (`1.9`).
    ///
    /// A plain object rather than a `wasm_bindgen` class, for the reason
    /// `ObjectSummary` is one and one step stronger: this crosses on **every
    /// pointer move** and is parked in reactive state, so a class would owe a
    /// `free()` per move and leak one for every call that forgot.
    #[wasm_bindgen(typescript_type = "PointerReadout")]
    pub type PointerReadout;
}

impl PointerReadout {
    /// Build one readout. Not a `From`, because it composes four values that
    /// have no reason to be a tuple anywhere else in the crate
    /// (`ObjectSummary::new`'s reason).
    ///
    /// Every number here has already been converted; nothing about the display
    /// unit is decided at this level.
    fn new(position: DVec3, unit: &str, distance: Option<f64>, angle: Option<f64>) -> Self {
        let readout = js_sys::Object::new();
        set_value(
            &readout,
            "position",
            &js_sys::Float64Array::from(&position.to_array()[..]),
        );
        set_value(&readout, "unit", &JsValue::from_str(unit));
        set_value(&readout, "distance", &optional_number(distance));
        set_value(&readout, "angle", &optional_number(angle));
        readout.unchecked_into()
    }
}

/// A number the chrome may not have: the value, or `null`.
///
/// `null` rather than a missing key or a `NaN`, for the reason `ImportSummary`
/// writes its absent unit out loud: "there is no band to measure" is an answer
/// the bar renders as a blank, and a missing key reads the same at the call site
/// only until something iterates the object. A `NaN` would be worse again — it
/// is a number, so it survives arithmetic and formatting and arrives on screen
/// as itself.
fn optional_number(value: Option<f64>) -> JsValue {
    value.map_or(JsValue::NULL, JsValue::from_f64)
}

/// Write one field of any type onto a plain object under construction.
///
/// A second copy of `wasm_api/objects.rs`'s helper, and deliberately spelled
/// with the **same name**: `crate/tests/purity.rs#PLAIN_OBJECT_WRITERS` is the
/// list of functions that gate scans for, so a writer called anything else makes
/// every field it sets read as declared-but-never-written. Sharing one helper
/// would mean hoisting it into `wasm_api/mod.rs`, which this row does not own.
fn set_value(object: &js_sys::Object, key: &str, value: &impl AsRef<JsValue>) {
    let set = js_sys::Reflect::set(object.as_ref(), &JsValue::from_str(key), value.as_ref());
    // Infallible on an extensible plain object built two lines ago;
    // `Reflect::set` reports failure only for a frozen or exotic target.
    debug_assert!(set.is_ok(), "setting `{key}` on a plain object cannot fail");
    let _ = set;
}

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
                self.select_at(x_px, y_px);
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

    /// The numbers a status bar states about the point in flight (`1.9`), or
    /// `None` when no point is being asked for.
    ///
    /// Read off [`App::preview`] rather than re-acquired: the move that is
    /// calling this has just resolved the pointer, and a second acquisition
    /// would be a second snap query per event — and could answer differently
    /// from the marker already drawn, which is the one thing a confirmation
    /// readout must not do. `None` therefore covers every case where there is
    /// nothing to confirm: no command running, or the pointer above the horizon
    /// with no snap in range.
    ///
    /// **The conversions happen here, and the chrome does none.** The frame is
    /// the CPlane's and the unit is the document's, because those two are what
    /// `Session::place` reads an unprefixed typed coordinate in
    /// (`crate/src/command/session.rs#fn place`), and a readout that showed a
    /// world metre while the keyboard took a CPlane millimetre would confirm
    /// the wrong pick with a confident number.
    ///
    /// D40 is the reason this is as thin as it is: every step is a call into a
    /// tested pure function — `CPlane::from_world`, `Unit::convert_from_metres`,
    /// [`App::plan_angle`]'s two lines — because a `#[cfg(target_arch =
    /// "wasm32")]` module compiles no test of its own.
    pub(super) fn pointer_readout(&self) -> Option<PointerReadout> {
        let point = self.preview?.point();
        let unit = self.state.document.display_unit();
        let cplane = self.session.cplane();
        let local = cplane.from_world(point);
        let position = DVec3::new(
            unit.convert_from_metres(local.x, 1),
            unit.convert_from_metres(local.y, 1),
            unit.convert_from_metres(local.z, 1),
        );
        let base = self.session.last_point();
        // Measured in world metres and converted once, rather than from the
        // CPlane components: a frame change is a rotation and a translation, so
        // the two agree in exact arithmetic and the world pair is the one that
        // is exactly the band on screen.
        let distance = base.map(|base| unit.convert_from_metres(base.distance(point), 1));
        let angle =
            base.and_then(|base| Self::plan_angle(cplane.from_world(base), local, &self.tol));
        Some(PointerReadout::new(
            position,
            unit.abbreviation(),
            distance,
            angle,
        ))
    }

    /// The direction from `from` to `to` **in the construction plane**, in
    /// degrees counter-clockwise from its X axis, or `None` when there is no
    /// direction to state.
    ///
    /// Both arguments are already CPlane-local and in metres, so the in-plane
    /// components are `x` and `y` and the tolerance test is a length in the
    /// unit `Tolerance` is expressed in. Dropping `z` is what makes this the
    /// angle the command line means: `Session::resolve_polar` builds `<45` as
    /// `(d cos, d sin, 0)` in the frame's own XY, so a point above the plane has
    /// the same angle as its projection, and is reached with a different `z`
    /// rather than a different angle.
    fn plan_angle(from: DVec3, to: DVec3, tol: &Tolerance) -> Option<f64> {
        let delta = to - from;
        let planar = DVec2::new(delta.x, delta.y);
        if tol.near_zero(planar.length()) {
            return None;
        }
        let degrees = planar.y.atan2(planar.x).to_degrees().rem_euclid(360.0);
        // `rem_euclid` can round *up* to its divisor for a tiny negative input
        // — `(-1e-16f64).rem_euclid(360.0)` is `360.0` — which is one tick
        // outside the half-open range this promises. Folded rather than left,
        // so a cursor a hair below the X axis reads `0` and not `360`.
        Some(if degrees >= 360.0 { 0.0 } else { degrees })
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
    /// **One of the two places the pointer ray crosses into render space** — the
    /// other is `crate/src/wasm_api/view.rs#pub(super) fn zoom_anchor`, which
    /// needs the hit *distance* this discards and so cannot call through here
    /// (`0.7d` left that counter-reference and could not correct this sentence,
    /// which claimed to be the only one). The conversion is the whole of the
    /// care needed either way: `Scene::raycast` intersects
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

    /// The drawn curve under the pointer, or `None` when none is near enough
    /// (`2.9`).
    ///
    /// **Model space throughout, which is the difference from
    /// [`App::object_at`] and the reason this is a separate walk rather than a
    /// second arm of that one.** A drawn curve is not in the scene — the scene
    /// mirrors uploaded *meshes* (`2.3`), and `draw_curves` reads the document
    /// every frame — so a curve is in absolute model coordinates, which is the
    /// space [`App::pointer_ray`] and [`OrbitCamera::pixels_per_metre_at`] are
    /// already in. The render-origin conversion `object_at` must do would put
    /// the ray one full offset away from the geometry here.
    ///
    /// The radius is [`DEFAULT_CURVE_RADIUS_PX`], scaled to **device** pixels
    /// before it is spent (`3.9`, `4.4`): the constant is screen pixels, while
    /// `viewport_px` and therefore every distance
    /// [`raycast_curves`](crate::pick::raycast_curves) compares it against are
    /// device pixels, and the unscaled constant grabs at half feel on a 2x
    /// display.
    ///
    /// D40 is why the ranking itself is not here: what this function does is
    /// name the document's curves, the ray, the scale and the radius, and every
    /// decision made from them is `pick.rs`'s, where a test of it compiles.
    pub(super) fn curve_at(&self, x_px: f64, y_px: f64) -> Option<CurveHit<DrawnCurveId>> {
        let ray = self.pointer_ray(x_px, y_px)?;
        let (_, height_px) = self.viewport_px;
        let radius_px = DEFAULT_CURVE_RADIUS_PX * self.acquire.device_pixel_ratio();
        raycast_curves(
            &ray,
            self.state.document.curves().map(|(id, curve)| {
                // Irrefutable today, and written so that the day
                // `DrawnCurve::Arc` is minted this stops compiling — the same
                // guard `draw_curves` keeps, and for the same reason: picking an
                // arc by its defining polygon would answer clicks the curve on
                // screen is nowhere near.
                let DrawnCurve::Polyline(polyline) = curve;
                (id, polyline.segments())
            }),
            radius_px,
            |point| self.camera.pixels_per_metre_at(point, height_px),
        )
    }

    /// Resolve a click on an idle viewport to what it selected: a drawn curve, a
    /// solid, or nothing (`2.9`).
    ///
    /// **A curve within the pick radius wins over a surface behind it,
    /// unconditionally**, which is Rhino's pick priority (points, then curves
    /// and edges, then surfaces) and a correction to this row's brief — the
    /// reasoning, and the measurement behind it, is recorded in `PLAN.d/2.9.md`.
    /// The short form: the brief asked for nearest-along-the-ray across both
    /// kinds, and the surface's depth here comes from a [`PickMesh`] widened
    /// back from the f32 vertex buffer (`pick.rs` says so where it widens), so a
    /// curve drawn *on* a face — the common case, since curves are drawn on the
    /// construction plane and slabs sit on it — is a coin flip at the tenth of a
    /// millimetre. A rule that loses the curve half the time loses the only way
    /// to reach it; a rule that loses the surface costs a click somewhere else
    /// on the same surface.
    ///
    /// What bounds it is the radius: a curve the pointer is not within ten
    /// screen pixels of is not a candidate at all, so no surface is ever lost to
    /// linework the user was not pointing at.
    pub(super) fn select_at(&mut self, x_px: f64, y_px: f64) {
        if let Some(hit) = self.curve_at(x_px, y_px) {
            self.select_curve(Some(hit.curve()));
            return;
        }
        let object = self.object_at(x_px, y_px);
        self.select(object);
    }

    /// Select whatever is under the pointer, or clear the selection when the
    /// click lands on nothing.
    ///
    /// Clearing on a miss is Rhino's rule and the one users rely on to *stop*
    /// operating on something; a click that only ever adds leaves the widget on
    /// screen with no way to dismiss it but a command.
    ///
    /// **Clears the curve slot too**, which is what makes "at most one thing is
    /// selected" true of a pair of fields (`2.9`, and [`App::selected_curve`]
    /// says why it is a pair): every existing caller of this — `SelNone`,
    /// Escape, the object panel's row, `Delete`, `Hide` — means "this and
    /// nothing else", and each got the curve half by keeping one writer.
    pub(super) fn select(&mut self, object: Option<ObjectId>) {
        self.selection = object;
        self.selected_curve = None;
        // Both are about the *old* selection: a highlight for a widget that no
        // longer exists, and a drag on an object that is no longer the subject.
        self.hover = None;
        // Discarded, not committed: the subject changed under the gesture, so
        // the gesture's own answer is no longer about the object the user is
        // holding. See [`App::cancel_drag`].
        self.cancel_drag();
    }

    /// Select a drawn curve, or clear the selection (`2.9`).
    ///
    /// [`App::select`]'s other half, and deliberately its mirror image: the
    /// object slot goes, because the two are one selection between them. A
    /// curve carries **no gumball** — `gumball()` reads
    /// [`App::selected_entry`], which is the solid slot — so a selected curve
    /// simply shows no widget, rather than one whose drag would call
    /// `transform_solid` on geometry that is not a solid (`4.3`).
    pub(super) fn select_curve(&mut self, curve: Option<DrawnCurveId>) {
        self.selection = None;
        self.selected_curve = curve;
        self.hover = None;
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
    /// **Returns the [`PointerReadout`] the move resolved to** (`1.9`), or
    /// `undefined` when it resolved to nothing — no command asking for a point,
    /// or the pointer above the horizon with no snap in range. That is the
    /// reservation this signature was holding being spent: it returned `void`
    /// until a caller needed an answer, because adding a return value to a
    /// `void` function breaks no caller while changing one does (`D12`), and
    /// the answer the status bar needs turned out to be the numbers rather than
    /// the `boolean` "did it snap" the note guessed at.
    ///
    /// It rides this call rather than arriving through an accessor of its own,
    /// and that is invariant 6 rather than taste: the readout is exactly what
    /// this move just computed, so a second call would be a second snap query
    /// per pointer event — and one that could disagree with the marker already
    /// drawn. Nothing here runs per frame, and nothing polls.
    ///
    /// A caller that wants only the preview may still ignore the value; it owns
    /// no wasm memory and needs no `free()`.
    #[wasm_bindgen(js_name = pointerMove)]
    pub fn pointer_move(&self, x_px: f64, y_px: f64) -> Option<PointerReadout> {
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
            return None;
        }
        app.preview = app.acquire_at(x_px, y_px);
        app.pointer_readout()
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
