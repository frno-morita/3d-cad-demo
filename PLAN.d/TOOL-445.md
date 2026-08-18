### TOOL-445 -- Band-edge walk harness for subtract graded refusals (creates crate/tests/subtract_band_walk.rs): step fixtures across Grazing/Indeterminate/CoplanarFaces band edges in power-of-two epsilons, assert the verdict flips exactly once and monotonically -- TOOL-303 dead-zone-walk pattern applied to the boolean -- done 2026-08-18 (`polaris.20260818-073041-75f`)

Filed by svalbard.20260818-060709-493 on 2026-08-18 via `task.sh file` (TOOL-98).
Implemented by polaris.20260818-073041-75f on 2026-08-18.

**The evidence.** `subtract`'s three graded refusals each compare a measured
distance against `Tolerance::join`, at three different sites in three
different frames: `crate/src/kernel/ops/subtract.rs#fn check_coplanar_except`
(a tool face's ring points against a host face's plane; `CoplanarFaces`),
`crate/src/kernel/ops/subtract.rs#fn classify` via `Body::holds` /
`shell_contains_point` (a vertex against the other solid's boundary;
`Indeterminate`), and `crate/src/kernel/ops/subtract.rs#fn crossing_decided`
via `Body::covers` / `ring_contains` (a pierce point against a face's rings;
`Grazing`). Until this row, the in-file tests pinned one point per band
(`a_flush_tool_is_refused`, `a_tool_whose_corner_grazes_a_face_is_refused`,
`a_cut_grazing_a_face_boundary_is_refused` — each a single `join/2`-scale
fixture), so nothing asserted the property that makes a graded refusal usable
at all: that backing the geometry away from the boundary flips the verdict
refused -> accepted exactly once. Tolerant comparison is not transitive
(`AGENTS.md` invariant 4), and more than one site can measure one fixture —
measured while building the walks: the coplanar pocket's in-band refusal
actually fires from `Eruption::detect`'s decided-overlap arm (payload
`distance: 0.0`, the overlap decision, not the stray), and the grazing wedge's
host-edge crossings measure the same `d` as `d * sqrt(1.25)` in the slant
faces' frames — so single-point tests could all pass while the sites
disagreed about where the band edge IS.

**What done looks like.** `crate/tests/subtract_band_walk.rs` walks one
fixture family per variant across `d = join * 2^k`, `k in -4..=3` (exact
binary scalings; the floor `join/16` stays above `linear`, so exactly one band
edge lies in the walked range — below `linear` is TOOL-303's own dead zone,
not this walk's): a 1 m box sunk `d` below the host's top plane
(`CoplanarFaces` -> pocket, volume `64 - d`), a ridge prism dipping `d` into
the top face (`Indeterminate` -> V-groove, volume `64 - d^2/(1+d)`), a
through-prism whose corner stops `d` short of the `x = 4` side face
(`Grazing` -> triangular through-hole, volume `62 + 2d`). Per step
(`crate/tests/subtract_band_walk.rs#fn walk`): every `d <= join/2` refuses
with the family's own variant (payload inside the band contract
`distance <= join`, and the `Indeterminate` vertex resolving to the parked
apex), every `d >= 2*join` accepts with `validate_solid` clean and the
closed-form volume to `1e-11`, every refusal leaves both operands
bit-identical in volume and valid ("nothing is built until everything is
checked"), and the whole sequence is `refused+ accepted+` with exactly one
flip. The knife-edge step `d = join` is deliberately constrained only by
monotonicity — the kernel compares recomputed distances (`4 - fl(4 - join)`
lands an ulp above `join`), so the walk pins the sequence's shape, never
which side that one step lands on. Measured at implementation: all three
families accept at exactly `d = join`, i.e. every site decided the knife edge
the same way. Suite green: 3 new tests, 2277 total (3 ignored), all four
`check:core` legs.

**What it must not do.** Must not touch kernel source: the harness is an
observer of `subtract`'s existing bands, and a walk that needed a kernel edit
to pass would be reporting a defect, not pinning a contract (file that as its
own row). Must not pin the `d = join` verdict or any payload's firing site —
`Eruption::detect` vs `check_coplanar_except` ordering and the graze's
measuring frame are the kernel's own business; asserting them would turn an
internal reordering into a red suite. Must not reuse one `Topology` across
ladder steps (an accepted step mints a result solid whose leftovers would
shadow the next step's question). Must not walk below `linear` — that crosses
a second band edge and the single-flip assertion becomes false for a reason
unrelated to `subtract`.

**The extension it leaves room for (D12).** More graded refusals: the walk
driver is generic over (fixture builder, refusal check, volume closed form),
so when plane/heightfield booleans land (`NonPlanarFace`'s named follow-up)
or `SectionOffFace`'s chord-vs-ring band gets its own fixture, a fourth
family is one function plus one `#[test]`, not a new harness. The ladder
helper takes `join` as a parameter for the same reason: a retuned default
tolerance moves every walk with it.
