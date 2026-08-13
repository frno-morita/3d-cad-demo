### TOOL-128 -- Topology::signed_volume refines a non-planar face's fan: the chord polygon of a heightfield face is its four corners, so the topological volume of a heightfield-topped solid reads the FLAT-top value while tess.rs's mesh measures the bilinear truth -- two volume answers disagree where validate and tess each pass their own (measured in F9a's fixture: 1.0 vs 1.25 m3). The D12 note at Topology::signed_volume already reserves a per-face refinement step 'the day a curved Surface variant exists'; this is that day. Walk each heightfield face's cells as the fan polygons (the samples are the surface), keeping one shell-local origin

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
