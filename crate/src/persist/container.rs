//! The `.aurora` file: magic, container version, chunks, whole-file checksum.
//! Task `F0`.
//!
//! ```text
//! "AURORA\0"                      7 bytes of magic (P3)
//! container version               u16, little-endian
//! HEAD  | len | payload | crc     the header (critical, always first)
//! ...   | len | payload | crc     payload chunks, in the order they were pushed
//! END   | len | payload | crc     the whole-file checksum (critical, always last)
//! ```
//!
//! **Two versions, and they are not the same number.** The container version
//! above describes the *envelope* — how chunks are framed and laid out — and
//! changes only if that framing ever does. [`SchemaVersion`](super::SchemaVersion),
//! inside `HEAD`, describes what the payloads *mean* and moves whenever the model
//! does. Splitting them is what lets `F1`..`F6` bump the schema a dozen times
//! without any of those bumps implying that an old build's framing scan is wrong.
//!
//! ## Why the known-chunk set is an argument
//!
//! [`Container::read`] takes the critical chunks the caller can decode, rather
//! than offering a `reject_unknown_critical` method to call afterwards. The rule
//! it enforces — an unknown *critical* chunk means refuse the file — is the
//! entire value of the case bit, and it fails silently and invisibly when
//! forgotten: the document loads, minus whatever was in the chunk nobody read.
//! Making it a parameter means it cannot be forgotten, only answered.
//!
//! ## The order the checks run in
//!
//! 1. **Magic, then container version.** A file of some other format should say
//!    so, not report structural confusion.
//! 2. **Frame by frame, with each chunk's own checksum.** Damage is reported
//!    where it is, and nothing is allocated on a declared length.
//! 3. **Structure**: `HEAD` first, `END` last.
//! 4. **The whole-file checksum**, which is the only thing covering the framing
//!    itself — chunk lengths and stored chunk checksums are in no chunk's
//!    payload.
//! 5. **Duplicates.**
//! 6. **The header**, and with it the schema gate.
//! 7. **Unknown critical chunks.**
//!
//! Integrity before interpretation, and the schema gate before the unknown-chunk
//! refusal: a file from a newer Aurora usually trips both, and "this document
//! was written by a newer version of Aurora" is a better sentence to show
//! somebody than "unknown chunk".

use super::bytes::{put_u16, Reader};
use super::chunk::{read_frame, write_frame, Chunk, ChunkId};
use super::crc::crc32;
use super::error::{LoadError, WriteError};
use super::head::Head;

/// Bytes of magic.
const MAGIC_LEN: usize = 7;

/// What every `.aurora` file opens with (P3). Distinct from every format Aurora
/// exports, and the trailing NUL keeps a text editor from making it look like a
/// text file.
pub const MAGIC: [u8; MAGIC_LEN] = *b"AURORA\0";

/// The framing this build writes and reads. Not the schema version — see the
/// module header.
pub const CONTAINER_VERSION: u16 = 1;

/// Bytes of whole-file checksum in the `END` chunk.
const FILE_CHECKSUM_LEN: usize = 4;

/// Builds a `.aurora` file: `HEAD` at construction, `END` at [`Writer::finish`],
/// payload chunks in between in push order.
///
/// The two chunks a reader's structure check depends on are therefore written by
/// this type rather than by its caller, which is why
/// [`WriteError::Reserved`] exists: there is no legitimate reason to push a
/// second one into the middle.
///
/// Nothing here can fail on the encoding side — a `Head` is fixed-width and a
/// payload is bytes the caller already has — so `finish` returns the file rather
/// than a `Result`.
pub struct Writer {
    out: Vec<u8>,
    ids: Vec<ChunkId>,
}

impl Writer {
    /// Open a file with `head`.
    pub fn new(head: &Head) -> Self {
        let mut out = Vec::new();
        out.extend_from_slice(&MAGIC);
        put_u16(&mut out, CONTAINER_VERSION);

        let mut payload = Vec::with_capacity(Head::ENCODED_LEN);
        head.encode(&mut payload);
        write_frame(&mut out, ChunkId::HEAD, &payload);

        Self {
            out,
            ids: Vec::new(),
        }
    }

    /// Append a payload chunk.
    ///
    /// Order is preserved and is the caller's to choose; a reader finds chunks by
    /// id, so nothing depends on it beyond the bytes being deterministic (§4.3.1)
    /// — which they are, because a given caller pushes in a given order.
    pub fn push(&mut self, id: ChunkId, payload: &[u8]) -> Result<(), WriteError> {
        if id == ChunkId::HEAD || id == ChunkId::END {
            return Err(WriteError::Reserved { id });
        }
        if self.ids.contains(&id) {
            return Err(WriteError::Duplicate { id });
        }

        self.ids.push(id);
        write_frame(&mut self.out, id, payload);
        Ok(())
    }

    /// Close the file with `END` and its whole-file checksum.
    ///
    /// The checksum covers every byte before the `END` frame — magic, container
    /// version, and every chunk entire, including the length fields and stored
    /// checksums that no chunk's own checksum covers.
    pub fn finish(mut self) -> Vec<u8> {
        let checksum = crc32(&self.out);
        write_frame(&mut self.out, ChunkId::END, &checksum.to_le_bytes());
        self.out
    }
}

/// A `.aurora` file that has been checked and taken apart, still borrowing the
/// bytes it was read from.
///
/// Payloads are sub-slices of the input: reading a document does not copy it, and
/// a codec that wants an owned value says so itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Container<'a> {
    head: Head,
    chunks: Vec<Chunk<'a>>,
}

impl<'a> Container<'a> {
    /// Read a file, given the critical chunk ids this build can decode.
    ///
    /// `HEAD` and `END` are the container's own and are never listed. An unknown
    /// **critical** chunk refuses the file; an unknown **ancillary** chunk is
    /// kept in [`Container::chunks`] for a caller that wants it and is otherwise
    /// ignored, which is what makes a thumbnail added by a newer Aurora harmless
    /// here.
    pub fn read(bytes: &'a [u8], known_critical: &[ChunkId]) -> Result<Self, LoadError> {
        let mut reader = Reader::new(bytes);

        let magic: [u8; MAGIC_LEN] = reader.array()?;
        if magic != MAGIC {
            return Err(LoadError::BadMagic);
        }

        let version = reader.u16()?;
        if version != CONTAINER_VERSION {
            return Err(LoadError::UnsupportedContainer { found: version });
        }

        // Frame by frame. `read_frame` verifies each chunk's own checksum and
        // refuses a declared length the file cannot hold, so nothing below has to
        // wonder whether a payload is really there.
        let mut framed: Vec<(usize, Chunk<'a>)> = Vec::new();
        while reader.remaining() > 0 {
            let start = reader.position();
            framed.push((start, read_frame(&mut reader)?));
        }

        let (_, first) = *framed
            .first()
            .ok_or(LoadError::MissingChunk { id: ChunkId::HEAD })?;
        if first.id() != ChunkId::HEAD {
            return Err(absent_or_misplaced(&framed, ChunkId::HEAD));
        }

        let (end_start, last) = *framed.last().expect("a non-empty file has a last chunk");
        if last.id() != ChunkId::END {
            return Err(absent_or_misplaced(&framed, ChunkId::END));
        }

        if last.payload().len() != FILE_CHECKSUM_LEN {
            return Err(LoadError::MalformedChunk {
                id: ChunkId::END,
                expected: FILE_CHECKSUM_LEN,
                found: last.payload().len(),
            });
        }
        let declared = u32::from_le_bytes(
            last.payload()
                .try_into()
                .expect("a four-byte payload is a four-byte array"),
        );
        let computed = crc32(&bytes[..end_start]);
        if declared != computed {
            return Err(LoadError::FileChecksum { declared, computed });
        }

        for (index, (_, chunk)) in framed.iter().enumerate() {
            if framed[..index]
                .iter()
                .any(|(_, earlier)| earlier.id() == chunk.id())
            {
                return Err(LoadError::DuplicateChunk { id: chunk.id() });
            }
        }

        let head = Head::decode(first.payload())?;

        let inner = &framed[1..framed.len() - 1];
        let mut chunks = Vec::with_capacity(inner.len());
        for (_, chunk) in inner {
            if chunk.id().is_critical() && !known_critical.contains(&chunk.id()) {
                return Err(LoadError::UnknownCritical { id: chunk.id() });
            }
            chunks.push(*chunk);
        }

        Ok(Self { head, chunks })
    }

    /// The document header.
    pub const fn head(&self) -> &Head {
        &self.head
    }

    /// The payload chunks, in file order. `HEAD` and `END` are not among them:
    /// the first is [`Container::head`] and the second is framing.
    pub fn chunks(&self) -> &[Chunk<'a>] {
        &self.chunks
    }

    /// The payload of one chunk, if the file carries it.
    ///
    /// Unambiguous because duplicate ids are refused at read time.
    pub fn payload(&self, id: ChunkId) -> Option<&'a [u8]> {
        self.chunks
            .iter()
            .find(|chunk| chunk.id() == id)
            .map(Chunk::payload)
    }
}

/// Tell "the file has no `HEAD`" from "the `HEAD` is not where it belongs". Two
/// different repairs, so two different sentences.
fn absent_or_misplaced(framed: &[(usize, Chunk<'_>)], id: ChunkId) -> LoadError {
    if framed.iter().any(|(_, chunk)| chunk.id() == id) {
        LoadError::Misplaced { id }
    } else {
        LoadError::MissingChunk { id }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persist::head::{DocumentId, RevisionHash, SchemaVersion, Timestamp};

    /// An ancillary chunk a newer Aurora might add. Lowercase: skippable.
    const VIEW: ChunkId = ChunkId::literal(*b"view");

    /// A critical chunk a newer Aurora might add. Uppercase: not skippable.
    const DOC: ChunkId = ChunkId::literal(*b"DOC ");

    fn head() -> Head {
        Head::new(
            DocumentId::from_bytes([0x31; 16]),
            Timestamp::from_millis(1_775_000_000_000),
        )
    }

    /// A file with a header and two payload chunks, written the way a caller
    /// writes one.
    fn file() -> Vec<u8> {
        let mut writer = Writer::new(&head());
        writer.push(DOC, b"semantic model").expect("a fresh id");
        writer.push(VIEW, b"camera").expect("a fresh id");
        writer.finish()
    }

    /// Assemble a file chunk by chunk, including malformed ones. `END` is given
    /// the correct whole-file checksum wherever it is placed, so a structural
    /// test fails on structure rather than on integrity.
    fn assemble(chunks: &[(ChunkId, Vec<u8>)]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&MAGIC);
        put_u16(&mut out, CONTAINER_VERSION);

        for (id, payload) in chunks {
            if *id == ChunkId::END {
                let checksum = crc32(&out);
                write_frame(&mut out, ChunkId::END, &checksum.to_le_bytes());
            } else {
                write_frame(&mut out, *id, payload);
            }
        }
        out
    }

    fn head_payload() -> Vec<u8> {
        let mut payload = Vec::new();
        head().encode(&mut payload);
        payload
    }

    #[test]
    fn a_written_file_reads_back() {
        let bytes = file();
        let container = Container::read(&bytes, &[DOC]).expect("the file just written");

        assert_eq!(*container.head(), head());
        assert_eq!(container.chunks().len(), 2);
        assert_eq!(container.payload(DOC), Some(&b"semantic model"[..]));
        assert_eq!(container.payload(VIEW), Some(&b"camera"[..]));
        assert_eq!(container.payload(ChunkId::literal(*b"NOPE")), None);
    }

    /// §4.3.1, and the property §7.2 stakes content addressing on: equal input,
    /// identical bytes, every time.
    #[test]
    fn encoding_is_deterministic() {
        assert_eq!(file(), file());
    }

    /// An empty payload is a chunk, not an absence — a codec with nothing to say
    /// this revision must not become a file that fails to parse.
    #[test]
    fn a_chunk_may_carry_an_empty_payload() {
        let mut writer = Writer::new(&head());
        writer.push(DOC, &[]).expect("a fresh id");
        let bytes = writer.finish();

        let container = Container::read(&bytes, &[DOC]).expect("a file with an empty chunk");
        assert_eq!(container.payload(DOC), Some(&[][..]));
    }

    /// A file with no payload chunks at all is still a file. `F0` writes exactly
    /// this one, since DOC and TOPO are `F1`'s.
    #[test]
    fn a_header_only_file_is_valid() {
        let bytes = Writer::new(&head()).finish();
        let container = Container::read(&bytes, &[]).expect("a header-only file");

        assert!(container.chunks().is_empty());
        assert_eq!(container.head().schema, SchemaVersion::CURRENT);
    }

    /// **The truncation invariant.** No prefix of a valid file is a valid file —
    /// a save cut short by a crash, a quota, or a closed tab is refused wherever
    /// it stopped, and refused typed rather than by panicking.
    #[test]
    fn no_prefix_of_a_valid_file_is_accepted() {
        let bytes = file();
        for cut in 0..bytes.len() {
            assert!(
                Container::read(&bytes[..cut], &[DOC]).is_err(),
                "accepted the first {cut} of {} bytes",
                bytes.len()
            );
        }
        assert!(Container::read(&bytes, &[DOC]).is_ok());
    }

    /// **The damage invariant.** Every byte of the file is covered by some
    /// checksum: flip any bit of any byte and the file is refused. This is what
    /// says the framing itself — lengths and stored chunk checksums, which no
    /// chunk's own checksum covers — is protected by `END`.
    #[test]
    fn any_single_bit_of_damage_is_refused() {
        let clean = file();
        for byte in 0..clean.len() {
            for bit in 0..8 {
                let mut damaged = clean.clone();
                damaged[byte] ^= 1 << bit;
                assert!(
                    Container::read(&damaged, &[DOC]).is_err(),
                    "byte {byte} bit {bit} passed unnoticed"
                );
            }
        }
    }

    /// Bytes appended after `END` are not a longer file; they are a different
    /// one.
    #[test]
    fn trailing_bytes_are_refused() {
        let mut bytes = file();
        bytes.extend_from_slice(b"appended");

        assert!(Container::read(&bytes, &[DOC]).is_err());
    }

    /// The case bit, end to end: the ancillary chunk a build does not know is
    /// kept and ignored, the critical one refuses the file.
    #[test]
    fn an_unknown_ancillary_chunk_is_kept_and_an_unknown_critical_one_is_refused() {
        let bytes = file();

        let container = Container::read(&bytes, &[DOC]).expect("view is ancillary");
        assert_eq!(container.payload(VIEW), Some(&b"camera"[..]));

        assert_eq!(
            Container::read(&bytes, &[]),
            Err(LoadError::UnknownCritical { id: DOC })
        );
    }

    /// One id, one chunk — so [`Container::payload`] has one answer.
    #[test]
    fn a_duplicate_chunk_is_refused() {
        let bytes = assemble(&[
            (ChunkId::HEAD, head_payload()),
            (VIEW, b"first".to_vec()),
            (VIEW, b"second".to_vec()),
            (ChunkId::END, Vec::new()),
        ]);

        assert_eq!(
            Container::read(&bytes, &[]),
            Err(LoadError::DuplicateChunk { id: VIEW })
        );
    }

    /// `HEAD` first so the version gate can run before anything is interpreted;
    /// `END` last so the whole-file checksum's range is unambiguous. Present but
    /// misplaced and absent entirely are different refusals.
    #[test]
    fn head_opens_the_file_and_end_closes_it() {
        let misplaced_head = assemble(&[
            (VIEW, b"camera".to_vec()),
            (ChunkId::HEAD, head_payload()),
            (ChunkId::END, Vec::new()),
        ]);
        assert_eq!(
            Container::read(&misplaced_head, &[]),
            Err(LoadError::Misplaced { id: ChunkId::HEAD })
        );

        let no_head = assemble(&[(VIEW, b"camera".to_vec()), (ChunkId::END, Vec::new())]);
        assert_eq!(
            Container::read(&no_head, &[]),
            Err(LoadError::MissingChunk { id: ChunkId::HEAD })
        );

        let misplaced_end = assemble(&[
            (ChunkId::HEAD, head_payload()),
            (ChunkId::END, Vec::new()),
            (VIEW, b"camera".to_vec()),
        ]);
        assert_eq!(
            Container::read(&misplaced_end, &[]),
            Err(LoadError::Misplaced { id: ChunkId::END })
        );

        let no_end = assemble(&[(ChunkId::HEAD, head_payload())]);
        assert_eq!(
            Container::read(&no_end, &[]),
            Err(LoadError::MissingChunk { id: ChunkId::END })
        );

        let empty = assemble(&[]);
        assert_eq!(
            Container::read(&empty, &[]),
            Err(LoadError::MissingChunk { id: ChunkId::HEAD })
        );
    }

    /// A file of some other format says so, rather than reporting whatever
    /// structural confusion its bytes happen to produce.
    #[test]
    fn a_foreign_file_is_refused_by_its_magic() {
        assert_eq!(
            Container::read(b"", &[]),
            Err(LoadError::Truncated {
                need: MAGIC_LEN,
                found: 0
            })
        );
        assert_eq!(
            Container::read(b"not aurora, just bytes", &[]),
            Err(LoadError::BadMagic)
        );

        // A glTF binary, whose magic is also four ASCII bytes and a version.
        assert_eq!(
            Container::read(b"glTF\x02\x00\x00\x00", &[]),
            Err(LoadError::BadMagic)
        );
    }

    /// The envelope version and the payload schema are gated separately, and
    /// neither refusal is the other's.
    #[test]
    fn both_versions_are_gated_and_they_are_different_gates() {
        let mut wrong_container = file();
        wrong_container[MAGIC_LEN..MAGIC_LEN + 2]
            .copy_from_slice(&(CONTAINER_VERSION + 1).to_le_bytes());
        // The framing changed, so the file checksum has to be repaired for this
        // to test the gate rather than the checksum.
        let end_start = wrong_container.len() - (4 + 8 + FILE_CHECKSUM_LEN + 4);
        let repaired = crc32(&wrong_container[..end_start]);
        let mut repaired_file = wrong_container[..end_start].to_vec();
        write_frame(&mut repaired_file, ChunkId::END, &repaired.to_le_bytes());
        assert_eq!(
            Container::read(&repaired_file, &[DOC]),
            Err(LoadError::UnsupportedContainer {
                found: CONTAINER_VERSION + 1
            })
        );

        let future = Head {
            schema: SchemaVersion::new(SchemaVersion::CURRENT.get() + 1),
            ..head()
        };
        let bytes = Writer::new(&future).finish();
        assert_eq!(
            Container::read(&bytes, &[]),
            Err(LoadError::UnsupportedSchema {
                found: SchemaVersion::CURRENT.get() + 1
            })
        );
    }

    /// The container writes `HEAD` and `END` itself, so a caller cannot put a
    /// second one in the middle — and cannot write a file it could not read back.
    #[test]
    fn the_writer_refuses_reserved_and_repeated_ids() {
        let mut writer = Writer::new(&head());

        assert_eq!(
            writer.push(ChunkId::HEAD, &[]),
            Err(WriteError::Reserved { id: ChunkId::HEAD })
        );
        assert_eq!(
            writer.push(ChunkId::END, &[]),
            Err(WriteError::Reserved { id: ChunkId::END })
        );

        writer.push(DOC, b"once").expect("a fresh id");
        assert_eq!(
            writer.push(DOC, b"twice"),
            Err(WriteError::Duplicate { id: DOC })
        );

        // A refused push leaves a file that still reads.
        let bytes = writer.finish();
        let container = Container::read(&bytes, &[DOC]).expect("the refusals wrote nothing");
        assert_eq!(container.payload(DOC), Some(&b"once"[..]));
        assert_eq!(container.chunks().len(), 1);
    }

    /// The header survives the container unchanged — every field, not just the
    /// ones the gate reads.
    #[test]
    fn the_header_crosses_the_container_intact() {
        let head = Head {
            revision: 42,
            next_feature: 9_001,
            modified: Timestamp::from_millis(1_775_000_999_999),
            parent: RevisionHash::from_bytes([0xab; 32]),
            ..head()
        };

        let bytes = Writer::new(&head).finish();
        let container = Container::read(&bytes, &[]).expect("a written file");

        assert_eq!(*container.head(), head);
        assert!(!container.head().parent.is_none());
    }
}
