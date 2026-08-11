//! The geometry an [`Edge`](super::entity::Edge) or a
//! [`Face`](super::entity::Face) carries. Task `0.4`.
//!
//! `0.2` deliberately did not invent this taxonomy — "it belongs in `topo/`,
//! which `0.4` owns outright, and guessing its variants here would freeze a
//! taxonomy for zero parallelism gain". So it is settled here, and the shape is
//! an **enum**, not `Box<dyn ParametricCurve>`:
//!
//! - Topology is the crate's snapshot unit. An enum is `Clone` and `PartialEq`
//!   by derivation; a trait object is neither, and `1.2`'s undo ring is built on
//!   cloning whole documents.
//! - The variant set is closed and small (`AGENTS.md` invariant 2 keeps it f64,
//!   and every Phase 0 face is planar), so dynamic dispatch buys nothing.
//! - Adding a variant is **additive** (**D12**). The extensions already on the
//!   roadmap and left room for by name: NURBS curves and surfaces (`0.2`
//!   deferred them), cylindrical/revolved surfaces for Phase 6 openings, a **2D
//!   arc** for [`PCurve`] once a face is curved, and ellipses — the shape
//!   `Arc::try_transform` refuses today.
//!
//! Matching on a variant outside this module is possible but should be rare:
//! the trait impls below dispatch for you, and code that matches will need a new
//! arm every time the roadmap above lands.
//!
//! Where dispatch cannot be a trait impl it is an **inherent method here
//! anyway**, for that reason and not for tidiness.
//! [`Curve::try_transform`] and [`Surface::try_transform`] are the worked
//! example: mapping a carrier through a [`DAffine3`] can *fail* — an arc under
//! a shear is an ellipse — and [`Transformed`] has no failure channel, so
//! `ops/transform.rs` matched these variants from outside until `0.4n` moved
//! the arms beside the variants they answer for. A
//! new variant now fails to compile in one place instead of quietly taking a
//! wrong arm, and the next caller (a copy, a mirror, a `Wire` transform) writes
//! no match of its own.

use crate::kernel::geom::{Arc, Line2, Line3, Plane};
use crate::kernel::geotrait::{
    Invertible, ParametricCurve, ParametricSurface, SearchNearestParameter, Transformed,
};
use crate::kernel::tol::Tolerance;
use glam::{DAffine3, DVec2, DVec3};

/// Iteration budget handed to [`SearchNearestParameter`] by the queries in this
/// module.
///
/// Every impl behind these enums today is closed-form and ignores it. It is not
/// a dead constant: the moment a NURBS variant lands, projection becomes a
/// Newton iteration and this is the number that decides when it gives up. Naming
/// it once here keeps that decision out of the validator.
const SEARCH_TRIALS: usize = 32;

/// The 3D curve an edge lies on.
#[derive(Clone, Debug, PartialEq)]
pub enum Curve {
    /// A straight segment, parameterised on `[0, 1]`.
    Line(Line3),
    /// A circular arc, parameterised by angle.
    Arc(Arc),
}

/// A curve in a surface's 2D parameter space — an edge's *pcurve*.
///
/// Separate from [`Curve`] rather than a generic `Curve<P>`: the two spaces
/// admit different variants. A straight line in parameter space is not a
/// straight line in model space unless the surface is planar, and a cylinder's
/// silhouette is a `Line2` whose 3D image is not a `Line3` at all.
#[derive(Clone, Debug, PartialEq)]
pub enum PCurve {
    /// A straight segment in `(u, v)`, parameterised on `[0, 1]`.
    Line(Line2),
}

/// The surface a face lies on.
///
/// Unbounded — trimming is the [`Face`](super::entity::Face)'s business, which
/// is why `Plane::parameter_range` is infinite and
/// `Plane::search_nearest_parameter` does not clamp.
#[derive(Clone, Debug, PartialEq)]
pub enum Surface {
    /// A plane, possibly with skew and unequal axes: a face's parameterisation
    /// is its own (see `geom/plane.rs`).
    Plane(Plane),
}

impl Curve {
    /// True when the curve is too small to carry an edge.
    pub fn is_degenerate(&self, tol: &Tolerance) -> bool {
        match self {
            Self::Line(line) => line.is_degenerate(tol),
            Self::Arc(arc) => arc.is_degenerate(tol),
        }
    }

    /// Distance from `point` to the **bounded** curve, or `None` where the
    /// nearest parameter is undetermined (a degenerate segment, a point on an
    /// arc's axis, non-finite input).
    ///
    /// Bounded because `0.2`'s `search_nearest_parameter` clamps to the
    /// parameter range: a vertex a metre past the end of an edge must not
    /// validate as lying on it.
    pub fn distance_to_point(&self, point: DVec3, tol: &Tolerance) -> Option<f64> {
        let t = self.search_nearest_parameter(point, None, tol, SEARCH_TRIALS)?;
        let d = (self.subs(t) - point).length();
        d.is_finite().then_some(d)
    }

    /// `count` parameters spread evenly over the parameter range, endpoints
    /// included. `count < 2` yields the range's start only.
    ///
    /// Used by validation to check a whole edge lies on its face's surface, not
    /// just its two ends — for a straight edge on a plane the ends suffice, but
    /// that stops being true for the first arc on the first cylinder.
    pub fn samples(&self, count: usize) -> Vec<f64> {
        let (start, end) = self.parameter_range();
        if count < 2 {
            return vec![start];
        }
        let steps = (count - 1) as f64;
        (0..count)
            .map(|i| start + (end - start) * (i as f64 / steps))
            .collect()
    }

    /// The image of the curve under `trans`, or `None` when this kernel has no
    /// variant that can hold it.
    ///
    /// **Fallible even though one arm never fails**, and that is a property of
    /// the *enum*, not of today's variant list: [`Line3`] survives any affine,
    /// [`Arc`] survives only a similarity — a shear or a non-uniform scale maps
    /// a circle to an ellipse, which no variant here represents. A caller
    /// therefore handles a refusal once and keeps handling it when the next
    /// variant lands.
    ///
    /// Deliberately **not** an impl of [`Transformed`]: that trait has no
    /// failure channel, which is exactly why [`Arc`] does not implement it
    /// either (see [`Arc::try_transform`]).
    ///
    /// Degeneracy is *not* checked here. An image within tolerance of a point is
    /// representable — it is the topology's business whether an edge may carry
    /// it — so the caller asks [`Curve::is_degenerate`] separately and decides
    /// what a collapsed carrier means for the entity holding it.
    pub fn try_transform(&self, trans: DAffine3, tol: &Tolerance) -> Option<Self> {
        match self {
            Self::Line(line) => Some(Self::Line(line.transformed(trans))),
            Self::Arc(arc) => arc.try_transform(trans, tol).map(Self::Arc),
        }
    }
}

impl ParametricCurve for Curve {
    type Point = DVec3;
    type Vector = DVec3;

    fn subs(&self, t: f64) -> DVec3 {
        match self {
            Self::Line(line) => line.subs(t),
            Self::Arc(arc) => arc.subs(t),
        }
    }

    fn der(&self, t: f64) -> DVec3 {
        match self {
            Self::Line(line) => line.der(t),
            Self::Arc(arc) => arc.der(t),
        }
    }

    fn der2(&self, t: f64) -> DVec3 {
        match self {
            Self::Line(line) => line.der2(t),
            Self::Arc(arc) => arc.der2(t),
        }
    }

    fn parameter_range(&self) -> (f64, f64) {
        match self {
            Self::Line(line) => line.parameter_range(),
            Self::Arc(arc) => arc.parameter_range(),
        }
    }
}

impl Invertible for Curve {
    fn invert(&mut self) {
        match self {
            Self::Line(line) => line.invert(),
            Self::Arc(arc) => arc.invert(),
        }
    }
}

impl SearchNearestParameter for Curve {
    type Point = DVec3;
    type Parameter = f64;

    fn search_nearest_parameter(
        &self,
        point: DVec3,
        hint: Option<f64>,
        tol: &Tolerance,
        trials: usize,
    ) -> Option<f64> {
        match self {
            Self::Line(line) => line.search_nearest_parameter(point, hint, tol, trials),
            Self::Arc(arc) => arc.search_nearest_parameter(point, hint, tol, trials),
        }
    }
}

impl ParametricCurve for PCurve {
    type Point = DVec2;
    type Vector = DVec2;

    fn subs(&self, t: f64) -> DVec2 {
        match self {
            Self::Line(line) => line.subs(t),
        }
    }

    fn der(&self, t: f64) -> DVec2 {
        match self {
            Self::Line(line) => line.der(t),
        }
    }

    fn der2(&self, t: f64) -> DVec2 {
        match self {
            Self::Line(line) => line.der2(t),
        }
    }

    fn parameter_range(&self) -> (f64, f64) {
        match self {
            Self::Line(line) => line.parameter_range(),
        }
    }
}

impl Invertible for PCurve {
    fn invert(&mut self) {
        match self {
            Self::Line(line) => line.invert(),
        }
    }
}

impl PCurve {
    /// `count` parameters spread evenly over the parameter range, endpoints
    /// included — see [`Curve::samples`].
    pub fn samples(&self, count: usize) -> Vec<f64> {
        let (start, end) = self.parameter_range();
        if count < 2 {
            return vec![start];
        }
        let steps = (count - 1) as f64;
        (0..count)
            .map(|i| start + (end - start) * (i as f64 / steps))
            .collect()
    }
}

impl Surface {
    /// True when the surface no longer spans two dimensions.
    pub fn is_degenerate(&self, tol: &Tolerance) -> bool {
        match self {
            Self::Plane(plane) => plane.is_degenerate(tol),
        }
    }

    /// Distance from `point` to the surface, or `None` when the projection is
    /// undetermined (degenerate surface, non-finite point).
    ///
    /// The surface is unbounded, so this is a genuine perpendicular distance and
    /// not a distance to the trimmed face. Face containment is a loop question,
    /// which is what makes it topology rather than geometry.
    pub fn distance_to_point(&self, point: DVec3, tol: &Tolerance) -> Option<f64> {
        let (u, v) = self.search_nearest_parameter(point, None, tol, SEARCH_TRIALS)?;
        let d = (self.subs(u, v) - point).length();
        d.is_finite().then_some(d)
    }

    /// The image of the surface under `trans`, or `None` when this kernel has no
    /// variant that can hold it.
    ///
    /// **Fallible although its only arm today is total** — any invertible affine
    /// maps a plane to a plane, which is why [`Plane`] implements
    /// [`Transformed`] and [`Arc`] does
    /// not. The *enum*'s signature answers for the roadmap this module names,
    /// not for today's variant list: a cylindrical surface under a non-uniform
    /// scale is an elliptic cylinder, exactly as an arc under one is an ellipse.
    /// Widening a total return to a fallible one later would break every caller,
    /// so the failure channel is opened now and left unused (invariant 8).
    ///
    /// `_tol` is taken for the same reason and is unused for the same one: the
    /// arm that first refuses will decide it by a tolerant comparison — a
    /// similarity test on the transform, as [`Arc::try_transform`] already does
    /// — and a tolerance reaching that arm by parameter is what invariant 4
    /// requires.
    ///
    /// Degeneracy is not checked here; see [`Curve::try_transform`], and use
    /// [`Surface::is_degenerate`].
    ///
    /// The extension this leaves room for beyond a variant: the first surface
    /// whose parameterisation is *not* affine-natural also invalidates the
    /// pcurves drawn in it, which wants a `PCurve::try_transform` beside these
    /// two rather than arithmetic here — a pcurve belongs to an edge use, not to
    /// the surface.
    pub fn try_transform(&self, trans: DAffine3, _tol: &Tolerance) -> Option<Self> {
        match self {
            Self::Plane(plane) => Some(Self::Plane(plane.transformed(trans))),
        }
    }
}

impl ParametricSurface for Surface {
    type Point = DVec3;
    type Vector = DVec3;

    fn subs(&self, u: f64, v: f64) -> DVec3 {
        match self {
            Self::Plane(plane) => plane.subs(u, v),
        }
    }

    fn uder(&self, u: f64, v: f64) -> DVec3 {
        match self {
            Self::Plane(plane) => plane.uder(u, v),
        }
    }

    fn vder(&self, u: f64, v: f64) -> DVec3 {
        match self {
            Self::Plane(plane) => plane.vder(u, v),
        }
    }

    fn uuder(&self, u: f64, v: f64) -> DVec3 {
        match self {
            Self::Plane(plane) => plane.uuder(u, v),
        }
    }

    fn uvder(&self, u: f64, v: f64) -> DVec3 {
        match self {
            Self::Plane(plane) => plane.uvder(u, v),
        }
    }

    fn vvder(&self, u: f64, v: f64) -> DVec3 {
        match self {
            Self::Plane(plane) => plane.vvder(u, v),
        }
    }

    fn normal(&self, u: f64, v: f64) -> DVec3 {
        match self {
            Self::Plane(plane) => plane.normal(u, v),
        }
    }

    fn parameter_range(&self) -> ((f64, f64), (f64, f64)) {
        match self {
            Self::Plane(plane) => plane.parameter_range(),
        }
    }
}

impl Invertible for Surface {
    fn invert(&mut self) {
        match self {
            Self::Plane(plane) => plane.invert(),
        }
    }
}

impl SearchNearestParameter for Surface {
    type Point = DVec3;
    type Parameter = (f64, f64);

    fn search_nearest_parameter(
        &self,
        point: DVec3,
        hint: Option<(f64, f64)>,
        tol: &Tolerance,
        trials: usize,
    ) -> Option<(f64, f64)> {
        match self {
            Self::Plane(plane) => plane.search_nearest_parameter(point, hint, tol, trials),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_2;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    fn segment() -> Curve {
        Curve::Line(Line3::new(DVec3::ZERO, DVec3::new(4.0, 0.0, 0.0)))
    }

    fn quarter() -> Curve {
        Curve::Arc(
            Arc::new(
                DVec3::ZERO,
                2.0,
                DVec3::X,
                DVec3::Z,
                (0.0, FRAC_PI_2),
                &tol(),
            )
            .expect("valid arc"),
        )
    }

    fn plane() -> Surface {
        Surface::Plane(Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol()).expect("valid plane"))
    }

    /// Dispatch must reach the wrapped geometry, not a default. A wrapper that
    /// silently answered for the wrong variant would make every validation
    /// result meaningless, and the two variants disagree everywhere.
    #[test]
    fn curve_dispatch_reaches_the_wrapped_geometry() {
        let t = tol();
        assert_eq!(segment().subs(0.5), DVec3::new(2.0, 0.0, 0.0));
        assert_eq!(segment().parameter_range(), (0.0, 1.0));
        assert_eq!(segment().der(0.25), DVec3::new(4.0, 0.0, 0.0));
        assert_eq!(segment().der2(0.25), DVec3::ZERO);

        let arc = quarter();
        assert!((arc.subs(FRAC_PI_2) - DVec3::new(0.0, 2.0, 0.0)).length() < 1e-12);
        assert_eq!(arc.parameter_range(), (0.0, FRAC_PI_2));
        assert!(arc.der2(0.0).length() > 0.0, "an arc curves");
        assert!(!arc.is_degenerate(&t) && !segment().is_degenerate(&t));
    }

    /// Distance is to the *bounded* curve. A point beyond the end must report
    /// the distance to the endpoint, not to the infinite carrier — the whole
    /// reason `0.2` clamps.
    #[test]
    fn curve_distance_is_to_the_trimmed_curve() {
        let t = tol();
        let c = segment();
        assert_eq!(
            c.distance_to_point(DVec3::new(2.0, 3.0, 0.0), &t),
            Some(3.0)
        );
        assert_eq!(
            c.distance_to_point(DVec3::new(7.0, 0.0, 0.0), &t),
            Some(3.0),
            "past the end: distance to the endpoint"
        );
        assert!(c
            .distance_to_point(DVec3::new(f64::NAN, 0.0, 0.0), &t)
            .is_none());
        // A point on the arc's axis has no determined nearest parameter.
        assert!(quarter().distance_to_point(DVec3::ZERO, &t).is_none());
    }

    /// Inversion must reverse traversal without moving the point set: that is
    /// what a face's sense flip and a loop's reversed edge use both rely on.
    #[test]
    fn inverting_a_carrier_keeps_the_point_set() {
        for curve in [segment(), quarter()] {
            let back = curve.inverse();
            let (a0, a1) = curve.parameter_range();
            let (b0, b1) = back.parameter_range();
            assert!((curve.subs(a0) - back.subs(b1)).length() < 1e-12);
            assert!((curve.subs(a1) - back.subs(b0)).length() < 1e-12);
        }

        let surface = plane();
        let flipped = surface.inverse();
        assert!((surface.normal(0.0, 0.0) + flipped.normal(0.0, 0.0)).length() < 1e-15);
        // Plane inversion swaps u and v, so the point set is untouched.
        assert_eq!(surface.subs(2.0, 3.0), flipped.subs(3.0, 2.0));
    }

    #[test]
    fn surface_distance_is_perpendicular_and_ignores_trimming() {
        let t = tol();
        let s = plane();
        let d = s.distance_to_point(DVec3::new(1e6, -1e6, 5.0), &t);
        assert!(
            d.map(|d| (d - 5.0).abs() < 1e-9).unwrap_or(false),
            "a plane is unbounded: {d:?}"
        );
        assert!(s
            .distance_to_point(DVec3::new(0.0, f64::INFINITY, 0.0), &t)
            .is_none());
        assert!(!s.is_degenerate(&t));
    }

    /// Sampling must cover the range inclusively, in order. Validation walks
    /// these to check an edge lies on a surface along its whole length.
    #[test]
    fn samples_span_the_parameter_range_inclusively() {
        let s = quarter().samples(5);
        assert_eq!(s.len(), 5);
        assert_eq!(s[0], 0.0);
        assert_eq!(s[4], FRAC_PI_2);
        assert!(s.windows(2).all(|w| w[0] < w[1]), "strictly increasing");
        assert_eq!(segment().samples(1), vec![0.0]);
        assert_eq!(segment().samples(0), vec![0.0]);

        let pcurve = PCurve::Line(Line2::new(DVec2::ZERO, DVec2::new(1.0, 1.0)));
        assert_eq!(pcurve.samples(3), vec![0.0, 0.5, 1.0]);
        assert_eq!(pcurve.subs(0.5), DVec2::splat(0.5));
        assert_eq!(pcurve.inverse().subs(0.0), DVec2::splat(1.0));
        assert_eq!(pcurve.der(0.0), DVec2::splat(1.0));
        assert_eq!(pcurve.der2(0.0), DVec2::ZERO);
    }

    /// `try_transform` must reach the wrapped geometry's own rule, not a
    /// per-enum approximation of it: a segment's image is the image of its two
    /// endpoints under **any** invertible affine, and an arc's is a circle only
    /// under a similarity. Asserted as the commuting identity
    /// `T(c.subs(t)) == c'.subs(t)`, which is what a face validating against a
    /// moved edge actually depends on.
    #[test]
    fn transforming_a_curve_commutes_with_evaluating_it() {
        let t = tol();
        let shear = DAffine3::from_scale(DVec3::new(1.0, 2.0, 3.0))
            * DAffine3::from_translation(DVec3::new(-4.0, 6.0, 1.0));
        let line = segment();
        let moved = line.try_transform(shear, &t).expect("a segment survives");
        for p in [0.0, 0.25, 1.0] {
            let expected = shear.transform_point3(line.subs(p));
            assert!((moved.subs(p) - expected).length() < 1e-12);
        }

        // A similarity: the arc's image is an arc, of the scaled radius.
        let arc = quarter();
        let similarity = DAffine3::from_scale(DVec3::splat(3.0))
            * DAffine3::from_rotation_z(FRAC_PI_2)
            * DAffine3::from_translation(DVec3::X);
        let moved = arc.try_transform(similarity, &t).expect("a similarity");
        for p in [0.0, FRAC_PI_2 * 0.5, FRAC_PI_2] {
            let expected = similarity.transform_point3(arc.subs(p));
            assert!(
                (moved.subs(p) - expected).length() < 1e-12,
                "{} vs {expected}",
                moved.subs(p)
            );
        }
    }

    /// The failure channel is real, not decorative: an arc under a non-uniform
    /// scale is an *ellipse*, and no variant here holds one. A caller that
    /// unwrapped this would silently store a circle where the truth is an
    /// ellipse — the reason the enum's method is fallible even though `Line3`'s
    /// arm never fails.
    #[test]
    fn a_curve_with_no_representable_image_is_refused() {
        let t = tol();
        assert!(
            quarter()
                .try_transform(DAffine3::from_scale(DVec3::new(1.0, 2.0, 1.0)), &t)
                .is_none(),
            "a non-uniform scale maps a circle to an ellipse"
        );
        assert!(
            quarter()
                .try_transform(
                    DAffine3::from_cols(DVec3::X, DVec3::new(0.9, 1.0, 0.0), DVec3::Z, DVec3::ZERO),
                    &t
                )
                .is_none(),
            "and so does a shear"
        );
        // The same transforms leave a straight edge perfectly representable.
        assert!(segment()
            .try_transform(DAffine3::from_scale(DVec3::new(1.0, 2.0, 1.0)), &t)
            .is_some());
    }

    /// A surface's image is a surface under anything invertible today — a plane
    /// maps to a plane under shear and non-uniform scale alike — and the same
    /// commuting identity is what makes an edge's pcurve survive the move
    /// untouched (`ops/transform.rs` states the algebra and pins it too).
    #[test]
    fn transforming_a_plane_preserves_its_parameterisation() {
        let t = tol();
        let surface = Surface::Plane(
            Plane::new(
                DVec3::new(1.0, 2.0, 3.0),
                DVec3::new(2.0, 0.0, 0.0),
                DVec3::new(0.5, 1.5, 0.0),
                &t,
            )
            .expect("independent axes"),
        );
        let trans = DAffine3::from_scale(DVec3::new(1.0, 2.0, 3.0))
            * DAffine3::from_rotation_x(FRAC_PI_2)
            * DAffine3::from_translation(DVec3::new(-4.0, 6.0, 1.0));
        let moved = surface.try_transform(trans, &t).expect("a plane survives");
        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (-2.5, 7.25)] {
            let expected = trans.transform_point3(surface.subs(u, v));
            assert!((moved.subs(u, v) - expected).length() < 1e-12);
        }
        assert!(!moved.is_degenerate(&t));
    }

    /// Carriers are stored inside a `Solid`, which is cloned for every undo
    /// record. `Clone` + `PartialEq` are therefore load-bearing, which is one of
    /// the two reasons this is an enum rather than a trait object.
    #[test]
    fn carriers_clone_and_compare_structurally() {
        assert_eq!(segment(), segment().clone());
        assert_ne!(segment(), quarter());
        assert_eq!(plane(), plane().clone());
        assert_ne!(plane(), plane().inverse());
    }
}
