//! Ray/primitive intersection: Möller–Trumbore [`ray_triangle`] and a
//! [`ray_aabb`] broad phase. Owned by task `2.0`.
//!
//! Picking raycasts the tessellation first, then refines to the exact surface
//! via `ParametricSurface`.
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

use crate::camera::Ray;
use crate::kernel::tol::Tolerance;
use glam::DVec3;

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
/// carries the triangle's area: it has units of m², and comparing it to an
/// absolute constant makes the test *scale-dependent*. With the usual `1e-8`,
/// every triangle smaller than about 1e-4 m on a side is declared edge-on from
/// every direction and becomes permanently unpickable — a real case here, since
/// tessellating an arc at `Tolerance::linear` produces exactly such slivers.
/// Dividing by `|n|` leaves `|d . n_hat|`, which is the sine of the angle
/// between the ray and the plane: dimensionless, scale-free, and comparable
/// against `Tolerance::angular` — the tolerance whose job that is. This mirrors
/// `tol::sin_angle_between`'s reason for normalising before the cross product.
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

#[cfg(test)]
mod tests {
    use super::*;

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
        // The regression for an absolute determinant epsilon: this triangle's
        // |det| is about 1e-12, so any `|det| < 1e-8` implementation calls a
        // dead-on hit "edge-on" and the sliver becomes invisible to picking
        // from every direction. Arc tessellation at `Tolerance::linear`
        // produces triangles this thin routinely.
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
}
