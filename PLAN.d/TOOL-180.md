### TOOL-180 -- Heightfield wireframe producer: emit a strided grid's outline from the kept-sample walk (O(kept) perimeter edges) instead of MeshData::edges()'s O(3T) HashMap over ~201M keys, whose transient is ~10 GB at 8192^2 exact -- the filter discards 99.93% of what it builds

Filed by lightpillar.20260814-132105-7ee on 2026-08-14 via `task.sh file` (TOOL-98),
from the 2026-08-14 Performance evaluation panel (Scale seat; replaces the
chair's Proposal 3 "cache edges()" half, which the panel found caches the wrong
half at terrain scale).

**The evidence.** `MeshData::edges()` (crate/src/geometry/mod.rs:134-160)
builds a HashMap over every triangle's 3 edge keys plus a sort, to emit the
count==1 boundary segments as `[u32;2]` (8 B/edge). At the Stockholm exact
mesh (T = 134 184 972, baseline.tsv:16) that is ~201 M unique keys — at std
HashMap's ~48–56 B/entry a TRANSIENT ~10–11 GB allocation per call, of which
the filter discards 99.93% (only ~131 k boundary segments survive).
`OutlineLines::wireframe` calls `mesh.edges()` per call (mod.rs:375) and
`Frame::outline` runs per rebuild — so the transient re-peaks whenever
wireframe mode meets a terrain-scale mesh, cached or not. A heightfield's
interior edges are all shared; its wireframe is its kept-sample walk, which is
O(perimeter + kept grid lines), computable directly from the grid shape
without touching triangles.

**What done looks like.** A heightfield-aware edge/wireframe producer in
`crate/src/kernel/tess.rs` (or the geometry layer consuming it) emits a
strided grid's outline from the kept-sample walk — O(kept) edges, no HashMap
over 3T keys — and the wireframe path uses it for heightfield display meshes.
A host test asserts: emitted edges match `edges()`'s output set on a small
grid (correctness), and the producer's allocation stays O(output) at a large
grid size (the 10 GB transient is gone — assert via a counting allocator or a
peak-RSS bound in the perf harness). The general `MeshData::edges()` path is
untouched for non-heightfield meshes (boxes etc.), where the chair's 2.5 ms
at 1000 objects stands and a cache is NOT this row's scope.

**What it must not do.**

- Do NOT add a general edge cache over `edges()` as the fix — the panel found
  that caches the wrong half at terrain scale (the transient is the wall, not
  the output). A memoised output at ~1 MB/tile is fine as an ADDITION but is
  not the deliverable; the producer replacement is.
- Keep wireframe visual parity: the strided wireframe must be the grid the
  user sees drawn (the display mesh's edges), not the exact mesh's — see
  TOOL-181 for the cache-key side of that rule.
- Invariant 1: pure kernel/geometry only; no GPU types.

**The extension it leaves room for (D12).** TOOL-147 (indexed terrain mesh)
owns a "lighter wireframe producer over the same grid" in its title — if it
lands first, this row's producer should be built on its grid representation;
the dep on TOOL-145 (stride keys) keeps this after the strided display mesh
exists to walk. Named extension: contour overlays (TOOL-142) are another
O(perimeter-ish) producer over the same grid walk and can share the traversal.
