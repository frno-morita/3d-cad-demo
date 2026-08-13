//! The construction plane, as the toolbar names it: the reads that answer
//! "which construction plane am I on" and "which ones can I pick".
//!
//! This module exists because of `mod.rs`'s own map: a new export goes in the
//! domain it belongs to, and these two reads belong to the CPlane domain, not
//! to `mirrors.rs` — which is the D29 mirrors, a pure type's JS-facing twin,
//! `From` both ways. `5.4` put them there on purpose rather than widen its
//! `files:` column mid-session, and `TOOL-121` is the row that moves them.
//! `CPlaneKind` and `CPlaneSummary` are boundary types the same as
//! `mirrors.rs`'s `Adopt`: there is no pure declaration behind them
//! because the kernel deliberately has none — `crate/src/cplane.rs` records
//! that a [`CPlane`] carries no name and no id, so "which of these kinds a
//! frame is" is a question about the document a frame is being read against,
//! not a property of the frame.
//!
//! Two rows reach for this surface next: `5.3` (the grid follows the CPlane)
//! needs the active frame's transform at the boundary, and `TOOL-106` adds a
//! second source of named frames whose rows go through [`Aurora::list_cplanes`].
//! Both land here as additions, which is the ownership chain `TOOL-64` split
//! `mirrors.rs` to break.

use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use aurora::cplane::CPlane;

use super::app::{App, Aurora};
use super::set_value;

/// What the readout calls the world XY frame.
///
/// It is also the keyword `CPlane World` takes
/// (`crate/src/command/tools/cplane.rs#WORLD`), and the coincidence is worth
/// naming rather than relying on: this is a **label**, chosen because it is what
/// the frame is called in every CAD package the user has come from, while the
/// keyword is command syntax the chrome sends. Neither reads the other, and a
/// row that renames the keyword must not silently rename this.
const WORLD_LABEL: &str = "World";

/// What the readout calls a frame the document cannot name.
///
/// Short on purpose — `Toolbar.svelte` records that the header bar already fills
/// a 1440 px window, and this string sets the width of a control that is never
/// empty. "Custom" is the word AutoCAD and Revit put on an unnamed working
/// plane, so it is the one a user arrives already knowing.
const CUSTOM_LABEL: &str = "Custom";

/// Which kind of construction plane a [`CPlaneSummary`] describes.
///
/// **Boundary-only, so it is not a D29 mirror and owes no `MIRRORS` row** —
/// `Adopt`'s case rather than `SnapKind`'s. There is no pure declaration
/// behind it because the kernel deliberately has none: `crate/src/cplane.rs`
/// records that a [`CPlane`] carries **no name and no id**, precisely so that
/// naming frames stayed additive, and "which of these three a frame is" is
/// therefore a question about the *document* a frame is being read against, not
/// a property of the frame. If a `FrameRef` ever lands in the kernel this
/// becomes a mirror and gains its row.
///
/// **An enum rather than a nullable name**, for `PromptKey`'s reason: the
/// chrome would otherwise have to read `name === null` as "world or custom,
/// work out which from the label", which is string-sniffing across an ABI. It
/// switches on this instead, and the switch stays total when a fourth kind
/// lands — a per-viewport frame is the one already on the roadmap (**D12**).
///
/// The variants and their order are the JS ABI — see the note above the other
/// enums in `mirrors.rs`.
#[wasm_bindgen]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum CPlaneKind {
    /// The world XY frame: what a document starts on and what `CPlane World`
    /// returns to. Never a row in the document's list — the document stores
    /// named frames, and this is the frame every document has.
    World,
    /// A frame the document knows by name, which `CPlane Name=<label>`
    /// restores.
    Named,
    /// A frame the document cannot name: three picked points, an object's face,
    /// an elevation off one of the above. Reportable, not selectable.
    Custom,
}

/// The TypeScript the chrome sees for [`CPlaneSummary`].
///
/// Hand-written for the reason `wasm_api/objects.rs` states for `ObjectSummary`
/// and pinned by the same test: every field named here must be one this file
/// writes, and every key it writes must be declared here.
#[wasm_bindgen(typescript_custom_section)]
const CPLANE_SUMMARY_TS: &str = r#"
/**
 * One construction plane, as the toolbar names it: a plain value, with no
 * `free()` and nothing to keep alive.
 *
 * Deliberately the same shape whether it describes the active plane or a row of
 * the document's list, because the toolbar's indicator and its selector are one
 * control: the row that is `active` is the one the indicator shows.
 */
export interface CPlaneSummary {
    /**
     * Which kind of plane this is — and, for `Named`, the guarantee that
     * `label` is a name `CPlane Name=` resolves against.
     */
    readonly kind: CPlaneKind;
    /**
     * What to call it on screen.
     *
     * `label` rather than `name`, matching `LevelSummary.label`: it is "what the
     * model calls this thing" for a `Named` plane and a word this crate chose
     * for the other two, and one spelling across the boundary is worth more
     * than a field that is a name only two-thirds of the time.
     */
    readonly label: string;
    /**
     * Whether this is the plane geometry is being drawn on right now.
     *
     * **Decided in Rust, and it has to be**: a frame carries no identity, so
     * "is this row the active one" is a comparison against the document's list
     * in the document's own order — the same order `CPlane Name=` resolves in.
     * Two levels at one elevation have *equal* frames, so comparing labels here
     * would tick both.
     */
    readonly active: boolean;
}
"#;

#[wasm_bindgen]
extern "C" {
    /// One construction plane the toolbar can show or offer:
    /// `{kind, label, active}`.
    ///
    /// A plain object rather than a `#[wasm_bindgen] pub struct`, for
    /// `LevelSummary`'s reason (`wasm_api/commands.rs`): a class crosses as a
    /// pointer into linear memory with a `free()` owed per row per refresh, and
    /// these rows are parked in a reactive list.
    #[wasm_bindgen(typescript_type = "CPlaneSummary")]
    pub type CPlaneSummary;
}

impl CPlaneSummary {
    /// Build one row. Not a `From`, for `LevelSummary::new`'s reason: it
    /// composes three values that are not a triple anywhere else in the crate.
    fn new(kind: CPlaneKind, label: &str, active: bool) -> Self {
        let summary = js_sys::Object::new();
        // A C-like `wasm_bindgen` enum *is* its discriminant on the JS side —
        // `mirrors.rs`'s module header says so — and the interface above
        // declares the field as `CPlaneKind`, so the chrome reads the enum it
        // was given rather than a number it has to decode.
        set_value(&summary, "kind", &JsValue::from(kind));
        set_value(&summary, "label", &JsValue::from_str(label));
        set_value(&summary, "active", &JsValue::from_bool(active));
        summary.unchecked_into()
    }
}

/// Where the active plane sits in the document's named frames: its index in
/// `Document::named_frames` order, and the name at that index.
///
/// **The one resolution, so the indicator and the list cannot disagree.** Both
/// exports below call this; if the readout said "Level 2" while no row of the
/// dropdown was ticked, the control would read as broken, and two copies of a
/// frame comparison is exactly how that happens.
///
/// **Named frames are tried before the world frame, and the order is a
/// decision.** `CPlane::world()` and a level at elevation zero are the *same
/// value* — `Level::frame` is `CPlane::world().elevate(elevation)`, and
/// elevating by zero moves nothing — so on a document with a ground-floor level
/// the two readings are indistinguishable and one of them has to win. The named
/// one does, for two reasons: picking `Ground Floor` from the dropdown and
/// watching the readout snap back to `World` looks like a control that does not
/// work, and "you are drawing on Ground Floor" is a truer sentence about a plane
/// through z = 0 in a building model than "you are drawing on the world plane".
/// A document with no level at the active elevation still reads `World`, which
/// is every fresh document.
///
/// Names are **not unique** (`model/document.rs` says so), and the index is what
/// keeps that honest here: the tick lands on one row rather than on every row
/// sharing a name. It can still land on a *different* row than the one clicked,
/// because `CPlane Name=` resolves duplicates to the first in the same order —
/// which is the control doing exactly what typing does, refusals and all.
fn active_named_frame(app: &App) -> Option<(usize, String)> {
    let active = *app.session.cplane();
    app.state
        .document
        .named_frames()
        .enumerate()
        .find(|(_, (_, frame))| *frame == active)
        .map(|(index, (name, _))| (index, name.to_owned()))
}

#[wasm_bindgen]
impl Aurora {
    /// The construction plane geometry is being drawn on, named.
    ///
    /// A pull, like every other read at this boundary (**D1**): the chrome asks
    /// after doing something that could have changed it. That is more paths than
    /// a toggle has — the typed `CPlane` command, the three viewport picks that
    /// finish `CPlane ThreePoint`, and a `Level` command or an undo that renames
    /// the frame under it without moving it — which is why the chrome hangs this
    /// on its model-change hook rather than on the setter it does not have.
    ///
    /// **Never `Aurora::set_cplane`.** There is no such export and this row does
    /// not add one: the plane changes by running a command, so a second door
    /// into it would be a second copy of the tool's state machine (invariant 6).
    ///
    /// `active` is always `true` here — this *is* the active one — and the field
    /// is on the type so that one shape serves the indicator and the list.
    #[wasm_bindgen(js_name = activeCPlane)]
    pub fn active_cplane(&self) -> CPlaneSummary {
        let app = self.inner.borrow();
        match active_named_frame(&app) {
            Some((_, name)) => CPlaneSummary::new(CPlaneKind::Named, &name, true),
            // Exact equality, which `crate/src/cplane.rs` pins the world frame
            // for: `CPlane::world()` stores `DVec3::ZERO`, `X`, `Y`, `Z`
            // verbatim, so this is a comparison of exact constants rather than
            // one of the tolerant tests invariant 4 governs.
            None if *app.session.cplane() == CPlane::world() => {
                CPlaneSummary::new(CPlaneKind::World, WORLD_LABEL, true)
            }
            None => CPlaneSummary::new(CPlaneKind::Custom, CUSTOM_LABEL, true),
        }
    }

    /// Every construction plane the document knows by name, in the order
    /// `CPlane Name=` resolves them.
    ///
    /// `Document::named_frames` verbatim, which is what makes this list survive
    /// the second source `TOOL-106` adds: today every entry is a level, and a
    /// stored name-to-frame map joins them there rather than here.
    ///
    /// **The world frame is not in it**, because the document does not hold it —
    /// every document has it, and `"World"` is not a reserved name, so a level
    /// may legitimately be called that. The chrome offers `CPlane World` as its
    /// own control for the same reason its toolbar offers `Line`: it is a
    /// command a user could type.
    ///
    /// Derived on every call, so it covers every way a frame can arrive or leave
    /// — the `Level` command, an undo, a loaded file — rather than only the one
    /// that created it. Named frames are document state and therefore *are* in
    /// the undo ring, so an undo can empty this list while the active plane
    /// stays where it is; [`active_cplane`](Self::active_cplane) then reports
    /// `Custom`, which is the honest answer and the reason that kind exists.
    #[wasm_bindgen(js_name = listCPlanes)]
    pub fn list_cplanes(&self) -> Vec<CPlaneSummary> {
        let app = self.inner.borrow();
        let active = active_named_frame(&app).map(|(index, _)| index);
        app.state
            .document
            .named_frames()
            .enumerate()
            .map(|(index, (name, _))| {
                CPlaneSummary::new(CPlaneKind::Named, name, active == Some(index))
            })
            .collect()
    }
}
