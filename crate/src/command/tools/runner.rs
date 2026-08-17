//! The loop that drives a [`Tool`] from the session's replies, written once so
//! that no tool has to remember the undo rule. Task `3.2`.
//!
//! Everything modal stays in `1.1`'s [`Session`]; everything undoable stays in
//! `1.2`'s [`History`]. This module is the seam between them, and it is where
//! Rhino's "one undo record per completed command" becomes structural rather
//! than a convention each of Phase 3's six tools re-implements.

use super::mint::FeatureSeq;
use super::{Effect, Selection, Step, Tool, ToolError, Workspace};
use crate::command::history::History;
use crate::command::history::Snapshot;
use crate::command::registry::{AliasPromise, CommandId, Registry, RegistryError, RESERVED_TOKENS};
use crate::command::session::{Answer, CommandEvent, Reply, Session};

/// The pieces a running command reads and writes, borrowed for one event.
///
/// Borrowed rather than owned because the app already holds these three — `1.3`
/// builds the session, `1.2` the history, `2.1` the model — and a runner that
/// owned copies would be a second source of truth for each. Distinct from
/// [`Workspace`], which is the narrower thing a *tool* may write: a tool gets no
/// access to the session or the history, so it cannot ask its own questions out
/// of turn or take its own undo record.
#[derive(Debug)]
pub struct ToolContext<'a> {
    /// The modal command line, mid-command.
    pub session: &'a mut Session,
    /// The live model: the state a tool mutates and undo restores into.
    pub state: &'a mut Snapshot,
    /// The undo ring.
    pub history: &'a mut History,
    /// The app's one issuer of feature ids.
    ///
    /// **Borrowed from the app, not owned here, and there must be exactly one
    /// per `Topology`** — [`FeatureSeq`] says why. `3.4` wired this to the app's
    /// own sequence, which every minting path now shares (`wasm_api/objects.rs`
    /// borrows it too). A runner with its own would mint `FeatureId(1)` into a
    /// topology that already has one, giving two derivations the same
    /// [`PersistentName`](crate::kernel::topo::id::PersistentName)s.
    ///
    /// Not in [`Snapshot`], and therefore not rolled back by undo, which is the
    /// property that keeps a reissued name from ever naming different geometry.
    pub features: &'a mut FeatureSeq,
    /// What is selected right now, handed to the starting tool through
    /// [`Tool::set_selection`]. Tasks `3.11` (curves) and `4.6` (elements).
    ///
    /// **Borrowed here rather than put on [`Workspace`], and the reason is
    /// ownership, not taste.** `Workspace` is also built by `wasm_api/objects.rs`
    /// for the app's direct `mint_extrusion` path, which belongs to `2.13`; a
    /// field there is an edit to a file this row does not own. It is the better
    /// home the day those two paths are one — a tool would then read the
    /// selection at commit rather than at start — and `2.13`, which deletes that
    /// second path outright, is the row that makes the move free. **D80**
    /// records the decision.
    ///
    /// **One [`Selection`] rather than a field per kind** (`4.6`): the two
    /// slices arrive together, are handed over together, and a third kind is
    /// then a field on that struct instead of a second thing for a call site to
    /// forget.
    ///
    /// **Not in [`Snapshot`], so undo never replays it** (**D57**): the
    /// selection is app state pruned against the document, and a selection in
    /// the ring would make Ctrl+Z re-select. Empty is the ordinary case — no
    /// selection at all — and every tool but `ExtrudeCrv`, `Move` and `Copy`
    /// ignores it.
    pub selection: Selection<'a>,
}

/// What one event did.
///
/// `commit` is `None` for the overwhelming majority of events — an event that
/// answers a prompt does not end a command — and `Some` exactly once per run of
/// a tool this runner drives.
#[derive(Debug, PartialEq)]
pub struct Outcome {
    /// What the session made of the event. The caller renders
    /// [`Session::prompt_state`] after this, as `1.1` requires: state is pulled,
    /// never pushed.
    pub reply: Reply,
    /// The tool's commit, if this event ended a run: what it changed, or why it
    /// refused. `None` when no tool committed — including for a command this
    /// runner has no tool for.
    pub commit: Option<Result<Effect, ToolError>>,
    /// The contour label a `ContourLabel` run minted, if this event committed
    /// one (`TOOL-262`). Carried out of the tool before it is dropped — the
    /// same hand-off [`Tool::context`](super::Tool::context) makes for
    /// `Effect::Context` — because a label is annotation the *app* draws, not
    /// state the runner records, and a dropped tool takes it with it. `None`
    /// from every other run and from a `ContourLabel` that refused.
    pub contour_label: Option<crate::geometry::draw::ContourLabel>,
    /// The sentence a read-only query run answered with (`TOOL-218`), read out
    /// of the tool through [`Tool::report`](super::Tool::report) in the same
    /// turn it committed — the hand-off [`Tool::context`](super::Tool::context)
    /// pioneered. Owned, because the tool drops before the caller reads it.
    /// `None` from every other run, from a query Enter ended early, and on
    /// every event that did not commit.
    pub report: Option<String>,
}

/// One registered tool: the command it answers to, and how to build a fresh
/// instance of it.
///
/// A function pointer rather than a stored instance, because an instance is one
/// *run*: a cancelled `Line` that kept its start point would draw from it on the
/// next run.
#[derive(Clone, Copy, Debug)]
struct Registered {
    id: CommandId,
    make: fn() -> Box<dyn Tool>,
}

fn factory<T: Tool + Default + 'static>() -> Box<dyn Tool> {
    Box::new(T::default())
}

/// Drives the registered tools.
///
/// **It owns no state a tool writes**, which is `3.5`'s doing: it used to hold
/// a session-scoped `CurveStore` beside the model, because a drawn curve had
/// nowhere else to live. Curves are document objects now, so everything a tool
/// writes is in the [`Snapshot`] the caller already owns, and this type is the
/// dispatch loop and nothing more.
///
/// ```
/// use aurora::command::history::{History, Snapshot};
/// use aurora::command::registry::Registry;
/// use aurora::command::session::{CommandEvent, Mode, Session};
/// use aurora::command::tools::{FeatureSeq, Line, Selection, ToolContext, ToolRunner};
/// use aurora::model::DrawnCurve;
///
/// let mut registry = Registry::new();
/// let mut runner = ToolRunner::new();
/// runner.register::<Line>(&mut registry).expect("Line is the only command");
///
/// let mut session = Session::new(registry);
/// let mut state = Snapshot::default();
/// let mut history = History::new(&state);
/// let mut features = FeatureSeq::new();
///
/// for input in ["Line", "0,0,0", "5,0,0"] {
///     let mut ctx = ToolContext {
///         session: &mut session,
///         state: &mut state,
///         history: &mut history,
///         features: &mut features,
///         selection: Selection::default(),
///     };
///     runner.handle(CommandEvent::Input(input.to_string()), &mut ctx);
/// }
///
/// let (_, curve) = state.document.curves().next().expect("one drawn curve");
/// let DrawnCurve::Polyline(line) = curve;
/// assert_eq!(line.points().len(), 2);
/// assert_eq!(session.mode(), Mode::Idle, "the command is over");
/// // `3.5`: the curve is in the document, so the command took a record and
/// // Ctrl+Z reaches it. This is the limitation D48 stated and left open.
/// assert!(history.can_undo());
/// ```
///
/// **A host driver builds its session with
/// [`Session::from_document`](crate::command::session::Session::from_document),
/// not [`Session::new`]** (`TOOL-290`). The example above is honest only
/// because [`Snapshot::default`]'s document is metric and unsurveyed: over a
/// millimetre document a bare session reads `3500` as 3500 m and this loop
/// writes geometry three orders of magnitude wrong, with no refusal at any
/// layer — the display unit and the georeference are `Document` facts, and the
/// session holds no document by design. The seat pushes them per event
/// (`wasm_api/commands.rs#fn dispatch`); a headless driver wires them once, at
/// construction, and the tests at the end of this file pin the two wirings to
/// the same world coordinates.
#[derive(Debug, Default)]
pub struct ToolRunner {
    tools: Vec<Registered>,
    active: Option<Box<dyn Tool>>,
    /// The label the last `ContourLabel` commit minted, held for the one turn
    /// between the commit that reads it out of the tool and the `Outcome` that
    /// hands it to the app (`TOOL-262`). `take`n by every `Outcome` built, so
    /// it can never outlive the run that minted it.
    pending_label: Option<crate::geometry::draw::ContourLabel>,
    /// The sentence the last query commit composed (`TOOL-218`), held on the
    /// same terms as `pending_label` and `take`n by the same `Outcome`s. A
    /// committed tool drops with the run, and the report it holds is the only
    /// copy — so it is read out in `commit`, before the drop.
    pending_report: Option<String>,
}

impl ToolRunner {
    /// A runner with no tools registered.
    pub const fn new() -> Self {
        Self {
            tools: Vec::new(),
            active: None,
            pending_label: None,
            pending_report: None,
        }
    }

    /// Register `T`'s command with `registry` and its behaviour with this
    /// runner, returning the id the registry issued.
    ///
    /// One call for both halves on purpose: a spec in the registry with no tool
    /// behind it is a command that starts, asks nothing and never ends, and
    /// that state is reachable by forgetting a line only if the two can be done
    /// separately.
    ///
    /// # Errors
    ///
    /// Whatever [`Registry::insert`] refuses — a duplicate name or alias. The
    /// runner is left untouched, so a failed registration cannot leave a
    /// factory pointing at an id that was never issued.
    pub fn register<T: Tool + Default + 'static>(
        &mut self,
        registry: &mut Registry,
    ) -> Result<CommandId, RegistryError> {
        let id = registry.insert(T::spec())?;
        self.tools.push(Registered {
            id,
            make: factory::<T>,
        });
        Ok(id)
    }

    /// Is a tool mid-run?
    pub const fn is_running(&self) -> bool {
        self.active.is_some()
    }

    /// Feed one event to the session and act on what it replies.
    ///
    /// The whole contract in one function:
    ///
    /// | Reply | What happens |
    /// | --- | --- |
    /// | `Started` | build a fresh tool, ask what it asks for |
    /// | `Answered` | hand the answer over, ask the next question — or commit |
    /// | `Completed` | the session ended the command itself (Enter): commit what the tool has |
    /// | `Cancelled` | drop the tool. Nothing is applied and nothing is recorded |
    /// | `OptionSet` | handed to the tool, which captures what it owns |
    /// | `Noop`, `Rejected` | nothing; a refusal leaves the prompt as it was |
    pub fn handle(&mut self, event: CommandEvent, ctx: &mut ToolContext<'_>) -> Outcome {
        let reply = ctx.session.handle(event);
        let commit = match &reply {
            Reply::Started(id) => self.start(*id, ctx),
            Reply::Answered(answer) => self.advance(answer, ctx),
            Reply::Completed(_) => self.commit(ctx, Some(&reply)),
            Reply::Cancelled(_) => {
                // Rhino's rule and `1.2`'s: a cancelled command applies nothing,
                // so there is nothing to record and nothing to undo.
                self.active = None;
                None
            }
            Reply::OptionSet { key, value } => {
                // Setting an option does not answer the pending prompt, so there
                // is no `Step` here and nothing to commit: the tool records it
                // and the command carries on asking what it was asking.
                if let Some(tool) = self.active.as_mut() {
                    tool.set_option(key, value.as_deref());
                }
                None
            }
            Reply::Noop | Reply::Rejected(_) => None,
        };
        Outcome {
            reply,
            commit,
            contour_label: self.pending_label.take(),
            report: self.pending_report.take(),
        }
    }

    /// Answer the pending prompt with a point (or number, or keyword) that did
    /// **not** come from the command line.
    ///
    /// This is the entry point `3.4`'s acquisition loop needs and could not add:
    /// its pointer produces an already-snapped, already-constrained
    /// [`Answer::Point`], and [`ToolRunner::handle`] takes a
    /// [`CommandEvent`] — so without this the only route in is `format!` plus a
    /// re-parse of the text just formatted. Exact for f64 in Rust, and still
    /// absurd.
    ///
    /// Two things happen that a caller must not do by hand:
    ///
    /// - **[`Session::set_last_point`] is called for a point**, which is what
    ///   keeps `r5,0` and Ortho's reference correct after a click. `session.rs`
    ///   documents that setter as existing for exactly "a click, a snap, a
    ///   gumball drag".
    /// - **The advance/commit path is the same one a typed line takes**, so the
    ///   one-undo-record rule and every refusal apply unchanged. A click that
    ///   completes a command records exactly as typing the coordinates would.
    ///
    /// The session's own validation is bypassed — there is no text to parse and
    /// no prompt to reject against — so the answer reaches the tool as given. A
    /// tool is required to be total over [`Answer`] for precisely this reason
    /// (see [`Tool::advance`]): the honest response to an answer it did not ask
    /// for is to ask again, which is what `Line` does.
    ///
    /// [`Reply::Noop`] with no commit when no tool is running: there is no
    /// question to answer, and starting one from a click is the acquisition
    /// loop's decision, not this one's.
    pub fn answer(&mut self, answer: &Answer, ctx: &mut ToolContext<'_>) -> Outcome {
        self.answer_with_pick(answer, None, ctx)
    }

    /// [`ToolRunner::answer`], with what the click picked told to the tool
    /// first (`TOOL-262`'s curve; `TOOL-215`'s element).
    ///
    /// The pick is `pointer.rs`'s read of what was under the click and the
    /// point on it, handed over exactly as the selection is at
    /// [`ToolRunner::start`]: one pick, told to the tool before the answer it
    /// belongs to resolves. `None` — the ordinary case, a typed point or a
    /// tool with no pick — takes [`Tool::set_pick`]'s default no-op, so a
    /// tool that has none to be told cannot tell the call happened.
    pub fn answer_with_pick(
        &mut self,
        answer: &Answer,
        pick: Option<super::Pick>,
        ctx: &mut ToolContext<'_>,
    ) -> Outcome {
        if !self.is_running() {
            return Outcome {
                reply: Reply::Noop,
                commit: None,
                contour_label: None,
                report: None,
            };
        }
        if let (Some(tool), Some(pick)) = (self.active.as_mut(), pick) {
            tool.set_pick(pick);
        }
        if let Answer::Point(point) = answer {
            ctx.session.set_last_point(*point);
        }
        let commit = self.advance(answer, ctx);
        Outcome {
            reply: Reply::Answered(answer.clone()),
            commit,
            contour_label: self.pending_label.take(),
            report: self.pending_report.take(),
        }
    }

    /// Build the tool for a command that just started. `None` — leaving the
    /// session running — when no tool is registered for it: that command
    /// belongs to whoever else is driving this session, and silently finishing
    /// it here would end a command this runner knows nothing about.
    fn start(
        &mut self,
        id: CommandId,
        ctx: &mut ToolContext<'_>,
    ) -> Option<Result<Effect, ToolError>> {
        let make = self.tools.iter().find(|tool| tool.id == id)?.make;
        let mut tool = make();
        // Before `begin`, because `begin` composes the first prompt and `3.11`'s
        // prompt names the target it resolved. A tool that ignores the selection
        // — every tool but `ExtrudeCrv`, `Move` and `Copy` — takes the default
        // no-op and cannot tell this call happened, which is exactly why
        // dropping this line is a silent failure and why two tests below fail
        // without it.
        tool.set_selection(ctx.selection);
        // The drawing context, for the same reason and at the same moment
        // (`5.1`): `CPlane Elevation` measures from the plane the run started
        // on, and `begin` is where the first prompt is composed. Copied out of
        // the session because a tool holds none — the seam `3.2` drew — and
        // pushed here rather than put on `Workspace`, which is the undoable
        // model and is not where D38 keeps the CPlane.
        tool.set_context(*ctx.session.cplane());
        let step = tool.begin();
        self.active = Some(tool);
        self.step(step, ctx)
    }

    fn advance(
        &mut self,
        answer: &Answer,
        ctx: &mut ToolContext<'_>,
    ) -> Option<Result<Effect, ToolError>> {
        let step = self.active.as_mut()?.advance(answer);
        self.step(step, ctx)
    }

    fn step(&mut self, step: Step, ctx: &mut ToolContext<'_>) -> Option<Result<Effect, ToolError>> {
        match step {
            Step::Ask(prompt) => {
                // Cannot fail here: a prompt only follows `Started` or
                // `Answered`, and both mean a command is running. The bool is
                // `1.1`'s guard against a prompt with nothing behind it.
                ctx.session.ask(prompt);
                None
            }
            Step::Commit => self.commit(ctx, None),
        }
    }

    /// End the run: apply, then end the command, then record — `1.2`'s order,
    /// and the one thing a caller of [`History::record`] has to get right.
    ///
    /// `ended` is the completion the session produced on its own, when the user
    /// pressed Enter at a prompt with no default and `Session::input_active`
    /// called `finish` before this runner saw anything. That reply is passed
    /// through rather than replaced by a second `finish` — which would return
    /// `Reply::Noop` and quietly cost the command its undo record, the exact
    /// trap `history.rs` documents. `None` means the tool asked to commit and
    /// the runner ends the command itself.
    ///
    /// **Two conditions gate the record, and they are not the same condition.**
    /// `History::record` decides whether the *reply* is a completion, which
    /// keeps Rhino's rule in `1.2`'s file. The runner decides whether there is
    /// anything to record at all: only [`Effect::Model`] touches the
    /// [`Snapshot`] the ring holds, so recording a `Context` or `Nothing` effect
    /// would push a snapshot identical to the last one and cost the user an undo
    /// press that appears to do nothing (**D48**).
    fn commit(
        &mut self,
        ctx: &mut ToolContext<'_>,
        ended: Option<&Reply>,
    ) -> Option<Result<Effect, ToolError>> {
        let mut tool = self.active.take()?;
        let tol = *ctx.state.document.tolerance();
        let result = tool.commit(&mut Workspace {
            state: &mut *ctx.state,
            features: &mut *ctx.features,
            tol,
        });
        // Apply, then end the command, then record — and the drawing context is
        // applied in the same first step as the model, because it is the same
        // act: what the tool built takes effect before the command is over
        // (`5.1`). `Tool::context` is `None` for every tool that did not set a
        // plane, so this arm is the whole of `Effect::Context`'s handling and
        // there is deliberately no second place a CPlane reaches the session.
        if matches!(result, Ok(Effect::Context)) {
            if let Some(cplane) = tool.context() {
                ctx.session.set_cplane(cplane);
            }
        }
        // The label hand-off (`TOOL-262`): read the minted label out of a
        // `ContourLabelTool` before the tool drops, the way `Tool::context` is
        // read above. A downcast rather than a trait method, for the trait's
        // own seam: a `label()` on `Tool` would be one more method every
        // implementation ignores, and the contour label is the one kind of
        // annotation a tool hands over today — the same argument
        // [`Selection`]'s doc makes for one struct over a method per kind.
        if matches!(result, Ok(Effect::Nothing)) {
            if let Some(tool) = tool
                .as_any()
                .downcast_ref::<super::contour_label::ContourLabelTool>()
            {
                self.pending_label = tool.label().cloned();
            }
        }
        // The query report hand-off (`TOOL-218`): read the answer out of the
        // tool before it drops, the way `Tool::context` is read above — but
        // through the trait method this time, because a report is not one
        // tool's annotation to downcast for: it is the shape the whole
        // read-only query family (`Area`, `Radius`, `Angle`) shares. Read on
        // success only: a refusal already said its sentence through
        // `ToolError`, and a `report` left over from it would be stale.
        if result.is_ok() {
            self.pending_report = tool.report().map(str::to_owned);
        }
        let reply = ended.cloned().unwrap_or_else(|| ctx.session.finish());
        if matches!(result, Ok(Effect::Model)) {
            ctx.history.record(&reply, ctx.state);
        }
        Some(result)
    }
}

/// Why a registration in [`apply_alias_plan_and_reservations`] was refused.
///
/// Every variant is a programming error in the *table*, never in the user's
/// input — these are the defects the boundary used to log-and-skip at
/// startup. Distinct from [`RegistryError`] for exactly one reason: an
/// alias-plan row can name a command nothing registered, and at that point
/// no registry call was made, so there is no `RegistryError` to hand over —
/// the boundary's sentence for it ("alias plan names `X`, which is not
/// registered") predates the move and is this enum's third variant. The
/// kernel names the error; what it *does* — log-and-skip at a seat, fail
/// loudly in a headless runner — is the caller's policy, which is the seam
/// `TOOL-289` exists to cut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BuildRefusal {
    /// A tool's spec, or a performed spec the caller supplied, refused to
    /// insert — a duplicate token or one the parser cannot read back.
    Registration(RegistryError),
    /// An `Exact` alias-plan row refused to attach: the token already
    /// resolves to another command.
    Alias(RegistryError),
    /// An `Exact` alias-plan row names a command the table does not hold.
    /// Carries the plan's canonical name.
    PlanNamesUnregistered(String),
}

impl std::fmt::Display for BuildRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Registration(error) | Self::Alias(error) => error.fmt(f),
            Self::PlanNamesUnregistered(name) => {
                write!(f, "alias plan names `{name}`, which is not registered")
            }
        }
    }
}

impl std::error::Error for BuildRefusal {}

/// Apply the two halves of the registration table the kernel already owns,
/// with the caller's refusal policy (`TOOL-289`).
///
/// [`Registry::alias_plan`]'s `Exact` rows are attached and
/// [`RESERVED_TOKENS`] applied here, at the one registration seam, for the
/// reason the plan gives: the reviewed short forms are owned once, centrally,
/// rather than scattered across tool files — or re-stated at every consumer
/// of the table. A plan row naming a command nothing registered, or whose
/// token another command already answers to, is a programming error in the
/// table and rides `on_refused` like any refused registration. `Prefix` rows
/// attach nothing — the reachability gate asserts they keep resolving, which
/// is the loud direction.
///
/// The *list of commands* is deliberately not in here: a tool is registered
/// by the row that owns the caller's registration seam (the boundary's
/// `command_registry` for the app), never by the row that built it — and the
/// `TOOL-50` gate reads those turbofish calls out of the boundary's source,
/// which is exactly what makes a forgotten registration red there. What this
/// function takes over is everything *around* the list: the policy that used
/// to be four hand-rolled error loops in the wasm-gated half, where no host
/// test or second consumer could reach them.
pub fn apply_alias_plan_and_reservations(
    registry: &mut Registry,
    on_refused: &mut dyn FnMut(BuildRefusal),
) {
    for (token, name, kind) in Registry::alias_plan() {
        if *kind != AliasPromise::Exact {
            continue;
        }
        let Some(id) = registry
            .iter()
            .find(|(_, spec)| spec.name().eq_ignore_ascii_case(name))
            .map(|(id, _)| id)
        else {
            on_refused(BuildRefusal::PlanNamesUnregistered((*name).to_owned()));
            continue;
        };
        if let Err(error) = registry.add_alias(id, token) {
            on_refused(BuildRefusal::Alias(error));
        }
    }
    for (token, reason) in RESERVED_TOKENS {
        registry.reserve(token, reason);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::registry::CommandSpec;
    use crate::command::session::{Key, Mode, Prompt};
    use crate::command::tools::boxes::BoxTool;
    use crate::command::tools::circle::Circle;
    use crate::command::tools::contour_label::ContourLabelTool;
    use crate::command::tools::cplane::CPlaneTool;
    use crate::command::tools::distance::Distance;
    use crate::command::tools::drape::Drape;
    use crate::command::tools::extrude_crv::ExtrudeCrv;
    use crate::command::tools::level::LevelTool;
    use crate::command::tools::line::Line;
    use crate::command::tools::offset::Offset;
    use crate::command::tools::opening::{Door, Window};
    use crate::command::tools::polyline::Polyline;
    use crate::command::tools::rectangle::Rectangle;
    use crate::command::tools::transform::{CopyTool, MoveTool, RotateTool};
    use crate::command::tools::trim::{Extend, Trim};
    use crate::command::tools::wall::WallTool;
    use crate::cplane::CPlane;
    // The model's `Polyline` is the geometry; this module's `Polyline` is the
    // *tool*. The only two names in the crate that meet, and they meet only
    // here, in the file that drives every tool.
    use crate::model::Polyline as PolylineCurve;
    use crate::model::{DrawnCurve, DrawnCurveId, ElementClass, ElementId};
    use glam::DVec3;

    /// A tool that asks nothing and changes the model: the `Mode::Running`
    /// case `1.1` documents, and the shortest path to `Effect::Model`.
    #[derive(Debug, Default)]
    struct Instant;

    impl Tool for Instant {
        fn spec() -> CommandSpec {
            CommandSpec::new("Instant")
        }
        fn begin(&mut self) -> Step {
            Step::Commit
        }
        fn advance(&mut self, _: &Answer) -> Step {
            Step::Commit
        }
        fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
            workspace.state.document.add_element(ElementClass::Wall);
            Ok(Effect::Model)
        }
    }

    /// One point, then a model change — the shape `3.3`'s element-minting tools
    /// take, standing in for them here.
    #[derive(Debug, Default)]
    struct Marker {
        at: Option<DVec3>,
    }

    impl Tool for Marker {
        fn spec() -> CommandSpec {
            CommandSpec::new("Marker")
        }
        fn begin(&mut self) -> Step {
            Step::Ask(Prompt::point("Where?"))
        }
        fn advance(&mut self, answer: &Answer) -> Step {
            if let Answer::Point(point) = answer {
                self.at = Some(*point);
            }
            Step::Commit
        }
        fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
            match self.at {
                Some(_) => {
                    workspace.state.document.add_element(ElementClass::Wall);
                    Ok(Effect::Model)
                }
                None => Ok(Effect::Nothing),
            }
        }
    }

    /// A tool that only Enter can end **and** that writes the model — the one
    /// combination no real tool has, which is why this outlived `3.6`.
    ///
    /// `Polyline` is the real endless tool now (the `Endless` fixture this
    /// replaces stood in for it until `3.6` shipped it), but a polyline writes
    /// drawing context, so it takes no undo record; and every model-writing tool
    /// asks to commit, so none of them reaches the session-ended path. Without
    /// this fixture the assertion below — that the runner passes the session's
    /// own `Completed` through instead of calling `finish` a second time, which
    /// would return `Noop` and quietly cost the command its record — has nothing
    /// to run on.
    #[derive(Debug, Default)]
    struct EndlessMint {
        points: Vec<DVec3>,
    }

    impl Tool for EndlessMint {
        fn spec() -> CommandSpec {
            CommandSpec::new("EndlessMint")
        }
        fn begin(&mut self) -> Step {
            Step::Ask(Prompt::point("Next point"))
        }
        fn advance(&mut self, answer: &Answer) -> Step {
            if let Answer::Point(point) = answer {
                self.points.push(*point);
            }
            Step::Ask(Prompt::point("Next point"))
        }
        fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
            if self.points.is_empty() {
                return Ok(Effect::Nothing);
            }
            workspace.state.document.add_element(ElementClass::Slab);
            Ok(Effect::Model)
        }
    }

    /// Session, model and undo ring together, driven by scripted input — the
    /// whole app minus the browser, which is the point of keeping this pure.
    #[derive(Debug)]
    struct Bench {
        runner: ToolRunner,
        session: Session,
        state: Snapshot,
        history: History,
        features: FeatureSeq,
        /// What the app has selected. Empty unless a test says otherwise —
        /// which is the app's ordinary state, and `3.11`'s fallback path.
        curves: Vec<DrawnCurveId>,
        /// The object half of the same selection (`4.6`), kept apart for the
        /// same reason the app keeps two slots: at most one of them is occupied
        /// until `2.12`.
        elements: Vec<ElementId>,
    }

    impl Bench {
        /// Every tool registered, plus one command with no tool behind it.
        fn new() -> Self {
            let mut registry = Registry::new();
            let mut runner = ToolRunner::new();
            runner.register::<Line>(&mut registry).expect("Line");
            runner.register::<Instant>(&mut registry).expect("Instant");
            runner.register::<Marker>(&mut registry).expect("Marker");
            runner
                .register::<EndlessMint>(&mut registry)
                .expect("EndlessMint");
            runner.register::<BoxTool>(&mut registry).expect("Box");
            runner
                .register::<Polyline>(&mut registry)
                .expect("Polyline");
            runner
                .register::<Rectangle>(&mut registry)
                .expect("Rectangle");
            runner.register::<Circle>(&mut registry).expect("Circle");
            runner
                .register::<ExtrudeCrv>(&mut registry)
                .expect("ExtrudeCrv");
            runner.register::<MoveTool>(&mut registry).expect("Move");
            runner
                .register::<CPlaneTool>(&mut registry)
                .expect("CPlane");
            runner
                .register::<Distance>(&mut registry)
                .expect("Distance");
            registry
                .insert(CommandSpec::new("Stair"))
                .expect("a command with no tool");
            let state = Snapshot::default();
            let history = History::new(&state);
            Self {
                runner,
                session: Session::new(registry),
                state,
                history,
                features: FeatureSeq::new(),
                curves: Vec::new(),
                elements: Vec::new(),
            }
        }

        /// A bench over `state`, with the session **wired from that state's
        /// document once, at construction** — a headless driver's shape
        /// exactly (`TOOL-290`): nothing pushes a document fact per event
        /// afterwards, the way the seat's `dispatch` does.
        ///
        /// The registry is [`Bench::new`]'s, taken back out of the session it
        /// was moved into rather than rebuilt, so the two constructors cannot
        /// drift into registering different tables.
        fn wired_over(state: Snapshot) -> Self {
            let mut bench = Self::new();
            bench.session =
                Session::from_document(bench.session.registry().clone(), &state.document);
            bench.history = History::new(&state);
            bench.state = state;
            bench
        }

        /// A bench over `state` wired the way the **seat** wires one: bare at
        /// construction, with both document facts pushed before every line of
        /// text — `wasm_api/commands.rs#fn dispatch`, reproduced here so the
        /// two wirings can be compared on the host (`TOOL-290`).
        fn seated_over(state: Snapshot) -> Self {
            let mut bench = Self::new();
            bench.history = History::new(&state);
            bench.state = state;
            bench
        }

        fn event(&mut self, event: CommandEvent) -> Outcome {
            let mut ctx = ToolContext {
                session: &mut self.session,
                state: &mut self.state,
                history: &mut self.history,
                features: &mut self.features,
                selection: Selection {
                    curves: &self.curves,
                    elements: &self.elements,
                },
            };
            self.runner.handle(event, &mut ctx)
        }

        /// One typed line the way the seat delivers one: the document's facts
        /// pushed first, on the one path that hands text to the parser.
        fn seat_input(&mut self, text: &str) -> Outcome {
            self.session.set_document_facts(&self.state.document);
            self.input(text)
        }

        /// Answer the pending prompt the way `3.4`'s acquisition loop will:
        /// past the parser, with a point already resolved.
        fn pick(&mut self, x: f64, y: f64, z: f64) -> Outcome {
            let mut ctx = ToolContext {
                session: &mut self.session,
                state: &mut self.state,
                history: &mut self.history,
                features: &mut self.features,
                selection: Selection {
                    curves: &self.curves,
                    elements: &self.elements,
                },
            };
            self.runner
                .answer(&Answer::Point(DVec3::new(x, y, z)), &mut ctx)
        }

        fn input(&mut self, text: &str) -> Outcome {
            self.event(CommandEvent::Input(text.to_string()))
        }

        fn escape(&mut self) -> Outcome {
            self.event(CommandEvent::Key(Key::Escape))
        }

        fn elements(&self) -> usize {
            self.state.document.element_count()
        }

        /// Every drawn curve, in the order it was drawn — read out of the
        /// **document**, which is where `3.5` put them. The runner holds no
        /// store any more, and that is the point: one place to write, one undo
        /// rule.
        fn drawn(&self) -> Vec<&PolylineCurve> {
            self.state
                .document
                .curves()
                .map(|(_, curve)| {
                    let DrawnCurve::Polyline(polyline) = curve;
                    polyline
                })
                .collect()
        }

        fn only_curve(&self) -> &PolylineCurve {
            let drawn = self.drawn();
            assert_eq!(drawn.len(), 1, "expected exactly one drawn curve");
            drawn[0]
        }

        fn curve_count(&self) -> usize {
            self.state.document.curve_count()
        }
    }

    /// `TOOL-289`'s seam: the alias plan and reserved tokens are applied by a
    /// pure kernel function, and the ONLY thing a caller owns is what a
    /// refusal *does*. The browser's log-and-skip and a headless runner's
    /// collect-and-fail are the same application with two policies — the
    /// collect half is the one TOOL-295's service takes.
    #[test]
    fn the_alias_plan_application_collects_what_the_boundary_would_log() {
        // A registry deliberately missing the commands the plan attaches
        // aliases to, plus an `Erase` whose own exact alias `e` collides with
        // D93's `e`→Delete row. One refusal per arm the helper has.
        let mut registry = Registry::new();
        for spec in [
            CommandSpec::new("Line"),
            CommandSpec::new("Delete"),
            CommandSpec::new("Erase").alias("e"),
        ] {
            registry.insert(spec).expect("fixture inserts");
        }

        let mut refusals = Vec::new();
        apply_alias_plan_and_reservations(&mut registry, &mut |refusal| {
            refusals.push(refusal);
        });

        let rendered: Vec<String> = refusals.iter().map(ToString::to_string).collect();
        assert_eq!(
            rendered,
            [
                // In `alias_plan`'s own order: the misses name the absent
                // command (the boundary's pre-move sentence, kept verbatim),
                // and the duplicate names what holds the token.
                "alias plan names `Polyline`, which is not registered",
                "alias plan names `Rectangle`, which is not registered",
                "alias plan names `Move`, which is not registered",
                "alias plan names `Copy`, which is not registered",
                "alias plan names `Offset`, which is not registered",
                "alias plan names `SelAll`, which is not registered",
                "alias plan names `Hide`, which is not registered",
                "alias plan names `Copy`, which is not registered",
                "alias plan names `CPlane`, which is not registered",
                "`e` already resolves to `Erase`",
            ],
            "every refusal the boundary would have logged, in plan order"
        );
        // ...and the kinds discriminate, so a policy never parses sentences.
        assert!(
            refusals[..9]
                .iter()
                .all(|r| matches!(r, BuildRefusal::PlanNamesUnregistered(_)))
                && matches!(&refusals[9], BuildRefusal::Alias(_)),
            "{refusals:?}"
        );
        // What did attach, attached: `l`→Line resolves, and the reserved
        // token resolves to nothing while blocking a claim on it.
        assert_eq!(resolves(&registry, "l"), "Line");
        assert_eq!(
            registry.resolve("x"),
            crate::command::registry::Resolution::Unknown,
            "the D25 reservation rides the same call"
        );
    }

    /// The boundary's own table — every command the app registers today —
    /// applies clean: zero policy callbacks. Asserted on the host, where
    /// `cargo test` reaches, so a *plan* regression (a new exact alias whose
    /// target was renamed, a duplicate the plan grew) fails here rather than
    /// as a browser console line at startup.
    #[test]
    fn the_alias_plan_application_is_silent_over_the_products_table() {
        let mut registry = Registry::new();
        let mut runner = ToolRunner::new();
        // The performed names the plan's Exact rows attach to; the tools are
        // registered by the boundary (the TOOL-50 seam) and reproduced here
        // from their own specs, exactly as the reachability gate's
        // `built_registry` does.
        for spec in [
            CommandSpec::new("ZoomExtents").alias("ze"),
            CommandSpec::new("Delete"),
            CommandSpec::new("Hide"),
            CommandSpec::new("Show"),
            CommandSpec::new("SelAll"),
            CommandSpec::new("SelNone"),
            CommandSpec::new("Undo").alias("u"),
            CommandSpec::new("Redo"),
            CommandSpec::new("Units"),
            CommandSpec::new("Section"),
            CommandSpec::new("Commands"),
        ] {
            registry.insert(spec).expect("performed spec");
        }
        runner.register::<Line>(&mut registry).expect("Line");
        runner
            .register::<Polyline>(&mut registry)
            .expect("Polyline");
        runner
            .register::<Rectangle>(&mut registry)
            .expect("Rectangle");
        runner.register::<Circle>(&mut registry).expect("Circle");
        runner.register::<BoxTool>(&mut registry).expect("BoxTool");
        runner
            .register::<ExtrudeCrv>(&mut registry)
            .expect("ExtrudeCrv");
        runner
            .register::<MoveTool>(&mut registry)
            .expect("MoveTool");
        runner
            .register::<CopyTool>(&mut registry)
            .expect("CopyTool");
        runner
            .register::<RotateTool>(&mut registry)
            .expect("RotateTool");
        runner
            .register::<CPlaneTool>(&mut registry)
            .expect("CPlaneTool");
        runner.register::<Offset>(&mut registry).expect("Offset");
        runner.register::<Drape>(&mut registry).expect("Drape");
        runner
            .register::<ContourLabelTool>(&mut registry)
            .expect("ContourLabelTool");
        runner
            .register::<WallTool>(&mut registry)
            .expect("WallTool");
        runner.register::<Door>(&mut registry).expect("Door");
        runner.register::<Window>(&mut registry).expect("Window");
        runner
            .register::<LevelTool>(&mut registry)
            .expect("LevelTool");
        runner
            .register::<Distance>(&mut registry)
            .expect("Distance");
        runner.register::<Trim>(&mut registry).expect("Trim");
        runner.register::<Extend>(&mut registry).expect("Extend");

        let mut refusals = Vec::new();
        apply_alias_plan_and_reservations(&mut registry, &mut |refusal| {
            refusals.push(refusal);
        });
        assert!(
            refusals.is_empty(),
            "the product's own table must apply clean: {refusals:?}"
        );
        assert_eq!(registry.len(), 31, "20 tools + 11 performed");
        assert_eq!(
            resolves(&registry, "ex"),
            "Extend",
            "TOOL-277's exact alias"
        );
        assert_eq!(resolves(&registry, "e"), "Delete", "D93");
        assert_eq!(resolves(&registry, "cp"), "Copy", "D92");
        assert_eq!(resolves(&registry, "cpl"), "CPlane", "D92");
    }

    /// What a token resolves to, as a name — the assertion form these tests
    /// report in.
    fn resolves(registry: &Registry, token: &str) -> String {
        match registry.resolve(token) {
            crate::command::registry::Resolution::Unique(id) => registry
                .get(id)
                .expect("id from this registry")
                .name()
                .to_owned(),
            other => panic!("`{token}` should resolve uniquely, got {other:?}"),
        }
    }

    #[test]
    fn a_line_typed_at_the_command_line_lands_in_the_document() {
        let mut bench = Bench::new();
        bench.input("Line");
        assert_eq!(bench.session.mode(), Mode::AwaitingPoint);
        bench.input("0,0,0");
        assert_eq!(bench.session.mode(), Mode::AwaitingPoint, "still asking");

        let outcome = bench.input("5,0,0");
        assert_eq!(outcome.commit, Some(Ok(Effect::Model)));
        assert_eq!(bench.session.mode(), Mode::Idle, "the command ended itself");
        assert!(!bench.runner.is_running());

        assert_eq!(
            bench.only_curve().points(),
            [DVec3::ZERO, DVec3::new(5.0, 0.0, 0.0)],
            "the points that were typed, resolved to world coordinates"
        );
        assert_eq!(bench.elements(), 0, "a curve is not an element");
    }

    /// The second point may be typed relative to the first — the session
    /// resolves it against `last_point`, which it set when it answered the first
    /// prompt. A tool that tracked its own "previous point" would answer this
    /// differently, which is why no tool does.
    #[test]
    fn the_second_point_may_be_relative_to_the_first() {
        let mut bench = Bench::new();
        bench.input("Line");
        bench.input("2,3,0");
        bench.input("r5,0,0");

        assert_eq!(
            bench.only_curve().points(),
            [DVec3::new(2.0, 3.0, 0.0), DVec3::new(7.0, 3.0, 0.0)]
        );
    }

    /// `TOOL-218`'s hand-off, end to end through the command line: a `Distance`
    /// run commits with `Effect::Nothing` — a query writes nothing an undo
    /// record could hold — and its answer rides [`Outcome::report`] out of the
    /// tool before the tool drops.
    ///
    /// Pinned here rather than only in `distance.rs` because the hand-off is
    /// the runner's half: the tool composes the sentence, and a runner that
    /// never read [`Tool::report`] would leave every query answering into the
    /// void with a fully green tool suite.
    #[test]
    fn a_distance_query_reports_through_the_outcome() {
        let mut bench = Bench::new();
        bench.input("Distance");
        bench.input("1,1,0");
        let outcome = bench.input("4,5,0");

        assert_eq!(outcome.commit, Some(Ok(Effect::Nothing)));
        assert_eq!(
            outcome.report.as_deref(),
            Some("Distance: 5 m, dx: 3 m, dy: 4 m, dz: 0 m")
        );
        assert_eq!(bench.session.mode(), Mode::Idle);
        assert!(
            !bench.history.can_undo(),
            "a query takes no record — there is nothing to undo"
        );
        assert_eq!(bench.curve_count(), 0);
        assert_eq!(bench.elements(), 0);

        // And a run Enter ends early has nothing to say: `report` is `None`,
        // not a stale answer from a run that never measured.
        let mut bench = Bench::new();
        bench.input("Distance");
        bench.input("1,1,0");
        let outcome = bench.input("");
        assert_eq!(outcome.commit, Some(Ok(Effect::Nothing)));
        assert_eq!(outcome.report, None);
    }

    /// Escape at *every* prompt of the command, not just the first: nothing is
    /// drawn, nothing is recorded, the tool is dropped, and the session is idle
    /// and ready for the next command.
    #[test]
    fn escape_cancels_cleanly_at_every_prompt() {
        for picks in 0..2 {
            let mut bench = Bench::new();
            bench.input("Line");
            for i in 0..picks {
                bench.input(&format!("{i},0,0"));
            }

            let outcome = bench.escape();
            assert!(
                matches!(outcome.reply, Reply::Cancelled(_)),
                "{picks} pick(s): {outcome:?}"
            );
            assert_eq!(outcome.commit, None, "{picks} pick(s)");
            assert_eq!(bench.curve_count(), 0, "{picks} pick(s)");
            assert!(!bench.runner.is_running(), "{picks} pick(s)");
            assert_eq!(bench.session.mode(), Mode::Idle, "{picks} pick(s)");
            assert!(!bench.history.can_undo(), "{picks} pick(s)");

            // And the session is usable afterwards: Enter repeats the cancelled
            // command, which is `1.1`'s behaviour, and the runner starts a fresh
            // tool for it rather than resuming the abandoned one.
            bench.input("");
            assert_eq!(bench.session.mode(), Mode::AwaitingPoint);
            bench.input("0,0,0");
            bench.input("1,0,0");
            assert_eq!(bench.curve_count(), 1, "{picks} pick(s)");
        }
    }

    /// **The limitation D48 stated, now lifted.** A drawn curve is model state
    /// since `3.5`, so drawing one takes exactly one record and Ctrl+Z removes
    /// the curve — the whole point of the promotion, asserted end to end
    /// through the command line rather than at the tool.
    ///
    /// Note what did *not* change to make this pass: the runner still records
    /// on [`Effect::Model`] and nothing else. `Line` reporting a different
    /// effect is the entire diff, which is the property `3.2` built for.
    #[test]
    fn a_drawn_curve_is_undoable() {
        let mut bench = Bench::new();
        bench.input("Line");
        bench.input("0,0,0");
        bench.input("5,0,0");

        assert!(bench.history.can_undo());
        assert_eq!(bench.history.undo_depth(), 1, "one command, one record");
        assert_eq!(bench.curve_count(), 1);

        bench.history.undo(&mut bench.state).expect("one record");
        assert_eq!(bench.curve_count(), 0, "the curve is gone");
        assert_eq!(bench.elements(), 0);
        assert_eq!(
            bench.state.topology.solids().len(),
            0,
            "and no orphan: a curve carries no topology to leak"
        );

        bench.history.redo(&mut bench.state).expect("one undo");
        assert_eq!(bench.curve_count(), 1, "and redo brings it back");
    }

    /// Two curves are two records, walked back one at a time — the ring is not
    /// collapsing a drawing session into a single step.
    #[test]
    fn each_drawn_curve_is_its_own_undo_step() {
        let mut bench = Bench::new();
        for start in 0..2 {
            bench.input("Line");
            bench.input(&format!("{start},0,0"));
            bench.input(&format!("{start},9,0"));
        }
        assert_eq!(bench.history.undo_depth(), 2);

        bench.history.undo(&mut bench.state).expect("second");
        assert_eq!(bench.curve_count(), 1);
        bench.history.undo(&mut bench.state).expect("first");
        assert_eq!(bench.curve_count(), 0);
    }

    #[test]
    fn a_model_change_takes_exactly_one_record_per_completed_command() {
        let mut bench = Bench::new();
        bench.input("Marker");
        let outcome = bench.input("1,1,1");

        assert_eq!(outcome.commit, Some(Ok(Effect::Model)));
        assert_eq!(bench.elements(), 1);
        assert_eq!(bench.history.undo_depth(), 1, "one command, one record");

        bench.history.undo(&mut bench.state).expect("one record");
        assert_eq!(bench.elements(), 0);
        assert!(bench.history.undo(&mut bench.state).is_err(), "and no more");
    }

    /// The record is taken **after** the change, which is the one thing `1.2`
    /// asks of a caller. Taken before, the ring's newest snapshot would be the
    /// document as it stood *before* the command, and the last command would
    /// never be undoable.
    #[test]
    fn the_record_is_the_document_the_command_left_behind() {
        let mut bench = Bench::new();
        bench.input("Marker");
        bench.input("1,1,1");

        assert_eq!(
            bench.history.current().document.element_count(),
            1,
            "the recorded snapshot must include the element the command created"
        );
    }

    /// A tool that asks nothing runs and finishes in one turn — and is still
    /// recorded, because the runner ends the command itself on `Step::Commit`.
    #[test]
    fn a_tool_that_asks_nothing_runs_in_one_turn() {
        let mut bench = Bench::new();
        let outcome = bench.input("Instant");

        assert_eq!(outcome.commit, Some(Ok(Effect::Model)));
        assert_eq!(bench.session.mode(), Mode::Idle);
        assert_eq!(bench.elements(), 1);
        assert_eq!(bench.history.undo_depth(), 1);
    }

    /// Enter at a prompt with no default ends the command *inside*
    /// `Session::handle`, so the runner learns about it from the reply rather
    /// than by calling `finish` itself. A second `finish` there would return
    /// `Noop` and this record would silently not be taken.
    #[test]
    fn a_command_the_session_ends_is_committed_and_recorded() {
        let mut bench = Bench::new();
        bench.input("EndlessMint");
        bench.input("1,0,0");
        bench.input("2,0,0");
        let outcome = bench.input("");

        assert!(matches!(outcome.reply, Reply::Completed(_)));
        assert_eq!(outcome.commit, Some(Ok(Effect::Model)));
        assert_eq!(bench.elements(), 1);
        assert_eq!(bench.history.undo_depth(), 1);
        assert_eq!(bench.history.current().document.element_count(), 1);
    }

    /// The whole of `Polyline` through the command line: it asks again after
    /// every pick, Enter ends it, and the curve is the corners that were typed.
    /// This is the real tool on the path `Endless` stood in for until `3.6`.
    #[test]
    fn a_polyline_typed_at_the_command_line_ends_on_enter() {
        let mut bench = Bench::new();
        bench.input("Polyline");
        for corner in ["0,0,0", "4,0,0", "4,3,0"] {
            let outcome = bench.input(corner);
            assert_eq!(outcome.commit, None, "{corner}: still asking");
            assert_eq!(bench.session.mode(), Mode::AwaitingPoint);
        }

        let outcome = bench.input("");
        assert!(matches!(outcome.reply, Reply::Completed(_)));
        assert_eq!(outcome.commit, Some(Ok(Effect::Model)));
        assert_eq!(bench.session.mode(), Mode::Idle);

        let curve = bench.only_curve();
        assert!(!curve.is_closed());
        assert_eq!(
            curve.points(),
            [
                DVec3::ZERO,
                DVec3::new(4.0, 0.0, 0.0),
                DVec3::new(4.0, 3.0, 0.0)
            ]
        );
        // The session-ended path takes its record too: a command Enter finished
        // is as undoable as one that asked to commit.
        assert_eq!(bench.history.undo_depth(), 1);
    }

    /// A keyword typed at a prompt reaches the tool in the prompt's canonical
    /// spelling, abbreviated the same way a command name is — the path no tool
    /// exercised before `3.6`, since every earlier prompt took a point or a
    /// number and nothing else.
    #[test]
    fn an_abbreviated_keyword_answers_the_prompt_and_ends_the_command() {
        let mut bench = Bench::new();
        bench.input("Polyline");
        for corner in ["0,0,0", "4,0,0", "4,3,0"] {
            bench.input(corner);
        }

        let outcome = bench.input("c");
        assert_eq!(
            outcome.reply,
            Reply::Answered(Answer::Keyword("Close".to_string()))
        );
        assert_eq!(outcome.commit, Some(Ok(Effect::Model)));
        assert_eq!(bench.session.mode(), Mode::Idle);

        let curve = bench.only_curve();
        assert!(curve.is_closed());
        assert_eq!(curve.points().len(), 3, "each corner stored once");
    }

    /// A keyword the prompt does not carry is refused by the session, and the
    /// refusal costs the tool nothing: `Close` is not offered until there are
    /// three corners.
    #[test]
    fn a_keyword_the_prompt_does_not_offer_is_refused_without_losing_a_pick() {
        let mut bench = Bench::new();
        bench.input("Polyline");
        bench.input("0,0,0");
        bench.input("4,0,0");

        let outcome = bench.input("Close");
        assert!(matches!(outcome.reply, Reply::Rejected(_)), "{outcome:?}");
        assert_eq!(bench.session.mode(), Mode::AwaitingPoint);
        assert!(bench.runner.is_running());

        bench.input("4,3,0");
        bench.input("");
        assert_eq!(bench.only_curve().points().len(), 3, "no pick was lost");
    }

    /// `Rectangle` and `Circle` end themselves, so the mode keyword and the
    /// picks after it are the whole command — two closed curves from six typed
    /// lines, and **one undo record each**.
    #[test]
    fn a_rectangle_and_a_circle_typed_at_the_command_line_draw_closed_curves() {
        let mut bench = Bench::new();
        bench.input("Rectangle");
        bench.input("0,0,0");
        let outcome = bench.input("5,4,0");
        assert_eq!(outcome.commit, Some(Ok(Effect::Model)));

        bench.input("Circle");
        bench.input("Three");
        bench.input("1,0,0");
        bench.input("0,1,0");
        let outcome = bench.input("-1,0,0");
        assert_eq!(outcome.commit, Some(Ok(Effect::Model)));
        assert_eq!(bench.session.mode(), Mode::Idle);

        let drawn = bench.drawn();
        assert_eq!(drawn.len(), 2);
        assert!(drawn.iter().all(|curve| curve.is_closed()));
        assert_eq!(drawn[0].points().len(), 4, "four corners");
        assert_eq!(bench.history.undo_depth(), 2, "two commands, two records");
    }

    /// A rectangle drawn as a curve is a profile the element-minting tool can
    /// consume: `Rectangle` then `ExtrudeCrv` is Rhino's two-step, and the
    /// volume is the one the picks describe. It is also the assertion that a
    /// closed ring stores each corner **once** — a repeated first corner would
    /// reach `extrude` as coincident corners and refuse.
    #[test]
    fn a_drawn_rectangle_extrudes_to_the_volume_its_picks_describe() {
        let mut bench = Bench::new();
        bench.input("Rectangle");
        bench.input("0,0,0");
        bench.input("5,4,0");

        // The curve lives in the document, and `ExtrudeCrv` reads the last one
        // drawn out of it. Since `3.5` that is the same place undo restores, so
        // the two commands are two records rather than one.
        bench.input("ExtrudeCrv");
        let outcome = bench.input("3");
        assert_eq!(outcome.commit, Some(Ok(Effect::Model)), "{outcome:?}");
        assert_eq!(bench.history.undo_depth(), 2, "two commands, two records");

        let (_, element) = bench.state.document.elements().next().expect("one element");
        let solid = element.solid().expect("geometry");
        let volume = bench.state.topology.solid_volume(solid).expect("a solid");
        assert!((volume - 60.0).abs() < 1.0e-9, "{volume} m3");

        // Undo walks the two commands back separately, and in order: the
        // element and its solid go first, leaving the curve that produced them
        // — which is what "one record per completed command" means once the
        // curve is a command's product too.
        bench.history.undo(&mut bench.state).expect("the extrusion");
        assert_eq!(bench.elements(), 0);
        assert_eq!(bench.state.topology.solids().len(), 0, "no orphan solid");
        assert_eq!(bench.curve_count(), 1, "the rectangle is still drawn");

        bench.history.undo(&mut bench.state).expect("the rectangle");
        assert_eq!(bench.curve_count(), 0);
    }

    /// `3.11`'s seam, end to end through the runner: the app's selection reaches
    /// the tool that starts, and the tool sweeps *that* curve rather than the
    /// newest one.
    ///
    /// The rule itself is `extrude_crv.rs`'s and tested there. What is pinned
    /// here is the wiring — [`ToolContext::selection`] handed over at
    /// [`ToolRunner::start`], before `begin` — because nothing else fails if the
    /// call is dropped: every tool's [`Tool::set_selection`] defaults to doing
    /// nothing, so a lost selection reads as "the user selected nothing" and the
    /// old wrong answer comes back silently.
    #[test]
    fn the_selection_reaches_the_tool_that_starts() {
        let mut bench = Bench::new();
        bench.input("Rectangle");
        bench.input("0,0,0");
        bench.input("5,4,0");
        let (wanted, _) = bench
            .state
            .document
            .curves()
            .last()
            .expect("the 5 x 4 rectangle");

        // A second, smaller rectangle drawn after it: the one `curves().last()`
        // would have taken.
        bench.input("Rectangle");
        bench.input("0,0,0");
        bench.input("1,1,0");

        bench.curves = vec![wanted];
        bench.input("ExtrudeCrv");
        let outcome = bench.input("3");
        assert_eq!(outcome.commit, Some(Ok(Effect::Model)), "{outcome:?}");

        let (_, element) = bench.state.document.elements().next().expect("one element");
        let solid = element.solid().expect("geometry");
        let volume = bench.state.topology.solid_volume(solid).expect("a solid");
        assert!(
            (volume - 60.0).abs() < 1.0e-9,
            "the selected 5 x 4 swept 3 m, not the 1 x 1 drawn after it: {volume} m3"
        );
    }

    /// The same seam, element half (`4.6`): a typed `Move` displaces the
    /// element the app had selected, and takes exactly one record for it.
    ///
    /// Pinned separately from the curve half above because
    /// [`Selection`] carries two slices and a hand-over could lose either one —
    /// and because this is the half nothing else would notice: `Move` with a
    /// dropped selection refuses with [`ToolError::NothingSelected`], which is
    /// logged rather than raised, so the user sees a command that quietly did
    /// nothing.
    #[test]
    fn the_object_selection_reaches_the_tool_that_starts() {
        let mut bench = Bench::new();
        bench.input("Box");
        bench.input("0,0,0");
        bench.input("4,3,0");
        bench.input("2");
        let (element, _) = bench
            .state
            .document
            .elements()
            .next()
            .expect("the box is an element");
        let volume = |bench: &Bench| {
            let (_, element) = bench.state.document.elements().next().expect("one element");
            let solid = element.solid().expect("geometry");
            bench.state.topology.solid_volume(solid).expect("a solid")
        };
        let before = volume(&bench);
        let records = bench.history.undo_depth();

        bench.elements = vec![element];
        bench.input("Move");
        bench.input("0,0,0");
        let outcome = bench.input("10,0,0");
        assert_eq!(outcome.commit, Some(Ok(Effect::Model)), "{outcome:?}");

        assert_eq!(bench.elements(), 1, "a move mints nothing");
        assert!(
            (volume(&bench) - before).abs() < 1.0e-9,
            "the same block, ten metres along x"
        );
        assert_eq!(
            bench.history.undo_depth(),
            records + 1,
            "one record for one completed command"
        );

        // And the same command with the selection dropped is the failure this
        // test exists to catch: it refuses instead of moving anything.
        bench.elements.clear();
        let outcome = bench.input("Move");
        assert_eq!(
            outcome.commit,
            Some(Err(ToolError::NothingSelected)),
            "with nothing selected the command refuses in the turn it starts"
        );
        assert_eq!(
            bench.session.mode(),
            Mode::Idle,
            "and leaves no mode behind"
        );
    }

    /// And the prompt says so, which is how the user knows before typing a
    /// distance. The wording lives in `extrude_crv.rs`; that it is *reached* is
    /// this module's, because `begin` runs after `set_selection` or the prompt
    /// names the wrong branch.
    #[test]
    fn the_prompt_reflects_the_selection_the_runner_handed_over() {
        let mut bench = Bench::new();
        bench.input("Rectangle");
        bench.input("0,0,0");
        bench.input("5,4,0");
        let (drawn, _) = bench.state.document.curves().last().expect("a curve");

        bench.input("ExtrudeCrv");
        assert_eq!(
            bench.session.prompt_state().message,
            "Extrusion distance for the last curve drawn"
        );
        bench.input("");

        bench.curves = vec![drawn];
        bench.input("ExtrudeCrv");
        assert_eq!(
            bench.session.prompt_state().message,
            "Extrusion distance for the selected curve"
        );
    }

    /// The same path with nothing collected: the command ends, the tool builds
    /// nothing, and no record is taken for a command that changed nothing.
    #[test]
    fn enter_before_a_line_is_finished_draws_nothing() {
        let mut bench = Bench::new();
        bench.input("Line");
        bench.input("0,0,0");
        let outcome = bench.input("");

        assert!(matches!(outcome.reply, Reply::Completed(_)));
        assert_eq!(outcome.commit, Some(Ok(Effect::Nothing)));
        assert_eq!(bench.curve_count(), 0);
        assert!(!bench.history.can_undo());
        assert!(!bench.runner.is_running());
    }

    #[test]
    fn a_degenerate_line_is_refused_and_nothing_is_stored() {
        let mut bench = Bench::new();
        bench.input("Line");
        bench.input("2,2,0");
        let outcome = bench.input("2,2,0");

        assert!(
            matches!(outcome.commit, Some(Err(ToolError::Curve(_)))),
            "{outcome:?}"
        );
        assert_eq!(bench.curve_count(), 0);
        assert!(
            !bench.history.can_undo(),
            "a refused command records nothing"
        );
        assert_eq!(bench.session.mode(), Mode::Idle);
    }

    /// A command with no tool registered is not this runner's to finish: it
    /// leaves the session running, which is what lets one session carry both
    /// tools and whatever else `1.3` and `3.4` register.
    #[test]
    fn a_command_with_no_tool_is_left_to_its_caller() {
        let mut bench = Bench::new();
        let outcome = bench.input("Stair");

        assert!(matches!(outcome.reply, Reply::Started(_)));
        assert_eq!(outcome.commit, None);
        assert!(!bench.runner.is_running());
        assert_eq!(bench.session.mode(), Mode::Running, "still the caller's");
        assert!(!bench.history.can_undo());
    }

    /// A refused input leaves the tool exactly where it was — the session's own
    /// rule, and the runner must not turn a rejection into a lost pick.
    #[test]
    fn a_refused_input_leaves_the_tool_where_it_was() {
        let mut bench = Bench::new();
        bench.input("Line");
        bench.input("0,0,0");

        let outcome = bench.input("sideways");
        assert!(matches!(outcome.reply, Reply::Rejected(_)));
        assert_eq!(outcome.commit, None);
        assert_eq!(bench.session.mode(), Mode::AwaitingPoint);
        assert!(bench.runner.is_running());

        bench.input("5,0,0");
        assert_eq!(
            bench.only_curve().points(),
            [DVec3::ZERO, DVec3::new(5.0, 0.0, 0.0)]
        );
    }

    /// Each run gets a fresh tool. A tool instance that outlived its run would
    /// carry the previous line's start point into the next command — invisible
    /// until the second `Line` of a session draws from the wrong place.
    #[test]
    fn each_run_starts_from_a_clean_tool() {
        let mut bench = Bench::new();
        for start in 0..2 {
            bench.input("Line");
            bench.input(&format!("{start},0,0"));
            bench.input(&format!("{start},9,0"));
        }

        let drawn: Vec<&[DVec3]> = bench.drawn().iter().map(|curve| curve.points()).collect();
        assert_eq!(
            drawn,
            vec![
                [DVec3::ZERO, DVec3::new(0.0, 9.0, 0.0)].as_slice(),
                [DVec3::new(1.0, 0.0, 0.0), DVec3::new(1.0, 9.0, 0.0)].as_slice(),
            ]
        );
    }

    /// The whole of `3.3` through the command line: a typed command, three
    /// typed answers, one element with real geometry, and one undo record. The
    /// browser is the only thing missing.
    #[test]
    fn a_box_typed_at_the_command_line_mints_one_undoable_element() {
        let mut bench = Bench::new();
        bench.input("Box");
        bench.input("0,0,0");
        bench.input("5,0.2,0");
        let outcome = bench.input("3");

        assert_eq!(outcome.commit, Some(Ok(Effect::Model)));
        assert_eq!(bench.session.mode(), Mode::Idle);
        assert_eq!(bench.elements(), 1);
        assert_eq!(bench.history.undo_depth(), 1, "one command, one record");

        let (_, element) = bench.state.document.elements().next().expect("one element");
        assert_eq!(element.class(), ElementClass::Wall, "5 m x 200 mm x 3 m");
        let solid = element.solid().expect("geometry");
        let volume = bench.state.topology.solid_volume(solid).expect("a solid");
        assert!((volume - 3.0).abs() < 1.0e-9, "{volume} m3");

        // And the undo restores the topology with the document: `1.2a` put both
        // in the ring precisely so a mint does not leak an unreferenced solid.
        bench.history.undo(&mut bench.state).expect("one record");
        assert_eq!(bench.elements(), 0);
        assert_eq!(bench.state.topology.solids().len(), 0);
    }

    /// An option typed mid-command reaches the tool. The runner used to ignore
    /// `OptionSet`, which is the seam `3.2` left and this closes.
    #[test]
    fn an_option_typed_mid_command_reaches_the_tool() {
        let mut bench = Bench::new();
        bench.input("Box");
        bench.input("0,0,0");
        let outcome = bench.input("Class=Column");

        assert!(
            matches!(&outcome.reply, Reply::OptionSet { key, .. } if key == "Class"),
            "{outcome:?}"
        );
        assert_eq!(outcome.commit, None, "an option answers no question");
        assert_eq!(
            bench.session.mode(),
            Mode::AwaitingPoint,
            "the prompt is untouched"
        );

        bench.input("5,4,0");
        bench.input("3");
        let (_, element) = bench.state.document.elements().next().expect("one element");
        assert_eq!(element.class(), ElementClass::Column);
    }

    /// An option abbreviates like every other name, and the tool receives the
    /// canonical spelling rather than what was typed.
    #[test]
    fn an_abbreviated_option_reaches_the_tool_canonically() {
        let mut bench = Bench::new();
        bench.input("Box");
        bench.input("C=Slab");
        bench.input("0,0,0");
        bench.input("5,4,0");
        bench.input("3");

        let (_, element) = bench.state.document.elements().next().expect("one element");
        assert_eq!(
            element.class(),
            ElementClass::Slab,
            "a 5x4x3 block, overridden"
        );
    }

    /// A refused option leaves the command exactly as it was — no lost pick, no
    /// half-set override.
    #[test]
    fn a_refused_option_leaves_the_command_alone() {
        let mut bench = Bench::new();
        bench.input("Box");
        bench.input("0,0,0");
        let outcome = bench.input("Colour=red");

        assert!(matches!(outcome.reply, Reply::Rejected(_)), "{outcome:?}");
        assert_eq!(bench.session.mode(), Mode::AwaitingPoint);
        bench.input("5,4,0");
        bench.input("3");
        assert_eq!(bench.elements(), 1);
    }

    /// An option that names nothing is refused **at commit**, with nothing
    /// minted: it is legal to type and only wrong once it has to resolve.
    #[test]
    fn an_option_naming_nothing_refuses_the_command_and_mints_nothing() {
        let mut bench = Bench::new();
        bench.input("Box");
        bench.input("Class=Balustrade");
        bench.input("0,0,0");
        bench.input("5,4,0");
        let outcome = bench.input("3");

        assert!(
            matches!(outcome.commit, Some(Err(ToolError::UnknownClass { .. }))),
            "{outcome:?}"
        );
        assert_eq!(bench.elements(), 0);
        assert_eq!(bench.state.topology.solids().len(), 0, "no orphan solid");
        assert!(
            !bench.history.can_undo(),
            "a refused command records nothing"
        );
        assert_eq!(bench.session.mode(), Mode::Idle);
    }

    /// `3.4`'s entry point: a point that never went through the parser drives
    /// the same command to the same result as typing it would.
    #[test]
    fn a_picked_point_answers_the_prompt_like_a_typed_one() {
        let mut bench = Bench::new();
        bench.input("Line");
        let outcome = bench.pick(0.0, 0.0, 0.0);

        assert_eq!(outcome.reply, Reply::Answered(Answer::Point(DVec3::ZERO)));
        assert_eq!(outcome.commit, None, "one more point to go");
        assert_eq!(bench.session.mode(), Mode::AwaitingPoint);

        let outcome = bench.pick(5.0, 0.0, 0.0);
        assert_eq!(outcome.commit, Some(Ok(Effect::Model)));
        assert_eq!(
            bench.only_curve().points(),
            [DVec3::ZERO, DVec3::new(5.0, 0.0, 0.0)]
        );
        assert_eq!(bench.session.mode(), Mode::Idle);
    }

    /// The reason `answer` exists rather than a `format!` and a re-parse: it
    /// sets `last_point`, so a typed relative coordinate after a click is
    /// relative to **the click**. Without that call this reads `r5,0,0` against
    /// the origin and draws the wrong line.
    #[test]
    fn a_picked_point_becomes_the_reference_a_relative_coordinate_uses() {
        let mut bench = Bench::new();
        bench.input("Line");
        bench.pick(2.0, 3.0, 0.0);
        bench.input("r5,0,0");

        assert_eq!(
            bench.only_curve().points(),
            [DVec3::new(2.0, 3.0, 0.0), DVec3::new(7.0, 3.0, 0.0)]
        );
    }

    /// A pick that completes a command is recorded exactly once, the same as a
    /// typed one: the entry point shares the commit path rather than copying it.
    #[test]
    fn a_command_finished_by_a_pick_takes_its_one_record() {
        let mut bench = Bench::new();
        bench.input("Marker");
        let outcome = bench.pick(1.0, 1.0, 1.0);

        assert_eq!(outcome.commit, Some(Ok(Effect::Model)));
        assert_eq!(bench.elements(), 1);
        assert_eq!(bench.history.undo_depth(), 1);
    }

    /// A pick with no command running is not a command starter. Deciding what a
    /// click on empty space means is the acquisition loop's, not the runner's.
    #[test]
    fn a_pick_with_nothing_running_does_nothing() {
        let mut bench = Bench::new();
        let outcome = bench.pick(1.0, 2.0, 3.0);

        assert_eq!(outcome.reply, Reply::Noop);
        assert_eq!(outcome.commit, None);
        assert_eq!(bench.session.mode(), Mode::Idle);
        assert!(!bench.runner.is_running());
    }

    /// Two mints take two feature ids, and undoing between them does not hand
    /// the second one the first's — the property that keeps two derivations from
    /// sharing a `PersistentName`.
    #[test]
    fn feature_ids_do_not_roll_back_with_undo() {
        let mut bench = Bench::new();
        bench.input("Box");
        bench.input("0,0,0");
        bench.input("5,4,0");
        bench.input("3");
        let after_first = bench.features.peek();
        assert!(after_first > 1, "one command spent one id");

        bench.history.undo(&mut bench.state).expect("one record");
        assert_eq!(
            bench.features.peek(),
            after_first,
            "undo restores the model, never the name issuer"
        );
    }

    /// **The `Effect::Context` path, end to end** (`5.1`): a `CPlane` command
    /// reaches the *session's* plane and nothing else. The runner is the only
    /// thing that calls `Session::set_cplane`, so this is where the seam is
    /// asserted rather than at the tool, which cannot see a session.
    #[test]
    fn a_cplane_command_sets_the_session_plane() {
        let mut bench = Bench::new();
        bench.input("CPlane");
        assert_eq!(bench.session.mode(), Mode::AwaitingKeyword);
        bench.input("Elevation");
        assert_eq!(bench.session.mode(), Mode::AwaitingNumber);

        let outcome = bench.input("3");
        assert_eq!(outcome.commit, Some(Ok(Effect::Context)));
        assert_eq!(bench.session.mode(), Mode::Idle, "the command ended itself");
        assert_eq!(bench.session.cplane().origin(), DVec3::new(0.0, 0.0, 3.0));
    }

    /// D38's rule, asserted where a user would feel it: setting a plane costs no
    /// undo record, and the Ctrl+Z after it reaches the line drawn *before* it
    /// rather than the plane change.
    #[test]
    fn a_cplane_command_takes_no_undo_record() {
        let mut bench = Bench::new();
        bench.input("Line");
        bench.input("0,0,0");
        bench.input("5,0,0");
        assert_eq!(bench.history.undo_depth(), 1);

        bench.input("CPlane");
        bench.input("Elevation");
        bench.input("3");
        assert_eq!(
            bench.history.undo_depth(),
            1,
            "the plane is not in the ring (D38)"
        );

        bench.history.undo(&mut bench.state).expect("the line");
        assert_eq!(bench.curve_count(), 0, "one Ctrl+Z reaches the line");
        assert_eq!(
            bench.session.cplane().origin(),
            DVec3::new(0.0, 0.0, 3.0),
            "and leaves the plane where the command put it"
        );
    }

    /// Escape mid-command changes nothing, the plane included: a cancelled
    /// `CPlane` is a cancelled command like any other.
    #[test]
    fn escape_leaves_the_plane_alone() {
        let mut bench = Bench::new();
        bench.input("CPlane");
        bench.input("Elevation");
        let outcome = bench.escape();

        assert!(matches!(outcome.reply, Reply::Cancelled(_)));
        assert_eq!(bench.session.cplane(), &CPlane::world());
    }

    /// **What the whole row is for**: once a tilted plane is set, a typed
    /// coordinate is read in it and the geometry lands on it — with no edit to
    /// `Line`, to the parser or to the acquisition loop, which is the property
    /// the CPlane was already read by everything for.
    #[test]
    fn drawing_after_a_cplane_command_lands_on_that_plane() {
        let mut bench = Bench::new();
        bench.input("CPlane");
        bench.input("ThreePoint");
        bench.input("0,0,0");
        bench.input("1,0,0");
        // A point off the world XY plane, so the frame stands up: X stays world
        // X, Y becomes world Z, and the normal is -Y.
        bench.input("0,0,1");
        let plane = *bench.session.cplane();
        assert_eq!(plane.z_axis(), DVec3::NEG_Y);

        bench.input("Line");
        bench.input("0,0");
        bench.input("2,3");

        let points = bench.only_curve().points().to_vec();
        assert_eq!(points, [DVec3::ZERO, DVec3::new(2.0, 0.0, 3.0)]);
        for point in points {
            assert!(
                plane.contains_point(point, bench.state.document.tolerance()),
                "{point} is off the plane it was drawn on"
            );
        }
    }

    /// A plane the tool refused never reaches the session, and the refusal is
    /// the sentence the app shows — `2.15`'s channel, carrying `5.1`'s
    /// measurement.
    #[test]
    fn a_refused_cplane_leaves_the_session_plane_untouched() {
        let mut bench = Bench::new();
        bench.input("CPlane");
        bench.input("ThreePoint");
        bench.input("0,0,0");
        bench.input("1,0,0");
        let outcome = bench.input("2,0,0");

        assert_eq!(
            outcome.commit,
            Some(Err(ToolError::NoFrameThrough { deviation: 0.0 })),
            "three points on one line span no plane"
        );

        assert_eq!(bench.session.cplane(), &CPlane::world());
        assert_eq!(bench.session.mode(), Mode::Idle, "the command is over");
    }

    // -- host wiring: driving the coroutine from a document (`TOOL-290`) -----

    /// A millimetre, georeferenced document — the state a real site file is in,
    /// and the one where both wired facts change the answer.
    fn site_state() -> Snapshot {
        let mut state = Snapshot::default();
        state
            .document
            .set_display_unit(crate::model::Unit::Millimetre);
        state.document.set_georef(Some(
            crate::model::MapConversion::with_rotation(
                crate::model::ProjectedCrs::from_epsg(25832),
                512_345.678,
                6_179_876.543,
                42.5,
                0.3,
                0.999_6,
            )
            .expect("a realistic georeference"),
        ));
        state
    }

    /// **What the row is for**: a driver that constructs its session with
    /// `Session::from_document` and never pushes a document fact again lands
    /// typed geometry at the same world coordinates the seat lands it at.
    ///
    /// Asserted as an equality between two wirings over one document rather
    /// than against literals alone, because the literal is the easy half: the
    /// property a script runner needs is that *the seat's answer* is the one it
    /// gets, so a future change to how the unit is read fails here whichever
    /// side it changes.
    #[test]
    fn a_session_wired_from_the_document_draws_what_the_seat_draws() {
        let script = ["Line", "w0,0,0", "w3500,0,0"];

        let mut driver = Bench::wired_over(site_state());
        for line in script {
            driver.input(line);
        }

        let mut seat = Bench::seated_over(site_state());
        for line in script {
            seat.seat_input(line);
        }

        assert_eq!(
            driver.only_curve().points(),
            seat.only_curve().points(),
            "the headless wiring must resolve exactly as the seat's per-event push"
        );
        assert_eq!(
            driver.only_curve().points(),
            [DVec3::ZERO, DVec3::new(3.5, 0.0, 0.0)],
            "3500 in a millimetre document is 3.5 m"
        );
    }

    /// The hole this constructor closes, pinned as a *test* so it cannot come
    /// back silently: the same script over a bare `Session::new` writes
    /// geometry a thousand times too big, with no refusal at any layer — the
    /// mis-scale the kernel referee named. `Bench::new` is that bare wiring
    /// (`Session::new`, nothing pushed), which is why this reads as an
    /// inequality against the seat's answer above.
    #[test]
    fn a_bare_session_over_a_millimetre_document_mis_scales_by_the_unit() {
        let mut bare = Bench::new();
        bare.state = site_state();
        for line in ["Line", "w0,0,0", "w3500,0,0"] {
            bare.input(line);
        }

        assert_eq!(
            bare.only_curve().points(),
            [DVec3::ZERO, DVec3::new(3500.0, 0.0, 0.0)],
            "unwired, 3500 mm is read as 3500 m: three orders of magnitude, silently"
        );
    }

    /// The georeference leg of the same wiring: a survey coordinate typed at a
    /// point prompt resolves through the *document's* conversion, and the same
    /// line over an unwired session is refused rather than resolved against an
    /// identity — which would write coordinates no survey agreed to.
    #[test]
    fn a_wired_session_resolves_a_survey_point_and_a_bare_one_refuses_it() {
        let state = site_state();
        let expected = state
            .document
            .georef()
            .expect("the fixture's conversion")
            .model_from_map(DVec3::new(512_400.0, 6_179_900.0, 45.0));

        let mut driver = Bench::wired_over(state);
        driver.input("Line");
        driver.input("m512400,6179900,45");
        driver.input("m512410,6179900,45");
        let start = driver.only_curve().points()[0];
        assert!(
            (start - expected).length() <= 1e-9,
            "{start} is not the model point the georeference states"
        );

        let mut bare = Bench::new();
        bare.state = site_state();
        bare.input("Line");
        let refused = bare.input("m512400,6179900,45");
        assert_eq!(
            refused.reply,
            Reply::Rejected(crate::command::session::SessionError::MapWithoutGeoref),
            "an unwired session has no conversion, and says so"
        );
        assert_eq!(bare.curve_count(), 0);
    }

    /// The third leg, and the reason `from_document` does **not** read it off
    /// the document: the *active* plane is session state (D38), so what a
    /// document offers is a frame by **name** — a level or a stored frame — and
    /// a driver that means to replay a script on one resolves it and says so.
    /// Once it has, typed coordinates land on that plane through the same path
    /// a `CPlane` command's do.
    #[test]
    fn a_driver_may_start_on_a_frame_the_document_names() {
        let mut state = Snapshot::default();
        state
            .document
            .add_level(crate::model::Level::new("Level 2", 3.0).expect("a finite elevation"));
        let mut bench = Bench::wired_over(state);

        let frame = bench
            .state
            .document
            .frame_named("Level 2")
            .expect("the level just added");
        bench.session.set_cplane(frame);

        bench.input("Line");
        bench.input("0,0");
        bench.input("2,3");
        assert_eq!(
            bench.only_curve().points(),
            [DVec3::new(0.0, 0.0, 3.0), DVec3::new(2.0, 3.0, 3.0)],
            "a script on Level 2 draws at Level 2's elevation"
        );
    }

    /// Two runs of a model tool are two records, and undo walks back through
    /// both — the ring is not being reset or truncated by anything the runner
    /// does between commands.
    #[test]
    fn consecutive_commands_stack_their_records() {
        let mut bench = Bench::new();
        for _ in 0..2 {
            bench.input("Instant");
        }

        assert_eq!(bench.elements(), 2);
        assert_eq!(bench.history.undo_depth(), 2);
        bench.history.undo(&mut bench.state).expect("second");
        assert_eq!(bench.elements(), 1);
        bench.history.undo(&mut bench.state).expect("first");
        assert_eq!(bench.elements(), 0);
    }
}
