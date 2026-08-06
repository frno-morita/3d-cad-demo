//! Unbounded parametric plane — the only surface Phase 0 needs. Task `0.2`.

use glam::{DAffine3, DVec3};

use crate::kernel::geotrait::{Invertible, ParametricSurface, SearchNearestParameter, Transformed};
use crate::kernel::tol::{unit, Tolerance};

/// A plane parameterised as `origin + u * u_axis + v * v_axis`.
///
/// **Unbounded**, so `parameter_range` is infinite in both directions. That is
/// deliberate and it is how B-rep works: a `Face` is this surface *trimmed by its
/// loops* (`0.4`), and the trimming lives in topology, not here. A surface that
/// carried its own bounds would duplicate — and eventually contradict — the
/// loops.
///
/// The axes are **not required to be orthonormal**: any two independent
/// directions are accepted and the parameterisation may be skew or scaled.
/// A `Face` on a wall wants its own `u`/`v` in the wall's local terms, and
/// forcing orthonormality would push that mapping into every caller. Everything
/// below solves the general case exactly, including
/// [`Plane::search_nearest_parameter`], which inverts the 2x2 Gram matrix rather
/// than assuming an orthonormal frame.
///
/// There is deliberately **no constructor from a normal alone**. Choosing a
/// reference `u` from a normal is the arbitrary-axis algorithm, which
/// `crate::cplane` owns (task `5.0`); a second copy here would be a second
/// definition of "which way is up on a horizontal plane", and the two would
/// disagree the first time either was touched. Build a [`CPlane`] and take its
/// axes.
///
/// [`CPlane`]: crate::cplane
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    origin: DVec3,
    u_axis: DVec3,
    v_axis: DVec3,
}

/// True when `v` has a direction the kernel can work with. A spelling of
/// [`unit`], not a second definition of it: `0.1a` made that rule one function
/// and this is a third caller, not a fourth copy.
///
/// The rule is that `length()` squares its components before taking a root, so
/// the usable band is roughly `[1e-154, 1e154]`; outside it the square
/// underflows to `0` or overflows to `inf` and the vector has no direction,
/// however finite its components look.
///
/// Asking it here is necessary because *`Tolerance::parallel`'s* version of the
/// same check is silent: `parallel` answers `false` — "not parallel" — for a
/// directionless vector, so a caller that asks only `parallel` reads an unusable
/// axis as a perfectly good one. That is the exact shape of the `0.2a` defect.
fn has_direction(v: DVec3) -> bool {
    unit(v).is_some()
}

impl Plane {
    /// Plane through `origin` spanned by `u_axis` and `v_axis`.
    ///
    /// `None` unless the origin is finite and the axes span a plane — that is,
    /// unless [`Plane::is_degenerate`] would answer `false` for the result. The
    /// two used to be written separately and disagreed: axes of `1e200` are
    /// finite *per component*, so `length()` overflowed to `inf`, `inf <= 0.0`
    /// was false, and construction succeeded on a plane whose `normal` is
    /// `(0, 0, NaN)` (`0.2a`). Deriving one from the other is what keeps them
    /// from drifting apart again.
    ///
    /// The direction checks are not subsumed by the parallel check: `parallel`
    /// answers *false* for a zero vector, since a zero vector has no direction
    /// (see `tol.rs`), so a zero axis would otherwise pass as "not parallel".
    ///
    /// **Guarantee**, on which [`Plane::normal`] and
    /// [`Plane::search_nearest_parameter`] both rely: if this returns `Some`,
    /// `normal` is finite and unit length.
    pub fn new(origin: DVec3, u_axis: DVec3, v_axis: DVec3, tol: &Tolerance) -> Option<Self> {
        if !origin.is_finite() {
            return None;
        }
        let candidate = Self {
            origin,
            u_axis,
            v_axis,
        };
        (!candidate.is_degenerate(tol)).then_some(candidate)
    }

    /// Plane through three points: `a` is the origin, `u_axis = b - a`,
    /// `v_axis = c - a`.
    ///
    /// The normal therefore follows the winding `a -> b -> c` by the right-hand
    /// rule, which is the convention the rest of the kernel uses for a loop's
    /// outward face normal. `None` if the points are collinear or coincident.
    pub fn from_three_points(a: DVec3, b: DVec3, c: DVec3, tol: &Tolerance) -> Option<Self> {
        Self::new(a, b - a, c - a, tol)
    }

    /// Point at `(u, v) = (0, 0)`.
    pub const fn origin(&self) -> DVec3 {
        self.origin
    }

    /// Direction of increasing `u`. Not necessarily unit length.
    pub const fn u_axis(&self) -> DVec3 {
        self.u_axis
    }

    /// Direction of increasing `v`. Not necessarily unit length, and not
    /// necessarily perpendicular to `u_axis`.
    pub const fn v_axis(&self) -> DVec3 {
        self.v_axis
    }

    /// Signed distance from `p` to the plane, positive on the [`Plane::normal`]
    /// side.
    ///
    /// This is the primitive `0.4`'s "loops lie on their surface within
    /// tolerance" check wants: it answers the question directly, without the
    /// projection round trip through [`Plane::search_nearest_parameter`].
    pub fn signed_distance(&self, p: DVec3) -> f64 {
        (p - self.origin).dot(self.normal(0.0, 0.0))
    }

    /// True when `p` lies on the plane within `linear` tolerance.
    ///
    /// Compared against `linear`, not `join`: this is a computational question
    /// about geometry, not a decision about whether two vertices are one vertex.
    pub fn contains_point(&self, p: DVec3, tol: &Tolerance) -> bool {
        tol.near_zero(self.signed_distance(p))
    }

    /// True when the axes no longer span a plane: either axis has no usable
    /// direction, their cross product has none, or they are parallel.
    ///
    /// [`Plane::new`] rejects exactly this, so a plane that exists is never
    /// degenerate — reachable only through [`Transformed`], which has no failure
    /// channel.
    ///
    /// **Scale-free, and it must stay that way.** Multiplying *both* axes by any
    /// positive factor cannot change the answer, because "do these span a plane"
    /// is a question about directions, not sizes — an unbounded surface has no
    /// size to ask about; a `Face`'s extent lives in its loops (`0.4`). The
    /// previous form compared `|u x v|` — an **area**, m² — against `linear`,
    /// which is a length, 1e-7 m. That put the threshold at axes of about
    /// 3.2e-4 m, so `validate_solid` reported the plane of a legal 0.3 mm face
    /// as a defect (`IDEA-41`), and no value of `linear` fixes it: a dimensional
    /// error changes meaning with the model's unit scale rather than being
    /// merely too tight. `tol.parallel` is the same test done dimensionlessly —
    /// a sine against an angle.
    ///
    /// Two orderings matter:
    ///
    /// - The direction tests come **first**. `tol.parallel` fails closed on a
    ///   directionless vector by answering `false`, so delegating to it alone
    ///   would report axes of 1e200 as spanning a plane — trading one fail-open
    ///   for another.
    /// - The **cross product** needs its own test, and `is_finite` on it is not
    ///   enough. Axes of 1e154 have finite length *and* a cross product with
    ///   finite components (`(0, 0, 1e308)`), yet that vector's own `length()`
    ///   overflows, so `normalize` divides by `inf` and `normal` returns
    ///   `(0, 0, 0)` — finite, and not unit length. Axes of 1e-100 underflow the
    ///   other way to a `NaN` normal. Both are ~100 orders outside the ±1e4 m
    ///   model domain (`tol.rs` header) and both now fail closed.
    pub fn is_degenerate(&self, tol: &Tolerance) -> bool {
        !has_direction(self.u_axis)
            || !has_direction(self.v_axis)
            || !has_direction(self.u_axis.cross(self.v_axis))
            || tol.parallel(self.u_axis, self.v_axis)
    }
}

impl ParametricSurface for Plane {
    type Point = DVec3;
    type Vector = DVec3;

    fn subs(&self, u: f64, v: f64) -> DVec3 {
        self.origin + self.u_axis * u + self.v_axis * v
    }

    fn uder(&self, _u: f64, _v: f64) -> DVec3 {
        self.u_axis
    }

    fn vder(&self, _u: f64, _v: f64) -> DVec3 {
        self.v_axis
    }

    fn uuder(&self, _u: f64, _v: f64) -> DVec3 {
        DVec3::ZERO
    }

    fn uvder(&self, _u: f64, _v: f64) -> DVec3 {
        DVec3::ZERO
    }

    fn vvder(&self, _u: f64, _v: f64) -> DVec3 {
        DVec3::ZERO
    }

    /// Constant unit normal, `normalize(u_axis x v_axis)`.
    ///
    /// A plane has no parametric degeneracy, so the cross-product route the trait
    /// warns about is exact for any plane [`Plane::new`] accepted — that
    /// constructor's guarantee is precisely that this is finite and unit length,
    /// and it is enforced by rejecting the axis magnitudes at which the cross
    /// product over- or underflows rather than by testing anything here.
    /// Normalising is required by the trait contract and matters in practice:
    /// the axes carry arbitrary lengths.
    ///
    /// A plane collapsed by a singular [`Transformed`] has no normal, and this
    /// returns a non-finite or zero vector for one. The trait has no failure
    /// channel, so a caller holding a transformed plane checks
    /// [`Plane::is_degenerate`] — which is exactly what `validate.rs` and
    /// `tess.rs` do before touching a face's frame.
    fn normal(&self, _u: f64, _v: f64) -> DVec3 {
        self.u_axis.cross(self.v_axis).normalize()
    }

    /// Infinite in both parameters — see the type-level note on trimming.
    fn parameter_range(&self) -> ((f64, f64), (f64, f64)) {
        (
            (f64::NEG_INFINITY, f64::INFINITY),
            (f64::NEG_INFINITY, f64::INFINITY),
        )
    }
}

impl Invertible for Plane {
    /// **Swaps the axes**, which reverses the normal.
    ///
    /// The alternative — negating one axis — also flips the normal, but it
    /// mirrors the parameterisation, so a pcurve in `(u, v)` would need its `v`
    /// negated *and* would trace a mirrored path relative to the surface's own
    /// features. Swapping is truck's convention and maps `(u, v) -> (v, u)`, an
    /// involution: `subs_inverted(u, v) == subs(v, u)` exactly, so an existing
    /// pcurve is corrected by swapping its components with no arithmetic at all.
    fn invert(&mut self) {
        std::mem::swap(&mut self.u_axis, &mut self.v_axis);
    }
}

impl Transformed<DAffine3> for Plane {
    /// Exact for any **invertible** affine: unlike a circle, a plane maps to a
    /// plane under shear and non-uniform scale, so an infallible impl is honest
    /// here where [`Arc::try_transform`](super::Arc::try_transform) had to be
    /// fallible.
    ///
    /// A *singular* transform collapses the plane to a line or a point, which
    /// [`Plane::is_degenerate`] reports. It is not rejected here because the
    /// trait has no failure channel, and a caller applying a singular transform
    /// has a bug upstream of this type.
    ///
    /// Note the axes are transformed as **vectors**, not points: they are
    /// directions, so translation must not apply to them.
    fn transform_by(&mut self, trans: DAffine3) {
        self.origin = trans.transform_point3(self.origin);
        self.u_axis = trans.transform_vector3(self.u_axis);
        self.v_axis = trans.transform_vector3(self.v_axis);
    }
}

impl SearchNearestParameter for Plane {
    type Point = DVec3;
    type Parameter = (f64, f64);

    /// Closed form. The foot of the perpendicular, in the plane's own — possibly
    /// skew, possibly scaled — parameterisation.
    ///
    /// Not `((p - o).dot(u), (p - o).dot(v))`: that is only correct for an
    /// orthonormal frame. The general answer solves the 2x2 **Gram system**
    ///
    /// ```text
    /// [ u.u  u.v ] [ a ]   [ w.u ]
    /// [ u.v  v.v ] [ b ] = [ w.v ]      w = p - origin
    /// ```
    ///
    /// whose determinant is positive exactly when the axes are independent *and
    /// their squares are representable* — the condition [`Plane::new`] enforces.
    /// The finiteness guard below is not redundant with that: a plane pushed
    /// outside the representable band by a [`Transformed`] reaches here with
    /// `uu = inf` and a determinant of `inf - inf = NaN`, and `NaN <= 0.0` is
    /// false. No clamping, because the surface is unbounded: trimming is the
    /// `Face`'s business (`0.4`), and clamping to an infinite range is a no-op
    /// anyway.
    ///
    /// `None` for non-finite input or a degenerate plane. `hint` and `trials` are
    /// unused: there is nothing to iterate.
    fn search_nearest_parameter(
        &self,
        point: DVec3,
        _hint: Option<(f64, f64)>,
        _tol: &Tolerance,
        _trials: usize,
    ) -> Option<(f64, f64)> {
        if !point.is_finite() {
            return None;
        }
        let w = point - self.origin;
        let (uu, vv, uv) = (
            self.u_axis.dot(self.u_axis),
            self.v_axis.dot(self.v_axis),
            self.u_axis.dot(self.v_axis),
        );
        let det = uu * vv - uv * uv;
        if !det.is_finite() || det <= 0.0 {
            return None;
        }
        let (wu, wv) = (w.dot(self.u_axis), w.dot(self.v_axis));
        let u = (wu * vv - wv * uv) / det;
        let v = (wv * uu - wu * uv) / det;
        (u.is_finite() && v.is_finite()).then_some((u, v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Margin rather than an exact tolerance boundary; see the `0.1` session-log
    /// note in `PLAN.md` on `sqrt` rounding.
    const EPS: f64 = 1e-12;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    /// Axis-aligned, orthonormal: the easy case.
    fn xy() -> Plane {
        Plane::new(DVec3::new(0.0, 0.0, 2.0), DVec3::X, DVec3::Y, &tol()).expect("valid")
    }

    /// Skew *and* unequally scaled *and* tilted — the case an
    /// orthonormal-assuming implementation gets wrong.
    fn skew() -> Plane {
        Plane::new(
            DVec3::new(1.0, -2.0, 0.5),
            DVec3::new(2.0, 0.0, 1.0),
            DVec3::new(0.5, 3.0, -1.0),
            &tol(),
        )
        .expect("skew axes are legal")
    }

    fn samples() -> impl Iterator<Item = (f64, f64)> {
        [
            (0.0, 0.0),
            (1.0, 0.0),
            (0.0, 1.0),
            (2.5, -3.5),
            (-7.0, 0.25),
        ]
        .into_iter()
    }

    // -- construction ------------------------------------------------------

    #[test]
    fn the_constructor_rejects_axes_that_do_not_span_a_plane() {
        let t = tol();
        let o = DVec3::new(1.0, 1.0, 1.0);
        assert!(Plane::new(o, DVec3::X, DVec3::X, &t).is_none());
        assert!(
            Plane::new(o, DVec3::X, DVec3::X * -4.0, &t).is_none(),
            "antiparallel"
        );
        // Zero-length axes: `parallel` reports false for them, so this is the
        // trap the explicit length check exists for.
        assert!(Plane::new(o, DVec3::ZERO, DVec3::Y, &t).is_none());
        assert!(Plane::new(o, DVec3::X, DVec3::ZERO, &t).is_none());
        assert!(Plane::new(o, DVec3::ZERO, DVec3::ZERO, &t).is_none());
        // Inside the angular tolerance of parallel: rejected, since the normal
        // is ill-conditioned rather than merely small.
        assert!(Plane::new(o, DVec3::X, DVec3::new(1.0, 1e-11, 0.0), &t).is_none());
        // Non-finite input.
        assert!(Plane::new(DVec3::new(f64::NAN, 0.0, 0.0), DVec3::X, DVec3::Y, &t).is_none());
        assert!(Plane::new(o, DVec3::new(f64::INFINITY, 0.0, 0.0), DVec3::Y, &t).is_none());
        // Magnitudes outside the band `length()` can square. Every component is
        // finite, so the per-component `is_finite` test passes; `length()`
        // overflows to `inf`, and `inf <= 0.0` is false, so the old zero-length
        // guard let these through and `normal` came back `(0, 0, NaN)`. Mirrors
        // the "overflowing magnitude" case in `cplane.rs`'s constructor test by
        // value: two constructors may not disagree on one input.
        assert!(Plane::new(o, DVec3::X * 1e200, DVec3::Y * 1e200, &t).is_none());
        assert!(
            Plane::new(o, DVec3::X * 1e-200, DVec3::Y * 1e-200, &t).is_none(),
            "the underflow end of the same band"
        );
        assert!(
            Plane::new(o, DVec3::X * 1e200, DVec3::Y * 1e-200, &t).is_none(),
            "one of each: their cross product is a perfectly usable (0, 0, 1)"
        );
        // Both axes usable and independent, but their cross product is not:
        // `(0, 0, 1e308)` has finite components and an infinite length, so
        // `is_finite` on the cross cannot see this and `normalize` returns zero.
        assert!(Plane::new(o, DVec3::X * 1e154, DVec3::Y * 1e154, &t).is_none());
        assert!(
            Plane::new(o, DVec3::X * 1e-100, DVec3::Y * 1e-100, &t).is_none(),
            "the same trap underflowing: the cross is zero and `normalize` is NaN"
        );
    }

    /// The constructor's guarantee, stated as the invariant rather than as a
    /// list of rejections: **`Plane::new(..).is_some()` implies `normal` is
    /// finite and unit length** — and it accepts exactly the axis pairs
    /// [`Plane::is_degenerate`] does not reject, because one is written in terms
    /// of the other. They were separate rules and disagreed (`0.2a`).
    ///
    /// The extreme magnitudes are ~150 orders outside the ±1e4 m model domain
    /// (`tol.rs` header) and are unreachable from a document. They are pinned by
    /// value because they are where the two predicates parted company.
    #[test]
    fn a_constructible_plane_always_has_a_finite_unit_normal() {
        let t = tol();
        let o = DVec3::new(1.0, -2.0, 0.5);
        let cases = [
            (DVec3::X, DVec3::Y),
            (DVec3::new(2.0, 0.0, 1.0), DVec3::new(0.5, 3.0, -1.0)),
            (DVec3::X * 3e-4, DVec3::Y * 3e-4),
            (DVec3::X * 1e4, DVec3::Y * 1e-4),
            (DVec3::X, DVec3::new(1.0, 1e-8, 0.0)),
            (DVec3::X * 1e200, DVec3::Y * 1e200),
            (DVec3::X * 1e-200, DVec3::Y * 1e-200),
            (DVec3::X * 1e200, DVec3::Y * 1e-200),
            (DVec3::X * 1e154, DVec3::Y * 1e154),
            (DVec3::X * 1e-100, DVec3::Y * 1e-100),
            (DVec3::ZERO, DVec3::Y),
            (DVec3::X, DVec3::X * -4.0),
            (DVec3::new(f64::NAN, 0.0, 0.0), DVec3::Y),
            (DVec3::new(f64::INFINITY, 0.0, 0.0), DVec3::Y),
        ];
        for (u, v) in cases {
            let unchecked = Plane {
                origin: o,
                u_axis: u,
                v_axis: v,
            };
            let built = Plane::new(o, u, v, &t);
            assert_eq!(
                built.is_some(),
                !unchecked.is_degenerate(&t),
                "the constructor and is_degenerate disagree on ({u}, {v})"
            );
            let Some(p) = built else { continue };
            let n = p.normal(0.0, 0.0);
            assert!(n.is_finite(), "({u}, {v}) yields a non-finite normal");
            assert!(
                (n.length() - 1.0).abs() < EPS,
                "({u}, {v}) yields a normal of length {}",
                n.length()
            );
        }
    }

    #[test]
    fn three_points_define_a_plane_containing_all_three_wound_right_handed() {
        let t = tol();
        let (a, b, c) = (
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(0.0, 2.0, 0.0),
            DVec3::new(0.0, 0.0, 3.0),
        );
        let p = Plane::from_three_points(a, b, c, &t).expect("non-collinear");
        for q in [a, b, c] {
            assert!(p.contains_point(q, &t), "{q} must lie on its own plane");
        }
        // Right-hand rule on the winding a -> b -> c.
        assert!(t.same_dir(p.normal(0.0, 0.0), (b - a).cross(c - a)));
        // And reversing the winding reverses the normal, which is what a face
        // sense flip depends on.
        let flipped = Plane::from_three_points(a, c, b, &t).expect("valid");
        assert!(t.same_dir(flipped.normal(0.0, 0.0), -p.normal(0.0, 0.0)));
    }

    #[test]
    fn collinear_points_do_not_define_a_plane() {
        let t = tol();
        let a = DVec3::new(2.0, 2.0, 2.0);
        assert!(Plane::from_three_points(a, a + DVec3::X, a + DVec3::X * 3.0, &t).is_none());
        assert!(Plane::from_three_points(a, a, a + DVec3::Y, &t).is_none());
        assert!(Plane::from_three_points(a, a, a, &t).is_none());
    }

    /// `from_three_points` needs no guard of its own — it delegates — but it is
    /// the *reachable* form of the overflow, since three points 1e200 apart are
    /// three individually finite points.
    #[test]
    fn three_points_too_far_apart_to_measure_do_not_define_a_plane() {
        let t = tol();
        let a = DVec3::ZERO;
        assert!(Plane::from_three_points(a, DVec3::X * 1e200, DVec3::Y * 1e200, &t).is_none());
        assert!(Plane::from_three_points(a, DVec3::X * 1e154, DVec3::Y * 1e154, &t).is_none());
        // The far end of the *model* domain, by contrast, must build: ±1e4 m is
        // the bound D8 works to, and rejecting it would be a real regression.
        assert!(Plane::from_three_points(a, DVec3::X * 1e4, DVec3::Y * 1e4, &t).is_some());
    }

    // -- degeneracy --------------------------------------------------------

    /// The plane of a 0.3 mm face is a plane. This failed before `0.2a`:
    /// `is_degenerate` compared `|u x v|` — an **area**, m² — against `linear`,
    /// 1e-7 m, which put the threshold at axes of about 3.2e-4 m, so
    /// `validate_solid` reported a legal small face as defective and named its
    /// surface rather than its size.
    #[test]
    fn a_face_far_smaller_than_the_linear_tolerance_still_spans_a_plane() {
        let t = tol();
        for side in [3e-4, 1e-6, 1e-9] {
            let p = Plane::new(DVec3::ZERO, DVec3::X * side, DVec3::Y * side, &t)
                .unwrap_or_else(|| panic!("a {side} m square face is legal geometry"));
            assert!(!p.is_degenerate(&t));
            assert!(t.same_dir(p.normal(0.0, 0.0), DVec3::Z));
        }
    }

    /// The property that stops the area-versus-length error coming back:
    /// scaling both axes together may not change whether they span a plane,
    /// because that is a question about directions and an unbounded surface has
    /// no size to ask about. The old form failed this on the first pair below —
    /// the 1 m square was fine and the same square at 1e-4 m was degenerate.
    #[test]
    fn degeneracy_is_invariant_under_uniform_scaling_of_both_axes() {
        let t = tol();
        let pairs = [
            (DVec3::X, DVec3::Y),
            (DVec3::new(2.0, 0.0, 1.0), DVec3::new(0.5, 3.0, -1.0)),
            // Perpendicular but 1 : 1e-7 thin. Spans a plane exactly — the
            // normal is exactly Z — and how thin a *face* may be is a question
            // for its loops, not for its surface.
            (DVec3::X, DVec3::Y * 1e-7),
            // Inside the angular tolerance: these genuinely do not span one.
            (DVec3::X, DVec3::new(1.0, 1e-10, 0.0)),
            (DVec3::X, DVec3::ZERO),
        ];
        for (u, v) in pairs {
            let verdict = |u, v| {
                Plane {
                    origin: DVec3::ZERO,
                    u_axis: u,
                    v_axis: v,
                }
                .is_degenerate(&t)
            };
            let base = verdict(u, v);
            for scale in [1e-9, 1e-4, 1e-2, 1.0, 1e2, 1e4, 1e9] {
                assert_eq!(
                    verdict(u * scale, v * scale),
                    base,
                    "({u}, {v}) changes verdict at scale {scale}"
                );
            }
        }
    }

    /// What "does not span a plane" means now that the test is dimensionless:
    /// the **angle** between the axes, never the area they enclose. Both pairs
    /// below enclose 1e-7 m² — as does a 3.2e-4 m square — and the old form
    /// therefore had to give all three the same answer. It gave "degenerate",
    /// which is right for none of them.
    #[test]
    fn degeneracy_is_an_angle_question_not_an_area_one() {
        let t = tol();
        let unchecked = |u, v| Plane {
            origin: DVec3::ZERO,
            u_axis: u,
            v_axis: v,
        };

        let thin = Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y * 1e-7, &t)
            .expect("perpendicular axes span a plane at any thickness");
        assert!(!thin.is_degenerate(&t));
        assert!(t.same_dir(thin.normal(0.0, 0.0), DVec3::Z));

        // The same enclosed area with the axes 1e-7 rad apart. Ill-conditioned,
        // but 1e-7 rad is a hundred times the 1e-9 rad tolerance, so these axes
        // do span a plane and both `new` and `is_degenerate` must say so.
        let sliver = DVec3::new(1.0, 1e-7, 0.0);
        assert!(!unchecked(DVec3::X, sliver).is_degenerate(&t));
        assert!(Plane::new(DVec3::ZERO, DVec3::X, sliver, &t).is_some());

        // Inside the angular tolerance, it is degenerate — at every magnitude,
        // which is the part the area form could not manage.
        let collapsed = DVec3::new(1.0, 1e-10, 0.0);
        assert!(unchecked(DVec3::X, collapsed).is_degenerate(&t));
        assert!(unchecked(DVec3::X * 1e6, collapsed * 1e6).is_degenerate(&t));
        assert!(Plane::new(DVec3::ZERO, DVec3::X, collapsed, &t).is_none());
    }

    // -- the parameterisation ----------------------------------------------

    #[test]
    fn subs_is_affine_in_both_parameters() {
        let t = tol();
        for p in [xy(), skew()] {
            assert_eq!(p.subs(0.0, 0.0), p.origin());
            for (u, v) in samples() {
                let expected = p.origin() + p.u_axis() * u + p.v_axis() * v;
                assert!(t.same_point(p.subs(u, v), expected));
                // Every point of the surface is on the surface.
                assert!(p.contains_point(p.subs(u, v), &t));
            }
        }
    }

    #[test]
    fn first_derivatives_are_the_axes_and_all_second_derivatives_vanish() {
        for p in [xy(), skew()] {
            for (u, v) in samples() {
                assert_eq!(p.uder(u, v), p.u_axis());
                assert_eq!(p.vder(u, v), p.v_axis());
                assert_eq!(p.uuder(u, v), DVec3::ZERO);
                assert_eq!(p.uvder(u, v), DVec3::ZERO);
                assert_eq!(p.vvder(u, v), DVec3::ZERO);
            }
        }
    }

    #[test]
    fn the_normal_is_unit_length_and_perpendicular_to_both_axes_everywhere() {
        let t = tol();
        for p in [xy(), skew()] {
            let n = p.normal(0.0, 0.0);
            assert!(
                (n.length() - 1.0).abs() < EPS,
                "the trait requires a unit normal"
            );
            assert!(t.near_zero(n.dot(p.u_axis()) / p.u_axis().length()));
            assert!(t.near_zero(n.dot(p.v_axis()) / p.v_axis().length()));
            // Constant across the parameter domain.
            for (u, v) in samples() {
                assert_eq!(p.normal(u, v), n);
            }
        }
    }

    /// The unbounded range is the trimming decision, pinned: a `Face` is this
    /// surface plus its loops, so bounds may not live here.
    #[test]
    fn the_parameter_domain_is_unbounded() {
        let ((u0, u1), (v0, v1)) = xy().parameter_range();
        assert_eq!((u0, u1), (f64::NEG_INFINITY, f64::INFINITY));
        assert_eq!((v0, v1), (f64::NEG_INFINITY, f64::INFINITY));
    }

    // -- distance ----------------------------------------------------------

    #[test]
    fn signed_distance_is_signed_by_the_normal_and_measured_perpendicularly() {
        let t = tol();
        for p in [xy(), skew()] {
            let n = p.normal(0.0, 0.0);
            for (u, v) in samples() {
                let base = p.subs(u, v);
                assert!(t.near_zero(p.signed_distance(base)));
                assert!((p.signed_distance(base + n * 3.0) - 3.0).abs() < EPS);
                assert!((p.signed_distance(base - n * 3.0) + 3.0).abs() < EPS);
                // Sliding *within* the plane changes nothing, which is what
                // "perpendicular" means operationally.
                let slid = base + p.u_axis() * 11.0 - p.v_axis() * 4.0;
                assert!((p.signed_distance(slid + n * 3.0) - 3.0).abs() < 1e-11);
            }
        }
    }

    #[test]
    fn contains_point_uses_the_linear_tolerance_not_the_join_tolerance() {
        let t = tol();
        let p = skew();
        let n = p.normal(0.0, 0.0);
        let base = p.subs(1.5, -2.0);
        assert!(p.contains_point(base + n * (t.linear() * 0.5), &t));
        assert!(!p.contains_point(base + n * (t.linear() * 10.0), &t));
        // A gap between the two scales must read as *off* the plane: this is a
        // computational question, not a vertex-identity question.
        let between = t.linear() * 50.0;
        assert!(t.points_join(base, base + n * between), "within join");
        assert!(!p.contains_point(base + n * between, &t));
    }

    // -- inversion ---------------------------------------------------------

    #[test]
    fn inverting_reverses_the_normal_and_transposes_the_parameters() {
        let t = tol();
        for p in [xy(), skew()] {
            let inv = p.inverse();
            assert!(t.same_dir(inv.normal(0.0, 0.0), -p.normal(0.0, 0.0)));
            assert_eq!(inv.origin(), p.origin());
            // The point set is identical, reached by swapped parameters — so an
            // existing pcurve is fixed by swapping its components.
            for (u, v) in samples() {
                assert_eq!(inv.subs(u, v), p.subs(v, u));
            }
            assert_eq!(inv.inverse(), p, "inversion is an involution");
        }
    }

    // -- nearest parameter -------------------------------------------------

    #[test]
    fn nearest_parameter_round_trips_a_point_taken_from_the_surface() {
        let t = tol();
        for p in [xy(), skew()] {
            for (u, v) in samples() {
                let (fu, fv) = p
                    .search_nearest_parameter(p.subs(u, v), None, &t, 8)
                    .expect("a point on the plane has a nearest parameter");
                assert!((fu - u).abs() < 1e-10 && (fv - v).abs() < 1e-10);
            }
        }
    }

    /// The Gram solve, pinned on a skew frame. A `dot`-only implementation
    /// returns `(w.u, w.v)`, which is wrong as soon as the axes are neither unit
    /// nor perpendicular — and *right* on `xy()`, which is why the skew plane
    /// carries this test.
    #[test]
    fn projection_is_exact_on_a_skew_and_unequally_scaled_frame() {
        let t = tol();
        let p = skew();
        let naive_would_be = {
            let w = p.subs(2.0, -1.0) - p.origin();
            (w.dot(p.u_axis()), w.dot(p.v_axis()))
        };
        let (u, v) = p
            .search_nearest_parameter(p.subs(2.0, -1.0), None, &t, 8)
            .unwrap();
        assert!((u - 2.0).abs() < 1e-10 && (v + 1.0).abs() < 1e-10);
        assert!(
            (naive_would_be.0 - 2.0).abs() > 1.0,
            "the naive formula must actually differ here or this test is vacuous"
        );
    }

    #[test]
    fn the_residual_of_a_projection_is_perpendicular_to_the_plane() {
        let t = tol();
        for p in [xy(), skew()] {
            let n = p.normal(0.0, 0.0);
            let query = p.subs(-3.0, 4.0) + n * 7.5;
            let (u, v) = p.search_nearest_parameter(query, None, &t, 8).unwrap();
            let foot = p.subs(u, v);
            let residual = query - foot;
            assert!(t.near_zero(residual.dot(p.u_axis()) / p.u_axis().length()));
            assert!(t.near_zero(residual.dot(p.v_axis()) / p.v_axis().length()));
            assert!((residual.length() - 7.5).abs() < 1e-10);
            // Nothing on the plane is closer than the foot.
            for (du, dv) in samples() {
                let other = p.subs(u + du, v + dv);
                assert!(foot.distance(query) <= other.distance(query) + EPS);
            }
        }
    }

    #[test]
    fn non_finite_input_and_degenerate_planes_fail_closed() {
        let t = tol();
        let p = xy();
        for bad in [
            DVec3::new(f64::NAN, 0.0, 0.0),
            DVec3::new(0.0, f64::INFINITY, 0.0),
        ] {
            assert!(p.search_nearest_parameter(bad, None, &t, 8).is_none());
        }
        // Only reachable through a singular transform, since `new` rejects it.
        let collapsed = p.transformed(DAffine3::from_scale(DVec3::new(1.0, 0.0, 1.0)));
        assert!(collapsed.is_degenerate(&t));
        assert!(collapsed
            .search_nearest_parameter(DVec3::ZERO, None, &t, 8)
            .is_none());
        assert!(!p.is_degenerate(&t) && !skew().is_degenerate(&t));
    }

    #[test]
    fn hint_and_trials_cannot_change_a_closed_form_answer() {
        let t = tol();
        let p = skew();
        let q = p.subs(1.0, 2.0) + p.normal(0.0, 0.0);
        let baseline = p.search_nearest_parameter(q, None, &t, 8);
        for hint in [None, Some((0.0, 0.0)), Some((1e6, -1e6))] {
            for trials in [0, 1, 1000] {
                assert_eq!(p.search_nearest_parameter(q, hint, &t, trials), baseline);
            }
        }
    }

    // -- transforms --------------------------------------------------------

    #[test]
    fn a_rigid_transform_maps_the_surface_and_its_normal() {
        let t = tol();
        let trans = DAffine3::from_rotation_translation(
            glam::DQuat::from_axis_angle(DVec3::new(0.0, 1.0, 1.0).normalize(), 0.6),
            DVec3::new(2.0, -3.0, 4.0),
        );
        for p in [xy(), skew()] {
            let moved = p.transformed(trans);
            for (u, v) in samples() {
                assert!(t.same_point(moved.subs(u, v), trans.transform_point3(p.subs(u, v))));
            }
            // The normal rotates but is not translated -- the test that catches
            // transforming an axis as a point.
            assert!(t.same_dir(
                moved.normal(0.0, 0.0),
                trans.transform_vector3(p.normal(0.0, 0.0))
            ));
        }
    }

    /// Unlike `Arc`, a plane survives shear and non-uniform scale, which is why
    /// `Plane` implements `Transformed` and `Arc` does not.
    #[test]
    fn a_shear_maps_a_plane_to_a_plane() {
        let t = tol();
        let shear = DAffine3::from_mat3(glam::DMat3::from_cols(
            DVec3::X,
            DVec3::new(0.7, 1.0, 0.0),
            DVec3::new(0.0, 0.3, 2.0),
        ));
        let p = skew();
        let moved = p.transformed(shear);
        assert!(!moved.is_degenerate(&t));
        for (u, v) in samples() {
            let mapped = shear.transform_point3(p.subs(u, v));
            assert!(t.same_point(moved.subs(u, v), mapped));
            // The image really is planar: every mapped point is on the image
            // plane, which is the property `Arc` cannot offer.
            assert!(moved.contains_point(mapped, &t));
        }
    }
}
