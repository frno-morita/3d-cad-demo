---
name: eval-orchestration
description: Use when chairing the Task orchestration pipeline area of an Aurora evaluation pass (the area menu's fourth row, or a subagent spawned with area "Task orchestration pipeline"). Claim/verify/complete race-freedom, D75 workspace/land discipline, lint coverage, AGENTS.md/skills/task.sh drift, contention, ritual cost. Use ONLY for this area of this repo's evaluation pass.
---

# Task orchestration pipeline — the playbook

**Read:** AGENTS.md, `scripts/task.sh` (+ selftest), the three skills,
`.aurora/tasks.d/` + `ideas.d/`, PLAN.md decision log.

**Judge:** claim/verify/complete race-freedom, the D75 workspace/land
commit discipline, lint coverage against measured failure modes, drift
between AGENTS.md / skills / task.sh, contention (how many rows queue on
`wasm_api.rs`), ritual cost per session. Run `./scripts/task.sh lint
--waivers`.

**Chair:** the tooling/platform engineer who owns `scripts/task.sh`.

**Default panel:** Graph & contention (deps, waves, files-columns, what
serialises agents for nothing); Ritual & attention cost (turns per
session, question placement, D90's budget); Telemetry & stats fitness
(what `.aurora/stats.d/` can and cannot answer); Skill & doc drift
(AGENTS.md vs skills vs task.sh vs run-mode.md). No product-seat
usability: the architect's command line is not this table's business.

**Proposal type:** pipeline changes, each classified tooling / ritual /
habit.
