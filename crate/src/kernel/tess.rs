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
//! # A curved edge is refined, and the budget for it is not `Tolerance`
//!
//! `0.5b` refused a non-line edge outright, because
//! [`Topology::loop_polygon`] returns a **chord** polygon and drawing one would
//! silently put a straight line where the model has a curve. `0.5c` lifts that
//! by walking the edges' curves here instead — the caller's job by that method's
//! own contract — and it takes the decision `0.5b` deliberately left: **the
//! chord budget for rendering is [`ChordBudget`], not `Tolerance`**. A tolerance
//! answers "are these two things the same"; a budget answers "how good should
//! this look", and at `Tolerance::linear` a 1 m quarter-arc wants 1756 segments
//! against 18 at [`ChordBudget::DEFAULT`].
//!
//! The refinement is why `0.2` exposes second derivatives — see the `geotrait`,
//! `line.rs` and `arc.rs` notes on curvature. It reads them **through the trait**
//! rather than matching on [`Curve`]'s variants, so the rule is one theorem
//! rather than one formula per carrier: [`segment_count`] measures `max|r''|`
//! and [`ChordBudget::segments_for`] turns it into a count. A straight carrier
//! has `der2 == 0` and so takes exactly one chord, which is why every polygonal
//! model tessellates to the mesh it did before refinement existed.
//!
//! The bound is stated **once**, on the budget, and it takes two scalars rather
//! than a carrier (`TOOL-45`). That is what lets a caller who has no [`Curve`]
//! ask the same question: `command/tools/circle.rs` chords a drawn circle into a
//! polygon — the kernel cannot extrude an arc until `Surface::Cylinder` exists
//! (D17) — and it must spend exactly the chords this module would spend on the
//! arc that polygon stands in for, or the two drift apart the first time the
//! bound is touched.
//!
//! What does **not** follow automatically is that a uniform-parameter sampling of
//! `der2` sees the whole of a carrier that does not exist yet. That is the
//! obligation on whoever adds the next [`Curve`] variant (`carrier.rs` names
//! NURBS and ellipses): check the estimate against that parameterisation, and if
//! a cusp or a rational weight can hide from nine probes, refine adaptively
//! rather than widening the probe count. [`TessError::CurvedEdge`] is the
//! fail-closed channel meanwhile — it is what an edge gets when its curve cannot
//! be polylined within the budget at all (**D12**: refusing reserves the
//! meaning of an accepted input, accepting later is additive).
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

use glam::{DVec2, DVec3, Vec2};

use crate::geometry::triangulate::{triangulate_with_holes, TriangulationError};
use crate::geometry::{MeshData, Vertex as MeshVertex};
use crate::kernel::geotrait::{ParametricCurve, ParametricSurface};
use crate::kernel::tol::Tolerance;
use crate::kernel::topo::carrier::Curve;
use crate::kernel::topo::handle::{EdgeId, FaceId, LoopId, ShellId, SolidId};
use crate::kernel::topo::{Surface, Topology};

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

/// How far a chord may deviate from the curve it replaces, in metres: the
/// **render** quality knob.
///
/// Deliberately not a field of [`Tolerance`], and not a value derived from one.
/// `Tolerance` is "when are two things the same" and every kernel algorithm takes
/// it (invariant 4), so a display setting living there would mean changing what
/// "the same point" means in order to draw a smoother arc. This is a separate
/// quantity with a separate unit-of-judgement, and it is a newtype rather than a
/// bare `f64` for [`RenderOrigin`]'s reason (**D12**, invariant 8): the entry
/// point below already takes several scalars, and "how good should this look"
/// must not be confusable with "how close is close".
///
/// The value is **metric**, not screen-space, and that is what leaves room for
/// the extension already named in `PLAN.md`: a screen-adaptive budget derived
/// per frame from `Camera::pixels_per_metre_at` is a different *value* passed to
/// the same argument, so it needs no signature change here and no dependency on
/// `renderer.rs` from a pure module.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct ChordBudget(f64);

impl ChordBudget {
    /// One millimetre — what [`tessellate_solid`] and [`TessCache`] use.
    ///
    /// It is the drawing tolerance of the domain: AEC dimensions are quoted to
    /// the millimetre, so a curve that is true to within one is true to the
    /// document. It is also sub-pixel wherever a whole storey is on screen (at
    /// ~500 px/m, 1 mm is half a pixel), and it keeps segment counts in the range
    /// a mesh can carry — 18 chords on a 1 m quarter-arc, 4 on the quadrant of a
    /// 50 mm fillet, against 1756 at `Tolerance::linear`. A user zoomed into a
    /// 100 mm detail *will* see facets; that is the case the screen-adaptive
    /// budget above answers, and not a reason to spend 1756 segments everywhere.
    pub const DEFAULT: Self = Self(1.0e-3);

    /// Ceiling on the chords one edge may be refined into.
    ///
    /// Not a quality knob but a bound on the vertex buffer: the count below
    /// grows with the square root of curvature times length, both of which are
    /// model data. An edge that would need more is **refused**
    /// ([`TessError::CurvedEdge`]) rather than drawn coarser than the budget
    /// promises — silently missing the budget is the same class of lie as
    /// silently chording an arc, which is what `0.5b` refused.
    ///
    /// It is set where the refusal cannot reach real geometry: at
    /// [`ChordBudget::DEFAULT`] a *full circle* needs `2 * PI * sqrt(r / 8e-3)`
    /// chords, so this is the whole circumference of a **54 km** circle. Nothing
    /// at building or site scale comes near it.
    pub const MAX_SEGMENTS: usize = 16_384;

    /// A budget of exactly `sagitta` metres.
    ///
    /// `None` unless it is finite and strictly positive: zero would demand an
    /// infinite polyline, and a negative or `NaN` one has no meaning that the
    /// count below could act on.
    pub fn new(sagitta: f64) -> Option<Self> {
        (sagitta.is_finite() && sagitta > 0.0).then_some(Self(sagitta))
    }

    /// The budget in metres — the greatest distance a chord may fall from the
    /// curve it replaces.
    pub const fn sagitta(self) -> f64 {
        self.0
    }

    /// How many equal-parameter chords a curve of parameter width `span` and
    /// greatest second-derivative magnitude `max_der2` must be cut into before
    /// none of them falls further than this budget from it.
    ///
    /// **The one place the chord bound is written** (`TOOL-45`). It takes two
    /// scalars rather than a curve so that a caller with no carrier can ask —
    /// `command/tools/circle.rs` chords a drawn circle into a polygon precisely
    /// because no `Surface::Cylinder` exists to extrude an arc yet (D17), and it
    /// must get the same count the tessellator would give the arc that polygon
    /// stands in for. When the bound moves, both move.
    ///
    /// **The rule is the linear-interpolation error bound, not a formula per
    /// carrier** (**D47**). A chord joining a C² curve's values at the ends of a
    /// parameter interval of width `h` deviates from it by at most
    /// `h^2 * max|r''| / 8` anywhere inside, so `n` chords over a span `s`
    /// honour a budget `b` as soon as `(s / n)^2 * max|r''| / 8 <= b`, i.e.
    ///
    /// ```text
    /// n = ceil(s * sqrt(max|r''| / (8 * b)))
    /// ```
    ///
    /// For an arc it is not an approximation — `|r''|` is exactly the radius and
    /// the bound is conservative against the true sagitta
    /// `r * (1 - cos(theta / 2))` at every angle — so a 1 m quarter-arc comes out
    /// at 18 chords whose worst deviation is 0.95 mm.
    ///
    /// `None` when the answer would exceed [`ChordBudget::MAX_SEGMENTS`], and
    /// when either argument cannot be acted on: a span that is not a positive
    /// finite width, a curvature that is not finite or is negative (no magnitude
    /// is), or a count that overflows to infinity before it can be compared.
    /// Refusing is the fail-closed half of the same rule the ceiling states —
    /// never a count that quietly misses the budget.
    ///
    /// A straight carrier has `max_der2 == 0` and takes one chord, which is the
    /// answer, not a special case.
    ///
    /// ```
    /// # use aurora::kernel::tess::ChordBudget;
    /// # use std::f64::consts::TAU;
    /// // A full 1 m circle at the default budget, from its span and radius.
    /// assert_eq!(ChordBudget::DEFAULT.segments_for(TAU, 1.0), Some(71));
    /// // A straight span needs one chord at any budget.
    /// assert_eq!(ChordBudget::DEFAULT.segments_for(1.0e6, 0.0), Some(1));
    /// // And a circle nobody can chord within the ceiling is refused.
    /// assert_eq!(ChordBudget::DEFAULT.segments_for(TAU, 1.0e9), None);
    /// ```
    pub fn segments_for(self, span: f64, max_der2: f64) -> Option<usize> {
        if !span.is_finite() || span <= 0.0 || !max_der2.is_finite() || max_der2 < 0.0 {
            return None;
        }
        let exact = span * (max_der2 / (8.0 * self.0)).sqrt();
        if !exact.is_finite() {
            return None;
        }
        // A float-to-int cast saturates, so an absurd count lands above the
        // ceiling and is refused rather than wrapping round to a plausible small
        // one.
        let count = exact.ceil() as usize;
        (count <= Self::MAX_SEGMENTS).then_some(count.max(1))
    }
}

/// Parameters at which [`segment_count`] samples a curve's second derivative.
///
/// Exact for every carrier that exists: `Line`'s `der2` is zero everywhere and
/// `Arc`'s has constant magnitude `radius`, so one probe would do and nine cost
/// nothing. They are here for the carrier that does not exist yet, and they are
/// **not** a guarantee for it — see the module header.
const CURVATURE_PROBES: usize = 9;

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
    /// An edge's curve could not be turned into a polyline within the
    /// [`ChordBudget`]: either it needs more than [`ChordBudget::MAX_SEGMENTS`]
    /// chords, or its second derivative could not be measured at all.
    ///
    /// Unreachable for a `Line` (never curved) and for an `Arc` at any budget a
    /// building-scale radius can meet. It stays as the fail-closed channel for
    /// the carrier `carrier.rs` gains next — see the module header.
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
                "edge {edge:?} of face {face:?} needs more than {} chords to stay within the \
                 render chord budget",
                ChordBudget::MAX_SEGMENTS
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
    tessellate_solid_with(topo, solid, origin, ChordBudget::DEFAULT, tol)
}

/// [`tessellate_solid`] with an explicit chord budget for its curved edges.
///
/// The budget is an **argument**, not a constant this module reads, so the
/// screen-adaptive refinement named in [`ChordBudget`]'s notes lands as a
/// different value at this call site rather than as a signature change or a
/// dependency on the render side (**D12**).
pub fn tessellate_solid_with(
    topo: &Topology,
    solid: SolidId,
    origin: RenderOrigin,
    budget: ChordBudget,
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
            append_face(&mut mesh, topo, face, origin, budget, tol)?;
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
///   that solid's topology changes. **The caller still names the solid, and
///   `PERF-1`'s stamp does not change that.**
///   [`Topology::topology_revision`] reports *that* the topology moved, never
///   which entity moved, so driving this cache from it would mean dropping every
///   mesh on every edit — turning a one-solid rebuild into a whole-document one,
///   which is the opposite of what that stamp was added for. What the stamp is
///   good for is the layer above: a consumer of the *drawn result* (the overlay,
///   in `wasm_api/draw.rs`) asking in O(1) whether any of it can have changed.
///   This cache goes on costing nothing to keep.
///
/// A failed tessellation is not cached: the error is returned and the next call
/// tries again.
///
/// Every mesh here is built at [`ChordBudget::DEFAULT`]. A cache that carried a
/// budget would have to drop its meshes when it moved, exactly as
/// [`TessCache::set_origin`] does and for the same reason — two budgets in one
/// frame is two levels of detail on one model — and adding that is additive the
/// day a caller wants a second budget. Today none does, so the field would be a
/// second dirty rule to keep in step for no reader.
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
    budget: ChordBudget,
    tol: &Tolerance,
) -> Result<(), TessError> {
    let face = topo.face(face_id).ok_or(TessError::DeadHandle)?;

    // A heightfield face tessellates by grid, not by projection: the surface's
    // own samples are the vertices, there is no plane to triangulate in, and
    // the loops only cut the cell set. Flat-shaded like every face, so the
    // interior vertices are emitted per face rather than welded — the note at
    // the module header is why.
    if let Surface::Heightfield(grid) = face.surface() {
        return append_heightfield_face(mesh, topo, face_id, grid, origin, budget, tol);
    }

    // The face's outward normal, which is the surface's times its sense -- not
    // the surface's. A reversed face sharing one surface with its neighbour is
    // exactly the case that makes this distinction load-bearing.
    let normal = face.normal(0.0, 0.0);
    let frame = Frame::new(normal, face.surface().uder(0.0, 0.0), tol)
        .ok_or(TessError::DegenerateSurface { face: face_id })?;

    let outer = ring_points(topo, face.outer(), face_id, origin, budget)?;
    let reference = *outer.first().ok_or(TessError::Untriangulable {
        face: face_id,
        source: TriangulationError::DegenerateOuter,
    })?;
    let outer_2d: Vec<Vec2> = outer.iter().map(|&p| frame.project(p, reference)).collect();

    let mut holes: Vec<Vec<DVec3>> = Vec::with_capacity(face.inners().len());
    let mut holes_2d: Vec<Vec<Vec2>> = Vec::with_capacity(face.inners().len());
    for &inner in face.inners() {
        let ring = ring_points(topo, inner, face_id, origin, budget)?;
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

/// Is `p` inside the 2D ring? A private signed-angle-sum test in the style of
/// `validate.rs`'s `polygon_contains_point`, kept here rather than imported:
/// that one is the topological validator's private helper, and the day two
/// modules share it is the day it moves to `geom` — this row uses it for one
/// predicate and does not widen a fifth file for it.
///
/// `None` when `p` lies within `tol.join()` of the ring — the boundary case
/// this predicate must not decide, which the cell test below reads as *kept*
/// (conservative: the mesh then holds the whole cell rather than gap the
/// boundary).
fn ring_contains(ring: &[DVec2], p: DVec2, tol: &Tolerance) -> Option<bool> {
    if ring.len() < 3 || !p.is_finite() {
        return None;
    }
    let mut turned = 0.0;
    for (index, &from) in ring.iter().enumerate() {
        let to = ring[(index + 1) % ring.len()];
        // Segment distance, inline: the point is within the band when the
        // perpendicular foot falls inside the segment and near it.
        let edge = to - from;
        let span = edge.length_squared();
        let near = if span > 0.0 {
            let t = ((p - from).dot(edge) / span).clamp(0.0, 1.0);
            (from + edge * t - p).length()
        } else {
            (from - p).length()
        };
        if near <= tol.join() {
            return None;
        }
        let (a, b) = (from - p, to - p);
        turned += a.perp_dot(b).atan2(a.dot(b));
    }
    turned
        .is_finite()
        .then_some(turned.abs() > std::f64::consts::PI)
}

/// Tessellate a heightfield face: the grid's own samples, cut to the face's
/// boundary.
///
/// **The refinement policy is the grid.** Every interior sample becomes two
/// triangles per cell at the surface's own resolution — bilinear interpolation
/// is exact *at* the samples, so refining further would subdivide an
/// interpolant, not measure terrain, and coarsening would drop measured
/// elevations. The consequence for size is the one the brief names: a large
/// grid meshes as roughly `2 · cols · rows` triangles whether or not the face
/// uses the whole tile, so the answer for a Stockholm tile is that the grid a
/// face is built on *is* the level of detail — tiling, clipping and any
/// adaptive LOD belong to the import and render rows (F9b and beyond), not to
/// this function, whose contract is fidelity to the surface it is given.
///
/// The cells kept are those whose **centre** the face covers, in `(x, y)` —
/// read off the pcurves, which the heightfield face's contract
/// ([`Defect::MissingPCurve`](crate::kernel::topo::Defect)) guarantees: a face
/// without a full pcurve ring is refused rather than guessed at. Boundary
/// cells make this a *conservative* tessellation: a half-covered cell is kept
/// whole, so the mesh meets the face's neighbours exactly along the shared
/// boundary polyline (the clipped corners are the boundary vertices, which the
/// two faces agree on bit-for-bit) and nothing that the face covers is left
/// open. The sliver of a covered cell that lies outside the loop renders as a
/// skirt at the boundary — the price of an exact shared edge, and the reason
/// terrain boundaries are meant to be resampled to the grid at import (F9b).
///
/// Winding follows the face's outward normal, which for a heightfield is the
/// up-side for `Orientation::Forward`: cells are emitted counter-clockwise seen
/// from above, and flipped for a reversed face — the same contract
/// [`MeshData::signed_volume`](crate::geometry::MeshData::signed_volume) reads.
fn append_heightfield_face(
    mesh: &mut MeshData,
    topo: &Topology,
    face_id: FaceId,
    grid: &crate::kernel::topo::Heightfield,
    origin: RenderOrigin,
    // The chord budget does not reach here: the grid is the refinement (see
    // above), and every edge on a heightfield face is a `Line3`, which takes
    // exactly one chord by construction.
    _budget: ChordBudget,
    tol: &Tolerance,
) -> Result<(), TessError> {
    let face = topo.face(face_id).ok_or(TessError::DeadHandle)?;

    // The boundary in `(x, y)`: outer ring and holes, one point per edge use.
    // Taken from the pcurves — the exact record — and refused without them,
    // which a face passing `validate_solid` can never reach.
    let ring_xy = |loop_id: LoopId| -> Result<Vec<DVec2>, TessError> {
        topo.edge_loop(loop_id)
            .ok_or(TessError::DeadHandle)?
            .uses()
            .iter()
            .map(|edge_use| {
                let pcurve = edge_use.pcurve().ok_or(TessError::Untriangulable {
                    face: face_id,
                    source: TriangulationError::DegenerateOuter,
                })?;
                let (t0, t1) = pcurve.parameter_range();
                Ok(pcurve.subs(if edge_use.orientation().is_reversed() {
                    t1
                } else {
                    t0
                }))
            })
            .collect()
    };
    let outer_xy = ring_xy(face.outer())?;
    let mut holes_xy = Vec::with_capacity(face.inners().len());
    for &inner in face.inners() {
        holes_xy.push(ring_xy(inner)?);
    }

    // Cell centres inside the outer ring and outside every hole are kept.
    // `ring_contains`' `None` (a centre within join of a ring) reads
    // as *kept*: the conservative direction — a boundary cell is emitted whole
    // rather than leaving a gap against the neighbour face.
    let inside = |p: DVec2| -> bool {
        let in_outer = ring_contains(&outer_xy, p, tol).unwrap_or(true);
        let in_hole = holes_xy
            .iter()
            .any(|ring| ring_contains(ring, p, tol).unwrap_or(false));
        in_outer && !in_hole
    };

    let (cols, rows) = grid.dimensions();
    let (dx, dy) = grid.spacing();
    let corner = grid.origin();
    let sign = face.orientation().sign();

    // Sample indices of kept cells, and a flat vertex slot per kept sample.
    // Samples are shared between cells of *this* face (never between faces) —
    // the mesh stays flat-shaded per face, and the normal written is the
    // surface's own at each sample, which is the analytic bilinear normal.
    let mut slot: Vec<Option<u32>> = vec![None; cols * rows];
    let mut keep = |i: usize, j: usize, mesh: &mut MeshData| -> Result<u32, TessError> {
        if let Some(index) = slot[j * cols + i] {
            return Ok(index);
        }
        let point = corner
            + DVec3::new(
                i as f64 * dx,
                j as f64 * dy,
                grid.elevations()[j * cols + i],
            );
        let normal = face.normal(i as f64 * dx, j as f64 * dy);
        let position = origin.to_render(point).as_vec3();
        if !position.is_finite() {
            return Err(TessError::Overflow { face: face_id });
        }
        let index = mesh.push_vertex(MeshVertex::new(position, normal.as_vec3(), VERTEX_COLOR));
        slot[j * cols + i] = Some(index);
        Ok(index)
    };

    let mut triangles = 0usize;
    for j in 0..rows - 1 {
        for i in 0..cols - 1 {
            let centre = DVec2::new((i as f64 + 0.5) * dx, (j as f64 + 0.5) * dy);
            if !inside(centre) {
                continue;
            }
            let a = keep(i, j, mesh)?;
            let b = keep(i + 1, j, mesh)?;
            let c = keep(i + 1, j + 1, mesh)?;
            let d = keep(i, j + 1, mesh)?;
            // Counter-clockwise seen from the up side for a Forward face;
            // `sign` flips the winding for a Reversed one, keeping the volume
            // convention the shell's other faces hold.
            if sign > 0.0 {
                mesh.push_indices(a, b, c);
                mesh.push_indices(a, c, d);
            } else {
                mesh.push_indices(a, c, b);
                mesh.push_indices(a, d, c);
            }
            triangles += 2;
        }
    }

    // A face that covers no cell at all is not a face: the boundary fits inside
    // one cell, or every centre was refused. Refuse rather than emit nothing —
    // a solid whose face tessellates to zero triangles is missing from the
    // model, and this module's errors are how that is said.
    if triangles == 0 {
        return Err(TessError::Untriangulable {
            face: face_id,
            source: TriangulationError::DegenerateOuter,
        });
    }
    Ok(())
}

/// One loop's boundary as a polyline, in traversal order and in render space:
/// each edge use's starting **vertex**, then the interior points its curve needs
/// to stay within `budget`.
///
/// This walks the edges rather than calling [`Topology::loop_polygon`], which is
/// that method's own instruction ("a caller that needs the curved boundary must
/// walk the edges' curves itself") and leaves the chord polygon correct for the
/// volume check it exists for.
///
/// **Corners come from the vertices, interiors from the curve.** A vertex is what
/// two edges share, so taking it from the topology keeps the ring exactly closed
/// and keeps neighbouring faces meeting at the same point, whatever the carrier's
/// endpoint evaluates to.
fn ring_points(
    topo: &Topology,
    loop_id: LoopId,
    face: FaceId,
    origin: RenderOrigin,
    budget: ChordBudget,
) -> Result<Vec<DVec3>, TessError> {
    let mut points = Vec::new();
    for edge_use in topo.edge_loop(loop_id).ok_or(TessError::DeadHandle)?.uses() {
        let edge = edge_use.edge();
        let (from, _) = topo.use_vertices(edge_use).ok_or(TessError::DeadHandle)?;
        let corner = topo.vertex(from).ok_or(TessError::DeadHandle)?.point();
        points.push(origin.to_render(corner));

        let curve = topo.edge(edge).ok_or(TessError::DeadHandle)?.curve();
        let interior = curve_interior(curve, budget).ok_or(TessError::CurvedEdge { face, edge })?;
        // Always sampled in the curve's own direction and *reversed* for a
        // reversed use, never sampled backwards: the two loops that walk a shared
        // edge then hold bit-identical points, so the faces either side of an arc
        // meet exactly rather than to within a rounding of the parameterisation.
        if edge_use.orientation().is_reversed() {
            points.extend(interior.iter().rev().map(|&p| origin.to_render(p)));
        } else {
            points.extend(interior.iter().map(|&p| origin.to_render(p)));
        }
    }
    Ok(points)
}

/// The interior points of the polyline that approximates `curve` within
/// `budget`, in the curve's own direction and in **model** space.
///
/// Endpoints are excluded — [`ring_points`] takes those from the vertices — so
/// this is empty for a straight carrier, and a polygonal model therefore
/// tessellates to precisely the mesh it did before refinement existed.
///
/// `None` when the curve cannot be polylined: see [`segment_count`], or a sample
/// that does not evaluate finitely.
fn curve_interior(curve: &Curve, budget: ChordBudget) -> Option<Vec<DVec3>> {
    let (start, end) = curve.parameter_range();
    let segments = segment_count(curve, budget)?;
    let span = end - start;
    let steps = segments as f64;
    (1..segments)
        .map(|i| {
            let point = curve.subs(start + span * (i as f64 / steps));
            point.is_finite().then_some(point)
        })
        .collect()
}

/// How many equal-parameter chords `curve` must be cut into before none of them
/// falls further than `budget` from it, or `None` if that is more than
/// [`ChordBudget::MAX_SEGMENTS`] or cannot be measured.
///
/// **This is the measurement; the bound itself is
/// [`ChordBudget::segments_for`]** (`TOOL-45`). All this adds to it is
/// `max|r''|` for a carrier, read as the sharpest of [`CURVATURE_PROBES`]
/// samples of `der2` through [`ParametricCurve`] — never by matching on a
/// [`Curve`] variant, which is the D12 room this module leaves: a NURBS or
/// elliptical carrier gets a segment count from the same three lines.
///
/// A sample that does not evaluate finitely is `None` rather than a curvature of
/// zero: `f64::max` *ignores* a `NaN` operand, so an unmeasurable probe would
/// otherwise vanish into the running maximum and yield a plausible count for a
/// curve nobody measured.
fn segment_count(curve: &Curve, budget: ChordBudget) -> Option<usize> {
    let (start, end) = curve.parameter_range();
    let span = end - start;
    if !span.is_finite() || span <= 0.0 {
        return None;
    }
    let steps = (CURVATURE_PROBES - 1) as f64;
    let mut sharpest = 0.0f64;
    for probe in 0..CURVATURE_PROBES {
        let acceleration = curve.der2(start + span * (probe as f64 / steps)).length();
        if !acceleration.is_finite() {
            return None;
        }
        sharpest = sharpest.max(acceleration);
    }
    budget.segments_for(span, sharpest)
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
    use std::f64::consts::{FRAC_PI_2, TAU};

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
        let (topo, solid, _) = collapsed_plane_solid();
        let mut cache = TessCache::new(RenderOrigin::ZERO);
        assert!(cache.mesh(&topo, solid, &tol()).is_err());
        assert!(cache.is_empty());
    }

    // -- curved edges --------------------------------------------------------

    /// The quarter-circle **segment** face at `height`: the arc of `radius` from
    /// `(r, 0)` round to `(0, r)`, closed by its chord, wound counter-clockwise
    /// seen from `+Z` so its area is positive.
    ///
    /// Hand-built because `extrude` refuses an arc profile (`0.4b`), and a
    /// *closed* solid with an arc edge is not expressible at all until `Surface`
    /// gains a cylinder — the two faces either side of an arc cannot both be
    /// planar. One face is enough here, because a single planar face's area can
    /// be measured from its triangles directly: see [`mesh_double_area_xy`].
    ///
    /// It used to be measured as `3 * signed_volume / height` — the volume of
    /// the cone from the **world** origin over the face — and `height` existed
    /// to give that cone something to stand on. `0.8c` fans
    /// [`MeshData::signed_volume`] about a mesh-local origin instead, which puts
    /// the apex *in* the face's plane and flattens that cone to nothing, so the
    /// trick now measures 0 for any face at any height. The fixture keeps its
    /// `height` parameter regardless: the callers at `z = 0` and `z = 1` are
    /// what show that the measurement no longer depends on where the face sits.
    fn arc_segment_face(radius: f64, height: f64) -> (Topology, SolidId, FaceId, Arc) {
        let center = DVec3::new(0.0, 0.0, height);
        let arc = Arc::new(center, radius, DVec3::X, DVec3::Z, (0.0, FRAC_PI_2), &tol())
            .expect("a quarter circle");
        let corners = [arc.front(), arc.back()];
        let curves = vec![
            Curve::Arc(arc),
            Curve::Line(Line3::new(corners[1], corners[0])),
        ];
        let (topo, solid, face) = single_face_solid(&corners, curves, plane_at(height));
        (topo, solid, face, arc)
    }

    /// The polyline `tessellate_solid` builds for a face's outer loop, in f64 and
    /// unoffset — the ring before it is narrowed and triangulated.
    fn outer_ring(topo: &Topology, face: FaceId, budget: ChordBudget) -> Vec<DVec3> {
        let outer = topo.face(face).expect("live face").outer();
        ring_points(topo, outer, face, RenderOrigin::ZERO, budget).expect("the ring refines")
    }

    /// Twice the signed area of a **mesh** of coplanar triangles, projected on
    /// XY: the same shoelace sum as [`double_area_xy`] one step further along the
    /// pipeline, over the triangles rather than the ring they were cut from.
    ///
    /// Origin-free by construction — every term is a difference of two corners of
    /// one triangle — which is the property it is here for (`0.8c`). Signed
    /// rather than a sum of magnitudes, so a triangle wound backwards subtracts
    /// instead of quietly adding; that is what the cone volume it replaced also
    /// did, and it is half of what the caller asserts.
    ///
    /// The narrowing is the mesh's own: positions arrive as f32 and are widened
    /// back to f64 here, so this measures **the mesh**, not the B-rep behind it.
    fn mesh_double_area_xy(mesh: &MeshData) -> f64 {
        mesh.indices
            .chunks_exact(3)
            .map(|tri| {
                let corner =
                    |i: u32| Vec3::from_array(mesh.vertices[i as usize].position).as_dvec3();
                let (a, b, c) = (corner(tri[0]), corner(tri[1]), corner(tri[2]));
                (b - a).cross(c - a).z
            })
            .sum()
    }

    /// Twice the signed area of a ring projected on XY. Used where the fixture
    /// sits at `z = 0` and the divergence trick would measure zero.
    fn double_area_xy(ring: &[DVec3]) -> f64 {
        (0..ring.len())
            .map(|i| {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                a.x * b.y - b.x * a.y
            })
            .sum()
    }

    /// The property the budget names, measured against the exact circle rather
    /// than against another approximation: no chord of a refined arc falls
    /// further from it than the budget allows. Both bounds matter — the upper one
    /// is the promise, and the lower one is what keeps a wildly over-refined
    /// implementation from passing, which the single chord `0.5b` drew instead
    /// (293 mm off) would fail from the other side.
    #[test]
    fn no_chord_of_a_refined_arc_falls_further_than_the_budget() {
        let (radius, budget) = (1.0, ChordBudget::DEFAULT);
        let (topo, _, face, arc) = arc_segment_face(radius, 0.0);
        let ring = outer_ring(&topo, face, budget);

        // Start corner, 17 interior points, end corner. The pair that closes the
        // ring is the straight chord, and `windows` does not visit it.
        assert_eq!(ring.len(), 19);
        assert_eq!(ring[0], arc.front(), "the corner is the vertex, exactly");
        assert_eq!(ring[18], arc.back());

        let mut worst = 0.0f64;
        for chord in ring.windows(2) {
            let midpoint = (chord[0] + chord[1]) * 0.5;
            // Every ring point is on the circle and every chord lies in its
            // plane, so the sagitta is exactly what the midpoint falls short of
            // the radius by.
            worst = worst.max(radius - (midpoint - arc.center()).length());
        }
        assert!(worst > 0.0, "a chord that deviates by nothing is a line");
        assert!(worst <= budget.sagitta(), "{worst} m against a 1 mm budget");
        assert!(
            worst > budget.sagitta() * 0.5,
            "{worst} m leaves so much budget unspent that the count is wrong"
        );
        assert!(
            radius * (1.0 - (arc.sweep() * 0.5).cos()) > 0.29,
            "the unrefined chord this replaces must be visibly wrong"
        );

        for point in &ring {
            let off_circle = ((*point - arc.center()).length() - radius).abs();
            assert!(off_circle < 1e-12, "{point} is {off_circle} m off the arc");
        }
    }

    /// The count is the linear-interpolation error bound rather than a constant
    /// fitted to circles: `ceil(span * sqrt(max|r''| / (8 * budget)))`. Asserted
    /// against the closed form for four arcs, and then against the *true* sagitta
    /// of a circle, which the bound must never undercut.
    #[test]
    fn the_segment_count_is_the_interpolation_bound() {
        for (radius, sweep, sagitta) in [
            (1.0, FRAC_PI_2, 1.0e-3),
            (1.0, FRAC_PI_2, 5.0e-4),
            (0.05, FRAC_PI_2, 1.0e-3),
            (12.0, TAU, 2.0e-3),
        ] {
            let arc = Arc::new(
                DVec3::ZERO,
                radius,
                DVec3::X,
                DVec3::Z,
                (0.0, sweep),
                &tol(),
            )
            .expect("a valid arc");
            let budget = ChordBudget::new(sagitta).expect("positive");
            let count = segment_count(&Curve::Arc(arc), budget).expect("an arc refines");

            // `|r''|` is the radius for an arc, so the bound is closed form here.
            assert_eq!(
                count,
                (sweep * (radius / (8.0 * sagitta)).sqrt()).ceil() as usize
            );
            let true_sagitta = radius * (1.0 - (sweep / (2.0 * count as f64)).cos());
            assert!(
                true_sagitta <= sagitta,
                "r={radius} sweep={sweep}: {count} chords miss by {true_sagitta} m"
            );
        }

        // A straight carrier has no second derivative to spend segments on, at
        // any budget: one chord *is* the curve.
        let straight = Curve::Line(Line3::new(DVec3::ZERO, DVec3::X * 1.0e6));
        let tight = ChordBudget::new(1.0e-12).expect("positive");
        assert_eq!(segment_count(&straight, tight), Some(1));
        assert_eq!(curve_interior(&straight, tight), Some(vec![]));
    }

    /// The bound has **one home** (`TOOL-45`): a caller holding two scalars gets
    /// the answer a caller holding a carrier gets.
    ///
    /// That is not a tidiness property. `command/tools/circle.rs` chords a drawn
    /// circle from `(TAU, radius)` alone — it has no [`Curve`] to hand over,
    /// because no `Surface::Cylinder` exists for the kernel to extrude an arc
    /// through (D17) — and the polygon it stores must be chorded exactly as this
    /// module would chord the arc it stands in for. The formula used to be
    /// written in both files, where a change to one was silent in the other.
    #[test]
    fn the_scalar_bound_and_the_carrier_bound_are_one() {
        for radius in [0.05, 1.0, 12.5, 500.0] {
            let circle =
                Arc::circle(DVec3::ZERO, radius, DVec3::X, DVec3::Z, &tol()).expect("a circle");
            let carrier = segment_count(&Curve::Arc(circle), ChordBudget::DEFAULT);
            assert_eq!(
                ChordBudget::DEFAULT.segments_for(TAU, radius),
                carrier,
                "r={radius}: a drawn circle and a tessellated one must be chorded alike"
            );
            assert!(carrier.is_some(), "r={radius} is well inside the ceiling");
        }
    }

    /// The scalar bound refuses what it cannot act on rather than returning a
    /// count nobody measured: a span that is not a positive finite width, a
    /// curvature that is not a finite magnitude, and an intermediate that
    /// overflows before the ceiling could be consulted.
    ///
    /// Zero curvature is **not** one of those. It is one chord — the answer for a
    /// straight span at any budget, and the reason a polygonal model meshes
    /// identically however tight the budget gets.
    #[test]
    fn the_scalar_bound_refuses_what_it_cannot_measure() {
        let budget = ChordBudget::DEFAULT;
        for span in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(budget.segments_for(span, 1.0), None, "span {span}");
        }
        for der2 in [-1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(budget.segments_for(1.0, der2), None, "der2 {der2}");
        }
        assert_eq!(budget.segments_for(1.0e6, 0.0), Some(1), "a straight span");

        // The count itself overflowing is the refusal no comparison against the
        // ceiling could make afterwards: `inf.ceil() as usize` saturates to a
        // number, and every number is either under the ceiling or over it.
        let tightest = ChordBudget::new(f64::MIN_POSITIVE).expect("positive");
        assert_eq!(tightest.segments_for(1.0e300, f64::MAX), None);
    }

    /// An inscribed polyline under-measures, so the error has a **sign**: the
    /// tessellated area approaches the analytic one from below and never past it.
    /// That is an invariant rather than a tolerance, which is why it is asserted
    /// as an inequality — and the deficit is bounded by the budget, not by a
    /// number read off a passing run.
    #[test]
    fn a_refined_arc_face_measures_the_analytic_area_from_inside() {
        let (radius, height) = (1.0, 1.0);
        let (topo, solid, _, arc) = arc_segment_face(radius, height);
        let mesh = mesh_of(&topo, solid, RenderOrigin::ZERO);

        // One planar face, measured from its own triangles. This used to be
        // `3 * signed_volume / height`, the cone from the world origin over the
        // face; `0.8c` moved that fan to a mesh-local origin, which is a strictly
        // better volume and a flat cone, so the area came back 0. The shoelace
        // sum is what the fixture wanted all along — it needs no origin, and it
        // no longer cares that the face sits at `height` rather than at 0.
        let area = mesh_double_area_xy(&mesh) / 2.0;
        let sweep = arc.sweep();
        let exact = 0.5 * radius * radius * (sweep - sweep.sin());
        assert!(
            area < exact,
            "an inscribed polygon cannot measure {area} against {exact}"
        );
        let deficit = exact - area;
        assert!(
            deficit < arc.arc_length() * ChordBudget::DEFAULT.sagitta(),
            "{deficit} m2 is more than the budget can account for"
        );

        // Pinned exactly, which is what makes the inequality above non-vacuous:
        // the inscribed polygon of `n` equal chords, less the triangle the
        // closing chord cuts off.
        let n = (mesh.vertices.len() - 1) as f64;
        let polygon = 0.5 * radius * radius * (n * (sweep / n).sin() - sweep.sin());
        assert!(
            (area - polygon).abs() < 1.0e-5,
            "{area} is not the {n}-chord inscribed polygon {polygon}"
        );

        // The wireframe survives refinement: one boundary segment per ring edge,
        // and a simple polygon triangulates into `len - 2` triangles.
        assert_eq!(mesh.edges().len(), mesh.vertices.len());
        assert_eq!(mesh.triangle_count(), mesh.vertices.len() - 2);
    }

    /// A mixed ring, with the arc from `Arc::from_three_points` so its frame is
    /// nothing the sampler could be accidentally aligned to. The arc bulges
    /// *out* of its chord, so a refinement that walked the curve the wrong way or
    /// sampled the wrong side would lose area rather than gain it.
    #[test]
    fn an_arc_between_two_straight_edges_refines_in_place() {
        let (topo, _, face, arc) = arc_edged_solid();
        let ring = outer_ring(&topo, face, ChordBudget::DEFAULT);
        assert!(ring.len() > 3, "the arc contributed nothing: {ring:?}");

        let corners = 0.5 * double_area_xy(&[ring[0], ring[ring.len() - 2], ring[ring.len() - 1]]);
        let area = 0.5 * double_area_xy(&ring);
        let sweep = arc.sweep();
        let bulge = 0.5 * arc.radius() * arc.radius() * (sweep - sweep.sin());
        assert!(area > corners, "the bulge is outward: {area} vs {corners}");
        assert!(
            area < corners + bulge,
            "{area} exceeds the exact {} it is inscribed in",
            corners + bulge
        );
        assert!(
            corners + bulge - area < arc.arc_length() * ChordBudget::DEFAULT.sagitta(),
            "the deficit is more than the budget can account for"
        );
    }

    /// Two faces meeting at one arc must meet at the *same* points, or a shell
    /// that is watertight in the topology has a slit in the mesh. They do because
    /// the curve is always sampled in its own direction and the samples reversed
    /// for a reversed use — never sampled backwards, which would agree only to
    /// within a rounding of the parameterisation.
    #[test]
    fn the_two_uses_of_one_arc_edge_hold_the_same_points() {
        let arc = Arc::new(
            DVec3::ZERO,
            2.0,
            DVec3::X,
            DVec3::Z,
            (0.0, FRAC_PI_2),
            &tol(),
        )
        .expect("a quarter circle");
        let (from, to) = (arc.front(), arc.back());

        let mut topo = Topology::new();
        let name = PersistentName::new(FeatureId::new(1), NameRole::Body);
        let (a, b) = (topo.add_vertex(from, name), topo.add_vertex(to, name));
        let curved = topo
            .add_edge(a, b, Curve::Arc(arc), name)
            .expect("live vertices");
        let chord = topo
            .add_edge(b, a, Curve::Line(Line3::new(to, from)), name)
            .expect("live vertices");
        let front = topo
            .add_loop(vec![
                EdgeUse::new(curved, Orientation::Forward),
                EdgeUse::new(chord, Orientation::Forward),
            ])
            .expect("live edges");
        let back = topo
            .add_loop(vec![
                EdgeUse::new(chord, Orientation::Reversed),
                EdgeUse::new(curved, Orientation::Reversed),
            ])
            .expect("live edges");
        let upper = topo
            .add_face(plane_at(0.0), Orientation::Forward, front, vec![], name)
            .expect("live loop");
        let lower = topo
            .add_face(plane_at(0.0), Orientation::Reversed, back, vec![], name)
            .expect("live loop");

        let one = outer_ring(&topo, upper, ChordBudget::DEFAULT);
        let other = outer_ring(&topo, lower, ChordBudget::DEFAULT);
        // The second loop starts at the same corner and walks the arc the other
        // way, so it is the first with everything after that corner reversed —
        // bit for bit, not to within a tolerance.
        let mirrored: Vec<DVec3> = std::iter::once(one[0])
            .chain(one[1..].iter().rev().copied())
            .collect();
        assert_eq!(other, mirrored);

        let shell = topo.add_shell(vec![upper, lower]).expect("live faces");
        let solid = topo.add_solid(shell, vec![], name).expect("live shell");
        let mesh = mesh_of(&topo, solid, RenderOrigin::ZERO);
        assert_eq!(mesh.vertices.len(), 2 * one.len(), "both faces meshed");
    }

    /// The ceiling bounds the vertex buffer, and an edge that would exceed it is
    /// refused rather than drawn coarser than the budget promises — the same
    /// class of lie as the silent chord `0.5b` refused to draw.
    #[test]
    fn an_edge_that_cannot_meet_its_budget_is_refused_rather_than_drawn_coarse() {
        let (topo, solid, face, _) = arc_segment_face(1.0, 0.0);
        let unmeetable = ChordBudget::new(1.0e-9).expect("positive");

        let error = tessellate_solid_with(&topo, solid, RenderOrigin::ZERO, unmeetable, &tol())
            .expect_err("a nanometre budget wants ~17600 chords on this arc");
        let TessError::CurvedEdge { face: named, .. } = error else {
            panic!("expected a refusal to refine, got {error}");
        };
        assert_eq!(named, face, "the refusal must name the face");
        assert!(format!("{error}").contains("chords"), "{error}");

        // The same refusal reached from model data rather than a caller's budget:
        // a full circle whose circumference outruns the ceiling at the default.
        let vast = Arc::circle(DVec3::ZERO, 6.0e4, DVec3::X, DVec3::Z, &tol()).expect("valid");
        assert_eq!(segment_count(&Curve::Arc(vast), ChordBudget::DEFAULT), None);

        // ... while the default budget meshes the same face without complaint.
        assert!(tessellate_solid(&topo, solid, RenderOrigin::ZERO, &tol()).is_ok());
    }

    /// A budget is a length, and it must be positive: zero asks for an infinite
    /// polyline and the rest cannot be acted on at all. Fail closed, as
    /// `RenderOrigin` does.
    #[test]
    fn a_budget_must_be_a_positive_length() {
        assert!(ChordBudget::new(0.0).is_none());
        assert!(ChordBudget::new(-1.0e-3).is_none());
        assert!(ChordBudget::new(f64::NAN).is_none());
        assert!(ChordBudget::new(f64::INFINITY).is_none());
        assert_eq!(ChordBudget::new(1.0e-3), Some(ChordBudget::DEFAULT));
        assert_eq!(ChordBudget::DEFAULT.sagitta(), 1.0e-3);
    }

    /// Refinement must be invisible to a polygonal model. Every Phase 0 solid is
    /// one, so this is the regression that says `0.5c` changed no existing mesh:
    /// a line's second derivative is zero, so no budget can add a point to it.
    #[test]
    fn a_straight_edged_solid_meshes_identically_at_any_budget() {
        let (topo, solid) = box_prism();
        let plain = mesh_of(&topo, solid, RenderOrigin::ZERO);
        for sagitta in [1.0e-9, 1.0] {
            let budget = ChordBudget::new(sagitta).expect("positive");
            let refined = tessellate_solid_with(&topo, solid, RenderOrigin::ZERO, budget, &tol())
                .expect("a polygonal solid meshes at any budget");
            assert_eq!(refined, plain, "a budget of {sagitta} m moved a polygon");
        }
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

    /// The plane `z = height`, normal `+Z`.
    fn plane_at(height: f64) -> Surface {
        Surface::Plane(
            Plane::new(DVec3::new(0.0, 0.0, height), DVec3::X, DVec3::Y, &tol()).expect("valid"),
        )
    }

    /// A triangular face whose first edge is an arc bulging out of the chord.
    fn arc_edged_solid() -> (Topology, SolidId, FaceId, Arc) {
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
        let (topo, solid, face) = single_face_solid(&corners, curves, plane_at(0.0));
        (topo, solid, face, arc)
    }

    /// A one-face solid whose surface has no usable tangent frame. Only
    /// reachable through a singular transform, since `Plane::new` refuses axes
    /// that do not span a plane.
    fn collapsed_plane_solid() -> (Topology, SolidId, FaceId) {
        let corners = [DVec3::ZERO, DVec3::X, DVec3::Y];
        let collapsed = Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol())
            .expect("valid")
            .transformed(DAffine3::from_scale(DVec3::new(1.0, 0.0, 1.0)));
        assert!(collapsed.is_degenerate(&tol()));
        single_face_solid(&corners, line_ring(&corners), Surface::Plane(collapsed))
    }

    /// A `NaN` frame would otherwise reach the vertex buffer as a `NaN` normal,
    /// which blanks the lighting.
    #[test]
    fn a_face_with_no_usable_frame_is_refused() {
        let (topo, solid, face) = collapsed_plane_solid();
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
        let (topo, solid, face) = single_face_solid(&corners, line_ring(&corners), plane_at(0.0));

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

    // -- F9a: the heightfield face --------------------------------------------

    /// The heightfield-topped solid of `validate.rs`'s fixture block, repeated
    /// here rather than imported: `test_shapes` is a fifth file this row does
    /// not own, and the builder is thirty statements that want to live beside
    /// the volume arithmetic they feed. Same shape, same conventions: a 2×2
    /// pyramid grid over the unit square (centre sample at 1.0, boundary flat
    /// at 0), walls and a base at z = -1, pcurves on the top face's uses.
    ///
    /// Analytic volume: the 1 m³ box plus the pyramid's `⅓ · 1 · 1 = 1/3`.
    fn heightfield_topped_solid() -> (Topology, SolidId) {
        let t = tol();
        let feature = FeatureId::new(1);
        let name = |role: NameRole| PersistentName::new(feature, role);
        let wall = |j: usize| crate::kernel::topo::id::FaceRole::Sweep {
            profile_edge: j as u32,
        };
        let top_role = crate::kernel::topo::id::FaceRole::Cap(crate::kernel::topo::id::CapEnd::End);
        let base_role =
            crate::kernel::topo::id::FaceRole::Cap(crate::kernel::topo::id::CapEnd::Start);

        let grid = crate::kernel::topo::Heightfield::new(
            DVec3::ZERO,
            0.5,
            0.5,
            3,
            3,
            vec![0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0],
        )
        .expect("a 3x3 pyramid");
        let corner = |j: usize| {
            let (x, y) = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)][j];
            DVec3::new(x, y, 0.0)
        };
        let ground = |j: usize| DVec3::new(corner(j).x, corner(j).y, -1.0);

        let mut topo = Topology::new();
        let top_v: Vec<_> = (0..4)
            .map(|j| {
                let role =
                    NameRole::vertex(wall((j + 3) % 4), wall(j), top_role).expect("distinct faces");
                topo.add_vertex(corner(j), name(role))
            })
            .collect();
        let base_v: Vec<_> = (0..4)
            .map(|j| {
                let role = NameRole::vertex(wall((j + 3) % 4), wall(j), base_role)
                    .expect("distinct faces");
                topo.add_vertex(ground(j), name(role))
            })
            .collect();

        let straight = |topo: &Topology, a, b| {
            crate::kernel::topo::Curve::Line(Line3::new(
                topo.vertex(a).expect("just inserted").point(),
                topo.vertex(b).expect("just inserted").point(),
            ))
        };
        let mut top_e = Vec::with_capacity(4);
        let mut base_e = Vec::with_capacity(4);
        let mut side_e = Vec::with_capacity(4);
        for j in 0..4 {
            let next = (j + 1) % 4;
            let role = NameRole::edge(wall(j), top_role).expect("distinct faces");
            let curve = straight(&topo, top_v[j], top_v[next]);
            top_e.push(
                topo.add_edge(top_v[j], top_v[next], curve, name(role))
                    .expect("live vertices"),
            );
            let role = NameRole::edge(wall(j), base_role).expect("distinct faces");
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

        let pcurve = |topo: &Topology, edge: EdgeId, sense: Orientation| {
            let (a, b) = topo.edge(edge).expect("live").vertices(sense);
            let pa = topo.vertex(a).expect("live").point();
            let pb = topo.vertex(b).expect("live").point();
            crate::kernel::topo::PCurve::Line(crate::kernel::geom::Line2::new(
                pa.truncate(),
                pb.truncate(),
            ))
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
                    Plane::new(DVec3::new(0.0, 0.0, -1.0), DVec3::X, DVec3::Y, &t)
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
        let solid = topo
            .add_solid(shell, vec![], name(NameRole::Body))
            .expect("live shell");
        (topo, solid)
    }

    /// **The brief's done-condition:** a solid with a heightfield top face
    /// tessellates to a finite mesh whose signed volume matches the analytic
    /// volume within tolerance — and the fixture validates clean first, so the
    /// mesh cannot be blamed on the topology.
    ///
    /// The mesh volume is measured against the **closed form of the surface
    /// itself**: the volume under a bilinear cell is the mean of its four
    /// corner heights times its area, so the top adds
    /// `Σ (z₁+z₂+z₃+z₄)/4 · dx·dy` = 4 · ¼ · 0.25 = 0.25 m³ to the 1 m³ box.
    /// (A flat-sided pyramid over the square would add ⅓ — a different solid,
    /// and the one a naive reading of the fixture pictures. The grid's own
    /// surface is the bilinear one, and the triangulation's cellwise error
    /// against it cancels on this symmetric fixture to the f32 band.)
    #[test]
    fn a_heightfield_topped_solid_tessellates_to_its_analytic_volume() {
        let (topo, solid) = heightfield_topped_solid();
        assert!(
            validate_solid(&topo, solid, &tol()).is_empty(),
            "the fixture itself is not a valid solid"
        );
        let mesh = mesh_of(&topo, solid, RenderOrigin::ZERO);
        assert!(!mesh.is_empty());
        // 6 faces: 8 triangles of pyramid top, 4×2 of walls, 2 of base = 18.
        assert_eq!(mesh.triangle_count(), 18);
        let analytic = 1.25;
        let measured = f64::from(mesh.signed_volume());
        assert!(
            (measured - analytic).abs() < 1e-5,
            "mesh volume {measured} against the analytic {analytic}"
        );
    }

    /// A heightfield face whose grid the loop only partially covers
    /// tessellates the cells its boundary covers — the conservative whole-cell
    /// rule — and a face covering no cell at all is refused rather than
    /// silently absent from the model.
    #[test]
    fn a_heightfield_face_tessellates_only_the_cells_its_loop_covers() {
        let (mut topo, solid) = heightfield_topped_solid();
        let full = mesh_of(&topo, solid, RenderOrigin::ZERO);
        assert_eq!(full.triangle_count(), 18);

        // Shrink the top loop to the south-west quarter: one cell's boundary
        // (0,0)-(0.5,0)-(0.5,0.5)-(0,0.5), hugging the surface (flat there),
        // with pcurves recorded as the contract wants. New edges and vertices,
        // so the rest of the solid is untouched; the top face is rebuilt on
        // the new loop and swapped into the shell.
        let feature = FeatureId::new(9);
        let name = |role: NameRole| PersistentName::new(feature, role);
        let top_role = crate::kernel::topo::id::FaceRole::Cap(crate::kernel::topo::id::CapEnd::End);
        let quarter = [
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(0.5, 0.0, 0.0),
            DVec3::new(0.5, 0.5, 0.0),
            DVec3::new(0.0, 0.5, 0.0),
        ];
        // Vertices named of the top face alone three times over — a real
        // producer would mint the generating set; a fixture asserting cell
        // coverage needs only live handles, and `NameAdjacencyMismatch` is not
        // under test here.
        let role = NameRole::Face(top_role);
        let vs: Vec<_> = quarter
            .iter()
            .map(|&p| topo.add_vertex(p, name(role)))
            .collect();
        let mut es = Vec::with_capacity(4);
        for j in 0..4 {
            let k = (j + 1) % 4;
            let curve = crate::kernel::topo::Curve::Line(Line3::new(quarter[j], quarter[k]));
            es.push(
                topo.add_edge(vs[j], vs[k], curve, name(role))
                    .expect("live vertices"),
            );
        }
        let uses: Vec<EdgeUse> = (0..4)
            .map(|j| {
                EdgeUse::with_pcurve(
                    es[j],
                    Orientation::Forward,
                    crate::kernel::topo::PCurve::Line(crate::kernel::geom::Line2::new(
                        quarter[j].truncate(),
                        quarter[(j + 1) % 4].truncate(),
                    )),
                )
            })
            .collect();
        let loop_id = topo.add_loop(uses).expect("live edges");
        let old_top = topo_first_face(&topo, solid);
        let old = topo.face(old_top).expect("live");
        let shrunk = topo
            .add_face(
                old.surface().clone(),
                Orientation::Forward,
                loop_id,
                vec![],
                old.name(),
            )
            .expect("live loop");
        let shell = topo.solid(solid).expect("live").outer();
        let swapped: Vec<FaceId> = topo
            .shell(shell)
            .expect("live")
            .faces()
            .iter()
            .map(|&f| if f == old_top { shrunk } else { f })
            .collect();
        let shell = topo.add_shell(swapped).expect("live faces");
        let solid = topo
            .add_solid(shell, vec![], name(NameRole::Body))
            .expect("live shell");

        // One cell covered: 2 triangles of top (the rest of the mesh is
        // unchanged). The mesh no longer closes — the walls still meet the
        // old boundary — and this test asserts the *cell* rule, not volume.
        let mesh = mesh_of(&topo, solid, RenderOrigin::ZERO);
        assert_eq!(mesh.triangle_count(), 18 - 8 + 2);
    }
}
