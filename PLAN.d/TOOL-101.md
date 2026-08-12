### TOOL-101 — the selftest's `--wait` cases stop paying a 15-second poll … done 2026-08-12

Sized by the `task_selftest.sh` evaluation of 2026-08-12 (user-ordered, Opus
family). That pass measured the whole suite and this is the single largest item
in it.

**The evidence.** `scripts/task_selftest.sh` runs in **128.8 s** (1183 checks,
2 skipped) on a 12-core machine with warm caches. Instrumenting `section()` on
a copy and timing every one of its 111 sections puts a quarter of the suite in
one place:

```
  33.61s  --wait: the supported way through, and it waits on nothing else
   9.21s  land: TEN agents finish and land CONCURRENTLY (the Stage D soak)
   5.53s  the shell legs are SCOPED to the finishing row's own files
```

Almost all of that 33.61 s is a bash process idling. The section's two green
cases each start a fixer at `scripts/task_selftest.sh#--wait: the supported way`
— `( sleep 5; write_crate green ) &` — and then call `done --wait`, whose retry
loop sleeps `WAIT_POLL_SECS` (`scripts/task.sh#WAIT_DEFAULT_SECS`, 15 s)
between attempts. The fixture goes green at 5 s and the loop sleeps to 15 s
anyway, twice.

The suite is not otherwise compute-bound — `user 48 s + sys 76 s` over 129 s
wall, 602 `task.sh` invocations and 11,053 `git` spawns — so this is the one
place where wall time is bought back by changing a number rather than by
restructuring anything.

**Why it is worth a row.** `done` runs this suite for every row owning a
`scripts/*.sh` (`TOOL-11`, D23), and `land` re-runs the whole gate after a
rebase. The D77 telemetry over the repo's 125 recorded gate runs:

| | owns a script | does not |
| --- | ---: | ---: |
| `done` gate, median | **168 s** | 20 s |
| `land` regate, median | **149 s** | 14 s |

Script-owning rows are 18 % of gate runs and **62 % of all gate seconds**
(61.5 of 98.9 minutes), and the selftest is ~85 % of one such gate.

**What done looks like.**

1. The `--wait` section costs well under 15 s, and the suite's total drops
   measurably. Measure it — the evaluation's instrumented-`section()` trick is
   a three-line edit to a copy and is how the 33.61 s above was obtained.
   **Shipped: 128.8 s → 109.6 s (‑15 %)**, the section falling from 33.61 s to
   the fixer's own floor. The evaluation's headline 23 % assumed the fixer was
   shortened too; it is not, for the reason under "What it must not do".
2. **Every pre-existing check keeps its verdict**, and the total rises only by
   the new assertions: 1183 → 1186 passed, 2 skipped, exit 0 against the real
   `scripts/task.sh`. A run against a copy at another path legitimately reports
   three fewer — those checks key on the script's location — so compare like
   with like.
   The new checks are shown **failing** before they are believed: against a
   `task.sh` whose poll reads 7 the suite exits 1 with exactly three failures,
   and they are these three.
3. `WAIT_POLL_SECS`'s **production** value is still asserted. Whatever makes the
   sandbox poll faster must leave a check that fails if the real script's
   constant changes, or this row trades a gate for a speed-up.

**What it must not do.**

- **Do not widen `task.sh`'s interface.** The suite's own header
  (`scripts/task_selftest.sh`, "How the isolation works") records that env-var
  overrides for the task/done/board paths were refused deliberately. The
  sandbox copy at `cp "$SCRIPT_UNDER_TEST" "$TASK"` is already a copy, so
  patching one numeric constant in it needs no new interface — and that is the
  form to prefer under D12, because it widens nothing and keeps item 3 above
  buyable. An `AURORA_WAIT_POLL` env var is the alternative; if it is chosen,
  say in `PLAN.md` why the header's rule does not cover a timing knob.
- **Do not shorten the fixer's `sleep 5` below its measured margin.** The
  section asserts `expect_out_re '^  waiting '` — that `done` really waited
  rather than passing on the first attempt. Attempt 1's gate on the fixture
  crate measures ~0.4 s here (citations + a 2-file `cargo test` + a failing
  `cargo clippy`), so a fixer that fires too early makes that check fail on a
  loaded machine: a flake in a file whose red refuses every script-owning row's
  `done`. Pick the delay from a measurement and write the margin down.
- Do not touch `scripts/task.sh`. This row owns the suite only; the poll
  constant is read, never edited.
- Do not touch the other slow sections. The Stage D land soak (9.2 s) and the
  20-workspace case (4.0 s) are concurrency acceptance tests measuring real
  contention, and shrinking them would remove evidence rather than waiting.

**The extension it leaves room for (D12).** The evaluation's other two
recommendations — a content-hash cache for the selftest and shellcheck legs,
and running the suite's nine already-independent sandbox boxes concurrently —
both assume the suite's wall time is real work rather than sleep. Removing the
sleep first is what makes either of them measurable, and neither is blocked by
the choice made here.
