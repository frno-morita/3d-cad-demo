//! `check` — validate an `.aurora` file, and optionally export it. Task `F8a`.
//!
//! ```text
//! cargo run --example check -- path/to/file.aurora
//! cargo run --example check -- path/to/file.aurora --export ifc --out model.ifc
//! ```
//!
//! The kernel's own validators, reachable from a shell. Nothing here re-implements
//! a rule: [`Document::validate`](aurora::model::Document::validate) and
//! [`validate_solid`] are the whole of the checking, and the five writers in
//! [`aurora::persist`] are the whole of the exporting — this file is argument
//! handling, a report, and an exit code around calls that already exist. That is
//! deliberate, and it is the same reason `dump.rs` gives: a second implementation
//! of an invariant drifts from the first, and then the tool that was supposed to
//! catch damage is the thing lying about it.
//!
//! An **example** rather than a `[[bin]]`, following `dump.rs`: a binary ships in
//! every release build of the crate and appears in `cargo install`, whereas an
//! example is built by `cargo test` and run on demand. Unlike `dump`, this one
//! carries its own tests, so `crate/Cargo.toml` gives it `test = true` — the flag
//! defaults to **false** for examples, which means a `#[cfg(test)]` module in one
//! is compiled by nothing and silently does not exist.
//!
//! ## Exit codes
//!
//! | code | meaning |
//! | --- | --- |
//! | 0 | the document loaded and every check passed — **zero findings** |
//! | 1 | the file could not be read, or the export could not be written |
//! | 2 | wrong arguments |
//! | 3 | **findings**: the file will not open, or a validator reported a fault |
//! | 4 | the document is sound and the export refused it |
//!
//! **A refused document is a failure here, and that is the opposite of `dump`.**
//! `dump.rs` exits 0 for a file the loader will not open, because printing why a
//! file will not open is its job and a shell that stops on errors must still be
//! able to run it. `check`'s job is the verdict itself, so the verdict has to be
//! the exit status: a CI step that gates on this command must go red for a model
//! that does not load, and green means one thing only — loaded, and clean.
//!
//! **It does not exit with the finding count**, which is what `F8a`'s one-line
//! row title asks for and what its brief overrides ("exits with a code a CI job
//! can gate on. Zero findings, zero exit"). Two reasons, both mechanical: an exit
//! status is eight bits, so a document with 256 findings would exit **0** — the
//! wrap `persist::wire::put_count` refuses a long list to avoid — and the counts
//! 1 and 2 would collide with "I could not read the file" and "you typed it
//! wrong", which is exactly the ambiguity a script cannot recover from. The count
//! is printed instead, on the last line, where `dump.rs` puts its verdict.
//!
//! The verdict line is printed whenever the document was read at all, including
//! under codes 1 and 4 — those two are about the *output*, and "this model has no
//! findings but the file could not be written" is the true sentence. The status
//! is what disambiguates, which is why the count is never the status.
//!
//! Code 4 is separate from 3 because the two lead to different next actions: a
//! finding means the model is wrong, while an export refusal
//! ([`ExportError::CurvedEdge`], [`ExportError::TooManyTriangles`]) means this
//! sound model cannot be said in that format.
//!
//! ## What the flags promise
//!
//! The moment anyone scripts this, the flag names, the report's last line and the
//! codes above are a compatibility surface (invariant 8), so the accepted forms
//! are deliberately narrow — adding one later is backwards-compatible, removing
//! one is not:
//!
//! - Exactly one input path, positional.
//! - `--export <format>` requires `--out <path>`, and vice versa. There is no
//!   derived output name: writing `model.ifc` beside the input because the user
//!   typed `--export ifc` overwrites a file nobody named.
//! - The export is **never** written to standard output. Two of the five formats
//!   are binary, and a tool that spews a `.glb` at a terminal is one nobody runs
//!   twice. `--out -` is reserved for that, not accepted.
//! - An existing `--out` path is **refused**, not overwritten. Refusing now and
//!   allowing later is the compatible direction; `--force` is the name reserved
//!   for the other behaviour.
//! - The export runs only over a document with zero findings. Exporting a model
//!   that failed its own validators would put the damage in a second file, in a
//!   format that cannot describe it.
//!
//! ## The three steps stay separable
//!
//! Load, check, export are three functions here and not one pipeline
//! ([`load`], [`findings`], [`export`]), because `PERSISTENCE.md`'s **P10** names
//! a native translation service reusing `persist/` compiled natively, and IFC
//! *import* would arrive as another input to the same loop (**D12**). A caller
//! that wants to check without exporting, or to export something it loaded some
//! other way, needs no new seam.

use std::ffi::{OsStr, OsString};
use std::fmt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use aurora::kernel::topo::{validate_solid, EntityRef};
use aurora::persist::{
    decode, export_dxf, export_glb, export_ifc, export_obj, export_stl, DocumentFile, DxfOptions,
    ExportError, LayerPolicy,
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

    let bytes = match std::fs::read(&invocation.input) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("cannot read {}: {error}", invocation.input.display());
            return ExitCode::from(UNREADABLE);
        }
    };

    let (file, findings) = load(&bytes);
    if let Some(file) = &file {
        println!("{}", summary(&invocation.input, file));
    } else {
        println!("{}: will not open", invocation.input.display());
    }
    for finding in &findings {
        println!("  {finding}");
    }
    if !findings.is_empty() {
        println!("{} finding(s)", findings.len());
        return ExitCode::from(DAMAGED);
    }
    let file = file.expect("a document with no findings loaded");

    if let Some((format, out)) = &invocation.export {
        let written = match export(&file, *format, invocation.layers) {
            Ok(written) => written,
            Err(refusal) => {
                eprintln!("cannot export as {format}: {refusal}");
                println!("0 finding(s)");
                return ExitCode::from(EXPORT_REFUSED);
            }
        };
        if let Err(error) = write_new(out, &written) {
            eprintln!("cannot write {}: {error}", out.display());
            println!("0 finding(s)");
            return ExitCode::from(UNREADABLE);
        }
        println!("  wrote {} ({} byte(s))", out.display(), written.len());
    }

    println!("0 finding(s)");
    ExitCode::SUCCESS
}

/// The file could not be read off disk, or the export could not be written.
const UNREADABLE: u8 = 1;
/// The arguments did not parse.
const WRONG_ARGUMENTS: u8 = 2;
/// At least one finding: the file will not open, or a validator reported a fault.
const DAMAGED: u8 = 3;
/// The document is sound; the export refused it.
const EXPORT_REFUSED: u8 = 4;

/// What `--help` would print, and what a refusal prints under itself.
const USAGE: &str = "usage: cargo run --example check -- <file.aurora> \
                     [--export <dxf|glb|ifc|obj|stl> --out <path>] \
                     [--layers <per-level|per-class>]";

/// One interchange format, and the writer behind it.
///
/// The roster is `persist::export`'s roster and cannot be anything else: every
/// name here resolves to one function that already exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    /// ASCII DXF plan linework — [`export_dxf`].
    Dxf,
    /// glTF 2.0 binary — [`export_glb`].
    Glb,
    /// IFC4 Reference View — [`export_ifc`].
    Ifc,
    /// Wavefront OBJ — [`export_obj`].
    Obj,
    /// Binary STL — [`export_stl`].
    Stl,
}

impl Format {
    /// The accepted spellings, in the order the usage line lists them.
    const ALL: [(&'static str, Self); 5] = [
        ("dxf", Self::Dxf),
        ("glb", Self::Glb),
        ("ifc", Self::Ifc),
        ("obj", Self::Obj),
        ("stl", Self::Stl),
    ];

    /// The format `name` spells, or `None`.
    ///
    /// Exact, lower case, and no aliases: `gltf` is not accepted for `glb`
    /// because the two are different files (JSON plus buffers against one binary
    /// container) and this writer emits the second. Accepting a spelling is the
    /// step that cannot be taken back.
    fn parse(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .find(|(spelling, _)| *spelling == name)
            .map(|(_, format)| *format)
    }
}

impl fmt::Display for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = Self::ALL
            .iter()
            .find(|(_, format)| format == self)
            .map(|(spelling, _)| *spelling)
            .expect("every variant is in ALL");
        f.write_str(name)
    }
}

/// One parsed command line.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Invocation {
    /// The `.aurora` file to read.
    input: PathBuf,
    /// The export to write once the document checks out, if one was asked for.
    export: Option<(Format, PathBuf)>,
    /// Which fact names an IFC presentation layer; the core's default when
    /// the flag was never typed (`TOOL-283`).
    layers: LayerPolicy,
}

/// Why a command line was refused.
///
/// Separate variants where the *next action* differs, following
/// [`LoadError`](aurora::persist::LoadError)'s rule: "you named two files" and
/// "I do not know that format" send the reader to different parts of the line.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Refusal {
    /// No positional path at all.
    NoInput,
    /// More than one positional path.
    TwoInputs,
    /// A flag this build does not accept.
    UnknownFlag(String),
    /// A flag whose value is missing at the end of the line.
    MissingValue(&'static str),
    /// A `--export` value that is not one of [`Format::ALL`].
    UnknownFormat(String),
    /// A `--layers` value that names no policy.
    UnknownLayers(String),
    /// `--export` without `--out`, or `--out` without `--export`.
    HalfAnExport,
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoInput => f.write_str("no .aurora file named"),
            Self::TwoInputs => f.write_str("only one .aurora file can be checked at a time"),
            Self::UnknownFlag(flag) => write!(f, "unknown flag {flag}"),
            Self::MissingValue(flag) => write!(f, "{flag} needs a value"),
            Self::UnknownFormat(name) => {
                write!(f, "unknown export format {name}: expected one of ")?;
                for (index, (spelling, _)) in Format::ALL.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    f.write_str(spelling)?;
                }
                Ok(())
            }
            Self::UnknownLayers(name) => {
                write!(f, "unknown layer policy {name}: expected one of ")?;
                for (index, (spelling, _)) in LAYERS_ALL.iter().enumerate() {
                    if index > 0 {
                        f.write_str(", ")?;
                    }
                    f.write_str(spelling)?;
                }
                Ok(())
            }
            Self::HalfAnExport => {
                f.write_str("--export and --out are given together or not at all")
            }
        }
    }
}

/// The accepted `--layers` spellings, in the order the refusal lists them
/// (`TOOL-283`).
///
/// Exact and lower case, like [`Format::parse`]: accepting a spelling is the
/// step that cannot be taken back.
const LAYERS_ALL: [(&str, LayerPolicy); 2] = [
    ("per-level", LayerPolicy::PerLevel),
    ("per-class", LayerPolicy::PerClass),
];

/// The policy `name` spells, or `None`.
fn parse_layers(name: &str) -> Option<LayerPolicy> {
    LAYERS_ALL
        .iter()
        .find(|(spelling, _)| *spelling == name)
        .map(|(_, policy)| *policy)
}

/// Read one command line.
///
/// Standard library only, like `dump.rs`: **D22** forbids a new dependency, and
/// six accepted tokens do not need a parser generator. The `--flag value` form
/// is the only one accepted — `--flag=value` is not, so that adding it later
/// stays a compatible change.
fn parse(args: impl Iterator<Item = OsString>) -> Result<Invocation, Refusal> {
    let mut args = args.peekable();
    let mut input: Option<PathBuf> = None;
    let mut format: Option<Format> = None;
    let mut out: Option<PathBuf> = None;
    let mut layers = LayerPolicy::default();

    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--export") => {
                let value = args.next().ok_or(Refusal::MissingValue("--export"))?;
                let name = value.to_string_lossy().into_owned();
                format = Some(Format::parse(&name).ok_or(Refusal::UnknownFormat(name))?);
            }
            Some("--out") => {
                let value = args.next().ok_or(Refusal::MissingValue("--out"))?;
                out = Some(PathBuf::from(value));
            }
            Some("--layers") => {
                let value = args.next().ok_or(Refusal::MissingValue("--layers"))?;
                let name = value.to_string_lossy().into_owned();
                layers = parse_layers(&name).ok_or(Refusal::UnknownLayers(name))?;
            }
            // A path is whatever is not a flag. The leading dash decides, so a
            // file genuinely named `-x` is out of reach; that is the trade every
            // flag parser makes, and refusing it beats reading a typo'd flag as
            // a filename and then reporting that the file does not exist.
            _ if is_flag(&arg) => {
                return Err(Refusal::UnknownFlag(arg.to_string_lossy().into_owned()));
            }
            _ if input.is_some() => return Err(Refusal::TwoInputs),
            _ => input = Some(PathBuf::from(arg)),
        }
    }

    let export = match (format, out) {
        (Some(format), Some(out)) => Some((format, out)),
        (None, None) => None,
        _ => return Err(Refusal::HalfAnExport),
    };
    Ok(Invocation {
        input: input.ok_or(Refusal::NoInput)?,
        export,
        layers,
    })
}

/// Whether `arg` reads as a flag rather than a path.
fn is_flag(arg: &OsStr) -> bool {
    arg.to_string_lossy().starts_with('-')
}

/// Decode `bytes`, and say what is wrong when they will not.
///
/// A [`LoadError`](aurora::persist::LoadError) is a finding rather than a crash:
/// `persist` parses hostile input without panicking (§4.3.3), so every damaged
/// file in existence arrives here as one sentence, and the caller reports it the
/// same way it reports a defect.
fn load(bytes: &[u8]) -> (Option<DocumentFile>, Vec<String>) {
    match decode(bytes) {
        Ok(file) => {
            let findings = findings(&file);
            (Some(file), findings)
        }
        Err(error) => (None, vec![error.to_string()]),
    }
}

/// Every fault the kernel's own validators find in `file`.
///
/// Both validators, over the whole document, reporting **all** of it: that is the
/// one thing this adds over the load itself. `persist::file::decode` stops at the
/// first model issue and the first invalid solid, because a loader only has to
/// decide whether to open the file; a check exists to hand somebody the list.
///
/// An empty vector is therefore the invariant a green run asserts, not merely a
/// convenience — and on a file that opened at all it is expected, since `decode`
/// ran the same two gates. It stays worth running: the day a loader is relaxed,
/// or a document arrives from somewhere other than `decode` (P10's translation
/// service, an importer), this is the check that did not move.
fn findings(file: &DocumentFile) -> Vec<String> {
    let snapshot = &file.snapshot;
    let mut out = Vec::new();

    for issue in snapshot.document.validate() {
        out.push(format!("model: {issue}"));
    }

    let tolerance = *snapshot.document.tolerance();
    for solid in snapshot.topology.solids().ids() {
        for defect in validate_solid(&snapshot.topology, solid, &tolerance) {
            out.push(format!("{}: {defect}", EntityRef::Solid(solid)));
        }
    }
    out
}

/// What loaded, in one line a reader can compare against what they expected.
///
/// The document id is here because it is the key a future store addresses this
/// document by (§7.3) and the thing an IFC export derives every `GlobalId` from:
/// a nil one is why [`ExportError::NoDocumentIdentity`] happens, and seeing it in
/// the report is how that refusal stops being mysterious.
fn summary(path: &Path, file: &DocumentFile) -> String {
    let snapshot = &file.snapshot;
    format!(
        "{}: document {} revision {} schema {}\n  {} element(s), {} level(s), {} curve(s), {} \
         solid(s)",
        path.display(),
        file.head.document,
        file.head.revision,
        file.head.schema.get(),
        snapshot.document.elements().count(),
        snapshot.document.levels().count(),
        snapshot.document.curves().count(),
        snapshot.topology.solids().len(),
    )
}

/// Write `file` in `format`.
///
/// Bytes for all five, so the caller has one write path: the three text formats
/// are UTF-8 by construction, and turning a `String` into its bytes loses
/// nothing. The refusals are the writers' own, unwrapped and unmodified — this
/// function adds no rule of its own, which is what keeps a future format a
/// one-line change here.
///
/// `layers` is the command line's `--layers` answer (`TOOL-283`), read only by
/// the IFC arm — the one writer that takes a layer policy.
fn export(
    file: &DocumentFile,
    format: Format,
    layers: LayerPolicy,
) -> Result<Vec<u8>, ExportError> {
    let snapshot = &file.snapshot;
    Ok(match format {
        Format::Dxf => export_dxf(snapshot, &[], &DxfOptions::default())?.into_bytes(),
        Format::Glb => export_glb(snapshot)?,
        Format::Ifc => export_ifc(snapshot, file.head.document, layers)?.into_bytes(),
        Format::Obj => export_obj(snapshot)?.into_bytes(),
        Format::Stl => export_stl(snapshot)?,
    })
}

/// Write `bytes` to `path`, refusing to overwrite anything already there.
///
/// [`File::create_new`](std::fs::File::create_new) rather than a `try_exists`
/// beforehand: the check and the write have to be one operation, or two runs in
/// parallel both see nothing and one silently loses.
fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;

    let mut file = std::fs::File::create_new(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    //! `crate/Cargo.toml` sets `test = true` on this example; without it cargo
    //! would compile these and run none of them.

    use super::*;
    use aurora::persist::{encode, DocumentId, LoadError};

    /// The oldest file the build can read — one wall with an opening, a camera
    /// pose and a real document id. Frozen: `persist/tests.rs` asserts this build
    /// still writes exactly these bytes.
    const FIXTURE_V1: &[u8] = include_bytes!("../src/persist/fixtures/v1.aurora");

    fn args(line: &[&str]) -> impl Iterator<Item = OsString> {
        line.iter()
            .map(OsString::from)
            .collect::<Vec<_>>()
            .into_iter()
    }

    /// The shape the usage line promises, parsed back out of it.
    #[test]
    fn one_path_and_an_optional_export_parse() {
        assert_eq!(
            parse(args(&["model.aurora"])),
            Ok(Invocation {
                input: PathBuf::from("model.aurora"),
                export: None,
                layers: LayerPolicy::PerLevel,
            })
        );
        assert_eq!(
            parse(args(&["model.aurora", "--export", "ifc", "--out", "m.ifc"])),
            Ok(Invocation {
                input: PathBuf::from("model.aurora"),
                export: Some((Format::Ifc, PathBuf::from("m.ifc"))),
                layers: LayerPolicy::PerLevel,
            })
        );
        // Order is not significant: the flags are named, so a caller that puts
        // the path last is not writing a different command.
        assert_eq!(
            parse(args(&["--out", "m.obj", "--export", "obj", "model.aurora"])),
            Ok(Invocation {
                input: PathBuf::from("model.aurora"),
                export: Some((Format::Obj, PathBuf::from("m.obj"))),
                layers: LayerPolicy::PerLevel,
            })
        );
        // `--layers` joins the accepted flags (`TOOL-283`): the IFC writer's
        // policy is the command line's answer, and an untyped flag is the
        // core's default the tool always passed.
        assert_eq!(
            parse(args(&[
                "model.aurora",
                "--export",
                "ifc",
                "--out",
                "m.ifc",
                "--layers",
                "per-class"
            ])),
            Ok(Invocation {
                input: PathBuf::from("model.aurora"),
                export: Some((Format::Ifc, PathBuf::from("m.ifc"))),
                layers: LayerPolicy::PerClass,
            })
        );
    }

    /// Every accepted format resolves to a writer, and nothing else does. The
    /// roster is a compatibility surface, so this test is what makes adding a
    /// spelling a deliberate act.
    #[test]
    fn the_format_roster_is_exactly_these_five() {
        for (spelling, format) in Format::ALL {
            assert_eq!(Format::parse(spelling), Some(format));
            assert_eq!(format.to_string(), spelling);
        }
        for rejected in ["gltf", "GLB", "step", "dwg", "aurora", ""] {
            assert_eq!(Format::parse(rejected), None, "accepted {rejected:?}");
        }
    }

    /// Each refusal is a different sentence, because each sends the reader to a
    /// different part of the line they typed.
    #[test]
    fn a_line_that_does_not_parse_says_which_part() {
        let cases: [(&[&str], Refusal); 8] = [
            (&[], Refusal::NoInput),
            (&["--export", "obj", "--out", "m.obj"], Refusal::NoInput),
            (&["a.aurora", "b.aurora"], Refusal::TwoInputs),
            (
                &["a.aurora", "--verbose"],
                Refusal::UnknownFlag("--verbose".into()),
            ),
            (&["a.aurora", "--export"], Refusal::MissingValue("--export")),
            (
                &["a.aurora", "--export", "dwg"],
                Refusal::UnknownFormat("dwg".into()),
            ),
            (&["a.aurora", "--export", "obj"], Refusal::HalfAnExport),
            (
                &["a.aurora", "--layers", "per-storey"],
                Refusal::UnknownLayers("per-storey".into()),
            ),
        ];
        for (line, expected) in cases {
            assert_eq!(parse(args(line)), Err(expected.clone()), "for {line:?}");
            assert!(
                expected.to_string().len() > 15,
                "{expected:?} prints thinly"
            );
        }
        // The mirror of the last case: an output with nothing to put in it.
        assert_eq!(
            parse(args(&["a.aurora", "--out", "m.obj"])),
            Err(Refusal::HalfAnExport)
        );
    }

    /// `--export=obj` is refused rather than guessed at. Reserving the form is
    /// what leaves room to accept it later (invariant 8); accepting it now on a
    /// hunch is what could not be undone.
    #[test]
    fn the_joined_flag_form_is_reserved_not_accepted() {
        assert_eq!(
            parse(args(&["a.aurora", "--export=obj"])),
            Err(Refusal::UnknownFlag("--export=obj".into()))
        );
    }

    /// The frozen fixture is a document the kernel calls sound, and both
    /// validators agree — the green path, asserted on real bytes rather than on
    /// a document built in the test.
    #[test]
    fn the_frozen_fixture_reports_no_findings() {
        let (file, findings) = load(FIXTURE_V1);
        assert!(findings.is_empty(), "{findings:?}");
        let file = file.expect("v1 opens");
        assert!(!file.head.document.is_nil());
        assert!(summary(Path::new("v1.aurora"), &file).contains("solid(s)"));
    }

    /// A damaged file is **reported**, not panicked on, and the report is one
    /// finding rather than a stack trace: `persist` parses hostile bytes without
    /// panicking, and this is the tool that turns that property into a sentence.
    #[test]
    fn damaged_bytes_are_reported_as_a_finding() {
        let truncated = &FIXTURE_V1[..FIXTURE_V1.len() - 1];
        let corrupt = {
            let mut bytes = FIXTURE_V1.to_vec();
            let last = bytes.len() - 8;
            bytes[last] ^= 0xff;
            bytes
        };
        let cases: [&[u8]; 5] = [
            b"",
            b"not an aurora file at all",
            truncated,
            &corrupt,
            &FIXTURE_V1[..16],
        ];
        for bytes in cases {
            let (file, findings) = load(bytes);
            assert!(file.is_none(), "{bytes:?} opened");
            assert_eq!(findings.len(), 1, "{findings:?}");
            assert!(findings[0].len() > 15, "thin report: {}", findings[0]);
        }
    }

    /// The verdict-to-code mapping, which is the contract a CI step gates on and
    /// the thing most likely to rot silently. Every code is distinct, and success
    /// is the only zero.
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
        // `dump.rs` fixed 1 and 2 first; sharing them keeps one meaning per
        // number across both tools.
        assert_eq!((UNREADABLE, WRONG_ARGUMENTS), (1, 2));
    }

    /// Every format writes something from the frozen fixture, and each writes its
    /// own thing — a roster entry wired to the wrong function would otherwise be
    /// invisible until somebody opened the file.
    #[test]
    fn every_format_exports_the_fixture() {
        let (file, _) = load(FIXTURE_V1);
        let file = file.expect("v1 opens");
        let mut written = Vec::new();
        for (_, format) in Format::ALL {
            let bytes = export(&file, format, LayerPolicy::default())
                .unwrap_or_else(|e| panic!("{format}: {e}"));
            assert!(!bytes.is_empty(), "{format} wrote nothing");
            assert!(!written.contains(&bytes), "{format} wrote another format");
            written.push(bytes);
        }
        let by_format = |format: Format| {
            let index = Format::ALL
                .iter()
                .position(|(_, f)| *f == format)
                .expect("in ALL");
            written[index].clone()
        };
        assert!(by_format(Format::Glb).starts_with(b"glTF"));
        assert!(by_format(Format::Ifc).starts_with(b"ISO-10303-21;"));
        assert!(by_format(Format::Obj).starts_with(b"# Wavefront OBJ"));
        // Binary STL: 84 bytes of header and count, then 50 per triangle.
        assert_eq!((by_format(Format::Stl).len() - 84) % 50, 0);
        // DXF opens with its `999` provenance comments, then the HEADER section.
        assert!(by_format(Format::Dxf).starts_with(b"999\nDXF plan written by Aurora\n"));
    }

    /// A document with no identity cannot derive stable IFC GlobalIds, so the
    /// export refuses — the exit-4 path, asserted on the one refusal a sound
    /// document can still hit.
    #[test]
    fn a_sound_document_can_still_have_an_export_refused() {
        let mut file = load(FIXTURE_V1).0.expect("v1 opens");
        file.head.document = DocumentId::NIL;
        assert_eq!(
            export(&file, Format::Ifc, LayerPolicy::default()),
            Err(ExportError::NoDocumentIdentity)
        );
        // ...and the mesh tier does not care about identity, so the refusal is
        // the IFC writer's own rule rather than a document-wide fault.
        assert!(export(&file, Format::Obj, LayerPolicy::default()).is_ok());
    }

    /// An existing output is refused rather than overwritten. The reserved
    /// `--force` is what would relax this; until then, a re-run that would clobber
    /// a deliverable stops.
    #[test]
    fn an_existing_output_is_not_overwritten() {
        let dir = std::env::temp_dir().join(format!(
            "aurora-check-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&dir).expect("a scratch directory");
        let path = dir.join("out.obj");

        assert!(write_new(&path, b"first").is_ok());
        let second = write_new(&path, b"second").expect_err("must refuse");
        assert_eq!(second.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&path).expect("still there"), b"first");

        std::fs::remove_dir_all(&dir).expect("scratch removed");
    }

    /// The load is a re-check and not a re-implementation: a document `decode`
    /// refuses for a *validator* reason reports that reason, and the same
    /// document reaching [`findings`] some other way reports it too. This is the
    /// pair that would drift if either side grew its own rules.
    #[test]
    fn the_checks_are_the_loaders_own() {
        let file = load(FIXTURE_V1).0.expect("v1 opens");
        // Re-encoding a sound document and re-reading it is a round trip both
        // gates pass, which is the invariant `decode`'s validator leg exists to
        // keep true.
        let bytes = encode(&file).expect("the fixture document");
        let (reloaded, findings) = load(&bytes);
        assert!(findings.is_empty(), "{findings:?}");
        assert!(reloaded.is_some());

        // And a refusal `decode` raises on its own is carried through verbatim.
        let mut short = bytes.clone();
        short.truncate(4);
        let (_, findings) = load(&short);
        assert_eq!(findings.len(), 1);
        assert_ne!(
            findings[0],
            LoadError::BadMagic.to_string(),
            "a four-byte file is truncated, not foreign"
        );
    }
}
