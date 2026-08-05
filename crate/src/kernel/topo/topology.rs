//! The six arenas, the builders that fill them, and the traversals everything
//! downstream needs. Task `0.4`.
//!
//! [`Topology`] owns every entity; a [`SolidId`] is a *handle into* it, not a
//! self-contained object. That is forced by invariant 7 — entities reference
//! each other by generational id, so something has to own the arenas — and it is
//! what lets a whole document's topology clone in six allocations for `1.2`'s
//! undo ring.
//!
//! **The builders check references and nothing else.** `add_edge` refuses a
//! vertex handle that does not resolve, because that is a caller bug detectable
//! in O(1) and returning a handle to a broken edge only moves the failure
//! somewhere less informative. Everything that needs geometry, adjacency or a
//! traversal — closure, manifoldness, orientation, names — is
//! [`validate`](super::validate)'s, because a half-built solid violates all of
//! them by construction and the builders must not reject it.

use super::carrier::Surface;
use super::entity::{Edge, EdgeUse, Face, Loop, Orientation, Shell, Solid, Vertex};
use super::handle::{EdgeId, FaceId, LoopId, ShellId, SolidId, VertexId};
use super::id::PersistentName;
use super::store::Arena;
use glam::DVec3;
use std::collections::{BTreeMap, BTreeSet};

/// One face's use of an edge, with the direction that face's loop actually
/// walks it in space — the use's own sense composed with the face's.
///
/// Composed rather than raw because every caller wants the composed answer: a
/// reversed face flips the traversal of every loop it bounds, so the raw sense
/// says nothing about direction on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FaceUse {
    face: FaceId,
    orientation: Orientation,
}

impl FaceUse {
    /// The face using the edge.
    pub const fn face(self) -> FaceId {
        self.face
    }

    /// The direction that face walks the edge in space.
    pub const fn orientation(self) -> Orientation {
        self.orientation
    }
}

/// Which faces use each edge of a shell. Built by
/// [`Topology::edge_adjacency`].
///
/// A `BTreeMap` rather than a `HashMap`: validation reports defects in the order
/// it finds them, and a hash order would make the same broken solid produce
/// diagnostics in a different order on every run.
pub type EdgeAdjacency = BTreeMap<EdgeId, Vec<FaceUse>>;

/// Every topological entity in a document, in six generational arenas.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Topology {
    vertices: Arena<VertexId, Vertex>,
    edges: Arena<EdgeId, Edge>,
    loops: Arena<LoopId, Loop>,
    faces: Arena<FaceId, Face>,
    shells: Arena<ShellId, Shell>,
    solids: Arena<SolidId, Solid>,
}

impl Topology {
    /// An empty topology.
    pub const fn new() -> Self {
        Self {
            vertices: Arena::new(),
            edges: Arena::new(),
            loops: Arena::new(),
            faces: Arena::new(),
            shells: Arena::new(),
            solids: Arena::new(),
        }
    }

    /// Add a vertex at `point`.
    pub fn add_vertex(&mut self, point: DVec3, name: PersistentName) -> VertexId {
        self.vertices.insert(Vertex::new(point, name))
    }

    /// Add an edge along `curve` from `start` to `end`.
    ///
    /// `None` if either vertex handle is dead. Whether the curve's endpoints
    /// actually *are* those vertices is a geometric question, and
    /// `validate` asks it.
    pub fn add_edge(
        &mut self,
        start: VertexId,
        end: VertexId,
        curve: super::carrier::Curve,
        name: PersistentName,
    ) -> Option<EdgeId> {
        if !self.vertices.contains(start) || !self.vertices.contains(end) {
            return None;
        }
        Some(self.edges.insert(Edge::new(start, end, curve, name)))
    }

    /// Add a loop walking `uses` in order.
    ///
    /// `None` if `uses` is empty or any edge handle is dead. That the walk
    /// *closes* is `validate`'s question: a loop under construction does not.
    pub fn add_loop(&mut self, uses: Vec<EdgeUse>) -> Option<LoopId> {
        if uses.is_empty() || !uses.iter().all(|u| self.edges.contains(u.edge())) {
            return None;
        }
        Some(self.loops.insert(Loop::new(uses)))
    }

    /// Add a face on `surface`, bounded by `outer` with `inners` as holes.
    ///
    /// `None` if any loop handle is dead, or if a loop is listed twice — a
    /// boundary cannot also be one of its own holes, and the duplicate would
    /// silently double that loop's contribution to the face's area and to the
    /// solid's volume.
    pub fn add_face(
        &mut self,
        surface: Surface,
        orientation: Orientation,
        outer: LoopId,
        inners: Vec<LoopId>,
        name: PersistentName,
    ) -> Option<FaceId> {
        let mut seen = BTreeSet::new();
        seen.insert(outer);
        for id in &inners {
            if !seen.insert(*id) {
                return None;
            }
        }
        if !seen.iter().all(|id| self.loops.contains(*id)) {
            return None;
        }
        Some(
            self.faces
                .insert(Face::new(surface, orientation, outer, inners, name)),
        )
    }

    /// Add a shell bounded by `faces`.
    ///
    /// `None` if `faces` is empty, contains a dead handle, or lists a face
    /// twice.
    pub fn add_shell(&mut self, faces: Vec<FaceId>) -> Option<ShellId> {
        let distinct: BTreeSet<FaceId> = faces.iter().copied().collect();
        if faces.is_empty()
            || distinct.len() != faces.len()
            || !distinct.iter().all(|id| self.faces.contains(*id))
        {
            return None;
        }
        Some(self.shells.insert(Shell::new(faces)))
    }

    /// Add a solid bounded outside by `outer`, with `voids` hollowed out.
    ///
    /// `None` if any shell handle is dead or listed twice.
    pub fn add_solid(
        &mut self,
        outer: ShellId,
        voids: Vec<ShellId>,
        name: PersistentName,
    ) -> Option<SolidId> {
        let mut seen = BTreeSet::new();
        seen.insert(outer);
        for id in &voids {
            if !seen.insert(*id) {
                return None;
            }
        }
        if !seen.iter().all(|id| self.shells.contains(*id)) {
            return None;
        }
        Some(self.solids.insert(Solid::new(outer, voids, name)))
    }

    /// The vertex `id` refers to, or `None` if the handle is dead.
    pub fn vertex(&self, id: VertexId) -> Option<&Vertex> {
        self.vertices.get(id)
    }

    /// The edge `id` refers to.
    pub fn edge(&self, id: EdgeId) -> Option<&Edge> {
        self.edges.get(id)
    }

    /// The loop `id` refers to. Named `edge_loop` because `loop` is a keyword.
    pub fn edge_loop(&self, id: LoopId) -> Option<&Loop> {
        self.loops.get(id)
    }

    /// The face `id` refers to.
    pub fn face(&self, id: FaceId) -> Option<&Face> {
        self.faces.get(id)
    }

    /// The shell `id` refers to.
    pub fn shell(&self, id: ShellId) -> Option<&Shell> {
        self.shells.get(id)
    }

    /// The solid `id` refers to.
    pub fn solid(&self, id: SolidId) -> Option<&Solid> {
        self.solids.get(id)
    }

    /// The vertex arena, for callers that must walk everything.
    pub const fn vertices(&self) -> &Arena<VertexId, Vertex> {
        &self.vertices
    }

    /// The edge arena.
    pub const fn edges(&self) -> &Arena<EdgeId, Edge> {
        &self.edges
    }

    /// The loop arena.
    pub const fn loops(&self) -> &Arena<LoopId, Loop> {
        &self.loops
    }

    /// The face arena.
    pub const fn faces(&self) -> &Arena<FaceId, Face> {
        &self.faces
    }

    /// The shell arena.
    pub const fn shells(&self) -> &Arena<ShellId, Shell> {
        &self.shells
    }

    /// The solid arena.
    pub const fn solids(&self) -> &Arena<SolidId, Solid> {
        &self.solids
    }

    /// Remove a vertex, edge or face, leaving every reference to it dangling.
    ///
    /// **Test-only, and deliberately so.** Nothing in Phase 0 deletes topology,
    /// and the deletion *cascade* — which of an entity's neighbours go with it —
    /// is a design question `0.6` had to settle for the semantic model and this
    /// module has not. Guessing at it here would freeze the answer.
    ///
    /// It exists because `Defect::Dangling` is otherwise a branch no test can
    /// reach: the builders refuse a dead handle, so a validator's most basic
    /// check would ship unverified. When a Phase 6 boolean needs real deletion,
    /// it replaces these with an owned, cascading API — it does not un-`cfg`
    /// them.
    #[cfg(test)]
    pub(crate) fn remove_for_test(&mut self, target: crate::kernel::topo::validate::EntityRef) {
        use crate::kernel::topo::validate::EntityRef;
        match target {
            EntityRef::Vertex(id) => {
                self.vertices.remove(id);
            }
            EntityRef::Edge(id) => {
                self.edges.remove(id);
            }
            EntityRef::Face(id) => {
                self.faces.remove(id);
            }
            EntityRef::Loop(id) => {
                self.loops.remove(id);
            }
            EntityRef::Shell(id) => {
                self.shells.remove(id);
            }
            EntityRef::Solid(id) => {
                self.solids.remove(id);
            }
        }
    }

    /// The vertices an edge use runs from and to, in the direction it is
    /// walked. `None` if the edge handle is dead.
    pub fn use_vertices(&self, edge_use: &EdgeUse) -> Option<(VertexId, VertexId)> {
        Some(self.edge(edge_use.edge())?.vertices(edge_use.orientation()))
    }

    /// The vertices a loop passes through, in traversal order — one per edge
    /// use, taken at the start of each.
    ///
    /// `None` if any handle in the chain is dead. This does **not** check the
    /// loop closes; a broken chain yields a broken polygon, which is exactly
    /// what `validate` reports on.
    pub fn loop_vertices(&self, id: LoopId) -> Option<Vec<VertexId>> {
        self.edge_loop(id)?
            .uses()
            .iter()
            .map(|u| Some(self.use_vertices(u)?.0))
            .collect()
    }

    /// The loop's corner points, in traversal order.
    ///
    /// A **chord polygon**: it samples the vertices only, so a loop containing
    /// arcs is approximated by its corners. That is the right primitive for the
    /// signed-volume check below (exact for planar polygonal faces, which is all
    /// of Phase 0) and for handing rings to `0.5a`'s triangulator; a caller that
    /// needs the curved boundary must walk the edges' curves itself.
    pub fn loop_polygon(&self, id: LoopId) -> Option<Vec<DVec3>> {
        self.loop_vertices(id)?
            .into_iter()
            .map(|v| Some(self.vertex(v)?.point()))
            .collect()
    }

    /// Every distinct face of a shell, in slot order.
    pub fn shell_faces(&self, id: ShellId) -> Option<BTreeSet<FaceId>> {
        Some(self.shell(id)?.faces().iter().copied().collect())
    }

    /// Every distinct edge reached from a shell.
    pub fn shell_edges(&self, id: ShellId) -> Option<BTreeSet<EdgeId>> {
        Some(self.edge_adjacency(id)?.keys().copied().collect())
    }

    /// Every distinct vertex reached from a shell.
    pub fn shell_vertices(&self, id: ShellId) -> Option<BTreeSet<VertexId>> {
        let mut out = BTreeSet::new();
        for edge in self.shell_edges(id)? {
            let edge = self.edge(edge)?;
            out.insert(edge.start());
            out.insert(edge.end());
        }
        Some(out)
    }

    /// Which faces use each edge of `shell`, and in which direction.
    ///
    /// The core adjacency query: a closed orientable shell gives every edge
    /// exactly two entries with opposite orientations, which is what
    /// `validate` checks and what a Phase 6 boolean will walk.
    ///
    /// `None` if any handle in the shell is dead.
    pub fn edge_adjacency(&self, shell: ShellId) -> Option<EdgeAdjacency> {
        let mut adjacency = EdgeAdjacency::new();
        for &face_id in self.shell(shell)?.faces() {
            let face = self.face(face_id)?;
            for loop_id in face.loops() {
                for edge_use in self.edge_loop(loop_id)?.uses() {
                    if !self.edges.contains(edge_use.edge()) {
                        return None;
                    }
                    adjacency.entry(edge_use.edge()).or_default().push(FaceUse {
                        face: face_id,
                        orientation: face.orientation().compose(edge_use.orientation()),
                    });
                }
            }
        }
        Some(adjacency)
    }

    /// Signed volume enclosed by `shell`, by the divergence theorem.
    ///
    /// `V = (1/3) * integral of (x . n) dA` over the boundary, evaluated exactly
    /// for a polyhedron as the sum of signed tetrahedra from the origin over a
    /// fan triangulation of each loop. Two properties make that valid here:
    ///
    /// - A fan from *any* vertex of a planar simple polygon gives the correct
    ///   signed area even when the polygon is concave — the L-plan mass at the
    ///   verification gate is exactly that case — because the triangles that
    ///   fall outside cancel.
    /// - Hole loops wind opposite to their outer loop, so their fans subtract.
    ///
    /// Positive when the face normals point outward, which is how "normals
    /// consistently outward" is checked without a point-in-solid test. It is a
    /// **chord** volume for curved edges (see [`Topology::loop_polygon`]); with
    /// every Phase 0 face planar and every edge straight, it is exact.
    ///
    /// `None` if any handle in the shell is dead.
    pub fn signed_volume(&self, shell: ShellId) -> Option<f64> {
        let mut total = 0.0;
        for &face_id in self.shell(shell)?.faces() {
            let face = self.face(face_id)?;
            let sign = face.orientation().sign();
            for loop_id in face.loops() {
                total += sign * fan_volume(&self.loop_polygon(loop_id)?);
            }
        }
        Some(total / 6.0)
    }

    /// Signed volume of a whole solid: its outer shell less its voids.
    ///
    /// Voids enclose negative volume under the "normals point away from
    /// material" convention, so this is a plain sum rather than a subtraction.
    pub fn solid_volume(&self, solid: SolidId) -> Option<f64> {
        let shells: Vec<ShellId> = self.solid(solid)?.shells().collect();
        shells
            .iter()
            .try_fold(0.0, |acc, &shell| Some(acc + self.signed_volume(shell)?))
    }
}

/// Six times the signed volume of the cone from the origin over one polygon,
/// fan-triangulated from its first point.
fn fan_volume(points: &[DVec3]) -> f64 {
    if points.len() < 3 {
        return 0.0;
    }
    let apex = points[0];
    points[1..]
        .windows(2)
        .map(|w| apex.dot(w[0].cross(w[1])))
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::geom::{Line3, Plane};
    use crate::kernel::tol::Tolerance;
    use crate::kernel::topo::carrier::Curve;
    use crate::kernel::topo::id::{CapEnd, FaceRole, FeatureId, NameRole};
    use crate::kernel::topo::test_shapes::{box_solid, prism, unit_square};

    fn body() -> PersistentName {
        PersistentName::new(FeatureId::new(1), NameRole::Body)
    }

    fn plane_xy() -> Surface {
        Surface::Plane(
            Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &Tolerance::default()).expect("valid"),
        )
    }

    fn two_vertices(topo: &mut Topology) -> (VertexId, VertexId) {
        (
            topo.add_vertex(DVec3::ZERO, body()),
            topo.add_vertex(DVec3::X, body()),
        )
    }

    fn segment(topo: &mut Topology) -> EdgeId {
        let (a, b) = two_vertices(topo);
        let curve = Curve::Line(Line3::new(DVec3::ZERO, DVec3::X));
        topo.add_edge(a, b, curve, body()).expect("live vertices")
    }

    /// Builders exist to catch the O(1) caller bug — a handle that does not
    /// resolve — at the point it is made, rather than as a mysterious `None`
    /// three traversals later.
    /// Handles are scoped to one [`Topology`] — nothing distinguishes slot 0 of
    /// one from slot 0 of another — so "dead" here means dead *in this*
    /// topology: a slot that was never issued, or one whose generation moved on.
    #[test]
    fn builders_refuse_dead_handles() {
        use crate::kernel::topo::handle::TopoHandle;
        use crate::kernel::topo::id::EntityId;

        let mut topo = Topology::new();
        let (a, b) = two_vertices(&mut topo);
        let curve = Curve::Line(Line3::new(DVec3::ZERO, DVec3::X));
        let edge = topo.add_edge(a, b, curve.clone(), body()).expect("live");

        let stranger = VertexId::from_entity(EntityId::new(999, 0));
        assert!(topo.add_edge(stranger, b, curve.clone(), body()).is_none());
        assert!(topo.add_edge(a, stranger, curve, body()).is_none());

        let cycle = topo
            .add_loop(vec![EdgeUse::new(edge, Orientation::Forward)])
            .expect("live edge");
        assert!(topo.add_loop(vec![]).is_none(), "an empty loop is not one");
        let dead_edge = EdgeId::from_entity(EntityId::new(0, 7));
        assert!(
            topo.add_loop(vec![EdgeUse::new(dead_edge, Orientation::Forward)])
                .is_none(),
            "a stale generation must not resolve"
        );

        let face = topo
            .add_face(plane_xy(), Orientation::Forward, cycle, vec![], body())
            .expect("live loop");
        let shell = topo.add_shell(vec![face]).expect("live face");
        assert!(
            topo.add_shell(vec![]).is_none(),
            "an empty shell is not one"
        );
        assert!(topo.add_solid(shell, vec![], body()).is_some());
    }

    /// A loop listed as both boundary and hole would count twice in every area
    /// and volume sum, with no error raised anywhere — a silent wrong answer,
    /// which is the class of bug worth refusing at construction.
    #[test]
    fn a_boundary_cannot_also_be_one_of_its_own_holes() {
        let mut topo = Topology::new();
        let edge = segment(&mut topo);
        let cycle = topo
            .add_loop(vec![EdgeUse::new(edge, Orientation::Forward)])
            .expect("live");

        assert!(topo
            .add_face(plane_xy(), Orientation::Forward, cycle, vec![cycle], body())
            .is_none());
        let face = topo
            .add_face(plane_xy(), Orientation::Forward, cycle, vec![], body())
            .expect("valid");
        assert!(topo.add_shell(vec![face, face]).is_none(), "duplicate face");

        let shell = topo.add_shell(vec![face]).expect("valid");
        assert!(
            topo.add_solid(shell, vec![shell], body()).is_none(),
            "a shell cannot be its own void"
        );
    }

    /// The traversal every consumer depends on: `0.5b` walks it to tessellate,
    /// `3.0` to collect snap candidates. Each loop must report its corners in
    /// walk order, following reversed uses backwards.
    #[test]
    fn a_loop_reports_its_corners_in_traversal_order() {
        let (mut topo, square) = unit_square();
        let points = topo.loop_polygon(square).expect("live");
        assert_eq!(
            points,
            vec![
                DVec3::ZERO,
                DVec3::new(1.0, 0.0, 0.0),
                DVec3::new(1.0, 1.0, 0.0),
                DVec3::new(0.0, 1.0, 0.0),
            ]
        );

        // Walking the same edges the other way must reverse the corner order,
        // not repeat the forward one.
        let reversed: Vec<EdgeUse> = topo
            .edge_loop(square)
            .expect("live")
            .uses()
            .iter()
            .rev()
            .map(|u| EdgeUse::new(u.edge(), u.orientation().reversed()))
            .collect();
        let back = topo.add_loop(reversed).expect("live edges");
        let mut expected = points.clone();
        expected.reverse();
        expected.rotate_right(1);
        assert_eq!(topo.loop_polygon(back).expect("live"), expected);
    }

    /// Adjacency is what manifoldness is checked against, so it must compose the
    /// face's sense with the use's: a reversed face walks its loops backwards.
    #[test]
    fn adjacency_composes_the_face_sense_with_the_use_sense() {
        let (topo, solid) = box_solid(1.0, 1.0, 1.0);
        let shell = topo.solid(solid).expect("live").outer();
        let adjacency = topo.edge_adjacency(shell).expect("live");

        assert_eq!(adjacency.len(), 12, "a box has twelve edges");
        for (edge, uses) in &adjacency {
            assert_eq!(uses.len(), 2, "edge {edge:?} is not used twice");
            assert_ne!(
                uses[0].orientation(),
                uses[1].orientation(),
                "edge {edge:?} is walked the same way twice"
            );
            assert_ne!(uses[0].face(), uses[1].face());
        }
        assert_eq!(topo.shell_faces(shell).expect("live").len(), 6);
        assert_eq!(topo.shell_edges(shell).expect("live").len(), 12);
        assert_eq!(topo.shell_vertices(shell).expect("live").len(), 8);
    }

    /// The divergence theorem, which is the invariant this whole module is
    /// arranged around: volume comes from the boundary alone, is exact for a
    /// polyhedron, and is independent of where the origin sits.
    #[test]
    fn signed_volume_matches_the_closed_form_and_ignores_the_origin() {
        for (w, d, h) in [(1.0, 1.0, 1.0), (3.0, 5.0, 7.0), (0.25, 4.0, 0.5)] {
            let (topo, solid) = box_solid(w, d, h);
            let volume = topo.solid_volume(solid).expect("live");
            assert!(
                (volume - w * d * h).abs() < 1e-12,
                "box {w}x{d}x{h} measured {volume}"
            );
        }

        // Concave: the L-plan mass from the verification gate. A fan
        // triangulation from an arbitrary corner is only correct because the
        // outside triangles cancel, so this is the case that would expose a
        // convex-only implementation.
        let l_plan = vec![
            glam::DVec2::new(0.0, 0.0),
            glam::DVec2::new(6.0, 0.0),
            glam::DVec2::new(6.0, 2.0),
            glam::DVec2::new(2.0, 2.0),
            glam::DVec2::new(2.0, 5.0),
            glam::DVec2::new(0.0, 5.0),
        ];
        let (topo, solid) = prism(&l_plan, &[], 3.0);
        let expected = (6.0 * 2.0 + 2.0 * 3.0) * 3.0;
        assert!((topo.solid_volume(solid).expect("live") - expected).abs() < 1e-12);
    }

    /// A void encloses negative volume under the "normals point away from
    /// material" convention, so a solid's volume is the plain sum of its
    /// shells — no special-casing, which is what makes Phase 6 subtraction a
    /// matter of appending a shell.
    #[test]
    fn a_void_subtracts_from_the_solid_volume() {
        let (mut topo, solid) = crate::kernel::topo::test_shapes::box_with_void();
        let outer = topo.solid(solid).expect("live").outer();
        let void = topo.solid(solid).expect("live").voids()[0];

        assert!((topo.signed_volume(outer).expect("live") - 8.0).abs() < 1e-12);
        assert!((topo.signed_volume(void).expect("live") + 1.0).abs() < 1e-12);
        assert!((topo.solid_volume(solid).expect("live") - 7.0).abs() < 1e-12);

        // Deleting a face leaves the traversal dangling rather than lying about
        // the volume.
        let face = topo.shell(outer).expect("live").faces()[0];
        topo.faces.remove(face);
        assert!(topo.signed_volume(outer).is_none());
        assert!(topo.solid_volume(solid).is_none());
    }

    /// Topology is a snapshot unit: `1.2`'s undo ring clones it whole, and
    /// `Element::solid` resolves into it afterwards. A clone must therefore be
    /// independent and compare equal.
    #[test]
    fn a_clone_is_an_independent_snapshot() {
        let (mut topo, solid) = box_solid(2.0, 2.0, 2.0);
        let snapshot = topo.clone();
        assert_eq!(topo, snapshot);

        let vertex = topo.vertices.ids().next().expect("non-empty");
        *topo.vertices.get_mut(vertex).expect("live") = Vertex::new(DVec3::splat(100.0), body());

        assert_ne!(topo, snapshot);
        assert!((snapshot.solid_volume(solid).expect("live") - 8.0).abs() < 1e-12);
    }

    /// The identity that makes a fan valid: an empty or degenerate ring
    /// contributes nothing rather than a `NaN`.
    #[test]
    fn degenerate_rings_contribute_no_volume() {
        assert_eq!(fan_volume(&[]), 0.0);
        assert_eq!(fan_volume(&[DVec3::X]), 0.0);
        assert_eq!(fan_volume(&[DVec3::X, DVec3::Y]), 0.0);
        // A triangle through the origin encloses no cone volume.
        assert_eq!(fan_volume(&[DVec3::ZERO, DVec3::X, DVec3::Y]), 0.0);
    }

    #[test]
    fn accessors_resolve_live_handles_and_refuse_dead_ones() {
        let (mut topo, solid) = box_solid(1.0, 1.0, 1.0);
        let shell = topo.solid(solid).expect("live").outer();
        let face = topo.shell(shell).expect("live").faces()[0];
        let cycle = topo.face(face).expect("live").outer();
        let edge_use = topo.edge_loop(cycle).expect("live").uses()[0].clone();
        let edge = topo.edge(edge_use.edge()).expect("live").clone();
        assert!(topo.vertex(edge.start()).is_some());
        assert_eq!(
            topo.use_vertices(&edge_use),
            Some((edge.start(), edge.end()))
        );
        assert_eq!(topo.solids().len(), 1);
        assert_eq!(topo.shells().len(), 1);
        assert_eq!(topo.faces().len(), 6);
        assert_eq!(topo.loops().len(), 6);
        assert_eq!(topo.edges().len(), 12);
        assert_eq!(topo.vertices().len(), 8);

        let dead = topo.solids.ids().next().expect("live");
        topo.solids.remove(dead);
        assert!(topo.solid(dead).is_none());
        assert!(topo.solid_volume(dead).is_none());
        assert_eq!(Topology::new(), Topology::default());
    }

    /// A face's name is the atom of the naming scheme; the fixtures must carry
    /// real ones, or every name-versus-adjacency check in `validate` would be
    /// testing the fixture rather than the validator.
    #[test]
    fn fixture_faces_carry_derivation_names() {
        let (topo, solid) = box_solid(1.0, 1.0, 1.0);
        let shell = topo.solid(solid).expect("live").outer();
        let roles: Vec<NameRole> = topo
            .shell(shell)
            .expect("live")
            .faces()
            .iter()
            .map(|&f| topo.face(f).expect("live").name().role())
            .collect();

        assert!(roles.contains(&NameRole::Face(FaceRole::Cap(CapEnd::Start))));
        assert!(roles.contains(&NameRole::Face(FaceRole::Cap(CapEnd::End))));
        for edge in 0..4u32 {
            assert!(roles.contains(&NameRole::Face(FaceRole::Sweep { profile_edge: edge })));
        }
        assert_eq!(
            topo.solid(solid).expect("live").name().role(),
            NameRole::Body
        );
    }
}
