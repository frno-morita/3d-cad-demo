### TOOL-129 -- Heightfield tessellation CLIPS boundary cells to the loop instead of keeping them whole: F9a's conservative whole-cell rule means a boundary not aligned to the grid renders a skirt outside the face's loop (the mesh stays watertight but over-covers). Clip kept cells against the pcurve rings in (x, y) and emit the clipped polygons, so an imported terrain boundary renders its own edge rather than the nearest cell edge -- matters the day F9b imports a survey whose boundary is not grid-aligned. F9a's own advice (resample boundaries to the grid at import) makes this a quality row, not a correctness one

Filed by ragnarok.20260813-120812-cda on 2026-08-13 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** What you hit, in which file, at which line. This is what
stops the row being re-litigated as speculation later.

**Interaction recorded by TOOL-128 (2026-08-13, zenith):** that row's refined
topological fan (`Topology::heightfield_loop_fan_volume`,
`crate/src/kernel/topo/topology.rs`) selects cells by the *same* conservative
whole-cell rule tess uses today, so topological and mesh volume agree. The
moment this row clips boundary cells in tess, the two diverge again at a
non-grid-aligned boundary — the topological fan will still sum the whole
cells. TOOL-128 does not own `tess.rs` and could not clip the fan to match;
whoever lands this row must either clip `heightfield_loop_fan_volume`'s kept
cells against the same pcurve rings, or accept and document the (smaller,
boundary-only) disagreement. The signed-volume test
`a_heightfield_topped_solid_measures_the_bilinear_volume_not_the_flat_top`
uses a grid-aligned loop and stays green either way.

**What done looks like.** The observable condition, not a vibe.

**What it must not do.** Ownership boundaries, invariants in play, and any
design already ruled out, so the next agent does not re-derive it.

**The extension it leaves room for (D12).** If D12 applies, named explicitly;
if you cannot name one, the simpler design wins and this section says so.
