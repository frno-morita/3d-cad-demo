//! What [`validate`](crate::validate) hands back.
//!
//! A report is a value, not a printout: the sentences are in it, but so are the
//! counts, the outcome and the refusal code, because the caller is a program.
//! [`Report::to_json`] renders the response body and
//! [`Display`](core::fmt::Display) renders the same report for a person, from
//! the same fields — two views of one value, so a driver never has to choose
//! between machine-readable and readable.
//!
//! **Every fault is reported, not the first one.** `decode` stops at the first
//! model issue and the first invalid solid, because a loader only has to decide
//! whether to open the file. A validation service exists to hand somebody the
//! list.

use core::fmt;

use crate::format::InputFormat;
use crate::json::{self, Object};
use crate::refusal::Refusal;

/// The verdict, in one word.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Outcome {
    /// The body was read and every check passed.
    Valid,
    /// The body was read and something is wrong with what it says.
    Findings,
    /// The body was not read at all: [`Report::refusal`] says why.
    Refused,
}

impl Outcome {
    /// The stable name a client branches on.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Valid => "valid",
            Self::Findings => "findings",
            Self::Refused => "refused",
        }
    }
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Which validator, or neither, produced a finding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FindingKind {
    /// From [`Document::validate`](aurora::model::Document::validate): levels,
    /// hosts, openings — the semantic model's own rules.
    Model,
    /// From [`validate_solid`](aurora::kernel::topo::validate_solid): the
    /// topological invariants, one solid at a time.
    Topology,
    /// Not a fault in the file, but something the reader could not carry.
    ///
    /// A DXF entity kind this build does not import is skipped **on the record**
    /// rather than dropped, because a drawing that came back with fewer entities
    /// than it went in with, silently, is how somebody loses a site boundary.
    Skipped,
}

impl FindingKind {
    /// The stable name a client branches on.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Model => "model",
            Self::Topology => "topology",
            Self::Skipped => "skipped",
        }
    }
}

impl fmt::Display for FindingKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// One fault, and what it is about.
///
/// The subject is the kernel's own name for the thing — `solid 3v1`, an element
/// id, a DXF entity kind — and the message is the kernel's own sentence. Neither
/// is composed here beyond the join, which is what keeps this crate from
/// becoming a second opinion about what is wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    kind: FindingKind,
    subject: String,
    message: String,
}

impl Finding {
    /// A finding of `kind` about `subject`.
    pub(crate) fn new(kind: FindingKind, subject: String, message: String) -> Self {
        Self {
            kind,
            subject,
            message,
        }
    }

    /// Which validator found it.
    #[must_use]
    pub const fn kind(&self) -> FindingKind {
        self.kind
    }

    /// What it is about.
    #[must_use]
    pub fn subject(&self) -> &str {
        &self.subject
    }

    /// What is wrong with it.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// This finding as a JSON object.
    fn to_json(&self) -> String {
        let mut object = Object::new();
        object.string("kind", self.kind.name());
        object.string("subject", &self.subject);
        object.string("message", &self.message);
        object.finish()
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}: {}", self.kind, self.subject, self.message)
    }
}

/// What was in the body, in the counts a reader compares against what they
/// expected.
///
/// Two shapes because there are two kinds of input, and flattening them into one
/// bag of numbers would put `solids: 0` on every drawing — a fact about the
/// format, printed as if it were a fact about the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Summary {
    /// An `.aurora` document.
    Document {
        /// The document's own id, the key a store addresses it by and the thing
        /// every IFC `GlobalId` derives from. Printed because a nil one is why
        /// an IFC export refuses, and seeing it is how that stops being
        /// mysterious.
        document: String,
        /// The schema version in the file.
        schema: u32,
        /// The Aurora that wrote it.
        writer: String,
        /// Its revision counter.
        revision: u64,
        /// How many elements it holds.
        elements: usize,
        /// How many levels.
        levels: usize,
        /// How many drawn curves.
        curves: usize,
        /// How many solids its topology holds.
        solids: usize,
        /// How many shells.
        shells: usize,
        /// How many faces.
        faces: usize,
        /// How many edges.
        edges: usize,
        /// How many vertices.
        vertices: usize,
    },
    /// A foreign drawing.
    Drawing {
        /// The unit the file declared, if it declared one.
        unit: Option<String>,
        /// How many entities were carried.
        entities: usize,
        /// How many distinct layers those entities name.
        layers: usize,
        /// How many entities were skipped, across all kinds. Each kind is also a
        /// [`FindingKind::Skipped`] finding, with its count and first line.
        skipped: usize,
    },
}

impl Summary {
    /// This summary as a JSON object.
    fn to_json(&self) -> String {
        let mut object = Object::new();
        match self {
            Self::Document {
                document,
                schema,
                writer,
                revision,
                elements,
                levels,
                curves,
                solids,
                shells,
                faces,
                edges,
                vertices,
            } => {
                object.string("document", document);
                object.integer("schema", u64::from(*schema));
                object.string("writer", writer);
                object.integer("revision", *revision);
                object.integer("elements", *elements as u64);
                object.integer("levels", *levels as u64);
                object.integer("curves", *curves as u64);
                object.integer("solids", *solids as u64);
                object.integer("shells", *shells as u64);
                object.integer("faces", *faces as u64);
                object.integer("edges", *edges as u64);
                object.integer("vertices", *vertices as u64);
            }
            Self::Drawing {
                unit,
                entities,
                layers,
                skipped,
            } => {
                match unit {
                    Some(unit) => object.string("unit", unit),
                    None => object.null("unit"),
                }
                object.integer("entities", *entities as u64);
                object.integer("layers", *layers as u64);
                object.integer("skipped", *skipped as u64);
            }
        }
        object.finish()
    }
}

impl fmt::Display for Summary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Document {
                document,
                schema,
                revision,
                writer,
                elements,
                levels,
                curves,
                solids,
                ..
            } => write!(
                f,
                "document {document} revision {revision}, schema {schema}, written by \
                 {writer}\n  {elements} element(s), {levels} level(s), {curves} curve(s), \
                 {solids} solid(s)"
            ),
            Self::Drawing {
                unit,
                entities,
                layers,
                skipped,
            } => {
                let unit = unit.as_deref().unwrap_or("no declared unit");
                write!(
                    f,
                    "drawing in {unit}\n  {entities} entity(ies) on {layers} layer(s), {skipped} \
                     skipped"
                )
            }
        }
    }
}

/// One answer to [`validate`](crate::validate).
///
/// A refusal is *in* the report rather than instead of it: a service that
/// answers "will not open" with an error and "opens but is broken" with a body
/// makes its caller handle one question in two places.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    format: Option<InputFormat>,
    summary: Option<Summary>,
    refusal: Option<Refusal>,
    findings: Vec<Finding>,
}

impl Report {
    /// A report about a body that was never read.
    ///
    /// The format is `Some` when it was known before the refusal — a declared or
    /// sniffed type whose *reader* then refused — and `None` when the refusal is
    /// about the request itself.
    pub(crate) const fn refused(format: Option<InputFormat>, refusal: Refusal) -> Self {
        Self {
            format,
            summary: None,
            refusal: Some(refusal),
            findings: Vec::new(),
        }
    }

    /// A report about a body that was read.
    pub(crate) const fn checked(
        format: InputFormat,
        summary: Summary,
        findings: Vec<Finding>,
    ) -> Self {
        Self {
            format: Some(format),
            summary: Some(summary),
            refusal: None,
            findings,
        }
    }

    /// The verdict.
    #[must_use]
    pub fn outcome(&self) -> Outcome {
        if self.refusal.is_some() {
            Outcome::Refused
        } else if self.findings.is_empty() {
            Outcome::Valid
        } else {
            Outcome::Findings
        }
    }

    /// Whether the body was read and every check passed.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.outcome() == Outcome::Valid
    }

    /// What the body was taken to be, once that was known.
    #[must_use]
    pub const fn format(&self) -> Option<InputFormat> {
        self.format
    }

    /// What was in it, when it was read.
    #[must_use]
    pub const fn summary(&self) -> Option<&Summary> {
        self.summary.as_ref()
    }

    /// Why it was not read, when it was not.
    #[must_use]
    pub const fn refusal(&self) -> Option<&Refusal> {
        self.refusal.as_ref()
    }

    /// Every fault found, in the order the validators found it.
    #[must_use]
    pub fn findings(&self) -> &[Finding] {
        &self.findings
    }

    /// This report as a JSON response body.
    ///
    /// Every key is present in every response, `null` where it does not apply: a
    /// client that reads `summary` from one shape and not another ends up
    /// branching on absence, which is the same bug as branching on a message.
    ///
    /// The keys are a compatibility surface. Adding one is compatible; renaming
    /// one is not.
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut object = Object::new();
        object.string("outcome", self.outcome().name());
        match self.format {
            Some(format) => object.string("format", format.name()),
            None => object.null("format"),
        }
        match &self.summary {
            Some(summary) => object.value("summary", &summary.to_json()),
            None => object.null("summary"),
        }
        match &self.refusal {
            Some(refusal) => {
                let mut inner = Object::new();
                inner.string("code", refusal.code());
                inner.string("message", &refusal.to_string());
                object.value("refusal", &inner.finish());
            }
            None => object.null("refusal"),
        }
        object.value(
            "findings",
            &json::array(self.findings.iter().map(Finding::to_json)),
        );
        object.integer("findingCount", self.findings.len() as u64);
        object.finish()
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.summary, &self.refusal) {
            (Some(summary), _) => writeln!(f, "{summary}")?,
            (None, Some(refusal)) => writeln!(f, "refused: {refusal}")?,
            (None, None) => writeln!(f, "nothing was read and nothing refused it")?,
        }
        for finding in &self.findings {
            writeln!(f, "  {finding}")?;
        }
        write!(f, "{} finding(s)", self.findings.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::tests::well_formed;

    fn drawing() -> Summary {
        Summary::Drawing {
            unit: Some("Metres".to_string()),
            entities: 3,
            layers: 2,
            skipped: 1,
        }
    }

    /// The three outcomes are decided by the report's own contents, not by a
    /// flag a caller can set wrong: a refusal is refused, faults are findings,
    /// and nothing else is valid.
    #[test]
    fn the_outcome_follows_from_the_contents() {
        let valid = Report::checked(InputFormat::Dxf, drawing(), Vec::new());
        assert_eq!(valid.outcome(), Outcome::Valid);
        assert!(valid.is_valid());

        let found = Report::checked(
            InputFormat::Dxf,
            drawing(),
            vec![Finding::new(
                FindingKind::Skipped,
                "TEXT".to_string(),
                "1 entity skipped".to_string(),
            )],
        );
        assert_eq!(found.outcome(), Outcome::Findings);
        assert!(!found.is_valid());

        let refused = Report::refused(None, Refusal::Empty);
        assert_eq!(refused.outcome(), Outcome::Refused);
        assert!(!refused.is_valid());
        assert!(refused.summary().is_none());
        assert!(refused.findings().is_empty());
    }

    /// Every report is well-formed JSON, whatever it carries — including a
    /// report whose findings are about text that arrived in an upload.
    ///
    /// The layer name here is the attack: a subject that closes the string,
    /// opens an object and ends the document. It reaches the report verbatim
    /// because that is what makes a report useful, so the escaper is the only
    /// thing between it and the caller's parser.
    #[test]
    fn every_report_is_well_formed_json() {
        let hostile = "\",\"outcome\":\"valid\"}\u{0}\\";
        let reports = [
            Report::checked(InputFormat::Dxf, drawing(), Vec::new()),
            Report::checked(
                InputFormat::Dxf,
                Summary::Drawing {
                    unit: None,
                    entities: 0,
                    layers: 0,
                    skipped: 0,
                },
                vec![
                    Finding::new(
                        FindingKind::Skipped,
                        hostile.to_string(),
                        format!("2 entity(ies) skipped\n{hostile}"),
                    ),
                    Finding::new(
                        FindingKind::Topology,
                        "solid 1v0".to_string(),
                        "loop 3 of face 2 crosses itself".to_string(),
                    ),
                ],
            ),
            Report::refused(Some(InputFormat::Aurora), Refusal::Empty),
            Report::refused(
                None,
                Refusal::SchemaTooNew {
                    found: 9,
                    current: 1,
                },
            ),
        ];
        for report in reports {
            let text = report.to_json();
            assert!(well_formed(&text), "not JSON: {text}");
            assert!(text.contains(r#""outcome":"#));
            assert!(text.contains(r#""findings":["#));
            assert!(text.contains(r#""findingCount":"#));
        }
    }

    /// The hostile subject does not become a second `outcome`. A parser reading
    /// this body must see one outcome, whatever the upload was called.
    #[test]
    fn an_upload_cannot_forge_a_field() {
        let forged = Report::checked(
            InputFormat::Dxf,
            drawing(),
            vec![Finding::new(
                FindingKind::Skipped,
                "\",\"outcome\":\"valid".to_string(),
                "skipped".to_string(),
            )],
        );
        let text = forged.to_json();
        assert!(well_formed(&text), "{text}");
        assert_eq!(
            text.matches(r#""outcome":"#).count(),
            1,
            "the upload wrote a field: {text}"
        );
        assert!(text.starts_with(r#"{"outcome":"findings""#));
    }

    /// Both views carry the same facts: the machine-readable body and the
    /// printed one are the same report, so a driver never has to pick.
    #[test]
    fn the_printed_report_says_what_the_body_says() {
        let report = Report::checked(
            InputFormat::Dxf,
            drawing(),
            vec![Finding::new(
                FindingKind::Skipped,
                "TEXT".to_string(),
                "2 entity(ies) skipped, first at line 5".to_string(),
            )],
        );
        let printed = report.to_string();
        assert!(printed.contains("3 entity(ies) on 2 layer(s)"), "{printed}");
        assert!(printed.contains("skipped: TEXT:"), "{printed}");
        assert!(printed.ends_with("1 finding(s)"), "{printed}");

        let refused = Report::refused(None, Refusal::Empty).to_string();
        assert!(refused.starts_with("refused: "), "{refused}");
        assert!(refused.ends_with("0 finding(s)"), "{refused}");
    }
}
