### TOOL-382 -- Hydrate PLAN.md: cut the Parallel-development section's done-era prose (SETUP-1/2 checklist, the stale critical-path/notes bullets pre-dating D70, the retired RECUR-IDEAS mechanism) and the superseded D8-D25 long-form decision rows into an appendix or PLAN.d history file, keeping the live table rows with their Superseded-by tails -- PLAN.md is 4248 lines / 456 KB and the parallel-dev block alone is ~2100 lines of tombstones an agent reads before any claim; D32/D68's freeze-not-delete precedent governs, and every citation INTO the moved text must re-point or go with it (check_citations.sh gates PLAN.md) … done 2026-08-17 (`zephyr.20260817-080419-200`)

Filed by ember.20260817-075552-faa on 2026-08-17 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** Measured 2026-08-17 on a quiet tree: PLAN.md is 4248
lines / ~456 KB, and an agent re-reads it (or large parts of it) at the
start of every claimed session. Two blocks are pure tombstone. (a) The
`## Parallel development (multi-agent)` block, PLAN.md:2145-4239 —
~2095 lines, nearly half the file — of which the "Before forking agents"
SETUP-1/2 checklist (both done 2026-08-05), the "Notes on the non-obvious
tasks" bullets (written against the pre-D70 hand-kept order they
criticise; several rows named are long done), and the entire retired
RECUR-IDEAS mechanism (PLAN.md:2238 onward, "mechanism retired
2026-08-08") are history teaching no live rule. (b) The D8-D25 long-form
decision narratives (PLAN.md:340-572, ~234 lines): D8/D9 are the only
`### D<n>` subsections in a log that is otherwise flat `| D<n> |` table
rows; D35/D45/D54/D56/D59 all carry terminal "Superseded by D75" tails
whose rule now lives entirely in D75's row and AGENTS.md. A fresh agent
reading the decision log cannot tell which prose still binds without
reading every tail.

**What done looks like.** PLAN.md shrinks measurably (order of ~1500-2500
lines) with zero loss of live rule: the cut text lands verbatim in a
history file (`PLAN.d/history-parallel-dev.md` or a frozen appendix
named in the change), the live `| D<n> |` table rows keep their one-line
decision statements and their Superseded-by pointers, and
`scripts/check_citations.sh` runs green on the result — every citation
INTO the moved text is either re-pointed at its new home or moves with
it. The `## You are here` orientation, the live roadmap phases, and the
non-superseded decision rows are untouched. AGENTS.md gains at most one
pointer line where it today sends a reader into the cut prose.

**What it must not do.** Do not delete history — D32 (BASELINE.md) and
D68 (SESSIONS.md) set the freeze-not-delete precedent: the text moves,
dated, and says at its new home why it left. Do not touch the decision
log's flat table rows' decision TEXT (the bolded one-liners) — those are
the live rules; only the long-form rationale moves. Do not renumber any
D<n> or reword any Superseded-by tail. Do not edit any row file,
brief, or code comment that cites the moved PLAN.md lines without
re-pointing the citation in the same change (TOOL-378's mover rule).
PLAN.md is nobody's `files:` column here per the PLAN.md-only exemption
(TOOL-328), so no dep edge is owed — but the change is one session's,
on a quiet tree or under a claim.

**The extension it leaves room for (D12).** The same hydration pattern
will eventually apply to the done-phase narrative (Phases 0-4 checklists
once their phases close); naming the history file's convention now
(one `PLAN.d/history-*.md` per retired era, never deleted) means the
next cut has a home and does not re-litigate the precedent.
