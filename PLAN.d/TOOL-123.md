### TOOL-123 — a broad phase for the click/hover pick path ... done 2026-08-13

**The evidence.** A general evaluation pass (2026-08-13, no live claims) timed
the pick path by reading: `crate/src/pick.rs` `ray_mesh` (~line 695-714) walks
**every triangle of every mesh whose AABB the ray enters**, and the only broad
phase is the per-mesh box at `pick.rs` (~line 553). Per-click cost is therefore
O(total scene triangles). The caller list makes this worse than a slow click:
`wasm_api/pointer.rs` picks on pointer move for gumball hover, so the linear
walk runs **during motion**, not just at click.

The measured precedent in the same repo: `snap.rs`'s `ShellBoundsCache`
(revision-keyed box per shell, PERF-7) took the snap query from 177.4 µs to
7.3 µs at 200 solids, and its own header names the identical follow-up — a
persistent spatial index, "the warm query is still linear in shells (~38 ns
each)". Today the scene is 12-triangle boxes (12 k triangle tests at 1 000
objects, ~tens of µs), so nothing is felt; the first curved-tessellation row
(`Surface::Cylinder` at `ChordBudget::DEFAULT`) multiplies triangle counts by
an order of magnitude and turns this into frame-time.

**What done looks like.** A persistent, revision-keyed broad phase in
`crate/src/pick.rs` — per-shell boxes cached and culled with the existing
`pick::Aabb`/`ray_aabb` before the per-triangle walk — such that a click (or a
hover pick) over a scene whose ray misses all shells is O(shells), not
O(triangles). Assert with a test that counts triangle tests via a hook, or a
measured timing claim recorded in code the way PERF-7's was. The per-mesh box
gate and the exact-hit semantics must not change; selection behaviour identical
from every seat.

**What it must not do.**

- Not a scene-wide spatial hash or BVH: the ShellBoundsCache shape (flat
  revision-keyed Vec of boxes) is the sized answer at this repo's object
  counts; anything fancier is speculative (task-proposal bar: no measurement,
  no row).
- Do not touch `snap.rs` — TOOL-91 owns its broad phase; this row is pick only.
- Do not change pick's public signature in a way that breaks
  `wasm_api/pointer.rs` — 2.12/4.13/2.14 own pointer.rs; pick.rs changes must
  keep the callers compiling unchanged.
- Do not merge with TOOL-91: snap and pick cull different sets (shells +
  document curves vs meshes) and the rows are independently claimable.

**The extension it leaves room for (D12).** Curved tessellation (Phase 6,
`Surface::Cylinder`) is the named arrival that raises triangle counts; the
cache shape should key on the same revision stamps the other caches use
(`Topology::topology_revision`, with IDEA-221's known blind spot documented in
the header when the row lands) so the later per-shell or per-face index drops
in behind the same invalidation contract.

Ordered after **2.12** by dep: 2.12 (marquee selection) owns `pick.rs` first
and adds the marquee hit-test that becomes this cache's second consumer —
marquee is exactly the query (frustum-over-box) a per-shell box index serves
natively, so the index lands after the query shapes exist.
