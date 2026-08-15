### TOOL-245 -- Scaffold the headless perf-capture repo as its OWN repository depending on this one (IDEA-235, user decision 2026-08-15): playwright/puppeteer + the flaky headless-WebGPU harness (Chromium --enable-unsafe-webgpu) live THERE, never in this repo's devDependencies, so D22's quarantine/allowlist guards stay the only npm posture here; the harness drives this repo's /perf page (TOOL-134's counters) from outside, advisory only, never CI-gated; this row edits no source here -- it tracks the sibling repo's scaffold and the contract (which counters, which URL) it consumes ... done 2026-08-15

Filed by kimik3.20260815-051246-2c2 on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** IDEA-235 was a `decide` row parked on the user: TOOL-134
deferred a headless browser driver for /perf because playwright/puppeteer is
a D22 dev-dependency call — every guard this repo has is a pnpm guard
(`minimumReleaseAge`, `onlyBuiltDependencies`, the lockfile), and a headless
WebGPU harness pulls a browser-driver dependency tree those guards would
have to admit. PLAN.md:2664 records headless Chromium's
`--enable-unsafe-webgpu` flakiness. During the 2026-08-15 performance
evaluation the Measurement & gates seat surfaced IDEA-235 as the known,
parked answer to "no agent can drive a browser" (D1), and the user decided:
**the capture harness becomes its own repository that depends on this one.**
The dependency direction is the point — capture repo → this repo — so the
browser-driver tree never enters this repo's devDependencies and D22's
posture is unchanged.

**What done looks like.** A sibling repository scaffolded that: (1) declares
a dependency on this repo (path/git); (2) runs playwright or puppeteer
driving `perf.html` headless (Chromium `--enable-unsafe-webgpu`); (3) reads
the /perf counters TOOL-134 established (frame time, draw calls, buffer
upload — and TOOL-240's upload-ms probe when it lands) and records them
against baseline_web.tsv's format; (4) rides D46's deferred browser smoke
test (canvas non-blank, one command round-trip) on the same harness.
Advisory only, never CI-gated (headless WebGPU is flaky everywhere). This
row edits no source **here** — it tracks the sibling scaffold and the
contract (which counters, which URL) it consumes, so the boundary is on
record in this repo's board.

**What it must not do.** Never add playwright/puppeteer to *this* repo's
`package.json`/devDependencies — that is the whole decision. Never CI-gate
this repo on the harness's result (the flakiness is recorded). The harness
*consumes* this repo's counters; it does not add new ones here — a counter
the harness needs is a separate row against crate-wasm (TOOL-240's shape),
not part of this scaffold.

**The extension it leaves room for (D12).** TOOL-176's browser perf baseline
(`perf:web:check` beyond format) and TOOL-239's CI job are the consumers:
once the capture repo produces a stable recorded number, the CI advisory
job can consume *its* artifact rather than driving a browser itself — the
pinned runner diffs a file, it does not run WebGPU. The capture contract
(which counters, which URL) is the seam that makes that swap caller-local.
