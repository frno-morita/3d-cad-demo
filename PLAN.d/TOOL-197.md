### TOOL-197 -- Contour/stride independence contract test: contour_heightfield output must be bit-identical whether the Site's DisplayStride is 1 or 64 -- today 'contours read the sample grid, never the display mesh' is a module comment; make it an asserted contract so TOOL-146's re-tessellation can never feed back into contour extraction (a contour that changes shape as the camera moves is the failure mode). 2026-08-14 math committee (heightfield + comp-geom seats)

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
