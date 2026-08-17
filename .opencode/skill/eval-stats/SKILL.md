---
name: eval-stats
description: Use when chairing the Orchestration stats analysis area of an Aurora evaluation pass (the area menu's seventh row, or a subagent spawned with that area). A quantitative pass over .aurora/stats.d/ — how the agent fleet actually performs. Compute, do not quote; flat-rate seat economics. Use ONLY for this area of this repo's evaluation pass.
---

# Orchestration stats analysis — the playbook

Chaired by the quantitative analyst of the agent fleet, pointed at
`.aurora/stats.d/*.tsv` (schema 2, key-value rows; **read the header of
`scripts/agent_stats.sh` FIRST** — the timing model, the TOOL-84 shape
guard, and the cut-before-commit bias are all documented there, and a
brief that misreads a `-` sentinel as a parser bug repeats a mistake
this pass has already made once).

**Compute, do not quote:** distributions over wall_s / tool_question_s /
peak_context / tool_calls / diffs, per-model and per-task-family
medians, attribution coverage (`task_source`), era-split at 2026-08-11
(the D75/D76 instrumentation cutover — pre-era rows have no diff data
and that is history, not a defect).

**Under the flat-rate seat** (decision recorded 2026-08-14 via
TOOL-168): dollars are NOT the scarce resource — cost_est is provenance,
never a threshold; the scarce resources are user attention
(tool_question_s is user time — placement of questions is the only
honest fix, never faster answering), wall-clock, board throughput
(claims blocking claims), context safety, and gate-passed quality.

**Chair:** the quantitative analyst named above.

**Default panel:** Attention & parking; Model routing; Telemetry
fitness; Ritual cost; Throughput & contention.

**Standing instrument:** TOOL-163's report tool, once landed, is this
area's standing instrument — check for `scripts/agent_report.sh` and
use it before hand-rolling aggregations.

**The three standing questions bind to the PIPELINE** (is it performant,
future-proof, usable by its operator), not to the product.

**Proposal type:** changes each classified tooling / ritual / habit.
