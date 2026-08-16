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
//! One of those snap kinds is the placement mode (`TOOL-141`): `Surface` is
//! armed through the same [`Aurora::setSnapKind`] the other kinds use — no
//! separate flag — and a pointer move over a projectable face (today: a
//! terrain heightfield) then resolves to the ground under the cursor instead
//! of the CPlane. What the mode *means* — a vertical projection at the
//! constrained footprint, composed with Ortho and Planar — is decided in
//! `command/acquire.rs`, where a test of it compiles (D40); what is here is
//! the toggle's crossing and the acquisition call it feeds.
//!
//! **Selection is a set** (`2.12`): many solids and many drawn curves, held in
//! [`App::selection`] (the anchor), [`App::selection_rest`] and
//! [`App::selected_curves`], read back through [`App::selected_objects`] and
//! written *only* by [`App::select_many`] — which is what keeps the three
//! stores in step without an enum `wasm_api/gumball.rs` would have to be edited
//! to read. [`App::select`] is that one writer with the operation fixed to
//! "this and nothing else", which is what its callers (`SelNone`, Escape, a
//! panel row, `Delete`, `Hide`) mean.
//!
//! Three things reach it: a plain click replaces, a **Shift**-click adds and a
//! **Ctrl**-click removes ([`SelectOp::from_modifiers`], the scheme D61
//! reserved Shift for), and a left-drag on empty space is the **marquee** D60
//! reserved — left to right taking what it encloses, right to left taking what
//! it touches ([`App::end_marquee`]). The rules for all of that are
//! [`aurora::pick`]'s, where a test of them compiles (D40); what is here is the
//! camera, the viewport and the document walk they run over. A **panel row**
//! is the fourth ([`Aurora::select_object`]), and it takes the same three
//! modifiers for the same meanings (`2.14`) — one scheme, so a user who learns
//! Shift in the viewport does not learn a second rule for the list.
//!
//! **The set crosses as two reads, because they answer two questions**
//! (`2.14`): [`Aurora::selection`] is the *anchor* — the current object, what
//! the gumball hangs on — and [`Aurora::selected_objects`] is the whole object
//! *membership*, which is what the panel highlights. [`Aurora::selectionCount`]
//! is the third and the only one that counts drawn curves.
//!
//! **What a move sends back is the pick's numbers** ([`PointerReadout`], `1.9`):
//! where the pointer resolved to, and how far and in what direction that is from
//! the rubber band's base point. It rides the move that computed them rather
//! than a second call, so invariant 6 is untouched — one crossing per pointer
//! event, none per frame — and every length in it is already in the document's
//! display unit, because the whole point of showing it is that it is the number
//! the user would type (`1.7`).
//!
//! **And the same move tells the session which way that band points** (`1.10`,
//! [`App::sync_aim`]), which is what makes the number the user would type an
//! answer: a bare `3.5` at a point prompt is 3.5 along the band. The direction
//! goes *in* on the event that computed it, exactly as the readout comes out on
//! it — one delta, one crossing, and the band the status bar states is the band
//! the keyboard walks.

use glam::{DVec2, DVec3};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use crate::scene::{ObjectId, SceneExt};
use aurora::camera::Ray;
use aurora::command::acquire::{aim_direction, ndc_from_pixels, Acquired, PointerView, Readout};
use aurora::command::session::{self, Answer};
use aurora::geometry::draw::{entry_corners, entry_for, holds_object, scene_curves, DocumentSolid};
use aurora::kernel::topo::SolidId;
use aurora::model::{DrawnCurve, DrawnCurveId, ElementId};
use aurora::pick::{
    marquee_points, marquee_segments, pixels_from_ndc, raycast_curves, Aabb, CurveHit, MarqueeMode,
    ScreenRect, DEFAULT_CURVE_RADIUS_PX,
};

use super::app::{App, Aurora};
use super::mirrors::{PromptState, SnapKind};
use super::objects::{handle_parts, ObjectHandle};
use super::set_value;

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
    /**
     * The resolved point as `[easting, northing, height]` in the projected
     * CRS, through the document's georeference (`F7b`) — the numbers a survey
     * drawing would state for the same point.
     *
     * `null` when the document has no georeference: there is then nothing to
     * convert through, and inventing an identity would state coordinates that
     * no survey agreed to. **Not in `unit`** — projected coordinates are
     * measured in the CRS's own length unit, which the georeference declares,
     * so the chrome labels them with the CRS name rather than the display
     * unit.
     */
    readonly site: Float64Array | null;
    /**
     * The name of the projected CRS `site` is stated in — the georeference's
     * own declaration, e.g. `"EPSG:25832"`. `null` whenever `site` is: the
     * pair answer one question, and a CRS with no coordinates through it is a
     * fact the bar would only mis-show.
     */
    readonly siteCrs: string | null;
}
"#;

#[wasm_bindgen]
extern "C" {
    /// The pointer's numeric readout: `{position, unit, distance, angle, site}` (`1.9`, `F7b`).
    ///
    /// A plain object rather than a `wasm_bindgen` class, for the reason
    /// `ObjectSummary` is one and one step stronger: this crosses on **every
    /// pointer move** and is parked in reactive state, so a class would owe a
    /// `free()` per move and leak one for every call that forgot.
    #[wasm_bindgen(typescript_type = "PointerReadout")]
    pub type PointerReadout;
}

impl PointerReadout {
    /// Build one readout. Not a `From`, because it composes five values that
    /// have no reason to be a tuple anywhere else in the crate
    /// (`ObjectSummary::new`'s reason).
    ///
    /// Every number here has already been converted; nothing about the display
    /// unit is decided at this level.
    fn new(
        position: DVec3,
        unit: &str,
        distance: Option<f64>,
        angle: Option<f64>,
        site: Option<(DVec3, &str)>,
    ) -> Self {
        let readout = js_sys::Object::new();
        set_value(
            &readout,
            "position",
            &js_sys::Float64Array::from(&position.to_array()[..]),
        );
        set_value(&readout, "unit", &JsValue::from_str(unit));
        set_value(&readout, "distance", &optional_number(distance));
        set_value(&readout, "angle", &optional_number(angle));
        set_value(
            &readout,
            "site",
            &match site {
                Some((point, _)) => js_sys::Float64Array::from(&point.to_array()[..]).into(),
                None => JsValue::NULL,
            },
        );
        set_value(
            &readout,
            "siteCrs",
            &match site {
                Some((_, crs)) => JsValue::from_str(crs),
                None => JsValue::NULL,
            },
        );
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
    ///
    /// **Returns the refusal the pick earned, when it earned one** (`2.15`) —
    /// the sentence a tool's commit refused with, from [`App::answer`]. `None`
    /// on every path that answers nothing: a selection click, a click while a
    /// number or a keyword is being asked for, and a pointer that resolves to no
    /// point at all. The three states the refusal must not be confused with are
    /// exactly those, and each of them leaves by its own `return` below.
    pub(super) fn click(&mut self, x_px: f64, y_px: f64, op: SelectOp) -> Option<String> {
        match self.session.mode() {
            session::Mode::AwaitingPoint => {}
            // Nothing is being asked for, so the click is a **selection**
            // (`4.1`): Rhino's rule, and the one the gumball needs, since the
            // widget has to attach to something. A plain click on nothing
            // clears it; a modified one keeps the set (`2.12`).
            session::Mode::Idle => {
                self.select_at(x_px, y_px, op);
                return None;
            }
            // A command is running and wants a number or a keyword. A click
            // answers neither, and selecting mid-command would change what the
            // running tool is about to operate on — so it does nothing at all.
            _ => return None,
        }
        // The pick a click names, recorded for `App::answer` to hand the
        // tool. Read at the one moment the thing is under the pointer — a
        // click that names none records none, and the tool's own refusal
        // says what that means. Only while that command is asking: every
        // other point prompt has no pick to record.
        let active = self
            .session
            .active_command()
            .and_then(|id| self.session.registry().get(id))
            .map(|spec| spec.name().to_string());
        match active.as_deref() {
            // `TOOL-262`: the contour under the click and the point on it.
            Some("ContourLabel") => {
                if let Some(hit) = self.curve_at(x_px, y_px) {
                    super::commands::set_contour_pick(hit.curve(), hit.point());
                }
            }
            // `TOOL-277`: the curve under the click and the nearest point
            // on it — the subject for the first prompt, the boundary for
            // the second. Same seam, same one-turn lifetime; which one the
            // pick means is the tool's own phase, not this file's to know.
            Some("Trim") | Some("Extend") => {
                if let Some(hit) = self.curve_at(x_px, y_px) {
                    super::commands::set_contour_pick(hit.curve(), hit.point());
                }
            }
            // `TOOL-215`: the host element under the click and the click's
            // world point — the wall a `Door`/`Window` opening is hosted in.
            // The element is resolved through the same entry walk the
            // selection uses, so a click on a hidden solid names nothing.
            Some("Door") | Some("Window") => {
                let element = self
                    .object_at(x_px, y_px)
                    .and_then(|object| entry_for(&self.solids, object).map(|entry| entry.element));
                if let Some(element) = element {
                    if let Some(acquired) = self.acquire_at(x_px, y_px) {
                        super::commands::set_host_pick(element, acquired.point());
                    }
                }
            }
            _ => {}
        }
        // Re-acquired here rather than read out of `self.preview`: a click may
        // arrive with no pointer move before it — a stylus tap, or a pointer
        // that entered the canvas already down — and answering with a stale
        // point would drop it where the cursor last *was*.
        let Some(acquired) = self.acquire_at(x_px, y_px) else {
            // The pointer is above the horizon with nothing in snap range. A
            // refusal, not a guess: any substitute is a point the user did not
            // indicate.
            return None;
        };
        // Held, not returned yet: the preview and the aim below are what this
        // pick leaves behind whether the tool committed, refused or asked
        // again, and a refusal that skipped them would leave a rubber band
        // running from a point no command holds any more.
        let refusal = self.answer(&Answer::Point(acquired.point()));

        self.preview = if self.session.mode() == session::Mode::AwaitingPoint {
            self.acquire_at(x_px, y_px)
        } else {
            None
        };
        // Re-seated with the preview, and for the same reason: `answer` moved
        // `last_point`, so the band this pick left behind runs from the point
        // just taken to the same cursor. Without it a typed distance after a
        // click would be refused until the user nudged the mouse (`1.10`).
        self.sync_aim();
        // A click's sentence is always a refusal — the pick that completed the
        // command is the one the kernel could refuse — so it collapses to the
        // bare sentence and keeps the error channel it always had (TOOL-275's
        // `Settled` split: the refusal/report difference lives in `settle`).
        refusal.into_sentence()
    }

    /// Resolve a pointer position, in device pixels within the viewport, to the
    /// point a pick there would take.
    ///
    /// Everything this does that is not DOM-shaped is
    /// [`aurora::command::acquire`]'s, which is where the snap-beats-Ortho
    /// precedence is written down and tested. What is left here is what only
    /// this file can do: read the viewport it was resized to, cast the ray from
    /// the camera it owns, and name the solids that are actually drawn.
    ///
    /// **The drawn curves need no such naming** (`3.12`): they are the
    /// document's, they are drawn straight from it every frame
    /// ([`App::curve_at`] says so for the pick), and the acquisition loop reads
    /// them from the same [`Snapshot`](aurora::command::history::Snapshot) this
    /// hands it. So a curve drawn a moment ago is snappable with no list to
    /// keep in step — which is exactly what `solids` below has to be, and why
    /// it is still passed.
    ///
    /// `None` when the pointer resolves to nothing — the pointer is above the
    /// horizon with no snap in range — which is a state the preview renders as
    /// "no rubber band" rather than as a point somewhere arbitrary.
    ///
    /// **The one-shot override is re-armed from the session on every call**
    /// (`TOOL-223`): the session's record is the override's home from the
    /// keystroke to the pick, and the [`Acquire`]'s copy is spent by every
    /// snap query, this preview included — so the wire is a re-arm, not a
    /// transfer. A preview move therefore shows the override on every frame,
    /// and the click that follows finds it armed exactly as the first move
    /// did. When the session holds no override the `Acquire` is told so too,
    /// which is what retires the armed state after the pick spends the
    /// session's record.
    pub(super) fn acquire_at(&mut self, x_px: f64, y_px: f64) -> Option<Acquired> {
        let (width_px, height_px) = self.viewport_px;
        let ndc = ndc_from_pixels(x_px, y_px, width_px, height_px)?;
        let ray = self.camera.ray_from_ndc(ndc, self.renderer.aspect())?;
        // What the pointer may snap to is what the document draws, which is this
        // list — not everything the `Topology` happens to hold. A solid dropped
        // for failing to tessellate is not on screen, and snapping to a shape
        // nobody can see is indistinguishable from a snap misfiring.
        let solids: Vec<SolidId> = self.solids.iter().map(|entry| entry.solid).collect();
        match self.session.oneshot() {
            Some(kinds) => self.acquire.arm_oneshot(kinds),
            None => self.acquire.clear_oneshot(),
        }
        self.acquire.point(
            &self.state,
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
    /// **The conversions do not happen here, and the chrome does none either.**
    /// The frame is the CPlane's and the unit is the document's, because those
    /// two are what `Session::place` reads an unprefixed typed coordinate in
    /// (`crate/src/command/session.rs#fn place`), and a readout that showed a
    /// world metre while the keyboard took a CPlane millimetre would confirm
    /// the wrong pick with a confident number. All three — the frame change, the
    /// unit conversion and the angle convention — are
    /// `crate/src/command/acquire.rs#pub fn measure`, where `cargo test` reaches
    /// them; `1.10` moved them there, because a `#[cfg(target_arch = "wasm32")]`
    /// module compiles no test of its own (**D40**) and until then the angle
    /// convention was pinned by nothing.
    ///
    /// What is left here is what only this file can do: read the document's
    /// display unit and build the JS object.
    pub(super) fn pointer_readout(&self) -> Option<PointerReadout> {
        let point = self.preview?.point();
        let unit = self.state.document.display_unit();
        let readout = Readout::measure(
            point,
            self.session.last_point(),
            self.session.cplane(),
            unit,
            &self.tol,
        );
        // The survey triple, through the georeference (`F7b`): the same point
        // the position field states, converted through `map_from_model` into
        // the projected CRS. `None` when there is no georeference — an absent
        // value, not an identity, so the chrome cannot state coordinates no
        // survey agreed to.
        let site = self
            .state
            .document
            .georef()
            .map(|map| (map.map_from_model(point), map.target_crs().name()));
        Some(PointerReadout::new(
            readout.position(),
            unit.abbreviation(),
            readout.distance(),
            readout.angle(),
            site,
        ))
    }

    /// Tell the session which way the rubber band points, so that a typed bare
    /// number is a distance along it (`1.10`).
    ///
    /// **Called wherever this file writes [`App::preview`], and derived from it
    /// rather than from a second acquisition**: the band the user is typing
    /// along has to be the band on screen, and a second snap query per pointer
    /// event could answer differently from the marker already drawn — the same
    /// rule [`App::pointer_readout`] follows, for the same reason.
    ///
    /// It therefore costs no ray cast and nothing per frame (invariant 6): one
    /// subtraction and one normalisation on the pointer event that had already
    /// resolved the point. `None` — no preview, no base point, or a delta too
    /// short to have a direction — is a session that refuses a typed number and
    /// says what would supply one.
    fn sync_aim(&mut self) {
        let direction = self.preview.and_then(|acquired| {
            aim_direction(self.session.last_point()?, acquired.point(), &self.tol)
        });
        self.session.set_aim(direction);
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
    /// **One of the two places the pointer ray crosses into render space** —
    /// it *was*, until `TOOL-226` removed the crossing here: `Scene::raycast`
    /// walks a heightfield object off its grid — which is model-space — and
    /// the flat meshes in render space, converting there; so the camera's
    /// own ray is what it takes now, and the render-origin conversion this
    /// method used to do happens inside, only for the half that needs it.
    /// (The bold sentence above is `1.9`'s 2026-08-11 correction, kept
    /// verbatim: its `PLAN.d` brief anchors on it, and the claim it records
    /// was true of the code it described — both crossings are
    /// `Scene::raycast`'s own now.)
    ///
    /// The grid half is fed by the closure: an object whose store slot
    /// records a [`GridPick`] answers with it plus the object's model-space
    /// placement (derived from the document solid's own transform, the same
    /// one [`solid_placement`] folds through the render origin for the
    /// draw), and every other object answers `None` and falls to the flat
    /// walk. The store cannot name the document's solids, which is why the
    /// pairing happens here at the boundary.
    ///
    /// This is `2.2`'s first caller. The walk is `draw_order`, so what can be
    /// selected is exactly what is drawn — a hidden object is not pickable
    /// because it is not in the walk, rather than because a second filter agrees
    /// with the first.
    pub(super) fn object_at(&self, x_px: f64, y_px: f64) -> Option<ObjectId> {
        let ray = self.pointer_ray(x_px, y_px)?;
        let origin = self.meshes.origin();
        let grids = |id: ObjectId| {
            let grid_pick = self.scene.grid_pick_of(id)?.clone();
            let transform = self
                .solids
                .iter()
                .find(|entry| entry.object == Some(id))?
                .transform;
            Some((grid_pick, glam::DMat4::from(transform)))
        };
        self.scene
            .raycast(&ray, origin, &grids, &self.tol)
            .map(|hit| hit.object())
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
    /// [`raycast_curves`](aurora::pick::raycast_curves) compares it against are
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
            // `scene_curves` (`TOOL-266`), not `Document::curves`: a curve a
            // recipe holds as its profile is already on screen as the solid
            // the recipe sweeps, so a click that reached it would name
            // linework the user never drew — and offer a `Delete` that
            // strands the recipe against `RegenError::MissingCurve`.
            scene_curves(&self.state.document)
                // A contour of a hidden Site is not pickable (`TOOL-142`):
                // the pick walk applies the same `curve_is_drawn` the frame
                // does, for `object_at`'s own reason — a curve the user cannot
                // see is not a curve a click can mean. `TOOL-272`'s stale
                // half rides the same rule: a contour the draw walk hid is
                // not a curve a click can mean either.
                .filter(|(id, _)| self.state.document.curve_is_drawn(*id))
                .filter(|(id, _)| !self.state.document.curve_is_stale(*id))
                .map(|(id, curve)| {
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
    pub(super) fn select_at(&mut self, x_px: f64, y_px: f64, op: SelectOp) {
        if let Some(hit) = self.curve_at(x_px, y_px) {
            self.select_many(&[], &[hit.curve()], op);
            return;
        }
        match self.object_at(x_px, y_px) {
            Some(object) => self.select_many(&[object], &[], op),
            // **A click on nothing clears only when it was unmodified.**
            // Clearing on a miss is Rhino's rule and the one users rely on to
            // *stop* operating on something. Under Shift or Ctrl it would be
            // the opposite of what was asked: a user building a selection of
            // six columns misses one by a pixel on the fifth and loses the
            // four they had. So a modified click on empty space does nothing
            // at all.
            None if op == SelectOp::Replace => self.select_many(&[], &[], op),
            None => {}
        }
    }

    /// Select exactly one object, or clear the selection entirely.
    ///
    /// [`App::select_many`] with the operation fixed, which is what every
    /// caller of this means: `SelNone`, Escape, the object panel's row,
    /// `Delete` and `Hide` all say "this and nothing else", curves included.
    pub(super) fn select(&mut self, object: Option<ObjectId>) {
        self.select_many(object.as_slice(), &[], SelectOp::Replace);
    }

    /// **The one writer of the selection** (`2.12`): apply `op` to the set with
    /// `objects` and `curves`.
    ///
    /// One function rather than one per operation because the three differ in
    /// what they do to membership and agree on everything else — the anchor
    /// invariants ([`App::selection`]), the discarded hover, the cancelled
    /// drag — and two copies of that tail would drift the first time either
    /// grew a step. It is also what makes "at most one *kind* is selected"
    /// stop being a rule maintained by remembering: `Replace` clears both
    /// stores, so a click on a curve deselects the solids without either
    /// caller saying so.
    ///
    /// **The anchor follows the pointer.** Every object named here becomes the
    /// anchor in turn, so after a Shift-click the gumball would hang on the
    /// object just clicked if the selection were back down to one, and after a
    /// marquee it is the last object the walk caught. The previous anchor joins
    /// the rest rather than being dropped.
    pub(super) fn select_many(
        &mut self,
        objects: &[ObjectId],
        curves: &[DrawnCurveId],
        op: SelectOp,
    ) {
        if op == SelectOp::Replace {
            self.selection_rest.clear(&mut self.selection);
            self.selected_curves.clear(&mut self.selected_curve);
        }
        match op {
            SelectOp::Replace | SelectOp::Add => {
                for &object in objects {
                    self.selection_rest.add(&mut self.selection, object);
                }
                for &curve in curves {
                    self.selected_curves.add(&mut self.selected_curve, curve);
                }
            }
            SelectOp::Remove => {
                for &object in objects {
                    self.selection_rest.remove(&mut self.selection, object);
                }
                for &curve in curves {
                    self.selected_curves.remove(&mut self.selected_curve, curve);
                }
            }
        }
        // Both are about the *old* selection: a highlight for a widget that no
        // longer exists, and a drag on an object that is no longer the subject.
        self.hover = None;
        // Discarded, not committed: the subject changed under the gesture, so
        // the gesture's own answer is no longer about the object the user is
        // holding. See [`App::cancel_drag`].
        self.cancel_drag();
    }

    /// Drop every selected handle the app no longer holds (`2.12`).
    ///
    /// Called from [`App::adopt_document_solids`], which is the one route from
    /// "the document changed" to "the app agrees", so an undo, a load, a
    /// `clearObjects` or a completed command cannot leave the set naming
    /// geometry that is gone. A generational handle makes a stale member
    /// *harmless* (invariant 7) — nothing resolves it — but not invisible: it
    /// would still be counted by [`App::selection_len`], which is what the
    /// chrome states to the user.
    ///
    /// **Liveness, not visibility.** `Scene::object_is_drawn` is false for the
    /// window between `clear_meshes` and the re-upload, which is exactly where
    /// [`App::resync`] calls the adoption from — pruning on it would empty the
    /// selection on every undo, one step before `follow_the_model` re-seats it.
    pub(super) fn prune_selection(&mut self) {
        let App {
            solids,
            state,
            selection,
            selection_rest,
            selected_curve,
            selected_curves,
            ..
        } = self;
        selection_rest.retain(selection, |object| holds_object(solids, object));
        selected_curves.retain(selected_curve, |curve| {
            state.document.curve(curve).is_some()
        });
    }

    /// Every selected object, the anchor first (`2.12`).
    ///
    /// The read that puts [`App::selection`] and [`App::selection_rest`] back
    /// together, so that no caller has to know the set is stored as an anchor
    /// and a remainder — see [`App::selection`] for why it is.
    pub(super) fn selected_objects(&self) -> impl Iterator<Item = ObjectId> + '_ {
        self.selection_rest.iter(self.selection)
    }

    /// How many things are selected, of both kinds — the number the chrome
    /// states after a marquee, and what `Delete` is about to act on.
    ///
    /// Counts handles, not live entries: [`App::prune_selection`] is what keeps
    /// the two the same, and it runs on every document change.
    pub(super) fn selection_len(&self) -> usize {
        self.selection_rest.len(self.selection) + self.selected_curves.len(self.selected_curve)
    }

    /// The live entries the selection names, anchor first.
    ///
    /// A search per member rather than one pass with a set: a selection is a
    /// handful of objects and `solids` is a document's worth, so this is cheap
    /// in the size that varies, and it yields in *selection* order — which is
    /// what puts the anchor's element first in [`App::selected_elements`], so a
    /// command that re-seats by element keeps the anchor the user chose.
    pub(super) fn selected_entries(&self) -> impl Iterator<Item = &DocumentSolid> + '_ {
        self.selected_objects()
            .filter_map(|object| entry_for(&self.solids, object))
    }

    /// The elements the object selection names, anchor first — what a tool is
    /// handed ([`Selection`](aurora::command::tools::Selection)) and what a
    /// completed command re-seats by.
    pub(super) fn selected_elements(&self) -> Vec<ElementId> {
        self.selected_entries().map(|entry| entry.element).collect()
    }

    /// The selected curves, in arena order — the other half of what a tool is
    /// handed, and what `Delete` walks.
    pub(super) fn selected_curve_ids(&self) -> Vec<DrawnCurveId> {
        self.selected_curves.iter(self.selected_curve).collect()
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
    /// selection instead: the viewport's own click-on-nothing rule, and like
    /// that rule it applies to an unmodified click alone (`op`, below).
    ///
    /// **`op` is the row click's modifier** (`2.14`), and the rules are
    /// [`App::select_at`]'s rather than a second set: a plain click replaces,
    /// Shift adds and Ctrl removes, and an unresolvable handle under a
    /// *modified* click does **nothing at all**. A user Shift-clicking a
    /// six-row selection who lands on a row an undo has since staled would
    /// otherwise lose the five they had, which is exactly the case the viewport
    /// refuses for a modified click on empty space.
    pub(super) fn select_by_handle(&mut self, index: u32, generation: u32, op: SelectOp) {
        let target = self
            .solids
            .iter()
            .filter_map(|entry| entry.object)
            .find(|object| object.index() == index && object.generation() == generation)
            .filter(|&object| self.scene.object_is_drawn(object));
        match target {
            Some(object) => self.select_many(&[object], &[], op),
            None if op == SelectOp::Replace => self.select(None),
            None => {}
        }
    }

    /// The entry for the selection's **anchor**, if it still names one.
    ///
    /// **Every gumball read goes through this, which is what makes a stale
    /// selection harmless.** An [`ObjectId`] is generational, so a selection
    /// held across a `clearObjects`, an undo or a load resolves to nothing
    /// rather than to whatever took its slot (invariant 7) — and the widget then
    /// simply is not drawn, instead of appearing on an unrelated object.
    ///
    /// The anchor alone, not the set: this is what `wasm_api/gumball.rs` reads
    /// and what the panel calls its *current* row, and both are about one
    /// object. Everything that acts on — or highlights — the whole selection
    /// walks [`App::selected_entries`], which is what [`Aurora::selected_objects`]
    /// answers from since `2.14`.
    pub(super) fn selected_entry(&self) -> Option<&DocumentSolid> {
        entry_for(&self.solids, self.selection?)
    }

    /// The selection's bounds in **model** space, with its drag transform
    /// applied — and `None` unless the selection is exactly one object.
    ///
    /// **That gate is this row's multi-selection decision for the gumball, and
    /// it is enforced here because every gumball read passes through this**
    /// (`App::gumball` is `self.selection_bounds()?`). A widget drawn at the
    /// centre of a set would move *one* member when dragged: `HandleDrag` holds
    /// a single [`ObjectId`], and `wasm_api/gumball.rs` belongs to `4.x`, so a
    /// pivot over many is that row's to build along with the drag that spends
    /// it. Showing one that silently moved a single object would be worse than
    /// showing none — the typed `Move` and `Copy` already transform the whole
    /// selection (`4.6` walks the slice), which is the honest route today.
    ///
    /// A selected *curve* closes it too, for the same reason it always has: the
    /// widget's drag calls `transform_solid`, and a curve is not a solid.
    ///
    /// Model space, not render space, because that is the space the widget's
    /// frame, its hit test and its drag deltas are all in — the render origin
    /// enters exactly once, on the way to the overlay ([`App::draw_gumball`]).
    ///
    /// **Eight corners through the transform, not two** — see
    /// [`entry_corners`], which is where that walk lives and is tested since
    /// `TOOL-56`.
    pub(super) fn selection_bounds(&self) -> Option<Aabb> {
        if self.selection_len() != 1 {
            return None;
        }
        let entry = self.selected_entry()?;
        Aabb::from_points(entry_corners(&self.state.topology, entry)?)
    }

    // -----------------------------------------------------------------------
    // The marquee (`2.12`, gesture reserved by D60)
    // -----------------------------------------------------------------------

    /// Start a marquee at a press on **empty space**, in device pixels. `false`
    /// when this press is not one.
    ///
    /// Two refusals, and both are about not stealing a gesture that means
    /// something else:
    ///
    /// - **Only while nothing is being asked for.** Mid-command a drag is the
    ///   camera's, and selecting would change what the running tool is about to
    ///   operate on — [`App::click`] refuses a click for the same reason.
    /// - **Only where the pointer is over nothing.** D60 reserved
    ///   left-drag-on-*empty* and deliberately left drag-on-object undecided, so
    ///   a press over a solid or a curve is refused here and the chrome's
    ///   existing meaning (orbit) stands. That is the whole of what makes the
    ///   marquee additive rather than a re-decision.
    ///
    /// The pick this costs is the same pick a click on that pixel would have
    /// done, once per press.
    pub(super) fn begin_marquee(&mut self, x_px: f64, y_px: f64) -> bool {
        self.marquee = None;
        if self.session.mode() != session::Mode::Idle {
            return false;
        }
        if !x_px.is_finite() || !y_px.is_finite() {
            return false;
        }
        if self.curve_at(x_px, y_px).is_some() || self.object_at(x_px, y_px).is_some() {
            return false;
        }
        self.marquee = Some(DVec2::new(x_px, y_px));
        true
    }

    /// Which rule the marquee as it now stands would catch by, or `None` when
    /// no marquee is running.
    ///
    /// The core answers this so the rubber band the chrome draws is styled from
    /// the rule that will actually be applied, rather than from a second copy of
    /// D60's left-to-right test living in the viewport component.
    pub(super) fn marquee_mode(&self, x_px: f64, y_px: f64) -> Option<MarqueeMode> {
        let from = self.marquee?;
        (x_px.is_finite() && y_px.is_finite())
            .then(|| MarqueeMode::from_drag(from, DVec2::new(x_px, y_px)))
    }

    /// Finish the marquee at `(x_px, y_px)` and apply what it caught. `false`
    /// when no marquee was running.
    ///
    /// The gesture is over either way — a release that catches nothing still
    /// ends it — and an unmodified marquee that caught nothing *replaces* the
    /// selection with nothing, which is the click-on-nothing rule applied to a
    /// rectangle the user dragged over empty space.
    pub(super) fn end_marquee(&mut self, x_px: f64, y_px: f64, op: SelectOp) -> bool {
        let Some(from) = self.marquee.take() else {
            return false;
        };
        let Some(rect) = ScreenRect::from_corners(from, DVec2::new(x_px, y_px)) else {
            return false;
        };
        let mode = MarqueeMode::from_drag(from, DVec2::new(x_px, y_px));
        let (objects, curves) = self.marquee_catch(&rect, mode);
        self.select_many(&objects, &curves, op);
        true
    }

    /// Abandon a marquee without applying it — the OS took the pointer, or the
    /// press turned out to be a click.
    pub(super) fn cancel_marquee(&mut self) {
        self.marquee = None;
    }

    /// What a rectangle catches: the drawn objects and the document's curves
    /// that fall to `mode`.
    ///
    /// **The rules are [`aurora::pick`]'s and the walk is this file's**, which is
    /// D40's split: what a `Window` means, what an unprojectable point means and
    /// which edge is inclusive are all tested on the host, while naming the
    /// candidates — the objects the frame actually draws, the curves the
    /// document holds — needs the scene and the camera that only exist here.
    ///
    /// Objects are tested by their **screen extents**, the projection of the
    /// eight corners of their model-space bounds with any live drag applied;
    /// curves by their **segments**, which is exact where extents would catch a
    /// diagonal line the rectangle passes beside.
    ///
    /// The walk is `solids` filtered by `object_is_drawn`, so what a marquee can
    /// catch is exactly what a click can pick and what the frame shows — a
    /// hidden object is not caught, for the same reason it is not pickable.
    fn marquee_catch(
        &self,
        rect: &ScreenRect,
        mode: MarqueeMode,
    ) -> (Vec<ObjectId>, Vec<DrawnCurveId>) {
        let (width_px, height_px) = self.viewport_px;
        let aspect = self.renderer.aspect();
        let project = |point: DVec3| {
            let ndc = self.camera.world_to_ndc(point, aspect)?;
            pixels_from_ndc(DVec2::new(ndc.x, ndc.y), width_px, height_px)
        };

        let objects = marquee_points(
            rect,
            mode,
            self.solids.iter().filter_map(|entry| {
                let object = entry.object.filter(|&id| self.scene.object_is_drawn(id))?;
                Some((object, entry_corners(&self.state.topology, entry)?))
            }),
            project,
        );
        let curves = marquee_segments(
            rect,
            mode,
            // `scene_curves` (`TOOL-266`) upstream of the drawn filter, the
            // same list the pick walk and the frame read: a recipe-held curve
            // is not caught, for its own `curve_at` reason — what a marquee
            // can catch is what the frame shows.
            scene_curves(&self.state.document)
                // The same drawn filter the objects half applies upstream
                // (`TOOL-142`): a hidden Site's contours are not caught, for
                // the same reason a hidden object is not — what a marquee can
                // catch is what the frame shows. The stale half with it
                // (`TOOL-272`): the draw walk hid it, so the marquee cannot
                // catch it.
                .filter(|(id, _)| self.state.document.curve_is_drawn(*id))
                .filter(|(id, _)| !self.state.document.curve_is_stale(*id))
                .map(|(id, curve)| {
                    // Irrefutable today, and written so that the day
                    // `DrawnCurve::Arc` is minted this stops compiling — the guard
                    // `draw_curves` and [`App::curve_at`] both keep, for the same
                    // reason: a marquee run over an arc's defining polygon would
                    // catch curves the rectangle is nowhere near.
                    let DrawnCurve::Polyline(polyline) = curve;
                    (id, polyline.segments())
                }),
            project,
        );
        (objects, curves)
    }
}

/// How a click or a marquee changes the selection (`2.12`).
///
/// **The modifier scheme this row was asked to record**, and it is Rhino's:
/// nothing replaces, **Shift** adds, **Ctrl** removes. Shift is already booked
/// for exactly this by D61 — which also explains why there is no Shift-*drag*
/// marquee: Shift+drag pans, and pan has to live somewhere on a two-button
/// mouse. A modified marquee is therefore reserved rather than bound (D12:
/// accepting a form later is backwards-compatible, withdrawing one is not), and
/// the keymap row is where an add-marquee chord would arrive.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum SelectOp {
    /// This and nothing else. A plain click, and the meaning every caller from
    /// before this row had.
    Replace,
    /// Add to what is selected — Shift.
    Add,
    /// Take out of what is selected — Ctrl.
    Remove,
}

impl SelectOp {
    /// What the modifiers held at the moment of the click ask for.
    ///
    /// **Ctrl wins when both are held.** A rule is needed either way — the two
    /// keys are physically easy to hold at once — and taking the narrower one
    /// means the chord cannot silently grow a selection the user was trying to
    /// trim. Neither is destructive, so this is a tie-break rather than a
    /// safety rule, and it is written down so both halves of the boundary agree
    /// on it.
    pub(super) fn from_modifiers(add: bool, remove: bool) -> Self {
        match (add, remove) {
            (_, true) => Self::Remove,
            (true, false) => Self::Add,
            (false, false) => Self::Replace,
        }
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
    ///
    /// **It also arms aim-and-type** (`1.10`): the direction this move resolved
    /// is handed to the session ([`App::sync_aim`]), so typing a bare number at
    /// the command line answers with the point that far along the band. A
    /// chrome that never calls this — or one that has called
    /// [`Aurora::clear_pointer`] since — leaves the session with no band, and a
    /// typed number is refused with a sentence saying so rather than resolved
    /// against a stale direction.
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
            app.sync_aim();
            return None;
        }
        app.preview = app.acquire_at(x_px, y_px);
        // The band the readout below states is the band a typed number walks
        // (`1.10`): one delta, computed once, told to the session and reported
        // to the chrome, so the two cannot disagree.
        app.sync_aim();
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
    /// [`ToolRunner`](aurora::command::tools::ToolRunner), so a command finished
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
    /// **A refusal the pick itself earned comes back in
    /// [`PromptState::error`]** (`2.15`), written the way
    /// [`Aurora::command_input`] writes a performed command's: the last pick of
    /// a command is the one the kernel can refuse — three near-collinear picks
    /// are no circle, a footprint the sweep cannot close is no solid — and it is
    /// also the pick after which no prompt remains to say so. Only on refusal,
    /// for `command_input`'s reason: on every other path the session's own
    /// message stands, and a click must not dismiss one it had nothing to do
    /// with.
    ///
    /// Does nothing outside `AwaitingPoint`, and nothing when the pointer
    /// resolves to no point at all — see [`App::click`]. The prompt still comes
    /// back, so a caller needs no second call to find out.
    /// **The modifiers are the selection's** (`2.12`): `add` is Shift and
    /// `remove` is Ctrl, and they are read only when the click is a selection —
    /// while a command is asking for a point, a pick is a pick whatever is
    /// held. Both are optional in TypeScript, exactly as `gumballDragBegin`'s
    /// `clone` is and for the reason recorded there: `pointerClick(x, y)` still
    /// compiles and still means the plain click, so a caller adopts the
    /// modified forms by passing an argument rather than by being broken until
    /// it does.
    #[wasm_bindgen(js_name = pointerClick)]
    pub fn pointer_click(
        &self,
        x_px: f64,
        y_px: f64,
        add: Option<bool>,
        remove: Option<bool>,
    ) -> PromptState {
        let mut app = self.inner.borrow_mut();
        let op = SelectOp::from_modifiers(add.unwrap_or(false), remove.unwrap_or(false));
        let refusal = app.click(x_px, y_px, op);
        let mut prompt: PromptState = app.session.prompt_state().into();
        if refusal.is_some() {
            prompt.error = refusal;
        }
        prompt
    }

    /// Begin a marquee at a press on empty space, in **device pixels**. `false`
    /// when the press is not one — over an object or a curve, or with a command
    /// asking for a point — and the caller's own gesture (orbit, pan) stands
    /// (`2.12`, D60).
    ///
    /// **Asked once, on the press, and its answer decides the gesture** — the
    /// shape `gumballDragBegin` established: a fast drag that leaves the
    /// pointer over an object still marquees, because re-deciding mid-gesture
    /// is the defect that shape prevents. The chrome offers the press to the
    /// gumball first, then here.
    #[wasm_bindgen(js_name = marqueeBegin)]
    pub fn marquee_begin(&self, x_px: f64, y_px: f64) -> bool {
        self.inner.borrow_mut().begin_marquee(x_px, y_px)
    }

    /// How the marquee as it now stands would catch: `true` for a window
    /// (wholly enclosed, dragged left to right), `false` for a crossing
    /// (touched, dragged right to left), `undefined` when no marquee is
    /// running.
    ///
    /// **The rubber band is the chrome's to draw and the rule is the core's to
    /// decide** (`2.12`). The rectangle is two pointer positions and a border,
    /// which is presentation and crosses nothing per frame; which of the two
    /// rules it stands for is D60's, so it is answered here rather than
    /// re-derived from the sign of `dx` in a component — two copies of that test
    /// is a viewport whose outline says "enclosed" while the release takes
    /// everything it touched.
    #[wasm_bindgen(js_name = marqueeTo)]
    pub fn marquee_to(&self, x_px: f64, y_px: f64) -> Option<bool> {
        self.inner
            .borrow()
            .marquee_mode(x_px, y_px)
            .map(|mode| mode == MarqueeMode::Window)
    }

    /// Finish the marquee and select what it caught, in **device pixels**.
    /// `false` when no marquee was running.
    ///
    /// `add`/`remove` are [`Aurora::pointer_click`]'s modifiers and mean the
    /// same thing; today the chrome passes neither, because Shift+drag is the
    /// pan gesture (D61) and a modified marquee is reserved rather than bound
    /// — the arguments exist so binding one later is a chrome change alone.
    ///
    /// The chrome re-reads [`Aurora::selection`] afterwards rather than
    /// assuming what took (D1: pull, never push).
    #[wasm_bindgen(js_name = marqueeEnd)]
    pub fn marquee_end(
        &self,
        x_px: f64,
        y_px: f64,
        add: Option<bool>,
        remove: Option<bool>,
    ) -> bool {
        let op = SelectOp::from_modifiers(add.unwrap_or(false), remove.unwrap_or(false));
        self.inner.borrow_mut().end_marquee(x_px, y_px, op)
    }

    /// Abandon a marquee without applying it: the OS took the pointer
    /// (`pointercancel`), or the press turned out to be a click.
    ///
    /// Idempotent, so the chrome can call it on every gesture end without
    /// knowing whether one was running.
    #[wasm_bindgen(js_name = marqueeCancel)]
    pub fn marquee_cancel(&self) {
        self.inner.borrow_mut().cancel_marquee();
    }

    /// How many things are selected, objects and curves together (`2.12`).
    ///
    /// The one number the chrome needs about a set it does not otherwise hold:
    /// after a marquee, "six selected" is the difference between a gesture that
    /// worked and one that caught a seventh object behind the wall. The handles
    /// themselves stay in the core — [`Aurora::selection`] answers with the
    /// anchor, which is what the panel highlights — so nothing here owes a
    /// `free()`.
    ///
    /// **It is also the toolbar's gate** (`4.13`): `Move` and `Copy` are closed
    /// on `selectionCount() === 0`, because this is the only read that counts
    /// drawn curves — [`Aurora::selection`] is the anchor solid and is
    /// `undefined` while a curve is selected, which would close the buttons on
    /// a subject `command/tools/transform.rs` translates happily. So a zero
    /// here means "nothing to transform", and narrowing this to solids would
    /// grey a movable curve out rather than merely miscount.
    #[wasm_bindgen(js_name = selectionCount)]
    pub fn selection_count(&self) -> usize {
        self.inner.borrow().selection_len()
    }

    /// Forget where the pointer was: the cursor left the canvas, or a camera
    /// drag started.
    ///
    /// Without it the last rubber band stays on screen, anchored to a cursor
    /// that is no longer there — and while orbiting it would swing around the
    /// model as though it were geometry.
    #[wasm_bindgen(js_name = clearPointer)]
    pub fn clear_pointer(&self) {
        let mut app = self.inner.borrow_mut();
        app.preview = None;
        // The band goes with the preview: with the cursor off the canvas there
        // is nothing to aim along, so a typed bare number is refused with the
        // sentence that says why rather than resolved along a direction the
        // user can no longer see (`1.10`).
        app.sync_aim();
    }

    /// The selection's **anchor** object, or `undefined` when no object is
    /// selected (`4.1`, and see [`App::selection`] since `2.12`).
    ///
    /// One handle, not the set: this answers the question "which object is
    /// **current**" — the row the panel shows as the anchor, and the object
    /// `wasm_api/gumball.rs` hangs its widget on. Which objects are *members*
    /// is [`Aurora::selected_objects`], added beside this rather than in place
    /// of it (`2.14`, and the widening this doc reserved): an added export
    /// breaks no caller where a changed signature breaks every one (D12), and
    /// the two answers are different questions rather than two spellings of
    /// one.
    ///
    /// Selection happens through [`Aurora::pointer_click`] — while no command
    /// is running, a click selects what is under it, Shift adds, Ctrl removes,
    /// and a plain click on nothing clears — through the marquee
    /// ([`Aurora::marquee_end`]), and, since `2.5`, through the typed
    /// `SelAll`/`SelNone`.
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

    /// **Every selected object, the anchor first** (`2.14`).
    ///
    /// The read the object panel highlights from: `2.12` made the selection a
    /// set, and until this export the panel could ask only for the anchor
    /// ([`Aurora::selection`]) and a count ([`Aurora::selectionCount`]) — so a
    /// marquee over six columns lit one row, and the list gave no way to tell
    /// what `Delete` was about to take.
    ///
    /// **Handles, not summaries.** The panel already resolves a handle to its
    /// row (it is keyed by one), so a list of handles is what a highlight, a
    /// future multi-edit of name or colour (`2.8`/`2.11` applied to many) and a
    /// selection filter all want; a list of summaries would be a second copy of
    /// [`Aurora::listObjects`]' rows going stale against it (D12 room).
    ///
    /// **Objects only.** A selected drawn curve is not in this list, for the
    /// reason it is not in the panel: the panel lists solids. The number that
    /// counts both kinds is [`Aurora::selectionCount`], which is what the
    /// viewport hint states and what the toolbar gates on — so this list being
    /// empty does *not* mean nothing is selected.
    ///
    /// Only live, resolvable members, exactly as [`Aurora::selection`] answers
    /// `undefined` for a stale anchor: a handle held across an undo or a
    /// `clearObjects` names nothing, and reporting it would put a row in the
    /// panel's highlight that the document no longer has. Plain values, so
    /// nothing here owes a `free()`.
    #[wasm_bindgen(js_name = selectedObjects)]
    pub fn selected_objects(&self) -> Vec<ObjectHandle> {
        let app = self.inner.borrow();
        app.selected_entries()
            .filter_map(|entry| entry.object)
            .map(ObjectHandle::from)
            .collect()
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
    /// The chrome re-reads [`Aurora::selection`] and
    /// [`Aurora::selected_objects`] afterwards rather than assuming the
    /// argument took (D1: pull, never push).
    ///
    /// **The modifiers are [`Aurora::pointer_click`]'s** (`2.14`): `add` is
    /// Shift and `remove` is Ctrl, they mean what they mean in the viewport
    /// ([`SelectOp`]), and a modified row click that resolves to nothing does
    /// nothing rather than clearing. Both are optional in TypeScript for the
    /// reason `pointerClick`'s are: `selectObject(id)` still compiles and still
    /// means "this and nothing else", so a caller adopts the modified forms by
    /// passing an argument rather than by being broken until it does (D12).
    #[wasm_bindgen(js_name = selectObject)]
    pub fn select_object(&self, id: ObjectHandle, add: Option<bool>, remove: Option<bool>) {
        let mut app = self.inner.borrow_mut();
        let op = SelectOp::from_modifiers(add.unwrap_or(false), remove.unwrap_or(false));
        match handle_parts(&id) {
            Some((index, generation)) => app.select_by_handle(index, generation, op),
            // A malformed handle is the same non-answer as a stale one, and it
            // takes the same rule: it clears a plain click's selection and
            // leaves a modified one's alone.
            None if op == SelectOp::Replace => app.select(None),
            None => {}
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
    /// there is no separate flag ([`SnapKindSet::EMPTY`](aurora::snap::SnapKindSet::EMPTY)).
    ///
    /// `Surface` is the placement mode (`TOOL-141`): armed, a free click over
    /// a terrain face resolves to the ground; disarmed — the shipped state —
    /// the CPlane answers as before. Same toggle, same preview invalidation:
    /// arming or disarming changes what a stationary pointer would resolve
    /// to, so the preview is dropped and the next move re-acquires.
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
        app.sync_aim();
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
