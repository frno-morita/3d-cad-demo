//! Modal command state machine (`Idle | AwaitingPoint | AwaitingNumber | ...`)
//! driven by `CommandEvent` and emitting `PromptState`. Owned by task `1.1`.
//!
//! [`super::parser`] answers "what shape did the user type?" and refuses four
//! resolutions on purpose. This module performs all four, because it is the
//! layer that holds the state each one needs:
//!
//! - **Relative points** resolve against [`Session::last_point`].
//! - **Typed distances** (`3.5` at a point prompt) resolve along the rubber
//!   band — [`Session::last_point`] plus the length, down the direction
//!   [`Session::set_aim`] was last told (`1.10`).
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
//! The *pointer* leg of point resolution is deliberately not here: a click
//! resolves through the acquisition loop (`command/acquire.rs`), which the
//! placement mode (`TOOL-141`) extends — with the `Surface` snap kind armed,
//! a free click over a terrain face resolves to the surface point at the
//! constrained footprint rather than to the CPlane. The session sees only
//! the resolved point either way, which is exactly the seam that lets the
//! mode live in the snapper and the acquisition loop instead of in this
//! module's state.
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
//! ## Whoever constructs a session owes it the document's facts (`TOOL-290`)
//!
//! Holding no `Document` is what makes the rules above testable, and it puts a
//! duty on the constructor: the display unit and the georeference are
//! *document* facts this module resolves input against, so a caller that
//! builds a bare [`Session::new`] over a millimetre document mis-scales every
//! unsuffixed length by 1000 — silently, because metres are a perfectly valid
//! answer. [`Session::from_document`] is that wiring in one call, and
//! [`Session::set_document_facts`] is the same act for a caller that pushes
//! per event (the seat's `wasm_api/commands.rs#fn dispatch`, whose two
//! adjacent setter calls it is). A host driver replaying a typed script
//! (`TOOL-295`) constructs with the former and needs no browser to be right.
//!
//! ## Pull, not push
//!
//! [`Session::prompt_state`] returns a fresh [`PromptState`] snapshot; nothing is
//! pushed at the UI. Rust has no channel into JS (**D1**), and the widget
//! re-reads after every input anyway.
//!
//! `PromptState` carries only `String`, `Vec<String>`, `Option<String>` and a
//! C-like enum, so the `wasm_bindgen` mirror in `wasm_api/mirrors.rs` is a
//! field-by-field copy. The mirror has to exist because `wasm-bindgen` is
//! target-gated and this module is pure (invariant 1) — do not reach for
//! `serde` to avoid it.
//!
//! ## What is refused now and reserved for later
//!
//! Per **D12**, accepting an input later is backwards-compatible while removing
//! one is not, so each of these errors rather than guessing:
//!
//! - **An angle with no distance** (`<45`). The parser calls this a valid partial
//!   input, and it is — angle locked, length dragged — but the length comes from
//!   a cursor this layer cannot see. **Still reserved after `1.10`**, and
//!   deliberately: the sibling reservation below was redeemed because the
//!   *direction* can be handed in as one vector per pointer event, while this
//!   one needs the cursor's *position* while the angle is held, which is a
//!   different seam and a live constraint rather than a resolution.
//! - **A negative distance at a point prompt** (`-3`). It has an obvious
//!   reading — three metres the other way — and Rhino's is not certain to be
//!   that one, so it is refused and reserved (**D12**: accepting a form later
//!   is backwards-compatible, withdrawing one is not). `0` is accepted and
//!   answers with the base point.
//! - **A command name typed while another command is running.** Rhino nests
//!   commands; doing that needs a session stack, and a stack that has to
//!   unwind correctly is not something to bolt on beside an untested one.
//!
//! ## What was reserved and is now redeemed
//!
//! **A bare number at a point prompt** was refused here until `1.10` — "a length
//! along a locked direction, and there is no direction yet". Phase 3 built the
//! direction: `3.4`'s acquisition loop resolves the pointer to a snapped,
//! constrained point every move, and the delta from [`Session::last_point`] to
//! it is the rubber band on screen. So the reservation is spent, and typing
//! `3.5` at a point prompt is Rhino's aim-and-type: the point 3.5 along the band
//! (in the display unit, `1.7`).
//!
//! **The direction is told, never looked up** — [`Session::set_aim`], the same
//! seam and the same reason as [`Session::set_display_unit`]: this module holds
//! no camera, no snapper and no pointer, and every rule in it stays testable
//! without one. It is stored against the base point it was measured from, so a
//! band belonging to an older `last_point` is not spent on a newer one.

use super::parser::{self, Angle, Frame, Length, Origin, ParseError, ParsedInput};
use super::registry::{CommandId, Match, Registry, Resolution};
use crate::cplane::CPlane;
use crate::model::georef::MapConversion;
use crate::model::unit::Unit;
use crate::model::Document;
use crate::snap::SnapKindSet;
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
/// `Expect` lands on an existing mode rather than adding one. `1.10` is the
/// worked example of why that separation was worth keeping — "a point prompt
/// that also takes a bare number" turned out to need **no** new variant at all,
/// because the direction is state the session is told rather than a different
/// question being asked, so a prompt built before the row still accepts the
/// distance and no producer was touched.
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
    /// A bare number at a point prompt with no rubber band to walk along
    /// (`1.10`): the first pick of a command, or a pointer that has never been
    /// over the canvas.
    ///
    /// **The refusal that survived the reservation**, and its message says what
    /// supplies a direction rather than only that this one was not expected —
    /// the old wording ("expected a point, found `3.5`") described the input,
    /// which is the half the user could already see.
    DistanceWithoutDirection,
    /// A negative distance along the band (`-3`). Reserved rather than read as
    /// "three the other way" — see the module docs (**D12**).
    NegativeDistance {
        /// What was typed.
        text: String,
    },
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
    /// An `m`-prefixed point with no georeference to resolve it through
    /// (`TOOL-127`). Refused rather than read against an identity — an absent
    /// georeference is a fact, and silently treating the site as the world
    /// would state coordinates no survey agreed to. The message names
    /// `SiteLocation`, the command that supplies one.
    MapWithoutGeoref,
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
            Self::DistanceWithoutDirection => {
                f.write_str("a distance needs a direction: pick a point, then aim with the pointer")
            }
            Self::NegativeDistance { text } => {
                write!(f, "`{text}` is negative; aim the other way instead")
            }
            Self::LengthOutOfRange { text } => {
                write!(f, "`{text}` is too large to be a length")
            }
            Self::MapWithoutGeoref => f.write_str(
                "no georeference: set one with SiteLocation before typing map coordinates",
            ),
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
    ///
    /// **An armed one-shot snap override is acknowledged in this string**
    /// (`TOOL-223`): `end` at a point prompt leaves the message reading
    /// `End of line [End]`, the way Rhino's own prompt line shows the armed
    /// osnap. It rides the message rather than a field of its own because the
    /// `wasm_bindgen` mirror in `wasm_api/mirrors.rs` is an exhaustive struct
    /// literal owned by another row — a new field here would break that crate,
    /// and the acknowledgement is a *label*, which the message already is.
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

/// The rubber band as last reported: the base point it was measured from, and
/// the unit direction it points in (`1.10`).
///
/// **Both halves, because a direction alone cannot be told from a stale one.**
/// The base is compared against [`Session::last_point`] by exact equality, which
/// is identity rather than geometry: the two are copies of the same `DVec3`
/// unless a point has been taken since, and a band measured from a point that is
/// no longer the base is not this band. That is what stops a typed distance
/// spending a direction aimed during the *previous* command — `last_point`
/// outlives a command, and the band does not.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Aim {
    from: DVec3,
    direction: DVec3,
}

/// The running command and what has been collected for it.
#[derive(Clone, Debug)]
struct Active {
    id: CommandId,
    prompt: Option<Prompt>,
    options: Vec<CommandOption>,
}

/// The commands a headless driver may let a script start (`TOOL-295`), by
/// canonical name: exactly the tools the boundary's `command_registry`
/// registers (`register::<T>`), and **none of the performed specs** it inserts
/// beside them (`Undo`, `SelAll`, `ImportTerrain`, `Contour`, `Units`, …),
/// which no handler exists for outside the browser.
///
/// **Written here, beside the rule that consumes it, for the gate's own
/// reason.** The boundary's table is the one `TOOL-50`'s gate scans; this is
/// the same list read from the driver side, and the two are kept from
/// diverging by `crate/tests/registry_reachability.rs` — which builds the
/// boundary's registry *reproduced on the host* and asserts it applies clean —
/// and by the tests in this module, which assert every name here resolves to a
/// tool there and every performed name does not. A tool added to the product
/// is not script-runnable until this list names it, which is deliberate: the
/// list is the review point where "can be driven headlessly" is decided, not
/// defaulted.
///
/// Order is the boundary's registration order, for a reader diffing the two.
const SCRIPT_RUNNABLE: [&str; 21] = [
    "Line",
    "Polyline",
    "Rectangle",
    "Circle",
    "Box",
    "ExtrudeCrv",
    "Move",
    "Copy",
    "Rotate",
    "CPlane",
    "Offset",
    "Drape",
    "ContourLabel",
    "Wall",
    "Door",
    "Window",
    "Levels",
    "Distance",
    "Trim",
    "Extend",
    "RecipeEdit",
];

/// The modal command line.
///
/// Owns the registry, the active construction plane, the last point, the
/// display unit and the rubber band's direction, because those are exactly the
/// five pieces of state input resolution needs — and the last two are *told*
/// to it ([`Session::set_display_unit`], [`Session::set_aim`]) rather than read
/// off a document or a pointer it deliberately does not hold.
/// It does **not** own a `Document`: the caller applies
/// changes and tells this module the one document fact resolution needs, which
/// is what keeps the whole module testable without one.
#[derive(Clone, Debug)]
pub struct Session {
    registry: Registry,
    cplane: CPlane,
    display_unit: Unit,
    georef: Option<MapConversion>,
    active: Option<Active>,
    last_command: Option<CommandId>,
    last_point: Option<DVec3>,
    aim: Option<Aim>,
    /// The one-shot snap override last armed by a typed word (`TOOL-223`), if
    /// any. **State, not resolution**: this module *parses* `end` and records
    /// that `End` is armed; the pointer's `Acquire` owns actually capturing
    /// with it, and the boundary synchronises the two per pointer event.
    ///
    /// Held here, and cleared by exactly the events that end the pick it armed:
    /// an answered point ([`Session::answer_point`]), a new question
    /// ([`Session::ask`]), or the command ending ([`Session::finish`] /
    /// [`Session::cancel`]). Cleared nowhere else — not by a pointer move, a
    /// refusal, or a second typed word — so the override lives precisely from
    /// the keystroke to the pick, which is the whole of "next pick only": a
    /// one-shot that outlived the pick would be a sticky toggle, and this row
    /// refuses to build one.
    oneshot: Option<SnapKindSet>,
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
            georef: None,
            active: None,
            last_command: None,
            last_point: None,
            aim: None,
            oneshot: None,
            message: String::new(),
            candidates: Vec::new(),
            error: None,
        }
    }

    /// A session over `registry`, told everything `document` states about input
    /// resolution: the display unit an unsuffixed length is read in (`1.7`) and
    /// the georeference an `m`-prefixed survey coordinate resolves through
    /// (`TOOL-127`). [`Session::new`] plus [`Session::set_document_facts`], and
    /// the constructor a host driver wants (`TOOL-290`).
    ///
    /// **The document is borrowed for the call and not kept**, so the
    /// document-less design above is intact: every rule in this module is still
    /// reachable with no model, and the setters are still the primitive. What
    /// this adds is the one thing a `Session::new` cannot give — a caller with
    /// a decoded document in hand cannot forget a fact it does not know exists.
    /// A headless replay of a typed script (`TOOL-295`) constructing bare would
    /// read `3500` in a millimetre document as 3500 m and write geometry three
    /// orders of magnitude wrong with no refusal anywhere; the seat is right
    /// today only because `wasm_api/commands.rs#fn dispatch` pushes both facts
    /// on the one path that hands text to the parser.
    ///
    /// # The CPlane is deliberately not read from the document
    ///
    /// The session starts on [`CPlane::world`], and that is the honest answer
    /// rather than a gap: the **active** construction plane is session state,
    /// not document state (**D38** — it is outside the undo ring for the same
    /// reason), so there is nothing in a `Document` to read it from. What a
    /// document holds is *named* frames — its levels and its stored frames,
    /// [`Document::named_frames`] — and a driver that means to replay a script
    /// on one resolves it by name and says so:
    ///
    /// ```
    /// use aurora::command::registry::Registry;
    /// use aurora::command::session::Session;
    /// use aurora::model::{Document, Level};
    ///
    /// let mut document = Document::new();
    /// document.add_level(Level::new("Level 2", 3.0).expect("a finite elevation"));
    ///
    /// let mut session = Session::from_document(Registry::new(), &document);
    /// let frame = document.frame_named("Level 2").expect("the level just added");
    /// session.set_cplane(frame);
    /// assert_eq!(session.cplane().origin().z, 3.0);
    /// ```
    ///
    /// The refusal for a name nothing is called stays the caller's to word —
    /// `TOOL-289`'s seam, and the reason this takes no name itself: a seat logs
    /// and carries on, a script runner fails loudly naming the line.
    pub fn from_document(registry: Registry, document: &Document) -> Self {
        let mut session = Self::new(registry);
        session.set_document_facts(document);
        session
    }

    /// Tell the session every `Document` fact input resolution needs, in one
    /// call: [`Session::set_display_unit`] and [`Session::set_georef`].
    ///
    /// The two setters stay the primitive — a caller that has a unit and no
    /// document still calls one of them — and this exists so that the *set* of
    /// facts is written down in one place. The alternative is what the code
    /// looked like before `TOOL-290`: two adjacent pushes at the boundary, and
    /// a third fact one day added to one call site and not the other.
    ///
    /// **The CPlane is not one of these facts** — see
    /// [`Session::from_document`] — so calling this again mid-run cannot
    /// disturb the plane a `CPlane` command set, which is what makes it safe as
    /// the per-event refresh the seat does: idempotent, cheap, and correct
    /// after an undo, a load, `newDocument`, `Units` or `SiteLocation` without
    /// a producer having to know that list.
    pub fn set_document_facts(&mut self, document: &Document) {
        self.set_display_unit(document.display_unit());
        self.set_georef(document.georef().cloned());
    }

    /// The registry this session resolves against.
    pub const fn registry(&self) -> &Registry {
        &self.registry
    }

    /// What a headless host may let a script start (`TOOL-295`).
    ///
    /// **The session refuses nothing here; it advertises.** A headless driver
    /// — `aurora-service run` — holds no `App`, so the commands the boundary
    /// performs by method call (`Undo`, `SelAll`, `ImportTerrain`, `Contour`,
    /// `Units`, …) have no handler behind them, and a script line naming one
    /// would hang the coroutine: the session `Started` it, no tool answers, and
    /// the script stalls waiting for a prompt that never comes. The honest
    /// answer is given *before* the line is started, and this is the one place
    /// the boundary's own table is named beside the rule, so a command added
    /// there and not here is caught by the tests in this file, not by a stalled
    /// script.
    ///
    /// The rule is the runner's, restated: **a command is script-runnable iff a
    /// tool answers to it.** Everything else the registry resolves — the
    /// performed specs the boundary's `command_registry` inserts beside its
    /// `register::<T>` calls — is seat-only, and a driver refuses it by name
    /// rather than discovering the stall. The two seats each keep their half:
    /// the boundary keeps refusing to register a spec with no tool behind it
    /// (its "a name becomes typeable" rule), and this seam keeps a script from
    /// starting a performed command that looks, from the registry alone, like
    /// any other.
    pub fn script_runnable(&self, id: CommandId) -> bool {
        SCRIPT_RUNNABLE.iter().any(|name| {
            self.registry
                .get(id)
                .is_some_and(|spec| spec.name() == *name)
        })
    }

    /// The active construction plane.
    pub const fn cplane(&self) -> &CPlane {
        &self.cplane
    }

    /// Set the active construction plane.
    ///
    /// **The one writer, and since `5.1` it has one caller**:
    /// [`ToolRunner::commit`](super::tools::ToolRunner), applying the
    /// [`Effect::Context`](super::tools::Effect::Context) that
    /// [`CPlaneTool`](super::tools::CPlaneTool) reports. Until that row this
    /// setter had no caller outside its own tests — the plane was read
    /// everywhere and writable by nothing — which is the gap `5.1` closed.
    ///
    /// **Not in the undo ring** (D38): the CPlane is session-scoped drawing
    /// context, so `Ctrl+Z` after a `CPlane` command undoes what was drawn
    /// before it rather than the plane change. A tool that works from a face's
    /// plane, and a viewport that carries its own, arrive through here too.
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
    /// document (`wasm_api/commands.rs`) passes the fact in; a `Document`
    /// reference here would buy the same answer and cost that testability.
    ///
    /// Idempotent and cheap, so a caller may set it before every event rather
    /// than tracking the ways a document's unit can change — undo, a load, a new
    /// document and the `Units` command are all of them today, and a producer
    /// that read it once would have to be told about each.
    pub fn set_display_unit(&mut self, unit: Unit) {
        self.display_unit = unit;
    }

    /// The georeference an `m`-prefixed point resolves through (`TOOL-127`).
    ///
    /// **Told, not looked up**, exactly as [`Session::set_display_unit`] is and
    /// for the same reason: the conversion is a `Document` fact, and a module
    /// holding the document could not be tested without one. The boundary that
    /// holds the document (`wasm_api/commands.rs`) passes it in per event, on
    /// the one path that hands text to the parser. `None` is the honest state —
    /// a document with no georeference — and an `m`-point is then refused with
    /// [`SessionError::MapWithoutGeoref`] rather than resolved against an
    /// identity, which would state coordinates no survey agreed to.
    ///
    /// Cloned rather than referenced: the caller reads it off a document it
    /// borrows elsewhere, and a `&MapConversion` would tie the session's
    /// lifetime to that borrow for no benefit — the value is seven `f64`s and
    /// a name.
    pub fn set_georef(&mut self, georef: Option<MapConversion>) {
        self.georef = georef;
    }

    /// The georeference this session resolves `m`-points through, if it was
    /// told one.
    pub const fn georef(&self) -> Option<&MapConversion> {
        self.georef.as_ref()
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

    /// Tell the session which way the rubber band points, so a typed bare number
    /// is a distance along it (`1.10`).
    ///
    /// **Told, not looked up**, exactly as [`Session::set_display_unit`] is and
    /// for the same reason: the direction comes from the pointer, and a module
    /// that could see the pointer could not be tested without one. The boundary
    /// computes it once per pointer event — `command/acquire.rs#fn
    /// aim_direction`, over the point [`Acquire`](super::acquire::Acquire)
    /// already resolved for the preview — so this costs no acquisition of its
    /// own and nothing crosses per frame (invariant 6).
    ///
    /// `None` is "there is no band": no command asking for a point, the pointer
    /// off the canvas, or a delta too short to have a direction. Anything that
    /// cannot be normalised — a zero, a NaN, a magnitude outside the squaring
    /// range — is stored as `None` too rather than kept as a direction that
    /// would place a point somewhere arbitrary; the rule is
    /// `kernel::tol::unit`'s, and re-running it here means a caller passing an
    /// unnormalised delta gets the same answer as one passing a unit vector.
    ///
    /// The band is recorded against the **current** [`Session::last_point`], so
    /// it stops applying the moment another point is taken by any other route —
    /// see [`Aim`]. With no last point there is nothing to measure from, and the
    /// call is stored as `None`.
    pub fn set_aim(&mut self, direction: Option<DVec3>) {
        self.aim = match (
            self.last_point,
            direction.and_then(crate::kernel::tol::unit),
        ) {
            (Some(from), Some(direction)) => Some(Aim { from, direction }),
            _ => None,
        };
    }

    /// The direction a typed distance would run along — `None` when there is no
    /// live band, including when the one last reported belongs to an older
    /// [`Session::last_point`].
    pub fn aim(&self) -> Option<DVec3> {
        self.live_aim().map(|aim| aim.direction)
    }

    /// The one-shot snap override armed by a typed word (`TOOL-223`), if any:
    /// `end` at a point prompt leaves `Some(End)` here until the pick it armed.
    ///
    /// **Read, never consumed, by the boundary** (`wasm_api/pointer.rs`): the
    /// pointer path re-arms its `Acquire` from this on every event, because the
    /// override's lifetime is *this record's* — from the keystroke to the pick
    /// — while the `Acquire`'s copy is spent by every single snap query,
    /// preview included. Re-arming per event is what lets the preview show the
    /// override on every move and still have it armed for the click; consuming
    /// here would spend it on the first preview and unarm the pick itself.
    pub const fn oneshot(&self) -> Option<SnapKindSet> {
        self.oneshot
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
    ///
    /// **A new question retires a pending one-shot override** (`TOOL-223`):
    /// the pick the override armed is the one this question replaces, so the
    /// persistent set answers the next one. Rhino's rule — a one-shot covers
    /// exactly one pick.
    pub fn ask(&mut self, prompt: Prompt) -> bool {
        let Some(active) = self.active.as_mut() else {
            return false;
        };
        self.oneshot = None;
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
        self.oneshot = None;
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
    ///
    /// Escape also retires a pending one-shot override (`TOOL-223`): the pick
    /// it armed is being abandoned, so nothing stays armed waiting to fire on
    /// the next command's first pick — a shot that survived a cancel would be
    /// exactly the sticky state this row exists to prevent.
    pub fn cancel(&mut self) -> Reply {
        self.oneshot = None;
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
    ///
    /// **An armed one-shot override is acknowledged in the message**
    /// (`TOOL-223`): `end` at a point prompt leaves it reading
    /// `End of line [End]`, the way Rhino's own prompt line shows the armed
    /// osnap — an armed override the user cannot see would read as a snap
    /// misfiring when the pick captures nothing else. The suffix is composed
    /// here rather than stored, so it can never drift from the record it
    /// acknowledges: cleared record, plain message, automatically.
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
            message: self.acknowledged_message(),
            keywords: prompt.map(|p| p.keywords().to_vec()).unwrap_or_default(),
            default_keyword: prompt.and_then(Prompt::default_keyword).map(str::to_string),
            candidates: self.candidates.clone(),
            error: self.error.clone(),
        }
    }

    /// The message as the widget shows it: the prompt text, with the armed
    /// one-shot override's kinds in brackets when one is armed (`TOOL-223`).
    fn acknowledged_message(&self) -> String {
        let Some(kinds) = self.oneshot else {
            return self.message.clone();
        };
        let names: Vec<&str> = kinds.iter().map(|kind| kind.oneshot_words()[0]).collect();
        format!("{} [{}]", self.message, names.join("+"))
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
                // A number at a point prompt is a length along the rubber
                // band's direction -- Rhino's aim-and-type, and the reservation
                // `1.1` left that `1.10` redeems. See the module docs.
                Expect::Point => self.answer_distance(length, text),
                Expect::Keyword => self.reject(SessionError::Unexpected {
                    expected: expect,
                    text: text.trim().to_string(),
                }),
            },
        }
    }

    /// Resolve a typed word against the pending prompt's keywords.
    ///
    /// **At a point prompt, a word the keywords do not claim is tried as a
    /// one-shot snap override first** (`TOOL-223`): `end` arms `End` for the
    /// next pick and is answered with [`Reply::Noop`] — the prompt is *not*
    /// consumed, because the override answers nothing; it shapes the pick the
    /// prompt is still waiting for. The keywords win ties by checking first:
    /// a prompt whose own keyword is `end` answers the keyword, exactly as
    /// Rhino's one-shots lose to a prompt's explicit options. A word that is
    /// neither still errors as before.
    fn answer_keyword(&mut self, token: &str, expect: Expect) -> Reply {
        let keywords = self.pending_keywords();
        if keywords.is_empty() {
            return self.answer_word(token, expect);
        }
        match super::registry::match_prefix(token, &keywords) {
            Match::Unique(index) => self.answer(Answer::Keyword(keywords[index].clone())),
            Match::Ambiguous(indices) => {
                let candidates: Vec<String> =
                    indices.iter().map(|&i| keywords[i].clone()).collect();
                self.candidates = candidates.clone();
                self.reject(SessionError::AmbiguousKeyword { candidates })
            }
            // Not a keyword: still maybe a one-shot override.
            Match::Unknown => self.answer_word(token, expect),
        }
    }

    /// A word that is none of the prompt's keywords: a one-shot snap override
    /// at a point prompt (`TOOL-223`), an error anywhere else.
    ///
    /// **The override can only be armed at a point prompt, and that is the
    /// semantics, not a limitation.** A one-shot shapes a *pick*; typed input
    /// is a resolution the snapper never sees, so arming at a number or
    /// keyword prompt would record a shot no pick could ever spend — a shot
    /// that then fired on the *next* point prompt's first pick, commands
    /// later, is exactly the sticky behaviour this row refuses. Refused there
    /// with [`SessionError::Unexpected`], like any other wrong-shaped word.
    fn answer_word(&mut self, token: &str, expect: Expect) -> Reply {
        if expect == Expect::Point {
            if let Some(kind) = SnapKindSet::oneshot_kind(token) {
                self.oneshot = Some(SnapKindSet::EMPTY.with(kind));
                // Acknowledged, not answered: the prompt still waits for the
                // point the override shapes. `Noop` leaves the mode untouched
                // and the error clear, and `prompt_state` shows the armed
                // kinds in the message until the pick.
                return Reply::Noop;
            }
        }
        if self.pending_keywords().is_empty() {
            self.reject(SessionError::Unexpected {
                expected: expect,
                text: token.to_string(),
            })
        } else {
            self.reject(SessionError::UnknownKeyword {
                token: token.to_string(),
            })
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
    /// the frame and origin — except in the map frame, whose components are
    /// already CRS metres and skip the display-unit scale entirely.
    ///
    /// The order matters and is not arbitrary. A CPlane rotation and a relative
    /// offset are both linear, so scaling after would give the same numbers
    /// today — but the scale belongs to the *input*, not to the geometry, and
    /// applying it before [`Session::place`] keeps every metre that reaches the
    /// frame math a real metre. Invariant 5 stays a property of one function.
    ///
    /// The map branch is why the scale is not unconditional: `m512400,6179900`
    /// under a millimetre document is not 512 km away, it is the survey
    /// coordinate it says — projected coordinates are measured in the CRS's
    /// own length unit, and the display unit has no say over them. Only the
    /// finiteness rule is shared, for `Session::metres`'s reason: a non-finite
    /// coordinate must not reach the kernel however it was typed. The
    /// conversion itself is [`Session::place`]'s, which also holds the
    /// georeference's refusal and the relative case.
    fn resolve_point(
        &self,
        coords: [Length; 3],
        frame: Frame,
        origin: Origin,
    ) -> Result<DVec3, SessionError> {
        let metres = match frame {
            Frame::Map => {
                let projected = DVec3::new(
                    coords[0].magnitude(),
                    coords[1].magnitude(),
                    coords[2].magnitude(),
                );
                if !projected.is_finite() {
                    return Err(SessionError::LengthOutOfRange {
                        text: coords
                            .iter()
                            .map(|c| format!("{:?}", c.magnitude()))
                            .collect::<Vec<_>>()
                            .join(","),
                    });
                }
                projected
            }
            _ => DVec3::new(
                self.metres(coords[0])?,
                self.metres(coords[1])?,
                self.metres(coords[2])?,
            ),
        };
        self.place(metres, frame, origin)
    }

    /// Place a point already in metres, in the frame and origin it was typed
    /// with.
    ///
    /// Five cases, and the two relative ones are why this is not just a call to
    /// `CPlane::to_world`:
    ///
    /// | frame | origin | result |
    /// | --- | --- | --- |
    /// | world | absolute | the components, untouched |
    /// | cplane | absolute | `cplane.to_world(v)` |
    /// | map | absolute | `model_from_map(v)` |
    /// | world | relative | `last + v` |
    /// | cplane | relative | `last +` v rotated into the plane's axes |
    /// | map | relative | `last + (model_from_map(v) − model_from_map(0))` |
    ///
    /// `Frame::World` bypasses the plane rather than resolving against
    /// `CPlane::world()`, so `w1,2` and `1,2` stay distinguishable once a plane
    /// is set. The relative CPlane delta goes through
    /// `CPlane::to_world_transform().transform_vector3`, which applies the
    /// rotation without the translation — subtracting the origin back off
    /// `to_world` would give the same vector in exact arithmetic but lose
    /// precision at site scale, where the origin is large and the delta is not.
    ///
    /// `Frame::Map` converts through the georeference here rather than in
    /// [`Session::resolve_point`], because the two origins convert differently:
    /// an absolute survey coordinate goes through `model_from_map` whole,
    /// while a relative one is a *delta* — its components carry the 1e6-scale
    /// translation the delta does not have. The linear part of the conversion
    /// (`model_from_map(v) − model_from_map(0)`, the rotation and scale with no
    /// translation) is the exact map-frame counterpart of the CPlane delta
    /// case, and it keeps a relative survey input's accuracy at the
    /// georeference's own rather than at the projected frame's 1e-10 m.
    fn place(&self, coords: DVec3, frame: Frame, origin: Origin) -> Result<DVec3, SessionError> {
        let map_delta = |georef: &MapConversion| {
            georef.model_from_map(coords) - georef.model_from_map(DVec3::ZERO)
        };
        match origin {
            Origin::Absolute => Ok(match frame {
                Frame::World => coords,
                Frame::Cplane => self.cplane.to_world(coords),
                Frame::Map => self
                    .georef
                    .as_ref()
                    .ok_or(SessionError::MapWithoutGeoref)?
                    .model_from_map(coords),
            }),
            Origin::Relative => {
                let last = self.last_point.ok_or(SessionError::NoLastPoint)?;
                let delta = match frame {
                    Frame::World => coords,
                    Frame::Cplane => self.cplane.to_world_transform().transform_vector3(coords),
                    Frame::Map => {
                        map_delta(self.georef.as_ref().ok_or(SessionError::MapWithoutGeoref)?)
                    }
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

    /// Aim-and-type (`1.10`): a bare number at a point prompt is a distance
    /// along the rubber band, from the point the band starts at.
    ///
    /// **No frame and no origin are involved**, which is why this is not a call
    /// to [`Session::place`]: the direction arrived as a *world* vector with
    /// every constraint already applied by the acquisition loop, so an Ortho'd
    /// band walks its axis and a CPlane rotation is already in the vector.
    /// Re-deriving either here would be a second copy of a rule that lives in
    /// `command/acquire.rs` and `command/constraint.rs`.
    ///
    /// The length is [`Session::metres`]'s, so `3500` under a millimetre
    /// document is 3.5 m and `3500mm` still is (`1.7`) — a typed distance reads
    /// exactly like every other typed length, which is the whole of this row's
    /// `1.7` dependency.
    ///
    /// **The band is re-seated on the point just taken.** The cursor has not
    /// moved, so the direction from the new base to it is the one just spent,
    /// and typing `3.5` twice walks two spans — Rhino's behaviour, and it costs
    /// nothing to hold because the next pointer move overwrites it anyway.
    fn answer_distance(&mut self, length: Length, text: &str) -> Reply {
        let Some(aim) = self.live_aim() else {
            return self.reject(SessionError::DistanceWithoutDirection);
        };
        let distance = match self.metres(length) {
            Ok(metres) => metres,
            Err(error) => return self.reject(error),
        };
        if distance < 0.0 {
            return self.reject(SessionError::NegativeDistance {
                text: text.trim().to_string(),
            });
        }
        let point = aim.from + aim.direction * distance;
        let reply = self.answer_point(point);
        self.aim = Some(Aim {
            from: point,
            direction: aim.direction,
        });
        reply
    }

    /// The band, if the one last reported is still the one hanging off
    /// [`Session::last_point`]. See [`Aim`] for why the base is compared.
    fn live_aim(&self) -> Option<Aim> {
        self.aim.filter(|aim| Some(aim.from) == self.last_point)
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
        // The pick the override armed just happened (`TOOL-223`): the shot is
        // spent and the persistent set answers whatever comes next. Cleared
        // here rather than at the pointer, so a pick that *refused* to resolve
        // (a kernel refusal reaching the tool) still spends it — the user
        // aimed and clicked, and the miss is not a second shot.
        self.oneshot = None;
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

    // -- resolution: the map frame (`TOOL-127`) -----------------------------

    use crate::model::georef::ProjectedCrs;

    /// A realistic georeference, rotated and scaled so no component of the
    /// conversion is trivial: UTM 32N-ish, 0.3 rad off grid north, a 0.9996
    /// scale factor and a height offset.
    fn georef() -> MapConversion {
        MapConversion::with_rotation(
            ProjectedCrs::from_epsg(25832),
            512_345.678,
            6_179_876.543,
            42.5,
            0.3,
            0.999_6,
        )
        .expect("a realistic georeference must be constructible")
    }

    /// The row: a survey coordinate typed at a point prompt lands at the model
    /// point the georeference states for it — within the conversion's own
    /// round-trip tolerance, which `model_from_map` documents as ~1e-10 m at a
    /// 1e6 m easting (four orders above the kernel's 1e-7 m linear tolerance,
    /// and the accuracy accepted by typing in projected space at all).
    #[test]
    fn a_map_point_resolves_through_the_georeference() {
        let mut session = session();
        session.set_georef(Some(georef()));
        // A CPlane set on purpose: the map frame bypasses it exactly as the
        // world frame does.
        session.set_cplane(rotated());
        awaiting_point(&mut session);
        let typed = DVec3::new(512_400.0, 6_179_900.0, 45.0);
        let point = answered_point(&mut session, "m512400,6179900,45");
        let expected = georef().model_from_map(typed);
        assert!(
            (point - expected).length() <= 1e-9,
            "{point} is not model_from_map({typed}) = {expected}"
        );
        // And it is genuinely not the world reading of the same numbers.
        assert!(!close(point, typed));
    }

    /// A 2-D map input lands on the survey's height datum — z is the
    /// georeference's `orthogonal_height`, not model zero.
    #[test]
    fn a_two_component_map_point_lands_on_the_datum() {
        let mut session = session();
        session.set_georef(Some(georef()));
        awaiting_point(&mut session);
        let point = answered_point(&mut session, "m512400,6179900");
        let expected = georef().model_from_map(DVec3::new(512_400.0, 6_179_900.0, 0.0));
        assert!((point - expected).length() <= 1e-9, "{point}");
    }

    /// The display unit has no say over projected coordinates, whose length
    /// unit the CRS declares: `m512400,6179900` under a millimetre document is
    /// not 512 km away in model space.
    #[test]
    fn a_map_point_ignores_the_display_unit() {
        let mut session = session();
        session.set_georef(Some(georef()));
        session.set_display_unit(Unit::Millimetre);
        awaiting_point(&mut session);
        let point = answered_point(&mut session, "m512400,6179900,45");
        let expected = georef().model_from_map(DVec3::new(512_400.0, 6_179_900.0, 45.0));
        assert!(
            (point - expected).length() <= 1e-9,
            "a millimetre document moved the survey point: {point}"
        );
    }

    /// A relative map input is a *delta*: the typed survey coordinate
    /// difference, carried through only the linear part of the conversion
    /// (rotation and scale — never the 1e6-magnitude translation), measured
    /// from the last point. That is what "one survey metre east of the last
    /// point" means under a rotated site grid.
    #[test]
    fn a_relative_map_point_offsets_from_the_last_point() {
        let mut session = session();
        session.set_georef(Some(georef()));
        awaiting_point(&mut session);
        let first = answered_point(&mut session, "m512400,6179900,45");
        session.ask(Prompt::point("End of line"));
        let second = answered_point(&mut session, "rm1,1,1");
        // One survey metre per axis from the first point, through the linear
        // part only: the difference of the two model points the georeference
        // states, one survey metre apart.
        let expected = first + georef().model_from_map(DVec3::new(1.0, 1.0, 1.0))
            - georef().model_from_map(DVec3::ZERO);
        // 1e-9 rather than tighter: the *assertion* subtracts two
        // 1e6-magnitude conversions, f64's own cancellation at the round-trip
        // cost `model_from_map` documents. The resolution under test takes the
        // small-magnitude path and is far tighter than the check can be.
        assert!(
            (second - expected).length() <= 1e-9,
            "{second} is not one survey metre per axis from {first}"
        );
        // The distinguishing property: it moved from the first point by about
        // a survey metre per axis (length ~sqrt(3) at scale ~1), not an
        // absolute reading of `1,1,1`.
        let step = (second - first).length();
        assert!((step - 3.0_f64.sqrt()).abs() <= 1e-3, "step {step}");
    }

    /// An `m`-point with no georeference is refused, the refusal names the
    /// command that supplies one, and the prompt survives for the next input.
    #[test]
    fn a_map_point_without_a_georeference_is_refused_naming_sitelocation() {
        let mut session = session();
        awaiting_point(&mut session);
        let reply = input(&mut session, "m512400,6179900");
        assert_eq!(reply, Reply::Rejected(SessionError::MapWithoutGeoref));
        let message = SessionError::MapWithoutGeoref.to_string();
        assert!(
            message.contains("SiteLocation"),
            "the refusal must name the command that sets a georeference: {message}"
        );
        // Refusing must not have consumed the prompt.
        assert_eq!(session.mode(), Mode::AwaitingPoint);
        // And a model-space point still works right after.
        assert!(close(
            answered_point(&mut session, "1,2,3"),
            DVec3::new(1.0, 2.0, 3.0)
        ));
    }

    /// The georef is told, never looked up: a session told nothing behaves
    /// exactly as one whose document carries none, and clearing it refuses
    /// again — the undo / new-document path the per-event push exists for.
    #[test]
    fn the_georef_is_told_and_can_be_withdrawn() {
        let mut session = session();
        assert_eq!(session.georef(), None);
        awaiting_point(&mut session);
        session.set_georef(Some(georef()));
        assert!(session.georef().is_some());
        answered_point(&mut session, "m512400,6179900,45");
        session.ask(Prompt::point("End of line"));
        session.set_georef(None);
        assert_eq!(
            input(&mut session, "m512400,6179900"),
            Reply::Rejected(SessionError::MapWithoutGeoref)
        );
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

    // -- aim and type: a bare number is a distance along the band (`1.10`) --

    /// The base point every aim-and-type test measures from. Away from the
    /// origin in all three components, so a resolution that dropped the base or
    /// re-framed the direction lands somewhere visibly wrong.
    const BASE: DVec3 = DVec3::new(1.0, 2.0, 3.0);

    /// A session at a point prompt with [`BASE`] taken and a band aimed along
    /// `direction` — the state the pointer leaves behind on every move while a
    /// command is asking for its second point.
    fn aiming(direction: DVec3) -> Session {
        let mut session = session();
        session.set_last_point(BASE);
        session.set_aim(Some(direction));
        assert!(matches!(input(&mut session, "Line"), Reply::Started(_)));
        assert!(session.ask(Prompt::point("Next point of line")));
        session
    }

    /// **The row.** Aim with the pointer, type the length: the answer is the
    /// point that far along the band, and it becomes the last point like any
    /// other pick.
    #[test]
    fn a_typed_number_walks_the_band() {
        let mut session = aiming(DVec3::Y);
        let point = answered_point(&mut session, "4");
        assert!(close(point, BASE + 4.0 * DVec3::Y), "{point}");
        assert_eq!(session.last_point(), Some(point));
    }

    /// The direction is a **world** vector with the constraints already in it,
    /// so the CPlane does not get a second say: aiming along world X under a
    /// rotated plane walks world X, not the plane's.
    ///
    /// This is what makes `Session::answer_distance` not a call to
    /// `Session::place` — a frame applied here would be `command/acquire.rs`'s
    /// rotation applied twice.
    #[test]
    fn the_band_is_walked_in_world_space_whatever_the_cplane_is() {
        let cplane = rotated();
        let mut session = aiming(DVec3::X);
        session.set_cplane(cplane);
        let point = answered_point(&mut session, "5");
        assert!(close(point, BASE + 5.0 * DVec3::X), "{point}");
        assert!(
            !close(point, BASE + 5.0 * cplane.x_axis()),
            "the plane's X axis is a different direction, and not this one"
        );
    }

    /// Whatever length the caller's delta had, the distance typed is the
    /// distance walked: the session normalises what it is told, so a boundary
    /// that hands over a raw base-to-pointer delta cannot scale every typed
    /// number by the cursor's distance.
    #[test]
    fn the_band_direction_is_normalised_whatever_the_caller_passes() {
        let mut long = aiming(DVec3::Y * 7.0);
        let mut unit = aiming(DVec3::Y);
        assert_eq!(long.aim(), unit.aim());
        assert!(close(
            answered_point(&mut long, "4"),
            answered_point(&mut unit, "4")
        ));
    }

    /// A typed distance is a typed length (`1.7`): unsuffixed it reads in the
    /// display unit, suffixed it is not converted twice. Without this the row
    /// would ship the 1000x trap a second way.
    #[test]
    fn a_typed_distance_reads_in_the_display_unit() {
        let mut session = aiming(DVec3::Y);
        session.set_display_unit(Unit::Millimetre);
        let bare = answered_point(&mut session, "3500");
        assert!(
            close(bare, BASE + 3.5 * DVec3::Y),
            "3500 under a millimetre document is 3.5 m, got {bare}"
        );

        let mut suffixed = aiming(DVec3::Y);
        suffixed.set_display_unit(Unit::Millimetre);
        assert!(close(answered_point(&mut suffixed, "3500mm"), bare));
    }

    /// No band, no distance — and the message names what would supply one.
    /// Refusing must not consume the prompt: the user is still being asked for
    /// the same point.
    #[test]
    fn a_typed_distance_needs_a_band() {
        // A direction with nothing to measure it from is not a band.
        let mut no_point = session();
        no_point.set_aim(Some(DVec3::Y));
        assert_eq!(no_point.aim(), None);
        awaiting_point(&mut no_point);
        assert_eq!(
            input(&mut no_point, "4"),
            Reply::Rejected(SessionError::DistanceWithoutDirection)
        );
        assert_eq!(no_point.mode(), Mode::AwaitingPoint);

        // And a base point with no direction is not one either.
        let mut no_aim = session();
        no_aim.set_last_point(BASE);
        awaiting_point(&mut no_aim);
        assert_eq!(
            input(&mut no_aim, "4"),
            Reply::Rejected(SessionError::DistanceWithoutDirection)
        );
    }

    /// A band hangs off the point it was measured from, so taking a point by any
    /// other route retires it. Without this, `last_point` outliving a command
    /// would let the *previous* command's aim place a point in the next one,
    /// with no rubber band on screen to explain where it went.
    #[test]
    fn a_band_from_an_older_point_is_not_spent_on_a_newer_one() {
        let mut session = aiming(DVec3::Y);
        answered_point(&mut session, "w9,9,9");
        assert_eq!(session.aim(), None, "the band was measured from elsewhere");
        assert!(session.ask(Prompt::point("Next point of line")));
        assert_eq!(
            input(&mut session, "4"),
            Reply::Rejected(SessionError::DistanceWithoutDirection)
        );
    }

    /// The cursor has not moved, so the band still points the same way from the
    /// point just taken: typing `4` twice walks two spans. Rhino's behaviour,
    /// and the reason the band is re-seated rather than cleared.
    #[test]
    fn a_second_typed_distance_continues_along_the_band() {
        let mut session = aiming(DVec3::Y);
        answered_point(&mut session, "4");
        assert!(session.ask(Prompt::point("Next point of line")));
        let second = answered_point(&mut session, "4");
        assert!(close(second, BASE + 8.0 * DVec3::Y), "{second}");
    }

    /// A negative distance is refused and reserved (**D12**): "three the other
    /// way" is an obvious reading and not certainly the right one, and a form
    /// accepted later breaks nobody. Zero is accepted and answers the base
    /// point, which is what "no distance along the band" means.
    #[test]
    fn a_negative_distance_is_refused_and_reserved() {
        let mut session = aiming(DVec3::Y);
        assert_eq!(
            input(&mut session, "-3"),
            Reply::Rejected(SessionError::NegativeDistance {
                text: "-3".to_string()
            })
        );
        assert_eq!(session.mode(), Mode::AwaitingPoint);
        assert_eq!(session.last_point(), Some(BASE), "and nothing was taken");

        let zero = answered_point(&mut session, "0");
        assert!(close(zero, BASE), "{zero}");
    }

    /// A delta with no usable direction leaves no band at all, rather than a
    /// direction that would place the point somewhere arbitrary. The rule is
    /// `kernel::tol::unit`'s; what is asserted here is that this module runs it.
    #[test]
    fn a_direction_that_cannot_be_normalised_leaves_no_band() {
        for bad in [
            DVec3::ZERO,
            DVec3::new(f64::NAN, 0.0, 0.0),
            DVec3::new(f64::INFINITY, 0.0, 0.0),
        ] {
            let mut session = aiming(bad);
            assert_eq!(session.aim(), None, "{bad} is not a direction");
            assert_eq!(
                input(&mut session, "4"),
                Reply::Rejected(SessionError::DistanceWithoutDirection)
            );
        }
    }

    /// The status bar's angle and the command line's `<45` are the same
    /// convention, asserted against the resolver itself rather than by reading
    /// both: `command/acquire.rs#fn plan_angle` measures in the CPlane's XY from
    /// its X axis counter-clockwise, which is exactly how
    /// [`Session::resolve_polar`] builds the point. `1.9` could not make this
    /// check, because the angle then lived in a `#[cfg(target_arch = "wasm32")]`
    /// module where no test compiles (**D40**).
    #[test]
    fn the_readout_angle_agrees_with_typed_polar_input() {
        let cplane = rotated();
        let tol = Tolerance::default();
        for degrees in [0.0, 30.0, 45.0, 90.0, 180.0, 270.5] {
            let mut session = session();
            session.set_cplane(cplane);
            session.set_last_point(BASE);
            awaiting_point(&mut session);
            let point = answered_point(&mut session, &format!("r7.5<{degrees}"));
            let angle = crate::command::acquire::plan_angle(
                cplane.from_world(BASE),
                cplane.from_world(point),
                &tol,
            )
            .expect("7.5 m is a direction");
            assert!(
                (angle - degrees).abs() <= 1e-9,
                "typed {degrees}, read back {angle}"
            );
        }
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

    // -- construction from a document (`TOOL-290`) ---------------------------

    /// The `Line` half of [`session`]'s registry — enough to start a command
    /// and be asked a question, which is all this section needs: what a
    /// document wires is *resolution*, never the name table.
    fn registry() -> Registry {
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
    }

    /// A millimetre, georeferenced document — both facts non-default, so a
    /// constructor that wires neither is distinguishable from one that wires
    /// both.
    fn site_document() -> Document {
        let mut document = Document::new();
        document.set_display_unit(Unit::Millimetre);
        document.set_georef(Some(georef()));
        document
    }

    #[test]
    fn from_document_wires_every_fact_input_resolution_reads() {
        let document = site_document();
        let wired = Session::from_document(registry(), &document);
        assert_eq!(wired.display_unit(), document.display_unit());
        assert_eq!(wired.georef(), document.georef());
        // The hole this constructor closes, stated as the contrast: a session
        // built bare over the same document reads metres and refuses survey
        // coordinates, and nothing anywhere says so.
        let bare = Session::new(registry());
        assert_eq!(bare.display_unit(), Unit::Metre);
        assert_eq!(bare.georef(), None);
    }

    /// The wiring is only worth anything if it reaches *resolution*, so this
    /// asserts the answers rather than the accessors: the same two inputs the
    /// `1.7` and `TOOL-127` families pin, over a session nobody pushed a fact
    /// into after construction — which is exactly a headless driver's shape.
    #[test]
    fn a_session_wired_from_a_document_resolves_input_in_its_units_and_frame() {
        let document = site_document();
        let mut session = Session::from_document(registry(), &document);

        awaiting_point(&mut session);
        let point = answered_point(&mut session, "w3500,0,0");
        assert!(close(point, DVec3::new(3.5, 0.0, 0.0)), "{point}");

        assert!(session.ask(Prompt::number("Height")));
        let height = answered_number(&mut session, "2400");
        assert!(near(height, 2.4), "2400 mm answered {height} m");

        assert!(session.ask(Prompt::point("Survey point")));
        let survey = answered_point(&mut session, "m512400,6179900,45");
        let expected = georef().model_from_map(DVec3::new(512_400.0, 6_179_900.0, 45.0));
        assert!((survey - expected).length() <= 1e-9, "{survey}");
    }

    /// The CPlane is **not** one of the facts (D38: the active plane is session
    /// state), so the refresh a per-event caller makes cannot walk over a plane
    /// a `CPlane` command just set — the defect a `set_cplane(CPlane::world())`
    /// inside this call would be.
    #[test]
    fn set_document_facts_follows_the_document_and_leaves_the_plane_alone() {
        let mut document = Document::new();
        let mut session = Session::from_document(registry(), &document);
        session.set_cplane(rotated());

        for unit in Unit::ALL {
            document.set_display_unit(unit);
            session.set_document_facts(&document);
            assert_eq!(session.display_unit(), unit);
            assert_eq!(
                session.cplane().origin(),
                rotated().origin(),
                "{unit:?} moved the construction plane"
            );
        }
        // And the georeference follows in both directions, including back to
        // `None` — the honest state a document with no survey has.
        document.set_georef(Some(georef()));
        session.set_document_facts(&document);
        assert_eq!(session.georef(), Some(&georef()));
        document.set_georef(None);
        session.set_document_facts(&document);
        assert_eq!(session.georef(), None);
    }

    /// A default document states the defaults [`Session::new`] already had, so
    /// wiring changes nothing for the metre, unsurveyed case — the property that
    /// lets every existing caller move to this constructor without re-reading
    /// its own tests.
    #[test]
    fn a_session_wired_from_a_default_document_is_a_bare_session() {
        let bare = Session::new(registry());
        let wired = Session::from_document(registry(), &Document::new());
        assert_eq!(wired.display_unit(), bare.display_unit());
        assert_eq!(wired.georef(), bare.georef());
        assert_eq!(wired.cplane().origin(), bare.cplane().origin());
        assert_eq!(wired.mode(), Mode::Idle);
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

    /// The kinds still do not mix — with one change since `1.10`: a number at a
    /// point prompt is no longer "not a point", it is a distance along a band
    /// that is not there yet, and the message says so.
    #[test]
    fn a_number_needs_a_band_at_a_point_prompt_and_a_point_is_refused_at_a_number_prompt() {
        let mut session = session();
        awaiting_point(&mut session);
        assert_eq!(
            input(&mut session, "5"),
            Reply::Rejected(SessionError::DistanceWithoutDirection)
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

    // -- one-shot snap overrides at point prompts (`TOOL-223`) ---------------

    /// **The row, at the session layer.** `end` at a point prompt arms `End`
    /// for the next pick and answers `Noop` — the prompt is not consumed,
    /// because the override shapes the pick it is still waiting for. The
    /// message acknowledges the armed override, and answering the point
    /// restores the un-annotated message.
    #[test]
    fn a_typed_oneshot_arms_the_kind_for_the_next_pick_only() {
        let mut session = session();
        awaiting_point(&mut session);

        assert_eq!(
            input(&mut session, "end"),
            Reply::Noop,
            "armed, not answered"
        );
        assert_eq!(
            session.mode(),
            Mode::AwaitingPoint,
            "still waiting for the point"
        );
        assert_eq!(
            session.oneshot(),
            Some(crate::snap::SnapKindSet::EMPTY.with(crate::snap::SnapKind::End)),
        );
        assert_eq!(
            session.prompt_state().message,
            "Start of line [end]",
            "the prompt acknowledges the armed override"
        );

        session.ask(Prompt::point("End of line"));
        answered_point(&mut session, "1,2,3");
        assert_eq!(session.oneshot(), None, "the pick spent it");
        assert_eq!(
            session.prompt_state().message,
            "End of line",
            "and the annotation is gone — the plain prompt text is what remains"
        );
    }

    /// Every documented word arms its kind, case-insensitively.
    #[test]
    fn the_documented_set_arms_its_kind() {
        use crate::snap::SnapKind;
        for (word, kind) in [
            ("end", SnapKind::End),
            ("mid", SnapKind::Mid),
            ("cen", SnapKind::Center),
            ("quad", SnapKind::Quadrant),
            ("perp", SnapKind::Perpendicular),
            ("tan", SnapKind::Tangent),
            ("near", SnapKind::Near),
            ("END", SnapKind::End),
            ("Mid", SnapKind::Mid),
        ] {
            let mut session = session();
            awaiting_point(&mut session);
            assert_eq!(input(&mut session, word), Reply::Noop, "`{word}`");
            assert_eq!(
                session.oneshot(),
                Some(crate::snap::SnapKindSet::EMPTY.with(kind)),
                "`{word}`"
            );
        }
    }

    /// A keyword of the prompt beats a one-shot word: with `End` a keyword of
    /// the running prompt, typing `end` answers the keyword — Rhino's rule
    /// that a prompt's own options outrank the one-shots.
    #[test]
    fn a_prompt_keyword_outranks_the_oneshot_word() {
        let mut session = session();
        assert!(matches!(input(&mut session, "Line"), Reply::Started(_)));
        session.ask(Prompt::point("Next point").keyword("End"));
        assert_eq!(
            input(&mut session, "end"),
            Reply::Answered(Answer::Keyword("End".to_string())),
        );
        assert_eq!(session.oneshot(), None, "nothing armed");
    }

    /// A prefix of a one-shot word is not one: `e` arms nothing, because the
    /// word vocabulary is exact — the abbreviation space belongs to the
    /// prompt's keywords, and a token that abbreviated both would be
    /// unresolvable.
    #[test]
    fn a_prefix_of_a_oneshot_word_arms_nothing() {
        let mut session = session();
        awaiting_point(&mut session);
        assert_eq!(
            input(&mut session, "e"),
            Reply::Rejected(SessionError::Unexpected {
                expected: Expect::Point,
                text: "e".to_string()
            }),
        );
        assert_eq!(session.oneshot(), None);
    }

    /// **The override can only be armed at a point prompt** — a number or
    /// keyword prompt resolves through no snapper, so a shot armed there
    /// would wait to fire on a later command's first pick: the sticky state
    /// this row refuses. Refused with the same error any wrong-shaped word
    /// gets, and the prompt survives.
    #[test]
    fn a_oneshot_word_off_a_point_prompt_is_refused() {
        let mut session = session();
        assert!(matches!(input(&mut session, "Line"), Reply::Started(_)));
        session.ask(Prompt::number("Height"));
        assert_eq!(
            input(&mut session, "end"),
            Reply::Rejected(SessionError::Unexpected {
                expected: Expect::Number,
                text: "end".to_string()
            }),
        );
        assert_eq!(session.oneshot(), None);
        assert_eq!(session.mode(), Mode::AwaitingNumber, "the prompt survives");

        session.ask(Prompt::new("Continue", Expect::Keyword).keyword("Yes"));
        assert_eq!(
            input(&mut session, "near"),
            Reply::Rejected(SessionError::UnknownKeyword {
                token: "near".to_string()
            }),
        );
        assert_eq!(session.oneshot(), None);
    }

    /// A second word re-arms: `end` then `mid` arms `Mid`, not both — one
    /// shot, one kind, the latest word being the one the user means now.
    #[test]
    fn a_second_oneshot_word_replaces_the_first() {
        use crate::snap::{SnapKind, SnapKindSet};
        let mut session = session();
        awaiting_point(&mut session);
        input(&mut session, "end");
        input(&mut session, "mid");
        assert_eq!(
            session.oneshot(),
            Some(SnapKindSet::EMPTY.with(SnapKind::Mid)),
            "the latest word is the armed one",
        );
        assert_eq!(session.prompt_state().message, "Start of line [mid]");
    }

    /// A refused input does not touch the armed override: `end` then garbage
    /// leaves `End` armed, the prompt still asking.
    #[test]
    fn a_rejection_leaves_the_armed_oneshot_alone() {
        use crate::snap::{SnapKind, SnapKindSet};
        let mut session = session();
        awaiting_point(&mut session);
        input(&mut session, "end");
        input(&mut session, "1,,2");
        assert_eq!(
            session.oneshot(),
            Some(SnapKindSet::EMPTY.with(SnapKind::End)),
            "a bad coordinate is not the pick the shot armed"
        );
    }

    /// Escape retires the override with the command: a shot that survived a
    /// cancel would fire on the *next* command's first pick, commands later —
    /// the sticky behaviour the row refuses.
    #[test]
    fn escape_cancels_the_override_with_the_command() {
        let mut session = session();
        awaiting_point(&mut session);
        input(&mut session, "end");
        session.handle(CommandEvent::Key(Key::Escape));
        assert_eq!(session.oneshot(), None);
    }

    /// Finishing the command without picking retires it too: Enter at a
    /// default-less prompt completes the command, and nothing may stay armed
    /// past it.
    #[test]
    fn finishing_the_command_retires_the_override() {
        let mut session = session();
        awaiting_point(&mut session);
        input(&mut session, "end");
        assert!(matches!(input(&mut session, ""), Reply::Completed(_)));
        assert_eq!(session.oneshot(), None);
    }

    /// Re-asking retires it: the pick the override armed is the one the new
    /// question replaces.
    #[test]
    fn a_new_question_retires_the_override() {
        let mut session = session();
        awaiting_point(&mut session);
        input(&mut session, "end");
        session.ask(Prompt::point("A different question"));
        assert_eq!(session.oneshot(), None);
        assert_eq!(session.prompt_state().message, "A different question");
    }

    /// The whole flow the boundary wires: `end` arms, the pointer's Acquire
    /// is re-armed from `Session::oneshot` on every event (so the preview
    /// shows the override on every move), and the pick's `Answer::Point`
    /// spends the session's record.
    #[test]
    fn the_session_record_lives_from_the_keystroke_to_the_pick() {
        use crate::snap::{SnapKind, SnapKindSet};
        let armed_set = SnapKindSet::EMPTY.with(SnapKind::End);
        let mut session = session();
        awaiting_point(&mut session);
        input(&mut session, "end");
        // Any number of reads — the preview's re-arms — spend nothing.
        for _ in 0..3 {
            assert_eq!(session.oneshot(), Some(armed_set));
        }
        // A click answers the prompt, and the record goes with the pick.
        answered_point(&mut session, "2,2,0");
        assert_eq!(session.oneshot(), None);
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

    // -- the script-runnable seam (`TOOL-295`) ------------------------------

    /// The boundary's performed commands — the specs `command_registry`
    /// inserts *without* a tool behind them — as the reachability gate's
    /// host-side reproduction registers them. Kept beside the runnable list so
    /// a reader sees both halves of the rule in one place: a script may start
    /// exactly what a tool answers to.
    const SCRIPT_REFUSED: [&str; 11] = [
        "ZoomExtents",
        "Delete",
        "Hide",
        "Show",
        "SelAll",
        "SelNone",
        "Undo",
        "Redo",
        "Units",
        "Level",
        "SiteLocation",
        // `ImportTerrain`, `Contour`, `Section`, `Commands` need option-bearing
        // specs; registered below, by name.
    ];

    /// Every name the seam advertises is real, and every performed command is
    /// not on it — the two halves of the no-drift rule, checked against a
    /// registry built the way the boundary builds its own (the reachability
    /// gate's reproduced table, alias plan and reservations applied).
    #[test]
    fn the_script_runnable_list_matches_the_boundary_table() {
        use crate::command::tools::{apply_alias_plan_and_reservations, ToolRunner};
        let mut registry = Registry::new();
        let mut runner = ToolRunner::new();
        for name in SCRIPT_REFUSED {
            registry
                .insert(CommandSpec::new(name))
                .expect("a performed spec");
        }
        for name in ["ImportTerrain", "Contour", "Section", "Commands"] {
            registry
                .insert(CommandSpec::new(name).option("Name"))
                .expect("a performed spec with options");
        }
        // The twenty-one tools, registered exactly as the boundary registers them
        // — the gate's `the_alias_plan_application_is_silent_over_the_products_table`
        // holds the same list and proves the plan applies clean over it.
        use crate::command::tools::{
            BoxTool, CPlaneTool, Circle, ContourLabelTool, CopyTool, Distance, Door, Drape, Extend,
            ExtrudeCrv, LevelTool, Line, MoveTool, Offset, Polyline, RecipeEditTool, Rectangle,
            RotateTool, Trim, WallTool, Window,
        };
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
        runner
            .register::<RecipeEditTool>(&mut registry)
            .expect("RecipeEdit");
        apply_alias_plan_and_reservations(&mut registry, &mut |refusal| {
            panic!("the product table must apply clean: {refusal}");
        });

        let session = Session::new(registry);
        let mut runnable = 0;
        for (id, spec) in session.registry().iter() {
            let expected = SCRIPT_RUNNABLE.contains(&spec.name());
            assert_eq!(
                session.script_runnable(id),
                expected,
                "`{}` is {}script-runnable",
                spec.name(),
                if expected { "not " } else { "" }
            );
            runnable += usize::from(expected);
        }
        assert_eq!(
            runnable,
            SCRIPT_RUNNABLE.len(),
            "every advertised name resolved to a distinct registered command"
        );
        // And the refused half is present to be refused: the list above is not
        // a filter that happens to match nothing.
        for name in SCRIPT_REFUSED {
            assert!(
                session.registry().iter().any(|(_, s)| s.name() == name),
                "{name} should be registered (performed) and refused to scripts"
            );
        }
    }
}
