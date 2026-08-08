//! Length-checked reads and little-endian writes. Task `F0`.
//!
//! Two rules from PERSISTENCE.md meet in this file:
//!
//! - **§4.3.1, determinism**: integers little-endian, floats as raw IEEE-754
//!   bits, no uninitialised padding. Every write in the format goes through
//!   `put_*` here, so "little-endian" is a property of one file rather than a
//!   convention each codec is trusted to remember. Endianness is not a
//!   portability question in practice — every target Aurora builds for is
//!   little-endian — but the *file* must not inherit the host's choice, or two
//!   hosts encode one document differently and §7.2's content addressing loses
//!   its meaning.
//! - **§4.3.3, hostile input**: [`Reader`] never indexes, never slices, and never
//!   returns a length it has not already checked against the bytes it holds. It
//!   is the only way persist reads, so "the decoder cannot panic on a short file"
//!   is a property of this type rather than of every call site.
//!
//! Floats and text arrived with the DOC/TOPO codecs (`F1`). Two notes on them,
//! because both are places a format loses information quietly:
//!
//! - **An `f64` is its eight IEEE-754 bytes, not a printed number** (§4.1). That
//!   is what makes invariant 2 survive a save: a coordinate read back is the
//!   coordinate written, bit for bit, with no printer/parser pair in between and
//!   no dependence on either one's rounding.
//! - **Text is length-prefixed UTF-8, never NUL-terminated.** A name may
//!   legitimately contain anything the user typed, the empty string included —
//!   `crate/src/model/element.rs#pub fn set_name` stores it verbatim and
//!   distinguishes `None` from `Some("")` — so the length has to be data rather
//!   than a scan for a sentinel.

use super::error::{LoadError, Part};
use glam::{DVec2, DVec3};

/// A cursor over a byte string that refuses to run off the end.
///
/// Borrowed, never copying: payloads are handed out as sub-slices of the caller's
/// buffer, so decoding a document does not duplicate it in memory.
pub(super) struct Reader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    /// Start at the beginning of `bytes`.
    pub(super) const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    /// How far in the cursor has reached. The container needs this to bound the
    /// whole-file checksum at the first byte of `END`.
    pub(super) const fn position(&self) -> usize {
        self.pos
    }

    /// Bytes left unread.
    pub(super) const fn remaining(&self) -> usize {
        self.bytes.len() - self.pos
    }

    /// The next `len` bytes, or [`LoadError::Truncated`].
    ///
    /// `checked_add` guards the cursor arithmetic itself: `len` comes from the
    /// file on the payload path, and `pos + len` on a 32-bit target (wasm32 is
    /// one) is exactly the addition a hostile length is chosen to overflow.
    pub(super) fn take(&mut self, len: usize) -> Result<&'a [u8], LoadError> {
        let end = self
            .pos
            .checked_add(len)
            .filter(|end| *end <= self.bytes.len());
        let Some(end) = end else {
            return Err(LoadError::Truncated {
                need: len,
                found: self.remaining(),
            });
        };
        let slice = &self.bytes[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    /// The next `N` bytes as an array.
    pub(super) fn array<const N: usize>(&mut self) -> Result<[u8; N], LoadError> {
        let mut out = [0u8; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    /// The next byte.
    pub(super) fn u8(&mut self) -> Result<u8, LoadError> {
        Ok(self.array::<1>()?[0])
    }

    /// The next byte as a variant tag of `part`, given how many variants this
    /// build knows.
    ///
    /// The one place a discriminant is turned into a number a `match` may trust,
    /// so "a tag from a newer Aurora is refused rather than silently taken for
    /// the last variant" is a property of this function instead of a habit at
    /// twenty call sites.
    pub(super) fn tag(&mut self, part: Part, known: u8) -> Result<u8, LoadError> {
        let tag = self.u8()?;
        if tag >= known {
            return Err(LoadError::UnknownVariant { part, tag });
        }
        Ok(tag)
    }

    /// The next byte as a flag: `0` absent, `1` present, anything else a refusal.
    ///
    /// Not `!= 0`, which would accept `2` as `true` and make two files encoding
    /// one document differ while both loading — exactly the ambiguity §4.3.1's
    /// determinism rests on not having.
    pub(super) fn present(&mut self, part: Part) -> Result<bool, LoadError> {
        Ok(self.tag(part, 2)? == 1)
    }

    /// The next little-endian `u16`.
    pub(super) fn u16(&mut self) -> Result<u16, LoadError> {
        Ok(u16::from_le_bytes(self.array()?))
    }

    /// The next little-endian `u32`.
    pub(super) fn u32(&mut self) -> Result<u32, LoadError> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    /// The next little-endian `u64`.
    pub(super) fn u64(&mut self) -> Result<u64, LoadError> {
        Ok(u64::from_le_bytes(self.array()?))
    }

    /// The next little-endian `i64`, two's complement.
    ///
    /// Signed because the one field with this type is a timestamp, and a
    /// pre-1970 date is a wrong clock rather than an error — an unsigned field
    /// would turn one into a date 292 million years hence.
    pub(super) fn i64(&mut self) -> Result<i64, LoadError> {
        Ok(i64::from_le_bytes(self.array()?))
    }

    /// The next `f64`, from its raw IEEE-754 bits.
    ///
    /// **Not filtered for finiteness here.** A `NaN` coordinate is a refusal the
    /// *value's* own constructor makes — `Level::new`, `Tolerance::new`,
    /// `CPlane::from_parts` and `MapConversion::new` all fail closed on one —
    /// and a filter at this level would report "the file ended early" for a
    /// problem that is neither structural nor located anywhere a reader could
    /// act on.
    pub(super) fn f64(&mut self) -> Result<f64, LoadError> {
        Ok(f64::from_le_bytes(self.array()?))
    }

    /// The next three `f64`s as a point or a direction.
    pub(super) fn dvec3(&mut self) -> Result<DVec3, LoadError> {
        Ok(DVec3::new(self.f64()?, self.f64()?, self.f64()?))
    }

    /// The next two `f64`s as a parameter-space point.
    pub(super) fn dvec2(&mut self) -> Result<DVec2, LoadError> {
        Ok(DVec2::new(self.f64()?, self.f64()?))
    }

    /// The next length-prefixed UTF-8 string, still borrowed from the input.
    ///
    /// The declared length is checked against the bytes that remain by
    /// [`Reader::take`] before anything is taken on it, and the bytes are then
    /// checked to be UTF-8 rather than transmuted: a `String` built from
    /// arbitrary bytes is undefined behaviour, and lossy replacement would
    /// silently change a name a user typed.
    pub(super) fn text(&mut self) -> Result<&'a str, LoadError> {
        let len = self.u32()? as usize;
        let bytes = self.take(len)?;
        std::str::from_utf8(bytes).map_err(|_| LoadError::MalformedText)
    }
}

/// Append one byte — a variant tag, or a presence flag.
pub(super) fn put_u8(out: &mut Vec<u8>, value: u8) {
    out.push(value);
}

/// Append a presence flag: `1` for a value that is there, `0` for one that is
/// not. Paired with [`Reader::present`].
pub(super) fn put_present(out: &mut Vec<u8>, present: bool) {
    out.push(u8::from(present));
}

/// Append a little-endian `u16`.
pub(super) fn put_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// Append a little-endian `u32`.
pub(super) fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// Append a little-endian `u64`.
pub(super) fn put_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// Append a little-endian `i64`.
pub(super) fn put_i64(out: &mut Vec<u8>, value: i64) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// Append an `f32` as its raw IEEE-754 bits.
///
/// **Nothing in the `.aurora` format uses this**, and nothing should: invariant 2
/// puts f32 at the GPU boundary and a document is not one, so a coordinate stored
/// this way would lose in the file what the kernel keeps in memory. It is here
/// for the *foreign* formats, where the choice is not ours — glTF mandates f32
/// buffers and binary STL has no other float — and it is here rather than in
/// [`export`](super::export) so that "the format's bytes do not inherit the
/// host's endianness" stays a property of this one file (§4.3.1).
pub(super) fn put_f32(out: &mut Vec<u8>, value: f32) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// Append an `f64` as its raw IEEE-754 bits (§4.1: exact, and no printer in the
/// loop).
pub(super) fn put_f64(out: &mut Vec<u8>, value: f64) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// Append a point or a direction, `x` then `y` then `z`.
pub(super) fn put_dvec3(out: &mut Vec<u8>, value: DVec3) {
    put_f64(out, value.x);
    put_f64(out, value.y);
    put_f64(out, value.z);
}

/// Append a parameter-space point, `x` then `y`.
pub(super) fn put_dvec2(out: &mut Vec<u8>, value: DVec2) {
    put_f64(out, value.x);
    put_f64(out, value.y);
}

/// Append the raw bytes of an already length-prefixed value.
///
/// The prefix is written by [`put_count`](super::wire::put_count), which is where
/// the "does this length fit the format's `u32`" refusal lives; splitting it that
/// way keeps every `put_*` here infallible.
pub(super) fn put_raw(out: &mut Vec<u8>, value: &[u8]) {
    out.extend_from_slice(value);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pairing is the invariant: whatever `put_*` writes, `Reader` reads
    /// back, for the extremes of every width the format uses. Widths are checked
    /// too, because a `u32` written as eight bytes round-trips fine on its own
    /// and desynchronises everything after it.
    #[test]
    fn every_width_round_trips_at_its_extremes() {
        let mut out = Vec::new();
        put_u16(&mut out, u16::MAX);
        put_u32(&mut out, u32::MAX);
        put_u64(&mut out, u64::MAX);
        put_i64(&mut out, i64::MIN);
        put_i64(&mut out, 0);
        put_u16(&mut out, 0);
        assert_eq!(out.len(), 2 + 4 + 8 + 8 + 8 + 2);

        let mut reader = Reader::new(&out);
        assert_eq!(reader.u16().expect("u16"), u16::MAX);
        assert_eq!(reader.u32().expect("u32"), u32::MAX);
        assert_eq!(reader.u64().expect("u64"), u64::MAX);
        assert_eq!(reader.i64().expect("i64"), i64::MIN);
        assert_eq!(reader.i64().expect("i64"), 0);
        assert_eq!(reader.u16().expect("u16"), 0);
        assert_eq!(reader.remaining(), 0);
    }

    /// Little-endian is the format's, not the host's: the low byte is first, and
    /// this test says so in bytes rather than by re-reading through the same
    /// code that wrote them.
    #[test]
    fn the_low_byte_is_written_first() {
        let mut out = Vec::new();
        put_u32(&mut out, 0x0403_0201);
        assert_eq!(out, vec![0x01, 0x02, 0x03, 0x04]);
    }

    /// The same, for the width only the foreign formats use. `1.0f32` is
    /// `0x3f800000`, so the bytes say both "four of them" and "low one first".
    #[test]
    fn an_f32_is_four_little_endian_bytes() {
        let mut out = Vec::new();
        put_f32(&mut out, 1.0);
        assert_eq!(out, vec![0x00, 0x00, 0x80, 0x3f]);
    }

    /// No read past the end, at any width, from any starting position — and the
    /// cursor does not move when a read is refused, so a caller that reports the
    /// failure sees the position where it happened.
    #[test]
    fn no_read_runs_past_the_end() {
        let bytes = [1u8, 2, 3];
        for start in 0..=bytes.len() {
            let mut reader = Reader::new(&bytes);
            reader.take(start).expect("a read within the buffer");

            let left = bytes.len() - start;
            assert_eq!(reader.remaining(), left);
            assert!(reader.take(left + 1).is_err(), "over-long take at {start}");
            assert_eq!(reader.remaining(), left, "a refused take moved the cursor");

            if left < 2 {
                assert!(reader.u16().is_err(), "u16 at {start}");
            }
            if left < 4 {
                assert!(reader.u32().is_err(), "u32 at {start}");
            }
            if left < 8 {
                assert!(reader.u64().is_err(), "u64 at {start}");
                assert!(reader.i64().is_err(), "i64 at {start}");
            }
            assert_eq!(reader.position(), start, "a refused read moved the cursor");
        }
    }

    /// The cursor arithmetic itself is hostile-input surface: a length near
    /// `usize::MAX` must refuse rather than wrap into a small, plausible slice.
    #[test]
    fn a_length_that_would_overflow_the_cursor_is_refused() {
        let bytes = [0u8; 8];
        let mut reader = Reader::new(&bytes);
        reader.take(4).expect("half the buffer");

        assert_eq!(
            reader.take(usize::MAX),
            Err(LoadError::Truncated {
                need: usize::MAX,
                found: 4,
            })
        );
    }
}
