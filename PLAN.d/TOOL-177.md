### TOOL-177 -- PERF: PickBoundsCache::sync keys on triangle count (pick.rs:1006); a re-stride of one solid can collide two display resolutions at one count and serve stale pick bounds -- stamp mesh identity, not count ... done 2026-08-14

Filed by lightpillar.20260814-132105-7ee on 2026-08-14 via `task.sh file` (TOOL-98),
from the 2026-08-14 Performance evaluation panel (Kernel seat; precondition for
TOOL-182's stride-aware pick).

**The evidence.** `PickBoundsCache::sync` (crate/src/pick.rs:1005-1015) rebuilds
its per-triangle AABB boxes only when `boxes.len() != mesh.triangle_count()` —
the count is the whole key. The code's own comment (pick.rs:999-1004) names the
blind spot and cites IDEA-221: "any count match is two meshes with one triangle
count, and rebuilding would be the waste, not the rule." Under TOOL-146's LOD,
re-uploading ONE solid at a different stride is the normal case, and two
strides of an 8192² grid can round to the same kept-cell count on the clipped
region (the exact mesh is 2·cols·rows minus the boundary clip, tess.rs:1253) —
a count collision then serves the OLD mesh's boxes for the NEW mesh, silently.
That is wrong pick geometry with no error, on the pointer path.

**What done looks like.** `PickBoundsCache::sync` distinguishes two
same-triangle-count meshes — keyed on mesh identity (a content stamp, the
cache key it was built from, or an equivalent discriminator threaded from the
call site) rather than count alone. A regression test: two meshes with equal
triangle counts and different geometry sync'd in sequence produce bounds that
match each mesh (the test fails on today's key). No stale-box service under a
stride swap at equal count.

**What it must not do.**

- Do not change the lazy-fill design (pick.rs:757-758: filling the cache costs
  nothing for a mesh the ray never reaches) — the fix is the KEY, not the
  timing.
- Do not rebuild on every pick "to be safe" — the cache exists because the
  rebuild is O(triangles); a correct key keeps the reuse it buys.
- Ownership: `crate/src/pick.rs` only. The mesh identity/ stamp must be
  available in the pure layer — do NOT reach into `crate-wasm` scene state
  (invariant 1). If a stamp must be threaded from `MeshData` or the
  `TessCache` key, that threading lands in TOOL-182's display-path change,
  which owns the strided-mesh selection; this row consumes whatever identity
  the mesh already carries or derives one in-kernel.

**The extension it leaves room for (D12).** TOOL-182 (stride-aware pick) makes
multi-resolution display meshes of one solid the everyday case — this row is
its stated precondition. The identity key must tolerate TOOL-146's re-strides
WITHOUT assuming stride is the only axis of mesh variation (a future edit of
the solid itself re-keys too); name the key "mesh identity", not "stride".

## Note from the 2026-08-14 general-evaluation panel

TOOL-208 (PickBoundsCache triangle-count budget with uncached fallback) is
ordered AFTER this row: the identity stamp must land first so the budget's
uncached fallback cannot serve the stale-box bug a second way.
