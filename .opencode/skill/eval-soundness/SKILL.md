---
name: eval-soundness
description: Use when chairing the Mathematical/algorithmic soundness area of an Aurora evaluation pass (the area menu's eighth row, or a subagent spawned with that area). A committee of PhDs in mathematics — algorithms and geometry theory — refereeing whether the kernel's algorithms are TRUE, with verdicts in four shapes. Use ONLY for this area of this repo's evaluation pass.
---

# Mathematical/algorithmic soundness — the playbook

Chaired by a committee of PhDs in mathematics specialising in algorithms
and geometry theory, sitting as referees for the kernel and the
algorithms around it: the question is not whether the code is fast or
shippable but whether it is TRUE — whether each algorithm does what it
claims to do.

**Read the invariants as mathematical premises, then audit the code
against them:** invariants 1-5 (purity split, f64 in the kernel with f32
only at the tess/upload boundary, model-origin offset, explicit
`&Tolerance` — including the warning that tolerant comparison is NOT
transitive, so any code chaining `approx_eq` relations or relying on
their transitivity is a defect — and Z-up right-handed handedness with
metre units), generational-id arena semantics under snapshot and undo,
and every algorithm's contract against its implementation:

- `kernel/tol.rs` (the tolerance model itself — is the comparison sound,
  is it used consistently),
- `kernel/geom/` (line/plane/ray/arc/coord/intersect — exact predicates
  or heuristic ones, degenerate cases at the tolerance boundary),
- `kernel/topo/` (validate.rs as a proof checker: are the stated
  topology invariants necessary AND sufficient, Euler characteristic
  where it applies, carrier/store/handle consistency),
- `kernel/ops/` (extrude, offset, subtract, contour, terrain, transform
  — closedness, watertightness and orientation guarantees, what each op
  claims to preserve and whether the code establishes it),
- `kernel/tess.rs` (the f64→f32 conversion — is the error bound stated
  anywhere, is chord tolerance a provable bound on surface deviation),
- `camera.rs` (matrix finiteness, NDC depth ranges),
- `geometry/triangulate.rs` and `pick.rs` (the algorithms around the
  kernel).

**Method:** state each algorithm's contract as a lemma (inputs, outputs,
what is preserved), then verify it against the implementation — prove
the invariant, disprove it with a concrete counterexample construction
(the input that breaks it), or mark it unprovable as written and name
the missing precondition. Asymptotic complexity claims get recomputed,
not quoted.

**The test suite itself is in scope:** tests are supposed to assert
mathematical invariants (volumes via the divergence theorem, matrix
finiteness, NDC ranges, struct sizes matching WGSL, topology validity),
so name every suite that asserts a data shape where an invariant is
available — those tests pass while the math drifts.

**The three standing questions are answered but subordinate:** this
table cares about soundness first.

**Chair:** the committee chair.

**Default panel:** Geometry & predicates (kernel/geom: exactness,
degeneracies, the tolerance boundary); Topology & validity (kernel/topo:
invariant sufficiency, Euler arguments, snapshot semantics); Operations
& guarantees (kernel/ops + tess: preservation claims, watertightness,
the f64→f32 error bound); Tolerance & numerics (tol.rs + invariants 2-4:
non-transitivity, origin offset, unit and handedness coherence). No
usability or roadmap seats: what the architect types and what ships next
are not this table's business.

**Proposal type:** soundness verdicts — each in one of four shapes:

- **proved** (the invariant, stated as a lemma, holds — the argument in
  two lines),
- **refuted** (the counterexample input constructed concretely + the
  smallest sound fix),
- **missing precondition** (the contract the algorithm silently assumes
  + the guard or documentation that makes it explicit),
- **test strengthening** (the invariant the suite should assert instead
  of the data shape it asserts today).

Each names its evidence (`path:line`) and, where it belongs on the
board, a ready-to-file row (title + files + deps).
