### TOOL-79 — the DXF importer owns its own chording (filed by `F7a`, 2026-08-11) — done 2026-08-11

**Evidence.** `F7a` had to map `DxfGeometry` onto `DrawnCurve` inside
`crate-wasm/src/wasm_api/document.rs` — in a private `curve_of`, deleted by this
row — because the row owned no pure module — its five files are two wasm-gated boundary files and three Svelte
components. That file is `#[cfg(target_arch = "wasm32")]`, so **D40** guarantees
no `#[cfg(test)]` module in it is ever compiled: `curve_of`, `chorded`,
`chain_points` and `bulge_interior` are today the only geometry in this repo
with no test that can run.

`bulge_interior` is also a **second copy** of knowledge the parser already has.
`persist::import::dxf`'s private `chord_bulge_span` reconstructs the same arc
from the same `bulge = tan(sweep / 4)`, and is covered by
`a_bulge_reconstructs_the_arc_it_encodes` and
`a_mirrored_bulge_bows_the_drawn_way`. The two agree today — measured
2026-08-11, corner for corner against both fixtures, in the `+Z` and the
mirrored `-Z` OCS — and nothing keeps them agreeing: they are two expressions
of one convention, and the failure mode of a disagreement is every imported arc
bowing the wrong way, which reads as a mirrored survey rather than as an error.
They are not simply merged today because `chord_bulge_span` is a **plan**
helper: it flattens to `z = 0`, which is right for `footprints` (a storey is the
level's business) and wrong for linework imported at its own elevation.

**What done looks like.** `DxfDrawing` gains a public entry point beside
`footprints` — shape suggested, not mandated: `polylines(&self, tol,
budget) -> Result<Vec<ImportedPolyline>, FootprintError>`, where each carries
its layer, its corners **at their own elevation**, and whether it closes — and
`chord_bulge_span` grows the `z`-preserving, arbitrary-plane form the two
callers share (the sagitta-and-`from_three_points` route `F7a` uses generalises
to any OCS, which the current XY one does not). Its tests are in `dxf.rs`, where
they compile: a bulged span at `z = 5` keeps its elevation, a mirrored OCS still
bows the drawn way, an `ARC` keeps both endpoints, a `CIRCLE` does not repeat
its first corner. `wasm_api/document.rs` then loses `curve_of`, `chorded`,
`chain_points` and `bulge_interior`, and calls the new entry point — the file
keeps only the `DrawnCurve` construction and the `History::push`, which is what
a boundary file should hold.

**What it must not do.** No behaviour change at the app: the curves a `.dxf`
imports as today must import the same way, so the move is checkable by the
fixtures rather than by eye. Do not fold this into `footprints` — a plan profile
and a piece of linework are different answers about one entity and both callers
exist. Do not widen `DrawnCurve`: an `Arc` variant is D17's reserved extension
and needs a cylindrical `Surface` first, which is why the import chords at all.
`crate-wasm/src/wasm_api/objects.rs` (the `ImportSummary` mirror) is untouched by
this row — the counts it reports do not change.

**D12 room.** The same entry point is what a **caller-supplied unit override**
and a reference-only **underlay** both consume later: the override multiplies
before the corners are built, and an underlay wants exactly this list without
minting document curves from it. Both are named in `F7a`'s brief and in
PERSISTENCE.md §6.5, and both are additive on a `polylines` that returns
geometry rather than on one that writes to the document.

**What shipped.** `crate/src/persist/import/dxf.rs#pub fn polylines` is the
entry point, returning **one outcome per entity in file order**
(`Vec<Result<ImportedPolyline, FootprintError>>`) rather than the suggested
whole-drawing `Result`: the app counts refusals per entity and lands the rest,
so a single unchordable arc refusing a 900-entity survey would have been the
behaviour change the brief forbids. `#fn chord_bulge_span` is now the
`z`-preserving, any-OCS form both callers go through — `footprints` flattens
*after* it, which is the only difference between a plan profile and a piece of
linework — and `#fn chord_arc` is shared by the `ARC`, `CIRCLE` and footprint
paths. Five tests in `dxf.rs` cover the four the brief named plus the
outcome-per-entity contract, and one of them asserts the agreement that was
only *measured* before: a mirrored bulged boundary's polyline, flattened, is
corner for corner the footprint of the same boundary.
`crate-wasm/src/wasm_api/document.rs#fn adopt_drawing` keeps the `DrawnCurve`
construction and the `History::push` and nothing else; `ImportedPolyline` is
re-exported through `persist/import/mod.rs` and `persist/mod.rs` (one
identifier each — the only edit outside this row's two files, and the entry
point is unreachable without it).
