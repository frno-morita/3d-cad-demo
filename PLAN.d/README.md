# PLAN.d/ — the per-task briefs, one file per id (D71)

The design notes PLAN.md used to hold as `### <id> …` sections, split so that
two sessions writing two briefs touch two files (MIGRATION.md, Stage A4).
PLAN.md keeps everything that reads as one argument — the goal, the decision
log, the phase narrative, the coordination prose — and this directory holds
what is keyed by a single task id. A handful of pre-D71 done rows keep their
notes as `####` subsections inside PLAN.md's narrative (the Wave 2.5 block);
readers scan both homes, so nothing points here exclusively.

## Format

One file per id, named `<id>.md`, opening with the same heading shape the
sections always had:

```
### <id> — one-line summary (filed by <who>, <date>)
```

Body: the evidence, what done looks like, the boundaries, and the D12
extension if one is named — the four things the task-proposal skill requires.
`task.sh show <id>` (and therefore `claim`) prints the file in full, which is
what lets the row's title in `.aurora/tasks.d/` stay one line. When the task
is finished, append `… done <YYYY-MM-DD>` to the heading — `task.sh done`
prints the exact line to edit.

## Rules

- **Creating a brief is filing it.** Write the file in the same session that
  files the row. `task.sh commit` stages changed briefs for you, per file,
  and names every one it carries in its report.
- **Citations are checked here** exactly as in PLAN.md (D24):
  `scripts/check_citations.sh` scans every `*.md` in this directory, briefs
  are LIVE prose — cite `file#anchor`, never a line number — and `done` and
  `commit` both run the checker.
- **Ids in prose are load-bearing.** These files feed the mint ceiling, so a
  number written here stays burned. Never write a concrete unfiled id as an
  example; write `TOOL-<n>`, `IDEA-<n>`, `D<n>`.
- **A brief is not a row.** The graph lives in `.aurora/tasks.d/`; nothing
  here creates, orders, or completes a task.
