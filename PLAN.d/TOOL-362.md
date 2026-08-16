### TOOL-362 -- Recompute the 15 live rows still sitting at or below a dep's wave, TOOL-301's measured residue: 309 (dep 307), 315 (316), 316 (300), 320 (314), 324 (311), 326 (317), 329 (301, whose dep is now done-superseded), 335 (334), 337 (317), 344 (299/304/315/316), 346 (344), 348 (328). Recompute each from max(dep wave)+1 with no content, deps or files edits; cosmetic sort-order truth only, runnability is untouched, and TOOL-340 deletes the column this sweeps

Filed by borealis.20260816-184929-88d on 2026-08-16 via `task.sh file` (TOOL-98),
as TOOL-301's user-directed follow-up: TOOL-301 was done-superseded into
TOOL-340, and this sweep is the interim data hygiene its close-out measured.

**The evidence.** Measured 2026-08-16 in TOOL-301's workspace: 15 live
not-done rows carry a stored wave not strictly greater than a dep's --
TOOL-309 (w1, dep TOOL-307 w1), 315 (w0, dep 316 w0), 316 (w0, dep 300 w0),
320 (w3, dep 314 w3), 324 (w0, dep 311 w0), 326 (w0, dep 317 w0),
329 (w0, dep 301 w0 -- now done-superseded), 335 (w0, dep 334 w0),
337 (w0, dep 317 w0), 344 (w0, deps 299/304/315/316 all w0),
346 (w0, dep 344 w0), 348 (w0, dep 328 w0). TOOL-300's sweep recomputed the
eight rows filed before it; every row above was filed after, mostly by
evaluation passes hand-writing wave 0. The cost is display truth: the D70
sort rides the numeral, so a same-wave row presents level with its own
prerequisite in `status`/`next` -- the misdirection TOOL-287's "wave 36"
already caused once.

**What done looks like.** Every row in the files column carries
max(dep wave)+1 recomputed from the live graph at claim time (re-measure:
rows above may have landed, and new offenders may exist -- the claimer
recomputes the set, not just this list). No content, deps, files or title
edits ride the recompute. `./scripts/task.sh lint` shows no new findings.

**What it must not do.** Do not "fix" runnability -- there is nothing to
fix: `unmet_deps` reads deps, never waves. Do not reorder rows by hand to
match a preferred schedule; the number is derived, never chosen. Do not
touch rows outside the files column; do not touch TOOL-340's migration
prep. TOOL-340 deletes this column outright, so this row buys honesty for
the interim only -- priced accordingly (minutes, not a redesign).

**The extension it leaves room for (D12).** None -- the column's deletion
(TOOL-340) is the end state, and this sweep is deliberately the last
hand-recompute the board should ever need.
