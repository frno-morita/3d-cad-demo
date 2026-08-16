### TOOL-307 -- Sagitta bound tested universally: dense deviation scan over the arc carrier AND a varying-curvature family; name the CURVATURE_PROBES gap ... done 2026-08-16

Filed by ordinate.20260816-090521-454 on 2026-08-16 via `task.sh file` (TOOL-98),
from the 2026-08-16 mathematical/algorithmic-soundness evaluation (chair P2,
sharpened by the Geometry and Tolerance seats).

**The evidence.** `ChordBudget::segments_for` states the C² chord-deviation
bound `n = ceil(s·√(max|r''|/(8b)))` (tess.rs:253-266) — a theorem for C² curves
— but the suite pins it only at carriers of CONSTANT curvature: the arc case
(max|r''| = radius exactly, worst deviation 0.95 mm on a 1 m quarter-arc at 18
chords, tess.rs:262-266) and nothing else. An arc-only universal test pins the
closed form again, not the bound — it would not catch a factor-of-8 slip (the 8
"optimised" to a 2) for any carrier except an arc. And `CURVATURE_PROBES = 9`
(tess.rs:304-310) samples max|r''| at nine parameters: a curve whose true
maximum curvature falls BETWEEN probes gets a count computed from an
under-estimate, and the bound is then conservative only up to the sampling gap —
currently only prose in the module header ("not a guarantee").

**What done looks like.** (1) A dense deviation scan: for `Arc` at several
radii/sweeps tessellated at `ChordBudget::DEFAULT`, assert max deviation of
every emitted chord from the true circle ≤ budget — the universally-quantified
form. (2) The same scan over a VARYING-curvature carrier with analytically
known max|r''| (a Bézier or clothoid-ish test curve; build the minimal test
carrier, not a production one) — the assertion shape drape.rs:339-345 uses
(measure at analytic extremum candidates; the arc's extremum is its angular
midpoint, closed form). (3) The `CURVATURE_PROBES` sampling gap stated as a
written precondition on `segment_count`'s contract. One line naming
tess.rs:61-69 as the standing obligation for future carriers, so the new test
is not later cited as having retired it.

**What it must not do.** Must not build a NURBS carrier for production — the
varying-curvature curve is test apparatus. Must not change `segments_for`'s
formula (the bound is proved; the SUITE's gap is the finding).

**The extension it leaves room for (D12).** The NURBS carrier itself — this
row's test shape (quantify over a family, measure at proved extrema) is the
contract that carrier's tessellation must satisfy first.
