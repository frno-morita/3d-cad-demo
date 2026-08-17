### TOOL-304 -- Name the chord precondition on every 2D/3D containment/crossing predicate (doc-only); qualify "certifies a sphere" … done 2026-08-16

Filed by ordinate.20260816-090521-454 on 2026-08-16 via `task.sh file` (TOOL-98),
from the 2026-08-16 mathematical/algorithmic-soundness evaluation (chair P1,
enlarged by the Geometry & predicates and Topology & validity seats).

**The evidence.** Every 2D/3D containment/crossing predicate reads its rings as
**chords of straight edges**, and for arcs that assumption is false — an arc
bulging across a boundary between its corners while both corners stay inside is
invisible to all of them. The assumption hides in NINE places, not four:
`validate.rs`'s three traversals (`polygon_contains_point` ~1786-1816,
`rings_cross` ~1655-1690, `ring_self_crosses` ~1692-1746), `shell_contains_point`
(~878-935, refusal band follows the vertex-bounded chord hull), the `flat_edges`
choke point (~1761-1765 — where the chord enters; arc edges are ALREADY built
today by `crate/src/kernel/ops/section.rs#fn a_curved_edge_is_refused_by_name`, `crate/src/kernel/ops/subtract.rs#fn a_curved_edge_is_refused`, `crate/src/kernel/ops/transform.rs#fn arc_edged_solid`), extrude's
`ring_contains_point` (~1097), subtract's `ring_contains` (~2099),
**`crate/src/kernel/topo/topology.rs#fn ring_contains`'s fourth signed-angle-sum copy** (fed by pcurve endpoints —
arc-exposed TODAY, its comment already says "the day two modules share it is the
day it moves to geom"; there are now four), and **`crate/src/kernel/ops/terrain.rs#fn edges_cross_strict`'s then-hand-rolled
two-valued crossing predicate** (no `join` band at all — resolves near-touches
on float sign noise in a producer; TOOL-310 since routed it through
`geom::intersect::edges_cross`, which is that predicate gaining the band). Also: `crate/src/kernel/topo/validate.rs#pub const fn genus` and ~1137-1141
say χ=2 + checks "certifies a sphere" — true of the abstract complex; the
EMBEDDING is not checked (TOOL-305's counterexample passes the whole validator).
And the guard asymmetry: `crate/src/command/tools/trim.rs#fn commit`'s irrefutable `let DrawnCurve::Polyline` is
a COMPILE tripwire; extrude's `CurvedProfileEdge` is a runtime `Err` a future
author lifts silently (TOOL-313 audits this).

**What done looks like.** One line at each of the TWO remaining unlanded sites:
`crate/src/kernel/ops/terrain.rs#fn edges_cross_strict` gains the bandless-crossing
caveat ("no `join` band — near-touches resolve on float sign noise in a
producer"; written when the predicate was the raw straddle — TOOL-310 since
routed it through `geom::intersect::edges_cross`, making the caveat history),
and `crate/src/kernel/topo/validate.rs`'s genus docs gain the
qualification "certifies the abstract complex; embedding is not checked".
Doc-only; no behaviour change. The SET-naming of the four signed-angle-sum
copies is TOOL-322's, conditioned on its dedup disposition. The other seven
sites are landed (TOOL-306 WIP `f392f90`, TOOL-201, pre-existing 0.4m header).

**What it must not do.** Must not implement the arc arm — this names the
assumption so the day `CurvedProfileEdge` is un-reserved the lie fails loudly at
review. Must not touch the predicates' logic. Must not duplicate TOOL-310
(terrain's routing change is a code fix; this row is terrain's doc half only).
Must not re-scope back to nine sites: the 2026-08-16 evaluation measured seven
of nine already landed. Must not duplicate TOOL-322's SET-naming decision.

**The extension it leaves room for (D12).** The `FlatEdge::Arc` arm itself —
the five preconditions at `crate/src/kernel/geom/intersect.rs` are the checklist this row's doc
lines point at.
