### TOOL-186 -- PERF probe: pick after mesh replacement at heightfield scale -- the first-hover PickBoundsCache::sync is O(triangles) and lands lazily on the pointer path outside any frame the amortised sync budgets; measure it before claiming worst-frame <16 ms ... done 2026-08-15

Filed by lightpillar.20260814-132105-7ee on 2026-08-14 via `task.sh file` (TOOL-98),
from the 2026-08-14 Performance evaluation panel (Kernel + Renderer seats).

**The evidence.** `PickBoundsCache::sync` (crate/src/pick.rs:1005-1015)
rebuilds its per-triangle AABBs when the mesh changes (today: when the
triangle count changes — TOOL-177 fixes the key). The fill is LAZY by design
(pick.rs:757-758: it runs only when a ray actually reaches the mesh, "so
filling the cache costs nothing for a mesh the ray never reaches"). Under
TOOL-146/TOOL-182 a re-stride re-uploads the mesh, and the NEXT pick pays the
full O(triangles) box build on the pointer path — at stride 8 that is ~2.1 Mtri
of f64 AABB construction on a mouse-move. TOOL-183's amortisation budgets the
frame but parks this spike behind the first hover; no current probe measures
it (baseline.tsv has no pick row at all — TOOL-176 adds the standing ones).

**What done looks like.** A probe in `crate/examples/perf/bench.rs` (driven
into the baseline by `baseline_driver.rs` or reported alongside TOOL-176's
pick rows) that measures: pick-after-mesh-replacement at heightfield scales
(8192² at strides 8 and 64 at minimum), splitting the first-hover
`PickBoundsCache::sync` cost from steady-state `raycast_cached`. The number
is printed in the baseline so TOOL-183's budget can charge it (its brief
requires the pick-bounds rebuild inside the byte quantum) and so the
worst-frame claim is honest about the worst hover.

**What it must not do.**

- Probe code only (`crate/examples/perf/`) — no change to the lazy-fill
  design, which is deliberate; this row MEASURES the spike so the budget can
  own it, and a later row may amortise the build itself if the number says so.
- Do not duplicate TOOL-176's standing pick rows — this one is specifically
  the REPLACEMENT-transient measurement (first pick after a mesh swap), not
  steady-state raycast.
- No product-surface change; no new dependencies (D22).

**The extension it leaves room for (D12).** If the measured spike is large,
the named follow-up is charging the `PickBoundsCache::sync` build itself into
TOOL-183's amortised queue (build the boxes across frames alongside the
upload) — this probe is the before/after that decision needs, which is why
the row sits behind TOOL-182 in the chain rather than inside it.
