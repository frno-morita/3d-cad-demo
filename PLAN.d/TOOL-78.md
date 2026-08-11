### TOOL-78 — the stats stop lying by omission

**Evidence.** Three honesty defects found by the 2026-08-11 stats evaluation,
all in `scripts/agent_stats.sh`. (1) `compactions` is 0 in all 177 rows, but
the query maps a *missing* `session_context_epoch` table to 0 silently
(`2>/dev/null || true` at the compactions block) — "the table does not exist
in this database" and "this session never compacted" are indistinguishable,
while `peak_context` reaches 467,875, so the one field that would show
context distress may simply be blind. (2) `peak_context` is the per-turn
`input + cache_read + cache_write` proxy — a fine upper-bound signal that the
header describes, but nothing in the row or `--report` output names it a
proxy, so readers treat it as window occupancy. (3) `--report` leads with
wall-clock: measured 08-10, one row's `wall_s` is 35,677 with `tool_s` 34,831
(a tool left running ~9.7 h) and another stalls 24,138 s on rate limits —
day-level wall totals overstate effort, and `llm_active_s` is the number the
script's own header calls the generation bound.

**What done looks like.**

1. A cut against a database with no `session_context_epoch` table writes
   `compactions	-` (absent evidence), and only a real `SELECT count(*)`
   result writes a number. Existing rows are corrected only where `-` is
   provable (the table's absence at cut time is not recorded, so a blanket
   rewrite is wrong — document the ambiguity instead and fix rows only via
   `--backfill --update` re-runs against databases that have the table).
2. The row header comment and `--report` name `peak_context` as the
   assembled-prompt proxy (`input + cache_read + cache_write`), one line
   each.
3. `--report` orders its columns so `llm_active_s` leads the time block and
   `wall_s` trails it; the summary line says which number is effort and
   which is elapsed.
4. Selftest: a database without the epoch table produces `-` not 0; one with
   it produces the count; `--report` column order pinned.

**Must not.** No schema break: `schema	1` rows stay readable, and a new
sentinel value (`-`) on an existing key is documented in the header rather
than versioned around. Never load-bearing (D77). Do not widen into new
metrics — this row is about the honesty of the three that exist.
