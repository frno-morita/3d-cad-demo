//! The `HEAD` chunk: what a document is, independent of what is in it. Task `F0`.
//!
//! PERSISTENCE.md §4.2 lists the fields; §4.3.6 and §7.3 say why three of them
//! exist so early. `HEAD` is the first chunk of every file, and its first field
//! is the schema version, so a reader can decide whether it understands a
//! document **before** it interprets a single byte of one. That ordering is not
//! an implementation detail: it is the only reason a version gate can be honest
//! about a file written by a future Aurora.
//!
//! ## Identity from birth (§4.3.6, D12)
//!
//! [`DocumentId`], `revision` and [`RevisionHash`] cost 56 bytes per file and buy
//! a named extension: a sync service does compare-and-swap on the parent
//! revision and detects forks with zero migration, because every file ever saved
//! already carries the fields. Locally they are a lineage stamp. The extension is
//! on the roadmap (§7), not speculation — which is the test `AGENTS.md` invariant
//! 8 asks a design to pass before it leaves room for anything.
//!
//! ## What this module deliberately cannot do
//!
//! It cannot mint a [`DocumentId`] and it cannot read a clock. Both are
//! impurities: `persist` is host-tested pure Rust (invariant 1) that also
//! compiles to `wasm32-unknown-unknown`, where `SystemTime::now` panics and
//! there is no entropy source at all. The values arrive from the boundary, which
//! has `crypto.randomUUID()` and `Date.now()` — so the untestable part of
//! "identity from birth" is three lines in `F2`, and everything downstream of it
//! is tested here.

use super::bytes::{put_i64, put_u16, put_u32, put_u64, Reader};
use super::chunk::ChunkId;
use super::error::LoadError;
use std::fmt;

/// The version of the *payload schema* — what the chunks mean.
///
/// One monotonic number for the whole document (§4.3.2), never a branching set
/// of per-chunk versions: a file is either one this build understands or one it
/// refuses, and a matrix of independently-versioned chunks is a combinatorial
/// space nobody tests.
///
/// **Zero is reserved and never written.** A zeroed buffer is the commonest
/// shape of a corrupt file, and reserving 0 means it fails the version gate
/// rather than passing for the oldest schema.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SchemaVersion(u32);

impl SchemaVersion {
    /// What this build writes. The writer only ever writes the current version
    /// (§4.3.2); older ones exist only to be read.
    ///
    /// `2` since task `F9c`: the `DOC ` georef record carries the vertical
    /// datum, two bytes that change the meaning of every position after them,
    /// which is exactly the shape P6 spends a bump on. The reserved-field
    /// trick `7.2` and `TOOL-106` used is **not available here**: both appended
    /// at a position a prior file provably never reached (no derived element /
    /// no stored frame could exist), where a georeferenced document is the
    /// format's ordinary case since `0.6` and its next bytes — the level
    /// arena's header — are a valid optional-flag pair, so a v1 reader would
    /// misread the datum as arena data and a v2 reader would misread the arena
    /// as a datum. The encoder cannot have it both ways on one version number,
    /// so the number moves.
    ///
    /// `3` since task `TOOL-142`: the `DOC ` chunk carries the curve → Site
    /// parentage map after the relation halves. This is `F9c`'s shape exactly,
    /// not `7.2`'s: the block sits at a position a v2 file *can* reach — the
    /// stored-frames tail is itself an optional count-prefixed block, so a v2
    /// reader handed v3 bytes would misread the owner count as a frame count,
    /// and a v3 reader handed v2 bytes would misread the frame count as an
    /// owner count. Two optional tail blocks cannot coexist on one version
    /// number, so the number moves again. At v3 the owner block is **always
    /// written** (a `0` count is the ordinary "no contours" spelling, legal
    /// there) — the version itself disambiguates, which is what the bump
    /// buys, and the stored-frames tail keeps its absent-when-empty rule.
    ///
    /// `4` since task `TOOL-263`: the `DOC ` chunk carries the contour view
    /// settings (`index_every: u32`, `interval: f64`) after the curve-owner
    /// block and before the stored-frames tail. The position is one a v3 file
    /// *can* reach — the stored-frames tail is optional and may be absent
    /// entirely, so a v3 reader handed v4 bytes would either misread the
    /// twelve settings bytes as a frame count or refuse them as trailing
    /// bytes, and a v4 reader handed v3 bytes would read the frame count (or
    /// the chunk's end) as the settings. Same shape as v3, same answer: at
    /// v4 the block is **always written** — a contour never run is the
    /// `(5, 1.0)` default — the version itself disambiguates, and the
    /// stored-frames tail keeps its absent-when-empty rule. A file below v4
    /// decodes the settings as that default: the honest "the format had
    /// nowhere to put it" reading, the same shape as the v1 georef datum arm.
    ///
    /// `5` since task `TOOL-203`: the `DOC ` chunk carries the document's
    /// sections (`TOOL-152` — a name and a `CPlane` per stored cut) after the
    /// contour settings and before the stored-frames tail. The position is
    /// one a v4 file *can* reach — the stored-frames tail is optional and may
    /// be absent entirely, so a v4 reader handed v5 bytes would either
    /// misread the section count as a frame count or refuse the block as
    /// trailing bytes, and a v5 reader handed v4 bytes would read the frame
    /// count (or the chunk's end) as the section count. Same shape as v3 and
    /// v4, same answer: at v5 the block is **always written** — a document
    /// with no stored cut writes a `0` count, the version itself
    /// disambiguates, and the stored-frames tail keeps its absent-when-empty
    /// rule. A file below v5 decodes the list as empty: the honest reading
    /// of a file written before a section could be saved at all.
    ///
    /// `6` since task `TOOL-449`: the `DOC ` chunk carries the document's
    /// named parameters — a count and that many `name | tag | value` entries
    /// — after the sections and before the stored-frames tail. The position
    /// is one a v5 file *can* reach — the stored-frames tail is optional and
    /// may be absent entirely, so a v5 reader handed v6 bytes would misread
    /// the param count as a frame count, and a v6 reader handed v5 bytes
    /// would read the frame count (or the chunk's end) as the param count.
    /// Same shape as v3, v4 and v5, same answer, and the answer `7.2`'s
    /// reserved-field trick could NOT give: the reserved-field answer is
    /// available only where no earlier file reaches the position, and a v5
    /// file holding stored frames has them at exactly this position — two
    /// optional count-prefixed tail blocks cannot share one version number.
    /// At v6 the block is **always written** — a document with no params
    /// writes a `0` count, the version itself disambiguates, and the
    /// stored-frames tail keeps its absent-when-empty rule one block later.
    /// A file below v6 decodes the map as empty: the honest "the format
    /// predates a persistable parameter" reading, the same shape as the v1
    /// georef datum arm.
    pub const CURRENT: Self = Self(6);

    /// The oldest this build reads.
    ///
    /// P6's window: **current and current−1 until the first release real users
    /// store work in, then every shipped version forever**, via a migration chain
    /// over the decoded form. Today that is `1..=2`: there has been no release,
    /// so `OLDEST_SUPPORTED` widens with `CURRENT` rather than a migration arm
    /// landing — the decoder reads a v1 georef as *no datum recorded*, which is
    /// the honest meaning of a file that predates the field (see `doc.rs`'s
    /// georef note), and no bytes are rewritten.
    pub const OLDEST_SUPPORTED: Self = Self(1);

    /// Name a version, including one this build cannot read — a fixture
    /// generator and a migration test both need to say "the version before
    /// mine".
    pub const fn new(version: u32) -> Self {
        Self(version)
    }

    /// The raw number.
    pub const fn get(self) -> u32 {
        self.0
    }

    /// Whether this build can decode a document of this schema.
    pub const fn is_supported(self) -> bool {
        self.0 >= Self::OLDEST_SUPPORTED.0 && self.0 <= Self::CURRENT.0
    }
}

/// Which build of Aurora wrote the file. Informative only — **never** branched
/// on, because that is what [`SchemaVersion`] is for.
///
/// Its value is the crate version, resolved at compile time, so no one has to
/// remember to bump it. Three `u16`s rather than a string: fixed width,
/// deterministic, and comparable in a bug report ("this file was written by
/// 0.3.1") without a parser.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WriterVersion {
    /// Major.
    pub major: u16,
    /// Minor.
    pub minor: u16,
    /// Patch.
    pub patch: u16,
}

impl WriterVersion {
    /// The version of the crate doing the writing.
    pub const CURRENT: Self = Self {
        major: parse_component(env!("CARGO_PKG_VERSION_MAJOR")),
        minor: parse_component(env!("CARGO_PKG_VERSION_MINOR")),
        patch: parse_component(env!("CARGO_PKG_VERSION_PATCH")),
    };
}

impl fmt::Display for WriterVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Parse one decimal version component at compile time.
///
/// A malformed component is a build failure rather than a run-time surprise: the
/// panic is const-evaluated, so it can only fire while compiling.
const fn parse_component(text: &str) -> u16 {
    let bytes = text.as_bytes();
    assert!(!bytes.is_empty(), "a crate version component is empty");

    let mut value: u16 = 0;
    let mut index = 0;
    while index < bytes.len() {
        let digit = bytes[index];
        assert!(
            digit.is_ascii_digit(),
            "a crate version component is not decimal"
        );
        value = value * 10 + (digit - b'0') as u16;
        index += 1;
    }
    value
}

/// A document's identity, fixed at creation and never changed (§4.3.6).
///
/// Sixteen opaque bytes — a UUID as bytes, not as text: exact equality, fixed
/// width, deterministic encoding, and no dependency (P2). Layout conformance
/// (the RFC 4122 version and variant bits) is deliberately **not** enforced, so
/// that a document adopted from some other identifier space stays representable;
/// what is enforced is that it is not nil, since a document without identity is a
/// zeroed buffer.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DocumentId([u8; 16]);

impl DocumentId {
    /// The all-zero id: never valid in a file, and the value a decoder refuses.
    pub const NIL: Self = Self([0; 16]);

    /// Adopt sixteen bytes as an id.
    pub const fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    /// The bytes as stored.
    pub const fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }

    /// Whether this is [`DocumentId::NIL`].
    pub fn is_nil(&self) -> bool {
        *self == Self::NIL
    }
}

impl fmt::Display for DocumentId {
    /// Canonical UUID text (`8-4-4-4-12`, lowercase). A raw byte array in a log
    /// line is unreadable, and this id is the key a future document store is
    /// addressed by (§7.3) — it will be read by people.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, byte) in self.0.iter().enumerate() {
            if matches!(index, 4 | 6 | 8 | 10) {
                f.write_str("-")?;
            }
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl fmt::Debug for DocumentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "DocumentId({self})")
    }
}

/// The hash of the revision this one was saved from — the lineage link (§4.3.6),
/// and the seed of §7.2's content addressing.
///
/// Thirty-two opaque bytes, and **nothing in this row computes one**: which
/// function fills it is decided where the critical chunks it covers exist
/// (`F1`), and 32 bytes is the width that leaves SHA-256 and BLAKE3 both open
/// without a schema bump (D12, extension named: §7.2). Zero is legal here,
/// unlike in [`DocumentId`] — it means "no parent", which is the truth for the
/// first revision of every document.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RevisionHash([u8; 32]);

impl RevisionHash {
    /// No parent: the first revision of a document.
    pub const NONE: Self = Self([0; 32]);

    /// Adopt thirty-two bytes as a hash.
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// The bytes as stored.
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Whether this revision declares no parent.
    pub fn is_none(&self) -> bool {
        *self == Self::NONE
    }
}

impl fmt::Debug for RevisionHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_none() {
            return f.write_str("RevisionHash(none)");
        }
        f.write_str("RevisionHash(")?;
        for byte in &self.0 {
            write!(f, "{byte:02x}")?;
        }
        f.write_str(")")
    }
}

/// A wall-clock instant, in milliseconds since the Unix epoch, UTC.
///
/// Milliseconds and signed because the only clock that will ever fill this is
/// `Date.now()` at the boundary, and a clock set before 1970 is a wrong clock
/// rather than an error. Nothing in the loader compares timestamps — not even
/// `modified >= created`: clock skew, timezone-confused system clocks and files
/// copied between machines all produce honest documents that would fail such a
/// check, and refusing to open somebody's drawing over an ordering that means
/// nothing to the model is a worse failure than the one it would catch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Timestamp(i64);

impl Timestamp {
    /// From milliseconds since the Unix epoch.
    pub const fn from_millis(millis: i64) -> Self {
        Self(millis)
    }

    /// Milliseconds since the Unix epoch.
    pub const fn millis(self) -> i64 {
        self.0
    }
}

/// The `HEAD` chunk: everything true of a document that is not its content.
///
/// Plain public fields, like [`Snapshot`](crate::command::history::Snapshot):
/// this is data, every combination of values is representable in the format, and
/// the checks that matter (the version gate, the nil-id refusal) belong to
/// `Head::decode` where a *file* is the thing being judged. A caller building a
/// header for a save should start from [`Head::new`] and set what it means to
/// change, so a field added later defaults rather than breaking the call.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Head {
    /// What the payload chunks mean. First field on disk, so the gate can run
    /// before anything else is interpreted.
    pub schema: SchemaVersion,
    /// Which build wrote the file. Informative; never branched on.
    pub writer: WriterVersion,
    /// The document's identity, fixed at creation.
    pub document: DocumentId,
    /// The revision this one was saved from, or [`RevisionHash::NONE`] for the
    /// first (§4.3.6). A future service does compare-and-swap on it.
    pub parent: RevisionHash,
    /// How many times this document has been saved. Incremented by the caller on
    /// each save (§4.3.6).
    pub revision: u64,
    /// The next [`FeatureId`](crate::kernel::topo::id::FeatureId) the document
    /// will mint.
    ///
    /// **Session state that has to survive the session** (§2). It is `u32`
    /// because `FeatureId` is: a wider field here would only move the overflow
    /// refusal from the mint site to the loader. Getting it wrong mints duplicate
    /// [`PersistentName`](crate::kernel::topo::id::PersistentName)s after a load —
    /// silent corruption, which is why it is in the header rather than derived,
    /// and why `F1` cross-checks it against the largest feature id in the file.
    pub next_feature: u32,
    /// When the document was created.
    pub created: Timestamp,
    /// When it was last saved.
    pub modified: Timestamp,
}

impl Head {
    /// Bytes a `HEAD` payload occupies. Fixed: every field is fixed-width, so a
    /// `HEAD` of any other length is damage, not a variant.
    pub const ENCODED_LEN: usize = 4 + 6 + 16 + 32 + 8 + 4 + 8 + 8;

    /// A header for the first save of a new document.
    ///
    /// Current schema, this build's version, revision 0 with no parent, and a
    /// feature counter of 1 — matching the value the app starts a session with,
    /// so a document that has never been saved and one that has round-tripped
    /// mint the same next name.
    pub const fn new(document: DocumentId, created: Timestamp) -> Self {
        Self {
            schema: SchemaVersion::CURRENT,
            writer: WriterVersion::CURRENT,
            document,
            parent: RevisionHash::NONE,
            revision: 0,
            next_feature: 1,
            created,
            modified: created,
        }
    }

    /// The header the **next save** of this document writes (§4.3.6).
    ///
    /// One save advances exactly three fields, and this is where that sentence
    /// lives — the boundary that owns the clock and the feature counter
    /// (`F2`) hands both in and composes nothing itself, because a
    /// composition assembled at a call site in a `wasm32`-gated module is one
    /// no runner ever compiles a test of (**D40**):
    ///
    /// * `revision` counts saves, **saturating** rather than wrapping. Four
    ///   billion saves is unreachable; a wrapped counter would claim a
    ///   document is older than its own parent, which is the one lie §7.2's
    ///   compare-and-swap cannot detect.
    /// * `next_feature` is the session's issuer, read at save time rather than
    ///   tracked. Dropping it is silent: the file saves clean and `decode`'s
    ///   cross-check refuses it at the *next* load with
    ///   [`LoadError::FeatureCounterBehind`], long after the work that
    ///   produced it.
    /// * `modified` is the caller's clock.
    ///
    /// Everything else is carried: `schema`, `writer`, `document`, `parent`
    /// and `created` are what the document is, not what this save did.
    /// `parent` in particular stays whatever it was — the lineage link is a
    /// hash of the parent revision's bytes, and §7.2 is where computing one
    /// belongs. That is the extension this shape leaves room for (**D12**):
    /// the hash lands in this one constructor rather than at each caller.
    pub const fn for_save(&self, next_feature: u32, at: Timestamp) -> Self {
        Self {
            revision: self.revision.saturating_add(1),
            next_feature,
            modified: at,
            ..*self
        }
    }

    /// The header an encode that is **not a save** writes (`F3a`).
    ///
    /// The same stamps as [`Head::for_save`] — `next_feature` for `decode`'s
    /// cross-check, `modified` for when these bytes were produced — with the
    /// revision deliberately left where it was. `revision` counts *saves*
    /// (§4.3.6), so a background encode that bumped it would put two different
    /// byte strings under one revision number and fork the lineage a future
    /// service does compare-and-swap on. A snapshot is unsaved work sitting on
    /// top of revision *n*, and says so.
    ///
    /// A snapshot still stamps `next_feature`: a snapshot that lied there
    /// would not reopen, which defeats the only reason to take one.
    pub const fn for_snapshot(&self, next_feature: u32, at: Timestamp) -> Self {
        Self {
            next_feature,
            modified: at,
            ..*self
        }
    }

    /// Append the payload.
    ///
    /// Takes the schema version it is given rather than forcing
    /// [`SchemaVersion::CURRENT`], because the fixture generator P6 requires has
    /// to be able to write a version this build would refuse to read. Every real
    /// call starts from [`Head::new`], which is where the current version comes
    /// from.
    pub(super) fn encode(&self, out: &mut Vec<u8>) {
        put_u32(out, self.schema.get());
        put_u16(out, self.writer.major);
        put_u16(out, self.writer.minor);
        put_u16(out, self.writer.patch);
        out.extend_from_slice(self.document.as_bytes());
        out.extend_from_slice(self.parent.as_bytes());
        put_u64(out, self.revision);
        put_u32(out, self.next_feature);
        put_i64(out, self.created.millis());
        put_i64(out, self.modified.millis());
    }

    /// Decode a payload, gating on the schema version.
    ///
    /// Order matters and is the one a hostile file makes you care about: the
    /// length is checked before any field is read, the version before any field
    /// is *believed*, and the nil-id refusal last because it is the only check
    /// here that is about the document rather than about the bytes.
    pub(super) fn decode(payload: &[u8]) -> Result<Self, LoadError> {
        if payload.len() != Self::ENCODED_LEN {
            return Err(LoadError::MalformedChunk {
                id: ChunkId::HEAD,
                expected: Self::ENCODED_LEN,
                found: payload.len(),
            });
        }

        let mut reader = Reader::new(payload);
        let schema = SchemaVersion::new(reader.u32()?);
        if !schema.is_supported() {
            return Err(LoadError::UnsupportedSchema {
                found: schema.get(),
            });
        }

        let writer = WriterVersion {
            major: reader.u16()?,
            minor: reader.u16()?,
            patch: reader.u16()?,
        };
        let document = DocumentId::from_bytes(reader.array()?);
        let parent = RevisionHash::from_bytes(reader.array()?);
        let revision = reader.u64()?;
        let next_feature = reader.u32()?;
        let created = Timestamp::from_millis(reader.i64()?);
        let modified = Timestamp::from_millis(reader.i64()?);

        if document.is_nil() {
            return Err(LoadError::NilDocumentId);
        }

        Ok(Self {
            schema,
            writer,
            document,
            parent,
            revision,
            next_feature,
            created,
            modified,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A header with every field set to something distinguishable, so a codec
    /// that crosses two fields of the same width fails the round-trip.
    fn distinctive() -> Head {
        Head {
            schema: SchemaVersion::CURRENT,
            writer: WriterVersion {
                major: 7,
                minor: 11,
                patch: 13,
            },
            document: DocumentId::from_bytes([
                0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd,
                0xee, 0xff,
            ]),
            parent: RevisionHash::from_bytes([0x5a; 32]),
            revision: u64::MAX - 3,
            next_feature: u32::MAX - 5,
            created: Timestamp::from_millis(-86_400_000),
            modified: Timestamp::from_millis(1_775_000_000_123),
        }
    }

    #[test]
    fn round_trip_preserves_every_field() {
        let head = distinctive();
        let mut out = Vec::new();
        head.encode(&mut out);

        assert_eq!(Head::decode(&out).expect("the header just written"), head);
    }

    /// Fixed width and byte-identical for equal inputs — §4.3.1, the property
    /// §7.2's content addressing is built on.
    #[test]
    fn the_encoding_is_fixed_width_and_deterministic() {
        let head = distinctive();
        let mut first = Vec::new();
        let mut second = Vec::new();
        head.encode(&mut first);
        head.encode(&mut second);

        assert_eq!(first.len(), Head::ENCODED_LEN);
        assert_eq!(first, second);

        let mut other = Vec::new();
        Head::new(DocumentId::from_bytes([1; 16]), Timestamp::from_millis(0)).encode(&mut other);
        assert_eq!(other.len(), Head::ENCODED_LEN);
    }

    /// The version gate can only be honest if the version is readable before
    /// anything else, so its position is pinned in bytes rather than assumed.
    #[test]
    fn the_schema_version_is_the_first_field() {
        let mut out = Vec::new();
        distinctive().encode(&mut out);

        assert_eq!(
            u32::from_le_bytes([out[0], out[1], out[2], out[3]]),
            SchemaVersion::CURRENT.get()
        );
    }

    /// A `HEAD` of the wrong length is damage. Both directions: a short payload
    /// must not read past it, and a long one must not be silently accepted with
    /// trailing bytes nobody looked at.
    #[test]
    fn a_head_of_the_wrong_length_is_refused() {
        let mut clean = Vec::new();
        distinctive().encode(&mut clean);

        for cut in 0..clean.len() {
            assert!(Head::decode(&clean[..cut]).is_err(), "accepted {cut} bytes");
        }

        let mut long = clean.clone();
        long.push(0);
        assert_eq!(
            Head::decode(&long),
            Err(LoadError::MalformedChunk {
                id: ChunkId::HEAD,
                expected: Head::ENCODED_LEN,
                found: Head::ENCODED_LEN + 1,
            })
        );
    }

    /// The gate: newer than this build, older than the window, and the reserved
    /// zero a wiped buffer produces.
    #[test]
    fn a_schema_outside_the_window_is_refused() {
        for version in [
            0,
            SchemaVersion::CURRENT.get() + 1,
            SchemaVersion::OLDEST_SUPPORTED.get() - 1,
            u32::MAX,
        ] {
            let head = Head {
                schema: SchemaVersion::new(version),
                ..distinctive()
            };
            let mut out = Vec::new();
            head.encode(&mut out);

            assert_eq!(
                Head::decode(&out),
                Err(LoadError::UnsupportedSchema { found: version }),
                "schema {version} was not gated"
            );
        }

        assert!(SchemaVersion::CURRENT.is_supported());
        assert!(SchemaVersion::OLDEST_SUPPORTED.is_supported());
        assert!(SchemaVersion::OLDEST_SUPPORTED <= SchemaVersion::CURRENT);
    }

    /// Identity from birth: a document without an id is a zeroed buffer.
    #[test]
    fn a_nil_document_id_is_refused() {
        let head = Head {
            document: DocumentId::NIL,
            ..distinctive()
        };
        let mut out = Vec::new();
        head.encode(&mut out);

        assert_eq!(Head::decode(&out), Err(LoadError::NilDocumentId));
    }

    /// A first revision has no parent, and that is not the same as having a
    /// zero-valued one somewhere else.
    #[test]
    fn a_new_head_declares_no_parent_and_the_current_schema() {
        let head = Head::new(
            DocumentId::from_bytes([9; 16]),
            Timestamp::from_millis(1_700_000_000_000),
        );

        assert!(head.parent.is_none());
        assert_eq!(head.revision, 0);
        assert_eq!(head.schema, SchemaVersion::CURRENT);
        assert_eq!(head.writer, WriterVersion::CURRENT);
        assert_eq!(head.created, head.modified);
        assert!(!head.document.is_nil());
    }

    /// A save advances exactly the three fields it owns, and carries the five
    /// that say what the document *is*. Written out field by field rather than
    /// against a second composition, because a test that repeats the code it
    /// checks passes on the day both are wrong together.
    #[test]
    fn a_save_bumps_the_revision_and_stamps_the_counter_and_the_clock() {
        let before = Head {
            revision: 41,
            ..distinctive()
        };
        let saved = before.for_save(9_001, Timestamp::from_millis(1_800_000_000_000));

        assert_eq!(saved.revision, 42);
        assert_eq!(saved.next_feature, 9_001);
        assert_eq!(saved.modified, Timestamp::from_millis(1_800_000_000_000));

        assert_eq!(saved.schema, before.schema);
        assert_eq!(saved.writer, before.writer);
        assert_eq!(saved.document, before.document);
        assert_eq!(saved.parent, before.parent);
        assert_eq!(saved.created, before.created);
    }

    /// Saturating, not wrapping: a wrapped counter would say a document is
    /// older than its own parent, which is the one lie §7.2's compare-and-swap
    /// cannot detect.
    #[test]
    fn a_saves_revision_saturates_rather_than_wrapping() {
        let full = Head {
            revision: u64::MAX,
            ..distinctive()
        };

        assert_eq!(
            full.for_save(1, Timestamp::from_millis(0)).revision,
            u64::MAX
        );
    }

    /// `F3a`: a snapshot is unsaved work sitting on top of revision *n*. It
    /// stamps the clock and the feature counter — a snapshot that lied about
    /// the counter would not reopen — and touches nothing else at all.
    #[test]
    fn a_snapshot_stamps_the_bytes_without_becoming_a_save() {
        let before = distinctive();
        let at = Timestamp::from_millis(-1_000);
        let shot = before.for_snapshot(77, at);

        assert_eq!(shot.revision, before.revision);
        assert_eq!(shot.next_feature, 77);
        assert_eq!(shot.modified, at);
        assert_eq!(
            shot,
            Head {
                next_feature: 77,
                modified: at,
                ..before
            }
        );

        // The revision is the *only* difference between the two compositions,
        // so the two encodes cannot drift apart in any other field.
        assert_eq!(
            before.for_save(77, at),
            Head {
                revision: shot.revision + 1,
                ..shot
            }
        );
    }

    /// The composition side of the counter contract: what a save writes is
    /// what the loader is handed, so a header composed here decodes back
    /// equal — the same round trip the refusal side is pinned by in
    /// `persist::tests`.
    #[test]
    fn a_composed_head_round_trips_byte_identically() {
        let head = distinctive().for_save(1_234, Timestamp::from_millis(1_775_000_000_123));

        let mut first = Vec::new();
        let mut second = Vec::new();
        head.encode(&mut first);
        // Composed again from the same inputs: identical bytes, which is what
        // §7.2's content addressing is built on (§4.3.1).
        distinctive()
            .for_save(1_234, Timestamp::from_millis(1_775_000_000_123))
            .encode(&mut second);

        assert_eq!(first, second);
        assert_eq!(first.len(), Head::ENCODED_LEN);
        assert_eq!(Head::decode(&first).expect("the header just written"), head);
    }

    /// The writer version is the crate's, resolved at compile time — nobody has
    /// to remember to bump it, and this is what says so.
    #[test]
    fn the_writer_version_tracks_the_crate_version() {
        assert_eq!(
            WriterVersion::CURRENT.to_string(),
            format!(
                "{}.{}.{}",
                env!("CARGO_PKG_VERSION_MAJOR"),
                env!("CARGO_PKG_VERSION_MINOR"),
                env!("CARGO_PKG_VERSION_PATCH")
            )
        );
    }

    /// The id is printed for people (§7.3 addresses a store by it), so its text
    /// is the canonical UUID form and not a debug dump of an array.
    #[test]
    fn a_document_id_prints_in_canonical_uuid_form() {
        let id = DocumentId::from_bytes([
            0x67, 0xe5, 0x50, 0x44, 0x10, 0xb1, 0x42, 0x6f, 0x9a, 0x47, 0x24, 0x9b, 0xc5, 0xf9,
            0x53, 0x24,
        ]);

        assert_eq!(id.to_string(), "67e55044-10b1-426f-9a47-249bc5f95324");
        assert_eq!(
            DocumentId::NIL.to_string(),
            "00000000-0000-0000-0000-000000000000"
        );
    }

    /// The text and the bytes are the same id said twice, and something
    /// outside this crate depends on that: since `F3c` the browser chrome
    /// keys autosave storage by the hex of [`DocumentId::as_bytes`] — the id
    /// crosses the boundary as bytes, because text is a rendering (§7.3) —
    /// while every log line, every refusal and §7.3's future service address
    /// print [`fmt::Display`]. If the two ever disagree, the OPFS lineage a
    /// user's unsaved work is in stops being identifiable from the id in the
    /// file it came from, and nothing else in the repo compares them.
    ///
    /// Byte-order sensitive on purpose: a `rev()` or a swapped pair would
    /// still round-trip through `from_bytes`/`as_bytes` and would still print
    /// *a* UUID, and only this comparison notices.
    #[test]
    fn a_document_id_prints_the_bytes_it_carries() {
        let bytes = [
            0x67, 0xe5, 0x50, 0x44, 0x10, 0xb1, 0x42, 0x6f, 0x9a, 0x47, 0x24, 0x9b, 0xc5, 0xf9,
            0x53, 0x24,
        ];
        let id = DocumentId::from_bytes(bytes);

        assert_eq!(
            id.as_bytes(),
            &bytes,
            "the bytes handed in are the bytes out"
        );
        let hex: String = id
            .as_bytes()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(
            id.to_string().replace('-', ""),
            hex,
            "the canonical text is the bytes in lowercase hex, dashes aside"
        );
        assert_eq!(hex.len(), 32, "sixteen bytes, two hex digits each");
    }
}
