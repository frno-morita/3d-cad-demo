### TOOL-325 -- Document degenerate-edge chain completeness: every entry into a degenerate-edge refusal is either extrude's ring_corners (`crate/src/kernel/ops/extrude.rs#fn ring_corners`) or validate_solid (`crate/src/kernel/topo/validate.rs#fn validate_solid` via `crate/src/kernel/topo/carrier.rs#True when the curve is too small to carry an edge`), with transform (`crate/src/kernel/ops/transform.rs#fn plan_edge`), subtract (`crate/src/kernel/ops/subtract.rs#fn check_chords`) and section (`crate/src/kernel/ops/section.rs#fn check_chords`) running the same is_degenerate gate -- the panel-verified audit exists only in the 2026-08-16 evaluation; one module-doc paragraph per file fixes it in the tree

Filed by evaluator on 2026-08-16 via `task.sh file` (TOOL-98) — the
math-soundness panel (Operations & guarantees seat), chair-verified.

**The evidence.** The Operations seat audited every channel by which a
segment can reach a degenerate-edge refusal, as the complement to TOOL-303's
band alignment: direct draws via `crate/src/model/regen.rs#fn profile_of` / `crate/src/command/tools/mint.rs#fn mint_extrusion` /
`crate/src/command/acquire.rs#fn box_topology` (all `Profile::polygon` into `Plan::new`,
`crate/src/kernel/ops/extrude.rs#fn new(profile: &Profile`) pass `ring_corners`'s
`line.is_degenerate(tol)` refusal (`crate/src/kernel/ops/extrude.rs#fn ring_corners`,
`crate/src/kernel/geom/line.rs#True when the segment has no usable direction`); `DrawnCurve` stores no
tolerance-band edges (`crate/src/model/curve.rs#fn polyline(points: Vec<DVec3>` and `crate/src/model/curve.rs#fn closed_polyline(points: Vec<DVec3>` reject ≤ join at input); boolean and
transform outputs never re-enter extrude — they are gated by
`validate_solid`'s edge-degeneracy check
(`crate/src/kernel/topo/validate.rs#fn validate_solid` → `crate/src/kernel/topo/carrier.rs#True when the curve is too small to carry an edge` →
`crate/src/kernel/geom/line.rs#True when the segment has no usable direction`, the SAME `linear` band), plus transform's own refusal
(`crate/src/kernel/ops/transform.rs#fn plan_edge`) and subtract/section's
`is_degenerate` gates (`crate/src/kernel/ops/subtract.rs#fn check_chords`,
`crate/src/kernel/ops/section.rs#fn check_chords`). Conclusion: NO unmeasured channel
exists. The audit lives only in the 2026-08-16 evaluation session; the tree
records none of it.

**What done looks like.** One module-doc paragraph in extrude.rs and one in
validate.rs stating the completeness result: the two refusal sites named,
the producer/consumer split (producers refuse at construction, the validator
re-fuses at adoption, both on the same `linear` band), and the list of
secondary gates (transform/subtract/section) so a future producer knows the
inventory it must join. A sentence naming the panel and date.

**What it must not do.** Doc-only. Do not add new gates, do not change any
band, do not restructure the modules. Do not repeat TOOL-304's
chord-precondition lines or TOOL-324's signed==Euclidean clause — cite them
if useful, one phrase each. Deps are TOOL-322 and TOOL-313 (file neighbours
on validate.rs and extrude.rs) — the ordering is the lint's, not a design
statement.

**The extension it leaves room for (D12).** None named — a record-keeping
row; the inventory it writes is the seam a future producer extends by adding
itself to the list.
