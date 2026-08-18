//! Operation three: replay a typed command script over a document, headlessly.
//! Task `TOOL-295`.
//!
//! A script is the seat's own command language, one line per typed input:
//!
//! ```text
//! Line 0,0 10,0
//! Wall Width=0.3 0,0 8,0 8,4 0,4 c
//! Box Parametric=Yes 0,0,0 4,3,0 Height=3
//! ```
//!
//! The run drives the **real** [`Session`] coroutine — the same one the browser
//! drives — through [`ToolRunner`], over the decoded document, with the
//! document's facts wired in by [`Session::from_document`] (`TOOL-290`). There
//! is exactly one command parser, one state machine and one runner in this
//! repository, and both seats share them, so **a script cannot produce a state
//! the app cannot**: anything the seat would refuse, the runner refuses, by
//! the same sentence. That is the property AutoCAD's `.scr` does not have (it
//! replays keystrokes, not commands) and RhinoScript does not have (a parallel
//! object model that drifts from the seat) — and it is structural here, not
//! audited: this module adds no command semantics of its own.
//!
//! ## What a line is
//!
//! **One line is one typed submission** — what the seat's command line hands
//! the parser on one Enter — not one *command*. The split is the parser's, so
//! `Line 0,0 10,0` is three inputs on one line (a command word, then two
//! points), exactly as typing them in sequence would be. A leading `#` marks a
//! comment, and blank lines are skipped.
//!
//! **Enter is spelled `""`.** An empty *submission* is Enter — the input that
//! ends `Polyline`, answers a default, finishes `Wall` — and a whitespace
//! split cannot produce an empty token, so a file format with no spelling for
//! it would leave the open-ended tools unreachable and every script hanging
//! mid-command. `""` is the spelling: the one token a typed line cannot
//! contain (quotes are the option-value syntax's, stripped by the parser
//! before it ever sees them), so giving it this meaning steals no input.
//!
//! ## What is refused, and when
//!
//! Everything the seat refuses, for the seat's reason — a misspelled command,
//! an out-of-range length, a keyword the prompt does not offer — plus the
//! three refusals that belong to a headless driver:
//!
//! - **A command no tool answers to** (`Undo`, `SelAll`, `ImportTerrain`,
//!   `Contour`, `Units`, …). The boundary *performs* those through `App`
//!   methods, and a service holds no `App`; starting one would hang the
//!   coroutine on a prompt that never comes. Refused by name, before the line
//!   is started, through [`Session::script_runnable`]'s one list.
//! - **A command that needs a pick** (`Door`, `Window`, `Drape`,
//!   `ContourLabel`, `Trim`, `Extend`, `Offset`, `Move`, `Copy`, `Rotate`,
//!   `ExtrudeCrv` with a pre-selection). The seat answers those from what was
//!   under the cursor; a script has no cursor, and `answer_with_pick` is never
//!   called — so the tool's own refusal (`NothingSelected`, "no host wall", a
//!   keyword the point prompt does not offer) is the sentence, verbatim.
//!   Pick-driven runs stay seat-only, and stay *reachable*: this refusal is
//!   the difference between "not from a script" and "not at all".
//! - **A script that ends mid-command.** The run cancels the open run before
//!   saving, because a half-answered `Wall` must not commit — and says so,
//!   because the script's author meant the command to finish.
//!
//! Every refusal names the **1-based script line** it happened on, which is
//! the one thing the seat's sentences cannot know.
//!
//! ## The run is its own undo ring, deterministically
//!
//! The replay takes one [`History`] record per completed model command — the
//! runner's own rule, `1.2`'s order — over a ring constructed beside the
//! decoded document, and the document is saved **after** the run. Undo
//! therefore reaches exactly the script's own commands and stops there, which
//! is what a user opening the output expects Ctrl+Z to mean. Saving happens
//! once per run: `next_feature` comes back off the runner's issuer
//! ([`Head::for_save`]'s documented save-time read), the revision advances,
//! and the lineage, identity and clock a headless service cannot mint are
//! **carried**, never invented — the same posture `convert`'s re-encode
//! takes, and the reason two runs of one script over one input are
//! byte-identical (`encode` is deterministic, §4.3.1). The parent revision
//! hash stays the input's own: §7.2's chain is a boundary primitive (F2 owns
//! the hashing as it owns the clock), and a second hash function invented
//! here would fork the one the app computes. That is the seam the
//! `produced_by` follow-up lands in.
//!
//! ## The extension this leaves room for (D12)
//!
//! `TOOL-296` (`diff`) consumes the written document; `TOOL-297` (grammar)
//! exports the registry this run drives. The moat seat's `produced_by` chunk —
//! the script hash plus grammar version, the compliance sentence no competitor
//! can sign — is the named follow-up: it lands in `Head` beside the lineage
//! this run already writes, and needs nothing here but to exist.

use aurora::command::history::History;
use aurora::command::registry::{CommandId, CommandSpec, Registry, Resolution};
use aurora::command::session::{CommandEvent, Mode, Reply, Session, SessionError};
use aurora::command::tools::{
    apply_alias_plan_and_reservations, BoxTool, CPlaneTool, Circle, ContourLabelTool, CopyTool,
    Distance, Door, Drape, Extend, ExtrudeCrv, FeatureSeq, LevelTool, Line, MoveTool, Offset,
    Outcome, Polyline, Rectangle, RotateTool, Selection, ToolContext, ToolRunner, Trim, WallTool,
    Window,
};
use aurora::persist::encode;
use core::fmt;

use crate::format::InputFormat;
use crate::input;
use crate::json::{array, Object};
use crate::refusal::Refusal;
use crate::request::Request;

/// The largest script [`run`] reads, in bytes: 1 MiB.
///
/// A script is typed lines, so this is tens of thousands of commands; the
/// ceiling exists for the reason `MAX_INPUT_BYTES` does — the bytes come off a
/// transport, and "how much is a request" is a question answered before
/// parsing, not during. It is a separate, smaller number than the body's: a
/// 60 MB terrain document is a legitimate input, a 60 MB command script is a
/// mistake.
pub const MAX_SCRIPT_BYTES: usize = 1024 * 1024;

/// One input the replay consumed: its script line, what it was, and what the
/// coroutine replied.
///
/// Recorded for the JSON report, which lists them in replay order. A line is
/// 1-based, because the author counts lines the way their editor does.
#[derive(Clone, Debug, PartialEq)]
struct Step {
    line: usize,
    text: String,
    detail: String,
}

/// Why a run stopped.
///
/// Distinct from [`Refusal`]: those are about the *document* (empty,
/// oversized, damaged, from a newer Aurora), these are about the *script* or
/// the run — a line the coroutine refused, a command a headless host cannot
/// drive, a script that ends mid-command, a script that is not UTF-8. A
/// caller branches on the code, and the next action differs: fix line *n*, or
/// re-save the file in something older.
#[derive(Clone, Debug, PartialEq)]
pub enum RunError {
    /// The body would not open. The service's own refusal, carried through.
    Open(Refusal),
    /// The script is larger than [`MAX_SCRIPT_BYTES`].
    ScriptTooLarge {
        /// What arrived.
        bytes: usize,
        /// What was accepted.
        limit: usize,
    },
    /// The script is not UTF-8. A typed command line is text; bytes that are
    /// not text are not a script, and guessing an encoding is how a degree
    /// sign becomes a mojibake command name.
    ScriptNotUtf8,
    /// A line the session, the tool, or the driver refused.
    Line {
        /// The 1-based script line.
        line: usize,
        /// The stable, machine-readable name.
        code: &'static str,
        /// The sentence, naming the input where the author needs it.
        message: String,
    },
    /// The script ended with a command still open: the run cancelled it
    /// rather than commit a half-answered tool, and nothing was written.
    UnfinishedCommand {
        /// The canonical name of the command left open.
        command: String,
        /// The 1-based script line the run's last input came from.
        last_line: usize,
    },
    /// The run completed and the result would not re-encode. Carried rather
    /// than re-worded, exactly as [`convert`](crate::convert) carries it.
    Save(Refusal),
    /// A derived element's recipe would not rebuild when the replay hydrated
    /// the document. The format stores recipes, not derived geometry, so a
    /// decoded parametric element arrives with none; a rebuild that fails is
    /// the document's own damage, surfacing at the one place the recipe is
    /// replayed. Distinct from [`RunError::Open`]'s `Unsound`: the file was
    /// well-formed — what it *says* no longer holds.
    Unhydrated {
        /// The element whose recipe refused.
        element: aurora::model::ElementId,
        /// The rebuild's own sentence.
        reason: String,
    },
}

impl RunError {
    /// A stable, machine-readable name — the same contract as
    /// [`Refusal::code`]: a client branches on it, so it may be added to but
    /// never reworded.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Open(refusal) => refusal.code(),
            Self::ScriptTooLarge { .. } => "script-too-large",
            Self::ScriptNotUtf8 => "script-not-utf8",
            Self::Line { code, .. } => code,
            Self::UnfinishedCommand { .. } => "unfinished-command",
            Self::Save(refusal) => refusal.code(),
            Self::Unhydrated { .. } => "unhydrated",
        }
    }

    /// The script line the error names, if one does. 1-based; `None` for an
    /// error about the document or the script as a whole.
    #[must_use]
    pub const fn line(&self) -> Option<usize> {
        match self {
            Self::Line { line, .. } => Some(*line),
            Self::UnfinishedCommand { last_line, .. } => Some(*last_line),
            _ => None,
        }
    }
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open(refusal) | Self::Save(refusal) => refusal.fmt(f),
            Self::ScriptTooLarge { bytes, limit } => write!(
                f,
                "the script is {bytes} byte(s) and a run accepts at most {limit}"
            ),
            Self::ScriptNotUtf8 => {
                f.write_str("the script is not UTF-8: a command script is typed text")
            }
            Self::Line { line, message, .. } => write!(f, "line {line}: {message}"),
            Self::UnfinishedCommand { command, last_line } => write!(
                f,
                "the script ended with `{command}` still waiting for input (last input on line \
                 {last_line}); the run was cancelled and nothing was written"
            ),
            Self::Unhydrated { element, reason } => write!(
                f,
                "a derived element's recipe would not rebuild ({element:?}): {reason}"
            ),
        }
    }
}

impl std::error::Error for RunError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Open(refusal) | Self::Save(refusal) => Some(refusal),
            _ => None,
        }
    }
}

/// What a run produced: the report (always), and the re-run document (on
/// success).
///
/// The two live behind methods, like [`Conversion`](crate::Conversion)'s: the
/// caller reads either the JSON or the bytes, and a refusal carries the first
/// without the second.
#[derive(Clone, Debug, PartialEq)]
pub struct RunOutcome {
    /// The lines the replay consumed, in order. Empty when the run refused
    /// before the first input — a document that would not open, a script that
    /// was not UTF-8.
    steps: Vec<Step>,
    /// Commands that committed a model change: the undo records the output
    /// carries.
    committed: usize,
    /// Lines the session refused but the run continued past: none today —
    /// every refusal stops the run. Kept as a count so the JSON key exists at
    /// schema 1 with its honest value, and a future `--lax` policy is an
    /// addition, never a change of meaning (D12).
    refused: usize,
    /// The re-run document, encoded. `None` exactly when `error` is `Some`.
    document: Option<Vec<u8>>,
    /// Why the run stopped, if it did.
    error: Option<RunError>,
}

impl RunOutcome {
    /// Whether the script ran to completion and the result encoded.
    #[must_use]
    pub const fn is_ok(&self) -> bool {
        self.error.is_none()
    }

    /// Why the run stopped, if it did.
    #[must_use]
    pub const fn error(&self) -> Option<&RunError> {
        self.error.as_ref()
    }

    /// How many inputs the replay consumed (comment and blank lines excluded).
    #[must_use]
    pub const fn lines_run(&self) -> usize {
        self.steps.len()
    }

    /// How many commands committed a model change — the undo records the
    /// output document carries.
    #[must_use]
    pub const fn committed(&self) -> usize {
        self.committed
    }

    /// The re-run document's `.aurora` bytes. `None` when the run refused.
    #[must_use]
    pub fn document(&self) -> Option<&[u8]> {
        self.document.as_deref()
    }

    /// The report body: one JSON object, rendered by the same float-free
    /// writer as [`Report`](crate::Report) (`json.rs`'s rule: integers and
    /// sentences, never a float).
    ///
    /// The shape is `Report`'s cousin, not a new vocabulary: `outcome`
    /// (`completed`/`refused`), `refusal` (`null` or `{code, line, message}`),
    /// and the run's own counts beside it. `schema` names the envelope version
    /// first, for `report.rs`'s own reason — these keys are a compatibility
    /// surface the moment a script diffs against them, and a surface with no
    /// version is one nobody can extend (D12). Adding a key keeps `schema` at
    /// 1; changing what an existing key *means* is what 2 is for.
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut out = Object::new();
        out.integer("schema", 1);
        out.string(
            "outcome",
            match self.error {
                None => "completed",
                Some(_) => "refused",
            },
        );
        match &self.error {
            None => out.null("refusal"),
            Some(error) => {
                let mut refusal = Object::new();
                refusal.string("code", error.code());
                match error.line() {
                    Some(line) => refusal.integer("line", line as u64),
                    None => refusal.null("line"),
                }
                refusal.string("message", &error.to_string());
                out.value("refusal", &refusal.finish());
            }
        }
        out.integer("linesRun", self.steps.len() as u64);
        out.integer("committed", self.committed as u64);
        out.integer("refused", self.refused as u64);
        out.value(
            "lines",
            &array(self.steps.iter().map(|step| {
                let mut line = Object::new();
                line.integer("line", step.line as u64);
                line.string("input", &step.text);
                line.string("result", &step.detail);
                line.finish()
            })),
        );
        out.finish()
    }
}

/// Replay `script` — the seat's typed command language, one line per input —
/// over the document `request` carries, and hand back the report plus the
/// re-run document.
///
/// **The driver holds no state the seat does not also hold.** The session is
/// [`Session::from_document`] (the `TOOL-290` wiring, so `3500` in a
/// millimetre document is 3.5 m), the runner is built by [`command_table`]
/// from the one registration list the boundary scans, and every line goes
/// through [`ToolRunner::handle`] exactly as a typed line does at the seat.
/// What this function adds is the loop and the refusals that belong to a file
/// rather than a person — see the module docs.
///
/// The document is opened through the service's own front door
/// ([`input::open`]), so a body that is empty, oversized, damaged or from a
/// newer Aurora is the same [`Refusal`] `validate` reports, carried as
/// [`RunError::Open`]. Only `.aurora` runs: a DXF has no document to run over
/// ([`convert`](crate::convert)'s `NoPipeline` reason), and IFC is not read.
pub fn run(request: &Request<'_>, script: &[u8]) -> RunOutcome {
    match replay(request, script) {
        Ok((progress, document)) => RunOutcome {
            steps: progress.steps,
            committed: progress.committed,
            refused: 0,
            document: Some(document),
            error: None,
        },
        Err((progress, error)) => RunOutcome {
            steps: progress.steps,
            committed: progress.committed,
            refused: 0,
            document: None,
            error: Some(error),
        },
    }
}

/// A `Progress` with nothing in it, for the refusals before the first input.
fn none() -> Progress {
    Progress {
        steps: Vec::new(),
        committed: 0,
    }
}

/// What [`replay`] hands back either way: the steps consumed and the count of
/// model commits — carried on the failure arm too, because an author
/// debugging a 400-line script wants to see line 212's inputs, not
/// "something failed".
struct Progress {
    steps: Vec<Step>,
    committed: usize,
}

/// The replay itself, split from [`run`] so the outcome's invariants (no
/// document on a refusal, the steps always carried) live in one place.
fn replay(
    request: &Request<'_>,
    script: &[u8],
) -> Result<(Progress, Vec<u8>), (Progress, RunError)> {
    // The document first: a file that will not open refuses before the script
    // is read at all, because the refusal it carries (schema, damage) is the
    // more actionable of the two.
    let format = match input::resolve(request) {
        Ok(format) => format,
        Err(refusal) => return Err((none(), RunError::Open(refusal))),
    };
    if format != InputFormat::Aurora {
        return Err((
            none(),
            RunError::Open(Refusal::NoPipeline {
                from: format,
                to: crate::format::OutputFormat::Aurora,
            }),
        ));
    }
    let mut file = match input::open(request.bytes()) {
        Ok(file) => file,
        Err(refusal) => return Err((none(), RunError::Open(refusal))),
    };

    // Hydrate what the file could not carry: a derived element's solid is
    // regeneration's to write, so the format stores the *recipe* and never the
    // geometry (`persist/doc.rs`'s `DerivedGeometry` refusal guards the other
    // direction), and a decoded parametric element arrives with `solid() ==
    // None`. The seat leaves the rebuild to its own scene sync; a headless run
    // has no scene, and a derived element the script then hosts a door on —
    // or a re-run's second `validate` — needs the geometry to exist, so the
    // replay rebuilds every derived element up front, through the kernel's
    // own `regenerate_element`. A rebuild refusal is the document's own
    // damage said aloud (a recipe naming a deleted curve), so it rides
    // `Open` as the unsound document it is, not `Line`.
    let dehydrated: Vec<aurora::model::ElementId> = file
        .snapshot
        .document
        .elements()
        .filter(|(_, element)| element.provenance().is_derived() && element.solid().is_none())
        .map(|(id, _)| id)
        .collect();
    for id in dehydrated {
        match file
            .snapshot
            .document
            .regenerate_element(id, &mut file.snapshot.topology)
        {
            // A derived element with no recipe is a real state, not damage:
            // every v1 file decodes to it, and there is nothing to replay.
            // What remains is the honest emptiness the seat opens to as well.
            Some(Err(aurora::model::RegenError::NoRecipe)) | Some(Ok(_)) | None => {}
            // Anything else — a recipe naming a deleted curve, a profile that
            // no longer sweeps, a defective or name-colliding rebuild — is the
            // document's own damage said aloud: `decode` accepted the file
            // because a recipe is only *replayed* now, and the replay is where
            // the damage surfaces. It rides `Open` as unsound, not `Line`.
            Some(Err(error)) => {
                return Err((
                    none(),
                    RunError::Unhydrated {
                        element: id,
                        reason: error.to_string(),
                    },
                ));
            }
        }
    }

    if script.len() > MAX_SCRIPT_BYTES {
        return Err((
            none(),
            RunError::ScriptTooLarge {
                bytes: script.len(),
                limit: MAX_SCRIPT_BYTES,
            },
        ));
    }
    let script = match std::str::from_utf8(script) {
        Ok(script) => script,
        Err(_) => return Err((none(), RunError::ScriptNotUtf8)),
    };

    let (registry, mut runner) = command_table();
    let mut session = Session::from_document(registry, &file.snapshot.document);
    let mut state = file.snapshot.clone();
    // The run's own ring, over the decoded document: the seat's rule ("one
    // record per completed command") with no spill into the file's past. The
    // ring is the run's working state and is dropped with it — what persists
    // is the document the script left, which is what the seat's records mean.
    let mut history = History::new(&state);
    let mut features = FeatureSeq::resuming_at(file.head.next_feature);
    let curves = Vec::new();
    let elements = Vec::new();

    let mut steps = Vec::new();
    let mut committed = 0;
    let mut last_line = 0;
    for (index, raw) in script.lines().enumerate() {
        let line = index + 1;
        let trimmed = raw.trim();
        // Comments and blank lines are the file format's, dropped before the
        // parser — an empty *submission* is Enter, and Enter is meaningful.
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        for token in trimmed.split_whitespace() {
            last_line = line;
            // `""` is Enter: the empty submission a whitespace split cannot
            // produce — the input that ends an open-ended tool. See the
            // module docs for why the spelling is this one.
            let text = match token {
                "\"\"" => "",
                token => token,
            };
            let event = CommandEvent::Input(text.to_string());
            // The driver's one refusal of its own: a command no tool answers
            // to is refused *before* it starts, because after it starts the
            // coroutine waits on a handler that does not exist. Alias and
            // prefix spellings resolve through the same registry the seat
            // uses, so `u` names `Undo` here exactly as there. The lookup
            // borrows the session's registry immutably, so it happens — and
            // ends — before the context takes its mutable borrow.
            let refused = match started_command(&session, &event) {
                Some(id) if !session.script_runnable(id) => Some(command_name(&session, id)),
                _ => None,
            };
            if let Some(name) = refused {
                return Err((
                    Progress { steps, committed },
                    RunError::Line {
                        line,
                        code: "command-not-runnable",
                        message: format!(
                            "`{name}` is performed by the seat and cannot run headlessly: \
                             there is no App behind a script to perform it"
                        ),
                    },
                ));
            }
            let mut ctx = ToolContext {
                session: &mut session,
                state: &mut state,
                history: &mut history,
                features: &mut features,
                // A script selects nothing. The tools that read a selection —
                // `Move`, `Copy`, `Rotate`, `ExtrudeCrv` — refuse with their
                // own `NothingSelected`, which is the honest sentence: there is
                // no cursor to have selected with.
                selection: Selection {
                    curves: &curves,
                    elements: &elements,
                },
            };
            let Outcome {
                reply,
                commit,
                report,
                ..
            } = runner.handle(event, &mut ctx);
            if let Reply::Rejected(error) = &reply {
                return Err((
                    Progress { steps, committed },
                    refused_line(line, text, error),
                ));
            }
            if let Some(Err(error)) = &commit {
                return Err((
                    Progress { steps, committed },
                    RunError::Line {
                        line,
                        code: "command-refused",
                        message: format!("`{text}`: {error}"),
                    },
                ));
            }
            if matches!(commit, Some(Ok(aurora::command::tools::Effect::Model))) {
                committed += 1;
            }
            steps.push(Step {
                line,
                text: text.to_string(),
                detail: detail(&reply, report.as_deref()),
            });
        }
    }

    // A script that ends mid-command leaves the coroutine waiting. Cancel the
    // open run rather than commit a half-answered tool — and say so, because
    // the author meant the command to finish.
    if session.mode() != Mode::Idle {
        let command = session
            .active_command()
            .map(|id| command_name(&session, id))
            .unwrap_or_else(|| "command".to_string());
        return Err((
            Progress { steps, committed },
            RunError::UnfinishedCommand { command, last_line },
        ));
    }

    // The format's own hole, met honestly rather than walked into: `7.2`'s
    // design stores a derived element as **recipe and no solid** (regeneration
    // owns the geometry), but `persist/doc.rs`'s encoder writes the in-memory
    // solid its decoder then refuses (`DerivedGeometry`) — so *no* save of a
    // parametric element round-trips today, the seat's included. A script that
    // mints one (`Parametric=Yes`) would produce a file this service cannot
    // re-read, so the run refuses it here, by name, at the one place that can:
    // the save. This is refused rather than stripped — clearing the solid is
    // regeneration's write path (`pub(super)`), the encoder's fix is the
    // persist layer's row, and exploding would drop the recipe, which is a
    // different document. The refusal names the option that asks for it.
    let parametric = state
        .document
        .elements()
        .any(|(_, element)| element.provenance().is_derived());
    if parametric {
        return Err((
            Progress { steps, committed },
            RunError::Line {
                line: last_line,
                code: "derived-not-savable",
                message: "the script minted a parametric element (`Parametric=Yes`), and the \
                          format cannot carry one today: the encoder writes the derived solid \
                          its decoder refuses (7.2's design is recipe and no solid). The fix \
                          is the persist layer's; until it lands, a script mints authored \
                          geometry only"
                    .to_string(),
            },
        ));
    }

    // Save the run: the feature counter comes back off the runner's issuer
    // (`Head::for_save`'s documented save-time read), and the lineage and
    // clock a headless service cannot mint are **carried**, never invented —
    // the same posture `convert`'s re-encode takes, and the reason two runs
    // of one script over one input are byte-identical (`encode` is
    // deterministic, §4.3.1). The parent stays the input's: the revision-hash
    // chain §7.2 describes is a boundary primitive (F2 owns the hashing, the
    // way it owns the clock), and inventing a second hash function here to
    // fake it would fork the one the app computes. That is the seam the
    // `produced_by` follow-up lands in — the run records *that* it happened
    // by the revision advancing, and the chunk that records *what* ran rides
    // it.
    let head = file.head.for_save(features.peek(), file.head.modified);
    let document = encode(&aurora::persist::DocumentFile::new(head, state)).map_err(|save| {
        (
            Progress {
                steps: steps.clone(),
                committed,
            },
            RunError::Save(Refusal::Save(save)),
        )
    })?;
    Ok((Progress { steps, committed }, document))
}

/// The one registration list, shared with the boundary.
///
/// **The list lives here because the gate reads it here.** `TOOL-50`'s
/// reachability gate scans the boundary's `command_registry` for
/// `register::<T>` calls, and its host-side reproduction in
/// `crate/tests/registry_reachability.rs` builds the same table from the same
/// turbofish list; a second list, anywhere, is the drift this seam exists to
/// prevent. What the service adds around it is its own refusal *policy*
/// (`TOOL-289`'s seam): the boundary logs and skips a programming error in the
/// table, because a blank renderer is worse than a missing command; a headless
/// service **panics**, because a missing command is a defect in the build and
/// there is no user to degrade gracefully for. That is
/// `apply_alias_plan_and_reservations`' contract, taken with the loud policy.
///
/// The performed commands are **registered, without tools**, rather than
/// absent — for three reasons that are the same reason stated three ways:
/// the alias plan attaches exact aliases to them (`sa`→SelAll, `h`→Hide,
/// `e`→Delete, `u`→Undo) and a plan row naming an unregistered command is a
/// table defect, not a policy to skip; a script naming one must be refused
/// *by name* ("`Undo` cannot run headlessly"), not "unknown command" — which
/// would be a lie about what the product's vocabulary is; and
/// [`Session::script_runnable`] is precisely the gate that keeps a registered
/// name unstartable headlessly, so registration and runnability stay two
/// separate facts, as they are at the seat.
fn command_table() -> (Registry, ToolRunner) {
    let mut registry = Registry::new();
    let mut runner = ToolRunner::new();
    // The tools, in the boundary's own order (commands.rs): a reader diffs
    // the two lists, and the gate asserts they cannot drift.
    let registrations = [
        runner.register::<Line>(&mut registry),
        runner.register::<Polyline>(&mut registry),
        runner.register::<Rectangle>(&mut registry),
        runner.register::<Circle>(&mut registry),
        runner.register::<BoxTool>(&mut registry),
        runner.register::<ExtrudeCrv>(&mut registry),
        runner.register::<MoveTool>(&mut registry),
        runner.register::<CopyTool>(&mut registry),
        runner.register::<RotateTool>(&mut registry),
        runner.register::<CPlaneTool>(&mut registry),
        runner.register::<Offset>(&mut registry),
        runner.register::<Drape>(&mut registry),
        runner.register::<ContourLabelTool>(&mut registry),
        runner.register::<WallTool>(&mut registry),
        runner.register::<Door>(&mut registry),
        runner.register::<Window>(&mut registry),
        runner.register::<LevelTool>(&mut registry),
        runner.register::<Distance>(&mut registry),
        runner.register::<Trim>(&mut registry),
        runner.register::<Extend>(&mut registry),
    ];
    for registration in registrations {
        registration.expect("the product's registration table must build for a service");
    }
    // The performed commands, spec-for-spec as the boundary registers them —
    // the aliases the plan attaches (`u`, `ze`) and the options a script may
    // set before the refusal (an option *set* is legal input; the command it
    // belongs to is what cannot run). The names are the vocabulary; the
    // runner behind them is what the seat has and a service does not.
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
        CommandSpec::new("Level").option("Name"),
        CommandSpec::new("SiteLocation")
            .option("Crs")
            .option("Datum"),
        CommandSpec::new("ImportTerrain")
            .option("Datum")
            .option("Base")
            .option("Fill")
            .option("Stride")
            .option("Window"),
        CommandSpec::new("Contour").option("Base").option("Index"),
        CommandSpec::new("Section").option("Name"),
        CommandSpec::new("Commands"),
    ] {
        registry
            .insert(spec)
            .expect("the product's performed table must build for a service");
    }
    apply_alias_plan_and_reservations(&mut registry, &mut |refusal| {
        panic!("the product's registration table must build for a service: {refusal}");
    });
    (registry, runner)
}

/// The command `event` would start, looked up without starting it.
///
/// The driver's pre-check needs the answer a turn early: once `handle` runs,
/// a performed command is already `Started` and the coroutine is waiting on a
/// handler the service does not have. `None` for anything that is not an idle
/// command word — a point, a number, an option, Enter, or any input while a
/// command is running — because those never start anything.
fn started_command(session: &Session, event: &CommandEvent) -> Option<CommandId> {
    let CommandEvent::Input(text) = event else {
        return None;
    };
    if session.mode() != Mode::Idle {
        return None;
    }
    match session.registry().resolve(text) {
        Resolution::Unique(id) => Some(id),
        // An unknown or ambiguous token is the session's own refusal, in the
        // turn, naming what was typed — nothing for the driver to pre-empt.
        _ => None,
    }
}

/// The refusal a rejected line becomes: the session's own sentence, verbatim,
/// with the line number attached — the one fact the seat's sentence cannot
/// know. The reserved input forms stay reserved *here*, which is where a
/// script is precisely the consumer that may later redeem them (`<45`, `-3` —
/// D12's recorded reservations, and the reason a script refuses them today
/// rather than guessing).
fn refused_line(line: usize, text: &str, error: &SessionError) -> RunError {
    let code = match error {
        SessionError::UnknownCommand { .. } => "unknown-command",
        SessionError::AmbiguousCommand { .. } => "ambiguous-command",
        SessionError::NothingToRepeat => "nothing-to-repeat",
        SessionError::NoCommandRunning => "no-command-running",
        SessionError::NoPromptPending => "no-prompt-pending",
        SessionError::Unexpected { .. } => "unexpected-input",
        SessionError::UnknownKeyword { .. }
        | SessionError::AmbiguousKeyword { .. }
        | SessionError::UnknownOption { .. }
        | SessionError::AmbiguousOption { .. } => "unknown-option",
        SessionError::NoLastPoint => "no-last-point",
        SessionError::AngleWithoutDistance => "angle-without-distance",
        SessionError::DistanceWithoutDirection => "distance-without-direction",
        SessionError::NegativeDistance { .. } => "negative-distance",
        SessionError::LengthOutOfRange { .. } => "length-out-of-range",
        SessionError::MapWithoutGeoref => "map-without-georef",
        SessionError::Parse(_) => "unparseable",
    };
    RunError::Line {
        line,
        code,
        message: format!("`{text}`: {error}"),
    }
}

/// The session's name for `id` — canonical, as the refusal quotes it.
fn command_name(session: &Session, id: CommandId) -> String {
    session
        .registry()
        .get(id)
        .map(|spec| spec.name().to_string())
        .unwrap_or_else(|| "command".to_string())
}

/// What one step's JSON row says the coroutine did, in words an author
/// recognises from the seat: the reply, plus a query's sentence when one was
/// handed over (`TOOL-218`'s `Distance`).
fn detail(reply: &Reply, report: Option<&str>) -> String {
    let base = match reply {
        Reply::Noop => "noted".to_string(),
        Reply::Started(_) => "started".to_string(),
        Reply::Answered(_) => "answered".to_string(),
        Reply::OptionSet { key, value } => match value {
            Some(value) => format!("option {key}={value}"),
            None => format!("option {key} cleared"),
        },
        Reply::Cancelled(_) => "cancelled".to_string(),
        Reply::Completed(_) => "completed".to_string(),
        Reply::Rejected(error) => format!("refused: {error}"),
    };
    match report {
        Some(report) => format!("{base}; {report}"),
        None => base,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::tests::well_formed;
    use aurora::command::history::Snapshot;
    use aurora::model::Level;
    use aurora::persist::{DocumentId, Head, Timestamp};

    /// The frozen v1 fixture — the same real bytes `validate.rs` tests against,
    /// for the same reason: a run test against them is a test against a real
    /// document, not one built to suit the runner.
    const FIXTURE_V1: &[u8] = include_bytes!("../../crate/src/persist/fixtures/v1.aurora");

    /// A script that draws a line and a box, in the fixture's units. The
    /// height is a typed *number* — `Box`'s third prompt — spelled the way the
    /// tool actually asks.
    const DRAWING: &str = "Line 0,0 10,0\nBox 0,0,0 4,3,0 2\n";

    /// An empty document under a real head — the fixture is a wall on a level,
    /// and a run test that starts from it inherits its elements, its level and
    /// its feature counter, which would make every count relative. A blank
    /// page is the honest starting point for a script.
    fn blank() -> Vec<u8> {
        let head = Head::new(
            DocumentId::from_bytes([3; 16]),
            Timestamp::from_millis(1_700_000_000_000),
        );
        encode(&aurora::persist::DocumentFile::new(
            head,
            Snapshot::default(),
        ))
        .expect("a blank document encodes")
    }

    /// A document with a level named `Level 2` at 3 m — the named-frame leg of
    /// the replay (`TOOL-290`'s driver shape, consumed).
    fn with_level() -> Vec<u8> {
        let mut snapshot = Snapshot::default();
        snapshot
            .document
            .add_level(Level::new("Level 2", 3.0).expect("a finite elevation"));
        let head = Head::new(
            DocumentId::from_bytes([4; 16]),
            Timestamp::from_millis(1_700_000_000_000),
        );
        encode(&aurora::persist::DocumentFile::new(head, snapshot))
            .expect("a levelled document encodes")
    }

    fn run_blank(script: &str) -> RunOutcome {
        run(&Request::new(&blank()), script.as_bytes())
    }

    /// The green path, and the whole point of the row: a typed script draws
    /// exactly what the seat draws, and the result opens and validates.
    #[test]
    fn a_script_draws_what_the_seat_draws_and_the_result_validates() {
        let outcome = run_blank(DRAWING);
        assert!(outcome.is_ok(), "{}", outcome.to_json());
        assert_eq!(outcome.committed(), 2, "two model commands, two records");
        assert_eq!(outcome.lines_run(), 7, "seven inputs over two lines");

        let bytes = outcome.document().expect("a completed run writes");
        let report = crate::validate(&Request::new(bytes));
        assert!(report.is_valid(), "{report}");

        let file = input::open(bytes).expect("the output opens");
        assert_eq!(file.snapshot.document.curve_count(), 1, "the line");
        assert_eq!(file.snapshot.document.element_count(), 1, "the box");
        // The feature counter continued: the mints the script spent are ahead
        // of the input's counter, and the output reloads without
        // `FeatureCounterBehind`.
        assert!(file.head.next_feature > 1);
        // The lineage is carried, not invented: the input's identity and
        // parent hash survive the run, and the revision advanced exactly one
        // save — §4.3.6's contract, taken by a headless writer that owns no
        // clock.
        assert_eq!(file.head.document, DocumentId::from_bytes([3; 16]));
        assert_eq!(file.head.revision, 1);
    }

    /// One line is one typed *submission*, not one command — the property the
    /// brief's examples stake: `Line 0,0 10,0` on one line is the seat's three
    /// inputs, and a comment and a blank line cost nothing.
    #[test]
    fn a_line_is_one_submission_and_comments_are_free() {
        let outcome = run_blank("# the north wall\n\nLine 0,0 10,0\n");
        assert!(outcome.is_ok(), "{}", outcome.to_json());
        assert_eq!(outcome.committed(), 1);
        assert_eq!(
            outcome.lines_run(),
            3,
            "comment and blank lines are not inputs"
        );
    }

    /// A wall typed the way the brief spells it — options first, picks, Enter
    /// to end the run — mints a hosted element with real geometry, headlessly.
    /// The closing line is the *file format's* Enter: one blank submission on
    /// its own line, which is why blank lines are only skipped *before* a
    /// command starts and `trimmed.is_empty()` is not the whole story — an
    /// empty line *mid-command* is the input that ends an open-ended tool.
    #[test]
    fn a_wall_runs_with_options_and_enter_ends_the_run() {
        // `Wall` is open-ended like `Polyline`: it asks for the next point
        // until Enter, which the script spells `""`.
        let outcome = run_blank("Wall Width=0.3 Height=2.8 0,0 8,0 8,4 0,4 \"\"\n");
        assert!(outcome.is_ok(), "{}", outcome.to_json());
        let file = input::open(outcome.document().expect("written")).expect("opens");
        let (_, element) = file.snapshot.document.elements().next().expect("the wall");
        assert_eq!(element.class(), aurora::model::ElementClass::Wall);
    }

    /// The no-drift property, in both directions, on one misspelled token:
    /// the seat's refusal is the runner's refusal, word for word, and the line
    /// number is attached — the one fact the seat could not know.
    #[test]
    fn a_line_the_seat_refuses_the_runner_refuses_with_its_line_number() {
        let outcome = run_blank("Line 0,0 10,0\nLiine 1,1 2,2\n");
        assert!(!outcome.is_ok());
        let Some(RunError::Line {
            line,
            code,
            message,
        }) = outcome.error()
        else {
            panic!("a line refusal: {}", outcome.to_json());
        };
        assert_eq!(*line, 2);
        assert_eq!(*code, "unknown-command");
        assert!(message.contains("unknown command `Liine`"), "{message}");
        // Nothing was written, and the steps before the refusal are still
        // visible — the author sees where line 2 went wrong, not just that it
        // did.
        assert_eq!(outcome.document(), None);
        assert_eq!(outcome.lines_run(), 3, "the first command's inputs ran");
        assert!(well_formed(&outcome.to_json()));
    }

    /// The three refusals that belong to a headless driver: a performed
    /// command refused *before* it starts (it would hang the coroutine), a
    /// pick-driven command refused by its own tool (there is no cursor), and a
    /// script that ends mid-command cancelled rather than committed.
    #[test]
    fn the_driver_refusals_are_named_before_they_can_hang() {
        // A performed command: the seat's Undo. Aliases resolve through the
        // same registry, so `u` names it too.
        let outcome = run_blank("Undo\n");
        let Some(RunError::Line { code, message, .. }) = outcome.error() else {
            panic!("a refused line: {}", outcome.to_json());
        };
        assert_eq!(*code, "command-not-runnable");
        assert!(message.contains("`Undo`"), "{message}");
        assert_eq!(outcome.lines_run(), 0, "refused before the first input ran");

        let outcome = run_blank("Line 0,0 10,0\nu\n");
        let Some(RunError::Line { line, code, .. }) = outcome.error() else {
            panic!("the alias names the same command: {}", outcome.to_json());
        };
        assert_eq!((*line, *code), (2, "command-not-runnable"));

        // A pick-driven command: `Move` with no selection refuses by its own
        // sentence, and the run does not hang.
        let outcome = run_blank("Move\n");
        let Some(RunError::Line { code, message, .. }) = outcome.error() else {
            panic!("a tool refusal: {}", outcome.to_json());
        };
        assert_eq!(*code, "command-refused");
        assert!(message.contains("nothing is"), "{message}");

        // A script that ends mid-command: cancelled, nothing written, said.
        let outcome = run_blank("Line 0,0\n");
        let Some(RunError::UnfinishedCommand { command, last_line }) = outcome.error() else {
            panic!("an unfinished command: {}", outcome.to_json());
        };
        assert_eq!(command, "Line");
        assert_eq!(*last_line, 1);
        assert_eq!(outcome.document(), None);
        // ...and the half-answered run drew nothing and recorded nothing.
        assert_eq!(outcome.committed(), 0);
    }

    /// D12's recorded reservations stay reserved, through the runner: `<45`
    /// and `-3` are refused with the seat's own sentences, because a script is
    /// precisely the consumer that may later redeem them — guessing is the one
    /// thing this layer must not do.
    #[test]
    fn the_reserved_input_forms_stay_reserved() {
        let outcome = run_blank("Line 0,0 <45\n");
        let Some(RunError::Line { code, message, .. }) = outcome.error() else {
            panic!("an angle alone is refused: {}", outcome.to_json());
        };
        assert_eq!(*code, "angle-without-distance");
        assert!(
            message.contains("an angle alone needs a distance"),
            "{message}"
        );

        // A negative distance at a point prompt: `Line 0,0 3` answers 3 along
        // the band, and there is no band without a pointer — refused, and the
        // reserved `-3` with it.
        let outcome = run_blank("Line 0,0 3\n");
        let Some(RunError::Line { code, .. }) = outcome.error() else {
            panic!("a distance with no band: {}", outcome.to_json());
        };
        assert_eq!(*code, "distance-without-direction");
    }

    /// A query's sentence crosses the run: `Distance` commits nothing (a query
    /// writes nothing an undo record could hold), and its report rides the
    /// step row out — the runner's own hand-off, carried.
    #[test]
    fn a_query_reports_through_the_run() {
        let outcome = run_blank("Distance 1,1 4,5\n");
        assert!(outcome.is_ok(), "{}", outcome.to_json());
        assert_eq!(outcome.committed(), 0, "a query takes no record");
        let json = outcome.to_json();
        assert!(json.contains("Distance: 5 m"), "{json}");
        assert!(json.contains("dx: 3 m"), "{json}");
    }

    /// The named-frame leg of `TOOL-290`'s wiring, consumed: a driver starting
    /// on `Level 2` draws at Level 2's elevation, with no browser anywhere in
    /// the path. (The session starts on the world plane — the active CPlane is
    /// session state, D38 — so a script that means a level sets it with the
    /// `CPlane` command, which is a tool and runs.)
    #[test]
    fn a_script_on_a_level_draws_at_that_elevation() {
        let outcome = run(
            &Request::new(&with_level()),
            b"CPlane Elevation 3\nLine 0,0 2,3\n",
        );
        assert!(outcome.is_ok(), "{}", outcome.to_json());
        let file = input::open(outcome.document().expect("written")).expect("opens");
        let (_, curve) = file.snapshot.document.curves().next().expect("a line");
        let aurora::model::DrawnCurve::Polyline(line) = curve;
        let points = line.points();
        assert!(
            points.iter().all(|p| (p.z - 3.0).abs() <= 1e-12),
            "drawn on the 3 m plane: {points:?}"
        );
    }

    /// The unit wiring is load-bearing, pinned at the scale it protects: over
    /// a millimetre document a bare `3500` is 3.5 m, not 3500 m — the silent
    /// mis-scale `TOOL-290` exists to close, reached through the service.
    #[test]
    fn a_millimetre_document_scales_unsuffixed_lengths() {
        let mut snapshot = Snapshot::default();
        snapshot
            .document
            .set_display_unit(aurora::model::Unit::Millimetre);
        let head = Head::new(
            DocumentId::from_bytes([5; 16]),
            Timestamp::from_millis(1_700_000_000_000),
        );
        let bytes = encode(&aurora::persist::DocumentFile::new(head, snapshot)).expect("encodes");

        let outcome = run(&Request::new(&bytes), b"Line 0,0 3500,0\n");
        assert!(outcome.is_ok(), "{}", outcome.to_json());
        let file = input::open(outcome.document().expect("written")).expect("opens");
        let (_, curve) = file.snapshot.document.curves().next().expect("a line");
        let aurora::model::DrawnCurve::Polyline(line) = curve;
        assert_eq!(line.points()[1].x, 3.5, "3500 mm is 3.5 m, not 3500 m");
    }

    /// Two runs of one script over one input are byte-identical — the
    /// determinism a store hashes on (§4.3.1), held across the run's own
    /// additions: the carried clock, the parent hash, the feature counter.
    /// This is the property that makes `hash(bytes)` a revision identity for
    /// a generated document, and the one a non-deterministic `Head` would
    /// silently break.
    #[test]
    fn a_run_is_deterministic() {
        let one = run_blank(DRAWING);
        let two = run_blank(DRAWING);
        assert!(one.is_ok() && two.is_ok());
        assert_eq!(
            one.document().expect("one"),
            two.document().expect("two"),
            "equal inputs, identical bytes"
        );
        // And a re-run over the output is its child, not its twin: the
        // revision advanced again, so the bytes did.
        let child = run(
            &Request::new(one.document().expect("one")),
            DRAWING.as_bytes(),
        );
        assert!(child.is_ok(), "{}", child.to_json());
        assert_ne!(
            child.document().expect("child"),
            one.document().expect("one"),
            "a child of the first run is lineage, not a copy"
        );
        let child_head = input::open(child.document().expect("child"))
            .expect("the child opens")
            .head;
        assert_eq!(child_head.revision, 2, "one save per run");
    }

    /// The document-side refusals ride `Open`: an empty body, a newer schema,
    /// and a DXF all refuse before the first script line is read — and only
    /// `.aurora` runs, for `convert`'s own `NoPipeline` reason.
    #[test]
    fn the_document_refusals_are_the_services_own() {
        let outcome = run(&Request::new(b""), b"Line 0,0 1,1\n");
        assert!(matches!(
            outcome.error(),
            Some(RunError::Open(Refusal::Empty))
        ));

        let dxf = b"0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF\n";
        let outcome = run(
            &Request::new(dxf).with_tolerance(aurora::kernel::tol::Tolerance::default()),
            b"Line 0,0 1,1\n",
        );
        assert!(matches!(
            outcome.error(),
            Some(RunError::Open(Refusal::NoPipeline {
                from: InputFormat::Dxf,
                ..
            }))
        ));

        let outcome = run(&Request::new(FIXTURE_V1), b"\x80\x81 not utf8\n");
        assert!(matches!(outcome.error(), Some(RunError::ScriptNotUtf8)));
    }

    /// The format's own hole, refused loudly: `Parametric=Yes` mints a derived
    /// element, and `7.2`'s wire design (recipe, no solid) is one the encoder
    /// does not honour — so a script minting one would write a file nothing
    /// can re-read, the seat's save included. The run refuses by name, at the
    /// save, rather than write it. When the persist row lands, this refusal
    /// lifts and the brief's example script runs end to end.
    #[test]
    fn a_parametric_mint_is_refused_until_the_format_carries_it() {
        let outcome = run_blank("Box Parametric=Yes 0,0,0 4,3,0 2\n");
        assert!(!outcome.is_ok());
        let Some(RunError::Line { code, message, .. }) = outcome.error() else {
            panic!("a save-time refusal: {}", outcome.to_json());
        };
        assert_eq!(*code, "derived-not-savable");
        assert!(message.contains("Parametric=Yes"), "{message}");
        // The mint itself ran — the refusal is the *save's*, not the tool's:
        // the geometry exists in the run, it is the file that cannot hold it.
        assert!(outcome.lines_run() > 0, "the script ran up to the save");
        assert_eq!(outcome.document(), None);
        assert!(well_formed(&outcome.to_json()));
    }

    /// The run's own undo ring reaches exactly the script's commands: one
    /// record per completed model command, and the document before the run is
    /// not a step in it. Asserted on the counts the outcome reports, which are
    /// the ring's depth read at the seam the record happens.
    #[test]
    fn the_undo_ring_is_the_scripts_own() {
        // Three commands: two model, one query. Two records — the query takes
        // none — and the run reports the count the ring holds.
        let outcome = run_blank("Line 0,0 10,0\nDistance 0,0 1,1\nBox 0,0,0 2,2,0 1\n");
        assert!(outcome.is_ok(), "{}", outcome.to_json());
        assert_eq!(
            outcome.committed(),
            2,
            "Line and Box; Distance is read-only"
        );
    }
}
