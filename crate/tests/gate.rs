//! Phase 0 verification gate (`GATE`).
//!
//! The gate is "rebuild the `seedExampleScene` shapes as B-rep solids, through
//! `validate.rs` and `tess.rs`, with **no visible difference**". `wasm_api.rs`
//! now does that — and, like `renderer.rs`, it is `#[cfg(target_arch = "wasm32")]`,
//! so `cargo test` cannot see a line of it. "No visible difference" would
//! otherwise be a claim in a commit message that nothing ever re-checks.
//!
//! So the gate is measured here instead, on the host, from the two sides that
//! *are* pure:
//!
//! 1. **The shapes.** Each of the three seed shapes is built through
//!    `kernel::ops::extrude` exactly as `wasm_api.rs` builds it, and compared
//!    against the f32 mesh builder it replaced — `geometry::extrude` /
//!    `geometry::primitives`, the D9 oracle — on volume, bounds and triangle
//!    count. Those three together are what "looks the same" reduces to for an
//!    opaque flat-shaded solid: same space occupied, same silhouette, same
//!    tessellation density.
//! 2. **The render origin.** The offset has to be subtracted from the vertices
//!    (`0.5b`), from the camera and from every placement (`GATE`) using **one**
//!    value. When the halves disagree the model shifts by a constant: every
//!    screenshot looks perfect and every pick is wrong. The composition
//!    `renderer.rs` performs is reproduced here and measured against the f64
//!    truth, in f32, which is the only place the difference shows.
//!
//! **What this file cannot do**, stated plainly rather than left to be
//! discovered: it does not execute `renderer.rs`. The matrix composition in
//! `the_camera_and_the_vertices_agree_*` is written out a second time here, so it
//! pins the *rule* and would not notice `renderer.rs` diverging from it. That is
//! inherent to a wasm-gated renderer — `tests/shaders.rs` records the same limit
//! — and the fix is to move the composition into a pure module that both can
//! call. Filed as a follow-up rather than smuggled into this task's files.

use aurora::camera::OrbitCamera;
use aurora::geometry::{extrude as legacy, primitives, MeshData};
use aurora::kernel::ops::extrude::{extrude, Profile};
use aurora::kernel::tess::{solid_bounds, tessellate_solid, RenderOrigin};
use aurora::kernel::tol::Tolerance;
use aurora::kernel::topo::id::FeatureId;
use aurora::kernel::topo::{validate_solid, Topology};
use aurora::uniforms::{Globals, ObjectData};
use glam::{DMat4, DVec3, Mat4, Vec2, Vec3, Vec4};

/// The seed scene, as `seedExampleScene` in
/// `src/lib/aurora/state.svelte.ts:117` calls it. Repeated rather than parsed:
/// the TypeScript is not reachable from a Rust test, so if that function changes
/// these numbers must be changed with it.
mod seed {
    /// The concave L-shaped floor plan, flat `[x0, y0, x1, y1, ...]` in metres.
    pub const L_PLAN: [f32; 12] = [
        0.0, 0.0, 12.0, 0.0, 12.0, 5.0, 5.0, 5.0, 5.0, 11.0, 0.0, 11.0,
    ];
    pub const L_PLAN_HEIGHT: f64 = 3.2;
    /// `addBox(-7, 3, 0, 5, 6, 6.5)`.
    pub const BOX: (f64, f64, f64, f64, f64, f64) = (-7.0, 3.0, 0.0, 5.0, 6.0, 6.5);
    /// `addPrism(-7, -5, 0, 0.4, 16, 3.2)`.
    pub const PRISM: (f64, f64, f64, f64, u32, f64) = (-7.0, -5.0, 0.0, 0.4, 16, 3.2);
}

/// How far a B-rep measurement may sit from the f32 mesh it replaces.
///
/// A tenth of a millimetre. Not a precision claim about the kernel — it is f64 —
/// but about the *oracle*: `MeshData::signed_volume` accumulates f32 triple
/// products, and the legacy prism placed its corners with f32 trigonometry, so
/// the comparison is limited by the old path, not the new one.
const AGREEMENT_M: f32 = 1.0e-4;
/// The same allowance for a volume, which is a sum of ~n³ terms rather than one
/// coordinate: 0.01 m³ against the 288 m³ L-plan mass is 3e-5 relative.
const AGREEMENT_M3: f32 = 1.0e-2;

/// The L-plan footprint as the ring `wasm_api.rs` builds: f32 pairs widened to
/// f64 at `base_z`.
fn l_plan_ring(base_z: f64) -> Vec<DVec3> {
    seed::L_PLAN
        .chunks_exact(2)
        .map(|c| DVec3::new(f64::from(c[0]), f64::from(c[1]), base_z))
        .collect()
}

/// The prism ring `wasm_api.rs` builds, in f64.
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
    // about the solid before anything is drawn from it. `wasm_api.rs` refuses to
    // draw a solid that fails this.
    let defects = validate_solid(&topo, solid, &tol);
    assert!(defects.is_empty(), "seed solid has defects: {defects:?}");

    let volume = topo.solid_volume(solid).expect("a live solid has a volume");
    let mesh = tessellate_solid(&topo, solid, origin, &tol).expect("a straight-edged solid meshes");
    (volume, mesh)
}

/// Assert two meshes occupy the same space, to `AGREEMENT_M`.
fn assert_same_bounds(brep: &MeshData, legacy: &MeshData, shift: Vec3) {
    let (b_min, b_max) = brep.bounds().expect("a solid mesh has bounds");
    let (l_min, l_max) = legacy.bounds().expect("the oracle mesh has bounds");
    for (a, b, what) in [(b_min, l_min + shift, "min"), (b_max, l_max + shift, "max")] {
        let error = (a - b).abs().max_element();
        assert!(
            error <= AGREEMENT_M,
            "{what} corner moved by {error} m: B-rep {a:?} vs oracle {b:?}"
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
        &l_plan_ring(0.0),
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
fn the_seed_l_plan_mass_agrees_with_the_f32_mesh_it_replaces() {
    let (_, mesh) = build(
        &l_plan_ring(0.0),
        DVec3::Z * seed::L_PLAN_HEIGHT,
        RenderOrigin::ZERO,
    );
    let ring: Vec<Vec2> = seed::L_PLAN
        .chunks_exact(2)
        .map(|c| Vec2::new(c[0], c[1]))
        .collect();
    let oracle = legacy::extrude_polygon(&ring, 0.0, seed::L_PLAN_HEIGHT as f32, [1.0; 3]);

    // 6 walls of 2 triangles plus two 4-triangle caps. Equal counts mean the two
    // paths triangulated the same concave outline the same way, which is what
    // makes the silhouette argument below about geometry rather than about
    // tessellation density.
    assert_eq!(mesh.triangle_count(), 20);
    assert_eq!(mesh.triangle_count(), oracle.triangle_count());
    assert_same_bounds(&mesh, &oracle, Vec3::ZERO);
    let error = (mesh.signed_volume() - oracle.signed_volume()).abs();
    assert!(error <= AGREEMENT_M3, "volumes differ by {error} m3");
}

#[test]
fn the_seed_box_agrees_with_the_f32_mesh_it_replaces() {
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

    // The oracle builds the box centred on its own origin and relies on a
    // placement transform; the B-rep puts the footprint where the box goes. So
    // the comparison has to carry that translation — and that difference is
    // exactly why `wasm_api.rs` can place every solid with the identity.
    let oracle = primitives::box_solid(width as f32, depth as f32, height as f32, [1.0; 3]);
    assert_eq!(mesh.triangle_count(), 12);
    assert_eq!(mesh.triangle_count(), oracle.triangle_count());
    assert_same_bounds(&mesh, &oracle, Vec3::new(x as f32, y as f32, z as f32));
}

#[test]
fn the_seed_prism_agrees_with_the_f32_mesh_it_replaces() {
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

    let oracle = primitives::prism(radius as f32, sides, height as f32, [1.0; 3]);
    assert_eq!(mesh.triangle_count(), 60);
    assert_eq!(mesh.triangle_count(), oracle.triangle_count());
    assert_same_bounds(&mesh, &oracle, Vec3::new(x as f32, y as f32, z as f32));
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
    for (ring, height) in [
        (l_plan_ring(0.0), seed::L_PLAN_HEIGHT),
        (
            {
                let (x, y, z, w, d, _) = seed::BOX;
                vec![
                    DVec3::new(x - w * 0.5, y - d * 0.5, z),
                    DVec3::new(x + w * 0.5, y - d * 0.5, z),
                    DVec3::new(x + w * 0.5, y + d * 0.5, z),
                    DVec3::new(x - w * 0.5, y + d * 0.5, z),
                ]
            },
            seed::BOX.5,
        ),
        (
            {
                let (x, y, z, r, n, _) = seed::PRISM;
                prism_ring(x, y, z, r, n)
            },
            seed::PRISM.5,
        ),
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

    assert_eq!(
        RenderOrigin::for_bounds(min, max),
        Some(RenderOrigin::ZERO),
        "the seed scene's bounds are {min:?}..{max:?}"
    );
}

/// Project a model-space point the way the GPU does: narrow the matrix and the
/// position to f32 first, then multiply. Doing the product in f32 is the point —
/// `view_proj * vertex` cancels two large numbers inside the shader, and that
/// cancellation is what the render origin exists to prevent.
fn ndc_as_the_gpu_would(view_proj: DMat4, position: DVec3) -> Vec3 {
    let m = Mat4::from_cols_array_2d(
        &Globals::new(view_proj, DVec3::ZERO, DVec3::Z, [0.0; 4]).view_proj,
    );
    let clip: Vec4 = m * position.as_vec3().extend(1.0);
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

    // The composition `renderer.rs` performs: model -> clip, post-multiplied by
    // render -> model. See the module header on why this line is a copy.
    let view_proj_model = camera.view_projection(aspect);
    let view_proj_render = view_proj_model * DMat4::from_translation(origin.offset());

    // In f64 the two paths are the same map, exactly as the offset being a pure
    // translation requires. This is the "one value" half of the invariant.
    let corner = base + DVec3::new(4.0, 4.0, 3.0);
    let truth = {
        let clip = view_proj_model * corner.extend(1.0);
        (clip.truncate() / clip.w).as_vec3()
    };
    let folded = {
        let clip = view_proj_render * origin.to_render(corner).extend(1.0);
        (clip.truncate() / clip.w).as_vec3()
    };
    assert!(
        (truth - folded).abs().max_element() < 1.0e-9,
        "folding the offset changed the map: {truth:?} vs {folded:?}"
    );

    // **A disagreement between the two halves is catastrophic, not subtle.**
    // Render-space vertices under a model-space camera put this corner at NDC
    // ~(30.6, 5.7) — thirty screens to the right, i.e. an empty viewport. Worth
    // pinning, because the intuition the `0.5b` notes warn about is the opposite
    // one: that a mismatched origin shifts the picture slightly. It does that only
    // when the two origins are *close*; when one of them is zero the model is
    // simply gone.
    let mismatched = {
        let clip = view_proj_model * origin.to_render(corner).extend(1.0);
        (clip.truncate() / clip.w).as_vec3()
    };
    assert!(
        mismatched.abs().max_element() > 1.0,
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
    let with_offset = (ndc_as_the_gpu_would(view_proj_render, origin.to_render(corner)) - truth)
        .abs()
        .max_element();
    let without_offset = (ndc_as_the_gpu_would(view_proj_model, corner) - truth)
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
    let view_proj_render =
        camera.view_projection(aspect) * DMat4::from_translation(origin.offset());

    // `ObjectData::new` is the narrowing point, so the placement is compared
    // through it rather than around it.
    let placement = ObjectData::new(DMat4::from_translation(-origin.offset()), [1.0; 4]);
    let model = Mat4::from_cols_array_2d(&placement.model);

    // A vertex of a model-local mesh: the corner of the ground quad, in metres
    // about the model origin.
    let local = Vec3::new(-2000.0, 2000.0, 0.0);
    let placed = model * local.extend(1.0);
    let through_placement = {
        let clip = Mat4::from_cols_array_2d(
            &Globals::new(view_proj_render, DVec3::ZERO, DVec3::Z, [0.0; 4]).view_proj,
        ) * placed;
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
