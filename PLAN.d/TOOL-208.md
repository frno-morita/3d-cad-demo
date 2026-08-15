### TOOL-208 -- PickBoundsCache: triangle-count budget with uncached fallback -- measured win at terrain scale is 1.7x (41.8 -> 24.8 ms) for 6.4 GB (IDEA-249); one constant and one if at the sync call site; must land after the identity stamp so the fallback cannot serve the stale-box bug a second way (eval panel 2026-08-14, perf seat) ... done 2026-08-15

Filed by skyfire on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** IDEA-249: `PickBoundsCache` over 134 M triangles is 6.4 GB
(48 B × T, `crate/src/pick.rs#struct PickBoundsCache` — one `Option<Aabb>`
per triangle), past the browser's 4 GB WASM address space, allocated on the
first hover because `Scene::raycast` hands every drawn mesh a cache
(`crate-wasm/src/scene.rs#fn raycast`). The measured win at terrain scale is
only 1.7× (41.8 ms → 24.8 ms on a vertical ray at k=8, per TOOL-176's
baseline rows) — inside the noise band the driver itself calls noisy (30%
default threshold, `baseline_driver.rs`). Bad in both currencies.

**What done looks like.** A triangle-count budget constant: above it,
`PickBoundsCache::sync` is not built and raycast falls back to the uncached
walk — which is bit-identical by the cache's own contract
(`crate/src/pick.rs#struct PickBoundsCache`), only slower. A probe row or
test demonstrates the fallback path at the budget boundary.
(48 B × T, `crate/src/pick.rs` — one `Option<Aabb>` per triangle), past
the browser's 4 GB WASM address space, allocated on the first hover because
`Scene::raycast` hands every drawn mesh a cache
(`crate-wasm/src/scene.rs`). The measured win at terrain scale is only
1.7× (41.8 ms → 24.8 ms on a vertical ray at k=8, per TOOL-176's baseline
rows) — inside the noise band the driver itself calls noisy (30% default
threshold, `crate/examples/perf/baseline_driver.rs`). Bad in both currencies.

**What done looks like.** A triangle-count budget constant: above it,
`PickBoundsCache::sync` is not built and raycast falls back to the uncached
walk — which is bit-identical by the cache's own contract (`crate/src/pick.rs`,
`Scene::raycast`'s doc records the identical-answers contract),
only slower. A probe row or test demonstrates the fallback path at the budget
boundary.

**What it must do first.** Land after TOOL-177's identity stamp (deps) so the
fallback cannot serve the stale-box bug a second way. The budget binds the
cache only — never thin the pick *set*: coverage is correctness, the cache is
cost (the 2026-08-14 kernel seat's fidelity-not-coverage rule). PickMesh
retention itself is TOOL-182's ceiling, not this row's.

**The extension it leaves room for (D12).** The budget is one constant and
one `if`; a future per-layer or adaptive budget (TOOL-182's ceilings naming
per-layer numbers) absorbs it without a shape change.
