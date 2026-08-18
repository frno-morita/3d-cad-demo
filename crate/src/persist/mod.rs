//! The `.aurora` document container. Task `F0`; the design is `PERSISTENCE.md`,
//! whose §11 holds the user's decisions **P1–P10**.
//!
//! A document is **a deterministic byte blob produced and consumed by pure
//! Rust**. Everything above this module — the chrome's pickers, a future
//! autosave, a future sync service — moves blobs; nothing outside `persist`
//! parses one. That is the single rule the whole persistence track rests on
//! (§7.1): the moment a second representation exists, every schema change costs
//! twice.
//!
//! ## What is here, and what is not
//!
//! ```text
//! "AURORA\0" · container version · HEAD · DOC · TOPO · view · END
//! ```
//!
//! `F0` built the **container**: magic, framing, checksums, the `HEAD` chunk and
//! the version gate. `F1` added the **content** — [`encode`] and [`decode`] over
//! a [`DocumentFile`], carrying the semantic
//! [`Document`](crate::model::Document) in `DOC `, the
//! [`Topology`](crate::kernel::topo::Topology) its handles resolve into in
//! `TOPO`, and the camera pose in the ancillary `view`. They arrived as payload
//! chunks pushed through [`Writer::push`]; the container did not change to
//! receive them, which was the point of building it first.
//!
//! `F4` added the first **foreign** formats beside it: [`export_glb`],
//! [`export_obj`] and [`export_stl`] write the document's geometry as glTF 2.0,
//! Wavefront OBJ and binary STL. They share nothing with the container above —
//! an export is somebody else's format, not ours framed differently — and they
//! are one-way, because a mesh is not a B-rep. See the `export` module header
//! for the four decisions all three share.
//!
//! `F5` added the **drafting tier** beside them: [`export_dxf`] writes the
//! document's *plan* — the projection onto XY of what faces downwards, plus the
//! curves the user drew — as ASCII DXF, one layer per level or per element
//! class. It shares the mesh tier's refusal discipline and none of its
//! machinery: nothing is tessellated, nothing narrows to f32, and no section is
//! cut, because a cut is solid ∩ plane and that is Phase 6's.
//!
//! `F7` added the first **importer** beside the exporters: [`import_dxf`]
//! parses foreign ASCII DXF into a neutral [`DxfDrawing`] — model-space f64
//! linework in metres — whose closed boundaries [`DxfDrawing::footprints`]
//! hands to the drawing tools as flat rings. It follows this module's loading
//! posture, not its writing one: the bytes are hostile (§4.3.3), every refusal
//! is a typed [`DxfImportError`], and what cannot be carried is either refused
//! by name (curves beyond the kernel) or skipped *on the record* — see the
//! `import` module header for the rule. The app hook (open/drag-drop,
//! `History::push`) is a separate filing on `F2`'s surface.
//!
//! `F1c` added the **dev command** §4.1 promised when it chose binary over
//! text: [`dump`] reads a file back out as human-readable text — head fields,
//! the chunk table with each checksum's verdict, and a decoded summary of the
//! document and its topology — and it does so on files that do *not* open,
//! which is the whole point of having it. It is the one reader here that
//! reports a refusal instead of obeying it; nothing else about the loading
//! posture changes, and it crosses to nothing (no wasm export, dev tool only).
//! The command-line wrapper is `crate/examples/dump.rs`.
//!
//! `TOOL-291` added the **canonical form**: [`canonical_bodies`] re-encodes
//! each body of a topology into a handle-free byte form keyed by its `Body`
//! name, so two topologies of one lineage compare as geometry rather than as
//! arena seating — see `topo`'s module header. It is the module's one public
//! surface that is *not* a file format: nothing decodes the bytes, no chunk
//! carries them, and no [`SchemaVersion`] governs them. `TOOL-425` is the line
//! that publishes it, for `TOOL-296`'s out-of-crate driver.
//!
//! Still outside: **nothing here crosses to JavaScript** (`F2`), nothing goes to
//! storage (`F3`), and IFC is not written (`F6`). What `F1` adds is one pure
//! function each way, host-tested, with the properties below.
//!
//! ## The four properties this module is built to have
//!
//! 1. **Determinism** (§4.3.1). Equal input, identical bytes, on every host,
//!    every time: little-endian integers, no padding, no map iteration order. It
//!    is a tested invariant rather than a nicety because §7.2 makes `hash(bytes)`
//!    a revision identity — the basis of skip-writes today and of delta sync the
//!    day a server exists.
//! 2. **Load is hostile-input parsing** (§4.3.3). The decoder never panics,
//!    never indexes unchecked, and never allocates on a length it read out of the
//!    file. Today the bytes are off the user's disk; the stated end state is
//!    bytes off a network, and the parser will not be rewritten for the occasion.
//!    Every refusal is a [`LoadError`].
//! 3. **Forward compatibility costs one bit** (§4.1). A chunk id's first letter
//!    is uppercase for *critical* and lowercase for *ancillary*, PNG's trick: an
//!    old build opens a newer file that only added a thumbnail and refuses one
//!    that added a new geometry kind. See [`ChunkId`].
//! 4. **Identity from birth** (§4.3.6, D12). Every file carries a document
//!    [`DocumentId`], a revision counter and its parent's [`RevisionHash`], so a
//!    service that does compare-and-swap on lineage needs no migration — every
//!    file ever saved already has the fields. The named extension is §7's cloud
//!    sync, which is on the roadmap rather than speculation, which is what
//!    `AGENTS.md` invariant 8 asks before a design leaves room for anything.
//! 5. **Ids survive** (§4.3.5, `F1`, invariant 7). The file preserves each
//!    arena's slot index, generation and free list **exactly**, so after a load
//!    every stored handle resolves to the same entity, stale generations still
//!    miss, and the next allocation reuses the slot it would have reused anyway.
//!    There is no remap-on-load: the moment ids are rewritten, anything outside
//!    the file that held one — a clipboard, a future xref, a future server-side
//!    reference — breaks.
//!
//! ## Purity (invariant 1, P1)
//!
//! `persist` is pure Rust, host-tested, and hosts no `wgpu`, `wasm-bindgen` or
//! `web-sys`. It is top-level rather than under `model/` or `kernel/` because it
//! reads both and will host the exporters (P1) — nesting it under either half
//! would misstate the dependency direction. Its one-line registration in
//! `crate/src/lib.rs` is the user-sanctioned exception to that file's closure,
//! and covers that line only.
//!
//! Two consequences worth stating, because they look like omissions:
//!
//! - **Nothing here reads a clock**, and nothing mints a [`DocumentId`].
//!   `SystemTime::now` panics on `wasm32-unknown-unknown` and there is no entropy
//!   source; both values arrive from the boundary, which has `Date.now()` and
//!   `crypto.randomUUID()`.
//! - **No dependencies** (P2). The checksum is 30 lines of CRC-32 and the ids are
//!   opaque byte arrays, which is why the whole export roster ahead of this row
//!   needs no crate either.
//!
//! ## Saving and opening a document
//!
//! ```
//! use aurora::command::history::Snapshot;
//! use aurora::model::{ElementClass, Level};
//! use aurora::persist::{decode, encode, DocumentFile, DocumentId, Head, Timestamp};
//!
//! let mut snapshot = Snapshot::default();
//! let level = snapshot.document.add_level(Level::new("Ground Floor", 0.0).expect("finite"));
//! let wall = snapshot.document.add_element(ElementClass::Wall);
//! snapshot.document.assign_level(wall, Some(level));
//!
//! // The id and the clock come from the boundary — `persist` can mint neither.
//! let head = Head::new(
//!     DocumentId::from_bytes([0x42; 16]),
//!     Timestamp::from_millis(1_775_000_000_000),
//! );
//! let bytes = encode(&DocumentFile::new(head, snapshot.clone())).expect("a plain document");
//!
//! let opened = decode(&bytes).expect("the file just written");
//! assert_eq!(opened.snapshot, snapshot);
//! // Ids survive: the handle held before the save still resolves after it.
//! assert!(opened.snapshot.document.element(wall).is_some());
//! ```
//!
//! ## Writing and reading a container by hand
//!
//! ```
//! use aurora::persist::{ChunkId, Container, DocumentId, Head, Timestamp, Writer};
//!
//! let head = Head::new(
//!     DocumentId::from_bytes([0x42; 16]),
//!     Timestamp::from_millis(1_775_000_000_000),
//! );
//!
//! let view = ChunkId::new(*b"view").expect("a legal id");
//! let mut writer = Writer::new(&head);
//! writer.push(view, b"a camera pose").expect("a fresh id");
//! let bytes = writer.finish();
//!
//! // `view` is ancillary, so a build that has never heard of it still reads the
//! // file; a critical chunk it did not know would refuse it instead.
//! let file = Container::read(&bytes, &[]).expect("the file just written");
//! assert_eq!(file.head().document, head.document);
//! assert_eq!(file.payload(view), Some(&b"a camera pose"[..]));
//!
//! // Determinism: equal documents encode to identical bytes (§4.3.1).
//! let again = Writer::new(&head);
//! assert_eq!(again.finish(), Writer::new(&head).finish());
//! ```
//!
//! And what a damaged file does instead:
//!
//! ```
//! use aurora::persist::{Container, DocumentId, Head, LoadError, Timestamp, Writer};
//!
//! let head = Head::new(DocumentId::from_bytes([7; 16]), Timestamp::from_millis(0));
//! let bytes = Writer::new(&head).finish();
//!
//! assert!(matches!(Container::read(&bytes[..bytes.len() - 1], &[]), Err(_)));
//! assert_eq!(Container::read(b"some other format", &[]), Err(LoadError::BadMagic));
//! ```

mod bytes;
mod chunk;
mod container;
mod crc;
mod doc;
mod dump;
mod error;
mod export;
mod file;
mod head;
mod import;
mod topo;
mod view;
mod wire;

#[cfg(test)]
mod tests;

pub use chunk::{Chunk, ChunkId};
pub use container::{Container, Writer, CONTAINER_VERSION, MAGIC};
pub use dump::dump;
pub use error::{LoadError, Part, SaveError, WriteError};
pub use export::{
    export_dxf, export_glb, export_ifc, export_obj, export_stl, export_stl_element, DxfOptions,
    ExportError, LayerPolicy, PlanCoordinates,
};
pub use file::{decode, encode, DocumentFile, DOC, TOPO, VIEW};
pub use head::{DocumentId, Head, RevisionHash, SchemaVersion, Timestamp, WriterVersion};
pub use import::{
    estimate_retained_import, import_dem, import_dem_tiled, import_dem_with_prj, import_dxf,
    plan_tiles, retained_import_bytes, stride_under_retained_ceiling, ChainVertex, DemEstimate,
    DemGrid, DemHeader, DemImportError, DemQuery, DxfDrawing, DxfEntity, DxfGeometry,
    DxfImportError, DxfUnit, Footprint, FootprintError, ImportedPolyline, NodataFill,
    RetainedEstimate, RetainedVerdict, SkippedEntities, TilePlan, RETAINED_IMPORT_CEILING_BYTES,
    SIZE_WARNING_THRESHOLD_BYTES,
};
pub use topo::{canonical_bodies, BodyDelta, CanonicalBodies, CanonicalError};
