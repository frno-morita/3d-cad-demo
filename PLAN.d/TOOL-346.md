### TOOL-346 -- done's citations leg refuses on 42 D24-frozen findings in 12 landed PLAN.d briefs (TOOL-292/304/315/317..325 family) no live claim owns -- blocking an unrelated done (hit by TOOL-306): either sweep the frozen line-number citations to anchors, or teach the leg to waive findings in files no live claim owns

Filed by twilight.20260816-122433-734 on 2026-08-16 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** What you hit, in which file, at which line. This is what
stops the row being re-litigated as speculation later.

*Measured again 2026-08-16 (`moonbow.20260816-184633-869`, TOOL-306's `done`):*
the class recurred in its single-finding form — one **anchor** finding in
landed `PLAN.d/TOOL-359.md` (a bare-basename citation of draw.rs's `outline`,
where the checker wants the path form
`crate/src/geometry/draw.rs#fn outline`; a bare basename resolves no
landed `PLAN.d/TOOL-359.md` (a basename-form citation of `fn outline` in
draw.rs — `cite:unchecked`: the broken form is quoted here as evidence and
nothing in the repo carries it any more, TOOL-306's own commit repaired the
cited file — where the checker wants the
path form `crate/src/geometry/draw.rs#fn outline`; a bare basename resolves no
file) blocked an unrelated `done`. The anchor leg has **no** `--only-frozen`
landed `PLAN.d/TOOL-359.md` (the broken form was a bare-basename draw.rs
anchored at fn outline — written without backticks here because the anchor
leg reads backticked forms in PLAN.d prose as live citations with no
per-paragraph opt-out, which is itself evidence for this row; the checker
wants the path form `crate/src/geometry/draw.rs#fn outline`)
blocked an unrelated `done`. The anchor leg has **no** `--only-frozen`
per-brief scoping (that TOOL-299 form covers the frozen leg only) and is
deliberately tree-global — `check_citations.sh`'s own selftest pins "a broken
anchor in the session log still FAILS" — so a fix here must either accept the
sweep half (cheap per finding: one path-form edit, done in TOOL-306's commit
for the TOOL-359 instance) or scope the anchor leg by live-claim ownership,
which is a new design, not TOOL-299's reused one.
landed `PLAN.d/TOOL-359.md` (a bare-basename citation of the
`crate/src/geometry/draw.rs#fn outline` form with the path dropped; the
basename alone resolves no file) blocked an unrelated `done`. The anchor leg
has **no** `--only-frozen` per-brief scoping (that TOOL-299 form covers the
frozen leg only) and is deliberately tree-global — `check_citations.sh`'s own
selftest pins "a broken anchor in the session log still FAILS" — so a fix
here must either accept the sweep half (cheap per finding: one path-form
edit, done in TOOL-306's commit for the TOOL-359 instance) or scope the
anchor leg by live-claim ownership, which is a new design, not TOOL-299's
reused one.

**What done looks like.** The observable condition, not a vibe.

**What it must not do.** Ownership boundaries, invariants in play, and any
design already ruled out, so the next agent does not re-derive it.

**The extension it leaves room for (D12).** If D12 applies, named explicitly;
if you cannot name one, the simpler design wins and this section says so.
