//! `host - tool` -> `Solid`: planar boolean subtraction. Task `6.1`, Phase 6's
//! head.
//!
//! The kernel has been reserving room for this operation since `0.4`: voids are
//! in the topology "from the start rather than added later because Phase 6's
//! boolean subtraction produces them directly", `extrude` states flatly that
//! "voids come from Phase 6 booleans, never from a sweep", and
//! [`shell_contains_point`] names this as the extension it left room for. Until
//! this module existed the only thing that had ever built a void shell was a
//! `#[cfg(test)]` fixture. This is the producer.
//!
//! # What it does
//!
//! Removes `tool` from `host` inside one [`Topology`] and returns a **new**
//! [`SolidId`]. Neither operand is deleted or modified — the result is built
//! from fresh entities, so the caller (`5.2`'s document layer, `7.0`'s feature
//! history) decides what happens to the inputs, exactly as [`extrude`] leaves
//! its inputs alone.
//!
//! [`extrude`]: super::extrude::extrude
//!
//! Three configurations are produced, and they are distinguished by geometry
//! rather than by a flag from the caller:
//!
//! | Configuration | Result |
//! | --- | --- |
//! | the tool lies wholly inside the host | one extra **void** shell: the tool's faces, reversed |
//! | the tool passes through the host | one shell of higher **genus**: a through hole |
//! | the tool overlaps the host's boundary | one shell, genus unchanged: a pocket |
//!
//! # The family it accepts, and why the boundary is where it is
//!
//! Planar/planar intersection is exact and closed-form, which is what makes
//! Phase 6 tractable at all (`PLAN.md`). What is *not* cheap is the
//! general re-assembly: a tool that clips a host **edge** splits host faces
//! into pieces, which needs a full 2D polygon boolean per face plane, with its
//! own degenerate cases.
//!
//! So this row accepts exactly the family where the tool meets the host **only
//! through the interiors of the host's faces**:
//!
//! - every vertex of the host is strictly outside the tool, and no edge of the
//!   host enters it — so no face of the host is ever split, only *holed*;
//! - every crossing of a tool edge with a host face lands strictly inside that
//!   face, clear of its loops by more than [`Tolerance::join`];
//! - each face of the tool meets each face of the host in at most one chord,
//!   and the part of a tool face inside the host is one connected polygon.
//!
//! That is the shape openings have — a window is a box driven through the
//! interior of a wall's two large faces — which is the delivery Phase 6 exists
//! for. Everything else is a **typed refusal**: [`SubtractError`] has a variant
//! per family boundary, naming the entities involved. Refusing is a correct
//! outcome here; a silently wrong solid is not, and the measured precedent for
//! that is `0.4g`, where three profile families built plausible volumes that
//! `validate_solid` reported nothing about.
//!
//! **One configuration beside that family is accepted, by construction rather
//! than by relaxing the checks above: the eruption (TOOL-279).** The tool's
//! base face lies *in* the host's own base plane, wholly **outside** the host's
//! material — a door filling a wall floor-to-head is the named case, and
//! TOOL-216's `IfcDoor` filling the consumer. Then every contact the family
//! above forbids is decided, not grazed: the wall's vertical edges meet the
//! tool's base plane exactly at the tool's corners and sides (on its
//! *boundary*, never through an interior), the tool's base face is coplanar
//! with the host's without overlapping it by so much as a corner, and the
//! host's base face is not holed at all — it **loses a span of its outer
//! boundary**, which is a notch, the representable half of a split: the
//! polygon-boolean half (two loops deciding which bounds material) never
//! arises. `validate_solid` accepts the notched face because it never bounded
//! an outer loop's nesting, only the manifoldness of its edges.
//!
//! The assembly is unchanged: the eruption contributes no pierces — the tool's
//! top face crosses no host face it survives — so the eruption's own span chain
//! closes the cut tool faces where the pierce machinery has nothing to bridge,
//! and the notched host face's outer loop is re-stitched around the broken
//! edges' kept stubs. A tool meeting a host **edge** through its interior — a
//! face split into two pieces — stays refused, as does a flush tool whose base
//! so much as touches the host's base: within [`Tolerance::join`] of the
//! boundary, "outside" has no answer, so the eruption exists only when its
//! base clears the host's whole boundary by more than `join`.
//!
//! # Nothing is built until everything is checked
//!
//! [`Cut::plan`] answers every geometric and naming question before a single
//! arena slot is touched, and [`Cut::build`] then only calls builders — the same
//! division, for the same reason, as `extrude`: a generational arena has no
//! rollback, so the only way to keep a failed operation invisible is to fail
//! before starting.
//!
//! # Naming: what survives, what is minted (bar 6 of the brief)
//!
//! - **A face of the host that survives keeps its [`PersistentName`] exactly**,
//!   feature and role, whether or not the tool holed it. A pierced face is still
//!   that face.
//! - **A face born on the cut is named `(this feature, a derived role)`.** Its
//!   geometry is a tool face trimmed to the host, so its derivation is the pair
//!   *(this boolean, that tool face)* — and the pair is exactly what a
//!   [`PersistentName`] carries, since the feature id is half of it.
//!
//! That derived role is [`FaceRole::Boolean`], the variant `topo/id.rs`
//! reserved in prose for "boolean-derived faces in Phase 6" and `TOOL-108`
//! added once this module existed to produce them (**D84**). `6.1` shipped
//! without it — it owned neither `topo/id.rs` nor `validate.rs` — and said
//! `Sweep { profile_edge: 7 }` about a face nothing swept. It no longer does.
//!
//! The payload is an ordinal distinguishing the cut faces of one operation from
//! each other, assigned in the **tool's own canonical role order**, so the name
//! is derived entirely from the inputs — this feature, the tool's role order,
//! and the offset below — and never from an arena slot or a traversal order,
//! which is the property `0.3` requires of a persistent name. Two tool faces
//! sharing a role would collide in that order; that is refused
//! ([`SubtractError::UnnameableFace`]) rather than resolved by arena slot,
//! because a name that depends on a slot is not a persistent name.
//!
//! **The offset that remains, and why it is not the old block.**
//! [`validate_shell`](crate::kernel::topo::validate_shell) checks an edge's
//! name against the **roles** of the two faces meeting along it, with the
//! feature id dropped: two faces of one shell that share a role make every edge
//! between them unnameable. The variant settles that for the flagship case by
//! itself — a wall's `Sweep { profile_edge: 0 }` and the cut face piercing it
//! are now different derivations, whatever their ordinals — but not for a host
//! that already carries cut faces of its own, which is an ordinary wall with a
//! second opening in it. So [`Cut::cut_roles`] starts its ordinals above every
//! `Boolean` ordinal the host already uses: within the variant's own number
//! space, never borrowed from `Sweep`'s. The price is that a cut face's name
//! depends on the host's boolean roles as well as the tool's — the same
//! dependence `6.1` had, deliberately kept, because dropping it would trade a
//! guaranteed-distinct name for a refusal in exactly the nested case Phase 6
//! exists to serve.

use crate::kernel::geom::contain;
use crate::kernel::geom::intersect::{
    edges_cross, segment_distance, segments_cross, side_distance, Crossing, FlatEdge,
};
use crate::kernel::geom::{Line2, Line3, Plane};
use crate::kernel::geotrait::ParametricSurface;
use crate::kernel::tol::{unit, Tolerance};
use crate::kernel::topo::carrier::{Curve, Surface};
use crate::kernel::topo::entity::{EdgeUse, Orientation};
use crate::kernel::topo::handle::{EdgeId, FaceId, LoopId, ShellId, SolidId, TopoHandle, VertexId};
use crate::kernel::topo::id::{EntityId, FaceRole, FeatureId, NameRole, PersistentName};
use crate::kernel::topo::validate::shell_contains_point;
use crate::kernel::topo::Topology;
use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// The three-valued containment answer, re-exported at the name `section`
/// already imports it under (`super::subtract::Containment`, beside [`frame`],
/// [`Body`] and [`ring_contains`]).
///
/// The type moved to [`geom::contain`](crate::kernel::geom::contain) with the
/// predicate that returns it (`TOOL-322`): this module and `extrude` had one
/// enum each, identical field for field, so the two could have drifted the way
/// their four predicates did. Re-exported rather than re-imported at the caller
/// because the answer and the predicate travel together — a reader of
/// [`Body::covers`] should not have to know which crate module minted the enum.
pub(crate) use crate::kernel::geom::contain::Containment;

/// Why a subtraction cannot be performed.
///
/// A `Result` rather than an `Option`, for [`ExtrudeError`]'s reason: these are
/// *modelling* answers a Phase 3 tool has to explain to the user ("the opening
/// grazes the wall's edge by 0.2 mm"), not numerical accidents with one obvious
/// cause. Most of them carry the entity and, where there is one, the measured
/// distance.
///
/// **Half of these are family boundaries, not faults.** The geometry they
/// describe is perfectly legal and a later row will build it; this row refuses
/// it rather than guessing. Each such variant says so in its own documentation.
///
/// [`ExtrudeError`]: super::extrude::ExtrudeError
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SubtractError {
    /// A solid handle does not resolve.
    UnknownSolid(SolidId),
    /// Host and tool are the same solid: the result would be empty, and an
    /// empty solid is not representable.
    SameSolid,
    /// A handle inside one of the operands does not resolve, or its shell is not
    /// manifold. Unreachable for a solid `validate_solid` accepts.
    Malformed(SolidId),
    /// An edge carries a curve this operation cannot intersect exactly.
    ///
    /// Reserved, not unsupported: an arc on a face wants a surface/surface
    /// intersection whose result is not a straight edge, and chording it would
    /// silently change the meaning of an accepted input — the same refusal, and
    /// the same reasoning, as
    /// [`ExtrudeError::CurvedProfileEdge`](super::extrude::ExtrudeError::CurvedProfileEdge).
    ///
    /// There is no companion variant for a curved *surface*, because no
    /// [`Surface`] variant is curved yet: the destructuring in [`Body::read`] is
    /// irrefutable on purpose, so the day D17's cylinder lands it stops
    /// compiling and this enum grows the arm then rather than carrying a
    /// refusal nothing can reach.
    CurvedEdge {
        /// The edge.
        edge: EdgeId,
    },
    /// A face carries a surface this operation cannot intersect exactly.
    ///
    /// F9a's heightfield is the first carrier that reaches this: a plane/plane
    /// boolean has no exact answer against a bilinear grid (the intersection
    /// curve is not an edge any `Curve` variant holds), so the op refuses the
    /// solid rather than chord the terrain into an approximation of itself —
    /// the same refusal, and the same reasoning, as [`SubtractError::CurvedEdge`].
    /// Plane/heightfield booleans are the follow-up row this leaves room for,
    /// and accepting them then is additive.
    NonPlanarFace {
        /// The face.
        face: FaceId,
    },
    /// The tool solid has a void of its own, so "inside the tool" is not the
    /// region its outer shell bounds.
    ///
    /// A family boundary: subtracting a hollow tool is well defined and would
    /// leave the void's material behind, but nothing on the roadmap wants it,
    /// and the containment predicate below would have to grow a second sense.
    ToolHasVoid,
    /// A face of the host and a face of the tool lie in the same plane and
    /// overlap.
    ///
    /// Undecidable rather than unsupported: the result's boundary would contain
    /// a face that is simultaneously the host's and the tool's, and which side
    /// of it holds material is exactly what the tolerance says cannot be
    /// decided here (`AGENTS.md` invariant 4 — tolerant comparison is not
    /// transitive, so "coplanar" cannot be resolved by nudging).
    CoplanarFaces {
        /// The host's face.
        host: FaceId,
        /// The tool's face.
        tool: FaceId,
        /// How far the tool face strays from the host face's plane, in metres:
        /// at most `join`.
        distance: f64,
    },
    /// An edge meets a face of the other solid within `join` without crossing it
    /// cleanly — it stops on it, runs along it, or grazes it.
    ///
    /// The band in which "does this edge cross this face?" has no answer.
    /// Deciding it by arithmetic would settle by luck what the tolerance says is
    /// undecidable.
    Grazing {
        /// The edge.
        edge: EdgeId,
        /// The face it grazes.
        face: FaceId,
        /// Their separation, in metres: at most `join`, or `NaN` if the
        /// arithmetic itself failed.
        distance: f64,
    },
    /// Whether a vertex lies inside the other solid could not be decided: it
    /// sits within `join` of that solid's boundary.
    Indeterminate {
        /// The vertex.
        vertex: VertexId,
    },
    /// The tool removes no material from the host — the two are disjoint, or the
    /// tool lies inside a void the host already has.
    ///
    /// An error rather than "return the host unchanged": the caller asked for a
    /// solid derived from both, and silently handing back a copy of the host
    /// would hide a mis-placed opening until someone measured the building.
    Disjoint,
    /// The tool contains the host, so nothing would be left. An empty solid is
    /// not representable, and returning one would be a lie about the model.
    HostConsumed,
    /// An edge of the host enters the tool, so a face of the host would have to
    /// be **split** rather than holed.
    ///
    /// A family boundary, and the main one: see this module's header. Splitting
    /// wants a 2D polygon boolean per face plane, which is a row of its own.
    HostCut {
        /// The host edge that enters the tool.
        edge: EdgeId,
        /// A tool face it crosses.
        face: FaceId,
    },
    /// An eruption's base face, glued to the host's underside, lies on a face
    /// that has a **hole** in it.
    ///
    /// A family boundary, not arithmetic: a hole's edge met by the base's plane
    /// would be shortened the way an outer edge is, but a void's boundary
    /// carries its own orientation bookkeeping, and the door that is the
    /// eruption's reason never reaches it — its base spans a flat slab edge to
    /// edge. Accepting it is additive beside this row when a case wants it.
    EruptionIntoHole {
        /// The host face carrying the hole.
        face: FaceId,
    },
    /// The part of one tool edge inside the host is not a single interval — the
    /// edge leaves the host and comes back.
    ///
    /// A family boundary: the edge would contribute two pieces to the result,
    /// which the loop assembly below deliberately does not attempt.
    ToolReenters {
        /// The tool edge.
        edge: EdgeId,
        /// How many times it crosses the host's boundary.
        crossings: usize,
    },
    /// A chord where a tool face cuts a host face leaves that face: it crosses
    /// one of the face's loops, or grazes one within `join`.
    SectionOffFace {
        /// The host face.
        face: FaceId,
        /// The tool face whose chord left it.
        tool: FaceId,
    },
    /// One tool face meets one host face in other than exactly two points, so
    /// the chord between them is not determined.
    ///
    /// A family boundary: a non-convex tool face can cross a plane in two
    /// chords, and pairing them up is the 2D boolean this row does not build.
    AmbiguousSection {
        /// The host face.
        face: FaceId,
        /// The tool face.
        tool: FaceId,
        /// How many crossing points the pair produced.
        crossings: usize,
    },
    /// The chords cutting one host face do not chain into closed loops, or the
    /// loops they form cross or nest.
    ///
    /// Built anyway, that face's holes would overlap — which is
    /// [`Defect::LoopsCross`](crate::kernel::topo::Defect::LoopsCross), the
    /// defect this operation must never emit.
    TangledSection {
        /// The host face.
        face: FaceId,
    },
    /// The surviving part of one tool face does not close into exactly one loop.
    ///
    /// A family boundary of the same kind as
    /// [`SubtractError::ToolReenters`], one dimension up.
    OpenCutFace {
        /// The tool face.
        tool: FaceId,
    },
    /// The tool pierces a **void** of the host, which would merge two shells
    /// into one.
    ///
    /// A family boundary: the result is a well-defined solid of lower genus, but
    /// assembling it means re-deriving which shell is which, and no roadmap
    /// entry wants it yet.
    PiercedVoid {
        /// The void's face that the tool pierces.
        face: FaceId,
    },
    /// A face of the tool that has to be trimmed has a hole in it. Its trimmed
    /// boundary would have two loops, and which of them survives the cut is the
    /// 2D boolean this row does not build.
    ToolFaceHasHole {
        /// The tool face.
        tool: FaceId,
    },
    /// A cut face cannot be given a name distinct from every other face of the
    /// result — the tool reuses one role for two faces, or the derived ordinal
    /// block would overflow.
    UnnameableFace {
        /// The tool face.
        tool: FaceId,
    },
    /// More faces meet at a vertex of the result than a
    /// [`FaceSet`](crate::kernel::topo::id::FaceSet) can record, so no name can
    /// say what generates it (**D27**).
    UnnameableVertex {
        /// The tool vertex whose faces cannot be recorded.
        vertex: VertexId,
        /// How many faces meet there.
        faces: usize,
    },
    /// A [`Topology`] builder refused a handle this operation had just created.
    ///
    /// Unreachable by construction, and kept for `extrude`'s reason: a bug here
    /// fails closed instead of panicking on a caller's data.
    BuilderRefusedHandle,
}

impl fmt::Display for SubtractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownSolid(id) => write!(f, "solid {} does not exist", id.entity().index()),
            Self::SameSolid => write!(f, "a solid cannot be subtracted from itself"),
            Self::Malformed(id) => write!(
                f,
                "solid {} is not a closed manifold this operation can read",
                id.entity().index()
            ),
            Self::CurvedEdge { edge } => write!(
                f,
                "edge {} is not straight, and curved edges are not intersected yet",
                edge.entity().index()
            ),
            Self::NonPlanarFace { face } => write!(
                f,
                "face {} is not planar, and non-planar surfaces are not intersected yet",
                face.entity().index()
            ),
            Self::ToolHasVoid => write!(f, "the tool solid is hollow"),
            Self::CoplanarFaces {
                host,
                tool,
                distance,
            } => write!(
                f,
                "host face {} and tool face {} are coplanar within {distance} m, so which side \
                 holds material has no answer",
                host.entity().index(),
                tool.entity().index()
            ),
            Self::Grazing {
                edge,
                face,
                distance,
            } => write!(
                f,
                "edge {} passes {distance} m from face {}, too close to call crossing or clear",
                edge.entity().index(),
                face.entity().index()
            ),
            Self::Indeterminate { vertex } => write!(
                f,
                "vertex {} sits on the other solid's boundary, so it is neither inside nor outside",
                vertex.entity().index()
            ),
            Self::Disjoint => write!(f, "the tool removes no material from the host"),
            Self::HostConsumed => write!(f, "the tool contains the host, leaving nothing"),
            Self::HostCut { edge, face } => write!(
                f,
                "host edge {} enters the tool through face {}, which would split a host face",
                edge.entity().index(),
                face.entity().index()
            ),
            Self::EruptionIntoHole { face } => write!(
                f,
                "the eruption's base lies on host face {}, which has a hole — an edge of a hole \
                 cannot be shortened yet",
                face.entity().index()
            ),
            Self::ToolReenters { edge, crossings } => write!(
                f,
                "tool edge {} crosses the host's boundary {crossings} times, so its inside part is \
                 not one piece",
                edge.entity().index()
            ),
            Self::SectionOffFace { face, tool } => write!(
                f,
                "the chord tool face {} cuts across host face {} does not stay inside it",
                tool.entity().index(),
                face.entity().index()
            ),
            Self::AmbiguousSection {
                face,
                tool,
                crossings,
            } => write!(
                f,
                "tool face {} meets host face {} in {crossings} points, not 2",
                tool.entity().index(),
                face.entity().index()
            ),
            Self::TangledSection { face } => write!(
                f,
                "the section cut into host face {} is not a set of disjoint closed loops",
                face.entity().index()
            ),
            Self::OpenCutFace { tool } => write!(
                f,
                "the surviving part of tool face {} is not one closed loop",
                tool.entity().index()
            ),
            Self::PiercedVoid { face } => write!(
                f,
                "the tool pierces the host's void at face {}",
                face.entity().index()
            ),
            Self::ToolFaceHasHole { tool } => write!(
                f,
                "tool face {} has a hole and has to be trimmed",
                tool.entity().index()
            ),
            Self::UnnameableFace { tool } => write!(
                f,
                "the face cut from tool face {} cannot be named apart from the host's",
                tool.entity().index()
            ),
            Self::UnnameableVertex { vertex, faces } => write!(
                f,
                "{faces} faces meet at tool vertex {}, more than a name can record",
                vertex.entity().index()
            ),
            Self::BuilderRefusedHandle => {
                write!(f, "a topology builder refused a freshly issued handle")
            }
        }
    }
}

/// Subtract `tool` from `host`, adding the result to `topo` and returning a
/// handle to it. Every entity born on the cut is named as derived by `feature`.
///
/// The operands are left untouched, and so is `topo` itself when this returns an
/// error — see the module header for both.
///
/// ```
/// # use aurora::kernel::ops::extrude::{extrude, Profile};
/// # use aurora::kernel::ops::subtract::subtract;
/// # use aurora::kernel::tol::Tolerance;
/// # use aurora::kernel::topo::id::FeatureId;
/// # use aurora::kernel::topo::{validate_solid, Topology};
/// # use glam::DVec3;
/// let tol = Tolerance::default();
/// let mut topo = Topology::new();
/// let square = |size: f64, at: DVec3| {
///     [
///         at,
///         at + DVec3::X * size,
///         at + DVec3::new(size, size, 0.0),
///         at + DVec3::Y * size,
///     ]
/// };
///
/// // A 4 m cube, and a 1 m tool driven into the middle of its top face.
/// let block = extrude(
///     &mut topo,
///     &Profile::polygon(&square(4.0, DVec3::ZERO), &[]),
///     DVec3::Z * 4.0,
///     FeatureId::new(1),
///     &tol,
/// )
/// .expect("a closed square sweeps");
/// let pocket = extrude(
///     &mut topo,
///     &Profile::polygon(&square(1.0, DVec3::new(1.5, 1.5, 3.5)), &[]),
///     DVec3::Z * 2.0,
///     FeatureId::new(2),
///     &tol,
/// )
/// .expect("a closed square sweeps");
///
/// let result = subtract(&mut topo, block, pocket, FeatureId::new(3), &tol)
///     .expect("the tool pierces one face of the block");
/// assert!(validate_solid(&topo, result, &tol).is_empty());
/// // 4^3 less the half-metre of the tool that was inside.
/// assert!((topo.solid_volume(result).expect("a solid") - 63.5).abs() < 1e-9);
/// ```
pub fn subtract(
    topo: &mut Topology,
    host: SolidId,
    tool: SolidId,
    feature: FeatureId,
    tol: &Tolerance,
) -> Result<SolidId, SubtractError> {
    Cut::plan(topo, host, tool, tol)?.build(topo, feature)
}

/// One solid, read once into the form every check below wants.
///
/// Gathered rather than queried repeatedly because each of the checks is
/// quadratic in faces and the traversals are not: reading a face's rings out of
/// the arenas is O(edges), and doing it inside three nested loops is how a
/// validation pass becomes the slow part of a modelling operation.
///
/// `pub(crate)` for `section`: the read half — planes, rings, edges, the
/// crossing predicates below — is exactly the walk a section cut makes, and a
/// section shares it through the same type rather than through a copy of it.
/// What stays private to this module is the *write* half's scaffolding
/// (`Cut`, `Pierce`, `Chord`, `Span`, `Shape`), which a section never touches.
pub(crate) struct Body {
    pub(crate) solid: SolidId,
    /// Shell handles, outer first.
    pub(crate) shells: Vec<ShellId>,
    /// Each shell's faces, in shell order, index-aligned with `shells`.
    pub(crate) shell_faces: Vec<Vec<FaceId>>,
    /// Every face of every shell.
    pub(crate) faces: Vec<FaceId>,
    /// Which shell each face belongs to, as an index into `shells`.
    pub(crate) shell_of: BTreeMap<FaceId, usize>,
    pub(crate) planes: BTreeMap<FaceId, Plane>,
    /// How each face is named — the half of a [`PersistentName`] that a result
    /// face's neighbours are checked against.
    roles: BTreeMap<FaceId, NameRole>,
    /// Each face's loops as chord polygons, outer first.
    pub(crate) rings: BTreeMap<FaceId, Vec<Vec<DVec3>>>,
    /// Axis-aligned bounds of each face's rings.
    bounds: BTreeMap<FaceId, (DVec3, DVec3)>,
    /// The edges each face's loops walk, outer loop first.
    face_edges: BTreeMap<FaceId, Vec<EdgeId>>,
    /// The two faces meeting along each edge.
    pub(crate) edge_faces: BTreeMap<EdgeId, [FaceId; 2]>,
    /// The faces meeting at each vertex.
    ///
    /// `pub(crate)` for `section`, whose corner-in-the-band test asks which
    /// faces meet at a corner without belonging to the edge being walked.
    pub(crate) vertex_faces: BTreeMap<VertexId, BTreeSet<FaceId>>,
    /// Where each vertex is.
    pub(crate) points: BTreeMap<VertexId, DVec3>,
    pub(crate) edges: Vec<EdgeId>,
    vertices: Vec<VertexId>,
}

impl Body {
    /// Read `solid`, checking that every carrier is one this operation can
    /// intersect exactly and that every shell is manifold.
    ///
    /// `pub(crate)` for `section`: a section cut reads a solid in exactly
    /// this form — planes, rings, edge adjacency — and maps the refusals onto
    /// its own vocabulary, so the two ops never disagree about what a solid
    /// is made of.
    pub(crate) fn read(
        topo: &Topology,
        solid: SolidId,
        tol: &Tolerance,
    ) -> Result<Self, SubtractError> {
        let entity = topo
            .solid(solid)
            .ok_or(SubtractError::UnknownSolid(solid))?;
        let shells: Vec<ShellId> = entity.shells().collect();
        let malformed = SubtractError::Malformed(solid);

        let mut body = Self {
            solid,
            shells: shells.clone(),
            shell_faces: Vec::with_capacity(shells.len()),
            faces: Vec::new(),
            shell_of: BTreeMap::new(),
            planes: BTreeMap::new(),
            roles: BTreeMap::new(),
            rings: BTreeMap::new(),
            bounds: BTreeMap::new(),
            face_edges: BTreeMap::new(),
            edge_faces: BTreeMap::new(),
            vertex_faces: BTreeMap::new(),
            points: BTreeMap::new(),
            edges: Vec::new(),
            vertices: Vec::new(),
        };

        for (index, &shell) in shells.iter().enumerate() {
            let faces = topo.shell(shell).ok_or(malformed)?.faces().to_vec();
            for &face_id in &faces {
                let face = topo.face(face_id).ok_or(malformed)?;
                // Refutable the day `Surface` grew its second variant (F9a's
                // heightfield): a boolean against a non-planar face is not a
                // plane/plane intersection and this op refuses it rather than
                // guessing. Written as a match, not a catch-all `let else`,
                // because the variant set is the decision — a third variant
                // fails to compile here, which is where the decision to refuse
                // or to intersect it belongs.
                let Surface::Plane(plane) = face.surface() else {
                    return Err(SubtractError::NonPlanarFace { face: face_id });
                };
                if plane.is_degenerate(tol) {
                    return Err(malformed);
                }
                let mut rings = Vec::new();
                let mut edges = Vec::new();
                for loop_id in face.loops() {
                    let uses = topo.edge_loop(loop_id).ok_or(malformed)?.uses().to_vec();
                    for edge_use in &uses {
                        let edge = topo.edge(edge_use.edge()).ok_or(malformed)?;
                        if !matches!(edge.curve(), Curve::Line(_)) {
                            return Err(SubtractError::CurvedEdge {
                                edge: edge_use.edge(),
                            });
                        }
                        edges.push(edge_use.edge());
                        for vertex in [edge.start(), edge.end()] {
                            body.vertex_faces.entry(vertex).or_default().insert(face_id);
                            let point = topo.vertex(vertex).ok_or(malformed)?.point();
                            body.points.insert(vertex, point);
                        }
                    }
                    rings.push(topo.loop_polygon(loop_id).ok_or(malformed)?);
                }
                body.bounds.insert(face_id, bounds_of(&rings));
                body.planes.insert(face_id, *plane);
                body.roles.insert(face_id, face.name().role());
                body.rings.insert(face_id, rings);
                body.face_edges.insert(face_id, edges);
                body.shell_of.insert(face_id, index);
                body.faces.push(face_id);
            }

            // The adjacency query is also the manifoldness check: a boolean that
            // walked a shell with a three-face edge would assemble a result no
            // name could describe.
            for (&edge, uses) in &topo.edge_adjacency(shell).ok_or(malformed)? {
                let [first, second] = uses.as_slice() else {
                    return Err(malformed);
                };
                body.edge_faces.insert(edge, [first.face(), second.face()]);
                body.edges.push(edge);
            }
            body.shell_faces.push(faces);
        }

        body.vertices = body.vertex_faces.keys().copied().collect();
        Ok(body)
    }

    /// The plane of `face`, which [`Body::read`] has already resolved.
    ///
    /// `pub(crate)` for `section`, beside [`Body::covers`].
    pub(crate) fn plane(&self, face: FaceId) -> Plane {
        self.planes[&face]
    }

    /// Is `p` in this solid's **material** — inside the outer shell and outside
    /// every void?
    ///
    /// `None` is undetermined, not "no": [`shell_contains_point`] refuses within
    /// `join` of a trimmed face, and that refusal is this module's grazing
    /// check at the solid level.
    fn holds(&self, topo: &Topology, p: DVec3, tol: &Tolerance) -> Option<bool> {
        if !shell_contains_point(topo, self.shells[0], p, tol)? {
            return Some(false);
        }
        for &void in &self.shells[1..] {
            if shell_contains_point(topo, void, p, tol)? {
                return Some(false);
            }
        }
        Some(true)
    }

    /// Where `p` sits relative to the **trimmed** face: inside its outer loop
    /// and outside its holes.
    ///
    /// `p` is assumed to lie on the face's plane; a point off it answers for its
    /// projection, which is what every caller here wants — they have just
    /// intersected a segment with that plane.
    ///
    /// `pub(crate)` for `section`, whose whole band test is this question.
    pub(crate) fn covers(&self, face: FaceId, p: DVec3, tol: &Tolerance) -> Containment {
        let plane = self.plane(face);
        let Some((right, up)) = frame(plane.normal(0.0, 0.0)) else {
            return Containment::Indeterminate { distance: f64::NAN };
        };
        let origin = plane.origin();
        let flat = |q: DVec3| DVec2::new((q - origin).dot(right), (q - origin).dot(up));
        let point = flat(p);
        let rings = &self.rings[&face];

        match ring_contains(&flatten(&rings[0], flat), point, tol) {
            Containment::Inside => {}
            other => return other,
        }
        for ring in &rings[1..] {
            match ring_contains(&flatten(ring, flat), point, tol) {
                Containment::Outside => {}
                Containment::Inside => return Containment::Outside,
                other => return other,
            }
        }
        Containment::Inside
    }
}

/// A point where one edge of the tool crosses one face of the host.
///
/// These are the only points where the two boundaries meet in the accepted
/// family, which is what makes the assembly below a walk rather than a search:
/// every corner of every new loop is one of these.
#[derive(Clone, Copy, Debug)]
struct Pierce {
    /// The tool edge.
    edge: EdgeId,
    /// The host face it crosses.
    face: FaceId,
    /// Parameter along the edge, from its `start` to its `end`.
    at: f64,
    point: DVec3,
    /// The eruption seam this pierce is, when it is one: it lands ON the host
    /// face's own boundary (the eruption measured it), so the section chain
    /// it belongs to is open — a notch, not a hole (TOOL-279). The sentinel
    /// names the seam vertex the fate assembly mints, so the pierce's vertex
    /// and the stub's end are ONE vertex — the corner where three faces meet.
    seam: Option<VertexId>,
}

/// The segment one tool face cuts across one host face, between two pierces.
///
/// It is an edge of the result twice over: of the hole it cuts into the host's
/// face, and of the face trimmed from the tool's.
#[derive(Clone, Copy, Debug)]
struct Chord {
    /// The host face it lies in.
    face: FaceId,
    /// The tool face it lies on.
    tool: FaceId,
    /// The two pierces it joins, as indices into [`Cut::pierces`].
    ends: [usize; 2],
}

/// A corner of a loop under construction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Node {
    /// A vertex of the tool that lies inside the host, so it survives.
    ///
    /// A tool vertex *outside* the host has no node: it is not in the result at
    /// all, and the gap it leaves in a walk is what a chord bridges.
    Kept(VertexId),
    /// A pierce, by index into [`Cut::pierces`].
    Pierce(usize),
}

/// One edge of a loop under construction.
#[derive(Clone, Copy, Debug)]
enum Span {
    /// The part of one tool edge that lies inside the host.
    Along {
        /// The tool edge.
        edge: EdgeId,
        from: Node,
        to: Node,
    },
    /// A chord across a host face, by index into [`Cut::chords`].
    Across {
        chord: usize,
        from: usize,
        to: usize,
    },
}

impl Span {
    fn from(&self) -> Node {
        match *self {
            Self::Along { from, .. } => from,
            Self::Across { from, .. } => Node::Pierce(from),
        }
    }

    fn to(&self) -> Node {
        match *self {
            Self::Along { to, .. } => to,
            Self::Across { to, .. } => Node::Pierce(to),
        }
    }
}

/// What becomes of one face of the tool.
#[derive(Clone, Debug)]
enum Shape {
    /// Wholly outside the host: it is not in the result.
    Dropped,
    /// Wholly inside the host: it survives entire, reversed.
    Whole,
    /// Cut by the host's boundary: the surviving part is this loop.
    Trimmed(Vec<Span>),
}

/// A fully checked subtraction: every geometric decision taken, so that
/// [`Cut::build`] only calls builders.
///
/// It carries no [`Tolerance`], for `extrude`'s reason: every tolerant
/// comparison happens in [`Cut::plan`], which is what makes the build phase
/// infallible in practice.
struct Cut {
    host: Body,
    tool: Body,
    /// The role each tool face's cut face takes — see the module header.
    cut_role: BTreeMap<FaceId, FaceRole>,
    pierces: Vec<Pierce>,
    chords: Vec<Chord>,
    /// The hole loops cut into each pierced host face.
    sections: BTreeMap<FaceId, Vec<Vec<Span>>>,
    /// The open chord chains cut into each notched host face (TOOL-279): a
    /// chain runs seam-to-seam and becomes part of the face's OUTER loop —
    /// the notch's whole topology, which is why no hole loop is cut.
    notches: BTreeMap<FaceId, Vec<Vec<Span>>>,
    /// What becomes of each tool face, index-aligned with `tool.faces`.
    shapes: Vec<Shape>,
    /// The part of each cut tool edge that lies inside the host, in the edge's
    /// own direction. Absent for an edge with nothing inside.
    runs: BTreeMap<EdgeId, (Node, Node)>,
    /// The eruption plan, when one was detected (TOOL-279) — the base face,
    /// the host-edge fates, the stubs and the base walk the build assembles.
    eruption: Option<Eruption>,
}

/// What [`Cut::stitch_notch`] did with one consumed span of a host face's
/// outer loop (TOOL-279).
enum Stitch {
    /// The notch's chord chain detoured through the cut and returned to the
    /// same face: the walk continues past the gap.
    Detour,
    /// No chain touched the seam, so the gap was bridged by a jamb's bottom
    /// run onto another split edge's stub — the piece ends there, and the
    /// walk resumes at the named edge's remaining stub.
    Bridged {
        /// The split edge whose stub the bridge landed on, and which stub.
        landed: (EdgeId, bool),
    },
}

/// What becomes of one host edge (TOOL-279's half of the plan: a pierce never
/// shortens a host edge, so without an eruption every fate is [`Fate::Whole`]).
#[derive(Clone, Copy, Debug)]
enum Fate {
    /// Untouched.
    Whole,
    /// Retired: the eruption consumed it whole, and the two faces that met
    /// along it become one.
    Gone,
    /// Trimmed to the surviving stub, from one original endpoint to `point`.
    Trim {
        /// The endpoint the stub keeps.
        keep: VertexId,
        /// Where the eruption's base plane cuts the edge.
        point: DVec3,
        /// The plan-time sentinel the seam vertex is minted under.
        seam: VertexId,
    },
    /// Consumed in its middle: the eruption's base covers an interior span of
    /// the edge, which survives as two stubs. A door through a wall's full
    /// thickness does this to the two bottom edges under it.
    Split {
        /// The two plane points, ordered along the edge from `start` to `end`.
        points: [DVec3; 2],
        /// The plan-time sentinels of the two seam vertices, in the same
        /// order as `points`.
        seams: [VertexId; 2],
    },
}

impl Cut {
    /// Every check, in the order that makes each diagnosis the most specific one
    /// available.
    fn plan(
        topo: &Topology,
        host: SolidId,
        tool: SolidId,
        tol: &Tolerance,
    ) -> Result<Self, SubtractError> {
        if host == tool {
            return Err(SubtractError::SameSolid);
        }
        let host = Body::read(topo, host, tol)?;
        let tool = Body::read(topo, tool, tol)?;
        if tool.shells.len() > 1 {
            return Err(SubtractError::ToolHasVoid);
        }

        // TOOL-279's eruption is recognised from the *faces'* geometry before
        // any band check runs, because every contact it makes is the
        // undecidable band to the family checks: the base is coplanar with
        // the host's own base by construction, and its corners sit in the
        // plane. `check_coplanar` is told the decided pair, which is the one
        // the eruption answers for; a base corner's containment is decided
        // against the base's rings, not `shell_contains_point`'s band.
        let mut tool_inside = BTreeMap::new();
        let eruption = Eruption::detect(topo, &host, &tool, tol, &mut tool_inside)?;
        check_coplanar_except(
            &host,
            &tool,
            tol,
            eruption.as_ref().map(|eruption| eruption.base),
        )?;

        // Containment first, because it decides which of the three
        // configurations this is and because a grazing vertex must be reported
        // before anything derived from its side.
        let host_inside = classify(topo, &tool, &host, tol)?;
        for (&vertex, &inside) in classify(topo, &host, &tool, tol)?.iter() {
            tool_inside.entry(vertex).or_insert(inside);
        }
        let tool_inside = tool_inside;
        if host_inside.values().all(|&inside| inside) {
            return Err(SubtractError::HostConsumed);
        }
        // A host corner inside the tool means a host face would have to be
        // split, and the edges leaving that corner are what say so precisely —
        // so the edge sweep below is the diagnosis, and the corner test after it
        // is unreachable for two closed solids. The eruption's measured
        // boundary answers the band where its own jamb faces meet the host.
        check_host_edges_eruption(topo, &host, &tool, tol, eruption.as_ref())?;
        if host_inside.values().any(|&inside| inside) {
            return Err(SubtractError::Malformed(host.solid));
        }

        let pierces = find_pierces(topo, &host, &tool, tol, eruption.as_ref())?;
        let runs = trace_runs(topo, &tool, &pierces, &tool_inside)?;
        let chords = find_chords(&host, &tool, &pierces, tol, eruption.as_ref())?;
        let (sections, notches) = chain_sections(&host, &pierces, &chords, tol)?;
        let cut_role = Self::cut_roles(&host, &tool)?;
        let shapes = trim_tool_faces(
            topo,
            &tool,
            &pierces,
            &chords,
            &runs,
            eruption.as_ref().map(|eruption| eruption.base),
        )?;

        if pierces.is_empty() && eruption.is_none() {
            // Nothing meets, so the tool is wholly in or wholly out. `Disjoint`
            // covers "outside the outer shell" and "inside a void the host
            // already has" alike: neither removes material.
            let inside = tool_inside.values().all(|&inside| inside);
            if !inside {
                return Err(SubtractError::Disjoint);
            }
        }

        let cut = Self {
            host,
            tool,
            cut_role,
            pierces,
            chords,
            sections,
            notches,
            shapes,
            runs,
            eruption,
        };
        cut.check_names()?;
        Ok(cut)
    }

    /// The [`FaceRole::Boolean`] each cut face takes, ordinalled in the tool's
    /// own canonical role order — see the module header.
    ///
    /// The ordinals start above every `Boolean` ordinal the host already
    /// carries, so a wall that already has an opening can take a second one
    /// without the two openings' faces sharing a role. Only `Boolean` is
    /// scanned: a cut face and a swept face are different derivations now, so
    /// no offset can bring them together or keep them apart.
    ///
    /// The mapping therefore depends on the inputs alone. Two tool faces
    /// sharing a role would collide in that order, which is refused rather than
    /// resolved by arena slot: a name that depends on a slot is not a
    /// persistent name.
    fn cut_roles(host: &Body, tool: &Body) -> Result<BTreeMap<FaceId, FaceRole>, SubtractError> {
        let mut base = 0u32;
        for &face in &host.faces {
            if let NameRole::Face(FaceRole::Boolean { operand_face }) = host.role(face) {
                base = base.max(operand_face.saturating_add(1));
            }
        }
        let mut ordered: Vec<(FaceRole, FaceId)> = Vec::with_capacity(tool.faces.len());
        for &face in &tool.faces {
            let NameRole::Face(role) = tool.role(face) else {
                return Err(SubtractError::UnnameableFace { tool: face });
            };
            ordered.push((role, face));
        }
        ordered.sort_unstable_by_key(|&(role, _)| role);
        if ordered.windows(2).any(|pair| pair[0].0 == pair[1].0) {
            let tool = ordered
                .windows(2)
                .find(|pair| pair[0].0 == pair[1].0)
                .map_or(tool.faces[0], |pair| pair[1].1);
            return Err(SubtractError::UnnameableFace { tool });
        }
        ordered
            .into_iter()
            .enumerate()
            .map(|(index, (_, face))| {
                let operand_face = u32::try_from(index)
                    .ok()
                    .and_then(|k| base.checked_add(k))
                    .ok_or(SubtractError::UnnameableFace { tool: face })?;
                Ok((face, FaceRole::Boolean { operand_face }))
            })
            .collect()
    }

    /// The name a cut face takes.
    fn cut_face_name(&self, feature: FeatureId, tool: FaceId) -> PersistentName {
        PersistentName::new(feature, NameRole::Face(self.cut_role[&tool]))
    }

    /// Every name the result needs must exist before anything is built.
    ///
    /// The arities are what can fail — a vertex where five faces meet has no
    /// [`FaceSet`](crate::kernel::topo::id::FaceSet) — and finding that out
    /// halfway through the build would leave a half-written solid in the
    /// caller's topology.
    fn check_names(&self) -> Result<(), SubtractError> {
        for (&vertex, faces) in &self.tool.vertex_faces {
            if !self.keeps(vertex) {
                continue;
            }
            self.tool_vertex_role(faces)
                .ok_or(SubtractError::UnnameableVertex {
                    vertex,
                    faces: faces.len(),
                })?;
        }
        // The three below can only fail on an operand no `validate_solid` would
        // accept — a face named as an edge, an edge both of whose uses belong to
        // one face — so they are `Malformed` rather than a naming diagnosis.
        // They are checked all the same: the alternative is discovering it in
        // the middle of the build, which is where the "nothing is built until
        // everything is checked" contract would break.
        for pierce in &self.pierces {
            if pierce.seam.is_some() {
                // A seam pierce takes the fate assembly's own vertex and its
                // name; no role is derived for it here.
                continue;
            }
            self.pierce_role(pierce)
                .ok_or(SubtractError::Malformed(self.host.solid))?;
        }
        for &edge in self.runs.keys() {
            self.run_role(edge)
                .ok_or(SubtractError::Malformed(self.tool.solid))?;
        }
        for chord in &self.chords {
            self.chord_role(chord)
                .ok_or(SubtractError::Malformed(self.host.solid))?;
        }
        Ok(())
    }

    /// The name a seam vertex takes (TOOL-279): the three faces that meet at
    /// it — the notched host face, the eruption's host partner face (the
    /// floor it erupted through), and the jamb cut face the seam's tool edge
    /// belongs to. The kept corner's own name would claim the corner's
    /// generators, which is exactly the adjacency the seam does NOT have.
    ///
    /// The seam pierce for this sentinel names the tool edge and the notched
    /// host face; the eruption names the partner. The base itself never
    /// appears — it is retired.
    fn seam_name(&self, sentinel: VertexId, feature: FeatureId) -> Option<PersistentName> {
        let eruption = self.eruption.as_ref()?;
        let pierce = self
            .pierces
            .iter()
            .find(|pierce| pierce.seam == Some(sentinel))?;
        // The jamb is the seam pierce's tool edge's other face — not the
        // retired base.
        let jamb = self.tool.edge_faces[&pierce.edge]
            .iter()
            .copied()
            .find(|&face| face != eruption.base)?;
        let roles = [
            self.host.face_role(pierce.face)?,
            self.host.face_role(eruption.host_face)?,
            self.cut_role[&jamb],
        ];
        NameRole::vertex_of(&roles).map(|role| PersistentName::new(feature, role))
    }

    /// The name role of a pierce: the host face it lands on, and the two cut
    /// faces of the tool edge that made it.
    fn pierce_role(&self, pierce: &Pierce) -> Option<NameRole> {
        let [first, second] = self.tool.edge_faces[&pierce.edge];
        NameRole::vertex_of(&[
            self.host.face_role(pierce.face)?,
            self.cut_role[&first],
            self.cut_role[&second],
        ])
    }

    /// The name role of the inside part of a tool edge: the two cut faces that
    /// meet along it, exactly as they met along the edge it came from.
    ///
    /// The eruption's bridge runs are the exception (TOOL-279): the run of a
    /// tool edge lying in the base plane — base on one side, jamb on the
    /// other — separates the jamb from the FLOOR the eruption erupted
    /// through, since the base itself is retired. Its generators are the
    /// eruption's host partner face and the jamb, not the two cut faces.
    fn run_role(&self, edge: EdgeId) -> Option<NameRole> {
        let [first, second] = self.tool.edge_faces[&edge];
        if let Some(eruption) = self.eruption.as_ref() {
            let jamb = if first == eruption.base {
                Some(second)
            } else if second == eruption.base {
                Some(first)
            } else {
                None
            };
            if let Some(jamb) = jamb {
                return NameRole::edge(
                    self.host.face_role(eruption.host_face)?,
                    self.cut_role[&jamb],
                );
            }
        }
        NameRole::edge(self.cut_role[&first], self.cut_role[&second])
    }

    /// The name role of a chord: the host face it lies in and the cut face it
    /// bounds.
    fn chord_role(&self, chord: &Chord) -> Option<NameRole> {
        NameRole::edge(self.host.face_role(chord.face)?, self.cut_role[&chord.tool])
    }

    /// Whether a tool vertex survives: it does when some span of the result
    /// walks it.
    fn keeps(&self, vertex: VertexId) -> bool {
        self.runs
            .values()
            .any(|&(from, to)| from == Node::Kept(vertex) || to == Node::Kept(vertex))
    }

    /// The name role for a surviving tool vertex: the cut roles of the tool
    /// faces meeting there.
    fn tool_vertex_role(&self, faces: &BTreeSet<FaceId>) -> Option<NameRole> {
        let roles: Vec<FaceRole> = faces.iter().map(|face| self.cut_role[face]).collect();
        NameRole::vertex_of(&roles)
    }

    /// Build the result. Every question was answered in [`Cut::plan`], so the
    /// only failures reachable here are builder refusals, which cannot happen
    /// for handles this function itself issued.
    fn build(&self, topo: &mut Topology, feature: FeatureId) -> Result<SolidId, SubtractError> {
        let refused = SubtractError::BuilderRefusedHandle;
        let mut built = Built::default();

        // The host's own entities, copied so the result shares nothing with its
        // operands: a boolean whose result aliased its inputs would make the
        // caller's next edit to either of them a change to both. An eruption
        // retires the edges it consumed whole and trims the ones it broke —
        // the kept stub's far end is a stub vertex minted on the plane.
        for &vertex in &self.host.vertices {
            let entity = topo.vertex(vertex).ok_or(refused)?;
            let (point, name) = (entity.point(), entity.name());
            built.vertices.insert(vertex, topo.add_vertex(point, name));
        }
        for &edge in &self.host.edges {
            let entity = topo.edge(edge).ok_or(refused)?;
            let (start, end) = (entity.start(), entity.end());
            let (curve, name) = (entity.curve().clone(), entity.name());
            let fate = self
                .eruption
                .as_ref()
                .and_then(|eruption| eruption.fates.get(&edge))
                .copied()
                .unwrap_or(Fate::Whole);
            match fate {
                Fate::Whole => {
                    let new = topo
                        .add_edge(built.vertices[&start], built.vertices[&end], curve, name)
                        .ok_or(refused)?;
                    built.edges.insert(edge, new);
                }
                Fate::Gone => {}
                Fate::Trim { keep, point, seam } => {
                    let drop = if keep == start { end } else { start };
                    let name = self.seam_name(seam, feature).ok_or(refused)?;
                    let stub = topo.add_vertex(point, name);
                    let new = topo
                        .add_edge(
                            built.vertices[&keep],
                            stub,
                            Curve::Line(Line3::new(
                                topo.vertex(built.vertices[&keep]).ok_or(refused)?.point(),
                                point,
                            )),
                            name,
                        )
                        .ok_or(refused)?;
                    built.edges.insert(edge, new);
                    built.stubs.insert(drop, stub);
                    built.seams.insert(seam, stub);
                }
                Fate::Split { points, seams } => {
                    // Two stubs survive; the middle is the eruption's. The
                    // built edge map keeps the FIRST stub under the edge's
                    // own id and the second beside it, and the plan's
                    // sentinels resolve to the two seam vertices.
                    let [sentinel_lo, sentinel_hi] = seams;
                    let vertex_a = topo.add_vertex(
                        points[0],
                        self.seam_name(sentinel_lo, feature).ok_or(refused)?,
                    );
                    let vertex_b = topo.add_vertex(
                        points[1],
                        self.seam_name(sentinel_hi, feature).ok_or(refused)?,
                    );
                    let first = topo
                        .add_edge(
                            built.vertices[&start],
                            vertex_a,
                            Curve::Line(Line3::new(
                                topo.vertex(built.vertices[&start]).ok_or(refused)?.point(),
                                points[0],
                            )),
                            name,
                        )
                        .ok_or(refused)?;
                    let second = topo
                        .add_edge(
                            vertex_b,
                            built.vertices[&end],
                            Curve::Line(Line3::new(
                                points[1],
                                topo.vertex(built.vertices[&end]).ok_or(refused)?.point(),
                            )),
                            name,
                        )
                        .ok_or(refused)?;
                    built.edges.insert(edge, first);
                    built.split_seconds.insert(edge, second);
                    built.seams.insert(sentinel_lo, vertex_a);
                    built.seams.insert(sentinel_hi, vertex_b);
                }
            }
        }

        // The tool's surviving corners, renamed: their generators are the cut
        // faces, not the tool's own.
        for (&vertex, faces) in &self.tool.vertex_faces {
            if !self.keeps(vertex) {
                continue;
            }
            let role = self.tool_vertex_role(faces).ok_or(refused)?;
            let point = topo.vertex(vertex).ok_or(refused)?.point();
            let new = topo.add_vertex(point, PersistentName::new(feature, role));
            built.vertices.insert(vertex, new);
        }
        for (index, pierce) in self.pierces.iter().enumerate() {
            // A seam pierce's vertex is the fate assembly's own seam vertex:
            // the corner where the notch chain, the stub and the bridge run
            // meet is ONE vertex, not three at the same point.
            let new = match pierce.seam {
                Some(sentinel) => *built.seams.get(&sentinel).ok_or(refused)?,
                None => {
                    let role = self.pierce_role(pierce).ok_or(refused)?;
                    topo.add_vertex(pierce.point, PersistentName::new(feature, role))
                }
            };
            built.pierces.insert(index, new);
        }

        // The edges born on the cut: the inside part of a tool edge, the chord
        // where a tool face crosses a host face, and the eruption's own spans —
        // a run that never crossed a host face, built by the same rule.
        for (&edge, &(from, to)) in &self.runs {
            let role = self.run_role(edge).ok_or(refused)?;
            let (start, end) = (
                built.node(from).ok_or(refused)?,
                built.node(to).ok_or(refused)?,
            );
            let new = self.line(topo, start, end, PersistentName::new(feature, role))?;
            built.runs.insert(edge, new);
        }
        for (index, chord) in self.chords.iter().enumerate() {
            let role = self.chord_role(chord).ok_or(refused)?;
            let start = built.pierces[&chord.ends[0]];
            let end = built.pierces[&chord.ends[1]];
            let new = self.line(topo, start, end, PersistentName::new(feature, role))?;
            built.chords.insert(index, new);
        }

        // The host's faces, holed where the tool pierced them — and, under an
        // eruption, notched or split into pieces; a face the eruption retired
        // into its neighbour (no piece) is left off the shell it stood on.
        let mut shells: Vec<Vec<FaceId>> = Vec::with_capacity(self.host.shells.len());
        for faces in &self.host.shell_faces {
            let mut built_faces = Vec::with_capacity(faces.len());
            for &face in faces {
                built_faces.extend(self.copy_host_face(topo, face, &built)?);
            }
            shells.push(built_faces);
        }

        // ...and the tool's, trimmed to the host and turned to face the
        // material, which is now on the far side of each of them.
        let mut cut_faces = Vec::new();
        for (face, shape) in self.tool.faces.iter().zip(&self.shapes) {
            match shape {
                Shape::Dropped => {}
                Shape::Whole => cut_faces.push(self.copy_tool_face(topo, *face, feature, &built)?),
                Shape::Trimmed(spans) => {
                    cut_faces.push(self.trimmed_tool_face(topo, *face, feature, spans, &built)?)
                }
            }
        }

        // Nothing cut means the tool is a cavity of its own; anything else
        // means its surviving faces are part of the host's own boundary now. An
        // eruption cuts the host open, so it is never a cavity.
        let cavity = self.pierces.is_empty() && self.eruption.is_none();
        if !cavity {
            shells[0].extend(cut_faces.iter().copied());
        }
        let outer = topo.add_shell(shells[0].clone()).ok_or(refused)?;
        let mut voids = Vec::with_capacity(shells.len());
        for faces in &shells[1..] {
            voids.push(topo.add_shell(faces.clone()).ok_or(refused)?);
        }
        if cavity {
            voids.push(topo.add_shell(cut_faces).ok_or(refused)?);
        }
        topo.add_solid(outer, voids, PersistentName::new(feature, NameRole::Body))
            .ok_or(refused)
    }

    /// A straight edge between two live vertices, taken from their stored points
    /// so the curve's ends *are* its vertices exactly rather than within
    /// tolerance — `extrude`'s `chord`, for its reason.
    fn line(
        &self,
        topo: &mut Topology,
        from: VertexId,
        to: VertexId,
        name: PersistentName,
    ) -> Result<EdgeId, SubtractError> {
        let refused = SubtractError::BuilderRefusedHandle;
        let (Some(a), Some(b)) = (topo.vertex(from), topo.vertex(to)) else {
            return Err(refused);
        };
        let curve = Curve::Line(Line3::new(a.point(), b.point()));
        topo.add_edge(from, to, curve, name).ok_or(refused)
    }

    /// One host face, with its section loops added as holes — and, under an
    /// eruption, its outer loop re-stitched around the edges the eruption
    /// broke or consumed (TOOL-279: the notch, and the split's representable
    /// form). Inner loops never touch the eruption — a hole's edge met by the
    /// base plane is refused in the plan, so they copy exactly. The answer is
    /// one face per surviving piece: empty when every outer edge is gone (the
    /// face retired into its neighbour), more than one when the eruption cut
    /// clean across it (a door splits the wall's underside into the two
    /// pieces beside the opening).
    fn copy_host_face(
        &self,
        topo: &mut Topology,
        face: FaceId,
        built: &Built,
    ) -> Result<Vec<FaceId>, SubtractError> {
        let refused = SubtractError::BuilderRefusedHandle;
        let entity = topo.face(face).ok_or(refused)?;
        let (surface, orientation, name) = (
            entity.surface().clone(),
            entity.orientation(),
            entity.name(),
        );
        let loops: Vec<LoopId> = entity.loops().collect();
        if self.eruption.is_none() {
            let mut copied = Vec::with_capacity(loops.len());
            for loop_id in loops {
                copied.push(copy_loop(topo, loop_id, &built.edges)?);
            }
            let mut inners = copied[1..].to_vec();
            for spans in self.sections.get(&face).into_iter().flatten() {
                inners.push(self.build_loop(topo, spans, built)?);
            }
            return topo
                .add_face(surface, orientation, copied[0], inners, name)
                .map(|face| vec![face])
                .ok_or(refused);
        }
        // A face the eruption does not touch takes the plain copy path even
        // when one is planned elsewhere: the piece walk exists only for the
        // faces whose outer loop the eruption re-shapes.
        let touched = topo
            .edge_loop(loops[0])
            .ok_or(refused)?
            .uses()
            .iter()
            .any(|edge_use| {
                self.eruption
                    .as_ref()
                    .and_then(|eruption| eruption.fates.get(&edge_use.edge()))
                    .is_some_and(|fate| !matches!(fate, Fate::Whole))
            });
        if !touched && !self.sections.contains_key(&face) {
            let mut copied = Vec::with_capacity(loops.len());
            for loop_id in loops {
                copied.push(copy_loop(topo, loop_id, &built.edges)?);
            }
            let mut inners = copied[1..].to_vec();
            for spans in self.sections.get(&face).into_iter().flatten() {
                inners.push(self.build_loop(topo, spans, built)?);
            }
            return topo
                .add_face(surface, orientation, copied[0], inners, name)
                .map(|face| vec![face])
                .ok_or(refused);
        }
        // The outer loop under an eruption, walked as PIECES (TOOL-279). A
        // whole edge keeps its use, a trimmed edge keeps its kept half, a
        // gone edge leaves nothing. A split edge's consumed span breaks the
        // walk: the gap is bridged either by the notch's chord chain on this
        // face (the front and back faces of a door — one piece, the loop
        // detours through the cut) or by a bridge run that lands on another
        // split edge's stub (the wall's underside — which then falls into
        // one piece per component, the representable form of a split). Each
        // stub is walked exactly once across all pieces, which is the walk's
        // termination and its correctness in one set.
        let outer_uses = topo.edge_loop(loops[0]).ok_or(refused)?.uses().to_vec();
        // The two stubs of a split edge as this face walks them, in walk
        // order. A stub's `mouth` is the seam it ENDS at, when it ends at the
        // gap — the stub that instead STARTS there was entered from a bridge,
        // and its gap is the one the bridge just crossed, so it carries none.
        let stubs_of = |edge: EdgeId,
                        orientation: Orientation|
         -> Result<[(EdgeUse, Option<VertexId>); 2], SubtractError> {
            let eruption = self
                .eruption
                .as_ref()
                .ok_or(SubtractError::BuilderRefusedHandle)?;
            let refused = SubtractError::BuilderRefusedHandle;
            let fate = eruption.fates.get(&edge).copied().unwrap_or(Fate::Whole);
            let Fate::Split { seams, .. } = fate else {
                return Err(refused);
            };
            let first = *built.edges.get(&edge).ok_or(refused)?;
            let second = *built.split_seconds.get(&edge).ok_or(refused)?;
            let (mouth_a, mouth_b) = (
                *built.seams.get(&seams[0]).ok_or(refused)?,
                *built.seams.get(&seams[1]).ok_or(refused)?,
            );
            // The use walks the edge in the face's own sense: the built
            // stubs run corner→seam / seam→corner in the edge's direction,
            // so a Forward use ends the first stub at the gap and starts the
            // second there; a Reversed use the other way round.
            Ok(if orientation.is_reversed() {
                [
                    (EdgeUse::new(second, Orientation::Reversed), Some(mouth_b)),
                    (EdgeUse::new(first, Orientation::Reversed), None),
                ]
            } else {
                [
                    (EdgeUse::new(first, Orientation::Forward), Some(mouth_a)),
                    (EdgeUse::new(second, Orientation::Forward), None),
                ]
            })
        };
        let mut pieces: Vec<Vec<EdgeUse>> = Vec::new();
        let mut stubs_walked: BTreeSet<(EdgeId, usize)> = BTreeSet::new();
        let mut at = 0usize;
        while at < outer_uses.len() {
            let edge_use = &outer_uses[at];
            let edge = edge_use.edge();
            let fate = self
                .eruption
                .as_ref()
                .and_then(|eruption| eruption.fates.get(&edge))
                .copied()
                .unwrap_or(Fate::Whole);
            // Start a piece only at an unwalked split stub; anything else is
            // reached by walking, never by starting.
            if !matches!(fate, Fate::Split { .. })
                || stubs_walked.contains(&(edge, 0)) && stubs_walked.contains(&(edge, 1))
            {
                at += 1;
                continue;
            }
            let mut uses: Vec<EdgeUse> = Vec::new();
            let start_index = at;
            let mut index = at;
            // The vertex the piece's own first stub starts at: the walk ends
            // when it comes back to it.
            let mut home: Option<VertexId> = None;
            // The vertex the walk is currently at — the seam a bridge most
            // recently landed on. The stub it meets next must START there.
            let mut at_vertex: Option<VertexId> = None;
            loop {
                let edge_use = &outer_uses[index];
                let edge = edge_use.edge();
                let orientation = edge_use.orientation();
                let fate = self
                    .eruption
                    .as_ref()
                    .and_then(|eruption| eruption.fates.get(&edge))
                    .copied()
                    .unwrap_or(Fate::Whole);
                match fate {
                    Fate::Whole => {
                        uses.push(EdgeUse::new(
                            *built.edges.get(&edge).ok_or(refused)?,
                            orientation,
                        ));
                    }
                    Fate::Gone => {}
                    Fate::Trim { keep, .. } => {
                        let entity = topo.edge(edge).ok_or(refused)?;
                        let kept_end = if orientation.is_reversed() {
                            entity.end() == keep
                        } else {
                            entity.start() == keep
                        };
                        uses.push(EdgeUse::new(
                            *built.edges.get(&edge).ok_or(refused)?,
                            if kept_end {
                                orientation
                            } else {
                                orientation.reversed()
                            },
                        ));
                    }
                    Fate::Split { .. } => {
                        let stubs = stubs_of(edge, orientation)?;
                        // The stub the walk meets: after a bridge, the one
                        // starting at the landing vertex; a fresh piece takes
                        // the first unwalked stub in walk order.
                        let which = match at_vertex {
                            Some(vertex) => [0, 1]
                                .into_iter()
                                .find(|&which| {
                                    let (stub_use, _) = &stubs[which];
                                    topo.edge(stub_use.edge()).is_some_and(|entity| {
                                        let walk_start = if stub_use.orientation().is_reversed() {
                                            entity.end()
                                        } else {
                                            entity.start()
                                        };
                                        walk_start == vertex
                                    })
                                })
                                .ok_or(refused)?,
                            None => {
                                if stubs_walked.contains(&(edge, 0)) {
                                    1
                                } else {
                                    0
                                }
                            }
                        };
                        if stubs_walked.contains(&(edge, which)) {
                            // A stub already walked — the piece would re-walk
                            // it, which is the walk's own end.
                            break;
                        }
                        let (stub_use, mouth) = stubs[which].clone();
                        let stub_start = {
                            let entity = topo.edge(stub_use.edge()).ok_or(refused)?;
                            if stub_use.orientation().is_reversed() {
                                entity.end()
                            } else {
                                entity.start()
                            }
                        };
                        if home.is_none() {
                            home = Some(stub_start);
                        }
                        stubs_walked.insert((edge, which));
                        uses.push(stub_use);
                        // A stub that starts at the gap has no gap of its
                        // own to close: the bridge just crossed it.
                        let Some(mouth) = mouth else {
                            at_vertex = None;
                            index += 1;
                            if index >= outer_uses.len() {
                                index = 0;
                            }
                            continue;
                        };
                        match self.stitch_notch(topo, face, mouth, &mut uses, built)? {
                            Stitch::Detour => {
                                let (other_use, _) = stubs[1 - which].clone();
                                stubs_walked.insert((edge, 1 - which));
                                uses.push(other_use);
                                at_vertex = None;
                            }
                            Stitch::Bridged { landed } => {
                                let (land_edge, _) = landed;
                                let bridge_use = uses.last().ok_or(refused)?.clone();
                                let landing = {
                                    let entity = topo.edge(bridge_use.edge()).ok_or(refused)?;
                                    if bridge_use.orientation().is_reversed() {
                                        entity.start()
                                    } else {
                                        entity.end()
                                    }
                                };
                                if Some(landing) == home {
                                    // The bridge closed the piece at its own
                                    // first corner.
                                    break;
                                }
                                at_vertex = Some(landing);
                                index = self.outer_index(&outer_uses, land_edge).ok_or(refused)?;
                                continue;
                            }
                        }
                    }
                }
                // Advance along the outer loop, wrapping once.
                index += 1;
                if index >= outer_uses.len() {
                    index = 0;
                }
                if index == start_index {
                    break;
                }
                // The walk ends where a bridge already consumed the next
                // stub it would meet.
                let next_edge = outer_uses[index].edge();
                if self.is_split(next_edge)
                    && stubs_walked.contains(&(next_edge, 0))
                    && stubs_walked.contains(&(next_edge, 1))
                {
                    break;
                }
            }
            if !uses.is_empty() {
                pieces.push(uses);
            }
            at = start_index + 1;
        }
        if pieces.is_empty() {
            return Ok(Vec::new());
        }
        let mut built_faces = Vec::with_capacity(pieces.len());
        let mut inners = Vec::with_capacity(loops.len() - 1);
        for loop_id in &loops[1..] {
            inners.push(copy_loop(topo, *loop_id, &built.edges)?);
        }
        for spans in self.sections.get(&face).into_iter().flatten() {
            inners.push(self.build_loop(topo, spans, built)?);
        }
        // The first piece carries the face's holes; the others are the
        // components the eruption split it into, and carry none (a hole met
        // by the base plane was refused in the plan).
        for (index, piece) in pieces.into_iter().enumerate() {
            let outer = topo.add_loop(piece).ok_or(refused)?;
            let holes = if index == 0 {
                std::mem::take(&mut inners)
            } else {
                Vec::new()
            };
            built_faces.push(
                topo.add_face(surface.clone(), orientation, outer, holes, name)
                    .ok_or(refused)?,
            );
        }
        Ok(built_faces)
    }

    /// One tool face that survives entire: same loops, opposite sense.
    ///
    /// The sense is what makes it a wall of the cavity rather than of the tool:
    /// a face normal points away from material, and the material is now outside
    /// the tool. Its loops are **not** rewound — winding is about the surface's
    /// normal, which does not move (`topo/mod.rs`, convention 2), and this is
    /// exactly what `test_shapes::add_prism` does to build a void.
    fn copy_tool_face(
        &self,
        topo: &mut Topology,
        face: FaceId,
        feature: FeatureId,
        built: &Built,
    ) -> Result<FaceId, SubtractError> {
        let refused = SubtractError::BuilderRefusedHandle;
        let entity = topo.face(face).ok_or(refused)?;
        let (surface, orientation) = (entity.surface().clone(), entity.orientation().reversed());
        let loops: Vec<LoopId> = entity.loops().collect();
        let mut copied = Vec::with_capacity(loops.len());
        for loop_id in loops {
            copied.push(copy_loop(topo, loop_id, &built.runs)?);
        }
        let name = self.cut_face_name(feature, face);
        topo.add_face(surface, orientation, copied[0], copied[1..].to_vec(), name)
            .ok_or(refused)
    }

    /// One tool face trimmed to the host: the boundary [`Cut::plan`] assembled,
    /// and the same sense flip as [`Cut::copy_tool_face`].
    fn trimmed_tool_face(
        &self,
        topo: &mut Topology,
        face: FaceId,
        feature: FeatureId,
        spans: &[Span],
        built: &Built,
    ) -> Result<FaceId, SubtractError> {
        let refused = SubtractError::BuilderRefusedHandle;
        let orientation = topo.face(face).ok_or(refused)?.orientation().reversed();
        let surface = topo.face(face).ok_or(refused)?.surface().clone();
        let boundary = self.build_loop(topo, spans, built)?;
        let name = self.cut_face_name(feature, face);
        topo.add_face(surface, orientation, boundary, vec![], name)
            .ok_or(refused)
    }

    /// Bridge one consumed span of this face's outer loop (TOOL-279).
    ///
    /// `mouth` is the seam vertex the walk reached at the gap. Two answers:
    ///
    /// - [`Stitch::Detour`] — the notch's chord chain leaves from this seam
    ///   and returns to the same face (a door's front face): it is appended,
    ///   and the walk continues past the gap it spans.
    /// - [`Stitch::Bridged`] — no chain touches this seam, so the gap is one
    ///   the eruption cut clean across the face: the bridge is the run edge
    ///   whose endpoints are this seam and the seam on the opposite split
    ///   edge (a jamb's bottom run across the wall's underside). The walk
    ///   continues on that edge's stub, which names the landing.
    ///
    /// Both are exact matches — seam vertices and pierce vertices are one,
    /// by construction, so no tolerance enters the build.
    fn stitch_notch(
        &self,
        topo: &mut Topology,
        face: FaceId,
        mouth: VertexId,
        uses: &mut Vec<EdgeUse>,
        built: &Built,
    ) -> Result<Stitch, SubtractError> {
        let refused = SubtractError::BuilderRefusedHandle;
        // The notch chain that leaves this seam, if there is one.
        if let Some(chains) = self.notches.get(&face) {
            for chain in chains {
                let (first, last) = (chain.first().ok_or(refused)?, chain.last().ok_or(refused)?);
                let end_vertex = |span: &Span, which: bool| match *span {
                    Span::Across { from, to, .. } => {
                        built.pierces.get(&(if which { to } else { from })).copied()
                    }
                    _ => None,
                };
                let forward = end_vertex(first, false) == Some(mouth);
                let backward = end_vertex(last, true) == Some(mouth);
                if !forward && !backward {
                    continue;
                }
                let walk: Vec<&Span> = if forward {
                    chain.iter().collect()
                } else {
                    chain.iter().rev().collect()
                };
                for span in walk {
                    let Span::Across { chord, from, to } = *span else {
                        return Err(refused);
                    };
                    let from = if forward { from } else { to };
                    let edge = *built.chords.get(&chord).ok_or(refused)?;
                    let starts_at = topo
                        .edge(edge)
                        .is_some_and(|entity| entity.start() == built.pierces[&from]);
                    uses.push(EdgeUse::new(
                        edge,
                        if starts_at {
                            Orientation::Forward
                        } else {
                            Orientation::Reversed
                        },
                    ));
                }
                return Ok(Stitch::Detour);
            }
        }
        // No chain: the bridge run whose one endpoint is this seam. It is
        // the jamb's bottom run, and its other endpoint is the seam on the
        // opposite split edge — the landing the caller walks on to.
        for (&edge, &built_edge) in &built.runs {
            let entity = topo.edge(built_edge).ok_or(refused)?;
            let (start, end) = (entity.start(), entity.end());
            let (landing, forward) = if start == mouth {
                (end, true)
            } else if end == mouth {
                (start, false)
            } else {
                continue;
            };
            uses.push(EdgeUse::new(
                built_edge,
                if forward {
                    Orientation::Forward
                } else {
                    Orientation::Reversed
                },
            ));
            let landed = self.split_stub_at(topo, landing, built).ok_or(refused)?;
            let _ = edge;
            return Ok(Stitch::Bridged { landed });
        }
        Err(refused)
    }

    /// The split edge whose stub begins at `vertex`, as `(edge, second)` —
    /// `second` says which of the edge's two stubs it is. Used to jump a
    /// bridged walk to the stub it landed on.
    fn split_stub_at(
        &self,
        topo: &Topology,
        vertex: VertexId,
        built: &Built,
    ) -> Option<(EdgeId, bool)> {
        let eruption = self.eruption.as_ref()?;
        for (&edge, fate) in &eruption.fates {
            let Fate::Split { .. } = fate else {
                continue;
            };
            for (built_edge, second) in [
                built.edges.get(&edge).copied(),
                built.split_seconds.get(&edge).copied(),
            ]
            .into_iter()
            .zip([false, true])
            .filter_map(|(edge, second)| edge.map(|edge| (edge, second)))
            {
                let entity = topo.edge(built_edge)?;
                if entity.start() == vertex || entity.end() == vertex {
                    return Some((edge, second));
                }
            }
        }
        None
    }

    /// Whether an edge's fate is [`Fate::Split`] — the piece walk's own
    /// question, asked of every use it advances past.
    fn is_split(&self, edge: EdgeId) -> bool {
        self.eruption
            .as_ref()
            .and_then(|eruption| eruption.fates.get(&edge))
            .is_some_and(|fate| matches!(fate, Fate::Split { .. }))
    }

    /// The position of `edge`'s use in `outer_uses` — the index a bridged
    /// walk jumps to.
    fn outer_index(&self, outer_uses: &[EdgeUse], edge: EdgeId) -> Option<usize> {
        outer_uses
            .iter()
            .position(|edge_use| edge_use.edge() == edge)
    }

    /// A loop over spans, each walked in the direction the assembly recorded.
    fn build_loop(
        &self,
        topo: &mut Topology,
        spans: &[Span],
        built: &Built,
    ) -> Result<LoopId, SubtractError> {
        let refused = SubtractError::BuilderRefusedHandle;
        let mut uses = Vec::with_capacity(spans.len());
        for span in spans {
            let (edge, forward) = match *span {
                Span::Along { edge, from, to } => {
                    // A stub of a host edge the eruption consumed: it lives
                    // in `built.edges` (the first stub) or `split_seconds`
                    // (the second of a split edge) — never in `runs`, which
                    // is a tool edge's map. The span's sentinel end names
                    // the seam it reaches, which decides which stub it is.
                    let host_stub = self.eruption.is_some() && !self.runs.contains_key(&edge);
                    if host_stub {
                        let seam_node = match (from, to) {
                            (Node::Kept(_), Node::Kept(sentinel)) => sentinel,
                            _ => return Err(SubtractError::BuilderRefusedHandle),
                        };
                        let seam = built.seams.get(&seam_node).ok_or(refused)?;
                        let first = built.edges.get(&edge).ok_or(refused)?;
                        if topo
                            .edge(*first)
                            .is_some_and(|entity| entity.start() == *seam || entity.end() == *seam)
                        {
                            (*first, true)
                        } else {
                            let second = built.split_seconds.get(&edge).ok_or(refused)?;
                            (*second, true)
                        }
                    } else {
                        let (start, _) = self.runs[&edge];
                        (built.runs[&edge], from == start)
                    }
                }
                Span::Across { chord, from, .. } => {
                    (built.chords[&chord], from == self.chords[chord].ends[0])
                }
            };
            uses.push(EdgeUse::new(
                edge,
                if forward {
                    Orientation::Forward
                } else {
                    Orientation::Reversed
                },
            ));
        }
        topo.add_loop(uses).ok_or(refused)
    }
}

impl Body {
    /// The name role of one of this body's faces.
    fn role(&self, face: FaceId) -> NameRole {
        self.roles[&face]
    }

    /// The [`FaceRole`] of one of this body's faces, if it has one.
    fn face_role(&self, face: FaceId) -> Option<FaceRole> {
        match self.role(face) {
            NameRole::Face(role) => Some(role),
            _ => None,
        }
    }
}

/// Everything [`Cut::build`] has created so far, so a later step can find the
/// entity a plan step names.
#[derive(Default)]
struct Built {
    /// Host and tool vertices alike, by the id they had in their operand.
    vertices: BTreeMap<VertexId, VertexId>,
    /// Host edges, by the id they had in the host.
    edges: BTreeMap<EdgeId, EdgeId>,
    /// The vertex built for each pierce, by index.
    pierces: BTreeMap<usize, VertexId>,
    /// The edge built for each tool edge's inside run.
    runs: BTreeMap<EdgeId, EdgeId>,
    /// The edge built for each chord, by index.
    chords: BTreeMap<usize, EdgeId>,
    /// The stub vertex minted for each dropped endpoint of a trimmed host
    /// edge — and, for a split edge, the seam vertex nearest each original
    /// corner, keyed by that corner.
    stubs: BTreeMap<VertexId, VertexId>,
    /// The second stub edge of a split host edge (the first lives in
    /// `edges`): from the far seam vertex to the edge's own end corner.
    split_seconds: BTreeMap<EdgeId, EdgeId>,
    /// Every minted seam vertex by its plan-time sentinel id.
    seams: BTreeMap<VertexId, VertexId>,
}

impl Built {
    /// The vertex a node refers to. A seam sentinel is a `Node::Kept` whose id
    /// no operand carries; it resolves through `seams`, then `stubs`.
    fn node(&self, node: Node) -> Option<VertexId> {
        match node {
            Node::Kept(vertex) => self
                .vertices
                .get(&vertex)
                .or_else(|| self.seams.get(&vertex))
                .or_else(|| self.stubs.get(&vertex))
                .copied(),
            Node::Pierce(index) => self.pierces.get(&index).copied(),
        }
    }
}

/// Copy one loop, mapping every edge through `edges` and keeping each use's
/// sense.
fn copy_loop(
    topo: &mut Topology,
    loop_id: LoopId,
    edges: &BTreeMap<EdgeId, EdgeId>,
) -> Result<LoopId, SubtractError> {
    let refused = SubtractError::BuilderRefusedHandle;
    let uses: Vec<EdgeUse> = topo
        .edge_loop(loop_id)
        .ok_or(refused)?
        .uses()
        .iter()
        .map(|u| Some(EdgeUse::new(*edges.get(&u.edge())?, u.orientation())))
        .collect::<Option<_>>()
        .ok_or(refused)?;
    topo.add_loop(uses).ok_or(refused)
}

/// Axis-aligned bounds of a face's rings.
fn bounds_of(rings: &[Vec<DVec3>]) -> (DVec3, DVec3) {
    let mut min = DVec3::splat(f64::INFINITY);
    let mut max = DVec3::splat(f64::NEG_INFINITY);
    for point in rings.iter().flatten() {
        min = min.min(*point);
        max = max.max(*point);
    }
    (min, max)
}

/// Whether two boxes come within `margin` of each other on every axis.
fn boxes_meet((min_a, max_a): (DVec3, DVec3), (min_b, max_b): (DVec3, DVec3), margin: f64) -> bool {
    (0..3).all(|axis| max_a[axis] + margin >= min_b[axis] && max_b[axis] + margin >= min_a[axis])
}

/// An orthonormal pair spanning the plane with unit `normal`, ordered so that
/// `right.cross(up) == normal`.
///
/// `pub(crate)` for `section`, which flattens a face's rings into the frame the
/// way [`Body::covers`] does.
pub(crate) fn frame(normal: DVec3) -> Option<(DVec3, DVec3)> {
    let normal = unit(normal)?;
    let axis = if normal.x.abs() < 0.9 {
        DVec3::X
    } else {
        DVec3::Y
    };
    let right = unit(axis.cross(normal))?;
    let up = normal.cross(right);
    up.is_finite().then_some((right, up))
}

/// Project a ring into a 2D frame.
///
/// `pub(crate)` for `section`, beside [`frame`].
pub(crate) fn flatten(ring: &[DVec3], flat: impl Fn(DVec3) -> DVec2) -> Vec<DVec2> {
    ring.iter().map(|&p| flat(p)).collect()
}

/// Where `p` sits relative to the 2D ring: this module's name for the one shared
/// signed-angle-sum predicate,
/// [`geom::contain::ring_contains`](crate::kernel::geom::contain::ring_contains),
/// which `TOOL-322` merged this copy into. The band, the two-pass order that
/// keeps every `atan2` term clear of its singularity, and the degenerate-ring
/// guard this copy contributed to the merge all live there.
///
/// `pub(crate)` for `section`, whose grazing check is exactly the band check —
/// and it imports this name, beside [`frame`] and [`Body`], rather than reaching
/// into `geom` itself, because what `section` wants is *the predicate this
/// module's [`Body::covers`] uses*, not a second opinion about a ring.
///
/// The ring is read as its **chord polygon**: an arc bulging across a boundary
/// between corners is invisible to this predicate — an arc-serving caller must
/// build `FlatEdge::Arc` first (the preconditions checklist at
/// [`kernel::geom::intersect`](crate::kernel::geom::intersect)).
pub(crate) fn ring_contains(ring: &[DVec2], p: DVec2, tol: &Tolerance) -> Containment {
    contain::ring_contains(ring, p, tol)
}

/// No face of one solid may lie in the plane of an overlapping face of the
/// other.
///
/// `except` is TOOL-279's decided pair: the eruption's base against the host
/// face whose plane it shares. That pair's overlap question is answered by
/// the eruption itself — strictly outside, ring against ring — so the band
/// check here, which could only call it undecidable, is told the decision.
fn check_coplanar_except(
    host: &Body,
    tool: &Body,
    tol: &Tolerance,
    except: Option<FaceId>,
) -> Result<(), SubtractError> {
    for &face in &host.faces {
        let plane = host.plane(face);
        let normal = plane.normal(0.0, 0.0);
        for &other in &tool.faces {
            if Some(other) == except {
                continue;
            }
            if !boxes_meet(host.bounds[&face], tool.bounds[&other], tol.join()) {
                continue;
            }
            if !tol.parallel(normal, tool.plane(other).normal(0.0, 0.0)) {
                continue;
            }
            let distance = tool.rings[&other]
                .iter()
                .flatten()
                .map(|&p| plane.signed_distance(p).abs())
                .fold(0.0, f64::max);
            if distance <= tol.join() {
                return Err(SubtractError::CoplanarFaces {
                    host: face,
                    tool: other,
                    distance,
                });
            }
        }
    }
    Ok(())
}

/// Which of `probe`'s vertices lie in `container`'s material.
fn classify(
    topo: &Topology,
    container: &Body,
    probe: &Body,
    tol: &Tolerance,
) -> Result<BTreeMap<VertexId, bool>, SubtractError> {
    probe
        .vertices
        .iter()
        .map(|&vertex| {
            let point = topo
                .vertex(vertex)
                .ok_or(SubtractError::Malformed(probe.solid))?
                .point();
            let inside = container
                .holds(topo, point, tol)
                .ok_or(SubtractError::Indeterminate { vertex })?;
            Ok((vertex, inside))
        })
        .collect()
}

/// Where a segment crosses a face's plane, and whether that point is on the
/// face.
///
/// `Ok(None)` is "cleanly clear of it"; the two error arms are the two ways the
/// question has no answer, and both are refusals rather than guesses.
///
/// `pub(crate)` for `section`: a section cut is an edge/plane crossing against
/// the same trimmed faces, and the two ops must agree on the grazing band to
/// the last bit — this is the shared predicate, not a copy of it.
pub(crate) fn crossing(
    body: &Body,
    face: FaceId,
    edge: EdgeId,
    segment: (DVec3, DVec3),
    tol: &Tolerance,
) -> Result<Option<(f64, DVec3)>, SubtractError> {
    crossing_decided(body, face, edge, segment, tol, &|_| false)
}

/// [`crossing`] with one caller's decision beside the band: `clear` names
/// the points where an in-band or boundary-indeterminate contact is *known*
/// to be outside the face — TOOL-279's eruption base boundary is the one
/// place that is measured rather than guessed, and it is passed in by the
/// caller that measured it. The band rule itself is unchanged for every
/// other point.
fn crossing_decided(
    body: &Body,
    face: FaceId,
    edge: EdgeId,
    segment: (DVec3, DVec3),
    tol: &Tolerance,
    clear: &dyn Fn(DVec3) -> bool,
) -> Result<Option<(f64, DVec3)>, SubtractError> {
    let plane = body.plane(face);
    let (near, far) = (
        plane.signed_distance(segment.0),
        plane.signed_distance(segment.1),
    );
    if !near.is_finite() || !far.is_finite() {
        return Err(SubtractError::Grazing {
            edge,
            face,
            distance: f64::NAN,
        });
    }
    // An endpoint in the plane's band is only a problem if it is also on the
    // face; a tool corner level with a wall's plane but metres to one side is
    // ordinary.
    for (distance, point) in [(near, segment.0), (far, segment.1)] {
        if distance.abs() <= tol.join() {
            return match body.covers(face, point, tol) {
                Containment::Outside => Ok(None),
                Containment::Inside => Err(SubtractError::Grazing {
                    edge,
                    face,
                    distance,
                }),
                // `clear` is measured, never guessed: it names the one
                // boundary a caller decided exactly, so the undecidable
                // answer there becomes the decided one — clear, not inside.
                Containment::Indeterminate { distance } => {
                    if clear(point) {
                        Ok(None)
                    } else {
                        Err(SubtractError::Grazing {
                            edge,
                            face,
                            distance,
                        })
                    }
                }
            };
        }
    }
    if (near > 0.0) == (far > 0.0) {
        return Ok(None);
    }
    let at = near / (near - far);
    let point = segment.0 + (segment.1 - segment.0) * at;
    match body.covers(face, point, tol) {
        Containment::Outside => Ok(None),
        Containment::Inside => Ok(Some((at, point))),
        Containment::Indeterminate { distance } => {
            if clear(point) {
                // A crossing measured onto the eruption's own boundary is
                // not a pierce: it is the corner where two decided contacts
                // meet, and the eruption's own assembly walks it.
                Ok(None)
            } else {
                Err(SubtractError::Grazing {
                    edge,
                    face,
                    distance,
                })
            }
        }
    }
}

/// The two endpoints of an edge, in its own direction.
fn segment_of(
    topo: &Topology,
    edge: EdgeId,
    solid: SolidId,
) -> Result<(DVec3, DVec3), SubtractError> {
    let malformed = SubtractError::Malformed(solid);
    let entity = topo.edge(edge).ok_or(malformed)?;
    let start = topo.vertex(entity.start()).ok_or(malformed)?.point();
    let end = topo.vertex(entity.end()).ok_or(malformed)?.point();
    Ok((start, end))
}

/// TOOL-279's half of the plan: the eruption's base face, the host edges it
/// breaks and the stubs they keep, and the spans that close its neighbours.
///
/// An eruption is the one accepted configuration outside the pierce family —
/// see the module header. Everything about it is decided against the tool's
/// *boundary*, never its interior, which is what keeps it free of the grazing
/// band: a contact that lands within [`Tolerance::join`] of the base's rings
/// is not an eruption at all, and the family checks refuse it as they always
/// did.
struct Eruption {
    /// The tool's base face — the one glued to the host's underside.
    base: FaceId,
    /// The host face the base lies coplanar with — the floor the eruption
    /// erupted through. Retired in the result, but its role names the seam
    /// vertices and bridge runs born on it.
    host_face: FaceId,
    /// Every host edge's fate, keyed over all of them so `Cut` stores the map
    /// whole.
    fates: BTreeMap<EdgeId, Fate>,
    /// The stub halves of the host edges the eruption consumed, as the
    /// trimmed tool faces walk them: from the kept corner to the seam point,
    /// or between the two seam points of a split edge. Each is a
    /// [`Span::Along`] whose edge is the host's own — the one place a span
    /// carries an edge the tool does not own. A sentinel endpoint names a
    /// seam vertex the build mints, through [`Built::stubs`].
    stubs: Vec<Span>,
    /// The base's outer loop, walked in the base face's own direction. Its
    /// edges are whole and outside; they become [`Span::Erupt`] spans.
    base_walk: Vec<(EdgeId, VertexId, VertexId)>,
}

impl Eruption {
    /// The measured decision an eruption hands the family's band checks: a
    /// point within `join` of the base's outer ring is *on the boundary*,
    /// which the eruption measured exactly — there, and only there, the
    /// undecidable answer becomes clear. Nowhere else is touched.
    fn on_base_boundary(tool: &Body, base: FaceId, p: DVec3, tol: &Tolerance) -> bool {
        let plane = tool.plane(base);
        let Some((right, up)) = frame(plane.normal(0.0, 0.0)) else {
            return false;
        };
        let origin = plane.origin();
        let flat = |q: DVec3| DVec2::new((q - origin).dot(right), (q - origin).dot(up));
        let point = flat(p);
        let ring = flatten(&tool.rings[&base][0], flat);
        ring.iter().enumerate().any(|(index, &from)| {
            segment_distance(from, ring[(index + 1) % ring.len()], point) <= tol.join()
        })
    }
}

/// Mint the `index`-th seam sentinel [`VertexId`].
fn seam_sentinel(index: usize) -> VertexId {
    VertexId::from_entity(EntityId::new(u32::MAX - index as u32 - 1, 0))
}

impl Eruption {
    /// Recognise the eruption configuration, or say there is none.
    ///
    /// `Ok(None)` is the ordinary answer — every contact the pierce family
    /// reads, this module never ran. The errors are the configuration half-
    /// recognised: coplanar-overlapping, decided-inside, and hole-carrying
    /// cases belong to the family checks and surface as their refusals
    /// unchanged.
    fn detect(
        topo: &Topology,
        host: &Body,
        tool: &Body,
        tol: &Tolerance,
        tool_inside: &mut BTreeMap<VertexId, bool>,
    ) -> Result<Option<Self>, SubtractError> {
        let malformed = SubtractError::Malformed(tool.solid);
        for &face in &tool.faces {
            let plane = tool.plane(face);
            // The outward sense: which side of the plane holds the tool's
            // material. The face's normal points away from it, so the tool's
            // other vertices sit on the negative side.
            let inside_side = tool.rings[&face]
                .iter()
                .flatten()
                .chain(tool.points.values())
                .map(|&p| plane.signed_distance(p))
                .find(|distance| distance.abs() > tol.join());
            let Some(inside_side) = inside_side else {
                continue;
            };
            // The host's own base: a face whose plane this one matches. The
            // tool's material side must face INTO the host — the eruption is
            // the tool's underside, so its material rises to meet the host's;
            // a face whose material points away (the tool's top) is skipped.
            if inside_side < 0.0 {
                continue;
            }
            let partner = host.faces.iter().copied().find(|&other| {
                tol.parallel(plane.normal(0.0, 0.0), host.plane(other).normal(0.0, 0.0))
                    && host.rings[&other]
                        .iter()
                        .flatten()
                        .all(|&p| plane.signed_distance(p).abs() <= tol.join())
            });
            let Some(host_face) = partner else {
                continue;
            };

            // Recognised: the base lies in a host face's plane, material on
            // the far side. The coplanar-overlap and hole refusals are this
            // configuration's own, in the family's vocabulary — anything
            // decided against the boundary stays with the family checks. The
            // pair itself is exempt from `check_coplanar`: the eruption
            // decides the overlap question against the base's rings, which is
            // the same decision, made once.
            if !host.rings[&host_face][1..].is_empty() {
                return Err(SubtractError::EruptionIntoHole { face: host_face });
            }
            // Overlap is undecidable coplanarity: a base corner inside the
            // host face, or a host corner inside the base. Both surfaces are
            // trimmed, so a point strictly inside either says the planes share
            // area, which is `CoplanarFaces`' own meaning.
            for ring in &tool.rings[&face] {
                for &p in ring {
                    if host.covers(host_face, p, tol) == Containment::Inside {
                        return Err(SubtractError::CoplanarFaces {
                            host: host_face,
                            tool: face,
                            distance: 0.0,
                        });
                    }
                }
            }
            for ring in &host.rings[&host_face] {
                for &p in ring {
                    if tool.covers(face, p, tol) == Containment::Inside {
                        return Err(SubtractError::CoplanarFaces {
                            host: host_face,
                            tool: face,
                            distance: 0.0,
                        });
                    }
                }
            }
            // The eruption breaks THROUGH the partner face, so base and
            // partner must share a boundary span — their rings cross. With no
            // crossing this is a merely coplanar neighbour — a window's sill
            // face lying in the plane of an earlier opening's jamb — which
            // the ordinary pierce family handles, not this row.
            let Some((right, up)) = frame(plane.normal(0.0, 0.0)) else {
                continue;
            };
            let origin = plane.origin();
            let flat = |q: DVec3| DVec2::new((q - origin).dot(right), (q - origin).dot(up));
            let base_ring = flatten(&tool.rings[&face][0], flat);
            let host_ring = flatten(&host.rings[&host_face][0], flat);
            let rings_cross = base_ring.iter().enumerate().any(|(i, &a0)| {
                let a1 = base_ring[(i + 1) % base_ring.len()];
                let a = Line2::new(a0, a1);
                host_ring.iter().enumerate().any(|(j, &b0)| {
                    let b1 = host_ring[(j + 1) % host_ring.len()];
                    segments_cross(a, Line2::new(b0, b1), tol) == Crossing::Crosses
                })
            });
            if !rings_cross {
                continue;
            }
            // A base corner strictly inside the host is a tool vertex in the
            // material: the family's own containment refusal (`classify` does
            // not reach it, since the plane band masks it there — detect
            // records its answer for the map the family checks then read).
            for ring in &tool.rings[&face] {
                for &p in ring {
                    if host.holds(topo, p, tol) == Some(true) {
                        return Err(SubtractError::Malformed(host.solid));
                    }
                }
            }

            // Decided. The base's corners are OUTSIDE for the family's
            // containment map — they were never in the band by the covers
            // checks above (an in-band corner would already have answered
            // `Indeterminate`, and the errors refuse only `Inside`).
            let entity = topo.face(face).ok_or(malformed)?;
            let uses = topo.edge_loop(entity.outer()).ok_or(malformed)?.uses();
            let mut base_walk = Vec::with_capacity(uses.len());
            for edge_use in uses {
                let edge = topo.edge(edge_use.edge()).ok_or(malformed)?;
                let (mut from, mut to) = (edge.start(), edge.end());
                if edge_use.orientation().is_reversed() {
                    std::mem::swap(&mut from, &mut to);
                }
                base_walk.push((edge_use.edge(), from, to));
                tool_inside.insert(from, false);
                tool_inside.insert(to, false);
            }
            // The rest of the tool's vertices are decided against the host
            // exactly: above the base plane strictly, so `holds` answers
            // without the band. A refusal there is the family's own
            // `Indeterminate`, with the vertex named.
            for (&vertex, &point) in &tool.points {
                if tool_inside.contains_key(&vertex) {
                    continue;
                }
                let inside = host
                    .holds(topo, point, tol)
                    .ok_or(SubtractError::Indeterminate { vertex })?;
                tool_inside.insert(vertex, inside);
            }

            // Every host edge the eruption touches, and what becomes of it.
            // The plane an edge crosses once is a `Trim`; an edge lying in
            // the plane with an interior span under the base is a `Split`
            // (the door's own case — the bottom edges of the wall under the
            // opening); both plane points land exactly on the base's own
            // boundary, decided against the ring — inside it is the
            // tool-meets-edge-interior split the family still refuses, and
            // within the band is not this row's to guess.
            let flat_frame = frame(plane.normal(0.0, 0.0));
            let base_rings = &tool.rings[&face];
            let mut fates: BTreeMap<EdgeId, Fate> =
                host.edges.iter().map(|&edge| (edge, Fate::Whole)).collect();
            let mut stubs = Vec::new();
            let mut seams = 0usize;
            for &edge in &host.edges {
                let entity = topo
                    .edge(edge)
                    .ok_or(SubtractError::Malformed(host.solid))?;
                let (start, end) = (entity.start(), entity.end());
                let a = host.points[&start];
                let b = host.points[&end];
                let near = plane.signed_distance(a);
                let far = plane.signed_distance(b);
                if !near.is_finite() || !far.is_finite() {
                    continue;
                }
                if near.abs() > tol.join() && far.abs() > tol.join() {
                    continue;
                }
                let Some((right, up)) = flat_frame else {
                    return Err(SubtractError::Malformed(tool.solid));
                };
                let origin = plane.origin();
                let flat = |q: DVec3| DVec2::new((q - origin).dot(right), (q - origin).dot(up));
                let ring2 = flatten(&base_rings[0], flat);
                // Where a 3D point on the edge lands against the base's own
                // ring: strictly inside is the refused split, in-band is
                // undecidable, outside-or-on-boundary is the eruption. The
                // band test is `ring_contains`'s own; the boundary-on case
                // is the distance being within `join` while the angle sum
                // says outside, which the three-valued answer separates.
                // Where a 3D point on the edge lands against the base's own
                // ring: strictly inside is the refused split; ON the ring —
                // `Indeterminate`, the band the boundary lives in by
                // construction — is the eruption's own measured contact;
                // strictly outside is not this edge's to re-shape.
                let on_base = |p: DVec3| -> Result<Option<bool>, SubtractError> {
                    match ring_contains(&ring2, flat(p), tol) {
                        Containment::Inside => Err(SubtractError::HostCut { edge, face }),
                        Containment::Indeterminate { .. } => Ok(Some(true)),
                        Containment::Outside => Ok(None),
                    }
                };
                // The winding of the base ring in this frame, once: a
                // corner's boundary side is measured against it.
                let ring_winding: f64 = {
                    let mut twice = 0.0;
                    for (index, &from) in ring2.iter().enumerate() {
                        let to = ring2[(index + 1) % ring2.len()];
                        twice += from.perp_dot(to);
                    }
                    twice
                };
                let in_band = (near.abs() <= tol.join(), far.abs() <= tol.join());
                match in_band {
                    (false, false) => continue,
                    (true, true) => {
                        // Lying in the plane: the consumed span is the part
                        // of the edge under the base, bounded where the
                        // base's boundary crosses the edge — exactly, since
                        // both are straight. Parameterise the edge from its
                        // own start; measure every ring segment's side
                        // against the edge's direction, and keep the
                        // transitions. The ring's winding decides which side
                        // is inside.
                        let direction = b - a;
                        let length2 = direction.length_squared();
                        if length2 <= 0.0 || !length2.is_finite() {
                            return Err(SubtractError::Malformed(host.solid));
                        }
                        let edge2 = Line2::new(flat(a), flat(b));
                        // The transitions are symmetric — they bound the
                        // consumed span from either side — so the ring's
                        // winding never needs to say which side is inside.
                        let _ = ring_winding;
                        let mut transitions: Vec<f64> = Vec::new();
                        for (index, &from) in ring2.iter().enumerate() {
                            let to = ring2[(index + 1) % ring2.len()];
                            let side_a = side_distance(Line2::new(from, to), edge2.start);
                            let side_b = side_distance(Line2::new(from, to), edge2.end);
                            if !side_a.is_finite() || !side_b.is_finite() {
                                continue;
                            }
                            // The ring segment's own crossing with the edge's
                            // carrier: both ends on one side, decided, means
                            // no transition here; in-band means the ring
                            // touches the edge, which is the eruption's own
                            // corner shape and lands exactly on it.
                            if side_a.abs() <= tol.join() && side_b.abs() <= tol.join() {
                                continue;
                            }
                            if (side_a > tol.join()) == (side_b > tol.join())
                                && (side_a < -tol.join()) == (side_b < -tol.join())
                            {
                                continue;
                            }
                            // Where along the edge the side changes, from the
                            // two distances — linear, exact for straight edges.
                            let t = side_a / (side_a - side_b);
                            if !t.is_finite() || t < -tol.join() || t > 1.0 + tol.join() {
                                continue;
                            }
                            transitions.push(t.clamp(0.0, 1.0));
                        }
                        transitions.sort_by(f64::total_cmp);
                        transitions.dedup_by(|lo, hi| (*hi - *lo).abs() <= tol.join());
                        // The base may swallow the edge whole (no transition:
                        // the midpoint test decides), miss it (also none), or
                        // consume one interior span — the door's own shape.
                        // More than one span is outside this row.
                        if transitions.is_empty() {
                            let mid = a + direction * 0.5;
                            match ring_contains(&ring2, flat(mid), tol) {
                                Containment::Inside => {
                                    fates.insert(edge, Fate::Gone);
                                }
                                Containment::Indeterminate { .. } => {
                                    return Err(SubtractError::Grazing {
                                        edge,
                                        face,
                                        distance: 0.0,
                                    })
                                }
                                Containment::Outside => {}
                            }
                            continue;
                        }
                        let [lo, hi] = transitions.as_slice() else {
                            continue;
                        };
                        let (lo, hi) = (*lo, *hi);
                        if lo <= tol.join() && hi >= 1.0 - tol.join() {
                            fates.insert(edge, Fate::Gone);
                            continue;
                        }
                        if lo <= tol.join() || hi >= 1.0 - tol.join() {
                            // The span reaches an endpoint: it is the Trim
                            // shape, which the one-crossing arm below could
                            // not see with both ends banded.
                            continue;
                        }
                        let pa = a + direction * lo;
                        let pb = a + direction * hi;
                        // The span ends must sit ON the base's boundary —
                        // never inside it, which is the refused split, and
                        // never in the band, which is undecidable.
                        if on_base(pa)? != Some(true) || on_base(pb)? != Some(true) {
                            continue;
                        }
                        let sentinel_lo = seam_sentinel(seams);
                        seams += 1;
                        let sentinel_hi = seam_sentinel(seams);
                        seams += 1;
                        fates.insert(
                            edge,
                            Fate::Split {
                                points: [pa, pb],
                                seams: [sentinel_lo, sentinel_hi],
                            },
                        );
                        stubs.push(Span::Along {
                            edge,
                            from: Node::Kept(start),
                            to: Node::Kept(sentinel_lo),
                        });
                        stubs.push(Span::Along {
                            edge,
                            from: Node::Kept(sentinel_hi),
                            to: Node::Kept(end),
                        });
                    }
                    (true, false) | (false, true) => {
                        // Crossed once: the crossing parameter along the
                        // edge, from the banded end's own plane distance.
                        let at = near / (near - far);
                        if !(-tol.join()..=1.0 + tol.join()).contains(&at) || !at.is_finite() {
                            continue;
                        }
                        let point = a + (b - a) * at;
                        // Only a crossing decided exactly ON the base's
                        // boundary is the eruption's: inside is the refused
                        // split (`on_base` errors), and in the band or clear
                        // of the ring is not this row's to re-shape — the
                        // edge stays `Whole` and the family checks read it.
                        if on_base(point)? != Some(true) {
                            continue;
                        }
                        let keep = if in_band.0 { end } else { start };
                        let sentinel = seam_sentinel(seams);
                        seams += 1;
                        fates.insert(
                            edge,
                            Fate::Trim {
                                keep,
                                point,
                                seam: sentinel,
                            },
                        );
                        stubs.push(Span::Along {
                            edge,
                            from: Node::Kept(keep),
                            to: Node::Kept(sentinel),
                        });
                    }
                }
            }
            return Ok(Some(Self {
                base: face,
                host_face,
                fates,
                stubs,
                base_walk,
            }));
        }
        Ok(None)
    }
}

/// No edge of the host may enter the tool. Under an eruption the band rule
/// relaxes in one decided place: a host edge whose endpoint sits in a tool
/// face's band is clear when that endpoint lies on the eruption base's own
/// boundary — the door's jamb faces are exactly there, by construction, and
/// the eruption measured it.
fn check_host_edges_eruption(
    topo: &Topology,
    host: &Body,
    tool: &Body,
    tol: &Tolerance,
    eruption: Option<&Eruption>,
) -> Result<(), SubtractError> {
    for &edge in &host.edges {
        let segment = segment_of(topo, edge, host.solid)?;
        for &face in &tool.faces {
            let crossed = match eruption {
                Some(eruption) if face != eruption.base => {
                    crossing_decided(tool, face, edge, segment, tol, &|point| {
                        Eruption::on_base_boundary(tool, eruption.base, point, tol)
                    })?
                }
                Some(eruption) if face == eruption.base => {
                    // The base's own plane is the host's underside: every host
                    // edge meeting it was measured in `Eruption::detect`.
                    None
                }
                _ => crossing(tool, face, edge, segment, tol)?,
            };
            if crossed.is_some() {
                return Err(SubtractError::HostCut { edge, face });
            }
        }
    }
    Ok(())
}

/// Every point where a tool edge crosses a host face. Under an eruption the
/// tool's bottom edges meet the host's large faces exactly at the eruption's
/// boundary corners — measured, so the band there answers clear rather than
/// undecidable.
fn find_pierces(
    topo: &Topology,
    host: &Body,
    tool: &Body,
    tol: &Tolerance,
    eruption: Option<&Eruption>,
) -> Result<Vec<Pierce>, SubtractError> {
    let mut pierces = Vec::new();
    for &edge in &tool.edges {
        let segment = segment_of(topo, edge, tool.solid)?;
        for &face in &host.faces {
            let crossed = match eruption {
                Some(eruption) => crossing_decided(host, face, edge, segment, tol, &|point| {
                    Eruption::on_base_boundary(tool, eruption.base, point, tol)
                })?,
                None => crossing(host, face, edge, segment, tol)?,
            };
            let Some((at, point)) = crossed else {
                continue;
            };
            if host.shell_of[&face] > 0 {
                return Err(SubtractError::PiercedVoid { face });
            }
            pierces.push(Pierce {
                edge,
                face,
                at,
                point,
                seam: None,
            });
        }
    }
    // The eruption's seams: a tool edge lying in the base plane meets a host
    // face exactly where the base's boundary crosses that face — the notch's
    // two corners. `crossing` cannot see them (the edge never crosses the
    // plane), so they are measured here, straight from the fates — one
    // pierce per seam, never one per stub that shares it.
    if let Some(eruption) = eruption {
        let mut recorded: BTreeSet<(VertexId, FaceId)> = BTreeSet::new();
        for span in &eruption.stubs {
            let Span::Along {
                edge: host_edge,
                from,
                to,
            } = *span
            else {
                continue;
            };
            // The seam is the stub's sentinel end — `to` for the stub that
            // reaches the gap, `from` for the stub that leaves it.
            let sentinel = match (from, to) {
                (Node::Kept(vertex), Node::Kept(_)) if !host.points.contains_key(&vertex) => vertex,
                (Node::Kept(_), Node::Kept(vertex)) if !host.points.contains_key(&vertex) => vertex,
                _ => continue,
            };
            let Some(fate) = eruption.fates.get(&host_edge) else {
                continue;
            };
            let (point, host_faces) = match fate {
                Fate::Trim { point, seam, .. } if *seam == sentinel => {
                    (*point, host.edge_faces[&host_edge])
                }
                Fate::Split { points, seams } if seams.contains(&sentinel) => {
                    let index = if seams[0] == sentinel { 0 } else { 1 };
                    (points[index], host.edge_faces[&host_edge])
                }
                _ => continue,
            };
            // The seam pierce belongs to the host face the notch opens — the
            // one whose plane is NOT the base's (the base's partner is the
            // floor the eruption erupted through).
            for face in host_faces {
                if host.rings[&face]
                    .iter()
                    .flatten()
                    .all(|&p| tool.plane(eruption.base).signed_distance(p).abs() <= tol.join())
                {
                    continue;
                }
                // Which tool edge made this corner: the base-ring edge whose
                // span covers the seam point — the jamb's bottom edge. The
                // pierce's `at` is the parameter along it, exactly as a
                // crossing would have measured.
                let tool_edge = eruption
                    .base_walk
                    .iter()
                    .map(|(edge, _, _)| *edge)
                    .find_map(|candidate| {
                        let entity = topo.edge(candidate)?;
                        let a = topo.vertex(entity.start())?.point();
                        let b = topo.vertex(entity.end())?.point();
                        let along = b - a;
                        let length2 = along.length_squared();
                        if length2 <= 0.0 {
                            return None;
                        }
                        let t = (point - a).dot(along) / length2;
                        if !(-tol.join()..=1.0 + tol.join()).contains(&t)
                            || (a + along * t - point).length() > tol.join()
                        {
                            return None;
                        }
                        Some((candidate, t.clamp(0.0, 1.0)))
                    });
                let Some((tool_edge, at)) = tool_edge else {
                    continue;
                };
                if recorded.insert((sentinel, face)) {
                    pierces.push(Pierce {
                        edge: tool_edge,
                        face,
                        at,
                        point,
                        seam: Some(sentinel),
                    });
                }
            }
        }
    }
    Ok(pierces)
}

/// The part of each tool edge that lies inside the host, as one interval.
fn trace_runs(
    topo: &Topology,
    tool: &Body,
    pierces: &[Pierce],
    inside: &BTreeMap<VertexId, bool>,
) -> Result<BTreeMap<EdgeId, (Node, Node)>, SubtractError> {
    let malformed = SubtractError::Malformed(tool.solid);
    let mut runs = BTreeMap::new();
    for &edge in &tool.edges {
        let entity = topo.edge(edge).ok_or(malformed)?;
        let (start, end) = (entity.start(), entity.end());
        let mut crossings: Vec<(f64, usize)> = pierces
            .iter()
            .enumerate()
            .filter(|(_, pierce)| pierce.edge == edge)
            .map(|(index, pierce)| (pierce.at, index))
            .collect();
        crossings.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (from, to) = (inside[&start], inside[&end]);

        // A seam pierce at an edge's very endpoint is the eruption's corner:
        // the edge's own corner lies on the host's boundary by construction,
        // and the seam pierce IS that corner — so the endpoint counts as
        // kept (on the boundary, walked), not as a separate crossing.
        let seam_at = |crossings: &[(f64, usize)], at: f64| -> Option<usize> {
            crossings
                .iter()
                .position(|(t, index)| (*t - at).abs() <= 1.0e-9 && pierces[*index].seam.is_some())
                .map(|position| crossings[position].1)
        };
        let start_seam = if from { None } else { seam_at(&crossings, 0.0) };
        let end_seam = if to { None } else { seam_at(&crossings, 1.0) };
        let from = from || start_seam.is_some();
        let to = to || end_seam.is_some();
        let start_node = match (inside[&start], start_seam) {
            (_, Some(index)) => Node::Pierce(index),
            (true, None) => Node::Kept(start),
            (false, None) => Node::Kept(start),
        };
        let end_node = match (inside[&end], end_seam) {
            (_, Some(index)) => Node::Pierce(index),
            (true, None) => Node::Kept(end),
            (false, None) => Node::Kept(end),
        };
        let crossings: Vec<(f64, usize)> = crossings
            .into_iter()
            .filter(|&(_, index)| Some(index) != start_seam && Some(index) != end_seam)
            .collect();

        let run = match (from, to, crossings.as_slice()) {
            (true, true, []) => Some((start_node, end_node)),
            (true, false, [(_, index)]) => Some((start_node, Node::Pierce(*index))),
            (false, true, [(_, index)]) => Some((Node::Pierce(*index), end_node)),
            (false, false, []) => None,
            (false, false, [(_, first), (_, second)]) => {
                Some((Node::Pierce(*first), Node::Pierce(*second)))
            }
            (_, _, crossings) => {
                return Err(SubtractError::ToolReenters {
                    edge,
                    crossings: crossings.len(),
                })
            }
        };
        if let Some(run) = run {
            runs.insert(edge, run);
        }
    }
    Ok(runs)
}

/// The chord each tool face cuts across each host face it meets. The
/// eruption's base cuts none: it is trimmed off whole, so its (host face,
/// base) pairs — the notch's two floor corners — are skipped here, and the
/// open chain closes across them instead (TOOL-279).
fn find_chords(
    host: &Body,
    tool: &Body,
    pierces: &[Pierce],
    tol: &Tolerance,
    eruption: Option<&Eruption>,
) -> Result<Vec<Chord>, SubtractError> {
    let mut grouped: BTreeMap<(FaceId, FaceId), Vec<usize>> = BTreeMap::new();
    for (index, pierce) in pierces.iter().enumerate() {
        for &face in &tool.edge_faces[&pierce.edge] {
            if Some(face) == eruption.map(|eruption| eruption.base) {
                continue;
            }
            grouped.entry((pierce.face, face)).or_default().push(index);
        }
    }

    let mut chords = Vec::with_capacity(grouped.len());
    for ((face, tool_face), ends) in grouped {
        let [first, second] = ends.as_slice() else {
            return Err(SubtractError::AmbiguousSection {
                face,
                tool: tool_face,
                crossings: ends.len(),
            });
        };
        chords.push(Chord {
            face,
            tool: tool_face,
            ends: [*first, *second],
        });
    }
    check_chords(host, pierces, &chords, tol)?;
    Ok(chords)
}

/// Every chord must stay inside its host face and clear of every other chord.
fn check_chords(
    host: &Body,
    pierces: &[Pierce],
    chords: &[Chord],
    tol: &Tolerance,
) -> Result<(), SubtractError> {
    for (index, chord) in chords.iter().enumerate() {
        let face = chord.face;
        let plane = host.plane(face);
        let Some((right, up)) = frame(plane.normal(0.0, 0.0)) else {
            return Err(SubtractError::SectionOffFace {
                face,
                tool: chord.tool,
            });
        };
        let origin = plane.origin();
        let flat = |q: DVec3| DVec2::new((q - origin).dot(right), (q - origin).dot(up));
        let segment = |chord: &Chord| {
            Line2::new(
                flat(pierces[chord.ends[0]].point),
                flat(pierces[chord.ends[1]].point),
            )
        };
        let here = segment(chord);
        if here.is_degenerate(tol) {
            return Err(SubtractError::TangledSection { face });
        }

        for ring in &host.rings[&face] {
            let ring = flatten(ring, flat);
            for (position, &from) in ring.iter().enumerate() {
                let side = Line2::new(from, ring[(position + 1) % ring.len()]);
                match edges_cross(FlatEdge::Segment(here), FlatEdge::Segment(side), tol) {
                    Crossing::Clear => {}
                    // A chord ending at a seam pierce meets the face's own
                    // boundary there by construction (TOOL-279): the seam is
                    // measured onto the boundary, and the chord does not
                    // cross it — it ends on it. The crossing that matters is
                    // the one strictly through the ring.
                    Crossing::Crosses => {
                        return Err(SubtractError::SectionOffFace {
                            face,
                            tool: chord.tool,
                        })
                    }
                    Crossing::Indeterminate { .. } => {
                        let seam_ended = chord.ends.iter().any(|&end| pierces[end].seam.is_some());
                        if !seam_ended {
                            return Err(SubtractError::SectionOffFace {
                                face,
                                tool: chord.tool,
                            });
                        }
                    }
                }
            }
        }

        for other in chords[index + 1..].iter().filter(|o| o.face == face) {
            if other.ends.iter().any(|end| chord.ends.contains(end)) {
                continue;
            }
            match edges_cross(
                FlatEdge::Segment(here),
                FlatEdge::Segment(segment(other)),
                tol,
            ) {
                Crossing::Clear => {}
                _ => return Err(SubtractError::TangledSection { face }),
            }
        }
    }
    Ok(())
}

/// Chain each pierced face's chords into the hole loops they bound — and each
/// notched face's into the open chains that become part of its outer loop
/// (TOOL-279: the pair `(sections, notches)`).
///
/// Every pierce joins exactly two chords in its face — a tool edge is shared by
/// two tool faces, and each of them cuts one chord — so the chain is a walk with
/// no choices in it, except at a seam pierce, which ends exactly one. Anything
/// else is a configuration outside this row's family.
/// The closed hole loops and the open notch chains [`chain_sections`]
/// separates, each keyed by the host face they are cut into.
type ChainedLoops = (
    BTreeMap<FaceId, Vec<Vec<Span>>>,
    BTreeMap<FaceId, Vec<Vec<Span>>>,
);

fn chain_sections(
    host: &Body,
    pierces: &[Pierce],
    chords: &[Chord],
    tol: &Tolerance,
) -> Result<ChainedLoops, SubtractError> {
    let mut by_face: BTreeMap<FaceId, Vec<usize>> = BTreeMap::new();
    for (index, chord) in chords.iter().enumerate() {
        by_face.entry(chord.face).or_default().push(index);
    }

    let mut sections: BTreeMap<FaceId, Vec<Vec<Span>>> = BTreeMap::new();
    let mut notches: BTreeMap<FaceId, Vec<Vec<Span>>> = BTreeMap::new();
    for (face, indices) in by_face {
        let mut at_pierce: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for &index in &indices {
            for end in chords[index].ends {
                at_pierce.entry(end).or_default().push(index);
            }
        }
        // A seam pierce ends exactly one chord — the chain it belongs to is
        // open by construction (TOOL-279's notch). Every other pierce joins
        // exactly two.
        if at_pierce.iter().any(|(end, chords)| {
            let expected = if pierces[*end].seam.is_some() { 1 } else { 2 };
            chords.len() != expected
        }) {
            return Err(SubtractError::TangledSection { face });
        }

        let mut walked: BTreeSet<usize> = BTreeSet::new();
        let mut loops: Vec<Vec<Span>> = Vec::new();
        let mut chains: Vec<Vec<Span>> = Vec::new();
        // Open chains are walked seam-in: a chord touching a seam starts one,
        // so its whole chain is collected in one pass. Chords with no seam
        // touch close into loops, walked from wherever they start.
        let mut ordered: Vec<usize> = indices
            .iter()
            .copied()
            .filter(|&index| {
                chords[index]
                    .ends
                    .iter()
                    .any(|&end| pierces[end].seam.is_some())
            })
            .collect();
        ordered.extend(indices.iter().copied().filter(|&index| {
            !chords[index]
                .ends
                .iter()
                .any(|&end| pierces[end].seam.is_some())
        }));
        for start in ordered {
            if !walked.insert(start) {
                continue;
            }
            // A seam-ended chord is oriented seam-first, so the whole chain
            // walks seam-to-seam in one direction; a loop chord keeps its
            // own ends.
            let (opening, mut at) = {
                let [a, b] = chords[start].ends;
                if pierces[b].seam.is_some() && pierces[a].seam.is_none() {
                    (b, a)
                } else {
                    (a, b)
                }
            };
            let mut spans = vec![Span::Across {
                chord: start,
                from: opening,
                to: at,
            }];
            let mut current = start;
            // An open chain ends at a seam; a closed loop ends where it
            // began. The seam's face is this one by construction.
            let mut open = pierces[opening].seam.is_some() || pierces[at].seam.is_some();
            while at != opening {
                if pierces[at].seam.is_some() {
                    open = true;
                    break;
                }
                let next = at_pierce[&at]
                    .iter()
                    .copied()
                    .find(|&candidate| candidate != current)
                    .ok_or(SubtractError::TangledSection { face })?;
                if !walked.insert(next) {
                    return Err(SubtractError::TangledSection { face });
                }
                let ends = chords[next].ends;
                let to = if ends[0] == at { ends[1] } else { ends[0] };
                spans.push(Span::Across {
                    chord: next,
                    from: at,
                    to,
                });
                current = next;
                at = to;
            }
            if open {
                chains.push(spans);
                continue;
            }
            if spans.len() < 3 {
                return Err(SubtractError::TangledSection { face });
            }
            loops.push(spans);
        }

        if !chains.is_empty() {
            // A notch chain is ordered seam-to-seam the way the face's own
            // outer loop walks it, in `copy_host_face` — the winding here is
            // meaningless until it is stitched in.
            notches.insert(face, chains);
        }
        if !loops.is_empty() {
            wind_sections(host, pierces, face, &mut loops);
            check_sections_apart(host, pierces, face, &loops, tol)?;
            sections.insert(face, loops);
        }
    }
    Ok((sections, notches))
}

/// A hole winds clockwise about its face's **surface** normal
/// (`topo/mod.rs`, convention 2), so reverse any loop the walk produced the
/// other way round.
fn wind_sections(host: &Body, pierces: &[Pierce], face: FaceId, loops: &mut [Vec<Span>]) {
    let normal = host.plane(face).normal(0.0, 0.0);
    for spans in loops.iter_mut() {
        let polygon: Vec<DVec3> = spans
            .iter()
            .map(|span| match *span {
                Span::Across { from, .. } => pierces[from].point,
                // Sections never carry this: host-edge stubs belong to the
                // eruption's own loop assembly, which winds by construction.
                Span::Along { .. } => DVec3::ZERO,
            })
            .collect();
        if vector_area(&polygon).dot(normal) > 0.0 {
            spans.reverse();
            for span in spans.iter_mut() {
                if let Span::Across { from, to, .. } = span {
                    std::mem::swap(from, to);
                }
            }
        }
    }
}

/// Two holes in one face must not contain one another: their areas would both be
/// subtracted from the face, which is
/// [`Defect::LoopsCross`](crate::kernel::topo::Defect::LoopsCross).
fn check_sections_apart(
    host: &Body,
    pierces: &[Pierce],
    face: FaceId,
    loops: &[Vec<Span>],
    tol: &Tolerance,
) -> Result<(), SubtractError> {
    if loops.len() < 2 {
        return Ok(());
    }
    let plane = host.plane(face);
    let Some((right, up)) = frame(plane.normal(0.0, 0.0)) else {
        return Err(SubtractError::TangledSection { face });
    };
    let origin = plane.origin();
    let flat = |q: DVec3| DVec2::new((q - origin).dot(right), (q - origin).dot(up));
    let rings: Vec<Vec<DVec2>> = loops
        .iter()
        .map(|spans| {
            spans
                .iter()
                .map(|span| match *span {
                    Span::Across { from, .. } => flat(pierces[from].point),
                    Span::Along { .. } => DVec2::ZERO,
                })
                .collect()
        })
        .collect();

    for (index, ring) in rings.iter().enumerate() {
        for other in rings.iter().skip(index + 1) {
            for (container, probe) in [(ring, other), (other, ring)] {
                if !matches!(
                    ring_contains(container, probe[0], tol),
                    Containment::Outside
                ) {
                    return Err(SubtractError::TangledSection { face });
                }
            }
        }
    }
    Ok(())
}

/// Twice the vector area of a closed polygon, about its own first corner —
/// `extrude`'s form, for its precision reason.
fn vector_area(corners: &[DVec3]) -> DVec3 {
    if corners.len() < 3 {
        return DVec3::ZERO;
    }
    let origin = corners[0];
    (0..corners.len())
        .map(|j| (corners[j] - origin).cross(corners[(j + 1) % corners.len()] - origin))
        .sum()
}

/// What becomes of each tool face, and the boundary of the part that survives.
///
/// The eruption's base face is passed in (`eruption_base`) only to be dropped:
/// glued to the host's underside, none of it is in the result — the host's
/// own floor is already there (TOOL-279). Every other face takes the ordinary
/// path.
fn trim_tool_faces(
    topo: &Topology,
    tool: &Body,
    pierces: &[Pierce],
    chords: &[Chord],
    runs: &BTreeMap<EdgeId, (Node, Node)>,
    eruption_base: Option<FaceId>,
) -> Result<Vec<Shape>, SubtractError> {
    let malformed = SubtractError::Malformed(tool.solid);
    let mut shapes = Vec::with_capacity(tool.faces.len());
    for &face in &tool.faces {
        if Some(face) == eruption_base {
            shapes.push(Shape::Dropped);
            continue;
        }
        let entity = topo.face(face).ok_or(malformed)?;
        let outer = entity.outer();
        let inners: Vec<LoopId> = entity.inners().to_vec();
        let uses = topo.edge_loop(outer).ok_or(malformed)?.uses().to_vec();

        // The kept part of the loop, in traversal order: each edge contributes
        // its inside run, mapped to the direction this face walks it.
        let mut spans: Vec<Span> = Vec::new();
        let mut cut = false;
        for edge_use in &uses {
            let edge = edge_use.edge();
            let Some(&(from, to)) = runs.get(&edge) else {
                cut = true;
                continue;
            };
            let (from, to) = if edge_use.orientation().is_reversed() {
                (to, from)
            } else {
                (from, to)
            };
            if matches!(from, Node::Pierce(_)) || matches!(to, Node::Pierce(_)) {
                cut = true;
            }
            spans.push(Span::Along { edge, from, to });
        }

        if spans.is_empty() {
            // Wholly outside, holes and all: nothing about it reaches the
            // result, so a hole in it is not this operation's business.
            shapes.push(Shape::Dropped);
            continue;
        }
        if !cut {
            // A hole in a *surviving* face survives with it only if the cut
            // misses the hole entirely — every one of its edges whole and
            // inside. A hole the host's boundary crosses would leave the face
            // with two trimmed loops and no rule saying which bounds material,
            // which is the 2D boolean this row does not build.
            for &inner in &inners {
                for edge_use in topo.edge_loop(inner).ok_or(malformed)?.uses() {
                    let intact = runs.get(&edge_use.edge()).is_some_and(|&(from, to)| {
                        matches!(from, Node::Kept(_)) && matches!(to, Node::Kept(_))
                    });
                    if !intact {
                        return Err(SubtractError::ToolFaceHasHole { tool: face });
                    }
                }
            }
            shapes.push(Shape::Whole);
            continue;
        }
        if !inners.is_empty() {
            return Err(SubtractError::ToolFaceHasHole { tool: face });
        }
        shapes.push(Shape::Trimmed(close_cut_face(
            face, &spans, pierces, chords, tool,
        )?));
    }
    Ok(shapes)
}

/// Close a trimmed tool face by bridging each gap in its walk with the chord
/// that spans it.
///
/// A gap opens where the tool's boundary left the host and re-entered it, and
/// the segment closing it is exactly the chord the two pierces bound — which is
/// why the chord is an edge of both this face and the host face it lies in, and
/// why the two agree on it to the last bit.
fn close_cut_face(
    face: FaceId,
    spans: &[Span],
    pierces: &[Pierce],
    chords: &[Chord],
    tool: &Body,
) -> Result<Vec<Span>, SubtractError> {
    let mut closed: Vec<Span> = Vec::with_capacity(spans.len() * 2);
    for (index, span) in spans.iter().enumerate() {
        closed.push(*span);
        let next = spans[(index + 1) % spans.len()];
        if span.to() == next.from() {
            continue;
        }
        let (Node::Pierce(from), Node::Pierce(to)) = (span.to(), next.from()) else {
            return Err(SubtractError::OpenCutFace { tool: face });
        };
        let chord = chords
            .iter()
            .position(|chord| {
                chord.tool == face && chord.ends.contains(&from) && chord.ends.contains(&to)
            })
            .ok_or(SubtractError::OpenCutFace { tool: face })?;
        closed.push(Span::Across { chord, from, to });
    }

    // The surviving boundary inherits the tool face's winding, which is
    // anticlockwise about its surface normal — the property every later
    // orientation decision rests on, so it is asserted rather than assumed.
    // Eruption spans never reach this: the eruption's own closure is wound
    // by construction, so an `Erupt` span here means a pierce-driven face
    // somehow met one, which is `OpenCutFace`'s own diagnosis.
    let polygon: Vec<DVec3> = closed
        .iter()
        .map(|span| match span.from() {
            Node::Pierce(index) => Ok(pierces[index].point),
            Node::Kept(vertex) => tool
                .points
                .get(&vertex)
                .copied()
                .ok_or(SubtractError::OpenCutFace { tool: face }),
        })
        .collect::<Result<_, _>>()?;
    if vector_area(&polygon).dot(tool.plane(face).normal(0.0, 0.0)) <= 0.0 {
        return Err(SubtractError::OpenCutFace { tool: face });
    }
    Ok(closed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::geom::Arc;
    use crate::kernel::ops::extrude::{extrude, Profile};
    use crate::kernel::topo::id::CapEnd;
    use crate::kernel::topo::validate::{euler_counts, validate_solid};
    use crate::kernel::topo::{validate_shell, Defect, Face};

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    /// An axis-aligned box, built the way the application builds one: a
    /// rectangle swept along `+Z` by [`extrude`], so every fixture here carries
    /// real [`PersistentName`]s rather than hand-written ones.
    fn block(topo: &mut Topology, min: DVec3, size: DVec3, feature: u32) -> SolidId {
        let corners = [
            min,
            min + DVec3::new(size.x, 0.0, 0.0),
            min + DVec3::new(size.x, size.y, 0.0),
            min + DVec3::new(0.0, size.y, 0.0),
        ];
        extrude(
            topo,
            &Profile::polygon(&corners, &[]),
            DVec3::Z * size.z,
            FeatureId::new(feature),
            &tol(),
        )
        .expect("a closed rectangle sweeps")
    }

    /// A 4 m cube at the origin — the host of most of the cases below.
    fn host_block(topo: &mut Topology) -> SolidId {
        block(topo, DVec3::ZERO, DVec3::splat(4.0), 1)
    }

    fn faces_of(topo: &Topology, solid: SolidId) -> Vec<&Face> {
        topo.solid(solid)
            .expect("a solid")
            .shells()
            .flat_map(|shell| topo.shell(shell).expect("a shell").faces().to_vec())
            .map(|face| topo.face(face).expect("a face"))
            .collect()
    }

    fn assert_sound(topo: &Topology, solid: SolidId) {
        let defects = validate_solid(topo, solid, &tol());
        assert!(
            defects.is_empty(),
            "{}",
            defects
                .iter()
                .map(Defect::to_string)
                .collect::<Vec<_>>()
                .join("; ")
        );
    }

    #[test]
    fn a_tool_flush_with_the_hosts_base_erupts_through_it() {
        let mut topo = Topology::new();
        // A wall: 4 m long, 0.2 m thick, 3 m tall, on the ground plane.
        let host = block(&mut topo, DVec3::ZERO, DVec3::new(4.0, 0.2, 3.0), 1);
        // A 900 mm door, full height of the opening 2.04 m, breaking the
        // host's base plane whole — the millimetre of overshoot through each
        // large face is `opening.rs`'s own `THROUGH_OVERSHOOT`.
        let tool = block(
            &mut topo,
            DVec3::new(1.5, -1.0e-3, 0.0),
            DVec3::new(0.9, 0.202, 2.04),
            2,
        );
        let result = subtract(&mut topo, host, tool, FeatureId::new(3), &tol())
            .expect("a door filling a wall floor-to-head is the accepted eruption");

        assert_sound(&topo, result);
        // 4 × 0.2 × 3 less the part of the void that was inside the host:
        // 0.9 × 0.2 × 2.04.
        let expected = 4.0 * 0.2 * 3.0 - 0.9 * 0.2 * 2.04;
        assert!(
            (topo.solid_volume(result).expect("a solid") - expected).abs() < 1.0e-9,
            "the eruption removes exactly the door's volume"
        );
        let solid = topo.solid(result).expect("a solid");
        assert!(
            solid.voids().is_empty(),
            "an eruption opens the host's boundary; it does not leave a cavity"
        );
        assert_eq!(
            euler_counts(&topo, solid.outer()).expect("counts").genus(),
            Some(0),
            "a notch is not a through hole"
        );
    }

    /// The eruption is the one accepted configuration, not a relaxed family:
    /// a void dropped a millimetre UNDER the host's base meets the wall's
    /// vertical edges through the tool's own interior, which is the family's
    /// `HostCut` boundary — unchanged by this row, asserted here because the
    /// two shapes differ only in where the tool's base sits.
    #[test]
    fn a_tool_dropped_under_the_host_is_still_refused() {
        let mut topo = Topology::new();
        let host = block(&mut topo, DVec3::ZERO, DVec3::new(4.0, 0.2, 3.0), 1);
        let tool = block(
            &mut topo,
            DVec3::new(1.5, -1.0e-3, -1.0e-3),
            DVec3::new(0.9, 0.202, 2.04),
            2,
        );
        assert!(matches!(
            subtract(&mut topo, host, tool, FeatureId::new(3), &tol()),
            Err(SubtractError::HostCut { .. })
        ));
    }

    // -- The three configurations -------------------------------------------

    /// A tool wholly inside the host is the case the whole void representation
    /// was built for and which, until this module, only a `#[cfg(test)]` fixture
    /// had ever produced. The volume is the plain difference, and it is measured
    /// by the divergence theorem rather than by counting faces — an inverted
    /// void shell would pass a face count and fail this.
    #[test]
    fn a_tool_inside_the_host_becomes_a_void() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        let tool = block(&mut topo, DVec3::splat(1.5), DVec3::splat(1.0), 2);
        let result =
            subtract(&mut topo, host, tool, FeatureId::new(3), &tol()).expect("wholly inside");

        assert_sound(&topo, result);
        let solid = topo.solid(result).expect("a solid");
        assert_eq!(solid.voids().len(), 1, "the cavity is a void shell");
        assert_eq!(topo.solid_volume(result), Some(63.0));
        assert!(
            topo.signed_volume(solid.voids()[0]).expect("a shell") < 0.0,
            "a void's normals point into the cavity"
        );
        assert_eq!(
            euler_counts(&topo, solid.outer()).expect("counts").genus(),
            Some(0),
            "a cavity does not change the outer shell"
        );
    }

    /// A tool driven right through the host produces a through hole — one shell
    /// of genus 1. `extrude` builds the same shape from a profile with a hole,
    /// so the two are compared entity for entity: same volume, same Euler
    /// counts. That oracle is the point of the case, since a boolean that got
    /// the hole's winding backwards would still report a plausible volume.
    #[test]
    fn a_tool_through_the_host_leaves_a_through_hole() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        let tool = block(
            &mut topo,
            DVec3::new(1.5, 1.5, -1.0),
            DVec3::new(1.0, 1.0, 6.0),
            2,
        );
        let result = subtract(&mut topo, host, tool, FeatureId::new(3), &tol()).expect("through");

        assert_sound(&topo, result);
        let outer_shell = topo.solid(result).expect("a solid").outer();
        assert!(
            topo.solid(result).expect("a solid").voids().is_empty(),
            "a through hole is not a cavity"
        );
        assert_eq!(topo.solid_volume(result), Some(60.0));
        let cut_counts = euler_counts(&topo, outer_shell);

        let outer = [
            DVec3::ZERO,
            DVec3::new(4.0, 0.0, 0.0),
            DVec3::new(4.0, 4.0, 0.0),
            DVec3::new(0.0, 4.0, 0.0),
        ];
        let hole = [
            DVec3::new(1.5, 1.5, 0.0),
            DVec3::new(2.5, 1.5, 0.0),
            DVec3::new(2.5, 2.5, 0.0),
            DVec3::new(1.5, 2.5, 0.0),
        ];
        let swept = extrude(
            &mut topo,
            &Profile::polygon(&outer, &[&hole]),
            DVec3::Z * 4.0,
            FeatureId::new(4),
            &tol(),
        )
        .expect("a profile with a hole sweeps");
        assert_eq!(topo.solid_volume(swept), topo.solid_volume(result));
        assert_eq!(
            cut_counts,
            euler_counts(&topo, topo.solid(swept).expect("a solid").outer()),
            "the cut shell is the swept one, counted the same way"
        );
        assert_eq!(cut_counts.expect("counts").genus(), Some(1));
    }

    /// A tool overlapping the host's boundary removes material without changing
    /// the genus: a pocket. One shell, one new ring in the pierced face, and the
    /// volume is the host less only the part of the tool that was inside it.
    #[test]
    fn a_tool_overlapping_the_boundary_leaves_a_pocket() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        let tool = block(
            &mut topo,
            DVec3::new(1.5, 1.5, 3.5),
            DVec3::new(1.0, 1.0, 2.0),
            2,
        );
        let result = subtract(&mut topo, host, tool, FeatureId::new(3), &tol()).expect("a pocket");

        assert_sound(&topo, result);
        let solid = topo.solid(result).expect("a solid");
        assert!(solid.voids().is_empty());
        assert_eq!(topo.solid_volume(result), Some(63.5));
        let counts = euler_counts(&topo, solid.outer()).expect("counts");
        assert_eq!(counts.genus(), Some(0), "a pocket is still a sphere");
        assert_eq!(counts.rings, 1, "the pierced face gained one hole");
        assert_eq!(
            counts.faces,
            6 + 5,
            "the host's six, the tool's four walls and its inner cap"
        );
    }

    /// A concave section is not a special case: the tool's footprint is what
    /// the hole's shape is, and nothing in the assembly assumes convexity of the
    /// loop it chains.
    #[test]
    fn a_concave_tool_cuts_a_concave_hole() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        let l_plan = [
            DVec3::new(1.0, 1.0, -1.0),
            DVec3::new(3.0, 1.0, -1.0),
            DVec3::new(3.0, 2.0, -1.0),
            DVec3::new(2.0, 2.0, -1.0),
            DVec3::new(2.0, 3.0, -1.0),
            DVec3::new(1.0, 3.0, -1.0),
        ];
        let tool = extrude(
            &mut topo,
            &Profile::polygon(&l_plan, &[]),
            DVec3::Z * 6.0,
            FeatureId::new(2),
            &tol(),
        )
        .expect("an L sweeps");
        let result = subtract(&mut topo, host, tool, FeatureId::new(3), &tol()).expect("through");

        assert_sound(&topo, result);
        // 3 m² of L-shaped footprint, right through the 4 m block.
        assert_eq!(topo.solid_volume(result), Some(64.0 - 12.0));
    }

    /// Nothing here assumes the tool's faces are perpendicular to the face they
    /// pierce. A ridge prism cuts a trapezoidal pocket whose walls lean, and its
    /// volume is the wedge below the pierced plane — a number no face count
    /// could produce by accident.
    #[test]
    fn a_tool_with_leaning_faces_cuts_a_leaning_pocket() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        let ridge = [
            DVec3::new(1.5, 2.0, 3.5),
            DVec3::new(1.5, 3.0, 5.0),
            DVec3::new(1.5, 1.0, 5.0),
        ];
        let tool = extrude(
            &mut topo,
            &Profile::polygon(&ridge, &[]),
            DVec3::X,
            FeatureId::new(2),
            &tol(),
        )
        .expect("a triangle sweeps");
        let result = subtract(&mut topo, host, tool, FeatureId::new(3), &tol()).expect("a pocket");

        assert_sound(&topo, result);
        // The wedge below z = 4 is similar to the ridge with a third of its
        // height: half of (2/3) by (1/2), swept 1 m.
        let removed = 0.5 * (2.0 / 3.0) * 0.5;
        assert!(
            (topo.solid_volume(result).expect("a solid") - (64.0 - removed)).abs() < 1e-12,
            "{:?}",
            topo.solid_volume(result)
        );
    }

    /// Nor does anything assume axis alignment: the same cut turned 45 degrees
    /// removes the same material, which is the property a footprint drawn on a
    /// Phase 5 CPlane will depend on.
    #[test]
    fn a_tool_that_is_not_axis_aligned_cuts_the_same_way() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        let half = std::f64::consts::SQRT_2 / 2.0;
        let centre = DVec3::new(2.0, 2.0, -1.0);
        let diamond = [
            centre + DVec3::new(half, 0.0, 0.0),
            centre + DVec3::new(0.0, half, 0.0),
            centre + DVec3::new(-half, 0.0, 0.0),
            centre + DVec3::new(0.0, -half, 0.0),
        ];
        let tool = extrude(
            &mut topo,
            &Profile::polygon(&diamond, &[]),
            DVec3::Z * 6.0,
            FeatureId::new(2),
            &tol(),
        )
        .expect("a diamond sweeps");
        let result = subtract(&mut topo, host, tool, FeatureId::new(3), &tol()).expect("through");

        assert_sound(&topo, result);
        assert!((topo.solid_volume(result).expect("a solid") - 60.0).abs() < 1e-12);
    }

    /// A millimetre feature at the far edge of the model's range: the case
    /// `0.4h` measured coming back with the wrong **sign** before shells were
    /// fanned about their own origin. The cavity this operation builds is
    /// measured on its own, so the block's 64 m³ cannot swamp it.
    #[test]
    fn a_small_cavity_far_from_the_origin_keeps_its_volume() {
        let mut topo = Topology::new();
        let base = DVec3::splat(9999.9) - DVec3::splat(4.0);
        let host = block(&mut topo, base, DVec3::splat(4.0), 1);
        let tool = block(&mut topo, base + DVec3::splat(2.0), DVec3::splat(0.001), 2);
        let result = subtract(&mut topo, host, tool, FeatureId::new(3), &tol()).expect("inside");

        assert_sound(&topo, result);
        let void = topo.solid(result).expect("a solid").voids()[0];
        let volume = topo.signed_volume(void).expect("a shell");
        assert!(
            (volume + 1e-9).abs() < 1e-9 * 1e-6,
            "a 1 mm cavity at 1e4 m measures {volume}"
        );
    }

    // -- What survives the cut, and what is minted (bar 6) -------------------

    /// A face of the host that survives keeps its name exactly, holed or not —
    /// that is what lets a feature that referenced "the wall's outer face" still
    /// find it after a window is cut. A face born on the cut is named by *this*
    /// feature, so the two can never be confused.
    #[test]
    fn surviving_faces_keep_their_names_and_cut_faces_are_minted() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        let tool = block(
            &mut topo,
            DVec3::new(1.5, 1.5, 3.5),
            DVec3::new(1.0, 1.0, 2.0),
            2,
        );
        let result = subtract(&mut topo, host, tool, FeatureId::new(3), &tol()).expect("a pocket");

        let names: Vec<PersistentName> = faces_of(&topo, result)
            .iter()
            .map(|face| face.name())
            .collect();
        for role in [
            FaceRole::Cap(CapEnd::Start),
            FaceRole::Cap(CapEnd::End),
            FaceRole::Sweep { profile_edge: 0 },
            FaceRole::Sweep { profile_edge: 3 },
        ] {
            assert!(
                names.contains(&PersistentName::new(
                    FeatureId::new(1),
                    NameRole::Face(role)
                )),
                "the host's {role:?} face keeps feature 1's name"
            );
        }
        let minted: Vec<PersistentName> = names
            .iter()
            .copied()
            .filter(|name| name.from() == FeatureId::new(3))
            .collect();
        assert_eq!(minted.len(), 5, "four walls and a cap came from the tool");
        let distinct: BTreeSet<PersistentName> = minted.iter().copied().collect();
        assert_eq!(distinct.len(), minted.len(), "and each is named once");
        assert!(
            !names.iter().any(|name| name.from() == FeatureId::new(2)),
            "no face of the result is still named as the tool's own"
        );
    }

    /// A face born on the cut is named as what it is — [`FaceRole::Boolean`],
    /// the variant `TOOL-108` added (**D84**) — and no longer as a sweep from
    /// an input curve that never existed.
    ///
    /// The ordinals are the tool's own: the host here uses `Sweep` ordinals
    /// `0..=3`, and under the old compromise every cut face had to start above
    /// them. A distinct variant cannot collide with a sweep whatever its
    /// number, so it does not.
    #[test]
    fn cut_faces_are_named_as_boolean_derived() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        let tool = block(
            &mut topo,
            DVec3::new(1.5, 1.5, 3.5),
            DVec3::new(1.0, 1.0, 2.0),
            2,
        );
        let result = subtract(&mut topo, host, tool, FeatureId::new(3), &tol()).expect("a pocket");

        let ordinals: BTreeSet<u32> = faces_of(&topo, result)
            .iter()
            .map(|face| face.name())
            .filter(|name| name.from() == FeatureId::new(3))
            .map(|name| match name.role() {
                NameRole::Face(FaceRole::Boolean { operand_face }) => operand_face,
                other => panic!("a cut face named {other:?}, not as boolean-derived"),
            })
            .collect();
        assert_eq!(ordinals.len(), 5, "four walls and a cap came from the tool");
        assert!(
            ordinals.iter().all(|&k| k < 6),
            "the ordinals number the tool's six faces, not a block above the \
             host's sweeps: {ordinals:?}"
        );
    }

    /// The one collision the variant does **not** settle by itself, and the
    /// reason [`Cut::cut_roles`] still starts above the host's boolean
    /// ordinals: a wall that already has an opening is an ordinary host for the
    /// second one, and both openings' faces live in one shell, where
    /// `validate` compares roles with the feature id dropped.
    #[test]
    fn a_second_cut_does_not_reuse_the_first_cut_s_ordinals() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        let first = block(
            &mut topo,
            DVec3::new(0.5, 1.5, -1.0),
            DVec3::new(1.0, 1.0, 6.0),
            2,
        );
        let second = block(
            &mut topo,
            DVec3::new(2.5, 1.5, -1.0),
            DVec3::new(1.0, 1.0, 6.0),
            3,
        );
        let once = subtract(&mut topo, host, first, FeatureId::new(4), &tol()).expect("through");
        let twice = subtract(&mut topo, once, second, FeatureId::new(5), &tol()).expect("through");
        assert_sound(&topo, twice);

        let mut cut: BTreeMap<u32, FeatureId> = BTreeMap::new();
        for name in faces_of(&topo, twice).iter().map(|face| face.name()) {
            if let NameRole::Face(FaceRole::Boolean { operand_face }) = name.role() {
                assert!(
                    cut.insert(operand_face, name.from()).is_none(),
                    "ordinal {operand_face} names two faces of one shell"
                );
            }
        }
        let earlier: BTreeSet<u32> = cut
            .iter()
            .filter(|&(_, &from)| from == FeatureId::new(4))
            .map(|(&k, _)| k)
            .collect();
        let later: BTreeSet<u32> = cut
            .iter()
            .filter(|&(_, &from)| from == FeatureId::new(5))
            .map(|(&k, _)| k)
            .collect();
        assert!(!earlier.is_empty() && !later.is_empty(), "both cuts show");
        assert!(
            later.iter().min() > earlier.iter().max(),
            "the second cut's ordinals sit above the first's: {earlier:?} then {later:?}"
        );
    }

    /// The result is an ordinary solid, so it is also an ordinary *host*: two
    /// windows in one wall is a second subtraction from the first one's result,
    /// and the names minted by the first must not collide with those of the
    /// second.
    #[test]
    fn a_result_can_be_cut_again() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        let first = block(
            &mut topo,
            DVec3::new(0.5, 1.5, -1.0),
            DVec3::new(1.0, 1.0, 6.0),
            2,
        );
        let second = block(
            &mut topo,
            DVec3::new(2.5, 1.5, -1.0),
            DVec3::new(1.0, 1.0, 6.0),
            3,
        );
        let once = subtract(&mut topo, host, first, FeatureId::new(4), &tol()).expect("through");
        assert_sound(&topo, once);
        let twice = subtract(&mut topo, once, second, FeatureId::new(5), &tol()).expect("through");

        assert_sound(&topo, twice);
        assert_eq!(topo.solid_volume(twice), Some(64.0 - 8.0));
        assert_eq!(
            euler_counts(&topo, topo.solid(twice).expect("a solid").outer())
                .expect("counts")
                .genus(),
            Some(2),
            "two through holes"
        );
    }

    /// Cavities the host already has are carried through untouched, which is
    /// what makes a second opening in a wall that already has one an ordinary
    /// subtraction rather than a special case.
    #[test]
    fn a_cavity_the_host_already_has_survives_the_next_cut() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        let cavity = block(&mut topo, DVec3::splat(0.5), DVec3::splat(1.0), 2);
        let hollow =
            subtract(&mut topo, host, cavity, FeatureId::new(3), &tol()).expect("wholly inside");
        let pocket = block(
            &mut topo,
            DVec3::new(2.5, 2.5, 3.5),
            DVec3::new(1.0, 1.0, 2.0),
            4,
        );
        let result =
            subtract(&mut topo, hollow, pocket, FeatureId::new(5), &tol()).expect("a pocket");

        assert_sound(&topo, result);
        assert_eq!(
            topo.solid(result).expect("a solid").voids().len(),
            1,
            "the old cavity is still a void of the new solid"
        );
        assert_eq!(topo.solid_volume(result), Some(64.0 - 1.0 - 0.5));
    }

    /// A void is a shell in its own right, and the operands are left alone: the
    /// result shares no entity with either, so the caller can delete or keep
    /// them as its own history requires.
    #[test]
    fn the_operands_survive_untouched() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        let tool = block(&mut topo, DVec3::splat(1.5), DVec3::splat(1.0), 2);
        let before: Vec<FaceId> = faces_of(&topo, host)
            .iter()
            .zip(
                topo.shell(topo.solid(host).expect("a solid").outer())
                    .expect("a shell")
                    .faces(),
            )
            .map(|(_, &face)| face)
            .collect();
        let result = subtract(&mut topo, host, tool, FeatureId::new(3), &tol()).expect("inside");

        assert_sound(&topo, host);
        assert_sound(&topo, tool);
        assert_eq!(topo.solid_volume(host), Some(64.0));
        assert_eq!(topo.solid_volume(tool), Some(1.0));
        let after: BTreeSet<FaceId> = topo
            .shell(topo.solid(result).expect("a solid").outer())
            .expect("a shell")
            .faces()
            .iter()
            .copied()
            .collect();
        assert!(
            before.iter().all(|face| !after.contains(face)),
            "the result shares no face with its host"
        );
    }

    #[test]
    fn a_disjoint_tool_is_refused() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        let tool = block(&mut topo, DVec3::new(9.0, 9.0, 9.0), DVec3::ONE, 2);
        assert_eq!(
            subtract(&mut topo, host, tool, FeatureId::new(3), &tol()),
            Err(SubtractError::Disjoint)
        );
    }

    #[test]
    fn a_tool_that_swallows_the_host_is_refused() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        let tool = block(&mut topo, DVec3::splat(-1.0), DVec3::splat(6.0), 2);
        assert_eq!(
            subtract(&mut topo, host, tool, FeatureId::new(3), &tol()),
            Err(SubtractError::HostConsumed)
        );
    }

    /// A tool that clips a corner of the host has to *split* host faces, which
    /// is the family boundary this row draws — and the diagnosis names the host
    /// edge that entered, not some derived quantity.
    #[test]
    fn a_tool_cutting_a_host_edge_is_refused() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        let tool = block(&mut topo, DVec3::new(-0.5, -0.5, -0.5), DVec3::ONE, 2);
        assert!(matches!(
            subtract(&mut topo, host, tool, FeatureId::new(3), &tol()),
            Err(SubtractError::HostCut { .. })
        ));
    }

    /// Coplanar faces have no answer about which side holds material, so they
    /// are refused rather than resolved by the sign of a float.
    #[test]
    fn a_flush_tool_is_refused() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        // The tool's own base sits exactly on the host's top face.
        let tool = block(
            &mut topo,
            DVec3::new(1.5, 1.5, 4.0),
            DVec3::new(1.0, 1.0, 1.0),
            2,
        );
        assert!(matches!(
            subtract(&mut topo, host, tool, FeatureId::new(3), &tol()),
            Err(SubtractError::CoplanarFaces { .. })
        ));
    }

    /// Inside the join band nothing is decided: a tool corner half a join off
    /// the host's face is neither in nor out, and answering either way would
    /// settle by arithmetic what the tolerance says is undecidable.
    ///
    /// A ridge prism rather than a flush box, so that the answer is *this*
    /// refusal and not [`SubtractError::CoplanarFaces`]: no face of the tool is
    /// parallel to the face its apex grazes.
    #[test]
    fn a_tool_whose_corner_grazes_a_face_is_refused() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        let ridge = [
            DVec3::new(1.5, 2.0, 4.0 - tol().join() / 2.0),
            DVec3::new(1.5, 3.0, 5.0),
            DVec3::new(1.5, 1.0, 5.0),
        ];
        let tool = extrude(
            &mut topo,
            &Profile::polygon(&ridge, &[]),
            DVec3::X,
            FeatureId::new(2),
            &tol(),
        )
        .expect("a triangle sweeps");
        assert!(
            matches!(
                subtract(&mut topo, host, tool, FeatureId::new(3), &tol()),
                Err(SubtractError::Indeterminate { .. })
            ),
            "an apex inside the join band has no decided side"
        );
    }

    /// The same rule one dimension down: a cut that would land within `join` of
    /// the pierced face's own boundary is refused, because "inside this face" is
    /// exactly what has no answer there. This is the near miss a window flush
    /// with the end of a wall makes, and building it would tear the shell along
    /// a seam narrower than the tolerance.
    #[test]
    fn a_cut_grazing_a_face_boundary_is_refused() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        let wedge = [
            DVec3::new(3.0, 1.5, -1.0),
            DVec3::new(4.0 - tol().join() / 2.0, 2.0, -1.0),
            DVec3::new(3.0, 2.5, -1.0),
        ];
        let tool = extrude(
            &mut topo,
            &Profile::polygon(&wedge, &[]),
            DVec3::Z * 6.0,
            FeatureId::new(2),
            &tol(),
        )
        .expect("a triangle sweeps");
        assert!(
            matches!(
                subtract(&mut topo, host, tool, FeatureId::new(3), &tol()),
                Err(SubtractError::Grazing { .. })
            ),
            "a corner half a join from the face's edge is undecidable"
        );
    }

    /// A tool face that crosses one host face in **two** chords — a staple
    /// driven in by both its legs — leaves the pairing of entry to exit
    /// undetermined, which is the 2D polygon boolean this row deliberately does
    /// not build. The geometry is legal; the refusal is the family boundary.
    #[test]
    fn a_tool_face_cutting_twice_is_refused() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        let staple: Vec<DVec3> = [
            (1.0, 3.5),
            (1.0, 5.0),
            (3.0, 5.0),
            (3.0, 3.5),
            (2.5, 3.5),
            (2.5, 4.5),
            (1.5, 4.5),
            (1.5, 3.5),
        ]
        .iter()
        .map(|&(y, z)| DVec3::new(1.0, y, z))
        .collect();
        let tool = extrude(
            &mut topo,
            &Profile::polygon(&staple, &[]),
            DVec3::X,
            FeatureId::new(2),
            &tol(),
        )
        .expect("a staple sweeps");
        assert!(matches!(
            subtract(&mut topo, host, tool, FeatureId::new(3), &tol()),
            Err(SubtractError::AmbiguousSection { crossings: 4, .. })
        ));
    }

    /// A tube driven right through the host would leave the post inside it
    /// floating free — one solid in two disconnected pieces, which no
    /// [`Shell`](crate::kernel::topo::Shell) describes. The section it cuts into
    /// the pierced face is a loop inside a loop, and that is where it is caught:
    /// both would be holes of one face, each subtracting the other's area.
    #[test]
    fn a_tool_that_would_leave_a_free_floating_piece_is_refused() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        let square = |half: f64| {
            [
                DVec3::new(2.0 - half, 2.0 - half, -1.0),
                DVec3::new(2.0 + half, 2.0 - half, -1.0),
                DVec3::new(2.0 + half, 2.0 + half, -1.0),
                DVec3::new(2.0 - half, 2.0 + half, -1.0),
            ]
        };
        let inner = square(0.5);
        let tool = extrude(
            &mut topo,
            &Profile::polygon(&square(1.0), &[&inner]),
            DVec3::Z * 6.0,
            FeatureId::new(2),
            &tol(),
        )
        .expect("a tube sweeps");
        assert!(matches!(
            subtract(&mut topo, host, tool, FeatureId::new(3), &tol()),
            Err(SubtractError::TangledSection { .. })
        ));
    }

    /// A tool that breaks into a cavity the host already has would merge two
    /// shells into one. That is a sound solid and a later row's work; here it is
    /// named and refused.
    #[test]
    fn a_tool_that_breaks_into_a_void_is_refused() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        let first = block(&mut topo, DVec3::splat(1.5), DVec3::splat(1.0), 2);
        let hollow =
            subtract(&mut topo, host, first, FeatureId::new(3), &tol()).expect("wholly inside");
        let breach = block(
            &mut topo,
            DVec3::new(1.8, 1.8, 2.0),
            DVec3::new(0.4, 0.4, 3.0),
            4,
        );
        assert!(matches!(
            subtract(&mut topo, hollow, breach, FeatureId::new(5), &tol()),
            Err(SubtractError::PiercedVoid { .. })
        ));
    }

    #[test]
    fn a_solid_cannot_be_subtracted_from_itself() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        assert_eq!(
            subtract(&mut topo, host, host, FeatureId::new(3), &tol()),
            Err(SubtractError::SameSolid)
        );
    }

    /// An arc on an edge wants a surface/surface intersection that is not a
    /// straight line, so it is reserved rather than chorded — the same refusal
    /// `extrude` makes about a curved profile edge, one dimension up.
    #[test]
    fn a_curved_edge_is_refused() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);

        // A deliberately minimal "solid" whose only edge carries an arc: enough
        // to reach the carrier check, which runs before anything geometric.
        let name = PersistentName::new(FeatureId::new(9), NameRole::Body);
        let a = topo.add_vertex(DVec3::new(1.0, 0.0, 0.0), name);
        let b = topo.add_vertex(DVec3::new(0.0, 1.0, 0.0), name);
        let arc = Arc::new(
            DVec3::ZERO,
            1.0,
            DVec3::X,
            DVec3::Z,
            (0.0, std::f64::consts::FRAC_PI_2),
            &tol(),
        )
        .expect("a quarter arc");
        let edge = topo
            .add_edge(a, b, Curve::Arc(arc), name)
            .expect("live vertices");
        let boundary = topo
            .add_loop(vec![EdgeUse::new(edge, Orientation::Forward)])
            .expect("a live edge");
        let face = topo
            .add_face(
                Surface::Plane(Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol()).expect("valid")),
                Orientation::Forward,
                boundary,
                vec![],
                name,
            )
            .expect("a live loop");
        let shell = topo.add_shell(vec![face]).expect("a live face");
        let curved = topo.add_solid(shell, vec![], name).expect("a live shell");

        assert!(matches!(
            subtract(&mut topo, host, curved, FeatureId::new(3), &tol()),
            Err(SubtractError::CurvedEdge { .. })
        ));
    }

    /// Every refusal must leave the caller's topology byte-identical: a
    /// generational arena has no rollback, so a half-built solid would outlive
    /// the error that stopped it.
    #[test]
    fn a_refused_subtraction_leaves_the_topology_untouched() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        let tools = [
            block(&mut topo, DVec3::new(9.0, 9.0, 9.0), DVec3::ONE, 2),
            block(&mut topo, DVec3::splat(-1.0), DVec3::splat(6.0), 3),
            block(&mut topo, DVec3::new(-0.5, -0.5, -0.5), DVec3::ONE, 4),
            block(
                &mut topo,
                DVec3::new(1.5, 1.5, 4.0),
                DVec3::new(1.0, 1.0, 1.0),
                5,
            ),
        ];
        let before = topo.clone();
        for tool in tools {
            assert!(subtract(&mut topo, host, tool, FeatureId::new(6), &tol()).is_err());
            assert_eq!(topo, before, "a refused subtraction must add nothing");
        }
    }

    /// The result's shells are checked in their own right, not only through the
    /// solid: a void that is a sound shell but the wrong way round is what
    /// `InvertedShell` catches, and it is the failure a boolean is most likely
    /// to produce.
    #[test]
    fn every_shell_of_the_result_is_sound_on_its_own() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        let tool = block(&mut topo, DVec3::splat(1.5), DVec3::splat(1.0), 2);
        let result = subtract(&mut topo, host, tool, FeatureId::new(3), &tol()).expect("inside");
        for shell in topo.solid(result).expect("a solid").shells() {
            assert!(validate_shell(&topo, shell, &tol()).is_empty());
        }
    }

    /// Diagnostics have to say *what* and *where*, because a Phase 3 tool has to
    /// explain the refusal to whoever drew it.
    #[test]
    fn errors_describe_what_and_where() {
        let mut topo = Topology::new();
        let host = host_block(&mut topo);
        let tool = block(&mut topo, DVec3::new(9.0, 9.0, 9.0), DVec3::ONE, 2);
        let disjoint =
            subtract(&mut topo, host, tool, FeatureId::new(3), &tol()).expect_err("far away");
        assert!(disjoint.to_string().contains("removes no material"));

        let flush = block(
            &mut topo,
            DVec3::new(1.5, 1.5, 4.0),
            DVec3::new(1.0, 1.0, 1.0),
            7,
        );
        let coplanar =
            subtract(&mut topo, host, flush, FeatureId::new(3), &tol()).expect_err("flush");
        let message = coplanar.to_string();
        assert!(message.contains("coplanar"), "{message}");
        assert!(
            message.contains("host face") && message.contains("tool face"),
            "both faces are named: {message}"
        );
    }
}
