### TOOL-501 -- Run-mode menu row 5 'Refresh ROADMAP.md' + roadmap-refresh skill (user-ordered 2026-08-18): the skill wraps ROADMAP.md's own 'How to regenerate' procedure in the claim discipline (a refresh run files a one-off row owning ROADMAP.md and lands it); recommendation rule never picks the row; CREATES .opencode/skill/roadmap-refresh/SKILL.md, a new path the files column cannot list … done 2026-08-18

Filed by scribe.20260818-070725-dec on 2026-08-18 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** Asked at the close of TOOL-499's session (2026-08-18)
whether an opening-menu option existed to regenerate `ROADMAP.md`: it did
not. `.opencode/run-mode.md` presented four rows; the nearest, "Show
roadmap", is read-only by design (TOOL-386) and never touches the file; and
ROADMAP.md's "How to regenerate" section was reachable only by a typed
order that happened to name it. The user ordered the wiring.

**What done looks like.** `.opencode/run-mode.md` presents five rows, the
fifth "Refresh ROADMAP.md", never picked by the deterministic
recommendation rule, with an "On the answer" branch that loads the new
`.opencode/skill/roadmap-refresh/SKILL.md`. That skill wraps ROADMAP.md's
own procedure in the claim shape: file a one-off row owning `ROADMAP.md`
(the file exists in HEAD, so the claimless `file --land` route refuses it —
a claim is the only clean landing), `start`, regenerate, append exactly one
snapshot-history row, full AGENTS.md close. `ROADMAP.md` § "How to
regenerate" names the menu row.

**What it must not do.** The skill must not duplicate the procedure's
content — ROADMAP.md stays the single source, the skill is the
orchestration wrapper, and the skill says which wins on disagreement. The
menu row must never be auto-recommended: user-ordered refresh IS the
maintenance model TOOL-499 recorded. The refresh session takes no second
task, edits nothing beyond `ROADMAP.md`, and never re-derives graph numbers
by hand (TOOL-385).

**The extension it leaves room for (D12).** None claimed — the skill is a
thin wrapper by intent; any future roadmap computation belongs in
`task.sh roadmap` (TOOL-386's one-derivation rule), not in this skill, and
the section says so. The simpler design wins.
