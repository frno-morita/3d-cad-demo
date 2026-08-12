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
