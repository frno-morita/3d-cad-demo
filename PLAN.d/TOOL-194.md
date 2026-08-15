### TOOL-194 -- Doc: state the mesh/volume boundary-cell contract as conservative-direction agreement, not value agreement. heightfield_loop_fan_volume selects whole cells by ring_contains(centre).unwrap_or(true) while tess clips cells exactly against the ring half-planes; for a diagonal boundary the two genuinely differ at O(cell) -- both conservative, in the same direction, and nothing compares the numbers, but topology.rs's comment overclaims that 'the mesh and the topological volume agree on a boundary cell'. Two sentences. 2026-08-14 math committee (heightfield seat) … done 2026-08-15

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
