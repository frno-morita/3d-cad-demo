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
//! # Spending a record: [`undo`](Aurora::undo) and [`redo`](Aurora::redo) (`1.5`)
//!
//! The ring had taken a record per completed command since `1.2` and nothing
//! could spend one, so Ctrl+Z did nothing at all. Two exports close that, and
//! three rules around them are this file's rather than `History`'s:
//!
//! * **What a restore invalidates is derived state, and all of it goes**
//!   ([`App::resync`]). A restored [`Snapshot`] restores the topology's arena
//!   slots and generations, so a later mint reuses a [`SolidId`] the undone
//!   solid held — which makes both mesh caches, CPU and GPU, wrong rather than
//!   merely stale.
//! * **A running command refuses.** See [`App::rewind`]; `Polyline` already
//!   spells `Undo` as a prompt keyword meaning something else.
//! * **The caller-driven paths rebase the ring** ([`App::rebase_history`]). The
//!   `add_*` boundary and [`clearObjects`](Aurora::clear_objects) change
//!   `state.topology` without taking a record, so the ring's floor would
//!   otherwise predate solids [`App::solids`] still holds.
//!
//! What is deliberately **not** here: no autocomplete, no line history, no
//! clickable option chips. Those are affordances over `PromptState` and belong
//! to the widget, not to the boundary.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use glam::DVec3;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlCanvasElement;

use crate::camera::{self, OrbitCamera};
use crate::command::acquire::{
    marker_ring, ndc_from_pixels, screen_axes, Acquire, Acquired, PointerView,
};
use crate::command::history::{History, HistoryError, Snapshot};
use crate::command::registry::{CommandId, CommandSpec, Registry};
use crate::command::session::{self, Answer, CommandEvent, Reply, Session};
use crate::command::tools::{
    BoxTool, Circle, Effect, ExtrudeCrv, FeatureSeq, Line, Outcome, Polyline, Rectangle,
    ToolContext, ToolRunner,
};
use crate::geometry::objects::DisplayMirror;
use crate::geometry::seed;
use crate::geometry::OverlayDepth;
use crate::kernel::ops::extrude::{extrude, Profile};
use crate::kernel::tess::{solid_bounds, RenderOrigin, TessCache};
use crate::kernel::tol::Tolerance;
use crate::kernel::topo::{validate_solid, SolidId};
use crate::model::{Document, ElementId};
use crate::renderer::Renderer;
use crate::scene::{ObjectDesc, ObjectId, RenderPlacement, Scene};
use crate::snap;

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

/// Colour of the rubber-band line from the last picked point to the pointer.
///
/// Drawn [`OverlayDepth::OnTop`], unlike the wireframe: a preview is not part of
/// the model and must not be hidden by the model it is being drawn against —
/// half a rubber band disappearing behind a wall reads as the tool having lost
/// the pick.
const RUBBER_BAND_COLOR: [f32; 4] = [0.98, 0.76, 0.24, 0.9];

/// Colour of the object-snap marker. Deliberately not
/// [`RUBBER_BAND_COLOR`]: the marker is the answer to "what will this click
/// take?", and a user scanning for it should not have to distinguish it from the
/// line it sits on the end of.
const SNAP_MARKER_COLOR: [f32; 4] = [0.24, 0.84, 0.98, 1.0];

/// Half-width of the snap marker, in device pixels.
///
/// Converted to metres per frame through
/// [`OrbitCamera::pixels_per_metre_at`], so the glyph is a constant size on
/// screen at any zoom — the rule `4.0`'s gumball follows, and the only one that
/// makes a marker readable at both 1 m and 1 km.
const SNAP_MARKER_HALF_PX: f64 = 6.0;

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

/// JS-facing mirror of [`snap::SnapKind`]: one kind of object snap, as the snap
/// bar's checkboxes name them.
///
/// **An enum rather than the bitset itself**, for the reason [`PromptKey`] is an
/// enum rather than a key string. [`SnapKindSet`](crate::snap::SnapKindSet) is a `u32` whose bit positions
/// are `SnapKind`'s discriminants, and crossing it as a number would put a
/// second copy of that encoding in TypeScript — the chrome would have to know
/// that `End` is bit 0, and a variant reordered in Rust would silently re-point
/// every checkbox. Crossing the *kind* instead means the encoding never leaves
/// this crate.
///
/// The variants and their order are the JS ABI — see the note above the other
/// mirrors, and `crate/tests/purity.rs`, which fails if this list and
/// `snap.rs`'s stop matching.
#[wasm_bindgen]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SnapKind {
    End,
    Mid,
    Center,
    Quadrant,
    Perpendicular,
    Tangent,
    Near,
}

impl From<snap::SnapKind> for SnapKind {
    fn from(value: snap::SnapKind) -> Self {
        match value {
            snap::SnapKind::End => Self::End,
            snap::SnapKind::Mid => Self::Mid,
            snap::SnapKind::Center => Self::Center,
            snap::SnapKind::Quadrant => Self::Quadrant,
            snap::SnapKind::Perpendicular => Self::Perpendicular,
            snap::SnapKind::Tangent => Self::Tangent,
            snap::SnapKind::Near => Self::Near,
        }
    }
}

impl From<SnapKind> for snap::SnapKind {
    fn from(value: SnapKind) -> Self {
        match value {
            SnapKind::End => Self::End,
            SnapKind::Mid => Self::Mid,
            SnapKind::Center => Self::Center,
            SnapKind::Quadrant => Self::Quadrant,
            SnapKind::Perpendicular => Self::Perpendicular,
            SnapKind::Tangent => Self::Tangent,
            SnapKind::Near => Self::Near,
        }
    }
}

/// The canonical name of the one command the **app itself** performs.
///
/// A constant because [`command_registry`] registers it and [`App::perform`]
/// dispatches on it, and a command registered under a name nothing performs is
/// a mode the user can enter and not leave.
const ZOOM_EXTENTS: &str = "ZoomExtents";

/// The application's one [`Registry`], and the [`ToolRunner`] that drives the
/// tools in it.
///
/// **Two halves, and only one of them is a list of names.** A drawing tool is
/// registered through [`ToolRunner::register`], which puts the spec in the
/// registry and the factory in the runner in one call — so a command cannot
/// reach the user with no behaviour behind it by someone forgetting a line
/// (`3.2` built it that way for exactly this call site). `ZoomExtents` is the
/// other half: the app performs it directly, because it moves the camera and a
/// camera is not something a `Tool` may write.
///
/// **Still short, and still because of `D12`.** A registered name is an accepted
/// input; accepting one is backwards-compatible and withdrawing one is not, so
/// this holds only what the app can carry out today. `Delete`, `SelAll`,
/// `SelNone`, `Hide`, `Show` and `Lock` are `2.3`'s. Phase 3's six drawing tools
/// are all here as of `TOOL-33` — `Line` (`3.2`), `Box` and `ExtrudeCrv`
/// (`3.3`), `Polyline`, `Rectangle` and `Circle` (`3.6`). Registering a name
/// here before its tool exists would hand the user a command that starts, asks
/// nothing and never ends.
///
/// **A tool is registered by a row that owns this file, never by the row that
/// built it** — a seam in the ownership graph rather than a delay anyone chose.
/// `3.3` owned `command/tools` and this file is not in it, so the two tools it
/// built were unreachable from the browser for a day: a `Box` nobody can type is
/// a `Box` whose solid cannot fail to be drawn. `3.7` registered those two;
/// `TOOL-33` registered `3.6`'s three. A seventh tool arrives the same way —
/// built there, registered here by its own row.
///
/// A refused registration is logged and skipped rather than panicking: `insert`
/// refuses a duplicate name or one the parser cannot read back as a bare word,
/// which is a programming error in this function, and taking the whole renderer
/// down at startup for it would trade a missing command for a blank page.
fn command_registry() -> (Registry, ToolRunner) {
    let mut registry = Registry::new();
    let mut runner = ToolRunner::new();

    // Evaluated in order, each borrow ending with its call, so this is six
    // registrations and one error path rather than six copies of it. Curve tools
    // first, then the two that mint elements: the order is the reader's, not the
    // registry's, which issues ids on insertion and matches names on lookup.
    for registration in [
        runner.register::<Line>(&mut registry),
        runner.register::<Polyline>(&mut registry),
        runner.register::<Rectangle>(&mut registry),
        runner.register::<Circle>(&mut registry),
        runner.register::<BoxTool>(&mut registry),
        runner.register::<ExtrudeCrv>(&mut registry),
    ] {
        if let Err(error) = registration {
            log::error!("aurora: tool not registered: {error}");
        }
    }
    for spec in [CommandSpec::new(ZOOM_EXTENTS).alias("ze")] {
        if let Err(error) = registry.insert(spec) {
            log::error!("aurora: command not registered: {error}");
        }
    }

    (registry, runner)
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
    /// The colour of a solid with **no element behind it**, and the seed
    /// [`ObjectDesc`] is created with.
    ///
    /// Not the resolved colour of a [`Held::ByDocument`] entry: that one's truth
    /// is `Element::color_override` and it reaches the GPU through
    /// [`DocumentSolid::display`], in the same [`App::sync_scene`] pass that
    /// created the object, so no frame sees this value for it.
    color: [f32; 4],
    object: Option<ObjectId>,
    /// What keeps this entry alive, and — for a solid the document holds — which
    /// element says how it is drawn. See [`Held`].
    held: Held,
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
    /// A [`Held::ByCaller`] solid resolves to [`DisplayMirror::shown`] and that
    /// is not a default standing in for a missing element — `addBox` and friends
    /// write nothing into the [`Document`], so being shown in the colour it was
    /// created with is the whole truth about it.
    fn display(&self, document: &Document) -> DisplayMirror {
        let Held::ByDocument(element) = self.held else {
            return DisplayMirror::shown(self.color);
        };
        match document.element(element) {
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

/// What keeps a solid on screen — and therefore what takes it off again.
///
/// Two lifetimes meet in `App::solids` as of `3.7`, and they are **not** the
/// same rule, so each entry says which it is rather than leaving a reader to
/// infer it from whether some element happens to name it:
///
/// * A solid a **tool** minted is the realised geometry of an
///   [`Element`](crate::model::Element). The document decides how long it is
///   drawn: the moment no element references it — an undo, a future `Delete` —
///   it goes. The variant **carries that element** (`2.3a`), because the same
///   fact answers a second question: how the solid is drawn. Visibility and
///   colour live on the `Element` (`2.3`, `F0a`) and the render side keeps only
///   a mirror, so without the handle there is nothing to refresh the mirror
///   *from* — the entry's `label` and `color` are a cache with no element
///   behind them, which is exactly what `F2` is to retire.
/// * A solid the `add_*` boundary built has no element at all. `addBox`,
///   `addExtrusion` and `addPrism` put nothing in the
///   [`Document`](crate::model::Document), deliberately — see
///   [`Aurora::clear_objects`] — so applying the document's rule to one would
///   drop the entire starter scene the first time a tool reported
///   [`Effect::Model`].
///
/// So this is a **correctness** marker rather than bookkeeping: without it
/// [`App::adopt_document_solids`] cannot tell "nothing references this any more"
/// from "nothing ever did".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Held {
    /// An `Element` in the document references this solid, and stops drawing it
    /// the moment none does. The handle is that element — re-seated on every
    /// [`App::adopt_document_solids`] scan, never assumed to outlive one, since
    /// an undo restores the element arena's slots and generations too.
    ByDocument(ElementId),
    /// The JS `add_*` boundary created it directly. It lives until
    /// [`Aurora::clear_objects`].
    ByCaller,
}

/// Which way along the undo ring one step is taken.
///
/// **One parameter rather than two near-identical methods.** Undo and redo
/// differ in exactly one line — which [`History`] call is made — and agree on
/// everything around it: the same refusal while a command is running, the same
/// invalidation of both mesh caches, the same re-adoption of the document. Two
/// copies of that sequence would drift the first time either grows a step, and
/// the half that drifted would be the one nobody tested.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rewind {
    /// Back one record, towards the oldest state the ring retains.
    Undo,
    /// Forward one record, towards the newest state that was undone.
    Redo,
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
    ///
    /// **One issuer per `Topology`, and this is it** — `3.3`'s
    /// [`FeatureSeq`](crate::command::tools::FeatureSeq) says why and names this
    /// field as the one to hand over. The app's own `add_solid` path and every
    /// minting tool draw from the same counter, because two issuers would both
    /// mint `FeatureId(1)` into one topology and give two derivations the same
    /// [`PersistentName`](crate::kernel::topo::id::PersistentName). It is
    /// deliberately **not** in the [`Snapshot`], so undo cannot rewind it and
    /// reissue a name over different geometry.
    features: FeatureSeq,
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
    /// The undo ring. Fed by [`ToolRunner`] and by nothing else since `3.4`, so
    /// "one record per completed command" holds without any call site knowing
    /// it.
    history: History,
    /// The drawing tools, and the session-scoped curves they write.
    ///
    /// Beside the [`Session`] rather than inside it: `1.1`'s session owns
    /// modality and input resolution and deliberately runs nothing, and the
    /// runner is what turns a reply into a tool step.
    runner: ToolRunner,
    /// Pointer settings: which snaps are armed and which constraints are on.
    ///
    /// **Here because `Session` holds neither** (`D38`, and `3.1` says so): the
    /// session carries the active CPlane and the last point, and constraint
    /// state is the status bar's. `Acquire` is `Copy` and holds no borrow, so
    /// this costs a field.
    acquire: Acquire,
    /// The point under the pointer, as of the last pointer event, or `None` when
    /// nothing is being drawn.
    ///
    /// **State, and deliberately so, in a file that otherwise keeps none.** The
    /// preview is redrawn every frame from the render loop while the pointer
    /// events that produce it arrive at their own rate, so the last acquired
    /// point has to survive between them. Invariant 6 is not strained by this:
    /// nothing crosses the boundary per frame, and this is written by the
    /// pointer events that already cross.
    preview: Option<Acquired>,
    /// Viewport size in device pixels, as [`Aurora::resize`] was last given it.
    ///
    /// Kept because the pointer path needs it and the renderer publishes only
    /// its aspect ratio: an NDC conversion needs the width, and the snap radius
    /// and the marker size are both measured against the height. Device pixels,
    /// which is the unit `resize` is called in and the unit
    /// [`snap::Snapper::radius_px`] is documented in — there is one pixel space
    /// at this boundary and this is it.
    viewport_px: (f64, f64),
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
    ///
    /// **The display mirror is refreshed afterwards, over every entry** (`2.3a`).
    /// That is a second pass and not a line inside the loop above, because the
    /// two answer different questions: the loop asks *does this solid have
    /// geometry on the GPU*, and hiding an element changes neither the mesh nor
    /// the object nor the [`ObjectId`]. Folded into the loop, a hide would reach
    /// the frame only when something unrelated re-tessellated the solid — which
    /// is the shape of bug where the model is right and the screen is not.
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

        // Every entry that has an object, including the ones just created: an
        // object is born [`DisplayMirror::shown`] in [`DEFAULT_COLOR`], and this
        // is what makes a hidden element's object hidden — and an overridden
        // colour its own — before the first frame that could show it otherwise.
        let App {
            scene,
            state,
            solids,
            ..
        } = self;
        for entry in solids.iter() {
            let Some(object) = entry.object else {
                continue;
            };
            scene.set_object_display(object, entry.display(&state.document));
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
    ///
    /// **The producers are separate functions and the clear is not one of
    /// them.** There are two now — the wireframe view mode and `3.4`'s drawing
    /// preview — and they are independent: a rubber band must not vanish because
    /// the wireframe is off. Clearing once here, and never inside a producer, is
    /// what lets a third be added by adding a call.
    fn rebuild_overlay(&mut self) {
        // Unconditionally, before any producer runs: the previous frame's lines
        // are still in there, so a producer that returns early would otherwise
        // leave its last frame on screen after it stopped drawing.
        self.renderer.overlay.clear();
        self.draw_wireframe();
        self.draw_preview();
    }

    /// Outline every drawn solid with its face-boundary edges, if the view mode
    /// is on. Does not clear: see [`App::rebuild_overlay`].
    fn draw_wireframe(&mut self) {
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

        if !*wireframe {
            return;
        }

        for entry in solids.iter() {
            // Only what the frame is actually drawing, asked through the one
            // predicate that answers that question: `object_is_drawn` is false
            // for the window between `clear_meshes` and the re-upload *and* for
            // an element the document hides, and it agrees with `draw_order` by
            // construction rather than by repeating its condition.
            //
            // This asked `object_is_drawable` until `2.3a`, under a comment
            // claiming that was "the same test `draw_order` applies". True when
            // `0.8b` wrote it, false the moment `2.3` made `draw_order`
            // visibility-aware: a hidden solid was then shaded by nothing and
            // outlined here, a wireframe ghost of an object that is not on
            // screen. `object_is_drawable` is deliberately *not* visibility-aware
            // — it is `sync_scene`'s "already set up" test, and inverting that
            // would re-upload a hidden mesh every sync — so the fix belongs to
            // this caller, not to it.
            if !entry
                .object
                .is_some_and(|object| scene.object_is_drawn(object))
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

    /// Feed one event to the command line, through the tool runner.
    ///
    /// **The runner is the caller of the session's coroutine, and this is the
    /// caller of the runner.** `3.2` wrote the ask/answer/commit loop once so
    /// that no tool has to remember the undo rule; routing every event through
    /// it is what makes that true of the *application* and not only of the
    /// tests. `Session::handle` is called inside [`ToolRunner::handle`] and no
    /// longer here — two callers would be two state machines.
    ///
    /// **There is now exactly one caller of [`History::record`] in the whole
    /// crate, and it is not this one** (**D48**). This function used to gate a
    /// record on a `bool` returned by `App::perform`, meaning "did this change
    /// the `Snapshot`" — the ring holds `Snapshot`s, so a command that changed
    /// something outside one would push a snapshot identical to the last and
    /// cost the user a Ctrl+Z that appears to do nothing. The runner states that
    /// same rule with a type, [`Effect::Model`](crate::command::tools::Effect),
    /// and `1.3` recorded in writing that the type is the one that survives. So
    /// the `bool` is gone, and with it the second call site `1.2` put in one
    /// place.
    ///
    /// The one thing left for this function is the command the runner has no
    /// tool for. `ToolRunner::handle` deliberately leaves such a command
    /// *running* — it belongs to whoever else drives the session, which is this
    /// file — so [`App::perform`] carries it out and ends it.
    fn dispatch(&mut self, event: CommandEvent) {
        let App {
            session,
            state,
            history,
            runner,
            features,
            ..
        } = self;
        let outcome = runner.handle(
            event,
            &mut ToolContext {
                session,
                state,
                history,
                features,
            },
        );
        self.settle(outcome);
    }

    /// Answer the pending prompt with something that did not come from the
    /// command line, and settle what came of it.
    ///
    /// The counterpart to [`App::dispatch`], and deliberately the *only* other
    /// way into the runner from this file:
    /// [`ToolRunner::answer`](crate::command::tools::ToolRunner::answer) shares
    /// the advance/commit path a typed line takes, so a command finished by a
    /// click records exactly once, refuses on the same terms, and sets
    /// `last_point` for the relative coordinate that may follow.
    ///
    /// **Takes an [`Answer`], not a point** (`D12`). The one caller today is
    /// [`App::click`], but a gumball drag and a `2.3` selection click answer the
    /// same way, and `Answer::Number` is what a future "pick the height" would
    /// send — a `DVec3` parameter would have to be widened for each of them.
    fn answer(&mut self, answer: &Answer) {
        let App {
            session,
            state,
            history,
            runner,
            features,
            ..
        } = self;
        let outcome = runner.answer(
            answer,
            &mut ToolContext {
                session,
                state,
                history,
                features,
            },
        );
        self.settle(outcome);
    }

    /// Act on what one event did: report a refusal, redraw what the model now
    /// holds, and carry out a command no tool answers to.
    ///
    /// **Shared by both routes into the runner, and that is the point.** A typed
    /// line and a click produce the same [`Outcome`], so anything keyed on one —
    /// the undo record, the adoption below — must be keyed in one place or the
    /// two routes drift the first time either grows a step.
    fn settle(&mut self, outcome: Outcome) {
        // A tool that refuses to commit says why in the kernel's own terms
        // (`ToolError`), and the command has already ended by the time it does.
        // Logged rather than surfaced in the prompt: `PromptState::error` is the
        // session's field for a *refused input*, and writing a commit failure
        // into it would need `Session::ask` on a command that is over.
        if let Some(Err(error)) = &outcome.commit {
            log::warn!("aurora: the command could not be completed: {error}");
        }

        // The one effect that touches the `Snapshot` is the one that can change
        // which solids the document references — which is the same condition the
        // runner takes its undo record on, and for the same reason.
        if matches!(outcome.commit, Some(Ok(Effect::Model))) {
            self.adopt_document_solids();
        }

        // Three states are distinguishable here and only one of them is ours: a
        // tool asked a question (the runner is running), a tool ran and
        // committed (`commit` is `Some`), or no tool exists for the command —
        // which is the only case this file performs.
        if let Reply::Started(id) = outcome.reply {
            if !self.runner.is_running() && outcome.commit.is_none() {
                self.perform(id);
            }
        }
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
    fn adopt_document_solids(&mut self) {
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
                if matches!(entry.held, Held::ByDocument(_)) {
                    entry.held = Held::ByDocument(element);
                }
                return true;
            }
            if entry.held == Held::ByCaller {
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
                held: Held::ByDocument(element),
            });
        }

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

    /// Step the document one record along the undo ring and put the scene back
    /// in step, or say why it was refused.
    ///
    /// **The ring has taken a record per completed command since `1.2`, and
    /// until now nothing spent one.** [`History::undo`] had no call site outside
    /// `command/`'s own tests, so a user drew a wall, pressed Ctrl+Z and watched
    /// nothing at all happen.
    ///
    /// The restore itself is one assignment — `History` overwrites the whole
    /// [`Snapshot`], document and topology together, so there is no half-state a
    /// caller can produce. What this adds is the three things that assignment
    /// invalidates, in [`App::resync`].
    ///
    /// **Refused while a command is running**, naming the command. Two reasons,
    /// and the second is the one that decides it. A mid-flight tool has been
    /// asked questions and has not yet been handed a [`Workspace`](crate::command::tools::Workspace),
    /// so its own state is not in the ring and would survive an undo it knows
    /// nothing about — it would then commit against a topology that moved under
    /// it. And `3.6`'s `Polyline` already answers `Undo` as a *prompt keyword*,
    /// meaning "drop the last point"; one chord that means "drop the last point"
    /// during `Polyline` and "drop the last command" everywhere else is a chord
    /// whose effect the user cannot predict. Refusing reserves both readings
    /// (**D12**): accepting Ctrl+Z mid-command later is additive, withdrawing it
    /// would not be.
    ///
    /// The refusal is a `String` because it is bound for
    /// [`PromptState::error`], which is where a refused *input* is already
    /// reported — see [`Aurora::undo`]. A [`HistoryError`] is turned into one
    /// here rather than crossing the boundary as a type of its own: nothing in
    /// the chrome would branch on the variant, and its `Display` text is written
    /// for a reader.
    fn rewind(&mut self, direction: Rewind) -> Result<(), String> {
        if let Some(running) = self
            .session
            .active_command()
            .and_then(|id| self.session.registry().get(id))
            .map(|spec| spec.name().to_owned())
        {
            return Err(format!(
                "{running} is running; finish it or press Escape first"
            ));
        }

        // Disjoint fields: the ring assigns over the live state, which is the
        // shape `1.2a` settled on and the reason both live on `App`.
        let App { history, state, .. } = self;
        match direction {
            Rewind::Undo => history.undo(state),
            Rewind::Redo => history.redo(state),
        }
        .map_err(|err: HistoryError| err.to_string())?;

        self.resync();
        Ok(())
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
    fn resync(&mut self) {
        self.meshes.clear();
        self.scene.clear_meshes();
        self.preview = None;
        // Idempotent, and recomputes the drawn set from whatever the restored
        // document references — which is exactly what a restore leaves behind.
        self.adopt_document_solids();
    }

    /// Make the ring's oldest reachable state the one the app is in now,
    /// discarding what it held.
    ///
    /// **The `add_*` and `clearObjects` boundary changes `state.topology`
    /// without taking a record, and this is the price of that.** Both write
    /// solids that no `Element` references ([`Held::ByCaller`]) — the starter
    /// scene is three of them — so the ring's floor would otherwise predate
    /// geometry [`App::solids`] still holds: unwinding to it restores a topology
    /// those [`SolidId`]s are not in, they fail to tessellate, and
    /// [`App::sync_scene`] drops them. Safe, and wrong-looking: the starter
    /// scene vanishes one shape at a time and no error names a cause.
    ///
    /// Rebasing instead of recording, because neither call is a command: `1.2`
    /// takes a record per completed *command*, and making the clear undoable is
    /// `2.3`'s `Delete` and its own row. Recording would not fix it either — an
    /// undo past the record lands on the same stale floor.
    ///
    /// Discarding is what the [`History`] API allows: there is no way to rewrite
    /// the floor of a ring in place, and applying the caller's solid to every
    /// snapshot already in it is not a thing a snapshot ring can do. It is
    /// logged when something was actually discarded, because losing an undo
    /// stack silently is worse than losing it.
    fn rebase_history(&mut self) {
        if self.history.can_undo() || self.history.can_redo() {
            log::info!(
                "aurora: the add/clear boundary changed the model outside the undo ring; \
                 discarding {} undo(s) and {} redo(s)",
                self.history.undo_depth(),
                self.history.redo_depth()
            );
        }
        self.history = History::new(&self.state);
    }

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
    fn click(&mut self, x_px: f64, y_px: f64) {
        if self.session.mode() != session::Mode::AwaitingPoint {
            return;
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

    /// Carry out a command that has no tool behind it, and end it.
    ///
    /// Dispatch is on the **canonical name**, not on the [`CommandId`]: an id is
    /// opaque and scoped to the registry that issued it, so there is nothing
    /// else to match on until a spec can carry behaviour. The name comes out of
    /// the registry as an owned `String` because performing the command needs
    /// `&mut self` and the borrow of the spec would still be live.
    ///
    /// **No undo record, on any path** — see [`App::dispatch`]. `ZoomExtents`
    /// moves the camera, which is not in a [`Snapshot`] and which Rhino does not
    /// undo either; anything here that *did* change the model would be a command
    /// that should have been a `Tool`, since that is the only route to a record.
    ///
    /// The fallback arm is not dead code: it fires if [`command_registry`] ever
    /// registers a name that neither a tool nor this match answers, which would
    /// otherwise leave the user in a mode with no way out but Escape. It still
    /// finishes the command, for that reason.
    fn perform(&mut self, id: CommandId) {
        let name = self
            .session
            .registry()
            .get(id)
            .map(|spec| spec.name().to_owned());
        match name.as_deref() {
            Some(ZOOM_EXTENTS) => self.zoom_to_fit(),
            Some(other) => {
                log::error!("aurora: `{other}` is registered but nothing performs it");
            }
            None => {
                log::error!("aurora: a command started that its own registry cannot name");
            }
        }
        self.session.finish();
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
    fn acquire_at(&self, x_px: f64, y_px: f64) -> Option<Acquired> {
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

    /// Draw the rubber band and the snap marker for the point under the pointer.
    ///
    /// **Render space, and the conversion is the whole of the care needed
    /// here.** `0.8b` settled that [`OverlayLines`](crate::geometry::OverlayLines)
    /// does *not* subtract the render origin, and an acquired point is in model
    /// space — so every point below goes through
    /// [`RenderOrigin::to_render`]. Skipping it draws the preview one full
    /// offset away from the cursor with no error reported anywhere, which is the
    /// failure `0.8b` corrected this row's brief to prevent.
    ///
    /// **`OnTop`, unlike the wireframe**: a preview that is occluded by the
    /// model reads as the tool having lost the pick.
    ///
    /// Nothing here hardcodes "exactly one segment": the band is a call per
    /// segment against the same producer, which is the room `D12` asks to be
    /// left for SmartTrack's inference lines.
    fn draw_preview(&mut self) {
        let Some(preview) = self.preview else {
            return;
        };
        let origin = self.meshes.origin();
        let live = origin.to_render(preview.point());

        // From the last picked point, which is the session's — not a copy this
        // file keeps. `None` is the first pick of a command, where a rubber band
        // would have nothing to stretch from.
        if let Some(reference) = self.session.last_point() {
            self.renderer.overlay.line(
                origin.to_render(reference),
                live,
                RUBBER_BAND_COLOR,
                OverlayDepth::OnTop,
            );
        }

        if !preview.is_snapped() {
            return;
        }
        // Constant screen size: metres per pixel *at the marked point*, so the
        // glyph is the same size whether it is on the near corner or the far one.
        let (_, height_px) = self.viewport_px;
        let Some(per_metre) = self
            .camera
            .pixels_per_metre_at(preview.point(), height_px)
            .filter(|scale| *scale > 0.0)
        else {
            return;
        };
        let Some((right, up)) = screen_axes(&self.camera) else {
            return;
        };
        let ring = marker_ring(live, SNAP_MARKER_HALF_PX / per_metre, right, up);
        self.renderer
            .overlay
            .polyline(&ring, SNAP_MARKER_COLOR, OverlayDepth::OnTop);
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

    // Read before the canvas is moved into the renderer, which takes it by
    // value.
    let (canvas_width, canvas_height) = (canvas.width(), canvas.height());
    let renderer = Renderer::new(canvas).await.map_err(js_err)?;
    let camera = OrbitCamera::default();

    // The ring is seeded with the empty state, so the first command's undo has
    // somewhere to return to. `History::new` clones it; the app keeps the
    // original as its live state, which is the shape `1.2a` settled on.
    let state = Snapshot::default();
    let history = History::new(&state);
    let (registry, runner) = command_registry();
    // What the canvas already is, so the pointer works before the first resize.
    // `Renderer::new` configured its surface from these, and a zero here would
    // make every pointer event refuse until the `ResizeObserver` first fires.
    let viewport_px = (f64::from(canvas_width), f64::from(canvas_height));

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
            acquire: Acquire::new(),
            preview: None,
            viewport_px,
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
    ///
    /// The size is also kept, because the pointer path needs it: the renderer
    /// publishes its aspect ratio and not its dimensions, while an NDC
    /// conversion needs the width and the snap radius needs the height. This is
    /// the call that defines what a "pixel" means everywhere on this boundary —
    /// [`Aurora::pointer_move`] is in the same units.
    pub fn resize(&self, width: u32, height: u32) {
        let mut app = self.inner.borrow_mut();
        app.renderer.resize(width, height);
        app.viewport_px = (f64::from(width), f64::from(height));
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

    /// Undo the last completed command.
    ///
    /// One record per completed command, which is the rule `1.2` built and
    /// `3.4` made true of every route into a tool: a command finished by a click
    /// and one finished by a typed line take exactly one record each, so one
    /// call here steps back exactly one command either way. Camera moves, view
    /// toggles and snap settings are not in the ring and are not stepped —
    /// Rhino does not undo them either.
    ///
    /// **Returns the [`PromptState`] it left behind, with a refusal in
    /// [`PromptState::error`]** — the field a refused input already uses, so the
    /// existing command line renders this with no new affordance. That matters
    /// more here than anywhere else on this boundary: "nothing to undo" and "the
    /// ring dropped it" mean very different things to someone who has just lost
    /// work, and reporting neither is indistinguishable from a broken key
    /// binding, which is the state this row found the app in.
    ///
    /// A successful undo says nothing, deliberately. The model visibly changes,
    /// and the only other channel is `message` — which the widget renders as the
    /// prompt *label*, so writing "Undo" into it would replace `Command` until
    /// the next input.
    pub fn undo(&self) -> PromptState {
        self.rewind(Rewind::Undo)
    }

    /// Redo the last undone command.
    ///
    /// The exact counterpart of [`Aurora::undo`], including how a refusal comes
    /// back. Recording after an undo discards the forward states, so a redo is
    /// available only until the next completed command.
    pub fn redo(&self) -> PromptState {
        self.rewind(Rewind::Redo)
    }

    /// The shared half of [`Aurora::undo`] and [`Aurora::redo`]: step, then
    /// report the prompt with any refusal written into it.
    ///
    /// The prompt is read *after* the step because a step can change it — it
    /// cannot today, since a running command refuses, but it is the same pull
    /// every other export makes (**D1**) and reading it first would be a second
    /// rule to remember when that changes.
    fn rewind(&self, direction: Rewind) -> PromptState {
        let mut app = self.inner.borrow_mut();
        let refusal = app.rewind(direction).err();
        let mut prompt: PromptState = app.session.prompt_state().into();
        // Only on refusal. On success the session's own error stands: a
        // rejected input is still rejected, and clearing it here would make
        // Ctrl+Z a way to dismiss a message it had nothing to do with.
        if refusal.is_some() {
            prompt.error = refusal;
        }
        prompt
    }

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

    /// Empty the scene: every drawn solid, and the model behind it.
    ///
    /// **The whole [`Snapshot`] goes, document included, and `3.7` is the row
    /// that had to decide that** — the note here used to say the `Document` was
    /// deliberately untouched because nothing put an `Element` in it yet, and
    /// named the element-minting row as the one to settle it. That row has
    /// landed, and once elements exist the old behaviour is not conservative but
    /// wrong: [`App::adopt_document_solids`] draws what the document references,
    /// so a clear that left the elements standing would put every shape back on
    /// screen at the next completed command. A button whose effect the next
    /// command silently reverses is worse than either honest answer.
    ///
    /// A fresh [`Topology`](crate::kernel::topo::Topology) reissues
    /// `SolidId(0, 0)`, so the [`TessCache`] goes
    /// with it: a cache fed from two topologies silently serves the first one's
    /// mesh for the second one's solid — which `0.5b` found with a test, not by
    /// reading.
    ///
    /// **Not undoable, not recorded, and since `1.5` not undoable *past*
    /// either.** `1.2` takes a record per completed *command*, and this is not
    /// one; making the clear itself a command is `2.3`'s `Delete` and its own
    /// row. What `1.5` had to settle is what the ring means afterwards. The note
    /// here used to accept that "an undo returns to a state this button
    /// discarded", which cost nothing while nothing could undo — and the moment
    /// Ctrl+Z worked it became half a resurrection: the document's elements come
    /// back and are re-adopted, while the [`Held::ByCaller`] solids this call
    /// dropped from [`App::solids`] do not, leaving a scene that is neither the
    /// one cleared nor the one left. So the ring is rebased on the empty state
    /// ([`App::rebase_history`]) and nothing before the clear is reachable,
    /// which is what "not undoable" was always meant to say.
    ///
    /// [`App::features`] is deliberately *not* reset: it is one issuer per
    /// session, so two solids never share a `PersistentName` derivation across a
    /// clear.
    #[wasm_bindgen(js_name = clearObjects)]
    pub fn clear_objects(&self) {
        let mut app = self.inner.borrow_mut();
        app.scene.clear();
        app.solids.clear();
        app.state = Snapshot::default();
        app.meshes = TessCache::new(RenderOrigin::ZERO);
        // The pointer may have been snapped to geometry that no longer exists.
        // Dropped rather than recomputed: this call has no pointer position, and
        // the next move re-acquires.
        app.preview = None;
        // Last, so the floor of the ring is the state this call leaves, not the
        // one it found.
        app.rebase_history();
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

        let feature = app.features.issue();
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
            // Nothing in the `Document` references it — this path mints no
            // `Element` — so the document's lifetime rule must not be applied to
            // it. See [`Held`].
            held: Held::ByCaller,
        });
        app.sync_scene();
        // The solid is now in `state.topology` and in no undo record, so the
        // ring's floor predates it. See [`App::rebase_history`] — without this
        // the first Ctrl+Z after `1.5` unwinds the starter scene out from under
        // the entries that still hold it.
        app.rebase_history();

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
