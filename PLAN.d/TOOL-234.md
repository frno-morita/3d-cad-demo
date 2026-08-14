### TOOL-234 -- Re-anchor the 21 frozen citation findings in PLAN.d/TOOL-205..211.md: each cites a file:line in a live section (D24 forbids it -- line numbers rot). Convert each to its file#anchor form (the enclosing fn/struct), so 'done' stops reporting 21 findings every agent is tempted to --force past. Mechanical, no code change. ... done 2026-08-14

Filed by keogram.20260814-212939-428 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `./scripts/check_citations.sh` (run inside every
`task.sh done`) reports 21 `frozen` findings, every one in
`PLAN.d/TOOL-205.md` (3), `TOOL-206.md` (6), `TOOL-207.md` (1),
`TOOL-208.md` (3), `TOOL-209.md` (2), `TOOL-210.md` (2) and `TOOL-211.md`
(2): citations of the *file-colon-line* form — a component file with a line
number or a line range after the colon — a **line number in a live
section**, which D24 forbids because lines move and the rot is invisible.
None of the seven rows is claimed, so the findings sit there until their
claimers (or this row) clear them — and every agent's `done` reports them
meanwhile, normalising `--force` as the way a green tree looks.
`keogram.20260814-212939-428` (TOOL-223) had to force past them to land a
clean row, which is the exact conditioning D24's checker exists to prevent.

**What done looks like.** Each of the 21 citations is rewritten to its
`file#anchor` form — the enclosing `fn`/`struct`/`mod` the lines belong to
(two locations want two anchors, not one citation carrying two line
numbers) — and `./scripts/check_citations.sh` reports `0 finding(s)`. The
meaning of each citation is preserved: the anchor must name the same item
the line range did.

**What it must not do.** Touch the cited *code* — the anchors are prose,
and the code files are owned by their rows (TOOL-205..211 themselves
included, all unclaimed but not this row's). Does not waive the findings
(`.aurora/waivers`): a waiver hides the rot, the fix removes it. Does not
edit the rows' `.aurora/tasks.d/*.tsv` entries.

**The extension it leaves room for (D12).** None — this is a one-time
cleanup; the simpler design wins.
