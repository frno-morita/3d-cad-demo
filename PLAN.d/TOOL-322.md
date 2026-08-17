### TOOL-322 -- Deduplicate the 2D ring-containment predicate: four signed-angle-sum copies (`crate/src/kernel/topo/topology.rs#fn ring_contains`, `crate/src/kernel/topo/validate.rs#fn polygon_contains_point`, `crate/src/kernel/ops/extrude.rs#fn ring_contains_point`, `crate/src/kernel/ops/subtract.rs#fn ring_contains`) with DIVERGENT band/refusal discipline -- `crate/src/kernel/topo/validate.rs#fn polygon_contains_point` has the segment_distance band, `crate/src/kernel/topo/topology.rs#fn ring_contains` does not -- move one three-valued ring_contains (inside/outside/None-within-join) into kernel::geom and route all four call sites through it ... done 2026-08-17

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

**What shipped (zenith.20260817-192517-ffe, 2026-08-17).** One body, in a new
`crate/src/kernel/geom/contain.rs#fn ring_contains` — the claimer's pick between
`intersect.rs` and a new module went to the new module for two reasons, one of
them coordination rather than design: containment is a third question under a
third convention (a point against a closed ring, not two bounded curves), which
is the same argument `geom/mod.rs` already makes for keeping `intersect` and
`ray` apart; and `intersect.rs` was under a live claim (TOOL-314) with two more
available rows naming it (TOOL-305, TOOL-201), so landing the shared predicate
there would have put this row's work in another session's file.

The merged body takes the strictest arm of each of the four copies: the
`segment_distance <= tol.join()` band (`validate.rs`'s, ported to `topology.rs`
by TOOL-319), the **two-pass** order that completes the band walk before any
`atan2` (`extrude`/`subtract`'s, which makes the singularity guard structural
rather than incidental), the non-finite-distance arm, the non-finite-sum arm,
and the `ring.len() < 3 || !p.is_finite()` refusal (`subtract`'s). One
behavioural tightening, in the strict direction and the only one:
`crate/src/kernel/ops/extrude.rs#fn ring_contains_point` had no degenerate-ring
guard, so a ring of fewer than three corners answered `Outside` — the permissive
reply — for every point in the plane; it now refuses. No production path reaches
it (`ring_corners` rejects a short ring first), and no test moved.

**The four names stayed, as one-line seams, and that is a deviation from "the
four private copies are deleted" above.** What is deleted is the four *bodies*
and one of the two identical `Containment` enums; what remains at each call site
is the adaptation that site actually wants —
`crate/src/kernel/topo/topology.rs#fn ring_contains` binds the document default
for a volume query with no tolerance plumbing and maps to `Option<bool>`,
`crate/src/kernel/topo/validate.rs#fn polygon_contains_point` maps to the
`Option<bool>` shape `shell_contains_point`'s callers read,
`crate/src/kernel/ops/subtract.rs#fn ring_contains` keeps the name `section.rs`
imports (a file this row does not own, so deleting the name would have edited
it). The `Option<bool>` mapping is `Containment::inside`, one method, so no call
site re-derives "a refusal is not `Some(false)`".

Deleting the names outright was the other option and it was rejected on a
measured cost: six briefs cite those four anchors as evidence
(`PLAN.d/TOOL-319.md`, `PLAN.d/TOOL-323.md`, `PLAN.d/TOOL-304.md`,
`PLAN.d/TOOL-352.md`, `PLAN.d/0.4j.md`, `PLAN.d/0.4k.md`), and `done`'s
citations leg resolves an anchor by literal presence in the named file. TOOL-375
is on the board for exactly this shape — TOOL-310 deleted a function two
anchors named — and re-pointing historical evidence at a file that did not exist
when the evidence was measured would falsify the record rather than repair it.

**Amendments this session made to the board.** This row's `files` column gained
`crate/src/kernel/geom/contain.rs` and `crate/src/kernel/geom/mod.rs` (where the
work landed). `TOOL-323`'s gained `contain.rs`, with the reason in its title:
the sum it corrects is no longer in `topology.rs`, and `contain.rs`'s module
header already carries the chord precondition and the pointer to item 4 of
`intersect.rs`'s arc-arm checklist — what is left for that row is the closed-form
sweep contribution as the stated contract plus the `> π` arc-edged-ring test.
`task.sh lint` is unchanged at its pre-existing single finding (`mint-stale
TOOL-327`, not this row's).

Suite: 2220 tests pass, 2 ignored (9 new in `contain.rs`: winding
independence, the reflex corner, the band's width and symmetry, **the band as
the caller's `join` rather than a constant**, non-finite point, non-finite
corner, the degenerate ring, the `Option` mapping, and a site-scale far-point
case). All eight `done` legs green.
