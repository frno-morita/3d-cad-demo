### TOOL-157 -- Fix the six base-tree-red selftest checks on macOS (IDEA-225 + IDEA-230): 2 citations-anchor under BSD grep/sed, 2 workspace-path, 1 fmt_fail attribution, 1 derived-order check under sequential --jobs 1 -- every script-owning row's done gate is red on a Mac until this lands; TOOL-102 already needed --force ... done 2026-08-14 (3 of 6: workspace-path pair + IDEA-230 board-order; the 3 macOS-only reds carried to TOOL-172)

Filed by kimik3.refine on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** Promoted from the idea queue on the 2026-08-14 board
refinement; the two source rows carry the measurement.

- **IDEA-225** (filed by veidis.20260813-093246-e95): `task_selftest` is red on
  5 checks on macOS that reproduce on the **unmodified base tree**, so a
  script-owning row's `done` gate cannot pass on a Mac without `--force`:
  2 citations-anchor checks (chunk 8 — `check_citations.sh` anchor handling
  differs under BSD grep/sed), 2 workspace-path checks, and 1 fmt_fail
  attribution check (passing in isolation, red only in the full parallel run
  the suite now defaults to). Named files: `scripts/check_citations.sh`,
  `scripts/task_selftest.sh` chunks 4/8/10. TOOL-102's `done` needed `--force`
  for exactly these five, nothing else.
- **IDEA-230** (filed by keogram.20260813-140537-fca): the "next keeps the
  derived order over the available subset" check (chunk `board order`)
  intermittently prints the available set **without** row A under sequential
  `--jobs 1` runs on macOS, and the same red reproduces on the unmodified base
  tree across consecutive runs — a third, environment-dependent cause beside
  IDEA-225's five. Any script row's `done` can hit it.

**What done looks like.** `scripts/task_selftest.sh` runs green end to end on
macOS on the unmodified base tree, in both the default parallel mode and
sequential `--jobs 1`, across consecutive runs — no flakes, no
environment-dependent reds. The six named checks pass for the same reason the
Linux CI passes them, not because they were weakened: a BSD-vs-GNU difference
is handled in the script or the assertion, a race is serialized or its
assertion moved off the shared state, and each fix names which of the six it
closes. Linux stays green throughout (CI is the regression net for that).

**What it must not do.** Do not weaken, skip, or delete a check to make it
pass — the selftest is the gate every `done` runs, and a check that no longer
tests anything is worse than a red one (it teaches agents to `--force`). Do
not touch the board logic under test (`scripts/task.sh` behaviour) unless a
check is red *because the tool is wrong* — in which case the fix is the tool,
and the check stays. Stay inside the two named scripts; the selftest's own
fixtures are in scope, the product crates are not.

**The extension it leaves room for (D12).** None named — this is a repair to
an existing gate, and D12 does not apply to making a gate honest. The simpler
design wins.
