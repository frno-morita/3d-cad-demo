//! Modal command state machine (`Idle | AwaitingPoint | AwaitingNumber | ...`)
//! driven by `CommandEvent` and emitting `PromptState`. Owned by task `1.1`.
//!
//! [`super::parser`] answers "what shape did the user type?" and refuses four
//! resolutions on purpose. This module performs all four, because it is the
//! layer that holds the state each one needs:
//!
//! - **Relative points** resolve against [`Session::last_point`].
//! - **CPlane points** resolve through the active [`CPlane`].
//! - **Abbreviated option keys** resolve against the running command's option
//!   list, via [`super::registry::Registry::resolve_option`].
//! - **Unsuffixed lengths** resolve against [`Session::display_unit`] (`1.7`):
//!   `3500` under a millimetre document is 3.5 m, while `3500mm` is *already*
//!   3.5 m and must not be scaled again. Which is which is the parser's
//!   [`Length`] tag; the unit is [`Session::set_display_unit`]'s, **told** to
//!   this module rather than read from a `Document` it deliberately does not
//!   hold — see "The session does not run commands" below.
//!
//! ## The session does not run commands
//!
//! `CommandSpec` is data only — no execution closure — so a command's *behaviour*
//! is not reachable from here, and this module deliberately does not invent a
//! place to put it. Instead the session is a coroutine driven from outside:
//!
//! ```text
//! handle(Input("Line"))  -> Started(id)      caller: ask(Prompt::point("Start"))
//! handle(Input("0,0"))   -> Answered(Point)  caller: ask(Prompt::point("End"))
//! handle(Input("r5,0"))  -> Answered(Point)  caller: finish()
//! ```
//!
//! The caller — the Phase 3 tools in `command/tools/`, and `wasm_api` above them
//! — owns the geometry and the `Document`; the session owns modality, input
//! resolution and the prompt text. That split is what lets every rule below be
//! tested with no `Document`, no renderer and no browser.
//!
//! A command that asks nothing (`SelAll`) is legal: it runs, sits in
//! [`Mode::Running`], and the caller calls [`Session::finish`] in the same turn.
//!
//! ## Pull, not push
//!
//! [`Session::prompt_state`] returns a fresh [`PromptState`] snapshot; nothing is
//! pushed at the UI. Rust has no channel into JS (**D1**), and the widget
//! re-reads after every input anyway.
//!
//! `PromptState` carries only `String`, `Vec<String>`, `Option<String>` and a
//! C-like enum, so the `wasm_bindgen` mirror in `wasm_api.rs` is a field-by-field
//! copy. The mirror has to exist because `wasm-bindgen` is target-gated and this
//! module is pure (invariant 1) — do not reach for `serde` to avoid it.
//!
//! ## What is refused now and reserved for later
//!
//! Per **D12**, accepting an input later is backwards-compatible while removing
//! one is not, so each of these errors rather than guessing:
//!
//! - **An angle with no distance** (`<45`). The parser calls this a valid partial
//!   input, and it is — angle locked, length dragged — but the length comes from
//!   a cursor this layer cannot see. Phase 3's direction lock is where it starts
//!   meaning something.
//! - **A bare number at a point prompt.** Same reason: it is a length along a
//!   locked direction, and there is no direction yet.
//! - **A command name typed while another command is running.** Rhino nests
//!   commands; doing that needs a session stack, and a stack that has to
//!   unwind correctly is not something to bolt on beside an untested one.

use super::parser::{self, Angle, Frame, Length, Origin, ParseError, ParsedInput};
use super::registry::{CommandId, Match, Registry, Resolution};
use crate::cplane::CPlane;
use crate::model::unit::Unit;
use glam::DVec3;
use std::fmt;

/// What the session is waiting for. The UI renders one hint per variant.
///
/// This is the observable state of the machine, and it is derived rather than
/// stored: it is a function of whether a command is active and what its current
/// prompt accepts, so it cannot fall out of step with either.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Mode {
    /// No command is running. Input is read as a command name; Enter repeats the
    /// last command.
    #[default]
    Idle,
    /// A command is running but has not asked anything: either the caller has
    /// not called [`Session::ask`] yet this turn, or the command needs no input
    /// at all.
    Running,
    /// A point is expected.
    AwaitingPoint,
    /// A bare number — a distance, a radius, a count — is expected.
    AwaitingNumber,
    /// One of the prompt's keywords is expected.
    AwaitingKeyword,
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Self::Idle => "idle",
            Self::Running => "running",
            Self::AwaitingPoint => "a point",
            Self::AwaitingNumber => "a number",
            Self::AwaitingKeyword => "a keyword",
        };
        f.write_str(name)
    }
}

/// What one [`Prompt`] accepts, besides its keywords.
///
/// Kept separate from [`Mode`] even though the mapping is currently one to one:
/// `Mode` includes states no prompt can be in (`Idle`, `Running`), and a future
/// `Expect` — a point with a locked direction, which also takes a bare number —
/// lands on an existing mode rather than adding one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Expect {
    /// A point, in any frame or origin the parser recognises.
    Point,
    /// A bare number, read as a **length**: an unsuffixed answer is in the
    /// document's display unit, so `3500` under a millimetre document answers
    /// 3.5 (`1.7`).
    ///
    /// **A length, not "a number", and that is a decision** (`1.7`'s brief asks
    /// for it). Every prompt in the crate that asks for one asks for a length —
    /// `Height` (`boxes.rs`), `Radius` and `Diameter` (`circle.rs`), the
    /// extrusion distance (`extrude_crv.rs`) — so scaling them is right for
    /// every producer that exists, and *not* scaling them is the 1000x trap the
    /// `1.6`/`1.7` family exists to close.
    ///
    /// A count (`Number of copies`, an array's divisions) is a different
    /// question and arrives as a **new variant** rather than by relaxing this
    /// one, which is the additive change (**D12**): a new `Expect` is an
    /// in-crate compile error at [`Expect::mode`] and at the resolution match in
    /// [`Session::input_active`], so whoever adds it is asked where it stands on
    /// unit scaling. Widening this variant to mean "either" would instead make
    /// every existing length prompt silently ambiguous. Nothing asks for a count
    /// today, so nothing is built for one today.
    Number,
    /// Keywords only.
    Keyword,
}

impl Expect {
    /// The mode a prompt expecting this puts the session in.
    pub const fn mode(self) -> Mode {
        match self {
            Self::Point => Mode::AwaitingPoint,
            Self::Number => Mode::AwaitingNumber,
            Self::Keyword => Mode::AwaitingKeyword,
        }
    }
}

/// One question a command asks: the text to show, what answer it takes, and the
/// keywords that are also accepted.
///
/// Built by chaining, like `CommandSpec`, so a later field cannot break existing
/// construction sites:
///
/// ```
/// use aurora::command::session::Prompt;
/// let prompt = Prompt::point("Next point of line")
///     .keyword("Close")
///     .keyword("Undo")
///     .default_to("Close");
/// assert_eq!(prompt.keywords(), ["Close", "Undo"]);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prompt {
    message: String,
    expect: Expect,
    keywords: Vec<String>,
    default_keyword: Option<String>,
}

impl Prompt {
    /// A prompt expecting `expect`.
    pub fn new(message: impl Into<String>, expect: Expect) -> Self {
        Self {
            message: message.into(),
            expect,
            keywords: Vec::new(),
            default_keyword: None,
        }
    }

    /// A prompt expecting a point.
    pub fn point(message: impl Into<String>) -> Self {
        Self::new(message, Expect::Point)
    }

    /// A prompt expecting a bare number.
    pub fn number(message: impl Into<String>) -> Self {
        Self::new(message, Expect::Number)
    }

    /// Add an accepted keyword. Declaration order is preserved and is the order
    /// the prompt renders its chips in, matching `CommandSpec::option`.
    #[must_use]
    pub fn keyword(mut self, keyword: impl Into<String>) -> Self {
        self.keywords.push(keyword.into());
        self
    }

    /// Make `keyword` the answer Enter gives. Registers it as a keyword too if it
    /// is not one already — a default the user cannot also type would be a
    /// keyword the chip row could not show.
    #[must_use]
    pub fn default_to(mut self, keyword: impl Into<String>) -> Self {
        let keyword = keyword.into();
        if !self
            .keywords
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(&keyword))
        {
            self.keywords.push(keyword.clone());
        }
        self.default_keyword = Some(keyword);
        self
    }

    /// The text to show.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// What this prompt accepts besides its keywords.
    pub const fn expect(&self) -> Expect {
        self.expect
    }

    /// Accepted keywords, in declaration order.
    pub fn keywords(&self) -> &[String] {
        &self.keywords
    }

    /// The keyword Enter answers with, if any.
    pub fn default_keyword(&self) -> Option<&str> {
        self.default_keyword.as_deref()
    }
}

/// An answer to a [`Prompt`], fully resolved.
#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    /// A point in **world** coordinates, f64 metres. Frame, origin and the
    /// display unit are already applied, so the caller never sees `Frame`,
    /// `Origin` or [`Length`] — that is the whole point of routing input
    /// through here.
    Point(DVec3),
    /// A bare number in **metres**, whether it was typed with a unit suffix or
    /// read in the document's display unit (`1.7`). See [`Expect::Number`] for
    /// why every such answer is a length.
    Number(f64),
    /// A keyword, in the prompt's canonical spelling rather than as typed.
    Keyword(String),
}

/// A key the prompt reacts to that is not a submitted line.
///
/// Only `Escape` today. Tab-completion and ArrowUp line history are UI affordances
/// over [`PromptState`] and would need candidate lists this enum does not carry;
/// adding a variant later is an in-crate compile error at every match site, which
/// is exactly the reminder we want.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// Cancel the running command, or clear the message when idle.
    Escape,
}

/// Something the user did at the prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandEvent {
    /// A submitted line, exactly as typed. One submission is one input — the
    /// parser never splits on whitespace — so an empty string is Enter.
    Input(String),
    /// A key press.
    Key(Key),
}

/// What [`Session::handle`] did with an event, and what the caller must do next.
///
/// Not `#[non_exhaustive]`, for the reason `ParsedInput` is not: everything
/// downstream is in this crate, so an exhaustive `match` is the feature.
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    /// Nothing to act on. The message or candidate list may have changed.
    Noop,
    /// A command started. The caller should [`Session::ask`] its first prompt, or
    /// [`Session::finish`] it if it needs no input.
    Started(CommandId),
    /// The pending prompt was answered and consumed. The caller should `ask` the
    /// next one or `finish`.
    Answered(Answer),
    /// An `Option=value` was recorded on the running command. The pending prompt
    /// is untouched — setting an option does not answer a question.
    OptionSet {
        /// The option's canonical name, not the abbreviation typed.
        key: String,
        /// The value as typed, quotes stripped. `None` for a bare `Key=`.
        value: Option<String>,
    },
    /// Escape cancelled the running command. The caller must discard whatever it
    /// had collected; the session keeps it as the last command, so Enter repeats
    /// it, which is Rhino's behaviour.
    Cancelled(CommandId),
    /// The command ended: Enter at a prompt with no default. The session is
    /// [`Mode::Idle`] again.
    Completed(CommandId),
    /// The input was refused. The same error is in
    /// [`PromptState::error`] as text, and the mode is unchanged — a bad input
    /// must never lose the prompt the user was answering.
    Rejected(SessionError),
}

/// Why an input was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionError {
    /// It did not lex. Carried through rather than restated, so the prompt can
    /// say which field was wrong.
    Parse(ParseError),
    /// Nothing in the registry answers to this token.
    UnknownCommand {
        /// What was typed.
        token: String,
    },
    /// Several commands share the prefix. Canonical names, ordered as
    /// `Registry::resolve` ordered them.
    AmbiguousCommand {
        /// The commands it could have been.
        candidates: Vec<String>,
    },
    /// Enter on an empty prompt with no command to repeat.
    NothingToRepeat,
    /// A point, number or option was typed with no command running.
    NoCommandRunning,
    /// The running command has not asked anything, so there is nothing to answer.
    NoPromptPending,
    /// The input lexed, but not into something this prompt takes.
    Unexpected {
        /// What the prompt wanted.
        expected: Expect,
        /// What was typed.
        text: String,
    },
    /// A word that is none of the prompt's keywords.
    UnknownKeyword {
        /// What was typed.
        token: String,
    },
    /// A word that abbreviates several of the prompt's keywords.
    AmbiguousKeyword {
        /// The keywords it could have been, in declaration order.
        candidates: Vec<String>,
    },
    /// An option key the running command does not have.
    UnknownOption {
        /// The key as typed.
        key: String,
    },
    /// An option key that abbreviates several of the command's options.
    AmbiguousOption {
        /// The options it could have been, in declaration order.
        candidates: Vec<String>,
    },
    /// A relative point with no previous point to measure from.
    NoLastPoint,
    /// `<45` with no distance. Valid input, no meaning yet — see the module docs.
    AngleWithoutDistance,
    /// A length that is finite as typed and not finite in metres: `1e308` under
    /// a kilometre document (`1.7`).
    ///
    /// The parser makes this same check after its own multiply and reports
    /// [`ParseError::NotFinite`]; it cannot make *this* one, because the factor
    /// comes from the display unit it must not see. Refused rather than clamped,
    /// for `parser`'s reason: every comparison in `kernel::tol` is false for a
    /// non-finite operand, so such a coordinate does not fail loudly, it
    /// quietly fails every same-ness test downstream.
    ///
    /// The magnitude and unit are carried as text, already composed, so this
    /// enum keeps the `Eq` its callers compare it with.
    LengthOutOfRange {
        /// The magnitude as typed, with the unit it was read in: `1e308km`.
        text: String,
    },
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse(error) => error.fmt(f),
            Self::UnknownCommand { token } => write!(f, "unknown command `{token}`"),
            Self::AmbiguousCommand { candidates } => {
                write!(f, "ambiguous command: {}", join(candidates))
            }
            Self::NothingToRepeat => f.write_str("no previous command to repeat"),
            Self::NoCommandRunning => f.write_str("no command is running"),
            Self::NoPromptPending => f.write_str("the running command is not asking for input"),
            Self::Unexpected { expected, text } => {
                write!(
                    f,
                    "expected {expected}, found `{text}`",
                    expected = expected.mode()
                )
            }
            Self::UnknownKeyword { token } => write!(f, "`{token}` is not an option here"),
            Self::AmbiguousKeyword { candidates } => {
                write!(f, "ambiguous option: {}", join(candidates))
            }
            Self::UnknownOption { key } => write!(f, "this command has no `{key}` option"),
            Self::AmbiguousOption { candidates } => {
                write!(f, "ambiguous option: {}", join(candidates))
            }
            Self::NoLastPoint => f.write_str("a relative point needs a previous point"),
            Self::AngleWithoutDistance => f.write_str("an angle alone needs a distance"),
            Self::LengthOutOfRange { text } => {
                write!(f, "`{text}` is too large to be a length")
            }
        }
    }
}

impl std::error::Error for SessionError {}

fn join(items: &[String]) -> String {
    items.join(", ")
}

/// An option value collected while a command runs.
///
/// The value stays a `String`: interpreting `Height=3.2` as a number needs the
/// option's *type*, and `CommandSpec` is a list of names. Adding typed accessors
/// later takes nothing away, so the untyped form is the one to ship (**D12**).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandOption {
    /// The option's canonical name.
    pub key: String,
    /// The value as typed, quotes stripped. `None` for a bare `Key=`.
    pub value: Option<String>,
}

/// Everything the prompt widget needs, snapshotted.
///
/// Every field is a plain type so the `wasm_bindgen` mirror is a copy; see the
/// module docs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PromptState {
    /// What the session is waiting for.
    pub mode: Mode,
    /// Canonical name of the running command, if any.
    pub command: Option<String>,
    /// The prompt text. Empty when idle — the widget renders its own
    /// `Command:` label rather than having one baked in here.
    pub message: String,
    /// Keywords the prompt accepts, in declaration order. The clickable chips.
    pub keywords: Vec<String>,
    /// Which keyword Enter would answer with.
    pub default_keyword: Option<String>,
    /// Names to offer after an ambiguous token. Empty otherwise.
    pub candidates: Vec<String>,
    /// The last input's failure, if it failed. Separate from `message` so the
    /// widget can style it and still show what was being asked.
    pub error: Option<String>,
}

/// The running command and what has been collected for it.
#[derive(Clone, Debug)]
struct Active {
    id: CommandId,
    prompt: Option<Prompt>,
    options: Vec<CommandOption>,
}

/// The modal command line.
///
/// Owns the registry, the active construction plane, the last point and the
/// display unit, because those are exactly the four pieces of state input
/// resolution needs. It does **not** own a `Document`: the caller applies
/// changes and tells this module the one document fact resolution needs, which
/// is what keeps the whole module testable without one.
#[derive(Clone, Debug)]
pub struct Session {
    registry: Registry,
    cplane: CPlane,
    display_unit: Unit,
    active: Option<Active>,
    last_command: Option<CommandId>,
    last_point: Option<DVec3>,
    message: String,
    candidates: Vec<String>,
    error: Option<String>,
}

impl Session {
    /// A session over `registry`, idle, on the world CPlane, reading unsuffixed
    /// lengths in metres.
    ///
    /// The plane is a plain [`CPlane`] rather than an `Option`: `Frame::Cplane`
    /// with no plane set means the world plane, and `CPlane::world()` *is* that,
    /// so there is no "unset" case to handle.
    ///
    /// Metres for the same reason (`Unit::default()`, the storage unit): a
    /// session nobody has told anything reads a bare number exactly as every
    /// kernel convention does, so a caller that never calls
    /// [`Session::set_display_unit`] gets the behaviour that predates `1.7`.
    pub fn new(registry: Registry) -> Self {
        Self {
            registry,
            cplane: CPlane::world(),
            display_unit: Unit::default(),
            active: None,
            last_command: None,
            last_point: None,
            message: String::new(),
            candidates: Vec::new(),
            error: None,
        }
    }

    /// The registry this session resolves against.
    pub const fn registry(&self) -> &Registry {
        &self.registry
    }

    /// The active construction plane.
    pub const fn cplane(&self) -> &CPlane {
        &self.cplane
    }

    /// Set the active construction plane. Phase 5's `CPlane` command, and any
    /// tool that works on a face's plane, come through here.
    pub fn set_cplane(&mut self, cplane: CPlane) {
        self.cplane = cplane;
    }

    /// The unit an **unsuffixed** typed length is read in.
    ///
    /// Metres until told otherwise. This is a mirror of a `Document` fact (D8),
    /// never the authority for it: storage stays metres (invariant 5), and this
    /// is applied at input resolution only.
    pub const fn display_unit(&self) -> Unit {
        self.display_unit
    }

    /// Tell the session which unit unsuffixed lengths are typed in (`1.7`).
    ///
    /// **Told, not looked up**, and that is the load-bearing half. The unit
    /// lives in the `Document`, which this module deliberately does not hold —
    /// the split that lets every rule here be tested with no model, no renderer
    /// and no browser (see the module docs). The boundary that *does* hold the
    /// document (`wasm_api.rs`) passes the fact in; a `Document` reference here
    /// would buy the same answer and cost that testability.
    ///
    /// Idempotent and cheap, so a caller may set it before every event rather
    /// than tracking the ways a document's unit can change — undo, a load, a new
    /// document and the `Units` command are all of them today, and a producer
    /// that read it once would have to be told about each.
    pub fn set_display_unit(&mut self, unit: Unit) {
        self.display_unit = unit;
    }

    /// The last point resolved, in world coordinates. What `r5,0` measures from.
    pub const fn last_point(&self) -> Option<DVec3> {
        self.last_point
    }

    /// Record a point as the last one, for input that did not come through the
    /// command line — a click, a snap, a gumball drag.
    pub fn set_last_point(&mut self, point: DVec3) {
        self.last_point = Some(point);
    }

    /// The command that ran most recently, whether it completed or was cancelled.
    /// Enter on an empty prompt repeats it.
    pub const fn last_command(&self) -> Option<CommandId> {
        self.last_command
    }

    /// The running command, if any.
    pub fn active_command(&self) -> Option<CommandId> {
        self.active.as_ref().map(|active| active.id)
    }

    /// What the session is waiting for.
    ///
    /// Derived from the active command and its prompt, never stored.
    pub fn mode(&self) -> Mode {
        match &self.active {
            None => Mode::Idle,
            Some(active) => match &active.prompt {
                None => Mode::Running,
                Some(prompt) => prompt.expect().mode(),
            },
        }
    }

    /// Options collected for the running command, in the order they were set.
    /// Empty when idle.
    pub fn options(&self) -> &[CommandOption] {
        match &self.active {
            Some(active) => &active.options,
            None => &[],
        }
    }

    /// The value set for `key`, which must be the canonical option name.
    ///
    /// `Some(None)` distinguishes "set with no value" (`Height=`) from "not set".
    pub fn option(&self, key: &str) -> Option<Option<&str>> {
        self.options()
            .iter()
            .find(|option| option.key.eq_ignore_ascii_case(key))
            .map(|option| option.value.as_deref())
    }

    /// Ask the user something. Replaces any pending prompt.
    ///
    /// `false`, and nothing happens, when no command is running: a prompt with
    /// no command behind it would be a mode the user cannot leave.
    pub fn ask(&mut self, prompt: Prompt) -> bool {
        let Some(active) = self.active.as_mut() else {
            return false;
        };
        self.message = prompt.message().to_string();
        active.prompt = Some(prompt);
        self.error = None;
        self.candidates.clear();
        true
    }

    /// End the running command normally. [`Reply::Noop`] when idle.
    ///
    /// **This is the undo seam, and the record is not taken here.** `1.1` left
    /// this doc comment saying `history` must be pushed from inside this
    /// function; `1.2` owns both files and found that it cannot be. This is the
    /// only *producer* of [`Reply::Completed`], but not the only *path* to it —
    /// `Session::input_active` calls it when Enter arrives at a prompt with no
    /// default keyword, which is how every open-ended tool ends. On that path the
    /// caller does not learn the command is over until [`Session::handle`]
    /// returns, so a snapshot taken here is the document as it stood *before* the
    /// command applied anything, and the last command would never be undoable.
    ///
    /// So the caller applies its change and then hands the reply and the document
    /// to [`History::record`](super::history::History::record), which takes one
    /// record for a completion and none for anything else. That keeps Rhino's
    /// "one record per completed command" in one place and keeps the `Document`
    /// out of `Session`, which is what makes this module testable without a model.
    pub fn finish(&mut self) -> Reply {
        match self.active.take() {
            Some(active) => {
                self.reset_prompt();
                Reply::Completed(active.id)
            }
            None => Reply::Noop,
        }
    }

    /// Abandon the running command. [`Reply::Noop`] when idle.
    ///
    /// The command stays [`Session::last_command`], so Enter re-runs it: a
    /// cancelled command is still the one you just tried to use.
    pub fn cancel(&mut self) -> Reply {
        match self.active.take() {
            Some(active) => {
                self.reset_prompt();
                Reply::Cancelled(active.id)
            }
            None => Reply::Noop,
        }
    }

    /// Feed one event to the machine.
    pub fn handle(&mut self, event: CommandEvent) -> Reply {
        self.error = None;
        self.candidates.clear();
        match event {
            CommandEvent::Key(Key::Escape) => self.cancel(),
            CommandEvent::Input(text) => self.input(&text),
        }
    }

    /// Everything the widget needs, snapshotted.
    pub fn prompt_state(&self) -> PromptState {
        let prompt = self
            .active
            .as_ref()
            .and_then(|active| active.prompt.as_ref());
        PromptState {
            mode: self.mode(),
            command: self
                .active_command()
                .and_then(|id| self.registry.get(id))
                .map(|spec| spec.name().to_string()),
            message: self.message.clone(),
            keywords: prompt.map(|p| p.keywords().to_vec()).unwrap_or_default(),
            default_keyword: prompt.and_then(Prompt::default_keyword).map(str::to_string),
            candidates: self.candidates.clone(),
            error: self.error.clone(),
        }
    }

    fn input(&mut self, text: &str) -> Reply {
        let parsed = match parser::parse(text) {
            Ok(parsed) => parsed,
            Err(error) => return self.reject(SessionError::Parse(error)),
        };
        match self.active.is_some() {
            true => self.input_active(parsed, text),
            false => self.input_idle(parsed),
        }
    }

    fn input_idle(&mut self, parsed: ParsedInput) -> Reply {
        match parsed {
            ParsedInput::Empty => match self.last_command {
                Some(id) => self.start(id),
                None => self.reject(SessionError::NothingToRepeat),
            },
            ParsedInput::Word(token) => match self.registry.resolve(&token) {
                Resolution::Unique(id) => self.start(id),
                Resolution::Ambiguous(ids) => {
                    let candidates = self.names(&ids);
                    self.candidates = candidates.clone();
                    self.reject(SessionError::AmbiguousCommand { candidates })
                }
                Resolution::Unknown => self.reject(SessionError::UnknownCommand { token }),
            },
            // A coordinate, a magnitude or an option with nothing to apply it to.
            // Rhino says "Unknown command" here; naming the real reason is
            // strictly more useful and costs nothing.
            ParsedInput::Option { .. }
            | ParsedInput::Point { .. }
            | ParsedInput::Polar { .. }
            | ParsedInput::Number(_) => self.reject(SessionError::NoCommandRunning),
        }
    }

    fn input_active(&mut self, parsed: ParsedInput, text: &str) -> Reply {
        // Options are answerable whether or not a prompt is pending: they modify
        // the command, they do not answer it.
        if let ParsedInput::Option { key, value } = parsed {
            return self.set_option(&key, value);
        }
        if let ParsedInput::Empty = parsed {
            return match self.default_keyword() {
                Some(keyword) => self.answer(Answer::Keyword(keyword)),
                None => self.finish(),
            };
        }
        let Some(expect) = self.pending_expect() else {
            return self.reject(SessionError::NoPromptPending);
        };
        match parsed {
            // Handled above; repeated here because `ParsedInput` is exhaustive on
            // purpose and collapsing these into `_` would hide the next variant.
            ParsedInput::Empty | ParsedInput::Option { .. } => Reply::Noop,
            ParsedInput::Word(token) => self.answer_keyword(&token, expect),
            ParsedInput::Point {
                coords,
                frame,
                origin,
            } => match expect {
                Expect::Point => match self.resolve_point(coords, frame, origin) {
                    Ok(point) => self.answer_point(point),
                    Err(error) => self.reject(error),
                },
                _ => self.reject(SessionError::Unexpected {
                    expected: expect,
                    text: text.trim().to_string(),
                }),
            },
            ParsedInput::Polar {
                distance,
                angle,
                frame,
                origin,
            } => match (expect, distance) {
                (Expect::Point, Some(distance)) => {
                    match self.resolve_polar(distance, angle, frame, origin) {
                        Ok(point) => self.answer_point(point),
                        Err(error) => self.reject(error),
                    }
                }
                (Expect::Point, None) => self.reject(SessionError::AngleWithoutDistance),
                _ => self.reject(SessionError::Unexpected {
                    expected: expect,
                    text: text.trim().to_string(),
                }),
            },
            ParsedInput::Number(length) => match expect {
                // A length prompt, always: see `Expect::Number`, which records
                // why a count is a new variant rather than a widening of this
                // one.
                Expect::Number => match self.metres(length) {
                    Ok(metres) => self.answer(Answer::Number(metres)),
                    Err(error) => self.reject(error),
                },
                // A number at a point prompt is a length along a locked
                // direction. There is no direction yet -- see the module docs.
                _ => self.reject(SessionError::Unexpected {
                    expected: expect,
                    text: text.trim().to_string(),
                }),
            },
        }
    }

    /// Resolve a typed word against the pending prompt's keywords.
    fn answer_keyword(&mut self, token: &str, expect: Expect) -> Reply {
        let keywords = self.pending_keywords();
        if keywords.is_empty() {
            return self.reject(SessionError::Unexpected {
                expected: expect,
                text: token.to_string(),
            });
        }
        match super::registry::match_prefix(token, &keywords) {
            Match::Unique(index) => self.answer(Answer::Keyword(keywords[index].clone())),
            Match::Ambiguous(indices) => {
                let candidates: Vec<String> =
                    indices.iter().map(|&i| keywords[i].clone()).collect();
                self.candidates = candidates.clone();
                self.reject(SessionError::AmbiguousKeyword { candidates })
            }
            Match::Unknown => self.reject(SessionError::UnknownKeyword {
                token: token.to_string(),
            }),
        }
    }

    /// Record an option on the running command, resolving an abbreviated key
    /// through the registry so the canonical name is what gets stored.
    fn set_option(&mut self, key: &str, value: Option<String>) -> Reply {
        let Some(id) = self.active_command() else {
            return self.reject(SessionError::NoCommandRunning);
        };
        let names: Vec<String> = match self.registry.get(id) {
            Some(spec) => spec.options().to_vec(),
            None => Vec::new(),
        };
        match self.registry.resolve_option(id, key) {
            Match::Unique(index) => {
                let key = names[index].clone();
                let option = CommandOption { key, value };
                if let Some(active) = self.active.as_mut() {
                    // Last write wins, so `Height=3 Height=4` is not two records
                    // the command has to disambiguate.
                    match active
                        .options
                        .iter()
                        .position(|existing| existing.key == option.key)
                    {
                        Some(at) => active.options[at] = option.clone(),
                        None => active.options.push(option.clone()),
                    }
                }
                Reply::OptionSet {
                    key: option.key,
                    value: option.value,
                }
            }
            Match::Ambiguous(indices) => {
                let candidates: Vec<String> = indices.iter().map(|&i| names[i].clone()).collect();
                self.candidates = candidates.clone();
                self.reject(SessionError::AmbiguousOption { candidates })
            }
            Match::Unknown => self.reject(SessionError::UnknownOption {
                key: key.to_string(),
            }),
        }
    }

    /// One typed length in metres, reading an unsuffixed magnitude in the
    /// display unit (`1.7`).
    ///
    /// **Only what the parser did not already convert.** `3500mm` left the lexer
    /// as 3.5 m tagged [`Length::Metres`]; scaling that again under a millimetre
    /// document would make it 3.5 mm, which is the double conversion the tag
    /// exists to prevent. `Length::metres_in` is the one place that branch is
    /// written.
    ///
    /// Finiteness is re-checked here for the reason `parser::length_number`
    /// re-checks after *its* multiply: `1e308` is a finite number that a
    /// kilometre document makes infinite, and a non-finite coordinate defeats
    /// every comparison in `kernel::tol` instead of failing loudly.
    fn metres(&self, length: Length) -> Result<f64, SessionError> {
        let metres = length.metres_in(self.display_unit);
        match metres.is_finite() {
            true => Ok(metres),
            // `{:?}` rather than `{}` for the magnitude: `Display` writes an
            // f64 in full decimal, so the one number that reaches this arm
            // would be echoed back as 309 digits. `Debug` is the shortest form
            // that round-trips -- `1e308`, and `3.5` where that is what was
            // typed -- which is exactly what a message quoting the input wants.
            false => Err(SessionError::LengthOutOfRange {
                text: format!(
                    "{:?}{}",
                    length.magnitude(),
                    self.display_unit.abbreviation()
                ),
            }),
        }
    }

    /// Turn typed components into a world point: the display unit first, then
    /// the frame and origin.
    ///
    /// The order matters and is not arbitrary. A CPlane rotation and a relative
    /// offset are both linear, so scaling after would give the same numbers
    /// today — but the scale belongs to the *input*, not to the geometry, and
    /// applying it before [`Session::place`] keeps every metre that reaches the
    /// frame math a real metre. Invariant 5 stays a property of one function.
    fn resolve_point(
        &self,
        coords: [Length; 3],
        frame: Frame,
        origin: Origin,
    ) -> Result<DVec3, SessionError> {
        let metres = DVec3::new(
            self.metres(coords[0])?,
            self.metres(coords[1])?,
            self.metres(coords[2])?,
        );
        self.place(metres, frame, origin)
    }

    /// Place a point already in metres, in the frame and origin it was typed
    /// with.
    ///
    /// Four cases, and the two relative ones are why this is not just a call to
    /// `CPlane::to_world`:
    ///
    /// | frame | origin | result |
    /// | --- | --- | --- |
    /// | world | absolute | the components, untouched |
    /// | cplane | absolute | `cplane.to_world(v)` |
    /// | world | relative | `last + v` |
    /// | cplane | relative | `last +` v rotated into the plane's axes |
    ///
    /// `Frame::World` bypasses the plane rather than resolving against
    /// `CPlane::world()`, so `w1,2` and `1,2` stay distinguishable once a plane
    /// is set. The relative CPlane delta goes through
    /// `CPlane::to_world_transform().transform_vector3`, which applies the
    /// rotation without the translation — subtracting the origin back off
    /// `to_world` would give the same vector in exact arithmetic but lose
    /// precision at site scale, where the origin is large and the delta is not.
    fn place(&self, coords: DVec3, frame: Frame, origin: Origin) -> Result<DVec3, SessionError> {
        match origin {
            Origin::Absolute => Ok(match frame {
                Frame::World => coords,
                Frame::Cplane => self.cplane.to_world(coords),
            }),
            Origin::Relative => {
                let last = self.last_point.ok_or(SessionError::NoLastPoint)?;
                let delta = match frame {
                    Frame::World => coords,
                    Frame::Cplane => self.cplane.to_world_transform().transform_vector3(coords),
                };
                Ok(last + delta)
            }
        }
    }

    /// A distance and an angle are a point in the frame's own XY plane: the angle
    /// is measured from the frame's X axis, counter-clockwise about its Z. So
    /// polar input is [`Session::place`] with the components worked out first,
    /// and `z = 0` means "on the frame's plane" exactly as a 2-D coordinate
    /// does.
    ///
    /// The distance is a length like any other, so it is resolved through the
    /// display unit before the angle is applied (`1.7`): `5000<45` under a
    /// millimetre document is 5 m at 45 degrees. The angle is not — degrees are
    /// degrees, whatever the document presents lengths in.
    fn resolve_polar(
        &self,
        distance: Length,
        angle: Angle,
        frame: Frame,
        origin: Origin,
    ) -> Result<DVec3, SessionError> {
        let distance = self.metres(distance)?;
        let (sin, cos) = angle.radians().sin_cos();
        let local = DVec3::new(distance * cos, distance * sin, 0.0);
        self.place(local, frame, origin)
    }

    fn start(&mut self, id: CommandId) -> Reply {
        self.active = Some(Active {
            id,
            prompt: None,
            options: Vec::new(),
        });
        // Set before the command has done anything, so Enter repeats it after a
        // cancel as well as after a completion.
        self.last_command = Some(id);
        self.message = match self.registry.get(id) {
            Some(spec) => spec.name().to_string(),
            None => String::new(),
        };
        Reply::Started(id)
    }

    /// Consume the pending prompt and hand the answer up. The prompt is cleared
    /// rather than kept, so the caller cannot answer one question twice.
    fn answer(&mut self, answer: Answer) -> Reply {
        if let Some(active) = self.active.as_mut() {
            active.prompt = None;
        }
        Reply::Answered(answer)
    }

    fn answer_point(&mut self, point: DVec3) -> Reply {
        self.last_point = Some(point);
        self.answer(Answer::Point(point))
    }

    /// Record the failure as text for the widget and hand it back typed. The mode
    /// is deliberately untouched.
    fn reject(&mut self, error: SessionError) -> Reply {
        self.error = Some(error.to_string());
        Reply::Rejected(error)
    }

    fn reset_prompt(&mut self) {
        self.message.clear();
        self.candidates.clear();
        self.error = None;
    }

    fn pending_prompt(&self) -> Option<&Prompt> {
        self.active
            .as_ref()
            .and_then(|active| active.prompt.as_ref())
    }

    fn pending_expect(&self) -> Option<Expect> {
        self.pending_prompt().map(Prompt::expect)
    }

    fn pending_keywords(&self) -> Vec<String> {
        self.pending_prompt()
            .map(|prompt| prompt.keywords().to_vec())
            .unwrap_or_default()
    }

    fn default_keyword(&self) -> Option<String> {
        self.pending_prompt()
            .and_then(Prompt::default_keyword)
            .map(str::to_string)
    }

    fn names(&self, ids: &[CommandId]) -> Vec<String> {
        ids.iter()
            .filter_map(|&id| self.registry.get(id))
            .map(|spec| spec.name().to_string())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::registry::CommandSpec;
    use crate::kernel::tol::Tolerance;
    use std::f64::consts::FRAC_PI_2;

    /// `Line` and `Linetype` make `Li` ambiguous while `Line` still resolves
    /// exactly; `Height`/`Hidden` make `H=` ambiguous while `He=` does not.
    fn session() -> Session {
        let mut registry = Registry::new();
        registry
            .insert(
                CommandSpec::new("Line")
                    .alias("l")
                    .option("Height")
                    .option("Hidden"),
            )
            .expect("Line");
        registry
            .insert(CommandSpec::new("Linetype"))
            .expect("Linetype");
        registry
            .insert(CommandSpec::new("Circle").option("Radius"))
            .expect("Circle");
        Session::new(registry)
    }

    /// A frame that is not the world frame in any component: origin away from
    /// zero, X along world +Y, Z along world +X. Every resolution rule below
    /// gives a different answer under it, which is the point of using it.
    fn rotated() -> CPlane {
        CPlane::new(
            DVec3::new(10.0, 20.0, 5.0),
            DVec3::Y,
            DVec3::Z,
            &Tolerance::default(),
        )
        .expect("orthogonal axes")
    }

    fn input(session: &mut Session, text: &str) -> Reply {
        session.handle(CommandEvent::Input(text.to_string()))
    }

    /// Start `Line` and ask for a point, the state most tests need.
    fn awaiting_point(session: &mut Session) {
        assert!(matches!(input(session, "Line"), Reply::Started(_)));
        assert!(session.ask(Prompt::point("Start of line")));
    }

    fn answered_point(session: &mut Session, text: &str) -> DVec3 {
        match input(session, text) {
            Reply::Answered(Answer::Point(point)) => point,
            other => panic!("`{text}` should answer with a point, got {other:?}"),
        }
    }

    fn close(a: DVec3, b: DVec3) -> bool {
        (a - b).length() <= 1e-12 * a.length().max(b.length()).max(1.0)
    }

    /// Relative comparison for a converted length: no imperial factor is a power
    /// of two and the metric ones are powers of *ten*, so exact equality would
    /// assert f64 rounding rather than the conversion (`model/unit.rs`'s own
    /// test convention).
    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-12 * a.abs().max(b.abs()).max(1.0)
    }

    fn answered_number(session: &mut Session, text: &str) -> f64 {
        match input(session, text) {
            Reply::Answered(Answer::Number(value)) => value,
            other => panic!("`{text}` should answer with a number, got {other:?}"),
        }
    }

    // -- resolution: the four frame/origin combinations --------------------

    #[test]
    fn an_absolute_world_point_is_the_components_untouched() {
        let mut session = session();
        session.set_cplane(rotated());
        awaiting_point(&mut session);
        assert_eq!(
            answered_point(&mut session, "w1,2,3"),
            DVec3::new(1.0, 2.0, 3.0)
        );
    }

    #[test]
    fn an_absolute_cplane_point_goes_through_to_world() {
        let cplane = rotated();
        let mut session = session();
        session.set_cplane(cplane);
        awaiting_point(&mut session);
        let point = answered_point(&mut session, "1,2,3");
        assert!(
            close(point, cplane.to_world(DVec3::new(1.0, 2.0, 3.0))),
            "{point} is not to_world(1,2,3)"
        );
        // And it is genuinely not the world reading of the same text.
        assert!(!close(point, DVec3::new(1.0, 2.0, 3.0)));
    }

    #[test]
    fn a_two_component_point_lands_on_the_plane() {
        // The invariant, not the arithmetic: `x,y` is a point *on* the active
        // plane, so its signed distance from that plane is zero.
        let cplane = rotated();
        let mut session = session();
        session.set_cplane(cplane);
        awaiting_point(&mut session);
        let point = answered_point(&mut session, "3,4");
        assert!(cplane.signed_distance(point).abs() <= 1e-12);
    }

    #[test]
    fn a_relative_world_point_is_a_world_offset_from_the_last_point() {
        let mut session = session();
        session.set_cplane(rotated());
        awaiting_point(&mut session);
        let first = answered_point(&mut session, "w1,1,1");
        session.ask(Prompt::point("End of line"));
        assert_eq!(
            answered_point(&mut session, "rw5,0,0"),
            first + DVec3::new(5.0, 0.0, 0.0)
        );
    }

    #[test]
    fn a_relative_cplane_point_offsets_along_the_planes_axes() {
        let cplane = rotated();
        let mut session = session();
        session.set_cplane(cplane);
        awaiting_point(&mut session);
        let first = answered_point(&mut session, "0,0");
        session.ask(Prompt::point("End of line"));
        let second = answered_point(&mut session, "r5,0");
        assert!(
            close(second, first + 5.0 * cplane.x_axis()),
            "{second} is not 5 m along the plane's X from {first}"
        );
        // The distinguishing property: the offset is not along world X.
        assert!(!close(second, first + DVec3::new(5.0, 0.0, 0.0)));
    }

    #[test]
    fn a_relative_offset_is_translation_invariant() {
        // Moving the plane's origin must not move a relative point: the delta
        // uses the rotation only. This is what a `to_world(v) - origin` spelling
        // would satisfy exactly and a translation-carrying one would not.
        let base = rotated();
        let far = CPlane::new(
            base.origin() + DVec3::new(1e4, -1e4, 1e3),
            base.x_axis(),
            base.y_axis(),
            &Tolerance::default(),
        )
        .expect("same axes, moved origin");
        let mut deltas = Vec::new();
        for cplane in [base, far] {
            let mut session = session();
            session.set_cplane(cplane);
            session.set_last_point(DVec3::new(1.0, 2.0, 3.0));
            awaiting_point(&mut session);
            deltas.push(answered_point(&mut session, "r5,-2,1") - DVec3::new(1.0, 2.0, 3.0));
        }
        assert!(close(deltas[0], deltas[1]), "{:?}", deltas);
    }

    #[test]
    fn a_relative_point_needs_a_previous_point() {
        let mut session = session();
        awaiting_point(&mut session);
        assert_eq!(
            input(&mut session, "r5,0"),
            Reply::Rejected(SessionError::NoLastPoint)
        );
        // Refusing must not have consumed the prompt.
        assert_eq!(session.mode(), Mode::AwaitingPoint);
    }

    #[test]
    fn only_an_accepted_point_becomes_the_last_point() {
        let mut session = session();
        awaiting_point(&mut session);
        assert_eq!(session.last_point(), None);
        let point = answered_point(&mut session, "1,2,3");
        assert_eq!(session.last_point(), Some(point));
        session.ask(Prompt::point("End of line"));
        input(&mut session, "nonsense,");
        assert_eq!(
            session.last_point(),
            Some(point),
            "a rejected input moved it"
        );
    }

    // -- resolution: polar -------------------------------------------------

    #[test]
    fn polar_is_a_distance_at_an_angle_in_the_frames_plane() {
        let cplane = rotated();
        let mut session = session();
        session.set_cplane(cplane);
        awaiting_point(&mut session);
        let point = answered_point(&mut session, "5<90");
        // 90 degrees from the plane's X axis is its Y axis.
        assert!(
            close(point, cplane.origin() + 5.0 * cplane.y_axis()),
            "{point}"
        );
    }

    #[test]
    fn polar_preserves_the_distance_at_every_angle() {
        // The invariant worth testing is the norm, not the components.
        let cplane = rotated();
        for degrees in [0.0, 30.0, 45.0, 90.0, 180.0, -135.0, 359.5] {
            let mut session = session();
            session.set_cplane(cplane);
            session.set_last_point(DVec3::new(7.0, -3.0, 2.0));
            awaiting_point(&mut session);
            let point = answered_point(&mut session, &format!("r12.5<{degrees}"));
            let length = (point - DVec3::new(7.0, -3.0, 2.0)).length();
            assert!(
                (length - 12.5).abs() <= 12.5 * 1e-15,
                "{degrees} degrees gave length {length}"
            );
        }
    }

    #[test]
    fn world_polar_measures_from_the_world_x_axis() {
        let mut session = session();
        session.set_cplane(rotated());
        awaiting_point(&mut session);
        let point = answered_point(&mut session, "w2<90");
        assert!(close(point, DVec3::new(0.0, 2.0, 0.0)), "{point}");
    }

    #[test]
    fn an_angle_without_a_distance_is_refused_and_reserved() {
        let mut session = session();
        awaiting_point(&mut session);
        assert_eq!(
            input(&mut session, "<45"),
            Reply::Rejected(SessionError::AngleWithoutDistance)
        );
        assert_eq!(session.mode(), Mode::AwaitingPoint);
    }

    #[test]
    fn the_angle_is_taken_in_radians_from_the_parser() {
        // Degrees in, radians through: `<90` must be a quarter turn, not 90 rad.
        let mut session = session();
        awaiting_point(&mut session);
        let point = answered_point(&mut session, "1<90");
        assert!(close(
            point,
            DVec3::new(FRAC_PI_2.cos(), FRAC_PI_2.sin(), 0.0)
        ));
    }

    // -- the display unit (`1.7`) ------------------------------------------

    /// A session told `unit`, running `Line`, at a number prompt.
    fn number_prompt(unit: Unit) -> Session {
        let mut session = session();
        session.set_display_unit(unit);
        assert!(matches!(input(&mut session, "Line"), Reply::Started(_)));
        assert!(session.ask(Prompt::number("Height")));
        session
    }

    #[test]
    fn an_unsuffixed_length_is_read_in_the_display_unit() {
        // The trap the `1.6`/`1.7` family exists to close: an architect working
        // in millimetres types 3500 for a wall and gets 3.5 m, not 3.5 km.
        let mut session = number_prompt(Unit::Millimetre);
        let height = answered_number(&mut session, "3500");
        assert!(near(height, 3.5), "3500 mm answered {height} m");
    }

    #[test]
    fn a_suffixed_length_is_not_converted_twice() {
        // `3500mm` is already 3.5 m when it leaves the parser. Scaling it again
        // under a millimetre document would answer 0.0035 -- three orders of
        // magnitude, silently, and the whole reason `Length` carries a tag.
        let mut session = number_prompt(Unit::Millimetre);
        let suffixed = answered_number(&mut session, "3500mm");
        assert!(near(suffixed, 3.5), "3500mm answered {suffixed} m");
        // And a suffix in a *different* unit from the document's is that unit,
        // not a second reading of the document's.
        assert!(session.ask(Prompt::number("Height")));
        let metres = answered_number(&mut session, "2m");
        assert!(near(metres, 2.0), "2m answered {metres} m");
    }

    /// The rule as a property over every unit rather than as the millimetre
    /// example: typing a bare magnitude under unit U is typing that magnitude
    /// suffixed `U` under any document at all.
    #[test]
    fn a_bare_number_means_the_same_as_the_same_number_suffixed() {
        for unit in Unit::ALL {
            let bare = answered_number(&mut number_prompt(unit), "3500");
            let suffixed = answered_number(
                &mut number_prompt(Unit::Metre),
                &format!("3500{}", unit.abbreviation()),
            );
            assert!(near(bare, suffixed), "{unit:?}: {bare} vs {suffixed}");
        }
    }

    #[test]
    fn point_components_and_polar_distances_scale_and_angles_do_not() {
        let mut session = session();
        session.set_display_unit(Unit::Millimetre);
        awaiting_point(&mut session);
        // World frame throughout, so the assertion is about the unit and not
        // about the CPlane resolution the tests above already pin.
        let point = answered_point(&mut session, "w1200,600");
        assert!(close(point, DVec3::new(1.2, 0.6, 0.0)), "{point}");

        // Per number, not per line: the suffixed component is metres already,
        // the bare one is millimetres, and they land on the same point.
        assert!(session.ask(Prompt::point("End of line")));
        let mixed = answered_point(&mut session, "w1.2m,600");
        assert!(close(mixed, DVec3::new(1.2, 0.6, 0.0)), "{mixed}");

        // A polar distance is a length; the angle is degrees whatever the
        // document presents lengths in.
        assert!(session.ask(Prompt::point("End of line")));
        let polar = answered_point(&mut session, "w5000<90");
        assert!(close(polar, DVec3::new(0.0, 5.0, 0.0)), "{polar}");
    }

    #[test]
    fn a_relative_offset_scales_with_the_display_unit() {
        let mut session = session();
        session.set_display_unit(Unit::Millimetre);
        session.set_last_point(DVec3::new(1.0, 2.0, 3.0));
        awaiting_point(&mut session);
        let point = answered_point(&mut session, "rw5000,0,0");
        assert!(close(point, DVec3::new(6.0, 2.0, 3.0)), "{point}");
    }

    /// The change must be invisible until someone sets another unit: storage is
    /// metres (invariant 5), the default display unit is the storage unit, and a
    /// session nobody told anything is the one every other test here uses.
    #[test]
    fn a_metre_document_reads_every_input_exactly_as_it_did_before() {
        let mut session = session();
        assert_eq!(session.display_unit(), Unit::Metre);
        awaiting_point(&mut session);
        assert_eq!(
            answered_point(&mut session, "w1,2,3"),
            DVec3::new(1.0, 2.0, 3.0)
        );
        for (text, value) in [("3.5", 3.5), ("-2", -2.0), ("3500mm", 3.5)] {
            assert!(session.ask(Prompt::number("Height")));
            let answered = answered_number(&mut session, text);
            assert!(near(answered, value), "`{text}` -> {answered}");
        }
    }

    #[test]
    fn the_display_unit_is_told_and_read_back() {
        // Told, never looked up: there is no `Document` here to look it up in,
        // which is what keeps this module testable without a model.
        let mut session = session();
        for unit in Unit::ALL {
            session.set_display_unit(unit);
            assert_eq!(session.display_unit(), unit);
        }
    }

    /// A length finite as typed and infinite in metres is refused, not clamped:
    /// `kernel::tol`'s comparisons are all false for a non-finite operand, so
    /// such a coordinate does not fail loudly, it fails every same-ness test
    /// downstream. The parser makes this check after its own multiply; this is
    /// the same rule at the layer that knows the factor.
    #[test]
    fn a_length_that_overflows_its_display_unit_is_refused() {
        let mut counting = number_prompt(Unit::Kilometre);
        assert_eq!(
            input(&mut counting, "1e308"),
            Reply::Rejected(SessionError::LengthOutOfRange {
                text: "1e308km".to_string()
            })
        );
        // Refused without losing the question, like every other rejection.
        assert_eq!(counting.mode(), Mode::AwaitingNumber);
        assert!(counting.prompt_state().error.is_some());

        // The same rule inside a point, where the refusal comes from a
        // component rather than from the whole input.
        let mut placing = session();
        placing.set_display_unit(Unit::Kilometre);
        awaiting_point(&mut placing);
        assert!(matches!(
            input(&mut placing, "w1,1e308"),
            Reply::Rejected(SessionError::LengthOutOfRange { .. })
        ));
        assert_eq!(placing.mode(), Mode::AwaitingPoint);
        assert_eq!(placing.last_point(), None, "a refused input moved it");
    }

    // -- modality ----------------------------------------------------------

    #[test]
    fn a_session_starts_idle_and_returns_to_idle() {
        let mut session = session();
        assert_eq!(session.mode(), Mode::Idle);
        awaiting_point(&mut session);
        assert_eq!(session.mode(), Mode::AwaitingPoint);
        answered_point(&mut session, "1,2");
        // Answered, not re-asked: running, with nothing pending.
        assert_eq!(session.mode(), Mode::Running);
        assert!(matches!(session.finish(), Reply::Completed(_)));
        assert_eq!(session.mode(), Mode::Idle);
    }

    #[test]
    fn a_command_that_asks_nothing_is_still_a_command() {
        let mut session = session();
        assert!(matches!(input(&mut session, "Circle"), Reply::Started(_)));
        assert_eq!(session.mode(), Mode::Running);
        assert!(matches!(session.finish(), Reply::Completed(_)));
    }

    #[test]
    fn every_prompt_kind_maps_to_its_mode() {
        let mut session = session();
        assert!(matches!(input(&mut session, "Line"), Reply::Started(_)));
        for (prompt, mode) in [
            (Prompt::point("p"), Mode::AwaitingPoint),
            (Prompt::number("n"), Mode::AwaitingNumber),
            (
                Prompt::new("k", Expect::Keyword).keyword("Close"),
                Mode::AwaitingKeyword,
            ),
        ] {
            assert!(session.ask(prompt));
            assert_eq!(session.mode(), mode);
        }
    }

    #[test]
    fn a_prompt_needs_a_command_behind_it() {
        let mut session = session();
        assert!(!session.ask(Prompt::point("Start of line")));
        assert_eq!(session.mode(), Mode::Idle);
    }

    #[test]
    fn one_prompt_can_only_be_answered_once() {
        let mut session = session();
        awaiting_point(&mut session);
        answered_point(&mut session, "1,2");
        assert_eq!(
            input(&mut session, "3,4"),
            Reply::Rejected(SessionError::NoPromptPending)
        );
    }

    #[test]
    fn a_number_is_refused_at_a_point_prompt_and_a_point_at_a_number_prompt() {
        let mut session = session();
        awaiting_point(&mut session);
        assert_eq!(
            input(&mut session, "5"),
            Reply::Rejected(SessionError::Unexpected {
                expected: Expect::Point,
                text: "5".to_string()
            })
        );
        session.ask(Prompt::number("Height"));
        assert_eq!(
            input(&mut session, "1,2"),
            Reply::Rejected(SessionError::Unexpected {
                expected: Expect::Number,
                text: "1,2".to_string()
            })
        );
        assert_eq!(
            input(&mut session, "2<30"),
            Reply::Rejected(SessionError::Unexpected {
                expected: Expect::Number,
                text: "2<30".to_string()
            })
        );
        assert_eq!(
            input(&mut session, "3.5"),
            Reply::Answered(Answer::Number(3.5))
        );
    }

    #[test]
    fn a_rejected_input_never_changes_the_mode() {
        // The property behind every individual rejection test: whatever is typed,
        // if it is refused the user is still answering the same question.
        let inputs = [
            "", "Line", "Nope", "Li", "1,2", "w1,2", "r1,2", "5", "5<45", "<45", "Height=3",
            "Zzz=1", "H=1", "Close", "@5,0", "1,,2", "1,2,3,4", "NaN,1", "nonsense",
        ];
        for text in inputs {
            for prompt in [
                Prompt::point("p"),
                Prompt::number("n"),
                Prompt::new("k", Expect::Keyword)
                    .keyword("Close")
                    .keyword("Corner"),
            ] {
                let mut session = session();
                session.set_last_point(DVec3::ZERO);
                assert!(matches!(input(&mut session, "Line"), Reply::Started(_)));
                assert!(session.ask(prompt.clone()));
                let before = session.mode();
                let reply = input(&mut session, text);
                if matches!(reply, Reply::Rejected(_)) {
                    assert_eq!(session.mode(), before, "`{text}` at {before}");
                    assert!(
                        session.prompt_state().error.is_some(),
                        "`{text}` at {before} refused silently"
                    );
                }
            }
        }
    }

    // -- idle ---------------------------------------------------------------

    #[test]
    fn an_exact_name_an_alias_and_a_unique_prefix_all_start_a_command() {
        // `Lin` is deliberately absent: it prefixes Line and Linetype both, which
        // is the ambiguity case below.
        for (text, name) in [
            ("Line", "Line"),
            ("line", "Line"),
            ("l", "Line"),
            ("Linet", "Linetype"),
            ("Circ", "Circle"),
        ] {
            let mut session = session();
            let started = matches!(input(&mut session, text), Reply::Started(_));
            assert!(started, "`{text}` should start {name}");
            assert_eq!(
                session.prompt_state().command.as_deref(),
                Some(name),
                "`{text}`"
            );
        }
    }

    #[test]
    fn an_ambiguous_command_offers_candidates_and_stays_idle() {
        let mut session = session();
        let reply = input(&mut session, "Li");
        assert_eq!(
            reply,
            Reply::Rejected(SessionError::AmbiguousCommand {
                candidates: vec!["Line".to_string(), "Linetype".to_string()]
            })
        );
        assert_eq!(session.mode(), Mode::Idle);
        assert_eq!(
            session.prompt_state().candidates,
            ["Line".to_string(), "Linetype".to_string()]
        );
    }

    #[test]
    fn geometry_typed_with_no_command_says_so() {
        let mut session = session();
        session.set_last_point(DVec3::ZERO);
        for text in ["1,2", "5", "5<45", "Height=3"] {
            assert_eq!(
                input(&mut session, text),
                Reply::Rejected(SessionError::NoCommandRunning),
                "`{text}`"
            );
        }
        assert_eq!(
            input(&mut session, "Nope"),
            Reply::Rejected(SessionError::UnknownCommand {
                token: "Nope".to_string()
            })
        );
    }

    #[test]
    fn enter_on_an_empty_prompt_repeats_the_last_command() {
        let mut session = session();
        assert_eq!(
            input(&mut session, ""),
            Reply::Rejected(SessionError::NothingToRepeat)
        );
        let Reply::Started(first) = input(&mut session, "Line") else {
            panic!("Line should start");
        };
        session.finish();
        assert_eq!(input(&mut session, ""), Reply::Started(first));
    }

    #[test]
    fn a_cancelled_command_is_still_the_one_enter_repeats() {
        let mut session = session();
        awaiting_point(&mut session);
        let id = session.active_command().expect("running");
        assert_eq!(
            session.handle(CommandEvent::Key(Key::Escape)),
            Reply::Cancelled(id)
        );
        assert_eq!(session.mode(), Mode::Idle);
        assert_eq!(session.last_command(), Some(id));
        assert_eq!(input(&mut session, ""), Reply::Started(id));
    }

    #[test]
    fn escape_when_idle_does_nothing() {
        let mut session = session();
        assert_eq!(session.handle(CommandEvent::Key(Key::Escape)), Reply::Noop);
        assert_eq!(session.finish(), Reply::Noop);
        assert_eq!(session.mode(), Mode::Idle);
    }

    // -- keywords ----------------------------------------------------------

    #[test]
    fn a_keyword_answers_in_its_canonical_spelling() {
        let mut session = session();
        assert!(matches!(input(&mut session, "Line"), Reply::Started(_)));
        session.ask(Prompt::point("Next point").keyword("Close").keyword("Undo"));
        assert_eq!(
            input(&mut session, "c"),
            Reply::Answered(Answer::Keyword("Close".to_string()))
        );
    }

    #[test]
    fn an_ambiguous_keyword_offers_candidates() {
        let mut session = session();
        assert!(matches!(input(&mut session, "Line"), Reply::Started(_)));
        session.ask(
            Prompt::point("Next point")
                .keyword("Close")
                .keyword("Corner"),
        );
        assert_eq!(
            input(&mut session, "C"),
            Reply::Rejected(SessionError::AmbiguousKeyword {
                candidates: vec!["Close".to_string(), "Corner".to_string()]
            })
        );
        assert_eq!(
            session.prompt_state().candidates,
            ["Close".to_string(), "Corner".to_string()]
        );
    }

    #[test]
    fn a_word_at_a_prompt_with_no_keywords_is_not_a_command() {
        // Reserved, not accepted: nesting commands needs a session stack.
        let mut session = session();
        awaiting_point(&mut session);
        assert_eq!(
            input(&mut session, "Circle"),
            Reply::Rejected(SessionError::Unexpected {
                expected: Expect::Point,
                text: "Circle".to_string()
            })
        );
        assert_eq!(session.active_command(), session.last_command());
    }

    #[test]
    fn enter_answers_the_default_keyword_and_otherwise_ends_the_command() {
        let mut session = session();
        assert!(matches!(input(&mut session, "Line"), Reply::Started(_)));
        session.ask(
            Prompt::point("Next point")
                .keyword("Undo")
                .default_to("Close"),
        );
        assert_eq!(
            session.prompt_state().default_keyword.as_deref(),
            Some("Close")
        );
        assert_eq!(
            input(&mut session, ""),
            Reply::Answered(Answer::Keyword("Close".to_string()))
        );
        session.ask(Prompt::point("Next point"));
        assert!(matches!(input(&mut session, ""), Reply::Completed(_)));
        assert_eq!(session.mode(), Mode::Idle);
    }

    #[test]
    fn a_default_keyword_is_typable_too() {
        let prompt = Prompt::point("Next point").default_to("Close");
        assert_eq!(prompt.keywords(), ["Close".to_string()]);
        // Declaring it twice must not duplicate the chip.
        let prompt = Prompt::point("Next point")
            .keyword("Close")
            .default_to("close");
        assert_eq!(prompt.keywords(), ["Close".to_string()]);
    }

    // -- options -----------------------------------------------------------

    #[test]
    fn an_abbreviated_option_is_stored_canonically() {
        let mut session = session();
        awaiting_point(&mut session);
        assert_eq!(
            input(&mut session, "he=3.2"),
            Reply::OptionSet {
                key: "Height".to_string(),
                value: Some("3.2".to_string())
            }
        );
        assert_eq!(session.option("Height"), Some(Some("3.2")));
        // Setting an option does not answer the question.
        assert_eq!(session.mode(), Mode::AwaitingPoint);
    }

    #[test]
    fn an_option_can_be_set_before_anything_is_asked() {
        let mut session = session();
        assert!(matches!(input(&mut session, "Line"), Reply::Started(_)));
        assert!(matches!(
            input(&mut session, "he=3"),
            Reply::OptionSet { .. }
        ));
        assert_eq!(session.option("Height"), Some(Some("3")));
    }

    #[test]
    fn the_last_value_of_an_option_wins() {
        let mut session = session();
        awaiting_point(&mut session);
        input(&mut session, "he=3");
        input(&mut session, "Height=4");
        assert_eq!(session.options().len(), 1);
        assert_eq!(session.option("Height"), Some(Some("4")));
    }

    #[test]
    fn a_valueless_option_is_distinguishable_from_an_unset_one() {
        let mut session = session();
        awaiting_point(&mut session);
        assert_eq!(
            input(&mut session, "Hidden="),
            Reply::OptionSet {
                key: "Hidden".to_string(),
                value: None
            }
        );
        assert_eq!(session.option("Hidden"), Some(None));
        assert_eq!(session.option("Height"), None);
    }

    #[test]
    fn an_ambiguous_or_unknown_option_is_refused() {
        let mut session = session();
        awaiting_point(&mut session);
        assert_eq!(
            input(&mut session, "H=1"),
            Reply::Rejected(SessionError::AmbiguousOption {
                candidates: vec!["Height".to_string(), "Hidden".to_string()]
            })
        );
        assert_eq!(
            input(&mut session, "Radius=1"),
            Reply::Rejected(SessionError::UnknownOption {
                key: "Radius".to_string()
            })
        );
        assert!(session.options().is_empty());
    }

    #[test]
    fn options_do_not_survive_the_command_that_set_them() {
        let mut session = session();
        awaiting_point(&mut session);
        input(&mut session, "he=3");
        session.finish();
        assert!(session.options().is_empty());
        assert_eq!(session.option("Height"), None);
    }

    // -- prompt state ------------------------------------------------------

    #[test]
    fn prompt_state_mirrors_the_pending_prompt() {
        let mut session = session();
        assert_eq!(session.prompt_state(), PromptState::default());
        assert!(matches!(input(&mut session, "Line"), Reply::Started(_)));
        session.ask(
            Prompt::point("Next point of line")
                .keyword("Close")
                .keyword("Undo"),
        );
        let state = session.prompt_state();
        assert_eq!(state.mode, Mode::AwaitingPoint);
        assert_eq!(state.command.as_deref(), Some("Line"));
        assert_eq!(state.message, "Next point of line");
        assert_eq!(state.keywords, ["Close".to_string(), "Undo".to_string()]);
        assert_eq!(state.error, None);
        assert!(state.candidates.is_empty());
    }

    #[test]
    fn a_parse_error_reaches_the_widget_as_text() {
        let mut session = session();
        awaiting_point(&mut session);
        let reply = input(&mut session, "1,,2");
        assert!(matches!(
            reply,
            Reply::Rejected(SessionError::Parse(ParseError::EmptyComponent))
        ));
        let state = session.prompt_state();
        assert_eq!(
            state.error.as_deref(),
            Some("a coordinate component is blank")
        );
        // The question survives the bad answer.
        assert_eq!(state.message, "Start of line");
        assert_eq!(state.mode, Mode::AwaitingPoint);
    }

    #[test]
    fn a_good_input_clears_the_previous_error() {
        let mut session = session();
        awaiting_point(&mut session);
        input(&mut session, "1,,2");
        assert!(session.prompt_state().error.is_some());
        answered_point(&mut session, "1,2");
        assert_eq!(session.prompt_state().error, None);
    }

    #[test]
    fn finishing_clears_the_prompt_text() {
        let mut session = session();
        awaiting_point(&mut session);
        input(&mut session, "1,,2");
        session.finish();
        let state = session.prompt_state();
        assert_eq!(state, PromptState::default());
        assert!(state.message.is_empty());
    }

    // -- a whole command, end to end ---------------------------------------

    #[test]
    fn a_two_point_line_runs_the_way_the_module_docs_say() {
        let mut session = session();
        session.set_cplane(rotated());
        let Reply::Started(id) = input(&mut session, "l") else {
            panic!("the alias should start Line");
        };
        assert!(session.ask(Prompt::point("Start of line")));
        let start = answered_point(&mut session, "0,0");
        assert!(session.ask(Prompt::point("End of line").keyword("Close")));
        assert!(matches!(
            input(&mut session, "he=2.5"),
            Reply::OptionSet { .. }
        ));
        let end = answered_point(&mut session, "r5,0");
        assert_eq!(session.option("Height"), Some(Some("2.5")));
        assert_eq!(session.finish(), Reply::Completed(id));
        assert!(((end - start).length() - 5.0).abs() <= 1e-12);
        assert_eq!(session.last_point(), Some(end));
        assert_eq!(session.mode(), Mode::Idle);
    }
}
