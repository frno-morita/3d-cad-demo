### TOOL-110 — the last uncuttable chapter, and the reason it is uncuttable … done 2026-08-14

Filed 2026-08-12 by `auroral.20260812-175646-337` while finishing `TOOL-109`,
which cut the 33 s chapter into five and then stopped at exactly this boundary —
the stop its own brief instructed ("if the prologue starts growing assertions'
worth of setup, the boundary is in the wrong place and the row should stop and
say so").

**The evidence.** `scripts/task_selftest.sh` runs in 24.1 s over 11 chunks, and
`done` runs it for every row that owns a shell script. Measured on the warm
re-run an agent actually pays in a fix-and-re-run loop — the cargo caches hot,
which is the second gate onward:

```
  3.8s  the four cargo legs together (test 3.1, fmt 0.5, clippy 0.1, wasm 0.1)
  7.1s  shellcheck, over task.sh and task_selftest.sh
 24.7s  task_selftest.sh          <- 69% of the gate
```

Inside those 24.1 s the per-chunk line reads
`1:17s 2:13s 3:20s 4:21s 5:14s 6:15s 7:9s 8:2s 9:24s 10:18s 11:5s`, and chunk 9
— workspaces + landing + sweep + telemetry — **is** the wall: 16.1 s run on its
own, inflating to ~24 s beside ten neighbours. Every other chunk is finished
well before it.

**Why it did not get cut.** Its closing telemetry section (`section "telemetry
(D77)..."`) reads events back off the board and asserts one row for each of:
`done N green`, `done F red` with `leg=citations`, `land N landed marker=yes`,
`land DH landed` with `rebases=1`, `land U landed marker=no`, and
`land F conflict`. Those events are produced by cases spread across the whole
chapter — N's full finish near the top, the DL/DH race in the middle, U's
work-in-progress land and F's conflict below that. A `# @chunk` marker anywhere
inside leaves the telemetry section in a chunk that did not produce them, and
the only way to make it green from `chunk_prologue` is to **seed the events** —
which is the thing the section exists to prove. `TOOL-109` wrote that down as
rule 2 of `# the chunks`: a prologue may build the fixture a chapter works in,
never perform the act a case downstream is there to prove.

**What done looks like.**

1. The chapter is more than one chunk, and no chunk asserts telemetry it did not
   itself produce. The shape that gets there without weakening anything is to
   stop asserting the chapter's telemetry in one place at the end: each
   sub-chapter reads back the events **it** wrote, at its own end. The same six
   assertions survive, in the same order, against the same events — they simply
   run where the event was earned. The `events` summary lines (`gate runs`,
   `rebases`) belong with whichever sub-chapter still produces enough to make
   the number meaningful; say which, and why, in the case description.
2. `--lint-chunks` clean, and `./scripts/task_selftest.sh --jobs 1` against the
   default parallel run give **identical transcripts** — the same `ok`/`skip`
   lines in the same order, once the soak's two contention-dependent numbers
   (its `N rebases` and its `Ns wall for the ten`) are masked. That two-mode
   acceptance is `TOOL-107`'s and `TOOL-109`'s, and it is the only thing that
   proves a boundary did not quietly cut a state dependency.
3. The wall drops below 20 s. Chunk 9 halved is ~8 s alone; the next chunks down
   are 20-21 s under load (chunks 3 and 4), so **expect those to become the new
   wall and say so in the write-up rather than claiming the chapter's own
   number**. If the measured result is that chunks 3/4 now bound it, that is the
   honest outcome and the row is still done.

**What it must not do.** It must not weaken, delete or merge a case to make a
boundary work, and it must not seed an assertion's own subject in
`chunk_prologue` (the whole point of the row). `scripts/task.sh` stays
untouched — the gate's other two legs are somebody else's row, and the cargo
legs at 3.8 s warm are not worth touching at all. Do not re-try a shared
`CARGO_TARGET_DIR` for the fixture crate: `TOOL-109` measured it at 16.3 s →
9.9 s, then found that run had 110 red checks and was fast only because failures
skipped the work; re-measured green it is noise, and it was reverted.
