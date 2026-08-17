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
# Both legs honour ONE per-paragraph escape in plan prose (TOOL-346): a
# paragraph carrying the literal `cite:unchecked` is skipped by BOTH the anchor
# scan and the frozen scan, and counted as `marked`. This is the same marker
# the comment half (below) has honoured since TOOL-92, at the same paragraph
# scope, and it exists for prose ABOUT citations: a brief quoting a since-
# repaired broken anchor as evidence (TOOL-359's basename form, quoted in
# PLAN.d/TOOL-346.md), or a freeze-not-delete history move keeping a line
# number as written (PLAN.d/history-parallel-dev.md's D9 narrative). Without
# it the prescribed evidence form -- "name the broken citation" -- is byte-
# identical to a live finding, and the only escapes are never quoting the
# defect (which blinds exactly the briefs that document it) or doctoring the
# quote (which falsifies the record). The anchor leg stays tree-global: a
# broken anchor in `## Session log` still FAILS, marker or not is the only
# change -- a marked paragraph is skipped, an unmarked one is not.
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
# What is deliberately NOT checked IN THE PLAN FILES: a bare filename in prose
# (`renderer.rs` with no anchor). It carries no location claim, so it cannot rot
# except by a rename, and checking every backticked filename would flag
# `pkg/*.d.ts`, an external crate's path and every hypothetical file a design
# section discusses. A citation that wants to be checked carries an anchor.
#
# SESSIONS.d/ is NOT scanned at all: the scan set is PLAN.md and PLAN.d/*.md
# (D71). A session fragment is a dated record of one run, frozen the moment it
# is written, so it already lives under D24's historical exemption in spirit;
# adding it to the glob is a decision for the row that wants it, not this one.
#
# ---------------------------------------------------------------------------
# Source comments are scanned too (TOOL-92), by a different rule
# ---------------------------------------------------------------------------
#
# The plan files were the whole input set until TOOL-92, and the gap cost a
# whole session: `TOOL-64` deleted `crate/src/wasm_api.rs`, and 38 doc comments
# across 17 files went on naming it for days until a human noticed (TOOL-89
# swept them; archived IDEA-113 was the same class a week earlier). A doc
# comment cannot fail a build, so nothing else can see this. (cite:unchecked --
# this paragraph names the deleted file on purpose; that is the finding it is
# describing.)
#
# So every `///`, `//!` and `//` comment under `crate/src`, `crate-wasm/src`,
# `crate/tests` and `scripts/` (there `#` comments, and only ones that start
# their line) is scanned with the same paragraph join and the same citation
# grammar. Three deliberate differences from the plan half, each measured
# against the tree rather than assumed:
#
#   1. A BARE path IS checked in a comment. This is the opposite of the plan
#      rule directly above, and it has to be: all 38 sites TOOL-89 repaired
#      were bare (`wasm_api.rs` -- cite:unchecked, naming the dead file is the
#      point), so an anchor-only scan would have caught exactly none of them.
#      In a comment two lines from the code it describes, a backticked path IS
#      the location claim -- there is no design prose around it discussing
#      files that might exist one day.
#
#   2. Resolution is BY NAME, not by path. A comment names a file the way its
#      author holds it in mind -- `wasm_api/mirrors.rs`, `tests/shaders.rs`,
#      `uniforms.rs` -- and only 158 of the 665 comment citations in the tree
#      are root-relative (measured 2026-08-11). Requiring a resolvable
#      root-relative path would therefore flag the repo's entire prose style,
#      including every citation TOOL-89 had just WRITTEN. A citation passes
#      when some file in the repo carries that basename, and an anchored one
#      passes when the anchor appears in one of the files carrying it. What
#      that catches is a name that exists NOWHERE -- a deletion or a rename,
#      which is the whole of the observed rot. What it lets through is a stale
#      directory prefix on a file that moved: `crate/tests/shaders.rs` for
#      `crate-wasm/tests/shaders.rs` (8 sites since SETUP-3). That is a
#      navigable staleness -- the reader finds the file by name in one keypress
#      -- and pricing it as a finding would have meant either editing eight
#      files this row does not own or shipping the gate red.
#
#   3. The `frozen` (`file:line`) half does NOT run over source. A line number
#      in a comment two lines from the code it names is a different question
#      from a line number in a 4,000-line plan file, and D24's argument was
#      about the plan file.
#
# Two escapes, because a comment may legitimately name a path that does not
# resolve, and this row may not edit source to keep itself green:
#
#   marker   a comment paragraph carrying the literal `cite:unchecked` has its
#            paths skipped. That is for prose ABOUT files: a past-tense
#            sentence recording a deletion (the record of the deletion is the
#            point -- do not delete it to please a checker), or an illustration
#            naming a file that never existed. It is paragraph-scoped and
#            greppable, so a reviewer sees what was silenced and where.
#   waiver   COMMENT_WAIVERS below, keyed by citing file and cited path with a
#            reason on every row. TOOL-92 owns `scripts/check_citations.sh`
#            alone, so the nine sites (seven rows) that already existed when
#            the scan was written could not be given a marker by the row that
#            found them -- five rows are prose about a deletion or an
#            illustration, and two named real rot in comments TOOL-92 could
#            not edit. TOOL-95 owned those two files, fixed both comments and
#            deleted their rows, which is the mechanism working: five rows
#            remain, and the shrink came from a fix, not from a re-classing.
#            A waiver is transitional by construction: the durable form is the
#            marker (or a fix), and a waiver matching nothing is reported as
#            stale on every run so the list cannot quietly outlive its sites.
#
# Skipped by rule, needing neither: a path under a git-ignored directory
# (`pkg/aurora.d.ts` is wasm-pack output -- generated, so no checkout has to
# contain it), and a token whose basename opens with `.` (`` `.d.ts` `` is an
# extension being discussed, not a file).
#
# The scan runs only where all four roots exist. `scripts/task_selftest.sh`
# copies THIS script into a sandbox holding `crate/src` and `scripts` and
# nothing else, and a partial tree cannot resolve citations into the half that
# is missing. Measured with the roots faked into that sandbox: 16 findings, all
# of them THIS header describing the real repo, reddening a fixture `done` that
# was testing something else entirely. The skip prints the root it missed
# rather than passing silently.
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
# first person to document the form, so it is written down here. This very
# paragraph is the first thing TOOL-92's comment scan found in its own header,
# and it is marked rather than reworded: cite:unchecked -- the example has to
# keep looking like the mistake it warns about.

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
  # It cites a `lib.rs` deliberately. This fixture used to name the `cfg_attr`
  # in `camera.rs`, and on 2026-08-07 `0.7b` deleted that attribute --
  # correctly, it was invariant 1's last live violation -- which turned a green
  # selftest red inside an unrelated task's session. That is D24 working, but a
  # fixture is not a citation: its job is to exercise the splitting rule, not to
  # make a claim about the repo, so it should sit on the most stable literal
  # available rather than on whatever the current wave is rewriting. A `lib.rs`
  # is the one file with a standing prohibition on edits (SETUP-1).
  #
  # It named `crate/src/lib.rs` until 2026-08-11, and by then it was RED: SETUP-3
  # split the crate, and every `#[cfg(target_arch = "wasm32")]` moved with the
  # boundary modules to `crate-wasm/src/lib.rs`. The selftest is a separate CI
  # step from the check itself, which is how a red fixture survived a green gate
  # -- and `done` runs the check but not the selftest, so nobody's completion
  # ever mentioned it. Fixed here by TOOL-92 because the file was open; the
  # lesson for the next author of a fixture is the one above, one layer down:
  # "most stable literal available" is a claim with a shelf life too.
  case_ "an anchor may contain # and spaces" 0 "0 findings" <<'PLAN'
## Parallel development
The attribute: `crate-wasm/src/lib.rs##[cfg(target_arch = "wasm32")]`.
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

  # --------------------------------------------------------------- TOOL-346
  #
  # The plan-prose escape: a paragraph carrying `cite:unchecked` is skipped by
  # BOTH plan legs, at paragraph scope, counted as plan-marked. The cases are
  # the two measured instances from the row's own brief: an anchor quoted as
  # evidence (TOOL-359's basename form, which no file carries) and a line
  # number kept as written by a history move. Per TOOL-2, each marked case is
  # paired with its unmarked twin so the gate proves it can still fail.

  case_ "a QUOTED broken anchor marked cite:unchecked PASSES, and is counted" 0 "1 plan-marked" <<'PLAN'
## Parallel development
The broken form was `draw.rs#fn outline` (cite:unchecked -- quoted as evidence
of the defect class; no file carries that basename).
PLAN

  case_ "the same quote UNMARKED still FAILS" 1 "no such file" <<'PLAN'
## Parallel development
The broken form was `draw.rs#fn outline`, quoted as evidence.
PLAN

  case_ "a kept-as-written line number marked cite:unchecked PASSES" 0 "1 plan-marked" <<'PLAN'
## Parallel development
It retires the tolerance at `primitives.rs:103` (cite:unchecked -- a line
number kept as written in 2026-08; the file it numbered is gone).
PLAN

  case_ "the same line number UNMARKED still FAILS" 1 "cites a LINE NUMBER" <<'PLAN'
## Parallel development
It retires the tolerance at `primitives.rs:103`, kept as written.
PLAN

  # Paragraph scope, exactly as the comment leg's: the marker is an argument
  # about ONE piece of prose, and the next paragraph stands on its own.
  case_ "the plan marker does not leak into the next paragraph" 1 "no such file" <<'PLAN'
## Parallel development
Marked: `draw.rs#fn outline` (cite:unchecked -- the quote above).

Unmarked: `draw.rs#fn outline` again, with no escape.
PLAN

  # In a frozen section a line number needs no marker (D24), but a BROKEN
  # ANCHOR there is still a finding unmarked -- the marker is the escape, and
  # the anchor leg's tree-global scope is unchanged otherwise.
  case_ "a marked broken anchor in the session log PASSES" 0 "1 plan-marked" <<'PLAN'
## Session log
**2026-08-16** — `draw.rs#fn outline` was the broken form (cite:unchecked).
PLAN

  case_ "a frozen-section line number stays exempt WITHOUT the marker" 0 "0 plan-marked" <<'PLAN'
## Session log
**2026-08-05** — it was at `crate/src/kernel/tol.rs:141` that day.
PLAN

  # ----------------------------------------------------------------- TOOL-92
  #
  # The source-comment scan. Every case above ran with no source roots beside
  # the fixture plan, which is itself the assertion that the partial-tree skip
  # leaves the plan half exactly as it was; these build the four roots and put
  # one file in them.
  #
  # All of them exited 0 before this block, measured 2026-08-11 against
  # `git show HEAD:scripts/check_citations.sh`: comments were not read at all,
  # so a dead file name in a doc comment was not a finding, was not counted,
  # and was not mentioned in the report.
  #
  # Citations here resolve against the REAL repo (the `root`/`plandir` split
  # the main pass documents), so a fixture comment cites a real file when it
  # means to pass and an invented one when it means to fail. `nowhere_xyz.rs`
  # is that invented name throughout: short, and no plausible future file
  # collides with it. (cite:unchecked -- naming it here is the whole point, and
  # this paragraph is a comment in a scanned file like any other.)
  mk_src() { mkdir -p "$tmp/crate/src" "$tmp/crate-wasm/src" "$tmp/crate/tests" "$tmp/scripts"; }
  rm_src() { rm -rf "$tmp/crate" "$tmp/crate-wasm" "$tmp/scripts"; }
  # The fixture sources arrive by quoted heredoc for the SC2016 reason the
  # block above `case_` gives, and are written by a function so a case reads as
  # one thought rather than three.
  put_src() { mkdir -p "$(dirname "$tmp/$1")" && cat > "$tmp/$1"; }
  # A SHELL fixture body cannot be a plain heredoc, and the reason is the check
  # itself: its lines open with `#`, this file is a `scripts/*.sh` the scan
  # reads, and so a fixture line meant to be a broken citation in
  # `$tmp/scripts/fixture.sh` is ALSO a broken citation in
  # `scripts/check_citations.sh` -- a real finding at the exact site trying to
  # prove findings happen, on the file that defines them. The two cannot be
  # told apart by any rule (a heredoc body is arbitrary text), and the marker
  # is no use either: it would land in the fixture too and silence the case it
  # is meant to fail. So the body carries a `|` prefix here and loses it on the
  # way out: data on this side of the heredoc, a comment on the other.
  put_shsrc() { mkdir -p "$(dirname "$tmp/$1")" && sed 's/^|//' > "$tmp/$1"; }

  rm_src
  case_ "with no source roots the source half says so, and checks nothing" 0 "NOT scanned" <<'PLAN'
## Parallel development
Prose with no citation at all.
PLAN

  mk_src
  put_src crate/src/fixture.rs <<'SRC'
//! A fixture module.
//!
//! It is in `nowhere_xyz.rs`, which does not exist.
SRC
  case_ "a dead file name in a doc comment FAILS" 1 "no file named" <<'PLAN'
## Parallel development
Prose with no citation at all.
PLAN

  case_ "...and the finding names the citing file and its line" 1 "crate/src/fixture.rs:3" <<'PLAN'
## Parallel development
Prose with no citation at all.
PLAN

  # The counted, passing surface: a name that exists somewhere is enough, which
  # is the by-name rule the header argues for.
  put_src crate/src/fixture.rs <<'SRC'
/// The tolerance band lives in `tol.rs`, wherever that file happens to sit.
pub fn f() {}
SRC
  case_ "a comment naming a real file BY NAME passes, and is counted" 0 "1 source comment citation(s)" <<'PLAN'
## Parallel development
Prose with no citation at all.
PLAN

  put_src crate/src/fixture.rs <<'SRC'
/// Mirrored in `wasm_api/mirrors.rs` for the JS boundary.
pub fn f() {}
SRC
  case_ "a partial path resolves by suffix -- the form the tree actually uses" 0 "0 findings" <<'PLAN'
## Parallel development
Prose with no citation at all.
PLAN

  put_src crate/src/fixture.rs <<'SRC'
/// Renamed away: `tol.rs#fn a_name_that_is_not_in_that_file`.
pub fn f() {}
SRC
  case_ "a broken ANCHOR in a doc comment FAILS" 1 "contains" <<'PLAN'
## Parallel development
Prose with no citation at all.
PLAN

  # Doc comments wrap at 80 columns exactly as prose does (TOOL-19), and the
  # finding names the line the citation OPENS on -- neither the paragraph's
  # first line nor the line it closes on.
  put_src crate/src/fixture.rs <<'SRC'
//! A paragraph whose first line carries no citation at all, so the
//! buffer starts a line above the thing being reported, and then it
//! cites `tol.rs#fn
//! a_name_that_is_not_in_that_file` at the end.
pub fn f() {}
SRC
  case_ "a WRAPPED comment citation is rejoined, and named by its opening line" 1 "crate/src/fixture.rs:3" <<'PLAN'
## Parallel development
Prose with no citation at all.
PLAN

  # The limit on the join, and the one that matters here rather than in prose:
  # code between two comment lines is not whitespace, and a paragraph that ran
  # through it would rejoin two unrelated sentences into a citation neither
  # author wrote.
  put_src crate/src/fixture.rs <<'SRC'
/// Opens here: `tol.rs#fn
pub fn f() {}
/// a_name_that_is_not_in_that_file` closes here.
SRC
  case_ "a comment paragraph may not span a line of CODE" 0 "0 findings" <<'PLAN'
## Parallel development
Prose with no citation at all.
PLAN

  put_src crate/src/fixture.rs <<'SRC'
//! It used to be `nowhere_xyz.rs` (cite:unchecked -- the record of a deletion).
SRC
  case_ "the cite:unchecked marker silences its paragraph, and is counted" 0 "1 marked" <<'PLAN'
## Parallel development
Prose with no citation at all.
PLAN

  # Paragraph-scoped, not file-scoped: a marker is an argument about one piece
  # of prose, and a file-wide one would silence every comment written after it.
  put_src crate/src/fixture.rs <<'SRC'
//! It used to be `nowhere_xyz.rs` (cite:unchecked -- the record of a deletion).

/// This one is a plain mistake: `nowhere_xyz.rs`.
pub fn f() {}
SRC
  case_ "the marker does not leak into the next comment paragraph" 1 "no file named" <<'PLAN'
## Parallel development
Prose with no citation at all.
PLAN

  # Shell comments are prose too -- `scripts/task.sh` carries 268 citations --
  # but only where the comment opens the line. Both halves are asserted: the
  # scanned one and the deliberately unscanned one.
  #
  # The Rust fixture goes FIRST: every case above left one behind, and a case
  # asserting that something is NOT scanned passes for the wrong reason -- or
  # fails for one -- while another file in the tree still carries a finding.
  # Measured: this case reported the leftover `crate/src/fixture.rs` on its
  # first run. (cite:unchecked -- fixture paths, invented by the line above.)
  rm -f "$tmp/crate/src/fixture.rs"
  put_shsrc scripts/fixture.sh <<'SRC'
|# Gone: `nowhere_xyz.rs`.
|echo hi
SRC
  case_ "a shell comment that OPENS its line is scanned" 1 "no file named" <<'PLAN'
## Parallel development
Prose with no citation at all.
PLAN

  put_shsrc scripts/fixture.sh <<'SRC'
|echo hi   # trailing prose about `nowhere_xyz.rs`, deliberately not scanned
SRC
  case_ "a TRAILING shell comment is not scanned (the documented conservatism)" 0 "0 findings" <<'PLAN'
## Parallel development
Prose with no citation at all.
PLAN

  rm -f "$tmp/scripts/fixture.sh"

  # A `://` does not open a comment. Without this, a URL in a string literal
  # turns the rest of a line of code into prose.
  put_src crate/src/fixture.rs <<'SRC'
pub const U: &str = "https://example.invalid/x`nowhere_xyz.rs`";
SRC
  case_ "a :// inside a string does not open a comment" 0 "0 findings" <<'PLAN'
## Parallel development
Prose with no citation at all.
PLAN

  # D24's frozen half stays out of source: a line number two lines from the
  # code it names is a different question from one in a 4,000-line plan file.
  put_src crate/src/fixture.rs <<'SRC'
/// The band is at `crate/src/kernel/tol.rs:141`, which is fine in a comment.
pub fn f() {}
SRC
  case_ "a line number in a comment is NOT a finding" 0 "0 findings" <<'PLAN'
## Parallel development
Prose with no citation at all.
PLAN

  # The two by-rule skips, each asserted through the counter so a rule that
  # stops firing is visible rather than merely harmless.
  put_src crate/src/fixture.rs <<'SRC'
/// The generated `pkg/aurora.d.ts` lists every export.
pub fn f() {}
SRC
  case_ "a path under a git-ignored directory is skipped as generated" 0 "1 generated" <<'PLAN'
## Parallel development
Prose with no citation at all.
PLAN

  put_src crate/src/fixture.rs <<'SRC'
/// svelte-check reads the generated `.d.ts` files, an extension not a file.
pub fn f() {}
SRC
  case_ "a bare extension is not a path" 0 "1 bare extension" <<'PLAN'
## Parallel development
Prose with no citation at all.
PLAN

  # The partial tree again, from the other side: a root that disappears takes
  # the whole scan with it, loudly. This is the selftest-sandbox shape, and the
  # case exists so a future author who deletes the guard sees which behaviour
  # they are trading away.
  put_src crate/src/fixture.rs <<'SRC'
//! Gone: `nowhere_xyz.rs`.
SRC
  rm -rf "$tmp/crate/tests"
  case_ "one missing root skips the scan rather than half-checking it" 0 "NOT scanned" <<'PLAN'
## Parallel development
Prose with no citation at all.
PLAN

  rm_src

  echo
  echo "check_citations selftest: $pass passed, $fail failed"
  [[ "$fail" -eq 0 ]] || exit 1
  exit 0
fi

# --only-frozen <brief> (TOOL-299): the per-brief, fill-time form. Scans ONE
# file for the `frozen` (line-number) class ONLY, and answers just its count
# on stdout -- no report, no advice block, no PLAN.d glob, no source-comment
# half, exit 2 on a hard error. This is the hook the at-filing/done/commit
# gates in scripts/task.sh run against the brief THEY are writing, so a
# pre-existing finding in a NEIGHBOURING brief no live claim owns can never
# hold a new row hostage (the exact refusal confusion that made four
# outbreaks cost a session each). The full run still scans everything.
ONLY_FROZEN=""
if [[ "${1:-}" == "--only-frozen" ]]; then
  ONLY_FROZEN="${2:-}"
  [[ -n "$ONLY_FROZEN" && -f "$ONLY_FROZEN" ]] || {
    echo "error: --only-frozen wants a brief file that exists" >&2
    exit 2
  }
fi

PLAN="${1:-$ROOT/PLAN.md}"
[[ -n "$ONLY_FROZEN" ]] && PLAN="$ONLY_FROZEN"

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
if [[ -z "$ONLY_FROZEN" ]]; then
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
fi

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

# ------------------------------------------------- source comments (TOOL-92)
#
# The roots, and the marker that opts a paragraph out. `SRC_MARKER` is read by
# BOTH halves of the awk pass below since TOOL-346: the comment half has
# honoured it since TOOL-92, and the plan half honours it in PLAN.md/PLAN.d
# prose for the evidence-quote and history-move cases the header names.
SRC_ROOTS=(crate/src crate-wasm/src crate/tests scripts)
SRC_MARKER='cite:unchecked'

# Transitional waivers: `citing file|cited path|why`. See the header -- these
# are the sites that already existed when the scan was written, in files
# TOOL-92 does not own and therefore could not mark. A waiver matching nothing
# is reported as stale, so removing the last site retires its row here too.
COMMENT_WAIVERS=(
  "crate-wasm/src/wasm_api/mod.rs|crate/src/wasm_api.rs|history: names the 4,700-line file TOOL-64 split, in the sentence that records the split"
  "crate/tests/registry_reachability.rs|wasm_api.rs|history: three past-tense mentions of the same file, kept deliberately by TOOL-89"
  "crate/tests/purity.rs|x.rs|illustration: x.rs and x/ are the two shapes module_files picks between, not files"
  "scripts/task.sh|crate/src/kernel/ops_test.rs|illustration: a sibling path the token rule must NOT match, hypothetical on purpose"
  "scripts/task.sh|ops.rs|illustration: the other hypothetical sibling in that same sentence"
)

# Directories git ignores, read from the repo's own .gitignore rather than
# hardcoded: a path under one of them names a build artifact (`pkg/aurora.d.ts`
# is wasm-pack output), which a checkout is not required to contain. Only
# directory entries are taken, and a leading `/` is dropped so the prefix
# matches a citation written repo-relative.
GENERATED_DIRS=""
if [[ -f "$ROOT/.gitignore" ]]; then
  GENERATED_DIRS="$(sed -n 's|^/\{0,1\}\([^#!][^ ]*/\)$|\1|p' "$ROOT/.gitignore")"
fi

# Every file in the repo, for the by-name resolution the header describes.
# `git ls-files` is the precise answer (it is the .gitignore-aware one) and the
# fast one; the `find` fallback is for a checkout that is not a git work tree
# at all, where the prune list stands in for .gitignore.
#
# `--others --exclude-standard` is not decoration: the gate runs at `done`,
# BEFORE the finishing commit, so a file the session has just created is
# untracked at exactly the moment its new neighbours cite it. Indexing only
# `--cached` would call that file missing and refuse the completion that is
# about to add it -- a checker red on correct work, which is worse than the rot
# it is looking for. Ignored files stay out, so `pkg/` does not creep back in
# through this door.
CITE_INDEX="$(git -C "$ROOT" ls-files --cached --others --exclude-standard 2>/dev/null || true)"
if [[ -z "$CITE_INDEX" ]]; then
  CITE_INDEX="$(cd "$ROOT" && find . \
    \( -name .git -o -name target -o -name node_modules -o -name pkg \
       -o -name dist -o -name .vite \) -prune -o -type f -print |
    sed 's|^[.]/||' | LC_ALL=C sort)"
fi

# The scan set, and the partial-tree skip (see the header). Derived from the
# plan's directory for the same reason PLAN.d is: a fixture builds these roots
# beside its fixture plan and exercises the real code path, while a tree
# missing any of them -- the selftest sandbox, a docs export -- is scanned not
# at all rather than half wrongly.
SRC_FILES=()
SRC_SKIP=""
if [[ -n "$ONLY_FROZEN" ]]; then
  SRC_SKIP="(scoped)"   # the source-comment half is the full run's, not the hook's
else
  for r in "${SRC_ROOTS[@]}"; do
    [[ -d "$PLAN_DIR/$r" ]] || { SRC_SKIP="$r"; break; }
  done
fi
if [[ -z "$SRC_SKIP" ]]; then
  while IFS= read -r f; do
    [[ -n "$f" ]] || continue
    SRC_FILES+=("$f")
  done < <(
    find "${SRC_ROOTS[@]/#/$PLAN_DIR/}" -type f \
      \( -name '*.rs' -o -name '*.wgsl' -o -name '*.sh' \) |
    LC_ALL=C sort
  )
fi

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
  AURORA_CITE_SRC="$( [[ ${#SRC_FILES[@]} -gt 0 ]] && printf '%s\n' "${SRC_FILES[@]}" )" \
  AURORA_CITE_INDEX="$CITE_INDEX" \
  AURORA_CITE_WAIVERS="$(printf '%s\n' "${COMMENT_WAIVERS[@]}")" \
  AURORA_CITE_GENERATED="$GENERATED_DIRS" \
  awk -v frozen="$frozen_list" -v root="$ROOT" -v plandir="$PLAN_DIR/" \
      -v file_re="$CITE_FILE" -v lines_re="$CITE_LINES" -v marker="$SRC_MARKER" \
      -v ONLYFROZEN="$([[ -n "$ONLY_FROZEN" ]] && echo 1 || echo 0)" '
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
      # In a comment, a bare path is a citation too (TOOL-92), so the source form
      # is the anchored one with its anchor made optional -- one grammar, one
      # place, the rule this block has kept since TOOL-15.
      SRCCITE_RE = "`" file_re "(#[^`]+)?`"

      # The three environment lists. They travel in the environment rather than
      # through `-v` because every one of them is newline-separated and `-v`
      # cannot carry a literal newline (the note above frozen_list), and because
      # the index is ~1,200 paths -- a `|`-joined argument nobody could read in a
      # `ps` line.
      ns = split(ENVIRON["AURORA_CITE_SRC"], sv, "\n")
      for (i = 1; i <= ns; i++) if (sv[i] != "") is_src[sv[i]] = 1

      ni = split(ENVIRON["AURORA_CITE_INDEX"], iv, "\n")
      for (i = 1; i <= ni; i++) {
        if (iv[i] == "") continue
        b = iv[i]
        sub(/.*\//, "", b)
        bybase[b] = bybase[b] "\n" iv[i]
      }

      nw = split(ENVIRON["AURORA_CITE_WAIVERS"], wv, "\n")
      for (i = 1; i <= nw; i++) {
        if (wv[i] == "") continue
        k = wv[i]
        sub(/\|[^|]*$/, "", k)          # `citing file|cited path`, reason dropped
        waiver[k] = 1
      }

      ng = split(ENVIRON["AURORA_CITE_GENERATED"], gv, "\n")
      for (i = 1; i <= ng; i++) if (gv[i] != "") gen[++ngen] = gv[i]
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

    # ------------------------------------------------ resolution BY NAME (TOOL-92)
    #
    # The candidates a comment citation may mean: every indexed file carrying the
    # cited basename, narrowed to those whose path ENDS with the cited path when
    # any of them does. So `wasm_api/mirrors.rs` picks the one file it names,
    # `mod.rs` picks all of them, and `wasm_api.rs` picks none -- which is the
    # finding (cite:unchecked: that last name is the deleted file, quoted as the
    # worked example). Returned newline-separated, empty when the name is nowhere.
    function candidates(path,   b, m, i, c, out, tail) {
      b = path
      sub(/.*\//, "", b)
      if (!(b in bybase)) return ""
      m = split(bybase[b], c, "\n")
      out = ""
      tail = "/" path
      for (i = 1; i <= m; i++) {
        if (c[i] == "") continue
        if (c[i] == path ||
            (length(c[i]) > length(tail) &&
             substr(c[i], length(c[i]) - length(tail) + 1) == tail))
          out = out "\n" c[i]
      }
      return (out != "") ? out : bybase[b]
    }

    function anchor_in_any(list, anchor,   m, i, c) {
      m = split(list, c, "\n")
      for (i = 1; i <= m; i++) {
        if (c[i] == "") continue
        if (anchor_ok(c[i], anchor) == 1) return 1
      }
      return 0
    }

    function is_generated(path,   i) {
      for (i = 1; i <= ngen; i++)
        if (substr(path, 1, length(gen[i])) == gen[i]) return 1
      return 0
    }

    # --------------------------------------------- a comment line becomes text
    #
    # Rust and WGSL: everything after the first `//`, minus the third character
    # of `///` and `//!`. A `://` is stepped over, so a URL in a string literal
    # does not open a comment that swallows the rest of the line.
    #
    # Shell: only a comment that OPENS its line. A trailing `#` in shell is as
    # likely to be inside a string or a parameter expansion as it is to be prose,
    # and `scripts/task.sh` is 5,000 lines of both -- the conservative half is
    # where every citation in the tree actually lives (measured: all 268 of them).
    function comment_text(line, path,   t, i, probe) {
      if (path ~ /[.]sh$/) {
        t = line
        sub(/^[ \t]+/, "", t)
        if (substr(t, 1, 1) != "#") return ""
        return substr(t, 2)
      }
      probe = line
      while (1) {
        i = index(probe, "//")
        if (i == 0) return ""
        if (i > 1 && substr(probe, i - 1, 1) == ":") {
          probe = substr(probe, i + 2)
          continue
        }
        t = substr(probe, i + 2)
        break
      }
      if (substr(t, 1, 1) == "/" || substr(t, 1, 1) == "!") t = substr(t, 2)
      return t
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
    function buf_add(t) {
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
        if (SRC) {
          # A comment paragraph: bare paths too, resolved by name, and no frozen
          # check at all (TOOL-92). `SRC` is read HERE for the same reason `live`
          # is -- the file boundary flushes before it reassigns either, so a
          # paragraph is always judged by the file it was written in.
          scan_source(buf)
        } else if (index(buf, marker)) {
          # TOOL-346: a plan-prose paragraph carrying `cite:unchecked` is
          # skipped by BOTH plan legs, exactly as a marked comment paragraph is
          # skipped by scan_source -- prose ABOUT a citation (an evidence
          # quote, a history move kept as written) is not a citation. Counted,
          # so the report says how much of the surface was silenced.
          n_pmarked++
        } else {
          # ONLYFROZEN (TOOL-299): the at-filing hook wants the `frozen` class
          # alone. The anchor check stays with the full run -- a fresh stub
          # carries none, and a moved anchor is a semantic signal its author
          # must resolve, never a refusal of this gate.
          if (ONLYFROZEN == 0) scan_anchors(buf)
          # A dated entry keeps the line numbers it was written with. `live` is read
          # HERE, and a heading flushes before it reassigns it, so every line in a
          # paragraph is judged by the section it was actually written in.
          if (live) scan_line_citations(buf)
        }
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

    # ------------------------------------------------- a comment paragraph (TOOL-92)
    #
    # Same walk, same position arithmetic, one grammar wider: the anchor is
    # optional here, because in a comment a backticked path IS the location
    # claim (header). Resolution is `candidates()` -- by name, not by path --
    # and the skips are counted rather than dropped, so the report can say how
    # much of the surface was silenced and by what.
    function scan_source(text,   rest, eaten, cit, h, path, anchor, base, where, cands, key, marked) {
      marked = index(text, marker) ? 1 : 0
      rest = text
      eaten = 0
      while (match(rest, SRCCITE_RE)) {
        cit = substr(rest, RSTART + 1, RLENGTH - 2)
        where = PFX ":" buf_line(eaten + RSTART)
        eaten += RSTART + RLENGTH - 1
        rest = substr(rest, RSTART + RLENGTH)

        h = index(cit, "#")
        if (h > 0) { path = substr(cit, 1, h - 1); anchor = substr(cit, h + 1) }
        else       { path = cit;                   anchor = "" }
        base = path
        sub(/.*\//, "", base)

        # `.d.ts` is an extension under discussion, not a file: the grammar
        # matches it because a path may legitimately open with a dot
        # (`.aurora/tasks.d/`), and the basename is where the two differ.
        if (substr(base, 1, 1) == ".") { n_dot++; continue }
        if (is_generated(path)) { n_gen++; continue }
        if (marked) { n_marked++; continue }
        key = PFX "|" path
        if (key in waiver) { waiver_hit[key] = 1; n_waived++; continue }

        n_src++
        cands = candidates(path)
        if (cands == "") {
          printf "FINDING  comment  %s: no file named `%s` anywhere in the repo (cited as `%s`) -- renamed or deleted\n", where, base, cit
          continue
        }
        if (anchor != "" && !anchor_in_any(cands, anchor))
          printf "FINDING  comment  %s: no file named `%s` contains \"%s\" -- the item moved, was renamed or was deleted\n", where, base, anchor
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
      SRC = (FILENAME in is_src) ? 1 : 0
      PFX = FILENAME
      if (index(PFX, plandir) == 1) PFX = substr(PFX, length(plandir) + 1)
      else sub(/.*\//, "", PFX)
      if (SRC) scanned[PFX] = 1
    }

    # ------------------------------------------------------------- source files
    #
    # A paragraph is a run of consecutive comment lines; a line of code, or a
    # comment with nothing after its marker, closes it. Doc comments wrap at 80
    # columns exactly as prose does, so the join is not optional here either --
    # it is TOOL-19s lesson applied to the other half of the tree, and it is
    # already load-bearing: 22 of the tree comment anchors span two lines.
    #
    # These rules come FIRST because a shell comment (`# ...`) matches the `/^#+ /`
    # heading rule below, and a Rust line matches nothing at all there.
    SRC {
      src_text = comment_text($0, FILENAME)
      if (src_text == "" || src_text ~ /^[ \t]*$/) buf_flush()
      else buf_add(src_text)
      next
    }

    # A `## ` heading closes the paragraph BEFORE it moves the frozen/live
    # boundary, and is then scanned alone: a heading is not prose and does not
    # wrap, but it can carry a citation.
    /^## / { buf_flush(); live = is_frozen($0) ? 0 : 1; buf_add($0); buf_flush(); next }

    # Any other heading breaks the paragraph without touching `live` -- a `### `
    # inside `## Session log` must not un-freeze the rest of the section.
    /^#+ /     { buf_flush(); buf_add($0); buf_flush(); next }
    /^[ \t]*$/ { buf_flush(); next }

    { buf_add($0) }

    END {
      buf_flush()
      printf "ANCHORS %d\n", n_anchors
      printf "SRCCITES %d\n", n_src
      printf "SRCSKIP %d %d %d %d %d\n", n_marked, n_waived, n_gen, n_dot, n_pmarked
      # A waiver whose site is gone is reported, not silently kept: the list is
      # transitional, and one that can rot is a second citation nobody checks.
      #
      # Only for a file this run actually READ, though. A fixture tree and a
      # partial tree both scan something other than the repo the waivers name,
      # and a note fired there would be a false one on every selftest case. The
      # gap that leaves -- a waiver whose citing file was deleted outright -- is
      # the one case the note stays quiet about, and deleting a file is loud.
      for (k in waiver) {
        wfile = k
        sub(/\|.*$/, "", wfile)
        if ((wfile in scanned) && !(k in waiver_hit)) printf "STALEWAIVER %s\n", k
      }
    }
  ' "${SCAN_FILES[@]}" ${SRC_FILES[@]+"${SRC_FILES[@]}"}
)"

# `|| true` is load-bearing: grep exits 1 when a document has no findings at all
# -- the healthy case -- and under `set -o pipefail` that aborted the whole script
# *before* the report below was printed, so a clean run died silently. The
# selftest caught it; nothing else would have.
anchors="$(printf '%s\n' "$scan" | awk '$1 == "ANCHORS" { print $2 }')"
# --only-frozen: answer the count on stdout, exit 1 on any finding. No
# report, no advice, no stale-waiver note -- the caller (scripts/task.sh)
# owns the prose around the refusal.
if [[ -n "$ONLY_FROZEN" ]]; then
  n="$(printf '%s\n' "$scan" | grep -c '^FINDING  frozen' || true)"
  echo "$n"
  [[ "$n" -eq 0 ]]
  exit $?
fi
srccites="$(printf '%s\n' "$scan" | awk '$1 == "SRCCITES" { print $2 }')"
srcskip="$(printf '%s\n' "$scan" | awk '$1 == "SRCSKIP" { printf "%s marked, %s waived, %s generated, %s bare extension", $2, $3, $4, $5 }')"
pmarked="$(printf '%s\n' "$scan" | awk '$1 == "SRCSKIP" { print $6 }')"
stale="$(printf '%s\n' "$scan" | grep '^STALEWAIVER' || true)"
findings="$(printf '%s\n' "$scan" | grep '^FINDING' || true)"

# The source half reports its own line, always, and says so when it did not run:
# a scan that quietly checks nothing is this repo's recurring failure shape, and
# the partial-tree skip is exactly the condition that would produce one.
# The plan half's marked count rides the HEADLINE line, not this one: the
# source report is replaced by the skip notice in a partial tree, and a marked
# plan paragraph must stay visible exactly there (the selftest sandbox is one).
if [[ -n "$SRC_SKIP" ]]; then
  src_report="source comments NOT scanned: no $SRC_SKIP/ under $PLAN_DIR (partial tree)"
else
  src_report="${srccites:-0} source comment citation(s) in ${#SRC_FILES[@]} file(s) ($srcskip)"
fi
plan_report="${pmarked:-0} plan-marked"

# A waiver matching nothing has outlived its site. It never fails the run -- the
# person who fixed the comment is rarely the owner of this script -- but it is
# printed every time until someone deletes the row.
if [[ -n "$stale" ]]; then
  printf '%s\n' "$stale" | sed 's|^STALEWAIVER |note: COMMENT_WAIVERS row matches nothing any more, delete it: |'
fi

if [[ -n "$findings" ]]; then
  printf '%s\n' "$findings"
  count="$(printf '%s\n' "$findings" | grep -c FINDING || true)"
  echo
  echo "citation check: $anchors anchored citation(s), $count finding(s) ($plan_report)"
  echo "  $src_report"
  echo
  echo "Fix the CITATION, not the checker:" >&2
  echo "  anchor   the item moved or was renamed. Find where it lives now and" >&2
  echo "           update the anchor -- that is the whole point of the form: a" >&2
  echo "           rename is a semantic change and should fail loudly. A citation" >&2
  echo "           that WRAPS is rejoined with one space before matching, so the" >&2
  echo "           line named is the one it OPENS on, and an anchor must be a" >&2
  echo "           literal that sits on a single line of the cited file. Prose" >&2
  echo "           QUOTING a broken anchor as evidence escapes with \`$SRC_MARKER\`" >&2
  echo "           in its paragraph (TOOL-346) -- the quote is not a citation." >&2
  echo "  frozen   a live section may not cite a line number, and a comma-separated" >&2
  echo "           LIST of them is the same finding. Cite the enclosing item" >&2
  echo "           (\`file.rs#fn thing\`), or the file alone when the target is a" >&2
  echo "           module header with nothing to name. Two locations want two" >&2
  echo "           anchors, not one citation carrying two line numbers. If the" >&2
  echo "           prose is ABOUT a citation -- an evidence quote, a history move" >&2
  echo "           kept as written -- put \`$SRC_MARKER\` in that paragraph (TOOL-346)." >&2
  echo "  comment  a doc comment named a file by a name nothing in the repo" >&2
  echo "           carries (TOOL-92). Point it at the file's current name -- the" >&2
  echo "           directory prefix is not checked, so only the name matters. If" >&2
  echo "           the prose is ABOUT a file that is gone, or names one that never" >&2
  echo "           existed, put \`$SRC_MARKER\` in that paragraph and say why." >&2
  exit 1
fi

echo "citation check: $anchors anchored citation(s), 0 findings ($plan_report)"
echo "  $src_report"
echo "OK: every anchor resolves, no live section cites a line number, and every"
echo "    file a comment names still exists under that name."
