//! The refusals. Task `F0`.
//!
//! PERSISTENCE.md §4.3.3 is the rule this file exists to keep: **load is
//! hostile-input parsing.** Today the bytes come off the user's own disk; the
//! stated end state (§7) is bytes off a network service, and the parser will not
//! be rewritten for the occasion. So every way a byte string can fail to be an
//! Aurora document has a variant here, and the decoder returns one instead of
//! panicking, slicing out of range, or allocating on a number it read out of the
//! file.
//!
//! Variants are separate where the *user-visible meaning* differs, following
//! [`HistoryError`](crate::command::history::HistoryError)'s rule that collapsing
//! two refusals makes the rarer one indistinguishable from a bug. "This file is
//! from a newer Aurora" ([`LoadError::UnsupportedSchema`]) and "this file is
//! damaged" ([`LoadError::FileChecksum`]) are different sentences to put in front
//! of somebody who has just lost a drawing.

use super::chunk::ChunkId;
use super::container::CONTAINER_VERSION;
use super::head::SchemaVersion;
use std::fmt;

/// Why a byte string is not a document this build can load.
///
/// Every one of these is reachable from bytes alone — there is no "internal
/// error" variant, because a decoder that can reach one has a defect rather than
/// bad input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LoadError {
    /// A fixed-size field or a declared payload ran past the end of the input.
    /// The commonest shape of a damaged file: a save that was cut short.
    Truncated {
        /// Bytes the read needed.
        need: usize,
        /// Bytes that were left.
        found: usize,
    },
    /// The file does not open with [`MAGIC`](super::MAGIC). Almost always a file
    /// of some other format, so it is worth saying so rather than reporting the
    /// structural confusion that follows.
    BadMagic,
    /// The container framing is not the one this build reads. Distinct from
    /// [`LoadError::UnsupportedSchema`]: this is the *envelope* — how chunks are
    /// laid out — not what the payloads mean.
    UnsupportedContainer {
        /// The version the file declares.
        found: u16,
    },
    /// The payload schema is outside this build's support window
    /// ([`SchemaVersion::OLDEST_SUPPORTED`] ..= [`SchemaVersion::CURRENT`]).
    /// Either a file from a newer Aurora, or one older than the migration window
    /// (P6), or a zero — which is reserved precisely so a zeroed buffer cannot
    /// pass for a version.
    UnsupportedSchema {
        /// The version the file declares.
        found: u32,
    },
    /// Four bytes in the id position are not a legal chunk id. Legality is
    /// checked because the id's case bit is load-bearing — see [`ChunkId`].
    MalformedChunkId {
        /// The bytes as they appeared.
        bytes: [u8; 4],
    },
    /// A chunk declared more payload than the file has left. **This is the
    /// allocation guard** (§4.3.3: bounds are sanity-checked against file size
    /// *before* allocating): the declared length is a `u64` read out of hostile
    /// bytes, and nothing is reserved on the strength of it.
    OversizedChunk {
        /// The chunk that declared it.
        id: ChunkId,
        /// The declared payload length.
        declared: u64,
        /// Payload bytes actually available for it.
        available: usize,
    },
    /// A chunk's stored checksum disagrees with its bytes.
    ChunkChecksum {
        /// The chunk that failed.
        id: ChunkId,
        /// The checksum stored in the file.
        declared: u32,
        /// The checksum its id and payload actually compute.
        computed: u32,
    },
    /// The whole-file checksum in `END` disagrees with the bytes before it. This
    /// is what catches damage to the framing itself — chunk lengths and stored
    /// chunk checksums are not covered by any chunk's own checksum.
    FileChecksum {
        /// The checksum stored in `END`.
        declared: u32,
        /// The checksum the preceding bytes actually compute.
        computed: u32,
    },
    /// A chunk whose payload is fixed-size carries the wrong number of bytes.
    MalformedChunk {
        /// The chunk that failed.
        id: ChunkId,
        /// The payload length the chunk is defined to have.
        expected: usize,
        /// The payload length it carried.
        found: usize,
    },
    /// A chunk the container requires is absent.
    MissingChunk {
        /// `HEAD` or `END`.
        id: ChunkId,
    },
    /// `HEAD` is present but not first, or `END` is present but not last. Both
    /// positions are structural: `HEAD` first is what lets a reader gate on the
    /// schema version before interpreting anything, and `END` last is what makes
    /// the whole-file checksum's range unambiguous.
    Misplaced {
        /// The chunk that is in the wrong place.
        id: ChunkId,
    },
    /// Two chunks share an id. Refused rather than resolved, so that
    /// [`Container::payload`](super::Container::payload) has one answer. Accepting
    /// repeats later would be a backwards-compatible widening; guessing which one
    /// wins now would not be (`AGENTS.md` invariant 8).
    DuplicateChunk {
        /// The repeated id.
        id: ChunkId,
    },
    /// A **critical** chunk this build does not know. The PNG rule, and the whole
    /// point of the case bit: an old Aurora opens a newer file that only added an
    /// ancillary chunk (a thumbnail), and refuses one that added a critical chunk
    /// (a new geometry kind) rather than silently loading a document with a piece
    /// missing.
    UnknownCritical {
        /// The chunk that was skipped over.
        id: ChunkId,
    },
    /// The document id is all zeros. Identity is from birth (§4.3.6): every
    /// document gets a UUID at creation and every file ever written carries it,
    /// so a nil id means a zeroed buffer rather than a document.
    NilDocumentId,
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Truncated { need, found } => write!(
                f,
                "the file ends early: a read needed {need} byte(s) and {found} remain"
            ),
            Self::BadMagic => f.write_str("not an Aurora document: the AURORA magic is missing"),
            Self::UnsupportedContainer { found } => write!(
                f,
                "container version {found} is not readable by this build, which writes version \
                 {CONTAINER_VERSION}"
            ),
            Self::UnsupportedSchema { found } => write!(
                f,
                "document schema version {found} is outside this build's window {}..={}",
                SchemaVersion::OLDEST_SUPPORTED.get(),
                SchemaVersion::CURRENT.get()
            ),
            Self::MalformedChunkId { bytes } => {
                f.write_str("chunk id ")?;
                write_escaped(f, bytes)?;
                f.write_str(" is not ASCII letters with trailing space padding")
            }
            Self::OversizedChunk {
                id,
                declared,
                available,
            } => write!(
                f,
                "chunk {id} declares {declared} byte(s) of payload and only {available} remain"
            ),
            Self::ChunkChecksum {
                id,
                declared,
                computed,
            } => write!(
                f,
                "chunk {id} stores checksum {declared:#010x} and its bytes compute {computed:#010x}"
            ),
            Self::FileChecksum { declared, computed } => write!(
                f,
                "the file stores checksum {declared:#010x} and its bytes compute {computed:#010x}"
            ),
            Self::MalformedChunk {
                id,
                expected,
                found,
            } => write!(
                f,
                "chunk {id} must carry exactly {expected} byte(s) of payload, not {found}"
            ),
            Self::MissingChunk { id } => write!(f, "the file has no {id} chunk"),
            Self::Misplaced { id } => write!(
                f,
                "chunk {id} is out of place: HEAD opens the file and END closes it"
            ),
            Self::DuplicateChunk { id } => write!(f, "the file carries more than one {id} chunk"),
            Self::UnknownCritical { id } => write!(
                f,
                "critical chunk {id} is not one this build knows how to read"
            ),
            Self::NilDocumentId => f.write_str("the document id is nil"),
        }
    }
}

impl std::error::Error for LoadError {}

/// Why a caller cannot put a chunk into a container.
///
/// Both variants are programming errors rather than data errors, and neither is
/// a panic: a `persist` that panics on a bad call is a `persist` that panics in
/// the browser, and §4.3.3's posture is not "only on the way in".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WriteError {
    /// `HEAD` and `END` are the container's own and are written by
    /// [`Writer::new`](super::Writer::new) and
    /// [`Writer::finish`](super::Writer::finish). A caller pushing one would put
    /// a second copy in the middle of the file.
    Reserved {
        /// The reserved id that was pushed.
        id: ChunkId,
    },
    /// The id is already in this container, and a reader refuses repeats
    /// ([`LoadError::DuplicateChunk`]). Failing at write time keeps the writer
    /// from producing a file it could not read back.
    Duplicate {
        /// The repeated id.
        id: ChunkId,
    },
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Reserved { id } => {
                write!(f, "chunk {id} is the container's own and cannot be pushed")
            }
            Self::Duplicate { id } => write!(f, "chunk {id} is already in this container"),
        }
    }
}

impl std::error::Error for WriteError {}

/// Print four raw bytes readably: an id that failed validation is by definition
/// not known to be printable, and a diagnostic that mangles the terminal is one
/// nobody can paste into a bug report.
fn write_escaped(f: &mut fmt::Formatter<'_>, bytes: &[u8; 4]) -> fmt::Result {
    f.write_str("\"")?;
    for &byte in bytes {
        if byte.is_ascii_graphic() || byte == b' ' {
            write!(f, "{}", byte as char)?;
        } else {
            write!(f, "\\x{byte:02x}")?;
        }
    }
    f.write_str("\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every refusal has to be printable, because the chrome shows the string to
    /// a user whose file did not open. An empty or panicking `Display` is the
    /// failure mode this catches.
    #[test]
    fn every_refusal_prints_something() {
        let id = ChunkId::HEAD;
        let errors = [
            LoadError::Truncated { need: 4, found: 1 },
            LoadError::BadMagic,
            LoadError::UnsupportedContainer { found: 9 },
            LoadError::UnsupportedSchema { found: 9 },
            LoadError::MalformedChunkId {
                bytes: [0x00, 0x7f, b'A', b' '],
            },
            LoadError::OversizedChunk {
                id,
                declared: u64::MAX,
                available: 0,
            },
            LoadError::ChunkChecksum {
                id,
                declared: 1,
                computed: 2,
            },
            LoadError::FileChecksum {
                declared: 1,
                computed: 2,
            },
            LoadError::MalformedChunk {
                id,
                expected: 4,
                found: 5,
            },
            LoadError::MissingChunk { id },
            LoadError::Misplaced { id },
            LoadError::DuplicateChunk { id },
            LoadError::UnknownCritical { id },
            LoadError::NilDocumentId,
        ];

        for error in errors {
            assert!(!error.to_string().is_empty(), "{error:?} printed nothing");
        }

        for error in [WriteError::Reserved { id }, WriteError::Duplicate { id }] {
            assert!(!error.to_string().is_empty(), "{error:?} printed nothing");
        }
    }

    /// A malformed id is raw bytes, and printing them must not depend on their
    /// being printable.
    #[test]
    fn a_malformed_id_prints_its_unprintable_bytes_escaped() {
        let text = LoadError::MalformedChunkId {
            bytes: [b'H', 0x00, 0xff, b'D'],
        }
        .to_string();

        assert!(text.contains("\"H\\x00\\xffD\""), "escaped badly: {text}");
    }
}
