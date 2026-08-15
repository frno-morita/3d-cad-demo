### TOOL-235 -- tess.rs strided heightfield prune: bucket region triangles by strided cell, not source cell -- tess.rs:1420-1443 walks each region triangle's bbox in SOURCE cells (O(grid) per stride choice; measured ~0.9 s of the 0.96 s k=64 call, ~1 s of every k=8 re-mesh at 8192²), so coarse strides pay the cost they exist to avoid; map triangles to strided cells directly (partition_point on kept walks), bit-identical output … done 2026-08-15

Filed by kimik3.20260815-051246-2c2 on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** The 2026-08-15 Performance evaluation panel (Kernel &
algorithmics seat), recomputed from source: the strided heightfield path in
`crate/src/kernel/tess.rs` (`mesh_with_stride` region-triangle prune,
tess.rs:1420-1443) walks each region triangle's bounding box in **source**
cells — O(grid) per stride choice regardless of how coarse the stride is.
Measured on the 2026-08-15 panel's machine (Apple M4 Pro): ~0.9 s of the
0.96 s k=64 call and ~1 s of every k=8 re-mesh at 8192² is this prune, not
the emission. So the "~2.6 s worst-case main-thread re-read" the
`StridePolicy` doc prices (crate-wasm/src/wasm_api/draw.rs:483-489) is
mostly the wrong 2.6 s — at a real camera-chosen stride most of it is the
avoidable prune. This is also most of the motivation P4 (async re-mesh)
was pricing; fix here first.

**What done looks like.** Region triangles map directly to the strided cells
they overlap (partition_point on the kept-row/kept-column walks, one
allocation-free pass), so the pre-pass is O(cells_kept + triangles) instead
of O(grid). Two tests: (1) the emitted mesh is **bit-identical** at every
stride on a fixture heightfield before/after the change (the prune is
conservative-only, so output must not change); (2) a perf probe row showing
the k=64 re-mesh at 8192² drops under ~50 ms. The gain is printed, not
asserted (TOOL-145's rule).

**What it must not do.** Do not touch the emission path or the slot-table
vertex sharing (tess.rs:1365-1383) — this row is the prune only. Do not
parallelise or chunk here: the kernel stays single-threaded f64 (invariants
1/2); the async question lives in TOOL-243's decision record, not in this
row. The `(SolidId, DisplayStride)` TessCache contract (tess.rs:781) is
TOOL-178's; this row changes no keying. Ordered after TOOL-178 (same file)
and TOOL-207 (same probe file) so the eviction policy and the scale gate
land first — the deep tess.rs refactor chain (TOOL-185/192/194/197/231)
depends on this row landing before they re-derive the walk.

**The extension it leaves room for (D12).** TOOL-149's tiled tessellation
re-uses the same per-region walk at tile granularity; a strided-cell-direct
prune is exactly what a per-tile re-mesh needs (the unit of re-mesh becomes
a tile, ~ms, which the Kernel seat named as the honest time-slice). No new
mechanism is reserved — the fix is the seam.
