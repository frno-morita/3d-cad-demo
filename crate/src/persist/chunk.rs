//! Chunk identity and framing. Task `F0`.
//!
//! A chunk is `id | length | payload | checksum`, and its id carries **one bit of
//! meaning beyond naming it**: the case of the first letter says whether a reader
//! that does not know the chunk may skip it. That is PNG's trick, adopted
//! deliberately (PERSISTENCE.md §4.1), and it is the whole of Aurora's
//! forward-compatibility story: an old build opens a newer file that only added a
//! thumbnail, and refuses one that added a new geometry kind — without a
//! negotiation, a feature list, or a second version number per chunk.
//!
//! ```text
//! HEAD   critical    an uppercase initial: a reader that does not know it must refuse the file
//! view   ancillary   a lowercase initial: a reader that does not know it must skip it
//! ```
//!
//! **PERSISTENCE.md §4.2 names the ancillary chunks `VIEW` and `THMB` in prose;
//! on disk they are `view` and `thmb`.** The case *is* the criticality — spelling
//! an ancillary chunk in capitals would make it critical and every old build
//! would refuse a file that gained a camera pose. PNG has the same relationship
//! between `IHDR` and `tEXt`. Nothing here defines those two ids: `F1` writes
//! `view`, and THMB is explicitly not built.
//!
//! ## What the checksum covers, and what covers the rest
//!
//! A chunk's checksum covers its **id and payload**, not its length field — again
//! PNG's arrangement. The length is instead covered by the whole-file checksum in
//! `END` (see [`container`](super::container)), so no byte of the file is
//! unprotected, and a damaged length is caught as damage rather than as whatever
//! reframing it happens to produce.

use super::bytes::{put_u32, put_u64, Reader};
use super::crc::Crc32;
use super::error::LoadError;
use std::fmt;

/// Bytes of stored checksum after every payload.
const CHECKSUM_LEN: usize = 4;

/// A four-byte chunk name whose first letter's case is its criticality.
///
/// Four bytes rather than a length-prefixed name so that framing is fixed-size
/// and a scan over a file's structure reads the same number of bytes per chunk
/// however damaged the file is. Ids shorter than four characters are padded with
/// **trailing** spaces (`END `), the arrangement RIFF has used for forty years;
/// interior spaces are refused so that one id has one spelling and
/// [`Container::payload`](super::Container::payload) cannot miss a chunk over
/// whitespace.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChunkId([u8; 4]);

impl ChunkId {
    /// The document header, first chunk in every file. Critical.
    pub const HEAD: Self = Self::literal(*b"HEAD");

    /// The terminator carrying the whole-file checksum, last chunk in every
    /// file. Critical.
    pub const END: Self = Self::literal(*b"END ");

    /// Validate four bytes as an id.
    ///
    /// Returns `None` unless the first byte is an ASCII letter — it has to have a
    /// case, or the chunk has no criticality — and the rest are ASCII
    /// alphanumeric with any spaces confined to the tail.
    pub const fn new(bytes: [u8; 4]) -> Option<Self> {
        if !bytes[0].is_ascii_alphabetic() {
            return None;
        }
        let mut index = 1;
        let mut padding = false;
        while index < 4 {
            let byte = bytes[index];
            if byte == b' ' {
                padding = true;
            } else if padding || !byte.is_ascii_alphanumeric() {
                return None;
            }
            index += 1;
        }
        Some(Self(bytes))
    }

    /// Build an id from a literal, rejecting an illegal one at compile time.
    ///
    /// This is the door every chunk constant in `persist` goes through — `F1`'s
    /// `DOC `/`TOPO`/`view` included — so a mistyped id is a build failure rather
    /// than a chunk no reader recognises.
    pub(super) const fn literal(bytes: [u8; 4]) -> Self {
        match Self::new(bytes) {
            Some(id) => id,
            None => panic!("chunk id literal is not a legal chunk id"),
        }
    }

    /// The four bytes as stored.
    pub const fn as_bytes(&self) -> &[u8; 4] {
        &self.0
    }

    /// Whether a reader that does not know this chunk must refuse the file.
    ///
    /// Uppercase initial: critical. Lowercase: ancillary, and skippable.
    pub const fn is_critical(&self) -> bool {
        self.0[0].is_ascii_uppercase()
    }
}

impl fmt::Display for ChunkId {
    /// Without the padding: `END `, the id, prints as `END` in a sentence.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut len = self.0.len();
        while len > 0 && self.0[len - 1] == b' ' {
            len -= 1;
        }
        for &byte in &self.0[..len] {
            write!(f, "{}", byte as char)?;
        }
        Ok(())
    }
}

impl fmt::Debug for ChunkId {
    /// With the padding, and quoted: a debug dump of a frame should show the four
    /// bytes that are actually on disk.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ChunkId(\"")?;
        for &byte in &self.0 {
            write!(f, "{}", byte as char)?;
        }
        f.write_str("\")")
    }
}

/// One framed chunk, borrowed from the file it was read out of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chunk<'a> {
    id: ChunkId,
    payload: &'a [u8],
}

impl<'a> Chunk<'a> {
    /// Which chunk this is.
    pub const fn id(&self) -> ChunkId {
        self.id
    }

    /// Its payload, still borrowed from the input.
    pub const fn payload(&self) -> &'a [u8] {
        self.payload
    }
}

/// Append one framed chunk.
pub(super) fn write_frame(out: &mut Vec<u8>, id: ChunkId, payload: &[u8]) {
    out.extend_from_slice(id.as_bytes());
    put_u64(out, payload.len() as u64);
    out.extend_from_slice(payload);

    let mut crc = Crc32::new();
    crc.update(id.as_bytes());
    crc.update(payload);
    put_u32(out, crc.finish());
}

/// One framed chunk with the two checksums that judge it, kept apart.
///
/// The pair exists for [`dump`](super::dump), which has to *report* a checksum
/// rather than obey it: a file whose `DOC ` bytes are damaged is exactly the
/// file somebody wants read out loud, and a walk that stops at the first
/// mismatch shows nothing after it. Splitting the verdict from the read is what
/// lets one scanner serve both — the loader turns a mismatch into a refusal,
/// the dump prints it and carries on — so the two can never disagree about
/// where a frame ends.
pub(super) struct Frame<'a> {
    /// The chunk as framed, whatever its checksum says.
    pub(super) chunk: Chunk<'a>,
    /// The checksum the file carries.
    pub(super) stored: u32,
    /// The checksum its bytes actually compute.
    pub(super) computed: u32,
}

impl Frame<'_> {
    /// Whether the stored checksum matches the bytes.
    pub(super) const fn checksum_ok(&self) -> bool {
        self.stored == self.computed
    }
}

/// Read one framed chunk **without judging its checksum**.
///
/// The declared length is a `u64` straight out of the file and is checked
/// against what is left **before** anything is taken on the strength of it
/// (§4.3.3). `u64` rather than PNG's `u32` because on wasm32 `usize` is 32 bits:
/// the width that cannot represent an over-long declaration is the width that
/// silently truncates it into a plausible one.
pub(super) fn scan_frame<'a>(reader: &mut Reader<'a>) -> Result<Frame<'a>, LoadError> {
    let raw: [u8; 4] = reader.array()?;
    let Some(id) = ChunkId::new(raw) else {
        return Err(LoadError::MalformedChunkId { bytes: raw });
    };

    let declared = reader.u64()?;
    let available = reader.remaining().saturating_sub(CHECKSUM_LEN);
    let len = usize::try_from(declared)
        .ok()
        .filter(|len| *len <= available)
        .ok_or(LoadError::OversizedChunk {
            id,
            declared,
            available,
        })?;

    let payload = reader.take(len)?;
    let stored = reader.u32()?;

    let mut crc = Crc32::new();
    crc.update(id.as_bytes());
    crc.update(payload);

    Ok(Frame {
        chunk: Chunk { id, payload },
        stored,
        computed: crc.finish(),
    })
}

/// Read one framed chunk, verifying its checksum.
pub(super) fn read_frame<'a>(reader: &mut Reader<'a>) -> Result<Chunk<'a>, LoadError> {
    let frame = scan_frame(reader)?;
    if !frame.checksum_ok() {
        return Err(LoadError::ChunkChecksum {
            id: frame.chunk.id(),
            declared: frame.stored,
            computed: frame.computed,
        });
    }

    Ok(frame.chunk)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The case bit is the criticality, for every letter and both cases — not a
    /// property of the two ids this row happens to define.
    #[test]
    fn the_case_of_the_first_letter_is_the_criticality() {
        for letter in b'a'..=b'z' {
            let lower = ChunkId::new([letter, b'a', b'a', b'a']).expect("a legal id");
            let upper =
                ChunkId::new([letter.to_ascii_uppercase(), b'a', b'a', b'a']).expect("a legal id");

            assert!(!lower.is_critical(), "{lower:?} should be ancillary");
            assert!(upper.is_critical(), "{upper:?} should be critical");
        }

        assert!(ChunkId::HEAD.is_critical());
        assert!(ChunkId::END.is_critical());
    }

    /// An id has one spelling: letters and digits, spaces only as trailing
    /// padding, and a first byte that has a case at all.
    #[test]
    fn only_letters_digits_and_trailing_padding_are_ids() {
        for legal in [b"HEAD", b"END ", b"doc ", b"V2  ", b"aB3z"] {
            assert!(ChunkId::new(*legal).is_some(), "{legal:?} should be legal");
        }
        for illegal in [
            b"1EAD", // no case on the first byte, so no criticality
            b" EAD", // ditto
            b"HE D", // interior space: two spellings of one name
            b"H\0AD", b"HEA\xff", b"    ",
        ] {
            assert!(
                ChunkId::new(*illegal).is_none(),
                "{illegal:?} should be refused"
            );
        }
    }

    /// Display drops the padding so sentences read, Debug keeps it so a dump is
    /// faithful.
    #[test]
    fn display_trims_the_padding_and_debug_keeps_it() {
        assert_eq!(ChunkId::END.to_string(), "END");
        assert_eq!(ChunkId::HEAD.to_string(), "HEAD");
        assert_eq!(format!("{:?}", ChunkId::END), "ChunkId(\"END \")");
    }

    /// A frame written is a frame read: same id, same payload, nothing left over.
    #[test]
    fn a_written_frame_reads_back() {
        for payload in [vec![], vec![0u8], (0..255u8).collect::<Vec<_>>()] {
            let mut out = Vec::new();
            write_frame(&mut out, ChunkId::HEAD, &payload);

            let mut reader = Reader::new(&out);
            let chunk = read_frame(&mut reader).expect("the frame just written");
            assert_eq!(chunk.id(), ChunkId::HEAD);
            assert_eq!(chunk.payload(), &payload[..]);
            assert_eq!(reader.remaining(), 0);
        }
    }

    /// A declared length larger than the file is the classic decompression-bomb
    /// shape, and the guard is that nothing is allocated on the declaration.
    #[test]
    fn an_oversized_declared_length_is_refused() {
        let mut out = Vec::new();
        write_frame(&mut out, ChunkId::HEAD, &[1, 2, 3, 4]);
        // Overwrite the declared length with a hostile one.
        out[4..12].copy_from_slice(&u64::MAX.to_le_bytes());

        let mut reader = Reader::new(&out);
        assert_eq!(
            read_frame(&mut reader),
            Err(LoadError::OversizedChunk {
                id: ChunkId::HEAD,
                declared: u64::MAX,
                available: 4,
            })
        );
    }

    /// A length that fits the buffer only by eating the checksum is oversized
    /// too — a frame is its payload *and* its checksum.
    #[test]
    fn a_length_that_would_swallow_the_checksum_is_refused() {
        let mut out = Vec::new();
        write_frame(&mut out, ChunkId::HEAD, &[1, 2, 3, 4]);
        out[4..12].copy_from_slice(&8u64.to_le_bytes());

        let mut reader = Reader::new(&out);
        assert!(matches!(
            read_frame(&mut reader),
            Err(LoadError::OversizedChunk { .. })
        ));
    }

    /// No prefix of a frame is a frame.
    #[test]
    fn no_truncation_of_a_frame_is_accepted() {
        let mut out = Vec::new();
        write_frame(&mut out, ChunkId::HEAD, b"payload");

        for cut in 0..out.len() {
            let mut reader = Reader::new(&out[..cut]);
            assert!(read_frame(&mut reader).is_err(), "accepted {cut} bytes");
        }
    }

    /// Damage anywhere in a frame's id or payload changes its checksum, and the
    /// frame is refused rather than returned.
    #[test]
    fn any_damaged_byte_of_a_frame_is_refused() {
        let mut clean = Vec::new();
        write_frame(&mut clean, ChunkId::HEAD, b"payload");

        for byte in 0..clean.len() {
            for bit in [0x01u8, 0x40] {
                let mut damaged = clean.clone();
                damaged[byte] ^= bit;
                let mut reader = Reader::new(&damaged);
                assert!(
                    read_frame(&mut reader).is_err(),
                    "byte {byte} bit {bit:#04x} passed"
                );
            }
        }
    }
}
