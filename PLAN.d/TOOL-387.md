### TOOL-387 -- task_selftest TOOL-258 prelude-guard fixture: BSD sed reads the GNU one-line 'a TEXT' append form as 'command a expects \ followed by text', red-dening 3 of 1404 checks on the PRISTINE macOS base (verified 2026-08-17 via git stash at 192fb3a, identical count with and without TOOL-346's changes) and blocking every done whose row owns a shell script. One-line portability fix at scripts/task_selftest.sh:1561-1562: the two-line BSD form ('a\' newline indented text) is accepted by BOTH seds -- it is the form the selftest's own write_fixture_script already uses. IDEA-225 recorded 5 red checks of this class on macOS; this is the remaining one on this tree. Fixed 2026-08-17 in TOOL-346's session (user-ordered, "fix TOOL-387 now, then done green"): the sed form at task_selftest.sh, plus the second red the same run surfaced -- task.sh's TOOL-255 guard printed the UNcanonicalized workspace path ($ws) beside the canonical $root_canon it compared, so on macOS (/tmp -> /private/tmp) the printed path string never matched what the board computed; the guard now prints $ws_canon and the selftest needle canonicalizes. 1404 checks passed, 2 skipped. done 2026-08-17.

Filed by corona.20260817-083849-f99 on 2026-08-17 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `scripts/task_selftest.sh`'s TOOL-258 prelude-guard
fixture plant (the `sed` writing `PRELUDE_FIXTURE` in the
"prelude-expect_ guard fails RED" section) uses GNU sed's one-line append:

    sed '/^GATE_CACHE_HOME_COUNT=/a expect_eq "planted" ...' \
      "${BASH_SOURCE[0]}" > "$PRELUDE_FIXTURE"

BSD sed (macOS) rejects that form outright — `sed: 1:
"/^GATE_CACHE_HOME_COUNT ...": command a expects \ followed by text` — so
the fixture is never written, the case that asserts the guard fires goes
red instead ("it ran GREEN" / "missing: the guard must name this line"),
and the suite reports **3 of 1404 checks FAILED**. Measured 2026-08-17 in
the TOOL-346 workspace: `git stash` of the pristine base `192fb3a` fails
identically (3 of 1404, same three checks), so the red is the tree, not any
session's edit. The blast radius is every `done` whose row owns a shell
script — the selftest leg only runs when `shell_scripts` is non-empty —
which is most of the TOOL board; TOOL-346's own `done` refused on it.
IDEA-225 recorded 5 red checks of this BSD/GNU class on macOS; this is the
one still live on this tree (IDEA-266 is the same class on Linux).

**What done looks like.** `scripts/task_selftest.sh` exits 0 on macOS
(0 of 1404+ failed) with the prelude-guard case actually exercising the
guard: the planted fixture is written, the guard refuses it, and the two
assertions pass for the reason they state. The append uses the two-line
form both seds accept — `a\` followed by an indented text line, the shape
this same file's `write_fixture_script` already uses — so the case is
green on GNU and BSD alike, and CI's Linux job stays green without a
second form.

**What it must not do.** One-line mechanical fix, confined to
`scripts/task_selftest.sh`'s fixture plant; do not touch the guard itself
(TOOL-258's prelude scan is correct and worth keeping), do not weaken or
skip the case (a prelude `expect_` call genuinely must redden the suite —
the case is the non-vacuity proof), and do not "portable" the rest of the
file's sed calls in the same session — this row is the one that blocks
`done` today; the others are green on both platforms as measured. Do not
fix by detecting `$OSTYPE` or shipping two sed forms: one form both seds
parse is the whole point.

**The extension it leaves room for (D12).** None — a one-form-both-seds
mechanical repair. The general lesson (the suite's fixtures must be
BSD-parseable because the board's machines are) is already recorded under
IDEA-225/IDEA-266; a lint leg that shells every fixture through BSD sed is
speculation this row does not build.
