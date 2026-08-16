### TOOL-323 -- Sweep-plus-chord winding correction for ring containment: pcurve-fed rings (`crate/src/kernel/topo/topology.rs#fn heightfield_loop_fan_volume`) sum CHORD angles, so a curved edge spanning more than pi about the query misclassifies before any FlatEdge guard sees it -- name and reserve the correction the FlatEdge D12 checklist (`crate/src/kernel/geom/intersect.rs#enum FlatEdge`) already lists; arc edges exist in test fixtures today (`crate/src/kernel/ops/section.rs#fn a_curved_edge_is_refused_by_name`, `crate/src/kernel/ops/subtract.rs#fn a_curved_edge_is_refused`, `crate/src/kernel/ops/transform.rs#fn arc_edged_solid`)

Filed by evaluator on 2026-08-16 via `task.sh file` (TOOL-98) — the
math-soundness panel (Geometry & predicates seat), chair-verified.

**The evidence.** The ring predicates sum per-edge angles of CHORDS
(endpoint-to-endpoint vectors), e.g. `crate/src/kernel/topo/topology.rs#fn ring_contains`'s
`a.perp_dot(b).atan2(a.dot(b))` over pcurve endpoint pairs
(`crate/src/kernel/topo/topology.rs#fn heightfield_loop_fan_volume`). For a `Curve::Arc` edge the true contribution is the
arc's SWEEP about the query, which differs from the chord angle by up to the
arc's own span; an edge spanning more than π about the query misclassifies
outright. Arc edges are minted in test fixtures TODAY —
`crate/src/kernel/ops/section.rs#fn a_curved_edge_is_refused_by_name`, `crate/src/kernel/ops/subtract.rs#fn a_curved_edge_is_refused`,
`crate/src/kernel/ops/transform.rs#fn arc_edged_solid` — while production builders still
refuse them (`crate/src/kernel/ops/extrude.rs#fn ring_corners`'s `CurvedProfileEdge`), so the misclassification
is one un-reserving away from production. The FlatEdge design already lists
the correction in its D12 checklist
(`crate/src/kernel/geom/intersect.rs#enum FlatEdge`); this row names and reserves
it at the predicate level. The Geometry seat's strategy verdict stands behind
the sequencing: FlatEdge is the choke for CROSSING predicates (TOOL-310's
routing), but the ring walkers never construct a FlatEdge — they need the
correction at the sum itself.

**What done looks like.** The deduplicated `ring_contains` (TOOL-322) gains a
documented reservation: where a ring carrier is curved, the per-edge angle
contribution is the carrier's sweep about the query (closed form for an arc:
the angular span of the arc as seen from `p`), not the chord angle. Today's
line-only callers are unchanged; the reservation is stated as the contract a
curve-aware ring must satisfy, with one test exercising a synthetic arc-edged
ring spanning > π about an interior query (constructible in-fixture today via
the same `add_edge(.., Curve::Arc, ..)` path the three fixtures use). If the
claimer's read of the tree says the correction is implementable now rather
than reserved, implementing it is in scope and the reservation becomes the
doc.

**What it must not do.** Do not un-reserve `CurvedProfileEdge` in extrude or
any producer — that is a product decision far beyond this row. Do not touch
the FlatEdge crossing machinery (TOOL-310/314 own it). Do not change
line-only behaviour: the chord sum is exact for lines, and every production
ring is line-only today.

**The extension it leaves room for (D12).** This row IS the extension seam:
naming the sweep contribution in the predicate's contract is what lets a
future phase un-reserve curved edges without re-litigating containment. D12
is satisfied by the reservation itself.
