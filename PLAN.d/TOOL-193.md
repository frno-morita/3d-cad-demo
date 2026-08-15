### TOOL-193 -- georef.rs: document the seeded RH2000<->RHB70 0.0 offset as deliberately approximate (decimetre-class), not an identity. The comment claims a Lantmäteriet-declared identity; nationally the systems differ by a spatially varying amount (~+0.2 m in the Stockholm area, RHB70 below RH2000), and a constant per pair is the right architecture at site scale -- but the seeded zero must read as 'approximate, acceptable at drawing scale', not exact. One paragraph; no mechanism change. 2026-08-14 math committee (heightfield/geodesy seat) ... done 2026-08-15

Filed by parhelion.20260814-175830-542 on 2026-08-14 via `task.sh file` (TOOL-98).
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
