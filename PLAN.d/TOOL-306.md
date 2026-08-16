### TOOL-306 -- State and test the chord-hull precondition on the 3D containment sampler (thin-wall known-gap test) -- done 2026-08-16 (`moonbow.20260816-184633-869`)

Filed by ordinate.20260816-090521-454 on 2026-08-16 via `task.sh file` (TOOL-98),
from the 2026-08-16 mathematical/algorithmic-soundness evaluation (Topology &
validity seat, T-A).

**The evidence.** `shell_contains_point`'s refusal band is measured against the
shell's vertex-bounded CHORD hull (`loop_polygon` is corners only,
topology.rs:669-674), and `probe_vertices` (validate.rs:843-858) reads `None`
(refusal) as no evidence. Concrete adversarial input: a wall of thickness
t ≤ 2·join() (~20 µm at defaults) with void probe vertices placed on the wall's
mid-surface — every probe vertex is within `join` of SOME face (near, far, or
both), `face_covers_point` confirms the projection is on the trimmed face,
`shell_contains_point` returns `None` at every corner, and the void reports
CLEAN whatever it does. The refusal-limit is sound for planar shells only
because a plane's chord hull contains the face — a precondition, not a theorem.
Also `shell_bounds` (validate.rs:862-871) bounds VERTICES and admits it
under-bounds an arc shell: the `boxes_apart` early-exit (~818-822) is exact
today (planes only) and becomes an unsound skip the day an arc-bounded shell
exists (D17), silently losing defects.

**What done looks like.** (1) One contract line on `shell_contains_point`: the
refusal band follows the vertex-bounded chord hull. (1b) One contract line on
`face_covers_point` (validate.rs:977, beside "Through the surface, never
through an assumed plane") — folded in from the 2026-08-16 math-soundness
panel (Topology & validity seat, P5): "On a heightfield face the band and the
foot are both measured against the **seeded cell's** local foot
(carrier.rs:668-676): a probe displaced laterally past a ridge is answered
against the cell the seed chose, `Some`, never refused — the refusal band is
local to the seed, and a cross-ridge containment answer is the seeded cell's
own." The test half of that contract is TOOL-321 (deps this row). (2) A test
carrying the thin-wall adversarial input asserting TODAY'S clean verdict,
explicitly marked `// known gap: refusal-limit; see validate.rs:84-92` — so
the day a sampler strengthening lands, the test is the thing that changes,
loudly. (3) One line on `shell_bounds`: vertex bounds under-bound arc shells;
the `boxes_apart` skip is exact for planar shells only.

**What it must not do.** Must not strengthen the sampler — this row pins and
names TODAY'S behaviour so a future change is loud, and no more. The doc half
overlaps TOOL-304's predicate contracts; this row owns the sampler's band
comment and the test, 304 owns the predicate-contract lines.

**The extension it leaves room for (D12).** The arc-aware sampler (D17's
cylindrical surfaces) and TOOL-312's offset-probe sidedness check, which
depends on this row's stated contract.
