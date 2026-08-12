//! The front door both operations come through.
//!
//! Three steps, in this order and for this reason: a body that is not there, a
//! body that is too big, and a body of unknown type are all refusals that cost
//! nothing to reach — none of them touches a parser. Only what survives all
//! three is handed to `persist`.

use aurora::kernel::topo::{validate_solid, EntityRef};
use aurora::persist::{decode, DocumentFile, LoadError, SchemaVersion, CONTAINER_VERSION};

use crate::format::{sniff, InputFormat};
use crate::refusal::Refusal;
use crate::report::{Finding, FindingKind};
use crate::request::Request;

/// What this request's body is, or why it will not be read.
///
/// Readability is **not** checked here: each operation names the formats it can
/// act on in its own `match`, so a reader added later is a new arm rather than a
/// new condition here, and no operation carries a branch it can never take.
pub(crate) fn resolve(request: &Request<'_>) -> Result<InputFormat, Refusal> {
    let bytes = request.bytes();
    if bytes.is_empty() {
        return Err(Refusal::Empty);
    }
    if bytes.len() > request.limit() {
        return Err(Refusal::TooLarge {
            bytes: bytes.len(),
            limit: request.limit(),
        });
    }
    request
        .declared()
        .or_else(|| sniff(bytes))
        .ok_or(Refusal::UnknownFormat)
}

/// Decode a document, with the two version gates split out.
pub(crate) fn open(bytes: &[u8]) -> Result<DocumentFile, Refusal> {
    decode(bytes).map_err(classify)
}

/// Turn one [`LoadError`] into the refusal a caller can act on.
///
/// Both version gates arrive as a single variant each — `container.rs` and
/// `head.rs` compare against a supported *window*, so "newer than this build"
/// and "older than the migration window" are one refusal apiece there. They are
/// two different next actions here: upgrade the service, or open the file in
/// something old enough to migrate it. Everything else is `damaged`, because
/// every other next action is the same one.
fn classify(error: LoadError) -> Refusal {
    match error {
        LoadError::UnsupportedSchema { found } if found > SchemaVersion::CURRENT.get() => {
            Refusal::SchemaTooNew {
                found,
                current: SchemaVersion::CURRENT.get(),
            }
        }
        LoadError::UnsupportedSchema { found } => Refusal::SchemaTooOld {
            found,
            oldest: SchemaVersion::OLDEST_SUPPORTED.get(),
        },
        LoadError::UnsupportedContainer { found } if found > CONTAINER_VERSION => {
            Refusal::ContainerTooNew {
                found,
                current: CONTAINER_VERSION,
            }
        }
        other => Refusal::Damaged(other),
    }
}

/// Every fault the kernel's own validators find in `file`.
///
/// Both validators, over the whole document, reporting **all** of it —
/// `crate/examples/check.rs` explains why that is worth doing over a file
/// `decode` already opened, and names this service as the caller that would
/// need it. Nothing is decided here: the model's rules are
/// [`Document::validate`](aurora::model::Document::validate)'s and the
/// topological ones are [`validate_solid`]'s, at the document's **own**
/// tolerance (invariant 4 — never a default, and never this crate's opinion).
pub(crate) fn findings(file: &DocumentFile) -> Vec<Finding> {
    let snapshot = &file.snapshot;
    let mut out = Vec::new();

    // `ModelIssue` has no `Display` and no accessor for the element it names, so
    // the whole variant — element id included — is the message, exactly as
    // `check.rs` prints it. The subject is the document itself because that is
    // the honest granularity available from outside the kernel today.
    for issue in snapshot.document.validate() {
        out.push(Finding::new(
            FindingKind::Model,
            "document".to_string(),
            format!("{issue:?}"),
        ));
    }

    let tolerance = *snapshot.document.tolerance();
    for solid in snapshot.topology.solids().ids() {
        for defect in validate_solid(&snapshot.topology, solid, &tolerance) {
            out.push(Finding::new(
                FindingKind::Topology,
                EntityRef::Solid(solid).to_string(),
                defect.to_string(),
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use aurora::persist::{ChunkId, Head, Part, Writer};

    /// A container carrying nothing but a `HEAD` at `schema`, and its `END`.
    ///
    /// Valid framing and valid checksums, written by the kernel's own
    /// [`Writer`] — which is the only way to reach the schema gate at all,
    /// since every integrity check runs before it. Patching a byte in a real
    /// file cannot get here: it trips the checksum first, which is the design
    /// working.
    fn file_with_schema(schema: u32) -> Vec<u8> {
        let mut head = Head::new(
            aurora::persist::DocumentId::from_bytes([7; 16]),
            aurora::persist::Timestamp::from_millis(0),
        );
        head.schema = SchemaVersion::new(schema);
        Writer::new(&head).finish()
    }

    /// The gate this service exists to carry honestly: a file from a newer
    /// Aurora says so, in those words, rather than confessing structural
    /// confusion about a chunk it does not know.
    #[test]
    fn a_newer_schema_is_told_apart_from_an_older_one() {
        let newer = file_with_schema(SchemaVersion::CURRENT.get() + 1);
        assert_eq!(
            open(&newer).expect_err("a newer schema does not open"),
            Refusal::SchemaTooNew {
                found: SchemaVersion::CURRENT.get() + 1,
                current: SchemaVersion::CURRENT.get(),
            }
        );
        // Zero is reserved and never written, so it is outside the window from
        // below: an older refusal, not a newer one.
        assert_eq!(
            open(&file_with_schema(0)).expect_err("schema zero does not open"),
            Refusal::SchemaTooOld {
                found: 0,
                oldest: SchemaVersion::OLDEST_SUPPORTED.get(),
            }
        );
    }

    /// The envelope's version is a different number and a different gate, and it
    /// is checked before any checksum — which is why patching those two bytes
    /// works where patching the schema could not.
    #[test]
    fn the_container_version_is_its_own_gate() {
        let mut bytes = file_with_schema(SchemaVersion::CURRENT.get());
        let version = aurora::persist::MAGIC.len();
        bytes[version..version + 2].copy_from_slice(&(CONTAINER_VERSION + 1).to_le_bytes());
        assert_eq!(
            open(&bytes).expect_err("a newer container does not open"),
            Refusal::ContainerTooNew {
                found: CONTAINER_VERSION + 1,
                current: CONTAINER_VERSION,
            }
        );
    }

    /// Everything else a loader can refuse stays one refusal with the loader's
    /// own sentence inside it. A service that re-worded these would be a second
    /// opinion about what is wrong with a file.
    #[test]
    fn every_other_load_refusal_is_carried_through_verbatim() {
        for error in [
            LoadError::BadMagic,
            LoadError::Truncated { need: 7, found: 2 },
            LoadError::FileChecksum {
                declared: 1,
                computed: 2,
            },
            LoadError::MissingChunk { id: ChunkId::HEAD },
            LoadError::MalformedText,
            LoadError::Refused {
                part: Part::Document,
            },
        ] {
            assert_eq!(classify(error), Refusal::Damaged(error));
            assert!(Refusal::Damaged(error)
                .to_string()
                .contains(&error.to_string()));
        }
    }

    /// The cheap refusals come first and none of them touches a parser: an empty
    /// body, an oversized body and an unrecognisable body are all decided before
    /// `persist` sees a byte.
    #[test]
    fn a_body_is_refused_before_it_is_parsed() {
        assert_eq!(resolve(&Request::new(b"")), Err(Refusal::Empty));
        assert_eq!(
            resolve(&Request::new(b"0123456789").with_limit(9)),
            Err(Refusal::TooLarge {
                bytes: 10,
                limit: 9
            })
        );
        assert_eq!(
            resolve(&Request::new(b"%PDF-1.7\n")),
            Err(Refusal::UnknownFormat)
        );
        // Exactly at the limit passes the size check — "accepts at most N"
        // means N is accepted — and is refused one step later, for its type.
        assert_eq!(
            resolve(&Request::new(b"0123456789").with_limit(10)),
            Err(Refusal::UnknownFormat),
            "a body exactly at the limit was refused for its size"
        );
    }

    /// A declared format wins over the bytes, so a caller who knows what they
    /// uploaded gets that format's reader and that reader's refusal.
    #[test]
    fn what_the_caller_declares_beats_what_the_bytes_resemble() {
        let request = Request::new(b"%PDF-1.7\n").declaring(InputFormat::Aurora);
        assert_eq!(resolve(&request), Ok(InputFormat::Aurora));
        let sniffed = Request::new(b"0\nSECTION\n2\nENTITIES\n0\nENDSEC\n0\nEOF\n");
        assert_eq!(resolve(&sniffed), Ok(InputFormat::Dxf));
    }
}
