### TOOL-129 -- Heightfield tessellation CLIPS boundary cells to the loop instead of keeping them whole: F9a's conservative whole-cell rule means a boundary not aligned to the grid renders a skirt outside the face's loop (the mesh stays watertight but over-covers). Clip kept cells against the pcurve rings in (x, y) and emit the clipped polygons, so an imported terrain boundary renders its own edge rather than the nearest cell edge -- matters the day F9b imports a survey whose boundary is not grid-aligned. F9a's own advice (resample boundaries to the grid at import) makes this a quality row, not a correctness one

Filed by ragnarok.20260813-120812-cda on 2026-08-13 via `task.sh file` (TOOL-98).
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
