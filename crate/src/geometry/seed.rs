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
//! Numbers only. The names the object list shows — "L-plan mass", "Wall",
//! "Site" — are `Name=` options the boundary's `seed()` passes at mint time
//! (`TOOL-365`; they are document facts, but presentation ones the gate never
//! measures), and the level names live beside their elevations below because
//! `Level::new` takes both. What is *drawn* is here.
//!
//! Each item's field order is the argument order of the call that consumes it,
//! so the two read together.
//!
//! Since `TOOL-365` the scene is a small composed site, not three shapes: the
//! three masses (unchanged, and their gate literals with them), two named
//! levels, a wall south of the L-plan hosting a door and a window cut through
//! the real hosted-subtract path, and a synthetic heightfield terrain in the
//! `[0, 48] × [0, 48]` quadrant. The quadrant is not a taste choice: a
//! topology-resident heightfield's parameter space **is** model `(x, y)`
//! (`validate.rs#check_edge_on_face` states it; `tess.rs#grid_point` adds
//! `origin.x/y` where the terrain builder's vertices use ring coordinates
//! raw), so the grid origin must stay `(0, 0, 0)` and the patch lives where
//! the parameters do. Measured 2026-08-16: a nonzero x/y origin builds a
//! solid whose every heightfield edge fails validation
//! (`UndeterminedProjection`).

/// The concave L-shaped floor plan, flat `[x0, y0, x1, y1, ...]` in metres.
///
/// Concave on purpose: the notch at `(5, 5)` is what exercises the ear-clipping
/// triangulator, and it is interior, so the footprint's extremes are still
/// `0..12` by `0..11`.
pub const L_PLAN: [f64; 12] = [
    0.0, 0.0, 12.0, 0.0, 12.0, 5.0, 5.0, 5.0, 5.0, 11.0, 0.0, 11.0,
];

/// The plane the L-plan footprint is drawn on, and the base of its sweep.
pub const L_PLAN_BASE_Z: f64 = 0.0;

/// How far the L-plan footprint sweeps along +Z, in metres.
pub const L_PLAN_HEIGHT: f64 = 3.2;

/// The block set back from the mass: `(x, y, z, width, depth, height)`.
///
/// `(x, y)` is the centre of the footprint and `z` its base, as
/// `wasm_api/objects.rs#box_ring` reads it; `height` is the sweep handed to
/// `add_solid` beside that ring.
pub const BOX: (f64, f64, f64, f64, f64, f64) = (-7.0, 3.0, 0.0, 5.0, 6.0, 6.5);

/// The column: `(x, y, z, radius, sides, height)`, as
/// `wasm_api/objects.rs#prism_ring` reads it.
///
/// A regular N-gon of straight edges, not a cylinder — `radius` is the
/// circumradius, and the ring starts on +X.
pub const PRISM: (f64, f64, f64, f64, u32, f64) = (-7.0, -5.0, 0.0, 0.4, 16, 3.2);

/// The two levels a new document opens with: `(name, elevation)` in metres,
/// in `Level::new`'s argument order (`TOOL-365`).
///
/// "Level 1" at the ground plane so every shape minted at `z = 0` resolves to
/// it (the `level_below` rule), "Level 2" at the L-plan's head so the Levels
/// panel and the level-grouped schedule open with a real storey stack rather
/// than empty.
pub const LEVELS: [(&str, f64); 2] = [("Level 1", 0.0), ("Level 2", 3.2)];

/// The wall south of the L-plan: `(x, y, z, width, depth, height)`, read by
/// `wasm_api/objects.rs#box_ring` exactly as [`BOX`] is (`TOOL-365`).
///
/// An 8 m run along X, 300 mm thick, 3 m high — proportions `classify`'s wall
/// rule reads as a wall on its own (`h ≥ 2t`, `l ≥ 4t`), though the boundary
/// forces `Class=Wall` as `WallTool` does. It hosts [`DOOR`] and [`WINDOW`].
pub const WALL: (f64, f64, f64, f64, f64, f64) = (6.0, -5.0, 0.0, 8.0, 0.3, 3.0);

/// The door's void through [`WALL`]: `(x, y, z, width, depth, height)` for
/// `box_ring`, minted `Class=Opening` then filled `Class=Door` (`TOOL-365`).
///
/// The base sits **in the wall's own base plane** — the eruption family
/// `TOOL-279` taught the subtract op, exactly what `OpeningTool` mints for a
/// door — and the head stays under the wall's. The depth is the wall's
/// thickness plus a millimetre past each face (`OpeningTool`'s own rule), so
/// the cut pierces whole.
pub const DOOR: (f64, f64, f64, f64, f64, f64) = (4.0, -5.0, 0.0, 1.0, 0.302, 2.1);

/// The window's void through [`WALL`]: same fields, same route as [`DOOR`],
/// filled `Class=Window` (`TOOL-365`).
///
/// Strictly interior to the wall's faces in x and z (sill 950 mm, head
/// 2150 mm — deliberately sharing no plane with the door's head at 2100 mm),
/// piercing in y as the door does.
pub const WINDOW: (f64, f64, f64, f64, f64, f64) = (7.5, -5.0, 0.95, 1.5, 0.302, 1.2);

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
/// under the `z = 0` ground grid lines (no z-fighting) and under the L-plan's
/// base.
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
