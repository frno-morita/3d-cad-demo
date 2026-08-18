### TOOL-512 -- Shadow pass frame budget check, TOOL-436's shape: per-frame cost (ms + draw calls) of the TOOL-412 shadow depth pass on the seeded scene via the D91 headless harness, with/without the fitted light (the identity fallback is the A/B toggle) -- the svalbard committee's unmeasured third-geometry-pass number, taken after the fact

Filed by skadi.20260818-135440-f81 on 2026-08-18 via `task.sh file` (TOOL-98).
Filed claimless from the primary (the TOOL-412 workspace was already swept by
`task.sh sync`), landed via the guarded hand route of AGENTS.md "Claimless
filings and the busy board".

**The evidence.** TOOL-412's row title carries the 2026-08-18 svalbard
committee's instruction: "run the TOOL-334 stride-churn probe before landing
shadows: a third full geometry pass on a frame whose re-tess cost is
unmeasured". TOOL-334 was (and at filing time is) mid-flight under fimbulvet,
so TOOL-412 landed with the committee's precondition unsatisfied — recorded
in that session's log (`SESSIONS.d/20260818-143755Z-skadi.20260818-135440-f81.md`).
What TOOL-412's own `done` gate did measure: the shadow pass adds zero
tessellation (it consumes the already-uploaded `GpuMesh` buffers of the
culled `drawn` walk) and one `draw_indexed` per visible object per frame.
What nothing has measured: the frame-time delta of that third walk on real
hardware, stacked on the TessCache churn TOOL-334 is there to size.

**What done looks like.** The D91 headless harness (TOOL-436's own route —
`PLAN.d/TOOL-436.md` has the flatpak-Firefox invocation and the reporting
conventions) drives the seeded scene and records, per frame, wall ms and
`frame_draw_calls`/`frame_upload_bytes`, in two runs: with the fitted light
(shadows on) and without it (the unfitted-identity fallback — the A/B toggle
the design already carries, no code change needed). Numbers land in
`crate/examples/perf/baseline_web.tsv` per the harness's existing
conventions. The acceptance line is TOOL-436's own shape: a named ms budget
at 1080p on the dev box, and draw calls exactly `drawn` above the no-shadow
run.

**What it must not do.** Probe only — no renderer edits, no shadow-constant
tuning in this row (a red number files THAT row, with the measurement as
evidence). `crate-wasm/src/renderer.rs` is deliberately NOT in `files:` —
the harness reads the frame counters from outside; the row records into the
TSV alone. No new dependencies; no JS test runner (repo convention). Runs
after TOOL-335 for lint's reason (both own the TSV), which is also the
honest order: 334's churn base and 335's two candidates are the numbers
this delta means anything against.

**The extension it leaves room for (D12).** None — a measurement; the
simpler design wins. (A red number is the input to whatever shadow-quality
or cascade row comes next, but that row is shaped by the number, not by
this brief.)
