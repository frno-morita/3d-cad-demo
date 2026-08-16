### TOOL-365 -- Showcase default document: seed a synthetic heightfield Site plus a Wall hosting Door/Window boolean cuts and named Levels beside the three masses -- first load demonstrates terrain, hosted-subtract topology and a populated Levels panel instead of three plain extrusions; gate.rs frozen literals extended hand-derived; first-run hint updated (user-ordered, 2026-08-16 usability evaluation P1) -- done 2026-08-16 (`vega.20260816-203208-f20`)

Filed by vega.20260816-203208-f20 on 2026-08-16 via `task.sh file` (TOOL-98),
executing the user's order from the 2026-08-16 usability evaluation (P1: the
chair's top proposal, ordered directly by the user in-session).

**The evidence.** The default document shows ~2 of the kernel's 8 operation
families: `Aurora::seed()` (`crate-wasm/src/wasm_api/objects.rs#fn seed`)
mints three plain extrusions from `crate/src/geometry/seed.rs`, while
`crate/src/kernel/ops/` ships subtract (hosted Door/Window cuts), terrain
(`build_terrain_solid`), contour, drape, section, offset and transform — none
visible on first load. The first-run hint (`Viewport.svelte`) teaches "try
Line". The three masses classify `Generic` and carry no `Name=`, so the
object panel lists `IfcBuildingElementProxy` three times. A fresh document
has zero levels (`crate/src/model/document.rs#fn add_level` never called), so
the Levels panel opens empty.

**What done looks like.** `new_document` seeds, beside the unchanged three
masses: (a) two named levels ("Level 1" at 0, "Level 2" at 3.2) so the Levels
panel and level-grouped schedule open populated; (b) a Wall-class run south
of the L-plan hosting a Door and a Window minted exactly as the tools mint
them — `Class=Opening` void through `mint_extrusion`'s host-find-and-cut,
then the `Door`/`Window` filling that adopts the void's own solid
(`fill_opening`) — so `RelationKind::Voids`/`Fills` edges exist in a fresh
document; (c) a Site-class terrain solid from a synthetic 13x13 heightfield
(4 m spacing, patch [0,48]x[0,48], base −1 m) built through
`build_terrain_solid` with a boundary ring resampled to every edge sample
(chord deviation exactly 0), minted like `import_terrain_core` mints a tile;
(d) `Name=` on the new elements and friendly names on the three masses, plus
muted colour overrides on Site/Wall/Door/Window; (e) the first-run hint names
the composed scene; (f) `crate/tests/gate.rs` extends with hand-derived
literals: terrain B-rep volume 4425.6 m³ (trapezoid sums: cell area 16 x
12x(Σf̄=8.0 + Σḡ=3.05) = 2121.6 above z=0, + 48x48x1 base = 4425.6), bounds
(0,0,−1)..(48,48,2.55), wall net volume 8x0.3x3 − 1.0x0.3x2.1 −
1.5x0.3x1.2 = 6.03 m³, and the render-origin-stays-ZERO fold extended over
the new solids. A new document still opens unmodified with the undo ring
floored (mechanism unchanged in
`crate-wasm/src/wasm_api/document.rs#fn new_document`).

**What it must not do.** The three mass constants do not move (their frozen
gate literals and the "scene did not move" claim stay); no union (Phase 6 —
subtract only); no section through the heightfield (section.rs refuses
heightfield faces); the terrain heightfield's origin stays (0,0,0) — u,v are
model x,y for topology-resident grids (validate.rs `check_edge_on_face`
"the grid's parameter space is model (x, y)"; tess `grid_point` adds
origin.x/y where the terrain builder's vertices use ring coords raw), so the
patch lives in the +/+ quadrant by construction. Heights are a zero-twist
table (h = f(i)+g(j)) so bilinear, fanned-mesh and B-rep volumes agree
exactly. `add_solid` stays private; the seed's history pushes stay floored
by `new_document`. No edit to tess.rs (TOOL-309's), terrain.rs (TOOL-310's),
registry_reachability.rs (TOOL-360's).

**The extension it leaves room for (D12).** D44's recorded end-state — the
seed retired once drawing tools can author a scene, or replaced by a
"new from template / empty" affordance — is unchanged: everything stays
behind the one `seed()` door, constants stay the D44 single source in
`geometry/seed.rs`, so deleting or swapping the scene remains one module's
edit. The terrain-mint tail in `objects.rs` mirrors `import_terrain_core`'s
Site mint, the shape a future "sample site" (P3) reuses.

**Done 2026-08-16** (`vega.20260816-203208-f20`). Shipped as briefed: two
levels, the wall with its door/window voids and fillings (all through
`add_solid` with `Class=`/`Name=` spelled as a user could type them), the
`Site` terrain minted by a new `seed_site` mirroring `import_terrain_core`'s
tail, a name-keyed muted palette (`seed_palette`, batched as one push + one
adoption), and `seed_handles` returning drawn objects in element order —
needed because the wall's solid is re-seated by each cut, so per-mint handles
go stale, and a filling shares its void's solid (one handle for the pair).
Gate grew from 6 to 11 tests, every literal hand-derived in-comment: terrain
B-rep volume 4425.6 m³ (trapezoid sums over the zero-twist grid), cut-wall
volume 6.03 m³, mesh-vs-B-rep volume agreement, and the render-origin fold
extended over wall/voids/terrain (still exactly `ZERO`). Three measured
discoveries recorded: `solid_bounds` is vertex-only, so the terrain answers
1.85 m (boundary peak `f[9]+g[12]`) where the surface reaches 2.55 m — both
pinned; a 4-corner boundary ring over a rough-edged grid refuses
(`ChordOffSurface`, deviation 2.25 on the probe fixture) — the seed ring is
resampled to every edge sample instead, deviation exactly 0; a heightfield
with nonzero x/y origin builds a solid that fails validation
(`UndeterminedProjection` × 4) — the seed grid's origin is pinned `(0,0,0)`
and the patch lives in the `[0,48]²` quadrant. Follow-ups TOOL-368 (resample
the DEM import's own ring), TOOL-369 (import placement vs the origin-zero
convention, user-ordered) and IDEA-284 (`solid_bounds` under-report) carry
those; TOOL-343 amended in-row as stale (deliverable landed as F7a in
`3996e6d`) and ordered behind this row's objects.rs edits. Suite: 2,195
tests green (2 ignored), all four `check:core` legs, `svelte-check` 0/0.
