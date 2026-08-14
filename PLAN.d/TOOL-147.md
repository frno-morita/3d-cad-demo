### TOOL-147 -- Indexed terrain mesh: emit a heightfield display mesh as a cols x rows vertex grid (normal per sample from central differences) with a shared index buffer per grid shape, cutting upload ~3x vs the flat-shaded duplication -- needs a smooth-shaded path beside MeshData's flat shading; wireframe overlay gets a lighter producer over the same grid ... done 2026-08-14

Filed by eval on 2026-08-13 via `task.sh file` (TOOL-98), third row of the
terrain-performance chain.

**The evidence.** `MeshData` is flat-shaded by construction: "vertices are
not shared between faces with differing normals"
(`crate/src/geometry/mod.rs#pub struct MeshData`), so a heightfield cell
costs 4 vertices x 32 B for 2 triangles where an indexed grid costs 1
vertex + 6 indices per cell -- roughly 3x less upload and GPU memory, and
the flat shading makes terrain facets visible where a ground wants smooth
normals. The upload path is `GpuMesh::upload`
(`crate-wasm/src/scene.rs`), one buffer per mesh today. Terrain normals
from a heightfield are a closed form: central differences on the grid
(already the analytic `uder_at`/`vder_at` at samples --
`crate/src/kernel/topo/carrier.rs`).

**What done looks like.** A smooth-shaded mesh path: the heightfield
display mesh (TOOL-145/146's product) is emitted as one vertex per kept
sample with the analytic sample normal, plus an index buffer keyed by
grid shape (cols/rows/stride -- shared across re-meshes and, later, across
same-shape tiles). `MeshData` gains a sibling representation (a variant or
a second struct -- the claimer's choice, stated in the session log) rather
than weakening the flat contract the solid meshes rely on; `GpuMesh`
uploads it. Host tests: vertex count == kept samples exactly; normals at
interior samples match central differences within float rounding; index
buffer is regenerated only when the shape key changes (a counter, not a
guess). The wireframe overlay's heightfield producer
(`crate/src/geometry/draw.rs`) reads the same grid instead of walking
mesh faces (PERF-4's overlay split keeps it in the camera-free half).

**What it must not do.** Do NOT change the flat-shaded contract for
non-heightfield solids -- boxes and extrusions keep exact face normals.
No renormalisation in the shader, no normal textures, no WGSL change
beyond consuming a smooth-shaded buffer if the layout needs it (the
vertex layout already carries a normal slot -- check
`crate/src/uniforms.rs` before adding anything). Do not share vertices
across the boundary clip's cut corners -- those stay exact per-cell as
TOOL-129 built them; this row covers interior samples. Keep the upload
behind the same `add_mesh` seam `sync_scene` uses
(`crate-wasm/src/wasm_api/draw.rs#pub(super) fn sync_scene`).

**The extension it leaves room for (D12).** A GPU-resident grid where only
z uploads (x/y from the index) is the natural next step -- name the
shape key so it can carry that layout. Do not build it: this row is the
3x that is free, not the 10x that needs a new upload contract.
