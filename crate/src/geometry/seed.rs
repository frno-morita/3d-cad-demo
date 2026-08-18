//! The starter scene, and the **one source** for it (`D44`).
//!
//! A small scene is built on first load so the viewport is not empty. It used
//! to be written twice — as arguments to `addExtrusion`/`addBox`/`addPrism` in
//! `src/lib/aurora/state.svelte.ts`, and again as Rust constants in
//! `crate/tests/gate.rs`, because a host test cannot reach TypeScript. Nothing
//! paired the two copies, so editing the chrome's numbers silently invalidated
//! every "no visible difference" number the Phase 0 gate asserts, including the
//! `RenderOrigin::ZERO` claim that makes its comparison exact. This module is
//! the copy that survived; **the other two now read it.**
//!
//! * `wasm_api/objects.rs` builds the scene from here, behind one exported
//!   `seed()`: each constant becomes a footprint ring there, swept by
//!   `add_solid` — the same minting path a drawing tool takes.
//! * `crate/tests/gate.rs` measures the same numbers on the host.
//!
//! **`geometry/` is the home because both sides can read it.** Every module
//! under `wasm_api/` is `#[cfg(target_arch = "wasm32")]` and the gate is a host
//! test, so data shared between them cannot live in the export; this module
//! carries no `wgpu`/`wasm-bindgen`/`web-sys` name (invariant 1, `D40`) and so
//! compiles for both.
//!
//! **Changing a number here changes the gate's frozen literals**, which are
//! derived by hand rather than recorded from a run — see the header of
//! `crate/tests/gate.rs`. A failing gate after an edit here is that pairing
//! working, not a test to repair.
//!
//! Numbers only. The names the object list shows — "Ground slab", "South
//! wall", "Site" — are `Name=` options the boundary's `seed()` passes at mint
//! time (`TOOL-365`; they are document facts, but presentation ones the gate
//! never measures), and the level names live beside their elevations below
//! because `Level::new` takes both. What is *drawn* is here.
//!
//! Each item's field order is the argument order of the call that consumes it,
//! so the two read together.
//!
//! ## The scene: a small flat-roofed house on the knoll (`TOOL-414`)
//!
//! Since `TOOL-414` the scene is a recognisable dwelling, not a kernel test
//! bed: two storeys of slabs and a roof on the two levels, a perimeter of
//! wall runs and two interior partitions — every run proportioned so
//! `classify` (`D50`) reads `Wall` with no `Class=` forced — hosting four
//! doors and seven windows through the real hosted-subtract path, all
//! standing on the flat apron of the synthetic heightfield terrain
//! (`TOOL-365`) in the `[0, 48] × [0, 48]` quadrant. The house sits at
//! x 2..14, y 18..27, where the separable grid is flat at −0.05 m, so every
//! ground-floor base at z = 0 bears 50 mm clear of the ground.
//!
//! A box constant is `(x, y, z, width, depth, height)` — `(x, y)` the
//! footprint's centre, `z` its base — as `wasm_api/objects.rs#box_ring`
//! reads it. An opening keeps its host's `y` and `depth` and moves only its
//! centre `x` and sill/head `z`: the void's depth is the wall's plus a
//! millimetre past each face (`OpeningTool`'s own rule), so it pierces
//! whole, and no two openings in one wall share a plane — the coplanar-cut
//! family is a kernel stress fixture, not a first-load scene. A flat roof
//! is the honest scope: extrusion is footprint-in-XY along +Z (invariant
//! 5), and a pitched roof needs a kernel op nobody has.
//!
//! The quadrant is not a taste choice: a topology-resident heightfield's
//! parameter space **is** model `(x, y)` (`validate.rs#check_edge_on_face`
//! states it; `tess.rs#grid_point` adds `origin.x/y` where the terrain
//! builder's vertices use ring coordinates raw), so the grid origin must
//! stay `(0, 0, 0)` and the patch lives where the parameters do. Measured
//! 2026-08-16: a nonzero x/y origin builds a solid whose every heightfield
//! edge fails validation (`UndeterminedProjection`).

/// The two levels a new document opens with: `(name, elevation)` in metres,
/// in `Level::new`'s argument order (`TOOL-365`).
///
/// "Level 1" at the ground plane so every ground-floor shape minted at
/// `z = 0` resolves to it (the `level_below` rule), "Level 2" at the floor
///-to-floor height so the upper slab, the upper walls and the roof resolve
/// to it — the Levels panel and the level-grouped schedule open with a real
/// storey stack rather than empty.
pub const LEVELS: [(&str, f64); 2] = [("Level 1", 0.0), ("Level 2", 3.0)];

/// Every wall in the house, interior and exterior, is this thick.
///
/// One number on purpose: the house reads as one construction, and a second
/// thickness is a choice Phase 7's wall types, not a seed, should make.
pub const WALL_THICKNESS: f64 = 0.2;

/// Every exterior run rises 3.2 m off its level's slab: 200 mm past the
/// 3.0 m floor-to-floor, so the upper storey passes the roof slab's
/// underside and the roof *bears on* the walls — and each ground run's top
/// copes its upper twin the same way. `classify`'s wall rule
/// (h ≥ 2t, l ≥ 4t) reads every run below as a `Wall` on its proportions
/// alone.
pub const EXTERIOR_WALL_HEIGHT: f64 = 3.2;

/// The interior runs rise exactly floor-to-floor, slab underside to slab
/// underside, as partitions do.
pub const INTERIOR_WALL_HEIGHT: f64 = 3.0;

/// The ground floor slab — also the pad the house stands on:
/// `(x, y, z, width, depth, height)` for `box_ring`. A 250 mm slab whose
/// top is the finished floor at z = 0, 200 mm out beyond the wall faces on
/// every side. `classify` reads it `Slab` (0.25 thickness, 12.4 × 9.4 plan)
/// with nothing forced.
pub const GROUND_SLAB: (f64, f64, f64, f64, f64, f64) = (8.0, 22.5, -0.25, 12.4, 9.4, 0.25);

/// The upper floor slab, its top at Level 2's elevation. `Slab` by
/// proportion, as [`GROUND_SLAB`] is.
pub const UPPER_SLAB: (f64, f64, f64, f64, f64, f64) = (8.0, 22.5, 2.8, 12.4, 9.4, 0.25);

/// The flat roof slab, its underside on the upper storey walls' tops
/// (z 3.0 + [`EXTERIOR_WALL_HEIGHT`]) — so the wall/slab faces meet
/// coplanar, bearing exactly. `Slab` by proportion; the boundary forces
/// `Class=Roof` the way `WallTool` forces `Wall`, because a roof is a
/// function, not a shape `classify` can see.
pub const ROOF_SLAB: (f64, f64, f64, f64, f64, f64) = (8.0, 22.5, 6.2, 12.4, 9.4, 0.25);

// ---------------------------------------------------------------------------
// Ground storey (z 0). The perimeter runs clockwise — south, north, west,
// east — and the two interior runs split the plan into a living room (west
// half, a window and the garden door south) and a kitchen + hall east of
// it. Every run is 0.2 thick (`WALL_THICKNESS`), the exterior 3.2 tall
// (`EXTERIOR_WALL_HEIGHT`), bases at z = 0 on the ground slab's top.
// ---------------------------------------------------------------------------

/// The south perimeter run, **stopped between the gables' inner faces** —
/// 11.6 long, faces y 18.0..18.2, x 2.2..13.8. Hosts the entry door, the
/// garden door and the two living-room windows.
///
/// Every run stops at its neighbours' inner faces, so no two walls overlap
/// anywhere: `choose_host` refuses a void whose solid overlaps two hosts
/// (`ManyHosts`), and a corner overlap would make exactly that of the voids
/// nearest the corners.
pub const SOUTH_WALL_GROUND: (f64, f64, f64, f64, f64, f64) =
    (8.0, 18.1, 0.0, 11.6, WALL_THICKNESS, EXTERIOR_WALL_HEIGHT);

/// The north perimeter run, between the gables' inner faces, faces
/// y 26.8..27.0. Hosts the kitchen and bedroom windows.
pub const NORTH_WALL_GROUND: (f64, f64, f64, f64, f64, f64) =
    (8.0, 26.9, 0.0, 11.6, WALL_THICKNESS, EXTERIOR_WALL_HEIGHT);

/// The west gable, stopped 50 mm short of the long runs' inner faces —
/// 8.5 long, faces x 2.0..2.2, y 18.25..26.75. The runs stop at the
/// gables' inner faces and the gables stop short of the runs', so no two
/// walls overlap *or touch* anywhere: `choose_host` refuses a void whose
/// solid's witnesses lie inside two hosts (`ManyHosts`), and a void near a
/// corner would see both if the runs closed the gap.
pub const WEST_WALL_GROUND: (f64, f64, f64, f64, f64, f64) =
    (2.1, 22.5, 0.0, WALL_THICKNESS, 8.5, EXTERIOR_WALL_HEIGHT);

/// The east gable, stopped the same way, faces x 13.8..14.0.
pub const EAST_WALL_GROUND: (f64, f64, f64, f64, f64, f64) =
    (13.9, 22.5, 0.0, WALL_THICKNESS, 8.5, EXTERIOR_WALL_HEIGHT);

/// The interior runs at x 8.0, splitting living (west) from kitchen + hall
/// (east) — TWO runs, south (living/hall) and north (kitchen/hall), each
/// hosting its one door. One run hosting two doors is outside the subtract
/// op's accepted families from every side: coplanar heads, two eruption
/// bases in one base plane (`EruptionIntoHole`), a staggered base that the
/// first door's edges then enter (all three measured against a first draft
/// of this scene) — so the partition reads as the two wall segments a
/// builder would schedule. Both read `Wall` on proportions
/// (3.0 ≥ 2 × 0.2, 4.24 ≥ 4 × 0.2).
pub const INTERIOR_WALL_SOUTH: (f64, f64, f64, f64, f64, f64) =
    (8.0, 20.32, 0.0, WALL_THICKNESS, 4.24, INTERIOR_WALL_HEIGHT);

/// The kitchen/hall interior run — see [`INTERIOR_WALL_SOUTH`].
pub const INTERIOR_WALL_NORTH: (f64, f64, f64, f64, f64, f64) =
    (8.0, 24.68, 0.0, WALL_THICKNESS, 4.24, INTERIOR_WALL_HEIGHT);

// The ground-storey openings. Each keeps its host's centre line and pierces
// 1 mm past each face (depth 0.202); the doors' bases sit in the slab's top
// plane — the eruption family `TOOL-279` taught the subtract op, exactly
// what `OpeningTool` mints for a door — and no two openings in one wall
// share any plane.

/// The entry door through [`SOUTH_WALL_GROUND`], 900 wide, 2.1 tall, into
/// the hall east of the partition.
pub const ENTRY_DOOR: (f64, f64, f64, f64, f64, f64) = (11.45, 18.1, 0.0, 0.9, 0.202, 2.1);

/// The garden door through [`SOUTH_WALL_GROUND`] into the living room, a
/// 1.6 m glazed pair, 2.2 tall — its head sharing no plane with the entry
/// door's, and every opening's x-span a full wall-thickness clear of the
/// next: a void whose span crosses an edge an earlier cut left in the host
/// is `subtract`'s `HostCut` refusal — measured: the door's head edge at
/// z 2.2 enters a window whose top passes it with the spans overlapping —
/// so the spans keep 400 mm of wall between them.
pub const GARDEN_DOOR: (f64, f64, f64, f64, f64, f64) = (5.8, 18.1, 0.0, 1.6, 0.202, 2.2);

/// The living-room windows through [`SOUTH_WALL_GROUND`]: a 2.0 m pair,
/// one west of the garden door and one east in the hall — the hall window
/// must sit **east of the partition**: a span crossing the partition's x
/// reaches it through the wall's inner face, and `choose_host` reads two
/// hosts (`ManyHosts`, measured). Every jamb strictly inside the run (a
/// jamb past the run's end is a void poking out of the host, the `HostCut`
/// family — also measured), and the spans keep the `GARDEN_DOOR` spacing:
/// touching spans put two void faces in one plane, the `CoplanarFaces`
/// refusal (measured too).
pub const LIVING_WINDOWS: [(f64, f64, f64, f64, f64, f64); 2] = [
    (3.6, 18.1, 0.9, 2.0, 0.202, 1.4),
    (9.6, 18.1, 0.9, 2.0, 0.202, 1.4),
];

/// The kitchen window through [`NORTH_WALL_GROUND`], sill 900, head 2300.
pub const KITCHEN_WINDOW: (f64, f64, f64, f64, f64, f64) = (11.0, 26.9, 0.9, 1.8, 0.202, 1.4);

/// The bedroom window through [`NORTH_WALL_GROUND`], same sill and head.
pub const BEDROOM_WINDOW: (f64, f64, f64, f64, f64, f64) = (5.0, 26.9, 0.9, 1.5, 0.202, 1.4);

/// The interior doors, one per run — living/hall through
/// [`INTERIOR_WALL_SOUTH`], kitchen/hall through [`INTERIOR_WALL_NORTH`],
/// both 800 wide and 2.0 tall with bases in the slab's top plane (the
/// `TOOL-279` eruption family, one door per host: see the runs' note).
pub const INTERIOR_DOORS: [(f64, f64, f64, f64, f64, f64); 2] = [
    (8.0, 20.3, 0.0, 0.202, 0.8, 2.0),
    (8.0, 24.7, 0.0, 0.202, 0.8, 2.0),
];

// ---------------------------------------------------------------------------
// Upper storey (z 3.0, on the upper slab's top): a band of wall runs
// carrying the roof — one private room over the east half, open over the
// living room. Openings are windows only; the sill heights differ from the
// ground storey's, though no cut pair shares a solid here regardless.
// ---------------------------------------------------------------------------

/// The upper south run, above its ground-storey twin and stopped the same
/// way. Hosts the upper landing window.
pub const SOUTH_WALL_UPPER: (f64, f64, f64, f64, f64, f64) =
    (8.0, 18.1, 3.0, 11.6, WALL_THICKNESS, EXTERIOR_WALL_HEIGHT);

/// The upper north run, above its ground-storey twin. Hosts the two
/// bedroom windows.
pub const NORTH_WALL_UPPER: (f64, f64, f64, f64, f64, f64) =
    (8.0, 26.9, 3.0, 11.6, WALL_THICKNESS, EXTERIOR_WALL_HEIGHT);

/// The upper west gable, above its ground-storey twin — base coplanar with
/// the twin's head, which `subtract` accepts (the `CoplanarFaces` refusal is
/// for a cut whose face is coplanar with its *host's*, and the gables host
/// nothing).
pub const WEST_WALL_UPPER: (f64, f64, f64, f64, f64, f64) =
    (2.1, 22.5, 3.0, WALL_THICKNESS, 8.5, EXTERIOR_WALL_HEIGHT);

/// The upper east gable, above its ground-storey twin.
pub const EAST_WALL_UPPER: (f64, f64, f64, f64, f64, f64) =
    (13.9, 22.5, 3.0, WALL_THICKNESS, 8.5, EXTERIOR_WALL_HEIGHT);

/// The upper interior run, the partition over the two ground runs — one
/// run hosting nothing.
pub const INTERIOR_WALL_UPPER: (f64, f64, f64, f64, f64, f64) =
    (8.0, 22.5, 3.0, WALL_THICKNESS, 8.6, INTERIOR_WALL_HEIGHT);

/// The upper landing window through [`SOUTH_WALL_UPPER`], sill 600 over the
/// floor, head 2100.
pub const LANDING_WINDOW: (f64, f64, f64, f64, f64, f64) = (11.0, 18.1, 3.6, 1.5, 0.202, 1.5);

/// The upper bedroom windows through [`NORTH_WALL_UPPER`], over the ground
/// bedroom and kitchen windows, same sill and head as the landing window.
pub const UPPER_BEDROOM_WINDOWS: [(f64, f64, f64, f64, f64, f64); 2] = [
    (5.0, 26.9, 3.6, 1.5, 0.202, 1.5),
    (11.0, 26.9, 3.6, 1.8, 0.202, 1.5),
];

/// The terrain grid's cell size in metres, both directions (`TOOL-365`).
pub const TERRAIN_SPACING: f64 = 4.0;

/// The terrain solid's flat underside, in metres (`TOOL-365`). Strictly below
/// every sample, as `build_terrain_solid` requires of a base.
pub const TERRAIN_BASE_Z: f64 = -1.0;

/// The east–west profile of the terrain, one value per sample column
/// (`TOOL-365`): flat at −0.05 m under the built corner, rising to a knoll.
///
/// A sample at `(i, j)` measures [`TERRAIN_X_PROFILE`]`[i]` +
/// [`TERRAIN_Y_PROFILE`]`[j]` — an **additively separable** (zero-twist)
/// grid, chosen so every bilinear cell is planar and the B-rep volume, the
/// fanned mesh volume and the hand derivation in `gate.rs` are one number
/// with no diagonal-choice term. The flat −0.05 m apron keeps the patch just
/// under the `z = 0` ground grid lines (no z-fighting), and it is where the
/// house stands: x 2..14 (columns 1..3), y 18..27 (rows 4..6) all measure
/// −0.05 m, so every ground-floor base at z = 0 bears 50 mm clear of the
/// ground.
pub const TERRAIN_X_PROFILE: [f64; 13] = [
    -0.05, -0.05, -0.05, -0.05, -0.05, 0.15, 0.55, 1.15, 1.55, 1.75, 1.55, 1.15, 0.75,
];

/// The south–north profile of the terrain, one value per sample row
/// (`TOOL-365`). See [`TERRAIN_X_PROFILE`] for the separable-grid rule.
pub const TERRAIN_Y_PROFILE: [f64; 13] = [
    0.0, 0.0, 0.0, 0.0, 0.0, 0.1, 0.3, 0.6, 0.8, 0.6, 0.4, 0.2, 0.1,
];

/// The terrain's sample grid, row-major over rows (`z[j * cols + i]`,
/// `Heightfield::new`'s order): the separable sum of the two profiles.
///
/// A function rather than a 169-literal table so the zero-twist property is
/// true by construction, not by proofreading.
pub fn terrain_heights() -> Vec<f64> {
    let mut z = Vec::with_capacity(TERRAIN_X_PROFILE.len() * TERRAIN_Y_PROFILE.len());
    for g in TERRAIN_Y_PROFILE {
        for f in TERRAIN_X_PROFILE {
            z.push(f + g);
        }
    }
    z
}

/// The terrain solid's boundary ring: the grid's own perimeter, **resampled
/// to every edge sample**, anticlockwise from the origin corner, as
/// `(x, y)` pairs in metres (`TOOL-365`).
///
/// Resampled because `build_terrain_solid` checks every boundary chord
/// against the surface (`ChordOffSurface`): between two adjacent edge
/// samples the bilinear surface is linear, so each one-cell chord lies on it
/// exactly and the deviation is zero by construction. A four-corner ring
/// over this grid is refused — measured 2026-08-16, deviation 2.25 m on a
/// rough-edged fixture — which is also the recorded limitation of the DEM
/// import's own four-corner boundary.
pub fn terrain_boundary() -> Vec<(f64, f64)> {
    let last = TERRAIN_X_PROFILE.len() - 1; // 12 cells a side
    let extent = last as f64 * TERRAIN_SPACING;
    let step = |k: usize| k as f64 * TERRAIN_SPACING;
    let mut ring = Vec::with_capacity(4 * last);
    for i in 0..last {
        ring.push((step(i), 0.0));
    }
    for j in 0..last {
        ring.push((extent, step(j)));
    }
    for i in 0..last {
        ring.push((extent - step(i), extent));
    }
    for j in 0..last {
        ring.push((0.0, extent - step(j)));
    }
    ring
}
