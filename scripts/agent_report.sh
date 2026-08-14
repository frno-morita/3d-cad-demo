#!/usr/bin/env bash
# agent_report.sh -- read-only attention/wall report over .aurora/stats.d/
# (TOOL-163, filed from the four-seat stats panel of 2026-08-14).
#
# WHAT THIS IS. agent_stats.sh --report answers "what did sessions burn";
# THIS report answers "where did the scarce resources go". Under the
# subscription seat (flat-rate, user 2026-08-14) those are USER ATTENTION
# and WALL-CLOCK, not dollars -- so the parking leg leads, cost_est prints
# as provenance and is never thresholded, and no flag anywhere gates
# anything: every session here is complete, and a flag is a finding to read,
# not an action to take.
#
# Every threshold is a VARIABLE AT THE TOP, applied at REPORT time over all
# historical rows -- re-tune one and the whole corpus re-evaluates, which a
# cut-time flag never can. That table is the named D12 seam: a new leg adds
# its own thresholds here and touches no existing one (TOOL-165's leg 1b and
# TOOL-166's leg 8 both took it). TOOL-167's parking-budget trigger reads
# leg 1's output; its build premise is leg 8's concentration table.
#
# SESSION_KIND (TOOL-164): the corpus is grouped by the row's `session_kind`
# key, a CLOSED vocabulary -- task|eval|ideas|menu|migration|user-order --
# derived at cut time by agent_stats.sh, never claimed. A kind outside that
# set is pseudo-kind sprawl and reads as a finding, not a new category: the
# vocabulary is fixed here so a reader who meets a seventh value knows the
# derivation, not the report, drifted. Rows predating the key read `-` (the
# schema-2 sentinel) until a `--backfill --update` re-classifies them.
#
# LEG 8 (TOOL-166) READS THE BOARD, not just the rows: it joins each row's
# claimed_at against its task's done-marker timestamp, and the dep graph
# against the live claims, to answer the question session telemetry cannot --
# how long the BOARD sat waiting on a claim. The board side is READ-ONLY
# (one fetch into the tracking buffer, one read pass over it), nothing it
# derives is ever written back (the D73 caution: derivation, not record),
# and an unreachable or empty board degrades the leg to a coverage line,
# never to zeros. Per task family, advisory outliers only -- never a gate.
# TOOL-167's build trigger reads this leg's concentration table.
#
# READING THE SENTINELS. A `-` is evidence absent, not zero: the
# part-window family (llm/tool/question/stall) degrades to it when
# agent_stats.sh's shape guard fires, and 40 rows of the corpus carry no
# time split at all (leg 4c counts them). Legs that use those fields report
# their COVERAGE next to the number, so a 45%-coverage total reads as the
# lower bound it is.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
STATS_DIR="$ROOT/.aurora/stats.d"

# --------------------------------------------------------------------------
# THRESHOLDS -- report-time, re-tunable over all historical rows. The named
# extension seam (TOOL-163 brief, D12): a new leg adds its own here and
# touches none of these.
# --------------------------------------------------------------------------
ERA_CUT="2026-08-11"            # D75/D76 instrumentation cutover: rows before
                                # it mix pre-workspace, pre-live-stats shapes
PARK_FLAG_S=1800                # 30 min claim-held question time in one session
# TOOL-167's weekly claim-held-parking budget, in user-hours: the build
# trigger for the suspended-claim state is this number STATED and then
# exceeded by parking attributable to resumable work (2026-08-14 audit:
# 101.0 h era-aligned week, ~54 h of it one mass menu-park, budget never
# stated -- mechanism stays unbuilt). '-' = unstated; the trigger cannot
# fire while it is, which is the point: the user names the budget.
PARK_WEEK_BUDGET_H=-
WALL_OUTLIER_S=7200             # 2 h wall in one session
WALL_PARK_S=14400               # 4 h wall AND ratio > RATIO_PARK => parked shape
RATIO_PARK=4                    # wall_s / llm_active_s
CTX_PRESSURE=400000             # peak_context proxy at/above this
ATTENTION_COVERAGE_WARN=50      # percent; below it the attention legs say so
TOP_N=8                         # rows printed in the "top sinks" style legs
FIRSTTRY_MIN_N=3                # min gated sessions to print a model x family cell
HOLD_OUTLIER_S=21600            # 6 h claim -> land wall in one task's hold
BLOCK_OUTLIER_S=21600           # 6 h one dependent sat waiting on one claim

usage() {
  cat <<'EOF'
agent_report.sh -- read-only attention/wall report over .aurora/stats.d/

Usage:
  agent_report.sh             # the full report
  agent_report.sh -h|--help

Reads .aurora/stats.d/*.tsv (and nothing else; never writes, never gates,
never opens the opencode database). Thresholds are variables at the top of
this file and apply at report time over every historical row. Flags are
advisory: they are findings about COMPLETED sessions, not actions.
EOF
  return 0
}

case "${1:-}" in
  -h|--help) usage; exit 0 ;;
  "") ;;
  *) echo "error: unknown argument '$1'" >&2; usage >&2; exit 2 ;;
esac

[[ -d "$STATS_DIR" ]] || { echo "error: no $STATS_DIR -- no stats rows yet" >&2; exit 3; }
shopt -s nullglob
ROWS=( "$STATS_DIR"/ses_*.tsv )
(( ${#ROWS[@]} > 0 )) || { echo "error: no rows in $STATS_DIR" >&2; exit 3; }

TMPD="$(mktemp -d "${TMPDIR:-/tmp}/aurora-report.XXXXXX")"
trap 'rm -rf "$TMPD"' EXIT
CORPUS="$TMPD/corpus"

# --------------------------------------------------------------------------
# The shared awk library, as a FILE: gawk treats every non-option argument
# after the program text as an input file, so a library and a program can
# never ride in as two arguments -- they are one file here, and every leg
# prepends it. Sentinels, durations, ISO week (all date arithmetic in awk;
# the report never shells out to date(1) per row), the task-family reducer.
# Function names carry an ar_ prefix so a leg program can never shadow one
# with a local (awk functions and variables share one namespace in gawk).
# --------------------------------------------------------------------------
cat > "$TMPD/lib.awk" <<'AWKEOF'
function ar_num(x) { return (x == "-" || x == "") ? -1 : x + 0 }
function ar_has(x) { return x != "-" && x != "" }
function ar_hm(s)  { return sprintf("%dh%02dm", s/3600, (s%3600)/60) }
function ar_hrs(s) { return sprintf("%.1fh", s/3600) }
function ar_ep_day(y, mo, dd,   a, yy, mm) {
  a = int((14-mo)/12); yy = y+4800-a; mm = mo+12*a-3
  return dd + int((153*mm+2)/5) + 365*yy + int(yy/4) - int(yy/100) + int(yy/400) - 32045
}
# ISO-8601 week: the week belongs to the year of its Thursday. ar_ep_day
# returns a Julian Day NUMBER; JDN 2440588 (1970-01-01) was a Thursday and
# is ≡ 3 (mod 7), so (JDN + 4) % 7 is the weekday with Thursday = 0.
# The offset table rounds to the NEAREST Thursday (ISO's rule): Thu stays,
# Fri/Sat/Sun fall back, Mon/Tue/Wed go forward.
function ar_thu_off(dow) {
  return dow==0 ? 0 : dow==1 ? -1 : dow==2 ? -2 : dow==3 ? -3 : dow==4 ? 3 : dow==5 ? 2 : 1
}
function ar_wk_thu(d,   y, days) {
  y = substr(d,1,4)+0
  days = ar_ep_day(y, substr(d,6,2)+0, substr(d,9,2)+0)
  return days + ar_thu_off((days + 4) % 7)
}
# The year of an epoch-day count (civil_from_days; Howard Hinnant's
# algorithm, public domain). Used because the ISO week-year is the year of
# the week's THURSDAY, which can straddle a calendar year boundary.
function ar_civil_year(z,   era, doe, yoe, y, doy, mp) {
  z += 719468                       # JDN 719468 = 1970-01-01
  era = int((z >= 0 ? z : z - 146096) / 146097)
  doe = z - era * 146097
  yoe = int((doe - int(doe/1460) + int(doe/36524) - int(doe/146096)) / 365)
  y = yoe + era * 400
  doy = doe - (365*yoe + int(yoe/4) - int(yoe/100))
  mp = int((5*doy + 2)/153)
  return y + (mp >= 10)
}
function ar_week(d,   thu, y, jan4) {
  thu = ar_wk_thu(d)
  y = ar_civil_year(thu - ar_ep_day(1970,1,1))
  jan4 = ar_wk_thu(sprintf("%d-01-04", y))
  return sprintf("%d-W%02d", y, int((thu - jan4) / 7) + 1)
}
# Task family: leading letters of the first claimed id (TOOL-108 -> TOOL,
# 0.7 -> "(phase)", `-` -> "(claimless)").
function ar_fam(t,   x) {
  if (t == "-" || t == "") return "(claimless)"
  x = t; sub(/,.*/, "", x)
  if (x ~ /^[0-9]/) return "(phase)"
  sub(/[0-9-].*/, "", x)
  return x == "" ? "(untagged)" : x
}
AWKEOF

# --------------------------------------------------------------------------
# The corpus, flattened once. Every row file becomes one TSV line of exactly
# the fields the legs read, `-` preserved everywhere (it is "absent", never
# 0). Columns:
#   1 started   2 session  3 aurora_session  4 task      5 model
#   6 wall_s    7 llm_active_s  8 tool_s  9 tool_question_s  10 stall_s
#  11 idle_s   12 msgs_user   13 msgs_assistant 14 tool_errors
#  15 tool_top 16 peak_context 17 cost_est 18 sub_cost_est  19 task_source
#  20 session_kind  21 claimed_at  22 done_refusals  23 ended
# --------------------------------------------------------------------------
cat > "$TMPD/flatten.awk" <<'AWKEOF'
BEGIN { OFS = "\t" }
FNR == 1 { if (NR > 1) emit(); delete v }
{ v[$1] = $2 }
END { if (NR > 0) emit() }
function emit() {
  print \
    v["started"], v["session"], o(v["aurora_session"]), o(v["task"]), \
    o(v["model"]), v["wall_s"], v["llm_active_s"], v["tool_s"], \
    v["tool_question_s"], v["stall_s"], v["idle_s"], v["msgs_user"], \
    v["msgs_assistant"], v["tool_errors"], v["tool_top"], \
    v["peak_context"], v["cost_est"], v["sub_cost_est"], o(v["task_source"]), \
    o(v["session_kind"]), o(v["claimed_at"]), o(v["done_refusals"]), \
    v["ended"]
}
function o(x) { return x == "" ? "-" : x }
AWKEOF
awk -f "$TMPD/flatten.awk" "${ROWS[@]}" | sort > "$CORPUS"

n_rows=$(wc -l < "$CORPUS")
pre_n=$(awk -F'\t' -v cut="$ERA_CUT" 'substr($1,1,10) < cut {n++} END {print n+0}' "$CORPUS")
post_n=$(( n_rows - pre_n ))

cat <<EOF
agent_report.sh -- attention/wall report over $n_rows session rows
  corpus: .aurora/stats.d/ (read-only; this report writes nothing, gates nothing)
  era split at $ERA_CUT (D75/D76 instrumentation cutover): $pre_n pre, $post_n post
  flags are advisory findings over COMPLETED sessions; thresholds are the
  variables at the top of scripts/agent_report.sh, applied at report time
EOF

# ==========================================================================
# 1. PARKING -- claim-held question time. THE headline leg: it measures the
#    scarce resource (user attention billed while a task sat claimed), and
#    it is TOOL-167's build trigger. Claim-held = the row carries an
#    attribution (task_source live = the cut-time record; claim-log /
#    marker-window = derived evidence, stated as such). The by-claim
#    aggregate keys on the CLAIM, not the session, because that is what a
#    suspended-claim budget would bound.
# ==========================================================================
cat "$TMPD/lib.awk" > "$TMPD/leg1.awk"
cat >> "$TMPD/leg1.awk" <<'AWKEOF'
{
  q = ar_num($9)
  if (q >= 0) { cov++; qt += q }
  if (q > 0 && $4 != "-" && $19 != "-") {
    park++
    split($4, tt, ",")
    for (i in tt) if (tt[i] != "-") claims[tt[i]] += q
    if (q >= flag_s) {
      flagged++
      printf "F\t%s\t%s\t%s\t%d\t%s\n", substr($1,1,10), $3, $4, q, $19
    }
    # Leg 8 cross-ref: the parking leg keys on the row, the hold leg on the
    # board -- a claim both see is the compound finding (attention burned
    # AND the board blocked).
    if (q > 0) {
      split($4, pt, ",")
      for (i in pt) if (pt[i] != "-") pclaims[pt[i]] += q
    }
  }
}
END {
  printf "H\t\n"
  printf "H\t1. PARKING -- claim-held question time (user attention; flag >= %dm)\n", flag_s/60
  printf "H\t   question-time total: %s across %d/%d covered rows\n", ar_hrs(qt), cov, NR
  printf "H\t   %d session(s) parked with a claim, %d at/over the %dm flag:\n", park, flagged, flag_s/60
  if (!flagged) printf "H\t     none at the flag -- the question-placement rule (D90/TOOL-168) is holding\n"
  printf "B\t   by distinct claim (the concentration TOOL-167 reads):\n"
  for (c in claims) printf "C\t%d\t%s\n", claims[c], c
  # Export leg 1's concentration table: leg 8 cross-references it against
  # the board-side hold table (a claim on both is the compound finding).
  for (c in pclaims) printf "%d\t%s\n", pclaims[c], c > qclaims_file
  close(qclaims_file)
}
AWKEOF
awk -F'\t' -v flag_s="$PARK_FLAG_S" -v qclaims_file="$TMPD/qclaims" -f "$TMPD/leg1.awk" "$CORPUS" > "$TMPD/park"
touch "$TMPD/qclaims"
# Header, flags, then the by-claim aggregate UNDER its own heading: the
# tagged lines are grouped here, not in the awk, because ordering BY CLAIM
# is a sort, and a pipe sorted before the header could ever print.
grep '^H' "$TMPD/park" | cut -f2-
grep '^F' "$TMPD/park" | awk -F'\t' '{ printf "     FLAG %-10s %-30s %-26s %4dh%02dm   (source %s)\n", $2, $3, $4, $5/3600, ($5%3600)/60, $6 }'
grep '^B' "$TMPD/park" | cut -f2-
grep '^C' "$TMPD/park" | sort -t$'\t' -k2 -rn | awk 'NR <= 15' | \
awk -F'\t' '{ printf "       %-26s %dh%02dm\n", $3, $2/3600, ($2%3600)/60 }'

# ==========================================================================
# 1b. GATE-PASS-FIRST-TRY (TOOL-165) -- done_refusals by model, the routing
#     discriminant the flat-rate seat needs: under wall parity, what
#     separates routings is whether the first `task.sh done` passed. The
#     count is read from the ROWS (agent_stats.sh derived it from the D77
#     done events; this leg never re-reads the refs itself), and it is a
#     per-model, per-family AGGREGATE -- never a per-session verdict, and a
#     session with refusals and a green finish is a success the
#     fix-and-re-run loop is built for. Coverage is printed: rows cut
#     before TOOL-165 landed, claimless rows, and rows cut with no board
#     reachable all read `-` and are OUT of the denominators, not zero in
#     them.
# ==========================================================================
cat "$TMPD/lib.awk" > "$TMPD/leg1b.awk"
cat >> "$TMPD/leg1b.awk" <<'AWKEOF'
{
  r = $22
  if (r ~ /^[0-9]+$/) {
    cov++
    m = $5; sub(/.*\//, "", m); if (m == "" || m == "-") m = "(unknown)"
    fam[m, ar_fam($4)]++
    tot[m, ar_fam($4)] += r
    mtot[m] += r; mrow[m]++
  }
}
END {
  printf "\n1b. GATE-PASS-FIRST-TRY (done_refusals, mean per session by model x family)\n"
  printf "    coverage %d/%d rows carry a measured count (pre-TOOL-165, claimless and board-blind rows read '-')\n", cov, NR
  m = asorti(mrow, models)
  for (i = 1; i <= m; i++) {
    printf "    %-28s mean %.2f over %3d gated session(s)\n", models[i], mtot[models[i]]/mrow[models[i]], mrow[models[i]]
  }
  printf "    by model x family (the routing table; >= %d gated sessions to print):\n", minn
  for (i = 1; i <= m; i++)
    for (key in fam)
      if (split(key, p, SUBSEP) == 2 && p[1] == models[i] && fam[key] >= minn)
        printf "F\t%s\t%s\t%.2f\t%d\n", p[1], p[2], tot[key]/fam[key], fam[key]
  # The downstream grep '^F' runs under pipefail: an empty table must still
  # print one (filtered) placeholder row, or the report dies here.
  printf "F\t-\tnone\t0\t0\n"
}
AWKEOF
awk -F'\t' -v minn="$FIRSTTRY_MIN_N" -f "$TMPD/leg1b.awk" "$CORPUS" > "$TMPD/firsttry"
grep -v '^F' "$TMPD/firsttry"
awk -F'\t' '$1 == "F" && $2 != "-"' "$TMPD/firsttry" | sort -t$'\t' -k3 -rn | \
awk -F'\t' 'NR <= 20 { printf "      %-26s %-12s mean %.2f (%d session(s))\n", $2, $3, $4, $5 }'

# ==========================================================================
# 2. WALL OUTLIERS -- > WALL_OUTLIER_S, with the wall/llm ratio: a parked
#    session has huge wall over little generation. Flag wall > WALL_PARK_S
#    AND ratio > RATIO_PARK. A blind llm prints the wall and says so.
# ==========================================================================
cat "$TMPD/lib.awk" > "$TMPD/leg2.awk"
cat >> "$TMPD/leg2.awk" <<'AWKEOF'
{ w = ar_num($6); l = ar_num($7)
  if (w > out_s) {
    n++; tot += w
    r = (l > 0) ? w / l : -1
    parked = (w > park_s && r > ratio)
    if (parked) np++
    if (r < 0 && w > park_s) nb++   # blind llm on a huge wall: unflaggable
    printf "R\t     %s %-30s %-18s wall %-9s llm %-9s ratio %-6s%s\n", \
      substr($1,1,10), $3, $4, ar_hm(w), (l >= 0 ? ar_hm(l) : "-"), \
      (r >= 0 ? sprintf("%.1f", r) : "blind"), (parked ? "  <-- PARKED SHAPE" : "")
  }
}
END {
  printf "H\t\n"
  printf "H\t2. WALL OUTLIERS (> %s wall; parked shape = wall > %s AND wall/llm > %d)\n", ar_hrs(out_s), ar_hrs(park_s), ratio
  printf "H\t   %d row(s), %s of wall between them; %d parked-shape(s)", n, ar_hrs(tot), np
  if (nb > 0) printf " (%d more had no readable llm -- blind, unflaggable)", nb
  printf "\n"
  if (n == 0) printf "R\t     none\n"
}
AWKEOF
awk -F'\t' -v out_s="$WALL_OUTLIER_S" -v park_s="$WALL_PARK_S" -v ratio="$RATIO_PARK" -f "$TMPD/leg2.awk" "$CORPUS" > "$TMPD/wall"
grep '^H' "$TMPD/wall" | cut -f2-
grep '^R' "$TMPD/wall" | cut -f2-

# ==========================================================================
# 3. ATTENTION SINKS -- tool_question_s + idle_s is the upper bound on time
#    the user was on the hook; msgs_user counts interventions. Coverage is
#    printed because ~45% of rows carry no readable call windows and are
#    OUT of this total, not zero in it.
# ==========================================================================
cat "$TMPD/lib.awk" > "$TMPD/leg3.awk"
cat >> "$TMPD/leg3.awk" <<'AWKEOF'
{
  q = ar_num($9); i = ar_num($11)
  if (q >= 0 && i >= 0) {
    cov++; att = q + i; tot += att; qtot += q; itot += i
  }
}
END {
  printf "\n3. ATTENTION SINKS (question + idle = user-attention upper bound)\n"
  printf "   coverage %d/%d rows carry both figures (the rest are blind rows, leg 4b)", cov, NR
  if (NR > 0 && 100*cov/NR < warn) printf " -- BELOW %d%%, so these totals are the lower bound they print as", warn
  printf "\n   total: %s of question+idle (%s question, %s idle)\n", ar_hrs(tot), ar_hrs(qtot), ar_hrs(itot)
  printf "   top %d sinks:\n", topn
}
AWKEOF
awk -F'\t' -v warn="$ATTENTION_COVERAGE_WARN" -v topn="$TOP_N" -f "$TMPD/leg3.awk" "$CORPUS"
cat "$TMPD/lib.awk" > "$TMPD/leg3b.awk"
cat >> "$TMPD/leg3b.awk" <<'AWKEOF'
{ q = ar_num($9); i = ar_num($11)
  if (q >= 0 && i >= 0)
    printf "%d\t%s\t%s\t%s\tmsgs_user %s\n", q+i, substr($1,1,10), $3, $4, $12
}
AWKEOF
awk -F'\t' -f "$TMPD/leg3b.awk" "$CORPUS" | sort -rn | awk -v n="$TOP_N" 'NR <= n' | \
awk -F'\t' '{ printf "     %-10s %-30s %-24s %-14s attention %dh%02dm\n", $2, $3, $4, $5, $1/3600, ($1%3600)/60 }'

# ==========================================================================
# 4. CONTEXT: (a) pressure -- peak_context proxy at/over CTX_PRESSURE;
#    (b) blind split rows -- no readable time split at all (llm_active_s
#    `-`), 40 in the panel corpus, all Kimi until TOOL-162 lands.
# ==========================================================================
cat "$TMPD/lib.awk" > "$TMPD/leg4.awk"
cat >> "$TMPD/leg4.awk" <<'AWKEOF'
{
  if (ar_num($16) >= pctx) { n++
    printf "R\t     %s %-30s %-24s peak-ctx %s\n", substr($1,1,10), $3, $5, $16 }
  if (!ar_has($7)) { blind++
    m = $5; sub(/.*\//, "", m); bm[m]++ }
}
END {
  printf "H\t\n"
  printf "H\t4. CONTEXT\n"
  printf "H\t   (a) pressure: %d row(s) at/over %d peak-context (proxy -- the prompt assembled, not a measured occupancy)\n", n, pctx
  if (n == 0) printf "R\t       none\n"
  printf "T\t   (b) blind time-split rows: %d (llm/tool/stall read `-`; OUT of the effort totals, not zero); by model:", blind
  sep = " "
  for (m in bm) { printf "%s%s=%d", sep, m, bm[m]; sep = ", " }
  printf "\n"
}
AWKEOF
awk -F'\t' -v pctx="$CTX_PRESSURE" -f "$TMPD/leg4.awk" "$CORPUS" > "$TMPD/ctx"
grep '^H' "$TMPD/ctx" | cut -f2-
grep '^R' "$TMPD/ctx" | cut -f2-
grep '^T' "$TMPD/ctx" | cut -f2-

# ==========================================================================
# 5. BASH SHARE per model -- one aggregation over tool_top (P6 folded here).
#    Descriptive, never gated: a model doing most of its work in bash is
#    doing the least reviewable channel of it.
# ==========================================================================
cat > "$TMPD/leg5.awk" <<'AWKEOF'
{
  if ($5 == "-" || $5 == "") next
  split($15, tt, ",")
  for (i in tt) {
    split(tt[i], p, ":")
    if (p[1] == "" || p[2] !~ /^[0-9]+$/) continue
    calls[$5] += p[2]
    if (p[1] == "bash") bashc[$5] += p[2]
  }
}
END {
  printf "H\t\n"
  printf "H\t5. BASH SHARE per model (of each model\047s recorded top-5 tool calls)\n"
  for (m in calls) printf "R\t%d\t%s\t%.1f\n", calls[m], m, 100*bashc[m]/calls[m]
}
AWKEOF
awk -F'\t' -f "$TMPD/leg5.awk" "$CORPUS" > "$TMPD/bash"
grep '^H' "$TMPD/bash" | cut -f2-
grep '^R' "$TMPD/bash" | sort -t$'\t' -k2 -rn | \
awk -F'\t' '{ printf "     %-38s bash %5.1f%% of %d\n", $3, $4, $2 }'

# ==========================================================================
# 6. WEEKLY TOTALS by task family and by model: wall, messages, tool-errors.
#    The PASSIVE model comparison (the narrowed A/B): no imposed alternation,
#    just observation. First a flat fact file, then one aggregation.
# ==========================================================================
cat "$TMPD/lib.awk" > "$TMPD/leg6.awk"
cat >> "$TMPD/leg6.awk" <<'AWKEOF'
{
  w = ar_week($1)
  wa = (ar_num($6) < 0 ? 0 : ar_num($6))
  ms = (ar_num($12) < 0 ? 0 : ar_num($12)) + (ar_num($13) < 0 ? 0 : ar_num($13))
  er = (ar_num($14) < 0 ? 0 : ar_num($14))
  printf "F\t%s\t%s\t%d\t%d\t%d\n", w, ar_fam($4), wa, ms, er
  printf "M\t%s\t%s\t%d\t%d\t%d\n", w, $5, wa, ms, er
}
AWKEOF
awk -F'\t' -f "$TMPD/leg6.awk" "$CORPUS" > "$TMPD/week"
cat > "$TMPD/leg6b.awk" <<'AWKEOF'
function hrs(s) { return sprintf("%.1fh", s/3600) }
{ key = $1 SUBSEP $2 SUBSEP $3
  wall[key] += $4; msgs[key] += $5; errs[key] += $6; rows[key]++
}
END {
  printf "\n6. WEEKLY TOTALS (wall / msgs / tool-errors; passive observation -- the narrowed A/B)\n"
  printf "   %-9s %-12s %-36s %8s %7s %6s %5s\n", "week", "family", "model", "wall", "msgs", "errs", "rows"
  n = asorti(wall, keys)
  for (i = 1; i <= n; i++) {
    split(keys[i], p, SUBSEP)
    if (p[1] == "F") printf "   %-9s %-12s %-36s %8s %7d %6d %5d\n", p[2], p[3], "", hrs(wall[keys[i]]), msgs[keys[i]], errs[keys[i]], rows[keys[i]]
    else             printf "   %-9s %-12s %-36s %8s %7d %6d %5d\n", p[2], "", p[3], hrs(wall[keys[i]]), msgs[keys[i]], errs[keys[i]], rows[keys[i]]
  }
}
AWKEOF
awk -F'\t' -f "$TMPD/leg6b.awk" "$TMPD/week"

# ==========================================================================
# 6b. SESSION_KIND (TOOL-164) -- the corpus grouped by the derived kind, the
#     closed vocabulary named in the header. This is the read the key exists
#     for: the claimless quarter of the corpus stops being one unattributed
#     '-' and separates into menu / ideas / migration / eval / user-order.
#     A value outside the vocabulary is pseudo-kind sprawl and is counted as
#     a finding. Rows predating the key read `-` until re-classified.
# ==========================================================================
cat "$TMPD/lib.awk" > "$TMPD/leg6b2.awk"
cat >> "$TMPD/leg6b2.awk" <<'AWKEOF'
{
  k = $20
  if (k == "" ) k = "-"
  # The closed vocabulary (the header): anything else is sprawl, flagged.
  if (k != "-" && k != "task" && k != "eval" && k != "ideas" && k != "menu" && k != "migration" && k != "user-order") {
    sprawl++; printf "S\t     SPRAWL kind '%s' in %s -- outside the closed vocabulary\n", k, $2
  }
  n[k]++
  w = ar_num($6); if (w > 0) wall[k] += w
  l = ar_num($7); if (l > 0) llm[k] += l
}
END {
  printf "H\t\n"
  printf "H\t6b. SESSION_KIND (derived, closed vocabulary; %d row(s) predate the key and read '-')\n", n["-"]
  printf "H\t   %-12s %6s %10s %10s\n", "kind", "rows", "wall", "llm"
  # Fixed print order: the vocabulary's own, then '-' (unclassified) last.
  m = split("task eval ideas menu migration user-order", order, " ")
  for (i = 1; i <= m; i++) {
    kk = order[i]
    if (kk in n) printf "R\t   %-12s %6d %10s %10s\n", kk, n[kk], ar_hrs(wall[kk]), ar_hrs(llm[kk])
  }
  if ("-" in n) printf "R\t   %-12s %6d %10s %10s\n", "(- pre-key)", n["-"], ar_hrs(wall["-"]), ar_hrs(llm["-"])
  if (sprawl) printf "H\t   %d pseudo-kind value(s) flagged above -- the derivation drifted, not the vocabulary\n", sprawl
  # The downstream grep '^S' runs under pipefail: no sprawl must still print
  # one (filtered) placeholder row, or the report dies here.
  printf "S\t-\n"
}
AWKEOF
awk -F'\t' -f "$TMPD/leg6b2.awk" "$CORPUS" > "$TMPD/kind"
grep '^H' "$TMPD/kind" | cut -f2-
grep '^R' "$TMPD/kind" | cut -f2-
grep '^S' "$TMPD/kind" | cut -f2- | awk '$0 != "-"'

# ==========================================================================
# 7. COST PROVENANCE -- printed, NEVER thresholded. The flat-rate seat makes
#    dollars uniform; the $7.77/line session was the repo's best-spent (it
#    filed TOOL-73..78), and a dollar flag misprices coordination work by
#    construction. This leg exists so a reader can PROVE a claim about cost,
#    never so the report can make one.
# ==========================================================================
cat > "$TMPD/leg7.awk" <<'AWKEOF'
{
  c = ($17 == "-" || $17 == "") ? 0 : $17 + 0
  s = ($18 == "-" || $18 == "") ? 0 : $18 + 0
  printf "%.4f\t%s\t%s\t%s\n", c + s, substr($1,1,10), $3, $4
}
AWKEOF
awk -F'\t' -f "$TMPD/leg7.awk" "$CORPUS" | sort -rn > "$TMPD/cost"
grand=$(awk -F'\t' '{ g += $1 } END { printf "%.2f", g }' "$TMPD/cost")
printf '\n7. COST PROVENANCE (cost_est, subagents folded in; printed, NEVER thresholded)\n'
printf '   corpus total: %s over %d rows -- under the flat-rate seat this is provenance,\n' "$grand" "$n_rows"
printf '   not a flag: dollars misprice coordination work by construction (the\n'
printf '   $7.77/line session filed TOOL-73..78). Highest-provenance rows:\n'
awk -F'\t' 'NR <= 5 { printf "     %8s  %s  %-30s %s\n", $1, $2, $3, $4 }' "$TMPD/cost"

# ==========================================================================
# 8. CLAIM HOLD (TOOL-166) -- the board-side number session telemetry cannot
#    see: how long the BOARD sat waiting on a claim. Two measures, one join:
#    (a) per task, the wall from its CLAIM's `started` to its done marker's
#        `finished` (the D75 proxy for claim->land: done keeps the claim, so
#        the marker is the end of the hold and land follows it by seconds);
#    (b) per dependent, the blocking time: dep D of task T sat waiting on
#        T's claim from max(T.claimed, D.available) to T.landed, where
#        D.available is the land of D's LAST OTHER unfinished dep (a dep
#        already done, or itself claimed, when T was claimed contributes
#        nothing -- it was never waiting on T).
#    The board side is READ-ONLY: one fetch into the tracking buffer, one
#    cat-file batch, nothing written back (derivation, not record -- the
#    D73 caution), and an unreachable board degrades the leg to a coverage
#    line, never to zeros. This is the build premise TOOL-167 reads:
#    claim-hold time is NOT agent waste by default (a claim held through a
#    long test run is honest work -- the parked SHAPE is leg 1's flag), so
#    the outliers below are advisory and nothing here gates.
# ==========================================================================
HOLDS="$TMPD/holds"; CLAIMS_LIVE="$TMPD/claims.live"
board_ok=0
if git -C "$ROOT" remote get-url board >/dev/null 2>&1; then
  # One fetch, best-effort and quiet: the coordination refs (for LIVE
  # claims) and the board's heads (the integration line markers land on).
  # Five attempts spans the fetch-lock pile-up task.sh's board_sync
  # measures on a live board; a report must never die on a lost race, so a
  # failed fetch degrades the leg rather than exiting.
  tries=0
  while ! git -C "$ROOT" fetch --quiet --prune board \
      '+refs/aurora/*:refs/aurora-board/*' \
      '+refs/heads/*:refs/aurora-board/heads/*' 2>/dev/null; do
    tries=$(( tries + 1 ))
    (( tries >= 5 )) && break
    sleep 0.4
  done
  # The done-marker join reads the markers AT THE BOARD'S INTEGRATION TIP,
  # not this tree's: a checkout behind the line would undercount landed
  # tasks (the same union is_done makes; the report takes the board half of
  # it, this tree's own landed work being a subset of the board's).
  branch="main"
  for cand in main trunk master; do
    if git -C "$ROOT" rev-parse --quiet --verify "refs/aurora-board/heads/$cand" >/dev/null 2>&1; then
      branch="$cand"; break
    fi
  done
  # The markers at the board tip: one `git archive` of the .aurora/done tree
  # (ONE git process, read-only, never a checkout -- the report's board side
  # writes nothing into any tree), unpacked into the scratch dir. A fetch
  # that lost every race leaves the tip stale, which reads as a coverage
  # bound, not an error -- the leg never invents what it cannot see.
  if git -C "$ROOT" archive "refs/aurora-board/heads/$branch" .aurora/done 2>/dev/null \
      | tar -x -C "$TMPD" 2>/dev/null \
      && [[ -d "$TMPD/.aurora/done" ]]; then
    board_ok=1
    # (task, finished, owner), one line per marker. finished-by is NOT read:
    # the hold times the CLAIM, whose owner is `owner`; the credit field
    # names the finisher.
    for f in "$TMPD"/.aurora/done/*; do
      [[ -f "$f" ]] || continue
      awk -v id="${f##*/}" -F': ' '
        /^owner: /    { if (o == "") o = $2 }
        /^finished: / { fin = $2 }
        END { if (fin != "") printf "%s\t%s\t%s\n", id, fin, (o == "" ? "-" : o) }' "$f"
    done > "$HOLDS"
    [[ -s "$HOLDS" ]] || board_ok=0
  fi
  # Live claims (for the live holds panel): one batch over the tracking
  # buffer's claims namespace, as task.sh's board_read_namespace does.
  git -C "$ROOT" for-each-ref 'refs/aurora-board/claims' \
      --format='%(objectname)' 2>/dev/null \
    | git -C "$ROOT" cat-file --batch 2>/dev/null \
    | awk '
      /^[0-9a-f]{40,} blob [0-9]+$/ { flush(); next }
      /^[0-9a-f]{40,} missing$/ { flush(); next }
      {
        i = index($0, ": ")
        if (i > 1) f[substr($0, 1, i - 1)] = substr($0, i + 2)
      }
      END { flush() }
      function flush() {
        if (f["task"] != "" && f["started"] != "")
          printf "%s\t%s\t%s\t%s\n", f["task"], f["started"], (f["owner"] == "" ? "-" : f["owner"]), (f["epoch"] == "" ? "-" : f["epoch"])
        delete f
      }' > "$CLAIMS_LIVE"
fi
touch "$HOLDS" "$CLAIMS_LIVE"

# The dep graph, from this tree's rows: id, wave, deps. `next`-order is the
# report's own concern; only the dependency edges matter here.
DEPS_T="$TMPD/deps"
shopt -s nullglob; : > "$DEPS_T"
for f in "$ROOT"/.aurora/tasks.d/*.tsv; do
  awk -F'\t' '{ printf "%s\t%s\n", $1, $3 }' "$f" >> "$DEPS_T"
done

# The done-marker join: per row-task, the claim window (the row's claimed_at,
# or the claiming session's mint as the bounded floor the header names), the
# marker's finished as the hold end, and per-dep availability for the
# blocking sum. One awk over five files; each header says which it reads.
cat "$TMPD/lib.awk" > "$TMPD/leg8.awk"
cat >> "$TMPD/leg8.awk" <<'AWKEOF'
# Date arithmetic in awk (the report never shells out to date(1)): same
# days-from-civil agent_stats.sh's attr.awk carries.
function ar_ep(y, mo, d, h, mi, s,   a, yy, mm, days) {
  a = int((14 - mo) / 12); yy = y + 4800 - a; mm = mo + 12 * a - 3
  days = d + int((153 * mm + 2) / 5) + 365 * yy + int(yy / 4) - int(yy / 100) + int(yy / 400) - 32045
  return (days - 2440588) * 86400 + h * 3600 + mi * 60 + s
}
function ar_iso2ep(t) {
  if (t !~ /^[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]:[0-9][0-9]Z$/) return -1
  return ar_ep(substr(t,1,4)+0, substr(t,6,2)+0, substr(t,9,2)+0,
               substr(t,12,2)+0, substr(t,15,2)+0, substr(t,18,2)+0)
}
# A session id's tag IS its mint time: <stem>.<YYYYMMDD-HHMMSS-rand>, UTC.
function ar_mint2ep(id,   dot, tag) {
  dot = index(id, ".")
  if (dot == 0) return -1
  tag = substr(id, dot + 1)
  if (tag !~ /^[0-9][0-9][0-9][0-9][0-9][0-9][0-9][0-9]-[0-9][0-9][0-9][0-9][0-9][0-9]/) return -1
  return ar_ep(substr(tag,1,4)+0, substr(tag,5,2)+0, substr(tag,7,2)+0,
               substr(tag,10,2)+0, substr(tag,12,2)+0, substr(tag,14,2)+0)
}
function ar_stem(id,   dot) { dot = index(id, "."); return dot ? substr(id, 1, dot - 1) : id }

FILENAME == holds_f {
  hold_land[$1] = ar_iso2ep($2); hold_owner[$1] = $3; next
}
FILENAME == claims_f {
  live_start[$1] = ar_iso2ep($2); live_owner[$1] = $3
  live_epoch[$1] = ($4 ~ /^[0-9]+$/) ? $4 + 0 : -1
  next
}
FILENAME == deps_f {
  deps_of[$1] = $2
  nd = split($2, dd, ",")
  for (i = 1; i <= nd; i++) if (dd[i] != "-") revdeps[dd[i]] = revdeps[dd[i]] " " dd[i]
  next
}
FILENAME == qclaims_f { qclaim[$2] = $1; next }
FILENAME == corpus_f {
  nrow++
  split($4, rr, ",")
  for (i in rr) if (rr[i] != "-") {
    # The claim the row saw: a live cut's claimed_at wins (it is the board's
    # own stamp, kept through --update); a derived attribution falls back to
    # the claiming session's MINT as the floor -- a session's mint precedes
    # its first claim by seconds, so the floor is tight, and it is what the
    # 168-row backfilled half of the corpus has at all. Measured stamps keep
    # the LATEST (a takeover claims under the second mint); floor mints keep
    # the earliest. The two sources are counted apart in the header so a
    # reader knows how much of the join is measured and how much is floored.
    cl = ar_iso2ep($21)
    if (cl >= 0) {
      # A takeover claims under the SECOND mint: the LATEST measured stamp
      # is the hold's start, not the earliest (the floor side keeps the
      # earliest mint it saw -- bounded, and all the pre-D33 rows have).
      if (!(rr[i] in claim) || claim_src[rr[i]] != "measured" || cl > claim[rr[i]]) {
        claim[rr[i]] = cl; claim_src[rr[i]] = "measured"
      }
    } else if ($3 != "-") {
      mt = ar_mint2ep($3)
      if (mt >= 0 && (!(rr[i] in claim) || (claim_src[rr[i]] == "floor" && mt < claim[rr[i]]))) {
        claim[rr[i]] = mt; claim_src[rr[i]] = "floor"
      }
    }
  }
  next
}
END {
  printf "H\t\n"
  printf "H\t8. CLAIM HOLD (TOOL-166) -- board-side time: claim -> land per task, blocking per dependent\n"
  if (board_ok != 1) {
    printf "H\t   board unreachable (no 'board' remote, a lost fetch, or no done markers at its tip) --\n"
    printf "H\t   the join degrades to this line. Nothing is invented; the other legs are unaffected.\n"
    printf "H\t   The leg reads the board READ-ONLY (one fetch, no writes); run where a board remote resolves.\n"
    exit
  }
  now = (now_epoch ~ /^[0-9]+$/) ? now_epoch + 0 : systime()
  # Per task: the hold. A task whose marker is at the tip and whose claim a
  # row saw gets its wall; a task STILL claimed gets a live hold.
  for (t in hold_land) nland++
  for (t in claim) {
    if (claim_src[t] == "measured") nmeas++; else nfloor++
    if (t in hold_land) {
      w = hold_land[t] - claim[t]
      if (w >= 0) { joined++
        fam = ar_fam(t); famwall[fam] += w; famn[fam]++
        tot += w
        printf "J\t%d\t%s\t%s\n", w, t, claim_src[t]
      }
    }
  }
  # Per dependent: blocking = overlap of the task's hold with the dep's
  # waiting. The dep starts waiting at the LATER of the task's claim and
  # the dep's availability (its last other unfinished dep's land).
  for (t in claim) {
    if (!(t in revdeps)) continue
    c0 = claim[t]; c1 = (t in hold_land) ? hold_land[t] : now
    nd = split(revdeps[t], dd, " ")
    for (i = 1; i <= nd; i++) {
      d = dd[i]; if (d == "") continue
      if (d in hold_land && hold_land[d] < c1) continue   # already done: never waited
      # When was d available apart from t? Its other deps' land times.
      avail = 0
      m = split(deps_of[d], ee, ",")
      for (j = 1; j <= m; j++) {
        e = ee[j]; if (e == "-" || e == t) continue
        if (e in hold_land && hold_land[e] > avail) avail = hold_land[e]
        else if (!(e in hold_land)) avail = -1            # another dep still open: d waits on it, not on t
      }
      if (avail < 0) continue
      lo = (c0 > avail ? c0 : avail)
      if (c1 > lo) {
        b = c1 - lo; btot += b; bn++
        bt[t] += b
        printf "K\t%d\t%s\t%s\n", b, t, d
      }
    }
  }
  printf "H\t   join coverage: %d landed task(s) on the board, %d row-seen claim(s) (%d measured claimed_at, %d mint-floor), %d joined\n", nland, nmeas + nfloor, nmeas, nfloor, joined
  printf "H\t   per family (claim -> land wall, board-side time the session rows cannot see):\n"
  for (f in famwall) printf "G\t%s\t%d\t%d\n", f, famwall[f], famn[f]
  printf "H\t   blocking total %s across %d dependent-edge(s); by holding claim (the concentration TOOL-167's premise reads):\n", ar_hrs(btot), bn
  for (t in bt) printf "L\t%d\t%s\n", bt[t], t
  # Live holds: a claim the board still holds, timed to the blob's own epoch
  # (the claim ref carries it, so this never shells out to date(1)); the
  # ISO field is the fallback. The outlier flags are the same shape as the
  # landed ones -- advisory, never a gate.
  for (t in live_start) {
    if (live_start[t] < 0) continue
    w = (live_epoch[t] > 0 ? now - live_epoch[t] : now - live_start[t])
    if (w < 0) w = 0
    printf "V\t%d\t%s\t%s\t%d\n", w, t, live_owner[t], (t in qclaim ? qclaim[t] : 0)
  }
  # Every grep below runs under pipefail: an empty panel must still print
  # one (filtered) placeholder row per tag, or the report dies there.
  printf "G\t-\t0\t0\n"; printf "J\t0\t-\t-\n"; printf "L\t0\t-\n"; printf "V\t0\t-\t-\t0\n"
}
AWKEOF
awk -F'\t' \
  -v holds_f="$HOLDS" -v claims_f="$CLAIMS_LIVE" -v deps_f="$DEPS_T" \
  -v qclaims_f="$TMPD/qclaims" -v corpus_f="$CORPUS" \
  -v board_ok="$board_ok" -v now_epoch="$(date -u +%s)" \
  -f "$TMPD/leg8.awk" "$HOLDS" "$CLAIMS_LIVE" "$DEPS_T" "$TMPD/qclaims" "$CORPUS" \
  > "$TMPD/holdleg" || true

grep '^H' "$TMPD/holdleg" | cut -f2-
awk -F'\t' '$1 == "G" && $2 != "-" && $4 > 0' "$TMPD/holdleg" | sort -t$'\t' -k3 -rn | \
  awk -F'\t' '{ printf "       %-12s %7.1fh over %3d task(s)\n", $2, $3/3600, $4 }'
# The two landed panels print only when the join produced rows (the board-ok
# path guarantees the coverage line above; a board-blind run stops there).
nj="$(awk -F'\t' '$1 == "J" && $3 != "-" { n++ } END { print n + 0 }' "$TMPD/holdleg")"
if (( nj > 0 )); then
  printf '     longest holds (claim -> land; flag >= %dh):\n' "$(( HOLD_OUTLIER_S / 3600 ))"
  awk -F'\t' '$1 == "J" && $3 != "-"' "$TMPD/holdleg" | sort -t$'\t' -k2 -rn | awk 'NR <= 5' | \
    awk -F'\t' -v out="$HOLD_OUTLIER_S" \
      '{ flag = ($2 >= out ? "  <-- HOLD OUTLIER" : "")
         printf "       %-26s %4dh%02dm   (%s)%s\n", $3, $2/3600, ($2%3600)/60, $4, flag }'
  printf '     most blocked (sum over dependents; flag >= %dh):\n' "$(( BLOCK_OUTLIER_S / 3600 ))"
  awk -F'\t' '$1 == "L" && $3 != "-"' "$TMPD/holdleg" | sort -t$'\t' -k2 -rn | awk 'NR <= 8' | \
    awk -F'\t' -v out="$BLOCK_OUTLIER_S" \
      '{ flag = ($2 >= out ? "  <-- BLOCKING OUTLIER" : "")
         printf "       %-26s %4dh%02dm blocked%s\n", $3, $2/3600, ($2%3600)/60, flag }'
fi
# Live claims, with the leg-1 cross-ref: a live hold leg 1 also saw parked
# is the compound finding (attention burned AND the board blocked).
lc="$(awk -F'\t' '$1 == "V" && $3 != "-" { n++ } END { print n + 0 }' "$TMPD/holdleg")"
if (( lc > 0 )); then
  printf '   live claims (held to NOW, %d):\n' "$lc"
  awk -F'\t' '$1 == "V" && $3 != "-"' "$TMPD/holdleg" | sort -t$'\t' -k2 -rn | \
    awk -F'\t' -v out="$HOLD_OUTLIER_S" \
      '{ cross = ($5 > 0 ? sprintf(", of which leg 1 saw %dh%02dm parked", $5/3600, ($5%3600)/60) : "")
         flag = ($2 >= out ? "  <-- HELD OVER " int(out/3600) "h" : "")
         printf "     %-26s %-30s held %dh%02dm%s%s\n", $3, $4, $2/3600, ($2%3600)/60, cross, flag }'
fi
