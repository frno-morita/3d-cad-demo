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

*Hit a third way 2026-08-17 (`zephyr.20260817-080419-200`, TOOL-382):* moving
the done-era prose verbatim out of `PLAN.md` into a frozen
`PLAN.d/history-parallel-dev.md` (the D32/D68 freeze pattern) surfaced the
same leg from the mover's side. The moved D9 narrative carried a backticked
line-number citation (primitives.rs:103, whose file is gone). In `PLAN.md`'s
frozen `## Decision log` it was exempt; in the new `PLAN.d/` file — which the
gate scans as a live brief — the frozen leg fired on it, and the
`cite:unchecked` marker could **not** silence it because that marker is read
only by the source-comment half (`scan_source`), never by the plan/brief
frozen half (`scan_line_citations`). The escape used was to un-backtick the
citation to plain prose, which is a small falsification of a verbatim move.
So the gap is wider than "anchor leg has no opt-out": the **frozen** leg has
no per-paragraph opt-out in `PLAN.d/` either, and a freeze-not-delete move
into `PLAN.d/` is exactly the workflow that produces a kept-as-written
line-number citation. A fix that adds a per-paragraph opt-out honoured by
both legs in `PLAN.d/` (the `cite:unchecked` marker, or a `history:` prefix
on the file) would serve this case as well as the anchor one; the
live-claim-ownership scoping would not (the history file is claim-free).

**What done looks like.** A paragraph in `PLAN.md`/`PLAN.d/*.md` prose
carrying the literal `cite:unchecked` is skipped by BOTH plan legs of
`scripts/check_citations.sh` — the anchor scan and the frozen (line-number)
scan — at the same paragraph scope and with the same visibility (counted as
`plan-marked` in the report) that the comment half has given the marker
since TOOL-92. The checker's selftest pins both arms of every case: a
marked quote passes and is counted, its unmarked twin still fails, and the
marker does not leak into the next paragraph. The anchor leg's tree-global
scope is unchanged — an unmarked broken anchor in `## Session log` still
fails — and `task.sh done` passes its citations leg on the pristine tree
with the 12 plan paragraphs that carry the marker today counted, not
flagged. The title's other arm — scoping the leg by live-claim ownership —
is rejected in the brief's own evidence: the zephyr history-move case is
claim-free, so ownership scoping could never serve it, and TOOL-344's sweep
already cleared the 42-finding outbreak the ownership arm was sized for.

**What it must not do.** Do not scope the anchor leg by live-claim
ownership (the rejected arm above); do not exempt any file by name — the
`history:` filename prefix the evidence mentions was considered and dropped
in favour of the marker, which is greppable, paragraph-scoped, and works in
every prose file rather than only ones named for it. Do not weaken the
tree-global anchor scope the selftest pins ("a broken anchor in the session
log still FAILS" — unmarked). Do not add SESSIONS.d/ to the scan set: it is
a dated, frozen record by construction, and scanning it is a separate
decision, stated in the checker's header. Do not touch the comment leg's
existing marker semantics — this row extends the same marker to plan prose,
it does not redefine it. Confined to `scripts/check_citations.sh`; no task.sh
change was needed because the done leg and the at-filing hook both invoke
the checker, and the marker lives one level down, in the grammar.

**The extension it leaves room for (D12).** None built. The
one-marker-two-halves shape means a future half (SESSIONS.d scanning, an
ideas.tsv scan — IDEA-80's seam) inherits the escape for free the day it
joins the scan set, because the marker is checked at `buf_flush`, the one
place every paragraph passes through. Nothing else is reserved: a wider
opt-out (file-scoped, section-scoped) is the failure mode the paragraph
scope exists to prevent, not an extension to leave room for.
