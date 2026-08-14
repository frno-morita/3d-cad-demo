### TOOL-152 -- Section command: intersect planar-faced solids with a stored named frame (TOOL-106), emit the cut loops as PlanShapes through plan.rs' documented third source, and land them on a per-section DXF layer -- the first spend of D25's drawing-output reservation … done 2026-08-14

Filed by polaris.20260813-234030-0aa on 2026-08-13 via `task.sh file` (TOOL-98),
from a user-ordered Innovation evaluation whose full report sits in this
session's transcript. The user accepted this proposal verbatim.

**The evidence.** `persist/export/plan.rs` turns a `Snapshot` into layers and
shapes, and its own module header names the unbuilt source: "Phase 6's
sections: a section cut is a third source that appends to the same list."
D25 recorded the same reservation in PLAN.md ("sections are solid ∩ plane,
which is Phase 6's planar-boolean machinery", PLAN.md:254) — and Phase 6 has
landed, so the reservation is spendable. The two enablers are done: `6.1`
shipped `kernel::ops::subtract` inside D84's plane/plane closed-form family
(refusing non-planar faces with a typed `SubtractError::NonPlanarFace`, the
pattern this op repeats), and `TOOL-106` shipped the stored name-to-CPlane map
(`Document::named_frames`/`frame_named`, document.rs:1003+, vertical frames
storable) that gives a section plane a name the user can type. Today the app
has no section anything: the view and the drawing are both unbuilt, so this
row builds the drawing half where the reservation points. In the incumbents
the view and the drawing drift (Rhino: `ClippingPlane` is display-only and
`Section` bakes static curves you re-run after every edit); deriving both from
one stored frame is the differentiator, and this row is the derivation's first
consumer.

**What done looks like.** A performed command `Section Name=<stored-frame>`:
(a) resolves the frame through `Document::frame_named`, reporting the same
ambiguity/absence the `CPlane` command reports; (b) intersects every physical
element's solid with the frame's plane inside D84's family — planar faces
only, refusing a solid carrying a non-planar face with a typed error naming
the entity, as `subtract` does; (c) assembles the intersections into closed
section loops and emits them as `PlanShape`s appended to plan.rs' list — the
third source its header names — landing in the DXF export on a per-section
layer. One undo record per run, through the performed-command path. Tests in
the repo's style: a section through a prism yields its profile polygon; a
section at a hosted opening yields two disjoint loops; loop polygons check
against `loop_polygon` chord truths; the refusal builds nothing. No viewport
clip plane and no hatching in this row — the live-view half is its own row
(renderer clip uniform, GPU-side) and is deliberately not filed yet: file it
when this one lands, so the two stay the same derivation.

**What it must not do.** It must not bake loops straight to DXF: plan.rs'
`PlanShape` list is the contract (that is the D12 section below, and D25's
whole point). It must not duplicate `subtract`'s section walk — share its
plane/plane predicates; the loop assembly is the one genuinely new algorithm
and it belongs beside subtract's, not forked from it. It cuts, never mutates:
no void shells, no element edits, no new surface variants — a heightfield
host is `SubtractError::NonPlanarFace`'s sibling refusal, not an intersection.
`crate/src/command/registry.rs` is not in the files column on purpose:
`wasm_api/commands.rs` owns registration ("a tool is registered by a row that
owns this file, never by the row that built it") and the registry type needs
no change for a performed command. And `f64` end to end: loops are computed
in model space and flattened to f32 only at export, per invariant 2.

**The extension it leaves room for (D12).** Named on the roadmap: paper
space / full sheet output — D25's "fourth coordinate system… reserved here
and built by nobody yet" (PLAN.md:254). A section drawing produced as
`PlanShape` data into the drafting tier is exactly what a paper-space layout
consumes later, so paper space is additive; baking to DXF would force the
rewrite. Build the loops as data, and this row needs no breaking change when
sheets arrive.
