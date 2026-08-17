### TOOL-398 -- Selftest lint leg: every awk function in task.sh and task_selftest.sh declares its loop vars in the local list (the missing-local wedge shape, caught statically) done 2026-08-17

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

**What shipped (lapland.20260817-185845-940).** The SCANNER already existed:
TOOL-389 landed `awk_locals_scan` in `scripts/task.sh` earlier the same day,
and the suite asserted it against fixtures and against `task.sh` itself. The
missing half was the leg over the SECOND file, and the reason it was missing
is that scanned raw, `scripts/task_selftest.sh` is RED: the guard's own red
fixtures are undeclared on purpose (`iskind`, `fkey_of`). So skipping the file
was the only alternative, and it would have left every awk function anyone
adds to the suite unguarded.

Three parts, all in `scripts/task_selftest.sh`:

1. **The leg, in the PRELUDE** -- `awk_locals_guard_load` (extract and source
   the guard out of the script under test) plus `awk_locals_leg_scan`, run over
   `$SCRIPT_UNDER_TEST` and the suite file itself before any chunk executes.
   Placement is the finding, not tidiness: the bug class WEDGES and most chunks
   call `status`, so a counted check inside a chunk is unreachable in exactly
   the run it exists for. Measured cost ~15 ms for both files; a violation
   refuses with the offending function named, before the suite's own banner.
   A script under test with no guard in it prints one note and the leg stands
   down -- a leg that cannot run has not passed.
2. **A self-declaring marker** -- `# awk-locals: fixture` on the header line of
   awk that is undeclared on purpose. The leg drops exactly those header lines
   from the copy it scans, so the exemption is line-scoped. The marker is read
   by the LEG, never by the scanner, which is what keeps the fixture `.awk`
   files the chapter writes red.
3. **The counted checks** (11 new): the raw scan of the suite file is red and
   names exactly as many functions as the file marks (so no marker is idle),
   the leg is green over both scripts once they are subtracted, and a planted
   copy -- one line, `natkey`'s local list minus its loop index, in the file's
   one unmarked awk function -- refuses BEFORE the banner prints. The extraction
   range rule that both the leg and the chapter need now has one implementation
   rather than two copies.

Measured: 1513 checks passed, 2 skipped, identical under `--jobs 1` and the
parallel dispatcher; the eight `done` legs green, 2211 tests pass, 2 ignored.
Probed by hand in both directions -- a `task.sh` copy with `natkey`'s `i`
removed refuses the suite in the prelude naming it, and a copy with the guard
renamed away prints the stand-down note and runs on.
