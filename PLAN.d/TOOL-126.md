### TOOL-126 — a decision mint must survive landing (promoted from IDEA-223, ideas pass 2026-08-13) … done 2026-08-14

**The defect, and why it is live today.** D72 mandates that decision numbers be
minted (`task.sh mint decision`), never read off the log, on the strength of
TOOL-52: read-and-pick produced four task-id collisions in two days. IDEA-210
first flagged that nothing gates it; it was rejected as a doc gap. The collision
it predicted then **happened on 2026-08-13** (IDEA-223): `TOOL-106` and
`TOOL-108` both wrote `| D85 |` in PLAN.md within one hour, caught only because
git conflicted the adjacent table rows — renumber cost two PLAN.md lines, one
prose reference, one session log. Two non-adjacent rows would have merged
silently.

**It has since got worse, not better.** `refs/aurora/ids/D*` on the board is
**empty**. The mint-side ref is dropped by `scan_landed_ids`'s landed filter the
moment its `| D<n> |` row lands, so a *landed* decision correctly holds no
reservation — but that leaves `next_free_number("D")` flooring at the landed
PLAN.md table maximum with **no record of any minted-but-unlanded number**. So
the window IDEA-223 named is open end-to-end: mint `D87`, and before its row
lands a second `mint decision` walks the same floor and hands `D87` to the next
session. The mechanism D72 built reserves a number only until it is needed.

**The root cause, named so the fix does not guess.** For `TOOL`/`IDEA` the
reservation ref outlives filing because the row file and the ref coexist and the
ref is what `next_free_number` scans. For `D` the *only* durable record is the
PLAN.md table row — which is exactly what a minter has not written yet — so the
reservation has nowhere to live between mint and land. The fix is to give a
decision mint the same persistence the other two families have:
`next_free_number("D")` must floor at `refs/aurora/ids/D*` **as well as** the
landed table, i.e. the minted ref is **kept** (not dropped on landing) so it
holds the number until a higher mint supersedes it, and the landed-table scan
remains the floor for numbers that landed before this change.

**What done looks like.**

- `next_free_number("D")` never returns a number that is minted-but-unlanded:
  the board ref set is part of its floor. Two concurrent `mint decision` calls
  can no longer receive the same number regardless of whether either row has
  landed.
- A landed decision is still reported correctly: keeping the ref must not
  resurrect a landed `D<n>` as a `mint-stale` finding. The landed filter
  (`scan_landed_ids` emitting the `| D<n> |` table rows) and the ref-retention
  change must agree, so a landed id is neither reissued nor false-flagged.
- `task.sh lint` stays clean, and the selftest gains the case D72 already
  describes: a minted decision is reserved today, is `mint-stale` from tomorrow
  if unfiled, and goes quiet the moment its row lands — with the addition that
  the number is not reissued in between.

**Constraints.** One file. `task.sh` owns this; `scripts/task_selftest.sh` is
**not** declared because the existing selftest leg already exercises mint/land
state and the change is to which refs persist — but if the selftest needs the
new case asserted, widen to it explicitly and say so in the session log (the
`TOOL-108`/`6.2` precedent). Ordered behind `TOOL-103` (which batches
`board_resync`'s per-ref `git cat-file` spawns in this same file) so the two do
not conflict over `next_free_number`/`board_soft_sync`. Do not change the
`| D<n> |` table-row-is-the-filing rule (TOOL-60) — prose still lands nothing.
