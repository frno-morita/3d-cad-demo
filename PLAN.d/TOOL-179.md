### TOOL-179 -- Index-width guard in append_heightfield_face: refuse (or pre-stride) a grid whose exact mesh would exceed u32 vertex indices -- push_vertex's "as u32" wraps silently past ~13.3k x 13.3k, a correctness bug a perf ceiling would mask ... done 2026-08-15

Filed by lightpillar.20260814-132105-7ee on 2026-08-14 via `task.sh file` (TOOL-98),
from the 2026-08-14 Performance evaluation panel (Scale seat).

**The evidence.** `push_vertex` in crate/src/kernel/tess.rs narrows the vertex
counter with `as u32`. A heightfield's exact mesh shares vertices (V = cols ×
rows via the slot table, tess.rs:1365-1383), so the index space — not the byte
budget — is the first hard limit past a certain grid size: 2³² indices ≈ a
65 536 × 65 536 grid on the shared-vertex path, but if any producer ever
emits unshared (3·T) indices the wrap arrives at ~13.3k × 13.3k. Either way,
`as u32` past the limit WRAPS SILENTLY — a mesh with aliased indices, no
error, wrong geometry served to the GPU. The Scale seat's point: this is a
CORRECTNESS bug that a perf ceiling (TOOL-182's byte ceilings) would otherwise
mask, because the refusal belongs at the index-width limit, not just the byte
limit.

**What done looks like.** `append_heightfield_face` (tess.rs:1253) — and any
other tess producer that can emit more than u32::MAX vertices — REFUSES (or
pre-strides, per the caller's contract) a grid whose mesh would exceed the
index width, with a named error, BEFORE emitting. A host test at the boundary
grid size asserts the refusal fires and that today's 8192² fixture still
passes unchanged. No silent `as u32` wrap remains reachable from a heightfield
tessellation.

**What it must not do.**

- Pure kernel only (invariant 1): the guard lives in `crate/src/kernel/tess.rs`,
  takes the grid dimensions it already has, and does not consult GPU state.
- Do not change the on-disk or public mesh FORMAT — indices stay u32; the row
  adds a guard, not a widening to u64 (a u64 index buffer is a GPU-format
  change with its own cost, and no roadmap item needs >4 G vertices in ONE
  mesh — TOOL-149's answer to bigger terrain is tiling).
- The refusal error must name the remediation (pre-stride, or TOOL-149's
  tiled import) so the user is not left at a dead number.

**The extension it leaves room for (D12).** TOOL-149 (tiled import) is the
named route past the single-mesh index limit; this guard is what makes that
limit an explicit, reported boundary instead of a silent corruption. If a
future roadmap item ever needs u64 indices, this guard is the one place that
knows why they were refused.
