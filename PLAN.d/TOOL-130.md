### TOOL-130 -- Heightfield::search_nearest_parameter refines laterally to the exact perpendicular foot: F9a's projection is exact vertically and nearest-within-one-cell laterally, which validation (edges built on-surface) never notices but PICKING (2.0 refines a mesh hit onto the exact surface) will -- a pick on a steep cell reports the hit's own (x, y), up to half a cell from the perpendicular foot. Newton on the bilinear patch from the vertical seed, bounded by the cell; SEARCH_TRIALS is the budget, as the carrier.rs note always anticipated ... done 2026-08-13

Filed by ragnarok.20260813-120812-cda on 2026-08-13 via `task.sh file` (TOOL-98).
Implemented by luster.20260813-141617-5fa.

**The evidence.** `crate/src/kernel/topo/carrier.rs`: `SearchNearestParameter
for Surface` answered the heightfield arm with the query's own `(x, y)`
unrefined — the "What 'exact' means here" doc on `Heightfield` said so in as
many words ("nearest within one grid cell, *not* the exact perpendicular foot",
and named picking `2.0` as the consumer that would notice), and `SEARCH_TRIALS`
(line 42) was documented as the budget "the moment projection becomes a Newton
iteration". On `z = x` (a 45° ramp) a point 1 m off the surface got its own
`(x, y)` back where the true foot sits a full cell away.

**What done looks like.** The heightfield arm seeds at the point's `(x, y)`
(or `hint`, per the trait contract) and runs Newton's method on
`F = (S − P)·(Su, Sv)` within the seeded cell, converging when the applied
step is within `Tolerance::linear`; the returned parameter's patch point is
the perpendicular foot to computational tolerance. Tests pin: perpendicularity
(`r·Su = r·Sv ≈ 0`) and foot-refinement on the saddle, the analytic foot on a
45° ramp (foot at `(1.5, 0.5)` from `(1.0, 0.5, 2.0)`, crossing the seeded
cell boundary), on-surface round-trip on a steep cell, cell-boundedness at a
grid corner, and hint/unhint agreement. The pre-refinement vertical test was
split: vertical exactness is now asserted on a *flat* grid, because on a
tilted patch a vertically lifted point's true foot is genuinely displaced
laterally — the old expectation asserted the approximation this row removes.

**What it must not do.** Stays inside `carrier.rs` (the row's only file); no
new dependencies; f64 throughout (invariant 2); the lateral-outside-grid
`None` is untouched — validation's `UndeterminedProjection` semantics for a
loop past the terrain's edge does not change. The refinement is **bounded by
the seeded cell**: it is a local projection for picking (the mesh hit seeds
the right cell), not a global nearest-point search, and `None` still means
"undetermined" (singular Jacobian, non-finite step, `trials` exhausted) rather
than "clamped into an answer it cannot certify". The `Plane` arm and the
enum's public signature are unchanged; the derivative formulas the trait impl
dispatched are now shared helpers (`uder_at`/`vder_at`/`uvder_z_at`) so the
refinement and `ParametricSurface` cannot drift.

**The extension it leaves room for (D12).** Named when the carrier landed
(F9a): a smooth B-spline/NURBS terrain variant arrives beside `Heightfield`
additively, and its projection is the same Newton iteration against the same
`trials` budget — which is why the refinement lives behind
`SearchNearestParameter`'s existing `hint`/`trials` signature rather than a
heightfield-only entry point. A *global* nearest-parameter search (unbounded
lateral, the far-cell problem) is the other named extension; it is a separate
algorithm (cell walking), not a widening of this one, and nothing on the
roadmap asks for it yet.
