#!/usr/bin/env bash
#
# Stage A4 of MIGRATION.md (D71): split PLAN.md's per-task briefs -- every
# level-3 `### <id> ...` section whose first heading token is a board-shaped
# task id -- into one file per id under PLAN.d/, and delete them from PLAN.md.
#
#   PLAN.md `### 0.4b -- ...` section  ->  PLAN.d/0.4b.md
#   two sections for one id (TOOL-5)   ->  one file, document order
#
# What deliberately stays in PLAN.md: the decision log and its D8/D9/D25
# subsections, the phase narrative, the coordination prose, and the `####`
# briefs nested inside the `### Wave 2.5` narrative (0.3a, 0.6b-0.6e -- all
# done rows; their notes are frozen history in effect, and moving them would
# tear the narrative they sit in). The id grammar below is the selector, so
# `### D8`, `### Phase 1` and `### Wave 2.5` are structurally out of scope.
#
# This script is the mechanical half of the migration, kept in the tree as
# review evidence (MIGRATION.md: "scripted, reviewed and committed in one go,
# not done by hand"), like scripts/migrate_tsv_fragments.sh before it. It is
# a ONE-SHOT: it refuses to run when PLAN.d/ already exists, so it cannot
# damage the migrated state it created. Safe to delete after the user's UAT
# merge.
#
# Verification before anything replaces PLAN.md: the pass records a manifest
# of line runs (which lines went to PLAN.md, which to which fragment), the
# original is REBUILT from the outputs by that manifest, and the rebuild must
# be byte-identical to the original. Any mismatch aborts with the original
# untouched. The fence rule and the heading rule mirror scripts/task.sh's
# readers, so what this script calls a section is what `show` calls one.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PLAN="$ROOT/PLAN.md"
PLAN_D="$ROOT/PLAN.d"

[[ -f "$PLAN" ]] || { echo "error: $PLAN not found" >&2; exit 1; }
[[ ! -e "$PLAN_D" ]] || { echo "error: $PLAN_D already exists -- refusing to overwrite" >&2; exit 1; }

STAGE="$(mktemp -d "${TMPDIR:-/tmp}/aurora-plan-briefs.XXXXXX")"
trap 'rm -rf "$STAGE"' EXIT
mkdir -p "$STAGE/PLAN.d"

# ------------------------------------------------------------------ the pass
#
# One awk over PLAN.md, writing three things: the kept PLAN.md, one file per
# id-headed section, and a manifest of contiguous line runs for the rebuild.
# A `###` heading OUTSIDE a fence whose first token matches the id grammar
# opens a section that runs to the next heading of level 1-3 outside a fence;
# `####` and deeper stay with their parent, exactly as ownership is inherited
# in task.sh's readers. Fences never open or close sections.
awk -v dir="$STAGE/PLAN.d" -v kept="$STAGE/PLAN.md.kept" -v manifest="$STAGE/manifest" '
function heading_level(s,   n, c) {
  n = 0
  while (substr(s, n + 1, 1) == "#") n++
  if (n == 0 || n > 6) return 0
  c = substr(s, n + 1, 1)
  if (c != " " && c != "\t") return 0
  return n
}
function flush_run(end) {
  if (runstart > 0) {
    if (prevdest == "K") printf "K\t%d\t%d\n", runstart, end >> manifest
    else printf "F\t%s\t%d\t%d\n", prevdest, runstart, end >> manifest
  }
}
BEGIN { infence = 0; cur = ""; prevdest = ""; runstart = 0 }
{
  if ($0 ~ /^[ \t]*```/) infence = 1 - infence
  lvl = infence ? 0 : heading_level($0)
  if (lvl >= 1 && lvl <= 3) {
    cur = ""
    if (lvl == 3) {
      t = $0
      sub(/^#+[ \t]+/, "", t)
      split(t, w, /[ \t]+/)
      tok = w[1]
      if (tok ~ /^(GATE(-[0-9]+)?|(TOOL|SETUP|PERF)-[0-9]+|F[0-9]+[a-z]?|[0-9]+[.][0-9]+[a-z]?)$/) {
        cur = tok
        if (!(tok in seen)) { seen[tok] = 1; nids++ }
        nsec++
      }
    }
  }
  dest = (cur == "") ? "K" : cur
  if (dest == "K") print >> kept
  else print >> (dir "/" dest ".md")
  if (dest != prevdest) { flush_run(NR - 1); prevdest = dest; runstart = NR }
}
END {
  flush_run(NR)
  printf "split: %d id-headed level-3 section(s) across %d id(s), %d line(s) read\n", nsec, nids, NR > "/dev/stderr"
}
' "$PLAN"

# ---------------------------------------------------------------- verify
#
# Rebuild the original from the outputs, interleaved per the manifest --
# getline keeps a per-file read position, so a fragment holding two sections
# (TOOL-5) is consumed sequentially across its two runs -- and compare bytes.
awk -F'\t' -v dir="$STAGE/PLAN.d" -v kept="$STAGE/PLAN.md.kept" '
{
  if ($1 == "K") { src = kept;              n = $3 - $2 + 1 }
  else           { src = dir "/" $2 ".md";  n = $4 - $3 + 1 }
  for (i = 0; i < n; i++) {
    if ((getline line < src) <= 0) {
      printf "error: %s ran short during rebuild\n", src > "/dev/stderr"
      exit 1
    }
    print line
  }
}
' "$STAGE/manifest" > "$STAGE/PLAN.md.rebuilt"

if ! cmp -s "$PLAN" "$STAGE/PLAN.md.rebuilt"; then
  echo "error: rebuild from kept+fragments differs from PLAN.md; originals untouched" >&2
  cmp "$PLAN" "$STAGE/PLAN.md.rebuilt" >&2 || true
  exit 1
fi

# No id-headed level-3 section may survive in the kept file: re-run the same
# selector over it and require zero.
left="$(awk '
function heading_level(s,   n, c) {
  n = 0
  while (substr(s, n + 1, 1) == "#") n++
  if (n == 0 || n > 6) return 0
  c = substr(s, n + 1, 1)
  if (c != " " && c != "\t") return 0
  return n
}
BEGIN { infence = 0 }
{
  if ($0 ~ /^[ \t]*```/) infence = 1 - infence
  if (!infence && heading_level($0) == 3) {
    t = $0
    sub(/^#+[ \t]+/, "", t)
    split(t, w, /[ \t]+/)
    if (w[1] ~ /^(GATE(-[0-9]+)?|(TOOL|SETUP|PERF)-[0-9]+|F[0-9]+[a-z]?|[0-9]+[.][0-9]+[a-z]?)$/) print NR ": " $0
  }
}
' "$STAGE/PLAN.md.kept")"
if [[ -n "$left" ]]; then
  echo "error: id-headed sections remain in the kept PLAN.md; originals untouched" >&2
  printf '%s\n' "$left" >&2
  exit 1
fi

# Every fragment must open with its own `### <id>` heading.
for f in "$STAGE/PLAN.d"/*.md; do
  [[ -e "$f" ]] || continue
  id="${f##*/}"; id="${id%.md}"
  first="$(head -1 "$f")"
  case "$first" in
    "### $id "*|"### $id") : ;;
    *)
      echo "error: fragment $id.md does not open with its own heading: $first; originals untouched" >&2
      exit 1 ;;
  esac
done

# ------------------------------------------------------------------ install
mv "$STAGE/PLAN.md.kept" "$PLAN"
mv "$STAGE/PLAN.d" "$PLAN_D"

frag_count="$(find "$PLAN_D" -name '*.md' | wc -l | tr -d ' ')"
echo "migrated: $frag_count brief file(s) -> PLAN.d/, PLAN.md rewritten in place (D71)"
echo "verify next: task.sh status/next/lint unchanged, check_citations.sh green"
