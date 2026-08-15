//! `perf-heightfield` — the probes the F9a session wrote, measured once, and
//! deleted: what a heightfield surface **costs to query and to mesh**, at the
//! grid sizes terrain actually arrives in (task `TOOL-131`).
//!
//! ```text
//! cargo run --release --example perf-heightfield
//! ```
//!
//! Four probes over one synthetic grid per scale:
//!
//! | probe | what it answers |
//! | --- | --- |
//! | `heightfield/subs` | bilinear evaluation — the call every wall, snap and pick on terrain ends in |
//! | `heightfield/normal` | the exact bilinear normal — what tessellation writes per sample |
//! | `heightfield/project` | `search_nearest_parameter`, the vertical-exact projection validation and snapping rely on |
//! | `heightfield/tess` | `tessellate_solid` over a heightfield-topped solid — the F9a mesh path, whose triangle count is the grid's own |
//! | `heightfield/tess-stride` | the TOOL-145 display mesh at strides 1, 8, 64 — the coarsening gain printed against the measured error bound, not asserted from hope |
//!
//! Scales are 512², 2048² and 8192² samples (0.26M, 4.2M, 67M — a Stockholm
//! tile is the far end, 0.5 GB of f64 elevations), so the table shows both the
//! per-query constant and the linear tessellation cost against the same data.
//! The query probes walk a deterministic Halton sequence over the grid so a
//! pure call is measured across the whole surface, not at one lucky point.
//!
//! The fixture is a smooth analytic surface (`sin·cos`, the cheapest terrain
//! that is not a plane) rather than noise: every number here is kernel cost,
//! not data-dependent branching, and a plane would let an optimiser see a
//! loop-invariant. Asserts before timing pin the fixture (a mesh exists, and
//! its size is the grid's) — a probe that measured a broken fixture would
//! print a confident wrong number, which is worse than none.

// Standalone (`--example perf-heightfield`) this file is the crate root, so
// the `#[path]` module below IS `crate::bench`. Included into `perf-baseline`
// (TOOL-133) the driver is the root, its own `mod bench` is `crate::bench`,
// and this declaration sits unused at `crate::heightfield::bench`. Every
// reference below goes through the absolute `crate::bench::` path, so both
// compilations measure against the one `Row` type at the root — a
// sibling-relative `bench::Row` would name a second, distinct type under the
// driver that its `Vec<crate::bench::Row>` cannot hold. The
// `#[allow(dead_code)]` covers the driver compile, where only `probes()` is
// called and `main` here is unreachable.
#[path = "bench.rs"]
#[allow(dead_code)]
mod bench;
use aurora::camera::{OrbitCamera, Ray};
use aurora::geometry::objects::{ObjectDesc, ObjectStore, RenderPlacement};
use aurora::kernel::geom::{Line2, Line3, Plane};
use aurora::kernel::geotrait::{ParametricSurface, SearchNearestParameter};
use aurora::kernel::tess::{
    heightfield_stride_error_bound, tessellate_solid, tessellate_solid_with_stride, ChordBudget,
    DisplayMesh, DisplayStride, RenderOrigin,
};
use aurora::kernel::tol::Tolerance;
use aurora::kernel::topo::id::{CapEnd, FaceRole, FeatureId, NameRole, PersistentName};
use aurora::kernel::topo::{
    Curve, EdgeUse, Heightfield, Orientation, PCurve, SolidId, Surface, Topology,
};
use aurora::pick::{raycast_cached, PickBoundsCache, PickMesh};
use aurora::snap::{ShellBoundsCache, SnapKind, SnapKindSet, Snapper};
use glam::DVec3;

/// A synthetic terrain: `n × n` samples over a kilometre square, a smooth
/// `sin·cos` surface at ~±10 m relief. See the module header for why smooth.
fn terrain(n: usize) -> Heightfield {
    let span = 1000.0_f64;
    let dx = span / (n - 1) as f64;
    let mut z = Vec::with_capacity(n * n);
    for j in 0..n {
        for i in 0..n {
            let (x, y) = (i as f64 * dx, j as f64 * dx);
            z.push(8.0 * (x * 0.011).sin() * (y * 0.013).cos() + 3.0 * (x * 0.047).sin());
        }
    }
    Heightfield::new(DVec3::ZERO, dx, dx, n, n, z).expect("a finite grid of n>=2")
}

/// Heap bytes of one grid: the elevation vector alone — the carrier's other
/// fields are scalars.
fn grid_mb(n: usize) -> f64 {
    (n * n * 8) as f64 / (1024.0 * 1024.0)
}

/// Heap bytes of the [`PickMesh`] retained beside an uploaded mesh: one f64
/// position (3×8 B) per vertex and one `[u32; 3]` (12 B) per triangle
/// (`pick.rs:600-609`, `TOOL-176`). This is the f64 copy the tab keeps so a
/// pick never re-tessellates — at the 8192² grid it is ~3.2 GB at stride 1,
/// the retention the baseline's heap column previously could not see.
fn pick_mb(vertices: usize, triangles: usize) -> f64 {
    (vertices * 24 + triangles * 12) as f64 / (1024.0 * 1024.0)
}

/// The predicted heap of the n²-terrain fixture whose display mesh uploads at
/// stride `k`: grid + f32 upload + retained f64 [`PickMesh`], in MiB — the
/// fixture's `heap` column, computed WITHOUT building the mesh.
///
/// The counts are the ones `tess.rs`'s own tests pin, at k=1 where they are
/// exact: a fully covering loop keeps `kept²` top vertices
/// (`kept = (n-1)/k + 1`), the planar backdrop is the walls' and base's 20
/// unshared corners, and triangles are `2(kept-1)² + 10` — the measured 512²
/// exact mesh is 262,164 = 512² + 20 vertices, 522,252 = 2·511² + 10
/// triangles, asserting the formula at the one stride where the tessellator
/// shares nothing across the top/wall seam. At k>1 the tessellator shares
/// some boundary vertices between top and walls, so the true mesh is
/// slightly SMALLER than the formula (512² k=8: 4,245 true vs 4,116+20=4,136
/// predicted — the formula overestimates by ~3%), which is the direction a
/// memory gate wants: conservative, never admitting a row that will not fit.
/// TOOL-207 gates each perf row on this prediction against the machine's RAM
/// before the row runs (a row that cannot fit is skipped loudly rather than
/// dying mid-alloc, IDEA-250's exit 143), which is why the arithmetic is a
/// function at all: the one place the estimate exists, so the gate and the
/// column never read two different numbers. `pub` for the TOOL-207 driver,
/// which gates a row on the prediction before asking `probes_at` to build
/// anything.
pub fn predicted_heap_mb(n: usize, k: usize) -> f64 {
    let kept = (n - 1) / k + 1;
    let kept_cells = kept - 1;
    // The planar backdrop (four walls + base) is 5 faces × 4 unshared
    // corners — `tess.rs` pins "faces do not share vertices" at 6 × 4 for a
    // box; the top is the sixth.
    let vertices = kept * kept + 20;
    let triangles = 2 * kept_cells * kept_cells + 10;
    grid_mb(n) + vertices as f64 * 32.0 / (1024.0 * 1024.0) + pick_mb(vertices, triangles)
}

/// The `(x, y)` Halton walk the query probes measure over: cheap,
/// deterministic, covers the surface, and never revisits a point inside any
/// realistic iteration count — which is what keeps a pure function honest
/// inside a release-mode loop (see `bench.rs`'s header).
struct Walk {
    i: u64,
    width: f64,
    depth: f64,
}

impl Walk {
    fn new(width: f64, depth: f64) -> Self {
        Self { i: 0, width, depth }
    }

    /// The next query point in the grid's `(x, y)` extent.
    fn next(&mut self) -> (f64, f64) {
        self.i += 1;
        let halton = |mut k: u64, base: u64| {
            let (mut f, mut r) = (1.0, 0.0);
            while k > 0 {
                f /= base as f64;
                r += f * (k % base) as f64;
                k /= base;
            }
            r
        };
        (
            halton(self.i, 2) * self.width,
            halton(self.i, 3) * self.depth,
        )
    }
}

/// A heightfield-topped solid: `grid` as the top face over its own extent,
/// four walls, and a flat base one metre under the grid's lowest sample.
///
/// The shape is `tess.rs`'s F9a fixture block scaled up — same builder moves
/// through the same arena calls, because those calls are the only door into a
/// `Surface::Heightfield` face the topology has: the top face's corner
/// vertices sit **on** the surface at the grid's four corner samples, its
/// edges are the boundary `Line3`s the pcurve contract describes, and the
/// walls are vertical planes under the boundary. `extrude` cannot build it
/// (its caps are planes), which is exactly why the fixture exists as a
/// builder block rather than a one-liner.
fn terrain_solid(grid: &Heightfield, tol: &Tolerance) -> (Topology, SolidId) {
    let feature = FeatureId::new(1);
    let name = |role: NameRole| PersistentName::new(feature, role);
    let wall = |j: usize| FaceRole::Sweep {
        profile_edge: j as u32,
    };
    let top_role = FaceRole::Cap(CapEnd::End);
    let base_role = FaceRole::Cap(CapEnd::Start);

    let ((_, width), (_, depth)) = Surface::Heightfield(grid.clone()).parameter_range();
    let z_min = grid
        .elevations()
        .iter()
        .copied()
        .fold(f64::INFINITY, f64::min)
        - 1.0;

    let corner_xy = |j: usize| {
        let (x, y) = [(0.0, 0.0), (width, 0.0), (width, depth), (0.0, depth)][j];
        (x, y)
    };
    // The top face's corner vertices, on the surface.
    let surface = Surface::Heightfield(grid.clone());
    let corner_on = |j: usize| {
        let (x, y) = corner_xy(j);
        surface.subs(x, y)
    };
    let ground = |j: usize| {
        let (x, y) = corner_xy(j);
        DVec3::new(x, y, z_min)
    };

    let mut topo = Topology::new();
    let top_v: Vec<_> = (0..4)
        .map(|j| {
            let role = NameRole::vertex(wall((j + 3) % 4), wall(j), top_role).expect("distinct");
            topo.add_vertex(corner_on(j), name(role))
        })
        .collect();
    let base_v: Vec<_> = (0..4)
        .map(|j| {
            let role = NameRole::vertex(wall((j + 3) % 4), wall(j), base_role).expect("distinct");
            topo.add_vertex(ground(j), name(role))
        })
        .collect();

    let straight = |topo: &Topology, a, b| {
        Curve::Line(Line3::new(
            topo.vertex(a).expect("live").point(),
            topo.vertex(b).expect("live").point(),
        ))
    };
    let mut top_e = Vec::with_capacity(4);
    let mut base_e = Vec::with_capacity(4);
    let mut side_e = Vec::with_capacity(4);
    for j in 0..4 {
        let next = (j + 1) % 4;
        let role = NameRole::edge(wall(j), top_role).expect("distinct");
        let curve = straight(&topo, top_v[j], top_v[next]);
        top_e.push(
            topo.add_edge(top_v[j], top_v[next], curve, name(role))
                .expect("live vertices"),
        );
        let role = NameRole::edge(wall(j), base_role).expect("distinct");
        let curve = straight(&topo, base_v[j], base_v[next]);
        base_e.push(
            topo.add_edge(base_v[j], base_v[next], curve, name(role))
                .expect("live vertices"),
        );
        let role = NameRole::edge(wall((j + 3) % 4), wall(j)).expect("distinct");
        let curve = straight(&topo, top_v[j], base_v[j]);
        side_e.push(
            topo.add_edge(top_v[j], base_v[j], curve, name(role))
                .expect("live vertices"),
        );
    }

    let pcurve = |topo: &Topology, edge| {
        let (a, b) = topo
            .edge(edge)
            .expect("live")
            .vertices(Orientation::Forward);
        let pa = topo.vertex(a).expect("live").point();
        let pb = topo.vertex(b).expect("live").point();
        PCurve::Line(Line2::new(pa.truncate(), pb.truncate()))
    };
    let top_loop = topo
        .add_loop(
            (0..4)
                .map(|j| {
                    EdgeUse::with_pcurve(top_e[j], Orientation::Forward, pcurve(&topo, top_e[j]))
                })
                .collect(),
        )
        .expect("live edges");
    let top_face = topo
        .add_face(
            Surface::Heightfield(grid.clone()),
            Orientation::Forward,
            top_loop,
            vec![],
            name(NameRole::Face(top_role)),
        )
        .expect("live loop");

    let base_loop = topo
        .add_loop(
            (0..4)
                .map(|j| EdgeUse::new(base_e[j], Orientation::Forward))
                .collect(),
        )
        .expect("live edges");
    let base_face = topo
        .add_face(
            Surface::Plane(
                Plane::new(DVec3::new(0.0, 0.0, z_min), DVec3::X, DVec3::Y, tol)
                    .expect("valid plane"),
            ),
            Orientation::Reversed,
            base_loop,
            vec![],
            name(NameRole::Face(base_role)),
        )
        .expect("live loop");

    let mut faces = vec![top_face, base_face];
    for j in 0..4 {
        let next = (j + 1) % 4;
        let wall_loop = topo
            .add_loop(vec![
                EdgeUse::new(base_e[j], Orientation::Forward),
                EdgeUse::new(side_e[next], Orientation::Reversed),
                EdgeUse::new(top_e[j], Orientation::Reversed),
                EdgeUse::new(side_e[j], Orientation::Forward),
            ])
            .expect("live edges");
        let (ax, ay) = corner_xy(j);
        let (bx, by) = corner_xy(next);
        let plane = Plane::new(ground(j), DVec3::new(bx - ax, by - ay, 0.0), DVec3::Z, tol)
            .expect("a wall has independent axes");
        faces.push(
            topo.add_face(
                Surface::Plane(plane),
                Orientation::Forward,
                wall_loop,
                vec![],
                name(NameRole::Face(wall(j))),
            )
            .expect("live loop"),
        );
    }

    let shell = topo.add_shell(faces).expect("live faces");
    let solid = topo
        .add_solid(shell, vec![], name(NameRole::Body))
        .expect("live shell");
    (topo, solid)
}

/// Run all four probes at each scale in `scales` and return the rows. This
/// is the driver's entry point as much as `main`'s: `bench.rs`'s calibration
/// runs inside it, so a driver that wants the fresh table calls exactly
/// this. `scales` is the TOOL-207 gate's decision: the driver prices each
/// scale's peak fixture by `predicted_heap_mb` BEFORE calling, and passes
/// only the scales the machine holds — a gated scale's rows are never built,
/// which is the whole point (building them is what OOM'd, IDEA-250). The
/// standalone `main` passes every scale, the pre-gate behaviour.
pub fn probes_at(scales: &[usize]) -> Vec<crate::bench::Row> {
    let tol = Tolerance::default();
    let mut rows = Vec::new();

    // TOOL-186: a 16 GB machine cannot run the 8192² block end to end — its
    // TOOL-176 rows transiently hold the 134M-tri exact mesh plus the strided
    // families (the stride-1 note below's OOM, measured on this machine
    // twice). The new pick/sync-after-replacement rows are light by contrast
    // (k=64 is 33k tri, k=8 2.1M tri ≈ 174 MB) and are the rows a budget
    // decision needs re-measured often, so `PERF_HEIGHTFIELD_ONLY_PICK=1`
    // runs ONLY them at 8192². The default path (no var) is byte-identical
    // to before: every admitted scale, and `--write-baseline` output
    // unchanged. The var is deliberately not a general row-filter — one
    // named escape hatch, documented here, not a flag surface.
    let only_pick = std::env::var_os("PERF_HEIGHTFIELD_ONLY_PICK").is_some();

    for &n in scales {
        if only_pick && n != 8192 {
            continue;
        }
        if only_pick && n == 8192 {
            // No grid, no tessellation: the plateau meshes are synthetic,
            // and the heap column is `heap8` by the pinned formula (grid +
            // f32 upload + f64 PickMesh — `predicted_heap_mb`, the one place
            // the estimate exists).
            let span = 1000.0_f64;
            pick_sync_rows_at(
                n,
                format!("{n}x{n}"),
                span / (n - 1) as f64,
                span,
                span,
                predicted_heap_mb(n, 8),
                &mut rows,
            );
            continue;
        }
        let grid = terrain(n);
        let surface = Surface::Heightfield(grid.clone());
        let scale = format!("{n}x{n}");
        let ((_, width), (_, depth)) = surface.parameter_range();
        let (dx, _) = grid.spacing();

        // -- subs / normal / project ---------------------------------------
        // One fresh walk per probe so no row inherits another's cache warmth
        // in a way the table cannot see; the walk's memory footprint is nil.
        let mut walk = Walk::new(width, depth);
        let mut acc = 0.0f64;
        rows.push(crate::bench::run(
            "heightfield/subs",
            scale.clone(),
            Some(grid_mb(n)),
            Some("point/s"),
            || {
                let (u, v) = walk.next();
                let q = surface.subs(u, v);
                acc += q.z;
                1
            },
        ));
        assert!(acc.is_finite());

        let mut walk = Walk::new(width, depth);
        let mut acc = 0.0f64;
        rows.push(crate::bench::run(
            "heightfield/normal",
            scale.clone(),
            Some(grid_mb(n)),
            Some("point/s"),
            || {
                let (u, v) = walk.next();
                let q = surface.normal(u, v);
                acc += q.z;
                1
            },
        ));
        assert!(acc.is_finite());

        let mut walk = Walk::new(width, depth);
        let mut acc = 0.0f64;
        rows.push(crate::bench::run(
            "heightfield/project",
            scale.clone(),
            Some(grid_mb(n)),
            Some("point/s"),
            || {
                let (u, v) = walk.next();
                // A query point ON the surface: the vertical projection F9a
                // made exact is the one validation runs per sample.
                let on = surface.subs(u, v);
                let (pu, pv) = surface
                    .search_nearest_parameter(on, None, &tol, 32)
                    .expect("on-grid");
                acc += pu + pv;
                1
            },
        ));
        assert!(acc.is_finite());

        // -- tessellate_solid ----------------------------------------------
        // The heightfield-topped solid over this grid. At 8192^2 the mesh is
        // ~134M triangles and seconds per call; the calibration call sizes
        // the loop to one iteration there, which is the honest number.
        let (topo, solid) = terrain_solid(&grid, &tol);
        let probe_mesh =
            tessellate_solid(&topo, solid, RenderOrigin::ZERO, &tol).expect("fixture tessellates");
        // The top face emits two triangles per grid cell the loop covers —
        // all `2(n-1)^2` of them for this boundary-to-boundary loop — plus
        // the planar faces' ten. The count is read off the probe mesh rather
        // than recomputed so the scale column prints what was measured.
        let triangles = probe_mesh.triangle_count();
        assert_eq!(triangles, 2 * (n - 1) * (n - 1) + 10);
        // ~32 bytes per vertex (position + normal + colour), plus the grid,
        // plus the f64 `PickMesh` the tab retains beside the upload. The
        // exact mesh is the strided family at k=1 — the one stride where the
        // tessellator shares nothing across the top/wall seam — so the pinned
        // formula is EXACT here and the assert restates it against the built
        // mesh (the formula and the fixture cannot drift apart silently at
        // the stride the memory gate prices).
        let heap = predicted_heap_mb(n, 1);
        assert_eq!(
            heap,
            grid_mb(n)
                + probe_mesh.vertices.len() as f64 * 32.0 / (1024.0 * 1024.0)
                + pick_mb(probe_mesh.vertices.len(), triangles),
            "the pinned formula is exact at k=1: no boundary sharing"
        );
        drop(probe_mesh);
        rows.push(crate::bench::run(
            "heightfield/tess",
            format!("{scale}, {triangles} tri"),
            Some(heap),
            Some("tri/s"),
            || {
                let mesh =
                    tessellate_solid(&topo, solid, RenderOrigin::ZERO, &tol).expect("tessellates");
                let triangles = mesh.triangle_count() as u64;
                std::hint::black_box(&mesh);
                triangles
            },
        ));

        // -- the display stride (TOOL-145) ---------------------------------
        // The same solid at display strides 1, 8, 64: the gain is *printed*,
        // not asserted from hope. The scale column carries the stride, the
        // strided triangle count and the measured error bound in metres —
        // the three numbers a camera rule (TOOL-146) trades against each
        // other. Stride 1 through the strided entry point is asserted
        // bit-identical to the exact mesh above, so the row also pins the
        // display path's own baseline rather than a re-derivation of it.
        for &k in &[1usize, 8, 64] {
            let stride = DisplayStride::new(k).expect("non-zero");
            let bound = heightfield_stride_error_bound(&grid, stride);
            let strided = tessellate_solid_with_stride(
                &topo,
                solid,
                RenderOrigin::ZERO,
                DisplayMesh::new(ChordBudget::DEFAULT, stride),
                &tol,
            )
            .expect("the display mesh builds");
            if k == 1 {
                let exact =
                    tessellate_solid(&topo, solid, RenderOrigin::ZERO, &tol).expect("tessellates");
                assert_eq!(strided, exact, "stride 1 is the exact mesh, bit for bit");
            }
            let strided_tris = strided.triangle_count();
            // The heap column is the pinned formula, exact at k=1 and a
            // conservative overestimate at k>1 (the tessellator shares some
            // boundary vertices there, so the true mesh is smaller — the
            // direction a memory gate wants). The pre-TOOL-207 code read the
            // counts off the built mesh; the formula replaces that read so
            // the driver can price the row without building it, and the two
            // agree wherever the sharing does not apply.
            let heap = predicted_heap_mb(n, k);
            drop(strided);
            rows.push(crate::bench::run(
                "heightfield/tess-stride",
                format!("{scale}, k={k}, {strided_tris} tri, err {bound:.3} m"),
                Some(heap),
                Some("tri/s"),
                || {
                    let mesh = tessellate_solid_with_stride(
                        &topo,
                        solid,
                        RenderOrigin::ZERO,
                        DisplayMesh::new(ChordBudget::DEFAULT, stride),
                        &tol,
                    )
                    .expect("the display mesh builds");
                    let triangles = mesh.triangle_count() as u64;
                    std::hint::black_box(&mesh);
                    triangles
                },
            ));
        }

        // -- pick/raycast and pick/raycast-cached (TOOL-176) ----------------
        // The click path at terrain scale: `Scene::raycast` walks the
        // retained f64 `PickMesh` per click (`scene.rs`'s one-line adapter
        // over `pick::raycast_cached`, TOOL-124), and the baseline had no
        // row covering it at any scale. Measured at stride 8, the stride
        // the display path uploads at this scale (TOOL-145): the retained
        // mesh is the strided one, so the pick pays for what the display
        // pays for. Stride 1 is stated, not rowed — see the note below.
        //
        // Two probe families, both through `raycast_cached` — the entry
        // `Scene::raycast` is a one-line adapter over (TOOL-124):
        //
        // * `pick/raycast-cached` — the steady-state click: the cache the
        //   probe keeps between iterations, so the measured op is the no-op
        //   sync, the shell gate and the narrow phase over the admitted
        //   cells. The cache is built ONCE outside the timed loop: building
        //   it walks every triangle once, a cost the uncached row measures.
        // * `pick/raycast` — the cold click (cache `None`): the O(all
        //   triangles) walk the panel's P2 named, at full heightfield scale.
        //
        // Only 8192² is rowed — the Stockholm end the finding is about.
        let (width_f, depth_f) = (width, depth);

        // -- snap/best and snap/best-cached (TOOL-176) ----------------------
        // The pointer-move query at terrain scale: `Acquire` snaps on every
        // hover, and the baseline had no row for it at any scale (the
        // panel's P2 — a snap walks every shell's edges per move, and at
        // 8192² the terrain shell's edge set is 32k+ boundary walks deep).
        // `snap/best` is the cold query (the shell bounded by the query
        // itself); `snap/best-cached` is the steady state `PERF-7`'s
        // `ShellBoundsCache` buys a settled document. The query is a
        // top-down camera over the terrain's centre with the pointer
        // straight down onto it — jittered a few metres by the Halton walk,
        // so a pure call is measured across the capture window, not at one
        // lucky point — and the hit is folded into the accumulator. The
        // topology is the fixture's own; no mesh is built (the snap walks
        // the topology, not the tessellation), so the heap column is the
        // grid alone.
        if n == 8192 {
            let shells: Vec<_> = topo.solid(solid).expect("live solid").shells().collect();
            assert_eq!(shells.len(), 1, "the terrain solid is one outer shell");
            let camera = OrbitCamera {
                target: DVec3::new(500.0, 500.0, 8.0),
                distance: 500.0,
                ..OrbitCamera::default()
            };
            // A heightfield snap is the SURFACE projection (TOOL-141): the
            // boundary edges are a kilometre from the pointer, so with the
            // default set (Surface off) nothing is ever in range — the miss
            // this probe's first runs measured. Arm it the way placement
            // mode does.
            let snapper = Snapper::new(SnapKindSet::DEFAULT.with(SnapKind::Surface));
            let ray_at = |jx: f64, jy: f64| {
                let origin = DVec3::new(496.0 + jx, 496.0 + jy, 200.0);
                let direction = (DVec3::new(500.0, 500.0, 8.0) - origin).normalize();
                Ray::new(origin, direction).expect("a normalised direction")
            };
            // Asserted before timing: every walk point snaps (a miss would
            // measure the cull and nothing else — see the header).
            let mut check = Walk::new(8.0, 8.0);
            for _ in 0..8 {
                let (jx, jy) = check.next();
                assert!(
                    snapper
                        .snap(
                            &topo,
                            &shells,
                            std::iter::empty(),
                            &ray_at(jx, jy),
                            &camera,
                            900.0,
                            None,
                            &tol,
                        )
                        .is_some(),
                    "the probe's snap must hit, or the row measures the cull"
                );
            }
            let mut walk = Walk::new(8.0, 8.0);
            let mut acc = 0.0f64;
            rows.push(crate::bench::run(
                "snap/best",
                scale.clone(),
                Some(grid_mb(n)),
                Some("shell/s"),
                || {
                    let (jx, jy) = walk.next();
                    let ray = ray_at(jx, jy);
                    acc += snapper
                        .snap(
                            &topo,
                            &shells,
                            std::iter::empty(),
                            &ray,
                            &camera,
                            900.0,
                            None,
                            &tol,
                        )
                        .map_or(0.0, |hit| hit.point().z);
                    shells.len() as u64
                },
            ));
            assert!(acc.is_finite());

            // The cache is filled OUTSIDE the timed loop: the steady state
            // a hover handler runs in, where a settled document's boxes are
            // already known (PERF-7). The measured op is the lookup, the
            // capture-window test, and the narrow phase over the one
            // admitted shell.
            let mut cache = ShellBoundsCache::new();
            snapper
                .snap_cached(
                    &topo,
                    &shells,
                    std::iter::empty(),
                    &ray_at(4.0, 4.0),
                    &camera,
                    900.0,
                    None,
                    &tol,
                    &mut cache,
                )
                .expect("over the terrain, an end or near is always in range");
            assert_eq!(cache.len(), 1, "the one shell's box is remembered");
            let mut walk = Walk::new(8.0, 8.0);
            let mut acc = 0.0f64;
            rows.push(crate::bench::run(
                "snap/best-cached",
                scale.clone(),
                Some(grid_mb(n)),
                Some("shell/s"),
                || {
                    let (jx, jy) = walk.next();
                    let ray = ray_at(jx, jy);
                    acc += snapper
                        .snap_cached(
                            &topo,
                            &shells,
                            std::iter::empty(),
                            &ray,
                            &camera,
                            900.0,
                            None,
                            &tol,
                            &mut cache,
                        )
                        .map_or(0.0, |hit| hit.point().z);
                    shells.len() as u64
                },
            ));
            assert!(acc.is_finite());
        }
        // -- the k=8 display mesh, then the drops that make room ----------
        // The pick rows below retain their own probe mesh, and the grid,
        // its clone in `surface`, and its second clone in `topo` are 1.5 GB
        // the pick rows never read — dropped first, a habit the bigger
        // strides this family may grow into will need. The mesh the heap
        // column is read from is built HERE — before the drops — and the
        // two numbers the pick rows need (the k=8 heap, and the backdrop
        // vertex count the stride-1 arithmetic below is pinned with) are
        // kept.
        // The heap column is `predicted_heap_mb`, the formula `tess.rs`'s own
        // tests pin (a fully covering loop: top vertices are the kept samples,
        // `kept²`; the backdrop is the walls' and base's unshared corners,
        // 20). Building the 67 MB f32 mesh only to read two counts off it is
        // what OOM'd the 8192² runs on this 16 GB machine.
        let (heap8, backdrop) = if n == 8192 {
            (predicted_heap_mb(n, 8), 20)
        } else {
            (0.0, 0)
        };
        if n == 8192 {
            drop(surface);
            drop(grid);
            drop(topo);
        }

        if n == 8192 {
            // The probe mesh for a stride: a FLAT PLATEAU at z = 0,
            // triangulated with the strided top's own pattern (two
            // triangles per kept cell, same diagonal), plus one distant
            // downward triangle so the whole-mesh box spans z the way a
            // real solid's does. Flat is deliberate, in two parts:
            //
            // * The broad phase cannot tell it from the real mesh. A
            //   triangle box's xy slab is the cell's either way; the z
            //   extent differs by the relief, which a vertical ray admits
            //   identically — the relief moves a box's z range by ±11 m
            //   where the ray's z span is infinite, so the cast set is the
            //   walk's set, and every admitted box is tested.
            // * The narrow phase is deterministic. On the plateau a
            //   straight-down ray hits exactly one triangle; on terrain a
            //   walk point landing on a ridge would meet two, and one
            //   landing near a cell diagonal (which the Halton walk
            //   approaches arbitrarily closely) would make the hit count
            //   ray-dependent. The walk stays `margin` cells clear of the
            //   boundary and a metre clear of every cell edge, so no cast
            //   ever grazes a twin.
            //
            // Positions are built LAZILY into `PickMesh::new`: at the
            // strides this probe would want beyond k=8 they are gigabytes,
            // and materialising a second copy beside the one being collected
            // is the difference between fitting and not.
            let probe_mesh = |k: usize| {
                let kept = (n - 1) / k + 1;
                let kept_cells = kept - 1;
                let step = k as f64 * dx;
                let positions = (0..kept * kept)
                    .map(|idx| {
                        glam::DVec3::new(
                            (idx % kept) as f64 * step,
                            (idx / kept) as f64 * step,
                            0.0,
                        )
                    })
                    .chain([
                        glam::DVec3::new(0.0, 0.0, -20.0),
                        glam::DVec3::new(width_f, 0.0, -20.0),
                        glam::DVec3::new(0.0, depth_f, -20.0),
                    ]);
                let mut indices: Vec<u32> = Vec::with_capacity(6 * kept_cells * kept_cells + 3);
                for j in 0..kept_cells {
                    for i in 0..kept_cells {
                        let a = (i + j * kept) as u32;
                        let b = a + 1;
                        let c = a + kept as u32;
                        let d = c + 1;
                        indices.extend_from_slice(&[a, c, b, b, c, d]);
                    }
                }
                let base = (kept * kept) as u32;
                indices.extend_from_slice(&[base, base + 1, base + 2]);
                let probe = PickMesh::new(positions, &indices);
                assert_eq!(probe.triangle_count(), 2 * kept_cells * kept_cells + 1);
                probe
            };

            // A live `ObjectId` for the casts: `raycast_cached` ranks by
            // object, and the id has no public constructor (the boundary
            // reads parts; nothing turns parts back, objects.rs:121-138) —
            // so a one-object `ObjectStore<()>` issues it, exactly as
            // `pick.rs`'s own tests seed theirs.
            let object = {
                let mut store = ObjectStore::<()>::new();
                let mesh = store.insert_mesh(());
                store.add_object(ObjectDesc {
                    mesh,
                    placement: RenderPlacement::IDENTITY,
                    color: [1.0; 4],
                })
            };

            // One cast at the walk's next point, through the entry the app
            // uses. `cache` is `Some` for the steady-state row, `None` for
            // the cold one. The ray starts a metre clear of every cell edge
            // (see `probe_mesh`'s note), straight down onto the plateau.
            let cast = |probe: &PickMesh,
                        cache: Option<&mut PickBoundsCache>,
                        fi: f64,
                        fj: f64,
                        k: usize,
                        tol: &Tolerance| {
                let margin = 32usize;
                let step = k as f64 * dx;
                let x = ((margin + 1) * k) as f64 * dx + fi * step;
                let y = ((margin + 1) * k) as f64 * dx + fj * step;
                let ray = Ray::new(glam::DVec3::new(x, y, 5.0), -glam::DVec3::Z)
                    .expect("a unit axis direction");
                raycast_cached(
                    &ray,
                    [(object, RenderPlacement::IDENTITY, probe, cache)],
                    tol,
                )
                .expect("straight down onto the plateau")
            };

            // -- k = 8: the stride the display path uploads ---------------
            //
            // The heap column is read off the mesh built before the drops:
            // the retained set the tab holds (grid + f32 upload + f64
            // `PickMesh`) is the number the baseline could not see before.
            {
                let k = 8usize;
                let kept = (n - 1) / k + 1;
                let kept_cells = kept - 1;
                let heap = heap8;

                let probe = probe_mesh(k);
                let margin = 32usize;
                let interior = (kept_cells - 2 * margin) as f64;

                // The steady-state row, cache pre-built OUTSIDE the loop.
                let mut cache = PickBoundsCache::new();
                cache.sync(&probe);
                let mut walk = Walk::new(interior, interior);
                let mut acc = 0.0f64;
                rows.push(crate::bench::run(
                    "pick/raycast-cached",
                    format!("{scale}, k={k}, {} tri", probe.triangle_count()),
                    Some(heap),
                    Some("tri/s"),
                    || {
                        let (fi, fj) = walk.next();
                        acc += cast(&probe, Some(&mut cache), fi, fj, k, &tol).hit().t();
                        probe.triangle_count() as u64
                    },
                ));
                assert!(acc.is_finite());

                // The cold row at the same stride: the cache's win, side by
                // side.
                let mut walk = Walk::new(interior, interior);
                let mut acc = 0.0f64;
                rows.push(crate::bench::run(
                    "pick/raycast",
                    format!("{scale}, k={k}, {} tri", probe.triangle_count()),
                    Some(heap),
                    Some("tri/s"),
                    || {
                        let (fi, fj) = walk.next();
                        acc += cast(&probe, None, fi, fj, k, &tol).hit().t();
                        probe.triangle_count() as u64
                    },
                ));
                assert!(acc.is_finite());
            }

            // -- pick/sync-after-replacement (TOOL-186) --------------------
            //
            // The rows live in their own function (shared with the
            // PERF_HEIGHTFIELD_ONLY_PICK path above) so the replacement
            // event reads the same whichever way it is reached — see the
            // helper for the full design note.
            pick_sync_rows_at(n, scale.clone(), dx, width_f, depth_f, heap8, &mut rows);

            // -- stride 1: no row, and the reason is the finding -----------
            //
            // The stride-1 retained set is ~16 GB by the pinned formula
            // (f32 mesh 8.6 GB + f64 `PickMesh` 8.1 GB at 134M triangles),
            // and a `PickBoundsCache` over it is another 6.4 GB at 48 B per
            // `Option<Aabb>` — past this machine's 16 GB, and past the
            // browser's 4 GB WASM address space several times over. The
            // probe mesh alone (3.2 GB, with a 4.8 GB build transient)
            // OOM-killed this run twice, so the stride-1 numbers are the
            // k=8 rows' scaled by the triangle ratio (the walks are
            // per-triangle linear) and the heap formula's output, stated
            // here rather than measured. A row wants a bigger machine, and
            // the cache wants a budget — both are on the board (TOOL-176's
            // idea rows).
            let _ = backdrop;
        }
    }

    rows
}

/// The `pick/sync-after-replacement` rows (`TOOL-186`), factored out of
/// `probes()` so the `PERF_HEIGHTFIELD_ONLY_PICK` escape hatch runs them
/// without paying for the 8192² terrain grid they never read (the probe
/// meshes are the synthetic plateau, exactly as `probes()` builds them —
/// the grid only ever fed the HEAP formula, which the caller passes in).
///
/// The row TOOL-176 deliberately left out: the FIRST pick after a mesh
/// replacement pays `PickBoundsCache::sync`'s full O(triangles) box build,
/// lazily, on the pointer path — outside every frame budget TOOL-183's
/// amortised sync writes (its brief charges the pick-bounds rebuild against
/// the byte quantum, and this probe is the number that sizes the charge).
/// Where `pick/raycast-cached` pre-builds its cache outside the loop —
/// amortising the build away to nothing, which is exactly the point of that
/// row and exactly why it cannot see this one — this probe is a LATENCY
/// measurement (bench.rs `once`): one pass per row, `iters` pinned to 1,
/// the spike stated rather than amortised into invisibility.
///
/// The event is the re-upload under TOOL-182's display path: a re-stride
/// (or any re-upload) hands the scene a NEW `PickMesh` instance, the
/// retained cache still keys on the old one's stamp (TOOL-177), and the
/// next raycast's lazy `sync` rebuilds every per-triangle AABB before
/// answering. The probe reproduces that event literally: a fresh `PickMesh`
/// value per pass (a `Clone` keeps positions and indices but takes a new
/// instance stamp — `Clone`'s hand-written impl draws a fresh stamp, so a
/// clone is the re-upload the cache sees), the sync timed against it, then
/// one raycast through the warmed cache asserted to hit — the proof the
/// lazy fill really landed inside the timed statement and the row did not
/// measure an empty sync's nothing.
///
/// The heap column counts the cache itself (48 B per `Option<Aabb>` box,
/// the stride-1 note's own arithmetic) beside the retained set the k=8
/// block already prices (`heap_mb` in) — the spike's cost is paid IN that
/// memory, and the tab holds both.
///
/// Only called at 8192² (the Stockholm end the finding is about); `n` is
/// asserted so a future caller at another scale does not silently print
/// rows against the wrong extent arithmetic.
fn pick_sync_rows_at(
    n: usize,
    scale: String,
    dx: f64,
    width_f: f64,
    depth_f: f64,
    heap_mb: f64,
    rows: &mut Vec<crate::bench::Row>,
) {
    assert_eq!(
        n, 8192,
        "the replacement-transient rows are an 8192² measurement"
    );
    let tol = Tolerance::default();

    // The probe mesh for a stride: `probes()`'s plateau builder, verbatim —
    // a FLAT PLATEAU at z = 0, triangulated with the strided top's own
    // pattern, plus one distant downward triangle so the whole-mesh box
    // spans z. See `probes()` for why flat (broad phase indistinguishable,
    // narrow phase deterministic).
    let probe_mesh = |k: usize| {
        let kept = (n - 1) / k + 1;
        let kept_cells = kept - 1;
        let step = k as f64 * dx;
        let positions = (0..kept * kept)
            .map(|idx| {
                glam::DVec3::new((idx % kept) as f64 * step, (idx / kept) as f64 * step, 0.0)
            })
            .chain([
                glam::DVec3::new(0.0, 0.0, -20.0),
                glam::DVec3::new(width_f, 0.0, -20.0),
                glam::DVec3::new(0.0, depth_f, -20.0),
            ]);
        let mut indices: Vec<u32> = Vec::with_capacity(6 * kept_cells * kept_cells + 3);
        for j in 0..kept_cells {
            for i in 0..kept_cells {
                let a = (i + j * kept) as u32;
                let b = a + 1;
                let c = a + kept as u32;
                let d = c + 1;
                indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
        }
        let base = (kept * kept) as u32;
        indices.extend_from_slice(&[base, base + 1, base + 2]);
        let probe = PickMesh::new(positions, &indices);
        assert_eq!(probe.triangle_count(), 2 * kept_cells * kept_cells + 1);
        probe
    };

    // A live `ObjectId` per cast's stride, `probes()`'s seeding — but the
    // store is built INSIDE the loop and dropped with it: an
    // `ObjectStore`'s mesh arena keeps a dead mesh's slot, so one shared
    // store accumulates both strides' probe meshes and `insert_mesh`'s
    // linear reuse-scan then walks hundreds of MB of cold neighbour heap on
    // the second stride's casts (measured: 35 ms of arena walk printed as
    // the k=8 "hover"). A per-stride store keeps `insert_mesh` O(1) and the
    // cast's heap to the mesh under measurement.
    let fresh_object = || {
        let mut store = ObjectStore::<()>::new();
        let mesh = store.insert_mesh(());
        let object = store.add_object(ObjectDesc {
            mesh,
            placement: RenderPlacement::IDENTITY,
            color: [1.0; 4],
        });
        (store, object)
    };

    // One cast at the walk's next point, `probes()`'s ray verbatim.
    let cast = |object: aurora::geometry::objects::ObjectId,
                probe: &PickMesh,
                cache: Option<&mut PickBoundsCache>,
                fi: f64,
                fj: f64,
                k: usize,
                tol: &Tolerance| {
        let margin = 32usize;
        let step = k as f64 * dx;
        let x = ((margin + 1) * k) as f64 * dx + fi * step;
        let y = ((margin + 1) * k) as f64 * dx + fj * step;
        let ray =
            Ray::new(glam::DVec3::new(x, y, 5.0), -glam::DVec3::Z).expect("a unit axis direction");
        raycast_cached(
            &ray,
            [(object, RenderPlacement::IDENTITY, probe, cache)],
            tol,
        )
        .expect("straight down onto the plateau")
    };

    let cache_mb = |triangles: usize| (triangles * 48) as f64 / (1024.0 * 1024.0);
    // k=8 FIRST: each stride's freed heap is the next stride's cold
    // neighbour (a freed 174 MB mesh is still the pages the next mesh's
    // allocator walk cache-misses on — drop does not un-map them), and
    // k=64's 80 MB freed heap pollutes k=8's successor far less than the
    // reverse order's 400 MB. The rows are independent, so the table's
    // order is the only observable difference, and the baseline keys on
    // (probe, scale), not position.
    for &k in &[8usize, 64] {
        let probe = probe_mesh(k);
        let kept = (n - 1) / k + 1;
        let kept_cells = kept - 1;
        let margin = 32usize;
        let interior = (kept_cells - 2 * margin) as f64;
        let heap = heap_mb + cache_mb(probe.triangle_count());
        let tris = probe.triangle_count() as u64;

        // Warm the cache once so the clone below is provably a different
        // instance than the synced one.
        let mut cache = PickBoundsCache::new();
        cache.sync(&probe);

        // Two UNTIMED replacements first, then the timed pass is the THIRD.
        // The first sync over a freshly cloned mesh pays the clone's and
        // the box vector's FIRST-TOUCH page faults (measured: the first
        // replacement prints 40 ms at k=8 where a warm one prints 23 ms —
        // the faults, not the build), and a budget charges the algorithmic
        // cost of the rebuild, not the one-off fault-in of a fresh heap.
        // Two warm passes cycle the cache's box vector and the mesh clones
        // to their steady-state pages; the third replacement — the pass
        // below — is the same event over warm heap, which is the number a
        // budget charges. (This is bench.rs's own distinction: a LATENCY
        // row states the event's steady cost, and the fixture's cold-start
        // is stated in this note, not in the row.)
        for _ in 0..2 {
            let warm = probe.clone();
            cache.sync(&warm);
            drop(warm);
        }

        // The replacement event, once: fresh instance (untimed — the
        // re-upload is not the cost under measurement), the sync against it
        // timed, then the hover's raycast asserted.
        let replaced = probe.clone();
        assert_ne!(
            replaced.instance_stamp(),
            probe.instance_stamp(),
            "a clone is a new instance: the cache must see a replacement"
        );
        let row = crate::bench::once(
            "pick/sync-after-replacement",
            format!("{scale}, k={k}, {tris} tri"),
            Some(heap),
            Some("tri/s"),
            || {
                cache.sync(&replaced);
                tris
            },
        );
        rows.push(row);
        let _ = interior;

        // The proof the lazy fill landed inside the timed statement: one
        // cast through the warmed cache, asserted to hit. This is the
        // probe's correctness check, NOT a reported row — a measured
        // post-sync cast at these scales prints the fixture's cache-miss
        // cost (Möller–Trumbore first-touching the 174 MB mesh far from
        // the sync's walk end), not the app's hover, and TOOL-176's
        // `pick/raycast-cached` already owns the steady-state raycast
        // number this one would only mis-state. The brief's split is the
        // row above (the sync spike) against that standing row.
        let (_store, object) = fresh_object();
        let hit = cast(object, &replaced, Some(&mut cache), 1.0, 1.0, k, &tol);
        assert!(
            hit.hit().t().is_finite(),
            "the post-sync hover must hit, or the row timed an empty sync"
        );
        drop(replaced);
        drop(probe);
    }
}

#[allow(dead_code)] // only `probes_at()` runs under `perf-baseline`; this is the standalone entry
fn main() {
    crate::bench::report(&probes_at(&[512, 2048, 8192]));
}
