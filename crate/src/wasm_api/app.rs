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
//! like an exception and is not: [`App::resync`],
//! [`App::adopt_document_solids`] and [`App::retarget_origin`] belong to the
//! fields rather than to any one caller — every domain that replaces the
//! document calls them, and a second copy in any of those callers is exactly
//! the drift `2.3a` and `1.2a` cost a row each to close.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use glam::{DAffine3, DVec2, DVec3};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlCanvasElement;

use crate::camera::OrbitCamera;
use crate::command::acquire::{Acquire, Acquired};
use crate::command::history::{History, Snapshot};
use crate::command::session::Session;
use crate::command::tools::{FeatureSeq, ToolRunner};
use crate::geometry::objects::DisplayMirror;
use crate::gumball::Handle;
use crate::kernel::tess::{solid_bounds, RenderOrigin, TessCache};
use crate::kernel::tol::Tolerance;
use crate::kernel::topo::SolidId;
use crate::model::{Document, DrawnCurveId, ElementId};
use crate::persist::{DocumentId, Head, Timestamp};
use crate::pick::SelectionRest;
use crate::renderer::Renderer;
use crate::scene::{ObjectId, Scene};

use super::commands::command_registry;
use super::draw::DEFAULT_COLOR;
use super::gumball::HandleDrag;
use super::js_error;

/// The `requestAnimationFrame` closure's own slot. It holds an `Rc` to this so
/// it can reschedule itself, which is what keeps it alive across frames.
pub(super) type FrameCallback = Rc<RefCell<Option<Closure<dyn FnMut()>>>>;

/// One solid the document holds, and how it is drawn.
///
/// Kept alongside the scene rather than in it because the GPU side is derived:
/// when the render origin moves every mesh is rebuilt, and this is the list the
/// rebuild reads.
///
/// `object` is the *link* to the GPU side and is what makes an id handed to
/// JavaScript stable (`2.1`). It used to be positional — `solids[i]` was drawn
/// by `scene.objects[i]`, and a rebuild preserved ids only because it happened
/// to walk this list in order. Now the handle is stored, the rebuild replaces
/// meshes without touching objects, and the correspondence is a fact rather than
/// a convention. `None` only between the push and the first successful
/// tessellation.
#[derive(Clone, Debug)]
pub(super) struct DocumentSolid {
    pub(super) solid: SolidId,
    pub(super) label: String,
    /// The seed colour the [`ObjectDesc`] is created with, and the fallback a
    /// defect is drawn in.
    ///
    /// Not the resolved colour of a live entry: that one's truth is
    /// `Element::color_override` and it reaches the GPU through
    /// [`DocumentSolid::display`], in the same [`App::sync_scene`] pass that
    /// created the object, so no frame sees this value while the element
    /// resolves.
    pub(super) color: [f32; 4],
    pub(super) object: Option<ObjectId>,
    /// **The live drag's preview, and nothing else** (`4.3`): where a gumball
    /// gesture *currently in progress* is showing this solid, in model space.
    ///
    /// [`DAffine3::IDENTITY`] at rest — before a drag, between drags, and
    /// immediately after one — because at rest the model itself holds the move:
    /// [`App::end_gumball_drag`] applies the gesture to the solid's own
    /// coordinates through
    /// [`transform_solid`](crate::kernel::ops::transform::transform_solid) and
    /// puts this back to the identity in the same call. The solid is authored
    /// where it belongs, and that stays true after every completed drag.
    ///
    /// # Why a preview at all, when the model can hold the move (`4.3`)
    ///
    /// Because a pointer move is not an edit. `pointermove` fires tens of times
    /// a second, and committing each one would re-tessellate the solid, mint a
    /// fresh `SolidId` and take an undo record per frame — a gesture would cost
    /// a hundred Ctrl+Zs. So the gesture is drawn through the object's
    /// [`RenderPlacement`], which [`solid_placement`] derives from this, and the
    /// **whole** gesture becomes one model edit and one undo record when the
    /// pointer is released.
    ///
    /// That is one record of one fact, not two: while a drag is running this is
    /// the only place the move exists, and the moment it stops the topology is
    /// the only place it exists. What `4.1` had to warn about here — that a save
    /// did not carry a drag, a snap did not see it and undo did not step it — is
    /// now true only *within* a gesture, where the same is true of
    /// [`App::preview`] and for the same reason.
    ///
    /// **A gesture that ends without committing must reset this**, or the object
    /// would stand somewhere no part of the document agrees with. Every path
    /// that abandons a drag therefore goes through [`App::cancel_drag`], which
    /// restores the value the gesture started from.
    pub(super) transform: DAffine3,
    /// The element whose realised geometry this is: what keeps the entry alive,
    /// and what says how it is drawn.
    ///
    /// **Re-seated on every [`App::adopt_document_solids`] scan, never assumed
    /// to outlive one** (`2.3a`): an undo assigns a whole [`Snapshot`], which
    /// restores the element arena's slots and generations too, so the element
    /// referencing this solid afterwards can be a different [`ElementId`] than
    /// the one this entry was pushed with. Since `F4c` the scan is also the
    /// only producer of this struct — the `add_*` boundary mints an element and
    /// lets the scan draw it — so there is no entry the document cannot name:
    /// the moment no element references the solid, the entry and its object go.
    pub(super) element: ElementId,
}

impl DocumentSolid {
    /// What a frame should show for this solid: **every display channel, as one
    /// value** (`2.3a`).
    ///
    /// One call rather than one per channel is `2.3`'s rule and the reason
    /// [`DisplayMirror::from_element`] takes a whole
    /// [`DisplayState`](crate::model::Element::display): a refresh that learned
    /// visibility and left the colour behind would be a second reader of one
    /// document fact, and `Lock` (D12) lands as a field there and a line here
    /// rather than as a new call site.
    ///
    pub(super) fn display(&self, document: &Document) -> DisplayMirror {
        match document.element(self.element) {
            Some(element) => DisplayMirror::from_element(element.display(), DEFAULT_COLOR),
            None => {
                // [`App::adopt_document_solids`] re-seats this handle from the
                // same scan that decides the entry survives at all, so a dead one
                // means those two disagree — a defect here, not a state the
                // document can present. Drawn, and said out loud: geometry that
                // silently vanishes is the harder half to diagnose.
                log::error!(
                    "aurora: the {} names an element the document does not hold; drawing it shown",
                    self.label
                );
                DisplayMirror::shown(self.color)
            }
        }
    }
}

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
    /// [`FeatureSeq`](crate::command::tools::FeatureSeq) says why and names this
    /// field as the one to hand over. The app's own `add_solid` path and every
    /// minting tool draw from the same counter, because two issuers would both
    /// mint `FeatureId(1)` into one topology and give two derivations the same
    /// [`PersistentName`](crate::kernel::topo::id::PersistentName). It is
    /// deliberately **not** in the [`Snapshot`], so undo cannot rewind it and
    /// reissue a name over different geometry.
    pub(super) features: FeatureSeq,
    /// Whether every drawn solid gets its face-boundary edges outlined.
    ///
    /// **Off by default**, which is why the field exists rather than the
    /// producer simply always running: a wireframe over a shaded model is a view
    /// mode, not the default appearance.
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
    /// neither is a new order of cost. If it ever measures badly the answer is a
    /// revision counter on [`Document`], not a bit here.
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
            wireframe: false,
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
        })),
    })
}

impl App {
    /// The document's model-space bounds, across every solid it holds.
    ///
    /// Model space, not render space: this is the input
    /// [`RenderOrigin::for_bounds`] wants, and feeding it render-space bounds
    /// would make the origin chase itself.
    pub(super) fn document_bounds(&self) -> Option<(DVec3, DVec3)> {
        self.solids
            .iter()
            .filter_map(|entry| solid_bounds(&self.state.topology, entry.solid))
            .reduce(|(a_min, a_max), (b_min, b_max)| (a_min.min(b_min), a_max.max(b_max)))
    }

    /// Re-derive the render origin from the document, dropping stale meshes.
    ///
    /// Returns whether cached meshes were dropped — the signal
    /// [`TessCache::set_origin`] exists to give, and the reason a derived offset
    /// is safe. Without acting on it, the first frame after the origin moves mixes
    /// meshes built against two origins, which looks like geometry displaced by a
    /// constant with no error anywhere.
    pub(super) fn retarget_origin(&mut self) -> bool {
        let Some((min, max)) = self.document_bounds() else {
            return false;
        };
        let Some(origin) = RenderOrigin::for_bounds(min, max) else {
            // Non-finite bounds mean a solid escaped with a NaN vertex; keeping
            // the old origin draws the rest of the document rather than blanking
            // every frame.
            log::error!("aurora: document bounds are not finite; keeping the render origin");
            return false;
        };
        self.meshes.set_origin(origin)
    }

    /// Draw exactly the solids the document's elements reference, and stop
    /// drawing the ones they no longer do.
    ///
    /// This is the second half of the boundary `3.7` closed: a tool writes an
    /// `Element` with a [`SolidId`] into `state.topology`, and until this existed
    /// nothing joined that to `App::solids` — so `3.3`'s `Box` built a correct,
    /// validated B-rep that never reached the GPU.
    ///
    /// **A scan of the document, not a signal from the tool.** The alternative
    /// was for [`Workspace`](crate::command::tools::Workspace) to report what it
    /// created, and it was rejected on both counts that matter: it is a change to
    /// `command/tools`, which this row does not own, and it puts the rule "what
    /// is drawn is what the document references" in the tools rather than here,
    /// where the only two things that can break it — undo assigning a whole
    /// `Snapshot`, and a future `Delete` — are already visible. The cost is one
    /// pass over the elements per completed *command*, not per frame; if that
    /// ever measures badly the answer is a revision stamp on `Document`, not a
    /// second list to keep in step.
    ///
    /// **Idempotent, and that is what makes undo work with no extra call.**
    /// `History::undo` assigns over the whole `Snapshot`, so the difference
    /// between the document before and after is exactly what this recomputes
    /// from scratch.
    pub(super) fn adopt_document_solids(&mut self) {
        // One entry per *solid*, not per element: nothing stops two elements
        // naming one solid, and keying the other way would draw it twice and
        // then remove it once. When two do, the last in arena order wins — the
        // map is built by insertion — and it wins *both* the label and the
        // display it contributes, which is the point of carrying the two
        // together: a solid drawn with one element's colour and another's name
        // would be a shape no element in the document describes.
        let referenced: BTreeMap<SolidId, (ElementId, &'static str)> = self
            .state
            .document
            .elements()
            .filter_map(|(id, element)| Some((element.solid()?, (id, element.class().ifc_type()))))
            .collect();

        // Drop first, so a command that replaced one solid with another does not
        // hold both for the width of this function.
        let App { scene, solids, .. } = self;
        solids.retain_mut(|entry| {
            if let Some(&(element, _)) = referenced.get(&entry.solid) {
                // Re-seated on every scan, not only at creation. An undo assigns
                // a whole `Snapshot`, which restores the element arena's slots
                // *and* its generations, so the element referencing this solid
                // afterwards is a different `ElementId` than the one this entry
                // was pushed with — and a stale handle resolves to nothing, which
                // would strand the display mirror on the last value it happened
                // to hold.
                entry.element = element;
                return true;
            }
            // The object goes with it. Left behind it would be a shape the user
            // can see and nothing in the document can name, so no future
            // selection, edit or delete could reach it.
            if let Some(object) = entry.object {
                scene.remove_object(object);
            }
            false
        });

        let drawn: BTreeSet<SolidId> = self.solids.iter().map(|entry| entry.solid).collect();
        for (solid, (element, label)) in referenced {
            if drawn.contains(&solid) {
                continue;
            }
            self.solids.push(DocumentSolid {
                solid,
                // The IFC entity name, which is the one label for a class that is
                // pinned rather than chosen: this reaches a GPU debug label and a
                // tessellation error, and both want a name that means the same
                // thing next year.
                label: label.to_owned(),
                // A seed, not this entry's colour: `sync_scene` resolves the
                // element's own in the pass below. See [`DocumentSolid::color`].
                color: DEFAULT_COLOR,
                object: None,
                // Authored where it belongs; a drag is what makes this anything
                // else. See [`DocumentSolid::transform`].
                transform: DAffine3::IDENTITY,
                element,
            });
        }

        // What is drawn just changed, so what may be selected did too (`2.12`).
        // Here rather than in each caller for `adopt_document_solids`'s own
        // reason: this scan is the one route from "the document changed" to
        // "the app agrees", and a selection pruned anywhere else would be a
        // second reader of the same fact.
        self.prune_selection();

        // Tessellates what is new, re-points what survived, and re-derives the
        // render origin — the same call the `add_*` path makes, so there is one
        // route from "the document changed" to "the GPU knows".
        //
        // It also drops anything it cannot tessellate, which the next completed
        // command will re-adopt and drop again. Left that way deliberately: the
        // element still references the solid, so quietly forgetting it would
        // make the scan disagree with the document, and `extrude` builds nothing
        // that reaches that arm anyway (see `sync_scene`).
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

        *scheduler.borrow_mut() = Some(Closure::new(move || {
            {
                let mut app = app.borrow_mut();
                // Before the draw, and every frame: the overlay is a per-frame
                // rebuild, not retained state (see `rebuild_overlay`).
                app.rebuild_overlay();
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
