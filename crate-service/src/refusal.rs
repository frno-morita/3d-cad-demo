//! Why a request was not answered.
//!
//! One enum for both operations, following
//! [`LoadError`](aurora::persist::LoadError)'s rule: **separate variants where
//! the next action differs.** "Your file was written by a newer Aurora" and
//! "your file is damaged" are both refusals to open, and they send the reader to
//! different places — upgrade the service, or go back to the machine that wrote
//! it. Variants that would send everybody to the same place stay merged.
//!
//! Every variant carries a stable [`code`](Refusal::code) as well as a sentence.
//! The sentence is for a person and may be reworded; the code is what a client
//! branches on and cannot change without breaking one, so the two are separate
//! fields in the response body rather than one string a caller has to match on.

use core::fmt;

use aurora::persist::{DxfImportError, ExportError, LoadError, SaveError};

use crate::format::{InputFormat, OutputFormat};

/// Why this service refused a request.
///
/// Not `Copy` and not `Eq`: [`ExportError`] carries measured `f64` distances
/// through `TessError`, for the same reason the kernel's `Defect` does — "0.004 m
/// out" is a modelling mistake and "1e-9 m out" is a tolerance that wants
/// raising.
#[derive(Clone, Debug, PartialEq)]
pub enum Refusal {
    /// The body was empty. A request, not a file, is what is wrong.
    Empty,
    /// The body is larger than this request accepts.
    TooLarge {
        /// What arrived.
        bytes: usize,
        /// What was allowed — [`MAX_INPUT_BYTES`](crate::MAX_INPUT_BYTES) unless
        /// the caller said otherwise.
        limit: usize,
    },
    /// Nothing was declared and the bytes match no signature this build knows.
    UnknownFormat,
    /// The format is known and this build has no reader for it.
    NotReadable {
        /// The format that was declared or sniffed.
        format: InputFormat,
    },
    /// A foreign drawing arrived with no tolerance to read it at.
    ToleranceRequired {
        /// The format that needs one.
        format: InputFormat,
    },
    /// The document was written by a **newer** Aurora than this service runs.
    ///
    /// The first thing `container.rs` orders its checks to make reachable, and
    /// the reason the schema gate sits before the unknown-critical refusal: this
    /// is a better sentence to show somebody than "unknown chunk".
    SchemaTooNew {
        /// The schema version in the file.
        found: u32,
        /// The newest this build writes and reads.
        current: u32,
    },
    /// The document's schema is older than this build's migration window.
    SchemaTooOld {
        /// The schema version in the file.
        found: u32,
        /// The oldest this build still reads.
        oldest: u32,
    },
    /// The **container** — the envelope, not the document — is newer than this
    /// build. A different number from the schema, and a different gate
    /// (`container.rs` says so, and has a test whose name says so).
    ContainerTooNew {
        /// The container version in the file.
        found: u16,
        /// The version this build writes and reads.
        current: u16,
    },
    /// The file will not open: any refusal from `decode` that is not one of the
    /// version gates above.
    Damaged(LoadError),
    /// The drawing will not parse.
    Import(DxfImportError),
    /// The document opened and its own validators found faults in it, so it was
    /// not converted.
    ///
    /// Damage put through a writer becomes damage in a second file, in a format
    /// that cannot describe it. The list is [`validate`](crate::validate)'s to
    /// hand over; this refusal only says how many there were, because a caller
    /// that wants them should ask the operation that reports them.
    Unsound {
        /// How many faults the two validators found.
        findings: usize,
    },
    /// There is no path from this input to this output in this build.
    ///
    /// Today that is every DXF conversion: [`import_dxf`](aurora::persist::import_dxf)
    /// yields a neutral drawing — model-space f64 linework — and assembling a
    /// *document* from one is a modelling step (walls, levels, a history entry)
    /// that lives above `persist` and does not exist yet on any surface this
    /// package may call.
    NoPipeline {
        /// What was uploaded.
        from: InputFormat,
        /// What was asked for.
        to: OutputFormat,
    },
    /// The document is sound and the writer refused it — a curved edge, too many
    /// triangles, no document identity to derive IFC ids from.
    Export(ExportError),
    /// The document is sound and could not be re-encoded.
    Save(SaveError),
}

impl Refusal {
    /// A stable, machine-readable name for this refusal.
    ///
    /// **This is a compatibility surface**: a client branches on it, so a code
    /// here may be added but never reworded. Kebab case, no version number, and
    /// deliberately coarser than the variants — `damaged` covers twenty-odd
    /// `LoadError` variants because a client's next action is the same for all
    /// of them, and the sentence carries which one it was.
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Empty => "empty",
            Self::TooLarge { .. } => "too-large",
            Self::UnknownFormat => "unknown-format",
            Self::NotReadable { .. } => "format-not-readable",
            Self::ToleranceRequired { .. } => "tolerance-required",
            Self::SchemaTooNew { .. } => "schema-too-new",
            Self::SchemaTooOld { .. } => "schema-too-old",
            Self::ContainerTooNew { .. } => "container-too-new",
            Self::Damaged(_) => "damaged",
            Self::Import(_) => "import-refused",
            Self::Unsound { .. } => "unsound",
            Self::NoPipeline { .. } => "no-pipeline",
            Self::Export(_) => "export-refused",
            Self::Save(_) => "save-refused",
        }
    }

    /// Whether the request was wrong, rather than the file it carried.
    ///
    /// A transport maps this onto its own vocabulary — over HTTP, "you sent the
    /// wrong request" and "your file did not survive its own validators" are
    /// both 4xx, but only the first is worth retrying with a different call.
    /// Nothing here is ever the *service's* fault: every variant is a property
    /// of the input, which is what makes this binary stateless.
    #[must_use]
    pub const fn is_malformed_request(&self) -> bool {
        matches!(
            self,
            Self::Empty
                | Self::TooLarge { .. }
                | Self::UnknownFormat
                | Self::NotReadable { .. }
                | Self::ToleranceRequired { .. }
                | Self::NoPipeline { .. }
        )
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("the request carried no body"),
            Self::TooLarge { bytes, limit } => write!(
                f,
                "the body is {bytes} byte(s) and this service accepts at most {limit}"
            ),
            Self::UnknownFormat => f.write_str(
                "no format was declared and the body matches no signature this build knows",
            ),
            Self::NotReadable { format } => write!(
                f,
                "this build writes {format} and does not read it: there is no importer for it yet"
            ),
            Self::ToleranceRequired { format } => write!(
                f,
                "reading {format} needs an explicit tolerance: a foreign drawing carries none of \
                 its own, and one that is guessed at is a modelling decision made by a server"
            ),
            Self::SchemaTooNew { found, current } => write!(
                f,
                "this document was written by a newer version of Aurora: schema {found}, and this \
                 service reads up to {current}"
            ),
            Self::SchemaTooOld { found, oldest } => write!(
                f,
                "this document's schema {found} is older than this service's migration window, \
                 which starts at {oldest}"
            ),
            Self::ContainerTooNew { found, current } => write!(
                f,
                "this file's container version {found} is newer than the {current} this service \
                 reads: the envelope changed, not the document"
            ),
            Self::Damaged(error) => write!(f, "this file will not open: {error}"),
            Self::Import(error) => write!(f, "this drawing will not parse: {error}"),
            Self::Unsound { findings } => write!(
                f,
                "this document has {findings} finding(s) of its own and was not converted: \
                 validate it to see them"
            ),
            Self::NoPipeline { from, to } => write!(
                f,
                "this build cannot convert {from} to {to}: reading {from} yields neutral linework, \
                 and assembling a document from it is not part of this service"
            ),
            Self::Export(error) => write!(f, "this document cannot be written: {error}"),
            Self::Save(error) => write!(f, "this document cannot be re-encoded: {error}"),
        }
    }
}

impl std::error::Error for Refusal {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Damaged(error) => Some(error),
            Self::Import(error) => Some(error),
            Self::Export(error) => Some(error),
            Self::Save(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every refusal this service can raise, once each. A `match` over the enum
    /// would not catch a variant added without a code, because `code` matches
    /// too — a list does, and every test below walks it.
    fn every_variant() -> Vec<Refusal> {
        vec![
            Refusal::Empty,
            Refusal::TooLarge { bytes: 1, limit: 0 },
            Refusal::UnknownFormat,
            Refusal::NotReadable {
                format: InputFormat::Ifc,
            },
            Refusal::ToleranceRequired {
                format: InputFormat::Dxf,
            },
            Refusal::SchemaTooNew {
                found: 2,
                current: 1,
            },
            Refusal::SchemaTooOld {
                found: 0,
                oldest: 1,
            },
            Refusal::ContainerTooNew {
                found: 2,
                current: 1,
            },
            Refusal::Damaged(LoadError::BadMagic),
            Refusal::Import(DxfImportError::BinaryDxf),
            Refusal::Unsound { findings: 3 },
            Refusal::NoPipeline {
                from: InputFormat::Dxf,
                to: OutputFormat::Glb,
            },
            Refusal::Export(ExportError::NoDocumentIdentity),
            Refusal::Save(SaveError::ReservedCurve),
        ]
    }

    /// The codes are the contract: distinct, lower case, and each a name rather
    /// than a number. This is the test that has to fail when somebody reuses a
    /// code for a second meaning.
    #[test]
    fn every_refusal_has_its_own_stable_code() {
        let mut seen: Vec<&str> = Vec::new();
        for refusal in every_variant() {
            let code = refusal.code();
            assert!(!seen.contains(&code), "{code} means two things");
            assert!(
                code.bytes().all(|b| b.is_ascii_lowercase() || b == b'-') && !code.is_empty(),
                "{code} is not a stable kebab-case name"
            );
            seen.push(code);
        }
    }

    /// Every refusal explains itself in a sentence, and no two say the same
    /// thing. A refusal a stranger reads on a failed upload is the whole of what
    /// they know, so a thin one is a defect.
    #[test]
    fn every_refusal_says_something_a_person_can_act_on() {
        let mut seen: Vec<String> = Vec::new();
        for refusal in every_variant() {
            let sentence = refusal.to_string();
            assert!(sentence.len() > 20, "{refusal:?} prints thinly: {sentence}");
            assert!(!seen.contains(&sentence), "{refusal:?} repeats a sentence");
            seen.push(sentence);
        }
    }

    /// The version gates read as versions, and say which way they are wrong.
    /// This is the sentence `container.rs` reordered its checks to make
    /// reachable, so its wording is load-bearing.
    #[test]
    fn the_version_gates_name_the_direction() {
        let newer = Refusal::SchemaTooNew {
            found: 2,
            current: 1,
        }
        .to_string();
        assert!(newer.contains("newer version of Aurora"), "{newer}");
        let older = Refusal::SchemaTooOld {
            found: 0,
            oldest: 1,
        }
        .to_string();
        assert!(older.contains("older"), "{older}");
        assert_ne!(
            Refusal::SchemaTooNew {
                found: 2,
                current: 1
            }
            .code(),
            Refusal::ContainerTooNew {
                found: 2,
                current: 1
            }
            .code(),
            "two gates, two codes"
        );
    }

    /// A refusal about the request is separable from a refusal about the file,
    /// and every variant that wraps a kernel error keeps that error reachable as
    /// a source rather than flattening it into a string.
    #[test]
    fn requests_and_files_fail_separately_and_keep_their_cause() {
        use std::error::Error as _;

        for refusal in every_variant() {
            let wraps_a_cause = matches!(
                refusal,
                Refusal::Damaged(_) | Refusal::Import(_) | Refusal::Export(_) | Refusal::Save(_)
            );
            assert_eq!(
                refusal.source().is_some(),
                wraps_a_cause,
                "{refusal:?} disagrees about having a cause"
            );
            assert!(
                !(refusal.is_malformed_request() && wraps_a_cause),
                "{refusal:?} blames the request and the file at once"
            );
        }
    }
}
