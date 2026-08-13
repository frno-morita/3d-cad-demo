### TOOL-135 -- classify() never returns Site: the D50 shape heuristic answers Wall/Slab/Generic from footprint+sweep, and F9c's Site variant is unreachable from it -- a terrain-shaped solid (large flat grid) classifies as Slab today. Decide deliberately whether an authored terrain ever classifies as Site (likely never -- Site is for imported ground, which arrives Derived via F9d, not swept), and if so whether classify needs a third measurement; if never, pin that as a tested invariant so a later reader does not treat the absence as a gap

Filed by kimik3.20260813-160316-af2 on 2026-08-13 via `task.sh file` (TOOL-98).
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
