//! One whole `.aurora` file: [`encode`] and [`decode`]. Task `F1`.
//!
//! ```text
//! HEAD   critical    identity, lineage, the feature counter (`F0`)
//! DOC    critical    the semantic Document
//! TOPO   critical    the six B-rep arenas
//! view   ancillary   the camera pose
//! END    critical    the whole-file checksum (`F0`)
//! ```
//!
//! ## Why this takes a [`DocumentFile`] and not a bare `Snapshot`
//!
//! `F1`'s brief names `encode(&Snapshot)`, and it cannot be that, for a reason
//! `F0` measured rather than guessed: `HEAD` carries a document id, a revision
//! and two timestamps, and **`persist` can mint none of them**. It is pure Rust
//! that also compiles to `wasm32-unknown-unknown`, where `SystemTime::now`
//! panics and there is no entropy at all; `crypto.randomUUID()` and `Date.now()`
//! arrive from the boundary, which is `F2`'s. A `Snapshot`-only signature would
//! therefore have had to invent the identity §4.3.6 exists to preserve — the one
//! field that must be **minted once per document and kept**, since re-minting it
//! per save forks the lineage a future service does compare-and-swap on.
//!
//! The camera is here for the mirror-image reason: it is genuinely not part of
//! the snapshot (P4 keeps it outside document identity, and
//! `crate/src/command/history.rs#pub struct Snapshot` holds document and
//! topology alone), so it cannot ride inside one.
//!
//! ## What decode refuses, and in what order
//!
//! Structure first, then meaning, because a reader should hear the most specific
//! true thing:
//!
//! 1. The container — magic, framing, checksums, the schema gate, unknown
//!    critical chunks. All `F0`'s, and all of it before a byte of payload is
//!    interpreted.
//! 2. `DOC`, then `TOPO`. `DOC` first because the document's tolerance is what
//!    an element's frame and a face's plane are rebuilt against (invariant 4:
//!    the band is explicit, never a literal in a decoder).
//! 3. **The feature counter**, cross-checked against the largest
//!    [`FeatureId`](crate::kernel::topo::id::FeatureId) *anywhere in the file* —
//!    the topology's names and every derived element's
//!    [`Recipe`](crate::model::Recipe) (`F1d`), composed with `Option::max` so
//!    one refusal covers both halves. A counter behind either mints a
//!    [`PersistentName`](crate::kernel::topo::id::PersistentName) that already
//!    names an entity — silent corruption of the one reference that survives a
//!    regeneration (PERSISTENCE.md §2), which is why it is checked and not
//!    trusted. The recipe's half is not hypothetical: its feature is *adopted*
//!    on load and never reissued (§4.3.5), so the very first regeneration of
//!    that element mints the duplicates.
//! 4. **The validators the model already has**:
//!    [`Document::validate`](crate::model::Document::validate) and
//!    [`validate_solid`]. §4.3.3: a save/load cycle must not be the way an
//!    invariant-violating state enters the app. Note what this does *not* do —
//!    it does not re-implement a single one of those rules, so it cannot drift
//!    from them.
//!
//! One thing it deliberately does not check: an [`Element`](crate::model::Element)
//! whose `solid` handle resolves to nothing. `element.rs` calls an element
//! outliving its geometry **ordinary**, so refusing that would refuse documents
//! the model calls valid.

use super::chunk::ChunkId;
use super::container::{Container, Writer};
use super::error::{LoadError, SaveError};
use super::head::Head;
use super::{doc, topo, view};
use crate::camera::OrbitCamera;
use crate::command::history::Snapshot;
use crate::kernel::topo::validate_solid;
use crate::model::Document;

/// The `DOC ` chunk: the semantic model. Critical — a build that cannot read it
/// has no document.
pub const DOC: ChunkId = ChunkId::literal(*b"DOC ");

/// The `TOPO` chunk: the B-rep. Critical.
pub const TOPO: ChunkId = ChunkId::literal(*b"TOPO");

/// The `view` chunk: the saved camera pose. **Ancillary** — lower case is the
/// criticality (`F0`), so a build that has never heard of it still opens the
/// file.
pub const VIEW: ChunkId = ChunkId::literal(*b"view");

/// The critical chunks this build can decode, for
/// [`Container::read`]'s unknown-critical refusal.
const KNOWN_CRITICAL: [ChunkId; 2] = [DOC, TOPO];

/// Everything one `.aurora` file carries.
///
/// Three fields and not one, because they have three different owners: the
/// [`Snapshot`] is the model, the [`Head`] is identity the boundary mints, and
/// the camera is view state that P4 keeps out of both. Building one from
/// [`Head::new`] and filling in what you mean to change keeps a field added
/// later from breaking the call.
#[derive(Clone, Debug)]
pub struct DocumentFile {
    /// Identity, lineage, schema and the feature counter.
    pub head: Head,
    /// The document and the topology its handles resolve into.
    pub snapshot: Snapshot,
    /// Where the camera was left, if the writer saved it.
    pub view: Option<OrbitCamera>,
}

impl DocumentFile {
    /// A file carrying `snapshot` under `head`, with no saved viewpoint.
    pub const fn new(head: Head, snapshot: Snapshot) -> Self {
        Self {
            head,
            snapshot,
            view: None,
        }
    }
}

/// Encode a whole document to `.aurora` bytes.
///
/// Deterministic (§4.3.1): equal inputs give identical bytes, on every host,
/// every time. That is not a property of this function so much as of everything
/// under it — `BTreeMap` where order matters, slot-order arena iteration,
/// little-endian integers, raw IEEE-754 floats — and it is tested, because §7.2
/// stakes content addressing on it.
pub fn encode(file: &DocumentFile) -> Result<Vec<u8>, SaveError> {
    let mut writer = Writer::new(&file.head);
    writer
        .push(
            DOC,
            &doc::encode_checked(
                &file.snapshot.document,
                &file.snapshot.topology,
                file.head.schema,
            )?,
        )
        .expect("DOC is pushed once and is not a reserved id");
    writer
        .push(TOPO, &topo::encode(&file.snapshot.topology)?)
        .expect("TOPO is pushed once and is not a reserved id");
    if let Some(camera) = &file.view {
        writer
            .push(VIEW, &view::encode(camera))
            .expect("view is pushed once and is not a reserved id");
    }
    Ok(writer.finish())
}

/// Decode `.aurora` bytes.
///
/// Hostile-input parsing throughout (§4.3.3): never panics, never indexes
/// unchecked, never allocates on a length it read out of the file, and every
/// refusal is a [`LoadError`].
pub fn decode(bytes: &[u8]) -> Result<DocumentFile, LoadError> {
    let container = Container::read(bytes, &KNOWN_CRITICAL)?;
    let head = *container.head();

    let document = doc::decode(
        container
            .payload(DOC)
            .ok_or(LoadError::MissingChunk { id: DOC })?,
        head.schema,
    )?;
    let topology = topo::decode(
        container
            .payload(TOPO)
            .ok_or(LoadError::MissingChunk { id: TOPO })?,
        document.tolerance(),
    )?;

    if let Some(found) = topo::highest_feature(&topology).max(highest_recipe_feature(&document)) {
        if head.next_feature <= found {
            return Err(LoadError::FeatureCounterBehind {
                next: head.next_feature,
                found,
            });
        }
    }

    if let Some(&issue) = document.validate().first() {
        return Err(LoadError::InvalidDocument(issue));
    }
    let tolerance = *document.tolerance();
    for solid in topology.solids().ids() {
        if !validate_solid(&topology, solid, &tolerance).is_empty() {
            return Err(LoadError::InvalidTopology { solid });
        }
    }

    Ok(DocumentFile {
        head,
        snapshot: Snapshot { document, topology },
        view: container.payload(VIEW).and_then(view::decode),
    })
}

/// The largest [`FeatureId`](crate::kernel::topo::id::FeatureId) any
/// [`Recipe`](crate::model::Recipe) in `document` carries, or `None` if it holds
/// no derived element built from one.
///
/// The second half of [`decode`]'s feature-counter cross-check, and the reason
/// the topology's own walk ([`topo::highest_feature`]) is not the whole answer
/// since `7.2`: a recipe stores the feature every name a rebuild derives, that
/// id is **adopted** on load rather than reissued (§4.3.5), and so a counter
/// behind it produces duplicate [`PersistentName`](crate::kernel::topo::id::PersistentName)s
/// at the first regeneration — the same silent corruption a counter behind the
/// topology produces at the first extrude. The bytes are hostile input by
/// §4.3.3, so "nothing we write does that" is not the standard either half is
/// held to.
///
/// It walks the document through its public accessors and lives here rather than
/// beside the topology's walk, which is an ownership fact rather than a taste:
/// `doc.rs` belongs to another row, and nothing about the composition depends on
/// which file the walk sits in.
///
/// **D12 — the extension is a second recipe-bearing chunk.** The call site
/// composes one `Option<u32>` per chunk with [`Option::max`], so an assembly or
/// a linked document adds a term there rather than a rule.
pub(super) fn highest_recipe_feature(document: &Document) -> Option<u32> {
    document
        .elements()
        .filter_map(|(_, element)| element.recipe())
        .map(|recipe| recipe.feature().get())
        .max()
}
