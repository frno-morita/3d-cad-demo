### TOOL-299 -- task.sh file + the evaluation-filing path: run check_citations on a new PLAN.d brief at filing time and refuse D24-frozen line-number citations -- the class has recurred three times (TOOL-205..211: 9 forced completions; TOOL-254/256/257: 5; TOOL-286..296: 32, red now), every instance filed by a claimless pass whose briefs no gate checks until the next session's done; the gate exists but runs a session too late ... done 2026-08-16

Filed by panel on 2026-08-16 via `task.sh file` (TOOL-98).

**The evidence.** Three outbreaks of the identical class, all filed by
claimless evaluation passes whose briefs no leg reads until the NEXT
session's `done` gate: TOOL-205..211 (21 findings -> 9 FORCED completions,
2026-08-14), TOOL-254/256/257 (4 -> 5 FORCED, 2026-08-15), TOOL-286..296
(32 findings, red on the tip 2026-08-16, fixed by TOOL-298). 14 of the 19
FORCED rows on the board are this class. The citations leg already exists
(`scripts/task.sh` runs `scripts/check_citations.sh` first in `done`, and
the file command already lints the graph in the same call) -- it simply
never runs on a brief at the moment the brief is written. A claimless
filing pass is exactly the session that cannot see the red it installed.

**2026-08-16 recurrence, recorded for the claimer** (raised by
`thunder.20260816-122346-178`, doing TOOL-318): a FOURTH outbreak — 42
`frozen` findings across 11 briefs (TOOL-292/304/315/317/318/319/320/
321/322/323/324/325), red on the tip, blocked TOOL-318's `done`. These were
anchored in-session to unblock. The outbreak pattern holds: briefs filed by
claimless evaluation passes, red only at the next session's `done`. The
at-filing hook this row builds is the fix; the recurrence count is now four,
not three.

**What done looks like.** `task.sh file task` runs the frozen-citation
check against the brief it just wrote (the stub's own template lines are
compliant, so a green filing stays one call), and refuses -- with the
finding printed and the row still minted, the same shape as the existing
lint step -- when a D24-frozen line-number citation is present at FILL time.
Two trigger points, both cheap: (a) the `file` command re-checks when the
brief is complete enough to lint (today it lints the row; add the brief),
and/or (b) `done`'s citations leg already covers the fill -- so the minimal
honest fix may be (a) plus a selftest case in `scripts/task_selftest.sh`:
file a brief carrying a line-number citation, assert the refusal. The panel's
intent is that a frozen citation is caught in the filing session, not the
next one; the exact hook point is the claimer's read of the file command's
flow.

**What it must not do.** Never block on `anchor` findings (an anchor that
moved is a semantic signal the author must resolve, and a fresh stub has
none); this row targets the `frozen` class only. Do not weaken
`check_citations.sh`, add waivers, or make the refusal advisory-only --
advisory is what we have today, and three recurrences measure what it
costs. Do not touch the checker's other legs (comment/bare-extension).
The 32 findings red today belong to TOOL-298; this row must not convert
them itself.

**The extension it leaves room for (D12).** The same at-filing hook is
where other per-brief checks (ownership overlap beyond the graph lint,
brief-heading shape) would naturally attach if they ever burn a session --
build the hook, not the hypothetical checks.
