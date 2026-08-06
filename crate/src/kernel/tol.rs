//! Tolerance model. Contract landed by `SETUP-2`; the comparison helpers are
//! task `0.1`.
//!
//! Every kernel algorithm takes `&Tolerance` explicitly — no global, no default
//! parameter (`AGENTS.md` invariant 4). Per **D8** the active tolerance is stored
//! on the `Document`, so it is versioned with the model rather than being a
//! compile-time constant.
//!
//! Two scales, deliberately different by two orders of magnitude:
//!
//! - `linear` (~1e-7 m) is the *computational* tolerance: when two numbers are
//!   close enough to be treated as equal by an algorithm.
//! - `join` (~1e-5 m) is the *topological* tolerance: when two points are close
//!   enough to be declared the same vertex. It must be the coarser of the two,
//!   which is why `Tolerance::new` rejects `join < linear`.
//!
//! Why this stays meaningful: model coordinates are bounded to roughly ±1e4 m by
//! construction (D8 puts survey offsets in `MapConversion`, not in the model), and
//! f64 resolves ~2e-12 m at 1e4 m — five orders of margin under `linear`.

use glam::DVec3;

/// Tolerance bundle. Fields are **private** and reachable only through
/// [`Tolerance::new`], so the `join >= linear` invariant cannot be bypassed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tolerance {
    linear: f64,
    angular: f64,
    join: f64,
}

impl Tolerance {
    /// Computational tolerance, metres.
    pub const DEFAULT_LINEAR: f64 = 1e-7;
    /// Angular tolerance, radians.
    pub const DEFAULT_ANGULAR: f64 = 1e-9;
    /// Topological identity ("is this the same vertex?") tolerance, metres.
    pub const DEFAULT_JOIN: f64 = 1e-5;

    /// Checked constructor. Returns `None` unless every value is finite and
    /// strictly positive and `join >= linear`.
    ///
    /// A zero or negative tolerance is rejected rather than clamped: it almost
    /// always means a unit-conversion bug upstream, and silently substituting a
    /// default would hide it.
    pub fn new(linear: f64, angular: f64, join: f64) -> Option<Self> {
        let all_usable = [linear, angular, join]
            .iter()
            .all(|v| v.is_finite() && *v > 0.0);
        if !all_usable || join < linear {
            return None;
        }
        Some(Self {
            linear,
            angular,
            join,
        })
    }

    /// Computational tolerance, metres.
    pub const fn linear(&self) -> f64 {
        self.linear
    }

    /// Angular tolerance, radians.
    pub const fn angular(&self) -> f64 {
        self.angular
    }

    /// Topological identity tolerance, metres. Always `>= linear()`.
    pub const fn join(&self) -> f64 {
        self.join
    }
}

impl Default for Tolerance {
    fn default() -> Self {
        // Safe to unwrap-by-construction: the defaults satisfy the invariant.
        // Written without `unwrap` so a future edit to the constants cannot
        // panic at runtime; a broken default degrades to the same values.
        Self {
            linear: Self::DEFAULT_LINEAR,
            angular: Self::DEFAULT_ANGULAR,
            join: Self::DEFAULT_JOIN,
        }
    }
}

/// Unit vector along `v`, or `None` if `v` has no usable direction.
///
/// **This is the one place that rule is written** (`0.1a`). A vector is
/// directionless in exactly three ways, and all three fail closed here:
///
/// - **zero length** — neither parallel nor antiparallel to anything, so callers
///   must reject it rather than invent an answer. `0.2` guarantees such inputs
///   occur: `ParametricCurve::derivative` is documented as unnormalised and may
///   legitimately return zero at a degenerate parameter.
/// - **a non-finite component** — `length()` is then `NaN` or `inf`.
/// - **a magnitude outside roughly `[1e-154, 1e154]`**, where the squaring
///   inside `length()` underflows to 0 or overflows to `inf`. Model coordinates
///   are bounded to about ±1e4 m (see the module header), so this is ~150 orders
///   of magnitude outside the reachable domain; it is documented and tested
///   rather than pre-scaled against.
///
/// Without the check `DVec3::normalize` would return a silently wrong zero or
/// `NaN` vector — `normalize` is `self * self.length_recip()`, and `recip(inf)`
/// is `0.0` — and a frame built from one is broken from birth.
///
/// `pub(crate)` rather than `pub` on **D12**: every caller that needs it is in
/// this crate (`cplane.rs` today; Phase 3's drawing tools and Phase 5's
/// `CPlane Object` next), and widening later is additive where narrowing is not.
pub(crate) fn unit(v: DVec3) -> Option<DVec3> {
    let len = v.length();
    // `is_finite` first, so the length comparison never sees a `NaN` — a
    // non-finite component makes `length()` `NaN` or `inf`, and both are
    // rejected here rather than by a comparison that would quietly answer
    // `false` and fall through.
    if !len.is_finite() || len <= 0.0 {
        return None;
    }
    let u = v / len;
    u.is_finite().then_some(u)
}

/// Sine of the angle between `a` and `b`, independent of their magnitudes.
///
/// `None` when either vector has no usable direction; [`unit`] defines that.
///
/// The vectors are normalised *before* the cross product rather than dividing
/// the cross magnitude by `|a| * |b|` afterwards. `length()` squares, so the
/// latter overflows well inside the representable range: two vectors of
/// magnitude 1e150 a hair apart have cross components near 1e290, whose squares
/// are `inf`, and the ratio then reports genuinely parallel vectors as not
/// parallel. Normalising first bounds every intermediate by 1, which is also why
/// the result needs no finiteness check of its own: the cross product of two
/// vectors [`unit`] accepted is bounded by `sqrt(12)`.
fn sin_angle_between(a: DVec3, b: DVec3) -> Option<f64> {
    Some(unit(a)?.cross(unit(b)?).length())
}

/// Comparison helpers.
///
/// Two requirements that are easy to get wrong and are therefore recorded here
/// rather than only in `PLAN.md`:
///
/// 1. **`same_dir` and `parallel` must use the cross-product formulation**, not
///    `1 - a.dot(b)`. For unit vectors at small angles `1 - cos(theta)` is
///    `~theta^2 / 2`, which underflows f64 epsilon (2.2e-16) at around
///    `theta = 1e-8` — so a dot-product test *cannot* resolve the default 1e-9
///    angular tolerance. `|a x b| ~= theta` is well conditioned. `same_dir` must
///    additionally require `a.dot(b) >= 0` so antiparallel vectors are rejected;
///    `parallel` accepts them.
/// 2. **Tolerant comparison is not transitive** (`AGENTS.md` invariant 4). Do not
///    write code that assumes it is, and keep the test that pins it.
///
/// Every comparison is **inclusive** at the tolerance (`<=`), and every one of
/// them is false when handed a `NaN`, which is what makes a degenerate input
/// fail a same-ness check instead of silently passing it.
impl Tolerance {
    /// `|x| <= linear`.
    pub fn near_zero(&self, x: f64) -> bool {
        x.abs() <= self.linear
    }

    /// `|a - b| <= linear`. Absolute, not relative — model coordinates are
    /// bounded, so a relative test would make tolerance vary across the model.
    pub fn near_eq(&self, a: f64, b: f64) -> bool {
        (a - b).abs() <= self.linear
    }

    /// Same point at *computational* tolerance: `|a - b| <= linear`.
    ///
    /// Euclidean distance, not per-component: a component-wise test would make
    /// the tolerance region a cube, so two points could compare equal at up to
    /// `sqrt(3) * linear` apart along a diagonal.
    pub fn same_point(&self, a: DVec3, b: DVec3) -> bool {
        (a - b).length() <= self.linear
    }

    /// Same point at *topological* tolerance: `|a - b| <= join`. This is the one
    /// topology uses to decide two vertices are one vertex.
    ///
    /// Since `join >= linear` is a construction invariant, `same_point` implies
    /// `points_join` for every pair of points.
    pub fn points_join(&self, a: DVec3, b: DVec3) -> bool {
        (a - b).length() <= self.join
    }

    /// Same direction, sign-sensitive. Cross-product formulation; see the note
    /// above. Antiparallel vectors are **not** the same direction.
    ///
    /// Magnitudes are divided out, so this compares directions only: scaling
    /// either argument by any positive factor cannot change the result. Without
    /// that, `|a x b| = |a| |b| sin(theta)` would measure an angle against a
    /// tolerance that drifts with vector length — and unnormalised vectors are
    /// the norm here, not the exception (see [`sin_angle_between`]).
    pub fn same_dir(&self, a: DVec3, b: DVec3) -> bool {
        self.parallel(a, b) && a.dot(b) >= 0.0
    }

    /// Parallel, sign-insensitive: antiparallel counts as parallel.
    pub fn parallel(&self, a: DVec3, b: DVec3) -> bool {
        sin_angle_between(a, b).is_some_and(|sine| sine <= self.angular)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_satisfy_the_join_invariant() {
        let t = Tolerance::default();
        assert!(t.join() >= t.linear());
        assert_eq!(t.linear(), Tolerance::DEFAULT_LINEAR);
        assert_eq!(t.angular(), Tolerance::DEFAULT_ANGULAR);
        assert_eq!(t.join(), Tolerance::DEFAULT_JOIN);
    }

    #[test]
    fn default_matches_the_checked_constructor() {
        // If these ever diverge, one path is bypassing the invariant.
        let built = Tolerance::new(
            Tolerance::DEFAULT_LINEAR,
            Tolerance::DEFAULT_ANGULAR,
            Tolerance::DEFAULT_JOIN,
        )
        .expect("documented defaults must be constructible");
        assert_eq!(built, Tolerance::default());
    }

    #[test]
    fn constructor_rejects_join_finer_than_linear() {
        // The whole point of the checked constructor: topological tolerance may
        // never be tighter than computational tolerance.
        assert!(Tolerance::new(1e-5, 1e-9, 1e-7).is_none());
        // Equal is allowed -- the invariant is `>=`, not `>`.
        assert!(Tolerance::new(1e-7, 1e-9, 1e-7).is_some());
    }

    #[test]
    fn constructor_rejects_unusable_values() {
        for (linear, angular, join) in [
            (0.0, 1e-9, 1e-5),
            (-1e-7, 1e-9, 1e-5),
            (1e-7, 0.0, 1e-5),
            (1e-7, -1e-9, 1e-5),
            (1e-7, 1e-9, 0.0),
            (f64::NAN, 1e-9, 1e-5),
            (1e-7, f64::INFINITY, 1e-5),
            (1e-7, 1e-9, f64::NAN),
        ] {
            assert!(
                Tolerance::new(linear, angular, join).is_none(),
                "({linear}, {angular}, {join}) must be rejected"
            );
        }
    }

    #[test]
    fn accessors_round_trip_exactly() {
        let t = Tolerance::new(2e-7, 3e-9, 4e-5).expect("valid");
        assert_eq!(t.linear(), 2e-7);
        assert_eq!(t.angular(), 3e-9);
        assert_eq!(t.join(), 4e-5);
    }

    /// Pins the hazard that forces the cross-product formulation in `same_dir`.
    /// If this ever fails, f64 has changed and the argument needs revisiting.
    #[test]
    fn dot_product_cannot_resolve_the_default_angular_tolerance() {
        // 1 - cos(theta) ~= theta^2/2, which vanishes in f64 well before the
        // default 1e-9 rad tolerance is reached.
        assert_eq!(1.0 - (1e-8f64).cos(), 0.0);
        // The cross-product magnitude, by contrast, tracks theta linearly and
        // stays resolvable far below the tolerance.
        let theta = 1e-8f64;
        let a = DVec3::X;
        let b = DVec3::new(theta.cos(), theta.sin(), 0.0);
        assert!(a.cross(b).length() > 1e-9);
    }

    /// Unit vector in the XY plane at `theta` from +X. This construction is
    /// deliberately well conditioned: the cross product against another such
    /// vector reduces to `sin(t2 - t1)` in the z component with no catastrophic
    /// cancellation, so the tests below measure the implementation rather than
    /// float luck.
    fn dir_at(theta: f64) -> DVec3 {
        DVec3::new(theta.cos(), theta.sin(), 0.0)
    }

    // -- scalar comparisons ------------------------------------------------

    #[test]
    fn near_zero_is_inclusive_at_the_tolerance() {
        let t = Tolerance::default();
        let linear = t.linear();
        assert!(t.near_zero(0.0));
        assert!(t.near_zero(linear), "the comparison is <=, not <");
        assert!(t.near_zero(-linear), "and it is symmetric about zero");
        assert!(!t.near_zero(linear * 1.000_001));
        assert!(!t.near_zero(-linear * 1.000_001));
    }

    #[test]
    fn near_eq_is_absolute_not_relative() {
        let t = Tolerance::default();
        let delta = t.linear() * 0.5;
        // The same absolute gap decides the same way at the origin and at the
        // far edge of the model's coordinate range. A relative test would call
        // the second pair equal, silently coarsening tolerance across the site.
        assert!(t.near_eq(0.0, delta));
        assert!(t.near_eq(1e4, 1e4 + delta));
        let gap = t.linear() * 2.0;
        assert!(!t.near_eq(0.0, gap));
        assert!(!t.near_eq(1e4, 1e4 + gap));
    }

    #[test]
    fn near_eq_is_symmetric_and_reflexive() {
        let t = Tolerance::default();
        for (a, b) in [(0.0, 0.0), (1.0, 1.0 + t.linear() * 0.5), (-3.5, 12.25)] {
            assert_eq!(t.near_eq(a, b), t.near_eq(b, a));
            assert!(t.near_eq(a, a));
            assert!(t.near_eq(b, b));
        }
    }

    /// `AGENTS.md` invariant 4: tolerant comparison is **not** transitive. Any
    /// algorithm that assumes it is — clustering vertices by a single pass of
    /// pairwise merges, for instance — is wrong, and this is the counterexample.
    #[test]
    fn near_eq_is_not_transitive() {
        let t = Tolerance::default();
        let (a, b, c) = (0.0, 0.6 * t.linear(), 1.2 * t.linear());
        assert!(t.near_eq(a, b));
        assert!(t.near_eq(b, c));
        assert!(
            !t.near_eq(a, c),
            "two hops of 0.6 tol must not add up to one hop of 1.2 tol"
        );
    }

    // -- point comparisons -------------------------------------------------

    #[test]
    fn same_point_measures_euclidean_distance_not_a_bounding_box() {
        let t = Tolerance::default();
        // Offset each component by 0.9 * linear / sqrt(3): inside a cube of
        // half-width linear, but at distance 0.9 * linear from the origin.
        let inside = DVec3::splat(0.9 * t.linear() / 3.0_f64.sqrt());
        assert!(t.same_point(DVec3::ZERO, inside));
        // Now the same trick with a per-component offset of exactly linear: a
        // component-wise implementation would accept this, at sqrt(3) * linear.
        let outside = DVec3::splat(t.linear());
        assert!(
            !t.same_point(DVec3::ZERO, outside),
            "a cube-shaped tolerance region would wrongly accept this"
        );
    }

    /// Inclusivity is asserted with **power-of-two tolerances measured from the
    /// origin**, the only regime where the boundary is exactly reproducible:
    /// `length()` is `sqrt(dot)`, and `sqrt((1e-5)^2)` comes back as
    /// `1.0000000000000000818e-5` — just *over* the tolerance. Every other
    /// distance assertion in this module therefore uses a margin rather than the
    /// exact boundary, and any future test that pins `<=` on a distance must use
    /// this same construction or it is testing rounding.
    #[test]
    fn point_comparisons_are_inclusive_at_the_tolerance() {
        let (linear, join) = (2f64.powi(-17), 2f64.powi(-13));
        let t = Tolerance::new(linear, Tolerance::DEFAULT_ANGULAR, join).expect("valid");
        // sqrt is exactly rounded, so sqrt((2^-17)^2) == 2^-17 exactly.
        assert_eq!((DVec3::Z * linear).length(), linear);

        assert!(t.same_point(DVec3::ZERO, DVec3::Z * linear));
        assert!(!t.same_point(DVec3::ZERO, DVec3::Z * (linear * 1.000_001)));
        assert!(t.points_join(DVec3::ZERO, DVec3::Z * join));
        assert!(!t.points_join(DVec3::ZERO, DVec3::Z * (join * 1.000_001)));
    }

    #[test]
    fn same_point_is_reflexive_and_symmetric_away_from_the_origin() {
        let t = Tolerance::default();
        let p = DVec3::new(3.0, -4.0, 5.0);
        let near = p + DVec3::X * (t.linear() * 0.5);
        let far = p + DVec3::X * (t.linear() * 2.0);
        assert!(t.same_point(p, p));
        assert!(t.same_point(p, near) && t.same_point(near, p));
        assert!(!t.same_point(p, far) && !t.same_point(far, p));
    }

    /// The two scales are two orders of magnitude apart on purpose: points that
    /// are distinct computationally can still be one vertex topologically.
    #[test]
    fn points_join_is_coarser_than_same_point() {
        let t = Tolerance::default();
        let p = DVec3::new(1.0, 2.0, 3.0);
        // Comfortably between the two scales: 50x the computational tolerance,
        // half the join tolerance.
        let gap = p + DVec3::Z * (t.linear() * 50.0);
        assert!(!t.same_point(p, gap));
        assert!(
            t.points_join(p, gap),
            "a 5e-6 m gap is under the 1e-5 m join tolerance: one vertex"
        );
        assert!(!t.points_join(p, p + DVec3::Z * (t.join() * 2.0)));
    }

    /// Follows from the `join >= linear` construction invariant, and topology
    /// depends on it: a pair the geometry calls coincident can never be handed
    /// to the topology layer as two separate vertices.
    #[test]
    fn same_point_always_implies_points_join() {
        let t = Tolerance::default();
        let p = DVec3::new(-7.0, 0.5, 2.0);
        for scale in [0.0, 0.5, 1.0, 50.0, 100.0, 1e4] {
            let q = p + DVec3::new(1.0, -2.0, 2.0).normalize() * (t.linear() * scale);
            assert!(
                !t.same_point(p, q) || t.points_join(p, q),
                "same_point without points_join at scale {scale}"
            );
        }
    }

    // -- direction comparisons ---------------------------------------------

    #[test]
    fn same_dir_resolves_angles_below_the_angular_tolerance() {
        let t = Tolerance::default();
        let angular = t.angular();
        assert!(t.same_dir(DVec3::X, DVec3::X));
        assert!(t.same_dir(DVec3::X, dir_at(angular * 0.5)));
        assert!(!t.same_dir(DVec3::X, dir_at(angular * 2.0)));
    }

    /// Inclusive at the boundary, pinned the same way as the point comparisons:
    /// a power-of-two tolerance, and `b` built directly rather than through
    /// `cos`/`sin` so no rounding enters. With `s = 2^-30`, `|X x (1, s, 0)|` is
    /// exactly `s` after normalisation — `sqrt(1 + s^2)` rounds to exactly 1, and
    /// `sqrt(s^2)` is exact — so `<=` versus `<` is genuinely observable here.
    #[test]
    fn direction_comparisons_are_inclusive_at_the_tolerance() {
        let angular = 2f64.powi(-30);
        let t = Tolerance::new(Tolerance::DEFAULT_LINEAR, angular, Tolerance::DEFAULT_JOIN)
            .expect("valid");
        let at_boundary = DVec3::new(1.0, angular, 0.0);
        assert_eq!(
            DVec3::X.cross(at_boundary / at_boundary.length()).length(),
            angular,
            "the construction must be exact or this tests rounding"
        );
        assert!(t.same_dir(DVec3::X, at_boundary));
        assert!(t.parallel(DVec3::X, at_boundary));
        let past_boundary = DVec3::new(1.0, angular * 1.000_001, 0.0);
        assert!(!t.same_dir(DVec3::X, past_boundary));
        assert!(!t.parallel(DVec3::X, past_boundary));
    }

    /// The regression test for the hazard documented on the impl block. A
    /// `1 - a.dot(b) <= angular` implementation returns *true* here, because
    /// `1 - cos(1e-8)` has already underflowed to exactly zero — it would call
    /// two directions 10x outside tolerance identical. The cross-product
    /// formulation rejects it.
    #[test]
    fn same_dir_rejects_what_a_dot_product_test_could_not_see() {
        let t = Tolerance::default();
        let theta = 1e-8;
        let (a, b) = (DVec3::X, dir_at(theta));
        assert_eq!(1.0 - a.dot(b), 0.0, "the dot-product test is blind here");
        assert!(
            !t.same_dir(a, b),
            "theta = 1e-8 rad is 10x the 1e-9 rad tolerance and must be rejected"
        );
        // And it still resolves an angle an order of magnitude *below* the
        // tolerance, where the dot-product test has no signal at all.
        assert!(t.same_dir(a, dir_at(1e-10)));
    }

    #[test]
    fn antiparallel_is_parallel_but_not_the_same_direction() {
        let t = Tolerance::default();
        for v in [DVec3::X, DVec3::Y, DVec3::Z, DVec3::new(1.0, -2.0, 3.0)] {
            assert!(t.parallel(v, -v));
            assert!(!t.same_dir(v, -v));
            assert!(t.same_dir(v, v));
            assert!(t.parallel(v, v));
        }
    }

    #[test]
    fn perpendicular_is_neither() {
        let t = Tolerance::default();
        assert!(!t.parallel(DVec3::X, DVec3::Y));
        assert!(!t.same_dir(DVec3::X, DVec3::Y));
        // Perpendicular still has a non-negative dot product, so this pins that
        // `same_dir` tests the angle and not merely the sign.
        assert_eq!(DVec3::X.dot(DVec3::Y), 0.0);
    }

    #[test]
    fn direction_tests_are_symmetric() {
        let t = Tolerance::default();
        let cases = [
            (DVec3::X, DVec3::X),
            (DVec3::X, -DVec3::X),
            (DVec3::X, DVec3::Y),
            (DVec3::X, dir_at(t.angular() * 0.5)),
            (DVec3::X, dir_at(t.angular() * 2.0)),
        ];
        for (a, b) in cases {
            assert_eq!(t.same_dir(a, b), t.same_dir(b, a));
            assert_eq!(t.parallel(a, b), t.parallel(b, a));
        }
    }

    /// Magnitudes are divided out, so these compare directions only. Without
    /// normalisation `|a x b| = |a| |b| sin(theta)` scales with vector length:
    /// the 1e-3 case below would pass as parallel purely for being short.
    #[test]
    fn direction_tests_ignore_vector_magnitude() {
        let t = Tolerance::default();
        let a = DVec3::new(1.0, 2.0, 3.0);
        let b = dir_at(t.angular() * 2.0);
        for scale in [1e-3, 1.0, 1e3, 1e6] {
            assert!(
                t.same_dir(a, a * scale),
                "positive scaling preserves direction"
            );
            assert!(t.parallel(a, a * scale));
            assert!(!t.same_dir(a, -a * scale), "negative scaling reverses it");
            assert!(t.parallel(a, -a * scale));
            // An out-of-tolerance angle stays out of tolerance at every scale.
            assert!(!t.same_dir(DVec3::X * scale, b * scale));
            assert!(!t.parallel(DVec3::X * scale, b * scale));
        }
    }

    /// Pins normalise-before-cross. These two vectors are 1e-10 rad apart, well
    /// inside the angular tolerance, and their individual lengths are finite —
    /// but the cross product's components land near 1e290, so squaring them
    /// inside `length()` overflows. A `|a x b| / (|a| |b|)` implementation gets
    /// `inf` and reports them as not parallel.
    #[test]
    fn direction_tests_survive_magnitudes_that_overflow_a_cross_product() {
        let t = Tolerance::default();
        let m = 1e150;
        let a = DVec3::X * m;
        let b = dir_at(1e-10) * m;
        assert!(a.length().is_finite() && b.length().is_finite());
        assert!(
            a.cross(b).length().is_infinite(),
            "the divide-afterwards route overflows here"
        );
        assert!(t.same_dir(a, b), "1e-10 rad apart is the same direction");
        assert!(t.parallel(a, b));
        assert!(t.parallel(a, -b));
        assert!(!t.same_dir(a, -b));
    }

    /// The documented outer limit: beyond about 1e154 the squaring inside
    /// `length()` overflows and below about 1e-154 it underflows to zero, so the
    /// vector is treated as directionless. Roughly 150 orders of magnitude
    /// outside the ±1e4 m model domain — pinned so the boundary is a known,
    /// fail-closed property rather than a surprise.
    #[test]
    fn magnitudes_outside_the_representable_band_are_directionless() {
        let t = Tolerance::default();
        for m in [1e200, 1e-200] {
            let (a, b) = (DVec3::X * m, DVec3::X * m);
            assert!(!t.same_dir(a, b), "magnitude {m} must fail closed");
            assert!(!t.parallel(a, b), "magnitude {m} must fail closed");
        }
        assert!(DVec3::splat(1e200).length().is_infinite());
        assert_eq!(DVec3::splat(1e-200).length(), 0.0);
    }

    /// A zero-length vector has no direction, so it is not the same direction as
    /// anything — including itself. `0.2`'s `derivative` is documented as
    /// unnormalised and may return zero at a degenerate parameter, so this path
    /// is reachable, and answering `true` would make a degenerate tangent match
    /// every direction in the model.
    #[test]
    fn a_zero_vector_has_no_direction() {
        let t = Tolerance::default();
        assert!(!t.same_dir(DVec3::ZERO, DVec3::X));
        assert!(!t.same_dir(DVec3::X, DVec3::ZERO));
        assert!(!t.parallel(DVec3::ZERO, DVec3::X));
        assert!(!t.parallel(DVec3::X, DVec3::ZERO));
        assert!(!t.same_dir(DVec3::ZERO, DVec3::ZERO));
        assert!(!t.parallel(DVec3::ZERO, DVec3::ZERO));
    }

    /// Every comparison must be false for `NaN` rather than accidentally true,
    /// so a degenerate value fails a same-ness check instead of passing it.
    #[test]
    fn nothing_compares_equal_to_nan() {
        let t = Tolerance::default();
        let nan = f64::NAN;
        let nan_vec = DVec3::new(nan, 0.0, 0.0);
        let inf_vec = DVec3::new(f64::INFINITY, 0.0, 0.0);

        assert!(!t.near_zero(nan));
        assert!(!t.near_eq(nan, nan));
        assert!(!t.near_eq(0.0, nan));
        assert!(!t.same_point(nan_vec, nan_vec));
        assert!(!t.points_join(nan_vec, DVec3::ZERO));
        assert!(!t.same_dir(nan_vec, DVec3::X));
        assert!(!t.parallel(nan_vec, DVec3::X));
        assert!(!t.same_dir(inf_vec, DVec3::X));
        assert!(!t.parallel(inf_vec, DVec3::X));
    }

    /// Non-transitivity again, on the angular comparison, since the vertex-merge
    /// mistake has an exact analogue in normal-based face merging.
    #[test]
    fn same_dir_is_not_transitive() {
        let t = Tolerance::default();
        let step = t.angular() * 0.6;
        let (a, b, c) = (dir_at(0.0), dir_at(step), dir_at(step * 2.0));
        assert!(t.same_dir(a, b));
        assert!(t.same_dir(b, c));
        assert!(!t.same_dir(a, c));
    }

    /// A coarser tolerance must never reject what a finer one accepts.
    #[test]
    fn loosening_a_tolerance_only_ever_accepts_more() {
        let fine = Tolerance::new(1e-9, 1e-11, 1e-7).expect("valid");
        let coarse = Tolerance::new(1e-6, 1e-8, 1e-4).expect("valid");
        for scale in [0.0, 0.5, 1.0, 2.0, 1e3] {
            let d = 1e-9 * scale;
            assert!(!fine.near_eq(0.0, d) || coarse.near_eq(0.0, d));
            let p = DVec3::X * d;
            assert!(!fine.same_point(DVec3::ZERO, p) || coarse.same_point(DVec3::ZERO, p));
            assert!(!fine.points_join(DVec3::ZERO, p) || coarse.points_join(DVec3::ZERO, p));
            let v = dir_at(1e-11 * scale);
            assert!(!fine.same_dir(DVec3::X, v) || coarse.same_dir(DVec3::X, v));
            assert!(!fine.parallel(DVec3::X, v) || coarse.parallel(DVec3::X, v));
        }
    }
}
