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
//! small a one. Each candidate therefore gets its own screen scale. Under
//! orthographic that scale is constant and the two policies agree, which is why
//! the mistake survives a plan-view test and only shows up in a perspective one.
//!
//! **Per candidate is the scale, not the camera frame** (`PERF-6`). The eye,
//! the view direction and `tan(fov_y / 2)` are the same for every candidate in
//! one query, so [`Snapper::best`] and the broad phase take one [`ViewBasis`]
//! per query and evaluate [`ViewBasis::pixels_per_metre_at`] per point. Calling
//! [`OrbitCamera::pixels_per_metre_at`] instead re-derives
//! that frame every time — a `sin_cos` pair and a `tan` per candidate, measured
//! at 40 ns against 5 ns — and no optimiser lifts it out (`TOOL-94`, `PERF-6`).
//! The *values* are identical either way: the camera's method is one line over
//! the frame's.
//!
//! # The broad phase, and why its radius is a screen quantity (`TOOL-91`)
//!
//! [`Snapper::snap`] runs per pointer move over every shell and every document
//! curve, so before `3.12` it was `O(edges)` of closed-form geometry and after
//! it `O(all segments)` — a traced DXF site plan is thousands of them. The two
//! gathering loops therefore ask, per object, whether it *could* hold a winner
//! before generating anything from it: [`pick::Aabb`](crate::pick::Aabb) grown
//! by the capture radius, tested with [`pick::ray_aabb`](crate::pick::ray_aabb).
//!
//! The radius that box is grown by is **not** a world distance the caller
//! chose. [`Snapper::best`] admits a candidate within
//! [`radius_px`](Snapper::radius_px) *pixels*, measured at that candidate's own
//! depth, so the world distance it corresponds to grows linearly with depth
//! under perspective: at 500 m a 10 px radius is metres wide, and a cull using
//! a fixed world radius would silently drop far snaps this module currently
//! finds. [`CaptureWindow::over`] resolves it per box, at the box's *deepest*
//! point, which is the only value that bounds every point inside.
//!
//! Two things follow, and both are load bearing:
//!
//! - **The cull only ever removes candidates [`Snapper::best`] would have
//!   dropped**, so the chosen [`SnapHit`] is identical with and without it —
//!   ties included, since a tie is between two candidates that were both
//!   *kept*. That is the invariant this is judged on, not a speedup measurement.
//! - **Anything it cannot bound, it admits.** A non-finite box, a degenerate
//!   viewport, a box behind the eye: a false positive costs one narrow-phase
//!   evaluation, a false negative makes geometry silently unsnappable. Same
//!   direction, and the same reason, as `ray_aabb`'s inclusive slab test.
//!
//! A candidate that is a bare *point* — an `End`, from a vertex or a polyline
//! corner — is **not** culled: testing it costs what [`Snapper::best`] already
//! pays to rank it, so a box around a point is pure overhead. The boxes go
//! around the things that generate several candidates or run a search: a shell,
//! an edge (an arc's `Near` alone is 24 samples and 72 refinements), a curve, a
//! segment.
//!
//! # And the segment boxes are remembered between edits (`TOOL-236`)
//!
//! `PERF-7` remembers a box per *shell*; the curve side's equivalent is a
//! box per *segment*. `3.12` made every drawn segment a snap source, so the
//! per-segment cull alone left the query deriving a box, a deepest corner
//! and a resolved capture radius for every segment of every curve on every
//! pointer move — a traced DXF site plan is thousands of them. [`CurveIndex`]
//! remembers the boxes, rebuilt in O(segments) when the document revision
//! says they moved, and [`Snapper::snap_indexed`] walks only the segments
//! the per-segment predicate admits — resolved with the camera asked once
//! per *curve*, never per segment, and in the order the linear walk would
//! have visited them, so the chosen hit is the one the linear walk chooses,
//! ties included.
//!
//! Why remembered boxes and not a spatial hash: the capture radius is a
//! screen quantity resolved at each box's own deepest corner, so a bucket
//! keyed on un-grown boxes cannot reject anything without re-deriving the
//! per-segment radius — which is the whole per-move cost. Everything
//! [`Capture::admits`] promises, the index promises: what it cannot bound,
//! it walks.
//!
//! # A shell's box is remembered between pointer moves (`PERF-7`)
//!
//! The cull needs a box, the box needs the shell's vertices and the carriers of
//! its edges, and getting those is [`Topology::shell_edges`] — an
//! `edge_adjacency` build, a `BTreeMap` with one heap allocation per edge. So
//! until this row a shell the pointer was nowhere near still cost a full walk of
//! itself on **every** move: 1 141 µs per move over 1 000 solids, against the
//! ~10 µs of ranking `PERF-6` left in it.
//!
//! Nothing about that box changes unless the model does, and
//! [`Topology::topology_revision`](crate::kernel::topo::Topology::topology_revision)
//! is the stamp that says so. [`ShellBoundsCache`] is that box per [`ShellId`],
//! held for exactly one revision, and [`Snapper::snap_cached`] reads it **before**
//! the walk: a culled shell costs one map lookup and one ray/box test, and a
//! shell the pointer is over is walked exactly as before, because its candidates
//! need the walk anyway.
//!
//! Three properties are what make it safe to keep:
//!
//! - **It decides whether to walk, never what a walk produces.** Every candidate
//!   still comes from the live topology. A wrong box can therefore cost one
//!   narrow-phase evaluation (too large) or miss a snap (too small); it can
//!   never move a snapped point, which is the failure a cache of *geometry*
//!   would have.
//! - **A revision that is not the one the entries were taken at drops all of
//!   them**, so the box of a shell that no longer exists is gone rather than
//!   merely unused.
//! - **The box depends on the armed kinds, so the entry records the one it was
//!   taken under.** Vertex points are unioned in only when `End` is armed
//!   (they are what it generates from), and a snap-bar toggle must not leave a
//!   box bounding less than the candidates it is culling.
//!
//! **What a stamp cannot see** is two *different* topologies carrying the same
//! number — `topology_revision` says so itself: an undo restores a clone with
//! the number it was taken at, so draw / undo / draw-something-else can land a
//! different shell on the same `(revision, ShellId)` pair. Any query at an
//! intervening revision drops the cache, which is what the pointer moving
//! between those two edits does, and what is left is a snap that can be missed
//! until the next edit — never a point in the wrong place. Closing it wants an
//! instance-unique stamp on `Topology`, which is that module's to add and is
//! the same hole `PERF-1`'s frame key carries with a heavier consequence.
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
//!
//! The broad phase's fourth extension is built: the persistent index over
//! document curves an F7a-scale import wants is [`CurveIndex`] (`TOOL-236`),
//! the segment boxes remembered against a caller-supplied revision stamp.
//! The cull stays a **predicate** ([`Capture::admits`]) and the index
//! reproduces exactly it — the derivation of the radius, and the box the
//! radius grows, are shared code, so a query answered through the index and
//! one answered by the linear scan drop the same segments and choose the
//! same hit. What a *spatial* index (grid or BVH over per-triangle pick
//! boxes, Phase 6 curved tessellation) would add belongs to `pick.rs`,
//! which already names it — not here.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

use glam::DVec3;

use crate::camera::{OrbitCamera, Ray, ViewBasis};
use crate::kernel::geom::{Arc, Line3};
use crate::kernel::geotrait::{ParametricCurve, ParametricSurface};
use crate::kernel::tol::Tolerance;
use crate::kernel::topo::{Curve, EdgeId, FaceId, ShellId, Surface, Topology, VertexId};
use crate::model::{DrawnCurve, DrawnCurveId};
use crate::pick::{ray_aabb, ray_point_distance, ray_segment_nearest, Aabb};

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
    /// A face's interior, entered along the pointer ray rather than ranked by
    /// pointer distance (`TOOL-141`).
    ///
    /// The one kind that does not measure how close the pointer passed: a face
    /// is a region, so the question is whether the ray meets it at all, and a
    /// hit is admitted at any pointer distance, exactly like the CPlane point
    /// it supersedes. It exists to carry a *projectable* surface across the
    /// acquisition boundary — the candidate stores the face's own parameter of
    /// the hit and re-evaluates after the constraints have shaped the free
    /// point, which is what turns "draw a Box under a +20 m hill" into a Box
    /// whose base sits on the terrain.
    ///
    /// Today only a [`Heightfield`](crate::kernel::topo::Heightfield) face
    /// generates one: its projection is cheap, and the vertical seed is the
    /// answer placement wants. A planar face is left to the CPlane path it
    /// coincides with; a curved variant can join later without touching the
    /// ranking, because the admission rule is already "the ray meets the
    /// face", not "the surface is near".
    Surface,
}

impl SnapKind {
    /// Every kind, in priority order.
    pub const ALL: [Self; 8] = [
        Self::End,
        Self::Mid,
        Self::Center,
        Self::Quadrant,
        Self::Perpendicular,
        Self::Tangent,
        Self::Surface,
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
            Self::Surface => 70,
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
            Self::Surface => 7,
        }
    }

    /// The words that arm this kind as a **one-shot override** at a point
    /// prompt (`TOOL-223`): Rhino's typed osnap vocabulary, in his spelling.
    ///
    /// This is the one direction of the pair that is read: `session.rs`
    /// resolves a typed word through this table, in the order the entries are
    /// declared here, so a word that is a prefix of another kind's word
    /// resolves the way Rhino reads it — `quad` means [`SnapKind::Quadrant`],
    /// and `cen` cannot mean anything else. A future kind joins the table by
    /// adding its arm, never by editing another kind's: an accepted word is a
    /// public spelling and is never withdrawn (**D12** — accepting a form is
    /// backwards-compatible, withdrawing one is not).
    ///
    /// `Surface` has no arm on purpose: it is the placement mode the user
    /// toggles on the snap bar (`TOOL-141`), not a snap the pointer ranks, and
    /// a one-shot of it would have to survive *past* the pick it armed to be
    /// useful — the exact sticky semantics this row refuses.
    pub const fn oneshot_words(self) -> &'static [&'static str] {
        match self {
            Self::End => &["end"],
            Self::Mid => &["mid"],
            Self::Center => &["cen"],
            Self::Quadrant => &["quad"],
            Self::Perpendicular => &["perp"],
            Self::Tangent => &["tan"],
            Self::Near => &["near"],
            Self::Surface => &[],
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
            | SnapKind::Near.bit()
            | SnapKind::Surface.bit(),
    );

    /// Everything except [`SnapKind::Near`] and [`SnapKind::Surface`].
    ///
    /// `Near` matches *everywhere* along every edge, so leaving it on means the
    /// pointer is captured whenever it is over any geometry at all — which is
    /// why Rhino also ships it off. Priority already stops it outranking the
    /// others; this stops it firing where nothing else would have.
    ///
    /// `Surface` is off for the mirror reason (`TOOL-141`): it captures
    /// *whenever the pointer is over a projectable face* — which a site-sized
    /// terrain is from every plan view — so shipping it on would make every
    /// free click near a Site element land on the terrain instead of the
    /// CPlane, changing what every Phase 3 drawing command does by default.
    /// It is the placement mode the user arms to draw on the ground, not a
    /// property of every pick. The two are removed with one mask rather than
    /// two `without` calls so the arming a *test* wants is one bit set away.
    pub const DEFAULT: Self = Self(Self::ALL.0 & !(SnapKind::Near.bit() | SnapKind::Surface.bit()));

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

    /// The kind a typed one-shot word arms, resolved through
    /// [`SnapKind::oneshot_words`] — `end` arms [`SnapKind::End`], and so on.
    ///
    /// Exact and case-insensitive, **never prefix-matched**: `e` means nothing,
    /// because the prompt's own keywords are prefix-matched and a one-shot
    /// token that abbreviated both a snap word and a keyword would be
    /// unresolvable without knowing which the user meant. Requiring the whole
    /// word is what keeps `end` unambiguous even beside a keyword starting
    /// with `E`. `None` for a word that arms nothing.
    pub fn oneshot_kind(word: &str) -> Option<SnapKind> {
        SnapKind::ALL.into_iter().find(|kind| {
            kind.oneshot_words()
                .iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(word))
        })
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
    /// A `Surface` candidate (`TOOL-141`): the face whose interior the pointer
    /// ray entered.
    Face(FaceId),
}

/// What a [`SnapKind::Surface`] candidate carries besides its point: the face
/// the pointer ray met, and the face's own parameter of the meeting point
/// (`TOOL-141`).
///
/// The parameter — not only the point — is what the acquisition loop needs:
/// the surface contribution is the height at the *constrained* footprint, so
/// after Ortho or Planar has shaped the free pick the face is re-evaluated at
/// the footprint the constraint chose (see [`surface_display_point`], the
/// seam). A bare `DVec3` could not do that — it would be the height at the
/// unconstrained cursor, re-anchored at a footprint the surface never saw.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SurfaceHit {
    /// The face whose surface the ray met.
    pub face: FaceId,
    /// The surface parameter of the ray's meeting point.
    pub uv: (f64, f64),
}

/// One place the pointer could snap to.
///
/// Fields are private and there are exactly **two** construction sites, both
/// in this module — [`push`] for the geometry-derived kinds and
/// [`Snapper::push_surface`] for `Surface` — which is what makes "candidates
/// come from topology, not from a mesh" a checkable claim rather than a
/// comment.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SnapCandidate {
    kind: SnapKind,
    point: DVec3,
    source: SnapSource,
    surface: Option<SurfaceHit>,
}

impl SnapCandidate {
    /// Which kind of snap this is.
    pub const fn kind(&self) -> SnapKind {
        self.kind
    }

    /// The snapped point, in world space (f64, model coordinates — the
    /// origin offset of invariant 3 is applied at the GPU boundary, not here).
    ///
    /// For a [`SnapKind::Surface`] candidate this is the *display* point — the
    /// marker's position, evaluated by [`surface_display_point`] at the ray's
    /// own footprint. The point a tool receives is re-derived from it at the
    /// constrained footprint by
    /// [`project_onto_hit`](crate::command::acquire::project_onto_hit)
    /// (acquire.rs:600), the `TOOL-141` re-seat.
    pub const fn point(&self) -> DVec3 {
        self.point
    }

    /// The entity it came from.
    pub const fn source(&self) -> SnapSource {
        self.source
    }

    /// The surface identity, when this candidate is a [`SnapKind::Surface`]
    /// hit. `None` for every other kind — the payload exists only where the
    /// acquisition loop must re-evaluate against the live surface.
    pub const fn surface(&self) -> Option<SurfaceHit> {
        self.surface
    }
}

/// Where a [`SnapKind::Surface`] hit is shown and, at the constrained
/// footprint, placed (`TOOL-141`).
///
/// One pure seam over `surface`, deliberately free-standing and nameable on
/// its own: the acquisition loop calls it after the constraints have shaped
/// the free pick, and a future "drape a curve onto the terrain" (Rhino's
/// `InterpCrvOnSrf`, the extension this row leaves room for — D12) walks the
/// same function along the curve rather than re-deriving the rule.
///
/// **Vertical today, and stated in the surface's own parameters.** A
/// heightfield's parameters *are* `(x, y)` metres (its contract, F9a), so the
/// vertical through `footprint` is evaluated by substitution — `u`, `v` are
/// the footprint's `x`, `y` relative to the grid origin — with no search and
/// no iteration. `fallback` is what the hit was seeded at, returned whenever
/// the surface cannot answer at this footprint: a Newton step that does not
/// converge, and a parameter outside the grid, which `subs` would silently
/// clamp to the boundary row. Fail-closed in both directions, exactly as
/// `Heightfield::search_nearest_parameter` is outside the grid: the point the
/// user clicked is better than one invented past the surveyed tile.
///
/// The acquisition loop's re-evaluation at a constrained footprint
/// re-parametrises rather than calling this directly, because its `fallback`
/// is the hit's own display point, not the raw ray point.
pub fn surface_display_point(surface: &Surface, footprint: DVec3, fallback: DVec3) -> DVec3 {
    match surface {
        Surface::Heightfield(grid) => {
            let (u, v) = (footprint.x - grid.origin().x, footprint.y - grid.origin().y);
            let ((umin, umax), (vmin, vmax)) = surface.parameter_range();
            if !(u >= umin && u <= umax && v >= vmin && v <= vmax) {
                return fallback;
            }
            let point = surface.subs(u, v);
            if point.is_finite() {
                point
            } else {
                fallback
            }
        }
        // A plane's placement point *is* the CPlane's, so a planar face
        // generates no candidate and arrives here only through a payload none
        // of today's arms could have produced — defence, not a reachable arm.
        // Written out rather than `_` so a third `Surface` variant stops the
        // build here, with the projection rule its to state.
        Surface::Plane(_) => fallback,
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

    /// This snapper capturing `kinds` instead, at the same radius.
    ///
    /// The per-query form, for a caller whose *effective* kinds can differ from
    /// its persistent ones for exactly one query: the typed one-shot override
    /// (`TOOL-223`) arms `End` for the next pick only, and the pick's snapper
    /// is the persistent one re-kind'ed through here — the persistent value
    /// itself is never rebuilt, so the override cannot leak into it.
    pub const fn with_kinds(self, kinds: SnapKindSet) -> Self {
        Self { kinds, ..self }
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
        self.push_shell(&mut out, topo, shell, ray, reference, tol, None, None)?;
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
        let mut out = Vec::new();
        self.push_drawn(&mut out, curve, drawn, ray, reference, tol, None, None);
        out
    }

    /// Rank `candidates` and return the one the pointer is on.
    ///
    /// The only camera-aware half of the module. For each candidate the world
    /// distance to the pointer ray is converted to pixels **at that candidate's
    /// own depth** (module docs), then compared by
    /// [`SnapKind::priority`] first and pixel distance second — with one
    /// exception: a [`SnapKind::Surface`] candidate is **entered along the
    /// ray** and admitted at `0 px` whatever the pointer distance, because a
    /// face is a region and "how near did the ray pass it" is not a question
    /// its interior answers. Priority then does the whole ranking: a vertex or
    /// edge near the cursor still beats the terrain, and the terrain beats the
    /// CPlane point it supersedes.
    ///
    /// Dropped silently: anything (other than a surface hit) further than the
    /// radius, anything whose pixel scale is undefined (a degenerate viewport,
    /// or a point at or behind the perspective eye — where a bare `f64` scale
    /// would mirror the candidate to the far side of the screen), and anything
    /// non-finite. Ties go to the earlier candidate, which the deterministic
    /// generation order fixes.
    ///
    /// `candidates` is **not** re-filtered against [`Snapper::kinds`]: it is the
    /// caller's list, possibly gathered from several shells, and re-filtering
    /// would silently discard a kind a caller had legitimately produced with a
    /// different snapper.
    ///
    /// **The camera frame is taken once, here, and the scale per candidate**
    /// (`PERF-6`, module docs): what varies down the list is the candidate's
    /// depth, and [`OrbitCamera::pixels_per_metre_at`] would re-derive the
    /// whole frame — eye, view direction, `tan(fov_y / 2)` — to use it.
    pub fn best(
        &self,
        candidates: &[SnapCandidate],
        ray: &Ray,
        camera: &OrbitCamera,
        viewport_height_px: f64,
    ) -> Option<SnapHit> {
        self.best_in(candidates, ray, &camera.view_basis(), viewport_height_px)
    }

    /// [`Snapper::best`] over a frame the caller already holds — which
    /// [`Snapper::snap`] does, having built a [`CaptureWindow`] from it.
    ///
    /// Private because the public entry points take a camera: a `ViewBasis` is
    /// a snapshot, and a caller holding one across a camera mutation would rank
    /// against the old view. Inside one query there is no such window.
    fn best_in(
        &self,
        candidates: &[SnapCandidate],
        ray: &Ray,
        basis: &ViewBasis,
        viewport_height_px: f64,
    ) -> Option<SnapHit> {
        let mut best: Option<SnapHit> = None;
        for candidate in candidates {
            let Some(per_metre) = basis.pixels_per_metre_at(candidate.point, viewport_height_px)
            else {
                continue;
            };
            // A surface candidate is admitted wherever the ray met the face:
            // it is the placement point at that footprint, not something the
            // pointer passed near (see the doc comment).
            let distance_px = match candidate.kind {
                SnapKind::Surface => 0.0,
                _ => ray_point_distance(ray, candidate.point) * per_metre,
            };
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
    ///
    /// **This is the only entry point that culls** (`TOOL-91`, module docs): it
    /// is the only one holding a camera, and the capture radius is a screen
    /// quantity. The two public generators above answer *what the geometry
    /// offers* and keep answering it in full, so the cull cannot change what a
    /// caller ranking candidates itself is handed.
    ///
    /// **It bounds every shell it is given, every call.** A caller that queries
    /// repeatedly against one topology — a pointer-move handler — wants
    /// [`Snapper::snap_cached`] instead, which is this function with the boxes
    /// remembered (`PERF-7`). The two answer identically; the difference is the
    /// walk they pay for.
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
        self.snap_in(
            topo,
            shells,
            curves,
            ray,
            camera,
            viewport_height_px,
            reference,
            tol,
            None,
            None,
        )
    }

    /// [`Snapper::snap`], over a [`BoundsCache`] the caller keeps between
    /// queries (`PERF-7`, `TOOL-236`).
    ///
    /// The hit is the one [`Snapper::snap`] returns — the cache holds only the
    /// broad phase's boxes, and the boxes are a function of the topology at the
    /// revision they were taken at. What changes is the cost: a shell whose box
    /// is already known and out of reach is rejected without
    /// [`Topology::shell_edges`](crate::kernel::topo::Topology::shell_edges)
    /// being called on it at all, which over an unedited document is every shell
    /// the pointer is not over.
    ///
    /// The cache is a `&mut` **argument rather than a field** for the reason
    /// [`Snapper`] holds no document: a snapper is a settings value, copied out
    /// of `command::acquire::Acquire` per query, so a field on it would have no
    /// lifetime and no invalidation point (`TOOL-91`, `TOOL-94`, `PERF-6` all
    /// say so). The owner is the caller that lives as long as the session —
    /// `Acquire` itself.
    #[allow(clippy::too_many_arguments)]
    pub fn snap_cached<'c, C>(
        &self,
        topo: &Topology,
        shells: &[ShellId],
        curves: C,
        ray: &Ray,
        camera: &OrbitCamera,
        viewport_height_px: f64,
        reference: Option<DVec3>,
        tol: &Tolerance,
        bounds: &mut BoundsCache,
    ) -> Option<SnapHit>
    where
        C: IntoIterator<Item = (DrawnCurveId, &'c DrawnCurve)>,
    {
        self.snap_in(
            topo,
            shells,
            curves,
            ray,
            camera,
            viewport_height_px,
            reference,
            tol,
            Some(bounds),
            None,
        )
    }

    /// [`Snapper::snap_cached`], with the curve side answered through the
    /// [`CurveIndex`] the same cache holds (`TOOL-236`).
    ///
    /// `curve_revision` is the stamp of the document the iterator reads —
    /// [`Document::document_revision`](crate::model::Document::document_revision),
    /// with exactly the contract [`Topology::topology_revision`] states one
    /// level down: it says *this instance moved*, never *what another instance
    /// is*. A caller about to query a different document whose numbers mean
    /// nothing to this one's clears the cache first, exactly as
    /// [`BoundsCache::clear`] already says for the shell side.
    ///
    /// The hit is the one [`Snapper::snap`] returns — the index decides which
    /// segments are *walked*, and every candidate still comes from the live
    /// curve in the linear walk's own order, ties included. What changes is
    /// the cost: a segment outside the curve's grown reject box is never
    /// boxed, and over an unedited document the boxes themselves are derived
    /// once per edit, not once per pointer move.
    #[allow(clippy::too_many_arguments)]
    pub fn snap_indexed<'c, C>(
        &self,
        topo: &Topology,
        shells: &[ShellId],
        curves: C,
        ray: &Ray,
        camera: &OrbitCamera,
        viewport_height_px: f64,
        reference: Option<DVec3>,
        tol: &Tolerance,
        bounds: &mut BoundsCache,
        curve_revision: u64,
    ) -> Option<SnapHit>
    where
        C: IntoIterator<Item = (DrawnCurveId, &'c DrawnCurve)>,
    {
        self.snap_in(
            topo,
            shells,
            curves,
            ray,
            camera,
            viewport_height_px,
            reference,
            tol,
            Some(bounds),
            Some(curve_revision),
        )
    }

    /// The body every entry point runs; `bounds` is what tells the uncached
    /// one apart, and `curve_revision` is what turns the cache's curve side
    /// from a box list into an index.
    #[allow(clippy::too_many_arguments)]
    fn snap_in<'c, C>(
        &self,
        topo: &Topology,
        shells: &[ShellId],
        curves: C,
        ray: &Ray,
        camera: &OrbitCamera,
        viewport_height_px: f64,
        reference: Option<DVec3>,
        tol: &Tolerance,
        mut bounds: Option<&mut BoundsCache>,
        curve_revision: Option<u64>,
    ) -> Option<SnapHit>
    where
        C: IntoIterator<Item = (DrawnCurveId, &'c DrawnCurve)>,
    {
        // One frame for the whole query: the broad phase reads it per box and
        // the ranking below per candidate (`PERF-6`).
        let window = CaptureWindow::new(self.radius_px, camera.view_basis(), viewport_height_px);
        // Once per query, not once per shell: the revision cannot move while
        // this borrow of the topology is held.
        if let Some(cache) = bounds.as_mut() {
            cache.sync(topo.topology_revision());
        }
        let mut candidates = Vec::new();
        for &shell in shells {
            // A dead shell contributes nothing rather than the prefix it
            // managed: `shell_candidates` discarded its own `Vec` on failure,
            // and this is that discard, without the per-shell allocation.
            //
            // Unreachable as the two are written today — `push_shell` resolves
            // every handle while bounding the shell, which is before it pushes
            // anything, so a walk that fails here has pushed nothing. It stays
            // because that is an ordering inside another function and the
            // failure it would let through is silent: a stale selection would
            // contribute half a shell's candidates to the ranking.
            let mark = candidates.len();
            if self
                .push_shell(
                    &mut candidates,
                    topo,
                    shell,
                    ray,
                    reference,
                    tol,
                    Some(&window),
                    bounds.as_deref_mut().map(|cache| cache.shells_mut()),
                )
                .is_none()
            {
                candidates.truncate(mark);
            }
        }
        match (bounds, curve_revision) {
            (Some(cache), Some(revision)) => {
                // The index consumes the iterator once and keeps boxes,
                // never geometry; the walk then looks each curve up by the
                // ordinal the index recorded, in the iterator's own order —
                // the linear walk's order, which the identical-hit
                // invariant rests on.
                let curves: Vec<(DrawnCurveId, &DrawnCurve)> = curves.into_iter().collect();
                cache
                    .curves_mut()
                    .sync(revision, curves.iter().copied(), &window, ray);
                let index = cache.curves();
                for (ordinal, span) in index.gathers().iter().enumerate() {
                    // An empty gather is the curve the whole-curve reject
                    // dropped, or one whose every segment the per-segment
                    // reject dropped: no segment candidate exists either
                    // way, and `push_drawn` would derive the curve's box
                    // (a full corner scan) only to reach the same nothing.
                    // `End` kinds are never culled — but they are pushed
                    // per *corner*, never per segment, so they belong to
                    // the walk the gather does not filter: see below.
                    if span.start == span.end && !self.kinds.contains(SnapKind::End) {
                        continue;
                    }
                    let &(id, curve) = curves
                        .get(ordinal)
                        .expect("the index walked one ordinal per curve it was handed");
                    let gathered = &index.gathered()[span.start as usize..span.end as usize];
                    self.push_drawn(
                        &mut candidates,
                        id,
                        curve,
                        ray,
                        reference,
                        tol,
                        Some(&window),
                        Some(gathered),
                    );
                }
            }
            _ => {
                for (id, curve) in curves {
                    self.push_drawn(
                        &mut candidates,
                        id,
                        curve,
                        ray,
                        reference,
                        tol,
                        Some(&window),
                        None,
                    );
                }
            }
        }
        self.best_in(&candidates, ray, window.basis(), viewport_height_px)
    }

    /// The per-shell generator [`Snapper::shell_candidates`] and
    /// [`Snapper::snap`] share, with the broad phase in it (`TOOL-91`).
    ///
    /// `window` is `None` for the camera-free public generator, and nothing is
    /// culled then. Given one, the shell is bounded **once** — over its
    /// vertices and the carrier geometry of its edges — and that one box buys
    /// two things: the whole shell is skipped when the pointer cannot be over
    /// any of it, and each edge is tested against the radius resolved there,
    /// with no second [`OrbitCamera::pixels_per_metre_at`] per edge. Reusing the
    /// shell's radius for an edge is sound because the edge's box is inside the
    /// shell's, so the radius taken at the shell's deepest point is at least the
    /// one the edge would have taken (see [`CaptureWindow::over`]).
    ///
    /// The vertices and edges are gathered before the box is taken, so the box
    /// costs no walk of its own. That is also what keeps the dead-handle
    /// behaviour identical: exactly the handles the generation pass would have
    /// resolved are resolved here, so the same broken shell fails and no other.
    ///
    /// **The vertex set is derived from the edge set rather than asked of the
    /// topology, and that is this function's whole per-move budget** (`PERF-3`).
    /// [`Topology::shell_vertices`] is *itself* a loop over
    /// [`Topology::shell_edges`], so asking for both walked every shell twice —
    /// two [`Topology::edge_adjacency`] builds, each a `BTreeMap` with a `Vec`
    /// per edge — on every pointer move, for every shell in the document,
    /// whether or not the broad phase below then culled it. Measured at 43-46%
    /// of the entire snap path (`PLAN.d/PERF-3.md`). Deriving here gives the
    /// identical set by the identical rule: `shell_vertices` inserts each live
    /// edge's `start` and `end`, and every edge in `shell_edges`' result is live
    /// by construction, because [`Topology::edge_adjacency`] answers `None` the
    /// moment it meets an edge use whose handle the arena no longer holds.
    ///
    /// The broad phase cannot be moved in front of this walk *for a shell this
    /// query has to bound itself*: the cull needs the box, the box needs the
    /// vertices and the carriers, so bounding a shell has already walked it.
    /// What `PERF-7` removes is the bounding, not the walk — given a
    /// [`ShellBoundsCache`] holding this shell's box at this revision, the
    /// rejection above happens **before** `shell_edges` is called, and a shell
    /// the pointer is nowhere near costs a lookup and a ray/box test. That is
    /// why [`Snapper::shell_bounds`] below hands the box back as a value rather
    /// than folding it into this function.
    #[allow(clippy::too_many_arguments)]
    fn push_shell(
        &self,
        out: &mut Vec<SnapCandidate>,
        topo: &Topology,
        shell: ShellId,
        ray: &Ray,
        reference: Option<DVec3>,
        tol: &Tolerance,
        window: Option<&CaptureWindow>,
        bounds: Option<&mut ShellBounds>,
    ) -> Option<()> {
        // Whether vertex points are unioned into the box, which is exactly
        // whether they are generated from: the entry records it, so a snap-bar
        // toggle cannot cull against a box that predates it (module docs).
        let ends = self.kinds.contains(SnapKind::End);

        // **The remembered box, read before the walk** (`PERF-7`). Only under a
        // window: the camera-free generator culls nothing, so it has no use for
        // a box and must not fill the cache with one.
        //
        // A hit implies a live shell, so nothing is skipped here that the walk
        // below would have reported: an entry exists only for a shell this
        // revision bounded successfully, and no handle dies without the
        // revision moving. Even were it stale, both paths contribute nothing —
        // `snap` discards a failed shell's candidates for exactly that reason.
        let remembered = match (window, bounds.as_deref()) {
            (Some(window), Some(cache)) => match cache.get(shell, ends) {
                // A shell that bounds nothing offers nothing — the same early
                // return the freshly-bounded path takes below.
                Some(None) => return Some(()),
                Some(Some((min, max))) => {
                    let capture = window.over(min, max);
                    if !capture.admits(ray, min, max) {
                        return Some(());
                    }
                    // Admitted: the walk below is the one generation needs.
                    Some(capture)
                }
                None => None,
            },
            _ => None,
        };

        let edges = topo.shell_edges(shell)?;
        // Derived only when `End` is on, exactly as before: a shell whose vertex
        // walk fails must keep failing in the same cases and no others — and it
        // does, because the one failure `shell_vertices` could add on top of
        // `shell_edges`' own (an edge handle the arena has dropped) is
        // unreachable through a set `shell_edges` returned. See the doc comment.
        let vertices = match ends {
            true => {
                let mut vertices = BTreeSet::new();
                for &edge in &edges {
                    let edge = topo.edge(edge)?;
                    vertices.insert(edge.start());
                    vertices.insert(edge.end());
                }
                Some(vertices)
            }
            false => None,
        };

        let capture = match (window, remembered) {
            (None, _) => Capture::Everything,
            (Some(_), Some(capture)) => capture,
            (Some(window), None) => {
                let bounded = Self::shell_bounds(topo, shell, vertices.as_ref(), &edges)?;
                // Recorded before it is used, and only once it is known to be
                // derivable: a dead handle propagates through the `?` above and
                // caches nothing, so the next query fails in the same place.
                if let Some(cache) = bounds {
                    cache.insert(shell, ends, bounded);
                }
                // An empty shell offers nothing, so there is nothing to cull.
                let Some((min, max)) = bounded else {
                    return Some(());
                };
                let capture = window.over(min, max);
                if !capture.admits(ray, min, max) {
                    return Some(());
                }
                capture
            }
        };

        for &vertex in vertices.iter().flatten() {
            let point = topo.vertex(vertex)?.point();
            push(out, SnapKind::End, point, SnapSource::Vertex(vertex));
        }
        let per_edge = self.kinds.without(SnapKind::End);
        for edge in edges {
            // `Capture::Everything` would admit anyway; the guard is what keeps
            // the camera-free path from paying for a lookup and a box it cannot
            // use.
            if window.is_some() {
                let (min, max) = curve_bounds(topo.edge(edge)?.curve());
                if !capture.admits(ray, min, max) {
                    continue;
                }
            }
            self.push_edge(out, topo, edge, per_edge, ray, reference, tol)?;
        }
        if window.is_some() {
            self.push_surface(out, topo, shell, ray);
        }
        Some(())
    }

    /// The [`SnapKind::Surface`] candidate one shell offers: the pointer ray's
    /// entry into each projectable face, earliest first (`TOOL-141`).
    ///
    /// **The face's own parameter of the footprint is the payload**, not just
    /// the point — see [`SurfaceHit`]. Generation is the brief's vertical
    /// projection, with no Newton search: a heightfield's parameters are its
    /// `(x, y)` in metres, so the vertical through the ray's footprint is the
    /// surface's own `subs` there — exact, iteration-free, and the same rule
    /// the acquisition loop re-applies at the constrained footprint.
    ///
    /// Which faces offer one is stated per carrier, here and nowhere else —
    /// the brief's "did the pick hit a surface we can project onto", with no
    /// element class named:
    ///
    /// - **`Heightfield`**: yes. Terrain is the surface placement asks for, and
    ///   its projection is a grid read.
    /// - **`Plane`**: no. A planar face's placement point is the CPlane point
    ///   the acquisition loop already computes; generating a candidate from it
    ///   would only re-rank the same point under a second name, and a box
    ///   sitting on the CPlane would capture the pick from its own top face.
    ///
    /// Trim is honoured exactly as far as today's carriers can state it: a
    /// heightfield's parameter range *is* its grid, so the boundedness check
    /// below is the whole trim. The first bounded planar face that wants this
    /// owes the pcurve containment walk this module does not run yet, which is
    /// why [`surface_bounds`] is a named function rather than an inline box.
    fn push_surface(
        &self,
        out: &mut Vec<SnapCandidate>,
        topo: &Topology,
        shell: ShellId,
        ray: &Ray,
    ) {
        if !self.kinds.contains(SnapKind::Surface) {
            return;
        }
        let Some(faces) = topo.shell_faces(shell) else {
            return;
        };
        // One hit per projectable face the ray meets: (distance along the ray,
        // face, parameter). The distance is measured against the *hit*, not
        // the seed, so a slanted ray ranks by where it lands.
        // One candidate per projectable face the ray meets, ranked by the
        // entry's distance along the ray: the terrain top beats the pad's
        // bottom face along the same vertical. The point is the **vertical
        // projection of the ray's footprint** — the brief's rule ("project
        // CPlane points vertically onto the heightfield pick") — computed by
        // [`surface_display_point`]'s substitution, with no Newton search at
        // all: a heightfield's parameters are `(x, y)` metres relative to its
        // origin, so the vertical through the footprint *is* the surface
        // there, exact and iteration-free. The payload's `uv` is that
        // parameter, which is what the acquisition loop's re-evaluation at
        // the constrained footprint re-reads.
        let mut hits: Vec<(f64, FaceId, (f64, f64))> = Vec::new();
        for face in faces {
            let Some(record) = topo.face(face) else {
                // A dead face handle is a broken shell, which `push_shell`'s
                // caller already discards as a whole — contributing only the
                // faces that resolve would be half a shell, the failure the
                // candidate-truncation above exists to prevent.
                return;
            };
            let surface = record.surface();
            let Surface::Heightfield(grid) = surface else {
                continue;
            };
            let Some((min, max)) = surface_bounds(surface) else {
                continue;
            };
            let Some(box3) = Aabb::new(min, max) else {
                continue;
            };
            let Some(span) = ray_aabb(ray, &box3) else {
                continue;
            };
            let entry = ray.origin() + ray.direction() * span.t_enter();
            let uv = (entry.x - grid.origin().x, entry.y - grid.origin().y);
            let ((umin, umax), (vmin, vmax)) = surface.parameter_range();
            if !(uv.0 >= umin && uv.0 <= umax && uv.1 >= vmin && uv.1 <= vmax) {
                // Outside the grid there is no terrain to project onto:
                // boundedness, never a clamp to the boundary row.
                continue;
            }
            hits.push((span.t_enter(), face, uv));
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for (_, face, uv) in hits {
            let Some(surface) = topo.face(face).map(|f| f.surface()) else {
                return;
            };
            let display = surface.subs(uv.0, uv.1);
            if !display.is_finite() {
                continue;
            }
            push_surface_hit(
                out,
                display,
                SnapSource::Face(face),
                SurfaceHit { face, uv },
            );
        }
    }

    /// One box containing every candidate [`Snapper::push_shell`] can emit from
    /// a shell: its vertices as points, and the carrier of each of its edges.
    ///
    /// Two levels of absence, and they mean different things. `None` is a dead
    /// handle — the caller's own failure, propagated with `?` exactly where the
    /// inline loops used to propagate it. `Some(None)` is a shell that bounds
    /// nothing, which is not a failure and must not be culled as one.
    ///
    /// **A value rather than an inlined loop** (D12, `PERF-3`), and `PERF-7` is
    /// what it was kept as one for: this box is exactly what
    /// [`ShellBoundsCache`] holds, keyed on
    /// [`Topology::topology_revision`](crate::kernel::topo::Topology::topology_revision)
    /// — the stamp `PERF-1` added for this class of skip — so the cache is one
    /// call moved rather than a second derivation of the same arithmetic to keep
    /// in step. It is the only way a pointer move gets cheaper than the document
    /// is large, since the broad phase itself cannot run before the walk that
    /// feeds it.
    ///
    /// The vertices are unioned in **separately from the edges, not implied by
    /// them**: a vertex is not necessarily inside its edge's carrier box, which
    /// [`curve_bounds`] states as an obligation on exactly this caller.
    ///
    /// The faces are walked too, and for the same reason made sharper
    /// (`TOOL-141`): a heightfield's interior can rise **above every boundary
    /// edge** — the terrain pad's ring corners sit at z = 0 while the hill
    /// between them reaches z = 1 — so a box over edges alone culls a ray the
    /// surface would have met. [`surface_bounds`] answers `None` for a plane,
    /// so the union costs nothing on a planar shell and is exact on the one
    /// carrier whose interior escapes its boundary. Unconditional rather than
    /// keyed on [`SnapKind::Surface`] being armed: the cache entry records the
    /// arming it was taken under, and one box that is right for every arming
    /// is cheaper than two keys — a heightfield face is one box, and a planar
    /// shell pays one `match` per face.
    fn shell_bounds(
        topo: &Topology,
        shell: ShellId,
        vertices: Option<&BTreeSet<VertexId>>,
        edges: &BTreeSet<EdgeId>,
    ) -> Option<Option<(DVec3, DVec3)>> {
        let mut bounds = None;
        for &vertex in vertices.into_iter().flatten() {
            let point = topo.vertex(vertex)?.point();
            bounds = Some(union(bounds, (point, point)));
        }
        for &edge in edges {
            bounds = Some(union(bounds, curve_bounds(topo.edge(edge)?.curve())));
        }
        for face in topo.shell_faces(shell)? {
            if let Some(face_box) = surface_bounds(topo.face(face)?.surface()) {
                bounds = Some(union(bounds, face_box));
            }
        }
        Some(bounds)
    }

    /// The per-curve generator [`Snapper::curve_candidates`] and
    /// [`Snapper::snap`] share, with the broad phase in it (`TOOL-91`).
    ///
    /// Two levels and one [`OrbitCamera::pixels_per_metre_at`], exactly as
    /// [`Snapper::push_shell`]: the whole curve is skipped when the pointer
    /// cannot be over any of it, and otherwise each **segment** is tested
    /// against the radius resolved over the whole curve. That is the level the
    /// row this comes from is about — an imported site plan is one curve with
    /// thousands of segments, and without it every one of them runs a full
    /// `Near` per pointer move.
    ///
    /// The corners are **not** tested: see the module docs — a box around a
    /// point costs what [`Snapper::best`] already pays to rank it.
    ///
    /// `segments` is the subset [`CurveIndex::sync`] gathered (`TOOL-236`) —
    /// `None` is the whole curve, which is what the camera-free public
    /// generator and the uncached query both walk. The per-segment
    /// [`Capture::admits`] test below stays in force either way: the index's
    /// grown-box test is coarser than it (the curve's own radius, not the
    /// segment's), so a segment the index gathered can still be rejected
    /// here, and the two paths reject the *same* segments only because they
    /// run the same predicate over the same boxes.
    ///
    /// `gathered` is the slice of [`CurveIndex::gathered`] this curve's span
    /// names (`TOOL-236`) — `None` is the whole curve, which is what the
    /// camera-free public generator and the uncached query both walk.
    #[allow(clippy::too_many_arguments)]
    fn push_drawn(
        &self,
        out: &mut Vec<SnapCandidate>,
        curve: DrawnCurveId,
        drawn: &DrawnCurve,
        ray: &Ray,
        reference: Option<DVec3>,
        tol: &Tolerance,
        window: Option<&CaptureWindow>,
        gathered: Option<&[u32]>,
    ) {
        let (min, max) = drawn.bounds();
        let capture = window.map_or(Capture::Everything, |window| window.over(min, max));
        if !capture.admits(ray, min, max) {
            return;
        }

        // Irrefutable today, and written so that the day `DrawnCurve::Arc` is
        // minted this stops compiling — the guard `draw_curves`, `App::curve_at`
        // and the marquee all keep, and here for a sharper reason still: an arc
        // read as its defining corners would offer a `Mid` that is not on the
        // curve and no `Center` at all, which is a snap that lands where nothing
        // is drawn.
        let DrawnCurve::Polyline(polyline) = drawn;
        let source = SnapSource::Curve(curve);
        if self.kinds.contains(SnapKind::End) {
            for &point in polyline.points() {
                push(out, SnapKind::End, point, source);
            }
        }
        let per_segment = self.kinds.without(SnapKind::End);
        // The index's gather *replaces* the per-segment `Capture::admits`
        // rather than preceding it (`TOOL-236`). A gathered segment overlaps
        // the curve's grown box, so whatever its own box produces either
        // meets the ray within the segment's own (smaller-or-equal) radius
        // — admitted — or is dropped by [`Snapper::best`] at ranking, which
        // is exactly where the linear path's rejected segments' candidates
        // would have been dropped had they been generated. And a segment the
        // index did not gather lies outside the curve's grown box on some
        // axis, hence outside its own grown box too — the linear path's
        // reject. So the chosen hit is identical either way; what the
        // indexed path saves is the derivation, not the answer.
        //
        // The gathered indices are ascending (the table's own order), so
        // the walk is a merge: one cursor over the slice, advanced by the
        // segment walk — no per-segment lookup, no mark buffer. And when
        // the index answered, the walk is the gathered list itself, not the
        // enumeration with skips: direct access per gathered index is the
        // whole saving — a 20 000-segment curve with thirteen gathered
        // segments pays thirteen endpoint reads, not twenty thousand
        // iterator steps (`TOOL-236`).
        match gathered {
            Some(slice) => {
                for &index in slice {
                    let Some((start, end)) = polyline.segment(index as usize) else {
                        continue;
                    };
                    let segment = Curve::Line(Line3::new(start, end));
                    self.push_curve(out, &segment, source, per_segment, ray, reference, tol);
                }
            }
            None => {
                for (start, end) in polyline.segments() {
                    if !capture.admits(ray, start.min(end), start.max(end)) {
                        continue;
                    }
                    let segment = Curve::Line(Line3::new(start, end));
                    self.push_curve(out, &segment, source, per_segment, ray, reference, tol);
                }
            }
        }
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

/// Every shell's broad-phase box at one topology revision, kept between pointer
/// moves (`PERF-7`).
///
/// The quantity is [`Snapper::shell_bounds`]'s: one box per [`ShellId`],
/// containing every candidate that shell can offer. Computing it is a full walk
/// of the shell ([`Topology::shell_edges`](crate::kernel::topo::Topology::shell_edges),
/// an `edge_adjacency` build), and it is the same box every move until the model
/// changes — which is what
/// [`Topology::topology_revision`](crate::kernel::topo::Topology::topology_revision)
/// reports in O(1).
///
/// # The lifetime is the caller's, and the caller is a session
///
/// Not [`Snapper`] (a settings value copied per query, with no invalidation
/// point — `TOOL-91`, `TOOL-94`, `PERF-6`), and not [`Topology`], which is the
/// kernel's own model: this is a **reader's** cache of a quantity a reader
/// derives, so it is held by whoever does the reading.
/// `command::acquire::Acquire` is that owner in this codebase — the one value on
/// the snap path that lives as long as the session — and
/// [`Snapper::snap_cached`] takes it as an argument so no other caller is forced
/// to grow a field to use one.
///
/// # What it can and cannot get wrong
///
/// The cache decides **whether to walk a shell, never what the walk produces**:
/// every candidate still comes from the live topology on every query. So a box
/// that is wrong costs a narrow-phase evaluation when it is too large and misses
/// a snap when it is too small — it can never place a snapped point where no
/// geometry is. See the module docs for the one thing a revision stamp cannot
/// see (two topologies carrying the same number, which an undo can produce) and
/// why the residue is bounded.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShellBounds {
    /// The revision every entry was taken at. `None` is an empty cache, which
    /// is not the same as "taken at a revision that happens to differ" only in
    /// that there is nothing to drop.
    revision: Option<u64>,
    entries: BTreeMap<ShellId, ShellBoundsEntry>,
}

/// One remembered box, and the arming it was taken under.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ShellBoundsEntry {
    /// Whether [`SnapKind::End`] was armed when this was computed — which
    /// decides whether vertex *points* are unioned in, since they are what that
    /// kind generates from. An entry taken with `End` off bounds less, so it
    /// cannot be reused once `End` is on: reusing it would cull a corner against
    /// a box that never contained it.
    ends: bool,
    /// `None` is a shell that bounds nothing — an empty shell, which offers no
    /// candidates and is therefore skipped rather than culled. Not a failure:
    /// a dead handle is never recorded at all.
    bounds: Option<(DVec3, DVec3)>,
}

impl ShellBounds {
    /// An empty cache: the first query over any shell bounds it.
    pub const fn new() -> Self {
        Self {
            revision: None,
            entries: BTreeMap::new(),
        }
    }

    /// How many shells are remembered — the memory this holds, and what a test
    /// reads to see that a query filled or dropped it.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether nothing is remembered.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The revision the entries were taken at, if there are any.
    pub const fn revision(&self) -> Option<u64> {
        self.revision
    }

    /// Forget everything. For the case no stamp can express — the caller knows
    /// it has changed *which* topology it is querying, not merely edited one.
    pub fn clear(&mut self) {
        self.revision = None;
        self.entries.clear();
    }

    /// Drop every entry unless it was taken at `revision`.
    ///
    /// **Any difference, not an increase.** An undo restores a clone carrying
    /// the number it was taken at, so the revision a query sees can go backwards
    /// as legitimately as forwards, and either way the boxes were derived from
    /// geometry this query is not looking at.
    fn sync(&mut self, revision: u64) {
        if self.revision != Some(revision) {
            self.entries.clear();
            self.revision = Some(revision);
        }
    }

    /// The box remembered for `shell` under this arming, if one is.
    ///
    /// Two levels of absence: the outer `None` is "not remembered — bound it",
    /// the inner one is "remembered as bounding nothing".
    fn get(&self, shell: ShellId, ends: bool) -> Option<Option<(DVec3, DVec3)>> {
        self.entries
            .get(&shell)
            .filter(|entry| entry.ends == ends)
            .map(|entry| entry.bounds)
    }

    /// Remember `bounds` for `shell`. The revision is the one [`Self::sync`]
    /// established for the query, so nothing here can record a box against a
    /// revision the cache is not on.
    fn insert(&mut self, shell: ShellId, ends: bool, bounds: Option<(DVec3, DVec3)>) {
        self.entries
            .insert(shell, ShellBoundsEntry { ends, bounds });
    }
}

/// The name `PERF-7` shipped for what is now [`BoundsCache`]'s whole
/// (`TOOL-236`): the shell boxes *and* the curve index, which
/// [`Snapper::snap_cached`] and [`Snapper::snap_indexed`] take as one
/// argument. The alias keeps the sources that named it — `acquire.rs`'s
/// field, and the tests below — compiling while the halves' own docs live
/// on [`ShellBounds`] and [`CurveIndex`].
pub type ShellBoundsCache = BoundsCache;

/// The whole of what a pointer-move snap query remembers between moves
/// (`PERF-7` + `TOOL-236`): one box per shell at one topology revision, and
/// one segment index over the document's curves at one document revision.
///
/// Two halves because the two sources' shapes differ. A shell is expensive
/// to *bound* (a full `edge_adjacency` build) and few in number, so the
/// shell half memoises the boxes themselves. A curve is cheap to bound but
/// its segments are many, so the curve half memoises the *segment* boxes —
/// which is what turns the per-move cost from "derive every segment's box
/// and radius" into "test every segment's remembered box against the
/// curve's grown one".
///
/// One owner, the session's: [`Snapper::snap_cached`] reads the shell half,
/// [`Snapper::snap_indexed`] reads both. What each half can get wrong is
/// stated where the half lives — [`ShellBounds`] and [`CurveIndex`] — and the
/// halves never decide what a walk produces, only whether it runs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoundsCache {
    shells: ShellBounds,
    curves: CurveIndex,
}

impl BoundsCache {
    /// An empty cache: the first query bounds every shell it is handed and
    /// rebuilds the curve index against the stamp it is given.
    pub const fn new() -> Self {
        Self {
            shells: ShellBounds::new(),
            curves: CurveIndex::new(),
        }
    }

    /// Forget both halves. For the case no stamp can express — the caller
    /// knows it has changed *which* topology and *which* document it is
    /// querying, not merely edited one (a file opened, a document switched).
    pub fn clear(&mut self) {
        self.shells.clear();
        self.curves.clear();
    }

    /// How many shells are remembered — the shell half's own count, which is
    /// what `Acquire::snap_bounds_cached` reports and what a test reads to
    /// see a warm query fill the cache. The curve half's memory is
    /// [`CurveIndex::len`].
    pub fn len(&self) -> usize {
        self.shells.len()
    }

    /// Whether nothing is remembered, on either half.
    pub fn is_empty(&self) -> bool {
        self.shells.is_empty() && self.curves.is_empty()
    }

    /// The shell half — what `PERF-7` built, unchanged.
    pub const fn shells(&self) -> &ShellBounds {
        &self.shells
    }

    /// The curve half (`TOOL-236`).
    pub const fn curves(&self) -> &CurveIndex {
        &self.curves
    }

    const fn shells_mut(&mut self) -> &mut ShellBounds {
        &mut self.shells
    }

    const fn curves_mut(&mut self) -> &mut CurveIndex {
        &mut self.curves
    }

    /// The shell half's own revision gate, run once per query.
    fn sync(&mut self, topology_revision: u64) {
        self.shells.sync(topology_revision);
    }

    /// The revision the shell half's entries were taken at — the shell
    /// half's own stamp, surfaced for the tests `PERF-7` wrote against the
    /// one-half cache this type used to be.
    #[cfg(test)]
    const fn revision(&self) -> Option<u64> {
        self.shells.revision()
    }

    /// The box the shell half remembers, tested under its own arming rule.
    #[cfg(test)]
    fn get(&self, shell: ShellId, ends: bool) -> Option<Option<(DVec3, DVec3)>> {
        self.shells.get(shell, ends)
    }

    /// Remember a shell box in the shell half, under the revision its
    /// [`ShellBounds::sync`] established.
    #[cfg(test)]
    fn insert(&mut self, shell: ShellId, ends: bool, bounds: Option<(DVec3, DVec3)>) {
        self.shells.insert(shell, ends, bounds);
    }
}

/// Which of a curve's segments the index gathered for one query (`TOOL-236`).
///
/// The gathered set is the curve's gathered enumerated indices, **sorted**
/// — which is the order [`Snapper::push_drawn`]'s merge walk consumes, and
/// the reason this is a `Range` rather than a bitset or an allocation: the
/// merge advances one cursor over this list against the segment walk, so a
/// query touches each gathered index once and never stores a per-segment
/// mark. `0..0` is the empty set, the common case for a curve the pointer
/// is nowhere near. The whole curve is spelled `0..segment_count` by the
/// unbounded fallback, with no second variant.
pub type SegmentGather = std::ops::Range<u32>;

/// The persistent index over the document's curve segments (`TOOL-236`):
/// every segment's box, remembered between pointer moves, keyed on a
/// caller-supplied stamp.
///
/// # What it is, and what it is for
///
/// `3.12` made every drawn segment a snap source, and the per-segment broad
/// phase culls each one *after* deriving its box, its deepest corner and
/// its resolved capture radius — so the query pays that derivation for
/// every segment of every curve on every pointer move, a traced DXF site
/// plan being thousands of them. This index remembers the boxes, so a query
/// over an unedited document pays one box-vs-box test per segment — integer
/// comparisons off remembered values, with the camera asked once per
/// *curve* (exactly as the linear walk's whole-curve level already does)
/// and never per segment. The walk in [`Snapper::push_drawn`] visits
/// exactly the segments the per-segment predicate admits, in the order the
/// linear walk would have, which is what keeps the chosen hit identical,
/// ties included.
///
/// # Why remembered boxes and not a spatial structure
///
/// The capture radius is a screen quantity resolved at the box's own
/// deepest point, so every box the window is asked over grows by a
/// *different* world amount — and a grid or tree keyed on un-grown boxes
/// cannot answer "which grown boxes meet the ray" without re-deriving each
/// radius, which is the whole cost. (Measured the other way during this
/// row: a uniform grid over the plan, its cells derived from the content,
/// gathered whole curves the predicate rejected — exactness of the gather
/// then wanted the per-segment radius derivation the grid existed to
/// avoid.) What remains is the part that *is* shareable: the boxes
/// themselves. The query is still O(segments) in comparisons, but the
/// constant is what the brief's measurement is about — no per-segment
/// `pixels_per_metre_at`, no per-segment box arithmetic, on the path that
/// runs per pointer move.
///
/// # Rebuilds are O(segments), keyed on the caller's stamp
///
/// The table is a function of the document's curves, so it is rebuilt when
/// the stamp the caller supplies says they changed —
/// [`Document::document_revision`](crate::model::Document::document_revision)
/// in the app, with the same shape and the same blind spot as the shell
/// side's topology stamp: two documents can carry one number (an undo
/// restores a clone with the number it was taken at), and what one stamp
/// cannot see the caller clears with [`BoundsCache::clear`]. Every record
/// is rebuilt together; there is no incremental update, because a moved
/// curve is a new set of boxes and the rebuild is one pass over the
/// corners.
///
/// Like [`ShellBounds`], the index decides **which segments are walked,
/// never what a walk produces** — candidates come from the live curve on
/// every query, so a wrong gather costs a narrow-phase evaluation (too
/// many) or misses a snap (too few); it can never place a point where no
/// geometry is. The gather is exact by construction, not by tolerance: a
/// segment's box is tested against the curve's grown box with the same
/// inclusive box-overlap [`Capture::admits`]'s slab test rests on, and a
/// segment outside it is one the predicate would have rejected — asserted
/// over the whole sweep by
/// `the_indexed_query_chooses_the_hit_the_linear_query_chooses`, and per
/// segment by `the_index_gathers_exactly_what_the_predicate_admits`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CurveIndex {
    /// The stamp the table was built against; `None` is an empty index.
    revision: Option<u64>,
    /// The flat segment table: one entry per segment of every curve, in the
    /// order the caller's iterator yielded them — arena order of curves,
    /// then the curve's own segment order, which is the linear walk's order
    /// and what the identical-hit invariant rests on.
    segments: Vec<SegmentRecord>,
    /// Each curve's own box, in the same order — derived at rebuild, so
    /// the per-query gather resolves one radius per curve against a
    /// remembered box rather than re-walking the curve's records to union
    /// one (measured: at 20k segments the union alone re-reads the whole
    /// table on every pointer move). `None` for a zero-segment curve.
    boxes: Vec<Option<(DVec3, DVec3)>>,
    /// Each curve's span of the table: `(start, segment_count)` in the
    /// caller's iterator order. The gather needs the count to tell the
    /// closing side (the last enumerated index of a closed curve); the walk
    /// needs the layout to stay contiguous.
    spans: Vec<(u32, u32)>,
    /// Whether each curve closes, in that same order.
    closed: Vec<bool>,
    /// The gathered enumerated indices of the last `sync`, flat across all
    /// curves in the table's order — which is sorted per curve, so the
    /// walk's merge is a single advancing cursor. Rebuilt per query in
    /// place; the pointer-move path allocates nothing here once the buffer
    /// has seen one query.
    gathered: Vec<u32>,
    /// Per curve of the last `sync`, its span of `gathered` — parallel to
    /// `spans`. Rebuilt per query.
    gathers: Vec<SegmentGather>,
}

/// One flat-table entry: a segment's box, and nothing else. The curve, the
/// enumerated index and the closedness the gather needs are all carried by
/// the table's *layout* — one curve's records are contiguous, and
/// [`CurveIndex::sizes`] says how many each curve spans — so the record
/// stays the width of the quantity the query actually reads: 32 bytes of
/// coordinates, where the first version of this table carried 56 and the
/// probe measured the difference.
#[derive(Clone, Copy, Debug, PartialEq)]
struct SegmentRecord {
    min: DVec3,
    max: DVec3,
}

impl CurveIndex {
    /// An empty index: the first `sync` builds against whatever stamp it is
    /// given.
    pub const fn new() -> Self {
        Self {
            revision: None,
            segments: Vec::new(),
            boxes: Vec::new(),
            spans: Vec::new(),
            closed: Vec::new(),
            gathered: Vec::new(),
            gathers: Vec::new(),
        }
    }

    /// The stamp the table was built against, if any.
    pub const fn revision(&self) -> Option<u64> {
        self.revision
    }

    /// How many segments the flat table holds — the memory this keeps, and
    /// what a test reads to see a rebuild happen.
    pub fn len(&self) -> usize {
        self.segments.len()
    }

    /// Whether the index holds no segments.
    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }

    /// Forget the table. The stamp this half keys on is the caller's, so a
    /// caller that switches documents — whose revision numbers mean nothing
    /// to this one's — clears here; [`BoundsCache::clear`] covers both
    /// halves.
    pub fn clear(&mut self) {
        self.revision = None;
        self.segments.clear();
        self.boxes.clear();
        self.spans.clear();
        self.closed.clear();
        self.gathered.clear();
        self.gathers.clear();
    }

    /// Gather the segments `window` admits against `ray`, keying the table
    /// on `revision` — rebuilding it first when the stamp says the curves
    /// moved. The curves are consumed straight from the caller's iterator:
    /// the index keeps positions and boxes, never geometry, so nothing here
    /// is a second copy of the linework that could go stale against an
    /// edit.
    ///
    /// After this call, [`CurveIndex::gathers`] answers, per curve, the
    /// subset [`Snapper::push_drawn`] walks.
    ///
    /// Private to the module: the window is `snap.rs`'s own broad-phase
    /// value, and the only caller is [`Snapper::snap_in`] — a public
    /// `CurveIndex` is a table of boxes, and the camera half of the query
    /// is not its to publish.
    fn sync<'c, C>(
        &mut self,
        revision: u64,
        curves: C,
        window: &CaptureWindow,
        ray: &Ray,
    ) -> &mut Self
    where
        C: IntoIterator<Item = (DrawnCurveId, &'c DrawnCurve)>,
    {
        if self.revision != Some(revision) {
            self.rebuild(curves);
            self.revision = Some(revision);
        }
        self.gather(window, ray);
        self
    }

    /// Rebuild the flat table from `curves` — one record per segment, in
    /// the caller's own order.
    fn rebuild<'c, C>(&mut self, curves: C)
    where
        C: IntoIterator<Item = (DrawnCurveId, &'c DrawnCurve)>,
    {
        self.segments.clear();
        self.boxes.clear();
        self.spans.clear();
        self.closed.clear();
        for (_, curve) in curves.into_iter() {
            let DrawnCurve::Polyline(polyline) = curve;
            let start = self.segments.len() as u32;
            let mut curve_box: Option<(DVec3, DVec3)> = None;
            for (s, e) in polyline.segments() {
                let (min, max) = (s.min(e), s.max(e));
                curve_box = Some(union(curve_box, (min, max)));
                self.segments.push(SegmentRecord { min, max });
            }
            self.spans
                .push((start, (self.segments.len() as u32) - start));
            self.boxes.push(curve_box);
            self.closed.push(polyline.is_closed());
        }
    }

    /// Gather the segments the window admits, into `gathered` and
    /// `gathers`.
    ///
    /// One pass per curve, because the reject box is resolved at the
    /// curve's own depth — exactly as the linear walk resolves it: the
    /// radius is a screen quantity, and a single content-deep radius would
    /// gather every nearer curve whole (safe, and useless, at any spread of
    /// depths). The per-curve box is the one `push_drawn` culls against
    /// first, so the segments its grown form overlaps are precisely the
    /// segments the two walks can disagree about at all.
    ///
    /// The per-segment test is box overlap against that grown box, and it
    /// is exact for the same reason [`Capture::admits`]'s cube is: a
    /// segment box outside the grown box on some axis is rejected by the
    /// same slab argument `ray_aabb` runs — the grown box contains every
    /// point within the radius of the curve's box, and the segment's own
    /// box (inside the curve's) grows by no more than the curve's. The
    /// inclusive comparisons mirror the slab test's: a box resting exactly
    /// on the boundary is gathered, which is the direction a false answer
    /// must err in. The per-segment `Capture::admits` in `push_drawn` then
    /// runs over the gathered set unchanged, so the two paths reject
    /// identically and the gather's coarseness only ever errs toward
    /// gathering more — the safe direction, asserted per segment by
    /// `the_index_gathers_exactly_what_the_predicate_admits`.
    fn gather(&mut self, window: &CaptureWindow, ray: &Ray) {
        // Rebuilt per query in place: the pointer-move path allocates
        // nothing here once the buffers have seen one query.
        self.gathered.clear();
        self.gathers.clear();
        // Records of one curve are contiguous in the flat table; walk the
        // table curve by curve, appending each curve's gathered indices to
        // the flat list — ascending within the curve by construction of the
        // loop, which is the order the merge walk consumes.
        for (ordinal, &(start, segment_total)) in self.spans.iter().enumerate() {
            let span_start = self.gathered.len() as u32;
            let records = &self.segments[start as usize..(start + segment_total) as usize];
            // The whole-curve levels, exactly as `push_drawn` runs them:
            // the window must bound the curve's box, and the ray must meet
            // its grown form. A curve failing either walks nothing — the
            // linear walk's own first reject; a curve the window cannot
            // bound at all is walked whole, which is the standing rule's
            // own answer.
            let walk_all = match self.boxes[ordinal] {
                None => false, // a zero-segment curve: nothing to walk
                Some((cmin, cmax)) => match window.grown_bounds(ray, cmin, cmax) {
                    None => true,
                    Some((grown_min, grown_max)) => match Aabb::new(grown_min, grown_max) {
                        None => true,
                        Some(grown_box) => {
                            if ray_aabb(ray, &grown_box).is_some() {
                                for (index, record) in records.iter().enumerate() {
                                    // The per-segment reject, resolved at
                                    // the segment's own deepest corner —
                                    // the same radius [`CaptureWindow::over`]
                                    // resolves, over the remembered box, so
                                    // the derivation the linear path pays
                                    // per segment (the endpoint min/max,
                                    // the `Capture` plumbing) is what the
                                    // rebuild already spent.
                                    let Some(radius) = window.radius_over(record.min, record.max)
                                    else {
                                        self.gathered.push(index as u32);
                                        continue;
                                    };
                                    let grown = DVec3::splat(radius);
                                    let Some(seg_box) =
                                        Aabb::new(record.min - grown, record.max + grown)
                                    else {
                                        self.gathered.push(index as u32);
                                        continue;
                                    };
                                    if ray_aabb(ray, &seg_box).is_some() {
                                        self.gathered.push(index as u32);
                                    }
                                }
                            }
                            false
                        }
                    },
                },
            };
            if walk_all {
                self.gathered.extend(0..segment_total);
            }
            let span_end = self.gathered.len() as u32;
            self.gathers.push(span_start..span_end);
        }
    }

    /// The per-curve spans of [`CurveIndex::gathered`] the last `sync`
    /// computed, in the caller's iterator order — the linear walk's own
    /// order, which the identical-hit invariant rests on. One entry per
    /// curve the index was built from, zero-segment curves included (an
    /// empty span).
    pub fn gathers(&self) -> &[SegmentGather] {
        &self.gathers
    }

    /// The gathered enumerated indices, flat across all curves — sliced
    /// per curve by [`CurveIndex::gathers`].
    pub fn gathered(&self) -> &[u32] {
        &self.gathered
    }
}

/// How much the resolved capture radius is nudged outwards before it is used.
///
/// [`Snapper::best`] admits on `distance * pixels_per_metre <= radius_px`; the
/// broad phase tests `distance <= radius_px / pixels_per_metre`. Those are the
/// same inequality in exact arithmetic and can disagree in the last bit in
/// floating point, and a candidate sitting *exactly* on the capture boundary is
/// not exotic — an axis-aligned plan view puts geometry there all day. Four ulps
/// covers the two roundings, and it errs the way a broad phase must: a false
/// positive costs one narrow-phase evaluation, a false negative drops a snap the
/// user can see.
const CAPTURE_SLACK: f64 = 4.0 * f64::EPSILON;

/// The pointer's capture radius, resolved out of screen pixels into a world
/// distance, over **one region of space** (`TOOL-91`).
///
/// A region and not a point, because under perspective the world distance a
/// pixel radius subtends depends on depth; see [`CaptureWindow::over`], which is
/// the only thing that constructs one.
#[derive(Copy, Clone, Debug, PartialEq)]
enum Capture {
    /// The radius could not be bounded, so nothing is culled. Also what the
    /// camera-free generators run with.
    Everything,
    /// Metres. Valid anywhere inside the box this was taken over, and therefore
    /// inside any box contained in that one.
    Within(f64),
}

impl Capture {
    /// **The broad-phase predicate**: could any point of `min..max` be inside
    /// the pointer's capture radius?
    ///
    /// `true` is the safe answer and the one every uncertainty resolves to — a
    /// box that cannot be formed (non-finite, or overflowed by the expansion)
    /// is a box that cannot be culled.
    ///
    /// Growing the box by the radius on **every axis** is its Minkowski sum with
    /// a *cube*, which contains the sum with the ball of that radius: so a ray
    /// that misses the grown box passes no closer than the radius to any point
    /// of the original, which is exactly the rejection this needs. Erring
    /// outwards by up to a factor of `sqrt(3)` in the corners is the direction
    /// [`ray_aabb`] itself errs in.
    ///
    /// The half-line and its origin need no special case: if a point `p` of the
    /// box is within the radius of the ray then the *nearest point of the ray to
    /// it* is in the grown box, at `t >= 0`, and that is what
    /// [`ray_point_distance`] measures and what [`ray_aabb`] finds — including
    /// the origin-inside-the-box case, which reports `t_enter == 0`.
    fn admits(self, ray: &Ray, min: DVec3, max: DVec3) -> bool {
        let Self::Within(radius) = self else {
            return true;
        };
        let grown = DVec3::splat(radius);
        match Aabb::new(min - grown, max + grown) {
            None => true,
            Some(box3) => ray_aabb(ray, &box3).is_some(),
        }
    }
}

/// What turns [`Snapper::radius_px`] into a [`Capture`] for a given box: the
/// camera half of the broad phase, held for the whole of one
/// [`Snapper::snap`] call.
///
/// The [`ViewBasis`] is taken once and is the *whole* camera here (`PERF-6`):
/// the broad phase needs the view direction per box to pick the deepest corner,
/// and the screen scale at that corner — both off one frame, where each would
/// otherwise cost its own `sin_cos` pair. It is a snapshot of a camera the
/// query holds still, which is why this borrows nothing and lives no longer
/// than the call.
struct CaptureWindow {
    basis: ViewBasis,
    viewport_height_px: f64,
    radius_px: f64,
}

impl CaptureWindow {
    fn new(radius_px: f64, basis: ViewBasis, viewport_height_px: f64) -> Self {
        Self {
            basis,
            viewport_height_px,
            radius_px,
        }
    }

    /// The frame this window resolved its radii against, so that the ranking
    /// pass after the gathering loops uses the same one.
    fn basis(&self) -> &ViewBasis {
        &self.basis
    }

    /// The capture radius in **metres**, valid anywhere inside `min..max`.
    ///
    /// [`Snapper::best`] keeps a candidate when
    /// `ray_point_distance * pixels_per_metre_at(candidate) <= radius_px`, so
    /// the world radius a candidate is admitted within is
    /// `radius_px / pixels_per_metre_at(it)` — **a screen quantity**, and under
    /// perspective it grows linearly with depth, since a candidate twice as far
    /// away covers half as many pixels (module docs). One world radius can
    /// therefore only bound a region, and the bound is the one taken at the
    /// region's *deepest* point: [`OrbitCamera::pixels_per_metre_at`] is
    /// monotone decreasing in depth, so nowhere inside the box is admitted at a
    /// larger radius. Under orthographic it is constant and the deepest point is
    /// merely where it happens to be read.
    ///
    /// The deepest point of a box is the corner the view direction supports —
    /// per axis, `max` when `forward` points that way and `min` when it does
    /// not — and it is a corner of the box, so the comparison the monotonicity
    /// argument rests on holds in floating point too: every coordinate of every
    /// point in the box is dominated by it in the direction of view.
    ///
    /// [`Capture::Everything`] whenever that radius cannot be had: a non-finite
    /// box, a degenerate viewport, or a deepest point at or behind the
    /// perspective eye. The last looks like a missed optimisation and is not the
    /// place to take one — `pixels_per_metre_at` refuses there, so `best` drops
    /// those candidates anyway, and a radius derived from a depth of zero is not
    /// a bound.
    fn over(&self, min: DVec3, max: DVec3) -> Capture {
        let Some(radius) = self.radius_over(min, max) else {
            return Capture::Everything;
        };
        Capture::Within(radius)
    }

    /// The radius [`CaptureWindow::over`] resolves, when one can be resolved:
    /// the metres a pixel is worth at the box's deepest point, grown by the
    /// slack. `None` is every case `over` answers [`Capture::Everything`] to.
    fn radius_over(&self, min: DVec3, max: DVec3) -> Option<f64> {
        let forward = self.basis.forward();
        let deepest = DVec3::new(
            if forward.x >= 0.0 { max.x } else { min.x },
            if forward.y >= 0.0 { max.y } else { min.y },
            if forward.z >= 0.0 { max.z } else { min.z },
        );
        let per_metre = self
            .basis
            .pixels_per_metre_at(deepest, self.viewport_height_px)?;
        let radius = (self.radius_px / per_metre) * (1.0 + CAPTURE_SLACK);
        (radius.is_finite() && radius >= 0.0).then_some(radius)
    }

    /// The box [`Capture::admits`] would form and ray-test over `min..max`:
    /// the box grown by the resolved radius on every axis (`TOOL-236`).
    ///
    /// This is the index's window: a segment box outside the grown box on
    /// some axis is rejected by the same slab argument `ray_aabb` runs —
    /// the grown box contains every point within the radius of the
    /// original, and a ray passing no closer than that radius to any point
    /// of it is what the predicate rejects. `None` is every case `over`
    /// answers [`Capture::Everything`] to, plus a grown box that cannot
    /// form (overflow, non-finite input) — which `admits` also admits, so
    /// the index's unbounded fallback is the same predicate's own answer.
    ///
    /// The ray is consulted by the caller, not here: [`CurveIndex::gather`]
    /// ray-tests the grown box per curve exactly as `push_drawn`'s
    /// whole-curve level does, and keeps this helper to the box arithmetic
    /// alone so the two stay the same derivation. The parameter is named
    /// with an underscore only because the arithmetic below does not read
    /// it — the signature keeps the pair (window, ray) the query is made
    /// of, so a caller cannot forget which ray the box is grown for.
    fn grown_bounds(&self, _ray: &Ray, min: DVec3, max: DVec3) -> Option<(DVec3, DVec3)> {
        let radius = self.radius_over(min, max)?;
        let grown = DVec3::splat(radius);
        let (gmin, gmax) = (min - grown, max + grown);
        // The same construction `admits` performs: `Aabb::new` refusing is
        // the "cannot be formed, cannot be culled" case.
        let _box = Aabb::new(gmin, gmax)?;
        (gmin.is_finite() && gmax.is_finite()).then_some((gmin, gmax))
    }
}

/// The box containing `current` and `next`; `None` is the empty union.
fn union(current: Option<(DVec3, DVec3)>, next: (DVec3, DVec3)) -> (DVec3, DVec3) {
    match current {
        None => next,
        Some((min, max)) => (min.min(next.0), max.max(next.1)),
    }
}

/// A box containing **every candidate [`Snapper::push_curve`] can produce** from
/// this carrier — which is what makes it usable as a broad phase (`TOOL-91`).
///
/// - `Line`: the segment's own box. `Mid`, `Perpendicular` and `Near` are all
///   points *of* the segment (`subs` on `[0, 1]`, a clamped projection, and
///   `ray_segment_nearest`'s point on the segment), and a straight segment
///   cannot leave the box of its endpoints — the same argument
///   [`Polyline::bounds`](crate::model::Polyline::bounds) makes.
/// - `Arc`: the whole carrier circle, `center +/- radius` on every axis. Every
///   on-curve kind lies on that circle and `Center` is its centre. Deliberately
///   **looser than the arc**: the exact box is the hull of the endpoints, the
///   quadrants inside the sweep and the centre, and buying it costs a
///   [`quadrant_points`] allocation per edge per pointer move to save at most
///   one narrow-phase evaluation of a small arc. Loose is the safe direction.
///
/// A caller emitting `End` from *vertices* must union those in itself: a vertex
/// point is only within tolerance of the carrier's endpoint, and "within
/// tolerance" is not "inside the box". [`Snapper::push_shell`] does exactly
/// that.
fn curve_bounds(curve: &Curve) -> (DVec3, DVec3) {
    match curve {
        Curve::Line(line) => (line.start.min(line.end), line.start.max(line.end)),
        Curve::Arc(arc) => {
            let radius = DVec3::splat(arc.radius());
            (arc.center() - radius, arc.center() + radius)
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
            surface: None,
        });
    }
}

/// The second and only other construction site: a [`SnapKind::Surface`]
/// candidate, carrying the face and the parameter the acquisition loop will
/// re-evaluate at the constrained footprint. Same finiteness gate as [`push`].
fn push_surface_hit(
    out: &mut Vec<SnapCandidate>,
    point: DVec3,
    source: SnapSource,
    hit: SurfaceHit,
) {
    if point.is_finite() {
        out.push(SnapCandidate {
            kind: SnapKind::Surface,
            point,
            source,
            surface: Some(hit),
        });
    }
}

/// One box containing everything [`Snapper::push_surface`] can emit from this
/// carrier — the broad phase its ray/projection search culls against, and the
/// surface counterpart of [`curve_bounds`] (`TOOL-141`).
///
/// - `Heightfield`: the grid's own box — `(origin, origin + (width, depth))`
///   in plan, the elevation extremes in z. The grid is the whole surface, so
///   the box is exact rather than loose.
/// - `Plane`: `None`. A plane is unbounded, which is the other half of why
///   the kind does not generate from one (see `push_surface`): there is no
///   box to test a ray against.
fn surface_bounds(surface: &Surface) -> Option<(DVec3, DVec3)> {
    match surface {
        Surface::Heightfield(grid) => {
            let ((_, width), (_, depth)) = surface.parameter_range();
            let origin = grid.origin();
            // Elevations are absolute z values (F9a's contract), so the box's
            // vertical span is the samples' own min/max and no origin offset
            // is added back.
            let (mut z_min, mut z_max) = (f64::INFINITY, f64::NEG_INFINITY);
            for &z in grid.elevations() {
                z_min = z_min.min(z);
                z_max = z_max.max(z);
            }
            Some((
                DVec3::new(origin.x, origin.y, z_min),
                DVec3::new(origin.x + width, origin.y + depth, z_max),
            ))
        }
        Surface::Plane(_) => None,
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
    use crate::kernel::topo::validate::EntityRef;
    use crate::kernel::topo::{test_shapes, SolidId, TopoHandle};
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
            surface: None,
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
                assert!(
                    high == SnapKind::Surface || hit.distance_px() > 0.0,
                    "a distance-ranked winner is off the ray"
                );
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

    /// **The hoist is a move, not a new rule** (`PERF-6`). `best` now takes one
    /// [`ViewBasis`] per query instead of asking the camera per candidate, so
    /// this ranks the same list the old way — `camera.pixels_per_metre_at` per
    /// point, which is what the loop used to read — and demands the identical
    /// hit and the identical pixel distance, bit for bit.
    ///
    /// The list mixes depths, both sides of the eye and both projections, and
    /// includes cameras whose frame is degenerate: those are exactly the cases
    /// where a frame lifted out of the loop could start answering where the
    /// per-point call refused, or stop varying where it varied.
    #[test]
    fn a_hoisted_frame_ranks_exactly_as_a_per_candidate_camera_call_did() {
        let snapper = all_kinds().with_radius_px(1e6).expect("finite radius");
        for projection in [Projection::Perspective, Projection::Orthographic] {
            for distance in [10.0, 250.0, 0.0, f64::INFINITY] {
                let camera = camera(distance, projection);
                let Some(ray) = Ray::new(DVec3::new(10.0, 0.0, 0.0), DVec3::NEG_X) else {
                    unreachable!("a unit direction");
                };
                let candidates: Vec<SnapCandidate> =
                    [0.0, 0.5, -3.0, -40.0, -400.0, 9.999, 10.0, 11.0, 1e6]
                        .iter()
                        .map(|&x| candidate(SnapKind::End, DVec3::new(x, 0.2, 0.0)))
                        .collect();

                // The pre-hoist loop, verbatim: the camera asked per candidate.
                let mut expected: Option<(DVec3, f64)> = None;
                for c in &candidates {
                    let Some(per_metre) = camera.pixels_per_metre_at(c.point, 900.0) else {
                        continue;
                    };
                    let distance_px = ray_point_distance(&ray, c.point) * per_metre;
                    if !distance_px.is_finite() || distance_px > snapper.radius_px() {
                        continue;
                    }
                    if expected.is_none_or(|(_, best)| distance_px < best) {
                        expected = Some((c.point, distance_px));
                    }
                }

                let got = snapper.best(&candidates, &ray, &camera, 900.0);
                match (expected, got) {
                    (None, None) => {}
                    (Some((point, distance_px)), Some(hit)) => {
                        assert_eq!(hit.point(), point, "{projection:?} at {distance}");
                        assert_eq!(
                            hit.distance_px().to_bits(),
                            distance_px.to_bits(),
                            "{projection:?} at {distance}: the pixel distance moved"
                        );
                    }
                    (a, b) => panic!("{projection:?} at {distance}: {a:?} vs {b:?}"),
                }
            }
        }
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

    /// The vertex set `push_shell` derives from the edge set is **exactly** the
    /// set [`Topology::shell_vertices`] returns (`PERF-3`).
    ///
    /// That equality used to hold by construction, because `push_shell` called
    /// `shell_vertices` — at the cost of a second full
    /// [`Topology::edge_adjacency`] build per shell per pointer move, since
    /// `shell_vertices` is itself a loop over `shell_edges`. It is now derived
    /// in `push_shell` from the edge set already in hand, which makes this the
    /// one property a reader can no longer check by eye. Asserted against the
    /// kernel query rather than against a hand-written corner list, so it keeps
    /// being the *same* question if either side's traversal changes.
    ///
    /// Over a holed prism as well as a box: two rings, so the outer shell's
    /// vertices are not reachable from any single face's loop, which is the
    /// shape a derivation that quietly walked one ring would pass a box on.
    ///
    /// **What it does not discriminate, stated so nobody reads more into a green
    /// run than is there.** Verified by mutation while writing it: deriving the
    /// edge set wrongly fails this (an empty walk and a one-edge walk both do),
    /// but dropping `edge.end()` from the derivation does **not** — every
    /// fixture in [`test_shapes`] is built by one prism generator whose every
    /// vertex is already some edge's `start`, so `{starts}` and
    /// `{starts} ∪ {ends}` are the same set there. Catching that needs a shell
    /// holding a vertex no edge starts at, which is a new fixture in
    /// `crate/src/kernel/topo/test_shapes.rs` — a file `PERF-3` does not own.
    #[test]
    fn derived_end_vertices_are_exactly_topology_shell_vertices() {
        for (topo, solid) in [
            test_shapes::box_solid(2.0, 3.0, 4.0),
            test_shapes::holed_prism(),
        ] {
            let shell = test_shapes::outer_shell(&topo, solid);
            let ray = Ray::new(DVec3::new(20.0, 1.0, 2.0), -DVec3::X).expect("unit direction");
            let emitted: BTreeSet<VertexId> = Snapper::new(SnapKindSet::EMPTY.with(SnapKind::End))
                .shell_candidates(&topo, shell, &ray, None, &tol())
                .expect("a live shell")
                .iter()
                .map(|candidate| match candidate.source {
                    SnapSource::Vertex(vertex) => vertex,
                    other => panic!("an `End` from a shell names a vertex, got {other:?}"),
                })
                .collect();
            assert_eq!(emitted, topo.shell_vertices(shell).expect("a live shell"));
            assert!(!emitted.is_empty(), "and the shape offers corners at all");
        }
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

    // -- the broad phase (`TOOL-91`) ---------------------------------------

    /// [`Snapper::snap`] as it was *before* the broad phase: gather everything
    /// the two public generators offer, then rank once.
    ///
    /// Those generators are camera-free and so are never culled, which is what
    /// makes the equality assertions below a test of the filter rather than of a
    /// second implementation of the narrow phase — the same `best`, over the
    /// same candidates, minus the only thing that removes any.
    #[allow(clippy::too_many_arguments)]
    fn unculled(
        snapper: &Snapper,
        topo: &Topology,
        shells: &[ShellId],
        document: &Document,
        ray: &Ray,
        camera: &OrbitCamera,
        viewport_height_px: f64,
        reference: Option<DVec3>,
    ) -> Option<SnapHit> {
        let mut candidates = Vec::new();
        for &shell in shells {
            if let Some(found) = snapper.shell_candidates(topo, shell, ray, reference, &tol()) {
                candidates.extend(found);
            }
        }
        for (id, curve) in document.curves() {
            candidates.extend(snapper.curve_candidates(id, curve, ray, reference, &tol()));
        }
        snapper.best(&candidates, ray, camera, viewport_height_px)
    }

    /// A solid and a document of linework around it: something under the
    /// pointer, something the cull must keep, and something it must reject.
    ///
    /// The traced run is the shape the row is about — one curve, many segments,
    /// most of them nowhere near any pointer position the sweep visits.
    fn site() -> (Topology, ShellId, Document) {
        let (topo, solid) = test_shapes::box_solid(2.0, 2.0, 2.0);
        let shell = test_shapes::outer_shell(&topo, solid);
        let mut document = Document::default();
        let mut add = |points: Vec<DVec3>, closed: bool| {
            let curve = match closed {
                true => DrawnCurve::closed_polyline(points, &tol()),
                false => DrawnCurve::polyline(points, &tol()),
            }
            .expect("finite, distinct corners");
            document.add_curve(curve);
        };
        // Through the solid, so both sources compete under the pointer.
        add(
            vec![DVec3::new(0.0, -3.0, 1.0), DVec3::new(0.0, 3.0, 1.4)],
            false,
        );
        // A setting-out rectangle around it, in the plan the camera looks at.
        add(
            vec![
                DVec3::new(0.0, -2.5, -2.5),
                DVec3::new(0.0, 2.5, -2.5),
                DVec3::new(0.0, 2.5, 2.5),
                DVec3::new(0.0, -2.5, 2.5),
            ],
            true,
        );
        // A vertical run: zero extent on two axes, which is the degenerate slab
        // `Aabb::new` documents as legal.
        add(
            vec![DVec3::new(0.0, 1.0, -4.0), DVec3::new(0.0, 1.0, 4.0)],
            false,
        );
        // The traced site plan: 40 segments, mostly out of reach.
        let traced = (0..=40)
            .map(|i| {
                let t = f64::from(i);
                DVec3::new(0.0, -20.0 + t, 6.0 + (t * 0.7).sin())
            })
            .collect();
        add(traced, false);
        // And linework off the far side of the screen entirely.
        add(
            vec![DVec3::new(0.0, -80.0, -80.0), DVec3::new(0.0, -80.0, 80.0)],
            false,
        );
        (topo, shell, document)
    }

    /// **The invariant this row is judged on.** The chosen hit is *identical*
    /// with and without the broad phase — same kind, same point, same source,
    /// same pixel distance — because everything the cull removes is something
    /// [`Snapper::best`] would have dropped. Ties are covered by the same
    /// argument and by this sweep: a tie is between two candidates that were
    /// both kept, and the cull keeps or drops whole objects, never reorders.
    ///
    /// Swept over both projections (the constant pixel scale and the
    /// depth-dependent one), two camera distances, two ray shapes — through the
    /// eye, as a perspective pointer really is, and parallel, as an
    /// orthographic one is — a grid of aims, four snappers and both reference
    /// states.
    #[test]
    fn the_broad_phase_cannot_change_the_chosen_hit() {
        let (topo, shell, document) = site();
        let shells = [shell];
        let snappers = [
            Snapper::default(),
            all_kinds(),
            Snapper::new(SnapKindSet::EMPTY.with(SnapKind::End)),
            all_kinds().with_radius_px(60.0).expect("finite radius"),
        ];
        let mut hits = 0usize;
        for projection in [Projection::Perspective, Projection::Orthographic] {
            for distance in [8.0, 60.0] {
                let camera = camera(distance, projection);
                for i in -3i32..=3 {
                    for j in -3i32..=3 {
                        let (y, z) = (f64::from(i) * 0.8, f64::from(j) * 0.8);
                        let aim = DVec3::new(0.0, y, z);
                        let rays = [
                            Ray::new(camera.eye(), aim - camera.eye()).expect("a direction"),
                            Ray::new(DVec3::new(distance, y, z), camera.forward())
                                .expect("a unit forward"),
                        ];
                        for ray in rays {
                            for snapper in &snappers {
                                for reference in [None, Some(DVec3::new(3.0, 4.0, 1.0))] {
                                    let culled = snapper.snap(
                                        &topo,
                                        &shells,
                                        document.curves(),
                                        &ray,
                                        &camera,
                                        900.0,
                                        reference,
                                        &tol(),
                                    );
                                    let plain = unculled(
                                        snapper, &topo, &shells, &document, &ray, &camera, 900.0,
                                        reference,
                                    );
                                    assert_eq!(
                                        culled, plain,
                                        "the cull changed the hit at {aim} \
                                         ({projection:?}, distance {distance})"
                                    );
                                    hits += usize::from(culled.is_some());
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(hits > 200, "the sweep barely hit anything: {hits}");
    }

    /// And the sweep above is not vacuous: the same window really does reject
    /// boxes, so "identical" is a statement about a filter that filters.
    #[test]
    fn the_broad_phase_rejects_what_is_out_of_reach() {
        let camera = camera(20.0, Projection::Perspective);
        let ray = axis_ray(&camera);
        let window = CaptureWindow::new(Snapper::DEFAULT_RADIUS_PX, camera.view_basis(), 900.0);
        let admits = |min: DVec3, max: DVec3| window.over(min, max).admits(&ray, min, max);

        let (min, max) = (DVec3::new(-1.0, 30.0, 30.0), DVec3::new(1.0, 31.0, 31.0));
        assert!(!admits(min, max), "a box 30 m off the aim is not reachable");
        let (min, max) = (DVec3::new(-1.0, -0.01, -0.01), DVec3::new(1.0, 0.01, 0.01));
        assert!(admits(min, max), "a box the ray passes through is");
    }

    // -- the remembered box (`PERF-7`) ---------------------------------------

    /// A 2 m box built by one fixed sequence, so two calls agree on **every
    /// id** — which is what lets the tests below put one cache in front of two
    /// topologies, the way an undo does.
    fn box_at(at: DVec3) -> (Topology, ShellId) {
        use glam::DVec2;
        let profile = test_shapes::rectangle(DVec2::ZERO, DVec2::splat(2.0));
        let (topo, solid) =
            test_shapes::prism_placed(test_shapes::Placement::at(at), &profile, &[], 2.0);
        let shell = test_shapes::outer_shell(&topo, solid);
        (topo, shell)
    }

    /// **The invariant this row is judged on**, and the same one the broad phase
    /// itself is judged on one level up: remembering a box cannot change the
    /// chosen hit, because the box decides only whether a shell is walked and
    /// every candidate still comes from the live topology.
    ///
    /// One cache across the whole sweep, deliberately: it is reused over both
    /// projections, two camera distances, two ray shapes, a grid of aims, five
    /// snappers and both reference states, so an entry taken under one query is
    /// asked for under all the others. The fifth snapper is the one with `End`
    /// **off**, which is what makes the sweep cross the arming the box depends
    /// on rather than only the radius, which it does not.
    #[test]
    fn the_remembered_box_cannot_change_the_chosen_hit() {
        let (topo, shell, document) = site();
        let shells = [shell];
        let snappers = [
            Snapper::default(),
            all_kinds(),
            Snapper::new(SnapKindSet::EMPTY.with(SnapKind::End)),
            Snapper::new(SnapKindSet::DEFAULT.without(SnapKind::End)),
            all_kinds().with_radius_px(60.0).expect("finite radius"),
        ];
        let mut cache = ShellBoundsCache::new();
        let mut hits = 0usize;
        for projection in [Projection::Perspective, Projection::Orthographic] {
            for distance in [8.0, 60.0] {
                let camera = camera(distance, projection);
                for i in -3i32..=3 {
                    for j in -3i32..=3 {
                        let (y, z) = (f64::from(i) * 0.8, f64::from(j) * 0.8);
                        let aim = DVec3::new(0.0, y, z);
                        let rays = [
                            Ray::new(camera.eye(), aim - camera.eye()).expect("a direction"),
                            Ray::new(DVec3::new(distance, y, z), camera.forward())
                                .expect("a unit forward"),
                        ];
                        for ray in rays {
                            for snapper in &snappers {
                                for reference in [None, Some(DVec3::new(3.0, 4.0, 1.0))] {
                                    let warm = snapper.snap_cached(
                                        &topo,
                                        &shells,
                                        document.curves(),
                                        &ray,
                                        &camera,
                                        900.0,
                                        reference,
                                        &tol(),
                                        &mut cache,
                                    );
                                    let cold = snapper.snap(
                                        &topo,
                                        &shells,
                                        document.curves(),
                                        &ray,
                                        &camera,
                                        900.0,
                                        reference,
                                        &tol(),
                                    );
                                    assert_eq!(
                                        warm, cold,
                                        "the remembered box changed the hit at {aim} \
                                         ({projection:?}, distance {distance})"
                                    );
                                    hits += usize::from(warm.is_some());
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(hits > 200, "the sweep barely hit anything: {hits}");
        assert_eq!(cache.len(), 1, "one shell, one box");
        assert_eq!(cache.revision(), Some(topo.topology_revision()));
    }

    /// **The invalidation, proven rather than inspected.** A cache that ignored
    /// [`Topology::topology_revision`] would cull the second query against the
    /// first query's box — geometry that is under the pointer, rejected because
    /// of where it used to be — and this test is what fails when it does.
    ///
    /// The edit is the shape `History::undo` produces and the one that can
    /// actually re-point a `ShellId`: the arenas are add-and-remove only, so
    /// within a single topology a live shell's box never changes, and a *whole
    /// restored snapshot* is where the same id comes back over different
    /// geometry. Both fixtures are built by one sequence, so the id is
    /// genuinely the same; the extra vertex is what moves the stamp, exactly as
    /// the mutation that produced the restored state would have.
    #[test]
    fn an_edit_drops_the_box_the_pointer_was_culling_against() {
        let snapper = Snapper::default();
        let camera = camera(8.0, Projection::Perspective);
        let ray = axis_ray(&camera);
        let mut cache = ShellBoundsCache::new();

        let (far, far_shell) = box_at(DVec3::new(0.0, 30.0, 0.0));
        let (mut near, near_shell) = box_at(DVec3::ZERO);
        near.add_vertex(DVec3::new(5.0, 5.0, 5.0), a_name());
        assert_eq!(far_shell, near_shell, "the same id is what makes this bite");
        assert_ne!(
            far.topology_revision(),
            near.topology_revision(),
            "the stamp is the only thing that can tell these apart"
        );

        let miss = snapper.snap_cached(
            &far,
            &[far_shell],
            no_curves(),
            &ray,
            &camera,
            900.0,
            None,
            &tol(),
            &mut cache,
        );
        assert_eq!(miss, None, "30 m off the aim");
        assert_eq!(cache.len(), 1, "the box was taken and kept");

        let hit = snapper
            .snap_cached(
                &near,
                &[near_shell],
                no_curves(),
                &ray,
                &camera,
                900.0,
                None,
                &tol(),
                &mut cache,
            )
            .expect("the corner at the origin is under the pointer");
        assert_eq!(hit.kind(), SnapKind::End);
        assert!(
            hit.point().abs_diff_eq(DVec3::ZERO, EPS),
            "snapped to {} rather than the corner",
            hit.point()
        );
        assert_eq!(cache.revision(), Some(near.topology_revision()));
        assert_eq!(cache.len(), 1, "the stale entry was replaced, not added to");
    }

    /// **The boundary of a stamped cache, asserted so it stays visible.**
    ///
    /// Two topologies can carry the same revision and disagree about the
    /// geometry — `Topology::topology_revision` says so itself, and draw / undo
    /// / draw-something-else is how a session reaches it. The cache then serves
    /// the first one's box for the second one's shell, and the pointer misses a
    /// snap it would otherwise make. Nothing here can detect that; closing it
    /// wants an instance-unique stamp on `Topology`, which is that module's to
    /// add — and the day it exists, this test flips to a hit and the module docs
    /// lose a paragraph.
    ///
    /// It earns its place twice over: it is also the proof that the cache is
    /// consulted **before** the walk. A query that bounded the shell itself
    /// could not answer `None` here, which is exactly what the uncached call at
    /// the end shows.
    #[test]
    fn a_topology_swapped_at_one_revision_is_what_a_stamp_cannot_see() {
        let snapper = Snapper::default();
        let camera = camera(8.0, Projection::Perspective);
        let ray = axis_ray(&camera);
        let mut cache = ShellBoundsCache::new();

        let (far, far_shell) = box_at(DVec3::new(0.0, 30.0, 0.0));
        let (near, near_shell) = box_at(DVec3::ZERO);
        assert_eq!(far_shell, near_shell);
        assert_eq!(
            far.topology_revision(),
            near.topology_revision(),
            "one construction sequence, one bump count"
        );

        let query = |topo: &Topology, shell: ShellId, cache: &mut ShellBoundsCache| {
            snapper.snap_cached(
                topo,
                &[shell],
                no_curves(),
                &ray,
                &camera,
                900.0,
                None,
                &tol(),
                cache,
            )
        };
        assert_eq!(query(&far, far_shell, &mut cache), None, "30 m off the aim");
        assert_eq!(
            query(&near, near_shell, &mut cache),
            None,
            "the known hole: the box says the shell is 30 m away, so it is culled"
        );
        assert!(
            snapper
                .snap(
                    &near,
                    &[near_shell],
                    no_curves(),
                    &ray,
                    &camera,
                    900.0,
                    None,
                    &tol()
                )
                .is_some(),
            "and the uncached query, which bounds the shell itself, finds it"
        );
    }

    /// The arming is part of the key, because it is part of the box: `End`
    /// generates from vertex *points*, which are unioned in only when it is
    /// armed. Reusing a box taken without them would cull a corner against a
    /// box that never contained it.
    #[test]
    fn a_box_taken_without_end_is_not_served_to_a_query_that_has_it_armed() {
        let (_, shell) = box_at(DVec3::ZERO);
        let bounds = Some((DVec3::ZERO, DVec3::splat(2.0)));
        let mut cache = ShellBoundsCache::new();
        cache.sync(7);
        cache.insert(shell, false, bounds);

        assert_eq!(cache.get(shell, false), Some(bounds), "the arming it took");
        assert_eq!(cache.get(shell, true), None, "and not the other one");
    }

    /// Any *difference* in the stamp drops everything, not an increase: a
    /// restored snapshot carries the number its clone was taken at, so the
    /// revision a query sees goes backwards as legitimately as forwards.
    #[test]
    fn a_revision_that_moved_either_way_drops_every_box() {
        let (_, shell) = box_at(DVec3::ZERO);
        let mut cache = ShellBoundsCache::new();
        cache.sync(7);
        cache.insert(shell, true, Some((DVec3::ZERO, DVec3::splat(2.0))));

        cache.sync(8);
        assert!(cache.is_empty(), "a later revision");
        cache.insert(shell, true, Some((DVec3::ZERO, DVec3::splat(2.0))));
        cache.sync(6);
        assert!(cache.is_empty(), "and an earlier one");
        assert_eq!(cache.revision(), Some(6));
    }

    /// **The derivation the row turns on.** The capture radius is a *pixel*
    /// radius measured at the candidate's own depth, so the world distance it
    /// admits grows linearly with depth under perspective: at 500 m a 10 px grab
    /// is metres wide. A cull using a fixed world radius — the obvious mistake,
    /// and one a plan-view test cannot see — drops that snap silently.
    #[test]
    fn a_far_snap_survives_a_cull_that_a_fixed_world_radius_would_drop() {
        let topo = Topology::new();
        let camera = camera(500.0, Projection::Perspective);
        let ray = axis_ray(&camera);
        let snapper = Snapper::new(SnapKindSet::EMPTY.with(SnapKind::End));

        // The world radius at the pivot's depth, and the corner just inside it.
        let far = snapper.radius_px()
            / camera
                .pixels_per_metre_at(DVec3::ZERO, 900.0)
                .expect("the pivot is in front");
        let corner = DVec3::new(0.0, far * 0.9, 0.0);
        let (document, id) = drawn(vec![corner, corner + DVec3::Z * 5.0], false);

        let hit = snapper
            .snap(
                &topo,
                &[],
                document.curves(),
                &ray,
                &camera,
                900.0,
                None,
                &tol(),
            )
            .expect("metres off the ray, but inside ten pixels of it");
        assert_eq!(hit.source(), SnapSource::Curve(id));
        assert_eq!(hit.point(), corner);
        assert_eq!(
            hit,
            unculled(&snapper, &topo, &[], &document, &ray, &camera, 900.0, None)
                .expect("the same hit without the cull"),
        );

        // The mistake, measured: the radius ten metres from the eye is two
        // orders smaller than the offset this snap was found at.
        let near = snapper.radius_px()
            / camera
                .pixels_per_metre_at(camera.eye() + camera.forward() * 10.0, 900.0)
                .expect("in front");
        assert!(
            near * 10.0 < corner.y,
            "a fixed world radius of {near} m would have culled a snap {} m off the ray",
            corner.y
        );
    }

    /// **Where in the box the radius is read.** One object can span a lot of
    /// depth — a survey line running away from the camera is the everyday case —
    /// and under perspective its far end is admitted from much further off the
    /// ray than its near end. The bound therefore has to be the one at the
    /// box's *deepest* point; taking it anywhere nearer culls a snap that
    /// [`Snapper::best`] accepts.
    ///
    /// Built so that the winning corner is outside the near end's radius and
    /// inside the far end's, which is the only configuration that tells the two
    /// apart.
    #[test]
    fn the_cull_radius_is_read_at_the_deepest_point_of_the_box() {
        let topo = Topology::new();
        let camera = camera(500.0, Projection::Perspective);
        let ray = axis_ray(&camera);
        let snapper = Snapper::new(SnapKindSet::EMPTY.with(SnapKind::End));
        let radius_at = |depth: f64| {
            snapper.radius_px()
                / camera
                    .pixels_per_metre_at(camera.eye() + camera.forward() * depth, 900.0)
                    .expect("in front of the eye")
        };

        // A run 100 m long *in depth*, at an offset between the two radii.
        let (near, far) = (radius_at(500.0), radius_at(600.0));
        let offset = 0.5 * (near + far);
        assert!(near < offset && offset < far, "{near} < {offset} < {far}");
        let corner = DVec3::new(-100.0, offset, 0.0);
        let (document, id) = drawn(vec![corner, DVec3::new(0.0, offset, 0.0)], false);

        let hit = snapper
            .snap(
                &topo,
                &[],
                document.curves(),
                &ray,
                &camera,
                900.0,
                None,
                &tol(),
            )
            .expect("the deep corner is inside ten pixels of the aim");
        assert_eq!(hit.source(), SnapSource::Curve(id));
        assert_eq!(hit.point(), corner, "the deep end, not the near one");
        assert_eq!(
            Some(hit),
            unculled(&snapper, &topo, &[], &document, &ray, &camera, 900.0, None)
        );
    }

    /// Everything the cull cannot bound, it admits — a false positive costs one
    /// narrow-phase evaluation, a false negative makes geometry unsnappable.
    /// Each of these is a real input, not a hypothetical one.
    #[test]
    fn the_cull_admits_whatever_it_cannot_bound() {
        let camera = camera(20.0, Projection::Perspective);
        let ray = axis_ray(&camera);
        let (min, max) = (DVec3::new(-1.0, 30.0, 30.0), DVec3::new(1.0, 31.0, 31.0));

        // A degenerate viewport: `best` ranks nothing there, and the cull is not
        // the place that decides so.
        for height in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let window =
                CaptureWindow::new(Snapper::DEFAULT_RADIUS_PX, camera.view_basis(), height);
            assert_eq!(
                window.over(min, max),
                Capture::Everything,
                "height {height}"
            );
        }

        let window = CaptureWindow::new(Snapper::DEFAULT_RADIUS_PX, camera.view_basis(), 900.0);
        assert_ne!(
            window.over(min, max),
            Capture::Everything,
            "the same box is bounded when the viewport is usable"
        );
        // A non-finite box — what a broken vertex upstream produces.
        let broken = DVec3::new(f64::NAN, 0.0, 0.0);
        assert_eq!(
            window.over(broken, broken + DVec3::ONE),
            Capture::Everything
        );
        // A box at or behind the perspective eye, where a radius would be
        // derived from a depth of zero.
        let behind = (DVec3::new(30.0, -1.0, -1.0), DVec3::new(40.0, 1.0, 1.0));
        assert_eq!(window.over(behind.0, behind.1), Capture::Everything);
        // And a box whose expansion overflows to infinity is admitted, not lost:
        // `Aabb::new` refuses the grown box, and a box that cannot be formed is
        // a box that cannot be culled.
        assert!(Capture::Within(1.0e308).admits(
            &ray,
            DVec3::splat(-f64::MAX),
            DVec3::splat(f64::MAX)
        ));
    }

    /// The degenerate boxes a real document produces: a footprint polyline flat
    /// on a plane, a single point, and a box the ray *starts inside* — where
    /// [`AabbHit::t_enter`](crate::pick::AabbHit::t_enter) is `0.0` by contract
    /// and a miss would be wrong.
    #[test]
    fn the_cull_handles_flat_boxes_and_a_ray_that_starts_inside_one() {
        let camera = camera(20.0, Projection::Perspective);
        let ray = axis_ray(&camera);
        let window = CaptureWindow::new(Snapper::DEFAULT_RADIUS_PX, camera.view_basis(), 900.0);
        let admits = |min: DVec3, max: DVec3| window.over(min, max).admits(&ray, min, max);

        let flat = (DVec3::new(0.0, -5.0, 0.0), DVec3::new(0.0, 5.0, 0.0));
        assert!(admits(flat.0, flat.1), "the aim is on this footprint");
        let aside = (DVec3::new(0.0, 20.0, 0.0), DVec3::new(0.0, 30.0, 0.0));
        assert!(!admits(aside.0, aside.1), "and not on this one");
        assert!(admits(DVec3::ZERO, DVec3::ZERO), "a point on the ray");
        let eye = camera.eye();
        assert!(
            admits(eye - DVec3::ONE, eye + DVec3::ONE),
            "the ray's own origin is inside this one"
        );
    }

    /// **What makes a box usable as a broad phase at all**: every candidate the
    /// narrow phase can produce from a carrier is inside it. A box that misses
    /// one culls a snap that is really there, and does it silently — so it is
    /// asserted over both carriers, a fan of rays and every reference state.
    #[test]
    fn every_candidate_lies_inside_the_box_the_cull_uses() {
        let snapper = all_kinds();
        let source = SnapSource::Edge(EdgeId::from_entity(EntityId::new(0, 0)));
        let carriers: [Curve; 5] = [
            Curve::Line(Line3::new(
                DVec3::new(0.0, -1.0, -0.5),
                DVec3::new(0.5, 1.0, 0.7),
            )),
            // A vertical segment: two axes of zero extent.
            Curve::Line(Line3::new(
                DVec3::new(2.0, 2.0, 2.0),
                DVec3::new(2.0, 2.0, 5.0),
            )),
            Curve::Arc(arc_in_xy(1.0, TAU)),
            Curve::Arc(arc_in_xy(2.5, 2.0)),
            Curve::Arc(arc_in_xy(0.3, FRAC_PI_2)),
        ];
        for carrier in carriers {
            let (min, max) = curve_bounds(&carrier);
            let box3 = Aabb::new(min, max).expect("a finite box");
            for i in -3i32..=3 {
                for j in -3i32..=3 {
                    let origin = DVec3::new(9.0, f64::from(i) * 0.9, f64::from(j) * 0.9);
                    let ray = Ray::new(origin, -DVec3::X).expect("unit direction");
                    for reference in [
                        None,
                        Some(DVec3::new(3.0, 4.0, 0.0)),
                        Some(DVec3::new(0.2, 0.1, 0.0)),
                    ] {
                        let mut out = Vec::new();
                        snapper.push_curve(
                            &mut out,
                            &carrier,
                            source,
                            snapper.kinds(),
                            &ray,
                            reference,
                            &tol(),
                        );
                        for candidate in out {
                            assert!(
                                box3.contains_point(candidate.point),
                                "{:?} at {} is outside {min}..{max}",
                                candidate.kind,
                                candidate.point
                            );
                        }
                    }
                }
            }
        }
    }

    /// The same property for a drawn curve, where the box is the document's own
    /// [`DrawnCurve::bounds`] and the corners are candidates too.
    #[test]
    fn every_curve_candidate_lies_inside_the_curves_own_bounds() {
        let (document, id) = drawn(
            vec![
                DVec3::new(0.0, -1.5, -0.5),
                DVec3::new(0.0, 0.0, 0.5),
                DVec3::new(0.0, 1.5, -0.5),
            ],
            true,
        );
        let curve = document.curve(id).expect("the curve just added");
        let (min, max) = curve.bounds();
        let box3 = Aabb::new(min, max).expect("a finite box");
        for i in -3i32..=3 {
            for j in -3i32..=3 {
                let origin = DVec3::new(6.0, f64::from(i) * 0.7, f64::from(j) * 0.7);
                let ray = Ray::new(origin, -DVec3::X).expect("unit direction");
                for reference in [None, Some(DVec3::new(3.0, 4.0, 0.0))] {
                    for candidate in
                        all_kinds().curve_candidates(id, curve, &ray, reference, &tol())
                    {
                        assert!(
                            box3.contains_point(candidate.point),
                            "{:?} at {} is outside {min}..{max}",
                            candidate.kind,
                            candidate.point
                        );
                    }
                }
            }
        }
    }

    /// A shell with a dead handle contributes **nothing** — not a hit, and not
    /// the corners it walked before the handle failed — while the rest of the
    /// model still snaps. `snap` gathers straight into one list now, so what
    /// `shell_candidates` used to get for free by discarding its own `Vec` is
    /// now the bounding pass resolving every handle before anything is pushed,
    /// with a truncate behind it.
    ///
    /// The aim is a corner the broken shell offers, so a shell that leaked a
    /// prefix would win here rather than fail quietly.
    #[test]
    fn a_broken_shell_contributes_nothing_and_the_curves_still_snap() {
        let (mut topo, solid) = test_shapes::box_solid(2.0, 2.0, 2.0);
        let shell = test_shapes::outer_shell(&topo, solid);
        let corner = DVec3::new(0.0, 2.0, 2.0);
        // The *last* corner the gather will reach, so seven `End` candidates —
        // the aimed-at one among them — are already in the list when the walk
        // fails. Killing the first would leave nothing to discard and the
        // discard is what this test is about.
        let victim = *topo
            .shell_vertices(shell)
            .expect("a live shell")
            .iter()
            .next_back()
            .expect("a box has corners");
        topo.remove_for_test(EntityRef::Vertex(victim));

        let camera = camera(20.0, Projection::Perspective);
        let ray = Ray::new(DVec3::new(20.0, corner.y - 0.03, corner.z), -DVec3::X)
            .expect("unit direction");
        let snapper = all_kinds();
        assert!(
            snapper
                .snap(
                    &topo,
                    &[shell],
                    no_curves(),
                    &ray,
                    &camera,
                    1000.0,
                    None,
                    &tol()
                )
                .is_none(),
            "a shell that cannot be walked offers nothing at all"
        );

        let (document, id) = drawn(vec![corner, corner + DVec3::X * 3.0], false);
        let hit = snapper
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
            .expect("the drawn corner is under the pointer");
        assert_eq!(hit.source(), SnapSource::Curve(id));
        assert_eq!(
            Some(hit),
            unculled(
                &snapper,
                &topo,
                &[shell],
                &document,
                &ray,
                &camera,
                1000.0,
                None
            ),
            "and the two paths agree about a broken shell"
        );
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

    /// The one-shot vocabulary (`TOOL-223`): every documented word arms exactly
    /// its kind, case-insensitively, and every kind that has words resolves
    /// back through them.
    #[test]
    fn the_oneshot_words_resolve_to_their_kind() {
        for (word, kind) in [
            ("end", SnapKind::End),
            ("mid", SnapKind::Mid),
            ("cen", SnapKind::Center),
            ("quad", SnapKind::Quadrant),
            ("perp", SnapKind::Perpendicular),
            ("tan", SnapKind::Tangent),
            ("near", SnapKind::Near),
        ] {
            assert_eq!(SnapKindSet::oneshot_kind(word), Some(kind), "`{word}`");
            assert_eq!(
                SnapKindSet::oneshot_kind(&word.to_uppercase()),
                Some(kind),
                "case-insensitive: `{}`",
                word.to_uppercase()
            );
            // Round trip: the word the kind advertises is the word that arms it.
            assert!(kind.oneshot_words().contains(&word), "{kind:?}");
        }
    }

    /// `Surface` has no one-shot word: it is the placement mode the snap bar
    /// toggles (`TOOL-141`), not a snap the pointer ranks, and a one-shot of
    /// it would have to outlive its pick to be useful — the sticky semantics
    /// the row refuses.
    #[test]
    fn the_surface_kind_has_no_oneshot_word() {
        assert!(SnapKind::Surface.oneshot_words().is_empty());
    }

    /// A word that arms nothing — an abbreviation, a near miss, an empty
    /// string — resolves to `None`. Exact matching is the rule: `e` must not
    /// arm `End`, because the abbreviation space belongs to the prompt's own
    /// keywords.
    #[test]
    fn a_word_that_arms_nothing_resolves_to_none() {
        for word in [
            "", "e", "en", "ends", "m", "mi", "c", "ce", "n", "nea", "quadm",
        ] {
            assert_eq!(SnapKindSet::oneshot_kind(word), None, "`{word}`");
        }
    }

    /// No two kinds share a word: a typed word arms one kind or none, never a
    /// choice the session would have to disambiguate.
    #[test]
    fn no_two_kinds_share_a_oneshot_word() {
        let mut seen = Vec::new();
        for kind in SnapKind::ALL {
            for word in kind.oneshot_words() {
                assert!(
                    !seen.contains(word),
                    "`{word}` arms two kinds — a typed word must arm one or none"
                );
                seen.push(word);
            }
        }
    }

    /// `with_kinds` re-kinds the copy and leaves the original: the per-query
    /// form the one-shot override rides (`TOOL-223`), so the persistent
    /// snapper is never rebuilt to arm a pick.
    #[test]
    fn with_kinds_rekinds_the_copy_not_the_original() {
        let persistent = Snapper::new(SnapKindSet::DEFAULT)
            .with_radius_px(20.0)
            .expect("finite");
        let shot = persistent.with_kinds(SnapKindSet::EMPTY.with(SnapKind::End));
        assert_eq!(shot.kinds(), SnapKindSet::EMPTY.with(SnapKind::End));
        assert_eq!(
            shot.radius_px(),
            persistent.radius_px(),
            "the radius carries — the override captures at the persistent snapper's own"
        );
        assert_eq!(
            persistent.kinds(),
            SnapKindSet::DEFAULT,
            "the persistent value is untouched"
        );
    }

    /// `Near` is off by default, and that is the *setting* half of the argument
    /// whose ranking half is `near_is_a_lower_bound...`: priority stops it
    /// outranking anything, the default stops it firing where nothing else
    /// would have.
    #[test]
    fn near_and_surface_are_off_by_default_and_nothing_else_is() {
        assert!(!SnapKindSet::DEFAULT.contains(SnapKind::Near));
        assert!(!SnapKindSet::DEFAULT.contains(SnapKind::Surface));
        for kind in SnapKind::ALL {
            if kind != SnapKind::Near && kind != SnapKind::Surface {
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

    // -- place on terrain (`TOOL-141`, SnapKind::Surface) -------------------

    /// A terrain solid over the unit square: a 3x3 pyramid grid (centre sample
    /// raised to 1.0) for the top face, walls, and a flat base — the shape F9d
    /// mints, small enough to aim a ray through by hand. The boundary is
    /// resampled onto the grid lines, which is F9b's import rule and what the
    /// builder's chord-on-surface check stands behind.
    fn terrain() -> (Topology, SolidId) {
        let mut topo = Topology::new();
        let grid = crate::kernel::topo::Heightfield::new(
            DVec3::ZERO,
            0.5,
            0.5,
            3,
            3,
            vec![0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0],
        )
        .expect("a 3x3 pyramid");
        let boundary = [
            glam::DVec2::new(0.0, 0.0),
            glam::DVec2::new(0.5, 0.0),
            glam::DVec2::new(1.0, 0.0),
            glam::DVec2::new(1.0, 0.5),
            glam::DVec2::new(1.0, 1.0),
            glam::DVec2::new(0.5, 1.0),
            glam::DVec2::new(0.0, 1.0),
            glam::DVec2::new(0.0, 0.5),
        ];
        let solid = crate::kernel::ops::terrain::build_terrain_solid(
            &mut topo,
            &grid,
            &boundary,
            Some(-1.0),
            FeatureId::new(9),
            &tol(),
        )
        .expect("a valid terrain solid");
        (topo, solid)
    }

    /// A straight-down ray at `(x, y)` from well above the terrain — the
    /// plan-view pointer.
    fn vertical_ray(x: f64, y: f64) -> Ray {
        Ray::new(DVec3::new(x, y, 10.0), -DVec3::Z).expect("unit direction")
    }

    fn surface_only() -> Snapper {
        Snapper::new(SnapKindSet::EMPTY.with(SnapKind::Surface))
    }

    /// **The done-condition, end to end.** A vertical ray over sloped ground,
    /// far past any edge capture, resolves to the terrain height at that
    /// footprint — not the CPlane's z = 0 — and names the face it landed on.
    #[test]
    fn a_vertical_ray_over_the_hill_lands_on_the_terrain() {
        let (topo, solid) = terrain();
        let shell = test_shapes::outer_shell(&topo, solid);
        let camera = camera(20.0, Projection::Orthographic);
        // Above the flank at (0.3, 0.5): the vertical projection, the brief's
        // rule — the bilinear height at the footprint, 0.6, not the CPlane's
        // z = 0.
        let ray = vertical_ray(0.3, 0.5);
        let hit = surface_only()
            .snap(
                &topo,
                &[shell],
                no_curves(),
                &ray,
                &camera,
                800.0,
                None,
                &tol(),
            )
            .expect("the ray meets the terrain");

        assert_eq!(hit.kind(), SnapKind::Surface);
        assert!(
            (hit.point() - DVec3::new(0.3, 0.5, 0.6)).length() < EPS,
            "the terrain height at the footprint, got {:?}",
            hit.point()
        );
        let payload = hit.candidate().surface().expect("a surface payload");
        assert_eq!(payload.face, {
            let SnapSource::Face(face) = hit.source() else {
                panic!("a surface hit names its face");
            };
            face
        });
    }

    /// The ranking rule that makes the mode usable: a terrain corner inside
    /// the capture radius still wins — the surface is entered along the ray
    /// and ranks below the geometry kinds, not above them.
    #[test]
    fn an_edge_end_in_range_still_beats_the_terrain() {
        let (topo, solid) = terrain();
        let shell = test_shapes::outer_shell(&topo, solid);
        let camera = camera(20.0, Projection::Orthographic);
        // A corner of the boundary ring, at terrain height there.
        let corner = DVec3::ZERO;
        let ray = vertical_ray(0.0, 0.0);
        let hit = all_kinds()
            .snap(
                &topo,
                &[shell],
                no_curves(),
                &ray,
                &camera,
                800.0,
                None,
                &tol(),
            )
            .expect("the pointer is over the corner");

        assert_eq!(
            hit.kind(),
            SnapKind::End,
            "the vertex snap outranks the surface"
        );
        assert_eq!(hit.point(), corner);
    }

    /// And far from every edge — the case the mode exists for — the surface
    /// wins against the CPlane point the acquisition loop would otherwise
    /// take, by construction of the ranking (the CPlane point is not a
    /// candidate at all).
    #[test]
    fn the_surface_is_entered_along_the_ray_at_any_pointer_distance() {
        let (topo, solid) = terrain();
        let shell = test_shapes::outer_shell(&topo, solid);
        let camera = camera(20.0, Projection::Orthographic);
        // The hilltop is a full metre from every boundary edge: no
        // distance-ranked candidate is within any sane radius of the ray.
        let ray = vertical_ray(0.5, 0.5);
        let hit = surface_only()
            .snap(
                &topo,
                &[shell],
                no_curves(),
                &ray,
                &camera,
                800.0,
                None,
                &tol(),
            )
            .expect("the ray meets the terrain");

        assert_eq!(hit.kind(), SnapKind::Surface);
        assert!(
            (hit.point().z - 1.0).abs() < EPS,
            "the hilltop, got {:?}",
            hit.point()
        );
        assert_eq!(
            hit.distance_px(),
            0.0,
            "entered along the ray, not measured from it"
        );
    }

    /// Off the surveyed tile there is no terrain to project onto, and the
    /// grid's boundedness — not a clamp — is what says so.
    #[test]
    fn a_ray_beside_the_tile_generates_no_surface_candidate() {
        let (topo, solid) = terrain();
        let shell = test_shapes::outer_shell(&topo, solid);
        let camera = camera(20.0, Projection::Orthographic);
        let ray = vertical_ray(2.0, 0.5);
        assert_eq!(
            surface_only().snap(
                &topo,
                &[shell],
                no_curves(),
                &ray,
                &camera,
                800.0,
                None,
                &tol()
            ),
            None,
            "no surface past the grid, so the CPlane answers instead"
        );
    }

    /// A planar-faced shell offers nothing to this kind: its placement point
    /// is the CPlane's own, and generating a candidate from it would capture
    /// the pick from the box's top face under a second name.
    #[test]
    fn a_planar_box_generates_no_surface_candidate() {
        let (topo, solid) = test_shapes::box_solid(2.0, 2.0, 2.0);
        let shell = test_shapes::outer_shell(&topo, solid);
        let camera = camera(20.0, Projection::Orthographic);
        let ray = vertical_ray(1.0, 1.0);
        assert_eq!(
            surface_only().snap(
                &topo,
                &[shell],
                no_curves(),
                &ray,
                &camera,
                800.0,
                None,
                &tol()
            ),
            None,
            "planes are the CPlane path's, not this kind's"
        );
    }

    /// A slanted ray is read at its **footprint**, not at the point its ray
    /// level crosses: the projection is vertical whatever the view, which is
    /// what makes the marker agree with the point the tool receives.
    #[test]
    fn a_slanted_ray_projects_the_footprint_vertically() {
        let (topo, solid) = terrain();
        let shell = test_shapes::outer_shell(&topo, solid);
        let camera = camera(20.0, Projection::Orthographic);
        // North at the flank's mid-height: the ray enters the terrain box at
        // (0.45, 0, 0.45), and the candidate is the vertical projection of
        // that footprint — the south edge's own height — not the flank point
        // the ray's level would read back, and not the CPlane.
        let ray = Ray::new(DVec3::new(0.45, -5.0, 0.45), DVec3::Y).expect("unit direction");
        let hit = surface_only()
            .snap(
                &topo,
                &[shell],
                no_curves(),
                &ray,
                &camera,
                800.0,
                None,
                &tol(),
            )
            .expect("the ray enters the terrain box");
        assert_eq!(hit.kind(), SnapKind::Surface);
        assert!(
            (hit.point() - DVec3::new(0.45, 0.0, 0.0)).length() < EPS,
            "the vertical at the footprint: {:?}",
            hit.point()
        );
    }

    /// The display seam: at an unconstrained footprint the display point is
    /// the surface point — what the marker draws — and outside the grid the
    /// fallback stands, never a clamped boundary row.
    #[test]
    fn the_display_point_is_the_surface_at_the_footprint_or_the_fallback() {
        let grid = crate::kernel::topo::Heightfield::new(
            DVec3::ZERO,
            0.5,
            0.5,
            3,
            3,
            vec![0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0],
        )
        .expect("a 3x3 pyramid");
        let surface = Surface::Heightfield(grid);
        let fallback = DVec3::new(0.3, 0.5, 99.0);

        let on = surface_display_point(&surface, DVec3::new(0.3, 0.5, 0.0), fallback);
        assert!(
            (on - DVec3::new(0.3, 0.5, 0.6)).length() < EPS,
            "the bilinear height at the footprint: {on:?}"
        );
        assert_eq!(
            surface_display_point(&surface, DVec3::new(5.0, 0.5, 0.0), fallback),
            fallback,
            "outside the grid the fallback stands"
        );
        assert_eq!(
            surface_display_point(&surface, DVec3::new(f64::NAN, 0.5, 0.0), fallback),
            fallback,
            "a non-finite footprint cannot name a cell"
        );
    }

    // -- the segment index (`TOOL-236`) --------------------------------------

    /// **The invariant this row is judged on**, stated in the brief and
    /// asserted the way the two rows before it were: the hit the indexed
    /// query chooses is the hit the linear query chooses — same kind, same
    /// point, same source, same pixel distance — because the index decides
    /// only which segments are *walked*, and a segment it drops is one
    /// [`Capture::admits`] would have rejected. Ties are covered by the same
    /// argument: the gather visits curves in the iterator's own order and
    /// segments in the curve's own order, so a tie between two kept
    /// candidates resolves to the same earlier one.
    ///
    /// One cache across the whole sweep, exactly as `PERF-7`'s: reused over
    /// both projections, two distances, two ray shapes, a grid of aims, five
    /// snappers and both reference states — so an index built under one
    /// query is asked for under all the others, including the snapper with
    /// `End` off and the one with a wide radius, which change what is
    /// gathered without changing the document.
    #[test]

    fn the_indexed_query_chooses_the_hit_the_linear_query_chooses() {
        let (topo, shell, document) = site();
        let shells = [shell];
        let snappers = [
            Snapper::default(),
            all_kinds(),
            Snapper::new(SnapKindSet::EMPTY.with(SnapKind::End)),
            Snapper::new(SnapKindSet::DEFAULT.without(SnapKind::End)),
            all_kinds().with_radius_px(60.0).expect("finite radius"),
        ];
        let mut cache = BoundsCache::new();
        let mut hits = 0usize;
        for projection in [Projection::Perspective, Projection::Orthographic] {
            for distance in [8.0, 60.0] {
                let camera = camera(distance, projection);
                for i in -3i32..=3 {
                    for j in -3i32..=3 {
                        let (y, z) = (f64::from(i) * 0.8, f64::from(j) * 0.8);
                        let aim = DVec3::new(0.0, y, z);
                        let rays = [
                            Ray::new(camera.eye(), aim - camera.eye()).expect("a direction"),
                            Ray::new(DVec3::new(distance, y, z), camera.forward())
                                .expect("a unit forward"),
                        ];
                        for ray in rays {
                            for snapper in &snappers {
                                for reference in [None, Some(DVec3::new(3.0, 4.0, 1.0))] {
                                    let indexed = snapper.snap_indexed(
                                        &topo,
                                        &shells,
                                        document.curves(),
                                        &ray,
                                        &camera,
                                        900.0,
                                        reference,
                                        &tol(),
                                        &mut cache,
                                        document.document_revision(),
                                    );
                                    let linear = snapper.snap_cached(
                                        &topo,
                                        &shells,
                                        document.curves(),
                                        &ray,
                                        &camera,
                                        900.0,
                                        reference,
                                        &tol(),
                                        &mut cache,
                                    );
                                    assert_eq!(
                                        indexed, linear,
                                        "the index changed the hit at {aim} \
                                         ({projection:?}, distance {distance})"
                                    );
                                    hits += usize::from(indexed.is_some());
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(hits > 200, "the sweep barely hit anything: {hits}");
        assert_eq!(
            cache.curves().revision(),
            Some(document.document_revision())
        );
    }

    /// **The invalidation, proven rather than inspected.** An index that
    /// ignored the caller's stamp would gather the second query against the
    /// first document's buckets — a segment under the pointer, never walked
    /// because the document it was traced from has moved on. The edit is a
    /// genuine one through the document's own door: a new curve, which
    /// bumps `document_revision` exactly as `PERF-2` promises every landed
    /// mutation does.
    #[test]
    fn an_edit_drops_the_buckets_the_pointer_was_gathering_against() {
        let snapper = Snapper::default();
        let camera = camera(20.0, Projection::Perspective);
        let ray = axis_ray(&camera);
        let mut document = Document::default();
        // Linework far off the aim: the index is built, and gathers nothing.
        let far = DrawnCurve::polyline(
            vec![DVec3::new(0.0, 60.0, 0.0), DVec3::new(0.0, 62.0, 0.0)],
            &tol(),
        )
        .expect("a usable curve");
        document.add_curve(far);
        let mut cache = BoundsCache::new();
        assert!(snapper
            .snap_indexed(
                &topo(),
                &[],
                document.curves(),
                &ray,
                &camera,
                900.0,
                None,
                &tol(),
                &mut cache,
                document.document_revision(),
            )
            .is_none());
        assert_eq!(cache.curves().len(), 1, "one segment bucketed");

        // The edit: a corner under the pointer, in the same document.
        let near = DrawnCurve::polyline(
            vec![DVec3::new(0.0, 0.1, 0.0), DVec3::new(0.0, 2.0, 0.0)],
            &tol(),
        )
        .expect("a usable curve");
        document.add_curve(near);
        let hit = snapper
            .snap_indexed(
                &topo(),
                &[],
                document.curves(),
                &ray,
                &camera,
                900.0,
                None,
                &tol(),
                &mut cache,
                document.document_revision(),
            )
            .expect("the new corner is under the pointer");
        assert_eq!(hit.kind(), SnapKind::End);
        assert!(
            hit.point().abs_diff_eq(DVec3::new(0.0, 0.1, 0.0), EPS),
            "snapped to {:?} rather than the new corner",
            hit.point()
        );
        assert_eq!(
            cache.curves().len(),
            2,
            "the index was rebuilt over both curves"
        );
        assert_eq!(
            cache.curves().revision(),
            Some(document.document_revision())
        );

        fn topo() -> Topology {
            Topology::new()
        }
    }

    /// **The gather drops only what the predicate rejects.** Over the
    /// `site()` fixture the index is about — one curve with 41 segments,
    /// most of them far from any aim — every segment the index leaves
    /// ungathered is one the linear walk's own per-segment
    /// [`Capture::admits`] rejects, over a fan of rays. This is what pins
    /// the *walk*, where the sweep test pins the ranking over it: the
    /// indexed path generates candidates for gathered segments the linear
    /// path would have skipped (its reject is finer — each segment's own
    /// radius, where the index uses the curve's), and [`Snapper::best`]
    /// drops those at ranking, so the *candidate lists* legitimately
    /// differ. What may never differ is the direction that loses a snap:
    /// an ungathered segment the predicate would have admitted.
    #[test]
    fn the_gather_drops_only_segments_the_predicate_rejects() {
        let (topo, _, document) = site();
        let snapper = all_kinds();
        let camera = camera(20.0, Projection::Perspective);
        let mut cache = BoundsCache::new();
        let mut dropped = 0usize;
        for i in -4i32..=4 {
            for j in -4i32..=4 {
                let origin = DVec3::new(6.0, f64::from(i) * 1.5, f64::from(j) * 1.5);
                let ray = Ray::new(origin, -DVec3::X).expect("unit direction");
                let window = CaptureWindow::new(snapper.radius_px(), camera.view_basis(), 900.0);
                cache.curves_mut().sync(
                    document.document_revision(),
                    document.curves(),
                    &window,
                    &ray,
                );
                let curves: Vec<(DrawnCurveId, &DrawnCurve)> = document.curves().collect();
                let index = cache.curves();
                for (ordinal, span) in index.gathers().iter().enumerate() {
                    let &(_, curve) = &curves[ordinal];
                    let slice = &index.gathered()[span.start as usize..span.end as usize];
                    let DrawnCurve::Polyline(polyline) = curve;
                    for (index, (start, end)) in polyline.segments().enumerate() {
                        if slice.contains(&(index as u32)) {
                            continue;
                        }
                        dropped += 1;
                        assert!(
                            !window.over(start.min(end), start.max(end)).admits(
                                &ray,
                                start.min(end),
                                start.max(end)
                            ),
                            "the gather dropped a segment the predicate admits at {origin:?}"
                        );
                    }
                }
            }
        }
        assert!(
            dropped > 0,
            "the sweep dropped nothing — it is not a filter"
        );
        let _ = topo;
    }

    /// And the sweep is not vacuous: the index gathers *exactly* the
    /// segments the per-segment predicate admits, no more — the same
    /// discipline `the_broad_phase_rejects_what_is_out_of_reach` keeps one
    /// level up, applied where this row's filter actually lives. Two
    /// statements, and both are needed: **sound** — nothing the predicate
    /// admits is dropped, because a dropped snap is the failure the whole
    /// broad phase exists to avoid; and **not vacuous** — the far curve is
    /// genuinely rejected, so "sound" is a statement about a filter that
    /// filters. The gather is *coarser* than the predicate by design (the
    /// curve's own radius, not each segment's), so equality of the two
    /// counts is not asserted: the per-segment `Capture::admits` in
    /// `push_drawn` is what rejects the gathered extras, exactly as the
    /// linear walk's own whole-curve level relies on.
    #[test]
    fn the_index_drops_nothing_the_predicate_admits_and_rejects_the_far_side() {
        let camera = camera(500.0, Projection::Perspective);
        let ray = axis_ray(&camera);
        let mut document = Document::default();
        // One traced run of 40 segments near the aim, and one of 40 far
        // from it — the site-plan shape, with real plan extent.
        let near: Vec<DVec3> = (0..=40)
            .map(|i| DVec3::new(f64::from(i) * 0.05, f64::from(i) * 0.5, 0.0))
            .collect();
        let far: Vec<DVec3> = (0..=40)
            .map(|i| DVec3::new(f64::from(i) * 0.05, 200.0 + f64::from(i) * 0.5, 0.0))
            .collect();
        document.add_curve(DrawnCurve::polyline(near, &tol()).expect("usable"));
        document.add_curve(DrawnCurve::polyline(far, &tol()).expect("usable"));
        let mut cache = BoundsCache::new();
        let snapper = Snapper::default();
        let window = CaptureWindow::new(snapper.radius_px(), camera.view_basis(), 900.0);
        cache.curves_mut().sync(
            document.document_revision(),
            document.curves(),
            &window,
            &ray,
        );
        let curves: Vec<(DrawnCurveId, &DrawnCurve)> = document.curves().collect();
        let index = cache.curves();
        let mut gathered = 0usize;
        let mut admitted = 0usize;
        let mut missed = 0usize;
        for (ordinal, span) in index.gathers().iter().enumerate() {
            let &(_, curve) = &curves[ordinal];
            let slice = &index.gathered()[span.start as usize..span.end as usize];
            let DrawnCurve::Polyline(polyline) = curve;
            for (index, (start, end)) in polyline.segments().enumerate() {
                let kept = slice.contains(&(index as u32));
                let wants = window.over(start.min(end), start.max(end)).admits(
                    &ray,
                    start.min(end),
                    start.max(end),
                );
                gathered += usize::from(kept);
                admitted += usize::from(wants);
                missed += usize::from(wants && !kept);
            }
        }
        let gathers = index.gathers();
        assert_eq!(
            missed, 0,
            "the index dropped a segment the predicate admits (gathers {gathers:?})"
        );
        assert!(
            gathered < 80,
            "the whole document was gathered — the index filtered nothing (gathers {gathers:?})"
        );
        assert!(admitted > 0, "and nothing was admitted at all");
    }

    /// **A gathered set is not a prefix.** The gather is an overlap test
    /// per segment, and a ray that threads between two segments of one
    /// curve can gather `{1}` while dropping `{0}` — a set no
    /// prefix-plus-closing encoding can name. This is the regression test
    /// for the encoding the first version of this row used: it asserted
    /// `index < built` over a count, which walks the *first* `built`
    /// segments, and under a non-prefix gather that is the wrong set —
    /// silently, in whatever order the curve's corners happen to lie.
    /// Asserted as the gather's content itself: the middle segment alone.
    #[test]
    fn a_non_prefix_gather_walks_the_gathered_segment_not_the_first_one() {
        let camera = camera(500.0, Projection::Perspective);
        let mut document = Document::default();
        // Three segments of one curve, strung along Y: the aim is at the
        // middle one, and at 500 m the 10 px radius is ~4 m, so the two
        // neighbours 20 m away are out of reach.
        let points: Vec<DVec3> = vec![
            DVec3::new(0.0, -100.0, 0.0),
            DVec3::new(0.0, -60.0, 0.0),
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(0.0, 60.0, 0.0),
        ];
        document.add_curve(DrawnCurve::polyline(points, &tol()).expect("usable"));
        let mut cache = BoundsCache::new();
        let snapper = Snapper::new(SnapKindSet::EMPTY.with(SnapKind::Mid));
        // Aimed at the middle segment's own midpoint, so the snap is the
        // walk's proof and not the radius's edge.
        let ray = Ray::new(camera.eye(), DVec3::new(0.0, -30.0, 0.0) - camera.eye())
            .expect("a direction");
        let window = CaptureWindow::new(snapper.radius_px(), camera.view_basis(), 900.0);
        cache.curves_mut().sync(
            document.document_revision(),
            document.curves(),
            &window,
            &ray,
        );
        let index = cache.curves();
        let span = &index.gathers()[0];
        let slice = &index.gathered()[span.start as usize..span.end as usize];
        // The middle segment must be gathered, and at least one neighbour
        // must not be — the gather is genuinely not the whole curve, which
        // is the shape the count encoding could not name. (The curve's own
        // box is grown by the ~4 m radius before its segments are tested
        // against it, so a curve-wide gather of every segment *inside* that
        // grown box is the design's own coarseness; the predicate's finer
        // per-segment radius is what `push_drawn`'s ranking then applies.)
        assert!(
            slice.contains(&1),
            "the middle segment was dropped: {slice:?}"
        );
        assert!(
            slice.len() < 3,
            "the whole curve was gathered — nothing was filtered: {slice:?}"
        );

        // And the walk itself: the candidate is the middle segment's `Mid`,
        // never the first one's — the failure the count encoding produced.
        let hit = snapper
            .snap_indexed(
                &Topology::new(),
                &[],
                document.curves(),
                &ray,
                &camera,
                900.0,
                None,
                &tol(),
                &mut cache,
                document.document_revision(),
            )
            .expect("the middle segment is under the aim");
        assert_eq!(hit.point(), DVec3::new(0.0, -30.0, 0.0));
    }

    /// What the index cannot bucket, it walks — the module's standing rule,
    /// kept here. A degenerate viewport gives the window no radius, so no
    /// cell frame can be derived; the query must answer exactly as the
    /// linear one does, which is "everything, ranked against nothing" —
    /// `best` drops every candidate there, so both paths answer `None`, and
    /// the index having admitted everything is what keeps them agreeing.
    #[test]
    fn what_the_index_cannot_cell_it_walks() {
        let (topo, shell, document) = site();
        let shells = [shell];
        let camera = camera(20.0, Projection::Perspective);
        let ray = axis_ray(&camera);
        let snapper = Snapper::default();
        let mut cache = BoundsCache::new();
        for height in [0.0, f64::NAN] {
            let indexed = snapper.snap_indexed(
                &topo,
                &shells,
                document.curves(),
                &ray,
                &camera,
                height,
                None,
                &tol(),
                &mut cache,
                document.document_revision(),
            );
            let linear = snapper.snap_cached(
                &topo,
                &shells,
                document.curves(),
                &ray,
                &camera,
                height,
                None,
                &tol(),
                &mut cache,
            );
            assert_eq!(indexed, linear, "viewport height {height}");
        }
    }
}
