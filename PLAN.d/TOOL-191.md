### TOOL-191 -- carrier.rs: pin Heightfield::search_nearest_parameter's local-foot contract on a sawtooth grid. The Newton foot is local to the seeded cell (documented) and the bilinear surface is C0 not C1 at cell boundaries, so a lateral query across a ridge can converge to the seeded cell's boundary clamp point -- silently Some, though not even a stationary point. Assert the documented behaviour on a column-alternating 0/h grid: convergence within SEARCH_TRIALS to the perpendicular foot within Tolerance::linear when the seeded cell contains the global foot, including a foot pinned on a cell boundary; and state in distance_to_point's doc that for a point displaced laterally past a ridge the answer is the seeded cell's own foot (a global-nearest variant, if ever needed, is a NEW method per D12, not a widened contract). 2026-08-14 math committee ... done 2026-08-14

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
