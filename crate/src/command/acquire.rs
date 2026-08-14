//! The acquisition loop: a pointer ray becomes the world point a tool receives.
//!
//! Task `3.4`. This is the step `3.0` (snaps) and `3.1` (constraints) were both
//! built for and neither could call: `snap.rs` ranks candidates but is never
//! told what to do with the winner, and `constraint.rs` pulls a raw point onto
//! an axis but is never handed one.
//!
//! # Why this is a pure module and not four lines in `wasm_api/pointer.rs`
//!
//! The obvious home is the boundary module that owns the pointer events. It is
//! the wrong one: every module under `wasm_api/` is
//! `#[cfg(target_arch = "wasm32")]`, and **D40** says a gated module may hold no
//! `#[cfg(test)]` — no runner compiles one, so such a test silently does not
//! exist. The precedence rule below is a decision that can be got wrong in a way
//! no compiler sees, so it lives where `cargo test` reaches it.
//! `wasm_api/pointer.rs` keeps only what genuinely names the DOM: reading the
//! pointer event and handing the result to the overlay.
//!
//! # Rhino's precedence: an object snap is final
//!
//! ```text
//! pointer ray ──▶ Snapper::snap ──hit──▶ the snapped point, unmodified
//!                      │
//!                    miss
//!                      ▼
//!              ray ∩ CPlane ──▶ Constraints::apply ──▶ the constrained point
//! ```
//!
//! **A snapped point is not then pulled onto an Ortho axis, and not flattened by
//! Planar either.** That is Rhino's behaviour and it is the only self-consistent
//! one: the whole value of snapping to an endpoint is landing *exactly* on it, so
//! a constraint that moved the result afterwards would produce a point that is
//! neither on the geometry nor on the axis, and the user would have no way to ask
//! for the thing they clicked. The constraints apply to the free pointer, which
//! is the case where the user has expressed no other intent.
//!
//! The converse matters too and is why the snap runs *first* rather than being
//! skipped when a constraint is on: with Ortho armed, an endpoint off the axis is
//! still reachable, exactly as in Rhino, because the snap outranks it.
//!
//! **What may be snapped to is the whole drawn document** (`3.12`): the solids
//! the caller names *and* the curves it holds, gathered into one list and ranked
//! once by `snap.rs`. That is what makes the oldest workflow in CAD — draw the
//! setting-out grid, then build to it — possible at all, and it changes nothing
//! above: a hit is a hit whatever produced it, and the precedence below is
//! stated in terms of "a snap", never in terms of what was snapped to.
//!
//! # What the band says, and what it is worth typing along
//!
//! The same delta — base point to acquired point — answers two questions the
//! boundary used to answer for itself, and both live here for **D40**'s reason:
//! [`Readout`] is what the status bar states about the point in flight (`1.9`),
//! and [`aim_direction`] is the direction a typed bare number walks along
//! (`1.10`). Neither names the GPU or the DOM, both are decisions a compiler
//! cannot check — an angle convention, a below-tolerance refusal, a unit
//! conversion — so they are tested by `cargo test` rather than by inspection.
//!
//! # D12 room
//!
//! [`Acquired`] carries the [`SnapHit`] rather than only the point, so a caller
//! can draw the marker, name the kind in a tooltip, or later record *what* was
//! snapped to as a constraint on the geometry — none of which is reachable from a
//! bare `DVec3`. SmartTrack (the Phase 3 stretch) arrives as a second source of
//! `reference`, which is already a parameter here and not a field.

use std::cell::{Cell, RefCell};

use glam::{DVec2, DVec3};

use crate::camera::{OrbitCamera, Ray};
use crate::command::constraint::Constraints;
use crate::command::history::Snapshot;
use crate::command::parser::Frame;
use crate::cplane::CPlane;
use crate::kernel::geom::ray::ray_plane;
use crate::kernel::tol::{unit, Tolerance};
use crate::kernel::topo::SolidId;
use crate::model::unit::Unit;
use crate::snap::{ShellBoundsCache, SnapHit, SnapKind, SnapKindSet, Snapper};

/// What the view contributes to one acquisition: the ray under the pointer, the
/// camera it was cast from, and the viewport height the pixel radius is measured
/// against.
///
/// Grouped because all three come from the same place and change together — and
/// because [`Snapper::best`] already takes the last two as a pair. The
/// alternative is a ten-argument function, which is both unreadable and over
/// clippy's limit.
///
/// **Pixels here are device pixels**, the unit
/// [`Snapper::radius_px`] is documented in and the unit the renderer is resized
/// in. A caller working in CSS pixels multiplies by the device pixel ratio
/// before it gets here.
#[derive(Clone, Copy, Debug)]
pub struct PointerView<'a> {
    /// The ray from the eye through the pointer.
    pub ray: &'a Ray,
    /// The camera that cast it. Read only for its pixel scale.
    pub camera: &'a OrbitCamera,
    /// Viewport height in device pixels.
    pub viewport_height_px: f64,
}

/// One acquired point, and how it was made.
///
/// The `snap` is what tells a rubber-band preview whether to draw a marker, and
/// what a later feature would read to record the snapped entity. `None` means
/// the point came from the CPlane, constrained or not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Acquired {
    point: DVec3,
    snap: Option<SnapHit>,
}

impl Acquired {
    /// The point, in world (model) coordinates — f64, with no render origin
    /// applied. Invariant 3's offset is a GPU-boundary concern and is subtracted
    /// by whoever uploads this, not here.
    pub const fn point(&self) -> DVec3 {
        self.point
    }

    /// The snap this point came from, if it came from one.
    pub const fn snap(&self) -> Option<SnapHit> {
        self.snap
    }

    /// Did an object snap produce this point?
    pub const fn is_snapped(&self) -> bool {
        self.snap.is_some()
    }
}

/// The pointer settings the status bar drives: which snaps are armed, which
/// drawing constraints are on, and how the screen's pixel density scales the
/// capture radius.
///
/// Settings, not per-query inputs — the same split [`Snapper`] already makes.
/// These change when the user clicks a toggle or drags the window to another
/// display; everything in [`PointerView`] changes on every pointer move.
///
/// Held here rather than on `Session` because `Session` deliberately holds no
/// constraint state (**D38**, and `3.1` says so in as many words), and
/// `session.rs` belongs to another row.
///
/// # The capture radius is a screen-px setting in a device-px query space (`3.9`)
///
/// The pointer, the viewport height and every distance [`Snapper::best`] ranks
/// are in **device** pixels, while the ~10 px feel Rhino tunes a snap radius
/// against is in **screen** (CSS) pixels — on a 2x display the same physical
/// distance is twice as many device pixels. So the stored radius is screen px
/// ([`Acquire::snap_radius_screen_px`], one value with a default so a future
/// settings row changes a source and not call sites — D12), and the [`Snapper`]
/// is always rebuilt carrying `screen radius * device pixel ratio`, which is
/// the device-px radius the query space needs. At ratio 1.0 the two units
/// coincide and nothing changes, which is why the defect survived on 1x
/// displays.
///
/// # One thing here is not a setting: the snap bounds cache (`PERF-7`)
///
/// [`ShellBoundsCache`] is a memo, not state — the broad-phase box of each shell
/// at one [`Topology`](crate::kernel::topo::Topology) revision, which
/// [`Snapper::snap_cached`] would otherwise re-derive by walking every shell on
/// every pointer move. It lives here because **this is the one value on the snap
/// path that lives as long as the session**: a `Snapper` is copied out per query
/// and a `Topology` is the kernel's own model, so neither can hold a reader's
/// cache with a lifetime (`TOOL-91`, `PERF-3`, `PERF-6` each recorded that in
/// turn).
///
/// Two consequences, both deliberate:
///
/// - **It sits behind a [`RefCell`], so [`Acquire::point`] and [`Acquire::snap`]
///   keep taking `&self`.** Acquiring a point is a read of the settings, and the
///   boundary calls it that way from a shared borrow of the app; making the
///   whole query `&mut` to memoise a box would spread this row into files it
///   does not own. The borrow is taken and dropped inside one call, never held
///   across one, so it cannot alias.
/// - **It is excluded from [`PartialEq`] and reset by [`Clone`].** Two
///   `Acquire`s are equal when they are armed the same way; what either has
///   happened to bound is provenance, and comparing it would make "the same
///   settings" depend on where the pointer had been. `Topology`'s own
///   `PartialEq` makes the same call about its revision, for the same reason.
#[derive(Debug)]
pub struct Acquire {
    /// The persistent snapper — what the snap bar toggles. **Never carries a
    /// one-shot override**: [`Acquire::snap`] applies the override to a
    /// per-query copy, so an armed one-shot cannot leak into the persistent
    /// value however the query ends.
    snapper: Snapper,
    constraints: Constraints,
    /// The capture radius, in screen (CSS) pixels. The one stored value the
    /// scaled [`Snapper`] radius is derived from.
    radius_screen_px: f64,
    /// Device pixels per screen pixel, as last told to
    /// [`Acquire::set_device_pixel_ratio`]. 1.0 until the boundary reports one.
    device_pixel_ratio: f64,
    /// The one-shot override (`TOOL-223`): the kinds armed for the **next snap
    /// query only**, in place of the persistent set. Empty in the steady state.
    ///
    /// Held here rather than on the `Snapper` for the same reason the persistent
    /// kinds are a rebuild input: the `Snapper` is copied out per query and
    /// answers "what is armed right now", while the override is *pending* state
    /// that must survive between the keystroke that arms it and the pointer
    /// move that spends it. It rides the same rebuild as the persistent kinds
    /// so the scaled radius survives an arm exactly as it survives a toggle.
    ///
    /// Behind a [`Cell`] so [`Acquire::point`] and [`Acquire::snap`] keep taking
    /// `&self`: spending the override is a one-bit mutation, exactly the shape
    /// `Cell` exists for, and making the whole query `&mut` to clear it would
    /// spread this row into the boundary's `acquire_at` signature and every
    /// test's `let acquire` — files this row does not own.
    oneshot: Cell<SnapKindSet>,
    /// The memo, not a setting — see the type docs above. Dropped and refilled
    /// by the topology's own revision stamp, so nothing here has to remember to
    /// invalidate it.
    bounds: RefCell<ShellBoundsCache>,
}

impl Default for Acquire {
    fn default() -> Self {
        Self {
            snapper: Snapper::default(),
            constraints: Constraints::default(),
            radius_screen_px: Snapper::DEFAULT_RADIUS_PX,
            device_pixel_ratio: 1.0,
            oneshot: Cell::new(SnapKindSet::EMPTY),
            bounds: RefCell::new(ShellBoundsCache::new()),
        }
    }
}

/// The settings, and only the settings: see the type docs on why the memo is not
/// part of the value. The one-shot override **is** a setting — two `Acquire`s
/// armed for a different next pick are not armed the same way.
impl PartialEq for Acquire {
    fn eq(&self, other: &Self) -> bool {
        self.snapper == other.snapper
            && self.constraints == other.constraints
            && self.radius_screen_px == other.radius_screen_px
            && self.device_pixel_ratio == other.device_pixel_ratio
            && self.oneshot == other.oneshot
    }
}

/// A clone is the same settings with an **empty** memo and **no pending
/// one-shot**.
///
/// Hand-written for that: a copied `Acquire` is about to be used against some
/// other caller's topology, and carrying boxes derived from this one's would be
/// betting that a revision number means the same thing in both (it does not —
/// `Topology::topology_revision` says so). Refilling costs one query. The
/// one-shot override is dropped for the same family of reason: it is the
/// *pointer interaction's* pending state, not a setting — a clone taken while
/// `end` is armed is a copy of how the user has snapping configured, and the
/// pick the override was armed for belongs to this one's pointer, not the
/// copy's.
impl Clone for Acquire {
    fn clone(&self) -> Self {
        Self {
            snapper: self.snapper,
            constraints: self.constraints,
            radius_screen_px: self.radius_screen_px,
            device_pixel_ratio: self.device_pixel_ratio,
            oneshot: Cell::new(SnapKindSet::EMPTY),
            bounds: RefCell::new(ShellBoundsCache::new()),
        }
    }
}

impl Acquire {
    /// Default snaps ([`SnapKindSet::DEFAULT`] — everything but `Near`), both
    /// constraints off — the state Rhino ships — and a device pixel ratio of
    /// 1.0, under which screen and device pixels coincide.
    pub fn new() -> Self {
        Self::default()
    }

    /// Which snap kinds are armed **persistently** — the snap bar's set.
    ///
    /// Deliberately *not* the effective set while a one-shot override is
    /// pending: the chrome reads this to draw the snap bar's toggles, and a
    /// one-shot must not light up a persistent toggle the user never clicked
    /// (`TOOL-223`'s "does not change the persistent SnapBar set or its
    /// chrome"). What a query captures with is decided inside
    /// [`Acquire::snap`], per query, and is never exposed.
    pub const fn snap_kinds(&self) -> SnapKindSet {
        self.snapper.kinds()
    }

    /// Arm exactly `kinds`. [`SnapKindSet::EMPTY`] is how "snapping off" is
    /// spelled; there is no separate flag.
    ///
    /// Rebuilds the [`Snapper`] through the same scaling every other rebuild
    /// uses, so the stored ratio **survives a kinds toggle** — the rebuild used
    /// to be a bare `Snapper::new(kinds)`, which would have silently reset a
    /// HiDPI radius to its unscaled default the first time the user clicked the
    /// snap bar.
    ///
    /// The persistent set, and only it: a pending one-shot override
    /// ([`Acquire::arm_oneshot`]) is untouched, because the two are independent
    /// settings — arming `End` for the next pick and then clicking the snap
    /// bar must not silently cancel the pick the user just asked for.
    pub fn set_snap_kinds(&mut self, kinds: SnapKindSet) {
        self.snapper = Self::scaled_snapper(kinds, self.radius_screen_px, self.device_pixel_ratio);
    }

    /// The pending one-shot override, if one is armed: what
    /// [`Acquire::arm_oneshot`] last recorded, before any query has spent it.
    /// The prompt acknowledges the armed override from this.
    pub fn oneshot(&self) -> SnapKindSet {
        self.oneshot.get()
    }

    /// Arm `kinds` for the **next snap query only** (`TOOL-223`): the typed
    /// one-shot override.
    ///
    /// Nothing is rebuilt: the persistent [`Snapper`] keeps the persistent
    /// kinds, and [`Acquire::snap`] applies the override to a per-query *copy*
    /// of it ([`Snapper::with_kinds`]), so the scaled radius carries and the
    /// persistent value cannot be leaked into. `SnapKindSet::EMPTY` arms
    /// nothing and is refused — "no snap for one pick" is not an input this
    /// row accepts, exactly the spelling [`SnapKindSet::EMPTY`] already gives
    /// snapping-off as a persistent state.
    pub fn arm_oneshot(&mut self, kinds: SnapKindSet) {
        if kinds.is_empty() {
            return;
        }
        self.oneshot.set(kinds);
    }

    /// Cancel a pending one-shot without spending it: the user typed `end`,
    /// then thought better of it. The persistent set resumes at once.
    ///
    /// Distinct from letting the next query spend it: a cancelled override
    /// never captures anything, so an Escape or a re-ask leaves no armed kind
    /// waiting to fire on a pick it was not meant for.
    pub fn clear_oneshot(&mut self) {
        self.oneshot.set(SnapKindSet::EMPTY);
    }

    /// The capture radius setting, in screen (CSS) pixels.
    pub const fn snap_radius_screen_px(&self) -> f64 {
        self.radius_screen_px
    }

    /// The radius the [`Snapper`] actually captures at, in device pixels —
    /// always `snap_radius_screen_px() * device_pixel_ratio()`.
    pub const fn snap_radius_px(&self) -> f64 {
        self.snapper.radius_px()
    }

    /// Device pixels per screen pixel, as last accepted.
    pub const fn device_pixel_ratio(&self) -> f64 {
        self.device_pixel_ratio
    }

    /// Record the display's device pixel ratio and rescale the capture radius.
    ///
    /// The boundary calls this whenever it learns the ratio — at construction
    /// and on every resize, since a window dragged to another display changes
    /// it without any toggle being clicked.
    ///
    /// A ratio that is not finite and positive is **refused and the previous
    /// one kept**: zero would silently disable snapping (a state that already
    /// has a spelling, [`SnapKindSet::EMPTY`]), and a NaN — say, an `undefined`
    /// that crossed the boundary as a number — would poison every distance
    /// comparison. Same fail-closed rule as [`Snapper::with_radius_px`].
    pub fn set_device_pixel_ratio(&mut self, ratio: f64) {
        if !(ratio.is_finite() && ratio > 0.0) {
            return;
        }
        self.device_pixel_ratio = ratio;
        self.snapper = Self::scaled_snapper(self.snapper.kinds(), self.radius_screen_px, ratio);
    }

    /// The one construction site of the scaled [`Snapper`]: `kinds`, capturing
    /// at `radius_screen_px * device_pixel_ratio` device pixels.
    ///
    /// Both inputs are validated at their setters and default finite, so the
    /// product is finite and non-negative and `with_radius_px` cannot refuse
    /// it; the fallback to the unscaled default is defence in depth, not a
    /// reachable state.
    fn scaled_snapper(
        kinds: SnapKindSet,
        radius_screen_px: f64,
        device_pixel_ratio: f64,
    ) -> Snapper {
        Snapper::new(kinds)
            .with_radius_px(radius_screen_px * device_pixel_ratio)
            .unwrap_or_else(|| Snapper::new(kinds))
    }

    /// The drawing constraints, for reading.
    pub const fn constraints(&self) -> Constraints {
        self.constraints
    }

    /// The drawing constraints, for toggling.
    pub const fn constraints_mut(&mut self) -> &mut Constraints {
        &mut self.constraints
    }

    /// Resolve the pointer to a world point.
    ///
    /// **`state` and `solids` together are what the pointer may snap to**: the
    /// drawn document, as the caller knows it. The [`Snapshot`] carries both
    /// halves of that document — the [`Topology`](crate::kernel::topo::Topology)
    /// the solids resolve into and the drawn curves the document holds (`3.12`)
    /// — while `solids` names the subset that is actually on screen, which only
    /// the caller knows. Taking the state rather than a topology is what makes
    /// the *next* kind of document geometry (points, text — `model/curve.rs`
    /// names them) a field there and no change here (D12).
    ///
    /// `reference` is the point constraints measure from and the point
    /// `Perpendicular`/`Tangent` are constructed from: it is
    /// `Session::last_point`, and `None` (the first pick of a command) means
    /// neither constraint applies, since there is nothing yet to be orthogonal
    /// to.
    ///
    /// `None` when the pointer resolves to nothing: no snap was in range *and*
    /// the ray does not meet the CPlane in front of the eye (an edge-on view, or
    /// the plane behind the camera). That is a real state — the pointer is above
    /// the horizon — and it is reported rather than substituted, because any
    /// substitute would be a point the user did not indicate.
    ///
    /// **A pending one-shot override is spent by this call** (`TOOL-223`),
    /// through [`Acquire::snap`] below: the override captures for exactly one
    /// query, and whether that query hits or misses the persistent set resumes
    /// — `end` arms `End` for the pick being aimed at, never for the one after
    /// it.
    pub fn point(
        &self,
        state: &Snapshot,
        solids: &[SolidId],
        view: &PointerView<'_>,
        cplane: &CPlane,
        reference: Option<DVec3>,
        tol: &Tolerance,
    ) -> Option<Acquired> {
        let hit = self.snap(state, solids, view, reference, tol);
        // Object snaps first, and a hit ends it — see the module docs for why
        // a snapped point is never then constrained. **One exception**
        // (`TOOL-141`): a `Surface` hit is a *placement* snap, and placement
        // composes with the constraints the way Rhino's Project-osnap does —
        // the footprint is the constrained pick's, the height is the
        // surface's. So the hit does not return early here; it re-seats after
        // the free pick has been shaped below.
        match hit {
            Some(hit) if hit.kind() != SnapKind::Surface => {
                return Some(Acquired {
                    point: hit.point(),
                    snap: Some(hit),
                });
            }
            _ => {}
        }
        let raw = ray_cplane(view.ray, cplane, tol)?;
        let point = self.constraints.apply(raw, reference, cplane, tol)?;
        // The surface re-seat (`TOOL-141`): the contribution the hit carries
        // is re-evaluated at the *constrained* footprint — an Ortho'd pick
        // keeps the axis the user aimed at, and the terrain answers its height
        // there. Written as one helper so the seam `snap::surface_display_point`
        // opened is used, never re-derived: a drape (Rhino `InterpCrvOnSrf`,
        // the extension the brief names) walks this same rule along a curve.
        let (point, hit) = match hit {
            Some(hit) => (project_onto_hit(state, point, hit, cplane), Some(hit)),
            None => (point, None),
        };
        Some(Acquired { point, snap: hit })
    }

    /// The snap half alone, gathered over every shell of every solid **and
    /// every curve the document holds** (`3.12`).
    ///
    /// Separate so the precedence in [`Acquire::point`] is one readable `if`,
    /// and so a caller that wants to highlight what it would snap to without
    /// acquiring anything has a way in.
    ///
    /// The two sources are handed to [`Snapper::snap`] together and ranked
    /// once, which is where the reason lives: a curve `End` beats a solid
    /// `Near` because every `End` beats every `Near`, not because linework is
    /// preferred. **The curves are read from the document rather than copied**
    /// — the walk is `Document::curves()`, so nothing here can go stale against
    /// an edit, and the cost is the one the shell walk already pays per pointer
    /// move.
    ///
    /// Which curves? All of them, where solids are filtered to what the caller
    /// draws. That is not an inconsistency: a solid can be hidden or fail to
    /// tessellate, so the caller's list is the only statement of what is on
    /// screen, while a drawn curve is drawn straight from this document every
    /// frame and there is no second list to disagree with.
    ///
    /// A dead `SolidId` is skipped, not propagated: the same rule
    /// [`Snapper::snap`] applies to a dead shell, and for the same reason — a
    /// stale handle must not stop the pointer snapping to the rest of the model.
    ///
    /// **The shell boxes are remembered across calls** (`PERF-7`,
    /// [`ShellBoundsCache`]): this is a pointer-move handler's query, so the
    /// broad phase's own input — one box per shell, a full walk of the shell to
    /// derive — is memoised against the topology's revision stamp rather than
    /// rebuilt for every move. The hit is the one [`Snapper::snap`] returns; the
    /// cache changes only what is walked to reject a shell the pointer is
    /// nowhere near.
    ///
    /// **A pending one-shot override is spent here, hit or miss** (`TOOL-223`).
    /// Spent at the *top* of the query rather than after a hit, for Rhino's
    /// reason: the override answers "what does the next pick capture", and a
    /// miss is still that pick — the user aimed at an endpoint that was not
    /// there, and the persistent set must be what the *following* move sees,
    /// not a stale `End` waiting to fire on a pick it was not meant for. The
    /// miss itself (a CPlane point, or nothing) is reported exactly as before.
    ///
    /// The override rides a per-query **copy** of the persistent snapper
    /// ([`Snapper::with_kinds`]): the persistent value is never rebuilt, so the
    /// capture radius scaling carries into the override unchanged and the
    /// armed set cannot leak into the snap bar's, however the query ends.
    pub fn snap(
        &self,
        state: &Snapshot,
        solids: &[SolidId],
        view: &PointerView<'_>,
        reference: Option<DVec3>,
        tol: &Tolerance,
    ) -> Option<SnapHit> {
        // Take, not read: the override is spent by this query. **Not
        // `Cell::take`** — `SnapKindSet`'s `Default` is `DEFAULT`, and `take`
        // would leave the *default set* armed where the steady state wants
        // `EMPTY`: the query after a one-shot would capture everything the
        // default does, forever.
        let oneshot = self.oneshot.replace(SnapKindSet::EMPTY);
        let snapper = match oneshot.is_empty() {
            true => self.snapper,
            false => self.snapper.with_kinds(oneshot),
        };
        if snapper.kinds().is_empty() {
            return None;
        }
        let shells: Vec<_> = solids
            .iter()
            .filter_map(|&solid| state.topology.solid(solid))
            .flat_map(|solid| solid.shells().collect::<Vec<_>>())
            .collect();
        snapper.snap_cached(
            &state.topology,
            &shells,
            state.document.curves(),
            view.ray,
            view.camera,
            view.viewport_height_px,
            reference,
            tol,
            &mut self.bounds.borrow_mut(),
        )
    }

    /// How many shells the snap bounds memo is holding right now (`PERF-7`).
    ///
    /// Introspection for tests and for anyone measuring: a warm query leaves one
    /// entry per shell it looked at, and an edit to the topology drops the lot
    /// at the next query. Nothing about a *hit* is readable here — the memo
    /// holds boxes, never candidates.
    pub fn snap_bounds_cached(&self) -> usize {
        self.bounds.borrow().len()
    }

    /// Drop the snap bounds memo.
    ///
    /// Not needed for an edit — the revision stamp covers that, which is the
    /// whole point of keying on it. This is for the case a stamp cannot express:
    /// the caller is about to query a **different** topology whose revision
    /// numbers mean nothing to this one's (a file opened, a document switched).
    pub fn clear_snap_bounds(&mut self) {
        self.bounds.get_mut().clear();
    }
}

/// The point a `Surface` snap resolves to once the free pick has been shaped
/// (`TOOL-141`): the **constrained footprint**, at the surface's own height.
///
/// The composition is the whole of "Project" as a placement mode, stated in
/// the construction plane's frame so a rotated CPlane is honoured exactly:
/// the constrained point's in-plane part is kept — that is the footprint the
/// user asked for after Ortho or Planar — and the height part is taken from
/// the surface's vertical there. A world-frame subtraction would be the same
/// two numbers under the world CPlane and wrong under any other.
///
/// The re-evaluation asks the **live surface** through the face the hit
/// names, via [`snap::surface_display_point`] — the same vertical-projection
/// seam the candidate's own display point came from, so the marker and the
/// taken point can never disagree, and an edit between the snap query and
/// this call is honoured rather than read back from a stale candidate. The
/// stored parameter is not re-used as the answer: it identifies the face,
/// and the constrained footprint identifies the place.
///
/// **Fail-closed to the constrained footprint at the hit's height.** A face
/// undone between the query and the click, a dead handle, a footprint the
/// grid no longer covers: each keeps the plan position the user just
/// confirmed, with the height the marker last showed — never the
/// unconstrained CPlane point silently wearing a surface snap's label.
pub fn project_onto_hit(
    state: &Snapshot,
    constrained: DVec3,
    hit: SnapHit,
    cplane: &CPlane,
) -> DVec3 {
    let Some(surface_hit) = hit.candidate().surface() else {
        return hit.point();
    };
    let display = cplane.from_world(hit.point());
    let local = cplane.from_world(constrained);
    let fallback = cplane.to_world(DVec3::new(local.x, local.y, display.z));
    let Some(surface) = state
        .topology
        .face(surface_hit.face)
        .map(|face| face.surface().clone())
    else {
        return fallback;
    };
    crate::snap::surface_display_point(&surface, fallback, fallback)
}

/// Where the pointer ray meets the construction plane.
/// The arithmetic is
/// [`kernel::geom::ray::ray_plane`](crate::kernel::geom::ray::ray_plane) and no
/// longer lives here: `0.2c` gave it one home once `gumball.rs` was found to
/// carry the same body and the same band, which is what this doc comment used
/// to say was still outstanding. What remains is the adaptation, and it is the
/// reason the shared routine takes a point and a normal rather than a frame —
/// unpacking a `CPlane` is one line here, while the gumball has no `CPlane` to
/// unpack and would have had to build one per drag.
///
/// The unit preconditions the shared band needs are both met by construction:
/// [`CPlane::z_axis`] is unit because `CPlane` guarantees an orthonormal frame,
/// and [`Ray`]'s constructor normalises its direction. So
/// `direction . normal` **is** the sine of the angle between ray and plane, and
/// `tol.angular()` is a scale-free band on it.
///
/// `None` for an edge-on ray and for a plane behind the pointer: under
/// perspective everything past the vanishing line maps to negative `t`, and
/// accepting it would put the point on the opposite side of the model from the
/// cursor.
fn ray_cplane(ray: &Ray, cplane: &CPlane, tol: &Tolerance) -> Option<DVec3> {
    ray_plane(
        ray.origin(),
        ray.direction(),
        cplane.origin(),
        cplane.z_axis(),
        tol,
    )
}

/// The unit direction from `from` to `to`, or `None` when there is no direction
/// to state.
///
/// **This is the rubber band**, and since `1.10` it is also what a typed bare
/// number runs along: `from` is `Session::last_point` and `to` is the acquired
/// preview, so every constraint is already in it — a band Ortho pulled onto an
/// axis points down that axis, and typing `3.5` walks 3.5 m along it. Nothing
/// here re-derives a constraint; [`Acquire::point`] applied them before the
/// point ever reached this function.
///
/// Below tolerance it is `None` rather than a zero vector or an arbitrary axis:
/// a direction taken from a delta that short is rounding noise, and both callers
/// have something honest to do with the absence — the status bar blanks its
/// angle, and the session refuses the number and says what would supply one.
///
/// The three ways a delta can have no usable direction at all — zero length, a
/// non-finite component, a magnitude outside the squaring range — are
/// `kernel::tol::unit`'s, which is where that rule is written once.
pub fn aim_direction(from: DVec3, to: DVec3, tol: &Tolerance) -> Option<DVec3> {
    let delta = to - from;
    if tol.near_zero(delta.length()) {
        return None;
    }
    unit(delta)
}

/// The direction from `from` to `to` **in the construction plane**, in degrees
/// counter-clockwise from its X axis, or `None` when there is no direction to
/// state.
///
/// Both arguments are already CPlane-local and in metres, so the in-plane
/// components are `x` and `y` and the tolerance test is a length in the unit
/// [`Tolerance`] is expressed in. Dropping `z` is what makes this the angle the
/// command line means: `Session::resolve_polar` builds `<45` as
/// `(d cos, d sin, 0)` in the frame's own XY, so a point above the plane has the
/// same angle as its projection, and is reached with a different `z` rather than
/// a different angle. `session.rs`'s
/// `the_readout_angle_agrees_with_typed_polar_input` is that equality asserted
/// against the resolver itself, which is the check no compiler makes.
pub fn plan_angle(from: DVec3, to: DVec3, tol: &Tolerance) -> Option<f64> {
    let delta = to - from;
    let planar = DVec2::new(delta.x, delta.y);
    if tol.near_zero(planar.length()) {
        return None;
    }
    let degrees = planar.y.atan2(planar.x).to_degrees().rem_euclid(360.0);
    // `rem_euclid` can round *up* to its divisor for a tiny negative input —
    // `(-1e-16f64).rem_euclid(360.0)` is `360.0` — which is one tick outside the
    // half-open range this promises. Folded rather than left, so a cursor a hair
    // below the X axis reads `0` and not `360`.
    Some(if degrees >= 360.0 { 0.0 } else { degrees })
}

/// What a status bar states about the point in flight (`1.9`): where it is, how
/// far it is from the rubber band's base point, and which way that band points.
///
/// **The frame is the construction plane's and every length is in the display
/// unit**, because those two are what an unprefixed typed coordinate is read in
/// (`Session::place`, `Session::metres`) — a readout showing a world metre while
/// the keyboard takes a CPlane millimetre would confirm the wrong pick with a
/// confident number. The boundary that renders this converts nothing.
///
/// Pure, and that is the point (**D40**): `wasm_api/pointer.rs` is
/// `#[cfg(target_arch = "wasm32")]`, where no `#[cfg(test)]` module compiles, so
/// the conversions and the angle convention would otherwise ship untested. What
/// stays there is reading the document's unit and building the JS object.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Readout {
    position: DVec3,
    distance: Option<f64>,
    angle: Option<f64>,
}

impl Readout {
    /// Measure `point` — a world point, in metres — against the band from
    /// `base`, in the frame of `cplane` and the unit `display`.
    ///
    /// `base` is `Session::last_point`: `None` is the first pick of a command,
    /// where there is no band, and both derived numbers are then `None` rather
    /// than zero. A distance of zero would read as a measurement that had been
    /// taken.
    pub fn measure(
        point: DVec3,
        base: Option<DVec3>,
        cplane: &CPlane,
        display: Unit,
        tol: &Tolerance,
    ) -> Self {
        let local = cplane.from_world(point);
        let position = DVec3::new(
            display.convert_from_metres(local.x, 1),
            display.convert_from_metres(local.y, 1),
            display.convert_from_metres(local.z, 1),
        );
        // Measured in world metres and converted once, rather than from the
        // CPlane components: a frame change is a rotation and a translation, so
        // the two agree in exact arithmetic and the world pair is exactly the
        // band on screen.
        let distance = base.map(|base| display.convert_from_metres(base.distance(point), 1));
        let angle = base.and_then(|base| plan_angle(cplane.from_world(base), local, tol));
        Self {
            position,
            distance,
            angle,
        }
    }

    /// The point in the CPlane's frame, in the display unit.
    pub const fn position(&self) -> DVec3 {
        self.position
    }

    /// Straight-line distance from the base point, in the display unit, in three
    /// dimensions — the length of the band as drawn.
    pub const fn distance(&self) -> Option<f64> {
        self.distance
    }

    /// Direction from the base point, in degrees counter-clockwise from the
    /// CPlane's X axis about its Z. Degrees whatever the display unit is, an
    /// angle being no kind of length.
    pub const fn angle(&self) -> Option<f64> {
        self.angle
    }
}

/// The frame a point was typed in, so the status bar can confirm an input in
/// the numbers the user is typing (`TOOL-127`).
///
/// A sibling of [`Readout`], not a field on it: the readout measures the
/// *pointer's* point in flight, which lives in the CPlane frame by
/// construction — the keyboard's frame only exists once the user types, and a
/// `typed_frame: Frame::Cplane` default parked on every pointer move would
/// state "construction plane" while the bar has no typed input to confirm.
/// This is populated at the keystroke, from the [`Frame`] the parser records,
/// and crosses at `wasm_api/pointer.rs` beside the readout.
///
/// The point is `1.9`'s own: a readout that disagrees with the keyboard
/// confirms the wrong pick. Typing `m512400,6179900` while the bar reads the
/// numbers out as CPlane millimetres would state a confidently wrong point —
/// so the bar that shows the typed input shows its frame beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypedReadout {
    /// The frame the typed coordinates resolve in.
    frame: Frame,
}

impl TypedReadout {
    /// State the frame a point was typed in.
    pub const fn typed(frame: Frame) -> Self {
        Self { frame }
    }

    /// The frame the keyboard is resolving against.
    pub const fn frame(&self) -> Frame {
        self.frame
    }

    /// Whether the typed point is a survey coordinate — the case the bar most
    /// needs to flag, its numbers being a different magnitude band from every
    /// other frame's.
    pub const fn is_map(&self) -> bool {
        matches!(self.frame, Frame::Map)
    }
}

/// The camera's right and up directions in world space, for anything that must
/// face the screen.
///
/// Taken from the view matrix rather than rebuilt from the orbit angles: the
/// view matrix is what the vertices are actually transformed by, so a marker
/// built on these axes stays square under every projection and every standard
/// view, including the ones where a yaw/pitch reconstruction hits a pole.
///
/// `None` if the view matrix is not finite, which means the camera is already
/// unusable.
pub fn screen_axes(camera: &OrbitCamera) -> Option<(DVec3, DVec3)> {
    let view = camera.view();
    // Rows, not columns: the view matrix maps world to eye, so its first two
    // rows are the eye frame's axes expressed in world coordinates.
    let right = view.row(0).truncate();
    let up = view.row(1).truncate();
    (right.is_finite() && up.is_finite()).then_some((right, up))
}

/// A screen-facing square around `point`, `half_extent` metres to the half-side,
/// as a closed ring of five points.
///
/// Closed — the last point repeats the first — so a caller can hand it straight
/// to a polyline producer without knowing to close it. `right` and `up` come
/// from [`screen_axes`]; scaling `half_extent` by the metres-per-pixel at
/// `point` is what makes the glyph a constant size on screen, the same rule
/// `4.0`'s gumball follows.
pub fn marker_ring(point: DVec3, half_extent: f64, right: DVec3, up: DVec3) -> [DVec3; 5] {
    let (dx, dy) = (right * half_extent, up * half_extent);
    [
        point - dx - dy,
        point + dx - dy,
        point + dx + dy,
        point - dx + dy,
        point - dx - dy,
    ]
}

/// Pixel coordinates within the viewport to normalised device coordinates.
///
/// The one place the y flip lives: pointer events count down from the top of the
/// canvas and NDC counts up from the centre, so a caller that forgets this gets
/// a snap that works and a rubber band that mirrors about the horizon — visible
/// only once the pointer leaves the middle row of the viewport.
///
/// `None` for a degenerate viewport, where there is no coordinate to return.
pub fn ndc_from_pixels(x_px: f64, y_px: f64, width_px: f64, height_px: f64) -> Option<DVec2> {
    if !(width_px > 0.0 && height_px > 0.0) || !x_px.is_finite() || !y_px.is_finite() {
        return None;
    }
    let ndc = DVec2::new(
        (x_px / width_px) * 2.0 - 1.0,
        1.0 - (y_px / height_px) * 2.0,
    );
    ndc.is_finite().then_some(ndc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::Projection;
    use crate::kernel::ops::extrude::{extrude, Profile};
    use crate::kernel::topo::id::FeatureId;
    use crate::kernel::topo::Topology;
    use crate::model::DrawnCurve;
    use crate::snap::{SnapKind, SnapSource};

    const HEIGHT_PX: f64 = 800.0;
    const WIDTH_PX: f64 = 1200.0;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    /// A frame that is not the world frame in any component: origin away from
    /// zero, X along world +Y, Z along world +X — `session.rs`'s test plane, so
    /// a readout asserted under it is asserted under a real rotation and a real
    /// translation rather than under an identity wearing a name.
    fn rotated() -> CPlane {
        CPlane::new(
            DVec3::new(10.0, 20.0, 5.0),
            DVec3::Y,
            DVec3::Z,
            &Tolerance::default(),
        )
        .expect("orthogonal axes")
    }

    /// A 4 x 4 x 3 m box with its base on the world XY plane and its near-lower
    /// corner at the origin, so every corner is a round number and an `End`
    /// candidate sits exactly at `(0, 0, 0)`.
    ///
    /// Returned inside a [`Snapshot`] because that is what the acquisition loop
    /// takes: the live model, whose *other* half — the drawn curves — is what
    /// `3.12` added as a second snap source.
    fn box_topology() -> (Snapshot, Vec<SolidId>) {
        let mut topology = Topology::new();
        let ring = [
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(4.0, 0.0, 0.0),
            DVec3::new(4.0, 4.0, 0.0),
            DVec3::new(0.0, 4.0, 0.0),
        ];
        let solid = extrude(
            &mut topology,
            &Profile::polygon(&ring, &[]),
            DVec3::Z * 3.0,
            FeatureId::new(1),
            &tol(),
        )
        .expect("a box extrudes");
        (
            Snapshot {
                topology,
                ..Default::default()
            },
            vec![solid],
        )
    }

    /// Draw `points` into `state`'s document, the way a completed `Polyline`
    /// leaves one behind — the second snap source, as the pointer will find it.
    fn draw(state: &mut Snapshot, points: Vec<DVec3>) {
        let curve = DrawnCurve::polyline(points, &tol()).expect("finite, distinct corners");
        state.document.add_curve(curve);
    }

    /// A camera looking at `target` from far enough away that the whole box is
    /// in view, in orthographic so the pixel scale is constant and a test can
    /// reason about it.
    fn camera_on(target: DVec3) -> OrbitCamera {
        let mut camera = OrbitCamera {
            target,
            distance: 40.0,
            ..OrbitCamera::default()
        };
        camera.set_projection(Projection::Orthographic);
        camera
    }

    /// The ray through the pixel the given world point projects to — the inverse
    /// trip a real pointer makes, so a test can aim at geometry without knowing
    /// the camera's arithmetic.
    fn ray_at(camera: &OrbitCamera, world: DVec3, offset_px: DVec2) -> Ray {
        let aspect = WIDTH_PX / HEIGHT_PX;
        let ndc = camera
            .world_to_ndc(world, aspect)
            .expect("in front of the eye");
        let px = DVec2::new(
            (ndc.x + 1.0) * 0.5 * WIDTH_PX + offset_px.x,
            (1.0 - ndc.y) * 0.5 * HEIGHT_PX + offset_px.y,
        );
        let ndc = ndc_from_pixels(px.x, px.y, WIDTH_PX, HEIGHT_PX).expect("a real viewport");
        camera.ray_from_ndc(ndc, aspect).expect("a usable ray")
    }

    fn view<'a>(ray: &'a Ray, camera: &'a OrbitCamera) -> PointerView<'a> {
        PointerView {
            ray,
            camera,
            viewport_height_px: HEIGHT_PX,
        }
    }

    /// The pointer within a few pixels of a box corner acquires that corner
    /// *exactly*, not the point on the CPlane under the cursor. Exactness is the
    /// whole purpose of a snap: an endpoint that came back a millimetre off
    /// would be indistinguishable from no snap at all in a picture and wrong in
    /// every dimension read off it afterwards.
    #[test]
    fn a_snapped_corner_is_the_corner_exactly() {
        let (state, solids) = box_topology();
        let corner = DVec3::new(4.0, 4.0, 3.0);
        let camera = camera_on(DVec3::new(2.0, 2.0, 1.5));
        let ray = ray_at(&camera, corner, DVec2::new(3.0, -2.0));

        let acquired = Acquire::new()
            .point(
                &state,
                &solids,
                &view(&ray, &camera),
                &CPlane::world(),
                None,
                &tol(),
            )
            .expect("the pointer is over the model");

        assert_eq!(acquired.point(), corner, "exactly, not nearly");
        assert_eq!(
            acquired.snap().map(|hit| hit.kind()),
            Some(SnapKind::End),
            "a corner is an End"
        );
    }

    /// **`3.12`, end to end: a setting-out polyline can be built to.** The
    /// pointer a few pixels off a drawn corner acquires that corner exactly,
    /// with the hit naming the curve — the workflow that did not exist while
    /// the snapper walked solids only, because a curve drawn on the CPlane
    /// resolved to the CPlane point under the cursor and nothing else.
    #[test]
    fn a_drawn_corner_is_acquired_exactly_and_names_its_curve() {
        let (mut state, solids) = box_topology();
        // A grid line well clear of the box, so nothing else is in range.
        let corner = DVec3::new(-6.0, 2.0, 0.0);
        draw(&mut state, vec![corner, corner + DVec3::Y * 5.0]);
        let curve = state
            .document
            .curves()
            .next()
            .map(|(id, _)| id)
            .expect("the curve just drawn");

        let camera = camera_on(DVec3::new(-4.0, 2.0, 0.0));
        let ray = ray_at(&camera, corner, DVec2::new(3.0, -2.0));
        let acquired = Acquire::new()
            .point(
                &state,
                &solids,
                &view(&ray, &camera),
                &CPlane::world(),
                None,
                &tol(),
            )
            .expect("the pointer is over the linework");

        assert_eq!(acquired.point(), corner, "exactly, not nearly");
        let hit = acquired.snap().expect("a snap, not a CPlane point");
        assert_eq!(hit.kind(), SnapKind::End);
        assert_eq!(hit.source(), SnapSource::Curve(curve));
    }

    /// The midpoint of a drawn segment is acquirable too, which is the other
    /// half of "build to the grid": `Mid` outranks the `Near` that is exactly
    /// under the cursor, across the source boundary as within it.
    #[test]
    fn a_drawn_segment_offers_its_midpoint_over_its_own_near() {
        let (mut state, solids) = box_topology();
        let (from, to) = (DVec3::new(-6.0, 0.0, 0.0), DVec3::new(-6.0, 4.0, 0.0));
        draw(&mut state, vec![from, to]);
        let middle = 0.5 * (from + to);

        let camera = camera_on(middle);
        let ray = ray_at(&camera, middle, DVec2::new(2.0, 0.0));
        let mut acquire = Acquire::new();
        acquire.set_snap_kinds(SnapKindSet::ALL);

        let acquired = acquire
            .point(
                &state,
                &solids,
                &view(&ray, &camera),
                &CPlane::world(),
                None,
                &tol(),
            )
            .expect("the pointer is over the linework");
        assert_eq!(acquired.point(), middle);
        assert_eq!(
            acquired.snap().map(|hit| hit.kind()),
            Some(SnapKind::Mid),
            "Near is under the cursor and still loses, exactly as on a solid"
        );
    }

    /// **The regression the second source owes.** Linework nowhere near the
    /// pointer changes nothing: the same aim at the same box corner acquires
    /// the same point, by the same kind, with the same source.
    #[test]
    fn linework_out_of_range_changes_no_solid_snap() {
        let (mut state, solids) = box_topology();
        let corner = DVec3::new(4.0, 4.0, 3.0);
        let camera = camera_on(DVec3::new(2.0, 2.0, 1.5));
        let ray = ray_at(&camera, corner, DVec2::new(3.0, -2.0));
        let acquire = Acquire::new();
        let aim = |state: &Snapshot| {
            acquire.point(
                state,
                &solids,
                &view(&ray, &camera),
                &CPlane::world(),
                None,
                &tol(),
            )
        };

        let before = aim(&state).expect("the pointer is over the model");
        draw(
            &mut state,
            vec![DVec3::new(-30.0, -30.0, 0.0), DVec3::new(-30.0, -20.0, 0.0)],
        );
        assert_eq!(aim(&state), Some(before), "a distant curve moved the pick");
    }

    // -- the snap bounds memo (`PERF-7`) -------------------------------------

    /// **What the memo may not change.** A second query over the same model
    /// answers what the first did, and geometry added afterwards is snappable on
    /// the very next move — the boxes are remembered against the topology's own
    /// revision stamp, so an edit drops them without anyone here remembering to.
    #[test]
    fn a_warm_query_answers_what_a_cold_one_did_and_an_edit_is_seen_at_once() {
        let (mut state, solids) = box_topology();
        let camera = camera_on(DVec3::new(2.0, 2.0, 1.5));
        let corner = DVec3::new(4.0, 4.0, 3.0);
        let ray = ray_at(&camera, corner, DVec2::new(2.0, -1.0));
        let acquire = Acquire::new();
        assert_eq!(acquire.snap_bounds_cached(), 0, "nothing bounded yet");

        let aim = |state: &Snapshot, solids: &[SolidId], ray: &Ray| {
            acquire.snap(state, solids, &view(ray, &camera), None, &tol())
        };
        let cold = aim(&state, &solids, &ray).expect("the pointer is over the corner");
        assert_eq!(acquire.snap_bounds_cached(), 1, "one shell, bounded once");
        assert_eq!(aim(&state, &solids, &ray), Some(cold), "the warm query");

        // The edit: a second box 10 m along +X, which bumps the stamp.
        let ring = [
            DVec3::new(10.0, 0.0, 0.0),
            DVec3::new(14.0, 0.0, 0.0),
            DVec3::new(14.0, 4.0, 0.0),
            DVec3::new(10.0, 4.0, 0.0),
        ];
        let second = extrude(
            &mut state.topology,
            &Profile::polygon(&ring, &[]),
            DVec3::Z * 3.0,
            FeatureId::new(2),
            &tol(),
        )
        .expect("a box extrudes");
        let both = [solids[0], second];
        let ray = ray_at(&camera, ring[0], DVec2::new(2.0, -1.0));

        let hit = aim(&state, &both, &ray).expect("the corner of the box just added");
        assert_eq!(hit.kind(), SnapKind::End);
        assert!(
            hit.point().abs_diff_eq(ring[0], 1e-9),
            "snapped to {} rather than the new corner",
            hit.point()
        );
        assert_eq!(acquire.snap_bounds_cached(), 2, "both shells, re-bounded");
    }

    /// The memo is provenance, not state: two `Acquire`s armed the same way are
    /// equal whatever either has happened to bound, a clone starts empty rather
    /// than carrying boxes into another caller's topology, and
    /// [`Acquire::clear_snap_bounds`] is the escape hatch for the one thing a
    /// stamp cannot express — a *different* topology, whose revision numbers
    /// mean nothing to this one's.
    #[test]
    fn the_bounds_memo_is_provenance_and_not_part_of_the_value() {
        let (state, solids) = box_topology();
        let camera = camera_on(DVec3::new(2.0, 2.0, 1.5));
        let ray = ray_at(&camera, DVec3::new(4.0, 4.0, 3.0), DVec2::ZERO);
        let mut warm = Acquire::new();
        warm.snap(&state, &solids, &view(&ray, &camera), None, &tol())
            .expect("the pointer is over the corner");
        assert_eq!(warm.snap_bounds_cached(), 1);

        assert_eq!(warm, Acquire::new(), "the same settings, differently used");
        let copy = warm.clone();
        assert_eq!(copy.snap_bounds_cached(), 0, "a clone starts cold");
        assert_eq!(copy, warm);

        warm.clear_snap_bounds();
        assert_eq!(warm.snap_bounds_cached(), 0);
    }

    /// Rhino's precedence, and the reason this module exists: Ortho does **not**
    /// get to move a point the user snapped to. Deleting the early return in
    /// `point` turns this red — the corner would be pulled onto the X axis
    /// through the reference and land somewhere on neither.
    #[test]
    fn an_object_snap_outranks_ortho() {
        let (state, solids) = box_topology();
        let corner = DVec3::new(4.0, 4.0, 3.0);
        let camera = camera_on(DVec3::new(2.0, 2.0, 1.5));
        let ray = ray_at(&camera, corner, DVec2::ZERO);

        let mut acquire = Acquire::new();
        acquire.constraints_mut().set_ortho(true);
        acquire.constraints_mut().set_planar(true);
        // A reference the corner is emphatically not orthogonal to, and at a
        // different height, so both constraints would move it if either applied.
        let reference = Some(DVec3::new(1.0, 0.5, 0.0));

        let acquired = acquire
            .point(
                &state,
                &solids,
                &view(&ray, &camera),
                &CPlane::world(),
                reference,
                &tol(),
            )
            .expect("the pointer is over the model");

        assert!(acquired.is_snapped());
        assert_eq!(
            acquired.point(),
            corner,
            "neither Ortho nor Planar moved it"
        );
    }

    /// With nothing under the pointer the point comes from the CPlane, and the
    /// constraints are what shape it. Ortho on: the result is on the reference's
    /// CPlane axis, so one of the two in-plane offsets is zero.
    #[test]
    fn a_free_pointer_lands_on_the_cplane_and_ortho_applies() {
        let (state, solids) = box_topology();
        let cplane = CPlane::world();
        let camera = camera_on(DVec3::new(2.0, 2.0, 0.0));
        // Well away from the box, so no snap is in range.
        let aim = DVec3::new(-30.0, -8.0, 0.0);
        let ray = ray_at(&camera, aim, DVec2::ZERO);
        let reference = DVec3::new(0.0, 0.0, 0.0);

        let free = Acquire::new()
            .point(
                &state,
                &solids,
                &view(&ray, &camera),
                &cplane,
                Some(reference),
                &tol(),
            )
            .expect("the ray meets the plane");
        assert!(!free.is_snapped(), "nothing is near the pointer out here");
        assert!(
            cplane.contains_point(free.point(), &tol()),
            "an unconstrained pointer point is on the construction plane"
        );

        let mut ortho = Acquire::new();
        ortho.constraints_mut().set_ortho(true);
        let pulled = ortho
            .point(
                &state,
                &solids,
                &view(&ray, &camera),
                &cplane,
                Some(reference),
                &tol(),
            )
            .expect("the ray meets the plane");

        let delta = pulled.point() - reference;
        let (du, dv) = (delta.dot(cplane.x_axis()), delta.dot(cplane.y_axis()));
        assert!(
            du.abs() < 1e-9 || dv.abs() < 1e-9,
            "Ortho leaves exactly one in-plane coordinate: ({du}, {dv})"
        );
    }

    /// No reference means the first pick of a command, where neither constraint
    /// has anything to hold the point against — so an armed Ortho must not
    /// silently measure from the CPlane origin instead. `3.1` made that decision;
    /// this is the acquisition loop honouring it.
    #[test]
    fn the_first_pick_of_a_command_is_unconstrained() {
        let (state, solids) = box_topology();
        let cplane = CPlane::world();
        let camera = camera_on(DVec3::new(2.0, 2.0, 0.0));
        let ray = ray_at(&camera, DVec3::new(-30.0, -8.0, 0.0), DVec2::ZERO);

        let mut acquire = Acquire::new();
        acquire.constraints_mut().set_ortho(true);
        let with_reference =
            acquire.point(&state, &solids, &view(&ray, &camera), &cplane, None, &tol());
        let unconstrained =
            Acquire::new().point(&state, &solids, &view(&ray, &camera), &cplane, None, &tol());

        assert_eq!(
            with_reference.map(|a| a.point()),
            unconstrained.map(|a| a.point()),
            "with no reference, Ortho is the identity"
        );
    }

    /// Snapping off is `SnapKindSet::EMPTY`, and it really is off: the same ray
    /// that hit a corner above now falls through to the CPlane.
    #[test]
    fn empty_snap_kinds_disarm_the_snap_entirely() {
        let (state, solids) = box_topology();
        let corner = DVec3::new(4.0, 4.0, 3.0);
        let camera = camera_on(DVec3::new(2.0, 2.0, 1.5));
        let ray = ray_at(&camera, corner, DVec2::ZERO);

        let mut acquire = Acquire::new();
        acquire.set_snap_kinds(SnapKindSet::EMPTY);
        let acquired = acquire
            .point(
                &state,
                &solids,
                &view(&ray, &camera),
                &CPlane::world(),
                None,
                &tol(),
            )
            .expect("the ray still meets the CPlane");

        assert!(!acquired.is_snapped());
        assert_ne!(acquired.point(), corner);
    }

    // -- the one-shot override (`TOOL-223`): armed, consumed, restored --------

    /// **The row.** With `End` disarmed persistently, a pointer over the box
    /// corner falls through to the CPlane; arming the one-shot makes exactly
    /// the next query capture that corner — and the query after it falls
    /// through again, because the persistent set resumed. The three states
    /// the brief names: armed, consumed, restored.
    #[test]
    fn a_one_shot_captures_once_and_the_persistent_set_resumes() {
        let (state, solids) = box_topology();
        let corner = DVec3::new(4.0, 4.0, 3.0);
        let camera = camera_on(DVec3::new(2.0, 2.0, 1.5));
        let ray = ray_at(&camera, corner, DVec2::ZERO);

        // Persistent set: Mid only. The corner offers nothing it captures.
        let mut acquire = Acquire::new();
        acquire.set_snap_kinds(SnapKindSet::EMPTY.with(SnapKind::Mid));
        let aim = |acquire: &Acquire| {
            acquire.point(
                &state,
                &solids,
                &view(&ray, &camera),
                &CPlane::world(),
                None,
                &tol(),
            )
        };
        assert!(
            !aim(&acquire)
                .expect("the ray meets the CPlane")
                .is_snapped(),
            "with End disarmed, a corner is not a snap"
        );

        acquire.arm_oneshot(SnapKindSet::EMPTY.with(SnapKind::End));
        assert_eq!(acquire.oneshot(), SnapKindSet::EMPTY.with(SnapKind::End));

        let shot = aim(&acquire).expect("the pointer is over the model");
        assert_eq!(shot.point(), corner, "the one pick the shot armed");
        assert_eq!(
            shot.snap().map(|hit| hit.kind()),
            Some(SnapKind::End),
            "captured as an End, exactly"
        );
        // Consumed by that query: the next one sees the persistent set again.
        assert_eq!(acquire.oneshot(), SnapKindSet::EMPTY);
        assert!(
            !aim(&acquire)
                .expect("the ray meets the CPlane")
                .is_snapped(),
            "the persistent set resumed — the second pick is no End"
        );
        // And the snap bar's own set was never touched.
        assert_eq!(
            acquire.snap_kinds(),
            SnapKindSet::EMPTY.with(SnapKind::Mid),
            "the persistent set is what it was"
        );
    }

    /// A miss spends the shot too. Rhino's rule: the override is the next
    /// *pick*, and aiming at an endpoint that is not there is still that pick
    /// — a shot that waited for a hit would fire on a later, unintended one.
    #[test]
    fn a_one_shot_is_spent_on_a_miss() {
        let (state, solids) = box_topology();
        let camera = camera_on(DVec3::new(2.0, 2.0, 1.5));
        // Aimed at open sky near the model: nothing in snap range of anything.
        let ray = ray_at(&camera, DVec3::new(-30.0, -8.0, 0.0), DVec2::ZERO);

        let mut acquire = Acquire::new();
        acquire.arm_oneshot(SnapKindSet::EMPTY.with(SnapKind::End));

        let missed = acquire
            .point(
                &state,
                &solids,
                &view(&ray, &camera),
                &CPlane::world(),
                None,
                &tol(),
            )
            .expect("the ray still meets the CPlane");
        assert!(!missed.is_snapped(), "nothing was there to snap to");
        assert_eq!(
            acquire.oneshot(),
            SnapKindSet::EMPTY,
            "and the shot is spent — not waiting to fire later"
        );
    }

    /// The override captures at the persistent snapper's own radius, HiDPI
    /// scaling included: it rides a per-query copy of that snapper, so the
    /// device-px radius `3.9` measured is the radius it captures with.
    #[test]
    fn a_one_shot_captures_at_the_scaled_radius() {
        let (state, solids) = box_topology();
        let corner = DVec3::new(4.0, 4.0, 3.0);
        let camera = camera_on(DVec3::new(2.0, 2.0, 1.5));
        // 15 device px off the corner: outside the 10 px default at ratio 1,
        // inside it at ratio 2 (`3.9`'s measured case).
        let ray = ray_at(&camera, corner, DVec2::new(15.0, 0.0));

        let mut acquire = Acquire::new();
        acquire.set_snap_kinds(SnapKindSet::EMPTY.with(SnapKind::Mid));
        acquire.set_device_pixel_ratio(2.0);
        acquire.arm_oneshot(SnapKindSet::EMPTY.with(SnapKind::End));

        let shot = acquire
            .point(
                &state,
                &solids,
                &view(&ray, &camera),
                &CPlane::world(),
                None,
                &tol(),
            )
            .expect("the pointer is over the model");
        assert_eq!(shot.point(), corner, "the 2x radius captured it");
        assert_eq!(acquire.device_pixel_ratio(), 2.0, "the ratio survives");
    }

    /// A one-shot override **is** part of what makes two `Acquire`s equal:
    /// armed for a different next pick is armed differently. A clone, though,
    /// is the *settings* and not the pending pick — the same rule the memo
    /// follows, and for the same reason: the pick belongs to this one's
    /// pointer, not the copy's.
    #[test]
    fn the_oneshot_is_a_setting_and_a_clone_leaves_it_behind() {
        let mut armed = Acquire::new();
        armed.arm_oneshot(SnapKindSet::EMPTY.with(SnapKind::End));
        assert_ne!(armed, Acquire::new(), "armed for a different next pick");

        let copy = armed.clone();
        assert_eq!(
            copy.oneshot(),
            SnapKindSet::EMPTY,
            "a clone is the settings, not the pending pick"
        );
        assert_eq!(copy, Acquire::new());
    }

    /// `EMPTY` arms nothing: "no snap for one pick" is not an input this row
    /// accepts, exactly as [`SnapKindSet::EMPTY`] spells snapping-off only as
    /// a persistent state. Refusing it leaves a previous override armed rather
    /// than silently replacing it with nothing.
    #[test]
    fn an_empty_oneshot_arms_nothing() {
        let mut acquire = Acquire::new();
        acquire.arm_oneshot(SnapKindSet::EMPTY.with(SnapKind::End));
        acquire.arm_oneshot(SnapKindSet::EMPTY);
        assert_eq!(
            acquire.oneshot(),
            SnapKindSet::EMPTY.with(SnapKind::End),
            "the empty arm was refused, the End arm stands"
        );
    }

    /// A ray that runs along the construction plane meets it everywhere or
    /// nowhere, and there is no point to return. Reported, never substituted —
    /// the alternative is a point flying off to the horizon as the view goes
    /// edge-on, which reads as a bug in the tool rather than in the view.
    #[test]
    fn an_edge_on_ray_acquires_nothing() {
        let (state, solids) = box_topology();
        let mut camera = camera_on(DVec3::ZERO);
        // Looking along the plane: the eye is level with it and aimed across it.
        camera.set_standard_view(crate::camera::StandardView::Front);
        let aspect = WIDTH_PX / HEIGHT_PX;
        let ray = camera
            .ray_from_ndc(DVec2::ZERO, aspect)
            .expect("a usable ray");

        // A CPlane containing the view direction: the front view looks along +Y,
        // so a plane whose normal is +Y is seen edge-on.
        let edge_on = CPlane::from_normal(DVec3::ZERO, camera.forward().cross(DVec3::Z))
            .expect("a usable frame");
        let mut acquire = Acquire::new();
        acquire.set_snap_kinds(SnapKindSet::EMPTY);

        assert_eq!(
            acquire.point(
                &state,
                &solids,
                &view(&ray, &camera),
                &edge_on,
                None,
                &tol()
            ),
            None
        );
    }

    /// The plane behind the camera is not acquirable: under perspective the far
    /// side of the vanishing line solves to a negative `t`, and taking it would
    /// mirror the point to the opposite side of the model.
    #[test]
    fn a_plane_behind_the_pointer_acquires_nothing() {
        let (state, solids) = box_topology();
        let mut camera = camera_on(DVec3::ZERO);
        camera.set_projection(Projection::Perspective);
        let aspect = WIDTH_PX / HEIGHT_PX;
        let ray = camera
            .ray_from_ndc(DVec2::ZERO, aspect)
            .expect("a usable ray");
        // A plane parallel to the one through the target, but well behind the eye.
        let behind = CPlane::from_normal(camera.eye() - camera.forward() * 10.0, camera.forward())
            .expect("a usable frame");

        let mut acquire = Acquire::new();
        acquire.set_snap_kinds(SnapKindSet::EMPTY);
        assert_eq!(
            acquire.point(&state, &solids, &view(&ray, &camera), &behind, None, &tol()),
            None
        );
    }

    /// The y flip is real: the top of the viewport is `+1` in NDC and the bottom
    /// is `-1`, while pixels count the other way. Centre maps to the origin.
    #[test]
    fn pixels_to_ndc_flips_y_and_centres() {
        let centre = ndc_from_pixels(WIDTH_PX * 0.5, HEIGHT_PX * 0.5, WIDTH_PX, HEIGHT_PX)
            .expect("a real viewport");
        assert!(centre.abs_diff_eq(DVec2::ZERO, 1e-12));

        let top_left = ndc_from_pixels(0.0, 0.0, WIDTH_PX, HEIGHT_PX).expect("a real viewport");
        assert!(
            top_left.abs_diff_eq(DVec2::new(-1.0, 1.0), 1e-12),
            "{top_left}"
        );

        let bottom_right =
            ndc_from_pixels(WIDTH_PX, HEIGHT_PX, WIDTH_PX, HEIGHT_PX).expect("a real viewport");
        assert!(bottom_right.abs_diff_eq(DVec2::new(1.0, -1.0), 1e-12));
    }

    #[test]
    fn a_degenerate_viewport_has_no_coordinates() {
        assert_eq!(ndc_from_pixels(10.0, 10.0, 0.0, HEIGHT_PX), None);
        assert_eq!(ndc_from_pixels(10.0, 10.0, WIDTH_PX, 0.0), None);
        assert_eq!(ndc_from_pixels(f64::NAN, 10.0, WIDTH_PX, HEIGHT_PX), None);
    }

    /// The screen axes really face the screen: stepping along `right` moves the
    /// projection right, and along `up` moves it up. Asserted through
    /// `world_to_ndc` rather than against a hand-written matrix, so the test
    /// measures the property the marker needs rather than the derivation.
    #[test]
    fn the_screen_axes_face_the_screen() {
        let aspect = WIDTH_PX / HEIGHT_PX;
        for view in [
            crate::camera::StandardView::Top,
            crate::camera::StandardView::Front,
            crate::camera::StandardView::Iso,
        ] {
            let mut camera = camera_on(DVec3::new(1.0, 2.0, 0.5));
            camera.set_standard_view(view);
            let (right, up) = screen_axes(&camera).expect("a usable camera");

            let at = camera.target;
            let base = camera.world_to_ndc(at, aspect).expect("in view");
            let moved_right = camera.world_to_ndc(at + right, aspect).expect("in view");
            let moved_up = camera.world_to_ndc(at + up, aspect).expect("in view");

            assert!(moved_right.x > base.x, "{view:?}: right is rightwards");
            assert!(
                (moved_right.y - base.y).abs() < 1e-9,
                "{view:?}: right does not drift vertically"
            );
            assert!(moved_up.y > base.y, "{view:?}: up is upwards");
            assert!(
                (moved_up.x - base.x).abs() < 1e-9,
                "{view:?}: up does not drift horizontally"
            );
        }
    }

    /// The marker is a closed, planar square centred on the point: four equal
    /// sides, and the ring returns to where it started so a polyline producer
    /// draws all four.
    #[test]
    fn the_marker_is_a_closed_square_about_the_point() {
        let point = DVec3::new(3.0, -1.0, 2.0);
        let ring = marker_ring(point, 0.25, DVec3::X, DVec3::Y);

        assert_eq!(ring[0], ring[4], "closed");
        let centre = ring[..4].iter().copied().sum::<DVec3>() / 4.0;
        assert!(centre.abs_diff_eq(point, 1e-12), "centred: {centre}");
        for pair in ring.windows(2) {
            let side = (pair[1] - pair[0]).length();
            assert!(
                (side - 0.5).abs() < 1e-12,
                "every side is 2 x the half extent, got {side}"
            );
        }
    }

    // -- the device pixel ratio (`3.9`) ------------------------------------

    /// **The regression guard.** A ratio of 1.0 is the identity: screen and
    /// device pixels coincide, so the whole struct — radius included — is
    /// exactly what `new()` built. This is the 1x display, the configuration
    /// in which the original defect was invisible.
    #[test]
    fn a_device_pixel_ratio_of_one_changes_nothing() {
        let mut acquire = Acquire::new();
        acquire.set_device_pixel_ratio(1.0);
        assert_eq!(acquire, Acquire::new());
        assert_eq!(acquire.snap_radius_px(), Snapper::DEFAULT_RADIUS_PX);
    }

    /// The capture radius in device pixels is the screen-px setting times the
    /// ratio — pinned at 2x, the display the defect was measured on.
    #[test]
    fn the_capture_radius_scales_with_the_device_pixel_ratio() {
        let mut acquire = Acquire::new();
        acquire.set_device_pixel_ratio(2.0);
        assert_eq!(acquire.snap_radius_screen_px(), Snapper::DEFAULT_RADIUS_PX);
        assert_eq!(
            acquire.snap_radius_px(),
            Snapper::DEFAULT_RADIUS_PX * 2.0,
            "device-px radius is the screen-px setting scaled by the ratio"
        );
    }

    /// **The trap this row exists for**: `set_snap_kinds` rebuilds the
    /// [`Snapper`] from scratch, so a stored ratio must survive a kinds toggle
    /// — under the old bare `Snapper::new(kinds)` rebuild, one click on the
    /// snap bar silently reset a 2x radius to half its size.
    #[test]
    fn the_ratio_survives_a_kinds_toggle() {
        let mut acquire = Acquire::new();
        acquire.set_device_pixel_ratio(2.0);
        acquire.set_snap_kinds(SnapKindSet::EMPTY.with(SnapKind::End));

        assert_eq!(acquire.snap_kinds(), SnapKindSet::EMPTY.with(SnapKind::End));
        assert_eq!(acquire.device_pixel_ratio(), 2.0);
        assert_eq!(
            acquire.snap_radius_px(),
            Snapper::DEFAULT_RADIUS_PX * 2.0,
            "toggling a kind must not reset the scaled radius"
        );
    }

    // -- the band: what it states and what it is typed along (`1.9`, `1.10`) --

    /// The direction is the band, normalised: along it from the base, and of
    /// unit length whatever the delta measured.
    #[test]
    fn the_aim_direction_is_the_band_normalised() {
        let base = DVec3::new(1.0, 2.0, 3.0);
        let to = base + DVec3::new(0.0, 6.0, 0.0);
        let direction = aim_direction(base, to, &tol()).expect("six metres is a direction");

        assert!((direction.length() - 1.0).abs() <= 1e-15, "{direction}");
        assert!(
            direction.abs_diff_eq(DVec3::Y, 1e-15),
            "along the band: {direction}"
        );
        // And walking the typed distance along it lands on the band, which is
        // the whole use `command/session.rs` puts this to.
        assert!((base + direction * 6.0).abs_diff_eq(to, 1e-12));
    }

    /// A delta shorter than the tolerance has no direction to report. Refused
    /// rather than answered with a zero vector: the session turns this into a
    /// refusal that says what would supply a direction, and a zero vector would
    /// instead place the point exactly on the base.
    #[test]
    fn a_delta_below_tolerance_has_no_direction() {
        let base = DVec3::new(-4.0, 0.5, 2.0);
        let tol = tol();
        assert_eq!(aim_direction(base, base, &tol), None);
        assert_eq!(
            aim_direction(base, base + DVec3::X * (tol.linear() * 0.5), &tol),
            None
        );
        assert_eq!(
            aim_direction(base, base + DVec3::new(f64::NAN, 0.0, 0.0), &tol),
            None,
            "a non-finite delta has no direction either"
        );
        assert!(
            aim_direction(base, base + DVec3::X * (tol.linear() * 100.0), &tol).is_some(),
            "well clear of the band, it does"
        );
    }

    /// The angle is measured in the plane's XY from its X axis, counter-clockwise
    /// about its Z — the convention `Session::resolve_polar` builds `<45` with.
    /// Asserted on the axes, where the four answers are exact.
    #[test]
    fn the_plan_angle_runs_counter_clockwise_from_the_x_axis() {
        let from = DVec3::new(2.0, -1.0, 0.0);
        for (delta, degrees) in [
            (DVec3::X, 0.0),
            (DVec3::Y, 90.0),
            (-DVec3::X, 180.0),
            (-DVec3::Y, 270.0),
            (DVec3::new(1.0, 1.0, 0.0), 45.0),
        ] {
            let angle = plan_angle(from, from + delta, &tol()).expect("a real direction");
            assert!(
                (angle - degrees).abs() <= 1e-9,
                "{delta} should read {degrees}, got {angle}"
            );
        }
    }

    /// Height above the plane is not an angle: a point and its projection onto
    /// the plane read the same, which is what makes this the number `<45` means.
    /// The in-plane length is what the tolerance test sees, so a point straight
    /// up has no angle at all.
    #[test]
    fn the_plan_angle_ignores_height_and_folds_the_wrap() {
        let from = DVec3::ZERO;
        let flat = plan_angle(from, DVec3::new(1.0, 1.0, 0.0), &tol()).expect("a direction");
        let raised = plan_angle(from, DVec3::new(1.0, 1.0, 9.0), &tol()).expect("a direction");
        assert!((flat - raised).abs() <= 1e-12, "{flat} vs {raised}");

        assert_eq!(
            plan_angle(from, DVec3::new(0.0, 0.0, 5.0), &tol()),
            None,
            "straight up out of the plane is no direction in it"
        );

        // A hair below the X axis reads 0, not 360: `rem_euclid` rounds up to
        // its divisor for a tiny negative input, and the fold is what catches it.
        let just_below = plan_angle(from, DVec3::new(1.0, -1e-17, 0.0), &tol()).expect("along +X");
        assert!(just_below < 360.0, "{just_below}");
        assert!(just_below.abs() <= 1e-9, "{just_below}");
    }

    /// The readout is stated in the CPlane's frame and the display unit, and
    /// both conversions really happen: under a millimetre document a point one
    /// metre along the plane's X axis reads 1000, at the plane's own origin.
    #[test]
    fn the_readout_states_the_cplane_frame_in_the_display_unit() {
        let cplane = rotated();
        let base = cplane.to_world(DVec3::ZERO);
        let point = cplane.to_world(DVec3::new(1.0, 0.0, 0.0));

        let readout = Readout::measure(point, Some(base), &cplane, Unit::Millimetre, &tol());
        let position = readout.position();
        assert!(
            (position - DVec3::new(1000.0, 0.0, 0.0)).length() <= 1e-9,
            "CPlane-local millimetres: {position}"
        );
        assert!(
            (readout.distance().expect("a band") - 1000.0).abs() <= 1e-9,
            "the distance is in the display unit too"
        );
        assert!(
            (readout.angle().expect("a direction")).abs() <= 1e-9,
            "along the plane's own X axis is zero degrees"
        );
    }

    /// The distance is the band in three dimensions, which is the honest number
    /// for a line being drawn — a snap to something off the plane is exactly
    /// where it differs from the in-plane polar distance.
    #[test]
    fn the_readout_distance_is_the_band_in_three_dimensions() {
        let cplane = rotated();
        let base = cplane.to_world(DVec3::ZERO);
        let point = cplane.to_world(DVec3::new(3.0, 0.0, 4.0));

        let readout = Readout::measure(point, Some(base), &cplane, Unit::Metre, &tol());
        assert!(
            (readout.distance().expect("a band") - 5.0).abs() <= 1e-12,
            "3-4-5 out of the plane: {:?}",
            readout.distance()
        );
        assert!(
            readout.angle().expect("an in-plane direction").abs() <= 1e-9,
            "and the angle is still the projection's"
        );
    }

    /// The first pick of a command has no band, so there is nothing to measure:
    /// both derived numbers are absent rather than zero, which would read as a
    /// measurement that had been taken.
    #[test]
    fn a_readout_with_no_base_point_measures_nothing() {
        let readout = Readout::measure(
            DVec3::new(1.0, 2.0, 3.0),
            None,
            &CPlane::world(),
            Unit::Metre,
            &tol(),
        );
        assert_eq!(readout.position(), DVec3::new(1.0, 2.0, 3.0));
        assert_eq!(readout.distance(), None);
        assert_eq!(readout.angle(), None);
    }

    /// The typed readout states the frame the keyboard resolves against, and
    /// flags a survey coordinate — the one frame whose numbers sit in a
    /// different magnitude band from every other, and the case the status bar
    /// most needs to confirm in the numbers being typed (`1.9`'s reason).
    #[test]
    fn the_typed_readout_states_the_typed_frame() {
        assert_eq!(TypedReadout::typed(Frame::Cplane).frame(), Frame::Cplane);
        assert_eq!(TypedReadout::typed(Frame::World).frame(), Frame::World);
        assert!(!TypedReadout::typed(Frame::World).is_map());

        let map = TypedReadout::typed(Frame::Map);
        assert_eq!(map.frame(), Frame::Map);
        assert!(map.is_map(), "a survey coordinate is the case to flag");
    }

    /// A ratio that is not finite and positive is refused and the previous one
    /// kept: zero is "snapping off" wearing a different spelling, and NaN — an
    /// `undefined` that crossed the boundary as a number — would poison every
    /// distance comparison.
    #[test]
    fn an_unusable_ratio_is_refused() {
        let mut acquire = Acquire::new();
        acquire.set_device_pixel_ratio(2.0);
        for bad in [0.0, -1.5, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            acquire.set_device_pixel_ratio(bad);
            assert_eq!(acquire.device_pixel_ratio(), 2.0, "refused {bad}");
            assert_eq!(acquire.snap_radius_px(), Snapper::DEFAULT_RADIUS_PX * 2.0);
        }
    }

    /// **The defect, made executable.** The same pointer aim, the same
    /// geometry, one physical screen: a corner ~15 device px away is outside
    /// the default radius at ratio 1 — but on a 2x display those 15 device px
    /// are 7.5 screen px, well inside the ~10-screen-px feel the radius is
    /// tuned to, so with the ratio recorded the same aim snaps.
    #[test]
    fn a_hidpi_display_captures_the_same_screen_distance() {
        let (state, solids) = box_topology();
        let corner = DVec3::new(4.0, 4.0, 3.0);
        let camera = camera_on(DVec3::new(2.0, 2.0, 1.5));
        let ray = ray_at(&camera, corner, DVec2::new(15.0, 0.0));

        let mut acquire = Acquire::new();
        let missed = acquire
            .point(
                &state,
                &solids,
                &view(&ray, &camera),
                &CPlane::world(),
                None,
                &tol(),
            )
            .expect("the ray still meets the CPlane");
        assert!(
            !missed.is_snapped(),
            "at ratio 1, 15 device px is outside the 10 px radius"
        );

        acquire.set_device_pixel_ratio(2.0);
        let snapped = acquire
            .point(
                &state,
                &solids,
                &view(&ray, &camera),
                &CPlane::world(),
                None,
                &tol(),
            )
            .expect("the pointer is over the model");
        assert!(snapped.is_snapped(), "the same aim on a 2x display snaps");
        assert_eq!(snapped.point(), corner, "and to the corner exactly");
    }

    // -- place on terrain (`TOOL-141`): Project as a placement mode ---------

    /// A snapshot holding one terrain solid: the 3x3 pyramid grid over the
    /// unit square, resampled boundary on the grid lines — the shape F9d
    /// mints, small enough to aim a ray through by hand.
    fn terrain_snapshot() -> (Snapshot, Vec<SolidId>) {
        let mut topology = Topology::new();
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
            DVec2::ZERO,
            DVec2::new(0.5, 0.0),
            DVec2::new(1.0, 0.0),
            DVec2::new(1.0, 0.5),
            DVec2::new(1.0, 1.0),
            DVec2::new(0.5, 1.0),
            DVec2::new(0.0, 1.0),
            DVec2::new(0.0, 0.5),
        ];
        let solid = crate::kernel::ops::terrain::build_terrain_solid(
            &mut topology,
            &grid,
            &boundary,
            Some(-1.0),
            FeatureId::new(9),
            &tol(),
        )
        .expect("a valid terrain solid");
        (
            Snapshot {
                topology,
                ..Default::default()
            },
            vec![solid],
        )
    }

    /// A plan-view camera close above the terrain, and the vertical ray at
    /// `(x, y)` a pointer there casts. Close, so the pixel scale is large and
    /// a hand-computed "out of snap range" distance stays small.
    fn plan_ray(x: f64, y: f64) -> (OrbitCamera, Ray) {
        let mut camera = camera_on(DVec3::new(x, y, 0.5));
        camera.distance = 10.0;
        let ray = Ray::new(DVec3::new(x, y, 10.0), -DVec3::Z).expect("unit direction");
        (camera, ray)
    }

    fn project_on(acquire: &mut Acquire) {
        acquire.set_snap_kinds(SnapKindSet::EMPTY.with(SnapKind::Surface));
    }

    /// **The brief's done-condition, executable.** With the mode armed, a
    /// free click over sloped ground resolves to the terrain — a Box drawn by
    /// two such clicks starts on the ground, not inside the hill.
    #[test]
    fn with_the_mode_on_a_free_click_lands_on_the_ground() {
        let (state, solids) = terrain_snapshot();
        let mut acquire = Acquire::new();
        project_on(&mut acquire);
        let (camera, ray) = plan_ray(0.5, 0.5);
        let acquired = acquire
            .point(
                &state,
                &solids,
                &view(&ray, &camera),
                &CPlane::world(),
                None,
                &tol(),
            )
            .expect("the pointer is over the terrain");

        assert!(
            (acquired.point().z - 1.0).abs() < 1e-9,
            "the hilltop, not the CPlane's z = 0: {:?}",
            acquired.point()
        );
        assert_eq!(
            acquired.snap().map(|hit| hit.kind()),
            Some(SnapKind::Surface)
        );
    }

    /// **Bit-identical with it off** — the brief's other half. The same aim
    /// resolves to the CPlane point exactly as before this row existed.
    #[test]
    fn with_the_mode_off_the_cplane_answers_as_before() {
        let (state, solids) = terrain_snapshot();
        let (camera, ray) = plan_ray(0.5, 0.5);
        let acquired = Acquire::new()
            .point(
                &state,
                &solids,
                &view(&ray, &camera),
                &CPlane::world(),
                None,
                &tol(),
            )
            .expect("the pointer still meets the CPlane");
        assert!(
            !acquired.is_snapped(),
            "snapped to {:?}",
            acquired.snap().map(|hit| (hit.kind(), hit.point()))
        );
        assert_eq!(acquired.point(), DVec3::new(0.5, 0.5, 0.0));
    }

    /// **Project composes with the constraints** — the semantic that makes it
    /// a placement mode and not a drape. Ortho holds the footprint on the
    /// reference's axis, and the terrain answers its height *there*: the
    /// constrained footprint is kept, the surface's height is taken.
    #[test]
    fn the_footprint_is_the_constrained_picks_the_height_is_the_surfaces() {
        let (state, solids) = terrain_snapshot();
        let mut acquire = Acquire::new();
        project_on(&mut acquire);
        acquire.constraints_mut().set_ortho(true);
        let (camera, ray) = plan_ray(0.4, 0.5);
        let reference = DVec3::new(0.4, 0.2, 0.0);
        let acquired = acquire
            .point(
                &state,
                &solids,
                &view(&ray, &camera),
                &CPlane::world(),
                Some(reference),
                &tol(),
            )
            .expect("the pointer is over the terrain");

        // Ortho pulls the pick onto the reference's Y axis: x stays 0.4.
        assert!(
            (acquired.point().x - 0.4).abs() < 1e-9,
            "the axis held: {:?}",
            acquired.point()
        );
        // And the height is the terrain's at (0.4, 0.5): bilinear 0.8.
        assert!(
            (acquired.point().z - 0.8).abs() < 1e-9,
            "the terrain height at the constrained footprint: {:?}",
            acquired.point()
        );
    }

    /// Planar is the constraint that *moves* the footprint's height: the
    /// constrained point keeps the reference's height and the surface answers
    /// at that (x, y) — the composition is the same rule, not a second one.
    #[test]
    fn planar_still_lets_the_surface_answer_at_the_constrained_footprint() {
        let (state, solids) = terrain_snapshot();
        let mut acquire = Acquire::new();
        project_on(&mut acquire);
        acquire.constraints_mut().set_planar(true);
        let (camera, ray) = plan_ray(0.5, 0.25);
        let reference = DVec3::new(0.1, 0.1, 3.0);
        let acquired = acquire
            .point(
                &state,
                &solids,
                &view(&ray, &camera),
                &CPlane::world(),
                Some(reference),
                &tol(),
            )
            .expect("the pointer is over the terrain");

        // The terrain at (0.5, 0.25): bilinear 0.5 — not the reference's 3.0
        // and not the CPlane's 0. The surface answers where Planar put the
        // footprint.
        assert!(
            (acquired.point() - DVec3::new(0.5, 0.25, 0.5)).length() < 1e-9,
            "the surface's height at the Planar footprint: {:?}",
            acquired.point()
        );
    }

    /// Beside the surveyed tile the mode has nothing to project onto, and the
    /// CPlane answers — fail-closed, never a clamp to the boundary row.
    #[test]
    fn beside_the_tile_the_cplane_answers() {
        let (state, solids) = terrain_snapshot();
        let mut acquire = Acquire::new();
        project_on(&mut acquire);
        let (camera, ray) = plan_ray(3.0, 0.5);
        let acquired = acquire
            .point(
                &state,
                &solids,
                &view(&ray, &camera),
                &CPlane::world(),
                None,
                &tol(),
            )
            .expect("the pointer still meets the CPlane");
        assert!(!acquired.is_snapped());
        assert_eq!(acquired.point(), DVec3::new(3.0, 0.5, 0.0));
    }

    /// A geometry snap in range still outranks the surface: the mode changes
    /// where a *free* click lands, never what a corner means.
    #[test]
    fn a_corner_in_range_still_wins_over_the_terrain() {
        let (state, solids) = terrain_snapshot();
        let mut acquire = Acquire::new();
        acquire.set_snap_kinds(SnapKindSet::ALL);
        let (camera, ray) = plan_ray(0.0, 0.0);
        let acquired = acquire
            .point(
                &state,
                &solids,
                &view(&ray, &camera),
                &CPlane::world(),
                None,
                &tol(),
            )
            .expect("the pointer is over the corner");
        assert_eq!(
            acquired.snap().map(|hit| hit.kind()),
            Some(SnapKind::End),
            "the vertex snap outranks the surface"
        );
        assert_eq!(acquired.point(), DVec3::ZERO);
    }
}
