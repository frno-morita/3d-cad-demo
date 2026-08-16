### TOOL-322 -- Deduplicate the 2D ring-containment predicate: four signed-angle-sum copies (`crate/src/kernel/topo/topology.rs#fn ring_contains`, `crate/src/kernel/topo/validate.rs#fn polygon_contains_point`, `crate/src/kernel/ops/extrude.rs#fn ring_contains_point`, `crate/src/kernel/ops/subtract.rs#fn ring_contains`) with DIVERGENT band/refusal discipline -- `crate/src/kernel/topo/validate.rs#fn polygon_contains_point` has the segment_distance band, `crate/src/kernel/topo/topology.rs#fn ring_contains` does not -- move one three-valued ring_contains (inside/outside/None-within-join) into kernel::geom and route all four call sites through it

Filed by evaluator on 2026-08-16 via `task.sh file` (TOOL-98) — the
math-soundness panel (Geometry & predicates seat), chair-verified.

**The evidence.** Four private copies of the signed-angle-sum 2D
point-in-ring predicate exist with divergent discipline:
`crate/src/kernel/topo/topology.rs#fn ring_contains` (no boundary band — TOOL-319's
subject), `crate/src/kernel/topo/validate.rs#fn polygon_contains_point` (has the
`segment_distance <= join` band at 1807-1808),
`crate/src/kernel/ops/extrude.rs#fn ring_contains_point` (`ring_contains_point`), and
`crate/src/kernel/ops/subtract.rs#fn ring_contains`. The discipline divergence is not
hypothetical: topology.rs's copy promised a refusal its body never
implemented (TOOL-319), which is the failure mode a fourth private copy
invites — the Geometry seat's verdict was that the per-site doc strategy
(TOOL-304) holds for ring predicates ONLY if one shared implementation backs
it. All four read chord endpoints (`&[DVec2]` or pcurve-derived), so none is
arc-aware; the sweep correction is TOOL-323's, layered on this deduplication.

**What done looks like.** One `pub(crate)` three-valued
`ring_contains(ring: &[DVec2], p: DVec2, tol: &Tolerance) ->
Option<bool>`-shaped predicate in `crate/src/kernel/geom` (intersect.rs or a
new `contain.rs` — claimer's pick), carrying the TOOL-319 band and returning
`None` within `join` of the boundary. All four call sites route through it;
the four private copies are deleted. The volume-fan consumer
(`crate/src/kernel/topo/topology.rs#fn heightfield_loop_fan_volume`) keeps its `.unwrap_or(true)` bias comment verbatim.
Call-site behaviour is otherwise unchanged — the deduplicated predicate takes
the STRICTEST existing discipline (`crate/src/kernel/topo/validate.rs#fn polygon_contains_point`'s band), so the
topology.rs caller's behaviour tightens under TOOL-319, which is already this
row's dep.

**What it must not do.** Do not change any consumer's bias arm
(`.unwrap_or(...)` choices stay at the call sites, named in comments). Do not
make the predicate arc-aware — that is TOOL-323, which depends on this row.
Do not widen ownership into tess.rs or the producers. Deps are TOOL-319 (the
band it lifts), TOOL-321 and TOOL-313 (file neighbours on validate.rs and
extrude.rs) — the ordering is the lint's, not a design statement.

**The extension it leaves room for (D12).** TOOL-323's sweep-plus-chord
winding correction: the deduplicated predicate is exactly the seam where a
curve-aware sum replaces the chord sum — one call site change instead of
four. This is why the dedup precedes the correction on the board.
