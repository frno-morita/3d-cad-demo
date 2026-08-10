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
# The frozen check matches a line SPEC, not a single number (TOOL-15). A spec is
# `NNN` or `NNN-NNN`, and a citation may carry a comma-separated list of them,
# with or without a space after each comma. That is not generality for its own
# sake: the original pattern required the closing backtick immediately after the
# digits, so the form an agent reaches for the moment a citation covers two
# lines -- a comma-separated pair -- put a `,` there and evaded the gate
# entirely. Measured 2026-08-07: three such citations sat in the live
# `## Parallel development (multi-agent)` section while this script printed
# `358 anchored citation(s), 0 findings` and `no live section cites a line
# number`, green in CI.
#
# Both checks match a JOINED PARAGRAPH, not a single line (TOOL-19). Prose wraps
# at 80 columns and a citation wraps with it, so the paragraph is the unit the
# matcher needs: a run of consecutive non-blank lines, joined with one space,
# ending at a blank line or a heading. Widening the line FORM (above) does nothing
# if the line is the UNIT -- measured 2026-08-07, a fixture carrying a wrapped
# `camera.rs:NNN,NNN` and a wrapped BROKEN anchor printed `0 anchored citation(s),
# 0 findings` and exited 0. Both halves were blind and so was the headline number:
# a wrapped citation was never matched, never counted and never checked. Three
# real ones sat in live sections that day, two of them written by one task in one
# afternoon, because an author cannot see a line break as significant and
# reflowing a paragraph moves it.
#
# A finding names the line the citation OPENS on -- not the paragraph's first line
# and not the line it happens to close on, since a reader given either cannot find
# the citation. A paragraph never spans a blank line or a heading, which is what
# keeps the live/frozen boundary decidable; that boundary is the whole of D24's
# historical exemption, so a join able to cross a `## ` would trade one blind spot
# for a worse one.
#
# The three historical sections are exempt and deliberately still carry line
# numbers: `## Session log`, `## Decision log` and `## Goal`. A dated entry is a
# statement about what was true on that date. Rewriting it would falsify the
# record -- the same reason `.aurora/waivers` waives three overlap findings
# instead of adding retroactive dependency edges to done tasks.
#
# There were four until 2026-08-07: `## Baseline: what exists today` moved to
# `BASELINE.md` under D32 (TOOL-20), and TOOL-19 then dropped the entry, which
# named a heading no longer in the file. The direction is the whole reason TOOL-19
# depends on TOOL-20 over no shared file -- an entry matching no heading is inert,
# but removing it BEFORE the section moved would have made the baseline section
# live and fired all five of its frozen line citations at once.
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

  # The fixture body arrives on STDIN, from a heredoc quoted at its delimiter --
  # not as single-quoted arguments. Every fixture line is markdown carrying a
  # backticked citation, and as an argument each one read as SC2016 ("expressions
  # don't expand in single quotes"): 19 findings under shellcheck 0.11 and none
  # under the older build CI apt-installs, so the gate and the machine this repo
  # is developed on disagreed about one file. That was a blocker rather than a
  # nit, because TOOL-11 made `done` shellcheck the finishing row's own scripts:
  # no future owner of this file could complete on 19 findings it did not write
  # (TOOL-30). A quoted heredoc says "this is data" ONCE, at the delimiter, which
  # is the fix TOOL-11 already applied to
  # `scripts/task_selftest.sh#write_fixture_script`. A file-level SC2016 disable
  # would have bought the same green run by giving up a real check everywhere in
  # a file with ~19 places an author could genuinely mean an expansion.
  #
  # The heredoc bodies below are UNINDENTED on purpose, and the delimiter with
  # them: the scanner anchors headings at `/^## /`, so indenting a fixture would
  # change what it asserts, and `<<-` strips leading tabs only.
  case_() { # case_ <name> <expected-status> <expected-substring|-> ; body on stdin
    local name="$1" want="$2" needle="$3"
    # The one hazard the argument form did not have: a case written without its
    # heredoc reads whatever stdin happens to be, which from a terminal is a hang
    # with no message. Name it as a failure instead -- the fixture body is now
    # invisible in the argument list, so this is the mistake to expect.
    if [[ -t 0 ]]; then
      printf '  FAIL  %s: no fixture heredoc -- the body goes on stdin (<<%s)\n' "$name" "'PLAN'"
      fail=$((fail + 1))
      return
    fi
    cat > "$tmp/PLAN.md"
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

  case_ "a resolving anchor passes" 0 "0 findings" <<'PLAN'
## Parallel development
The band is in `crate/src/kernel/tol.rs#pub fn near_zero`.
PLAN

  case_ "a renamed or deleted item FAILS" 1 "does not contain" <<'PLAN'
## Parallel development
Gone: `crate/src/kernel/tol.rs#fn a_name_that_is_not_in_that_file`.
PLAN

  case_ "a missing file FAILS" 1 "no such file" <<'PLAN'
## Parallel development
Moved: `crate/src/no_such_module.rs#fn whatever`.
PLAN

  case_ "a line number in a live section FAILS" 1 "cites a LINE NUMBER" <<'PLAN'
## Parallel development
Old form: `crate/src/kernel/tol.rs:141`.
PLAN

  case_ "a bare line continuation FAILS" 1 "bare line reference" <<'PLAN'
## Parallel development
And also at `:142`.
PLAN

  # The exemption is the half most likely to be "simplified" away later.
  case_ "the same line number in the session log PASSES" 0 "0 findings" <<'PLAN'
## Session log
**2026-08-05** — it was at `crate/src/kernel/tol.rs:141` that day.
PLAN

  case_ "frozen exemption ends at the next section" 1 "cites a LINE NUMBER" <<'PLAN'
## Session log
Dated: `crate/src/kernel/tol.rs:141`.
## Parallel development
Live: `crate/src/kernel/tol.rs:141`.
PLAN

  # The anchor check is NOT scoped to live sections: an anchor claims something
  # exists now, wherever it is written.
  case_ "a broken anchor in the session log still FAILS" 1 "does not contain" <<'PLAN'
## Session log
**2026-08-05** — `crate/src/kernel/tol.rs#fn a_name_that_is_not_in_that_file`.
PLAN

  # Splitting on the FIRST `#` is what lets an anchor be arbitrary code -- the
  # anchor here opens with a second `#` and carries spaces, quotes and parens.
  #
  # It cites `crate/src/lib.rs` deliberately. This fixture used to name the
  # `cfg_attr` in `camera.rs`, and on 2026-08-07 `0.7b` deleted that attribute --
  # correctly, it was invariant 1's last live violation -- which turned a green
  # selftest red inside an unrelated task's session. That is D24 working, but a
  # fixture is not a citation: its job is to exercise the splitting rule, not to
  # make a claim about the repo, so it should sit on the most stable literal
  # available rather than on whatever the current wave is rewriting. `lib.rs` is
  # the one file with a standing prohibition on edits (SETUP-1).
  case_ "an anchor may contain # and spaces" 0 "0 findings" <<'PLAN'
## Parallel development
The attribute: `crate/src/lib.rs##[cfg(target_arch = "wasm32")]`.
PLAN

  # D12, measured rather than asserted: an opaque id anchor already validates,
  # so a stable-id scheme needs no change here the day someone wants one.
  case_ "an opaque id anchor already validates (reserved GUID form)" 0 "0 findings" <<'PLAN'
## Parallel development
Reserved: `scripts/check_citations.sh#D24`.
PLAN

  # ------------------------------------------------------------------ TOOL-15
  #
  # The forms an agent reaches for the moment a citation covers TWO lines. Every
  # one of these exited 0 before TOOL-15 -- the pattern wanted the closing
  # backtick straight after the digits, and a `,` there ended the match.
  #
  # Each is a FAILING case on purpose. Per TOOL-2's lesson, a pass-only addition
  # would happily accept a matcher that was never wired up: a form is only
  # covered once something proves the gate can still fail on it.

  case_ "a comma-separated line PAIR in a live section FAILS" 1 "cites a LINE NUMBER" <<'PLAN'
## Parallel development
The measured case: `crate/src/camera.rs:21,30`.
PLAN

  case_ "a three-element line LIST FAILS" 1 "cites a LINE NUMBER" <<'PLAN'
## Parallel development
Longer: `crate/src/kernel/tol.rs:141,152,163`.
PLAN

  case_ "a RANGE followed by a single line FAILS" 1 "cites a LINE NUMBER" <<'PLAN'
## Parallel development
Mixed: `crate/src/kernel/tol.rs:141-144,163`.
PLAN

  case_ "a single line followed by a RANGE FAILS" 1 "cites a LINE NUMBER" <<'PLAN'
## Parallel development
Mixed the other way: `src/lib/aurora/state.svelte.ts:26,74-76`.
PLAN

  case_ "a comma-SPACE separated list FAILS" 1 "cites a LINE NUMBER" <<'PLAN'
## Parallel development
Spaced, as prose naturally is: `crate/src/camera.rs:21, 30`.
PLAN

  case_ "a bare line-list continuation FAILS" 1 "bare line reference" <<'PLAN'
## Parallel development
And also at `:36,41`.
PLAN

  # The exemption has to cover the widened form too, or TOOL-15 quietly makes the
  # historical sections rewritable -- which is the one thing D24 refuses.
  case_ "a line LIST in the session log PASSES" 0 "0 findings" <<'PLAN'
## Session log
**2026-08-05** — both attributes sat at `crate/src/camera.rs:21,30` that day.
PLAN

  # D12, and the reason the widening stops where it does: an anchor may contain a
  # colon followed by digits. `EPSG:25832` is a real literal in a real file, so
  # this is measured rather than planted. A pattern widened by matching ":digits"
  # anywhere inside the backticks would score this as a line citation.
  case_ "an anchor containing a colon and digits still validates" 0 "0 findings" <<'PLAN'
## Parallel development
A CRS name: `crate/src/model/georef.rs#EPSG:25832`.
PLAN

  # ------------------------------------------------------------------ TOOL-19
  #
  # The same forms again, WRAPPED. TOOL-15 widened what a citation may look like
  # on one line; every case below spans two, which is what prose does at 80
  # columns whether the author notices or not. All of them exited 0 before this
  # block: the citation was never matched, so it was never counted either, and
  # the anchor total the script prints was silently short.
  #
  # A line citation can only wrap after a comma -- `file.rs:141` contains no
  # whitespace to break at -- which is why TOOL-15's widening is the precondition
  # for this one rather than an unrelated fix.

  case_ "a WRAPPED broken anchor FAILS" 1 "does not contain" <<'PLAN'
## Parallel development
Wrapped by the paragraph: `crate/src/kernel/tol.rs#fn
a_name_that_is_not_in_that_file`.
PLAN

  # The count is half the failure: a wrapped citation was invisible to the
  # `grep -oE` that used to produce this number, so the headline understated the
  # checked surface. Asserting the total is what pins the counter to the matcher.
  case_ "a WRAPPED resolving anchor is matched AND counted" 0 "1 anchored citation(s)" <<'PLAN'
## Parallel development
The band is in `crate/src/kernel/tol.rs#pub
fn near_zero`.
PLAN

  case_ "a WRAPPED comma-pair line citation FAILS" 1 "cites a LINE NUMBER" <<'PLAN'
## Parallel development
The measured case, wrapped where prose wraps: `crate/src/camera.rs:21,
30`.
PLAN

  case_ "a WRAPPED bare line-list continuation FAILS" 1 "bare line reference" <<'PLAN'
## Parallel development
And also at `:36,
41`.
PLAN

  # A reader handed the paragraph's first line, or the line the citation happens
  # to close on, cannot find the citation. The opening line is the only one that
  # locates it, and it is neither of the other two here.
  case_ "the finding names the line the citation OPENS on" 1 "PLAN.md:4" <<'PLAN'
## Parallel development
A paragraph whose first line carries no citation at all, so the
buffer starts two lines above the thing being reported, and then it
cites `crate/src/kernel/tol.rs#fn
a_name_that_is_not_in_that_file` at the end.
PLAN

  # The two limits on the join. Both fixtures would report a broken anchor if the
  # buffer ran on, so each fails loudly rather than silently if the join widens:
  # a paragraph that could cross a heading would make the frozen/live boundary
  # undecidable, and that boundary is the whole of D24's historical exemption.
  case_ "a citation may not span a BLANK LINE" 0 "0 anchored citation(s)" <<'PLAN'
## Parallel development
Opens here: `crate/src/kernel/tol.rs#fn

a_name_that_is_not_in_that_file`.
PLAN

  case_ "a citation may not span a ## HEADING" 0 "0 anchored citation(s)" <<'PLAN'
## Session log
**2026-08-05** — opens here: `crate/src/kernel/tol.rs#fn
## Parallel development
a_name_that_is_not_in_that_file` closes here.
PLAN

  # The exemption has to survive the join too, for TOOL-15's reason: a widening
  # that quietly makes the historical sections rewritable is the one thing D24
  # refuses.
  case_ "a WRAPPED line citation in the session log PASSES" 0 "0 findings" <<'PLAN'
## Session log
**2026-08-05** — both attributes sat at `crate/src/camera.rs:21,
30` that day.
PLAN

  # ------------------------------------------------------------------ D71
  #
  # The briefs: a PLAN.d/ directory BESIDE the plan file is scanned with the
  # same grammar. Every case above ran without one, which is itself the
  # assertion that the single-file behaviour survives; these four prove the
  # fragment half can fail, per TOOL-2's pass-only lesson.

  mkdir -p "$tmp/PLAN.d"

  # The fragment bodies arrive by quoted heredoc for the same SC2016 reason as
  # the case_ bodies themselves (see the block comment above case_).
  cat > "$tmp/PLAN.d/T-1.md" <<'FRAG'
### T-1 — a brief
Gone: `crate/src/kernel/tol.rs#fn a_name_that_is_not_in_that_file`.
FRAG
  case_ "a broken anchor in a PLAN.d brief FAILS, named by its own path" 1 "PLAN.d/T-1.md:2" <<'PLAN'
## Parallel development
Prose with no citation at all.
PLAN

  cat > "$tmp/PLAN.d/T-1.md" <<'FRAG'
### T-1 — a brief
Old form: `crate/src/kernel/tol.rs:141`.
FRAG
  case_ "a line number in a brief FAILS -- briefs are live prose (D71)" 1 "cites a LINE NUMBER" <<'PLAN'
## Parallel development
Prose with no citation at all.
PLAN

  # The frozen state must RESET at the file boundary, or a plan ending inside
  # `## Session log` would exempt whichever brief sorts first.
  case_ "the frozen exemption does not leak into a following brief" 1 "cites a LINE NUMBER" <<'PLAN'
## Session log
**2026-08-05** — dated: `crate/src/camera.rs:21`.
PLAN

  cat > "$tmp/PLAN.d/T-1.md" <<'FRAG'
### T-1 — a brief
The band is in `crate/src/kernel/tol.rs#pub fn near_zero`.
FRAG
  case_ "a resolving anchor in a brief is matched AND counted with the plan's" 0 "2 anchored citation(s)" <<'PLAN'
## Parallel development
The band is in `crate/src/kernel/tol.rs#pub fn near_zero`.
PLAN

  rm -rf "$tmp/PLAN.d"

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

# The per-task briefs (D71, Stage A4): every PLAN.d/*.md BESIDE the plan file
# is scanned with the same grammar, README included -- an anchor claims
# something exists now, wherever it is written. Derived from the plan's own
# directory rather than from $ROOT so the selftest's fixtures exercise the
# multi-file path by writing a PLAN.d/ next to their fixture plan, and a
# fixture without one keeps the old single-file behaviour. Sorted bytewise so
# findings arrive in a stable order on every platform.
PLAN_DIR="$(cd "$(dirname "$PLAN")" && pwd)"
SCAN_FILES=("$PLAN")
while IFS= read -r f; do
  [[ -n "$f" ]] || continue
  SCAN_FILES+=("$f")
done < <(
  if [[ -d "$PLAN_DIR/PLAN.d" ]]; then
    for f in "$PLAN_DIR/PLAN.d"/*.md; do
      [[ -e "$f" ]] || continue
      printf '%s\n' "$f"
    done | LC_ALL=C sort
  fi
)

# Sections whose citations are frozen history. Matched as a PREFIX of the `## `
# heading, so an entry names the stable head of a heading and survives one that
# later grows a date or a parenthetical.
FROZEN_SECTIONS=(
  "## Session log"
  "## Decision log"
  "## Goal"
)

# Joined with `|` rather than newlines: `awk -v` cannot carry a literal newline,
# and a heading may contain spaces and `:` ("## Baseline: what exists today" did,
# until D32 moved it out), so neither is usable as a separator.
frozen_list="$(printf '%s|' "${FROZEN_SECTIONS[@]}")"

# ----------------------------------------------------------------- the forms
#
# The citation grammar is written ONCE, here, and shared by the awk pass and the
# counter below. It used to be spelled out three times in awk and a fourth in the
# `grep -oE` that counts anchors; TOOL-15 widened the line form and found the
# copies had to be kept in step by hand, which is the drift that let the comma
# form survive in the first place.
#
# No backslashes: these travel through `awk -v`, which interprets escape
# sequences and turns an unknown `\.` into a plain `.` (with a warning on gawk).
# `[.]` says the same thing and survives the trip.
CITE_FILE='[A-Za-z0-9_./-]+[.](rs|ts|svelte|toml|tsv|yml|yaml|wgsl|sh|md|json)'
CITE_SPAN='[0-9]+(-[0-9]+)?'                  # NNN or NNN-NNN
CITE_LINES="${CITE_SPAN}(, ?${CITE_SPAN})*"   # one spec, or a comma-separated list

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
# The pass also COUNTS anchors and reports the total on an `ANCHORS n` line, which
# is why it is a `scan` rather than a `findings`: the count used to come from a
# separate `grep -oE` carrying its own copy of the citation grammar, and a
# per-line grep cannot see a wrapped citation any more than a per-line awk could
# (TOOL-19). Two matchers over one grammar is the drift TOOL-15 already paid for
# once, so there is now one.
scan="$(
  awk -v frozen="$frozen_list" -v root="$ROOT" -v plandir="$PLAN_DIR/" \
      -v file_re="$CITE_FILE" -v lines_re="$CITE_LINES" '
    BEGIN {
      n = split(frozen, f, "|")
      for (i = 1; i <= n; i++) if (f[i] != "") frozen_pfx[++nf] = f[i]
      live = 1
      PFX = "PLAN.md"

      # `path#anchor` -- the anchor runs to the closing backtick and may contain
      # anything except one, including `#`, `:`, spaces and parentheses.
      ANCHOR_RE = "`" file_re "#[^`]+`"
      # `path:lines` and its bare continuation. Both start at a literal backtick,
      # which is what keeps a colon INSIDE an anchor from matching either.
      FILELINE_RE = "`" file_re ":" lines_re "`"
      BARELINE_RE = "`:" lines_re "`"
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

    # ------------------------------------------------------- the joined paragraph
    #
    # Lines accumulate into `buf`, joined with a single space, until a blank line
    # or a heading closes it. One space is what a newline MEANS in markdown prose,
    # so a citation wrapped after `fn` rejoins as the literal that is in the file.
    # Leading and trailing whitespace goes, or an indented continuation (every
    # nested list item in PLAN.md) would rejoin with a run of spaces the file
    # never contains.
    #
    # `seg_at[i]` is where physical line `seg_line[i]` starts inside `buf`, which
    # is the whole reason the buffer is not just a string: a finding must name the
    # line the citation OPENS on, and after a join that is neither the first line
    # of the paragraph nor the line the match ends on.
    function buf_add(   t) {
      t = $0
      sub(/^[ \t]+/, "", t)
      sub(/[ \t]+$/, "", t)
      if (nseg == 0) { buf = t; nseg = 1; seg_at[1] = 1; seg_line[1] = FNR; return }
      nseg++
      seg_at[nseg] = length(buf) + 2   # +1 for the joining space, +1 for the next char
      seg_line[nseg] = FNR
      buf = buf " " t
    }

    function buf_line(pos,   i, ans) {
      ans = seg_line[1]
      for (i = 2; i <= nseg; i++) {
        if (seg_at[i] > pos) break
        ans = seg_line[i]
      }
      return ans
    }

    function buf_flush() {
      if (nseg > 0) {
        scan_anchors(buf)
        # A dated entry keeps the line numbers it was written with. `live` is read
        # HERE, and a heading flushes before it reassigns it, so every line in a
        # paragraph is judged by the section it was actually written in.
        if (live) scan_line_citations(buf)
      }
      buf = ""
      nseg = 0
    }

    # Citation FORMS are recognised in these two functions and nowhere else, so a
    # widened form reaches every caller at once. The finding prefix is `PFX`
    # rather than a hardcoded `PLAN.md:%d`, which is the seam IDEA-80 attaches to
    # -- ideas.tsv rows cite code and nothing checks them, and that pass needs a
    # different prefix and no new regex. It needs no join either: a TSV row is one
    # physical line, so it simply arrives as a one-segment buffer.
    #
    # `eaten` is the count of buffer characters already consumed, so `RSTART`
    # (which is relative to the shrinking remainder) can be turned back into an
    # absolute position and handed to `buf_line`.
    function scan_anchors(text,   rest, eaten, cit, h, path, anchor, ok, where) {
      rest = text
      eaten = 0
      while (match(rest, ANCHOR_RE)) {
        cit = substr(rest, RSTART + 1, RLENGTH - 2)
        where = PFX ":" buf_line(eaten + RSTART)
        eaten += RSTART + RLENGTH - 1
        rest = substr(rest, RSTART + RLENGTH)
        n_anchors++
        h = index(cit, "#")
        path = substr(cit, 1, h - 1)
        anchor = substr(cit, h + 1)
        ok = anchor_ok(path, anchor)
        if (ok == -1)
          printf "FINDING  anchor   %s: no such file `%s` (cited as `%s#%s`)\n", where, path, path, anchor
        else if (ok == 0)
          printf "FINDING  anchor   %s: `%s` does not contain \"%s\" -- the item moved, was renamed or was deleted\n", where, path, anchor
      }
    }

    function scan_line_citations(text,   rest, eaten, cit, where) {
      rest = text
      eaten = 0
      while (match(rest, FILELINE_RE)) {
        cit = substr(rest, RSTART + 1, RLENGTH - 2)
        where = PFX ":" buf_line(eaten + RSTART)
        eaten += RSTART + RLENGTH - 1
        rest = substr(rest, RSTART + RLENGTH)
        printf "FINDING  frozen   %s: `%s` cites a LINE NUMBER in a live section; cite `file#anchor` instead (D24)\n", where, cit
      }

      # A bare `:123` continuation inherits nothing a checker can verify. Scanned
      # from the start of the paragraph again, not from what the loop above left:
      # the two forms overlap only in malformed text, and re-scanning means a
      # half-open citation cannot swallow the next real one.
      rest = text
      eaten = 0
      while (match(rest, BARELINE_RE)) {
        cit = substr(rest, RSTART + 1, RLENGTH - 2)
        where = PFX ":" buf_line(eaten + RSTART)
        eaten += RSTART + RLENGTH - 1
        rest = substr(rest, RSTART + RLENGTH)
        printf "FINDING  frozen   %s: `%s` is a bare line reference; name the file and an anchor (D24)\n", where, cit
      }
    }

    # A file boundary closes the last paragraph of the PREVIOUS file -- under
    # that file own prefix and frozen state, which is why the flush runs
    # before either is reset -- and every file opens live: the frozen
    # sections are `## ` headings of PLAN.md, and a brief fragment is live
    # prose throughout (D71). The prefix is the path relative to the
    # directory holding the plan, so a finding names `PLAN.md` or
    # `PLAN.d/<id>.md` and a /tmp fixture keeps the same relative shape.
    FNR == 1 {
      buf_flush()
      live = 1
      PFX = FILENAME
      if (index(PFX, plandir) == 1) PFX = substr(PFX, length(plandir) + 1)
      else sub(/.*\//, "", PFX)
    }

    # A `## ` heading closes the paragraph BEFORE it moves the frozen/live
    # boundary, and is then scanned alone: a heading is not prose and does not
    # wrap, but it can carry a citation.
    /^## / { buf_flush(); live = is_frozen($0) ? 0 : 1; buf_add(); buf_flush(); next }

    # Any other heading breaks the paragraph without touching `live` -- a `### `
    # inside `## Session log` must not un-freeze the rest of the section.
    /^#+ /     { buf_flush(); buf_add(); buf_flush(); next }
    /^[ \t]*$/ { buf_flush(); next }

    { buf_add() }

    END {
      buf_flush()
      printf "ANCHORS %d\n", n_anchors
    }
  ' "${SCAN_FILES[@]}"
)"

# `|| true` is load-bearing: grep exits 1 when a document has no findings at all
# -- the healthy case -- and under `set -o pipefail` that aborted the whole script
# *before* the report below was printed, so a clean run died silently. The
# selftest caught it; nothing else would have.
anchors="$(printf '%s\n' "$scan" | awk '$1 == "ANCHORS" { print $2 }')"
findings="$(printf '%s\n' "$scan" | grep '^FINDING' || true)"

if [[ -n "$findings" ]]; then
  printf '%s\n' "$findings"
  count="$(printf '%s\n' "$findings" | grep -c FINDING || true)"
  echo
  echo "citation check: $anchors anchored citation(s), $count finding(s)"
  echo
  echo "Fix the CITATION, not the checker:" >&2
  echo "  anchor   the item moved or was renamed. Find where it lives now and" >&2
  echo "           update the anchor -- that is the whole point of the form: a" >&2
  echo "           rename is a semantic change and should fail loudly. A citation" >&2
  echo "           that WRAPS is rejoined with one space before matching, so the" >&2
  echo "           line named is the one it OPENS on, and an anchor must be a" >&2
  echo "           literal that sits on a single line of the cited file." >&2
  echo "  frozen   a live section may not cite a line number, and a comma-separated" >&2
  echo "           LIST of them is the same finding. Cite the enclosing item" >&2
  echo "           (\`file.rs#fn thing\`), or the file alone when the target is a" >&2
  echo "           module header with nothing to name. Two locations want two" >&2
  echo "           anchors, not one citation carrying two line numbers." >&2
  exit 1
fi

echo "citation check: $anchors anchored citation(s), 0 findings"
echo "OK: every anchor resolves, and no live section cites a line number."
