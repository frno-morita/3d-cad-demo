### TOOL-256 -- cmd_done: per-finding attribution for red legs in the primary checkout -- a citations-leg red whose findings all sit in files the finisher does not own still prints the 'Other agents hold claims' block naming six innocent live claims (measured 2026-08-14, TOOL-229 docs-only --force); filter blame_context by the findings' files (IDEA-255, triaged 2026-08-15) ... done 2026-08-15

Filed by solstice.20260815-081515-fec on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `cmd_done` calls `blame_context` (`scripts/task.sh#blame_context`)
**The evidence.** `cmd_done` calls `blame_context`
(`scripts/task.sh#blame_context`)
on a red attributable leg in the primary checkout, and `blame_context`
prints every live claim and its files with no filter against the leg's actual
findings. Measured 2026-08-14 on TOOL-229 (a docs-only row): the citations
leg went red on 21 PLAN.d briefs landed by other sessions (TOOL-205..211),
and the clean-tree finisher read a red gate plus six innocent names, then
had to `--force` past other agents' lines. IDEA-255 (triaged 2026-08-15).
TOOL-230 (the dep) repairs today's 21 findings; the attribution gap survives
it and prints the same misleading block at the next landed-red brief.

**What done looks like.** On a red attributable leg, the neighbour block is
filtered to claims whose `files:` column intersects the files the leg's
findings actually name; a red leg whose findings touch no live claim's files
says so in one line ("no live claim owns the red findings -- this is landed
work, not a neighbour") instead of listing names. The `--force` guidance is
unchanged. A selftest case covers the landed-red-brief shape: findings all in
files no live claim owns, block absent or explicitly empty.

**What it must not do.** Do not change what `blame_context` prints when the
intersection is non-empty — the named-claims block is the shared-tree
attribution TOOL-47 built and is correct when it is true. Do not weaken the
citations leg or make landed-red findings pass; attribution is the defect,
not the gate. Per the dep: land after TOOL-230, whose brief rewrite changes
the citations leg's current output shape this row's selftest asserts against.

**The extension it leaves room for (D12).** A per-finding owner map (finding
-> landed commit -> author session) is the named extension the filtered block
leaves room for without building: once findings carry owners, "fix the row,
not the lint" can name the row. The filter seam introduced here (findings'
file set vs claims' file sets) is where it would hang.
