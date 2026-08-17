### TOOL-399 -- Extract awk_lint_body (842 lines, :2224) to scripts/lint.awk read at runtime; selftest pins the lint legs unchanged

Filed by menu on 2026-08-17 via `task.sh file` (TOOL-98), from the
evaluation pass's Churn & Review-Cost seat. Depends on TOOL-395 (the closure
bound touches the same lint region; two sessions must not rewrite it at
once).

**The evidence.** cite:unchecked -- line numbers quote the 2026-08-17 panel measurement, kept as written (TOOL-346). `awk_lint_body` (`scripts/task.sh:2224`, 842 lines) is the
file's largest function and the ONE component the Churn seat's measurement
flagged as genuinely size-bound: a single quoted awk block that is already
effectively a standalone program. Measured churn is spread evenly (top
500-line bucket 14% of hunks; top function cmd_land at 13% -- churny because
D75 landed 9 days ago), so no other extraction boundary exists: this is the
surgical move, not the first slice of the rejected full split (P3). The
extraction is `$ROOT`-relative (`awk -f "$ROOT/scripts/lint.awk"`), which the
Protocol seat verified survives D75 worktrees via the `BASH_SOURCE`
derivation at `scripts/task.sh:41` -- the same mechanism the selftest already
uses for `agent_stats.sh` (`task_selftest.sh:162`). The real cost is the
selftest's single-file `cp` assumption: ~28 `SCRIPT_UNDER_TEST` sandbox-copy
sites (e.g. `:1107`) must also stage `lint.awk` beside the script copy.

**What done looks like.** `scripts/lint.awk` holds the lint program;
`scripts/task.sh` invokes it via `awk -f` with the same `-v` injections;
`git grep -n awk_lint_body scripts/task.sh` returns nothing; the selftest
copy prelude stages the .awk file (all cp sites updated); every lint leg in
the selftest passes byte-identical output before/after (state the diff check
in the done note); the backgrounded suite is green.

**What it must do... NOT.** Must NOT move any shell-state-bearing code
(variables, the claim table, ROWS_CACHE) -- pure awk only. Must NOT change
lint's findings, order, or exit codes by one byte. Must NOT split lint.awk
further. Must NOT proceed if TOOL-397 chose `scripts/awk/reach.awk` as the
home layout without placing lint.awk consistently with it (read TOOL-397's
done note first).

**The extension it leaves room for (D12).** If TOOL-397 created `scripts/awk/`,
lint.awk lives there; otherwise it lives in `scripts/` and the later
relocation, if ever wanted, is mechanical. Named explicitly so the two rows
do not fight over the path.
