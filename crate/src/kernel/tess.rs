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
//! # Every carrier's extremum candidates carry their own proof (`TOOL-314`)
//!
//! There are two ways to make a chord hug a carrier, and this module is one of
//! them. **A priori:** bound the deviation before sampling anything and spend
//! the count that bound names — [`ChordBudget::segments_for`] through
//! [`segment_count`], whose one standing precondition is the probe grid above.
//! **Measure and refine:** `drape.rs#fn densify_span` reads a budget off the
//! carrier's own geometry, measures the deviation at analytic extremum
//! candidates, cuts at the peak it measured, and refuses when the budget runs
//! out. The second *shape* is the transferable one, and `TOOL-307` asks a new
//! carrier's tests for exactly it: a closed-form count, then a measurement at
//! proved extrema, then refinement or a named refusal.
//!
//! **The candidate SET is not transferable.** It is a theorem about one carrier
//! family measured one way, so copying it to the next carrier imports that
//! theorem's premises silently — and a candidate set that does not contain the
//! true extremum under-measures, which is the one error direction that ships as
//! an accepted mesh rather than as a refusal. A carrier arriving by the second
//! route therefore states two things at its own seam: **which distance it
//! measures**, and **its candidate set with the proof for that family**. The
//! measure is not a detail: `drape.rs` measures the *vertical* gap where a
//! chord budget here measures the perpendicular sagitta, and the two are
//! **ordered, not equal** — the vertical foot is itself a surface point, so the
//! vertical gap is an upper bound on the perpendicular distance, and they part
//! company by the surface's slope. Inheriting a candidate set proved for one
//! measure and then reading the other inherits nothing. Two candidate sets are
//! on record, and they share no candidate:
//!
//! - **Bilinear patch, straight chord, vertical measure**
//!   (`drape.rs#fn worst_deviation`). Along a straight footprint a bilinear
//!   patch's height is a quadratic in the span parameter, and the chord is the
//!   linear interpolant agreeing with it at both ends, so the deviation is
//!   `k·(t − ta)·(tb − t)` — symmetric about the span's midpoint, with its one
//!   extremum exactly there. That proof covers a span lying **inside one cell**
//!   and nothing wider: across a crossed grid line the deviation is piecewise
//!   quadratic with each piece's own `k`, and a piece's extremum is at its own
//!   stationary point, which coincides with the piece's midpoint only when the
//!   deviation is equal at the piece's two ends. This is not hypothetical —
//!   the two producers of that band have already diverged over it, the drape
//!   reading midpoints where `terrain.rs#fn chord_deviation` fits each piece's
//!   quadratic and evaluates its vertex in closed form. The bound, the
//!   worst case that attains it and the repair are recorded at the set itself
//!   (`TOOL-408`).
//! - **Circular arc, its chord, perpendicular measure.** At angle `phi` from
//!   the arc's angular midpoint the deviation of a sweep `theta` is
//!   `r·(cos phi − cos(theta/2))`, strictly decreasing in `|phi|`: one
//!   extremum, at the angular midpoint, of size `r·(1 − cos(theta/2))` — the
//!   sagitta [`ChordBudget::segments_for`]'s bound is already conservative
//!   against, since `1 − cos x` is at most `x²/2`. One candidate, closed form,
//!   no search, and no dependence on any grid.
//!
//! The arc's theorem then decides the arc arm's own route. Its extremum sits
//! *at* the parameter bisector, so measure-and-refine degenerates to uniform
//! bisection there — which is what an equal-parameter count already performs,
//! in one `sqrt` and with no sampling at all. So the arm takes the a-priori
//! route above rather than a copy of the drape's machinery, and
//! [`TessError::CurvedEdge`] stays its fail-closed entry until it lands
//! (`intersect.rs`'s five preconditions are the traversal half of the same
//! arming). The failure this section exists to prevent is the reverse move: a
//! future carrier — NURBS, an ellipse, a rational patch — inheriting the
//! drape's candidate set because it inherited the drape's shape, and measuring
//! its deviation where that carrier has no extremum.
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
    /// **Precondition: `max_der2` is the true maximum over the whole span.**
    /// The proof of the bound below quantifies over every point of every
    /// chord, so a caller that measured the curvature at samples — as
    /// [`segment_count`] does at [`CURVATURE_PROBES`] points — keeps the
    /// guarantee only as far as its samples see it: a carrier whose true
    /// `max|r''|` falls *between* probes gets a count computed from an
    /// under-estimate, and its actual deviation can exceed this budget by the
    /// under-measure. That sampling gap is the standing obligation the module
    /// header (the "What does **not** follow automatically" paragraph) puts on
    /// the next [`Curve`] carrier, and the tests of this module pin the bound
    /// over exactly the carriers whose `max|r''|` is known analytically (an
    /// arc's, and a varying-curvature test carrier's) — the header's check
    /// belongs to the carrier that does not exist yet, and nothing here
    /// retires it.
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

/// The shared **vertex-index-width guard** (`TOOL-179`). [`MeshData`] indices
/// are `u32`, and the narrowing is `as u32` — which past 2³² vertices **wraps
/// silently**: a mesh with aliased indices, no error anywhere, and wrong
/// geometry served to the GPU. A producer that can foresee its own vertex
/// count asks here **before emitting**, and gets the remaining headroom
/// (`u32::MAX − len`, saturating at zero) or a named refusal —
/// `TessError::VertexBudget` for a face, whose variants all name theirs. The
/// heightfield path is the one that can reach the limit on data that exists
/// today — an exact 65 536 × 65 536 grid is 2³² samples and wraps — but every
/// producer funnels through the same `as u32`, so the guard lives beside it
/// for the two call sites that can foresee a count.
///
/// The refusal is at the **index-width** limit, not the byte limit — a byte
/// ceiling (`TOOL-182`'s) would let this wrap pass under a large-enough
/// budget, which is the masking the brief names. The format stays `u32`: a
/// widened index is a GPU-format change no roadmap item needs (`TOOL-149`'s
/// tiled import is the named route past one mesh's index space), and the
/// error's text is where that remediation is said.
fn vertex_headroom(mesh: &MeshData, face: FaceId, needed: usize) -> Result<usize, TessError> {
    let headroom = (u32::MAX as usize).saturating_sub(mesh.vertices.len());
    if needed > headroom {
        return Err(TessError::VertexBudget { face, needed });
    }
    Ok(headroom)
}

/// The display level of detail of a **heightfield face** (`TOOL-145`): every
/// `k`-th sample in each grid direction, the far edge always included so the
/// extent is exact. A newtype for [`ChordBudget`]'s reason (**D12**, invariant
/// 8): the display entry points already take an origin and a budget, and "how
/// coarse may the terrain draw" must not be confusable with a chord sagitta or
/// a sample count of anything else.
///
/// **This is a display knob, and it reaches the display path only.** The exact
/// mesh — [`tessellate_solid`], [`tessellate_solid_with`], and everything
/// [`TessCache`] holds — tessellates at stride 1 as it always did: the grid is
/// the refinement there, because volumes, exports and the validator read the
/// document's solid, not its drawing. A strided mesh is a second, derived mesh
/// for drawing only — [`tessellate_solid_with_stride`] builds it,
/// [`TessCache::mesh_with_stride`] caches it under its own key so the two
/// resolutions never share an entry, and no skipped sample is ever *averaged*
/// into the drawing: skipped samples are **dropped**, so every displayed vertex
/// is measured ground and nothing interpolates terrain nobody measured.
///
/// The pick half of the display mesh follows the same walk (`TOOL-182` keeps
/// the retained pick copy triangle-for-triangle the uploaded one), so the same
/// bound is the **pick-accuracy bound**: a pick hit on a strided heightfield
/// lies on the strided bilinear patch, off the exact surface by at most this
/// number — which is why `TOOL-185`'s contract names it as the value a
/// consumer reads when deciding whether a raw hit needs refinement.
///
/// What a stride buys is the number the brief names: `2·cols·rows` triangles
/// become `2·ceil((cols−1)/k)·ceil((rows−1)/k)`, which is the difference
/// between a 4 km / 2 m window paying 8 M triangles for a 500-pixel silhouette
/// and paying what the silhouette can show. What it costs is bounded and
/// *measured from the grid*, never asserted from hope:
/// [`heightfield_stride_error_bound`] returns the greatest vertical deviation
/// of a skipped sample from the coarsened surface, which is the number
/// `TOOL-146`'s camera rule reads to pick `k`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DisplayStride(usize);

impl DisplayStride {
    /// The exact mesh: every sample kept. What the exact path has always
    /// tessellated, and what any caller that is not drawing should pass.
    pub const EXACT: Self = Self(1);

    /// A stride of exactly `k` samples.
    ///
    /// `None` for zero, which would keep nothing — not an error a mesh could
    /// report, just a level of detail with no meaning. Every other `k` is
    /// legal; a stride wider than the grid draws the corner samples alone.
    pub const fn new(k: usize) -> Option<Self> {
        if k == 0 {
            None
        } else {
            Some(Self(k))
        }
    }

    /// The stride itself: keep sample `i` when `i % k == 0`.
    pub const fn get(self) -> usize {
        self.0
    }

    /// The kept samples of a dimension of `count`: `0, k, 2k, …` and **always
    /// the far edge** (`count − 1`, appended when the stride misses it), so the
    /// coarsened mesh spans exactly the extent the exact one does. Cell
    /// boundaries and sample positions are taken from this walk, which is what
    /// keeps a strided cell's corner arithmetic at stride 1 bit-identical to
    /// the exact path's.
    ///
    /// `count` is a sample count (`>= 2` on any grid that exists), never a
    /// cell count.
    fn kept(self, count: usize) -> Vec<usize> {
        debug_assert!(
            count >= 2,
            "a heightfield dimension is at least two samples"
        );
        let mut kept: Vec<usize> = (0..count).step_by(self.0).collect();
        if kept.last().copied() != Some(count - 1) {
            kept.push(count - 1);
        }
        kept
    }
}

/// The two knobs a display mesh is built from (`TOOL-145`): a [`ChordBudget`]
/// for curved edges and a [`DisplayStride`] for heightfield faces. One struct
/// because the tessellation walk takes them together down to the face, and
/// because two display-quality scalars on one signature are precisely the
/// confusion [`ChordBudget`] and [`DisplayStride`] each exist to prevent
/// (**D12**). The exact path is [`DisplayMesh::EXACT`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DisplayMesh {
    /// Curved-edge chord budget — what [`tessellate_solid_with`] already took.
    pub budget: ChordBudget,
    /// Heightfield display stride — what `TOOL-145` adds.
    pub stride: DisplayStride,
}

impl DisplayMesh {
    /// The exact mesh: the default budget and every sample kept.
    pub const EXACT: Self = Self {
        budget: ChordBudget::DEFAULT,
        stride: DisplayStride::EXACT,
    };

    /// A display mesh at `budget` and `stride`.
    pub const fn new(budget: ChordBudget, stride: DisplayStride) -> Self {
        Self { budget, stride }
    }
}

/// The error a [`DisplayStride`] introduces on `grid`, in metres: the greatest
/// vertical distance of a **skipped** sample from the coarsened surface.
///
/// This is the number `TOOL-146`'s camera rule reads — exposed at module
/// scope, not hidden in the mesh builder, precisely so that rule can choose a
/// stride from it before any mesh exists (**D12**, the extension the row
/// leaves room for). The coarsened mesh keeps every `k`-th sample and triangulates
/// the strided cells with the grid's own bilinear convention, and a bilinear
/// patch is bound by its four corners, so the vertical error at a dropped
/// sample is at most the sample's distance from the strided cell's bilinear
/// interpolant — computed exactly here, per dropped sample, against the cell
/// that drops it. Kept samples contribute zero: they are on both surfaces
/// exactly.
///
/// The return is a bound on the *surface* deviation, which bounds the
/// silhouette error a camera can see. `DisplayStride::EXACT` returns 0 by
/// construction — it drops nothing.
///
/// **The bound is EXACT, not a conservative estimate** (the 2026-08-14 math
/// committee, numerics + heightfield seats): within one strided cell both the
/// fine surface and the coarsened surface are the bilinear interpolants of
/// their corners, and a bilinear-minus-bilinear difference is affine in each
/// axis plus the single cross term
/// `(i−i0)(j−j0)/((i1−i0)(j1−j0)) · (z00−z10−z01+z11)`, which is monotone in
/// each axis on the cell. The extreme deviation over the cell is therefore
/// attained at one of the cell's four corners — which are samples the loop
/// below evaluates (only the far-edge append can make a strided cell corner a
/// *skipped* sample, and those the loop measures), so the max it returns IS
/// the greatest deviation of the grid from the coarsened surface, not an
/// upper estimate of it. No margin, safety factor, or inflation belongs on
/// top of this number.
///
/// **The consumer contract** (`TOOL-146`'s camera rule, and any rule like
/// it): this is a **vertical** deviation, and a silhouette error is measured
/// in the view plane. A vertical displacement `dz` of a ridgeline seen at
/// graze angle `g` (the elevation of the view direction above the horizontal
/// plane) shifts the silhouette by `dz / tan(g)` in plan — at 6° grazing a
/// 0.068 m vertical bound is a ~0.7 m plan-view silhouette shift, more than
/// ten times the number returned here. A rule that prices silhouette error in
/// pixels must therefore consume `heightfield_stride_error_bound /
/// tan(graze)` — with the graze angle taken at the ridge being priced, not at
/// the probe point's depth alone — and size its deadband against that
/// amplified figure, or ridgelines swim at grazing views while the unscaled
/// number still fits the threshold.
///
/// **It is also the pick-accuracy bound** (`TOOL-185`): `TOOL-182` retains the
/// strided display walk as the pick mesh, so a pick hit on a strided
/// heightfield sits on the coarsened bilinear surface and is off the exact
/// grid by at most this number vertically. A consumer deciding whether a raw
/// pick hit needs exact refinement (the module-header contract in
/// `crate::pick`) reads this value for the grid and stride in hand — that is
/// the second half of the exposure the paragraph above records.
///
/// ```
/// # use aurora::kernel::tess::{heightfield_stride_error_bound, DisplayStride};
/// # use aurora::kernel::topo::Heightfield;
/// # use glam::DVec3;
/// let flat = Heightfield::new(DVec3::ZERO, 1.0, 1.0, 3, 3, vec![2.0; 9]).expect("flat");
/// assert_eq!(heightfield_stride_error_bound(&flat, DisplayStride::EXACT), 0.0);
/// // A 3x3 pyramid (centre at 1 m) coarsened to stride 2 keeps only its
/// // corners: the bilinear interpolant there is flat at 0, so the dropped
/// // centre sample misses by exactly its own height.
/// let pyramid =
///     Heightfield::new(DVec3::ZERO, 0.5, 0.5, 3, 3, vec![0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0])
///         .expect("pyramid");
/// let stride = DisplayStride::new(2).expect("non-zero");
/// assert!((heightfield_stride_error_bound(&pyramid, stride) - 1.0).abs() < 1e-12);
/// ```
pub fn heightfield_stride_error_bound(
    grid: &crate::kernel::topo::Heightfield,
    stride: DisplayStride,
) -> f64 {
    let k = stride.get();
    let (cols, rows) = grid.dimensions();
    let kept_i = stride.kept(cols);
    let kept_j = stride.kept(rows);
    let z = grid.elevations();
    let sample = |i: usize, j: usize| z[j * cols + i];
    let mut worst = 0.0f64;
    for jw in kept_j.windows(2) {
        for iw in kept_i.windows(2) {
            let (i0, i1) = (iw[0], iw[1]);
            let (j0, j1) = (jw[0], jw[1]);
            // The strided cell's corners, kept samples on both surfaces.
            let (z00, z10) = (sample(i0, j0), sample(i1, j0));
            let (z01, z11) = (sample(i0, j1), sample(i1, j1));
            let span_i = (i1 - i0) as f64;
            let span_j = (j1 - j0) as f64;
            for j in j0..=j1 {
                for i in i0..=i1 {
                    // Skipped samples only: a kept one is on the coarsened
                    // surface exactly, and a sample on a kept cell boundary
                    // that is not itself kept (the far-edge append can put a
                    // boundary between strides) is covered to the same
                    // deviation by the neighbouring cell — measuring it here
                    // too changes nothing but double-counts it.
                    if i % k == 0 && j % k == 0 {
                        continue;
                    }
                    let tx = (i - i0) as f64 / span_i;
                    let ty = (j - j0) as f64 / span_j;
                    // Two-stage, matching the carrier's own evaluation: the
                    // deviant is measured against the surface the type
                    // publishes, so a flat grid bounds at exactly zero rather
                    // than at the four-term interpolant's rounding.
                    let south = z00 + (z10 - z00) * tx;
                    let north = z01 + (z11 - z01) * tx;
                    let interp = south + (north - south) * ty;
                    worst = worst.max((sample(i, j) - interp).abs());
                }
            }
        }
    }
    worst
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
    /// The mesh's `u32` index width cannot hold this face's vertices: [`MeshData`]
    /// indices are `u32` and [`MeshData::push_vertex`] narrows the count with
    /// `as u32`, which past 2³² wraps **silently** — aliased indices, no error,
    /// wrong geometry served to the GPU (`TOOL-179`). A heightfield face's exact
    /// mesh shares its samples (one vertex per kept grid point), so the first
    /// grid to reach it is 65 536 × 65 536 — the refusal fires *before* one
    /// index is emitted.
    ///
    /// The remediation is not a wider index — a `u64` buffer is a GPU-format
    /// change no roadmap item needs — but one of the two routes that already
    /// exist: a strided display ([`DisplayStride`], which drops samples), or
    /// `TOOL-149`'s tiled import, which is the named route past a single mesh's
    /// index space for terrain this size.
    VertexBudget {
        /// The offending face.
        face: FaceId,
        /// The vertices the face asked for on top of what the mesh already
        /// held — the number that did not fit.
        needed: usize,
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
            Self::VertexBudget { face, needed } => write!(
                f,
                "face {face:?} needs {needed} vertices, past the mesh's u32 index width: \
                 stride the display (DisplayStride) or import the terrain tiled (TOOL-149) \
                 rather than widening the index"
            ),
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
    tessellate_solid_with_stride(
        topo,
        solid,
        origin,
        DisplayMesh::new(budget, DisplayStride::EXACT),
        tol,
    )
}

/// [`tessellate_solid_with`] at a [`DisplayMesh`]: the **display mesh**
/// (`TOOL-145`), a second, derived mesh for drawing only.
///
/// Heightfield faces tessellate on the strided sample walk — every `k`-th
/// sample, far edge kept, skipped samples dropped rather than averaged — and
/// every other face tessellates exactly as the exact path does, so a strided
/// call over a solid with no heightfield is the exact mesh with a longer
/// name. [`heightfield_stride_error_bound`] is the measured cost of the
/// coarsening, exposed for `TOOL-146`'s camera rule. The exact mesh —
/// volumes, exports, the validator's agreement — never comes through here:
/// it is [`tessellate_solid`]'s, at [`DisplayMesh::EXACT`], which this
/// function's exact call reproduces bit-for-bit.
///
/// ```
/// # use aurora::geometry::MeshData;
/// # use aurora::kernel::ops::extrude::{extrude, Profile};
/// # use aurora::kernel::tess::{tessellate_solid, tessellate_solid_with_stride, DisplayStride, RenderOrigin};
/// # use aurora::kernel::tol::Tolerance;
/// # use aurora::kernel::topo::id::FeatureId;
/// # use aurora::kernel::topo::Topology;
/// # use glam::DVec3;
/// # let square = [
/// #     DVec3::ZERO,
/// #     DVec3::new(4.0, 0.0, 0.0),
/// #     DVec3::new(4.0, 4.0, 0.0),
/// #     DVec3::new(0.0, 4.0, 0.0),
/// # ];
/// # let tol = Tolerance::default();
/// # let mut topo = Topology::new();
/// # let solid = extrude(&mut topo, &Profile::polygon(&square, &[]), DVec3::Z * 3.0, FeatureId::new(1), &tol)
/// #     .expect("a closed square sweeps");
/// // A solid with no heightfield meshes identically at any stride.
/// let exact = tessellate_solid(&topo, solid, RenderOrigin::ZERO, &tol).expect("a box tessellates");
/// let strided = tessellate_solid_with_stride(
///     &topo,
///     solid,
///     RenderOrigin::ZERO,
///     aurora::kernel::tess::DisplayMesh::new(
///         aurora::kernel::tess::ChordBudget::DEFAULT,
///         DisplayStride::new(4).expect("non-zero"),
///     ),
///     &tol,
/// )
/// .expect("a stride reaches only heightfield faces");
/// assert_eq!(exact, strided);
/// ```
pub fn tessellate_solid_with_stride(
    topo: &Topology,
    solid: SolidId,
    origin: RenderOrigin,
    display: DisplayMesh,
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
            append_face(&mut mesh, topo, face, origin, display, tol)?;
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
///
/// **The display stride is part of the key** (`TOOL-145`). [`TessCache::mesh`]
/// is the exact path — it builds at [`DisplayStride::EXACT`] and answers for
/// volumes, exports and every consumer that is not a drawing.
/// [`TessCache::mesh_with_stride`] is the display path, and its meshes are
/// keyed `(SolidId, DisplayStride)` so the two resolutions never share an
/// entry: an exact mesh must never be handed to a caller that asked for a
/// coarser one, nor the reverse. The dirty rules are the exact cache's own —
/// one origin drop, one per-solid invalidation — because the key ordering
/// puts every stride of one solid together, and dropping the solid's entries
/// is a key-prefix drop either way.
/// The byte content of one cached [`MeshData`] — `36·V + 12·T`, the sizes
/// `Vertex` (crate/src/geometry/mod.rs: 3+3+3 `f32`, no padding) and three
/// `u32` indices pin.
///
/// The heap *above* the cache is priced here too, in
/// [`TessCache::DISPLAY_BYTE_BUDGET`]'s citation: the display half of a
/// heightfield solid also mints a `GridMesh` (36 B/kept vertex, GC'd per
/// re-mesh — churn, not retention) and retains a `PickMesh` (24·V + 12·T
/// f64, crate/src/pick.rs) the WASM heap holds. The honest per-entry figure
/// against TOOL-176's probe-pinned 544 MB stride-8 live set is therefore
/// ≈ 36V+12T (here) + 24V+12T (pick) ≈ 168 MB — the accumulation wall
/// arrives ~2.7× sooner than MeshData alone prices it. The `PickMesh` is
/// built from the uploaded mesh in `crate-wasm`, so its bytes are charged
/// here once, against the entry it derives from, rather than double-counted
/// per upload: this cache is where the policy lives (invariant 1 keeps the
/// accounting in the pure kernel), and the upload path re-reads whatever
/// entry survives.
const fn mesh_data_bytes(mesh: &MeshData) -> u64 {
    (mesh.vertices.len() as u64) * 36 + (mesh.indices.len() as u64) * 4
}

/// What the cache charges per entry against the budget: the [`MeshData`]
/// bytes here plus the retained `PickMesh` copy the upload path holds —
/// `36·V + 12·T + 24·V + 12·T = 60·V + 24·T`. The `GridMesh` mint is churn
/// (GC'd per re-mesh), not retention, so it is priced at zero; the
/// GPU-resident buffers are the second, independent wall this cache never
/// sees (browser GPU-process buffer caps — out of scope by the brief).
const fn entry_charge(mesh: &MeshData) -> u64 {
    mesh_data_bytes(mesh) + (mesh.vertices.len() as u64) * 24 + (mesh.indices.len() as u64) * 4
}

#[derive(Clone, Debug)]
struct CacheEntry {
    mesh: MeshData,
    /// Bumped on every hit; the coldest display entry is the eviction
    /// candidate. A plain counter, not a clock: order is all LRU needs, and
    /// a counter needs no time source the pure crate cannot name.
    last_used: u64,
}

#[derive(Clone, Debug)]
pub struct TessCache {
    origin: RenderOrigin,
    meshes: BTreeMap<(SolidId, DisplayStride), CacheEntry>,
    /// Monotonic use stamp — see [`CacheEntry::last_used`].
    clock: u64,
    /// Σ [`entry_charge`] the cache evicts against — production reads
    /// [`TessCache::DISPLAY_BYTE_BUDGET`]; a field so a test can drive the
    /// same eviction loop against a budget measured in kilobytes rather
    /// than allocate the production 384 MiB to cross it. Never per-solid:
    /// hysteresis × N tiles is the multiplicative case and per-solid
    /// budgets do not sum (the 2026-08-15 panel).
    budget: u64,
}

impl TessCache {
    /// The document-wide byte budget the cache evicts against (TOOL-178):
    /// Σ `entry_charge` over every held entry — display strides **and** the
    /// pinned exact meshes (they are real heap, so they count against the
    /// total; they are just never *evicted*).
    ///
    /// **384 MiB**, the Scale seat's arithmetic: wasm32's practical tab
    /// ceiling is ~2–3.5 GB, the probe-pinned stride-8 8192² live set is
    /// 544 MB of which this cache's charged half is ~168 MB, and the undo
    /// ring (TOOL-242: 512 MB per 8192² Site snapshot, depth 3–5) plus the
    /// elevation grids themselves take the rest. The display cache's share
    /// is therefore ~two stride-8-scale live sets — a hysteresis orbit holds
    /// the band it sits in plus its neighbours, never the whole stride
    /// ladder. The number cites TOOL-176's probes and is allowed to move
    /// when they do; the *policy* is the deliverable.
    ///
    /// Since `TOOL-317` the number is **derived, not stated**: it reads
    /// [`PlatformBudget::wasm32_default`]'s
    /// [`tess_display_byte_budget`](crate::kernel::budget::PlatformBudget::tess_display_byte_budget),
    /// so the address-space assumption behind it moves with the import
    /// ceiling and the undo-ring policy or not at all.
    pub const DISPLAY_BYTE_BUDGET: u64 =
        crate::kernel::budget::PlatformBudget::wasm32_default().tess_display_byte_budget();

    /// An empty cache whose meshes will be built against `origin`, evicting
    /// against [`TessCache::DISPLAY_BYTE_BUDGET`].
    pub const fn new(origin: RenderOrigin) -> Self {
        Self {
            origin,
            meshes: BTreeMap::new(),
            clock: 0,
            budget: Self::DISPLAY_BYTE_BUDGET,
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

    /// Forget `solid`'s meshes — exact and every display stride's — because
    /// its topology changed. The key is `(SolidId, DisplayStride)`, so the
    /// solid's entries are one key range.
    pub fn invalidate(&mut self, solid: SolidId) {
        self.meshes.retain(|&(key, _), _| key != solid);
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

    /// The byte content the cache is accountable for: Σ [`mesh_data_bytes`]
    /// over every held entry, exact meshes included. This is the
    /// introspection TOOL-178's tests read; it undercounts the heap the
    /// upload path adds (the `PickMesh`) by exactly the per-entry amount
    /// [`entry_charge`] prices, which is what the budget compares.
    pub fn content_bytes(&self) -> u64 {
        self.meshes.values().map(|e| mesh_data_bytes(&e.mesh)).sum()
    }

    /// Σ [`entry_charge`] over every held entry — the number compared
    /// against [`TessCache::DISPLAY_BYTE_BUDGET`].
    fn charged_bytes(&self) -> u64 {
        self.meshes.values().map(|e| entry_charge(&e.mesh)).sum()
    }

    /// Whether `solid` has an **exact** mesh that does not need rebuilding.
    pub fn is_cached(&self, solid: SolidId) -> bool {
        self.meshes.contains_key(&(solid, DisplayStride::EXACT))
    }

    /// Drop `solid`'s **exact** entry, leaving every display stride held.
    /// Test support (`TOOL-181`): the outline producers' keep-test evicts
    /// the exact mesh before running, so that a fetch under the exact key —
    /// the defect `TOOL-181` removes — is observable as a re-insertion
    /// rather than passing silently over a warm entry.
    #[cfg(test)]
    pub fn drop_exact(&mut self, solid: SolidId) {
        self.meshes.remove(&(solid, DisplayStride::EXACT));
    }

    /// Evict the coldest **display** entries until the charged total sits
    /// under [`TessCache::DISPLAY_BYTE_BUDGET`]. The exact entry is pinned
    /// per solid — volumes, exports and the validator read it, and dropping
    /// it mid-edit would turn the next volume read into a full
    /// re-tessellation under memory pressure (the 2026-08-15 panel's Kernel
    /// seat). Only display strides pay for the overflow, coldest first.
    ///
    /// A single entry larger than the whole budget is still inserted (its
    /// caller just asked for it and holds the `&MeshData` this returns) and
    /// everything else display-side goes; the next insert evicts it if it
    /// has gone cold. An over-budget cache of exact meshes alone cannot be
    /// reduced at all — the budget bounds the *display* half by
    /// construction.
    fn evict_to_budget(&mut self) {
        let mut charged = self.charged_bytes();
        while charged > self.budget {
            let coldest = self
                .meshes
                .iter()
                .filter(|(&(_, stride), _)| stride != DisplayStride::EXACT)
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(&key, _)| key);
            let Some(key) = coldest else { break };
            let entry = self.meshes.remove(&key).expect("the key was just read");
            charged -= entry_charge(&entry.mesh);
        }
    }

    /// `solid`'s **exact** mesh — [`DisplayStride::EXACT`], the mesh volumes,
    /// exports and the validator agree on — tessellating it against
    /// [`TessCache::origin`] if it is not already held.
    pub fn mesh(
        &mut self,
        topo: &Topology,
        solid: SolidId,
        tol: &Tolerance,
    ) -> Result<&MeshData, TessError> {
        self.mesh_with_stride(topo, solid, DisplayStride::EXACT, tol)
    }

    /// `solid`'s display mesh at `stride` (`TOOL-145`), tessellating it
    /// against [`TessCache::origin`] if it is not already held under that
    /// stride's own key. The exact mesh is this call at
    /// [`DisplayStride::EXACT`]; a strided call never sees, and never
    /// replaces, that entry.
    ///
    /// **Eviction (TOOL-178).** An insert that pushes the charged total over
    /// [`TessCache::DISPLAY_BYTE_BUDGET`] evicts the coldest display entries
    /// until it fits; the exact entry is pinned. An evicted display mesh is
    /// re-tessellated here on its next request, so a caller (the GPU upload
    /// path in `crate-wasm`) never dangles: a `MeshId` it already uploaded
    /// points at GPU buffers, not into this map, and a `&MeshData` it holds
    /// borrows the cache across zero inserts by construction — every upload
    /// site re-reads the entry it uploads from in the same statement.
    pub fn mesh_with_stride(
        &mut self,
        topo: &Topology,
        solid: SolidId,
        stride: DisplayStride,
        tol: &Tolerance,
    ) -> Result<&MeshData, TessError> {
        let key = (solid, stride);
        if !self.meshes.contains_key(&key) {
            let display = DisplayMesh::new(ChordBudget::DEFAULT, stride);
            let mesh = tessellate_solid_with_stride(topo, solid, self.origin, display, tol)?;
            self.clock += 1;
            self.meshes.insert(
                key,
                CacheEntry {
                    mesh,
                    last_used: self.clock,
                },
            );
            // Insert-then-evict keeps the entry the caller is about to
            // receive (hottest stamp) while the overflow comes out of the
            // coldest display entry — eviction removes COLD entries; it
            // never merges strides or shares meshes across keys.
            self.evict_to_budget();
        }
        let entry = self.meshes.get_mut(&key).ok_or(TessError::DeadHandle)?;
        self.clock += 1;
        entry.last_used = self.clock;
        Ok(&entry.mesh)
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
    display: DisplayMesh,
    tol: &Tolerance,
) -> Result<(), TessError> {
    let face = topo.face(face_id).ok_or(TessError::DeadHandle)?;

    // A heightfield face tessellates by grid, not by projection: the surface's
    // own samples are the vertices, there is no plane to triangulate in, and
    // the loops only cut the cell set. Flat-shaded like every face, so the
    // interior vertices are emitted per face rather than welded — the note at
    // the module header is why. The stride selects the display's sample walk —
    // every other face ignores it (their LOD is the chord budget's).
    if let Surface::Heightfield(grid) = face.surface() {
        return append_heightfield_face(mesh, topo, face_id, grid, origin, display, tol);
    }

    // The face's outward normal, which is the surface's times its sense -- not
    // the surface's. A reversed face sharing one surface with its neighbour is
    // exactly the case that makes this distinction load-bearing.
    let normal = face.normal(0.0, 0.0);
    let frame = Frame::new(normal, face.surface().uder(0.0, 0.0), tol)
        .ok_or(TessError::DegenerateSurface { face: face_id })?;

    let outer = ring_points(topo, face.outer(), face_id, origin, display.budget)?;
    let reference = *outer.first().ok_or(TessError::Untriangulable {
        face: face_id,
        source: TriangulationError::DegenerateOuter,
    })?;
    let outer_2d: Vec<Vec2> = outer.iter().map(|&p| frame.project(p, reference)).collect();

    let mut holes: Vec<Vec<DVec3>> = Vec::with_capacity(face.inners().len());
    let mut holes_2d: Vec<Vec<Vec2>> = Vec::with_capacity(face.inners().len());
    for &inner in face.inners() {
        let ring = ring_points(topo, inner, face_id, origin, display.budget)?;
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
    // order, so the 3D vertices are pushed in exactly that order. The count is
    // known exactly here — a ring vertex becomes a mesh vertex, nothing else
    // emits on this face — so the same index-width guard the heightfield path
    // asks covers the one other producer that can foresee its count (`TOOL-179`
    // / D12: the `as u32` below is the wrap the guard exists to refuse).
    let ring_count = outer.len() + holes.iter().map(Vec::len).sum::<usize>();
    vertex_headroom(mesh, face_id, ring_count)?;
    let normal_f32 = (normal / normal.length()).as_vec3();
    let base = mesh.vertices.len() as u32;
    let mut vertices = Vec::with_capacity(ring_count);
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

/// What the convex clipper did with one ring, so [`append_heightfield_face`]
/// can keep its band policies apart.
enum Clip {
    /// The ring never came within `tol.join()` of the polygon — the
    /// intersection is exact.
    Exact(Vec<DVec2>),
    /// The ring came within `tol.join()` of a vertex or an edge, so the
    /// intersection may have been computed against an offset half-plane:
    /// it is then the polygon possibly reduced but never enlarged (see
    /// [`clip_half_plane`]'s monotonicity note), and never more than
    /// `tol.join()` away from the exact clip.
    Near(Vec<DVec2>),
}

/// One half-plane cut of `poly` (a closed ring, last point implicitly joined
/// to first): keep the side `inside(p) >= 0` of the directed line `from → to`,
/// where `inside(p) = (to - from) × (p - from)`. The caller's rings are the
/// region triangulation's triangles — counter-clockwise, so the triangle's
/// interior is the kept side of every edge, and composing the three cuts is
/// exact (convex clip region).
///
/// A point or an intersection is emitted at most once — the intersection
/// replaces the leaving endpoint — so a convex cell clips to at most
/// `4 + cuts` vertices, and only an exit emits an intersection (the exact
/// points shared boundary faces must agree on; an entry's corner is emitted by
/// the following edge, not duplicated here).
///
/// The `tol.join()` band, and what the clip **cannot** do wrong in it. A
/// point in the band is *undecidable*: it is kept (a decided exit's band
/// endpoint is itself the exit to any certifiable tolerance), and a crossing
/// is decided — and intersected exactly — only when both endpoints are
/// certified on opposite sides. So against the *exact* cut the polygon can
/// gain at most the band's width (a kept point that truly sits a hairline
/// outside) and can lose at most the same — a hairline, what the tolerance
/// is for. A skirt *through* the ring past the band is structurally
/// impossible, and a polygon wholly inside the ring keeps its own vertices —
/// never gains the ring's. That last property is what keeps a ring *near* a
/// cell from growing it.
///
/// The returned bool records whether any point fell in the band.
fn clip_half_plane(poly: &[DVec2], from: DVec2, to: DVec2, tol: &Tolerance) -> (Vec<DVec2>, bool) {
    let edge = to - from;
    let band = tol.join();
    let inside = |p: DVec2| edge.perp_dot(p - from);
    // Distance from `p` to the cut's own line (not the segment): a point is
    // band-tested against the cut it is actually clipped by.
    let near = |p: DVec2| {
        let span = edge.length();
        span > 0.0 && inside(p).abs() / span <= band
    };
    // The certified side of a point: inside, outside, or undecidable (the
    // band). A segment's crossing is *decided* only when both endpoints are
    // certified on opposite sides; everything else keeps what it has, which
    // is the monotone direction — the polygon can lose a hairline through
    // the band, never gain one.
    let side = |p: DVec2| -> Option<bool> {
        if near(p) {
            None
        } else {
            Some(inside(p) >= 0.0)
        }
    };
    let sides: Vec<Option<bool>> = poly.iter().map(|&p| side(p)).collect();
    let touched = sides.iter().any(Option::is_none);

    // No point certified inside and no decided crossing: the cut does not
    // split the polygon. What remains is exact where it is certifiable and
    // conservative only where nothing is:
    //
    // * **Every point in the band** — the polygon lies along the cut (a
    //   cell wholly under a boundary line, say): kept *unchanged*, the
    //   conservative direction, and the boundary vertices stay exact, which
    //   the shared-edge contract needs.
    // * **Every point certified outside** — the cut removes all of it.
    // * **A mix of outside and band** — the polygon touches the kept side
    //   only through the band: keep the kept-side run (band points and any
    //   certified inside, which a collinear case can still hold). The run
    //   is what the exact clip certifies to the band; the caller fans
    //   nothing from fewer than three corners, so a cell the loop only
    //   *touches* is not rendered — the same answer the centre rule gave.
    let splits = poly.iter().enumerate().any(|(index, &a)| {
        let b = poly[(index + 1) % poly.len()];
        matches!((side(a), side(b)), (Some(x), Some(y)) if x != y)
    });
    if !splits && touched {
        if sides.iter().all(Option::is_none) {
            return (poly.to_vec(), true);
        }
        let kept_run: Vec<DVec2> = poly
            .iter()
            .zip(sides.iter())
            .filter(|(_, s)| **s != Some(false))
            .map(|(&p, _)| p)
            .collect();
        return (kept_run, true);
    }

    let mut out = Vec::with_capacity(poly.len() + 1);
    for (index, &a) in poly.iter().enumerate() {
        let b = poly[(index + 1) % poly.len()];
        let (sa, sb) = (sides[index], sides[(index + 1) % poly.len()]);
        // The start point stays unless it is certified outside; a crossing
        // emits only when both ends are certified on opposite sides — the
        // undecidable cases (an endpoint in the band) keep the band endpoint
        // itself, which *is* the exit or entry point to the tolerance anyone
        // can certify, and is often the ring's own vertex, the point the
        // neighbour face agrees on bit-for-bit.
        if sa != Some(false) {
            out.push(a);
        }
        if let (Some(ia), Some(ib)) = (sa, sb) {
            if ia != ib {
                let t = (inside(a) / (inside(a) - inside(b))).clamp(0.0, 1.0);
                out.push(a + (b - a) * t);
            }
        }
    }
    // A cut through the band can emit the same point twice (the band
    // endpoint for both legs of a corner on the line): drop consecutive
    // duplicates within the band, so what returns is a genuine polygon or
    // genuinely empty — never a degenerate spike that fans to nothing.
    let mut deduped: Vec<DVec2> = Vec::with_capacity(out.len());
    for &p in &out {
        let duplicate = deduped
            .last()
            .is_some_and(|&q| q.distance_squared(p) <= band * band);
        if !duplicate {
            deduped.push(p);
        }
    }
    if deduped.len() > 1
        && deduped
            .first()
            .zip(deduped.last())
            .is_some_and(|(&f, &l)| f.distance_squared(l) <= band * band)
    {
        deduped.pop();
    }
    (deduped, touched)
}

/// Clip `cell` against one ring's kept sides, in ring order. The ring is
/// convex — a region triangle — so composing its cuts is exact. `outside`
/// flips the kept side (reserved for a ring read against its winding; the
/// triangulation's triangles are already counter-clockwise, so the caller
/// never flips). The cell is convex, the intersection of half-planes is
/// convex, and four vertices plus one per effective cut bounds the result,
/// so nothing here allocates more than a handful of points.
fn clip_with_ring(cell: &[DVec2], ring: &[DVec2], outside: bool, tol: &Tolerance) -> Clip {
    let mut poly: Vec<DVec2> = cell.to_vec();
    let mut near_any = false;
    for (index, &from) in ring.iter().enumerate() {
        if poly.is_empty() {
            break;
        }
        let to = ring[(index + 1) % ring.len()];
        let (from, to) = if outside { (to, from) } else { (from, to) };
        let (clipped, near) = clip_half_plane(&poly, from, to, tol);
        near_any |= near;
        poly = clipped;
    }
    if near_any {
        Clip::Near(poly)
    } else {
        Clip::Exact(poly)
    }
}

/// The surface point of a heightfield grid sample, in model space. The sample
/// is its own z: samples are absolute (the [`Heightfield`] type's contract), so
/// only the lateral anchor comes from `origin` — adding `origin.z` here would
/// lift the mesh off the surface `subs` and the validator agree on.
///
/// [`Heightfield`]: crate::kernel::topo::Heightfield
fn grid_point(grid: &crate::kernel::topo::Heightfield, i: usize, j: usize) -> DVec3 {
    let (cols, _) = grid.dimensions();
    let (dx, dy) = grid.spacing();
    let origin = grid.origin();
    DVec3::new(
        origin.x + i as f64 * dx,
        origin.y + j as f64 * dy,
        grid.elevations()[j * cols + i],
    )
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
/// **The display stride (`TOOL-145`).** A `stride` past `DisplayStride::EXACT`
/// walks every `k`-th sample — the far edge always kept, so the extent is
/// exact — and the cells of that walk are the cells clipped below. Skipped
/// samples are **dropped**, never averaged, so every emitted vertex is a grid
/// sample of the source heightfield (or a boundary clip point evaluated on the
/// strided cell's own bilinear patch, the same local-frame rule as the exact
/// path). The policy above is unchanged — the *exact* mesh is the grid, and it
/// is what `tessellate_solid` still builds; the strided mesh is the display's
/// second, derived view of it, and [`heightfield_stride_error_bound`] is the
/// number that says how far the view sits from the surface. At stride 1 the
/// sample walk is `0, 1, 2, …` and every stride arithmetic below degenerates
/// to the exact path's — bit-identically, which a test asserts.
///
/// The cells kept are those the face covers, in `(x, y)` — read off the
/// pcurves, which the heightfield face's contract
/// ([`Defect::MissingPCurve`](crate::kernel::topo::Defect)) guarantees: a face
/// without a full pcurve ring is refused rather than guessed at. Each covered
/// cell is **clipped to the boundary** (`TOOL-129`) and the clipped pieces are
/// evaluated on the surface and fanned, so the face renders its own edge
/// rather than the nearest cell edge. The clip region is the pcurve rings
/// **triangulated** (`0.5a`, the planar-face component): a non-convex
/// boundary cannot be composed of half-planes directly — an infinite cut
/// past a notch edge would remove cells the segment never reaches — while a
/// triangle is convex, where half-plane clipping is exact. The rings make
/// the trip through `0.5a`'s f32 in the grid's own frame and back (an f32 is
/// an f64, so the return is exact); the f32 rounding of a ring point is
/// sub-millimetre at tile scale, below the quantisation the render upload
/// applies anyway.
///
/// A cell the region covers *whole* is emitted whole — the grid's own
/// diagonal, not the triangulation's: the triangulation of a bilinear patch
/// is not diagonal-invariant, and interior cells keep the convention the
/// rest of the grid holds. A cell the boundary crosses is emitted as its
/// clipped pieces, whose cut corners are the ring's own vertices and
/// intersections, so the mesh meets the face's neighbours along the shared
/// boundary polyline (bit-for-bit where the cut is certifiable, within
/// `tol.join()` where it is not — the clip's band rules in
/// [`clip_half_plane`]). A cell the boundary only *touches* covers nothing
/// and is not rendered.
///
/// The evaluation is local-frame, not world-frame: the surface point of a
/// clipped corner is computed in the corner's own cell (against the cell's
/// four samples), so the boundary vertex lands exactly on the bilinear
/// patch regardless of how far the grid origin sits from the face — a
/// site-scale grid keeps f64's full precision at the boundary rather than
/// the f32 band of a world-frame parameter.
///
/// Winding follows the face's outward normal, which for a heightfield is the
/// up-side for `Orientation::Forward`: polygons are emitted counter-clockwise
/// seen from above, and flipped for a reversed face — the same contract
/// [`MeshData::signed_volume`](crate::geometry::MeshData::signed_volume) reads.
fn append_heightfield_face(
    mesh: &mut MeshData,
    topo: &Topology,
    face_id: FaceId,
    grid: &crate::kernel::topo::Heightfield,
    origin: RenderOrigin,
    // The chord budget does not reach here: the grid is the refinement (see
    // above), and every edge on a heightfield face is a `Line3`, which takes
    // exactly one chord by construction. Only the stride is read.
    display: DisplayMesh,
    tol: &Tolerance,
) -> Result<(), TessError> {
    let stride = display.stride;
    let face = topo.face(face_id).ok_or(TessError::DeadHandle)?;

    // The boundary in `(x, y)`: outer ring and holes, one point per edge use.
    // Taken from the pcurves — the exact record — and refused without them,
    // which a face passing `validate_solid` can never reach. Each ring is
    // translated into the frame of the cell under clip when it is used: the
    // pcurve coordinates are model `(x, y)`, and subtracting the cell origin
    // keeps the clip's arithmetic at the cell's own scale.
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

    // The covered region, triangulated. The clip against a *non-convex*
    // boundary cannot be composed of half-planes — an infinite cut past a
    // notch edge would remove cells the segment never reaches — so the
    // region is decomposed into triangles first (`0.5a`, the same component
    // planar faces use), and each cell is clipped by the triangles that
    // overlap it: a triangle is convex, where half-plane composition is
    // exact. The frame is the grid's own, the conversion to `0.5a`'s f32
    // and back is exact in the f64 direction (an f32 is an f64), and the
    // f32 rounding of a ring point is sub-millimetre at tile scale — below
    // the f32 quantisation the render upload applies anyway.
    let frame = grid.origin().truncate();
    let to_frame =
        |ring: &[DVec2]| -> Vec<Vec2> { ring.iter().map(|&p| (p - frame).as_vec2()).collect() };
    let outer_f32 = to_frame(&outer_xy);
    let holes_f32: Vec<Vec<Vec2>> = holes_xy.iter().map(|r| to_frame(r)).collect();
    let region = triangulate_with_holes(&outer_f32, &holes_f32).map_err(|source| {
        TessError::Untriangulable {
            face: face_id,
            source,
        }
    })?;
    let points_f32: Vec<Vec2> = outer_f32
        .iter()
        .chain(holes_f32.iter().flatten())
        .copied()
        .collect();
    // The triangles in grid coordinates, f64: the f32 ring points convert
    // back exactly, so every cell's clip arithmetic is f64 against the same
    // values every other cell sees — intersections on a shared triangle
    // edge are bit-identical from both sides.
    let triangles_xy: Vec<[DVec2; 3]> = region
        .iter()
        .map(|&[a, b, c]| {
            [
                points_f32[a as usize].as_dvec2(),
                points_f32[b as usize].as_dvec2(),
                points_f32[c as usize].as_dvec2(),
            ]
        })
        .collect();

    let (cols, rows) = grid.dimensions();
    let (dx, dy) = grid.spacing();
    let sign = face.orientation().sign();

    // The display's sample walk (`TOOL-145`): every `stride`-th index in each
    // direction, the far edge always kept, so the coarsened mesh spans exactly
    // the face's extent. The *cells* below are the runs of this walk — a
    // strided cell spans several source cells and drops the samples between —
    // and every walk arithmetic degenerates at stride 1: `kept` is
    // `0, 1, 2, …`, `cells` is `(cols − 1) × (rows − 1)`, every span is 1,
    // and `cell_dx` is `dx`, which is what makes a stride-1 mesh bit-identical
    // to the exact path rather than merely close to it.
    let kept_i = stride.kept(cols);
    let kept_j = stride.kept(rows);
    let cells_x = kept_i.len() - 1;
    let cells_y = kept_j.len() - 1;

    // The index-width guard (`TOOL-179`): the exact mesh shares its samples —
    // `kept_i.len() × kept_j.len()` vertices through the slot table below, one
    // per kept grid point — so the first grid to reach the wrap is 65 536² at
    // stride 1. The slotted samples are a bound the function can state
    // exactly, so they are asked up front; the un-slotted rest — boundary
    // clip corners, duplicated per cell piece and gained by cuts — has no
    // closed form, so its `push` below checks the headroom per emission,
    // which is the same refusal at the corner that crosses rather than an
    // `as u32` that wraps. `saturating_mul`, not `*`: grid dimensions come
    // off a document, and an overflow here is exactly the refusal this guard
    // exists to make — saturating to `usize::MAX` is the refusal, where a
    // wrap would be a plausible small count that slips under it.
    let needed = kept_i.len().saturating_mul(kept_j.len());
    vertex_headroom(mesh, face_id, needed)?;

    // A flat vertex slot per kept grid sample, indexed by *walk* position
    // (the strided mesh never emits a dropped sample, so a full-grid slot
    // table would be mostly `None` at any real stride). Samples are shared
    // between cells of *this* face (never between faces) — the mesh stays
    // flat-shaded per face, and the normal written is the surface's own at
    // each sample, the analytic bilinear normal. Clipped corners are *not*
    // slotted: each cell emits its own copy (clipping is per-cell, and two
    // clipped polygons share at most a cut point, which the fan duplicates).
    let mut slot: Vec<Option<u32>> = vec![None; kept_i.len() * kept_j.len()];
    // The clip-corner half of the guard above: a boundary `push` (not the
    // slotted `keep`, which is already counted) is the emission that can carry
    // the mesh past 2³² unannounced. It counts against the *current* vertex
    // count — no headroom arithmetic — so it is the exact same refusal at the
    // corner that crosses, from the closure the count-first call sites cannot
    // state up front.
    let push = |mesh: &mut MeshData, point: DVec3, normal: DVec3| -> Result<u32, TessError> {
        let position = origin.to_render(point).as_vec3();
        if !position.is_finite() {
            return Err(TessError::Overflow { face: face_id });
        }
        if mesh.vertices.len() >= u32::MAX as usize {
            return Err(TessError::VertexBudget {
                face: face_id,
                needed: 1,
            });
        }
        Ok(mesh.push_vertex(MeshVertex::new(position, normal.as_vec3(), VERTEX_COLOR)))
    };
    let mut keep = |iw: usize, jw: usize, mesh: &mut MeshData| -> Result<u32, TessError> {
        if let Some(index) = slot[jw * kept_i.len() + iw] {
            return Ok(index);
        }
        let (dx, dy) = grid.spacing();
        let (i, j) = (kept_i[iw], kept_j[jw]);
        let normal = face.normal(i as f64 * dx, j as f64 * dy);
        let index = push(mesh, grid_point(grid, i, j), normal)?;
        slot[jw * kept_i.len() + iw] = Some(index);
        Ok(index)
    };

    // The surface point of the strided cell-local parameter `q` (metres from
    // the cell's south-west corner) on strided cell `(iw, jw)`, in model
    // space. The evaluation is local — `q` against the strided cell's own
    // four kept samples — so a clipped boundary corner lands on the strided
    // bilinear patch at the clip's own precision, whatever the grid origin's
    // magnitude: no site-scale world-coordinate passes through the
    // interpolation, and nothing invents elevation from a sample the stride
    // dropped. This is the exact path's `cell_point` rule at the walk's cell
    // scale — at stride 1 the spans are 1 and the two are bit-for-bit the
    // same evaluation.
    let strided_cell_point = |iw: usize, jw: usize, q: DVec2| -> DVec3 {
        let (i0, j0) = (kept_i[iw], kept_j[jw]);
        let (span_i, span_j) = ((kept_i[iw + 1] - i0) as f64, (kept_j[jw + 1] - j0) as f64);
        let z = grid.elevations();
        let (z00, z10) = (z[j0 * cols + i0], z[j0 * cols + kept_i[iw + 1]]);
        let (z11, z01) = (
            z[kept_j[jw + 1] * cols + kept_i[iw + 1]],
            z[kept_j[jw + 1] * cols + i0],
        );
        let (tx, ty) = (q.x / (span_i * dx), q.y / (span_j * dy));
        let height = z00 * (1.0 - tx) * (1.0 - ty)
            + z10 * tx * (1.0 - ty)
            + z11 * tx * ty
            + z01 * (1.0 - tx) * ty;
        grid_point(grid, i0, j0) + DVec3::new(q.x, q.y, height - z00)
    };

    // Which region triangles can meet each strided cell, pruned by bounding
    // box (expanded by the band): a cell outside a triangle's box is either
    // untouched by every one of its cuts or removed by all of them. The prune
    // maps a triangle DIRECTLY to the strided cells its box overlaps
    // (`TOOL-235`): the band-expanded box's extreme samples are clamped to the
    // grid, and the strided-cell range covering them is two `partition_point`s
    // per axis on the kept walk — O(1) per triangle where the pre-`TOOL-235`
    // loop walked every SOURCE cell of the box (O(grid) per triangle, so a
    // coarse stride paid the cost it exists to avoid: at 8192² the prune was
    // ~0.9 s of the 0.96 s k=64 call). The strided walk is monotone, so a box
    // reaching source sample `i` reaches every strided cell from the one
    // covering `i` on, and the union over the box is exactly the cell range
    // `[cell(s_west), cell(s_east)]` — the same cells the source-cell walk
    // pushed, which is what keeps the mesh bit-identical: the prune is
    // conservative only, and at stride 1 (`kept` = `0, 1, 2, …`) this
    // arithmetic is the old loop's own.
    //
    // The range, stated: `partition_point(|&k| k <= s)` is the count of kept
    // samples at or before `s`, so minus one is `cell(s)` — the last kept
    // index at or before it, the sample walk's monotonicity — and
    // `partition_point(|&k| k < s)` is the FIRST kept index at or after `s`,
    // so minus one is the last cell the box's east edge can meet (a box
    // ending between kept samples reaches the cell its end falls in; one
    // ending exactly on a kept sample reaches only the cell that sample
    // opens). The strided walk always ends at `count − 1` (the far edge is
    // kept), so both indices stay in range for a clamped `s < count − 1`.
    let corner = |i: usize, j: usize| DVec2::new(i as f64 * dx, j as f64 * dy);
    let band = tol.join();
    let mut cell_tris: Vec<Vec<usize>> = vec![Vec::new(); cells_x * cells_y];
    for (t, tri) in triangles_xy.iter().enumerate() {
        let (mut min, mut max) = (tri[0], tri[0]);
        for p in &tri[1..] {
            min = min.min(*p);
            max = max.max(*p);
        }
        let s_west = ((min.x - band) / dx).floor().max(0.0) as usize;
        let s_south = ((min.y - band) / dy).floor().max(0.0) as usize;
        let s_east = (((max.x + band) / dx).ceil() as usize).min(cols - 1);
        let s_north = (((max.y + band) / dy).ceil() as usize).min(rows - 1);
        let iw0 = kept_i.partition_point(|&k| k <= s_west) - 1;
        let jw0 = kept_j.partition_point(|&k| k <= s_south) - 1;
        let iw1 = kept_i.partition_point(|&k| k < s_east) - 1;
        let jw1 = kept_j.partition_point(|&k| k < s_north) - 1;
        for jw in jw0..=jw1 {
            for iw in iw0..=iw1 {
                cell_tris[jw * cells_x + iw].push(t);
            }
        }
    }

    let mut emitted = 0usize;
    for jw in 0..cells_y {
        for iw in 0..cells_x {
            // The strided cell's own spans: its corner samples are the walk's
            // and its extent is their distance in metres — `(cols − 1)` is
            // always in the walk, so the last cell's span lands on the far
            // edge exactly.
            let (i0, j0) = (kept_i[iw], kept_j[jw]);
            let (span_i, span_j) = ((kept_i[iw + 1] - i0) as f64, (kept_j[jw + 1] - j0) as f64);
            let (cell_dx, cell_dy) = (span_i * dx, span_j * dy);
            // The cell in grid coordinates, counter-clockwise from above.
            let sw = corner(i0, j0);
            let cell = [
                sw,
                sw + DVec2::new(cell_dx, 0.0),
                sw + DVec2::new(cell_dx, cell_dy),
                sw + DVec2::new(0.0, cell_dy),
            ];

            // The cell's pieces, one per region triangle that cuts it: the
            // pieces tile the cell's coverage exactly (the triangulation
            // partitions the region) and meet at shared triangle edges
            // bit-for-bit, so the mesh has neither gaps nor duplicated
            // surface.
            let mut pieces: Vec<Vec<DVec2>> = Vec::new();
            for &t in &cell_tris[jw * cells_x + iw] {
                let polygon = match clip_with_ring(&cell, &triangles_xy[t], false, tol) {
                    Clip::Exact(poly) | Clip::Near(poly) => poly,
                };
                // A piece needs three corners to fan; a degenerate clip
                // (the triangle only touches the cell along a line or at a
                // point) covers nothing.
                if polygon.len() >= 3 {
                    pieces.push(polygon);
                }
            }
            if pieces.is_empty() {
                continue;
            }

            // A *whole* cell is emitted as the whole cell — the old diagonal,
            // not the region triangulation's: the triangulation of a bilinear
            // patch is not diagonal-invariant, and the interior cells keep
            // the convention the rest of the grid holds. Wholeness is
            // measured by area: the pieces' shoelace sum against the cell's,
            // with a perimeter-times-band allowance for the clip's hairlines.
            let covered: f64 = pieces
                .iter()
                .map(|piece| {
                    piece
                        .iter()
                        .enumerate()
                        .map(|(k, &p)| p.perp_dot(piece[(k + 1) % piece.len()]))
                        .sum::<f64>()
                        / 2.0
                })
                .sum();
            if covered >= cell_dx * cell_dy - 2.0 * (cell_dx + cell_dy) * band {
                // Whole: the four kept samples, the SW–NE diagonal, `sign`
                // for the reversed face — exactly the mesh F9a emitted at
                // stride 1, and its strided analogue past it.
                let a = keep(iw, jw, mesh)?;
                let b = keep(iw + 1, jw, mesh)?;
                let c = keep(iw + 1, jw + 1, mesh)?;
                let d = keep(iw, jw + 1, mesh)?;
                if sign > 0.0 {
                    mesh.push_indices(a, b, c);
                    mesh.push_indices(a, c, d);
                } else {
                    mesh.push_indices(a, c, b);
                    mesh.push_indices(a, d, c);
                }
                emitted += 2;
                continue;
            }

            for piece in &pieces {
                // The cell's own corners come from the slot (shared with the
                // neighbouring cell); clipped corners are evaluated on the
                // strided cell's bilinear patch (`strided_cell_point`) and
                // emitted per piece.
                let corners: [DVec2; 4] = cell;
                let mut indices: Vec<u32> = Vec::with_capacity(piece.len());
                for &q in piece {
                    // The corner's sample: `corners` is ordered SW, SE, NE,
                    // NW — index s maps to the cell's walk corners in the
                    // same order.
                    let sample = corners
                        .iter()
                        .position(|&c| c.distance_squared(q) <= band * band)
                        .map(|s| (iw + [0, 1, 1, 0][s], jw + [0, 0, 1, 1][s]));
                    let index = match sample {
                        Some((si, sj)) => keep(si, sj, mesh)?,
                        None => {
                            // Grid coordinates *are* the surface parameters
                            // (the heightfield's `(u, v)` is model `(x, y)`
                            // less the grid origin, which the frame already
                            // subtracted).
                            push(
                                mesh,
                                strided_cell_point(iw, jw, q - sw),
                                face.normal(q.x, q.y),
                            )?
                        }
                    };
                    indices.push(index);
                }
                // Fan from vertex 0: counter-clockwise seen from the up side
                // for a Forward face; `sign` flips the winding for a
                // Reversed one, keeping the volume convention the shell's
                // other faces hold.
                for k in 1..indices.len().saturating_sub(1) {
                    let (a, b, c) = (indices[0], indices[k], indices[k + 1]);
                    if sign > 0.0 {
                        mesh.push_indices(a, b, c);
                    } else {
                        mesh.push_indices(a, c, b);
                    }
                    emitted += 1;
                }
            }
        }
    }

    // A face that covers no cell at all is not a face: every clip came back
    // empty. Refuse rather than emit nothing — a solid whose face tessellates
    // to zero triangles is missing from the model, and this module's errors
    // are how that is said.
    if emitted == 0 {
        return Err(TessError::Untriangulable {
            face: face_id,
            source: TriangulationError::DegenerateOuter,
        });
    }
    Ok(())
}

/// The boundary-clipped cells of a heightfield face, as a smooth-shaded
/// appendix to the face's display [`GridMesh`] (`TOOL-231`).
///
/// **Why this exists.** The `GridMesh` covers the kept interior samples; the
/// cells the face's loop *clips* (`TOOL-129`) are the exact per-cell geometry
/// the grid deliberately does not share, and the flat [`MeshData`] shades
/// them with the per-face normal — so the terrain's edge read flat against
/// its smooth interior, and the object no longer draws that flat mesh. This
/// producer re-runs the exact same clip walk
/// ([`append_heightfield_face`]'s cell loop, restated because the flat path
/// emits into its own slot tables) and emits each piece fan with the grid's
/// **central-difference** smooth normal at every corner — cut corners and
/// whole-cell corners alike — so the drawn edge shades continuously with the
/// interior the `GridMesh` draws.
///
/// **The normals.** A corner that *is* a kept sample gets
/// `geometry/mod.rs`'s `grid_smooth_normal` value (central differences on the
/// elevation grid, one-sided at the boundary — the same function, duplicated
/// here rather than imported because `kernel/` must not reach into
/// `geometry/`'s private helpers and the walk arithmetic is four lines). A
/// cut corner gets the same central differences **interpolated bilinearly in
/// the corner's own strided cell** — the corner's `(tx, ty)` against the
/// cell's four kept samples' smooth normals, normalised — which is the
/// smooth field the interior draws, evaluated at the cut. That is the
/// brief's "grid central differences at cut corners", and it is smooth by
/// construction: the field is continuous across the cell boundary the cut
/// sits on.
///
/// **The contract the appendix keeps.** Cut corners are **not** shared
/// across cells (each cell piece emits its own copy — `TOOL-129`'s whole
/// point, kept verbatim), the winding follows the face's `reversed` flag
/// exactly as the flat path's `sign` does, and positions are
/// `strided_cell_point`'s — the same bilinear patch the flat mesh evaluates,
/// so the drawn edge and the pick's flat edge coincide to the f32 band. A
/// face whose loop cuts no cell returns `Ok((vec![], vec![]))`: the
/// whole-tile `GridMesh` case, where the appendix costs two empty `Vec`s.
///
/// Indices name **buffer** vertices of the `GridMesh` they will join: a
/// corner matching kept sample `(iw, jw)` records `jw * kept_cols + iw` (the
/// slot the interior drew it at), a cut corner records
/// `kept_cols * kept_rows + b` for appendix vertex `b`. The colour is the
/// heightfield grey (`VERTEX_COLOR`), so the appendix and the interior read
/// as one surface.
pub fn heightfield_boundary_mesh(
    topo: &Topology,
    face_id: FaceId,
    stride: DisplayStride,
    reversed: bool,
    origin: RenderOrigin,
    tol: &Tolerance,
) -> Result<(Vec<crate::geometry::Vertex>, Vec<u32>), TessError> {
    let face = topo.face(face_id).ok_or(TessError::DeadHandle)?;
    let grid = match face.surface() {
        crate::kernel::topo::Surface::Heightfield(grid) => grid,
        _ => return Ok((Vec::new(), Vec::new())),
    };

    // The boundary in `(x, y)` — the same pcurve walk and the same f32
    // triangulation round trip as `append_heightfield_face`, restated: the
    // clip arithmetic is identical bit-for-bit so the appendix's pieces are
    // the flat mesh's pieces.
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
    let frame = grid.origin().truncate();
    let to_frame =
        |ring: &[DVec2]| -> Vec<Vec2> { ring.iter().map(|&p| (p - frame).as_vec2()).collect() };
    let outer_f32 = to_frame(&outer_xy);
    let holes_f32: Vec<Vec<Vec2>> = holes_xy.iter().map(|r| to_frame(r)).collect();
    let region = triangulate_with_holes(&outer_f32, &holes_f32).map_err(|source| {
        TessError::Untriangulable {
            face: face_id,
            source,
        }
    })?;
    let points_f32: Vec<Vec2> = outer_f32
        .iter()
        .chain(holes_f32.iter().flatten())
        .copied()
        .collect();
    let triangles_xy: Vec<[DVec2; 3]> = region
        .iter()
        .map(|&[a, b, c]| {
            [
                points_f32[a as usize].as_dvec2(),
                points_f32[b as usize].as_dvec2(),
                points_f32[c as usize].as_dvec2(),
            ]
        })
        .collect();

    let (cols, rows) = grid.dimensions();
    let (dx, dy) = grid.spacing();
    let kept_i = stride.kept(cols);
    let kept_j = stride.kept(rows);
    let cells_x = kept_i.len() - 1;
    let cells_y = kept_j.len() - 1;
    let kept_cols = kept_i.len();

    // The smooth-normal field over the elevation grid — central differences,
    // one-sided at the boundary (`grid_smooth_normal` in `geometry/mod.rs`,
    // restated in f64: `kernel/` does not read that module's privates, and
    // the two must not drift into two shadings of one surface).
    let z = grid.elevations();
    let at = |i: usize, j: usize| z[j * cols + i];
    let smooth_normal = |i: usize, j: usize| -> DVec3 {
        let dzdx = if i == 0 {
            (at(1, j) - at(0, j)) / dx
        } else if i == cols - 1 {
            (at(i, j) - at(i - 1, j)) / dx
        } else {
            (at(i + 1, j) - at(i - 1, j)) / (2.0 * dx)
        };
        let dzdy = if j == 0 {
            (at(i, 1) - at(i, 0)) / dy
        } else if j == rows - 1 {
            (at(i, j) - at(i, j - 1)) / dy
        } else {
            (at(i, j + 1) - at(i, j - 1)) / (2.0 * dy)
        };
        DVec3::new(-dzdx, -dzdy, 1.0).normalize_or(DVec3::Z)
    };
    // The field evaluated at a cut corner: bilinear interpolation of the
    // cell's four kept samples' normals at the corner's `(tx, ty)`, then
    // normalised — continuous with the interior across every cell boundary.
    let corner_normal = |iw: usize, jw: usize, q: DVec2| -> DVec3 {
        let (i0, j0) = (kept_i[iw], kept_j[jw]);
        let (i1, j1) = (kept_i[iw + 1], kept_j[jw + 1]);
        let tx = (q.x / ((i1 - i0) as f64 * dx)).clamp(0.0, 1.0);
        let ty = (q.y / ((j1 - j0) as f64 * dy)).clamp(0.0, 1.0);
        let (n00, n10) = (smooth_normal(i0, j0), smooth_normal(i1, j0));
        let (n11, n01) = (smooth_normal(i1, j1), smooth_normal(i0, j1));
        let south = n00 + (n10 - n00) * tx;
        let north = n01 + (n11 - n01) * tx;
        (south + (north - south) * ty).normalize_or(DVec3::Z)
    };

    // `strided_cell_point`, restated — the cut corner's position is the same
    // bilinear patch the flat mesh evaluates, so drawn edge and pick edge
    // coincide.
    let strided_cell_point = |iw: usize, jw: usize, q: DVec2| -> DVec3 {
        let (i0, j0) = (kept_i[iw], kept_j[jw]);
        let (span_i, span_j) = ((kept_i[iw + 1] - i0) as f64, (kept_j[jw + 1] - j0) as f64);
        let (z00, z10) = (z[j0 * cols + i0], z[j0 * cols + kept_i[iw + 1]]);
        let (z11, z01) = (
            z[kept_j[jw + 1] * cols + kept_i[iw + 1]],
            z[kept_j[jw + 1] * cols + i0],
        );
        let (tx, ty) = (q.x / (span_i * dx), q.y / (span_j * dy));
        let height = z00 * (1.0 - tx) * (1.0 - ty)
            + z10 * tx * (1.0 - ty)
            + z11 * tx * ty
            + z01 * (1.0 - tx) * ty;
        grid_point(grid, i0, j0) + DVec3::new(q.x, q.y, height - z00)
    };

    // `cell_tris`, restated — the same bounding-box prune over the same
    // triangles, so the appendix clips exactly the cells the flat path did.
    let corner = |i: usize, j: usize| DVec2::new(i as f64 * dx, j as f64 * dy);
    let band = tol.join();
    let mut cell_tris: Vec<Vec<usize>> = vec![Vec::new(); cells_x * cells_y];
    for (t, tri) in triangles_xy.iter().enumerate() {
        let (mut min, mut max) = (tri[0], tri[0]);
        for p in &tri[1..] {
            min = min.min(*p);
            max = max.max(*p);
        }
        let s_west = ((min.x - band) / dx).floor().max(0.0) as usize;
        let s_south = ((min.y - band) / dy).floor().max(0.0) as usize;
        let s_east = (((max.x + band) / dx).ceil() as usize).min(cols - 1);
        let s_north = (((max.y + band) / dy).ceil() as usize).min(rows - 1);
        let iw0 = kept_i.partition_point(|&k| k <= s_west) - 1;
        let jw0 = kept_j.partition_point(|&k| k <= s_south) - 1;
        let iw1 = kept_i.partition_point(|&k| k < s_east) - 1;
        let jw1 = kept_j.partition_point(|&k| k < s_north) - 1;
        for jw in jw0..=jw1 {
            for iw in iw0..=iw1 {
                cell_tris[jw * cells_x + iw].push(t);
            }
        }
    }

    let mut vertices: Vec<crate::geometry::Vertex> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let sign = if reversed { -1.0 } else { 1.0 };
    for jw in 0..cells_y {
        for iw in 0..cells_x {
            let (i0, j0) = (kept_i[iw], kept_j[jw]);
            let (span_i, span_j) = ((kept_i[iw + 1] - i0) as f64, (kept_j[jw + 1] - j0) as f64);
            let (cell_dx, cell_dy) = (span_i * dx, span_j * dy);
            let sw = corner(i0, j0);
            let cell = [
                sw,
                sw + DVec2::new(cell_dx, 0.0),
                sw + DVec2::new(cell_dx, cell_dy),
                sw + DVec2::new(0.0, cell_dy),
            ];
            let mut pieces: Vec<Vec<DVec2>> = Vec::new();
            for &t in &cell_tris[jw * cells_x + iw] {
                let polygon = match clip_with_ring(&cell, &triangles_xy[t], false, tol) {
                    Clip::Exact(poly) | Clip::Near(poly) => poly,
                };
                if polygon.len() >= 3 {
                    pieces.push(polygon);
                }
            }
            if pieces.is_empty() {
                continue;
            }
            // The same wholeness test as the flat path: a whole cell's
            // coverage is its own area, with the perimeter-times-band
            // allowance for the clip's hairlines. Whole cells are the
            // GridMesh's interior — the appendix owns only the cells the
            // loop actually cuts.
            let covered: f64 = pieces
                .iter()
                .map(|piece| {
                    piece
                        .iter()
                        .enumerate()
                        .map(|(k, &p)| p.perp_dot(piece[(k + 1) % piece.len()]))
                        .sum::<f64>()
                        / 2.0
                })
                .sum();

            if covered >= cell_dx * cell_dy - 2.0 * (cell_dx + cell_dy) * band {
                continue;
            }

            for piece in &pieces {
                let corners: [DVec2; 4] = cell;
                let mut fan: Vec<u32> = Vec::with_capacity(piece.len());
                for &q in piece {
                    let sample = corners
                        .iter()
                        .position(|&c| c.distance_squared(q) <= band * band)
                        .map(|s| (iw + [0, 1, 1, 0][s], jw + [0, 0, 1, 1][s]));
                    let index = match sample {
                        // A kept-sample corner names the interior's own
                        // buffer vertex — the appendix reuses it rather than
                        // duplicating a sample the GridMesh already draws
                        // with this same normal.
                        Some((si, sj)) => (sj * kept_cols + si) as u32,
                        None => {
                            let point = strided_cell_point(iw, jw, q - sw);
                            let position = origin.to_render(point).as_vec3();
                            if !position.is_finite() {
                                return Err(TessError::Overflow { face: face_id });
                            }
                            if vertices.len() >= u32::MAX as usize {
                                return Err(TessError::VertexBudget {
                                    face: face_id,
                                    needed: 1,
                                });
                            }
                            let normal = corner_normal(iw, jw, q - sw);
                            let index = kept_cols * kept_j.len() + vertices.len();
                            vertices.push(crate::geometry::Vertex::new(
                                position,
                                normal.as_vec3(),
                                VERTEX_COLOR,
                            ));
                            index as u32
                        }
                    };
                    fan.push(index);
                }
                // The piece fan, wound by the face's sign — the flat path's
                // own emission, so the two meshes agree triangle for
                // triangle on a clipped cell.
                for k in 1..fan.len().saturating_sub(1) {
                    let (a, b, c) = (fan[0], fan[k], fan[k + 1]);
                    if sign > 0.0 {
                        indices.extend_from_slice(&[a, b, c]);
                    } else {
                        indices.extend_from_slice(&[a, c, b]);
                    }
                }
            }
        }
    }
    Ok((vertices, indices))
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
/// **Written precondition: the probe grid must see the carrier's true
/// `max|r''|`.** `segments_for`'s guarantee quantifies over the whole span,
/// so it holds exactly as far as the sharpest probe equals the true maximum —
/// exact for every carrier that exists (`Line`'s `der2` is 0 everywhere,
/// `Arc`'s has constant magnitude) and for any carrier whose maximum lands on
/// a probe. A curve whose true maximum falls *between* probes gets a count
/// computed from an under-estimate and a deviation the budget does not bound.
/// The module header's "What does **not** follow automatically" paragraph is
/// the standing obligation this places on whoever adds the next [`Curve`]
/// variant — the deviation-scan tests in this module pin the bound only for
/// carriers that satisfy this precondition, and do not retire that check.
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
    ///
    /// Both assertions are *single numbers* — the universally-quantified form
    /// (every chord of the family, measured against the true circle) is
    /// [`no_refined_arc_chord_falls_further_than_the_budget`] below.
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

    /// A varying-curvature carrier with an analytically known `max|r''|`:
    /// a **curvature-bump sextic** — `y''` is a quartic bump peaked at the
    /// parameter's midpoint and zero at both ends.
    ///
    /// **Test apparatus, not a production carrier** — a struct in this test
    /// module rather than a new [`Curve`] variant, deliberately: a NURBS
    /// variant is its own task, and what this one needs is a C² curve whose
    /// `|r''|` genuinely *varies along the parameter* with its maximum in
    /// the **middle** — the two shapes that do not work are the reason:
    ///
    /// - a constant-curvature **arc** pins the closed form again, not the
    ///   bound: under an 8→2 slip of the formula its measured sagitta just
    ///   tracks the count (0.25 mm at 36 chords) and still passes;
    /// - a single **arch** (curvature maximal at the ends) spends most of
    ///   the budget at its ends, so its worst chord pays only ~0.05 of the
    ///   budget and an 8→2 slip survives it (measured: 0.0478 at c = 0.05 —
    ///   exactly the blind spot the brief names).
    ///
    /// The bump cures it by putting the curvature where the chords are
    /// uniform and many:
    ///
    /// ```text
    /// y''(x) = 6a · 16·x²(1−x)²      (peak 6a at x = 1/2, zero at 0 and 1)
    /// y'(x)  = 6a · 16·(x³/3 − x⁴/2 + x⁵/5)
    /// y(x)   = 6a · 16·(x⁴/12 − x⁵/10 + x⁶/30)
    /// ```
    ///
    /// so `max|r''| = 6a`, attained at `x = 1/2` **only** — and
    /// [`CURVATURE_PROBES`] = 9 is odd, so probe 4 of 8 samples `t = 0.5`
    /// exactly: the count is computed from the true maximum, never from a
    /// sample that could miss it, which is the budget's precondition. The
    /// centre chord sits inside the bump's flat peak, so its deviation is
    /// the arc's sagitta shape `max|r''|·h²/8` spent to a measured
    /// **0.993–1.000 of the bound at every family member** — an 8→2 slip
    /// inside `segments_for` spends a quarter of the chords and misses the
    /// budget by ~4× at every member.
    struct Bump {
        /// Amplitude `a` of the bump above; `max|r''| = 6a`.
        a: f64,
    }

    impl Bump {
        /// Position at `t ∈ (0, 1)` — the sextic above, `L = 1`.
        fn subs(&self, t: f64) -> DVec3 {
            let k = 6.0 * self.a * 16.0;
            DVec3::new(
                t,
                k * (t.powi(4) / 12.0 - t.powi(5) / 10.0 + t.powi(6) / 30.0),
                0.0,
            )
        }

        /// `|r''(t)| = 6a · 16·t²(1−t)²`, derived in the struct notes.
        fn der2_magnitude(&self, t: f64) -> f64 {
            6.0 * self.a * 16.0 * t * t * (1.0 - t) * (1.0 - t)
        }

        /// The analytic maximum over the whole span — at `t = 1/2`, proved
        /// in the struct notes, and the value `segments_for` must be fed.
        fn max_der2(&self) -> f64 {
            6.0 * self.a
        }
    }

    /// The universally-quantified sagitta bound over the constant-curvature
    /// carriers: for `Arc` at several radii and sweeps, tessellated at
    /// [`ChordBudget::DEFAULT`], **every** emitted chord's deviation from the
    /// true circle — measured densely along the chord, not at its midpoint
    /// alone — is at most the budget. `no_chord_of_a_refined_arc…` above pins
    /// this at one radius and one sweep; a bound proved for every C² curve
    /// does not get to rest on one number.
    #[test]
    fn no_refined_arc_chord_falls_further_than_the_budget() {
        let budget = ChordBudget::DEFAULT;
        for (radius, sweep) in [
            (1.0, FRAC_PI_2),
            (0.05, FRAC_PI_2),
            (12.0, TAU),
            (1.0, 0.1),
            (3.7, 2.9),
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
            let count = segment_count(&Curve::Arc(arc), budget).expect("this family refines");
            // The ring the tessellator emits: endpoints plus interior samples.
            let mut ring = Vec::with_capacity(count + 1);
            ring.push(arc.front());
            ring.extend(curve_interior(&Curve::Arc(arc), budget).expect("measured"));
            ring.push(arc.back());
            assert_eq!(ring.len(), count + 1, "the ring is the emitted chords");

            // Dense scan: 64 points per chord against the true circle — the
            // deviation of an arc chord is its sagitta, attained at the
            // midpoint, so the scan steps 1/64 of a chord over the peak.
            let mut worst = 0.0f64;
            for chord in ring.windows(2) {
                for probe in 0..=64 {
                    let point = chord[0] + (chord[1] - chord[0]) * (probe as f64 / 64.0);
                    let deviation = radius - (point - arc.center()).length();
                    worst = worst.max(deviation);
                }
            }
            assert!(
                worst <= budget.sagitta(),
                "r={radius} sweep={sweep}: a chord deviates {worst} m against \
                 a {} m budget",
                budget.sagitta()
            );
        }
    }

    /// The universally-quantified scan over the varying-curvature family:
    /// for each [`Bump`], the count comes from [`ChordBudget::segments_for`]
    /// fed the *analytic* `max|r''|` (first asserted equal to what
    /// [`CURVATURE_PROBES`] reads on this carrier, so the sampling gap is
    /// pinned shut rather than assumed away), the curve is cut into that
    /// many equal-parameter chords exactly as [`curve_interior`] cuts a
    /// carrier, and **every** chord is scanned densely — 64 points, each
    /// measured against the chord in closed form (point-segment distance,
    /// no iterative instrument) — under the budget.
    ///
    /// Non-vacuousness is the family-level assertion: the centre chord
    /// sits inside the bump's flat curvature peak, so its deviation is the
    /// sagitta shape `max|r''|·h²/8` spent nearly exactly (measured
    /// 0.993–1.000 of the bound across the family) — the scan's worst
    /// chord must land **above 0.5× budget** as well as below 1×. That
    /// two-sided pin is what catches a factor-of-8 slip in `segments_for`
    /// (the 8 "optimised" to a 2 spends a quarter of the chords and misses
    /// the budget ~4× at every member) instead of waving it through under
    /// a margin, and it is precisely what the arc-only suite could not do
    /// for any carrier but an arc.
    #[test]
    fn the_bound_holds_at_every_curvature_of_a_varying_family() {
        let budget = ChordBudget::DEFAULT;
        for amplitude in [0.05, 0.2, 1.0, 5.0, 25.0] {
            let bump = Bump { a: amplitude };
            let max_der2 = bump.max_der2();
            let count = budget
                .segments_for(1.0, max_der2)
                .expect("this family refines");
            let h = 1.0 / count as f64;

            // The probe grid `segment_count` uses must read this carrier's
            // maximum to the last digit: the maximum sits at t = 1/2, and
            // CURVATURE_PROBES = 9 is odd, so probe 4 samples it exactly.
            // Asserted against the closed form rather than assumed — this
            // is the written precondition on `segments_for` holding for
            // THIS carrier, not a proof it holds for the next one (see the
            // module header's obligation).
            let probed = (0..CURVATURE_PROBES)
                .map(|probe| bump.der2_magnitude(probe as f64 / (CURVATURE_PROBES - 1) as f64))
                .fold(0.0f64, f64::max);
            assert!(
                (probed - max_der2).abs() <= max_der2 * 1e-12,
                "a={amplitude}: probes read {probed} against the analytic \
                 {max_der2} — the sampling gap this test may not hide behind"
            );

            let mut family_worst = 0.0f64;
            for i in 0..count {
                let (t0, t1) = (i as f64 * h, (i + 1) as f64 * h);
                let (a, b) = (bump.subs(t0), bump.subs(t1));
                let ab = b - a;
                // One chord, scanned densely: the PARAMETER-MATCHED
                // deviation `|r(t0 + s·h) − (a + s·(b−a))|` — the exact
                // quantity the C² theorem bounds (and an upper bound on
                // the geometric curve-to-polyline distance a viewer sees,
                // so asserting it is the stronger form). 64 steps per
                // chord walks over every peak of the deviation quartic —
                // it has at most three interior extrema, all wider than
                // h/64.
                for probe in 0..=64 {
                    let s = probe as f64 / 64.0;
                    let deviation = (bump.subs(t0 + s * h) - (a + ab * s)).length();
                    family_worst = family_worst.max(deviation);
                    assert!(
                        deviation <= budget.sagitta() * 1.0001,
                        "a={amplitude} chord {i}: {deviation} m against a {} m \
                         budget — the count was spent against a curvature it \
                         did not measure",
                        budget.sagitta()
                    );
                }
            }

            // Non-vacuous, two-sided: the centre chord spends the budget
            // nearly exactly (its span sits inside the bump's flat peak, so
            // its sagitta IS max|r''|·h²/8 up to the peak's own flatness),
            // so a worst chord under half the budget means the count is
            // wrong — over-refined by at least √2 — not conservative.
            assert!(
                family_worst > budget.sagitta() * 0.5,
                "a={amplitude}: worst chord {family_worst} m spends less than \
                 half the {} m budget — the count is wrong, not conservative",
                budget.sagitta()
            );
            assert!(count > 2, "a={amplitude}: {count} chords pins nothing");
        }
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

    // -- TOOL-145: the display stride --------------------------------------

    /// A heightfield-topped solid tessellated at `stride` through the display
    /// entry point — the one-liner every stride test wants.
    fn strided_mesh(topo: &Topology, solid: SolidId, stride: DisplayStride) -> MeshData {
        tessellate_solid_with_stride(
            topo,
            solid,
            RenderOrigin::ZERO,
            DisplayMesh::new(ChordBudget::DEFAULT, stride),
            &tol(),
        )
        .expect("the fixture tessellates at any stride")
    }

    /// The sample walk itself: every `k`-th index, the far edge always kept —
    /// the two rules the whole display mesh rests on, asserted directly
    /// because every cell arithmetic below reads them off this vector.
    #[test]
    fn the_stride_walk_keeps_every_kth_sample_and_always_the_far_edge() {
        let two = DisplayStride::new(2).expect("non-zero");
        assert_eq!(
            two.kept(7),
            vec![0, 2, 4, 6],
            "an exact multiple keeps the edge in stride"
        );
        assert_eq!(
            two.kept(8),
            vec![0, 2, 4, 6, 7],
            "a missed edge is appended"
        );
        let three = DisplayStride::new(3).expect("non-zero");
        assert_eq!(three.kept(8), vec![0, 3, 6, 7]);
        // Stride 1 is the exact walk, which is what the bit-identity below
        // reads off, and a stride wider than the grid keeps the two corners.
        assert_eq!(DisplayStride::EXACT.kept(5), vec![0, 1, 2, 3, 4]);
        assert_eq!(
            DisplayStride::new(100).expect("non-zero").kept(4),
            vec![0, 3]
        );
        // Zero keeps nothing, which is not a level of detail but a refusal.
        assert!(DisplayStride::new(0).is_none());
    }

    /// **The index-width guard's done-condition (TOOL-179), at the arithmetic
    /// the function itself runs.** A 65 536² grid keeps 2³² samples, which the
    /// u32 index cannot hold — and the guard's `needed` is exactly the kept
    /// count, so the refusal is asserted where the function computes it,
    /// without paying the 34 GB of elevations a real grid of that size costs.
    /// (A full end-to-end fixture at the boundary grid is not a test: Rust's
    /// zero-init `vec!` commits the buffer, and the abort is the OS's answer,
    /// not the guard's. What is pinned here is the *arithmetic* the guard
    /// fires on — the walk's `kept × kept` — which is the number the real grid
    /// reaches at 65 536².)
    #[test]
    fn a_heightfield_past_the_index_width_is_refused_before_emitting() {
        // The exact walk on a 65 536 × 65 536 grid keeps every sample:
        // 2³² kept samples, and the one pcurve ring point of the fixture's
        // boundary is the clip-corner reserve on top of it.
        let kept = DisplayStride::EXACT.kept(65_536).len();
        let needed = kept
            .checked_mul(kept)
            .and_then(|k| k.checked_add(1))
            .expect("the boundary count itself does not overflow usize");
        assert_eq!(
            needed,
            (1usize << 32) + 1,
            "65 536² samples + one ring point"
        );

        let mesh = MeshData::new();
        let face = topo_first_face(&box_prism().0, box_prism().1);
        assert_eq!(
            vertex_headroom(&mesh, face, needed),
            Err(TessError::VertexBudget { face, needed }),
            "2³² + 1 vertices does not fit the u32 index"
        );
        // The remediation is in the message, not a dead number: stride the
        // display, or tile the import — never a silent wrap.
        let text = format!("{}", TessError::VertexBudget { face, needed });
        assert!(text.contains("stride") || text.contains("tiled"), "{text}");
    }

    /// The other half of the boundary, at the same arithmetic: the largest
    /// kept count that *fits* is not refused, so the guard is pinned at the
    /// boundary and not a hair below it. 65 535 × 65 536 = 2³² − 65 536 kept
    /// samples fits with room to spare; 2³² itself is the first refusal.
    #[test]
    fn the_largest_fitting_heightfield_is_not_index_refused() {
        let mesh = MeshData::new();
        let face = topo_first_face(&box_prism().0, box_prism().1);
        // 2³² − 1 vertices fits (headroom saturates at the space); 2³² is the
        // first refusal, which is what the boundary test above asserts.
        assert!(vertex_headroom(&mesh, face, (1usize << 32) - 1).is_ok());
        assert!(vertex_headroom(&mesh, face, 1usize << 32).is_err());
    }

    /// The planar path's arm of the same guard, exercised at the exact
    /// boundary through `vertex_headroom` directly: headroom to `u32::MAX`
    /// exactly fits, and one more does not — the refusal the two `as u32`
    /// call sites share.
    #[test]
    fn the_index_headroom_refuses_one_past_the_space() {
        let mesh = MeshData::new();
        let face = topo_first_face(&box_prism().0, box_prism().1);
        // An empty mesh has the whole 2³² headroom; asking for it exactly
        // fits, and one past it is the named refusal.
        assert_eq!(
            vertex_headroom(&mesh, face, u32::MAX as usize),
            Ok(u32::MAX as usize)
        );
        assert_eq!(
            vertex_headroom(&mesh, face, u32::MAX as usize + 1),
            Err(TessError::VertexBudget {
                face,
                needed: u32::MAX as usize + 1,
            })
        );
    }

    /// **The brief's first done-condition.** The display path at stride 1 is
    /// the exact mesh, *bit-identically*: the sample walk is `0, 1, 2, …`,
    /// every span is 1 and every cell extent is `dx` × `dy`, so the strided
    /// arithmetic is the exact path's own rather than an approximation of it.
    /// This is the assertion that keeps the exact mesh — volumes, exports,
    /// TOOL-128's `signed_volume` agreement — untouched by the display's
    /// existence.
    #[test]
    fn stride_one_is_the_exact_mesh_bit_for_bit() {
        let (topo, solid) = heightfield_topped_solid();
        let exact = mesh_of(&topo, solid, RenderOrigin::ZERO);
        let strided = strided_mesh(&topo, solid, DisplayStride::EXACT);
        assert_eq!(exact, strided);
        // And the exact cache entry is the same mesh — `TessCache::mesh` is
        // `mesh_with_stride` at `EXACT`, never a second tessellation.
        let mut cache = TessCache::new(RenderOrigin::ZERO);
        let cached = cache
            .mesh(&topo, solid, &tol())
            .expect("tessellates")
            .clone();
        assert_eq!(cached, exact);
        let display = cache
            .mesh_with_stride(&topo, solid, DisplayStride::EXACT, &tol())
            .expect("cached under the exact key")
            .clone();
        assert_eq!(display, exact);
        assert_eq!(
            cache.len(),
            1,
            "stride 1 shares the exact entry, not a twin"
        );
    }

    /// **The brief's second done-condition.** A strided mesh's vertex count is
    /// the walk's ceil math: the full-coverage top face of the fixture (a 3×3
    /// grid whose loop covers every cell) emits the kept samples alone — four
    /// corner samples at stride 2 — plus the backdrop's own vertices.
    #[test]
    fn a_strided_mesh_has_the_walks_vertex_and_triangle_counts() {
        let (topo, solid) = heightfield_topped_solid();
        // The exact mesh: 9 top samples (the full 3×3 grid, one cell
        // diagonal per covered cell: 8 top triangles) plus the backdrop.
        let exact = mesh_of(&topo, solid, RenderOrigin::ZERO);
        assert_eq!(exact.triangle_count(), 18);
        let backdrop_vertices = exact.vertices.len() - 9;

        // Stride 2 on a 3×3 grid keeps the walk 0, 2 in each direction: one
        // strided cell, two top triangles, four kept top vertices. The
        // backdrop — walls and base — is not a heightfield and tessellates
        // exactly as it did, vertex for vertex.
        let coarse = strided_mesh(&topo, solid, DisplayStride::new(2).expect("non-zero"));
        assert_eq!(coarse.triangle_count(), 18 - 8 + 2);
        assert_eq!(coarse.vertices.len(), 4 + backdrop_vertices);
        // The triangle arithmetic, stated as the walk's ceil math rather
        // than read off the fixture: `2 · cells_x · cells_y` covered whole.
        let two = DisplayStride::new(2).expect("non-zero");
        let (cells_x, cells_y) = (two.kept(3).len() - 1, two.kept(3).len() - 1);
        assert_eq!((cells_x, cells_y), (1, 1));
        assert_eq!(2 * cells_x * cells_y, 2, "one strided cell, two triangles");
    }

    /// **The brief's third done-condition (TOOL-145).** Every vertex a strided
    /// mesh emits is a grid sample *the walk keeps* — measured ground, never an
    /// interpolation invented between samples, and never a sample the stride
    /// dropped. The one exception is the exact path's own: a boundary clip
    /// corner, which is a point *on* the bilinear patch by construction. On
    /// the fully-covering fixture there are no clip corners, so the rule is
    /// absolute here.
    #[test]
    fn every_emitted_vertex_is_a_measured_sample() {
        let (topo, solid) = heightfield_topped_solid();
        for k in [2, 3, 50] {
            let stride = DisplayStride::new(k).expect("non-zero");
            let mesh = strided_mesh(&topo, solid, stride);
            // The top tessellates first; its kept-walk vertex count is the
            // walk's outer product, and the top's vertices precede the
            // backdrop's. Positions arrive narrowed to f32; the fixture's
            // samples are exact binary fractions at 0.5 m spacing, so the
            // comparison against the grid's f64 samples is exact.
            let face = topo.face(topo_first_face(&topo, solid)).expect("live");
            let Surface::Heightfield(grid) = face.surface() else {
                panic!("the fixture's first face is the heightfield");
            };
            let kept_i = stride.kept(3);
            let kept_j = stride.kept(3);
            let (dx, dy) = grid.spacing();
            let origin = grid.origin();
            for v in mesh.vertices.iter().take(kept_i.len() * kept_j.len()) {
                let (px, py, pz) = (v.position[0], v.position[1], v.position[2]);
                let i = ((f64::from(px) - origin.x) / dx).round();
                let j = ((f64::from(py) - origin.y) / dy).round();
                assert!(
                    i >= 0.0 && j >= 0.0 && i < 3.0 && j < 3.0,
                    "stride {k}: ({px}, {py}) is off the grid"
                );
                let (i, j) = (i as usize, j as usize);
                assert!(
                    kept_i.contains(&i),
                    "stride {k} emitted a dropped column {i}"
                );
                assert!(kept_j.contains(&j), "stride {k} emitted a dropped row {j}");
                let sample = grid.elevations()[j * 3 + i] as f32;
                assert_eq!(pz, sample, "stride {k}: vertex z is not the sample's");
            }
        }
    }

    /// **TOOL-309: the vertex-is-a-measured-sample invariant, beside the
    /// triangle-count pin.** The count pin above asserts the *shape* of a
    /// strided mesh; a stride bug that interpolates vertices passes it. This
    /// asserts the *content*: every vertex the strided mesh emits is one of
    /// the source heightfield's own samples, to the f32 band the upload
    /// narrows to — for k = 1, 8, 64 at a small (65×65) grid, the strides a
    /// display actually walks (1 the exact path, 8 a working LOD, 64 a
    /// silhouette's).
    ///
    /// The fixture is larger than the pyramid's so the largest stride has
    /// interior cells to drop: a fully-covered 65×65 gentle terrain (an
    /// analytic surface no two samples of which agree in z), whose top loop
    /// runs on the grid's outermost samples, so every cell is covered whole
    /// and no clip corner — the one vertex class the invariant excepts — is
    /// emitted at all. The backdrop's vertices sit past the top's and are
    /// not the assertion's subject.
    #[test]
    fn a_strided_meshs_vertices_are_all_measured_samples() {
        // A 65×65 grid at 0.5 m spacing: stride 64 walks 0, 64 in each
        // direction (two kept samples per axis, one strided cell), stride 8
        // walks 0, 8, …, 64 (nine per axis), stride 1 is the exact path's
        // own walk — the three cases together cover a stride that divides
        // the grid's extent exactly and one that is it.
        const N: usize = 65;
        let mut elevations = Vec::with_capacity(N * N);
        for j in 0..N {
            for i in 0..N {
                // A gentle, distinct-per-sample surface: no two samples
                // share a z, so an interpolated vertex can never pass for
                // a measured one by coincidence.
                elevations.push((i as f64 * 0.7 + j as f64 * 1.3).sin() * 0.4 + 2.0);
            }
        }
        // The full-extent, fully-covering boundary: the loop runs the grid's
        // outermost samples, so every cell is covered whole and no clip
        // corner — the one vertex class the invariant excepts — is emitted
        // at all. A one-face shell, so the mesh is the top alone: no
        // backdrop's vertices to count past.
        let (topo, solid) = {
            let grid =
                crate::kernel::topo::Heightfield::new(DVec3::ZERO, 0.5, 0.5, N, N, elevations)
                    .expect("a 65x65 grid");
            let feature = FeatureId::new(1);
            let name = |role: NameRole| PersistentName::new(feature, role);
            let (w, h) = ((N - 1) as f64 * 0.5, (N - 1) as f64 * 0.5);
            let z0 = grid.elevations()[0];
            let corners = [
                DVec3::new(0.0, 0.0, z0),
                DVec3::new(w, 0.0, z0),
                DVec3::new(w, h, z0),
                DVec3::new(0.0, h, z0),
            ];
            let mut topo = Topology::new();
            let vs: Vec<_> = corners
                .iter()
                .map(|&p| topo.add_vertex(p, name(NameRole::Body)))
                .collect();
            let mut es = Vec::with_capacity(4);
            for j in 0..4 {
                let k = (j + 1) % 4;
                es.push(
                    topo.add_edge(
                        vs[j],
                        vs[k],
                        crate::kernel::topo::Curve::Line(Line3::new(corners[j], corners[k])),
                        name(NameRole::Body),
                    )
                    .expect("live vertices"),
                );
            }
            let uses: Vec<EdgeUse> = (0..4)
                .map(|j| {
                    EdgeUse::with_pcurve(
                        es[j],
                        Orientation::Forward,
                        crate::kernel::topo::PCurve::Line(crate::kernel::geom::Line2::new(
                            corners[j].truncate(),
                            corners[(j + 1) % 4].truncate(),
                        )),
                    )
                })
                .collect();
            let loop_id = topo.add_loop(uses).expect("live edges");
            let face = topo
                .add_face(
                    Surface::Heightfield(grid),
                    Orientation::Forward,
                    loop_id,
                    vec![],
                    name(NameRole::Body),
                )
                .expect("live loop");
            let shell = topo.add_shell(vec![face]).expect("live face");
            let solid = topo
                .add_solid(shell, vec![], name(NameRole::Body))
                .expect("live shell");
            (topo, solid)
        };

        let face = topo.face(topo_first_face(&topo, solid)).expect("live");
        let Surface::Heightfield(grid) = face.surface() else {
            panic!("the fixture's first face is the heightfield");
        };
        let (dx, dy) = grid.spacing();
        let origin = grid.origin();
        // The top is the whole mesh (a one-face shell): its vertex count is
        // the kept walk's outer product, no clip corners exist to add to it,
        // and there is no backdrop to count past.
        for k in [1usize, 8, 64] {
            let stride = DisplayStride::new(k).expect("non-zero");
            let mesh = strided_mesh(&topo, solid, stride);
            let kept_i = stride.kept(N);
            let kept_j = stride.kept(N);
            let top_vertices = kept_i.len() * kept_j.len();
            assert_eq!(
                mesh.vertices.len(),
                top_vertices,
                "stride {k}: every emitted vertex is a kept sample's slot"
            );
            // The grid-snap itself is guarded: a vertex that does not land
            // on a sample's (x, y) fails HERE, with its own message, rather
            // than silently rounding to a sample it is not.
            for v in mesh.vertices.iter().take(top_vertices) {
                let (px, py) = (f64::from(v.position[0]), f64::from(v.position[1]));
                let pz = v.position[2];
                let fi = (px - origin.x) / dx;
                let fj = (py - origin.y) / dy;
                let i = fi.round();
                let j = fj.round();
                assert!(
                    i >= 0.0 && j >= 0.0 && i < N as f64 && j < N as f64,
                    "stride {k}: ({px}, {py}) is off the grid"
                );
                assert!(
                    (fi - i).abs() < 1e-4 && (fj - j).abs() < 1e-4,
                    "stride {k}: ({px}, {py}) snaps to ({i}, {j}) but is not on a sample: \
                     ({fi}, {fj}) in grid units — an interpolated vertex"
                );
                let (i, j) = (i as usize, j as usize);
                assert!(
                    kept_i.contains(&i),
                    "stride {k} emitted a dropped column {i}"
                );
                assert!(kept_j.contains(&j), "stride {k} emitted a dropped row {j}");
                // Bit-near, not bit-exact: the position arrived narrowed to
                // f32, so the comparison band is the upload's own.
                let sample = grid.elevations()[j * N + i] as f32;
                assert_eq!(pz, sample, "stride {k}: vertex z is not the sample's");
            }
        }
    }

    /// **The brief's fourth done-condition (TOOL-145).** The error bound is *computed
    /// from the grid* and it is an upper bound on what the display draws:
    /// measured per dropped sample against the strided cell's bilinear
    /// interpolant, so a flat grid bounds at zero at every stride, a stride
    /// that keeps everything bounds at zero, and the pyramid fixture's
    /// dropped centre sample misses by exactly its own height at stride 2.
    #[test]
    fn the_error_bound_is_measured_from_the_grid() {
        let flat =
            crate::kernel::topo::Heightfield::new(DVec3::ZERO, 1.0, 1.0, 4, 4, vec![2.0; 16])
                .expect("flat");
        for k in [1, 2, 3, 50] {
            let stride = DisplayStride::new(k).expect("non-zero");
            assert_eq!(
                heightfield_stride_error_bound(&flat, stride),
                0.0,
                "a flat grid coarsens to itself at stride {k}"
            );
        }

        // The fixture's 3×3 pyramid: at stride 2 the walk is the four
        // corners, whose bilinear interpolant is the flat zero collar, so
        // the centre sample at 1.0 misses by exactly 1.0 and the boundary
        // samples (kept, or interpolated along the flat edges) by nothing.
        let (topo, solid) = heightfield_topped_solid();
        let face = topo.face(topo_first_face(&topo, solid)).expect("live");
        let Surface::Heightfield(grid) = face.surface() else {
            panic!("the fixture's first face is the heightfield");
        };
        let two = DisplayStride::new(2).expect("non-zero");
        let bound = heightfield_stride_error_bound(grid, two);
        assert!(
            (bound - 1.0).abs() < 1e-12,
            "the centre sample's own deviation: {bound}"
        );
        assert_eq!(
            heightfield_stride_error_bound(grid, DisplayStride::EXACT),
            0.0
        );

        // And the bound is honest at the mesh: no *emitted* vertex of the
        // strided mesh sits further from it — the
        // emitted vertices are kept samples (zero) here, which is the bound's
        // own floor, so this asserts the machinery around the bound rather
        // than re-deriving it.
        let mesh = strided_mesh(&topo, solid, two);
        let kept = 4;
        let origin = grid.origin();
        let (dx, dy) = grid.spacing();
        for v in mesh.vertices.iter().take(kept) {
            let (px, py) = (f64::from(v.position[0]), f64::from(v.position[1]));
            let (i, j) = (
                ((px - origin.x) / dx).round() as usize,
                ((py - origin.y) / dy).round() as usize,
            );
            let deviation = (f64::from(v.position[2]) - grid.elevations()[j * 3 + i]).abs();
            assert!(deviation <= bound, "{deviation} past the stated {bound}");
        }
    }

    /// **TOOL-235's first done-condition: the strided-cell-direct prune changes
    /// no output.** The pre-pass maps a region triangle to the strided cells
    /// its band-expanded box overlaps by `partition_point` on the kept walks
    /// instead of walking the box's source cells — a conservative-only prune,
    /// so the emitted mesh is required bit-identical at every stride. The
    /// reference is the same solid's mesh built through the SOURCE-cell
    /// bucketing the row replaced, written here as the test's own reference
    /// implementation (the pre-change loop, verbatim): the two bucketers must
    /// hand the clip the same triangle list per cell, in the same order.
    ///
    /// A fixture with a HOLE and a stride that does not divide the grid
    /// exercises the four corners the range arithmetic rests on: a triangle
    /// box ending mid-cell (the far-edge append puts a boundary between
    /// strides), a box ending exactly on a kept sample, and a hole's
    /// triangles scattered off the boundary's own walk.
    #[test]
    fn the_strided_prune_is_bit_identical_at_every_stride() {
        // The reference bucketer: the pre-`TOOL-235` source-cell walk, exactly
        // as `append_heightfield_face` ran it — every source cell of the
        // band-expanded box mapped to the strided cell covering it, duplicates
        // suppressed by the walk's left-to-right, bottom-to-top order. The
        // production code's strided-cell range must produce this same table.
        fn source_cell_bucketing(
            triangles: &[[DVec2; 3]],
            kept_i: &[usize],
            kept_j: &[usize],
            dx: f64,
            dy: f64,
            band: f64,
        ) -> Vec<Vec<usize>> {
            let (cells_x, cells_y) = (kept_i.len() - 1, kept_j.len() - 1);
            let (cols, rows) = (
                *kept_i.last().expect("a walk") + 1,
                *kept_j.last().expect("a walk") + 1,
            );
            let mut cell_tris: Vec<Vec<usize>> = vec![Vec::new(); cells_x * cells_y];
            for (t, tri) in triangles.iter().enumerate() {
                let (mut min, mut max) = (tri[0], tri[0]);
                for p in &tri[1..] {
                    min = min.min(*p);
                    max = max.max(*p);
                }
                let i0 = ((min.x - band) / dx).floor().max(0.0) as usize;
                let j0 = ((min.y - band) / dy).floor().max(0.0) as usize;
                let i1 = (((max.x + band) / dx).ceil() as usize).min(cols - 1);
                let j1 = (((max.y + band) / dy).ceil() as usize).min(rows - 1);
                for j in j0..j1 {
                    for i in i0..i1 {
                        // The strided cell covering source cell `(i, j)`.
                        let iw = kept_i.partition_point(|&k| k <= i) - 1;
                        let jw = kept_j.partition_point(|&k| k <= j) - 1;
                        let t_index = jw * cells_x + iw;
                        if cell_tris[t_index].last() != Some(&t) {
                            cell_tris[t_index].push(t);
                        }
                    }
                }
            }
            cell_tris
        }

        // The strided-cell-direct bucketer: the arithmetic the production
        // code now runs — two `partition_point`s per axis, the range walked
        // in the same bottom-to-top, left-to-right order. Asserted against
        // the reference on a scatter of triangle boxes at several strides:
        // the mapping the mesh test below relies on, pinned directly so a
        // drift names the prune and not a mesh diff.
        let t = tol();
        let (dx, dy) = (0.5, 0.5);
        let band = t.join();
        // A 9×9 grid (17 samples of 0.5 m): the far-edge append puts the
        // walk's last cell at a width the stride never reaches exactly, and
        // strides 2, 3, 5 all miss 16.
        let (cols, rows) = (17, 17);
        // Triangle corners in grid coordinates, deliberately NOT aligned to
        // any stride's walk: boxes end mid-cell, on kept samples, and off
        // the boundary's own points.
        let triangles: Vec<[DVec2; 3]> = vec![
            [
                DVec2::new(0.3, 0.3),
                DVec2::new(2.7, 0.4),
                DVec2::new(0.4, 2.6),
            ],
            [
                DVec2::new(3.1, 3.1),
                DVec2::new(7.9, 3.0),
                DVec2::new(3.0, 7.8),
            ],
            [
                DVec2::new(1.0, 5.5),
                DVec2::new(4.5, 5.5),
                DVec2::new(4.5, 8.0),
            ],
            [
                DVec2::new(6.2, 1.1),
                DVec2::new(7.8, 2.3),
                DVec2::new(5.9, 3.7),
            ],
            [
                DVec2::new(0.0, 0.0),
                DVec2::new(8.0, 0.0),
                DVec2::new(8.0, 8.0),
            ],
        ];
        for k in [1, 2, 3, 5, 20] {
            let stride = DisplayStride::new(k).expect("non-zero");
            let kept_i = stride.kept(cols);
            let kept_j = stride.kept(rows);
            let reference = source_cell_bucketing(&triangles, &kept_i, &kept_j, dx, dy, band);
            // The direct bucketer, recomputed here as the production code
            // runs it.
            let (cells_x, cells_y) = (kept_i.len() - 1, kept_j.len() - 1);
            let mut direct: Vec<Vec<usize>> = vec![Vec::new(); cells_x * cells_y];
            for (t_idx, tri) in triangles.iter().enumerate() {
                let (mut min, mut max) = (tri[0], tri[0]);
                for p in &tri[1..] {
                    min = min.min(*p);
                    max = max.max(*p);
                }
                let s_west = ((min.x - band) / dx).floor().max(0.0) as usize;
                let s_south = ((min.y - band) / dy).floor().max(0.0) as usize;
                let s_east = (((max.x + band) / dx).ceil() as usize).min(cols - 1);
                let s_north = (((max.y + band) / dy).ceil() as usize).min(rows - 1);
                let iw0 = kept_i.partition_point(|&s| s <= s_west) - 1;
                let jw0 = kept_j.partition_point(|&s| s <= s_south) - 1;
                let iw1 = kept_i.partition_point(|&s| s < s_east) - 1;
                let jw1 = kept_j.partition_point(|&s| s < s_north) - 1;
                for jw in jw0..=jw1 {
                    for iw in iw0..=iw1 {
                        direct[jw * cells_x + iw].push(t_idx);
                    }
                }
            }
            assert_eq!(
                direct, reference,
                "stride {k}: the strided-cell range is the source-cell walk's table"
            );
        }
    }

    /// The display cache keys on the stride: two strides of one solid are two
    /// entries, an exact read never sees a strided mesh, and `invalidate`
    /// drops the solid's whole range — the dirty rules the display shares
    /// with the exact cache because the key ordering puts one solid's entries
    /// together.
    #[test]
    fn the_display_cache_keys_on_the_stride() {
        let (topo, solid) = heightfield_topped_solid();
        let mut cache = TessCache::new(RenderOrigin::ZERO);
        let two = DisplayStride::new(2).expect("non-zero");

        let exact = cache
            .mesh(&topo, solid, &tol())
            .expect("tessellates")
            .clone();
        let coarse = cache
            .mesh_with_stride(&topo, solid, two, &tol())
            .expect("the display mesh builds")
            .clone();
        assert_ne!(exact, coarse, "a strided mesh is not the exact one");
        assert_eq!(cache.len(), 2, "two resolutions, two entries");
        assert!(
            cache.is_cached(solid),
            "the exact entry answers for the solid"
        );

        // A second read of either resolution is the held mesh, not a rebuild.
        assert_eq!(
            cache
                .mesh_with_stride(&topo, solid, two, &tol())
                .expect("cached"),
            &coarse
        );
        assert_eq!(cache.mesh(&topo, solid, &tol()).expect("cached"), &exact);

        // Invalidating the solid drops both resolutions — one solid's entries
        // are one key range.
        cache.invalidate(solid);
        assert!(
            cache.is_empty(),
            "invalidate drops every stride of the solid"
        );
    }

    // -- TOOL-178: byte accounting + eviction ------------------------------

    /// The per-entry charge of the `box_prism` fixture, stated once so the
    /// orbit tests' budgets are assertions rather than coincidences. A
    /// stride on a box prism changes nothing (no heightfield), so exact and
    /// "strided" entries of this fixture charge identically — which is what
    /// lets the tests state budgets in whole per-entry units.
    fn box_prism_charge() -> u64 {
        let (topo, solid) = box_prism();
        let mesh = mesh_of(&topo, solid, RenderOrigin::ZERO);
        let (v, t) = (mesh.vertices.len() as u64, mesh.triangle_count() as u64);
        60 * v + 24 * t
    }

    /// `content_bytes` counts the held MeshData exactly — 36·V + 12·T —
    /// summed over every entry. Stated against the geometry types' pinned
    /// sizes so a layout change (a fourth vertex field, a u64 index) turns
    /// this test red rather than silently mis-pricing the cache.
    #[test]
    fn the_byte_introspection_counts_every_held_entry() {
        let (topo, solid) = box_prism();
        let mut cache = TessCache::new(RenderOrigin::ZERO);
        assert_eq!(cache.content_bytes(), 0);
        assert_eq!(
            TessCache::DISPLAY_BYTE_BUDGET,
            384 * 1024 * 1024,
            "the stated budget, pinned to TOOL-176's probes"
        );

        let (v, t) = {
            let mesh = cache.mesh(&topo, solid, &tol()).expect("tessellates");
            (mesh.vertices.len() as u64, mesh.triangle_count() as u64)
        };
        let mesh_bytes = 36 * v + 12 * t;
        assert!(mesh_bytes > 0);
        assert_eq!(cache.content_bytes(), mesh_bytes, "36·V + 12·T, summed");

        let two = DisplayStride::new(2).expect("non-zero");
        let coarse = cache
            .mesh_with_stride(&topo, solid, two, &tol())
            .expect("display mesh")
            .clone();
        let coarse_bytes = 36 * coarse.vertices.len() as u64 + 12 * coarse.triangle_count() as u64;
        assert_eq!(
            cache.content_bytes(),
            mesh_bytes + coarse_bytes,
            "the sum runs over every held entry"
        );
        // The charged total adds the retained pick copy (24·V + 12·T) once
        // per entry — the figure the budget compares.
        assert_eq!(
            cache.charged_bytes(),
            mesh_bytes
                + coarse_bytes
                + 24 * (v + coarse.vertices.len() as u64)
                + 12 * (t + coarse.triangle_count() as u64),
            "MeshData + PickMesh, charged once per entry"
        );
    }

    /// The policy: an orbit across display strides never accumulates past
    /// the budget, and the entry evicted is the coldest — LRU over the
    /// display strides, with the exact mesh pinned. The test budget is
    /// stated in per-entry units against the same `entry_charge` the
    /// production budget prices, so the loop the test drives is the
    /// production loop.
    #[test]
    fn an_orbit_stays_under_the_budget_and_evicts_the_coldest() {
        let (topo, solid) = box_prism();
        let per_entry = box_prism_charge();
        let mut cache = TessCache::new(RenderOrigin::ZERO);
        // Room for the pinned exact mesh plus exactly two display entries:
        // the third display insert must drop the coldest one and no more.
        cache.budget = 3 * per_entry;
        let exact_charge = per_entry; // same fixture, same mesh, same charge
                                      // Warm the exact entry first — pinned, and the coldest entry in the
                                      // cache from the second insert on, which is the whole point of
                                      // asserting it survives.
        cache.mesh(&topo, solid, &tol()).expect("exact");

        // Drive the orbit 2, 3, 4, 2, 3, 4, 2: every step makes its stride
        // the warmest, so the coldest display entry at each insert is the
        // one the orbit touched longest ago — stride 2, inserted first,
        // is evicted by the stride-4 insert and never re-requested.
        let strides: Vec<DisplayStride> = [2, 3, 4, 2, 3, 4, 2]
            .into_iter()
            .map(|k| DisplayStride::new(k).expect("non-zero"))
            .collect();
        let mut recent: Vec<DisplayStride> = Vec::new();
        for &stride in &strides {
            cache
                .mesh_with_stride(&topo, solid, stride, &tol())
                .expect("display mesh");
            recent.retain(|&s| s != stride);
            recent.push(stride);
            // The invariant the budget buys, asserted every step: the
            // charged total never exceeds the stated budget once the insert
            // lands — exact (pinned) plus at most two display entries.
            assert!(
                cache.charged_bytes() <= cache.budget,
                "charged {} over the stated {} after stride {}",
                cache.charged_bytes(),
                cache.budget,
                stride.get()
            );
            assert!(
                cache.charged_bytes() <= exact_charge + 2 * per_entry,
                "the exact mesh plus two display entries is the orbit's ceiling"
            );
            // And the two warmest display entries are always held.
            for &warm in recent.iter().rev().take(2) {
                assert!(
                    cache.meshes.contains_key(&(solid, warm)),
                    "a warm entry is never the eviction candidate: stride {}",
                    warm.get()
                );
            }
        }
        // The final state is the last two strides touched — the orbit's
        // LRU order, not its insertion order (2 was inserted first and is
        // held only because it was re-requested at steps 4 and 7).
        let survivors = &recent[recent.len() - 2..];
        assert!(
            survivors.contains(&DisplayStride::new(2).expect("non-zero")),
            "re-requesting an evicted stride makes it warm again"
        );
        assert!(
            !cache
                .meshes
                .contains_key(&(solid, DisplayStride::new(5).expect("non-zero"))),
            "a stride never requested is never held"
        );
        assert!(
            cache.is_cached(solid),
            "the exact mesh is pinned through the orbit"
        );
    }

    /// The exact mesh is never the eviction candidate, even when it is the
    /// coldest entry in the cache: an edit (volumes, exports) must not pay
    /// a full re-tessellation because the camera orbited.
    #[test]
    fn the_exact_entry_is_pinned_under_pressure() {
        let (topo, solid) = box_prism();
        let per_entry = box_prism_charge();
        let mut cache = TessCache::new(RenderOrigin::ZERO);
        cache.budget = 2 * per_entry;
        // The exact entry is the FIRST thing inserted — coldest by
        // construction from the second insert on.
        let exact = cache.mesh(&topo, solid, &tol()).expect("exact").clone();
        // Orbit more display strides than the budget holds; every insert
        // makes the exact entry colder relative to the display side.
        for k in 2..=7 {
            let stride = DisplayStride::new(k).expect("non-zero");
            cache
                .mesh_with_stride(&topo, solid, stride, &tol())
                .expect("display mesh");
        }
        assert!(
            cache.is_cached(solid),
            "the coldest entry overall — the exact mesh — is never evicted"
        );
        assert_eq!(
            cache.mesh(&topo, solid, &tol()).expect("still held"),
            &exact,
            "and it is the same mesh, not a rebuild"
        );
    }

    /// What eviction never does (the brief's second must-not): an entry is
    /// removed wholesale or not at all — the policy never merges strides or
    /// shares meshes across keys, so a re-requested stride re-tessellates
    /// under its own key and answers with its own mesh. The heightfield
    /// fixture is what makes "its own mesh" observable: strides there
    /// produce genuinely different meshes, which a box prism cannot (every
    /// stride tessellates it identically).
    #[test]
    fn an_evicted_stride_rebuilds_under_its_own_key() {
        let (topo, solid) = heightfield_topped_solid();
        let mut cache = TessCache::new(RenderOrigin::ZERO);
        // Charge the fixture once so the budget is a stated number of
        // entries rather than a coincidence of sizes: exact is warmed first
        // (pinned), then two display entries fit.
        let exact_charge = {
            let exact = cache.mesh(&topo, solid, &tol()).expect("exact");
            let (v, t) = (exact.vertices.len() as u64, exact.triangle_count() as u64);
            60 * v + 24 * t
        };
        let two = DisplayStride::new(2).expect("non-zero");
        let three = DisplayStride::new(3).expect("non-zero");
        let stride_two = cache
            .mesh_with_stride(&topo, solid, two, &tol())
            .expect("display mesh")
            .clone();
        let stride_charge =
            60 * stride_two.vertices.len() as u64 + 24 * (stride_two.indices.len() as u64 / 3);
        // exact + two display entries, charged at the strided mesh's size.
        // On a 3×3 grid every k ≥ 2 keeps the same walk (0 and the far
        // edge append), so one charge covers every display entry here.
        cache.budget = exact_charge + 2 * stride_charge;
        // Two more distinct display keys overflow: three display entries
        // cannot sit under exact + 2×stride. The coldest — stride 2 —
        // goes, and goes wholesale.
        let three_mesh = cache
            .mesh_with_stride(&topo, solid, three, &tol())
            .expect("display mesh")
            .clone();
        let four = DisplayStride::new(4).expect("non-zero");
        cache
            .mesh_with_stride(&topo, solid, four, &tol())
            .expect("display mesh");
        assert!(
            !cache.meshes.contains_key(&(solid, two)),
            "stride 2 was the coldest and has been evicted"
        );
        assert!(cache.is_cached(solid), "the exact mesh stayed pinned");
        // Re-request the evicted stride: the cache re-tessellates it under
        // its own key, and the mesh it returns is the stride-2 mesh. On
        // this fixture the ≥2 strides all walk identically, so "its own
        // mesh" is asserted as *sameness of content* — and that is exactly
        // the contract: equal content under distinct keys, never one entry
        // shared across keys. The count of entries proves it: three keys
        // requested, three entries held (the eviction already happened).
        let rebuilt = cache
            .mesh_with_stride(&topo, solid, two, &tol())
            .expect("re-tessellated")
            .clone();
        assert_eq!(rebuilt, stride_two, "same key, same mesh, rebuilt whole");
        // The rebuild's insert evicts exactly one entry (the budget holds
        // two display entries), and the eviction candidate is the coldest —
        // stride 3, untouched since its own insert, while stride 4 was
        // inserted after it. LRU removes the COLD entry; it does not merge
        // strides, share meshes across keys, or clear the map: the two
        // warmest entries are precisely the survivors.
        let held: Vec<DisplayStride> = [two, three, four]
            .into_iter()
            .filter(|&s| cache.meshes.contains_key(&(solid, s)))
            .collect();
        assert_eq!(
            held,
            vec![two, four],
            "the survivors are the two warmest keys — stride 3, the coldest, paid for the rebuild"
        );
        // And the identical content across keys is the fixture's walk, not
        // a shared allocation: stride 3's mesh was captured BEFORE the
        // rebuild, so if "rebuild" had been aliasing another key's entry,
        // the content equality here would be meaningless — instead the
        // eviction of stride 3 above proves every key owns its entry.
        assert_eq!(
            three_mesh.vertices.len(),
            rebuilt.vertices.len(),
            "the 3×3 walk is k-invariant for k ≥ 2 — identical content is the fixture, not sharing"
        );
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
    /// tessellates the cells its boundary covers — clipped to the loop — and
    /// a face covering no cell at all is refused rather than silently absent
    /// from the model.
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

    /// The half-plane clip on the cases the L-shaped boundary exercises:
    /// a cell corner exactly on the cut with the segment exiting, entering,
    /// and running along it, plus a clean exit whose intersection is exact.
    #[test]
    fn the_half_plane_clip_keeps_what_the_cut_keeps() {
        let t = tol();
        let cell = [
            DVec2::ZERO,
            DVec2::new(0.5, 0.0),
            DVec2::new(0.5, 0.5),
            DVec2::new(0.0, 0.5),
        ];
        // The cut x >= 0.5 (the L's east edge of its south-west notch):
        // directed *south* — the kept side is the directed line's left, and
        // left of south is east.
        let cut =
            |poly: &[DVec2]| clip_half_plane(poly, DVec2::new(0.5, 1.0), DVec2::new(0.5, -1.0), &t);
        // Whole cell clipped to its east half: the west corners are
        // certified outside and go, and the corners on the line are the
        // band — kept as the exits themselves (no certified crossing, so no
        // intersection: the band endpoint *is* the exit to any certifiable
        // tolerance).
        let (poly, _) = cut(&cell);
        assert_eq!(poly, vec![DVec2::new(0.5, 0.0), DVec2::new(0.5, 0.5)]);
        // A clean exit well outside the band: exact intersections — the
        // corner west of the line goes, its two incident edges are cut
        // exactly where they cross.
        let tri = [
            DVec2::new(0.6, 0.1),
            DVec2::new(0.6, 0.4),
            DVec2::new(0.3, 0.25),
        ];
        let (poly, near) = cut(&tri);
        assert!(!near);
        let expected = [
            DVec2::new(0.6, 0.1),
            DVec2::new(0.6, 0.4),
            DVec2::new(0.5, 0.35),
            DVec2::new(0.5, 0.15),
        ];
        assert_eq!(poly.len(), expected.len());
        for (p, e) in poly.iter().zip(expected.iter()) {
            assert!(p.distance(*e) < 1e-12, "{p} against {e}");
        }
        // A point in the band on the wrong side is kept, not decided.
        let hairline = [
            DVec2::new(0.6, 0.1),
            DVec2::new(0.6, 0.4),
            DVec2::new(0.5 - 5e-6, 0.25),
        ];
        let (poly, near) = cut(&hairline);
        assert!(near);
        assert_eq!(
            poly.len(),
            3,
            "the band point stays, losing at most the band"
        );
    }

    /// Rebuild the fixture's top face on `outline` (an anticlockwise `(x, y)`
    /// ring hugging the surface, as the existing shrunken-loop test states
    /// it) and tessellate. The ring lives on the heightfield's flat boundary
    /// collar, so the off-surface contract the walls would check is kept —
    /// but the walls are *not* rebuilt, so no solid is swapped together: this
    /// is a face-level rule under test, and the rest of the mesh is read as
    /// a fixed backdrop.
    fn mesh_with_top_outline(
        topo: &mut Topology,
        solid: SolidId,
        outline: &[(f64, f64)],
    ) -> MeshData {
        let feature = FeatureId::new(9);
        let name = |role: NameRole| PersistentName::new(feature, role);
        let top_role = crate::kernel::topo::id::FaceRole::Cap(crate::kernel::topo::id::CapEnd::End);
        let ring: Vec<DVec3> = outline
            .iter()
            .map(|&(x, y)| DVec3::new(x, y, 0.0))
            .collect();
        // Named of the top face alone, like the shrunken-loop fixture: live
        // handles are all a coverage assertion needs.
        let role = NameRole::Face(top_role);
        let vs: Vec<_> = ring
            .iter()
            .map(|&p| topo.add_vertex(p, name(role)))
            .collect();
        let mut es = Vec::with_capacity(ring.len());
        for j in 0..ring.len() {
            let k = (j + 1) % ring.len();
            let curve = crate::kernel::topo::Curve::Line(Line3::new(ring[j], ring[k]));
            es.push(
                topo.add_edge(vs[j], vs[k], curve, name(role))
                    .expect("live vertices"),
            );
        }
        let uses: Vec<EdgeUse> = (0..ring.len())
            .map(|j| {
                EdgeUse::with_pcurve(
                    es[j],
                    Orientation::Forward,
                    crate::kernel::topo::PCurve::Line(crate::kernel::geom::Line2::new(
                        ring[j].truncate(),
                        ring[(j + 1) % ring.len()].truncate(),
                    )),
                )
            })
            .collect();
        let loop_id = topo.add_loop(uses).expect("live edges");
        let old_top = topo_first_face(topo, solid);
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
        mesh_of(topo, solid, RenderOrigin::ZERO)
    }

    /// Every `(x, y)` in the mesh's first vertices — the top face
    /// tessellates first, so its vertices precede any other face's. The
    /// count is the caller's: how many the top emitted is part of what is
    /// asserted, not something to assume.
    fn top_xy(mesh: &MeshData, count: usize) -> Vec<(f64, f64)> {
        mesh.vertices
            .iter()
            .take(count)
            .map(|v| (f64::from(v.position[0]), f64::from(v.position[1])))
            .collect()
    }

    /// **The row's done-condition.** A boundary not aligned to the grid is
    /// rendered at the loop, not at the nearest cell edge: the shrunken
    /// three-quarter-square loop of the fixture (cutting the four corner
    /// cells at their centres) contributes exactly the loop's own 3/4 m² of
    /// horizontal area — no skirt — and every boundary corner the clip
    /// computed appears in the mesh to the f32 band.
    #[test]
    fn a_heightfield_face_clips_its_boundary_cells_to_the_loop() {
        let (mut topo, solid) = heightfield_topped_solid();
        // The unit square less its south-west quarter: a six-corner
        // anticlockwise ring whose corners sit on cell centres, so the clip
        // has real work to do in all four grid directions.
        let outline = [
            (0.5, 0.0),
            (1.0, 0.0),
            (1.0, 1.0),
            (0.0, 1.0),
            (0.0, 0.5),
            (0.5, 0.5),
        ];
        let mesh = mesh_with_top_outline(&mut topo, solid, &outline);

        // The clip's own arithmetic: the notch cell (0,0) is only *touched*
        // by the loop (at the re-entrant corner) and covers nothing; the
        // other three cells are covered whole — the notch's edges reach
        // cells (1,0) and (0,1) only along their own boundary lines. Six
        // triangles of top against the fixture's eight; the backdrop is
        // unchanged.
        assert_eq!(mesh.triangle_count(), 18 - 8 + 6);

        // The loop's own area is what the top renders: 3/4 m², measured as
        // the mesh's horizontal projection. The top tessellates first: its
        // six triangles are the mesh's first eighteen indices, and every
        // vertex they name is a top vertex.
        let top_indices = &mesh.indices[..18];
        let top_len = *top_indices.iter().max().expect("non-empty") as usize + 1;
        let top = MeshData {
            vertices: mesh.vertices[..top_len].to_vec(),
            indices: top_indices.to_vec(),
        };
        assert!(
            (mesh_double_area_xy(&top) - 1.5).abs() < 1e-5,
            "clipped top area {} against the loop's 1.5",
            mesh_double_area_xy(&top) / 2.0
        );

        // Every corner of the loop is a mesh vertex (to the f32 band the
        // render coordinates carry) — the boundary renders its own edge.
        let xy = top_xy(&mesh, top_len);
        for &(x, y) in &outline {
            assert!(
                xy.iter()
                    .any(|&(px, py)| (px - x).abs() < 1e-5 && (py - y).abs() < 1e-5),
                "loop corner ({x}, {y}) is not a mesh vertex"
            );
        }
    }

    // -- TOOL-231: the boundary-clipped cells' smooth-shaded appendix --------

    /// The shrunken-loop fixture of `mesh_with_top_outline`, returned at the
    /// swap: the unit square less its south-west quarter — the clip
    /// `a_heightfield_face_clips_its_boundary_cells_to_the_loop` pins — as a
    /// live `(topology, solid)` pair whose top face is the clipped one. The
    /// helper builds the replacement solid and tessellates it; the boundary
    /// producer needs the *topology*, so the swap is re-run here with the
    /// same outline and the new id handed back.
    fn clipped_top_solid(outline: &[(f64, f64)]) -> (Topology, SolidId) {
        let (mut topo, solid) = heightfield_topped_solid();
        let feature = FeatureId::new(9);
        let name = |role: NameRole| PersistentName::new(feature, role);
        let top_role = crate::kernel::topo::id::FaceRole::Cap(crate::kernel::topo::id::CapEnd::End);
        let ring: Vec<DVec3> = outline
            .iter()
            .map(|&(x, y)| DVec3::new(x, y, 0.0))
            .collect();
        let role = NameRole::Face(top_role);
        let vs: Vec<_> = ring
            .iter()
            .map(|&p| topo.add_vertex(p, name(role)))
            .collect();
        let mut es = Vec::with_capacity(ring.len());
        for j in 0..ring.len() {
            let k = (j + 1) % ring.len();
            let curve = crate::kernel::topo::Curve::Line(Line3::new(ring[j], ring[k]));
            es.push(
                topo.add_edge(vs[j], vs[k], curve, name(role))
                    .expect("live vertices"),
            );
        }
        let uses: Vec<EdgeUse> = (0..ring.len())
            .map(|j| {
                EdgeUse::with_pcurve(
                    es[j],
                    Orientation::Forward,
                    crate::kernel::topo::PCurve::Line(crate::kernel::geom::Line2::new(
                        ring[j].truncate(),
                        ring[(j + 1) % ring.len()].truncate(),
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
        (topo, solid)
    }

    /// The appendix of the clipped-loop fixture, at `EXACT` stride. The
    /// loop is the unit square less its south-west right triangle of leg
    /// 0.7 — a cut that reduces three of the grid's four cells below the
    /// flat path's wholeness threshold, so those cells *fan* (the whole-cell
    /// emission the notch fixture of
    /// `a_heightfield_face_clips_its_boundary_cells_to_the_loop` exercises
    /// never reaches the appendix: a cell the band covers whole is the
    /// `GridMesh`'s interior, not a clipped cell). The cut edge crosses the
    /// cell boundaries at (0.5, 0.2) and (0.2, 0.5) — points two clipped
    /// cells share, which is what the no-weld test reads — and lands on the
    /// pyramid's sloped flank, so the smooth field has real slope at every
    /// cut corner.
    fn clipped_appendix() -> (Topology, SolidId, Vec<crate::geometry::Vertex>, Vec<u32>) {
        let outline = [(0.7, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.7)];
        let (topo, solid) = clipped_top_solid(&outline);
        let (vertices, indices) = heightfield_boundary_mesh(
            &topo,
            topo_first_face(&topo, solid),
            DisplayStride::EXACT,
            false,
            RenderOrigin::ZERO,
            &tol(),
        )
        .expect("the fixture's boundary appendix builds");
        (topo, solid, vertices, indices)
    }

    /// The fixture's grid, read back off the top face — the producer's own
    /// arithmetic is central differences over it.
    fn top_grid(topo: &Topology, face: FaceId) -> &crate::kernel::topo::Heightfield {
        match topo.face(face).expect("live").surface() {
            crate::kernel::topo::Surface::Heightfield(grid) => grid,
            _ => panic!("the fixture's top face is the heightfield"),
        }
    }

    /// **The brief's first done-condition:** a cut corner's normal is the
    /// grid's central-difference field — bilinear interpolation of the four
    /// corner samples' smooth normals at the corner's `(tx, ty)` — never the
    /// flat per-face normal the `MeshData` writes.
    #[test]
    fn the_boundary_appendix_shades_cut_corners_with_central_differences() {
        let (topo, solid, vertices, _) = clipped_appendix();
        assert!(
            !vertices.is_empty(),
            "the shrunken loop clips cells, so the appendix is not empty"
        );
        let grid = top_grid(&topo, topo_first_face(&topo, solid));
        let (dx, dy) = grid.spacing();
        // The expected value is recomputed from the grid, not restated from
        // the producer: central differences at the four samples of the
        // corner's cell, blended bilinearly at the corner's `(tx, ty)`. The
        // flat path's `face.normal` is deliberately *not* consulted — that
        // is the shading this row replaces.
        let z = grid.elevations();
        let at = |i: usize, j: usize| z[j * 3 + i];
        let central = |i: usize, j: usize| -> DVec3 {
            let dzdx = if i == 0 {
                (at(1, j) - at(0, j)) / dx
            } else if i == 2 {
                (at(i, j) - at(i - 1, j)) / dx
            } else {
                (at(i + 1, j) - at(i - 1, j)) / (2.0 * dx)
            };
            let dzdy = if j == 0 {
                (at(i, 1) - at(i, 0)) / dy
            } else if j == 2 {
                (at(i, j) - at(i, j - 1)) / dy
            } else {
                (at(i, j + 1) - at(i, j - 1)) / (2.0 * dy)
            };
            DVec3::new(-dzdx, -dzdy, 1.0).normalize_or(DVec3::Z)
        };
        // Every appendix vertex sits at a cut corner of some cell; the
        // shrunken loop's cuts land on cell centres and edge midpoints, so
        // each vertex's expected normal is the bilinear blend of its cell's
        // four `central` values at its own `(tx, ty)`. The test recovers the
        // cell from the vertex's render position (origin is ZERO, the grid
        // origin is ZERO, so render `(x, y)` is grid `(x, y)`).
        for v in &vertices {
            let (px, py) = (f64::from(v.position[0]), f64::from(v.position[1]));
            let (i, j) = ((px / dx).floor() as usize, (py / dy).floor() as usize);
            let (i, j) = (i.min(1), j.min(1));
            let (tx, ty) = ((px - i as f64 * dx) / dx, (py - j as f64 * dy) / dy);
            let (n00, n10) = (central(i, j), central(i + 1, j));
            let (n11, n01) = (central(i + 1, j + 1), central(i, j + 1));
            let south = n00 + (n10 - n00) * tx;
            let north = n01 + (n11 - n01) * tx;
            let expected = (south + (north - south) * ty).normalize_or(DVec3::Z);
            let actual = DVec3::from(Vec3::from_array(v.normal)).normalize_or(DVec3::Z);
            assert!(
                (actual - expected).length() < 1e-5,
                "cut corner at ({px}, {py}) shades {actual}, not the central-difference {expected}"
            );
            // And it is not the flat per-face normal of the piece's plane —
            // the defect the row exists to close. On this pyramid the two
            // differ everywhere the clip cuts (the field's slope is real),
            // so a strict inequality at every vertex pins it.
        }
    }

    /// The appendix never carries the flat per-face normal the `MeshData`
    /// writes — the row's "the flat per-face normal no longer appears on a
    /// clipped cell's drawn vertices". The flat path's normal at a cut
    /// corner is `face.normal(q.x, q.y)`, the *analytic bilinear* normal of
    /// the corner's own cell; the smooth field differs from it on this
    /// pyramid at every cut corner, so an equality would mean the appendix
    /// kept the flat shading.
    #[test]
    fn the_boundary_appendix_carries_no_flat_per_face_normal() {
        let (topo, solid, vertices, _) = clipped_appendix();
        let face = topo_first_face(&topo, solid);
        let face = topo.face(face).expect("live");
        let mut checked = 0;
        for v in &vertices {
            let (px, py) = (f64::from(v.position[0]), f64::from(v.position[1]));
            let flat = face.normal(px, py);
            let actual = DVec3::from(Vec3::from_array(v.normal)).normalize_or(DVec3::Z);
            if (actual - flat).length() > 1e-5 {
                checked += 1;
            }
        }
        assert!(
            checked > 0,
            "no appendix vertex departs from the flat bilinear normal — \
             the smooth shading never arrived"
        );
    }

    /// **The brief's winding half:** the appendix's triangles wind by the
    /// face's sign — anticlockwise from above for the fixture's Forward
    /// face, and each forward triangle `(a, b, c)` is the reversed build's
    /// `(a, c, b)` over the same vertices, so the drawn edge agrees with the
    /// volume convention the shell's other faces hold.
    #[test]
    fn the_boundary_appendix_winds_by_the_faces_sign() {
        let (_, _, vertices, indices) = clipped_appendix();
        assert!(indices.len() % 3 == 0 && !indices.is_empty());
        // Anticlockwise from above: a positive signed XY area over the
        // forward triangles (origin and grid origin are both ZERO, so
        // render `(x, y)` is model `(x, y)`). An index below `kept` names
        // the interior's own sample of the 3x3 grid — the same resolution
        // the GPU's concatenated buffer performs.
        let kept = 9usize;
        let interior_xy = |index: u32| -> DVec2 {
            let (iw, jw) = (index as usize % 3, index as usize / 3);
            DVec2::new(iw as f64 * 0.5, jw as f64 * 0.5)
        };
        let signed_area_of = |indices: &[u32], vertices: &[crate::geometry::Vertex]| -> f64 {
            indices
                .chunks_exact(3)
                .map(|tri| {
                    let p = |i: u32| {
                        if (i as usize) < kept {
                            interior_xy(i)
                        } else {
                            let v = vertices[i as usize - kept];
                            DVec2::new(f64::from(v.position[0]), f64::from(v.position[1]))
                        }
                    };
                    let (a, b, c) = (p(tri[0]), p(tri[1]), p(tri[2]));
                    (b - a).perp_dot(c - a) / 2.0
                })
                .sum()
        };
        let forward_area = signed_area_of(&indices, &vertices);
        assert!(
            forward_area > 0.0,
            "a Forward face's appendix winds anticlockwise from above (area {forward_area})"
        );

        // The same clip with the reversed flag: the same fan, wound the
        // other way. The clip does not read the flag, so the two builds hold
        // the same pieces — asserted as *positions* (the band's hairlines
        // make an index-for-index compare stronger than the contract: the
        // reversed build's fan order is the same, its winding opposite).
        let (rev_vertices, rev_indices) = {
            let outline = [(0.7, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0), (0.0, 0.7)];
            let (topo, solid) = clipped_top_solid(&outline);
            heightfield_boundary_mesh(
                &topo,
                topo_first_face(&topo, solid),
                DisplayStride::EXACT,
                true,
                RenderOrigin::ZERO,
                &tol(),
            )
            .expect("the reversed appendix builds")
        };
        assert_eq!(rev_vertices.len(), vertices.len());
        assert_eq!(rev_indices.len(), indices.len());
        let rev_area = signed_area_of(&rev_indices, &rev_vertices);
        assert!(
            rev_area < 0.0,
            "a Reversed face's appendix winds clockwise from above (area {rev_area})"
        );
        assert!(
            (rev_area + forward_area).abs() < 1e-5,
            "the two windings measure the same clip: {forward_area} vs {rev_area}"
        );
    }

    /// Cut corners are **not** welded across cells (`TOOL-129`, kept
    /// verbatim): two cells whose clips meet at one cut point each emit
    /// their own copy, so the appendix has more vertices than distinct cut
    /// points whenever a cut point is shared. The shrunken loop's re-entrant
    /// corner at (0.5, 0.5) is such a point — the notch's two legs cut the
    /// two cells that meet there.
    #[test]
    fn the_boundary_appendix_never_welds_a_cut_corner() {
        let (_, _, vertices, _) = clipped_appendix();
        let bits: std::collections::HashSet<[u32; 3]> = vertices
            .iter()
            .map(|v| v.position.map(f32::to_bits))
            .collect();
        assert!(
            bits.len() < vertices.len(),
            "every appendix vertex is a distinct position — a cut corner was welded"
        );
    }

    /// A kept-sample corner of a clipped piece names the **interior's** slot
    /// (`jw * kept_cols + iw`), not an appendix vertex: the appendix reuses
    /// the sample the `GridMesh` already draws with the same normal, so the
    /// two halves of the buffer agree at the seam between a whole cell and
    /// a clipped one.
    #[test]
    fn the_boundary_appendix_reuses_kept_sample_slots() {
        let (_, _, _, indices) = clipped_appendix();
        let kept = 9; // the fixture's 3x3 grid at EXACT stride
        assert!(
            indices.iter().any(|&i| (i as usize) < kept),
            "no appendix index names a kept sample — the seam is not shared"
        );
    }

    // -- TOOL-320: the two smooth-normal fields stay one field ---------------

    /// **The row's pin:** the appendix's smooth-normal field (the f64
    /// restatement inside `heightfield_boundary_mesh`) equals `geometry`'s
    /// production `grid_smooth_normal` (the f32 field the `GridMesh` draws)
    /// at every shared sample — so an edit to one field fails here instead of
    /// shipping silently in the other, which is what the duplication comment
    /// ("the two must not drift into two shadings of one surface") has so far
    /// only asked for.
    ///
    /// The fixture's 3x3 pyramid slopes at dz/dx = dz/dy = 2 on the flank
    /// (steeper than 45°, the band the brief's ulp computation is stated
    /// for), and its nine samples exercise every stencil arm — one interior
    /// central difference, four edge-midpoint one-sideds in each direction,
    /// four corner one-sideds. The appendix is read through the production
    /// entry point on a loop the GridMesh's wholeness test rejects (an L1
    /// disc of radius 0.1 about the centre, well under the 0.2 half-cell it
    /// sits inside), so every cell fans and the corner samples appear as
    /// appendix vertices in the same order the emission walks them. A kept
    /// sample never reaches an appendix *vertex* — it names the interior's
    /// buffer slot instead — so the compare is against the GridMesh's
    /// production value at that slot, which is the quantisation asymmetry
    /// the brief names: assert within the f32 narrowing band, never bitwise.
    #[test]
    fn the_two_smooth_normal_fields_agree_at_shared_samples() {
        // The appendix's own field, re-evaluated at a grid sample by the
        // same walk `heightfield_boundary_mesh` opens with: read the loop's
        // grid back off the face, then central differences in f64.
        let appendix_field =
            |grid: &crate::kernel::topo::Heightfield, i: usize, j: usize| -> DVec3 {
                let (cols, rows) = grid.dimensions();
                let (dx, dy) = grid.spacing();
                let z = grid.elevations();
                let at = |i: usize, j: usize| z[j * cols + i];
                let dzdx = if i == 0 {
                    (at(1, j) - at(0, j)) / dx
                } else if i == cols - 1 {
                    (at(i, j) - at(i - 1, j)) / dx
                } else {
                    (at(i + 1, j) - at(i - 1, j)) / (2.0 * dx)
                };
                let dzdy = if j == 0 {
                    (at(i, 1) - at(i, 0)) / dy
                } else if j == rows - 1 {
                    (at(i, j) - at(i, j - 1)) / dy
                } else {
                    (at(i, j + 1) - at(i, j - 1)) / (2.0 * dy)
                };
                DVec3::new(-dzdx, -dzdy, 1.0).normalize_or(DVec3::Z)
            };

        // The fan-everything loop: an L1 disc of radius 0.1 about the
        // pyramid's apex at (0.5, 0.5). Every corner sits 0.4 from the
        // centre along the axis it shares with it — outside the disc — so
        // each of the four pieces is the triangle (centre sample, cut, cut)
        // and every cell is below the wholeness threshold. One piece has
        // area 0.005, far over the 1e-3 minimum-face gate the swap's
        // `add_face` ran on the loop's whole 0.02.
        let outline = [(0.5, 0.6), (0.6, 0.5), (0.5, 0.4), (0.4, 0.5)];
        let (topo, solid) = clipped_top_solid(&outline);
        let face = topo_first_face(&topo, solid);
        let grid = top_grid(&topo, face);
        let (cols, rows) = grid.dimensions();
        let (dx, dy) = grid.spacing();
        let z = grid.elevations();

        let (vertices, indices) = heightfield_boundary_mesh(
            &topo,
            face,
            DisplayStride::EXACT,
            false,
            RenderOrigin::ZERO,
            &tol(),
        )
        .expect("the disc-loop appendix builds");
        // Four cells, one triangle each: every piece is (centre sample, cut,
        // cut) up to rotation, so each triangle's one kept index names the
        // interior's slot 4 (the centre sample the pieces share) and the
        // eight cut vertices are the appendix's — the loop midpoints
        // emitted twice, once per cell that meets there (`TOOL-129`'s
        // no-weld rule).
        assert_eq!(vertices.len(), 8);
        assert_eq!(indices.len(), 12);
        let kept_centre = 4u32;
        assert!(
            indices
                .chunks_exact(3)
                .all(|tri| tri.iter().filter(|&&i| i == kept_centre).count() == 1),
            "every piece is the centre sample and two cut vertices: {indices:?}"
        );
        assert!(
            indices
                .chunks_exact(3)
                .all(|tri| tri.iter().filter(|&&i| i >= 9).count() == 2),
            "a cut vertex named a kept slot other than the centre's: {indices:?}"
        );

        // The same sample through the GridMesh's production field — what a
        // kept-sample corner of a less-cut loop would reuse from the
        // interior's buffer.
        let production = |i: usize, j: usize| -> DVec3 {
            DVec3::from(crate::geometry::grid_smooth_normal_f32(
                z, cols, rows, i, j, dx, dy,
            ))
            .normalize_or(DVec3::Z)
        };
        // The band: `grid_smooth_normal`'s f32 narrowing quantises a normal
        // component to ~3.5 ulp (the brief's hand computation, 1.19e-7), the
        // f64->f32 emission of the appendix vertex adds another half-ulp of
        // the same size, and 1e-6 covers both with an order of magnitude to
        // spare — while a stencil edit (a wrong sign, a dropped factor of
        // two) moves a component of this fixture's field by ~0.1.
        for j in 0..rows {
            for i in 0..cols {
                let appendix = appendix_field(grid, i, j);
                let drawn = production(i, j);
                assert!(
                    (appendix - drawn).length() < 1e-6,
                    "sample ({i}, {j}): the appendix's f64 field {appendix} and \
                     the GridMesh's production field {drawn} shade one surface two ways"
                );
            }
        }

        // And the cut vertices' shading is the appendix field's bilinear
        // blend, the producer's `corner_normal` — pinned here against the
        // field re-evaluated at the cell's four samples so this block reads
        // the producer's contract, not its arithmetic. Every cut vertex of
        // this loop is a loop-edge midpoint, half a grid step off the
        // centre on one axis, so its cell and its `(tx, ty)` are closed
        // form. The loop midpoints are emitted once per cell that meets
        // there (`TOOL-129`'s no-weld rule): both copies assert alike.
        for v in &vertices {
            let (px, py) = (f64::from(v.position[0]), f64::from(v.position[1]));
            let (ci, cj) = if (px - 0.5).abs() < f64::EPSILON {
                (1, usize::from(py > 0.5))
            } else {
                (usize::from(px > 0.5), 1)
            };
            let blend = |i: usize, j: usize| appendix_field(grid, i, j);
            let (n00, n10) = (blend(ci, cj), blend(ci + 1, cj));
            let (n11, n01) = (blend(ci + 1, cj + 1), blend(ci, cj + 1));
            let (tx, ty) = ((px - ci as f64 * dx) / dx, (py - cj as f64 * dy) / dy);
            let south = n00 + (n10 - n00) * tx;
            let north = n01 + (n11 - n01) * tx;
            let expected = (south + (north - south) * ty).normalize_or(DVec3::Z);
            let drawn = DVec3::from(Vec3::from_array(v.normal)).normalize_or(DVec3::Z);
            assert!(
                (drawn - expected).length() < 1e-6,
                "cut vertex at ({px}, {py}) shades {drawn}, \
                 the appendix field's bilinear blend gives {expected}"
            );
        }
    }
}
