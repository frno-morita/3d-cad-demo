### TOOL-315 -- Decide the wasm address-space contract and record it: wasm32-only; dual-build (wasm32+memory64 preferred over wasm64) gated on wgpu v31 + Safari-fallback policy; reopening trigger = streaming/tiled terrain renderer + measured workload over budget ... done 2026-08-16 (recorded as D99)

Filed by the 2026-08-16 Innovation evaluation panel (the user-ordered memory64
centrepiece). This is a DECISION row, like TOOL-288: its product is one PLAN.md
decision-log entry (a D-number), not code. Deps: TOOL-316 (the wgpu-v31 watch,
which itself deps TOOL-300 for the PLAN.md overlap path) -- the interop seat
verified the decisive facts on 2026-08-16, so the record can be written today;
316's re-probe on the v31 release is the standing evidence refresh.

**The evidence.** The four-seat panel's verified findings (2026-08-16,
session panel.20260816-090000-eval):

- Aurora hits the 4 GiB wasm32 wall at terrain import only: an 8192^2 tile
  retains ~5.7 GB at stride 8 and ~16 GB at stride 1 (formula number -- the
  TOOL-176 probe machine OOM'd, exit 143, measuring it); retained whole ~9.0
  GB, "three tab-walls over" (`crate/src/persist/import/dem.rs#fn the_ceiling_admits_what_the_tab_holds_and_refuses_what_it_cannot`,
  ceiling at `crate/src/persist/import/dem.rs#const RETAINED_IMPORT_CEILING_BYTES`).
- Toolchain, VERIFIED by the interop seat: memory64 is phase 5 -- Chrome
  133+, Firefox 134+, Node 24+, Deno 2.2+ (webassembly.org/features.json).
  Safari has NO memory64 row and WebKit bug 300538 is NEW/unassigned with no
  standards position filed -- the holdout is open-ended, not version-bounded.
  wasm-bindgen >= 0.2.120 supports wasm64 (PR #5004; our pin 0.2.126
  qualifies). wasm-pack 0.15.0 drives build-std via nightly + cargo config
  (PR #1586). wgpu's wasm64 web backend (PR #9836) merged 2026-07-15, AFTER
  the pinned wgpu 30.0.0 (2026-07-01) -- it ships in wgpu v31 and is the
  true Rust-side gate.
- The kernel seat's layout-growth class: under wasm64 every usize/pointer
  field doubles (Vec 24->48 B) while the three budgets' byte models price
  32-bit layouts (`crate/src/persist/import/dem.rs#fn retained_import_bytes` retained formula, `crate/src/kernel/tess.rs#fn entry_charge`).
  wasm32+memory64 (flag on the existing target) buys capacity with ZERO
  layout change, keeps panic=unwind, needs no build-std -- it strictly
  dominates wasm64-unknown-unknown (Tier 3) for this codebase.
- The architect seat: full resolution x full extent simultaneously belongs
  to no real drawing; the guard's refusal-with-advice
  (`crate-wasm/src/wasm_api/objects.rs#fn import_terrain_core`) transcribes the incumbent
  workflow, and the binding constraint on client hardware is RAM (4-8 GB
  iPads), not address space. County-scale stride-1 also exceeds the u32
  mesh-index format (`crate/src/kernel/tess.rs#fn vertex_headroom`, recorded decision) before any byte
  budget -- full resolution is a tiling problem (TOOL-149), not an
  address-space problem.

**What done looks like.** One PLAN.md decision-log entry that records, in
three named columns (wasm32-only / dual-build / wasm64-required): the choice
wasm32-only; dual-build recorded as the correctly-shaped destination with
wasm32+memory64 preferred over wasm64 and BOTH preconditions named (wgpu
v31 adopted; a Safari-fallback policy -- the wasm32 artifact is the
permanent floor); the reopening trigger fixed as "a streaming/tiled terrain
renderer lands AND a measured workload still exceeds the budget" -- NOT
"Safari ships memory64", which makes the question return every January; and
the capacity constants' ownership named as TOOL-317's PlatformBudget
(whose constructor set is where this outcome lands). The entry cites this
brief's evidence table so the next pass does not re-verify.

**What it must not do.** No code change (that is TOOL-317's and, if the
trigger ever fires, a conditional P3 the claimer of THIS row files only
then -- conditional-branch filing, per the sequencing seat: deps are
unconditional, so the county-tier row must not pre-exist a decision that
may void it). Do not add the wasm-feature-detect npm dep -- D22 makes that
a user decision, recorded here as an open sub-question of the dual-build
column. Do not touch the f64/f32 split (invariants 2-3: precision is not
the wall) or the frame loop (invariant 6). Do not record "dual-build is
available today" -- on the pinned wgpu 30.0.0 it is not.

**The extension it leaves room for (D12).** The dual-build column IS the
named extension: the record's shape (three columns, preconditions, trigger)
is built so a future v31-era session flips one column instead of re-taking
the decision. If the trigger never fires, the record stands as the answer
and the extension room cost one paragraph.
