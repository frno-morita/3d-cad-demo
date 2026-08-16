//! Phase 0 verification gate (`GATE`).
//!
//! The gate is "rebuild the starter scene's shapes — `geometry::seed`, which
//! `seedExampleScene` used to carry its own copy of — as B-rep solids, through
//! `validate.rs` and `tess.rs`, with **no visible difference**".
//! `wasm_api/objects.rs` now does that — and, like `renderer.rs`, it is
//! `#[cfg(target_arch = "wasm32")]`, so `cargo test` cannot see a line of it.
//! "No visible difference" would otherwise be a claim in a commit message that
//! nothing ever re-checks.
//!
//! So the gate is measured here instead, on the host, from the two sides that
//! *are* pure:
//!
//! 1. **The shapes.** Each of the three seed shapes is built through
//!    `kernel::ops::extrude` exactly as `wasm_api/objects.rs` builds it, and
//!    measured on volume, bounds and triangle count. Those three together are
//!    what "looks the same" reduces to for an opaque flat-shaded solid: same
//!    space occupied, same silhouette, same tessellation density.
//!
//!    **Those numbers are frozen literals, and that is a deliberate trade.**
//!    They were read from the f32 mesh builders these solids replaced —
//!    `geometry::extrude` / `geometry::primitives`, the D9 oracle — which `0.8a`
//!    deleted on 2026-08-07 once D9's checklist was complete. A retired oracle
//!    keeps its regression value and loses the ability to re-derive it, so every
//!    literal below is written with the arithmetic that produces it: a footprint
//!    area by the shoelace formula, an `n - 2` ear-clipped cap, a circumradius
//!    that is a bound only because the ring has a vertex on each axis. **Do not
//!    repair a failing assertion by pasting in the number the code now prints.**
//!    Re-derive it, and if the derivation still gives the old number, the change
//!    that moved it is the bug. That is the one thing this file exists to make
//!    impossible, and the oracle used to enforce it for free.
//! 2. **The render origin.** The offset has to be subtracted from the vertices
//!    (`0.5b`), from the camera and from every placement (`GATE`) using **one**
//!    value. When the halves disagree the model shifts by a constant: every
//!    screenshot looks perfect and every pick is wrong. Both halves are measured
//!    against the f64 truth, in f32, which is the only place the difference
//!    shows.
//!
//! **What this file can and cannot do**, stated plainly rather than left to be
//! discovered. It does not execute `renderer.rs`, and it never will: that module
//! is `#[cfg(target_arch = "wasm32")]` and `tests/shaders.rs` records the same
//! limit. What it *does* execute, since `0.7a`, is the arithmetic — the offset
//! is folded by `uniforms::Globals::new` and the placement by
//! `geometry::objects::RenderPlacement`, both pure, both called for real below.
//! Until then the composition was written out a second time here, so this file
//! pinned the *rule* while checking its own copy of it; a sign flipped in
//! `renderer.rs` would have passed. What remains unpinned is narrow and worth
//! naming: that `renderer.rs` calls these with the frame's own origin and passes
//! a **model**-space camera to them.

use aurora::camera::OrbitCamera;
use aurora::command::history::Snapshot;
use aurora::command::tools::mint::mint_extrusion;
use aurora::command::tools::{ElementOptions, FeatureSeq, Workspace};
use aurora::geometry::objects::RenderPlacement;
use aurora::geometry::seed;
use aurora::geometry::MeshData;
use aurora::kernel::ops::extrude::{extrude, Profile};
use aurora::kernel::ops::subtract::subtract;
use aurora::kernel::ops::terrain::build_terrain_solid;
use aurora::kernel::tess::{solid_bounds, tessellate_solid, RenderOrigin};
use aurora::kernel::tol::Tolerance;
use aurora::kernel::topo::id::FeatureId;
use aurora::kernel::topo::{validate_solid, Heightfield, SolidId, Topology};
use aurora::model::{ElementClass, Level};
use aurora::uniforms::{Globals, ObjectData};
use glam::{DMat4, DVec2, DVec3, Mat4, Vec3, Vec4};

// The seed scene these tests measure is `aurora::geometry::seed`, imported
// above, and this file no longer keeps a copy of it (`GATE-1`, D44). It used to:
// a `mod seed` holding `L_PLAN`, `L_PLAN_HEIGHT`, `BOX` and `PRISM` as Rust
// constants, "repeated rather than parsed: the TypeScript is not reachable from
// a Rust test". The chrome is what changed — it builds the scene by calling
// `seed()` rather than by passing its own numbers — so the data is now readable
// from here, and the pairing this file could not have is a compile dependency.
//
// The frozen literals below are unchanged by that move and are still derived by
// hand, per the header. **A number here that disagrees with `geometry::seed` is
// the failure this arrangement exists to produce**: it means the scene moved,
// and the assertion is the report, not the bug.

/// How far a measurement of the render mesh may sit from its frozen number.
///
/// A tenth of a millimetre. Not a precision claim about the kernel — it is f64 —
/// but about the *mesh*: `tess` narrows to f32 at the GPU boundary (invariant 2)
/// and `MeshData::bounds` compares what came out of that narrowing, so the
/// comparison is limited by the render format rather than by the B-rep behind
/// it.
const AGREEMENT_M: f32 = 1.0e-4;
/// The same allowance for a volume, which `MeshData::signed_volume` accumulates
/// as a sum of ~n³ f32 triple products rather than reading one coordinate:
/// 0.01 m³ against the 288 m³ L-plan mass is 3e-5 relative.
const AGREEMENT_M3: f32 = 1.0e-2;

/// The L-plan footprint as the ring `wasm_api/objects.rs#flat_ring` builds it,
/// at `base_z`.
fn l_plan_ring(base_z: f64) -> Vec<DVec3> {
    seed::L_PLAN
        .chunks_exact(2)
        .map(|c| DVec3::new(c[0], c[1], base_z))
        .collect()
}

/// The prism ring `wasm_api/objects.rs#prism_ring` builds, in f64.
fn prism_ring(x: f64, y: f64, z: f64, radius: f64, sides: u32) -> Vec<DVec3> {
    (0..sides.max(3))
        .map(|i| {
            let angle = (f64::from(i) / f64::from(sides.max(3))) * std::f64::consts::TAU;
            DVec3::new(x + radius * angle.cos(), y + radius * angle.sin(), z)
        })
        .collect()
}

/// Extrude `ring` by `sweep`, assert the solid validates, and return its
/// topological volume together with its render-space mesh at `origin`.
fn build(ring: &[DVec3], sweep: DVec3, origin: RenderOrigin) -> (f64, MeshData) {
    let tol = Tolerance::default();
    let mut topo = Topology::new();
    let solid = extrude(
        &mut topo,
        &Profile::polygon(ring, &[]),
        sweep,
        FeatureId::new(1),
        &tol,
    )
    .expect("a seed footprint extrudes");

    // The gate's own assertion, on every shape: the kernel agrees with itself
    // about the solid before anything is drawn from it. `wasm_api/objects.rs`
    // refuses to draw a solid that fails this.
    let defects = validate_solid(&topo, solid, &tol);
    assert!(defects.is_empty(), "seed solid has defects: {defects:?}");

    let volume = topo.solid_volume(solid).expect("a live solid has a volume");
    let mesh = tessellate_solid(&topo, solid, origin, &tol).expect("a straight-edged solid meshes");
    (volume, mesh)
}

/// Assert `mesh` occupies exactly the box `min..max`, to `AGREEMENT_M`.
///
/// Both corners, not a centre and a size: a solid that has lost a face, or grown
/// one, moves one corner and leaves the other where it was.
fn assert_bounds(mesh: &MeshData, min: Vec3, max: Vec3) {
    let (lo, hi) = mesh.bounds().expect("a solid mesh has bounds");
    for (measured, frozen, what) in [(lo, min, "min"), (hi, max, "max")] {
        let error = (measured - frozen).abs().max_element();
        assert!(
            error <= AGREEMENT_M,
            "{what} corner sits {error} m from the frozen {frozen:?}: measured {measured:?}"
        );
    }
}

#[test]
fn the_seed_l_plan_mass_is_a_valid_solid_of_the_footprints_volume() {
    // 90 m² by the shoelace formula, swept 3.2 m. Asserted against arithmetic
    // rather than against the oracle so that a bug shared by both paths — they
    // use the same ear-clipping triangulator — cannot agree its way past the
    // gate.
    let (volume, mesh) = build(
        &l_plan_ring(seed::L_PLAN_BASE_Z),
        DVec3::Z * seed::L_PLAN_HEIGHT,
        RenderOrigin::ZERO,
    );
    assert!(
        (volume - 288.0).abs() < 1.0e-9,
        "L-plan mass measured {volume} m3, not 288"
    );
    // Positive, so the mesh is wound outward: `mesh.wgsl` culls back faces, and
    // an inverted solid renders as a hole in the world.
    assert!(mesh.signed_volume() > 0.0);
}

#[test]
fn the_seed_l_plan_mass_matches_its_frozen_render_numbers() {
    let (_, mesh) = build(
        &l_plan_ring(seed::L_PLAN_BASE_Z),
        DVec3::Z * seed::L_PLAN_HEIGHT,
        RenderOrigin::ZERO,
    );

    // 6 walls of 2 triangles, plus two caps of 4: ear-clipping an n-gon yields
    // n - 2 triangles and the L-plan is a hexagon. 12 + 8 = 20. This is the
    // tessellation-density half of "no visible difference", and the number moves
    // the moment a cap is triangulated differently or a wall is split.
    assert_eq!(mesh.triangle_count(), 20);

    // The footprint's own extremes, swept: x spans 0..12 and y spans 0..11, the
    // notch at (5, 5) being interior, and the sweep is +Z by 3.2.
    assert_bounds(&mesh, Vec3::ZERO, Vec3::new(12.0, 11.0, 3.2));

    // 90 m² by the shoelace formula (12x11 less the 7x6 notch) x 3.2 m — the
    // same truth the topological assertion above uses, measured here through the
    // f32 mesh instead. Not redundant with it: a face wound inward, or dropped
    // and re-added mirrored, keeps both the bounds and the triangle count and
    // shows up only in a signed volume.
    let error = (mesh.signed_volume() - 288.0).abs();
    assert!(
        error <= AGREEMENT_M3,
        "the mesh measures {error} m3 from 288"
    );
}

#[test]
fn the_seed_box_matches_its_frozen_render_numbers() {
    let (x, y, z, width, depth, height) = seed::BOX;
    let (hx, hy) = (width * 0.5, depth * 0.5);
    let ring = [
        DVec3::new(x - hx, y - hy, z),
        DVec3::new(x + hx, y - hy, z),
        DVec3::new(x + hx, y + hy, z),
        DVec3::new(x - hx, y + hy, z),
    ];
    let (volume, mesh) = build(&ring, DVec3::Z * height, RenderOrigin::ZERO);
    assert!((volume - width * depth * height).abs() < 1.0e-9);

    // 6 quad faces of 2 triangles.
    assert_eq!(mesh.triangle_count(), 12);

    // `box_ring` centres its 5 x 6 m footprint on (-7, 3) and rises from z = 0,
    // so x spans -9.5..-4.5 and y spans 0..6, swept 6.5. **The literal is the
    // placed box, not a local one** — the deleted oracle built its box about its
    // own origin and needed a placement transform to land here, while the B-rep
    // puts the footprint where the box goes. That difference is exactly why
    // `wasm_api/objects.rs` can place every solid with the identity, so freezing
    // the placed corners pins the property rather than the old builder's
    // convention.
    assert_bounds(&mesh, Vec3::new(-9.5, 0.0, 0.0), Vec3::new(-4.5, 6.0, 6.5));

    // 5 x 6 x 6.5 = 195 m³ through the f32 mesh, for the winding reason given on
    // the L-plan above.
    let error = (mesh.signed_volume() - 195.0).abs();
    assert!(
        error <= AGREEMENT_M3,
        "the mesh measures {error} m3 from 195"
    );
    assert_eq!(
        (x, y, z),
        (-7.0, 3.0, 0.0),
        "the frozen corners assume this"
    );
}

#[test]
fn the_seed_prism_matches_its_frozen_render_numbers() {
    let (x, y, z, radius, sides, height) = seed::PRISM;
    let ring = prism_ring(x, y, z, radius, sides);
    let (volume, mesh) = build(&ring, DVec3::Z * height, RenderOrigin::ZERO);

    // A regular n-gon of circumradius r has area (n/2) r² sin(2π/n) — still an
    // n-gon, not the cylinder D9 eventually wants, which is the whole reason the
    // silhouette is unchanged.
    let area =
        0.5 * f64::from(sides) * radius * radius * (std::f64::consts::TAU / f64::from(sides)).sin();
    assert!(
        (volume - area * height).abs() < 1.0e-9,
        "prism measured {volume} m3, not {}",
        area * height
    );

    // 16 walls of 2 triangles plus two caps of 14 (n - 2, n = 16): 32 + 28 = 60.
    assert_eq!(mesh.triangle_count(), 60);

    // The bounds are the **circumradius**, not the apothem, and only because
    // `prism_ring` starts on +X and 16 is a multiple of 4: four of its vertices
    // land exactly on the axes through the centre (-7, -5). A prism with an odd
    // side count, or one rotated by half a step, would bound to r·cos(π/n) on two
    // sides and this literal would be wrong for a shape that renders correctly.
    assert_eq!(
        sides % 4,
        0,
        "the frozen corners assume a vertex on each axis"
    );
    assert_bounds(
        &mesh,
        Vec3::new(-7.4, -5.4, 0.0),
        Vec3::new(-6.6, -4.6, 3.2),
    );
    assert_eq!(
        (x, y, z),
        (-7.0, -5.0, 0.0),
        "the frozen corners assume this"
    );
    assert!((radius - 0.4).abs() < 1.0e-12, "and this radius");
}

/// The footprint of a `(x, y, z, width, depth, height)` box constant, as
/// `wasm_api/objects.rs#box_ring` builds it — the wall, door and window
/// constants are all read through this shape (`TOOL-365`).
fn seed_box_ring(x: f64, y: f64, z: f64, width: f64, depth: f64) -> [DVec3; 4] {
    let (hx, hy) = (width * 0.5, depth * 0.5);
    [
        DVec3::new(x - hx, y - hy, z),
        DVec3::new(x + hx, y - hy, z),
        DVec3::new(x + hx, y + hy, z),
        DVec3::new(x - hx, y + hy, z),
    ]
}

/// The seed terrain rebuilt from its constants — `Aurora::seed_site`'s exact
/// inputs: origin ZERO (a topology-resident heightfield's parameter space is
/// model `(x, y)` — see `geometry/seed.rs`), the separable sample grid, the
/// perimeter ring resampled to every edge sample, the frozen base.
fn seed_terrain(topo: &mut Topology) -> SolidId {
    let grid = Heightfield::new(
        DVec3::ZERO,
        seed::TERRAIN_SPACING,
        seed::TERRAIN_SPACING,
        seed::TERRAIN_X_PROFILE.len(),
        seed::TERRAIN_Y_PROFILE.len(),
        seed::terrain_heights(),
    )
    .expect("the seed grid is at least 2x2, finite, positively spaced");
    let ring: Vec<DVec2> = seed::terrain_boundary()
        .into_iter()
        .map(|(x, y)| DVec2::new(x, y))
        .collect();
    build_terrain_solid(
        topo,
        &grid,
        &ring,
        Some(seed::TERRAIN_BASE_Z),
        FeatureId::new(1),
        &Tolerance::default(),
    )
    .expect("the seed terrain builds: every boundary chord lies on the surface by construction")
}

#[test]
fn the_seed_terrain_is_a_valid_solid_of_the_grids_volume() {
    let tol = Tolerance::default();
    let mut topo = Topology::new();
    let solid = seed_terrain(&mut topo);
    let defects = validate_solid(&topo, solid, &tol);
    assert!(defects.is_empty(), "seed terrain has defects: {defects:?}");

    // The volume, by trapezoid sums over the separable grid (`TOOL-365`).
    // h(i, j) = f[i] + g[j], so every bilinear cell is the PLANE
    // (1−u)·f_i + u·f_{i+1} + (1−v)·g_j + v·g_{j+1}: the cell's volume above
    // z = 0 is its area times the mean of its four corners, exactly, for any
    // triangulation. Summed over the 12 x 12 cells of area 16 m²:
    //   Σᵢ (f[i]+f[i+1])/2 = f0/2 + (f1+…+f11) + f12/2
    //                      = −0.025 + (4·(−0.05) + 0.15+0.55+1.15+1.55+1.75+1.55+1.15) + 0.375
    //                      = −0.025 + 7.65 + 0.375 = 8.0
    //   Σⱼ (g[j]+g[j+1])/2 = 0 + (0.1+0.3+0.6+0.8+0.6+0.4+0.2) + 0.05 = 3.05
    //   above z = 0:  16 · 12 · (8.0 + 3.05) = 2121.6 m³
    //   base slab:    48 · 48 · 1.0          = 2304.0 m³ (base at −1)
    //   total:                                  4425.6 m³
    let volume = topo.solid_volume(solid).expect("a live solid has a volume");
    assert!(
        (volume - 4425.6).abs() < 1.0e-9,
        "seed terrain measured {volume} m3, not 4425.6"
    );

    // `solid_bounds` is **vertex** bounds by contract (tess.rs), and a
    // heightfield face's interior samples are not vertices — so its ceiling
    // is the BOUNDARY ring's own peak, which sits on the north edge at
    // f[9] + g[12] = 1.75 + 0.1 = 1.85 m, NOT the surface's interior peak
    // (f[9] + g[8] = 2.55 m — the render-numbers test pins that one through
    // the mesh). The two numbers differing is the measured consequence of
    // the vertex-only contract for any terrain that rises above its
    // boundary; pinned here so the day `solid_bounds` learns about interior
    // samples, this assertion reports the improvement.
    let (lo, hi) = solid_bounds(&topo, solid).expect("a live solid has bounds");
    assert!(
        (lo - DVec3::new(0.0, 0.0, -1.0)).abs().max_element() < 1.0e-9,
        "terrain min corner at {lo:?}"
    );
    assert!(
        (hi - DVec3::new(48.0, 48.0, 1.85)).abs().max_element() < 1.0e-9,
        "terrain vertex-bounds max corner at {hi:?}"
    );
}

#[test]
fn the_seed_terrain_matches_its_frozen_render_numbers() {
    let tol = Tolerance::default();
    let mut topo = Topology::new();
    let solid = seed_terrain(&mut topo);
    let mesh = tessellate_solid(&topo, solid, RenderOrigin::ZERO, &tol)
        .expect("a heightfield solid meshes");

    // The mesh corners are the same frozen extremes, through f32.
    assert_bounds(
        &mesh,
        Vec3::new(0.0, 0.0, -1.0),
        Vec3::new(48.0, 48.0, 2.55),
    );

    // Wound outward, and the fanned mesh reproduces the bilinear volume: the
    // zero-twist grid makes every cell planar, so the clip-and-fan pass can
    // only re-triangulate exact geometry. The band is wider than
    // `AGREEMENT_M3` for an honest reason: `signed_volume` sums f32 triple
    // products of coordinates up to 48 m over ~500 triangles (~0.01 m³ of
    // representable error each at that magnitude), where the masses' sums sit
    // an order of magnitude lower on both counts. 2 m³ against 4425.6 m³ is
    // 4.5e-4 relative.
    //
    // The triangle count is deliberately NOT pinned (unlike the masses'): the
    // count of a trimmed heightfield face is the clip pass's fan seams, a
    // tess implementation detail with no hand derivation — the strided
    // vertex-is-a-sample invariant is tess's own test (`TOOL-309` extends
    // it), and the geometry here is pinned by volume and bounds instead.
    let volume = mesh.signed_volume();
    assert!(volume > 0.0, "the terrain mesh is wound inward");
    assert!(
        (volume - 4425.6).abs() <= 2.0,
        "the terrain mesh measures {volume} m3, {} m3 from 4425.6",
        (volume - 4425.6).abs()
    );
}

#[test]
fn the_seed_wall_less_its_openings_is_the_arithmetic_volume() {
    // The wall and its two voids, rebuilt from the constants exactly as
    // `seed()` mints them, cut with the same subtract op `mint_extrusion`'s
    // `Class=Opening` branch drives. The door's base lies IN the wall's base
    // plane — the eruption family `TOOL-279` taught the op, the Door tool's
    // own geometry — and the window is strictly interior in x and z.
    let tol = Tolerance::default();
    let mut topo = Topology::new();
    let build = |topo: &mut Topology, c: (f64, f64, f64, f64, f64, f64), feature: u32| {
        let (x, y, z, width, depth, height) = c;
        let ring = seed_box_ring(x, y, z, width, depth);
        extrude(
            topo,
            &Profile::polygon(&ring, &[]),
            DVec3::Z * height,
            FeatureId::new(feature),
            &tol,
        )
        .expect("a seed box footprint extrudes")
    };
    let wall = build(&mut topo, seed::WALL, 1);
    let door = build(&mut topo, seed::DOOR, 2);
    let window = build(&mut topo, seed::WINDOW, 3);

    let cut_once = subtract(&mut topo, wall, door, FeatureId::new(4), &tol)
        .expect("the door void cuts the wall (the TOOL-279 eruption family)");
    let cut = subtract(&mut topo, cut_once, window, FeatureId::new(5), &tol)
        .expect("the window void cuts the once-cut wall");
    let defects = validate_solid(&topo, cut, &tol);
    assert!(defects.is_empty(), "cut wall has defects: {defects:?}");

    // 8 · 0.3 · 3 = 7.2 m³ gross. Each cut removes its void's intersection
    // with the wall's own 0.3 m thickness (the void pierces 1 mm past each
    // face, so the overhang is outside the wall and removes nothing):
    // door 1.0 · 0.3 · 2.1 = 0.63, window 1.5 · 0.3 · 1.2 = 0.54.
    // 7.2 − 0.63 − 0.54 = 6.03 m³.
    let volume = topo.solid_volume(cut).expect("a live solid has a volume");
    assert!(
        (volume - 6.03).abs() < 1.0e-9,
        "cut wall measured {volume} m3, not 6.03"
    );

    // The outer faces are untouched by interior cuts: the box the constants
    // span, from `seed_box_ring`'s centred footprint — x 2..10, y ±0.15
    // about −5, z 0..3.
    let (lo, hi) = solid_bounds(&topo, cut).expect("a live solid has bounds");
    assert!(
        (lo - DVec3::new(2.0, -5.15, 0.0)).abs().max_element() < 1.0e-9,
        "cut wall min corner at {lo:?}"
    );
    assert!(
        (hi - DVec3::new(10.0, -4.85, 3.0)).abs().max_element() < 1.0e-9,
        "cut wall max corner at {hi:?}"
    );
}

/// The whole composition through the one minting path, on the host —
/// `Aurora::seed()`'s exact option spellings against `mint_extrusion`, plus
/// the terrain and level tail it mirrors (`TOOL-365`). What the wasm-gated
/// `seed()` cannot have as a test, this is: classes, names, levels, the
/// hosted cuts and the filling contract, measured end to end.
#[test]
fn the_seed_composition_mints_end_to_end_on_the_host() {
    let mut state = Snapshot::default();
    let mut features = FeatureSeq::new();
    let tol = *state.document.tolerance();

    for (name, elevation) in seed::LEVELS {
        state
            .document
            .add_level(Level::new(name, elevation).expect("a finite seed elevation"));
    }

    let named = |name: &str| {
        let mut options = ElementOptions::default();
        options.set(ElementOptions::NAME, Some(name));
        options
    };
    let classed = |class: &str, name: &str| {
        let mut options = named(name);
        options.set(ElementOptions::CLASS, Some(class));
        options
    };
    let mint = |state: &mut Snapshot,
                features: &mut FeatureSeq,
                ring: &[DVec3],
                height: f64,
                options: &ElementOptions| {
        mint_extrusion(
            &mut Workspace {
                state,
                features,
                tol,
            },
            ring,
            height,
            options,
        )
        .expect("a seed shape mints")
    };

    let plan: Vec<DVec3> = seed::L_PLAN
        .chunks_exact(2)
        .map(|c| DVec3::new(c[0], c[1], seed::L_PLAN_BASE_Z))
        .collect();
    let l_plan = mint(
        &mut state,
        &mut features,
        &plan,
        seed::L_PLAN_HEIGHT,
        &named("L-plan mass"),
    );

    let (x, y, z, width, depth, height) = seed::WALL;
    let ring = seed_box_ring(x, y, z, width, depth);
    let wall = mint(
        &mut state,
        &mut features,
        &ring,
        height,
        &classed("Wall", "Wall"),
    );

    let (x, y, z, width, depth, height) = seed::DOOR;
    let ring = seed_box_ring(x, y, z, width, depth);
    let door_void = mint(
        &mut state,
        &mut features,
        &ring,
        height,
        &classed("Opening", "Door opening"),
    );
    let door = mint(
        &mut state,
        &mut features,
        &ring,
        height,
        &classed("Door", "Door"),
    );

    let (x, y, z, width, depth, height) = seed::WINDOW;
    let ring = seed_box_ring(x, y, z, width, depth);
    let window_void = mint(
        &mut state,
        &mut features,
        &ring,
        height,
        &classed("Opening", "Window opening"),
    );
    let window = mint(
        &mut state,
        &mut features,
        &ring,
        height,
        &classed("Window", "Window"),
    );

    // The classes the options forced, and the one the heuristic answered.
    let class = |id| state.document.element(id).expect("live").class();
    assert_eq!(
        class(l_plan),
        ElementClass::Generic,
        "the mass stays unclassed"
    );
    assert_eq!(class(wall), ElementClass::Wall);
    assert_eq!(class(door_void), ElementClass::Opening);
    assert_eq!(class(door), ElementClass::Door);
    assert_eq!(class(window_void), ElementClass::Opening);
    assert_eq!(class(window), ElementClass::Window);

    // The hosted-subtract relations `seed()` promises a fresh document:
    // both voids cut the wall, each filling seats its void's own solid.
    assert_eq!(
        state.document.openings_of(wall),
        [door_void, window_void],
        "the wall hosts exactly its two seed openings"
    );
    assert_eq!(state.document.filling_of(door_void), Some(door));
    assert_eq!(state.document.filling_of(window_void), Some(window));
    let solid = |id| state.document.element(id).expect("live").solid();
    assert_eq!(
        solid(door),
        solid(door_void),
        "a filling adopts the void's own solid (fill_opening's contract)"
    );

    // The cut wall carries the arithmetic volume the subtract test derives.
    let wall_solid = solid(wall).expect("the wall keeps a solid");
    let volume = state
        .topology
        .solid_volume(wall_solid)
        .expect("a live solid has a volume");
    assert!(
        (volume - 6.03).abs() < 1.0e-9,
        "the minted wall measures {volume} m3, not 6.03"
    );

    // Levels: everything minted at the ground resolves to "Level 1" (the
    // level_below rule over LEVELS), and the terrain's −1 m base sits below
    // every level, so the Site mints unlevelled — the DEM import's own answer.
    let level_1 = state
        .document
        .levels()
        .find(|(_, level)| level.name() == "Level 1")
        .map(|(id, _)| id)
        .expect("the seed adds Level 1");
    let level_of = |state: &Snapshot, id| state.document.element(id).expect("live").level();
    for id in [l_plan, wall, door_void, door, window_void, window] {
        assert_eq!(
            level_of(&state, id),
            Some(level_1),
            "everything sits on Level 1"
        );
    }

    let terrain = seed_terrain(&mut state.topology);
    let site = state.document.add_element(ElementClass::Site);
    let wired = state.document.element_mut(site).is_some_and(|element| {
        element.set_name(Some("Site".to_owned()));
        element.set_solid(Some(terrain)).is_ok()
    });
    assert!(wired, "the Site element wires its terrain solid");
    assert_eq!(
        level_of(&state, site),
        None,
        "the terrain's base is below every level"
    );

    // The names the panel shows — element facts now, not chrome labels.
    let name = |id| {
        state
            .document
            .element(id)
            .expect("live")
            .name()
            .map(str::to_owned)
    };
    assert_eq!(name(l_plan).as_deref(), Some("L-plan mass"));
    assert_eq!(name(wall).as_deref(), Some("Wall"));
    assert_eq!(name(door).as_deref(), Some("Door"));
    assert_eq!(name(window).as_deref(), Some("Window"));
    assert_eq!(name(site).as_deref(), Some("Site"));
}

#[test]
fn the_seed_scene_needs_no_render_offset_at_all() {
    // The strongest form of "no visible difference": the seed scene sits close
    // enough to the model origin that `for_bounds` snaps to zero, so render space
    // *is* model space and every f32 value reaching the GPU is the value it was
    // before this task. If this ever fails, the first load of the app has moved
    // and the gate's claim needs re-arguing rather than re-asserting.
    let boxed =
        |(x, y, z, w, d, _h): (f64, f64, f64, f64, f64, f64)| seed_box_ring(x, y, z, w, d).to_vec();
    let mut min = DVec3::splat(f64::INFINITY);
    let mut max = DVec3::splat(f64::NEG_INFINITY);
    for (ring, height) in [
        (l_plan_ring(seed::L_PLAN_BASE_Z), seed::L_PLAN_HEIGHT),
        (boxed(seed::BOX), seed::BOX.5),
        (
            {
                let (x, y, z, r, n, _) = seed::PRISM;
                prism_ring(x, y, z, r, n)
            },
            seed::PRISM.5,
        ),
        // The composed scene's additions (`TOOL-365`). The voids sit inside
        // the wall in x and z but pierce it by a millimetre in y, so they
        // are folded rather than assumed covered; the cut wall's own bounds
        // are the uncut extrusion's (interior cuts move no outer face).
        (boxed(seed::WALL), seed::WALL.5),
        (boxed(seed::DOOR), seed::DOOR.5),
        (boxed(seed::WINDOW), seed::WINDOW.5),
    ] {
        let tol = Tolerance::default();
        let mut topo = Topology::new();
        let solid = extrude(
            &mut topo,
            &Profile::polygon(&ring, &[]),
            DVec3::Z * height,
            FeatureId::new(1),
            &tol,
        )
        .expect("a seed footprint extrudes");
        let (lo, hi) = solid_bounds(&topo, solid).expect("a live solid has bounds");
        min = min.min(lo);
        max = max.max(hi);
    }

    // And the terrain, whose 48 m quadrant is what pulls the scene's centre
    // east — still well inside half a `RenderOrigin::GRID` cell of the model
    // origin.
    {
        let mut topo = Topology::new();
        let solid = seed_terrain(&mut topo);
        let (lo, hi) = solid_bounds(&topo, solid).expect("a live solid has bounds");
        min = min.min(lo);
        max = max.max(hi);
    }

    assert_eq!(
        RenderOrigin::for_bounds(min, max),
        Some(RenderOrigin::ZERO),
        "the seed scene's bounds are {min:?}..{max:?}"
    );
}

/// The uniform block `renderer.rs` uploads for a frame drawn at `origin`.
///
/// The camera is handed over in **model** space, exactly as `renderer.rs` hands
/// it over: folding the offset is `Globals::new`'s job (`0.7a`), so calling it is
/// how this file stops having its own copy of the formula.
fn frame(camera: &OrbitCamera, aspect: f64, origin: RenderOrigin) -> Globals {
    Globals::new(
        camera.view_projection(aspect),
        origin,
        camera.eye(),
        DVec3::Z,
        [0.0; 4],
        // The gate exercises the offset folding and the cull composition; no
        // fixture here cuts a section, so the block carries `None` — the same
        // value a frame with no live section uploads.
        None,
    )
}

/// Project a vertex the way the GPU does: the uploaded (already f32) matrix
/// against an already-narrowed position. Doing the product in f32 is the point —
/// `view_proj * vertex` cancels two large numbers inside the shader, and that
/// cancellation is what the render origin exists to prevent.
///
/// `position` is whatever the vertex buffer holds, so a caller chooses the space
/// deliberately; pairing a render-space vertex with a model-space `globals` is a
/// case measured below, not an accident to be prevented by a type here.
fn ndc_as_the_gpu_would(globals: &Globals, position: Vec3) -> Vec3 {
    let m = Mat4::from_cols_array_2d(&globals.view_proj);
    let clip: Vec4 = m * position.extend(1.0);
    clip.truncate() / clip.w
}

#[test]
fn the_camera_and_the_vertices_agree_and_the_offset_is_what_makes_them_accurate() {
    // A site-scale document: a 4 m box at a coordinate a surveyor would hand you,
    // deliberately not a power of two (the `0.1` lesson — `1e4 + 3.0` is an exact
    // f32, so a round fixture measures nothing).
    let base = DVec3::new(12345.6789, -9876.54321, 1234.5678);
    let ring = [
        base,
        base + DVec3::X * 4.0,
        base + DVec3::new(4.0, 4.0, 0.0),
        base + DVec3::Y * 4.0,
    ];
    let origin = RenderOrigin::for_bounds(base, base + DVec3::new(4.0, 4.0, 3.0))
        .expect("finite bounds derive an origin");
    assert_ne!(
        origin,
        RenderOrigin::ZERO,
        "the fixture must move the origin"
    );

    let (_, mesh) = build(&ring, DVec3::Z * 3.0, origin);
    let camera = OrbitCamera {
        target: base,
        ..Default::default()
    };
    let aspect = 16.0 / 9.0;

    // The two uniform blocks a frame could upload: the right one, and the one a
    // renderer that forgot the origin would. Both come from the real
    // `Globals::new`, which is what `0.7a` moved out of `renderer.rs`.
    let offset_frame = frame(&camera, aspect, origin);
    let no_offset_frame = frame(&camera, aspect, RenderOrigin::ZERO);

    let corner = base + DVec3::new(4.0, 4.0, 3.0);
    let truth = {
        let clip = camera.view_projection(aspect) * corner.extend(1.0);
        (clip.truncate() / clip.w).as_vec3()
    };

    // **A disagreement between the two halves is catastrophic, not subtle.**
    // Render-space vertices — which is what `build` above produced — under a
    // camera that never got the offset put this corner at NDC ~(30.6, 5.7):
    // thirty screens to the right, i.e. an empty viewport. Worth pinning,
    // because the intuition the `0.5b` notes warn about is the opposite one:
    // that a mismatched origin shifts the picture slightly. It does that only
    // when the two origins are *close*; when one of them is zero the model is
    // simply gone.
    let mismatched =
        ndc_as_the_gpu_would(&no_offset_frame, origin.to_render(corner).as_vec3()).abs();
    assert!(
        mismatched.max_element() > 1.0,
        "a mismatched origin left the corner inside the NDC cube at {mismatched:?}, so this \
         fixture no longer demonstrates the failure"
    );

    // In f32 — what actually reaches the shader — folding the offset is more
    // accurate, but only by ~8x here (1.5e-6 vs 1.2e-5 NDC, both well under a
    // hundredth of a pixel at 2000 px wide). **That measurement is the finding:**
    // within the ±1e4 m model bound (D8) the camera half of the offset is a
    // *consistency* requirement, not a precision fix. The precision argument is
    // the vertex half's, where f32 storage quantises 1e4 m to ~1 mm — `0.5b`
    // measures that one.
    let with_offset = (ndc_as_the_gpu_would(&offset_frame, origin.to_render(corner).as_vec3())
        - truth)
        .abs()
        .max_element();
    let without_offset = (ndc_as_the_gpu_would(&no_offset_frame, corner.as_vec3()) - truth)
        .abs()
        .max_element();
    assert!(
        with_offset < 1.0e-4,
        "the offset path is off by {with_offset} in NDC"
    );
    assert!(
        with_offset < without_offset,
        "folding the offset was no more accurate than not: {with_offset} vs {without_offset} in NDC"
    );

    // The mesh the camera is looking at was built against the same origin, and
    // its coordinates are metres rather than site coordinates. That is the whole
    // mechanism in one assertion.
    let (lo, hi) = mesh.bounds().expect("a solid mesh has bounds");
    assert!(
        lo.abs().max_element() < 1024.0 && hi.abs().max_element() < 1024.0,
        "render-space bounds {lo:?}..{hi:?} are not near the origin"
    );
}

#[test]
fn a_model_local_placement_carries_the_offset_the_camera_folded() {
    // The ground quad's case, and every future placed instance: a mesh built
    // about the *model* origin is placed with `translate(-offset)`, and must land
    // where the un-offset path would have drawn it. Getting the sign wrong here
    // is the classic form of the constant shift — it moves the model by twice the
    // offset, and looks perfectly fine until something is picked.
    let origin = RenderOrigin::for_bounds(
        DVec3::new(8000.0, 8000.0, 0.0),
        DVec3::new(8100.0, 8100.0, 10.0),
    )
    .expect("finite bounds derive an origin");
    let camera = OrbitCamera {
        target: DVec3::new(8050.0, 8050.0, 5.0),
        ..Default::default()
    };
    let aspect = 16.0 / 9.0;

    // Both halves through the real code: `RenderPlacement::from_model` is where
    // the sign of a placement's offset is decided (`renderer.rs` builds the
    // ground quad's placement with exactly this call), and `ObjectData::new` is
    // the narrowing point, so the placement is compared through them rather than
    // around them.
    let placement = ObjectData::new(
        RenderPlacement::from_model(origin, DMat4::IDENTITY).matrix(),
        [1.0; 4],
    );
    let model = Mat4::from_cols_array_2d(&placement.model);

    // A vertex of a model-local mesh: the corner of the ground quad, in metres
    // about the model origin.
    let local = Vec3::new(-2000.0, 2000.0, 0.0);
    let placed = model * local.extend(1.0);
    let through_placement = {
        let clip = Mat4::from_cols_array_2d(&frame(&camera, aspect, origin).view_proj) * placed;
        clip.truncate() / clip.w
    };
    let truth = {
        let clip = camera.view_projection(aspect) * local.as_dvec3().extend(1.0);
        (clip.truncate() / clip.w).as_vec3()
    };
    let error = (through_placement - truth).abs().max_element();
    assert!(
        error < 1.0e-3,
        "the placed model-local vertex landed {error} away in NDC"
    );
}
