#!/usr/bin/env bash
#
# Aurora task coordination for parallel agents. Run with no arguments for the
# board, or an unknown subcommand for usage (see usage() below -- the help text
# lives in a heredoc, NOT in this comment, so it cannot drift out of sync).
#
# Deriving state from the filesystem rather than a status column in a shared
# file is deliberate: two agents claiming different tasks touch different paths,
# so there is nothing to merge and no column to drift out of sync.

# Exit-code hazard (TOOL-1). A bash function returns the status of its LAST
# command, so ending a cmd_* function with `[[ cond ]] && echo ...` makes the
# exit code mean the opposite of what a caller expects: non-zero on the normal
# path, zero only in the edge case. `set -e` then aborts at the *call site* in
# the case statement below, not at the conditional itself. This shipped in both
# `done` and `mine`, where it made a successful run report failure.
#
# Two defences, deliberately redundant:
#   1. Terminal conditionals are written as `if ... fi`, which yields 0 when the
#      condition is false.
#   2. Every cmd_* function ends with an explicit `return 0`, so appending a
#      trailing conditional later cannot reintroduce the bug.
#
# Exit codes are part of this script's contract: 0 = success, 2 = usage error,
# 3 = `next` found nothing available (meaningful -- do not flatten it to 0).
#
# Target is bash 3.2 (the macOS system bash this shebang resolves to), so no
# bash-4 idioms.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TASKS="$ROOT/.aurora/tasks.tsv"
CLAIMS="$ROOT/.aurora/claims"
DONE="$ROOT/.aurora/done"
# Read-only inputs to `lint` (TOOL-8). IDEAS is the queue tasks.tsv is fed from;
# PLAN is read for its decision log alone, so a `settled` idea can be checked
# against the D<n> it cites. Neither is ever written here -- RECUR-IDEAS owns
# ideas.tsv, and a lint that repairs its own input destroys the evidence.
IDEAS="$ROOT/.aurora/ideas.tsv"
PLAN="$ROOT/PLAN.md"

mkdir -p "$CLAIMS" "$DONE"

# Usage text. A heredoc rather than a comment block printed by line number:
# `sed -n '2,25p'` used to do this job and broke the moment TOOL-1 added a
# comment above line 25, bleeding four lines of unrelated text into the help
# output. Never couple output to source line numbers.
usage() {
  cat <<'EOF'
Aurora task coordination for parallel agents.

Task graph:  .aurora/tasks.tsv   (ids, deps, file ownership)
Claims:      .aurora/claims/<id>.lock/   (a directory -- mkdir is atomic)
Completions: .aurora/done/<id>

Usage:
  scripts/task.sh status                    # full board
  scripts/task.sh next                      # tasks claimable right now
  scripts/task.sh claim <id> [who]          # atomically claim a task
  scripts/task.sh done <id>                 # verify then mark complete
  scripts/task.sh done <id> --force <why>   # complete despite failing verify
  scripts/task.sh release <id>              # abandon a claim
  scripts/task.sh show <id>                 # deps, files, title, state
  scripts/task.sh mine [who]                # tasks currently claimed
  scripts/task.sh lint                      # check the task graph and idea queue

Exit codes:
  0  success
  1  refused (verification failed, task blocked, claim lost, lint findings)
  2  usage error
  3  `next` found nothing available
EOF
  return 0
}

[[ -f "$TASKS" ]] || { echo "error: $TASKS not found" >&2; exit 1; }

# ---------------------------------------------------------------- graph access

# Emit "id<TAB>wave<TAB>deps<TAB>files<TAB>title" for every real row.
rows() {
  grep -v '^#' "$TASKS" | grep -v '^[[:space:]]*$'
}

field() { # field <id> <n>
  rows | awk -F'\t' -v id="$1" -v n="$2" '$1 == id { print $n; found=1 } END { exit !found }'
}

exists() { rows | awk -F'\t' -v id="$1" '$1 == id { found=1 } END { exit !found }'; }

# The file-ownership overlap rule, in awk, written ONCE and shared by `lint`
# (which checks every pair of ROWS in the graph) and `claim` (which checks the
# pair of live SESSIONS). Two copies of one rule is how the two commands end up
# disagreeing about what "shares a file" means; the crate half of this repo is
# carrying two open tasks (0.1a, 0.2a) that exist only because a rule was written
# twice, so it is not a hypothetical cost.
#
# A row may own a DIRECTORY (`crate/src/model`, `crate/src/kernel/topo`), so
# equality is not enough: containment in either direction is an overlap too, and
# exact-string comparison is what made the hand-run awk snippet in the
# task-proposal skill blind to `0.6` vs `0.6a`.
awk_overlap_fns() {
  cat <<'AWK'
function overlaps(fa, fb) {
  if (fa == "-" || fb == "-" || fa == "" || fb == "") return 0
  if (fa == fb) return 1
  if (substr(fb, 1, length(fa) + 1) == fa "/") return 1
  if (substr(fa, 1, length(fb) + 1) == fb "/") return 1
  return 0
}

# Human-readable description of how two comma-separated `files:` columns
# overlap, or "" when they are disjoint. `a <> b` marks directory containment.
function shared_desc(csv_a, csv_b,   a, b, na, nb, i, j, out, one) {
  na = split(csv_a, a, ",")
  nb = split(csv_b, b, ",")
  out = ""
  for (i = 1; i <= na; i++) {
    for (j = 1; j <= nb; j++) {
      if (!overlaps(a[i], b[j])) continue
      if (a[i] == b[j]) one = a[i]; else one = a[i] " <> " b[j]
      if (out == "") out = one; else out = out ", " one
    }
  }
  return out
}
AWK
}

# Shared files between two `files:` columns, "" when disjoint.
shared_files() { # shared_files <csv-a> <csv-b>
  awk -v a="$1" -v b="$2" "$(awk_overlap_fns)"'BEGIN { print shared_desc(a, b) }' </dev/null
  return 0
}

deps_of()  { field "$1" 3; }
files_of() { field "$1" 4; }
title_of() { field "$1" 5; }
wave_of()  { field "$1" 2; }

# ----------------------------------------------------------------- state logic

is_done()    { [[ -f "$DONE/$1" ]]; }
is_claimed() { [[ -d "$CLAIMS/$1.lock" ]]; }

owner_of() {
  if [[ -f "$CLAIMS/$1.lock/owner" ]]; then cat "$CLAIMS/$1.lock/owner"; else echo "unknown"; fi
}
claimed_at() {
  if [[ -f "$CLAIMS/$1.lock/started" ]]; then cat "$CLAIMS/$1.lock/started"; else echo "unknown"; fi
}

# Unmet dependencies, space separated. Empty means ready.
unmet_deps() {
  local deps; deps="$(deps_of "$1")"
  # Not the TOOL-1 hazard: this conditional is not terminal. When it is false
  # execution deliberately falls through to the loop below.
  [[ "$deps" == "-" ]] && return 0
  local d out=""
  IFS=',' read -ra arr <<< "$deps"
  for d in "${arr[@]}"; do
    is_done "$d" || out="$out $d"
  done
  echo "${out# }"
}

state_of() {
  local id="$1"
  if is_done "$id"; then echo "done"
  elif is_claimed "$id"; then echo "claimed"
  elif [[ -z "$(unmet_deps "$id")" ]]; then echo "available"
  else echo "blocked"
  fi
}

# A task completed with --force despite failing verification. Surfaced on the
# board so a forced completion cannot quietly look like a clean one.
#
# PREDICATE: the trailing status IS the return value, so do NOT "fix" this by
# appending `return 0` the way the cmd_* functions do -- that would make every
# completed task report as forced. Same applies to is_done / is_claimed above.
was_forced() { [[ -f "$DONE/$1" ]] && grep -q '^forced: yes$' "$DONE/$1"; }

# --------------------------------------------------------------------- actions

cmd_status() {
  # Ids are padded to 11, not 9: `RECUR-IDEAS` is 11 characters and used to break
  # every column to its right (IDEA-7, which was rejected as too small for a row
  # and delegated to whoever next edited this file). Widen this again, in all six
  # places at once, if a longer id ever appears.
  printf '%-11s %-5s %-10s %s\n' "ID" "WAVE" "STATE" "DETAIL"
  printf '%-11s %-5s %-10s %s\n' "-----------" "----" "----------" "------"
  local id state detail
  while IFS=$'\t' read -r id wave _deps _files title; do
    state="$(state_of "$id")"
    case "$state" in
      done)
        if was_forced "$id"; then
          detail="[FORCED past a failing verify] $title"
        else
          detail="$title"
        fi ;;
      claimed)   detail="[$(owner_of "$id") since $(claimed_at "$id")] $title" ;;
      blocked)   detail="waiting on: $(unmet_deps "$id")" ;;
      available) detail="$title" ;;
    esac
    printf '%-11s %-5s %-10s %s\n' "$id" "$wave" "$state" "$detail"
  done < <(rows)
  return 0
}

cmd_next() {
  local id found=0
  while IFS=$'\t' read -r id _wave _deps files title; do
    if [[ "$(state_of "$id")" == "available" ]]; then
      found=1
      echo "$id  --  $title"
      echo "        files: $files"
    fi
  done < <(rows)
  if [[ "$found" -eq 0 ]]; then
    echo "NOTHING AVAILABLE"
    echo
    echo "Every task is done, claimed by another agent, or blocked on unfinished"
    echo "dependencies. Do NOT invent work and do NOT take a claimed task."
    echo "Report the board to the user and ask what to do next."
    echo
    cmd_status
    return 3
  fi
  return 0
}

# ------------------------------------------------------------------------ lint
#
# Nothing used to check the graph itself (TOOL-7). The task-proposal skill asked
# every filing agent to run two awk one-liners by hand; all three problems with
# that were measured against the live file rather than assumed:
#
#   1. The overlap snippet was adjacent-pairs-only. It sorted `file<TAB>id` and
#      compared each line with the previous one, so for a file owned by n rows it
#      reported n-1 of the n(n-1)/2 pairs. That is not an academic gap: `TOOL-1`
#      is unordered against THREE other owners of this very file, and the
#      hand-audit that promoted this task found only one of them.
#   2. It compared exact strings, so a row owning a directory was invisible.
#   3. It proved nothing on its own -- it printed 18 overlaps and left a human to
#      trace a dep path for each, which is the step that gets skipped.
#
# So the dep path is computed TRANSITIVELY here and every pair is checked. What
# this deliberately does NOT do: gate `done` (graph incoherence is usually not
# the finishing agent's doing -- IDEA-17 is the open question there), and it does
# not look at row ORDER, which is the priority signal and a human judgement.
#
# TOOL-8 added the second half: `.aurora/ideas.tsv`, the queue task rows come
# from, which until then nothing in scripts/ or .github/ read at all -- the only
# check that existed was an awk one-liner the idea-capture skill asked agents to
# run by hand, which is the exact arrangement TOOL-7 was promoted to end.
#
# Scoped to DETECTION, not prevention. IDEA-24 names a write race (finishing
# agents append holding no claim while RECUR-IDEAS rewrites columns holding one),
# and a shell script cannot prevent an agent writing a whole file from a stale
# buffer -- a lock only helps if the writer opts in, which is what the skill
# already asks for. But ids are never reused, so a dropped row leaves a HOLE, and
# the hole is still there tomorrow. `idea-gap` is therefore the load-bearing
# check here: it is the only one that catches the failure IDEA-24 is about.
#
# The three input files are read in ONE awk pass so the waiver mechanism is
# shared rather than reimplemented (D12, and TOOL-7's own note names "any later
# ideas.tsv field check" as the intended second consumer of its syntax). PLAN.md
# is read for its decision log only, and deliberately never parsed for waivers:
# it contains a literal `# lint-waive:` line inside a fenced example block.
awk_lint_body() {
  cat <<'AWK'
BEGIN {
  FS = "\t"
  nrow = 0; nid = 0; nfind = 0; nwaive = 0
  nirow = 0; nidea = 0; nopen = 0; ndecide = 0; maxidea = 0; topopen = ""
  # Waivable check names. A typo in a waiver would otherwise silently waive
  # nothing, which is the same broken-window failure the waiver exists to avoid.
  known["overlap"] = 1   # two rows own the same file with nothing ordering them
  known["fields"]  = 1   # not five tab-separated fields
  known["id"]      = 1   # duplicate id
  known["dep"]     = 1   # deps names a row that does not exist
  known["wave"]    = 1   # wave below a dependency's wave, or non-numeric
  known["cycle"]   = 1   # dependency cycle
  known["waiver"]  = 1   # a malformed waiver line
  # ideas.tsv checks, prefixed on purpose: a waiver keys on the check name plus
  # its args, and `fields`/`id` would otherwise mean two different things in two
  # different files -- `fields 40` is a line number, and line 40 exists in both.
  known["idea-fields"]   = 1   # not five tab-separated fields
  known["idea-id"]       = 1   # duplicate id, or one that is not IDEA-<n>
  known["idea-gap"]      = 1   # a hole in the id sequence: a row lost to IDEA-24
  known["idea-status"]   = 1   # status outside the five-word vocabulary
  known["idea-outcome"]  = 1   # outcome contradicts status
  known["idea-promoted"] = 1   # promoted to a task id that does not exist
  known["idea-settled"]  = 1   # settled citing a decision that does not exist

  vocab["open"]     = 1
  vocab["promoted"] = 1
  vocab["rejected"] = 1
  vocab["decide"]   = 1
  vocab["settled"]  = 1
}

# Key a finding so a waiver can name it. `overlap` is symmetric, so its two ids
# are sorted: a waiver must not depend on which order the lint happened to walk
# the rows in.
function fkey_of(check, args,   a, b, n, m, i, t, s) {
  n = split(args, a, /[ \t]+/)
  # Compact first. split() on a string with leading whitespace yields an empty
  # first token, which would leave `overlap B A` at three tokens and silently
  # skip the sort below -- so the waiver would only match the order the lint
  # happened to print. The selftest caught exactly that.
  m = 0
  for (i = 1; i <= n; i++) if (a[i] != "") { m++; b[m] = a[i] }
  if (check == "overlap" && m == 2 && b[1] > b[2]) { t = b[1]; b[1] = b[2]; b[2] = t }
  s = check
  for (i = 1; i <= m; i++) s = s " " b[i]
  return s
}

# Findings are buffered, not printed: waiver lines may appear anywhere in the
# file, including after the row a finding is about. GRP is the reporting section
# ("graph" or "ideas"), set by the file dispatch below and by END before each
# block of cross-row checks, so the two summary lines can count their own.
function add(check, args, msg) {
  nfind++
  fchk[nfind] = check
  fgrp[nfind] = GRP
  fkey[nfind] = fkey_of(check, args)
  fmsg[nfind] = msg
}

function trim(s) { gsub(/^[ \t]+/, "", s); gsub(/[ \t]+$/, "", s); return s }

function abbrev(s) { gsub(/\t/, "<TAB>", s); return substr(s, 1, 60) }

function clip(s, n) { if (length(s) <= n) return s; return substr(s, 1, n) " [...]" }

function first_token(s,   a) { split(trim(s), a, /[ \t]+/); return a[1] }

# Word-wrap for the decide questions. They run to several hundred characters and
# a terminal-width dump is what makes a reader skip them, which is the whole
# failure D18 exists to correct.
function wrap(s, indent, width,   n, w, i, line, out) {
  n = split(s, w, /[ \t]+/)
  line = ""; out = ""
  for (i = 1; i <= n; i++) {
    if (line == "") line = w[i]
    else if (length(line) + 1 + length(w[i]) <= width) line = line " " w[i]
    else { out = out indent line "\n"; line = w[i] }
  }
  if (line != "") out = out indent line "\n"
  return out
}

# Which section a finding belongs to. Not a `next` -- every rule below still
# runs.
{ GRP = (FILENAME == IDEASF) ? "ideas" : "graph" }

# PLAN.md, for its decision log and nothing else. Dispatched FIRST and always
# `next`: PLAN.md documents the waiver syntax in a fenced code block, so letting
# it reach the rule below would report the example as a waiver naming the unknown
# check `<check>`.
FILENAME == PLANF {
  # `| D18 | ...` -- match/substr rather than split() on "|", because a
  # single-character split separator is treated as a literal by some awks and as
  # a regex (here, an empty alternation) by others. CI runs mawk, this machine
  # runs BSD awk, and a portability difference in a lint is a check that quietly
  # stops checking.
  if (match($0, /^\| D[0-9]+ \|/)) {
    dnum = substr($0, 3, RLENGTH - 4)
    gsub(/[ \t]/, "", dnum)
    dlog[dnum] = 1
  }
  next
}

# Waiver syntax, deliberately generic so a later check reuses it rather than
# inventing a second dialect (D12):
#     # lint-waive: <check> <args...>  -- reason
/^#[ \t]*lint-waive:/ {
  src = (GRP == "ideas") ? "ideas.tsv" : "tasks.tsv"
  body = $0
  sub(/^#[ \t]*lint-waive:[ \t]*/, "", body)
  sep = index(body, "--")
  if (sep == 0) {
    add("waiver", src " " FNR, src " line " FNR ": lint-waive has no '-- <reason>'. A waiver nobody can date or justify is indistinguishable from a bug: " abbrev(body))
    next
  }
  args = trim(substr(body, 1, sep - 1))
  reason = trim(substr(body, sep + 2))
  if (args == "") { add("waiver", src " " FNR, src " line " FNR ": lint-waive names no check"); next }
  if (reason == "") { add("waiver", src " " FNR, src " line " FNR ": lint-waive for '" args "' has an empty reason"); next }
  split(args, wa, /[ \t]+/)
  if (!(wa[1] in known)) {
    add("waiver", src " " FNR, src " line " FNR ": lint-waive names unknown check '" wa[1] "' (a typo here waives nothing)")
    next
  }
  key = fkey_of(wa[1], substr(args, length(wa[1]) + 1))
  waiver[key] = reason
  wline[key] = FNR
  wsrc[key] = src
  wgrp[key] = GRP
  if (GRP == "ideas") niwaive++; else nwaive++
  next
}

/^#/ { next }
/^[ \t]*$/ { next }

FILENAME == TASKSF {
  nrow++
  if (NF != 5) {
    add("fields", FNR, "line " FNR " has " NF " tab-separated field(s), expected 5 (id/wave/deps/files/title): " abbrev($0))
    next
  }
  if ($1 in wave) {
    add("id", $1, "duplicate id " $1 " on lines " line[$1] " and " FNR)
    next
  }
  nid++
  ids[nid] = $1
  wave[$1] = $2; deps[$1] = $3; files[$1] = $4; line[$1] = FNR
  if ($2 !~ /^[0-9]+$/) add("wave", $1, $1 " has a non-numeric wave '" $2 "'")
  next
}

# .aurora/ideas.tsv:  id <TAB> status <TAB> raised-by <TAB> idea <TAB> outcome
#
# The per-row checks only. Everything that needs another row or another file --
# id gaps, `promoted` naming a real task, `settled` citing a real decision --
# waits for END, so the check does not depend on the order the files were given.
FILENAME == IDEASF {
  nirow++
  if (NF != 5) {
    add("idea-fields", FNR, "ideas.tsv line " FNR " has " NF " tab-separated field(s), expected 5 (id/status/raised-by/idea/outcome): " abbrev($0))
    next
  }
  iid = $1; ist = $2; ioc = $5
  if (iid !~ /^IDEA-[0-9]+$/) {
    add("idea-id", iid, "ideas.tsv line " FNR ": id '" iid "' is not IDEA-<n>, so the gap check that catches a lost row cannot see it")
    next
  }
  if (iid in iline) {
    add("idea-id", iid, "duplicate id " iid " on ideas.tsv lines " iline[iid] " and " FNR)
    next
  }
  iline[iid] = FNR
  nidea++
  iorder[nidea] = iid
  inum = substr(iid, 6) + 0
  iseen[inum] = 1
  if (inum > maxidea) maxidea = inum
  istat[iid] = ist
  iout[iid] = ioc
  itext[iid] = $4

  if (!(ist in vocab)) {
    add("idea-status", iid, iid " has status '" ist "', which is not one of open|promoted|rejected|decide|settled -- a typo here makes the row invisible to every grep, including the queue-depth count AGENTS.md asks every session to report")
    next
  }
  icount[ist]++
  if (ist == "open") {
    nopen++
    if (topopen == "") topopen = iid
    if (ioc != "-")
      add("idea-outcome", iid, iid " is open but its outcome column is not '-': an open row has no outcome yet, and a half-filled one reads as triaged (" abbrev(ioc) ")")
  } else if (ioc == "-" || ioc == "") {
    add("idea-outcome", iid, iid " is '" ist "' with an empty outcome -- a " ist " row carrying no reason is the one shape that brings the idea straight back next quarter")
  }
  if (ist == "decide") { ndecide++; decides[ndecide] = iid }
  next
}

END {
  # Direct edges, plus the two checks that only need one edge at a time.
  for (i = 1; i <= nid; i++) {
    id = ids[i]
    if (deps[id] == "-" || deps[id] == "") continue
    n = split(deps[id], d, ",")
    for (j = 1; j <= n; j++) {
      dep = trim(d[j])
      if (dep == "") continue
      if (!(dep in wave)) {
        add("dep", id " " dep, id " depends on " dep ", which is not a row in the graph")
        continue
      }
      if (dep == id) { add("cycle", id, id " depends on itself"); continue }
      reach[id, dep] = 1
      if (wave[id] + 0 < wave[dep] + 0)
        add("wave", id " " dep, id " is wave " wave[id] " but depends on " dep " in wave " wave[dep] "; a task cannot run before its own dependency")
    }
  }

  # Transitive closure (Floyd-Warshall). nid is a few dozen, so cubic is free,
  # and this is the whole point of the task: "0.7 and 2.1 are ordered" must be
  # something the checker establishes, not something a reader asserts.
  for (k = 1; k <= nid; k++) {
    kk = ids[k]
    for (i = 1; i <= nid; i++) {
      ii = ids[i]
      if (!((ii, kk) in reach)) continue
      for (j = 1; j <= nid; j++) {
        jj = ids[j]
        if ((kk, jj) in reach) reach[ii, jj] = 1
      }
    }
  }

  for (i = 1; i <= nid; i++)
    if ((ids[i], ids[i]) in reach)
      add("cycle", ids[i], ids[i] " is in a dependency cycle (it transitively depends on itself), so nothing can ever be claimed on that path")

  # Every pair, both directions of containment.
  for (i = 1; i <= nid; i++) {
    for (j = i + 1; j <= nid; j++) {
      a = ids[i]; b = ids[j]
      desc = shared_desc(files[a], files[b])
      if (desc == "") continue
      if ((a, b) in reach || (b, a) in reach) continue
      add("overlap", a " " b, a " + " b " both own " desc " with no dependency path either way, so nothing orders them")
    }
  }

  # ---------------------------------------------------------- ideas.tsv, END
  #
  # Everything here needs a row other than the one being judged, or a second
  # file, so none of it could run during the scan.
  GRP = "ideas"
  if (have_ideas) {
    # THE load-bearing check (IDEA-24). Ids are never reused, so IDEA-<n>
    # missing while IDEA-<max> exists is a row that a whole-file rewrite from a
    # stale buffer dropped -- not a numbering nit, and the only durable trace
    # that failure leaves.
    for (n = 1; n <= maxidea; n++) {
      if (n in iseen) continue
      add("idea-gap", "IDEA-" n, "IDEA-" n " is missing from ideas.tsv while IDEA-" maxidea " exists. Ids are never reused, so a hole is a row lost to the append/rewrite race (IDEA-24) -- recover it from git history rather than renumbering, and if it was never allocated, say so in a lint-waive line")
    }

    for (i = 1; i <= nidea; i++) {
      iid = iorder[i]
      if (istat[iid] == "promoted") {
        tok = first_token(iout[iid])
        if (!(tok in wave))
          add("idea-promoted", iid, iid " is promoted but its outcome starts with '" tok "', which is not a row in .aurora/tasks.tsv -- a promotion that names no task is a row that left the queue without becoming work")
      } else if (istat[iid] == "settled") {
        tok = first_token(iout[iid])
        if (!have_plan)
          add("idea-settled", iid, iid " is settled but PLAN.md was not found, so the decision it cites cannot be checked")
        else if (tok !~ /^D[0-9]+$/ || !(tok in dlog))
          add("idea-settled", iid, iid " is settled but its outcome starts with '" tok "', which is not a decision in PLAN.md's log -- one TSV column cannot hold a design rule, and recording it only here is IDEA-26's failure mode")
      }
    }
  }

  # ------------------------------------------------------------------ report

  gshown = 0; gwaived = 0; ishown = 0; iwaived = 0
  for (i = 1; i <= nfind; i++) {
    if (fkey[i] in waiver) {
      used[fkey[i]] = 1
      if (fgrp[i] == "ideas") iwaived++; else gwaived++
      continue
    }
    if (fgrp[i] == "ideas") continue
    gshown++
    printf "FINDING  %-8s %s\n", fchk[i], fmsg[i]
  }

  # A waiver that no longer matches anything is stale, and a stale waiver is a
  # licence nobody remembers granting.
  for (key in waiver) {
    if (key in used || wgrp[key] == "ideas") continue
    gshown++
    printf "FINDING  %-8s %s line %d: stale waiver -- nothing matches '%s' any more, so delete it\n", "waiver", wsrc[key], wline[key], key
  }

  printf "\ngraph lint: %d rows, %d waiver line(s), %d finding(s) waived, %d finding(s)\n",
    nrow, nwaive, gwaived, gshown
  if (gshown == 0)
    print "OK: fields, ids, deps and waves check out, and every overlapping file pair is ordered by a dependency path."

  if (have_ideas) {
    print ""
    for (i = 1; i <= nfind; i++) {
      if (fgrp[i] != "ideas" || fkey[i] in waiver) continue
      ishown++
      printf "FINDING  %-13s %s\n", fchk[i], fmsg[i]
    }
    for (key in waiver) {
      if (key in used || wgrp[key] != "ideas") continue
      ishown++
      printf "FINDING  %-13s %s line %d: stale waiver -- nothing matches '%s' any more, so delete it\n", "waiver", wsrc[key], wline[key], key
    }

    printf "ideas lint: %d rows, %d waiver line(s), %d finding(s) waived, %d finding(s)\n",
      nirow, niwaive + 0, iwaived, ishown
    if (ishown == 0)
      print "OK: five fields, ids unique and gapless, statuses in vocabulary, outcomes matching, and every promotion and decision cited exists."

    # The queue report. NOT gated on there being zero findings, and NOT gated on
    # the 15-row threshold: D18 makes the decide half unconditional, and this is
    # the mechanical backstop for a duty that lives in AGENTS.md. It does not
    # discharge that duty -- this prints to an agent's terminal, and what matters
    # is what reaches the user.
    printf "\nidea queue: %d open, %d decide, %d promoted, %d rejected, %d settled\n",
      nopen, ndecide, icount["promoted"] + 0, icount["rejected"] + 0, icount["settled"] + 0
    if (nopen >= 15)
      printf "  %d open is at or over the 15 AGENTS.md asks you to flag: recommend a RECUR-IDEAS pass in your final message.\n", nopen
    if (topopen != "") {
      # File order is the priority signal (D13) and eyeballing five interleaved
      # statuses to find the top open row is how a pass silently violates it.
      printf "  next up   %s  %s\n", topopen, clip(itext[topopen], 96)
    }
    if (ndecide > 0) {
      printf "\n%d decide row(s) -- ONLY THE USER CAN ANSWER THESE, and nothing else in the\nrepo repeats them. Every one goes in your final message (AGENTS.md, D18):\n", ndecide
      for (i = 1; i <= ndecide; i++) {
        iid = decides[i]
        printf "\n  %s  %s\n", iid, clip(itext[iid], 92)
        q = iout[iid]
        p = index(q, "QUESTION:")
        if (p > 0) q = substr(q, p)
        printf "%s", wrap(clip(q, 400), "      ", 72)
      }
    }
  }

  if (gshown + ishown == 0) exit 0
  exit 1
}
AWK
}

cmd_lint() {
  local rc=0 have_ideas=0 have_plan=0
  local -a inputs
  inputs=("$TASKS")
  # PLAN.md is only worth reading when there is an ideas.tsv to check against it.
  if [[ -f "$IDEAS" ]]; then
    have_ideas=1
    inputs+=("$IDEAS")
    if [[ -f "$PLAN" ]]; then have_plan=1; inputs+=("$PLAN"); fi
  fi
  awk -v TASKSF="$TASKS" -v IDEASF="$IDEAS" -v PLANF="$PLAN" \
      -v have_ideas="$have_ideas" -v have_plan="$have_plan" \
      "$(awk_overlap_fns)$(awk_lint_body)" "${inputs[@]}" || rc=$?
  if [[ "$rc" -ne 0 ]]; then
    echo >&2
    echo "Fix the ROW, not the lint:" >&2
    echo "  overlap  add the dep edge in the direction the work must happen, or" >&2
    echo "           narrow one row's files: column. Do NOT add a retroactive dep" >&2
    echo "           to an already-done task -- waive it instead." >&2
    echo "  waiver   an overlap that is genuinely historical is recorded in" >&2
    echo "           .aurora/tasks.tsv as a comment the lint reads:" >&2
    echo "             # lint-waive: overlap <idA> <idB>  -- why" >&2
    echo "  idea-gap a HOLE in the IDEA-<n> sequence is a row a concurrent" >&2
    echo "           whole-file write dropped (IDEA-24). Recover it from git" >&2
    echo "           history; do NOT renumber, which destroys the evidence." >&2
    echo "  idea-*   the rest are typos in .aurora/ideas.tsv. RECUR-IDEAS owns" >&2
    echo "           that file -- this lint never writes it." >&2
    echo >&2
    echo "This is advisory: 'done' deliberately does not gate on it, because a" >&2
    echo "graph defect is usually not the finishing agent's doing." >&2
    return 1
  fi
  return 0
}

# ------------------------------------------- claim / done / release / show / mine

cmd_claim() {
  local id="${1:-}" who="${2:-${AURORA_AGENT:-$(whoami)-$$}}"
  [[ -n "$id" ]] || { echo "usage: task.sh claim <id> [owner]" >&2; exit 2; }
  exists "$id" || { echo "error: unknown task '$id'" >&2; exit 2; }

  if is_done "$id"; then
    echo "error: '$id' is already done" >&2; exit 1
  fi

  local unmet; unmet="$(unmet_deps "$id")"
  if [[ -n "$unmet" ]]; then
    echo "error: '$id' is blocked on unfinished dependencies: $unmet" >&2; exit 1
  fi

  # mkdir is atomic: whichever agent wins creates the directory, the loser fails.
  if ! mkdir "$CLAIMS/$id.lock" 2>/dev/null; then
    echo "error: '$id' is already claimed by $(owner_of "$id") since $(claimed_at "$id")" >&2
    echo "hint: if that claim is stale, 'task.sh release $id' then re-claim" >&2
    exit 1
  fi

  echo "$who" > "$CLAIMS/$id.lock/owner"
  date -u +"%Y-%m-%dT%H:%M:%SZ" > "$CLAIMS/$id.lock/started"

  echo "CLAIMED $id by $who"

  # Duplicate owner names are the failure mode that cost real time once already:
  # two agents both defaulted to the same name, so a collision was
  # indistinguishable from the reader's own earlier claim, and `mine` and
  # stale-claim detection were both useless.
  local dup
  dup="$(owner_other_claims "$id" "$who")"
  if [[ -n "$dup" ]]; then
    echo >&2
    echo "warning: '$who' already holds:$dup" >&2
    echo "  If that is you, prefer one task at a time -- the critical path wants" >&2
    echo "  undivided attention and a second claim blocks another agent." >&2
    echo "  If it is a DIFFERENT agent using the same name, stop and set a" >&2
    echo "  distinct AURORA_AGENT: duplicate names make 'mine', ownership and" >&2
    echo "  stale-claim takeover meaningless." >&2
  fi

  # A dep edge orders the ROWS, not the SESSIONS. `lint` proves the static graph
  # is ordered; it cannot see that two agents are inside overlapping rows RIGHT
  # NOW, which is when the damage happens (D11): the neighbour is mid-edit, the
  # shared tree is red, and whoever reaches `done` first compiles the other's
  # half-written code. A warning rather than a refusal, because the dep edge may
  # make it legitimate and the agent may be taking over a stale claim -- the
  # point is that the collision is visible at the moment it starts instead of at
  # a `done` refusal an hour later.
  local conflicts cid cowner cfiles
  conflicts="$(claim_file_conflicts "$id")"
  if [[ -n "$conflicts" ]]; then
    echo >&2
    echo "warning: '$id' shares files with a LIVE claim:" >&2
    while IFS=$'\t' read -r cid cowner cfiles; do
      printf '  %-11s %-12s %s\n' "$cid" "$cowner" "$cfiles" >&2
    done <<< "$conflicts"
    echo "  A dependency edge orders the ROWS, not the SESSIONS: while both are" >&2
    echo "  live the tree carries both halves, so whoever reaches 'done' first" >&2
    echo "  compiles the other's work in progress." >&2
    echo "  Talk to that owner before touching a shared file, or wait for them." >&2
    echo "  If their claim is stale: 'task.sh release <id>' then re-claim." >&2
  fi

  echo
  cmd_show "$id"
  return 0
}

# Print the tail AND head of a log. Compile errors appear at the top of cargo
# output; test-failure summaries appear at the bottom. A plain `tail` would hide
# the first, a plain `head` the second, so show both ends when the log is long.
show_log() {
  local log="$1" lines
  lines="$(wc -l < "$log" | tr -d ' ')"
  echo "--- verification output ($lines lines: $log) ---" >&2
  if [[ "$lines" -le 60 ]]; then
    cat "$log" >&2
  else
    head -30 "$log" >&2
    echo "  [...$((lines - 50)) lines omitted...]" >&2
    tail -20 "$log" >&2
  fi
  echo "--- end verification output ---" >&2
  return 0
}

# Files named in a verification log, repo-relative and de-duplicated (TOOL-5).
#
# rustfmt reports "Diff in <abs path>:<line>:"; cargo and clippy report
# "  --> <path relative to the manifest>:<line>:<col>". Both are normalised to
# repo-relative form here so the list can be compared directly against the
# `files:` column in tasks.tsv and against blame_context's output.
#
# Why this exists: `done` compiles the whole shared working tree, so a failure is
# frequently in a file the reader neither owns nor may edit. blame_context says
# *who else is live*; this says *which file*, which is the half that was missing.
offending_files() { # offending_files <log>
  local log="$1" path
  # Strip ANSI colour first: rustfmt colours its diff even when redirected.
  sed 's/\x1b\[[0-9;]*[mK]//g' "$log" \
    | sed -n \
        -e 's|^Diff in \(.*\):[0-9]\{1,\}:$|\1|p' \
        -e 's|^Diff in \(.*\) at line [0-9]\{1,\}:$|\1|p' \
        -e 's|^[[:space:]]*--> \([^: ]*\):[0-9]\{1,\}:[0-9]\{1,\}.*$|\1|p' \
    | while IFS= read -r path; do
        path="${path#"$ROOT"/}"
        # cargo runs in the manifest directory, so its paths start at `src/`.
        [[ "$path" == src/* ]] && path="crate/$path"
        printf '%s\n' "$path"
      done \
    | sort -u
  return 0
}

# Live claims other than <id> whose files overlap <id>'s, one per line:
#   <other-id><TAB><owner><TAB><shared files>
claim_file_conflicts() { # claim_file_conflicts <id>
  local self="$1" own id other_files shared
  own="$(files_of "$self")"
  if [[ "$own" == "-" ]]; then return 0; fi
  while IFS=$'\t' read -r id _w _d other_files _t; do
    if [[ "$id" != "$self" ]] && is_claimed "$id"; then
      shared="$(shared_files "$own" "$other_files")"
      if [[ -n "$shared" ]]; then
        printf '%s\t%s\t%s\n' "$id" "$(owner_of "$id")" "$shared"
      fi
    fi
  done < <(rows)
  return 0
}

# Other live claims held by <who>, excluding <exclude-id>. Space separated.
owner_other_claims() { # owner_other_claims <exclude-id> <who>
  local self="$1" who="$2" id out=""
  while IFS=$'\t' read -r id _w _d _f _t; do
    if [[ "$id" != "$self" ]] && is_claimed "$id" && [[ "$(owner_of "$id")" == "$who" ]]; then
      out="$out $id"
    fi
  done < <(rows)
  echo "$out"
  return 0
}

# On a failed verification, say who else is mid-flight. In a shared working tree
# `cargo test` sees EVERY agent's uncommitted edits, so a refusal is not proof
# the claiming agent broke anything. Naming the other owners and their files lets
# the reader attribute the failure instead of "fixing" someone else's work.
blame_context() {
  local self="$1" id any=0
  while IFS=$'\t' read -r id _w _d files _t; do
    if [[ "$id" != "$self" ]] && is_claimed "$id"; then
      if [[ "$any" -eq 0 ]]; then
        echo >&2
        echo "Other agents hold claims right now:" >&2
      fi
      any=1
      printf '  %-11s %s since %s\n' "$id" "$(owner_of "$id")" "$(claimed_at "$id")" >&2
      echo "            files: $files" >&2
    fi
  done < <(rows)
  echo >&2
  if [[ "$any" -eq 0 ]]; then
    echo "No other claims are live, so this failure is almost certainly yours." >&2
  else
    echo "If the failure above is in a file you do NOT own, it is not your break:" >&2
    echo "a shared tree means their in-flight edits are compiled with yours." >&2
    echo "Coordinate with that owner. Do NOT revert or 'fix' their work." >&2
    echo "If you are genuinely finished, re-run with: --force <reason>" >&2
  fi
  return 0
}

cmd_done() {
  local id="${1:-}"
  [[ -n "$id" ]] || { echo "usage: task.sh done <id> [--force <reason>]" >&2; exit 2; }
  exists "$id" || { echo "error: unknown task '$id'" >&2; exit 2; }
  is_done "$id" && { echo "'$id' already marked done"; return 0; }

  # Recurring tasks (RECUR-*) are standing work and must never carry a done
  # marker: markers are permanent and committed, so one `done` would retire the
  # row for good and the mechanism would die silently -- the exact failure shape
  # this repo keeps meeting. Checked before --force is even parsed, because
  # "forcing" is not a meaningful answer to "this task does not end".
  if [[ "$id" == RECUR-* ]]; then
    echo "error: '$id' is a recurring task; it is never done." >&2
    echo "  A done marker is permanent, so this would retire the row for good." >&2
    echo "  Finish your pass and hand it back to the board instead:" >&2
    echo "    ./scripts/task.sh release $id" >&2
    exit 2
  fi

  # Optional escape hatch: --force <reason>. The reason is mandatory and is
  # recorded in the (committed) done marker, so forcing is visible in review.
  local force=0 reason=""
  shift || true
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --force)
        force=1
        reason="${2:-}"
        if [[ -z "$reason" ]]; then
          echo "error: --force requires a reason, e.g. --force '0.7 has camera.rs mid-refactor'" >&2
          exit 2
        fi
        shift 2 ;;
      *)
        echo "error: unexpected argument '$1'" >&2
        echo "usage: task.sh done <id> [--force <reason>]" >&2
        exit 2 ;;
    esac
  done

  if ! is_claimed "$id"; then
    echo "warning: '$id' was never claimed; marking done anyway" >&2
  fi

  echo "Verifying before marking '$id' done..."
  # shellcheck disable=SC1091
  [[ -f "$HOME/.cargo/env" ]] && source "$HOME/.cargo/env"

  # Deliberately outside the repo: no .gitignore entry needed and no `git status`
  # noise for the next agent.
  #
  # Checks run in sequence and stop at the first failure, written flat rather than
  # nested so adding a fifth does not deepen the indentation by another level.
  #
  # `mktemp -t <prefix>` is a BSD spelling: GNU requires the template to carry at
  # least three trailing X's and treats `-t` as deprecated. Passing an explicit
  # template works on both, and getting this wrong is not a small bug --
  # `set -euo pipefail` aborts the function before the first check runs, so every
  # task on a GNU system refused with a message that looked like a check failure.
  local log failed="" manifest="$ROOT/crate/Cargo.toml"
  log="$(mktemp "${TMPDIR:-/tmp}/aurora-verify.XXXXXX")"

  if [[ -z "$failed" ]]; then
    if cargo test --manifest-path "$manifest" >"$log" 2>&1; then
      echo "  tests      OK"
    else
      failed="tests (pnpm test:core)"
    fi
  fi

  if [[ -z "$failed" ]]; then
    if cargo clippy --manifest-path "$manifest" --all-targets -- -D warnings >"$log" 2>&1; then
      echo "  clippy     OK"
    else
      failed="clippy (pnpm lint:core)"
    fi
  fi

  if [[ -z "$failed" ]]; then
    if cargo fmt --manifest-path "$manifest" --check >"$log" 2>&1; then
      echo "  fmt        OK"
    else
      # Deliberately does NOT advise crate-wide `cargo fmt` (TOOL-5): it takes no
      # path argument, so it rewrites every file in the crate including the ones
      # other agents are editing right now. That has already damaged in-flight
      # work once. `rustfmt` on your own paths is the safe equivalent.
      failed="rustfmt -- run: rustfmt --edition 2021 <your files>  (NOT crate-wide cargo fmt)"
    fi
  fi

  # The wasm32 build (TOOL-4). Host `cargo test` compiles neither renderer.rs,
  # scene.rs nor wasm_api.rs -- all three are #[cfg(target_arch = "wasm32")] --
  # so a task can turn the application into rubble with a fully green host gate.
  # 0.7 (f64 camera) is exactly that shape: it changes signatures those three
  # files call. Skipped rather than failed when the toolchain cannot do it, so a
  # machine without the target is not blocked from completing work.
  if [[ -z "$failed" ]]; then
    if ! command -v rustup >/dev/null 2>&1; then
      echo "  wasm       SKIPPED (no rustup; cannot confirm the wasm32 target)"
    elif ! rustup target list --installed 2>/dev/null | grep -qx wasm32-unknown-unknown; then
      echo "  wasm       SKIPPED (target wasm32-unknown-unknown not installed)"
      echo "             install it with: rustup target add wasm32-unknown-unknown" >&2
    elif cargo check --manifest-path "$manifest" --target wasm32-unknown-unknown >"$log" 2>&1; then
      echo "  wasm       OK"
    else
      failed="wasm32 build -- renderer.rs / scene.rs / wasm_api.rs are cfg-gated, so host tests never compile them"
    fi
  fi

  if [[ -n "$failed" ]]; then
    echo >&2
    echo "FAILED: $failed" >&2
    show_log "$log"

    # Name the files before naming the other claimants: "which file broke" is
    # what makes "is it mine?" answerable (TOOL-5).
    local blamed blamed_file
    blamed="$(offending_files "$log")"
    if [[ -n "$blamed" ]]; then
      echo >&2
      echo "Files named in the output:" >&2
      while IFS= read -r blamed_file; do
        printf '  %s\n' "$blamed_file" >&2
      done <<< "$blamed"
      echo >&2
      echo "Compare these against your claim's 'files:' list. Touch only yours." >&2
    fi

    blame_context "$id"
    if [[ "$force" -eq 0 ]]; then
      echo >&2
      echo "REFUSING to mark '$id' done." >&2
      exit 1
    fi
    echo >&2
    echo "!! FORCED: marking '$id' done despite the failure above." >&2
    echo "!! reason: $reason" >&2
    echo "!! This is recorded in $DONE/$id and is visible in review." >&2
  else
    rm -f "$log"
  fi

  {
    echo "owner: $(is_claimed "$id" && owner_of "$id" || echo unknown)"
    echo "finished: $(date -u +"%Y-%m-%dT%H:%M:%SZ")"
    if [[ "$force" -eq 1 ]]; then
      echo "forced: yes"
      echo "forced_failure: ${failed:-none}"
      echo "reason: $reason"
    fi
  } > "$DONE/$id"

  rm -rf "$CLAIMS/$id.lock"
  echo "DONE $id"
  echo
  echo "Now: tick the $id checkbox in PLAN.md and append to its Session log."
  echo
  echo "Newly unblocked:"
  local id2 any=0
  while IFS=$'\t' read -r id2 _w _d _f t; do
    if [[ "$(state_of "$id2")" == "available" ]]; then any=1; echo "  $id2  --  $t"; fi
  done < <(rows)
  if [[ "$any" -eq 0 ]]; then
    echo "  (nothing -- ask the user what to do next)"
  fi
  return 0
}

cmd_release() {
  local id="${1:-}"
  [[ -n "$id" ]] || { echo "usage: task.sh release <id>" >&2; exit 2; }
  if is_claimed "$id"; then
    echo "released $id (was $(owner_of "$id") since $(claimed_at "$id"))"
    rm -rf "$CLAIMS/$id.lock"
  else
    echo "'$id' was not claimed"
  fi
  return 0
}

cmd_show() {
  local id="${1:-}"
  [[ -n "$id" ]] || { echo "usage: task.sh show <id>" >&2; exit 2; }
  exists "$id" || { echo "error: unknown task '$id'" >&2; exit 2; }
  echo "id:    $id"
  echo "title: $(title_of "$id")"
  echo "wave:  $(wave_of "$id")"
  echo "state: $(state_of "$id")"
  echo "deps:  $(deps_of "$id")"
  echo "files: $(files_of "$id")"
  local unmet; unmet="$(unmet_deps "$id")"
  if [[ -n "$unmet" ]]; then
    echo "unmet: $unmet"
  fi
  if is_claimed "$id"; then
    echo "owner: $(owner_of "$id") since $(claimed_at "$id")"
  fi
  echo
  echo "Design notes for $id are in PLAN.md. Read AGENTS.md before editing."
  return 0
}

cmd_mine() {
  local who="${1:-${AURORA_AGENT:-}}"
  local id any=0
  while IFS=$'\t' read -r id _w _d _f t; do
    if is_claimed "$id"; then
      if [[ -z "$who" || "$(owner_of "$id")" == "$who" ]]; then
        any=1; printf '%-11s %s (%s)\n' "$id" "$t" "$(owner_of "$id")"
      fi
    fi
  done < <(rows)
  if [[ "$any" -eq 0 ]]; then
    echo "no active claims${who:+ for $who}"
  fi
  return 0
}

case "${1:-status}" in
  status)  cmd_status ;;
  next)    shift; cmd_next "$@" ;;
  claim)   shift; cmd_claim "$@" ;;
  done)    shift; cmd_done "$@" ;;
  release) shift; cmd_release "$@" ;;
  show)    shift; cmd_show "$@" ;;
  mine)    shift; cmd_mine "$@" ;;
  lint)    shift; cmd_lint "$@" ;;
  *)
    usage
    exit 2 ;;
esac
