### TOOL-145 -- Terrain display LOD: tessellate a Site heightfield face at a display stride (coarser than the grid, exact at shared samples) selectable at sync time, with the surface mesh unchanged -- tess.rs:930 declares 'the grid is the refinement', so today render fidelity = import fidelity and a 4 km/2 m window pays 8 M triangles for a 500-pixel silhouette ... done 2026-08-14

Filed by eval on 2026-08-13 via `task.sh file` (TOOL-98), first row of the
user-ordered "EXTREMELY performant terrain" chain. The chain:
TOOL-145 (static stride) -> TOOL-146 (camera-driven) -> TOOL-147 (indexed
mesh) -> TOOL-148 (frustum culling) -> TOOL-149 (tiled import).
TOOL-134's browser frame probe (in flight at filing) is the measurement
this chain is tuned against.

**The evidence.** `append_heightfield_face`'s own header states the policy:
"the refinement policy is the grid" -- every interior sample becomes two
triangles per cell, and "tiling, clipping and any adaptive LOD belong to
the import and render rows (F9b and beyond), not to this function"
(`crate/src/kernel/tess.rs`, the `append_heightfield_face` doc block).
The kernel mesh path is measured (~35 Mtri/s, 134 M-triangle mesh at an
8192x8192 grid in `crate/examples/perf/heightfield.rs`), so meshing is
not the wall -- the wall is paying 2*cols*rows triangles on screen for a
surface whose silhouette is 500 pixels tall, plus the upload:
`MeshData` is flat-shaded with vertices not shared between faces
(`crate/src/geometry/mod.rs#pub struct MeshData`), so every cell quad is
4 vertices x 32 B and the GPU copy of a 2048x2048 grid is ~1 GB of vertex
data. The surface mesh must stay exact (volume tests, TOOL-128's
`signed_volume` agreement, exports); the DISPLAY mesh is a view of it and
may be coarser -- that distinction is the whole row.

**What done looks like.** A heightfield-only display tessellation that
takes a stride k (every k-th sample in each direction, always including
the far edge so the extent is exact) and emits the grid it selects --
exact at the samples it keeps, skipping the ones between. Boundary cells
still clip through TOOL-129's machinery (the clip region is the pcurve
rings; a strided grid changes which cells are interior, not how a boundary
cuts). The stride is selectable at sync time from the wasm half (a
parameter on the display-mesh path in `crate/src/geometry/draw.rs`, not a
global, not a field on the surface). Host tests: stride 1 is bit-identical
to today's full mesh on the covered cells; stride k's vertex count is the
expected ceil math; every emitted vertex is a grid sample of the source
heightfield (no interpolation invented); a coarsened mesh's silhouette
bounds error is bounded by the max skipped-sample deviation (compute it
from the grid -- that bound is what TOOL-146's camera rule will read).
Perf probe: extend `crate/examples/perf/heightfield.rs` with a
stride column so the gain is printed, not asserted from hope.

**What it must not do.** Do NOT touch the exact surface mesh, the codec,
or exports -- the document's solid is unchanged; this is a second,
derived mesh for drawing only, and `TessCache`'s contract
(`crate/src/kernel/tess.rs#pub struct TessCache`) stays as-is for the
exact mesh (a parallel display cache or a keyed second entry is this
row's choice -- say which in the session log). Do not subsample by
averaging or any filter: skipped samples are DROPPED, so the display mesh
is always a subset of measured ground and never invents elevation.
No GPU-side LOD, no shaders, no geometry/tessellation stages -- CPU-side
grid selection only (invariant: the GPU boundary stays dumb). Not
camera-aware yet -- that is TOOL-146; this row ships the mechanism and
the error bound, TOOL-146 ships the policy.

**The extension it leaves room for (D12).** TOOL-146's camera rule reads
the per-stride error bound this row computes -- expose it, do not hide it
in the mesh builder. TOOL-149's per-tile stride is the same parameter at
tile scope.
