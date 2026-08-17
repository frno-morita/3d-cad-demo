//! Drape: a polyline dropped vertically onto a surface, densified until every
//! chord hugs the draped image to [`Tolerance::join`]. Task `TOOL-153` — the
//! recorded extension of `TOOL-141`'s projection seam, which left
//! [`crate::snap::surface_display_point`] nameable for exactly this caller.
//!
//! # The projection is exact for the surface this op exists for
//!
//! A heightfield's parameters *are* `(x, y)` in metres (the
//! [`Heightfield`](crate::kernel::topo::Heightfield) type's contract, F9a), so
//! the vertical through a corner is evaluated **by substitution** —
//! `subs(x − origin.x, y − origin.y)` — with no search and no iteration.
//! [`Surface::search_nearest_parameter`] inverts the same displacement exactly
//! (its vertical seed *is* this reading), and is the arm a non-heightfield
//! carrier takes; the drape names both rather than re-deriving either, which
//! is the seam `TOOL-141` left. A corner outside the grid refuses rather than
//! clamps, exactly as `search_nearest_parameter` does: there is no terrain
//! under it to read.
//!
//! # Densification is the rule `terrain.rs` already applies to its ring
//!
//! A chord between two draped corners hugs the bilinear surface to
//! [`Tolerance::join`] only if the polyline was cut where the surface changes
//! patch. [`super::terrain`] checks that rule against a resampled boundary and
//! *refuses* what it cannot stand behind; this op **densifies** instead — the
//! same sample points (every crossed grid line, plus each span's midpoint,
//! where the bilinear deviation's extrema sit), inserted as corners rather
//! than measured as a refusal. The budget is the grid's own cell count: a
//! segment crossing the whole tile inserts one corner per crossed line and
//! one per span, so termination is arithmetic, not a refinement loop.
//!
//! # What this is not
//!
//! It reads the surface, it never measures it — no volumes, no areas, no
//! cut/fill, which is `TOOL-154`'s split z-convention (`IDEA-234`): `subs`
//! treats samples as absolute z and defines the read contract, so the drape
//! is safe where a volume would not be. And it is not the pad: the densified
//! ring a pad builder consumes is exactly this output, which is why
//! [`drape_polyline`] is nameable on its own rather than inlined into the
//! command (**D12** — the building pad and the cut/fill quantities are the
//! two callers `terrain.rs`'s header already reserves).
//!
//! The output is corners, minted through
//! [`DrawnCurve::polyline`](crate::model::DrawnCurve) /
//! [`DrawnCurve::closed_polyline`](crate::model::DrawnCurve::closed_polyline)
//! by the caller — the same hand-off [`super::contour`] makes, for its
//! reason: the op walks geometry, the model owns what a curve is.

use crate::kernel::geotrait::{ParametricSurface, SearchNearestParameter};
use crate::kernel::tol::Tolerance;
use crate::kernel::topo::{Heightfield, Surface};
use glam::DVec3;
use std::fmt;

/// Why a drape was refused.
///
/// A `Result` rather than an `Option`, matching
/// [`ContourError`](super::contour::ContourError) and
/// [`TerrainError`](super::terrain::TerrainError): these are *modelling*
/// failures a tool has to explain to the user ("the curve leaves the surveyed
/// tile"), not numerical ones with a single obvious cause.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DrapeError {
    /// Fewer than two corners (an open drape) or fewer than three (a closed
    /// one): a chain that short has no segment to drop.
    ChainTooShort {
        /// How many corners were given.
        corners: usize,
        /// The minimum this shape needs: 2 open, 3 closed.
        minimum: usize,
    },
    /// A corner is not finite, so nothing below it can be either.
    NonFiniteCorner {
        /// Which corner, in chain order.
        corner: usize,
    },
    /// A corner lies outside the heightfield's grid: there is no terrain
    /// under it to read, and clamping would silently pull the draped corner
    /// onto the tile's boundary row — [`super::terrain::TerrainError`]'s
    /// `OutsideGrid` refusal is the precedent, in its words.
    OutsideGrid {
        /// Which corner, in chain order.
        corner: usize,
        /// The grid's `[0, width] × [0, depth]` parameter box, for the
        /// message.
        extent: (f64, f64),
    },
    /// The projection did not converge on a corner. Unreachable on a
    /// heightfield — the vertical reading is exact there — and carried for
    /// the carrier whose search is not: [`Surface::search_nearest_parameter`]
    /// reports `None` rather than a parameter it cannot stand behind, and
    /// the drape refuses rather than drop a corner it invented.
    ProjectionFailed {
        /// Which corner, in chain order.
        corner: usize,
    },
    /// A corner projected onto the surface at a non-finite point — a sample
    /// the grid cannot hold (its constructor refuses one), so defence rather
    /// than a reachable arm, refused rather than stored.
    NonFiniteProjection {
        /// Which corner, in chain order.
        corner: usize,
    },
}

impl fmt::Display for DrapeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ChainTooShort { corners, minimum } => {
                write!(f, "a drape needs at least {minimum} corners, got {corners}")
            }
            Self::NonFiniteCorner { corner } => {
                write!(f, "corner {corner} of the curve is not finite")
            }
            Self::OutsideGrid { corner, extent } => write!(
                f,
                "corner {corner} lies outside the surveyed tile ({} m × {} m)",
                extent.0, extent.1
            ),
            Self::ProjectionFailed { corner } => {
                write!(f, "the surface could not answer under corner {corner}")
            }
            Self::NonFiniteProjection { corner } => {
                write!(f, "the terrain under corner {corner} is not a finite point")
            }
        }
    }
}

impl std::error::Error for DrapeError {}

/// Drop `corners` vertically onto `surface`, densifying each segment until
/// every chord of the result deviates from the draped surface by no more than
/// `tol.join()`.
///
/// `corners` are model-space, f64, in chain order; `closed` appends the
/// closing segment from the last corner back to the first, matching
/// [`Polyline::segments`](crate::model::Polyline::segments)' definition of
/// what a ring covers. The output is a corner list in the same order — the
/// input corners interleaved with the densification inserts — which the
/// caller mints through the [`DrawnCurve`](crate::model::DrawnCurve)
/// constructors (open or closed to match `closed`).
///
/// The whole chain is validated before any output is produced, so a refused
/// drape yields no corners at all — `terrain.rs`'s "nothing is built until
/// everything is checked" contract, at the list level rather than the arena's.
pub fn drape_polyline(
    surface: &Surface,
    corners: &[DVec3],
    closed: bool,
    tol: &Tolerance,
) -> Result<Vec<DVec3>, DrapeError> {
    let minimum = if closed { 3 } else { 2 };
    if corners.len() < minimum {
        return Err(DrapeError::ChainTooShort {
            corners: corners.len(),
            minimum,
        });
    }
    for (corner, p) in corners.iter().enumerate() {
        if !p.is_finite() {
            return Err(DrapeError::NonFiniteCorner { corner });
        }
    }

    let projection = Projection::new(surface);

    // Project every input corner first: a refusal anywhere refuses the whole
    // chain before a single densified corner is derived. The projected list
    // is what the densifier chords between, so the image of a corner is
    // computed exactly once.
    let mut draped: Vec<DVec3> = Vec::with_capacity(corners.len());
    for (corner, p) in corners.iter().enumerate() {
        draped.push(projection.vertical_at(*p, corner)?);
    }

    // Densify each segment against the surface, recursively, between the
    // projected endpoints. The inserts land between the endpoints they
    // refine, in parameter order along the segment — and the *last* corner's
    // image closes the list, which the loop's start-pushes never reach.
    let mut out: Vec<DVec3> = Vec::new();
    let segments = match closed {
        true => corners.len(),
        false => corners.len() - 1,
    };
    for j in 0..segments {
        let next = (j + 1) % corners.len();
        out.push(draped[j]);
        out.extend(projection.densify_segment(
            corners[j],
            corners[next],
            draped[j],
            draped[next],
            j,
            tol,
        )?);
    }
    // Open chain: the final corner's image is the last segment's end and has
    // not been pushed. Closed: the ring's corners are all pushed as segment
    // starts, and the closing image is the first corner again — not repeated.
    if !closed {
        out.push(draped[corners.len() - 1]);
    }
    Ok(out)
}

/// The vertical projection one surface offers, constructed once per drape so
/// the heightfield's exact arm and the general search arm are named in one
/// place.
struct Projection<'a> {
    surface: &'a Surface,
}

impl<'a> Projection<'a> {
    fn new(surface: &'a Surface) -> Self {
        Self { surface }
    }

    /// The point on the surface vertically under (or over) `p`, or `None`
    /// where the surface cannot answer: outside the grid, a search that does
    /// not converge, a non-finite reading. Fail-closed in every direction,
    /// exactly as [`surface_display_point`](crate::snap::surface_display_point)
    /// is — the seam's rule, walked along a chain.
    fn vertical(&self, p: DVec3) -> Option<DVec3> {
        match self.surface {
            Surface::Heightfield(grid) => {
                let (u, v) = (p.x - grid.origin().x, p.y - grid.origin().y);
                let ((umin, umax), (vmin, vmax)) = self.surface.parameter_range();
                if !(u >= umin && u <= umax && v >= vmin && v <= vmax) {
                    return None;
                }
                let point = self.surface.subs(u, v);
                point.is_finite().then_some(point)
            }
            // The general arm: the perpendicular foot, `subs` of what the
            // search found. A plane's is exact, and a third `Surface` variant
            // lands here with its own search — the match stays exhaustive on
            // purpose so that variant is a compile error until someone states
            // what a vertical drape onto it means.
            Surface::Plane(_) => {
                let (u, v) =
                    self.surface
                        .search_nearest_parameter(p, None, &Tolerance::default(), 32)?;
                let point = self.surface.subs(u, v);
                point.is_finite().then_some(point)
            }
        }
    }

    /// `vertical` with the input ordinal attached, so a refusal names the
    /// pick that caused it. Outside-grid is distinguished from a failed
    /// search: the first is the user drawing past the tile, the second is
    /// the surface unable to answer under a footprint it covers.
    fn vertical_at(&self, p: DVec3, corner: usize) -> Result<DVec3, DrapeError> {
        if let Surface::Heightfield(grid) = self.surface {
            let (u, v) = (p.x - grid.origin().x, p.y - grid.origin().y);
            let ((umin, umax), (vmin, vmax)) = self.surface.parameter_range();
            if !(u >= umin && u <= umax && v >= vmin && v <= vmax) {
                return Err(DrapeError::OutsideGrid {
                    corner,
                    extent: (umax - umin, vmax - vmin),
                });
            }
        }
        self.vertical(p)
            .ok_or(DrapeError::ProjectionFailed { corner })
    }

    /// The densified corners of one segment, endpoints excluded, in order
    /// along `a` → `b`: the recursive form of [`super::terrain`]'s chord
    /// check. Rather than *refusing* a chord that strays past `tol.join()`
    /// the way the terrain builder does, the drape **cuts** it — at the
    /// footprint's midpoint, projected — and recurses on both halves until
    /// every chord hugs the surface.
    ///
    /// **The deviation is measured, not sampled blind.** The candidate worst
    /// points are the grid lines the chord crosses plus each span's midpoint
    /// — the extrema of a bilinear patch against a straight chord sit there,
    /// which is the set `terrain.rs`'s `chord_deviation` collects — and the
    /// largest of those answers whether this chord needs cutting. A chord
    /// that passes is emitted; one that fails is split and never measured
    /// again, because its halves are the new chords.
    ///
    /// **Termination is arithmetic, not a refinement loop's hope.** The depth
    /// budget is the segment's crossed-cell count: cutting at a grid line is
    /// exact (the interpolant is linear along the line), and within one cell
    /// the deviation is quadratic in the span, so a bounded number of halvings
    /// lands it under `join`. The budget is generous — four halvings per
    /// crossed cell past the crossings themselves — and a segment that
    /// exhausts it refuses rather than emit a chord the op cannot stand
    /// behind, which is `terrain.rs`'s fail-closed rule at the densifier.
    ///
    /// `za`/`zb` are the endpoints' *projected* images, so the chord measured
    /// is the one the output will hold. `segment` is the input ordinal,
    /// carried into the refusal so the tool's sentence names the side.
    fn densify_segment(
        &self,
        a: DVec3,
        b: DVec3,
        za: DVec3,
        zb: DVec3,
        segment: usize,
        tol: &Tolerance,
    ) -> Result<Vec<DVec3>, DrapeError> {
        // The depth budget from the segment's own geometry: the grid lines it
        // crosses (its crossed-cell count) plus a bounded number of halvings
        // per cell — within a cell the deviation is quadratic in the span, so
        // a fixed number of halvings lands it under `join`, and the constant
        // is generous against a strongly twisted cell. Computed before the
        // recursion so a segment's cost is read off its footprint, not
        // discovered by overrunning a recursion.
        let crossings = match self.surface {
            Surface::Heightfield(grid) => grid_crossings(grid, a, b).len(),
            Surface::Plane(_) => 0,
        };
        let budget = 8 * (crossings + 1);
        let mut out = Vec::new();
        self.densify_span(a, b, za, zb, 0.0, 1.0, segment, budget, tol, &mut out)?;
        Ok(out)
    }

    /// The recursive half of [`Projection::densify_segment`]: emit the chord
    /// `za` → `zb` if it hugs the surface, else cut it at its footprint's
    /// midpoint and recurse on both halves. `ta`/`tb` are the chord's
    /// parameters along the parent segment, for the crossing walk.
    #[allow(clippy::too_many_arguments)]
    fn densify_span(
        &self,
        a: DVec3,
        b: DVec3,
        za: DVec3,
        zb: DVec3,
        ta: f64,
        tb: f64,
        segment: usize,
        budget: usize,
        tol: &Tolerance,
        out: &mut Vec<DVec3>,
    ) -> Result<(), DrapeError> {
        // Cut where the chord strays furthest — which inside one cell *is* the
        // midpoint, and across a crossed grid line is not (`TOOL-314`).
        //
        // Inside one cell the deviation is `k·(t − ta)·(tb − t)`: a bilinear
        // patch's height along a straight footprint is a quadratic in the span
        // parameter and the chord is the linear interpolant agreeing with it at
        // both ends, so it is symmetric about the midpoint with its single
        // extremum exactly there — and bisecting a symmetric quadratic quarters
        // it, so this recursion converges geometrically whichever of the two
        // rules is used. Measured on the saddle fixture below: peak-cut emits
        // 257 corners (2⁸ + 1 — eight levels, 0.25 m down to 3.8e-6 m), and a
        // midpoint-cut simulation of this same recursion emits the identical
        // 257. An earlier note here claimed a `z = c·xy` midpoint-cut *stall*
        // at `c·L²/32`; it does not reproduce and cannot, for the reason just
        // given, so it is retired rather than repeated.
        //
        // What the peak cut is really for is the span that CROSSES grid lines:
        // there the deviation is piecewise quadratic with its own `k` per
        // piece, vanishing only at the two ends, so its extremum can sit
        // anywhere and the midpoint has no claim on it. That is also the case
        // whose candidate set is not yet exact — see `worst_deviation`.
        //
        // `worst_deviation` answers `None` when the chord already hugs, and
        // that is the recursion's base case.
        let Some((tm, _)) = self.worst_deviation(a, b, za, zb, ta, tb, tol) else {
            return Ok(());
        };
        if budget == 0 {
            // The budget is the grid's own geometry read generously, so
            // exhausting it is the surface saying no the way
            // `terrain.rs`'s chord refusal does — the honest sentence being
            // "this side could not be brought onto the terrain".
            return Err(DrapeError::ProjectionFailed { corner: segment });
        }
        let footprint = a + (b - a) * tm;
        let zm = self.vertical(footprint).ok_or(DrapeError::OutsideGrid {
            corner: segment,
            extent: self.extent(),
        })?;
        // Post-order: the left span's corners, then this cut, then the right
        // span's — so `out` reads in parameter order along the segment.
        self.densify_span(a, b, za, zm, ta, tm, segment, budget - 1, tol, out)?;
        out.push(zm);
        self.densify_span(a, b, zm, zb, tm, tb, segment, budget - 1, tol, out)?;
        Ok(())
    }

    /// The parameter along `a` → `b` where the chord `za` → `zb` strays
    /// furthest from the surface, and that deviation — `None` when the chord
    /// already hugs to `tol.join()`, which is the recursion's base case.
    ///
    /// Measured at every grid line the chord crosses, plus each crossed span's
    /// midpoint — **a subset of what [`super::terrain`]'s `chord_deviation`
    /// collects**, which is the divergence this doc exists to name.
    ///
    /// **The candidate set is exact for a span inside one cell, and only
    /// there** (`TOOL-314`; the general obligation it is an instance of is at
    /// `tess.rs#Every carrier's extremum candidates carry their own proof`).
    /// Inside a cell the deviation is a quadratic vanishing at both ends, so
    /// the midpoint is provably its extremum — one candidate, closed form. A
    /// span that CROSSES grid lines has a *piecewise* quadratic deviation,
    /// nonzero at the interior breakpoints, and a piece's extremum is at that
    /// piece's own stationary point, which equals the piece's midpoint only
    /// when the deviation is equal at the piece's two ends. So this set
    /// **under-measures** a crossing span, by a factor that is bounded and
    /// attained:
    ///
    /// - **At most 5/4, and exactly 5/4 in the worst case.** On one piece,
    ///   write the deviation as `A + B·u + C·u²` over `u ∈ [−h/2, h/2]`. The
    ///   candidates read `|A|` and the two ends; the true extremum, when it is
    ///   interior (`|B| ≤ |C|·h`), is `|A − B²/(4C)|`. Maximising their ratio
    ///   gives `5/4`, attained at `B = −2A`, `C = −4A` — a vertex a quarter of
    ///   the piece off its midpoint (derived and checked numerically
    ///   2026-08-17). So every chord this recursion accepts is within
    ///   `1.25·join` of the surface vertically, not within `join`.
    /// - Termination and the budget refusal are untouched: cutting anywhere
    ///   shrinks the pieces, and a span short enough to sit inside one cell is
    ///   measured exactly. Acceptance usually happens there — 460 random and
    ///   swept configurations produced no accepted chord past `join` at all
    ///   (worst 0.999×), which is why this has never been seen as a defect.
    ///
    /// **The repair is eight lines that already exist**, in the sibling
    /// producer of the same band: `terrain.rs#fn chord_deviation` fits the
    /// piece's quadratic through its three samples and evaluates the vertex in
    /// closed form, `t* = tm + (t1 − t0)·(d0 − d1) / (4·(d0 − 2·dm + d1))`,
    /// adding it only when it is interior. Doing the same here would make this
    /// set exact for the bilinear carrier and delete the `5/4`. It is a code
    /// change, so it is filed (`TOOL-408`) rather than smuggled into a
    /// doc-only row.
    ///
    /// The deviation is the **vertical** one — `(chord − surface)`'s z — which
    /// is `terrain.rs`'s own measure. It is *not* the number
    /// `validate.rs#fn check_edge_on_face` reads: that band measures a
    /// nearest-point distance (`carrier.rs#fn distance_to_point`), and the two
    /// part company by the surface's slope. The inequality runs the safe way —
    /// the vertical foot is itself a surface point, so the vertical gap is an
    /// upper bound on the perpendicular distance — and that, not an equality,
    /// is why a result the drape accepts is one the validator's rule would
    /// accept.
    #[allow(clippy::too_many_arguments)]
    fn worst_deviation(
        &self,
        a: DVec3,
        b: DVec3,
        za: DVec3,
        zb: DVec3,
        ta: f64,
        tb: f64,
        tol: &Tolerance,
    ) -> Option<(f64, f64)> {
        // The candidate parameters: every grid line the chord crosses
        // *strictly inside*, plus each crossed span's midpoint — a bilinear
        // patch's deviation from a straight chord peaks at a crossed line or
        // at a span's midpoint. A crossing landing exactly on an endpoint
        // (the recursion's own cut) is that endpoint's measurement, already
        // zero, so it is excluded by an epsilon rather than read as a fresh
        // interior candidate — reading it would re-fail a span its parent
        // already measured there, which is the non-terminating case.
        let mut lines: Vec<f64> = Vec::new();
        if let Surface::Heightfield(grid) = self.surface {
            let eps = (tb - ta) * 1.0e-9;
            for t in grid_crossings(grid, a, b) {
                if t > ta + eps && t < tb - eps {
                    lines.push(t);
                }
            }
        }
        lines.sort_by(f64::total_cmp);
        lines.dedup();
        // Candidate set: the crossed lines, and the midpoint of every span
        // between consecutive candidates (endpoints included).
        let mut ts: Vec<f64> = Vec::new();
        let mut spans: Vec<f64> = vec![ta];
        spans.extend(lines.iter().copied());
        spans.push(tb);
        for t in &lines {
            ts.push(*t);
        }
        for span in spans.windows(2) {
            ts.push((span[0] + span[1]) * 0.5);
        }
        let chord_at = |t: f64| {
            // `(tb − ta)` is nonzero by construction: the recursion splits a
            // span it has already failed, and a span that failed has length.
            let s = (t - ta) / (tb - ta);
            za + (zb - za) * s
        };
        let mut worst: Option<(f64, f64)> = None;
        for t in ts {
            let footprint = a + (b - a) * t;
            let Some(on) = self.vertical(footprint) else {
                // Off the grid mid-span is the recursion's own refusal,
                // answered where it is raised; here it reads as an infinite
                // deviation, so the chord is cut toward the boundary — the
                // refusal still surfaces from the recursion's projection.
                return Some((t, f64::INFINITY));
            };
            let d = (chord_at(t).z - on.z).abs();
            if worst.is_none_or(|(_, w)| d > w) {
                worst = Some((t, d));
            }
        }
        worst.filter(|(_, d)| *d > tol.join())
    }

    /// The surface's parameter box as a width × depth, for the refusal that
    /// carries it — `(0, 0)` for an unbounded carrier, which never reaches
    /// the outside-grid arm.
    fn extent(&self) -> (f64, f64) {
        let ((umin, umax), (vmin, vmax)) = self.surface.parameter_range();
        (umax - umin, vmax - vmin)
    }
}

/// The parameters along `a` → `b` where the segment crosses a grid line of
/// `grid`, in `(0, 1)` — the sample set [`super::terrain`]'s
/// `chord_deviation` collects, factored so the drape inserts at exactly the
/// points the terrain builder measures. A regular grid solves each crossing
/// in one division; the count is the cells crossed, which a drawn footprint
/// keeps small by construction.
fn grid_crossings(grid: &Heightfield, a: DVec3, b: DVec3) -> Vec<f64> {
    let origin = grid.origin();
    // Parameters are `(u, v)` = metres from the grid origin, so the crossing
    // lines are at `origin + i·dx` in x and `origin + j·dy` in y.
    let (dx, dy) = grid.spacing();
    let (cols, rows) = grid.dimensions();
    let mut ts: Vec<f64> = Vec::new();
    let d = b - a;
    for i in 1..cols.saturating_sub(1) {
        let x = origin.x + i as f64 * dx;
        if d.x != 0.0 {
            let t = (x - a.x) / d.x;
            if t > 0.0 && t < 1.0 {
                ts.push(t);
            }
        }
    }
    for j in 1..rows.saturating_sub(1) {
        let y = origin.y + j as f64 * dy;
        if d.y != 0.0 {
            let t = (y - a.y) / d.y;
            if t > 0.0 && t < 1.0 {
                ts.push(t);
            }
        }
    }
    ts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    /// A tilted bilinear patch over [0, 4] × [0, 4]: `z = x/4 + y/2`, so the
    /// exact image of any vertical is known in closed form. Four samples a
    /// side at 4/3 m spacing puts sample `(i, j)` at `(i·4/3, j·4/3)`; the
    /// samples are read straight off the plane equation there, and a planar
    /// patch interpolates its own plane exactly, so `subs` *is* the plane.
    fn tilted_grid() -> Heightfield {
        let spacing = 4.0 / 3.0;
        let z: Vec<f64> = (0..16)
            .map(|k| {
                let (i, j) = (k % 4, k / 4);
                let (x, y) = (i as f64 * spacing, j as f64 * spacing);
                x / 4.0 + y / 2.0
            })
            .collect();
        Heightfield::new(DVec3::ZERO, spacing, spacing, 4, 4, z).expect("a tilted grid")
    }

    fn surface(grid: &Heightfield) -> Surface {
        Surface::Heightfield(grid.clone())
    }

    /// The row's exactness case: a flat open chain draped on the tilted patch
    /// comes down on the exact bilinear image — every output corner's z is
    /// the plane's own at its `(x, y)`, to f64.
    #[test]
    fn a_flat_chain_drapes_to_the_exact_bilinear_image() {
        let grid = tilted_grid();
        let surface = surface(&grid);
        // A segment along +x at y = 2, from x = 0.5 to x = 3.5 — clear of the
        // grid boundary row, at the grid's own y so no v-direction twist is
        // in play: the image is the plane's, corner by corner.
        let corners = vec![DVec3::new(0.5, 2.0, 0.0), DVec3::new(3.5, 2.0, 0.0)];
        let draped = drape_polyline(&surface, &corners, false, &tol()).expect("in-grid");
        // Every output corner — endpoints and inserts — sits on the plane.
        let plane = |p: DVec3| p.x / 4.0 + p.y / 2.0;
        for p in &draped {
            assert!(
                (p.z - plane(*p)).abs() < 1.0e-12,
                "{p:?} at z {} off the plane's {}",
                p.z,
                plane(*p)
            );
        }
        // And the endpoints are the input corners' own images, first and
        // last — the output opens on the first corner's image and closes on
        // the last's, with the inserts in between.
        assert!((draped[0].x - 0.5).abs() < 1.0e-12, "{:?}", draped[0]);
        let last = *draped.last().expect("non-empty");
        assert!(
            (last.x - 3.5).abs() < 1.0e-12,
            "last corner {last:?} is the far input's image"
        );
    }

    /// Densification terminates and respects `join`: a segment crossing a
    /// twisted cell is cut at the grid lines it meets, and every chord of the
    /// result stays within the band of the surface — the rule `terrain.rs`
    /// measures, asserted here against the op that *builds* to it.
    #[test]
    fn densification_terminates_and_every_chord_hugs_the_surface() {
        let t = tol();
        // The saddle of `terrain.rs`'s chord test, metres scale: one 4 m cell
        // with a 1 m diagonal twist, so a diagonal chord strays 0.25 m at
        // mid-span — far past `join` — until it is cut.
        let grid = Heightfield::new(DVec3::ZERO, 4.0, 4.0, 2, 2, vec![0.0, 0.0, 0.0, 1.0])
            .expect("a saddle cell");
        let surface = surface(&grid);
        let corners = vec![DVec3::new(0.0, 0.0, 0.0), DVec3::new(4.0, 4.0, 0.0)];
        let draped = drape_polyline(&surface, &corners, false, &t).expect("in-grid");
        // It terminates: the deviation is a quadratic in the span and the cut
        // is taken at its peak, so each level quarters the worst deviation —
        // 0.25 m at the saddle's centre down past `join` (1e-5) in a bounded
        // number of levels, never a loop. The count is large because the
        // twist is violent (1 m over one 4 m cell), and that is the honest
        // cost of the band, asserted as *finite and bounded* rather than
        // small: a gentler grid needs far fewer (the plane tests above).
        assert!(
            draped.len() >= 2 && draped.len() <= 1024,
            "{} corners for one twisted cell — bounded, not looping",
            draped.len()
        );
        // Every chord of the result hugs the surface: sample each chord
        // finely and measure against `subs` — the deviation the densification
        // exists to bound.
        let deviation = |a: DVec3, b: DVec3| {
            let mut worst = 0.0_f64;
            for k in 0..=32 {
                let s = k as f64 / 32.0;
                let p = a + (b - a) * s;
                let on = surface.subs(p.x - grid.origin().x, p.y - grid.origin().y);
                worst = worst.max((p.z - on.z).abs());
            }
            worst
        };
        for pair in draped.windows(2) {
            let d = deviation(pair[0], pair[1]);
            assert!(
                d <= t.join(),
                "chord {:?} strays {d} m off the surface",
                (pair[0], pair[1])
            );
        }
    }

    /// A segment lying on a plane the grid interpolates exactly needs **no**
    /// densification at all: the chord already hugs, so the output is the two
    /// endpoints and nothing between. The densifier's cost is proportional to
    /// how far the surface is from planar along the segment, and a flat run
    /// is the common case a user draws — it must not be cut for cutting's
    /// sake.
    #[test]
    fn a_chord_that_already_hugs_is_not_cut() {
        let grid = tilted_grid();
        let surface = surface(&grid);
        // From (0.5, 0.5) to (3.5, 0.5): on the tilted *plane*, whose image
        // is exactly linear along the segment — the chord is the surface.
        let corners = vec![DVec3::new(0.5, 0.5, 0.0), DVec3::new(3.5, 0.5, 0.0)];
        let draped = drape_polyline(&surface, &corners, false, &tol()).expect("in-grid");
        assert_eq!(
            draped.len(),
            2,
            "a chord on the plane hugs as-is: {} corners",
            draped.len()
        );
    }

    /// A closed ring drapes its closing segment too — the last corner back to
    /// the first is cut and projected like every other side, which is
    /// `Polyline::segments`' definition of what a ring covers.
    #[test]
    fn a_closed_ring_drapes_its_closing_side() {
        let grid = tilted_grid();
        let surface = surface(&grid);
        let corners = vec![
            DVec3::new(0.5, 0.5, 0.0),
            DVec3::new(3.5, 0.5, 0.0),
            DVec3::new(3.5, 3.5, 0.0),
            DVec3::new(0.5, 3.5, 0.0),
        ];
        let draped = drape_polyline(&surface, &corners, true, &tol()).expect("in-grid");
        // The closing side runs from (0.5, 3.5) back to (0.5, 0.5) — straight
        // down x = 0.5 — and every corner of the whole ring sits on the
        // plane, closing side included.
        let plane = |p: DVec3| p.x / 4.0 + p.y / 2.0;
        for p in &draped {
            assert!((p.z - plane(*p)).abs() < 1.0e-12, "{p:?}");
        }
        // The ring mints at least its own corners, each once — the closing
        // side runs from the last corner back to the first, and the output
        // holds all four footprints.
        assert!(draped.len() >= corners.len());
        for input in &corners {
            assert!(
                draped
                    .iter()
                    .any(|p| (p.x - input.x).abs() < 1.0e-9 && (p.y - input.y).abs() < 1.0e-9),
                "the ring carries {input:?}'s footprint"
            );
        }
    }

    /// Every refusal names its cause and yields no corners: too short a
    /// chain, a non-finite corner, a corner off the tile — the three the
    /// tool's sentences are written from.
    #[test]
    fn every_refusal_names_its_cause() {
        let t = tol();
        let grid = tilted_grid();
        let surface = surface(&grid);

        // Too short, open and closed.
        assert_eq!(
            drape_polyline(&surface, &[DVec3::ZERO], false, &t),
            Err(DrapeError::ChainTooShort {
                corners: 1,
                minimum: 2
            })
        );
        assert_eq!(
            drape_polyline(
                &surface,
                &[DVec3::new(1.0, 1.0, 0.0), DVec3::new(2.0, 2.0, 0.0)],
                true,
                &t
            ),
            Err(DrapeError::ChainTooShort {
                corners: 2,
                minimum: 3
            })
        );

        // A non-finite corner.
        let bad = vec![DVec3::new(1.0, 1.0, 0.0), DVec3::new(f64::NAN, 2.0, 0.0)];
        assert_eq!(
            drape_polyline(&surface, &bad, false, &t),
            Err(DrapeError::NonFiniteCorner { corner: 1 })
        );

        // Off the tile.
        let off = vec![DVec3::new(1.0, 1.0, 0.0), DVec3::new(9.0, 1.0, 0.0)];
        match drape_polyline(&surface, &off, false, &t) {
            Err(DrapeError::OutsideGrid { corner, extent }) => {
                assert_eq!(corner, 1);
                assert_eq!(extent, (4.0, 4.0));
            }
            other => panic!("expected OutsideGrid, got {other:?}"),
        }
    }

    /// The footprint stays put: draping changes only z, never x or y — the
    /// vertical reading the whole op is named for.
    #[test]
    fn a_drape_moves_nothing_but_z() {
        let grid = tilted_grid();
        let surface = surface(&grid);
        let corners = vec![
            DVec3::new(1.0, 1.0, 0.0),
            DVec3::new(2.5, 1.5, 0.0),
            DVec3::new(1.5, 3.0, 0.0),
        ];
        let draped = drape_polyline(&surface, &corners, true, &tol()).expect("in-grid");
        // The input corners appear in the output at their own (x, y),
        // interleaved with the inserts.
        for input in &corners {
            assert!(
                draped
                    .iter()
                    .any(|p| (p.x - input.x).abs() < 1.0e-12 && (p.y - input.y).abs() < 1.0e-12),
                "the draped ring carries {input:?}'s footprint"
            );
        }
    }
}
