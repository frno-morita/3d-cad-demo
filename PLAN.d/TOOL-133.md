### TOOL-133 -- Benchmark baseline + regression comparison (TOOL-131 v2): check in one JSON/TSV baseline per probe (scale, ns/op, throughput, MB) and add a --check mode diffing the current run against it -- advisory first, a noisy machine makes a hard gate a liar (promotes IDEA-227); brief in PLAN.d ... done 2026-08-13

Filed by brisingamen.20260813-135545-28b on 2026-08-13 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** TOOL-131's v1 harness (`crate/examples/perf/`, once that row
lands) prints a table and stops — comparison across runs is by eye, so a perf
regression ships whenever nobody diffs two terminals. TOOL-131's own brief
reserves this row in terms: "a checked-in baseline with regression comparison
is additive v2 (D12)". The design question the idea row names is real: which
ops land on which probes, and how tight a threshold survives a noisy machine —
a hard gate on a shared runner is a liar, so v2 starts ADVISORY.

**What done looks like.** A checked-in baseline file (one record per probe:
scale, ns/op, throughput, MB — same columns v1 prints) plus a `--check` mode on
the same `pnpm perf:core` entry point that runs the probes and diffs the result
against the baseline, printing per-probe ratios and exiting non-zero past a
stated threshold. A `--write-baseline` mode refreshes the file. Both modes are
zero-dependency (v1's posture: no criterion, D22) and host-side. The advisory
form is stated in the row: wire it into nothing that gates; a CI step that
prints the diff without failing is the most this row buys.

**What it must not do.** Do not add a dependency (D22 — no criterion, no
harness crate; v1's zero-dependency posture is the whole point). Do not make
`task.sh done` or CI gate on it — IDEA-227 itself names the noisy-machine
failure and prescribes advisory-first. Do not redesign v1's probe set: this
row consumes whatever TOOL-131 ships; a probe you need that v1 lacks goes in a
follow-up, not here. Do not commit a baseline measured on a throttled or
busy machine — the file is the reference every later run is judged against;
record the hardware in a header comment.

**The extension it leaves room for (D12).** A hard gate later: once the
baseline format and the noise floor are known (a few weeks of advisory output),
a `--check --fail` variant wired into CI is a one-line threshold change, and
the baseline file format should carry a threshold field from day one so that
change is additive. Per-probe historical trend (appending each run to a log)
is the other named extension — the baseline file is one record per probe, so
a history file sits beside it without reinterpreting it.
