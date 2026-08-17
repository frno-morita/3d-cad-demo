### TOOL-347 -- lint burn block: cap or age-out the printed list (e.g. 20 rows or 30 days) with a '+N older burns' summary line -- the record is permanent by design (TOOL-52/80) but print-all-forever scales linearly against a D18 block every session pastes; the burn's distinguishing purpose fades once an id is weeks old … done 2026-08-17

Filed by verify.20260816-user-ordered on 2026-08-16 via `task.sh file` (TOOL-98).
User-ordered: "the burned list bothers me."

**The evidence.** `scripts/task.sh` ~line 2526: the `nburn > 0` branch of the
lint awk prints every burn record in `BURN_TABLE`, unfiltered and uncapped.
The records live at `refs/aurora/burns/<id>` on the board and only grow.
On 2026-08-16 the block printed ~30 lines (22 idea burns + 8 tool burns +
one unfiled reservation), the bulk of them "refused before the write: idea
text past 500 chars" and duplicate-mint bookkeeping from 2026-08-12..16.
The block rides the D18 queue report, which every session pastes verbatim
into its final message (AGENTS.md), so its length is paid by every session
forever, not by the session that burned. The code comment at the branch
states the design: "recorded, so never a finding and never owed a waiver --
but never silent either. The number stays taken for good (TOOL-52), and a
reader who cannot see the burn cannot tell it from a reservation nobody has
got to yet." That purpose -- distinguish a permanent skip from a pending
reservation -- is served by the most recent burns; a burn from weeks ago has
already been seen by every session that will ever act on it.

**What done looks like.** `task.sh lint` prints a bounded burn block: either
the N most recent burns (N ~ 20) or burns younger than T days (T ~ 30), plus
one summary line of the shape "+M older burns recorded (refs/aurora/burns/*)"
so the count stays honest. The full records remain on the board untouched
and remain queryable (`git ls-remote $BOARD_REMOTE 'refs/aurora/burns/*'`).
The same-day "unfiled reservation(s)" block is unaffected -- it is the
mid-flight signal, not the history.

**What it must not do.** Do not delete, rewrite, or stop reading burn records:
TOOL-52 (ids never reused) and TOOL-80 (a burn is permanent and single) bind.
Do not touch the gapless-id check or `scan_landed_ids`; a burn whose id never
landed must still keep its number taken. Do not convert burns into findings
or waivers. The change is display-only, inside the lint awk's `nburn` branch.
Ownership: scripts/task.sh -- this row is the SIXTH live row on that file
(TOOL-299/301/328/338/346 + this); the claimer should add dep edges against
whichever of those are still live when claimed, per the overlap lint's own
advice, rather than pretend the pile is empty.

**The extension it leaves room for (D12).** The cap/window parameters (N, T)
should be named constants at the top of the branch, not literals inline --
the queue's growth rate is the thing being tuned, and the next adjustment
must be a one-line edit, not a redesign. No other extension is visible;
the simpler design (one display filter) wins.
