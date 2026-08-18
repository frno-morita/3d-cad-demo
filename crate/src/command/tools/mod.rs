//! Drawing tools: the contract every Phase 3 tool implements, and the runner
//! that drives one. Task `3.2`; [`Line`](line::Line) is the tool that proves the
//! shape, and the other five fan out only after it.
//!
//! # The shape: the session is a coroutine, and a tool is what advances it
//!
//! `1.1` built a modal state machine that owns modality, input resolution and
//! prompt text, and deliberately does **not** run commands — `CommandSpec` is
//! data, with no execution closure. `1.2` then found that the undo record is
//! taken by whoever applies the change, after applying it. A tool is that
//! caller, and this module is where the two halves meet:
//!
//! ```text
//! event -> Session::handle -> Reply::Started(id)   -> Tool::begin   -> Step::Ask -> Session::ask
//! event -> Session::handle -> Reply::Answered(a)   -> Tool::advance -> Step::Ask -> Session::ask
//! event -> Session::handle -> Reply::Answered(a)   -> Tool::advance -> Step::Commit
//!                                                  -> Tool::commit  -> Session::finish -> History::record
//! ```
//!
//! [`ToolRunner`](runner::ToolRunner) is that loop, written once. Every tool
//! therefore gets "exactly one undo record per completed command" structurally,
//! rather than by each tool remembering to take one — which is the same reason
//! [`History::record`](crate::command::history::History::record) reads the reply
//! instead of trusting its caller to know which replies count.
//!
//! # D12 — the seam: a tool asks for an answer and never learns how it was made
//!
//! A tool asks with a [`Prompt`](crate::command::session::Prompt) and receives
//! an [`Answer`](crate::command::session::Answer) — a point, a number or a
//! keyword. **Nothing in this module can tell whether that point was typed as
//! `5,0`, clicked, snapped to an endpoint or pulled onto an Ortho axis**, and no
//! tool may ask. That is the seam `3.4` wires to the real pointer, `3.0`'s snaps
//! and `3.1`'s constraints, in that order and with Rhino's precedence — and it
//! is the same seam a scripted `CommandEvent` drives in a test with no viewport,
//! no renderer and no browser. `Answer::Point` is documented as world
//! coordinates, fully resolved, and points arrive here already snapped and
//! constrained; the loop that does that is `3.4`'s, not a tool's.
//!
//! The extension this leaves room for is SmartTrack (the Phase 3 stretch): an
//! inference engine proposes a *reference* to `3.1`'s `Constraints::apply`, and
//! a tool that cannot see where a point came from cannot be broken by one
//! arriving from an inference line.
//!
//! # Options reach a tool as they are set, not at commit
//!
//! [`Session::finish`](crate::command::session::Session::finish) takes the
//! active command, and `Session::options` is empty once it has — including on
//! the Enter-at-a-prompt path, where the session finishes *itself* before the
//! runner sees anything. So a tool that needs `Height=3.2` must capture it when
//! [`Reply::OptionSet`](crate::command::session::Reply::OptionSet) arrives, not
//! read it back afterwards. [`Tool::set_option`] is that hook, added by `3.3`
//! when `Class=` and `Level=` needed it (`Name=` joined them in TOOL-227);
//! [`ElementOptions`](mint::ElementOptions) is the capture the minting tools
//! share.
//!
//! # What is deliberately not here
//!
//! - **The acquisition loop** (pointer -> snap -> constraint -> point) is
//!   `3.4`'s. Nothing here imports `snap` or `constraint`. The *entry point* it
//!   answers through is here — [`ToolRunner::answer`](runner::ToolRunner::answer)
//!   — because `3.4` does not own this directory and could not add it.
//! - **Any edit to `session.rs`, `history.rs`, `parser.rs` or `registry.rs`.**
//!   This module extends them by consumption. `Session::finish` in particular is
//!   called, never changed.

pub mod boxes;
pub mod circle;
pub mod contour_label;
pub mod cplane;
pub mod distance;
pub mod drape;
pub mod extrude_crv;
pub mod level;
pub mod line;
pub mod mint;
pub mod offset;
pub mod opening;
pub mod polyline;
pub mod properties;
pub mod recipe_edit;
pub mod rectangle;
pub mod runner;
pub mod transform;
pub mod trim;
pub mod wall;

pub use boxes::BoxTool;
pub use circle::Circle;
pub use contour_label::ContourLabelTool;
pub use cplane::CPlaneTool;
pub use distance::Distance;
pub use drape::Drape;
pub use extrude_crv::ExtrudeCrv;
pub use level::LevelTool;
pub use line::Line;
pub use mint::{ElementOptions, FeatureSeq};
pub use offset::Offset;
pub use opening::{Door, OpeningKind, OpeningTool, Window};
pub use polyline::Polyline;
pub use properties::SetPropertyTool;
pub use recipe_edit::RecipeEditTool;
pub use rectangle::Rectangle;
pub use runner::{
    apply_alias_plan_and_reservations, BuildRefusal, Outcome, ToolContext, ToolRunner,
};
pub use transform::{copy_element, CopyTool, MoveTool, RotateTool};
pub use trim::{Extend, Trim};
pub use wall::WallTool;

// The option name `CPlane Name=` registers, borrowed for the refusal that has to
// name it: a literal in the sentence would drift from the option the registry
// actually accepts.
use self::cplane::NAME;
use crate::command::history::Snapshot;
use crate::command::registry::CommandSpec;
use crate::command::session::{Answer, Prompt};
use crate::cplane::CPlane;
use crate::kernel::ops::drape::DrapeError;
use crate::kernel::ops::extrude::ExtrudeError;
use crate::kernel::ops::offset::OffsetError;
use crate::kernel::ops::subtract::SubtractError;
use crate::kernel::ops::transform::TransformError;
use crate::kernel::tol::Tolerance;
use crate::model::{CurveError, DrawnCurveId, ElementId, RegenError};
use std::fmt;

/// What was selected when a run started, handed to the tool by
/// [`Tool::set_selection`]. Tasks `3.11` (curves) and `4.6` (elements).
///
/// **Slices, although the app's two slots hold at most one each.** `3.11` argued
/// it for curves and the argument is unchanged for elements: `2.12` turns the
/// selection into a *set*, and a tool that read an `Option` would have to be
/// rewritten rather than re-read (**D12** — the extension is named and on the
/// roadmap). It is also what makes a count refusal writable and testable today,
/// instead of silently sweeping one of N.
///
/// **One struct rather than one trait method per kind, and that is this row's
/// decision.** `3.11` shipped `set_selection(&[DrawnCurveId])`; `4.6` needs the
/// element slot too, and a second hook would have been a second call for the
/// runner to forget — the hazard `3.11` names in its own brief, doubled. A third
/// kind (a sub-object pick, a point) is then a field here and not a third method
/// every implementation ignores.
///
/// **Elements, not the app's `ObjectId`s.** A drawn object's id belongs to
/// `scene`, which is wasm-gated (invariant 1) and unreachable from this module;
/// the thing a tool transforms is a document [`Element`](crate::model::Element),
/// and the app maps its own selection through
/// `App::selected_entry().element` on the way in. That is also the honest
/// direction: an [`ElementId`] survives the transform that replaces the
/// element's solid, and an `ObjectId` does not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection<'a> {
    /// The drawn curves selected right now. Empty is the ordinary case.
    pub curves: &'a [DrawnCurveId],
    /// The elements selected right now — the app's drawn objects, named the way
    /// the document names them. Empty is the ordinary case.
    pub elements: &'a [ElementId],
}

impl Selection<'_> {
    /// Nothing at all is selected.
    ///
    /// A tool that transforms what is selected refuses on this rather than
    /// asking questions whose answers it could not spend
    /// ([`ToolError::NothingSelected`]).
    pub const fn is_empty(&self) -> bool {
        self.curves.is_empty() && self.elements.is_empty()
    }

    /// How many things are selected, of both kinds.
    pub const fn len(&self) -> usize {
        self.curves.len() + self.elements.len()
    }
}

/// What a click picked, told to the running tool on the way to its answer.
/// Task `TOOL-262` shipped the seam carrying only the curve; `TOOL-215`
/// widened it to the element under the click, for the host a `Door`/`Window`
/// run names.
///
/// An enum rather than two `Option` fields, for the reason [`Selection`] is
/// one struct: the two halves arrive together and a tool reads exactly one —
/// a third kind (a sub-object pick) is a variant here and not a second thing
/// for the runner to remember to hand over. The point travels with the id:
/// it is the click's resolution, not a second answer. All `Copy` data — the
/// tool stores the id, which is generational (invariant 7), and resolves it
/// at commit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pick {
    /// The curve under the click and the point on it (`TOOL-262`).
    Curve {
        /// The curve, generational (invariant 7).
        curve: DrawnCurveId,
        /// The point on the curve nearest the click.
        at: glam::DVec3,
    },
    /// The element under the click and the click's world point (`TOOL-215`).
    Element {
        /// The element, generational (invariant 7).
        element: ElementId,
        /// The click's world point — the host frame's projection target and
        /// the opening's base height.
        at: glam::DVec3,
    },
}

/// One drawing command's behaviour: what it is called, what it asks, and what it
/// builds.
///
/// An instance is **one run of one command**. The runner builds a fresh one when
/// the command starts and drops it when it commits or is cancelled, so a tool
/// cannot leak half-collected state from a cancelled run into the next one — the
/// failure mode a long-lived tool object invites.
///
/// [`fmt::Debug`] is a supertrait so that the runner holding a
/// `Box<dyn Tool>` stays printable; every other state machine in this crate
/// derives it, and a test that cannot print the machine it is driving is a test
/// that reports "assertion failed" and nothing else.
pub trait Tool: fmt::Debug + AsAny {
    /// The command this tool answers to: its name, aliases and option names.
    ///
    /// Taken without an instance so that
    /// [`ToolRunner::register`](runner::ToolRunner::register) can put the spec in
    /// the [`Registry`](crate::command::registry::Registry) and the factory in
    /// the runner in one call. Registering a name without the behaviour behind
    /// it is then not something a caller can do by forgetting a line.
    fn spec() -> CommandSpec
    where
        Self: Sized;

    /// The first question, asked as soon as the command starts.
    ///
    /// [`Step::Commit`] is legal here and means a command that asks nothing —
    /// the session's `Mode::Running` case, run and finished in the same turn.
    fn begin(&mut self) -> Step;

    /// Take one answer to the question just asked, and say what comes next.
    ///
    /// The answer matches the pending prompt's
    /// [`Expect`](crate::command::session::Expect): the session refuses anything
    /// else before it becomes an `Answer`. A tool still has to be total over the
    /// variants — answering by some route other than the command line is exactly
    /// what the seam above allows — and the honest response to an answer a tool
    /// did not ask for is to ask again, not to guess.
    fn advance(&mut self, answer: &Answer) -> Step;

    /// Take an `Option=value` the user set on this run.
    ///
    /// `key` is the registry's canonical spelling, never the abbreviation typed;
    /// `value` is `None` for a bare `Key=`, which is an instruction ("no level")
    /// rather than a missing argument, and each tool says what it means.
    ///
    /// **Called as the option is set, which is the whole reason it exists.** The
    /// module docs above give the trap: by the time [`Tool::commit`] runs, the
    /// session has taken the active command and its options with it, so an
    /// option read back at commit is always absent. A tool that ignores its own
    /// options is not obliged to implement this, which is why it defaults to
    /// doing nothing — `Line` declares no options and does not.
    ///
    /// Setting an option does not answer a question: the pending prompt is
    /// untouched, and this returns nothing for that reason. A tool whose next
    /// question depends on an option asks it at the prompt after, which is where
    /// it would have asked anyway.
    fn set_option(&mut self, key: &str, value: Option<&str>) {
        let _ = (key, value);
    }

    /// Take what was selected when this run started. Tasks `3.11` and `4.6`.
    ///
    /// [`Selection`] says why it is slices of both kinds rather than an
    /// `Option` of one, and why the element half names elements and not the
    /// app's drawn objects.
    ///
    /// **Called once, at [`ToolRunner::start`](runner::ToolRunner::start),
    /// before [`Tool::begin`]** — for the reason [`Tool::set_option`] gives
    /// above and one more: `begin` is where the first prompt is composed, so a
    /// tool that names its target in the prompt has to know the target before it
    /// asks. Ids are *handles*, not geometry: they are generational (invariant
    /// 7), so a tool that keeps one until commit resolves it against the
    /// document then, and refuses if the selection died in between rather than
    /// substituting a different curve or element.
    ///
    /// Defaults to doing nothing: the six drawing tools build from points and
    /// have no target to be told about. That default is also the hazard —
    /// a runner path that forgot this call would read as "nothing is selected"
    /// and refuse silently — so both the curve and the element half are pinned
    /// by runner tests that fail when the call is removed.
    fn set_selection(&mut self, selection: Selection<'_>) {
        let _ = selection;
    }

    /// Take what a click picked, told rather than asked. Task `TOOL-262`;
    /// widened from curves to [`Pick`] by `TOOL-215`.
    ///
    /// [`Selection`] carries what was selected when the run *started*; this
    /// carries what the user pointed at to *answer* the run — the curve or
    /// element under the click and the point on it. The runner calls it on
    /// the way to [`Tool::advance`], for the same reason it calls
    /// `set_selection` before `begin`: the pick is an input the tool
    /// resolves, not an answer it asked for. The id is a handle —
    /// generational (invariant 7) — so a tool that keeps one until commit
    /// resolves it against the document then, and refuses if it died in
    /// between.
    ///
    /// Defaults to doing nothing: every tool but `ContourLabelTool` (curves)
    /// and `OpeningTool` (elements) answers from points and has no pick to
    /// be told about. The default is the hazard `set_selection` names — a
    /// runner path that forgot this call would read as "nothing picked" and
    /// refuse silently — so it is a separate hook rather than a second read
    /// of [`Selection`].
    ///
    fn set_pick(&mut self, pick: Pick) {
        let _ = pick;
    }

    /// Take the drawing context this run starts in: the session's active
    /// construction plane. Task `5.1`.
    ///
    /// **Called once, where [`Tool::set_selection`] is — at the runner's
    /// `start`, before [`Tool::begin`]** — and for the same two reasons: the
    /// first prompt is composed in `begin`, and a tool that measures from the
    /// active plane has to know it before it asks.
    ///
    /// **Pushed rather than pulled, because a tool holds no
    /// [`Session`](crate::command::session::Session)** — that is `3.2`'s seam,
    /// and it is what stops a tool asking its own questions out of turn. The
    /// plane is *not* on [`Workspace`]: `Workspace` is the undoable model, and
    /// D38 keeps the CPlane out of the ring.
    ///
    /// Defaults to doing nothing: every tool but [`CPlaneTool`] draws in world
    /// coordinates that the session has already resolved (the seam in the module
    /// docs above), so there is nothing here for them to read.
    ///
    /// A bare [`CPlane`] rather than a context struct, deliberately. The
    /// extension `5.1` names — `CPlane Previous`, which needs the plane before
    /// this one — would widen this to a struct, and that is a one-line change at
    /// each of the three sites that mention it, because the default means no
    /// other implementation is touched.
    fn set_context(&mut self, cplane: CPlane) {
        let _ = cplane;
    }

    /// The construction plane this run set, read by the runner **exactly when
    /// [`Tool::commit`] reported [`Effect::Context`]**. Task `5.1`.
    ///
    /// The return half of [`Tool::set_context`], and the reason it is a separate
    /// method rather than a payload on [`Effect::Context`]: the effect is the
    /// *category* the undo rule keys on (see [`Effect`]), and a category that
    /// carried geometry would make the runner's one-record rule depend on what
    /// the tool built rather than on what kind of state it wrote.
    ///
    /// `None` from every other tool, and from a `CPlane` run that ended before
    /// it described a plane — which is why the runner applies nothing on
    /// [`Effect::Nothing`] without needing a second check.
    fn context(&self) -> Option<CPlane> {
        None
    }

    /// The sentence a completed **read-only query** owes the user, read by the
    /// runner exactly once — after [`Tool::commit`], before the tool drops.
    /// Task `TOOL-218`, and [`Distance`](distance::Distance) is the producer
    /// that proves the shape.
    ///
    /// A query computes its answer at commit — the points are all collected,
    /// and the document's display unit is readable only there — but a
    /// committed command is over and its prompt text is cleared, so the
    /// answer cannot ride a prompt. It rides the runner instead, the way
    /// [`Tool::context`] does: carried out of the tool on
    /// [`Outcome::report`](runner::Outcome::report) and handed to the one
    /// channel that survives the command's end, `PromptState::error` —
    /// `2.15`'s precedent at the boundary, where a completed command's
    /// sentence is exactly what that field carries.
    ///
    /// `None` from every tool that is not a query, and from a query run that
    /// ended before it could answer — which is what tells the settle half
    /// there is nothing to say. A tool that *refused* says so through
    /// [`ToolError`] instead; this is the success sentence, never a second
    /// error channel.
    fn report(&self) -> Option<&str> {
        None
    }

    /// Apply what was collected. Called exactly once, at the end of the run,
    /// whether the tool asked to commit or the user ended the command with
    /// Enter — so a tool that does not have everything it needs reports
    /// [`Effect::Nothing`] rather than building half a thing.
    ///
    /// The return value drives undo: see [`Effect`].
    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError>;
}

/// The downcast the runner's one hand-off needs (`TOOL-262`).
///
/// `Box<dyn Tool>` is not `Box<dyn Any>`, and `Tool` is not `'static`-bound —
/// but the runner registers a tool only as `Tool + Default + 'static`, so
/// every tool it drives can be viewed as [`std::any::Any`]. This is the seam
/// that view goes through: a blanket impl for every `'static` `Tool`, so no
/// implementor writes a line, and the runner's `commit` reads one run's own
/// label out before the tool drops — the same hand-off [`Tool::context`]
/// makes for `Effect::Context`. A `label()` method on the trait would be one
/// more hook every implementation ignores, which is exactly the shape
/// [`Selection`]'s one-struct argument exists to refuse.
pub trait AsAny {
    /// The tool as [`std::any::Any`].
    fn as_any(&self) -> &dyn std::any::Any;
}

impl<T: Tool + 'static> AsAny for T {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

/// What a tool wants next.
///
/// Two variants, named rather than an `Option<Prompt>` whose `None` would mean
/// "commit now" by convention. A third — ask again while keeping the same
/// prompt pending, for a tool that refuses an answer without ending the
/// command — is additive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// Ask this, then hand the answer to [`Tool::advance`].
    Ask(Prompt),
    /// Everything needed is collected: end the command and commit.
    Commit,
}

/// What a committed tool changed, and therefore whether the command is undoable.
///
/// **This is what the runner keys the undo record on**, and the split exists
/// because Aurora has two kinds of state a tool can write and the undo ring
/// holds only one of them (**D48**):
///
/// | Effect | What changed | Recorded? |
/// | --- | --- | --- |
/// | [`Model`](Effect::Model) | the [`Snapshot`]: document, topology, or both | yes, one record |
/// | [`Context`](Effect::Context) | session-scoped drawing context — D38's `cplane`, `last_point` | no |
/// | [`Nothing`](Effect::Nothing) | nothing | no |
///
/// **`Context` has exactly one producer, and it is `5.1`'s**
/// [`CPlaneTool`](cplane::CPlaneTool). Between `3.5` and that row it had none,
/// which is the outcome D48 predicted rather than a variant left over: drawn
/// curves were the only session-scoped thing a tool wrote, and `3.5` moved them
/// into the [`Document`](crate::model::Document), so every drawing tool reports
/// `Model` and every drawn curve is undoable — with no change to the runner,
/// which is the property `3.2` built for.
///
/// The variant survived that emptying because the *category* did not go away:
/// D38 keeps `Session`'s active CPlane and `last_point` out of the ring, so the
/// `CPlane` command is a tool that changes drawing context and nothing else, and
/// Ctrl+Z after it undoes what was drawn *before* it. What the runner then
/// applies is [`Tool::context`]. It is the honest report that the thing a tool
/// wrote is not in the ring — never a loophole for a tool that would rather not
/// be undoable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Effect {
    /// The undoable model changed. The runner takes exactly one record.
    Model,
    /// Only session-scoped drawing context changed. The ring does not hold it,
    /// so recording would push a snapshot identical to the last — an undo step
    /// that appears to do nothing.
    Context,
    /// Nothing changed: the command ended before the tool had what it needed.
    Nothing,
}

/// Why a tool refused to commit.
///
/// Every variant carries what the prompt has to *say*: the measurement for a
/// geometric refusal, and the candidates for a name that resolved to nothing. A
/// refusal a user cannot act on is barely better than none, which is the rule
/// [`CurveError`] and [`ExtrudeError`] already follow.
///
/// **No longer [`Copy`] as of `3.3`**, because a rejected option has to quote
/// what was typed. Nothing outside this module held one by value.
#[derive(Clone, Debug, PartialEq)]
pub enum ToolError {
    /// The curve the tool drew is not a curve.
    Curve(CurveError),
    /// The footprint cannot be swept into a solid.
    Extrude(ExtrudeError),
    /// The sweep succeeded and the B-rep it produced does not validate, so it
    /// was removed again. The count, not the defects: a user acts on "that
    /// outline does not make a solid", and the defects themselves are a kernel
    /// diagnostic that belongs in the log.
    InvalidSolid(usize),
    /// `Class=` named no [`ElementClass`](crate::model::ElementClass).
    UnknownClass {
        /// What was typed.
        typed: String,
        /// What it could have been.
        candidates: Vec<String>,
    },
    /// `Level=` named no level of this document.
    UnknownLevel {
        /// What was typed.
        typed: String,
        /// The levels the document has — empty when it has none, which is the
        /// common case and the one worth saying out loud.
        candidates: Vec<String>,
    },
    /// The tool consumes a drawn curve and the document has none.
    NoCurveDrawn,
    /// The tool takes one curve and the selection holds several. Task `3.11`.
    ///
    /// The count is carried because it is the thing the user can act on — "two
    /// are selected, pick one" — and because taking one of N silently is the
    /// refusal this variant exists to stop being. Unreachable while the app's
    /// selection is one slot; `2.12` makes it reachable, and the rule is
    /// written and tested before then rather than after.
    ManyCurvesSelected {
        /// How many curves the selection held.
        count: usize,
    },
    /// The selected curve is no longer in the document. Task `3.11`.
    ///
    /// A [`DrawnCurveId`] is generational (invariant 7), so a selection that
    /// outlived its curve — an undo taken between starting the command and
    /// answering its prompt — resolves to nothing rather than to whatever took
    /// the slot. Refusing is the honest answer: falling back to the last drawn
    /// curve here would extrude a shape the user did not select.
    SelectedCurveGone,
    /// A radius or diameter that is not a positive length, so it describes no
    /// circle. Carried as given rather than as a message, so the prompt can
    /// quote the number that was typed.
    DegenerateRadius {
        /// The radius asked for, in metres.
        radius: f64,
    },
    /// A circle too large to chord within
    /// [`ChordBudget::DEFAULT`](crate::kernel::tess::ChordBudget::DEFAULT):
    /// staying true to it would need more than
    /// [`ChordBudget::MAX_SEGMENTS`](crate::kernel::tess::ChordBudget::MAX_SEGMENTS)
    /// corners.
    ///
    /// **Refused rather than drawn coarser than promised**, which is D47's rule
    /// and `tess.rs`'s: silently missing the budget is the same class of lie as
    /// silently chording an arc. Unreachable at site scale — the threshold is a
    /// radius of ~54 km, against a model bounded to ~1e4 m.
    RadiusTooLarge {
        /// The radius asked for, in metres.
        radius: f64,
    },
    /// The command works on what is selected, and nothing is. Task `4.6`, and
    /// `5.1`'s `CPlane Object` is the second caller — which is why the sentence
    /// below says "works on" rather than "transforms": setting a plane from an
    /// object changes no geometry, and the user's move is the same either way.
    ///
    /// Refused at the *start* of the run rather than after two picks: `Move`
    /// with nothing selected has no answer either question could change, and
    /// Aurora has no "select objects" prompt mode to fall into (a click while a
    /// command runs answers a point prompt, it does not select — `pointer.rs`
    /// says so). Adding that mode later is additive; guessing a subject is not.
    NothingSelected,
    /// The selected element is no longer in the document, or holds no geometry
    /// to transform. Task `4.6`.
    ///
    /// [`SelectedCurveGone`](ToolError::SelectedCurveGone)'s counterpart for the
    /// object slot, and one variant for both cases because the user's move is
    /// the same: select something again. An [`ElementId`] is generational
    /// (invariant 7), so a selection that outlived its element — an undo taken
    /// between starting the command and answering its prompt — resolves to
    /// nothing rather than to whatever took the slot; an element with no solid
    /// is unreachable from the app's own selection, which only ever names a
    /// *drawn* object, and is refused rather than silently doing nothing.
    SelectedObjectGone,
    /// The kernel refused to transform the selection. Task `4.6`.
    ///
    /// Carried whole rather than flattened to a sentence, for the reason
    /// [`Curve`](ToolError::Curve) and [`Extrude`](ToolError::Extrude) are: the
    /// refusal quotes what it measured. Unreachable for a translation as things
    /// stand — a displacement is finite, invertible and orientation-preserving —
    /// except for
    /// [`TransformError::AliasedName`](crate::kernel::ops::transform::TransformError::AliasedName),
    /// which a `Copy` of a body assembled from more than one feature really does
    /// produce. Rotate, Scale and Mirror reach the rest of the variants when
    /// they land.
    Transform(TransformError),
    /// The selection is [`Provenance::Derived`](crate::model::Provenance), whose
    /// geometry belongs to regeneration and not to a command (**D25**).
    ///
    /// The same refusal the gesture side gives (`wasm_api/gumball.rs`'s
    /// `apply_move`), in the same terms:
    /// [`Element::explode`](crate::model::Element::explode) is the documented
    /// way to take ownership, and it is a command rather than a side effect of
    /// moving something. Unreachable today — every element the app
    /// mints is `Authored`, and Phase 7 is what mints the other kind — and
    /// written now so that the day it is reachable it is a sentence rather than
    /// a silent half-edit.
    DerivedObject,
    /// Three points that fix no circle: they lie on one line, or two of them are
    /// one point, which is the same thing measured.
    NoCircleThrough {
        /// How far the three are from lying on one line, in metres. Zero when a
        /// pick was repeated: the line through the remaining pair holds all
        /// three.
        deviation: f64,
    },
    /// Three points that fix no construction plane. Task `5.1`, and
    /// [`NoCircleThrough`](ToolError::NoCircleThrough)'s counterpart for a
    /// frame: three points on one line span no plane, and two picks in one place
    /// are the same failure measured.
    NoFrameThrough {
        /// How far the third pick is from the line through the first two, in
        /// metres — a length, which is what the user can act on, rather than the
        /// cross product's magnitude, which is an area and would depend on how
        /// far apart the picks happened to be.
        deviation: f64,
    },
    /// A two-pick angle with no angle in it: the reference or the second pick
    /// is the rotation centre (within tolerance), so its direction from the
    /// centre has no angle about any axis. Task `TOOL-370`.
    ///
    /// [`NoCircleThrough`](ToolError::NoCircleThrough)'s shape — a pick
    /// repeated — carried as a unit variant rather than with a measured field:
    /// what the user fixes is the pick, and "the two picks are one point" is
    /// the whole diagnosis either way.
    NoAngleThrough,
    /// `Name=` named no construction plane this document knows. Task `5.1`.
    ///
    /// [`UnknownLevel`](ToolError::UnknownLevel)'s shape, for the same reason: a
    /// mistyped name is a question the candidate list answers. The empty `typed`
    /// is `CPlane Named` with no name at all, and the sentence asks for the
    /// syntax rather than quoting an empty string back.
    UnknownFrame {
        /// What `Name=` was given, trimmed. Empty when it was not given.
        typed: String,
        /// The frames the document knows, in the order
        /// [`Document::named_frames`](crate::model::Document::named_frames)
        /// lists them — which is the storey order the toolbar shows. Empty is
        /// the ordinary case for a document with no levels, and worth saying out
        /// loud.
        candidates: Vec<String>,
    },
    /// `CPlane Save Name=` asked for a name a **level** already holds. Task
    /// `5.5`.
    ///
    /// Refused by name, and refused at the verb rather than at
    /// [`Document::store_frame`](crate::model::Document::store_frame), which is
    /// where D85 puts the split: [`Document::named_frames`](crate::model::Document::named_frames)
    /// lists the levels first, so a stored frame under a level's name would be
    /// *listed* while every lookup resolved to the level — a silent shadow at
    /// the model, a sentence at the command. A name another *stored* frame
    /// holds is not this error: storing over it is a replacement, which is how
    /// "save over Section A" reads.
    FrameNameIsALevel {
        /// The name that is already a level's.
        name: String,
    },
    /// An elevation that moves the construction plane's origin off the end of
    /// f64. Task `5.1`.
    ///
    /// Unreachable at any scale anyone models at — D8 bounds the model to ~1e4 m
    /// and the prompt already refuses a length that is not finite — and refused
    /// rather than clamped for `parser`'s reason: a non-finite coordinate makes
    /// every comparison in [`crate::kernel::tol`] answer `false`, so a frame
    /// carrying one does not fail loudly, it quietly fails every same-ness test
    /// downstream.
    ElevationOutOfRange {
        /// The distance asked for along the plane's normal, in metres.
        height: f64,
    },
    /// An opening's solid overlaps no element that may host it, so there is
    /// nothing to cut. Task `6.2`.
    ///
    /// [`UnknownLevel`](ToolError::UnknownLevel)'s shape, for the same reason:
    /// "the opening missed everything" is a mistake the user can see and fix by
    /// moving the opening — a silent unhosted opening is the lie this row
    /// exists to stop exporting. `candidates` is reserved for the hosts that
    /// *nearly* qualified (overlapping but class-refused); empty today, and
    /// the message says so honestly rather than listing nothing.
    NoHost {
        /// The overlapping but unhostable elements' names. Empty when every
        /// candidate was class-legal and none overlapped — the common case.
        candidates: Vec<String>,
    },
    /// An opening's solid overlaps two or more elements that may each host
    /// it, and `RelationKind::Voids` gives the opening one host. Task `6.2`.
    ///
    /// Refused rather than guessed, which is `PLAN.d/6.1.md`'s rule read at
    /// the model layer: with two hosts the boolean has no defined answer
    /// about which solid to subtract from, and picking the nearer or the
    /// larger is a decision the user did not make. The names are what the
    /// user needs to act — move the opening clear of all but one.
    ManyHosts {
        /// The overlapping hosts' names, in document order.
        candidates: Vec<String>,
    },
    /// The kernel refused to cut the host with the opening's solid. Task
    /// `6.2`.
    ///
    /// Carried whole rather than flattened to a sentence, for the reason
    /// [`Extrude`](ToolError::Extrude) is: half of [`SubtractError`]'s
    /// variants are *family boundaries* naming the entities and the measured
    /// distance involved ("the opening grazes the wall's edge by 0.2 mm"),
    /// which is the diagnosis the user re-draws from. Flattening it to
    /// [`InvalidSolid`](ToolError::InvalidSolid) would lose exactly that.
    /// Boxed because `SubtractError` is the largest refusal a tool carries
    /// and most commands never produce one — the same layout decision
    /// `Result<ToolError, _>`'s size makes everywhere else.
    Subtract(Box<SubtractError>),
    /// The kernel refused to offset the curve. Task `6.0a`.
    ///
    /// Carried whole rather than flattened to a sentence, for the reason
    /// [`Extrude`](ToolError::Extrude) is: [`OffsetError`]'s variants name
    /// the segment ordinals and the measurements involved ("the offset eats
    /// segment 1, leaving 0 m of it"), which is the diagnosis the user
    /// re-draws from. The error text is the kernel's, deliberately, so a
    /// refusal reads the same wherever it comes from.
    Offset(OffsetError),
    /// The kernel refused to drape the curve onto the terrain. Task
    /// `TOOL-153`.
    ///
    /// Carried whole for [`Offset`](ToolError::Offset)'s reason:
    /// [`DrapeError`]'s variants name the corner and the measurement
    /// involved ("corner 2 lies outside the surveyed tile (40 m × 40 m)"),
    /// which is the diagnosis the user re-draws from.
    Drape(DrapeError),
    /// The rebuild a recipe edit asked for was refused. Task `TOOL-448`.
    ///
    /// Carried whole, on [`Extrude`](ToolError::Extrude)'s precedent:
    /// [`RegenError`]'s variants are the sentence a user who edited a
    /// parameter into an illegal value has to read — "the curve this element
    /// was derived from is gone", "the rebuilt solid has N defect(s)" — and
    /// flattening them would re-derive what the model already measured. The
    /// element is untouched either way (`7.3`'s totality), which is the
    /// refusal's own shape: nothing was recorded, so nothing needs undoing.
    Regen(RegenError),
    /// The document holds no terrain to drape onto. Task `TOOL-153`.
    ///
    /// Distinct from [`Drape`](ToolError::Drape)'s kernel refusals: this one
    /// is the command's own, answered before the op runs — the curve is
    /// fine, there is simply no Site carrying a heightfield yet. The
    /// sentence says what does it: import the terrain first.
    NoTerrain,
    /// A typed point answered a pick-driven curve command, naming no curve.
    /// Task `TOOL-277`.
    ///
    /// `Trim`/`Extend` acquire their curves by *click* — the pick carries
    /// the curve and the point on it, and a typed `5,5` carries neither —
    /// so the refusal asks for the click rather than cutting at a guess.
    /// Distinct from [`SelectedCurveGone`](ToolError::SelectedCurveGone):
    /// nothing was ever picked, where that one names a pick that died.
    NoCurvePicked,
    /// The clicked curve meets the boundary nowhere — a `Trim` with no
    /// crossing to cut at. Task `TOOL-277`.
    ///
    /// Refused rather than a silent no-op: the user clicked two curves
    /// expecting a cut, and the sentence says why none happened.
    NoCrossing,
    /// The clicked end meets no boundary ahead of it — an `Extend` with
    /// nothing to reach. Task `TOOL-277`.
    ///
    /// Distinct from [`NoCrossing`](ToolError::NoCrossing): the curve may
    /// cross the boundary elsewhere, but not in the direction the clicked
    /// end leaves — and reaching *backward* is `Trim`'s case, not this
    /// verb's.
    NoBoundaryAhead,
    /// The boundary clicked is the subject itself. Task `TOOL-277`.
    ///
    /// A curve crosses itself nowhere the engine reads, and cutting a
    /// curve at its own point is a guess the user did not ask for — the
    /// sentence says what a boundary is.
    BoundaryIsSubject,
    /// Subject and boundary meet within `join` without crossing cleanly —
    /// a touch, a T-ending, a collinear overlap. Task `TOOL-277`.
    ///
    /// `0.2b`'s three-valued discipline, read as a sentence: the
    /// undecidable band is refused rather than resolved in the permissive
    /// direction, because a cut at a guessed point is the lie this row
    /// exists to stop. The remedy is the user's: snap the curves so they
    /// cross, and the meeting that survives `join` is the one that cuts.
    BoundaryUnclear,
    /// The clicked curve is a closed ring and the verb is `Extend`, which
    /// has no end to reach with. Task `TOOL-277`.
    ///
    /// A ring opens by *trimming* it — the sentence says so, rather than
    /// the verb failing with a geometric refusal the user cannot connect
    /// to what they clicked.
    RingHasNoEnd,
    /// The clicked curve does not lie in one plane perpendicular to the
    /// active CPlane's normal. Task `TOOL-277`.
    ///
    /// The cut is measured in the plane and written back through it, so a
    /// corner off the plane has no one cut point — and projecting it
    /// silently would re-level a wall axis, which is the lie the refusal
    /// exists to stop. Measured at `join`, the band
    /// [`crate::kernel::ops::offset::OffsetError::NonPlanarCurve`] already
    /// measures planarity at, and named for the corner the user re-draws
    /// from.
    NonPlanarCurve {
        /// Index of the offending corner.
        corner: usize,
        /// Its signed distance from the plane, in metres.
        deviation: f64,
    },
    /// A typed point answered the contour-label pick, naming no contour.
    /// Task `TOOL-262`.
    ///
    /// A label is placed *on* the contour it reads, which a click names and a
    /// typed `5,5` cannot — so the refusal asks for the click rather than
    /// anchoring to nothing. Distinct from
    /// [`SelectedCurveGone`](ToolError::SelectedCurveGone): nothing was ever
    /// picked, where that one names a pick that died.
    NoContourPicked,
    /// The picked curve is not a contour. Task `TOOL-262`.
    ///
    /// A contour is a level-constant chain parented to a Site — `TOOL-142`
    /// mints it. A free-standing polyline, even a level one, is a drawn line,
    /// and labelling it an elevation is the silent wrongness this refusal
    /// stops being; a chain that is not level-constant is not one contour
    /// whatever it hangs off.
    NotAContour,
    /// An option's value failed to parse. Task `TOOL-270`.
    ///
    /// Generic rather than per-option — one shape any tool's `set_option`
    /// refuses with, so the enum does not grow a variant per option
    /// (`Offset`'s `Distance=`, a Phase 3 keyword argument). The refusal is
    /// composed at the capture and carried to `commit`, which returns it
    /// instead of minting, so the sentence reaches the user the way every
    /// other refusal does — rather than the value being silently dropped
    /// with a console `log::warn`, which is the surface `TOOL-264` had to
    /// accept while this enum was no tool row's to extend.
    BadOption {
        /// The option's canonical name, quoted as `key=` reads.
        key: &'static str,
        /// What the value was supposed to be ("a length", "a whole-number
        /// count").
        expects: &'static str,
        /// The value that failed to parse, quoted back.
        typed: String,
    },
}

impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Curve(error) => error.fmt(f),
            Self::Extrude(error) => error.fmt(f),
            Self::InvalidSolid(defects) => {
                write!(
                    f,
                    "the sweep produced an invalid solid, {defects} defect(s)"
                )
            }
            Self::UnknownClass { typed, candidates } => {
                write!(
                    f,
                    "no element class called {typed}; try {}",
                    or_none(candidates)
                )
            }
            Self::UnknownLevel { typed, candidates } => {
                write!(f, "no level called {typed}; try {}", or_none(candidates))
            }
            Self::NoCurveDrawn => {
                write!(f, "nothing has been drawn to extrude; draw a curve first")
            }
            Self::ManyCurvesSelected { count } => write!(
                f,
                "this command takes one curve and {count} are selected; select a single curve"
            ),
            Self::SelectedCurveGone => write!(
                f,
                "the selected curve is no longer in the document; select a curve again"
            ),
            Self::DegenerateRadius { radius } => {
                write!(f, "a circle needs a positive radius, got {radius} m")
            }
            Self::RadiusTooLarge { radius } => write!(
                f,
                "a circle of radius {radius} m cannot be drawn to within {budget} m: it would \
                 need more than {max} corners",
                budget = crate::kernel::tess::ChordBudget::DEFAULT.sagitta(),
                max = crate::kernel::tess::ChordBudget::MAX_SEGMENTS
            ),
            Self::NothingSelected => write!(
                f,
                "this command works on what is selected and nothing is; select an object or a \
                 curve first"
            ),
            Self::SelectedObjectGone => write!(
                f,
                "the selected object is no longer in the document, or has no geometry; select an \
                 object again"
            ),
            Self::Transform(error) => error.fmt(f),
            Self::DerivedObject => write!(
                f,
                "a derived object cannot be transformed; explode it first"
            ),
            Self::NoCircleThrough { deviation } => write!(
                f,
                "no circle passes through those three points: they are within {deviation} m of \
                 one line"
            ),
            Self::NoFrameThrough { deviation } => write!(
                f,
                "no construction plane passes through those three points: they are within \
                 {deviation} m of one line"
            ),
            Self::NoAngleThrough => write!(
                f,
                "no angle passes through those points: a reference pick is the rotation \
                 centre; pick a point away from it"
            ),
            Self::UnknownFrame { typed, candidates } => {
                let known = or_no_frames(candidates);
                match typed.is_empty() {
                    true => write!(f, "which CPlane? type {NAME}=<name>; {known}"),
                    false => write!(f, "no CPlane called {typed}; {known}"),
                }
            }
            Self::FrameNameIsALevel { name } => write!(
                f,
                "{name} is a level, and a level always wins its own name; pick another"
            ),
            Self::ElevationOutOfRange { height } => write!(
                f,
                "a CPlane {height} m from this one has no origin a coordinate can hold"
            ),
            Self::NoHost { candidates } => match candidates.is_empty() {
                true => write!(
                    f,
                    "the opening overlaps nothing that can host it; move it into a wall, slab or \
                     other host element"
                ),
                false => write!(
                    f,
                    "the opening overlaps only elements that cannot host it: {}",
                    candidates.join(", ")
                ),
            },
            Self::ManyHosts { candidates } => write!(
                f,
                "the opening overlaps more than one host ({}); move it clear of all but one",
                candidates.join(", ")
            ),
            Self::Subtract(error) => error.fmt(f),
            Self::Offset(error) => error.fmt(f),
            Self::Drape(error) => error.fmt(f),
            Self::Regen(error) => error.fmt(f),
            Self::NoTerrain => write!(
                f,
                "there is no terrain to drape onto; import one with ImportTerrain first"
            ),
            Self::NoCurvePicked => write!(
                f,
                "the curve is named by clicking it — a typed point names no curve"
            ),
            Self::NoCrossing => write!(f, "the curve meets the boundary nowhere; nothing was cut"),
            Self::NoBoundaryAhead => write!(
                f,
                "the clicked end meets no boundary ahead of it; nothing was extended"
            ),
            Self::BoundaryIsSubject => write!(
                f,
                "the boundary is the curve itself; click a different curve to cut at"
            ),
            Self::BoundaryUnclear => write!(
                f,
                "the curves meet without crossing cleanly — snap them through one another \
                 so the meeting survives the tolerance, then cut again"
            ),
            Self::RingHasNoEnd => {
                write!(f, "a closed ring has no end to extend; trim it open first")
            }
            Self::NonPlanarCurve { corner, deviation } => write!(
                f,
                "corner {corner} lies {deviation} m off the active plane; the curve is cut \
                 in the plane it is drawn on, so set its CPlane first"
            ),
            Self::NoContourPicked => write!(
                f,
                "a contour label is placed on the contour it reads: click one — a typed point \
                 names no contour"
            ),
            Self::NotAContour => write!(
                f,
                "the picked curve is not a contour — a contour is one level, parented to a Site"
            ),
            Self::BadOption {
                key,
                expects,
                typed,
            } => {
                write!(f, "{key}= expects {expects}, got `{typed}`")
            }
        }
    }
}

/// The candidate list as prose, or an honest "there are none".
fn or_none(candidates: &[String]) -> String {
    if candidates.is_empty() {
        "one of none: this document has no levels".to_string()
    } else {
        candidates.join(", ")
    }
}

/// The named frames as prose, or an honest "there are none".
///
/// Separate from [`or_none`] because the two say different true things: a
/// document with no levels has no named frames *either*, and `5.2` records that
/// the world frame is deliberately not an entry — so "try one of none" would
/// leave the user looking for a list that does not exist.
fn or_no_frames(candidates: &[String]) -> String {
    if candidates.is_empty() {
        "this document has no named CPlanes".to_string()
    } else {
        format!("try {}", candidates.join(", "))
    }
}

impl std::error::Error for ToolError {}

impl From<CurveError> for ToolError {
    fn from(error: CurveError) -> Self {
        Self::Curve(error)
    }
}

impl From<ExtrudeError> for ToolError {
    fn from(error: ExtrudeError) -> Self {
        Self::Extrude(error)
    }
}

impl From<OffsetError> for ToolError {
    fn from(error: OffsetError) -> Self {
        Self::Offset(error)
    }
}

impl From<DrapeError> for ToolError {
    fn from(error: DrapeError) -> Self {
        Self::Drape(error)
    }
}

impl From<TransformError> for ToolError {
    fn from(error: TransformError) -> Self {
        Self::Transform(error)
    }
}

impl From<RegenError> for ToolError {
    fn from(error: RegenError) -> Self {
        Self::Regen(error)
    }
}

/// Everything a tool may write when it commits.
///
/// A struct rather than three parameters, for the reason
/// [`Profile`](crate::kernel::ops::extrude::Profile) gives: the next thing a
/// tool needs — the active `CPlane`, for `3.3`'s `Box` — is then a field here
/// and not a change to [`Tool::commit`]'s signature at every implementation.
#[derive(Debug)]
pub struct Workspace<'a> {
    /// The undoable model: the semantic document and the topology its elements'
    /// handles point into. Writing here is what makes a command undoable, and
    /// what obliges the tool to report [`Effect::Model`].
    ///
    /// **Drawn curves are in here too** since `3.5` —
    /// [`Document::add_curve`](crate::model::Document::add_curve) — which is
    /// why this struct no longer carries a second, session-scoped store beside
    /// it. A tool that drew a curve used to have two places to write and one
    /// undo rule per place; now there is one of each.
    pub state: &'a mut Snapshot,
    /// The issuer of the [`FeatureId`](crate::kernel::topo::id::FeatureId) an
    /// extrusion derives its persistent names from. Borrowed, and deliberately
    /// **not** in the undo ring: see [`FeatureSeq`].
    pub features: &'a mut FeatureSeq,
    /// The working tolerance, copied out of
    /// [`Document::tolerance`](crate::model::Document::tolerance): D8 makes
    /// tolerance a document property, and `Tolerance` is `Copy`, so this is the
    /// document's value and not a second opinion. Passed explicitly because
    /// `AGENTS.md` invariant 4 forbids reaching for a global one.
    pub tol: Tolerance,
}
