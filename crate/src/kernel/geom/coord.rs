//! The minimal vector abstraction [`Line`](super::Line) needs to be generic
//! over its point type. Task `0.2`.
//!
//! Why this exists: `geotrait::ParametricCurve` is generic over `Point` so that
//! an `Edge`'s **pcurve** — a curve in a surface's 2D parameter space — is
//! expressible (see `geotrait.rs` header). `Line` is the one curve we need in
//! both spaces, so it is written once over `P`. glam deliberately ships no trait
//! shared by `DVec2` and `DVec3`, so without a local trait the choice would be
//! duplicating `Line` per dimension or pinning it to `DVec3` and giving up
//! pcurves. This is not a general linear-algebra abstraction and must not grow
//! into one: it holds exactly the operations `Line` performs.
//!
//! `AGENTS.md` invariant 2 — everything here is f64.

use glam::{DVec2, DVec3};
use std::ops::{Add, Mul, Sub};

/// A point/vector in the space a curve lives in. Implemented for exactly
/// [`DVec2`] (parameter space) and [`DVec3`] (model space).
///
/// Points and vectors share one type, as they do in glam: the distinction is
/// carried by the transform method applied, not by the type.
pub trait Coord:
    Copy + PartialEq + Add<Output = Self> + Sub<Output = Self> + Mul<f64, Output = Self>
{
    /// The zero vector. Needed because a straight line's second derivative is
    /// zero and there is no `Default`-free way to name it generically.
    const ZERO: Self;

    /// Euclidean dot product.
    fn dot(self, rhs: Self) -> f64;

    /// Euclidean length.
    fn length(self) -> f64;

    /// False if any component is `NaN` or infinite. Used to fail closed on
    /// degenerate input rather than propagating a `NaN` parameter outward.
    fn is_finite(self) -> bool;
}

impl Coord for DVec2 {
    const ZERO: Self = DVec2::ZERO;

    fn dot(self, rhs: Self) -> f64 {
        DVec2::dot(self, rhs)
    }

    fn length(self) -> f64 {
        DVec2::length(self)
    }

    fn is_finite(self) -> bool {
        DVec2::is_finite(self)
    }
}

impl Coord for DVec3 {
    const ZERO: Self = DVec3::ZERO;

    fn dot(self, rhs: Self) -> f64 {
        DVec3::dot(self, rhs)
    }

    fn length(self) -> f64 {
        DVec3::length(self)
    }

    fn is_finite(self) -> bool {
        DVec3::is_finite(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The trait is only useful if the generic path computes the same numbers as
    /// the inherent glam methods; a delegation typo here would be invisible in
    /// `Line`'s tests for one dimension but wrong in the other.
    fn agrees_with_glam<P: Coord + std::fmt::Debug>(a: P, b: P, dot: f64, len: f64) {
        assert_eq!(a.dot(b), dot);
        assert_eq!(a.length(), len);
        assert_eq!(P::ZERO.dot(b), 0.0);
        assert_eq!(P::ZERO.length(), 0.0);
        assert!(a.is_finite() && b.is_finite());
        assert_eq!(a - b + b, a, "add and sub must be inverse");
        assert_eq!(a - b, (b - a) * -1.0, "and antisymmetric");
        assert_eq!(P::ZERO * 3.0, P::ZERO);
    }

    #[test]
    fn dvec2_delegates_correctly() {
        let (a, b) = (DVec2::new(3.0, 4.0), DVec2::new(1.0, 2.0));
        agrees_with_glam(a, b, 11.0, 5.0);
        assert_eq!(a * 2.0, DVec2::new(6.0, 8.0));
    }

    #[test]
    fn dvec3_delegates_correctly() {
        let (a, b) = (DVec3::new(2.0, 3.0, 6.0), DVec3::new(1.0, 0.0, -1.0));
        agrees_with_glam(a, b, -4.0, 7.0);
        assert_eq!(a * 2.0, DVec3::new(4.0, 6.0, 12.0));
    }

    #[test]
    fn non_finite_components_are_detected_in_both_dimensions() {
        assert!(!DVec2::new(f64::NAN, 0.0).is_finite());
        assert!(!DVec2::new(0.0, f64::INFINITY).is_finite());
        assert!(!DVec3::new(0.0, f64::NAN, 0.0).is_finite());
        assert!(!DVec3::new(f64::NEG_INFINITY, 0.0, 0.0).is_finite());
    }
}
