# .aurora/ideas.d/ — the live idea queue, one row per file (D69)

The 140 rows filed 2026-08-05..08 are FROZEN in `.aurora/ideas-archive.tsv`
(D42): the queue reached 62 open in four days and re-reading it cost more than
it returned. The archive is greppable history, never linted, never triaged; a
defect it holds is re-filed here (or straight onto the board via
`task-proposal`) when someone hits it again.

## Format

Each `IDEA-<n>.tsv` holds exactly ONE tab-separated row, whose first field
must equal the filename's stem (`task.sh lint` checks both). Ids continue past
the archive's ceiling, gapless — mint with `./scripts/task.sh mint idea`,
never by reading the directory:

```
id <TAB> status <TAB> raised-by <TAB> idea: what, and why it matters <TAB> outcome
```

- status: `open | promoted | rejected | decide | settled`
- outcome: `-` while open; the task id once promoted; a one-line reason if
  rejected; the question if `decide` (only the USER can answer those, and
  every session's final message re-reports them — D18); the `D<n>` holding
  the answer if `settled`. Corrections are trailing ` || `-separated
  `corrected <YYYY-MM-DD> by <agent>: <what changed>` segments (D34).

Filing a row is creating its file; flipping a status (a triage pass, or a
promotion) is editing that one row's file. No ordering semantics: the queue
has no priority order since D69 — open rows print oldest-id-first, and a
queue small enough to hold priority in file order is small enough not to
need one (D42 keeps it near empty).

## The bar (D41)

A DEFECT, a BLOCKER or a REQUIREMENT, with a named file and a stated
consequence. No observations, no restatements of recorded decisions, no style
notes; advice addressed to one unclaimed row goes in that row's
`PLAN.d/<id>.md` brief (D71). Idea column <= ~500 chars; verdicts and
corrections <= ~300; a correction only when a premise FLIPS. Most sessions
file zero rows.

## Triage

THERE IS NO STANDING TRIAGE TASK (D42): the user asks for a pass when the
queue warrants one, and a pass runs ONLY on a Fable-family model (D55) — any
other session ordered to run one declines and reports. A pass may reject on a
row's own text, re-measures only what it promotes, promotes AT MOST THREE
(D55, raising D13's one; D14's cheap-outcomes-first order and task-proposal
rigor per promotion unchanged), and never judges rows its own session raised.
`raised-by` is the full session id (`task.sh session <stem>`).

Waivers (burned ids and the like) live in `.aurora/waivers`.
