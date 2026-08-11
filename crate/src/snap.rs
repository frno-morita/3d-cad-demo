//! Object snaps and drawing constraints. Owned by task `3.0`.
//!
//! Candidates come from geometry, not from a mesh: arc centres, quadrants and
//! tangents are derived **exactly** from `Arc`. Ranking is Rhino's — snap-kind
//! priority first, then pixel distance, so `End` beats `Near` at equal distance.
//!
//! **Everything here is f64** (`AGENTS.md` invariant 2). A snap is what the next
//! drawn point *is*, so narrowing it would cap every construction at the f32
//! resolution of the model bound (~1e-3 m at 1e4 m, D8) — a hundred times
//! coarser than `Tolerance::DEFAULT_JOIN`, which is what decides whether the
//! geometry the user then draws still joins the geometry they snapped to.
//!
//! # Two halves, and the camera lives in only one
//!
//! [`Snapper::shell_candidates`] / [`Snapper::edge_candidates`] /
//! [`Snapper::curve_candidates`] answer *what could be snapped to*, from the
//! geometry alone; [`Snapper::best`] answers *which one the pointer is on*, and
//! is the only half that needs a camera. Splitting them is what lets the
//! geometry be tested without a viewport, and lets a caller gather candidates
//! from several sources and rank them once.
//!
//! # Two sources, one ranking (`3.12`)
//!
//! A solid's [`Topology`] is not the only thing on screen: since `3.5` a drawn
//! [`DrawnCurve`] is a document object that renders and saves, and the oldest
//! workflow in CAD is to draw the setting-out grid first and build to it. So
//! [`Snapper::curve_candidates`] generates from the document's curves what
//! [`Snapper::shell_candidates`] generates from a shell, into the **same list**,
//! ranked by the **same rule** — a curve `End` therefore beats a solid `Near`
//! exactly as a solid `End` does, and a hit is a hit whatever produced it.
//!
//! What differs is only what the geometry offers. A polyline segment is a
//! straight line, so it yields what a straight edge yields (`Mid`, `Near`, and
//! `Perpendicular` given a reference) and nothing arc-derived; that is not a
//! second policy but the same [`Snapper::push_curve`] body, which is why
//! adding the source could not change what a solid answers. `End` is the one
//! kind neither source takes from the curve geometry: it names an *entity* —
//! a `Vertex` for a shell, a picked corner for a polyline — so each generator
//! emits it once per distinct entity rather than once per use, and an interior
//! corner of a polyline is an `End` for the same reason Rhino makes it one.
//!
//! Gathering order is shells, then curves in arena order; ties inside one kind
//! and one pixel distance therefore go to the solid, deterministically.
//!
//! # Strict kind priority is not a preference — it is what makes six of the
//! seven kinds reachable
//!
//! `Near` is *defined* as the closest point of an edge to the pointer, so for
//! any edge it is a lower bound on the pixel distance of every other candidate
//! that lies on that edge — `End`, `Mid`, `Quadrant`, `Perpendicular` and
//! `Tangent` all do. Rank by distance alone and `Near` wins every single time,
//! and no other snap on a curve is ever reachable. That is asserted directly by
//! `near_is_a_lower_bound_on_every_other_candidate_on_the_same_edge`, and it is
//! the reason `Near` is off in [`SnapKindSet::DEFAULT`] as well as last in
//! priority: Rhino ships it off for the same reason.
//!
//! # The pixel scale is evaluated at each candidate, not once per query
//!
//! This is the difference from [`Gumball`](crate::gumball::Gumball), and it is
//! deliberate. A gumball is one rigid object at one depth, so it converts pixels
//! to metres once at its origin. Snap candidates are scattered through the
//! model at *different* depths, and under perspective a candidate twice as far
//! away covers half as many pixels — so a single scale would make far geometry
//! grabbable from far too great a screen distance and near geometry from far too
//! small a one. Each candidate therefore gets its own
//! [`OrbitCamera::pixels_per_metre_at`]. Under orthographic that call is
//! constant and the two policies agree, which is why the mistake survives a
//! plan-view test and only shows up in a perspective one.
//!
//! # Exactness, and the single exception
//!
//! Every candidate but one is closed form: a vertex point, a parameter midpoint,
//! `Arc::center`, a quadrant taken from the arc's own frame axes rather than
//! from `subs` (`subs(PI/2)` carries `cos(PI/2) = 6.1e-17`, so it is *not* the
//! quadrant point), and the two closed-form solutions for perpendicular and
//! tangent. The exception is `Near` **on an arc**: the nearest point of a circle
//! to a line is not a closed-form quantity, so it is bracketed by sampling and
//! refined (see [`nearest_arc_parameter`]). One more reason it ranks last.
//!
//! # Room left (D12)
//!
//! `Intersection` (Rhino's `Int`) needs pairwise edge/edge intersection and is
//! not built here. What is left for it: [`SnapKind`] priorities are spaced ten
//! apart so a new kind slots in without renumbering, [`SnapKindSet`] bit indices
//! are assigned explicitly and permanently so adding a kind cannot change what a
//! stored set means, and [`SnapSource`] is an enum precisely so a candidate
//! generated from *two* edges can name both. Grid and CPlane snaps (Phase 5) are
//! the same shape and want the same three extensions.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use glam::DVec3;

use crate::camera::{OrbitCamera, Ray};
use crate::kernel::geom::{Arc, Line3};
use crate::kernel::geotrait::ParametricCurve;
use crate::kernel::tol::Tolerance;
use crate::kernel::topo::{Curve, EdgeId, ShellId, Topology, VertexId};
use crate::model::{DrawnCurve, DrawnCurveId};
use crate::pick::{ray_point_distance, ray_segment_nearest};

/// Samples used to bracket the nearest point of an arc to the pointer ray.
///
/// The distance from a circle to a line has at most two local minima, so a
/// bracket is safe as long as the sample spacing cannot step over a basin. At 24
/// samples the widest spacing is `2 * PI / 24 = 0.26` rad over a full circle.
const ARC_NEAR_SAMPLES: usize = 24;

/// Ternary-search refinements inside that bracket.
///
/// Each removes a third, so 72 of them shrink the initial `2 * 0.26` rad bracket
/// by `(2/3)^72 = 2.1e-13`, to about `1.1e-13` rad. Even at the 1e4 m model
/// bound (D8) that is `1.1e-9` m of arc — two orders inside
/// `Tolerance::DEFAULT_LINEAR`. The count is fixed rather than
/// convergence-tested so the answer is deterministic.
const ARC_NEAR_REFINEMENTS: usize = 72;

/// A kind of object snap, in Rhino's vocabulary.
///
/// The variants are the ones derivable **exactly** from a `Vertex`/`Edge`
/// topology carrying `Line` and `Arc` geometry. `Int` (intersection), `Knot` and
/// `Point` are absent because the first needs curve/curve intersection and the
/// other two need entities the model does not have yet; see the module docs for
/// what has been left in place for them.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SnapKind {
    /// An edge's endpoint — a real `Vertex`, so snapping to it can later be made
    /// to *share* that vertex rather than merely coincide with it.
    End,
    /// The parameter midpoint of an edge. Both curve types parameterise so that
    /// this is also the arc-length midpoint: `Line` on `[0, 1]` proportionally,
    /// `Arc` by angle.
    Mid,
    /// The centre of an arc's carrier circle. The only kind that does **not**
    /// lie on the edge it came from.
    Center,
    /// A point of an arc at 0, 90, 180 or 270 degrees in the arc's own frame,
    /// kept only where that angle is inside the sweep.
    Quadrant,
    /// A point where the edge is perpendicular to the line joining it to the
    /// reference point. Needs a reference; a straight edge has at most one, an
    /// arc has two.
    Perpendicular,
    /// A point where the *tangent* to an arc passes through the reference point.
    /// Needs a reference, which must be in the arc's plane and outside its
    /// circle.
    Tangent,
    /// The closest point of the edge to the pointer. Always available, always
    /// last — see the module docs.
    Near,
}

impl SnapKind {
    /// Every kind, in priority order.
    pub const ALL: [Self; 7] = [
        Self::End,
        Self::Mid,
        Self::Center,
        Self::Quadrant,
        Self::Perpendicular,
        Self::Tangent,
        Self::Near,
    ];

    /// Ranking priority: **lower wins**, and it is compared before distance.
    ///
    /// Spaced ten apart so a later kind can be inserted without renumbering the
    /// others (D12). The three adjacencies that are load bearing, each pinned by
    /// a test:
    ///
    /// - **Everything beats `Near`**, because `Near` is a lower bound on every
    ///   other on-curve candidate of the same edge. Without this the other six
    ///   kinds are unreachable, not merely deprioritised.
    /// - **`End` beats `Mid`**, because a short edge puts its midpoint inside
    ///   the pick radius of its own endpoints, and an endpoint is the one
    ///   candidate that is also a topological entity.
    /// - **`Center` beats `Quadrant`**, because an arc drawn small enough puts
    ///   all four quadrants within a pick radius of the centre, and the centre
    ///   is then the only one of the five that is distinguishable.
    ///
    /// `Perpendicular` and `Tangent` rank below the four unconditional kinds
    /// because they are *constructions* against a reference point the user may
    /// not currently be thinking about, and above `Near` because they are exact.
    pub const fn priority(self) -> u8 {
        match self {
            Self::End => 10,
            Self::Mid => 20,
            Self::Center => 30,
            Self::Quadrant => 40,
            Self::Perpendicular => 50,
            Self::Tangent => 60,
            Self::Near => 90,
        }
    }

    /// This kind's permanent bit in a [`SnapKindSet`].
    ///
    /// Assigned explicitly, not derived from the variant order or from
    /// [`SnapKind::priority`]: a set is a *setting*, so inserting a kind must
    /// not silently change what an already-stored set means.
    const fn bit(self) -> u32 {
        1 << match self {
            Self::End => 0,
            Self::Mid => 1,
            Self::Center => 2,
            Self::Quadrant => 3,
            Self::Perpendicular => 4,
            Self::Tangent => 5,
            Self::Near => 6,
        }
    }
}

/// Which snap kinds are switched on.
///
/// A bitset rather than a `Vec<SnapKind>` or a struct of `bool`s: it is `Copy`,
/// it has no order to disagree with [`SnapKind::priority`], and it cannot hold a
/// kind twice. `u32` rather than the `u8` today's seven kinds would fit in,
/// because widening a stored bitfield later is exactly the breaking change D12
/// asks to avoid and the spare 25 bits cost nothing.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct SnapKindSet(u32);

impl SnapKindSet {
    /// No kinds. A snapper holding this produces no candidates at all, which is
    /// how "snapping off" is expressed — there is no separate flag.
    pub const EMPTY: Self = Self(0);

    /// Every kind, `Near` included.
    pub const ALL: Self = Self(
        SnapKind::End.bit()
            | SnapKind::Mid.bit()
            | SnapKind::Center.bit()
            | SnapKind::Quadrant.bit()
            | SnapKind::Perpendicular.bit()
            | SnapKind::Tangent.bit()
            | SnapKind::Near.bit(),
    );

    /// Everything except [`SnapKind::Near`].
    ///
    /// `Near` matches *everywhere* along every edge, so leaving it on means the
    /// pointer is captured whenever it is over any geometry at all — which is
    /// why Rhino also ships it off. Priority already stops it outranking the
    /// others; this stops it firing where nothing else would have.
    pub const DEFAULT: Self = Self(Self::ALL.0 & !SnapKind::Near.bit());

    /// Is `kind` switched on?
    pub const fn contains(self, kind: SnapKind) -> bool {
        self.0 & kind.bit() != 0
    }

    /// This set with `kind` switched on.
    pub const fn with(self, kind: SnapKind) -> Self {
        Self(self.0 | kind.bit())
    }

    /// This set with `kind` switched off.
    pub const fn without(self, kind: SnapKind) -> Self {
        Self(self.0 & !kind.bit())
    }

    /// True when no kind is switched on.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The kinds in this set, in [`SnapKind::ALL`] order.
    pub fn iter(self) -> impl Iterator<Item = SnapKind> {
        SnapKind::ALL.into_iter().filter(move |k| self.contains(*k))
    }
}

impl Default for SnapKindSet {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl FromIterator<SnapKind> for SnapKindSet {
    fn from_iter<I: IntoIterator<Item = SnapKind>>(kinds: I) -> Self {
        kinds.into_iter().fold(Self::EMPTY, Self::with)
    }
}

/// The entity a candidate was derived from.
///
/// Generational ids, never indices (`AGENTS.md` invariant 7), so a hit stays
/// meaningful across an edit that compacts an arena — and so a caller can ask
/// what it snapped *to*, not merely where. An enum rather than a bare `EdgeId`
/// because `End` names a `Vertex` and a future `Intersection` will name two
/// edges.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum SnapSource {
    /// An `End` candidate: the vertex itself.
    Vertex(VertexId),
    /// Everything else on a solid: the edge whose geometry produced the point.
    Edge(EdgeId),
    /// A drawn curve (`3.12`) — every kind it offers, corners included.
    ///
    /// The curve and not a part of it, because a
    /// [`DrawnCurveId`] **is** the identity of a drawn curve (invariant 7)
    /// while a corner and a segment are positions within one, and a position is
    /// what the arena reshuffles. `pick::CurveHit` carries a segment index for
    /// its own caller; naming one here would make every `End` at an interior
    /// corner pick arbitrarily between the two segments that meet there.
    Curve(DrawnCurveId),
}

/// One place the pointer could snap to.
///
/// Fields are private and there is exactly **one** construction site, in this
/// module — which is what makes "candidates come from topology, not from a
/// mesh" a checkable claim rather than a comment.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SnapCandidate {
    kind: SnapKind,
    point: DVec3,
    source: SnapSource,
}

impl SnapCandidate {
    /// Which kind of snap this is.
    pub const fn kind(&self) -> SnapKind {
        self.kind
    }

    /// The snapped point, in world space (f64, model coordinates — the
    /// origin offset of invariant 3 is applied at the GPU boundary, not here).
    pub const fn point(&self) -> DVec3 {
        self.point
    }

    /// The entity it came from.
    pub const fn source(&self) -> SnapSource {
        self.source
    }
}

/// The candidate the pointer resolved to, and how far it was in pixels.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SnapHit {
    candidate: SnapCandidate,
    distance_px: f64,
}

impl SnapHit {
    /// The winning candidate.
    pub const fn candidate(&self) -> SnapCandidate {
        self.candidate
    }

    /// Shorthand for `candidate().kind()`.
    pub const fn kind(&self) -> SnapKind {
        self.candidate.kind
    }

    /// Shorthand for `candidate().point()` — the point to draw at and to hand to
    /// the running command.
    pub const fn point(&self) -> DVec3 {
        self.candidate.point
    }

    /// Shorthand for `candidate().source()`.
    pub const fn source(&self) -> SnapSource {
        self.candidate.source
    }

    /// Screen distance from the pointer, in device pixels, measured at *this*
    /// candidate's depth. Always within the snapper's radius.
    pub const fn distance_px(&self) -> f64 {
        self.distance_px
    }

    /// Kind priority first, pixel distance second. The whole ranking rule.
    fn rank(&self) -> (u8, f64) {
        (self.candidate.kind.priority(), self.distance_px)
    }
}

/// Snap settings: which kinds are on, and how close the pointer has to be.
///
/// Settings only — the pointer ray, the reference point and the camera are
/// per-query arguments, because they change every frame while these change when
/// the user clicks a toolbar button.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Snapper {
    kinds: SnapKindSet,
    radius_px: f64,
}

impl Default for Snapper {
    fn default() -> Self {
        Self {
            kinds: SnapKindSet::DEFAULT,
            radius_px: Self::DEFAULT_RADIUS_PX,
        }
    }
}

impl Snapper {
    /// Pixels the pointer captures from — **screen (CSS) pixels**, the unit
    /// Rhino tunes this feel in (`3.9`).
    ///
    /// A `Snapper`'s own [`radius_px`](Snapper::radius_px) is compared against
    /// distances measured in the *query's* pixel space — the unit
    /// `viewport_height_px` is handed to [`Snapper::best`] in, which at the
    /// app boundary is device pixels. A caller whose query space is device
    /// pixels therefore scales this constant by the device pixel ratio before
    /// [`with_radius_px`](Snapper::with_radius_px);
    /// `command::acquire::Acquire` is that caller and owns the scaling. At
    /// ratio 1.0 the units coincide, which is how an unscaled radius passed on
    /// 1x displays and captured at half size on 2x ones.
    ///
    /// Deliberately a *second* constant rather than a reuse of
    /// [`DEFAULT_PICK_RADIUS_PX`](crate::gumball::DEFAULT_PICK_RADIUS_PX): they
    /// have the same value today and are separately adjustable in every CAD
    /// application that exposes either, because grabbing a widget and capturing
    /// a construction point are different acts with different tolerances for
    /// being wrong.
    pub const DEFAULT_RADIUS_PX: f64 = 10.0;

    /// A snapper with `kinds` on and the default radius.
    pub const fn new(kinds: SnapKindSet) -> Self {
        Self {
            kinds,
            radius_px: Self::DEFAULT_RADIUS_PX,
        }
    }

    /// Set the capture radius. `None` unless it is finite and non-negative — a
    /// negative radius would silently disable snapping, which is a state that
    /// already has a spelling ([`SnapKindSet::EMPTY`]).
    pub fn with_radius_px(self, radius_px: f64) -> Option<Self> {
        (radius_px.is_finite() && radius_px >= 0.0).then_some(Self { radius_px, ..self })
    }

    /// The kinds this snapper generates.
    pub const fn kinds(&self) -> SnapKindSet {
        self.kinds
    }

    /// The capture radius, in the pixel space queries are measured in — the
    /// unit `viewport_height_px` is handed to [`Snapper::best`] in, which at
    /// the app boundary is device pixels (see
    /// [`DEFAULT_RADIUS_PX`](Snapper::DEFAULT_RADIUS_PX) for who scales).
    pub const fn radius_px(&self) -> f64 {
        self.radius_px
    }

    /// Every candidate one edge offers.
    ///
    /// `reference` is the point a `Perpendicular` or `Tangent` is constructed
    /// *from* — `Session`'s last picked point in practice. `None` suppresses
    /// both kinds rather than substituting an origin, since a perpendicular to
    /// an unstated reference is not a weaker answer, it is a different one.
    ///
    /// `ray` is used only by [`SnapKind::Near`]. It is taken even when `Near` is
    /// off so that the signature does not change when it is switched on.
    ///
    /// `None` only if the edge handle, or a vertex it names, is dead. A
    /// *degenerate* edge is not an error: it simply yields no curve-derived
    /// candidate, the same way `search_nearest_parameter` refuses it.
    pub fn edge_candidates(
        &self,
        topo: &Topology,
        edge: EdgeId,
        ray: &Ray,
        reference: Option<DVec3>,
        tol: &Tolerance,
    ) -> Option<Vec<SnapCandidate>> {
        let mut out = Vec::new();
        self.push_edge(&mut out, topo, edge, self.kinds, ray, reference, tol)?;
        Some(out)
    }

    /// Every candidate a whole shell offers.
    ///
    /// `End` is generated from `shell_vertices` rather than per edge, so a box
    /// corner shared by three edges contributes one candidate and not three.
    /// Candidate order is deterministic — both shell traversals return
    /// `BTreeSet`s — which is what makes the tie-break below reproducible.
    ///
    /// `None` if any handle in the shell is dead; that is a broken shell, not an
    /// empty one, and `validate` is where it should be reported.
    pub fn shell_candidates(
        &self,
        topo: &Topology,
        shell: ShellId,
        ray: &Ray,
        reference: Option<DVec3>,
        tol: &Tolerance,
    ) -> Option<Vec<SnapCandidate>> {
        let mut out = Vec::new();
        if self.kinds.contains(SnapKind::End) {
            for vertex in topo.shell_vertices(shell)? {
                let point = topo.vertex(vertex)?.point();
                push(&mut out, SnapKind::End, point, SnapSource::Vertex(vertex));
            }
        }
        let per_edge = self.kinds.without(SnapKind::End);
        for edge in topo.shell_edges(shell)? {
            self.push_edge(&mut out, topo, edge, per_edge, ray, reference, tol)?;
        }
        Some(out)
    }

    /// Every candidate one **drawn curve** offers (`3.12`).
    ///
    /// The document's half of the source list, and deliberately the same shape
    /// as [`Snapper::shell_candidates`]: `End` once per distinct corner, then
    /// every segment through the generator a solid's edges already run
    /// ([`Snapper::push_curve`]), so the two sources cannot rank differently or
    /// disagree about what a straight line offers.
    ///
    /// **Every corner is an `End`, not only the two extremities.** An interior
    /// corner is where two segments meet, so it is the end of each of them, and
    /// Rhino's `End` snaps to it — a setting-out polyline whose intermediate
    /// picks could not be built to would be half a grid. Emitted once per
    /// corner rather than once per segment use, the way a shared vertex is.
    ///
    /// **No `Vec` of geometry is retained**: the corners are read from the
    /// document's own [`Polyline`](crate::model::Polyline) and only the
    /// candidate points are kept, so nothing here is a second copy of the curve
    /// that could go stale against an edit.
    ///
    /// Infallible where the shell walk is not: the caller has already resolved
    /// the handle to a live [`DrawnCurve`], and a curve carries no second
    /// handle that could be dead. A curve is never *degenerate* either —
    /// [`DrawnCurve::polyline`] refuses a collapsed segment at the join band —
    /// but the shared generator still checks, because it is the same body an
    /// edge runs.
    pub fn curve_candidates(
        &self,
        curve: DrawnCurveId,
        drawn: &DrawnCurve,
        ray: &Ray,
        reference: Option<DVec3>,
        tol: &Tolerance,
    ) -> Vec<SnapCandidate> {
        // Irrefutable today, and written so that the day `DrawnCurve::Arc` is
        // minted this stops compiling — the guard `draw_curves`, `App::curve_at`
        // and the marquee all keep, and here for a sharper reason still: an arc
        // read as its defining corners would offer a `Mid` that is not on the
        // curve and no `Center` at all, which is a snap that lands where nothing
        // is drawn.
        let DrawnCurve::Polyline(polyline) = drawn;
        let source = SnapSource::Curve(curve);
        let mut out = Vec::new();
        if self.kinds.contains(SnapKind::End) {
            for &point in polyline.points() {
                push(&mut out, SnapKind::End, point, source);
            }
        }
        let per_segment = self.kinds.without(SnapKind::End);
        for (start, end) in polyline.segments() {
            let segment = Curve::Line(Line3::new(start, end));
            self.push_curve(&mut out, &segment, source, per_segment, ray, reference, tol);
        }
        out
    }

    /// Rank `candidates` and return the one the pointer is on.
    ///
    /// The only camera-aware half of the module. For each candidate the world
    /// distance to the pointer ray is converted to pixels **at that candidate's
    /// own depth** (module docs), then compared by
    /// [`SnapKind::priority`] first and pixel distance second.
    ///
    /// Dropped silently: anything further than the radius, anything whose pixel
    /// scale is undefined (a degenerate viewport, or a point at or behind the
    /// perspective eye — where a bare `f64` scale would mirror the candidate to
    /// the far side of the screen), and anything non-finite. Ties go to the
    /// earlier candidate, which the deterministic generation order fixes.
    ///
    /// `candidates` is **not** re-filtered against [`Snapper::kinds`]: it is the
    /// caller's list, possibly gathered from several shells, and re-filtering
    /// would silently discard a kind a caller had legitimately produced with a
    /// different snapper.
    pub fn best(
        &self,
        candidates: &[SnapCandidate],
        ray: &Ray,
        camera: &OrbitCamera,
        viewport_height_px: f64,
    ) -> Option<SnapHit> {
        let mut best: Option<SnapHit> = None;
        for candidate in candidates {
            let Some(per_metre) = camera.pixels_per_metre_at(candidate.point, viewport_height_px)
            else {
                continue;
            };
            let distance_px = ray_point_distance(ray, candidate.point) * per_metre;
            if !distance_px.is_finite() || distance_px > self.radius_px {
                continue;
            }
            let hit = SnapHit {
                candidate: *candidate,
                distance_px,
            };
            let better = match &best {
                None => true,
                Some(current) => hit.rank() < current.rank(),
            };
            if better {
                best = Some(hit);
            }
        }
        best
    }

    /// Gather over `shells` **and** `curves`, then rank once: the shape a
    /// pointer-move handler wants.
    ///
    /// The two sources are merged before [`Snapper::best`] sees them rather than
    /// ranked separately and compared afterwards, and that is the whole of
    /// `3.12`'s decision: a second ranking would need a rule for which winner
    /// wins, and any such rule is a preference for one kind of geometry that
    /// [`SnapKind::priority`] does not express. Merged, a curve `End` beats a
    /// solid `Near` for the reason every `End` beats every `Near`.
    ///
    /// `curves` is the document's own iterator — `Document::curves()` yields
    /// exactly this pair — so no copy of the linework is made or kept.
    ///
    /// A shell whose handles are dead is **skipped**, not propagated as a
    /// failure: a stale selection must not stop the pointer snapping to the rest
    /// of the model. Call [`Snapper::shell_candidates`] directly to see that
    /// failure. A curve needs no such rule: the caller iterating the document
    /// holds live curves by construction.
    #[allow(clippy::too_many_arguments)]
    pub fn snap<'c, C>(
        &self,
        topo: &Topology,
        shells: &[ShellId],
        curves: C,
        ray: &Ray,
        camera: &OrbitCamera,
        viewport_height_px: f64,
        reference: Option<DVec3>,
        tol: &Tolerance,
    ) -> Option<SnapHit>
    where
        C: IntoIterator<Item = (DrawnCurveId, &'c DrawnCurve)>,
    {
        let mut candidates = Vec::new();
        for &shell in shells {
            if let Some(found) = self.shell_candidates(topo, shell, ray, reference, tol) {
                candidates.extend(found);
            }
        }
        for (id, curve) in curves {
            candidates.extend(self.curve_candidates(id, curve, ray, reference, tol));
        }
        self.best(&candidates, ray, camera, viewport_height_px)
    }

    /// The per-edge generator both topology entry points run: the edge's own
    /// `End`s, then [`Snapper::push_curve`] for everything its geometry offers.
    ///
    /// `kinds` is passed rather than read from `self` so that
    /// [`Snapper::shell_candidates`] can turn `End` off for the edge pass having
    /// already emitted it once per distinct vertex.
    #[allow(clippy::too_many_arguments)]
    fn push_edge(
        &self,
        out: &mut Vec<SnapCandidate>,
        topo: &Topology,
        edge: EdgeId,
        kinds: SnapKindSet,
        ray: &Ray,
        reference: Option<DVec3>,
        tol: &Tolerance,
    ) -> Option<()> {
        let record = topo.edge(edge)?;
        let curve = record.curve();

        if kinds.contains(SnapKind::End) {
            for vertex in [record.start(), record.end()] {
                let point = topo.vertex(vertex)?.point();
                push(out, SnapKind::End, point, SnapSource::Vertex(vertex));
            }
        }

        self.push_curve(
            out,
            curve,
            SnapSource::Edge(edge),
            kinds,
            ray,
            reference,
            tol,
        );
        Some(())
    }

    /// Everything a piece of **curve geometry** offers, `End` excepted: the one
    /// body a solid's edge and a drawn curve's segment both run (`3.12`).
    ///
    /// Shared rather than copied, and that is what makes "the two sources rank
    /// the same" a property of the code instead of a claim about it: a change to
    /// what a straight line offers reaches both callers or neither. `End` is
    /// **not** here because it names an entity rather than a point on the
    /// geometry — a `Vertex` for an edge, a picked corner for a polyline — and
    /// each caller emits it once per distinct entity, which is a fact only the
    /// caller has.
    ///
    /// What a caller gets therefore depends on the geometry and not on where it
    /// came from: `Center`, `Quadrant` and `Tangent` exist only for an `Arc`, so
    /// today's polyline segment offers `Mid`, `Near` and — given a reference —
    /// `Perpendicular`, exactly as a straight edge does.
    ///
    /// A **degenerate** curve yields nothing here: its midpoint, quadrants and
    /// feet are all one point, which the caller's `End` has already reported.
    /// Not an error — for an edge `validate` is where that is a finding, and a
    /// [`DrawnCurve`]'s constructors refuse one outright.
    #[allow(clippy::too_many_arguments)]
    fn push_curve(
        &self,
        out: &mut Vec<SnapCandidate>,
        curve: &Curve,
        source: SnapSource,
        kinds: SnapKindSet,
        ray: &Ray,
        reference: Option<DVec3>,
        tol: &Tolerance,
    ) {
        if curve.is_degenerate(tol) {
            return;
        }

        if kinds.contains(SnapKind::Mid) {
            let (start, end) = curve.parameter_range();
            push(out, SnapKind::Mid, curve.subs(0.5 * (start + end)), source);
        }

        if let Curve::Arc(arc) = curve {
            if kinds.contains(SnapKind::Center) {
                push(out, SnapKind::Center, arc.center(), source);
            }
            if kinds.contains(SnapKind::Quadrant) {
                for point in quadrant_points(arc) {
                    push(out, SnapKind::Quadrant, point, source);
                }
            }
        }

        if let Some(reference) = reference {
            if kinds.contains(SnapKind::Perpendicular) {
                for t in perpendicular_parameters(curve, reference, tol) {
                    push(out, SnapKind::Perpendicular, curve.subs(t), source);
                }
            }
            if kinds.contains(SnapKind::Tangent) {
                if let Curve::Arc(arc) = curve {
                    for t in tangent_parameters(arc, reference, tol) {
                        push(out, SnapKind::Tangent, arc.subs(t), source);
                    }
                }
            }
        }

        if kinds.contains(SnapKind::Near) {
            if let Some(point) = near_point(curve, ray, tol) {
                push(out, SnapKind::Near, point, source);
            }
        }
    }
}

/// The one construction site for a [`SnapCandidate`], and the one finiteness
/// gate.
///
/// Filtering here rather than in [`Snapper::best`] keeps a `NaN` out of the
/// candidate *list*, so a caller that draws every candidate as a marker cannot
/// be handed one to draw at an undefined position.
fn push(out: &mut Vec<SnapCandidate>, kind: SnapKind, point: DVec3, source: SnapSource) {
    if point.is_finite() {
        out.push(SnapCandidate {
            kind,
            point,
            source,
        });
    }
}

/// The quadrant points of `arc` that lie inside its sweep.
///
/// Built from the frame axes (`center + radius * x_axis`, and so on) rather than
/// from `Arc::subs`, and that is not a micro-optimisation: `subs(PI / 2)`
/// evaluates `cos(PI / 2) = 6.1e-17`, so it returns a point `6.1e-17 * radius`
/// off the axis. The whole claim of this module is that a quadrant comes from
/// the arc rather than from a sampling of it, and `subs` *is* a sampling.
fn quadrant_points(arc: &Arc) -> Vec<DVec3> {
    let (center, radius) = (arc.center(), arc.radius());
    let axes = [arc.x_axis(), arc.y_axis(), -arc.x_axis(), -arc.y_axis()];
    axes.iter()
        .enumerate()
        .filter(|(i, _)| angle_in_range(arc, *i as f64 * FRAC_PI_2).is_some())
        .map(|(_, axis)| center + *axis * radius)
        .collect()
}

/// Normalise `angle` into the arc's own parameter interval, or `None` if the
/// interval does not reach it.
///
/// Same wrap `Arc::search_nearest_parameter` uses internally — the interval is
/// `(start, end)` with `end - start <= 2 * PI`, so the representative in
/// `[start, start + 2 * PI)` is unique — but applied to a *constructed* angle
/// rather than to a measured one, which is why it is here and not reachable
/// through the `Arc` API.
fn angle_in_range(arc: &Arc, angle: f64) -> Option<f64> {
    let (start, end) = arc.parameter_range();
    let t = start + (angle - start).rem_euclid(TAU);
    (t.is_finite() && t <= end).then_some(t)
}

/// Parameters at which the curve is perpendicular to the line joining it to
/// `reference`.
///
/// Closed form for both carriers, and **not** `search_nearest_parameter`: that
/// clamps to the parameter range, so it answers with an endpoint whenever the
/// foot falls off the curve, and an endpoint that is not perpendicular is an
/// `End` snap wearing a `Perpendicular` label.
///
/// - `Line`: the projection parameter, kept only when it is genuinely on the
///   segment.
/// - `Arc`: both solutions of `a sin t = b cos t`, which are the near and far
///   points of the circle along the reference direction. Refused when the
///   reference is on the arc's **axis**, where every point is equidistant and
///   the answer is undetermined — the same rule, and the same tolerance, that
///   `Arc::search_nearest_parameter` refuses on.
fn perpendicular_parameters(curve: &Curve, reference: DVec3, tol: &Tolerance) -> Vec<f64> {
    if !reference.is_finite() {
        return Vec::new();
    }
    match curve {
        Curve::Line(line) => {
            if line.is_degenerate(tol) {
                return Vec::new();
            }
            let direction = line.direction();
            let t = (reference - line.start).dot(direction) / direction.length_squared();
            if !t.is_finite() || !(0.0..=1.0).contains(&t) {
                return Vec::new();
            }
            // A reference *on* the segment has no perpendicular direction to
            // construct along, only a coincident point. Fail closed, following
            // `tol::unit`: a zero vector has no direction.
            if tol.near_zero((reference - line.subs(t)).length()) {
                return Vec::new();
            }
            vec![t]
        }
        Curve::Arc(arc) => {
            let offset = reference - arc.center();
            let (u, v) = (offset.dot(arc.x_axis()), offset.dot(arc.y_axis()));
            let in_plane = u.hypot(v);
            if !in_plane.is_finite() || tol.near_zero(in_plane) {
                return Vec::new();
            }
            let phi = v.atan2(u);
            [phi, phi + PI]
                .into_iter()
                .filter_map(|angle| angle_in_range(arc, angle))
                .collect()
        }
    }
}

/// Parameters at which the tangent to `arc` passes through `reference`.
///
/// Exact, from the arc's own frame. With `reference - center` resolved as
/// `(u, v, w)` in `(x_axis, y_axis, normal)`, the tangency condition
/// `(P(t) - reference) parallel to der(t)` reduces to
/// `u cos t + v sin t = radius`, whose solutions are `atan2(v, u) +/- acos(r/d)`
/// with `d = hypot(u, v)`.
///
/// Three refusals, all forced by that derivation rather than chosen:
///
/// - **`w` must vanish.** `der` has no normal component, so a reference off the
///   arc's plane has no tangent through it at all. Compared against `linear`,
///   not `join`: this is an existence question, and accepting a reference
///   `1e-5` m out of plane would return a "tangent" that misses by that much,
///   where refusing merely costs one snap the user can take another way.
/// - **`d >= radius`**: there is no tangent from inside a circle. Kept as
///   defence in depth and *known to be redundant* — mutation testing this
///   session showed that removing it changes no result, because `acos` of more
///   than one is `NaN` and [`angle_in_range`] rejects a non-finite angle. That
///   is too subtle a thing for the refusal to rest on, which is the same call
///   `Arc::new` records for its own zero-length axis check.
/// - **`d` not within `linear` of `radius`**, where the tangent point *is* the
///   reference and the snap would return the user their own last point.
fn tangent_parameters(arc: &Arc, reference: DVec3, tol: &Tolerance) -> Vec<f64> {
    let offset = reference - arc.center();
    if !offset.is_finite() || !tol.near_zero(offset.dot(arc.normal())) {
        return Vec::new();
    }
    let (u, v) = (offset.dot(arc.x_axis()), offset.dot(arc.y_axis()));
    let distance = u.hypot(v);
    let radius = arc.radius();
    if !distance.is_finite() || distance < radius || tol.near_zero(distance - radius) {
        return Vec::new();
    }
    let phi = v.atan2(u);
    let half = (radius / distance).acos();
    if !half.is_finite() {
        return Vec::new();
    }
    [phi - half, phi + half]
        .into_iter()
        .filter_map(|angle| angle_in_range(arc, angle))
        .collect()
}

/// The point of `curve` closest to the pointer ray.
///
/// `None` for a degenerate curve, following the rest of the kernel: the nearest
/// *point* of a collapsed edge is obvious while its parameter is not, and `End`
/// has already reported that point.
fn near_point(curve: &Curve, ray: &Ray, tol: &Tolerance) -> Option<DVec3> {
    if curve.is_degenerate(tol) {
        return None;
    }
    match curve {
        // The distance is `pick.rs`'s to compute and this module's to discard:
        // `Snapper::best` re-measures every candidate in *pixels*, so a metre
        // distance taken here would be ranked against nothing.
        Curve::Line(line) => {
            let (_, point) = ray_segment_nearest(ray, line.start, line.end);
            Some(point)
        }
        Curve::Arc(arc) => Some(arc.subs(nearest_arc_parameter(arc, ray))),
    }
}

/// Parameter of the point of `arc` closest to `ray`: sample to bracket, then
/// ternary-search.
///
/// The one numerically-solved quantity in this module. Minimising the distance
/// from a circle to a line is a quartic in the half-angle tangent, and a
/// closed-form quartic here would be less accurate than this search as well as
/// far harder to read — the objective itself is evaluated exactly, which is what
/// bounds the error at the bracket width rather than at the conditioning of a
/// radical.
///
/// The bracket is the sample either side of the discrete minimum. That is safe
/// because the distance from a circle to a line has at most two local minima and
/// [`ARC_NEAR_SAMPLES`] cannot step over either basin. The residual case — a ray
/// grazing the circle, where one basin narrows — leaves the two minima nearly
/// equal in value, so picking the other one moves the answer by less than the
/// pick radius, and `Near` ranks last regardless.
fn nearest_arc_parameter(arc: &Arc, ray: &Ray) -> f64 {
    let (start, end) = arc.parameter_range();
    let step = (end - start) / ARC_NEAR_SAMPLES as f64;
    let distance = |t: f64| ray_point_distance(ray, arc.subs(t));

    let mut best = usize::MAX;
    let mut best_distance = f64::INFINITY;
    for i in 0..=ARC_NEAR_SAMPLES {
        let d = distance(start + step * i as f64);
        if d < best_distance {
            best_distance = d;
            best = i;
        }
    }
    if best == usize::MAX {
        // Every sample was NaN: the arc's frame is broken. Hand back the start
        // of the range and let `push`'s finiteness gate drop the candidate.
        return start;
    }

    let mut low = start + step * best.saturating_sub(1) as f64;
    let mut high = start + step * (best + 1).min(ARC_NEAR_SAMPLES) as f64;
    for _ in 0..ARC_NEAR_REFINEMENTS {
        let third = (high - low) / 3.0;
        let (a, b) = (low + third, high - third);
        if distance(a) <= distance(b) {
            high = b;
        } else {
            low = a;
        }
    }
    0.5 * (low + high)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::Projection;
    use crate::kernel::topo::id::{EntityId, FaceRole, FeatureId, NameRole, PersistentName};
    use crate::kernel::topo::{test_shapes, TopoHandle};
    use crate::model::Document;

    /// Distance assertions use a margin rather than the tolerance boundary; see
    /// the `0.1` session-log entry in `PLAN.md`.
    const EPS: f64 = 1e-9;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    /// Two distinct generating faces, which is all a test name needs to be well
    /// formed. The naming scheme itself is `0.3`'s and is exercised there.
    fn a_name() -> PersistentName {
        let role = NameRole::edge(
            FaceRole::Sweep { profile_edge: 0 },
            FaceRole::Sweep { profile_edge: 1 },
        )
        .expect("two distinct generating faces");
        PersistentName::new(FeatureId::new(1), role)
    }

    /// A camera on the +X axis looking back at the origin, so the screen plane
    /// is YZ and `pixels_per_metre_at` depends only on `distance - point.x`.
    /// Every ranking assertion below is hand-computable from that.
    fn camera(distance: f64, projection: Projection) -> OrbitCamera {
        OrbitCamera {
            target: DVec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            distance,
            fov_y: 60.0_f64.to_radians(),
            projection,
            z_near: 0.1,
            z_far: 5_000.0,
        }
    }

    /// The ray down the camera's own view axis: `-X`, from the eye.
    fn axis_ray(camera: &OrbitCamera) -> Ray {
        Ray::new(camera.eye(), camera.forward()).expect("a unit forward direction")
    }

    /// One free-standing edge — no loop, no face, no shell. `add_vertex` and
    /// `add_edge` check references and nothing else, which is exactly what makes
    /// a per-edge snap testable without building a closed solid.
    fn lone_edge(curve: Curve, start: DVec3, end: DVec3) -> (Topology, EdgeId) {
        let mut topo = Topology::new();
        let a = topo.add_vertex(start, a_name());
        let b = topo.add_vertex(end, a_name());
        let edge = topo
            .add_edge(a, b, curve, a_name())
            .expect("both vertices live");
        (topo, edge)
    }

    /// A straight edge along Y at the origin.
    fn straight_edge(half_length: f64) -> (Topology, EdgeId) {
        let (a, b) = (
            DVec3::new(0.0, -half_length, 0.0),
            DVec3::new(0.0, half_length, 0.0),
        );
        lone_edge(Curve::Line(Line3::new(a, b)), a, b)
    }

    /// An arc in the XY plane about the origin. `x_ref = +X` and `normal = +Z`
    /// are both exactly representable, so `x_axis` comes back as `X` and
    /// `y_axis` as `Y` with no rounding — which is what lets the quadrant test
    /// below assert exact equality.
    fn arc_in_xy(radius: f64, sweep: f64) -> Arc {
        Arc::new(
            DVec3::ZERO,
            radius,
            DVec3::X,
            DVec3::Z,
            (0.0, sweep),
            &tol(),
        )
        .expect("a well-formed arc")
    }

    fn arc_edge(arc: Arc) -> (Topology, EdgeId) {
        let (start, end) = arc.parameter_range();
        let (a, b) = (arc.subs(start), arc.subs(end));
        lone_edge(Curve::Arc(arc), a, b)
    }

    /// The source a solids-only query passes: no drawn curves at all.
    ///
    /// Written out rather than inlined so that the regression tests below say
    /// what they are testing — `3.12` added the second source, and "the ranking
    /// over solids alone is unmoved" is only a claim if the empty case is named.
    fn no_curves() -> std::iter::Empty<(DrawnCurveId, &'static DrawnCurve)> {
        std::iter::empty()
    }

    /// A drawn curve in a real [`Document`], which is where a
    /// [`DrawnCurveId`] comes from — minting one by hand would test a handle
    /// nothing produced.
    fn drawn(points: Vec<DVec3>, closed: bool) -> (Document, DrawnCurveId) {
        let curve = match closed {
            true => DrawnCurve::closed_polyline(points, &tol()),
            false => DrawnCurve::polyline(points, &tol()),
        }
        .expect("finite, distinct corners");
        let mut document = Document::default();
        let id = document.add_curve(curve);
        (document, id)
    }

    fn kinds_of(candidates: &[SnapCandidate], kind: SnapKind) -> Vec<SnapCandidate> {
        candidates
            .iter()
            .copied()
            .filter(|c| c.kind == kind)
            .collect()
    }

    fn all_kinds() -> Snapper {
        Snapper::new(SnapKindSet::ALL)
    }

    /// A hand-built candidate for the ranking tests, which never resolve the
    /// source — [`Snapper::best`] takes points, not handles, and that separation
    /// is what lets ranking be tested without a topology at all.
    fn candidate(kind: SnapKind, point: DVec3) -> SnapCandidate {
        SnapCandidate {
            kind,
            point,
            source: SnapSource::Edge(EdgeId::from_entity(EntityId::new(0, 0))),
        }
    }

    // -- the ranking rule --------------------------------------------------

    /// Priorities must be a strict total order, or "kind first" is not a rule.
    /// Also pins the direction: `End` first, `Near` last.
    #[test]
    fn snap_kind_priorities_are_distinct_and_put_end_first_and_near_last() {
        let mut priorities: Vec<u8> = SnapKind::ALL.iter().map(|k| k.priority()).collect();
        let sorted = priorities.clone();
        priorities.sort_unstable();
        priorities.dedup();
        assert_eq!(priorities.len(), SnapKind::ALL.len(), "priorities collide");
        assert_eq!(sorted, priorities, "SnapKind::ALL is not in priority order");
        assert_eq!(
            SnapKind::End.priority(),
            *priorities.first().expect("non-empty")
        );
        assert_eq!(
            SnapKind::Near.priority(),
            *priorities.last().expect("non-empty")
        );
    }

    /// **The reason strict priority exists.** `Near` is the minimum over the
    /// whole curve, so it can never be further from the pointer than any other
    /// candidate lying on that curve. Rank by distance alone and it wins every
    /// time, making the other six kinds unreachable rather than merely
    /// deprioritised.
    ///
    /// Asserted over a straight edge and an arc, from a fan of rays, against
    /// every on-curve kind — `Center` is excluded because it is the one kind
    /// that is *not* on the curve.
    #[test]
    fn near_is_a_lower_bound_on_every_other_candidate_on_the_same_edge() {
        let snapper = all_kinds();
        let reference = DVec3::new(3.0, 4.0, 0.0);
        let cases = [straight_edge(1.0), arc_edge(arc_in_xy(1.0, TAU))];

        for (topo, edge) in cases {
            for i in -4i32..=4 {
                for j in -4i32..=4 {
                    let origin = DVec3::new(6.0, f64::from(i) * 0.4, f64::from(j) * 0.4);
                    let ray = Ray::new(origin, -DVec3::X).expect("unit direction");
                    let candidates = snapper
                        .edge_candidates(&topo, edge, &ray, Some(reference), &tol())
                        .expect("live edge");
                    let near = kinds_of(&candidates, SnapKind::Near);
                    assert_eq!(near.len(), 1, "every live edge offers exactly one Near");
                    let near_distance = ray_point_distance(&ray, near[0].point);
                    for candidate in &candidates {
                        if candidate.kind == SnapKind::Center {
                            continue;
                        }
                        let d = ray_point_distance(&ray, candidate.point);
                        assert!(
                            near_distance <= d + EPS,
                            "{:?} at {d} beats Near at {near_distance}",
                            candidate.kind
                        );
                    }
                }
            }
        }
    }

    /// The sentence in the task title, made executable: an `End` further from
    /// the pointer than a `Near` still wins, as long as both are inside the
    /// radius.
    #[test]
    fn an_end_snap_beats_a_strictly_nearer_near_snap() {
        let camera = camera(10.0, Projection::Perspective);
        let (topo, edge) = straight_edge(1.0);
        let snapper = all_kinds();
        // Aim a little inboard of the +Y endpoint: `Near` lands exactly on the
        // ray, `End` is 0.05 m away along the edge.
        let origin = DVec3::new(10.0, 0.95, 0.0);
        let ray = Ray::new(origin, -DVec3::X).expect("unit direction");
        let candidates = snapper
            .edge_candidates(&topo, edge, &ray, None, &tol())
            .expect("live edge");

        let near = kinds_of(&candidates, SnapKind::Near);
        assert!(
            ray_point_distance(&ray, near[0].point) < 1e-12,
            "Near is on the ray"
        );

        let hit = snapper
            .best(&candidates, &ray, &camera, 900.0)
            .expect("something inside the radius");
        assert_eq!(hit.kind(), SnapKind::End);
        assert!(hit.distance_px() > 0.0, "and it is the further of the two");
    }

    /// Within one kind the ranking is pure pixel distance.
    #[test]
    fn within_one_kind_the_nearer_candidate_wins() {
        let camera = camera(10.0, Projection::Perspective);
        let (topo, edge) = straight_edge(1.0);
        let snapper = Snapper::new(SnapKindSet::EMPTY.with(SnapKind::End))
            .with_radius_px(50.0)
            .expect("finite radius");
        let ray = Ray::new(DVec3::new(10.0, 0.9, 0.0), -DVec3::X).expect("unit direction");
        let candidates = snapper
            .edge_candidates(&topo, edge, &ray, None, &tol())
            .expect("live edge");
        assert_eq!(candidates.len(), 2);
        let hit = snapper
            .best(&candidates, &ray, &camera, 4000.0)
            .expect("a hit at this radius");
        assert!(hit.point().y > 0.0, "the +Y end is the near one");
    }

    /// Every priority adjacency at once: for any two kinds, the higher-priority
    /// one wins from further away. Pins the *rule*; the two tests after it pin
    /// that the specific numbers are the right ones for real geometry.
    #[test]
    fn a_higher_priority_kind_wins_from_further_away_than_a_lower_one() {
        let camera = camera(10.0, Projection::Perspective);
        let ray = axis_ray(&camera);
        let snapper = all_kinds().with_radius_px(100.0).expect("finite radius");
        for high in SnapKind::ALL {
            for low in SnapKind::ALL {
                if high.priority() >= low.priority() {
                    continue;
                }
                // The low-priority candidate sits exactly on the ray; the
                // high-priority one is 0.2 m off it.
                let pair = [
                    candidate(low, DVec3::ZERO),
                    candidate(high, DVec3::new(0.0, 0.2, 0.0)),
                ];
                let hit = snapper
                    .best(&pair, &ray, &camera, 900.0)
                    .expect("both inside the radius");
                assert_eq!(hit.kind(), high, "{high:?} lost to {low:?}");
                assert!(hit.distance_px() > 0.0);
            }
        }
    }

    /// **Why `End` outranks `Mid`.** An edge shorter than the pick radius on
    /// screen puts its midpoint inside the capture region of both its
    /// endpoints, so at that size the ranking is the only thing deciding — and
    /// an endpoint is the one candidate that is also a topological entity.
    /// Aimed exactly at the midpoint, and the endpoint still wins.
    #[test]
    fn an_edge_shorter_than_the_pick_radius_still_resolves_to_an_endpoint() {
        let camera = camera(10.0, Projection::Perspective);
        let ray = axis_ray(&camera);
        let (topo, edge) = straight_edge(0.02);
        let snapper = Snapper::new(SnapKindSet::EMPTY.with(SnapKind::End).with(SnapKind::Mid));
        let candidates = snapper
            .edge_candidates(&topo, edge, &ray, None, &tol())
            .expect("live edge");
        let hit = snapper
            .best(&candidates, &ray, &camera, 900.0)
            .expect("the whole edge is inside the radius");
        assert_eq!(hit.kind(), SnapKind::End);
        assert!(
            hit.distance_px() > 0.0 && hit.distance_px() < snapper.radius_px(),
            "the midpoint was the exact aim and the endpoint still won"
        );
    }

    /// **Why `Center` outranks `Quadrant`.** A circle drawn smaller than the
    /// pick radius has all four quadrants inside the capture region and
    /// indistinguishable from one another; the centre is the only one of the
    /// five that is unambiguous. Aimed exactly at a quadrant, and the centre
    /// still wins.
    #[test]
    fn a_circle_smaller_than_the_pick_radius_resolves_to_its_centre() {
        let camera = camera(10.0, Projection::Perspective);
        let radius = 0.02;
        let (topo, edge) = arc_edge(arc_in_xy(radius, TAU));
        // Aim exactly at the +Y quadrant.
        let ray = Ray::new(DVec3::new(10.0, radius, 0.0), -DVec3::X).expect("unit direction");
        let snapper = Snapper::new(
            SnapKindSet::EMPTY
                .with(SnapKind::Center)
                .with(SnapKind::Quadrant),
        );
        let candidates = snapper
            .edge_candidates(&topo, edge, &ray, None, &tol())
            .expect("live edge");
        assert_eq!(kinds_of(&candidates, SnapKind::Quadrant).len(), 4);
        let hit = snapper
            .best(&candidates, &ray, &camera, 900.0)
            .expect("the whole circle is inside the radius");
        assert_eq!(hit.kind(), SnapKind::Center);
        assert_eq!(hit.point(), DVec3::ZERO);
    }

    /// **The decision this module is most likely to have got wrong.** Two
    /// candidates the same world distance off the pointer ray, at different
    /// depths: under perspective the far one is closer *in pixels*, so it must
    /// win. A single scale taken once per query makes them equal and lets list
    /// order decide, so this fails under that mutation.
    #[test]
    fn the_pixel_scale_is_taken_at_each_candidate_not_once_per_query() {
        let camera = camera(10.0, Projection::Perspective);
        let ray = axis_ray(&camera);
        let snapper = all_kinds().with_radius_px(100.0).expect("finite radius");
        // Both offset 0.2 m from the ray; the second is 40 m further away.
        let near_point = DVec3::new(0.0, 0.2, 0.0);
        let far_point = DVec3::new(-40.0, 0.2, 0.0);
        let candidates = [
            candidate(SnapKind::End, near_point),
            candidate(SnapKind::End, far_point),
        ];
        assert!(
            (ray_point_distance(&ray, near_point) - ray_point_distance(&ray, far_point)).abs()
                < EPS,
            "the two candidates are the same distance from the ray in metres"
        );

        let hit = snapper
            .best(&candidates, &ray, &camera, 900.0)
            .expect("both are inside the radius");
        assert_eq!(
            hit.point(),
            far_point,
            "the further candidate is the nearer one in pixels"
        );

        // And the ratio is exactly the depth ratio, which is what
        // `pixels_per_metre_at` promises.
        let near_hit = snapper
            .best(&candidates[..1], &ray, &camera, 900.0)
            .expect("in radius");
        let ratio = near_hit.distance_px() / hit.distance_px();
        assert!((ratio - 50.0 / 10.0).abs() < 1e-9, "ratio was {ratio}");
    }

    /// The same pair under orthographic must tie, since the scale is constant.
    /// This is the configuration in which the single-scale mistake is invisible
    /// — recorded so the test above is not "simplified" to a plan view.
    #[test]
    fn orthographic_ranking_does_not_depend_on_depth() {
        let camera = camera(10.0, Projection::Orthographic);
        let ray = axis_ray(&camera);
        let snapper = all_kinds().with_radius_px(100.0).expect("finite radius");
        let make = |x: f64| candidate(SnapKind::End, DVec3::new(x, 0.2, 0.0));
        let first = snapper
            .best(&[make(0.0)], &ray, &camera, 900.0)
            .expect("in radius");
        let second = snapper
            .best(&[make(-40.0)], &ray, &camera, 900.0)
            .expect("in radius");
        assert!((first.distance_px() - second.distance_px()).abs() < EPS);
    }

    /// Outside the radius is not a hit, and the radius is inclusive.
    #[test]
    fn the_capture_radius_bounds_every_hit() {
        let camera = camera(10.0, Projection::Perspective);
        let ray = axis_ray(&camera);
        let only = [candidate(SnapKind::End, DVec3::new(0.0, 0.2, 0.0))];
        let generous = all_kinds().with_radius_px(1000.0).expect("finite radius");
        let hit = generous
            .best(&only, &ray, &camera, 900.0)
            .expect("a wide radius catches it");
        let exact = all_kinds()
            .with_radius_px(hit.distance_px())
            .expect("finite radius");
        assert!(
            exact.best(&only, &ray, &camera, 900.0).is_some(),
            "the radius is inclusive"
        );
        let mean = all_kinds()
            .with_radius_px(hit.distance_px() * 0.999)
            .expect("finite radius");
        assert!(mean.best(&only, &ray, &camera, 900.0).is_none());
    }

    /// A candidate behind the perspective eye has no screen position, so it must
    /// not be ranked. A bare `f64` scale would mirror it to the far side of the
    /// screen and it could win from there.
    #[test]
    fn a_candidate_behind_the_eye_is_never_a_hit() {
        let camera = camera(10.0, Projection::Perspective);
        let ray = axis_ray(&camera);
        // The eye is at +X = 10; put the candidate a metre behind it.
        let behind = [candidate(SnapKind::End, DVec3::new(11.0, 0.0, 0.0))];
        let snapper = all_kinds().with_radius_px(1e6).expect("finite radius");
        assert!(snapper.best(&behind, &ray, &camera, 900.0).is_none());
    }

    // -- exactness of the candidates ---------------------------------------

    /// Quadrants come from the arc's frame, not from `subs`. `subs(PI / 2)`
    /// carries `cos(PI / 2) = 6.1e-17`, so this exact comparison fails under
    /// that mutation while any tolerant one passes.
    #[test]
    fn quadrant_points_are_exact_not_sampled() {
        let arc = arc_in_xy(2.0, TAU);
        let points = quadrant_points(&arc);
        assert_eq!(
            points,
            vec![
                DVec3::new(2.0, 0.0, 0.0),
                DVec3::new(0.0, 2.0, 0.0),
                DVec3::new(-2.0, 0.0, 0.0),
                DVec3::new(0.0, -2.0, 0.0),
            ]
        );
        assert_ne!(
            arc.subs(FRAC_PI_2),
            DVec3::new(0.0, 2.0, 0.0),
            "and `subs` is not exact there, which is why it is not used"
        );
    }

    /// Only the quadrants the sweep actually reaches are candidates. A quarter
    /// arc has two (its own ends); three quarters has four.
    #[test]
    fn quadrants_outside_the_sweep_are_not_candidates() {
        assert_eq!(quadrant_points(&arc_in_xy(1.0, FRAC_PI_2)).len(), 2);
        assert_eq!(quadrant_points(&arc_in_xy(1.0, PI)).len(), 3);
        assert_eq!(quadrant_points(&arc_in_xy(1.0, 3.0 * FRAC_PI_2)).len(), 4);
        assert_eq!(quadrant_points(&arc_in_xy(1.0, TAU)).len(), 4);
        // A sweep that reaches almost but not quite a quadrant must not include
        // it: the bound is the sweep, not a rounding of it.
        assert_eq!(quadrant_points(&arc_in_xy(1.0, FRAC_PI_2 - 1e-9)).len(), 1);
    }

    /// An arc's centre is off the curve by exactly the radius everywhere, which
    /// is the property that makes `Center` worth its own kind — and the reason
    /// it is excluded from the `Near` lower-bound invariant above.
    #[test]
    fn an_arc_centre_is_the_carrier_circles_centre_and_lies_off_the_curve() {
        let arc = arc_in_xy(3.0, 2.0);
        let (topo, edge) = arc_edge(arc);
        let ray = Ray::new(DVec3::new(9.0, 0.0, 0.0), -DVec3::X).expect("unit direction");
        let candidates = all_kinds()
            .edge_candidates(&topo, edge, &ray, None, &tol())
            .expect("live edge");
        let centres = kinds_of(&candidates, SnapKind::Center);
        assert_eq!(centres.len(), 1);
        assert_eq!(centres[0].point, arc.center());
        let (start, end) = arc.parameter_range();
        for i in 0..=20 {
            let t = start + (end - start) * f64::from(i) / 20.0;
            assert!((arc.subs(t).distance(arc.center()) - arc.radius()).abs() < EPS);
        }
    }

    /// The parameter midpoint is the arc-length midpoint for both carriers,
    /// because both parameterise proportionally to length (`Line` on `[0, 1]`,
    /// `Arc` by angle). Asserted as "equidistant from both ends along the
    /// curve", not as the average of the endpoints, which is false for an arc.
    #[test]
    fn the_midpoint_candidate_halves_the_curve() {
        let ray = Ray::new(DVec3::new(9.0, 0.0, 0.0), -DVec3::X).expect("unit direction");
        let snapper = all_kinds();

        let (topo, edge) = straight_edge(2.0);
        let mids = kinds_of(
            &snapper
                .edge_candidates(&topo, edge, &ray, None, &tol())
                .expect("live edge"),
            SnapKind::Mid,
        );
        assert_eq!(mids.len(), 1);
        assert!(tol().same_point(mids[0].point, DVec3::ZERO));

        let arc = arc_in_xy(1.0, PI);
        let (topo, edge) = arc_edge(arc);
        let mids = kinds_of(
            &snapper
                .edge_candidates(&topo, edge, &ray, None, &tol())
                .expect("live edge"),
            SnapKind::Mid,
        );
        assert_eq!(mids.len(), 1);
        // Half a turn from +X about +Z puts the midpoint at +Y, and it is
        // *not* the average of the two endpoints, which is the origin.
        assert!(tol().same_point(mids[0].point, DVec3::Y));
        assert!(!tol().same_point(mids[0].point, DVec3::ZERO));
    }

    // -- perpendicular ------------------------------------------------------

    /// The defining property, asserted rather than assumed: the residual is
    /// orthogonal to the tangent at the reported parameter.
    #[test]
    fn a_perpendicular_candidate_really_is_perpendicular() {
        let reference = DVec3::new(4.0, 0.5, 0.0);

        let line = Curve::Line(Line3::new(
            DVec3::new(0.0, -2.0, 0.0),
            DVec3::new(0.0, 2.0, 0.0),
        ));
        let feet = perpendicular_parameters(&line, reference, &tol());
        assert_eq!(feet.len(), 1, "a segment has at most one foot");
        for t in feet {
            assert!((reference - line.subs(t)).dot(line.der(t)).abs() < EPS);
        }

        let arc = arc_in_xy(1.0, TAU);
        let curve = Curve::Arc(arc);
        let feet = perpendicular_parameters(&curve, reference, &tol());
        assert_eq!(feet.len(), 2, "a full circle has a near and a far foot");
        for t in feet {
            assert!((reference - curve.subs(t)).dot(curve.der(t)).abs() < EPS);
        }
    }

    /// A foot past the end of a bounded segment is not a candidate. Returning
    /// the clamped endpoint instead — which is what `search_nearest_parameter`
    /// would give — labels an `End` snap `Perpendicular`.
    #[test]
    fn a_perpendicular_foot_off_the_end_of_a_segment_is_refused() {
        let line = Curve::Line(Line3::new(DVec3::ZERO, DVec3::new(0.0, 1.0, 0.0)));
        assert!(perpendicular_parameters(&line, DVec3::new(4.0, 5.0, 0.0), &tol()).is_empty());
        assert!(perpendicular_parameters(&line, DVec3::new(4.0, -5.0, 0.0), &tol()).is_empty());
        // Just inside the end is still a candidate, so the refusal is the
        // bound and not an off-by-one.
        assert_eq!(
            perpendicular_parameters(&line, DVec3::new(4.0, 0.999, 0.0), &tol()).len(),
            1
        );
    }

    /// Degenerate references fail closed rather than guessing: on the segment
    /// there is no direction to be perpendicular *along*, and on an arc's axis
    /// every point of the circle is equidistant.
    #[test]
    fn a_degenerate_perpendicular_reference_is_refused() {
        let line = Curve::Line(Line3::new(DVec3::ZERO, DVec3::new(0.0, 1.0, 0.0)));
        assert!(perpendicular_parameters(&line, DVec3::new(0.0, 0.5, 0.0), &tol()).is_empty());
        assert!(perpendicular_parameters(&line, DVec3::new(f64::NAN, 0.5, 0.0), &tol()).is_empty());

        let arc = Curve::Arc(arc_in_xy(1.0, TAU));
        assert!(perpendicular_parameters(&arc, DVec3::ZERO, &tol()).is_empty());
        assert!(
            perpendicular_parameters(&arc, DVec3::new(0.0, 0.0, 7.0), &tol()).is_empty(),
            "a point on the axis has no determined angle, at any height"
        );
    }

    // -- tangent ------------------------------------------------------------

    /// Three independent statements of tangency, so a wrong root cannot pass:
    /// the tangent direction is parallel to the chord back to the reference, the
    /// radius is perpendicular to it, and the tangent length is
    /// `sqrt(d^2 - r^2)`.
    #[test]
    fn a_tangent_candidate_really_is_tangent() {
        let arc = arc_in_xy(1.0, TAU);
        let reference = DVec3::new(3.0, 0.0, 0.0);
        let parameters = tangent_parameters(&arc, reference, &tol());
        assert_eq!(parameters.len(), 2, "two tangents from outside a circle");

        let expected_length =
            (reference.distance(arc.center()).powi(2) - arc.radius().powi(2)).sqrt();
        for t in parameters {
            let point = arc.subs(t);
            let chord = point - reference;
            assert!(
                chord.cross(arc.der(t)).length() < EPS,
                "the chord is along the tangent"
            );
            assert!(
                (point - arc.center()).dot(chord).abs() < EPS,
                "the radius is perpendicular to the tangent"
            );
            assert!((chord.length() - expected_length).abs() < EPS);
        }
    }

    /// Only the tangents inside the sweep survive, and a partial arc keeps the
    /// filtering honest.
    #[test]
    fn tangents_outside_the_sweep_are_not_candidates() {
        let quarter = arc_in_xy(1.0, FRAC_PI_2);
        // From far out along +X the two tangent points are near +/-90 degrees;
        // only the +Y one is inside a 0..90 sweep.
        let found = tangent_parameters(&quarter, DVec3::new(50.0, 0.0, 0.0), &tol());
        assert_eq!(found.len(), 1);
        assert!(found[0] > 0.0 && found[0] <= FRAC_PI_2);
    }

    /// The three refusals the derivation forces: inside the circle, on it, and
    /// off its plane.
    #[test]
    fn there_is_no_tangent_from_inside_on_or_off_the_plane_of_a_circle() {
        let arc = arc_in_xy(1.0, TAU);
        let t = tol();
        assert!(
            tangent_parameters(&arc, DVec3::new(0.5, 0.0, 0.0), &t).is_empty(),
            "inside"
        );
        assert!(
            tangent_parameters(&arc, DVec3::ZERO, &t).is_empty(),
            "at the centre"
        );
        assert!(
            tangent_parameters(&arc, DVec3::new(1.0, 0.0, 0.0), &t).is_empty(),
            "on the circle: the tangent point would be the reference itself"
        );
        assert!(
            tangent_parameters(&arc, DVec3::new(3.0, 0.0, 0.5), &t).is_empty(),
            "off the plane: `der` has no normal component, so there is no solution"
        );
        // And the out-of-plane bound really is `linear`, not `join`.
        assert!(tangent_parameters(&arc, DVec3::new(3.0, 0.0, t.linear() * 0.5), &t).len() == 2);
        assert!(tangent_parameters(&arc, DVec3::new(3.0, 0.0, t.join()), &t).is_empty());
    }

    // -- near ---------------------------------------------------------------

    /// `Near` must actually be the minimum. Densely sample the curve and assert
    /// nothing on it beats what was returned — the same shape of test `Line`'s
    /// clamped projection uses in `geom/line.rs`.
    #[test]
    fn near_beats_every_sample_of_the_curve_it_came_from() {
        let cases: [Curve; 3] = [
            Curve::Line(Line3::new(
                DVec3::new(0.0, -1.0, -0.5),
                DVec3::new(0.5, 1.0, 0.7),
            )),
            Curve::Arc(arc_in_xy(1.0, TAU)),
            Curve::Arc(arc_in_xy(2.5, 2.0)),
        ];
        for curve in cases {
            for i in -3i32..=3 {
                for j in -3i32..=3 {
                    let origin = DVec3::new(6.0, f64::from(i) * 0.7, f64::from(j) * 0.7);
                    let ray = Ray::new(origin, -DVec3::X).expect("unit direction");
                    let point = near_point(&curve, &ray, &tol()).expect("a live curve");
                    let best = ray_point_distance(&ray, point);
                    let (start, end) = curve.parameter_range();
                    for k in 0..=400 {
                        let t = start + (end - start) * f64::from(k) / 400.0;
                        let sampled = ray_point_distance(&ray, curve.subs(t));
                        assert!(best <= sampled + 1e-10, "{best} > {sampled} at t = {t}");
                    }
                }
            }
        }
    }

    /// A ray that meets the curve gives a `Near` of distance zero — the
    /// hit case, distinct from the closest-approach case above.
    #[test]
    fn a_ray_through_a_curve_snaps_near_onto_it() {
        let ray = Ray::new(DVec3::new(6.0, 0.6, 0.0), -DVec3::X).expect("unit direction");
        let line = Curve::Line(Line3::new(
            DVec3::new(0.0, -1.0, 0.0),
            DVec3::new(0.0, 1.0, 0.0),
        ));
        let point = near_point(&line, &ray, &tol()).expect("live");
        assert!(ray_point_distance(&ray, point) < 1e-12);
        assert!(tol().same_point(point, DVec3::new(0.0, 0.6, 0.0)));

        let arc = Curve::Arc(arc_in_xy(1.0, TAU));
        let point = near_point(&arc, &ray, &tol()).expect("live");
        assert!(
            ray_point_distance(&ray, point) < 1e-9,
            "the ray crosses the circle at y = 0.6"
        );
    }

    /// A degenerate curve has no `Near`, following the kernel's rule that a
    /// degenerate query fails closed rather than guessing.
    #[test]
    fn a_degenerate_edge_offers_no_curve_derived_candidate() {
        let ray = Ray::new(DVec3::new(6.0, 0.0, 0.0), -DVec3::X).expect("unit direction");
        let point = DVec3::new(0.0, 0.1, 0.0);
        let (topo, edge) = lone_edge(Curve::Line(Line3::new(point, point)), point, point);
        let candidates = all_kinds()
            .edge_candidates(&topo, edge, &ray, Some(DVec3::new(4.0, 4.0, 0.0)), &tol())
            .expect("the handles are live even though the geometry is not");
        assert_eq!(
            candidates.len(),
            2,
            "both endpoints, and nothing derived from the collapsed curve"
        );
        assert!(candidates.iter().all(|c| c.kind == SnapKind::End));
    }

    // -- generation over real topology --------------------------------------

    /// `End` is emitted once per distinct vertex, not once per edge use. A box
    /// has 8 corners and 12 edges; a per-edge pass would report 24.
    #[test]
    fn a_shell_reports_each_corner_once_not_once_per_edge() {
        let (topo, solid) = test_shapes::box_solid(2.0, 3.0, 4.0);
        let shell = test_shapes::outer_shell(&topo, solid);
        let ray = Ray::new(DVec3::new(20.0, 1.0, 2.0), -DVec3::X).expect("unit direction");
        let candidates = Snapper::new(SnapKindSet::EMPTY.with(SnapKind::End))
            .shell_candidates(&topo, shell, &ray, None, &tol())
            .expect("a live shell");
        assert_eq!(candidates.len(), 8);
        let mut sources: Vec<SnapSource> = candidates.iter().map(|c| c.source).collect();
        sources.dedup();
        assert_eq!(sources.len(), 8, "and every one names a distinct vertex");
    }

    /// A box has no arcs, so it offers no `Center` or `Tangent` however the
    /// snapper is configured — the kinds are properties of the geometry, not of
    /// the settings.
    #[test]
    fn a_polyhedron_offers_no_arc_derived_candidates() {
        let (topo, solid) = test_shapes::box_solid(2.0, 2.0, 2.0);
        let shell = test_shapes::outer_shell(&topo, solid);
        let ray = Ray::new(DVec3::new(20.0, 0.5, 0.5), -DVec3::X).expect("unit direction");
        let candidates = all_kinds()
            .shell_candidates(&topo, shell, &ray, Some(DVec3::new(9.0, 9.0, 9.0)), &tol())
            .expect("a live shell");
        assert!(kinds_of(&candidates, SnapKind::Center).is_empty());
        assert!(kinds_of(&candidates, SnapKind::Quadrant).is_empty());
        assert!(kinds_of(&candidates, SnapKind::Tangent).is_empty());
        assert_eq!(kinds_of(&candidates, SnapKind::Mid).len(), 12);
        assert_eq!(kinds_of(&candidates, SnapKind::Near).len(), 12);
    }

    /// Candidate order is fixed by the `BTreeSet`s the shell traversals return,
    /// which is what makes the "ties go to the earlier candidate" rule
    /// reproducible rather than a coin toss between runs.
    #[test]
    fn candidate_order_is_deterministic() {
        let (topo, solid) = test_shapes::holed_prism();
        let shell = test_shapes::outer_shell(&topo, solid);
        let ray = Ray::new(DVec3::new(20.0, 0.5, 0.5), -DVec3::X).expect("unit direction");
        let snapper = all_kinds();
        let first = snapper
            .shell_candidates(&topo, shell, &ray, None, &tol())
            .expect("live");
        let second = snapper
            .shell_candidates(&topo, shell, &ray, None, &tol())
            .expect("live");
        assert_eq!(first, second);
        assert!(!first.is_empty());
    }

    /// The whole query, end to end, against a real solid: aim at a corner and
    /// get that corner.
    #[test]
    fn snapping_a_solid_from_a_pointer_ray_finds_the_corner_it_is_aimed_at() {
        let (topo, solid) = test_shapes::box_solid(2.0, 2.0, 2.0);
        let shell = test_shapes::outer_shell(&topo, solid);
        let corner = DVec3::new(0.0, 2.0, 2.0);
        let camera = camera(20.0, Projection::Perspective);
        // Aim 30 mm off the corner: inside the pick radius at this distance,
        // and nearer to it than to anything else.
        let ray = Ray::new(DVec3::new(20.0, corner.y - 0.03, corner.z), -DVec3::X)
            .expect("unit direction");
        let hit = all_kinds()
            .snap(
                &topo,
                &[shell],
                no_curves(),
                &ray,
                &camera,
                1000.0,
                None,
                &tol(),
            )
            .expect("a hit");
        assert_eq!(hit.kind(), SnapKind::End);
        assert_eq!(hit.point(), corner);
        assert!(matches!(hit.source(), SnapSource::Vertex(_)));
    }

    /// A dead shell is skipped by `snap` and reported by `shell_candidates`.
    /// Two behaviours, deliberately different; both are pinned so neither is
    /// "tidied" into the other.
    #[test]
    fn a_dead_shell_is_skipped_by_snap_and_reported_by_shell_candidates() {
        let (mut topo, solid) = test_shapes::box_solid(1.0, 1.0, 1.0);
        let shell = test_shapes::outer_shell(&topo, solid);
        let camera = camera(20.0, Projection::Perspective);
        let ray = axis_ray(&camera);
        assert!(topo.remove_solid(solid));

        let snapper = all_kinds();
        assert!(snapper
            .shell_candidates(&topo, shell, &ray, None, &tol())
            .is_none());
        assert!(snapper
            .snap(
                &topo,
                &[shell],
                no_curves(),
                &ray,
                &camera,
                900.0,
                None,
                &tol()
            )
            .is_none());
    }

    // -- drawn curves as a second source (`3.12`) ---------------------------

    /// What a drawn polyline offers, kind by kind and point by point: an `End`
    /// at **every** corner, a `Mid` and a `Near` per segment, and nothing
    /// arc-derived. Every point is exact — a polyline segment is a `Line3`, so
    /// its midpoint is the average of two picked corners and no sampling is
    /// involved.
    ///
    /// The interior corner is the assertion that matters: it is the end of two
    /// segments, so a setting-out polyline whose intermediate picks offered no
    /// `End` would be half a grid.
    #[test]
    fn a_drawn_polyline_offers_an_end_at_every_corner_and_a_mid_per_segment() {
        let corners = vec![
            DVec3::new(0.0, -2.0, 0.0),
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(0.0, 2.0, 1.0),
        ];
        let (document, id) = drawn(corners.clone(), false);
        let ray = Ray::new(DVec3::new(6.0, 0.5, 0.0), -DVec3::X).expect("unit direction");
        let candidates = all_kinds().curve_candidates(
            id,
            document.curve(id).expect("the curve just added"),
            &ray,
            Some(DVec3::new(4.0, 4.0, 0.0)),
            &tol(),
        );

        let ends = kinds_of(&candidates, SnapKind::End);
        assert_eq!(ends.len(), 3, "one per corner, the interior one included");
        assert_eq!(
            ends.iter().map(|c| c.point).collect::<Vec<_>>(),
            corners,
            "in pick order, and exactly the points that were picked"
        );

        let mids = kinds_of(&candidates, SnapKind::Mid);
        assert_eq!(mids.len(), 2, "one per segment");
        assert_eq!(mids[0].point, DVec3::new(0.0, -1.0, 0.0));
        assert_eq!(mids[1].point, DVec3::new(0.0, 1.0, 0.5));

        assert_eq!(
            kinds_of(&candidates, SnapKind::Near).len(),
            2,
            "one per segment, the same way a solid offers one per edge"
        );
        for arc_derived in [SnapKind::Center, SnapKind::Quadrant, SnapKind::Tangent] {
            assert!(
                kinds_of(&candidates, arc_derived).is_empty(),
                "a polyline has no arc, so it offers no {arc_derived:?}"
            );
        }
        assert!(
            candidates.iter().all(|c| c.source == SnapSource::Curve(id)),
            "every candidate names the curve it came from"
        );
    }

    /// A closed ring closes its candidates too: each corner is one `End` and
    /// not two, and the closing side has a `Mid` like every other segment —
    /// which is the arm `Polyline::segments` supplies and a per-corner walk
    /// would drop.
    #[test]
    fn a_closed_ring_reports_each_corner_once_and_offers_the_closing_side() {
        let corners = vec![
            DVec3::new(0.0, -1.0, -1.0),
            DVec3::new(0.0, 1.0, -1.0),
            DVec3::new(0.0, 1.0, 1.0),
            DVec3::new(0.0, -1.0, 1.0),
        ];
        let (document, id) = drawn(corners.clone(), true);
        let ray = Ray::new(DVec3::new(6.0, 0.0, 0.0), -DVec3::X).expect("unit direction");
        let candidates = all_kinds().curve_candidates(
            id,
            document.curve(id).expect("the ring just added"),
            &ray,
            None,
            &tol(),
        );

        let ends = kinds_of(&candidates, SnapKind::End);
        assert_eq!(ends.len(), 4, "four corners, not eight segment ends");
        let mids = kinds_of(&candidates, SnapKind::Mid);
        assert_eq!(mids.len(), 4, "four sides, the closing one included");
        assert_eq!(
            mids[3].point,
            DVec3::new(0.0, -1.0, 0.0),
            "and the last of them halves the closing side"
        );
    }

    /// **The merge, and the reason it is a merge.** A solid offers a `Near`
    /// exactly under the pointer while a drawn corner sits half a pick radius
    /// away, and the corner wins — kind before distance, across sources, for
    /// the reason `End` beats `Near` within one.
    ///
    /// Ranking the two sources separately and comparing the winners would need
    /// a rule for which source outranks which, and there is no such rule to be
    /// had: this test is what a second ranking would break.
    #[test]
    fn a_curve_end_beats_a_solid_near_that_is_nearer_in_pixels() {
        let (topo, solid) = test_shapes::box_solid(2.0, 2.0, 2.0);
        let shell = test_shapes::outer_shell(&topo, solid);
        let camera = camera(20.0, Projection::Perspective);
        // Along the box's (2, 2) vertical edge, so the solid's `Near` lands
        // exactly on the pointer and its `End`s are a metre away — well outside
        // the capture radius at this distance.
        let ray = Ray::new(DVec3::new(20.0, 2.0, 1.0), -DVec3::X).expect("unit direction");
        let snapper = Snapper::new(SnapKindSet::EMPTY.with(SnapKind::End).with(SnapKind::Near));

        let solids_only = snapper
            .snap(
                &topo,
                &[shell],
                no_curves(),
                &ray,
                &camera,
                900.0,
                None,
                &tol(),
            )
            .expect("the edge is under the pointer");
        assert_eq!(solids_only.kind(), SnapKind::Near);
        assert!(
            solids_only.distance_px() < EPS,
            "the solid candidate is exactly on the ray: {}",
            solids_only.distance_px()
        );

        // A drawn corner half a pick radius off that same aim, measured at its
        // own depth — the only scale `best` will compare it at.
        let at = DVec3::new(5.0, 2.0, 1.0);
        let per_metre = camera
            .pixels_per_metre_at(at, 900.0)
            .expect("a usable pixel scale");
        let corner = at + DVec3::Y * (snapper.radius_px() * 0.5 / per_metre);
        let (document, id) = drawn(vec![corner, corner + DVec3::Z * 3.0], false);

        let merged = snapper
            .snap(
                &topo,
                &[shell],
                document.curves(),
                &ray,
                &camera,
                900.0,
                None,
                &tol(),
            )
            .expect("both sources are in range");
        assert_eq!(merged.kind(), SnapKind::End);
        assert_eq!(merged.point(), corner, "exactly the corner that was picked");
        assert_eq!(merged.source(), SnapSource::Curve(id));
        assert!(
            merged.distance_px() > solids_only.distance_px(),
            "and it won from further away: {} vs {}",
            merged.distance_px(),
            solids_only.distance_px()
        );
    }

    /// **The regression the new source owes.** A document full of linework the
    /// pointer is nowhere near changes nothing about a solid snap: same hit,
    /// same kind, same pixel distance, same source.
    #[test]
    fn a_curve_out_of_range_leaves_the_solid_ranking_exactly_as_it_was() {
        let (topo, solid) = test_shapes::box_solid(2.0, 2.0, 2.0);
        let shell = test_shapes::outer_shell(&topo, solid);
        let corner = DVec3::new(0.0, 2.0, 2.0);
        let camera = camera(20.0, Projection::Perspective);
        let ray = Ray::new(DVec3::new(20.0, corner.y - 0.03, corner.z), -DVec3::X)
            .expect("unit direction");
        let snapper = all_kinds();
        // An empty document is what "no curves" is at the call site, so the
        // comparison is the production path run twice rather than two paths.
        let gather = |document: &Document| {
            snapper.snap(
                &topo,
                &[shell],
                document.curves(),
                &ray,
                &camera,
                1000.0,
                Some(DVec3::new(9.0, 9.0, 9.0)),
                &tol(),
            )
        };

        let before = gather(&Document::default()).expect("the corner is under the pointer");
        let (document, _) = drawn(
            vec![DVec3::new(0.0, -40.0, -40.0), DVec3::new(0.0, -40.0, 40.0)],
            false,
        );
        assert_eq!(
            gather(&document),
            Some(before),
            "linework off the far side of the screen moved the ranking"
        );
    }

    /// A tie between the two sources goes to the solid, because shells are
    /// gathered first and [`Snapper::best`] keeps the earlier candidate. Pinned
    /// on the one configuration where the tie is exact — a drawn corner sitting
    /// on a box corner, so the two candidates are the same kind at the same
    /// point and therefore at the same pixel distance.
    #[test]
    fn a_curve_candidate_tied_with_a_solid_one_loses_to_the_solid() {
        let (topo, solid) = test_shapes::box_solid(2.0, 2.0, 2.0);
        let shell = test_shapes::outer_shell(&topo, solid);
        let corner = DVec3::new(0.0, 2.0, 2.0);
        let camera = camera(20.0, Projection::Perspective);
        let ray = Ray::new(DVec3::new(20.0, corner.y - 0.03, corner.z), -DVec3::X)
            .expect("unit direction");
        let (document, _) = drawn(vec![corner, corner + DVec3::X * 3.0], false);

        let hit = all_kinds()
            .snap(
                &topo,
                &[shell],
                document.curves(),
                &ray,
                &camera,
                1000.0,
                None,
                &tol(),
            )
            .expect("a hit");
        assert_eq!(hit.point(), corner);
        assert!(
            matches!(hit.source(), SnapSource::Vertex(_)),
            "the solid was gathered first, so it keeps the tie"
        );
    }

    /// `Near` is a lower bound over a drawn curve exactly as it is over an
    /// edge: nothing else the curve offers can be nearer the pointer, which is
    /// why the strict kind priority is what makes `End` and `Mid` reachable on
    /// linework at all.
    #[test]
    fn near_is_a_lower_bound_on_every_other_candidate_of_a_drawn_curve() {
        let (document, id) = drawn(
            vec![
                DVec3::new(0.0, -1.5, -0.5),
                DVec3::new(0.0, 0.0, 0.5),
                DVec3::new(0.0, 1.5, -0.5),
            ],
            false,
        );
        let curve = document.curve(id).expect("the curve just added");
        let snapper = all_kinds();
        let reference = Some(DVec3::new(3.0, 4.0, 0.0));

        for i in -4i32..=4 {
            for j in -4i32..=4 {
                let origin = DVec3::new(6.0, f64::from(i) * 0.4, f64::from(j) * 0.4);
                let ray = Ray::new(origin, -DVec3::X).expect("unit direction");
                let candidates = snapper.curve_candidates(id, curve, &ray, reference, &tol());
                let nearest = kinds_of(&candidates, SnapKind::Near)
                    .iter()
                    .map(|c| ray_point_distance(&ray, c.point))
                    .fold(f64::INFINITY, f64::min);
                for candidate in &candidates {
                    let d = ray_point_distance(&ray, candidate.point);
                    assert!(
                        nearest <= d + EPS,
                        "{:?} at {d} beats Near at {nearest}",
                        candidate.kind
                    );
                }
            }
        }
    }

    /// A drawn segment is a straight line, so it offers a `Perpendicular` from
    /// a reference on the same terms a straight *edge* does — one shared
    /// generator, so neither source can grow a kind the other lacks. Asserted
    /// as the defining property, and refused where the foot falls off the end.
    #[test]
    fn a_perpendicular_to_a_drawn_segment_is_really_perpendicular() {
        let (start, end) = (DVec3::new(0.0, -2.0, 0.0), DVec3::new(0.0, 2.0, 0.0));
        let (document, id) = drawn(vec![start, end], false);
        let curve = document.curve(id).expect("the curve just added");
        let ray = Ray::new(DVec3::new(6.0, 0.0, 0.0), -DVec3::X).expect("unit direction");
        let snapper = Snapper::new(SnapKindSet::EMPTY.with(SnapKind::Perpendicular));

        let feet =
            snapper.curve_candidates(id, curve, &ray, Some(DVec3::new(4.0, 0.5, 0.0)), &tol());
        assert_eq!(feet.len(), 1, "a segment has at most one foot");
        assert_eq!(feet[0].point, DVec3::new(0.0, 0.5, 0.0));
        assert!(
            (DVec3::new(4.0, 0.5, 0.0) - feet[0].point)
                .dot(end - start)
                .abs()
                < EPS
        );

        // Off the end of the segment there is no foot, and an `End` wearing a
        // `Perpendicular` label is not offered in its place.
        assert!(snapper
            .curve_candidates(id, curve, &ray, Some(DVec3::new(4.0, 9.0, 0.0)), &tol())
            .is_empty());
        // And with no reference at all, neither constructed kind is generated.
        assert!(snapper
            .curve_candidates(id, curve, &ray, None, &tol())
            .is_empty());
    }

    /// The kind set filters the curve source exactly as it filters the
    /// topology one — `EMPTY` is still how snapping is switched off, whatever
    /// is drawn.
    #[test]
    fn the_kind_set_decides_what_a_curve_generates() {
        let (document, id) = drawn(
            vec![DVec3::new(0.0, -1.0, 0.0), DVec3::new(0.0, 1.0, 0.0)],
            false,
        );
        let curve = document.curve(id).expect("the curve just added");
        let ray = Ray::new(DVec3::new(6.0, 0.0, 0.0), -DVec3::X).expect("unit direction");

        let only_ends = Snapper::new(SnapKindSet::EMPTY.with(SnapKind::End)).curve_candidates(
            id,
            curve,
            &ray,
            None,
            &tol(),
        );
        assert_eq!(only_ends.len(), 2);
        assert!(only_ends.iter().all(|c| c.kind == SnapKind::End));

        assert!(Snapper::new(SnapKindSet::EMPTY)
            .curve_candidates(id, curve, &ray, None, &tol())
            .is_empty());
    }

    // -- settings -----------------------------------------------------------

    /// The set filters generation, and `EMPTY` is how snapping is switched off.
    #[test]
    fn the_kind_set_decides_what_is_generated() {
        let (topo, edge) = arc_edge(arc_in_xy(1.0, TAU));
        let ray = Ray::new(DVec3::new(6.0, 0.0, 0.0), -DVec3::X).expect("unit direction");
        let reference = Some(DVec3::new(4.0, 0.0, 0.0));

        let only_centre = Snapper::new(SnapKindSet::EMPTY.with(SnapKind::Center))
            .edge_candidates(&topo, edge, &ray, reference, &tol())
            .expect("live");
        assert_eq!(only_centre.len(), 1);
        assert_eq!(only_centre[0].kind, SnapKind::Center);

        let nothing = Snapper::new(SnapKindSet::EMPTY)
            .edge_candidates(&topo, edge, &ray, reference, &tol())
            .expect("live");
        assert!(nothing.is_empty());
    }

    /// Without a reference point, the two constructed kinds produce nothing —
    /// refused, not substituted with an origin.
    #[test]
    fn perpendicular_and_tangent_need_a_reference_point() {
        let (topo, edge) = arc_edge(arc_in_xy(1.0, TAU));
        let ray = Ray::new(DVec3::new(6.0, 0.0, 0.0), -DVec3::X).expect("unit direction");
        let snapper = all_kinds();
        let without = snapper
            .edge_candidates(&topo, edge, &ray, None, &tol())
            .expect("live");
        assert!(kinds_of(&without, SnapKind::Perpendicular).is_empty());
        assert!(kinds_of(&without, SnapKind::Tangent).is_empty());

        let with = snapper
            .edge_candidates(&topo, edge, &ray, Some(DVec3::new(4.0, 0.0, 0.0)), &tol())
            .expect("live");
        assert_eq!(kinds_of(&with, SnapKind::Perpendicular).len(), 2);
        assert_eq!(kinds_of(&with, SnapKind::Tangent).len(), 2);
    }

    /// Set algebra, including the property that makes the explicit bit indices
    /// worth having: every kind owns a distinct bit.
    #[test]
    fn the_kind_set_is_a_set() {
        assert!(SnapKindSet::EMPTY.is_empty());
        assert!(!SnapKindSet::ALL.is_empty());
        let mut seen = Vec::new();
        for kind in SnapKind::ALL {
            assert!(SnapKindSet::ALL.contains(kind));
            assert!(!SnapKindSet::EMPTY.contains(kind));
            assert_eq!(SnapKindSet::EMPTY.with(kind).with(kind).iter().count(), 1);
            assert!(!SnapKindSet::ALL.without(kind).contains(kind));
            assert!(!seen.contains(&kind.bit()), "{kind:?} shares a bit");
            seen.push(kind.bit());
        }
        assert_eq!(SnapKindSet::ALL.iter().collect::<Vec<_>>(), SnapKind::ALL);
        assert_eq!(
            SnapKind::ALL.into_iter().collect::<SnapKindSet>(),
            SnapKindSet::ALL
        );
    }

    /// `Near` is off by default, and that is the *setting* half of the argument
    /// whose ranking half is `near_is_a_lower_bound...`: priority stops it
    /// outranking anything, the default stops it firing where nothing else
    /// would have.
    #[test]
    fn near_is_off_by_default_and_nothing_else_is() {
        assert!(!SnapKindSet::DEFAULT.contains(SnapKind::Near));
        for kind in SnapKind::ALL {
            if kind != SnapKind::Near {
                assert!(SnapKindSet::DEFAULT.contains(kind), "{kind:?}");
            }
        }
        assert_eq!(Snapper::default().kinds(), SnapKindSet::DEFAULT);
        assert_eq!(Snapper::default().radius_px(), Snapper::DEFAULT_RADIUS_PX);
    }

    /// A radius that would silently disable snapping is refused: that state has
    /// a spelling already.
    #[test]
    fn an_unusable_radius_is_refused_rather_than_clamped() {
        let snapper = all_kinds();
        assert!(snapper.with_radius_px(-1.0).is_none());
        assert!(snapper.with_radius_px(f64::NAN).is_none());
        assert!(snapper.with_radius_px(f64::INFINITY).is_none());
        assert_eq!(
            snapper.with_radius_px(0.0).map(|s| s.radius_px()),
            Some(0.0),
            "zero is legal: it means the pointer must be exactly on the candidate"
        );
    }

    // -- fail-closed --------------------------------------------------------

    /// No candidate may carry a non-finite point, whatever the input, or a
    /// caller drawing markers is handed one to draw nowhere.
    #[test]
    fn no_candidate_is_ever_non_finite() {
        let ray = Ray::new(DVec3::new(6.0, 0.0, 0.0), -DVec3::X).expect("unit direction");
        let snapper = all_kinds();
        let arc = arc_in_xy(1.0, TAU);
        let (topo, edge) = arc_edge(arc);
        for reference in [
            None,
            Some(DVec3::new(f64::NAN, 0.0, 0.0)),
            Some(DVec3::new(f64::INFINITY, 0.0, 0.0)),
            Some(DVec3::splat(1e300)),
        ] {
            let candidates = snapper
                .edge_candidates(&topo, edge, &ray, reference, &tol())
                .expect("live");
            assert!(candidates.iter().all(|c| c.point.is_finite()));
        }
    }

    /// The input that makes the finiteness gate load bearing rather than
    /// decorative: a **vertex** at a non-finite point.
    ///
    /// `Topology::add_vertex` accepts one by design — "the builders check
    /// references and nothing else" — so this is what a broken rebuild upstream
    /// actually hands the snapper, and `End` reads the vertex point directly
    /// without any curve query to refuse it. Without the gate this returns two
    /// candidates positioned at `NaN`, and a caller drawing snap markers draws
    /// them nowhere. Found by mutation: every other input in the test above
    /// leaves the gate unexercised.
    #[test]
    fn a_vertex_at_a_non_finite_point_yields_no_candidate() {
        let broken = DVec3::new(f64::NAN, 0.0, 0.0);
        let good = DVec3::new(0.0, 1.0, 0.0);
        let ray = Ray::new(DVec3::new(6.0, 0.0, 0.0), -DVec3::X).expect("unit direction");

        let (topo, edge) = lone_edge(Curve::Line(Line3::new(broken, good)), broken, good);
        let candidates = all_kinds()
            .edge_candidates(&topo, edge, &ray, None, &tol())
            .expect("the handles are live even though the geometry is not");
        assert!(candidates.iter().all(|c| c.point.is_finite()));
        assert_eq!(
            candidates.len(),
            1,
            "only the healthy endpoint survives: the curve is degenerate too"
        );
        assert_eq!(candidates[0].point, good);
    }

    /// The tessellation this module deliberately does not use: candidates come
    /// from the topology, so an arc contributes a centre and quadrants that no
    /// chord polygon contains. Pinned because "snap off the mesh" is the
    /// shortcut this module exists to refuse.
    #[test]
    fn arc_candidates_are_not_points_of_its_chord_polygon() {
        let arc = arc_in_xy(1.0, TAU);
        let (topo, edge) = arc_edge(arc);
        let ray = Ray::new(DVec3::new(6.0, 0.0, 0.0), -DVec3::X).expect("unit direction");
        let candidates = all_kinds()
            .edge_candidates(&topo, edge, &ray, None, &tol())
            .expect("live");
        // The chord polygon of this edge is its two (coincident) endpoints.
        let chord = [arc.subs(0.0), arc.subs(TAU)];
        let off_chord = candidates
            .iter()
            .filter(|c| !chord.iter().any(|p| tol().same_point(*p, c.point)))
            .count();
        assert!(
            off_chord >= 4,
            "a full circle offers a centre and three further quadrants no chord has"
        );
    }
}
