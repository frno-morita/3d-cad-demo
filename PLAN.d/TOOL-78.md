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

**Since TOOL-77 landed (2026-08-11, riometer.20260811-113949-825).** Two
facts that change what you will read in the file, neither of them a new
requirement here:

1. **Rows are `schema 2`.** One key was added — `task_source`
   (`live`/`claim-log`/`marker-window`/`-`), naming where the row's `task`
   came from. Every key this row names is untouched, and reading stayed
   key-by-key, so "schema 1 rows stay readable" holds in both directions;
   the bump is what the versioning note in the header asks for when a key
   appears, and it is the precedent for `compactions -` if you decide that
   needs one.
2. **`--backfill --update` no longer blanks what it cannot re-derive.**
   `collect_one` takes a `prev` row and fills `task`/`task_source`/
   `claimed_at`/`diff_*` from it; derived attributions are deliberately NOT
   preserved (they are re-derived, which is what keeps the pass idempotent).
   Point (1) of this brief tells you to fix `compactions` rows "only via
   `--backfill --update` re-runs" — that path now preserves live-cut fields
   while it does so, which is what makes the re-run safe to recommend.

Also newly possible, and NOT claimed by this row: 149 of 199 rows now carry
a task, so a per-task view of `--report` (cost/wall grouped by `task`) would
answer the question the 2026-08-11 stats evaluation was actually asked. It
takes an ad-hoc `awk` today. Fold it in only if the user asks — "do not
widen into new metrics" above still governs this row.

**Shipped 2026-08-11 (steve.20260811-131125-d7e).** All four conditions, no
schema bump, no new metric — `.aurora/stats.d` rows still read `schema 2`.

1. **`compactions` tells absence from zero.** `collect_one` asks
   `sqlite_master` for `session_context_epoch` first and writes `-` unless the
   table is really there; the count query's result is accepted only when it is
   an integer, so a lock or a schema change leaves `-` too, never a fabricated
   0. Existing rows are untouched, as the brief required, and the ambiguity is
   documented in the file header instead.
2. **Two measurements settle what the field can ever say**, and they are in
   that header so the next reader does not re-derive them. Against the live
   13.7 GB database: the table **is** present and is **empty** — 0 rows over
   every session — so the corpus's zeros are real query results, not the
   masked absence; and its `session_id` is a **PRIMARY KEY**, so `count(*)`
   per session is 0 or 1 *by construction*. The field is an indicator that an
   epoch row exists, never a tally of compactions. (Recorded as a correction
   on IDEA-187, whose "compaction loss size" metric has no source here.)
3. **`peak_context` is named a proxy in all three places a reader meets it**:
   the header (a paragraph that now says what it is *not* — no window-occupancy
   figure exists in the database), `--report`'s legend line, and the pasted
   summary block, where it costs the four characters of `(proxy)`.
4. **`--report`'s time block reads `llm tool wall`** — effort first, elapsed
   last — and the totals line says which is which: `llm 111.4h effort, wall
   181.7h elapsed`, with a legend line noting that wall also holds tool time,
   stalls and idle. Over the real 202-row corpus that is the difference
   between reporting 182 h of work and 111 h of it.

Selftest: 1155 checks pass (was 1150). The five new ones were **watched fail**
against the pre-change collector — a suite nobody has seen fail is not
evidence — and the no-epoch case shares one fixture database with the
present-table case, differing in the dropped table and nothing else.

**Found while measuring, filed as TOOL-84:** `tool_s` is ~0 on the live
database (217 tool calls summing 16.9 s, 15.9 s of that a single call), so
`llm_active_s = span − tool − stall` is billing tool execution as generation —
in the very column this row just promoted to "effort". The arithmetic is
right; the part-window shape the harness records has moved. IDEA-186 predicted
exactly this failure mode and predicted the fixture would stay green through
it, which it did.
