### TOOL-176 -- PERF probe coverage: pick/snap rows at heightfield scale, PickMesh f64 heap accounting in the baseline, and a browser perf baseline --check consumed by CI ... done 2026-08-14

Filed by lightpillar.20260814-132105-7ee on 2026-08-14 via `task.sh file` (TOOL-98),
from the 2026-08-14 Performance evaluation panel (all three seats ranked this first:
every later perf prediction reads numbers that do not exist).

**The evidence.** The measurement gaps the panel found, each named against a file:

- `crate/examples/perf/baseline.tsv` has NO pick/snap row at any scale — the
  chair's P2 finding (pick is O(all triangles) in f64 per click,
  `Scene::raycast` crate-wasm/src/scene.rs:238-251, narrow phase DVec3
  Möller–Trumbore over a retained f64 `PickMesh`) has no probe row covering
  `raycast_cached` at heightfield scale.
- `heightfield/tess` (baseline.tsv:16) measures TESSELLATION only — the upload
  closure's `create_buffer_init` + `PickMesh::from_mesh` (the costs that kill
  the tab) has no host probe; only the browser-side `mesh_upload_ms`
  cumulative counter exists, and no baseline consumes it.
- The baseline's `heap_mb` column reads 2560 MB for the 8192² grid (grid +
  f32 vertices) — the `PickMesh` f64 copy (24 B/vertex + 12 B/triangle,
  crate/src/pick.rs:600-609; ~3.2 GB at exact stride) is invisible to it.
- `perf:core:check` is advisory-by-posture and nothing in CI consumes
  `perf:web` numbers, so a browser-side regression (the half TOOL-134 exists
  to see) has no tripwire. TOOL-134's own brief names `perf:web:check`
  (crate-wasm/src/wasm_api/perf.rs:36) — this row is that check plus the
  host-side gaps.
- Renderer-seat nuance: `mesh_upload_ms` times CPU queue-submission
  (`create_buffer_init` returns before the GPU copy completes) — the counter
  understates the true upload wall; the record must state that limit.

**What done looks like.**

- New probe rows `pick/raycast-cached` and `snap/best` at heightfield scales
  (at least the Stockholm 8192² fixture at strides 1 and 8) in
  `crate/examples/perf/bench.rs`, driven into `baseline.tsv` by
  `crate/examples/perf/baseline_driver.rs`.
- The `heap_mb` accounting counts the `PickMesh` retention
  (24·V + 12·T bytes) alongside grid + mesh.
- A `perf:web:check` script in `package.json` that runs the /perf page's
  counters against a recorded browser baseline, with the CPU-submit-time
  limit of `mesh_upload_ms` stated in its output; CI consumes it (advisory
  is acceptable for the first landing, matching TOOL-133's posture).

**What it must not do.**

- No product-surface change — probe code only (`bench.rs`,
  `baseline_driver.rs`, `package.json`). Do not touch the renderer, pick, or
  tess paths being measured; a probe that alters what it measures is useless.
- Do not strengthen `perf:core:check` past advisory in this row; gating policy
  is a separate decision.
- Browser automation must not add a new npm dependency (D22) — use what the
  repo already has; if a headless browser driver is not available, the check
  degrades to instructions + recorded baseline comparison, and says so.

**The extension it leaves room for (D12).** The probe-row family is additive:
a new probe is a new row in `bench.rs` + a new baseline line, never a breaking
change to the harness — the same seam TOOL-186 (first-hover pick-sync probe)
uses. Browser-side GPU byte accounting (the second wall the Scale seat named:
GPU-process buffer caps the WASM heap number never sees) is the named next
extension once a measurement route exists.
