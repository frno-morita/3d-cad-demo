### TOOL-393 -- Document and surface the chunk-local selftest debugging loop: agents should run SELFTEST_CHUNK=<n> SELFTEST_COUNTS=<tmpfile> bash scripts/task_selftest.sh on the failing chunk until it goes green before any full-suite run (measured 2026-08-17: a full suite costs minutes and 14-chunk reassembly; a chunk run is seconds and isolates the failure). Two halves: (1) AGENTS.md's selftest row gains the recipe and the 'chunk-first, full-suite-for-gates-only' rule; (2) the selftest's FAIL/summary output names the chunk each failing check belongs to (chunk number + the section header it sits under), so an agent reading a red full-suite log knows which SELFTEST_CHUNK=<n> to re-run without reading the chunk-boundary machinery first. User-ordered mid-TOOL-386: 'ensure agents understand this and don't run the full suite until their chunk goes green' + 'print what chunk a failed test belongs to'.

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
