#!/usr/bin/env bash
#
# Stage A2+A3 of MIGRATION.md (D69/D70): split the two whole-file coordination
# TSVs into one-row-per-file fragments, move the lint waivers to their own
# file, and delete the originals.
#
#   .aurora/ideas.tsv  ->  .aurora/ideas.d/IDEA-<n>.tsv   (one row per file)
#   .aurora/tasks.tsv  ->  .aurora/tasks.d/<id>.tsv       (one row per file)
#   '# lint-waive:' lines from both  ->  .aurora/waivers
#
# This script is the mechanical half of the migration, kept in the tree as
# review evidence (MIGRATION.md: "scripted, reviewed and committed in one go,
# not done by hand"). It is a ONE-SHOT: it refuses to run when the fragment
# directories already exist or the source TSVs are gone, so it cannot damage
# the migrated state it created. Safe to delete after the user's UAT merge.
#
# What it deliberately does NOT migrate: the TSV header comment blocks. Those
# are documentation, not rows, and their durable homes are authored by hand in
# the same commit (.aurora/tasks.d/README.md, .aurora/ideas.d/README.md) --
# a generated README would carry the OLD ordering rule into the new layout.
#
# Verification before anything is deleted: every non-comment, non-blank row of
# each source file must land byte-identical in the fragment named by its first
# field, the row counts must match, and every waiver line must appear in
# .aurora/waivers. Any mismatch aborts with the originals untouched.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TASKS="$ROOT/.aurora/tasks.tsv"
IDEAS="$ROOT/.aurora/ideas.tsv"
TASKS_D="$ROOT/.aurora/tasks.d"
IDEAS_D="$ROOT/.aurora/ideas.d"
WAIVERS="$ROOT/.aurora/waivers"

[[ -f "$TASKS" ]] || { echo "error: $TASKS not found -- already migrated?" >&2; exit 1; }
[[ -f "$IDEAS" ]] || { echo "error: $IDEAS not found -- already migrated?" >&2; exit 1; }
[[ ! -e "$TASKS_D" ]] || { echo "error: $TASKS_D already exists -- refusing to overwrite" >&2; exit 1; }
[[ ! -e "$IDEAS_D" ]] || { echo "error: $IDEAS_D already exists -- refusing to overwrite" >&2; exit 1; }
[[ ! -e "$WAIVERS" ]] || { echo "error: $WAIVERS already exists -- refusing to overwrite" >&2; exit 1; }

mkdir -p "$TASKS_D" "$IDEAS_D"

# ------------------------------------------------------------------ waivers
#
# Same syntax, new home. Order is preserved (tasks.tsv's lines first, then
# ideas.tsv's) so `lint --waivers` keeps printing a stable, diffable list.
#
# The backticks below are prose quoting command names, not expansions.
# shellcheck disable=SC2016
{
  echo '# Aurora lint waivers (D69) -- read by `task.sh lint`, both sections.'
  echo '#'
  echo '# A finding that must stand is waived here, explicitly and with a reason:'
  echo '#   # lint-waive: <check> <args...>  -- reason'
  echo '# For `overlap` the args are the two ids, in either order. Waive only what'
  echo '# is genuinely unfixable -- a stale waiver is itself a finding. The full'
  echo '# conventions are recorded in PLAN.md under TOOL-7.'
  echo '#'
  echo '# Until D69 these lines lived as comments inside .aurora/tasks.tsv and'
  echo '# .aurora/ideas.tsv; the surrounding argument for the first three is'
  echo "# preserved in PLAN.md's TOOL-7 section and the git history of those files."
  grep -E '^#[[:space:]]*lint-waive:' "$TASKS"
  grep -E '^#[[:space:]]*lint-waive:' "$IDEAS"
} > "$WAIVERS"

# ------------------------------------------------------------------ rows
#
# A row's fragment is named by its first field. print > file in awk keeps the
# row byte-identical (no re-splitting round trip), and the file count doubles
# as the duplicate check: a duplicate id would write one file twice, and the
# row-count comparison below would catch the loss.
split_rows() { # split_rows <src> <destdir>
  awk -F'\t' -v dir="$2" '
    /^#/ { next }
    /^[ \t]*$/ { next }
    {
      if ($1 == "") { print "row with empty id at line " FNR > "/dev/stderr"; exit 1 }
      out = dir "/" $1 ".tsv"
      print > out
      close(out)
    }
  ' "$1"
}

split_rows "$TASKS" "$TASKS_D"
split_rows "$IDEAS" "$IDEAS_D"

# ------------------------------------------------------------------ verify
verify_rows() { # verify_rows <src> <destdir> <label>
  local src="$1" dir="$2" label="$3" want got id row frag
  want="$(grep -cv -E '^#|^[[:space:]]*$' "$src" || true)"
  got="$(find "$dir" -name '*.tsv' | wc -l | tr -d ' ')"
  if [[ "$want" != "$got" ]]; then
    echo "error: $label: $want source rows but $got fragments -- duplicate or lost id; originals untouched" >&2
    exit 1
  fi
  while IFS= read -r row; do
    id="${row%%$'\t'*}"
    frag="$dir/$id.tsv"
    if [[ ! -f "$frag" ]]; then
      echo "error: $label: no fragment for row '$id'; originals untouched" >&2
      exit 1
    fi
    if [[ "$(cat "$frag")" != "$row" ]]; then
      echo "error: $label: fragment $id.tsv differs from its source row; originals untouched" >&2
      exit 1
    fi
  done < <(grep -v -E '^#|^[[:space:]]*$' "$src")
  echo "  $label: $got row(s) -> $dir, every one byte-identical"
}

verify_rows "$TASKS" "$TASKS_D" "tasks"
verify_rows "$IDEAS" "$IDEAS_D" "ideas"

want_w="$(( $(grep -cE '^#[[:space:]]*lint-waive:' "$TASKS") + $(grep -cE '^#[[:space:]]*lint-waive:' "$IDEAS") ))"
got_w="$(grep -cE '^#[[:space:]]*lint-waive:' "$WAIVERS")"
if [[ "$want_w" != "$got_w" ]]; then
  echo "error: $want_w waiver lines in the sources but $got_w in $WAIVERS; originals untouched" >&2
  exit 1
fi
echo "  waivers: $got_w line(s) -> $WAIVERS"

rm "$TASKS" "$IDEAS"
echo "migrated: originals deleted; readers now live in scripts/task.sh (D69/D70)"
