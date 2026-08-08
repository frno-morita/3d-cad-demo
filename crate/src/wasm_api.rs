//! The JavaScript-facing API.
//!
//! Exposes an `Aurora` handle rather than a fire-and-forget `start()`, so the UI
//! can drive the camera, resize the surface, and build geometry. Shared state
//! lives in an `Rc<RefCell<App>>` which the `requestAnimationFrame` closure and
//! every method both borrow.
//!
//! **Scalars crossing this boundary are `f64`.** A JavaScript `number` *is* an
//! f64, so the old `f32` parameters narrowed every coordinate on the way in and
//! bought nothing — TypeScript sees `number` either way, so widening them is
//! invisible to the chrome. Positions then reach the f64 camera and the f64
//! placement transform without a lossy hop. **There is no exception**, arrays
//! included: `addExtrusion`'s footprint is a `Float64Array`, because narrowing on
//! the way *in* — before the model-origin offset (invariant 3) that is the whole
//! reason f32 is safe at the GPU — hands the kernel coordinates already quantised
//! coarser than the `Tolerance` it then applies (`D30`).
//!
//! # An object id is an opaque handle, not a position (`2.1`, `2.1a`)
//!
//! `addBox` and friends return the id of the object they created, and that id is
//! a generational handle: it keeps naming the same object after another object
//! is deleted, and it never comes back to life naming the object that reused its
//! slot. It used to be `scene.objects.len() - 1`, a `Vec` index, which the first
//! deletion would have silently re-pointed (invariant 7).
//!
//! **It crosses as [`ObjectHandle`], a plain `{index, generation}` object, and
//! not as a `number`** (`2.1a`). It was a number until then, and the reason it
//! could not stay one is arithmetic rather than taste: an `EntityId` is two
//! `u32`s and a JavaScript `number` is an f64, exact only to 2^53, so no total
//! lossless packing exists. The packing that shipped with `2.1` spent all 53
//! bits and refused above them — and `add_solid` reported that refusal to the
//! user as a failed creation, so a perfectly good shape could come back as
//! "degenerate input". Carrying the two fields instead of an encoding of them
//! makes the boundary total: every handle an arena can issue crosses, at every
//! generation.
//!
//! Nothing in the chrome may do arithmetic on either field, index with it, or
//! assume it counts up: `objectCount` is the count, and this is identity.
//!
//! # Every shape here is a B-rep solid (`GATE`)
//!
//! `addBox`, `addExtrusion` and `addPrism` all build one profile and hand it to
//! [`kernel::ops::extrude`](crate::kernel::ops::extrude), then
//! [`validate_solid`], then [`TessCache`]. Nothing in this file builds triangles.
//! That path — footprint -> `Solid` -> validator -> `MeshData` -> vertex buffer —
//! *is* the Phase 0 verification gate: the same three shapes as before, drawn from
//! the kernel instead of from `geometry::extrude`'s f32 mesh builders.
//!
//! Three things follow, and each is a decision rather than an accident:
//!
//! * **A solid carries absolute model coordinates and its placement is the
//!   identity.** The profile is built where the shape belongs, so there is no
//!   local frame to place. `Element::placement` (`0.6`) is where instancing will
//!   live; until an element owns a solid, inventing a placement here would mean
//!   choosing a local origin for every primitive and re-deriving it at every
//!   edit.
//! * **The material colour moved from the vertices to the object.** `tess.rs`
//!   emits white vertices because `mesh.wgsl` multiplies the two, so
//!   [`DEFAULT_COLOR`] is now an `ObjectData` colour. Same pixels, one owner.
//! * **A solid that does not validate is not drawn.** `validate_solid` reporting
//!   a defect means the kernel disagrees with itself about the shape; rendering it
//!   anyway would turn the gate into decoration. The rejected solid does stay in
//!   the `Topology` — there is no solid-level deletion, and a generational arena
//!   cannot roll back — so it is an orphan nothing references.
//!
//! # The starter scene is content, and content is not the chrome's (`D44`)
//!
//! [`Aurora::seed`] builds the first-load scene from
//! [`crate::geometry::seed`] — plain f64 data in a pure module, so the host gate
//! reads the same constants this exports. Nothing new crosses the boundary for
//! it: `seed()` drives the three `add_*` methods below and hands back the ids
//! they already return.
//!
//! # The command line: one [`Session`], and the caller drives it (`1.3`)
//!
//! [`commandInput`](Aurora::command_input), [`commandKey`](Aurora::command_key)
//! and [`commandState`](Aurora::command_state) are the whole of Phase 1's
//! boundary. The [`App`] holds **one** [`Session`] over **one** [`Registry`],
//! built by [`command_registry`] — there is no second one anywhere, and the
//! `#[cfg(test)]` fixtures inside `command/` are not it.
//!
//! Three properties, each of which is a decision made elsewhere and honoured
//! here rather than re-taken:
//!
//! * **The UI pulls; Rust never pushes.** There is no channel into JS (**D1**),
//!   so every export here hands back a [`PromptState`] the caller asked for.
//!   `commandInput` returning one is still a pull — it saves the round trip the
//!   widget would otherwise make immediately — and `commandState` exists for the
//!   read that follows no input, which is what the widget renders on mount.
//! * **The session is a coroutine this file advances.** `command/session.rs`
//!   says so: `handle` reports what happened and the *caller* decides whether to
//!   `ask` again or to `finish`. [`App::dispatch`] is that caller.
//! * **The undo record is taken here, never in `Session::finish`.** `1.2` proved
//!   it cannot be taken there — `finish` also runs from inside `handle`, so a
//!   snapshot taken in it predates the command's own effect. Every reply goes
//!   through [`History::record`], which takes a record for a completion and none
//!   for anything else, so the rule lives in one place and there is no call to
//!   forget.
//!
//! What is deliberately **not** here: no autocomplete, no line history, no
//! clickable option chips. Those are affordances over `PromptState` and belong
//! to the widget, not to the boundary.

use std::cell::RefCell;
use std::rc::Rc;

use glam::DVec3;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlCanvasElement;

use crate::camera::{self, OrbitCamera};
use crate::command::history::{History, Snapshot};
use crate::command::registry::{CommandId, CommandSpec, Registry};
use crate::command::session::{self, CommandEvent, Reply, Session};
use crate::geometry::seed;
use crate::geometry::OverlayDepth;
use crate::kernel::ops::extrude::{extrude, Profile};
use crate::kernel::tess::{solid_bounds, RenderOrigin, TessCache};
use crate::kernel::tol::Tolerance;
use crate::kernel::topo::id::FeatureId;
use crate::kernel::topo::{validate_solid, SolidId, Topology};
use crate::renderer::Renderer;
use crate::scene::{ObjectDesc, ObjectId, RenderPlacement, Scene};

/// Default colour applied to new objects (a neutral architectural grey).
///
/// An **object** colour, not a vertex colour: tessellated vertices are white and
/// `mesh.wgsl` computes `in.color * object.color.rgb`, so this is the same grey
/// the f32 mesh builders used to bake into every vertex.
const DEFAULT_COLOR: [f32; 4] = [0.72, 0.73, 0.76, 1.0];

/// Colour of the wireframe overlay: a dark, slightly transparent grey.
///
/// Darker than [`DEFAULT_COLOR`] because it is drawn *over* it — an overlay the
/// same value as the surface behind it is invisible on every lit face and
/// visible only on the silhouette, which reads as a broken wireframe rather than
/// as a subtle one.
const WIREFRAME_COLOR: [f32; 4] = [0.15, 0.16, 0.18, 0.85];

/// Where a solid this file creates sits, in render space.
///
/// The identity, and **the one place that says so**: the mesh already carries
/// absolute model coordinates with the render origin subtracted (see the module
/// header), so there is nothing left to place. Both consumers read this constant
/// — [`App::sync_scene`] writes it into the object, [`App::rebuild_overlay`]
/// places the wireframe with it — so the wireframe cannot drift from the solid
/// it outlines by one of the two being updated alone. `Element::placement`
/// (`0.6c`) is what eventually makes this a per-solid value rather than a
/// constant, and that change is then one edit with both readers visible from it.
const SOLID_PLACEMENT: RenderPlacement = RenderPlacement::IDENTITY;

/// The `requestAnimationFrame` closure's own slot. It holds an `Rc` to this so
/// it can reschedule itself, which is what keeps it alive across frames.
type FrameCallback = Rc<RefCell<Option<Closure<dyn FnMut()>>>>;

// ---------------------------------------------------------------------------
// Mirrors of pure types that cross to JS (D29)
//
// A pure module never carries `wasm_bindgen`, not even behind `cfg_attr`: the
// invariant forbids the *dependency*, and a target-gated attribute still names
// it (`crate/tests/purity.rs` reads the source text, so it sees the attribute on
// both targets). But `wasm-bindgen` requires an annotated type wherever one
// appears by value in an exported signature. So a type that must cross keeps its
// plain Rust definition in the kernel and gains an annotated mirror here, with
// the conversion written as `From` in both directions. `command/session.rs`
// documents the same shape for `PromptState`.
//
// Two properties hold for every mirror below and are the reason to read this
// note before editing one:
//
// * **The variants and their order are the JS ABI.** `wasm-bindgen` exports a
//   C-like enum as its discriminants, so `Toolbar.svelte` sends
//   `Projection.Orthographic` as the number 1. Renaming or reordering a variant
//   here changes what the chrome means without changing a line of TypeScript.
// * **Nothing checks that a mirror and its kernel type have not drifted**, and
//   D29 accepts that for now rather than building a check for a single instance.
//   The `From` impls are deliberately written as exhaustive matches with no
//   wildcard arm, which converts the *one* drift the compiler can see — a
//   variant added to the kernel enum — into a build failure here. A rename or a
//   reorder is still silent.
// ---------------------------------------------------------------------------

/// JS-facing mirror of [`camera::Projection`].
///
/// The kernel enum is the truth; this is the boundary type.
#[wasm_bindgen]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Projection {
    Perspective,
    Orthographic,
}

impl From<camera::Projection> for Projection {
    fn from(value: camera::Projection) -> Self {
        match value {
            camera::Projection::Perspective => Self::Perspective,
            camera::Projection::Orthographic => Self::Orthographic,
        }
    }
}

impl From<Projection> for camera::Projection {
    fn from(value: Projection) -> Self {
        match value {
            Projection::Perspective => Self::Perspective,
            Projection::Orthographic => Self::Orthographic,
        }
    }
}

/// JS-facing mirror of [`camera::StandardView`].
///
/// The kernel enum is the truth; this is the boundary type.
#[wasm_bindgen]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum StandardView {
    Top,
    Bottom,
    Front,
    Back,
    Left,
    Right,
    Iso,
}

impl From<camera::StandardView> for StandardView {
    fn from(value: camera::StandardView) -> Self {
        match value {
            camera::StandardView::Top => Self::Top,
            camera::StandardView::Bottom => Self::Bottom,
            camera::StandardView::Front => Self::Front,
            camera::StandardView::Back => Self::Back,
            camera::StandardView::Left => Self::Left,
            camera::StandardView::Right => Self::Right,
            camera::StandardView::Iso => Self::Iso,
        }
    }
}

impl From<StandardView> for camera::StandardView {
    fn from(value: StandardView) -> Self {
        match value {
            StandardView::Top => Self::Top,
            StandardView::Bottom => Self::Bottom,
            StandardView::Front => Self::Front,
            StandardView::Back => Self::Back,
            StandardView::Left => Self::Left,
            StandardView::Right => Self::Right,
            StandardView::Iso => Self::Iso,
        }
    }
}

/// JS-facing mirror of [`session::Mode`].
///
/// **Renamed on the way across, and that is the one liberty a mirror takes.**
/// `Mode` is a fine name inside `command/session.rs`, where the module says what
/// it is the mode *of*; exported it would be a bare `Mode` in a flat JavaScript
/// namespace that already holds `Projection` and `StandardView`. The rename is
/// declared to the drift check in `crate/tests/purity.rs` rather than inferred,
/// so it costs a line there and buys a readable `pkg/aurora.d.ts`.
///
/// The variants and their order are the JS ABI — see the note above.
#[wasm_bindgen]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PromptMode {
    Idle,
    Running,
    AwaitingPoint,
    AwaitingNumber,
    AwaitingKeyword,
}

/// Idle, matching [`session::Mode`]'s own default. Written out rather than
/// derived because `#[wasm_bindgen]` owns the enum's attributes.
impl Default for PromptMode {
    fn default() -> Self {
        Self::Idle
    }
}

impl From<session::Mode> for PromptMode {
    fn from(value: session::Mode) -> Self {
        match value {
            session::Mode::Idle => Self::Idle,
            session::Mode::Running => Self::Running,
            session::Mode::AwaitingPoint => Self::AwaitingPoint,
            session::Mode::AwaitingNumber => Self::AwaitingNumber,
            session::Mode::AwaitingKeyword => Self::AwaitingKeyword,
        }
    }
}

impl From<PromptMode> for session::Mode {
    fn from(value: PromptMode) -> Self {
        match value {
            PromptMode::Idle => Self::Idle,
            PromptMode::Running => Self::Running,
            PromptMode::AwaitingPoint => Self::AwaitingPoint,
            PromptMode::AwaitingNumber => Self::AwaitingNumber,
            PromptMode::AwaitingKeyword => Self::AwaitingKeyword,
        }
    }
}

/// JS-facing mirror of [`session::Key`]: a key the prompt reacts to that is not
/// a submitted line.
///
/// **An enum rather than the DOM's `KeyboardEvent.key` string**, per **D12**.
/// A string would accept every key name there is, and every one it silently
/// ignored today would be a shape someone could come to rely on; a mirror
/// accepts exactly what the session handles, and gaining `Tab` or `ArrowUp`
/// later is additive. The chrome does the one comparison it already has to do —
/// `event.key === "Escape"` — and sends this.
#[wasm_bindgen]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PromptKey {
    Escape,
}

impl From<session::Key> for PromptKey {
    fn from(value: session::Key) -> Self {
        match value {
            session::Key::Escape => Self::Escape,
        }
    }
}

impl From<PromptKey> for session::Key {
    fn from(value: PromptKey) -> Self {
        match value {
            PromptKey::Escape => Self::Escape,
        }
    }
}

/// JS-facing mirror of [`session::PromptState`]: everything the command widget
/// needs, snapshotted.
///
/// A field-by-field copy, which is what `command/session.rs` promises when it
/// keeps every field to a `String`, a `Vec<String>`, an `Option<String>` and a
/// C-like enum. `getter_with_clone` is what makes the owning types readable from
/// JS at all; the pure struct cannot carry it (invariant 1), which is the whole
/// reason this type exists.
///
/// **Both `From` impls are exhaustive struct literals with no `..` rest**, and
/// that is load-bearing rather than stylistic: a field added to
/// [`session::PromptState`] fails to compile *here*, which is the one direction
/// of drift the compiler can see. A rename, a reorder or a retyped field is
/// still invisible to it — `crate/tests/purity.rs` is what sees those.
///
/// **It is a class, so JavaScript owes it a `free()`.** `2.1a` chose a plain
/// object for `ObjectHandle` precisely to avoid that, and the difference is the
/// lifetime: a handle is parked in a reactive list for as long as the object
/// exists, while this is read once and dropped in the same statement. The chrome
/// copies it into a plain object and frees it in one named function
/// (`state.svelte.ts`), so there is exactly one `free()` in the codebase rather
/// than one per call site.
#[wasm_bindgen(getter_with_clone)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PromptState {
    pub mode: PromptMode,
    pub command: Option<String>,
    pub message: String,
    pub keywords: Vec<String>,
    pub default_keyword: Option<String>,
    pub candidates: Vec<String>,
    pub error: Option<String>,
}

impl From<session::PromptState> for PromptState {
    fn from(value: session::PromptState) -> Self {
        Self {
            mode: value.mode.into(),
            command: value.command,
            message: value.message,
            keywords: value.keywords,
            default_keyword: value.default_keyword,
            candidates: value.candidates,
            error: value.error,
        }
    }
}

impl From<PromptState> for session::PromptState {
    fn from(value: PromptState) -> Self {
        Self {
            mode: value.mode.into(),
            command: value.command,
            message: value.message,
            keywords: value.keywords,
            default_keyword: value.default_keyword,
            candidates: value.candidates,
            error: value.error,
        }
    }
}

/// The canonical name of the one command this build performs.
///
/// A constant because [`command_registry`] registers it and [`App::perform`]
/// dispatches on it, and a command registered under a name nothing performs is
/// a mode the user can enter and not leave.
const ZOOM_EXTENTS: &str = "ZoomExtents";

/// The application's one [`Registry`].
///
/// **Short on purpose, and short because of `D12` rather than because Phase 1 is
/// unfinished.** A registered name is an accepted input, and accepting one is
/// backwards-compatible while withdrawing one is not — so this holds only what
/// the app can actually carry out today. Everything else on the roadmap is
/// already owned: `Delete`, `SelAll`, `SelNone`, `Hide`, `Show` and `Lock` are
/// Phase 2's (`2.3`), and the six drawing tools are Phase 3's — `3.4`'s brief
/// says in as many words that it is the row which "includes the Phase 3 tool
/// specs" in this registry. Registering those names here would hand the user six
/// commands that start, ask nothing and end.
///
/// `ZoomExtents` qualifies on all three counts: the app performs it today
/// ([`App::zoom_to_fit`]), it belongs to no later row, and it is Rhino's own
/// name for the operation, so it is not a coinage that has to be walked back.
///
/// A refused insert is logged and skipped rather than panicking: `insert`
/// refuses a name the parser cannot read back as a bare word, which is a
/// programming error in this function, and taking the whole renderer down at
/// startup for it would trade a missing command for a blank page.
fn command_registry() -> Registry {
    let mut registry = Registry::new();
    for spec in [CommandSpec::new(ZOOM_EXTENTS).alias("ze")] {
        if let Err(error) = registry.insert(spec) {
            log::error!("aurora: command not registered: {error}");
        }
    }
    registry
}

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
struct DocumentSolid {
    solid: SolidId,
    label: String,
    color: [f32; 4],
    object: Option<ObjectId>,
}

struct App {
    renderer: Renderer,
    scene: Scene,
    camera: OrbitCamera,
    running: bool,
    /// The semantic document **and** the B-rep its elements' handles point
    /// into, as one value.
    ///
    /// A [`Snapshot`] rather than a `Document` beside a `Topology`, because
    /// `1.2a` made that pair the unit the undo ring restores: a caller holding
    /// the two apart is a caller that can let them drift, and
    /// [`History::undo`] assigns over exactly this. Every solid on screen lives
    /// in `state.topology`.
    state: Snapshot,
    /// Tessellated meshes, and the render origin they were built against. **One
    /// cache belongs to one `Topology`** (`0.5b`): handles are scoped to the
    /// topology that issued them, so replacing one means replacing both.
    meshes: TessCache,
    /// The document's modelling tolerance, passed explicitly everywhere
    /// (invariant 4).
    tol: Tolerance,
    /// Every solid the document holds, each carrying the [`ObjectId`] that draws
    /// it. Order here is creation order and is no longer load-bearing.
    solids: Vec<DocumentSolid>,
    /// Next feature id. Monotonic across `clearObjects`, so two solids never
    /// share a `PersistentName` derivation within one session.
    next_feature: u32,
    /// Whether every drawn solid gets its face-boundary edges outlined.
    ///
    /// **Off by default**, which is why the field exists rather than the
    /// producer simply always running: a wireframe over a shaded model is a view
    /// mode, not the default appearance.
    wireframe: bool,
    /// The one modal command line, over the one [`Registry`]. Owns modality,
    /// input resolution and the prompt text; owns no geometry, which is what
    /// keeps `command/` testable on the host with no document and no browser.
    session: Session,
    /// The undo ring. Fed by [`App::dispatch`] and by nothing else, so "one
    /// record per completed command" holds without any call site knowing it.
    history: History,
}

impl App {
    /// The document's model-space bounds, across every solid it holds.
    ///
    /// Model space, not render space: this is the input
    /// [`RenderOrigin::for_bounds`] wants, and feeding it render-space bounds
    /// would make the origin chase itself.
    fn document_bounds(&self) -> Option<(DVec3, DVec3)> {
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
    fn retarget_origin(&mut self) -> bool {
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

    /// Make the GPU scene match `self.solids`, re-deriving the render origin
    /// first.
    ///
    /// **Meshes are rebuilt; objects are not.** Every uploaded vertex buffer was
    /// built against the old origin, so when the origin moves they all go — but
    /// *which objects exist* has not changed, and dropping them would invalidate
    /// every [`ObjectId`] already handed to JavaScript. So the origin move clears
    /// [`Scene::clear_meshes`] only, each surviving object is re-pointed at its
    /// new mesh, and the ids outlive the rebuild by construction.
    ///
    /// The loop is therefore over *solids missing a drawable object*, which
    /// covers both jobs at once: a freshly pushed solid has no object yet, and a
    /// rebuilt one has an object whose mesh went away.
    fn sync_scene(&mut self) {
        if self.retarget_origin() {
            self.scene.clear_meshes();
        }
        let mut index = 0;
        while index < self.solids.len() {
            let entry = self.solids[index].clone();
            if entry
                .object
                .is_some_and(|object| self.scene.object_is_drawable(object))
            {
                index += 1;
                continue;
            }
            match self
                .meshes
                .mesh(&self.state.topology, entry.solid, &self.tol)
            {
                Ok(mesh) => {
                    let mesh_id = self
                        .scene
                        .add_mesh(&self.renderer.device, &entry.label, mesh);
                    match entry.object {
                        // Re-point, never re-create: this is the rebuild path and
                        // the handle is the thing being preserved.
                        Some(object) => {
                            self.scene.set_object_mesh(object, mesh_id);
                        }
                        None => {
                            let object = self.scene.add_object(ObjectDesc {
                                mesh: mesh_id,
                                placement: SOLID_PLACEMENT,
                                color: entry.color,
                            });
                            self.solids[index].object = Some(object);
                        }
                    }
                    index += 1;
                }
                Err(err) => {
                    // Unreachable for anything `extrude` can build — it refuses
                    // curved profile edges — so this is a kernel disagreement,
                    // not user input. Drop the solid rather than spin on it.
                    log::error!(
                        "aurora: {} could not be tessellated: {err}; dropping it",
                        entry.label
                    );
                    if let Some(object) = entry.object {
                        self.scene.remove_object(object);
                    }
                    self.solids.remove(index);
                }
            }
        }
    }

    /// Refill the renderer's overlay for the frame about to be drawn.
    ///
    /// **Rebuilt from scratch every frame, and deliberately not cached.** The
    /// overlay is one buffer shared by every producer the roadmap names —
    /// wireframe, selection outline, gumball, snap markers — and only a full
    /// rebuild keeps that composition honest: a cache would need to know when
    /// *any* of them changed, and `Topology` carries no revision stamp to hang
    /// that on. What this does read is the mesh [`TessCache`] already holds, in
    /// the same frame `sync_scene` obtained it, so there is no second copy of the
    /// geometry and nothing that can go stale independently.
    ///
    /// The cost is one [`MeshData::edges`](crate::geometry::MeshData::edges)
    /// pass per drawn solid per frame, and it is paid only while the toggle is
    /// on. If that ever shows up in a profile, the answer is a revision stamp on
    /// `Topology` — not a copy of the lines here.
    fn rebuild_overlay(&mut self) {
        // Destructured because the overlay lives in `renderer` while the meshes
        // live in `meshes`, and both are needed mutably at once.
        let App {
            renderer,
            scene,
            state,
            meshes,
            tol,
            solids,
            wireframe,
            ..
        } = self;
        let topo = &state.topology;

        // Unconditionally, before the toggle is read: the previous frame's lines
        // are still in there, so an early return without this leaves a wireframe
        // on screen after it is switched off.
        renderer.overlay.clear();
        if !*wireframe {
            return;
        }

        for entry in solids.iter() {
            // Only what is actually being drawn. `object_is_drawable` is false
            // for the window between `clear_meshes` and the re-upload, and it is
            // the same test `draw_order` applies, so the overlay cannot outline a
            // solid the frame does not show.
            if !entry
                .object
                .is_some_and(|object| scene.object_is_drawable(object))
            {
                continue;
            }
            // A cache hit for every solid that reached here: `sync_scene` built
            // this mesh and dropped the solid outright if it could not. Skipped
            // rather than logged because this runs once a frame, and a producer
            // that fills the console at 60 Hz costs more than the missing lines.
            let Ok(mesh) = meshes.mesh(topo, entry.solid, tol) else {
                continue;
            };
            renderer.overlay.wireframe(
                mesh,
                SOLID_PLACEMENT,
                WIREFRAME_COLOR,
                // Occluded by the solids in front of it: a wireframe that shows
                // through walls reads as an x-ray of the model rather than as an
                // outline of it.
                OverlayDepth::Tested,
            );
        }
    }

    /// Frame the whole scene, or fall back to a sensible default when empty.
    ///
    /// On [`App`] rather than only on [`Aurora`] because it has two callers now:
    /// the exported [`Aurora::zoom_to_fit`] and the `ZoomExtents` command. A
    /// command that re-derived the camera itself would be a second copy of the
    /// render-space-to-model-space widening below, which is exactly the class of
    /// duplication that shows up as "the button and the command disagree".
    fn zoom_to_fit(&mut self) {
        let aspect = self.renderer.aspect();
        // `Scene::bounds` measures what is on the GPU, so it is in **render**
        // space, while the camera lives in model space. Widening back through the
        // origin is the whole of the difference; skipping it would aim the camera
        // one offset away from the model and look, from inside the viewport,
        // exactly like an empty scene.
        let origin = self.meshes.origin();
        match self.scene.bounds() {
            Some((min, max)) => {
                self.camera
                    .fit_bounds(origin.to_model(min), origin.to_model(max), aspect)
            }
            None => {
                self.camera.target = DVec3::ZERO;
                self.camera.distance = 25.0;
            }
        }
    }

    /// Feed one event to the session and act on what it replies.
    ///
    /// **This is the coroutine's caller**, and it is deliberately the only one:
    /// `command/session.rs` reports what happened and leaves the next move to
    /// whoever owns the geometry, which is this file.
    ///
    /// The only move it makes today is the one `session.rs` documents for a
    /// command that asks nothing — run it and [`Session::finish`] it in the same
    /// turn. That is not a simplification of the general case, it is the whole
    /// of what this build can do: `CommandSpec` carries no execution closure, so
    /// a command that *asks* something needs the tool contract `3.2` owns, and
    /// inventing a second one here is what that row exists to prevent. When it
    /// lands, the `Started` arm below is where a tool's first
    /// [`Prompt`](session::Prompt) is asked instead.
    ///
    /// Every reply goes through [`History::record`], which reads the reply and
    /// takes a record only for a completion. So a cancelled command records
    /// nothing without this function knowing that rule.
    ///
    /// **Two conditions gate a record, and they are not the same condition**
    /// (**D48**, taken by `3.2` on the tool path the same day). `record` decides
    /// whether the *reply* is a completion, which keeps Rhino's rule in `1.2`'s
    /// file; this function decides whether there is anything to record at all,
    /// because the ring holds [`Snapshot`]s and a command that changed something
    /// outside one would push a snapshot identical to the last — a Ctrl+Z that
    /// appears to do nothing. `ZoomExtents` moves the camera, which is not in a
    /// `Snapshot` and which Rhino does not undo either.
    ///
    /// `command/tools/runner.rs` states the same rule with a type,
    /// `Effect::Model`, and that is the one that survives: when `3.4` routes
    /// commands through the runner, [`App::perform`] and its `bool` go with it.
    fn dispatch(&mut self, event: CommandEvent) {
        let reply = self.session.handle(event);
        if let Reply::Started(id) = reply {
            let touched_model = self.perform(id);
            let finished = self.session.finish();
            if touched_model {
                self.history.record(&finished, &self.state);
            }
            return;
        }
        // Unreachable as a `Completed` in this build -- every command here
        // starts and ends inside the arm above, so nothing is ever left running
        // for Enter to end. It is written as the general case because that is
        // the path a prompting tool ends on, and `record` ignores every other
        // reply.
        self.history.record(&reply, &self.state);
    }

    /// Carry out a command that has just started, and report whether it changed
    /// the [`Snapshot`] the undo ring holds — which is what decides whether a
    /// record is taken (**D48**; see [`App::dispatch`]).
    ///
    /// Dispatch is on the **canonical name**, not on the [`CommandId`]: an id is
    /// opaque and scoped to the registry that issued it, so there is nothing
    /// else to match on until a spec can carry behaviour. The name comes out of
    /// the registry as an owned `String` because performing the command needs
    /// `&mut self` and the borrow of the spec would still be live.
    ///
    /// The fallback arm is not dead code: it fires if
    /// [`command_registry`] ever registers a name this match does not answer,
    /// which would otherwise leave the user in a mode with no way out but
    /// Escape.
    fn perform(&mut self, id: CommandId) -> bool {
        let Some(name) = self
            .session
            .registry()
            .get(id)
            .map(|spec| spec.name().to_owned())
        else {
            log::error!("aurora: a command started that its own registry cannot name");
            return false;
        };
        match name.as_str() {
            ZOOM_EXTENTS => {
                self.zoom_to_fit();
                false
            }
            other => {
                log::error!("aurora: `{other}` is registered but nothing performs it");
                false
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The object handle: a mirror, and a plain object rather than a class (`2.1a`)
//
// A mirror for D29's reason — `ObjectId` lives in `geometry/objects.rs`, which
// invariant 1 forbids from naming `wasm_bindgen` — but not the same *shape* of
// mirror as `Projection` and `StandardView` above. Those are C-like enums, which
// `wasm-bindgen` exports as plain numbers. A two-field handle has two ways
// across, and the choice between them is recorded here because they are not
// equivalent:
//
// * **A `#[wasm_bindgen] pub struct`** would be a **class**: a pointer into the
//   linear memory of the wasm module, with a `free()` and a finalizer. It is
//   also *moved* when passed back by value, which neuters the JS wrapper — so
//   the obvious future call, `hide(handle)`, would consume the caller's copy.
// * **A plain object** is a value the JS garbage collector owns outright.
//
// The plain object wins on the call sites that exist. Every handle this file
// produces goes straight into `state.svelte.ts`'s reactive `objects` list and
// lives as long as the list does, and `seed()` hands over three of them before
// the user has done anything at all — three pointer wrappers, three `free()`s
// owed, at first load. A plain object owes nothing. It also **parses**, which a
// class does not: the chrome can build `{index: 3, generation: 1}` itself, so
// the type is usable as an *argument* the moment something wants one, which is
// the room `D12` asks to be left for `2.3`'s `Hide`/`Show` and for `Delete`.
//
// The cost, stated because it is real: a plain object compares by identity in
// JavaScript, so two handles naming one object are `!==` and a `Set` of them
// de-duplicates nothing. A class has exactly the same problem, so this is not a
// difference between the options — but it is a trap either way, and the answer
// is a canonical string key, which `state.svelte.ts` provides as `objectKey`.
// ---------------------------------------------------------------------------

/// The TypeScript the chrome sees for [`ObjectHandle`].
///
/// Written out because the type below is an *imported* one: `wasm-bindgen`
/// generates a definition for a class it owns, and nothing at all for a shape it
/// merely names. That is the trade the plain object makes — the declaration is
/// here rather than derived, so it is asserted against in `state.svelte.ts` by
/// being the type the chrome's own signatures are written in.
#[wasm_bindgen(typescript_custom_section)]
const OBJECT_HANDLE_TS: &str = r#"
/**
 * A handle to one object in the scene: a plain value, with no `free()` and
 * nothing to keep alive.
 *
 * **Opaque.** `index` is an arena slot and `generation` is how many times that
 * slot has been reused. Neither counts objects, neither is a draw order, and
 * arithmetic on either is meaningless — `objectCount()` is the count. Two
 * handles name the same object exactly when *both* fields match; `===` compares
 * object identity and will say no to two handles for one object, so compare the
 * fields or a string built from them.
 */
export interface ObjectHandle {
    readonly index: number;
    readonly generation: number;
}
"#;

#[wasm_bindgen]
extern "C" {
    /// An [`ObjectId`] as JavaScript sees it: `{index, generation}`.
    ///
    /// The boundary form only. `ObjectId` stays plain Rust in
    /// `geometry/objects.rs` and is what every module inside the crate passes
    /// around; this exists so the pair can cross without being encoded into one
    /// number, which is impossible to do losslessly (see the module header).
    #[wasm_bindgen(typescript_type = "ObjectHandle")]
    pub type ObjectHandle;
}

impl From<ObjectId> for ObjectHandle {
    fn from(id: ObjectId) -> Self {
        let object = js_sys::Object::new();
        set_u32(&object, "index", id.index());
        set_u32(&object, "generation", id.generation());
        object.unchecked_into()
    }
}

/// Write one `u32` field onto a plain object under construction.
///
/// `f64::from` is exact and always will be: a `u32` is 32 bits and a JavaScript
/// `number` carries 53 of them. That headroom is the whole reason two fields
/// cross where one 64-bit number could not.
fn set_u32(object: &js_sys::Object, key: &str, value: u32) {
    let set = js_sys::Reflect::set(
        object.as_ref(),
        &JsValue::from_str(key),
        &JsValue::from_f64(f64::from(value)),
    );
    // Infallible on an extensible plain object this function just created;
    // `Reflect::set` reports failure only for a frozen or exotic target. Checked
    // in dev builds rather than ignored, because the failure mode — a handle
    // missing a field — would reach the chrome as `undefined` and read as a
    // different object.
    debug_assert!(set.is_ok(), "setting `{key}` on a plain object cannot fail");
    let _ = set;
}

#[wasm_bindgen]
pub struct Aurora {
    inner: Rc<RefCell<App>>,
}

/// Create the renderer for `canvas`. Async because adapter and device requests
/// are promises; a plain function is used rather than an async constructor,
/// which `wasm_bindgen` handles awkwardly.
#[wasm_bindgen]
pub async fn create(canvas: HtmlCanvasElement) -> Result<Aurora, JsValue> {
    console_error_panic_hook::set_once();
    let _ = console_log::init_with_level(log::Level::Info);

    log::info!("aurora: initializing WebGPU renderer");

    let renderer = Renderer::new(canvas).await.map_err(js_err)?;
    let camera = OrbitCamera::default();

    // The ring is seeded with the empty state, so the first command's undo has
    // somewhere to return to. `History::new` clones it; the app keeps the
    // original as its live state, which is the shape `1.2a` settled on.
    let state = Snapshot::default();
    let history = History::new(&state);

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
            next_feature: 1,
            wireframe: false,
            session: Session::new(command_registry()),
            history,
        })),
    })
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

    /// Match the render targets to a new canvas size, in device pixels.
    pub fn resize(&self, width: u32, height: u32) {
        self.inner.borrow_mut().renderer.resize(width, height);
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

    /// Zoom; positive moves closer.
    pub fn zoom(&self, amount: f64) {
        self.inner.borrow_mut().camera.zoom(amount);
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

    /// Jump to a canonical viewpoint. Takes the [`StandardView`] mirror.
    #[wasm_bindgen(js_name = setStandardView)]
    pub fn set_standard_view(&self, view: StandardView) {
        self.inner
            .borrow_mut()
            .camera
            .set_standard_view(view.into());
    }

    /// Outline every drawn solid with its face-boundary edges. Off by default.
    ///
    /// A view mode, so it is a setter and not a per-frame argument: the next
    /// frame reads the flag, and nothing crosses this boundary while the render
    /// loop runs (invariant 6). What "an edge" means is
    /// [`MeshData::edges`](crate::geometry::MeshData::edges) — face boundaries,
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

    /// Frame the whole scene, or fall back to a sensible default when empty.
    ///
    /// The same operation the `ZoomExtents` command runs, through the same
    /// [`App::zoom_to_fit`], so the toolbar button and the typed command cannot
    /// come to mean different things.
    #[wasm_bindgen(js_name = zoomToFit)]
    pub fn zoom_to_fit(&self) {
        self.inner.borrow_mut().zoom_to_fit();
    }

    /// Submit one line of command input, exactly as typed, and read back the
    /// prompt it left behind.
    ///
    /// One submission is one input — the parser never splits on whitespace — so
    /// an empty string is Enter, which repeats the last command when idle and
    /// answers the pending prompt's default keyword when one is running.
    ///
    /// Returning the new [`PromptState`] is a **pull**, not a push: the widget
    /// would ask for it on the next line anyway, and handing it back saves a
    /// second crossing without giving Rust a channel it does not have (**D1**).
    #[wasm_bindgen(js_name = commandInput)]
    pub fn command_input(&self, text: &str) -> PromptState {
        let mut app = self.inner.borrow_mut();
        app.dispatch(CommandEvent::Input(text.to_owned()));
        app.session.prompt_state().into()
    }

    /// Send a key the prompt reacts to that is not a submitted line, and read
    /// back the prompt it left behind.
    ///
    /// Escape only, today: it cancels the running command, or clears the message
    /// when idle. See [`PromptKey`] for why this is an enum and not the DOM's
    /// key string.
    #[wasm_bindgen(js_name = commandKey)]
    pub fn command_key(&self, key: PromptKey) -> PromptState {
        let mut app = self.inner.borrow_mut();
        app.dispatch(CommandEvent::Key(key.into()));
        app.session.prompt_state().into()
    }

    /// Everything the command widget needs, snapshotted.
    ///
    /// The read that follows no input: what the widget renders when it mounts,
    /// and what anything else that changes the prompt — a tool asking its next
    /// question, once `3.2` lands — is observed through.
    #[wasm_bindgen(js_name = commandState)]
    pub fn command_state(&self) -> PromptState {
        self.inner.borrow().session.prompt_state().into()
    }

    /// Add a box whose base sits at `(x, y, z)`; `height` rises along +Z.
    /// All arguments are metres. Returns the new object's id.
    #[wasm_bindgen(js_name = addBox)]
    pub fn add_box(
        &self,
        x: f64,
        y: f64,
        z: f64,
        width: f64,
        depth: f64,
        height: f64,
    ) -> Option<ObjectHandle> {
        // The footprint is centred on `(x, y)` — where the f32 mesh builder's
        // "centred on the local origin, then translated" put it, so the box
        // occupies the same space it always did. Nothing narrows on the way in any
        // more: the profile is f64 because the kernel is (invariant 2).
        let (hx, hy) = (width * 0.5, depth * 0.5);
        let ring = [
            DVec3::new(x - hx, y - hy, z),
            DVec3::new(x + hx, y - hy, z),
            DVec3::new(x + hx, y + hy, z),
            DVec3::new(x - hx, y + hy, z),
        ];
        self.add_solid("box", &Profile::polygon(&ring, &[]), DVec3::Z * height)
    }

    /// Extrude a footprint into a solid.
    ///
    /// `footprint` is a flat `[x0, y0, x1, y1, ...]` list of XY points in metres
    /// (a `Float64Array`, like every other scalar here); winding does not matter.
    /// `height` extrudes along +Z from `base_z`.
    /// Returns the new object's id, or `None` if the input was degenerate.
    #[wasm_bindgen(js_name = addExtrusion)]
    pub fn add_extrusion(
        &self,
        footprint: &[f64],
        base_z: f64,
        height: f64,
    ) -> Option<ObjectHandle> {
        if footprint.len() < 6 || !footprint.len().is_multiple_of(2) {
            log::warn!(
                "aurora: addExtrusion needs at least 3 XY pairs, got {} values",
                footprint.len()
            );
            return None;
        }
        // Nothing widens here any more: the caller's `number`s arrive as the f64
        // they always were. Winding is normalised by `extrude`, so a clockwise
        // footprint still yields outward normals.
        let ring: Vec<DVec3> = footprint
            .chunks_exact(2)
            .map(|c| DVec3::new(c[0], c[1], base_z))
            .collect();

        self.add_solid(
            "extrusion",
            &Profile::polygon(&ring, &[]),
            DVec3::Z * height,
        )
    }

    /// Add a regular prism (column) with its base at `(x, y, z)`.
    #[wasm_bindgen(js_name = addPrism)]
    pub fn add_prism(
        &self,
        x: f64,
        y: f64,
        z: f64,
        radius: f64,
        sides: u32,
        height: f64,
    ) -> Option<ObjectHandle> {
        // Still an N-gon of straight edges, as the f32 builder drew it, so the
        // silhouette is unchanged. D9 wants a *cylinder* here eventually — an
        // exact `Arc` profile, which retires the 1% volume tolerance the mesh
        // builder's test carries — but `extrude` reserves curved profile edges
        // rather than chording them (`0.4b`), so that belongs to the task that
        // adds a cylindrical surface, not to this gate.
        let sides = sides.max(3);
        let ring: Vec<DVec3> = (0..sides)
            .map(|i| {
                let angle = (f64::from(i) / f64::from(sides)) * std::f64::consts::TAU;
                DVec3::new(x + radius * angle.cos(), y + radius * angle.sin(), z)
            })
            .collect();

        self.add_solid("prism", &Profile::polygon(&ring, &[]), DVec3::Z * height)
    }

    /// Build the starter scene, so the viewport is not empty on first load.
    ///
    /// The shapes are [`crate::geometry::seed`]'s, in that module's order, built
    /// through the same three methods above that user input drives. Returns the
    /// new objects' ids, which is all that crosses: the names the object list
    /// shows are presentation and stay in the chrome.
    ///
    /// **The returned ids are a prefix of the seed's own order**, so a caller
    /// may name them positionally. A seed shape is fixed, validated data — the
    /// host gate extrudes and validates all three — so a failure here is a
    /// kernel disagreement rather than bad input, and it stops the scene at the
    /// shape that failed instead of leaving a gap the caller cannot see. The
    /// reason is logged by the `add_*` method that refused.
    pub fn seed(&self) -> Vec<ObjectHandle> {
        let mut ids = Vec::with_capacity(3);

        let Some(id) = self.add_extrusion(&seed::L_PLAN, seed::L_PLAN_BASE_Z, seed::L_PLAN_HEIGHT)
        else {
            return ids;
        };
        ids.push(id);

        let (x, y, z, width, depth, height) = seed::BOX;
        let Some(id) = self.add_box(x, y, z, width, depth, height) else {
            return ids;
        };
        ids.push(id);

        let (x, y, z, radius, sides, height) = seed::PRISM;
        let Some(id) = self.add_prism(x, y, z, radius, sides, height) else {
            return ids;
        };
        ids.push(id);

        ids
    }

    #[wasm_bindgen(js_name = clearObjects)]
    pub fn clear_objects(&self) {
        let mut app = self.inner.borrow_mut();
        app.scene.clear();
        app.solids.clear();
        // A fresh `Topology` reissues `SolidId(0, 0)`, so the cache has to go with
        // it: a cache fed from two topologies silently serves the first one's mesh
        // for the second one's solid — which `0.5b` found with a test, not by
        // reading.
        //
        // The `Document` beside it is deliberately untouched: nothing puts an
        // `Element` in it yet, and clearing the drawn solids is not the same
        // operation as discarding the semantic model. The row that mints
        // elements (`3.2`/`3.4`) owns deciding what this button means then.
        app.state.topology = Topology::new();
        app.meshes = TessCache::new(RenderOrigin::ZERO);
    }

    #[wasm_bindgen(js_name = objectCount)]
    pub fn object_count(&self) -> usize {
        self.inner.borrow().scene.object_count()
    }

    /// Extrude `profile` along `sweep`, validate the result, and draw it.
    ///
    /// `None` — with the reason logged — if the profile cannot be extruded or the
    /// solid does not validate. `state.svelte.ts` reports that to the user as
    /// "degenerate input", which is what the f32 path's empty mesh meant too.
    fn add_solid(&self, label: &str, profile: &Profile, sweep: DVec3) -> Option<ObjectHandle> {
        let mut app = self.inner.borrow_mut();

        let feature = FeatureId::new(app.next_feature);
        app.next_feature += 1;
        // Copied out of the `RefMut`: `Tolerance` is `Copy`, and borrowing it in
        // place would hold a shared borrow of the whole `App` across the `&mut`
        // that `extrude` needs.
        let tol = app.tol;

        let solid = match extrude(&mut app.state.topology, profile, sweep, feature, &tol) {
            Ok(solid) => solid,
            Err(err) => {
                log::warn!("aurora: refusing to add a {label}: {err}");
                return None;
            }
        };

        let defects = validate_solid(&app.state.topology, solid, &tol);
        if !defects.is_empty() {
            log::error!(
                "aurora: the {label} built an invalid solid, {} defect(s); not drawing it",
                defects.len()
            );
            for defect in &defects {
                log::error!("aurora:   {defect}");
            }
            return None;
        }

        app.solids.push(DocumentSolid {
            solid,
            label: label.to_owned(),
            color: DEFAULT_COLOR,
            object: None,
        });
        app.sync_scene();

        // `sync_scene` drops a solid it cannot tessellate, so the entry is still
        // here — and carries an object — only if the whole path succeeded. Found
        // by `SolidId` rather than by position: a comparison of two lengths
        // could not tell "this one failed" from "an unrelated one did".
        let object = app
            .solids
            .iter()
            .find(|entry| entry.solid == solid)
            .and_then(|entry| entry.object)?;
        // Total since `2.1a`: every handle an arena can issue crosses, so a
        // `None` from here now means one thing only — the solid was not built.
        Some(object.into())
    }
}

fn js_err(message: String) -> JsValue {
    JsValue::from_str(&message)
}
