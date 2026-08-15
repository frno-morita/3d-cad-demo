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
use crate::kernel::topo::SolidId;
use crate::model::ModelIssue;
use std::fmt;

/// Which part of a document a refusal is about. Task `F1`.
///
/// One vocabulary rather than a `&'static str`, so a caller can **match** on
/// where a file went wrong — a chrome that wants to say "this file was written
/// by a newer Aurora and uses a projection this build does not have" needs to
/// tell that from "this file's tolerance is not a tolerance", and a string
/// cannot be asked. It is also what keeps the three variants that carry one
/// ([`LoadError::UnknownVariant`], [`LoadError::Refused`],
/// [`LoadError::MalformedArena`]) from multiplying into thirty.
///
/// A part is named here when a decoder can refuse *because of it*, which is why
/// the list is not the list of types in the model: `Element` is here because an
/// element's arena is, `ElementClass` because its tag is, and `Shell` is not,
/// because nothing about a shell can be refused that is not about its arena or
/// its handles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Part {
    /// The `DOC ` chunk as a whole.
    Document,
    /// The `TOPO` chunk as a whole.
    Topology,
    /// The document's active [`Tolerance`](crate::kernel::tol::Tolerance).
    Tolerance,
    /// The display [`Unit`](crate::model::Unit).
    DisplayUnit,
    /// The [`MapConversion`](crate::model::MapConversion) georeference.
    Georef,
    /// An optional value's presence flag.
    Optional,
    /// A stored boolean.
    Boolean,
    /// The level arena.
    Levels,
    /// A [`Level`](crate::model::Level).
    Level,
    /// The element arena.
    Elements,
    /// An [`ElementClass`](crate::model::ElementClass) tag.
    ElementClass,
    /// A [`Provenance`](crate::model::Provenance) tag.
    Provenance,
    /// A derived element's [`Recipe`](crate::model::Recipe): the operation tag
    /// that says what a rebuild replays.
    ///
    /// Distinct from [`Part::Provenance`], which says only *whose* the geometry
    /// is: a file may carry a provenance this build knows and a recipe it does
    /// not, and the two refusals send a reader to different halves of the same
    /// element record.
    Recipe,
    /// A [`ProfileSource`](crate::model::ProfileSource) tag: where the profile a
    /// recipe sweeps comes from.
    ProfileSource,
    /// An element's [`Placement`](crate::model::Placement) frame.
    Placement,
    /// A [`PropertyValue`](crate::model::PropertyValue).
    PropertyValue,
    /// A [`RelationKind`](crate::model::RelationKind) tag.
    RelationKind,
    /// One half of the relation store.
    Relations,
    /// The drawn-curve arena.
    Curves,
    /// The contour view settings (`TOOL-263`): the index cadence and the
    /// interval the heaviest contours are weighed against.
    ///
    /// Distinct from [`Part::Curves`], which is the arena the contours live
    /// in: a refusal here is about the two document-wide numbers the draw
    /// producer reads — a non-finite or non-positive interval — never about
    /// one curve, and a reader sent to the arena would look for a damaged
    /// contour the file does not contain.
    ContourIndex,
    /// A [`DrawnCurve`](crate::model::DrawnCurve) kind tag.
    ///
    /// Distinct from [`Part::Curve`], which is an *edge's* carrier: the two are
    /// different types with different tag tables, and a refusal that named the
    /// wrong one would send a reader to the wrong half of the file.
    DrawnCurve,
    /// A **stored** named construction plane: the name-to-`CPlane` entries a
    /// document carries beside its levels (`TOOL-106`,
    /// [`Document::stored_frames`](crate::model::Document::stored_frames)).
    ///
    /// Distinct from [`Part::Placement`], which is an *element's* frame, and
    /// from [`Part::Level`], whose frame is derived from an elevation and never
    /// stored: all three are refused for different reasons — a skewed axis
    /// triple here, a `NaN` elevation there — and a reader sent to the wrong one
    /// is a reader looking for a plane the file does not contain.
    NamedFrame,
    /// A **section cut** stored against the document (`TOOL-152`): one
    /// `(name, CPlane)` pair of the list [`Document::sections`] iterates,
    /// persisted since `TOOL-203`.
    ///
    /// Distinct from [`Part::NamedFrame`], which is the *unique-named* map a
    /// section's frame is ordinarily copied out of: the two carry the same
    /// value shape but different rules — sections keep insertion order and
    /// may repeat a name, frames may not — and a refusal that named the
    /// wrong one would send a reader to the wrong half of the tail.
    Section,
    /// The vertex arena.
    Vertices,
    /// The edge arena.
    Edges,
    /// The loop arena.
    Loops,
    /// The face arena.
    Faces,
    /// The shell arena.
    Shells,
    /// The solid arena.
    Solids,
    /// A [`Curve`](crate::kernel::topo::Curve) tag.
    Curve,
    /// A [`PCurve`](crate::kernel::topo::PCurve) tag.
    PCurve,
    /// A [`Surface`](crate::kernel::topo::Surface) tag.
    Surface,
    /// The [`Plane`](crate::kernel::geom::Plane) a surface carries.
    Plane,
    /// An [`Orientation`](crate::kernel::topo::Orientation) tag.
    Orientation,
    /// A [`NameRole`](crate::kernel::topo::id::NameRole) tag.
    NameRole,
    /// A [`FaceRole`](crate::kernel::topo::id::FaceRole) tag.
    FaceRole,
    /// A [`CapEnd`](crate::kernel::topo::id::CapEnd) tag.
    CapEnd,
    /// The generator set of an edge's or a vertex's
    /// [`PersistentName`](crate::kernel::topo::id::PersistentName).
    FaceSet,
    /// The saved camera's projection tag.
    Projection,
}

impl Part {
    /// How the part reads in a sentence shown to somebody whose file did not
    /// open.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Document => "the semantic model",
            Self::Topology => "the topology",
            Self::Tolerance => "the document tolerance",
            Self::DisplayUnit => "the display unit",
            Self::Georef => "the georeference",
            Self::Optional => "an optional value's presence flag",
            Self::Boolean => "a boolean property",
            Self::Levels => "the level arena",
            Self::Level => "a level",
            Self::Elements => "the element arena",
            Self::ElementClass => "an element class",
            Self::Provenance => "an element's provenance",
            Self::Recipe => "a derived element's recipe",
            Self::ProfileSource => "a recipe's profile source",
            Self::Placement => "an element's placement",
            Self::PropertyValue => "a property value",
            Self::RelationKind => "a relation kind",
            Self::Relations => "the relation store",
            Self::Curves => "the drawn-curve arena",
            Self::ContourIndex => "the contour view settings",
            Self::DrawnCurve => "a drawn curve",
            Self::NamedFrame => "a stored named construction plane",
            Self::Section => "a stored section cut",
            Self::Vertices => "the vertex arena",
            Self::Edges => "the edge arena",
            Self::Loops => "the loop arena",
            Self::Faces => "the face arena",
            Self::Shells => "the shell arena",
            Self::Solids => "the solid arena",
            Self::Curve => "an edge's curve",
            Self::PCurve => "an edge use's parameter-space curve",
            Self::Surface => "a face's surface",
            Self::Plane => "a plane",
            Self::Orientation => "an orientation",
            Self::NameRole => "a persistent name's role",
            Self::FaceRole => "a face's derivation",
            Self::CapEnd => "a cap end",
            Self::FaceSet => "a name's generating faces",
            Self::Projection => "the saved camera's projection",
        }
    }
}

impl fmt::Display for Part {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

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

    // -- payload refusals (`F1`) ----------------------------------------------
    /// A tagged union carries a discriminant this build does not know.
    ///
    /// The commonest way a *critical* chunk from a newer Aurora fails: the chunk
    /// id is known, the framing is fine, and one field inside names a variant
    /// that did not exist. Refused rather than guessed, because the alternative
    /// is loading a document with a wall silently reclassified.
    UnknownVariant {
        /// What was being read.
        part: Part,
        /// The tag the file carried.
        tag: u8,
    },
    /// A stored value was refused by the type's **own** checked constructor —
    /// a `NaN` level elevation, a non-positive tolerance, a skewed placement
    /// frame, a georeference with no usable axis direction.
    ///
    /// The decoder does not re-implement any of those rules; it hands the raw
    /// numbers to the same constructor every other caller uses, and reports
    /// which one said no. That is what makes "a save/load cycle is not how an
    /// invariant-violating state enters the app" (§4.3.3) true by construction
    /// rather than by a second, drifting copy of each rule.
    Refused {
        /// What the value was.
        part: Part,
    },
    /// A count read out of the file is larger than the bytes that remain could
    /// possibly encode.
    ///
    /// **The second allocation guard** (§4.3.3), below
    /// [`LoadError::OversizedChunk`]: a chunk of a plausible size can still
    /// declare four billion elements inside it, and reserving on that number is
    /// how a 60-byte file exhausts memory.
    ImplausibleCount {
        /// What was being counted.
        part: Part,
        /// The count the file declared.
        declared: u32,
        /// The fewest bytes one item can occupy.
        each: usize,
        /// Bytes actually left in the chunk.
        available: usize,
    },
    /// An arena's slots and free list do not describe a state the arena could
    /// have reached — a free index out of range, listed twice, or naming a live
    /// slot, or an empty slot that is neither free nor retired.
    ///
    /// Refused by `Arena::from_raw_parts` in the arena's own module, not here:
    /// what a generational arena may look like is that type's rule, and a
    /// decoder that re-stated it would be a second opinion to keep in sync.
    MalformedArena {
        /// Which arena.
        part: Part,
    },
    /// A length-prefixed string is not UTF-8. Replaced by nothing and guessed at
    /// nowhere: a lossy conversion would silently change a name the user typed.
    MalformedText,
    /// A chunk's payload is longer than the values in it.
    ///
    /// Refused rather than ignored, for the reason the container refuses bytes
    /// after `END`: what a decoder did not read, it did not check, and a chunk
    /// that carries something nobody looked at is a chunk whose meaning depends
    /// on which build opened it.
    TrailingBytes {
        /// Which chunk.
        part: Part,
        /// Bytes left over after everything the chunk declares.
        extra: usize,
    },
    /// The file gives geometry to an element whose provenance is
    /// [`Derived`](crate::model::Provenance::Derived).
    ///
    /// A derived solid is regeneration's to write (**D25**), and
    /// [`Element::set_solid`](crate::model::Element::set_solid) refuses a hand-edit
    /// of one. The decoder does not work around that refusal: nothing in the crate
    /// can write such a file — no `Document` can hold a derived element at all
    /// today — so this refuses no document anyone has, and the write path that
    /// will legitimately produce one is Phase 7's to add together with the codec
    /// arm that reads it.
    DerivedGeometry,
    /// The file carries an arc, whose tag is **reserved but not accepted** — see
    /// `Writer`'s counterpart, [`SaveError::ReservedCurve`], for why.
    ///
    /// Both curve tables spend tag `1` on it and refuse it:
    /// [`Curve::Arc`](crate::kernel::topo::Curve::Arc) in `TOPO`, and the arc
    /// variant [`DrawnCurve`](crate::model::DrawnCurve) reserves in `DOC `
    /// (`F1b`). One refusal for both, because a reader needs the same thing in
    /// either case — this build cannot represent that curve — and the [`Part`]
    /// that failed is not what distinguishes them, since neither is
    /// constructible today.
    ReservedCurve,
    /// `HEAD`'s feature counter is not past every
    /// [`FeatureId`](crate::kernel::topo::id::FeatureId) in the file.
    ///
    /// Loading it would mint a [`PersistentName`](crate::kernel::topo::id::PersistentName)
    /// that already names an entity — a **silent** corruption of the one thing
    /// that survives a regeneration (PERSISTENCE.md §2), which is why the
    /// counter is cross-checked rather than trusted.
    FeatureCounterBehind {
        /// What `HEAD` says the next feature is.
        next: u32,
        /// The largest feature id the topology actually holds.
        found: u32,
    },
    /// The decoded document is internally inconsistent, as reported by
    /// [`Document::validate`](crate::model::Document::validate).
    ///
    /// The first issue only: the point is to refuse the file and say why, and a
    /// caller that wants the whole report can re-run the validator on a document
    /// it built itself.
    InvalidDocument(ModelIssue),
    /// A solid in the decoded topology fails
    /// [`validate_solid`](crate::kernel::topo::validate_solid).
    ///
    /// Names the solid rather than the defect, because a
    /// [`Defect`](crate::kernel::topo::Defect) carries measured distances and is
    /// not `Copy`. Re-running the validator on the solid gives the detail.
    InvalidTopology {
        /// The solid that failed.
        solid: SolidId,
    },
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
            Self::MalformedChunkId { bytes } => write!(
                f,
                "chunk id {} is not ASCII letters with trailing space padding",
                escaped(bytes)
            ),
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
            Self::UnknownVariant { part, tag } => write!(
                f,
                "{part} carries variant {tag}, which this build does not know"
            ),
            Self::Refused { part } => write!(f, "{part} is not a value this build accepts"),
            Self::ImplausibleCount {
                part,
                declared,
                each,
                available,
            } => write!(
                f,
                "{part} declares {declared} item(s) of at least {each} byte(s) and only \
                 {available} byte(s) remain"
            ),
            Self::MalformedArena { part } => write!(
                f,
                "{part} does not describe a state a generational arena can reach"
            ),
            Self::MalformedText => f.write_str("a stored string is not valid UTF-8"),
            Self::TrailingBytes { part, extra } => {
                write!(
                    f,
                    "{part} carries {extra} byte(s) past everything it declares"
                )
            }
            Self::DerivedGeometry => f.write_str(
                "the file gives a solid to an element whose geometry belongs to regeneration",
            ),
            Self::ReservedCurve => f.write_str(
                "the file carries an arc, a curve kind this build reserves but \
                             cannot read back exactly",
            ),
            Self::FeatureCounterBehind { next, found } => write!(
                f,
                "the feature counter is {next} and the file already holds feature {found}, so \
                 loading it would mint a duplicate name"
            ),
            Self::InvalidDocument(issue) => {
                write!(f, "the document is inconsistent: {issue}")
            }
            Self::InvalidTopology { solid } => write!(
                f,
                "solid {:?} in the file fails topological validation",
                solid.entity()
            ),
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

/// Why a [`Snapshot`](crate::command::history::Snapshot) cannot be written to
/// bytes. Task `F1`.
///
/// Separate from [`WriteError`], which is about misusing the container. These
/// two are about the *model* being outside what the current schema can carry,
/// and a caller has to be able to tell "you built a chunk wrong" from "this
/// document contains something the format does not yet accept" — the second is a
/// sentence to show a user, the first never is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SaveError {
    /// The topology holds a [`Curve::Arc`](crate::kernel::topo::Curve::Arc).
    ///
    /// **The tag is reserved and the variant is refused**, on both sides, and
    /// deliberately: `Arc::new` re-derives its own basis, so an arc written today
    /// would not compare equal to the arc read back and `decode(encode(s)) == s`
    /// (§4.3.4) would be false for a file that saved without complaint. No
    /// production path can put one in a `Topology` today — the two
    /// `Topology::add_edge` calls in `crate/src/kernel/ops/extrude.rs` both take
    /// their curve from `chord`, which returns a line unconditionally — so this
    /// refuses nothing anyone can build, and reserving the tag now is what lets
    /// arcs be *added* later without a breaking change (`AGENTS.md` invariant 8:
    /// accepting a form is easy to add and impossible to withdraw).
    ///
    /// The row that first makes an arc reachable lands the exact rebuild in
    /// `crate/src/kernel/geom/arc.rs` together with this codec arm.
    ReservedCurve,
    /// A list is longer than the format's `u32` count can name.
    ///
    /// Not reachable from a document a browser can hold — four billion property
    /// keys on one element — and refused rather than cast, because the cast
    /// truncates into a *plausible* count and writes a file that reads back
    /// short, with a valid checksum over the wrong document.
    TooManyItems {
        /// What was being counted.
        part: Part,
        /// How many there were.
        count: usize,
    },
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ReservedCurve => f.write_str(
                "this document contains an arc, which the current document format reserves \
                 but does not yet store",
            ),
            Self::TooManyItems { part, count } => write!(
                f,
                "{part} holds {count} item(s), more than the format's count field can name"
            ),
        }
    }
}

impl std::error::Error for SaveError {}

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

/// Raw bytes made readable: bytes that failed validation are by definition not
/// known to be printable, and a diagnostic that mangles the terminal is one
/// nobody can paste into a bug report.
///
/// `pub(super)` and quoted-string-returning rather than formatter-bound,
/// because [`dump`](super::dump) needs the same rule for the magic of a file
/// that is not ours (`F1c`) and two spellings of "safe to print" would drift.
/// A `String` in a `Display` impl is an allocation on the refusal path, which
/// is not a hot one.
pub(super) fn escaped(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() + 2);
    out.push('"');
    for &byte in bytes {
        if byte.is_ascii_graphic() || byte == b' ' {
            out.push(byte as char);
        } else {
            out.push_str(&format!("\\x{byte:02x}"));
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::topo::id::EntityId;
    use crate::kernel::topo::TopoHandle;
    use crate::model::{Document, ElementClass};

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
            LoadError::UnknownVariant {
                part: Part::Curve,
                tag: 9,
            },
            LoadError::Refused {
                part: Part::Tolerance,
            },
            LoadError::ImplausibleCount {
                part: Part::Elements,
                declared: u32::MAX,
                each: 5,
                available: 3,
            },
            LoadError::MalformedArena {
                part: Part::Vertices,
            },
            LoadError::MalformedText,
            LoadError::TrailingBytes {
                part: Part::Document,
                extra: 3,
            },
            LoadError::DerivedGeometry,
            LoadError::ReservedCurve,
            LoadError::FeatureCounterBehind { next: 1, found: 7 },
            LoadError::InvalidDocument(ModelIssue::DanglingLevel(
                Document::new().add_element(ElementClass::Wall),
            )),
            LoadError::InvalidTopology {
                solid: SolidId::from_entity(EntityId::new(2, 1)),
            },
        ];

        for error in errors {
            assert!(!error.to_string().is_empty(), "{error:?} printed nothing");
        }

        for error in [WriteError::Reserved { id }, WriteError::Duplicate { id }] {
            assert!(!error.to_string().is_empty(), "{error:?} printed nothing");
        }

        for error in [
            SaveError::ReservedCurve,
            SaveError::TooManyItems {
                part: Part::Faces,
                count: usize::MAX,
            },
        ] {
            assert!(!error.to_string().is_empty(), "{error:?} printed nothing");
        }
    }

    /// Every part has to read as a phrase in the middle of a sentence, because
    /// that is exactly where the refusals above put it. An empty or duplicated
    /// name would make two different refusals print the same line.
    #[test]
    fn every_part_names_itself_distinctly() {
        let parts = [
            Part::Document,
            Part::Topology,
            Part::Tolerance,
            Part::DisplayUnit,
            Part::Georef,
            Part::Optional,
            Part::Boolean,
            Part::Levels,
            Part::Level,
            Part::Elements,
            Part::ElementClass,
            Part::Provenance,
            Part::Recipe,
            Part::ProfileSource,
            Part::Placement,
            Part::PropertyValue,
            Part::RelationKind,
            Part::Relations,
            Part::Curves,
            Part::ContourIndex,
            Part::DrawnCurve,
            Part::NamedFrame,
            Part::Section,
            Part::Vertices,
            Part::Edges,
            Part::Loops,
            Part::Faces,
            Part::Shells,
            Part::Solids,
            Part::Curve,
            Part::PCurve,
            Part::Surface,
            Part::Plane,
            Part::Orientation,
            Part::NameRole,
            Part::FaceRole,
            Part::CapEnd,
            Part::FaceSet,
            Part::Projection,
        ];

        let mut seen = std::collections::HashSet::new();
        for part in parts {
            assert!(!part.name().is_empty(), "{part:?} named nothing");
            assert_eq!(part.to_string(), part.name());
            assert!(seen.insert(part.name()), "{part:?} repeats a name");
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
