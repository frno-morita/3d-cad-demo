### TOOL-80 — `mint burn` records an intentional burn; lint stops demanding next-day waivers … done 2026-08-11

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

**The mechanism, as shipped (item 1's choice).** A burn is its OWN ref beside
the reservation — `refs/aurora/burns/<id>`, written by the same create-only
CAS push every other board write uses (D67/D73) — and never an edit of
`refs/aurora/ids/<id>`. Three reasons, all of them properties of the ref model
rather than preferences: every board writer here is create-only, so a
read-modify-write force-push would be the single exception and the one place a
concurrent writer could lose an update; the reservation must survive untouched
so the number stays taken for good (TOOL-52), and rewriting it is exactly how
a burned number would get reissued; and create-only makes a double burn benign
— the second reports the first — the way a double release already is. The
fallback design (legalising a same-day waiver) was therefore not needed: the
waiver mechanism is untouched, and `mint burn` needs no waiver at any age.

`lint` reads the new namespace beside the reservations (`BURN_TABLE`, packed
into the awk as `id,by,at,reason`) and tests *burned* FIRST in both checks that
can see a reservation — the mint-records pass and the idea-gap pass — so one
record has one reading. A burned reservation is a **queue-block note**, never a
finding, at any age including the mint's own day, where "mid-flight or about to
burn" is precisely what the record denies. The waived-and-burned case is
carried by `bkeep`: a waiver line whose finding is gone *because the id is now
burned* is kept legal (it waived a real finding when it was written — it was
the only mechanism there was), and the note beside the burn says it is
redundant. Nothing deletes it for anyone.

Refusals: an id no reservation exists for (nothing to burn), an id a
coordination file names (the filing is checked first and the FILE is named,
via `filing_source_of`), and an empty reason — the record is the only thing
that will ever explain a number nobody may reuse.

**Landed with it:** TOOL-70/71/72 were burned on the board by this session
(`keogram.20260811-121604-e8f`, reasons naming airglow's 1.8 session), so lint
is green on 2026-08-12 without them — which is the no-edit completion
**TOOL-81**'s own brief describes. The rider shipped too: `task.sh selftest`
execs `scripts/task_selftest.sh`, argument and exit code passing straight
through.
