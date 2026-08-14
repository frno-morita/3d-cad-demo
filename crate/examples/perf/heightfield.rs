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

/// Run all four probes at every scale and return the rows. This is the
/// driver's entry point as much as `main`'s: `bench.rs`'s calibration runs
/// inside it, so a driver that wants the fresh table calls exactly this.
pub fn probes() -> Vec<crate::bench::Row> {
    let tol = Tolerance::default();
    let mut rows = Vec::new();

    for &n in &[512usize, 2048, 8192] {
        let grid = terrain(n);
        let surface = Surface::Heightfield(grid.clone());
        let scale = format!("{n}x{n}");
        let ((_, width), (_, depth)) = surface.parameter_range();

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
        // ~32 bytes per vertex (position + normal + colour), plus the grid.
        let heap = grid_mb(n) + probe_mesh.vertices.len() as f64 * 32.0 / (1024.0 * 1024.0);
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
            let heap = grid_mb(n) + strided.vertices.len() as f64 * 32.0 / (1024.0 * 1024.0);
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
    }

    rows
}

#[allow(dead_code)] // only `probes()` runs under `perf-baseline`; this is the standalone entry
fn main() {
    crate::bench::report(&probes());
}
