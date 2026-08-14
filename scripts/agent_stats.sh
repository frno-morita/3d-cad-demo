#!/usr/bin/env bash
# agent_stats.sh -- session telemetry collector (D76, user-ordered 2026-08-11).
#
# WHAT THIS IS. Every agent session burns model quota, and until now nothing
# in the repo recorded how much or on what. The opencode harness already
# stores everything needed in its local SQLite database -- per-session token
# aggregates, per-message token counts and timestamps, per-tool-call windows
# -- so this script derives one small row file per session from that database
# and puts it under version control, where an orchestration-improvement pass
# can analyse it later. The database is the SOURCE OF TRUTH; a row file is a
# cached derivation and can be regenerated at any time (`--backfill --update`),
# which is also what trues up a row cut moments before a session's final turns.
#
# PRIVACY RULE, load-bearing: the database holds full conversation content.
# Nothing but NUMBERS, IDS and the session TITLE may leave it for the repo.
# No message text, no tool output, no file paths from parts. Keep it that way.
#
# THE TIMING MODEL (re-measured 2026-08-11 for TOOL-84, against the live
# 13.7 GB database and against a session run deliberately to time it -- do not
# re-derive it from guesswork, and do NOT read `state.time` for it):
#   - an assistant MESSAGE spans a whole step chain: its time.created ->
#     time.completed window CONTAINS that step's parts;
#   - consecutive assistant messages within a turn chain nearly gap-free;
#   - the gaps BETWEEN assistant activity are waiting: user input, menus,
#     harness overhead;
#   - a TOOL part's CALL WINDOW is the part row's own two columns:
#     `time_created` is written when the call's arguments finish streaming --
#     which is when the harness begins executing it -- and `time_updated`
#     when the result is stored. Measured in ses_00eefcd5effe..., which ran
#     sleeps of known length for this purpose: `sleep 5` recorded a 5,024 ms
#     row window, and two PARALLEL sleeps of 3 s and 9 s recorded 3,582 ms and
#     9,029 ms. The excess is the earlier call's argument-streaming lead,
#     ~0.6 s at worst, so the window is an upper bound on execution and a
#     tight one.
#   - `state.time` is NOT that window and, in this corpus, never was. Its
#     start stamp is written at COMPLETION, so the window collapses to
#     nothing: over 19,126 tool parts the MEDIAN `state.time.end -
#     state.time.start` is 4 ms on every single day from 2026-08-02 to
#     2026-08-11, against a median row window of 1.0-2.0 s. The `sleep 5`
#     above recorded 4 ms of it. Only tools that update their part mid-run
#     keep a true state window -- `question` (the user thinking) and `task`
#     (a subagent) -- which is why the shape looked sound wherever those
#     dominated, and why 217 real tool calls could sum to 16.9 s (TOOL-84).
#   - `time_updated`, by contrast, IS the harness's own completion stamp: it
#     lands within 5 ms of `state.time.end` for 19,089 of those 19,126 parts
#     and never more than 34 ms after it. Only the START of the window is an
#     inference; the end is measured.
# Hence:
#   tool_s       = UNION of the tool parts' [time_created, time_updated]
#                  windows                                   [execution]
#                  -- a union, not a sum: parallel calls in one step overlap,
#                  and summing them would bill the same seconds twice.
#   llm_active_s = SUM(assistant spans) - tool - stall        [generation]
#   idle_s       = wall - SUM(assistant spans)                [waiting]
# with two refinements measured on the same data:
#   - `question` tool windows are the USER thinking, not execution; they stay
#     inside tool_s (the harness ran a tool for that whole window) but are
#     also broken out as tool_question_s so an analysis pass can reclassify
#     them as waiting;
#   - a STALL is a gap >= 30 s inside one assistant message that no part
#     window covers -- measured against the running MAXIMUM end of the
#     preceding windows, not the previous window's end, because parallel
#     calls finish out of order and a short call landing beside a long one
#     would otherwise open a gap the long one was covering.
#     The database cannot say WHICH wait a stall was: a permission dialog
#     held open, a provider queue or rate-limit retry, and a long cache-miss
#     prefill all look identical (the permission table records project-level
#     grants, not per-session waits). So read the derived numbers as BOUNDS:
#     llm_active_s is a lower bound on generation (short prefills stay inside
#     it; the 30 s threshold is why), tool_s an upper bound on execution (a
#     call that waits on a permission dialog waits inside its own window),
#     stall_s an upper bound on the waiting that is left.
#
# WHAT THIS CORRECTS. The pre-TOOL-84 model summed `state.time` windows, so
# tool execution reached the row as ~0 and was billed to llm_active_s -- the
# column TOOL-78 had just promoted to "the effort figure" -- while any tool
# call over 30 s ALSO showed up as a stall, because its collapsed window left
# an uncovered gap the length of the call. Both errors are measured on the
# overnight S5 migration run (ses_0126ae682ffe...), whose numbers D76 quotes:
#
#   was:  wall 463m = llm 55m + tool  5m + stall 402m + idle 1m
#                     ("hours of rate-limit backoff", D76)
#   is:   wall 463m = llm 42m + tool 419m + stall   0m + idle 1m
#
# The 402 m was never backoff. 22,463 s of it -- 6.2 h -- is ONE bash call's
# window, and 312 s more is the next: an overnight run whose tool call waited
# for a human. That is a finding the old numbers could not express and the new
# ones state plainly; nothing here can say whether the wait was a permission
# dialog or a hung command, and the row does not guess.
#
# Over the whole corpus the same rewrite (209 rows, `--backfill --update`,
# 2026-08-11) moves:
#
#   llm 112.7h -> 99.8h,  tool 48.2h -> 80.0h,  stall 17.4h -> 0.0h
#
# and that last figure is the one to read twice: all 406 "stalls" the old
# model found were tool calls whose window had collapsed, and NOT ONE row of
# the corpus now shows an in-message gap that no part covers. The metric is
# kept -- it is still the only thing that would catch a provider queue or a
# rate-limit retry inside a step, and a future harness may well produce one --
# but nothing in this repo's history was ever measured to be one, and a reader
# who meets `stall_s 0` should read it as "not seen", not as "impossible".
# Waiting between steps is not a stall and never was: it lands in idle_s.
#
# THE SHAPE GUARD, and why tool_s may be `-`. A window source that stops
# meaning what it meant is exactly how the bug above survived a green
# selftest, so the derivation now refuses to report a number it cannot
# believe: when a session made at least TOOL_SHAPE_MIN_CALLS tool calls and
# the MEDIAN call window is under TOOL_SHAPE_MIN_MS, the shape is
# unrecognised and `tool_s`, `tool_question_s`, `stall_s`, `stall_n` and
# `llm_active_s` are all written `-` -- absent evidence, the sentinel TOOL-78
# gave `compactions` -- rather than a zero that reads as "no tool ran". The
# five degrade together because they read ONE source: with call windows
# unreadable, a gap no window covers is not evidence of waiting either.
#
# The floor is 10 ms, re-measured for TOOL-162 (2026-08-14, against the live
# 15 GB database; TOOL-84's original 50 ms was set from a corpus whose only
# shapes were Claude at 1.0-2.0 s and the collapsed 4 ms). Three shapes now
# exist, and they separate cleanly:
#
#   collapsed `state.time`  median 4 ms -- the defect this guard exists for;
#                           it held every day from 2026-08-02 to 2026-08-11,
#                           and 4 ms sits 2.5x UNDER the floor.
#   fast provider           median 14-47 ms -- Kimi-K3 warm-cache tool calls
#                           genuinely complete in 10-27 ms (ls, grep, cat:
#                           measured per-window distributions, not inferred);
#                           20 of 27 measured Kimi sessions sit here, and
#                           50 ms blinded every one of them.
#   ordinary provider       median 256-4,582 ms over 270 Claude sessions --
#                           25x over the floor, so the guard costs them
#                           nothing either way.
#
# What the floor must do is keep the collapsed shape blind: a harness that
# stops bumping `time_updated` produces windows that ARE zero (0-4 ms, the
# `ses_statBlind` fixture's point windows), and 10 ms keeps that family out
# with the same 2.5x margin the re-measured fast shape clears it by. The next
# provider with a new window shape gets its tier the same way -- measure the
# corpus, record the numbers here, move the constant once -- not by
# special-casing a model name: the guard keys on the measured window shape
# alone, and provider identity is at most a hint recorded in this chapter.
#
# PEAK CONTEXT is a PROXY, and saying so is the point of the name being long.
# `peak_context` is MAX, over the session's assistant messages, of
# input + cache.read + cache.write -- the prompt the harness billed for that
# turn. It is therefore an upper-bound signal for how close the window came
# to its ceiling, and it is the number that explains quota burn (every turn
# re-bills the cached prompt) and mid-task compaction. It is NOT a measured
# window occupancy and nothing here compares it to a model's limit: no
# such figure is in the database. `--report` and the pasted summary block
# label it a proxy for the same reason -- a reader who meets the number in a
# table rather than in this file is told there too (TOOL-78).
#
# COMPACTIONS, and why the value may be `-`. The count comes from
# `session_context_epoch`, a table younger than some databases; a query
# against one that lacks it used to fall through `|| true` into 0, so "this
# harness records no epochs" and "this session never compacted" were the same
# number. In a corpus whose 177 rows all read 0 that made the one field that
# would show context distress unreadable. So the row now writes `-` -- absent
# evidence -- unless `sqlite_master` actually holds the table, and a number
# only when a real SELECT returned one. No schema bump for it: `-` is this
# format's existing sentinel for "not known" (`task`, `diff_*`, `parent` all
# use it) on a key that already exists, and every consumer prints the field
# rather than computing on it.
#
# Two measured facts about that count, so nobody reads more into it than it
# holds (2026-08-11, against the live 13.7 GB database): the table IS present
# there and is EMPTY -- zero rows over every session -- so today's zeros are
# real query results, not the masked absence above. And its `session_id` is a
# PRIMARY KEY, so `count(*)` for one session is 0 or 1 by construction: the
# field is an INDICATOR that an epoch row exists, never a tally of how many
# times a session compacted. Existing rows are left alone deliberately:
# nothing recorded whether the table was there at cut time, so rewriting them
# to `-` would be exactly the guess this change removes. A `--backfill
# --update` re-run corrects them -- to the count where the table is there, to
# `-` where it is not.
#
# SUBAGENTS: child sessions (session.parent_id) have their OWN rows in the
# database with their own token counts. A row file is written only for
# TOP-LEVEL sessions; descendants fold into the parent's sub_* fields
# (recursive, so a subagent's subagent still counts). One session, one row,
# no double counting -- an analysis pass sums own + sub_* for totals.
#
# STILL-RUNNING SESSIONS, and why `--backfill` skips them (TOOL-86). A row for
# a session that has not finished is not merely early -- it is a CONFLICT on
# somebody else's land. Every agent cuts its own row at its finish, in its own
# workspace, as a NEW file at .aurora/stats.d/<its id>.tsv; a backfill that
# lands that same path first turns their rebase into an add/add conflict on a
# file they never chose to write. Measured while TOOL-84 rewrote the corpus:
# the database held 214 selectable sessions against 209 rows, and all five of
# the missing ones were running RIGHT THEN -- the four agents holding live
# claims plus the backfilling session itself, every one updated within the
# previous 13 minutes. That run had to delete the five rows by hand.
#
# The database records no session-END event, so liveness is a PRESUMPTION from
# quiet: `session_is_live` (one predicate, deliberately -- see D12 below) reads
# `session.time_updated` and calls a session still open when it was updated
# inside the last LIVE_QUIET_S seconds. The constant is 30 min against a
# measured median longest-quiet-stretch of 171 s per session (221 top-level
# project sessions, 2026-08-11), so it clears the ordinary rhythm by ~10x and
# the 13-minute observation above by better than 2x. It is not a proof and the
# tail says so: 31 of those 221 sessions contain SOME stretch over 30 min and
# the 90th percentile is 2.3 h, because a tool call waiting on a human updates
# nothing while it waits. A session caught mid-wait is still written, so the
# hazard is reduced, not removed.
# The asymmetry is what sets the value: skipping a session that had in fact
# finished costs one delayed row -- the next backfill writes it, and its own
# live cut usually already did -- while writing one that is still running
# costs another agent a conflicted rebase.
# Only the CREATION of a row is skipped. A row that already exists is
# refreshed by `--update` as usual: the hazard is minting a path a running
# session will mint, not rewriting one that is already tracked (that path is
# on the integration line already, so no add/add is possible on it).
# D12's room: when the harness records a session-end event, this predicate's
# BODY reads it and every caller here is unchanged -- which is why the test is
# a named function and not a timestamp comparison inlined in the SELECT.
#
# The same is true of the done-events fetch below (TOOL-165): the ONE place
# the ref namespace is read, so a board schema change touches this body and
# nothing that calls it.
#
# DEGRADE, never guess: no sqlite3 or no database file is exit 3 with a
# legible line (CI has neither; the selftest skips there). An unknown session
# id is exit 1. The database is only ever opened read-only, with a timeout,
# because the opencode server is usually live and writing WAL beside us.
#
# Row format: .aurora/stats.d/<session-id>.tsv, `key<TAB>value` lines, first
# line `schema<TAB>2`. Key-value rather than one N-column row so that adding
# a metric later does not break every existing row, and so a human can read
# one file without a header legend. Rows are path-disjoint per session, so
# they merge cleanly by construction (the D69 argument). Schema 2 adds one
# key, `task_source`, for the attribution below; every other key is unchanged
# and a schema-1 row still reads correctly key by key.
#
# ATTRIBUTION (TOOL-77): which TASK a session's burn belongs to. A live cut
# knows -- `task.sh stats` passes the caller's claim -- but 168 of the first
# 177 rows were backfilled, where nothing in the database names a task, so
# per-task cost analysis was impossible over 95 % of the corpus. The backfill
# therefore DERIVES the attribution from two sources, strongest first, and
# records which one spoke in `task_source`:
#
#   live           the claim `task.sh stats` passed at cut time. Never
#                  overwritten and never re-derived; the backfill preserves
#                  it (with claimed_at, aurora_session and the diff_* the
#                  live cut measured) instead of blanking it as it used to.
#   claim-log      the session's OWN tool output carries `CLAIMED <task> by
#                  <owner>` -- task.sh's claim receipt, printed by nothing
#                  else. Direct evidence that THIS session claimed that task.
#                  Accepted only when the receipt's owner id was minted
#                  inside this session's window (a receipt quoted from
#                  another agent's session fails that), or, for the bare
#                  stems of the pre-D33 era, when the task exists on the
#                  board. Only the two IDS leave the query -- the privacy
#                  rule above is why the match is a regex and not a dump.
#   marker-window  `.aurora/done/<id>` carries `owner:` (a session id whose
#                  tag is its mint time) and `finished:`. A marker whose mint
#                  AND finish both fall inside exactly ONE session's window
#                  attributes that session. More than one candidate, or none,
#                  leaves `-`: the rule is the file header's own -- degrade,
#                  never guess -- and a window overlap is not evidence.
#   -              unattributed, and honestly so. Sessions that claimed
#                  nothing (evaluation passes, ideas passes, menus) end here
#                  by construction, and so does every ambiguous case.
#
# `finished-by:` (takeover credit, IDEA-157) wins over `owner:` where it
# exists: it names the session that actually ran the gate. The end of a
# window carries a tolerance (ATTR_SLACK_S, 15 min) because a row cut before
# its session's closing turns records an `ended` that is early by exactly
# those turns. Nothing may GATE on the result (D77): the field is analysis
# input, and `-` is a legitimate value for it.
#
# SESSION_KIND (TOOL-164): WHAT a session was, as a closed vocabulary --
# `task|eval|ideas|menu|migration|user-order` -- recorded beside `task`, which
# keeps holding real board ids or an honest `-`. The corpus's blind spot was
# the claimless quarter: 58 of the first 316 rows carried `task='-'`, and
# `task` could not say why (evaluation pass? ideas pass? menu? migration?
# user-ordered work?) without polluting per-task aggregates with pseudo-ids --
# the shape the 2026-08-14 panel rejected. A schema-2 key is exactly the seam
# the format was built for (the header above: "a metric later does not break
# every existing row"), so the kind rides as one more key, derived, NEVER
# claimed: no kind is minted, gated on, or accepted as an argument.
#
# The derivation, strongest evidence first, degrade-never-guess throughout:
#
#   task        the row carries a task attribution -- live at cut time (the
#               caller's claim), or derived by the attribution pass
#               (claim-log / marker-window). A session that claimed a board
#               task IS a task session whatever else it also did.
#   eval        the harness's own `agent` field names `evaluate` -- the
#               evaluate agent runs under its own registered agent name, and
#               the field is the harness's record, not a text match.
#   ideas       the session's OWN parts carry the ideas-pass template's
#               command path (`.opencode/command/ideas-pass.md`) -- direct
#               evidence the template drove the session, read through the
#               same receipt channel claim_receipts already uses.
#   migration   the session's own parts name the migration marker
#               (`MIGRATION.md` beside a migration step) -- the S5-era
#               sessions that predate the board's current shape.
#   menu        the session's own parts show the run-mode menu's own text
#               (the `[auto: session start]` trigger or run-mode.md) AND
#               nothing narrower attaches -- a menu session that presented a
#               choice and ended there. A menu that led to a claim is `task`;
#               one that ran an ideas pass is `ideas`: the narrower kinds win
#               because they name the work, and `menu` is the kind of a
#               session whose whole product WAS the choice.
#   user-order  none of the above: a claimless session on the user's direct
#               instruction -- a typed custom answer, a question, a doc fix.
#               This is the HONEST default, not a failure: a typed "fix X"
#               and a menu pick that ran no template are indistinguishable in
#               the database, and the rule that governs everything here is
#               the file's own -- degrade, never guess. A kind that cannot
#               be told from a typed answer is not assigned.
#
# The live cut derives from what collect_one already has (task arg, agent
# field, receipts); `--backfill --update` re-derives it over the corpus the
# same way, so old rows GAIN the key without a schema bump -- `row_val`
# already reads an absent key as `-`, and a row predating the key simply
# reads `-` until a rewrite classifies it. TOOL-165 (gate-pass-first-try) is
# the next key added by this same discipline.
#
# What this must never do (the panel's rejections): mint pseudo-task ids into
# `.aurora/tasks.d/` or the `task` field (an evaluation pass has no `done`
# gate, and forcing one re-teaches the field to tolerate non-board ids); make
# kinds claimable; or break schema-2 readers -- the key is additive, and `-`
# stays the sentinel for "not known".
#
# DONE_REFUSALS (TOOL-165): gate-pass-first-try, the quality discriminant
# flat-rate model routing needs (the corpus shows the cheaper model at wall
# parity with the premium one, so what separates routings is whether the
# first `task.sh done` PASSED or refused and re-ran). A refusal is a
# gate-failed attempt that still consumed a claim-slot: the cleanest
# per-session quality signal under any pricing model.
#
# THE SOURCE, and why. The brief offered two: the events refs
# (refs/aurora/stats/done/*, D77) or an explicit counter the stats cut
# records. The events refs win on every axis that matters here:
#   - HONEST SOURCE, EXISTING PIPELINE. Every terminal outcome of cmd_done's
#     verification phase already records one blob -- result (green/red/
#     forced), verdict, attempts, at -- so a refusal is a FACT the gate
#     itself recorded, not a counter a second writer must keep in step.
#     Counting bash tool_errors instead is NOT a refusal counter: it
#     aggregates every failed bash call in the session, and this script's
#     privacy rule (lines 14-16) forbids grepping refusal TEXT to narrow it.
#     Exit codes are exactly what the events carry; message content never
#     leaves the database, and nothing here reads it.
#   - DEGRADES TO '-', NEVER GUESSES. The refs are board state: a session
#     whose events another machine recorded is still counted (the fetch is
#     over the shared board), and a session cut with no board reachable
#     writes '-' -- the schema-2 sentinel -- rather than a zero that reads
#     as "green first try". Zero refusals is a MEASURED answer (the events
#     exist and none is a red this session recorded) or it is absent; it is
#     never invented. The counter alternative dies here: an explicit counter
#     at stats time can only count what IT saw, so a session whose refusals
#     happened before the counter existed (the whole corpus today) reads 0
#     forever -- the guard IDEA-26 names. The events are the corpus's own
#     memory, readable back to D77's first gate.
#   - NEVER A GATE. The count is routing-quality INPUT, not a performance
#     review and nothing anywhere sums it into a threshold: a session with
#     done_refusals 3 and a green finish is a SUCCESS the fix-and-re-run
#     loop is built for ("its value is the fix-and-re-run loop"), and a
#     first-try-pass rate is a per-model, per-task-family aggregate in
#     agent_report.sh, never a per-session verdict.
#
# THE DERIVATION. Count `done` events (result green|red|forced) whose `by:`
# stem matches the session's aurora_session stem and whose `at:` falls inside
# [claimed_at, ended + ATTR_SLACK_S]; refusals = all such events - 1 (the
# final green). A session with no claim writes '-' (no gate ran), as does
# any cut where the board is unreachable. The attr.awk window arithmetic
# (iso2ep/mint2ep/stem_of) is the precedent this reuses: same slack, same
# stem-keyed ownership, same never-guess asymmetry.
#
# The D12 extension is named in the brief: a future `done` recording refusal
# REASONS by class (test red, lint red, anchor broken) rides the SAME key --
# the count is the floor, the classification is a comma-suffixed value the
# same key can hold without touching the row format, exactly as `task` grew
# comma-separated ids under TOOL-77.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

DB_DEFAULT="${XDG_DATA_HOME:-$HOME/.local/share}/opencode/opencode.db"
DB="${AURORA_OPENCODE_DB:-$DB_DEFAULT}"
OUT_DIR="$ROOT/.aurora/stats.d"
DONE_DIR="$ROOT/.aurora/done"
TASKS_DIR="$ROOT/.aurora/tasks.d"

SES_RE='^ses_[A-Za-z0-9]+$'

# The tolerance the attribution allows past a row's `ended` (see the header):
# a live cut runs before the session's final turns, so its recorded end is
# early by them. 15 minutes covers every closing sequence measured to date
# (commit + land + report); widening it costs precision, not safety, because
# an extra candidate leaves `-` rather than guessing.
ATTR_SLACK_S=900

# The shape guard (TOOL-84, constants re-derived TOOL-162; both measurements
# are in the header under THE SHAPE GUARD). A session with at least this many
# tool calls whose MEDIAN call window is under this many milliseconds is not
# measuring execution any more, and the whole part-window family degrades to
# '-'. The 10 ms floor sits between the collapsed `state.time` shape it
# exists to catch (median 4 ms, every day of the 2026-08-02..11 corpus) and
# the measured fast-provider shape (Kimi-K3 medians 14-47 ms over 20 blind
# sessions); ordinary providers run 256-4,582 ms.
TOOL_SHAPE_MIN_CALLS=10
TOOL_SHAPE_MIN_MS=10

# The quiet period after which a session is presumed to have finished
# (TOOL-86, described in the header). 30 minutes: the five collisions that
# made this necessary had all updated within 13 minutes, and across 221
# top-level project sessions the MEDIAN longest quiet stretch inside a session
# is 171 s. Raising it delays rows for sessions that really did finish;
# lowering it hands a running agent an add/add conflict on its own row.
LIVE_QUIET_S=1800

usage() {
  cat <<'EOF'
agent_stats.sh -- derive per-session telemetry rows from the opencode database

Usage:
  agent_stats.sh <ses_id> [--aurora <id>] [--task <id>] [--claimed-at <ts>]
                 [--quiet]                 # collect ONE session into stats.d/
  agent_stats.sh --backfill [--update]    # every FINISHED top-level session of
                                          # this project (skips existing rows
                                          # unless --update rewrites them, and
                                          # never creates one for a session
                                          # still running), then attributes
                                          # the rows it wrote
  agent_stats.sh --attribute              # attribution alone, over existing
                                          # rows -- no database needed
  agent_stats.sh --report                 # aggregate table over stats.d/

  --db <path>   override the database (default: opencode's own, or
                $AURORA_OPENCODE_DB)
  --out <dir>   override the output directory (default: .aurora/stats.d)
  --done <dir>  override the completion markers read by the attribution
                (default: .aurora/done)

Exit codes: 0 ok, 1 unknown session, 2 usage, 3 no sqlite3 / no database.
EOF
  return 0
}

# ------------------------------------------------------------------ helpers

# One read-only query. -readonly because the live server owns the file and
# this script must be incapable of writing it; .timeout because WAL readers
# can still hit a transient lock while the server checkpoints.
q() { # q <sql>
  sqlite3 -readonly -cmd ".timeout 3000" "$DB" "$1"
}

# Milliseconds-epoch -> ISO UTC, in SQL so no date(1) portability games.
iso() { # iso <ms>
  [[ -n "${1:-}" && "$1" != "-" ]] || { printf '%s\n' "-"; return 0; }
  q "SELECT strftime('%Y-%m-%dT%H:%M:%SZ', ${1}/1000, 'unixepoch');"
}

# Integer-or-zero: sqlite prints empty for NULL sums; every arithmetic
# consumer here wants 0 instead.
n0() { printf '%s\n' "${1:-0}" | grep -Eq '^-?[0-9]+$' && printf '%s\n' "$1" || printf '0\n'; }

# One field out of a row file, '-' when the file or the key is absent. Rows
# are key<TAB>value and nothing else, so this is the whole reader.
row_val() { # row_val <row-file> <key>
  local v=""
  [[ -f "$1" ]] && v="$(awk -F'\t' -v k="$2" '$1==k{print $2; exit}' "$1")"
  printf '%s\n' "${v:--}"
}

# The write side: replace one key in place, appending it when the row predates
# the key. Used only by the attribution, which must not re-derive the whole
# row (it has no database open) to record what it worked out.
row_set() { # row_set <row-file> <key> <value>
  local tmp
  tmp="$(mktemp "${TMPDIR:-/tmp}/aurora-stats-row.XXXXXX")"
  awk -F'\t' -v k="$2" -v v="$3" 'BEGIN { OFS = "\t" }
    $1 == k { print k, v; seen = 1; next }
    { print }
    END { if (!seen) print k, v }' "$1" > "$tmp" && mv "$tmp" "$1"
  return 0
}

# The UNION of a session's tool call windows, in ms (TOOL-84). Ordered by
# start, each window contributes only what the windows before it did not
# already cover -- so two calls dispatched in parallel bill their overlap
# once, which a SUM would bill twice. `<tool>` empty means every tool.
union_ms() { # union_ms <ses> [tool]
  local filter=""
  [[ -n "${2:-}" ]] && filter="AND json_extract(data,'\$.tool')='$2'"
  q "WITH w AS (
      SELECT time_created AS s, time_updated AS e FROM part
      WHERE session_id='$1' AND json_extract(data,'\$.type')='tool' $filter),
    u AS (
      SELECT s, e, MAX(e) OVER (ORDER BY s, e
        ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING) AS covered FROM w)
    SELECT COALESCE(CAST(SUM(CASE
        WHEN covered IS NULL OR s >= covered THEN e - s
        WHEN e > covered THEN e - covered
        ELSE 0 END) AS INTEGER), 0) FROM u;"
}

# Is this session's window still open? (TOOL-86; the reasoning is in the
# header under STILL-RUNNING SESSIONS.) The one place that decides it, so that
# a harness which one day records a session-end event is a change to THIS body
# and to nothing that calls it. Both arguments are ms-epoch; a value that is
# not an integer is not evidence of a live session, so it answers no.
session_is_live() { # session_is_live <session.time_updated ms> <now ms>
  local updated="${1:-}" now="${2:-}"
  [[ "$updated" =~ ^[0-9]+$ && "$now" =~ ^[0-9]+$ ]] || return 1
  (( now - updated < LIVE_QUIET_S * 1000 ))
}

require_db() {
  command -v sqlite3 >/dev/null 2>&1 || {
    echo "error: sqlite3 not found -- session stats need it (CI runs without; that is the expected degrade)" >&2
    exit 3
  }
  [[ -f "$DB" ]] || {
    echo "error: no opencode database at $DB (override with --db or AURORA_OPENCODE_DB)" >&2
    exit 3
  }
}

# ------------------------------------------------------------ done refusals
#
# TOOL-165: the gate-pass-first-try discriminant, from the events refs
# (refs/aurora/stats/done/*, D77) -- never from message content (the privacy
# rule at the top of this file), and never a gate. The derivation, the source
# choice and its invariants are the header's DONE_REFUSALS chapter; what
# follows is the plumbing. One fetch function, so a board schema change
# touches this body alone (the D12 seam the still-running predicate names
# above is this one's twin).

# The done-event ref namespace, as one awk-parseable table: task, by, at,
# result, one event per line. for-each-ref over the tracking buffer (freshened
# by one fetch here, best-effort) keeps this to a constant number of git
# processes no matter how many events the board holds (TOOL-103's lesson: the
# per-ref loops it replaced spawned ~95 on a live board). A board that is not
# there prints nothing -- the caller reads empty as '-', never as zero, and
# telemetry is never load-bearing (D77), so a failed fetch is silent.
done_events_table() { # done_events_table -> lines: <task> <TAB> by <TAB> at <TAB> result
  command -v git >/dev/null 2>&1 || return 0
  git -C "$ROOT" remote get-url board >/dev/null 2>&1 || return 0
  git -C "$ROOT" fetch --quiet --prune board \
    '+refs/aurora/stats/done/*:refs/aurora-board/stats/done/*' 2>/dev/null || true
  git -C "$ROOT" for-each-ref 'refs/aurora-board/stats/done' \
    --format='%(objectname)' 2>/dev/null \
    | git -C "$ROOT" cat-file --batch 2>/dev/null \
    | awk '
      /^[0-9a-f]{40,} blob [0-9]+$/ { flush(); next }
      /^[0-9a-f]{40,} missing$/     { flush(); next }
      {
        i = index($0, ": ")
        if (i > 1) f[substr($0, 1, i - 1)] = substr($0, i + 2)
      }
      END { flush() }
      function flush() {
        if (f["task"] != "" && f["by"] != "" && f["at"] != "" && f["result"] != "")
          printf "%s\t%s\t%s\t%s\n", f["task"], f["by"], f["at"], f["result"]
        delete f
      }'
  return 0
}

# The count of red done-gate outcomes the session recorded across the tasks
# it claimed, inside [started, ended + ATTR_SLACK_S]. Prints the count, or
# '-' when the evidence is absent: no claim (no gate ran), no board, or no
# event matching (the gate may never have run -- a claim the session
# released -- or its events predate D77). Zero refusals is asserted only
# when at least one outcome is recorded, which is the green the count
# subtracts; an empty table can never print 0. The window end carries the
# same slack the attribution allows past a row's `ended`: a live cut runs
# before the session's closing turns, and the refusal it recorded moments
# ago sits inside the slack.
refusals_for() { # refusals_for <aurora-id> <task-csv> <started-iso> <ended-iso>
  local aurora="$1" tasks="$2" started="$3" ended="$4"
  [[ "$aurora" != "-" && "$tasks" != "-" ]] || { printf '%s\n' "-"; return 0; }
  local table
  table="$(done_events_table)"
  [[ -n "$table" ]] || { printf '%s\n' "-"; return 0; }
  printf '%s\n' "$table" | awk -F'\t' \
    -v aurora="$aurora" -v tasks="$tasks" -v started="$started" -v ended="$ended" \
    -v SLACK="$ATTR_SLACK_S" '
    # Days-from-civil, then seconds: the attr.awk precedent, copied here so
    # this derivation stays free of date(1) and of the database, the same
    # way the attribution pass does.
    function ep(y, mo, d, h, mi, s,   a, yy, mm, days) {
      a = int((14 - mo) / 12); yy = y + 4800 - a; mm = mo + 12 * a - 3
      days = d + int((153 * mm + 2) / 5) + 365 * yy + int(yy / 4) - int(yy / 100) + int(yy / 400) - 32045
      return (days - 2440588) * 86400 + h * 3600 + mi * 60 + s
    }
    function iso2ep(t) {
      if (t !~ /^[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z$/) return -1
      return ep(substr(t,1,4)+0, substr(t,6,2)+0, substr(t,9,2)+0,
                substr(t,12,2)+0, substr(t,15,2)+0, substr(t,18,2)+0)
    }
    function stem_of(id,   dot) { dot = index(id, "."); return dot ? substr(id, 1, dot - 1) : id }
    BEGIN {
      st = iso2ep(started); en = iso2ep(ended)
      if (st < 0 || en < 0) { print "-"; exit }
      stem = stem_of(aurora)
      nt = split(tasks, tt, ",")
      for (i = 1; i <= nt; i++) want[tt[i]] = 1
    }
    {
      # An event belongs to THIS session when the gate ran under its stem,
      # on a task it claimed, inside its window. `by` is the session id the
      # gate recorded; matching on the stem (D33) is what lets a live cut
      # see a refusal recorded seconds ago under the same id, and lets a
      # backfill see one the session recorded before the row existed.
      if (!($1 in want)) next
      if (stem_of($2) != stem) next
      at = iso2ep($3)
      if (at < 0 || at < st || at > en + SLACK) next
      n++
      if ($4 == "red") red++
      else if ($4 == "green" || $4 == "forced") green++
    }
    END {
      # n == 0 is NOT "green first try" -- see the function comment. A
      # session whose only matching events are red counts every one; the
      # finishing green may be a later session\"s event, or never have run.
      # n == 0 is NOT "green first try" -- see the function comment. A
      # session whose only matching events are red counts every one; the
      # finishing green may belong to a later session, or never have run.
      if (n == 0) print "-"
      else print red + 0
    }'
  return 0
}

# ------------------------------------------------------------ one session

collect_one() { # collect_one <ses_id> <aurora_id> <task_id> <claimed_at> <quiet> <diffstat> [source] [prev-row]
  local ses="$1" aurora="${2:--}" task="${3:--}" claimed="${4:--}" quiet="${5:-0}" want_diff="${6:-1}"
  local source="${7:--}" prev="${8:--}"

  local exists
  exists="$(q "SELECT count(*) FROM session WHERE id='$ses';")"
  [[ "$exists" == "1" ]] || { echo "error: session '$ses' not in $DB" >&2; return 1; }

  # One row per TOP-LEVEL session (see header): a subagent's burn is already
  # folded into its parent's sub_* fields, so a row of its own would count it
  # twice in every aggregate. Backfill never selects children; this guards
  # the direct path -- a subagent that calls `task.sh stats` with its own id.
  local par
  par="$(q "SELECT COALESCE(parent_id,'') FROM session WHERE id='$ses';")"
  if [[ -n "$par" ]]; then
    echo "error: '$ses' is a subagent session (parent $par) -- its burn folds into the parent's row; run stats from the top-level session" >&2
    return 1
  fi

  # -- session row aggregates (tokens are the harness's own accounting) -----
  local IFS='|'
  # shellcheck disable=SC2207 # sqlite output is |-separated scalars, no globs
  local row=($(q "SELECT
      COALESCE(json_extract(model,'\$.id'), COALESCE(model,'-')),
      COALESCE(json_extract(model,'\$.variant'),'-'),
      COALESCE(agent,'-'), COALESCE(parent_id,'-'),
      time_created, time_updated,
      tokens_input, tokens_output, tokens_reasoning,
      tokens_cache_read, tokens_cache_write,
      printf('%.4f', cost)
    FROM session WHERE id='$ses';"))
  unset IFS
  local model="${row[0]}" variant="${row[1]}" agent="${row[2]}" parent="${row[3]}"
  local t_created="${row[4]}" t_updated="${row[5]}"
  local tok_in="${row[6]}" tok_out="${row[7]}" tok_reason="${row[8]}"
  local tok_cread="${row[9]}" tok_cwrite="${row[10]}" cost="${row[11]}"

  local title
  title="$(q "SELECT replace(replace(title, char(9),' '), char(10),' ') FROM session WHERE id='$ses';")"

  # -- time (the measured model in the header) ------------------------------
  #
  # Call windows are the tool part's OWN row columns, unioned so that parallel
  # calls in one step are billed once (TOOL-84). `state.time` is not read for
  # timing anywhere below: its start stamp is written at completion, which is
  # the whole reason this file was re-measured.
  local span_ms tool_ms tool_calls
  span_ms="$(n0 "$(q "SELECT CAST(SUM(COALESCE(json_extract(data,'\$.time.completed'), time_updated)
                                 - json_extract(data,'\$.time.created')) AS INTEGER)
      FROM message WHERE session_id='$ses' AND json_extract(data,'\$.role')='assistant';")")"
  tool_calls="$(n0 "$(q "SELECT count(*) FROM part WHERE session_id='$ses' AND json_extract(data,'\$.type')='tool';")")"
  tool_ms="$(n0 "$(union_ms "$ses" "")")"

  # The guard: a median call window this small means the source stopped
  # measuring execution, and every part-window figure below degrades with it
  # (see "THE SHAPE GUARD" in the header). Absent evidence beats a zero.
  local tool_shape="ok" median_ms=0
  if (( tool_calls >= TOOL_SHAPE_MIN_CALLS )); then
    median_ms="$(n0 "$(q "SELECT time_updated - time_created
        FROM part WHERE session_id='$ses' AND json_extract(data,'\$.type')='tool'
        ORDER BY time_updated - time_created
        LIMIT 1 OFFSET $(( tool_calls / 2 ));")")"
    (( median_ms < TOOL_SHAPE_MIN_MS )) && tool_shape="unreadable"
  fi

  # Stalls: intra-message gaps no part window covers (see header). Tool parts
  # bring their row window; reasoning and text carry `time`; the kinds that
  # carry neither fall back to the same two columns, which for them are a
  # point. The comparison is against the running MAX end, so a short call
  # finishing beside a long one cannot open a gap the long one covers.
  local stall_row question_ms
  stall_row="$(q "WITH p AS (
      SELECT message_id,
        COALESCE(json_extract(data,'\$.time.start'), time_created) AS s,
        COALESCE(json_extract(data,'\$.time.end'), time_updated) AS e
      FROM part WHERE session_id='$ses'),
    g AS (SELECT s - MAX(e) OVER (PARTITION BY message_id ORDER BY s, e
            ROWS BETWEEN UNBOUNDED PRECEDING AND 1 PRECEDING) AS gap FROM p)
    SELECT COALESCE(CAST(SUM(gap) AS INTEGER),0) || '|' || COUNT(*) FROM g WHERE gap >= 30000;")"
  local stall_ms="${stall_row%%|*}" stall_n="${stall_row##*|}"
  stall_ms="$(n0 "$stall_ms")" stall_n="$(n0 "$stall_n")"
  question_ms="$(n0 "$(union_ms "$ses" "question")")"

  local wall_ms=$(( t_updated - t_created ))
  local llm_ms=$(( span_ms - tool_ms - stall_ms )); (( llm_ms < 0 )) && llm_ms=0
  local idle_ms=$(( wall_ms - span_ms )); (( idle_ms < 0 )) && idle_ms=0

  # What the row will print for the five figures that read call windows: the
  # seconds they measured, or the sentinel when the shape guard fired.
  local tool_out stall_out stall_n_out question_out llm_out
  if [[ "$tool_shape" == "ok" ]]; then
    tool_out="$(( tool_ms / 1000 ))"; question_out="$(( question_ms / 1000 ))"
    stall_out="$(( stall_ms / 1000 ))"; stall_n_out="$stall_n"
    llm_out="$(( llm_ms / 1000 ))"
  else
    tool_out="-"; question_out="-"; stall_out="-"; stall_n_out="-"; llm_out="-"
    [[ "$quiet" == "1" ]] || echo "note: $ses -- $tool_calls tool calls with a median window of ${median_ms} ms: the part-window shape is unreadable, so tool/stall/llm are '-' (see agent_stats.sh, THE SHAPE GUARD)" >&2
  fi

  # -- activity (tool_calls is counted above: the shape guard needs it) -----
  local msgs_user msgs_assistant tool_errors patches tool_top peak
  msgs_user="$(n0 "$(q "SELECT count(*) FROM message WHERE session_id='$ses' AND json_extract(data,'\$.role')='user';")")"
  msgs_assistant="$(n0 "$(q "SELECT count(*) FROM message WHERE session_id='$ses' AND json_extract(data,'\$.role')='assistant';")")"
  tool_errors="$(n0 "$(q "SELECT count(*) FROM part WHERE session_id='$ses' AND json_extract(data,'\$.type')='tool' AND json_extract(data,'\$.state.status')='error';")")"
  patches="$(n0 "$(q "SELECT count(*) FROM part WHERE session_id='$ses' AND json_extract(data,'\$.type')='patch';")")"
  tool_top="$(q "SELECT COALESCE(group_concat(t || ':' || c, ','), '-') FROM (
      SELECT json_extract(data,'\$.tool') AS t, count(*) AS c FROM part
      WHERE session_id='$ses' AND json_extract(data,'\$.type')='tool'
      GROUP BY t ORDER BY c DESC, t LIMIT 5);")"
  peak="$(n0 "$(q "SELECT CAST(MAX( COALESCE(json_extract(data,'\$.tokens.input'),0)
                       + COALESCE(json_extract(data,'\$.tokens.cache.read'),0)
                       + COALESCE(json_extract(data,'\$.tokens.cache.write'),0)) AS INTEGER)
      FROM message WHERE session_id='$ses' AND json_extract(data,'\$.role')='assistant';")")"

  # -- descendants (recursive: a subagent's subagent still bills us) --------
  local IFS='|'
  # shellcheck disable=SC2207
  local sub=($(q "WITH RECURSIVE kids(id) AS (
        SELECT id FROM session WHERE parent_id='$ses'
        UNION ALL
        SELECT s.id FROM session s JOIN kids k ON s.parent_id = k.id)
      SELECT count(*),
        COALESCE(SUM(tokens_input),0), COALESCE(SUM(tokens_output),0),
        COALESCE(SUM(tokens_cache_read),0), COALESCE(SUM(tokens_cache_write),0),
        printf('%.4f', COALESCE(SUM(cost),0))
      FROM session WHERE id IN kids;"))
  unset IFS
  local sub_n="${sub[0]}" sub_in="${sub[1]}" sub_out="${sub[2]}"
  local sub_cread="${sub[3]}" sub_cwrite="${sub[4]}" sub_cost="${sub[5]}"

  # -- compactions: '-' unless the table is really there (TOOL-78) ----------
  #
  # The table is newer than some databases, and the old `|| true` mapped its
  # ABSENCE to 0 -- indistinguishable from a session that never compacted.
  # Ask sqlite_master first, and accept only an integer the count query
  # actually returned: a lock or a schema change that makes the SELECT fail
  # leaves '-' rather than inventing a zero (see the header).
  local compactions="-" epoch_table epoch_n
  epoch_table="$(q "SELECT count(*) FROM sqlite_master
      WHERE type IN ('table','view') AND name='session_context_epoch';" 2>/dev/null || true)"
  if [[ "$(n0 "$epoch_table")" != "0" ]]; then
    epoch_n="$(q "SELECT count(*) FROM session_context_epoch WHERE session_id='$ses';" 2>/dev/null || true)"
    if printf '%s\n' "$epoch_n" | grep -Eq '^[0-9]+$'; then
      compactions="$epoch_n"
    fi
  fi

  # -- working-tree churn at cut time (live cut only; backfill has no tree
  #    state to speak for, and a row must never claim one it did not see) ---
  local diff_files="-" diff_ins="-" diff_del="-"
  if [[ "$want_diff" == "1" ]] && git -C "$ROOT" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
    local shortstat
    shortstat="$(git -C "$ROOT" diff HEAD --shortstat 2>/dev/null || true)"
    diff_files="$(printf '%s\n' "$shortstat" | grep -oE '[0-9]+ file' | grep -oE '[0-9]+' || echo 0)"
    diff_ins="$(printf '%s\n' "$shortstat" | grep -oE '[0-9]+ insertion' | grep -oE '[0-9]+' || echo 0)"
    diff_del="$(printf '%s\n' "$shortstat" | grep -oE '[0-9]+ deletion' | grep -oE '[0-9]+' || echo 0)"
  fi

  # -- what a re-derivation must NOT destroy (TOOL-77) ----------------------
  #
  # Everything above comes from the database, so rewriting it is free. These
  # four do not: the claim came from the board at cut time, and the diff from
  # a working tree that has since been committed away. `--backfill --update`
  # used to blank all of them -- it passes '-' for each -- which silently
  # discarded the only 23 live attributions in the corpus the first time it
  # ran over one. So a rewrite FILLS, never blanks. Derived attributions
  # (claim-log, marker-window) are deliberately NOT preserved: they are
  # re-derived from scratch below, which is what keeps the pass idempotent
  # and a deleted marker's attribution from outliving it. The live path
  # passes no prev at all, so an unreachable board still writes '-' there
  # rather than resurrecting yesterday's claim (D73).
  if [[ "$prev" != "-" && -f "$prev" ]]; then
    local prev_source
    prev_source="$(row_val "$prev" task_source)"
    if [[ "$prev_source" != "claim-log" && "$prev_source" != "marker-window" ]]; then
      [[ "$aurora" == "-" ]] && aurora="$(row_val "$prev" aurora_session)"
      [[ "$task" == "-" ]] && task="$(row_val "$prev" task)"
      [[ "$claimed" == "-" ]] && claimed="$(row_val "$prev" claimed_at)"
      [[ "$source" == "-" ]] && source="$prev_source"
    fi
    [[ "$diff_files" == "-" ]] && diff_files="$(row_val "$prev" diff_files)"
    [[ "$diff_ins" == "-" ]] && diff_ins="$(row_val "$prev" diff_ins)"
    [[ "$diff_del" == "-" ]] && diff_del="$(row_val "$prev" diff_del)"
  fi
  # A task with no stated source is a live cut's: nothing else could have
  # written one before this schema existed.
  [[ "$task" != "-" && "$source" == "-" ]] && source="live"

  # -- done_refusals (TOOL-165) ---------------------------------------------
  #
  # Derived AFTER the preserve block, from the FINAL aurora/task/window: a
  # live cut's own claim, a preserved one, or one the attribution pass will
  # recover (which re-derives this below, the same way it re-derives
  # session_kind). The derivation reads the D77 done events, never message
  # content -- the header's DONE_REFUSALS chapter. A live cut that recorded
  # refusals writes its count; one that recorded none yet but holds a claim
  # writes the measured 0 only when its own green is already aboard, which
  # at stats time (between done and land) it is -- exactly the number the
  # routing pass wants. A claimless session writes '-' honestly.
  local refusals
  refusals="$(refusals_for "$aurora" "$task" "$(iso "$t_created")" "$(iso "$t_updated")")"
  # A rewrite preserves what it cannot re-derive: the live cut saw the board
  # at cut time, and a later --update whose fetch finds no events (a board
  # cleared by `events clear --yes`, a claimless session's) must not blank a
  # count the live cut measured. Preserve only a MEASURED value (an
  # integer); a preserved '-' is re-derived above like everything else.
  if [[ "$refusals" == "-" && "$prev" != "-" && -f "$prev" ]]; then
    local prev_refusals
    prev_refusals="$(row_val "$prev" done_refusals)"
    printf '%s\n' "$prev_refusals" | grep -Eq '^[0-9]+$' && refusals="$prev_refusals"
  fi

  # -- session_kind (TOOL-164) ----------------------------------------------
  #
  # Derived, never claimed, degrade-never-guess (the vocabulary and the rules
  # are the header's SESSION_KIND chapter). The one derivation is derive_kind;
  # at collect time the task in hand is the live claim or a preserved one --
  # the attribution pass re-derives the kind after it fills a task this cut
  # did not yet know, so a backfilled row's kind reflects its recovered
  # attribution. Nothing is preserved here: the kind re-derives from the same
  # evidence every run, which keeps the pass idempotent and a kind from
  # outliving the evidence for it.
  local kind
  kind="$(derive_kind "$ses" "$task" "$agent")"

  # -- write the row --------------------------------------------------------
  mkdir -p "$OUT_DIR"
  local out="$OUT_DIR/$ses.tsv"
  {
    printf 'schema\t2\n'
    printf 'session\t%s\n' "$ses"
    printf 'aurora_session\t%s\n' "$aurora"
    printf 'task\t%s\n' "$task"
    printf 'task_source\t%s\n' "$source"
    printf 'session_kind\t%s\n' "$kind"
    printf 'done_refusals\t%s\n' "$refusals"
    printf 'claimed_at\t%s\n' "$claimed"
    printf 'title\t%s\n' "${title:--}"
    printf 'model\t%s\n' "$model"
    printf 'variant\t%s\n' "$variant"
    printf 'agent\t%s\n' "$agent"
    printf 'parent\t%s\n' "$parent"
    printf 'started\t%s\n' "$(iso "$t_created")"
    printf 'ended\t%s\n' "$(iso "$t_updated")"
    printf 'cut_at\t%s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
    printf 'wall_s\t%s\n' "$(( wall_ms / 1000 ))"
    printf 'llm_active_s\t%s\n' "$llm_out"
    printf 'tool_s\t%s\n' "$tool_out"
    printf 'tool_question_s\t%s\n' "$question_out"
    printf 'stall_s\t%s\n' "$stall_out"
    printf 'stall_n\t%s\n' "$stall_n_out"
    printf 'idle_s\t%s\n' "$(( idle_ms / 1000 ))"
    printf 'msgs_user\t%s\n' "$msgs_user"
    printf 'msgs_assistant\t%s\n' "$msgs_assistant"
    printf 'tool_calls\t%s\n' "$tool_calls"
    printf 'tool_errors\t%s\n' "$tool_errors"
    printf 'tool_top\t%s\n' "$tool_top"
    printf 'patches\t%s\n' "$patches"
    printf 'subagents\t%s\n' "$sub_n"
    printf 'sub_tokens_in\t%s\n' "$sub_in"
    printf 'sub_tokens_out\t%s\n' "$sub_out"
    printf 'sub_cache_read\t%s\n' "$sub_cread"
    printf 'sub_cache_write\t%s\n' "$sub_cwrite"
    printf 'sub_cost_est\t%s\n' "$sub_cost"
    printf 'tokens_input\t%s\n' "$tok_in"
    printf 'tokens_output\t%s\n' "$tok_out"
    printf 'tokens_reasoning\t%s\n' "$tok_reason"
    printf 'cache_read\t%s\n' "$tok_cread"
    printf 'cache_write\t%s\n' "$tok_cwrite"
    printf 'peak_context\t%s\n' "$peak"
    printf 'cost_est\t%s\n' "$cost"
    printf 'compactions\t%s\n' "$compactions"
    printf 'diff_files\t%s\n' "$diff_files"
    printf 'diff_ins\t%s\n' "$diff_ins"
    printf 'diff_del\t%s\n' "$diff_del"
  } > "$out"

  [[ "$quiet" == "1" ]] && return 0
  summary_block "$out"
  return 0
}

# The block a finishing agent pastes into its report, in lint's idea-queue
# shape: one command, paste verbatim. Reads the ROW, not the database, so
# what is reported is exactly what was recorded.
summary_block() { # summary_block <row-file>
  awk -F'\t' '
    { v[$1] = $2 }
    # `-` is a value here, not a zero: the part-window family degrades to it
    # when the shape guard fires (TOOL-84), and printing 0m00s would be the
    # very claim that guard exists to refuse.
    function m(s) { return (s == "-" || s == "") ? "-" : sprintf("%dm%02ds", s/60, s%60) }
    function k(t) { return t >= 10000000 ? sprintf("%.1fM", t/1000000) \
                         : t >= 10000 ? sprintf("%.0fk", t/1000) : t }
    END {
      printf "session stats: %s (%s / task %s)\n", v["session"], v["aurora_session"], v["task"]
      printf "  time: wall %s, llm %s, tool %s (question %s), stall %s, idle %s\n", m(v["wall_s"]), m(v["llm_active_s"]), m(v["tool_s"]), m(v["tool_question_s"]), m(v["stall_s"]), m(v["idle_s"])
      printf "  tokens: in %s, out %s, cache-read %s, cache-write %s, peak-context %s (proxy)\n", k(v["tokens_input"]), k(v["tokens_output"]), k(v["cache_read"]), k(v["cache_write"]), k(v["peak_context"])
      printf "  activity: %s asst msgs, %s tool calls (%s failed; top %s), %s patches, compactions %s\n", v["msgs_assistant"], v["tool_calls"], v["tool_errors"], v["tool_top"], v["patches"], v["compactions"]
      if (v["subagents"] != 0)
        printf "  subagents: %s (out %s, cache-read %s, cost-est %s)\n", v["subagents"], k(v["sub_tokens_out"]), k(v["sub_cache_read"]), v["sub_cost_est"]
      printf "  cost-est: %s   (row: .aurora/stats.d/%s.tsv)\n", v["cost_est"], v["session"]
    }' "$1"
  return 0
}

# --------------------------------------------------------------- attribution
#
# TOOL-77. The mechanism is described in full at the top of this file; what
# follows is the plumbing. Everything the join needs is a plain file, so the
# whole pass runs with no database open -- `--attribute` is exactly that, and
# it is what the selftest exercises on machines (CI's) with no sqlite3 at all.

# `CLAIMED <task> by <owner>`, the receipt task.sh prints and nothing else
# does, out of THIS session's own parts. The regex is the privacy boundary:
# two ids per match, never the surrounding line. A reword in task.sh degrades
# this source to silence -- and to the marker join below, which is one reason
# that join stays.
claim_receipts() { # claim_receipts <ses> -> lines: <task> <TAB> <owner>
  # `|| true`: a session with no receipt at all is the ordinary case (an
  # evaluation pass claims nothing), and grep says so with exit 1, which
  # pipefail would otherwise turn into a fatal error mid-corpus.
  q "SELECT data FROM part WHERE session_id='$1' AND data LIKE '%CLAIMED %';" 2>/dev/null \
    | grep -oE 'CLAIMED [A-Za-z0-9][A-Za-z0-9._-]* by [a-z][a-z0-9]*(\.[0-9]{8}-[0-9]{6}-[A-Za-z0-9]+)?' \
    | awk '{ print $2 "\t" $4 }' \
    | sort -u || true
  return 0
}

# The session-kind evidence channel (TOOL-164): does the session's OWN part
# text name a marker? The mechanism is claim_receipts' -- a LIKE prefilter in
# SQL, then a fixed-string grep on what comes back, so the privacy rule holds
# (a marker PATH or trigger phrase, never surrounding content, leaves the
# database). Prints nothing; the exit status is the answer (0 = the marker is
# present, 1 = absent -- the ordinary case, never an error).
kind_evidence() { # kind_evidence <ses> <like-fragment> <fixed-string>
  local hit
  hit="$(q "SELECT count(*) FROM part WHERE session_id='$1'
      AND data LIKE '%' || '$2' || '%' AND instr(data, '$3') > 0;" 2>/dev/null || printf '0')"
  [[ "$(n0 "$hit")" != "0" ]]
}

# The kind of ONE session (TOOL-164), derived from the strongest evidence
# available -- a task attribution already worked out, the harness's agent
# field, then the receipt-channel markers, narrowest last. Prints the kind.
# This is the ONE derivation, called at collect time (where the task is the
# live claim or a preserved one) and again by the attribution pass after it
# fills a task the collect did not yet know -- so a backfilled row's kind
# reflects its recovered attribution, not the '-' it was collected with.
# Arguments are the evidence, not the row, so neither caller needs the row
# file open to ask.
derive_kind() { # derive_kind <ses> <task|-> <agent|->
  local ses="$1" task="${2:--}" agent="${3:--}"
  if [[ "$task" != "-" ]]; then
    printf 'task\n'
  elif [[ "$agent" == "evaluate" ]]; then
    printf 'eval\n'
  elif kind_evidence "$ses" "ideas-pass" ".opencode/command/ideas-pass.md"; then
    printf 'ideas\n'
  elif kind_evidence "$ses" "MIGRATION" "MIGRATION.md"; then
    printf 'migration\n'
  elif kind_evidence "$ses" "session start" "[auto: session start]" \
    || kind_evidence "$ses" "run-mode" "run-mode"; then
    printf 'menu\n'
  else
    # The honest default (see the header): a claimless session on the user's
    # direct instruction. A kind that cannot be told from a typed answer is
    # not assigned -- degrade, never guess.
    printf 'user-order\n'
  fi
  return 0
}

# One line per row file: the window and the attribution it already carries.
rows_table() { # rows_table -> <ses> <TAB> started <TAB> ended <TAB> aurora <TAB> task <TAB> source
  local f
  for f in "$OUT_DIR"/ses_*.tsv; do
    [[ -e "$f" ]] || continue
    awk -F'\t' '{ v[$1] = $2 }
      END { printf "%s\t%s\t%s\t%s\t%s\t%s\n", v["session"], v["started"], v["ended"],
              (v["aurora_session"] == "" ? "-" : v["aurora_session"]),
              (v["task"] == "" ? "-" : v["task"]),
              (v["task_source"] == "" ? "-" : v["task_source"]) }' "$f"
  done
  return 0
}

# attribute <targets-file|-> : fill `task` on the rows named there ('-' = every
# row), from the claim log first and the marker window second. Rows already
# attributed live are never touched.
attribute() { # attribute <targets-file|->
  local targets="${1:--}"
  [[ -d "$OUT_DIR" ]] || { echo "attribute: no $OUT_DIR yet -- collect or backfill first"; return 0; }

  local tmp
  tmp="$(mktemp -d "${TMPDIR:-/tmp}/aurora-attr.XXXXXX")"

  rows_table > "$tmp/rows"
  [[ -s "$tmp/rows" ]] || {
    rm -rf "$tmp"
    echo "attribute: no rows to attribute in $OUT_DIR"
    return 0
  }

  if [[ "$targets" == "-" ]]; then
    cut -f1 "$tmp/rows" > "$tmp/targets"
  else
    cp "$targets" "$tmp/targets"
  fi

  # The board's task ids, as they are TODAY: a row file, or a completion
  # marker for a row long since collapsed. Used only to sanity-check receipts
  # whose owner cannot be dated (bare pre-D33 stems) -- and it is what keeps
  # the selftest's own fixtures (`CLAIMED A by tester`) out of the corpus.
  : > "$tmp/realtasks"
  local f
  for f in "$TASKS_DIR"/*.tsv; do
    [[ -e "$f" ]] || continue
    f="${f##*/}"; printf '%s\n' "${f%.tsv}" >> "$tmp/realtasks"
  done
  for f in "$DONE_DIR"/*; do
    [[ -f "$f" ]] || continue
    printf '%s\n' "${f##*/}" >> "$tmp/realtasks"
  done

  # The markers: the credited session (finished-by wins over owner, IDEA-157)
  # and when the gate ran.
  : > "$tmp/marks"
  for f in "$DONE_DIR"/*; do
    [[ -f "$f" ]] || continue
    awk -v id="${f##*/}" -F': ' '
      /^owner: / { if (o == "") o = $2 }
      /^finished: / { fin = $2 }
      /^finished-by: / { o = $2 }
      END { if (o != "" && o != "unknown" && fin != "") printf "%s\t%s\t%s\n", id, o, fin }' "$f" >> "$tmp/marks"
  done

  # The claim log, for target rows that have no attribution yet. Needs the
  # database; without one this source is simply silent.
  : > "$tmp/receipts"
  if command -v sqlite3 >/dev/null 2>&1 && [[ -f "$DB" ]]; then
    local ses task_now
    while IFS=$'\t' read -r ses _st _en _au task_now _src; do
      [[ "$task_now" == "-" ]] || continue
      grep -qxF "$ses" "$tmp/targets" || continue
      claim_receipts "$ses" | awk -v s="$ses" -F'\t' '{ print s "\t" $1 "\t" $2 }' >> "$tmp/receipts"
    done < "$tmp/rows"
  fi

  cat > "$tmp/attr.awk" <<'AWK'
# Days-from-civil, then seconds: the one piece of date arithmetic here, so
# that the whole pass stays free of date(1) and of the database.
function ep(y, mo, d, h, mi, s,   a, yy, mm, days) {
  a = int((14 - mo) / 12); yy = y + 4800 - a; mm = mo + 12 * a - 3
  days = d + int((153 * mm + 2) / 5) + 365 * yy + int(yy / 4) - int(yy / 100) + int(yy / 400) - 32045
  return (days - 2440588) * 86400 + h * 3600 + mi * 60 + s
}
function iso2ep(t) {
  if (t !~ /^[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z$/) return -1
  return ep(substr(t,1,4)+0, substr(t,6,2)+0, substr(t,9,2)+0,
            substr(t,12,2)+0, substr(t,15,2)+0, substr(t,18,2)+0)
}
# A session id's tag IS its mint time: <stem>.<YYYYMMDD-HHMMSS-rand>, UTC.
function mint2ep(id,   dot, tag) {
  dot = index(id, ".")
  if (dot == 0) return -1
  tag = substr(id, dot + 1)
  if (tag !~ /^[0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9]-[0-9][0-9][0-9][0-9][0-9][0-9]/) return -1
  return ep(substr(tag,1,4)+0, substr(tag,5,2)+0, substr(tag,7,2)+0,
            substr(tag,10,2)+0, substr(tag,12,2)+0, substr(tag,14,2)+0)
}
function stem_of(id,   dot) { dot = index(id, "."); return dot ? substr(id, 1, dot - 1) : id }
function take(t,   k, parts, i) { k = split(t, parts, ","); for (i = 1; i <= k; i++) if (parts[i] != "-") taken[parts[i]] = 1 }

FILENAME ~ /rows$/ {
  n++; ses[n] = $1; st[n] = iso2ep($2); en[n] = iso2ep($3)
  au[n] = $4; tk[n] = $5; src[n] = $6
  idx[$1] = n
  if (tk[n] != "-") take(tk[n])
  next
}
FILENAME ~ /targets$/ { tgt[$1] = 1; next }
FILENAME ~ /realtasks$/ { real[$1] = 1; next }
FILENAME ~ /receipts$/ { r++; rs[r] = $1; rt[r] = $2; ro[r] = $3; next }
FILENAME ~ /marks$/ { m++; mt[m] = $1; mo[m] = $2; mf[m] = iso2ep($3); next }

END {
  # ---- source 1: the session's own claim receipts ------------------------
  for (j = 1; j <= r; j++) {
    i = idx[rs[j]]
    if (!i || tk[i] != "-" || !(ses[i] in tgt)) continue
    if (rt[j] in taken) continue          # another row proved it first
    mint = mint2ep(ro[j])
    if (mint >= 0) {
      # A receipt is this session's only if the id it names was minted here;
      # one quoted from elsewhere (a claims table, a pasted report) is not.
      if (st[i] < 0 || mint < st[i] || mint > en[i] + SLACK) continue
    } else if (!(rt[j] in real)) {
      continue                            # bare stem AND no such task: fixture text
    }
    if (index("," got[i] ",", "," rt[j] ",") == 0) got[i] = got[i] (got[i] ? "," : "") rt[j]
    # The id that finished is the one minted LAST: a session that minted
    # twice (a refused first claim, a stale takeover) claims under the second.
    if (mint >= 0 && mint >= gotmint[i]) { gotmint[i] = mint; gotown[i] = ro[j] }
  }
  for (i = 1; i <= n; i++) {
    if (got[i] == "") continue
    tk[i] = got[i]; src[i] = "claim-log"; take(tk[i])
    if (au[i] == "-" && gotown[i] != "") au[i] = gotown[i]
    print ses[i] "\t" tk[i] "\t" au[i] "\t" src[i]
  }

  # ---- source 2: the marker/session-window join --------------------------
  #
  # Candidacy is snapshotted BEFORE the pass so that one session can collect
  # two markers (the pre-one-task-per-session era did that), while the "at
  # most one candidate" rule still sees every row that could have run it.
  for (i = 1; i <= n; i++) avail[i] = (tk[i] == "-")
  for (k = 1; k <= m; k++) {
    if (mt[k] in taken) continue
    if (mf[k] < 0) continue
    mint = mint2ep(mo[k]); stem = stem_of(mo[k])
    cand = 0; who = 0
    for (i = 1; i <= n; i++) {
      if (!avail[i] || st[i] < 0 || en[i] < 0) continue
      if (mf[k] < st[i] || mf[k] > en[i] + SLACK) continue
      if (mint >= 0 && (mint < st[i] || mint > en[i] + SLACK)) continue
      # A row that already names its agent names a DIFFERENT one: not it.
      if (au[i] != "-" && stem_of(au[i]) != stem) continue
      cand++; who = i
    }
    if (cand != 1 || !(ses[who] in tgt)) continue
    if (index("," win[who] ",", "," mt[k] ",") == 0) win[who] = win[who] (win[who] ? "," : "") mt[k]
    if (winown[who] == "") winown[who] = mo[k]
  }
  for (i = 1; i <= n; i++) {
    if (win[i] == "") continue
    tk[i] = win[i]; src[i] = "marker-window"
    if (au[i] == "-") au[i] = winown[i]
    print ses[i] "\t" tk[i] "\t" au[i] "\t" src[i]
  }
}
AWK
  awk -F'\t' -v SLACK="$ATTR_SLACK_S" -f "$tmp/attr.awk" \
    "$tmp/rows" "$tmp/targets" "$tmp/realtasks" "$tmp/receipts" "$tmp/marks" > "$tmp/out"

  local by_log=0 by_win=0 sesid task_id aurora_id source
  while IFS=$'\t' read -r sesid task_id aurora_id source; do
    [[ -n "$sesid" ]] || continue
    row_set "$OUT_DIR/$sesid.tsv" task "$task_id"
    row_set "$OUT_DIR/$sesid.tsv" task_source "$source"
    row_set "$OUT_DIR/$sesid.tsv" aurora_session "$aurora_id"
    if [[ "$source" == "claim-log" ]]; then by_log=$((by_log + 1)); else by_win=$((by_win + 1)); fi
  done < "$tmp/out"

  # TOOL-164: re-derive every target row's session_kind now that the task
  # fields are final. collect_one derived a kind at write time, but a row the
  # attribution just filled was collected with task '-', so its kind predates
  # the recovery -- re-deriving here is what makes a backfilled row's kind
  # reflect its recovered attribution. Rows the pass did not touch keep the
  # kind collect_one wrote (their task was already known). Needs the
  # database for the agent field and the receipt-channel markers; without
  # one the kinds simply stay as collected, which is the same degrade the
  # claim-log source accepts above.
  if command -v sqlite3 >/dev/null 2>&1 && [[ -f "$DB" ]]; then
    local kses ktask kagent
    while IFS=$'\t' read -r kses _st _en _au _kt _src; do
      grep -qxF "$kses" "$tmp/targets" || continue
      # Read the task back from the ROW the loop above just wrote, not from
      # \$tmp/rows -- that table is the pre-attribution snapshot, so a task
      # the pass recovered is still '-' there, and the kind would derive from
      # the very absence this re-derivation exists to correct.
      ktask="$(row_val "$OUT_DIR/$kses.tsv" task)"
      kagent="$(q "SELECT COALESCE(agent,'-') FROM session WHERE id='$kses';" 2>/dev/null || printf '%s\n' "-")"
      row_set "$OUT_DIR/$kses.tsv" session_kind "$(derive_kind "$kses" "$ktask" "$kagent")"
    done < "$tmp/rows"
  fi

  # TOOL-165: re-derive done_refusals over the same targets, from each row's
  # final aurora/task/window. This is OUTSIDE the database guard above: the
  # events are board refs, not database tables, so CI (no sqlite3) re-derives
  # them exactly as a live board does -- the attribution box's whole premise.
  # A row collected with task '-' wrote '-'; the attribution's recovery is
  # what gave the derivation its task, so it re-runs here. refusals_for is
  # idempotent from the events, so a live-cut count is not clobbered by a
  # later --update: the events the live cut counted are the same refs this
  # reads, and only an UNREACHABLE board or a cleared namespace yields '-',
  # which is left alone (a preserved live count survives by this guard).
  {
    local rses rtask rau rstarted rended rnew
    while IFS=$'\t' read -r rses _st _en _au _rt _src; do
      grep -qxF "$rses" "$tmp/targets" || continue
      rtask="$(row_val "$OUT_DIR/$rses.tsv" task)"
      rau="$(row_val "$OUT_DIR/$rses.tsv" aurora_session)"
      rstarted="$(row_val "$OUT_DIR/$rses.tsv" started)"
      rended="$(row_val "$OUT_DIR/$rses.tsv" ended)"
      rnew="$(refusals_for "$rau" "$rtask" "$rstarted" "$rended")"
      [[ "$rnew" != "-" ]] && row_set "$OUT_DIR/$rses.tsv" done_refusals "$rnew"
    done < "$tmp/rows"
  }

  local total unattributed
  total="$(grep -c '' "$tmp/targets")"
  unattributed="$(rows_table | awk -F'\t' -v t="$tmp/targets" '
    BEGIN { while ((getline l < t) > 0) want[l] = 1 }
    ($1 in want) && $5 == "-" { n++ } END { print n + 0 }')"
  echo "attribution: $by_log by claim-log, $by_win by marker window, $unattributed of $total still '-' (ambiguous or claimless)"
  rm -rf "$tmp"
  return 0
}

# ------------------------------------------------------------------ backfill

# Top-level sessions belonging to THIS project: the primary checkout by
# exact root (found via `git worktree list`, so it resolves from inside a
# D75 workspace too) and any per-agent workspace by the /aurora-work/
# path segment. LIKE on a path is deliberate and stated: the database has
# no stable project key across worktrees, and a false positive here writes
# a row for a session that merely looks like ours -- which `--update` never
# deletes, so name the pattern in the row's title when in doubt.
backfill() { # backfill <update>
  local update="${1:-0}" primary
  primary="$(git -C "$ROOT" worktree list --porcelain 2>/dev/null \
    | awk '/^worktree /{print substr($0,10); exit}')"
  [[ -n "$primary" ]] || primary="$ROOT"

  # `id|time_updated`: the second column is the liveness evidence, and it is
  # read here rather than in a WHERE clause so that the rule stays in one
  # named predicate (TOOL-86).
  local ids
  ids="$(q "SELECT id || '|' || COALESCE(time_updated, 0) FROM session
      WHERE parent_id IS NULL
        AND (directory = '$primary' OR directory LIKE '$primary/%'
             OR directory LIKE '%/aurora-work/%')
      ORDER BY time_created;")"
  [[ -n "$ids" ]] || { echo "backfill: no sessions for $primary in $DB"; return 0; }

  local tmp
  tmp="$(mktemp -d "${TMPDIR:-/tmp}/aurora-backfill.XXXXXX")"
  : > "$tmp/written"

  local now_ms=$(( $(date -u +%s) * 1000 ))
  local rec ses updated new=0 kept=0 live=0
  for rec in $ids; do
    ses="${rec%%|*}"; updated="${rec##*|}"
    # A running session cuts its own row at its finish; creating that path
    # here first is an add/add conflict on its rebase (see the header). An
    # existing row is a path it can no longer mint, so --update still refreshes
    # it below.
    if [[ ! -e "$OUT_DIR/$ses.tsv" ]] && session_is_live "$updated" "$now_ms"; then
      live=$((live + 1))
      continue
    fi
    if [[ -e "$OUT_DIR/$ses.tsv" && "$update" != "1" ]]; then
      kept=$((kept + 1))
      continue
    fi
    # The existing row is handed back to the writer, which fills from it what
    # the database cannot say (see collect_one): a rewrite must not blank a
    # live cut's claim or the diff it measured.
    collect_one "$ses" "-" "-" "-" 1 0 "-" "$OUT_DIR/$ses.tsv"
    printf '%s\n' "$ses" >> "$tmp/written"
    new=$((new + 1))
  done
  echo "backfill: $new row(s) written, $kept existing kept (--update rewrites), $live still running and skipped (no update in the last $(( LIVE_QUIET_S / 60 )) min is what counts as finished), out: $OUT_DIR"
  # Attribution runs over the rows THIS run wrote -- so a plain --backfill
  # still leaves existing rows alone, and --update re-derives the corpus.
  if [[ "$new" -gt 0 ]]; then
    attribute "$tmp/written"
  fi
  rm -rf "$tmp"
  return 0
}

# ------------------------------------------------------------------- report

# The time block reads llm, tool, wall -- effort first, elapsed last (TOOL-78).
# Leading with wall was measured to overstate work by an order of magnitude:
# one 08-10 row carries wall 35,677 s against tool 34,831 s (a tool left
# running ~9.7 h), another stalls 24,138 s on rate-limit backoff, and both
# are elapsed time nobody spent generating anything. llm_active_s is the
# number this file's own header derives as the generation bound, so it leads
# the table and the totals line; wall stays, because a run that takes ten
# hours of wall clock to do twenty minutes of work is exactly the finding.
report() {
  local f
  [[ -d "$OUT_DIR" ]] || { echo "report: no $OUT_DIR yet -- collect or backfill first"; return 0; }
  printf '%-11s %-16s %-10s %7s %7s %7s %9s %9s %9s %8s\n' \
    "started" "session" "task" "llm" "tool" "wall" "out-tok" "cache-rd" "peak-ctx" "cost-est"
  # Sorted by the started field INSIDE the rows, not by filename: opencode
  # session ids do not sort by time.
  for f in "$OUT_DIR"/ses_*.tsv; do
    [[ -e "$f" ]] || continue
    awk -F'\t' '{ v[$1]=$2 }
    function mins(s) { return (s == "-" || s == "") ? sprintf("%7s", "-") : sprintf("%6dm", s/60) }
    END {
      printf "%s\t%.10s %-16.16s %-10.10s %s %s %s %9d %9d %9d %8s\n", \
        v["started"], v["started"], substr(v["session"],5), v["task"], \
        mins(v["llm_active_s"]), mins(v["tool_s"]), mins(v["wall_s"]), \
        v["tokens_output"], v["cache_read"], v["peak_context"], v["cost_est"]
    }' "$f"
  done | sort | cut -f2-
  awk -F'\t' '
    /^session\t/ { n++ }
    # A row whose call windows were unreadable (TOOL-84) contributes no llm
    # time, and the totals line says how many did that rather than folding
    # them in as zero.
    /^llm_active_s\t/ { if ($2 == "-") blind++ }
    /^tokens_output\t/ { out += $2 } /^tokens_input\t/ { tin += $2 }
    /^cache_read\t/ { cr += $2 } /^cache_write\t/ { cw += $2 }
    /^sub_tokens_out\t/ { out += $2 } /^sub_cache_read\t/ { cr += $2 }
    /^sub_cache_write\t/ { cw += $2 }
    /^cost_est\t/ { cost += $2 } /^sub_cost_est\t/ { cost += $2 }
    /^wall_s\t/ { wall += $2 } /^llm_active_s\t/ { llm += $2 }
    END {
      printf "\n%d session(s): llm %.1fh effort, wall %.1fh elapsed, out %.2fM tok, cache-read %.0fM tok, cache-write %.1fM tok, cost-est %.2f (subagents folded in)\n", \
        n, llm/3600, wall/3600, out/1e6, cr/1e6, cw/1e6, cost
      if (blind > 0)
        printf "  %d row(s) carry no readable call windows -- their llm/tool/stall read as absent, and they are OUT of the llm total above rather than counted as zero\n", blind
    }' "$OUT_DIR"/ses_*.tsv
  echo "  llm = llm_active_s, the generation bound and the effort figure; tool = tool_s, the union of the call windows and an upper bound on execution; wall = wall_s, elapsed, and it also holds tool time, stalls and idle"
  echo "  peak-ctx = MAX per-turn input+cache_read+cache_write: a proxy for the prompt assembled, not a measured window occupancy"
  return 0
}

# ---------------------------------------------------------------------- main

MODE="collect" SES="" AURORA="-" TASK_ID="-" CLAIMED="-" QUIET=0 UPDATE=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --backfill) MODE="backfill" ;;
    --update) UPDATE=1 ;;
    --attribute) MODE="attribute" ;;
    --report) MODE="report" ;;
    --aurora) shift; AURORA="${1:--}" ;;
    --task) shift; TASK_ID="${1:--}" ;;
    --claimed-at) shift; CLAIMED="${1:--}" ;;
    --db) shift; DB="${1:?--db needs a path}" ;;
    --out) shift; OUT_DIR="${1:?--out needs a dir}" ;;
    --done) shift; DONE_DIR="${1:?--done needs a dir}" ;;
    --quiet) QUIET=1 ;;
    -h|--help) usage; exit 0 ;;
    ses_*) SES="$1" ;;
    *) echo "error: unknown argument '$1'" >&2; usage >&2; exit 2 ;;
  esac
  shift
done

case "$MODE" in
  report) report ;;
  attribute) attribute - ;;
  backfill) require_db; backfill "$UPDATE" ;;
  collect)
    [[ -n "$SES" ]] || { usage >&2; exit 2; }
    [[ "$SES" =~ $SES_RE ]] || { echo "error: '$SES' is not an opencode session id (ses_...)" >&2; exit 2; }
    require_db
    collect_one "$SES" "$AURORA" "$TASK_ID" "$CLAIMED" "$QUIET" 1
    ;;
esac
