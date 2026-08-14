### TOOL-146 -- Camera-driven terrain LOD: re-tessellate the Site display mesh when the camera's distance band or frustum changes enough (heightfield-only path skipping validation; PERF-1's stamp gates the trigger), so orbiting a Stockholm-scale ground holds frame time flat -- depends on TOOL-145's stride machinery; the hysteresis band comes from TOOL-134's frame probe ... done 2026-08-14

Filed by eval on 2026-08-13 via `task.sh file` (TOOL-98), second row of the
terrain-performance chain.

**The evidence.** TOOL-145 builds a strided display mesh; nothing chooses
the stride. Today the only per-frame invalidation is explicit
(`TessCache::set_origin` drops everything, `invalidate` drops one solid --
`crate/src/kernel/tess.rs#pub struct TessCache`), and PERF-1's
`topology_revision` stamp exists precisely so a consumer asks in O(1)
whether anything moved (its doc in the same file). The camera already
computes everything a selection rule needs: `pixels_per_metre_at`
(`crate/src/camera.rs#pub fn pixels_per_metre_at`) converts a world error
at a point into screen pixels, and `view_projection` gives the frustum.
Without this row the user gets one stride chosen at import -- either sharp
and slow far away, or coarse forever.

**What done looks like.** In `sync_scene`'s frame path
(`crate-wasm/src/wasm_api/draw.rs#pub(super) fn sync_scene` and its pure
half `crate/src/geometry/draw.rs#pub fn sync_objects`): for each drawn
solid whose surface set contains a heightfield, compute the stride whose
TOOL-145 error bound is under a stated screen-pixel threshold (start with
1-2 px at the face's own bounds centroid) -- a pure host-testable function
from (camera, grid, threshold) to stride. Re-tessellate through the
heightfield-only path (no full `validate_solid` -- the display mesh is a
grid re-read, not a topology change) ONLY when the chosen stride actually
changes; a deadband/hysteresis so an orbit hovering at a boundary does not
re-mesh every frame (the band's size is set from TOOL-134's measured
re-mesh cost, and the probe numbers go in the code comment). Host tests:
stride monotonically non-decreasing with distance; the hysteresis
suppresses oscillation on a synthetic camera ping-pong; a document with
no heightfield never enters the path (O(1) early-out via the drawn list's
own data, not a topology walk per frame).

**What it must not do.** Never recompute on a frame where the stride is
unchanged -- the trigger is the stride CHANGING, gated by the PERF-1 stamp
for document edits and by the camera's own key for motion (the overlay
already splits work by camera-dependence, `PERF-4`; this is the model
half's analogue). Do not re-tessellate the exact mesh, do not touch
`validate_solid`'s callers, do not move the render origin (that stays
TOOL-140's policy). No popping mitigation (geomorphing, blends) -- that is
GPU work and out of scope; the deadband is the mitigation. Per-tile
selection is TOOL-149's use of this same function -- write it per-solid
from the start.

**The extension it leaves room for (D12).** Frustum-weighted stride
(nearer half of a huge grid finer) is the SAME selection function with a
spatial argument -- leave the function taking the face, not a singleton
grid constant, so tiles and sub-regions plug in. Do not build sub-grid
LOD.
