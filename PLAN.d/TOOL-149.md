### TOOL-149 -- Tiled terrain import: split a large DEM window into per-tile Site elements (one heightfield each) sharing one georef, so LOD (TOOL-146) and culling (TOOL-148) act per tile and the undo ring prices one tile per snapshot -- the municipality-scale answer Gap F deferred until LOD and culling exist to exploit it ... done 2026-08-15

Filed by eval on 2026-08-13 via `task.sh file` (TOOL-98), last row of the
terrain-performance chain. This is the evaluation's Gap F, filed now
because the user asked for the full plan -- deliberately ordered LAST in
the chain: without per-tile LOD and culling, tiling only multiplies draw
calls.

**The evidence.** One Site = one heightfield = one window today: F9b's
`DemQuery` takes one window
(`crate/src/persist/import/dem.rs#pub struct DemQuery`), and D88's Authored
route puts the whole grid in every undo snapshot. Stockholm municipality
(~180 km2) at 2 m is ~45M samples (~360 MB) -- not importable as one
Site; as ~40 tiles of 1 km2 at 2 m (or mixed strides -- 50 m context
tiles, 2 m site tiles) it is routine, and each tile is an independent
draw call, LOD selection, cull test, and snapshot line. TOOL-129's session
log records the one open correctness question: no shared-wall bit-identity
test exists between adjacent builds, and `Topology` has no face/edge
removal API -- two adjacent tiles meet along a boundary polyline each
side clips independently, so the seam rule must be stated (shared
boundary samples are bit-identical because both sides evaluate the same
grid samples; the walls below them are each tile's own).

**What done looks like.** Import gains a tiling policy: given a window and
a target tile size (or count), mint N Site elements sharing the document's
one georef, each heightfield a disjoint block of grid samples INCLUDING
the shared edge samples (so adjacent tiles meet exactly -- sample blocks
overlap by one row/column at seams, elevations identical by construction).
Each tile gets its own import-record line and its own stride/LOD (TOOL-146
runs per solid already). Undo prices one snapshot per import as today --
but the SIZE per snapshot is now bounded by tile count times tile bytes,
which is the user's choice at import, and TOOL-144's estimator sums tiles
exactly as its D12 note predicted. Host tests: union of tiles covers the
window exactly; shared-edge elevations are bit-identical across the seam;
a 2-tile import's combined rendered area equals the single-window import
at the same stride. Observable: import Stockholm municipality at 50 m with
a 2 km tile size, orbit freely (TOOL-134's probe shows culled tiles cost
nothing).

**What it must not do.** Not a streaming/paging system -- all tiles live in
the document; this is a import-time partition, not a runtime loader (a
loader is its own roadmap conversation with persist involved). Do not
change the georef model: one georef per DOCUMENT, tiles carry no transform
of their own beyond their heightfield origin. No new element class -- a
tiled import is N Site elements, and TOOL-135's classification must
classify each tile (a 1 km2 flat-ish grid is terrain-shaped; if it is
not, that is TOOL-135's problem, not this row's). Keep the single-window
path untouched as the default -- tiling is a query option, not a
replacement.

**The extension it leaves room for (D12).** Mixed-resolution mosaics
(context coarse, site fine) are this row's tiling policy with a per-zone
stride -- name the policy function so a zone list is additive. Runtime
streaming is deliberately NOT named: it needs persist's involvement and a
user story first.
