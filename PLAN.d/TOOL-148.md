### TOOL-148 -- Frustum culling of drawn objects: per-mesh bounds (GpuMesh::bounds already stores them) tested against the camera frustum before the draw loop, so a Stockholm ground's off-screen objects cost no draw call -- prerequisite for tiling (F9e) and free at scene scale; camera already owns the projection math ... done 2026-08-14

Filed by eval on 2026-08-13 via `task.sh file` (TOOL-98), fourth row of the
terrain-performance chain. (The title's "F9e" is the tiling row, filed as
TOOL-149 -- say so in the session log so the stale name does not
propagate.)

**The evidence.** Every uploaded mesh already carries its bounds
(`crate-wasm/src/scene.rs#fn bounds` on `GpuMesh`), the camera already
produces `view_projection` and NDC
(`crate/src/camera.rs#pub fn view_projection`,
`#pub fn world_to_ndc`), and the draw loop
(`crate-wasm/src/renderer.rs`, the object-slot walk after the
`write_buffer` uploads) draws every object every frame -- no culling
anywhere. With one Site this costs one draw call; with TOOL-149's tiles it
costs one per tile regardless of view. This row is deliberately ordered
AFTER TOOL-147 (same files) but its value lands at tiling: it is the
row that makes per-tile work sublinear in tile count.

**What done looks like.** Before the per-object draw-call loop, test each
object's bounds (render-space, after the origin offset -- the same space
`ObjectData` placements live in) against the frustum derived from the
camera's view-projection; skip the draw call for objects fully outside.
Host-testable: the frustum test itself is pure math on
`(view_projection, bounds)` and belongs in `crate/` (D40 -- no tests in
the gated boundary; put the predicate in `crate/src/camera.rs` or
`crate/src/geometry/` and test: an object behind the eye is culled in
perspective AND ortho; an object straddling a frustum plane is drawn; the
identity view culls nothing in the starter scene). Renderer side: a
counter (objects drawn vs skipped) behind the same probe flag TOOL-134
establishes, so the gain is measured in the browser, not asserted.

**What it must not do.** Not occlusion culling, not GPU predication, not
draw-call batching -- CPU frustum test only, one branch per object. Do not
cull the overlay or the ground quad (the grid must survive its mesh; the
ground plane is the one object that is always semantically visible --
state the exemption). Do not change upload: culled objects keep their
buffers (a panned-back-to object must reappear for free). Careful with
selection: a culled object must still pick -- the pick path
(`crate-wasm/src/scene.rs#fn raycast`) does not read the draw loop, but
say so in a test so a future "optimisation" does not couple them.

**The extension it leaves room for (D12).** TOOL-149's tiles are the
consumer; a BVH over objects is the same predicate at tree nodes if a
scene ever has thousands of objects -- the predicate's signature
(bounds in, bool out) is the seam. Do not build the tree.

**2026-08-15 panel addendum (Renderer & boundary seat, folded in).** Two
load-bearing details the claimer needs:

1. **The origin fold.** The frustum predicate must run on
   `view_projection * translate(+origin.offset())` composed with the f32
   widened bounds+placement (8 corners; the per-mesh bounds live on
   `GpuMesh` at `crate-wasm/src/scene.rs#fn bounds`). The raw
   model-space `view_projection` against render-space placements would
   cull every object at site scale. The brief's "the same space
   `ObjectData` placements live in" is right; this names the fold the
   first test will hit.
2. **Predicate placement.** `crate/src/camera.rs`, taking the
   `pick::Aabb` (`crate/src/pick.rs#pub struct Aabb`, the f64 box) as a
   *parameter*, not importing render types — a frustum is a property of
   the projection, camera.rs already owns `view_projection`
   (`crate/src/camera.rs#fn view_projection`), the WebGPU `[0,1]`
   clip convention and the ortho negative-near-plane quirk
   (`crate/src/camera.rs#fn projection_matrix`, "nothing behind the pivot
   gets clipped"). Signature `(Frustum, &Aabb) -> bool`, both f64,
   host-tested (perspective + ortho, behind-the-eye, straddling a plane).
   The planes form (not a bare view_projection bool) is what TOOL-204's
   section clip reuses as a seventh plane — that is the named D12
   consumer, so extract `Frustum::from_view_projection(DMat4)` here.
   Purity is unaffected: camera.rs is in `crate/`, host-tested, no GPU
   names.
