### TOOL-398 -- Selftest lint leg: every awk function in task.sh and task_selftest.sh declares its loop vars in the local list (the missing-local wedge shape, caught statically)

Filed by menu on 2026-08-17 via `task.sh file` (TOOL-98), from the
evaluation pass's Selftest & Verification seat. Depends on TOOL-395 so the
lint lands on the merged, guarded closure rather than scanning code that is
about to be rewritten.

**The evidence.** cite:unchecked -- line numbers quote the 2026-08-17 panel measurement, kept as written (TOOL-346). The first of 2026-08-17's TWO wedge instances (documented
in AGENTS.md's selftest row): an awk function missing a loop variable from
its local list clobbered the CALLER's loop counter and printed one row in an
infinite loop, wedging the downstream `sort`/`cut` on a pipe that never
closed -- a wedged fixture burned the turn to the harness timeout with
nothing captured. awk's only scoping mechanism is the parameter list: locals
are trailing parameters by convention, and a missing one is a GLOBAL, so the
bug is silent until a name collides. The selftest already has a lint-chunks
family (`scripts/task_selftest.sh:1473`) that does one-parse-per-chunk, which
is where this leg belongs.

**What done looks like.** cite:unchecked -- remaining `:NNN` quotes name the 2026-08-17 measurement sites (TOOL-346). A selftest lint leg parses every awk program
embedded in `scripts/task.sh` and `scripts/task_selftest.sh` and asserts each
`function name(...)` declares in its parameter list every variable the body
assigns in a loop or uses as a scratch (the trailing-blank-locals convention
already used in these files, e.g. `function natkey(s,   out, i, c, num)`).
A planted fixture (the `:1548-1578` template) proves the leg goes red on a
missing local. Suite passes backgrounded; the leg runs on Linux CI and macOS
local identically.

**What it must not do.** This is a static leg over the two scripts ONLY --
not a general awk linter, and not a rewrite of existing functions that pass.
Must NOT flag awk's genuine globals-by-design (the `-v` injected vars like
`done_list`, or BEGIN-block state the program owns file-wide); the brief's
claimer writes the allowlist shape into the leg. Must NOT slow the suite
measurably (one parse per function, text-level).

**The extension it leaves room for (D12).** None named; a stricter awk
dialect check is speculative. The simpler design wins.
