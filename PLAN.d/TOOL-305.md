### TOOL-305 -- Reject a face loop whose hole ring is coincident with its outer boundary (material region empty) -- done 2026-08-16 (`electrojet.20260816-190224-048`)

Filed by ordinate.20260816-090521-454 on 2026-08-16 via `task.sh file` (TOOL-98),
from the 2026-08-16 mathematical/algorithmic-soundness evaluation (Topology &
validity seat, T-B; the pass's sharpest REFUTED verdict).

**The evidence.** Concrete counterexample that passes the ENTIRE validator
today: host box [0,10]³; cap face z=10 with outer loop the [0,10]² square and
TWO hole loops — hole A the square [4,6]², hole B the square [0,10]² COINCIDENT
with the outer loop. Every check fails open: hole-B's corners sit ON boundary
edges so `polygon_contains_point` refuses (None, band ≤ join) and
`any_corner(.., false)` at validate.rs:~1649-1653 reads refusal as no evidence;
`rings_cross` returns false because coincident edges are
`Crossing::Indeterminate`, not `Crosses` (the documented fail-open,
validate.rs:94-102); hole-vs-hole nesting A-inside-B is a LEGAL verdict; void
containment probes inside. Geometrically the face's material region (outer minus
holes) is EMPTY, a void standing on hole A is outside the solid it claims to be
a cavity of, the triangulated surface self-intersects along the whole cap
boundary — and `signed_volume` returns a plausible-looking number. Extrude
ALREADY refuses this profile (the plus-sign/L-plan/self-crossing measurements at
extrude.rs:1130-1147 are its siblings): producer strict, consumer silent, in the
dangerous direction.

**What done looks like.** A dedicated coincidence test in
`check_loop_containment`: if every corner of a hole lies within `join` of the
boundary ring AND the rings have equal signed area to tolerance, report a new
`Defect` (the face bounds no material). A test builds the counterexample above
and asserts the defect. Decidable with today's chord geometry — no Phase 6
machinery.

**What it must not do.** Must not weaken the legitimate fail-open on genuinely
undecidable near-boundary geometry (the Indeterminate convention keeps
legitimately-buildable geometry representable — this row closes only the
EXACT-coincidence case, which is never legitimate). Must not change extrude.

**The extension it leaves room for (D12).** Phase 6's general embedding check
(face-face intersection); this row is the one embedding defect decidable today,
and its `Defect` variant is the shape the general check will reuse.

**Done 2026-08-16** (`electrojet.20260816-190224-048`). New
`Defect::FaceBoundsNoMaterial { face, boundary }`, raised by the new
`rings_coincident` helper at the head of `check_loop_containment`'s per-hole
traversal: every hole corner within `join` of the boundary ring AND signed-area
cancellation to `join × perimeter` tolerance (shoelace over the chord rings,
metres against metres — no area-against-length category error). Runs before the
corner and crossing tests, which is what closes the fail-open hole: the corner
test refuses on the band, the crossing test refuses on `Indeterminate`, and
only this exact coincidence is decidable there. The measured number was not the
plausible 96 m³ the brief predicted but **-40 m³** — the coincident ring
cancels the boundary exactly, leaving the small hole's void hanging under a cap
that is not there; the doc, header and variant all record the real figure. One
misfire on the way: the first implementation compared only corners and fired on
a hole drawn flush against the boundary inside the band (a false positive on
legitimate geometry, the exact failure this module's header warns about) — the
signed-area arm is what keeps the band refused rather than condemned.
`Defect`'s exhaustive-match audit found no other matcher needing the arm
(subtract.rs maps `Defect::to_string` once; persist names the enum, never
destructures it). `test_shapes::prism` accepted the counterexample unchanged.
Suite: 2001 lib tests pass, 2 ignored; all four `check:core` legs green. Also
shipped, as the `done` citations leg demanded: `PLAN.d/TOOL-346.md`'s own
evidence paragraph quoted the broken bare-basename citation of
`crate/src/geometry/draw.rs#fn outline` verbatim and so failed the very anchor
leg it documents — re-quoted at the resolving path form (stronger evidence:
it shows what the checker wanted).
