### TOOL-1 — `task.sh` reported failure on success (done 2026-08-05)

Found while completing `SETUP-1`. `done` printed `DONE`, marked the task
correctly, then **exited 1**. The terminal statement of `cmd_done` was

```sh
[[ "$any" -eq 0 ]] && echo "  (nothing -- ask the user what to do next)"
```

A bash function returns the status of its last command, so the exit code
inverted the meaning of the run: 1 on the good path, 0 only when nothing was
unblocked.

Two corrections to the first draft of these notes, both found by actually
testing rather than reading:

1. **`cmd_mine` had the identical bug**, which the draft dismissed as "ends in a
   loop and probably fine". It does not end in a loop; `scripts/task.sh#cmd_mine()` was the same
   terminal conditional. It was latent only because `mine` had only ever been run
   with zero claims, where `any=0` makes the test *true*. Reproduced live: with
   `TOOL-1` claimed, `mine` exited 1.
2. **`set -e` aborts at the call site, not the conditional.** The `[[ ]]` inside
   an `&&` list is exempt from `set -e`, so the function body completes; the
   `cmd_done "$@"` call in the `case` is a plain simple command, so *that* is
   what trips `-e`. Harmless here only because the conditional was last and the
   done-marker is written earlier, in `scripts/task.sh#cmd_done()` — no state was lost. Had any
   statement followed it, it would have been silently skipped.

Fixed with two deliberately redundant defences: terminal conditionals rewritten
as `if ... fi` (yields 0 when false), **and** an explicit `return 0` on all seven
`cmd_*` functions so appending a trailing conditional later cannot reintroduce
it. `cmd_show:219-220` was hardened too — it was correct only by accident, saved
by the two `echo`s after it. A header comment records the hazard and the exit-code
contract. `unmet_deps:87` uses the same shape but is **correct** and now carries a
comment saying so, since it deliberately falls through when false.

Do **not** "fix" this class of bug by removing `set -e`; it is load-bearing for
the claim/verify logic. Target is bash **3.2** (the macOS system bash the shebang
resolves to) — no bash-4 idioms.

Why wave 0 despite being trivial: an agent that trusts exit codes concludes its
completed task failed, and may redo work, release a valid claim, or report a
false failure. It corrupts coordination.

Acceptance was behavioural — shell, no bats suite, and `shellcheck` is not
installed locally (checked). Verified two ways: `done TOOL-1; echo $?` → `0`,
pleasingly self-verifying since the fix's own completion is the test case; and a
throwaway harness that copies `task.sh` into a temp `ROOT` (the script derives
`ROOT` from `BASH_SOURCE`, so a temp tree needs **no** changes to the script) and
asserts the full exit-code matrix: `next` available → 0, **`next` with nothing
available → 3**, `mine` with and without claims → 0, `claim` on
held/blocked/unknown → 1/1/2, unknown subcommand → 2, `release` twice → 0. The
harness was checked against the pre-fix script and did catch the bug, so it is
not vacuous. `TOOL-2` should make it permanent.

