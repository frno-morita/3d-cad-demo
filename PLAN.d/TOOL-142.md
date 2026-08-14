### TOOL-142 -- Terrain contours: marching-squares over a Site heightfield at user-chosen z-intervals, minted as document curves parented to the Site (Rhino _Contour parity) -- the 'and curves' half of the Stockholm ground ask has no algorithm and no row; DrawnCurve substrate and rendering already exist ... done 2026-08-14

Filed by eval on 2026-08-13 via `task.sh file` (TOOL-98), from a user-ordered
evaluation pass ("what is needed to render Stockholm ground topology, plane
AND curves") whose full gap analysis is that session's report. Ordered to be
filed by the user, with the contour command made part of the row.

**The evidence.** The user's ask says "plane AND curves"; a grep for
contour/isoline over `crate/src` and `crate-wasm/src` finds nothing but an
unrelated comment in `triangulate.rs`. A Rhino seat has `_Contour` over any
surface; Revit shows topo contours in plan; Aurora has neither an algorithm
nor a row. What DOES exist: document curves (`crate/src/model/curve.rs#pub
struct Polyline`, `3.5`), already rendered by the overlay producer
(`crate/src/geometry/draw.rs#pub fn sync_objects` region -- `DrawnCurve`s are
drawn today), so the substrate to HOLD the result needs no new render work.
The heightfield is the friendliest possible marching-squares domain: each
cell is a bilinear patch
(`crate/src/kernel/tess.rs#fn grid_point`, the sample the cell interpolates
between), so a level crossing reduces to
1D root-finds on cell edges and a saddle rule.

**What done looks like.** A `Contour` command (chrome, beside the Draw row)
that takes a Site element and a z-interval (and optionally a base z), walks
the heightfield, and mints one `DrawnCurve` polyline set parented to the
Site element so hide/show/delete of the Site takes the contours with it
(ownership mirroring the wireframe producers' lifetime, not a second
document list). Kernel side: `crate/src/kernel/ops/contour.rs` (new) with
marching squares over the grid, host-tested: a planar ramp yields exactly
straight equally-spaced lines; a closed hill yields closed loops; contour
count at interval h on a z-range R is within one of R/h; every emitted
point evaluates back onto the surface within `tol` (invariant: it is a
level set of the bilinear interpolant, not of a re-sampling). Saddle cells
resolve by the patch's own centre sign -- state the rule in the code and
test it on the `saddle()` fixture
(`crate/src/kernel/topo/carrier.rs#fn saddle`). Observable in-app: import a
terrain, run `Contour 5`, plan view shows 5 m contours that hide with the
Site.

**What it must not do.** Not a NURBS fit, not smoothing, not simplification
-- polylines at the grid's own crossings are the honest level set; a
smoothed contour is a later row with its own tolerance story. Not a new
curve type: reuse `Polyline`/DrawnCurve. Do not special-case rendering: the
existing curve producer draws them. Do not touch tessellation -- contours
are not a LOD knob (that is TOOL-145's job) and must not read the display
mesh. Kernel code stays f64 and pure (invariants 1-2); the wasm half is the
command only. Watch `crate-wasm/src/wasm_api/commands.rs`: F9d and TOOL-143
also extend it -- this row is ordered after both by deps, re-read the file
at claim time.

**The extension it leaves room for (D12).** Labelling (elevation text on
contours) and index contours (every 5th heavier) are additive producers
over the same extraction -- name the seam where a weight/label would hang
off a contour polyline, build neither. Draping USER curves onto terrain is
TOOL-141's D12 note's cousin and not this row.
