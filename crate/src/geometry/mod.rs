//! Platform-independent geometry. Deliberately free of `wgpu`/`wasm-bindgen`
//! dependencies so it compiles and unit-tests on the host via `cargo test`.
//!
//! Coordinate system: **Z-up**, right-handed, following architecture/CAD
//! convention (Revit/AutoCAD/Rhino). Footprints are drawn in the XY plane and
//! extruded along +Z. One unit equals **one metre**.

pub mod objects;
pub mod primitives;
pub mod seed;
pub mod triangulate;

use std::collections::HashMap;

use bytemuck::{Pod, Zeroable};
use glam::{DMat4, DVec3, Vec3};

/// A single vertex. `normal` is required for lighting; faces are flat-shaded,
/// so vertices are not shared between faces with differing normals.
///
/// 3 + 3 + 3 `f32` = 36 bytes with no padding, so `Pod` is sound.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
}

impl Vertex {
    pub fn new(position: Vec3, normal: Vec3, color: [f32; 3]) -> Self {
        Self {
            position: position.to_array(),
            normal: normal.to_array(),
            color,
        }
    }
}

/// An indexed triangle mesh in local space.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl MeshData {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// Append a vertex, returning its index.
    pub fn push_vertex(&mut self, v: Vertex) -> u32 {
        let i = self.vertices.len() as u32;
        self.vertices.push(v);
        i
    }

    /// Append a triangle by existing vertex indices.
    pub fn push_indices(&mut self, a: u32, b: u32, c: u32) {
        self.indices.extend_from_slice(&[a, b, c]);
    }

    /// Append a flat-shaded quad `(a, b, c, d)` wound counter-clockwise when
    /// viewed from the side the normal points toward. Emits 4 vertices and 2
    /// triangles.
    pub fn push_quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, normal: Vec3, color: [f32; 3]) {
        let base = self.vertices.len() as u32;
        for p in [a, b, c, d] {
            self.vertices.push(Vertex::new(p, normal, color));
        }
        self.push_indices(base, base + 1, base + 2);
        self.push_indices(base, base + 2, base + 3);
    }

    /// Merge `other` into `self`, offsetting its indices.
    pub fn merge(&mut self, other: &MeshData) {
        let offset = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&other.vertices);
        self.indices
            .extend(other.indices.iter().map(|i| i + offset));
    }

    /// Axis-aligned bounding box as `(min, max)`, or `None` when empty.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let first = self.vertices.first()?;
        let mut min = Vec3::from_array(first.position);
        let mut max = min;
        for v in &self.vertices[1..] {
            let p = Vec3::from_array(v.position);
            min = min.min(p);
            max = max.max(p);
        }
        Some((min, max))
    }

    /// The mesh's **face-boundary edges**, as canonical `[lo, hi]` index pairs
    /// sorted for determinism.
    ///
    /// An edge is returned when exactly one triangle uses it. That rule is what
    /// makes this usable as a wireframe rather than a triangulation dump:
    ///
    /// * A diagonal inside a face — the shared edge of the two triangles of a
    ///   `push_quad`, or any diagonal `triangulate` introduces inside a polygon
    ///   cap — is used **twice**, so it is dropped. Drawing it would put a line
    ///   across the middle of every wall and slab.
    /// * A real corner between two faces survives, because faces are flat-shaded
    ///   and so do **not** share vertices (see [`Vertex`]). The two faces meeting
    ///   at a corner each contribute their own coincident copy of it, which is
    ///   why a box yields 24 segments over 12 distinct positions.
    /// * A non-manifold edge (three or more triangles) is dropped as well. There
    ///   is no correct single answer for one, and `validate.rs` is where such a
    ///   solid should be caught, not here.
    ///
    /// The corollary is that a **welded** mesh — one sharing vertices across
    /// faces, which nothing in this crate currently produces — returns nothing.
    /// If smooth-shaded meshes ever arrive, this needs a normal-angle threshold
    /// rather than a pure index count; it does not need a different signature.
    ///
    /// Degenerate edges (`a == b`) are skipped: they carry no direction and
    /// would render as nothing anyway.
    pub fn edges(&self) -> Vec<[u32; 2]> {
        let mut uses: HashMap<[u32; 2], u32> = HashMap::new();
        for tri in self.indices.chunks_exact(3) {
            // Skip the whole triangle, not just its zero-length side. A sliver
            // (a, b, b) walks a-b and b-a, which would push a genuine edge's
            // count from 1 to 2 and delete it from the wireframe -- a gap in a
            // neighbouring face caused by a triangle that draws nothing.
            if tri[0] == tri[1] || tri[1] == tri[2] || tri[0] == tri[2] {
                continue;
            }
            for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                // Canonical order, so (a, b) and (b, a) are the same edge.
                let key = if a < b { [a, b] } else { [b, a] };
                *uses.entry(key).or_insert(0) += 1;
            }
        }
        let mut edges: Vec<[u32; 2]> = uses
            .into_iter()
            .filter(|&(_, count)| count == 1)
            .map(|(edge, _)| edge)
            .collect();
        // `HashMap` iteration order is randomised per process. Sorting keeps the
        // overlay vertex buffer byte-identical frame to frame and the tests
        // reproducible.
        edges.sort_unstable();
        edges
    }

    /// Signed volume via the divergence theorem. Positive for a closed mesh
    /// whose triangles are wound counter-clockwise when seen from outside, so
    /// this doubles as an orientation check in tests.
    pub fn signed_volume(&self) -> f32 {
        let mut total = 0.0;
        for tri in self.indices.chunks_exact(3) {
            let a = Vec3::from_array(self.vertices[tri[0] as usize].position);
            let b = Vec3::from_array(self.vertices[tri[1] as usize].position);
            let c = Vec3::from_array(self.vertices[tri[2] as usize].position);
            total += a.dot(b.cross(c));
        }
        total / 6.0
    }
}

/// A vertex of the overlay line list: world-space position plus RGBA.
///
/// Colour is per-vertex rather than per-draw so that every overlay in a frame —
/// wireframe, selection outline, gumball axes, snap marker — batches into one
/// buffer and two draw calls. A per-draw uniform would mean one draw per colour.
///
/// 3 + 4 `f32` = 28 bytes with no padding, so `Pod` is sound.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct LineVertex {
    pub position: [f32; 3],
    pub color: [f32; 4],
}

/// How an overlay segment interacts with the depth buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlayDepth {
    /// Occluded by solids in front of it. Wireframes and selection outlines,
    /// which read as wrong when they show through a wall.
    Tested,
    /// Always drawn, whatever is in front. Gumball handles and snap markers,
    /// which are UI: a handle you cannot see is a handle you cannot grab.
    OnTop,
}

/// CPU-side accumulator for one frame of overlay lines.
///
/// Rebuilt every frame by the caller (`clear` then push) and uploaded into a
/// single persistent GPU buffer. The two depth classes are kept in separate
/// vectors so the renderer can upload them back to back and issue one draw per
/// pipeline, rather than sorting or switching pipelines per segment.
///
/// **This is an f64 -> f32 narrowing point** (invariant 2), for the same reason
/// as `ObjectData::new`: WebGPU has no f64, and these positions are headed
/// straight for a vertex buffer. Inputs are `DVec3` so callers never do overlay
/// arithmetic in f32. Positions are world-space, so at the 1e4 m model bound f32
/// resolves ~1 mm — the document-origin offset of invariant 3 belongs here too
/// when it lands, subtracted on the way in, with no signature change.
#[derive(Clone, Debug, Default)]
pub struct OverlayLines {
    depth_tested: Vec<LineVertex>,
    on_top: Vec<LineVertex>,
}

impl OverlayLines {
    pub fn new() -> Self {
        Self::default()
    }

    /// Drop every segment. Call once per frame before rebuilding.
    pub fn clear(&mut self) {
        self.depth_tested.clear();
        self.on_top.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.depth_tested.is_empty() && self.on_top.is_empty()
    }

    /// Total vertices across both classes; two per segment.
    pub fn vertex_count(&self) -> usize {
        self.depth_tested.len() + self.on_top.len()
    }

    pub fn depth_tested(&self) -> &[LineVertex] {
        &self.depth_tested
    }

    pub fn on_top(&self) -> &[LineVertex] {
        &self.on_top
    }

    /// Append one world-space segment.
    pub fn line(&mut self, a: DVec3, b: DVec3, color: [f32; 4], depth: OverlayDepth) {
        let bucket = match depth {
            OverlayDepth::Tested => &mut self.depth_tested,
            OverlayDepth::OnTop => &mut self.on_top,
        };
        for p in [a, b] {
            let p = p.as_vec3();
            bucket.push(LineVertex {
                position: p.to_array(),
                color,
            });
        }
    }

    /// Append `points` as a connected run of segments. Fewer than two points
    /// emits nothing.
    pub fn polyline(&mut self, points: &[DVec3], color: [f32; 4], depth: OverlayDepth) {
        for pair in points.windows(2) {
            self.line(pair[0], pair[1], color, depth);
        }
    }

    /// Append the face-boundary edges of `mesh` (see [`MeshData::edges`]),
    /// transformed from mesh-local space into the world by `transform`.
    ///
    /// `transform` is the same `DMat4` the object carries, so a wireframe lines
    /// up with the solid it outlines to the precision of the shared narrowing.
    pub fn wireframe(
        &mut self,
        mesh: &MeshData,
        transform: &DMat4,
        color: [f32; 4],
        depth: OverlayDepth,
    ) {
        for [a, b] in mesh.edges() {
            let pa = Vec3::from_array(mesh.vertices[a as usize].position);
            let pb = Vec3::from_array(mesh.vertices[b as usize].position);
            self.line(
                transform.transform_point3(pa.as_dvec3()),
                transform.transform_point3(pb.as_dvec3()),
                color,
                depth,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::ops::extrude::{extrude, Profile};
    use crate::kernel::tess::{tessellate_solid, RenderOrigin};
    use crate::kernel::tol::Tolerance;
    use crate::kernel::topo::id::FeatureId;
    use crate::kernel::topo::Topology;
    use glam::DVec2;

    const COLOR: [f32; 3] = [0.6, 0.6, 0.6];
    const RGBA: [f32; 4] = [1.0, 0.5, 0.25, 1.0];

    /// A prism over `footprint` (XY metres, rising from `z = 0`), meshed the way
    /// the application meshes model geometry: `kernel::ops::extrude` to a B-rep,
    /// then `kernel::tess`.
    ///
    /// `0.8a` deleted the f32 `geometry::extrude` builders these fixtures used
    /// to call, and this is deliberately the *surviving producer* rather than a
    /// test-only copy of the deleted one — a copy would be the deletion in name
    /// only, and would pin a mesh layout nothing in the application produces.
    /// The two properties the tests below rely on are `tess`'s and were the old
    /// builders' too: one vertex per corner **per face**, so flat-shaded faces
    /// never share a vertex; and cap triangles indexing those shared corners, so
    /// a triangulation diagonal inside a cap is used twice and `edges()` drops
    /// it.
    fn prism_mesh(footprint: &[DVec2], height: f64) -> MeshData {
        let tol = Tolerance::default();
        let mut topo = Topology::new();
        let ring: Vec<DVec3> = footprint.iter().map(|p| p.extend(0.0)).collect();
        let solid = extrude(
            &mut topo,
            &Profile::polygon(&ring, &[]),
            DVec3::Z * height,
            FeatureId::new(1),
            &tol,
        )
        .expect("a closed footprint extrudes");
        tessellate_solid(&topo, solid, RenderOrigin::ZERO, &tol)
            .expect("a straight-edged solid meshes")
    }

    /// The cuboid the deleted `primitives::box_solid` built: centred on the
    /// origin in XY, rising from `z = 0`.
    fn cuboid(width_x: f64, depth_y: f64, height_z: f64) -> MeshData {
        let (hx, hy) = (width_x * 0.5, depth_y * 0.5);
        prism_mesh(
            &[
                DVec2::new(-hx, -hy),
                DVec2::new(hx, -hy),
                DVec2::new(hx, hy),
                DVec2::new(-hx, hy),
            ],
            height_z,
        )
    }

    /// Collapse index edges to *positional* edges, so coincident copies produced
    /// by flat shading can be counted. Positions here are exact small binary
    /// fractions, so bit patterns compare cleanly.
    fn positional_edges(mesh: &MeshData) -> HashMap<[[u32; 3]; 2], u32> {
        let mut counts = HashMap::new();
        for [a, b] in mesh.edges() {
            let key = |i: u32| mesh.vertices[i as usize].position.map(f32::to_bits);
            let (ka, kb) = (key(a), key(b));
            let edge = if ka <= kb { [ka, kb] } else { [kb, ka] };
            *counts.entry(edge).or_insert(0) += 1;
        }
        counts
    }

    #[test]
    fn an_empty_mesh_has_no_edges() {
        assert!(MeshData::new().edges().is_empty());
    }

    #[test]
    fn a_lone_triangle_yields_its_three_sides() {
        let mut mesh = MeshData::new();
        for p in [Vec3::ZERO, Vec3::X, Vec3::Y] {
            mesh.push_vertex(Vertex::new(p, Vec3::Z, COLOR));
        }
        mesh.push_indices(0, 1, 2);
        assert_eq!(mesh.edges(), vec![[0, 1], [0, 2], [1, 2]]);
    }

    #[test]
    fn the_diagonal_of_a_quad_is_not_an_edge() {
        // The whole point of the count == 1 rule: a `push_quad` is two triangles
        // sharing the 0-2 diagonal, and a wireframe must show the 4 sides only.
        let mut mesh = MeshData::new();
        mesh.push_quad(
            Vec3::ZERO,
            Vec3::X,
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::Y,
            Vec3::Z,
            COLOR,
        );
        assert_eq!(mesh.edges(), vec![[0, 1], [0, 3], [1, 2], [2, 3]]);
    }

    #[test]
    fn edges_are_canonical_sorted_and_unique() {
        let mesh = cuboid(2.0, 3.0, 4.0);
        let edges = mesh.edges();
        assert!(edges.iter().all(|[a, b]| a < b), "not canonical: {edges:?}");
        assert!(edges.windows(2).all(|w| w[0] < w[1]), "not sorted/unique");
    }

    #[test]
    fn a_box_wireframe_is_the_twelve_edges_of_a_cuboid() {
        // Faces are flat-shaded and so own their vertices: each of the 12 real
        // corners is contributed once by each of the two faces meeting there.
        let mesh = cuboid(2.0, 3.0, 4.0);
        let counts = positional_edges(&mesh);
        assert_eq!(counts.len(), 12, "a cuboid has 12 edges");
        assert!(counts.values().all(|&c| c == 2), "{counts:?}");
        assert_eq!(mesh.edges().len(), 24);
    }

    #[test]
    fn an_l_shaped_extrusion_shows_no_triangulation_diagonals() {
        // An L needs interior diagonals to triangulate its caps. A correct
        // wireframe has exactly 3n edges for an n-gon prism: n top, n bottom,
        // n vertical -- no more, whatever the triangulator chose.
        let l = [
            DVec2::new(0.0, 0.0),
            DVec2::new(3.0, 0.0),
            DVec2::new(3.0, 1.0),
            DVec2::new(1.0, 1.0),
            DVec2::new(1.0, 3.0),
            DVec2::new(0.0, 3.0),
        ];
        let mesh = prism_mesh(&l, 2.5);
        let counts = positional_edges(&mesh);
        assert_eq!(counts.len(), 18, "6-gon prism: 6 + 6 + 6");
        assert!(counts.values().all(|&c| c == 2), "{counts:?}");
    }

    #[test]
    fn a_non_manifold_edge_is_dropped_rather_than_guessed() {
        // Three triangles on one edge: there is no single right answer, and
        // emitting it once would silently normalise a broken solid.
        let mut mesh = MeshData::new();
        for p in [
            Vec3::ZERO,
            Vec3::X,
            Vec3::Y,
            Vec3::Z,
            Vec3::new(1.0, 1.0, 1.0),
        ] {
            mesh.push_vertex(Vertex::new(p, Vec3::Z, COLOR));
        }
        mesh.push_indices(0, 1, 2);
        mesh.push_indices(0, 1, 3);
        mesh.push_indices(0, 1, 4);
        assert!(!mesh.edges().contains(&[0, 1]));
    }

    #[test]
    fn a_degenerate_triangle_cannot_delete_a_neighbours_edge() {
        // A sliver (0, 1, 1) traverses 0-1 twice. Counting it would take the
        // quad's 0-1 side from 1 use to 3 and, either way, out of the
        // wireframe: a gap in a good face caused by a triangle that draws
        // nothing. The whole degenerate triangle is skipped instead.
        let mut mesh = MeshData::new();
        mesh.push_quad(
            Vec3::ZERO,
            Vec3::X,
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::Y,
            Vec3::Z,
            COLOR,
        );
        let clean = mesh.edges();
        mesh.push_indices(0, 1, 1);
        assert_eq!(mesh.edges(), clean);
    }

    #[test]
    fn the_line_vertex_matches_its_wgsl_layout() {
        // vec3 position + vec4 colour, tightly packed: the vertex buffer layout
        // in renderer.rs hardcodes offsets 0 and 12 against this.
        assert_eq!(std::mem::size_of::<LineVertex>(), 28);
        assert_eq!(std::mem::align_of::<LineVertex>(), 4);
    }

    #[test]
    fn a_segment_lands_in_the_bucket_its_depth_class_names() {
        let mut lines = OverlayLines::new();
        assert!(lines.is_empty());
        lines.line(DVec3::ZERO, DVec3::X, RGBA, OverlayDepth::Tested);
        lines.line(DVec3::ZERO, DVec3::Y, RGBA, OverlayDepth::OnTop);
        assert_eq!(lines.depth_tested().len(), 2);
        assert_eq!(lines.on_top().len(), 2);
        assert_eq!(lines.vertex_count(), 4);
        lines.clear();
        assert!(lines.is_empty());
    }

    #[test]
    fn a_polyline_of_n_points_is_n_minus_one_segments() {
        let mut lines = OverlayLines::new();
        lines.polyline(&[DVec3::ZERO], RGBA, OverlayDepth::Tested);
        assert_eq!(lines.vertex_count(), 0, "one point is not a segment");
        lines.polyline(
            &[DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z],
            RGBA,
            OverlayDepth::Tested,
        );
        assert_eq!(lines.vertex_count(), 6);
    }

    #[test]
    fn a_wireframe_places_every_edge_through_the_object_transform() {
        let mesh = cuboid(2.0, 2.0, 2.0);
        let offset = DVec3::new(10.0, -4.0, 1.0);
        let mut lines = OverlayLines::new();
        lines.wireframe(
            &mesh,
            &DMat4::from_translation(offset),
            RGBA,
            OverlayDepth::Tested,
        );

        assert_eq!(lines.depth_tested().len(), mesh.edges().len() * 2);

        // The wireframe must bound the same box the solid does, shifted.
        let (lo, hi) = mesh.bounds().expect("box has bounds");
        for v in lines.depth_tested() {
            let p = DVec3::from_array(v.position.map(f64::from)) - offset;
            assert!(
                p.cmpge(lo.as_dvec3() - DVec3::splat(1e-5)).all()
                    && p.cmple(hi.as_dvec3() + DVec3::splat(1e-5)).all(),
                "{p} escaped the mesh bounds"
            );
            assert_eq!(v.color, RGBA);
        }
    }

    #[test]
    fn overlay_positions_stay_finite_at_the_model_bound() {
        // Same narrowing risk as `ObjectData::new`: an inf reaching the vertex
        // buffer blanks the overlay with no error anywhere.
        let mut lines = OverlayLines::new();
        let far = DVec3::splat(1.0e4);
        lines.line(-far, far, RGBA, OverlayDepth::OnTop);
        assert!(lines
            .on_top()
            .iter()
            .all(|v| v.position.iter().all(|c| c.is_finite())));
    }
}
