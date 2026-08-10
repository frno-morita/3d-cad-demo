### TOOL-30 — `check_citations.sh` is clean only on CI's shellcheck (filed by `TOOL-11`, 2026-08-08) — done 2026-08-08

**The evidence, measured 2026-08-08 on the machine this repo is developed on.**
`shellcheck 0.11.0` reports **19 SC2016 findings** in `scripts/check_citations.sh`,
all of them in the `--selftest` fixtures, all the same shape: a single-quoted
fixture line containing a backticked citation, e.g. the argument on
`scripts/check_citations.sh#The band is in`. CI apt-installs whatever
`ubuntu-latest` ships and emits none of them, so
`.github/workflows/ci.yml#shellcheck scripts/*.sh` is green while a local run is
not — the gate and the machine disagree about the same file.

**Why it is a blocker and not a nit.** `TOOL-11` made `done` shellcheck the
finishing row's own scripts, so **no future row that owns
`scripts/check_citations.sh` can be completed** until these are cleared: it would
refuse on 19 findings the claimer did not write. `TOOL-11` itself was unaffected
only because it owns `task.sh` and `task_selftest.sh`, which are clean at 0.11.
The second cost is dated rather than hypothetical: the finding set grows with the
runner image, so CI turns red one day for a change nobody made.

**What done looks like.** `shellcheck scripts/check_citations.sh` exits 0 on
0.11, `--selftest` still passes unchanged, and the fixtures still assert exactly
what they assert now. The mechanical fix is the one `TOOL-11` already applied to
`scripts/task_selftest.sh#write_fixture_script`: build a fixture body from a
**quoted heredoc** rather than from single-quoted `printf` arguments, so a
fixture that must contain `$` or a backtick is not read as a defect in the file
that writes it.

**What it must not do.**

- **Do not silence this with a blanket `# shellcheck disable=SC2016`.** The
  finding is real for ordinary code and the file has ~19 places where an author
  could genuinely mean an expansion; a file-level disable buys the clean run by
  giving up the check everywhere in it.
- **Do not pin CI's shellcheck to an old version.** That reverses which of the
  two readers is authoritative and leaves every agent machine red instead.
- Do not touch `.github/workflows/ci.yml`: nothing there is wrong, and the row's
  `files` column is deliberately one file.

**One trap to carry over**, also from `TOOL-11`: a comment line that *opens* with
`# shellcheck` parses as a directive, not prose (SC1073/SC1072). Keep the word
mid-line when writing about the tool.

**What shipped, 2026-08-08.** The recommended fix, applied to all 26 cases:
`scripts/check_citations.sh#body on stdin` now takes the fixture PLAN.md on
**stdin** from a `<<'PLAN'` heredoc instead of as trailing single-quoted
arguments, so the quoting happens once at the delimiter and a backtick in a
fixture is data rather than a candidate expansion. `shellcheck 0.11.0` exits 0 on
the file (19 → 0), CI's older build is unaffected because the findings it never
emitted are simply gone, and the selftest still reports **26 passed, 0 failed**
with every case name and body byte-identical to before. Two notes for whoever
edits these fixtures next, both written into the file: the heredoc bodies and
their delimiters are **unindented on purpose** — the scanner anchors headings at
`/^## /`, and `<<-` strips tabs only, never spaces — and `case_` now refuses with
a named failure when stdin is a terminal, because the one hazard the argument
form did not have is a case written without its heredoc, which otherwise blocks
on stdin with no message. `.github/workflows/ci.yml` was not touched.

