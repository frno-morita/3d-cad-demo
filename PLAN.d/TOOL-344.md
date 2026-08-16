### TOOL-344 -- Repair the done-blocking citations leg: anchor the 42 frozen D24 line-number citations across 12 landed PLAN.d briefs (TOOL-292/304/315/317..325) that make scripts/check_citations.sh -- and therefore every task's done gate -- fail on the pristine tree (verified 2026-08-16 via git stash at 4dc2e9e). Converts file.rs:LINE to file.rs#anchor in live sections; no code change. Deps TOOL-299+TOOL-304 so those available tasks anchor their own briefs first rather than collide with a repair edit. Blocks the whole board: no task can done until this lands. IDEA-279, IDEA-256.

Filed by airglow.20260816-122139-da6 on 2026-08-16 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `scripts/check_citations.sh` (the citations leg `task.sh
done` runs) reports 42 `frozen` findings — a live section citing
`file.rs:LINE`, which D24 forbids — across 12 landed briefs:
`PLAN.d/TOOL-292.md`, `PLAN.d/TOOL-304.md`, `PLAN.d/TOOL-315.md` (5),
`PLAN.d/TOOL-317.md` (4), `PLAN.d/TOOL-318.md` (2), `PLAN.d/TOOL-319.md` (3),
`PLAN.d/TOOL-320.md` (2), `PLAN.d/TOOL-321.md` (2), `PLAN.d/TOOL-322.md` (4),
`PLAN.d/TOOL-323.md` (6), `PLAN.d/TOOL-324.md`, `PLAN.d/TOOL-325.md`.
airglow.20260816-122139-da6 verified the leg fails identically with the
working tree stashed at base `4dc2e9e`, so the breakage is landed work, not
any session's in-flight edit — and `task.sh done` refuses every claim on the
board while it stands (TOOL-330's session measured it; IDEA-279 records it).
The class is TOOL-299's: briefs written by claimless evaluation passes whose
citations no gate checked at filing time (the two bulk landings named in
TOOL-299's own title, TOOL-286..296 and the TOOL-315..325 math pass, are the
rows above).

**What done looks like.** `scripts/check_citations.sh` exits clean (0
`frozen` findings) on the pristine integration tip, and `task.sh done` on an
otherwise-green claim passes its citations leg. Every converted citation
still resolves — a line number becomes the enclosing item's anchor in
D24's `name#anchor` form, or the bare file when the target is a module
header with nothing to name; two locations become two anchors, never one
citation carrying two spans.

**What it must not do.** Doc-only, confined to the 12 named `PLAN.d` files —
no Rust source, no `scripts/check_citations.sh` (the checker is right; the
citations are wrong, and relaxing the leg is a D24 decision for the user,
not this row). Do not reword the briefs' substance: the conversion is
mechanical. The four deps are ordering, not work to race: TOOL-299 and
TOOL-304 own cited briefs and anchor their own live lines if claimed first;
TOOL-315 and TOOL-316 own `PLAN.d` at directory granularity, which is why
lint ordered this row behind them. A claimer finding any dep done re-bases
and converts what is left rather than editing under a live claim.

**The extension it leaves room for (D12).** None — a mechanical repair of
frozen citations to the D24 form that already exists. The preventative half
(refusing the class at filing time) is TOOL-299's, deliberately not folded
in here: this row unblocks the board, that one stops the recurrence.
