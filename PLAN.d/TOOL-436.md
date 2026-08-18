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
