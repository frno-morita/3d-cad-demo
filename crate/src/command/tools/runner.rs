//! The loop that drives a [`Tool`] from the session's replies, written once so
//! that no tool has to remember the undo rule. Task `3.2`.
//!
//! Everything modal stays in `1.1`'s [`Session`]; everything undoable stays in
//! `1.2`'s [`History`]. This module is the seam between them, and it is where
//! Rhino's "one undo record per completed command" becomes structural rather
//! than a convention each of Phase 3's six tools re-implements.

use super::curve::CurveStore;
use super::{Effect, Step, Tool, ToolError, Workspace};
use crate::command::history::History;
use crate::command::history::Snapshot;
use crate::command::registry::{CommandId, Registry, RegistryError};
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

/// Drives the registered tools, and owns the session-scoped drawing context they
/// write to.
///
/// ```
/// use aurora::command::history::{History, Snapshot};
/// use aurora::command::registry::Registry;
/// use aurora::command::session::{CommandEvent, Mode, Session};
/// use aurora::command::tools::{Line, ToolContext, ToolRunner};
///
/// let mut registry = Registry::new();
/// let mut runner = ToolRunner::new();
/// runner.register::<Line>(&mut registry).expect("Line is the only command");
///
/// let mut session = Session::new(registry);
/// let mut state = Snapshot::default();
/// let mut history = History::new(&state);
///
/// for input in ["Line", "0,0,0", "5,0,0"] {
///     let mut ctx = ToolContext {
///         session: &mut session,
///         state: &mut state,
///         history: &mut history,
///     };
///     runner.handle(CommandEvent::Input(input.to_string()), &mut ctx);
/// }
///
/// let (_, curve) = runner.curves().iter().next().expect("one drawn curve");
/// assert_eq!(curve.points().len(), 2);
/// assert_eq!(session.mode(), Mode::Idle, "the command is over");
/// // D48: a drawn curve is drawing context, not model state, so there is
/// // nothing in the ring to undo.
/// assert!(!history.can_undo());
/// ```
#[derive(Debug, Default)]
pub struct ToolRunner {
    tools: Vec<Registered>,
    active: Option<Box<dyn Tool>>,
    curves: CurveStore,
}

impl ToolRunner {
    /// A runner with no tools registered.
    pub const fn new() -> Self {
        Self {
            tools: Vec::new(),
            active: None,
            curves: CurveStore::new(),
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

    /// The curves drawn this session. Not undoable — see
    /// [`Effect`](super::Effect) and the [`curve`](super::curve) module docs.
    pub const fn curves(&self) -> &CurveStore {
        &self.curves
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
    /// | `OptionSet` | ignored — the seam described in the module docs |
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
            Reply::Noop | Reply::OptionSet { .. } | Reply::Rejected(_) => None,
        };
        Outcome { reply, commit }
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
            curves: &mut self.curves,
            tol,
        });
        let reply = ended.cloned().unwrap_or_else(|| ctx.session.finish());
        if matches!(result, Ok(Effect::Model)) {
            ctx.history.record(&reply, ctx.state);
        }
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::registry::CommandSpec;
    use crate::command::session::{Key, Mode, Prompt};
    use crate::command::tools::line::Line;
    use crate::model::ElementClass;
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

    /// A tool that never asks to commit, so only Enter can end it — `Polyline`'s
    /// shape, and the path on which the session finishes itself before the
    /// runner sees the reply.
    #[derive(Debug, Default)]
    struct Endless {
        points: Vec<DVec3>,
    }

    impl Tool for Endless {
        fn spec() -> CommandSpec {
            CommandSpec::new("Endless")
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
    }

    impl Bench {
        /// Every tool registered, plus one command with no tool behind it.
        fn new() -> Self {
            let mut registry = Registry::new();
            let mut runner = ToolRunner::new();
            runner.register::<Line>(&mut registry).expect("Line");
            runner.register::<Instant>(&mut registry).expect("Instant");
            runner.register::<Marker>(&mut registry).expect("Marker");
            runner.register::<Endless>(&mut registry).expect("Endless");
            registry
                .insert(CommandSpec::new("Wall"))
                .expect("a command with no tool");
            let state = Snapshot::default();
            let history = History::new(&state);
            Self {
                runner,
                session: Session::new(registry),
                state,
                history,
            }
        }

        fn event(&mut self, event: CommandEvent) -> Outcome {
            let mut ctx = ToolContext {
                session: &mut self.session,
                state: &mut self.state,
                history: &mut self.history,
            };
            self.runner.handle(event, &mut ctx)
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
    }

    #[test]
    fn a_line_typed_at_the_command_line_lands_in_the_store() {
        let mut bench = Bench::new();
        bench.input("Line");
        assert_eq!(bench.session.mode(), Mode::AwaitingPoint);
        bench.input("0,0,0");
        assert_eq!(bench.session.mode(), Mode::AwaitingPoint, "still asking");

        let outcome = bench.input("5,0,0");
        assert_eq!(outcome.commit, Some(Ok(Effect::Context)));
        assert_eq!(bench.session.mode(), Mode::Idle, "the command ended itself");
        assert!(!bench.runner.is_running());

        let (_, curve) = bench.runner.curves().iter().next().expect("one curve");
        assert_eq!(
            curve.points(),
            [DVec3::ZERO, DVec3::new(5.0, 0.0, 0.0)],
            "the points that were typed, resolved to world coordinates"
        );
        assert_eq!(bench.runner.curves().len(), 1);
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

        let (_, curve) = bench.runner.curves().iter().next().expect("one curve");
        assert_eq!(
            curve.points(),
            [DVec3::new(2.0, 3.0, 0.0), DVec3::new(7.0, 3.0, 0.0)]
        );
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
            assert!(bench.runner.curves().is_empty(), "{picks} pick(s)");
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
            assert_eq!(bench.runner.curves().len(), 1, "{picks} pick(s)");
        }
    }

    /// A drawn curve is not model state, so it takes no undo record. D48 — and
    /// this is the assertion that goes red if a later change puts curves in the
    /// `Snapshot` without also making `Line` report `Effect::Model`.
    #[test]
    fn a_drawn_curve_takes_no_undo_record() {
        let mut bench = Bench::new();
        bench.input("Line");
        bench.input("0,0,0");
        bench.input("5,0,0");

        assert!(!bench.history.can_undo());
        assert_eq!(bench.history.undo_depth(), 0);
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
        bench.input("Endless");
        bench.input("1,0,0");
        bench.input("2,0,0");
        let outcome = bench.input("");

        assert!(matches!(outcome.reply, Reply::Completed(_)));
        assert_eq!(outcome.commit, Some(Ok(Effect::Model)));
        assert_eq!(bench.elements(), 1);
        assert_eq!(bench.history.undo_depth(), 1);
        assert_eq!(bench.history.current().document.element_count(), 1);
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
        assert!(bench.runner.curves().is_empty());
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
        assert!(bench.runner.curves().is_empty());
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
        let outcome = bench.input("Wall");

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
        let (_, curve) = bench.runner.curves().iter().next().expect("one curve");
        assert_eq!(curve.points(), [DVec3::ZERO, DVec3::new(5.0, 0.0, 0.0)]);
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

        let drawn: Vec<&[DVec3]> = bench
            .runner
            .curves()
            .iter()
            .map(|(_, curve)| curve.points())
            .collect();
        assert_eq!(
            drawn,
            vec![
                [DVec3::ZERO, DVec3::new(0.0, 9.0, 0.0)].as_slice(),
                [DVec3::new(1.0, 0.0, 0.0), DVec3::new(1.0, 9.0, 0.0)].as_slice(),
            ]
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
