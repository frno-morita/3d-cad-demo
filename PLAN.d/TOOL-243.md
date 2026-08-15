### TOOL-243 -- State the shared-memory plan for the terrain worker BEFORE any async stride re-mesh row is filed: heightfield elevations behind Arc/SharedArrayBuffer vs per-call structured clone -- the Scale seat measures a 512 MB grid clone at 0.5-1 s per re-mesh, which alone decides the worker's viability (WASM threads need SAB + COOP-COEP headers; the kernel cannot name wasm-bindgen, so a worker seam belongs in crate-wasm driving per-tile pure calls, not in tess.rs); this row's output is the decision record the worker row cites

Filed by kimik3.20260815-051246-2c2 on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** The 2026-08-15 Performance evaluation panel. The chair
deferred the async stride re-mesh (P4) into the TOOL-149 tiling discussion;
both seats challenged that, from opposite directions, and this row is the
reconciliation. Scale & memory: **tiling multiplies the stall** — per-tile
LOD means N tiles × hysteresis crossings per orbit, so the async decision
must precede tiling, not follow it. Kernel & algorithmics: a worker pays a
**structured clone of the 512 MB elevation grid per re-mesh (~0.5-1 s at
measured clone rates)** unless the carrier moves behind shared memory —
which alone decides the worker's viability; and WASM threads need
`SharedArrayBuffer` + COOP-COEP headers, while the kernel cannot name
wasm-bindgen (invariant 1), so a worker seam belongs in `crate-wasm` driving
per-tile pure calls, **not** in `tess.rs`. The seam itself is real:
`sync_stride_meshes` (crate-wasm/src/wasm_api/draw.rs:751-777) already
isolates re-tessellate-and-repoint, and its only non-host line is the
upload closure — so the honest shape is "hand the boundary a ready
MeshData+GridMesh pair", not "move the sync".

**What done looks like.** A decision record (this brief's amendment, or a
PLAN.md decision-log entry) stating: elevations behind `Arc` /
`SharedArrayBuffer` vs per-call structured clone, with the measured clone
cost cited (TOOL-240's upload probe + a clone microbenchmark), and the
consequent shape of any future async row — per-tile pure kernel calls
driven from crate-wasm. The record names whether the exact-mesh *build* is
the only async candidate (the Kernel seat: "async never for the stride path
after TOOL-235; async only for the exact-mesh build").

**What it must not do.** This is a **decision row** — it builds no worker
and no SAB plumbing. Do not add `wasm-bindgen`/threads to `crate/` (the
compile error invariant 1 exists to prevent). Do not file the worker row
itself — this row's output is what that row cites. Ordered after TOOL-242
(the undo ring's carrier representation is decided first — if the carrier
is already Arc, the shared-memory half has its seam) and TOOL-146; TOOL-183
and TOOL-226 depend on this record existing before they build on the
carrier.

**The extension it leaves room for (D12).** TOOL-149's tiling is the named
consumer: per-tile re-mesh is the unit that makes an async cut worthwhile,
and the per-tile pure-call shape this record fixes is exactly what a tiled
worker drives. The decision names the extension; it does not build it.
