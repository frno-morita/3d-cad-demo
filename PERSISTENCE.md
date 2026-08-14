# Aurora — files: save/load, exchange formats, and the road to a cloud service

Status: **design and requirements, decisions resolved. Nothing in this
document is built yet.** Written 2026-08-08 at the user's direction, outside
the normal task flow, as the reference for a future persistence track; the
open questions it originally carried were resolved by the user the same day.
§11 is the decision record (P1–P10), the sections below state each resolved
position directly and cite its P-number, and citations follow D24 style
(`file#anchor`, never line numbers).

The one-sentence version: **a document is a deterministic byte blob produced
and consumed by pure Rust; the browser chrome moves blobs between the user
and storage; exporters are pure functions from the same model to foreign
formats; and a cloud service, when it comes, is a different place to put the
same blobs — not a different format.** Everything below is that sentence
expanded and grounded in the code that exists.

---

## 1. Scope and goals

In scope, in rough delivery order:

1. **Native save/load** — a user's work survives closing the tab. One
   canonical Aurora file format.
2. **Autosave and crash recovery** — browser-local, no server.
3. **Mesh exports** — glTF (`.glb`), OBJ, STL: visualization and 3D-print
   handoff, reusing the tessellator.
4. **Drafting export** — DXF: 2D plan geometry into the AutoCAD ecosystem.
5. **BIM export** — **IFC4, the flagship**: the semantic model was IFC-aligned
   from Phase 0 (D6, D8) precisely so this export is a mapping, not a
   reinterpretation.
6. **Imports** — later, hardest, room deliberately left (§6.5). The terrain
   DEM importer is the one that ships ahead of that phasing; its formats are
   §6.6.
7. **Cloud readiness** — no server APIs and no infrastructure now, but every
   local decision made so that a sync/storage service later is additive
   (§7). End state: Aurora as a local-first web app whose documents can live
   in, sync through, and be shared from a cloud service — which also hosts
   the translation service that owns the SDK-bound formats (`.3dm`, DWG,
   SKP; §6.4, P10).

Out of scope for the whole track until explicitly scheduled: auth, sharing,
permissions, real-time co-editing, server code of any kind, paper-space/sheet
output (D25 reserves the frame; drawing output is a different track).

## 2. Where the codebase stands today

There is **no serialization code anywhere in the repo** — no serde, no format
crates, no storage API calls in the chrome. But the model was engineered for
it from the start, and the doc comments say so repeatedly
(`crate/src/model/store.rs`, `crate/src/kernel/topo/store.rs`,
`crate/src/model/property.rs`). What a save touches:

- **The save unit already exists: it is the undo unit.**
  `crate/src/command/history.rs#pub struct Snapshot` = a semantic
  `Document` plus the `Topology` its `SolidId`s resolve into. Undo/redo is
  whole-snapshot clones (command inverses were rejected — deletion cascades
  make them unbounded). A save is conceptually "encode one `Snapshot`"; a
  load is "decode one and re-sync the mirrors", which is the same obligation
  a history restore already documents.
- **The semantic half**: `crate/src/model/document.rs#pub struct Document` —
  element arena, level arena, relations, `Tolerance`, display `Unit`,
  optional georeference. Every cross-reference is an id; a clone is flat
  `Vec` copies, no graph walk, no cycles (invariant 7).
- **The geometric half**: `crate/src/kernel/topo/topology.rs#pub struct
  Topology` — six generational arenas (`Vertex`…`Solid`), closed enum
  geometry carriers (`Curve`/`Surface`), all f64.
- **Identity is generational and slot-addressed.**
  Both arena types (`crate/src/model/store.rs#pub struct Arena`,
  `crate/src/kernel/topo/store.rs#pub struct Arena`) hold
  `slots + free-list + generation`, with deterministic LIFO reuse and
  retired-slot semantics. **A faithful encoding must preserve slot index,
  generation, and the free list** — every `ElementId`, `LevelId` and
  `SolidId` in the file is an index+generation into those arenas, and so is
  every id a *future* external reference or clipboard will hold.
- **Durable geometric identity**:
  `crate/src/kernel/topo/id.rs#pub struct PersistentName` (feature id +
  role). Already flagged in code as a serialization-stability surface:
  changing what `profile_edge` counts "is a breaking change to every stored
  name". The name index is derived, never stored.
- **Two origins, only one of which is document state** (do not conflate):
  - `crate/src/kernel/tess.rs#pub struct RenderOrigin` — derived at run
    time, stored nowhere, explicitly excluded from the model (D8).
    **Never persisted.**
  - `crate/src/model/georef.rs#pub struct MapConversion` — field-for-field
    IFC4 `IfcMapConversion` on the `Document`. **Always persisted**, and
    written back to exports exactly as imported (axis pair stored as given).
- **Tolerance is document state** (`crate/src/kernel/tol.rs#pub struct
  Tolerance`, private fields, checked constructor). It must be in the file,
  and a loader must re-enter through `Tolerance::new` so the `join >=
  linear` invariant is re-established, not trusted.
- **Determinism is already engineered**: `BTreeMap` everywhere ordering
  matters (relations, property sets), slot-order arena iteration, `Ord` on
  every id. Equal documents iterate identically. This is the property that
  makes "equal snapshots → identical bytes" achievable, and §7 explains why
  that is the cloud keystone.

Gaps a save/load implementation collides with — these are requirements, not
observations:

- **The running app does not hold a `Snapshot` yet.**
  `crate-wasm/src/wasm_api/app.rs#struct App` holds a bare `Topology` plus a
  `Vec<DocumentSolid>` side-table; wiring `Document`/`Snapshot` into the app
  is Phase 1/3 work (task `1.3` onward). Save/load lands *after* that
  rewiring, and should be specified against `Snapshot`, not against today's
  `App` fields. (Both halves of that sentence are history: `F1` did the
  rewiring, and `SETUP-3`/`TOOL-64` moved the type — `wasm_api` is a
  directory in the `aurora-wasm` crate now, not `crate/src/wasm_api.rs`.)
- **Object colour and label live only in the render mirror**
  (`DocumentSolid`, since `TOOL-56` in `crate/src/geometry/draw.rs`), not in the model. Resolved (P5): both
  move model-side before F1, as F1's dependency (the F0a row in §10).
  Label: `Element.name` already exists and becomes the single source of
  truth; the JS-side duplicate dies at F2. Colour: a per-element override,
  `Option<[u8; 4]>` — bytes, not floats: exact equality, deterministic
  encoding, and colour is not geometry, so invariant 2 does not apply —
  documented as an *override channel*, never the final resolved
  appearance, mirroring D20's `visible` rule so Phase 7 materials layer on
  additively.
- **The feature counter is session state.** `next_feature` lives in `App`;
  §4.2's layout settles where it goes — the HEAD chunk carries it, and the
  loader cross-checks it against `max(FeatureId in file)`. Getting this
  wrong mints duplicate `PersistentName`s after load — a silent corruption,
  so it must be tested, not assumed.
- **The JS object list is presentation state**
  (`src/lib/aurora/state.svelte.ts`), duplicated per mutation. A load path
  must repopulate it; the shape is a Rust-side `listObjects()` export (part
  of F2) so the model stays the single source of truth rather than JS
  replaying creation calls.
- **The starter scene is unconditional.** `attach()` seeds on boot
  (`crate-wasm/src/wasm_api/objects.rs#pub fn seed`); a load path must bypass or clear it
  (`clear_objects` exists). "Open file" on boot and "open into a dirty
  document" both need defined behaviour (§5).
- **History interplay**: `crate/src/command/history.rs#pub fn push` already
  names "an import" as an anticipated non-command record. Loading a file
  replaces the snapshot and should reset history (a load is a new baseline,
  not an undoable step *within* the old document); importing *into* a
  document is a `push`.

## 3. Architecture: four layers

Persistence obeys the same split as everything else in this repo (invariants
1 and 6). New code lands in four layers, and data crosses each boundary as
bytes or plain f64 — never per-frame, never as live object graphs.

```
┌────────────────────────────────────────────────────────────────────┐
│ D. Storage backends (JS)      OPFS autosave · picked files · later: │
│                               cloud DocumentStore — same interface  │
├────────────────────────────────────────────────────────────────────┤
│ C. Chrome (Svelte)            File menu, pickers, drag-drop, dirty  │
│                               flag, recovery prompt — thin, no logic│
├────────────────────────────────────────────────────────────────────┤
│ B. wasm_api boundary          saveDocument() -> Uint8Array          │
│                               loadDocument(&[u8]) -> Result         │
│                               exportIfc() -> String, exportGlb() …  │
├────────────────────────────────────────────────────────────────────┤
│ A. Pure Rust (host-tested)    encode/decode Snapshot ⇄ bytes,       │
│                               all format writers, versioning,       │
│                               migration, validation                 │
└────────────────────────────────────────────────────────────────────┘
```

**Layer A — pure Rust, where all the logic lives.** Every encoder, decoder,
exporter, version migration and post-load validation is a pure function
(`&Snapshot -> Vec<u8>`, `&[u8] -> Result<Snapshot, LoadError>`) with host
tests (`pnpm test:core`). D40 applies with force: none of this touches
`wasm_api.rs` beyond a thin call, because a `#[cfg(test)]` module in a
wasm-gated file is a test that does not exist. Two placement constraints:

- `crate/src/lib.rs` is **closed to agents** by its own header, and a new
  top-level `persist/` module needs registration there. Resolved (P1): the
  module is top-level `persist/` — it reads both `model/` and
  `kernel/topo/` and hosts the exporters, so nesting it under either half
  would misstate the dependency direction — and the user has sanctioned the
  one-line `lib.rs` registration for whichever F0 session lands it. The
  sanction covers exactly the `pub mod persist;` line, nothing else in that
  file.
- Arena internals (`slots`/`free`/generations) are **private, and should
  stay private**. Each owning module grows its own minimal
  encode/decode (or a crate-visible raw-parts accessor with a checked
  rebuild constructor), and the format module composes them. Serialization
  is not a licence to make representation public.

**Layer B — the boundary, mirror-pattern, byte-oriented.** Follows D29/D30:
plain types in the kernel, `wasm_bindgen` mirrors in `wasm_api.rs`, `f64`,
`String` and typed arrays only. A whole-document save crosses the boundary
once per user action — that is invariant 6 kept, not bent. Errors cross as
typed refusals (mirroring `HistoryError`'s style), never as panics.

**Layer C — chrome stays chrome.** Svelte owns pickers, menus, the dirty
indicator, and nothing else. No format knowledge in TypeScript, ever — the
moment JS can parse a document, there are two parsers to keep in sync.

**Layer D — storage as an interface from day one.** Even the first OPFS
autosave goes through a small JS interface
(`DocumentStore { list, read, write, remove }` over `(id, revision, bytes)`)
rather than inline `navigator.storage` calls. This is the seam the cloud
service later implements (§7); it costs nothing now and is the difference
between "add a backend" and "rewrite the chrome" later.

## 4. The native document format

Decided shape (P2, P3): **a chunked binary container, hand-rolled in pure
Rust, zero new dependencies.** Extension `.aurora`, magic `AURORA\0` —
distinct from every format we export.

### 4.1 Why binary, why chunked, why no serde

- **f64 fidelity is non-negotiable** (invariant 2). Binary stores the exact
  eight bytes. (Modern shortest-round-trip float printing also survives
  JSON, but then every byte of a coordinate depends on a printer/parser
  pair, and file size roughly doubles; debuggability is recovered instead by
  a `dump` dev command that prints a decoded snapshot.)
- **Chunks are the future-proofing that costs nothing** (D12, and the
  named extensions are real: §7's partial sync, thumbnails, view state,
  an op-log). PNG/GLB-style: `magic + file header`, then
  `[chunk id | length | payload | checksum]*`. Loaders skip unknown
  *ancillary* chunks and refuse unknown *critical* ones — one case bit in
  the chunk id, PNG's trick, so an old Aurora opens a newer file that only
  added a thumbnail, and refuses one that added a new geometry kind.
- **No serde — decided (P2), not merely deferred.** The hard parts — id
  stability, versioning, migration, determinism, refusing bad input — are
  manual work under serde too, and the arenas' private fields force manual
  impls regardless, so `derive` buys the easy fraction at the cost of a
  wire-format trust surface and wasm growth against the deliberate
  `opt-level = "s"`. A hand-rolled encoder over a dozen deterministic types
  is small, auditable, and dependency-free (D22 posture). The one revisit
  trigger on record: the serialized type count explodes.

### 4.2 Layout

```
magic "AURORA\0" + container version (u16)
HEAD (critical)   format schema version (u32, monotonic; one number, no
                  branching variants) · writer app version (informative) ·
                  document UUID · revision number (u64) · parent revision
                  hash · feature counter · created/modified timestamps
DOC  (critical)   the semantic Document: element arena, level arena,
                  relations, tolerance, display unit, georef
TOPO (critical)   the six topology arenas, carriers, persistent names
VIEW (ancillary)  camera target/yaw/pitch/distance/projection — saved so a
                  reopened file looks as it was left (Rhino does this), but
                  never part of Document equality, honouring D8's split
THMB (ancillary)  small raster preview, for file managers and the future
                  cloud file list — deferred until something reads it
END  (critical)   whole-file checksum
```

In: everything reachable from `Snapshot`, arena slot/generation/free-list
state exactly, the feature counter, document identity. Out, permanently:
`RenderOrigin`, `TessCache`/meshes, GPU state, the JS object list, the name
index (derived), selection (until the day selection moves into the snapshot
— the history module already names it as the next snapshot field, at which
point it joins DOC by construction).

### 4.3 Rules

1. **Determinism**: encoding the same `Snapshot` yields identical bytes, on
   every host, every time. No maps with nondeterministic order, no
   uninitialised padding, integers little-endian, floats as raw IEEE-754
   bits. This is a tested invariant (§9), because §7 stakes content
   addressing on it.
2. **Versioning**: one monotonically increasing schema version. The writer
   writes only the current version. Resolved (P6): until the first release
   real users store work in, the loader supports current and current−1;
   from that release on, every shipped version forever, via a migration
   chain (`v(n) -> v(n+1)` steps over the decoded form). Every version bump
   commits a frozen fixture file from day one regardless (§9) — fixtures
   are what keep the narrow pre-release window resurrectable — and schema
   churn is batched pre-release so the number moves rarely.
3. **Load is hostile-input parsing.** Today the bytes come from the user's
   own disk; the stated end state is bytes from a network service. The
   decoder therefore never panics: length-checked reads, allocation bounds
   sanity-checked against file size *before* allocating, every id
   resolution checked, typed `LoadError` out. After structural decode, run
   the existing validators (`Document::validate`, topology validation) and
   refuse a file that fails — a save/load cycle must not be the way an
   invariant-violating state enters the app.
4. **Round-trip identity**: `decode(encode(s)) == s` under the existing
   `PartialEq` — which is exactly the equality undo already relies on, so
   the test is one line and its meaning is already pinned.
5. **Ids survive.** After load, every persisted `ElementId`/`SolidId`
   resolves to the same entity, stale generations still miss, and the free
   list reuses the same slots in the same order as if the process had never
   restarted. No remap-on-load: the moment ids are rewritten, anything
   outside the file that held one (clipboard, a future xref, a future
   server-side reference) breaks.
6. **Identity from birth** (D12, extension named: cloud sync, §7): every
   document gets a UUID at creation; every save increments `revision` and
   records the parent revision's hash. Locally this is a lineage stamp and
   costs three header fields; remotely it is optimistic concurrency,
   already in every file ever saved.
7. **Model identity hashes critical chunks only** (P4): the revision hash,
   the dirty flag and every dedup/skip-write comparison are computed over
   DOC+TOPO, never over ancillary chunks — so a camera move (VIEW) or a
   regenerated thumbnail (THMB) neither marks the document modified nor
   forks its model-level identity. VIEW is written on save and ignored for
   identity: D8's split, kept true in the file and not just in memory.

## 5. Save/load in the browser (no server)

All Layer C/D; Rust neither knows nor cares where bytes go.

- **Save / Save As**: File System Access API where present
  (`showSaveFilePicker`, keep the handle for silent re-save); Blob +
  anchor-download fallback elsewhere (every save is a Save As, name
  remembered). Feature-detect, no libraries.
- **Open**: `showOpenFilePicker` / `<input type=file>` fallback, plus
  **drag-and-drop onto the viewport** — for the file formats we own and,
  later, the ones we import. Opening into a dirty document prompts
  (save / discard / cancel); opening on boot suppresses the seed scene
  (`attach()` currently seeds unconditionally — that call moves behind
  "no document was restored").
- **Autosave** (policy resolved, P8 — the numbers are starting points,
  tuned with use): event-driven, not a bare timer. Encode on 30 s of idle
  after a change, on a 2 min ceiling while continuously dirty, and on tab
  blur/`visibilitychange`; skip the write when the critical-chunk hash is
  unchanged (P4 — deterministic bytes make the comparison free); retain
  the last 10 autosave revisions plus the last explicit save per document,
  evicting oldest-first under quota pressure
  (`navigator.storage.estimate`). All of it goes to OPFS through the
  `DocumentStore` interface (§3D), keyed by document UUID. Encode is one
  boundary call scheduled from idle time, never from the frame loop. On
  boot, an OPFS revision newer than the file's last explicit save triggers
  a recovery prompt. Web Locks (or equivalent) guard against two tabs
  autosaving one document — multi-tab is otherwise out of scope until the
  cloud track.
- **Dirty tracking**: the history ring already knows whether edits happened
  since a marker; expose "modified since last save" from Rust rather than
  duplicating a dirty bit in JS, and wire `beforeunload` to it. Per P4, a
  camera move alone never marks the document modified.
- **Menu surface**: the toolbar is the only menu-like chrome today; a File
  group (New/Open/Save/Save As/Import/Export) slots beside the existing
  view controls, and the shadcn/bits-ui stack needs a dropdown-menu
  primitive added when that lands (already in `devDependencies`' ecosystem,
  still a D22-conscious change).

## 6. Interchange exports

All exporters are Layer-A pure functions over `&Snapshot` (plus tessellation
products where relevant), individually testable on the host. Shared rules:

- **Exports are model-space and f64 until the foreign format forces
  otherwise.** `RenderOrigin` never leaks into an export: mesh exporters
  tessellate at a caller-chosen export origin (`RenderOrigin::ZERO` or a
  per-object frame), not with render-space vertices scavenged from the
  cache.
- **Georef is honoured on the way out**: formats that can carry it get it
  (IFC, natively; others get it in metadata or as an offset choice at
  export: "site coordinates" vs "local coordinates").
- **Every writer is plain text or simple binary generation — zero new
  dependencies required for the entire export roster below.** That is a
  feature of the roster, chosen deliberately.

### 6.1 Mesh tier — glTF 2.0 (.glb) first, OBJ and STL alongside

Cheapest wins; everything reuses `crate/src/geometry/mod.rs#pub struct
MeshData` and the tessellator, whose exporter-relevant properties are
already pinned by tests: CCW winding from outside, per-face vertices (flat
shading), voids with inward normals so mesh volume = material volume,
deterministic output.

- **glTF (.glb)**: one binary container, JSON + BIN chunk, hand-written.
  Scene graph: one node per element (name, `extras` carrying element class
  and properties — the escape hatch that keeps BIM data visible to viewers
  that will never read IFC), mesh primitives with positions/normals.
  Y-up: glTF is Y-up by convention; emit a root rotation node rather than
  rewriting vertices (invariant 5 stays true inside the model). Precision:
  glTF mandates f32 — at the model's own ±1e4 m coordinate bound that is
  ~1 mm worst case, fine for the format's purpose (viz), noted in the doc
  header we emit; per-node translations keep vertex magnitudes small.
- **OBJ**: trivial text, full-precision decimal floats, one `o`/`g` per
  element with its name, normals included. The lowest common denominator
  that everything opens.
- **STL (binary)**: near-free given `MeshData` (positions + facet normals,
  f32), and the void convention means printed volume is material volume
  with no special-casing. Per-solid or merged — per-solid default.

Curved edges are currently refused by tessellation, not chorded; the mesh
tier inherits that refusal verbatim until the chord-budget task lands, and
must surface it as a per-object export error, not a silent omission.

### 6.2 Drafting tier — DXF out

ASCII DXF (R2000-generation), hand-written: `LWPOLYLINE`/`LINE`/`ARC`/
`CIRCLE` entities, one layer per level or per element class (a DXF layer is
an export artefact — D20's "no model Layer entity" is untouched). First
deliverable is **plan output**: element footprints into the 2D ecosystem
(consultant handoff, site plans), shipped by `F5`. A level reaches the DXF
as its **layer**, not as an outline: `crate/src/model/level.rs` is a name
and an elevation with no boundary geometry, so a level outline becomes
drawable only when Space geometry exists (§6.3's IfcSpace — corrected
2026-08-09, `IDEA-166`; the earlier text promised "level outlines" the
model cannot mint). True cut **sections**
are solid∩plane, which is Phase 6's planar-boolean machinery — the DXF
writer meets it when it exists; do not build a second slicer for export.
DWG is *not* on the roster: proprietary, and every practical writer is a
licensed SDK or a reverse-engineering dependency — DXF is the same
ecosystem's open door.

### 6.3 BIM tier — IFC4, the flagship

The model has been paying the IFC alignment cost since Phase 0; this export
collects the dividend. Target: **IFC4 (Reference View class of output),
STEP Part 21 text (`.ifc`), hand-written** — SPF is a line-oriented text
format, well within hand-rolling range, and an `.ifczip` wrapper can wait.

The mappings are pinned in code today, which is what makes this a
transcription rather than a design:

| Aurora | IFC4 | Anchor |
| --- | --- | --- |
| `ElementClass` (Wall, Slab, …) | `IfcWall`, `IfcSlab`, …, `IfcBuildingElementProxy` | `crate/src/model/element.rs#pub const fn ifc_type` |
| `RelationKind::Voids` | `IfcRelVoidsElement` | `crate/src/model/document.rs#pub const fn ifc_type` |
| `Level` | `IfcBuildingStorey` (elevation in metres) | `crate/src/model/level.rs` |
| `MapConversion`/`ProjectedCrs` | `IfcMapConversion`/`IfcProjectedCRS`, field-for-field, axis pair written back as stored | `crate/src/model/georef.rs#pub struct MapConversion` |
| `PropertySet`/`PropertyValue` | `IfcPropertySet`/`IfcValue` family | `crate/src/model/property.rs#pub struct PropertySet` |
| `Placement` (rigid frame) | `IfcLocalPlacement` relative to storey | `crate/src/model/element.rs` |
| storage-always-metres | SI units block, no conversion at all | `crate/src/model/unit.rs` |

Requirements beyond transcription:

- **Spatial structure**: emit `IfcProject → IfcSite → IfcBuilding →
  IfcBuildingStorey` with the aggregation/containment relations; elements
  attach to their level's storey, level-less elements to the building.
  Site/building are synthesized (one each) until the model grows them.
- **Geometry**: faces are exact planar polygons already, so the honest
  first representation is `IfcPolygonalFaceSet` (IFC4's boundary
  representation for exactly this case) in f64 model coordinates — no
  tessellation-to-triangles required, voids included. The parametric
  upgrade (`IfcExtrudedAreaSolid` for elements whose provenance is a live
  recipe) is the D25 dividend for *Derived* elements, later and additive.
- **GlobalId**: IFC's 22-character GUIDs must be **stable across exports of
  the same document** — consumers diff successive IFC drops by GlobalId,
  and churning them destroys that workflow. Derive deterministically from
  document UUID + entity identity (§4.3.6's UUID earns its keep here); an
  imported element keeps the GUID it arrived with (field appears with
  import work, not before — D12: named, not built).
- **Validation is part of the deliverable**: exported files check clean
  against the IFC4 schema (EXPRESS-driven structural checks host-side in
  our tests; periodic manual verification in reference viewers), and
  element volumes in the IFC match topological volumes from the kernel.
- Resolved (P7): **IFC4 RV is the only target.** IFC2x3 is a second, lossy
  schema — `IfcMapConversion` does not exist there, so georef degrades to a
  property-set convention — and is built only when a real consumer is
  named. IFC4.3 is infrastructure-focused and not needed for buildings.

### 6.4 SDK-bound formats: the translation service's, never the client's

Resolved (P10): **`.3dm`, DWG and SKP are not client exports and will not
become ones.** They belong to a translation service we run ourselves — the
first concrete citizen of the §7 cloud end-state — and the reasoning is on
record because it decides that service's shape:

- **The client could technically do `.3dm`** — McNeel themselves ship
  openNURBS compiled to WASM (`rhino3dm`), so in-browser writing is proven
  possible — but it is a multi-megabyte dependency against a deliberate
  size budget, and the pure-Rust alternative is a reimplementation of a
  moving binary chunk format (V5–V8) in which every Brep face carries
  parameter-space trim curves and per-entity tolerances. Months of work
  either way, and decisive today: **there is nothing to put in the file.**
  `Surface` has one variant (`Plane`) and `Curve` two — a `.3dm` written
  now carries no fidelity the free client formats (§6.1–6.3) do not.
- **The purity split is what makes the service cheap.** `persist/` is pure
  Rust, so the same crate compiles natively on a server: the translator is
  a small Rust binary that decodes `.aurora` with exactly the client's
  code, then links real C++ openNURBS with no wasm constraints, no payload
  pressure and no license friction. One service absorbs every SDK-bound
  format — DWG (ODA licensing is server-shaped anyway), SKP — and runs the
  reverse direction (`.3dm`/DWG import → aurora) through the same linkage.
- **DXF stays client-side** (§6.2): the same ecosystem's open door, no SDK
  required.
- **STEP AP242** stays client-side too, hand-rolled when curved carriers
  exist — the SPF serializer built for IFC (§6.3, same Part 21 encoding)
  is half the work — and doubles as the lossless neutral input for any
  third-party pipeline that will not read `.aurora`.
- The trigger for all of it is one event: the `Surface`/`Curve` enums
  growing curved variants. Until then the service is a named destination,
  not scheduled work — and since it is also the first real server work,
  the `.3dm` deferral and the server-infra deferral are the same deferral,
  on purpose.

### 6.5 Imports — later, and the room left for them

Import is not export run backwards: exporters walk our invariant-checked
model; importers receive arbitrary foreign structure and must land it in a
model that validates. Deliberately later, deliberately roomy:

- **DXF in** (first): footprint polylines as drawing input/underlay —
  tractable, high leverage for the "trace the survey" workflow.
- **IFC in** (second, large): begin with geometry-as-imported (faceted →
  our B-rep where planar, else refused-with-report), elements minted with
  their incoming GlobalIds, properties preserved. Full parametric
  reconstruction is out of scope indefinitely.
- **SDK-format imports** (`.3dm`, DWG) arrive through the P10 translation
  service when it exists, never as client parsers (§6.4).
- Native-file **merge/insert** (a lightweight xref precursor) becomes
  thinkable because ids are stable (§4.3.5) — named here so nobody
  forecloses it, scheduled nowhere.
- `History::push` already anticipates imports as non-command undo records;
  importers use it and get undo for free.

### 6.6 Terrain DEM import — the formats `ImportTerrain` reads

The terrain importer (`crate/src/persist/import/dem.rs`, behind the `ImportTerrain` command,
task `F9d`) is the one importer that ships ahead of this track's phasing; its
format facts live here so the chrome's refusal and prompt sentences have a doc
to point at.

**Reads today: ESRI ASCII grid (`.asc`), optionally with a `.prj` sidecar.**
The format-detecting door (`import_dem`) has exactly one backend: the
whitespace-header text grid every GIS tool and Lantmäteriet's elevation
service export (corner registration, square cells, `NODATA_value` honoured).
`.asc` declares no CRS and no vertical datum — a one-line WKT `.prj` sidecar
(task `TOOL-143`) supplies the horizontal CRS as a *hint*, surfaced verbatim,
never interpreted; the datum is the user's declaration at import, guarded by
`F9c`. Anything else handed to the chrome's terrain door
(`importTerrainBytes`) is refused before any command runs, with the parser's
own sentence naming `.asc` as the format it reads.

**Where to get a readable file.** Lantmäteriet's Markhöjdmodell (the Swedish
national DEM, plus its successors) exports as ASCII grid — choose the ASCII
variant at order or export time. **Caveat:** the default download from
Lantmäteriet's current services is a GeoTIFF (often LERC-compressed), which
this build cannot read; a TIFF in hand needs a re-export to `.asc` in a GIS
tool (QGIS: Raster → Conversion → Translate, output format "Arc/Info ASCII
Grid" — keep the `.prj` it writes). Other sources delivering ESRI ASCII
directly (national portals, survey deliveries, most GIS export dialogs) work
unchanged.

**GeoTIFF status: deferred by decision (D89), not forgotten.** A pure-Rust
codec (`geotiff-reader`) exists and fits the reader's windowed scan, but it
was published inside D22's 3-day `minimumReleaseAge` quarantine and pulls a
real transitive-dependency cost for a gap the `.asc` + `.prj` path already
closes. `import_dem` keeps a reserved format door for the TIFF backend
(callers never name a format), and task `TOOL-151` re-opens the question once
the quarantine has lapsed and a second real use weighs the dependency. When
it lands, this section gains the TIFF paragraph in place.

## 7. Cloud-readiness: what we do now so a service is additive later

The end goal on record: Aurora as an all-in-one cloud service — documents
stored, synced, shared, eventually collaborated on. **No server code, no
APIs, no infra now.** The discipline is to make only local decisions that a
service can inherit unchanged:

1. **One canonical byte format for every consumer.** Save, autosave,
   recovery, and future sync all move the same §4 blob. The moment a second
   representation exists ("the sync format"), every schema change costs
   twice. This is the single highest-leverage rule in this document.
2. **Determinism → content addressing.** Because equal snapshots encode to
   identical bytes, `hash(bytes)` is a revision identity for free: local
   dedup and skip-writes today; delta sync, integrity checks, and cache
   keys the day a server exists. This is why §4.3.1 is a tested invariant
   and not a nicety.
3. **Identity and lineage in every file** (§4.2 HEAD): document UUID,
   revision counter, parent-revision hash. A future service does
   compare-and-swap on "parent revision" and detects forks with zero
   migration, because every file ever saved already carries the fields.
4. **Storage behind `DocumentStore`** (§3D). OPFS implements it now; a
   cloud backend implements the same five methods later; the chrome cannot
   tell them apart. Sync-versus-local becomes a policy above the
   interface, not a rewrite below it.
5. **Rust stays transport-blind.** Bytes in, bytes out, no `fetch`, no
   storage API, no filesystem assumption anywhere in the crate. Whatever
   the service looks like — REST, WebSocket, worker-mediated — the kernel
   contract does not move.
6. **The loader is already hardened** (§4.3.3), because "file from my own
   disk" becomes "file from the network" the day sharing exists, and the
   parser will not get rewritten for the occasion.
7. **Chunking leaves the partial-sync door open**: a service that wants to
   fetch HEAD+THMB for a file browser, or diff DOC without TOPO, can — the
   container already separates them. Named extension, not built machinery.
8. **Real-time collaboration is explicitly not designed here.** If it
   comes, it arrives as an operation journal (the command stream is already
   the model's mutation language) layered beside snapshots, with snapshots
   as checkpoints — meaning nothing in §4 is wasted either way. Do not let
   any §4 decision assume single-writer *file semantics* beyond the
   parent-revision check, and do not build CRDTs on speculation.

What a cloud service will eventually add (recorded so the shape is agreed,
scheduled nowhere): account/auth, a blob+metadata store keyed by document
UUID/revision, head pointers with CAS, share links and permissions, a
thumbnail/derivative pipeline (THMB/glTF exporters run server-side
unchanged — same pure functions), the §6.4 translation service for the
SDK-bound formats (P10 — the same pure crate linked natively beside
openNURBS/ODA, translating both directions), and an activity/version UI
over the lineage chain the files already carry.

## 8. Repo-constraint checklist for whoever builds this

Restated deliberately from `AGENTS.md`/`PLAN.md`, because every one has
already bitten someone:

- Purity split (inv. 1): all logic in pure modules, host-tested; wasm files
  carry only the thin boundary; no `#[cfg(test)]` in wasm-gated files
  (D40). Mirror pattern at the boundary (D29); f64-only signatures (D30,
  TOOL-23).
- `lib.rs` is closed — the registration of `persist/` is user-sanctioned
  (P1), and the sanction covers the `pub mod persist;` line only.
- f64 kernel / f32 GPU-and-only-where-forced (inv. 2); `RenderOrigin` never
  serialized (D8/inv. 3); tolerance travels explicitly and re-validates on
  load (inv. 4); Z-up metres, with axis conversion at the foreign-format
  boundary only (inv. 5).
- No per-frame boundary crossings (inv. 6): saves/exports are one call per
  user action; autosave scheduling lives JS-side, off the render loop.
- Generational-id discipline (inv. 7): the file preserves arena state
  exactly; no id remapping on load.
- D12 applies with named extensions only — this document names them (cloud
  sync, partial sync, imports, selection-in-snapshot, parametric IFC,
  STEP-via-SPF, SDK formats via the P10 translation service); anything not
  named here earns its own justification.
- New dependencies (crates or npm) are user decisions (D22 posture). The
  roster above needs none; keep it that way until a format demands
  otherwise.
- Element colour/label move model-side before F1 ships (P5, §2, row F0a):
  label via `Element.name` as source of truth, colour as an
  `Option<[u8; 4]>` override channel.

## 9. Testing requirements (the persistence test style)

Same philosophy as the rest of the repo — invariants, not shapes:

- **Round-trip**: `decode(encode(s)) == s` (`PartialEq` is the identity
  notion) across representative documents: empty, seed scene, voids,
  through-holes, full free lists, retired slots, georef present/absent.
- **Determinism**: `encode(a) == encode(b)` whenever `a == b`, including
  across documents built by different operation orders that converge on
  equal state.
- **Id stability**: post-load, live ids resolve, stale generations miss,
  next allocation reuses the same slot as pre-save; feature counter
  continues without collision (mint after load, assert no duplicate
  `PersistentName` derivation).
- **Migration**: every schema version bump commits a frozen binary fixture;
  the suite decodes every historical fixture forever. A fixture that stops
  decoding is a released user's file that stopped opening.
- **Hostile input**: truncations, oversized declared lengths, dangling ids,
  NaN coordinates, wrong checksums — every one a typed `LoadError`, never a
  panic, never an invariant-violating `Snapshot` (validators run and their
  refusal is the test's assertion).
- **Exports**: volume preservation (divergence-theorem volume of exported
  mesh/IFC geometry vs. kernel volume), winding/normal conventions per
  format, IFC structural schema checks, GlobalId stability across two
  exports of one document, determinism byte-for-byte where the format
  allows it.

## 10. Proposed phasing (the F-track)

Sized to the repo's task-granularity conventions; each row lands with its
tests; order is dependency order. Scheduling resolved (P9): **F0 and F0a
are claimable now, F1 right behind them** — they are pure and need only
types that exist today, touching new files plus additive methods, so they
are parallel-safe against the live phase work. Only F2 (boundary + chrome)
waits for the app to hold a `Snapshot` (post-`1.3`/Phase 3 wiring).

**Filed as board rows 2026-08-08** (briefs in `PLAN.md` under the same
ids): F0, F0a, F1, F2, F3, F4, F5, F6, F7 — F8+ stays a design round each.
Two filing-time corrections to the table below: single-owner file
contention put F2 behind `3.4` as well as `1.3` (`wasm_api.rs` and the
chrome queue through `1.3 → 3.4 → F2 → 4.1`, and F3 behind `1.4`), and F7
is filed as its pure parser half — the app hook follows F2's surface as a
separate filing.

| ID | Deliverable | Notes |
| --- | --- | --- |
| F0 | Format spec + `HEAD` skeleton: container read/write, chunk framing, checksums, version gate, hostile-input tests | Pure Rust; no model content yet; consumes the §11 decision record |
| F0a | Colour/label model homing: `Element.name` becomes source of truth; `Option<[u8; 4]>` colour override on `Element` | Independent of F0; F1's dependency (P5) |
| F1 | `DOC`+`TOPO` encode/decode: full `Snapshot` round-trip, id + feature-counter stability, determinism tests | The big one; needs only the types, not the app wiring (P9) |
| F2 | Boundary + chrome: `saveDocument`/`loadDocument`, File menu, pickers/drag-drop, dirty flag, seed bypass, `listObjects` re-sync | First user-visible save/load; waits on `1.3`/Phase 3 wiring |
| F3 | `DocumentStore` + OPFS autosave + recovery prompt + VIEW chunk | Local-first complete; P8 policy |
| F4 | Mesh exports: GLB, OBJ, STL | Reuses tess; per-object refusals surfaced |
| F5 | DXF plan export | Layers-as-artefact; sections wait for Phase 6 |
| F6 | IFC4 export: spatial structure, `IfcPolygonalFaceSet`, psets, georef, stable GlobalIds, schema validation | The flagship; SPF writer reusable for STEP later |
| F7 | DXF import (footprints) | First importer; `History::push` wiring |
| F8+ | IFC import, merge/insert, cloud `DocumentStore` backend, P10 translation service | Each its own design round; the cloud backend and the P10 service are the first server work |

## 11. Decision record

Resolved by the user, 2026-08-08, in conversation. Recorded here because
this file is the persistence track's reference; the sections above cite
these by P-number. Reversing one means updating the citing section in the
same edit — a stale citation is the failure mode D24 exists to prevent.

| # | Decision | Rationale |
| --- | --- | --- |
| P1 | Top-level `persist/` module; the one-line `lib.rs` registration (`pub mod persist;`, nothing else) is sanctioned | Persistence reads both `model/` and `kernel/topo/` and hosts the exporters — nesting under either half misstates the dependency direction. The `lib.rs` closure stops *silent* edits; this is the explicit kind it anticipates. |
| P2 | Hand-rolled zero-dependency binary encoding; no serde/postcard | The hard parts (id stability, migration, hostile input, determinism) are manual under serde too; private arena fields force manual impls regardless; avoids a wire-format trust surface and wasm growth against `opt-level = "s"`. Revisit trigger: the serialized type count explodes. |
| P3 | Extension `.aurora`, magic `AURORA\0` | No meaningful collision exists. |
| P4 | VIEW chunk ships; model identity — revision hash, dirty flag, dedup/skip-write — is computed over critical chunks (DOC+TOPO) only | Reopened files look as they were left (the Rhino precedent) without a camera move ever marking the document modified or forking model-level identity. D8's split, kept true in the file. |
| P5 | Colour/label move model-side before F1 (row F0a): `Element.name` is the source of truth; colour is an `Option<[u8; 4]>` per-element override channel | The first save must not silently drop them. Bytes, not floats: exact equality, deterministic encoding, and colour is not geometry (invariant 2 does not apply). An override channel, never final authority — mirrors D20's `visible` rule so Phase 7 materials layer on additively. |
| P6 | Migration window: current and current−1 until the first release real users store work in, then every shipped version forever; frozen fixtures from v0 either way | Pre-release users are us; fixtures cost nothing and keep the narrow window resurrectable; schema churn is batched pre-release so the version moves rarely. |
| P7 | IFC4 Reference View is the only IFC target; IFC2x3 only when a real consumer is named; IFC4.3 not pursued | The model pins IFC4 entities, and `IfcMapConversion` does not exist in 2x3 — it is a second, lossy schema, not a flag. 4.3 is infrastructure-focused. |
| P8 | Autosave is event-driven: 30 s idle after a change, 2 min dirty ceiling, tab blur; skip-write on unchanged critical hash; retain 10 autosaves + last explicit save; evict oldest-first on quota pressure | Numbers are starting points, tuned with use; cheap because encoding is fast and deterministic. A bare timer either thrashes or misses the edit before the crash. |
| P9 | F0 and F0a claimable immediately, F1 behind F0a; only F2 waits for the `Snapshot` wiring (`1.3`/Phase 3) | F0/F1 are pure and need only types that exist today; new files plus additive methods, parallel-safe against live phase work. |
| P10 | `.3dm`, DWG and SKP are translation-service formats, never client exports; the service is ours, reusing `persist/` compiled natively beside openNURBS/ODA, both directions | In-browser `.3dm` is feasible (McNeel's own wasm build proves it) but multi-megabyte against a deliberate size budget — and pointless until curved carriers exist, since today's model fills a `.3dm` with nothing the free client formats lack. The purity split makes the service a consumer of the same crate, not a redesign. Same trigger as STEP: curved `Surface`/`Curve` variants. Deferring `.3dm` and deferring server infra are the same deferral. |
