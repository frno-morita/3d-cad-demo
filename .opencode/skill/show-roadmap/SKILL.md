---
name: show-roadmap
description: Use when the user picks "Show roadmap" from the run-mode start menu, or asks "what does the roadmap look like", "show me the plan", "what blocks what", or "what should I do next" in a claimless session. Renders the roadmap graph (phases, live board by wave and dependency, states, pins) plus the blocking-chains summary — all from `task.sh roadmap`, never re-derived by hand. Claimless per D90: hold NO claim while the user reads. Use ONLY for this repo's roadmap rendering.
---

# Skill: show-roadmap

Render the roadmap the user orders work from. **You hold no claim** (D90):
this skill runs beside the evaluation pass as a claimless menu branch. It
mints a session id if the session has none, cuts a stats row at the end
(`session_kind` derives, TOOL-164), and files nothing.

**You format; you never compute.** Every number comes from one read-only
command:

```sh
./scripts/task.sh roadmap
```

task.sh owns the derivation (TOOL-386): the wave table is the same Kahn walk
`status` prints, the states are `state_of`, the dependents are the same
closure `ordered_rows` sorts with, and the critical path is read off the
wave table by max-wave descent. Re-parsing `.aurora/tasks.d/` yourself is a
second graph computation — the exact fork this skill exists to prevent
(TOOL-385's one-parser rule). If the output looks wrong, the fix belongs in
task.sh, not in a local correction.

## The dataset

`task.sh roadmap` emits five blocks, each introduced by a `## <name>`
header. Parse by splitting on those headers, never on blank lines:

- `## counts` — `done` / `notdone` / `available` / `blocked` / `claimed`
  totals, tab-separated.
- `## pins` — the user's pinned ids, one per line, in the pins file's own
  order. Empty when no pins are in force.
- `## critical-path` — the longest serial dep chain among not-done rows,
  one id per line, deepest row first. This is the chain that bounds the
  schedule.
- `## unblock` — one tab-separated row per **available** task:
  `id<TAB>frees…`, where `frees…` is the space-separated not-done rows that
  transitively depend on it (what claiming it unblocks).
- `## rows` — every row in board order, tab-separated with a header line:
  `id  wave  state  frees  dependents  title`. `state` is one of
  `done|available|blocked|claimed`; `dependents` is the same space-separated
  list (empty for done rows).

## What to render

Three sections, in this order. ASCII only — no Graphviz, no image library,
no new dependency (TOOL-386's hard constraint).

### 1. Roadmap headline

One short paragraph from `## counts`: how many rows are done vs live, how
many are claimable right now, how many are held. If `## pins` is non-empty,
name the pins here — they are the user's own override and lead every
ordering.

### 2. The board, grouped by wave

Render the not-done rows from `## rows` grouped by their `wave` value,
lowest wave first — a wave band is what can run in parallel, and the depth
IS the schedule shape. Within a band keep board order (the file already
arrives that way). Mark states so they read at a glance, e.g.:

```
wave 0 ── can start now
  TOOL-291  (frees 2)  Name-keyed canonical re-encode…
  TOOL-311  (frees 1)  Write down the two load-bearing proofs in offset…
wave 1 ──
  TOOL-371  (frees 4)  Help button in the header…
  TOOL-290  (frees 3)  Session::from_document host-wiring…
  …
  TOOL-386  [CLAIMED by lumen.…]  (frees 3)  Show roadmap menu…
```

- Truncate titles to roughly 80 characters; the dataset carries full
  titles, the display does not need them.
- `[CLAIMED by <owner>]` for claimed rows (the owner comes from
  `./scripts/task.sh claims`, one extra read-only command — or simply mark
  `[CLAIMED]` if you want to stay with the single dataset).
- Done rows: do NOT list them. The `## counts` line already carries their
  number; 460 tombstones are not a roadmap.
- Mark pinned rows with a `★` or `(pinned)` — pins lead the derived order,
  and the user must see their own override reflected.

If PLAN.md phase context helps the read (the F-track, the current phase),
summarize it in one or two lines at the top of this section — read the
"You are here" block, do not re-narrate the file.

### 3. Blocking chains

The three numbers the user orders work by (TOOL-386's brief):

1. **The critical path** — render `## critical-path` as one arrow chain:

   ```
   TOOL-290 → TOOL-295 → TOOL-296 → TOOL-297   (the serial spine; nothing
   else shortens it — everything else is width)
   ```

   Note what each link waits on when the first link is not available: the
   chain is printed deepest-first by the dataset, so present it in working
   order (reverse the lines: the last line is what can start first).

2. **What claiming each available row frees** — from `## unblock`, the top
   few rows by how much they unblock:

   ```
   TOOL-371  frees 4  (TOOL-374, TOOL-343, TOOL-372, TOOL-358)
   TOOL-290  frees 3  (TOOL-295, TOOL-296, TOOL-297)  ← on the critical path
   TOOL-314  frees 3  (TOOL-320, TOOL-323, TOOL-359)
   ```

   Flag any row that sits on the critical path AND is available — that is
   the claim that shortens the schedule, not just widens it.

3. **What the pins gate** — for each pinned id, its state and its
   dependents count from `## rows`. A pinned row that is blocked tells the
   user their priority is waiting on something specific; name the blocker
   if it is visible in the dataset.

## After the rendering

Present it and stop. Then, per the run-mode menu contract, the session
ends: offer the user their next move (the end-of-run question the run-mode
instructions specify for this branch — typically "order work / exit"),
cut the stats row (TOOL-164: `./scripts/task.sh stats <ses_id> <your id>`),
and close. **Do not claim a task in this session.** The whole point of the
branch is that the user reads the map with the board untouched — the
evaluation pass is the precedent (D90).

## What this skill must never do

- **Never re-derive the graph.** No `grep` over `.aurora/tasks.d/`, no
  hand-counted dependents, no re-implemented critical path. One command:
  `task.sh roadmap`. A number you cannot get from it is a missing feature
  of the subcommand — report it, do not patch around it.
- **Never claim.** Not "just to check something" — the claim guards key on
  the stem, and a read that becomes a claim blocks the board while the
  user reads (D90's measured harm).
- **Never file rows.** Noticed a defect while reading the graph? Report it
  in the closing message. Filing is a task session's work, after a claim.
- **No new tooling.** ASCII rendering from the dataset. No graphviz, no
  npm packages, no generated images (TOOL-386, and D22's npm ban stands
  everywhere).

Base directory for this skill: the repo root; `task.sh` is `./scripts/task.sh`.
