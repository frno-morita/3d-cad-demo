//! Save, load, the dirty flag, and the unit the document is read in.
//!
//! # Save and load: this file moves bytes and mints the two values `persist`
//! cannot (`F2`)
//!
//! [`newDocument`](Aurora::new_document), [`saveDocument`](Aurora::save_document)
//! and [`loadDocument`](Aurora::load_document) are the whole of the persistence
//! boundary — PERSISTENCE.md's layer B, and nothing more than a call into
//! [`crate::persist`], which is pure and host-tested. **No format knowledge is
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
//!   `newDocument`/`loadDocument` may replace it.
//! * **The feature counter.** [`Head::next_feature`] is written from
//!   [`App::features`] on the way out and restored into it on the way in. Not
//!   bookkeeping: `decode` refuses a file whose counter is not past every
//!   [`FeatureId`](crate::kernel::topo::id::FeatureId) in it, because loading
//!   one would mint a [`PersistentName`](crate::kernel::topo::id::PersistentName)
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
//! rather than an omission: [`LoadError`](crate::persist::LoadError) has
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

use glam::DVec3;
use wasm_bindgen::prelude::*;

use crate::command::history::{History, Snapshot};
use crate::command::tools::FeatureSeq;
use crate::kernel::geom::Arc;
use crate::kernel::geotrait::ParametricCurve;
use crate::kernel::tess::{ChordBudget, RenderOrigin, TessCache};
use crate::kernel::tol::Tolerance;
use crate::model::DrawnCurve;
use crate::persist::{
    decode, encode, import_dxf, ChainVertex, DocumentFile, DocumentId, DxfDrawing, DxfGeometry,
    Head, Timestamp,
};

use super::app::{App, Aurora};
use super::js_error;
use super::mirrors::Adopt;
use super::objects::ImportSummary;

impl App {
    /// Encode the whole document, and remember that this is where it was saved.
    ///
    /// Three fields of the header are written here and nowhere else, because
    /// only this side of the boundary knows them:
    ///
    /// * `revision` counts saves and is incremented by the caller (§4.3.6).
    ///   Saturating rather than wrapping — four billion saves is unreachable,
    ///   and a wrapped counter would claim a document is older than its parent.
    /// * `modified` is the caller's clock.
    /// * `next_feature` is [`App::features`], the session's one issuer. It is
    ///   read at save time rather than tracked, so it cannot lag: `decode`
    ///   refuses a counter that is not past every feature id in the file.
    ///
    /// `parent` stays [`RevisionHash::NONE`](crate::persist::RevisionHash): the
    /// lineage link is a hash of the parent revision's bytes, the crate has no
    /// hash function and no dependency to bring one in (P2), and §7.2 is where
    /// choosing it belongs. Zero is the honest value for "no parent recorded",
    /// which is what this build can truthfully say.
    ///
    /// The camera rides along in the ancillary `view` chunk, so reopening a
    /// document puts the viewpoint back; a build that had never heard of the
    /// chunk would still open the file (`F0`'s case bit).
    pub(super) fn save(&mut self, now_ms: f64) -> Result<Vec<u8>, String> {
        let head = Head {
            revision: self.head.revision.saturating_add(1),
            next_feature: self.features.peek(),
            modified: timestamp_at(now_ms),
            ..self.head
        };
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
    /// describe this encode rather than the document's save history:
    ///
    /// * `modified` is the caller's clock, as in [`App::save`] — the stamp says
    ///   when these bytes were produced.
    /// * `next_feature` is read from [`App::features`] for `decode`'s
    ///   cross-check, which refuses a counter that is not past every feature id
    ///   in the file. A snapshot that lied here would not reopen.
    ///
    /// `revision` deliberately does **not** advance: it counts *saves* (§4.3.6),
    /// and a background encode that bumped it would put two different byte
    /// strings under one revision number and fork the lineage a future service
    /// does compare-and-swap on. A snapshot is unsaved work sitting on top of
    /// revision *n*, and says so.
    pub(super) fn snapshot_bytes(&self, now_ms: f64) -> Result<Vec<u8>, String> {
        self.encode_as(Head {
            next_feature: self.features.peek(),
            modified: timestamp_at(now_ms),
            ..self.head
        })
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
    /// [`Topology`](crate::kernel::topo::Topology) (`0.5b`), and the scene's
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
        for entity in drawing.entities() {
            match curve_of(entity.geometry(), &tol) {
                Some(curve) => {
                    self.state.document.add_curve(curve);
                    added += 1;
                }
                None => {
                    log::warn!(
                        "aurora: a piece of linework on layer {} could not be imported",
                        entity.layer()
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
        let document = document_id(id)?;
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
    /// [`crate::persist::encode`]'s and is not knowledge this file or the
    /// chrome has.
    ///
    /// Saving marks the document unmodified ([`App::saved`]) and increments its
    /// revision; a failed save changes neither, so the user is not told their
    /// work is safe when it is not.
    ///
    /// Throws a JavaScript `Error` carrying
    /// [`SaveError`](crate::persist::SaveError)'s own text — a document holding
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
    /// [`LoadError`](crate::persist::LoadError)'s text, which is written to be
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
    /// [`DxfImportError`](crate::persist::DxfImportError)'s own text,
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
}

// ---------------------------------------------------------------------------
// Imported linework -> drawn curves (`F7a`)
//
// The model has one curve kind — `DrawnCurve::Polyline` — and DXF has four
// geometries, so two of them (an `ARC`, a `CIRCLE`, a bulged span inside a
// chain) have nowhere exact to land. They are **chorded** at
// `ChordBudget::DEFAULT`, which is D17's own posture where a carrier is missing
// and D47's currency for how finely: the same budget the tessellator and the
// Circle tool spend, so an imported arc and a drawn one are broken into the
// same number of pieces rather than into two answers about one bound.
//
// Nothing here decides a geometric question. The chord *count* is
// `ChordBudget::segments_for` (TOOL-45's single entry point for that bound),
// the arc a bulge encodes is rebuilt by `Arc::from_three_points`, and the
// points come from the carrier's own `ParametricCurve::subs` — three pure,
// tested calls with a loop between them. That matters here more than usual:
// this file is `#[cfg(target_arch = "wasm32")]`, so **D40** guarantees no
// `#[cfg(test)]` module in it is ever compiled, and anything that decided
// something would be deciding it untested.
//
// The one formula written out is DXF's definition of a bulge, and it is written
// here because the parser's copy of it (`persist::import::dxf`'s private
// `chord_bulge_span`) is a *plan* helper that flattens to `z = 0` and cannot
// serve linework at its own elevation. A follow-up row unifies them. Until it
// lands the two are known to agree rather than assumed to: measured 2026-08-11
// against the parser's own two bulge fixtures (`a_bulge_reconstructs_the_arc_it
// _encodes` and `a_mirrored_bulge_bows_the_drawn_way`, whose truth is a
// half-disc of area 2*pi), this mapping reproduces `DxfDrawing::footprints`'
// ring **corner for corner** in both the `+Z` and the mirrored `-Z` OCS — which
// is the one thing the two could disagree about, since a sign error here bows
// every arc the wrong way and mirrors the survey.
// ---------------------------------------------------------------------------

/// One imported entity as a drawn curve, or `None` when this build cannot
/// represent it.
fn curve_of(geometry: &DxfGeometry, tol: &Tolerance) -> Option<DrawnCurve> {
    match geometry {
        DxfGeometry::Segment { from, to } => DrawnCurve::polyline(vec![*from, *to], tol).ok(),
        DxfGeometry::Arc(arc) => DrawnCurve::polyline(chorded(arc, false)?, tol).ok(),
        // Closed, so the ring carries no repeat of its first corner: that is
        // what `closed_polyline` refuses, and the closing span is implied.
        DxfGeometry::Circle(arc) => DrawnCurve::closed_polyline(chorded(arc, true)?, tol).ok(),
        DxfGeometry::Chain {
            vertices,
            closed,
            normal,
        } => {
            let points = chain_points(vertices, *closed, *normal, tol)?;
            if *closed {
                DrawnCurve::closed_polyline(points, tol).ok()
            } else {
                DrawnCurve::polyline(points, tol).ok()
            }
        }
    }
}

/// An arc's corners at [`ChordBudget::DEFAULT`], or `None` when no chord count
/// within budget honours it — the refusal
/// [`FootprintError::Unchordable`](crate::persist::FootprintError)
/// makes, for the same reason: a coarser polygon would be a silent lie about
/// the curve.
///
/// `closed` drops the last sample, which for a full circle is the first one
/// again.
fn chorded(arc: &Arc, closed: bool) -> Option<Vec<DVec3>> {
    let count = ChordBudget::DEFAULT.segments_for(arc.sweep(), arc.radius())?;
    let (start, end) = arc.parameter_range();
    let last = if closed { count } else { count + 1 };
    Some(
        (0..last)
            .map(|i| arc.subs(start + (end - start) * (i as f64) / (count as f64)))
            .collect(),
    )
}

/// A chain's corners, with every bulged span chorded in the chain's own plane.
///
/// `None` when a span carries curvature no chord count can honour: the chain is
/// refused whole rather than drawn with one side straight, because a boundary
/// that is *nearly* the survey is the failure nobody notices.
fn chain_points(
    vertices: &[ChainVertex],
    closed: bool,
    normal: DVec3,
    tol: &Tolerance,
) -> Option<Vec<DVec3>> {
    let mut points = Vec::with_capacity(vertices.len());
    for (i, vertex) in vertices.iter().enumerate() {
        points.push(vertex.point());
        let next = match (vertices.get(i + 1), closed) {
            (Some(next), _) => next,
            (None, true) => vertices.first()?,
            (None, false) => break,
        };
        if vertex.bulge() != 0.0 {
            points.extend(bulge_interior(
                vertex.point(),
                next.point(),
                vertex.bulge(),
                normal,
                tol,
            )?);
        }
    }
    Some(points)
}

/// The interior corners of one bulged span — the endpoints are the chain's own.
///
/// DXF stores `bulge = tan(sweep / 4)`, positive counter-clockwise about the
/// chain's normal, which puts the arc's midpoint one **sagitta** off the chord
/// on the *right* of travel (the centre sits on the left). The sagitta is
/// `bulge * half-chord`, exactly: for an included angle `t`, the sagitta is
/// `r (1 - cos(t/2))` and the half-chord is `r sin(t/2)`, whose ratio is
/// `tan(t/4)`.
///
/// That midpoint is all the arc needs: [`Arc::from_three_points`] does the rest
/// and refuses collinear, coincident or non-finite input. A refusal means the
/// span is straight within `tol`'s angular band — which is an answer, not a
/// failure, so the span keeps its two corners and no interior ones.
fn bulge_interior(
    from: DVec3,
    to: DVec3,
    bulge: f64,
    normal: DVec3,
    tol: &Tolerance,
) -> Option<Vec<DVec3>> {
    let chord = to - from;
    // Right of travel in the chain's plane. `normalize_or_zero` rather than
    // `normalize`: a zero-length span (the parser collapses these, but this
    // must not depend on that) yields a zero vector, and the coincident
    // endpoints are then refused by `from_three_points` below.
    let right = chord.cross(normal).normalize_or_zero();
    let midpoint = (from + to) * 0.5 + right * (bulge * chord.length() * 0.5);
    let Some(arc) = Arc::from_three_points(from, midpoint, to, tol) else {
        return Some(Vec::new());
    };
    let count = ChordBudget::DEFAULT.segments_for(arc.sweep(), arc.radius())?;
    let (start, end) = arc.parameter_range();
    Some(
        (1..count)
            .map(|i| arc.subs(start + (end - start) * (i as f64) / (count as f64)))
            .collect(),
    )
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
fn document_id(bytes: &[u8]) -> Result<DocumentId, JsValue> {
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
