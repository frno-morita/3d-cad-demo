### TOOL-308 -- similarity_scale: pin the near-unity accepted stretch band and the returned-scale convention

Filed by ordinate.20260816-090521-454 on 2026-08-16 via `task.sh file` (TOOL-98),
from the 2026-08-16 mathematical/algorithmic-soundness evaluation (Tolerance &
numerics seat, seat concern B: MISSING PRECONDITION + TEST STRENGTHENING).

**The evidence.** `similarity_scale` (arc.rs:260-292) accepts through two gates
deliberately different in kind — a relative length gate (|Δl| ≤ linear·longest)
and an angular gate (1e-9). The accepted non-similarity envelope is a BOX in
deformation space 100× wider in stretch than in shear: a pure stretch
diag(1+d,1,1) is invisible to the angular gate and passes for any |d| ≤ 1e-7,
while shear shows in the angular gate at FIRST order. Two boundary facts are
unpinned: (i) the returned scale is `lens[0]` — the FIRST column, not a mean —
so within the accepted stretch band the answer depends on column order by up to
1e-7 relative: diag(1+d,1,1) returns 1+d, diag(1,1+d,1) returns 1.0 (measured,
d=5e-8); a 90° rotation of the input changes the reported radius by half the
gate width. (ii) The existing tests (arc.rs:957-991) pin refusal of LARGE
non-similarities (2×, 0.5×, zero, NaN, 45° skew) and acceptance of exact
similarities, but NOTHING pins the near-unity accepted band — the measured
behaviour is unspecified by the suite.

**What done looks like.** (a) Pin acceptance of diag(1+5e-8,1,1) and refusal of
diag(1+1.5e-7,1,1); (b) the returned-scale convention stated in the doc comment
as deliberate (a similarity test, not a near-similarity projection); and either
assert the column-order sensitivity in a test OR switch the return to the mean
length so the answer is symmetric (additive change; the doc comment at
arc.rs:260-292 already owns the "two deliberately different tolerances"
contract this extends). The claimer picks; the panel leant mean-for-symmetry.

**What it must not do.** Must not change the angular gate (well-conditioned,
cross-product form as in `same_dir`) or tighten the length gate — the band's
WIDTH is a design choice; this row pins and names it, it does not re-decide it.

**The extension it leaves room for (D12).** None named — a convention pin, not
a seam. If a future caller needs a true near-similarity projection (mean,
Frobenius-optimal), that is a new function beside this one, not a change to it.
