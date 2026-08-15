### TOOL-236 -- snap: spatial-hash prefilter over document curve segments -- 3.12 made snapping O(all document segments) per pointer move (a traced DXF site plan is thousands, each boxed per query); bucket segment boxes on a uniform grid keyed by topology_revision (O(segments) rebuild on edit, O(1)-expected query; k-d tree wrong shape for 2D segment soup), chosen SnapHit bit-identical with/without (the invariant snap.rs:99-103 states for the shell cull)

Filed by kimik3.20260815-051246-2c2 on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** The 2026-08-15 Performance evaluation panel (Kernel &
algorithmics seat). `3.12` made drawn curves snap sources, so snapping is
now O(all document segments) per pointer move — a traced DXF site plan is
thousands of segments, each boxed per query. The chair's original proposal
(a bounds prefilter over *shells*) was challenged and withdrawn from two
seats: the shell side already has its prefilter — the `crate/src/snap.rs`
module doc (TOOL-91) ray/box-tests each shell's `pick::Aabb` grown by the
capture radius via `pick::ray_aabb`, and `ShellBoundsCache`
(`crate/src/snap.rs#struct ShellBoundsCache`, PERF-7) caches that box per
ShellId (1141 µs → ~10 µs at 1000 solids, quoted in the module docs). A
frustum cull on shells is
redundant — the pointer is on screen, so the ray/box test already rejects
off-screen shells. The **unfixed** cost is the curve/segment side, which
has no index at all.

**What done looks like.** Segment boxes bucketed on a uniform spatial hash
keyed by `topology_revision`: O(segments) rebuild on edit, O(1)-expected
per pointer-move query over the capture-window box enlarged by the
pixel-radius world bound. The chosen `SnapHit` is asserted **bit-identical**
with and without the index — the same invariant snap.rs:99-103 already
states for the shell cull. A perf probe (crate/examples/perf/bench.rs)
measures snap at 5k/20k segments before/after.

**What it must not do.** Not a k-d tree — the wrong shape for 2D segment
soup (the Kernel seat: a uniform grid's O(1) lookup beats a BVH's O(log n)
at thousands-of-segments scale where constants dominate). Not a BVH over
per-triangle pick boxes either — pick.rs:92-96 already names that as the
D12 follow-up for Phase 6 curved tessellation, a different loop. Do not
touch the shell-side cache (TOOL-91/PERF-7) — this row indexes curves only.
Ordered after TOOL-186 (same bench.rs probe file).

**The extension it leaves room for (D12).** The grid is rebuilt on
`topology_revision`, so the same bucket structure is the persistent index
snap.rs:177-183 already leaves room for at import scale — the swap is
caller-local. F7a's traced-DXF imports are the named consumer.
