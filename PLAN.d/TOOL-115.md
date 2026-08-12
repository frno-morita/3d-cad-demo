### TOOL-115 — a headless validation/conversion service, the pure crate's second consumer

Filed 2026-08-12 from the user-ordered innovation evaluation, on the "Cloud
service for architects" lens. Accepted by the user as a board row.

**The evidence.**

This row assembles only things that already exist, which is why it is the
highest-confidence cloud move available:

- `crate/Cargo.toml` names the consumer in its own header: *"the PACKAGE is
  `aurora-kernel` — that is the artifact a second consumer (a CLI, a headless
  geometry service, a native viewer) would name in its own manifest, and naming
  it is half of what `SETUP-3` bought."* The whole geometry/topology/document/
  command core compiles host-side with no wgpu, no wasm-bindgen, no DOM
  (invariant 1); `pnpm test:core` runs the full suite on the host in ~1 s.
- `crate/src/persist/mod.rs` states the service rule: *"A document is a
  deterministic byte blob produced and consumed by pure Rust… a future sync
  service moves blobs; nothing outside `persist` parses one."*
- The input posture is already multi-tenant. `crate/src/persist/wire.rs` and
  `container.rs` are written as if the bytes are adversarial: every refusal is
  typed, nothing panics, `take_count` checks a declared count against the bytes
  actually remaining, and integrity is checked before interpretation. That is
  precisely the discipline a server accepting uploads from strangers needs.

**What done looks like.**

A new host binary crate — `crate-service/`, beside `crate-wasm`, not inside it
(`aurora-wasm` is the GPU/DOM boundary and this touches none of it) — that
depends on `aurora-kernel` and exposes three operations over a transport (HTTP
or a queue; the transport is the caller's choice, not this row's design):

The row's file column names `crate-service` and the root `Cargo.toml`, because
registering a third workspace member edits the virtual manifest. `SETUP-3` owns
that manifest and is done, so the overlap is skipped (TOOL-96) rather than
needing an edge.

1. **Validate** an uploaded `.aurora` / IFC / DXF against the sixteen
   topological invariants and report every typed refusal in the response body.
2. **Convert**: IFC/DXF in via the existing `import_*`, `.aurora` / glTF / DXF
   out via the existing `export_*` (all one-way pure functions in `persist`).
3. Carry the version gate honestly — a file written by a newer Aurora returns
   the "written by a newer version" refusal, not structural confusion
   (`container.rs`'s stated ordering).

A `cargo test` on the host drives the binary against the existing `persist`
fixtures and asserts each refusal surfaces as a typed response, not a panic.
That the whole thing runs without a GPU is the point, and is what makes it
deployable as ordinary stateless infrastructure.

**What it must not do.**

- **No GPU, no DOM, no rendering.** This is the pure crate consumed by a second
  binary. A server-side renderer streaming pixels was considered and rejected:
  it violates invariant 1's spirit and invariant 6 (thin JS, Rust owns the
  frame loop). Stream *models*, not pixels.
- **No auth, tenancy, billing, or storage lifecycle in this row.** Those are
  real but are a product shell around the binary, not the kernel's second
  consumer. Defer them; the row ends at a stateless validate/convert endpoint.
- **Do not widen `persist`'s parsing surface.** Nothing outside `persist`
  parses a blob (§7.1); the service moves blobs and calls `encode`/`decode`,
  exactly as the chrome does.

**The extension it leaves room for (D12).**

This is the beachhead for the two roadmap entries filed from the same pass:
compare-and-swap sync (which `head.rs` already reserves 56 bytes of lineage
fields for) and server-side derived-element regeneration. Neither is built
here; both become cheaper the moment a headless host exists. Named so the next
agent does not re-derive the placement.
