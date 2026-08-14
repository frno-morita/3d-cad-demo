### TOOL-201 -- Record the FlatEdge arc-arm precondition checklist at the D12 seam (the FlatEdge doc), so curved-profile traversal authors do not rediscover them mid-implementation: (1) arc-arc and arc-segment crossing predicates under the same three-valued Crossing discipline with the join-margin straddle, roots in closed form (circle-line, circle-circle) classified against both bounded domains; (2) point-to-arc distance (project onto circle, clamp to sweep) with segment_distance's NaN-fails-closed convention; (3) the ring_self_crosses adjacency skip must be RE-DECIDED as semantics when arcs land (an arc and a segment sharing an endpoint CAN straddle cleanly -- the skip is provably structural for Segment/Segment only, and its comment must cite that structural fact, not a measurement); (4) winding: the signed-angle sum needs the arc's sweep plus chord correction, with the band test measuring point-to-arc; (5) flatness asserted at flat_edges construction, the single choke point. Doc-only. 2026-08-14 math committee (comp-geom seat) ... done 2026-08-14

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
