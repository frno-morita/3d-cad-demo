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
//! 1. **The shapes.** The seed's plates, wall runs and hosted openings are
//!    built through `kernel::ops::extrude` exactly as `wasm_api/objects.rs`
//!    builds them, and measured on volume, bounds and triangle count. Those
//!    three together are what "looks the same" reduces to for an opaque
//!    flat-shaded solid: same space occupied, same silhouette, same
//!    tessellation density.
//!
//!    **Those numbers are frozen literals, and that is a deliberate trade.**
//!    Every literal below is written with the arithmetic that produces it: a
//!    box's `w · d · h`, a void's intersection with its host's thickness, a
//!    terrain volume by trapezoid sums over the separable grid. **Do not
//!    repair a failing assertion by pasting in the number the code now
//!    prints.** Re-derive it, and if the derivation still gives the old
//!    number, the change that moved it is the bug. That is the one thing this
//!    file exists to make impossible.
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
// above, and this file no longer keeps a copy of it (`GATE-1`, D44). It used
// to: a `mod seed` holding the three masses' constants as Rust, "repeated
// rather than parsed: the TypeScript is not reachable from a Rust test". The
// chrome is what changed — it builds the scene by calling `seed()` rather
// than by passing its own numbers — so the data is now readable from here,
// and the pairing this file could not have is a compile dependency. Since
// `TOOL-414` the scene is a small house on the terrain, and every shape in
// it is a centred box constant of the same `(x, y, z, w, d, h)` shape.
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
/// 0.01 m³ against the ~117 m³ ground slab is 9e-5 relative.
const AGREEMENT_M3: f32 = 1.0e-2;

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

/// The footprint of a `(x, y, z, width, depth, height)` box constant, as
/// `wasm_api/objects.rs#box_ring` builds it — every shape in the house is a
/// constant of that shape read through this ring (`TOOL-414`).
fn seed_box_ring(x: f64, y: f64, z: f64, width: f64, depth: f64) -> [DVec3; 4] {
    let (hx, hy) = (width * 0.5, depth * 0.5);
    [
        DVec3::new(x - hx, y - hy, z),
        DVec3::new(x + hx, y - hy, z),
        DVec3::new(x + hx, y + hy, z),
        DVec3::new(x - hx, y + hy, z),
    ]
}

/// A box constant through `build`: extruded, validated, measured.
fn build_box(c: (f64, f64, f64, f64, f64, f64)) -> (f64, MeshData) {
    let (x, y, z, width, depth, height) = c;
    let ring = seed_box_ring(x, y, z, width, depth);
    build(&ring, DVec3::Z * height, RenderOrigin::ZERO)
}

/// The placed corners a box constant spans, as `seed_box_ring` centres it.
fn box_corners(c: (f64, f64, f64, f64, f64, f64)) -> (Vec3, Vec3) {
    let (x, y, z, width, depth, height) = c;
    let (hx, hy) = (width * 0.5, depth * 0.5);
    (
        Vec3::new((x - hx) as f32, (y - hy) as f32, z as f32),
        Vec3::new((x + hx) as f32, (y + hy) as f32, (z + height) as f32),
    )
}

#[test]
fn the_seed_ground_slab_is_a_valid_solid_of_the_footprints_volume() {
    // 12.4 × 9.4 × 0.25 = 29.14 m³. Asserted against arithmetic rather than
    // against the oracle so that a bug shared by both paths cannot agree its
    // way past the gate.
    let (volume, mesh) = build_box(seed::GROUND_SLAB);
    let expected = 12.4 * 9.4 * 0.25;
    assert!(
        (volume - expected).abs() < 1.0e-9,
        "ground slab measured {volume} m3, not {expected}"
    );
    // Positive, so the mesh is wound outward: `mesh.wgsl` culls back faces, and
    // an inverted solid renders as a hole in the world.
    assert!(mesh.signed_volume() > 0.0);
}

#[test]
fn the_seed_slabs_and_roof_match_their_frozen_render_numbers() {
    // The three horizontal plates are one shape at three heights: the same
    // 12.4 × 9.4 footprint centred on (8, 22.5), 0.25 thick, tops at z = 0
    // (ground floor), z = 3.05 (Level 2's 3.0 m elevation — the slab's top
    // is the finished floor, so it *passes* the level) and z = 6.45 (roof).
    // 6 quad faces of 2 triangles each — the tessellation-density half of
    // "no visible difference".
    for (c, top) in [
        (seed::GROUND_SLAB, 0.0),
        (seed::UPPER_SLAB, 3.05),
        (seed::ROOF_SLAB, 6.45),
    ] {
        let (_, _, z, width, depth, height) = c;
        let (volume, mesh) = build_box(c);
        assert!((volume - width * depth * height).abs() < 1.0e-9);
        assert_eq!(mesh.triangle_count(), 12);
        let (min, max) = box_corners(c);
        assert_bounds(&mesh, min, max);
        assert!(
            ((z + height) - top).abs() < 1.0e-12,
            "this plate's top is the frozen {top}"
        );
        // The f32 mesh measures the same volume, for the winding reason the
        // ground slab's validity test gives.
        let expected = (width * depth * height) as f32;
        let error = (mesh.signed_volume() - expected).abs();
        assert!(
            error <= AGREEMENT_M3,
            "the mesh measures {error} m3 from {expected}"
        );
    }
}

#[test]
fn the_seed_wall_runs_classify_as_walls_and_the_plates_as_slabs() {
    // The house's whole point (`TOOL-414`): the seed demonstrates `classify`
    // (D50), so nothing but the roof forces a `Class=`. Every wall run reads
    // `Wall` on its proportions (h ≥ 2t, l ≥ 4t) and every plate `Slab`
    // (t ≥ 2h) — measured through the real `classify` on the rings
    // `seed()` builds, so a constant edited out of proportion fails here
    // rather than shipping a scene of `Generic` prisms.
    use aurora::command::tools::mint::classify;
    let classified = |c: (f64, f64, f64, f64, f64, f64)| {
        let (x, y, z, width, depth, height) = c;
        let ring = seed_box_ring(x, y, z, width, depth);
        classify(&ring, height)
    };
    for c in [
        seed::SOUTH_WALL_GROUND,
        seed::NORTH_WALL_GROUND,
        seed::WEST_WALL_GROUND,
        seed::EAST_WALL_GROUND,
        seed::INTERIOR_WALL_SOUTH,
        seed::INTERIOR_WALL_NORTH,
        seed::SOUTH_WALL_UPPER,
        seed::NORTH_WALL_UPPER,
        seed::WEST_WALL_UPPER,
        seed::EAST_WALL_UPPER,
        seed::INTERIOR_WALL_UPPER,
    ] {
        assert_eq!(
            classified(c),
            ElementClass::Wall,
            "{c:?} does not read as a wall on its proportions"
        );
    }
    for c in [seed::GROUND_SLAB, seed::UPPER_SLAB, seed::ROOF_SLAB] {
        assert_eq!(
            classified(c),
            ElementClass::Slab,
            "{c:?} does not read as a slab on its proportions"
        );
    }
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
fn the_seed_hosted_walls_less_their_openings_are_the_arithmetic_volumes() {
    // Every host and its voids, rebuilt from the constants exactly as
    // `seed()` mints them, cut with the same subtract op `mint_extrusion`'s
    // `Class=Opening` branch drives. The doors' bases lie IN their host's
    // base plane — the eruption family `TOOL-279` taught the op, the Door
    // tool's own geometry — and the windows are strictly interior.
    let tol = Tolerance::default();
    let mut topo = Topology::new();
    let mut build = {
        let mut feature = 0u32;
        move |topo: &mut Topology, c: (f64, f64, f64, f64, f64, f64)| {
            feature += 1;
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
        }
    };
    // The cut features number from 100 on, clear of the mints above.
    let mut cut_feature = 100u32;

    // A void removes only its intersection with its host's thickness: it
    // pierces 1 mm past each face, so the overhang is outside the wall and
    // removes nothing. `cut volume = gross − Σ (opening w × h × 0.2)`. The
    // long runs are 11.6 m (stopped between the gables' inner faces), gross
    // 11.6 × 0.2 × 3.2 = 7.424 m³.
    /// A `(x, y, z, w, d, h)` box constant — the shape every seed constant
    /// takes.
    type BoxC = (f64, f64, f64, f64, f64, f64);
    let cases: [(BoxC, &[BoxC], f64); 6] = [
        (
            seed::SOUTH_WALL_GROUND,
            &[
                seed::ENTRY_DOOR,
                seed::GARDEN_DOOR,
                seed::LIVING_WINDOWS[0],
                seed::LIVING_WINDOWS[1],
            ],
            // 7.424 − (0.9·2.1 + 1.6·2.2 + 2·(2.0·1.4))·0.2
            7.424 - (0.9 * 2.1 + 1.6 * 2.2 + 2.0 * (2.0 * 1.4)) * 0.2,
        ),
        (
            seed::NORTH_WALL_GROUND,
            &[seed::KITCHEN_WINDOW, seed::BEDROOM_WINDOW],
            // 7.424 − (1.8·1.4 + 1.5·1.4)·0.2
            7.424 - (1.8 * 1.4 + 1.5 * 1.4) * 0.2,
        ),
        (
            seed::INTERIOR_WALL_SOUTH,
            &[seed::INTERIOR_DOORS[0]],
            // 0.2 × 4.24 × 3.0 = 2.544 − (0.8·2.0)·0.2
            2.544 - (0.8 * 2.0) * 0.2,
        ),
        (
            seed::INTERIOR_WALL_NORTH,
            &[seed::INTERIOR_DOORS[1]],
            2.544 - (0.8 * 2.0) * 0.2,
        ),
        (
            seed::SOUTH_WALL_UPPER,
            &[seed::LANDING_WINDOW],
            // 7.424 − (1.5·1.5)·0.2
            7.424 - (1.5 * 1.5) * 0.2,
        ),
        (
            seed::NORTH_WALL_UPPER,
            &[
                seed::UPPER_BEDROOM_WINDOWS[0],
                seed::UPPER_BEDROOM_WINDOWS[1],
            ],
            // 7.424 − (1.5·1.5 + 1.8·1.5)·0.2
            7.424 - (1.5 * 1.5 + 1.8 * 1.5) * 0.2,
        ),
    ];
    for (host, voids, expected) in cases {
        let mut cut = build(&mut topo, host);
        // Windows first, doors last — the order `OpeningTool`'s family
        // boundary implies: a strictly interior cut leaves the base plane
        // untouched, and a later door's eruption then meets a base face
        // with no hole in it. The reverse — a window cut after a door whose
        // head the window's top passes — hands `subtract` a host edge
        // entering the tool, its `HostCut` refusal.
        let mut ordered: Vec<_> = voids.to_vec();
        ordered.sort_by(|a, b| b.2.partial_cmp(&a.2).expect("finite"));
        for void in ordered {
            let tool = build(&mut topo, void);
            cut_feature += 1;
            cut = subtract(&mut topo, cut, tool, FeatureId::new(cut_feature), &tol)
                .unwrap_or_else(|e| panic!("void {void:?} into host {host:?}: {e}"));
        }
        let defects = validate_solid(&topo, cut, &tol);
        assert!(defects.is_empty(), "cut wall has defects: {defects:?}");
        let volume = topo.solid_volume(cut).expect("a live solid has a volume");
        assert!(
            (volume - expected).abs() < 1.0e-9,
            "cut wall measured {volume} m3, not {expected}"
        );
    }

    // The outer faces are untouched by interior cuts: the south ground
    // run's bounds are the uncut extrusion's, from `seed_box_ring`'s
    // centred footprint — x 2.2..13.8, y 18.0..18.2, z 0..3.2.
    let (x, y, z, width, depth, height) = seed::SOUTH_WALL_GROUND;
    let ring = seed_box_ring(x, y, z, width, depth);
    let uncut = extrude(
        &mut topo,
        &Profile::polygon(&ring, &[]),
        DVec3::Z * height,
        FeatureId::new(cut_feature + 1),
        &tol,
    )
    .expect("a seed box footprint extrudes");
    let (lo, hi) = solid_bounds(&topo, uncut).expect("a live solid has bounds");
    assert!(
        (lo - DVec3::new(2.2, 18.0, 0.0)).abs().max_element() < 1.0e-9,
        "south wall min corner at {lo:?}"
    );
    assert!(
        (hi - DVec3::new(13.8, 18.2, 3.2)).abs().max_element() < 1.0e-9,
        "south wall max corner at {hi:?}"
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
                c: (f64, f64, f64, f64, f64, f64),
                options: &ElementOptions| {
        let (x, y, z, width, depth, height) = c;
        let ring = seed_box_ring(x, y, z, width, depth);
        mint_extrusion(
            &mut Workspace {
                state,
                features,
                tol,
            },
            &ring,
            height,
            options,
        )
        .expect("a seed shape mints")
    };

    // The floors.
    let ground_slab = mint(
        &mut state,
        &mut features,
        seed::GROUND_SLAB,
        &named("Ground slab"),
    );
    let upper_slab = mint(
        &mut state,
        &mut features,
        seed::UPPER_SLAB,
        &named("Upper slab"),
    );

    // The ground storey, then its openings in `seed()`'s own order: the
    // exterior singles, the living pair, the interior pair.
    let south_ground = mint(
        &mut state,
        &mut features,
        seed::SOUTH_WALL_GROUND,
        &named("South wall, ground"),
    );
    let north_ground = mint(
        &mut state,
        &mut features,
        seed::NORTH_WALL_GROUND,
        &named("North wall, ground"),
    );
    mint(
        &mut state,
        &mut features,
        seed::WEST_WALL_GROUND,
        &named("West gable"),
    );
    mint(
        &mut state,
        &mut features,
        seed::EAST_WALL_GROUND,
        &named("East gable"),
    );
    let interior_south = mint(
        &mut state,
        &mut features,
        seed::INTERIOR_WALL_SOUTH,
        &named("Living partition"),
    );
    let interior_north = mint(
        &mut state,
        &mut features,
        seed::INTERIOR_WALL_NORTH,
        &named("Kitchen partition"),
    );

    let entry_void = mint(
        &mut state,
        &mut features,
        seed::ENTRY_DOOR,
        &classed("Opening", "Entry opening"),
    );
    let entry_door = mint(
        &mut state,
        &mut features,
        seed::ENTRY_DOOR,
        &classed("Door", "Entry door"),
    );
    let garden_void = mint(
        &mut state,
        &mut features,
        seed::GARDEN_DOOR,
        &classed("Opening", "Garden opening"),
    );
    mint(
        &mut state,
        &mut features,
        seed::GARDEN_DOOR,
        &classed("Door", "Garden door"),
    );
    let kitchen_void = mint(
        &mut state,
        &mut features,
        seed::KITCHEN_WINDOW,
        &classed("Opening", "Kitchen opening"),
    );
    mint(
        &mut state,
        &mut features,
        seed::KITCHEN_WINDOW,
        &classed("Window", "Kitchen window"),
    );
    let bedroom_void = mint(
        &mut state,
        &mut features,
        seed::BEDROOM_WINDOW,
        &classed("Opening", "Bedroom opening"),
    );
    mint(
        &mut state,
        &mut features,
        seed::BEDROOM_WINDOW,
        &classed("Window", "Bedroom window"),
    );
    let living_voids: Vec<_> = seed::LIVING_WINDOWS
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let void = mint(
                &mut state,
                &mut features,
                *c,
                &classed("Opening", &format!("Living opening {}", i + 1)),
            );
            mint(
                &mut state,
                &mut features,
                *c,
                &classed("Window", &format!("Living window {}", i + 1)),
            );
            void
        })
        .collect();
    let interior_voids: Vec<_> = seed::INTERIOR_DOORS
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let void = mint(
                &mut state,
                &mut features,
                *c,
                &classed("Opening", &format!("Interior opening {}", i + 1)),
            );
            mint(
                &mut state,
                &mut features,
                *c,
                &classed("Door", &format!("Interior door {}", i + 1)),
            );
            void
        })
        .collect();

    // The upper storey and its openings, then the roof.
    let south_upper = mint(
        &mut state,
        &mut features,
        seed::SOUTH_WALL_UPPER,
        &named("South wall, upper"),
    );
    let north_upper = mint(
        &mut state,
        &mut features,
        seed::NORTH_WALL_UPPER,
        &named("North wall, upper"),
    );
    mint(
        &mut state,
        &mut features,
        seed::WEST_WALL_UPPER,
        &named("West gable, upper"),
    );
    mint(
        &mut state,
        &mut features,
        seed::EAST_WALL_UPPER,
        &named("East gable, upper"),
    );
    mint(
        &mut state,
        &mut features,
        seed::INTERIOR_WALL_UPPER,
        &named("Upper partition"),
    );
    let landing_void = mint(
        &mut state,
        &mut features,
        seed::LANDING_WINDOW,
        &classed("Opening", "Landing opening"),
    );
    mint(
        &mut state,
        &mut features,
        seed::LANDING_WINDOW,
        &classed("Window", "Landing window"),
    );
    let upper_voids: Vec<_> = seed::UPPER_BEDROOM_WINDOWS
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let void = mint(
                &mut state,
                &mut features,
                *c,
                &classed("Opening", &format!("Upper bedroom opening {}", i + 1)),
            );
            mint(
                &mut state,
                &mut features,
                *c,
                &classed("Window", &format!("Upper bedroom window {}", i + 1)),
            );
            void
        })
        .collect();
    let roof = mint(
        &mut state,
        &mut features,
        seed::ROOF_SLAB,
        &classed("Roof", "Roof"),
    );

    // The classes the options forced — and the ones `classify` answered, the
    // demonstration being that nothing but the roof and the openings needed
    // one (`TOOL-414`).
    let class = |id| state.document.element(id).expect("live").class();
    assert_eq!(class(ground_slab), ElementClass::Slab);
    assert_eq!(class(upper_slab), ElementClass::Slab);
    assert_eq!(class(south_ground), ElementClass::Wall);
    assert_eq!(class(north_ground), ElementClass::Wall);
    assert_eq!(class(interior_south), ElementClass::Wall);
    assert_eq!(class(interior_north), ElementClass::Wall);
    assert_eq!(class(south_upper), ElementClass::Wall);
    assert_eq!(class(north_upper), ElementClass::Wall);
    assert_eq!(class(entry_void), ElementClass::Opening);
    assert_eq!(class(entry_door), ElementClass::Door);
    assert_eq!(class(roof), ElementClass::Roof);

    // The hosted-subtract relations `seed()` promises a fresh document: each
    // host carries exactly its own voids, in mint order, and a filling seats
    // its void's own solid (`fill_opening`'s contract).
    assert_eq!(
        state.document.openings_of(south_ground),
        [entry_void, garden_void, living_voids[0], living_voids[1]],
        "the south ground run hosts exactly its four seed openings"
    );
    assert_eq!(
        state.document.openings_of(north_ground),
        [kitchen_void, bedroom_void],
        "the north ground run hosts exactly its two"
    );
    assert_eq!(
        state.document.openings_of(interior_south),
        [interior_voids[0]],
        "the living partition hosts exactly its door"
    );
    assert_eq!(
        state.document.openings_of(interior_north),
        [interior_voids[1]],
        "the kitchen partition hosts exactly its door"
    );
    assert_eq!(state.document.openings_of(south_upper), [landing_void]);
    assert_eq!(
        state.document.openings_of(north_upper),
        [upper_voids[0], upper_voids[1]]
    );
    assert_eq!(state.document.filling_of(entry_void), Some(entry_door));
    let solid = |id| state.document.element(id).expect("live").solid();
    assert_eq!(
        solid(entry_door),
        solid(entry_void),
        "a filling adopts the void's own solid (fill_opening's contract)"
    );

    // The cut south ground run carries the arithmetic volume the subtract
    // test derives: 7.424 − (0.9·2.1 + 1.6·2.2 + 2·(2.0·1.4))·0.2 = 5.317.
    let wall_solid = solid(south_ground).expect("the wall keeps a solid");
    let volume = state
        .topology
        .solid_volume(wall_solid)
        .expect("a live solid has a volume");
    let expected = 7.424 - (0.9 * 2.1 + 1.6 * 2.2 + 2.0 * (2.0 * 1.4)) * 0.2;
    assert!(
        (volume - expected).abs() < 1.0e-9,
        "the minted south wall measures {volume} m3, not {expected}"
    );

    // Levels: the ground storey mints at z = 0 and resolves to "Level 1";
    // the upper walls, their voids and the roof sit at or above Level 2's
    // 3.0 m and resolve to it. The slabs resolve by their BASES — the upper
    // slab's underside is 2.8 m, so it lands on Level 1 (it is Level 2's
    // floor *structure*, the honest answer of the `level_below` rule), and
    // the ground slab's −0.25 m base and the terrain's −1 m base sit below
    // every level — the DEM import's own answer.
    let level = |name: &str| {
        state
            .document
            .levels()
            .find(|(_, level)| level.name() == name)
            .map(|(id, _)| id)
            .unwrap_or_else(|| panic!("the seed adds {name}"))
    };
    let level_1 = level("Level 1");
    let level_2 = level("Level 2");
    let level_of = |state: &Snapshot, id| state.document.element(id).expect("live").level();
    for id in [
        south_ground,
        north_ground,
        interior_south,
        interior_north,
        entry_void,
        entry_door,
        upper_slab,
    ] {
        assert_eq!(
            level_of(&state, id),
            Some(level_1),
            "the ground storey sits on Level 1"
        );
    }
    for id in [south_upper, north_upper, landing_void, roof] {
        assert_eq!(
            level_of(&state, id),
            Some(level_2),
            "the upper works sit on Level 2"
        );
    }
    assert_eq!(
        level_of(&state, ground_slab),
        None,
        "the ground slab's base is below every level"
    );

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
    assert_eq!(name(ground_slab).as_deref(), Some("Ground slab"));
    assert_eq!(name(south_ground).as_deref(), Some("South wall, ground"));
    assert_eq!(name(entry_door).as_deref(), Some("Entry door"));
    assert_eq!(name(roof).as_deref(), Some("Roof"));
    assert_eq!(name(site).as_deref(), Some("Site"));
}

#[test]
fn the_seed_scene_needs_no_render_offset_at_all() {
    // The strongest form of "no visible difference": the seed scene sits close
    // enough to the model origin that `for_bounds` snaps to zero, so render space
    // *is* model space and every f32 value reaching the GPU is the value it was
    // before this task. If this ever fails, the first load of the app has moved
    // and the gate's claim needs re-arguing rather than re-asserting.
    let mut min = DVec3::splat(f64::INFINITY);
    let mut max = DVec3::splat(f64::NEG_INFINITY);
    // Every shape in the house (`TOOL-414`). The voids sit inside their hosts
    // but pierce them by a millimetre, so they are folded rather than assumed
    // covered; a cut wall's own bounds are its uncut extrusion's (interior
    // cuts move no outer face).
    for c in [
        seed::GROUND_SLAB,
        seed::UPPER_SLAB,
        seed::ROOF_SLAB,
        seed::SOUTH_WALL_GROUND,
        seed::NORTH_WALL_GROUND,
        seed::WEST_WALL_GROUND,
        seed::EAST_WALL_GROUND,
        seed::INTERIOR_WALL_SOUTH,
        seed::INTERIOR_WALL_NORTH,
        seed::ENTRY_DOOR,
        seed::GARDEN_DOOR,
        seed::KITCHEN_WINDOW,
        seed::BEDROOM_WINDOW,
        seed::LIVING_WINDOWS[0],
        seed::LIVING_WINDOWS[1],
        seed::INTERIOR_DOORS[0],
        seed::INTERIOR_DOORS[1],
        seed::SOUTH_WALL_UPPER,
        seed::NORTH_WALL_UPPER,
        seed::WEST_WALL_UPPER,
        seed::EAST_WALL_UPPER,
        seed::INTERIOR_WALL_UPPER,
        seed::LANDING_WINDOW,
        seed::UPPER_BEDROOM_WINDOWS[0],
        seed::UPPER_BEDROOM_WINDOWS[1],
    ] {
        let (x, y, z, width, depth, height) = c;
        let ring = seed_box_ring(x, y, z, width, depth);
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
