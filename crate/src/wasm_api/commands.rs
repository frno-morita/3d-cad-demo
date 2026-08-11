//! The command line, the registry behind it, and the commands the app performs
//! itself.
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
//! **The registry and the performed commands are one file on purpose**
//! (`TOOL-64`). [`command_registry`] is the only place a name becomes
//! reachable, and [`App::perform`] is the only place a performed name becomes
//! behaviour; a name registered in one file and matched in another is a command
//! the user can start and the app cannot answer, which is the failure the
//! `const` names below already exist to prevent.

use std::collections::BTreeSet;

use wasm_bindgen::prelude::*;

use crate::command::history::{History, HistoryError};
use crate::command::registry::{CommandId, CommandSpec, Registry};
use crate::command::session::{Answer, CommandEvent, Expect, Prompt, Reply};
use crate::command::tools::{
    BoxTool, Circle, Effect, ExtrudeCrv, Line, Outcome, Polyline, Rectangle, ToolContext,
    ToolRunner,
};
use crate::kernel::topo::SolidId;
use crate::model::{Document, ElementId, Unit};
use crate::scene::ObjectId;

use super::app::{App, Aurora};
use super::mirrors::{PromptKey, PromptState};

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
pub(super) fn command_registry() -> (Registry, ToolRunner) {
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

/// Which way along the undo ring one step is taken.
///
/// **One parameter rather than two near-identical methods.** Undo and redo
/// differ in exactly one line — which [`History`] call is made — and agree on
/// everything around it: the same refusal while a command is running, the same
/// invalidation of both mesh caches, the same re-adoption of the document. Two
/// copies of that sequence would drift the first time either grows a step, and
/// the half that drifted would be the one nobody tested.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rewind {
    /// Back one record, towards the oldest state the ring retains.
    Undo,
    /// Forward one record, towards the newest state that was undone.
    Redo,
}

impl App {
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
    pub(super) fn dispatch(&mut self, event: CommandEvent) -> Option<String> {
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
    pub(super) fn answer(&mut self, answer: &Answer) {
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
    pub(super) fn settle(&mut self, outcome: Outcome) -> Option<String> {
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
    pub(super) fn rewind(&mut self, direction: Rewind) -> Result<(), String> {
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
    pub(super) fn refuse_while_running(&self) -> Result<(), String> {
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
    pub(super) fn rebase_history(&mut self) {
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
    pub(super) fn perform(&mut self, id: CommandId) -> Option<String> {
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
    pub(super) fn delete_selection(&mut self) -> Option<String> {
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
    pub(super) fn hide_selection(&mut self) -> Option<String> {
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
    pub(super) fn show_hidden(&mut self) -> Option<String> {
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
    pub(super) fn ask_display_unit(&mut self) -> Option<String> {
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
    pub(super) fn apply_display_unit(&mut self, keyword: &str) -> Option<String> {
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
    pub(super) fn select_all(&mut self) -> Option<String> {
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
}

#[wasm_bindgen]
impl Aurora {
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
}
