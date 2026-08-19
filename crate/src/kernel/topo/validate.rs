//! Topological invariant checks. Owned by task `0.4`.
//!
//! Nothing in [`entity`](super::entity) can check itself: an entity holds
//! handles, and resolving one needs the arenas. So the entities are dumb records
//! and every invariant is here, which also means there is exactly one place to
//! read when asking "what does *valid* mean in this kernel".
//!
//! # The one tolerance rule
//!
//! **Every distance this module compares is compared against `tol.join()`, never
//! `tol.linear()`.** Validation asks *joining* questions — is this vertex the end
//! of that edge, do these two loops meet at one point — and `join` (~1e-5 m) is
//! the tolerance `0.1` defines for exactly that, where `linear` (~1e-7 m) is for
//! computational geometry. Mixing them would be worse than picking either: a
//! vertex accepted as an edge's endpoint at `join` but rejected as lying on the
//! adjacent surface at `linear` makes a legitimately built solid unrepresentable,
//! and which check fires first would depend on traversal order.
//!
//! The consequence, stated so it is not mistaken for a bug: this is a
//! *topological* validator. A face whose loop is 1e-6 m off its surface is
//! topologically sound and geometrically sloppy, and detecting the latter is a
//! different check that does not exist yet. Note also that tolerant comparison is
//! **not transitive** (`AGENTS.md` invariant 4) — three vertices can pairwise
//! pass a check that no single point satisfies, so no result here may be treated
//! as an equivalence class.
//!
//! # What is checked
//!
//! | Check | Defect |
//! | --- | --- |
//! | Every handle resolves | [`Defect::Dangling`], [`Defect::Unknown`] |
//! | Loops are non-empty closed cycles *of shared vertices* | [`Defect::EmptyLoop`], [`Defect::OpenLoop`] |
//! | A face on a grid-bounded surface records a pcurve per use | [`Defect::MissingPCurve`] |
//! | Boundaries wind anticlockwise about the surface, holes clockwise | [`Defect::LoopWindingReversed`] |
//! | Curves and surfaces are non-degenerate | [`Defect::DegenerateCurve`], [`Defect::DegenerateSurface`] |
//! | An edge's vertices are its curve's endpoints | [`Defect::VertexOffCurve`] |
//! | A face's loops lie on its surface | [`Defect::LoopOffSurface`] |
//! | A recorded pcurve maps onto its edge | [`Defect::PCurveOffEdge`] |
//! | Each edge of a closed shell is used by exactly two faces | [`Defect::NonManifoldEdge`] |
//! | ...in opposite directions | [`Defect::InconsistentOrientation`] |
//! | No two vertices are the same point | [`Defect::CoincidentVertices`] |
//! | Normals point outward (voids inward) | [`Defect::InvertedShell`] |
//! | Euler-Poincare admits an integer genus | [`Defect::EulerInconsistent`] |
//! | Each void lies inside the outer shell, and voids do not overlap | [`Defect::ShellNotContained`], [`Defect::ShellsOverlap`] |
//! | A face's hole lies inside its outer boundary | [`Defect::LoopNotContained`] |
//! | ...and is not coincident with it, which would empty the face | [`Defect::FaceBoundsNoMaterial`] |
//! | ...and does not cross it, edge against edge | [`Defect::LoopsCross`] |
//! | ...nor overlap another hole of the same face | [`Defect::LoopsCross`] |
//! | No loop of a face crosses **itself** | [`Defect::LoopSelfCrosses`] |
//! | A shell's faces form one component, face-to-face through shared edges | [`Defect::DisconnectedShell`] |
//! | A shell's faces form one cycle about every vertex (the link condition) | [`Defect::VertexPinchedShell`] |
//! | Names agree with the adjacency they claim | [`Defect::NameRoleMismatch`], [`Defect::NameAdjacencyMismatch`] |
//! | No more faces meet at a vertex than a name can record | [`Defect::UnnameableVertex`] |
//!
//! Every check returns *all* defects rather than the first, in a deterministic
//! order: a broken solid usually has several, and fixing them one round trip at a
//! time is how a rebuild loop turns into an afternoon.
//!
//! # Open shell roots are validated under relaxed rules (`TOOL-421`)
//!
//! [`validate_shell_root`] is the entry point for the second root kind — an
//! **open** shell standing as its own body (a sheet lifted out of a solid, an
//! imported patch). Closure is *exempt* there, because openness is what the
//! type states; everything that does not presuppose closure **holds**: every
//! per-face check, orientation consistency where two faces do share an edge,
//! the ≤2-manifold edge rule (three uses is as non-manifold on a sheet as on a
//! solid), connectedness, the link condition read as manifold-*with-boundary*,
//! and coincident vertices. What is deliberately not asked: signed volume and
//! Euler genus (both are statements about closed surfaces), and the
//! edge/vertex **name-adjacency** checks — a lifted piece's edge names record
//! the derivation they had in the source body, which the piece's own adjacency
//! can no longer witness (one face where the name says two met), so the
//! agreement question has no honest answer on a sheet. Injectivity of the
//! piece's names is still enforced where it lives: `copy_face_as_shell`
//! refuses an aliasing plan, and [`NameIndex`](super::NameIndex) reports any
//! collision that reaches an arena.
//!
//! **The closed vocabulary is untouched.** An open shell reached *through a
//! [`Solid`](super::entity::Solid)* is still the defect it always was —
//! [`validate_solid`] runs the closed rules on every shell a solid owns, so
//! its boundary edges report [`Defect::NonManifoldEdge`] exactly as before.
//! Only a shell **root** is read under the relaxed rules.
//!
//! # The degenerate-edge refusals, and their completeness (TOOL-325)
//!
//! This module holds one of the kernel's **two** degenerate-edge refusal sites:
//! [`validate_solid`] reports [`Defect::DegenerateCurve`] through
//! [`Curve::is_degenerate`](super::carrier::Curve::is_degenerate) — a refusal at
//! *adoption*, so no solid built by any route can carry a degenerate edge. The
//! other is extrude's [`ring_corners`](crate::kernel::ops::extrude), a refusal
//! at *construction*: producers refuse when an edge is minted, the validator
//! re-fuses when a solid is adopted, and both run the **same** `linear` band —
//! note the exception it makes to this module's one tolerance rule above: the
//! degenerate-curve check is a `linear` question (`line.rs`'s `is_degenerate`
//! has no `join` form), not a joining one. Three secondary gates run the same
//! predicate on their own intermediate geometry — transform's `plan_edge`
//! (refuses a transformed curve that collapsed), and subtract's and section's
//! `check_chords` (refuse a degenerate 2D chord) — and a producer joining the
//! kernel must add itself to this inventory. The 2026-08-16 math-soundness
//! panel (Operations & guarantees seat, chair-verified) audited every channel by
//! which a segment can reach either refusal and concluded no unmeasured channel
//! exists; this paragraph is where the tree records it.
//!
//! # What is **not** checked, and why it is written down
//!
//! The **shell** containment checks are *vertex sampled*: they ask whether the
//! corners of one boundary lie inside another. That is exact for the failure
//! they exist to catch — a void floating outside its solid — and blind to two
//! others, which need face-face intersection and are therefore Phase 6's:
//!
//! - a void that pokes through a non-convex outer wall while every one of its
//!   own vertices stays inside;
//! - two shells that interpenetrate with no vertex of either inside the other.
//!
//! A face's loops are sampled at their corners **and**, since `0.4k`, tested
//! edge against edge, so the 2D twin of the first — a hole whose corners all sit
//! inside a concave boundary and whose edges leave through the reflex notch — is
//! caught rather than deferred. Since `0.4l` both questions are asked of every
//! *pair* of loops rather than of each hole against the boundary alone, so two
//! holes that share area — crossing, or one swallowed by the other — are caught
//! as well. Since `0.4m` every loop is also asked about **itself**
//! ([`ring_self_crosses`]), which was the last 2D case deferred here: **no 2D
//! gap remains** for the straight-edged loops Phase 0 builds, and everything
//! listed above is the 3D work Phase 6 owns. All three 2D passes read a loop's
//! **chord** polygon, so an arc bulging across something between its corners is
//! the one 2D case left open — and it wants a second `FlatEdge` variant in
//! [`kernel::geom::intersect`](crate::kernel::geom::intersect), not a traversal
//! here.
//!
//! They are also *refusal* limited, which is a second thing and narrower since
//! `0.4j`: [`shell_contains_point`] answers `None` near a face, `probe_vertices`
//! reads `None` as no evidence, so a shell every one of whose vertices lands on
//! a face of the other is reported clean whatever it does elsewhere. The band is
//! against the **trimmed** face now rather than the unbounded surface, so a
//! coplanar point off the face is decided and the family that motivated `0.4j` —
//! a full-height shaft, refused at every corner because the corners are on the
//! host's cap *planes* — is caught. Sampling more than the corners is the
//! remaining move, and it is Phase 6's for the same reason as the two above.
//!
//! The 2D crossing tests fail open in the same direction and for a reason worth
//! stating, because `kernel/ops/extrude.rs` makes the **opposite** call on the
//! very same verdict: two edges within `join` of one another without cleanly
//! crossing — [`Crossing::Indeterminate`] — are not a defect here. A hole drawn
//! flush against its boundary lands in that band, as does a loop that touches
//! itself without passing through, and a validator that condemned either would
//! make geometry the modeller can legitimately build unrepresentable.
//! `extrude` refuses the same profile because refusing *input* costs a redraw,
//! where refusing *stored* geometry costs the model.
//!
//! The one exception is the band's **exact** limit, and it is TOOL-305's: a
//! hole whose every corner lies *on* the boundary ring and whose signed area
//! cancels the boundary's to tolerance is not near-boundary geometry but an
//! exact coincidence, which is decidable today and never legitimate — the
//! face bounds no material (measured 2026-08-16: a [0,10]² cap carrying a
//! genuine 2 m² hole and the coincident ring reports **-40 m³**, the small
//! hole's void hanging under a cap that is not there).
//! [`Defect::FaceBoundsNoMaterial`] closes that case without moving the
//! convention for everything else in the band, which stays refused rather
//! than condemned.
//!
//! Manifoldness is checked exactly where it can be: **at edges**
//! ([`Defect::NonManifoldEdge`], exactly two uses) and **at vertices**
//! ([`Defect::VertexPinchedShell`], the link condition — the faces meeting at a
//! vertex must form *one* cycle through the edges incident there, so two
//! tetrahedra welded at a vertex are caught even though every edge still has
//! two uses). The third place a complex can be non-manifold is **at a face**,
//! as two solids sharing one face with material on both sides, and the reason
//! this module used to defer it to Phase 6 was wrong — worth correcting here
//! rather than deleting, since the same mistake is available to the next
//! reader. The deferral said the check needs the sidedness test of
//! [`shell_contains_point`] *at* the shared face, where that sampler is
//! vertex-sampled and refusal-limited (above), so it concluded the question
//! was unanswerable until sidedness is exact. It is not: nothing has to be
//! asked *at* the face. Step a probe `≫ join` off it along its normal and the
//! point is outside the refusal band **by construction**, which turns the
//! question into two ordinary decided containment queries — one per side.
//! [`shells_share_face`] is that seam.
//!
//! What is genuinely Phase 6's is the *producer* and the *area* half. No
//! Phase 0 op builds two material shells at all — a solid is one outer shell
//! and its voids, and material on both sides of a face between those is not a
//! configuration they can reach — so the seam has no caller here and no
//! [`Defect`] variant behind it: a variant no producer can raise is a
//! diagnostic nobody can act on. And coincidence is certified at the probe's
//! one seed point, not over an area; two faces that overlap *partly* are a
//! face-face intersection, which is union's own machinery. Union is what
//! mass-produces shared-face configurations, and this seam is where its
//! validator hook lands.
//!
//! A validator that is honest about its blind spots is worth more than one that
//! implies it has none: a caller may read "no defects" as "these invariants
//! hold", never as "this solid is sound in every respect".

use super::carrier::Surface;
use super::handle::{EdgeId, FaceId, LoopId, ShellId, SolidId, VertexId};
use super::id::{FaceRole, FaceSet, NameRole};
use super::topology::Topology;
use crate::kernel::geom::contain::ring_contains;
use crate::kernel::geom::intersect::{edges_cross, segment_distance, Crossing, FlatEdge};
use crate::kernel::geom::Line2;
use crate::kernel::geotrait::{ParametricCurve, ParametricSurface, SearchNearestParameter};
use crate::kernel::tol::Tolerance;
use glam::{DVec2, DVec3};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// How many points along each edge are tested against the face's surface.
///
/// Endpoints alone would be enough for a straight edge on a plane, and that is
/// all of Phase 0 — but a chord's endpoints lying on a surface says nothing
/// about the arc between them, and the first curved face would silently pass.
const LOOP_SAMPLES: usize = 5;

/// A reference to any topological entity, for diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EntityRef {
    /// A vertex.
    Vertex(VertexId),
    /// An edge.
    Edge(EdgeId),
    /// A loop.
    Loop(LoopId),
    /// A face.
    Face(FaceId),
    /// A shell.
    Shell(ShellId),
    /// A solid.
    Solid(SolidId),
}

impl fmt::Display for EntityRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (kind, id) = match self {
            Self::Vertex(id) => ("vertex", id.entity()),
            Self::Edge(id) => ("edge", id.entity()),
            Self::Loop(id) => ("loop", id.entity()),
            Self::Face(id) => ("face", id.entity()),
            Self::Shell(id) => ("shell", id.entity()),
            Self::Solid(id) => ("solid", id.entity()),
        };
        write!(f, "{kind} {}v{}", id.index(), id.generation())
    }
}

/// Vertex, edge, face and inner-loop counts for a shell, from which its genus
/// follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EulerCounts {
    /// Distinct vertices.
    pub vertices: usize,
    /// Distinct edges.
    pub edges: usize,
    /// Faces.
    pub faces: usize,
    /// Inner loops ("rings") summed over all faces.
    pub rings: usize,
}

impl EulerCounts {
    /// `V - E + F - R`, the Euler characteristic of the shell.
    pub const fn characteristic(&self) -> i64 {
        self.vertices as i64 - self.edges as i64 + self.faces as i64 - self.rings as i64
    }

    /// Genus, from the Euler-Poincare formula `V - E + F - R = 2 - 2G`.
    ///
    /// `None` when no such `G` exists — an odd characteristic or one above 2 —
    /// which means the counts are mutually inconsistent and the shell is not a
    /// closed orientable surface, whatever the local checks say. This is the one
    /// invariant here that is *global*: it catches a shell that is locally
    /// perfect everywhere and still not a surface.
    ///
    /// The counts alone are a **necessary** condition, never sufficient: they
    /// add over a shell's connected components, so two disjoint surfaces in one
    /// shell read as one — a sphere beside a torus gives `chi = 2 + 0 = 2`,
    /// `Some(0)`. Sufficiency is what [`Defect::DisconnectedShell`] restores
    /// beside [`Defect::NonManifoldEdge`], [`Defect::InconsistentOrientation`]
    /// and [`Defect::VertexPinchedShell`]: one consistently oriented component,
    /// 2-manifold at every edge *and* every vertex, with `chi = 2` is a sphere
    /// by the classification theorem. That certificate covers the **abstract
    /// complex** — the combinatorial surface the counts describe; the
    /// **embedding** is not checked, so a geometrically self-intersecting
    /// realisation of a sphere complex still certifies here.
    pub const fn genus(&self) -> Option<u32> {
        let twice = 2 - self.characteristic();
        if twice < 0 || twice % 2 != 0 {
            return None;
        }
        Some((twice / 2) as u32)
    }
}

/// One way a topology can be wrong.
///
/// `PartialEq` but not `Eq`: several variants carry the measured distance, which
/// is what makes a diagnostic actionable ("0.004 m out" is a modelling mistake,
/// "1e-9 m out" is a tolerance that wants raising).
#[derive(Clone, Debug, PartialEq)]
pub enum Defect {
    /// The entity validation was asked about does not resolve.
    Unknown(EntityRef),
    /// `owner` references `target`, which does not resolve.
    Dangling {
        /// The entity holding the handle.
        owner: EntityRef,
        /// The handle that does not resolve.
        target: EntityRef,
    },
    /// A loop walks no edges.
    EmptyLoop(LoopId),
    /// A shell bounds no faces.
    EmptyShell(ShellId),
    /// Consecutive edge uses do not share a vertex, so the loop is not a cycle.
    OpenLoop {
        /// The loop.
        boundary: LoopId,
        /// Index of the use whose end vertex does not start the next one.
        at: usize,
    },
    /// An edge's curve is too short to be geometry.
    DegenerateCurve(EdgeId),
    /// A face's surface does not span two dimensions.
    DegenerateSurface(FaceId),
    /// An edge's bounding vertex is not where its curve ends.
    VertexOffCurve {
        /// The edge.
        edge: EdgeId,
        /// The vertex that does not sit on the curve's end.
        vertex: VertexId,
        /// How far off, in metres.
        distance: f64,
    },
    /// An edge of a face's loop does not lie on that face's surface.
    LoopOffSurface {
        /// The face.
        face: FaceId,
        /// The offending edge.
        edge: EdgeId,
        /// The largest deviation found along the edge, in metres.
        distance: f64,
    },
    /// A loop winds the wrong way about its face's surface normal: an outer
    /// boundary anticlockwise, a hole clockwise.
    ///
    /// Local orientation cannot see this — every edge still has two faces
    /// walking it in opposite directions — and neither can the counts. What it
    /// breaks is *area*: a hole wound like a boundary adds its area to the face
    /// instead of removing it, so the solid gains volume when a hole is punched
    /// through it.
    LoopWindingReversed {
        /// The face.
        face: FaceId,
        /// The loop that winds the wrong way.
        boundary: LoopId,
        /// Whether that loop is the face's outer boundary.
        outer: bool,
    },
    /// A projection needed by a check could not be computed at all — a
    /// degenerate surface, or a non-finite coordinate.
    UndeterminedProjection {
        /// The face whose surface was projected onto.
        face: FaceId,
        /// The edge being projected.
        edge: EdgeId,
    },
    /// A recorded pcurve does not trace its edge on the face's surface.
    PCurveOffEdge {
        /// The face whose parameter space the pcurve lives in.
        face: FaceId,
        /// The edge the pcurve claims to represent.
        edge: EdgeId,
        /// The largest deviation found, in metres.
        distance: f64,
    },
    /// A face on a grid-bounded surface has an edge use with no pcurve.
    ///
    /// Planar faces need no pcurve (the surface's own projection recovers one
    /// exactly), but a heightfield's grid is bounded and its parameter space
    /// *is* model `(x, y)`: without the recorded pcurve there is no exact
    /// winding or containment question to ask of a loop at all, and
    /// `check_loop_winding`'s 3D vector-area fallback is only a tangent-plane
    /// approximation on this carrier. F9a makes the pcurve the heightfield
    /// face's contract rather than its option — which is what the slot on
    /// [`EdgeUse`](super::entity::EdgeUse) was reserved for (D17).
    MissingPCurve {
        /// The face whose parameter space the pcurve should live in.
        face: FaceId,
        /// The edge whose use carries no pcurve.
        edge: EdgeId,
    },
    /// An edge of a closed shell is not used by exactly two faces.
    NonManifoldEdge {
        /// The edge.
        edge: EdgeId,
        /// How many face uses it has.
        uses: usize,
    },
    /// Both faces walk an edge the same way, so the shell is not orientable.
    InconsistentOrientation {
        /// The edge.
        edge: EdgeId,
    },
    /// Two distinct vertices are the same point, so they should be one vertex.
    CoincidentVertices {
        /// The earlier vertex in arena order.
        first: VertexId,
        /// The later one.
        second: VertexId,
        /// Their separation, in metres.
        distance: f64,
    },
    /// A shell's normals point the wrong way: an outer shell must enclose
    /// positive volume and a void negative.
    InvertedShell {
        /// The shell.
        shell: ShellId,
        /// Its signed volume, in cubic metres.
        volume: f64,
    },
    /// A shell's faces form more than one connected component, adjacency
    /// measured face-to-face through shared edges.
    ///
    /// [`Shell`](super::entity::Shell)'s own doc — "a connected set of faces" —
    /// is a property `add_shell` cannot check (adjacency needs the arenas), so
    /// this is where it is enforced, one BFS over
    /// [`Topology::edge_adjacency`]. Every local check passes on the
    /// counter-example this variant exists for: two disjoint closed components
    /// in one shell give every edge exactly two consistently-walked uses, and
    /// the Euler counts *add over the components*, so a sphere beside a torus
    /// reads `chi = 2 + 0 = 2`, [`EulerCounts::genus`] `Some(0)` — one surface
    /// too many, reported as a sound shell (measured by the 2026-08-14
    /// evaluation: with 2-manifold consistent-orientation edges this check is
    /// what turns `chi = 2` into a *certificate* of sphericity by the
    /// classification theorem — necessary **and** sufficient — where without
    /// it the genus answer is necessary only, which is what TOOL-190's doc
    /// restatement pairs with). Phase 6's booleans mass-produce exactly this
    /// input family.
    ///
    /// Carries `components`, not just the shell, because "how many pieces did
    /// you put in one shell" is the evidence a fix needs — the same reason
    /// [`Defect::NonManifoldEdge`] carries the use count. One component is
    /// named, as [`Defect::LoopsCross`] names one loop of a pair: the other is
    /// implied, and a second id would say nothing the count does not.
    DisconnectedShell {
        /// The shell.
        shell: ShellId,
        /// How many edge-connected components its faces form (two or more).
        components: usize,
        /// A face of one of them, in the shell's own face order.
        face: FaceId,
    },
    /// The faces meeting at a vertex form more than one cycle through the
    /// edges incident there — the link condition fails, so the neighbourhood
    /// of the vertex is not a disk and the shell is not a 2-manifold *at the
    /// vertex*, however sound it is at every edge.
    ///
    /// The canonical shape is two tetrahedra welded base-to-base at exactly
    /// one shared vertex: every edge still has exactly two consistently-walked
    /// uses (each tetrahedron is sound on its own), so
    /// [`Defect::NonManifoldEdge`] and [`Defect::InconsistentOrientation`] are
    /// blind, and the Euler counts see only the symptom — one identification
    /// drops `chi` by 1 to 3, which admits no genus, where an even count
    /// would have shown nothing at all. The walk that *does* see it is local:
    /// at the weld, the six incident edges pair the six faces into **two**
    /// cycles — one per tetrahedron — where a manifold vertex pairs its faces
    /// into exactly one.
    ///
    /// `check_shell_connectedness` also fires on this input — the weld's two
    /// halves share no edge, so they are two edge-connected components — and
    /// deliberately keeps firing (TOOL-200 replaces the *message*, never the
    /// traversal): both verdicts are true, a validator must not fail open on
    /// a shape it cannot classify, and this variant says the sharper thing —
    /// the weld is non-manifold *at the vertex*, not disconnected at the
    /// edges. `pieces` carries the cycle count, not the vertex alone, for the
    /// same reason [`Defect::DisconnectedShell`] carries `components`: "how
    /// many pieces meet here" is the evidence a fix needs.
    VertexPinchedShell {
        /// The shell.
        shell: ShellId,
        /// The vertex whose link is not one cycle.
        vertex: VertexId,
        /// How many cycles the faces meeting there form (two or more).
        pieces: usize,
    },
    /// The shell's counts admit no integer genus, so it is not a closed
    /// orientable surface.
    EulerInconsistent {
        /// The shell.
        shell: ShellId,
        /// The counts that failed.
        counts: EulerCounts,
    },
    /// More faces meet at a vertex than a [`FaceSet`] can hold, so no name can
    /// record what generates it (**D27**).
    ///
    /// **A ceiling, not a genericity rule** — which is the whole of `0.4f`.
    /// This was `NonGenericVertex` and fired whenever the count was not
    /// *exactly* three, because `0.3`'s scheme named a vertex by exactly three
    /// faces. D25 makes four ordinary rather than degenerate: grid-aligned
    /// architecture has two solids meeting exactly, so refusing four would mean
    /// refusing legal buildings, and Phase 6's booleans would have to perturb
    /// sound geometry to satisfy a naming scheme.
    ///
    /// So this reports a limit of *this kernel*, not a fault in the model, and
    /// that is why it carries both numbers rather than pointing at the vertex
    /// and stopping. Raising [`FaceSet::MAX`] costs one constant and rewrites no
    /// stored name (D27 defines identity over the generators present), so the
    /// first refusal reported here is the evidence for raising it — and evidence
    /// has to say *how far* over the line the case was.
    UnnameableVertex {
        /// The vertex.
        vertex: VertexId,
        /// How many faces meet there — the arity a name would have to record.
        faces: usize,
        /// The most a name can record: [`FaceSet::MAX`] as it stood when the
        /// check ran. Recorded rather than left to the reader to look up, so a
        /// defect that outlives a raise still says which ceiling it hit.
        ceiling: usize,
    },
    /// An entity's name uses a role of the wrong arity — a face named as an
    /// edge, a solid not named `Body`.
    NameRoleMismatch(EntityRef),
    /// An entity's name claims generating faces that are not the ones the
    /// topology records as adjacent to it.
    NameAdjacencyMismatch(EntityRef),
    /// A void is not inside the solid it hollows out.
    ///
    /// Every shell can be perfect on its own and the solid still describe
    /// nothing: `solid_volume` sums outer and voids, so a cavity a metre outside
    /// its body reports a plausible number for a body that does not exist —
    /// worse than a refusal, because a rebuild loop believes it.
    ShellNotContained {
        /// The void.
        shell: ShellId,
        /// A vertex of it found outside the outer shell.
        vertex: VertexId,
    },
    /// Two voids of one solid share material, so the volume they remove is
    /// counted twice.
    ShellsOverlap {
        /// The void `vertex` belongs to.
        shell: ShellId,
        /// The void it was found inside.
        other: ShellId,
        /// The vertex of `shell` that lies inside `other`.
        vertex: VertexId,
    },
    /// A face's hole is not inside that face's outer boundary.
    ///
    /// The same failure as [`Defect::ShellNotContained`] one level down, and it
    /// costs the same thing: the hole's area is subtracted from a boundary it
    /// never overlapped, so the face — and the solid swept from it — measures
    /// less material than it bounds.
    LoopNotContained {
        /// The face.
        face: FaceId,
        /// Its inner loop, found (partly) outside the outer one.
        boundary: LoopId,
    },
    /// Two loops of one face are wrongly placed against **each other**: they
    /// share area they must not.
    ///
    /// Two shapes reach this, and `0.4l` widened it from the first to both —
    /// which is the extension its own **D12** note reserved, so the variant is
    /// unchanged and only its traversal grew:
    ///
    /// - a hole and the loop it *crosses*, edge against edge: every corner of
    ///   the hole is where it should be and an edge between two of them is not.
    ///   `other` is the outer boundary when the hole leaves the face through a
    ///   reflex notch, and a sibling hole when two holes interlock.
    /// - a hole nested **inside another hole**, whose rings cross nothing at
    ///   all, so only a corner test sees it. Its area is then subtracted twice.
    ///
    /// Separate from [`Defect::LoopNotContained`] because the two say different
    /// things to whoever has to fix the solid, and the line between them is
    /// *which loops*, not which test found it. That one names a hole in the
    /// wrong place against the face's **boundary** — the same failure as
    /// [`Defect::ShellNotContained`] one level down — and this one names a
    /// **pair**, as [`Defect::ShellsOverlap`] does at the shell level, for the
    /// same reason: naming one of two loops sends the reader hunting for the
    /// other. `kernel/ops/extrude.rs` splits its own diagnosis along the same
    /// line (`HoleOutsideBoundary` against `CrossingRings`), and a producer and
    /// a validator disagreeing about what to call one fault is how the two stop
    /// being readable together.
    ///
    /// The name says `Cross` because that is what raises it in the common case;
    /// [`Display`](fmt::Display) deliberately does **not**, since a nested pair
    /// crosses nowhere and a diagnostic that sent its reader looking for an
    /// intersection there would cost more than the sharper wording buys.
    LoopsCross {
        /// The face.
        face: FaceId,
        /// The inner loop in the wrong place: the one whose edge left, or the
        /// one found inside another hole.
        boundary: LoopId,
        /// The loop it crossed, or the hole that swallowed it.
        other: LoopId,
    },
    /// One loop of a face passes through itself: a bow tie, a figure of eight,
    /// any ring two of whose non-adjacent edges intersect.
    ///
    /// Such a loop bounds no region — its lobes wind opposite ways, so the
    /// signed area a cap and [`Topology::solid_volume`](super::Topology::solid_volume)
    /// read is their *difference* rather than the material the modeller drew.
    /// Measured by `0.4m` on 2026-08-08, both silently: a 6x6x1 prism whose only
    /// hole is the symmetric bow tie `(1,1) (1,4) (4,1) (4,4)` reports the full
    /// **36 m³**, the hole removing nothing at all; the lopsided
    /// `(5,5) (5,1) (1,4) (1,1)` reports a plausible **34 m³** where its
    /// footprint leaves 28.86. `kernel/ops/extrude.rs` refuses both profiles as
    /// `SelfIntersectingRing`, which is the producer half of the same rule.
    ///
    /// **A new variant rather than [`Defect::LoopsCross`] with `boundary ==
    /// other`, decided by `0.4m` and recorded as its D12 note.** Every pair
    /// variant here — this one, [`Defect::ShellsOverlap`] — exists to name *two*
    /// entities, because naming one of two sends the reader hunting for the
    /// other. This fault has one entity, and a pair variant repeating it would
    /// tell the reader to go looking for a second loop that does not exist.
    /// The loop is also the whole of the fix: the modeller redraws that ring,
    /// which is why no pair of crossing *edges* is carried either — the chord
    /// polygon this is measured on (see [`ring_self_crosses`]) would name the
    /// wrong two the day a loop has arcs, where "this ring crosses itself"
    /// survives the same change.
    LoopSelfCrosses {
        /// The face.
        face: FaceId,
        /// The loop that crosses itself. Either the outer boundary or a hole —
        /// unlike a winding, the rule does not differ between them.
        boundary: LoopId,
    },
    /// A hole is **coincident** with its face's outer boundary, so the face
    /// bounds no material: the hole subtracts the boundary's whole area and
    /// leaves nothing.
    ///
    /// Every existing check fails open on this face, which is why it is a
    /// variant of its own (TOOL-305, measured 2026-08-16 on the
    /// mathematical-soundness panel's counterexample: a [0,10]² cap carrying a
    /// genuine 2 m² hole and a second hole drawn exactly on the boundary —
    /// `validate_solid` returned `[]` while `solid_volume` reported **-40 m³**,
    /// the small hole's void hanging under a cap that is not there). The corner
    /// test refuses: a corner
    /// *on* the boundary ring is within `join` of it, so
    /// [`polygon_contains_point`] answers `None` and a refusal is no evidence.
    /// The crossing test refuses: coincident edges are
    /// [`Crossing::Indeterminate`], never [`Crossing::Crosses`], and the
    /// module-header convention reads the band as undecidable, not guilty. And
    /// the two are right to refuse *in general* — that convention keeps
    /// legitimately-buildable geometry representable.
    ///
    /// What closes the case is that exact coincidence is decidable where the
    /// band's near-misses are not, and is never legitimate. Every corner of
    /// the hole lies within `join` of the boundary ring **and** the two rings
    /// span the same area to tolerance, which no hole a modeller can draw
    /// inside a face satisfies: the exact-band reading is a defect, not a
    /// refusal. This is the one **embedding** defect decidable with today's
    /// chord geometry; the general face-face intersection check is Phase 6's,
    /// and its report reuses this variant's shape (D12, recorded in
    /// `PLAN.d/TOOL-305.md`).
    FaceBoundsNoMaterial {
        /// The face.
        face: FaceId,
        /// Its hole, coincident with the outer boundary.
        boundary: LoopId,
    },
}

impl fmt::Display for Defect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(what) => write!(f, "{what} does not exist"),
            Self::Dangling { owner, target } => {
                write!(f, "{owner} references {target}, which does not exist")
            }
            Self::EmptyLoop(id) => write!(f, "loop {} walks no edges", id.entity().index()),
            Self::EmptyShell(id) => write!(f, "shell {} bounds no faces", id.entity().index()),
            Self::OpenLoop { boundary, at } => write!(
                f,
                "loop {} does not close: use {at} ends at a different vertex than use {} starts",
                boundary.entity().index(),
                at + 1
            ),
            Self::DegenerateCurve(id) => {
                write!(f, "edge {} has collapsed to a point", id.entity().index())
            }
            Self::DegenerateSurface(id) => write!(
                f,
                "face {}'s surface does not span two dimensions",
                id.entity().index()
            ),
            Self::VertexOffCurve {
                edge,
                vertex,
                distance,
            } => write!(
                f,
                "edge {}'s curve misses its {} by {distance} m",
                edge.entity().index(),
                EntityRef::Vertex(*vertex)
            ),
            Self::LoopOffSurface {
                face,
                edge,
                distance,
            } => write!(
                f,
                "edge {} strays {distance} m off face {}'s surface",
                edge.entity().index(),
                face.entity().index()
            ),
            Self::LoopWindingReversed {
                face,
                boundary,
                outer,
            } => write!(
                f,
                "loop {} winds the wrong way for {} of face {}",
                boundary.entity().index(),
                if *outer { "the boundary" } else { "a hole" },
                face.entity().index()
            ),
            Self::UndeterminedProjection { face, edge } => write!(
                f,
                "edge {} cannot be projected onto face {}'s surface",
                edge.entity().index(),
                face.entity().index()
            ),
            Self::PCurveOffEdge {
                face,
                edge,
                distance,
            } => write!(
                f,
                "the pcurve for edge {} on face {} strays {distance} m from the edge",
                edge.entity().index(),
                face.entity().index()
            ),
            Self::MissingPCurve { face, edge } => write!(
                f,
                "edge {} on face {} records no pcurve, which a grid-bounded surface requires",
                edge.entity().index(),
                face.entity().index()
            ),
            Self::NonManifoldEdge { edge, uses } => write!(
                f,
                "edge {} is used by {uses} faces, not 2",
                edge.entity().index()
            ),
            Self::InconsistentOrientation { edge } => write!(
                f,
                "both faces walk edge {} the same way",
                edge.entity().index()
            ),
            Self::CoincidentVertices {
                first,
                second,
                distance,
            } => write!(
                f,
                "{} and {} are {distance} m apart",
                EntityRef::Vertex(*first),
                EntityRef::Vertex(*second)
            ),
            Self::InvertedShell { shell, volume } => write!(
                f,
                "shell {} encloses {volume} m3, so its normals point the wrong way",
                shell.entity().index()
            ),
            Self::DisconnectedShell {
                shell,
                components,
                face,
            } => write!(
                f,
                "shell {}'s faces fall into {components} pieces: face {} is not edge-connected to the rest",
                shell.entity().index(),
                face.entity().index()
            ),
            Self::VertexPinchedShell {
                shell,
                vertex,
                pieces,
            } => write!(
                f,
                "shell {} is pinched at {}: the faces meeting there form {pieces} cycles, not one",
                shell.entity().index(),
                EntityRef::Vertex(*vertex)
            ),
            Self::EulerInconsistent { shell, counts } => write!(
                f,
                "shell {} has V{} - E{} + F{} - R{} = {}, which is no closed orientable surface",
                shell.entity().index(),
                counts.vertices,
                counts.edges,
                counts.faces,
                counts.rings,
                counts.characteristic()
            ),
            Self::UnnameableVertex {
                vertex,
                faces,
                ceiling,
            } => write!(
                f,
                "{faces} faces meet at {}, more than the {ceiling} a name can record",
                EntityRef::Vertex(*vertex)
            ),
            Self::NameRoleMismatch(what) => write!(f, "{what} carries a name of the wrong kind"),
            Self::NameAdjacencyMismatch(what) => write!(
                f,
                "{what}'s name claims generating faces it is not adjacent to"
            ),
            Self::ShellNotContained { shell, vertex } => write!(
                f,
                "void {} is not inside its solid: {} lies outside the outer shell",
                shell.entity().index(),
                EntityRef::Vertex(*vertex)
            ),
            Self::ShellsOverlap {
                shell,
                other,
                vertex,
            } => write!(
                f,
                "voids {} and {} overlap: {} is inside both",
                shell.entity().index(),
                other.entity().index(),
                EntityRef::Vertex(*vertex)
            ),
            Self::LoopNotContained { face, boundary } => write!(
                f,
                "loop {} is a hole of face {} but is not inside its boundary",
                boundary.entity().index(),
                face.entity().index()
            ),
            Self::LoopsCross {
                face,
                boundary,
                other,
            } => write!(
                f,
                "loops {} and {} of face {} overlap: a hole lies inside the boundary and clear of every other hole",
                boundary.entity().index(),
                other.entity().index(),
                face.entity().index()
            ),
            Self::LoopSelfCrosses { face, boundary } => write!(
                f,
                "loop {} of face {} crosses itself, so it bounds no region",
                boundary.entity().index(),
                face.entity().index()
            ),
            Self::FaceBoundsNoMaterial { face, boundary } => write!(
                f,
                "loop {} is coincident with face {}'s outer boundary, so the face bounds no material",
                boundary.entity().index(),
                face.entity().index()
            ),
        }
    }
}

/// Check a whole solid: every shell, plus the two rules only a solid can state
/// — the outer shell encloses material and the voids remove it, and each void
/// is somewhere the material actually is.
///
/// Returns every defect found, in a deterministic order, or an empty vector for
/// a valid solid.
pub fn validate_solid(topo: &Topology, solid: SolidId, tol: &Tolerance) -> Vec<Defect> {
    let Some(entity) = topo.solid(solid) else {
        return vec![Defect::Unknown(EntityRef::Solid(solid))];
    };
    let mut defects = Vec::new();
    if !matches!(entity.name().role(), NameRole::Body) {
        defects.push(Defect::NameRoleMismatch(EntityRef::Solid(solid)));
    }

    let mut every_shell_sound = true;
    for (position, shell) in entity.shells().enumerate() {
        let shell_defects = validate_shell(topo, shell, tol);
        // The volume of a shell that is not a closed orientable surface is not
        // a number worth reporting on: a single missing face makes it arbitrary,
        // and an "inverted shell" defect on top of a "non-manifold edge" one
        // sends the reader after the wrong problem.
        let sound = shell_defects.is_empty();
        every_shell_sound &= sound;
        defects.extend(shell_defects);
        if !sound {
            continue;
        }
        let Some(volume) = topo.signed_volume(shell) else {
            continue;
        };
        let outer = position == 0;
        if (outer && volume <= 0.0) || (!outer && volume >= 0.0) {
            defects.push(Defect::InvertedShell { shell, volume });
        }
    }

    // "Inside which shell" is only a question once every shell is a surface, for
    // the same reason the volume above is: a shell with a hole in it does not
    // divide space, so a containment answer over one would be arbitrary.
    if every_shell_sound {
        check_shell_containment(topo, entity, tol, &mut defects);
    }
    defects
}

/// Each void inside the outer shell, and no two voids inside one another.
///
/// Order is fixed by [`Solid::voids`](super::entity::Solid::voids): every
/// [`Defect::ShellNotContained`] first, in void order, then every
/// [`Defect::ShellsOverlap`] in pair order. At most one defect per void and one
/// per pair — a void wholly outside its solid has eight vertices outside it, and
/// eight identical diagnostics say nothing the first does not.
fn check_shell_containment(
    topo: &Topology,
    solid: &super::entity::Solid,
    tol: &Tolerance,
    defects: &mut Vec<Defect>,
) {
    let voids = solid.voids();
    for &shell in voids {
        if let Some(vertex) = probe_vertices(topo, solid.outer(), shell, false, tol) {
            defects.push(Defect::ShellNotContained { shell, vertex });
        }
    }

    for (index, &first) in voids.iter().enumerate() {
        for &second in &voids[index + 1..] {
            // Boxes that do not overlap prove no vertex of either is inside the
            // other, so the sums are skipped. Boxes that *do* overlap prove
            // nothing at all, which is why this is only ever an early exit.
            //
            // The box is over the shell's vertices, so it under-bounds a shell
            // with arcs on it; that can only make this skip a pair it should
            // have summed, which loses a defect rather than inventing one.
            if let (Some(a), Some(b)) = (shell_bounds(topo, first), shell_bounds(topo, second)) {
                if boxes_apart(a, b) {
                    continue;
                }
            }
            let found = probe_vertices(topo, first, second, true, tol)
                .map(|vertex| (second, first, vertex))
                .or_else(|| {
                    probe_vertices(topo, second, first, true, tol)
                        .map(|vertex| (first, second, vertex))
                });
            if let Some((shell, other, vertex)) = found {
                defects.push(Defect::ShellsOverlap {
                    shell,
                    other,
                    vertex,
                });
            }
        }
    }
}

/// The first vertex of `probe`, in id order, that [`shell_contains_point`]
/// answers `inside` for against `container`.
///
/// `None` covers both "no such vertex" and "undetermined", which is what makes
/// this fail open: a vertex whose containment cannot be decided is not evidence
/// of anything.
fn probe_vertices(
    topo: &Topology,
    container: ShellId,
    probe: ShellId,
    inside: bool,
    tol: &Tolerance,
) -> Option<VertexId> {
    topo.shell_vertices(probe)?.into_iter().find(|&id| {
        topo.vertex(id)
            .and_then(|vertex| shell_contains_point(topo, container, vertex.point(), tol))
            == Some(inside)
    })
}

/// Axis-aligned bounds of a shell's **vertices**. `None` if a handle is dead or
/// a coordinate is not finite.
///
/// Vertex bounds **under-bound an arc shell** — the arcs can bulge past every
/// corner they connect — so the [`boxes_apart`] skip built on them is exact for
/// planar shells only: the day an arc-bounded shell exists (D17), the skip
/// becomes an unsound one and silently loses defects.
fn shell_bounds(topo: &Topology, shell: ShellId) -> Option<(DVec3, DVec3)> {
    let mut min = DVec3::splat(f64::INFINITY);
    let mut max = DVec3::splat(f64::NEG_INFINITY);
    for id in topo.shell_vertices(shell)? {
        let point = topo.vertex(id)?.point();
        min = min.min(point);
        max = max.max(point);
    }
    (min.is_finite() && max.is_finite()).then_some((min, max))
}

/// Whether two boxes are separated along some axis.
fn boxes_apart((min_a, max_a): (DVec3, DVec3), (min_b, max_b): (DVec3, DVec3)) -> bool {
    (0..3).any(|axis| max_a[axis] < min_b[axis] || max_b[axis] < min_a[axis])
}

/// Is `p` inside the region `shell` bounds?
///
/// `None` means **undetermined**, not "no": the answer is refused whenever `p`
/// is within `tol.join()` of one of the shell's **trimmed faces**, which is this
/// module's one tolerance rule applied to a point rather than to a pair of
/// vertices. A void may legitimately touch the wall of its solid, and
/// `loop_polygon` returns a *chord* polygon, so a shell bounded by arcs is
/// approximated — refusing to answer near a face is what keeps both of those
/// from being reported as defects. Over-refusing is the safe direction; a caller
/// must treat `None` as "do not report anything".
///
/// **The refusal band follows the vertex-bounded chord hull.** Refusing near a
/// face decides nothing only where the *real* boundary could lie — and on a
/// planar shell the band covers that completely, because a plane's chord hull
/// contains the face: sound for planar shells by that precondition, not by
/// theorem. Where the real surface can leave the chord hull (D17's arcs), the
/// band does not follow it, and a point sitting in the gap is *decided*
/// against a boundary the model never built.
///
/// **The band is against the trimmed face, not against the unbounded surface**
/// (`0.4j`). The cheap form — refuse the moment any face's *surface* comes
/// within `tol.join()` — refuses every point coplanar with any face's plane
/// however far away it is, and the callers above read that refusal as no
/// evidence: a full-height shaft, a void spanning its host's own base and top
/// planes and placed entirely outside the material, has every one of its probe
/// vertices on a cap plane, so a body whose cavity is not in it validated
/// **clean**. So a point in the band of a face's surface is projected onto that
/// surface and tested against the face's loops ([`face_covers_point`]): on the
/// face, or too close to call, and the answer is still refused; decidedly off
/// it, and the point is *decided* instead of abstained on.
///
/// A face contributes exactly zero to the sum below in that second case — a
/// planar region subtends no solid angle at a point in its own plane and outside
/// it — so the face is skipped rather than fanned. That is not an optimisation:
/// evaluating the fan there would sample [`triangle_solid_angle`] at its branch
/// cut, where a coplanar triangle's scalar triple product is zero to rounding
/// and `atan2` swings between `+pi` and `-pi` on the sign of the noise. The
/// substituted zero is the solid angle at `p`'s *projection*, which differs from
/// `p` by at most `tol.join()` — the band this predicate answers within anyway.
///
/// **Winding number by solid angle, not by ray casting.** Sum the signed solid
/// angles of the shell's triangles (Van Oosterom-Strackee): `|Omega|` is `4*pi`
/// inside and `0` outside, so `> 2*pi` decides it. A ray cast would need a
/// direction that misses every vertex and edge, and "pick another direction and
/// retry" is a *nondeterministic* validator, which this module is not. The
/// decisive argument is reuse, though: the sum runs over exactly the surface
/// decomposition [`Topology::signed_volume`] already trusts — a fan over each
/// loop's polygon, signed by the face's orientation, so a hole loop subtracts —
/// and if one is right the other is. There is no second notion of "the surface
/// of this shell" to keep in step.
///
/// That the fan is taken from an arbitrary vertex is exact rather than
/// convenient: the fan triangles form a chain whose boundary is the loop, all of
/// them lie in the face's plane, and a chain confined to a plane cannot enclose
/// a point off that plane — which the tolerance band above guarantees `p` is.
///
/// The extension this leaves room for (**D12**) is Phase 6's booleans, which
/// produce multi-shell solids in bulk and need this same predicate, as does
/// sub-object selection. Hence a free `pub fn` over `(&Topology, ShellId,
/// DVec3, &Tolerance)` rather than a loop inlined into
/// [`check_shell_containment`]: a second copy of point-in-shell is the one
/// duplication this module can least afford.
///
/// `None` also when a handle is dead or a coordinate is not finite. Cost is
/// `O(faces * vertices)`; this is validation, not a per-frame path.
pub fn shell_contains_point(
    topo: &Topology,
    shell: ShellId,
    p: DVec3,
    tol: &Tolerance,
) -> Option<bool> {
    if !p.is_finite() {
        return None;
    }
    let faces = topo.shell(shell)?.faces();
    let mut omega = 0.0;
    for &face_id in faces {
        let face = topo.face(face_id)?;
        // The surface is unbounded, so being in its band is only half a
        // question; the trimmed face answers the other half.
        if face.surface().distance_to_point(p, tol)? <= tol.join() {
            if face_covers_point(topo, face_id, p, tol)? {
                return None;
            }
            // Coplanar with this face's extension and off the face itself: zero
            // solid angle, exactly, and the walk carries on to the next face.
            continue;
        }
        let sign = face.orientation().sign();
        for loop_id in face.loops() {
            omega += sign * fan_solid_angle(&topo.loop_polygon(loop_id)?, p);
        }
    }
    omega
        .is_finite()
        .then_some(omega.abs() > 2.0 * std::f64::consts::PI)
}

/// Does the **trimmed** face cover `p` — is `p`'s projection onto the face's
/// surface inside the outer loop and outside every hole?
///
/// Only asked of a point already within `tol.join()` of the surface, and only by
/// [`shell_contains_point`], which reads the three answers as: `Some(true)`
/// refuse, `Some(false)` this face subtends nothing, `None` refuse. The middle
/// one is what `0.4j` bought — the point is on the face's *plane* and off the
/// *face*.
///
/// **Through the surface, never through an assumed plane** (**D12**). The
/// projection is [`SearchNearestParameter`], the frame is the surface's own
/// normal at the foot, and the boundary is whatever [`Topology::loop_polygon`]
/// returns — so the extension already on the roadmap twice (`0.5c` refines
/// arc-sided faces, D17 puts a cylinder in Phase 6) costs a surface method and
/// a finer polygon here, not a rewrite of the containment walk. The flattening
/// is an isometry for a plane and a tangent approximation for anything else,
/// which is the same standing this module's other loop tests already have.
///
/// **On a heightfield face the band and the foot are both measured against the
/// *seeded cell's* local foot** (`carrier.rs`'s `distance_to_point` contract):
/// a probe displaced laterally past a ridge is answered against the cell the
/// seed chose — `Some`, never refused. The refusal band is local to the seed,
/// and a cross-ridge containment answer is the seeded cell's own.
///
/// Holes are excluded rather than ignored: a point projecting into a face's hole
/// is not on the face, and in a closed shell the faces bounding that hole get
/// their own turn in the walk. `None` when a handle is dead, the frame is
/// unusable, or the projection lands within `tol.join()` of a loop — the last
/// being [`polygon_contains_point`]'s own refusal, which is the boundary case
/// this predicate must not decide.
fn face_covers_point(topo: &Topology, face_id: FaceId, p: DVec3, tol: &Tolerance) -> Option<bool> {
    let face = topo.face(face_id)?;
    let surface = face.surface();
    let (u, v) = surface.search_nearest_parameter(p, None, tol, 32)?;
    let foot = surface.subs(u, v);
    let (right, up) = tangent_frame(surface.normal(u, v))?;
    // `p` itself flattens to the origin by construction: `foot` is its nearest
    // point on the surface, so what is left of `p - foot` is along the normal,
    // which this frame drops. Flattening it would only add rounding.
    let ring = |id: LoopId| -> Option<Vec<DVec2>> {
        Some(
            topo.loop_polygon(id)?
                .iter()
                .map(|&q| {
                    let offset = q - foot;
                    DVec2::new(offset.dot(right), offset.dot(up))
                })
                .collect(),
        )
    };

    if !polygon_contains_point(&ring(face.outer())?, DVec2::ZERO, tol)? {
        return Some(false);
    }
    for &inner in face.inners() {
        if polygon_contains_point(&ring(inner)?, DVec2::ZERO, tol)? {
            return Some(false);
        }
    }
    Some(true)
}

/// How far off a shared face each sidedness probe steps, in units of
/// `tol.join()`.
///
/// The probe has one job — clear [`shell_contains_point`]'s refusal band,
/// which is exactly `tol.join()` wide — and everything it buys past that it
/// pays for in the depth of material it then needs to land in. Eight joins is
/// ~80 µm at the defaults: a factor of eight no rounding can bridge (`tol.rs`
/// bounds coordinates to ~1e4 m, where an f64 ulp is ~2e-12 m), and still
/// under a tenth of a millimetre, which is below the thinnest slab a modeller
/// working in metres draws.
const PROBE_JOINS: f64 = 8.0;

/// The first coincident face pair of shells `a` and `b`, in `(a, b)` face
/// order, that the two shells lie on **opposite sides of**: the region `a`
/// bounds on one side of the shared face, the region `b` bounds on the other.
///
/// For two shells that both carry material that is **face-level
/// non-manifoldness** — two solids sharing one face, the third place a
/// complex can be non-manifold after [`Defect::NonManifoldEdge`] (at an edge)
/// and [`Defect::VertexPinchedShell`] (at a vertex). This predicate answers
/// only the sidedness half, because that is all a shell can be asked: which
/// side of the face it bounds. Which side has *material* on it depends on the
/// shells' roles — a void bounds the empty side — so reading a `Some` as a
/// defect is the caller's step, and today no caller in this module can take
/// it (see the module header: Phase 0 builds no configuration that reaches
/// here).
///
/// # Why it does not need exact sidedness at the face
///
/// [`shell_contains_point`] refuses within `tol.join()` of a trimmed face, so
/// asking it *on* the shared face refuses by construction — which is what the
/// old deferral here mistook for the question being unanswerable. Offsetting
/// the probe is the answer: an interior point `q` of the shared face, stepped
/// `PROBE_JOINS · join` along the face normal to either side, gives two points
/// the sampler decides ordinarily. Both offsets are the same distance from the
/// shared face, so neither side is privileged, and the verdict is
///
/// ```text
/// a_plus != a_minus  &&  b_plus != b_minus  &&  a_plus != b_plus
/// ```
///
/// — each shell on exactly one side, and not the same one. A void flush
/// against the wall of its own solid, the configuration the refusal band
/// exists to protect, fails the third clause: both shells contain the *inward*
/// probe and neither contains the outward one.
///
/// # What it needs to be true, and what it does when it is not
///
/// `None` is both "no such pair" and "undetermined", the same fail-open
/// contract [`probe_vertices`] has: a refusal is not evidence of anything.
/// Three preconditions, each failing in that direction:
///
/// - **Coincidence is certified at one point, not over an area** — so this is
///   sound but not complete. The seed is the centroid of `a`'s face, and the
///   pair is only considered when that point lies on `b`'s *trimmed* face with
///   the two surface normals parallel. A `Some` is therefore always a real
///   two-sided adjacency *somewhere*, including when the faces overlap only
///   partly and the seed happens to land in the overlap. What is missed is the
///   overlap the seed misses, and finding one by area is face-face
///   intersection, which is Phase 6's.
/// - **Each shell must carry `PROBE_JOINS · join` of depth** normal to the
///   shared face. A slab thinner than the probe puts the offset point out the
///   far side, and the pair reads as one-sided: a missed report, never a
///   false one.
/// - **On a folded carrier the probe clears `s·sin φ + d·cos φ`, not `d`.**
///   The band is 3D Euclidean distance to the surface (`carrier.rs`,
///   `distance_to_point`), so on a plane a normal offset of `d` clears exactly
///   `d`. On a heightfield seeded `s` from a grid line whose cells meet at
///   angle φ, the neighbouring cell comes that much nearer — `d·cos φ` at the
///   fold itself — and worse, the measurement does not see it: it is bound to
///   the seeded cell, so it reports `d` and the probe is *decided* where the
///   real surface would have it refused. Measured 2026-08-16 on a 10:1 cliff,
///   a probe 8 joins clear by the band's own arithmetic had surface 0.8 joins
///   from it. At survey slopes cos φ ≈ 1 and none of this bites; at a cliff a
///   caller has to lengthen the probe, seed it away from the fold, or take the
///   verdict as undecided.
///
/// Cost is `O(faces(a) · faces(b))` projections, with the four containment
/// walks only on a certified pair; this is validation, not a per-frame path.
///
/// The extension this leaves room for (**D12**) is Phase 6's union, which
/// produces shared-face configurations in bulk: the [`Defect`] variant and the
/// traversal that raises it land on top of this signature rather than in place
/// of it, and the face pair is already the diagnostic such a variant wants.
pub fn shells_share_face(
    topo: &Topology,
    a: ShellId,
    b: ShellId,
    tol: &Tolerance,
) -> Option<(FaceId, FaceId)> {
    let faces_a = topo.shell(a)?.faces();
    let faces_b = topo.shell(b)?.faces();
    for &face_a in faces_a {
        // An unusable seed is this face's own failure, not the pair's: carry
        // on to the next one rather than abandoning the scan.
        let Some((seed, normal)) = face_probe_seed(topo, face_a, tol) else {
            continue;
        };
        for &face_b in faces_b {
            if face_carries_point(topo, face_b, seed, normal, tol) != Some(true) {
                continue;
            }
            if shells_on_opposite_sides(topo, a, b, seed, normal, tol) == Some(true) {
                return Some((face_a, face_b));
            }
        }
    }
    None
}

/// An interior point of `face`'s trimmed region and the unit surface normal
/// there, for [`shells_share_face`] to probe either side of.
///
/// The centroid of the outer loop's chord polygon, projected onto the surface.
/// A centroid is not inside a non-convex ring in general, which is why the
/// result is checked against [`face_covers_point`] rather than assumed: a face
/// whose centroid misses it yields no seed and is skipped, one more case the
/// area half (Phase 6) subsumes. `None` also for a dead handle, a projection
/// that does not converge, or a normal a degenerate carrier cannot give.
fn face_probe_seed(topo: &Topology, face: FaceId, tol: &Tolerance) -> Option<(DVec3, DVec3)> {
    let entity = topo.face(face)?;
    let polygon = topo.loop_polygon(entity.outer())?;
    if polygon.is_empty() {
        return None;
    }
    let centroid = polygon.iter().sum::<DVec3>() / polygon.len() as f64;
    let surface = entity.surface();
    // The same trial count `face_covers_point` projects with, for the same
    // reason: one projection contract across this module's face queries.
    let (u, v) = surface.search_nearest_parameter(centroid, None, tol, 32)?;
    let foot = surface.subs(u, v);
    let normal = surface.normal(u, v).normalize_or_zero();
    if !foot.is_finite() || !normal.is_finite() || normal == DVec3::ZERO {
        return None;
    }
    face_covers_point(topo, face, foot, tol)?.then_some((foot, normal))
}

/// Is `point` on `face`'s trimmed region, with `face` tangent to the plane
/// `normal` defines there?
///
/// The local coincidence certificate [`shells_share_face`] probes behind: not
/// "these two faces are the same face", which is an area question, but "this
/// one point is on both of them, and they are not crossing there". The
/// tangency clause is what excludes a pair that *meets* at the seed rather
/// than coinciding — two faces at an angle share a line, and offsetting along
/// one's normal says nothing about the other. Sign-insensitive
/// ([`Tolerance::parallel`]): two shells sharing a face have their outward
/// normals antiparallel there, which is the case this is for.
fn face_carries_point(
    topo: &Topology,
    face: FaceId,
    point: DVec3,
    normal: DVec3,
    tol: &Tolerance,
) -> Option<bool> {
    let surface = topo.face(face)?.surface();
    if surface.distance_to_point(point, tol)? > tol.join() {
        return Some(false);
    }
    let (u, v) = surface.search_nearest_parameter(point, None, tol, 32)?;
    if !tol.parallel(surface.normal(u, v), normal) {
        return Some(false);
    }
    face_covers_point(topo, face, point, tol)
}

/// Does each shell bound exactly one side of the face through `seed`, and not
/// the same side?
///
/// The four containment queries of [`shells_share_face`], read as a truth
/// table. `None` the moment any one of them is refused — with a probe placed
/// `PROBE_JOINS` joins clear of the shared face that means some *other* face
/// runs within the band of it, and a partial table decides nothing.
fn shells_on_opposite_sides(
    topo: &Topology,
    a: ShellId,
    b: ShellId,
    seed: DVec3,
    normal: DVec3,
    tol: &Tolerance,
) -> Option<bool> {
    let step = normal * PROBE_JOINS * tol.join();
    let (plus, minus) = (seed + step, seed - step);
    let a_plus = shell_contains_point(topo, a, plus, tol)?;
    let a_minus = shell_contains_point(topo, a, minus, tol)?;
    let b_plus = shell_contains_point(topo, b, plus, tol)?;
    let b_minus = shell_contains_point(topo, b, minus, tol)?;
    Some(a_plus != a_minus && b_plus != b_minus && a_plus != b_plus)
}

/// Solid angle subtended at `p` by one loop's polygon, fan-triangulated from its
/// first point — the solid-angle twin of `topology::fan_volume`, and the same
/// decomposition.
fn fan_solid_angle(polygon: &[DVec3], p: DVec3) -> f64 {
    if polygon.len() < 3 {
        return 0.0;
    }
    let apex = polygon[0] - p;
    polygon[1..]
        .windows(2)
        .map(|w| triangle_solid_angle(apex, w[0] - p, w[1] - p))
        .sum()
}

/// Signed solid angle of the triangle `(a, b, c)` seen from the origin, by Van
/// Oosterom and Strackee's closed form.
///
/// `tan(Omega / 2)` is the scalar triple product over
/// `|a||b||c| + (a.b)|c| + (a.c)|b| + (b.c)|a|`, evaluated with `atan2` so the
/// quadrant is not lost. Every intermediate is a product of three lengths, so
/// coordinates bounded to ~1e4 m (see `tol.rs`) leave ~290 orders of headroom.
fn triangle_solid_angle(a: DVec3, b: DVec3, c: DVec3) -> f64 {
    let (la, lb, lc) = (a.length(), b.length(), c.length());
    let numerator = a.dot(b.cross(c));
    let denominator = la * lb * lc + a.dot(b) * lc + a.dot(c) * lb + b.dot(c) * la;
    2.0 * numerator.atan2(denominator)
}

/// Check one closed shell.
///
/// Every shell reachable from a [`Solid`](super::entity::Solid) must be closed,
/// so this reports an edge with anything other than two face uses — an **open**
/// shell handed here is measured against closure and fails it, which is exactly
/// what an open shell under a solid still means (`TOOL-421` changed nothing
/// about this path). A shell standing as its own *root* is
/// [`validate_shell_root`]'s, where openness is the stated contract rather
/// than a defect.
pub fn validate_shell(topo: &Topology, shell: ShellId, tol: &Tolerance) -> Vec<Defect> {
    let Some(entity) = topo.shell(shell) else {
        return vec![Defect::Unknown(EntityRef::Shell(shell))];
    };
    let mut defects = Vec::new();
    if entity.is_empty() {
        defects.push(Defect::EmptyShell(shell));
    }

    for &face in entity.faces() {
        check_face(topo, EntityRef::Shell(shell), face, tol, &mut defects);
    }

    // Everything below needs adjacency, which needs every handle to resolve.
    // The dangling handles themselves were reported above.
    let Some(adjacency) = topo.edge_adjacency(shell) else {
        return defects;
    };
    check_shell_connectedness(shell, entity.faces(), &adjacency, &mut defects);
    check_vertex_links(topo, shell, &adjacency, EdgePairing::Closed, &mut defects);
    let mut vertex_faces: BTreeMap<VertexId, BTreeSet<FaceId>> = BTreeMap::new();

    for (&edge_id, uses) in &adjacency {
        let Some(edge) = topo.edge(edge_id) else {
            continue;
        };
        if edge.curve().is_degenerate(tol) {
            defects.push(Defect::DegenerateCurve(edge_id));
        } else {
            check_edge_endpoints(topo, edge_id, tol, &mut defects);
        }
        for vertex in [edge.start(), edge.end()] {
            let entry = vertex_faces.entry(vertex).or_default();
            entry.extend(uses.iter().map(|u| u.face()));
        }

        if uses.len() != 2 {
            defects.push(Defect::NonManifoldEdge {
                edge: edge_id,
                uses: uses.len(),
            });
            continue;
        }
        if uses[0].orientation() == uses[1].orientation() {
            defects.push(Defect::InconsistentOrientation { edge: edge_id });
        }
        check_edge_name(topo, edge_id, uses[0].face(), uses[1].face(), &mut defects);
    }

    for (&vertex, faces) in &vertex_faces {
        check_vertex_name(topo, vertex, faces, &mut defects);
    }
    check_coincident_vertices(
        topo,
        &vertex_faces.keys().copied().collect::<Vec<_>>(),
        tol,
        &mut defects,
    );

    if let Some(counts) = euler_counts(topo, shell) {
        if counts.genus().is_none() {
            defects.push(Defect::EulerInconsistent { shell, counts });
        }
    }
    defects
}

/// Check one shell standing as its own **root** — the second root kind
/// (`TOOL-421`): a sheet body, outside any solid.
///
/// The arm split is on what the shell *states*. A closed shell root is handed
/// to [`validate_shell`] whole — a body that claims closure is held to it. An
/// **open** shell root is validated under the relaxed rules the module header
/// lists, closure exempt because openness is the type's own statement
/// ([`Shell::open`](super::entity::Shell::open)):
///
/// - every per-face check runs unchanged — loops close (an open *shell* is not
///   an open *loop*), wind correctly, lie on their surfaces, carry their
///   pcurves, contain their holes;
/// - the **≤2-manifold rule holds**: an edge used by three or more faces is
///   [`Defect::NonManifoldEdge`] on a sheet exactly as on a solid — only the
///   "exactly two" floor is waived, a boundary edge being what open *means*;
/// - **orientation consistency holds** where two faces do share an edge
///   ([`Defect::InconsistentOrientation`]), which is what keeps a sheet
///   orientable and its two sides meaningful;
/// - connectedness ([`Defect::DisconnectedShell`]) and the link condition
///   ([`Defect::VertexPinchedShell`]) hold, the latter read as
///   manifold-**with-boundary**: a boundary vertex's faces form one fan
///   rather than one cycle, so a one-use edge pairs nothing and breaks
///   nothing, while two sheets welded at a single vertex still report;
/// - coincident vertices ([`Defect::CoincidentVertices`]) and the per-edge
///   geometry checks ([`Defect::DegenerateCurve`],
///   [`Defect::VertexOffCurve`]) hold;
/// - a named root must be named as what it is — a body
///   ([`Defect::NameRoleMismatch`] otherwise).
///
/// **Exempt, and why.** Signed volume and the Euler genus are statements about
/// closed surfaces — a disk's characteristic is 1, which the closed formula
/// reads as inconsistent, and an open sheet encloses nothing — so neither is
/// asked. The edge/vertex **name-adjacency** checks are exempt because a
/// lifted piece's names record the derivation each entity had in its *source*
/// body (`copy_face_as_shell` remints the feature and keeps the roles); the
/// piece's own adjacency cannot witness that derivation — its boundary edges
/// have one face where the name says two met — so the agreement question has
/// no honest answer here. Name *injectivity* is still enforced at the mint
/// (`copy_face_as_shell` refuses an aliasing plan) and reported by
/// [`NameIndex::collisions`](super::NameIndex::collisions).
///
/// Returns every defect found, deterministically ordered, or an empty vector —
/// same contract as [`validate_solid`].
pub fn validate_shell_root(topo: &Topology, shell: ShellId, tol: &Tolerance) -> Vec<Defect> {
    let Some(entity) = topo.shell(shell) else {
        return vec![Defect::Unknown(EntityRef::Shell(shell))];
    };
    if !entity.is_open() {
        return validate_shell(topo, shell, tol);
    }
    let mut defects = Vec::new();
    if let Some(name) = entity.name() {
        if !matches!(name.role(), NameRole::Body) {
            defects.push(Defect::NameRoleMismatch(EntityRef::Shell(shell)));
        }
    }
    if entity.is_empty() {
        defects.push(Defect::EmptyShell(shell));
    }

    for &face in entity.faces() {
        check_face(topo, EntityRef::Shell(shell), face, tol, &mut defects);
    }

    let Some(adjacency) = topo.edge_adjacency(shell) else {
        return defects;
    };
    check_shell_connectedness(shell, entity.faces(), &adjacency, &mut defects);
    check_vertex_links(
        topo,
        shell,
        &adjacency,
        EdgePairing::ManifoldWithBoundary,
        &mut defects,
    );

    let mut vertices: BTreeSet<VertexId> = BTreeSet::new();
    for (&edge_id, uses) in &adjacency {
        let Some(edge) = topo.edge(edge_id) else {
            continue;
        };
        if edge.curve().is_degenerate(tol) {
            defects.push(Defect::DegenerateCurve(edge_id));
        } else {
            check_edge_endpoints(topo, edge_id, tol, &mut defects);
        }
        vertices.insert(edge.start());
        vertices.insert(edge.end());

        if uses.len() > 2 {
            defects.push(Defect::NonManifoldEdge {
                edge: edge_id,
                uses: uses.len(),
            });
            continue;
        }
        if uses.len() == 2 && uses[0].orientation() == uses[1].orientation() {
            defects.push(Defect::InconsistentOrientation { edge: edge_id });
        }
    }

    check_coincident_vertices(
        topo,
        &vertices.into_iter().collect::<Vec<_>>(),
        tol,
        &mut defects,
    );
    defects
}

/// A shell's faces must form **one** component, adjacency measured
/// face-to-face through shared edges — the invariant
/// [`Shell`](super::entity::Shell) states and `add_shell` cannot check, since
/// resolving the handles needs the arenas. One BFS over the same
/// [`Topology::edge_adjacency`] map the manifoldness checks read: two faces
/// are neighbours when some edge is used by both.
///
/// The counter-example is a sphere beside a torus in one shell (`V24, E36,
/// F16, R2`): every edge has two consistently-walked uses, and the Euler
/// counts *add over the components* — `chi = 2 + 0 = 2`,
/// [`EulerCounts::genus`] `Some(0)` — so nothing else in this module sees it,
/// and the genus answer reads as a sphere certificate for a shell holding two
/// surfaces. With this check beside [`Defect::NonManifoldEdge`] and
/// [`Defect::InconsistentOrientation`], `chi = 2` certifies a sphere by the
/// classification theorem (necessary **and** sufficient); without it the genus
/// is necessary only. Phase 6's booleans mass-produce disjoint face sets in
/// one shell, so the gap is not a corner case. See [`Defect::DisconnectedShell`].
///
/// Adjacency through edges, not vertices — and a weld at a single shared
/// vertex therefore trips this check: two tetrahedra sharing one vertex and
/// no edge form two edge-connected components, so [`Defect::DisconnectedShell`]
/// fires where the *sharper* diagnosis is TOOL-200's link-condition walk (a
/// weld is non-manifold at the vertex, not disconnected at the edges). That
/// over-diagnosis is deliberate and recorded here: a validator must not fail
/// open on a shape it cannot classify, the weld is genuinely not one
/// 2-manifold surface, and a vertex weld is not legitimate geometry Phase 0
/// builds — so firing costs a true-but-coarse message on an input nobody
/// produces, where staying silent would cost the gap this check exists to
/// close. TOOL-200 replaces the message, never the traversal.
///
/// The traversal runs over the adjacency map's keys, so an edge with any use
/// count connects the faces that use it. A face that touches no other — one
/// shell of two disjoint tetra faces, or every shared edge already reported
/// `NonManifoldEdge` with one use — is its own component and is caught by the
/// same BFS. Faces are visited in the shell's own slot order, so the named
/// component is deterministic across runs.
fn check_shell_connectedness(
    shell: ShellId,
    faces: &[FaceId],
    adjacency: &super::topology::EdgeAdjacency,
    defects: &mut Vec<Defect>,
) {
    let mut neighbours: BTreeMap<FaceId, BTreeSet<FaceId>> = BTreeMap::new();
    for uses in adjacency.values() {
        for a in uses {
            for b in uses {
                if a.face() != b.face() {
                    neighbours.entry(a.face()).or_default().insert(b.face());
                }
            }
        }
    }

    let mut remaining: BTreeSet<FaceId> = faces.iter().copied().collect();
    let mut components = 0usize;
    let mut first_component_face = None;
    while let Some(&seed) = remaining.iter().next() {
        components += 1;
        // `face` names the first component found, which is the one the shell's
        // face order leads with — usually the "rest" the message speaks of.
        if components == 1 {
            first_component_face = Some(seed);
        }
        let mut frontier = vec![seed];
        remaining.remove(&seed);
        while let Some(face) = frontier.pop() {
            for &next in neighbours.get(&face).into_iter().flatten() {
                if remaining.remove(&next) {
                    frontier.push(next);
                }
            }
        }
    }

    if components > 1 {
        defects.push(Defect::DisconnectedShell {
            shell,
            components,
            face: first_component_face.expect("one BFS per component"),
        });
    }
}

/// What a one-use edge means to the link condition — the only clause on which
/// the closed and the open ([`validate_shell_root`]) walks disagree.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EdgePairing {
    /// A closed shell: every edge must pair two faces, so any other use count
    /// voids the premise at both endpoint vertices.
    Closed,
    /// An open shell root: a one-use edge is boundary, admissible by
    /// definition — it pairs nothing. Two uses pair as ever; three or more
    /// still void the premise.
    ManifoldWithBoundary,
}

/// The **link condition** at every vertex of a closed shell: the faces meeting
/// at a vertex must form exactly **one** cycle, consecutive faces paired by an
/// edge incident at that vertex. On a 2-manifold the link of a vertex is a
/// single loop — the neighbourhood of the vertex is a disk — so a shell whose
/// faces form two cycles about one vertex is two surfaces welded at a point:
/// non-manifold *at the vertex*, which [`Defect::VertexPinchedShell`] reports.
///
/// The traversal is a local echo of [`check_shell_connectedness`], one level
/// down: where that check asks whether the *shell's* faces form one
/// edge-connected piece, this one asks whether the faces **at each vertex**
/// do. Two faces are neighbours here when some edge ends at the vertex and is
/// used by both — the same [`Topology::edge_adjacency`] map, read per vertex
/// rather than per shell. The weld of two tetrahedra is what the edge checks
/// cannot say: every edge has two consistently-walked uses, and only this
/// walk sees the faces pair into two cycles, one per tetrahedron.
///
/// Sound shells fire nothing: a manifold vertex pairs its faces into exactly
/// one cycle, whatever their number — three at a box corner, four where a
/// D25 grid wall meets a slab, five at a pyramid apex — so the ceiling
/// [`Defect::UnnameableVertex`] guards and this invariant are different
/// questions, and only the ceiling is genericity. A vertex whose incident
/// edges are already reported [`Defect::NonManifoldEdge`] is *skipped* here
/// rather than diagnosed twice: the link condition's premise is two uses per
/// edge, and a verdict stacked on a broken premise would read as a second
/// fault where there is one. One defect per vertex, in the adjacency map's
/// deterministic key order, and a shell with no edges has no vertices to walk.
///
/// `pairing` is the one place the closed and the open walks differ
/// (`TOOL-421`): under [`EdgePairing::Closed`] a one-use edge breaks the
/// premise exactly as three uses do, while under
/// [`EdgePairing::ManifoldWithBoundary`] it pairs nothing and breaks nothing —
/// the link of a boundary vertex is a *fan*, one connected piece, so the same
/// component count reads it correctly, and two sheets welded at a single
/// vertex still form two pieces and report.
fn check_vertex_links(
    topo: &Topology,
    shell: ShellId,
    adjacency: &super::topology::EdgeAdjacency,
    pairing: EdgePairing,
    defects: &mut Vec<Defect>,
) {
    // Faces meeting at each vertex, and the partner each incident edge pairs
    // them through: for an edge used by exactly two faces, each is the other's
    // neighbour across that edge. An edge with any other use count pairs
    // nothing — its defect is already recorded — so `partners` stays a true
    // pairing and the BFS below reads cycles, never a multiply-used edge's
    // clique.
    let mut vertex_faces: BTreeMap<VertexId, BTreeSet<FaceId>> = BTreeMap::new();
    let mut partners: BTreeMap<(VertexId, FaceId), BTreeSet<FaceId>> = BTreeMap::new();
    // Vertices an already-broken edge touches: an edge with any use count but
    // two is reported as `NonManifoldEdge`, and the link condition's premise
    // (a true pairing) fails there — so the vertex is skipped below rather
    // than diagnosed twice.
    let mut broken: BTreeSet<VertexId> = BTreeSet::new();
    for (&edge_id, uses) in adjacency {
        let Some(edge) = topo.edge(edge_id) else {
            continue;
        };
        for &vertex in &[edge.start(), edge.end()] {
            vertex_faces
                .entry(vertex)
                .or_default()
                .extend(uses.iter().map(|u| u.face()));
            if uses.len() == 2 {
                let (a, b) = (uses[0].face(), uses[1].face());
                partners.entry((vertex, a)).or_default().insert(b);
                partners.entry((vertex, b)).or_default().insert(a);
            } else if uses.len() != 1 || pairing == EdgePairing::Closed {
                broken.insert(vertex);
            }
            // A one-use edge under `ManifoldWithBoundary` pairs nothing and
            // breaks nothing: it is the boundary the policy admits.
        }
    }

    for (vertex, faces) in vertex_faces {
        if broken.contains(&vertex) {
            continue;
        }
        // One BFS over the partner relation per cycle of the link. A face left
        // unvisited after the first BFS belongs to a second surface welded at
        // this vertex.
        let mut remaining: BTreeSet<FaceId> = faces;
        let mut pieces = 0usize;
        while let Some(&seed) = remaining.iter().next() {
            pieces += 1;
            let mut frontier = vec![seed];
            remaining.remove(&seed);
            while let Some(face) = frontier.pop() {
                for &next in partners.get(&(vertex, face)).into_iter().flatten() {
                    if remaining.remove(&next) {
                        frontier.push(next);
                    }
                }
            }
        }
        if pieces > 1 {
            defects.push(Defect::VertexPinchedShell {
                shell,
                vertex,
                pieces,
            });
        }
    }
}

/// Vertex, edge, face and ring counts for a shell — the inputs to the
/// Euler-Poincare formula. `None` if any handle in the shell is dead.
pub fn euler_counts(topo: &Topology, shell: ShellId) -> Option<EulerCounts> {
    let faces = topo.shell(shell)?.faces();
    let rings = faces
        .iter()
        .map(|&f| Some(topo.face(f)?.inners().len()))
        .sum::<Option<usize>>()?;
    Some(EulerCounts {
        vertices: topo.shell_vertices(shell)?.len(),
        edges: topo.shell_edges(shell)?.len(),
        faces: faces.len(),
        rings,
    })
}

/// Structure and geometry of one face: its loops close, and they lie on its
/// surface.
fn check_face(
    topo: &Topology,
    owner: EntityRef,
    face_id: FaceId,
    tol: &Tolerance,
    defects: &mut Vec<Defect>,
) {
    let Some(face) = topo.face(face_id) else {
        defects.push(Defect::Dangling {
            owner,
            target: EntityRef::Face(face_id),
        });
        return;
    };
    if face.surface().is_degenerate(tol) {
        defects.push(Defect::DegenerateSurface(face_id));
    }
    if !matches!(face.name().role(), NameRole::Face(_)) {
        defects.push(Defect::NameRoleMismatch(EntityRef::Face(face_id)));
    }

    for (position, loop_id) in face.loops().enumerate() {
        check_loop_winding(topo, face_id, loop_id, position == 0, tol, defects);
        let Some(boundary) = topo.edge_loop(loop_id) else {
            defects.push(Defect::Dangling {
                owner: EntityRef::Face(face_id),
                target: EntityRef::Loop(loop_id),
            });
            continue;
        };
        if boundary.is_empty() {
            defects.push(Defect::EmptyLoop(loop_id));
            continue;
        }

        let uses = boundary.uses();
        for (index, edge_use) in uses.iter().enumerate() {
            let Some((_, ends_at)) = topo.use_vertices(edge_use) else {
                defects.push(Defect::Dangling {
                    owner: EntityRef::Loop(loop_id),
                    target: EntityRef::Edge(edge_use.edge()),
                });
                continue;
            };
            let next = &uses[(index + 1) % uses.len()];
            // Vertex *identity*, not proximity: two coincident-but-distinct
            // vertices would leave the shell torn along that seam while every
            // distance check passed.
            if topo.use_vertices(next).map(|(starts, _)| starts) != Some(ends_at) {
                defects.push(Defect::OpenLoop {
                    boundary: loop_id,
                    at: index,
                });
            }
            check_edge_on_face(topo, face_id, edge_use, tol, defects);
        }
    }

    // Both planar passes read the same flattening, so it is computed once here
    // rather than by each: the frame costs a `search_nearest_parameter` per
    // face, and `0.4m` made it every face's cost rather than only a holed
    // face's. The self test runs first because a ring that crosses itself makes
    // the containment answers *about it* the nonzero-winding reading of a shape
    // with no inside — one defensible answer among several, and the reader who
    // sees both defects knows which to fix first.
    //
    // On a pcurve-carrying carrier (F9a's heightfield, the first) the rings
    // are the pcurves themselves: the parameter space is an isometry of model
    // `(x, y)` there, so the answers stay exact — the tangent-frame flattening
    // is a plane's luxury and an approximation anywhere else.
    if let Some(loops) = flatten_face_loops(topo, face_id, tol) {
        check_loop_self_crossing(face_id, &loops, tol, defects);
        check_loop_containment(face_id, &loops, tol, defects);
    }
}

/// Every loop of a face — outer first, then its holes in order — projected into
/// one 2D frame in which containment questions are asked.
///
/// Two frames, chosen by the carrier:
///
/// - **A heightfield face** flattens to its loops' recorded pcurves. The grid's
///   parameter space *is* model `(x, y)` in metres, so the pcurve ring needs no
///   frame at all and is exact by construction — it is built from the edge
///   endpoints, not from a projection that could drift. A use without one is
///   [`Defect::MissingPCurve`]'s, recorded by [`check_edge_on_face`]; here it
///   skips the loop to the geometric form so the question still gets *an*
///   answer rather than none.
/// - **Anything else** — every planar face, which records no pcurve — flattens
///   into one orthonormal frame of the surface about a corner of the outer
///   loop, computed here rather than by each pass: the frame costs a
///   `search_nearest_parameter` per face, and `0.4m` made it every face's cost
///   rather than only a holed face's. Orthonormal rather than the surface's own
///   `(u, v)` — a plane's axes may be skewed and are not unit length, so a
///   distance measured in parameter space is not a distance in metres and every
///   tolerance band downstream would mean something different on each face.
///
/// One frame for the whole face, because the questions asked of the result
/// compare loops *with each other*: two loops flattened about different origins
/// would be compared in different coordinates.
///
/// `None` when the face, its outer loop or a usable frame does not resolve; the
/// defects for those are [`check_face`]'s, and reporting them again here would
/// send the reader after a second symptom. A *hole* whose polygon does not
/// resolve is skipped rather than fatal, for the same reason it was before
/// `0.4m` hoisted this out of [`check_loop_containment`]: one broken hole must
/// not silence the checks on its siblings.
///
/// The geometric polygons are **chords** — [`Topology::loop_polygon`] returns
/// one point per edge use — which is exact for the straight edges Phase 0 has.
/// See [`ring_self_crosses`] for the arc extension that reaches (**D12**).
fn flatten_face_loops(
    topo: &Topology,
    face_id: FaceId,
    tol: &Tolerance,
) -> Option<Vec<(LoopId, Vec<DVec2>)>> {
    let face = topo.face(face_id)?;

    if matches!(face.surface(), Surface::Heightfield(_)) {
        // A pcurve's contribution is its *start* point, respecting the use's
        // traversal direction: `loop_polygon` takes each use's starting vertex,
        // and this ring must address the same points in the same order.
        let pcurve_ring = |id: LoopId| -> Option<Vec<DVec2>> {
            topo.edge_loop(id)?
                .uses()
                .iter()
                .map(|edge_use| {
                    let pcurve = edge_use.pcurve()?;
                    let (t0, t1) = pcurve.parameter_range();
                    Some(pcurve.subs(if edge_use.orientation().is_reversed() {
                        t1
                    } else {
                        t0
                    }))
                })
                .collect()
        };
        if let Some(outer) = pcurve_ring(face.outer()) {
            let mut loops: Vec<(LoopId, Vec<DVec2>)> = Vec::with_capacity(1 + face.inners().len());
            loops.push((face.outer(), outer));
            for &inner in face.inners() {
                let Some(ring) = pcurve_ring(inner) else {
                    continue;
                };
                loops.push((inner, ring));
            }
            return Some(loops);
        }
        // A loop with a missing pcurve falls through to the geometric form.
    }

    let outer = topo.loop_polygon(face.outer())?;
    let &origin = outer.first()?;
    let surface = face.surface();
    let (u, v) = surface.search_nearest_parameter(origin, None, tol, 32)?;
    let (right, up) = tangent_frame(surface.normal(u, v))?;
    let flatten = |p: DVec3| {
        let offset = p - origin;
        DVec2::new(offset.dot(right), offset.dot(up))
    };

    let mut loops: Vec<(LoopId, Vec<DVec2>)> = Vec::with_capacity(1 + face.inners().len());
    loops.push((face.outer(), outer.iter().map(|&p| flatten(p)).collect()));
    for &inner in face.inners() {
        let Some(polygon) = topo.loop_polygon(inner) else {
            continue;
        };
        loops.push((inner, polygon.iter().map(|&p| flatten(p)).collect()));
    }
    Some(loops)
}

/// No loop of a face may cross itself.
///
/// `0.4m`, and the case both other planar passes are blind to *by construction*:
/// [`check_loop_containment`] compares a loop with some **other** loop, and a
/// bow tie is wrong all on its own. Nothing else in the module saw it — the
/// winding check reads a signed area, which a symmetric bow tie's two lobes
/// cancel to exactly zero, and [`Topology::solid_volume`](super::Topology::solid_volume)
/// reads the same cancelling sum, so the fault arrives as a plausible number
/// with no defect beside it. See [`Defect::LoopSelfCrosses`] for the two
/// measured fixtures.
///
/// Every loop, boundary and holes alike. An outer bow tie was *half* caught
/// before this, and by accident: the two checks that read a signed area see the
/// symptom — [`Defect::LoopWindingReversed`] when the larger lobe decides the
/// sign, [`Defect::InvertedShell`] when the lobes cancel to a shell enclosing
/// nothing — and each sends the reader after a winding or a normal that is not
/// the mistake. Measured 2026-08-08, the two diagnoses now behave differently,
/// and both correctly: the winding defect is a *face* defect and still fires
/// beside this one, while [`validate_solid`] refuses to read the volume of a
/// shell that has any defect at all, so the inverted-shell verdict is now
/// *replaced* by the cause. That rule predates this row and is the reason it
/// lands the right way round.
fn check_loop_self_crossing(
    face_id: FaceId,
    loops: &[(LoopId, Vec<DVec2>)],
    tol: &Tolerance,
    defects: &mut Vec<Defect>,
) {
    for (loop_id, ring) in loops {
        if ring_self_crosses(ring, tol) {
            defects.push(Defect::LoopSelfCrosses {
                face: face_id,
                boundary: *loop_id,
            });
        }
    }
}

/// A face's holes must lie inside its outer boundary, and clear of one another.
///
/// The same failure as [`Defect::ShellNotContained`] one level down, and one
/// dimension cheaper: every loop of a face is on one surface by construction, so
/// it can be flattened into one frame of that surface — [`flatten_face_loops`],
/// which since `0.4m` does that for the whole face and hands the result here —
/// and the questions asked in 2D.
///
/// Fails open exactly as [`shell_contains_point`] does, and reports at most one
/// defect per hole. Out-of-plane deviation is discarded here on purpose: a loop
/// that does not lie on its surface is [`Defect::LoopOffSurface`], and measuring
/// it twice would send the reader after the second symptom.
///
/// # Coincidence first, then corners, then edges (`0.4k`, TOOL-305)
///
/// The corner test alone was blind to a hole whose every corner sits inside a
/// **concave** boundary and whose edges leave it through the reflex notch, which
/// `0.4g` measured on the producer side on 2026-08-07: 2.7 m³ against a truth of
/// 3.2, and [`validate_solid`] returning `[]`. That is not the usual division of
/// labour failing to catch something — `extrude` promising never to build such a
/// profile is no backstop when producer and validator were written from the same
/// corners — so both halves are asked here.
///
/// The order is deliberate. The **coincidence** test (TOOL-305) runs before
/// either, because it answers the case both of them refuse: a hole drawn
/// exactly on its boundary, whose corners the corner test declines to place
/// and whose edges are `Crossing::Indeterminate` rather than `Crosses`. Then
/// the corner test, cheaper than the crossing one and matching `extrude`'s
/// order: where both can see one fault its diagnosis is the more specific,
/// naming a hole that is somewhere else rather than two edges that happen to
/// meet. Hence at most one defect per hole still. The crossing test also runs
/// when every corner was *refused*, which is the case a hole tangent to its
/// boundary produces.
///
/// # Hole against hole (`0.4l`)
///
/// Both questions are then asked of each **pair of holes**, which is the last
/// 2D case this module's header used to defer: two holes that share area
/// subtract it twice, so the face measures less material than it bounds —
/// [`Defect::ShellsOverlap`]'s failure one level down, and that variant exists
/// because the shell-level version was worth catching. The corner test carries
/// the *nested* pair, whose rings cross nowhere; the crossing test carries the
/// interlocked pair, whose corners are each outside the other hole. A pair that
/// merely straddles trips whichever runs first, and one defect per pair is all
/// either raises.
///
/// The traversal mirrors [`check_shell_containment`] deliberately, down to the
/// order defects come out in: every hole-against-boundary defect first, in the
/// face's own hole order, then every hole-against-hole defect in pair order.
/// A hole already reported against the boundary is **not** skipped here — a hole
/// in the wrong place can also swallow its neighbour, and the pair is a separate
/// thing to fix.
///
/// # The verdict is not here (`0.2b`)
///
/// "Do these two edges cross?" is
/// [`edges_cross`](crate::kernel::geom::intersect::edges_cross)'s question, in
/// [`kernel::geom::intersect`](crate::kernel::geom::intersect), which is where
/// `0.4g`'s straddle test and its `join` band live. A private copy here would be
/// the third, and two of the three would then drift. What stays is the traversal
/// — which loops to compare, and which [`Defect`] a crossing raises.
fn check_loop_containment(
    face_id: FaceId,
    loops: &[(LoopId, Vec<DVec2>)],
    tol: &Tolerance,
    defects: &mut Vec<Defect>,
) {
    let Some(((outer, boundary), holes)) = loops.split_first() else {
        return;
    };
    if holes.is_empty() {
        return;
    }

    for (inner, hole) in holes {
        if rings_coincident(boundary, hole, tol) {
            defects.push(Defect::FaceBoundsNoMaterial {
                face: face_id,
                boundary: *inner,
            });
        } else if any_corner(boundary, hole, false, tol) {
            defects.push(Defect::LoopNotContained {
                face: face_id,
                boundary: *inner,
            });
        } else if rings_cross(hole, boundary, tol) {
            defects.push(Defect::LoopsCross {
                face: face_id,
                boundary: *inner,
                other: *outer,
            });
        }
    }

    for (index, (first, first_ring)) in holes.iter().enumerate() {
        for (second, second_ring) in &holes[index + 1..] {
            // Same order of questions as `check_shell_containment`, and the same
            // reading of the pair: `boundary` is the loop found inside the
            // other, `other` the one containing it. A crossing pair contains
            // neither, so it takes the traversal's order — the fault is the
            // pair, and the two names are printed together.
            let found = any_corner(first_ring, second_ring, true, tol)
                .then_some((*second, *first))
                .or_else(|| {
                    any_corner(second_ring, first_ring, true, tol).then_some((*first, *second))
                })
                .or_else(|| rings_cross(first_ring, second_ring, tol).then_some((*second, *first)));
            if let Some((boundary, other)) = found {
                defects.push(Defect::LoopsCross {
                    face: face_id,
                    boundary,
                    other,
                });
            }
        }
    }
}

/// Is `hole` coincident with `boundary`, ring against ring — so a face
/// carrying it subtracts the boundary's whole area and bounds no material?
///
/// Both halves of the answer are decidable where the checks around them fail
/// open, which is the whole of [`Defect::FaceBoundsNoMaterial`]'s case:
///
/// - **Every corner of the hole lies on the boundary ring** — within `join`
///   of some edge of it, measured by [`segment_distance`] corner against
///   edge. This is exactly where [`polygon_contains_point`] *refuses* (its
///   band), so the corner and crossing tests above have nothing to say about
///   the pair.
/// - **The rings span the same area to tolerance**, by the shoelace sum —
///   compared against `join × perimeter`, metres against metres rather than
///   an area against a length (the category error this module's header and
///   [`side_distance`](crate::kernel::geom::intersect::side_distance) both
///   warn about). A corner-on-ring reading without the area arm would condemn
///   a legitimate **rectangular spiral** hole, whose innermost leg hugs the
///   boundary's corner points while spanning a fraction of its area.
///
/// Exact coincidence passes both arms and is never legitimate — the
/// fail-open convention (`Crossing::Indeterminate` is no defect) exists for
/// the *near*-boundary geometry a modeller can draw, and deliberately still
/// covers it: a hole half a `join` off the boundary keeps its refusal, as
/// `a_hole_crossing_its_boundary_is_reported_and_one_in_the_band_is_not`
/// pins. Non-finite arithmetic answers `false` rather than guess, in the
/// fail-open direction this module always picks for stored geometry.
///
/// Runs before the corner test in [`check_loop_containment`], so the one
/// exact-band shape that *is* a fault is named by its own variant rather
/// than falling through the refusal it lives behind.
fn rings_coincident(boundary: &[DVec2], hole: &[DVec2], tol: &Tolerance) -> bool {
    if boundary.len() < 3 || hole.len() < 3 {
        return false;
    }
    let join = tol.join();
    let every_corner_on = hole.iter().all(|&corner| {
        (0..boundary.len()).any(|j| {
            segment_distance(boundary[j], boundary[(j + 1) % boundary.len()], corner) <= join
        })
    });
    if !every_corner_on {
        return false;
    }
    let (outer_twice, hole_twice) = (twice_signed_area(boundary), twice_signed_area(hole));
    let perimeter: f64 = (0..boundary.len())
        .map(|j| boundary[j].distance(boundary[(j + 1) % boundary.len()]))
        .sum();
    let slack = join * perimeter.max(1.0);
    let area_gap = ((outer_twice + hole_twice) / 2.0).abs();
    area_gap.is_finite() && area_gap <= slack
}

/// Twice a closed ring's signed area, by the shoelace formula: positive for
/// an anticlockwise ring, so a boundary and a hole over the same footprint
/// carry opposite signs and cancel.
fn twice_signed_area(ring: &[DVec2]) -> f64 {
    (0..ring.len())
        .map(|j| ring[j].perp_dot(ring[(j + 1) % ring.len()]))
        .sum()
}

/// Does any corner of `probe` land `inside` (or, for `false`, outside)
/// `container`?
///
/// The 2D twin of [`probe_vertices`], and it fails open the same way: a corner
/// [`polygon_contains_point`] refuses to place — one within `tol.join()` of the
/// container's ring — answers neither question, so a hole drawn flush against
/// what it is being compared with is no evidence of anything. That convention is
/// this module's header's, and it is why the crossing test still runs when every
/// corner was refused.
fn any_corner(container: &[DVec2], probe: &[DVec2], inside: bool, tol: &Tolerance) -> bool {
    probe
        .iter()
        .any(|&p| polygon_contains_point(container, p, tol) == Some(inside))
}

/// Does any edge of `ring` cross any edge of `other`, both already flattened
/// into one frame?
///
/// Every pair, which is the quadratic form and matches the reasoning recorded
/// for `check_crossing_segments` in `kernel/ops/extrude.rs`: the faces Phase 0
/// builds have tens of corners, and a sweep line would be a second set of
/// degenerate cases to keep in step with `join`. No pair is skipped — unlike
/// that traversal, which skips a ring's own adjacent edges, these are two
/// **distinct** loops of one face, so a shared corner is not something either
/// loop is entitled to.
///
/// **Do not answer the self question by passing one ring here twice**, however
/// nearly it works. Measured 2026-08-08: it returns the right answer for the
/// rings in this file — `false` for a square and for the L-plan, `true` for a
/// bow tie — and it does so *by accident*. Every edge coincides with itself and
/// every adjacent pair shares a corner, so both land at distance zero, which is
/// [`Crossing::Indeterminate`], which this module happens to drop. The answer
/// therefore rests on the fail-open convention rather than on the traversal
/// being right: `kernel/ops/extrude.rs` reads that same verdict as a refusal,
/// and one ring passed to itself there would reject every profile ever drawn.
/// A skip that is *stated* survives a convention moving under it, so it lives in
/// [`ring_self_crosses`].
///
/// [`Crossing::Indeterminate`] answers `false`: see this module's header for
/// which way a validator fails and why it is not `extrude`'s direction.
fn rings_cross(ring: &[DVec2], other: &[DVec2], tol: &Tolerance) -> bool {
    if ring.len() < 3 || other.len() < 3 {
        return false;
    }
    let (ring, other) = (flat_edges(ring), flat_edges(other));
    ring.iter().any(|&a| {
        other
            .iter()
            .any(|&b| matches!(edges_cross(a, b, tol), Crossing::Crosses))
    })
}

/// Do two edges of **one** flattened ring cross, other than by meeting at the
/// corner they share?
///
/// The traversal [`rings_cross`] deliberately does not perform, and the reason
/// it is a second function rather than an argument: adjacency. Every ring shares
/// a corner between each adjacent pair of its own edges — that is what a ring
/// *is* — while two distinct loops of one face are entitled to no shared corner
/// at all, so the two questions want opposite skips over the same pairs.
/// `check_crossing_segments` in `kernel/ops/extrude.rs` is the worked example on
/// the producer side, and this is the same rule with the same skip.
///
/// Nothing else is skipped. Two non-adjacent edges of a ring are as able to
/// cross as two edges of different rings, and a ring whose *adjacent* edges
/// overlap — a spike doubling back along itself — is degenerate in a way
/// [`Defect::CoincidentVertices`] and [`Defect::DegenerateCurve`] describe.
///
/// **The skip is stated, not load-bearing, and the two are not the same thing.**
/// Measured 2026-08-08: deleting it changes no answer in this repo, because two
/// edges sharing a corner cannot be reported as [`Crossing::Crosses`] at all —
/// the shared endpoint lies on both carriers, and the straddle test wants a
/// margin of `join` on each side before it will say so. What the skip buys is
/// that this traversal is correct *by a rule* rather than by the fail-open
/// convention holding still underneath it, which is the same reason
/// [`rings_cross`] must not be pointed at one ring: in `kernel/ops/extrude.rs`
/// the band is a refusal, and there the identical skip is what keeps every
/// profile ever drawn from being rejected.
///
/// A ring of three edges or fewer answers `false` without measuring anything:
/// every pair of a triangle's edges is adjacent, so no self-crossing triangle
/// exists, and fewer edges than that is degenerate rather than crossing.
///
/// [`Crossing::Indeterminate`] answers `false`, the module header's convention:
/// a loop that comes back to touch itself within `join` without passing through
/// is not condemned here, though `extrude` refuses the same profile as input.
///
/// **The polygon is a chord ring** — [`Topology::loop_polygon`] returns one point
/// per edge use — which is exact for the straight edges Phase 0 has, and is the
/// approximation the D12 note in
/// [`FlatEdge`](crate::kernel::geom::intersect::FlatEdge) is about: an arc-sided
/// loop wants a second `FlatEdge` variant built from the edge's own curve, after
/// which both traversals here cost nothing but the line that builds the edges —
/// which is why that line is [`flat_edges`], once, rather than one copy each.
fn ring_self_crosses(ring: &[DVec2], tol: &Tolerance) -> bool {
    if ring.len() < 4 {
        return false;
    }
    let edges = flat_edges(ring);
    let n = edges.len();
    (0..n).any(|i| {
        (i + 1..n).any(|j| {
            !adjacent_in_ring(i, j, n)
                && matches!(edges_cross(edges[i], edges[j], tol), Crossing::Crosses)
        })
    })
}

/// Whether edges `i` and `j` of an `n`-edge ring meet at a corner. The same rule
/// as `adjacent` in `kernel/ops/extrude.rs`, over the same closed traversal.
fn adjacent_in_ring(i: usize, j: usize, n: usize) -> bool {
    (i + 1) % n == j || (j + 1) % n == i
}

/// A closed ring of corners as the edges between them, in traversal order.
///
/// The single place an in-plane edge is built from a loop's flattened corners,
/// so the arc arm reserved by
/// [`FlatEdge`](crate::kernel::geom::intersect::FlatEdge) (**D12**) reaches both
/// [`rings_cross`] and [`ring_self_crosses`] at once. Two copies of this line is
/// how the two traversals would come to disagree about what an edge is.
fn flat_edges(polygon: &[DVec2]) -> Vec<FlatEdge> {
    (0..polygon.len())
        .map(|j| FlatEdge::Segment(Line2::new(polygon[j], polygon[(j + 1) % polygon.len()])))
        .collect()
}

/// An orthonormal pair spanning the plane with unit normal `normal`, ordered so
/// that `right.cross(up) == normal`. `None` for a direction that is not usable.
fn tangent_frame(normal: DVec3) -> Option<(DVec3, DVec3)> {
    let normal = normal.normalize_or_zero();
    if !normal.is_finite() || normal == DVec3::ZERO {
        return None;
    }
    // Whichever axis the normal leans on least; the cross product with it is
    // then far from degenerate.
    let axis = if normal.x.abs() < 0.9 {
        DVec3::X
    } else {
        DVec3::Y
    };
    let right = axis.cross(normal).normalize_or_zero();
    let up = normal.cross(right);
    (right.is_finite() && right != DVec3::ZERO && up.is_finite()).then_some((right, up))
}

/// Is `p` inside the 2D polygon `ring`?
///
/// The planar form of [`shell_contains_point`], with the same contract: `None`
/// within `tol.join()` of the ring, and the winding number by a **signed angle
/// sum** rather than by crossings along a chosen ray. In 2D there is no
/// direction to choose at all, which removes the tie-breaking rules a crossing
/// count needs at a vertex exactly level with `p` — and the band above already
/// keeps every term well away from the `atan2` singularity.
///
/// The sum, the band and every guard around them live in
/// [`geom::contain::ring_contains`](crate::kernel::geom::contain::ring_contains)
/// since `TOOL-322`, which merged this module's copy with three others. This
/// function is what stays behind: the validator's **name** for that predicate
/// and the conversion to the `Option<bool>` shape [`shell_contains_point`] and
/// its callers read, where the refusal is `None` and never `Some(false)`. The
/// same move `0.4k` made with the band's own
/// [`segment_distance`](crate::kernel::geom::intersect::segment_distance) — two
/// identical bodies, one of which nothing would have updated.
fn polygon_contains_point(ring: &[DVec2], p: DVec2, tol: &Tolerance) -> Option<bool> {
    ring_contains(ring, p, tol).inside()
}

/// A face's outer loop runs anticlockwise about its **surface's** normal and
/// its holes run clockwise. Checked by the sign of the loop's area against that
/// normal, in one of two exact forms:
///
/// - **A heightfield loop with every pcurve recorded**: the sign of the pcurve
///   ring's signed area in `(u, v)`. The grid's normal has a strictly positive
///   z component everywhere and its parameter space is model `(x, y)` — an
///   orientation-preserving isometry — so a pcurve ring wound anticlockwise in
///   `(u, v)` is a loop wound anticlockwise about the normal, exactly. This is
///   the form the note below reserved, landed by F9a with the carrier it names.
/// - **Anything else** (every planar face): the sign of the loop's 3D vector
///   area dotted with the surface normal at the first corner.
///
/// **Sign only, no tolerance** — the question is orientation, not magnitude, and
/// an area compared against a tolerance in metres would be a category error. A
/// loop of exactly zero area is skipped rather than guessed at; it is
/// degenerate, and the degenerate-curve and coincident-vertex checks are what
/// describe it.
///
/// Exact for planar faces, and exact for a heightfield through its pcurves. A
/// heightfield loop *without* a full set of pcurves falls back to the 3D form,
/// whose normal-at-first-corner reading is only a tangent approximation on a
/// curved carrier — conservative, and beside the point: that loop is already
/// reported by [`Defect::MissingPCurve`], which is the defect to fix first.
fn check_loop_winding(
    topo: &Topology,
    face_id: FaceId,
    loop_id: LoopId,
    outer: bool,
    tol: &Tolerance,
    defects: &mut Vec<Defect>,
) {
    let Some(face) = topo.face(face_id) else {
        return;
    };

    if matches!(face.surface(), Surface::Heightfield(_)) {
        let pcurve_ring: Option<Vec<DVec2>> = topo.edge_loop(loop_id).and_then(|boundary| {
            boundary
                .uses()
                .iter()
                .map(|edge_use| {
                    let pcurve = edge_use.pcurve()?;
                    let (t0, t1) = pcurve.parameter_range();
                    Some(pcurve.subs(if edge_use.orientation().is_reversed() {
                        t1
                    } else {
                        t0
                    }))
                })
                .collect()
        });
        if let Some(ring) = pcurve_ring {
            if ring.len() < 3 {
                return;
            }
            // Twice the signed area, by the shoelace formula. Positive is
            // anticlockwise in `(u, v)`, which the heightfield's up-normal
            // reads as anticlockwise about the surface normal.
            let mut twice_area = 0.0;
            for (index, &point) in ring.iter().enumerate() {
                let next = ring[(index + 1) % ring.len()];
                twice_area += point.perp_dot(next);
            }
            if !twice_area.is_finite() || twice_area == 0.0 {
                return;
            }
            if (outer && twice_area < 0.0) || (!outer && twice_area > 0.0) {
                defects.push(Defect::LoopWindingReversed {
                    face: face_id,
                    boundary: loop_id,
                    outer,
                });
            }
            return;
        }
        // Missing pcurve: the 3D form below answers approximately; the loop's
        // real defect is already recorded.
    }

    let Some(polygon) = topo.loop_polygon(loop_id) else {
        return;
    };
    if polygon.len() < 3 {
        return;
    }
    let mut area = glam::DVec3::ZERO;
    for (index, &point) in polygon.iter().enumerate() {
        area += point.cross(polygon[(index + 1) % polygon.len()]);
    }
    let surface = face.surface();
    let Some((u, v)) = surface.search_nearest_parameter(polygon[0], None, tol, 32) else {
        return;
    };
    let sense = area.dot(surface.normal(u, v));
    if !sense.is_finite() || area.length() == 0.0 {
        return;
    }
    if (outer && sense < 0.0) || (!outer && sense > 0.0) {
        defects.push(Defect::LoopWindingReversed {
            face: face_id,
            boundary: loop_id,
            outer,
        });
    }
}

/// Every sample of the edge's curve — and of its pcurve, if it has one — must
/// lie on the face's surface.
fn check_edge_on_face(
    topo: &Topology,
    face_id: FaceId,
    edge_use: &super::entity::EdgeUse,
    tol: &Tolerance,
    defects: &mut Vec<Defect>,
) {
    let (Some(face), Some(edge)) = (topo.face(face_id), topo.edge(edge_use.edge())) else {
        return;
    };
    let surface = face.surface();
    let curve = edge.curve();

    let mut worst = 0.0f64;
    for t in curve.samples(LOOP_SAMPLES) {
        let Some(distance) = surface.distance_to_point(curve.subs(t), tol) else {
            defects.push(Defect::UndeterminedProjection {
                face: face_id,
                edge: edge_use.edge(),
            });
            return;
        };
        worst = worst.max(distance);
    }
    if worst > tol.join() {
        defects.push(Defect::LoopOffSurface {
            face: face_id,
            edge: edge_use.edge(),
            distance: worst,
        });
    }

    // A pcurve is optional on a planar face (the surface's own projection
    // recovers one exactly), and **required** on a heightfield: the grid's
    // parameter space is model `(x, y)`, the winding and containment checks
    // read the recorded ring, and without it those checks have only the
    // tangent-plane fallback — an approximation on the one carrier that can
    // answer exactly. But a *recorded* one that disagrees with its edge is
    // worse than none: it is the version curved geometry will trust.
    let Some(pcurve) = edge_use.pcurve() else {
        if matches!(surface, Surface::Heightfield(_)) {
            defects.push(Defect::MissingPCurve {
                face: face_id,
                edge: edge_use.edge(),
            });
        }
        return;
    };
    let mut worst = 0.0f64;
    for t in pcurve.samples(LOOP_SAMPLES) {
        let uv = pcurve.subs(t);
        let Some(distance) = curve.distance_to_point(surface.subs(uv.x, uv.y), tol) else {
            defects.push(Defect::UndeterminedProjection {
                face: face_id,
                edge: edge_use.edge(),
            });
            return;
        };
        worst = worst.max(distance);
    }
    if worst > tol.join() {
        defects.push(Defect::PCurveOffEdge {
            face: face_id,
            edge: edge_use.edge(),
            distance: worst,
        });
    }
}

/// An edge's bounding vertices must be where its curve actually starts and
/// ends. This is the one place topology and geometry can drift apart with no
/// other symptom.
fn check_edge_endpoints(
    topo: &Topology,
    edge_id: EdgeId,
    tol: &Tolerance,
    defects: &mut Vec<Defect>,
) {
    let Some(edge) = topo.edge(edge_id) else {
        return;
    };
    for (vertex_id, expected) in [
        (edge.start(), edge.curve().front()),
        (edge.end(), edge.curve().back()),
    ] {
        let Some(vertex) = topo.vertex(vertex_id) else {
            defects.push(Defect::Dangling {
                owner: EntityRef::Edge(edge_id),
                target: EntityRef::Vertex(vertex_id),
            });
            continue;
        };
        let distance = (vertex.point() - expected).length();
        if !distance.is_finite() || distance > tol.join() {
            defects.push(Defect::VertexOffCurve {
                edge: edge_id,
                vertex: vertex_id,
                distance,
            });
        }
    }
}

/// The generating faces an entity's name claims, if it is of the expected
/// arity.
fn face_roles(topo: &Topology, faces: impl IntoIterator<Item = FaceId>) -> Option<Vec<FaceRole>> {
    let mut roles: Vec<FaceRole> = faces
        .into_iter()
        .map(|f| match topo.face(f)?.name().role() {
            NameRole::Face(role) => Some(role),
            _ => None,
        })
        .collect::<Option<_>>()?;
    roles.sort_unstable();
    Some(roles)
}

/// An edge is named by the unordered pair of faces meeting along it, so the
/// name must match the pair the topology records. This cross-check is why
/// `NameRole::generators` exists.
fn check_edge_name(
    topo: &Topology,
    edge_id: EdgeId,
    first: FaceId,
    second: FaceId,
    defects: &mut Vec<Defect>,
) {
    let Some(edge) = topo.edge(edge_id) else {
        return;
    };
    let name = edge.name().role();
    // `{ .. }`, not `{ faces: _ }`: `NameRole::Edge` is a struct variant so that
    // D27's named extension — a disambiguating ordinal, `Edge { faces, ordinal }`
    // — arrives as a field addition, and a wildcard rest pattern is what makes
    // that addition cost nothing at this site. Do not tighten it to name fields.
    if !matches!(name, NameRole::Edge { .. }) {
        defects.push(Defect::NameRoleMismatch(EntityRef::Edge(edge_id)));
        return;
    }
    // A face with a malformed name is reported against that face; saying it
    // twice more against each of its edges would bury the real one.
    let Some(actual) = face_roles(topo, [first, second]) else {
        return;
    };
    if name.generators() != actual {
        defects.push(Defect::NameAdjacencyMismatch(EntityRef::Edge(edge_id)));
    }
}

/// Likewise a vertex, named by the set of faces meeting at it — three in the
/// generic case, four where two grid-aligned solids meet exactly.
///
/// The only arity refused here is one **above** [`FaceSet::MAX`], where the
/// generators cannot be recorded at all (**D27**, and see
/// [`Defect::UnnameableVertex`] for why that is a ceiling rather than a
/// genericity rule).
///
/// **Below three is not checked here, and is not thereby accepted.** A vertex
/// touching fewer than three faces of a *closed* shell means the shell is not
/// closed, which [`Defect::NonManifoldEdge`] has already reported against every
/// edge involved; and its name needs three generators to exist at all, so the
/// comparison below fires [`Defect::NameAdjacencyMismatch`] on the same vertex.
/// An arity defect on top would be a third statement of one fault, which is the
/// bury-the-real-one failure [`check_edge_name`] avoids two functions up.
fn check_vertex_name(
    topo: &Topology,
    vertex_id: VertexId,
    faces: &BTreeSet<FaceId>,
    defects: &mut Vec<Defect>,
) {
    let Some(vertex) = topo.vertex(vertex_id) else {
        return;
    };
    let name = vertex.name().role();
    // A rest pattern for the same reason as `check_edge_name`.
    if !matches!(name, NameRole::Vertex { .. }) {
        defects.push(Defect::NameRoleMismatch(EntityRef::Vertex(vertex_id)));
        return;
    }
    if faces.len() > FaceSet::MAX {
        // Returning matters as much as the count: above the ceiling the name
        // cannot be right — no `FaceSet` holds these generators — so reporting
        // the mismatch as well would send the reader after a name that is not
        // the fault. The ceiling is.
        defects.push(Defect::UnnameableVertex {
            vertex: vertex_id,
            faces: faces.len(),
            ceiling: FaceSet::MAX,
        });
        return;
    }
    let Some(actual) = face_roles(topo, faces.iter().copied()) else {
        return;
    };
    if name.generators() != actual {
        defects.push(Defect::NameAdjacencyMismatch(EntityRef::Vertex(vertex_id)));
    }
}

/// Two vertices at the same point are one vertex that was built twice, which
/// leaves the shell torn along an invisible seam.
///
/// Quadratic in the vertex count and deliberately so for now: the shells Phase 0
/// builds have tens of vertices, and a spatial hash is the extension to reach
/// for when a real building arrives — not before, since the grid cell size would
/// be a second tolerance to keep in step with `join`.
fn check_coincident_vertices(
    topo: &Topology,
    vertices: &[VertexId],
    tol: &Tolerance,
    defects: &mut Vec<Defect>,
) {
    for (index, &first) in vertices.iter().enumerate() {
        let Some(a) = topo.vertex(first) else {
            continue;
        };
        for &second in &vertices[index + 1..] {
            let Some(b) = topo.vertex(second) else {
                continue;
            };
            if tol.points_join(a.point(), b.point()) {
                defects.push(Defect::CoincidentVertices {
                    first,
                    second,
                    distance: (a.point() - b.point()).length(),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::geom::{Arc, Line2, Line3, Plane};
    use crate::kernel::geotrait::Transformed;
    use crate::kernel::topo::carrier::{Curve, PCurve, Surface};
    use crate::kernel::topo::entity::{EdgeUse, Orientation};
    use crate::kernel::topo::handle::TopoHandle;
    use crate::kernel::topo::id::{CapEnd, EntityId, FaceRole, FeatureId, PersistentName};
    use crate::kernel::topo::test_shapes::{
        add_prism, block_with_shaft, box_solid, box_with_two_voids, box_with_void,
        box_with_void_shifted, hole, holed_prism, outer_shell, prism, prism_placed, rectangle,
        Placement,
    };
    use glam::{DAffine3, DVec2, DVec3};
    use std::f64::consts::PI;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    fn body() -> PersistentName {
        PersistentName::new(FeatureId::new(1), NameRole::Body)
    }

    fn report(defects: &[Defect]) -> String {
        defects
            .iter()
            .map(Defect::to_string)
            .collect::<Vec<_>>()
            .join("; ")
    }

    fn assert_valid(topo: &Topology, solid: SolidId) {
        let defects = validate_solid(topo, solid, &tol());
        assert!(
            defects.is_empty(),
            "expected a valid solid: {}",
            report(&defects)
        );
    }

    /// The L-plan mass from the verification gate.
    fn l_plan() -> Vec<DVec2> {
        vec![
            DVec2::new(0.0, 0.0),
            DVec2::new(6.0, 0.0),
            DVec2::new(6.0, 2.0),
            DVec2::new(2.0, 2.0),
            DVec2::new(2.0, 5.0),
            DVec2::new(0.0, 5.0),
        ]
    }

    /// Rebuild a face with an overridden sense and/or name, reusing its surface
    /// and loops — the only way to introduce a *local* inconsistency into an
    /// otherwise well-formed shell through the public builders.
    fn variant_face(
        topo: &mut Topology,
        original: FaceId,
        orientation: Option<Orientation>,
        name: Option<PersistentName>,
    ) -> FaceId {
        let face = topo.face(original).expect("live face");
        let (surface, outer, inners, current, sense) = (
            face.surface().clone(),
            face.outer(),
            face.inners().to_vec(),
            face.name(),
            face.orientation(),
        );
        topo.add_face(
            surface,
            orientation.unwrap_or(sense),
            outer,
            inners,
            name.unwrap_or(current),
        )
        .expect("live loops")
    }

    fn shell_with(topo: &mut Topology, faces: &[FaceId], replace: FaceId, with: FaceId) -> ShellId {
        let swapped: Vec<FaceId> = faces
            .iter()
            .map(|&f| if f == replace { with } else { f })
            .collect();
        topo.add_shell(swapped).expect("live faces")
    }

    /// A pyramid over a regular `sides`-gon base, apex above its centre.
    ///
    /// The one fixture here whose vertex arity is not three, and it is D27's own
    /// example of why no naming bound is total: **a pyramid apex meets one face
    /// per base edge**, so `sides` alone moves the arity across
    /// [`FaceSet::MAX`]. Every fixture in `test_shapes` is a prism, where a
    /// vertex is always a cap and two walls, so nothing existing could exercise
    /// this at all.
    ///
    /// `apex_name` overrides the name given to the apex, which is how a test
    /// asks whether that name is still checked. `None` uses the canonical set of
    /// every side face — **truncated** to [`FaceSet::MAX`] when the apex has
    /// more, since a producer must supply some name for a vertex whose real one
    /// cannot be built, and truncating is what it would reach for. The ceiling
    /// defect must fire in place of the mismatch that leaves behind.
    fn pyramid(sides: usize, apex_name: Option<NameRole>) -> (Topology, SolidId) {
        assert!(sides >= 3, "a pyramid needs at least three base edges");
        let tol = tol();
        let name = |role: NameRole| PersistentName::new(FeatureId::new(1), role);
        let side = |j: usize| FaceRole::Sweep {
            profile_edge: j as u32,
        };
        let previous = |j: usize| (j + sides - 1) % sides;
        let next = |j: usize| (j + 1) % sides;

        // A regular ring, anticlockwise seen from `+Z`, with the apex over its
        // centre: every side plane is then distinct and no three base points are
        // collinear, for any `sides`.
        let base_point = |j: usize| {
            let theta = 2.0 * PI * j as f64 / sides as f64;
            DVec3::new(theta.cos(), theta.sin(), 0.0)
        };
        let apex_point = DVec3::Z;

        let mut topo = Topology::new();
        let base: Vec<VertexId> = (0..sides)
            .map(|j| {
                let role =
                    NameRole::vertex(side(previous(j)), side(j), FaceRole::Cap(CapEnd::Start))
                        .expect("three distinct generating faces");
                topo.add_vertex(base_point(j), name(role))
            })
            .collect();
        let apex_role = apex_name.unwrap_or_else(|| {
            let all: Vec<FaceRole> = (0..sides).map(side).collect();
            NameRole::vertex_of(&all[..all.len().min(FaceSet::MAX)]).expect("distinct faces")
        });
        let apex = topo.add_vertex(apex_point, name(apex_role));

        let straight = |topo: &Topology, a: VertexId, b: VertexId| {
            Curve::Line(Line3::new(
                topo.vertex(a).expect("just inserted").point(),
                topo.vertex(b).expect("just inserted").point(),
            ))
        };

        let mut base_edges: Vec<EdgeId> = Vec::with_capacity(sides);
        let mut lateral: Vec<EdgeId> = Vec::with_capacity(sides);
        for j in 0..sides {
            let role =
                NameRole::edge(side(j), FaceRole::Cap(CapEnd::Start)).expect("distinct faces");
            let curve = straight(&topo, base[j], base[next(j)]);
            base_edges.push(
                topo.add_edge(base[j], base[next(j)], curve, name(role))
                    .expect("live vertices"),
            );

            let role = NameRole::edge(side(previous(j)), side(j)).expect("distinct faces");
            let curve = straight(&topo, base[j], apex);
            lateral.push(
                topo.add_edge(base[j], apex, curve, name(role))
                    .expect("live vertices"),
            );
        }

        // Sides. The loop runs base edge, up to the apex, back down — which is
        // anticlockwise about `along x up`, the outward normal for an
        // anticlockwise base ring.
        let mut faces: Vec<FaceId> = Vec::with_capacity(sides + 1);
        for j in 0..sides {
            let origin = base_point(j);
            let surface = Surface::Plane(
                Plane::new(
                    origin,
                    base_point(next(j)) - origin,
                    apex_point - origin,
                    &tol,
                )
                .expect("a side has independent axes"),
            );
            let boundary = topo
                .add_loop(vec![
                    EdgeUse::new(base_edges[j], Orientation::Forward),
                    EdgeUse::new(lateral[next(j)], Orientation::Forward),
                    EdgeUse::new(lateral[j], Orientation::Reversed),
                ])
                .expect("live edges");
            faces.push(
                topo.add_face(
                    surface,
                    Orientation::Forward,
                    boundary,
                    vec![],
                    name(NameRole::Face(side(j))),
                )
                .expect("live loop"),
            );
        }

        // The base, whose surface faces `+Z` and is therefore the reversed one —
        // the same convention as a prism's start cap.
        let boundary = topo
            .add_loop(
                base_edges
                    .iter()
                    .map(|&e| EdgeUse::new(e, Orientation::Forward))
                    .collect(),
            )
            .expect("live edges");
        faces.push(
            topo.add_face(
                Surface::Plane(Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol).expect("valid")),
                Orientation::Reversed,
                boundary,
                vec![],
                name(NameRole::Face(FaceRole::Cap(CapEnd::Start))),
            )
            .expect("live loop"),
        );

        let shell = topo.add_shell(faces).expect("live faces");
        let solid = topo.add_solid(shell, vec![], body()).expect("live shell");
        (topo, solid)
    }

    /// The headline case, and the shape the verification gate rebuilds: a box, a
    /// concave L-plan mass, a solid with an internal void and a genus-1 prism
    /// must all validate clean. A validator that reports nothing is worthless,
    /// so every other test here breaks one of these by one change.
    #[test]
    fn the_phase_zero_solids_are_all_valid() {
        let (topo, solid) = box_solid(3.0, 5.0, 7.0);
        assert_valid(&topo, solid);

        let (topo, solid) = prism(&l_plan(), &[], 3.0);
        assert_valid(&topo, solid);

        let (topo, solid) = box_with_void();
        assert_valid(&topo, solid);

        let (topo, solid) = holed_prism();
        assert_valid(&topo, solid);
    }

    /// Euler-Poincare is the one *global* check, and it is **necessary, never
    /// sufficient on its own** (TOOL-190): it catches a shell that is locally
    /// perfect everywhere and still not a closed orientable surface — but the
    /// counts *add over connected components* and see no vertex weld, so a
    /// disconnected sphere-beside-a-torus and a pinched pair of tetrahedra
    /// both still read an admissible genus
    /// ([`a_disconnected_shell_passes_every_local_check_and_is_caught`],
    /// [`a_vertex_pinched_shell_is_caught_coarsely_and_only_coarsely`]).
    /// Sufficiency comes only from the pairing — one *connected*, consistently
    /// oriented 2-manifold with `chi = 2` is a sphere by the classification
    /// theorem. Genus is derived rather than assumed, so a through hole must
    /// come out as genus 1 without anything being told about it.
    ///
    /// The counts asserted here are derived from an independent walk over the
    /// loops rather than stated as literals (the invariants-over-shapes
    /// convention): the formula is a counting argument, so a transposition
    /// that wrote `edges: 21` into both the fixture and its expectation would
    /// pass. A closed `s`-gon prism has `2s` vertices, `3s` edges and `s + 2`
    /// faces, and a through hole adds 8 of each plus 2 rings — an open-form
    /// check on the same shapes, arithmetic anyone can redo, so the literal is
    /// nowhere for a transposition to hide in.
    #[test]
    fn genus_follows_from_the_counts_alone() {
        /// The independent walk: V and E are counted use-by-use through every
        /// loop of every face, deduplicated on arrival — a different path than
        /// `euler_counts`, which reads `shell_vertices`/`shell_edges` (sets
        /// built from the edge arena out of `edge_adjacency`). Rings are
        /// counted per face, not summed from the loops, and the walk refuses
        /// to count anything: a dead handle, a non-loop or an open loop is a
        /// broken fixture, not a low count.
        fn walked_counts(topo: &Topology, shell: ShellId) -> EulerCounts {
            let (mut vertices, mut edges) = (BTreeSet::new(), BTreeSet::new());
            let mut faces = 0;
            let mut rings = 0;
            for &face_id in topo.shell(shell).expect("live").faces() {
                let face = topo.face(face_id).expect("live");
                faces += 1;
                rings += face.inners().len();
                for loop_id in face.loops() {
                    let uses = topo.edge_loop(loop_id).expect("live").uses();
                    for (index, edge_use) in uses.iter().enumerate() {
                        let (starts, ends_at) = topo.use_vertices(edge_use).expect("live");
                        // A use the walk cannot follow is an open loop, and an
                        // open loop makes every count below meaningless rather
                        // than merely small.
                        assert_eq!(
                            topo.use_vertices(&uses[(index + 1) % uses.len()])
                                .map(|(next_starts, _)| next_starts),
                            Some(ends_at),
                            "the fixture's loop is open at use {index}"
                        );
                        vertices.insert(starts);
                        vertices.insert(ends_at);
                        edges.insert(edge_use.edge());
                    }
                }
            }
            EulerCounts {
                vertices: vertices.len(),
                edges: edges.len(),
                faces,
                rings,
            }
        }

        let (topo, solid) = box_solid(1.0, 1.0, 1.0);
        let shell = outer_shell(&topo, solid);
        let counts = euler_counts(&topo, shell).expect("live");
        // A rectangle's prism (s = 4): V 8, E 12, F 6.
        let expected = EulerCounts {
            vertices: 2 * 4,
            edges: 3 * 4,
            faces: 4 + 2,
            rings: 0,
        };
        assert_eq!(
            walked_counts(&topo, shell),
            expected,
            "the independent walk"
        );
        assert_eq!(counts, expected, "and the arena walk agrees");
        assert_eq!(counts.characteristic(), 2);
        assert_eq!(counts.genus(), Some(0));

        let (topo, solid) = holed_prism();
        let shell = outer_shell(&topo, solid);
        let counts = euler_counts(&topo, shell).expect("live");
        // Plus the hole's 8 vertices, 12 edges (4 of them vertical), 4 faces
        // and 2 rings.
        let expected = EulerCounts {
            vertices: 2 * 4 + 8,
            edges: 3 * 4 + 12,
            faces: 4 + 2 + 4,
            rings: 2,
        };
        assert_eq!(
            walked_counts(&topo, shell),
            expected,
            "the independent walk"
        );
        assert_eq!(counts, expected, "and the arena walk agrees");
        assert_eq!(counts.characteristic(), 0);
        assert_eq!(counts.genus(), Some(1), "a through hole is a handle");

        // An odd characteristic admits no genus at all, and neither does a
        // characteristic above 2 (a sphere is the maximum). These two are
        // open-form probes of the formula itself — no shape is being checked
        // against them, so a count by count derivation has nothing to walk.
        assert!(EulerCounts {
            vertices: 8,
            edges: 12,
            faces: 5,
            rings: 0
        }
        .genus()
        .is_none());
        assert!(EulerCounts {
            vertices: 9,
            edges: 12,
            faces: 6,
            rings: 0
        }
        .genus()
        .is_none());
    }

    /// The closed-cylinder combinatorial fixture TOOL-440 pins **ahead** of the
    /// `Surface::Cylinder` variant: one lateral face wrapping the full period,
    /// whose outer loop meets the seam in exactly one **seam edge**, closed by
    /// two caps. The shape is the committee's seam-edge convention counted out:
    ///
    /// - **V 2** — the seam edge runs base seam-vertex to top seam-vertex;
    /// - **E 3** — base rim, seam, top rim; the two rims are closed curves on
    ///   one vertex each, which `Loop`'s first-use-returns closure already
    ///   represents;
    /// - **F 3, R 0** — one wrap face, two caps;
    /// - **chi 2, genus 0** — a sphere, which a closed cylinder is.
    ///
    /// The shell must pass `validate_solid` whole: the counts test pins the
    /// arithmetic, and this test pins that the seam convention is **buildable
    /// under today's validator with no special case** — every check that could
    /// mistake the wrap for a fault (two-face edge names, two-face vertex
    /// names via `NameRole::edge_of`'s general form, the winding walk's
    /// tangent-plane fallback) is exercised here, not first hit when TOOL-478
    /// lands the variant. The lateral face rides `Surface::Plane` as a
    /// stand-in: nothing about the seam convention is planar, but every check
    /// this module runs is over the combinatorics plus per-face geometry, and
    /// the geometry checks are re-exercised for real the day the variant
    /// exists — which is exactly the split this fixture exists to de-risk.
    ///
    /// Loop walks (uses in order; `top`/`base` name the rim curves by the cap
    /// they close):
    ///
    /// - wrap face: seam forward, base rim reversed, seam reversed, top rim
    ///   forward — anticlockwise about its outward normal by the 3D vector
    ///   area the winding walk computes;
    /// - base cap: base rim forward, seam forward, top rim reversed, seam
    ///   reversed (down-face; the walk closes because a one-use ring returns
    ///   to its start);
    /// - top cap: base rim forward, seam forward, top rim reversed, seam
    ///   reversed (up-face, same combinatorics, opposite sense).
    fn closed_cylinder_seam_fixture() -> (Topology, SolidId) {
        let tol = tol();
        let name = |role: NameRole| PersistentName::new(FeatureId::new(1), role);
        // Face roles: the wrap takes a `Boolean` (nothing sweeps a
        // full-period wrap in the convention's own arithmetic — a planar
        // profile edge sweeps a patch bounded by two seam lines, never a
        // seam edge's two sides), the caps take `Cap`s. One feature carries
        // the whole fixture, which the edges' generator pairs rely on: the
        // name check compares *roles*, so the wrap's role must differ from
        // each cap's or the seam-edge name cannot exist.
        let wrap = FaceRole::Boolean { operand_face: 0 };
        let base_cap = FaceRole::Cap(CapEnd::Start);
        let top_cap = FaceRole::Cap(CapEnd::End);
        // Geometry: every face stands in as the x = 1 plane (normal `+X`),
        // which contains all three edges exactly. The rims are POINT curves —
        // the correct stand-in for a closed rim (a circle subs's every
        // parameter to the rim plane, and a point does the same), and
        // deliberately so at one price: `Curve::is_degenerate` reads a point
        // as zero-length, so `DegenerateCurve` fires twice and the clean
        // assertion below filters exactly those two — the ONE defect kind a
        // combinatorial stand-in may carry, named in the assertion rather
        // than absorbed by a "mostly valid" wording. A chord was tried first:
        // it keeps the degeneracy check silent and fails `VertexOffCurve` —
        // its endpoints are not the seam vertex, which a rim's endpoints must
        // be — and a chord's off-plane bulge fails `LoopOffSurface` besides.
        // The point curve is the only stand-in whose single deviation is the
        // one the stand-in geometry genuinely has.

        let mut topo = Topology::new();
        // Seam vertices. Each meets exactly TWO faces of the shell (the wrap
        // and one cap — no rim edge starts anywhere but at its own vertex), a
        // configuration planar B-reps never produce. They carry `Body` — the
        // one role with NO generators, so the kind check and the generators
        // comparison both stay silent. An honest `Vertex` name cannot be
        // built (`vertex_of` refuses below three generators: "two faces meet
        // in an edge", a limit planar B-reps never hit and a periodic seam
        // hits at once — TOOL-442 owns the real name), and a wrong-kind
        // `Edge` name would trip `NameRoleMismatch` and contaminate the
        // mutant assertions below with a noise defect. The seam convention
        // this fixture pins does not wait on TOOL-442: the Euler counts and
        // the loop shapes — the things the convention actually fixes — are
        // name-independent.
        let base_v = topo.add_vertex(
            DVec3::new(1.0, 0.0, 0.0),
            PersistentName::new(FeatureId::new(1), NameRole::Body),
        );
        let top_v = topo.add_vertex(
            DVec3::new(1.0, 0.0, 4.0),
            PersistentName::new(FeatureId::new(1), NameRole::Body),
        );
        let wrap_plane = |tol: &Tolerance| {
            Surface::Plane(
                Plane::new(DVec3::new(1.0, 0.0, 0.0), DVec3::Y, DVec3::Z, tol)
                    .expect("valid plane"),
            )
        };
        let rim = |at: DVec3| Curve::Line(Line3::new(at, at));
        let base_rim = topo
            .add_edge(
                base_v,
                base_v,
                rim(DVec3::new(1.0, 0.0, 0.0)),
                name(NameRole::edge(base_cap, wrap).expect("distinct faces")),
            )
            .expect("live vertices");
        let seam = topo
            .add_edge(
                base_v,
                top_v,
                Curve::Line(Line3::new(
                    DVec3::new(1.0, 0.0, 0.0),
                    DVec3::new(1.0, 0.0, 4.0),
                )),
                // The pair the seam actually joins. Both caps would carry the
                // same generators, so the name cannot name the third face —
                // the same two-face limit as the vertices', same TOOL-442.
                name(NameRole::edge(base_cap, wrap).expect("distinct faces")),
            )
            .expect("live vertices");
        let top_rim = topo
            .add_edge(
                top_v,
                top_v,
                rim(DVec3::new(1.0, 0.0, 4.0)),
                name(NameRole::edge(top_cap, wrap).expect("distinct faces")),
            )
            .expect("live vertices");

        // Every loop is a degenerate 2-gon walk: use k's end vertex is use
        // k+1's start, which for the one-vertex rim edges means walking the
        // rim there and BACK (Forward then Reversed) — the there-and-back
        // pair is what keeps the vertex walk honest, where a single use of a
        // closed rim edge would be a spike the winding check refuses to read.
        // Each cap walks ITS OWN rim forward and back, the seam across, the
        // OTHER rim forward and back, the seam back: closure holds
        // use-by-use, the rim is walked in both directions by one face (a
        // closed curve has no sides to be inconsistent about), and the seam
        // pairs opposite directions across the two faces it joins.
        let wrap_loop = topo
            .add_loop(vec![
                EdgeUse::new(seam, Orientation::Forward),
                EdgeUse::new(top_rim, Orientation::Forward),
                EdgeUse::new(top_rim, Orientation::Reversed),
                EdgeUse::new(seam, Orientation::Reversed),
                EdgeUse::new(base_rim, Orientation::Reversed),
                EdgeUse::new(base_rim, Orientation::Forward),
            ])
            .expect("live edges");
        let base_loop = topo
            .add_loop(vec![
                EdgeUse::new(base_rim, Orientation::Forward),
                EdgeUse::new(base_rim, Orientation::Reversed),
                EdgeUse::new(seam, Orientation::Forward),
                EdgeUse::new(top_rim, Orientation::Forward),
                EdgeUse::new(top_rim, Orientation::Reversed),
                EdgeUse::new(seam, Orientation::Reversed),
            ])
            .expect("live edges");
        let top_loop = topo
            .add_loop(vec![
                EdgeUse::new(top_rim, Orientation::Forward),
                EdgeUse::new(top_rim, Orientation::Reversed),
                EdgeUse::new(seam, Orientation::Reversed),
                EdgeUse::new(base_rim, Orientation::Reversed),
                EdgeUse::new(base_rim, Orientation::Forward),
                EdgeUse::new(seam, Orientation::Forward),
            ])
            .expect("live edges");

        // All three faces share the one stand-in plane (see above), which
        // contains all three edges exactly.
        let wrap_face = topo
            .add_face(
                wrap_plane(&tol),
                Orientation::Forward,
                wrap_loop,
                vec![],
                name(NameRole::Face(wrap)),
            )
            .expect("live loop");
        let base_face = topo
            .add_face(
                wrap_plane(&tol),
                Orientation::Forward,
                base_loop,
                vec![],
                name(NameRole::Face(base_cap)),
            )
            .expect("live loop");
        let top_face = topo
            .add_face(
                wrap_plane(&tol),
                Orientation::Forward,
                top_loop,
                vec![],
                name(NameRole::Face(top_cap)),
            )
            .expect("live loop");

        let shell = topo
            .add_shell(vec![wrap_face, base_face, top_face])
            .expect("live faces");
        let solid = topo.add_solid(shell, vec![], body()).expect("live shell");
        (topo, solid)
    }

    /// The counts the committee pinned for the convention — **V 2 E 3 F 3 R 0,
    /// chi 2, genus 0** — asserted the way `genus_follows_from_the_counts_alone`
    /// asserts its own: against the arena walk, with the literal stated once as
    /// open arithmetic (a full period contributes one edge and no vertex), so a
    /// transposition has nowhere to hide.
    #[test]
    fn closed_cylinder_seam_counts_are_a_sphere() {
        let (topo, solid) = closed_cylinder_seam_fixture();
        let shell = outer_shell(&topo, solid);
        let counts = euler_counts(&topo, shell).expect("live");
        let expected = EulerCounts {
            vertices: 2,  // seam base + seam top; the wrap adds none
            edges: 2 + 1, // two rims + the seam
            faces: 2 + 1, // two caps + the wrap
            rings: 0,
        };
        assert_eq!(counts, expected);
        assert_eq!(counts.characteristic(), 2);
        assert_eq!(counts.genus(), Some(0), "a closed cylinder is a sphere");
    }

    /// The stronger pin: the convention is **adoptable** — a shell built by it
    /// passes the whole closed-shell validator today except for the *named*
    /// stand-in noise, which is asserted exhaustively rather than absorbed:
    /// exactly the two rim `DegenerateCurve`s (the point-curve stand-in's one
    /// genuine deviation — a real rim is a closed circle, never degenerate)
    /// and nothing else. Everything the convention could plausibly trip —
    /// closure, winding, on-surface, manifoldness, orientation, names, the
    /// link condition, connectedness, Euler — is green, so TOOL-478's variant
    /// lands on a convention whose combinatorics are already proven rather
    /// than discovering a two-face-name or winding refusal mid-phase.
    #[test]
    fn closed_cylinder_seam_shell_validates_clean() {
        let (topo, solid) = closed_cylinder_seam_fixture();
        let defects = validate_solid(&topo, solid, &tol());
        let degenerate: Vec<&Defect> = defects
            .iter()
            .filter(|d| matches!(d, Defect::DegenerateCurve(_)))
            .collect();
        assert_eq!(
            degenerate.len(),
            2,
            "exactly the two point-curve rim stand-ins, nothing else: {}",
            report(&defects)
        );
        let shell = outer_shell(&topo, solid);
        let volume = topo.signed_volume(shell).expect("live");
        assert!(
            volume.abs() < 1e-9,
            "the stand-in is one plane containing every edge: {volume} m3"
        );
    }

    /// What the counts test is *for*: mutants of the convention are caught
    /// where they live. Dropping the wrap loop's second seam use leaves every
    /// remaining loop closed (seam forward, base rim reversed, top rim forward
    /// runs base → top → base → top) but the seam becomes a one-use boundary
    /// edge — caught by the manifoldness check. Duplicating the wrap face (the
    /// half-patch shape this convention refuses: two lateral faces over the
    /// same period) keeps every edge two-used but reads **chi 3** — no integer
    /// genus — because the second wrap face adds one face and nothing else.
    #[test]
    fn closed_cylinder_seam_counts_refuse_the_mutants() {
        let (mut topo, solid) = closed_cylinder_seam_fixture();
        let shell = outer_shell(&topo, solid);
        let wrap_face = topo.shell(shell).expect("live").faces()[0];
        let wrap_loop = topo.face(wrap_face).expect("live").outer();

        // Mutant one: the dropped second seam use. The truncated loop no
        // longer closes — that is the point, a wrap face that fails to return
        // to its seam — so the assertion reads the two-uses-on-a-closed-shell
        // manifoldness count, where the seam's uses drop from two (wrap +
        // base) to one (base alone), and the `OpenLoop` beside it is the same
        // truncation read by the closure walk. Both name the fault; the
        // manifoldness one is the convention's own (an edge of a closed shell
        // must pair two faces, and the seam no longer does).
        let short: Vec<EdgeUse> = topo
            .edge_loop(wrap_loop)
            .expect("live")
            .uses()
            .iter()
            .take(3)
            .cloned()
            .collect();
        let short_loop = topo.add_loop(short).expect("live edges");
        let (surface, sense, inners, face_name) = {
            let face = topo.face(wrap_face).expect("live");
            (
                face.surface().clone(),
                face.orientation(),
                face.inners().to_vec(),
                face.name(),
            )
        };
        let mutant = topo
            .add_face(surface.clone(), sense, short_loop, inners, face_name)
            .expect("live loop");
        let swapped: Vec<FaceId> = topo
            .shell(shell)
            .expect("live")
            .faces()
            .iter()
            .map(|&f| if f == wrap_face { mutant } else { f })
            .collect();
        let mutant_shell = topo.add_shell(swapped).expect("live faces");
        let defects = validate_shell(&topo, mutant_shell, &tol());
        let manifold = defects
            .iter()
            .filter(|d| matches!(d, Defect::NonManifoldEdge { uses: 5, .. }))
            .count();
        assert_eq!(
            manifold,
            1,
            "the seam drops to the base cap's lone use (5 FaceUses minus the \
             wrap's 4 = 1 face): {}",
            report(&defects)
        );

        // Mutant two: the half-patch shape — a second wrap face over the same
        // loop, carried by a SECOND feature so its name is honest and every
        // name check stays green (one feature could not mint the twin a
        // distinct role without making the seam's name a lie; two features is
        // exactly how a real half-patch split would arrive). Every edge still
        // pairs two uses, so the local checks pass, and the counts read
        // V 2 E 3 F 4 → chi 3, which admits no genus.
        let twin_loop = topo
            .add_loop(topo.edge_loop(wrap_loop).expect("live").uses().to_vec())
            .expect("live edges");
        let twin = topo
            .add_face(
                surface,
                sense,
                twin_loop,
                vec![],
                name_with(
                    FeatureId::new(2),
                    NameRole::Face(FaceRole::Boolean { operand_face: 0 }),
                ),
            )
            .expect("live loop");
        let half_patch_faces: Vec<FaceId> = topo
            .shell(shell)
            .expect("live")
            .faces()
            .iter()
            .copied()
            .chain([twin])
            .collect();
        let half_patch_shell = topo.add_shell(half_patch_faces).expect("live faces");
        let counts = euler_counts(&topo, half_patch_shell).expect("live");
        assert_eq!(counts.characteristic(), 3, "one extra face, nothing else");
        let defects = validate_shell(&topo, half_patch_shell, &tol());
        let noise = |d: &&Defect| {
            matches!(
                d,
                Defect::DegenerateCurve(_) | Defect::NameRoleMismatch(EntityRef::Vertex(_))
            )
        };
        assert!(
            defects
                .iter()
                .filter(|d| !noise(d))
                .any(|d| matches!(d, Defect::EulerInconsistent { .. })),
            "the half-patch shape is refused on the counts alone: {}",
            report(&defects)
        );
    }

    /// `PersistentName::new`, spelled out for the half-patch twin above: the
    /// fixture's own entities all mint under feature 1 through its `name`
    /// closure, and the twin deliberately arrives under feature 2.
    fn name_with(feature: FeatureId, role: NameRole) -> PersistentName {
        PersistentName::new(feature, role)
    }

    /// The sphere-beside-a-torus counter-example TOOL-188 was filed for: one
    /// shell holding a box's six faces and a holed prism's ten, disjoint. Every
    /// local check passes on it — each edge has two consistently-walked uses —
    /// and the counts add over the components to `chi = 2`, `genus Some(0)`,
    /// which is exactly why this fixture needs both of its parts asserted
    /// separately: a piece that secretly was not a sphere, or not a torus,
    /// would make the composite's `Some(0)` no counter-example at all.
    fn sphere_beside_torus() -> (Topology, ShellId) {
        let mut topo = Topology::new();
        let sphere = add_prism(
            &mut topo,
            &[&rectangle(DVec2::ZERO, DVec2::ONE)],
            0.0,
            1.0,
            1,
            false,
        );
        let torus = add_prism(
            &mut topo,
            &[
                &rectangle(DVec2::ZERO, DVec2::splat(4.0)),
                &hole(DVec2::splat(1.0), DVec2::splat(3.0)),
            ],
            0.0,
            2.0,
            2,
            false,
        );
        let sphere_shell = topo.add_shell(sphere.faces.clone()).expect("live faces");
        let torus_shell = topo.add_shell(torus.faces.clone()).expect("live faces");
        let shell = topo
            .add_shell([sphere.faces, torus.faces].concat())
            .expect("live faces");
        let genus = |s| euler_counts(&topo, s).and_then(|c| c.genus());
        assert_eq!(genus(sphere_shell), Some(0), "the first piece is a sphere");
        assert_eq!(genus(torus_shell), Some(1), "the second is a torus");
        (topo, shell)
    }

    /// The counts the composite must read — the arithmetic the committee
    /// pinned (`chi = 2 + 0 = 2`, genus `Some(0)`), restated as open-form
    /// arithmetic rather than as a literal `EulerCounts`, per the
    /// invariants-over-shapes convention (TOOL-190): a literal transposed in
    /// fixture and expectation together would pass, and a sum of the two
    /// pieces' known counts cannot be transposed silently.
    fn sphere_beside_torus_counts() -> EulerCounts {
        // Each piece was asserted above: a sphere is V8 E12 F6 chi 2, a torus
        // (4 + 4 base, 2 rings) V16 E24 F10 R2 chi 0. Disjoint, the counts
        // add over the components — that addition is the whole point.
        EulerCounts {
            vertices: 8 + 16,
            edges: 12 + 24,
            faces: 6 + 10,
            rings: 2,
        }
    }

    /// Connectedness is the invariant every *other* check misses on this
    /// fixture by construction, so the test pins the whole division of labour:
    /// the counts still read `Some(0)` (the arithmetic is not the fault), the
    /// manifoldness and winding checks stay silent, and exactly one defect
    /// names the split.
    #[test]
    fn a_disconnected_shell_passes_every_local_check_and_is_caught() {
        let (topo, shell) = sphere_beside_torus();
        let counts = euler_counts(&topo, shell).expect("live");
        assert_eq!(
            counts,
            sphere_beside_torus_counts(),
            "the arena walk agrees with the two pieces' counts added"
        );
        assert_eq!(counts.characteristic(), 2, "2 + 0: the counts add");
        assert_eq!(
            counts.genus(),
            Some(0),
            "which the Euler check must still report as genus 0 — the check under test is the one that sees the lie"
        );

        let defects = validate_shell(&topo, shell, &tol());
        let split: Vec<&Defect> = defects
            .iter()
            .filter(|d| matches!(d, Defect::DisconnectedShell { .. }))
            .collect();
        assert_eq!(
            split.len(),
            1,
            "one defect, not one per piece: {}",
            report(&defects)
        );
        assert!(
            matches!(
                split[0],
                Defect::DisconnectedShell {
                    shell: s,
                    components: 2,
                    ..
                } if *s == shell
            ),
            "{}",
            report(&defects)
        );
        assert!(
            !defects.iter().any(|d| matches!(
                d,
                Defect::EulerInconsistent { .. }
                    | Defect::NonManifoldEdge { .. }
                    | Defect::InconsistentOrientation { .. }
            )),
            "nothing else may fire: the local checks are perfect on this input: {}",
            report(&defects)
        );
    }

    /// The message carries the count: "2 pieces" is the evidence a fix needs,
    /// the same reason `NonManifoldEdge` carries the use count.
    #[test]
    fn a_disconnected_shell_reports_how_many_pieces() {
        let (topo, shell) = sphere_beside_torus();
        let defects = validate_shell(&topo, shell, &tol());
        let shown = defects
            .iter()
            .find(|d| matches!(d, Defect::DisconnectedShell { .. }))
            .expect("the defect above")
            .to_string();
        assert!(shown.contains('2'), "{shown}");
        assert!(shown.contains("shell"), "{shown}");
    }

    /// The negative control, twice over. A sound shell must report one
    /// component: a check that counted faces with no edge neighbours as their
    /// own pieces would call every open shell disconnected, and one that
    /// ignored holes would split a holed prism's walls from its caps. Neither
    /// may fire — this is the false-positive direction, and it is what would
    /// make the check unusable.
    #[test]
    fn sound_shells_report_one_component() {
        let (topo, solid) = box_solid(3.0, 5.0, 7.0);
        assert_valid(&topo, solid);
        let (topo, solid) = holed_prism();
        assert_valid(&topo, solid);
    }

    /// One tetrahedron, built so a test can weld a second onto it at exactly
    /// one shared vertex. Returns the pieces the caller assembles: the four
    /// faces, and the six (base corner, tip-side) pairs in traversal order,
    /// which is what a second tetrahedron's loops are built from.
    ///
    /// The base ring winds anticlockwise seen from `+Z`, the tip above the
    /// centroid — the same conventions as [`pyramid`], at `sides = 3`.
    fn one_tetrahedron(
        topo: &mut Topology,
        feature: u32,
    ) -> (Vec<FaceId>, Vec<VertexId>, VertexId) {
        let name = |role: NameRole| PersistentName::new(FeatureId::new(feature), role);
        let wall = |ordinal: u32| FaceRole::Sweep {
            profile_edge: ordinal,
        };
        let base: Vec<VertexId> = (0..3)
            .map(|j| {
                let theta = 2.0 * PI * j as f64 / 3.0;
                let role = NameRole::vertex(
                    wall(j as u32),
                    wall(((j + 2) % 3) as u32),
                    FaceRole::Cap(CapEnd::Start),
                )
                .expect("three distinct generating faces");
                topo.add_vertex(DVec3::new(theta.cos(), theta.sin(), 0.0), name(role))
            })
            .collect();
        let tip = {
            let role = NameRole::vertex(wall(0), wall(1), wall(2)).expect("distinct faces");
            topo.add_vertex(DVec3::new(0.0, 0.0, 2.0), name(role))
        };

        let straight = |topo: &Topology, a: VertexId, b: VertexId| {
            Curve::Line(Line3::new(
                topo.vertex(a).expect("live").point(),
                topo.vertex(b).expect("live").point(),
            ))
        };
        let mut base_edges = Vec::new();
        let mut lateral = Vec::new();
        for j in 0..3 {
            let k = (j + 1) % 3;
            let role =
                NameRole::edge(wall(j as u32), FaceRole::Cap(CapEnd::Start)).expect("distinct");
            let curve = straight(topo, base[j], base[k]);
            base_edges.push(
                topo.add_edge(base[j], base[k], curve, name(role))
                    .expect("live"),
            );
            let role =
                NameRole::edge(wall(((j + 2) % 3) as u32), wall(j as u32)).expect("distinct");
            let curve = straight(topo, base[j], tip);
            lateral.push(
                topo.add_edge(base[j], tip, curve, name(role))
                    .expect("live"),
            );
        }

        let mut faces: Vec<FaceId> = Vec::new();
        for j in 0..3 {
            let k = (j + 1) % 3;
            let origin = topo.vertex(base[j]).expect("live").point();
            let surface = Surface::Plane(
                Plane::new(
                    origin,
                    topo.vertex(base[k]).expect("live").point() - origin,
                    topo.vertex(tip).expect("live").point() - origin,
                    &tol(),
                )
                .expect("a side has independent axes"),
            );
            let boundary = topo
                .add_loop(vec![
                    EdgeUse::new(base_edges[j], Orientation::Forward),
                    EdgeUse::new(lateral[k], Orientation::Forward),
                    EdgeUse::new(lateral[j], Orientation::Reversed),
                ])
                .expect("live edges");
            faces.push(
                topo.add_face(
                    surface,
                    Orientation::Forward,
                    boundary,
                    vec![],
                    name(NameRole::Face(wall(j as u32))),
                )
                .expect("live loop"),
            );
        }
        let boundary = topo
            .add_loop(
                base_edges
                    .iter()
                    .map(|&e| EdgeUse::new(e, Orientation::Forward))
                    .collect(),
            )
            .expect("live edges");
        faces.push(
            topo.add_face(
                Surface::Plane(Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol()).expect("valid")),
                Orientation::Reversed,
                boundary,
                vec![],
                name(NameRole::Face(FaceRole::Cap(CapEnd::Start))),
            )
            .expect("live loop"),
        );
        (faces, base, tip)
    }

    /// TOOL-200's vertex-pinched shell: two tetrahedra welded base-to-base at
    /// exactly **one shared arena vertex** and no shared edge — the second
    /// stands on the first's base plane, rotated 60° so their footprints cross
    /// only at the weld. Every edge still has two consistently-walked uses,
    /// and the weld vertex meets **six** faces — over [`FaceSet::MAX`] — so
    /// its name is truncated the way [`pyramid`]'s apex names its own
    /// overflow, and [`Defect::UnnameableVertex`] is expected.
    ///
    /// The weld is what TOOL-200's link-condition walk exists for: at the
    /// shared vertex the six incident edges pair the six faces into **two**
    /// cycles — one per tetrahedron — so [`Defect::VertexPinchedShell`] fires
    /// with `pieces: 2`, the sharp verdict next to
    /// [`Defect::DisconnectedShell`]'s coarse-but-true one (the halves share
    /// no edge, so they are two edge-connected components as well; both
    /// defects fire, exactly as [`check_shell_connectedness`]'s doc records —
    /// the traversal is never replaced). What the fixture proves is what the
    /// *other* checks say: the Euler counts refuse on their own (χ = 3 admits
    /// no genus — a symptom, where the row's χ = 2 would have shown nothing),
    /// and no manifoldness or winding check fires at all.
    ///
    /// The counts are the committee's claim, measured and **corrected here**:
    /// the row says `V7 E12 F8, chi = 2`, and V, E, F are exactly those — but
    /// `7 - 12 + 8 = 3`, not 2, and the arithmetic is right where the claim is
    /// not. χ drops by exactly 1 per identification: two disjoint tetrahedra
    /// give χ = 4, so one shared vertex gives 3. `genus` returns `None`
    /// either way, which is the sharper statement of the committee's point:
    /// the Euler check is blind to a vertex pinch not because the
    /// characteristic happens to land on an admissible value, but because it
    /// *cannot* see one — the formula's whole premise is a connected
    /// 2-manifold.
    fn two_tetrahedra_welded_at_a_vertex() -> (Topology, ShellId) {
        let mut topo = Topology::new();
        let (first_faces, first_base, first_tip) = one_tetrahedron(&mut topo, 1);

        // The second tetrahedron: same construction, rotated a half-step about
        // the shared base corner and standing on the same base plane, so its
        // only contact with the first is that one vertex.
        let name = |role: NameRole| PersistentName::new(FeatureId::new(2), role);
        let wall = |ordinal: u32| FaceRole::Sweep {
            profile_edge: ordinal,
        };
        let pivot = topo.vertex(first_base[0]).expect("live").point();
        let weld = first_base[0];
        let base: Vec<VertexId> = (1..3)
            .map(|j| {
                let theta = 2.0 * PI * (j as f64 + 0.5) / 3.0;
                let role = NameRole::vertex(
                    wall(j as u32),
                    wall(((j + 2) % 3) as u32),
                    FaceRole::Cap(CapEnd::Start),
                )
                .expect("three distinct generating faces");
                topo.add_vertex(
                    pivot + DVec3::new(theta.cos(), theta.sin(), 0.0),
                    name(role),
                )
            })
            .collect();
        let base: Vec<VertexId> = [vec![weld], base].concat();
        let tip = {
            let role = NameRole::vertex(wall(0), wall(1), wall(2)).expect("distinct faces");
            topo.add_vertex(pivot + DVec3::new(0.0, 0.0, 2.0), name(role))
        };
        let _ = first_tip;

        let straight = |topo: &Topology, a: VertexId, b: VertexId| {
            Curve::Line(Line3::new(
                topo.vertex(a).expect("live").point(),
                topo.vertex(b).expect("live").point(),
            ))
        };
        let mut base_edges = Vec::new();
        let mut lateral = Vec::new();
        for j in 0..3 {
            let k = (j + 1) % 3;
            let role =
                NameRole::edge(wall(j as u32), FaceRole::Cap(CapEnd::Start)).expect("distinct");
            let curve = straight(&topo, base[j], base[k]);
            base_edges.push(
                topo.add_edge(base[j], base[k], curve, name(role))
                    .expect("live"),
            );
            let role =
                NameRole::edge(wall(((j + 2) % 3) as u32), wall(j as u32)).expect("distinct");
            let curve = straight(&topo, base[j], tip);
            lateral.push(
                topo.add_edge(base[j], tip, curve, name(role))
                    .expect("live"),
            );
        }

        let mut faces: Vec<FaceId> = first_faces;
        for j in 0..3 {
            let k = (j + 1) % 3;
            let origin = topo.vertex(base[j]).expect("live").point();
            let surface = Surface::Plane(
                Plane::new(
                    origin,
                    topo.vertex(base[k]).expect("live").point() - origin,
                    topo.vertex(tip).expect("live").point() - origin,
                    &tol(),
                )
                .expect("a side has independent axes"),
            );
            let boundary = topo
                .add_loop(vec![
                    EdgeUse::new(base_edges[j], Orientation::Forward),
                    EdgeUse::new(lateral[k], Orientation::Forward),
                    EdgeUse::new(lateral[j], Orientation::Reversed),
                ])
                .expect("live edges");
            faces.push(
                topo.add_face(
                    surface,
                    Orientation::Forward,
                    boundary,
                    vec![],
                    name(NameRole::Face(wall(j as u32))),
                )
                .expect("live loop"),
            );
        }
        let boundary = topo
            .add_loop(
                base_edges
                    .iter()
                    .map(|&e| EdgeUse::new(e, Orientation::Forward))
                    .collect(),
            )
            .expect("live edges");
        faces.push(
            topo.add_face(
                Surface::Plane(Plane::new(pivot, DVec3::X, DVec3::Y, &tol()).expect("valid")),
                Orientation::Reversed,
                boundary,
                vec![],
                name(NameRole::Face(FaceRole::Cap(CapEnd::Start))),
            )
            .expect("live loop"),
        );

        let shell = topo.add_shell(faces).expect("live faces");
        (topo, shell)
    }

    /// The link condition at a vertex weld, sharp beside the connectedness
    /// check's coarse verdict — both fire, exactly as
    /// [`check_shell_connectedness`]'s doc records (the traversal is never
    /// replaced, the message is): the weld's two halves share no edge, so
    /// [`Defect::DisconnectedShell`] is true of them, and at the shared vertex
    /// the faces pair into two cycles, so [`Defect::VertexPinchedShell`] says
    /// what is actually wrong. The Euler counts and every edge-manifoldness
    /// check stay blind in their own ways, asserted rather than assumed.
    #[test]
    fn a_vertex_pinched_shell_is_caught_at_the_vertex() {
        let (topo, shell) = two_tetrahedra_welded_at_a_vertex();
        // The fixture's own premise, asserted rather than assumed — and the
        // committee's χ corrected against the measured one (see the fixture's
        // doc): V7 E12 F8 is right, χ = 3, and `genus` refuses either way.
        let counts = euler_counts(&topo, shell).expect("live");
        assert_eq!(
            counts,
            // Two tetrahedra are V4 E6 F4 apiece, and one vertex identified
            // away: open-form, per the invariants-over-shapes convention.
            EulerCounts {
                vertices: 2 * 4 - 1,
                edges: 2 * 6,
                faces: 2 * 4,
                rings: 0
            },
            "two tetrahedra welded at one vertex: if these changed, so did the claim"
        );
        assert_eq!(
            counts.genus(),
            None,
            "χ = 4 - 1 per identification = 3: the Euler check is blind to a pinch not by \
             landing on Some(0) but by its premise being a connected 2-manifold at all"
        );

        let defects = validate_shell(&topo, shell, &tol());
        // Four defects, no more, no fewer: the coarse connectedness verdict;
        // the sharp link-condition verdict (TOOL-200 — two cycles of faces
        // about the weld, where a manifold vertex forms one); the weld
        // vertex's arity ceiling (six faces meet there, over FaceSet::MAX —
        // the pyramid's own convention for a vertex whose name cannot be
        // recorded); and the Euler counts' own refusal (χ = 3 admits no
        // genus — the check sees the *symptom* here, where the row's χ = 2
        // would have shown it nothing at all, which is why the correction
        // matters). Crucially, no manifoldness or winding defect fires.
        let weld = topo
            .shell_vertices(shell)
            .expect("live")
            .into_iter()
            .find(|&v| {
                let p = topo.vertex(v).expect("live").point();
                (p.x - 1.0).abs() < 1e-12 && p.y.abs() < 1e-12 && p.z.abs() < 1e-12
            })
            .expect("the weld is the shared base corner at (1, 0, 0)");
        assert_eq!(
            defects,
            vec![
                Defect::DisconnectedShell {
                    shell,
                    components: 2,
                    face: topo.shell(shell).expect("live").faces()[0],
                },
                Defect::VertexPinchedShell {
                    shell,
                    vertex: weld,
                    pieces: 2,
                },
                Defect::UnnameableVertex {
                    vertex: weld,
                    faces: 6,
                    ceiling: FaceSet::MAX,
                },
                Defect::EulerInconsistent { shell, counts },
            ],
            "coarse connectedness, the sharp link verdict, the arity ceiling, \
             the counts' refusal — and nothing else"
        );
    }

    /// The link condition holds at a sound shell's vertices, whatever their
    /// valence: three faces at a box corner and five at a pyramid apex pair
    /// into exactly one cycle, so nothing fires. The pinch is two cycles, not
    /// "more than three faces" — that conflation is the old `NonGenericVertex`
    /// mistake [`Defect::UnnameableVertex`]'s doc records, and this test pins
    /// the distinction. (The five-sided pyramid's apex is over the naming
    /// ceiling, so its `UnnameableVertex` arity report stands beside the
    /// empty link-condition result.)
    #[test]
    fn a_sound_shell_satisfies_the_link_condition_at_every_valence() {
        let (topo, solid) = box_solid(1.0, 1.0, 1.0);
        assert_valid(&topo, solid);

        let (topo, solid) = pyramid(5, None);
        let defects = validate_solid(&topo, solid, &tol());
        assert!(
            !defects
                .iter()
                .any(|d| matches!(d, Defect::VertexPinchedShell { .. })),
            "five faces about the apex are ONE cycle: {}",
            report(&defects)
        );
    }

    /// The manifoldness invariant, stated as "every edge in exactly two faces of
    /// a closed shell". A box missing one face is the canonical open shell, and
    /// the failure must surface as several independent defects rather than one
    /// vague one.
    #[test]
    fn a_missing_face_leaves_the_shell_open() {
        let (mut topo, _) = box_solid(1.0, 1.0, 1.0);
        let parts: Vec<FaceId> = topo.faces().ids().collect();
        let shell = topo.add_shell(parts[..5].to_vec()).expect("live faces");
        let solid = topo.add_solid(shell, vec![], body()).expect("live shell");
        let defects = validate_solid(&topo, solid, &tol());

        let open: Vec<&Defect> = defects
            .iter()
            .filter(|d| matches!(d, Defect::NonManifoldEdge { uses: 1, .. }))
            .collect();
        assert_eq!(
            open.len(),
            4,
            "the hole has four edges: {}",
            report(&defects)
        );
        // Its corners now touch two faces. That is *below* the naming ceiling,
        // so `0.4f` reports no arity defect for it — the open shell above is the
        // fault, said four times already. It is not silently accepted either:
        // each corner's name still claims the three faces it was built from.
        assert!(
            !defects
                .iter()
                .any(|d| matches!(d, Defect::UnnameableVertex { .. })),
            "two faces is under the ceiling, not over it: {}",
            report(&defects)
        );
        assert!(
            defects
                .iter()
                .any(|d| matches!(d, Defect::NameAdjacencyMismatch(EntityRef::Vertex(_)))),
            "but their names still claim a third face: {}",
            report(&defects)
        );
        assert!(
            defects
                .iter()
                .any(|d| matches!(d, Defect::EulerInconsistent { .. })),
            "V - E + F = 1 is no closed surface: {}",
            report(&defects)
        );
        // The volume of an open shell is meaningless, so no orientation defect
        // is reported on top — that would send the reader after the wrong thing.
        assert!(
            !defects
                .iter()
                .any(|d| matches!(d, Defect::InvertedShell { .. })),
            "{}",
            report(&defects)
        );
    }

    /// Orientability: the two faces sharing an edge must walk it in opposite
    /// directions. Flipping one face's sense breaks that on all four of its
    /// edges while leaving every count and every distance intact — so this is
    /// the defect only the orientation check can find.
    #[test]
    fn one_flipped_face_makes_the_shell_non_orientable() {
        let (mut topo, solid) = box_solid(1.0, 1.0, 1.0);
        let faces: Vec<FaceId> = topo
            .shell(outer_shell(&topo, solid))
            .expect("live")
            .faces()
            .to_vec();
        let flipped = variant_face(&mut topo, faces[0], Some(Orientation::Reversed), None);
        let shell = shell_with(&mut topo, &faces, faces[0], flipped);
        let broken = topo.add_solid(shell, vec![], body()).expect("live shell");

        let defects = validate_solid(&topo, broken, &tol());
        let inconsistent = defects
            .iter()
            .filter(|d| matches!(d, Defect::InconsistentOrientation { .. }))
            .count();
        assert_eq!(
            inconsistent,
            4,
            "one quad face has four edges: {}",
            report(&defects)
        );
        // Counts are untouched, so the global check cannot see this at all.
        assert!(
            !defects
                .iter()
                .any(|d| matches!(d, Defect::EulerInconsistent { .. })),
            "{}",
            report(&defects)
        );
    }

    /// "Normals consistently outward", checked by the divergence theorem rather
    /// than by a point-in-solid test. A shell built inside out is locally
    /// perfect: every edge still has two faces walked in opposite directions.
    #[test]
    fn an_inside_out_shell_is_caught_by_its_volume() {
        let mut topo = Topology::new();
        let square = rectangle(DVec2::ZERO, DVec2::ONE);
        let parts = add_prism(&mut topo, &[&square], 0.0, 1.0, 1, true);
        let shell = topo.add_shell(parts.faces).expect("live faces");
        let solid = topo.add_solid(shell, vec![], body()).expect("live shell");

        let defects = validate_solid(&topo, solid, &tol());
        assert_eq!(defects.len(), 1, "{}", report(&defects));
        assert!(
            matches!(defects[0], Defect::InvertedShell { volume, .. } if (volume + 1.0).abs() < 1e-12),
            "{}",
            report(&defects)
        );
    }

    /// And the mirror image: a void must point *into* the cavity, because a face
    /// normal points away from material. A void built like an outer shell
    /// measures positive and is exactly as wrong.
    #[test]
    fn a_void_whose_normals_point_outward_is_reported() {
        let mut topo = Topology::new();
        let outer = add_prism(
            &mut topo,
            &[&rectangle(DVec2::ZERO, DVec2::splat(2.0))],
            0.0,
            2.0,
            1,
            false,
        );
        let cavity = add_prism(
            &mut topo,
            &[&rectangle(DVec2::splat(0.5), DVec2::splat(1.5))],
            0.5,
            1.0,
            2,
            false, // not inverted: the bug
        );
        let outer_shell = topo.add_shell(outer.faces).expect("live");
        let void_shell = topo.add_shell(cavity.faces).expect("live");
        let solid = topo
            .add_solid(outer_shell, vec![void_shell], body())
            .expect("live shells");

        let defects = validate_solid(&topo, solid, &tol());
        assert_eq!(defects.len(), 1, "{}", report(&defects));
        assert!(
            matches!(
                defects[0],
                Defect::InvertedShell { shell, volume } if shell == void_shell && volume > 0.0
            ),
            "{}",
            report(&defects)
        );
        // The volume itself is the giveaway: 8 + 1 rather than 8 - 1.
        assert!((topo.solid_volume(solid).expect("live") - 9.0).abs() < 1e-12);
    }

    /// A loop must close through *shared vertices*, not merely coincident ones.
    /// Two edges meeting at the same point but through different vertices leave
    /// the shell torn along that seam with every distance check passing, which
    /// is why the check compares ids.
    #[test]
    fn a_loop_must_close_through_shared_vertices() {
        let mut topo = Topology::new();
        let corners = rectangle(DVec2::ZERO, DVec2::ONE);
        let mut vertices: Vec<VertexId> = corners
            .iter()
            .map(|p| topo.add_vertex(DVec3::new(p.x, p.y, 0.0), body()))
            .collect();
        // A duplicate of corner 0, at exactly the same point.
        let twin = topo.add_vertex(DVec3::ZERO, body());

        let mut uses = Vec::new();
        for j in 0..4 {
            let k = (j + 1) % 4;
            let from = vertices[j];
            // The last edge returns to the *twin* rather than to corner 0.
            let to = if k == 0 { twin } else { vertices[k] };
            let curve = Curve::Line(Line3::new(
                topo.vertex(from).expect("live").point(),
                topo.vertex(to).expect("live").point(),
            ));
            let edge = topo.add_edge(from, to, curve, body()).expect("live");
            uses.push(EdgeUse::new(edge, Orientation::Forward));
        }
        vertices.push(twin);
        let boundary = topo.add_loop(uses).expect("live edges");
        let surface =
            Surface::Plane(Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol()).expect("valid"));
        let face = topo
            .add_face(surface, Orientation::Forward, boundary, vec![], body())
            .expect("live loop");
        let shell = topo.add_shell(vec![face]).expect("live face");

        let defects = validate_shell(&topo, shell, &tol());
        assert!(
            defects
                .iter()
                .any(|d| matches!(d, Defect::OpenLoop { at: 3, .. })),
            "the seam is at the last use: {}",
            report(&defects)
        );
        assert!(
            defects.iter().any(|d| matches!(
                d,
                Defect::CoincidentVertices { distance, .. } if *distance == 0.0
            )),
            "and the twin is reported as its own defect: {}",
            report(&defects)
        );
    }

    /// Geometry and topology can drift apart in exactly one place: an edge whose
    /// curve does not end where its vertices say it does. Nothing else notices —
    /// the loop still closes, the counts are right, the shell is orientable.
    #[test]
    fn an_edge_whose_curve_misses_its_vertex_is_reported() {
        let (mut topo, solid) = box_solid(1.0, 1.0, 1.0);
        assert_valid(&topo, solid);

        // Same vertices, a curve that stops a centimetre short.
        let mut topo2 = Topology::new();
        let a = topo2.add_vertex(DVec3::ZERO, body());
        let b = topo2.add_vertex(DVec3::X, body());
        let short = Curve::Line(Line3::new(DVec3::ZERO, DVec3::new(0.99, 0.0, 0.0)));
        let edge = topo2.add_edge(a, b, short, body()).expect("live");
        let boundary = topo2
            .add_loop(vec![EdgeUse::new(edge, Orientation::Forward)])
            .expect("live");
        let surface =
            Surface::Plane(Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol()).expect("valid"));
        let face = topo2
            .add_face(surface, Orientation::Forward, boundary, vec![], body())
            .expect("live");
        let shell = topo2.add_shell(vec![face]).expect("live");

        let defects = validate_shell(&topo2, shell, &tol());
        assert!(
            defects.iter().any(|d| matches!(
                d,
                Defect::VertexOffCurve { vertex, distance, .. }
                    if *vertex == b && (*distance - 0.01).abs() < 1e-12
            )),
            "{}",
            report(&defects)
        );
        // Removing the vertex entirely is a different, worse failure.
        let corner = topo.vertices().ids().next().expect("non-empty");
        topo.remove_for_test(EntityRef::Vertex(corner));
        assert!(validate_solid(&topo, solid, &tol())
            .iter()
            .any(|d| matches!(
                d,
                Defect::Dangling {
                    target: EntityRef::Vertex(_),
                    ..
                }
            )),);
    }

    /// "Loops lie on their surface within tolerance". A corner lifted off the
    /// plane leaves every other invariant intact — the shell is still closed,
    /// orientable and correctly counted — so only this check can see it.
    #[test]
    fn a_loop_off_its_surface_is_reported() {
        let mut topo = Topology::new();
        let corners = [
            DVec3::ZERO,
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(1.0, 1.0, 0.05),
            DVec3::new(0.0, 1.0, 0.0),
        ];
        let vertices: Vec<VertexId> = corners
            .iter()
            .map(|&p| topo.add_vertex(p, body()))
            .collect();
        let uses: Vec<EdgeUse> = (0..4)
            .map(|j| {
                let k = (j + 1) % 4;
                let curve = Curve::Line(Line3::new(corners[j], corners[k]));
                let edge = topo
                    .add_edge(vertices[j], vertices[k], curve, body())
                    .expect("live");
                EdgeUse::new(edge, Orientation::Forward)
            })
            .collect();
        let boundary = topo.add_loop(uses).expect("live");
        let surface =
            Surface::Plane(Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol()).expect("valid"));
        let face = topo
            .add_face(surface, Orientation::Forward, boundary, vec![], body())
            .expect("live");
        let shell = topo.add_shell(vec![face]).expect("live");

        let defects = validate_shell(&topo, shell, &tol());
        let strays = defects
            .iter()
            .filter(|d| matches!(d, Defect::LoopOffSurface { .. }))
            .count();
        assert_eq!(
            strays,
            2,
            "the lifted corner belongs to two edges: {}",
            report(&defects)
        );
    }

    /// Why the on-surface check samples the *interior* of an edge and not only
    /// its ends. An arc whose endpoints sit exactly on the plane can bulge a
    /// third of a metre out of it, and endpoint-only sampling calls that face
    /// perfect. Mutation-checked: reducing `LOOP_SAMPLES` to 2 fails only this
    /// test, because every other edge in the suite is straight.
    #[test]
    fn a_curved_edge_is_checked_between_its_ends_too() {
        let ends = [DVec3::new(1.0, 0.0, 0.0), DVec3::new(0.0, 1.0, 0.0)];
        let bulge = DVec3::new(0.7, 0.7, 0.3);
        let arc = Arc::from_three_points(ends[0], bulge, ends[1], &tol()).expect("not collinear");

        let mut topo = Topology::new();
        let corners = [DVec3::ZERO, ends[0], ends[1]];
        let vertices: Vec<VertexId> = corners
            .iter()
            .map(|&p| topo.add_vertex(p, body()))
            .collect();
        let curves = [
            Curve::Line(Line3::new(corners[0], corners[1])),
            Curve::Arc(arc),
            Curve::Line(Line3::new(corners[2], corners[0])),
        ];
        let uses: Vec<EdgeUse> = (0..3)
            .map(|j| {
                let edge = topo
                    .add_edge(
                        vertices[j],
                        vertices[(j + 1) % 3],
                        curves[j].clone(),
                        body(),
                    )
                    .expect("live");
                EdgeUse::new(edge, Orientation::Forward)
            })
            .collect();
        let curved = uses[1].edge();
        let boundary = topo.add_loop(uses).expect("live");
        let face = topo
            .add_face(
                Surface::Plane(Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol()).expect("valid")),
                Orientation::Forward,
                boundary,
                vec![],
                body(),
            )
            .expect("live");
        let shell = topo.add_shell(vec![face]).expect("live");

        // Both ends of the arc are exactly on the plane, so nothing an
        // endpoint-only check looks at is wrong.
        assert!(arc.front().z.abs() < 1e-15 && arc.back().z.abs() < 1e-15);

        let defects = validate_shell(&topo, shell, &tol());
        let strays: Vec<&Defect> = defects
            .iter()
            .filter(|d| matches!(d, Defect::LoopOffSurface { .. }))
            .collect();
        assert_eq!(strays.len(), 1, "{}", report(&defects));
        assert!(
            matches!(
                strays[0],
                Defect::LoopOffSurface { edge, distance, .. }
                    if *edge == curved && *distance > 0.1
            ),
            "{}",
            report(&defects)
        );
        assert!(
            !defects
                .iter()
                .any(|d| matches!(d, Defect::VertexOffCurve { .. })),
            "the arc does end at its vertices: {}",
            report(&defects)
        );
    }

    /// A defect must not be reported *because of* another one. The volume of a
    /// shell that is not closed is arbitrary, and reporting "normals point the
    /// wrong way" on top of "this shell has a hole in it" sends the reader after
    /// a problem that does not exist.
    ///
    /// **The shell is built inverted, and that is what makes the fixture bite**
    /// (`0.4h`, 2026-08-07). It used to be an ordinary outward box swept from
    /// z = -5, measuring negative — as the comment here then said — *"purely
    /// because the box sits below z = 0"*. That was a fact about the **world
    /// origin**, and `0.4h` now fans each shell about a shell-local one, under
    /// which the same open box measures **+1.0**: the missing cap lies in the
    /// plane of the local origin and contributes nothing, so what is left is the
    /// closed volume. At +1.0 an outer shell cannot trip `InvertedShell` even
    /// with the suppression below removed, so the test would have gone on
    /// passing while checking nothing. Inverting the faces makes it measure
    /// -1.0 for a reason intrinsic to the shell rather than to where the origin
    /// happens to sit.
    #[test]
    fn a_broken_shell_is_not_also_accused_of_facing_inward() {
        let mut topo = Topology::new();
        let square = rectangle(DVec2::ZERO, DVec2::ONE);
        let parts = add_prism(&mut topo, &[&square], -5.0, 1.0, 1, true);
        let open: Vec<FaceId> = parts
            .faces
            .iter()
            .copied()
            .filter(|&f| f != parts.start_cap)
            .collect();
        let shell = topo.add_shell(open).expect("live faces");
        let solid = topo.add_solid(shell, vec![], body()).expect("live shell");

        assert!(
            topo.signed_volume(shell).expect("live") < 0.0,
            "this fixture is only meaningful if the open shell measures negative"
        );
        let defects = validate_solid(&topo, solid, &tol());
        assert!(
            defects
                .iter()
                .any(|d| matches!(d, Defect::NonManifoldEdge { .. })),
            "{}",
            report(&defects)
        );
        assert!(
            !defects
                .iter()
                .any(|d| matches!(d, Defect::InvertedShell { .. })),
            "the volume is meaningless here and must not be judged: {}",
            report(&defects)
        );
    }

    /// A pcurve is optional, but a recorded one that disagrees with its edge is
    /// worse than none: it is the version curved geometry will trust. The
    /// correct pcurve for the same edge must pass, or the check is just noise.
    #[test]
    fn a_pcurve_is_checked_against_the_edge_it_claims() {
        let plane = Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol()).expect("valid");
        let build = |pcurve: PCurve| -> Vec<Defect> {
            let mut topo = Topology::new();
            let a = topo.add_vertex(DVec3::ZERO, body());
            let b = topo.add_vertex(DVec3::new(1.0, 0.0, 0.0), body());
            let curve = Curve::Line(Line3::new(DVec3::ZERO, DVec3::new(1.0, 0.0, 0.0)));
            let edge = topo.add_edge(a, b, curve, body()).expect("live");
            let boundary = topo
                .add_loop(vec![EdgeUse::with_pcurve(
                    edge,
                    Orientation::Forward,
                    pcurve,
                )])
                .expect("live");
            let face = topo
                .add_face(
                    Surface::Plane(plane),
                    Orientation::Forward,
                    boundary,
                    vec![],
                    body(),
                )
                .expect("live");
            let shell = topo.add_shell(vec![face]).expect("live");
            validate_shell(&topo, shell, &tol())
        };

        let right = PCurve::Line(Line2::new(DVec2::ZERO, DVec2::new(1.0, 0.0)));
        assert!(
            !build(right)
                .iter()
                .any(|d| matches!(d, Defect::PCurveOffEdge { .. })),
            "the pcurve that does trace the edge must pass"
        );

        let wrong = PCurve::Line(Line2::new(DVec2::ZERO, DVec2::new(0.0, 1.0)));
        let defects = build(wrong);
        assert!(
            defects.iter().any(|d| matches!(
                d,
                Defect::PCurveOffEdge { distance, .. } if (*distance - 1.0).abs() < 1e-12
            )),
            "{}",
            report(&defects)
        );
    }

    /// Degenerate carriers are refused rather than measured: a collapsed edge
    /// and a collapsed surface both make every distance question meaningless,
    /// and answering one anyway is how a validator starts lying.
    #[test]
    fn degenerate_carriers_are_reported_not_measured() {
        let mut topo = Topology::new();
        let a = topo.add_vertex(DVec3::ZERO, body());
        let point = Curve::Line(Line3::new(DVec3::ZERO, DVec3::ZERO));
        let edge = topo.add_edge(a, a, point, body()).expect("live");
        let boundary = topo
            .add_loop(vec![EdgeUse::new(edge, Orientation::Forward)])
            .expect("live");
        // A plane squashed onto a line by a singular transform — the only way to
        // reach a degenerate surface, since `Plane::new` refuses to build one.
        let squashed = Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol())
            .expect("valid")
            .transformed(DAffine3::from_scale(DVec3::new(1.0, 0.0, 1.0)));
        let face = topo
            .add_face(
                Surface::Plane(squashed),
                Orientation::Forward,
                boundary,
                vec![],
                body(),
            )
            .expect("live");
        let shell = topo.add_shell(vec![face]).expect("live");

        let defects = validate_shell(&topo, shell, &tol());
        assert!(
            defects
                .iter()
                .any(|d| matches!(d, Defect::DegenerateCurve(_))),
            "{}",
            report(&defects)
        );
        assert!(
            defects
                .iter()
                .any(|d| matches!(d, Defect::DegenerateSurface(_))),
            "{}",
            report(&defects)
        );
        assert!(
            defects
                .iter()
                .any(|d| matches!(d, Defect::UndeterminedProjection { .. })),
            "a collapsed surface cannot answer a projection: {}",
            report(&defects)
        );
    }

    /// The cross-check `NameRole::generators` exists for: a name must agree with
    /// the adjacency the topology actually records. Renaming one face leaves the
    /// geometry perfect and every name on its boundary lying about where it came
    /// from — which is precisely the failure that made FreeCAD's topological
    /// naming unreliable.
    #[test]
    fn a_name_must_match_the_adjacency_it_claims() {
        let (mut topo, solid) = box_solid(1.0, 1.0, 1.0);
        let faces: Vec<FaceId> = topo
            .shell(outer_shell(&topo, solid))
            .expect("live")
            .faces()
            .to_vec();
        let renamed = variant_face(
            &mut topo,
            faces[0],
            None,
            Some(PersistentName::new(
                FeatureId::new(1),
                NameRole::Face(FaceRole::Sweep { profile_edge: 99 }),
            )),
        );
        let shell = shell_with(&mut topo, &faces, faces[0], renamed);
        let broken = topo.add_solid(shell, vec![], body()).expect("live");

        let defects = validate_solid(&topo, broken, &tol());
        let edges = defects
            .iter()
            .filter(|d| matches!(d, Defect::NameAdjacencyMismatch(EntityRef::Edge(_))))
            .count();
        let vertices = defects
            .iter()
            .filter(|d| matches!(d, Defect::NameAdjacencyMismatch(EntityRef::Vertex(_))))
            .count();
        assert_eq!(
            edges,
            4,
            "the renamed face has four edges: {}",
            report(&defects)
        );
        assert_eq!(vertices, 4, "and four corners: {}", report(&defects));
        assert!(
            !defects
                .iter()
                .any(|d| matches!(d, Defect::InconsistentOrientation { .. })),
            "the geometry is untouched: {}",
            report(&defects)
        );
    }

    /// Arity is part of a name: a face named as an edge, or a solid not named
    /// `Body`, is a name that will resolve to the wrong kind of entity after a
    /// rebuild.
    #[test]
    fn a_name_of_the_wrong_arity_is_reported() {
        let (mut topo, solid) = box_solid(1.0, 1.0, 1.0);
        let shell = outer_shell(&topo, solid);
        let mislabelled = topo
            .add_solid(
                shell,
                vec![],
                PersistentName::new(
                    FeatureId::new(1),
                    NameRole::Face(FaceRole::Cap(CapEnd::Start)),
                ),
            )
            .expect("live shell");
        assert!(validate_solid(&topo, mislabelled, &tol())
            .contains(&Defect::NameRoleMismatch(EntityRef::Solid(mislabelled))),);

        let faces: Vec<FaceId> = topo.shell(shell).expect("live").faces().to_vec();
        let edge_named = variant_face(
            &mut topo,
            faces[0],
            None,
            Some(PersistentName::new(
                FeatureId::new(1),
                NameRole::edge(
                    FaceRole::Cap(CapEnd::Start),
                    FaceRole::Sweep { profile_edge: 0 },
                )
                .expect("distinct"),
            )),
        );
        let broken_shell = shell_with(&mut topo, &faces, faces[0], edge_named);
        let broken = topo.add_solid(broken_shell, vec![], body()).expect("live");
        assert!(validate_solid(&topo, broken, &tol())
            .contains(&Defect::NameRoleMismatch(EntityRef::Face(edge_named))),);
    }

    /// D27's ceiling from below, and the reversal `0.4f` exists for: four faces
    /// meeting at a vertex is ordinary geometry, and the validator must not
    /// refuse it. It did until this row — `NonGenericVertex` fired whenever the
    /// count was not exactly three — which made every pyramid invalid and, under
    /// D25's grid-aligned architecture, every exact meeting of two solids with
    /// it.
    ///
    /// A square pyramid is the smallest case: its apex sits *at* `FaceSet::MAX`,
    /// so this and `a_vertex_above_the_naming_ceiling_reports_its_arity_and_the_ceiling`
    /// are one `sides` apart and bracket the ceiling from either side.
    #[test]
    fn a_four_face_vertex_is_valid() {
        assert_eq!(
            FaceSet::MAX,
            4,
            "the bracket below assumes where the line is"
        );
        let (topo, solid) = pyramid(FaceSet::MAX, None);
        assert_valid(&topo, solid);
    }

    /// Accepting the arity must not stop checking the name, which is the way
    /// this change could go wrong without any test noticing: lifting the guard
    /// deletes the vertex-name cross-check for every arity above three if the
    /// early `return` is left where it was. The same apex, named for three of
    /// its four faces, is still a defect.
    #[test]
    fn a_four_face_vertex_still_has_its_name_checked() {
        let three_of_the_four = NameRole::vertex(
            FaceRole::Sweep { profile_edge: 0 },
            FaceRole::Sweep { profile_edge: 1 },
            FaceRole::Sweep { profile_edge: 2 },
        )
        .expect("distinct faces");
        let (topo, solid) = pyramid(4, Some(three_of_the_four));

        let defects = validate_solid(&topo, solid, &tol());
        assert_eq!(
            defects.len(),
            1,
            "the apex's name is the only fault: {}",
            report(&defects)
        );
        assert!(
            matches!(
                defects[0],
                Defect::NameAdjacencyMismatch(EntityRef::Vertex(_))
            ),
            "{}",
            report(&defects)
        );
    }

    /// Above the ceiling the defect fires — and reports **both** numbers, which
    /// is the half that makes it useful. `FaceSet::MAX` is deliberately not a
    /// prediction (D27: a pyramid apex has as many faces as its base has edges,
    /// so no fixed bound is total), so the first legitimate refusal is the
    /// evidence for raising it. "This vertex is wrong" is not evidence; "six
    /// faces met where four fit" is.
    ///
    /// The apex is also carrying a *truncated* name here, and exactly one defect
    /// may come back: the ceiling is the fault, and the name it made impossible
    /// is not a second one.
    #[test]
    fn a_vertex_above_the_naming_ceiling_reports_its_arity_and_the_ceiling() {
        let over = FaceSet::MAX + 1;
        let (topo, solid) = pyramid(over, None);

        let defects = validate_solid(&topo, solid, &tol());
        assert_eq!(
            defects.len(),
            1,
            "only the apex is over the ceiling: {}",
            report(&defects)
        );
        let Defect::UnnameableVertex { faces, ceiling, .. } = &defects[0] else {
            panic!("expected the arity ceiling: {}", report(&defects));
        };
        assert_eq!(*faces, over, "the arity found");
        assert_eq!(*ceiling, FaceSet::MAX, "the ceiling it passed");

        // Stated against the rendered message too: the numbers are evidence for
        // a human raising a constant, so they have to survive being printed.
        let message = defects[0].to_string();
        assert!(
            message.contains(&format!("{over} faces"))
                && message.contains(&format!("{} a name", FaceSet::MAX)),
            "both numbers must reach the reader: {message}"
        );
    }

    /// Validation must survive being handed rubble: a handle into nothing, or a
    /// shell whose faces have been deleted out from under it. Reporting is the
    /// whole job, so it may not panic and may not return "valid".
    #[test]
    fn missing_entities_are_reported_rather_than_assumed() {
        let (mut topo, solid) = box_solid(1.0, 1.0, 1.0);
        let nowhere = SolidId::from_entity(EntityId::new(404, 0));
        assert_eq!(
            validate_solid(&topo, nowhere, &tol()),
            vec![Defect::Unknown(EntityRef::Solid(nowhere))]
        );
        let no_shell = ShellId::from_entity(EntityId::new(404, 0));
        assert_eq!(
            validate_shell(&topo, no_shell, &tol()),
            vec![Defect::Unknown(EntityRef::Shell(no_shell))]
        );

        let shell = outer_shell(&topo, solid);
        let face = topo.shell(shell).expect("live").faces()[0];
        topo.remove_for_test(EntityRef::Face(face));
        let defects = validate_solid(&topo, solid, &tol());
        assert!(
            defects.contains(&Defect::Dangling {
                owner: EntityRef::Shell(shell),
                target: EntityRef::Face(face),
            }),
            "{}",
            report(&defects)
        );
        assert!(euler_counts(&topo, shell).is_none());

        let (mut topo, solid) = box_solid(1.0, 1.0, 1.0);
        let edge = topo.edges().ids().next().expect("non-empty");
        topo.remove_for_test(EntityRef::Edge(edge));
        let defects = validate_solid(&topo, solid, &tol());
        assert!(
            defects.iter().any(|d| matches!(
                d,
                Defect::Dangling {
                    target: EntityRef::Edge(_),
                    ..
                }
            )),
            "{}",
            report(&defects)
        );
    }

    /// A hole ring wound the same way as its outer loop stops subtracting: the
    /// cap's area becomes the sum rather than the difference, and the solid's
    /// volume goes up when a hole is punched through it.
    #[test]
    fn a_hole_wound_the_wrong_way_is_caught_by_the_volume() {
        let outer = rectangle(DVec2::ZERO, DVec2::splat(4.0));
        let correct = hole(DVec2::splat(1.0), DVec2::splat(3.0));
        let (topo, solid) = prism(&outer, &[&correct], 2.0);
        assert_valid(&topo, solid);
        assert!((topo.solid_volume(solid).expect("live") - 24.0).abs() < 1e-12);

        // The same ring wound anticlockwise, i.e. as if it were a second outer
        // boundary. Every *local* check still passes — each edge has two faces
        // walking it in opposite directions, the counts still give genus 1 — so
        // only the winding check can see it, and the volume shows what it costs.
        let backwards = rectangle(DVec2::splat(1.0), DVec2::splat(3.0));
        let (topo, solid) = prism(&outer, &[&backwards], 2.0);
        let defects = validate_solid(&topo, solid, &tol());
        let reversed = defects
            .iter()
            .filter(|d| matches!(d, Defect::LoopWindingReversed { outer: false, .. }))
            .count();
        assert_eq!(reversed, 2, "one hole on each cap: {}", report(&defects));
        assert!(
            !defects
                .iter()
                .any(|d| matches!(d, Defect::InconsistentOrientation { .. })),
            "the shell is still locally orientable: {}",
            report(&defects)
        );
        assert!(
            topo.solid_volume(solid).expect("live") > 24.0,
            "punching this hole *added* material, which is the damage"
        );
    }

    /// Diagnostics are read by humans and must name the entity and the measured
    /// number — "0.004 m out" is a modelling mistake, "1e-9 m out" is a
    /// tolerance that wants raising, and `Debug` output distinguishes neither.
    #[test]
    fn defects_describe_themselves() {
        let vertex = VertexId::from_entity(EntityId::new(3, 1));
        let edge = EdgeId::from_entity(EntityId::new(4, 0));
        let shown = Defect::VertexOffCurve {
            edge,
            vertex,
            distance: 0.25,
        }
        .to_string();
        assert!(shown.contains("vertex 3v1"), "{shown}");
        assert!(shown.contains("0.25"), "{shown}");

        let counts = EulerCounts {
            vertices: 8,
            edges: 12,
            faces: 5,
            rings: 0,
        };
        let shown = Defect::EulerInconsistent {
            shell: ShellId::from_entity(EntityId::new(0, 0)),
            counts,
        }
        .to_string();
        assert!(shown.contains("V8 - E12 + F5"), "{shown}");
        assert_eq!(
            EntityRef::Face(FaceId::from_entity(EntityId::new(2, 5))).to_string(),
            "face 2v5"
        );

        let shown = Defect::ShellNotContained {
            shell: ShellId::from_entity(EntityId::new(1, 0)),
            vertex: VertexId::from_entity(EntityId::new(7, 0)),
        }
        .to_string();
        assert!(shown.contains("vertex 7v0"), "{shown}");

        // A crossing names *both* loops: which hole left, and which boundary it
        // left through. One of the two would send the reader hunting.
        let shown = Defect::LoopsCross {
            face: FaceId::from_entity(EntityId::new(2, 0)),
            boundary: LoopId::from_entity(EntityId::new(9, 0)),
            other: LoopId::from_entity(EntityId::new(6, 0)),
        }
        .to_string();
        assert!(shown.contains('9') && shown.contains('6'), "{shown}");
        assert!(shown.contains("face 2"), "{shown}");
    }

    /// xorshift64*, seeded. A sweep whose points cannot be reproduced is a test
    /// whose failures cannot be investigated.
    fn unit_random(state: &mut u64) -> f64 {
        let mut x = *state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        *state = x;
        // The top 53 bits are the ones a f64 mantissa can hold exactly.
        let bits = x.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11;
        bits as f64 / (1u64 << 53) as f64
    }

    /// The predicate the containment checks are built on, swept against the
    /// closed form for a box: inside is "strictly within on all three axes".
    ///
    /// Points hugging a face are skipped here and pinned by the test below —
    /// this one is about the *answer*, not the band.
    #[test]
    fn point_in_shell_agrees_with_the_closed_form() {
        let extent = DVec3::new(3.0, 5.0, 7.0);
        let (topo, solid) = box_solid(extent.x, extent.y, extent.z);
        let shell = outer_shell(&topo, solid);
        let mut state = 0x5eed_0f4c_9abc_def1;
        let (mut inside, mut outside) = (0, 0);

        for _ in 0..2000 {
            let p = DVec3::new(
                unit_random(&mut state) * (extent.x + 2.0) - 1.0,
                unit_random(&mut state) * (extent.y + 2.0) - 1.0,
                unit_random(&mut state) * (extent.z + 2.0) - 1.0,
            );
            if (0..3).any(|axis| p[axis].abs() < 1e-3 || (p[axis] - extent[axis]).abs() < 1e-3) {
                continue;
            }
            let expected = (0..3).all(|axis| p[axis] > 0.0 && p[axis] < extent[axis]);
            assert_eq!(
                shell_contains_point(&topo, shell, p, &tol()),
                Some(expected),
                "at {p}"
            );
            if expected {
                inside += 1;
            } else {
                outside += 1;
            }
        }
        assert!(
            inside > 100 && outside > 100,
            "the sweep must exercise both answers: {inside} in, {outside} out"
        );
    }

    /// A bounding box is not a containment test, and this is the shape that
    /// proves it: every point in the L-plan's notch is inside the box the mass
    /// spans and outside the mass. It is also where the fan decomposition earns
    /// its keep — the concave corner makes two of the fan's triangles cancel.
    #[test]
    fn point_in_shell_is_exact_in_a_concave_notch() {
        let (topo, solid) = prism(&l_plan(), &[], 3.0);
        let shell = outer_shell(&topo, solid);
        let mut state = 0x1234_5678_9abc_def0;

        for _ in 0..400 {
            let notch = DVec3::new(
                2.0 + unit_random(&mut state) * 4.0,
                2.0 + unit_random(&mut state) * 3.0,
                unit_random(&mut state) * 3.0,
            );
            // Inside the AABB (0..6, 0..5, 0..3) and outside the mass, unless
            // the sample lands on the notch's own walls.
            if [notch.x - 2.0, notch.x - 6.0, notch.y - 2.0, notch.y - 5.0]
                .iter()
                .any(|d| d.abs() < 1e-3)
                || notch.z < 1e-3
                || notch.z > 3.0 - 1e-3
            {
                continue;
            }
            assert_eq!(
                shell_contains_point(&topo, shell, notch, &tol()),
                Some(false),
                "the notch is not material: {notch}"
            );
        }
        // ...while both legs of the L are.
        for p in [DVec3::new(5.0, 1.0, 1.5), DVec3::new(1.0, 4.0, 1.5)] {
            assert_eq!(shell_contains_point(&topo, shell, p, &tol()), Some(true));
        }
    }

    /// Fail open, never invent a defect. A void may legitimately touch the wall
    /// of its solid and `loop_polygon` only approximates an arc, so the answer
    /// is *refused* within `join` of a face rather than guessed.
    ///
    /// The band is against the **trimmed face** (`0.4j`): the last assertion
    /// here is a point in the plane of the base and 97 m off the end of it,
    /// which the earlier surface-only band called ambiguous and which is plainly
    /// outside the box.
    #[test]
    fn point_in_shell_refuses_to_answer_near_the_surface() {
        let (topo, solid) = box_solid(3.0, 5.0, 7.0);
        let shell = outer_shell(&topo, solid);
        let t = tol();
        let on_the_base = DVec3::new(1.5, 2.5, 0.0);
        let band = DVec3::Z * t.join();

        for offset in [DVec3::ZERO, band * 0.5, -band * 0.5] {
            assert_eq!(
                shell_contains_point(&topo, shell, on_the_base + offset, &t),
                None,
                "within the band at {offset}"
            );
        }
        assert_eq!(
            shell_contains_point(&topo, shell, on_the_base + band * 10.0, &t),
            Some(true),
            "ten times the band is answered"
        );
        assert_eq!(
            shell_contains_point(&topo, shell, on_the_base - band * 10.0, &t),
            Some(false)
        );
        assert_eq!(
            shell_contains_point(&topo, shell, DVec3::new(100.0, 2.5, 0.0), &t),
            Some(false),
            "in the plane of the base, but 97 m off the end of the base itself"
        );
        // ...and the refusal survives where it is load bearing: a point on the
        // base plane and *over* the base is still on the boundary of the solid.
        assert_eq!(
            shell_contains_point(&topo, shell, DVec3::new(2.999, 2.5, 0.0), &t),
            None,
            "inside the trimmed base, band or no band"
        );

        // Rubble is undetermined, never `false`: a defect must not follow from
        // a dead handle or a NaN.
        assert_eq!(
            shell_contains_point(&topo, shell, DVec3::new(f64::NAN, 0.0, 0.0), &t),
            None
        );
        assert_eq!(
            shell_contains_point(
                &topo,
                ShellId::from_entity(EntityId::new(404, 0)),
                DVec3::ZERO,
                &t
            ),
            None
        );
    }

    /// A point in the plane of a cap and in the middle of the through hole is
    /// **outside** the material, and saying so needs the hole excluded from the
    /// trimmed face rather than the outer loop taken as the whole of it.
    ///
    /// The other half of `0.4j`'s projection test, and the only exercise of the
    /// `inners()` branch: read the cap as its outer loop alone and this point is
    /// on the face, refused, and indistinguishable from a real boundary point.
    #[test]
    fn point_in_shell_decides_a_point_inside_a_through_hole() {
        let (topo, solid) = holed_prism();
        let shell = outer_shell(&topo, solid);
        let t = tol();

        // The hole runs 1..3 in x and y; the prism is 4x4x2.
        assert_eq!(
            shell_contains_point(&topo, shell, DVec3::new(2.0, 2.0, 2.0), &t),
            Some(false),
            "in the top cap's plane, but in the hole rather than on the cap"
        );
        assert_eq!(
            shell_contains_point(&topo, shell, DVec3::new(2.0, 2.0, 1.0), &t),
            Some(false),
            "and the same column halfway down is still hole, not material"
        );
        assert_eq!(
            shell_contains_point(&topo, shell, DVec3::new(0.5, 2.0, 2.0), &t),
            None,
            "while the cap's own material at that height is still refused"
        );
    }

    /// The closed form the sum has to reproduce: a closed shell subtends `4*pi`
    /// at any interior point and nothing at all at an exterior one. Checked
    /// directly on the raw sum so a sign convention cannot hide behind the
    /// `abs()` in [`shell_contains_point`].
    #[test]
    fn a_closed_shell_subtends_the_whole_sphere_from_inside() {
        let (topo, solid) = box_solid(2.0, 2.0, 2.0);
        let shell = outer_shell(&topo, solid);
        let faces = topo.shell(shell).expect("live").faces().to_vec();
        let sum = |p: DVec3| -> f64 {
            faces
                .iter()
                .map(|&id| {
                    let face = topo.face(id).expect("live");
                    face.loops()
                        .map(|l| {
                            face.orientation().sign()
                                * fan_solid_angle(&topo.loop_polygon(l).expect("live"), p)
                        })
                        .sum::<f64>()
                })
                .sum()
        };
        assert!((sum(DVec3::splat(1.0)) - 4.0 * PI).abs() < 1e-12, "centre");
        assert!(
            (sum(DVec3::new(0.1, 0.1, 0.1)) - 4.0 * PI).abs() < 1e-9,
            "a corner is still fully enclosed"
        );
        assert!(sum(DVec3::new(9.0, 9.0, 9.0)).abs() < 1e-12, "outside");
    }

    /// A void a metre outside its own solid: every shell is still perfect, so
    /// nothing local can see it, and `solid_volume` still answers 7 — a
    /// plausible number for a body that does not exist, which is worse than a
    /// refusal because a rebuild loop believes it.
    #[test]
    fn a_void_outside_its_solid_is_reported() {
        // The regression guard, first and deliberately: the likely failure of a
        // containment check is a false positive on a legitimate void, and that
        // is the outcome that would make the validator unusable.
        let (topo, solid) = box_with_void();
        assert_valid(&topo, solid);

        let (topo, solid) = box_with_void_shifted(DVec2::new(5.0, 0.0));
        let void = topo.solid(solid).expect("live").voids()[0];
        let defects = validate_solid(&topo, solid, &tol());
        assert_eq!(defects.len(), 1, "{}", report(&defects));
        assert!(
            matches!(defects[0], Defect::ShellNotContained { shell, .. } if shell == void),
            "{}",
            report(&defects)
        );
        assert!(
            (topo.solid_volume(solid).expect("live") - 7.0).abs() < 1e-12,
            "the symptom this row is about"
        );
        assert_eq!(
            defects,
            validate_solid(&topo, solid, &tol()),
            "same defects, same order, across runs"
        );
    }

    /// The building case `0.4j` was filed for: a **full-height shaft** outside
    /// its host. Every corner of the void lies on one of the host's own cap
    /// planes, so a containment test that refuses near a face's *unbounded*
    /// surface refuses all eight probes — and `probe_vertices` reads a refusal
    /// as no evidence, so the solid validated clean.
    ///
    /// Both directions, and the silent one first for the same reason as
    /// [`a_void_outside_its_solid_is_reported`]: the likely failure of a
    /// projection test is a false positive on a shaft that legitimately runs up
    /// against a wall, whose corners sit on that wall's *trimmed* face and must
    /// still be refused.
    #[test]
    fn a_full_height_shaft_is_reported_outside_and_stays_silent_against_a_wall() {
        // Flush with the x = 0 wall, so every corner is on a cap plane and four
        // are on the wall's own face. Legitimate, and it must stay quiet.
        let (topo, solid) = block_with_shaft(Placement::ORIGIN, 2.0, 0.5, DVec2::new(0.0, 0.75));
        assert_valid(&topo, solid);

        // Flush against the *outside* of the far wall: the hard case for a
        // vertex-sampled probe, since four of the eight corners are on that
        // wall's trimmed face and stay refused. The other four are on the cap
        // planes and half a metre off the caps, which is exactly the answer this
        // row bought — one decided vertex is all `probe_vertices` needs.
        let (topo, solid) = block_with_shaft(Placement::ORIGIN, 2.0, 0.5, DVec2::new(2.0, 0.75));
        let defects = validate_solid(&topo, solid, &tol());
        assert!(
            matches!(defects[..], [Defect::ShellNotContained { .. }]),
            "a shaft outside the wall it touches removes no material: {}",
            report(&defects)
        );

        // The same shaft a metre past the block: no material anywhere near it.
        let outside = DVec2::new(3.0, 0.5);
        for at in [
            Placement::ORIGIN,
            Placement::far_corner(DVec3::new(3.5, 2.0, 2.0)),
        ] {
            let (topo, solid) = block_with_shaft(at, 2.0, 0.5, outside);
            let shaft = topo.solid(solid).expect("live").voids()[0];
            let defects = validate_solid(&topo, solid, &tol());
            assert_eq!(defects.len(), 1, "at {at:?}: {}", report(&defects));
            assert!(
                matches!(defects[0], Defect::ShellNotContained { shell, .. } if shell == shaft),
                "at {at:?}: {}",
                report(&defects)
            );
            assert!(
                (topo.solid_volume(solid).expect("live") - 7.5).abs() < 1e-9,
                "the symptom: 8 - 0.5 m3 for a block whose shaft is not in it"
            );
            assert_eq!(
                defects,
                validate_solid(&topo, solid, &tol()),
                "same defects, same order, across runs"
            );
        }
    }

    /// The refusal-limit adversarial case, pinned: a void floating **outside**
    /// its solid whose every probe vertex sits within `join` of *some* face of
    /// the outer shell. The void is a slab of thickness `join`, crossing the
    /// block's mid-plane wall-to-wall, so each of its eight corners is on a cap
    /// plane and within half the slab thickness of the wall face above or below
    /// it. [`shell_contains_point`] refuses at every corner, `probe_vertices`
    /// reads each refusal as no evidence — and a body whose cavity removes no
    /// material validates **clean**.
    ///
    /// known gap: refusal-limit; see validate.rs:84-92.
    ///
    /// This asserts **today's** verdict and nothing more: the day a sampler
    /// strengthening lands — probing beyond the vertices, or a band that follows
    /// the real boundary — this test is the thing that flips, loudly, and the
    /// flip is the review of that change. Until then the known gap is carried
    /// where the next reader looks for it.
    #[test]
    fn a_thin_void_in_the_refusal_band_reports_clean() {
        let t = tol();
        let half = t.join() / 2.0;
        let mut topo = Topology::new();
        let block = add_prism(
            &mut topo,
            &[&rectangle(DVec2::ZERO, DVec2::splat(3.0))],
            0.0,
            3.0,
            1,
            false,
        );
        let void = add_prism(
            &mut topo,
            &[&rectangle(DVec2::ZERO, DVec2::splat(3.0))],
            1.5 - half,
            2.0 * half,
            2,
            true,
        );
        let outer_shell = topo.add_shell(block.faces).expect("live faces");
        let void_shell = topo.add_shell(void.faces).expect("live faces");
        let solid = topo
            .add_solid(outer_shell, vec![void_shell], body())
            .expect("live shells");

        // Every one of the eight probe vertices is inside the band of some
        // face, which is the precondition the clean verdict rests on: refuse
        // at one and the test must say so before claiming the gap.
        for &v in &topo.shell_vertices(void_shell).expect("live") {
            let p = topo.vertex(v).expect("live").point();
            assert_eq!(
                shell_contains_point(&topo, outer_shell, p, &t),
                None,
                "probe vertex {p:?} must be refused for the gap to apply"
            );
        }
        let defects = validate_solid(&topo, solid, &t);
        assert!(
            defects.is_empty(),
            "known gap: refusal-limit; see validate.rs:84-92 — a sampler \
             strengthening is expected to flip this, loudly: {}",
            report(&defects)
        );
    }

    /// Two unit cubes stacked on the plane `z = 1`, as separate shells of one
    /// topology: the face-level non-manifold configuration, and the one Phase
    /// 6's union mass-produces.
    ///
    /// Each cube is swept on its own, so the eight vertices on the shared
    /// plane are two coincident sets of four and nothing is welded — the two
    /// shells are related by *geometry* alone, which is the only relation
    /// [`shells_share_face`] reads. Returns both shells and the two faces that
    /// coincide: the lower cube's end cap and the upper cube's start cap.
    fn stacked_cubes() -> (Topology, ShellId, ShellId, FaceId, FaceId) {
        let mut topo = Topology::new();
        let square = rectangle(DVec2::ZERO, DVec2::ONE);
        let lower = add_prism(&mut topo, &[&square], 0.0, 1.0, 1, false);
        let upper = add_prism(&mut topo, &[&square], 1.0, 1.0, 2, false);
        let (below, above) = (lower.end_cap, upper.start_cap);
        let a = topo.add_shell(lower.faces).expect("live faces");
        let b = topo.add_shell(upper.faces).expect("live faces");
        (topo, a, b, below, above)
    }

    /// The seam's headline case: two solids sharing one face are found, and
    /// the pair comes back in the order the shells were asked about.
    ///
    /// Only the caps can match. Every wall of one cube is coplanar with a wall
    /// of the other — the footprints are identical — so a coincidence test
    /// that stopped at the *surface* would report a wall pair; the trimmed
    /// half is what rules them out, and asserting the exact pair is what says
    /// so.
    #[test]
    fn two_solids_sharing_one_face_are_found_from_either_side() {
        let (topo, a, b, below, above) = stacked_cubes();
        assert_eq!(
            shells_share_face(&topo, a, b, &tol()),
            Some((below, above)),
            "the lower cube's end cap against the upper cube's start cap"
        );
        assert_eq!(
            shells_share_face(&topo, b, a, &tol()),
            Some((above, below)),
            "the same pair, named in the order the shells were given"
        );
    }

    /// The correction this seam exists for, as an assertion: the sampler
    /// refuses **on** the shared face and decides at both offset probes.
    ///
    /// The old rationale here read the first line as the end of the argument —
    /// sidedness is refusal-limited at the face, so the check waits for Phase
    /// 6. The remaining four lines are the whole rebuttal: `PROBE_JOINS` joins
    /// off the face along its normal is outside the band by construction, and
    /// what comes back is an ordinary decided answer, one per side per shell.
    #[test]
    fn the_offset_probe_decides_where_the_on_face_sampler_refuses() {
        let (topo, a, b, ..) = stacked_cubes();
        let t = tol();
        let on_the_face = DVec3::new(0.5, 0.5, 1.0);
        assert_eq!(shell_contains_point(&topo, a, on_the_face, &t), None);
        assert_eq!(shell_contains_point(&topo, b, on_the_face, &t), None);

        let step = DVec3::Z * PROBE_JOINS * t.join();
        for (shell, inside, outside) in [(a, -step, step), (b, step, -step)] {
            assert_eq!(
                shell_contains_point(&topo, shell, on_the_face + inside, &t),
                Some(true),
                "the probe into the material must be decided, not refused"
            );
            assert_eq!(
                shell_contains_point(&topo, shell, on_the_face + outside, &t),
                Some(false),
                "and so must the probe on the other shell's side"
            );
        }
    }

    /// A shaft void flush against the wall of its own solid: two shells with a
    /// pair of coincident faces and material on **one** side, which must not
    /// read as a shared face.
    ///
    /// This is the configuration [`shell_contains_point`]'s refusal band was
    /// widened for in `0.4j`, and the one a sidedness test gets wrong if it
    /// asks only "are these two faces coincident". Both shells bound the same
    /// side of the shaft's cap plane — the block because its material is
    /// above it, the shaft because its cavity is — so the third clause of the
    /// verdict, `a_plus != b_plus`, is what saves it.
    #[test]
    fn a_void_flush_against_its_own_wall_is_not_a_shared_face() {
        let (topo, solid) = block_with_shaft(Placement::ORIGIN, 2.0, 0.5, DVec2::new(0.0, 0.75));
        assert_valid(&topo, solid);
        let outer = outer_shell(&topo, solid);
        let shaft = topo.solid(solid).expect("live").voids()[0];
        assert_eq!(
            shells_share_face(&topo, outer, shaft, &tol()),
            None,
            "a legitimate shaft touching the caps it runs between"
        );
    }

    /// Where the seam is **sound but incomplete**, in one fixture: a partial
    /// overlap is reported when the seed lands in it and missed when it does
    /// not, and it is the same pair of cubes either way.
    ///
    /// This is the precise shape of what Phase 6 is still owed, and it is not
    /// "partial overlaps are deferred". A quarter-metre shift leaves the lower
    /// cap's centroid inside the upper cap, the probes fire there, and the
    /// answer is a **true** report: at that point there really is material on
    /// both sides of the shared plane. A half-metre shift puts the same seed
    /// exactly on the upper cap's boundary edge, where
    /// [`polygon_contains_point`] refuses — the seed misses, and the overlap
    /// beside it goes unreported. So the seam never invents a shared face; it
    /// sees one only through its own seed, and *finding* the overlap by area
    /// is the face-face intersection Phase 6 owns.
    #[test]
    fn a_partial_overlap_is_found_only_where_the_seed_lands_in_it() {
        for (shift, found) in [(0.25, true), (0.5, false)] {
            let mut topo = Topology::new();
            let square = rectangle(DVec2::ZERO, DVec2::ONE);
            let over = rectangle(DVec2::new(shift, 0.0), DVec2::new(1.0 + shift, 1.0));
            let lower = add_prism(&mut topo, &[&square], 0.0, 1.0, 1, false);
            let upper = add_prism(&mut topo, &[&over], 1.0, 1.0, 2, false);
            let (below, above) = (lower.end_cap, upper.start_cap);
            let a = topo.add_shell(lower.faces).expect("live faces");
            let b = topo.add_shell(upper.faces).expect("live faces");

            let expected = found.then_some((below, above));
            assert_eq!(
                shells_share_face(&topo, a, b, &tol()),
                expected,
                "an overlap shifted by {shift} m: the seed is (0.5, 0.5) either way"
            );
        }
    }

    /// Shells with air between them share nothing, which is the cheap half of
    /// the answer and the one a caller runs into most.
    #[test]
    fn shells_that_do_not_touch_share_no_face() {
        let mut topo = Topology::new();
        let square = rectangle(DVec2::ZERO, DVec2::ONE);
        let lower = add_prism(&mut topo, &[&square], 0.0, 1.0, 1, false);
        let clear = add_prism(&mut topo, &[&square], 1.5, 1.0, 2, false);
        let a = topo.add_shell(lower.faces).expect("live faces");
        let c = topo.add_shell(clear.faces).expect("live faces");
        assert_eq!(shells_share_face(&topo, a, c, &tol()), None);
    }

    /// Two voids removing the same material remove it twice. Disjoint ones are
    /// the common case and must stay silent — the fixture differs only in where
    /// the second cavity sits.
    #[test]
    fn overlapping_voids_are_reported_and_disjoint_ones_are_not() {
        let (topo, solid) = box_with_two_voids(DVec3::splat(0.5), DVec3::splat(1.8));
        assert_valid(&topo, solid);
        assert!((topo.solid_volume(solid).expect("live") - 25.0).abs() < 1e-12);

        let (topo, solid) = box_with_two_voids(DVec3::splat(0.5), DVec3::splat(1.2));
        let voids = topo.solid(solid).expect("live").voids().to_vec();
        let defects = validate_solid(&topo, solid, &tol());
        assert_eq!(defects.len(), 1, "{}", report(&defects));
        assert!(
            matches!(
                defects[0],
                Defect::ShellsOverlap { shell, other, .. }
                    if shell == voids[1] && other == voids[0]
            ),
            "{}",
            report(&defects)
        );
        // Both cavities are inside the box, so this is the only thing wrong...
        assert!((topo.solid_volume(solid).expect("live") - 25.0).abs() < 1e-12);
        // ...and the truth is 25.027: the shared 0.3 m cube is removed twice.
        assert_eq!(defects, validate_solid(&topo, solid, &tol()));
    }

    /// The same hole one level down, and the one `0.4b` measured rather than
    /// inferred: a 4x4 profile whose 1x1 hole ring sits 6 m outside it builds,
    /// validates clean today, and reports 30 m3 where its boundary encloses 32.
    #[test]
    fn a_hole_outside_its_boundary_is_reported() {
        // Regression guard again, and this one matters more: `holed_prism` is
        // in the "all Phase 0 solids are valid" test for a reason.
        let (topo, solid) = holed_prism();
        assert_valid(&topo, solid);

        let (topo, solid) = prism(
            &rectangle(DVec2::ZERO, DVec2::splat(4.0)),
            &[&hole(DVec2::splat(6.0), DVec2::splat(7.0))],
            2.0,
        );
        let defects = validate_solid(&topo, solid, &tol());
        assert_eq!(
            defects.len(),
            2,
            "one stray hole on each cap, and nothing else: {}",
            report(&defects)
        );
        assert!(
            defects
                .iter()
                .all(|d| matches!(d, Defect::LoopNotContained { .. })),
            "{}",
            report(&defects)
        );
        assert!(
            (topo.solid_volume(solid).expect("live") - 30.0).abs() < 1e-12,
            "the measured symptom: 30 m3 against a truth of 32"
        );
        assert_eq!(defects, validate_solid(&topo, solid, &tol()));
    }

    /// The corner test's own blind spot, which is `0.4k`: a triangular hole with
    /// **all three corners inside** an L-plan, spanning its reflex notch, so
    /// part of it lies outside the material and no corner says so.
    ///
    /// The coordinates are `0.4g`'s, corner for corner — not this module's
    /// larger [`l_plan`] — because the producer and the validator are meant to
    /// be read against each other, and this is the profile `extrude` refuses as
    /// `CrossingRings`. Measured there on 2026-08-07 and unchanged until this
    /// row: `solid_volume` reports **2.7 m³** against a truth of 3.2 (the hole's
    /// area is 2.3 m², of which 0.5 m² is outside the L), and `validate_solid`
    /// returned **`[]`**.
    ///
    /// Both silent cases are asserted too, and first, because a containment
    /// check's likely failure is a false positive on legitimate geometry: a hole
    /// well inside its boundary, and a hole *within the band* of it. The second
    /// is the convention this module's header states — `Crossing::Indeterminate`
    /// is not a defect here, however it is treated in `kernel/ops` — and a hole
    /// drawn flush against its boundary is what lands there.
    #[test]
    fn a_hole_crossing_its_boundary_is_reported_and_one_in_the_band_is_not() {
        let (topo, solid) = holed_prism();
        assert_valid(&topo, solid);

        // A hole whose left edge runs half a `join` inside the boundary's: too
        // close to decide, so no defect. Condemning it would make geometry a
        // modeller can legitimately draw unrepresentable.
        let inset = tol().join() * 0.5;
        let (topo, solid) = prism(
            &rectangle(DVec2::ZERO, DVec2::splat(4.0)),
            &[&hole(DVec2::new(inset, 1.0), DVec2::new(1.0, 3.0))],
            2.0,
        );
        assert_valid(&topo, solid);

        let l = vec![
            DVec2::new(0.0, 0.0),
            DVec2::new(3.0, 0.0),
            DVec2::new(3.0, 1.0),
            DVec2::new(1.0, 1.0),
            DVec2::new(1.0, 3.0),
            DVec2::new(0.0, 3.0),
        ];
        // `0.4g` drew this triangle anticlockwise; a hole ring winds the other
        // way, and a reversed one would be `LoopWindingReversed` instead.
        let notch = vec![
            DVec2::new(0.5, 2.5),
            DVec2::new(2.5, 0.5),
            DVec2::new(0.2, 0.5),
        ];
        // The premise, asserted rather than assumed: every corner is inside the
        // boundary, so the corner test has nothing to report and the crossing
        // test is the only thing that can see this profile at all.
        for &corner in &notch {
            assert_eq!(
                polygon_contains_point(&l, corner, &tol()),
                Some(true),
                "{corner} is inside the L-plan"
            );
        }

        let (topo, solid) = prism(&l, &[&notch], 1.0);
        assert!(
            (topo.solid_volume(solid).expect("live") - 2.7).abs() < 1e-12,
            "the measured symptom: 2.7 m3 against a truth of 3.2"
        );

        // Far from the origin as well as at it: the flattening is about a corner
        // of the outer loop, so a placement must not move any answer here — and
        // `0.4i` exists because that is exactly the axis fixtures used to miss.
        for at in [
            Placement::ORIGIN,
            Placement::far_corner(DVec3::new(3.0, 3.0, 1.0)),
        ] {
            let (topo, solid) = prism_placed(at, &l, &[&notch], 1.0);
            let defects = validate_solid(&topo, solid, &tol());
            assert_eq!(
                defects.len(),
                2,
                "at {at:?}: one crossing hole on each cap, and nothing else: {}",
                report(&defects)
            );
            for defect in &defects {
                let Defect::LoopsCross {
                    face,
                    boundary,
                    other,
                } = defect
                else {
                    panic!("at {at:?}: {defect} should be a crossing")
                };
                let face = topo.face(*face).expect("live face");
                assert_eq!(*other, face.outer(), "the loop crossed is the boundary");
                assert!(
                    face.inners().contains(boundary),
                    "and the crosser is one of that face's holes"
                );
            }
            assert_eq!(
                defects,
                validate_solid(&topo, solid, &tol()),
                "same defects, same order, across runs"
            );
        }
    }

    /// `0.4l`, and the last 2D case this module's header deferred: two holes of
    /// one face that share area subtract it twice, so the face — and the solid
    /// swept from it — measures less material than it bounds. That is
    /// [`Defect::ShellsOverlap`]'s failure one level down, over the pair
    /// [`Defect::LoopsCross`] was already shaped to name.
    ///
    /// This is the half no corner test can see: a **plus** of two bars, each of
    /// whose four corners lies outside the other bar, asserted below rather than
    /// assumed. Only the edge test `0.4k` imported reaches it.
    ///
    /// The silent case comes first and matters more, because a containment
    /// check's likely failure is a false positive on legitimate geometry, and
    /// two disjoint holes in one face is the most ordinary thing a modeller
    /// draws. Nothing in `test_shapes` built a two-holed face before this row,
    /// so it had never been asked.
    #[test]
    fn two_holes_that_cross_are_reported_and_disjoint_ones_are_not() {
        let square = rectangle(DVec2::ZERO, DVec2::splat(6.0));
        let (topo, solid) = prism(
            &square,
            &[
                &hole(DVec2::splat(1.0), DVec2::splat(2.0)),
                &hole(DVec2::splat(4.0), DVec2::splat(5.0)),
            ],
            1.0,
        );
        assert_valid(&topo, solid);
        assert!(
            (topo.solid_volume(solid).expect("live") - 34.0).abs() < 1e-12,
            "36 m3 less two 1 m2 holes, both of which are real"
        );

        // The plus: a 4x1 bar across a 1x4 one, sharing the 1 m2 square in the
        // middle. Both stay well clear of the boundary, so nothing here is a
        // hole-against-boundary defect wearing a disguise.
        let across = hole(DVec2::new(1.0, 2.0), DVec2::new(5.0, 3.0));
        let up = hole(DVec2::new(2.0, 1.0), DVec2::new(3.0, 5.0));
        for (ring, other) in [(&across, &up), (&up, &across)] {
            for &corner in ring {
                assert_eq!(
                    polygon_contains_point(other, corner, &tol()),
                    Some(false),
                    "{corner} is outside the other hole: no corner test can see this pair"
                );
            }
        }
        assert!(
            rings_cross(&across, &up, &tol()),
            "and their edges do cross, which is the only thing that can"
        );

        // Placed as well as at the origin, for `0.4i`'s reason: the flattening
        // is about a corner of the outer loop, so no answer here may move.
        for at in [
            Placement::ORIGIN,
            Placement::far_corner(DVec3::new(6.0, 6.0, 1.0)),
        ] {
            let (topo, solid) = prism_placed(at, &square, &[&across, &up], 1.0);
            if at == Placement::ORIGIN {
                assert!(
                    (topo.solid_volume(solid).expect("live") - 28.0).abs() < 1e-12,
                    "the symptom: 28 m3 against a truth of 29, the shared square twice"
                );
            }
            let defects = validate_solid(&topo, solid, &tol());
            assert_eq!(
                defects.len(),
                2,
                "at {at:?}: one pair on each cap, and nothing else: {}",
                report(&defects)
            );
            for defect in &defects {
                let Defect::LoopsCross {
                    face,
                    boundary,
                    other,
                } = defect
                else {
                    panic!("at {at:?}: {defect} should name the pair")
                };
                let face = topo.face(*face).expect("live face");
                assert_ne!(boundary, other, "a loop does not overlap itself");
                assert!(
                    face.inners().contains(boundary) && face.inners().contains(other),
                    "both loops named are holes of the face, not its boundary"
                );
            }
            assert_eq!(
                defects,
                validate_solid(&topo, solid, &tol()),
                "same defects, same order, across runs"
            );
        }
    }

    /// The other half of `0.4l`, and the mirror image of the one above: a hole
    /// wholly inside another hole crosses **nothing**, so the edge test is blind
    /// to it and only the corner test answers — the same split
    /// [`check_loop_containment`] already had against the boundary.
    ///
    /// The defect names the *contained* loop as the one in the wrong place and
    /// the loop that swallowed it as `other`, which is
    /// [`Defect::ShellsOverlap`]'s reading of a pair, one level down.
    #[test]
    fn a_hole_swallowed_by_another_hole_is_reported() {
        let square = rectangle(DVec2::ZERO, DVec2::splat(6.0));
        let big = hole(DVec2::splat(1.0), DVec2::splat(5.0));
        let small = hole(DVec2::splat(2.0), DVec2::splat(3.0));
        assert!(
            !rings_cross(&big, &small, &tol()),
            "the premise: nothing crosses, so the edge test cannot see this face"
        );
        for &corner in &small {
            assert_eq!(
                polygon_contains_point(&big, corner, &tol()),
                Some(true),
                "{corner} is inside the larger hole, which is what the corner test reads"
            );
        }

        for at in [
            Placement::ORIGIN,
            Placement::far_corner(DVec3::new(6.0, 6.0, 1.0)),
        ] {
            let (topo, solid) = prism_placed(at, &square, &[&big, &small], 1.0);
            if at == Placement::ORIGIN {
                assert!(
                    (topo.solid_volume(solid).expect("live") - 19.0).abs() < 1e-12,
                    "the symptom: 19 m3 against a truth of 20, the small hole removed twice"
                );
            }
            let defects = validate_solid(&topo, solid, &tol());
            assert_eq!(
                defects.len(),
                2,
                "at {at:?}: one pair on each cap, and nothing else: {}",
                report(&defects)
            );
            for defect in &defects {
                let Defect::LoopsCross {
                    face,
                    boundary,
                    other,
                } = defect
                else {
                    panic!("at {at:?}: {defect} should name the pair")
                };
                let face = topo.face(*face).expect("live face");
                assert_eq!(face.inners().len(), 2, "both holes are on this cap");
                assert_eq!(
                    (*boundary, *other),
                    (face.inners()[1], face.inners()[0]),
                    "the swallowed hole is the one in the wrong place, not the one that swallowed it"
                );
            }
            assert_eq!(
                defects,
                validate_solid(&topo, solid, &tol()),
                "same defects, same order, across runs"
            );
        }
    }

    /// TOOL-305, and the sharpest verdict of the 2026-08-16
    /// mathematical-soundness pass: a hole ring drawn **exactly on** its face's
    /// outer boundary. The face's material region — boundary minus holes — is
    /// empty, and until this row every check here failed open on it, in the
    /// dangerous direction: the corner test refused (a corner *on* the ring is
    /// in `polygon_contains_point`'s band), the crossing test refused
    /// (coincident edges are `Crossing::Indeterminate`, not `Crosses`), and
    /// `validate_solid` returned `[]` over a solid `signed_volume` still priced.
    ///
    /// The counterexample is the panel's own, corner for corner: a [0,10]² cap
    /// carrying a genuine 2 m² hole **and** the coincident ring. The cap's two
    /// hole rings cancel exactly, so the shell measures **-40 m³** — the small
    /// hole's void with no material beneath it — where a truthfully emptied
    /// prism would measure nothing at all. `extrude` already refuses this
    /// profile as input — producer strict, consumer silent, the exact sibling
    /// of the plus-sign and L-plan profiles `0.4g` measured.
    ///
    /// The silent cases come first and matter more, as they do everywhere in
    /// this module: a coincidence check's likely failure is a false positive
    /// on legitimate geometry, so a hole hugging the boundary *inside the
    /// band* and one sharing the boundary's shape at half its scale must both
    /// pass. The band case is the convention the header states; the scaled
    /// case is what the shoelace arm exists for — every corner within `join`
    /// of no boundary edge, and the areas nowhere near equal.
    #[test]
    fn a_hole_coincident_with_its_boundary_is_reported() {
        // Neither legitimate near-shape is a coincidence.
        let boundary = rectangle(DVec2::ZERO, DVec2::splat(10.0));
        let inset = tol().join() * 0.5;
        let flush = hole(DVec2::new(inset, 1.0), DVec2::new(1.0 + inset, 9.0));
        assert!(
            !rings_coincident(&boundary, &flush, &tol()),
            "a hole half a join off the boundary is the band, not a coincidence"
        );
        let scaled = hole(DVec2::splat(1.0), DVec2::splat(5.0));
        assert!(
            !rings_coincident(&boundary, &scaled, &tol()),
            "a hole at half the boundary's scale spans a quarter of its area"
        );

        // The panel's counterexample, asserted against its own premises first:
        // every corner of the coincident ring is refused by the corner test,
        // and no edge of the pair crosses — so nothing but the new check can
        // see this face at all.
        let small = hole(DVec2::splat(4.0), DVec2::splat(6.0));
        let coincident = hole(DVec2::ZERO, DVec2::splat(10.0));
        for &corner in &coincident {
            assert_eq!(
                polygon_contains_point(&boundary, corner, &tol()),
                None,
                "{corner} sits on the boundary ring: refused, not placed"
            );
        }
        assert!(
            !rings_cross(&coincident, &boundary, &tol()),
            "coincident edges are Indeterminate, never Crosses"
        );

        let (topo, solid) = prism(&boundary, &[&small, &coincident], 10.0);
        assert!(
            (topo.solid_volume(solid).expect("live") + 40.0).abs() < 1e-9,
            "the measured symptom: -40 m³, the small hole's void with no cap beneath it"
        );
        let defects = validate_solid(&topo, solid, &tol());
        let named: Vec<&Defect> = defects
            .iter()
            .filter(|d| matches!(d, Defect::FaceBoundsNoMaterial { .. }))
            .collect();
        assert_eq!(
            named.len(),
            2,
            "one per cap, and no other defect doubled up beside it: {}",
            report(&defects)
        );
        for defect in named {
            let Defect::FaceBoundsNoMaterial { face, boundary } = defect else {
                unreachable!("filtered")
            };
            let face = topo.face(*face).expect("live face");
            assert_eq!(
                *boundary,
                face.inners()[1],
                "the loop named is the coincident hole, not the genuine one"
            );
        }
        assert_eq!(
            defects,
            validate_solid(&topo, solid, &tol()),
            "same defects, same order, across runs"
        );
    }

    /// The symmetric bow tie: two lobes of equal and opposite signed area.
    ///
    /// As a hole it removes **nothing** — the cap's signed area is unchanged —
    /// and the winding check reads exactly zero and steps aside, which is why
    /// nothing at all reported this before `0.4m`.
    fn bow_tie() -> Vec<DVec2> {
        vec![
            DVec2::new(1.0, 1.0),
            DVec2::new(1.0, 4.0),
            DVec2::new(4.0, 1.0),
            DVec2::new(4.0, 4.0),
        ]
    }

    /// The lopsided bow tie, and the worse of the two: its lobes do not cancel,
    /// so the number that comes out is *plausible*. Wound clockwise on balance
    /// (signed area -2 m²), which is a hole's winding — so it does not trip the
    /// winding check either.
    fn lopsided_bow_tie() -> Vec<DVec2> {
        vec![
            DVec2::new(5.0, 5.0),
            DVec2::new(5.0, 1.0),
            DVec2::new(1.0, 4.0),
            DVec2::new(1.0, 1.0),
        ]
    }

    /// `0.4m`, and the last 2D case this module's header deferred: a hole that
    /// crosses **itself**. Both fixtures were measured on 2026-08-08 and both
    /// were silent — `validate_solid` returned `[]` for each.
    ///
    /// The pair is deliberate. The symmetric tie removes *nothing at all*, so
    /// the 6x6x1 prism reports its full 36 m³; the lopsided one reports 34 m³
    /// where the union of its lobes — 50/7 m² — leaves 28.86. The second is the
    /// dangerous one, because 34 is a number a modeller will believe.
    ///
    /// The silent cases come first and matter more, as they do in the two tests
    /// above: a self-crossing check's likely failure is a false positive on
    /// legitimate geometry, and a **concave** hole is the ordinary shape that
    /// would trip a check whose adjacency skip was wrong.
    #[test]
    fn a_hole_that_crosses_itself_is_reported() {
        let square = rectangle(DVec2::ZERO, DVec2::splat(6.0));

        // An L-shaped hole: concave, six corners, and no two of its edges cross.
        // Reversed because a hole winds clockwise.
        let mut ell: Vec<DVec2> = l_plan().iter().map(|p| *p * 0.5 + DVec2::ONE).collect();
        ell.reverse();
        assert!(
            !ring_self_crosses(&ell, &tol()),
            "a concave ring is not a crossing one"
        );
        let (topo, solid) = prism(&square, &[&ell], 1.0);
        assert_valid(&topo, solid);

        // The premise for both ties, asserted rather than assumed: every corner
        // is inside the boundary and no edge of either reaches it, so nothing
        // `0.4c`, `0.4k` or `0.4l` built can see these faces at all.
        for tie in [bow_tie(), lopsided_bow_tie()] {
            for &corner in &tie {
                assert_eq!(
                    polygon_contains_point(&square, corner, &tol()),
                    Some(true),
                    "{corner} is inside the boundary"
                );
            }
            assert!(
                !rings_cross(&tie, &square, &tol()),
                "and clear of its edges"
            );
        }

        // The symmetric tie at the origin only: its signed area is exactly zero
        // there, where at a far placement it is float noise about zero, and the
        // *winding* verdict on a ring like that is not a stable thing to assert.
        let (topo, solid) = prism(&square, &[&bow_tie()], 1.0);
        assert!(
            (topo.solid_volume(solid).expect("live") - 36.0).abs() < 1e-12,
            "the measured symptom: the full 36 m3, the hole removing nothing"
        );
        let defects = validate_solid(&topo, solid, &tol());
        assert_eq!(
            defects.len(),
            2,
            "one self-crossing hole on each cap, and nothing else: {}",
            report(&defects)
        );

        // The lopsided one, placed as well as at the origin, for `0.4i`'s
        // reason: the flattening is about a corner of the outer loop, so no
        // answer here may move.
        for at in [
            Placement::ORIGIN,
            Placement::far_corner(DVec3::new(6.0, 6.0, 1.0)),
        ] {
            let (topo, solid) = prism_placed(at, &square, &[&lopsided_bow_tie()], 1.0);
            if at == Placement::ORIGIN {
                assert!(
                    (topo.solid_volume(solid).expect("live") - 34.0).abs() < 1e-12,
                    "the symptom that looks plausible: 34 m3 against a truth of 28.86"
                );
            }
            let defects = validate_solid(&topo, solid, &tol());
            assert_eq!(
                defects.len(),
                2,
                "at {at:?}: one self-crossing hole on each cap, and nothing else: {}",
                report(&defects)
            );
            for defect in &defects {
                let Defect::LoopSelfCrosses { face, boundary } = defect else {
                    panic!("at {at:?}: {defect} should name the loop that crosses itself")
                };
                let face = topo.face(*face).expect("live face");
                assert!(
                    face.inners().contains(boundary),
                    "the loop named is the hole, not the boundary it sits inside"
                );
            }
            assert_eq!(
                defects,
                validate_solid(&topo, solid, &tol()),
                "same defects, same order, across runs"
            );
        }
    }

    /// The other half of `0.4m`: the same bow tie as a face's **outer** loop.
    ///
    /// Unlike the hole above, this one was not silent — it was *misdiagnosed*,
    /// by the two checks that read a signed area, and the exact lists below are
    /// what changes. Both were measured on 2026-08-08:
    ///
    /// - the **symmetric** tie encloses nothing, so the shell was reported as
    ///   inside out (`InvertedShell`, volume 0.0) and nothing named the ring.
    ///   It no longer is, and that is [`validate_solid`]'s own older rule, not a
    ///   new one: the volume of a shell carrying any defect is not a number
    ///   worth reporting on, so the cause *replaces* the symptom.
    /// - the **lopsided** tie is wound clockwise by its larger lobe, so both
    ///   caps are reported as wound the wrong way for a boundary. That is a
    ///   *face* defect, it is not suppressed, and it is not wrong either — the
    ///   ring really does wind the wrong way. It now arrives beside the cause.
    #[test]
    fn an_outer_loop_that_crosses_itself_is_reported() {
        // The symmetric tie: the cause, twice, and nothing else. An
        // `InvertedShell` here would mean the shell's volume was still being
        // read off a face known to be broken.
        let (topo, solid) = prism(&bow_tie(), &[], 1.0);
        assert_eq!(
            topo.solid_volume(solid),
            Some(0.0),
            "the lobes cancel exactly, which is what used to be reported"
        );
        let defects = validate_solid(&topo, solid, &tol());
        assert!(
            defects.len() == 2
                && defects
                    .iter()
                    .all(|d| matches!(d, Defect::LoopSelfCrosses { .. })),
            "the cause on each cap, and no verdict about a volume: {}",
            report(&defects)
        );

        // The lopsided tie: the winding defect survives, one per cap, and the
        // cause arrives beside it.
        let (topo, solid) = prism(&lopsided_bow_tie(), &[], 1.0);
        let defects = validate_solid(&topo, solid, &tol());
        assert_eq!(
            defects.len(),
            4,
            "a winding and a crossing on each cap: {}",
            report(&defects)
        );
        assert_eq!(
            defects
                .iter()
                .filter(|d| matches!(d, Defect::LoopWindingReversed { outer: true, .. }))
                .count(),
            2,
            "{}",
            report(&defects)
        );

        // Whichever tie, the loop named is the face's own boundary.
        for tie in [bow_tie(), lopsided_bow_tie()] {
            let (topo, solid) = prism(&tie, &[], 1.0);
            let defects = validate_solid(&topo, solid, &tol());
            let crossing: Vec<&Defect> = defects
                .iter()
                .filter(|d| matches!(d, Defect::LoopSelfCrosses { .. }))
                .collect();
            assert_eq!(crossing.len(), 2, "one per cap: {}", report(&defects));
            for defect in crossing {
                let Defect::LoopSelfCrosses { face, boundary } = defect else {
                    unreachable!("filtered")
                };
                assert_eq!(
                    *boundary,
                    topo.face(*face).expect("live face").outer(),
                    "the loop named is the face's boundary"
                );
            }
            assert_eq!(
                defects,
                validate_solid(&topo, solid, &tol()),
                "same defects, same order, across runs"
            );
        }
    }

    /// The adjacency rule, and the fail-open band — the two ways this check
    /// could be wrong in the direction that condemns geometry a modeller may
    /// legitimately draw.
    ///
    /// Every ring shares a corner between each adjacent pair of its own edges,
    /// which is what a ring *is*. And a ring that comes back to **touch** itself
    /// without passing through lands in [`Crossing::Indeterminate`], which this
    /// module drops — the header's convention, and not `kernel/ops`'s.
    #[test]
    fn a_ring_that_only_touches_itself_is_not_condemned() {
        // Nothing Phase 0 builds crosses itself: a triangle (every pair of whose
        // edges is adjacent), a square, and the concave L-plan the gate rebuilds.
        for ring in [
            vec![DVec2::ZERO, DVec2::X, DVec2::Y],
            rectangle(DVec2::ZERO, DVec2::splat(4.0)),
            l_plan(),
        ] {
            assert!(
                !ring_self_crosses(&ring, &tol()),
                "{ring:?} is a simple ring"
            );
        }

        // Why those pass is worth pinning separately, because it is not the
        // adjacency skip: two edges sharing a corner can never be answered
        // `Crosses` in the first place — the shared endpoint lies on both
        // carriers, and the straddle test wants `join` of clearance on each
        // side. Measured 2026-08-08, deleting the skip changes no answer here.
        // It is kept as a stated rule rather than a lucky one; see
        // [`ring_self_crosses`], and `kernel/ops/extrude.rs`, where the same
        // band is a refusal and the same skip is load-bearing.
        let corner = DVec2::new(4.0, 0.0);
        assert!(
            matches!(
                edges_cross(
                    FlatEdge::Segment(Line2::new(DVec2::ZERO, corner)),
                    FlatEdge::Segment(Line2::new(corner, DVec2::new(4.0, 4.0))),
                    &tol()
                ),
                Crossing::Indeterminate { distance } if distance == 0.0
            ),
            "two edges of a ring meeting at a corner are undecidable, never crossing"
        );

        // A comb with one tooth, stopping half a `join` short of the edge below
        // it: within the band, so undecidable, so not a defect here. The gap is
        // between an edge's *end* and another edge's interior, not between two
        // vertices — two corners that close would be `CoincidentVertices`, which
        // is a different fault with its own diagnosis.
        let short = tol().join() * 0.5;
        let tooth = |gap: f64| {
            vec![
                DVec2::new(1.0, 1.0),
                DVec2::new(5.0, 1.0),
                DVec2::new(5.0, 5.0),
                DVec2::new(3.0, 5.0),
                DVec2::new(3.0, 1.0 + gap),
                DVec2::new(2.0, 5.0),
                DVec2::new(1.0, 5.0),
            ]
        };
        assert!(
            !ring_self_crosses(&tooth(short), &tol()),
            "a tooth stopping {short} m short of the edge below is undecidable, not crossing"
        );
        assert!(
            ring_self_crosses(&tooth(-tol().join() * 10.0), &tol()),
            "and the same tooth pushed ten bands through it does cross"
        );

        // Where the two ties sit, for completeness: the predicate itself, before
        // any topology is built around it.
        assert!(ring_self_crosses(&bow_tie(), &tol()));
        assert!(ring_self_crosses(&lopsided_bow_tie(), &tol()));
    }

    // -- F9a: the heightfield carrier ----------------------------------------

    /// A solid whose top face is a heightfield: a 2×2-cell pyramid grid (only
    /// the centre sample raised, to 1.0) over the unit square, walls and a
    /// flat base closing it at `z = -1`.
    ///
    /// The shape is deliberately *flat-topped*: the pyramid lifts no boundary
    /// corner, so every boundary edge is horizontal and lies on the surface
    /// exactly — a slanted chord would cut the bilinear interpolant's sag,
    /// which is a real property of the carrier and no shape for a validation
    /// fixture (measuring that deviation is what the off-surface defect is
    /// for). The interior lift is what keeps the fixture honest: the top face
    /// is genuinely the curved grid, its tessellation genuinely triangulates
    /// four slopes, and its volume genuinely exceeds the flat box's.
    ///
    /// Built by hand, not through `extrude`, because no op builds this shape
    /// yet — F9a is the carrier, and the op that reaches it is a follow-up.
    /// The construction is the contract the brief states: straight `Line3`
    /// boundary edges hugging the surface, and a recorded pcurve per use on
    /// the heightfield face — the corner's own `(x, y)` — which is what makes
    /// the winding and containment questions exact.
    ///
    /// Vertex layout (the letters are used in the comments below): `A`–`D` the
    /// grid corners anticlockwise from the origin (all at z = 0 — the lift is
    /// the interior sample), `E`–`H` the same (x, y) at z = -1.
    ///
    /// ```text
    /// D ---- C        H ---- G
    /// |      |        |      |
    /// A ---- B        E ---- F
    /// ```
    fn heightfield_topped_solid() -> (Topology, SolidId) {
        let t = tol();
        let name = |role: NameRole| PersistentName::new(FeatureId::new(1), role);
        let wall = |j: usize| FaceRole::Sweep {
            profile_edge: j as u32,
        };
        let top = FaceRole::Cap(CapEnd::End);
        let base = FaceRole::Cap(CapEnd::Start);

        let grid = crate::kernel::topo::Heightfield::new(
            DVec3::ZERO,
            0.5,
            0.5,
            3,
            3,
            // Only the centre sample is lifted: a four-sided pyramid of height
            // 1 over the square, zero on every boundary corner.
            vec![0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0],
        )
        .expect("a 3x3 pyramid");
        // A, B, C, D anticlockwise from the origin, all at z = 0.
        let corner = |j: usize| {
            let (x, y) = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)][j];
            DVec3::new(x, y, 0.0)
        };
        let ground = |j: usize| DVec3::new(corner(j).x, corner(j).y, -1.0);

        let mut topo = Topology::new();
        let top_v: Vec<VertexId> = (0..4)
            .map(|j| {
                let role =
                    NameRole::vertex(wall((j + 3) % 4), wall(j), top).expect("distinct faces");
                topo.add_vertex(corner(j), name(role))
            })
            .collect();
        let base_v: Vec<VertexId> = (0..4)
            .map(|j| {
                let role =
                    NameRole::vertex(wall((j + 3) % 4), wall(j), base).expect("distinct faces");
                topo.add_vertex(ground(j), name(role))
            })
            .collect();

        let straight = |topo: &Topology, a: VertexId, b: VertexId| {
            Curve::Line(Line3::new(
                topo.vertex(a).expect("just inserted").point(),
                topo.vertex(b).expect("just inserted").point(),
            ))
        };

        // Top edges t_j = wall j ∩ top, A→B, B→C, C→D, D→A; base edges
        // b_j = wall j ∩ base, E→F, F→G, G→H, H→E; verticals s_j =
        // wall (j-1) ∩ wall j, A→E, B→F, C→G, D→H.
        let mut top_e = Vec::with_capacity(4);
        let mut base_e = Vec::with_capacity(4);
        let mut side_e = Vec::with_capacity(4);
        for j in 0..4 {
            let next = (j + 1) % 4;
            let role = NameRole::edge(wall(j), top).expect("distinct faces");
            let curve = straight(&topo, top_v[j], top_v[next]);
            top_e.push(
                topo.add_edge(top_v[j], top_v[next], curve, name(role))
                    .expect("live vertices"),
            );
            let role = NameRole::edge(wall(j), base).expect("distinct faces");
            let curve = straight(&topo, base_v[j], base_v[next]);
            base_e.push(
                topo.add_edge(base_v[j], base_v[next], curve, name(role))
                    .expect("live vertices"),
            );
            let role = NameRole::edge(wall((j + 3) % 4), wall(j)).expect("distinct faces");
            let curve = straight(&topo, top_v[j], base_v[j]);
            side_e.push(
                topo.add_edge(top_v[j], base_v[j], curve, name(role))
                    .expect("live vertices"),
            );
        }

        // The heightfield face: outer loop anticlockwise about its up normal —
        // t_0, t_1, t_2, t_3 forward — every use carrying the edge's own
        // `(x, y)` as its pcurve, stored in the direction this loop walks it.
        // The pcurve check walks it by the use's sense, so one record serves;
        // `flatten_face_loops` and `check_loop_winding` read its start point
        // by the same sense, which is what makes their rings exact.
        let pcurve = |topo: &Topology, edge: EdgeId, sense: Orientation| {
            let (a, b) = topo.edge(edge).expect("live").vertices(sense);
            let pa = topo.vertex(a).expect("live").point();
            let pb = topo.vertex(b).expect("live").point();
            PCurve::Line(Line2::new(pa.truncate(), pb.truncate()))
        };
        let top_loop = topo
            .add_loop(
                (0..4)
                    .map(|j| {
                        EdgeUse::with_pcurve(
                            top_e[j],
                            Orientation::Forward,
                            pcurve(&topo, top_e[j], Orientation::Forward),
                        )
                    })
                    .collect(),
            )
            .expect("live edges");
        let top_face = topo
            .add_face(
                Surface::Heightfield(grid),
                Orientation::Forward,
                top_loop,
                vec![],
                name(NameRole::Face(top)),
            )
            .expect("live loop");

        // The base: the same square at z = -1, outward normal down — `add_prism`'s
        // own convention: both caps' surfaces face +Z, the start cap is the
        // reversed one, and its loops still wind anticlockwise about the
        // *surface* normal (E→F→G→H, the base edges forward).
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
                    Plane::new(DVec3::new(0.0, 0.0, -1.0), DVec3::X, DVec3::Y, &t)
                        .expect("valid plane"),
                ),
                Orientation::Reversed,
                base_loop,
                vec![],
                name(NameRole::Face(base)),
            )
            .expect("live loop");

        // Walls, `add_prism`'s convention read with this fixture's edges
        // (its "bottom" is my base, its "up" runs base→top here): wall j is
        // walked b_j forward, up the far vertical s_{j+1} reversed (it is
        // stored top→base), t_j reversed, and down s_j forward — each use
        // starting where the last ended, opposite the caps on both shared
        // edges, and anticlockwise about `along × up`, the outward normal.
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
            let along = corner(next).truncate() - corner(j).truncate();
            let plane = Plane::new(ground(j), along.extend(0.0), DVec3::Z, &t)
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
        let solid = topo.add_solid(shell, vec![], body()).expect("live shell");
        (topo, solid)
    }

    /// **The row's "done looks like":** a solid with a heightfield top face
    /// reports no defects at all. Every check runs against the new carrier —
    /// winding through the pcurve ring, edge-on-surface against the bilinear
    /// interpolant, names against the adjacency — and passes as built.
    #[test]
    fn a_heightfield_topped_solid_validates_clean() {
        let (topo, solid) = heightfield_topped_solid();
        assert_valid(&topo, solid);
    }

    /// The winding check's pcurve form is load-bearing, not decorative: walk
    /// the heightfield loop the other way and the defect fires — which it
    /// could not do through the 3D vector-area fallback, whose answer here
    /// would be a tangent approximation with no exact standing.
    #[test]
    fn a_reversed_heightfield_loop_is_caught_through_its_pcurves() {
        let (mut topo, solid) = heightfield_topped_solid();
        let face_id = topo
            .solid(solid)
            .expect("live")
            .shells()
            .next()
            .and_then(|shell| topo.shell(shell))
            .expect("live")
            .faces()[0];
        let face = topo.face(face_id).expect("live");
        let surface = face.surface().clone();
        let outer = face.outer();
        let name = face.name();
        let reversed: Vec<EdgeUse> = topo
            .edge_loop(outer)
            .expect("live")
            .uses()
            .iter()
            .rev()
            .map(|edge_use| {
                let flipped = edge_use.orientation().reversed();
                let (a, b) = topo.edge(edge_use.edge()).expect("live").vertices(flipped);
                let pa = topo.vertex(a).expect("live").point();
                let pb = topo.vertex(b).expect("live").point();
                EdgeUse::with_pcurve(
                    edge_use.edge(),
                    flipped,
                    PCurve::Line(Line2::new(pa.truncate(), pb.truncate())),
                )
            })
            .collect();
        let loop_id = topo.add_loop(reversed).expect("live edges");
        let wrong = topo
            .add_face(surface, Orientation::Forward, loop_id, vec![], name)
            .expect("live loop");
        let original_faces: Vec<FaceId> = topo
            .solid(solid)
            .expect("live")
            .shells()
            .next()
            .and_then(|s| topo.shell(s))
            .expect("live")
            .faces()
            .to_vec();
        let swapped: Vec<FaceId> = original_faces
            .iter()
            .map(|&f| if f == face_id { wrong } else { f })
            .collect();
        let shell = topo.add_shell(swapped).expect("live faces");
        let solid = topo.add_solid(shell, vec![], body()).expect("live shell");

        let defects = validate_solid(&topo, solid, &tol());
        assert!(
            defects.iter().any(|d| matches!(
                d,
                Defect::LoopWindingReversed { face, outer: true, .. } if *face == wrong
            )),
            "the reversed heightfield loop must be caught: {}",
            report(&defects)
        );
    }

    /// The pcurve is the heightfield face's contract, not its option: a use
    /// without one is reported by name, because without the recorded ring the
    /// winding and containment checks have only the tangent-plane fallback —
    /// an approximation on the one carrier that can answer exactly.
    #[test]
    fn a_heightfield_face_without_a_pcurve_is_reported() {
        let (mut topo, solid) = heightfield_topped_solid();
        let face_id = topo
            .solid(solid)
            .expect("live")
            .shells()
            .next()
            .and_then(|shell| topo.shell(shell))
            .expect("live")
            .faces()[0];
        let outer = topo.face(face_id).expect("live").outer();
        let stripped: Vec<EdgeUse> = topo
            .edge_loop(outer)
            .expect("live")
            .uses()
            .iter()
            .enumerate()
            .map(|(k, edge_use)| {
                if k == 0 {
                    EdgeUse::new(edge_use.edge(), edge_use.orientation())
                } else {
                    edge_use.clone()
                }
            })
            .collect();
        let loop_id = topo.add_loop(stripped).expect("live edges");
        let face = topo.face(face_id).expect("live");
        let wrong = topo
            .add_face(
                face.surface().clone(),
                Orientation::Forward,
                loop_id,
                vec![],
                face.name(),
            )
            .expect("live loop");
        let original_faces: Vec<FaceId> = topo
            .solid(solid)
            .expect("live")
            .shells()
            .next()
            .and_then(|s| topo.shell(s))
            .expect("live")
            .faces()
            .to_vec();
        let swapped: Vec<FaceId> = original_faces
            .iter()
            .map(|&f| if f == face_id { wrong } else { f })
            .collect();
        let shell = topo.add_shell(swapped).expect("live faces");
        let solid = topo.add_solid(shell, vec![], body()).expect("live shell");

        let defects = validate_solid(&topo, solid, &tol());
        assert!(
            defects.iter().any(|d| matches!(
                d,
                Defect::MissingPCurve { face, .. } if *face == wrong
            )),
            "the missing pcurve must be named: {}",
            report(&defects)
        );
    }

    /// The cliff shell the two known-gap pins below share: a flat
    /// heightfield cell over `x ∈ [0, 0.5]` beside a 10:1 ramp cell over
    /// `x ∈ [0.5, 1]`, meeting at a fold of `φ = atan(10) ≈ 84.3°` along
    /// `x = 0.5` — TOOL-312's measured counterexample as a shell the
    /// containment walk can be asked about. It is two faces and the fold
    /// edge, nothing else: the questions these tests ask are face-band
    /// questions, and a full solid's other faces would only stand between
    /// the probe and the gap being pinned.
    fn cliff_shell() -> (Topology, ShellId) {
        let name = |role: NameRole| PersistentName::new(FeatureId::new(1), role);
        let flat = FaceRole::Cap(CapEnd::End);
        let ramp = FaceRole::Boolean { operand_face: 1 };

        // A(0,0,0) B(.5,0,0) C(1,0,1) D(0,1,0) E(.5,1,0) F(1,1,1).
        let p = [
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(0.5, 0.0, 0.0),
            DVec3::new(1.0, 0.0, 1.0),
            DVec3::new(0.0, 1.0, 0.0),
            DVec3::new(0.5, 1.0, 0.0),
            DVec3::new(1.0, 1.0, 1.0),
        ];
        let (a, b, c, d, e, f) = (0, 1, 2, 3, 4, 5);
        let mut topo = Topology::new();
        let vertex = |topo: &mut Topology, q: DVec3, roles: [FaceRole; 3]| {
            let role = NameRole::vertex(roles[0], roles[1], roles[2]).expect("distinct faces");
            topo.add_vertex(q, name(role))
        };
        // A bare top has two faces meeting at most vertices; the third role
        // stands in for the wall a closed solid would carry there, distinct
        // per vertex and per side so every name is honest about its own
        // adjacency.
        let wall = |j: u32| FaceRole::Boolean {
            operand_face: j + 2,
        };
        let v: Vec<VertexId> = [
            vertex(&mut topo, p[a], [wall(0), wall(4), flat]),
            vertex(&mut topo, p[b], [wall(0), flat, ramp]),
            vertex(&mut topo, p[c], [wall(1), wall(5), ramp]),
            vertex(&mut topo, p[d], [wall(2), wall(4), flat]),
            vertex(&mut topo, p[e], [wall(2), flat, ramp]),
            vertex(&mut topo, p[f], [wall(3), wall(5), ramp]),
        ]
        .to_vec();

        // Boundary edges carry the wall roles the vertices above name; only
        // the fold names the two faces that actually meet.
        let straight = |topo: &Topology, x: VertexId, y: VertexId| {
            Curve::Line(Line3::new(
                topo.vertex(x).expect("live").point(),
                topo.vertex(y).expect("live").point(),
            ))
        };
        let edge = |topo: &mut Topology, x: usize, y: usize, roles: [FaceRole; 2]| {
            let role = NameRole::edge(roles[0], roles[1]).expect("distinct faces");
            let curve = straight(topo, v[x], v[y]);
            topo.add_edge(v[x], v[y], curve, name(role))
                .expect("live vertices")
        };
        let es0 = edge(&mut topo, a, b, [wall(0), flat]);
        let es1 = edge(&mut topo, b, c, [wall(1), ramp]);
        let en0 = edge(&mut topo, d, e, [wall(2), flat]);
        let en1 = edge(&mut topo, e, f, [wall(3), ramp]);
        let fold = edge(&mut topo, b, e, [flat, ramp]);
        let ew = edge(&mut topo, a, d, [wall(4), flat]);
        let ee = edge(&mut topo, c, f, [wall(5), ramp]);

        let pcurve = |topo: &Topology, x: EdgeId, sense: Orientation| {
            let (p, q) = topo.edge(x).expect("live").vertices(sense);
            let pa = topo.vertex(p).expect("live").point();
            let pb = topo.vertex(q).expect("live").point();
            PCurve::Line(Line2::new(pa.truncate(), pb.truncate()))
        };

        // Each half is a 2x2 grid over its own extent; both loops wind
        // anticlockwise about +Z, so the fold is walked opposite ways.
        let flat_grid = crate::kernel::topo::Heightfield::new(
            DVec3::ZERO,
            0.5,
            1.0,
            2,
            2,
            vec![0.0, 0.0, 0.0, 0.0],
        )
        .expect("a flat cell");
        let ramp_grid = crate::kernel::topo::Heightfield::new(
            DVec3::new(0.5, 0.0, 0.0),
            0.5,
            1.0,
            2,
            2,
            vec![0.0, 1.0, 0.0, 1.0],
        )
        .expect("a ramp cell");
        let flat_loop = topo
            .add_loop(vec![
                EdgeUse::with_pcurve(
                    es0,
                    Orientation::Forward,
                    pcurve(&topo, es0, Orientation::Forward),
                ),
                EdgeUse::with_pcurve(
                    fold,
                    Orientation::Forward,
                    pcurve(&topo, fold, Orientation::Forward),
                ),
                EdgeUse::with_pcurve(
                    en0,
                    Orientation::Reversed,
                    pcurve(&topo, en0, Orientation::Reversed),
                ),
                EdgeUse::with_pcurve(
                    ew,
                    Orientation::Reversed,
                    pcurve(&topo, ew, Orientation::Reversed),
                ),
            ])
            .expect("live edges");
        let flat_face = topo
            .add_face(
                Surface::Heightfield(flat_grid),
                Orientation::Forward,
                flat_loop,
                vec![],
                name(NameRole::Face(flat)),
            )
            .expect("live loop");
        let ramp_loop = topo
            .add_loop(vec![
                EdgeUse::with_pcurve(
                    es1,
                    Orientation::Forward,
                    pcurve(&topo, es1, Orientation::Forward),
                ),
                EdgeUse::with_pcurve(
                    ee,
                    Orientation::Forward,
                    pcurve(&topo, ee, Orientation::Forward),
                ),
                EdgeUse::with_pcurve(
                    en1,
                    Orientation::Reversed,
                    pcurve(&topo, en1, Orientation::Reversed),
                ),
                EdgeUse::with_pcurve(
                    fold,
                    Orientation::Reversed,
                    pcurve(&topo, fold, Orientation::Reversed),
                ),
            ])
            .expect("live edges");
        let ramp_face = topo
            .add_face(
                Surface::Heightfield(ramp_grid),
                Orientation::Forward,
                ramp_loop,
                vec![],
                name(NameRole::Face(ramp)),
            )
            .expect("live loop");

        let shell = topo
            .add_shell(vec![flat_face, ramp_face])
            .expect("live faces");
        (topo, shell)
    }

    /// **Known gap, pinned, not fixed** (TOOL-321): a probe displaced
    /// laterally past a fold is measured against the *seeded* cell's local
    /// foot — never the global nearest — so the distance the face-band check
    /// reads is the seeded cell's own, `Some`, never a far cell's and never
    /// a refusal the true surface would have given. The band is local to the
    /// seed (`carrier.rs`'s `distance_to_point` contract, and
    /// `face_covers_point`'s doc above).
    ///
    /// The geometry is TOOL-312's measured counterexample, asked the way
    /// `shell_contains_point` asks it: the probe stands 8 joins above the
    /// flat cell, 1e-7 m short of the fold, so the flat face's own answer is
    /// 8 joins — outside the band by the band's arithmetic — while the
    /// ramp's true surface is 0.8 joins from it (exhibited, not derived: the
    /// ramp point `d/10` past the fold has risen exactly `d`). The queries
    /// below are the exact calls `shell_contains_point` makes against this
    /// shell, per face, so the pin is on the walk's own inputs rather than
    /// on a reading of its winding sum.
    ///
    /// This is a defect nothing reaches yet — no producer places a probe
    /// within a join of a cliff edge — so it is pinned as today's contract,
    /// loudly: the day a global-nearest variant lands (the extension
    /// `carrier.rs` reserves), the ramp stops refusing laterally and answers
    /// its true 0.8 joins, THIS test flips, and flipping it is the
    /// deliberate act that variant must take.
    #[test]
    fn a_cross_fold_probe_is_answered_against_the_seeded_cell_never_refused() {
        let (topo, shell) = cliff_shell();
        let t = tol();
        let d = PROBE_JOINS * t.join();

        // The same configuration carrier.rs's
        // `a_normal_offset_clears_the_measured_band_and_not_always_the_surface`
        // measures, read through the two faces the containment walk visits.
        let probe = DVec3::new(0.5 - 1e-7, 0.25, d);
        let faces = topo.shell(shell).expect("live").faces().to_vec();
        let [flat_id, ramp_id] = faces[..] else {
            panic!("the cliff shell is exactly its two top faces")
        };
        let (flat, ramp) = (
            topo.face(flat_id).expect("live").surface(),
            topo.face(ramp_id).expect("live").surface(),
        );

        // The seeded cell is the probe's own lateral cell — the flat one —
        // and it answers its own perpendicular foot: 8 joins, Some, never
        // refused. `shell_contains_point` skips the face and decides.
        let flat_distance = flat
            .distance_to_point(probe, &t)
            .expect("a finite probe over a live grid");
        assert!(
            (flat_distance - d).abs() < 1e-12,
            "the flat cell answers {flat_distance}, its own perpendicular distance"
        );

        // The ramp is asked the same lateral position, which is not its
        // cell: the seeded-cell contract answers `None` rather than measure
        // a foot outside its grid — a LATERAL refusal, not the band's, and
        // it decides nothing (carrier.rs: outside the grid the nearest
        // *surface* point is undetermined). So the ramp's true nearest
        // point, 0.8 joins away, never reaches the walk: not measured, and
        // not refused on either.
        assert_eq!(
            ramp.distance_to_point(probe, &t),
            None,
            "the ramp is seeded out of its grid and refuses laterally"
        );

        // Exhibited, not derived: the ramp cell has risen exactly d at d/10
        // past the fold, 0.8 joins from the probe — inside the band the
        // flat face's answer escaped and the ramp's lateral refusal hid.
        let ramp_point = DVec3::new(0.5 + d / 10.0, 0.25, d);
        let real = (probe - ramp_point).length();
        assert!(
            real < t.join(),
            "the true surface is {real} away — inside the band the answers above ignored"
        );
    }

    // ---- open shell roots (`TOOL-421`) ----

    /// A rectangle sheet face on the XY plane over fresh entities, its loop
    /// anticlockwise about +Z. Vertices and edges are named `name` (their
    /// name checks are exempt on an open root); the face itself carries a
    /// proper `Face` role under `name`'s feature, because `check_face`'s
    /// role check holds open and closed alike.
    fn sheet_face(
        topo: &mut Topology,
        low: DVec2,
        high: DVec2,
        orientation: Orientation,
        name: PersistentName,
    ) -> FaceId {
        let corners = [
            DVec3::new(low.x, low.y, 0.0),
            DVec3::new(high.x, low.y, 0.0),
            DVec3::new(high.x, high.y, 0.0),
            DVec3::new(low.x, high.y, 0.0),
        ];
        let vertices: Vec<_> = corners.iter().map(|&p| topo.add_vertex(p, name)).collect();
        let edges: Vec<_> = (0..4)
            .map(|i| {
                let line = Line3::new(corners[i], corners[(i + 1) % 4]);
                topo.add_edge(vertices[i], vertices[(i + 1) % 4], Curve::Line(line), name)
                    .expect("live vertices")
            })
            .collect();
        let boundary = topo
            .add_loop(
                edges
                    .iter()
                    .map(|&e| EdgeUse::new(e, Orientation::Forward))
                    .collect(),
            )
            .expect("live edges");
        let plane = Surface::Plane(
            Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol()).expect("independent axes"),
        );
        let face_name = PersistentName::new(
            name.from(),
            NameRole::Face(FaceRole::Lifted { source_face: 0 }),
        );
        topo.add_face(plane, orientation, boundary, vec![], face_name)
            .expect("live loop")
    }

    /// **The arm split, pinned from both sides.** One and the same shape — a
    /// single bounded face — is a defective *closed* shell (four boundary
    /// edges, each used once where closure demands two: the defect an open
    /// shell under a [`Solid`] still is today) and a clean *open root*. The
    /// closed vocabulary is exercised through `validate_solid`, unchanged;
    /// the relaxed rules only ever apply through [`validate_shell_root`].
    #[test]
    fn a_single_face_is_defective_closed_and_clean_as_an_open_root() {
        let t = tol();
        let mut topo = Topology::new();
        let face = sheet_face(
            &mut topo,
            DVec2::ZERO,
            DVec2::splat(1.0),
            Orientation::Forward,
            body(),
        );

        // Closed reading: a solid over the same single face.
        let closed = topo.add_shell(vec![face]).expect("live face");
        let solid = topo.add_solid(closed, vec![], body()).expect("live shell");
        let defects = validate_solid(&topo, solid, &t);
        let non_manifold = defects
            .iter()
            .filter(|d| matches!(d, Defect::NonManifoldEdge { uses: 1, .. }))
            .count();
        assert_eq!(
            non_manifold,
            4,
            "each boundary edge fails closure under the closed rules: {}",
            report(&defects)
        );

        // Open reading: the same face as a sheet body root.
        let sheet = topo.add_open_shell(vec![face], body()).expect("live face");
        assert_eq!(
            validate_shell_root(&topo, sheet, &t),
            vec![],
            "boundary edges are what open means"
        );
    }

    /// A **closed** shell asked as a root is held to the closed rules whole:
    /// the arm split keys on what the shell states, not on where it stands.
    #[test]
    fn a_closed_shell_root_is_validated_under_the_closed_rules() {
        let (topo, solid) = box_solid(1.0, 2.0, 3.0);
        let boundary = topo.solid(solid).expect("live").outer();
        assert_eq!(
            validate_shell_root(&topo, boundary, &tol()),
            vec![],
            "a sound closed shell passes as a root too"
        );
        assert_eq!(
            validate_shell_root(&topo, boundary, &tol()),
            validate_shell(&topo, boundary, &tol()),
            "same verdict, same path"
        );

        let mut topo = Topology::new();
        let face = sheet_face(
            &mut topo,
            DVec2::ZERO,
            DVec2::splat(1.0),
            Orientation::Forward,
            body(),
        );
        let closed = topo.add_shell(vec![face]).expect("live face");
        assert_ne!(
            validate_shell_root(&topo, closed, &tol()),
            vec![],
            "a closed shell that does not close is still broken as a root"
        );
    }

    /// The two rules the brief says HOLD on an open root, each observed
    /// firing: two faces walking a shared edge the same way in space are
    /// inconsistently oriented, and an edge with three uses is non-manifold
    /// on a sheet exactly as on a solid. Closure stays exempt beside both —
    /// the same shell with one face reports nothing.
    ///
    /// The fixture stacks extra faces over ONE loop: each stacked face adds a
    /// same-direction use of every edge (composition of `Forward` face and
    /// the use's own sense), which is precisely the double- and triple-walk
    /// the two rules exist to catch, with no other defect in the way —
    /// vertices are shared by identity, winding reads the surface normal, and
    /// containment sees identical rings.
    #[test]
    fn an_open_root_still_reports_nonmanifold_and_inconsistent_edges() {
        let t = tol();
        let mut topo = Topology::new();
        let first = sheet_face(
            &mut topo,
            DVec2::ZERO,
            DVec2::splat(1.0),
            Orientation::Forward,
            body(),
        );
        let boundary = topo.face(first).expect("live").outer();
        let plane = || {
            Surface::Plane(
                Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &t).expect("independent axes"),
            )
        };
        let stacked = |ordinal: u32| {
            PersistentName::new(
                FeatureId::new(1),
                NameRole::Face(FaceRole::Lifted {
                    source_face: ordinal,
                }),
            )
        };

        // One face alone: four one-use boundary edges, and nothing to report.
        let alone = topo.add_open_shell(vec![first], body()).expect("live");
        assert_eq!(validate_shell_root(&topo, alone, &t), vec![]);

        // A second face over the SAME loop, same orientation: every edge is
        // walked twice the same way — inconsistent, but not non-manifold.
        let doubled = topo
            .add_face(plane(), Orientation::Forward, boundary, vec![], stacked(1))
            .expect("live loop");
        let pair = topo
            .add_open_shell(vec![first, doubled], body())
            .expect("live faces");
        let defects = validate_shell_root(&topo, pair, &t);
        assert!(
            defects
                .iter()
                .any(|d| matches!(d, Defect::InconsistentOrientation { .. })),
            "same-direction double walking must still report on a sheet: {}",
            report(&defects)
        );
        assert!(
            !defects
                .iter()
                .any(|d| matches!(d, Defect::NonManifoldEdge { .. })),
            "two uses is not a manifold violation, open or closed: {}",
            report(&defects)
        );

        // A third face over the loop: three uses, and the ≤2 rule fires on a
        // sheet exactly as on a solid.
        let tripled = topo
            .add_face(plane(), Orientation::Forward, boundary, vec![], stacked(2))
            .expect("live loop");
        let triple = topo
            .add_open_shell(vec![first, doubled, tripled], body())
            .expect("live faces");
        let defects = validate_shell_root(&topo, triple, &t);
        assert!(
            defects
                .iter()
                .any(|d| matches!(d, Defect::NonManifoldEdge { uses: 3, .. })),
            "three uses is non-manifold, open or closed: {}",
            report(&defects)
        );
    }

    /// The link condition, read as manifold-**with-boundary**: two sheets
    /// welded at a single vertex are still a pinch — the fan at that vertex
    /// falls into two pieces — while an ordinary boundary vertex (a fan, not a
    /// cycle) passes. Also the coincident-vertex rule holding on a sheet.
    #[test]
    fn an_open_root_still_reports_a_vertex_pinch_and_coincident_vertices() {
        let t = tol();
        let mut topo = Topology::new();

        // Two triangles sharing exactly one vertex.
        let apex = topo.add_vertex(DVec3::ZERO, body());
        let mut triangle = |ordinal: u32, second: DVec3, third: DVec3| {
            let b = topo.add_vertex(second, body());
            let c = topo.add_vertex(third, body());
            let line = |p: DVec3, q: DVec3| Curve::Line(Line3::new(p, q));
            let ab = topo
                .add_edge(apex, b, line(DVec3::ZERO, second), body())
                .expect("live");
            let bc = topo
                .add_edge(b, c, line(second, third), body())
                .expect("live");
            let ca = topo
                .add_edge(c, apex, line(third, DVec3::ZERO), body())
                .expect("live");
            let boundary = topo
                .add_loop(vec![
                    EdgeUse::new(ab, Orientation::Forward),
                    EdgeUse::new(bc, Orientation::Forward),
                    EdgeUse::new(ca, Orientation::Forward),
                ])
                .expect("live edges");
            let plane = Surface::Plane(
                Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &t).expect("independent axes"),
            );
            let face_name = PersistentName::new(
                FeatureId::new(1),
                NameRole::Face(FaceRole::Lifted {
                    source_face: ordinal,
                }),
            );
            topo.add_face(plane, Orientation::Forward, boundary, vec![], face_name)
                .expect("live loop")
        };
        let first = triangle(0, DVec3::new(1.0, 0.0, 0.0), DVec3::new(0.0, 1.0, 0.0));
        let second = triangle(1, DVec3::new(-1.0, 0.0, 0.0), DVec3::new(0.0, -1.0, 0.0));

        let welded = topo
            .add_open_shell(vec![first, second], body())
            .expect("live faces");
        let defects = validate_shell_root(&topo, welded, &t);
        assert!(
            defects
                .iter()
                .any(|d| matches!(d, Defect::VertexPinchedShell { pieces: 2, .. })),
            "a single-vertex weld is a pinch on a sheet too: {}",
            report(&defects)
        );
        assert!(
            defects
                .iter()
                .any(|d| matches!(d, Defect::DisconnectedShell { components: 2, .. })),
            "and the faces share no edge, so the sheet is two components: {}",
            report(&defects)
        );

        // A lone triangle passes: its three corners are boundary vertices,
        // each fan one piece.
        let alone = topo.add_open_shell(vec![first], body()).expect("live face");
        assert_eq!(validate_shell_root(&topo, alone, &t), vec![]);
    }

    /// A named root must be named as what it is — a body. A sheet named as a
    /// face is a [`Defect::NameRoleMismatch`] against the shell.
    #[test]
    fn an_open_root_named_off_role_reports_the_mismatch() {
        let mut topo = Topology::new();
        let face = sheet_face(
            &mut topo,
            DVec2::ZERO,
            DVec2::splat(1.0),
            Orientation::Forward,
            body(),
        );
        let mislabelled = PersistentName::new(
            FeatureId::new(1),
            NameRole::Face(FaceRole::Cap(CapEnd::Start)),
        );
        let sheet = topo
            .add_open_shell(vec![face], mislabelled)
            .expect("live face");
        let defects = validate_shell_root(&topo, sheet, &tol());
        assert!(
            defects.iter().any(
                |d| matches!(d, Defect::NameRoleMismatch(EntityRef::Shell(id)) if *id == sheet)
            ),
            "{}",
            report(&defects)
        );
    }

    /// A dead handle answers exactly as [`validate_solid`] answers one.
    #[test]
    fn a_dead_shell_root_is_unknown() {
        let topo = Topology::new();
        let dead = ShellId::from_entity(EntityId::new(3, 0));
        assert_eq!(
            validate_shell_root(&topo, dead, &tol()),
            vec![Defect::Unknown(EntityRef::Shell(dead))]
        );
    }
}
