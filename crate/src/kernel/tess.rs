//! Tessellation driver: `Solid -> MeshData`. Owned by task `0.5b`.
//!
//! This is the **only** place f64 model coordinates become f32 render
//! coordinates, and the only place the model-origin offset is applied to
//! geometry (`AGENTS.md` invariants 2 and 3).
//!
//! # What it does
//!
//! Walks every face of a [`Solid`](crate::kernel::topo::Solid) — its outer shell
//! and then each void — projects each face's loops into an orthonormal frame of
//! that face's own plane, hands the rings to `0.5a`'s
//! [`triangulate_with_holes`], and emits the triangles as a flat-shaded
//! [`MeshData`]. Three properties follow from that arrangement and are each
//! pinned by a test:
//!
//! - **Triangles wind counter-clockwise seen from outside.** The 2D frame is
//!   built so that `e1 x e2` is the face's *outward* normal
//!   ([`Face::normal`](crate::kernel::topo::Face::normal), i.e. the surface
//!   normal times the face's sense), and `0.5a` emits counter-clockwise
//!   triangles in whatever frame it is given. So `MeshData::signed_volume` of a
//!   tessellated solid is positive, and equals the topological volume for a
//!   polyhedron.
//! - **Faces do not share vertices.** Each face emits its own copy of every
//!   corner, which flat shading requires and which
//!   [`MeshData::edges`](crate::geometry::MeshData::edges) *depends* on: a welded
//!   mesh returns no wireframe at all.
//! - **Vertex colour is white.** `mesh.wgsl` computes
//!   `in.color * object.color.rgb`, so white is the identity and the material
//!   colour stays where it belongs — on the object (`ObjectData`), from the
//!   semantic model. A colour argument here would also have to become part of
//!   the [`TessCache`] key, for a value the shader multiplies out anyway.
//!
//! # A curved edge is refused, not chorded
//!
//! [`Topology::loop_polygon`] returns a **chord** polygon, so tessellating an arc
//! edge through it would silently draw a straight line where the model has a
//! curve. Following `0.4b`, which rejects an arc in an extrusion profile for the
//! same reason (**D12**): accepting an input form later is backwards-compatible,
//! changing what an accepted form *means* is not. So a non-line edge is
//! [`TessError::CurvedEdge`] today.
//!
//! The refinement that lifts that restriction is why `&Tolerance` is already a
//! parameter (invariant 4) and why `0.2` exposes second derivatives — see the
//! `geotrait`, `line.rs` and `arc.rs` notes on curvature. It needs one decision
//! this task deliberately does not take: the chord budget for *rendering* is not
//! `Tolerance::linear` (1e-7 m would put ~1700 segments on a 1 m quarter-arc),
//! it is a render-quality tolerance, and inventing one here would freeze it.
//!
//! # The render origin, and the half of it that is not here
//!
//! See the `0.5b` section of `PLAN.md` for the decision in full. In short: the
//! offset is **derived at run time and stored nowhere**, it is an explicit
//! argument rather than a global (this module is pure; the render side is
//! `wasm32`-gated and cannot be read from here), and *two* consumers must use
//! one value — these vertices, and the camera position and object placements
//! folded into `view_proj` at `uniforms.rs`. That second half belongs to `GATE`.
//! If the two disagree the whole model shifts by a constant: every screenshot
//! looks perfect and picking is silently wrong everywhere.
//!
//! Because the offset is derived, it can change — and a change invalidates every
//! cached mesh. [`TessCache::set_origin`] is the only place that rule lives.

use std::collections::BTreeMap;
use std::fmt;

use glam::{DVec3, Vec2};

use crate::geometry::triangulate::{triangulate_with_holes, TriangulationError};
use crate::geometry::{MeshData, Vertex as MeshVertex};
use crate::kernel::geotrait::ParametricSurface;
use crate::kernel::tol::Tolerance;
use crate::kernel::topo::carrier::Curve;
use crate::kernel::topo::handle::{EdgeId, FaceId, LoopId, ShellId, SolidId};
use crate::kernel::topo::Topology;

/// Per-vertex colour of every tessellated triangle.
///
/// White, because `mesh.wgsl` multiplies it by the per-object colour: white is
/// the identity, so the object owns its material. See the module header.
const VERTEX_COLOR: [f32; 3] = [1.0, 1.0, 1.0];

/// The document-origin offset subtracted from model coordinates on their way to
/// the GPU (`AGENTS.md` invariant 3).
///
/// A newtype rather than a bare `DVec3` for two reasons that are not stylistic.
/// It makes "an offset" impossible to confuse with any other vector at a call
/// site that already passes several (**D12**, invariant 8). And because
/// [`RenderOrigin::for_bounds`] snaps to a coarse grid, two independently derived
/// origins for the same scene compare **exactly** equal — which is what lets
/// [`TessCache`] use equality as its dirty test rather than a tolerance.
///
/// Deliberately *not* stored in a `Document`: render space sits outside the
/// stored model (**D8**), so undo snapshots carry nothing new and survey
/// coordinates stay `MapConversion`'s business a level up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderOrigin(DVec3);

impl RenderOrigin {
    /// No offset at all — model space *is* render space.
    ///
    /// Correct for a document near the origin, and the right default for a test
    /// that is not about the offset.
    pub const ZERO: Self = Self(DVec3::ZERO);

    /// Spacing of the grid [`RenderOrigin::for_bounds`] snaps to, in metres.
    ///
    /// **Stability beats accuracy here.** Snapping coarsely means orbiting,
    /// panning and drawing never move the origin, so the mesh cache survives;
    /// tracking the scene centre exactly would invalidate every mesh on every
    /// edit and defeat the cache entirely. The residual is at most half the
    /// diagonal of one cell — ~887 m — where f32 still resolves ~0.05 mm, so the
    /// coarseness costs nothing measurable.
    pub const GRID: f64 = 1024.0;

    /// An offset of exactly `offset`.
    ///
    /// `None` if any component is non-finite: an offset is subtracted from every
    /// vertex in the document, so a `NaN` here blanks the whole frame with no
    /// error anywhere.
    pub fn new(offset: DVec3) -> Option<Self> {
        offset.is_finite().then_some(Self(offset))
    }

    /// The origin for a scene bounded by `min`..`max` in model space: the centre
    /// of those bounds, snapped to [`RenderOrigin::GRID`].
    ///
    /// `None` for non-finite bounds. `min` and `max` are not required to be
    /// ordered — the centre is their midpoint either way.
    pub fn for_bounds(min: DVec3, max: DVec3) -> Option<Self> {
        if !(min.is_finite() && max.is_finite()) {
            return None;
        }
        let centre = (min + max) * 0.5;
        Self::new((centre / Self::GRID).round() * Self::GRID)
    }

    /// The offset itself, for the camera-and-placement half of applying it
    /// (`renderer.rs`, `GATE`).
    pub const fn offset(self) -> DVec3 {
        self.0
    }

    /// Model space -> render space, still in f64. Narrowing happens where the
    /// vertex is written.
    pub fn to_render(self, point: DVec3) -> DVec3 {
        point - self.0
    }

    /// Render space -> model space. The inverse of [`RenderOrigin::to_render`],
    /// for a caller that has to widen a render-space point back — picking (`2.2`)
    /// being the one on the roadmap.
    pub fn to_model(self, point: DVec3) -> DVec3 {
        point + self.0
    }
}

/// Why a solid could not be tessellated.
///
/// Every variant names the face it happened on, except [`TessError::DeadHandle`]
/// which means the traversal itself broke. That is deliberate: a face that fails
/// to tessellate is invisible at render time, and "something is missing from the
/// model" is not a diagnosis anybody can act on.
///
/// This module does **not** validate: a solid that is closed, manifold and
/// consistently oriented is [`validate_solid`](crate::kernel::topo::validate_solid)'s
/// question, and tessellating an invalid solid produces whatever mesh its faces
/// describe rather than an error.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TessError {
    /// A handle reached during the walk does not resolve — the solid, one of its
    /// shells, or an entity below them.
    DeadHandle,
    /// A face's surface has no usable tangent frame, so there is no plane to
    /// triangulate in. Only reachable through a singular transform, since
    /// `Plane::new` refuses axes that do not span a plane.
    DegenerateSurface {
        /// The offending face.
        face: FaceId,
    },
    /// An edge is not a straight segment. Reserved rather than unsupported — see
    /// the module header.
    CurvedEdge {
        /// The face being tessellated.
        face: FaceId,
        /// The edge that carries the curve.
        edge: EdgeId,
    },
    /// The face's rings do not bound a triangulable region.
    Untriangulable {
        /// The offending face.
        face: FaceId,
        /// What `0.5a` reported. Hole indices count the face's inner loops in
        /// order.
        source: TriangulationError,
    },
    /// A coordinate did not survive narrowing to f32 — a vertex beyond ~3.4e38 m
    /// once the offset was applied. An `inf` in a vertex buffer blanks the draw
    /// with no error anywhere, so it fails here instead.
    Overflow {
        /// The offending face.
        face: FaceId,
    },
}

impl fmt::Display for TessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DeadHandle => f.write_str("a handle in the solid does not resolve"),
            Self::DegenerateSurface { face } => {
                write!(f, "face {face:?} has no usable tangent frame")
            }
            Self::CurvedEdge { face, edge } => write!(
                f,
                "edge {edge:?} of face {face:?} is not straight, and curved edges are not \
                 tessellated yet"
            ),
            Self::Untriangulable { face, source } => write!(f, "face {face:?}: {source}"),
            Self::Overflow { face } => {
                write!(f, "face {face:?} has a vertex too far out to narrow to f32")
            }
        }
    }
}

impl std::error::Error for TessError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Untriangulable { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// Tessellate `solid` into one mesh, in render space.
///
/// The mesh covers the outer shell and every void, in that order. Voids carry
/// inward-facing normals by the "normals point away from material" convention,
/// so a solid with a cavity yields a mesh whose signed volume is the material
/// volume — no special case here.
///
/// ```
/// # use aurora::geometry::MeshData;
/// # use aurora::kernel::ops::extrude::{extrude, Profile};
/// # use aurora::kernel::tess::{tessellate_solid, RenderOrigin};
/// # use aurora::kernel::tol::Tolerance;
/// # use aurora::kernel::topo::id::FeatureId;
/// # use aurora::kernel::topo::Topology;
/// # use glam::DVec3;
/// let square = [
///     DVec3::ZERO,
///     DVec3::new(4.0, 0.0, 0.0),
///     DVec3::new(4.0, 4.0, 0.0),
///     DVec3::new(0.0, 4.0, 0.0),
/// ];
/// let tol = Tolerance::default();
/// let mut topo = Topology::new();
/// let solid = extrude(
///     &mut topo,
///     &Profile::polygon(&square, &[]),
///     DVec3::Z * 3.0,
///     FeatureId::new(1),
///     &tol,
/// )
/// .expect("a closed square sweeps");
///
/// let mesh = tessellate_solid(&topo, solid, RenderOrigin::ZERO, &tol).expect("a box tessellates");
/// assert_eq!(mesh.triangle_count(), 12);
/// assert!((mesh.signed_volume() - 48.0).abs() < 1e-3);
/// ```
pub fn tessellate_solid(
    topo: &Topology,
    solid: SolidId,
    origin: RenderOrigin,
    tol: &Tolerance,
) -> Result<MeshData, TessError> {
    let shells: Vec<ShellId> = topo
        .solid(solid)
        .ok_or(TessError::DeadHandle)?
        .shells()
        .collect();
    let mut mesh = MeshData::new();
    for shell in shells {
        let faces = topo.shell(shell).ok_or(TessError::DeadHandle)?.faces();
        for &face in faces {
            append_face(&mut mesh, topo, face, origin, tol)?;
        }
    }
    Ok(mesh)
}

/// The model-space bounds of every vertex of `solid`, as `(min, max)`.
///
/// The input [`RenderOrigin::for_bounds`] wants, and it lives here rather than in
/// `renderer.rs` so that deriving the origin is host-testable: everything on the
/// render side is `wasm32`-gated. `None` if any handle in the solid is dead.
pub fn solid_bounds(topo: &Topology, solid: SolidId) -> Option<(DVec3, DVec3)> {
    let shells: Vec<ShellId> = topo.solid(solid)?.shells().collect();
    let mut bounds: Option<(DVec3, DVec3)> = None;
    for shell in shells {
        for vertex in topo.shell_vertices(shell)? {
            let point = topo.vertex(vertex)?.point();
            bounds = Some(match bounds {
                None => (point, point),
                Some((min, max)) => (min.min(point), max.max(point)),
            });
        }
    }
    bounds
}

/// Tessellated meshes, one per solid, keyed by handle.
///
/// Handles are scoped to the [`Topology`] that issued them — two topologies both
/// call their first solid `SolidId(0, 0)` — so **one cache belongs to one
/// document**, and passing a second topology to [`TessCache::mesh`] returns the
/// first one's mesh.
///
/// A mesh is *dirty* when it is simply absent, so there is no flag to keep in
/// step with the map. Two things make an entry dirty, and both are explicit:
///
/// - [`TessCache::set_origin`] with a different origin drops **everything**. That
///   rule is the whole reason a derived offset is safe: without it, the first
///   recompute after the origin moves mixes meshes built against two origins in
///   one frame, which looks like geometry displaced by a constant with no error
///   anywhere.
/// - [`TessCache::invalidate`] drops one solid, and the caller must call it when
///   that solid's topology changes. Nothing here can detect an edit —
///   [`Topology`] carries no revision stamp — so this cache trades that for
///   costing nothing to keep.
///
/// A failed tessellation is not cached: the error is returned and the next call
/// tries again.
#[derive(Clone, Debug)]
pub struct TessCache {
    origin: RenderOrigin,
    meshes: BTreeMap<SolidId, MeshData>,
}

impl TessCache {
    /// An empty cache whose meshes will be built against `origin`.
    pub const fn new(origin: RenderOrigin) -> Self {
        Self {
            origin,
            meshes: BTreeMap::new(),
        }
    }

    /// The origin every mesh in here was built against.
    pub const fn origin(&self) -> RenderOrigin {
        self.origin
    }

    /// Move the render origin, dropping every mesh built against the old one.
    ///
    /// Returns whether anything was dropped, which is the signal a renderer
    /// needs: the camera and placement offsets have to move with it (see the
    /// module header). Setting the same origin twice is free.
    pub fn set_origin(&mut self, origin: RenderOrigin) -> bool {
        if origin == self.origin {
            return false;
        }
        self.origin = origin;
        let had_meshes = !self.meshes.is_empty();
        self.meshes.clear();
        had_meshes
    }

    /// Forget `solid`'s mesh, because its topology changed.
    pub fn invalidate(&mut self, solid: SolidId) {
        self.meshes.remove(&solid);
    }

    /// Forget every mesh, keeping the origin.
    pub fn clear(&mut self) {
        self.meshes.clear();
    }

    /// Number of meshes held.
    pub fn len(&self) -> usize {
        self.meshes.len()
    }

    /// Whether nothing is cached.
    pub fn is_empty(&self) -> bool {
        self.meshes.is_empty()
    }

    /// Whether `solid` has a mesh that does not need rebuilding.
    pub fn is_cached(&self, solid: SolidId) -> bool {
        self.meshes.contains_key(&solid)
    }

    /// `solid`'s mesh, tessellating it against [`TessCache::origin`] if it is
    /// not already held.
    pub fn mesh(
        &mut self,
        topo: &Topology,
        solid: SolidId,
        tol: &Tolerance,
    ) -> Result<&MeshData, TessError> {
        if !self.meshes.contains_key(&solid) {
            let mesh = tessellate_solid(topo, solid, self.origin, tol)?;
            self.meshes.insert(solid, mesh);
        }
        self.meshes.get(&solid).ok_or(TessError::DeadHandle)
    }
}

/// An orthonormal 2D frame in a face's plane, oriented so that `e1 x e2` is the
/// face's **outward** normal.
///
/// That orientation is what makes `0.5a`'s counter-clockwise output
/// counter-clockwise *seen from outside*, which is the whole convention the mesh
/// depends on. Orthonormal rather than the surface's own `(u, v)`: a `Plane` may
/// be skew and unequally scaled, and its parameters are unbounded, so projecting
/// through them would hand the f32 triangulator distorted coordinates with large
/// magnitudes.
struct Frame {
    e1: DVec3,
    e2: DVec3,
}

impl Frame {
    /// The frame for `normal` (outward, not necessarily unit) using `tangent` as
    /// the reference direction for `e1`. `tangent` is projected into the plane
    /// and normalised, so any in-plane-ish direction will do.
    ///
    /// `None` when either input has no usable direction — the same fail-closed
    /// band as `tol.rs`'s `sin_angle_between` and `cplane.rs`'s `unit`. (Task
    /// `0.1a` unifies those two into one `tol.rs` helper; this is a third site
    /// for it, recorded in the `0.5b` session log.)
    fn new(normal: DVec3, tangent: DVec3, tol: &Tolerance) -> Option<Self> {
        if !(normal.is_finite() && tangent.is_finite()) {
            return None;
        }
        let normal_len = normal.length();
        if tol.near_zero(normal_len) {
            return None;
        }
        let unit_normal = normal / normal_len;
        let in_plane = tangent - unit_normal * unit_normal.dot(tangent);
        let in_plane_len = in_plane.length();
        if tol.near_zero(in_plane_len) {
            return None;
        }
        let e1 = in_plane / in_plane_len;
        Some(Self {
            e1,
            e2: unit_normal.cross(e1),
        })
    }

    /// `point`'s coordinates in this frame, measured from `reference`.
    ///
    /// Narrowed to f32 here and nowhere else: these are *face-local* metres, so
    /// their magnitude is the face's own extent rather than a site coordinate,
    /// and the triangulator's f32 arithmetic is working on small numbers however
    /// far out the model sits.
    fn project(&self, point: DVec3, reference: DVec3) -> Vec2 {
        let offset = point - reference;
        Vec2::new(offset.dot(self.e1) as f32, offset.dot(self.e2) as f32)
    }
}

/// Tessellate one face and append it to `mesh`.
///
/// Nothing is appended unless everything succeeds, so a failed solid does not
/// leave a half-built face behind for a caller that ignores the error.
fn append_face(
    mesh: &mut MeshData,
    topo: &Topology,
    face_id: FaceId,
    origin: RenderOrigin,
    tol: &Tolerance,
) -> Result<(), TessError> {
    let face = topo.face(face_id).ok_or(TessError::DeadHandle)?;
    // The face's outward normal, which is the surface's times its sense -- not
    // the surface's. A reversed face sharing one surface with its neighbour is
    // exactly the case that makes this distinction load-bearing.
    let normal = face.normal(0.0, 0.0);
    let frame = Frame::new(normal, face.surface().uder(0.0, 0.0), tol)
        .ok_or(TessError::DegenerateSurface { face: face_id })?;

    let outer = ring_points(topo, face.outer(), face_id, origin)?;
    let reference = *outer.first().ok_or(TessError::Untriangulable {
        face: face_id,
        source: TriangulationError::DegenerateOuter,
    })?;
    let outer_2d: Vec<Vec2> = outer.iter().map(|&p| frame.project(p, reference)).collect();

    let mut holes: Vec<Vec<DVec3>> = Vec::with_capacity(face.inners().len());
    let mut holes_2d: Vec<Vec<Vec2>> = Vec::with_capacity(face.inners().len());
    for &inner in face.inners() {
        let ring = ring_points(topo, inner, face_id, origin)?;
        holes_2d.push(ring.iter().map(|&p| frame.project(p, reference)).collect());
        holes.push(ring);
    }

    let triangles = triangulate_with_holes(&outer_2d, &holes_2d).map_err(|source| {
        TessError::Untriangulable {
            face: face_id,
            source,
        }
    })?;

    // Indices returned by `0.5a` address the concatenation of outer and holes in
    // order, so the 3D vertices are pushed in exactly that order.
    let normal_f32 = (normal / normal.length()).as_vec3();
    let base = mesh.vertices.len() as u32;
    let mut vertices = Vec::with_capacity(outer.len() + holes.iter().map(Vec::len).sum::<usize>());
    for point in outer.iter().chain(holes.iter().flatten()) {
        let position = point.as_vec3();
        if !position.is_finite() {
            return Err(TessError::Overflow { face: face_id });
        }
        vertices.push(MeshVertex::new(position, normal_f32, VERTEX_COLOR));
    }

    mesh.vertices.extend(vertices);
    for [a, b, c] in triangles {
        mesh.push_indices(base + a, base + b, base + c);
    }
    Ok(())
}

/// One loop's corner points, in traversal order and in render space.
///
/// Rejects a non-line edge rather than taking its chord — see the module header.
fn ring_points(
    topo: &Topology,
    loop_id: LoopId,
    face: FaceId,
    origin: RenderOrigin,
) -> Result<Vec<DVec3>, TessError> {
    for edge_use in topo.edge_loop(loop_id).ok_or(TessError::DeadHandle)?.uses() {
        let edge = edge_use.edge();
        let curve = topo.edge(edge).ok_or(TessError::DeadHandle)?.curve();
        if !matches!(curve, Curve::Line(_)) {
            return Err(TessError::CurvedEdge { face, edge });
        }
    }
    let polygon = topo.loop_polygon(loop_id).ok_or(TessError::DeadHandle)?;
    Ok(polygon.into_iter().map(|p| origin.to_render(p)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::geom::{Arc, Line3, Plane};
    use crate::kernel::geotrait::Transformed;
    use crate::kernel::ops::extrude::{extrude, Profile};
    use crate::kernel::topo::entity::{EdgeUse, Orientation};
    use crate::kernel::topo::id::{FeatureId, NameRole, PersistentName};
    use crate::kernel::topo::validate::EntityRef;
    use crate::kernel::topo::{test_shapes, validate_solid, Surface};
    use glam::{DAffine3, DVec2, Vec3};

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    /// A prism over `outline` with `holes`, built by the real extrusion (`0.4b`)
    /// rather than a hand-assembled shell, and asserted valid first so a failing
    /// tessellation test cannot be blamed on its fixture.
    fn prism(outline: &[DVec3], holes: &[&[DVec3]], sweep: DVec3) -> (Topology, SolidId) {
        let mut topo = Topology::new();
        let solid = extrude(
            &mut topo,
            &Profile::polygon(outline, holes),
            sweep,
            FeatureId::new(1),
            &tol(),
        )
        .expect("the fixture profile extrudes");
        assert!(
            validate_solid(&topo, solid, &tol()).is_empty(),
            "the fixture itself is not a valid solid"
        );
        (topo, solid)
    }

    fn rectangle(width: f64, depth: f64, z: f64) -> Vec<DVec3> {
        vec![
            DVec3::new(0.0, 0.0, z),
            DVec3::new(width, 0.0, z),
            DVec3::new(width, depth, z),
            DVec3::new(0.0, depth, z),
        ]
    }

    fn box_prism() -> (Topology, SolidId) {
        prism(&rectangle(2.0, 3.0, 0.0), &[], DVec3::Z * 4.0)
    }

    fn mesh_of(topo: &Topology, solid: SolidId, origin: RenderOrigin) -> MeshData {
        tessellate_solid(topo, solid, origin, &tol()).expect("the fixture tessellates")
    }

    fn triangles(mesh: &MeshData) -> Vec<[Vec3; 3]> {
        mesh.indices
            .chunks_exact(3)
            .map(|tri| [0, 1, 2].map(|k| Vec3::from_array(mesh.vertices[tri[k] as usize].position)))
            .collect()
    }

    // -- the mesh a solid becomes -------------------------------------------

    /// The headline invariant: the divergence theorem over the tessellation must
    /// return the volume the topology reports. It is the one assertion that
    /// cannot pass unless the faces are all present, all wound outward and all
    /// placed correctly.
    #[test]
    fn a_tessellated_solid_encloses_the_volume_its_topology_does() {
        let cases: Vec<(Topology, SolidId, f64)> = vec![
            {
                let (topo, solid) = box_prism();
                (topo, solid, 24.0)
            },
            {
                // Concave: an L-plan mass needs a real triangulation, not a fan.
                let l_plan = [
                    DVec3::ZERO,
                    DVec3::new(6.0, 0.0, 0.0),
                    DVec3::new(6.0, 2.0, 0.0),
                    DVec3::new(2.0, 2.0, 0.0),
                    DVec3::new(2.0, 5.0, 0.0),
                    DVec3::new(0.0, 5.0, 0.0),
                ];
                let (topo, solid) = prism(&l_plan, &[], DVec3::Z * 3.0);
                (topo, solid, (6.0 * 2.0 + 2.0 * 3.0) * 3.0)
            },
            {
                // Genus 1: the caps are annular, so this is the case that fails
                // if inner loops are dropped or triangulated as boundaries.
                let outer = rectangle(4.0, 4.0, 0.0);
                let hole = [
                    DVec3::new(1.0, 1.0, 0.0),
                    DVec3::new(3.0, 1.0, 0.0),
                    DVec3::new(3.0, 3.0, 0.0),
                    DVec3::new(1.0, 3.0, 0.0),
                ];
                let (topo, solid) = prism(&outer, &[&hole], DVec3::Z * 2.0);
                (topo, solid, (16.0 - 4.0) * 2.0)
            },
            {
                // Oblique sweep: every wall is a tilted plane, so the frame has
                // to come from each face's own surface.
                let (topo, solid) =
                    prism(&rectangle(3.0, 3.0, 0.0), &[], DVec3::new(1.0, 0.5, 2.0));
                (topo, solid, 9.0 * 2.0)
            },
            {
                // A void: its faces are inverted, so the mesh volume is the
                // material volume without any special case here.
                let (topo, solid) = test_shapes::box_with_void();
                (topo, solid, 7.0)
            },
        ];

        for (topo, solid, expected) in cases {
            let mesh = mesh_of(&topo, solid, RenderOrigin::ZERO);
            let topological = topo.solid_volume(solid).expect("live solid");
            assert!(
                (topological - expected).abs() < 1e-9,
                "fixture measures {topological}, expected {expected}"
            );
            let volume = f64::from(mesh.signed_volume());
            assert!(
                (volume - expected).abs() < 1e-4,
                "mesh encloses {volume}, topology says {expected}"
            );
        }
    }

    /// Winding, stated as the property a renderer actually depends on: every
    /// triangle's geometric normal agrees with the vertex normals it carries, and
    /// those normals are the face's outward ones. A face tessellated with the
    /// *surface* normal instead of the face's would fail this on every reversed
    /// face while still enclosing the right volume by absolute value.
    #[test]
    fn every_triangle_winds_counter_clockwise_about_its_own_outward_normal() {
        for (topo, solid) in [box_prism(), test_shapes::box_with_void()] {
            let mesh = mesh_of(&topo, solid, RenderOrigin::ZERO);
            assert!(!mesh.is_empty());
            for [a, b, c] in triangles(&mesh) {
                assert!(
                    (b - a).cross(c - a).length() > 1e-6,
                    "degenerate triangle emitted"
                );
            }
            for tri in mesh.indices.chunks_exact(3) {
                let point = |i: u32| Vec3::from_array(mesh.vertices[i as usize].position);
                let normal = |i: u32| Vec3::from_array(mesh.vertices[i as usize].normal);
                let (a, b, c) = (point(tri[0]), point(tri[1]), point(tri[2]));
                let geometric = (b - a).cross(c - a).normalize();
                for &i in tri {
                    let stored = normal(i);
                    assert!((stored.length() - 1.0).abs() < 1e-5);
                    assert!(
                        geometric.dot(stored) > 0.9,
                        "triangle wound against its normal: {geometric} vs {stored}"
                    );
                }
            }
        }
    }

    /// Flat shading, which is not a preference: `MeshData::edges` returns nothing
    /// at all for a welded mesh, so a wireframe exists only because each face
    /// owns its corners. A box must therefore give 24 index edges over 12
    /// distinct positions.
    #[test]
    fn faces_own_their_vertices_so_the_wireframe_survives() {
        let (topo, solid) = box_prism();
        let mesh = mesh_of(&topo, solid, RenderOrigin::ZERO);
        assert_eq!(mesh.vertices.len(), 24, "6 faces x 4 corners, unshared");
        assert_eq!(mesh.triangle_count(), 12);

        let mut positions: Vec<[u32; 3]> = mesh
            .edges()
            .iter()
            .flat_map(|&[a, b]| {
                [a, b].map(|i| mesh.vertices[i as usize].position.map(f32::to_bits))
            })
            .collect();
        assert_eq!(mesh.edges().len(), 24, "12 cuboid edges, each seen twice");
        positions.sort_unstable();
        positions.dedup();
        assert_eq!(positions.len(), 8, "a cuboid has eight distinct corners");
    }

    /// White is the identity in `mesh.wgsl`'s `in.color * object.color.rgb`, so
    /// tessellation must not tint anything: the material belongs to the object.
    #[test]
    fn vertex_colour_leaves_the_object_colour_in_charge() {
        let (topo, solid) = box_prism();
        let mesh = mesh_of(&topo, solid, RenderOrigin::ZERO);
        assert!(mesh.vertices.iter().all(|v| v.color == [1.0, 1.0, 1.0]));
    }

    /// The GPU uploads these buffers byte for byte, and `0.8`'s overlay buffer
    /// is rebuilt from `edges()` every frame. Two runs must agree exactly, or a
    /// cached mesh and a fresh one would differ for no visible reason.
    #[test]
    fn tessellation_is_deterministic() {
        let (topo, solid) = box_prism();
        let origin = RenderOrigin::new(DVec3::new(3.0, -7.0, 1.0)).expect("finite");
        assert_eq!(mesh_of(&topo, solid, origin), mesh_of(&topo, solid, origin));
    }

    // -- the face frame ------------------------------------------------------

    /// Tested directly, because `Surface::Plane` cannot reach either guard: a
    /// plane's axes are in its own plane and independent by construction. Both
    /// survived mutation until this test existed, and the answer is a test rather
    /// than deleting them — the first surface whose tangent is *not* perpendicular
    /// to its normal is a cylinder, which Phase 6 brings.
    #[test]
    fn a_frame_is_orthonormal_right_handed_and_fails_closed() {
        let t = tol();
        // Neither unit length, and the tangent leans out of the plane.
        let normal = DVec3::new(0.0, 0.0, 3.0);
        let frame = Frame::new(normal, DVec3::new(2.0, 0.0, 5.0), &t).expect("independent");

        assert_eq!(
            frame.e1,
            DVec3::X,
            "the out-of-plane part must be projected out"
        );
        assert!((frame.e2.length() - 1.0).abs() < 1e-12);
        assert!(t.near_zero(frame.e1.dot(frame.e2)));
        assert!(t.near_zero(frame.e1.dot(normal.normalize())));
        // `e1 x e2` is the outward normal, which is what makes `0.5a`'s
        // counter-clockwise output counter-clockwise *seen from outside*.
        assert!(t.same_dir(frame.e1.cross(frame.e2), normal));

        assert!(Frame::new(DVec3::ZERO, DVec3::X, &t).is_none());
        assert!(Frame::new(DVec3::Z, DVec3::ZERO, &t).is_none());
        assert!(
            Frame::new(DVec3::Z, DVec3::Z * 4.0, &t).is_none(),
            "a tangent along the normal leaves no in-plane direction"
        );
        assert!(Frame::new(DVec3::new(f64::NAN, 0.0, 0.0), DVec3::X, &t).is_none());
        assert!(Frame::new(DVec3::Z, DVec3::new(f64::INFINITY, 0.0, 0.0), &t).is_none());
    }

    /// The projection is an isometry of the plane measured from the reference
    /// corner — and it **discards** the out-of-plane component, which is exactly
    /// why the narrowing has to check its own result rather than trusting `0.5a`
    /// to notice an absurd coordinate.
    #[test]
    fn projection_is_face_local_and_blind_to_the_out_of_plane_component() {
        let frame = Frame::new(DVec3::Z, DVec3::X, &tol()).expect("independent");
        let reference = DVec3::new(1.0e4, -1.0e4, 7.0);

        assert_eq!(frame.project(reference, reference), Vec2::ZERO);
        assert_eq!(
            frame.project(reference + DVec3::new(3.0, 4.0, 0.0), reference),
            Vec2::new(3.0, 4.0)
        );
        assert_eq!(
            frame.project(reference + DVec3::new(3.0, 4.0, 1.0e9), reference),
            Vec2::new(3.0, 4.0),
            "height above the plane must not enter the triangulation"
        );
    }

    // -- the render origin ---------------------------------------------------

    /// The offset is an *argument*, which is what makes this testable at all: a
    /// deliberately absurd one must move every vertex by exactly that vector.
    /// The values are exact binary fractions, so "exactly" is meant literally
    /// even after narrowing.
    #[test]
    fn the_render_origin_translates_every_vertex_by_exactly_its_offset() {
        let (topo, solid) = box_prism();
        let offset = DVec3::new(-1024.0, 2048.0, 0.5);
        let origin = RenderOrigin::new(offset).expect("finite");

        let plain = mesh_of(&topo, solid, RenderOrigin::ZERO);
        let shifted = mesh_of(&topo, solid, origin);
        assert_eq!(plain.vertices.len(), shifted.vertices.len());
        assert_eq!(plain.indices, shifted.indices, "topology must not change");

        for (before, after) in plain.vertices.iter().zip(&shifted.vertices) {
            let expected = Vec3::from_array(before.position) - offset.as_vec3();
            assert_eq!(Vec3::from_array(after.position), expected);
            assert_eq!(before.normal, after.normal, "a translation cannot tilt");
        }
        assert_eq!(origin.offset(), offset);
        assert_eq!(origin.to_model(origin.to_render(DVec3::X)), DVec3::X);
        assert_eq!(RenderOrigin::ZERO.to_render(DVec3::X), DVec3::X);
    }

    /// Invariant 3, measured: at the model bound the offset must buy back the
    /// precision f32 loses. The second assertion is the one that keeps this test
    /// from being vacuous — without the offset the same coordinate is an order of
    /// magnitude worse.
    #[test]
    fn a_solid_at_the_model_bound_round_trips_sub_millimetre() {
        // Deliberately *not* round numbers. 1e4 + 3.0 is an exact f32, so a
        // fixture on integer metres round-trips perfectly with or without an
        // offset and would make the comparison below vacuous -- which is how
        // this test first failed.
        let far = DVec3::new(12345.6789, -9876.54321, 1234.5678);
        let footprint: Vec<DVec3> = rectangle(3.3, 5.7, 0.0)
            .into_iter()
            .map(|p| p + far)
            .collect();
        let (topo, solid) = prism(&footprint, &[], DVec3::Z * 2.45);

        let (min, max) = solid_bounds(&topo, solid).expect("live solid");
        let origin = RenderOrigin::for_bounds(min, max).expect("finite bounds");
        let mesh = mesh_of(&topo, solid, origin);

        let mut worst = 0.0f64;
        for vertex in &mesh.vertices {
            let recovered = origin.to_model(DVec3::from_array(vertex.position.map(f64::from)));
            // Every vertex of a prism over this footprint is a corner of it.
            let nearest = corner_distance(&topo, solid, recovered);
            worst = worst.max(nearest);
        }
        assert!(worst < 1.0e-4, "the offset left {worst} m of error");

        // Without it, the same coordinates lose more than a millimetre.
        let naked = mesh_of(&topo, solid, RenderOrigin::ZERO);
        let mut worst_naked = 0.0f64;
        for vertex in &naked.vertices {
            let recovered = DVec3::from_array(vertex.position.map(f64::from));
            worst_naked = worst_naked.max(corner_distance(&topo, solid, recovered));
        }
        assert!(
            worst_naked > 1.0e-4,
            "f32 at 1e4 m lost only {worst_naked} m, so this test proves nothing"
        );
    }

    /// Distance from `point` to the nearest model-space vertex of `solid`.
    fn corner_distance(topo: &Topology, solid: SolidId, point: DVec3) -> f64 {
        let shells: Vec<ShellId> = topo.solid(solid).expect("live").shells().collect();
        shells
            .iter()
            .flat_map(|&shell| topo.shell_vertices(shell).expect("live"))
            .map(|v| topo.vertex(v).expect("live").point().distance(point))
            .fold(f64::INFINITY, f64::min)
    }

    /// Snapping is what makes a derived origin cache-friendly: it must land on
    /// the grid, stay within half a cell of the scene centre, and *not* move when
    /// the scene grows by a few metres.
    #[test]
    fn the_derived_origin_snaps_to_a_coarse_grid_and_holds_still() {
        let min = DVec3::new(9.0e3, -1.1e4, 0.0);
        let max = DVec3::new(1.1e4, -9.0e3, 40.0);
        let origin = RenderOrigin::for_bounds(min, max).expect("finite");

        let offset = origin.offset();
        for axis in [offset.x, offset.y, offset.z] {
            let cells = axis / RenderOrigin::GRID;
            assert_eq!(cells, cells.round(), "{axis} is not on the grid");
        }
        let centre = (min + max) * 0.5;
        assert!(
            (centre - offset).abs().max_element() <= RenderOrigin::GRID * 0.5,
            "snapped {offset} is more than half a cell from {centre}"
        );

        // A metre of drawing must not invalidate every mesh in the document.
        let nudged = RenderOrigin::for_bounds(min - DVec3::splat(1.0), max + DVec3::splat(2.0))
            .expect("finite");
        assert_eq!(nudged, origin);

        // A scene near the origin needs no offset at all.
        assert_eq!(
            RenderOrigin::for_bounds(DVec3::ZERO, DVec3::splat(10.0)).expect("finite"),
            RenderOrigin::ZERO
        );
    }

    /// An offset is subtracted from every vertex in the document, so a non-finite
    /// one would blank the frame with no error anywhere. Fail closed, as `geom/`
    /// does.
    #[test]
    fn a_non_finite_origin_is_refused() {
        assert!(RenderOrigin::new(DVec3::new(f64::NAN, 0.0, 0.0)).is_none());
        assert!(RenderOrigin::new(DVec3::new(0.0, f64::INFINITY, 0.0)).is_none());
        assert!(RenderOrigin::for_bounds(DVec3::ZERO, DVec3::splat(f64::NAN)).is_none());
        assert!(RenderOrigin::for_bounds(DVec3::splat(f64::MAX), DVec3::splat(f64::MAX)).is_none());
        assert!(RenderOrigin::new(DVec3::ZERO).is_some());
    }

    #[test]
    fn solid_bounds_cover_every_vertex_and_refuse_a_dead_solid() {
        let (mut topo, solid) = box_prism();
        let (min, max) = solid_bounds(&topo, solid).expect("live solid");
        assert_eq!(min, DVec3::ZERO);
        assert_eq!(max, DVec3::new(2.0, 3.0, 4.0));

        topo.remove_for_test(EntityRef::Solid(solid));
        assert!(solid_bounds(&topo, solid).is_none());
    }

    // -- the cache -----------------------------------------------------------

    /// The rule the whole derived-offset design rests on: moving the origin
    /// drops every mesh built against the old one. Without it, the first
    /// recompute after a shift mixes two origins in one frame — geometry
    /// displaced by a constant, with no error anywhere.
    #[test]
    fn moving_the_origin_invalidates_every_cached_mesh() {
        let (topo, solid) = box_prism();
        let mut cache = TessCache::new(RenderOrigin::ZERO);
        assert!(cache.is_empty() && !cache.is_cached(solid));

        let first = cache
            .mesh(&topo, solid, &tol())
            .expect("tessellates")
            .clone();
        assert_eq!(cache.len(), 1);
        assert!(cache.is_cached(solid));
        // A second call must be the same mesh, not a re-tessellation that
        // happens to agree.
        assert_eq!(cache.mesh(&topo, solid, &tol()).expect("cached"), &first);

        assert!(!cache.set_origin(RenderOrigin::ZERO), "same origin is free");
        assert!(cache.is_cached(solid));

        let moved = RenderOrigin::new(DVec3::new(1024.0, 0.0, 0.0)).expect("finite");
        assert!(cache.set_origin(moved), "a moved origin drops meshes");
        assert!(
            cache.is_empty(),
            "a mesh built against the old origin survived"
        );
        assert_eq!(cache.origin(), moved);

        let rebuilt = cache.mesh(&topo, solid, &tol()).expect("tessellates");
        assert_eq!(rebuilt, &mesh_of(&topo, solid, moved));
        assert_ne!(rebuilt, &first);
    }

    /// Two solids of **one** topology: handles are scoped to the topology that
    /// issued them, so two `Topology`s hand out the same `SolidId` for their
    /// first solid and would collide in one cache. That is a property of the
    /// cache's key, and this test exists in this shape because the first draft
    /// used two topologies and silently held one entry.
    #[test]
    fn invalidating_one_solid_leaves_the_others_alone() {
        let mut topo = Topology::new();
        let mut add = |outline: &[DVec3], feature: u32| {
            extrude(
                &mut topo,
                &Profile::polygon(outline, &[]),
                DVec3::Z,
                FeatureId::new(feature),
                &tol(),
            )
            .expect("the fixture profile extrudes")
        };
        let a = add(&rectangle(2.0, 3.0, 0.0), 1);
        let b = add(&rectangle(1.0, 1.0, 8.0), 2);
        assert_ne!(a, b, "one topology must issue distinct handles");

        let mut cache = TessCache::new(RenderOrigin::ZERO);
        cache.mesh(&topo, a, &tol()).expect("tessellates");
        cache.mesh(&topo, b, &tol()).expect("tessellates");
        assert_eq!(cache.len(), 2);

        cache.invalidate(a);
        assert!(!cache.is_cached(a) && cache.is_cached(b));
        cache.clear();
        assert!(cache.is_empty());
        assert_eq!(cache.origin(), RenderOrigin::ZERO, "clear keeps the origin");
    }

    /// A failure must not be remembered as an empty mesh: the next frame has to
    /// try again, or a transient modelling error would leave a solid invisible
    /// for the rest of the session.
    #[test]
    fn a_failed_tessellation_is_not_cached() {
        let (topo, solid) = arc_edged_solid();
        let mut cache = TessCache::new(RenderOrigin::ZERO);
        assert!(cache.mesh(&topo, solid, &tol()).is_err());
        assert!(cache.is_empty());
    }

    // -- what it refuses -----------------------------------------------------

    /// A one-face "solid" over `corners`, joined by `curves` (`curves[j]` runs
    /// from `corners[j]` to the next, wrapping), lying on `surface`.
    ///
    /// Not a valid solid and not meant to be — an open shell of one face. The
    /// builders check only that handles resolve, which is all a fixture for a
    /// *rejection* needs, and hand-building is the only way to reach these cases:
    /// `extrude` refuses arc profiles and `Plane::new` refuses degenerate axes.
    fn single_face_solid(
        corners: &[DVec3],
        curves: Vec<Curve>,
        surface: Surface,
    ) -> (Topology, SolidId, FaceId) {
        let mut topo = Topology::new();
        let name = PersistentName::new(FeatureId::new(1), NameRole::Body);
        let vertices: Vec<_> = corners.iter().map(|&p| topo.add_vertex(p, name)).collect();
        let uses: Vec<EdgeUse> = curves
            .into_iter()
            .enumerate()
            .map(|(j, curve)| {
                let k = (j + 1) % corners.len();
                EdgeUse::new(
                    topo.add_edge(vertices[j], vertices[k], curve, name)
                        .expect("live vertices"),
                    Orientation::Forward,
                )
            })
            .collect();
        let boundary = topo.add_loop(uses).expect("live edges");
        let face = topo
            .add_face(surface, Orientation::Forward, boundary, vec![], name)
            .expect("live loop");
        let shell = topo.add_shell(vec![face]).expect("live face");
        let solid = topo.add_solid(shell, vec![], name).expect("live shell");
        (topo, solid, face)
    }

    /// Straight segments joining `corners`, closed from the last back to the
    /// first.
    fn line_ring(corners: &[DVec3]) -> Vec<Curve> {
        (0..corners.len())
            .map(|j| Curve::Line(Line3::new(corners[j], corners[(j + 1) % corners.len()])))
            .collect()
    }

    fn xy_plane() -> Surface {
        Surface::Plane(Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol()).expect("valid"))
    }

    /// A triangular face whose first edge is an arc bulging out of the chord.
    fn arc_edged_solid() -> (Topology, SolidId) {
        let corners = [
            DVec3::ZERO,
            DVec3::new(2.0, 0.0, 0.0),
            DVec3::new(2.0, 2.0, 0.0),
        ];
        let arc =
            Arc::from_three_points(corners[0], DVec3::new(1.0, -0.4, 0.0), corners[1], &tol())
                .expect("three non-collinear points");
        let mut curves = line_ring(&corners);
        curves[0] = Curve::Arc(arc);
        let (topo, solid, _) = single_face_solid(&corners, curves, xy_plane());
        (topo, solid)
    }

    /// Chording an arc would draw a straight line where the model has a curve,
    /// silently. `0.4b` refuses an arc in an extrusion profile for the same
    /// reason; refusing is what keeps the meaning of an accepted input fixed
    /// (**D12**).
    #[test]
    fn a_curved_edge_is_refused_rather_than_chorded() {
        let (topo, solid) = arc_edged_solid();
        let error = tessellate_solid(&topo, solid, RenderOrigin::ZERO, &tol())
            .expect_err("an arc edge must not chord silently");
        assert!(matches!(error, TessError::CurvedEdge { .. }), "{error}");
    }

    /// Only reachable through a singular transform, since `Plane::new` refuses
    /// axes that do not span a plane — but a `NaN` frame would otherwise reach
    /// the vertex buffer as a `NaN` normal, which blanks the lighting.
    #[test]
    fn a_face_with_no_usable_frame_is_refused() {
        let corners = [DVec3::ZERO, DVec3::X, DVec3::Y];
        let collapsed = Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol())
            .expect("valid")
            .transformed(DAffine3::from_scale(DVec3::new(1.0, 0.0, 1.0)));
        assert!(collapsed.is_degenerate(&tol()));
        let (topo, solid, face) =
            single_face_solid(&corners, line_ring(&corners), Surface::Plane(collapsed));

        assert_eq!(
            tessellate_solid(&topo, solid, RenderOrigin::ZERO, &tol()),
            Err(TessError::DegenerateSurface { face })
        );
    }

    /// A face whose rings do not bound a region must name the face. The fixture
    /// is a prism whose "hole" ring sits outside its boundary — which
    /// `test_shapes` builds without complaint, and which `0.4d` is filed to
    /// reject one level up.
    #[test]
    fn an_untriangulable_face_names_itself_and_says_why() {
        let outer = test_shapes::rectangle(DVec2::ZERO, DVec2::splat(4.0));
        let escaped = test_shapes::hole(DVec2::splat(10.0), DVec2::splat(12.0));
        let (topo, solid) = test_shapes::prism(&outer, &[&escaped], 2.0);

        let error = tessellate_solid(&topo, solid, RenderOrigin::ZERO, &tol())
            .expect_err("a hole outside its boundary bounds nothing");
        let TessError::Untriangulable { face, source } = error else {
            panic!("expected a triangulation failure, got {error}");
        };
        assert_eq!(source, TriangulationError::HoleNotInside(0));
        assert!(topo.face(face).is_some(), "the reported face must resolve");
        assert!(format!("{error}").contains("hole 0"), "{error}");
    }

    /// The traversal fails closed at every level rather than emitting a mesh
    /// with a face missing — which is the failure mode a renderer cannot see.
    #[test]
    fn a_dead_handle_anywhere_in_the_walk_is_refused() {
        let empty = Topology::new();
        let (topo, solid) = box_prism();
        assert_eq!(
            tessellate_solid(&empty, solid, RenderOrigin::ZERO, &tol()),
            Err(TessError::DeadHandle),
            "a handle from another topology must not resolve"
        );

        let shell = topo.solid(solid).expect("live").outer();
        let face = topo.shell(shell).expect("live").faces()[0];
        let boundary = topo.face(face).expect("live").outer();
        let edge = topo.edge_loop(boundary).expect("live").uses()[0].edge();
        let vertex = topo.edge(edge).expect("live").start();

        for target in [
            EntityRef::Solid(solid),
            EntityRef::Shell(shell),
            EntityRef::Face(face),
            EntityRef::Loop(boundary),
            EntityRef::Edge(edge),
            EntityRef::Vertex(vertex),
        ] {
            let mut broken = topo.clone();
            broken.remove_for_test(target);
            assert_eq!(
                tessellate_solid(&broken, solid, RenderOrigin::ZERO, &tol()),
                Err(TessError::DeadHandle),
                "a dead {target} tessellated anyway"
            );
        }
    }

    /// An `inf` in a vertex buffer draws nothing and reports nothing, so the
    /// narrowing checks its own result.
    ///
    /// The offset here is **perpendicular** to the face, and that is the whole
    /// point: the projection into the face's plane discards the out-of-plane
    /// component, so `0.5a` sees a perfectly ordinary little triangle and cannot
    /// raise a thing. Shifting *within* the plane instead is caught one level
    /// earlier — as `DegenerateOuter`, because at 1e39 m an f64 difference of two
    /// metres is exactly zero — which is why this check cannot be left to the
    /// triangulator.
    #[test]
    fn a_coordinate_that_cannot_narrow_is_refused() {
        let corners = [DVec3::ZERO, DVec3::X, DVec3::Y];
        let (topo, solid, face) = single_face_solid(&corners, line_ring(&corners), xy_plane());

        let out_of_plane = RenderOrigin::new(DVec3::new(0.0, 0.0, -1.0e39)).expect("finite in f64");
        assert_eq!(
            tessellate_solid(&topo, solid, out_of_plane, &tol()),
            Err(TessError::Overflow { face })
        );

        let in_plane = RenderOrigin::new(DVec3::new(-1.0e39, 0.0, 0.0)).expect("finite in f64");
        assert_eq!(
            tessellate_solid(&topo, solid, in_plane, &tol()),
            Err(TessError::Untriangulable {
                face,
                source: TriangulationError::DegenerateOuter,
            })
        );
    }

    /// Errors are read by a person, so each one has to say which face and what
    /// happened; `source` chains to `0.5a`'s error for the one that wraps it.
    #[test]
    fn every_error_names_its_face() {
        use std::error::Error;

        let face = test_shapes::prism(&test_shapes::rectangle(DVec2::ZERO, DVec2::ONE), &[], 1.0);
        let face_id = topo_first_face(&face.0, face.1);
        let variants = [
            TessError::DeadHandle,
            TessError::DegenerateSurface { face: face_id },
            TessError::CurvedEdge {
                face: face_id,
                edge: topo_first_edge(&face.0, face.1),
            },
            TessError::Untriangulable {
                face: face_id,
                source: TriangulationError::NotSimple,
            },
            TessError::Overflow { face: face_id },
        ];
        for error in variants {
            let text = format!("{error}");
            assert!(!text.is_empty());
            assert_eq!(
                error.source().is_some(),
                matches!(error, TessError::Untriangulable { .. }),
                "{text}"
            );
        }
    }

    fn topo_first_face(topo: &Topology, solid: SolidId) -> FaceId {
        let shell = topo.solid(solid).expect("live").outer();
        topo.shell(shell).expect("live").faces()[0]
    }

    fn topo_first_edge(topo: &Topology, solid: SolidId) -> EdgeId {
        let face = topo_first_face(topo, solid);
        let boundary = topo.face(face).expect("live").outer();
        topo.edge_loop(boundary).expect("live").uses()[0].edge()
    }
}
