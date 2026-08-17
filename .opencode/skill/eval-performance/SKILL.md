---
name: eval-performance
description: Use when chairing the Performance area of an Aurora evaluation pass (the area menu's second row, or a subagent spawned with area "Performance"). Frame loop, uploads, tess asymptotics, pick cost, boundary crossings, allocation and cache discipline at site scale. Use ONLY for this area of this repo's evaluation pass.
---

# Performance — the playbook

**Read:** `crate-wasm/src/renderer.rs` (frame loop, uploads, per-object
work), `scene.rs` (draw order, slot density), `kernel/tess.rs`
(asymptotics, chord budgets, cache invalidation), `pick.rs` (cost per
click), `wasm_api.rs` (boundary crossings per frame and per command),
`geometry/` (mesh copies).

**Hunt:** per-frame allocation, O(n)-per-frame scans, full re-uploads on
small edits, unbounded caches, f64->f32 sites outside tess.rs/upload
(invariant 2). `pnpm test:core` gives the suite's own timing signal.
State scale assumptions in numbers.

**Chair:** the rendering/WASM performance lead.

**Default panel:** Kernel & algorithmics (asymptotics, tess budgets);
Renderer & boundary (uploads, zero-crossing discipline, f32 conversion
sites); Scale & memory (allocation, caches, site-scale headroom);
Measurement & gates (what the suite times, what a regression gate would
catch). No usability seat: a slow tool's prompt phrasing is not this
table's business.

**Proposal type:** perf changes with predicted effect and cost.
