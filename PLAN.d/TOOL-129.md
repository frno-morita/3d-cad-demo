### TOOL-129 -- Heightfield tessellation CLIPS boundary cells to the loop instead of keeping them whole: F9a's conservative whole-cell rule means a boundary not aligned to the grid renders a skirt outside the face's loop (the mesh stays watertight but over-covers). Clip kept cells against the pcurve rings in (x, y) and emit the clipped polygons, so an imported terrain boundary renders its own edge rather than the nearest cell edge -- matters the day F9b imports a survey whose boundary is not grid-aligned. F9a's own advice (resample boundaries to the grid at import) makes this a quality row, not a correctness one ... done 2026-08-13

Filed by ragnarok.20260813-120812-cda on 2026-08-13 via `task.sh file` (TOOL-98).
Done by noctilucent.20260813-160055-39a on 2026-08-13.

**The evidence.** `append_heightfield_face` in `crate/src/kernel/tess.rs`
kept cells by a centre test and emitted them whole: a boundary not aligned
to the grid rendered the covered fraction of every boundary cell as a skirt
outside the face's loop. The old rule's own comment named the resampling
advice that made this a quality row rather than a correctness one.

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
**What done looks like.** A boundary not aligned to the grid is rendered at
the loop: the shrunken three-quarter-square loop of
`a_heightfield_face_clips_its_boundary_cells_to_the_loop` (cutting cells at
their centres) contributes exactly the loop's own area — no skirt — and
every loop corner appears as a mesh vertex to the f32 band. Interior cells
keep F9a's exact mesh: the full-fixture volume test still measures the
analytic 1.25 m³, and a whole cell is emitted with the old SW–NE diagonal
(the triangulation of a bilinear patch is not diagonal-invariant, so this
is pinned, not aesthetic).

**What it must not do.** No new files: the clip lives in `tess.rs` beside
its only caller. No touching `triangulate_with_holes` (f32 by design — the
rings make the trip through it in the grid's own frame and back; an f32 is
an f64, so the return trip is exact, and the f32 rounding of a ring point
is sub-millimetre at tile scale, below the render upload's own
quantisation). No shared-wall test fixture: `Topology` has no face/edge
removal, and rebuilding vertical walls against a recomputed boundary is the
algorithm under test — the clip rule is asserted at the mesh level instead.

**The design that landed.** The clip region is the pcurve rings
*triangulated* (`0.5a`, the planar-face component): a non-convex boundary
cannot be composed of half-planes directly — an infinite cut past a notch
edge removes cells the segment never reaches (measured in development: the
L-shaped fixture's notch edge deleted two whole cells) — while a triangle
is convex, where half-plane composition is exact. Each cell clips against
the triangles overlapping it (bounding-box pruned); pieces tile the cell's
coverage exactly and meet at shared triangle edges bit-for-bit. Cells
covered whole (shoelace area within a perimeter-times-band allowance of
the cell's) emit the old quad; partial cells fan their pieces, with cell
corners shared through the per-face slot and clipped corners evaluated on
the bilinear patch in the cell's own frame, so site-scale grids keep f64
precision at the boundary. The band rules in `clip_half_plane` are
certified-side semantics: a point within `tol.join()` of a cut is
undecidable, kept, and never lets the polygon cross the cut — a hairline
gap at worst, never a skirt.

**The extension it leaves room for (D12).** F9b's DEM importer: a survey
whose boundary is not grid-aligned now renders its own edge, which is the
reason the row exists. Nothing about the clip is heightfield-specific in
kind — the day a second gridded carrier exists, the same decomposition
applies — but no generalisation is built for it.
