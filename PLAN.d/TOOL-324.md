### TOOL-324 -- check_collapse doc: record that signed collapse length == Euclidean length EXACTLY for mitred output -- both endpoints of every result segment sit at signed distance d from their carrier (miter invariant, `crate/src/kernel/ops/offset.rs#fn miter`), so the step component along the segment is d-d == 0 identically and Cauchy-Schwarz is saturated by construction, retiring the signed-vs-Euclidean narrowing TOOL-303's verdict carried

Filed by evaluator on 2026-08-16 via `task.sh file` (TOOL-98) — the
math-soundness panel (Operations & guarantees seat), chair-verified.

**The evidence.** TOOL-303 (`468e97f`) aligned offset's collapse refusal
(`crate/src/kernel/ops/offset.rs#fn check_collapse`: `length <= max(linear, join)`
on the SIGNED projection `step.dot(along[segment])`, `crate/src/kernel/ops/offset.rs#fn check_collapse`) with
extrude's Euclidean degenerate refusal. The chair's verdict carried one
narrowing: `|signed| <= Euclidean` by Cauchy-Schwarz, so a Euclidean-short
segment whose projection clears `join` was "unconstructible-or-unproved". The
Operations seat CLOSED the question: every interior corner of a result
segment comes from `miter` (`crate/src/kernel/ops/offset.rs#fn miter`), whose doc invariant places
the point "at signed distance `distance` from both carriers"
(`crate/src/kernel/ops/offset.rs#fn miter`); the closed arm (`crate/src/kernel/ops/offset.rs#fn miter`) and open-chain arms
(`crate/src/kernel/ops/offset.rs#fn offset`) are the same carrier offset. Hence BOTH endpoints of
result segment `i` sit at height exactly `d` above carrier `i`, the step's
component along `left[i]` is `d − d ≡ 0` for arbitrary turn angles, and the
orthonormal `plane_frame` lift (`crate/src/kernel/ops/offset.rs#fn plane_frame`) preserves the
identity. Numeric check across turn pairs including (−179.9°, 45°) and
(1e-6°, 1e-6°): perpendicular residual 0.000e+00, signed == Euclidean to
machine epsilon. So the square-collapse test family (`crate/src/kernel/ops/offset.rs#fn a_result_segment_in_the_linear_join_dead_zone_is_refused_here_not_by_extrude`),
where signed = Euclidean exactly, is the ONLY family — its coverage is
complete, not lucky.

**What done looks like.** A doc paragraph on `check_collapse` (or the module
guarantee block beside `crate/src/kernel/ops/offset.rs`) recording: the signed projection
measured here EQUALS the Euclidean segment length for every segment this
pipeline can emit, because both endpoints are carrier offsets at the same
signed distance; the TOOL-303 guarantee ("no result segment extrude refuses
as `DegenerateProfileEdge`") is therefore certified on the Euclidean channel
extrude actually measures, with no residual sliver case. One sentence naming
the panel and date, per the repo's record-keeping habit.

**What it must not do.** Doc-only: no code change, no test change (the
existing dead-zone test already covers the only family). Do not re-litigate
TOOL-303's threshold — it is proved. Do not duplicate TOOL-311's writeup of
the miter/collapse necessity-and-sufficiency algebra (d·tan(θ/2) vs
middle-segment length): this row is the one-clause complement that retires
the narrowing, and its dep on TOOL-311 reflects that 311's writeup is where
the clause should SIT if 311 lands a consolidated proof section.

**The extension it leaves room for (D12).** None — the simpler design wins;
this is a record-keeping row closing a question the panel answered
completely.
