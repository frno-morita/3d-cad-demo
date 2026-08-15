### TOOL-239 -- CI: advisory perf:core:check job on the pinned runner (continue-on-error, matching the existing web-perf step's posture at ci.yml:243-245) -- the wiring point that survives: the 30% band absorbs intra-machine noise, not inter-machine drift, so an advisory in task.sh done would be red on clean trees on foreign hardware (12 FORCED dones on record prove agents push through predictably-red advisories); CI's pinned runner is the one environment where same-machine is approximately true; locally --check stays manual/opt-in ... done 2026-08-15

Filed by kimik3.20260815-051246-2c2 on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** The 2026-08-15 Performance evaluation panel (Measurement
& gates seat), challenging the chair's original wiring (an advisory
`--check` inside `task.sh done`) on three independent grounds: (1) the 30%
band absorbs intra-machine noise, not inter-machine drift — an advisory on
foreign hardware fires on hardware, not code; (2) the 12 FORCED dones on
record (2.0, 2.3, TOOL-53, -98, -102, -147, -153, -173, -177, -190, -223,
-229) prove this repo's agents push through a predictably-red advisory —
lint-advisory works because it is *green* on clean trees, a perf-advisory
in `done` would be *red* on clean trees on the wrong hardware, the opposite
posture, and it trains "ignore the perf line" in exactly the sessions that
already force gates; (3) cost — a full `--check` re-tessellates 134M
triangles (~26 s at 8192², plus the OOM exclusion) on *every* completion of
every docs row; task.sh:4096-4107 moved a 2 s citation leg first because
64 s of Rust legs offended. `run_verification` (task.sh:4073+) runs no perf
leg today; CI (ci.yml:243-245) runs only perf:web:check's *format* gate,
`continue-on-error: true`.

**What done looks like.** A CI job in `.github/workflows/ci.yml` runs
`perf:core:check` on the pinned runner with `continue-on-error: true`,
matching the existing web-perf step's posture. A red appears on the PR, not
in an agent's context window. Locally `--check` stays manual/opt-in.

**What it must not do.** Never a hard gate — the panel's whole point is
that advisory-on-a-stable-machine is the strongest honest posture.
`continue-on-error: true` is load-bearing, not a detail. Depends on
TOOL-207 (the runner's RAM is not the big Mac's — the scale gate must land
first or the job OOMs on CI hardware). TOOL-238's hardware-stamp check is
what makes a red on the pinned runner mean "code"; cite it in the job's
comment when it lands. Does not touch `task.sh done` — that wiring was
challenged and rejected.

**The extension it leaves room for (D12).** TOOL-176's browser perf
baseline (`perf:web:check` beyond format) is the named consumer of the same
CI seam — one job pattern, two probes. Do not build the browser half here.
