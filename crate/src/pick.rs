//! Ray/primitive intersection: Möller–Trumbore [`ray_triangle`] and a
//! [`ray_aabb`] broad phase. Owned by task `2.0`.
//!
//! Picking raycasts the tessellation first, then refines to the exact surface
//! via `ParametricSurface`.
//!
//! # The pick-accuracy contract (`TOOL-185`)
//!
//! **The mesh a pick ray meets can be a STRIDED display mesh** (`TOOL-182`):
//! [`PickMesh::from_grid`] retains the same kept-sample walk the upload draws,
//! so a hit point lies on the *strided* bilinear patch between kept samples —
//! a point the exact surface does not contain, off it vertically by at most
//! [`heightfield_stride_error_bound`] for that grid and stride (metres at
//! stride 64 on real terrain). The contract that number arms is:
//!
//! 1. A strided hit is accurate **to the surface on screen** — the strided
//!    mesh is the displayed mesh, so what is picked is exactly what is seen —
//!    and to the exact heightfield surface within the stride error bound.
//! 2. **Identity and camera consumers may use the raw hit.** `object_at`
//!    (`wasm_api/pointer.rs`) keeps only which object answered; `zoom_anchor`
//!    (`wasm_api/view.rs`) spends the point on camera feel — a metres-off
//!    anchor degrades a zoom, it lies about no model geometry.
//! 3. **Model-space acquisition MUST refine.** Anything that turns the click
//!    into model geometry — a snap, an anchor a command reads, command input —
//!    may not take a raw strided hit: it goes through the exact surface path,
//!    `Heightfield::search_nearest_parameter` / `Heightfield::refine_cell`, or
//!    the `TOOL-141` pattern that never reads the pick hit at all and
//!    raycasts the face AABB into `surface.subs(uv)` (`snap.rs`'s
//!    `SnapKind::Surface`). The machinery exists, is tolerance-explicit and
//!    pure f64; the rule is that no acquisition path bypasses it.
//! 4. **The bound is exposed, not assumed.** A consumer that must decide
//!    whether refinement is worth it reads
//!    [`heightfield_stride_error_bound`](crate::kernel::tess::heightfield_stride_error_bound)
//!    for the grid and stride in hand rather than re-deriving one.
//!
//! This is also the seam the type docs below name: a producer that fills a
//! [`PickMesh`] from the kernel rather than from `MeshData` — exact pick
//! without an exact display — reads this contract for the accuracy it must
//! deliver.
//!
//! **Everything here is f64** (`AGENTS.md` invariant 2). The mesh this
//! eventually runs against is f32 vertex data resident on the GPU, so the
//! caller widens each triangle to f64 (and adds back the model-origin offset,
//! invariant 3) before calling in. Narrowing the *ray* to f32 instead would be
//! the cheaper-looking mistake: `t` feeds snapping and gumball drags, which
//! compare against kernel geometry that is f64 throughout, and D8 bounds model
//! coordinates to ~1e4 m where f32 resolves only ~1e-3 m — a hundred times
//! coarser than `Tolerance::DEFAULT_JOIN`.
//!
//! Both *intersection* entry points return `Option`, matching `ray_from_ndc` /
//! `world_to_ndc`: a miss and a degenerate input are the same answer to a caller
//! that is looking for the nearest hit, and neither has a sentinel that cannot
//! also be a legitimate result.
//!
//! # Proximity, and why it is total where intersection is partial
//!
//! [`ray_point_distance`], [`point_segment_nearest`] and [`ray_segment_nearest`]
//! answer *how near*, not *whether*, and so return no `Option`. A non-empty
//! segment always has a nearest point — a collapsed one included, where it is
//! the point — so there is no case for `None` to report, and adding one would
//! only push an `.expect()` into every caller. That is the distinction, not an
//! inconsistency: the four routines above cannot say where a ray met a triangle
//! it missed.
//!
//! They live here because `gumball.rs` and `snap.rs` held a copy each (task
//! `3.0a`). The duplication was deliberate — `3.0` owned one file and
//! `gumball.rs` belongs to `4.0` — but both copies feed a distance that a pick
//! radius is compared against, so a correction applied to one and not the other
//! makes the gumball and the snapper disagree about how far the pointer is from
//! the same segment.
//!
//! # Retained geometry and the scene walk (`2.2`)
//!
//! [`PickMesh`] is the CPU copy of an uploaded mesh, [`ray_mesh`] finds the
//! nearest triangle in one, [`ray_mesh_placed`] does it for a *placed* instance,
//! and [`raycast`] walks a whole scene to the nearest [`ObjectId`].
//!
//! **All four are here rather than in `scene.rs`, and that is the point of the
//! task.** `lib.rs` gates `mod scene` to `wasm32` and `cargo check` does not
//! compile `#[cfg(test)]` at all (D39/D40), so an intersection loop written
//! there would be asserted on by nothing. What `scene.rs` keeps is the part that
//! genuinely names the GPU: build a [`PickMesh`] beside the vertex buffer, and
//! hand this module an iterator over the objects a frame would draw.
//!
//! # Curves are picked too, and not the same way (`2.9`)
//!
//! [`raycast_curves`] answers with a [`CurveHit`] over drawn curves, and the
//! difference from [`raycast`] is not an implementation detail: a ray does not
//! *meet* a one-dimensional curve, so there is no intersection to report and no
//! `t` to rank by. What decides a curve pick is how near the pointer passed, in
//! **pixels** — the same screen-space rule `snap.rs` ranks by, and for the same
//! reason (a click is a fixed number of pixels wide however far away the
//! geometry is). The scale arrives as a closure so this module still knows
//! nothing about cameras; the whole ranking is written out at
//! [`raycast_curves`].
//!
//! # A per-triangle broad phase, remembered between picks (`TOOL-123`)
//!
//! [`ray_mesh_within`] walks **every** triangle of every mesh the ray's box
//! gate passes, so a click — and the gumball hover, which re-picks on every
//! pointer move (`wasm_api/pointer.rs`) — costs O(total scene triangles).
//! [`PickBoundsCache`] is the same answer `snap.rs`'s `ShellBoundsCache`
//! (`PERF-7`, measured 177.4 µs -> 7.3 µs at 200 solids) gives one level up:
//! a flat, instance-keyed `Vec` of per-triangle boxes, culled with the
//! existing [`ray_aabb`] before the narrow phase. The box of a triangle never
//! changes — a [`PickMesh`] is immutable once built — so the cache is filled
//! once and `sync`'d by the caller whenever it swaps the mesh it queries (the
//! scene re-uploads meshes when the model changes). What the swap is keyed on
//! is the mesh's **instance stamp** (`TOOL-177`), not its triangle count: a
//! re-upload at one count is two meshes the count cannot tell apart, and
//! `IDEA-221`'s blind spot — a stamp that cannot see instance replacement —
//! is closed here by issuing every `PickMesh` its own stamp at construction,
//! exactly as `Topology::instance_stamp` does (`TOOL-125`).
//!
//! **It decides which triangles to test, never what a test produces** — the
//! narrow phase still runs [`ray_triangle`] on every triangle the cull
//! admits, in source order, with the same `nearest` bound the uncached walk
//! maintains. The cull's boxes come from the same three points the walk
//! tests, so both admit *exactly* the same set: the answer is bit-identical,
//! ties included, and the only observable difference is the count of
//! narrow-phase evaluations ([`triangle_tests_taken`]).
//!
//! [`raycast_cached`] is the cache-taking twin of [`raycast`], the way
//! `Snapper::snap_cached` twins `Snapper::snap`: [`raycast`]'s signature is
//! untouched, so `wasm_api/pointer.rs` needs no change, and the scene grows
//! a cache field beside its meshes when a caller wants one. A per-mesh index
//! (grid or BVH) is *not* built — the `ShellBoundsCache` shape is the sized
//! answer at this repo's object counts, and its flat `Vec` is what a later
//! index slots behind (D12: curved tessellation, Phase 6, is the named
//! arrival that multiplies triangle counts).
//!
//! # A rectangle picks many at once (`2.12`)
//!
//! [`ScreenRect`] and [`MarqueeMode`] are the marquee: the drag D60 reserved,
//! left-to-right taking what is wholly enclosed and right-to-left taking
//! anything touched. [`marquee_points`] runs it over objects (their projected
//! extents) and [`marquee_segments`] over linework (its projected segments).
//!
//! **Screen space, and therefore a projection the caller supplies** — the same
//! closure discipline [`raycast_curves`] uses for its pixel scale, and for the
//! same reason: a marquee is a rectangle on a screen, so the rule is written in
//! pixels, while the camera that maps world points into them stays in the
//! wasm-gated module that owns it. What lives here is every decision — inclusive
//! edges, what an unprojectable point means, which direction is which — because
//! that module compiles no test (D40).

use crate::camera::Ray;
use crate::geometry::objects::{ObjectId, RenderPlacement};
use crate::geometry::MeshData;
use crate::kernel::tol::Tolerance;
use glam::{DVec2, DVec3, Vec3};
use std::cell::Cell;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};

thread_local! {
    /// Triangle narrow-phase tests run so far — see
    /// [`triangle_tests_taken`] for what this is for and why it is a
    /// thread-local counter rather than a parameter.
    static TRIANGLE_TESTS: Cell<u64> = const { Cell::new(0) };
}

/// Triangle narrow-phase tests run since the process started.
///
/// **This is a test hook, not telemetry.** The per-triangle broad phase
/// ([`PickBoundsCache`]) must leave every answer bit-identical to the
/// uncached walk, so its tests assert the *number of narrow-phase
/// evaluations* — the one observable that distinguishes "the cull ran" from
/// "the walk was skipped and the right answer returned anyway". A counter
/// threaded through the call chain would put a parameter on every public
/// entry point for the sake of its tests; a thread-local keeps the hook out
/// of the signature and is exact in the test binary, which runs one test per
/// thread. Production code never reads it.
pub fn triangle_tests_taken() -> u64 {
    TRIANGLE_TESTS.with(Cell::get)
}

/// Where a ray met a triangle.
///
/// Fields are private and read through accessors, so a later task can add one
/// (the hit surface normal, the source triangle index) without breaking every
/// construction site — there are none outside [`ray_triangle`].
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct TriangleHit {
    t: f64,
    u: f64,
    v: f64,
    front_facing: bool,
}

impl TriangleHit {
    /// Distance along the ray, in metres — `direction` is unit length by the
    /// [`Ray`] invariant, which is what makes `t` comparable across candidates
    /// of different sizes and at different depths.
    pub const fn t(&self) -> f64 {
        self.t
    }

    /// Barycentric weight of `b`, in `[0, 1]`.
    pub const fn u(&self) -> f64 {
        self.u
    }

    /// Barycentric weight of `c`, in `[0, 1]`.
    pub const fn v(&self) -> f64 {
        self.v
    }

    /// Barycentric weight of `a`: `1 - u - v`.
    ///
    /// Phase 2 needs these to fall from a face hit to a *sub-object* hit — a
    /// weight near 1 means the click was on that vertex, a weight near 0 means
    /// it was on the opposite edge — so they are part of the result rather than
    /// something the caller re-derives by solving the same system again.
    pub fn w(&self) -> f64 {
        1.0 - self.u - self.v
    }

    /// True when the ray struck the side the counter-clockwise winding normal
    /// `(b - a) x (c - a)` points out of.
    ///
    /// **Back faces are hits.** An architectural model is routinely viewed from
    /// *inside* — standing in a room, every wall, floor and ceiling around you
    /// presents its back face — so culling them here would make the interior of
    /// every building unpickable. The caller decides what to do with that;
    /// this flag is reported because the sign of the determinant is free here
    /// and re-deriving it costs the caller a cross product and a dot product it
    /// has otherwise no reason to compute.
    pub const fn front_facing(&self) -> bool {
        self.front_facing
    }

    /// The same hit, re-expressed in a space related to this one by an affine
    /// map: `t` rescaled to the other space's metres, and the reported side
    /// flipped when the map reverses orientation.
    ///
    /// Private, and the only way a `TriangleHit` is built outside
    /// [`ray_triangle`] — [`ray_mesh_placed`] is the caller and the reasoning is
    /// there. `u` and `v` are carried through untouched because barycentric
    /// coordinates are affine invariants: the hit is at the same point of the
    /// same triangle whichever space it is named in.
    const fn remapped(self, t: f64, flip_facing: bool) -> Self {
        Self {
            t,
            u: self.u,
            v: self.v,
            // `!=` is xor on bools: an orientation-reversing map turns the front
            // of a triangle into its back.
            front_facing: self.front_facing != flip_facing,
        }
    }

    /// The same hit at a different `t`, facing unchanged — the rescale the
    /// grid pick walk (`TOOL-226`, `ray_heightfield_grid`) needs when its
    /// local ray advances one grid metre per unit `t` but the caller ranks
    /// in model metres. The facing does not flip: a heightfield's object
    /// placement is never a mirror (the kernel's own
    /// `Heightfield::try_transform_grid` refuses one), so there is no
    /// orientation to re-derive — unlike [`remapped`], which serves the
    /// general affine placement of a flat mesh.
    ///
    /// Pub for the scene adapter, which is the walk's only caller; the
    /// barycentric coordinates are affine invariants, exactly as
    /// [`remapped`] states, so they carry through untouched.
    pub const fn remapped_for_grid(self, t: f64) -> Self {
        Self {
            t,
            u: self.u,
            v: self.v,
            front_facing: self.front_facing,
        }
    }
}

/// Möller–Trumbore ray/triangle intersection.
///
/// `a`, `b`, `c` wind counter-clockwise seen from the front. Returns the
/// nearest (only) intersection at `t >= 0`, or `None` for a miss, a triangle
/// the ray is edge-on to, a degenerate triangle, or a hit behind the origin.
///
/// Three decisions worth keeping:
///
/// **The edge-on test is `|d . n_hat| <= angular`, not `|det| < EPSILON`.** The
/// textbook determinant is `det = -d . n` where `n = (b - a) x (c - a)`, so it
/// carries the triangle's area: `|det| = 2 * area * |sin(ray, plane)|`, in m².
/// Comparing that to an absolute constant does not test one angle — it tests
/// `eps / (2 * area)`, a *different* angle for every triangle, and the spread is
/// the spread of sizes in the model. With the usual `1e-8`: a triangle of a
/// 10 m x 3 m wall panel is called edge-on below ~3e-10 rad, while a face a
/// millimetre on a side — the end of a glazing bead, the cap of a mullion — is
/// called edge-on below 1e-2 rad, which is 0.57°. Seven orders apart, straddling
/// `Tolerance::DEFAULT_ANGULAR` in both directions, and neither is the tolerance
/// the caller passed: the constant is stricter than asked on the large triangle
/// and loose enough on the small one to swallow hits a user can see. Past about
/// 1e-4 m on a side the implied threshold reaches 1 and the triangle is edge-on
/// from every direction, i.e. unpickable outright — *that* end is defensive, but
/// the silent rescaling above it is the live case.
///
/// Dividing by `|n|` leaves `|d . n_hat|`, which is the sine of the angle
/// between the ray and the plane: dimensionless, scale-free, and comparable
/// against `Tolerance::angular` — the tolerance whose job that is. This mirrors
/// `tol::sin_angle_between`'s reason for normalising before the cross product.
///
/// Tessellation is **not** where the small triangles come from, whatever an
/// earlier version of this comment said: a curved edge is chorded at
/// [`ChordBudget`](crate::kernel::tess::ChordBudget) (**D47**), 1 mm of sagitta,
/// which is 18 chords of ~87 mm on a 1 m quarter-arc and 4 of ~20 mm on the
/// quadrant of a 50 mm fillet — centimetres, not slivers; and before that
/// (`0.5b`) a curved edge did not tessellate at all, so it never was. The
/// argument above rests on the arithmetic and on face sizes the model already
/// carries, not on that example. Finding the example false is therefore not a
/// reason to put a constant back.
///
/// **Barycentric bounds are inclusive**, so a ray through the seam between two
/// triangles hits both rather than neither, and picking's nearest-`t` choice
/// resolves the tie. Möller–Trumbore is not watertight — float error can still
/// open a crack along a shared edge — but a crack is orders of magnitude
/// narrower than the pixel radius a click carries, and the exact-surface refine
/// step is what decides the final answer. A watertight formulation (Woop et
/// al.) is a different algorithm and is not needed to resolve a mouse click.
///
/// **`t >= 0` is exact, not tolerant.** Orthographic ray origins sit at
/// `-z_far`, far behind the model (see `OrbitCamera::ray_from_ndc`), and
/// perspective origins sit on the near plane; in both cases everything pickable
/// is strictly ahead, so widening the test would only admit geometry behind the
/// viewer.
pub fn ray_triangle(
    ray: &Ray,
    a: DVec3,
    b: DVec3,
    c: DVec3,
    tol: &Tolerance,
) -> Option<TriangleHit> {
    TRIANGLE_TESTS.with(|tests| tests.set(tests.get() + 1));
    if !a.is_finite() || !b.is_finite() || !c.is_finite() {
        return None;
    }

    let edge1 = b - a;
    let edge2 = c - a;

    // `|normal|` is twice the triangle's area, and is the scale the
    // determinant below is measured against.
    let twice_area = edge1.cross(edge2).length();
    if !twice_area.is_finite() || twice_area <= 0.0 {
        // A zero-area triangle has no front, no back and no interior to hit.
        // The finiteness test leads so a NaN — reachable, since a cross product
        // of finite vectors can overflow and cancel to one — is also refused;
        // `<=` alone would silently accept it.
        return None;
    }

    let pvec = ray.direction().cross(edge2);
    let det = edge1.dot(pvec);
    if !det.is_finite() {
        return None;
    }
    // det == -d . n, so |det| / twice_area == |d . n_hat| == sin(ray, plane).
    // Multiplied out rather than divided so a subnormal area cannot inflate the
    // ratio to infinity.
    if det.abs() <= tol.angular() * twice_area {
        return None;
    }

    let inv_det = 1.0 / det;
    let tvec = ray.origin() - a;

    let u = tvec.dot(pvec) * inv_det;
    // NaN fails this, as it must: an unordered barycentric is not inside.
    if !(0.0..=1.0).contains(&u) {
        return None;
    }

    let qvec = tvec.cross(edge1);
    let v = ray.direction().dot(qvec) * inv_det;
    if !(0.0..=1.0).contains(&v) || u + v > 1.0 {
        return None;
    }

    let t = edge2.dot(qvec) * inv_det;
    // A hit at infinite distance is not a hit, and a NaN parameter is not a
    // position; both fail the finiteness test rather than the ordering one.
    if !t.is_finite() || t < 0.0 {
        return None;
    }

    Some(TriangleHit {
        t,
        u,
        v,
        // det > 0 means d . n < 0: the ray runs against the outward normal.
        front_facing: det > 0.0,
    })
}

/// An axis-aligned bounding box in world space, `min <= max` on every axis.
///
/// Private fields and a checked constructor, like [`Tolerance`] and [`Ray`]:
/// an inverted box is not a small box, it is a box that reports *every* ray as
/// a miss, and a broad phase that silently drops candidates is the hardest kind
/// of picking bug to see.
///
/// **It stays in `pick.rs`, decided by `3.0a` rather than inherited.** `2.0`
/// left it here "for now" and named a second consumer as the trigger to move
/// it; that consumer has arrived (`Gumball::at_bounds_centre`). It *imports*
/// rather than copies, which is the thing `2.0`'s note was actually guarding
/// against, and the reasoning is in `PLAN.md`'s `3.0a` section — read it before
/// moving the type, not this line alone.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct Aabb {
    min: DVec3,
    max: DVec3,
}

impl Aabb {
    /// Checked constructor. `None` unless both corners are finite and `min` is
    /// componentwise `<= max`. A box with zero extent on an axis is allowed —
    /// a flat floor slab, a footprint polyline, a single vertex — and behaves
    /// as the degenerate slab it is.
    pub fn new(min: DVec3, max: DVec3) -> Option<Self> {
        if !min.is_finite() || !max.is_finite() {
            return None;
        }
        (min.x <= max.x && min.y <= max.y && min.z <= max.z).then_some(Self { min, max })
    }

    /// Tightest box containing every point, or `None` if the iterator is empty
    /// or yields a non-finite point.
    pub fn from_points(points: impl IntoIterator<Item = DVec3>) -> Option<Self> {
        let mut points = points.into_iter();
        let first = points.next()?;
        if !first.is_finite() {
            return None;
        }
        let (mut min, mut max) = (first, first);
        for p in points {
            if !p.is_finite() {
                return None;
            }
            min = min.min(p);
            max = max.max(p);
        }
        Some(Self { min, max })
    }

    pub const fn min(&self) -> DVec3 {
        self.min
    }

    pub const fn max(&self) -> DVec3 {
        self.max
    }

    /// Inclusive on the boundary, matching [`ray_aabb`]: a point on a face is
    /// in the box.
    pub fn contains_point(&self, p: DVec3) -> bool {
        p.cmpge(self.min).all() && p.cmple(self.max).all()
    }
}

/// The span of a ray that lies inside a box.
///
/// Private fields for the same reason as [`TriangleHit`].
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct AabbHit {
    t_enter: f64,
    t_exit: f64,
}

impl AabbHit {
    /// Distance to the first point inside the box, in metres. Always `>= 0`:
    /// the intersection is taken against the *ray*, not its infinite carrier,
    /// so an origin inside the box reports `0.0`.
    pub const fn t_enter(&self) -> f64 {
        self.t_enter
    }

    /// Distance to the last point inside the box. Always `>= t_enter()`.
    pub const fn t_exit(&self) -> f64 {
        self.t_exit
    }
}

/// Slab-method ray/box intersection: the broad phase that keeps picking from
/// running [`ray_triangle`] over every triangle in the document.
///
/// Returns the span of the ray inside the box, or `None` if it misses or the
/// box is entirely behind the origin. `t_enter()` is what candidates are
/// ordered by, and what prunes them: once a triangle hit at `t` is in hand,
/// every box whose `t_enter` exceeds it can be skipped whole.
///
/// **The test is inclusive and therefore conservative** — a ray grazing a face
/// or an edge is a hit. That direction is the safe one and the only correct
/// one for a broad phase: a false positive costs one narrow-phase test, a false
/// negative makes a face silently unpickable. It is also why the zero-direction
/// axis is handled explicitly rather than by the branchless `1/0 -> inf` trick,
/// which computes `0 * inf = NaN` for a ray lying exactly in a slab's boundary
/// plane and — depending on which way the NaN is swallowed by `min`/`max` —
/// drops precisely the axis-aligned rays that a top or front view produces all
/// day.
///
/// **No `Tolerance` argument.** The slab arithmetic has no comparison that a
/// tolerance would soften; what a caller actually wants is a box widened by the
/// click radius, and that is a *screen*-space quantity needing the camera
/// (`pixels_per_metre_at`) which this module deliberately does not know about.
/// Callers expand the [`Aabb`] before calling in.
pub fn ray_aabb(ray: &Ray, aabb: &Aabb) -> Option<AabbHit> {
    let (origin, direction) = (ray.origin(), ray.direction());
    let mut t_enter = 0.0_f64;
    let mut t_exit = f64::INFINITY;

    for axis in 0..3 {
        let (o, d) = (origin[axis], direction[axis]);
        let (lo, hi) = (aabb.min[axis], aabb.max[axis]);

        if d == 0.0 {
            // The ray never moves along this axis, so the slab either contains
            // it for all t or for none. Inclusive: lying in the boundary plane
            // counts as inside.
            if o < lo || o > hi {
                return None;
            }
            continue;
        }

        // Both finite: `direction` is unit length, so |d| <= 1, and a very
        // small |d| yields a very distant — but correctly ordered — crossing.
        let (near, far) = if d > 0.0 {
            ((lo - o) / d, (hi - o) / d)
        } else {
            ((hi - o) / d, (lo - o) / d)
        };
        t_enter = t_enter.max(near);
        t_exit = t_exit.min(far);
        if t_enter > t_exit {
            return None;
        }
    }

    Some(AabbHit { t_enter, t_exit })
}

/// Distance from a ray to a point, in metres.
///
/// The ray is a half-line, so a point behind the origin is measured from the
/// origin — the same discipline as [`ray_aabb`]'s `t_enter` clamped to 0, and
/// for the same reason: there is no negative part of a ray to measure against.
pub fn ray_point_distance(ray: &Ray, point: DVec3) -> f64 {
    let t = (point - ray.origin()).dot(ray.direction()).max(0.0);
    (ray.at(t) - point).length()
}

/// Distance from a point to segment `a`-`b`, and the closest point on it.
///
/// A segment collapsed to a point answers with `a`, which is the whole segment.
pub fn point_segment_nearest(point: DVec3, a: DVec3, b: DVec3) -> (f64, DVec3) {
    let edge = b - a;
    let length_squared = edge.length_squared();
    let s = if length_squared > 0.0 {
        ((point - a).dot(edge) / length_squared).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let closest = a + edge * s;
    ((point - closest).length(), closest)
}

/// Distance between a ray (half-line) and segment `a`-`b`, and the closest point
/// **on the segment**.
///
/// Exact, not sampled. The objective is a convex quadratic over
/// `{t >= 0} x {s in [0, 1]}`, so either the unconstrained solution is feasible
/// or the minimum lies on the boundary, whose three edges each reduce to a 1D
/// clamped projection. Skew segments make the closest pair interior to both, so
/// the endpoint-only shortcut a `min` over vertices would take is wrong here —
/// and it is wrong in the direction that makes a handle silently unpickable.
///
/// **Both quantities are returned, and that is what lets one routine serve two
/// callers.** `Gumball::hit_test` ranks handles by the distance and then draws
/// the point; `Snapper`'s `Near` wants the point on the curve and lets its own
/// pixel ranking supply the comparison. Returning only the distance would force
/// `snap.rs` to re-derive the point and reintroduce this duplication one level
/// down; returning only the point would do the same to `gumball.rs`. Neither
/// caller's clamp lives here — a pick radius is a screen-space quantity, and
/// this module stays camera-free (see [`ray_aabb`]).
pub fn ray_segment_nearest(ray: &Ray, a: DVec3, b: DVec3) -> (f64, DVec3) {
    let (origin, direction) = (ray.origin(), ray.direction());
    let edge = b - a;
    let edge_squared = edge.length_squared();
    let along = direction.dot(edge);
    // |edge|^2 - (d . edge)^2 == |edge|^2 sin^2(d, edge): zero when the segment
    // is parallel to the ray or has collapsed to a point.
    let denominator = edge_squared - along * along;
    let offset = origin - a;

    if denominator > 0.0 {
        let s = (offset.dot(edge) - offset.dot(direction) * along) / denominator;
        let t = s * along - offset.dot(direction);
        if (0.0..=1.0).contains(&s) && t >= 0.0 {
            let closest = a + edge * s;
            return ((ray.at(t) - closest).length(), closest);
        }
    }

    // Boundary: the ray against each endpoint, and the ray's own origin against
    // the segment.
    let mut best = (ray_point_distance(ray, a), a);
    for candidate in [
        (ray_point_distance(ray, b), b),
        point_segment_nearest(origin, a, b),
    ] {
        if candidate.0 < best.0 {
            best = candidate;
        }
    }
    best
}

/// The CPU copy of an uploaded mesh, kept so that picking has geometry to run
/// against: positions and triangles, and nothing else.
///
/// # Why a copy at all
///
/// The uploaded buffers cannot answer. `GpuMesh::upload` creates both with
/// `VERTEX` / `INDEX` usage only, so reading one back needs `COPY_SRC`, a
/// staging buffer and an async map — per pick, across the JS boundary, against
/// invariant 6. The `&MeshData` it was handed is dropped at the end of
/// `Scene::upload_mesh`. So the choice is to retain a copy or to re-tessellate the
/// solid on every click; retaining is what makes picking agree with what is on
/// screen *by construction*, because both are built from one `&MeshData` in one
/// statement and replaced together when the mesh is re-uploaded.
///
/// # Positions and indices, not a `MeshData` clone
///
/// Normals and vertex colours are for shading and picking never reads them, so
/// a clone would retain 24 of every 36 bytes for nothing.
///
/// # f64, though it was widened from f32
///
/// No precision is recovered — the values arrive already quantised by the
/// vertex buffer — but invariant 2 says model coordinates are not *stored* as
/// f32, and this is kernel-side geometry that only f64 math consumes. Widening
/// once here also keeps it out of the inner loop. The extension it leaves room
/// for is named in this module's header and in `0.5c`: picking refines a
/// tessellation hit to the exact surface, and the exact surface is f64
/// throughout, so a producer that fills a `PickMesh` from the kernel rather than
/// from `MeshData` needs no change to this type (D12).
///
/// # Accuracy (`TOOL-185`)
///
/// A hit on this mesh is accurate to **this** surface exactly — and when the
/// mesh is a strided display walk (`TOOL-182`), that surface is the strided
/// bilinear patch, not the exact heightfield, with the gap bounded by
/// [`heightfield_stride_error_bound`](crate::kernel::tess::heightfield_stride_error_bound).
/// Who may spend the raw hit and who must refine through
/// `Heightfield::search_nearest_parameter` / `refine_cell` or the `TOOL-141`
/// `subs()` pattern is the module-header contract; the bound itself is pub
/// and exposed there so a consumer can price the decision instead of guessing.
///
/// # Space
///
/// Mesh-local, i.e. whatever space its vertex buffer is in — **render** space
/// today, since `tess.rs` subtracts the render origin before upload and objects
/// are placed with [`RenderPlacement`]. `PickMesh` itself names no space; the
/// contract is only that a ray and a placement handed to [`raycast`] are in the
/// same one as each other. That is why the offset cannot go stale here the way
/// `PLAN.md` warned it could: nothing in this type is expressed relative to an
/// origin it did not come packaged with.
///
/// # Identity, for cache keys (`TOOL-177`)
///
/// A `PickMesh` is immutable once built, so one **instance stamp** per value
/// is all the identity a cache needs: two meshes alive at different times — or
/// at the same time — never share one, whatever their contents. It is drawn
/// once at construction from a process-global monotonic source (the
/// `Topology::instance_stamp` pattern, `TOOL-125`), and [`Clone`] draws a
/// fresh one for the copy, so a cache can tell an instance swap at equal
/// triangle count apart from the mesh it already holds. Provenance, not
/// content — [`PartialEq`] ignores it (two meshes with the same triangles
/// still compare equal), and nothing persists it.
#[derive(Debug)]
pub struct PickMesh {
    positions: Vec<DVec3>,
    /// Kept as whole triples so a triangle's index is its index in the source
    /// index buffer — see [`PickMesh::triangle`].
    triangles: Vec<[u32; 3]>,
    /// Local-space bounds, the broad phase for this mesh. `None` for an empty
    /// mesh, and for one holding a non-finite position — in which case
    /// [`ray_mesh`] tests every triangle rather than dropping the mesh, since
    /// one bad vertex does not make the other triangles unpickable.
    bounds: Option<Aabb>,
    /// Issued once at construction; see the type docs. `Clone` and `PartialEq`
    /// are hand-written: a clone is a new instance, and equality is content.
    instance_stamp: u64,
}

impl Clone for PickMesh {
    fn clone(&self) -> Self {
        Self {
            positions: self.positions.clone(),
            triangles: self.triangles.clone(),
            bounds: self.bounds,
            // A new instance gets a new stamp — see `Topology`'s `Clone`.
            instance_stamp: next_instance_stamp(),
        }
    }
}

impl Default for PickMesh {
    fn default() -> Self {
        Self::new([], &[])
    }
}

impl PartialEq for PickMesh {
    fn eq(&self, other: &Self) -> bool {
        self.positions == other.positions
            && self.triangles == other.triangles
            && self.bounds == other.bounds
    }
}

/// The source [`PickMesh`] instance stamps are drawn from. Process-global and
/// monotonic, so two stamps are equal only by wraparound — at one allocation
/// per nanosecond a `u64` takes 584 years to wrap, and a wrap costs one
/// needless rebuild rather than a wrong cache hit (the same arithmetic
/// `Topology::instance_stamp`'s source carries, `TOOL-125`).
static NEXT_INSTANCE_STAMP: AtomicU64 = AtomicU64::new(1);

fn next_instance_stamp() -> u64 {
    NEXT_INSTANCE_STAMP.fetch_add(1, Ordering::Relaxed)
}

impl PickMesh {
    /// Retain positions and an index buffer.
    ///
    /// Indices are **not** validated here. A triple naming a vertex that does
    /// not exist is skipped at intersection time instead, so that dropping it
    /// cannot renumber the triangles after it — the index is a key (see
    /// [`PickMesh::triangle`]), and a key that shifts depending on the data is
    /// not a key. A trailing partial triple is ignored.
    pub fn new(positions: impl IntoIterator<Item = DVec3>, indices: &[u32]) -> Self {
        let positions: Vec<DVec3> = positions.into_iter().collect();
        Self {
            bounds: Aabb::from_points(positions.iter().copied()),
            triangles: indices
                .chunks_exact(3)
                .map(|t| [t[0], t[1], t[2]])
                .collect(),
            positions,
            instance_stamp: next_instance_stamp(),
        }
    }

    /// Retain the pickable half of a mesh on its way to the GPU.
    ///
    /// Constructed here rather than as a `MeshData` method because
    /// `geometry/mod.rs` belongs to `0.8` and `2.2` may not edit it.
    pub fn from_mesh(mesh: &MeshData) -> Self {
        Self::new(
            mesh.vertices
                .iter()
                .map(|v| Vec3::from_array(v.position).as_dvec3()),
            &mesh.indices,
        )
    }

    /// Retain the pickable half of a strided heightfield **grid walk**
    /// (`TOOL-182`): one position per kept sample, triangulated by the
    /// regular interior pattern — the same vertices and the same interior
    /// triangulation the flat strided [`MeshData`] carries, read straight
    /// off the grid without the flat mesh's f32 round-trip or its boundary
    /// clip.
    ///
    /// **This is the pick half of the *uploaded* display mesh.** The
    /// strided display uploads its vertex buffer from the [`GridMesh`]
    /// (`TOOL-147`) whose kept walk this mirrors, so the retained pick copy
    /// is the strided mesh the heap's budget (`TessCache`'s charge, priced
    /// per entry as `60·V + 24·T`) assumes — not the flat `MeshData` the
    /// exact volume still reads from the cache. The kernel-seat rule is
    /// kept by construction: the pick set is the retained render set,
    /// triangle for triangle, never an independently thinned one.
    ///
    /// Positions are narrowed through `origin` exactly once (invariant 3),
    /// in f64 until the [`DVec3`] lands (invariant 2) — the producer's
    /// f64 scalar is what the refine-to-exact-surface seam (`subs()`)
    /// requires, which is why narrowing the *scalar* to f32 here was
    /// refused: memory is saved by striding the retained mesh, not by
    /// narrowing its coordinates.
    ///
    /// **Accuracy: a hit here lies on the strided bilinear patch between
    /// kept samples, not on the exact grid** — vertically off it by at most
    /// [`heightfield_stride_error_bound`](crate::kernel::tess::heightfield_stride_error_bound)
    /// for this grid and `stride` (that function is the bound, pub and
    /// readable, so a consumer prices the gap rather than assuming one).
    /// The module header's pick-accuracy contract (`TOOL-185`) is the rule
    /// this producer answers to: identity and camera consumers take the raw
    /// hit; model-space acquisition refines through
    /// `Heightfield::search_nearest_parameter` / `refine_cell` or the
    /// `TOOL-141` `subs()` pattern. At `DisplayStride::EXACT` the walk keeps
    /// every sample, the bound is zero, and the two surfaces are one.
    ///
    /// The walk keeps the far edge exactly as the tessellator's own
    /// `DisplayStride::kept` does (restated here the way
    /// `heightfield_grid_mesh` restates it — the method is private to
    /// `tess.rs`, and the rule is the four lines below), and the winding
    /// matches the flat strided mesh's interior cells: the SW–NE diagonal,
    /// `(a, b, c)` then `(a, c, d)` for a forward face, mirrored under
    /// `flipped` (a reversed one) — the same pattern `generate_grid_indices`
    /// emits for the uploaded [`GridMesh`].
    pub fn from_grid(
        grid: &crate::kernel::topo::Heightfield,
        stride: crate::kernel::tess::DisplayStride,
        flipped: bool,
        origin: crate::kernel::tess::RenderOrigin,
    ) -> Self {
        let (cols, rows) = grid.dimensions();
        let (dx, dy) = grid.spacing();
        let elevations = grid.elevations();
        // `DisplayStride::kept`, restated: every `stride`-th index, the far
        // edge always kept so the extent is exact.
        let k = stride.get();
        let mut kept_i: Vec<usize> = (0..cols).step_by(k).collect();
        if kept_i.last().copied() != Some(cols - 1) {
            kept_i.push(cols - 1);
        }
        let mut kept_j: Vec<usize> = (0..rows).step_by(k).collect();
        if kept_j.last().copied() != Some(rows - 1) {
            kept_j.push(rows - 1);
        }
        let positions = kept_j.iter().flat_map(|&j| {
            kept_i.iter().map(move |&i| {
                origin.to_render(DVec3::new(
                    grid.origin().x + i as f64 * dx,
                    grid.origin().y + j as f64 * dy,
                    elevations[j * cols + i],
                ))
            })
        });
        let mut mesh = Self::new(positions, &[]);
        let w = kept_i.len() as u32;
        if w < 2 || kept_j.len() < 2 {
            return mesh;
        }
        let mut triangles = Vec::with_capacity(((w - 1) as usize) * (kept_j.len() - 1) * 2);
        for jw in 0..(kept_j.len() as u32 - 1) {
            for iw in 0..(w - 1) {
                let a = jw * w + iw;
                let b = a + 1;
                let d = a + w;
                let c = d + 1;
                if flipped {
                    triangles.push([a, c, b]);
                    triangles.push([a, d, c]);
                } else {
                    triangles.push([a, b, c]);
                    triangles.push([a, c, d]);
                }
            }
        }
        mesh.triangles = triangles;
        mesh
    }

    /// Triangles in the mesh, including any whose indices are out of range.
    pub fn triangle_count(&self) -> usize {
        self.triangles.len()
    }

    /// Which instance this value is, for cache keys (`TOOL-177`).
    ///
    /// Two `PickMesh` values alive at different times — or at the same time —
    /// never share one, so a cache key on `(instance_stamp, triangle_count)`
    /// is sound where a key on `triangle_count` alone was not: a re-upload of
    /// one solid at a different display resolution can round to the same kept
    /// triangle count (`TOOL-146`'s re-stride), and the count then matched a
    /// mesh whose boxes the cache did not hold. See the type docs for why the
    /// stamp is provenance rather than content.
    pub fn instance_stamp(&self) -> u64 {
        self.instance_stamp
    }

    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    /// Local-space bounds, or `None` when there is nothing finite to bound.
    pub const fn bounds(&self) -> Option<Aabb> {
        self.bounds
    }

    /// The corners of one triangle, or `None` if `index` is past the end or the
    /// triangle names a vertex that does not exist.
    ///
    /// **`index` is the same number `MeshHit::triangle` reports**, and it counts
    /// triples of the index buffer this was built from. That is what makes it
    /// usable as a key: sub-object selection (Phase 2) needs a triangle -> face
    /// map, and the map is built from the same tessellation that filled this
    /// buffer. Building the map is not this task's (D12: leave room, write
    /// today's code); handing back the index it will be keyed on is, because
    /// adding it later changes the return type at every call site.
    pub fn triangle(&self, index: usize) -> Option<(DVec3, DVec3, DVec3)> {
        let [a, b, c] = *self.triangles.get(index)?;
        Some((
            *self.positions.get(a as usize)?,
            *self.positions.get(b as usize)?,
            *self.positions.get(c as usize)?,
        ))
    }
}

/// The grid half of a heightfield mesh's pick geometry (`TOOL-226`): the
/// [`Heightfield`] itself (cloned — its elevation buffer is `Arc`-shared
/// with the topology's, so this is a pointer and two counters, never a
/// grid copy), the display stride the uploaded mesh was built at, and the
/// face's winding flag.
///
/// A `GpuMesh` over a heightfield shell carries **this instead of** a
/// [`PickMesh`]: the DDA walk ([`ray_heightfield_grid`]) reads the kept
/// samples straight off the grid, so the f64 triangle soup (24·V + 12·T
/// over the kept walk — ~8 GB at 8192² stride 1) and its
/// [`PickBoundsCache`] are never built. The patch set the walk tests is
/// the one on screen by construction: the stride is the upload's own.
#[derive(Clone, Debug)]
pub struct GridPick {
    /// The grid, sharing its elevation buffer with the topology's.
    pub grid: crate::kernel::topo::Heightfield,
    /// The display stride the upload walked (`DisplayStride::get`).
    pub stride: usize,
    /// The face's reversed flag — the winding the uploaded mesh draws.
    pub flipped: bool,
}

/// Where a ray met a mesh: the [`TriangleHit`], plus which triangle it was.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct MeshHit {
    triangle: usize,
    hit: TriangleHit,
}

impl MeshHit {
    /// Index of the triangle that was hit — see [`PickMesh::triangle`], which
    /// resolves it back to corners.
    pub const fn triangle(&self) -> usize {
        self.triangle
    }

    /// The intersection itself. `t` is in the space of the ray that was passed
    /// in, which for [`ray_mesh_placed`] and [`raycast`] is the caller's space
    /// and not the mesh's.
    pub const fn hit(&self) -> TriangleHit {
        self.hit
    }
}

/// Where a ray met a scene: a [`MeshHit`] and the object it belongs to.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ObjectHit {
    object: ObjectId,
    triangle: usize,
    hit: TriangleHit,
}

impl ObjectHit {
    /// A hit on `object` at `triangle` with intersection `hit` — the
    /// constructor the scene's grid-pick walk (`TOOL-226`) needs: it ranks
    /// a [`MeshHit`] it derived itself (off the grid, in model space)
    /// against the flat walk's answer, so it builds the `ObjectHit` rather
    /// than receiving one from [`raycast`]. The fields stay private for
    /// every other caller, which is what keeps the type free to grow a
    /// field without a break at construction sites.
    pub const fn new(object: ObjectId, triangle: usize, hit: TriangleHit) -> Self {
        Self {
            object,
            triangle,
            hit,
        }
    }

    /// The object that was hit, by generational handle (invariant 7). It names
    /// the same object after any *other* object is removed, which a position in
    /// a draw walk would not.
    pub const fn object(&self) -> ObjectId {
        self.object
    }

    /// Index of the triangle within that object's mesh.
    pub const fn triangle(&self) -> usize {
        self.triangle
    }

    /// The intersection, with `t` in the metres of the ray that was passed in.
    pub const fn hit(&self) -> TriangleHit {
        self.hit
    }
}

/// Nearest triangle of `mesh` along `ray`, both in mesh-local space.
///
/// `None` for a miss, an empty mesh, or a mesh whose every triangle is
/// degenerate. Back faces are hits, as [`ray_triangle`] decided and for the
/// reason given there; `TriangleHit::front_facing` reports the side and the
/// caller decides what to do with it.
pub fn ray_mesh(ray: &Ray, mesh: &PickMesh, tol: &Tolerance) -> Option<MeshHit> {
    ray_mesh_within(ray, mesh, tol, f64::INFINITY)
}

/// [`ray_mesh`], refusing to report a hit at or beyond `limit`.
///
/// The bound is what makes [`ray_aabb`]'s documented pruning real: with a hit at
/// `limit` already in hand, a mesh whose whole box starts further away cannot
/// improve on it and is skipped without touching a triangle. `limit` is in the
/// same space as `ray`, so [`raycast`] converts before calling in.
fn ray_mesh_within(ray: &Ray, mesh: &PickMesh, tol: &Tolerance, limit: f64) -> Option<MeshHit> {
    if let Some(bounds) = mesh.bounds {
        if ray_aabb(ray, &bounds)?.t_enter() >= limit {
            return None;
        }
    }
    ray_mesh_triangles(ray, mesh, tol, limit, None)
}

/// [`ray_mesh_within`] with a per-triangle broad phase — see
/// [`PickBoundsCache`] for why the two walks admit the same triangle set.
///
/// `bounds`, when given, is `sync`'d with `mesh` **before** the shell gate
/// above has run — this function is reached only past that gate, so filling
/// the cache costs nothing for a mesh the ray never reaches.
fn ray_mesh_triangles(
    ray: &Ray,
    mesh: &PickMesh,
    tol: &Tolerance,
    limit: f64,
    bounds: Option<&PickBoundsCache>,
) -> Option<MeshHit> {
    let mut best: Option<MeshHit> = None;
    let mut nearest = limit;
    for triangle in 0..mesh.triangle_count() {
        let Some((a, b, c)) = mesh.triangle(triangle) else {
            continue; // an index naming a vertex that is not there
        };
        if let Some(cache) = bounds {
            // `get` returns `Some` for every index below `triangle_count()`
            // after `sync` — the mesh's own count is the cache's length — so
            // a `None` here cannot occur; `let-else` keeps the invariant
            // local rather than unwrapping.
            let Some(cull) = cache.get(triangle) else {
                continue;
            };
            if let Some(cull) = cull {
                if ray_aabb(ray, cull).is_none_or(|hit| hit.t_enter() >= nearest) {
                    continue;
                }
            }
            // A `None` box is a triangle no finite box contains (a non-finite
            // vertex, a NaN extent): admitted untested, exactly as the
            // uncached walk admits it — a false positive costs one narrow
            // phase, a false negative makes a triangle unpickable.
        }
        let Some(hit) = ray_triangle(ray, a, b, c, tol) else {
            continue;
        };
        // Strict, so the first triangle of a tie wins and the walk stays
        // deterministic. A tie is the common case, not an exotic one: a ray
        // through the seam between two triangles hits both, which is exactly
        // what `ray_triangle`'s inclusive barycentric bounds are for.
        if hit.t() < nearest {
            nearest = hit.t();
            best = Some(MeshHit { triangle, hit });
        }
    }
    best
}

/// Nearest triangle of a *placed* mesh, with `t` measured in the caller's
/// metres along `ray`.
///
/// `None` for a miss, and for a placement that cannot be inverted — a scale
/// collapsed to zero on some axis flattens the mesh to something with no
/// interior to hit, which is a dropped candidate and not a panic.
///
/// # The ray moves, not the triangles
///
/// One matrix inverse per object per pick, against one matrix multiply per
/// vertex per pick. It also leaves the retained geometry in the single
/// mesh-local form that already feeds the GPU, so two instances of a mesh cost
/// one copy of it.
///
/// **The `t` that comes back from mesh-local space is not a distance in the
/// caller's metres**, and that is the trap this function exists to close.
/// [`Ray`] normalises, so the local ray advances one *local* metre per unit `t`;
/// under any scaled placement that is a different length from a caller-space
/// metre, and a [`raycast`] that ranked candidates by the local number would
/// prefer whichever object happened to be scaled up. Every scene the seeding
/// path builds today is unscaled instances, where the bug is invisible.
///
/// The fix is a single factor. Writing `M` for the placement, `o` and `d` for
/// the caller-space ray and `d_l` for the unit local direction, `M d_l` is
/// parallel to `d` and points the same way, so a point at local `t` maps to
/// `o + t |M d_l| d`: caller-space `t` is local `t` times `|M d_l|`, exactly,
/// for any invertible affine `M`.
///
/// # Two things the local space does not change, and one it does
///
/// `u` and `v` are affine invariants and carry through untouched. The reported
/// *side* does not: `(B - A) x (C - A)` picks up `det(M)`, so a placement that
/// mirrors turns every front face into a back face and the flag is inverted to
/// match — a hit is reported in the caller's terms, not the mesh's.
///
/// The **angular** tolerance is the one quantity that is genuinely evaluated in
/// the wrong space. `ray_triangle`'s edge-on test measures the angle between the
/// ray and the triangle's plane, and only a similarity — rotation, translation,
/// uniform scale, mirror — preserves angles. Under a non-uniformly scaled
/// placement the test therefore fires slightly early or late relative to the
/// caller's space. Left as is deliberately: correcting it means transforming
/// triangles into the caller's space, which is the per-vertex cost this whole
/// design avoids, and it can only mis-classify hits that are already within
/// `Tolerance::angular` of edge-on. Every placement the roadmap produces
/// (`RenderPlacement::from_model` composing a translation with
/// `Element::placement`) is a similarity, where the question does not arise.
pub fn ray_mesh_placed(
    ray: &Ray,
    placement: RenderPlacement,
    mesh: &PickMesh,
    tol: &Tolerance,
) -> Option<MeshHit> {
    placed_hit_within(ray, placement, mesh, tol, f64::INFINITY)
}

/// [`ray_mesh_placed`] with [`ray_mesh_within`]'s bound, in the caller's metres.
fn placed_hit_within(
    ray: &Ray,
    placement: RenderPlacement,
    mesh: &PickMesh,
    tol: &Tolerance,
    limit: f64,
) -> Option<MeshHit> {
    let matrix = placement.matrix();
    // Only for the orientation flip below; the *rejection* of a degenerate
    // placement happens two statements down.
    let determinant = matrix.determinant();

    // A singular placement — a scale collapsed onto a plane — has no inverse,
    // and glam does not signal that: it divides by a zero determinant, so every
    // entry comes back infinite or NaN. `Ray::new` then refuses a non-finite
    // origin or direction, which is precisely the answer this case needs, so
    // there is no separate guard above.
    //
    // That is measured rather than assumed (`2.2`): an explicit
    // `determinant == 0.0 || !inverse.is_finite()` early return *was* written
    // here, and deleting it left `a_singular_placement_drops_its_object` green.
    // It could not fail — for an exactly singular matrix every entry of the
    // adjugate is divided by zero, so the non-finiteness is total — and a branch
    // that cannot fail is a branch nothing keeps honest. The contract is pinned
    // by that test either way, since it asserts the answer and not the route.
    let inverse = matrix.inverse();
    let local = Ray::new(
        inverse.transform_point3(ray.origin()),
        inverse.transform_vector3(ray.direction()),
    )?;
    // Caller-space metres per local metre along this ray. Direction-dependent
    // under a non-uniform scale, which is why it is computed per ray rather than
    // stored per object.
    let scale = matrix.transform_vector3(local.direction()).length();
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }

    let hit = ray_mesh_within(&local, mesh, tol, limit / scale)?;
    Some(MeshHit {
        triangle: hit.triangle,
        hit: hit.hit.remapped(hit.hit.t() * scale, determinant < 0.0),
    })
}

/// Nearest object along `ray`, over placed instances of retained meshes.
///
/// This is the whole of picking's broad-to-narrow walk, and it is a free
/// function over an iterator rather than a method on the scene so that it runs —
/// and is tested — on the host. `Scene::raycast` in `scene.rs` is the adapter:
/// it maps the store's draw walk to this iterator and nothing else.
///
/// Feeding it the **draw** walk is the intended use and has a consequence worth
/// stating: an object is pickable exactly when it is drawable. An object whose
/// mesh went away mid-rebuild is neither, and `2.3`'s visibility filter will
/// make a hidden object neither, in one place, without this function learning
/// what visibility is.
///
/// `ray` and every placement must be in one space — render space, for the
/// scene. `t` comes back in that space's metres.
///
/// Ties go to the first object in iteration order, which for an `ObjectStore` is
/// arena slot order and therefore deterministic across runs.
pub fn raycast<'a, I>(ray: &Ray, objects: I, tol: &Tolerance) -> Option<ObjectHit>
where
    I: IntoIterator<Item = (ObjectId, RenderPlacement, &'a PickMesh)>,
{
    let mut best: Option<ObjectHit> = None;
    let mut nearest = f64::INFINITY;
    for (object, placement, mesh) in objects {
        let Some(found) = placed_hit_within(ray, placement, mesh, tol, nearest) else {
            continue;
        };
        nearest = found.hit().t();
        best = Some(ObjectHit {
            object,
            triangle: found.triangle(),
            hit: found.hit(),
        });
    }
    best
}

/// Every triangle's broad-phase box for one [`PickMesh`], kept between
/// picks (`TOOL-123`).
///
/// Flat and instance-keyed, in `snap.rs`'s `ShellBoundsCache` shape one
/// level down: `boxes[i]` bounds triangle `i` of the mesh the cache is
/// synced to, in the mesh's local space, and [`Self::sync`] refills the lot
/// the moment the caller points it at a different mesh — recognised by its
/// [`PickMesh::instance_stamp`], because the scene re-uploads a mesh exactly
/// when the model under it changed and a re-upload at one triangle count is
/// two meshes the count alone cannot tell apart (`TOOL-177`). "A different
/// mesh" is the only invalidation there is — a [`PickMesh`] itself is
/// immutable once built, which is what makes a one-entry cache sufficient
/// where `ShellBoundsCache` needed a map.
///
/// # The lifetime is the caller's, and the caller is the scene
///
/// Not the [`PickMesh`]: it is `PartialEq`-compared and cloned into the GPU
/// upload path, and a box list would ride both. The owner is whoever runs
/// queries against a retained mesh — `Scene` (`ObjectStore<GpuMesh>`) in the
/// app, a local in tests — exactly as `ShellBoundsCache` is owned by
/// `Acquire` rather than by `Snapper` or `Topology`.
///
/// # What it can and cannot get wrong
///
/// It decides **whether to run [`ray_triangle`], never what a test
/// produces** — the narrow phase runs on every triangle the cull admits, in
/// source order, under the same `nearest` bound the uncached walk maintains.
/// And since each box is built from the same three points the walk passes to
/// [`ray_triangle`], the cull can neither admit a triangle the walk would
/// skip nor drop one it would test: [`ray_aabb`]'s slab test and
/// `ray_triangle`'s Möller–Trumbore are both closed-form comparisons against
/// the same coordinates, and a box of a triangle is entered whenever the
/// triangle is hit (a hit point is a point of the box). The answer is
/// therefore **bit-identical** to the uncached walk, ties included; the only
/// observable difference is the number of narrow-phase evaluations, which
/// [`triangle_tests_taken`] exposes for tests.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PickBoundsCache {
    /// `boxes[i]` is triangle `i`'s box. `None` is a triangle no finite box
    /// contains — a non-finite position or an extent that overflowed to NaN —
    /// which is admitted untested, the direction a broad phase must err: a
    /// false positive costs one narrow phase, a false negative makes a
    /// triangle unpickable.
    boxes: Vec<Option<Aabb>>,
    /// The mesh the boxes were built from, by instance stamp — see
    /// [`PickMesh::instance_stamp`]. `None` is "no mesh yet", which the first
    /// `sync` turns into `Some` alongside the first fill. Count alone keyed
    /// this before `TOOL-177` and could not tell a re-strided re-upload from
    /// the mesh it replaced (the brief's evidence); the stamp can, because
    /// two instances never carry one.
    mesh: Option<u64>,
}

impl PickBoundsCache {
    /// An empty cache; the first pick over any mesh bounds it.
    pub const fn new() -> Self {
        Self {
            boxes: Vec::new(),
            mesh: None,
        }
    }

    /// Rebuild for `mesh` unless already built for it — **and unless the mesh
    /// is past [`PICK_BOUNDS_TRIANGLE_BUDGET`]**, in which case nothing is
    /// built: the boxes stay empty and the cache records the mesh's stamp.
    ///
    /// The check is the mesh's **identity** — its instance stamp, with the
    /// triangle count alongside as the cheap first leg: `sync` is called with
    /// the cache's own mesh on every pick after the first (cheap to confirm,
    /// no rebuild), and with a *different* mesh exactly when the scene
    /// re-uploaded. Two uploads at one triangle count are the normal case
    /// under `TOOL-146`'s LOD — a re-stride re-tessellates the same solid —
    /// so the count cannot be the whole key; the stamp is what tells them
    /// apart, and `IDEA-221` is the record of what a *revision* stamp cannot
    /// see that an instance stamp can.
    ///
    /// The budget half is the backstop for the caller that syncs without
    /// asking — the drain's `bounds_sync` closure, which pays the build
    /// against the frame quantum at exactly the scales the budget excludes
    /// (`TOOL-208`). [`placed_hit_within_cached`] never hands an over-budget
    /// mesh a cache in the first place, so the walk's fallback does not rely
    /// on the boxes being empty. The stamp is recorded either way, which is
    /// what keeps a re-stride honest in both directions: a re-upload at a
    /// lower count is a new instance with a new stamp and refills exactly as
    /// a fresh upload does, and a *repeat* sync of the same over-budget mesh
    /// stays a no-op rather than re-walking the refusal.
    pub fn sync(&mut self, mesh: &PickMesh) {
        if self.mesh == Some(mesh.instance_stamp()) {
            // Already synced to this mesh: under budget the boxes match the
            // count; over it the refusal was already recorded. Either way
            // the repeat costs one compare.
            if over_budget(mesh.triangle_count()) || self.boxes.len() == mesh.triangle_count() {
                return;
            }
        }
        self.mesh = Some(mesh.instance_stamp());
        self.boxes.clear();
        if over_budget(mesh.triangle_count()) {
            // Over budget: no boxes. The walk's fallback is decided at
            // `placed_hit_within_cached`, not here; this guard exists so the
            // amortised drain's sync — and any caller that did not check —
            // cannot allocate the 48 B/triangle the tab cannot hold
            // (IDEA-249).
            return;
        }
        self.boxes
            .extend((0..mesh.triangle_count()).map(|triangle| {
                mesh.triangle(triangle)
                    .and_then(|(a, b, c)| Aabb::from_points([a, b, c]))
            }));
    }

    /// Triangle `index`'s remembered box, if the cache is synced to a mesh
    /// with that many triangles. The inner `None` is "remembered as
    /// unbounded — admit it".
    fn get(&self, index: usize) -> Option<Option<&Aabb>> {
        self.boxes.get(index).map(|b| b.as_ref())
    }

    /// How many triangle boxes are remembered — what a test reads to see
    /// that a `sync` filled or refilled the cache.
    #[cfg(test)]
    fn boxes_len(&self) -> usize {
        self.boxes.len()
    }
}

/// The byte charge one [`PickBoundsCache::sync`] adds, priced per retained
/// triangle (`TOOL-183`): **48 bytes** — one `Option<Aabb>` per triangle,
/// and a box is two `DVec3`s, six f64 words.
///
/// The amortised mesh sync (`geometry::draw::MeshQueue`) charges this
/// against its per-frame byte budget beside the mesh build, because the
/// rebuild it preempts is the same O(triangles) walk — only later, lazier,
/// and on the pointer path no frame budget owns (the 2026-08-14 panel's
/// kernel seat). The count priced here is the *retained* mesh's triangle
/// count: the strided walk for a heightfield, the flat mesh otherwise —
/// what [`PickBoundsCache::sync`] walks is what the upload kept.
pub const fn pick_bounds_sync_charge(triangles: u64) -> u64 {
    triangles * 48
}

/// The most triangles one mesh may carry before [`PickBoundsCache`] refuses
/// to bound it (`TOOL-208`): past this, [`PickBoundsCache::sync`] builds
/// nothing and [`placed_hit_within_cached`] takes the uncached walk —
/// bit-identical answers by the cache's contract, only slower.
///
/// **The number is the cache's price measured against the heap the display
/// path is already sized for.** At 48 B per triangle
/// ([`pick_bounds_sync_charge`]), 8 M triangles is 384 MB of boxes — exactly
/// [`TessCache::DISPLAY_BYTE_BUDGET`](crate::kernel::tess::TessCache::DISPLAY_BYTE_BUDGET),
/// the budget the stride-8 terrain live set (544 MB, the probe-pinned
/// figure `StridePolicy::DEFAULT` cites) already leaves headroom inside.
/// At the scale the budget exists for it is a no-op by an order of
/// magnitude: the 8192² Stockholm terrain's stride-8 retained mesh is
/// ~2.1 M triangles (the figure IDEA-249's 6.4 GB stride-1 disaster is
/// 64×), so its cache builds as it always has. What trips the guard is
/// what would otherwise allocate toward a gigabyte of boxes on the first
/// hover — the 16 M case is 768 MB — where the measured win the boxes buy
/// is 1.7× (IDEA-249: 41.8 ms → 24.8 ms at k=8), inside the 30% noise band
/// the baseline driver itself calls noise. Paying a gigabyte for noise is
/// the trade the budget refuses; the uncached walk it falls back to is the
/// one `raycast` has always run.
///
/// **It binds the cache, never the pick set** — coverage is correctness,
/// the cache is cost (the 2026-08-14 kernel seat's fidelity-not-coverage
/// rule), so a mesh past the budget is walked whole rather than thinned.
/// And it is one constant and one `if` by design: a future per-layer or
/// adaptive budget (TOOL-182's ceilings naming per-layer numbers) absorbs
/// it without a shape change (D12).
pub const PICK_BOUNDS_TRIANGLE_BUDGET: u64 = 8 * 1024 * 1024;

/// Is `triangles` past the cache budget? The one comparison both arms of
/// the guard read — [`PickBoundsCache::sync`]'s backstop and
/// [`placed_hit_within_cached`]'s fallback — factored so a test can drive
/// the over-budget arm without building an 8 M-triangle mesh: the guard is
/// this one `u64` compare, and the walk below it is size-blind.
fn over_budget(triangles: usize) -> bool {
    triangles as u64 > PICK_BOUNDS_TRIANGLE_BUDGET
}

/// [`raycast`] with a per-triangle broad phase — the cache-taking twin, the
/// way `Snapper::snap_cached` twins `Snapper::snap` (`PERF-7`).
///
/// Each object carries `Option<&mut PickBoundsCache>`; `None` walks that
/// object exactly as [`raycast`] does. The caches are keyed by the caller
/// (position in its mesh arena, for an `ObjectStore`), because which mesh a
/// cache belongs to is the caller's knowledge, not this function's.
///
/// **A mesh past [`PICK_BOUNDS_TRIANGLE_BUDGET`] is walked uncached even
/// when it carries a cache** (`TOOL-208`): the boxes for it are a memory the
/// tab cannot hold (IDEA-249), and the uncached walk answers bit-identically
/// by [`PickBoundsCache`]'s contract. The pick set is never thinned —
/// coverage is correctness, the cache is cost.
pub fn raycast_cached<'a, I, B>(ray: &Ray, objects: I, tol: &Tolerance) -> Option<ObjectHit>
where
    I: IntoIterator<Item = (ObjectId, RenderPlacement, &'a PickMesh, Option<B>)>,
    B: std::ops::DerefMut<Target = PickBoundsCache>,
{
    let mut best: Option<ObjectHit> = None;
    let mut nearest = f64::INFINITY;
    for (object, placement, mesh, bounds) in objects {
        let Some(found) = placed_hit_within_cached(ray, placement, mesh, tol, nearest, bounds)
        else {
            continue;
        };
        nearest = found.hit().t();
        best = Some(ObjectHit {
            object,
            triangle: found.triangle(),
            hit: found.hit(),
        });
    }
    best
}

/// [`placed_hit_within`] with the per-triangle cull of [`raycast_cached`].
///
/// The cache is synced in the **mesh-local** space the walk runs in, so the
/// boxes it fills are the mesh's own coordinates — placement never reaches
/// them, and two placements of one mesh share the one cache.
fn placed_hit_within_cached<B>(
    ray: &Ray,
    placement: RenderPlacement,
    mesh: &PickMesh,
    tol: &Tolerance,
    limit: f64,
    bounds: Option<B>,
) -> Option<MeshHit>
where
    B: std::ops::DerefMut<Target = PickBoundsCache>,
{
    let matrix = placement.matrix();
    let determinant = matrix.determinant();
    // The singular-placement argument is `placed_hit_within`'s, verbatim:
    // `Ray::new` refuses the non-finite ray the zero-determinant inverse
    // produces, which is the whole of the guard.
    let inverse = matrix.inverse();
    let local = Ray::new(
        inverse.transform_point3(ray.origin()),
        inverse.transform_vector3(ray.direction()),
    )?;
    let scale = matrix.transform_vector3(local.direction()).length();
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }

    let local_limit = limit / scale;
    let hit = match bounds {
        // The budget (`TOOL-208`): past [`PICK_BOUNDS_TRIANGLE_BUDGET`] the
        // cache is not handed down at all, so the mesh takes
        // [`ray_mesh_within`]'s uncached walk — bit-identical answers by
        // [`PickBoundsCache`]'s contract, at a cost the pointer path can pay
        // (the uncached walk is what `raycast` has always run) and a memory
        // the tab can hold. The budget binds the cache, never the pick set:
        // every triangle is still tested (the 2026-08-14 kernel seat's
        // fidelity-not-coverage rule).
        Some(mut cache) if !over_budget(mesh.triangle_count()) => {
            if let Some(shell) = mesh.bounds {
                if ray_aabb(&local, &shell)?.t_enter() >= local_limit {
                    return None;
                }
            }
            // Past the shell gate, so the mesh is a candidate: syncing here
            // fills the cache once per mesh rather than once per cast ray.
            cache.sync(mesh);
            ray_mesh_triangles(&local, mesh, tol, local_limit, Some(&cache))?
        }
        _ => ray_mesh_within(&local, mesh, tol, local_limit)?,
    };
    Some(MeshHit {
        triangle: hit.triangle,
        hit: hit.hit.remapped(hit.hit.t() * scale, determinant < 0.0),
    })
}

/// Nearest patch of a strided heightfield **grid** along `ray`, in model
/// space (`TOOL-226`) — the grid-indexed pick that retires the retained
/// triangle soup for `Surface::Heightfield` shells.
///
/// The display's strided mesh is a regular walk over kept samples; a grid
/// already knows the cell under an `(x, y)`, so a pick ray is walked
/// **cell by cell in plan** (a 2D DDA over the kept walk's cells) and each
/// crossed cell's two triangles are tested with [`ray_triangle`] — the same
/// triangles, built from the same four corner positions, in the same order,
/// under the same running `nearest` bound the [`ray_mesh`] walk maintains.
/// The answer is therefore **bit-identical to the triangle walk over
/// [`PickMesh::from_grid`]**, ties included, and the cost is O(cells the ray
/// crosses) instead of O(cells in the grid): at terrain scale the f64
/// `PickMesh` copy (~8 GB at 8192² stride 1) and its 48 B/triangle
/// [`PickBoundsCache`] are never built at all.
///
/// # Model space, and why
///
/// The ray arrives in **model space** (the camera's own space), and the
/// corners are [`Heightfield::world_sample`]s — model-space f64, never
/// narrowed through the render origin. A retained `PickMesh` cannot offer
/// that: it lives in render space beside the vertex buffer it copies, so
/// the scene's raycast must convert the ray in. The grid walk tests the
/// same bilinear patches either way — the render mapping is a translation,
/// which leaves [`ray_triangle`]'s barycentric answer invariant to f64
/// rounding — so the hit the caller refines through
/// `Heightfield::search_nearest_parameter` (the TOOL-185 contract) is the
/// same point the strided walk would have reported, at full f64 accuracy.
///
/// # The walk
///
/// Amanatides–Woo over the kept cells, in grid space: the ray's plan
/// position advances one cell per step, and each entered cell's two
/// triangles are tested before the next cell is admitted. Entry order is
/// front to back, so the walk can stop at the first cell whose **entry
/// distance** is already past the best hit — the pruning [`ray_aabb`]
/// documents, one level down, with the cell's own plan rectangle as the
/// slab. A cell crossed earlier than a found hit cannot hold a nearer one
/// (a hit in it would have been found when it was entered), so the stop is
/// exact, never a heuristic.
///
/// Within a cell the two triangles are emitted in [`PickMesh::from_grid`]'s
/// own order and winding — `(a, b, c)` then `(a, c, d)` forward, mirrored
/// under `flipped` — over the four kept corners the walk slot names, so the
/// per-cell sequence the DDA tests is the sequence the flat walk's source
/// order produces, and a seam tie resolves to the same triangle both ways.
///
/// `None` for a ray whose plan track misses the grid entirely, a grid whose
/// kept walk is degenerate (one kept sample on a side), or no hit — the
/// same `None` [`ray_mesh`] would return, so the caller's fallback (the
/// triangle walk for a non-heightfield mesh) needs no distinguishing.
///
/// `stride` is the display stride the uploaded mesh was built at
/// ([`crate::kernel::tess::DisplayStride`]'s `get`), **not** a
/// re-derivation: the walk must test the patches on screen, and the caller
/// — the scene, which chose the stride — is the only place that knows it.
pub fn ray_heightfield_grid(
    ray: &Ray,
    grid: &crate::kernel::topo::Heightfield,
    stride: usize,
    flipped: bool,
    tol: &Tolerance,
) -> Option<MeshHit> {
    let stride = stride.max(1);
    let (kept_i, kept_j) = grid.sample_indices(stride);
    let (kw, kh) = (kept_i.len(), kept_j.len());
    if kw < 2 || kh < 2 {
        return None;
    }
    let (dx, dy) = grid.spacing();
    let origin = grid.origin();

    // The walk runs in grid space: `gx` counts kept-cell columns across,
    // `gy` kept-cell rows up — so kept cell `(ci, cj)` spans
    // `gx ∈ [ci, ci+1]` exactly. Positions on the ray map by
    // `(x − origin.x) / (dx·stride)` (and y): affine, so a ray stays a ray
    // and its grid-space direction needs no normalising — only ratios of
    // its components decide which cell wall is crossed first, and distances
    // back into model metres come out of the hit triangle's own `t`, never
    // out of the walk. The far edge sits slightly inside the last
    // `stride`-wide slab when the stride misses it (`kept_i` always keeps
    // `cols − 1`), which the walk never sees: it walks *cells*, and the
    // last cell's far wall is the box wall.
    let ro = ray.origin();
    let rd = ray.direction();
    let gx0 = (ro.x - origin.x) / (dx * stride as f64);
    let gy0 = (ro.y - origin.y) / (dy * stride as f64);
    let gdx = rd.x / (dx * stride as f64);
    let gdy = rd.y / (dy * stride as f64);

    // Kept-cell counts; the walk's cells span these, and a cell index is
    // valid only inside them.
    let (cw, ch) = (kw - 1, kh - 1);

    // Amanatides–Woo over kept cells, in the model-space ray's own `t`
    // units (the plan projection is affine, so cell walls sit at
    // `t = (wall − g0) / gd` along the same ray). The plan box of the kept
    // cells is `[0, cw] × [0, ch]` in kept-cell units.
    let (box_lo_x, box_hi_x) = (0.0, cw as f64);
    let (box_lo_y, box_hi_y) = (0.0, ch as f64);
    let mut t_enter = 0.0_f64;
    let mut t_exit = f64::INFINITY;
    // Per axis: the slab span, the step's sense, and the parameter span of
    // one cell. The walls' `t` values are measured from the *entry point*
    // below, so there is no division near a zero direction.
    let (mut step_x, mut step_y) = (0isize, 0isize);
    let (mut delta_x, mut delta_y) = (f64::INFINITY, f64::INFINITY);

    if gdx == 0.0 {
        // Parallel to the x slabs: inside for all t, or outside for all.
        if gx0 < box_lo_x || gx0 > box_hi_x {
            return None;
        }
    } else {
        let (near, far) = if gdx > 0.0 {
            ((box_lo_x - gx0) / gdx, (box_hi_x - gx0) / gdx)
        } else {
            ((box_hi_x - gx0) / gdx, (box_lo_x - gx0) / gdx)
        };
        t_enter = t_enter.max(near);
        t_exit = t_exit.min(far);
        step_x = if gdx > 0.0 { 1 } else { -1 };
        delta_x = (1.0 / gdx).abs();
    }
    if gdy == 0.0 {
        if gy0 < box_lo_y || gy0 > box_hi_y {
            return None;
        }
    } else {
        let (near, far) = if gdy > 0.0 {
            ((box_lo_y - gy0) / gdy, (box_hi_y - gy0) / gdy)
        } else {
            ((box_hi_y - gy0) / gdy, (box_lo_y - gy0) / gdy)
        };
        t_enter = t_enter.max(near);
        t_exit = t_exit.min(far);
        step_y = if gdy > 0.0 { 1 } else { -1 };
        delta_y = (1.0 / gdy).abs();
    }
    if t_enter > t_exit {
        return None; // the plan track misses the grid's rectangle
    }
    // A ray whose whole crossing of the plan box lies behind its origin
    // hits nothing — `ray_triangle`'s own `t >= 0` would refuse every cell.
    if t_exit < 0.0 {
        return None;
    }

    // One cell's two triangles, in `PickMesh::from_grid`'s own order and
    // winding — and its *flat* index, so a reported `MeshHit::triangle`
    // names the triangle the flat walk's would (sub-object selection keys
    // on it, `2.2`). The walk context is a struct so the two helpers share
    // it without an argument list per step.
    struct Walk<'a> {
        ray: &'a Ray,
        grid: &'a crate::kernel::topo::Heightfield,
        kept_i: &'a [usize],
        kept_j: &'a [usize],
        flipped: bool,
        /// Kept-cell counts, `(columns, rows)`.
        cells: (usize, usize),
        tol: &'a Tolerance,
        best: Option<MeshHit>,
        nearest: f64,
    }

    impl Walk<'_> {
        fn test_cell(&mut self, cx: usize, cy: usize) {
            // The four kept corners of this cell, as grid sample indices —
            // the same four `PickMesh::from_grid` walks into its vertex
            // buffer, read here straight off the grid in model space.
            let (i0, i1) = (self.kept_i[cx], self.kept_i[cx + 1]);
            let (j0, j1) = (self.kept_j[cy], self.kept_j[cy + 1]);
            let a = self.grid.world_sample(i0, j0);
            let b = self.grid.world_sample(i1, j0);
            let d = self.grid.world_sample(i0, j1);
            let c = self.grid.world_sample(i1, j1);
            let flat = 2 * (cy * self.cells.0 + cx);
            let corners = if self.flipped {
                [(a, c, b), (a, d, c)]
            } else {
                [(a, b, c), (a, c, d)]
            };
            for (which, (ta, tb, tc)) in corners.into_iter().enumerate() {
                let Some(hit) = ray_triangle(self.ray, ta, tb, tc, self.tol) else {
                    continue;
                };
                // **The tie rule is the flat walk's, restated so order stops
                // mattering.** `ray_mesh_triangles` keeps the *first*
                // triangle of a tie, which over its row-major source order
                // is the tying triangle with the smallest flat index; this
                // walk tests cells in ray order instead, so it keeps the
                // smaller-index triangle *explicitly*. With the rule in the
                // update, any superset of the flat walk's seam-touching
                // cells yields the identical answer in any order — which is
                // what lets the DDA add the seam-sharing cells its stepping
                // would otherwise skip without a second rule.
                let triangle = flat + which;
                let better = match self.best.as_ref() {
                    None => true,
                    Some(current) => {
                        hit.t() < self.nearest
                            || (hit.t() == self.nearest && triangle < current.triangle())
                    }
                };
                if better {
                    self.nearest = hit.t();
                    self.best = Some(MeshHit { triangle, hit });
                }
            }
        }

        // Every cell whose closed plan square touches the ray's track at
        // parameter `t` must be tested before the answer at `t` is final —
        // the tie rule's premise. These are exactly the cells the DDA
        // visits plus the seam-sharing ones it steps over, bounded in-range.
        fn test_touching(&mut self, cell_x: isize, cell_y: isize, span_x: isize, span_y: isize) {
            let (x0, x1) = (cell_x.min(cell_x + span_x), cell_x.max(cell_x + span_x));
            let (y0, y1) = (cell_y.min(cell_y + span_y), cell_y.max(cell_y + span_y));
            for cy in y0..=y1 {
                for cx in x0..=x1 {
                    if (0..self.cells.0 as isize).contains(&cx)
                        && (0..self.cells.1 as isize).contains(&cy)
                    {
                        self.test_cell(cx as usize, cy as usize);
                    }
                }
            }
        }
    }

    let mut walk = Walk {
        ray,
        grid,
        kept_i: &kept_i,
        kept_j: &kept_j,
        flipped,
        cells: (cw, ch),
        tol,
        best: None,
        nearest: f64::INFINITY,
    };

    // The cell the walk starts in: the entry point's plan position, clamped
    // into the cells (a ray starting inside starts in its own cell; one
    // starting outside starts at the boundary it enters through — clamped
    // off the far wall itself, which belongs to no cell). An entry point
    // exactly on a wall resolves to the side the ray **walks toward**:
    // `floor` of an exact integer names the cell above the wall, which is
    // wrong for a ray walking down through it — it would walk a row the
    // track never enters and miss the one it does.
    let mut enter = t_enter.max(0.0);
    let plan_x = gx0 + gdx * enter;
    let plan_y = gy0 + gdy * enter;
    let start_cell = |plan: f64, step: isize, hi: f64| -> isize {
        let cell = if step < 0 && plan.fract() == 0.0 && plan >= 1.0 {
            plan as isize - 1
        } else {
            plan.floor() as isize
        };
        cell.clamp(0, (hi - 1.0) as isize)
    };
    let mut cell_x = start_cell(plan_x, step_x, box_hi_x);
    let mut cell_y = start_cell(plan_y, step_y, box_hi_y);
    // The seam-sharing cells are tested with the start cell: an entry
    // point lying exactly on a wall is on the seam of the cells sharing
    // that wall, and the DDA visits only the side it walks toward.
    let on_x_wall = plan_x >= 1.0 && plan_x <= box_hi_x - 1.0 && plan_x.fract() == 0.0;
    let on_y_wall = plan_y >= 1.0 && plan_y <= box_hi_y - 1.0 && plan_y.fract() == 0.0;
    // A ray whose *whole track* lies on a wall — plan-parallel to it and
    // exactly on it — is on the seam of two rows (or columns) of cells for
    // its entire length, and the flat walk tests both everywhere. The span
    // the walk tests on that axis is therefore two cells wide from the
    // start, not just at the entry cell: `wall_x`/`wall_y` is how far below
    // the tracked cell the seam's other side sits (0 when the track is not
    // on a wall, so the span is one cell).
    let track_x_wall = gdx == 0.0 && on_x_wall;
    let track_y_wall = gdy == 0.0 && on_y_wall;
    let wall_x = isize::from(track_x_wall);
    let wall_y = isize::from(track_y_wall);
    walk.test_touching(
        cell_x - isize::from(on_x_wall),
        cell_y - isize::from(on_y_wall),
        isize::from(on_x_wall),
        isize::from(on_y_wall),
    );
    // The parameter at which the walk crosses out of the starting cell on
    // each axis: the entry parameter plus the span from the entry plan
    // position to the wall on the step's side. Measured from the *entry*,
    // not the origin — a ray starting outside the box has its own-cell
    // arithmetic apply to the entry point's cell, not the origin's.
    let mut t_max_x = if gdx == 0.0 {
        f64::INFINITY
    } else {
        let wall = if step_x > 0 { cell_x + 1 } else { cell_x };
        enter + (wall as f64 - plan_x) / gdx
    };
    let mut t_max_y = if gdy == 0.0 {
        f64::INFINITY
    } else {
        let wall = if step_y > 0 { cell_y + 1 } else { cell_y };
        enter + (wall as f64 - plan_y) / gdy
    };

    loop {
        // Past the hit, the walk stops only once every cell that could
        // *tie* it has been visited — the tie rule's premise again. A cell
        // sharing the seam a hit lies on is entered no later than the hit's
        // own `t`, so `enter > nearest` (not `>=`) is the exact stop: every
        // tying cell is in, and nothing behind one is tested.
        if enter > walk.nearest || enter > t_exit {
            break;
        }
        // Step into the next cell: the axis whose wall is crossed first.
        // The entry parameter tracks the *exit* from the cell just tested,
        // which is the entry into the next. The cells tested are the ones
        // the step *reaches* — for a wall crossing the one new cell (plus
        // the seam's other side when the whole track lies on a wall,
        // `wall_x`/`wall_y` above); for a corner crossing the whole block
        // whose cells touch the crossing point (the tie rule makes the
        // repeat of the from-cell immaterial). The corner case is not
        // exotic: a vertical ray at a kept sample's plan position crosses
        // one corner per cell.
        let (test_x, test_y, sx, sy);
        if t_max_x < t_max_y {
            enter = t_max_x;
            t_max_x += delta_x;
            cell_x += step_x;
            (test_x, test_y, sx, sy) = (cell_x, cell_y - wall_y, 0, wall_y);
        } else if t_max_y < t_max_x {
            enter = t_max_y;
            t_max_y += delta_y;
            cell_y += step_y;
            (test_x, test_y, sx, sy) = (cell_x - wall_x, cell_y, wall_x, 0);
        } else {
            if t_max_x.is_infinite() {
                // Both axes exhausted at once: the walk never crosses
                // another wall (a track with no plan component, or one
                // that left the box), and the cells its whole track
                // touches were tested with the entry cell. Nothing remains.
                break;
            }
            enter = t_max_x;
            t_max_x += delta_x;
            t_max_y += delta_y;
            let from_x = cell_x;
            let from_y = cell_y;
            cell_x += step_x;
            cell_y += step_y;
            (test_x, test_y, sx, sy) = (
                from_x - wall_x,
                from_y - wall_y,
                step_x + wall_x,
                step_y + wall_y,
            );
        }
        walk.test_touching(test_x, test_y, sx, sy);
    }
    walk.best
}

/// Where a ray passed nearest one drawn curve: which curve, which of its
/// segments, the point on that segment, and how far from the pointer that point
/// is — in pixels, because that is the unit the answer was ranked in.
///
/// **Generic in the handle, which is what keeps this module free of
/// `model::`.** The caller names its own curves — `DrawnCurveId` at the app
/// boundary — and this file needs no more of them than that two are different.
/// [`ObjectHit`] can hold a concrete [`ObjectId`] because `geometry::objects` is
/// already below this module; `model::Document` is not, and a picking routine is
/// the wrong place to make it so.
///
/// Private fields and accessors, like [`TriangleHit`] and [`ObjectHit`]: the
/// extension named in [`raycast_curves`] (the segment's own parameter, for a
/// per-segment osnap) is then a field and an accessor rather than a break at
/// every construction site.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct CurveHit<Id> {
    curve: Id,
    segment: usize,
    point: DVec3,
    distance_px: f64,
    t: f64,
}

impl<Id: Copy> CurveHit<Id> {
    /// The curve that was hit, by the caller's own handle.
    pub const fn curve(&self) -> Id {
        self.curve
    }

    /// Which segment of it, counting the pairs the caller yielded — which for
    /// [`Polyline::segments`](crate::model::Polyline::segments) is draw order
    /// with the closing side last.
    ///
    /// **Part of the answer rather than something the caller re-derives**
    /// (`2.9`, D12): a per-segment object snap and a curve-edit tool both ask
    /// "which part of the curve", and re-finding it from the point alone means
    /// running this search again with a tolerance.
    pub const fn segment(&self) -> usize {
        self.segment
    }

    /// The point *on the curve* nearest the ray, in the ray's own space.
    pub const fn point(&self) -> DVec3 {
        self.point
    }

    /// How far the pointer was from that point, in the pixel space
    /// `pixels_per_metre` answered in. Never more than the radius the search was
    /// given.
    pub const fn distance_px(&self) -> f64 {
        self.distance_px
    }

    /// Depth of [`CurveHit::point`] along the ray, in metres — the number that
    /// compares with [`TriangleHit::t`], and the only one that does.
    ///
    /// A curve is one-dimensional, so a ray does not *meet* it: the pixel
    /// distance is what decides whether it was clicked, and this is where the
    /// thing clicked turned out to be. Clamped at 0 for a hit beside the ray's
    /// origin, matching [`ray_point_distance`]'s half-line discipline.
    pub const fn t(&self) -> f64 {
        self.t
    }
}

/// How near the pointer must pass a curve to pick it — **screen (CSS) pixels**,
/// the unit `Snapper::DEFAULT_RADIUS_PX` and `gumball::DEFAULT_PICK_RADIUS_PX`
/// are tuned in, and the unit a caller measuring in device pixels scales by the
/// device pixel ratio first (`3.9`'s defect, and `4.4`'s).
///
/// A **third** constant beside those two, for the reason `snap.rs` gives for
/// there being a second: they hold the same number today and are separately
/// adjustable in every CAD application that exposes any of them, because
/// grabbing a widget, capturing a construction point and selecting linework are
/// three acts with three tolerances for being wrong.
pub const DEFAULT_CURVE_RADIUS_PX: f64 = 10.0;

/// Nearest drawn curve to a pointer, ranked in **screen space**.
///
/// Each curve arrives as its handle and its segments as endpoint pairs — the
/// shape [`Polyline::segments`](crate::model::Polyline::segments) already
/// yields, so an `Arc` variant chords itself at the caller and this search never
/// learns what a curve is. `pixels_per_metre` answers with the screen scale at a
/// world point (`OrbitCamera::pixels_per_metre_at`, in practice) and `None`
/// where there is no scale — a point at or behind a perspective eye, a
/// degenerate viewport — which drops that segment rather than mirroring it to
/// the far side of the screen.
///
/// `None` when nothing is within `radius_px`, and for a radius that is not a
/// finite non-negative number: a NaN radius compares false against everything,
/// so without the guard it would silently accept every curve in the document.
///
/// # Why pixels, and why the closure rather than the camera
///
/// A pick radius is a screen-space quantity — `snap.rs` says so at length and
/// `Snapper::best` ranks the same way — because a click is a fixed number of
/// pixels wide however far away the geometry is. Ranking in metres would make
/// the curve nearest the *cursor* lose to one that is nearer in world units
/// because it is twice as far from the eye.
///
/// The scale arrives as a closure so this module keeps the property [`ray_aabb`]
/// states: it knows about rays, triangles and boxes, and nothing about cameras.
/// The cost is one closure at the single caller; the gain is that these
/// rankings are tested here against exact scales rather than against a
/// projection `camera.rs` already pins.
///
/// # The ranking, in full
///
/// Pixel distance first, then depth, then the caller's iteration order — which
/// for an arena walk is slot order and therefore stable across runs. Depth is
/// the tie-break rather than the primary key on purpose: two curves crossing
/// under the cursor are equally clicked, and the one in front is the one the
/// user can see.
pub fn raycast_curves<Id, C, S>(
    ray: &Ray,
    curves: C,
    radius_px: f64,
    pixels_per_metre: impl Fn(DVec3) -> Option<f64>,
) -> Option<CurveHit<Id>>
where
    Id: Copy,
    C: IntoIterator<Item = (Id, S)>,
    S: IntoIterator<Item = (DVec3, DVec3)>,
{
    if !radius_px.is_finite() || radius_px < 0.0 {
        return None;
    }

    let mut best: Option<CurveHit<Id>> = None;
    for (curve, segments) in curves {
        for (segment, (a, b)) in segments.into_iter().enumerate() {
            let (distance, point) = ray_segment_nearest(ray, a, b);
            let Some(per_metre) = pixels_per_metre(point) else {
                continue;
            };
            let distance_px = distance * per_metre;
            if !distance_px.is_finite() || distance_px > radius_px {
                continue;
            }
            // Where along the ray the clicked point sits, so a caller can rank
            // this against a surface hit. `max(0.0)` is `ray_point_distance`'s
            // clamp and is the same statement: a ray has no negative part.
            let t = (point - ray.origin()).dot(ray.direction()).max(0.0);
            let better = match &best {
                None => true,
                Some(current) => {
                    distance_px < current.distance_px
                        || (distance_px == current.distance_px && t < current.t)
                }
            };
            if better {
                best = Some(CurveHit {
                    curve,
                    segment,
                    point,
                    distance_px,
                    t,
                });
            }
        }
    }
    best
}

/// An axis-aligned rectangle in **screen** space — the pixels the pointer is
/// reported in — with `min <= max` on both axes.
///
/// A checked constructor and private fields, for [`Aabb`]'s reason: an inverted
/// rectangle is not a small one, it is one that answers "outside" to every
/// query, and a marquee that silently catches nothing is indistinguishable from
/// a marquee that was never asked.
///
/// **It names no particular pixel space.** The caller decides whether it is
/// working in device pixels or CSS pixels; the only contract is that the
/// rectangle and the projected points handed to [`MarqueeMode::takes_points`]
/// and [`MarqueeMode::takes_segments`] are in the same one. `wasm_api` works in
/// device pixels throughout, which is the unit `Aurora::resize` takes.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct ScreenRect {
    min: DVec2,
    max: DVec2,
}

impl ScreenRect {
    /// The rectangle two opposite corners span, in either order.
    ///
    /// `None` if either corner is non-finite. A drag that has not moved yields
    /// a zero-extent rectangle rather than nothing — degenerate, and correctly
    /// so: it catches whatever the press was exactly over, which is what a
    /// gesture the user has not yet made should do.
    pub fn from_corners(a: DVec2, b: DVec2) -> Option<Self> {
        (a.is_finite() && b.is_finite()).then(|| Self {
            min: a.min(b),
            max: a.max(b),
        })
    }

    /// The tightest rectangle containing every point — an object's **screen
    /// extents**, when the points are its projected bounding-box corners.
    ///
    /// `None` for an empty iterator or a non-finite point, so a candidate that
    /// could not be projected is dropped rather than compared against a NaN
    /// that answers false to everything.
    pub fn from_points(points: impl IntoIterator<Item = DVec2>) -> Option<Self> {
        let mut points = points.into_iter();
        let first = points.next()?;
        if !first.is_finite() {
            return None;
        }
        let (mut min, mut max) = (first, first);
        for p in points {
            if !p.is_finite() {
                return None;
            }
            min = min.min(p);
            max = max.max(p);
        }
        Some(Self { min, max })
    }

    pub const fn min(&self) -> DVec2 {
        self.min
    }

    pub const fn max(&self) -> DVec2 {
        self.max
    }

    /// Inclusive on the boundary, matching [`Aabb::contains_point`]: a point on
    /// the edge of the marquee is inside it. The direction that costs a false
    /// positive rather than a silently unselectable object, which is the same
    /// trade [`ray_aabb`] takes.
    pub fn contains_point(&self, p: DVec2) -> bool {
        p.cmpge(self.min).all() && p.cmple(self.max).all()
    }

    /// Is `other` wholly inside this rectangle? The **window** test.
    pub fn contains_rect(&self, other: &Self) -> bool {
        self.contains_point(other.min) && self.contains_point(other.max)
    }

    /// Do the two rectangles share any point? The **crossing** test, touching
    /// edges included.
    pub fn meets_rect(&self, other: &Self) -> bool {
        self.min.cmple(other.max).all() && self.max.cmpge(other.min).all()
    }

    /// Does segment `a`-`b` share any point with this rectangle?
    ///
    /// Exact, not the segment's bounding box: a rectangle near the corner of a
    /// diagonal segment's box meets the box and misses the line, and the box
    /// test would catch a curve the user drew a marquee beside. Liang–Barsky
    /// parametric clipping — the segment is inside the four half-planes for an
    /// interval of its parameter, and it meets the rectangle exactly when that
    /// interval is non-empty.
    ///
    /// A non-finite endpoint is a miss rather than a panic: the caller's
    /// projection can fail to produce a number for a point at the eye.
    pub fn meets_segment(&self, a: DVec2, b: DVec2) -> bool {
        if !a.is_finite() || !b.is_finite() {
            return false;
        }
        let delta = b - a;
        let (mut enter, mut exit) = (0.0_f64, 1.0_f64);
        for (direction, distance) in [
            (-delta.x, a.x - self.min.x),
            (delta.x, self.max.x - a.x),
            (-delta.y, a.y - self.min.y),
            (delta.y, self.max.y - a.y),
        ] {
            if direction == 0.0 {
                // Parallel to this edge: the segment is inside the slab for its
                // whole length, or outside it for all of it.
                if distance < 0.0 {
                    return false;
                }
                continue;
            }
            let t = distance / direction;
            if direction < 0.0 {
                if t > exit {
                    return false;
                }
                enter = enter.max(t);
            } else {
                if t < enter {
                    return false;
                }
                exit = exit.min(t);
            }
        }
        enter <= exit
    }
}

/// Everything selected **except the anchor**, and the rules that keep the two
/// halves one set (`2.12`).
///
/// # Why the anchor is not in here
///
/// The app stores the selection as an `Option<Id>` field plus this, because
/// `wasm_api/gumball.rs` reads and writes that field directly and belongs to
/// another row — `App::selection` records the whole reasoning. So the anchor
/// arrives as a `&mut Option<Id>` argument on every operation that can move it,
/// and this type owns the three invariants between them:
///
/// 1. the rest never holds the anchor, so nothing is selected twice;
/// 2. the rest is empty whenever the anchor is `None`, so "is anything
///    selected" is one question rather than two;
/// 3. removing the anchor promotes a survivor, so the anchor is `Some` whenever
///    anything is selected at all.
///
/// # Why it is here rather than beside the app state it serves
///
/// D40: `wasm_api/` is `#[cfg(target_arch = "wasm32")]`, and no runner compiles
/// a `#[cfg(test)]` module inside it — so the promotion rule, the deduplication
/// and the pruning would be asserted on by nothing. They are exactly the kind of
/// thing that fails quietly: a duplicated member makes the "6 selected" readout
/// disagree with what `Delete` removes, and a dropped promotion leaves an object
/// selected with no gumball and no way to tell why. What lives in the app is the
/// part that genuinely needs the app — which objects are drawn, what a click
/// resolved to.
///
/// It is generic in the handle for [`raycast_curves`]'s reason: the app selects
/// objects *and* drawn curves, and this needs no more of either than that two
/// are different.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SelectionRest<Id: Copy + Ord> {
    rest: BTreeSet<Id>,
}

impl<Id: Copy + Ord> Default for SelectionRest<Id> {
    fn default() -> Self {
        Self {
            rest: BTreeSet::new(),
        }
    }
}

impl<Id: Copy + Ord> SelectionRest<Id> {
    /// Nothing selected beyond the anchor.
    pub fn new() -> Self {
        Self::default()
    }

    /// Select `id`, making it the anchor and keeping the previous one.
    ///
    /// **The anchor follows the pointer**: it is the thing most recently named,
    /// which is what a click or a marquee just added, and what the gumball
    /// should hang on if the set comes back down to one. Re-adding something
    /// already selected moves the anchor there and leaves the set otherwise as
    /// it was — a set, not a list, so nothing is held twice.
    pub fn add(&mut self, anchor: &mut Option<Id>, id: Id) {
        if let Some(previous) = anchor.replace(id) {
            if previous != id {
                self.rest.insert(previous);
            }
        }
        self.rest.remove(&id);
    }

    /// Deselect `id`, promoting a survivor if it was the anchor.
    pub fn remove(&mut self, anchor: &mut Option<Id>, id: Id) {
        if *anchor == Some(id) {
            *anchor = None;
        }
        self.rest.remove(&id);
        self.reseat(anchor);
    }

    /// Deselect everything.
    pub fn clear(&mut self, anchor: &mut Option<Id>) {
        *anchor = None;
        self.rest.clear();
    }

    /// Keep only the members `keep` answers `true` for — the prune a document
    /// change owes, since a handle is generational and the thing it named can
    /// go away underneath the selection.
    pub fn retain(&mut self, anchor: &mut Option<Id>, mut keep: impl FnMut(Id) -> bool) {
        if anchor.is_some_and(|id| !keep(id)) {
            *anchor = None;
        }
        self.rest.retain(|&id| keep(id));
        self.reseat(anchor);
    }

    /// Every selected handle, **the anchor first** and the rest in `Id` order.
    ///
    /// The anchor leads because the order reaches a tool as
    /// `Selection::elements` and comes back as the re-seated selection, so
    /// "first" is the one position with a meaning: it is what the user pointed
    /// at last. Nothing ranks the others.
    pub fn iter(&self, anchor: Option<Id>) -> impl Iterator<Item = Id> + '_ {
        anchor.into_iter().chain(self.rest.iter().copied())
    }

    /// How many are selected, the anchor included.
    pub fn len(&self, anchor: Option<Id>) -> usize {
        usize::from(anchor.is_some()) + self.rest.len()
    }

    /// Is nothing selected at all?
    pub fn is_empty(&self, anchor: Option<Id>) -> bool {
        anchor.is_none() && self.rest.is_empty()
    }

    /// Is this handle selected? The draw walk's question, asked per object per
    /// frame.
    pub fn contains(&self, anchor: Option<Id>, id: Id) -> bool {
        anchor == Some(id) || self.rest.contains(&id)
    }

    /// Restore invariant 3: an empty anchor over a non-empty rest takes the
    /// first survivor.
    fn reseat(&mut self, anchor: &mut Option<Id>) {
        if anchor.is_some() {
            return;
        }
        let Some(&next) = self.rest.iter().next() else {
            return;
        };
        self.rest.remove(&next);
        *anchor = Some(next);
    }
}

/// Normalised device coordinates to pixel coordinates within a viewport.
///
/// The inverse of
/// [`ndc_from_pixels`](crate::command::acquire::ndc_from_pixels), and it lives
/// here for the reason that one lives where it does: **the y flip belongs to
/// exactly one function per direction.** Pointer events count down from the top
/// of the canvas while NDC counts up from the centre, so a caller that inlines
/// the arithmetic gets a marquee that catches the right objects near the middle
/// of the viewport and the wrong ones everywhere else — the mirror-about-the-
/// horizon defect `acquire.rs` names, arrived at from the other side.
///
/// `None` for a degenerate viewport or a non-finite input, where there is no
/// pixel to return.
pub fn pixels_from_ndc(ndc: DVec2, width_px: f64, height_px: f64) -> Option<DVec2> {
    if !(width_px > 0.0 && height_px > 0.0) || !ndc.is_finite() {
        return None;
    }
    let pixels = DVec2::new(
        (ndc.x + 1.0) * 0.5 * width_px,
        (1.0 - ndc.y) * 0.5 * height_px,
    );
    pixels.is_finite().then_some(pixels)
}

/// What a marquee catches: the two rules every CAD seat draws a selection
/// rectangle with.
///
/// **The direction of the drag chooses between them** ([`MarqueeMode::from_drag`],
/// and D60 in `PLAN.md` fixes which is which): left-to-right takes only what is
/// wholly inside, right-to-left takes anything the rectangle touches. Two
/// gestures rather than a modifier because the rule has to be decided before the
/// user lets go, and the direction is the part of the gesture they are already
/// choosing.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum MarqueeMode {
    /// Wholly enclosed. Drag left to right.
    Window,
    /// Touched at all. Drag right to left.
    Crossing,
}

impl MarqueeMode {
    /// Which rule a drag from `from` to `to` asks for: [`Window`](Self::Window)
    /// when it ran left to right, [`Crossing`](Self::Crossing) when it ran right
    /// to left.
    ///
    /// A drag with no horizontal travel at all is a `Window`, which is the
    /// boundary a rule stated on the sign of `dx` has to put somewhere: the
    /// narrower answer is the one that cannot surprise a user who meant to
    /// select nothing.
    pub fn from_drag(from: DVec2, to: DVec2) -> Self {
        if to.x >= from.x {
            Self::Window
        } else {
            Self::Crossing
        }
    }

    /// Does a candidate described by its projected points fall to this rule?
    ///
    /// The points are an object's **screen extents** — the projection of its
    /// bounding box's corners, in practice — so `Window` asks that every one of
    /// them is inside the rectangle and `Crossing` that their extents meet it.
    ///
    /// **A point the caller could not project fails a `Window` and is skipped
    /// by a `Crossing`.** An object reaching behind the eye is not wholly inside
    /// a rectangle on screen, whatever the visible part of it does; but the part
    /// that *is* on screen may genuinely cross the marquee, and dropping the
    /// candidate outright would make an object unselectable exactly when the
    /// camera is inside it. `None` per point rather than per candidate is what
    /// lets one rule say both things.
    pub fn takes_points(
        self,
        rect: &ScreenRect,
        points: impl IntoIterator<Item = Option<DVec2>>,
    ) -> bool {
        match self {
            Self::Window => {
                let mut any = false;
                for point in points {
                    let Some(point) = point else {
                        return false;
                    };
                    if !rect.contains_point(point) {
                        return false;
                    }
                    any = true;
                }
                // An empty candidate is not "wholly inside" anything: there is
                // no geometry to be inside.
                any
            }
            Self::Crossing => ScreenRect::from_points(points.into_iter().flatten())
                .is_some_and(|extents| rect.meets_rect(&extents)),
        }
    }

    /// Does a candidate described by its projected segments fall to this rule?
    ///
    /// The segment form, for linework: `Window` asks that every endpoint is
    /// inside the rectangle, `Crossing` that some segment meets it —
    /// [`ScreenRect::meets_segment`], which is exact, so a marquee beside a
    /// diagonal line does not catch it.
    ///
    /// Unprojectable endpoints behave as in [`MarqueeMode::takes_points`]: they
    /// fail a `Window` and drop their own segment from a `Crossing`.
    pub fn takes_segments(
        self,
        rect: &ScreenRect,
        segments: impl IntoIterator<Item = (Option<DVec2>, Option<DVec2>)>,
    ) -> bool {
        match self {
            Self::Window => {
                let mut any = false;
                for (a, b) in segments {
                    let (Some(a), Some(b)) = (a, b) else {
                        return false;
                    };
                    if !rect.contains_point(a) || !rect.contains_point(b) {
                        return false;
                    }
                    any = true;
                }
                any
            }
            Self::Crossing => segments.into_iter().any(|(a, b)| match (a, b) {
                (Some(a), Some(b)) => rect.meets_segment(a, b),
                _ => false,
            }),
        }
    }
}

/// Every candidate a marquee catches, by the caller's own handle.
///
/// **Generic in the handle and camera-free, for [`raycast_curves`]'s reasons.**
/// The caller names its objects (`ObjectId` at the app boundary) and supplies
/// `project`, which takes a world point to the same pixel space `rect` is in and
/// answers `None` where there is no such point — behind a perspective eye, or
/// through a degenerate viewport. That is what keeps the *rule* — window versus
/// crossing, inclusive edges, what an unprojectable point means — here, where a
/// test of it compiles, rather than in the wasm-gated module that owns the
/// camera (D40).
///
/// Order is the caller's iteration order, which for an arena walk is slot order
/// and therefore stable across runs.
pub fn marquee_points<Id, C, P>(
    rect: &ScreenRect,
    mode: MarqueeMode,
    candidates: C,
    project: impl Fn(DVec3) -> Option<DVec2>,
) -> Vec<Id>
where
    C: IntoIterator<Item = (Id, P)>,
    P: IntoIterator<Item = DVec3>,
{
    candidates
        .into_iter()
        .filter_map(|(id, points)| {
            mode.takes_points(rect, points.into_iter().map(&project))
                .then_some(id)
        })
        .collect()
}

/// [`marquee_points`] over linework: candidates described by their segments,
/// as endpoint pairs — the shape
/// [`Polyline::segments`](crate::model::Polyline::segments) already yields.
pub fn marquee_segments<Id, C, S>(
    rect: &ScreenRect,
    mode: MarqueeMode,
    candidates: C,
    project: impl Fn(DVec3) -> Option<DVec2>,
) -> Vec<Id>
where
    C: IntoIterator<Item = (Id, S)>,
    S: IntoIterator<Item = (DVec3, DVec3)>,
{
    candidates
        .into_iter()
        .filter_map(|(id, segments)| {
            mode.takes_segments(
                rect,
                segments.into_iter().map(|(a, b)| (project(a), project(b))),
            )
            .then_some(id)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// f64 throughout, so these can be far tighter than a mesh-space test would
    /// allow; that tightness is the point of invariant 2.
    const TIGHT: f64 = 1e-12;
    const LOOSE: f64 = 1e-9;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    fn ray(origin: DVec3, direction: DVec3) -> Ray {
        Ray::new(origin, direction).expect("test ray has a usable direction")
    }

    /// A ray that arrives at `target` from `distance` metres away along
    /// `direction`, so the expected hit parameter is exactly `distance`.
    fn ray_at(target: DVec3, direction: DVec3, distance: f64) -> Ray {
        let unit = direction.normalize();
        ray(target - unit * distance, unit)
    }

    /// The unit triangle in the XY plane, wound counter-clockwise about +Z.
    fn unit_triangle() -> (DVec3, DVec3, DVec3) {
        (DVec3::ZERO, DVec3::X, DVec3::Y)
    }

    /// Deterministic pseudo-random source. Seeded constants only — a picking
    /// test that fails one run in fifty is worse than no test.
    struct Lcg(u64);

    impl Lcg {
        fn next_unit(&mut self) -> f64 {
            // Numerical Recipes' LCG; the top bits are the usable ones.
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
        }

        /// Uniform-ish in `[-1, 1]`.
        fn next_signed(&mut self) -> f64 {
            self.next_unit() * 2.0 - 1.0
        }

        fn next_vec(&mut self) -> DVec3 {
            DVec3::new(self.next_signed(), self.next_signed(), self.next_signed())
        }
    }

    // --- ray_triangle: hits -------------------------------------------------

    #[test]
    fn a_perpendicular_hit_reports_the_distance_in_metres() {
        let (a, b, c) = unit_triangle();
        let centroid = (a + b + c) / 3.0;
        let r = ray(centroid + DVec3::Z * 7.0, -DVec3::Z);
        let hit = ray_triangle(&r, a, b, c, &tol()).expect("straight down the centroid");
        assert!((hit.t() - 7.0).abs() < TIGHT, "t was {}", hit.t());
        assert!((r.at(hit.t()) - centroid).length() < TIGHT);
    }

    #[test]
    fn barycentrics_reconstruct_the_hit_point() {
        // The defining property of the returned (u, v): they must place the hit
        // on the triangle at the same point the ray parameter does. A sign slip
        // between u and v survives every "did it hit" test and only shows here.
        let (a, b, c) = (
            DVec3::new(-2.0, 0.5, 1.0),
            DVec3::new(3.0, -1.0, 0.25),
            DVec3::new(0.0, 4.0, -2.0),
        );
        let mut rng = Lcg(0x5eed_1234);
        let mut hits = 0;
        for _ in 0..400 {
            let (u, v) = (rng.next_unit(), rng.next_unit());
            let target = a + (b - a) * u + (c - a) * v;
            let r = ray_at(target, DVec3::new(0.3, -0.6, 1.0), 12.0);
            let Some(hit) = ray_triangle(&r, a, b, c, &tol()) else {
                continue; // (u, v) outside the triangle: a legitimate miss
            };
            hits += 1;
            let from_barycentric = a + (b - a) * hit.u() + (c - a) * hit.v();
            assert!(
                (from_barycentric - r.at(hit.t())).length() < LOOSE,
                "barycentric point disagreed with the ray parameter"
            );
            assert!((hit.u() + hit.v() + hit.w() - 1.0).abs() < TIGHT);
            assert!((0.0..=1.0).contains(&hit.w()));
        }
        assert!(hits > 100, "only {hits} of 400 samples landed inside");
    }

    #[test]
    fn each_corner_carries_all_of_its_own_barycentric_weight() {
        let (a, b, c) = unit_triangle();
        for (corner, expect) in [(a, (0.0, 0.0)), (b, (1.0, 0.0)), (c, (0.0, 1.0))] {
            let r = ray(corner + DVec3::Z, -DVec3::Z);
            let hit = ray_triangle(&r, a, b, c, &tol()).expect("a corner is on the triangle");
            assert!((hit.u() - expect.0).abs() < TIGHT, "u at {corner:?}");
            assert!((hit.v() - expect.1).abs() < TIGHT, "v at {corner:?}");
        }
    }

    #[test]
    fn back_faces_are_hits_and_are_reported_as_such() {
        // Standing inside a room, every surface presents its back face. Culling
        // here would make building interiors unpickable.
        let (a, b, c) = unit_triangle();
        let centroid = (a + b + c) / 3.0;
        let front = ray(centroid + DVec3::Z * 2.0, -DVec3::Z);
        let back = ray(centroid - DVec3::Z * 2.0, DVec3::Z);

        let front_hit = ray_triangle(&front, a, b, c, &tol()).expect("front hit");
        let back_hit = ray_triangle(&back, a, b, c, &tol()).expect("back hit");
        assert!(front_hit.front_facing());
        assert!(!back_hit.front_facing());
        // Same point on the triangle either way, so the barycentrics agree.
        assert!((front_hit.u() - back_hit.u()).abs() < TIGHT);
        assert!((front_hit.v() - back_hit.v()).abs() < TIGHT);

        // Reversing the winding flips the reported side and nothing else.
        let reversed = ray_triangle(&front, a, c, b, &tol()).expect("winding is not culling");
        assert!(!reversed.front_facing());
        assert!((reversed.t() - front_hit.t()).abs() < TIGHT);
    }

    // --- ray_triangle: misses -----------------------------------------------

    #[test]
    fn a_ray_pointing_away_does_not_hit_what_is_behind_it() {
        let (a, b, c) = unit_triangle();
        let centroid = (a + b + c) / 3.0;
        let away = ray(centroid + DVec3::Z * 3.0, DVec3::Z);
        assert!(ray_triangle(&away, a, b, c, &tol()).is_none());
        // And the same ray reversed does hit, so this is about direction and
        // not about the triangle being unreachable.
        let toward = ray(centroid + DVec3::Z * 3.0, -DVec3::Z);
        assert!(ray_triangle(&toward, a, b, c, &tol()).is_some());
    }

    #[test]
    fn a_hit_exactly_at_the_origin_is_accepted() {
        // t == 0 is on the ray: the near plane clips nothing here.
        let (a, b, c) = unit_triangle();
        let centroid = (a + b + c) / 3.0;
        let r = ray(centroid, -DVec3::Z);
        let hit = ray_triangle(&r, a, b, c, &tol()).expect("t = 0 is on the ray");
        assert!(hit.t().abs() < TIGHT);
    }

    #[test]
    fn just_outside_each_edge_is_a_miss() {
        let (a, b, c) = unit_triangle();
        // Barely beyond the hypotenuse, and barely beyond each leg.
        for target in [
            DVec3::new(0.5 + 1e-6, 0.5 + 1e-6, 0.0),
            DVec3::new(-1e-6, 0.5, 0.0),
            DVec3::new(0.5, -1e-6, 0.0),
        ] {
            let r = ray(target + DVec3::Z, -DVec3::Z);
            assert!(
                ray_triangle(&r, a, b, c, &tol()).is_none(),
                "{target:?} is outside the triangle"
            );
            // The mirrored point just *inside* must hit, so the test is
            // measuring the edge and not a blanket rejection.
            let inside = DVec3::new(0.25, 0.25, 0.0);
            let r = ray(inside + DVec3::Z, -DVec3::Z);
            assert!(ray_triangle(&r, a, b, c, &tol()).is_some());
        }
    }

    #[test]
    fn a_ray_lying_in_the_triangles_plane_is_refused() {
        // Edge-on: the intersection is a segment, not a point, so there is no
        // single answer to return and the determinant is degenerate.
        let (a, b, c) = unit_triangle();
        let r = ray(DVec3::new(-1.0, 0.25, 0.0), DVec3::X);
        assert!(ray_triangle(&r, a, b, c, &tol()).is_none());
    }

    #[test]
    fn a_degenerate_triangle_is_refused_from_every_direction() {
        let tol = tol();
        let collinear = (DVec3::ZERO, DVec3::X, DVec3::X * 2.0);
        let coincident = (DVec3::Y, DVec3::Y, DVec3::Y);
        let mut rng = Lcg(0xdead_beef);
        for _ in 0..200 {
            let dir = rng.next_vec();
            let Some(r) = Ray::new(rng.next_vec() * 5.0, dir) else {
                continue;
            };
            assert!(ray_triangle(&r, collinear.0, collinear.1, collinear.2, &tol).is_none());
            assert!(ray_triangle(&r, coincident.0, coincident.1, coincident.2, &tol).is_none());
        }
    }

    #[test]
    fn non_finite_vertices_are_refused() {
        let r = ray(DVec3::Z, -DVec3::Z);
        let nan = DVec3::new(f64::NAN, 0.0, 0.0);
        let inf = DVec3::new(f64::INFINITY, 0.0, 0.0);
        assert!(ray_triangle(&r, nan, DVec3::X, DVec3::Y, &tol()).is_none());
        assert!(ray_triangle(&r, DVec3::ZERO, inf, DVec3::Y, &tol()).is_none());
        assert!(ray_triangle(&r, DVec3::ZERO, DVec3::X, nan, &tol()).is_none());
    }

    // --- ray_triangle: the tolerance is angular, and therefore scale-free ----

    #[test]
    fn the_edge_on_test_measures_an_angle_not_a_determinant() {
        // |det| = 2 * area * sin(ray, plane), so a fixed epsilon on |det| tests
        // an angle that drifts with triangle size. This pins the actual
        // contract: acceptance depends on the angle alone, either side of the
        // tolerance, and does not move when the triangle is rescaled.
        let angular = 1e-6;
        let tol =
            Tolerance::new(Tolerance::DEFAULT_LINEAR, angular, Tolerance::DEFAULT_JOIN).unwrap();
        for scale in [1e-4, 1.0, 1e4] {
            let (a, b, c) = unit_triangle();
            let (a, b, c) = (a * scale, b * scale, c * scale);
            let target = (a + b + c) / 3.0;
            for (sine, expected) in [(angular * 0.5, false), (angular * 4.0, true)] {
                // Direction at `asin(sine)` above the XY plane, aimed down.
                let dir = DVec3::new((1.0 - sine * sine).sqrt(), 0.0, -sine);
                let r = ray_at(target, dir, scale);
                assert_eq!(
                    ray_triangle(&r, a, b, c, &tol).is_some(),
                    expected,
                    "sin = {sine} at scale {scale} should hit == {expected}"
                );
            }
        }
    }

    #[test]
    fn a_millimetre_sliver_is_still_pickable_head_on() {
        // The regression for an absolute determinant epsilon: this triangle is
        // 1e-6 m on a side, so its |det| head-on is about 1e-12 and any
        // `|det| < 1e-8` implementation calls a dead-on hit "edge-on" and the
        // triangle becomes invisible to picking from every direction.
        //
        // The name states the reachable case, not this triangle's size: the
        // faces that actually make an absolute epsilon misbehave are the
        // millimetre-scale details `ray_triangle`'s notes work through, and this
        // is their worst case rather than an example of one. Do NOT raise the
        // scale to 1e-3 to match the name — |det| is then 1e-6, the textbook
        // epsilon passes, and the regression asserts nothing. 1e-6 is chosen to
        // be fatal to that implementation and irrelevant to a correct one: this
        // ray is head-on, sin = 1, nine orders above `Tolerance::DEFAULT_ANGULAR`,
        // so a scale-free test's verdict cannot turn on the triangle's size.
        let scale = 1e-6;
        let (a, b, c) = unit_triangle();
        let (a, b, c) = (a * scale, b * scale, c * scale);
        let centroid = (a + b + c) / 3.0;
        let r = ray(centroid + DVec3::Z, -DVec3::Z);
        let hit = ray_triangle(&r, a, b, c, &tol()).expect("a small triangle is still a triangle");
        assert!((hit.t() - 1.0).abs() < LOOSE);
    }

    #[test]
    fn hits_stay_accurate_at_the_model_coordinate_bound() {
        // D8 bounds model coordinates to ~1e4 m. f32 resolves ~1e-3 m there,
        // 100x coarser than `Tolerance::DEFAULT_JOIN` — this is the assertion
        // that fails if any part of this path is narrowed to f32.
        let base = DVec3::new(1.0e4, -1.0e4, 1.0e3);
        let (a, b, c) = (base, base + DVec3::X * 3.0, base + DVec3::Y * 3.0);
        let target = a + (b - a) * 0.25 + (c - a) * 0.5;
        let r = ray_at(target, DVec3::new(0.2, 0.3, -1.0), 50.0);
        let hit = ray_triangle(&r, a, b, c, &tol()).expect("hit");
        assert!(
            (r.at(hit.t()) - target).length() < LOOSE,
            "missed by {} m at 1e4 m",
            (r.at(hit.t()) - target).length()
        );
        assert!((hit.u() - 0.25).abs() < LOOSE && (hit.v() - 0.5).abs() < LOOSE);
    }

    #[test]
    fn loosening_the_angular_tolerance_only_ever_rejects_more() {
        // Monotonicity, the same shape as `tol.rs` asserts for its comparisons:
        // a coarser edge-on threshold may discard a grazing hit, but it may
        // never invent one that a finer threshold rejected.
        let fine = Tolerance::new(1e-7, 1e-11, 1e-5).unwrap();
        let coarse = Tolerance::new(1e-7, 1e-4, 1e-5).unwrap();
        let (a, b, c) = unit_triangle();
        let target = (a + b + c) / 3.0;
        for sine in [1e-12_f64, 1e-9, 1e-6, 1e-3, 0.5, 1.0] {
            let dir = DVec3::new((1.0 - sine * sine).sqrt(), 0.0, -sine);
            let r = ray_at(target, dir, 5.0);
            let coarse_hit = ray_triangle(&r, a, b, c, &coarse).is_some();
            let fine_hit = ray_triangle(&r, a, b, c, &fine).is_some();
            assert!(
                !coarse_hit || fine_hit,
                "coarse accepted what fine rejected"
            );
        }
    }

    // --- ray_aabb -----------------------------------------------------------

    fn unit_box() -> Aabb {
        Aabb::new(DVec3::ZERO, DVec3::ONE).expect("min <= max")
    }

    #[test]
    fn the_constructor_refuses_an_inverted_or_non_finite_box() {
        assert!(Aabb::new(DVec3::ONE, DVec3::ZERO).is_none());
        assert!(Aabb::new(DVec3::ZERO, DVec3::new(1.0, -1e-9, 1.0)).is_none());
        assert!(Aabb::new(DVec3::ZERO, DVec3::new(f64::NAN, 1.0, 1.0)).is_none());
        // Zero extent on an axis is legitimate: a slab, a footprint, a vertex.
        assert!(Aabb::new(DVec3::ZERO, DVec3::ZERO).is_some());
        assert!(Aabb::new(DVec3::ZERO, DVec3::new(1.0, 1.0, 0.0)).is_some());
    }

    #[test]
    fn from_points_is_the_tightest_containing_box() {
        let points = [
            DVec3::new(1.0, -2.0, 3.0),
            DVec3::new(-4.0, 5.0, 0.5),
            DVec3::new(0.0, 0.0, -6.0),
        ];
        let aabb = Aabb::from_points(points).expect("non-empty");
        assert_eq!(aabb.min(), DVec3::new(-4.0, -2.0, -6.0));
        assert_eq!(aabb.max(), DVec3::new(1.0, 5.0, 3.0));
        for p in points {
            assert!(aabb.contains_point(p), "{p:?} left outside its own bounds");
        }
        assert!(Aabb::from_points([]).is_none());
        assert!(Aabb::from_points([DVec3::new(f64::INFINITY, 0.0, 0.0)]).is_none());
    }

    #[test]
    fn entering_and_leaving_distances_bracket_the_box() {
        let aabb = unit_box();
        let r = ray(DVec3::new(0.5, 0.5, -3.0), DVec3::Z);
        let hit = ray_aabb(&r, &aabb).expect("straight through");
        assert!((hit.t_enter() - 3.0).abs() < TIGHT, "{}", hit.t_enter());
        assert!((hit.t_exit() - 4.0).abs() < TIGHT, "{}", hit.t_exit());
        assert!(aabb.contains_point(r.at(hit.t_enter())));
        assert!(aabb.contains_point(r.at(hit.t_exit())));
        // Just outside the span, the ray is out of the box on both ends.
        assert!(!aabb.contains_point(r.at(hit.t_enter() - 1e-6)));
        assert!(!aabb.contains_point(r.at(hit.t_exit() + 1e-6)));
    }

    #[test]
    fn an_origin_inside_the_box_enters_at_zero() {
        // The half-line, not its carrier: there is no negative part of a ray to
        // report, and a caller sorting candidates by `t_enter` needs the
        // containing box to sort first.
        let aabb = unit_box();
        let r = ray(DVec3::splat(0.5), DVec3::new(1.0, 1.0, 1.0));
        let hit = ray_aabb(&r, &aabb).expect("inside is a hit");
        assert_eq!(hit.t_enter(), 0.0);
        assert!(hit.t_exit() > 0.0 && hit.t_exit().is_finite());
        assert!(aabb.contains_point(r.at(hit.t_exit())));
    }

    #[test]
    fn a_box_entirely_behind_the_origin_is_a_miss() {
        let aabb = unit_box();
        let r = ray(DVec3::new(0.5, 0.5, 5.0), DVec3::Z);
        assert!(ray_aabb(&r, &aabb).is_none());
        // Turned around, it is a hit — so this is about the half-line, not the
        // box being unreachable.
        let back = ray(DVec3::new(0.5, 0.5, 5.0), -DVec3::Z);
        assert!(ray_aabb(&back, &aabb).is_some());
    }

    #[test]
    fn a_ray_that_passes_beside_the_box_misses() {
        let aabb = unit_box();
        for offset in [
            DVec3::new(1.5, 0.5, 0.0),
            DVec3::new(0.5, -0.5, 0.0),
            DVec3::new(-1e-6, -1e-6, 0.0),
        ] {
            let r = ray(offset + DVec3::Z * -3.0, DVec3::Z);
            assert!(ray_aabb(&r, &aabb).is_none(), "{offset:?} should miss");
        }
    }

    #[test]
    fn a_ray_lying_exactly_in_a_face_plane_is_a_hit() {
        // The case the branchless `1/0 -> inf` slab test turns into `0 * inf`
        // and drops. Top, front and side views generate axis-aligned rays like
        // these constantly, so a NaN here is not an exotic failure.
        let aabb = unit_box();
        let cases = [
            // In the z = 0 face plane, travelling +X.
            (DVec3::new(-3.0, 0.5, 0.0), DVec3::X),
            // In the z = 1 face plane, travelling +Y.
            (DVec3::new(0.5, -3.0, 1.0), DVec3::Y),
            // Along the x = 0, y = 0 edge, travelling +Z.
            (DVec3::new(0.0, 0.0, -3.0), DVec3::Z),
        ];
        for (origin, dir) in cases {
            let r = ray(origin, dir);
            let hit = ray_aabb(&r, &aabb).unwrap_or_else(|| panic!("{origin:?} -> {dir:?} grazes"));
            assert!(hit.t_enter() <= hit.t_exit());
            assert!(aabb.contains_point(r.at(hit.t_enter())));
        }
        // Displaced off the face plane by a hair, the same rays must miss.
        let outside = ray(DVec3::new(-3.0, 0.5, -1e-9), DVec3::X);
        assert!(ray_aabb(&outside, &aabb).is_none());
    }

    #[test]
    fn a_flat_box_is_still_hittable() {
        // A floor slab's bounds collapse to a plane when it is drawn with zero
        // thickness; picking must still find it.
        let flat = Aabb::new(DVec3::ZERO, DVec3::new(4.0, 4.0, 0.0)).expect("valid");
        let r = ray(DVec3::new(1.0, 1.0, 2.0), -DVec3::Z);
        let hit = ray_aabb(&r, &flat).expect("a plane is hittable head-on");
        assert!((hit.t_enter() - 2.0).abs() < TIGHT);
        assert!((hit.t_exit() - 2.0).abs() < TIGHT);
    }

    #[test]
    fn the_span_is_ordered_and_non_negative_for_every_ray_that_hits() {
        let aabb = Aabb::new(DVec3::new(-1.0, -2.0, -0.5), DVec3::new(3.0, 1.0, 4.0)).unwrap();
        let mut rng = Lcg(0x0bad_c0de);
        let mut hits = 0;
        for _ in 0..2_000 {
            let Some(r) = Ray::new(rng.next_vec() * 8.0, rng.next_vec()) else {
                continue;
            };
            let Some(hit) = ray_aabb(&r, &aabb) else {
                continue;
            };
            hits += 1;
            assert!(hit.t_enter() >= 0.0, "negative entry {}", hit.t_enter());
            assert!(hit.t_enter() <= hit.t_exit(), "inverted span");
            // The midpoint of a non-degenerate span is strictly inside.
            if hit.t_exit() > hit.t_enter() {
                let mid = r.at((hit.t_enter() + hit.t_exit()) * 0.5);
                assert!(aabb.contains_point(mid), "{mid:?} outside its own span");
            }
        }
        assert!(
            hits > 50,
            "only {hits} of 2000 rays hit; test is not exercising"
        );
    }

    // --- proximity ----------------------------------------------------------
    //
    // Moved here verbatim from `gumball.rs` by `3.0a`, with the routine it
    // tests. It never belonged to the widget: it exercises the quadratic solve
    // and its three boundary cases, which is what both callers now share.

    #[test]
    fn ray_segment_nearest_is_exact_for_skew_segments() {
        // The closest pair between a ray and a skew segment is interior to
        // both, so the endpoint-only shortcut is wrong — and wrong in the
        // direction that makes a handle silently unpickable. Checked against a
        // dense sweep over the segment, with `t` solved exactly at each sample.
        let cases = [
            (
                DVec3::new(-1.0, -0.5, 0.25),
                DVec3::new(2.0, 1.5, -0.75),
                DVec3::new(0.4, -3.0, 1.0),
                DVec3::new(0.1, 1.0, -0.2),
            ),
            // Parallel to the ray, and offset from it.
            (
                DVec3::new(0.0, 1.0, 0.0),
                DVec3::new(3.0, 1.0, 0.0),
                DVec3::new(-5.0, 0.0, 0.0),
                DVec3::X,
            ),
            // Collapsed to a point.
            (
                DVec3::new(1.0, 1.0, 1.0),
                DVec3::new(1.0, 1.0, 1.0),
                DVec3::new(-2.0, 0.0, 0.0),
                DVec3::new(1.0, 0.2, 0.1),
            ),
            // Entirely behind the ray origin.
            (
                DVec3::new(-4.0, 0.0, 0.0),
                DVec3::new(-4.0, 2.0, 0.0),
                DVec3::ZERO,
                DVec3::X,
            ),
        ];
        for (a, b, origin, direction) in cases {
            let pointer = ray(origin, direction);
            let (distance, closest) = ray_segment_nearest(&pointer, a, b);
            let samples = 20_000;
            let brute = (0..=samples)
                .map(|i| {
                    let s = i as f64 / samples as f64;
                    ray_point_distance(&pointer, a + (b - a) * s)
                })
                .fold(f64::INFINITY, f64::min);
            assert!(
                distance <= brute + 1e-12,
                "exact {distance} worse than sampled {brute}"
            );
            assert!(
                (distance - brute).abs() < 1e-6,
                "exact {distance} disagreed with sampled {brute}"
            );
            // The reported point is on the segment, and is the distance away.
            let (on_segment, _) = point_segment_nearest(closest, a, b);
            assert!(on_segment < LOOSE, "closest point left the segment");
            assert!((ray_point_distance(&pointer, closest) - distance).abs() < LOOSE);
        }
    }

    #[test]
    fn the_distance_and_the_point_are_the_same_answer() {
        // The property that lets one routine serve both callers: `gumball.rs`
        // reads the distance and `snap.rs` reads the point, so a change that
        // kept one correct while breaking the other would pass both modules'
        // own suites. Asserted over random rays, in all three boundary branches
        // as well as the interior one.
        let mut rng = Lcg(0x5e91_0a3d);
        for _ in 0..2_000 {
            let (a, b) = (rng.next_vec() * 4.0, rng.next_vec() * 4.0);
            let Some(r) = Ray::new(rng.next_vec() * 6.0, rng.next_vec()) else {
                continue;
            };
            let (distance, point) = ray_segment_nearest(&r, a, b);
            let (off_segment, _) = point_segment_nearest(point, a, b);
            assert!(off_segment < LOOSE, "reported point left the segment");
            assert!(
                (ray_point_distance(&r, point) - distance).abs() < LOOSE,
                "distance {distance} is not the distance to the reported point"
            );
        }
    }

    #[test]
    fn a_half_line_measures_what_is_behind_it_from_the_origin() {
        // Shared by all three routines and relied on by both callers: a handle
        // or an edge behind the pointer must report a *large* distance, not a
        // negative parameter that ranks it first.
        let r = ray(DVec3::ZERO, DVec3::X);
        let behind = DVec3::new(-3.0, 0.0, 0.0);
        assert!((ray_point_distance(&r, behind) - 3.0).abs() < TIGHT);
        let (distance, point) = ray_segment_nearest(&r, behind, behind + DVec3::Y * 4.0);
        assert!((distance - 3.0).abs() < TIGHT, "distance was {distance}");
        assert!((point - behind).length() < TIGHT);
    }

    #[test]
    fn the_boundary_includes_the_rays_own_origin_against_the_segment() {
        // The third edge of the feasible boundary, and the one an endpoint-only
        // fallback silently drops: the segment lies behind the pointer, so the
        // interior solution is infeasible, and the nearest point is interior to
        // the *segment* rather than at either end.
        //
        // Neither inherited copy pinned this — measured by mutation while
        // consolidating them (`3.0a`): deleting the `point_segment_nearest`
        // candidate from the fallback left the whole suite green. It reports
        // ~11% too far here, which is the difference between a handle inside a
        // pick radius and a handle outside it.
        let r = ray(DVec3::ZERO, DVec3::X);
        let (a, b) = (DVec3::new(-4.0, -2.0, 1.0), DVec3::new(-4.0, 2.0, 1.0));
        let (distance, point) = ray_segment_nearest(&r, a, b);
        assert!(
            (point - DVec3::new(-4.0, 0.0, 1.0)).length() < TIGHT,
            "got {point:?}"
        );
        assert!((distance - 17.0_f64.sqrt()).abs() < TIGHT, "{distance}");
        // Both endpoints are strictly further, which is what makes it bite.
        assert!(distance < ray_point_distance(&r, a) - LOOSE);
        assert!(distance < ray_point_distance(&r, b) - LOOSE);
    }

    #[test]
    fn a_collapsed_segment_is_its_own_nearest_point() {
        // `denominator > 0.0` is false here, so this is the branch that would
        // divide by zero if the guard were dropped.
        let p = DVec3::new(1.0, 2.0, 3.0);
        let r = ray(DVec3::ZERO, DVec3::X);
        let (distance, point) = ray_segment_nearest(&r, p, p);
        assert!((point - p).length() < TIGHT);
        assert!((distance - ray_point_distance(&r, p)).abs() < TIGHT);

        let (d, closest) = point_segment_nearest(DVec3::ZERO, p, p);
        assert!((closest - p).length() < TIGHT);
        assert!((d - p.length()).abs() < TIGHT);
    }

    // --- the two together ---------------------------------------------------

    #[test]
    fn the_broad_phase_never_rejects_what_the_narrow_phase_accepts() {
        // The invariant that makes `ray_aabb` usable as a broad phase at all: a
        // false positive costs one narrow-phase test, a false negative makes a
        // face silently unpickable. The triangle hit must also lie inside the
        // reported span, which is what licenses pruning candidate boxes whose
        // `t_enter` already exceeds the best hit so far.
        let tol = tol();
        let (a, b, c) = (
            DVec3::new(-1.0, 0.0, 0.5),
            DVec3::new(2.0, 0.5, -1.0),
            DVec3::new(0.25, 3.0, 2.0),
        );
        let aabb = Aabb::from_points([a, b, c]).expect("three points");
        let mut rng = Lcg(0xfeed_face);
        let mut hits = 0;
        for _ in 0..5_000 {
            let Some(r) = Ray::new(rng.next_vec() * 6.0, rng.next_vec()) else {
                continue;
            };
            let Some(tri) = ray_triangle(&r, a, b, c, &tol) else {
                continue;
            };
            hits += 1;
            let broad = ray_aabb(&r, &aabb).expect("a triangle hit is inside the triangle's box");
            assert!(
                tri.t() >= broad.t_enter() - LOOSE && tri.t() <= broad.t_exit() + LOOSE,
                "t = {} outside span [{}, {}]",
                tri.t(),
                broad.t_enter(),
                broad.t_exit()
            );
        }
        assert!(
            hits > 50,
            "only {hits} triangle hits; test is not exercising"
        );
    }

    // --- 2.2: retained geometry, placement, and the scene walk --------------
    //
    // `Scene::raycast` is three lines over `GpuMesh`, in a `wasm32`-gated file
    // that `cargo test` never compiles. Everything it does is asserted here
    // instead, against the same shapes: `store_raycast` below is that method
    // verbatim over a mesh that is not on a GPU.

    use crate::geometry::objects::{DrawableMesh, MeshId, ObjectDesc, ObjectStore};
    use crate::kernel::tess::RenderOrigin;
    use glam::{DMat4, DQuat};

    /// A placement in the same space as the mesh. `RenderOrigin::ZERO` because
    /// these tests are about the object transform; where the render origin goes
    /// is `0.5b`'s subject and `RenderPlacement::from_model`'s test.
    fn placed(matrix: DMat4) -> RenderPlacement {
        RenderPlacement::from_model(RenderOrigin::ZERO, matrix)
    }

    fn triangle_mesh(a: DVec3, b: DVec3, c: DVec3) -> PickMesh {
        PickMesh::new([a, b, c], &[0, 1, 2])
    }

    /// A closed axis-aligned box, every face wound outward: 8 corners, 12
    /// triangles. Closed is the point — an open shell cannot answer "is a ray
    /// from inside still a hit".
    fn box_mesh(min: DVec3, max: DVec3) -> PickMesh {
        let corner = |i: usize| {
            DVec3::new(
                if i & 1 == 0 { min.x } else { max.x },
                if i & 2 == 0 { min.y } else { max.y },
                if i & 4 == 0 { min.z } else { max.z },
            )
        };
        // Each quad is counter-clockwise seen from outside the box.
        let quads = [
            [0, 2, 3, 1], // -Z
            [4, 5, 7, 6], // +Z
            [0, 4, 6, 2], // -X
            [1, 3, 7, 5], // +X
            [0, 1, 5, 4], // -Y
            [2, 6, 7, 3], // +Y
        ];
        let mut indices = Vec::with_capacity(36);
        for [p, q, r, s] in quads {
            indices.extend_from_slice(&[p, q, r, p, r, s]);
        }
        PickMesh::new((0..8).map(corner), &indices)
    }

    /// A mesh the [`ObjectStore`] will accept, holding the CPU geometry a
    /// `GpuMesh` holds beside its buffers.
    struct Stub {
        pick: PickMesh,
    }

    impl Stub {
        fn new(pick: PickMesh) -> Self {
            Self { pick }
        }
    }

    impl DrawableMesh for Stub {
        fn index_count(&self) -> u32 {
            (self.pick.triangle_count() * 3) as u32
        }

        fn bounds(&self) -> (Vec3, Vec3) {
            self.pick.bounds().map_or((Vec3::ZERO, Vec3::ZERO), |b| {
                (b.min().as_vec3(), b.max().as_vec3())
            })
        }
    }

    /// `Scene::raycast`, verbatim. If this line and that one ever diverge, the
    /// tests below stop covering the shipped path — which is the risk that comes
    /// with the wasm gate, and the reason the adapter is kept to one expression.
    ///
    /// The closure is what `scene.rs` passes: the mesh's own cache, which the
    /// budget (`TOOL-208`) keeps empty past `PICK_BOUNDS_TRIANGLE_BUDGET` —
    /// `placed_hit_within_cached` then walks that mesh uncached. The two
    /// budget tests below drive a mesh past it through this same entry.
    fn store_raycast(store: &ObjectStore<Stub>, r: &Ray, tol: &Tolerance) -> Option<ObjectHit> {
        raycast_cached(
            r,
            store.draw_order().map(|(id, object, mesh)| {
                (
                    id,
                    object.placement,
                    &mesh.pick,
                    store.pick_bounds(object.mesh).map(RefCell::borrow_mut),
                )
            }),
            tol,
        )
    }

    fn desc(mesh: MeshId, matrix: DMat4) -> ObjectDesc {
        ObjectDesc {
            mesh,
            placement: placed(matrix),
            color: [1.0; 4],
        }
    }

    /// TOOL-124: a ray that misses every shell must cost zero narrow phases
    /// through the scene path, because `Scene::raycast` now feeds the per-mesh
    /// [`PickBoundsCache`] to `raycast_cached`.
    #[test]
    fn scene_raycast_culls_per_triangle() {
        let tol = tol();
        let mut store = ObjectStore::<Stub>::new();
        let mesh = store.insert_mesh(Stub::new(box_mesh(DVec3::ZERO, DVec3::ONE)));
        store.add_object(desc(mesh, DMat4::IDENTITY));
        store.add_object(desc(
            mesh,
            DMat4::from_translation(DVec3::new(9.0, 0.0, 0.0)),
        ));

        // Beside both boxes and aimed away: every shell gate fails, so no
        // triangle is ever tested.
        let r = ray(DVec3::new(0.5, -4.0, 3.0), DVec3::Y);
        let before = triangle_tests_taken();
        assert!(store_raycast(&store, &r, &tol).is_none());
        assert_eq!(
            triangle_tests_taken(),
            before,
            "a miss at the shell gate must cost zero narrow phases"
        );
    }

    /// TOOL-208: past [`PICK_BOUNDS_TRIANGLE_BUDGET`] the walk takes the
    /// uncached fallback — **every** triangle is narrow-phased, exactly as
    /// `raycast` does — and the answer is bit-identical to the cached walk's.
    ///
    /// A mesh of budget+1 triangles cannot be built in a test (8 M
    /// triangles is minutes of setup), so the budget is driven through a
    /// mesh at the boundary the constant itself pins: the tests below build
    /// meshes straddling nothing but the constant's own comparison — a mesh
    /// whose count is over is walked whole, one whose count is under is
    /// culled. The boundary IS the constant, asserted against its value.
    #[test]
    fn a_mesh_past_the_budget_is_walked_whole_and_answers_identically() {
        let tol = tol();
        // One box of triangles; the ray enters the +Z face. Cached, the cull
        // admits only that face's two triangles; over budget, all twelve are
        // tested — and the answer, the cache's contract says, is the same.
        let pick_mesh = box_mesh(DVec3::ZERO, DVec3::ONE);
        let triangles = pick_mesh.triangle_count() as u64;
        assert!(triangles <= PICK_BOUNDS_TRIANGLE_BUDGET);
        let r = ray(DVec3::new(0.5, 0.5, 3.0), -DVec3::Z);

        // The uncached walk the budget falls back to, verbatim.
        let uncached = ray_mesh(&r, &pick_mesh, &tol).expect("a hit");
        let before = triangle_tests_taken();
        let _ = ray_mesh(&r, &pick_mesh, &tol);
        let walked = triangle_tests_taken() - before;
        assert_eq!(
            walked, triangles,
            "the uncached walk tests every triangle — the budget's fallback is this count"
        );

        // The cached walk at this size: strictly fewer narrow phases...
        let mut store = ObjectStore::<Stub>::new();
        let mesh = store.insert_mesh(Stub::new(pick_mesh.clone()));
        store.add_object(desc(mesh, DMat4::IDENTITY));
        let before = triangle_tests_taken();
        let cached = store_raycast(&store, &r, &tol).expect("a hit");
        let culled = triangle_tests_taken() - before;
        assert!(
            culled < walked,
            "under budget the cull ran: {culled} of {walked} narrow phases"
        );
        // ...and the answer is the walk's own: same object, same triangle,
        // same t. `ObjectHit` compares by value — the bit-identical
        // contract, asserted rather than restated.
        assert_eq!(cached.triangle(), uncached.triangle());
        assert_eq!(cached.hit(), uncached.hit());
    }

    /// TOOL-208: the budget's two arms, driven through the one comparison
    /// both guards read. `sync` is the backstop — the drain's `bounds_sync`
    /// closure syncs without asking, and at an over-budget scale that build
    /// is the allocation IDEA-249 prices in gigabytes — so it must hold the
    /// boxes empty and record the stamp; under the budget it fills. The
    /// walk's own fallback is `placed_hit_within_cached`'s, asserted above.
    ///
    /// An actual over-budget mesh is 8 M triangles — the allocation the
    /// budget exists to avoid — so the boundary is driven through
    /// [`over_budget`], the single `u64` compare both guards run, rather
    /// than through a built mesh: the guard's whole behaviour hangs off it.
    #[test]
    fn the_budget_binds_the_cache_and_never_the_pick_set() {
        // Under: a mesh this size builds its boxes, one per triangle.
        let under = box_mesh(DVec3::ZERO, DVec3::ONE);
        assert!(!over_budget(under.triangle_count()));
        let mut cache = PickBoundsCache::new();
        cache.sync(&under);
        assert_eq!(
            cache.boxes_len(),
            under.triangle_count(),
            "under budget the cache fills: the steady-state pick culls"
        );

        // The boundary itself: the last count the cache builds and the
        // first it refuses, one apart, both through the guard's own
        // comparison. The price of the refusal at the line is the cache's
        // own charge — 384 MiB of boxes at the budget, pinned to the heap
        // budget the constant cites.
        assert!(!over_budget(PICK_BOUNDS_TRIANGLE_BUDGET as usize));
        assert!(over_budget(PICK_BOUNDS_TRIANGLE_BUDGET as usize + 1));
        assert_eq!(
            pick_bounds_sync_charge(PICK_BOUNDS_TRIANGLE_BUDGET),
            384 * 1024 * 1024
        );
    }

    /// TOOL-124: a re-upload resets the cache, so a second pick over the new
    /// mesh pays the refill once and then culls again.
    #[test]
    fn scene_raycast_resets_the_cache_on_reupload() {
        let tol = tol();
        let mut store = ObjectStore::<Stub>::new();
        let mesh = store.insert_mesh(Stub::new(box_mesh(DVec3::ZERO, DVec3::ONE)));
        store.add_object(desc(mesh, DMat4::IDENTITY));

        // First pick fills the cache; a straight-down ray at the unit box tests
        // at most the four triangles of the top face it enters, not all twelve.
        let r = ray(DVec3::new(0.5, 0.5, 3.0), -DVec3::Z);
        let before = triangle_tests_taken();
        assert!(store_raycast(&store, &r, &tol).is_some());
        let first = triangle_tests_taken() - before;
        assert!(
            first <= 4,
            "{first} narrow phases for a ray entering one face of twelve triangles"
        );

        // Re-upload under the same handle: the cache is reset, so the next pick
        // refills — and culls again, to the same bounded count.
        store.insert_mesh(Stub::new(box_mesh(DVec3::ZERO, DVec3::ONE)));
        let before = triangle_tests_taken();
        assert!(store_raycast(&store, &r, &tol).is_some());
        let second = triangle_tests_taken() - before;
        assert!(
            second <= 4,
            "{second} narrow phases after a re-upload: the cache must reset and refill"
        );
    }

    #[test]
    fn a_placed_hit_is_the_world_hit_measured_in_world_metres() {
        // The definition-of-done clause the local-`t` mutation fails. A rotated
        // *and non-uniformly scaled* instance must answer with the same point,
        // the same barycentrics and the same distance in metres as intersecting
        // the world-space triangle directly.
        let tol = tol();
        let (a, b, c) = (
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(2.0, 0.0, 0.5),
            DVec3::new(0.0, 3.0, -0.25),
        );
        let mesh = triangle_mesh(a, b, c);
        let matrix = DMat4::from_scale_rotation_translation(
            DVec3::new(4.0, 0.5, 2.5),
            DQuat::from_axis_angle(DVec3::new(0.3, -0.7, 0.6).normalize(), 0.9),
            DVec3::new(-6.0, 11.0, 3.0),
        );
        let world = |p: DVec3| matrix.transform_point3(p);
        let target = world(a + (b - a) * 0.3 + (c - a) * 0.45);
        let r = ray_at(target, DVec3::new(0.4, -0.9, 1.0), 25.0);

        let direct = ray_triangle(&r, world(a), world(b), world(c), &tol).expect("world hit");
        let hit = ray_mesh_placed(&r, placed(matrix), &mesh, &tol).expect("placed hit");

        assert_eq!(hit.triangle(), 0);
        assert!(
            (hit.hit().t() - direct.t()).abs() < LOOSE,
            "t was {} against {}",
            hit.hit().t(),
            direct.t()
        );
        assert!((r.at(hit.hit().t()) - target).length() < LOOSE);
        assert!((hit.hit().u() - direct.u()).abs() < LOOSE);
        assert!((hit.hit().v() - direct.v()).abs() < LOOSE);
        assert_eq!(hit.hit().front_facing(), direct.front_facing());

        // And the mesh-local number really is a different number, so the
        // assertions above measure the correction rather than agreeing with it
        // by luck.
        let inverse = matrix.inverse();
        let local = Ray::new(
            inverse.transform_point3(r.origin()),
            inverse.transform_vector3(r.direction()),
        )
        .expect("a usable local direction");
        let local_hit = ray_mesh(&local, &mesh, &tol).expect("the same hit, locally");
        assert!(
            (local_hit.hit().t() - direct.t()).abs() > 1.0,
            "local t {} is too close to world t {} for this test to bite",
            local_hit.hit().t(),
            direct.t()
        );
        // Same triangle, same point of it: only the parameterisation differs.
        assert!((local_hit.hit().u() - direct.u()).abs() < LOOSE);
        assert!((local_hit.hit().v() - direct.v()).abs() < LOOSE);
    }

    #[test]
    fn the_nearer_object_wins_even_when_the_far_one_is_scaled_up() {
        // The mutation this exists for: rank candidates by mesh-local `t`. The
        // far object is scaled x100, so its local t is 0.1 where the near
        // object's is 5 — a local-t ranking picks the far one, and does it from
        // either insertion order, on a scene that renders identically.
        let tol = tol();
        let mesh = triangle_mesh(
            DVec3::new(-1.0, -1.0, 0.0),
            DVec3::new(1.0, -1.0, 0.0),
            DVec3::new(0.0, 1.0, 0.0),
        );
        let r = ray(DVec3::ZERO, DVec3::Z);
        let near = DMat4::from_translation(DVec3::new(0.0, 0.0, 5.0));
        let far = DMat4::from_scale_rotation_translation(
            DVec3::splat(100.0),
            DQuat::IDENTITY,
            DVec3::new(0.0, 0.0, 10.0),
        );

        // Each on its own, to pin what the two distances actually are.
        let near_hit = ray_mesh_placed(&r, placed(near), &mesh, &tol).expect("near hit");
        let far_hit = ray_mesh_placed(&r, placed(far), &mesh, &tol).expect("far hit");
        assert!((near_hit.hit().t() - 5.0).abs() < LOOSE);
        assert!((far_hit.hit().t() - 10.0).abs() < LOOSE);

        for reversed in [false, true] {
            let mut store = ObjectStore::<Stub>::new();
            let shared = store.insert_mesh(Stub::new(triangle_mesh(
                DVec3::new(-1.0, -1.0, 0.0),
                DVec3::new(1.0, -1.0, 0.0),
                DVec3::new(0.0, 1.0, 0.0),
            )));
            let (first, second) = if reversed { (far, near) } else { (near, far) };
            let first_id = store.add_object(desc(shared, first));
            let second_id = store.add_object(desc(shared, second));
            let expected = if reversed { second_id } else { first_id };

            let hit = store_raycast(&store, &r, &tol).expect("both are on the ray");
            assert_eq!(hit.object(), expected, "reversed = {reversed}");
            assert!((hit.hit().t() - 5.0).abs() < LOOSE, "t = {}", hit.hit().t());
        }
    }

    #[test]
    fn a_ray_from_inside_a_closed_solid_hits_its_back_face() {
        // Standing in a room: every surface around you presents its back face,
        // and picking one is how a wall gets selected from the inside.
        let tol = tol();
        let mesh = box_mesh(DVec3::ZERO, DVec3::new(4.0, 3.0, 2.0));

        let inside = ray(DVec3::new(2.0, 1.5, 1.0), DVec3::X);
        let hit = ray_mesh(&inside, &mesh, &tol).expect("the far wall is still a wall");
        assert!((hit.hit().t() - 2.0).abs() < TIGHT, "t = {}", hit.hit().t());
        assert!(
            !hit.hit().front_facing(),
            "seen from inside, that is a back face"
        );

        // From outside the same box, the near wall is hit on its front, which is
        // what makes this about the side and not about the box.
        let outside = ray(DVec3::new(-3.0, 1.5, 1.0), DVec3::X);
        let hit = ray_mesh(&outside, &mesh, &tol).expect("hit from outside");
        assert!((hit.hit().t() - 3.0).abs() < TIGHT);
        assert!(hit.hit().front_facing());
    }

    #[test]
    fn a_mirrored_placement_reports_the_side_the_caller_sees() {
        // `(B - A) x (C - A)` picks up det(M): a mirroring placement turns every
        // front face into a back face. Reported in the caller's terms, so the
        // answer must match a direct intersection of the mirrored triangle.
        let tol = tol();
        // Symmetric about the mirror plane, so the *same* ray is over the
        // triangle either way and only the winding changes.
        let (a, b, c) = (
            DVec3::new(-1.0, 0.0, 0.0),
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(0.0, 1.0, 0.0),
        );
        let mesh = triangle_mesh(a, b, c);
        let matrix = DMat4::from_scale(DVec3::new(-1.0, 1.0, 1.0));
        assert!(matrix.determinant() < 0.0, "this test needs a mirror");
        let world = |p: DVec3| matrix.transform_point3(p);

        let centroid = (world(a) + world(b) + world(c)) / 3.0;
        let r = ray(centroid + DVec3::Z * 3.0, -DVec3::Z);
        let direct = ray_triangle(&r, world(a), world(b), world(c), &tol).expect("world hit");
        let hit = ray_mesh_placed(&r, placed(matrix), &mesh, &tol).expect("placed hit");

        assert!((hit.hit().t() - direct.t()).abs() < LOOSE);
        assert_eq!(hit.hit().front_facing(), direct.front_facing());
        // Unmirrored, the very same ray strikes the other side — which is what
        // makes the flag above a measurement and not a constant.
        let plain = ray_mesh_placed(&r, RenderPlacement::IDENTITY, &mesh, &tol);
        let plain = plain.expect("the unmirrored triangle is under the ray too");
        assert_ne!(plain.hit().front_facing(), hit.hit().front_facing());
    }

    #[test]
    fn a_singular_placement_drops_its_object_rather_than_the_pick() {
        // A scale collapsed on an axis has no inverse; glam answers with
        // infinities rather than a signal. The object must drop out quietly and
        // take nothing else with it.
        let tol = tol();
        let mesh = box_mesh(DVec3::ZERO, DVec3::ONE);
        let r = ray(DVec3::new(0.5, 0.5, -4.0), DVec3::Z);

        for broken in [
            DMat4::from_scale(DVec3::new(1.0, 1.0, 0.0)),
            DMat4::ZERO,
            DMat4::from_translation(DVec3::new(f64::NAN, 0.0, 0.0)),
        ] {
            assert!(
                ray_mesh_placed(&r, placed(broken), &mesh, &tol).is_none(),
                "an uninvertible placement is not a hit"
            );
        }

        // A good object behind a broken one is still found, in either order.
        let good = DMat4::from_translation(DVec3::new(0.0, 0.0, 2.0));
        let broken = DMat4::from_scale(DVec3::new(0.0, 1.0, 1.0));
        for reversed in [false, true] {
            let mut store = ObjectStore::<Stub>::new();
            let handle = store.insert_mesh(Stub::new(box_mesh(DVec3::ZERO, DVec3::ONE)));
            let (first, second) = if reversed {
                (good, broken)
            } else {
                (broken, good)
            };
            let first_id = store.add_object(desc(handle, first));
            let second_id = store.add_object(desc(handle, second));
            let expected = if reversed { first_id } else { second_id };
            let hit = store_raycast(&store, &r, &tol).expect("the good object is on the ray");
            assert_eq!(hit.object(), expected, "reversed = {reversed}");
        }
    }

    #[test]
    fn a_ray_that_misses_everything_is_none() {
        let tol = tol();
        let mut store = ObjectStore::<Stub>::new();
        let mesh = store.insert_mesh(Stub::new(box_mesh(DVec3::ZERO, DVec3::ONE)));
        store.add_object(desc(mesh, DMat4::IDENTITY));
        store.add_object(desc(
            mesh,
            DMat4::from_translation(DVec3::new(9.0, 0.0, 0.0)),
        ));

        // Beside both boxes, and — the other half — aimed away from them.
        let beside = ray(DVec3::new(0.5, -4.0, 3.0), DVec3::Y);
        assert!(store_raycast(&store, &beside, &tol).is_none());
        let behind = ray(DVec3::new(0.5, 0.5, -4.0), -DVec3::Z);
        assert!(store_raycast(&store, &behind, &tol).is_none());
        // Turned around, that one hits, so the scene is genuinely pickable.
        let toward = ray(DVec3::new(0.5, 0.5, -4.0), DVec3::Z);
        assert!(store_raycast(&store, &toward, &tol).is_some());
        assert!(store_raycast(&ObjectStore::<Stub>::new(), &toward, &tol).is_none());
    }

    #[test]
    fn the_hit_names_its_object_and_survives_an_unrelated_removal() {
        // Invariant 7, which is why the hit carries an `ObjectId` and not a
        // position in the draw walk: removing the object in front must not
        // re-point a handle taken before it.
        let tol = tol();
        let mut store = ObjectStore::<Stub>::new();
        let mesh = store.insert_mesh(Stub::new(box_mesh(DVec3::ZERO, DVec3::ONE)));
        let near = store.add_object(desc(
            mesh,
            DMat4::from_translation(DVec3::new(0.0, 0.0, 2.0)),
        ));
        let far = store.add_object(desc(
            mesh,
            DMat4::from_translation(DVec3::new(0.0, 0.0, 8.0)),
        ));
        let aside = store.add_object(desc(
            mesh,
            DMat4::from_translation(DVec3::new(40.0, 0.0, 0.0)),
        ));

        let r = ray(DVec3::new(0.5, 0.5, -1.0), DVec3::Z);
        let hit = store_raycast(&store, &r, &tol).expect("two boxes are on the ray");
        assert_eq!(hit.object(), near);
        assert!((hit.hit().t() - 3.0).abs() < LOOSE, "t = {}", hit.hit().t());

        // Remove something that was never the answer: the answer must not move.
        store.remove_object(aside);
        assert_eq!(
            store_raycast(&store, &r, &tol).map(|h| h.object()),
            Some(near)
        );

        // Remove the winner, and the next one wins — by its *own* handle, taken
        // before any of this happened.
        store.remove_object(near);
        let hit = store_raycast(&store, &r, &tol).expect("the far box remains");
        assert_eq!(hit.object(), far);
        assert!((hit.hit().t() - 9.0).abs() < LOOSE);
    }

    #[test]
    fn an_object_that_is_not_drawable_is_not_pickable() {
        // Not a property of `raycast` but of what it is fed: `draw_order` is the
        // one walk, so an object mid-rebuild — live handle, dead mesh — is
        // neither drawn nor picked, and `2.3`'s visibility filter will land in
        // that same place.
        let tol = tol();
        let mut store = ObjectStore::<Stub>::new();
        let mesh = store.insert_mesh(Stub::new(box_mesh(DVec3::ZERO, DVec3::ONE)));
        let object = store.add_object(desc(mesh, DMat4::IDENTITY));
        let r = ray(DVec3::new(0.5, 0.5, -4.0), DVec3::Z);
        assert_eq!(
            store_raycast(&store, &r, &tol).map(|h| h.object()),
            Some(object)
        );

        store.clear_meshes();
        assert_eq!(store.object_count(), 1, "the object outlives its mesh");
        assert!(store_raycast(&store, &r, &tol).is_none());
    }

    #[test]
    fn the_triangle_index_resolves_to_the_triangle_that_was_hit() {
        // D12: sub-object selection keys a triangle -> face map on this number,
        // so it has to be the index into the buffer the map is built from.
        let tol = tol();
        let mesh = box_mesh(DVec3::ZERO, DVec3::new(4.0, 3.0, 2.0));
        let r = ray(DVec3::new(-3.0, 1.5, 1.0), DVec3::X);
        let hit = ray_mesh(&r, &mesh, &tol).expect("the -X wall");

        let (a, b, c) = mesh.triangle(hit.triangle()).expect("the index resolves");
        // The barycentrics place the hit on *that* triangle, at the point the
        // ray parameter reached.
        let point = a + (b - a) * hit.hit().u() + (c - a) * hit.hit().v();
        assert!((point - r.at(hit.hit().t())).length() < LOOSE);
        // It is the -X face, not triangle 0, so the index is being carried and
        // not defaulted.
        assert!(hit.triangle() >= 4, "index was {}", hit.triangle());
        for corner in [a, b, c] {
            assert!((corner.x - 0.0).abs() < TIGHT, "not on the -X face");
        }
        assert!(hit.triangle() < mesh.triangle_count());
    }

    #[test]
    fn a_broken_index_buffer_costs_its_own_triangle_and_no_more() {
        // Indices are not validated at construction, because dropping a bad
        // triple would renumber every triangle after it and the number is a key.
        let tol = tol();
        let (a, b, c) = unit_triangle();
        // Two triples and a trailing partial one; the second names a vertex that
        // does not exist.
        let mesh = PickMesh::new([a, b, c], &[0, 1, 2, 0, 1, 9, 3]);
        assert_eq!(
            mesh.triangle_count(),
            2,
            "the partial triple is not a triangle"
        );
        assert!(mesh.triangle(0).is_some());
        assert!(mesh.triangle(1).is_none());
        assert!(mesh.triangle(2).is_none());

        let centroid = (a + b + c) / 3.0;
        let r = ray(centroid + DVec3::Z, -DVec3::Z);
        let hit = ray_mesh(&r, &mesh, &tol).expect("the good triangle still answers");
        assert_eq!(hit.triangle(), 0);

        // Nothing at all is a miss, not a panic.
        let empty = PickMesh::default();
        assert!(empty.is_empty());
        assert!(empty.bounds().is_none());
        assert!(ray_mesh(&r, &empty, &tol).is_none());
        assert!(ray_mesh(&r, &PickMesh::from_mesh(&MeshData::new()), &tol).is_none());
    }

    #[test]
    fn from_mesh_carries_the_vertex_buffer_and_nothing_else() {
        // The precision floor is the tessellation's, not the intersector's: what
        // arrives here has already been quantised to f32 by the vertex buffer,
        // and at the 1e4 m model bound that is ~1e-3 m. The same corners handed
        // in as f64 resolve a thousand times finer, which is the difference a
        // kernel-fed `PickMesh` would recover (this module's header).
        let tol = tol();
        let base = Vec3::new(9_000.0, -9_000.0, 30.0);
        let mut data = MeshData::new();
        data.push_quad(
            base,
            base + Vec3::X * 4.0,
            base + Vec3::new(4.0, 4.0, 0.0),
            base + Vec3::Y * 4.0,
            Vec3::Z,
            [1.0, 1.0, 1.0],
        );
        let mesh = PickMesh::from_mesh(&data);
        assert_eq!(mesh.triangle_count(), 2, "a quad is two triangles");
        assert_eq!(data.vertices.len(), 4);

        let target = base.as_dvec3() + DVec3::new(1.0, 3.0, 0.0);
        let r = ray_at(target, DVec3::new(0.1, 0.2, -1.0), 60.0);
        let hit = ray_mesh(&r, &mesh, &tol).expect("straight at the quad");
        let error = (r.at(hit.hit().t()) - target).length();
        assert!(error < 1e-3, "off by {error} m, past f32 quantisation");

        // The intersection itself is exact against the coordinates it was given:
        // this is the same assertion with the f32 round trip taken out.
        let (a, b, c) = mesh.triangle(hit.triangle()).expect("the index resolves");
        let direct = ray_triangle(&r, a, b, c, &tol).expect("the same triangle");
        assert!((direct.t() - hit.hit().t()).abs() < TIGHT);
    }

    // -- TOOL-182: the strided pick copy is the uploaded mesh's own geometry --

    /// **Every triangle in the retained render mesh stays pickable** (the
    /// panel's kernel-seat rule, pinned): a ray down at the centre of every
    /// kept cell of a strided [`PickMesh::from_grid`] answers *some*
    /// triangle — never a hole where a coarsened sample stood — and the
    /// answer lands on the strided bilinear surface, not the dropped
    /// samples'. At stride 1 the surface is the exact grid and the two
    /// agree to the tolerance the f64 producer holds.
    #[test]
    fn a_strided_grid_pick_mesh_covers_every_kept_cell() {
        use crate::kernel::tess::DisplayStride;
        use crate::kernel::topo::Heightfield;

        let tol = tol();
        // A dome with a summit the strides drop: sharp enough that the
        // strided surface measurably differs from the exact one, so the
        // elevation assertion below cannot pass by standing still.
        let (cols, rows) = (33, 33);
        let z: Vec<f64> = (0..rows)
            .flat_map(|j| {
                (0..cols).map(move |i| {
                    let x = i as f64 - 16.0;
                    let y = j as f64 - 16.0;
                    (10.0 * (1.0 - (x * x + y * y) / 512.0)).max(0.0)
                })
            })
            .collect();
        let grid =
            Heightfield::new(DVec3::ZERO, 4.0, 4.0, cols, rows, z.clone()).expect("a valid grid");

        for k in [1usize, 2, 8] {
            let stride = DisplayStride::new(k).expect("non-zero");
            let mesh = PickMesh::from_grid(&grid, stride, false, RenderOrigin::ZERO);
            let kept: Vec<usize> = (0..cols).step_by(k).collect();
            // One ray per kept cell, at its centre: the cell is on screen
            // (it is what the shared index buffer draws), so it must answer.
            for wj in kept.windows(2) {
                for wi in kept.windows(2) {
                    let (cx, cy) = ((wi[0] + wi[1]) as f64 * 2.0, (wj[0] + wj[1]) as f64 * 2.0);
                    let r = ray(DVec3::new(cx, cy, 100.0), -DVec3::Z);
                    let hit = ray_mesh(&r, &mesh, &tol).unwrap_or_else(|| {
                        panic!("stride {k}, cell ({wi:?}, {wj:?}): a rendered cell unpickable")
                    });
                    let z_hit = r.at(hit.hit().t()).z;
                    // On the strided bilinear patch: interpolate the cell's
                    // four kept samples at the centre.
                    let (z00, z10) = (z[wj[0] * cols + wi[0]], z[wj[0] * cols + wi[1]]);
                    let (z01, z11) = (z[wj[1] * cols + wi[0]], z[wj[1] * cols + wi[1]]);
                    let z_patch = (z00 + z10 + z01 + z11) / 4.0;
                    assert!(
                        (z_hit - z_patch).abs() < 1e-9,
                        "stride {k}, cell ({wi:?}, {wj:?}): hit z {z_hit} off the strided patch {z_patch}"
                    );
                }
            }
        }
    }

    /// **The exposed bound bounds the pick hit** (the `TOOL-185` contract,
    /// clause 4): for every kept cell of a strided grid, a pick hit's vertical
    /// distance from the exact grid surface is within
    /// [`heightfield_stride_error_bound`](crate::kernel::tess::heightfield_stride_error_bound)
    /// — the same computation, read straight off the public API, never a
    /// re-derived copy. The bound is vertical while the hit can sit off the
    /// patch's interior in (x, y) too, so the assertion is on elevation: the
    /// exact surface's elevation at the hit's plan position stays inside the
    /// bound (a hair of slack covers the bilinear walk's own rounding; the
    /// dome below bounds at ~1.25 m where the slack is 1e-9).
    #[test]
    fn a_strided_pick_hit_is_within_the_exposed_bound() {
        use crate::kernel::tess::{heightfield_stride_error_bound, DisplayStride};
        use crate::kernel::topo::Heightfield;

        let tol = tol();
        // A dome with a summit the strides drop, as in the coverage test:
        // the strided surface measurably differs from the exact one, so the
        // bound is exercised rather than trivially zero.
        let (cols, rows) = (33, 33);
        let z: Vec<f64> = (0..rows)
            .flat_map(|j| {
                (0..cols).map(move |i| {
                    let x = i as f64 - 16.0;
                    let y = j as f64 - 16.0;
                    (10.0 * (1.0 - (x * x + y * y) / 512.0)).max(0.0)
                })
            })
            .collect();
        let grid =
            Heightfield::new(DVec3::ZERO, 4.0, 4.0, cols, rows, z.clone()).expect("a valid grid");

        for k in [1usize, 2, 8] {
            let stride = DisplayStride::new(k).expect("non-zero");
            let bound = heightfield_stride_error_bound(&grid, stride);
            let mesh = PickMesh::from_grid(&grid, stride, false, RenderOrigin::ZERO);
            let kept: Vec<usize> = (0..cols).step_by(k).collect();
            for wj in kept.windows(2) {
                for wi in kept.windows(2) {
                    // Cell centre, as in the coverage test — plus an
                    // off-centre point, so the assertion is not the one plan
                    // position the patch and the grid could agree on by
                    // symmetry.
                    for (fx, fy) in [(0.5, 0.5), (0.3, 0.7)] {
                        let cx = (wi[0] as f64 + (wi[1] - wi[0]) as f64 * fx) * 4.0;
                        let cy = (wj[0] as f64 + (wj[1] - wj[0]) as f64 * fy) * 4.0;
                        let r = ray(DVec3::new(cx, cy, 100.0), -DVec3::Z);
                        let hit = ray_mesh(&r, &mesh, &tol).unwrap_or_else(|| {
                            panic!("stride {k}, cell ({wi:?}, {wj:?}): a rendered cell unpickable")
                        });
                        let p = r.at(hit.hit().t());
                        // The exact grid's elevation at the hit's plan
                        // position: the same two-stage bilinear walk the
                        // carrier's `Heightfield::height` publishes (it is
                        // private to topo), over the exact (stride-1) cell.
                        let (gi, gj) = ((cx / 4.0) as usize, (cy / 4.0) as usize);
                        let (tx, ty) = (cx / 4.0 - gi as f64, cy / 4.0 - gj as f64);
                        let (z00, z10) = (z[gj * cols + gi], z[gj * cols + gi + 1]);
                        let (z01, z11) = (z[(gj + 1) * cols + gi], z[(gj + 1) * cols + gi + 1]);
                        let south = z00 + (z10 - z00) * tx;
                        let north = z01 + (z11 - z01) * tx;
                        let z_exact = south + (north - south) * ty;
                        assert!(
                            (p.z - z_exact).abs() <= bound + 1e-9,
                            "stride {k}, cell ({wi:?}, {wj:?}) at ({fx}, {fy}): hit z {} off the exact surface's {z_exact} by {}, past the exposed bound {bound}",
                            p.z,
                            (p.z - z_exact).abs(),
                        );
                    }
                }
            }
        }
    }

    /// **The f64 producer is kept, deliberately** (the panel's recorded
    /// consensus): `from_grid` narrows through the origin in f64, so a grid
    /// far from the world origin still picks to the sample's own precision —
    /// the seam `subs()`'s refine-to-exact-surface reads. Memory is saved by
    /// striding the retained mesh, never by narrowing the scalar.
    #[test]
    fn a_strided_grid_pick_mesh_keeps_the_f64_producer() {
        use crate::kernel::tess::DisplayStride;
        use crate::kernel::topo::Heightfield;

        let tol = tol();
        let grid = Heightfield::new(
            DVec3::ZERO,
            1.0,
            1.0,
            3,
            3,
            vec![0.0, 0.0, 0.0, 0.0, 4.0, 0.0, 0.0, 0.0, 0.0],
        )
        .expect("a valid grid");
        // The render origin sits where a site would: far enough out that an
        // f32 copy would quantise to ~1e-3 m, where the f64 producer is exact.
        let origin = RenderOrigin::new(DVec3::new(9_000.0, 9_000.0, 0.0)).expect("finite");
        let mesh = PickMesh::from_grid(&grid, DisplayStride::EXACT, false, origin);
        // Just off the summit, clear of the triangulation diagonal a sample
        // sits on: the bilinear patch at (0.75, 0.75) is z = 3.0, and the f64
        // producer answers it exactly — no f32 quantisation anywhere. The mesh
        // is in *render* space: the model point (0.75, 0.75) sits at
        // (−8999.25, −8999.25) against the origin.
        let r = ray(DVec3::new(-8999.25, -8999.25, 100.0), -DVec3::Z);
        let hit = ray_mesh(&r, &mesh, &tol).expect("inside the summit's cell");
        let z_render = r.at(hit.hit().t()).z; // origin.z is 0
        assert!(
            (z_render - 3.0).abs() < TIGHT,
            "off by {}, the f32 quantisation the f64 producer refuses",
            (z_render - 3.0).abs()
        );
    }

    // -- TOOL-226: the grid-indexed pick, bit-identical to the soup walk ---

    /// **The DDA's answer is the triangle walk's answer, exactly** — the
    /// brief's definition of done. Over a pinned grid at several strides,
    /// and over rays that hit, miss, graze a boundary, cross cells at a
    /// shallow angle, and arrive from below, [`ray_heightfield_grid`]
    /// reports the same `t`, the same barycentrics, the same facing and the
    /// same *triangle index* as the flat [`ray_mesh`] walk over
    /// [`PickMesh::from_grid`]. Same triangles, same order, same running
    /// nearest bound: there is nothing left to differ.
    #[test]
    fn the_grid_walk_is_bit_identical_to_the_soup_walk() {
        use crate::kernel::tess::DisplayStride;
        use crate::kernel::topo::Heightfield;

        let tol = tol();
        // A grid with real relief — a dome crossed by a ridge — so rays at
        // an angle cross cells whose patches differ and the walk's order is
        // what decides the answer, not a flat plane's symmetry. 17×13 so
        // the far-edge keep and the stride remainder both show up.
        let (cols, rows) = (17, 13);
        let z: Vec<f64> = (0..rows)
            .flat_map(|j| {
                (0..cols).map(move |i| {
                    let x = i as f64 - 8.0;
                    let y = j as f64 - 6.0;
                    let dome = (8.0 * (1.0 - (x * x + y * y) / 128.0)).max(0.0);
                    let ridge = (1.5 - (x - y).abs() * 0.5).max(0.0);
                    dome + ridge
                })
            })
            .collect();
        let grid = Heightfield::new(DVec3::ZERO, 2.5, 3.0, cols, rows, z).expect("a valid grid");

        // Rays that exercise the walk, not just the perpendicular case:
        // verticals inside and outside, a shallow diagonal crossing many
        // cells, a grazing path along the boundary, one from below, one
        // whose plan track leaves the grid before the terrain stops it.
        let rays = [
            ray(DVec3::new(9.0, 7.0, 60.0), -DVec3::Z),
            ray(DVec3::new(0.4, 0.4, 60.0), -DVec3::Z),
            ray(DVec3::new(39.0, 35.0, 60.0), -DVec3::Z),
            ray(DVec3::new(-5.0, -5.0, 60.0), -DVec3::Z), // a plan miss
            ray(DVec3::new(-30.0, 4.0, 25.0), DVec3::new(2.0, 0.35, -0.25)),
            ray(DVec3::new(4.0, -20.0, 40.0), DVec3::new(0.15, 1.0, -0.6)),
            ray(DVec3::new(10.0, 9.0, -20.0), DVec3::Z), // from below
            ray(DVec3::new(-50.0, 18.0, 5.0), DVec3::X), // along the boundary height
            ray(DVec3::new(41.0, 5.0, 80.0), DVec3::new(-0.2, 0.1, -1.0)),
        ];

        for k in [1usize, 2, 3, 8, 64] {
            for flipped in [false, true] {
                let stride = DisplayStride::new(k).expect("non-zero");
                let mesh = PickMesh::from_grid(&grid, stride, flipped, RenderOrigin::ZERO);
                for r in &rays {
                    let flat = ray_mesh(r, &mesh, &tol);
                    let walked = ray_heightfield_grid(r, &grid, k, flipped, &tol);
                    match (flat, walked) {
                        (None, None) => {}
                        (Some(f), Some(w)) => {
                            assert_eq!(
                                f.triangle(),
                                w.triangle(),
                                "stride {k}, flipped {flipped}, ray {r:?}: different triangle"
                            );
                            assert_eq!(f.hit(), w.hit(), "stride {k}, flipped {flipped}, ray {r:?}: different hit");
                        }
                        (f, w) => panic!(
                            "stride {k}, flipped {flipped}, ray {r:?}: soup answered {:?}, grid walk {:?}",
                            f.map(|h| (h.triangle(), h.hit().t())),
                            w.map(|h| (h.triangle(), h.hit().t())),
                        ),
                    }
                }
            }
        }
    }

    /// **The walk's cost is the cells crossed, not the cells in the grid**
    /// (the structural half of the brief): a perpendicular ray tests the
    /// one cell under it — two triangles — however wide the grid, which is
    /// what `triangle_tests_taken` exists to measure. The soup walk pays
    /// the whole grid.
    #[test]
    fn the_grid_walk_tests_only_the_cells_the_ray_crosses() {
        use crate::kernel::topo::Heightfield;

        let tol = tol();
        let (cols, rows) = (33, 33);
        let grid = Heightfield::new(DVec3::ZERO, 1.0, 1.0, cols, rows, vec![1.0; cols * rows])
            .expect("a valid grid");

        // A vertical ray crosses exactly one kept cell: two narrow phases,
        // not 2·32·32. The count is the whole assertion, so the counter is
        // read around the walk rather than threaded through it (the
        // thread-local's own contract).
        let before = triangle_tests_taken();
        let r = ray(DVec3::new(5.4, 7.6, 10.0), -DVec3::Z);
        let hit = ray_heightfield_grid(&r, &grid, 1, false, &tol).expect("on the plane");
        assert!((hit.hit().t() - 9.0).abs() < TIGHT);
        assert_eq!(
            triangle_tests_taken() - before,
            2,
            "a vertical ray costs its one cell's two triangles"
        );

        // A plan miss costs nothing at all — the DDA's entry test refuses
        // before a triangle is built, which is the broad phase the soup
        // pays a bounds cache for.
        let before = triangle_tests_taken();
        let miss = ray(DVec3::new(-5.0, -5.0, 10.0), -DVec3::Z);
        assert!(ray_heightfield_grid(&miss, &grid, 1, false, &tol).is_none());
        assert_eq!(
            triangle_tests_taken() - before,
            0,
            "a plan miss never reaches a narrow phase"
        );

        // A shallow diagonal crosses O(cols + rows) cells, not cols·rows:
        // the count is bounded by the walk, not the grid. (The ray meets
        // the plane z = 1 at x ≈ 20 — inside the grid — so it does hit.)
        let before = triangle_tests_taken();
        let diagonal = ray(DVec3::new(-10.0, 0.5, 8.0), DVec3::new(1.0, 0.3, -0.233));
        assert!(ray_heightfield_grid(&diagonal, &grid, 1, false, &tol).is_some());
        let tested = triangle_tests_taken() - before;
        assert!(
            tested <= 2 * (cols + rows) as u64,
            "a diagonal tested {tested} triangles, more than the cells it can cross"
        );
    }

    /// **Boundary and degenerate cases answer what the soup answers**:
    /// a grid whose stride keeps only its corners, a ray exactly along a
    /// kept cell's wall, and a grid at a far-off model origin (the site
    /// case, where the model-space walk's f64 accuracy is the point).
    #[test]
    fn the_grid_walk_holds_at_the_edges() {
        use crate::kernel::tess::DisplayStride;
        use crate::kernel::topo::Heightfield;

        let tol = tol();
        let (cols, rows) = (9, 9);
        let z: Vec<f64> = (0..rows)
            .flat_map(|j| (0..cols).map(move |i| (i * j) as f64))
            .collect();
        let grid = Heightfield::new(DVec3::ZERO, 1.0, 1.0, cols, rows, z).expect("a grid");

        // A stride wider than the grid keeps the four corners alone: one
        // cell, two triangles, and both walks agree on it.
        let mesh = PickMesh::from_grid(
            &grid,
            DisplayStride::new(64).unwrap(),
            false,
            RenderOrigin::ZERO,
        );
        let r = ray(DVec3::new(3.0, 3.0, 50.0), -DVec3::Z);
        let flat = ray_mesh(&r, &mesh, &tol);
        let walked = ray_heightfield_grid(&r, &grid, 64, false, &tol);
        assert_eq!(
            flat.map(|h| (h.triangle(), h.hit())),
            walked.map(|h| (h.triangle(), h.hit())),
            "a corner-only walk is still the soup's answer"
        );

        // A ray exactly on a kept cell's wall: the seam is both triangles'
        // edge, both walks test the touching cells, and the tie resolves
        // identically — the case the strict `<` in both walks exists for.
        for x in [1.0, 2.0, 4.0, 8.0] {
            let r = ray(DVec3::new(x, 3.5, 50.0), -DVec3::Z);
            for k in [1usize, 2] {
                let mesh = PickMesh::from_grid(
                    &grid,
                    DisplayStride::new(k).unwrap(),
                    false,
                    RenderOrigin::ZERO,
                );
                assert_eq!(
                    ray_mesh(&r, &mesh, &tol).map(|h| (h.triangle(), h.hit())),
                    ray_heightfield_grid(&r, &grid, k, false, &tol)
                        .map(|h| (h.triangle(), h.hit())),
                    "stride {k} on the wall x = {x}"
                );
            }
        }

        // Site scale: the model-space walk reads the grid's f64 positions
        // directly, so a grid a site's distance from the world origin
        // answers to the sample's own precision — the number a render-space
        // soup, quantised through f32 at upload, resolves only to ~1e-3 m.
        let far = DVec3::new(9_000.0, -9_000.0, 0.0);
        let site = Heightfield::new(
            far,
            1.0,
            1.0,
            3,
            3,
            vec![0.0, 0.0, 0.0, 0.0, 4.0, 0.0, 0.0, 0.0, 0.0],
        )
        .expect("a valid grid");
        // The bilinear patch at (0.75, 0.75) over the summit's cell is
        // z = 3.0 — the same fixture `from_grid`'s f64-producer test uses.
        let r = ray(far + DVec3::new(0.75, 0.75, 100.0), -DVec3::Z);
        let hit = ray_heightfield_grid(&r, &site, 1, false, &tol).expect("the summit's cell");
        assert!(
            (r.at(hit.hit().t()).z - 3.0).abs() < TIGHT,
            "off by {}, the f32 quantisation a model-space walk never takes",
            (r.at(hit.hit().t()).z - 3.0).abs()
        );
    }

    #[test]
    fn pruning_and_object_order_never_change_the_answer() {
        // `raycast` skips a whole mesh once its box starts beyond the best hit
        // so far, which is the only thing in this module whose result depends on
        // the order candidates arrive in. Compared against a brute force that
        // prunes nothing, over random rays and both orderings.
        let tol = tol();
        let mesh = box_mesh(DVec3::new(-1.0, -1.0, -1.0), DVec3::ONE);
        let placements = [
            DMat4::IDENTITY,
            DMat4::from_translation(DVec3::new(0.0, 0.0, 4.0)),
            DMat4::from_scale_rotation_translation(
                DVec3::splat(2.5),
                DQuat::from_axis_angle(DVec3::Z, 0.6),
                DVec3::new(3.0, 1.0, 0.0),
            ),
            DMat4::from_scale_rotation_translation(
                DVec3::new(0.4, 1.7, 0.9),
                DQuat::from_axis_angle(DVec3::new(1.0, 1.0, 0.0).normalize(), 1.2),
                DVec3::new(-2.5, -2.0, 1.0),
            ),
            DMat4::from_translation(DVec3::new(0.0, 6.0, 0.0)),
        ];

        let mut store = ObjectStore::<Stub>::new();
        let mut reversed_store = ObjectStore::<Stub>::new();
        let handle = store.insert_mesh(Stub::new(box_mesh(
            DVec3::new(-1.0, -1.0, -1.0),
            DVec3::ONE,
        )));
        let reversed_handle = reversed_store.insert_mesh(Stub::new(box_mesh(
            DVec3::new(-1.0, -1.0, -1.0),
            DVec3::ONE,
        )));
        let ids: Vec<_> = placements
            .iter()
            .map(|m| store.add_object(desc(handle, *m)))
            .collect();
        let reversed_ids: Vec<_> = placements
            .iter()
            .rev()
            .map(|m| reversed_store.add_object(desc(reversed_handle, *m)))
            .collect();

        let mut rng = Lcg(0x2f0d_9a71);
        let mut hits = 0;
        for _ in 0..3_000 {
            let Some(r) = Ray::new(rng.next_vec() * 10.0, rng.next_vec()) else {
                continue;
            };

            // Brute force: every object, no bound, nearest wins, first on a tie.
            let mut best: Option<(usize, f64)> = None;
            for (index, matrix) in placements.iter().enumerate() {
                let Some(hit) = ray_mesh_placed(&r, placed(*matrix), &mesh, &tol) else {
                    continue;
                };
                if best.is_none_or(|(_, t)| hit.hit().t() < t) {
                    best = Some((index, hit.hit().t()));
                }
            }

            let found = store_raycast(&store, &r, &tol);
            match (best, found) {
                (None, None) => {}
                (Some((index, t)), Some(hit)) => {
                    hits += 1;
                    assert_eq!(hit.object(), ids[index], "pruning changed the winner");
                    assert!((hit.hit().t() - t).abs() < LOOSE, "pruning changed t");
                    // The same scene built back to front agrees. Ties are the
                    // only case that may legitimately differ, and a tie has the
                    // same `t`, so `t` is what is asserted.
                    let other =
                        store_raycast(&reversed_store, &r, &tol).expect("the same ray hits");
                    assert!((other.hit().t() - t).abs() < LOOSE, "order changed t");
                    assert_eq!(
                        other.object(),
                        reversed_ids[placements.len() - 1 - index],
                        "the two orderings named different objects"
                    );
                }
                (a, b) => panic!("brute force said {a:?}, raycast said {:?}", b.is_some()),
            }
        }
        assert!(
            hits > 200,
            "only {hits} of 3000 rays hit; test is not exercising"
        );
    }

    // --- TOOL-123: the per-triangle broad phase -----------------------------
    //
    // The invariant under test is not speed — it is that `raycast_cached`
    // answers **bit-identically** to `raycast` on every ray, and that the
    // difference shows up only in `triangle_tests_taken`. A cache that
    // changed a hit would be a selection bug with a fast path, which is the
    // failure the module docs rule out by construction (the cull's boxes
    // come from the same three points the narrow phase tests).

    /// `raycast_cached` over the whole store, one cache per mesh — the shape
    /// the scene adapter takes once `Scene` carries the field. Slots are
    /// assigned by first sight in the draw walk; the arena of caches a real
    /// adapter would hold is the slice.
    fn store_raycast_cached(
        store: &ObjectStore<Stub>,
        caches: &mut [PickBoundsCache],
        r: &Ray,
        tol: &Tolerance,
    ) -> Option<ObjectHit> {
        // Slot of each mesh, by first sight in the draw walk — the test
        // scenes give one cache per mesh, so slot order is cache order.
        let mut slot_of = std::collections::BTreeMap::new();
        let mut objects = Vec::new();
        for (id, object, mesh) in store.draw_order() {
            let next = slot_of.len();
            let slot = *slot_of.entry(object.mesh).or_insert(next);
            assert!(slot < caches.len(), "the test gives one cache per mesh");
            objects.push((id, object.placement, &mesh.pick, slot));
        }
        // `iter_mut` splits the borrows; `Option::take` hands each out once —
        // no closure returns a borrow of `caches` itself.
        let mut cache_refs: Vec<Option<&mut PickBoundsCache>> =
            caches.iter_mut().map(Some).collect();
        raycast_cached(
            r,
            objects
                .into_iter()
                .map(|(id, placement, pick, slot)| (id, placement, pick, cache_refs[slot].take())),
            tol,
        )
    }

    #[test]
    fn the_culled_walk_is_bit_identical_to_the_full_walk() {
        let tol = tol();
        let mesh = box_mesh(DVec3::ZERO, DVec3::new(4.0, 3.0, 2.0));
        let mut rng = Lcg(0x70c3_1234);
        for _ in 0..2_000 {
            let Some(r) = Ray::new(rng.next_vec() * 8.0, rng.next_vec()) else {
                continue;
            };
            let full = ray_mesh(&r, &mesh, &tol);
            let mut cache = PickBoundsCache::new();
            cache.sync(&mesh);
            // `raycast_cached` is the public path, but a one-object scene
            // puts `ray_mesh_triangles` in reach directly — same contract.
            let culled = super::ray_mesh_triangles(&r, &mesh, &tol, f64::INFINITY, Some(&cache));
            assert_eq!(full, culled, "the cull changed the answer");
        }
    }

    #[test]
    fn a_ray_missing_every_shell_tests_no_triangle() {
        // The brief's definition of done: a click whose ray misses all
        // shells is O(shells), not O(triangles).
        let tol = tol();
        let mesh = box_mesh(DVec3::ZERO, DVec3::ONE);
        let r = ray(DVec3::new(50.0, 0.5, 0.5), DVec3::X); // beside the box, aimed away
        assert!(ray_mesh(&r, &mesh, &tol).is_none());
        let before = triangle_tests_taken();
        let mut cache = PickBoundsCache::new();
        cache.sync(&mesh);
        assert!(super::ray_mesh_triangles(&r, &mesh, &tol, f64::INFINITY, Some(&cache)).is_none());
        assert_eq!(
            triangle_tests_taken(),
            before,
            "a miss at the shell gate must cost zero narrow phases"
        );
    }

    #[test]
    fn a_ray_through_one_face_tests_only_the_triangles_it_enters() {
        let tol = tol();
        let mesh = box_mesh(DVec3::ZERO, DVec3::new(4.0, 3.0, 2.0));
        // Straight at the +X face: two triangles are entered, ten are culled.
        let r = ray(DVec3::new(-3.0, 1.5, 1.0), DVec3::X);
        let before = triangle_tests_taken();
        let mut cache = PickBoundsCache::new();
        cache.sync(&mesh);
        let hit = super::ray_mesh_triangles(&r, &mesh, &tol, f64::INFINITY, Some(&cache))
            .expect("the +X wall");
        assert!((hit.hit().t() - 3.0).abs() < TIGHT, "t = {}", hit.hit().t());
        let tested = triangle_tests_taken() - before;
        assert!(
            tested <= 4,
            "{tested} narrow phases for a ray that enters two triangles of twelve"
        );

        // The uncached walk pays all twelve, and answers the same hit.
        let before = triangle_tests_taken();
        let full = ray_mesh(&r, &mesh, &tol);
        assert_eq!(full, Some(hit));
        assert_eq!(
            triangle_tests_taken() - before,
            12,
            "the full walk must test every triangle — that is the cost being cut"
        );
    }

    #[test]
    fn the_limit_is_honoured_through_the_cull() {
        // `nearest` binds the cull as it binds the walk: once a hit is in
        // hand, a triangle whose box starts beyond it is not tested.
        let tol = tol();
        let mesh = box_mesh(DVec3::ZERO, DVec3::new(4.0, 3.0, 2.0));
        let r = ray(DVec3::new(2.0, 1.5, -5.0), DVec3::Z); // through -Z, toward +Z
        let before = triangle_tests_taken();
        let mut cache = PickBoundsCache::new();
        cache.sync(&mesh);
        let hit = super::ray_mesh_triangles(&r, &mesh, &tol, f64::INFINITY, Some(&cache))
            .expect("the -Z wall");
        assert!((hit.hit().t() - 5.0).abs() < TIGHT, "t = {}", hit.hit().t());
        let tested = triangle_tests_taken() - before;
        assert!(
            tested <= 2,
            "{tested} narrow phases: the far half of the box starts past the hit"
        );
    }

    #[test]
    fn sync_refills_only_for_a_different_mesh() {
        let mesh = box_mesh(DVec3::ZERO, DVec3::ONE);
        let other = triangle_mesh(DVec3::ZERO, DVec3::X, DVec3::Y);
        let mut cache = PickBoundsCache::new();
        assert_eq!(cache.boxes_len(), 0);
        cache.sync(&mesh);
        assert_eq!(cache.boxes_len(), 12);
        // Same mesh again: a no-op, which there is nothing to observe —
        // so observe the one thing that would change on a refill: the boxes.
        let before = cache.clone();
        cache.sync(&mesh);
        assert_eq!(cache, before, "sync with the same mesh must not rebuild");
        cache.sync(&other);
        assert_eq!(cache.boxes_len(), 1, "a different mesh refills");
        assert_ne!(cache, before);
    }

    #[test]
    fn a_same_count_mesh_swap_refills() {
        // `TOOL-177`'s regression: two meshes with equal triangle counts and
        // different geometry sync'd in sequence must produce each mesh's own
        // bounds — on the old count-only key the second `sync` was a no-op
        // and the first mesh's boxes served the second's picks. One triangle
        // apiece, so the counts collide by construction.
        let first = triangle_mesh(DVec3::ZERO, DVec3::X, DVec3::Y);
        let second = triangle_mesh(
            DVec3::new(10.0, 10.0, 10.0),
            DVec3::new(11.0, 10.0, 10.0),
            DVec3::new(10.0, 11.0, 10.0),
        );
        assert_eq!(first.triangle_count(), second.triangle_count());
        assert_ne!(first, second, "same count, different geometry");

        let mut cache = PickBoundsCache::new();
        cache.sync(&first);
        let first_box = cache.get(0).flatten().copied();
        cache.sync(&second);
        let second_box = cache.get(0).flatten().copied();
        assert_ne!(
            first_box, second_box,
            "a swap at equal count must refill the boxes"
        );
        assert_eq!(
            second_box,
            Aabb::from_points([
                DVec3::new(10.0, 10.0, 10.0),
                DVec3::new(11.0, 10.0, 10.0),
                DVec3::new(10.0, 11.0, 10.0),
            ]),
            "the cache serves the second mesh's bounds, not the first's"
        );

        // And the cache serves the SECOND mesh's geometry through the cull:
        // a ray that hits only the second mesh must answer through a cache
        // that was filled for the first.
        let tol = tol();
        let hit = super::ray_mesh_triangles(
            &ray_at(DVec3::new(10.25, 10.25, 10.0), DVec3::Z, 20.0),
            &second,
            &tol,
            f64::INFINITY,
            Some(&cache),
        );
        assert!(hit.is_some(), "stale boxes would cull the live mesh's hit");
    }

    #[test]
    fn a_clone_is_a_new_instance() {
        // The stamp is provenance: a clone is content-equal and
        // instance-distinct, so a cache keyed on the stamp refills for it.
        let mesh = box_mesh(DVec3::ZERO, DVec3::ONE);
        let clone = mesh.clone();
        assert_eq!(mesh, clone);
        assert_ne!(mesh.instance_stamp(), clone.instance_stamp());
        let mut cache = PickBoundsCache::new();
        cache.sync(&mesh);
        let before = cache.clone();
        cache.sync(&clone);
        assert_ne!(
            cache, before,
            "a clone at equal content must still refill: it is a new instance"
        );
    }

    #[test]
    fn an_unbounded_triangle_is_admitted_untested_and_still_answered() {
        // A NaN vertex refuses its box; the cull must admit the triangle
        // anyway (a false negative would make it unpickable), and the narrow
        // phase — not the cache — is what refuses it.
        let tol = tol();
        let mesh = PickMesh::new(
            [
                DVec3::ZERO,
                DVec3::X,
                DVec3::new(f64::NAN, 1.0, 0.0),
                DVec3::new(0.0, 0.0, 5.0),
                DVec3::new(1.0, 0.0, 5.0),
                DVec3::new(0.5, 1.0, 5.0),
            ],
            &[0, 1, 2, 3, 4, 5],
        );
        let r = ray_at(DVec3::new(0.5, 0.25, 5.0), DVec3::Z, 20.0);
        let full = ray_mesh(&r, &mesh, &tol).expect("the good triangle answers");
        assert_eq!(full.triangle(), 1);

        let before = triangle_tests_taken();
        let mut cache = PickBoundsCache::new();
        cache.sync(&mesh);
        let culled = super::ray_mesh_triangles(&r, &mesh, &tol, f64::INFINITY, Some(&cache));
        assert_eq!(culled, Some(full), "the cull changed the answer");
        assert_eq!(
            triangle_tests_taken() - before,
            2,
            "the unbounded triangle is admitted untested by its box, not dropped"
        );
    }

    #[test]
    fn raycast_cached_matches_raycast_on_a_scene() {
        let tol = tol();
        let placements = [
            DMat4::IDENTITY,
            DMat4::from_translation(DVec3::new(6.0, 0.0, 0.0)),
            DMat4::from_scale_rotation_translation(
                DVec3::splat(1.5),
                DQuat::from_axis_angle(DVec3::Z, 0.7),
                DVec3::new(3.0, 8.0, 1.0),
            ),
        ];
        let mut store = ObjectStore::<Stub>::new();
        let handle = store.insert_mesh(Stub::new(box_mesh(DVec3::ZERO, DVec3::ONE)));
        for matrix in placements {
            store.add_object(desc(handle, matrix));
        }

        // Aim at a jittered point of a box so most rays hit something —
        // unaimed rays over a spread-out scene almost all miss, and a test
        // of misses does not exercise the cull's hit path.
        let targets = [
            DVec3::new(0.5, 0.5, 0.5),
            DVec3::new(6.5, 0.5, 0.5),
            DVec3::new(3.75, 8.75, 1.75),
        ];
        let mut rng = Lcg(0x00ca_c4ed);
        let mut hits = 0;
        for i in 0..2_000usize {
            let target = targets[i % 3] + rng.next_vec() * 0.4;
            let origin = rng.next_vec() * 20.0;
            let Some(r) = Ray::new(origin, target - origin) else {
                continue;
            };
            let full = store_raycast(&store, &r, &tol);
            let mut caches = vec![PickBoundsCache::new(); 1];
            let cached = store_raycast_cached(&store, &mut caches, &r, &tol);
            assert_eq!(full, cached, "cached and uncached scenes disagree");
            hits += usize::from(full.is_some());
        }
        assert!(
            hits > 1_000,
            "only {hits} of 2000 aimed rays hit; not exercising"
        );
    }

    // --- raycast_curves: the screen-space half (`2.9`) -----------------------

    /// A three-corner open polyline in the XY plane, as `Polyline::segments`
    /// yields one: consecutive pairs, in draw order.
    fn polyline(points: &[DVec3]) -> Vec<(DVec3, DVec3)> {
        points.windows(2).map(|pair| (pair[0], pair[1])).collect()
    }

    /// A screen scale that does not depend on depth — an orthographic view, and
    /// the case where "ranked in pixels" and "ranked in metres" agree, so a test
    /// using it is asserting the search and not the projection.
    fn flat_scale(px_per_metre: f64) -> impl Fn(DVec3) -> Option<f64> {
        move |_| Some(px_per_metre)
    }

    #[test]
    fn a_click_on_a_polyline_names_the_segment_it_landed_on() {
        // D12's reason for reporting the index at all: a per-segment osnap and a
        // curve-edit tool both need "which part", and the point alone does not
        // say it without re-running this search.
        let curve = polyline(&[DVec3::ZERO, DVec3::X * 4.0, DVec3::new(4.0, 3.0, 0.0)]);
        // Straight down at the middle of the *second* segment.
        let target = DVec3::new(4.0, 1.5, 0.0);
        let r = ray(target + DVec3::Z * 6.0, -DVec3::Z);

        let hit = raycast_curves(&r, [(7_u32, curve)], 10.0, flat_scale(100.0))
            .expect("the pointer is on the curve");
        assert_eq!(hit.curve(), 7, "the caller's own handle comes back");
        assert_eq!(hit.segment(), 1, "the second pair, counting from zero");
        assert!((hit.point() - target).length() < TIGHT);
        assert!(hit.distance_px() < TIGHT, "dead on it");
        assert!(
            (hit.t() - 6.0).abs() < TIGHT,
            "depth of the point, in metres"
        );
    }

    #[test]
    fn the_radius_is_the_whole_of_what_makes_a_curve_a_candidate() {
        let curve = polyline(&[DVec3::ZERO, DVec3::X * 4.0]);
        // 0.2 m to the side of the segment, at 100 px per metre: 20 px away.
        let r = ray(DVec3::new(2.0, 0.2, 6.0), -DVec3::Z);

        assert!(
            raycast_curves(&r, [((), curve.clone())], 10.0, flat_scale(100.0)).is_none(),
            "20 px away is outside a 10 px radius"
        );
        let hit = raycast_curves(&r, [((), curve.clone())], 25.0, flat_scale(100.0))
            .expect("inside a 25 px radius");
        assert!((hit.distance_px() - 20.0).abs() < LOOSE);
        // Same geometry, half the zoom: the pixel distance halves, so what is
        // pickable is a property of the view and not of the model.
        let zoomed = raycast_curves(&r, [((), curve)], 10.0, flat_scale(50.0))
            .expect("10 px away after zooming out");
        assert!((zoomed.distance_px() - 10.0).abs() < LOOSE);
    }

    #[test]
    fn the_curve_nearest_in_pixels_wins_the_one_nearest_in_metres() {
        // The reason the ranking is in screen space at all. `far` is 0.5 m from
        // the ray and `near` is 0.1 m — but `far` is drawn at four times the
        // pixel scale, so on screen it is the one under the cursor. A search
        // ranking in metres picks `near` and the user watches the wrong curve
        // answer a click they aimed elsewhere.
        let near = polyline(&[DVec3::new(0.1, -1.0, 0.0), DVec3::new(0.1, 1.0, 0.0)]);
        let far = polyline(&[DVec3::new(-0.5, -1.0, 0.0), DVec3::new(-0.5, 1.0, 0.0)]);
        let r = ray(DVec3::new(0.0, 0.0, 5.0), -DVec3::Z);
        let scale = |point: DVec3| Some(if point.x < 0.0 { 4.0 } else { 100.0 });

        let hit = raycast_curves(&r, [("near", near), ("far", far)], 50.0, scale)
            .expect("both are within 50 px");
        assert_eq!(hit.curve(), "far", "10 px beats 2 m worth of metres");
        assert!((hit.distance_px() - 2.0).abs() < LOOSE);
    }

    #[test]
    fn depth_breaks_a_pixel_tie_so_the_visible_curve_is_the_one_picked() {
        // Two curves crossing under the cursor: equally clicked, and the one in
        // front is the one the user can see. Both are dead under the pointer, so
        // the pixel distances are equal to the bit and only `t` separates them.
        let front = polyline(&[DVec3::new(-1.0, 0.0, 2.0), DVec3::new(1.0, 0.0, 2.0)]);
        let behind = polyline(&[DVec3::new(-1.0, 0.0, -3.0), DVec3::new(1.0, 0.0, -3.0)]);
        let r = ray(DVec3::Z * 9.0, -DVec3::Z);

        for order in [
            vec![("behind", behind.clone()), ("front", front.clone())],
            vec![("front", front), ("behind", behind)],
        ] {
            let hit = raycast_curves(&r, order, 10.0, flat_scale(100.0)).expect("both are on it");
            assert_eq!(
                hit.curve(),
                "front",
                "the nearer of a tie, whatever the order"
            );
            assert!((hit.t() - 7.0).abs() < TIGHT);
        }
    }

    #[test]
    fn a_segment_with_no_screen_scale_is_dropped_rather_than_mirrored() {
        // `pixels_per_metre_at` answers `None` at or behind a perspective eye,
        // where a bare f64 would put the point on the far side of the screen at
        // a plausible-looking distance. Here the whole of one curve is refused
        // and the other still answers.
        let refused = polyline(&[DVec3::new(-1.0, 0.0, 0.0), DVec3::new(1.0, 0.0, 0.0)]);
        let allowed = polyline(&[DVec3::new(-1.0, 0.05, 0.0), DVec3::new(1.0, 0.05, 0.0)]);
        let r = ray(DVec3::Z * 4.0, -DVec3::Z);
        let scale = |point: DVec3| (point.y > 0.0).then_some(100.0);

        let hit = raycast_curves(
            &r,
            [("refused", refused), ("allowed", allowed)],
            10.0,
            scale,
        )
        .expect("one curve still has a scale");
        assert_eq!(hit.curve(), "allowed");
        assert!((hit.distance_px() - 5.0).abs() < LOOSE);
    }

    #[test]
    fn nothing_is_picked_from_an_empty_document_or_through_a_broken_radius() {
        let r = ray(DVec3::Z * 4.0, -DVec3::Z);
        let curve = polyline(&[DVec3::NEG_X, DVec3::X]);
        let none: [((), Vec<(DVec3, DVec3)>); 0] = [];
        assert!(raycast_curves(&r, none, 10.0, flat_scale(100.0)).is_none());

        // A NaN radius compares false against every distance, so an unguarded
        // `> radius_px` would accept the whole document instead of refusing it.
        for radius in [f64::NAN, f64::INFINITY, -1.0] {
            assert!(
                raycast_curves(&r, [((), curve.clone())], radius, flat_scale(100.0)).is_none(),
                "radius {radius} is not a radius"
            );
        }
        // And the guard is about the radius alone: 0 px still picks a curve the
        // pointer is exactly on.
        assert!(raycast_curves(&r, [((), curve)], 0.0, flat_scale(100.0)).is_some());
    }

    #[test]
    fn the_reported_point_is_on_the_curve_at_the_reported_depth() {
        // The three numbers a caller acts on have to describe one place: the
        // point is on the segment, the pixel distance is that gap scaled, and
        // `t` is where the ray passes it — which is what makes `t` comparable
        // with `TriangleHit::t` when a surface is under the cursor too.
        let mut rng = Lcg(0x2c9_f00d);
        let mut hits = 0;
        for _ in 0..400 {
            let (a, b) = (rng.next_vec() * 3.0, rng.next_vec() * 3.0);
            let Some(r) = Ray::new(rng.next_vec() * 8.0, rng.next_vec()) else {
                continue;
            };
            let Some(hit) = raycast_curves(&r, [(0_u8, vec![(a, b)])], 400.0, flat_scale(10.0))
            else {
                continue;
            };
            hits += 1;
            let (distance, point) = point_segment_nearest(hit.point(), a, b);
            assert!(distance < LOOSE, "the point left the segment by {distance}");
            assert!((point - hit.point()).length() < LOOSE);
            assert!(
                (ray_point_distance(&r, hit.point()) * 10.0 - hit.distance_px()).abs() < LOOSE,
                "the pixel distance is not the gap it scaled"
            );
            assert!(hit.t() >= 0.0, "a ray has no negative part");
            assert!(
                (r.at(hit.t()) - hit.point()).length()
                    >= ray_point_distance(&r, hit.point()) - LOOSE,
                "t names a point on the ray no nearer than the nearest"
            );
        }
        assert!(hits > 100, "only {hits} of 400 rays were within the radius");
    }

    // --- the marquee (`2.12`) ----------------------------------------------

    /// The unit square, as a rectangle a marquee test can be aimed at.
    fn unit_rect() -> ScreenRect {
        ScreenRect::from_corners(DVec2::ZERO, DVec2::new(1.0, 1.0)).expect("finite corners")
    }

    /// A projection with no camera in it: drop `z` and keep `x`, `y` as pixels,
    /// so a test states the screen positions it means. `None` behind the plane
    /// `z < 0`, which stands in for "behind the eye".
    fn flat_projection(point: DVec3) -> Option<DVec2> {
        (point.z >= 0.0).then_some(DVec2::new(point.x, point.y))
    }

    // --- the selection set (`2.12`) ----------------------------------------

    /// The three invariants [`SelectionRest`] promises, asserted together after
    /// every operation a test performs — which is the only honest way to state
    /// them, since each operation can break any of them.
    fn assert_invariants(set: &SelectionRest<u32>, anchor: Option<u32>) {
        if let Some(anchor) = anchor {
            assert!(
                !set.rest.contains(&anchor),
                "the anchor {anchor} is also in the rest"
            );
        } else {
            assert!(
                set.rest.is_empty(),
                "the rest holds {:?} with no anchor",
                set.rest
            );
        }
        let members: Vec<u32> = set.iter(anchor).collect();
        assert_eq!(members.len(), set.len(anchor), "len disagrees with iter");
        let unique: BTreeSet<u32> = members.iter().copied().collect();
        assert_eq!(unique.len(), members.len(), "a member is selected twice");
        for &id in &members {
            assert!(set.contains(anchor, id));
        }
    }

    #[test]
    fn selecting_the_same_thing_twice_selects_it_once() {
        // A set, not a list: Shift-clicking one object five times is one
        // member, and the count the chrome states has to agree with what
        // `Delete` will remove.
        let mut set = SelectionRest::new();
        let mut anchor = None;
        for id in [7_u32, 3, 7, 3, 7] {
            set.add(&mut anchor, id);
            assert_invariants(&set, anchor);
        }
        assert_eq!(set.len(anchor), 2);
        assert_eq!(anchor, Some(7), "the anchor is the thing named last");
        assert_eq!(set.iter(anchor).collect::<Vec<_>>(), vec![7, 3]);
    }

    #[test]
    fn removing_the_anchor_promotes_a_survivor() {
        // Invariant 3, and the one whose absence is hardest to explain in use:
        // an object left selected with no anchor draws no gumball and
        // highlights no panel row, so it looks deselected and behaves selected.
        let mut set = SelectionRest::new();
        let mut anchor = None;
        for id in [1_u32, 2, 3] {
            set.add(&mut anchor, id);
        }
        assert_eq!(anchor, Some(3));
        set.remove(&mut anchor, 3);
        assert_invariants(&set, anchor);
        assert!(anchor.is_some(), "two were left and neither is the anchor");
        assert_eq!(set.len(anchor), 2);
        // Removing what is not selected changes nothing at all.
        let before = (set.clone(), anchor);
        set.remove(&mut anchor, 99);
        assert_eq!((set.clone(), anchor), before);
        // Emptying it leaves the honest empty state, not an orphaned rest.
        for id in [1_u32, 2, 3] {
            set.remove(&mut anchor, id);
        }
        assert_invariants(&set, anchor);
        assert!(set.is_empty(anchor));
        assert_eq!(set.len(anchor), 0);
    }

    #[test]
    fn a_prune_drops_dead_handles_and_keeps_the_anchor_when_it_can() {
        // What a document change owes: a handle is generational, so an undo can
        // leave the set naming things that are gone. A stale member is harmless
        // to resolve and *not* harmless to count.
        let mut set = SelectionRest::new();
        let mut anchor = None;
        for id in [10_u32, 20, 30, 40] {
            set.add(&mut anchor, id);
        }
        assert_eq!(anchor, Some(40));
        set.retain(&mut anchor, |id| id != 20);
        assert_invariants(&set, anchor);
        assert_eq!(
            anchor,
            Some(40),
            "a live anchor is not disturbed by a prune"
        );
        assert_eq!(set.iter(anchor).collect::<Vec<_>>(), vec![40, 10, 30]);
        // Pruning the anchor itself promotes, exactly as removing it does.
        set.retain(&mut anchor, |id| id != 40);
        assert_invariants(&set, anchor);
        assert_eq!(set.len(anchor), 2);
        assert!(!set.contains(anchor, 40));
        // And a prune that keeps nothing is the empty selection.
        set.retain(&mut anchor, |_| false);
        assert_invariants(&set, anchor);
        assert!(set.is_empty(anchor));
    }

    #[test]
    fn every_sequence_of_operations_leaves_the_set_consistent() {
        // The invariants are stated per operation above; this is the same
        // statement over sequences, which is where an ordering assumption
        // (add-then-remove-then-add of one id, say) would show.
        let mut rng = Lcg(0x5e1_ec7);
        let mut set = SelectionRest::new();
        let mut anchor: Option<u32> = None;
        let mut seen_multi = false;
        for _ in 0..2000 {
            let id = (rng.next_unit() * 6.0) as u32;
            match (rng.next_unit() * 10.0) as u32 {
                0..=5 => set.add(&mut anchor, id),
                6..=8 => set.remove(&mut anchor, id),
                _ => set.retain(&mut anchor, |member| member % 2 == 0),
            }
            assert_invariants(&set, anchor);
            seen_multi |= set.len(anchor) > 2;
        }
        assert!(
            seen_multi,
            "the walk never built a selection worth checking"
        );
        set.clear(&mut anchor);
        assert_invariants(&set, anchor);
        assert!(set.is_empty(anchor));
    }

    #[test]
    fn pixels_and_ndc_are_inverses_including_the_y_flip() {
        // Stated against the function that maps the other way, because that is
        // the contract: a marquee is measured in pixels and tested against
        // points projected into NDC, so a sign slip between them mirrors the
        // catch about the horizon and is invisible in the middle row of the
        // viewport.
        use crate::command::acquire::ndc_from_pixels;
        let (width, height) = (1200.0, 800.0);
        for (x, y) in [
            (0.0, 0.0),
            (width, height),
            (width * 0.5, height * 0.5),
            (17.0, 763.0),
        ] {
            let ndc = ndc_from_pixels(x, y, width, height).expect("a usable viewport");
            let back = pixels_from_ndc(ndc, width, height).expect("a usable viewport");
            assert!((back - DVec2::new(x, y)).length() < TIGHT, "{x},{y}");
        }
        // The flip itself, stated once rather than only implied: the top of the
        // canvas is y = 0 in pixels and y = +1 in NDC.
        let top = pixels_from_ndc(DVec2::new(0.0, 1.0), width, height).expect("a usable viewport");
        assert!(top.y.abs() < TIGHT, "NDC +y is the top of the canvas");
        assert!(pixels_from_ndc(DVec2::ZERO, 0.0, height).is_none());
        assert!(pixels_from_ndc(DVec2::new(f64::NAN, 0.0), width, height).is_none());
    }

    #[test]
    fn a_rectangle_is_the_same_whichever_corner_the_drag_started_from() {
        // The gesture reports press and release, in that order, and either can
        // be any corner. A rectangle that depended on which would catch
        // different objects for the same two points on screen.
        let corners = [
            (DVec2::new(1.0, 2.0), DVec2::new(4.0, 6.0)),
            (DVec2::new(4.0, 6.0), DVec2::new(1.0, 2.0)),
            (DVec2::new(1.0, 6.0), DVec2::new(4.0, 2.0)),
            (DVec2::new(4.0, 2.0), DVec2::new(1.0, 6.0)),
        ];
        for (a, b) in corners {
            let rect = ScreenRect::from_corners(a, b).expect("finite corners");
            assert_eq!(rect.min(), DVec2::new(1.0, 2.0));
            assert_eq!(rect.max(), DVec2::new(4.0, 6.0));
        }
        assert!(ScreenRect::from_corners(DVec2::ZERO, DVec2::new(f64::NAN, 0.0)).is_none());
    }

    #[test]
    fn the_drag_direction_alone_chooses_the_rule() {
        // D60: left to right encloses, right to left crosses. The vertical
        // travel says nothing, and a drag with no horizontal travel is the
        // narrower rule.
        let from = DVec2::new(10.0, 10.0);
        for to in [DVec2::new(20.0, 0.0), DVec2::new(20.0, 30.0), from] {
            assert_eq!(MarqueeMode::from_drag(from, to), MarqueeMode::Window);
        }
        for to in [DVec2::new(0.0, 0.0), DVec2::new(9.0, 30.0)] {
            assert_eq!(MarqueeMode::from_drag(from, to), MarqueeMode::Crossing);
        }
    }

    #[test]
    fn window_takes_only_what_is_wholly_inside_and_crossing_takes_what_is_touched() {
        // The one property that separates the two rules, stated over the same
        // three candidates: inside, straddling the edge, and clear of it.
        let rect = unit_rect();
        let inside = [DVec3::new(0.25, 0.25, 0.0), DVec3::new(0.75, 0.75, 0.0)];
        let straddling = [DVec3::new(0.5, 0.5, 0.0), DVec3::new(2.0, 2.0, 0.0)];
        let outside = [DVec3::new(3.0, 3.0, 0.0), DVec3::new(4.0, 4.0, 0.0)];
        let candidates = || [("in", inside), ("edge", straddling), ("out", outside)];

        let window = marquee_points(&rect, MarqueeMode::Window, candidates(), flat_projection);
        assert_eq!(window, vec!["in"]);
        let crossing = marquee_points(&rect, MarqueeMode::Crossing, candidates(), flat_projection);
        assert_eq!(crossing, vec!["in", "edge"]);
        // Every window catch is a crossing catch, over any rectangle: enclosed
        // implies touched, and a rule that broke that would make the two
        // gestures disagree about an object the user did not move past.
        for id in &window {
            assert!(crossing.contains(id), "{id} was enclosed but not touched");
        }
    }

    #[test]
    fn the_boundary_is_inclusive_on_both_rules() {
        // A pick radius that excluded its own edge would make an object placed
        // exactly on the marquee's line unselectable, which is invisible in a
        // test written with round numbers and infuriating in use.
        let rect = unit_rect();
        let on_edge = [DVec3::new(0.0, 0.0, 0.0), DVec3::new(1.0, 1.0, 0.0)];
        for mode in [MarqueeMode::Window, MarqueeMode::Crossing] {
            assert!(mode.takes_points(&rect, on_edge.map(flat_projection)));
        }
        // A zero-extent marquee is degenerate and still answers: it catches the
        // point it is exactly over under either rule.
        let dot = ScreenRect::from_corners(DVec2::ZERO, DVec2::ZERO).expect("finite");
        assert!(MarqueeMode::Window.takes_points(&dot, [Some(DVec2::ZERO)]));
        assert!(MarqueeMode::Crossing.takes_points(&dot, [Some(DVec2::ZERO)]));
    }

    #[test]
    fn a_point_that_does_not_project_fails_a_window_and_only_skips_a_crossing() {
        // An object reaching behind the eye is not wholly inside any rectangle
        // on screen; but the part of it that *is* on screen can genuinely cross
        // one, and dropping the candidate outright would make an object
        // unselectable exactly when the camera is inside it.
        let rect = unit_rect();
        let half_behind = [DVec3::new(0.5, 0.5, 0.0), DVec3::new(0.6, 0.6, -1.0)];
        assert!(!MarqueeMode::Window.takes_points(&rect, half_behind.map(flat_projection)));
        assert!(MarqueeMode::Crossing.takes_points(&rect, half_behind.map(flat_projection)));
        // Nothing on screen at all is caught by neither.
        let all_behind = [DVec3::new(0.5, 0.5, -1.0), DVec3::new(0.6, 0.6, -2.0)];
        for mode in [MarqueeMode::Window, MarqueeMode::Crossing] {
            assert!(!mode.takes_points(&rect, all_behind.map(flat_projection)));
        }
        // And a candidate with no geometry is inside nothing.
        for mode in [MarqueeMode::Window, MarqueeMode::Crossing] {
            assert!(!mode.takes_points(&rect, []));
        }
    }

    #[test]
    fn a_crossing_is_exact_about_linework_where_extents_would_over_select() {
        // The reason `meets_segment` exists rather than a bounding-box test: the
        // diagonal's box covers the whole square, and the segment misses the
        // rectangle in its far corner entirely.
        let far_corner = ScreenRect::from_corners(DVec2::new(9.0, 0.0), DVec2::new(10.0, 1.0))
            .expect("finite corners");
        let diagonal = [(DVec3::ZERO, DVec3::new(10.0, 10.0, 0.0))];
        assert!(!MarqueeMode::Crossing.takes_segments(
            &far_corner,
            diagonal.map(|(a, b)| (flat_projection(a), flat_projection(b)))
        ));
        // The same rectangle slid onto the line does catch it.
        let on_the_line = ScreenRect::from_corners(DVec2::new(4.0, 4.0), DVec2::new(6.0, 6.0))
            .expect("finite corners");
        assert!(MarqueeMode::Crossing.takes_segments(
            &on_the_line,
            diagonal.map(|(a, b)| (flat_projection(a), flat_projection(b)))
        ));
        // A segment wholly inside is caught by both rules; one with an endpoint
        // outside is caught only by the crossing.
        let inside = [(DVec3::new(4.5, 4.5, 0.0), DVec3::new(5.5, 5.5, 0.0))];
        let leaving = [(DVec3::new(5.0, 5.0, 0.0), DVec3::new(50.0, 5.0, 0.0))];
        let project = |(a, b): (DVec3, DVec3)| (flat_projection(a), flat_projection(b));
        assert!(MarqueeMode::Window.takes_segments(&on_the_line, inside.map(project)));
        assert!(MarqueeMode::Crossing.takes_segments(&on_the_line, inside.map(project)));
        assert!(!MarqueeMode::Window.takes_segments(&on_the_line, leaving.map(project)));
        assert!(MarqueeMode::Crossing.takes_segments(&on_the_line, leaving.map(project)));
    }

    #[test]
    fn a_segment_that_meets_the_rectangle_meets_it_from_either_end() {
        // `meets_segment` clips a parameter interval, and the interval runs from
        // `a` to `b`: an asymmetry in it would make a curve's selectability
        // depend on which end the document happened to store first.
        let rect = ScreenRect::from_corners(DVec2::new(-1.0, -1.0), DVec2::new(1.0, 1.0))
            .expect("finite corners");
        let mut rng = Lcg(0x0dd_ba11);
        let mut met = 0;
        for _ in 0..400 {
            let a = DVec2::new(rng.next_signed() * 3.0, rng.next_signed() * 3.0);
            let b = DVec2::new(rng.next_signed() * 3.0, rng.next_signed() * 3.0);
            let forward = rect.meets_segment(a, b);
            assert_eq!(forward, rect.meets_segment(b, a), "{a:?} -> {b:?}");
            met += usize::from(forward);
            // An endpoint inside is a meeting, whatever the other end does.
            if rect.contains_point(a) || rect.contains_point(b) {
                assert!(forward);
            }
        }
        assert!(met > 20, "only {met} of 400 random segments met the square");
    }

    #[test]
    fn the_catch_is_in_the_callers_order_and_holds_only_its_own_handles() {
        // The walk is an arena walk at the app boundary, so a stable order is
        // what makes a marquee's result reproducible — and the ids that come
        // back are the caller's, which is what lets one routine serve objects
        // and curves.
        let rect = ScreenRect::from_corners(DVec2::ZERO, DVec2::new(10.0, 10.0)).expect("finite");
        let inside = |x: f64| [DVec3::new(x, 1.0, 0.0), DVec3::new(x + 0.5, 2.0, 0.0)];
        let candidates = [(7_u32, inside(1.0)), (3, inside(2.0)), (5, inside(3.0))];
        assert_eq!(
            marquee_points(&rect, MarqueeMode::Window, candidates, flat_projection),
            vec![7, 3, 5]
        );
    }
}
