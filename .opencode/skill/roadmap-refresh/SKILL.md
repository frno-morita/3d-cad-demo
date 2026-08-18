---
name: roadmap-refresh
description: Use when the user picks "Refresh ROADMAP.md" from the run-mode start menu, or orders a regeneration of ROADMAP.md ("refresh the roadmap file", "update ROADMAP.md", "new roadmap snapshot"). Regenerates the dated snapshot tables and appends one snapshot-history row, as a normal claimed task owning ROADMAP.md. Use ONLY for this repo's ROADMAP.md file — the live graph rendering is the show-roadmap skill instead.
---

# Skill: roadmap-refresh

Regenerate `ROADMAP.md`, the human-facing snapshot of shipped work and the
long-term horizon. **This is a claimed task, not a claimless read**
(contrast: `show-roadmap`): `ROADMAP.md` is a tracked shared file, so the
refresh runs under the board's ordinary claim discipline and lands like any
other task. The refresh is the session's ONE task.

**The procedure's source of truth is `ROADMAP.md` itself** — its "How to
regenerate" section. This skill adds only the orchestration wrapper; if this
file and ROADMAP.md ever disagree about the procedure's content, ROADMAP.md
wins and the disagreement is a defect to report.

## The run

1. **Claim first.** File a one-off row and open the session on it:

   ```sh
   ./scripts/task.sh session <stem>          # if this session has no id yet
   ./scripts/task.sh file task <who> --deps - --files ROADMAP.md \
     -- "Refresh ROADMAP.md snapshot (user-ordered YYYY-MM-DD)"
   ./scripts/task.sh start <the minted id> <who>
   ```

   Work in the workspace `start` prints, per D75. Fill the brief's four
   sections briefly (evidence = the user's order; done = a new dated
   snapshot + one appended history row).

2. **Gather, never re-derive** (TOOL-385's one-parser rule):
   - `./scripts/task.sh roadmap` — counts, pins, critical path. Numbers come
     from here only; no hand-grep over `.aurora/tasks.d/`.
   - `pnpm test:core:quiet` — the `TOTAL:` line is the test number.
   - `PLAN.md` — the phase checklists, "The long horizon" (D102 or its
     successor), and any decisions recorded since the date in ROADMAP.md's
     last snapshot row.

3. **Amend the tables** per ROADMAP.md's own procedure: flip statuses
   (shipped / in flight / horizon), add landed milestones, retire themes the
   board has closed, refresh the "In flight" themes and critical path,
   update the "Generated" line — and **append exactly one row to the
   snapshot history**. The history is append-only: never rewrite or delete
   old rows; the comparable time series is the point.

4. **Close per AGENTS.md**, nothing special: `done` (docs-only rows still
   run the full gate), brief heading tick, session-log fragment, stats row,
   `finish`. Then the normal-run end-of-run menu.

## Must not

- **No status invention.** A milestone is "shipped" only if the board/PLAN.md
  says so; when unsure, leave the row and say so in the report.
- **No scope creep.** The row owns `ROADMAP.md` alone — README.md, PLAN.md
  and the briefs belong to other rows; a defect noticed there is filed, not
  fixed here.
- **No new derivations.** A number `task.sh roadmap` cannot produce is a
  missing feature of that subcommand — report it rather than computing it
  by hand.
- **Never fold the refresh into another task's session.** Agents do not
  hand-maintain ROADMAP.md mid-task (TOOL-499's maintenance model); this
  dedicated run is the only writer.
