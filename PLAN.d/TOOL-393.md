### TOOL-393 -- Document and surface the chunk-local selftest debugging loop: agents should run SELFTEST_CHUNK=<n> SELFTEST_COUNTS=<tmpfile> bash scripts/task_selftest.sh on the failing chunk until it goes green before any full-suite run (measured 2026-08-17: a full suite costs minutes and 14-chunk reassembly; a chunk run is seconds and isolates the failure). Two halves: (1) AGENTS.md's selftest row gains the recipe and the 'chunk-first, full-suite-for-gates-only' rule; (2) the selftest's FAIL/summary output names the chunk each failing check belongs to (chunk number + the section header it sits under), so an agent reading a red full-suite log knows which SELFTEST_CHUNK=<n> to re-run without reading the chunk-boundary machinery first. User-ordered mid-TOOL-386: 'ensure agents understand this and don't run the full suite until their chunk goes green' + 'print what chunk a failed test belongs to'. ... done 2026-08-17

Filed by lumen.20260817-123124-1ac on 2026-08-17 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** Measured mid-TOOL-386 (2026-08-17): a session debugging 11
red checks ran the FULL suite (14 chunks, minutes, parallel reassembly) to
observe a fixture defect, then started a second full run before the user
stopped it — when `SELFTEST_CHUNK=5 SELFTEST_COUNTS=<tmp> bash
scripts/task_selftest.sh` answers in seconds and isolates the failure to one
chapter. The chunk mechanism exists and is documented only inside the
selftest's own header comment (scripts/task_selftest.sh:1360-1385, the
`# @chunk` contract) and in AGENTS.md only as "run it backgrounded, minutes
long" — nowhere does an agent-facing surface say "debug chunk-first, run the
full suite for the done gate only", and nothing in a red log names the chunk
a failing check belongs to, so an agent holding 11 FAIL lines cannot know to
re-run chunk 5 without reading the boundary machinery (CHUNK_BOUNDS,
chunk_holding) first. The user ordered both halves mid-session: "ensure
agents understand this and don't run the full suite until their chunk goes
green", and "print what chunk a failed test belongs to so the agent knows
where to debug".

Measured again mid-TOOL-396 (same day, the session that filed this note):
TWO further wrong-assumption waits, both of the shape this row exists to
kill. (a) A `done` refusal was diagnosed by running the full gate REPEATEDLY
and grepping its stream for FINDING/FAILED, burning minutes per guess, when
`./scripts/task.sh done <id> <who> > /tmp/done.log 2>&1; rc=$?` writes the
whole verdict to a file in one run and the failing leg reads in full — the
user's exact words: "log it to a file so we can read all instead of guessing
with grep." (b) The refusing leg was `shellcheck -- scripts/task_selftest.sh`
— a leg the agent did not know the gate HAD, because the Commands table and
the Testing-conventions section name tests/lint/clippy/fmt/wasm and never
shellcheck, so a session editing only the selftest was refused by a leg it
assumed did not exist. Both are the same defect: the gate's full leg list
and the log-to-a-file habit are written down nowhere an agent reads before
its first refusal.

**What done looks like.**
1. AGENTS.md's `task.sh selftest` Commands-table row (and/or the Testing
   conventions section) states the loop explicitly: debug with
   `SELFTEST_CHUNK=<n> SELFTEST_COUNTS=<tmpfile> bash
   scripts/task_selftest.sh` until the chunk is green; the full suite is for
   the done gate and CI, not for iteration.
2. The selftest's failure output is self-locating: each FAIL line (or the
   per-chunk summary header in the reassembled log) carries the chunk number
   and, where cheap, the current `section` text, so a full-suite red log
   reads as "chunk 5 (lint): FAIL ..." and the next command to type is
   obvious from the log alone.
3. A selftest pin: a fixture check forced red in a scratch chunk reports
   that chunk's identity; the green suite is untouched.
4. AGENTS.md names the gate's FULL leg list where an agent reads it before
   its first refusal: citations, citations (own brief), tests, clippy, fmt,
   wasm, AND `shellcheck -- scripts/task_selftest.sh` — the leg nobody
   suspects when editing only the selftest (measured mid-TOOL-396). The
   `check:core` row's "the four legs `done` runs" phrasing is corrected at
   the same time — `done` runs more than four.
5. AGENTS.md's `done` guidance adds the log-to-a-file habit, measured
   mid-TOOL-396 against grep-the-stream: on a refusal, run
   `./scripts/task.sh done <id> <who> > /tmp/done.log 2>&1; rc=$?` ONCE and
   read the file — do not re-run the multi-minute gate per grep guess.

**What it must not do.** Do not change what the full suite runs or its exit
codes — `done`'s gate and CI keep the whole-suite contract. Do not weaken
the `# @chunk` rules (the eval-independence contract at
scripts/task_selftest.sh:1369-1385) to make chunk identity easier — if
threading the section text into FAIL lines needs state, it must survive the
`eval "$(chunk_text ...)"` worker shape. Do not renumber chunks or add
markers; chunk identity must stay derived from the `# @chunk` markers
themselves. Deps on TOOL-386/388/389/392 are load-bearing: this row edits
the same files and lands after them. Criteria 4-5 are AGENTS.md edits ONLY
— they document the gate as it exists, never touch the legs themselves, and
they must not drift into re-arguing which legs `done` should run (that is
not this row).

**The extension it leaves room for (D12).** Naming the failing chunk is the
thin end of self-locating test output: the same channel later carries the
fixture's sandbox path (kept on failure for inspection) and the failing
check's line number in the suite source — both additive fields on the same
FAIL line, no format break for the greps the suite already runs on itself.

---

### Session note — keogram.20260817-180141-cf7 (2026-08-17)

**Shipped, against the five criteria.** All five, plus one recorded scope
addition (below).

1. AGENTS.md's `task.sh selftest` row now opens with "the full suite is for
   the `done` gate and CI, not for iteration; debug ONE chunk at a time", and
   a new `#### Debug the selftest CHUNK-FIRST, never the full suite`
   subsection carries the `SELFTEST_CHUNK=<n> SELFTEST_COUNTS=<tmpfile>`
   recipe with the worked shape of a red log.
2. The failure output is self-locating. `section` now RECORDS its heading
   (`CURRENT_SECTION`) as well as printing it, and `fail` prints one locator
   line under the unchanged `  FAIL  <desc>` line:
   `chunk 5 of 14 -- section "<heading>"`. A worker reads its number from
   `SELFTEST_CHUNK`; a sequential run DERIVES it through `chunk_holding` on
   the section anchor — by anchor, never by number, which is TOOL-109's rule
   and the reason `chunk_prologue` works the way it does. One awk pass, paid
   only on a red check, memoised on the section (a one-entry memo, not an
   associative array: bash 3.2 is the floor).
   The tail of a red log then names `failing chunk(s): 5 (<label>), 9 (<label>)`
   and prints the single command to type next. Both the dispatcher and the
   `--jobs 1` report print it, from different sources of truth — the
   dispatcher from each worker's counts file (authoritative even for a worker
   that died mid-chunk), the sequential run from the locators `fail` recorded
   as it went.
3. Pinned, 16 checks in chunk 14's new chapter. Four forced reds run in
   SUBSHELLS, so the transcripts are captured while `CHECKS`/`FAILURES` never
   move — asserted on both sides of the capture block, which is the "green
   suite is untouched" property. The four cover: worker mode (number from the
   environment), sequential mode (a genuine round trip — `chunk_label 2`'s own
   heading handed back must derive chunk 2), an unresolvable anchor (says so,
   never guesses), and above-the-manifest (silent, because `set -u` plus an
   unbuilt `CHUNK_BOUNDS` would turn a red check into a dead shell — the
   prelude's sandbox-rewrite pair asserts there). `chunk_fail_summary` and
   `chunk_rerun_hint` are pinned on synthetic numbers, so the tail's format is
   covered without forcing a real chunk red.
4. AGENTS.md now names all EIGHT legs `done` runs, in order, in a table, read
   from `task.sh`'s own `V_LEG` assignments rather than from memory:
   citations, tests, clippy, fmt, wasm, shellcheck, selftest, web. The
   `shellcheck` leg's trigger is stated as it is implemented — the row owning
   any `.sh`, and `scripts/task_selftest.sh` is checked *even when the row
   does not declare it*. The `check:core` row now reads "the four **Rust**
   legs … four of `done`'s legs, **not all of them**".
5. The log-to-a-file habit is written down beside that table, with the
   one-line recipe and the measured anti-pattern it replaces.

**The scope addition (user-approved in session, 2026-08-17).** A
`#### Coordination shell must be BSD-clean, and bash 3.2 is the floor`
subsection. Not one of the five criteria, so it is recorded here rather than
presented as though it always was. The case: AGENTS.md had **zero** matches
for `bsd|macos|posix|portab|gnu`, while the constraint lived only as ten
inline comments inside `scripts/task.sh` and `scripts/task_selftest.sh`, each
sitting at a site that had already been burned (found with
`grep -niE 'bsd |posix-clean|GNU-only|portab'` over both files) — so an agent
read the rule only AFTER writing the
GNU-only construct, and only if it happened to be editing that line. That is
the same defect shape as criterion 4's unsuspected `shellcheck` leg, and it
cost four board rows on one class: TOOL-157 (six macOS base-tree reds; every
script-owning row's `done` red on a Mac until it landed), TOOL-172, TOOL-174
(needed a real Mac to reproduce) and TOOL-387 (BSD `sed`'s append form).
`shellcheck` does not catch the class, so prose is the only available guard.
The subsection lists the floor (bash 3.2), the four utilities that diverge,
and the instruction to copy a neighbouring spelling rather than invent one.

**What it must not do — honoured.** The full suite runs the same checks with
the same exit codes; the `# @chunk` rules are untouched and chunk identity is
still derived from the markers themselves (no renumbering, no new markers);
the `  FAIL  ` line is byte-identical, so every existing grep for it still
matches, and the locator is an ADDITIONAL line. Criteria 4-5 stayed
documentation: no gate leg was added, removed or reordered.

**Verified.** Linux baseline on the untouched tree first (1485 pass, 0 FAIL),
so any red would have been provably mine. Then: `bash -n` clean;
`--lint-chunks` 14/14 parse alone; chunk 14 alone green in **7 s** with the 16
new pins — the row's own argument, measured; `shellcheck` clean. End to end on
a deliberately broken `task.sh` copy: 122 red checks, **122 of 122** carrying a
locator line, and the tail reading
`failing chunk(s): 4 (…), 7 (…)` + the `SELFTEST_CHUNK=4` recipe.

**Left for later (not filed as work).** The `--jobs 1` and dispatcher tails
now print the same two lines from two different sources; a future chunk split
that broke one and not the other would show up only in a red run. Pinning
that agreement needs a forced-red chunk in a real parallel run, which is a
minutes-long fixture — deliberately not built here.

### The sequential-mode red, fixed in the same session (user-ordered)

**Not in the criteria; ordered by the user mid-session** once the measurement
below existed: "even if this is a failure from before, let's try and fix it."

**What was wrong.** `scripts/task_selftest.sh --jobs 1` — the suite's own
sequential REFERENCE, the thing rule 3 defines as "the answer to 'is the
parallel result real?'" — was **85 of 1494 checks red on the unmodified base
tree** at 02b0687, while the parallel run the `done` gate actually uses was
green. Measured both ways before anything was edited: a pristine `--jobs 1` run
from the primary checkout produced 85 failures whose descriptions were
byte-identical to this workspace's, modulo the random `mktemp` sandbox name.
So the reference had stopped validating the parallel result, and nothing
noticed because no gate runs it. That is IDEA-266's shape exactly ("red for
readers, green for the gate"), which was rejected as staled with the standing
instruction to re-file with a current count — this is that count, and its fix.

**One root cause, 85 failures.** The TOOL-255 chapter opened by claiming `N`,
the box row the landing chapter above it FINISHES and lands, so sequentially it
died on `error: 'N' is already done`; it also left an uncommitted fixture row
and a filed idea row in the box, and `sync` refuses a dirty checkout. The
cascade ran downhill through four chunks: 10 in chunk 11, 3 in the
reclamation chapter (chunk 12), 20 in the ten-agent land soak (chunk 13) and
52 in the TOOL-76/TOOL-97 fusion chapters (chunk 14), whose opening
`cbox sync` could not fast-forward a diverged box, leaving `FT1`/`FT3`/`FT4`
workspaces uncreated and 30 checks failing as
`env: .../aurora-work/FT4/scripts/task.sh: No such file or directory`.
A chunk WORKER never saw any of it, because `chunk_prologue` rebuilds the box
for it — which is precisely why a suite whose gate runs only the parallel mode
could carry this for days.

**The fix, and why it is this one.** The chapter now writes its own row (`NG`)
instead of borrowing one another chapter consumes, and cleans up everything it
wrote — the row, the filed idea row, and any stray file, with
`git checkout -- .` plus a `git clean` that cannot reach the workspaces
(`WORKBASE` is a sandbox sibling, not inside the box). Two alternatives were
rejected: rebuilding the box at each sequential chunk boundary would have made
`--jobs 1` reproduce the worker's fixtures and so MASK exactly the
cross-chapter dependency it exists to catch, and reassigning the chapter to
another existing row (`Z`, `S`, …) would rot the same way the day a chapter
below starts finishing that one — the comment claiming "N is the box's one
never-edited row" was true when it was written and had already gone stale.
The rule the fix follows, which the suite's three chunk rules never stated: a
chapter that mutates the box leaves it as it found it, and a chapter that needs
a virgin row writes one.

**Verified in both modes, which is the point.** `--jobs 1`: **1501 checks
passed, 2 skipped, 0 failed** (was 85 red). Parallel: **1501 checks passed, 2
skipped, 0 failed**. The two totals are now equal, which is rule 3's invariant
restated as a number — and the new locator lines are what made the diagnosis
cheap, since the red log named its four chunks and their chapters directly.

### The progress counter, and a pin that was testing its caller (same session)

**Asked by the user mid-session**: what happened to TOOL-392's progress
counter, which had just shipped and which none of this session's runs printed.

**Answer: nothing was broken — the counter is gated on `[[ -t 2 ]]`, and every
run here redirected stderr into a log**, which is the documented
"piped output is byte-identical" rule doing exactly its job. But that is the
defect, not the defence: AGENTS.md's own selftest row tells an agent to run the
suite backgrounded into a log, which is precisely the shape that suppresses the
one signal distinguishing progress from a wedge. It cost this session real time
— a full run was killed mid-suite and had to be diagnosed from the log's mtime,
when a `chunk 12 of 14 started` line would have named it. Two lines of AGENTS.md
now carry the fix: `AURORA_PROGRESS=1` on any backgrounded run you intend to
poll, and `setsid`, because a plain `nohup … &` dies with the process group when
the launching tool call hits its own timeout (measured twice today).

**Then documenting it turned up a real defect, because it was demonstrated
rather than asserted.** A full suite run under `AURORA_PROGRESS=1` went RED —
3 checks in chunk 14, named as such by this row's own new tail. All three are
TOOL-392's TTY-gate pins ("a piped run emits not one `[aurora]` byte", and the
`cargo-test` byte-identity comparison against bare cargo), and all three
inherited the forced `1` into the very subjects whose auto-path behaviour they
assert. The pin was therefore testing the environment of whoever launched the
suite, not the gate — vacuous in one direction and a false red in the other.

**Fixed by passing the subject's own setting explicitly**: `AURORA_PROGRESS=auto`
on the piped `done` capture and inside the `cargo-test` comparison subshell.
`auto` is not a new mode — both gates fall through to `[[ -t 2 ]]` for any value
outside their two lists — so the cases now assert exactly the auto path they
claim to, whatever the caller has set. Verified: the identical forced run that
was red is now **1501 checks passed, 0 failed, with 44 `[selftest]` progress
lines in the log**; the unforced run is unchanged at 1501.

**Why this belongs to this row.** Criterion 2 is "a red log tells the agent
where to look" — this is that mechanism finding its first real defect within
minutes of existing, in the row that shipped the feature the defect was hiding
behind. Both files are TOOL-393's own.
