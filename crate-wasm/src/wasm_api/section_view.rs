//! The live-view half of `TOOL-152`'s section derivation (`TOOL-204`): which
//! stored section the viewport is cut by, resolved from the document every
//! frame and handed to the renderer as one model-space plane.
//!
//! **One derivation, two consumers, and this is the second.** `TOOL-152` cut
//! the *drawing* half: `Section Name=A` stores a name plus a frame on
//! [`Document::sections`], and the DXF export draws that cut. The defect the
//! incumbents ship (Rhino: `ClippingPlane` is display-only, `Section` bakes
//! static curves) is that the two drift; here they cannot, because both read
//! the same list. This module is the read the view makes: the newest entry of
//! [`Document::sections`], as a plane [`Renderer::active_clip`] uploads with
//! the frame — so the viewport and the next DXF are the same cut by
//! construction, not by two code paths happening to agree.
//!
//! **Which section is live: the newest.** The document's list is insertion
//! order (`document.rs` says the order is the export's), a name is not unique
//! within it, and `Section Name=A` **appends** — so the list is also the
//! answer to "what did the user last cut". Re-cutting a name moves that view
//! to the new position rather than asking the user to manage an active
//! marker; undoing the append restores the previous cut, which is the
//! behaviour undo of a view state should have; and `remove_sections_named`
//! dropping the live one falls back to whatever remains — including `None`,
//! which is an unclipped view, never an error. A picker over the stored
//! sections is additive on top of this read, not instead of it, and is
//! deliberately not here: the brief's scope is the derivation.
//!
//! # The change detector is the document revision
//!
//! The resolution itself is two field reads and costs nothing; what would
//! cost is a frame where the renderer's clip and the document's list
//! disagree. [`Document::document_revision`] moves on every mutation, so
//! comparing it against the revision this module last resolved at is the
//! whole freshness test — the same construction `UniformKey` uses for the
//! scene's meshes, one document over. The `App` field is [`ClipView`], and
//! [`App::sync_clip_view`] is the render loop's one call into this file.
//!
//! Not in the kernel, and not tested from the host: which of a document's
//! sections the *view* shows is boundary policy, and the pure half of the
//! derivation — the plane's folding into render space — lives in
//! [`Globals::new`](aurora::uniforms::Globals::new) where `cargo test`
//! reaches it (D40's rule, applied before the code is written rather than
//! after a test was found never to have run).

use aurora::cplane::CPlane;
use glam::DVec3;

use super::app::App;

/// Which stored section the viewport is cut by, and when it was resolved.
///
/// The `clip` is the plane in **model** space — a point on it and the unit
/// normal pointing toward the kept side — or `None` when the document stores
/// no section at all, which is the common case and costs the shader nothing
/// (`Globals::new` uploads the keep-everything constant for it).
#[derive(Clone, Copy)]
pub(super) struct ClipView {
    /// [`Document::document_revision`] at the resolution this `clip` came
    /// from. Compared, never incremented: a stale value is the whole signal,
    /// which is why the type needs no invalidation state of its own.
    revision: u64,
    /// The live cut as `(point, normal)`, `None` when nothing is stored.
    clip: Option<(DVec3, DVec3)>,
}

impl ClipView {
    /// What a fresh app holds: resolved at the empty document's revision, so
    /// the first `sync` compares equal and does no work. `None` is then the
    /// honest answer — an empty document stores no section.
    pub(super) const fn new() -> Self {
        Self {
            revision: 0,
            clip: None,
        }
    }
}

/// The section plane one stored frame describes: its own XY plane is the cut
/// (`document.rs`'s `sections` doc), so the plane passes through the frame's
/// origin and keeps the side the frame's **+Z** points away from.
///
/// The kept side is *below* the cut plane in the frame's own terms — the
/// side the building stands on when the frame is a level — so the uploaded
/// normal is `-z_axis`: a section frame tipped the other way cuts the other
/// side, which is the control the user has. `CPlane` guarantees the axis is
/// unit, so the value is ready for [`Renderer::active_clip`] as it stands.
fn clip_of(frame: &CPlane) -> (DVec3, DVec3) {
    (frame.origin(), -frame.z_axis())
}

impl App {
    /// Bring [`Renderer::active_clip`] level with [`Document::sections`],
    /// doing nothing at all while the document has not moved.
    ///
    /// Called once per frame from the render loop, before the draw — the same
    /// position [`App::rebuild_overlay`] holds, and for its reason: the
    /// renderer is handed what it draws and never reaches into the document
    /// itself. An unchanged revision skips even the read of the list, which
    /// is the idle orbit's whole cost here.
    ///
    /// Mutations of the document outside a `Snapshot` replacement move the
    /// revision; a wholesale replacement — undo, load — may legitimately
    /// return the counter to a *smaller* value, so the test is inequality,
    /// not ordering. `wrapping_add` on the document side makes equality the
    /// only meaningful comparison anyway.
    pub(super) fn sync_clip_view(&mut self) {
        let revision = self.state.document.document_revision();
        if revision == self.clip_view.revision {
            return;
        }
        self.clip_view = ClipView {
            revision,
            // The newest entry wins — the module header says why. `sections`
            // yields insertion order, so that is the last one.
            clip: self
                .state
                .document
                .sections()
                .last()
                .map(|(_, f)| clip_of(&f)),
        };
        self.renderer.active_clip = self.clip_view.clip;
    }
}
