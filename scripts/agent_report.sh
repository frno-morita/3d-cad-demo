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
# cut-time flag never can. That table is the named D12 seam: TOOL-166
# (done-marker join) and TOOL-165 (gate-pass-first-try) extend this tool by
# adding a LEG, and adding a leg touches no existing one. TOOL-167's
# parking-budget trigger reads leg 1's output.
#
# SESSION_KIND (TOOL-164): the corpus is grouped by the row's `session_kind`
# key, a CLOSED vocabulary -- task|eval|ideas|menu|migration|user-order --
# derived at cut time by agent_stats.sh, never claimed. A kind outside that
# set is pseudo-kind sprawl and reads as a finding, not a new category: the
# vocabulary is fixed here so a reader who meets a seventh value knows the
# derivation, not the report, drifted. Rows predating the key read `-` (the
# schema-2 sentinel) until a `--backfill --update` re-classifies them.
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
WALL_OUTLIER_S=7200             # 2 h wall in one session
WALL_PARK_S=14400               # 4 h wall AND ratio > RATIO_PARK => parked shape
RATIO_PARK=4                    # wall_s / llm_active_s
CTX_PRESSURE=400000             # peak_context proxy at/above this
ATTENTION_COVERAGE_WARN=50      # percent; below it the attention legs say so
TOP_N=8                         # rows printed in the "top sinks" style legs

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
#  20 session_kind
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
    o(v["session_kind"])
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
}
AWKEOF
awk -F'\t' -v flag_s="$PARK_FLAG_S" -f "$TMPD/leg1.awk" "$CORPUS" > "$TMPD/park"
# Header, flags, then the by-claim aggregate UNDER its own heading: the
# tagged lines are grouped here, not in the awk, because ordering BY CLAIM
# is a sort, and a pipe sorted before the header could ever print.
grep '^H' "$TMPD/park" | cut -f2-
grep '^F' "$TMPD/park" | awk -F'\t' '{ printf "     FLAG %-10s %-30s %-26s %4dh%02dm   (source %s)\n", $2, $3, $4, $5/3600, ($5%3600)/60, $6 }'
grep '^B' "$TMPD/park" | cut -f2-
grep '^C' "$TMPD/park" | sort -t$'\t' -k2 -rn | head -15 | \
awk -F'\t' '{ printf "       %-26s %dh%02dm\n", $3, $2/3600, ($2%3600)/60 }'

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
awk -F'\t' -f "$TMPD/leg3b.awk" "$CORPUS" | sort -rn | head -"$TOP_N" | \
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
}
AWKEOF
awk -F'\t' -f "$TMPD/leg6b2.awk" "$CORPUS" > "$TMPD/kind"
grep '^H' "$TMPD/kind" | cut -f2-
grep '^R' "$TMPD/kind" | cut -f2-
grep '^S' "$TMPD/kind" | cut -f2-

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

printf '\n-- end of report. Thresholds: top of scripts/agent_report.sh. Advisory only: no flag gates anything.\n'
