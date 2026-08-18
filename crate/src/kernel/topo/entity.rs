//! The B-rep entities themselves. Task `0.4`.
//!
//! ```text
//! Solid  -> one outer Shell + zero or more void Shells
//! Shell  -> Faces
//! Face   -> a Surface, a sense, one outer Loop + zero or more inner Loops
//! Loop   -> an ordered cycle of EdgeUses
//! EdgeUse-> an Edge, the direction this loop traverses it, an optional pcurve
//! Edge   -> a Curve between two Vertices
//! Vertex -> a point
//! ```
//!
//! Every downward reference is a typed handle into a
//! [`Topology`](super::topology::Topology) arena, never a pointer
//! (`AGENTS.md` invariant 7). Nothing here can validate its own references —
//! resolving one needs the arenas — so these types are deliberately dumb
//! records and every invariant lives in [`validate`](super::validate).
//!
//! **Three shape decisions worth reading before extending this.**
//!
//! 1. **The pcurve hangs on the [`EdgeUse`], not on the [`Edge`].** The Phase 0
//!    checklist says "`Edge` carries a pcurve slot"; that cannot be right as
//!    stated, because an edge is shared by *two* faces with two different
//!    surfaces, and one 2D curve cannot parameterise both. The slot is here, one
//!    per use, which is also where the traversal direction has to live.
//! 2. **Orientation is an [`Orientation`], not a `bool`** (**D12**): a bare flag
//!    whose meaning depends on the field name is exactly what invariant 8 warns
//!    against, and `Face` and `EdgeUse` both carry one.
//! 3. **Loops carry no [`PersistentName`], and everything else does.** That is
//!    not an omission — `0.3`'s `NameRole` is `Body | Face | Edge | Vertex`, so
//!    a loop is simply not a nameable thing in the scheme. Giving one a name
//!    would mean inventing a role, which invalidates nothing today but would
//!    have to mean something forever. A *shell* was on this list until
//!    `TOOL-421`: an **open** shell is a root — a sheet body, the whole thing a
//!    feature produced — so [`Shell::open`] carries the body's name under the
//!    existing `Body` role, no new role invented. A closed shell stays
//!    anonymous: it is interior structure of a [`Solid`], and the solid carries
//!    the body name.

use super::carrier::{Curve, PCurve, Surface};
use super::handle::{EdgeId, FaceId, LoopId, ShellId, VertexId};
use super::id::PersistentName;
use crate::kernel::geotrait::ParametricSurface;
use glam::DVec3;

/// Which way a face's or an edge use's geometry is taken relative to the
/// geometry it carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Orientation {
    /// The carrier's own sense: the surface's normal, or the curve's own
    /// direction of travel.
    Forward,
    /// The opposite sense.
    Reversed,
}

impl Orientation {
    /// The opposite sense.
    pub const fn reversed(self) -> Self {
        match self {
            Self::Forward => Self::Reversed,
            Self::Reversed => Self::Forward,
        }
    }

    /// Whether this is [`Orientation::Reversed`].
    pub const fn is_reversed(self) -> bool {
        matches!(self, Self::Reversed)
    }

    /// Compose two senses: reversed twice is forward.
    ///
    /// This is what turns an edge use's direction *within its loop* into its
    /// direction *in space*: a reversed face flips the traversal of every loop
    /// it bounds, so the direction an edge is actually walked is the use's sense
    /// composed with the face's.
    pub const fn compose(self, other: Self) -> Self {
        match (self, other) {
            (Self::Forward, Self::Forward) | (Self::Reversed, Self::Reversed) => Self::Forward,
            _ => Self::Reversed,
        }
    }

    /// `+1.0` forward, `-1.0` reversed — the factor a normal or a signed volume
    /// contribution is multiplied by.
    pub const fn sign(self) -> f64 {
        match self {
            Self::Forward => 1.0,
            Self::Reversed => -1.0,
        }
    }
}

/// A point in model space, in metres (`AGENTS.md` invariant 5).
#[derive(Clone, Debug, PartialEq)]
pub struct Vertex {
    point: DVec3,
    name: PersistentName,
}

impl Vertex {
    /// A vertex at `point`, derived as `name` says.
    pub const fn new(point: DVec3, name: PersistentName) -> Self {
        Self { point, name }
    }

    /// Position in model space.
    pub const fn point(&self) -> DVec3 {
        self.point
    }

    /// How this vertex was derived. `validate` cross-checks its generating
    /// faces against the faces the topology actually records meeting here.
    pub const fn name(&self) -> PersistentName {
        self.name
    }
}

/// A curve bounded by two vertices.
///
/// `start` and `end` correspond to the curve's own `front()` and `back()` —
/// that agreement is checked by `validate`, not assumed, because it is the one
/// place topology and geometry can drift apart silently.
#[derive(Clone, Debug, PartialEq)]
pub struct Edge {
    start: VertexId,
    end: VertexId,
    curve: Curve,
    name: PersistentName,
}

impl Edge {
    /// An edge along `curve` from `start` to `end`.
    pub const fn new(start: VertexId, end: VertexId, curve: Curve, name: PersistentName) -> Self {
        Self {
            start,
            end,
            curve,
            name,
        }
    }

    /// Vertex at the curve's `front()`.
    pub const fn start(&self) -> VertexId {
        self.start
    }

    /// Vertex at the curve's `back()`.
    pub const fn end(&self) -> VertexId {
        self.end
    }

    /// The bounding vertices in traversal order for `sense`.
    pub const fn vertices(&self, sense: Orientation) -> (VertexId, VertexId) {
        match sense {
            Orientation::Forward => (self.start, self.end),
            Orientation::Reversed => (self.end, self.start),
        }
    }

    /// The geometry this edge lies on.
    pub const fn curve(&self) -> &Curve {
        &self.curve
    }

    /// How this edge was derived — a `NameRole::Edge` of its two adjacent
    /// faces' roles.
    pub const fn name(&self) -> PersistentName {
        self.name
    }
}

/// One loop's use of an edge: the direction it walks it, and optionally the
/// edge's image in the owning face's parameter space.
///
/// A closed shell gives every edge exactly two uses, walked in opposite
/// directions. That is the manifoldness invariant, and it is what makes the
/// shell orientable.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeUse {
    edge: EdgeId,
    orientation: Orientation,
    pcurve: Option<PCurve>,
}

impl EdgeUse {
    /// Walk `edge` in the given direction, with no pcurve.
    ///
    /// A pcurve is redundant on a planar face — the surface's own projection
    /// recovers it exactly — so Phase 0 leaves it empty and Phase 6's curved
    /// faces fill it in. `validate` checks any pcurve that *is* present, so the
    /// slot cannot rot.
    pub const fn new(edge: EdgeId, orientation: Orientation) -> Self {
        Self {
            edge,
            orientation,
            pcurve: None,
        }
    }

    /// Walk `edge` in the given direction, carrying its parameter-space image.
    pub const fn with_pcurve(edge: EdgeId, orientation: Orientation, pcurve: PCurve) -> Self {
        Self {
            edge,
            orientation,
            pcurve: Some(pcurve),
        }
    }

    /// The edge being used.
    pub const fn edge(&self) -> EdgeId {
        self.edge
    }

    /// The direction this use walks the edge, relative to the edge's own curve.
    pub const fn orientation(&self) -> Orientation {
        self.orientation
    }

    /// The edge's image in the owning face's parameter space, if recorded.
    pub const fn pcurve(&self) -> Option<&PCurve> {
        self.pcurve.as_ref()
    }
}

/// A closed cycle of edge uses bounding part of a face.
///
/// "Closed" is a property `validate` checks, not one the type enforces:
/// building a cycle needs edges that do not exist yet, so a partially built loop
/// has to be representable.
#[derive(Clone, Debug, PartialEq)]
pub struct Loop {
    uses: Vec<EdgeUse>,
}

impl Loop {
    /// A loop walking `uses` in order.
    pub const fn new(uses: Vec<EdgeUse>) -> Self {
        Self { uses }
    }

    /// The uses, in traversal order.
    pub fn uses(&self) -> &[EdgeUse] {
        &self.uses
    }

    /// Number of edge uses, which for a valid loop is also its vertex count.
    pub fn len(&self) -> usize {
        self.uses.len()
    }

    /// Whether the loop walks no edges at all — always a defect.
    pub fn is_empty(&self) -> bool {
        self.uses.is_empty()
    }
}

/// A bounded region of a surface.
///
/// The outer loop is a separate field from the inner ones so that "a face with
/// no outer boundary" is unrepresentable, and so that no convention about which
/// element of a `Vec` is the outer one has to be remembered. Winding: the outer
/// loop runs anticlockwise about the **surface's** normal and the inner loops
/// clockwise, which is what makes the polygon areas cancel to the material area.
/// The face's own outward normal is the surface normal times
/// [`Face::orientation`].
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    surface: Surface,
    orientation: Orientation,
    outer: LoopId,
    inners: Vec<LoopId>,
    name: PersistentName,
}

impl Face {
    /// A face on `surface`, taken in the given sense, bounded by `outer` with
    /// `inners` as holes.
    pub const fn new(
        surface: Surface,
        orientation: Orientation,
        outer: LoopId,
        inners: Vec<LoopId>,
        name: PersistentName,
    ) -> Self {
        Self {
            surface,
            orientation,
            outer,
            inners,
            name,
        }
    }

    /// The unbounded geometry this face trims.
    pub const fn surface(&self) -> &Surface {
        &self.surface
    }

    /// Whether the face's outward normal follows the surface's normal or
    /// opposes it.
    pub const fn orientation(&self) -> Orientation {
        self.orientation
    }

    /// The outer boundary.
    pub const fn outer(&self) -> LoopId {
        self.outer
    }

    /// The hole boundaries.
    pub fn inners(&self) -> &[LoopId] {
        &self.inners
    }

    /// Every loop bounding this face, outer first.
    pub fn loops(&self) -> impl Iterator<Item = LoopId> + '_ {
        std::iter::once(self.outer).chain(self.inners.iter().copied())
    }

    /// Outward unit normal at `(u, v)`: the surface's normal, flipped when the
    /// face is reversed.
    ///
    /// This is why a face can share one surface with its neighbours rather than
    /// storing an inverted copy — the sense flag is the flip.
    pub fn normal(&self, u: f64, v: f64) -> DVec3 {
        self.surface.normal(u, v) * self.orientation.sign()
    }

    /// How this face was derived. The atom of the naming scheme: every other
    /// entity is named by the set of faces that generates it.
    pub const fn name(&self) -> PersistentName {
        self.name
    }
}

/// A connected set of faces.
///
/// "Connected" is a property `validate` checks
/// ([`Defect::DisconnectedShell`](super::validate::Defect::DisconnectedShell)),
/// not one the type enforces: adjacency lives in the arenas, so an arbitrary
/// face set has to be representable here the same way a partially built loop
/// is. Adjacency runs through shared **edges** — two components welded at a
/// single vertex are a different fault, and a different check.
///
/// A shell is **closed** ([`Shell::new`]) or **open** ([`Shell::open`]), and
/// says which — carried as data, not derived, because openness is a statement
/// of intent the geometry cannot make for itself: a closed shell missing a face
/// is a *defect*, an open shell with the same boundary is a *sheet body*, and
/// only the constructor knows which one the producer meant. `validate` still
/// requires closure of any shell reached through a [`Solid`]; the relaxed rules
/// apply only to an open shell standing as its own root
/// (`validate_shell_root`). This was the extension the Phase 0 doc here
/// reserved — "open shells (a wall's surface, an imported patch)" — and
/// `TOOL-421` built it, additively as promised (**D12**).
#[derive(Clone, Debug, PartialEq)]
pub struct Shell {
    faces: Vec<FaceId>,
    /// Whether every edge is claimed to be interior (two uses). `Shell::new`
    /// says yes, `Shell::open` says no; nothing mutates it after birth.
    closed: bool,
    /// The body name of an open shell root; `None` for the anonymous closed
    /// shells a [`Solid`] owns. See the module doc's third shape decision.
    name: Option<PersistentName>,
}

impl Shell {
    /// A **closed** shell bounded by `faces` — a solid's boundary, exactly as
    /// every Phase 0 producer builds it. Anonymous: the [`Solid`] above it
    /// carries the body name.
    pub const fn new(faces: Vec<FaceId>) -> Self {
        Self {
            faces,
            closed: true,
            name: None,
        }
    }

    /// An **open** shell bounded by `faces` — a sheet body standing as its own
    /// root, carrying its body `name` the way a [`Solid`] carries its own.
    ///
    /// Open means the closure rule is *waived*, not violated: boundary edges
    /// with a single face use are what the type states, and
    /// `validate_shell_root` holds everything else — orientation consistency
    /// and the ≤2-manifold edge rule included.
    pub const fn open(faces: Vec<FaceId>, name: PersistentName) -> Self {
        Self {
            faces,
            closed: false,
            name: Some(name),
        }
    }

    /// The faces, in the order given.
    pub fn faces(&self) -> &[FaceId] {
        &self.faces
    }

    /// Whether this shell states that it does **not** close — a sheet body,
    /// validated under `validate_shell_root`'s relaxed rules when it stands as
    /// a root.
    pub const fn is_open(&self) -> bool {
        !self.closed
    }

    /// The body name of an open shell root, or `None` for the anonymous closed
    /// shells a [`Solid`] owns.
    pub const fn name(&self) -> Option<PersistentName> {
        self.name
    }

    /// Number of faces.
    pub fn len(&self) -> usize {
        self.faces.len()
    }

    /// Whether the shell bounds nothing — always a defect.
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }
}

/// A region of space bounded by one outer shell and zero or more void shells.
///
/// Voids are here from the start rather than added later because Phase 6's
/// boolean subtraction produces them directly (a room inside a mass), and adding
/// a field to this struct afterwards would break every construction site
/// (**D12**). Convention: **every face normal points away from material**, so
/// the outer shell encloses positive signed volume and each void encloses
/// negative.
#[derive(Clone, Debug, PartialEq)]
pub struct Solid {
    outer: ShellId,
    voids: Vec<ShellId>,
    name: PersistentName,
}

impl Solid {
    /// A solid bounded outside by `outer`, with `voids` hollowed out of it.
    pub const fn new(outer: ShellId, voids: Vec<ShellId>, name: PersistentName) -> Self {
        Self { outer, voids, name }
    }

    /// The outer boundary.
    pub const fn outer(&self) -> ShellId {
        self.outer
    }

    /// The internal voids.
    pub fn voids(&self) -> &[ShellId] {
        &self.voids
    }

    /// Every shell bounding this solid, outer first.
    pub fn shells(&self) -> impl Iterator<Item = ShellId> + '_ {
        std::iter::once(self.outer).chain(self.voids.iter().copied())
    }

    /// How this solid was derived — a `NameRole::Body`.
    pub const fn name(&self) -> PersistentName {
        self.name
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::geom::{Line3, Plane};
    use crate::kernel::tol::Tolerance;
    use crate::kernel::topo::id::{CapEnd, FaceRole, FeatureId, NameRole};
    use crate::kernel::topo::store::Arena;

    fn name(role: NameRole) -> PersistentName {
        PersistentName::new(FeatureId::new(1), role)
    }

    fn ids<I: super::super::handle::TopoHandle>(count: usize) -> Vec<I> {
        let mut arena: Arena<I, ()> = Arena::new();
        (0..count).map(|_| arena.insert(())).collect()
    }

    /// Composition is what turns a use's sense inside its loop into the
    /// direction the edge is walked in space. A face flip must reverse every
    /// loop it bounds, and flipping twice must be a no-op.
    #[test]
    fn orientation_composition_is_an_involution_group() {
        use Orientation::{Forward, Reversed};
        assert_eq!(Forward.compose(Forward), Forward);
        assert_eq!(Reversed.compose(Reversed), Forward);
        assert_eq!(Forward.compose(Reversed), Reversed);
        assert_eq!(Reversed.compose(Forward), Reversed);

        for a in [Forward, Reversed] {
            assert_eq!(a.reversed().reversed(), a);
            assert_eq!(a.compose(Forward), a, "forward is the identity");
            assert_eq!(a.compose(a), Forward);
            assert_eq!(a.sign() * a.sign(), 1.0);
            assert_eq!(a.reversed().sign(), -a.sign());
            assert_eq!(a.is_reversed(), a == Reversed);
        }
    }

    /// A reversed face must report the opposite normal from the same surface —
    /// that is the whole point of storing a sense instead of an inverted copy.
    #[test]
    fn a_reversed_face_reports_the_opposite_normal() {
        let tol = Tolerance::default();
        let surface = Surface::Plane(
            Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol).expect("independent axes"),
        );
        let loops: Vec<LoopId> = ids(2);
        let role = name(NameRole::Face(FaceRole::Cap(CapEnd::Start)));

        let up = Face::new(
            surface.clone(),
            Orientation::Forward,
            loops[0],
            vec![],
            role,
        );
        let down = Face::new(
            surface,
            Orientation::Reversed,
            loops[0],
            vec![loops[1]],
            role,
        );

        assert_eq!(up.normal(0.0, 0.0), DVec3::Z);
        assert_eq!(down.normal(0.0, 0.0), -DVec3::Z);
        assert_eq!(up.loops().count(), 1);
        assert_eq!(down.loops().collect::<Vec<_>>(), vec![loops[0], loops[1]]);
        assert_eq!(down.inners(), &[loops[1]]);
        assert_eq!(up.outer(), loops[0]);
        assert_eq!(up.orientation(), Orientation::Forward);
        assert_eq!(up.name(), role);
        assert!(matches!(up.surface(), Surface::Plane(_)));
    }

    /// The two loops sharing an edge walk it in opposite directions, so an edge
    /// must report its vertices in traversal order rather than only as stored.
    #[test]
    fn an_edge_reports_its_vertices_in_traversal_order() {
        let vertices: Vec<VertexId> = ids(2);
        let edges: Vec<EdgeId> = ids(1);
        let curve = Curve::Line(Line3::new(DVec3::ZERO, DVec3::X));
        let role = name(
            NameRole::edge(
                FaceRole::Cap(CapEnd::Start),
                FaceRole::Sweep { profile_edge: 0 },
            )
            .expect("distinct"),
        );
        let edge = Edge::new(vertices[0], vertices[1], curve, role);

        assert_eq!(
            edge.vertices(Orientation::Forward),
            (vertices[0], vertices[1])
        );
        assert_eq!(
            edge.vertices(Orientation::Reversed),
            (vertices[1], vertices[0])
        );
        assert_eq!(edge.start(), vertices[0]);
        assert_eq!(edge.end(), vertices[1]);
        assert_eq!(edge.name(), role);

        let forward = EdgeUse::new(edges[0], Orientation::Forward);
        assert_eq!(forward.edge(), edges[0]);
        assert_eq!(forward.orientation(), Orientation::Forward);
        assert!(
            forward.pcurve().is_none(),
            "planar faces need no parameter-space curve"
        );
    }

    /// The pcurve slot lives on the *use*, not the edge, because the edge's two
    /// adjacent faces have different parameter spaces. Two uses of one edge must
    /// therefore be able to carry different pcurves.
    #[test]
    fn two_uses_of_one_edge_carry_independent_pcurves() {
        use crate::kernel::geom::Line2;
        use glam::DVec2;

        let edges: Vec<EdgeId> = ids(1);
        let on_wall = PCurve::Line(Line2::new(DVec2::ZERO, DVec2::new(3.0, 0.0)));
        let on_cap = PCurve::Line(Line2::new(DVec2::new(1.0, 1.0), DVec2::new(1.0, 4.0)));

        let a = EdgeUse::with_pcurve(edges[0], Orientation::Forward, on_wall.clone());
        let b = EdgeUse::with_pcurve(edges[0], Orientation::Reversed, on_cap.clone());

        assert_eq!(a.edge(), b.edge());
        assert_ne!(a.orientation(), b.orientation());
        assert_eq!(a.pcurve(), Some(&on_wall));
        assert_eq!(b.pcurve(), Some(&on_cap));
        assert_ne!(a.pcurve(), b.pcurve());
    }

    #[test]
    fn containers_report_their_contents() {
        let edges: Vec<EdgeId> = ids(3);
        let faces: Vec<FaceId> = ids(2);
        let shells: Vec<ShellId> = ids(2);

        let cycle = Loop::new(
            edges
                .iter()
                .map(|&e| EdgeUse::new(e, Orientation::Forward))
                .collect(),
        );
        assert_eq!(cycle.len(), 3);
        assert!(!cycle.is_empty());
        assert_eq!(cycle.uses()[2].edge(), edges[2]);
        assert!(Loop::new(vec![]).is_empty());

        let shell = Shell::new(faces.clone());
        assert_eq!(shell.len(), 2);
        assert_eq!(shell.faces(), faces.as_slice());
        assert!(Shell::new(vec![]).is_empty());
        assert!(!shell.is_open(), "Shell::new states closure");
        assert_eq!(shell.name(), None, "a closed shell is anonymous");

        let body = name(NameRole::Body);
        let solid = Solid::new(shells[0], vec![shells[1]], body);
        assert_eq!(solid.outer(), shells[0]);
        assert_eq!(solid.voids(), &[shells[1]]);
        assert_eq!(solid.shells().collect::<Vec<_>>(), shells);
        assert_eq!(solid.name(), body);

        let vertex = Vertex::new(DVec3::new(1.0, 2.0, 3.0), body);
        assert_eq!(vertex.point(), DVec3::new(1.0, 2.0, 3.0));
        assert_eq!(vertex.name(), body);
    }

    /// `Shell::open` is the statement, carried as data: the same face list as a
    /// closed shell, distinguishable by construction and named like the body it
    /// is. `PartialEq` must see all three fields — a closed and an open shell
    /// over one face list are different values, or the persistence round trip
    /// could not detect losing the flag.
    #[test]
    fn an_open_shell_states_its_openness_and_carries_its_body_name() {
        let faces: Vec<FaceId> = ids(2);
        let body = name(NameRole::Body);

        let sheet = Shell::open(faces.clone(), body);
        assert!(sheet.is_open());
        assert_eq!(sheet.name(), Some(body));
        assert_eq!(sheet.faces(), faces.as_slice());
        assert_eq!(sheet.len(), 2);
        assert!(!sheet.is_empty());
        assert!(Shell::open(vec![], body).is_empty());

        let boundary = Shell::new(faces);
        assert_ne!(
            boundary, sheet,
            "openness is content, not presentation: the two must not compare equal"
        );
    }
}
