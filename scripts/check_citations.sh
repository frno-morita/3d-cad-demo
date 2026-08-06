#!/usr/bin/env bash
#
# Verify PLAN.md's code citations (D24, TOOL-14).
#
# PLAN.md cites code as `path/to/file.ext#anchor`, where the anchor is a literal
# string that must appear in that file. It does NOT cite line numbers: 224 of them
# had accumulated, all of them in bounds, and the drift that prompted this was
# in-bounds drift -- `renderer.rs:340-347` still resolved to real lines, they were
# just the wrong lines, three sections deep. An existence-and-bounds check cannot
# see that failure by construction (measured: zero of 219 resolvable citations were
# out of bounds), so the line number was removed rather than checked.
#
# Two checks, both cheap:
#
#   anchor   every `file#anchor` in a live section resolves: the file exists, and
#            the anchor appears in it verbatim. A rename, a move or a deleted item
#            fails here -- loudly, which a line number never did.
#   frozen   no NEW `file:line` citation appears in a live section. This is what
#            makes the migration stick; without it the old form returns within a
#            week and nothing notices.
#
# The four historical sections are exempt and deliberately still carry line
# numbers: `## Session log`, `## Decision log`, `## Goal` and
# `## Baseline: what exists today`. A dated entry is a statement about what was
# true on that date. Rewriting it would falsify the record -- the same reason
# `.aurora/tasks.tsv` waives three overlap findings instead of adding retroactive
# dependency edges to done tasks.
#
# What is deliberately NOT checked: a bare filename in prose (`renderer.rs` with
# no anchor). It carries no location claim, so it cannot rot except by a rename,
# and checking every backticked filename would flag `pkg/*.d.ts`, an external
# crate's path and every hypothetical file a design section discusses. A citation
# that wants to be checked carries an anchor.
#
# Reserved, not built (D12): the anchor is an opaque literal, so a stable id
# comment -- a path#AUR-7f3a form -- already validates unchanged the day someone
# wants one in a file they own. Adding an accepted form later is backwards
# compatible; that is why this checker does not care what an anchor looks like.
#
# Known behaviour, hit while writing D24: prose that *illustrates* the citation
# syntax is indistinguishable from a citation, so an example must use a
# placeholder with no file extension (`path#anchor`) rather than a plausible one
# (`file.rs#anchor`), which is checked and fails. This is the right trade -- an
# escape hatch would be a way to silence a real finding -- but it surprises the
# first person to document the form, so it is written down here.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

# --------------------------------------------------------------------- selftest
#
# Lives here rather than in `scripts/task_selftest.sh` for an ownership reason:
# that file is declared by TOOL-8, TOOL-9, TOOL-11 and TOOL-13, and TOOL-14 owns
# only this script and `ci.yml`. A check whose fixtures cannot be added is a check
# nobody can prove non-vacuous, so it carries its own.
#
# Every case runs the real code path by re-invoking this script on a fixture
# PLAN.md. Citations always resolve from the repo root, so a fixture in /tmp cites
# real repo files -- which is the behaviour to want.
if [[ "${1:-}" == "--selftest" ]]; then
  tmp="$(mktemp -d "${TMPDIR:-/tmp}/aurora-citations.XXXXXX")"
  trap 'rm -rf "$tmp"' EXIT
  pass=0
  fail=0

  case_() { # case_ <name> <expected-status> <expected-substring|-> <plan body...>
    local name="$1" want="$2" needle="$3"
    shift 3
    printf '%s\n' "$@" > "$tmp/PLAN.md"
    local out status=0
    out="$("$0" "$tmp/PLAN.md" 2>&1)" || status=$?
    if [[ "$status" -ne "$want" ]]; then
      printf '  FAIL  %s: expected exit %s, got %s\n' "$name" "$want" "$status"
      printf '%s\n' "$out" | sed 's/^/          /'
      fail=$((fail + 1))
      return
    fi
    if [[ "$needle" != "-" ]] && ! printf '%s' "$out" | grep -q -- "$needle"; then
      printf '  FAIL  %s: output did not mention %s\n' "$name" "$needle"
      printf '%s\n' "$out" | sed 's/^/          /'
      fail=$((fail + 1))
      return
    fi
    printf '  ok    %s\n' "$name"
    pass=$((pass + 1))
  }

  echo "check_citations selftest"

  case_ "a resolving anchor passes" 0 "0 findings" \
    "## Parallel development" \
    'The band is in `crate/src/kernel/tol.rs#pub fn near_zero`.'

  case_ "a renamed or deleted item FAILS" 1 "does not contain" \
    "## Parallel development" \
    'Gone: `crate/src/kernel/tol.rs#fn a_name_that_is_not_in_that_file`.'

  case_ "a missing file FAILS" 1 "no such file" \
    "## Parallel development" \
    'Moved: `crate/src/no_such_module.rs#fn whatever`.'

  case_ "a line number in a live section FAILS" 1 "cites a LINE NUMBER" \
    "## Parallel development" \
    'Old form: `crate/src/kernel/tol.rs:141`.'

  case_ "a bare line continuation FAILS" 1 "bare line reference" \
    "## Parallel development" \
    'And also at `:142`.'

  # The exemption is the half most likely to be "simplified" away later.
  case_ "the same line number in the session log PASSES" 0 "0 findings" \
    "## Session log" \
    '**2026-08-05** — it was at `crate/src/kernel/tol.rs:141` that day.'

  case_ "frozen exemption ends at the next section" 1 "cites a LINE NUMBER" \
    "## Session log" \
    'Dated: `crate/src/kernel/tol.rs:141`.' \
    "## Parallel development" \
    'Live: `crate/src/kernel/tol.rs:141`.'

  # The anchor check is NOT scoped to live sections: an anchor claims something
  # exists now, wherever it is written.
  case_ "a broken anchor in the session log still FAILS" 1 "does not contain" \
    "## Session log" \
    '**2026-08-05** — `crate/src/kernel/tol.rs#fn a_name_that_is_not_in_that_file`.'

  # Splitting on the FIRST `#` is what lets an anchor be arbitrary code.
  case_ "an anchor may contain # and spaces" 0 "0 findings" \
    "## Parallel development" \
    'The attribute: `crate/src/camera.rs#[cfg_attr(target_arch = "wasm32"`.'

  # D12, measured rather than asserted: an opaque id anchor already validates,
  # so a stable-id scheme needs no change here the day someone wants one.
  case_ "an opaque id anchor already validates (reserved GUID form)" 0 "0 findings" \
    "## Parallel development" \
    'Reserved: `scripts/check_citations.sh#D24`.'

  echo
  echo "check_citations selftest: $pass passed, $fail failed"
  [[ "$fail" -eq 0 ]] || exit 1
  exit 0
fi

PLAN="${1:-$ROOT/PLAN.md}"

if [[ ! -f "$PLAN" ]]; then
  echo "error: no PLAN.md at $PLAN" >&2
  exit 2
fi

# Sections whose citations are frozen history. Matched as a prefix of the `## `
# heading, so `## Baseline: what exists today` needs no exact restatement here.
FROZEN_SECTIONS=(
  "## Session log"
  "## Decision log"
  "## Goal"
  "## Baseline: what exists today"
)

# Joined with `|` rather than newlines: `awk -v` cannot carry a literal newline,
# and the headings themselves contain `:` and spaces, so those are unusable as
# separators ("## Baseline: what exists today").
frozen_list="$(printf '%s|' "${FROZEN_SECTIONS[@]}")"

# One awk pass, tracking the current `## ` heading. The two checks have different
# scopes and it matters which is which:
#
#   * the ANCHOR check runs everywhere, frozen sections included. An anchor is a
#     claim that something exists *now*, so it is checkable and worth checking
#     wherever it appears -- a dated entry that cites `file#fn thing` is still
#     wrong once `thing` is renamed.
#   * the LINE-NUMBER check runs only in live sections, because that is the rule
#     about history: a dated entry may keep the line number it was written with.
#
# Findings carry the PLAN.md line so the message is actionable without opening it.
findings="$(
  awk -v frozen="$frozen_list" -v root="$ROOT" '
    BEGIN {
      n = split(frozen, f, "|")
      for (i = 1; i <= n; i++) if (f[i] != "") frozen_pfx[++nf] = f[i]
      live = 1
    }

    function is_frozen(head,   i) {
      for (i = 1; i <= nf; i++)
        if (substr(head, 1, length(frozen_pfx[i])) == frozen_pfx[i]) return 1
      return 0
    }

    # `file exists` and `anchor appears in it`, without shelling out per anchor.
    function anchor_ok(path, anchor,   line, found, full) {
      full = root "/" path
      if ((getline line < full) < 0) { close(full); return -1 }   # unreadable
      found = 0
      do { if (index(line, anchor)) { found = 1; break } } while ((getline line < full) > 0)
      close(full)
      return found
    }

    /^## / { live = is_frozen($0) ? 0 : 1 }

    {
      rest = $0
      # `path#anchor` -- the anchor runs to the closing backtick and may contain
      # anything except one, including `#`, spaces and parentheses.
      while (match(rest, /`[A-Za-z0-9_.\/-]+\.(rs|ts|svelte|toml|tsv|yml|yaml|wgsl|sh|md|json)#[^`]+`/)) {
        cit = substr(rest, RSTART + 1, RLENGTH - 2)
        rest = substr(rest, RSTART + RLENGTH)
        h = index(cit, "#")
        path = substr(cit, 1, h - 1)
        anchor = substr(cit, h + 1)
        ok = anchor_ok(path, anchor)
        if (ok == -1)
          printf "FINDING  anchor   PLAN.md:%d: no such file `%s` (cited as `%s#%s`)\n", FNR, path, path, anchor
        else if (ok == 0)
          printf "FINDING  anchor   PLAN.md:%d: `%s` does not contain \"%s\" -- the item moved, was renamed or was deleted\n", FNR, path, anchor
      }

      if (!live) next   # a dated entry keeps the line numbers it was written with

      rest = $0
      while (match(rest, /`[A-Za-z0-9_.\/-]+\.(rs|ts|svelte|toml|tsv|yml|yaml|wgsl|sh|md|json):[0-9]+(-[0-9]+)?`/)) {
        cit = substr(rest, RSTART + 1, RLENGTH - 2)
        rest = substr(rest, RSTART + RLENGTH)
        printf "FINDING  frozen   PLAN.md:%d: `%s` cites a LINE NUMBER in a live section; cite `file#anchor` instead (D24)\n", FNR, cit
      }

      # A bare `:123` continuation inherits nothing a checker can verify.
      rest = $0
      while (match(rest, /`:[0-9]+(-[0-9]+)?`/)) {
        cit = substr(rest, RSTART + 1, RLENGTH - 2)
        rest = substr(rest, RSTART + RLENGTH)
        printf "FINDING  frozen   PLAN.md:%d: `%s` is a bare line reference; name the file and an anchor (D24)\n", FNR, cit
      }
    }
  ' "$PLAN"
)"

# `|| true` is load-bearing: grep exits 1 when a document has no anchored
# citations at all, and under `set -o pipefail` that aborted the whole script
# *before* the findings below were printed -- so every line-number finding was
# reported as a silent exit 1. The selftest caught it; nothing else would have.
anchors="$( { grep -oE '`[A-Za-z0-9_./-]+\.(rs|ts|svelte|toml|tsv|yml|yaml|wgsl|sh|md|json)#[^`]+`' "$PLAN" || true; } | wc -l | tr -d ' ')"

if [[ -n "$findings" ]]; then
  printf '%s\n' "$findings"
  count="$(printf '%s\n' "$findings" | grep -c FINDING || true)"
  echo
  echo "citation check: $anchors anchored citation(s), $count finding(s)"
  echo
  echo "Fix the CITATION, not the checker:" >&2
  echo "  anchor   the item moved or was renamed. Find where it lives now and" >&2
  echo "           update the anchor -- that is the whole point of the form: a" >&2
  echo "           rename is a semantic change and should fail loudly." >&2
  echo "  frozen   a live section may not cite a line number. Cite the enclosing" >&2
  echo "           item (\`file.rs#fn thing\`), or the file alone when the target is" >&2
  echo "           a module header with nothing to name." >&2
  exit 1
fi

echo "citation check: $anchors anchored citation(s), 0 findings"
echo "OK: every anchor resolves, and no live section cites a line number."
