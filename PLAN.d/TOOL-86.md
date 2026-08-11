### TOOL-86 — `--backfill` writes rows for sessions that are still running … done 2026-08-11

**Evidence** (measured 2026-08-11 by `moonbow.20260811-134348-1df` while doing
TOOL-84, which had to rewrite the corpus with `--backfill --update`):

- `backfill()` in `scripts/agent_stats.sh` selects every top-level session
  whose `directory` is this project's and writes a row for each. It has no
  notion of a session that has not finished.
- At that moment the database held **214** such sessions against **209** row
  files, and all five of the missing ones were sessions running *right then* —
  the four agents holding live claims (2.10, 2.13, 3.11, 4.5) and the
  backfilling session itself. Every one had `time_updated` within the previous
  13 minutes.
- The consequence is not a wrong number, it is a **conflict on someone else's
  land**. Each of those agents cuts its own row at its finish, in its own
  workspace, as a NEW file; if this session lands a file of the same path
  first, their rebase hits an add/add conflict on a file they never chose to
  write. TOOL-84 avoided it by deleting the five rows by hand before
  committing, which is not a procedure the next corpus rewrite should have to
  remember.
- A row cut mid-session is also simply worse evidence: it records a window that
  has not closed, so its `wall_s`, `llm_active_s` and `ended` are all short by
  the rest of the session. That is exactly the undercount D76 accepts for a
  *live* cut (the session's own closing turns) and then trues up — but here
  nothing will true it up, because the agent's own cut is the thing that
  collides.

**What done looks like.**

1. `--backfill` (with or without `--update`) does not write a row for a session
   whose window is still open, and says how many it skipped, in the same line
   that reports what it wrote.
2. "Still open" is decided from evidence the collector already has, and the
   rule is stated in the header beside the others: the simplest is a
   quiet-period test on `session.time_updated` (a session updated in the last
   N minutes is presumed live), with N a named constant carrying the
   measurement that set it. A live claim's session id is NOT available here —
   the collector reads no board — so do not reach for one.
3. A row that already exists for such a session is still rewritten by
   `--update`: the hazard is creating a path a running session will create,
   not refreshing one that is already tracked.
4. Selftest: a fixture session whose `time_updated` is inside the quiet period
   is skipped by `--backfill` and counted in its output; one outside it is
   written. The existing fixture times are absolute, so the case wants a
   session dated relative to `now` — that is the point of it.

**Must not.** No new metric and no schema change (D77 still: nothing gates on
any of this). Do not widen `files` beyond the collector and its selftest. Do
not make the collector read the board or the claim namespace to answer "is this
session alive" — the collector's independence from the board is what lets
`--attribute` run with no database and no network at all.

**Room left (D12).** If the harness ever records a session-end event, the
quiet-period heuristic is replaced by reading it — so keep the test in one
named predicate rather than inlining a timestamp comparison in the SELECT.
