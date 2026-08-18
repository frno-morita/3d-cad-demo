//! Circular arc in 3D, parameterised by angle. Task `0.2`.
//!
//! Exactness here is the point, not an optimisation: `3.0` takes arc centre,
//! quadrant and tangent snaps **from this type rather than from a mesh**, and the
//! Phase 3 note in `PLAN.md` retires `primitives.rs`'s 1% cylinder volume
//! tolerance by rebuilding `prism` on an `Arc`.
//!
//! Since `TOOL-447` every trigonometric evaluation in this file routes through
//! [`pinned`] rather than libm, so an arc's coordinates are **bit-identical on
//! every target** — the replay-determinism contract
//! (`crate/tests/replay_determinism.rs`) rests on it. See the [`pinned`]
//! module header for why libm cannot give that and these kernels can.

use std::f64::consts::TAU;

use glam::{DAffine3, DMat3, DVec3};

use crate::kernel::geotrait::{Invertible, ParametricCurve, SearchNearestParameter};
use crate::kernel::tol::Tolerance;

/// A circular arc, or a full circle when its sweep is `2 * PI`.
///
/// **The parameter is the angle in radians**, measured from `x_axis` towards
/// `y_axis`, so `der` has constant magnitude `radius` and the parameter interval
/// is directly the sweep. This is what lets snaps and dimensioning ask angular
/// questions without inverting a normalised parameterisation.
///
/// Fields are private and the frame is stored **orthonormalised** — `x_axis` and
/// `y_axis` are unit and perpendicular, with the normal implied by
/// `x_axis.cross(y_axis)`. Every method below assumes that; a caller-supplied
/// skew frame would silently turn the "circle" into an ellipse, so
/// [`Arc::new`] orthogonalises instead of trusting its input.
///
/// The normal is *derived* rather than stored, which is what makes [`Invertible`]
/// honest: reversing an arc negates `y_axis`, and the normal follows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arc {
    center: DVec3,
    radius: f64,
    x_axis: DVec3,
    y_axis: DVec3,
    angles: (f64, f64),
}

impl Arc {
    /// Arc of `radius` about `center`, in the plane through `center` with the
    /// given `normal`, swept over `angles = (start, end)` radians.
    ///
    /// `x_ref` fixes where angle zero points. It is **projected** onto the plane
    /// and normalised (Gram-Schmidt), so a caller may pass any in-plane-ish
    /// direction — typically a start point minus the centre — without
    /// pre-orthogonalising. Neither `x_ref` nor `normal` need be unit length.
    ///
    /// `None` unless every input is finite, `radius > 0`, `x_ref` and `normal`
    /// are non-degenerate and not parallel, and `0 < end - start <= 2 * PI`.
    ///
    /// The sweep bound is not decoration: a sweep past `2 * PI` makes the
    /// parameterisation non-injective, so `search_nearest_parameter` could no
    /// longer return a well-defined answer. It is rejected rather than wrapped,
    /// because wrapping would silently discard the caller's intent — use
    /// [`Arc::circle`] for the closed case.
    pub fn new(
        center: DVec3,
        radius: f64,
        x_ref: DVec3,
        normal: DVec3,
        angles: (f64, f64),
        tol: &Tolerance,
    ) -> Option<Self> {
        let (start, end) = angles;
        let sweep = end - start;
        let finite = center.is_finite()
            && x_ref.is_finite()
            && normal.is_finite()
            && radius.is_finite()
            && start.is_finite()
            && end.is_finite();
        if !finite || radius <= 0.0 || sweep <= 0.0 || sweep > TAU {
            return None;
        }
        // Zero-length vectors need their own rejection: `parallel` answers *false*
        // for a zero vector (it has no direction), so the parallelism test would
        // wave one through. Mutation testing shows the projected-length check
        // further down also catches both cases — but only via `0/0 = NaN`
        // propagating through the normalisation, which is too subtle a thing for
        // the rejection of zero input to rest on.
        let (x_len, n_len) = (x_ref.length(), normal.length());
        if x_len <= 0.0 || n_len <= 0.0 || tol.parallel(x_ref, normal) {
            return None;
        }
        let n = normal / n_len;
        let in_plane = x_ref - n * x_ref.dot(n);
        let in_plane_len = in_plane.length();
        // Guarded despite the `parallel` check above: that check uses the angular
        // tolerance, and normalising a projection whose length underflowed would
        // produce a NaN frame.
        if !in_plane_len.is_finite() || in_plane_len <= 0.0 {
            return None;
        }
        let x_axis = in_plane / in_plane_len;
        Some(Self {
            center,
            radius,
            x_axis,
            y_axis: n.cross(x_axis),
            angles,
        })
    }

    /// Full circle: [`Arc::new`] over `(0, 2 * PI)`.
    pub fn circle(
        center: DVec3,
        radius: f64,
        x_ref: DVec3,
        normal: DVec3,
        tol: &Tolerance,
    ) -> Option<Self> {
        Self::new(center, radius, x_ref, normal, (0.0, TAU), tol)
    }

    /// The arc from `a` through `b` to `c` — the `Circle 3pt` / `Arc 3pt` input
    /// the Phase 3 tools take.
    ///
    /// Traversing from `front()` (`a`) to `back()` (`c`) passes through `b`, and
    /// the normal falls out of that requirement rather than being imposed — which
    /// is why it is not a parameter. `None` if the three points are collinear (no
    /// finite circumcircle), coincident, or non-finite.
    ///
    /// **There is no orientation branch, and that is a theorem rather than an
    /// oversight**: three points on a circle appear in the same cyclic order as
    /// the winding of the triangle they form, so in the frame whose normal is
    /// `ab x ac` a positive sweep from `a` always reaches `b` before `c`. A first
    /// draft did test `angle_b > angle_c` and flip the frame; mutation testing
    /// showed the branch was unreachable. The condition survives below as a
    /// *guard* — `wrapped_angle_of` is numeric, and the sweep is written straight
    /// into the field, bypassing [`Arc::new`]'s range check.
    pub fn from_three_points(a: DVec3, b: DVec3, c: DVec3, tol: &Tolerance) -> Option<Self> {
        if !(a.is_finite() && b.is_finite() && c.is_finite()) {
            return None;
        }
        let (ab, ac) = (b - a, c - a);
        let cross = ab.cross(ac);
        let cross_len_sq = cross.length_squared();
        // Collinear (or coincident) input has no circumcentre. Tested through
        // `parallel`, so the rejection uses the angular tolerance rather than an
        // area threshold that would scale with the triangle's size.
        if !cross_len_sq.is_finite() || cross_len_sq <= 0.0 || tol.parallel(ab, ac) {
            return None;
        }
        // Circumcentre, standard closed form: the point equidistant from all
        // three, expressed in the plane of the triangle.
        let center = a
            + (ab.length_squared() * ac.cross(cross) + ac.length_squared() * cross.cross(ab))
                / (2.0 * cross_len_sq);
        let radius = (a - center).length();
        let mut arc = Self::new(center, radius, a - center, cross, (0.0, TAU), tol)?;
        // Angles of b and c measured from a, both in [0, 2*PI).
        let angle_b = arc.wrapped_angle_of(b, tol)?;
        let angle_c = arc.wrapped_angle_of(c, tol)?;
        // Fails closed if the cyclic-order theorem above ever does not hold
        // numerically — a `c` that rounds onto `a` would otherwise produce a
        // zero-sweep arc that `new` would have rejected.
        if angle_b <= 0.0 || angle_b >= angle_c {
            return None;
        }
        arc.angles = (0.0, angle_c);
        Some(arc)
    }

    /// Centre of the carrier circle. Exact, so it is a `Cen` snap candidate.
    pub const fn center(&self) -> DVec3 {
        self.center
    }

    /// Radius. Always `> 0`.
    pub const fn radius(&self) -> f64 {
        self.radius
    }

    /// Unit direction of angle zero.
    pub const fn x_axis(&self) -> DVec3 {
        self.x_axis
    }

    /// Unit direction of angle `PI / 2`. Perpendicular to [`Arc::x_axis`].
    pub const fn y_axis(&self) -> DVec3 {
        self.y_axis
    }

    /// Unit normal of the arc's plane, `x_axis x y_axis`. Right-handed with the
    /// sweep direction, so it reverses under [`Invertible::invert`].
    pub fn normal(&self) -> DVec3 {
        self.x_axis.cross(self.y_axis)
    }

    /// Swept angle in radians: `end - start`. In `(0, 2 * PI]`.
    pub fn sweep(&self) -> f64 {
        self.angles.1 - self.angles.0
    }

    /// Arc length, `radius * sweep`.
    pub fn arc_length(&self) -> f64 {
        self.radius * self.sweep()
    }

    /// True when the arc closes on itself.
    ///
    /// Compared against `angular`, not through `Tolerance::near_eq`: a sweep is
    /// an angle, and `near_eq` compares lengths in metres.
    pub fn is_full_circle(&self, tol: &Tolerance) -> bool {
        (self.sweep() - TAU).abs() <= tol.angular()
    }

    /// True when the arc is too small to be geometry: a radius within `linear`
    /// tolerance of zero collapses it to its centre.
    pub fn is_degenerate(&self, tol: &Tolerance) -> bool {
        tol.near_zero(self.radius) || tol.near_zero(self.arc_length())
    }

    /// Angle of `point` projected onto the arc's plane, normalised into
    /// `[start, start + 2 * PI)`. `None` when `point` is on the arc's axis, where
    /// the angle is undetermined.
    ///
    /// "On the axis" is a **tolerance** question, not an equality one, and that
    /// is the whole reason `tol` is threaded here. `atan2(0, 0)` returns `0`
    /// rather than failing, so an exact test would answer "angle zero" for the
    /// centre point — and it would not even trigger for a point *on* the axis in
    /// practice, since the frame comes out of a normalisation and the projected
    /// components land at ~1e-17 instead of 0. Below `linear` the angle is
    /// determined by rounding noise, so it is refused.
    fn wrapped_angle_of(&self, point: DVec3, tol: &Tolerance) -> Option<f64> {
        let w = point - self.center;
        if !w.is_finite() {
            return None;
        }
        let (u, v) = (w.dot(self.x_axis), w.dot(self.y_axis));
        let in_plane = pinned::hypot(u, v);
        if !in_plane.is_finite() || tol.near_zero(in_plane) {
            return None;
        }
        let raw = pinned::atan2(v, u);
        let shifted = self.angles.0 + (raw - self.angles.0).rem_euclid(TAU);
        shifted.is_finite().then_some(shifted)
    }

    /// Transform by `trans`, or `None` if `trans` is not a similarity.
    ///
    /// Deliberately **not** an impl of [`Transformed`](crate::kernel::geotrait::Transformed).
    /// `transform_by` has no failure channel, and a non-uniform scale or shear
    /// maps a circle to an *ellipse*, which this type cannot represent — an
    /// infallible impl would have to return a wrong circle. That is a different
    /// failure class from `Plane`, where any invertible affine still yields a
    /// plane, which is why `Plane` does implement the trait and `Arc` does not.
    ///
    /// Mirrors (negative determinant) are accepted: they map circles to circles.
    /// The normal follows from the transformed frame, so it flips as it should.
    pub fn try_transform(&self, trans: DAffine3, tol: &Tolerance) -> Option<Self> {
        let scale = similarity_scale(trans.matrix3, tol)?;
        let center = trans.transform_point3(self.center);
        let x = trans.transform_vector3(self.x_axis);
        let y = trans.transform_vector3(self.y_axis);
        Self::new(center, self.radius * scale, x, x.cross(y), self.angles, tol)
    }
}

/// Uniform scale factor of `m`, or `None` if `m` is not a similarity — i.e. not
/// a rotation/mirror times a single positive scalar.
///
/// Two comparisons with deliberately different tolerances:
///
/// - **Perpendicularity** of the columns is angular: `|cos theta|` between two
///   columns is (to first order) the deviation from a right angle, so it is
///   tested against `angular()`.
/// - **Equal column lengths** is *relative*, using `linear()` as a dimensionless
///   epsilon. A scale factor has no units, so comparing scale factors against a
///   tolerance expressed in metres would be a category error — it would make the
///   check strictness depend on the model's unit choice.
///
/// The accepted non-similarity envelope is therefore a **box** in deformation
/// space, far wider in stretch than in shear: a pure stretch `diag(1+d,1,1)` is
/// invisible to the angular gate and is accepted for any `|d| <= linear()`
/// (1e-7 by default), while shear shows in the angular gate at first order.
/// Acceptance is **inclusive at both gates** — the tests are `>`, not `>=` —
/// matching the repo's inclusive-boundary convention.
///
/// The returned scale is `lens[0]`, the FIRST column's length, deliberately:
/// this is a similarity *test*, not a near-similarity projection, so no
/// averaging is promised. Within the accepted stretch band the answer then
/// depends on column order by up to `linear()` relative — a 90° rotation of
/// the input can shift the reported radius by half the gate width. Callers
/// needing a symmetric answer (mean, Frobenius-optimal) need a new function
/// beside this one, not a change to it (TOOL-308).
fn similarity_scale(m: DMat3, tol: &Tolerance) -> Option<f64> {
    let cols = [m.x_axis, m.y_axis, m.z_axis];
    let lens = cols.map(|c| c.length());
    if !lens.iter().all(|l| l.is_finite() && *l > 0.0) {
        return None;
    }
    let longest = lens.iter().copied().fold(0.0, f64::max);
    if lens
        .iter()
        .any(|l| (l - lens[0]).abs() > tol.linear() * longest)
    {
        return None;
    }
    for (i, j) in [(0, 1), (1, 2), (2, 0)] {
        let cosine = cols[i].dot(cols[j]) / (lens[i] * lens[j]);
        if cosine.abs() > tol.angular() {
            return None;
        }
    }
    Some(lens[0])
}

impl ParametricCurve for Arc {
    type Point = DVec3;
    type Vector = DVec3;

    fn subs(&self, t: f64) -> DVec3 {
        let (sin, cos) = pinned::sin_cos(t);
        self.center + (self.x_axis * cos + self.y_axis * sin) * self.radius
    }

    fn der(&self, t: f64) -> DVec3 {
        let (sin, cos) = pinned::sin_cos(t);
        (self.y_axis * cos - self.x_axis * sin) * self.radius
    }

    fn der2(&self, t: f64) -> DVec3 {
        // Points back at the centre: -(subs(t) - center).
        let (sin, cos) = pinned::sin_cos(t);
        (self.x_axis * cos + self.y_axis * sin) * -self.radius
    }

    fn parameter_range(&self) -> (f64, f64) {
        self.angles
    }
}

impl Invertible for Arc {
    /// Reverses traversal while keeping the same point set, by negating
    /// `y_axis` and mapping the interval `(a, b)` to `(-b, -a)`.
    ///
    /// The consequence — and the reason it is done this way rather than by
    /// swapping the endpoints — is `subs_reversed(-t) == subs(t)` exactly, since
    /// `cos` is even and the negated `y_axis` cancels the odd `sin`. The derived
    /// normal reverses with it, which is what a `Face` sense flip needs.
    fn invert(&mut self) {
        self.y_axis = -self.y_axis;
        self.angles = (-self.angles.1, -self.angles.0);
    }
}

impl SearchNearestParameter for Arc {
    type Point = DVec3;
    type Parameter = f64;

    /// Closed form: the angle of the point projected onto the arc's plane,
    /// **clamped to the arc's interval** — see [`Line`](super::Line)'s note for
    /// why a bounded curve must clamp.
    ///
    /// Clamping an angle is not `f64::clamp`: when the projected angle falls in
    /// the gap of a partial arc, the nearest point is whichever *endpoint* is
    /// closer in 3D, and the gap wraps.
    ///
    /// `None` when the point lies within `linear` tolerance of the arc's **axis**,
    /// where every angle is equidistant and the parameter is genuinely
    /// undetermined — the analogue of a zero-length segment for `Line`.
    ///
    /// `hint` is unused: the sweep is at most `2 * PI`, so the representative
    /// angle in range is unique and there is no branch for a hint to select.
    fn search_nearest_parameter(
        &self,
        point: DVec3,
        _hint: Option<f64>,
        tol: &Tolerance,
        _trials: usize,
    ) -> Option<f64> {
        let angle = self.wrapped_angle_of(point, tol)?;
        let (start, end) = self.angles;
        if angle <= end {
            return Some(angle);
        }
        // Outside the sweep: the closer endpoint. Compared by 3D distance rather
        // than by angular gap so the answer stays right if either endpoint is
        // ever allowed to move off the circle.
        let to_start = self.subs(start).distance_squared(point);
        let to_end = self.subs(end).distance_squared(point);
        Some(if to_start <= to_end { start } else { end })
    }
}

/// Bit-reproducible transcendental kernels — the pinned software
/// implementations `TOOL-447` requires, and the reason an arc evaluates to the
/// same coordinate **bits** on every target.
///
/// # Why libm cannot promise this and these can
///
/// IEEE 754 requires exact rounding of `+`, `−`, `×`, `÷` and `sqrt` — those
/// five operations produce identical bits on every conforming implementation,
/// and Rust's `f64` semantics expose exactly that guarantee on x86-64 and
/// wasm32 alike. The transcendental functions carry no such requirement:
/// `f64::sin`/`cos`/`atan2` reach whatever libm the target links — glibc on
/// the host, a compiled libm inside the wasm module — and those legitimately
/// disagree in the last unit of the last place. A last-ULP divergence in an
/// angle becomes a divergence in every coordinate derived from it, which is
/// how "the same document replayed on host and wasm" stops being
/// byte-comparable. The kernels here are built from the five exact operations
/// only, so their outputs are a pure function of their input bits — the same
/// on every target, forever, and pinned as golden bits by
/// `crate/tests/replay_determinism.rs`.
///
/// **The evaluation order is part of the contract.** Reassociating a Horner
/// chain changes the result by an ulp and breaks the golden bits, so treat
/// every expression below as pinned, not as style.
///
/// # Accuracy, stated and tested
///
/// - [`sin_cos`]: ≤ 2 ulp for `|t| ≤ 1e6` rad (three-term Cody–Waite
///   reduction, then the fdlibm minimax kernels on `|r| ≤ π/4`). Every arc
///   parameter is an angle in `(−π, start + 2π]`-ish range — `Arc::new`
///   bounds sweeps to `2π` and `wrapped_angle_of` wraps into
///   `[start, start + 2π)` — so the domain is met with five orders of
///   headroom. Beyond it the reduction degrades gracefully and stays
///   deterministic; it never falls back to libm.
/// - [`atan2`]: ≤ ~1e-15 absolute. The remainder of its Taylor kernel is
///   provably below one ulp — see its own doc — so the error is rounding, not
///   truncation.
/// - [`hypot`]: ≤ 2 ulp relative, scaled like `georef.rs`'s normalisation so
///   the squaring band above ~1e154 is not a failure mode.
///
/// That is orders beyond geometric need: the kernel compares coordinates at
/// `linear = 1e-7` m and radii stay below ~1e7 m, so 1e-15-relative angles
/// leave nine orders of margin. What the accuracy figures buy is agreement
/// with libm well inside every existing test tolerance, so pinning changed no
/// behaviour anything measures — only the bits libm was free to wobble.
pub mod pinned {
    // The constants below are fdlibm's, written with their FULL published
    // decimal expansions: that string is the provenance, and Rust's decimal
    // parse is correctly rounded, so the full string pins the intended bits
    // exactly. The shortest-roundtrip spelling clippy prefers would hide
    // where the digits came from — precision here is documentation, not
    // excess.
    #![allow(clippy::excessive_precision)]

    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

    /// π/2 split into three doubles, high bits first — fdlibm's constants.
    /// `PIO2_1` carries the top 33 significant bits, so `k · PIO2_1` is exact
    /// for `|k| < 2^20` (33 + 20 ≤ 53), and likewise down the chain; the
    /// residual tail is ~8.5e-32 per unit `k`, invisible at any domain this
    /// module admits.
    const PIO2_1: f64 = 1.57079632673412561417e+00;
    const PIO2_2: f64 = 6.07710050630396597660e-11;
    const PIO2_3: f64 = 2.02226624871116645580e-21;

    /// The fdlibm sine kernel coefficients: minimax for
    /// `sin(r) ≈ r + r·z·(S1 + z·(… S6))`, `z = r²`, on `|r| ≤ π/4`.
    const S1: f64 = -1.66666666666666324348e-01;
    const S2: f64 = 8.33333333332248946124e-03;
    const S3: f64 = -1.98412698298579493134e-04;
    const S4: f64 = 2.75573137070700676789e-06;
    const S5: f64 = -2.50507602534068634195e-08;
    const S6: f64 = 1.58969099521155010221e-10;

    /// The fdlibm cosine kernel coefficients, same shape for
    /// `cos(r) ≈ 1 − z/2 + z²·(C1 + z·(… C6))`.
    const C1: f64 = 4.16666666666666019037e-02;
    const C2: f64 = -1.38888888888741095749e-03;
    const C3: f64 = 2.48015872894767294178e-05;
    const C4: f64 = -2.75573143513906633035e-07;
    const C5: f64 = 2.08757232129817482790e-09;
    const C6: f64 = -1.13596475577881948265e-11;

    /// `sin` and `cos` of `t` radians, one argument reduction for both.
    ///
    /// Non-finite `t` propagates as `(NaN, NaN)`, which fails every
    /// comparison downstream — the same fail-closed convention as
    /// [`segment_distance`](crate::kernel::geom::intersect::segment_distance).
    pub fn sin_cos(t: f64) -> (f64, f64) {
        if !t.is_finite() {
            return (f64::NAN, f64::NAN);
        }
        // Which quadrant: k = round(t / (π/2)), exactly representable for the
        // admitted domain (|t| ≤ 1e6 → |k| ≤ 636 620 < 2^20).
        let kf = (t * std::f64::consts::FRAC_2_PI).round();
        let r = ((t - kf * PIO2_1) - kf * PIO2_2) - kf * PIO2_3;
        let z = r * r;
        let sin_r = r + r * z * (S1 + z * (S2 + z * (S3 + z * (S4 + z * (S5 + z * S6)))));
        let cos_r = 1.0 - z * (0.5 - z * (C1 + z * (C2 + z * (C3 + z * (C4 + z * (C5 + z * C6))))));
        match (kf as i64).rem_euclid(4) {
            0 => (sin_r, cos_r),
            1 => (cos_r, -sin_r),
            2 => (-sin_r, -cos_r),
            _ => (-cos_r, sin_r),
        }
    }

    /// `atan(w)` for `|w| ≤ tan(π/32) ≈ 0.0985`, by Taylor series to `w¹³`.
    ///
    /// The series for `atan` is alternating with monotonically decreasing
    /// terms on `|w| < 1`, so the truncation error is bounded by the first
    /// term dropped: `|w|¹⁵/15 ≤ 0.0985¹⁵/15 < 6e-17`, under one ulp of the
    /// result. That bound is the whole proof — no minimax fit to trust.
    fn atan_kernel(w: f64) -> f64 {
        const T3: f64 = 1.0 / 3.0;
        const T5: f64 = 1.0 / 5.0;
        const T7: f64 = 1.0 / 7.0;
        const T9: f64 = 1.0 / 9.0;
        const T11: f64 = 1.0 / 11.0;
        const T13: f64 = 1.0 / 13.0;
        let z = w * w;
        w * (1.0 - z * (T3 - z * (T5 - z * (T7 - z * (T9 - z * (T11 - z * T13))))))
    }

    /// `atan` of a non-negative finite ratio, in `[0, π/2]`.
    ///
    /// Reduction is by identities whose only rounding comes from the five
    /// exact operations: `atan(q) = π/2 − atan(1/q)` folds to `q ≤ 1`, then
    /// the half-angle identity `atan(q) = 2·atan(q / (1 + √(1 + q²)))`,
    /// applied three times, lands the kernel's domain (`π/4 / 8 = π/32`).
    /// The final `× 8` is a power of two — exact.
    fn atan_positive(q: f64) -> f64 {
        let fold = q > 1.0;
        let mut w = if fold { 1.0 / q } else { q };
        for _ in 0..3 {
            w = w / (1.0 + (1.0 + w * w).sqrt());
        }
        let eighth = atan_kernel(w);
        let acute = 8.0 * eighth;
        if fold {
            FRAC_PI_2 - acute
        } else {
            acute
        }
    }

    /// `atan2(y, x)` with the standard quadrant and signed-zero conventions,
    /// bit-reproducibly.
    ///
    /// The special-value ladder matches libm's documented behaviour — signed
    /// zeros pick `±0`/`±π` by `y`'s sign bit, infinities land on the axis
    /// and diagonal multiples of `π/4` — so this is a drop-in for
    /// `f64::atan2` wherever bits must not depend on the target. `copysign`
    /// is a sign-bit transfer, not a libm call.
    pub fn atan2(y: f64, x: f64) -> f64 {
        if x.is_nan() || y.is_nan() {
            return f64::NAN;
        }
        if y == 0.0 {
            // ±0 keeps y's sign bit; the branch is on x's SIGN BIT, not its
            // comparison with zero, so atan2(±0, −0) is ±π as IEEE says.
            return if x.is_sign_positive() {
                y
            } else {
                PI.copysign(y)
            };
        }
        if x == 0.0 {
            return FRAC_PI_2.copysign(y);
        }
        if x.is_infinite() {
            return match (x.is_sign_positive(), y.is_infinite()) {
                (true, false) => 0.0f64.copysign(y),
                (true, true) => FRAC_PI_4.copysign(y),
                (false, false) => PI.copysign(y),
                (false, true) => (3.0 * FRAC_PI_4).copysign(y),
            };
        }
        if y.is_infinite() {
            return FRAC_PI_2.copysign(y);
        }
        let acute = atan_positive((y / x).abs());
        if x.is_sign_positive() {
            acute.copysign(y)
        } else {
            (PI - acute).copysign(y)
        }
    }

    /// `√(x² + y²)`, scaled so the squaring never leaves the finite range —
    /// `georef.rs` documents why the naive form loses the band above ~1e154.
    ///
    /// `abs` and `max` are sign-bit and comparison operations, `sqrt` is
    /// exactly rounded: every step is target-invariant. The special ladder is
    /// IEEE's: an infinite leg wins even over a `NaN` partner, so this stays
    /// a drop-in for `f64::hypot`.
    pub fn hypot(x: f64, y: f64) -> f64 {
        if x.is_infinite() || y.is_infinite() {
            return f64::INFINITY;
        }
        if x.is_nan() || y.is_nan() {
            return f64::NAN;
        }
        let (ax, ay) = (x.abs(), y.abs());
        let m = ax.max(ay);
        if m == 0.0 {
            return 0.0;
        }
        let (p, q) = (ax / m, ay / m);
        m * (p * p + q * q).sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, PI};

    /// Margin rather than an exact tolerance boundary; see the `0.1` session-log
    /// note in `PLAN.md` on `sqrt` rounding.
    const EPS: f64 = 1e-12;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    /// Quarter arc of radius 2 in the XY plane, from +X towards +Y.
    fn quarter() -> Arc {
        Arc::new(
            DVec3::new(1.0, 2.0, 3.0),
            2.0,
            DVec3::X,
            DVec3::Z,
            (0.0, FRAC_PI_2),
            &tol(),
        )
        .expect("well-formed quarter arc")
    }

    /// A tilted arc, so no test can pass by accident on axis-aligned data.
    fn tilted() -> Arc {
        Arc::new(
            DVec3::new(-4.0, 0.5, 7.0),
            3.25,
            DVec3::new(1.0, 1.0, 0.0),
            DVec3::new(1.0, -1.0, 2.0),
            (0.3, 0.3 + 2.0),
            &tol(),
        )
        .expect("well-formed tilted arc")
    }

    fn samples(arc: &Arc) -> impl Iterator<Item = f64> + '_ {
        let (start, end) = arc.parameter_range();
        (0..=16).map(move |i| start + (end - start) * (i as f64 / 16.0))
    }

    // -- the frame ---------------------------------------------------------

    #[test]
    fn the_stored_frame_is_orthonormal_even_when_the_input_frame_is_not() {
        // x_ref is neither unit nor perpendicular to the normal: the constructor
        // must Gram-Schmidt it rather than trust it, or the "circle" is an
        // ellipse.
        let arc = Arc::new(
            DVec3::ZERO,
            1.0,
            DVec3::new(5.0, 0.0, 5.0),
            DVec3::Z,
            (0.0, PI),
            &tol(),
        )
        .expect("skew input must be accepted and fixed");
        let t = tol();
        assert!((arc.x_axis().length() - 1.0).abs() < EPS);
        assert!((arc.y_axis().length() - 1.0).abs() < EPS);
        assert!(arc.x_axis().dot(arc.y_axis()).abs() < EPS);
        assert!((arc.normal().length() - 1.0).abs() < EPS);
        // The projected x_ref keeps its in-plane direction.
        assert!(t.same_dir(arc.x_axis(), DVec3::X));
        assert!(t.same_dir(arc.normal(), DVec3::Z));
    }

    #[test]
    fn the_normal_is_right_handed_with_the_sweep_direction() {
        let arc = tilted();
        let t = tol();
        // n = x x y, and the tangent at the start turns towards +y.
        assert!(t.same_dir(arc.normal(), arc.x_axis().cross(arc.y_axis())));
        // Angular momentum of the parameterisation: (p - c) x p' points along n.
        for s in samples(&arc) {
            let radial = arc.subs(s) - arc.center();
            assert!(t.same_dir(radial.cross(arc.der(s)), arc.normal()));
        }
    }

    // -- constructor rejections --------------------------------------------

    #[test]
    fn the_constructor_rejects_a_frame_it_cannot_orthonormalise() {
        let t = tol();
        // x_ref parallel to the normal leaves no in-plane component. This is the
        // case that would produce a NaN frame if it were normalised anyway.
        assert!(Arc::new(DVec3::ZERO, 1.0, DVec3::Z, DVec3::Z, (0.0, PI), &t).is_none());
        assert!(Arc::new(DVec3::ZERO, 1.0, DVec3::Z * -3.0, DVec3::Z, (0.0, PI), &t).is_none());
        // Zero-length vectors: `parallel` reports false for these (a zero vector
        // has no direction), so they need their own rejection.
        assert!(Arc::new(DVec3::ZERO, 1.0, DVec3::ZERO, DVec3::Z, (0.0, PI), &t).is_none());
        assert!(Arc::new(DVec3::ZERO, 1.0, DVec3::X, DVec3::ZERO, (0.0, PI), &t).is_none());
    }

    #[test]
    fn the_constructor_rejects_an_unusable_radius_or_sweep() {
        let t = tol();
        let ok = |r, angles| Arc::new(DVec3::ZERO, r, DVec3::X, DVec3::Z, angles, &t).is_some();
        assert!(!ok(0.0, (0.0, PI)), "a zero radius is not a circle");
        assert!(!ok(-1.0, (0.0, PI)), "radius is a magnitude");
        assert!(!ok(f64::NAN, (0.0, PI)));
        assert!(!ok(f64::INFINITY, (0.0, PI)));
        assert!(!ok(1.0, (0.0, 0.0)), "a zero sweep is a point");
        assert!(!ok(1.0, (PI, 0.0)), "the interval must run forwards");
        assert!(ok(1.0, (0.0, TAU)), "a full circle is the closed case");
        assert!(
            !ok(1.0, (0.0, TAU * 1.000_001)),
            "past 2*PI the parameterisation is no longer injective"
        );
        assert!(!ok(1.0, (f64::NAN, 1.0)));
        assert!(!ok(1.0, (0.0, f64::INFINITY)));
        assert!(Arc::new(
            DVec3::new(f64::NAN, 0.0, 0.0),
            1.0,
            DVec3::X,
            DVec3::Z,
            (0.0, PI),
            &t
        )
        .is_none());
    }

    // -- the parameterisation ----------------------------------------------

    /// The defining property. If any sampled point drifts off the circle the
    /// type is not an arc, and every snap and dimension built on it is wrong.
    #[test]
    fn every_point_is_exactly_the_radius_from_the_centre() {
        let t = tol();
        for arc in [quarter(), tilted()] {
            for s in samples(&arc) {
                let d = (arc.subs(s) - arc.center()).length();
                assert!((d - arc.radius()).abs() < EPS, "{d} != {}", arc.radius());
                // And it stays in the arc's plane.
                assert!(t.near_zero((arc.subs(s) - arc.center()).dot(arc.normal())));
            }
        }
    }

    /// The parameter *is* the angle, so speed is constant and equal to the
    /// radius. A normalised parameterisation would give speed `radius * sweep`
    /// and break the angular snaps in `3.0`.
    #[test]
    fn the_parameter_is_an_angle_so_speed_is_the_radius() {
        for arc in [quarter(), tilted()] {
            for s in samples(&arc) {
                assert!((arc.der(s).length() - arc.radius()).abs() < EPS);
            }
        }
    }

    #[test]
    fn the_tangent_is_perpendicular_to_the_radius_and_the_second_derivative_points_inward() {
        let t = tol();
        for arc in [quarter(), tilted()] {
            for s in samples(&arc) {
                let radial = arc.subs(s) - arc.center();
                assert!(t.near_zero(radial.dot(arc.der(s)) / arc.radius()));
                // der2 == -(subs - center): centripetal, straight at the centre.
                assert!(t.same_point(arc.der2(s), radial * -1.0));
                assert!(t.same_dir(arc.center() - arc.subs(s), arc.der2(s)));
            }
        }
    }

    /// Curvature `|p' x p''| / |p'|^3` must be `1 / radius` everywhere — the
    /// quantity `0.5b` refines tessellation on, so it is worth pinning
    /// analytically rather than trusting the formulae above.
    #[test]
    fn curvature_is_the_reciprocal_of_the_radius() {
        for arc in [quarter(), tilted()] {
            for s in samples(&arc) {
                let (d1, d2) = (arc.der(s), arc.der2(s));
                let curvature = d1.cross(d2).length() / d1.length().powi(3);
                assert!((curvature - 1.0 / arc.radius()).abs() < EPS);
            }
        }
    }

    /// Finite differences agree with the analytic derivatives. This is the test
    /// that would catch a swapped `sin`/`cos` or a sign error, which the
    /// magnitude-only assertions above cannot see.
    /// The step sizes differ on purpose. A central second difference divides by
    /// `h^2`, so f64 cancellation error grows as `eps / h^2` — at `h = 1e-6` that
    /// is already ~1e-4 and swamps the `~h^2` truncation error. `h = 1e-4`
    /// balances the two at ~1e-8 for the second derivative, while the first
    /// difference (dividing by `h`) is happiest at the smaller step.
    #[test]
    fn analytic_derivatives_match_finite_differences() {
        for arc in [quarter(), tilted()] {
            for s in samples(&arc).skip(1).take(15) {
                let h1 = 1e-6;
                let numeric_1 = (arc.subs(s + h1) - arc.subs(s - h1)) / (2.0 * h1);
                assert!((numeric_1 - arc.der(s)).length() < 1e-8);
                let h2 = 1e-4;
                let numeric_2 =
                    (arc.subs(s + h2) - arc.subs(s) * 2.0 + arc.subs(s - h2)) / (h2 * h2);
                assert!((numeric_2 - arc.der2(s)).length() < 1e-6);
            }
        }
    }

    #[test]
    fn endpoints_follow_the_angle_interval() {
        let arc = quarter();
        let t = tol();
        assert!(t.same_point(arc.front(), arc.center() + DVec3::X * 2.0));
        assert!(t.same_point(arc.back(), arc.center() + DVec3::Y * 2.0));
        assert!((arc.sweep() - FRAC_PI_2).abs() < EPS);
        assert!((arc.arc_length() - PI).abs() < EPS, "2 * (pi/2)");
    }

    #[test]
    fn a_full_circle_closes_and_is_recognised_as_closed() {
        let t = tol();
        let c = Arc::circle(DVec3::new(1.0, 1.0, 1.0), 5.0, DVec3::X, DVec3::Z, &t)
            .expect("full circle");
        assert!(c.is_full_circle(&t));
        assert!(!quarter().is_full_circle(&t));
        assert!(t.same_point(c.front(), c.back()));
        assert!((c.arc_length() - TAU * 5.0).abs() < 1e-11);
    }

    #[test]
    fn degeneracy_is_reported_against_the_supplied_tolerance() {
        let t = tol();
        let tiny = Arc::new(DVec3::ZERO, 1e-12, DVec3::X, DVec3::Z, (0.0, PI), &t)
            .expect("representable, just not usable geometry");
        assert!(tiny.is_degenerate(&t));
        // A healthy radius with a sweep so small the arc is shorter than the
        // tolerance is equally degenerate.
        let sliver =
            Arc::new(DVec3::ZERO, 1.0, DVec3::X, DVec3::Z, (0.0, 1e-9), &t).expect("representable");
        assert!(sliver.is_degenerate(&t));
        assert!(!quarter().is_degenerate(&t));
        assert!(!tilted().is_degenerate(&t));
    }

    // -- inversion ---------------------------------------------------------

    #[test]
    fn inverting_reverses_traversal_and_the_normal_but_keeps_the_point_set() {
        let t = tol();
        for arc in [quarter(), tilted()] {
            let rev = arc.inverse();
            assert!(t.same_point(rev.front(), arc.back()));
            assert!(t.same_point(rev.back(), arc.front()));
            assert!(t.same_dir(rev.normal(), -arc.normal()));
            assert_eq!(rev.center(), arc.center());
            assert_eq!(rev.radius(), arc.radius());
            assert!((rev.sweep() - arc.sweep()).abs() < EPS);
            // subs_reversed(-t) == subs(t), exactly the property that makes the
            // negate-y formulation preferable to swapping endpoints.
            for s in samples(&arc) {
                assert!(t.same_point(rev.subs(-s), arc.subs(s)));
            }
            assert_eq!(rev.inverse(), arc, "inversion is an involution");
        }
    }

    // -- three-point construction ------------------------------------------

    #[test]
    fn a_three_point_arc_passes_through_all_three_points_in_order() {
        let t = tol();
        // Deliberately not coplanar with an axis plane, and with b nearer c than
        // a so an orientation bug cannot hide behind symmetry.
        let a = DVec3::new(1.0, 0.0, 0.0);
        let b = DVec3::new(0.0, 1.0, 1.0).normalize();
        let c = DVec3::new(-1.0, 0.2, 0.3).normalize();
        let arc = Arc::from_three_points(a, b, c, &t).expect("non-collinear");
        assert!(t.same_point(arc.front(), a), "traversal starts at a");
        assert!(t.same_point(arc.back(), c), "and ends at c");
        // b must be *interior*: its parameter strictly inside the interval.
        let param_b = arc
            .search_nearest_parameter(b, None, &t, 8)
            .expect("b is on the arc");
        let (start, end) = arc.parameter_range();
        assert!(
            param_b > start && param_b < end,
            "b at {param_b} not inside"
        );
        assert!(t.same_point(arc.subs(param_b), b));
        // All three are equidistant from the centre, by construction.
        for p in [a, b, c] {
            assert!((p.distance(arc.center()) - arc.radius()).abs() < 1e-14);
        }
    }

    /// Swapping the two endpoints must give the same point set traversed the
    /// other way — not a different circle, and not an arc that skips `b`.
    #[test]
    fn swapping_the_endpoints_of_a_three_point_arc_reverses_it() {
        let t = tol();
        let (a, b, c) = (
            DVec3::new(2.0, 0.0, 1.0),
            DVec3::new(0.0, 2.0, 1.5),
            DVec3::new(-2.0, 0.1, 0.0),
        );
        let forward = Arc::from_three_points(a, b, c, &t).expect("valid");
        let backward = Arc::from_three_points(c, b, a, &t).expect("valid");
        assert!(t.same_point(forward.center(), backward.center()));
        assert!((forward.radius() - backward.radius()).abs() < 1e-12);
        assert!((forward.sweep() - backward.sweep()).abs() < 1e-12);
        assert!(t.same_dir(forward.normal(), -backward.normal()));
        assert!(t.same_point(backward.front(), c));
        assert!(t.same_point(backward.back(), a));
    }

    /// A **major** arc, which an implementation that always takes the minor arc
    /// gets wrong.
    ///
    /// Read in world terms: `a` at 0 degrees, `b` at 300, `c` at 60, so the arc
    /// runs *clockwise* (normal `-Z`) through 300 degrees, because going the other
    /// way from `a` to `c` would skip `b`. In the arc's own frame that is a
    /// positive 300-degree sweep with `b` at parameter 60.
    #[test]
    fn a_three_point_arc_takes_the_long_way_when_the_midpoint_demands_it() {
        let t = tol();
        let angle = |deg: f64| {
            let r: f64 = deg.to_radians();
            DVec3::new(r.cos(), r.sin(), 0.0)
        };
        let (a, b, c) = (angle(0.0), angle(300.0), angle(60.0));
        let arc = Arc::from_three_points(a, b, c, &t).expect("valid");
        assert!(t.same_dir(arc.normal(), -DVec3::Z), "must run clockwise");
        assert!((arc.sweep() - 300.0_f64.to_radians()).abs() < 1e-12);
        assert!(t.same_point(arc.front(), a));
        assert!(t.same_point(arc.back(), c));
        let param_b = arc.search_nearest_parameter(b, None, &t, 8).unwrap();
        assert!((param_b - 60.0_f64.to_radians()).abs() < 1e-12);
        assert!(param_b > 0.0 && param_b < arc.sweep(), "b is interior");
    }

    /// The cyclic-order theorem `from_three_points` relies on, swept over every
    /// configuration of three angles rather than argued once: whatever the
    /// positions, `a` and `c` must be the endpoints and `b` must be interior.
    ///
    /// This is the test that made the orientation branch removable — and the one
    /// that would fail if the theorem were ever wrong for some configuration.
    #[test]
    fn a_three_point_arc_always_starts_at_a_ends_at_c_and_contains_b() {
        let t = tol();
        // A tilted circle of radius 2.5, so no coordinate plane can flatter the
        // arithmetic.
        let center = DVec3::new(-1.0, 3.0, 0.5);
        let (x, n) = (
            DVec3::new(1.0, 1.0, 0.0).normalize(),
            DVec3::new(1.0, -1.0, 1.0).normalize(),
        );
        let y = n.cross(x);
        let at =
            |deg: f64| center + (x * deg.to_radians().cos() + y * deg.to_radians().sin()) * 2.5;
        let (mut anticlockwise, mut clockwise) = (0, 0);
        for a_deg in [0.0, 37.0, 180.0, 300.0] {
            for b_off in [5.0, 90.0, 179.0, 250.0, 355.0] {
                for c_off in [10.0, 95.0, 200.0, 359.0] {
                    // `b` deliberately sweeps both sides of `c`: with b before c
                    // the arc runs anticlockwise, with b after it the arc must
                    // reverse, and both must come out right.
                    let (a, b, c) = (at(a_deg), at(a_deg + b_off), at(a_deg + c_off));
                    let arc = Arc::from_three_points(a, b, c, &t)
                        .expect("three distinct points on a circle");
                    assert!(t.same_point(arc.front(), a));
                    assert!(t.same_point(arc.back(), c));
                    assert!((arc.radius() - 2.5).abs() < 1e-12);
                    assert!(t.same_point(arc.center(), center));
                    let (start, end) = arc.parameter_range();
                    let param_b = arc
                        .search_nearest_parameter(b, None, &t, 8)
                        .expect("b is on the arc");
                    assert!(
                        param_b > start && param_b < end,
                        "b at {param_b} outside {start}..{end} for {a_deg}/{b_off}/{c_off}"
                    );
                    assert!(t.same_point(arc.subs(param_b), b));
                    // The sweep is one of the two arcs between a and c; which one
                    // is decided by where b sits, and the normal reports which.
                    let sweep = arc.sweep();
                    let same_sense = t.same_dir(arc.normal(), n);
                    let expected = if same_sense { c_off } else { 360.0 - c_off };
                    assert!(
                        (sweep - expected.to_radians()).abs() < 1e-9,
                        "sweep {sweep} != {expected} degrees for {a_deg}/{b_off}/{c_off}"
                    );
                    if same_sense {
                        anticlockwise += 1;
                    } else {
                        clockwise += 1;
                    }
                }
            }
        }
        // Both senses must actually occur, or the loop only ever exercised the
        // easy half and the theorem is untested where it matters.
        assert!(
            anticlockwise >= 10 && clockwise >= 10,
            "{anticlockwise} anticlockwise / {clockwise} clockwise configurations"
        );
    }

    #[test]
    fn three_collinear_or_coincident_points_have_no_circumcircle() {
        let t = tol();
        let a = DVec3::new(1.0, 1.0, 1.0);
        assert!(Arc::from_three_points(a, a + DVec3::X, a + DVec3::X * 2.0, &t).is_none());
        assert!(Arc::from_three_points(a, a, a + DVec3::X, &t).is_none());
        assert!(Arc::from_three_points(a, a + DVec3::X, a, &t).is_none());
        assert!(Arc::from_three_points(a, a, a, &t).is_none());
        // Nearly collinear, inside the angular tolerance: rejected, because the
        // circumradius is ill-conditioned there rather than merely large.
        let nearly = DVec3::new(2.0, 1e-11, 0.0);
        assert!(Arc::from_three_points(DVec3::ZERO, nearly, DVec3::X, &t).is_none());
        assert!(
            Arc::from_three_points(DVec3::ZERO, DVec3::new(f64::NAN, 0.0, 0.0), a, &t).is_none()
        );
    }

    // -- nearest parameter -------------------------------------------------

    #[test]
    fn nearest_parameter_round_trips_a_point_taken_from_the_arc() {
        let t = tol();
        for arc in [quarter(), tilted()] {
            for expected in samples(&arc) {
                let found = arc
                    .search_nearest_parameter(arc.subs(expected), None, &t, 8)
                    .expect("a point on the arc has a nearest parameter");
                assert!((found - expected).abs() < 1e-9, "{found} != {expected}");
            }
        }
    }

    #[test]
    fn a_point_off_the_arc_projects_radially_onto_it() {
        let t = tol();
        let arc = tilted();
        let s = 0.3 + 1.0;
        // Push outward along the radius and off the plane: the angle is
        // unchanged, so the parameter must be too.
        let radial = (arc.subs(s) - arc.center()).normalize();
        let query = arc.subs(s) + radial * 4.0 + arc.normal() * 2.0;
        let found = arc.search_nearest_parameter(query, None, &t, 8).unwrap();
        assert!((found - s).abs() < 1e-9);
    }

    #[test]
    fn a_clamped_result_really_is_the_nearest_point_on_the_arc() {
        let t = tol();
        let arc = quarter();
        // Well outside the quarter's sweep, in the gap on the -X -Y side.
        for query in [
            arc.center() + DVec3::new(-3.0, -3.0, 0.0),
            arc.center() + DVec3::new(-3.0, 0.5, 1.0),
            arc.center() + DVec3::new(0.5, -3.0, -1.0),
        ] {
            let found = arc.search_nearest_parameter(query, None, &t, 8).unwrap();
            let (start, end) = arc.parameter_range();
            assert!(
                found == start || found == end,
                "a point in the gap must clamp to an endpoint, got {found}"
            );
            let best = arc.subs(found).distance(query);
            for i in 0..=200 {
                let s = start + (end - start) * (i as f64 / 200.0);
                assert!(best <= arc.subs(s).distance(query) + EPS);
            }
        }
    }

    /// The axis is refused at *tolerance*, not at exact zero. An `== 0.0` test
    /// would not fire at all here: the frame comes out of a normalisation, so a
    /// point genuinely on the axis projects to ~1e-17 rather than 0, and
    /// `atan2(1e-17, -1e-17)` is a confident answer built from rounding noise.
    #[test]
    fn a_point_within_tolerance_of_the_axis_has_no_nearest_parameter() {
        let t = tol();
        let arc = tilted();
        assert!(arc
            .search_nearest_parameter(arc.center(), None, &t, 8)
            .is_none());
        for along in [-9.0, -1.0, 0.5, 3.0] {
            let on_axis = arc.center() + arc.normal() * along;
            assert!(
                arc.search_nearest_parameter(on_axis, None, &t, 8).is_none(),
                "the angle is undetermined {along} along the axis"
            );
        }
        // Just off the axis, but by less than the linear tolerance: still noise.
        let nudged = arc.center() + arc.x_axis() * (t.linear() * 0.5);
        assert!(arc.search_nearest_parameter(nudged, None, &t, 8).is_none());
        // Clear of the tolerance, the angle is real again and must be answered.
        let clear = arc.center() + arc.x_axis() * (t.linear() * 100.0);
        assert_eq!(
            arc.search_nearest_parameter(clear, None, &t, 8),
            Some(arc.parameter_range().0),
            "angle zero clamped to the arc's start"
        );
        // A full circle is no different: the centre is equidistant from all of it.
        let c = Arc::circle(DVec3::ZERO, 1.0, DVec3::X, DVec3::Z, &t).unwrap();
        assert!(c
            .search_nearest_parameter(DVec3::ZERO, None, &t, 8)
            .is_none());
    }

    #[test]
    fn non_finite_input_fails_closed() {
        let t = tol();
        let arc = quarter();
        for bad in [
            DVec3::new(f64::NAN, 0.0, 0.0),
            DVec3::new(f64::INFINITY, 1.0, 0.0),
        ] {
            assert!(arc.search_nearest_parameter(bad, None, &t, 8).is_none());
        }
    }

    /// A full circle must accept every projected angle: the wrap must land
    /// inside `[start, start + 2*PI)`, never one epsilon past the end.
    #[test]
    fn a_full_circle_never_reports_a_point_as_outside_its_sweep() {
        let t = tol();
        let c = Arc::new(DVec3::ZERO, 1.0, DVec3::X, DVec3::Z, (-1.0, -1.0 + TAU), &t)
            .expect("a full circle need not start at zero");
        for i in 0..360 {
            let a = (i as f64).to_radians();
            let p = DVec3::new(a.cos(), a.sin(), 0.0) * 1.0;
            let found = c
                .search_nearest_parameter(p, None, &t, 8)
                .expect("on circle");
            let (start, end) = c.parameter_range();
            assert!(
                (start..=end).contains(&found),
                "{found} outside {start}..{end}"
            );
            assert!(t.same_point(c.subs(found), p));
        }
    }

    // -- transforms --------------------------------------------------------

    #[test]
    fn a_similarity_transform_maps_every_point_of_the_arc() {
        let t = tol();
        let arc = tilted();
        let trans = DAffine3::from_scale_rotation_translation(
            DVec3::splat(2.5),
            glam::DQuat::from_axis_angle(DVec3::new(1.0, -2.0, 0.5).normalize(), 1.1),
            DVec3::new(3.0, -4.0, 5.0),
        );
        let moved = arc.try_transform(trans, &t).expect("a similarity");
        assert!((moved.radius() - arc.radius() * 2.5).abs() < 1e-12);
        assert!(t.same_point(moved.center(), trans.transform_point3(arc.center())));
        assert_eq!(moved.parameter_range(), arc.parameter_range());
        // The strong statement: transform-then-evaluate equals
        // evaluate-then-transform at every parameter.
        for s in samples(&arc) {
            assert!(t.same_point(moved.subs(s), trans.transform_point3(arc.subs(s))));
        }
    }

    #[test]
    fn a_mirror_is_a_similarity_and_flips_the_normal() {
        let t = tol();
        let arc = tilted();
        let mirror = DAffine3::from_scale(DVec3::new(-1.0, 1.0, 1.0));
        let moved = arc
            .try_transform(mirror, &t)
            .expect("mirrors map circles to circles");
        assert!((moved.radius() - arc.radius()).abs() < EPS);
        for s in samples(&arc) {
            assert!(t.same_point(moved.subs(s), mirror.transform_point3(arc.subs(s))));
        }
        // Handedness reverses, so the derived normal must too.
        assert!(t.same_dir(
            moved.normal(),
            mirror.transform_vector3(arc.normal()) * -1.0
        ));
    }

    /// The reason `Arc` is not `Transformed`: these transforms turn a circle into
    /// an ellipse, which this type cannot represent, and `transform_by` has no
    /// way to say so. Refusing is the only honest answer.
    #[test]
    fn a_non_similarity_is_refused_rather_than_silently_wrong() {
        let t = tol();
        let arc = tilted();
        let cases = [
            DAffine3::from_scale(DVec3::new(2.0, 1.0, 1.0)),
            DAffine3::from_scale(DVec3::new(1.0, 1.0, 0.5)),
            DAffine3::from_scale(DVec3::ZERO),
            DAffine3::from_mat3(DMat3::from_cols(
                DVec3::X,
                DVec3::new(1.0, 1.0, 0.0),
                DVec3::Z,
            )),
        ];
        for trans in cases {
            assert!(
                arc.try_transform(trans, &t).is_none(),
                "a non-similarity must be refused"
            );
        }
    }

    /// The near-unity accepted band, pinned by TOOL-308: a pure stretch within
    /// `linear()` is accepted (it is invisible to the angular gate), one beyond
    /// it is refused. Both margins sit well clear of the boundary so the pin
    /// records the band's position, not this platform's rounding of it.
    #[test]
    fn the_near_unity_stretch_band_is_pinned() {
        let t = tol();
        // |d| = 5e-8, inside the 1e-7 gate: accepted, scale returned.
        let inside = similarity_scale(DMat3::from_diagonal(DVec3::new(1.0 + 5e-8, 1.0, 1.0)), &t)
            .expect("a stretch inside the linear gate is accepted");
        assert!((inside - (1.0 + 5e-8)).abs() < 1e-14);
        // |d| = 1.5e-7, beyond the 1e-7 gate: refused.
        assert!(
            similarity_scale(DMat3::from_diagonal(DVec3::new(1.0 + 1.5e-7, 1.0, 1.0)), &t)
                .is_none()
        );
    }

    /// The returned scale is the FIRST column's length, not a mean (TOOL-308):
    /// within the accepted band, rotating the stretch into another column
    /// changes the answer by up to the gate width. Pinned as measured
    /// behaviour, not endorsed as a projection — see the doc comment.
    #[test]
    fn the_returned_scale_is_column_zero_by_convention() {
        let t = tol();
        let d = 5e-8;
        let on_x = similarity_scale(DMat3::from_diagonal(DVec3::new(1.0 + d, 1.0, 1.0)), &t)
            .expect("inside the band");
        let on_y = similarity_scale(DMat3::from_diagonal(DVec3::new(1.0, 1.0 + d, 1.0)), &t)
            .expect("inside the band");
        assert!((on_x - (1.0 + d)).abs() < 1e-14);
        assert!((on_y - 1.0).abs() < 1e-14);
    }

    #[test]
    fn a_rigid_transform_is_a_similarity_of_scale_one() {
        let t = tol();
        let rot = DMat3::from_axis_angle(DVec3::new(1.0, 1.0, 1.0).normalize(), 0.9);
        let scale = similarity_scale(rot, &t).expect("a rotation is a similarity");
        assert!((scale - 1.0).abs() < 1e-14);
        assert!(similarity_scale(DMat3::from_scale(glam::DVec2::splat(3.0)), &t).is_none());
        assert!(similarity_scale(DMat3::ZERO, &t).is_none());
        assert!(similarity_scale(
            DMat3::from_cols(DVec3::X * f64::NAN, DVec3::Y, DVec3::Z),
            &t
        )
        .is_none());
    }

    // ---- the pinned kernels (TOOL-447) ----

    /// The pinned sine and cosine sit within ~2 ulp of libm across the whole
    /// admitted domain, and satisfy the circle identity to rounding. The
    /// libm comparison is deliberately loose enough (1e-15 absolute) to hold
    /// under any conforming libm, so this test is target-portable even
    /// though the *bits* it checks against differ per target — the bits are
    /// pinned by `crate/tests/replay_determinism.rs`, not here.
    #[test]
    fn pinned_sin_cos_tracks_libm_and_the_circle_identity() {
        let mut checked = 0usize;
        let mut sample = |t: f64| {
            let (s, c) = pinned::sin_cos(t);
            assert!((s - t.sin()).abs() <= 1.0e-15, "sin({t}) drifted: {s}");
            assert!((c - t.cos()).abs() <= 1.0e-15, "cos({t}) drifted: {c}");
            assert!(
                (s * s + c * c - 1.0).abs() <= 5.0e-16,
                "identity broke at {t}"
            );
            checked += 1;
        };
        for i in 0..=14_000 {
            sample(-7.0 + f64::from(i) * 1.0e-3);
        }
        for magnitude in [1.0e3, 1.0e4, 1.0e5, 1.0e6] {
            for offset in [0.0, 0.25, 1.0 / 3.0, 0.5, 0.999] {
                sample(magnitude + offset);
                sample(-magnitude - offset);
            }
        }
        assert!(checked > 14_000);
        let (s, c) = pinned::sin_cos(f64::NAN);
        assert!(s.is_nan() && c.is_nan());
    }

    /// The pinned `atan2` tracks libm inside 2e-15 over all four quadrants
    /// and reproduces the IEEE special-value ladder exactly — signed zeros,
    /// axes, infinities and the diagonals.
    #[test]
    fn pinned_atan2_tracks_libm_and_its_conventions() {
        use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};
        for i in 0..=120 {
            for j in 0..=120 {
                let (y, x) = (-3.0 + f64::from(i) * 0.05, -3.0 + f64::from(j) * 0.05);
                if y == 0.0 && x == 0.0 {
                    continue;
                }
                let got = pinned::atan2(y, x);
                assert!(
                    (got - y.atan2(x)).abs() <= 2.0e-15,
                    "atan2({y}, {x}) drifted: {got}"
                );
            }
        }
        // The ratio-magnitude extremes: far off both axes in scale.
        for (y, x) in [
            (1.0e-300, 1.0),
            (1.0e300, 1.0),
            (3.0, 1.0e-8),
            (1.0e-8, -7.0),
        ] {
            assert!((pinned::atan2(y, x) - y.atan2(x)).abs() <= 2.0e-15);
        }
        // Signed zeros: the sign BIT decides, exactly as libm's ladder does.
        assert_eq!(pinned::atan2(0.0, 1.0).to_bits(), 0.0f64.to_bits());
        assert_eq!(pinned::atan2(-0.0, 1.0).to_bits(), (-0.0f64).to_bits());
        assert_eq!(pinned::atan2(0.0, -1.0), PI);
        assert_eq!(pinned::atan2(-0.0, -1.0), -PI);
        assert_eq!(pinned::atan2(0.0, 0.0).to_bits(), 0.0f64.to_bits());
        assert_eq!(pinned::atan2(-0.0, -0.0), -PI);
        assert_eq!(pinned::atan2(2.0, 0.0), FRAC_PI_2);
        assert_eq!(pinned::atan2(-2.0, -0.0), -FRAC_PI_2);
        // Infinities: axes and diagonals.
        assert_eq!(pinned::atan2(1.0, f64::INFINITY), 0.0);
        assert_eq!(
            pinned::atan2(-1.0, f64::INFINITY).to_bits(),
            (-0.0f64).to_bits()
        );
        assert_eq!(pinned::atan2(1.0, f64::NEG_INFINITY), PI);
        assert_eq!(pinned::atan2(f64::INFINITY, -3.0), FRAC_PI_2);
        assert_eq!(pinned::atan2(f64::INFINITY, f64::INFINITY), FRAC_PI_4);
        assert_eq!(
            pinned::atan2(f64::NEG_INFINITY, f64::NEG_INFINITY),
            -3.0 * FRAC_PI_4
        );
        assert!(pinned::atan2(f64::NAN, 1.0).is_nan());
        assert!(pinned::atan2(1.0, f64::NAN).is_nan());
    }

    /// The pinned `hypot` matches libm to ~2 ulp relative, keeps the band
    /// above 1e154 that naive squaring loses, and follows IEEE's ladder —
    /// an infinite leg wins even over `NaN`.
    #[test]
    fn pinned_hypot_matches_libm_and_survives_the_squaring_band() {
        for (x, y) in [
            (3.0, 4.0),
            (-3.0, 4.0),
            (1.0e-8, 2.0e-8),
            (6.0e5, -1.0),
            (1.0e-320, 0.0),
        ] {
            let got = pinned::hypot(x, y);
            let want = x.hypot(y);
            assert!(
                (got - want).abs() <= 4.0e-16 * want.max(f64::MIN_POSITIVE),
                "hypot({x}, {y}) drifted: {got} vs {want}"
            );
        }
        let big = pinned::hypot(1.0e200, 1.0e200);
        assert!(big.is_finite() && (big - 1.0e200 * std::f64::consts::SQRT_2).abs() <= 1.0e185);
        assert_eq!(pinned::hypot(0.0, -0.0), 0.0);
        assert_eq!(pinned::hypot(f64::INFINITY, f64::NAN), f64::INFINITY);
        assert!(pinned::hypot(f64::NAN, 1.0).is_nan());
    }

    /// The evaluators route through the pinned kernels: `subs`, `der` and
    /// `der2` reproduce the pinned recomputation **bit for bit** at every
    /// sample. Wherever libm happens to agree with the pinned kernels the
    /// assertion is vacuous; wherever it does not — and on every glibc
    /// measured it does not, at many parameters — this is the proof the
    /// routing held. The assertion itself is target-portable either way.
    #[test]
    fn the_arc_evaluators_route_through_the_pinned_kernels() {
        let arc = Arc::new(
            DVec3::new(12.5, -3.75, 40.0),
            7.25,
            DVec3::new(1.0, 0.4, 0.0),
            DVec3::new(0.1, -0.2, 1.0),
            (0.3, 0.3 + 1.9 * PI),
            &tol(),
        )
        .expect("a valid arc");
        for i in 0..=997 {
            let t = 0.3 + 1.9 * PI * f64::from(i) / 997.0;
            let (sin, cos) = pinned::sin_cos(t);
            let by_hand = arc.center() + (arc.x_axis() * cos + arc.y_axis() * sin) * arc.radius();
            let subs = arc.subs(t);
            for axis in 0..3 {
                assert_eq!(
                    subs.to_array()[axis].to_bits(),
                    by_hand.to_array()[axis].to_bits(),
                    "subs({t}) axis {axis} left the pinned route"
                );
            }
            let der_hand = (arc.y_axis() * cos - arc.x_axis() * sin) * arc.radius();
            let der2_hand = (arc.x_axis() * cos + arc.y_axis() * sin) * -arc.radius();
            assert_eq!(
                arc.der(t).to_array().map(f64::to_bits),
                der_hand.to_array().map(f64::to_bits)
            );
            assert_eq!(
                arc.der2(t).to_array().map(f64::to_bits),
                der2_hand.to_array().map(f64::to_bits)
            );
        }
    }
}
