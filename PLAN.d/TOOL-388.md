### TOOL-388 -- task.sh deletes its own mktemp files: aurora-board.*/aurora-verify.*/aurora-rebase.* are created on every board_sync/verify/land-rebase call and never removed -- 1,801 accumulated under TMPDIR since 2026-08-12 across the fleet (measured 2026-08-17), ~2-6 per invocation. rm each at its call site (or trap), and a selftest pin that a command leaves no aurora-* temp behind

Filed by keogram.20260817-092014-f2e on 2026-08-17 via `task.sh file` (TOOL-98),
at the user's direction (an idea row was the offer; the user asked for a task so
it can be fixed today once unblocked). Deps TOOL-340 (filer's own row, same
files) and TOOL-386 (the lint overlap leg ordered it behind the whole live
scripts/task.sh mesh: 342 -> 347 -> 350 -> 385 -> 386).

**The evidence.** `scripts/task.sh` mktemps and never removes: line 846 and
894/986/1009/1194/6161/8350 (`aurora-board.XXXXXX` in board_sync and friends),
4801 and 6134 (`aurora-verify.XXXXXX` in run_verification and the land regate),
5984/6037/6107 (`aurora-rebase.XXXXXX` in land). Measured 2026-08-17 on the
fleet machine: 1,588 `aurora-selftest.*`-era leftovers are NOT the leak (the
selftest sandboxes clean by trap) -- the leak is 1,801 `aurora-board.*` /
`aurora-verify.*` / `aurora-rebase.*` files under `${TMPDIR:-/tmp}` accumulated
since 2026-08-12, ~2-6 per `task.sh` invocation (every status/next/lint/done
pays it). 538 of them came from one session's six selftest runs (the suite's
boxes run the real script, which leaks inside and outside the sandbox).

**What done looks like.** Every mktemp in scripts/task.sh is removed at its
call site (an explicit `rm -f` where the temp's life ends, or a function-local
trap where early exits make one point unwritable) -- no `aurora-*` file
survives a command. A selftest pin in scripts/task_selftest.sh proves it: run
a representative command set (status, lint, a done verify, a land) in a box
with a private TMPDIR and assert the directory holds no `aurora-*` entry
afterwards. The pin fails on today's script (red-first), passes after.

**What it must not do.** Do not touch the selftest's own sandbox trap (it is
correct and not the leak). Do not relocate the temps into the repo or into
`.aurora/` -- TMPDIR is the right home; the defect is the missing removal, not
the location. Do not batch-delete other sessions' files from inside task.sh (a
sweeper that guesses ownership deletes a live neighbour's in-flight temp; the
fix is per-call-site removal, not reaping). Respect the AGENTS.md scratch duty
(TOOL-383): an agent removes only what its own session wrote.

**The extension it leaves room for (D12).** A single `mktemp_in <prefix>`
helper that registers for EXIT-trap removal would make the next temp
unleakable by construction; the call-site form is chosen here because it is
the smaller diff, and the helper is the named upgrade if a fifth prefix ever
appears.
