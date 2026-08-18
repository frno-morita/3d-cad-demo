### TOOL-436 -- Verify TOOL-411 SSAO frame cost on the seeded scene: /perf at 1080p, 2 ms budget (the brief's acceptance; frameDrawCalls rises by drawn+2) -- needs a browser+GPU, so the user runs the measurement; if over budget an agent tunes AO_SAMPLE_COUNT / AO_RADIUS_M in ssao.wgsl

Filed by airglow.20260818-052303-d7e on 2026-08-18 via `task.sh file` (TOOL-98).

**The evidence.** `PLAN.d/TOOL-411.md` accepts the SSAO pass only with a
measured frame cost: "not accepted on looks alone if it costs more than ~2 ms
at 1080p on the dev box (`wasm_api/perf.rs` counters are the measuring
stick)". The implementing session (airglow, 2026-08-18) had no browser or GPU,
so it shipped the chain with the measurement owed: the estimate (a 1x
12-tap pass plus a 4-tap blur plus a thin geometry prepass) sits well under
budget on any 2015+ GPU, but an estimate is not the number the brief asks for.

**What done looks like.** Before/after numbers from the `/perf` page on the
seeded scene at ~1080p — `frameMsMean`/`frameMsWorst` and `frameDrawCalls`
(which must rise by exactly drawn-solids + 2: the prepass draws plus the SSAO
and blur fullscreen triangles) — recorded in this brief or the closing
report. "Before" is the commit preceding TOOL-411's land, or simply the
budget line: if the after-number keeps the frame under ~2 ms of added cost,
the row closes with the numbers written down. If it does not, tune
`AO_SAMPLE_COUNT` (12 -> 8 is the first notch) and/or `AO_RADIUS_M` in
`crate-wasm/src/shaders/ssao.wgsl` until it fits, and record the traded
constant.

**What it must not do.** No architecture changes: the chain's shape (prepass
-> AO -> blur -> composite) is TOOL-411's shipped design, and re-litigating it
is not tuning. Do not touch the main pass's MSAA or the TOOL-204 discard. The
measurement half needs a human with a browser — an agent claiming this row
without the user's numbers can only do the conditional tuning half, so ask
for the numbers first (D90: the question goes before the claim).

**The extension it leaves room for (D12).** None — two named constants and a
recorded number; the simpler design wins. TOOL-412 (shadows) deliberately
waits on this row so the AO constants are settled before shadow cost lands on
the same frame budget.

**Measured 2026-08-18 (vulkan.20260818-061328-0da): ACCEPTED, no tuning.**
The user's machine turned out to carry a usable browser+GPU after all: the
D91 capture harness (`../aurora-perf-capture`) was taught to drive the
flatpak Firefox 153 over WebDriver BiDi (its only browser; headless, RADV on
the Steam Deck's RDNA2 — a compute fingerprint against the forced fallback
adapter, 100 ms vs 712 ms, proved the default adapter is hardware). Both
sides measured at a 1920x1080 canvas (harness-injected; `/perf`'s own canvas
is a fixed 960x600 and nothing there calls `Aurora::resize`), cadence
unlocked via `layout.frame_rate` because `frameMsMean` is wall-clock between
rAF ticks and reads 16.66 for every under-budget scene at 60 Hz vsync.
Before = 756adb8b (the commit preceding TOOL-411's land), after = e7a3eae6.

| scale | frameMsMean before -> after | added | frameDrawCalls before -> after | drawn+2 |
|---|---|---|---|---|
| seeded scene (7 drawn solids) | 9.15 -> 10.28 | +1.13 ms | 10 -> 19 (+9) | 9 OK |
| 100 boxes | 10.06 -> 10.62 | +0.56 ms | 103 -> 205 (+102) | 102 OK |
| 1024 boxes | 10.78 -> 11.21 | +0.43 ms | 1027 -> 2053 (+1026) | 1026 OK |

Added cost 0.43-1.13 ms/frame at 1080p — inside the ~2 ms budget — and the
draw-call rise is exactly drawn+2 at every scale, so `AO_SAMPLE_COUNT = 12`
and `AO_RADIUS_M` stand unchanged. `frameMsWorst` carries only first-orbit
pipeline-compile jank on both sides (70/16/71 before, 81/16/88 after; the
100-box worst identical). Artifacts:
`aurora-perf-capture/captures/2026-08-18T06-53-57-398Z.tsv` (after),
`...T07-06-22-286Z.tsv` (before), both marked PARTIAL because the 10k-box
build probe dies in `unreachable executed` (content process at ~4 GB — the
wasm32 heap cap) on BOTH builds: a pre-existing defect, filed as its own
row, not TOOL-411 fallout. `baseline_web.tsv` has no 10k rows, so that
probe has never completed anywhere.
