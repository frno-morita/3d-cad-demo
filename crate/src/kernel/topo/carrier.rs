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
/// `Plane::search_nearest_parameter` does not clamp. [`Heightfield`] is the one
/// exception: it is bounded by construction (a grid ends), which costs nothing
/// against this contract because projection onto it is exact for **every** model
/// point — the unbounded answers a bounded surface cannot give are `None` from
/// `search_nearest_parameter` outside the grid, never a wrong parameter.
#[derive(Clone, Debug, PartialEq)]
pub enum Surface {
    /// A plane, possibly with skew and unequal axes: a face's parameterisation
    /// is its own (see `geom/plane.rs`).
    Plane(Plane),
    /// A gridded heightfield: terrain, or any surface known as elevations on a
    /// regular grid. The second carrier D17 reserved this enum for; see
    /// [`Heightfield`] for the parameterisation contract every consumer
    /// (pcurves, winding, tessellation) relies on.
    Heightfield(Heightfield),
}

/// A regular XY grid of elevations with bilinear interpolation — the natural
/// carrier for DEM data and the shape a survey/terrain import produces (F9a).
///
/// **Parameterisation contract — `(u, v)` is `(x, y)` in metres.** A heightfield
/// face's loops are bounded by straight `Line3` edges (no other `Curve` variant
/// can be said to lie on it — see below), so every pcurve drawn on it is a
/// `Line2` whose endpoints are the edge endpoints' own `(x, y)`, and the
/// parameter-space containment and winding checks the validator runs are exact
/// by construction: the linear interpolant through the edge's own endpoints
/// crosses no grid line between two corners the pcurve did not also cross. That
/// is what lets `check_loop_winding` trust the pcurve ring for this carrier
/// exactly the way the roadmap comment there anticipated.
///
/// **What "exact" means here, and what it does not.** `subs` is the exact
/// bilinear interpolant of the four corner samples — deterministic, f64, no
/// iteration — and `normal` is the exact cross product of the bilinear patch's
/// partials. `search_nearest_parameter` is exact for a **vertical** displacement
/// (it inverts `z = z(x, y)` by reading the interpolant at the point's own
/// `(x, y)`), which is the projection terrain actually asks for. For a general
/// lateral point the answer is nearest within one grid cell, *not* the exact
/// perpendicular foot — consumers that measure against `Tolerance::join`
/// (`check_edge_on_face`) are unaffected because edges and pcurves on a
/// heightfield are built to lie on it exactly; a caller that needs the
/// perpendicular foot to sub-cell accuracy is picking (`2.0`), and that
/// refinement is the follow-up this row leaves room for.
///
/// **Y is row-major and u grows with x.** `elevation(i, j)` lives at
/// `origin + (i·Δx, j·Δy, z)`, stored row-major over `j`. The surface normal
/// points generally **up** (the cross of the x- and y-partials has a positive z
/// component wherever `Δx·Δy > 0`, which `new` requires) — terrain reads
/// naturally as a top face with `Orientation::Forward`.
///
/// **Only `Line3` edges lie on it.** A bilinear patch contains no circular arc
/// and no general curve; `Curve::Line` chords between two points *on* the
/// surface stay on it only along grid lines and diagonals of planar quads — but
/// `check_edge_on_face` measures the edge against the surface within
/// `Tolerance::join`, so the contract a builder must meet is simply that its
/// boundary chords hug the surface to that band (a survey boundary resampled to
/// the grid does; F9b owns that import rule). Nothing here enforces it: it is
/// the validator's job, which is where the refusal already lives.
///
/// **Extension left room for (D12).** A smooth (B-spline/NURBS) terrain surface
/// arrives as a third `Surface` variant beside this one — the enum absorbs it
/// additively — and a pcurve form beyond `Line2` arrives in [`PCurve`] the same
/// way. Neither touches this variant's contract.
#[derive(Clone, Debug, PartialEq)]
pub struct Heightfield {
    /// South-west corner of cell `(0, 0)` — the point `(u, v) = (0, 0)` maps to
    /// at elevation `elevation(0, 0)`.
    origin: DVec3,
    /// Column spacing in metres, strictly positive.
    dx: f64,
    /// Row spacing in metres, strictly positive.
    dy: f64,
    /// Number of sample columns; `cols >= 2`.
    cols: usize,
    /// Number of sample rows; `rows >= 2`.
    rows: usize,
    /// Elevations, row-major: `z[j * cols + i]` is the height at `(i, j)`.
    z: Vec<f64>,
}

impl Heightfield {
    /// A `cols × rows` grid of elevations `z` (row-major, `z.len() ==
    /// cols * rows`), south-west corner at `origin`, cell size `(dx, dy)`.
    ///
    /// `None` — never a panic — for a grid that cannot span a surface: fewer
    /// than two samples in either direction, a non-positive or non-finite cell
    /// size, a wrong-length or non-finite elevation list. This is the checked
    /// constructor invariant 4's spirit wants at a geometry boundary: a
    /// heightfield that exists always evaluates finitely.
    pub fn new(
        origin: DVec3,
        dx: f64,
        dy: f64,
        cols: usize,
        rows: usize,
        z: Vec<f64>,
    ) -> Option<Self> {
        if cols < 2 || rows < 2 || z.len() != cols * rows {
            return None;
        }
        if !(dx.is_finite() && dy.is_finite() && dx > 0.0 && dy > 0.0 && origin.is_finite()) {
            return None;
        }
        if z.iter().any(|h| !h.is_finite()) {
            return None;
        }
        Some(Self {
            origin,
            dx,
            dy,
            cols,
            rows,
            z,
        })
    }

    /// South-west corner of the grid.
    pub const fn origin(&self) -> DVec3 {
        self.origin
    }

    /// Cell size in metres, `(dx, dy)`.
    pub fn spacing(&self) -> (f64, f64) {
        (self.dx, self.dy)
    }

    /// Grid dimensions, `(cols, rows)` — sample counts, not cell counts.
    pub fn dimensions(&self) -> (usize, usize) {
        (self.cols, self.rows)
    }

    /// The elevations, row-major. Borrowed, not copied: a Stockholm tile is
    /// megabytes and tessellation reads it twice.
    pub fn elevations(&self) -> &[f64] {
        &self.z
    }

    /// `x` extent in metres: `(cols - 1) · dx`, so the u range is `[0, width]`.
    fn width(&self) -> f64 {
        (self.cols - 1) as f64 * self.dx
    }

    /// `y` extent in metres.
    fn depth(&self) -> f64 {
        (self.rows - 1) as f64 * self.dy
    }

    /// Sampled elevation at grid index `(i, j)`, unchecked — the callers below
    /// clamp their indices from a clamped `t`, so an out-of-range index here is
    /// a bug in this module, not in the input.
    fn sample(&self, i: usize, j: usize) -> f64 {
        self.z[j * self.cols + i]
    }

    /// The bilinear cell under `(u, v)`, as fractional grid coordinates
    /// `(tx, ty) ∈ [0, 1]²` and the index `(i, j)` of its south-west sample.
    ///
    /// `(u, v)` is clamped into the grid first, so the boundary row/column is
    /// what an out-of-range query sees — the surface is its grid, and extending
    /// it by extrapolation would invent terrain nobody measured.
    fn cell(&self, u: f64, v: f64) -> (usize, usize, f64, f64) {
        let gx = (u / self.dx).clamp(0.0, (self.cols - 1) as f64);
        let gy = (v / self.dy).clamp(0.0, (self.rows - 1) as f64);
        // `min(cols-2)`: at the far edge the fractional part is 0 and the cell
        // is the last one, so `i + 1` never reads past the grid.
        let i = (gx.floor() as usize).min(self.cols - 2);
        let j = (gy.floor() as usize).min(self.rows - 2);
        (i, j, gx - i as f64, gy - j as f64)
    }

    /// Elevation of the interpolated surface at `(u, v)`, clamped to the grid.
    fn height(&self, u: f64, v: f64) -> f64 {
        let (i, j, tx, ty) = self.cell(u, v);
        let (z00, z10) = (self.sample(i, j), self.sample(i + 1, j));
        let (z01, z11) = (self.sample(i, j + 1), self.sample(i + 1, j + 1));
        let south = z00 + (z10 - z00) * tx;
        let north = z01 + (z11 - z01) * tx;
        south + (north - south) * ty
    }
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
            // `Heightfield::new` refuses every degenerate shape at construction
            // (two samples a side, positive spacing), so an existing one is not.
            Self::Heightfield(_) => false,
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
            // A general affine maps a heightfield to something no variant holds:
            // any rotation, shear or non-uniform scale turns the regular grid
            // into an irregular one or the elevations into a direction that is
            // not the grid's own, and a translated/scaled-vertically one is the
            // *only* survivor. Refusing everything today is the direction the
            // enum's docs reserve (accepting later is additive); the day a move
            // of terrain is wanted, that row lands the rigid-motion arm and the
            // measurement that says the grid survived.
            Self::Heightfield(_) => None,
        }
    }
}

impl ParametricSurface for Surface {
    type Point = DVec3;
    type Vector = DVec3;

    fn subs(&self, u: f64, v: f64) -> DVec3 {
        match self {
            Self::Plane(plane) => plane.subs(u, v),
            Self::Heightfield(grid) => {
                DVec3::new(grid.origin.x + u, grid.origin.y + v, grid.height(u, v))
            }
        }
    }

    fn uder(&self, u: f64, v: f64) -> DVec3 {
        match self {
            Self::Plane(plane) => plane.uder(u, v),
            Self::Heightfield(grid) => {
                let (i, j, _tx, ty) = grid.cell(u, v);
                let dzdx = (1.0 - ty) * (grid.sample(i + 1, j) - grid.sample(i, j))
                    + ty * (grid.sample(i + 1, j + 1) - grid.sample(i, j + 1));
                DVec3::new(1.0, 0.0, dzdx / grid.dx)
            }
        }
    }

    fn vder(&self, u: f64, v: f64) -> DVec3 {
        match self {
            Self::Plane(plane) => plane.vder(u, v),
            Self::Heightfield(grid) => {
                let (i, j, tx, _ty) = grid.cell(u, v);
                let dzdy = (1.0 - tx) * (grid.sample(i, j + 1) - grid.sample(i, j))
                    + tx * (grid.sample(i + 1, j + 1) - grid.sample(i + 1, j));
                DVec3::new(0.0, 1.0, dzdy / grid.dy)
            }
        }
    }

    fn uuder(&self, u: f64, v: f64) -> DVec3 {
        match self {
            Self::Plane(plane) => plane.uuder(u, v),
            // Bilinear is linear in each parameter within a cell, so the pure
            // second partials vanish and the mixed one is the cell's twist.
            Self::Heightfield(_) => DVec3::ZERO,
        }
    }

    fn uvder(&self, u: f64, v: f64) -> DVec3 {
        match self {
            Self::Plane(plane) => plane.uvder(u, v),
            Self::Heightfield(grid) => {
                let (i, j, _tx, _ty) = grid.cell(u, v);
                let twist = grid.sample(i, j) - grid.sample(i + 1, j) - grid.sample(i, j + 1)
                    + grid.sample(i + 1, j + 1);
                DVec3::new(0.0, 0.0, twist / (grid.dx * grid.dy))
            }
        }
    }

    fn vvder(&self, u: f64, v: f64) -> DVec3 {
        match self {
            Self::Plane(plane) => plane.vvder(u, v),
            Self::Heightfield(_) => DVec3::ZERO,
        }
    }

    fn normal(&self, u: f64, v: f64) -> DVec3 {
        match self {
            Self::Plane(plane) => plane.normal(u, v),
            // The exact bilinear normal `(-dz/dx, -dz/dy, 1)`, normalised —
            // `vder × uder`, which is `-(uder × vder)` = `(-dz/dx, -dz/dy, 1)`
            // here — following the trait's cross-of-partials rule (what `Plane`
            // does) so a face's sense flag means the same thing on every
            // variant. It never degenerates: its z component is 1 before
            // normalisation, which is also what "a heightfield reads as a top
            // face" rests on.
            Self::Heightfield(grid) => {
                let (i, j, tx, ty) = grid.cell(u, v);
                let dzdx = ((1.0 - ty) * (grid.sample(i + 1, j) - grid.sample(i, j))
                    + ty * (grid.sample(i + 1, j + 1) - grid.sample(i, j + 1)))
                    / grid.dx;
                let dzdy = ((1.0 - tx) * (grid.sample(i, j + 1) - grid.sample(i, j))
                    + tx * (grid.sample(i + 1, j + 1) - grid.sample(i + 1, j)))
                    / grid.dy;
                DVec3::new(-dzdx, -dzdy, 1.0).normalize_or(DVec3::Z)
            }
        }
    }

    fn parameter_range(&self) -> ((f64, f64), (f64, f64)) {
        match self {
            Self::Plane(plane) => plane.parameter_range(),
            Self::Heightfield(grid) => ((0.0, grid.width()), (0.0, grid.depth())),
        }
    }
}

impl Invertible for Surface {
    fn invert(&mut self) {
        match self {
            Self::Plane(plane) => plane.invert(),
            // A heightfield's normal is a derived property of the grid, not
            // stored state, so there is nothing to flip — the *face's* sense
            // flag is what reverses a heightfield face, exactly as it does for
            // a shared plane. (A stored negated copy would double the grid.)
            Self::Heightfield(_) => {}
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
            Self::Heightfield(grid) => {
                if !point.is_finite() {
                    return None;
                }
                let (u, v) = (point.x - grid.origin.x, point.y - grid.origin.y);
                // Outside the grid the nearest *surface* point is undetermined:
                // the surface is its grid, and clamping here would validate a
                // loop drawn past the terrain's edge as lying on the boundary
                // row — a silent acceptance, where `None` is the validator's
                // explicit `UndeterminedProjection`.
                (u >= 0.0 && u <= grid.width() && v >= 0.0 && v <= grid.depth()).then_some((u, v))
            }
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

    /// A saddle grid: `z = (x/4)(y/3)` on a 4 m × 3 m cell, which interpolates
    /// exactly (a bilinear patch reproduces a bilinear function) and twists, so
    /// the mixed derivative is nonzero and the two pure second partials vanish.
    fn saddle() -> Heightfield {
        // Row-major over y: z[j*2+i] = (i*4)(j*3)/12 at spacing (4, 3).
        Heightfield::new(DVec3::ZERO, 4.0, 3.0, 2, 2, vec![0.0, 0.0, 0.0, 1.0])
            .expect("a 2x2 saddle is a grid")
    }

    /// The constructor's refusal list is the whole "a heightfield always
    /// evaluates finitely" contract: a grid that exists spans two dimensions
    /// and holds only finite samples.
    #[test]
    fn a_heightfield_refuses_every_shape_that_cannot_span_a_surface() {
        let good = vec![0.0; 4];
        assert!(Heightfield::new(DVec3::ZERO, 1.0, 1.0, 1, 2, good.clone()).is_none());
        assert!(Heightfield::new(DVec3::ZERO, 1.0, 1.0, 2, 1, good.clone()).is_none());
        assert!(Heightfield::new(DVec3::ZERO, 1.0, 1.0, 2, 2, vec![0.0; 3]).is_none());
        assert!(Heightfield::new(DVec3::ZERO, 0.0, 1.0, 2, 2, good.clone()).is_none());
        assert!(Heightfield::new(DVec3::ZERO, -1.0, 1.0, 2, 2, good.clone()).is_none());
        assert!(Heightfield::new(DVec3::ZERO, f64::NAN, 1.0, 2, 2, good.clone()).is_none());
        assert!(
            Heightfield::new(DVec3::new(f64::NAN, 0.0, 0.0), 1.0, 1.0, 2, 2, good.clone())
                .is_none()
        );
        let mut nan = good.clone();
        nan[2] = f64::NAN;
        assert!(Heightfield::new(DVec3::ZERO, 1.0, 1.0, 2, 2, nan).is_none());
        assert!(Heightfield::new(DVec3::ZERO, 1.0, 1.0, 2, 2, good).is_some());
    }

    /// `(u, v)` **is** `(x, y)` in metres — the contract every pcurve on this
    /// carrier rests on — and evaluation is the exact bilinear interpolant:
    /// corners reproduce their samples, the saddle's midpoint is the mean of
    /// the four corners (0.25), and the parameter box is the grid's own extent.
    #[test]
    fn a_heightfield_evaluates_its_grid_exactly() {
        let t = tol();
        let grid = Surface::Heightfield(saddle());
        assert_eq!(grid.subs(0.0, 0.0), DVec3::ZERO);
        assert_eq!(grid.subs(4.0, 0.0), DVec3::new(4.0, 0.0, 0.0));
        assert_eq!(grid.subs(0.0, 3.0), DVec3::new(0.0, 3.0, 0.0));
        assert_eq!(grid.subs(4.0, 3.0), DVec3::new(4.0, 3.0, 1.0));
        assert_eq!(grid.subs(2.0, 1.5), DVec3::new(2.0, 1.5, 0.25));
        // z = xy/12 evaluated off-node: (1·1)/12 at (1, 1) is not a sample.
        assert!((grid.subs(1.0, 1.0).z - 1.0 / 12.0).abs() < 1e-15);
        assert_eq!(grid.parameter_range(), ((0.0, 4.0), (0.0, 3.0)));
        assert!(!grid.is_degenerate(&t));

        // Out-of-range queries see the boundary row's *elevation* at their own
        // (x, y) — the surface is its grid, and extrapolating a height would
        // invent terrain nobody measured. Projection refuses the same query
        // laterally (see the next test), so the only way to hold one of these
        // parameters is to have produced it deliberately.
        // (-1, 9) clamps to the grid's north-west corner, whose sample is 0.
        assert_eq!(grid.subs(-1.0, 9.0), DVec3::new(-1.0, 9.0, 0.0));
        assert_eq!(grid.subs(9.0, 9.0), DVec3::new(9.0, 9.0, 1.0));
    }

    /// The saddle's derivatives are analytic: `dz/dx = y/12`, `dz/dy = x/12`,
    /// a constant twist of 1/12, and zero pure second partials. The normal is
    /// `(-dz/dx, -dz/dy, 1)` normalised — exactly the trait's `uder × vder`
    /// rule, and always pointing up, which is what a top face's Forward sense
    /// reads as.
    #[test]
    fn a_heightfields_derivatives_are_the_bilinear_ones() {
        let grid = Surface::Heightfield(saddle());
        let at = |x: f64, y: f64| {
            assert!(
                (grid.uder(x, y).z - y / 12.0).abs() < 1e-15,
                "dz/dx at {x},{y}"
            );
            assert!(
                (grid.vder(x, y).z - x / 12.0).abs() < 1e-15,
                "dz/dy at {x},{y}"
            );
            assert_eq!(grid.uder(x, y).truncate(), DVec3::X.truncate());
            assert_eq!(grid.vder(x, y).truncate(), DVec3::Y.truncate());
            assert!((grid.uvder(x, y).z - 1.0 / 12.0).abs() < 1e-15);
            assert_eq!(grid.uuder(x, y), DVec3::ZERO);
            assert_eq!(grid.vvder(x, y), DVec3::ZERO);

            let expected = DVec3::new(-y / 12.0, -x / 12.0, 1.0).normalize();
            assert!((grid.normal(x, y) - expected).length() < 1e-15);
            assert!(grid.normal(x, y).z > 0.0, "the normal always points up");
        };
        at(0.0, 0.0);
        at(2.0, 1.5);
        at(4.0, 3.0);

        // A flat grid has the constant plane normal +Z everywhere.
        let flat = Surface::Heightfield(
            Heightfield::new(DVec3::ZERO, 1.0, 1.0, 3, 3, vec![2.0; 9]).expect("flat"),
        );
        assert_eq!(flat.normal(0.7, 1.3), DVec3::Z);
    }

    /// Projection inverts evaluation along the **vertical** — terrain's own
    /// question — and refuses laterally outside the grid rather than clamping:
    /// a loop drawn past the terrain's edge must be the validator's explicit
    /// `UndeterminedProjection`, never a silent ride along the boundary row.
    #[test]
    fn a_heightfield_projects_vertically_and_refuses_laterally_outside() {
        let t = tol();
        let grid = Surface::Heightfield(saddle());
        let lifted = grid.subs(1.0, 2.0) + DVec3::Z * 5.0;
        let (u, v) = grid
            .search_nearest_parameter(lifted, None, &t, 32)
            .expect("a vertical projection converges");
        assert!((u - 1.0).abs() < 1e-12 && (v - 2.0).abs() < 1e-12);
        assert!((grid.distance_to_point(lifted, &t).expect("finite") - 5.0).abs() < 1e-12);

        assert!(grid
            .search_nearest_parameter(DVec3::new(-0.1, 1.0, 0.0), None, &t, 32)
            .is_none());
        assert!(grid
            .search_nearest_parameter(DVec3::new(1.0, 3.1, 0.0), None, &t, 32)
            .is_none());
        assert!(grid
            .search_nearest_parameter(DVec3::new(f64::NAN, 0.0, 0.0), None, &t, 32)
            .is_none());
        assert!(grid
            .distance_to_point(DVec3::new(9.0, 1.0, 0.0), &t)
            .is_none());
    }

    /// Inversion is a no-op on the grid — the normal is derived, not stored, so
    /// there is no stored sense to flip. A heightfield face reverses through the
    /// face's own orientation flag, like a shared plane does.
    #[test]
    fn inverting_a_heightfield_changes_nothing_stored() {
        let grid = Surface::Heightfield(saddle());
        assert_eq!(grid, grid.inverse());
        assert_ne!(grid, plane());
    }
}
