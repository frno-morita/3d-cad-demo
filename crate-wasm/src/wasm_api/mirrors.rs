//! Mirrors of pure types that cross to JS (D29).
//!
//! A pure module never carries `wasm_bindgen`, not even behind `cfg_attr`: the
//! invariant forbids the *dependency*, and a target-gated attribute still names
//! it (`crate/tests/purity.rs` reads the source text, so it sees the attribute
//! on both targets). But `wasm-bindgen` requires an annotated type wherever one
//! appears by value in an exported signature. So a type that must cross keeps
//! its plain Rust definition in the kernel and gains an annotated mirror here,
//! with the conversion written as `From` in both directions.
//! `command/session.rs` documents the same shape for [`PromptState`].
//!
//! Two properties hold for every mirror below, and they are the reason to read
//! this note before editing one:
//!
//! * **The variants and their order are the JS ABI.** `wasm-bindgen` exports a
//!   C-like enum as its discriminants, so `Toolbar.svelte` sends
//!   `Projection.Orthographic` as the number 1. Renaming or reordering a
//!   variant here changes what the chrome means without changing a line of
//!   TypeScript.
//! * **A new mirror owes a `MIRRORS` row in the same edit.** Since `1.3`,
//!   `crate/tests/purity.rs#fn every_mirror_matches_the_pure_type_it_mirrors`
//!   compares each registered mirror's members — names, order, and for a struct
//!   the field types — against the pure declaration it copies, and reports the
//!   three drifts the compiler cannot see: a rename, a reorder, a retyped
//!   field. The fourth, a member *added* to the pure type, is a build failure
//!   here, because every `From` below is an exhaustive match or an exhaustive
//!   struct literal with no `..` rest; keep them that way. The check reads
//!   `MIRRORS` and nothing else, so a mirror that is not a row in it is checked
//!   by nothing — which is how `F5b`'s two DXF enums stayed unregistered until
//!   `TOOL-62` filed them, and how [`PromptKey`] stayed unregistered from `1.3`
//!   until the same row.
//!
//! That second bullet said the opposite until `TOOL-64`. It carried D29's
//! original wording — *nothing checks that a mirror and its kernel type have
//! not drifted*, a rename or a reorder "is still silent" — which was true when
//! D29 wrote it and false the moment `1.3` shipped the check. It is the
//! paragraph a session *adding* a mirror reads, and it was telling that session
//! no registration was owed.
//!
//! A type here that mirrors **no** pure declaration is not a D29 mirror and
//! owes no `MIRRORS` row: [`GumballHandle`] composes a pair the compiler
//! already checks exhaustively, and [`Adopt`] states a fact about the chrome's
//! door rather than about the document. Both say so in their own docs, and
//! `purity.rs` names all three exclusions.
//!
//! The CPlane reads `5.4` had to park here — two `impl Aurora` exports that are
//! no mirror — moved to `wasm_api/cplane.rs` under `TOOL-121`, which is the
//! domain `mod.rs`'s map gives them. A new boundary type that mirrors nothing
//! still belongs in its domain's module, not here.

use wasm_bindgen::prelude::*;

use aurora::camera;
use aurora::command::session;
use aurora::gumball::{Axis, Handle, HandleKind};
use aurora::persist::{self};
use aurora::snap;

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
/// enum rather than a key string. [`SnapKindSet`](aurora::snap::SnapKindSet) is a `u32` whose bit positions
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
    Surface,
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
            snap::SnapKind::Surface => Self::Surface,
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
            SnapKind::Surface => Self::Surface,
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
/// [`ExportError::NotGeoreferenced`](aurora::persist::ExportError::NotGeoreferenced),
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
/// [`Handle`](aurora::gumball::Handle) is a *pair* —
/// [`HandleKind`](aurora::gumball::HandleKind) and
/// [`Axis`](aurora::gumball::Axis) — so there is no single pure declaration for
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
