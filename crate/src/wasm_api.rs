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
//!   edit. **A gumball drag keeps this true rather than breaking it** (`4.3`):
//!   it moves the solid's own coordinates through
//!   [`kernel::ops::transform`](crate::kernel::ops::transform) when the pointer
//!   is released, and the placement it used to preview the gesture goes back to
//!   the identity.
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
//! Since `F2` it is also what a **new document** contains — see
//! [`Aurora::new_document`], which calls it. That is what makes the scene
//! conditional: a boot that restores a document never starts a new one, so it
//! never seeds.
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
//! * **One caller-driven path still rebases the ring** ([`App::rebase_history`]):
//!   [`clearObjects`](Aurora::clear_objects) changes `state.topology` without
//!   taking a record, so the ring's floor would otherwise predate solids
//!   [`App::solids`] still holds. It is the only one left — the `add_*`
//!   boundary has taken a [`History::push`] since `F4c`, and `2.5`'s performed
//!   commands (`Delete`, `Hide`, `Show`, and the typed `Undo`/`Redo` that share
//!   [`App::rewind`] with the exports below) follow that pattern rather than
//!   this one.
//!
//! What is deliberately **not** here: no autocomplete, no line history, no
//! clickable option chips. Those are affordances over `PromptState` and belong
//! to the widget, not to the boundary.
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
//! # Mesh export: the same boundary, a different producer (`F4b`)
//!
//! [`exportGlb`](Aurora::export_glb), [`exportObj`](Aurora::export_obj) and
//! [`exportStl`](Aurora::export_stl) hand back a byte string per call, the way
//! `saveDocument` does, and for the same two reasons: one crossing per user
//! action (invariant 6), and no format knowledge on this side of the line.
//! `persist::export` decides what an export contains — which elements, where
//! their origin is, and what a refusal says — and it decided all three of those
//! once so the formats cannot drift.
//!
//! Three properties are worth stating because they are easy to break here:
//!
//! * **An export is a read.** It takes no clock, mints no identity, does not
//!   touch [`App::head`] and does not mark the document saved: producing a
//!   `.stl` is not saving the drawing, and telling the user it was would lose
//!   work. That is the whole difference between this and [`App::save`].
//! * **OBJ crosses as bytes, not as a string.** It is the one writer that
//!   returns text, and narrowing all three to `Uint8Array` is what lets the
//!   chrome hold one destination path for every format (`F2`'s `Destination`)
//!   instead of one per encoding.
//! * **Every element gets tessellated, so this is not a per-frame call**, and
//!   nothing here caches the result: the [`TessCache`] is keyed to the render
//!   origin, and an export is deliberately about the object's own centre.
//!
//! # The drafting export, and where its options live (`F5b`)
//!
//! [`exportDxf`](Aurora::export_dxf) joins them for a format that is not a mesh
//! — a plan, in linework — and it is the first export that takes **options**:
//! which fact names a layer, and whether the coordinates are the document's or
//! the site's. They cross as arguments from the chrome rather than as a default
//! chosen here, so that the options dialog nobody has written yet replaces two
//! constants in `state.svelte.ts` instead of unpicking this boundary (**D12**).
//!
//! That is also why [`App::export`] now takes `impl FnOnce` instead of a `fn`
//! pointer: the options travel *with the writer*, in the closure, so the shared
//! seam keeps deciding one thing — which model an export is of — and gains
//! nothing per format.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use glam::{DAffine3, DMat4, DVec3};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::HtmlCanvasElement;

use crate::camera::{self, OrbitCamera, Ray};
use crate::command::acquire::{
    marker_ring, ndc_from_pixels, screen_axes, Acquire, Acquired, PointerView,
};
use crate::command::history::{History, HistoryError, Snapshot};
use crate::command::registry::{CommandId, CommandSpec, Registry};
use crate::command::session::{self, Answer, CommandEvent, Expect, Prompt, Reply, Session};
use crate::command::tools::mint::mint_extrusion;
use crate::command::tools::{
    BoxTool, Circle, Effect, ElementOptions, ExtrudeCrv, FeatureSeq, Line, Outcome, Polyline,
    Rectangle, ToolContext, ToolRunner, Workspace,
};
use crate::geometry::objects::DisplayMirror;
use crate::geometry::seed;
use crate::geometry::OverlayDepth;
use crate::gumball::{self, Axis, Drag, Gumball, Handle, HandleHit, HandleKind};
use crate::kernel::ops::transform::transform_solid;
use crate::kernel::tess::{solid_bounds, RenderOrigin, TessCache};
use crate::kernel::tol::Tolerance;
use crate::kernel::topo::SolidId;
use crate::model::{Document, DrawnCurve, ElementId, GeometryError, Unit};
use crate::persist::{
    self, decode, encode, DocumentFile, DocumentId, ExportError, Head, Timestamp,
};
use crate::pick::Aabb;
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

/// Colour of a curve the document holds — a line, polyline, rectangle or
/// circle the user drew and committed (`3.8`).
///
/// Opaque and darker than [`WIREFRAME_COLOR`], because the two say different
/// things and are drawn in the same depth class. A wireframe is an *annotation
/// over* a surface, so it is translucent and lets the shading through; a drawn
/// curve is a document object in its own right, with nothing behind it to show.
/// Deliberately not [`RUBBER_BAND_COLOR`] either: the preview answers "where
/// will this go?" and vanishes at commit, so a committed curve that kept the
/// preview's colour would leave the user unable to tell a live rubber band from
/// the four curves already on screen.
const CURVE_COLOR: [f32; 4] = [0.10, 0.11, 0.13, 1.0];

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

/// Half-width of the snap marker, in **screen (CSS) pixels** (`3.9`).
///
/// Scaled by the device pixel ratio at the draw site — the overlay is sized in
/// device pixels, so an unscaled 6 would draw at half size on a 2x display,
/// exactly the way the unscaled snap radius captured at half feel — then
/// converted to metres per frame through
/// [`OrbitCamera::pixels_per_metre_at`], so the glyph is a constant size on
/// screen at any zoom: the rule `4.0`'s gumball follows, and the only one that
/// makes a marker readable at both 1 m and 1 km.
const SNAP_MARKER_HALF_PX: f64 = 6.0;

/// The three axis colours of the gumball: X red, Y green, Z blue.
///
/// The convention every CAD gumball uses, and it is a convention worth keeping
/// rather than a palette choice — a user who has used Rhino, Revit or Blender
/// reads which arrow is which without a legend. Slightly desaturated so a
/// handle over a lit surface is a widget rather than a highlight, and opaque:
/// these are drawn [`OverlayDepth::OnTop`], where transparency would let the
/// model tint a control the user is aiming at.
const GUMBALL_AXIS_COLORS: [[f32; 4]; 3] = [
    [0.93, 0.29, 0.31, 1.0],
    [0.42, 0.80, 0.35, 1.0],
    [0.33, 0.55, 0.96, 1.0],
];

/// Colour of the handle under the pointer, or the one being dragged.
///
/// One colour for both states on purpose: "this is what you are about to grab"
/// and "this is what you have grabbed" are the same claim about the same
/// handle, and a second highlight colour would have to be told apart mid-drag,
/// when the pointer is moving and the widget is not what the user is looking at.
const GUMBALL_ACTIVE_COLOR: [f32; 4] = [1.0, 0.85, 0.25, 1.0];

/// Half-width of the square drawn at a scale handle's marker point, in
/// **screen (CSS) pixels** (`4.4`).
///
/// Scaled by the device pixel ratio at the draw site, the way
/// [`SNAP_MARKER_HALF_PX`] is: the widget's metres-per-pixel is metres per
/// *device* pixel, so an unscaled 4 drew the scale squares at half size on a 2x
/// display while the snap marker beside them was full size.
///
/// **Converted through the widget's own metres-per-pixel, not through
/// [`OrbitCamera::pixels_per_metre_at`] at the marker's position.** That is
/// `4.0`'s single-scale rule: every dimension of the widget is a fraction of one
/// conversion taken at the gumball origin, and a glyph scaled at its own depth
/// would swell on the near axis and shrink on the far one while the arrows
/// stayed put. The snap marker is the opposite case and is right to be — it
/// marks a point in the model, not part of a rigid widget.
const GUMBALL_MARKER_HALF_PX: f64 = 4.0;

/// Where a solid this file draws sits, in render space.
///
/// **Was a constant identity until `4.1`, and the comment it carried predicted
/// exactly this change**: the mesh carries absolute model coordinates with the
/// render origin already subtracted (see the module header), so a solid nobody
/// has moved is placed by the identity and there was nothing to store. A gumball
/// drag gives a solid a model-space transform, and this is the one function that
/// narrows it — both consumers call it ([`App::sync_scene`] writes the object's
/// placement, [`App::draw_wireframe`] places the outline), so the wireframe
/// cannot drift from the solid it outlines by one of the two being updated
/// alone.
///
/// [`RenderPlacement::for_render_mesh`] rather than `from_model`, and that
/// distinction is a whole offset: see its own docs. The transform is applied in
/// model space, so it is the same number whatever the render origin currently
/// is, which is what lets `sync_scene` re-derive every placement after the
/// origin moves instead of trying to correct the old ones.
fn solid_placement(origin: RenderOrigin, transform: DAffine3) -> RenderPlacement {
    RenderPlacement::for_render_mesh(origin, DMat4::from(transform))
}

/// Every solid the document's elements reference, as a set.
///
/// [`App::delete_selection`]'s before-and-after read: the difference across a
/// removal is exactly what that removal orphaned, cascaded openings included,
/// while a solid still referenced by *any* surviving element — two elements may
/// name one solid — is in both sets and therefore kept.
fn referenced_solids(document: &Document) -> BTreeSet<SolidId> {
    document
        .elements()
        .filter_map(|(_, element)| element.solid())
        .collect()
}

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

/// JS-facing mirror of [`persist::LayerPolicy`]: which fact about an element
/// decides the DXF layer it is drawn on (`F5b`).
///
/// **The name is the pure one, deliberately.** A mirror may rename on the way
/// across — [`PromptMode`] does — and the reason not to here is that
/// `LayerPolicy` is already specific enough to read alone in a flat JavaScript
/// namespace, while a `DxfLayers` would be a second spelling for a reader to
/// hold and a `MIRROR_TYPE_RENAMES` line for the drift check to undo.
///
/// The variants and their order are the JS ABI — see the note above the other
/// mirrors. **Not in `MIRRORS` yet**, and that is a gap rather than a
/// composition like [`GumballHandle`] below: `crate/tests/purity.rs` is not
/// `F5b`'s file, so the row that registers this pair — and [`PromptKey`], which
/// has been unregistered since `1.3` — is filed on the board.
#[wasm_bindgen]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum LayerPolicy {
    /// One layer per level, by name.
    PerLevel,
    /// One layer per element class.
    PerClass,
}

impl From<persist::LayerPolicy> for LayerPolicy {
    fn from(value: persist::LayerPolicy) -> Self {
        match value {
            persist::LayerPolicy::PerLevel => Self::PerLevel,
            persist::LayerPolicy::PerClass => Self::PerClass,
        }
    }
}

impl From<LayerPolicy> for persist::LayerPolicy {
    fn from(value: LayerPolicy) -> Self {
        match value {
            LayerPolicy::PerLevel => Self::PerLevel,
            LayerPolicy::PerClass => Self::PerClass,
        }
    }
}

/// JS-facing mirror of [`persist::PlanCoordinates`]: which frame a plan export
/// writes its coordinates in (`F5b`).
///
/// [`PlanCoordinates::Site`] is refused — as
/// [`ExportError::NotGeoreferenced`](crate::persist::ExportError::NotGeoreferenced),
/// which crosses as a thrown `Error` like every other refusal here — on a
/// document with no georeference. That is a *user* condition rather than a bug,
/// so the sentence has to arrive intact: it is the one export failure whose file
/// would otherwise look correct, since metres from an arbitrary origin and
/// metres from a survey origin are indistinguishable until somebody sets the
/// drawing out.
///
/// Naming, ABI and the `MIRRORS` gap: see [`LayerPolicy`] above.
#[wasm_bindgen]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PlanCoordinates {
    /// Metres from the document's own origin.
    Local,
    /// Projected site coordinates, through the document's georeference.
    Site,
}

impl From<persist::PlanCoordinates> for PlanCoordinates {
    fn from(value: persist::PlanCoordinates) -> Self {
        match value {
            persist::PlanCoordinates::Local => Self::Local,
            persist::PlanCoordinates::Site => Self::Site,
        }
    }
}

impl From<PlanCoordinates> for persist::PlanCoordinates {
    fn from(value: PlanCoordinates) -> Self {
        match value {
            PlanCoordinates::Local => Self::Local,
            PlanCoordinates::Site => Self::Site,
        }
    }
}

/// One grabbable part of the gumball, as JavaScript sees it: what the handle
/// does and which frame axis it does it on, as one value (`4.1`).
///
/// # This is a composition, not a mirror, and that is why it is not in `MIRRORS`
///
/// [`Handle`](crate::gumball::Handle) is a *pair* —
/// [`HandleKind`](crate::gumball::HandleKind) and
/// [`Axis`](crate::gumball::Axis) — so there is no single pure declaration for
/// `crate/tests/purity.rs`'s mirror check to compare this against; it is
/// `ObjectSummary`'s case rather than `SnapKind`'s. Two mirrors and a plain
/// `{kind, axis}` object would have been the other shape, and it was refused for
/// a reason that outlives the ownership of a test file: **the flat enum cannot
/// drift, because the compiler checks it.** [`From<Handle>`] below is an
/// exhaustive match over both pairs, so a fifth `HandleKind` — or a renamed
/// `Axis` variant — is a build failure here, which is the drift the mirror check
/// exists to catch and the *one* of its four cases the compiler can see. What it
/// gives up is the axis and the kind as separately readable values in TypeScript,
/// which no caller wants yet and which arrives, if it ever does, as an additive
/// second export.
///
/// The variant order is the JS ABI: a `wasm_bindgen` C-like enum crosses as its
/// discriminant, and the generated `.d.ts` names them, so the chrome switches on
/// `GumballHandle.TurnZ` rather than on a number.
#[wasm_bindgen]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum GumballHandle {
    MoveX,
    MoveY,
    MoveZ,
    PlaneX,
    PlaneY,
    PlaneZ,
    TurnX,
    TurnY,
    TurnZ,
    ScaleX,
    ScaleY,
    ScaleZ,
}

impl From<Handle> for GumballHandle {
    fn from(handle: Handle) -> Self {
        // For the planar and rotation handles the axis is the plane's
        // **normal** (`4.0`), so `PlaneZ` slides in the frame's XY plane and
        // `TurnZ` turns about Z. Named for what the user does, not for what the
        // widget is made of.
        match (handle.kind(), handle.axis()) {
            (HandleKind::Translate, Axis::X) => Self::MoveX,
            (HandleKind::Translate, Axis::Y) => Self::MoveY,
            (HandleKind::Translate, Axis::Z) => Self::MoveZ,
            (HandleKind::PlanarTranslate, Axis::X) => Self::PlaneX,
            (HandleKind::PlanarTranslate, Axis::Y) => Self::PlaneY,
            (HandleKind::PlanarTranslate, Axis::Z) => Self::PlaneZ,
            (HandleKind::Rotate, Axis::X) => Self::TurnX,
            (HandleKind::Rotate, Axis::Y) => Self::TurnY,
            (HandleKind::Rotate, Axis::Z) => Self::TurnZ,
            (HandleKind::Scale, Axis::X) => Self::ScaleX,
            (HandleKind::Scale, Axis::Y) => Self::ScaleY,
            (HandleKind::Scale, Axis::Z) => Self::ScaleZ,
        }
    }
}

/// Where adopted bytes stand relative to the user's file — what
/// [`loadDocument`](Aurora::load_document) takes as the document's saved
/// baseline (`F3b`).
///
/// **Every byte source funnels through one load call, and they do not all mean
/// the same thing.** A file the user just picked *is* what is on disk, so the
/// document opens clean and an untouched tab closes without a prompt. A
/// recovered autosave is, by the rule that offered it, strictly newer than the
/// last explicit save: that work exists in browser storage and in nothing the
/// user can hand to anybody, so the dirty dot and the close prompt must be up
/// from the first frame. `F3a` closed exactly that hole for the live session,
/// and it reopened one boot later, because [`App::adopt_file`] ended in
/// [`App::mark_saved`] whatever the bytes were.
///
/// **An enum rather than a `bool`, for [`SnapKind`]'s reason one level up.**
/// The call site reads `Adopt.Modified` rather than a positional `true`, and a
/// third arrival with its own answer — a template, an import that opens
/// untitled — is a variant here rather than a second flag every existing caller
/// must pass (**D12**).
///
/// **An argument rather than a `markModified` export beside the load**, which
/// was the other shape `F3b` weighed. Adoption and the baseline it leaves are
/// one fact, and two calls can be half made: a future caller that loads bytes
/// and forgets the second call gets the silent direction of this very defect
/// back. Requiring the answer is what [`App::saved`] argues for one level down
/// — a comparison cannot be forgotten by a call site that does not know it
/// exists.
///
/// The variants and their order are the JS ABI: a `wasm_bindgen` C-like enum
/// crosses as its discriminant, so the chrome names `Adopt.Saved` rather than a
/// number. This is **not** a D29 mirror — there is no pure declaration behind
/// it, because which of these two a byte source is is a fact about the chrome's
/// door, not about the document.
#[wasm_bindgen]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Adopt {
    /// The bytes are a file that exists: the document opens **clean**, and the
    /// baseline is what was just loaded.
    Saved,
    /// The bytes are work no file holds: the document opens **modified**, and
    /// stays so until an explicit save gives it a baseline.
    Modified,
}

/// The canonical name of the one command the **app itself** performs.
///
/// A constant because [`command_registry`] registers it and [`App::perform`]
/// dispatches on it, and a command registered under a name nothing performs is
/// a mode the user can enter and not leave.
const ZOOM_EXTENTS: &str = "ZoomExtents";

/// The selection, visibility and history commands the app performs (`2.5`).
///
/// Constants for [`ZOOM_EXTENTS`]'s reason: each name is written twice — once
/// registered, once matched — and a literal that drifts between the two is a
/// command the user can start and the app cannot answer.
const DELETE: &str = "Delete";
/// See [`DELETE`].
const HIDE: &str = "Hide";
/// See [`DELETE`].
const SHOW: &str = "Show";
/// See [`DELETE`].
const SEL_ALL: &str = "SelAll";
/// See [`DELETE`].
const SEL_NONE: &str = "SelNone";
/// See [`DELETE`].
const UNDO: &str = "Undo";
/// See [`DELETE`].
const REDO: &str = "Redo";
/// The display-unit command (`1.6`). See [`DELETE`] for why it is a constant —
/// and unlike its siblings it *prompts*: [`App::perform`] asks the question and
/// [`App::apply_display_unit`] applies the answer, so this name is matched in
/// both places.
const UNITS: &str = "Units";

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
/// this holds only what the app can carry out today. The selection, visibility
/// and history names — `Delete`, `Hide`, `Show`, `SelAll`, `SelNone`, `Undo`,
/// `Redo` — are `2.5`'s, performed by [`App::perform`]; `Lock` stays
/// unregistered, because [`Element`](crate::model::Element) has no lock field
/// yet and a name with nothing behind it is exactly what this paragraph
/// refuses. Phase 3's six drawing tools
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
    // Performed commands (`App::perform`), not tools: prefix matching resolves
    // `d`, `h`, `sh`, `sela`, `seln` and `red` with no alias, and an alias
    // once accepted cannot be withdrawn (D12). The two aliases here are Rhino's
    // `ze` — and `u`, which `1.6` *owes*: `u` resolved `Undo` by unique prefix
    // until `Units` was registered, and D12 forbids withdrawing an accepted
    // input, so the exact alias keeps yesterday's keystroke meaning what it
    // meant (`un` is honestly ambiguous now, and says so).
    for spec in [
        CommandSpec::new(ZOOM_EXTENTS).alias("ze"),
        CommandSpec::new(DELETE),
        CommandSpec::new(HIDE),
        CommandSpec::new(SHOW),
        CommandSpec::new(SEL_ALL),
        CommandSpec::new(SEL_NONE),
        CommandSpec::new(UNDO).alias("u"),
        CommandSpec::new(REDO),
        CommandSpec::new(UNITS),
    ] {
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
    /// The seed colour the [`ObjectDesc`] is created with, and the fallback a
    /// defect is drawn in.
    ///
    /// Not the resolved colour of a live entry: that one's truth is
    /// `Element::color_override` and it reaches the GPU through
    /// [`DocumentSolid::display`], in the same [`App::sync_scene`] pass that
    /// created the object, so no frame sees this value while the element
    /// resolves.
    color: [f32; 4],
    object: Option<ObjectId>,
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
    transform: DAffine3,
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
    element: ElementId,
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
    fn display(&self, document: &Document) -> DisplayMirror {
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
    /// The undo ring. Fed by [`ToolRunner`] — one record per completed command
    /// (`3.4`) — and, since `F4c`, by [`Aurora::add_solid`] through
    /// [`History::push`], the primitive that API documents for exactly this
    /// caller: a model change committed from a panel rather than a command.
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
    head: Head,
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
    saved: Option<Snapshot>,
    /// Viewport size in device pixels, as [`Aurora::resize`] was last given it.
    ///
    /// Kept because the pointer path needs it and the renderer publishes only
    /// its aspect ratio: an NDC conversion needs the width, and the snap radius
    /// and the marker size are both measured against the height. Device pixels,
    /// which is the unit `resize` is called in and the unit
    /// [`snap::Snapper::radius_px`] is documented in — there is one pixel space
    /// at this boundary and this is it.
    viewport_px: (f64, f64),
    /// What the gumball is attached to, or `None` for nothing selected (`4.1`).
    ///
    /// **One object, and the boundary is shaped so that a set is additive.**
    /// Nothing in the crate had a notion of selection before this row — `2.3`
    /// gave the document visibility and stopped there — so this is the smallest
    /// thing the widget can hang on rather than a selection *model*. The
    /// roadmap's shift-click and window select want a set, and every export
    /// below is written so that one arrives as a new call (`selectMore`, say)
    /// rather than as a changed signature: `selection` already answers with a
    /// handle the caller must not do arithmetic on, and
    /// [`Gumball::at_bounds_centre`] takes an [`Aabb`], which is a union away
    /// from covering several objects (D12). `2.5`'s `SelAll`/`SelNone` write
    /// this same slot — which is why `SelAll` selects only a *sole* drawn
    /// object and refuses several, saying so ([`App::select_all`]).
    ///
    /// An [`ObjectId`], not an index or a `SolidId`: it is the handle the pick
    /// returns and the one JavaScript already holds, and it survives another
    /// object being removed (invariant 7).
    selection: Option<ObjectId>,
    /// The gumball handle under the pointer, as of the last pointer move.
    ///
    /// Drawing state, kept for [`App::draw_preview`]'s reason: the widget is
    /// redrawn every frame while pointer events arrive at their own rate, so the
    /// highlight has to survive between them. Cleared when the pointer resolves
    /// to no handle, so a stale highlight cannot outlive the cursor that made it.
    hover: Option<Handle>,
    /// The drag in progress, or `None` when nothing is being dragged.
    drag: Option<HandleDrag>,
}

/// One gumball drag in progress: `4.0`'s [`Drag`], plus what it is moving.
///
/// **The [`Drag`] holds the frame the gumball had when the drag began, so the
/// widget may be re-derived every frame without the anchor chasing it** — which
/// it does, since [`App::gumball`] recomputes the widget from the object's
/// current bounds. That is `4.0`'s stated reason for a drag being a separate
/// value rather than state on the `Gumball`, and it is what makes "the object
/// follows the pointer and the widget follows the object" safe.
struct HandleDrag {
    /// `4.0`'s drag: the handle, its frame, and the anchor the delta is measured
    /// from. Not `Copy`, because a rotation accumulates.
    drag: Drag,
    /// The object being transformed. Re-read at every step rather than resolved
    /// once, so a drag whose object is deleted mid-gesture moves nothing instead
    /// of moving whatever took its place.
    object: ObjectId,
    /// The object's preview transform when the drag began — the identity in
    /// every path that exists today, since `4.3` made a completed drag a model
    /// edit and left this field at rest.
    ///
    /// **The delta is composed with this, never with the object's current
    /// transform.** A drag reports its total displacement from the anchor, so
    /// accumulating step by step would apply the whole of every intermediate
    /// move again and send the object off at a multiple of the pointer's speed.
    ///
    /// Kept rather than assumed to be the identity because it is also what
    /// [`App::cancel_drag`] restores and what
    /// [`App::end_gumball_drag`] compares against to tell "the pointer never
    /// moved" from "the drag measured something": that comparison is exact
    /// float equality on purpose — a gesture in which
    /// [`App::drag_gumball_to`] never once succeeded leaves the entry holding
    /// this value bit for bit, and costs no undo record.
    start: DAffine3,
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
                                placement: solid_placement(self.meshes.origin(), entry.transform),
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
        //
        // The placement is refreshed in the same pass, and for a reason the
        // display half does not have: it is *derived from the render origin*
        // (`solid_placement`), which the `retarget_origin` above may just have
        // moved. A dragged object whose placement was written once would be
        // correct until the document grew past the origin's threshold and then
        // shift by the whole offset — the failure `RenderPlacement` exists to
        // make impossible, arriving through the one door that is not a
        // constructor. Re-deriving from the model-space transform costs a matrix
        // multiply per object per sync, which is per completed command.
        let App {
            scene,
            state,
            solids,
            meshes,
            ..
        } = self;
        let origin = meshes.origin();
        for entry in solids.iter() {
            let Some(object) = entry.object else {
                continue;
            };
            scene.set_object_display(object, entry.display(&state.document));
            scene.set_object_placement(object, solid_placement(origin, entry.transform));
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
    /// them.** There are three now — the wireframe view mode, the document's
    /// drawn curves (`3.8`) and `3.4`'s drawing preview — and they are
    /// independent: a rubber band must not vanish because the wireframe is off.
    /// Clearing once here, and never inside a producer, is what let the third be
    /// added by adding a call, and is what lets a fourth be.
    ///
    /// **Order is blend order within a depth class, not a priority.** The two
    /// depth-tested producers overlap on screen, [`WIREFRAME_COLOR`] is
    /// translucent and [`CURVE_COLOR`] is not, so the curves go second and paint
    /// over an outline that crosses them rather than being tinted by it.
    fn rebuild_overlay(&mut self) {
        // Unconditionally, before any producer runs: the previous frame's lines
        // are still in there, so a producer that returns early would otherwise
        // leave its last frame on screen after it stopped drawing.
        self.renderer.overlay.clear();
        self.draw_wireframe();
        self.draw_curves();
        self.draw_preview();
        // Last, so the widget paints over anything it overlaps within its depth
        // class: it is the one overlay the user aims a pointer at, and a rubber
        // band drawn across a handle would hide the thing being grabbed.
        self.draw_gumball();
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

        // Read before the loop: `meshes.mesh` borrows the cache for as long as
        // the `&MeshData` it returns is alive, and the origin is a `Copy` scalar
        // pair that the loop cannot change.
        let origin = meshes.origin();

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
                // The same derivation `sync_scene` wrote into the object, from
                // the same model-space transform: a dragged solid's outline
                // moves with its shaded faces, and there is one place that knows
                // how (`solid_placement`).
                solid_placement(origin, entry.transform),
                WIREFRAME_COLOR,
                // Occluded by the solids in front of it: a wireframe that shows
                // through walls reads as an x-ray of the model rather than as an
                // outline of it.
                OverlayDepth::Tested,
            );
        }
    }

    /// Draw every curve the document holds, as its segments (`3.8`). Does not
    /// clear: see [`App::rebuild_overlay`].
    ///
    /// **Read from the document every frame, which is what makes undo work
    /// here.** A drawn curve has been a document object since `3.5`, so it is in
    /// the [`Snapshot`] the ring restores; a producer that read it once and
    /// cached would have to be told about undo, load and `newDocument`
    /// separately. There is no toggle either, unlike the wireframe: a curve is
    /// not a view mode, it is a thing the user drew and can save.
    ///
    /// Depth-**tested**, with the wireframe rather than with the preview: a
    /// curve is model geometry, so a wall in front of it hides it. An overlay
    /// that showed through would read as an x-ray of the model — the reason
    /// [`App::draw_wireframe`] gives — and the exception `OnTop` exists for is
    /// UI a user has to be able to grab.
    fn draw_curves(&mut self) {
        // Destructured because the overlay lives in `renderer` while the
        // document lives in `state` and the render origin in `meshes`.
        let App {
            renderer,
            state,
            meshes,
            ..
        } = self;
        // Model space to render space, subtracted exactly once and by the
        // caller: `OverlayLines` takes render coordinates and never offsets them
        // itself (invariant 3, and `geometry/mod.rs` says so at length). A curve
        // is stored in absolute model coordinates, so unlike a mesh straight
        // from `kernel::tess` it has not been through this yet.
        let origin = meshes.origin();

        for (_, curve) in state.document.curves() {
            // Irrefutable today, and deliberately written so that the day
            // `DrawnCurve::Arc` is minted this stops compiling: an arc drawn as
            // its defining polygon is the silent wrongness the enum exists to
            // prevent, and chording one belongs to whoever adds the variant.
            let DrawnCurve::Polyline(polyline) = curve;

            // A plain loop over the one definition of the curve's segments,
            // closing side included (`2.4`, folding `IDEA-164`). The wrap-around
            // used to be restated here, in a wasm-gated body no runner compiles
            // (D40), where dropping it would have drawn three sides of every
            // rectangle on a green board; `Polyline::segments` states it once,
            // host-tested.
            for (start, end) in polyline.segments() {
                renderer.overlay.line(
                    origin.to_render(start),
                    origin.to_render(end),
                    CURVE_COLOR,
                    OverlayDepth::Tested,
                );
            }
        }
    }

    /// Frame everything the document can show — meshes and drawn curves — or
    /// fall back to a sensible default when there is nothing at all.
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
        // exactly like an empty scene. It happens HERE, before the union below,
        // because the curves' box has never been through the origin subtraction —
        // unioning across the two spaces would frame that same one-offset-away
        // nowhere for every far-from-origin document.
        let origin = self.meshes.origin();
        let meshes = self
            .scene
            .bounds()
            .map(|(min, max)| (origin.to_model(min), origin.to_model(max)));
        // The curves' box, straight from the document and already model space
        // (`2.4`): a drawn curve is not in the scene — the scene mirrors meshes
        // (`2.3`) and [`App::draw_curves`] reads the document every frame — so
        // before this union a curves-only document took the empty arm below,
        // and an outlying curve stayed off screen with nothing able to
        // navigate to it.
        let curves = self.state.document.curve_bounds();
        let framed = match (meshes, curves) {
            (Some((a_lo, a_hi)), Some((b_lo, b_hi))) => Some((a_lo.min(b_lo), a_hi.max(b_hi))),
            (one, None) | (None, one) => one,
        };
        match framed {
            Some((min, max)) => self.camera.fit_bounds(min, max, aspect),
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
    /// file — so [`App::perform`] carries it out and ends it. What comes back is
    /// what `perform` refused with, if it did — see [`App::settle`] for why the
    /// refusal rides the return value rather than the session.
    ///
    /// **It also carries the one document fact input resolution needs** (`1.7`):
    /// the display unit an unsuffixed length is typed in. `Session` holds no
    /// `Document` on purpose, so the fact is pushed in here, per event — see the
    /// comment on the assignment for why that beats telling it at each of the
    /// four places a document's unit can change.
    fn dispatch(&mut self, event: CommandEvent) -> Option<String> {
        // The session reads an unsuffixed typed length in the document's
        // display unit (`1.7`), and this is where it is told what that unit is:
        // the one path in the app that hands *text* to the parser.
        //
        // **Read from the document per event, not cached and not pushed**, for
        // [`App::draw_curves`]'s reason one layer up: the unit is a `Document`
        // fact, so undo, a load, `newDocument` and the `Units` command each
        // change it by replacing or editing the `Snapshot`, and a session told
        // at those four sites would be four places to remember and one silent
        // 1000x error the day a fifth appears. One assignment per keystroke
        // costs nothing measurable beside parsing the line it precedes.
        //
        // [`App::answer`] deliberately does not do this: a click arrives as an
        // `Answer` in metres, already resolved, with no text and no unit to
        // read it in.
        self.session
            .set_display_unit(self.state.document.display_unit());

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
        self.settle(outcome)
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
        // `settle`'s return is a *performed* command's refusal, and a performed
        // command starts from a typed name: `ToolRunner::answer` can only answer
        // a command already running, never start one, so there is no refusal to
        // carry on this route and nothing to hand the caller.
        let _ = self.settle(outcome);
    }

    /// Act on what one event did: report a refusal, redraw what the model now
    /// holds, and carry out a command no tool answers to.
    ///
    /// **Shared by both routes into the runner, and that is the point.** A typed
    /// line and a click produce the same [`Outcome`], so anything keyed on one —
    /// the undo record, the adoption below — must be keyed in one place or the
    /// two routes drift the first time either grows a step.
    ///
    /// Returns [`App::perform`]'s refusal when the event performed a command and
    /// the command had something to refuse — `None` on every other path. It
    /// rides the return value because the session cannot be handed an error from
    /// outside: its error field belongs to the *input* path, is private with its
    /// setter, and is cleared on the next event either way. The one export that
    /// can put the text in front of the user ([`Aurora::command_input`]) is the
    /// top of this call stack, so the value flows there and nowhere else.
    fn settle(&mut self, outcome: Outcome) -> Option<String> {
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
                return self.perform(id);
            }
        }

        // The other reply this file owns (`1.6`): a keyword answered a command
        // no tool is running, which today is exactly the `Units` prompt. The
        // runner passed the answer through untouched — its `advance` is a no-op
        // with no active tool, deliberately ("that command belongs to whoever
        // else is driving this session"). The name check keeps a future
        // prompting command from landing in the wrong arm, and every tool path
        // is excluded twice over: a mid-run tool means `is_running`, and a
        // committing one means `commit` is `Some`.
        if let Reply::Answered(Answer::Keyword(keyword)) = &outcome.reply {
            if !self.runner.is_running() && outcome.commit.is_none() {
                let name = self
                    .session
                    .active_command()
                    .and_then(|id| self.session.registry().get(id))
                    .map(|spec| spec.name().to_owned());
                if name.as_deref() == Some(UNITS) {
                    let keyword = keyword.clone();
                    return self.apply_display_unit(&keyword);
                }
            }
        }
        None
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
        self.refuse_while_running()?;
        // A live gumball gesture is discarded first, for the same reason a
        // mid-flight tool refuses the whole call: since `4.3` a drag ends by
        // committing itself to the model, and one measured against a topology
        // the ring is about to replace would commit a move of geometry that no
        // longer exists. Discarded rather than refused — a drag is a gesture,
        // not a dialogue, and letting go of the button is not an answer the user
        // owes anyone.
        self.cancel_drag();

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

    /// Refuse, naming the command, if one is mid-flight.
    ///
    /// **Three callers, one rule** (`1.5`, `F2`): undo, redo, and every route
    /// that replaces the whole [`Snapshot`] from outside the command line — a
    /// load, and a new document. A mid-flight tool has been asked questions and
    /// has not yet been handed a
    /// [`Workspace`](crate::command::tools::Workspace), so its own state is not
    /// in the ring and would survive a replacement it knows nothing about; it
    /// would then commit into a [`Topology`](crate::kernel::topo::Topology) that
    /// moved under it, writing an [`Element`](crate::model::Element) whose
    /// [`SolidId`] names geometry from a document that is no longer open.
    ///
    /// Escape is the way out and the message says so, because "finish it" is the
    /// other one and a user halfway through a `Polyline` will want to hear both.
    fn refuse_while_running(&self) -> Result<(), String> {
        match self
            .session
            .active_command()
            .and_then(|id| self.session.registry().get(id))
            .map(|spec| spec.name().to_owned())
        {
            Some(running) => Err(format!(
                "{running} is running; finish it or press Escape first"
            )),
            None => Ok(()),
        }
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
    /// **[`Aurora::clear_objects`] is the one caller left** (`F4c`). The `add_*`
    /// boundary used to be the other and rebased for a real reason — it wrote
    /// solids no `Element` referenced, so the ring's floor predated geometry
    /// [`App::solids`] still held — but it now mints elements and takes a
    /// [`History::push`] like any other completed change, and the reason is
    /// gone with the [`ElementId`]-less entries.
    ///
    /// The clear is different: everything it discards is document-held too now,
    /// so an undo across it *would* genuinely reconstruct the scene — and that
    /// is exactly why the ring is still rebased rather than recorded. Whether
    /// the Clear button becomes an undoable command was `2.5`'s decision to
    /// take, and it took it: Clear **stays non-undoable** — its label promises
    /// a reset, and the undoable removal is the `Delete` command
    /// ([`App::delete_selection`]) — so this rebase is settled behaviour rather
    /// than a placeholder.
    ///
    /// Discarding is what the [`History`] API allows: there is no way to rewrite
    /// the floor of a ring in place. It is logged when something was actually
    /// discarded, because losing an undo stack silently is worse than losing it.
    fn rebase_history(&mut self) {
        if self.history.can_undo() || self.history.can_redo() {
            log::info!(
                "aurora: clearObjects changed the model outside the undo ring; \
                 discarding {} undo(s) and {} redo(s)",
                self.history.undo_depth(),
                self.history.redo_depth()
            );
        }
        self.history = History::new(&self.state);
    }

    // -----------------------------------------------------------------------
    // Save and load (`F2`). See the module header for what is this file's and
    // what is `persist`'s.
    // -----------------------------------------------------------------------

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
    fn save(&mut self, now_ms: f64) -> Result<Vec<u8>, String> {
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
    fn snapshot_bytes(&self, now_ms: f64) -> Result<Vec<u8>, String> {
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
    fn encode_as(&self, head: Head) -> Result<Vec<u8>, String> {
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
    fn adopt_file(&mut self, file: DocumentFile, adopt: Adopt) {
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
    fn reset(&mut self, head: Head) {
        self.head = head;
        self.state = Snapshot::default();
        self.tol = *self.state.document.tolerance();
        self.scene.clear();
        self.solids.clear();
        self.meshes = TessCache::new(RenderOrigin::ZERO);
        self.preview = None;
        self.history = History::new(&self.state);
    }

    /// Run one of `persist`'s writers over what is open (`F4b`, `F5b`).
    ///
    /// **The one place that decides which model an export is of**, and the
    /// reason the four entry points below share it rather than each naming
    /// `self.state`. Export-selected is the extension already on the roadmap
    /// (`2.3` owns selection): it changes *what is gathered*, so it arrives
    /// here as an argument beside `write` and the four exports keep their
    /// signatures. Four copies of `write(&self.state)` would make that a
    /// rewrite of each (**D12**).
    ///
    /// `impl FnOnce` rather than the `fn` pointer this took until `F5b`, which
    /// is what keeps a writer's **options** off this seam: `export_dxf` takes a
    /// [`DxfOptions`](crate::persist::DxfOptions) its caller composed, so the
    /// closure carries them and "which model" stays the only question asked
    /// here. A second options-bearing format therefore adds nothing to this
    /// signature.
    ///
    /// `&self`, and that is load-bearing: an export must not touch the header,
    /// the revision or [`App::saved`]. Compare [`App::save`], which does all
    /// three.
    ///
    /// The refusal is [`ExportError`]'s own text, which names the element that
    /// could not be meshed — see the module header for why it is not a D29
    /// mirror.
    fn export(
        &self,
        write: impl FnOnce(&Snapshot) -> Result<Vec<u8>, ExportError>,
    ) -> Result<Vec<u8>, String> {
        write(&self.state).map_err(|error| error.to_string())
    }

    /// Take the state as it now stands to be the saved one. See [`App::saved`].
    fn mark_saved(&mut self) {
        self.saved = Some(self.state.clone());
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
    fn is_modified(&self) -> bool {
        self.saved.as_ref() != Some(&self.state)
    }

    /// Every object on screen, as the chrome's panel lists them.
    ///
    /// **The document is the source, not the `add_*` return values** — the
    /// defect `3.7` measured and left for this row. The chrome used to append an
    /// entry per `addBox`/`addExtrusion`/`addPrism` call, so a solid that
    /// arrived any other way was invisible to the panel: a `Box` typed into the
    /// command line drew a wall the list did not have, `objectCount()` and the
    /// list disagreed, and the Clear button stayed disabled beside a viewport
    /// with geometry in it. A load would have made a third way in.
    ///
    /// Only entries that have an [`ObjectId`] — an entry between its push and
    /// its first tessellation is not on screen, and listing it would be the same
    /// disagreement in the other direction.
    ///
    /// The label is read from the live [`Element`](crate::model::Element) rather
    /// than from [`DocumentSolid::label`], which retires the last read of that
    /// cache for a document-held solid: `Element::name` is the label's one
    /// source of truth (`F0a`), and its class is what names an unnamed one.
    fn object_summaries(&self) -> Vec<ObjectSummary> {
        self.solids
            .iter()
            .filter_map(|entry| {
                let object = entry.object?;
                let extent = solid_bounds(&self.state.topology, entry.solid)
                    .map_or(DVec3::ZERO, |(min, max)| max - min);
                Some(ObjectSummary::new(object, &self.label_of(entry), extent))
            })
            .collect()
    }

    /// What the document calls one solid: its element's name, or that element's
    /// IFC class when it has none.
    fn label_of(&self, entry: &DocumentSolid) -> String {
        match self.state.document.element(entry.element) {
            Some(element) => element
                .name()
                .unwrap_or_else(|| element.class().ifc_type())
                .to_owned(),
            // The same disagreement `DocumentSolid::display` logs: the adoption
            // scan re-seats this handle, so a dead one is a defect here. The
            // cached label is a true thing to show meanwhile.
            None => entry.label.clone(),
        }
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
        match self.session.mode() {
            session::Mode::AwaitingPoint => {}
            // Nothing is being asked for, so the click is a **selection**
            // (`4.1`): Rhino's rule, and the one the gumball needs, since the
            // widget has to attach to something. A click on nothing clears it.
            session::Mode::Idle => {
                let object = self.object_at(x_px, y_px);
                self.select(object);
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

    /// Carry out a command that has no tool behind it, and end it.
    ///
    /// Dispatch is on the **canonical name**, not on the [`CommandId`]: an id is
    /// opaque and scoped to the registry that issued it, so there is nothing
    /// else to match on until a spec can carry behaviour. The name comes out of
    /// the registry as an owned `String` because performing the command needs
    /// `&mut self` and the borrow of the spec would still be live.
    ///
    /// **The command is finished first, then carried out** (`2.5`). The order
    /// used to be the reverse and nothing cared; `Undo` and `Redo` do. They step
    /// the ring through the same [`App::rewind`] Ctrl+Z takes, and its
    /// running-command refusal must find the session idle: the typed command
    /// *is* the undo, not a mode the undo would be interrupting. Every other arm
    /// is indifferent to the order, and the fallback arm still ends the command,
    /// so an unanswered name cannot leave the user in a mode with no way out but
    /// Escape.
    ///
    /// **`Units` is the one exception, and it runs before the finish** (`1.6`):
    /// it has a question to ask, so finishing first would end the command the
    /// prompt belongs to. It leaves the session running — in
    /// `Mode::AwaitingKeyword`, on the session's own tested machinery — and its
    /// answer comes back through [`App::settle`]'s keyword arm, the way a
    /// tool's answers come back through the runner. Escape meanwhile is the
    /// ordinary [`Session::cancel`], which applies nothing.
    ///
    /// **A model-changing arm takes its own [`History::push`]**, after applying,
    /// which is `F4c`'s pattern at [`Aurora::add_solid`] — this doc used to say
    /// "no undo record, on any path", and that was written when the only arm
    /// moved the camera, before the push-from-the-boundary primitive existed.
    /// `Delete`, `Hide` and `Show` change the [`Snapshot`] and push, so "one
    /// record per completed command" holds for a performed command exactly as it
    /// does for a tool. `ZoomExtents`, `SelAll` and `SelNone` still record
    /// nothing: the camera and the selection are not in a `Snapshot`, and Rhino
    /// does not undo either one.
    ///
    /// **Returns what the user must be told when the command refused** — nothing
    /// selected, nothing to undo — bound for [`PromptState::error`], the channel
    /// a refused input already uses. `None` on success, deliberately, for
    /// [`Aurora::undo`]'s reason: the model visibly changed, and that is the
    /// report.
    fn perform(&mut self, id: CommandId) -> Option<String> {
        let name = self
            .session
            .registry()
            .get(id)
            .map(|spec| spec.name().to_owned());
        if name.as_deref() == Some(UNITS) {
            return self.ask_display_unit();
        }
        self.session.finish();
        match name.as_deref() {
            Some(ZOOM_EXTENTS) => {
                self.zoom_to_fit();
                None
            }
            Some(DELETE) => self.delete_selection(),
            Some(HIDE) => self.hide_selection(),
            Some(SHOW) => self.show_hidden(),
            Some(SEL_ALL) => self.select_all(),
            Some(SEL_NONE) => {
                // Nothing-selected is a legal state to ask for again, so there
                // is no refusal here — and no record: the selection is not in a
                // `Snapshot`.
                self.select(None);
                None
            }
            Some(UNDO) => self.rewind(Rewind::Undo).err(),
            Some(REDO) => self.rewind(Rewind::Redo).err(),
            Some(other) => {
                log::error!("aurora: `{other}` is registered but nothing performs it");
                None
            }
            None => {
                log::error!("aurora: a command started that its own registry cannot name");
                None
            }
        }
    }

    /// `Delete`: remove the selected element, and every solid that removal
    /// orphaned, as one undoable step (`2.5`).
    ///
    /// The element goes through [`Document::remove_element`], which cascades an
    /// opening with its host — so the topology is settled from a **diff** of
    /// the solids the document references, not from the one solid the selected
    /// entry names: whatever the cascade took goes too, and a solid another
    /// element still references (nothing forbids two naming one, and
    /// [`App::adopt_document_solids`] says so) stays. The sweep itself is
    /// `0.4e`'s [`Topology::remove_solid`](crate::kernel::topo::Topology::remove_solid),
    /// whose contract also names the caller's half: nothing there can invalidate
    /// a mesh, so each orphan's entry is dropped from the [`TessCache`] here.
    ///
    /// The push comes after both halves are applied — [`History::push`]'s
    /// contract, the same as `add_solid`'s — so one Ctrl+Z restores the element
    /// *and* its geometry: `command/history.rs` pins that round trip in
    /// `undo_of_a_delete_restores_a_solid_the_element_still_references`.
    ///
    /// **This row also decides the Toolbar's Clear button, and decides to leave
    /// it alone** — the decision `F4c` and `2.3` both deferred to it. Clear
    /// stays a non-undoable reset: its label promises exactly that,
    /// [`App::rebase_history`] keeps the promise, and this command is the
    /// undoable removal. One object per invocation, because the selection holds
    /// one (`4.1`); a set arrives additively (`selectMore`), not as a second
    /// delete path.
    fn delete_selection(&mut self) -> Option<String> {
        let Some(entry) = self.selected_entry() else {
            return Some("nothing is selected: click an object, then Delete".to_owned());
        };
        let element = entry.element;

        // Referenced before, minus referenced after, is what the removal
        // orphaned — including anything the opening cascade took with it.
        let before = referenced_solids(&self.state.document);
        if !self.state.document.remove_element(element) {
            // The adoption scan re-seats every entry's element handle, so a
            // dead one here means that scan and this read disagree — the same
            // defect `DocumentSolid::display` logs, reported the same way.
            log::error!("aurora: the selection names an element the document does not hold");
            return Some("the selected object is not in the document".to_owned());
        }
        let after = referenced_solids(&self.state.document);
        for solid in before.difference(&after) {
            self.state.topology.remove_solid(*solid);
            self.meshes.invalidate(*solid);
        }

        self.history.push(&self.state);
        // The subject is gone. A stale selection would be harmless — the handle
        // is generational — but a live drag would keep measuring against an
        // object the frame no longer draws.
        self.select(None);
        self.adopt_document_solids();
        None
    }

    /// `Hide`: make the selected element invisible, undoably, and drop the
    /// selection that pointed at it (`2.5`).
    ///
    /// The selection goes because everything downstream of it assumes the
    /// object is on screen: the pick cannot reach a hidden object (`2.2`'s walk
    /// is `draw_order`), and the gumball reads [`App::selected_entry`] with no
    /// visibility test — left selected, a hidden object would keep a live
    /// widget floating in empty space, draggable by a user who cannot see what
    /// it moves. Rhino deselects on `Hide` for the same reason.
    ///
    /// The push is gated on [`Element::set_visible`]'s *changed* answer — the
    /// bool `element.rs` documents as existing for exactly this caller, so an
    /// already-hidden element cannot cost a Ctrl+Z that visibly does nothing.
    /// Today the gate cannot fire: the pick cannot select what is not drawn.
    /// Answered rather than asserted, because a future selection route (the
    /// object panel's row click, say) need not share the pick's filter.
    fn hide_selection(&mut self) -> Option<String> {
        let Some(entry) = self.selected_entry() else {
            return Some("nothing is selected: click an object, then Hide".to_owned());
        };
        let element = entry.element;
        let changed = self
            .state
            .document
            .element_mut(element)
            .is_some_and(|element| element.set_visible(false));
        if !changed {
            return Some("the selected object is already hidden".to_owned());
        }
        self.history.push(&self.state);
        self.select(None);
        // The display mirror refresh is `sync_scene`'s second pass, and the
        // adoption runs it — same route as every other document change.
        self.adopt_document_solids();
        None
    }

    /// `Show`: make every hidden element visible again, as one undoable step
    /// (`2.5`).
    ///
    /// All of them, not a selection's worth — and not only because Rhino's
    /// `Show` does: a hidden object is not pickable, so "the hidden elements"
    /// is a set the user has no way left to point at. One command, one record —
    /// eleven elements hidden one by one come back in one `Show`, and one
    /// Ctrl+Z re-hides all eleven.
    fn show_hidden(&mut self) -> Option<String> {
        let hidden: Vec<ElementId> = self
            .state
            .document
            .elements()
            .filter(|(_, element)| !element.visible())
            .map(|(id, _)| id)
            .collect();
        if hidden.is_empty() {
            return Some("nothing is hidden".to_owned());
        }
        for id in hidden {
            if let Some(element) = self.state.document.element_mut(id) {
                element.set_visible(true);
            }
        }
        self.history.push(&self.state);
        self.adopt_document_solids();
        None
    }

    /// `Units`, the question half (`1.6`): ask which unit the document should
    /// present lengths in, without ending the command.
    ///
    /// The keywords are [`Unit::ALL`]'s abbreviations — the same spellings the
    /// parser reads as input suffixes (`3500mm`), so the vocabulary is one
    /// vocabulary. `match_prefix`'s exact-match rule is what makes the short
    /// list unambiguous: `m` is exactly `Metre` even though it prefixes `mm`,
    /// and Enter keeps the current unit, which rides in as the default keyword.
    ///
    /// The machinery is all the session's own — [`Session::ask`],
    /// `Mode::AwaitingKeyword`, keyword resolution, Escape-cancels — so this
    /// function holds a question and no logic, per D40: what can be tested on
    /// the host already is, in `session.rs` and `unit.rs`.
    fn ask_display_unit(&mut self) -> Option<String> {
        let current = self.state.document.display_unit();
        let mut prompt = Prompt::new("Display unit", Expect::Keyword);
        for unit in Unit::ALL {
            prompt = prompt.keyword(unit.abbreviation());
        }
        if !self.session.ask(prompt.default_to(current.abbreviation())) {
            // Unreachable: `perform` runs on `Started`, so the command is
            // active. Finishing beats leaving a mode with no question in it.
            log::error!("aurora: the Units prompt could not be asked");
            self.session.finish();
        }
        None
    }

    /// `Units`, the answer half (`1.6`): the keyword arrived, so set the
    /// document's display unit, end the command, and record.
    ///
    /// Apply, then finish, then push — the runner's own order (`1.2`), with
    /// [`History::push`] as the primitive because this change never goes
    /// through a tool (`F4c`'s pattern, `Delete`'s precedent). The push is
    /// gated on *changed*, like `Hide`'s: re-affirming the current unit (Enter
    /// at the default) must not cost a Ctrl+Z that visibly does nothing. The
    /// unit lives in the [`Document`], so the snapshot carries it, undo
    /// restores it, a save round-trips it (`persist/doc.rs` encodes it), and
    /// [`App::is_modified`] counts it — all by construction.
    ///
    /// A successful change says nothing, for [`Aurora::undo`]'s reason: the
    /// panel visibly re-reads, and `message` would overwrite the prompt label.
    ///
    /// **Typed input follows the new unit from the next keystroke on** (`1.7`)
    /// with nothing to do here: [`App::dispatch`] hands the session the
    /// document's unit on every event, so this arm changes the document and the
    /// input layer follows, exactly as it does after an undo or a load.
    fn apply_display_unit(&mut self, keyword: &str) -> Option<String> {
        let Some(unit) = Unit::parse(keyword) else {
            // The session resolved the keyword against the prompt's own list,
            // so this is a programming error in the list, not user input.
            log::error!("aurora: the Units prompt answered `{keyword}`, which names no unit");
            self.session.finish();
            return None;
        };
        let changed = self.state.document.display_unit() != unit;
        if changed {
            self.state.document.set_display_unit(unit);
        }
        self.session.finish();
        if changed {
            self.history.push(&self.state);
        }
        None
    }

    /// `SelAll`: select the one drawn object, when there is exactly one (`2.5`).
    ///
    /// The selection holds a single object — `4.1` shaped the boundary so a
    /// *set* arrives additively, as `selectMore` — so this command does what the
    /// slot allows: with one object drawn it selects it (draw a box, type
    /// `SelAll`, `Delete`, and nothing had to be aimed at), and with several it
    /// refuses, naming the count. Refusing over picking one arbitrarily is the
    /// safety choice: a user who typed `SelAll` believes *everything* is
    /// selected, and the `Delete` that follows would act on an object they did
    /// not choose. Turning that refusal into a selection when the set lands is
    /// additive (`D12`); `SelAll` over a class or a level arrives as arguments
    /// to this command, not as new commands — the brief's one reservation.
    ///
    /// What is selectable is what is drawn — the pick's own rule (`2.2`): a
    /// hidden element is not a candidate, so `SelAll` right after a `Hide`
    /// finds the survivor rather than re-finding what was just hidden.
    fn select_all(&mut self) -> Option<String> {
        let drawn: Vec<ObjectId> = self
            .solids
            .iter()
            .filter_map(|entry| entry.object)
            .filter(|&object| self.scene.object_is_drawn(object))
            .collect();
        match drawn[..] {
            [] => Some("nothing to select".to_owned()),
            [only] => {
                self.select(Some(only));
                None
            }
            _ => {
                let count = drawn.len();
                Some(format!(
                    "{count} objects are drawn and the selection holds one; \
                     click the object to select it"
                ))
            }
        }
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
        // Screen px -> device px (the overlay's unit) -> metres at the point.
        let half_device_px = SNAP_MARKER_HALF_PX * self.acquire.device_pixel_ratio();
        let ring = marker_ring(live, half_device_px / per_metre, right, up);
        self.renderer
            .overlay
            .polyline(&ring, SNAP_MARKER_COLOR, OverlayDepth::OnTop);
    }

    // --- the gumball (`4.1`) ------------------------------------------------
    //
    // Everything geometric below is `4.0`'s and is called, not restated: the
    // widget's handles, its hit test and its drag math all live in
    // `crate::gumball`, where they are host-tested. What is this file's is the
    // plumbing `4.0` could not have — a selection to attach the widget to, the
    // camera and viewport to scale it by, the overlay to draw it into, and the
    // pointer events to feed it (invariant 6, D1).

    /// The entry for the selected object, if the selection still names one.
    ///
    /// **Every gumball read goes through this, which is what makes a stale
    /// selection harmless.** An [`ObjectId`] is generational, so a selection
    /// held across a `clearObjects`, an undo or a load resolves to nothing
    /// rather than to whatever took its slot (invariant 7) — and the widget then
    /// simply is not drawn, instead of appearing on an unrelated object.
    fn selected_entry(&self) -> Option<&DocumentSolid> {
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
    fn selection_bounds(&self) -> Option<Aabb> {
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

    /// The widget for the current selection, or `None` when nothing is selected.
    ///
    /// **Derived every time it is needed rather than stored**, for the reason
    /// `4.0` gives for a `Gumball` being stateless with respect to dragging: the
    /// widget is a function of the selection's bounds and the active CPlane, and
    /// a stored copy would be a second record of both, to be invalidated by
    /// every undo, load, hide and drag. A live [`HandleDrag`] carries the frame
    /// it started from, so re-deriving mid-drag cannot make the anchor chase the
    /// object it is measuring.
    ///
    /// Oriented to the session's construction plane, which is the Phase 4
    /// placement rule; "align to Object / World" is
    /// [`Gumball::align_to`] with a different [`CPlane`](crate::cplane::CPlane)
    /// and is the checklist item after this row.
    fn gumball(&self) -> Option<Gumball> {
        let bounds = self.selection_bounds()?;
        Gumball::at_bounds_centre(&bounds, self.session.cplane(), &self.tol)
    }

    /// The pointer as a ray in **model** space, from device pixels.
    ///
    /// The camera is model-space — `renderer.rs` folds the render origin into
    /// the view-projection, and `zoom_to_fit` widens `Scene::bounds` back
    /// through the origin before handing it over — so this is what
    /// [`OrbitCamera::ray_from_ndc`] produces, and it is the space the gumball
    /// and the snapper both want. [`App::object_at`] is the one caller that
    /// needs the other space and converts there.
    fn pointer_ray(&self, x_px: f64, y_px: f64) -> Option<Ray> {
        let (width_px, height_px) = self.viewport_px;
        let ndc = ndc_from_pixels(x_px, y_px, width_px, height_px)?;
        self.camera.ray_from_ndc(ndc, self.renderer.aspect())
    }

    /// The widget, the pointer ray and the handle under it — everything a hit
    /// test or a drag start needs, resolved once.
    ///
    /// `None` when nothing is selected, when the widget has no screen scale (its
    /// origin is at or behind the eye), or when the pointer is further than
    /// [`gumball::DEFAULT_PICK_RADIUS_PX`] from every handle. The radius is
    /// converted from pixels by `hit_test` itself, which is why it is an
    /// argument there and not a widget dimension.
    ///
    /// **Screen px -> device px before it is passed** (`4.4`): the constant is
    /// screen (CSS) pixels, while `world_per_pixel` — and therefore every
    /// distance `hit_test` compares it against — is metres per *device* pixel,
    /// so on a 2x display the unscaled constant grabbed at 5 screen px. The
    /// ratio is `3.9`'s stored, validated one, read from [`Acquire`] rather than
    /// kept a second time here, so it is already refreshed at construction and
    /// on every resize.
    fn gumball_pick(&self, x_px: f64, y_px: f64) -> Option<(Gumball, Ray, HandleHit)> {
        let gumball = self.gumball()?;
        let (_, height_px) = self.viewport_px;
        let world_per_pixel = gumball.world_per_pixel(&self.camera, height_px)?;
        let ray = self.pointer_ray(x_px, y_px)?;
        let radius_device_px = gumball::DEFAULT_PICK_RADIUS_PX * self.acquire.device_pixel_ratio();
        let hit = gumball.hit_test(&ray, world_per_pixel, radius_device_px, &self.tol)?;
        Some((gumball, ray, hit))
    }

    /// The handle drawn highlighted: the one being dragged, else the one under
    /// the pointer.
    ///
    /// The drag wins, and it matters at exactly the moment it is easiest to get
    /// wrong — a fast drag leaves the pointer off the handle it grabbed, and a
    /// highlight that followed the *pointer* would go out while the user was
    /// still dragging.
    fn active_handle(&self) -> Option<Handle> {
        self.drag
            .as_ref()
            .map(|state| state.drag.handle())
            .or(self.hover)
    }

    /// Draw the gumball for the current selection. Does not clear: see
    /// [`App::rebuild_overlay`].
    ///
    /// **One screen scale for the whole widget** (`4.0`'s rule, and the detail
    /// it says most implementations get wrong): `world_per_pixel` is taken once,
    /// at the widget's origin, and passed whole to `shapes` — which is what
    /// makes the widget's image identical at every camera distance rather than
    /// merely similar. A per-point scale would shear it as it turned toward the
    /// viewer. The same number sizes the scale-handle marker below.
    ///
    /// **`None` from `world_per_pixel` draws nothing**, rather than falling back
    /// to some size: the origin is at or behind the eye, where every alternative
    /// is a widget drawn inside out.
    ///
    /// **`OnTop`**, unlike the wireframe: this is UI, and a handle you cannot
    /// see is a handle you cannot grab — the case `OverlayDepth::OnTop`
    /// documents itself with.
    ///
    /// **[`HandleShape::region`](crate::gumball::HandleShape::region) is not
    /// drawn as a fill, and nothing is missing.** The overlay is a `LineList`
    /// pipeline (`0.8`), so there is no filled primitive to draw it with — and
    /// the region's outline is already in
    /// [`strokes`](crate::gumball::HandleShape::strokes) precisely so a
    /// line-only consumer still draws the handle. The region is what the *hit
    /// test* uses, so a planar handle is grabbable anywhere inside the square it
    /// outlines, which is more forgiving than it looks rather than less.
    fn draw_gumball(&mut self) {
        let Some(gumball) = self.gumball() else {
            return;
        };
        let (_, height_px) = self.viewport_px;
        let Some(world_per_pixel) = gumball.world_per_pixel(&self.camera, height_px) else {
            return;
        };
        let Some(shapes) = gumball.shapes(world_per_pixel) else {
            return;
        };
        // Model space to render space, subtracted exactly once and by the
        // caller — `OverlayLines` never offsets what it is given (invariant 3).
        let origin = self.meshes.origin();
        let active = self.active_handle();
        let screen = screen_axes(&self.camera);

        for shape in &shapes {
            let color = if Some(shape.handle()) == active {
                GUMBALL_ACTIVE_COLOR
            } else {
                axis_color(shape.handle().axis())
            };
            for stroke in shape.strokes() {
                let points: Vec<DVec3> = stroke.iter().map(|p| origin.to_render(*p)).collect();
                self.renderer
                    .overlay
                    .polyline(&points, color, OverlayDepth::OnTop);
            }
            // A scale handle is a point, and a point is not a line: it is drawn
            // as a small screen-facing square, the same glyph the snap marker
            // uses. Sized by the widget's own scale, not by the depth of the
            // marker — see `GUMBALL_MARKER_HALF_PX`. Screen px -> device px (the
            // unit `world_per_pixel` converts) -> metres, as `draw_preview`
            // does for the snap marker (`4.4`).
            if let (Some(marker), Some((right, up))) = (shape.marker(), screen) {
                let half_device_px = GUMBALL_MARKER_HALF_PX * self.acquire.device_pixel_ratio();
                let ring = marker_ring(
                    origin.to_render(marker),
                    world_per_pixel * half_device_px,
                    right,
                    up,
                );
                self.renderer
                    .overlay
                    .polyline(&ring, color, OverlayDepth::OnTop);
            }
        }
    }

    /// The object under the pointer, or `None` for a click on nothing.
    ///
    /// **The one place the pointer ray crosses into render space**, and the
    /// conversion is the whole of the care needed: `Scene::raycast` intersects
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
    fn object_at(&self, x_px: f64, y_px: f64) -> Option<ObjectId> {
        let ray = self.pointer_ray(x_px, y_px)?;
        let origin = self.meshes.origin();
        let ray = Ray::new(origin.to_render(ray.origin()), ray.direction())?;
        self.scene.raycast(&ray, &self.tol).map(|hit| hit.object())
    }

    /// Select whatever is under the pointer, or clear the selection when the
    /// click lands on nothing.
    ///
    /// Clearing on a miss is Rhino's rule and the one users rely on to *stop*
    /// operating on something; a click that only ever adds leaves the widget on
    /// screen with no way to dismiss it but a command.
    fn select(&mut self, object: Option<ObjectId>) {
        self.selection = object;
        // Both are about the *old* selection: a highlight for a widget that no
        // longer exists, and a drag on an object that is no longer the subject.
        self.hover = None;
        // Discarded, not committed: the subject changed under the gesture, so
        // the gesture's own answer is no longer about the object the user is
        // holding. See [`App::cancel_drag`].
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
    fn select_by_handle(&mut self, index: u32, generation: u32) {
        let target = self
            .solids
            .iter()
            .filter_map(|entry| entry.object)
            .find(|object| object.index() == index && object.generation() == generation)
            .filter(|&object| self.scene.object_is_drawn(object));
        self.select(target);
    }

    /// Abandon a live drag, putting the object back where the model has it.
    ///
    /// **The one way a drag ends without becoming an edit**, and the reason
    /// there is one: since `4.3` the drag transform is a preview
    /// ([`DocumentSolid::transform`]), so dropping the drag and leaving the
    /// preview behind would strand the object at a position the topology, a
    /// save, a snap and undo all disagree with — visible, unselectable-back and
    /// impossible to explain.
    ///
    /// A no-op when nothing is being dragged, so every caller can call it
    /// unconditionally.
    fn cancel_drag(&mut self) {
        if let Some(drag) = self.drag.take() {
            self.move_object(drag.object, drag.start);
        }
    }

    /// Start a drag on the handle under the pointer. `false` if there is no
    /// handle there, or the grab is degenerate.
    ///
    /// The refusals are `4.0`'s and are refusals rather than substitutions: a
    /// ray down the axis it is dragging, or one grabbing the frame origin where
    /// a scale has no length to measure against, has no well-defined anchor, and
    /// every substitute for one moves geometry in a direction the user did not
    /// point at.
    fn begin_gumball_drag(&mut self, x_px: f64, y_px: f64) -> bool {
        let Some((gumball, ray, hit)) = self.gumball_pick(x_px, y_px) else {
            return false;
        };
        let (Some(object), Some(entry)) = (self.selection, self.selected_entry()) else {
            return false;
        };
        let start = entry.transform;
        let Some(drag) = gumball.begin_drag(hit.handle(), &ray, &self.tol) else {
            return false;
        };
        self.hover = Some(hit.handle());
        self.drag = Some(HandleDrag {
            drag,
            object,
            start,
        });
        true
    }

    /// Measure the live drag at a new pointer position and move the object to
    /// match. `false` when nothing is being dragged, or the pointer is somewhere
    /// the drag cannot be measured from.
    ///
    /// **A refusal holds the last good position rather than snapping back**,
    /// which is `4.0`'s instruction to its callers: `None` from
    /// `delta_from_ray` means the ray is momentarily parallel to the axis or
    /// lying in the rotation plane, and treating that as a zero delta would jump
    /// the object back to where the drag started.
    fn drag_gumball_to(&mut self, x_px: f64, y_px: f64) -> bool {
        let Some(ray) = self.pointer_ray(x_px, y_px) else {
            return false;
        };
        // Destructured so the drag can be measured (`&mut`) while the tolerance
        // is read, then dropped before the object is moved.
        let (object, moved) = {
            let App { drag, tol, .. } = self;
            let Some(state) = drag.as_mut() else {
                return false;
            };
            let Some(delta) = state.drag.delta_from_ray(&ray, tol) else {
                return false;
            };
            let Some(transform) = state.drag.transform(delta) else {
                return false;
            };
            // Composed with where the object stood when the drag *began*: a
            // delta is measured from the anchor, so composing with the current
            // transform would re-apply every step and send the object off at a
            // multiple of the pointer's speed.
            (state.object, transform * state.start)
        };
        self.move_object(object, moved)
    }

    /// End the live drag, committing the whole gesture to the model as one
    /// undoable edit. `true` when a record was taken.
    ///
    /// **This is where a drag stops being a view and becomes an edit** (`4.3`).
    /// The preview [`DocumentSolid::transform`] the gesture accumulated is
    /// applied to the solid's own coordinates by
    /// [`transform_solid`](crate::kernel::ops::transform::transform_solid), the
    /// element is re-pointed at the image, and the preview goes back to the
    /// identity — so afterwards a save carries the move, an object snap snaps
    /// where the object now is, and one Ctrl+Z puts it back.
    ///
    /// # The order, and why each step is where it is
    ///
    /// 1. **The preview is reset first, whatever happens after.** Either the
    ///    model ends up holding the move or the gesture is discarded; in both
    ///    cases the object must not be drawn through a placement as well.
    /// 2. **A gesture that measured nothing costs nothing.** Compared by exact
    ///    equality against the value the drag began with, which is untouched
    ///    bit for bit unless [`App::drag_gumball_to`] actually moved something —
    ///    the same "no change, no record" gate [`App::hide_selection`] applies.
    /// 3. **A rollback snapshot, then the two halves of the edit.** The kernel
    ///    op removes the source solid, so a failure *between* it and
    ///    [`Element::set_solid`](crate::model::Element::set_solid) would leave an
    ///    element pointing at a dead handle — geometry that silently vanishes,
    ///    the worst failure this file has. Restoring the [`Snapshot`] closes
    ///    that window outright, and costs the clone [`History::push`] was about
    ///    to make on the same path anyway.
    /// 4. **The record, then the adoption.** [`History::push`]'s contract is the
    ///    state *after* the change, and the adoption is the one route from "the
    ///    document changed" to "the GPU knows" — the same order `add_solid` and
    ///    `delete_selection` use.
    /// 5. **The selection is re-seated by `SolidId`.** The image is a new solid,
    ///    so the adoption drops the old entry with its [`ObjectId`] and pushes a
    ///    new one; left alone, every drag would deselect the thing just dragged
    ///    and take the gumball off screen with it.
    fn end_gumball_drag(&mut self) -> bool {
        let Some(drag) = self.drag.take() else {
            return false;
        };
        let Some(entry) = self
            .solids
            .iter()
            .find(|entry| entry.object == Some(drag.object))
        else {
            return false;
        };
        let (solid, element, moved) = (entry.solid, entry.element, entry.transform);

        self.move_object(drag.object, drag.start);
        if moved == drag.start {
            return false;
        }

        let rollback = self.state.clone();
        let image = match self.apply_move(solid, element, moved) {
            Ok(image) => image,
            Err(reason) => {
                self.state = rollback;
                log::warn!("aurora: refusing to move the object: {reason}");
                return false;
            }
        };

        // The source handle is dead now, and a cache entry cannot observe that
        // — `Topology::remove_solid` says so in its own contract, and
        // `delete_selection` pays the same debt.
        self.meshes.invalidate(solid);
        self.history.push(&self.state);
        self.adopt_document_solids();
        self.selection = self
            .solids
            .iter()
            .find(|entry| entry.solid == image)
            .and_then(|entry| entry.object);
        true
    }

    /// Move `solid` to its image under `transform` and re-point `element` at it,
    /// or say why not.
    ///
    /// Split from [`App::end_gumball_drag`] so that **every** failure between
    /// the two halves is one `?` away from the caller's rollback: a partial
    /// application here is an element referencing a solid that no longer exists,
    /// and there is no repairing that afterwards.
    fn apply_move(
        &mut self,
        solid: SolidId,
        element: ElementId,
        transform: DAffine3,
    ) -> Result<SolidId, String> {
        let image = transform_solid(&mut self.state.topology, solid, transform, &self.tol)
            .map_err(|err| err.to_string())?;
        let Some(element) = self.state.document.element_mut(element) else {
            return Err("the object is not in the document".to_owned());
        };
        // Refused for a `Provenance::Derived` element, whose geometry is
        // regeneration's to write and not a drag's (**D25**). Reported rather
        // than worked around: `Element::explode` is the documented way to take
        // ownership, and it is a command, not a side effect of a gesture.
        //
        // The sentence is written here because `GeometryError` implements
        // `Debug` and not `Display`, and `{err:?}` is not something to show a
        // user. It has one variant, so restating it cannot drift silently — the
        // day a second arrives this stops compiling as an irrefutable pattern.
        element
            .set_solid(Some(image))
            .map_err(|GeometryError::Derived| {
                "a derived object cannot be dragged; explode it first".to_owned()
            })?;
        Ok(image)
    }

    /// Put one object at a model-space transform, and place the drawn object to
    /// match. `false` if the object is no longer in the document.
    ///
    /// The one writer of [`DocumentSolid::transform`], so the app's record and
    /// the GPU's placement are written in the same statement rather than by two
    /// callers that have to agree.
    fn move_object(&mut self, object: ObjectId, transform: DAffine3) -> bool {
        let origin = self.meshes.origin();
        let Some(entry) = self
            .solids
            .iter_mut()
            .find(|entry| entry.object == Some(object))
        else {
            return false;
        };
        entry.transform = transform;
        self.scene
            .set_object_placement(object, solid_placement(origin, transform))
    }
}

/// The colour of one gumball axis. See [`GUMBALL_AXIS_COLORS`].
///
/// A match rather than an index, because [`Axis`] is deliberately not a number
/// (`4.0`, invariant 7's reasoning applied to the frame) and turning it into one
/// here would be the same mistake one level down.
fn axis_color(axis: Axis) -> [f32; 4] {
    match axis {
        Axis::X => GUMBALL_AXIS_COLORS[0],
        Axis::Y => GUMBALL_AXIS_COLORS[1],
        Axis::Z => GUMBALL_AXIS_COLORS[2],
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

/// The TypeScript the chrome sees for [`ObjectSummary`].
///
/// Written out for [`OBJECT_HANDLE_TS`]'s reason, and pinned the same way: every
/// field named here must be one this file actually writes, which
/// `crate/tests/purity.rs` checks in both directions — a hand-written interface
/// and a hand-written builder are two copies of one shape, and a typo in either
/// reaches the chrome as `undefined`.
#[wasm_bindgen(typescript_custom_section)]
const OBJECT_SUMMARY_TS: &str = r#"
/**
 * One object on screen, as the object panel lists it: a plain value, with no
 * `free()` and nothing to keep alive.
 *
 * **The document is what produces this**, not the calls that created the
 * objects — a solid drawn by a typed command, one added through `addBox`, and
 * one that arrived in a loaded file are all here on the same terms.
 */
export interface ObjectSummary {
    /** Which object this is. Opaque — see `ObjectHandle`. */
    readonly id: ObjectHandle;
    /**
     * What the model calls it: an element's name, that element's IFC class, or
     * the label a primitive was created with. Presentation is the chrome's, but
     * the words are the model's.
     */
    readonly label: string;
    /**
     * The model-space bounding box's size in metres, `[x, y, z]`, or all zeros
     * for a solid with no finite bounds.
     *
     * Numbers rather than a formatted string: how many decimals to show, and in
     * what unit, is the chrome's business and changes with the document's
     * display unit.
     */
    readonly extent: Float64Array;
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

    /// One row of the object panel: `{id, label, extent}`.
    ///
    /// A plain object for [`ObjectHandle`]'s reason — the chrome parks these in
    /// a reactive list, and a class would owe a `free()` per row per refresh.
    #[wasm_bindgen(typescript_type = "ObjectSummary")]
    pub type ObjectSummary;
}

impl From<ObjectId> for ObjectHandle {
    fn from(id: ObjectId) -> Self {
        let object = js_sys::Object::new();
        set_u32(&object, "index", id.index());
        set_u32(&object, "generation", id.generation());
        object.unchecked_into()
    }
}

impl ObjectSummary {
    /// Build one row. Not a `From`, because it composes three values that have
    /// no reason to be a tuple anywhere else in the crate.
    fn new(object: ObjectId, label: &str, extent: DVec3) -> Self {
        let summary = js_sys::Object::new();
        set_value(&summary, "id", &ObjectHandle::from(object));
        set_value(&summary, "label", &JsValue::from_str(label));
        set_value(
            &summary,
            "extent",
            &js_sys::Float64Array::from(&extent.to_array()[..]),
        );
        summary.unchecked_into()
    }
}

/// Write one `u32` field onto a plain object under construction.
///
/// `f64::from` is exact and always will be: a `u32` is 32 bits and a JavaScript
/// `number` carries 53 of them. That headroom is the whole reason two fields
/// cross where one 64-bit number could not.
fn set_u32(object: &js_sys::Object, key: &str, value: u32) {
    set_value(object, key, &JsValue::from_f64(f64::from(value)));
}

/// Read one `u32` field back off a plain object, refusing anything that is not
/// exactly a `u32`: missing, non-numeric, `NaN`, negative, fractional, or out
/// of range.
///
/// The reading mirror of [`set_u32`], for the *argument* direction of
/// [`ObjectHandle`]. Refusal is `None` rather than a clamp because a mangled
/// handle must resolve to nothing, never to whatever object a rounded or
/// wrapped index happens to name.
fn get_u32(object: &JsValue, key: &str) -> Option<u32> {
    let value = js_sys::Reflect::get(object, &JsValue::from_str(key)).ok()?;
    let number = value.as_f64()?;
    let exact = number.trunc() == number && (0.0..=f64::from(u32::MAX)).contains(&number);
    exact.then_some(number as u32)
}

/// The two fields of an [`ObjectHandle`], or `None` if either is malformed.
///
/// Malformed includes a handle-shaped object from the wrong place: this is the
/// one spot the chrome's `{index, generation}` values re-enter Rust, so the
/// checks live here and every consumer downstream sees only a real pair.
fn handle_parts(handle: &ObjectHandle) -> Option<(u32, u32)> {
    let handle: &JsValue = handle.as_ref();
    Some((get_u32(handle, "index")?, get_u32(handle, "generation")?))
}

/// Write one field of any type onto a plain object under construction.
fn set_value(object: &js_sys::Object, key: &str, value: &impl AsRef<JsValue>) {
    let set = js_sys::Reflect::set(object.as_ref(), &JsValue::from_str(key), value.as_ref());
    // Infallible on an extensible plain object the caller just created;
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
            hover: None,
            drag: None,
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
    ///
    /// **The device pixel ratio is re-read here, from the DOM, not taken as an
    /// argument** (`3.9`). The chrome resizes the canvas on every dpr change —
    /// a window dragged to another display changes the device-px size it
    /// computes — so this is the moment the ratio can go stale, and reading
    /// `window.devicePixelRatio` at the one file allowed to name the DOM keeps
    /// the crossing to a single site. The alternatives both fail ownership: a
    /// third `resize` argument breaks the existing two-argument JS wrapper
    /// (`undefined` crosses as NaN, which the setter refuses, pinning 1.0
    /// forever), and a sibling export would ship with no caller in `src/`,
    /// which is exactly what `TOOL-53`'s dark-export test exists to refuse.
    pub fn resize(&self, width: u32, height: u32) {
        let mut app = self.inner.borrow_mut();
        app.renderer.resize(width, height);
        app.viewport_px = (f64::from(width), f64::from(height));
        if let Some(window) = web_sys::window() {
            app.acquire
                .set_device_pixel_ratio(window.device_pixel_ratio());
        }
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

    /// Which projection the camera is using.
    ///
    /// A getter for [`Aurora::is_wireframe`]'s reason, and `F2` is what made it
    /// necessary rather than tidy: opening a document restores the camera the
    /// file was saved with, projection included, so a chrome holding its own
    /// copy of the toggle would show `Persp` over an orthographic viewport until
    /// something else changed it.
    #[wasm_bindgen(js_name = projection)]
    pub fn projection(&self) -> Projection {
        self.inner.borrow().camera.projection.into()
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

    /// Frame the whole document — meshes and drawn curves — or fall back to a
    /// sensible default when it is empty.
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
    ///
    /// A *performed* command's refusal — `Delete` with nothing selected, `Undo`
    /// with nothing to undo — comes back in [`PromptState::error`], written the
    /// way [`Aurora::undo`] writes its own refusals and for the same reason:
    /// the field a refused input already uses is the one channel the widget
    /// renders, and a command that silently does nothing is indistinguishable
    /// from a broken one.
    #[wasm_bindgen(js_name = commandInput)]
    pub fn command_input(&self, text: &str) -> PromptState {
        let mut app = self.inner.borrow_mut();
        let refusal = app.dispatch(CommandEvent::Input(text.to_owned()));
        let mut prompt: PromptState = app.session.prompt_state().into();
        // Only on refusal, for `rewind`'s reason: on any other path the
        // session's own error stands, and a performed command must not dismiss
        // a message it had nothing to do with.
        if refusal.is_some() {
            prompt.error = refusal;
        }
        prompt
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
        // The return is a performed command's refusal, and Escape cannot start
        // a command — `dispatch` answers `None` here by construction.
        let _ = app.dispatch(CommandEvent::Key(key.into()));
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
    ///
    /// Since `2.5`, `Undo` is also a registered command name: the typed word
    /// takes the same [`App::rewind`] this export takes, refusals included, so
    /// the chord and the word cannot come to mean different things.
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
        // The gumball highlight tracks the pointer whatever the session is
        // doing, and before the early return below: the widget is on screen
        // while a command runs, and a handle that does not light up under the
        // cursor reads as one that cannot be grabbed. Costs a hit test against
        // twelve handles, and only while something is selected.
        let hover = app.gumball_pick(x_px, y_px).map(|(_, _, hit)| hit.handle());
        app.hover = hover;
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

    /// Which gumball handle is under the pointer, in **device pixels** — the
    /// units every pointer export here takes (`4.1`).
    ///
    /// `undefined` when nothing is selected, when the widget has no screen scale
    /// (its origin is at or behind the eye, where `4.0` says to draw nothing),
    /// or when the pointer is more than the pick radius from every handle.
    ///
    /// **A read, and the drag does not depend on it.** The chrome does not have
    /// to hit test before pressing: [`Aurora::gumball_drag_begin`] answers the
    /// same question and starts the drag in one call, which is what a
    /// `pointerdown` handler wants — asking twice would let the pointer move
    /// between the two. This exists for what happens *without* a press: the
    /// cursor shape, and a status readout naming the handle.
    ///
    /// The highlight is not the caller's job either: the widget draws the handle
    /// under the pointer in [`GUMBALL_ACTIVE_COLOR`] from
    /// [`Aurora::pointer_move`], on the Rust side, where the geometry already is
    /// (invariant 6).
    #[wasm_bindgen(js_name = gumballHitTest)]
    pub fn gumball_hit_test(&self, x_px: f64, y_px: f64) -> Option<GumballHandle> {
        self.inner
            .borrow()
            .gumball_pick(x_px, y_px)
            .map(|(_, _, hit)| GumballHandle::from(hit.handle()))
    }

    /// Grab the gumball handle under the pointer and start dragging it, in
    /// **device pixels**. `false` if there is no handle there.
    ///
    /// **This is the call a `pointerdown` makes before deciding to orbit**, and
    /// the `false` is what makes the two gestures share one button: the viewport
    /// starts a camera drag only when the gumball did not take the press. That
    /// ordering is the whole protocol, and it is the caller's because only the
    /// caller knows which button was pressed and whether the modifier keys say
    /// pan (D52 settles the click slop the same handler already applies).
    ///
    /// Refuses a degenerate grab rather than substituting one: a ray straight
    /// down the axis it would drag, or one grabbing the frame origin where a
    /// scale has no length to measure against, has no anchor, and `4.0` refuses
    /// those precisely so a caller cannot move geometry in a direction the user
    /// did not point at.
    #[wasm_bindgen(js_name = gumballDragBegin)]
    pub fn gumball_drag_begin(&self, x_px: f64, y_px: f64) -> bool {
        self.inner.borrow_mut().begin_gumball_drag(x_px, y_px)
    }

    /// Continue the live drag at a new pointer position, in **device pixels**,
    /// moving the object with it. `false` when nothing is being dragged, or the
    /// pointer is momentarily somewhere the drag cannot be measured from.
    ///
    /// **A `false` mid-drag is not an error and needs no handling**: the object
    /// keeps the last position the drag could measure, which is `4.0`'s
    /// instruction — treating an unmeasurable pointer as a zero delta would snap
    /// the object back to where the drag started.
    ///
    /// # What a drag moves, and when (`4.3`)
    ///
    /// **Mid-gesture it moves what is drawn, picked and framed, and nothing
    /// else** — the object is previewed through its
    /// [`RenderPlacement`], the way [`App::preview`] shows a half-drawn shape.
    /// The document is unchanged until the pointer is released:
    /// [`Aurora::gumball_drag_end`] applies the *whole* gesture to the solid's
    /// own coordinates and takes one undo record for it.
    ///
    /// So a save taken mid-drag, or a snap taken mid-drag, still reads the
    /// authored coordinates — and there is no way for a user to take either
    /// without letting go of the button first. Stated on the boundary because
    /// the chrome decides when to re-read the document, and the answer is "on
    /// drag *end*", not on every step.
    #[wasm_bindgen(js_name = gumballDragTo)]
    pub fn gumball_drag_to(&self, x_px: f64, y_px: f64) -> bool {
        self.inner.borrow_mut().drag_gumball_to(x_px, y_px)
    }

    /// End the live drag, committing it to the document. `true` when that took
    /// an undo record.
    ///
    /// **The chrome should re-read the document when this answers `true`**
    /// (`4.3`): the drag is a model edit now, so the object list's extents and
    /// the dirty flag both change here. A `false` means nothing changed — the
    /// pointer never moved, nothing was being dragged, or the move was refused
    /// and logged — and needs no handling.
    ///
    /// Idempotent, and safe to call for a `pointercancel` as well as a
    /// `pointerup`: a drag that is not running ends as a no-op. `pointercancel`
    /// commits rather than reverting, which is deliberate and unchanged from
    /// `4.1` — there is still no "cancel and put it back" here, because Ctrl+Z
    /// is now exactly that, which is what this row bought.
    #[wasm_bindgen(js_name = gumballDragEnd)]
    pub fn gumball_drag_end(&self) -> bool {
        self.inner.borrow_mut().end_gumball_drag()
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
        self.add_solid("box", &ring, height, &ElementOptions::default())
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

        self.add_solid("extrusion", &ring, height, &ElementOptions::default())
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

        self.add_solid("prism", &ring, height, &ElementOptions::default())
    }

    /// Build the starter scene, so the viewport is not empty on first load.
    ///
    /// The shapes are [`crate::geometry::seed`]'s, in that module's order, built
    /// through the same three methods above that user input drives. Returns the
    /// new objects' ids, which is all that crosses.
    ///
    /// Since `F4c` each shape lands as a typed document **element**, so the
    /// scene a new document opens with exports, saves and reloads like drawn
    /// geometry — a fresh tab that exported an 84-byte STL while its panel
    /// listed three objects was the measured defect that retired.
    ///
    /// **The normal route in is [`Aurora::new_document`]**, which calls this:
    /// the starter scene is what a *new document* holds, not what every boot
    /// shows (`F2`). It stays exported because the scene is a boundary
    /// operation of its own and withdrawing an accepted call is the breaking
    /// direction (`D12`) — a caller that wants the shapes without minting a
    /// document identity can still ask for them.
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
    /// either — and that is now a decision, not a pending one.** `1.2` takes a
    /// record per completed *command*, and this is not one. Since `F4c`
    /// everything a clear discards is document-held, so an undo across it
    /// *would* genuinely reconstruct the scene — and `2.5`, the row the
    /// decision was deferred to, chose to keep the ring rebased
    /// ([`App::rebase_history`]) anyway: the button's label promises a reset,
    /// and the undoable removal is the `Delete` command it registered
    /// ([`App::delete_selection`]). Nothing before a clear is reachable, which
    /// is what "not undoable" was always meant to say.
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
        // Nothing is left to be selected. A stale selection is already harmless
        // — a generational handle resolves to nothing after its object is gone —
        // but a live *drag* would keep measuring against a widget the frame no
        // longer draws, so both go here rather than being left to expire.
        app.select(None);
        // Last, so the floor of the ring is the state this call leaves, not the
        // one it found.
        app.rebase_history();
    }

    #[wasm_bindgen(js_name = objectCount)]
    pub fn object_count(&self) -> usize {
        self.inner.borrow().scene.object_count()
    }

    /// Every object on screen, in creation order.
    ///
    /// **What the object panel is built from** (`F2`, closing the seam `3.7`
    /// measured). The list is derived from the document each time it is asked
    /// for, so it covers every way a solid can arrive — the `add_*` boundary, a
    /// typed or clicked drawing command, an undo that brought one back, and a
    /// loaded file — rather than only the three calls that return a handle.
    ///
    /// A pull, like every other read here (**D1**): the caller asks after doing
    /// something that could have changed the model. Cheap enough to do exactly
    /// that — one pass over the drawn solids, no tessellation — and deliberately
    /// not something to call per frame.
    #[wasm_bindgen(js_name = listObjects)]
    pub fn list_objects(&self) -> Vec<ObjectSummary> {
        self.inner.borrow().object_summaries()
    }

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

    /// The visible model as a glTF 2.0 binary (`.glb`).
    ///
    /// The richest of the three: it carries each element's name, its IFC class
    /// and its property sets, and it puts every object under a node whose
    /// translation restores the model coordinate — so vertex magnitudes stay
    /// small at site scale (invariant 3's argument, applied to somebody else's
    /// format).
    ///
    /// Throws a JavaScript `Error` carrying
    /// [`ExportError`](crate::persist::ExportError)'s text, which names the
    /// element that could not be meshed. A refusal produces **no file**: the
    /// alternative is one that opens, looks complete, and is missing a wall.
    #[wasm_bindgen(js_name = exportGlb)]
    pub fn export_glb(&self) -> Result<Vec<u8>, JsValue> {
        self.inner
            .borrow()
            .export(persist::export_glb)
            .map_err(js_error)
    }

    /// The visible model as Wavefront OBJ, one `o` group per element.
    ///
    /// **Bytes, not a string**, so the chrome writes it through the same
    /// destination as the other two — see the module header. The text is UTF-8
    /// and full-precision decimal in model space, which is what makes it the
    /// format to reach for when the numbers matter more than the metadata.
    ///
    /// Throws as [`exportGlb`](Aurora::export_glb) does.
    #[wasm_bindgen(js_name = exportObj)]
    pub fn export_obj(&self) -> Result<Vec<u8>, JsValue> {
        self.inner
            .borrow()
            .export(|snapshot| persist::export_obj(snapshot).map(String::into_bytes))
            .map_err(js_error)
    }

    /// The visible model as binary STL: triangles and facet normals, nothing
    /// else.
    ///
    /// No names, no classes, no per-object structure — the format has nowhere
    /// to put them. It is here because it is what a mesher or a printer asks
    /// for, and the chrome should not be the thing that decides one of these
    /// three is unnecessary.
    ///
    /// Throws as [`exportGlb`](Aurora::export_glb) does.
    #[wasm_bindgen(js_name = exportStl)]
    pub fn export_stl(&self) -> Result<Vec<u8>, JsValue> {
        self.inner
            .borrow()
            .export(persist::export_stl)
            .map_err(js_error)
    }

    /// The visible model's **plan** as an ASCII DXF (`.dxf`) — the drafting
    /// tier's one format, and the only export here that is not a mesh (`F5b`).
    ///
    /// What it contains is `persist::export`'s to decide, as with the three
    /// above: the projection onto XY of every downward-facing face plus every
    /// drawn curve, in metres, on layers this export invents. There are no
    /// sections and no annotation, and neither is a gap this side can close.
    ///
    /// **Bytes, not a string**, for [`exportObj`](Aurora::export_obj)'s reason —
    /// one destination path in the chrome for every format.
    ///
    /// # The options are arguments, and that is the decision `F5b` had to make
    ///
    /// Both of them come from the caller. The alternative — taking
    /// [`DxfOptions::default`](crate::persist::DxfOptions::default) here and
    /// exposing nothing — would put site coordinates out of the app's reach
    /// entirely, and PERSISTENCE.md §6 asks for that offset choice *at export*.
    /// It would also have to be unpicked the day an options dialog lands, which
    /// is precisely the breaking change **D12** says to design out: the chrome
    /// has no options dialog written yet, so `state.svelte.ts` passes the two
    /// values as constants, and a dialog replaces those constants without
    /// touching this signature.
    ///
    /// A *third* option — a plan elevation, a per-level file split — widens this
    /// argument list rather than adding a second entry point, which is the room
    /// [`DxfOptions`](crate::persist::DxfOptions)'s own builder was written to
    /// leave. `default()` is the builder's starting point here, not a policy:
    /// every field the boundary knows about is set from an argument below it.
    ///
    /// Throws as [`exportGlb`](Aurora::export_glb) does, and two of its refusals
    /// are new: `NotGeoreferenced` when [`PlanCoordinates::Site`] is asked of a
    /// document with no georeference, and a tessellation refusal naming the
    /// element it could not draw. Both are conditions the user can act on, so
    /// the message crosses intact rather than as a category.
    #[wasm_bindgen(js_name = exportDxf)]
    pub fn export_dxf(
        &self,
        layers: LayerPolicy,
        coordinates: PlanCoordinates,
    ) -> Result<Vec<u8>, JsValue> {
        let options = persist::DxfOptions::default()
            .with_layers(layers.into())
            .with_coordinates(coordinates.into());
        self.inner
            .borrow()
            .export(|snapshot| persist::export_dxf(snapshot, &options).map(String::into_bytes))
            .map_err(js_error)
    }

    /// Sweep `footprint` vertically by `height`, put the result in the document
    /// as one typed element, and draw it.
    ///
    /// **The same minting path the drawing tools take** — [`mint_extrusion`],
    /// which is `F4c`'s whole content: extrude, validate (and remove the solid
    /// again on defects), classify by `D50`'s heuristic unless `options` says
    /// otherwise, resolve the level and its D49 placement, and add an
    /// `Authored` element. Everything that walks `document.elements()` — export,
    /// save, the object panel — therefore sees this solid, which none of them
    /// did while this path minted nothing.
    ///
    /// What the boundary adds is the wiring a tool gets from its runner: one
    /// [`History::push`] — the primitive that API documents for a model change
    /// committed from a panel — so the change is *undoable*, where this path
    /// used to **discard the whole ring** ([`App::rebase_history`]) to keep its
    /// unowned solids from outliving the floor; and the adoption scan, so the
    /// new element is drawn by the same rule as every other.
    ///
    /// `options` is the D12 room the F4c brief asks to be left: a caller that
    /// knows the class better than the heuristic arrives as a widened `add_*`
    /// signature feeding this parameter, not as a second minting path.
    ///
    /// `None` — with the reason logged — if the footprint cannot be extruded or
    /// the solid does not validate. `state.svelte.ts` reports that to the user
    /// as "degenerate input", which is what the f32 path's empty mesh meant too.
    fn add_solid(
        &self,
        label: &str,
        footprint: &[DVec3],
        height: f64,
        options: &ElementOptions,
    ) -> Option<ObjectHandle> {
        let mut borrow = self.inner.borrow_mut();
        let app = &mut *borrow;

        // Copied out rather than borrowed in place: `Tolerance` is `Copy`, and
        // a live shared borrow of the whole `App` would collide with the two
        // `&mut` fields the workspace takes.
        let tol = app.tol;
        let element = match mint_extrusion(
            &mut Workspace {
                state: &mut app.state,
                features: &mut app.features,
                tol,
            },
            footprint,
            height,
            options,
        ) {
            Ok(element) => element,
            Err(err) => {
                log::warn!("aurora: refusing to add a {label}: {err}");
                return None;
            }
        };

        // After the change is applied, which is `History::record`'s documented
        // contract for the state a record holds. A refusal above records
        // nothing: `mint_extrusion` leaves the state untouched, so there is no
        // change for an undo to return to.
        app.history.push(&app.state);

        // Drawn by the same scan every completed command runs — the document
        // says what is on screen, and this path is no longer the exception.
        app.adopt_document_solids();

        // The adoption's `sync_scene` drops a solid it cannot tessellate, so an
        // entry is here — and carries an object — only if the whole path
        // succeeded. Found by `SolidId` rather than by position: a comparison
        // of two lengths could not tell "this one failed" from "an unrelated
        // one did".
        let solid = app
            .state
            .document
            .element(element)
            .and_then(|element| element.solid())?;
        let object = app
            .solids
            .iter()
            .find(|entry| entry.solid == solid)
            .and_then(|entry| entry.object)?;
        // Total since `2.1a`: every handle an arena can issue crosses, so a
        // `None` from here means the solid was not built or not meshable.
        Some(object.into())
    }
}

/// A refusal as JavaScript sees it: a thrown `Error`, never a bare string.
///
/// **An object rather than a string, and that is `D12` rather than taste**
/// (`F2`). A thrown `Error` already carries a stack for the console and reads
/// correctly in every `catch (e) { e.message }` the chrome writes, and it can
/// gain a field later — a machine-readable kind, once a row puts the classifier
/// in `persist` where it can be tested. A thrown string cannot become an object
/// without breaking every caller.
fn js_error(message: impl AsRef<str>) -> JsValue {
    js_sys::Error::new(message.as_ref()).into()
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
