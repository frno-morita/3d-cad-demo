### TOOL-107 — the coordination suite runs in parallel, and stops sleeping

Ordered ahead of `TOOL-97` because both edit `scripts/task_selftest.sh` and this
row rewrites its control flow; `TOOL-97` adds cases to a file whose shape this
row settles first.

**The measurement** (2026-08-12, this machine, 12 cores, warm caches; the whole
suite timed section by section, then again with every `git`/`cargo`/`sleep`
subprocess shimmed):

```
TOTAL                          119.9 s   1186 checks, 2 skipped
  sleep                         22.9 s   22 calls  (5 s x2 fixer, 1 s x8 poll, 0.4 s x12 backoff)
  cargo                         17.7 s  158 calls  (test 50, clippy 77, fmt 31)
  git                           ~6-10 s 6382 calls
  the rest                       ~70 s   bash, task.sh internals, assertion greps
```

and, by chapter:

```
  core (L558-2105)              73.4 s   35 sections   61 % of the wall
  lint (L2106-2962)             10.6 s   20 sections
  mintbox (L2963-3554)           9.5 s   14 sections
  stats (L3656-4145)             5.7 s    2 sections
  commitbox + workspace + land  19.7 s   22 sections
```

The five worst single sections are `--wait` (15.8 s), the shell legs (7.7 s),
the unreachable-board refusal (5.7 s), `stats` (4.9 s) and the foreign-claim
warning (4.7 s).

**Why it matters now.** `task.sh done` runs this suite for every row that owns a
shell script (`scripts/task.sh#run_verification`), so 120 s is the floor on the finishing gate for
exactly the rows that touch the coordination tooling — and those rows are the
current head of the board (`TOOL-97`, `TOOL-98`, `TOOL-102`, `TOOL-103`,
`TOOL-104`). A red run is re-run; two re-runs is six minutes of nothing.

**What done looks like.**

1. **Idle time is gone, and no assertion is weakened.** The `--wait` fixer's
   margin and `board_sync`'s retry backoff are both about *proving* a wait
   happened; both prove it just as well at a tenth of the delay. The backoff is
   shortened the way `TOOL-101` shortened `WAIT_POLL_SECS` — rewritten into the
   sandbox copy, never exposed as an environment variable, with an assertion
   that the shipped constant still reads its production value and that the
   rewrite changed that one line and nothing else.
2. **The suite runs in parallel chunks.** The file is cut into chunks at
   explicit `# @chunk` markers, each chunk gets its own sandbox, and the chunks
   run concurrently; the transcript is reassembled in file order so the output a
   reader sees is unchanged. `--jobs 1` still runs the file top to bottom,
   byte-for-byte the path it runs today, and is the fallback whenever the
   parallel result is doubted.
3. **The evidence is the check count.** Sequential and parallel must report the
   same number of checks and the same number of failures. That equality is the
   acceptance: a chunk boundary that cut a state dependency shows up as a red
   check, not as a quiet pass.

**What this row does NOT do.** It does not touch `scripts/task.sh` — the
production constants stay exactly as they are, and the sandbox rewrite is the
only lever pulled. It does not delete or weaken a case.
