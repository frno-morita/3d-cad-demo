### TOOL-301 -- task.sh lint wave leg: flag wave[id] <= wave[dep] when id has deps, matching the max(dep)+1 derivation the file command enforces -- today lint fires only on < so a row sitting exactly at its dep's wave passes while violating the rule filing enforces

Filed by panel on 2026-08-16 via `task.sh file` (TOOL-98). Depends on
TOOL-299 because both own scripts/task.sh (the lint overlap leg ordered it).

**The evidence.** The file command derives a minted row's wave as
`max(dep waves)+1` when deps exist (the derivation in `task.sh`, ~7710);
the lint wave leg fires only when `wave[id] < wave[dep]` (~2199). A row
sitting exactly AT its dep's wave -- TOOL-290 (0, dep TOOL-289 w0),
TOOL-293 (0, dep TOOL-291 w0), TOOL-297 (37, dep TOOL-296 w37), all born
that way in 54f9af3 -- violates the derivation rule while passing lint.
Either the rule is the invariant (then lint should check `<=` for rows
with deps) or the lint leg is (then `file`'s `+1` is ceremony). The
derived board order sorts by wave ascending, so a same-wave row rides
level with its own prerequisite in `status`/`next` -- misleading exactly
the agent picking the next claim.

**What done looks like.** The lint wave leg reports a finding for any
not-done row with deps whose wave is not strictly greater than every
dep's wave (wave[id] <= wave[dep]), with the same finding text shape as
today's `<` case; a selftest case (a fixture row at its dep's wave) proves
it; the three known offenders are fixed separately by TOOL-300's recompute,
so this row lands on a clean board and its own lint run stays green.

**What it must not do.** Do not change the derivation rule, the display
sort, or what `state_of` computes -- runnability reads deps, never waves,
and this row is a lint leg only. Do not flag done rows (history is
evidence, not findings) -- match the existing leg's row filter. Do not
touch `task_selftest.sh` beyond adding the fixture, and do not fix the
data: TOOL-300 owns the data, this row owns the check.

**The extension it leaves room for (D12).** None -- the two wave checks
agreeing is the end state, not a seam.
