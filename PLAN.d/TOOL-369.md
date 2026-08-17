### TOOL-369 -- Terrain-import placement vs the origin-zero topology convention (user-ordered 2026-08-16): georef/tiled DEM paths hand build_tile_solid grids with nonzero x/y origin, whose solids FAIL validation (measured: UndeterminedProjection on every heightfield edge at origin (100,50)) -- re-anchor every imported grid to origin (0,0,0) with placement carried explicitly, or refuse loudly; decide + document the convention the seed already obeys -- done 2026-08-17 (`tromso.20260817-203731-24a`)

Filed by vega.20260816-203208-f20 on 2026-08-16 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** A topology-resident heightfield's parameter space is model
`(x, y)`: `crate/src/kernel/topo/validate.rs#fn check_edge_on_face` states
it, `crate/src/kernel/ops/terrain.rs` builds vertices at ring coordinates
raw, and `crate/src/kernel/tess.rs#fn grid_point` adds `origin.x/y` to
parameters. Those three agree only when the grid origin's x/y is `(0, 0)`.
Verified live on 2026-08-16: `build_terrain_solid` over a flat grid with
origin `(100, 50, 0)` builds, then `validate_solid` reports
`UndeterminedProjection` for every heightfield-face edge — the import path
would remove the solid and refuse the tile ("did not validate"). But
`crate-wasm/src/wasm_api/objects.rs#fn import_terrain_core` computes
per-tile model origins (`resolve_model_origin`) that are nonzero for
georeferenced documents (map position minus document origin) and hands them
to `DemGrid::into_heightfield`, which bakes them into the grid origin — so
the georeferenced single-tile path and the TOOL-149 tiled path can both
produce grids the topology cannot validate. All wasm-gated: no host test
sees it (D40). TOOL-365's seed pinned the working convention (origin ZERO,
`crate/src/geometry/seed.rs` module notes).

**What done looks like.** A decision, recorded in this brief and in
PLAN.md's decision log if it changes a contract: either (a) every imported
grid is re-anchored to origin `(0,0,0)` before it reaches the topology, with
the tile's model placement carried explicitly (offset folded into the ring
coordinates handed to `build_terrain_solid`, or an element placement), or
(b) the boundary refuses nonzero-origin grids loudly BEFORE building, with a
sentence naming the convention. Either way: a host-visible test of the
chosen behaviour (the pure parts are testable — the refusal or the
re-anchor arithmetic), and the georeferenced + tiled paths behave sanely on
a fixture with a nonzero map origin.

**What it must not do.** Do not edit `crate/src/kernel/ops/terrain.rs`
(TOOL-310), `crate/src/kernel/topo/carrier.rs` (TOOL-130/191) or
`crate/src/kernel/topo/validate.rs` (TOOL-321) — if the decision needs a
kernel-side change, file it as a follow-up ordered behind those rows; this
row owns only the import boundary. Do not silently translate samples in a
way that changes their absolute-z contract (TOOL-154).

**The extension it leaves room for (D12).** Proper nonzero-origin support
end to end (topology vertices at `origin + params`) is the named extension
if georeferenced placement ever needs it natively; option (a) keeps that
additive — the re-anchor becomes a no-op the day the kernel accepts nonzero
origins.

**Outcome (2026-08-17, `tromso.20260817-203731-24a`) — option (b),
sharpened; the decision is D100.** Option (a) was probed first and is
unimplementable today from this row's boundary: the convention is enforced
not just by the three sites the evidence names but by the projection
machinery itself — `crate/src/kernel/topo/carrier.rs#fn refine_cell` seeds
and returns `(u, v)`
with `origin.x/y` added while `height()` reads parameters, so a
nonzero-origin heightfield PLACED CORRECTLY (built at zero, then
`transform_solid` by `(100, 50, 0)`; grid, curves, vertices all verified at
their new places) still fails validation with `LoopOffSurface` ≈ 111.8 m =
`|offset|` on every top edge. Folding the offset into the ring instead dies
in `Plan::new`'s parameter-box check, and an element-placement carry is
ruled out by the shipped "solid carries absolute model coordinates,
placement is identity" convention (this file's module docs). What shipped in
`import_terrain_core`: ONE anchor per import (georef base point, else the
import window's union SW corner — the old per-tile self-anchor silently
stacked every ungeoreferenced tile at the model origin), per-tile D8 domain
checks against that anchor, then a step-3b gate AFTER the CRS rule: a tile
within `join` of the anchor re-anchors to its own corner (tolerance-identical
placement, invariant 4 — not a TOOL-140 recenter), everything past `join`
refuses before any solid or element exists, naming the offset, the
convention and the fix (set the base point at the terrain's SW corner /
import ungeoreferenced / drop `Tile=`). The mid-loop rollback now removes
minted `Site` elements beside their solids — the history push happens only
on success, so a leaked element was a panel ghost no undo record could
remove. Follow-ups: TOOL-426 (the `refine_cell` frame fix, the root),
TOOL-427 (transform pcurves + `move_element` re-validate — a horizontal Move
of terrain corrupts the document silently today), TOOL-428 (lift this
refusal when they land; it owns this file after TOOL-414/343).
