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

Exit codes:
  0  success
  1  refused (verification failed, task blocked, or claim lost)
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
  printf '%-9s %-5s %-10s %s\n' "ID" "WAVE" "STATE" "DETAIL"
  printf '%-9s %-5s %-10s %s\n' "---------" "----" "----------" "------"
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
    printf '%-9s %-5s %-10s %s\n' "$id" "$wave" "$state" "$detail"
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
      printf '  %-9s %s since %s\n' "$id" "$(owner_of "$id")" "$(claimed_at "$id")" >&2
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
        any=1; printf '%-9s %s (%s)\n' "$id" "$t" "$(owner_of "$id")"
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
  *)
    usage
    exit 2 ;;
esac
