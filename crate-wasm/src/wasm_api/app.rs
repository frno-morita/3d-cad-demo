//! The shared state every other module here borrows, and the boot path that
//! builds it.
//!
//! `App` is the whole of this boundary's state: the renderer, the scene, the
//! camera, the document-and-topology [`Snapshot`], the mesh cache, the command
//! session, the undo ring, and what the pointer has selected. [`Aurora`] is the
//! handle JavaScript holds, and it is nothing but an `Rc<RefCell<App>>` — every
//! exported method in every sibling module borrows through it.
//!
//! **The fields are `pub(super)`, deliberately** (`TOOL-64`). They were private
//! while the boundary was one file and every method that read them was inside
//! it; the split moved the methods out, and `pub(super)` is the visibility that
//! followed the code exactly — readable from every module under `wasm_api`,
//! invisible everywhere else, the pure crate included. It widens nothing:
//! nothing outside this directory could name `App` before, and nothing can now.
//!
//! What lives here is state and lifecycle. What does not is every domain that
//! *acts* on the state — see the map in [`super`]. The one thing that looks
//! like an exception and is not: [`App::resync`] and
//! [`App::adopt_document_solids`] belong to the fields rather than to any one
//! caller — every domain that replaces the document calls them, and a second
//! copy in any of those callers is exactly the drift `2.3a` and `1.2a` cost a
//! row each to close.
//!
//! **The entry type itself moved out in `TOOL-56`.** [`DocumentSolid`] names no
//! GPU or DOM type — a [`SolidId`], an [`ElementId`], an [`ObjectId`] and a
//! transform — so it and the scan that maintains it live in
//! [`aurora::geometry::draw`], where `cargo test` can reach them. What is left
//! here is the sequencing: scan, prune, sync, in that order and in one place.

use std::cell::RefCell;
use std::rc::Rc;

use glam::DVec2;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlCanvasElement;

use crate::renderer::Renderer;
use crate::scene::{ObjectId, Scene};
use aurora::camera::OrbitCamera;
use aurora::command::acquire::{Acquire, Acquired};
use aurora::command::history::{History, Snapshot};
use aurora::command::session::Session;
use aurora::command::tools::{FeatureSeq, ToolRunner};
use aurora::geometry::draw::{adopt_document_solids, DocumentSolid};
use aurora::gumball::Handle;
use aurora::kernel::tess::{RenderOrigin, TessCache};
use aurora::kernel::tol::Tolerance;
use aurora::model::DrawnCurveId;
use aurora::persist::{DocumentId, Head, Timestamp};
use aurora::pick::SelectionRest;

use super::commands::command_registry;
use super::gumball::HandleDrag;
use super::js_error;

/// The `requestAnimationFrame` closure's own slot. It holds an `Rc` to this so
/// it can reschedule itself, which is what keeps it alive across frames.
pub(super) type FrameCallback = Rc<RefCell<Option<Closure<dyn FnMut()>>>>;

pub(super) struct App {
    pub(super) renderer: Renderer,
    pub(super) scene: Scene,
    pub(super) camera: OrbitCamera,
    pub(super) running: bool,
    /// The semantic document **and** the B-rep its elements' handles point
    /// into, as one value.
    ///
    /// A [`Snapshot`] rather than a `Document` beside a `Topology`, because
    /// `1.2a` made that pair the unit the undo ring restores: a caller holding
    /// the two apart is a caller that can let them drift, and
    /// [`History::undo`] assigns over exactly this. Every solid on screen lives
    /// in `state.topology`.
    pub(super) state: Snapshot,
    /// Tessellated meshes, and the render origin they were built against. **One
    /// cache belongs to one `Topology`** (`0.5b`): handles are scoped to the
    /// topology that issued them, so replacing one means replacing both.
    pub(super) meshes: TessCache,
    /// The document's modelling tolerance, passed explicitly everywhere
    /// (invariant 4).
    pub(super) tol: Tolerance,
    /// Every solid the document holds, each carrying the [`ObjectId`] that draws
    /// it. Order here is creation order and is no longer load-bearing.
    pub(super) solids: Vec<DocumentSolid>,
    /// Next feature id. Monotonic across `clearObjects`, so two solids never
    /// share a `PersistentName` derivation within one session.
    ///
    /// **One issuer per `Topology`, and this is it** — `3.3`'s
    /// [`FeatureSeq`](aurora::command::tools::FeatureSeq) says why and names this
    /// field as the one to hand over. The app's own `add_solid` path and every
    /// minting tool draw from the same counter, because two issuers would both
    /// mint `FeatureId(1)` into one topology and give two derivations the same
    /// [`PersistentName`](aurora::kernel::topo::id::PersistentName). It is
    /// deliberately **not** in the [`Snapshot`], so undo cannot rewind it and
    /// reissue a name over different geometry.
    pub(super) features: FeatureSeq,
    /// Whether every drawn solid gets its face-boundary edges outlined.
    ///
    /// **On by default since TOOL-409** — shaded-with-edges is how the seats
    /// this product courts launch, and unedged solids read as untextured blobs
    /// over the sky gradient. Still a field rather than the producer simply
    /// always running: it is a view mode the user can turn off, not a law of
    /// the renderer.
    pub(super) wireframe: bool,
    /// The one modal command line, over the one [`Registry`]. Owns modality,
    /// input resolution and the prompt text; owns no geometry, which is what
    /// keeps `command/` testable on the host with no document and no browser.
    pub(super) session: Session,
    /// The undo ring. Fed by [`ToolRunner`] — one record per completed command
    /// (`3.4`) — and, since `F4c`, by [`Aurora::add_solid`] through
    /// [`History::push`], the primitive that API documents for exactly this
    /// caller: a model change committed from a panel rather than a command.
    pub(super) history: History,
    /// The drawing tools, and the session-scoped curves they write.
    ///
    /// Beside the [`Session`] rather than inside it: `1.1`'s session owns
    /// modality and input resolution and deliberately runs nothing, and the
    /// runner is what turns a reply into a tool step.
    pub(super) runner: ToolRunner,
    /// Pointer settings: which snaps are armed and which constraints are on.
    ///
    /// **Here because `Session` holds neither** (`D38`, and `3.1` says so): the
    /// session carries the active CPlane and the last point, and constraint
    /// state is the status bar's. `Acquire` is `Copy` and holds no borrow, so
    /// this costs a field.
    pub(super) acquire: Acquire,
    /// The point under the pointer, as of the last pointer event, or `None` when
    /// nothing is being drawn.
    ///
    /// **State, and deliberately so, in a file that otherwise keeps none.** The
    /// preview is redrawn every frame from the render loop while the pointer
    /// events that produce it arrive at their own rate, so the last acquired
    /// point has to survive between them. Invariant 6 is not strained by this:
    /// nothing crosses the boundary per frame, and this is written by the
    /// pointer events that already cross.
    pub(super) preview: Option<Acquired>,
    /// The document's identity, lineage and schema — everything true of the
    /// document that is not its content (`F2`).
    ///
    /// **Held across saves, and replaced only by `newDocument` and
    /// `loadDocument`.** §4.3.6 makes the [`DocumentId`] fixed at creation, so a
    /// save reads this, bumps `revision` and `modified`, and writes it back;
    /// minting a fresh id per save would fork the lineage the field exists to
    /// track.
    ///
    /// Starts [`DocumentId::NIL`], which is the one value the format reserves as
    /// "not a document": nothing in this crate can mint an id (see the module
    /// header), so until the caller supplies one there is honestly no identity
    /// here, and [`Aurora::save_document`] refuses rather than writing a file
    /// that would be refused on load.
    pub(super) head: Head,
    /// The document as it stood at the last save, load or creation — the
    /// baseline "modified since last save" is measured against — or `None` when
    /// there is no such state at all (`F3b`).
    ///
    /// **A stored state and a comparison, not a dirty bit**, and the reason is
    /// which mistakes each makes possible. A `bool` has to be *set* by every
    /// path that changes the model, so the next mutation added anywhere becomes
    /// a silent "no unsaved changes" on a document that has them — the failure
    /// that loses work. A comparison cannot be forgotten by a call site that
    /// does not know it exists, and it answers the question the user actually
    /// asks: undoing back to the saved state reports clean, because it *is* the
    /// saved state.
    ///
    /// **`None` is the recovered autosave** ([`Adopt::Modified`]): work whose
    /// only copy is in browser storage has no saved state to be compared
    /// against, and the honest answer to "does this differ from the file?" is
    /// yes, because there is no file. It is deliberately an absent baseline
    /// rather than a flag beside a stale one — a flag leaves the *previous*
    /// document's snapshot sitting in this field, so any later reader that
    /// forgets the flag diffs against another document entirely, and undoing
    /// back to the recovered state would report clean. The next explicit save
    /// puts a baseline back.
    ///
    /// The cost is one [`Snapshot`] clone per save and a deep comparison per
    /// [`Aurora::is_modified`] call. Both are bounded by user actions, and
    /// [`History`] already clones a whole snapshot per completed command, so
    /// neither is a new order of cost — and since `TOOL-242` made the
    /// heightfield grid an `Arc` behind the snapshot, even a terrain-scale
    /// clone shares the grid rather than copying it. If it ever measures
    /// badly the answer is a revision counter on [`Document`], not a bit here.
    pub(super) saved: Option<Snapshot>,
    /// Viewport size in device pixels, as [`Aurora::resize`] was last given it.
    ///
    /// Kept because the pointer path needs it and the renderer publishes only
    /// its aspect ratio: an NDC conversion needs the width, and the snap radius
    /// and the marker size are both measured against the height. Device pixels,
    /// which is the unit `resize` is called in and the unit
    /// [`snap::Snapper::radius_px`] is documented in — there is one pixel space
    /// at this boundary and this is it.
    pub(super) viewport_px: (f64, f64),
    /// The selection's **anchor**: the object the gumball hangs on, the row the
    /// object panel highlights, and `None` exactly when no object is selected
    /// (`4.1`, widened by `2.12`).
    ///
    /// **One half of a set, not a one-object selection.** Since `2.12` the
    /// selection holds many — [`App::selection_rest`] carries the others, and
    /// [`App::selected_objects`] is the read that puts the two back together, so
    /// no caller has to know they are stored apart. The invariants between the
    /// two — the rest never holds the anchor, it is empty whenever this is
    /// `None`, and removing the anchor promotes a survivor — belong to
    /// [`SelectionRest`], which is pure and therefore host-tested (D40); every
    /// writer in `wasm_api/pointer.rs` goes through it.
    ///
    /// **Why an anchor at all, rather than one set.** `wasm_api/gumball.rs`
    /// reads and writes this field as an `Option<ObjectId>` and belongs to `4.x`
    /// (`4.10` is on the board over it), so this row may not change its type —
    /// and the shape is right anyway: the widget acts on *one* object
    /// (`HandleDrag` holds one [`ObjectId`]), so a drag started on a set would
    /// move one member and leave the rest behind. That is why
    /// [`App::selection_bounds`] answers `None` for a multi-selection: **no
    /// gumball while more than one thing is selected**, the multi-selection
    /// behaviour this row was asked to decide, enforced in the one function
    /// every gumball read passes through rather than by asking `4.x`'s file to
    /// check a count. The typed `Move`/`Copy` verbs are how a set is transformed
    /// today (`4.6` walks the whole slice), and a set-aware widget is `4.x`'s to
    /// add.
    ///
    /// The single foreign write ([`App::end_gumball_drag`], re-seating the
    /// dragged object onto its new handle) is safe for the same reason: it can
    /// only run while a widget is on screen, and a widget only exists when this
    /// is the whole selection.
    ///
    /// An [`ObjectId`], not an index or a `SolidId`: it is the handle the pick
    /// returns and the one JavaScript already holds, and it survives another
    /// object being removed (invariant 7).
    pub(super) selection: Option<ObjectId>,
    /// Every selected object except the anchor — empty for a selection of one,
    /// and the reason `Delete`, `Hide` and the transform verbs act on many
    /// (`2.12`).
    ///
    /// **The invariants between this and [`App::selection`] are
    /// [`SelectionRest`]'s, and they are stated and tested in `pick.rs`** —
    /// D40, because nothing compiles a test inside this module, and a
    /// duplicated member or a dropped anchor promotion is precisely the kind of
    /// defect that shows up as a readout disagreeing with a `Delete`. Every
    /// operation takes the anchor as `&mut`, which is what lets the anchor stay
    /// the plain `Option<ObjectId>` field `wasm_api/gumball.rs` assigns to.
    ///
    /// **Selection order is deliberately not preserved**, with one exception:
    /// the anchor, which is the last thing the user actually pointed at. Nothing
    /// downstream ranks the others — the verbs walk the whole set and the
    /// outline draws all of it — so keeping an order would be keeping a fact no
    /// reader consumes.
    pub(super) selection_rest: SelectionRest<ObjectId>,
    /// The drawn curves that are selected (`2.9`, widened to a set by `2.12`).
    ///
    /// **A second store beside the object selection, not a widening of it**, and
    /// the decision is recorded in `PLAN.d/2.9.md`. The two are one selection
    /// between them: [`App::select_many`] is the one writer of both stores — a
    /// `Replace` clears each of them, so selecting a curve deselects the solids
    /// without either caller saying so — and `Delete` walks the two in one undo
    /// record.
    ///
    /// A curve carries no gumball — the widget hangs on
    /// [`App::selection_bounds`], which answers `None` when anything but a lone
    /// object is selected — so a curve simply shows no widget rather than one
    /// whose drag would call `transform_solid` on geometry that is not a solid.
    ///
    /// A [`DrawnCurveId`] is generational (invariant 7), so a selection held
    /// across an undo, a load or a `clearObjects` resolves to nothing rather
    /// than to whatever took the slot; [`App::prune_selection`] drops such
    /// members so that what the panel and the verbs see is what the document
    /// holds.
    /// [`App::selection`]'s counterpart for curves: the curve anchor, kept for
    /// the same reason the object one is — one type serves both, and its rules
    /// are host-tested. No widget hangs on it, so nothing outside this
    /// directory reads it.
    pub(super) selected_curve: Option<DrawnCurveId>,
    /// The rest of the selected curves. See [`App::selection_rest`].
    pub(super) selected_curves: SelectionRest<DrawnCurveId>,
    /// Where a marquee drag was pressed, in device pixels, or `None` when no
    /// marquee is in flight (`2.12`).
    ///
    /// **The anchor only, because the chrome draws the rectangle.** The core
    /// decides what the gesture *catches* — and which rule it catches by, which
    /// [`Aurora::marquee_to`] answers so the outline's style has one source of
    /// truth — while the rubber-band rectangle itself is two DOM coordinates and
    /// a border, which is chrome (invariant 6 is about per-frame work crossing
    /// the boundary; nothing here does).
    ///
    /// `Some` from the press on empty space until the release or the cancel, so
    /// a gesture the OS takes away ([`Aurora::marquee_cancel`], on
    /// `pointercancel`) cannot leave an anchor behind for the next drag to
    /// measure from.
    pub(super) marquee: Option<DVec2>,
    /// The gumball handle under the pointer, as of the last pointer move.
    ///
    /// Drawing state, kept for [`App::draw_preview`]'s reason: the widget is
    /// redrawn every frame while pointer events arrive at their own rate, so the
    /// highlight has to survive between them. Cleared when the pointer resolves
    /// to no handle, so a stale highlight cannot outlive the cursor that made it.
    pub(super) hover: Option<Handle>,
    /// The drag in progress, or `None` when nothing is being dragged.
    pub(super) drag: Option<HandleDrag>,
    /// The answers `SiteLocation` has collected so far (`F7b`).
    ///
    /// **Mid-flight state, held here rather than in the session** for the reason
    /// a tool holds its own (`D38`): the session is the parser and the prompt,
    /// and a value it has not been asked to remember is not its business.
    /// Cleared when the command starts and read when it ends; an Escape between
    /// the two drops the command without reading it, which costs nothing. The
    /// field is `commands.rs`'s own type — the only file that reads or writes
    /// it is the one that defines it.
    pub(super) site_scratch: super::commands::SiteScratch,
    /// The browser-side perf probe's counters (`TOOL-134`). Written by the
    /// render loop and by [`App::sync_scene`]'s upload instrumentation, read
    /// on demand by `wasm_api/perf.rs`'s exports — never per frame across the
    /// boundary (invariant 6).
    pub(super) perf: super::perf::PerfProbe,
    /// The camera-driven terrain LOD policy (`TOOL-146`): the pixel
    /// threshold, the hysteresis band, and the per-solid stride states the
    /// band reads. Held here, not in the pure sync: policy is the boundary's
    /// to set (a chrome quality knob lands as a different value, never a
    /// signature change), and [`App::resync`] is the one other writer — a
    /// wholesale topology replacement must forget states recorded against
    /// solids that no longer mean them.
    pub(super) stride_policy: aurora::geometry::draw::StridePolicy,
    /// Which stored section the viewport is cut by, and the document revision
    /// it was resolved at (`TOOL-204`). The render loop's
    /// [`App::sync_clip_view`] refreshes it; [`Renderer::active_clip`] carries
    /// the resolved plane to the GPU. Session state, not document state: the
    /// derivation lives in the document's list, and this is only the view's
    /// current read of it.
    pub(super) clip_view: super::section_view::ClipView,
    /// The amortised mesh-work queue (`TOOL-183`): the entries the stride
    /// hook and the adoption sync held over because their build's charge
    /// estimate exceeds the frame's byte quantum. Drained per sync — one
    /// quantum's worth per frame — so a band change or a fresh adopt never
    /// pays its whole tessellate+upload inside one frame. Session state:
    /// the queue holds display work, not document facts, and a document
    /// load clears it with the rest of the mesh state.
    pub(super) mesh_queue: aurora::geometry::draw::MeshQueue,
    /// The byte quantum the queue drains against (`TOOL-183`) — held, not
    /// recreated per frame, because the budget is also the probe's record
    /// of what the last drain spent. See
    /// [`aurora::geometry::draw::SyncBudget::FRAME_BYTES`] for the constant
    /// and its evidence.
    pub(super) sync_budget: aurora::geometry::draw::SyncBudget,
}

#[wasm_bindgen]
pub struct Aurora {
    pub(super) inner: Rc<RefCell<App>>,
}

/// Create the renderer for `canvas`. Async because adapter and device requests
/// are promises; a plain function is used rather than an async constructor,
/// which `wasm_bindgen` handles awkwardly.
#[wasm_bindgen]
pub async fn create(canvas: HtmlCanvasElement) -> Result<Aurora, JsValue> {
    console_error_panic_hook::set_once();
    let _ = console_log::init_with_level(log::Level::Info);

    log::info!("aurora: initializing WebGPU renderer");

    // Read before the canvas is moved into the renderer, which takes it by
    // value.
    let (canvas_width, canvas_height) = (canvas.width(), canvas.height());
    let renderer = Renderer::new(canvas).await.map_err(js_error)?;
    let camera = OrbitCamera::default();

    // The ring is seeded with the empty state, so the first command's undo has
    // somewhere to return to. `History::new` clones it; the app keeps the
    // original as its live state, which is the shape `1.2a` settled on.
    let state = Snapshot::default();
    let history = History::new(&state);
    // The document the app boots with is the empty one, and it is not modified:
    // `saved` starts as a baseline equal to `state`, rather than as the `None`
    // that means "no saved state" (`F3b`). Identity is nil until the caller
    // mints one — see `App::head`.
    let saved = Some(state.clone());
    let (registry, runner) = command_registry();
    // What the canvas already is, so the pointer works before the first resize.
    // `Renderer::new` configured its surface from these, and a zero here would
    // make every pointer event refuse until the `ResizeObserver` first fires.
    let viewport_px = (f64::from(canvas_width), f64::from(canvas_height));
    // The display's ratio, read now for the same reason `viewport_px` starts
    // from the canvas: the chrome's boot-time `resize` calls are dropped while
    // its handle to this object is still null, so on a HiDPI display the ratio
    // would otherwise sit at 1.0 — the very defect `3.9` fixes — until the
    // first real window resize. `Aurora::resize` re-reads it thereafter.
    let mut acquire = Acquire::new();
    if let Some(window) = web_sys::window() {
        acquire.set_device_pixel_ratio(window.device_pixel_ratio());
    }

    Ok(Aurora {
        inner: Rc::new(RefCell::new(App {
            renderer,
            scene: Scene::new(),
            camera,
            running: false,
            state,
            meshes: TessCache::new(RenderOrigin::ZERO),
            tol: Tolerance::default(),
            solids: Vec::new(),
            features: FeatureSeq::new(),
            // Shaded-with-edges at launch (TOOL-409); the field doc says why.
            wireframe: true,
            session: Session::new(registry),
            history,
            runner,
            acquire,
            preview: None,
            head: Head::new(DocumentId::NIL, Timestamp::from_millis(0)),
            saved,
            viewport_px,
            selection: None,
            selection_rest: SelectionRest::new(),
            selected_curve: None,
            selected_curves: SelectionRest::new(),
            marquee: None,
            hover: None,
            drag: None,
            site_scratch: super::commands::SiteScratch::default(),
            perf: super::perf::PerfProbe::new(),
            stride_policy: aurora::geometry::draw::StridePolicy::default(),
            clip_view: super::section_view::ClipView::new(),
            mesh_queue: aurora::geometry::draw::MeshQueue::new(),
            sync_budget: aurora::geometry::draw::SyncBudget::default(),
        })),
    })
}

impl App {
    /// Draw exactly the solids the document's elements reference, and stop
    /// drawing the ones they no longer do.
    ///
    /// **Three acts, in this order, and the order is the whole of what this
    /// method is** (`TOOL-56` moved the first and the third out; the sequence
    /// stayed):
    ///
    /// 1. [`adopt_document_solids`] makes the entry list agree with the
    ///    document — the second half of the boundary `3.7` closed, since a tool
    ///    writes an `Element` with a `SolidId` into `state.topology` and nothing
    ///    else joins that to what is drawn.
    /// 2. [`App::prune_selection`] drops every selected handle the app no longer
    ///    holds (`2.12`). Here rather than in each caller for the adoption's own
    ///    reason: this is the one route from "the document changed" to "the app
    ///    agrees", and a selection pruned anywhere else would be a second reader
    ///    of the same fact. It must run *after* the scan and *before* the sync,
    ///    because the scan is what makes a handle stale and the sync is what
    ///    draws the result.
    /// 3. [`App::sync_scene`] tessellates what is new, re-points what survived,
    ///    and re-derives the render origin — the same call the `add_*` path
    ///    makes, so there is one route from "the document changed" to "the GPU
    ///    knows". It also drops anything it cannot tessellate, which the next
    ///    completed command will re-adopt and drop again. Left that way
    ///    deliberately: the element still references the solid, so quietly
    ///    forgetting it would make the scan disagree with the document, and
    ///    `extrude` builds nothing that reaches that arm anyway.
    ///
    /// **Idempotent, and that is what makes undo work with no extra call.**
    /// [`History::undo`] assigns over the whole [`Snapshot`], so the difference
    /// between the document before and after is exactly what this recomputes
    /// from scratch.
    pub(super) fn adopt_document_solids(&mut self) {
        let App {
            scene,
            state,
            solids,
            ..
        } = self;
        adopt_document_solids(&state.document, solids, scene);
        self.prune_selection();
        self.sync_scene();
    }

    /// Make everything derived from `state.topology` follow it after the whole
    /// snapshot was replaced.
    ///
    /// **Both mesh caches go, and that is a correctness requirement rather than
    /// housekeeping.** A [`SolidId`] is an arena slot plus a generation, and a
    /// restored [`Snapshot`] restores the arena's free list and generation
    /// counters with it — so a solid minted *after* an undo takes the same
    /// `SolidId` the undone one had. The [`TessCache`] is keyed by `SolidId` and
    /// scoped to one topology (`0.5b` says so in writing), so keeping it across
    /// a restore serves the undone solid's mesh for the new one: draw a box,
    /// undo, draw a cylinder, and the cylinder appears as a box. Nothing errors.
    /// [`Aurora::clear_objects`] replaces the cache for exactly this reason, and
    /// a restore is the same event.
    ///
    /// The GPU meshes go for the same reason and must go *here* rather than be
    /// left to [`App::sync_scene`], which rebuilds only solids missing a
    /// drawable object: a surviving object whose `SolidId` now names different
    /// geometry keeps its old vertex buffer otherwise.
    /// [`Scene::clear_meshes`](crate::scene::Scene::clear_meshes) keeps the
    /// objects, so every [`ObjectId`] already handed to JavaScript survives.
    ///
    /// The preview goes because the pointer may be snapped to an edge that no
    /// longer exists. Dropped rather than recomputed, as `clear_objects` does
    /// it: this call has no pointer position, and the next move re-acquires.
    pub(super) fn resync(&mut self) {
        self.meshes.clear();
        self.scene.clear_meshes();
        self.preview = None;
        // The stride states go with the meshes (`TOOL-146`): a restored
        // `Snapshot` re-seats the arena's generations, so a `SolidId` a state
        // was recorded against can name another solid's grid — the same
        // correctness argument as the two clears above, one cache over.
        self.stride_policy.reset_strides();
        // And the queued mesh work goes with them (`TOOL-183`): every queued
        // index names a slot in `solids` and a solid the restore may have
        // re-seated, so draining across it would build work for a document
        // that no longer asks for it. The adoption below re-queues whatever
        // the restored document genuinely references.
        self.mesh_queue = aurora::geometry::draw::MeshQueue::new();
        // Idempotent, and recomputes the drawn set from whatever the restored
        // document references — which is exactly what a restore leaves behind.
        self.adopt_document_solids();
    }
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

        // The probe's frame clock (`TOOL-134`): `Performance.now`, read once
        // per frame inside the loop. A `None` window cannot happen inside a
        // rAF closure, but a clock that cannot be read is a probe that skips
        // rather than panics.
        let performance = window.performance();
        let mut last_frame_ms = performance.as_ref().map(web_sys::Performance::now);

        *scheduler.borrow_mut() = Some(Closure::new(move || {
            {
                let mut app = app.borrow_mut();
                // Before the draw, and every frame: the overlay is a per-frame
                // rebuild, not retained state (see `rebuild_overlay`).
                app.rebuild_overlay();
                // Same position, same reason (`TOOL-204`): the section the
                // viewport is cut by is the document's business, and the
                // renderer draws what it is handed. A no-op whenever the
                // document has not moved.
                app.sync_clip_view();
                let App {
                    renderer,
                    scene,
                    camera,
                    meshes,
                    ..
                } = &mut *app;
                // The frame's origin comes from the cache that built its
                // meshes, so the camera and the vertices cannot disagree.
                if let Err(err) = renderer.render(scene, camera, meshes.origin()) {
                    log::error!("aurora: render error: {err}");
                }
                // The frame's cost, recorded where it was spent (`TOOL-134`).
                // The renderer's own counters describe the frame just drawn;
                // the span is wall-clock between rAF ticks, which is the
                // number a janky scene actually costs the user.
                let (frame_draw_calls, frame_upload_bytes, frame_objects_culled) = (
                    renderer.frame_draw_calls,
                    renderer.frame_upload_bytes,
                    renderer.frame_objects_culled,
                );
                let App { perf, .. } = &mut *app;
                perf.frame_draw_calls = frame_draw_calls;
                perf.frame_upload_bytes = frame_upload_bytes;
                perf.frame_objects_culled = frame_objects_culled;
                if let Some(performance) = &performance {
                    let now = performance.now();
                    if let Some(last) = last_frame_ms {
                        perf.record_frame(now - last);
                    }
                    last_frame_ms = Some(now);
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
}
