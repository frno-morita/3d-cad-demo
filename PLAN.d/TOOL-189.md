### TOOL-189 -- terrain.rs chord_deviation: sample the exact quadratic vertex per span, not the midpoint. Chord-minus-bilinear on one span is exactly quadratic in the chord parameter, so three samples determine it; the midpoint sample under-reads the true vertex by a measured 1.25-1.33x (exhaustive over admissible sample triples; committee-corrected constants 2x/4x/9-8 were all family-dependent over/underestimates), so a chord whose true deviation is in (join, ~1.3*join] false-passes the terrain builder's on-surface gate. Evaluate the vertex t* in closed form from the three samples already computed, clamp into the span, evaluate when interior. Fixture: an asymmetric span whose true vertex is 1.3e-5 while the midpoint reads 9.75e-6 (must refuse; today accepts). 2026-08-14 math committee (numerics seat) ... done 2026-08-14

Filed by parhelion.20260814-175830-542 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `chord_deviation`
(`crate/src/kernel/ops/terrain.rs`, the `ts.windows(2)` loop) sampled each
span at `t0`, the midpoint and `t1` and took the max. On one span the chord
is linear and the bilinear interpolant restricted to the straight chord is
quadratic, so the deviation is exactly quadratic in the chord parameter —
and a quadratic's vertex is the midpoint only when the span is symmetric.
An asymmetric span (endpoint readings tipped off equality, which an
interior grid-line crossing's float accumulation supplies) puts the true
maximum at the vertex, which the midpoint under-reads by up to 4/3
(measured, exhaustive over admissible sample triples). A chord whose true
deviation sits in (`join`, ~1.3·`join`] therefore false-passed the terrain
builder's on-surface gate.

**What done looks like.** The span loop still samples `t0`, `tm`, `t1`,
then recovers the vertex in closed form from those three readings —
`t* = tm + (t1 − t0)·(d0 − d1) / (4·(d0 − 2·dm + d1))` — and evaluates it
when interior (a zero denominator is a straight or flat span, whose maximum
the three samples already hold). The regression net is a direct unit on
`chord_deviation`: cell 1×1 m, samples 0,0,0,2e-5, chord (0,0)→(1,1) with
za = 0, zb = 3e-5, so the deviation is q(s) = 3e-5·s − 2e-5·s², all three
samples reading exactly `join` = 1e-5 while the true vertex is 1.125e-5 at
s = 0.75. The old sampler returns 1e-5 and false-passes; the vertex
evaluation returns 1.125e-5 (> `join`, refuses). A builder-path corollary
pins the gate still refusing in the band (a metres-scale saddle whose
symmetric vertex is 1.3e-5).

**What it must not do.** Stays inside `chord_deviation`; no change to the
grid-line crossing collection, the `Tolerance` contract, or the
`ChordOffSurface` diagnosis shape. The closed form assumes the deviation is
quadratic through the three samples — true when |q| has no zero-crossing
inside the span; a kinked span (deviation straddling zero) is recovered
only up to the kink geometry, which is still no worse than the midpoint
alone and bounded by the branch vertices. No new dependency, f64 throughout
(invariant 2), `&Tolerance` threaded by the caller unchanged (invariant 4).

**The extension it leaves room for (D12).** None named — the change is a
local strengthening of an existing sampler, and the simpler design (closed
form on the three samples already computed, no extra surface evaluations
beyond the one interior vertex) wins. The one-shaped gap that remains (an
interior abs-kink) is a candidate for a follow-up only if a real survey
produces it; the exhaustive measurement says the kink-free family covers
the false-pass band the committee flagged.
