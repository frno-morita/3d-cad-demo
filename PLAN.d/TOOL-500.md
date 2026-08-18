### TOOL-500 -- 10k-box /perf build probe dies 'unreachable executed' with the content process at ~4 GB (the wasm32 heap cap) -- on BOTH pre- and post-SSAO builds (TOOL-436 measured, Firefox headless/RADV; baseline_web.tsv has no 10k rows, so the probe has NEVER completed): add a wasm-heap high-water counter to perf.rs, find where 40k box commandInputs' memory goes (undo ring? tess cache? arena churn?), then fix or bound it -- the fix lands as its own row with the evidence

Filed by vulkan.20260818-061328-0da on 2026-08-18 via `task.sh file` (TOOL-98).

**The evidence.** TOOL-436's measurement runs (2026-08-18, the D91 harness
driving flatpak Firefox 153 headless on the dev box): the `/perf` autorun's
third build probe (100x100 boxes) reliably dies mid-build with
`RuntimeError: unreachable executed` from the WASM, no panic message — the
signature of an allocation-failure abort, not a `panic!` (the alloc-error
handler aborts without running the panic hook). The content process sits at
~26% of 16 GB (~4.2 GB) when it dies — the wasm32 4 GB heap ceiling. It died
identically on 756adb8b (pre-SSAO) and e7a3eae6 (post-SSAO), and the
never-interrupted variant reproduced after Firefox's slow-script killer and
protocol-polling interrupts were both ruled out (prefs + push-channel
watching, recorded in the harness). `crate/examples/perf/baseline_web.tsv`
carries no 10000-box rows: this probe has never completed on any recorded
machine, so the ceiling is latent, not a regression. The seeded/100/1024
scales complete and their numbers are sound (TOOL-436's table).

**What done looks like.** (1) `wasm_api/perf.rs` exposes a wasm-heap
high-water counter (`core::arch::wasm32::memory_size` scaled, or
`wasm_bindgen::memory()` buffer byte length read at frame tick) in
`PerfSnapshot`, so the growth curve is measurable from the page instead of
inferred from `ps`. (2) A recorded growth profile for the 10k build — which
subsystem's bytes dominate at 2k/5k/8k boxes (undo ring snapshots, TessCache
entries, arena capacity, mesh staging) — written into this brief or the fix
row's. (3) Either the fix itself (if the dominator is a bounded-cache defect
reachable inside this row's file) or a filed fix row naming the owning file
with the profile as evidence. The probe completing at 10k on the dev box is
the acceptance for the chain as a whole, not necessarily for this row alone.

**What it must not do.** No change to the probe's scales or the page's
behaviour to dodge the defect (10 000 solids at ~12 bytes of upload each is
a legitimate site-scale target, not an absurd fixture). No undo-ring policy
change without its own row — History budgets are a designed surface
(TOOL-435's brief leans on them). Invariant 1: the counter lands in
crate-wasm (perf.rs is boundary code); any kernel-side memory accounting it
needs must stay pure and host-testable.

**The extension it leaves room for (D12).** The heap counter is the lasting
piece: TOOL-500's profile is one consumer, but the same number is what the
SLAM-repo ingestion contract (TOOL-435) will need to budget live mesh
updates against, and what a future memory gate in the capture harness reads.
Name the field for the general reader (`wasmHeapBytes`, high-water +
current), not for this one probe.
