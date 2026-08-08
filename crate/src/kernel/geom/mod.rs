//! Concrete parametric geometry implementing the [`crate::kernel::geotrait`]
//! traits. Owned by task `0.2`.
//!
//! Implemented now: `Line`, `Arc`, `Plane`. Deferred: NURBS, revolved, swept.
//!
//! | Module | Contents |
//! | --- | --- |
//! | [`coord`] | [`Coord`], the 2D/3D abstraction `Line` is generic over |
//! | [`line`] | [`Line`] segment; [`Line3`] in model space, [`Line2`] as a pcurve |
//! | [`arc`] | [`Arc`], circular, angle-parameterised, exact |
//! | [`plane`] | [`Plane`], the only surface Phase 0 needs |
//! | [`intersect`] | Do two in-plane curves cross, and how far apart are they? |
//!
//! [`intersect`] is the one module here that is not a *type*: it is the shared
//! home for a predicate three layers above want (`0.2b`, moved intact out of
//! `kernel/ops/extrude.rs`), and it is here because `kernel/geom` sits below all
//! three of them. It re-exports nothing into this module, deliberately — a
//! caller writes `geom::intersect::segments_cross`, which says where the one
//! copy of that tolerance band lives, and the names below stay the geometry
//! types they have always been.
//!
//! Three conventions hold across all three types, so they are stated once here:
//!
//! 1. **Checked constructors return `Option`, and the invariant they protect is
//!    the frame.** `Arc` and `Plane` keep private fields because their methods
//!    assume an orthonormal (`Arc`) or independent (`Plane`) frame; garbage in
//!    would not be caught later, it would produce a plausible wrong number.
//!    `Line` has no such invariant and so has public fields. A degenerate
//!    *instance* is still representable where the failure is a modelling
//!    condition rather than a broken type — an edge collapsing to a point is
//!    something `0.4` must detect, not something this layer can forbid — hence
//!    `is_degenerate(&Tolerance)` on all three.
//! 2. **`search_nearest_parameter` clamps to the parameter range.** These are
//!    *bounded* curves, and callers (picking `2.0`, snapping `3.0`, validation
//!    `0.4`) ask how far a point is from the geometry that exists. `Plane` is the
//!    exception: it is unbounded, because trimming belongs to `Face` (`0.4`).
//!    Note this differs from truck, which searches the unbounded carrier.
//! 3. **Degenerate queries fail closed with `None`** rather than returning an
//!    arbitrary parameter — a point on an arc's axis, a zero-length segment, a
//!    `NaN` coordinate. Following `tol.rs`, where a zero vector has no direction.

pub mod arc;
pub mod coord;
pub mod intersect;
pub mod line;
pub mod plane;

pub use arc::Arc;
pub use coord::Coord;
pub use line::{Line, Line2, Line3};
pub use plane::Plane;
