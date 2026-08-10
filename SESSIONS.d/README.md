# SESSIONS.d — the session log, one fragment per session (D68)

Stage A1 of the git-parallel migration (`MIGRATION.md`, D62): parallel sessions
must never write one file, so the log that used to prepend into `SESSIONS.md`
is now path-disjoint. That file is frozen history; this directory is the log.

- **One file per session.** Mint the path — never invent it:
  `./scripts/task.sh log path <your session id>`
  → `SESSIONS.d/<UTC yyyymmdd-HHMMSSZ>-<session id>.md`. The timestamp makes
  reverse-lexicographic order chronological; the session id in the filename is
  what attributes the entry and what lets `task.sh commit` stage yours (stem
  match) while leaving a neighbour's for their own commit.
- **Content rules are unchanged** (D41/D42): at most ~10 lines — what shipped,
  what the next agent must know, and the test total from your own `done` run,
  the absolute number, never a delta. Anything longer belongs in the task's
  own `PLAN.md` section.
- **Render newest-first:** `./scripts/task.sh log [n]`. Entries before
  2026-08-10 are in `SESSIONS.md` (frozen, newest first there too).
- **Citations here are historical and unchecked** (D32's rule, as in the frozen
  file): they describe the tree at the entry's date; `check_citations.sh`
  reads `PLAN.md` alone.
- This `README.md` is excluded from rendering and from commit's stem match
  (entries start with a digit; the render glob is `[0-9]*.md`).
