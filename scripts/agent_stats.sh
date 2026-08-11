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
# THE TIMING MODEL (measured 2026-08-11 against session ses_0126ae682ffe...,
# the S5 migration run -- do not re-derive it from guesswork):
#   - an assistant MESSAGE spans a whole step chain: its time.created ->
#     time.completed window CONTAINS its tool calls' state.time windows
#     (e.g. a 49.5 s message carrying 31.7 s of tool time);
#   - consecutive assistant messages within a turn chain nearly gap-free;
#   - the gaps BETWEEN assistant activity are waiting: user input, menus,
#     harness overhead.
# Hence:
#   llm_active_s = SUM(assistant spans) - tool - stall        [generation]
#   tool_s       = SUM(tool windows)                          [execution]
#   idle_s       = wall - SUM(assistant spans)                [waiting]
# with two refinements measured on the same data:
#   - `question` tool windows are the USER thinking, not execution; they stay
#     inside tool_s (it is what the harness recorded) but are also broken out
#     as tool_question_s so an analysis pass can reclassify them as waiting;
#   - a STALL is a gap >= 30 s between consecutive part windows INSIDE one
#     assistant message that no tool window covers. The database cannot say
#     WHICH wait it was: a permission dialog held open, a provider queue or
#     rate-limit retry, and a long cache-miss prefill all look identical (the
#     permission table records project-level grants, not per-session waits).
#     So read the two derived numbers as BOUNDS, both useful: llm_active_s is
#     a lower bound on generation (short prefills stay inside it; the 30 s
#     threshold is why), stall_s an upper bound on waiting. Measured example:
#     the overnight S5 run shows wall 463m = llm 55m + stall 402m -- the
#     stalls are its hours of rate-limit backoff, which no other number in
#     the repo could previously see.
#
# PEAK CONTEXT: per assistant message, input + cache.read + cache.write is
# the prompt actually assembled for that turn; the MAX over the session is
# how close the window came to its ceiling -- the number that explains both
# quota burn (every turn re-bills the cached prompt) and mid-task compaction.
#
# SUBAGENTS: child sessions (session.parent_id) have their OWN rows in the
# database with their own token counts. A row file is written only for
# TOP-LEVEL sessions; descendants fold into the parent's sub_* fields
# (recursive, so a subagent's subagent still counts). One session, one row,
# no double counting -- an analysis pass sums own + sub_* for totals.
#
# DEGRADE, never guess: no sqlite3 or no database file is exit 3 with a
# legible line (CI has neither; the selftest skips there). An unknown session
# id is exit 1. The database is only ever opened read-only, with a timeout,
# because the opencode server is usually live and writing WAL beside us.
#
# Row format: .aurora/stats.d/<session-id>.tsv, `key<TAB>value` lines, first
# line `schema<TAB>1`. Key-value rather than one N-column row so that adding
# a metric later does not break every existing row, and so a human can read
# one file without a header legend. Rows are path-disjoint per session, so
# they merge cleanly by construction (the D69 argument).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

DB_DEFAULT="${XDG_DATA_HOME:-$HOME/.local/share}/opencode/opencode.db"
DB="${AURORA_OPENCODE_DB:-$DB_DEFAULT}"
OUT_DIR="$ROOT/.aurora/stats.d"

SES_RE='^ses_[A-Za-z0-9]+$'

usage() {
  cat <<'EOF'
agent_stats.sh -- derive per-session telemetry rows from the opencode database

Usage:
  agent_stats.sh <ses_id> [--aurora <id>] [--task <id>] [--claimed-at <ts>]
                 [--quiet]                 # collect ONE session into stats.d/
  agent_stats.sh --backfill [--update]    # every top-level session of this
                                          # project (skips existing rows
                                          # unless --update rewrites them)
  agent_stats.sh --report                 # aggregate table over stats.d/

  --db <path>   override the database (default: opencode's own, or
                $AURORA_OPENCODE_DB)
  --out <dir>   override the output directory (default: .aurora/stats.d)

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

# ------------------------------------------------------------ one session

collect_one() { # collect_one <ses_id> <aurora_id> <task_id> <claimed_at> <quiet> <diffstat>
  local ses="$1" aurora="${2:--}" task="${3:--}" claimed="${4:--}" quiet="${5:-0}" want_diff="${6:-1}"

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
  local span_ms tool_ms
  span_ms="$(n0 "$(q "SELECT CAST(SUM(COALESCE(json_extract(data,'\$.time.completed'), time_updated)
                                 - json_extract(data,'\$.time.created')) AS INTEGER)
      FROM message WHERE session_id='$ses' AND json_extract(data,'\$.role')='assistant';")")"
  tool_ms="$(n0 "$(q "SELECT CAST(SUM(json_extract(data,'\$.state.time.end')
                                 - json_extract(data,'\$.state.time.start')) AS INTEGER)
      FROM part WHERE session_id='$ses' AND json_extract(data,'\$.type')='tool';")")"
  # Stalls: intra-message gaps between part windows (see header). Every part
  # kind carries SOME window -- state.time for tools, time for reasoning and
  # text -- and time_created stands in for the kinds that carry none.
  local stall_row question_ms
  stall_row="$(q "WITH p AS (
      SELECT message_id,
        COALESCE(json_extract(data,'\$.state.time.start'),
                 json_extract(data,'\$.time.start'), time_created) AS s,
        COALESCE(json_extract(data,'\$.state.time.end'),
                 json_extract(data,'\$.time.end'), time_created) AS e
      FROM part WHERE session_id='$ses'),
    g AS (SELECT s - LAG(e) OVER (PARTITION BY message_id ORDER BY s, e) AS gap FROM p)
    SELECT COALESCE(CAST(SUM(gap) AS INTEGER),0) || '|' || COUNT(*) FROM g WHERE gap >= 30000;")"
  local stall_ms="${stall_row%%|*}" stall_n="${stall_row##*|}"
  stall_ms="$(n0 "$stall_ms")" stall_n="$(n0 "$stall_n")"
  question_ms="$(n0 "$(q "SELECT CAST(SUM(json_extract(data,'\$.state.time.end')
                                 - json_extract(data,'\$.state.time.start')) AS INTEGER)
      FROM part WHERE session_id='$ses' AND json_extract(data,'\$.type')='tool'
        AND json_extract(data,'\$.tool')='question';")")"

  local wall_ms=$(( t_updated - t_created ))
  local llm_ms=$(( span_ms - tool_ms - stall_ms )); (( llm_ms < 0 )) && llm_ms=0
  local idle_ms=$(( wall_ms - span_ms )); (( idle_ms < 0 )) && idle_ms=0

  # -- activity -------------------------------------------------------------
  local msgs_user msgs_assistant tool_calls tool_errors patches tool_top peak
  msgs_user="$(n0 "$(q "SELECT count(*) FROM message WHERE session_id='$ses' AND json_extract(data,'\$.role')='user';")")"
  msgs_assistant="$(n0 "$(q "SELECT count(*) FROM message WHERE session_id='$ses' AND json_extract(data,'\$.role')='assistant';")")"
  tool_calls="$(n0 "$(q "SELECT count(*) FROM part WHERE session_id='$ses' AND json_extract(data,'\$.type')='tool';")")"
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

  # -- compactions: the table is newer than some databases ------------------
  local compactions
  compactions="$(q "SELECT count(*) FROM session_context_epoch WHERE session_id='$ses';" 2>/dev/null || true)"
  compactions="$(n0 "$compactions")"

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

  # -- write the row --------------------------------------------------------
  mkdir -p "$OUT_DIR"
  local out="$OUT_DIR/$ses.tsv"
  {
    printf 'schema\t1\n'
    printf 'session\t%s\n' "$ses"
    printf 'aurora_session\t%s\n' "$aurora"
    printf 'task\t%s\n' "$task"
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
    printf 'llm_active_s\t%s\n' "$(( llm_ms / 1000 ))"
    printf 'tool_s\t%s\n' "$(( tool_ms / 1000 ))"
    printf 'tool_question_s\t%s\n' "$(( question_ms / 1000 ))"
    printf 'stall_s\t%s\n' "$(( stall_ms / 1000 ))"
    printf 'stall_n\t%s\n' "$stall_n"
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
    function m(s) { return sprintf("%dm%02ds", s/60, s%60) }
    function k(t) { return t >= 10000000 ? sprintf("%.1fM", t/1000000) \
                         : t >= 10000 ? sprintf("%.0fk", t/1000) : t }
    END {
      printf "session stats: %s (%s / task %s)\n", v["session"], v["aurora_session"], v["task"]
      printf "  time: wall %s, llm %s, tool %s (question %s), stall %s, idle %s\n", m(v["wall_s"]), m(v["llm_active_s"]), m(v["tool_s"]), m(v["tool_question_s"]), m(v["stall_s"]), m(v["idle_s"])
      printf "  tokens: in %s, out %s, cache-read %s, cache-write %s, peak-context %s\n", k(v["tokens_input"]), k(v["tokens_output"]), k(v["cache_read"]), k(v["cache_write"]), k(v["peak_context"])
      printf "  activity: %s asst msgs, %s tool calls (%s failed; top %s), %s patches, %s compactions\n", v["msgs_assistant"], v["tool_calls"], v["tool_errors"], v["tool_top"], v["patches"], v["compactions"]
      if (v["subagents"] != 0)
        printf "  subagents: %s (out %s, cache-read %s, cost-est %s)\n", v["subagents"], k(v["sub_tokens_out"]), k(v["sub_cache_read"]), v["sub_cost_est"]
      printf "  cost-est: %s   (row: .aurora/stats.d/%s.tsv)\n", v["cost_est"], v["session"]
    }' "$1"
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

  local ids
  ids="$(q "SELECT id FROM session
      WHERE parent_id IS NULL
        AND (directory = '$primary' OR directory LIKE '$primary/%'
             OR directory LIKE '%/aurora-work/%')
      ORDER BY time_created;")"
  [[ -n "$ids" ]] || { echo "backfill: no sessions for $primary in $DB"; return 0; }

  local ses new=0 kept=0
  for ses in $ids; do
    if [[ -e "$OUT_DIR/$ses.tsv" && "$update" != "1" ]]; then
      kept=$((kept + 1))
      continue
    fi
    collect_one "$ses" "-" "-" "-" 1 0
    new=$((new + 1))
  done
  echo "backfill: $new row(s) written, $kept existing kept (--update rewrites), out: $OUT_DIR"
  return 0
}

# ------------------------------------------------------------------- report

report() {
  local f
  [[ -d "$OUT_DIR" ]] || { echo "report: no $OUT_DIR yet -- collect or backfill first"; return 0; }
  printf '%-11s %-16s %-10s %7s %7s %7s %9s %9s %9s %8s\n' \
    "started" "session" "task" "wall" "llm" "tool" "out-tok" "cache-rd" "peak-ctx" "cost-est"
  # Sorted by the started field INSIDE the rows, not by filename: opencode
  # session ids do not sort by time.
  for f in "$OUT_DIR"/ses_*.tsv; do
    [[ -e "$f" ]] || continue
    awk -F'\t' '{ v[$1]=$2 } END {
      printf "%s\t%.10s %-16.16s %-10.10s %6dm %6dm %6dm %9d %9d %9d %8s\n", \
        v["started"], v["started"], substr(v["session"],5), v["task"], \
        v["wall_s"]/60, v["llm_active_s"]/60, v["tool_s"]/60, \
        v["tokens_output"], v["cache_read"], v["peak_context"], v["cost_est"]
    }' "$f"
  done | sort | cut -f2-
  awk -F'\t' '
    /^session\t/ { n++ }
    /^tokens_output\t/ { out += $2 } /^tokens_input\t/ { tin += $2 }
    /^cache_read\t/ { cr += $2 } /^cache_write\t/ { cw += $2 }
    /^sub_tokens_out\t/ { out += $2 } /^sub_cache_read\t/ { cr += $2 }
    /^sub_cache_write\t/ { cw += $2 }
    /^cost_est\t/ { cost += $2 } /^sub_cost_est\t/ { cost += $2 }
    /^wall_s\t/ { wall += $2 } /^llm_active_s\t/ { llm += $2 }
    END {
      printf "\n%d session(s): wall %.1fh, llm %.1fh, out %.2fM tok, cache-read %.0fM tok, cache-write %.1fM tok, cost-est %.2f (subagents folded in)\n", \
        n, wall/3600, llm/3600, out/1e6, cr/1e6, cw/1e6, cost
    }' "$OUT_DIR"/ses_*.tsv
  return 0
}

# ---------------------------------------------------------------------- main

MODE="collect" SES="" AURORA="-" TASK_ID="-" CLAIMED="-" QUIET=0 UPDATE=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --backfill) MODE="backfill" ;;
    --update) UPDATE=1 ;;
    --report) MODE="report" ;;
    --aurora) shift; AURORA="${1:--}" ;;
    --task) shift; TASK_ID="${1:--}" ;;
    --claimed-at) shift; CLAIMED="${1:--}" ;;
    --db) shift; DB="${1:?--db needs a path}" ;;
    --out) shift; OUT_DIR="${1:?--out needs a dir}" ;;
    --quiet) QUIET=1 ;;
    -h|--help) usage; exit 0 ;;
    ses_*) SES="$1" ;;
    *) echo "error: unknown argument '$1'" >&2; usage >&2; exit 2 ;;
  esac
  shift
done

case "$MODE" in
  report) report ;;
  backfill) require_db; backfill "$UPDATE" ;;
  collect)
    [[ -n "$SES" ]] || { usage >&2; exit 2; }
    [[ "$SES" =~ $SES_RE ]] || { echo "error: '$SES' is not an opencode session id (ses_...)" >&2; exit 2; }
    require_db
    collect_one "$SES" "$AURORA" "$TASK_ID" "$CLAIMED" "$QUIET" 1
    ;;
esac
