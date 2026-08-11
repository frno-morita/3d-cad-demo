# .aurora/tasks.d/ — the task graph, one row per file (D69/D70)

Single source of truth for task ids, dependencies and file ownership. Detailed
design notes for each task live in `PLAN.d/<id>.md`, one file per id (D71).
Mutable state is NOT here — a live claim is `refs/aurora/claims/<id>` on the
`board` remote (D73), and a completion is the in-tree marker file
`.aurora/done/<id>`. See `scripts/task.sh`.

## Format

Each `<id>.tsv` holds exactly ONE tab-separated row, whose first field must
equal the filename's stem (`task.sh lint` checks both):

```
id <TAB> wave <TAB> deps(comma or -) <TAB> files(comma or -) <TAB> title
```

Filing a row is creating its file — mint `TOOL-<n>` ids with
`./scripts/task.sh mint task`, never by reading the board. One row per file is
what makes two sessions' filings path-disjoint: nobody rewrites a shared list,
so nothing can be dropped by a stale whole-file write and nothing conflicts
under merge (MIGRATION.md, Stage A).

Rules: own only your listed files. Never edit `crate/src/lib.rs` after
`SETUP-1`. `0.4` and `GATE` were deliberately single-agent — do not split
their successors either when a row says so.

A row about the graph itself (dep pruning, board hygiene) lists the specific
`<id>.tsv` files it edits, never this whole directory. A new row's file is
path-disjoint by construction, so filing must never freeze repo-wide — but a
dir-wide lock makes every other session's filing a foreign-claim collision
for the row's whole life. Measured 2026-08-11: under TOOL-68's
`.aurora/tasks.d` claim, two defect rows went unfileable, TOOL-70/71/72
burned, and the defects were demoted to the idea queue (IDEA-194/195).

## Ordering (D70): derived, not maintained

There is no priority column, and since D70 there is no hand-kept file order
either: `status` and `next` sort rows by how much each unblocks —

  pinned rows (`.aurora/pins`, the user's override, in file order)
  -> not-done rows by TRANSITIVE not-done dependents, most first
  -> ties by wave (dependency depth, lower first)
  -> ties by id (natural order: `1.7` before `1.11`)
  -> done rows, id order, at the bottom.

The old scheme — "the file IS the priority list" (D41) — asked every filer to
place every row and rotted measurably (leaves filed above chain-openers on the
day D70 was recorded). The derived key restates the same documented rule
mechanically, and it costs no writes. A leaf task unblocks nothing, so it is
the right pick only for a surplus agent — the sort now enforces exactly that
instead of asking filers to remember it.

When the user wants a different sequence, the id goes in `.aurora/pins` (one
id per line, `#` comments allowed); pinned not-done rows lead the board in the
pins file's own order. Agents do not edit pins unless the user orders it, and
a pin naming a done or unknown row is a lint finding.

## Waivers

`# lint-waive:` lines live in `.aurora/waivers` (same syntax as always; the
conventions are recorded in `PLAN.d/TOOL-7.md`). A finding that must stand
is waived there with a reason — never "fixed" by adding a retroactive dep edge
to a done row.

`./scripts/task.sh lint` checks the whole directory: one row per fragment,
filename matching the id, five fields, unique ids, deps that exist, no wave
below a dependency's wave, no cycles, and every pair of rows that share a file
(including a directory containing a file) ordered by a dependency path in one
direction. Run it after adding or editing a row.
