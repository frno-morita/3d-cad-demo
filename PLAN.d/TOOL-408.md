### TOOL-408 -- drape.rs worst_deviation: add the per-piece closed-form vertex terrain.rs already computes, so the bilinear candidate set is exact -- today a crossing span under-measures by up to 5/4 (attained), so an accepted chord can sit 1.25*join off the surface

Filed by senja.20260817-192344-9e3 on 2026-08-17 via `task.sh file` (TOOL-98),
out of TOOL-314's per-carrier candidate-set proof (doc-only, so the repair could
not ride it).

**The evidence.** `crate/src/kernel/ops/drape.rs#fn worst_deviation` measures
the chord's vertical deviation at every crossed grid line plus each crossed
span's midpoint, and the recursion accepts when every candidate is within
`join`. That set is exact only for a span lying inside ONE cell: there the
deviation is `k·(t − ta)·(tb − t)`, symmetric, so the midpoint IS the extremum.
A span that crosses grid lines has a piecewise-quadratic deviation, nonzero at
the interior breakpoints, and a piece's extremum sits at that piece's own
stationary point, which coincides with its midpoint only when the deviation is
equal at the piece's two ends. Writing one piece as `A + B·u + C·u²` over
`u ∈ [−h/2, h/2]`, the candidates read `|A|` and the two ends while the true
interior extremum is `|A − B²/(4C)|`; their ratio is maximised at `B = −2A`,
`C = −4A`, giving exactly **5/4** (derived, then confirmed numerically as the
supremum, 2026-08-17). So an accepted chord can sit `1.25·join` off the surface
vertically — the contract says `join`. Measured under-measure on 400 random
rough grids: up to 1.15×, with the true peak displaced a tenth of the span.
No accepted chord past `join` was observed in 460 random and swept
configurations (worst 0.999×), because acceptance usually drives spans below
one cell — which is why this has never surfaced as a defect and why it needs a
pin, not just a fix. The sibling producer of the same band already does it
right: `crate/src/kernel/ops/terrain.rs#fn chord_deviation` fits the piece's
quadratic through its three samples and evaluates the vertex in closed form,
`t* = tm + (t1 − t0)·(d0 − d1) / (4·(d0 − 2·dm + d1))`, adding it only when it
is interior. The two producers of one band have diverged.

**What done looks like.** `worst_deviation` adds each piece's closed-form
vertex to its candidate set — terrain's expression, guarded the same way (a
zero denominator is a straight or flat piece whose ends and midpoint already
hold the maximum; an exterior vertex is dropped rather than clamped, since
clamping re-reads an endpoint) — and its doc drops the `5/4` paragraph in
favour of "exact for the bilinear carrier". Plus the pin the fix earns: a test
whose chord crosses at least one grid line on an asymmetric rough cell pair,
asserting the accepted chords' deviation against a DENSE independent scan
(`densification_terminates_and_every_chord_hugs_the_surface`'s 33-sample
`subs` measurement is the existing shape) and failing on today's code. Suite
green, all four `check:core` legs.

**What it must not do.** Must not change the cut policy, the budget
(`8·(crossings + 1)`), the vertical measure or the refusal vocabulary —
`DrapeError::ProjectionFailed` on exhaustion is the contract. Must not move
the candidate set into `terrain.rs` or factor a shared helper: that file is
another row's, and the two call sites answer different questions (a producer's
gate against a densifier's refinement). Must not widen the tolerance to make
today's numbers legal: the point is that `join` means `join`. Must not touch
`crate/src/kernel/tess.rs` — TOOL-314's obligation section already cites this
row and needs no edit when it lands, only the `5/4` sentence deleted from
drape's own doc.

**The extension it leaves room for (D12).** A non-bilinear heightfield
interpolant (bicubic is the named one for smooth terrain) makes the per-piece
deviation cubic or higher, where three samples no longer determine the
extremum. Keeping the vertex computation local to the piece — an interval plus
its own samples — is what lets that carrier substitute its own root-finder
without the recursion, the budget or the refusal changing.
