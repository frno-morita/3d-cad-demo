### TOOL-362 -- Recompute the 15 live rows still sitting at or below a dep's wave, TOOL-301's measured residue: 309 (dep 307), 315 (316), 316 (300), 320 (314), 324 (311), 326 (317), 329 (301, whose dep is now done-superseded), 335 (334), 337 (317), 344 (299/304/315/316), 346 (344), 348 (328). Recompute each from max(dep wave)+1 with no content, deps or files edits; cosmetic sort-order truth only, runnability is untouched, and TOOL-340 deletes the column this sweeps ... done 2026-08-16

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

**What shipped (zodiac.20260816-192915-4ef, 2026-08-16).** Seven of the twelve
rows recomputed: 309 (1->2), 324, 326, 329, 335, 337, 348 (all 0->1). Field 2
only -- id/deps/files/title verified byte-identical per row, and `lint` finds
the same six findings as before the edit (five `scripts/task.sh` overlaps, one
stale pin; none of them this row's). 315 and 316 landed **done** between filing
and claim, so they were left alone: a done row sinks regardless (D70), so its
numeral has no display cost to buy.

**The three rows deliberately NOT swept, and why the files column is the
reason.** A recompute cascades along dep edges, and two of the twelve have
dependents on the far side of this row's ownership boundary:

- **320 (3->4) was skipped as net-zero.** Its dependent TOOL-359 (w4, dep 320)
  is true only while 320 is 3. Moving 320 makes 320 true and 359 untrue --
  measured over the whole graph, 22 true rows before, 22 after. A same-count
  edit whose only effect is relocating the inaccuracy onto a row this claim may
  not touch is not an improvement, so 320 keeps its numeral.
- **344 (0->1) and 346 (0->2) were skipped because the chain cannot stop at
  the boundary.** 346 deps 344, so the two move together or 346 lands *below*
  its own dep; and 346's dependent TOOL-363 (w0, filed after this row) then
  sits strictly below w2 -- which is the one shape the wave lint leg actually
  reports (`scripts/task.sh#awk_lint_body`: strictly-less only, level is
  silent). Sweeping the
  pair buys +2 true rows and costs a **new lint finding** on a row outside the
  files column, which "What done looks like" above forbids. Left intact.

The residue is therefore {320, 344, 346} inside this column and {359, 363}
outside it, all of them level-with-dep and none of them a lint finding. **This
is the argument for TOOL-340, not a gap to re-file**: a files-column-scoped
recompute of a derived cache cannot close, because the cascade frontier does
not respect ownership. TOOL-340 (deps 328/329/338/362 -- three of them claimed
as this landed) derives the wave on read and deletes the column, which retires
the residue and this whole row's class with it. Do not file another hand-sweep
row: a task row owning these five `.tsv` files would itself overlap TOOL-340's
`.aurora/tasks.d` with no dep path either way -- a lint finding, filed to fix
a lint finding.
