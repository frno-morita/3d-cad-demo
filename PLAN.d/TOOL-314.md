### TOOL-314 -- Arc-arm design note: deviation extremum candidates must carry a per-carrier proof … done 2026-08-17

Filed by ordinate.20260816-090521-454 on 2026-08-16 via `task.sh file` (TOOL-98),
from the 2026-08-16 mathematical/algorithmic-soundness evaluation (Geometry &
predicates seat, T-D; the answer to "does drape's densification already carry
the arc-safe shape").

**The evidence.** drape.rs's densification is the correct arc-safe SHAPE in the
wrong domain: `densify_span` cuts at `worst_deviation`'s peak rather than the
midpoint (drape.rs:339-345, with the measured z = c·xy midpoint-stall
counterexample), termination is an arithmetic budget derived from crossed-cell
count, exhaustion refuses, and
`densification_terminates_and_every_chord_hugs_the_surface` (drape.rs:557) is
exactly the universally-quantified assertion shape TOOL-307 wants for arcs. The
transferable recipe: count = closed-form bound → sample → measure deviation at
analytic extremum candidates → refine/refuse. BUT its candidate set is provably
exact only for a BILINEAR patch against a straight chord (deviation quadratic in
the span parameter, extrema at crossed grid lines and span midpoints —
drape.rs:391-398, terrain.rs:517-523's closed-form vertex). The arc arm's
extremum is a DIFFERENT theorem: deviation of a circular arc from its chord
peaks at the arc's angular midpoint — closed form, one candidate, provably the
max. Copying drape's candidate set literally into the arc arm would import a
soundness gap. The existing pre-refusal of the arc case at tess.rs:2205
(`TessError::CurvedEdge`) is the fail-closed entry point any refine route
already has.

**What done looks like.** A design note (doc-only) at the arc arm's future home
— tess.rs's chord-budget header or intersect.rs's precondition checklist —
stating: every carrier's densification/tessellation must name its extremum
candidates WITH a proof for that carrier family (bilinear: quadratic-extremum
theorem, recorded; arc: angular-midpoint theorem, one line); "the shape yes,
the candidate set no" with the citations above.

**What it must not do.** Must not build `FlatEdge::Arc` (TOOL-304's preconditions
and this note are its inputs, not its implementation). Doc-only.

**The extension it leaves room for (D12).** The arc arm itself, and any future
carrier (NURBS) — each must add its own proved candidate set, which is the
obligation this note writes down.

**Amended by the implementation (senja.20260817-192344-9e3, 2026-08-17).** One
premise above was too generous and is corrected in the note rather than
repeated by it. The drape's candidate set is **not** "exact for bilinear": it
is exact for a span lying inside ONE cell, where the deviation is a quadratic
vanishing at both ends and the midpoint is provably its extremum. A span that
crosses grid lines has a piecewise-quadratic deviation whose per-piece extremum
is at that piece's own stationary point, so the set under-measures — by at most
5/4, attained — and the sibling producer of the same band
(`crate/src/kernel/ops/terrain.rs#fn chord_deviation`) already evaluates that
vertex in closed form, so the two have diverged. The repair is a code change
and is filed as TOOL-408. Also refuted in passing: the `z = c·xy`
midpoint-cut stall recorded at `crate/src/kernel/ops/drape.rs#fn densify_span`,
which cannot happen (bisecting a symmetric quadratic quarters it) and does not
reproduce — peak-cut and midpoint-cut emit the identical 257 corners on that
fixture. The arc half of the row stands exactly as filed.
