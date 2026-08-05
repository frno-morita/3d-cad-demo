//! Bounded straight line segment, generic over its point type. Task `0.2`.

use glam::{DAffine2, DAffine3, DVec2, DVec3};

use crate::kernel::geom::coord::Coord;
use crate::kernel::geotrait::{Invertible, ParametricCurve, SearchNearestParameter, Transformed};
use crate::kernel::tol::Tolerance;

/// A **bounded** segment from `start` to `end`, parameterised on `[0, 1]`.
///
/// Two deliberate choices:
///
/// - **Normalised parameter, not arc length.** `subs(t) = start + t * (end -
///   start)`, so `subs(0)` and `subs(1)` are the endpoints exactly (not
///   `length * t`, which reproduces an endpoint only up to a division). The cost
///   is that `der` has magnitude `length`, not 1 — every consumer must normalise
///   a tangent itself, which `geotrait` already requires.
/// - **Public fields, no checked constructor.** Unlike [`Arc`](super::Arc) and
///   [`Plane`](super::Plane) there is no invariant to protect: any two points
///   are a valid segment. A *degenerate* (zero-length) segment is therefore
///   representable, which is intentional — an edge collapsing to a point is a
///   condition topology must detect, not one the geometry type can prevent. Ask
///   [`Line::is_degenerate`] with an explicit tolerance; `der` returns the zero
///   vector there and `search_nearest_parameter` returns `None`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line<P> {
    /// Point at `t = 0`.
    pub start: P,
    /// Point at `t = 1`.
    pub end: P,
}

/// A line in a surface's 2D parameter space — the pcurve case.
pub type Line2 = Line<DVec2>;
/// A line in model space.
pub type Line3 = Line<DVec3>;

impl<P> Line<P> {
    /// Segment from `start` to `end`.
    pub const fn new(start: P, end: P) -> Self {
        Self { start, end }
    }
}

impl<P: Coord> Line<P> {
    /// `end - start`. Unnormalised, and equal to `der(t)` at every `t`.
    pub fn direction(&self) -> P {
        self.end - self.start
    }

    /// Euclidean length.
    pub fn length(&self) -> f64 {
        self.direction().length()
    }

    /// True when the segment has no usable direction: length within `linear`
    /// tolerance of zero, or a non-finite endpoint.
    ///
    /// The finiteness arm is not redundant — `near_zero(NaN)` is `false` by
    /// design (see `tol.rs`), so a `NaN` endpoint would otherwise report a
    /// perfectly healthy line.
    pub fn is_degenerate(&self, tol: &Tolerance) -> bool {
        let len = self.length();
        !len.is_finite() || tol.near_zero(len)
    }
}

impl<P: Coord> ParametricCurve for Line<P> {
    type Point = P;
    type Vector = P;

    fn subs(&self, t: f64) -> P {
        self.start + self.direction() * t
    }

    fn der(&self, _t: f64) -> P {
        self.direction()
    }

    fn der2(&self, _t: f64) -> P {
        P::ZERO
    }

    fn parameter_range(&self) -> (f64, f64) {
        (0.0, 1.0)
    }
}

impl<P: Coord> Invertible for Line<P> {
    fn invert(&mut self) {
        std::mem::swap(&mut self.start, &mut self.end);
    }
}

impl Transformed<DAffine3> for Line3 {
    fn transform_by(&mut self, trans: DAffine3) {
        self.start = trans.transform_point3(self.start);
        self.end = trans.transform_point3(self.end);
    }
}

impl Transformed<DAffine2> for Line2 {
    fn transform_by(&mut self, trans: DAffine2) {
        self.start = trans.transform_point2(self.start);
        self.end = trans.transform_point2(self.end);
    }
}

impl<P: Coord> SearchNearestParameter for Line<P> {
    type Point = P;
    type Parameter = f64;

    /// Closed form: the orthogonal projection onto the line, **clamped to
    /// `[0, 1]`**.
    ///
    /// Clamping is the load-bearing decision. `Line` is a *bounded* segment, and
    /// every caller of this trait — picking (`2.0`), snapping (`3.0`), topology
    /// validation (`0.4`) — asks "how far is this point from this piece of
    /// geometry". An unclamped parameter answers about the infinite carrier line
    /// and reports a nearest point that is not on the segment, so a vertex a
    /// metre past the end of an edge would validate as lying on it. Note this
    /// differs from truck, which searches the underlying unbounded geometry.
    ///
    /// `hint` and `trials` are unused: there is nothing to iterate. They stay in
    /// the signature because the trait serves NURBS later, where they matter.
    fn search_nearest_parameter(
        &self,
        point: P,
        _hint: Option<f64>,
        tol: &Tolerance,
        _trials: usize,
    ) -> Option<f64> {
        let dir = self.direction();
        let len_sq = dir.dot(dir);
        // A degenerate segment has no parameterisation to invert: every t maps
        // to the same point, so the nearest *parameter* is undetermined even
        // though the nearest point is obvious. Fail closed rather than pick one.
        if self.is_degenerate(tol) || !point.is_finite() || !len_sq.is_finite() {
            return None;
        }
        let t = (point - self.start).dot(dir) / len_sq;
        t.is_finite().then(|| t.clamp(0.0, 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Distance assertions use a margin, never the exact tolerance boundary:
    /// `length()` is `sqrt(dot)` and `sqrt` of a non-power-of-two rounds *over*
    /// the tolerance. See the `0.1` session-log entry in `PLAN.md`.
    const EPS: f64 = 1e-12;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    fn seg() -> Line3 {
        Line3::new(DVec3::new(1.0, 2.0, 3.0), DVec3::new(4.0, 6.0, 3.0))
    }

    #[test]
    fn endpoints_are_reproduced_exactly_not_approximately() {
        // The whole reason for a normalised parameter: no division, so the
        // endpoints come back bit-exact and `front`/`back` cannot drift.
        let l = seg();
        assert_eq!(l.subs(0.0), l.start);
        assert_eq!(l.subs(1.0), l.end);
        assert_eq!(l.front(), l.start);
        assert_eq!(l.back(), l.end);
        assert_eq!(l.parameter_range(), (0.0, 1.0));
    }

    #[test]
    fn the_midpoint_is_the_average_of_the_endpoints() {
        let l = seg();
        assert!(tol().same_point(l.subs(0.5), (l.start + l.end) * 0.5));
    }

    /// A straight line has zero curvature everywhere. `der` constant and `der2`
    /// zero is the analytic statement of that, and `0.5b` refines tessellation
    /// on exactly these quantities.
    #[test]
    fn a_straight_line_has_constant_first_and_vanishing_second_derivative() {
        let l = seg();
        for t in [0.0, 0.25, 0.5, 1.0, 7.0, -3.0] {
            assert_eq!(l.der(t), l.direction());
            assert_eq!(l.der2(t), DVec3::ZERO);
        }
        // Magnitude of the derivative is the length, a direct consequence of
        // parameterising on [0, 1] rather than by arc length.
        assert!((l.der(0.0).length() - l.length()).abs() < EPS);
        assert!((l.length() - 5.0).abs() < EPS);
    }

    #[test]
    fn subs_is_affine_in_the_parameter() {
        let l = seg();
        // p(t) - p(0) must be exactly t * (p(1) - p(0)) for the parameterisation
        // to be a straight line at all.
        for t in [-2.0, 0.0, 0.3, 1.0, 4.0] {
            let expected = l.start + l.direction() * t;
            assert!(tol().same_point(l.subs(t), expected));
        }
    }

    #[test]
    fn inverting_reverses_traversal_and_preserves_the_point_set() {
        let l = seg();
        let r = l.inverse();
        assert_eq!(r.front(), l.back());
        assert_eq!(r.back(), l.front());
        for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
            assert!(tol().same_point(r.subs(t), l.subs(1.0 - t)));
        }
        // Direction flips, length does not.
        assert_eq!(r.direction(), l.direction() * -1.0);
        assert!((r.length() - l.length()).abs() < EPS);
        assert_eq!(r.inverse(), l, "inversion is an involution");
    }

    #[test]
    fn degeneracy_is_reported_against_the_supplied_tolerance() {
        let t = tol();
        let p = DVec3::new(1.0, 1.0, 1.0);
        assert!(Line3::new(p, p).is_degenerate(&t));
        // Just inside the linear tolerance: still a point as far as the kernel
        // is concerned.
        assert!(Line3::new(p, p + DVec3::X * (t.linear() * 0.5)).is_degenerate(&t));
        assert!(!Line3::new(p, p + DVec3::X * (t.linear() * 10.0)).is_degenerate(&t));
        // A NaN endpoint must not read as healthy just because `near_zero(NaN)`
        // is false.
        assert!(Line3::new(p, DVec3::new(f64::NAN, 0.0, 0.0)).is_degenerate(&t));
        assert!(Line3::new(p, DVec3::new(f64::INFINITY, 0.0, 0.0)).is_degenerate(&t));
    }

    // -- nearest parameter -------------------------------------------------

    #[test]
    fn nearest_parameter_round_trips_a_point_taken_from_the_curve() {
        let l = seg();
        let t = tol();
        for expected in [0.0, 0.1, 0.5, 0.9, 1.0] {
            let found = l
                .search_nearest_parameter(l.subs(expected), None, &t, 8)
                .expect("a point on the segment has a nearest parameter");
            assert!((found - expected).abs() < EPS, "{found} != {expected}");
        }
    }

    /// The projection must be orthogonal: this is what makes the result the
    /// *nearest* point rather than merely a point.
    #[test]
    fn the_residual_is_perpendicular_to_the_segment_for_an_interior_foot() {
        let l = seg();
        let t = tol();
        let off = l.subs(0.4) + DVec3::Z * 2.5;
        let found = l
            .search_nearest_parameter(off, None, &t, 8)
            .expect("interior projection");
        assert!((found - 0.4).abs() < EPS);
        let residual = off - l.subs(found);
        assert!(residual.dot(l.direction()).abs() < EPS);
    }

    /// The clamping decision, pinned. An unclamped implementation returns 2.0
    /// and -1.0 here, and would report points a metre off the end of an edge as
    /// lying on it.
    #[test]
    fn the_parameter_is_clamped_to_the_bounded_segment() {
        let l = seg();
        let t = tol();
        let past_end = l.subs(2.0);
        let before_start = l.subs(-1.0);
        assert_eq!(
            l.search_nearest_parameter(past_end, None, &t, 8),
            Some(1.0),
            "a bounded segment's nearest point cannot lie past its end"
        );
        assert_eq!(
            l.search_nearest_parameter(before_start, None, &t, 8),
            Some(0.0)
        );
    }

    #[test]
    fn a_clamped_result_really_is_the_nearest_point_on_the_segment() {
        let l = seg();
        let t = tol();
        let query = l.subs(3.0) + DVec3::Z;
        let found = l
            .search_nearest_parameter(query, None, &t, 8)
            .expect("clamped");
        let best = l.subs(found).distance(query);
        // Sample the whole segment: nothing may beat the returned parameter.
        for i in 0..=100 {
            let candidate = l.subs(i as f64 / 100.0).distance(query);
            assert!(best <= candidate + EPS, "{best} > {candidate} at {i}");
        }
    }

    #[test]
    fn a_degenerate_segment_has_no_nearest_parameter() {
        let t = tol();
        let p = DVec3::splat(2.0);
        let point = Line3::new(p, p);
        assert!(point
            .search_nearest_parameter(DVec3::ZERO, None, &t, 8)
            .is_none());
    }

    #[test]
    fn non_finite_input_fails_closed() {
        let l = seg();
        let t = tol();
        for bad in [
            DVec3::new(f64::NAN, 0.0, 0.0),
            DVec3::new(f64::INFINITY, 0.0, 0.0),
        ] {
            assert!(l.search_nearest_parameter(bad, None, &t, 8).is_none());
        }
        // A line with a non-finite endpoint is degenerate, so it also refuses.
        let broken = Line3::new(DVec3::ZERO, DVec3::new(f64::INFINITY, 0.0, 0.0));
        assert!(broken
            .search_nearest_parameter(DVec3::ZERO, None, &t, 8)
            .is_none());
    }

    #[test]
    fn hint_and_trials_cannot_change_a_closed_form_answer() {
        let l = seg();
        let t = tol();
        let q = l.subs(0.3) + DVec3::Z;
        let baseline = l.search_nearest_parameter(q, None, &t, 8);
        for hint in [None, Some(0.0), Some(1.0), Some(-50.0), Some(f64::NAN)] {
            for trials in [0, 1, 1000] {
                assert_eq!(l.search_nearest_parameter(q, hint, &t, trials), baseline);
            }
        }
    }

    // -- transforms --------------------------------------------------------

    /// Equivariance: projecting then transforming must equal transforming then
    /// projecting. It catches a `transform_vector` / `transform_point` mix-up,
    /// which a length-only test does not.
    #[test]
    fn a_rigid_transform_commutes_with_projection_and_preserves_length() {
        let l = seg();
        let t = tol();
        let trans = DAffine3::from_rotation_translation(
            glam::DQuat::from_axis_angle(DVec3::new(1.0, 2.0, 3.0).normalize(), 0.7),
            DVec3::new(-5.0, 11.0, 2.0),
        );
        let moved = l.transformed(trans);
        assert!((moved.length() - l.length()).abs() < EPS);
        let q = l.subs(0.35) + DVec3::Y * 3.0;
        let a = l.search_nearest_parameter(q, None, &t, 8).unwrap();
        let b = moved
            .search_nearest_parameter(trans.transform_point3(q), None, &t, 8)
            .unwrap();
        assert!((a - b).abs() < EPS);
        // Points map through: subs then transform == transform then subs.
        for s in [0.0, 0.5, 1.0] {
            assert!(t.same_point(moved.subs(s), trans.transform_point3(l.subs(s))));
        }
    }

    #[test]
    fn a_uniform_scale_scales_the_length_by_the_same_factor() {
        let l = seg();
        let scaled = l.transformed(DAffine3::from_scale(DVec3::splat(3.0)));
        assert!((scaled.length() - l.length() * 3.0).abs() < EPS);
    }

    // -- the 2D (pcurve) instantiation -------------------------------------

    /// `Line2` is the reason the type is generic at all: an `Edge`'s pcurve lives
    /// in a surface's 2D parameter space (`geotrait.rs` header). If this stops
    /// compiling, pcurves have become inexpressible.
    #[test]
    fn the_two_dimensional_instantiation_behaves_identically() {
        let l = Line2::new(DVec2::new(0.0, 0.0), DVec2::new(3.0, 4.0));
        let t = tol();
        assert_eq!(l.subs(0.0), l.start);
        assert_eq!(l.subs(1.0), l.end);
        assert!((l.length() - 5.0).abs() < EPS);
        assert_eq!(l.der2(0.5), DVec2::ZERO);
        assert_eq!(l.inverse().start, l.end);
        let found = l
            .search_nearest_parameter(DVec2::new(3.0, 4.0) * 0.25, None, &t, 8)
            .expect("2D projection");
        assert!((found - 0.25).abs() < EPS);
        // And clamping holds in 2D too.
        assert_eq!(
            l.search_nearest_parameter(DVec2::new(30.0, 40.0), None, &t, 8),
            Some(1.0)
        );
    }

    #[test]
    fn a_two_dimensional_transform_maps_parameter_space_points() {
        let l = Line2::new(DVec2::ZERO, DVec2::new(2.0, 0.0));
        let trans =
            DAffine2::from_angle_translation(std::f64::consts::FRAC_PI_2, DVec2::new(1.0, 1.0));
        let moved = l.transformed(trans);
        assert!((moved.length() - l.length()).abs() < EPS);
        assert!(Tolerance::default().near_eq((moved.end - DVec2::new(1.0, 3.0)).length(), 0.0));
    }
}
