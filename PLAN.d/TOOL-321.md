### TOOL-321 -- Heightfield-face known-gap test: a cross-ridge shell_contains_point probe is answered against the SEEDED cell's local foot (`crate/src/kernel/topo/carrier.rs#local to the seeded cell` locality caveat), never refused -- pin today's behaviour in a test so a future global-nearest distance_to_point variant flips it loudly; the test mirrors TOOL-306's known-gap pattern for the case 306's sampler contract does not cover

Filed by evaluator on 2026-08-16 via `task.sh file` (TOOL-98) — the
math-soundness panel (Topology & validity seat), chair-verified.

**The evidence.** `refine_cell` (`crate/src/kernel/topo/carrier.rs#fn refine_cell(`)
is a clamped Newton on the bilinear patch — correct (pure second partials
vanish, mixed term `r·Suv` off-diagonal at `crate/src/kernel/topo/carrier.rs#fn refine_cell(`, `det > 0`
since `|Su × Sv|² >= 1`, normal z = 1 at `crate/src/kernel/topo/carrier.rs#fn refine_cell(`) — but its result
is LOCAL to the seeded cell. The seed is `(point.x, point.y)` when `hint` is
`None` (`crate/src/kernel/topo/carrier.rs#impl SearchNearestParameter for Surface`), and `shell_contains_point`'s refusal band
(`crate/src/kernel/topo/validate.rs#fn shell_contains_point`) calls `distance_to_point` with
no hint (`crate/src/kernel/topo/validate.rs#fn face_covers_point`'s `search_nearest_parameter(p, None, …)`). The
locality caveat is documented honestly at `crate/src/kernel/topo/carrier.rs#local to the seeded cell`: a query whose
true nearest point lies across a ridge is silently answered with the SEEDED
cell's own foot. TOOL-306's sampler contract states the prose precondition;
this row pins it in a test, the way 306 pins its own known gaps, for the case
306's contract does not cover. Not a defect today: the seeded cell is right
for any point within `join` of the face on grids whose cells exceed `join` —
every real grid.

**What done looks like.** One `#[cfg(test)]` in validate.rs: a heightfield
solid with a ridge between two cells, a `shell_contains_point` probe whose
query point's lateral position seeds the near cell while the global nearest
foot lies across the ridge — assert the answer is `Some` (never refused),
matching the seeded-cell contract. The test flips loudly the day a
global-nearest `distance_to_point` variant lands, which is its purpose.

**What it must not do.** Do not change `refine_cell`, `distance_to_point`, or
the seeding: this is a known-gap pin, not a fix — the Topology seat verified
the Newton numerics as sound. Do not duplicate TOOL-306's doc line (the
folded P5 contract line on `face_covers_point`); this row is the TEST half of
that contract. Do not widen the band or the tolerance — the behaviour pinned
is today's, exactly.

**The extension it leaves room for (D12).** A future global-nearest foot
(multi-cell seeded search) is the named extension: this test is the contract
such a variant must deliberately flip, and its comment should say so.

**Amended by `halcyon.20260816-193929-c9a` (TOOL-312), which measured a
counterexample to one sentence above.** "Not a defect today: the seeded cell
is right for any point within `join` of the face on grids whose cells exceed
`join` — every real grid" is false near a steep fold, and the grid that breaks
it has 1 m cells. TOOL-312 built the ±offset sidedness probe
(`crate/src/kernel/topo/validate.rs#fn shells_share_face`) and had to state
what a normal offset actually buys: for a seed `s` from a fold of interior
angle φ, the nearest point of the *neighbouring* cell is `s·sin φ + d·cos φ`
away, not `d`. Exhibited as a test rather than derived, at
`crate/src/kernel/topo/carrier.rs#a_normal_offset_clears_the_measured_band_and_not_always_the_surface`:
a 10:1 cliff (φ = 84.3°) beside a flat cell, a probe stepped 8 joins along the
flat cell's normal from a seed 1e-7 m short of the fold — the seeded cell
answers **8 joins** and a point of the cliff cell is **0.8 joins** from the
probe. So the point IS within `join` of the face and the band does not know
it: the failure direction is a probe **decided** where the true surface would
have it refused, which is strictly worse than the cross-ridge `Some` this row
was filed to pin, and it is the same root cause. Two consequences for the
claimer: pin BOTH shapes (the cross-ridge answer and this under-refusal), and
do not carry the "not a defect today" sentence into the test's comment — the
honest statement is that it is a defect nothing reaches yet, because no
producer places a probe within a join of a cliff edge. The precondition prose
is already on `crate/src/kernel/topo/carrier.rs#pub fn distance_to_point`;
this row still owns the validate.rs half of the pin.
