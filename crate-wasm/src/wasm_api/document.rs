//! Save, load, the dirty flag, and the unit the document is read in.
//!
//! # Save and load: this file moves bytes and mints the two values `persist`
//! cannot (`F2`)
//!
//! [`newDocument`](Aurora::new_document), [`saveDocument`](Aurora::save_document)
//! and [`loadDocument`](Aurora::load_document) are the whole of the persistence
//! boundary — PERSISTENCE.md's layer B, and nothing more than a call into
//! [`aurora::persist`], which is pure and host-tested. **No format knowledge is
//! on either side of this line**: not here, and emphatically not in TypeScript,
//! because the moment a second parser exists every schema change costs twice
//! (§7.1).
//!
//! Four things are genuinely this file's, and each is here because `persist`
//! cannot have it:
//!
//! * **The identity and the clock.** `persist` compiles to
//!   `wasm32-unknown-unknown`, where `SystemTime::now` panics and there is no
//!   entropy at all, so a [`DocumentId`] and a [`Timestamp`] can only arrive
//!   from outside. They arrive as *arguments* — `crypto.randomUUID()` and
//!   `Date.now()` are the caller's, not read behind its back — which keeps this
//!   file free of hidden impurity and keeps the values inspectable at the one
//!   place they enter. The id is minted **once per document and kept**
//!   (§4.3.6): re-minting per save forks the lineage a future service does
//!   compare-and-swap on, so it lives in [`App::head`] and only
//!   `newDocument`/`loadDocument` may replace it — and since `F3c` it reads
//!   back out through [`documentId`](Aurora::document_id), because a caller
//!   that keys durable storage by the open document has to be able to *ask*
//!   which document that is rather than remember what it last handed in.
//! * **The feature counter.** [`Head::next_feature`] is written from
//!   [`App::features`] on the way out and restored into it on the way in. Not
//!   bookkeeping: `decode` refuses a file whose counter is not past every
//!   [`FeatureId`](aurora::kernel::topo::id::FeatureId) in it, because loading
//!   one would mint a [`PersistentName`](aurora::kernel::topo::id::PersistentName)
//!   that already names an entity. Forget either half and the failure is a file
//!   that saved without complaint and will not open.
//! * **What a load invalidates.** Everything derived from the *old* topology,
//!   which is everything: [`App::solids`] holds [`SolidId`]s into arenas that no
//!   longer exist. See [`App::adopt_file`].
//! * **The dirty flag**, as a comparison rather than a bit — see
//!   [`App::saved`] — and, since `F3b`, *what it is compared against*: every
//!   byte source comes through `loadDocument`, and an [`Adopt`] argument says
//!   whether they are a file that exists (clean) or work no file holds
//!   (modified, until saved).
//!
//! **A refusal crosses as a thrown JavaScript `Error` carrying the pure error's
//! `Display` text**, which is written for a reader who has just failed to open a
//! drawing ("this file was written by a newer Aurora" and "this file is damaged"
//! are different sentences, and `persist::LoadError` keeps them apart precisely
//! so). It is deliberately **not** a D29 mirror enum, and that is a decision
//! rather than an omission: [`LoadError`](aurora::persist::LoadError) has
//! twenty-eight variants carrying payloads, which a `wasm_bindgen` C-like enum
//! cannot express at all, so any crossing type would be a *coarser*
//! classification — and the function mapping twenty-eight variants onto it is
//! logic, which D40 forbids putting in a wasm-gated file where no `#[cfg(test)]`
//! module is ever compiled. The row that first needs the chrome to **branch** on
//! a refusal adds that classifier in `persist`, where it can be tested, and
//! mirrors it here. Throwing an `Error` rather than a string is what leaves room
//! for it (**D12**): a thrown object can gain a field, a thrown string cannot
//! become one.
//!
//! **The display unit is here rather than with the command that sets it**
//! (`1.6`, `1.7`): what unit a document is read and written in is document
//! state — [`Aurora::display_unit`] and [`Aurora::display_unit_scale`] are
//! reads of it, and the panel that shows the unit and the parser that scales a
//! bare number both ask this side. The `Units` *command* — the prompt and the
//! keyword it applies — belongs to [`commands`](super::commands), which is
//! where every other performed command lives.

use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use aurora::command::history::{History, Snapshot};
use aurora::command::tools::FeatureSeq;
use aurora::kernel::tess::{ChordBudget, RenderOrigin, TessCache};
use aurora::model::DrawnCurve;
use aurora::persist::{
    decode, encode, import_dxf, DocumentFile, DocumentId, DxfDrawing, Head, Timestamp,
};

use super::app::{App, Aurora};
use super::js_error;
use super::mirrors::Adopt;
use super::objects::ImportSummary;

/// The TypeScript the chrome sees for the header readback (`F8`).
///
/// Written out for the same reason `OBJECT_SUMMARY_TS` is: the value below is
/// a plain object the generator knows nothing about, so the declaration is
/// here rather than derived — and pinned against the builder the same way,
/// by `crate/tests/purity.rs`.
#[wasm_bindgen(typescript_custom_section)]
const DOCUMENT_HEAD_TS: &str = r#"
/**
 * The open document's header as the chrome reads it: a plain value, with no
 * `free()` and nothing to keep alive.
 *
 * A subset of the `HEAD` chunk — what the lineage browser displays, and
 * deliberately not the schema, writer version or feature counter, which are
 * never branched on (`Head`'s own rule, one layer up). The store's own
 * revision sequence is a different count and lives in `persistence.ts`.
 */
export interface DocumentHead {
    /** How many times this document has been saved (the file's own counter). */
    readonly saveCount: number;
    /**
     * The parent revision's hash as its 32 raw bytes, all zeros when this is
     * the document's first save. Opaque — text is a rendering, and the chrome
     * that needs the hex makes it itself.
     */
    readonly parent: Uint8Array;
    /** When the document was created, ms since the epoch. */
    readonly created: number;
    /** When it was last saved, ms since the epoch. */
    readonly modified: number;
}
"#;

/// The TypeScript the chrome sees for [`SectionSummary`].
///
/// Written out for the same reason `OBJECT_SUMMARY_TS` is: the value below is
/// a plain object the generator knows nothing about, so the declaration is
/// here rather than derived — and pinned against the builder the same way,
/// by `crate/tests/purity.rs`.
#[wasm_bindgen(typescript_custom_section)]
const SECTION_SUMMARY_TS: &str = r#"
/**
 * One stored section cut, as the object panel lists it: a plain value, with
 * no `free()` and nothing to keep alive.
 *
 * The document is what produces this, so a section stored by the typed
 * `Section` command, one restored by an undo and one that arrived in a
 * loaded file are all here on the same terms.
 */
export interface SectionSummary {
    /**
     * What the section is called: the name `Section Name=` stored it under.
     *
     * `label` rather than `name`, for the boundary's own vocabulary
     * (`LevelSummary.label` states it): one word for "what the model calls
     * this thing" across the whole boundary, and the panel reads this into a
     * `name` of its own.
     */
    readonly label: string;
    /**
     * The cut frame's origin in model space, metres, as `[x, y, z]`.
     *
     * Numbers rather than a formatted string, for `LevelSummary.elevation`'s
     * reason: which unit to show and to how many decimals changes with the
     * document's display unit and is the chrome's business.
     */
    readonly origin: Float64Array;
    /**
     * The cut frame's axes as `[x, y, z]` triples in the order
     * `[xAxis, yAxis, zAxis]`: the frame the cut loops are drawn in — its
     * XY plane is the cut (`Document::sections` states it).
     *
     * Crosses with the origin rather than arriving on a later call because
     * the frame is what the section *is* — a name plus a frame, and no
     * identity of its own (`crate/src/cplane.rs` records why a frame carries
     * none) — so a listing that showed only the name would state the one
     * fact the user already typed. The seam a future "zoom to section" or
     * live-clip toggle hangs off (TOOL-209's brief) needs these numbers, and
     * a row that returns them today leaves room for both.
     */
    readonly frame: Float64Array;
}
"#;

#[wasm_bindgen]
extern "C" {
    /// The header readback as JavaScript sees it: a plain object.
    #[wasm_bindgen(typescript_type = "DocumentHead")]
    pub type DocumentHead;

    /// One row of the panel's section list: `{label, origin, frame}`.
    #[wasm_bindgen(typescript_type = "SectionSummary")]
    pub type SectionSummary;
}

impl SectionSummary {
    /// Build one row. Not a `From`, for `LevelSummary::new`'s reason
    /// (`wasm_api/commands.rs`): it composes values that are not a tuple
    /// anywhere else in the crate. The origin and the frame's three axes
    /// cross as flat `Float64Array`s — the ABI has no fixed-size array type,
    /// and a triple read out by index needs no `free()` per row.
    fn new(name: &str, frame: &aurora::cplane::CPlane) -> Self {
        let summary = js_sys::Object::new();
        super::set_value(&summary, "label", &JsValue::from_str(name));
        let origin = frame.origin();
        super::set_value(
            &summary,
            "origin",
            &js_sys::Float64Array::from([origin.x, origin.y, origin.z].as_slice()),
        );
        let axes = [frame.x_axis(), frame.y_axis(), frame.z_axis()];
        let mut flat = [0.0f64; 9];
        for (axis, triple) in axes.iter().zip(flat.chunks_exact_mut(3)) {
            triple.copy_from_slice(&[axis.x, axis.y, axis.z]);
        }
        super::set_value(
            &summary,
            "frame",
            &js_sys::Float64Array::from(flat.as_slice()),
        );
        summary.unchecked_into()
    }
}

impl App {
    /// Encode the whole document, and remember that this is where it was saved.
    ///
    /// **What a save does to the header is [`Head::for_save`]'s**, where it is
    /// host-tested (`4.8`): this file compiles only for `wasm32`, so a
    /// composition written out here is one no runner ever compiles a test of
    /// (**D40**) — and the failure it hides is a file that saves clean and
    /// refuses at the *next* load. What is genuinely this side's is the two
    /// values `persist` cannot have: [`App::features`], the session's one
    /// issuer, and the caller's clock. Both are handed in as arguments.
    ///
    /// `parent` stays [`RevisionHash::NONE`](aurora::persist::RevisionHash): the
    /// lineage link is a hash of the parent revision's bytes, the crate has no
    /// hash function and no dependency to bring one in (P2), and §7.2 is where
    /// choosing it belongs. Zero is the honest value for "no parent recorded",
    /// which is what this build can truthfully say.
    ///
    /// The camera rides along in the ancillary `view` chunk, so reopening a
    /// document puts the viewpoint back; a build that had never heard of the
    /// chunk would still open the file (`F0`'s case bit).
    pub(super) fn save(&mut self, now_ms: f64) -> Result<Vec<u8>, String> {
        let head = self
            .head
            .for_save(self.features.peek(), timestamp_at(now_ms));
        let bytes = self.encode_as(head)?;

        // Only after the bytes exist. A failed save must leave the header — and
        // the dirty flag — saying exactly what they said before it.
        self.head = head;
        self.mark_saved();
        Ok(bytes)
    }

    /// The same bytes [`App::save`] would produce, **without becoming a save**
    /// (`F3a`).
    ///
    /// `&self`, which is the whole point: no [`App::mark_saved`], so the dirty
    /// flag keeps meaning "differs from the file you saved", and no write-back
    /// of `head`. A caller that copies these bytes somewhere durable has made
    /// the work *recoverable*, which is not the same claim as saved, and
    /// [`Aurora::is_modified`] is the thing that must not confuse the two.
    ///
    /// Two header fields still move **in the bytes only**, because they
    /// describe this encode rather than the document's save history — the
    /// clock and [`App::features`], stamped by [`Head::for_snapshot`], which
    /// is also where the reason `revision` does **not** advance is written and
    /// pinned by a test (`4.8`).
    pub(super) fn snapshot_bytes(&self, now_ms: f64) -> Result<Vec<u8>, String> {
        self.encode_as(
            self.head
                .for_snapshot(self.features.peek(), timestamp_at(now_ms)),
        )
    }

    /// Encode the open document under `head`: the shared half of [`App::save`]
    /// and [`App::snapshot_bytes`], so the two cannot drift into writing
    /// different files.
    ///
    /// The identity refusal lives here rather than in either caller, because a
    /// document with no id encodes without complaint and is refused on *load* —
    /// catching it at the door is the difference between a clear message now and
    /// a file that will not open later.
    pub(super) fn encode_as(&self, head: Head) -> Result<Vec<u8>, String> {
        if self.head.document.is_nil() {
            return Err(
                "this document has no identity yet, so it cannot be saved: the boundary mints \
                 one in newDocument"
                    .to_owned(),
            );
        }
        encode(&DocumentFile {
            head,
            snapshot: self.state.clone(),
            view: Some(self.camera.clone()),
        })
        .map_err(|error| error.to_string())
    }

    /// Become the decoded document: a new baseline, not an edit of the old one.
    ///
    /// **Everything derived from the old topology goes, and that is the whole
    /// of the care this needs.** [`App::solids`] holds [`SolidId`]s, the
    /// [`TessCache`] is keyed by them and scoped to one
    /// [`Topology`](aurora::kernel::topo::Topology) (`0.5b`), and the scene's
    /// meshes were built from it — so keeping any of them across a load serves
    /// the *previous* document's geometry for this one's handles. Nothing
    /// errors; a box simply appears where a wall should be. This is
    /// [`App::resync`]'s argument, one step stronger: an undo restores a
    /// topology from the same lineage, and a load replaces it outright.
    ///
    /// **The history ring is replaced, not appended to.** A load is a new
    /// baseline (`F2`'s brief): undoing across it would restore a document the
    /// user closed, into a topology it does not match. Importing *into* an open
    /// document is `crate/src/command/history.rs`'s `push` and a later row's.
    ///
    /// The tolerance comes from the loaded document, because D8 makes it a
    /// document property: reading the file and then measuring it against this
    /// session's default would apply a band the document does not declare.
    ///
    /// **`adopt` decides what the document is measured against afterwards**
    /// (`F3b`), and it is an argument because only the caller knows: these
    /// bytes may be a file that exists on disk or work that exists nowhere
    /// else. See [`Adopt`], and [`App::saved`] for what `None` means.
    pub(super) fn adopt_file(&mut self, file: DocumentFile, adopt: Adopt) {
        self.head = file.head;
        self.state = file.snapshot;
        self.tol = *self.state.document.tolerance();
        // Resumed, never restarted: a fresh counter would reissue feature ids
        // the loaded topology already holds, and two derivations sharing a
        // `PersistentName` is the silent corruption `decode`'s cross-check
        // exists to prevent (PERSISTENCE.md §2).
        self.features = FeatureSeq::resuming_at(self.head.next_feature);
        if let Some(camera) = file.view {
            self.camera = camera;
        }

        self.scene.clear();
        self.solids.clear();
        self.meshes = TessCache::new(RenderOrigin::ZERO);
        self.preview = None;
        self.history = History::new(&self.state);
        match adopt {
            Adopt::Saved => self.mark_saved(),
            // Not "keep the old baseline and skip the mark": that would measure
            // this document against the one the user just left. There is no
            // saved state, and the field says so.
            Adopt::Modified => self.saved = None,
        }
        // Draws exactly what the loaded document references, by the same scan
        // every completed command runs. A file whose elements reference no
        // solid opens to an empty viewport, which is what it holds.
        self.adopt_document_solids();
    }

    /// Empty the document and take `head` as its new identity.
    ///
    /// The shared half of `newDocument` and — via [`Aurora::clear_objects`]'s
    /// own path — everything "start again" means. It deliberately does **not**
    /// reset [`App::features`]: one issuer per session, so two solids never
    /// share a `PersistentName` derivation even across two documents, and a
    /// counter that only ever runs ahead can never be behind a file it writes.
    pub(super) fn reset(&mut self, head: Head) {
        self.head = head;
        self.state = Snapshot::default();
        self.tol = *self.state.document.tolerance();
        self.scene.clear();
        self.solids.clear();
        self.meshes = TessCache::new(RenderOrigin::ZERO);
        self.preview = None;
        self.history = History::new(&self.state);
    }

    /// Take the state as it now stands to be the saved one. See [`App::saved`].
    pub(super) fn mark_saved(&mut self) {
        self.saved = Some(self.state.clone());
    }

    /// Put a parsed drawing's linework in the document as drawn curves, and
    /// report `(added, refused)` (`F7a`).
    ///
    /// **One [`History::push`], and only when something arrived.** An import is
    /// PERSISTENCE.md §6.5's "non-command undo record": the user asked for one
    /// thing, so one Ctrl+Z takes the whole drawing back out — a record per
    /// curve would make undoing a 900-entity survey a nine-hundred-press job.
    /// A drawing that yielded nothing pushes nothing, because the ring records
    /// *changes*: a record whose state equals its predecessor's spends an undo
    /// on doing nothing visible, which reads as a broken key.
    ///
    /// **Additive, unlike [`App::adopt_file`]**: the open document keeps its
    /// identity, its elements, its history and its saved baseline, and gains
    /// curves. That is what makes it a model change rather than a new
    /// baseline — [`App::is_modified`] answers `true` afterwards by the same
    /// comparison every other edit is measured by, with nothing here to
    /// remember.
    ///
    /// Refusals are counted rather than fatal, and the count crosses: an
    /// entity this build cannot represent is one the user must be *told* about,
    /// but refusing the whole survey for one unchordable arc would make the
    /// feature unusable on real files. The parser's own refusals are a
    /// different matter and stay fatal — a malformed file is not partially
    /// true.
    pub(super) fn adopt_drawing(&mut self, drawing: &DxfDrawing) -> (usize, usize) {
        let tol = self.tol;
        let (mut added, mut refused) = (0usize, 0usize);
        // One outcome per entity, in file order, chorded at `ChordBudget::
        // DEFAULT` by the parser's own entry point (`TOOL-79`): the geometry
        // question — what an arc, a circle or a bulged span becomes when the
        // model has one curve kind — is answered once, in a pure module where
        // its tests compile (**D40**), and this side only mints curves.
        for outcome in drawing.polylines(&tol, ChordBudget::DEFAULT) {
            let line = match outcome {
                Ok(line) => line,
                // Names its own layer, which is what the user can act on.
                Err(error) => {
                    log::warn!("aurora: {error}");
                    refused += 1;
                    continue;
                }
            };
            let layer = line.layer().to_string();
            // Closed, so the points carry no repeat of the first corner: that
            // is what `closed_polyline` refuses, and the closing span is
            // implied — the convention `polylines` returns in.
            let curve = if line.is_closed() {
                DrawnCurve::closed_polyline(line.into_points(), &tol)
            } else {
                DrawnCurve::polyline(line.into_points(), &tol)
            };
            match curve {
                Ok(curve) => {
                    self.state.document.add_curve(curve);
                    added += 1;
                }
                Err(error) => {
                    log::warn!(
                        "aurora: a piece of linework on layer {layer} could not be imported: \
                         {error}"
                    );
                    refused += 1;
                }
            }
        }
        // After the change, which is `History::record`'s documented contract for
        // the state a record holds.
        if added > 0 {
            self.history.push(&self.state);
        }
        (added, refused)
    }

    /// Whether the document differs from the last **explicitly** saved, loaded
    /// or created state — or has no such state at all.
    ///
    /// Explicitly, because [`App::snapshot_bytes`] exists: a background encode
    /// that reached browser storage has not put the work in the user's file, and
    /// the flag that drives the dirty dot and the close prompt answers about the
    /// file (`F3a`).
    ///
    /// A baseline of `None` — a recovered autosave (`F3b`) — is modified by the
    /// same sentence rather than by a special case: `None` is not equal to
    /// `Some(anything)`, so a document with no saved state reports `true` until
    /// a save gives it one.
    ///
    /// Camera moves, view toggles and snap settings are **not** modifications:
    /// none of them is in the [`Snapshot`], which is P4's rule ("a camera move
    /// alone never marks the document modified") holding by construction rather
    /// than by a list of exceptions.
    pub(super) fn is_modified(&self) -> bool {
        self.saved.as_ref() != Some(&self.state)
    }
}

#[wasm_bindgen]
impl Aurora {
    /// The document's display unit, as its abbreviation: `"mm"`, `"m"`, `"ft"`.
    ///
    /// A [`Document`] fact (D8), so the typed `Units` command, an undo and a
    /// load can each change it — the chrome mirrors it after every model change
    /// rather than caching it (`1.6`). Presentation plus input default, never
    /// storage: the model is metres end to end whatever this returns.
    #[wasm_bindgen(js_name = displayUnit)]
    pub fn display_unit(&self) -> String {
        self.inner
            .borrow()
            .state
            .document
            .display_unit()
            .abbreviation()
            .to_owned()
    }

    /// How many metres one display unit is: the **length** (dimension-1)
    /// conversion factor, and deliberately nothing more.
    ///
    /// The chrome divides a stored length by this for display and multiplies a
    /// typed length by it on the way in, and does no other unit arithmetic: an
    /// area converts by this *squared*, a volume by its cube — the classic
    /// silent takeoff bug (`model/unit.rs`'s module header) — so anything
    /// beyond a length crosses this boundary pre-converted or not at all.
    #[wasm_bindgen(js_name = displayUnitScale)]
    pub fn display_unit_scale(&self) -> f64 {
        self.inner
            .borrow()
            .state
            .document
            .display_unit()
            .metres_per_unit()
    }

    /// Start a new, empty document with the starter scene in it, under the
    /// identity `id` and created at `now_ms`.
    ///
    /// **The two values `persist` cannot mint arrive here**, and this is the
    /// only door for one of them: `id` is sixteen bytes of
    /// `crypto.randomUUID()` and `now_ms` is `Date.now()`. See the module
    /// header for why they are arguments rather than something this file reads.
    ///
    /// **The starter scene is part of what a new document is** (`D44`), so it is
    /// built here rather than by a separate call the caller must remember —
    /// which is also what makes the seed *conditional* at boot, the thing `F2`
    /// owed §5: a chrome that restores a document calls
    /// [`loadDocument`](Aurora::load_document) and never calls this, so
    /// [`Aurora::seed`] is no longer reached unconditionally on load.
    ///
    /// The document is **not modified** when this returns: a starter scene
    /// nobody asked for must not make an untouched tab prompt on close.
    ///
    /// Refuses an id that is not sixteen bytes or is nil — nil is the value the
    /// format reserves for "a zeroed buffer, not a document", and it encodes
    /// without complaint and is refused on *load*, so catching it at the door is
    /// the difference between a clear message now and a file that will not open
    /// later. Refuses while a command is running, for
    /// [`App::refuse_while_running`]'s reason.
    #[wasm_bindgen(js_name = newDocument)]
    pub fn new_document(&self, id: &[u8], now_ms: f64) -> Result<(), JsValue> {
        let document = checked_document_id(id)?;
        {
            let mut app = self.inner.borrow_mut();
            app.refuse_while_running().map_err(js_error)?;
            app.reset(Head::new(document, timestamp_at(now_ms)));
        }
        // Outside the borrow: `seed` drives the same `add_*` methods the chrome
        // does, and each of them takes its own.
        self.seed();
        {
            let mut app = self.inner.borrow_mut();
            // The starter scene is part of what a new document *is* (D44), so
            // its arrival is the ring's floor rather than three undoable steps:
            // Ctrl+Z on a fresh document has nothing to undo, exactly as if the
            // seed were in `Snapshot::default()`. Founded fresh rather than
            // rebased — discarding the seed's own pushes is the intent here,
            // not an accident worth a log line.
            app.history = History::new(&app.state);
            app.mark_saved();
        }
        Ok(())
    }

    /// The whole document as `.aurora` bytes, saved at `now_ms`.
    ///
    /// One crossing per user action, carrying a byte string — invariant 6 kept
    /// rather than bent. What the bytes *are* is
    /// [`aurora::persist::encode`]'s and is not knowledge this file or the
    /// chrome has.
    ///
    /// Saving marks the document unmodified ([`App::saved`]) and increments its
    /// revision; a failed save changes neither, so the user is not told their
    /// work is safe when it is not.
    ///
    /// Throws a JavaScript `Error` carrying
    /// [`SaveError`](aurora::persist::SaveError)'s own text — a document holding
    /// something the format reserves but does not yet store — or the refusal
    /// above for a document with no identity.
    #[wasm_bindgen(js_name = saveDocument)]
    pub fn save_document(&self, now_ms: f64) -> Result<Vec<u8>, JsValue> {
        self.inner.borrow_mut().save(now_ms).map_err(js_error)
    }

    /// The whole document as `.aurora` bytes, **without saving it** (`F3a`).
    ///
    /// Byte-for-byte what [`saveDocument`](Aurora::save_document) would produce
    /// at the same instant, except that the revision does not advance — and
    /// nothing here becomes the document's new baseline:
    /// [`isModified`](Aurora::is_modified) answers exactly as it did before the
    /// call, the dirty dot stays up, and the close prompt still warns.
    ///
    /// **For copies that are not the user's file**: autosave to browser storage
    /// today, and a snapshot pushed to a service later — both want the same
    /// encode, and both would be lying if they cleared the dirty flag, because
    /// the file the user saved and can hand to someone else is still the old
    /// one. `&self` is what makes that structural rather than a rule callers
    /// must remember. Compare [`App::export`], which is `&self` for the same
    /// reason in the other direction.
    ///
    /// Throws exactly as [`saveDocument`](Aurora::save_document) does, and
    /// changes nothing when it throws.
    #[wasm_bindgen(js_name = snapshotDocument)]
    pub fn snapshot_document(&self, now_ms: f64) -> Result<Vec<u8>, JsValue> {
        self.inner.borrow().snapshot_bytes(now_ms).map_err(js_error)
    }

    /// Open `bytes` as a document, replacing the one that is open, taking them
    /// as `adopt` says they stand to the user's file.
    ///
    /// **A new baseline, not an edit**: the history ring is replaced, the
    /// camera is restored from the file if it carried one, and every id handed
    /// out before this call names an object that no longer exists — the caller
    /// re-reads [`listObjects`](Aurora::list_objects), which is what makes the
    /// document rather than a JS list the source. See [`App::adopt_file`].
    ///
    /// **`adopt` is required of every caller** because this is the one door
    /// every byte source comes through, and they do not all mean the same thing
    /// (`F3b`): a picked file opens clean, a recovered autosave opens modified
    /// because no file holds it. [`Adopt`] carries the argument for making it a
    /// parameter rather than a second call.
    ///
    /// **Hostile input, by construction.** Everything about these bytes is
    /// decided in `persist`, which never panics, never indexes unchecked and
    /// never allocates on a length it read out of the file (§4.3.3). This
    /// function adds no parsing of its own — not a magic check, not a length
    /// guess — because a second opinion about a byte string is a second parser.
    ///
    /// Throws a JavaScript `Error` carrying
    /// [`LoadError`](aurora::persist::LoadError)'s text, which is written to be
    /// shown to somebody whose file did not open. Nothing is changed when it
    /// throws: the open document survives a failed open.
    #[wasm_bindgen(js_name = loadDocument)]
    pub fn load_document(&self, bytes: &[u8], adopt: Adopt) -> Result<(), JsValue> {
        let mut app = self.inner.borrow_mut();
        app.refuse_while_running().map_err(js_error)?;
        // Decoded before anything is touched: `decode` is total, and a refusal
        // must leave the open document exactly as it was.
        let file = decode(bytes).map_err(|error| js_error(error.to_string()))?;
        app.adopt_file(file, adopt);
        Ok(())
    }

    /// Import `bytes` as an ASCII DXF, adding its linework to the open document
    /// as drawn curves (`F7a`).
    ///
    /// **Into the document, not over it.** This is the one file call that is an
    /// *edit*: nothing is replaced, the document keeps its identity and its
    /// name, and the whole import is one undo record — PERSISTENCE.md §6.5's
    /// "importers use `History::push` and get undo for free". Compare
    /// [`loadDocument`](Aurora::load_document), which is a new baseline and
    /// throws the ring away.
    ///
    /// **What comes back is a record, not a boolean** ([`ImportSummary`]): how
    /// many curves arrived, how much linework this build could not represent,
    /// what the file's own unit was, and what the file held that is not
    /// linework at all. Every one of those is a thing the user is entitled to
    /// know before they trace over the result — a survey that imported eleven
    /// of its fourteen boundaries and said "done" is the failure this record
    /// exists to prevent — and the chrome, not this side, decides how to say it
    /// (see [`ImportSummary`]'s own note).
    ///
    /// **A unit the file did not declare is reported, not guessed.**
    /// `$INSUNITS` 0 or absent means the coordinates were read one drawing unit
    /// to the metre, which is the only defensible reading and is also wrong for
    /// a millimetre plan — so `unit` comes back `null` and the chrome says so.
    /// A caller-supplied override is the extension this leaves room for
    /// (**D12**): it arrives as a second argument here and a parameter on the
    /// parser, with nothing about today's callers to change.
    ///
    /// Throws a JavaScript `Error` carrying
    /// [`DxfImportError`](aurora::persist::DxfImportError)'s own text,
    /// which names the line of the file it is about. Nothing is changed when it
    /// throws: the parse is total and completes before the document is touched.
    /// Refuses while a command is running, for [`App::refuse_while_running`]'s
    /// reason — a mid-flight tool has not been handed a workspace and would
    /// commit against a document that moved under it.
    #[wasm_bindgen(js_name = importDxf)]
    pub fn import_dxf(&self, bytes: &[u8]) -> Result<ImportSummary, JsValue> {
        let mut app = self.inner.borrow_mut();
        app.refuse_while_running().map_err(js_error)?;
        // Parsed before anything is touched, as `loadDocument` decodes first:
        // a refusal must leave the open document exactly as it was.
        let drawing = import_dxf(bytes, &app.tol).map_err(|error| js_error(error.to_string()))?;
        let (added, refused) = app.adopt_drawing(&drawing);
        let skipped: Vec<(&str, usize)> = drawing
            .skipped()
            .iter()
            .map(|skip| (skip.kind(), skip.count()))
            .collect();
        Ok(ImportSummary::new(
            added,
            refused,
            drawing
                .declared_unit()
                .map(|unit| unit.to_string())
                .as_deref(),
            &skipped,
        ))
    }

    /// The open document's identity as its sixteen bytes, or `undefined`
    /// before there is a document to have one (`F3c`).
    ///
    /// **The read half of `newDocument`'s first argument**, and it crosses in
    /// the same form for the same reason: the id is sixteen opaque bytes
    /// (§4.3.6), and text is a *rendering* of them —
    /// [`DocumentId`]'s `Display`, canonical dashed UUID, written for logs and
    /// people (§7.3). A boundary that handed over the text would make every
    /// caller that needs bytes — a content-addressed key, a comparison against
    /// a header — parse them back out of it, which is the second parser this
    /// whole layer exists to avoid (§7.1). Rendering the other way is a
    /// caller's own hex loop over what it already has.
    ///
    /// **What it is for** (`IDEA-167`): the chrome keys autosave storage by
    /// the document being autosaved. Without this, an *opened* file could only
    /// be keyed by a surrogate minted at open time — so two opens of one
    /// drawing were two lineages in the store, the recovery offer could hand
    /// back the older of them, and the single-writer Web Lock was taken on a
    /// name no second tab could ever collide with.
    ///
    /// `undefined` rather than sixteen zeros for a document that has none:
    /// [`App::head`] starts at [`DocumentId::NIL`], which is what the format
    /// reserves for "a zeroed buffer, not a document" and what
    /// [`App::encode_as`] refuses — so a caller keying storage by this must be
    /// able to see the absence rather than key a lineage by the reserved
    /// value. Every document that has come through
    /// [`newDocument`](Aurora::new_document) or
    /// [`loadDocument`](Aurora::load_document) answers with an id: the first
    /// refuses a nil argument at the door, and `decode` refuses a nil id in a
    /// file.
    #[wasm_bindgen(js_name = documentId)]
    pub fn document_id(&self) -> Option<Vec<u8>> {
        let id = self.inner.borrow().head.document;
        (!id.is_nil()).then(|| id.as_bytes().to_vec())
    }

    /// Whether the document has changed since it was last saved, loaded or
    /// created — or was adopted as [`Adopt::Modified`] and never saved since.
    ///
    /// **Exposed from Rust rather than tracked in JS** (§5): the model is here,
    /// so a second dirty bit in the chrome would be a second answer to one
    /// question. Wire it to `beforeunload` and to whatever says so on screen.
    ///
    /// "Saved" means [`saveDocument`](Aurora::save_document) and not
    /// [`snapshotDocument`](Aurora::snapshot_document): an autosave that
    /// answered `false` here would tell a user whose file is out of date that
    /// there is nothing to save (`F3a`). A document *recovered* from those
    /// autosaves answers `true` from its first frame, for the same reason one
    /// step further out — the bytes are newer than any file (`F3b`).
    ///
    /// A camera move alone never reports `true` (P4) — the camera is not in the
    /// [`Snapshot`] this compares.
    #[wasm_bindgen(js_name = isModified)]
    pub fn is_modified(&self) -> bool {
        self.inner.borrow().is_modified()
    }

    /// The open document's header as the chrome displays it, or `undefined`
    /// before a document exists (`F8`).
    ///
    /// **`saveCount`, `parent`, `created` and `modified`, and nothing else.**
    /// The lineage browser labels a revision it has opened from these; it
    /// does not need the schema, the writer version or the feature counter,
    /// and handing those over would invite the chrome to *branch* on them,
    /// which is `Head`'s own "informative only, never branched on" rule one
    /// layer up. `parent` crosses as its 32 raw bytes — the same rule
    /// [`documentId`](Aurora::document_id) states: text is a rendering, and a
    /// caller that needs the hex makes it itself.
    ///
    /// A plain object rather than a `wasm_bindgen` class for
    /// [`ObjectSummary`](super::objects::ObjectSummary)'s reason: the chrome
    /// parks the answer in reactive state, and a class would owe a `free()`
    /// per refresh. Built with `set_value`, like every other plain object at
    /// this boundary, so `crate/tests/purity.rs` pins it against
    /// [`DOCUMENT_HEAD_TS`].
    /// Every section cut stored against the document, in insertion order —
    /// the order the DXF export draws them (`TOOL-209`).
    ///
    /// **The panel's half of the `Section` command** (`TOOL-152`), for
    /// `listLevels`'s reason (`wasm_api/commands.rs`): the command answers
    /// whoever typed it, and this answers whoever is looking at the sidebar
    /// — until this read existed, a stored section was visible nowhere short
    /// of a DXF export, which the command's own success message admitted.
    /// Derived from the document on every call, so it covers every way a
    /// section can arrive or leave — the command, an undo, a loaded file —
    /// rather than only the one that stored it.
    ///
    /// A pull, like every other read here (**D1**): the chrome asks after
    /// doing something that could have changed the model — one crossing per
    /// document change, never per frame (invariant 6). Read-only: a rename
    /// or a delete would each need an answer about the drawing already
    /// exported, so neither is a button yet, exactly as the panel's level
    /// list records for itself.
    ///
    /// Name plus frame, not a display string: the frame is the cut itself,
    /// and returning it is what leaves room for the "zoom to section" /
    /// live-clip seam the brief records (**D12**) — a string would have to
    /// be parsed back into numbers by the row that needs them.
    #[wasm_bindgen(js_name = listSections)]
    pub fn list_sections(&self) -> Vec<SectionSummary> {
        let app = self.inner.borrow();
        app.state
            .document
            .sections()
            .map(|(name, frame)| SectionSummary::new(name, &frame))
            .collect()
    }

    #[wasm_bindgen(js_name = documentHead)]
    pub fn document_head(&self) -> Option<DocumentHead> {
        let app = self.inner.borrow();
        if app.head.document.is_nil() {
            return None;
        }
        let out = js_sys::Object::new();
        super::set_value(
            &out,
            "saveCount",
            &JsValue::from_f64(app.head.revision as f64),
        );
        super::set_value(
            &out,
            "parent",
            &js_sys::Uint8Array::from(app.head.parent.as_bytes().as_slice()),
        );
        super::set_value(
            &out,
            "created",
            &JsValue::from_f64(app.head.created.millis() as f64),
        );
        super::set_value(
            &out,
            "modified",
            &JsValue::from_f64(app.head.modified.millis() as f64),
        );
        Some(out.unchecked_into())
    }
}

/// A JavaScript `Date.now()` as a [`Timestamp`].
///
/// `as` saturates at the integer bounds and maps `NaN` to zero, which is the
/// behaviour to want here: a clock that hands over nonsense yields an absurd
/// instant in the header rather than a refused save, and nothing in the loader
/// compares timestamps (`persist::head`'s note says why).
fn timestamp_at(now_ms: f64) -> Timestamp {
    Timestamp::from_millis(now_ms as i64)
}

/// Sixteen bytes as a [`DocumentId`], or a refusal naming what was wrong.
///
/// Nil is refused here because it is not refused by `encode`: a document id of
/// all zeros writes a perfectly well-formed file that `decode` then rejects as
/// a zeroed buffer (§4.3.6). Catching it at the one door identity comes through
/// turns "the file you saved yesterday will not open" into a message at the
/// moment the mistake is made.
///
/// Named for the check rather than the type since `F3c`, because
/// [`documentId`](Aurora::document_id) — the read half — now shares this
/// file: one is the door identity comes *in* through, the other the window it
/// is read *out* of, and a reader should not have to check which `document_id`
/// a call site means.
fn checked_document_id(bytes: &[u8]) -> Result<DocumentId, JsValue> {
    let bytes: [u8; 16] = bytes.try_into().map_err(|_| {
        js_error(format!(
            "a document id is 16 bytes, and this one is {}",
            bytes.len()
        ))
    })?;
    let id = DocumentId::from_bytes(bytes);
    if id.is_nil() {
        return Err(js_error(
            "a document id of all zeros is the value the format reserves for a zeroed buffer",
        ));
    }
    Ok(id)
}
