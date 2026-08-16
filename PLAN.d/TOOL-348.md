### TOOL-348 -- task-coordination skill rule 7: name the PLAN.md-only overlap exemption (TOOL-328 shipped it) -- the rule still reads 'every pair of rows sharing a file is ordered', which is now false for exactly one file

Filed by noctilucent.20260816-153159-dba on 2026-08-16 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `.opencode/skill/task-coordination/SKILL.md`, rule 7 (the
paragraph beginning "A row you add or edit must leave `./scripts/task.sh lint`
clean. It reads the coordination files and checks ... that every pair of rows
sharing a file ... is ordered by a transitive dependency path"). Since TOOL-328
landed (2026-08-16), that sentence is false for exactly one file: the overlap
leg exempts a pair whose ONLY shared file is PLAN.md (append-only edits by
convention, merge=union, land-replay regate). The same sentence shape also
appears in the task-proposal skill's "rule that causes real damage" section;
that file was not in TOOL-328's ownership either, and this row covers whichever
of the two the claimer finds still stating the unqualified rule (both, if both).

**What done looks like.** Every skill sentence stating the unqualified
"every pair of rows sharing a file is ordered" rule names the PLAN.md-only
exception in one clause (e.g. "...sharing a file -- PLAN.md excepted, whose
append-only edits the leg no longer orders (TOOL-328) -- is ordered ...").
Doc-only; the lint behaviour is already shipped and selftest-pinned, so nothing
here changes any check.

**What it must not do.** Must not weaken the rule for any other file, and must
not re-litigate the exemption (its design comment lives in scripts/task.sh at
the pair loop; the selftest pins both the exempt shape and the still-finding
shape). Must not touch the scripts: TOOL-328 owns that change and it landed.

**The extension it leaves room for (D12).** None -- a doc sync.
