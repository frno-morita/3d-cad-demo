### TOOL-134 -- Renderer/frame perf harness: a browser-side probe (headless if possible, else a manual /perf page) measuring frame time, draw calls and buffer upload at scene scale -- kernel probes cannot see the GPU half of the 252 MB Stockholm-tile question (promotes IDEA-229); brief in PLAN.d ... done 2026-08-14

Filed by brisingamen.20260813-135545-28b on 2026-08-13 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** TOOL-131's kernel probes measure host-side ns/op and MB —
they cannot see frame time, draw calls, or buffer upload, which is where the
GPU half of a heavy scene lives. Measured case: the F9a session loaded a
252 MB Stockholm-tile mesh; whether that scene is slow because of tessellation
(kernel, probe-able) or upload/draw (GPU, invisible) is today unanswerable
except by opening devtools by eye. TOOL-131's brief names this row in terms:
"Renderer/frame perf is browser-side and out of scope".

**What done looks like.** A browser-side probe measuring, at a stated scene
scale: frame time (from the renderer's own rAF loop — Rust owns the loop, so
instrument it in Rust and expose the counters), draw-call count, and buffer
upload bytes/time per frame or per load. Headless if the environment supports
it (WebGPU under headless Chromium — investigate first, do not assume), else a
manual `/perf` page or overlay mode that prints the same counters. Results
print in the same shape as TOOL-133's probe records (scale, ms/frame, draw
calls, MB uploaded) so the two harnesses read as one report.

**What it must not do.** `files:` is `package.json` ONLY, deliberately —
the lint overlap with F8 (`src/lib/...`, FileMenu) is why; everything else
this row creates must be a NEW file (a new route/component/wasm_api export is
fine: new paths do not overlap), and any edit to an EXISTING file under `src/`
is out of scope and goes in a follow-up ordered against F8. No new runtime
dependency; a dev-dependency for headless driving (e.g. a browser runner) is a
D22 decision — surface it to the user before installing, exactly as D46's
browser-test question requires. Do not gate CI on WebGPU availability —
headless GPU support is flaky everywhere; advisory output like TOOL-133.

**The extension it leaves room for (D12).** Same ratchet as TOOL-133: once
counters exist and print in the shared shape, a browser-side baseline +
`--check` is additive, and D46's deferred browser smoke test (revisit at
`1.3` done — canvas non-blank, one command round-trip) can ride the same
headless harness this row sets up rather than buying a second one. Frame-time
capture per tool (e.g. orbit while the 252 MB tile is loaded) slots in as new
probes without touching the counter plumbing.
