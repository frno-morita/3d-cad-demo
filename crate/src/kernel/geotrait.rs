//! Parametric geometry traits. Contract landed by `SETUP-2`; the `Line` / `Arc`
//! / `Plane` implementations are task `0.2` and live in [`crate::kernel::geom`].
//!
//! Shapes mirror `truck-geotrait` (**D5**): we own the abstraction and defer the
//! implementation bet, so truck's `ParametricSurface` impls stay pluggable later
//! without a rewrite. Deliberately deferred: NURBS, revolved and swept surfaces.
//!
//! Everything is f64 (`AGENTS.md` invariant 2). Curves are generic over their
//! point type via associated types rather than hard-coded to `DVec3`, because
//! `Edge` carries a **pcurve** slot (task `0.4`) — a curve in a surface's 2D
//! parameter space, i.e. `DVec2`. Fixing `DVec3` here would make pcurves
//! impossible to express.

use crate::kernel::tol::Tolerance;

/// A curve parameterised by a single scalar.
///
/// Derivatives are exposed up to second order because curvature is needed for
/// tessellation refinement (`0.5b`) and for tangent snaps (`3.0`).
pub trait ParametricCurve {
    /// Point in the space the curve lives in — `DVec3` for model curves,
    /// `DVec2` for pcurves.
    type Point;
    /// Tangent/derivative type, matching `Point`'s dimension.
    type Vector;

    /// Point at parameter `t`.
    fn subs(&self, t: f64) -> Self::Point;

    /// First derivative at `t`. Not normalised — callers that want a unit
    /// tangent must normalise, and must handle the degenerate zero-length case
    /// themselves with an explicit tolerance.
    fn der(&self, t: f64) -> Self::Vector;

    /// Second derivative at `t`.
    fn der2(&self, t: f64) -> Self::Vector;

    /// Inclusive parameter interval `(t_min, t_max)`.
    fn parameter_range(&self) -> (f64, f64);

    /// Start point. Provided so impls cannot disagree about which end is the
    /// front.
    fn front(&self) -> Self::Point {
        self.subs(self.parameter_range().0)
    }

    /// End point.
    fn back(&self) -> Self::Point {
        self.subs(self.parameter_range().1)
    }
}

/// A surface parameterised by two scalars.
pub trait ParametricSurface {
    /// Point in model space.
    type Point;
    /// Derivative/normal type.
    type Vector;

    /// Point at `(u, v)`.
    fn subs(&self, u: f64, v: f64) -> Self::Point;

    /// Partial derivative in `u`.
    fn uder(&self, u: f64, v: f64) -> Self::Vector;
    /// Partial derivative in `v`.
    fn vder(&self, u: f64, v: f64) -> Self::Vector;
    /// Second partial in `u`.
    fn uuder(&self, u: f64, v: f64) -> Self::Vector;
    /// Mixed second partial.
    fn uvder(&self, u: f64, v: f64) -> Self::Vector;
    /// Second partial in `v`.
    fn vvder(&self, u: f64, v: f64) -> Self::Vector;

    /// Unit normal at `(u, v)`.
    ///
    /// Required rather than provided-and-derived from `uder x vder`: the
    /// cross-product route is undefined at parametric degeneracies (a cone apex,
    /// a sphere pole), and analytic surfaces know their own normal exactly.
    /// Orientation must follow the surface's own sense, which is what
    /// [`Invertible`] flips.
    fn normal(&self, u: f64, v: f64) -> Self::Vector;

    /// Inclusive parameter box `((u_min, u_max), (v_min, v_max))`.
    fn parameter_range(&self) -> ((f64, f64), (f64, f64));
}

/// Geometry whose orientation can be reversed — curve direction, surface normal.
///
/// Topology relies on this: a `Face` reuses one surface with a sense flag, and an
/// `Edge` is traversed in opposite directions by its two adjacent loops.
pub trait Invertible: Clone {
    /// Reverse orientation in place.
    fn invert(&mut self);

    /// Reversed copy.
    fn inverse(&self) -> Self {
        let mut copy = self.clone();
        copy.invert();
        copy
    }
}

/// Geometry that can be mapped through a transform `T` — typically
/// `glam::DAffine3`, kept generic so 2D pcurves can use a 2D transform.
pub trait Transformed<T>: Clone {
    /// Apply `trans` in place.
    fn transform_by(&mut self, trans: T);

    /// Transformed copy.
    fn transformed(&self, trans: T) -> Self {
        let mut copy = self.clone();
        copy.transform_by(trans);
        copy
    }
}

/// Inverse evaluation: given a point, recover the parameter nearest to it.
///
/// Needed by picking (`2.0` refines a mesh hit onto the exact surface), by snaps
/// (`3.0`), and by topology validation (`0.4` checks a loop lies on its surface).
pub trait SearchNearestParameter {
    /// The point being projected.
    type Point;
    /// `f64` for curves, `(f64, f64)` for surfaces.
    type Parameter;

    /// Parameter of the nearest point to `point`, or `None` if the search did
    /// not converge within `trials`.
    ///
    /// Takes `&Tolerance` explicitly, per `AGENTS.md` invariant 4 — convergence
    /// is a tolerance question and must not be decided by a hidden constant.
    /// `hint` seeds the iteration; without one an impl must pick its own seed,
    /// and for periodic geometry the result is only guaranteed to be *a* nearest
    /// parameter, not a canonical one.
    fn search_nearest_parameter(
        &self,
        point: Self::Point,
        hint: Option<Self::Parameter>,
        tol: &Tolerance,
        trials: usize,
    ) -> Option<Self::Parameter>;
}
