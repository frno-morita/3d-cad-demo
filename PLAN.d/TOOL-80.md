### TOOL-80 — `mint burn` records an intentional burn; lint stops demanding next-day waivers

**Evidence.** A minted id that cannot be filed burns with no way to say so on
the day it happens: `scripts/task.sh#cmd_mint` writes the reservation ref, and
lint's mint-records pass (`scripts/task.sh#mint-stale`) treats a same-day
record as pending and anything older that no coordination file names as a
`mint-stale` FINDING — while a waiver written on the mint's own day matches no
finding and is itself stale-waiver red. Measured 2026-08-11:
airglow.20260811-082751-87a minted TOOL-70/71/72 for two wasm_api defect rows
it could not file (new rows there needed dep edges into TOOL-56/SETUP-3's row
files while `.aurora/tasks.d` sat inside TOOL-68's live claim), declared the
burn in its session log, and had no way to record it — lint goes red on
2026-08-12 for whichever uninvolved session runs it first. Eighth occurrence
of the shape: five `idea-gap` burn waivers already stand in `.aurora/waivers`,
and TOOL-81 exists only to absorb this instance by hand.

**What done looks like.**

1. `task.sh mint burn <id> <who> -- <reason>` (exact surface yours; `mint
   task|idea|decision` stays untouched) records the burn — who, when, why —
   against the reservation on the board, atomically. If appending to the
   existing ref record fights D73's ref model, the fallback design is making
   a `mint-stale`/`idea-gap` waiver written on the mint's own day legal
   rather than stale. Pick ONE mechanism and note the choice in this brief
   when done.
2. From the day after, lint reports a burned reservation as burned (a
   queue-block note at most), never as `mint-stale`; an unburned stale
   reservation still finds exactly as today.
3. Burning an id a coordination file already names is the error case:
   refuse, name the file.
4. Same-day behaviour unchanged: pending mints still list in lint's queue
   block.
5. Rider (same two files, ~one line each): a `selftest` case in the dispatch
   table execing `scripts/task_selftest.sh` — the repo's prose habit is
   `task.sh selftest`, which today prints usage and exits 2 (2026-08-11
   orchestration evaluation, F4).
6. Selftest: a burned id never reads mint-stale; an unburned stale one still
   does; burning a filed id refuses; `task.sh selftest` runs the suite.

**Must not.** Never reuse a burned number — ids stay burned for good
(TOOL-52). Do not delete reservation refs: the burn is a record about the
reservation, not its removal. Do not make `done` gate on lint (advisory by
design, TOOL-7). If TOOL-81's waivers were pasted before this lands, they
must stay legal — a burn recorded for an already-waived id must not flip
those waiver lines to stale-waiver findings; handle the waived-and-burned
case explicitly.
