### TOOL-319 -- ring_contains: port the segment_distance <= join band from `crate/src/kernel/topo/validate.rs#fn polygon_contains_point` so the documented boundary refusal is real, name the .unwrap_or(true) refusal-as-inside bias at the volume-fan consumer (`crate/src/kernel/topo/topology.rs#fn heightfield_loop_fan_volume`), and pin both with a grazing-cell volume test -- today a centre within join of a segment is classified by raw rounding incl. the p == vertex singularity; inward is the right bias for the volume oracle but unearned while the band is absent

Filed by evaluator on 2026-08-16 via `task.sh file` (TOOL-98) — the
math-soundness panel's P4 (Geometry & predicates seat), chair-verified.

**The evidence.** `ring_contains` at `crate/src/kernel/topo/topology.rs#fn ring_contains`
documents a boundary refusal ("`None` when `p` lies within `join` of the ring",
`crate/src/kernel/topo/topology.rs#fn ring_contains`) but the body is the bare signed-angle sum with NO
`segment_distance` arm — `None` arises only for `ring.len() < 3`, non-finite
`p`, or a non-finite sum. Contrast `polygon_contains_point`
(`crate/src/kernel/topo/validate.rs#fn polygon_contains_point`), which returns `None` at
`crate/src/kernel/topo/validate.rs#fn polygon_contains_point` before summing. The consumer at `crate/src/kernel/topo/topology.rs#fn heightfield_loop_fan_volume` reads
`ring_contains(&ring, centre).unwrap_or(true)` — refusal as INSIDE — feeding
the refined volume fan (`crate/src/kernel/topo/topology.rs#fn heightfield_loop_fan_volume`), the number beside the
divergence-theorem volume that the repo treats as a watertightness oracle.
So a cell centre within `join` of a ring segment (or dead on it — the
`p == vertex` singularity in the per-edge `atan2` at `crate/src/kernel/topo/topology.rs#fn ring_contains`)
is classified by raw rounding, not kept by policy. The terrain on-surface
gate (`crate/src/kernel/ops/terrain.rs#fn build_terrain_solid`) does NOT cover it: that gate
bounds vertical chord deviation, nothing about centre-to-ring distance, and
thin or cell-grazing rings pass it freely. Prior art for the catastrophic
direction: `crate/src/kernel/topo/topology.rs#pub fn signed_volume`'s measured −1.1e-4 m³ false inversion — a
spurious near-zero/negative volume is the failure this bias exists to avoid,
so inward is the RIGHT bias; it is simply unearned while the band is absent.

**What done looks like.** (1) `ring_contains` carries a
`segment_distance(p, segment) <= tol.join()` pre-arm returning `None`, ported
from `crate/src/kernel/topo/validate.rs#fn polygon_contains_point`'s shape, so the doc's promise is true. (2) The
`.unwrap_or(true)` at `crate/src/kernel/topo/topology.rs#fn heightfield_loop_fan_volume` carries a comment naming the
convention: refusal-as-inside, defensible because a spurious negative is the
catastrophic direction for the volume oracle and because terrain's producer
already refuses chords straying more than `join` off-surface. (3) A
grazing-cell volume test pins both: a centre inside the `join` band
contributes its whole cell, and the test flips loudly if a future
strengthening of the sampler changes that.

**What it must not do.** Do not flip the bias to refusal-as-outside without a
recorded decision — the false-inversion measurement above is the argument
against. Do not touch `polygon_contains_point` or the other two
signed-angle-sum copies (`crate/src/kernel/ops/extrude.rs#fn ring_contains_point`, `crate/src/kernel/ops/subtract.rs#fn ring_contains`): deduplication is
TOOL-322, which depends on this row. Do not widen into the chord-precondition
doc lines — that is TOOL-304's, a dep of this row.

**The extension it leaves room for (D12).** TOOL-322's single three-valued
`ring_contains` in `kernel::geom`: this row's band and bias comment are
written to lift bodily into that deduplicated predicate, and TOOL-323's
sweep-plus-chord correction then replaces the chord sum underneath it.
