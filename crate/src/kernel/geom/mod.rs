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
//! | `contain` | Where does a point sit relative to a bounded 2D ring? (`pub(crate)`) |
//! | [`ray`] | Where a ray meets a surface, in 3D |
//!
//! [`intersect`], `contain` and [`ray`] are the three modules here that are not
//! a *type*: each is the shared home for a predicate the layers above want —
//! `0.2b` moved the first out of `kernel/ops/extrude.rs`, `0.2c` the second out
//! of `gumball.rs` and `command/acquire.rs`, `TOOL-322` the third out of four
//! private copies in `kernel/topo` and `kernel/ops` — and they are here because
//! `kernel/geom` sits below every one of those callers. They are separate
//! because they answer different questions under different conventions:
//! [`intersect`] is 2D, three-valued and about two bounded curves in one plane,
//! `contain` is 2D, three-valued and about a point against a closed ring,
//! [`ray`] is 3D, two-valued and about a half-line meeting a surface. None of
//! them re-exports anything into this module, deliberately — a caller writes
//! `geom::intersect::segments_cross`, `geom::contain::ring_contains` or
//! `geom::ray::ray_plane`, which says where the one copy of that tolerance band
//! lives, and the names below stay the geometry types they have always been.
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
pub(crate) mod contain;
pub mod coord;
pub mod intersect;
pub mod line;
pub mod plane;
pub mod ray;

pub use arc::Arc;
pub use coord::Coord;
pub use line::{Line, Line2, Line3};
pub use plane::Plane;
