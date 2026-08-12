### TOOL-109 — the one chunk `TOOL-107` could not cut

**The evidence.** `TOOL-107` cut `scripts/task_selftest.sh` into eight chunks
that run as separate processes; the wall went 119.9 s → 35.5 s, and the run
now prints where the remaining time is:

```
chunks: 1:11s 2:9s 3:14s 4:15s 5:9s 6:9s 7:7s 8:35s
```

Chunk 8 **is** the wall. Timed on its own it is 33.6 s, and inside it the two
weights are the ten-agent land soak (8.0 s) and the twenty-workspace
acceptance (4.1 s), over a tail of some thirty sections at 0.3–2.7 s each.
Every other chunk is finished by 15 s, so for the last twenty seconds of every
run seven of eight workers are idle.

The boundary that would split it is already marked in the file, with a comment
saying why it is not one: everything from `# ---- workspaces + landing (D75)`
builds on the commit box the chapter above sets up — its repository, its
board remote, its landed commits, and the `cenv`/`cgit`/`cbox` helpers. A
`# @chunk` marker was tried there during `TOOL-107` and the chunk died on
`COMMITBOX: unbound variable`.

**What done looks like.**

1. The commit box's construction — the directory, the `task.sh` copy, the row
   fixture, the git repository, the board remote, and whatever landed state the
   workspaces chapter's first assertion (`expect_eq "$(btip)" "$(cgit rev-parse
   HEAD)"`) requires — is a prelude function, and `chunk_prologue` calls it for
   the new chunk. The `cbox`/`cgit`/`wbox`/`btip` helpers move with it.
2. `--lint-chunks` is clean and `./scripts/task_selftest.sh --jobs 1` and the
   default parallel run produce **identical transcripts** — the same
   `ok`/`skip` lines in the same order. That is the acceptance `TOOL-107` used
   and it is the only thing that proves a boundary did not quietly cut a state
   dependency. The soak's `N rebases` line is the one legitimate difference:
   it is contention-dependent and asserted as `>= 9`.
3. The wall drops to roughly 20 s — the point at which the soak itself, not the
   chapter around it, becomes the floor.

**What it must not do.** It must not weaken or delete a case to make a boundary
work, and it must not duplicate fixture *state* into `chunk_prologue` that the
chapter itself could establish — if the prologue starts growing assertions'
worth of setup, the boundary is in the wrong place and the row should stop and
say so. `scripts/task.sh` stays untouched.

---

**Outcome, 2026-08-12** (`auroral.20260812-175646-337`). Done, with one of the
three acceptance items met differently from the way this brief predicted.

1. **Met.** `install_commitbox` builds the box — tree, repository, board remote,
   row fixture — and `chunk_prologue` calls it for the three chapters that no
   longer construct it themselves. `cbox`/`cgit`/`wbox`/`wsp`/`btip` moved with
   it. Two pieces of state the commit chapter used to leave behind are
   re-established beside it, and both are fixture rather than assertion: the row
   BR's tracked brief (the union-merge case appends to it from two workspaces),
   and three telemetry blobs (the soak's opening `events clear` asserts a
   count, and on an empty board that command correctly says something else).
2. **Met.** `--lint-chunks` is clean over 11 chunks, and `--jobs 1` against the
   default parallel run gives 1200 passed / 2 skipped both ways, transcripts
   identical line for line once the soak's two measured numbers are masked —
   its `N rebases` line, which this brief already named, and the `Ns wall for
   the ten` line beside it, which is the same kind of number.
3. **Not met as stated: 24.1 s, not ~20 s.** The prediction assumed the chapter
   was one long tail. Measured per section, it is not: of the 33 s, the commit
   chapter is 2 s, workspaces + landing + telemetry is **16 s**, the
   twenty-workspace acceptance 4 s, the soak 8 s and the fused ritual 3 s. So
   cutting at the marked seam alone would have left 31 s; cutting at all four
   leaves the wall at the workspaces chapter, which runs 16.1 s on its own and
   inflates to ~24 s beside ten neighbours.

**Why the workspaces chapter stays whole**, which is the finding worth carrying
forward. Its telemetry section reads back the events produced by the finish of
`N`, the race between `DL` and `DH`, `U`'s work-in-progress land and `F`'s
conflict — cases spread across the whole chapter. A boundary inside it would
have to *seed* those events in the prologue, and the events are what the
section exists to prove. That is the line this row hit and did not cross, and
`# the chunks` now states it as the rule: a prologue may build the box a
chapter works in, never perform the act a case downstream is there to prove.

**Also measured, and rejected.** A shared `CARGO_TARGET_DIR` for the fixture
crate appeared to take the chapter from 16.3 s to 9.9 s. It did not: that run
had 110 red checks and was fast because failures skipped the work. Re-measured
green it is 16.1 s, noise, and the change was reverted rather than shipped. The
chapter's cost is git and process churn, not compilation — 5.8 s user against
10.1 s sys, and `task.sh`'s own parse cost is 7.8 ms against 81 invocations.
