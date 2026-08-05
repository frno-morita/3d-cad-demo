#!/usr/bin/env bash
#
# Aurora task coordination for parallel agents.
#
# Task graph:  .aurora/tasks.tsv   (immutable: ids, deps, file ownership)
# Claims:      .aurora/claims/<id>.lock/   (a directory -- mkdir is atomic)
# Completions: .aurora/done/<id>
#
# Deriving state from the filesystem rather than a status column in a shared
# file is deliberate: two agents claiming different tasks touch different paths,
# so there is nothing to merge and no column to drift out of sync.
#
# Usage:
#   scripts/task.sh status            # full board
#   scripts/task.sh next              # tasks available to claim right now
#   scripts/task.sh claim <id> [who]  # atomically claim a task
#   scripts/task.sh done <id>         # verify then mark complete
#   scripts/task.sh release <id>      # abandon a claim
#   scripts/task.sh show <id>         # deps, files, title, state
#   scripts/task.sh mine [who]        # tasks currently claimed by an owner

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TASKS="$ROOT/.aurora/tasks.tsv"
CLAIMS="$ROOT/.aurora/claims"
DONE="$ROOT/.aurora/done"

mkdir -p "$CLAIMS" "$DONE"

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

# --------------------------------------------------------------------- actions

cmd_status() {
  printf '%-9s %-5s %-10s %s\n' "ID" "WAVE" "STATE" "DETAIL"
  printf '%-9s %-5s %-10s %s\n' "---------" "----" "----------" "------"
  local id state detail
  while IFS=$'\t' read -r id wave _deps _files title; do
    state="$(state_of "$id")"
    case "$state" in
      done)      detail="$title" ;;
      claimed)   detail="[$(owner_of "$id") since $(claimed_at "$id")] $title" ;;
      blocked)   detail="waiting on: $(unmet_deps "$id")" ;;
      available) detail="$title" ;;
    esac
    printf '%-9s %-5s %-10s %s\n' "$id" "$wave" "$state" "$detail"
  done < <(rows)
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
  echo
  cmd_show "$id"
}

cmd_done() {
  local id="${1:-}"
  [[ -n "$id" ]] || { echo "usage: task.sh done <id>" >&2; exit 2; }
  exists "$id" || { echo "error: unknown task '$id'" >&2; exit 2; }
  is_done "$id" && { echo "'$id' already marked done"; return 0; }

  if ! is_claimed "$id"; then
    echo "warning: '$id' was never claimed; marking done anyway" >&2
  fi

  echo "Verifying before marking '$id' done..."
  # shellcheck disable=SC1091
  [[ -f "$HOME/.cargo/env" ]] && source "$HOME/.cargo/env"

  if ! cargo test --manifest-path "$ROOT/crate/Cargo.toml" >/dev/null 2>&1; then
    echo "REFUSING: pnpm test:core fails. Fix it before marking done." >&2
    exit 1
  fi
  echo "  tests      OK"

  if ! (cargo clippy --manifest-path "$ROOT/crate/Cargo.toml" --all-targets -- -D warnings >/dev/null 2>&1 \
        && cargo fmt --manifest-path "$ROOT/crate/Cargo.toml" --check >/dev/null 2>&1); then
    echo "REFUSING: pnpm lint:core fails. Fix it before marking done." >&2
    exit 1
  fi
  echo "  lint       OK"

  {
    echo "owner: $(is_claimed "$id" && owner_of "$id" || echo unknown)"
    echo "finished: $(date -u +"%Y-%m-%dT%H:%M:%SZ")"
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
  [[ "$any" -eq 0 ]] && echo "  (nothing -- ask the user what to do next)"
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
  [[ -n "$unmet" ]] && echo "unmet: $unmet"
  is_claimed "$id" && echo "owner: $(owner_of "$id") since $(claimed_at "$id")"
  echo
  echo "Design notes for $id are in PLAN.md. Read AGENTS.md before editing."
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
  [[ "$any" -eq 0 ]] && echo "no active claims${who:+ for $who}"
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
    sed -n '2,25p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
    exit 2 ;;
esac
