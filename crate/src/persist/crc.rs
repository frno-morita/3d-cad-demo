//! CRC-32, the container's damage detector. Task `F0`.
//!
//! **CRC-32/ISO-HDLC** — the reflected `0xEDB8_8320` polynomial, initial and
//! final `0xFFFF_FFFF` — which is PNG's, gzip's and zlib's. Chosen for what it
//! guarantees rather than for its popularity: within a codeword shorter than the
//! polynomial's period it detects *every* single-bit error, *every* odd number of
//! bit errors, every burst up to 32 bits, and every double-bit error. Those are
//! the failure modes of the transports a document actually crosses — a truncated
//! write, a flipped bit in storage, a byte range dropped by a bad USB cable.
//!
//! **It is not a security boundary, and must never be used as one.** A CRC is
//! linear: anyone can edit a payload and repair its checksum. The refusals in
//! this container mean "these bytes were damaged", never "these bytes were not
//! tampered with". PERSISTENCE.md §7.2's content addressing — `hash(bytes)` as a
//! revision identity, and the parent-revision hash in
//! [`Head`](super::Head) — is a *different* function with different
//! requirements, which is why [`RevisionHash`](super::RevisionHash) is 32 opaque
//! bytes and nothing here fills it.
//!
//! Hand-rolled because P2 forbids the dependency, and it is 30 lines: the
//! 256-entry table is built by a `const fn` at compile time, so there is no
//! initialisation to get wrong and no lazily-populated static to make the first
//! save slower than the second.

/// The reflected form of the CRC-32 polynomial (`x^32 + x^26 + x^23 + … + 1`).
const POLYNOMIAL: u32 = 0xEDB8_8320;

/// Both the initial register value and the final inversion mask. Non-zero so
/// that leading zero bytes change the result — a checksum that cannot tell
/// `[0, 0, 1]` from `[0, 1]` is no use against truncation.
const SEED: u32 = 0xFFFF_FFFF;

/// One byte's worth of polynomial division, for all 256 bytes.
const fn build_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut index = 0usize;
    while index < 256 {
        let mut value = index as u32;
        let mut bit = 0;
        while bit < 8 {
            value = if value & 1 == 1 {
                (value >> 1) ^ POLYNOMIAL
            } else {
                value >> 1
            };
            bit += 1;
        }
        table[index] = value;
        index += 1;
    }
    table
}

/// Computed by the compiler, not at run time.
static TABLE: [u32; 256] = build_table();

/// An in-progress CRC-32.
///
/// Incremental because a chunk's checksum covers its id followed by its payload,
/// and the payload is a borrowed slice that must not be copied into a
/// concatenation just to be checksummed.
pub(super) struct Crc32(u32);

impl Default for Crc32 {
    fn default() -> Self {
        Self(SEED)
    }
}

impl Crc32 {
    /// A fresh checksum over nothing.
    pub(super) fn new() -> Self {
        Self::default()
    }

    /// Fold more bytes in. Feeding `a` then `b` gives the checksum of `a ++ b`.
    pub(super) fn update(&mut self, bytes: &[u8]) {
        let mut crc = self.0;
        for &byte in bytes {
            let index = ((crc ^ u32::from(byte)) & 0xFF) as usize;
            crc = TABLE[index] ^ (crc >> 8);
        }
        self.0 = crc;
    }

    /// The checksum of everything folded in so far.
    pub(super) fn finish(self) -> u32 {
        self.0 ^ SEED
    }
}

/// The checksum of one contiguous byte string.
pub(super) fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = Crc32::new();
    crc.update(bytes);
    crc.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    /// The published check value for CRC-32/ISO-HDLC. This is the algorithm's
    /// identity: it pins the polynomial, the reflection, the seed and the final
    /// inversion in one number, so any of the four drifting is caught here rather
    /// than by a user whose files stop opening.
    #[test]
    fn the_check_value_is_the_standard_one() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    /// The empty message checksums to zero — a consequence of seeding and
    /// inverting with the same mask, and the reason an empty payload needs no
    /// special case anywhere in the container.
    #[test]
    fn the_empty_message_checksums_to_zero() {
        assert_eq!(crc32(b""), 0);
    }

    /// The property the container actually relies on: **every** single-bit error
    /// in a message this size is not merely detected but distinguishable, since
    /// each flip lands on its own syndrome. 512 flips, 512 distinct checksums,
    /// none of them the original.
    #[test]
    fn every_single_bit_flip_gives_its_own_checksum() {
        let message: Vec<u8> = (0..64u8).collect();
        let clean = crc32(&message);

        let mut seen = HashSet::new();
        for byte in 0..message.len() {
            for bit in 0..8 {
                let mut damaged = message.clone();
                damaged[byte] ^= 1 << bit;
                let crc = crc32(&damaged);
                assert_ne!(crc, clean, "flip at byte {byte} bit {bit} went unnoticed");
                assert!(seen.insert(crc), "flip at byte {byte} bit {bit} collided");
            }
        }
        assert_eq!(seen.len(), message.len() * 8);
    }

    /// Truncation changes the checksum even when the dropped bytes are zeros,
    /// which is what the non-zero seed buys.
    #[test]
    fn dropping_trailing_zeros_changes_the_checksum() {
        assert_ne!(crc32(&[0u8; 4]), crc32(&[0u8; 3]));
        assert_ne!(crc32(&[0u8; 1]), crc32(b""));
    }

    /// Splitting the input anywhere gives the same answer as one pass, which is
    /// what lets a chunk's id and its borrowed payload be checksummed together
    /// without joining them first.
    #[test]
    fn folding_in_pieces_equals_one_pass() {
        let message: Vec<u8> = (0..37u8).map(|n| n.wrapping_mul(7)).collect();
        let whole = crc32(&message);

        for split in 0..=message.len() {
            let mut crc = Crc32::new();
            crc.update(&message[..split]);
            crc.update(&message[split..]);
            assert_eq!(crc.finish(), whole, "split at {split}");
        }
    }
}
