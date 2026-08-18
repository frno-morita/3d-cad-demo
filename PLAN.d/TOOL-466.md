### TOOL-466 -- Fix culled-slot uniform staleness: slots are assigned by position in the CULLED list while the uniform cache key excludes camera/membership -- orbit one object out of the frustum and every survivor after the gap draws with its predecessor colour/terrain flags (contour rings on a house); slot by stable draw_order ordinal (capacity is already sized for ALL objects), culling skips draws instead of renumbering; repro test with distinct colours (perf seat, 2026-08-18 committee)

Filed by svalbard.20260818-060709-493 on 2026-08-18 via `task.sh file` (TOOL-98).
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
