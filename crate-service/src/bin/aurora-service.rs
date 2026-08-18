//! `aurora-service` — the reference transport: a body on standard input, a
//! response on standard output. Task `TOOL-115`; the `run` verb is `TOOL-295`.
//!
//! ```text
//! aurora-service validate < model.aurora
//! aurora-service validate --format dxf --join 1e-5 < site.dxf
//! aurora-service convert --to glb < model.aurora > model.glb
//! aurora-service run doc.aurora script.txt > out.aurora
//! ```
//!
//! **This is a driver, not the interface.** The service is
//! [`aurora_service::validate`], [`aurora_service::convert`] and
//! [`aurora_service::run`], pure functions from bytes to a value; an HTTP
//! handler or a queue worker calls exactly the same three and owns its own
//! socket. What this file adds is the smallest transport that can be deployed
//! and scripted without one — which is also the one a container's
//! `HEALTHCHECK` and a CI step can use.
//!
//! A `[[bin]]` rather than an example, unlike `crate/examples/check.rs`: that
//! tool is a shell convenience inside the kernel's own package, and a service
//! whose driver only runs from a cargo checkout is not a service.
//!
//! ## Exit codes
//!
//! | code | meaning |
//! | --- | --- |
//! | 0 | the body was read and every check passed; a conversion was written; a script ran |
//! | 1 | standard input could not be read, or standard output could not be written |
//! | 2 | wrong arguments |
//! | 3 | the body was refused, or the report has findings |
//! | 4 | the document is sound and the writer refused it |
//! | 5 | the script was refused: the report on standard error names the line |
//!
//! The numbers are `check.rs`'s numbers on purpose: 1 and 2 mean what they mean
//! in both tools, and 3 and 4 stay separate because a finding means the model is
//! wrong while a writer's refusal means this sound model cannot be said in that
//! format. The finding **count** is never the status — an exit status is eight
//! bits, so 256 findings would exit 0.
//!
//! ## What the flags promise
//!
//! The moment anyone scripts this, the flag names and the codes above are a
//! compatibility surface (invariant 8), so the accepted forms are deliberately
//! narrow — adding one later is compatible, removing one is not:
//!
//! - Exactly one operation, positional, first. `run` takes two positionals:
//!   the document and the script, in that order (the thing it runs *over*,
//!   then the thing it runs).
//! - `--flag value` only. `--flag=value` is reserved, not accepted.
//! - `convert` requires `--to`; `validate` and `run` refuse it, rather than
//!   ignoring a flag somebody expected to do something.
//! - A binary conversion is **never** written to a terminal. Redirect it.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::io::{IsTerminal, Read, Write};
use std::process::ExitCode;

use aurora::kernel::tol::Tolerance;
use aurora_service::{
    convert_with, run, validate, ConvertOptions, InputFormat, OutputFormat, Refusal, Request,
    MAX_INPUT_BYTES,
};

fn main() -> ExitCode {
    let invocation = match parse(std::env::args_os().skip(1)) {
        Ok(invocation) => invocation,
        Err(refusal) => {
            eprintln!("{refusal}");
            eprintln!("{USAGE}");
            return ExitCode::from(WRONG_ARGUMENTS);
        }
    };

    // `run` reads its two positionals from the filesystem rather than the
    // body: the transport's stdin is one stream, and a run has two inputs.
    // Both are read before either is sized, so a missing script is the
    // refusal that prints rather than an unreadable-document one.
    if let Operation::Run = invocation.operation {
        return run_verb(&invocation);
    }

    // The size limit is read BEFORE the body is buffered, which is what the
    // constant is for: one more byte than the limit is enough to know the body
    // is over it, and the service refuses it a moment later with the count.
    let ceiling = u64::try_from(invocation.limit)
        .unwrap_or(u64::MAX)
        .saturating_add(1);
    let mut body = Vec::new();
    if let Err(error) = std::io::stdin().take(ceiling).read_to_end(&mut body) {
        eprintln!("cannot read the request body: {error}");
        return ExitCode::from(UNREADABLE);
    }

    let mut request = Request::new(&body).with_limit(invocation.limit);
    if let Some(format) = invocation.format {
        request = request.declaring(format);
    }
    if let Some(tolerance) = invocation.tolerance {
        request = request.with_tolerance(tolerance);
    }

    match invocation.operation {
        Operation::Validate => {
            let report = validate(&request);
            match write_out(report.to_json().as_bytes()) {
                Ok(()) => {}
                Err(error) => {
                    eprintln!("cannot write the report: {error}");
                    return ExitCode::from(UNREADABLE);
                }
            }
            if report.is_valid() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(DAMAGED)
            }
        }
        Operation::Convert(to) => {
            let conversion = match convert_with(&request, to, invocation.options) {
                Ok(conversion) => conversion,
                Err(refusal) => {
                    eprintln!("{refusal}");
                    return ExitCode::from(code_for(&refusal));
                }
            };
            if to.is_binary() && std::io::stdout().is_terminal() {
                eprintln!(
                    "{to} is binary and standard output is a terminal: redirect it to a file \
                     ({} byte(s) not written)",
                    conversion.bytes().len()
                );
                return ExitCode::from(WRONG_ARGUMENTS);
            }
            match write_out(conversion.bytes()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("cannot write the converted document: {error}");
                    ExitCode::from(UNREADABLE)
                }
            }
        }
        // Handled above, before the body is read: `run` has two inputs and
        // stdin is one stream. The arm is unreachable and stays written
        // because `Operation` is this file's own enum.
        Operation::Run => unreachable!("run is handled before the body is read"),
    }
}

/// The `run` verb: two paths in, one document (or a refusal report) out.
///
/// The document goes to standard output on success — it is the run's product,
/// as the converted bytes are `convert`'s. The **report** goes to standard
/// error always: a replay log is a side-channel, and a pipeline that wants
/// only the document is not made to parse around it. On a refusal the report
/// names the line, and standard output stays empty, so a consumer never
/// mistakes a failure for a document.
fn run_verb(invocation: &Invocation) -> ExitCode {
    let (document_path, script_path) = match (&invocation.document, &invocation.script) {
        (Some(document), Some(script)) => (document, script),
        _ => {
            // `parse` enforces this; the arm is here so the failure is a
            // sentence and not a panic if the grammar ever widens.
            eprintln!("run wants a document and a script, in that order");
            eprintln!("{USAGE}");
            return ExitCode::from(WRONG_ARGUMENTS);
        }
    };
    let body = match std::fs::read(document_path) {
        Ok(body) => body,
        Err(error) => {
            eprintln!(
                "cannot read the document {}: {error}",
                document_path.display()
            );
            return ExitCode::from(UNREADABLE);
        }
    };
    let script = match std::fs::read(script_path) {
        Ok(script) => script,
        Err(error) => {
            eprintln!("cannot read the script {}: {error}", script_path.display());
            return ExitCode::from(UNREADABLE);
        }
    };

    let mut request = Request::new(&body).with_limit(invocation.limit);
    if let Some(format) = invocation.format {
        request = request.declaring(format);
    }
    let outcome = run(&request, &script);
    if let Err(error) = write_err(outcome.to_json().as_bytes()) {
        eprintln!("cannot write the report: {error}");
        return ExitCode::from(UNREADABLE);
    }
    match outcome.error() {
        None => {
            let bytes = outcome.document().unwrap_or_default();
            if std::io::stdout().is_terminal() {
                eprintln!(
                    "the re-run document is binary and standard output is a terminal: redirect \
                     it to a file ({} byte(s) not written)",
                    bytes.len()
                );
                return ExitCode::from(WRONG_ARGUMENTS);
            }
            match write_out(bytes) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("cannot write the re-run document: {error}");
                    ExitCode::from(UNREADABLE)
                }
            }
        }
        Some(_) => ExitCode::from(SCRIPT_REFUSED),
    }
}

/// Standard error, flushed — the report's path, kept apart from `write_out`'s
/// so a pipeline's two streams never share a buffer's fate.
fn write_err(bytes: &[u8]) -> std::io::Result<()> {
    let stderr = std::io::stderr();
    let mut err = stderr.lock();
    err.write_all(bytes)?;
    err.write_all(b"\n")?;
    err.flush()
}

/// Standard input could not be read, or standard output could not be written.
const UNREADABLE: u8 = 1;
/// The arguments did not parse.
const WRONG_ARGUMENTS: u8 = 2;
/// The body was refused, or the report has findings.
const DAMAGED: u8 = 3;
/// The document is sound; the writer refused it.
const EXPORT_REFUSED: u8 = 4;
/// The script was refused; the report names the line.
const SCRIPT_REFUSED: u8 = 5;

/// What `--help` would print, and what a refusal prints under itself.
const USAGE: &str = "usage: aurora-service validate [--format <aurora|dxf|ifc>] \
                     [--join <metres>] [--limit <bytes>] < body\n       \
                     aurora-service convert --to <aurora|dxf|glb|ifc|obj|stl> \
                     [--format <aurora|dxf|ifc>] [--join <metres>] [--limit <bytes>] \
                     [--layers <per-level|per-class>] < body > out\n       \
                     aurora-service run <document.aurora> <script.txt> \
                     [--format <aurora|dxf|ifc>] [--limit <bytes>] > out.aurora";

/// Which refusal maps to which failure.
///
/// One line, and it is the whole difference between "your file is wrong" and
/// "your file is fine and this format cannot hold it" — the two lead to
/// different next actions, which is the same rule the refusal enum itself is
/// built on.
const fn code_for(refusal: &Refusal) -> u8 {
    match refusal {
        Refusal::Export(_) | Refusal::Save(_) => EXPORT_REFUSED,
        _ => DAMAGED,
    }
}

/// Write the whole response body and flush it.
///
/// The flush is not decoration: a `.glb` piped into another process is lost at
/// its tail if the buffer dies with the program, and that is a corruption
/// nobody traces back to the writer.
fn write_out(bytes: &[u8]) -> std::io::Result<()> {
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    out.write_all(bytes)?;
    out.flush()
}

/// The three operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operation {
    /// Check the body and print a JSON report.
    Validate,
    /// Convert the body and write the result.
    Convert(OutputFormat),
    /// Replay a typed script over a document and write the result.
    Run,
}

/// One parsed command line.
#[derive(Clone, Debug, PartialEq)]
struct Invocation {
    operation: Operation,
    format: Option<InputFormat>,
    tolerance: Option<Tolerance>,
    limit: usize,
    /// The export options the flags named; all-default when none did.
    options: ConvertOptions,
    /// `run`'s document path.
    document: Option<std::path::PathBuf>,
    /// `run`'s script path.
    script: Option<std::path::PathBuf>,
}

/// Why a command line was refused.
///
/// Not `Eq`: [`Bad::UnusableTolerance`] carries the number that was typed, so
/// the refusal can print it back.
#[derive(Clone, Debug, PartialEq)]
enum Bad {
    /// No operation named at all.
    NoOperation,
    /// A first word that is not an operation.
    UnknownOperation(String),
    /// A second positional word.
    TwoOperations,
    /// A flag this build does not accept.
    UnknownFlag(String),
    /// A flag whose value is missing at the end of the line.
    MissingValue(&'static str),
    /// A `--format` value that is not an input format.
    UnknownInputFormat(String),
    /// A `--to` value that is not an output format.
    UnknownOutputFormat(String),
    /// A `--join` or `--limit` value that is not a number.
    NotANumber(&'static str, String),
    /// A `--join` value that is not a usable tolerance.
    UnusableTolerance(f64),
    /// A `--layers` value that names no policy.
    UnknownLayers(String),
    /// `convert` with no `--to`.
    NoOutputFormat,
    /// `validate` or `run` with a `--to`.
    OutputWithoutConversion,
    /// `run` with anything but its two positionals.
    RunArguments,
}

impl fmt::Display for Bad {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoOperation => f.write_str("no operation named: expected validate or convert"),
            Self::UnknownOperation(word) => {
                write!(f, "unknown operation {word}: expected validate or convert")
            }
            Self::TwoOperations => f.write_str("one operation at a time"),
            Self::UnknownFlag(flag) => write!(f, "unknown flag {flag}"),
            Self::MissingValue(flag) => write!(f, "{flag} needs a value"),
            Self::UnknownInputFormat(name) => {
                write!(f, "unknown input format {name}: expected one of ")?;
                names(f, InputFormat::ALL.iter().map(|(spelling, _)| *spelling))
            }
            Self::UnknownOutputFormat(name) => {
                write!(f, "unknown output format {name}: expected one of ")?;
                names(f, OutputFormat::ALL.iter().map(|(spelling, _)| *spelling))
            }
            Self::NotANumber(flag, value) => write!(f, "{flag} wants a number, not {value}"),
            Self::UnknownLayers(name) => {
                write!(f, "unknown layer policy {name}: expected one of ")?;
                names(f, ConvertOptions::LAYERS_ALL.iter().copied())
            }
            Self::UnusableTolerance(join) => write!(
                f,
                "--join {join} is not a usable tolerance: it must be finite, positive and no \
                 smaller than the linear tolerance {}",
                Tolerance::DEFAULT_LINEAR
            ),
            Self::NoOutputFormat => f.write_str("convert needs --to"),
            Self::OutputWithoutConversion => {
                f.write_str("--to belongs to convert; validate and run have one output")
            }
            Self::RunArguments => {
                f.write_str("run wants exactly two arguments: <document.aurora> <script.txt>")
            }
        }
    }
}

/// A comma-separated roster, for a refusal that lists what it would accept.
fn names<'a>(f: &mut fmt::Formatter<'_>, spellings: impl Iterator<Item = &'a str>) -> fmt::Result {
    for (index, spelling) in spellings.enumerate() {
        if index > 0 {
            f.write_str(", ")?;
        }
        f.write_str(spelling)?;
    }
    Ok(())
}

/// Read one command line.
///
/// Standard library only, like `check.rs` and `dump.rs`: **D22** forbids a new
/// dependency, and eight accepted tokens do not need a parser generator.
fn parse(args: impl Iterator<Item = OsString>) -> Result<Invocation, Bad> {
    let mut args = args.peekable();
    let mut operation: Option<&str> = None;
    let mut format: Option<InputFormat> = None;
    let mut to: Option<OutputFormat> = None;
    let mut join: Option<f64> = None;
    let mut limit = MAX_INPUT_BYTES;
    let mut options = ConvertOptions::default();
    let mut positionals: Vec<OsString> = Vec::new();

    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--format") => {
                let name = value(&mut args, "--format")?;
                format = Some(InputFormat::parse(&name).ok_or(Bad::UnknownInputFormat(name))?);
            }
            Some("--to") => {
                let name = value(&mut args, "--to")?;
                to = Some(OutputFormat::parse(&name).ok_or(Bad::UnknownOutputFormat(name))?);
            }
            Some("--join") => {
                let text = value(&mut args, "--join")?;
                join = Some(
                    text.parse::<f64>()
                        .map_err(|_| Bad::NotANumber("--join", text))?,
                );
            }
            Some("--limit") => {
                let text = value(&mut args, "--limit")?;
                limit = text
                    .parse::<usize>()
                    .map_err(|_| Bad::NotANumber("--limit", text))?;
            }
            Some("--layers") => {
                let name = value(&mut args, "--layers")?;
                options = ConvertOptions::parse_layers(&name).ok_or(Bad::UnknownLayers(name))?;
            }
            // A word is whatever is not a flag. The leading dash decides, which
            // is the trade every flag parser makes.
            _ if is_flag(&arg) => {
                return Err(Bad::UnknownFlag(arg.to_string_lossy().into_owned()));
            }
            // The operation is the first word. `run` takes positionals after
            // it (its document and script); for the other verbs a second word
            // is the two-operations refusal it always was.
            Some(word) if operation.is_none() => {
                if !matches!(word, "validate" | "convert" | "run") {
                    return Err(Bad::UnknownOperation(word.to_string()));
                }
                operation = Some(match word {
                    "validate" => "validate",
                    "convert" => "convert",
                    _ => "run",
                });
            }
            // A verb is never a positional: `run validate s.txt` is two
            // operations, not a document called `validate`.
            Some("validate" | "convert" | "run") => return Err(Bad::TwoOperations),
            _ if operation == Some("run") => positionals.push(arg),
            _ => return Err(Bad::TwoOperations),
        }
    }

    let operation = match (operation.ok_or(Bad::NoOperation)?, to) {
        ("convert", Some(to)) => Operation::Convert(to),
        ("convert", None) => return Err(Bad::NoOutputFormat),
        ("run", None) => Operation::Run,
        (_, Some(_)) => return Err(Bad::OutputWithoutConversion),
        (_, None) => Operation::Validate,
    };

    // `run` takes exactly two positionals — the document and the script, in
    // that order — and nothing else takes any. A third positional is the
    // wrong-arguments refusal, not a guess at which two were meant.
    let (document, script) = match (&operation, positionals.len()) {
        (Operation::Run, 2) => (
            Some(std::path::PathBuf::from(&positionals[0])),
            Some(std::path::PathBuf::from(&positionals[1])),
        ),
        (Operation::Run, _) => return Err(Bad::RunArguments),
        (_, 0) => (None, None),
        (_, _) => return Err(Bad::TwoOperations),
    };

    // Only the identity tolerance is settable. The other two stay at the
    // kernel's documented defaults, and a form that takes all three is reserved
    // rather than guessed at: `--join` is the one a drawing's geometry turns on,
    // since it decides whether a building outline closes.
    let tolerance = match join {
        Some(join) => Some(
            Tolerance::new(Tolerance::DEFAULT_LINEAR, Tolerance::DEFAULT_ANGULAR, join)
                .ok_or(Bad::UnusableTolerance(join))?,
        ),
        None => None,
    };

    Ok(Invocation {
        operation,
        format,
        tolerance,
        limit,
        options,
        document,
        script,
    })
}

/// The value after a flag, or the refusal that says which flag wanted one.
fn value(args: &mut impl Iterator<Item = OsString>, flag: &'static str) -> Result<String, Bad> {
    args.next()
        .map(|value| value.to_string_lossy().into_owned())
        .ok_or(Bad::MissingValue(flag))
}

/// Whether `arg` reads as a flag rather than a word.
fn is_flag(arg: &OsStr) -> bool {
    arg.to_string_lossy().starts_with('-')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(line: &[&str]) -> impl Iterator<Item = OsString> {
        line.iter()
            .map(OsString::from)
            .collect::<Vec<_>>()
            .into_iter()
    }

    /// The shapes the usage line promises, parsed back out of it.
    #[test]
    fn the_documented_lines_parse() {
        let validate = parse(args(&["validate"])).expect("the simplest line");
        assert_eq!(validate.operation, Operation::Validate);
        assert_eq!(validate.format, None);
        assert_eq!(validate.tolerance, None);
        assert_eq!(validate.limit, MAX_INPUT_BYTES);

        let drawing = parse(args(&["validate", "--format", "dxf", "--join", "1e-5"]))
            .expect("a declared drawing");
        assert_eq!(drawing.format, Some(InputFormat::Dxf));
        assert_eq!(drawing.tolerance.map(|t| t.join()), Some(1e-5));

        // Order is not significant: the flags are named.
        assert_eq!(
            parse(args(&["convert", "--to", "glb", "--limit", "1024"])).expect("a conversion"),
            parse(args(&["--limit", "1024", "--to", "glb", "convert"])).expect("the same one")
        );
        assert_eq!(
            parse(args(&["convert", "--to", "glb"]))
                .expect("a conversion")
                .operation,
            Operation::Convert(OutputFormat::Glb)
        );

        // `--layers` joins the accepted flags (`TOOL-283`): it parses to the
        // options the conversion answers with, and an unnamed policy is the
        // default the service always passed.
        let layered = parse(args(&["convert", "--to", "ifc", "--layers", "per-class"]))
            .expect("a layer policy named");
        assert_eq!(
            layered.options,
            ConvertOptions::parse_layers("per-class").expect("the same spelling")
        );
        assert_eq!(
            parse(args(&["convert", "--to", "ifc"]))
                .expect("no flag")
                .options,
            ConvertOptions::default()
        );

        // `run`: its two positionals, in order, flags anywhere (TOOL-295).
        let run = parse(args(&["run", "doc.aurora", "script.txt"])).expect("a run");
        assert_eq!(run.operation, Operation::Run);
        assert_eq!(
            run.document.as_deref(),
            Some(std::path::Path::new("doc.aurora"))
        );
        assert_eq!(
            run.script.as_deref(),
            Some(std::path::Path::new("script.txt"))
        );
        let run = parse(args(&["run", "doc.aurora", "--limit", "1024", "s.txt"]))
            .expect("a run with a flag between the positionals");
        assert_eq!(run.limit, 1024);
        assert_eq!(run.script.as_deref(), Some(std::path::Path::new("s.txt")));
    }

    /// `run`'s grammar is narrow like the others': exactly two positionals,
    /// and `--to` is convert's alone.
    #[test]
    fn the_run_verb_refuses_what_it_cannot_mean() {
        assert_eq!(
            parse(args(&["run"])),
            Err(Bad::RunArguments),
            "no document, no script"
        );
        assert_eq!(
            parse(args(&["run", "doc.aurora"])),
            Err(Bad::RunArguments),
            "no script"
        );
        assert_eq!(
            parse(args(&["run", "a.aurora", "b.txt", "c.txt"])),
            Err(Bad::RunArguments),
            "a third positional is not guessed at"
        );
        assert_eq!(
            parse(args(&["run", "doc.aurora", "s.txt", "--to", "glb"])),
            Err(Bad::OutputWithoutConversion),
            "--to is convert's; a run writes what a run writes"
        );
        assert_eq!(
            parse(args(&["run", "validate", "s.txt"])),
            Err(Bad::TwoOperations),
            "a verb is not a positional"
        );
    }

    /// Each refusal is its own sentence, because each sends the reader to a
    /// different part of the line they typed.
    #[test]
    fn a_line_that_does_not_parse_says_which_part() {
        let cases: [(&[&str], Bad); 11] = [
            (&[], Bad::NoOperation),
            (&["--format", "dxf"], Bad::NoOperation),
            (&["check"], Bad::UnknownOperation("check".into())),
            (&["validate", "extra"], Bad::TwoOperations),
            (
                &["validate", "--verbose"],
                Bad::UnknownFlag("--verbose".into()),
            ),
            (&["validate", "--format"], Bad::MissingValue("--format")),
            (
                &["validate", "--format", "dwg"],
                Bad::UnknownInputFormat("dwg".into()),
            ),
            (&["convert"], Bad::NoOutputFormat),
            (&["validate", "--to", "glb"], Bad::OutputWithoutConversion),
            (
                &["convert", "--to", "ifc", "--layers", "per-storey"],
                Bad::UnknownLayers("per-storey".into()),
            ),
            (
                &["convert", "--to", "ifc", "--layers"],
                Bad::MissingValue("--layers"),
            ),
        ];
        for (line, expected) in cases {
            assert_eq!(parse(args(line)), Err(expected.clone()), "for {line:?}");
            assert!(
                expected.to_string().len() > 15,
                "{expected:?} prints thinly"
            );
        }
    }

    /// `--to=glb` is reserved rather than guessed at. Reserving the form is what
    /// leaves room to accept it later (invariant 8); accepting it now on a hunch
    /// is what could not be undone.
    #[test]
    fn the_joined_flag_form_is_reserved_not_accepted() {
        assert_eq!(
            parse(args(&["convert", "--to=glb"])),
            Err(Bad::UnknownFlag("--to=glb".into()))
        );
    }

    /// A tolerance that is not one is refused at the command line, not carried
    /// into the kernel: `Tolerance::new` rejects a zero or negative value rather
    /// than clamping it, because it almost always means a unit-conversion bug
    /// upstream.
    #[test]
    fn an_unusable_tolerance_is_refused_where_it_was_typed() {
        for bad in ["0", "-1e-5", "nan", "1e-12"] {
            let refusal = parse(args(&["validate", "--join", bad]))
                .expect_err(&format!("--join {bad} is not a tolerance"));
            assert!(
                matches!(refusal, Bad::UnusableTolerance(_)),
                "{bad} gave {refusal:?}"
            );
        }
        assert_eq!(
            parse(args(&["validate", "--join", "wide"])),
            Err(Bad::NotANumber("--join", "wide".into()))
        );
        assert!(parse(args(&["validate", "--join", "0.001"])).is_ok());
    }

    /// The verdict-to-code mapping, which is the contract a CI step gates on and
    /// the thing most likely to rot silently. Every code is distinct, success is
    /// the only zero, and 1 and 2 mean what they mean in `check.rs`.
    #[test]
    fn the_exit_codes_are_distinct_and_only_success_is_zero() {
        let codes = [UNREADABLE, WRONG_ARGUMENTS, DAMAGED, EXPORT_REFUSED];
        for (position, code) in codes.iter().enumerate() {
            assert_ne!(*code, 0, "a failure code must not be success");
            assert!(
                !codes[..position].contains(code),
                "code {code} means two things"
            );
        }
        assert_eq!((UNREADABLE, WRONG_ARGUMENTS), (1, 2));
        assert_eq!(
            code_for(&Refusal::Export(
                aurora::persist::ExportError::NoDocumentIdentity
            )),
            EXPORT_REFUSED
        );
        assert_eq!(code_for(&Refusal::Empty), DAMAGED);
        assert_eq!(code_for(&Refusal::Unsound { findings: 1 }), DAMAGED);
    }
}
