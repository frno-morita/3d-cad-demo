### TOOL-403 -- done on an ALREADY-DONE task short-circuits without re-running the gate, so edits made after the first green done ride the finishing commit ungated: measured 2026-08-17 in TOOL-393, where AGENTS.md prose and two selftest pin fixes landed with no gate run behind them (the second done printed only "'TOOL-393' already marked done"). Either re-run the gate when the tree has changed since the marker, or refuse with that sentence -- silence reads as a pass

Filed by keogram.20260817-180141-cf7 on 2026-08-17 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** What you hit, in which file, at which line. This is what
stops the row being re-litigated as speculation later.

**What done looks like.** The observable condition, not a vibe.

**What it must not do.** Ownership boundaries, invariants in play, and any
design already ruled out, so the next agent does not re-derive it.

**The extension it leaves room for (D12).** If D12 applies, named explicitly;
if you cannot name one, the simpler design wins and this section says so.
