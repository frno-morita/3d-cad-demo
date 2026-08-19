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
use std::sync::Arc as SharedArc;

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
///
/// **The periodic-surface seam convention (TOOL-440, decided 2026-08-19 ahead
/// of the first `Cylinder` variant).** A face on a surface periodic in `u`
/// (cylinder, cone, later torus) is **one** face whose outer loop wraps the
/// period, never two half-faces split at the seam. The loop meets the seam in
/// exactly one **seam edge** whose two uses — one in this loop, one in the
/// same or an adjacent loop — carry pcurves a full period apart in `u` (the
/// seam-edge convention every mature B-rep kernel shares; splitting the face
/// into half-patches was considered and refused, because it floods every
/// consumer with synthetic faces, edges and vertices that exist in no user's
/// model). That is the shape `EdgeUse::pcurve` was built for: the slot lives
/// on the *use*, not the edge (`entity.rs` decision 1), precisely because one
/// edge's two faces can need two images — and here, because one edge's two
/// *sides* need two images one period apart. The counts this pins are
/// recorded at [`Surface::Cylinder`]'s eventual arrival and asserted today in
/// `validate.rs`'s closed-cylinder fixtures: a full-period cylinder tube
/// closed by two caps is **V 2, E 3, F 3, R 0, chi 2, genus 0** — the seam
/// edge contributes one edge and no vertex, and the caps' outer loops run
/// base seam-vertex → base rim edge → base seam-vertex → seam edge → top rim
/// edge → top seam-vertex → seam edge. A consumer that cannot walk the wrap
/// (the winding and containment 2D walks among them) unwraps the ring by the
/// pcurve pair rather than splitting anything. What is **not** licensed by
/// this paragraph: the variant itself, its `PCurve::Arc` partner (TOOL-478's
/// head), and any seam vertex shared by more than two faces (a cone's apex
/// is a degenerate pole, refused when it arrives rather than generalised
/// here).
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
/// (the vertical seed inverts `z = z(x, y)` by reading the interpolant at the
/// point's own `(x, y)`), which is the projection terrain actually asks for, and
/// exact to `Tolerance::linear` for a **general lateral** point: the seed is
/// refined by Newton's method for the perpendicular foot of the bilinear patch
/// it lands in, bounded by that cell, which is the projection picking (`2.0`)
/// asks for. Two qualifications stand. The foot is the *local* nearest within
/// the seeded cell: an extreme lateral displacement can have its true nearest
/// point in a far cell, a global nearest-neighbour search no surface in this
/// module attempts and picking never needs (a mesh hit seeds the right cell).
/// And a refinement that cannot certify one significant digit of progress —
/// f64 resolution at the site scale (D8's ~1e4 m bound) is ~2e-12 m — reports
/// `None` rather than return a parameter it cannot stand behind; consumers that
/// measure against `Tolerance::join` (`check_edge_on_face`) are unaffected
/// either way, because edges and pcurves on a heightfield are built to lie on
/// it exactly.
///
/// **Y is row-major and u grows with x.** `elevation(i, j)` lives at
/// `origin + (i·Δx, j·Δy, z)`, stored row-major over `j`. The surface normal
/// points generally **up** (the cross of the x- and y-partials has a positive z
/// component wherever `Δx·Δy > 0`, which `new` requires) — terrain reads
/// naturally as a top face with `Orientation::Forward`.
///
/// **Samples are absolute z (TOOL-154).** `elevation(i, j)` *is* the model-space
/// z of its sample — never an offset to add `origin.z` to. `subs` returns a
/// sample's stored value as the point's z, the validator's on-surface checks
/// measure against that, and every consumer (tessellation, the volume fan,
/// `shell_origin`, the terrain op) reads the grid the same way. `origin`'s z
/// is then nothing but the anchor `try_transform_grid` re-anchors under a
/// rigid motion — `subs(0, 0)`'s z stays `elevation(0, 0)`, and a correct
/// `origin.z` *follows* from that rather than contributing to it. The
/// convention is stated here once, at the type; consumers point at this
/// paragraph rather than restate it, so there is exactly one meaning to keep.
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
    ///
    /// **Shared, not owned** (`TOOL-242`). Behind an [`Arc`](SharedArc) so a
    /// `Clone` shares the buffer instead of copying it: the undo ring clones
    /// the whole [`Topology`](super::topology::Topology) per record, and a
    /// terrain-scale grid is the one payload whose deep copy dwarfs the rest
    /// of the snapshot. Sharing is **copy-on-write** — this type exposes the
    /// grid only by reference (`elevations`, `sample`), and the one producer
    /// of a changed grid, `try_transform_grid`, builds a fresh `Vec`. So an
    /// unchanged grid costs one allocation no matter how many snapshots hold
    /// it, and a changed one is a new buffer that shares nothing. `PartialEq`
    /// still compares the samples (an `Arc`'s equality dereferences), so two
    /// equal grids compare equal whether or not they share storage.
    z: SharedArc<Vec<f64>>,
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
            z: SharedArc::new(z),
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

    /// Bytes the elevation grid occupies: `cols · rows · 8`.
    ///
    /// The unit the undo ring's terrain budget (`TOOL-242`) is stated in.
    /// Because the grid is shared behind an [`Arc`](SharedArc), this is the
    /// cost of a grid counted **once** — the number a `History` of clones
    /// holds only if every record's grid is distinct. The ring's accounting
    /// (`crate::command::history`) uses it per distinct grid, not per record.
    pub fn elevation_bytes(&self) -> usize {
        self.z.len() * std::mem::size_of::<f64>()
    }

    /// A stable identity for the shared elevation buffer, for the ring's
    /// "how many *distinct* grids does this set of snapshots hold" count.
    /// Two clones of one grid answer the same pointer; two grids built
    /// separately answer differently. Not an address to dereference — a
    /// dedup key, meaningful only for equality against another
    /// `grid_identity`.
    pub(crate) fn grid_identity(&self) -> usize {
        SharedArc::as_ptr(&self.z) as usize
    }

    /// `x` extent in metres: `(cols - 1) · dx`, so the u range is `[0, width]`.
    ///
    /// `pub(super)` for [`GridRemap`]'s re-parameterisation arithmetic
    /// (`TOOL-427`), which is stated in the source's and the image's extents.
    pub(super) fn width(&self) -> f64 {
        (self.cols - 1) as f64 * self.dx
    }

    /// `y` extent in metres.
    pub(super) fn depth(&self) -> f64 {
        (self.rows - 1) as f64 * self.dy
    }

    /// Sampled elevation at grid index `(i, j)`, unchecked — the callers below
    /// clamp their indices from a clamped `t`, so an out-of-range index here is
    /// a bug in this module, not in the input.
    fn sample(&self, i: usize, j: usize) -> f64 {
        self.z[j * self.cols + i]
    }

    /// The sample at grid index `(i, j)` as a model-space point: its grid
    /// position at its elevation, **without** the render-origin narrowing
    /// the display walk applies (`TOOL-226`).
    ///
    /// The grid pick walk ([`crate::pick::ray_heightfield_grid`]) runs in
    /// model space — testing the *same* strided bilinear patches the uploaded
    /// mesh draws, but read straight off this grid so the retained pick copy
    /// (`PickMesh`'s `24·V + 12·T` over the kept walk) is never built for a
    /// heightfield at all. Reading samples in model space is also what keeps
    /// the walk exact at site scale: the f64 grid positions never take the
    /// f32 quantisation the vertex buffer carries.
    pub fn world_sample(&self, i: usize, j: usize) -> DVec3 {
        DVec3::new(
            self.origin.x + i as f64 * self.dx,
            self.origin.y + j as f64 * self.dy,
            self.sample(i, j),
        )
    }

    /// The kept-sample index lists of a display stride walk
    /// (`TOOL-182`'s rule, restated where the grid pick walk can read it
    /// without a tessellator): every `stride`-th index, the far edge always
    /// kept so the walked extent is the grid's own.
    ///
    /// The lists are returned rather than the walk itself so the caller —
    /// the DDA pick walk, which needs the *grid* indices a crossed kept cell
    /// spans — never re-derives a position from a walk slot.
    pub fn sample_indices(&self, stride: usize) -> (Vec<usize>, Vec<usize>) {
        let mut kept_i: Vec<usize> = (0..self.cols).step_by(stride.max(1)).collect();
        if kept_i.last().copied() != Some(self.cols - 1) {
            kept_i.push(self.cols - 1);
        }
        let mut kept_j: Vec<usize> = (0..self.rows).step_by(stride.max(1)).collect();
        if kept_j.last().copied() != Some(self.rows - 1) {
            kept_j.push(self.rows - 1);
        }
        (kept_i, kept_j)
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

    /// The grid under a rigid motion, or `None` when `trans` is not one —
    /// the `Surface::try_transform` arm above states which maps qualify and
    /// why. The work is re-anchoring, not resampling. With `tx` the unit
    /// image of the grid's X axis (`Mx` normalised, one of `±X, ±Y`):
    ///
    /// - the new origin is the image of the sample whose *indices* stay
    ///   `(0, 0)` — the corner the senses select (`ci`/`ri` below), handed
    ///   to `transform_point3` **at its elevation**, so the returned
    ///   `origin.z` has the corner's elevation, the vertical scale and any
    ///   Z translation already in it;
    /// - the new spacing is `sxy·(dx, dy)` and the elevations
    ///   `origin.z + sz·(z − z_corner)`, transposed when `M` swaps the grid's
    ///   axes. The samples are absolute z values (the [`Heightfield`] type's
    ///   contract), so the corner sample's own height must come out of every
    ///   scaled sample and go back in through `origin.z`; scaling `z` raw
    ///   would drop the base elevation and the translation with it.
    ///
    /// Every quantity is exact given `M`: `sxy` is a column length, the axis
    /// choice and the corner selection are sign bits, and the re-anchored
    /// grid reproduces `trans.transform_point3` of every sample to rounding —
    /// the invariant the test below asserts. The column test itself is
    /// tolerant and mirrors [`Arc::try_transform`]'s `similarity_scale`:
    /// perpendicularity is angular (`|cos θ|` against `angular()`), the
    /// two XY columns' *ratio* is dimensionless (`|sx/sy − 1|` against
    /// `linear()` — comparing scale factors against metres would be a
    /// category error), and the zeros the shape demands are absolute
    /// (`near_zero` per component: a model-bounded quantity, like a
    /// coordinate, is what `linear` is defined on).
    fn try_transform_grid(&self, trans: DAffine3, tol: &Tolerance) -> Option<Self> {
        let m = trans.matrix3;
        let (x, y, zc) = (m.x_axis, m.y_axis, m.z_axis);
        let (sx, sy, sz) = (x.length(), y.length(), zc.z);
        if !(sx.is_finite() && sy.is_finite() && sz.is_finite() && sx > 0.0 && sy > 0.0 && sz > 0.0)
        {
            return None;
        }
        // Columns perpendicular, X and Y horizontal, Z untouched laterally,
        // and the two horizontal scales equal — `M = sxy·Rz ⊕ sz`, nothing
        // else.
        if !tol.near_zero(x.z)
            || !tol.near_zero(y.z)
            || !tol.near_zero(zc.x)
            || !tol.near_zero(zc.y)
        {
            return None;
        }
        if (x.dot(y) / (sx * sy)).abs() > tol.angular() {
            return None;
        }
        if (sx / sy - 1.0).abs() > tol.linear() {
            return None;
        }
        // Snap the axis choice: at `linear` the unit X column must already
        // *be* an axis, so this refuses nothing the tests above passed — it
        // keeps the signs below exact bits rather than residues like sin(π).
        let tx = x / sx;
        let swapped = if tol.near_zero(tx.x.abs() - 1.0) && tol.near_zero(tx.y) {
            false
        } else if tol.near_zero(tx.y.abs() - 1.0) && tol.near_zero(tx.x) {
            true
        } else {
            return None;
        };
        // `ty` needs no snap of its own: perpendicularity plus `tx`'s snap
        // already pins it to the other axis, so its signs below are exact.
        let ty = y / sy;
        let (cols, rows) = (self.cols, self.rows);
        // The corner whose image is the new south-west corner, and the
        // senses the image walks the source in. With `tx` the unit image of
        // the grid's X axis: unswapped, the image walks the source's columns
        // in `tx.x`'s sense and its rows in `ty.y`'s. Swapped, the roles
        // cross: the image's rows walk the source's columns in `tx.y`'s own
        // sense (so `ci` sits at the end `di` walks away from), and its
        // columns walk the source's rows in the opposite one — a quarter
        // turn is a transpose with one sense flipped, which is what keeps
        // the image's normal up.
        let (ci, ri, di, dj) = if swapped {
            (
                if tx.y > 0.0 { 0 } else { cols - 1 },
                if tx.y > 0.0 { rows - 1 } else { 0 },
                if tx.y > 0.0 { 1isize } else { -1isize },
                if tx.y > 0.0 { -1isize } else { 1isize },
            )
        } else {
            (
                if tx.x < 0.0 { cols - 1 } else { 0 },
                if ty.y < 0.0 { rows - 1 } else { 0 },
                if tx.x < 0.0 { -1isize } else { 1isize },
                if ty.y < 0.0 { -1isize } else { 1isize },
            )
        };
        let anchor = DVec3::new(
            self.origin.x + ci as f64 * self.dx,
            self.origin.y + ri as f64 * self.dy,
            self.sample(ci, ri),
        );
        let origin = trans.transform_point3(anchor);
        let z0 = self.sample(ci, ri);
        let mut z = Vec::with_capacity(self.z.len());
        let (ocols, orows) = if swapped { (rows, cols) } else { (cols, rows) };
        for j in 0..orows {
            for i in 0..ocols {
                // Swapped, the roles cross: the image's row index walks the
                // source's columns in `di`'s sense and its column index
                // walks the source's rows in `dj`'s.
                let (si, sj) = if swapped {
                    (
                        (ci as isize + di * j as isize) as usize,
                        (ri as isize + dj * i as isize) as usize,
                    )
                } else {
                    (
                        (ci as isize + di * i as isize) as usize,
                        (ri as isize + dj * j as isize) as usize,
                    )
                };
                z.push(origin.z + sz * (self.sample(si, sj) - z0));
            }
        }
        let (ndx, ndy) = if swapped {
            (sx * self.dy, sx * self.dx)
        } else {
            (sx * self.dx, sx * self.dy)
        };
        Self::new(origin, ndx, ndy, ocols, orows, z)
    }

    /// How a pcurve drawn on this grid re-parameterises onto the grid's
    /// image under `trans`, or `None` where [`Self::try_transform_grid`]
    /// refuses — one column analysis, and this is its second consumer
    /// (`TOOL-427`).
    ///
    /// A heightfield's parameterisation is origin-anchored, so it is
    /// preserved under the motions that keep both grid senses (translation,
    /// vertical scale) and **not** under the re-anchoring ones (the axis
    /// flips and the transposing quarter turns): the image assigns `(u, v)`
    /// to a different source parameter. A pcurve copied verbatim under those
    /// motions stops tracing the edge's image — measured 2026-08-17 as
    /// `PCurveOffEdge` 1.0–2.3 m on every top edge of a quarter-turned
    /// terrain solid. The returned [`GridRemap`] is the exact
    /// re-parameterisation, derived from the same axis snap and corner
    /// selection the re-anchoring above performs, so the two cannot
    /// disagree: with `W`, `D` the source extents and `W'`, `D'` the
    /// image's, `moved.subs(u', v') == trans(source.subs(u, v))` holds
    /// exactly when `(u', v') = remap.apply(u, v)`.
    pub fn grid_remap(&self, trans: DAffine3, tol: &Tolerance) -> Option<GridRemap> {
        let m = trans.matrix3;
        let (x, y, zc) = (m.x_axis, m.y_axis, m.z_axis);
        let (sx, sy, sz) = (x.length(), y.length(), zc.z);
        if !(sx.is_finite() && sy.is_finite() && sz.is_finite() && sx > 0.0 && sy > 0.0 && sz > 0.0)
        {
            return None;
        }
        // The same column shape `try_transform_grid` demands, in the same
        // order: `M = sxy·Rz ⊕ sz`, nothing else.
        if !tol.near_zero(x.z)
            || !tol.near_zero(y.z)
            || !tol.near_zero(zc.x)
            || !tol.near_zero(zc.y)
        {
            return None;
        }
        if (x.dot(y) / (sx * sy)).abs() > tol.angular() {
            return None;
        }
        if (sx / sy - 1.0).abs() > tol.linear() {
            return None;
        }
        let tx = x / sx;
        let swapped = if tol.near_zero(tx.x.abs() - 1.0) && tol.near_zero(tx.y) {
            false
        } else if tol.near_zero(tx.y.abs() - 1.0) && tol.near_zero(tx.x) {
            true
        } else {
            return None;
        };
        let ty = y / sy;
        // The maps below are read off `try_transform_grid`'s own walk:
        // sample `(si, sj)` of the source becomes image index `(i', j')`
        // with `si = ci + di·(i' or j')`, `sj = ri + dj·(j' or i')` —
        // unswapped, `u' = sx·(di·u + ci·dx)`, `v' = sx·(dj·v + ri·dy)`;
        // swapped, `u' = sx·(di·v + ci·dx)`, `v' = sx·(dj·u + ri·dy)`.
        // Stated in the extents they become the corner form below.
        let (w, d) = (self.width(), self.depth());
        // The extents the flips mirror against, in *image* axes: the image's
        // u extent is the source's depth when the grid transposes (and its
        // width otherwise) — and both scale with the motion, which is why
        // `sx` multiplies here: the maps below are stated in metres.
        let (wd, dd) = if swapped {
            (sx * d, sx * w)
        } else {
            (sx * w, sx * d)
        };
        let (swap, flip_u, flip_v) = if swapped {
            // With `(ci, ri, di, dj)` `try_transform_grid`'s own corner and
            // senses, the image's parameters read the source as
            // `u' = sx·dj·(v − ri·dy)`, `v' = sx·di·(u − ci·dx)`: at
            // `tx.y > 0` (`dj = −1`) u' mirrors the source's *v* extent
            // (which is its own u extent, the grid being transposed) and
            // v' runs with u; at `tx.y < 0` the converse.
            (true, tx.y > 0.0, tx.y < 0.0)
        } else {
            (false, tx.x < 0.0, ty.y < 0.0)
        };
        Some(GridRemap {
            swap,
            flip_u,
            flip_v,
            sxy: sx,
            width: wd,
            depth: dd,
        })
    }
}

/// The re-parameterisation of a pcurve drawn on a [`Heightfield`] under a
/// rigid motion of its grid: source `(u, v)` to image `(u', v')`.
///
/// The map is a scaled corner reflection of the parameter box, possibly
/// with the axes crossed, and no translation — a heightfield parameter is
/// a *relative* coordinate (`subs` adds the origin), so the motion's
/// origin lands on the re-anchored grid and what is left here is the
/// motion's uniform XY scale, the senses, and the transpose. Its one
/// producer is [`Heightfield::grid_remap`]; its one consumer is
/// `ops/transform.rs`'s pcurve planning (`TOOL-427`), which remaps a
/// pcurve's endpoints — the only `PCurve` variant is `Line2`, and this
/// affine maps a segment to a segment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridRemap {
    /// The axes cross first: `(u', v')` reads the source as `(v, u)` — the
    /// transposing quarter turns.
    swap: bool,
    /// `u'` mirrors the source coordinate it reads against the image's u
    /// extent: `u' = width − sxy·a` rather than `sxy·a`.
    flip_u: bool,
    /// `v'` likewise: `v' = depth − sxy·b` rather than `sxy·b`.
    flip_v: bool,
    /// The motion's uniform horizontal scale (a column length of `M`).
    sxy: f64,
    /// The image's `u` extent — the source's width, or its depth swapped,
    /// times `sxy`.
    width: f64,
    /// The image's `v` extent.
    depth: f64,
}

impl GridRemap {
    /// The identity map — the parameterisation is preserved. Under it a
    /// pcurve is carried verbatim, which is what the translation and
    /// vertical-scale motions reduce to.
    pub fn is_identity(&self) -> bool {
        !self.swap && !self.flip_u && !self.flip_v && self.sxy == 1.0
    }

    /// The image of the source parameter `(u, v)`.
    pub fn apply(&self, u: f64, v: f64) -> (f64, f64) {
        let (a, b) = if self.swap { (v, u) } else { (u, v) };
        let up = if self.flip_u {
            self.width - self.sxy * a
        } else {
            self.sxy * a
        };
        let vp = if self.flip_v {
            self.depth - self.sxy * b
        } else {
            self.sxy * b
        };
        (up, vp)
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
    ///
    /// On a heightfield the measured foot is **local to the seeded cell**
    /// (the [`Heightfield`] type's contract): a point displaced laterally past
    /// a ridge is answered with the seeded cell's own foot, silently `Some`,
    /// and never with a far cell's globally nearest point — the bilinear
    /// surface is C0, not C1, at cell boundaries, so a cross-ridge search has
    /// no smooth path to follow. Callers seed the right cell (picking refines
    /// its mesh hit); a global-nearest variant, if one is ever needed, is a
    /// new method rather than a widening of this contract (**D12**).
    ///
    /// **A normal offset of `d` buys `d` from THIS answer, and `s·sin φ +
    /// d·cos φ` from the surface.** This is the band a caller steps off a face
    /// to escape (`validate.rs`'s `shell_contains_point`, and the sidedness
    /// probe in `shells_share_face` built on it). On a plane the two numbers
    /// are the same and the offset does what it says. On a heightfield they
    /// part company at a fold: for a seed `s` from a grid line across which
    /// the cells meet at angle `φ`, the nearest point of the *neighbouring*
    /// cell is `s·sin φ + d·cos φ` away — `d·cos φ` at the fold itself — while
    /// this method, bound to the seeded cell by the contract above, still
    /// answers `d`. Measured 2026-08-16 on a 10:1 cliff (`φ = 84.3°`) with a
    /// seed 1e-7 m short of the fold: a probe **8 joins** clear by this
    /// measurement has surface **0.8 joins** away from it. At survey slopes
    /// `cos φ ≈ 1` and the gap does not exist; at a cliff it is the binding
    /// constraint, and a caller must lengthen the probe, seed it away from the
    /// fold, or treat the answer as undecided.
    pub fn distance_to_point(&self, point: DVec3, tol: &Tolerance) -> Option<f64> {
        let (u, v) = self.search_nearest_parameter(point, None, tol, SEARCH_TRIALS)?;
        let d = (self.subs(u, v) - point).length();
        d.is_finite().then_some(d)
    }

    /// The image of the surface under `trans`, or `None` when this kernel has no
    /// variant that can hold it.
    ///
    /// **Fallible although the plane arm is total** — any invertible affine
    /// maps a plane to a plane, which is why [`Plane`] implements
    /// [`Transformed`] and [`Arc`] does
    /// not. The *enum*'s signature answers for the roadmap this module names,
    /// not for one variant's luck: a heightfield survives only a rigid motion
    /// of its grid (the arm below, TOOL-132), and a cylindrical surface under a
    /// non-uniform scale is an elliptic cylinder, exactly as an arc under one
    /// is an ellipse. Widening a total return to a fallible one later would
    /// break every caller, so the failure channel was opened with the enum
    /// (invariant 8).
    ///
    /// The heightfield arm decides by tolerant comparison on the transform's
    /// columns — the column-shape test `try_transform_grid` documents — which
    /// is what `tol` reaches it for, as invariant 4 requires.
    ///
    /// Degeneracy is not checked here; see [`Curve::try_transform`], and use
    /// [`Surface::is_degenerate`].
    ///
    /// The extension this leaves room for beyond a variant: the first surface
    /// whose parameterisation is *not* affine-natural also invalidates the
    /// pcurves drawn in it, which wants a `PCurve::try_transform` beside these
    /// two rather than arithmetic here — a pcurve belongs to an edge use, not to
    /// the surface.
    pub fn try_transform(&self, trans: DAffine3, tol: &Tolerance) -> Option<Self> {
        match self {
            Self::Plane(plane) => Some(Self::Plane(plane.transformed(trans))),
            // A general affine maps a heightfield to something no variant holds:
            // a shear, a non-uniform XY scale or a rotation about a non-Z axis
            // turns the regular grid irregular or tips the elevations off the
            // grid's own vertical. The survivors are exactly the maps whose
            // matrix has the form
            //
            //     M = [ sz·Rz(θ)   0 ]   (sz > 0, Rz a rotation about Z),
            //         [    0      wz ]                            (wz > 0)
            //
            // under which one regular grid is another: the X axis maps onto
            // one grid axis direction, Y onto the other, so the grid
            // re-anchors to the transformed south-west corner with
            // `(dx, dy) = (sz·dx, sz·dy)` — possibly with the axes swapped,
            // which the constructor's `(cols, rows, z)` transpose expresses
            // exactly — and `z' = wz·z`. The X axis may map in *either* sense
            // along its direction: the `θ = π` case is a mirror in both XY
            // axes at once, and the elevations follow it by re-anchoring to
            // the corner the origin lands on, so a mirror of the terrain (its
            // one rigid move) is accepted exactly. `sz <= 0` (a collapse of
            // the XY plane, or a Z scale of zero) cannot be re-anchored at
            // all and refuses, as does any map whose columns fail this shape
            // at tolerance. Accepting the class is additive over refusing it,
            // the direction the enum's docs reserve (TOOL-132); the
            // general-affine survivor — resampling onto a rotated grid — is a
            // different row and slots in beside this arm without
            // reinterpreting it.
            Self::Heightfield(grid) => grid.try_transform_grid(trans, tol).map(Self::Heightfield),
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
            Self::Heightfield(grid) => grid.uder_at(u, v),
        }
    }

    fn vder(&self, u: f64, v: f64) -> DVec3 {
        match self {
            Self::Plane(plane) => plane.vder(u, v),
            Self::Heightfield(grid) => grid.vder_at(u, v),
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
            Self::Heightfield(grid) => DVec3::new(0.0, 0.0, grid.uvder_z_at(u, v)),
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
                // `vder × uder` is `(-dz/dx, -dz/dy, 1)` for these partials.
                let su = grid.uder_at(u, v);
                let sv = grid.vder_at(u, v);
                DVec3::new(-su.z, -sv.z, 1.0).normalize_or(DVec3::Z)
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

/// Newton's method for the perpendicular foot of one bilinear cell — see
/// `Surface::search_nearest_parameter` for the contract this refines.
impl Heightfield {
    /// The foot of the perpendicular from `point` to the patch of cell
    /// `(i, j)`, seeded at `(tx, ty)` (fractional cell coordinates), or `None`
    /// when the search cannot certify an answer within `trials` steps.
    ///
    /// Minimises the squared distance to the patch, whose stationary points
    /// solve `F = 0` for `F = (S(u, v) - P) · (Su, Sv)`. Convergence is a
    /// Newton step of at most `tol.linear()` in `(u, v)`: the iteration has
    /// stopped moving at computational tolerance, so the answer is whatever
    /// the last iterate sees. A step finer than that would be reading f64
    /// rounding error rather than geometry — at the site scale (D8's ~1e4 m
    /// bound) f64 resolves ~2e-12 m — so there is no notion of "closer" left
    /// to converge to, and no separate acceptance test to disagree with the
    /// step test. `None` is reserved for what the trait documents: a search
    /// that does not converge within `trials`, a singular system, or a step
    /// that is not finite.
    ///
    /// The whole iteration runs in **parameter space** — the
    /// `Surface::subs` convention, point = `origin.xy + (u, v)` — seed,
    /// clamps, residual and return value alike, so the frame is uniform
    /// whatever `origin` is (TOOL-426; a nonzero-origin grid is what TOOL-369
    /// gates imports on, D100). The residual is written
    /// `subs − (point − origin)` rather than `subs − point`: a translation
    /// leaves `F` and its Jacobian untouched, so the iteration is
    /// indifferent to the shift, but subtracting `origin` from `point` FIRST
    /// keeps both operands at grid scale — `(u, v, h)` are each ≤ the grid
    /// extent, so at a far-off origin the difference never pays the model
    /// coordinates' rounding to say what the residual is.
    fn refine_cell(
        &self,
        i: usize,
        j: usize,
        point: DVec3,
        (tx, ty): (f64, f64),
        tol: &Tolerance,
        trials: usize,
    ) -> Option<(f64, f64)> {
        let (mut u, mut v) = (
            (i as f64 + tx.clamp(0.0, 1.0)) * self.dx,
            (j as f64 + ty.clamp(0.0, 1.0)) * self.dy,
        );
        let (umin, umax) = (i as f64 * self.dx, (i + 1) as f64 * self.dx);
        let (vmin, vmax) = (j as f64 * self.dy, (j + 1) as f64 * self.dy);
        // The query, expressed in parameter space once — see the doc above.
        let p = point - DVec3::new(self.origin.x, self.origin.y, 0.0);
        for _ in 0..trials {
            let r = DVec3::new(u, v, self.height(u, v)) - p;
            let su = self.uder_at(u, v);
            let sv = self.vder_at(u, v);
            let f = DVec2::new(r.dot(su), r.dot(sv));
            // Within a cell `Su` and `Sv` are linear in the parameters, so the
            // Jacobian of `F` is exact: the diagonal is the tangent-plane part
            // alone (`r·Suu` and `r·Svv` vanish — a bilinear patch has no pure
            // second partial), and the whole correction beyond it is the mixed
            // term `r·Suv` on the OFF-diagonal. The step is clamped into the
            // cell below, so even an overshooting step stays on the patch the
            // seed chose.
            let j00 = su.length_squared();
            let j11 = sv.length_squared();
            let j01 = su.dot(sv) + r.z * self.uvder_z_at(u, v);
            let det = j00 * j11 - j01 * j01;
            // At the foot itself `det` is `|Su × Sv|² >= 1` (the normal's z
            // component is 1), so a non-positive determinant is genuinely a
            // point too far off the patch for the quadratic model to have a
            // minimum — the search is undetermined, exactly as the trait
            // documents for a degenerate projection.
            if !(det.is_finite() && det > f64::EPSILON) {
                return None;
            }
            // The Newton step for `F = 0` is `-J⁻¹F`.
            let du = -(j11 * f.x - j01 * f.y) / det;
            let dv = -(-j01 * f.x + j00 * f.y) / det;
            if !(du.is_finite() && dv.is_finite()) {
                return None;
            }
            let (nu, nv) = ((u + du).clamp(umin, umax), (v + dv).clamp(vmin, vmax));
            // Convergence is measured on the step actually applied, not the
            // step Newton asked for: a foot whose unconstrained position lies
            // outside the seeded cell pins at the boundary, and there the
            // bounded answer is the cell's own — a dithering pre-clamp step
            // would refuse a parameter the bounded question answers fine.
            let step = (nu - u).abs().max((nv - v).abs());
            u = nu;
            v = nv;
            // The iteration has stopped moving at computational tolerance:
            // this is the converged answer, not a dither to refuse — the
            // residual cannot separate "at the foot" from "one ulp off it",
            // which is exactly what `linear` means.
            if step <= tol.linear() {
                return Some((u, v));
            }
        }
        None
    }

    /// `∂S/∂u` at `(u, v)` — the analytic bilinear partial, shared by the
    /// [`ParametricSurface`] impl and the refinement so the two never drift.
    fn uder_at(&self, u: f64, v: f64) -> DVec3 {
        let (i, j, _tx, ty) = self.cell(u, v);
        let dzdx = (1.0 - ty) * (self.sample(i + 1, j) - self.sample(i, j))
            + ty * (self.sample(i + 1, j + 1) - self.sample(i, j + 1));
        DVec3::new(1.0, 0.0, dzdx / self.dx)
    }

    /// `∂S/∂v` at `(u, v)` — see [`Heightfield::uder_at`].
    fn vder_at(&self, u: f64, v: f64) -> DVec3 {
        let (i, j, tx, _ty) = self.cell(u, v);
        let dzdy = (1.0 - tx) * (self.sample(i, j + 1) - self.sample(i, j))
            + tx * (self.sample(i + 1, j + 1) - self.sample(i + 1, j));
        DVec3::new(0.0, 1.0, dzdy / self.dy)
    }

    /// The `z` of the mixed second partial `∂²S/∂u∂v` — the only nonzero
    /// component, constant within a cell (the bilinear twist).
    fn uvder_z_at(&self, u: f64, v: f64) -> f64 {
        let (i, j, _tx, _ty) = self.cell(u, v);
        (self.sample(i, j) - self.sample(i + 1, j) - self.sample(i, j + 1)
            + self.sample(i + 1, j + 1))
            / (self.dx * self.dy)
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
                if !(u >= 0.0 && u <= grid.width() && v >= 0.0 && v <= grid.depth()) {
                    return None;
                }
                // The vertical seed is exact for a vertical displacement and
                // within one cell laterally for any other; the hint overrides
                // it the way the trait documents (a caller that already knows
                // roughly where the foot is, e.g. picking refining a mesh hit).
                let (su, sv) = hint.unwrap_or((u, v));
                let (i, j, tx, ty) = grid.cell(su, sv);
                grid.refine_cell(i, j, point, (tx, ty), tol, trials)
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

    /// A column-alternating 0/h sawtooth: `z[i, j] = h·(i odd)` on a unit
    /// grid, so every other column cell is flat and its neighbour is a ramp —
    /// the surface is C0, not C1, at each odd grid line, which is exactly the
    /// shape the local-foot contract has to survive (TOOL-191).
    fn sawtooth() -> Heightfield {
        let mut z = vec![0.0; 15];
        for j in 0..3 {
            for i in 0..5 {
                z[j * 5 + i] = if i % 2 == 1 { 2.0 } else { 0.0 };
            }
        }
        Heightfield::new(DVec3::ZERO, 1.0, 1.0, 5, 3, z).expect("a sawtooth grid")
    }

    /// A flat cell against a 10:1 cliff: `z = 0` over `x ∈ [0, 1]` and a ramp
    /// to `z = 10` over `x ∈ [1, 2]`, on a unit grid two rows deep so the
    /// surface is a pure function of `x`. The fold at `x = 1` is 84.3° — steep
    /// terrain, not a pathology.
    fn cliff() -> Heightfield {
        Heightfield::new(
            DVec3::ZERO,
            1.0,
            1.0,
            3,
            2,
            vec![0.0, 0.0, 10.0, 0.0, 0.0, 10.0],
        )
        .expect("a flat cell and a cliff cell")
    }

    /// A probe stepped `d` along the surface normal clears the *measured* band
    /// by `d`, and the **real** surface by `s·sin φ + d·cos φ` — which near a
    /// fold of angle φ is a different number entirely.
    ///
    /// This is the precondition on every caller that escapes
    /// `validate.rs`'s `shell_contains_point` refusal band by offsetting a
    /// probe (`shells_share_face` is the first). On a plane the two agree
    /// exactly and the offset does what it says. Here the seed sits 1e-7 m
    /// from the fold, the probe is 8 joins clear by the measurement this
    /// method returns — the seeded cell's own foot, per the contract above —
    /// and a point of the cliff cell is **inside** `join` of it: the band that
    /// was escaped by construction was the flat cell's, and the surface the
    /// caller is really standing on is 0.8 joins away.
    ///
    /// Measured 2026-08-16, and the counterexample is exhibited rather than
    /// derived: no closed form is trusted here beyond the cliff cell's own
    /// bilinear interpolant, which `subs` evaluates.
    #[test]
    fn a_normal_offset_clears_the_measured_band_and_not_always_the_surface() {
        let t = tol();
        let surface = Surface::Heightfield(cliff());
        let d = 8.0 * t.join();

        // A seed on the flat cell, 1e-7 m short of the fold: the normal there
        // is +Z exactly, so the offset is a pure vertical step.
        let (u, v) = (1.0 - 1e-7, 0.5);
        let foot = surface.subs(u, v);
        assert_eq!(surface.normal(u, v), DVec3::Z, "the flat cell is flat");
        let probe = foot + d * DVec3::Z;

        let measured = surface
            .distance_to_point(probe, &t)
            .expect("a finite probe over a live grid");
        assert!(
            (measured - d).abs() < 1e-12,
            "the seeded cell answers {measured}, its own perpendicular distance"
        );
        assert!(measured > 8.0 * t.join() - 1e-12, "8 joins clear, measured");

        // The cliff cell, `d / 10` past the fold, has risen exactly `d`: that
        // point of the surface is 0.8 joins from the probe.
        let near = surface.subs(1.0 + d / 10.0, v);
        assert!(
            (near.z - d).abs() < 1e-15,
            "a 10:1 ramp rises d over d/10: {}",
            near.z
        );
        let real = (probe - near).length();
        assert!(
            real < t.join(),
            "the real surface is {real} away — inside the band the probe left"
        );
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
    ///
    /// The vertical-is-exact contract is asserted on a *flat* grid: on a
    /// tilted patch a vertically lifted point's perpendicular foot is
    /// genuinely off the point's own `(x, y)` — that is the lateral case the
    /// next test asserts, not a failure of this one.
    #[test]
    fn a_heightfield_projects_vertically_and_refuses_laterally_outside() {
        let t = tol();
        let flat = Surface::Heightfield(
            Heightfield::new(DVec3::ZERO, 1.0, 1.0, 3, 3, vec![2.0; 9]).expect("flat"),
        );
        let lifted = flat.subs(1.0, 2.0) + DVec3::Z * 5.0;
        let (u, v) = flat
            .search_nearest_parameter(lifted, None, &t, 32)
            .expect("a vertical projection converges");
        assert!((u - 1.0).abs() < 1e-12 && (v - 2.0).abs() < 1e-12);
        assert!((flat.distance_to_point(lifted, &t).expect("finite") - 5.0).abs() < 1e-12);

        let grid = Surface::Heightfield(saddle());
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

    /// A *lateral* displacement refines to the exact perpendicular foot, not
    /// the nearest cell: on the saddle the foot of a point offset from the
    /// surface is genuinely off the seed's `(x, y)`, and the refinement must
    /// land on it to computational tolerance. The returned point is also where
    /// `distance_to_point` now measures, so the residual is the perpendicular
    /// distance the geometry actually has.
    #[test]
    fn a_heightfield_refines_a_lateral_point_to_the_perpendicular_foot() {
        let t = tol();
        let grid = Surface::Heightfield(saddle());
        // A point pulled laterally off the patch: the foot is not (1.4, 1.1).
        let (u, v) = grid
            .search_nearest_parameter(DVec3::new(1.4, 1.1, 0.4), None, &t, 32)
            .expect("a lateral projection converges");
        let foot = grid.subs(u, v);
        // The displacement is perpendicular to the surface at the foot — the
        // defining property of the nearest point, and what "exact" means here.
        // Asserted against both partials rather than the unit normal: an exact
        // antiparallel `normalize()` loses too much precision to see 1e-9.
        let off = DVec3::new(1.4, 1.1, 0.4) - foot;
        assert!(
            off.dot(grid.uder(u, v)).abs() < 1e-9 && off.dot(grid.vder(u, v)).abs() < 1e-9,
            "the displacement is along the normal: {off:?}"
        );
        // And the foot is genuinely refined, not the vertical seed read back:
        // the seed answers (1.4, 1.1), which the foot is measurably off.
        assert!((u - 1.4).abs() > 1e-6 || (v - 1.1).abs() > 1e-6);
        // Round trip: projecting the foot itself lands back on the foot.
        let (u2, v2) = grid
            .search_nearest_parameter(foot, None, &t, 32)
            .expect("the foot projects to itself");
        assert!((u2 - u).abs() < 1e-9 && (v2 - v).abs() < 1e-9);
        // The distance the search measures is the perpendicular one.
        let d = grid
            .distance_to_point(DVec3::new(1.4, 1.1, 0.4), &t)
            .expect("finite");
        assert!((d - off.length()).abs() < 1e-9);
    }

    /// A *steep* cell is where the vertical seed is worst and the refinement
    /// matters most: on `z = x` (a 45° ramp) the perpendicular foot of a point
    /// off the surface sits cells away from the point's own `(x, y)` — exactly
    /// the misreport picking (`2.0`) would have read on a roof pitch, and
    /// where the refinement must still land on the foot.
    #[test]
    fn a_heightfield_refines_a_steep_cell_to_the_foot() {
        let t = tol();
        // z = x on a 1 m grid: a 45° plane, with a perpendicular foot genuinely
        // off the query's own (x, y).
        let ramp = Surface::Heightfield(
            Heightfield::new(
                DVec3::ZERO,
                1.0,
                1.0,
                3,
                3,
                vec![
                    0.0, 1.0, 2.0, //
                    0.0, 1.0, 2.0, //
                    0.0, 1.0, 2.0,
                ],
            )
            .expect("a ramp"),
        );
        let p = DVec3::new(1.0, 0.5, 2.0);
        let (u, v) = ramp
            .search_nearest_parameter(p, None, &t, 32)
            .expect("a steep projection converges");
        // The foot of z=x from (1, 2) in the xz-profile is x = (1+2)/2 = 1.5 —
        // it crosses the seeded cell's boundary, and the refinement follows it.
        assert!(
            (u - 1.5).abs() < 1e-9,
            "the foot is off the seed's x: u = {u}"
        );
        assert!((v - 0.5).abs() < 1e-9);
        // A point *on* a steep cell projects to itself, not to within a cell.
        let on = ramp.subs(1.2, 0.7);
        let (u2, v2) = ramp
            .search_nearest_parameter(on, None, &t, 32)
            .expect("an on-surface point converges");
        assert!((u2 - 1.2).abs() < 1e-9 && (v2 - 0.7).abs() < 1e-9);
    }

    /// The refinement runs in parameter space at any origin (TOOL-426): the
    /// ramp above re-anchored to `(100, 50, z)` — the placement TOOL-369's
    /// probe translated a terrain to — must project identically. Before the
    /// frame repair the seed and residual were model-framed, so the converged
    /// `(u, v)` was off by the origin and `subs` then added the origin a
    /// second time — a `LoopOffSurface` at `|origin|` on every top edge.
    #[test]
    fn a_heightfield_at_a_nonzero_origin_refines_in_parameter_space() {
        let t = tol();
        let origin = DVec3::new(100.0, 50.0, 0.25);
        // The same z = x ramp as the origin-zero steep-cell test, anchored at
        // `origin` — the terrain TOOL-369's probe built and translated.
        let ramp = Surface::Heightfield(
            Heightfield::new(
                origin,
                1.0,
                1.0,
                3,
                3,
                vec![
                    0.0, 1.0, 2.0, //
                    0.0, 1.0, 2.0, //
                    0.0, 1.0, 2.0,
                ],
            )
            .expect("a ramp at a nonzero origin"),
        );
        // The steep-cell query, displaced by the origin. The samples are
        // absolute z (the Heightfield contract), so the surface is
        // z = x − 100 whatever `origin.z` says; its foot from (101, 2.25) in
        // the xz-profile is x* = (101 + 2.25 + 100)/2 = 101.625 — parameters
        // (1.625, 0.5), foot z = 1.625.
        let p = DVec3::new(101.0, 50.5, 2.25);
        let (u, v) = ramp
            .search_nearest_parameter(p, None, &t, 32)
            .expect("a steep projection converges at any origin");
        assert!(
            (u - 1.625).abs() < t.linear() && (v - 0.5).abs() < t.linear(),
            "the returned parameter is the origin-zero one: ({u}, {v})"
        );
        // The foot the parameters name is the true perpendicular foot: the
        // displacement is along the normal, and `subs` does not re-add the
        // origin to an already-model-framed answer (the 111.8 m misreport).
        let foot = ramp.subs(u, v);
        let true_foot = DVec3::new(101.625, 50.5, 1.625);
        assert!(
            (foot - true_foot).length() < t.linear(),
            "the foot lands at {true_foot:?}, got {foot:?}"
        );
        let off = p - foot;
        assert!(
            off.dot(ramp.uder(u, v)).abs() < 1e-9 && off.dot(ramp.vder(u, v)).abs() < 1e-9,
            "the displacement is along the normal"
        );
        let d = ramp.distance_to_point(p, &t).expect("finite");
        assert!(
            (d - off.length()).abs() < 1e-9,
            "the measured distance is the perpendicular one, not |origin|"
        );
        // An on-surface point projects to its own parameters, not to a
        // model-framed pair the origin then shifts again.
        let on = ramp.subs(1.2, 0.7);
        let (u2, v2) = ramp
            .search_nearest_parameter(on, None, &t, 32)
            .expect("an on-surface point converges");
        assert!((u2 - 1.2).abs() < 1e-9 && (v2 - 0.7).abs() < 1e-9);
    }

    /// The local-foot contract, pinned on the sawtooth: when the seeded cell
    /// **does** contain the global foot, the search converges within
    /// `SEARCH_TRIALS` to the perpendicular foot within `Tolerance::linear` —
    /// including a foot pinned on a cell boundary, which is the shape a
    /// converged step produces. A column-alternating 0/h grid is C0 but not
    /// C1 at its column boundaries (the x-partial jumps there), which is the
    /// whole design value of the fixture: a boundary foot exercises the
    /// clamp, not a smooth Newton step across the ridge.
    #[test]
    fn a_heightfield_converges_to_the_foot_the_seeded_cell_holds() {
        let t = tol();
        let saw = Surface::Heightfield(sawtooth());
        // A point pulled vertically off a ramp has its perpendicular foot
        // genuinely displaced up-slope of its own (x, y) — the refinement
        // `2.0` needs on a roof pitch, already pinned on a planar ramp by
        // `a_heightfield_refines_a_steep_cell_to_the_foot`. On the sawtooth's
        // ramp cells the surface is planar too: cell (2, ·) is
        // z = h·(3 − x), descending toward the x = 3 trough, and a vertical
        // lift of w lands the foot at x* = qx + h·w/(1 + h²), interior to
        // the cell for every query below — so the seeded cell holds the
        // global foot and the local contract answers it.
        for (qx, qy) in [(2.5, 0.3), (2.75, 1.7), (2.125, 1.0)] {
            let w = 0.45;
            let x_star = qx + 2.0 * w / 5.0;
            let p = DVec3::new(qx, qy, saw.subs(qx, qy).z + w);
            let (u, v) = saw
                .search_nearest_parameter(p, None, &t, SEARCH_TRIALS)
                .expect("a foot inside the seeded cell converges");
            assert!(
                (u - x_star).abs() < t.linear() && (v - qy).abs() < t.linear(),
                "({qx}, {qy}): foot at the planar foot x* = {x_star}, got ({u}, {v})"
            );
            // The displacement is perpendicular to the surface at the
            // returned foot — the defining property of the nearest point.
            let off = p - saw.subs(u, v);
            assert!(
                off.dot(saw.uder(u, v)).abs() < 1e-9 && off.dot(saw.vder(u, v)).abs() < 1e-9,
                "({qx}, {qy}): the displacement is along the normal"
            );
            // `distance_to_point` measures at the returned foot, so it is the
            // perpendicular distance the geometry has — shorter than the
            // vertical offset the unrefined seed would have misreported.
            let d = saw.distance_to_point(p, &t).expect("finite");
            assert!(
                (d - off.length()).abs() < 1e-9 && d < w,
                "({qx}, {qy}): the measured distance is the perpendicular one"
            );
        }
        // A boundary-pinned foot: the ridge at x = 3 between cell (2, j) and
        // (3, j) is locally flat — the sawtooth's bilateral symmetry about it
        // (z(3 + a, y) = z(3 − a, y) = h·a) makes the surface reflection-
        // symmetric there, so a point on the ridge has its perpendicular foot
        // exactly at its own (x, y), pinned to the seeded cell's boundary.
        // The interior Newton step from either flanking cell overshoots
        // across the ridge, and it is the clamp that lands the foot — the
        // documented C0-boundary behaviour, `Some` at the boundary rather
        // than a dither to `None`. Asserted from both flanking cells:
        // `cell()` feeds the ridge seed to the left one, a hint past the
        // ridge feeds the right one, and both answers are the same ridge
        // point.
        for qy in [0.5, 1.4] {
            let p = DVec3::new(3.0, qy, 2.9);
            let (u, v) = saw
                .search_nearest_parameter(p, None, &t, SEARCH_TRIALS)
                .expect("a ridge foot converges");
            assert!(
                (u - 3.0).abs() < t.linear() && (v - qy).abs() < t.linear(),
                "y = {qy}: the foot pins on the ridge, got ({u}, {v})"
            );
            let hinted = saw
                .search_nearest_parameter(p, Some((3.4, qy)), &t, SEARCH_TRIALS)
                .expect("the flanking cell answers the same ridge foot");
            assert!(
                (hinted.0 - 3.0).abs() < t.linear() && (hinted.1 - qy).abs() < t.linear(),
                "y = {qy}: seeded in the cell across the ridge, got {hinted:?}"
            );
        }
    }

    /// The refinement is bounded by the seeded cell: a query whose nearest
    /// point lies in a *different* cell than its own `(x, y)` still answers
    /// within the seeded one — a local projection, which is the contract
    /// picking relies on (the mesh hit seeds the right cell) and the limit
    /// the docs name. This is the property that keeps the search cheap rather
    /// than a global nearest-neighbour walk.
    #[test]
    fn a_heightfields_refinement_is_bounded_by_the_seeded_cell() {
        let t = tol();
        let grid = Surface::Heightfield(saddle());
        // Seeded in cell (0, 0) by the query's own (x, y); the answer must
        // stay in that cell even though a far cell could hold a nearer point.
        let (u, v) = grid
            .search_nearest_parameter(DVec3::new(0.4, 0.3, 5.0), None, &t, 32)
            .expect("an in-grid query converges");
        assert!(
            (0.0..=4.0).contains(&u) && (0.0..=3.0).contains(&v),
            "bounded by the grid: ({u}, {v})"
        );
        // And concretely, a query at a corner foot stays at that corner's
        // cell rather than wandering: the refinement clamps, it does not walk.
        let (u2, v2) = grid
            .search_nearest_parameter(DVec3::new(0.0, 0.0, 5.0), None, &t, 32)
            .expect("a corner query converges");
        assert!(u2.abs() < 1e-9 && v2.abs() < 1e-9);
    }

    /// `hint` seeds the refinement where the trait documents: a caller that
    /// already knows roughly where the foot is (picking refining a mesh hit)
    /// hands it in, and the search refines from there rather than from the
    /// query's own `(x, y)`.
    #[test]
    fn a_heightfields_hint_seeds_the_refinement() {
        let t = tol();
        let grid = Surface::Heightfield(saddle());
        let p = DVec3::new(1.4, 1.1, 0.4);
        let without = grid
            .search_nearest_parameter(p, None, &t, 32)
            .expect("unhinted converges");
        let with = grid
            .search_nearest_parameter(p, Some((1.4, 1.1)), &t, 32)
            .expect("hinted converges");
        assert!((with.0 - without.0).abs() < 1e-9 && (with.1 - without.1).abs() < 1e-9);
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

    /// A grid with every sample distinct (so a mis-ordered remap cannot pass)
    /// on a non-unit spacing and an off-origin base.
    fn marked() -> Heightfield {
        let z: Vec<f64> = (0..12).map(|k| 10.0 * k as f64).collect();
        Heightfield::new(DVec3::new(1.0, 2.0, 0.5), 0.7, 0.9, 4, 3, z).expect("a marked grid")
    }

    /// The rigid-motion arm's defining invariant: the moved grid commutes
    /// with the transform — `subs(0, 0)` is the image of the source corner
    /// the motion sent south-west, at its elevation, and the stored spacing,
    /// dimensions and elevations all follow. Only quarter turns appear: any
    /// other Z rotation maps the grid's axes off themselves and is the
    /// refusal list's business. Interior commuting for the axis-preserving
    /// motions (same parameter box) and for the transposing ones
    /// (re-parameterised) is asserted beside the motions that need it.
    #[test]
    fn a_heightfields_grid_survives_a_rigid_motion_exactly() {
        let t = tol();
        let grid = Surface::Heightfield(marked());
        let corners = || {
            [
                grid.subs(0.0, 0.0),
                grid.subs(2.1, 0.0),
                grid.subs(0.0, 1.8),
                grid.subs(2.1, 1.8),
            ]
        };
        let motions = [
            DAffine3::from_translation(DVec3::new(7.0, -3.0, 11.0)),
            DAffine3::from_rotation_z(FRAC_PI_2),
            DAffine3::from_rotation_z(-FRAC_PI_2),
            DAffine3::from_rotation_z(std::f64::consts::PI),
            DAffine3::from_scale(DVec3::new(1.0, 1.0, 2.5)),
            DAffine3::from_scale(DVec3::splat(2.0)) * DAffine3::from_rotation_z(FRAC_PI_2),
            // A mirror in both horizontal axes is a rotation about Z (θ = π):
            // terrain's one rigid mirror, accepted exactly.
            DAffine3::from_scale(DVec3::new(-1.0, -1.0, 1.0)),
            // A composite of all four classes at once.
            DAffine3::from_translation(DVec3::new(7.0, -3.0, 11.0))
                * DAffine3::from_scale(DVec3::new(2.0, 2.0, 2.5))
                * DAffine3::from_rotation_z(-FRAC_PI_2),
        ];
        for trans in motions {
            let moved = grid
                .try_transform(trans, &t)
                .expect("a rigid motion of the grid");
            let Surface::Heightfield(g) = &moved else {
                unreachable!()
            };
            // `subs(0, 0)` is one of the four transformed corners, at that
            // corner's elevation — the re-anchoring landed exactly.
            let origin = moved.subs(0.0, 0.0);
            let corner = corners()
                .into_iter()
                .map(|p| trans.transform_point3(p))
                .find(|p| (p.x - origin.x).abs() < 1e-9 && (p.y - origin.y).abs() < 1e-9)
                .expect("the moved origin is a transformed source corner");
            assert!(
                (origin.z - corner.z).abs() < 1e-9,
                "at the corner's elevation: {origin:?} vs {corner:?}"
            );
            // The grid's extents moved with it: the parameter box is the
            // image's own width and depth.
            let ((_, w), (_, d)) = moved.parameter_range();
            let (dx, dy) = g.spacing();
            let (cols, rows) = g.dimensions();
            assert!((w - (cols - 1) as f64 * dx).abs() < 1e-12);
            assert!((d - (rows - 1) as f64 * dy).abs() < 1e-12);
        }
    }

    /// Grid survival stated on the stored data, not only on evaluation: a
    /// translation and a vertical scale move the origin and the elevations
    /// exactly, and a quarter turn about the grid's centre transposes the
    /// grid — spacing, dimensions and the row-major order all follow. Each
    /// arm closes with the commuting identity over off-node parameters,
    /// where a flipped or mis-walked remap disagrees measurably.
    #[test]
    fn a_heightfields_stored_grid_reanchors_under_a_rigid_motion() {
        let t = tol();
        let base = marked();
        let grid = Surface::Heightfield(base.clone());

        let moved = grid
            .try_transform(DAffine3::from_translation(DVec3::new(7.0, -3.0, 11.0)), &t)
            .expect("a translation");
        let Surface::Heightfield(g) = &moved else {
            unreachable!()
        };
        // Elevations are absolute, so the Z translation rides them, and the
        // origin — the corner sample's image — carries the corner's own
        // shifted elevation.
        assert_eq!(g.origin(), DVec3::new(8.0, -1.0, 11.0));
        assert_eq!(g.spacing(), base.spacing());
        assert_eq!(g.dimensions(), base.dimensions());
        for (a, b) in g.elevations().iter().zip(base.elevations()) {
            assert_eq!(*a, b + 11.0);
        }

        let vscale = DAffine3::from_scale(DVec3::new(1.0, 1.0, 2.5));
        let moved = grid.try_transform(vscale, &t).expect("a vertical scale");
        let Surface::Heightfield(g) = &moved else {
            unreachable!()
        };
        assert_eq!(g.origin(), DVec3::new(1.0, 2.0, 0.0));
        assert_eq!(g.spacing(), base.spacing());
        for (a, b) in g.elevations().iter().zip(base.elevations()) {
            assert_eq!(*a, 2.5 * b);
        }

        // Motions that keep both grid senses commute at the *same*
        // parameters, off-node included: translation and vertical scale.
        for trans in [
            DAffine3::from_translation(DVec3::new(7.0, -3.0, 11.0)),
            DAffine3::from_scale(DVec3::new(1.0, 1.0, 2.5)),
        ] {
            let moved = grid.try_transform(trans, &t).expect("axis-preserving");
            for (u, v) in [(0.0, 0.0), (2.1, 1.8), (0.63, 1.26), (1.4, 0.45)] {
                let expected = trans.transform_point3(grid.subs(u, v));
                assert!(
                    (moved.subs(u, v) - expected).length() < 1e-9,
                    "subs({u}, {v})"
                );
            }
        }

        // A half turn keeps the axes but flips both senses, so it commutes
        // at the *mirrored* parameters `(W − u, D − v)`.
        let half = DAffine3::from_rotation_z(std::f64::consts::PI);
        let moved = grid.try_transform(half, &t).expect("a half turn");
        let ((_, w), (_, d)) = moved.parameter_range();
        for (u, v) in [(0.0, 0.0), (w, d), (0.63, 1.26), (1.4, 0.45)] {
            let expected = half.transform_point3(grid.subs(w - u, d - v));
            assert!(
                (moved.subs(u, v) - expected).length() < 1e-9,
                "mirrored subs({u}, {v})"
            );
        }

        // A quarter turn about the grid's own centre maps the X axis onto
        // +Y and Y onto −X: the grid transposes, the re-anchoring lands on
        // the source's north-west corner, and the image's `(u, v)` reads the
        // source at `(v, D − u)` — the re-parameterised commuting identity.
        let centre = base.origin() + DVec3::new(1.05, 0.9, 0.0);
        let quarter = DAffine3::from_translation(centre)
            * DAffine3::from_rotation_z(FRAC_PI_2)
            * DAffine3::from_translation(-centre);
        let moved = grid.try_transform(quarter, &t).expect("a quarter turn");
        let Surface::Heightfield(g) = &moved else {
            unreachable!()
        };
        assert_eq!(g.dimensions(), (3, 4), "transposed");
        assert_eq!(g.spacing(), (0.9, 0.7), "spacing follows the transpose");
        for (u, v) in [(0.0, 0.0), (0.45, 1.4), (1.8, 2.1), (0.63, 0.35)] {
            let expected = quarter.transform_point3(grid.subs(v, 1.8 - u));
            assert!(
                (moved.subs(u, v) - expected).length() < 1e-9,
                "transposed subs({u}, {v})"
            );
        }
    }

    /// `grid_remap` is the same motion stated on the parameters: with
    /// `(u', v') = remap.apply(u, v)`, `moved.subs(u', v')` is exactly
    /// `trans(source.subs(u, v))` — the identity a pcurve remap leans on,
    /// pinned off-node where a flipped or mis-walked map disagrees
    /// measurably. The motions are the re-anchoring test's own.
    #[test]
    fn a_heightfields_grid_remap_commutes_with_the_motion() {
        let t = tol();
        let grid = Surface::Heightfield(marked());
        let centre = marked().origin() + DVec3::new(1.05, 0.9, 0.0);
        let quarter_about_centre = DAffine3::from_translation(centre)
            * DAffine3::from_rotation_z(FRAC_PI_2)
            * DAffine3::from_translation(-centre);
        let motions = [
            DAffine3::from_translation(DVec3::new(7.0, -3.0, 11.0)),
            DAffine3::from_rotation_z(FRAC_PI_2),
            DAffine3::from_rotation_z(-FRAC_PI_2),
            DAffine3::from_rotation_z(std::f64::consts::PI),
            DAffine3::from_scale(DVec3::new(1.0, 1.0, 2.5)),
            DAffine3::from_scale(DVec3::splat(2.0)) * DAffine3::from_rotation_z(FRAC_PI_2),
            DAffine3::from_scale(DVec3::new(-1.0, -1.0, 1.0)),
            quarter_about_centre,
            DAffine3::from_translation(DVec3::new(7.0, -3.0, 11.0))
                * DAffine3::from_scale(DVec3::new(2.0, 2.0, 2.5))
                * DAffine3::from_rotation_z(-FRAC_PI_2),
        ];
        for trans in motions {
            let Surface::Heightfield(source) = &grid else {
                unreachable!()
            };
            let remap = source.grid_remap(trans, &t).expect("a rigid motion");
            let moved = grid.try_transform(trans, &t).expect("the same motion");
            // Preserved exactly when the map is the identity: both grid
            // senses survive and the XY scale is 1 — a translation or a
            // vertical scale. A uniform XY scale preserves the *shape* of
            // the parameterisation but not its extent, so its map is a
            // scale, not the identity.
            let m = trans.matrix3;
            let identity =
                m.x_axis.abs_diff_eq(DVec3::X, 1e-15) && m.y_axis.abs_diff_eq(DVec3::Y, 1e-15);
            assert_eq!(
                remap.is_identity(),
                identity,
                "the parameterisation is preserved exactly when the grid \
                 keeps both senses: {trans:?}"
            );
            for (u, v) in [(0.0, 0.0), (2.1, 1.8), (0.63, 1.26), (1.4, 0.45)] {
                let (up, vp) = remap.apply(u, v);
                let expected = trans.transform_point3(grid.subs(u, v));
                let got = moved.subs(up, vp);
                assert!(
                    (got - expected).length() < 1e-9,
                    "remapped subs({up}, {vp}) = {got:?}, expected {expected:?}, \
                     remap {remap:?}, under {trans:?}"
                );
            }
        }
        // Refused exactly where the grid is: one analysis, one answer.
        let shear = DAffine3::from_cols(DVec3::X, DVec3::new(0.9, 1.0, 0.0), DVec3::Z, DVec3::ZERO);
        assert!(marked().grid_remap(shear, &t).is_none());
    }

    /// The refusal list is the arm's other half: every affine outside the
    /// rigid class maps the grid to something no variant holds, and `None`
    /// is what the caller propagates.
    #[test]
    fn a_heightfield_refuses_every_affine_that_breaks_its_grid() {
        let t = tol();
        let grid = Surface::Heightfield(marked());
        let cases = [
            // Shear: the columns are not perpendicular.
            DAffine3::from_cols(DVec3::X, DVec3::new(0.9, 1.0, 0.0), DVec3::Z, DVec3::ZERO),
            // Non-uniform XY scale: the cells' spacing stops being regular in
            // the one direction a uniform image needs.
            DAffine3::from_scale(DVec3::new(1.0, 2.0, 1.0)),
            // A Z rotation off the quarter turns: the grid's axes map off
            // themselves, and the regular grid does not survive.
            DAffine3::from_rotation_z(1.1),
            DAffine3::from_rotation_z(0.4),
            // Rotation about X: the elevations tip off the grid's vertical.
            DAffine3::from_rotation_x(0.4),
            // Rotation about a diagonal axis.
            DAffine3::from_axis_angle(DVec3::new(1.0, 1.0, 0.0).normalize(), 0.4),
            // Negative vertical scale: a heightfield's normal points up by
            // construction, so an upside-down grid is no heightfield.
            DAffine3::from_scale(DVec3::new(1.0, 1.0, -1.0)),
            // A collapse, of the XY plane or of Z.
            DAffine3::from_scale(DVec3::new(0.0, 1.0, 1.0)),
            DAffine3::from_scale(DVec3::new(1.0, 1.0, 0.0)),
            // A non-finite entry.
            DAffine3::from_cols(DVec3::X * f64::NAN, DVec3::Y, DVec3::Z, DVec3::ZERO),
        ];
        for trans in cases {
            assert!(
                grid.try_transform(trans, &t).is_none(),
                "refused: {trans:?}"
            );
        }
    }
}
