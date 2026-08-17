### TOOL-401 -- Record the task.sh-structure verdicts: BASH_SOURCE survives D75 (P3 premise corrected); one-file-spec is maintainer convenience not invariant; full split rejected on measured churn

Filed by menu on 2026-08-17 via `task.sh file` (TOOL-98), from the
evaluation pass "is scripts/task.sh overly complicated, should it be split?"
-- the panel's two record-keeping findings, so the next agent who asks the
question reads the answer instead of re-running the pass.

**The evidence.** cite:unchecked -- line numbers quote the 2026-08-17 panel measurement, kept as written (TOOL-346). (1) The chair's brief costed a multi-file split on D75
path-resolution fragility (TOOL-255). The Protocol seat REFUTED it:
`$ROOT` derives per-worktree from `BASH_SOURCE` (`scripts/task.sh:41`), the
selftest already resolves siblings this way (`task_selftest.sh:162`,
`agent_stats.sh`), and TOOL-255's `canonical_path` solves cross-tree string
equality for the cmd_file workspace guard -- a different problem. The real
split costs are the selftest's single-file `cp` prelude (~28 sites) and
shared mutable shell state ($ROOT/$TASKS_D/$DONE/$PINS, ROWS_CACHE, claim
table). (2) The Churn seat measured the split's stated benefit at ~zero:
61 commits in ~2 weeks, median +115 lines, top region 14% of hunks, TWO
same-line collisions in 30 commits, zero reverts -- D75's rebase-and-regate
absorbs what little contention exists. Full multi-file split (P3) was
rejected 3-0 with one defer; the approved extractions are TOOL-397 (pure
awk) and TOOL-399 (lint.awk) only. (3) "One file you read to know the
protocol" was judged maintainer convenience, not a load-bearing invariant:
agents read AGENTS.md and the task-coordination skill, not 9,006 lines; the
genuinely load-bearing spec comments (D73 rationale :7-15, TOOL-1 exit
contract :17-34) must travel WITH their functions in any extraction.

**What done looks like.** PLAN.md's decision log records: the split question
was evaluated on 2026-08-17 with the panel's measurements; P3 rejected with
the numbers above; the BASH_SOURCE-survives-D75 correction; and the rule
that spec comments travel with their functions. A pointer names TOOL-395's
done note for the wedge incident itself.

**What it must not do.** A doc-only row: edits PLAN.md and nothing else.
Must NOT re-argue the panel's conclusions -- it records them with their
evidence so the question stays answered. Must NOT touch the per-task briefs
of TOOL-395..400 (they already carry their own evidence).

**The extension it leaves room for (D12).** If a future pass reopens the
split question, the recorded measurements are the baseline it must beat --
name that expectation in the entry.
