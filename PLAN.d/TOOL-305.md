### TOOL-305 -- Reject a face loop whose hole ring is coincident with its outer boundary (material region empty)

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
