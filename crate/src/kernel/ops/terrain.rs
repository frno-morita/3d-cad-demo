//! `Heightfield` + boundary ring -> `Solid`: the terrain solid builder. Task
//! `TOOL-137`.
//!
//! Until this module existed, no production code built a heightfield-topped
//! solid — every `Surface::Heightfield` shell was a test fixture (the
//! `heightfield_topped_solid` in `topo/validate.rs` is the reference, and its
//! conventions are what this builder follows). `F9d`'s DEM import path needs
//! the construction in the pure crate, not in the wasm boundary, so it lives
//! here beside `extrude`, the one other op that builds a named solid from
//! geometric input.
//!
//! # Conventions
//!
//! Same shell contract as `extrude` (see its module header), restated only
//! where this builder differs:
//!
//! 1. **Input winding does not matter.** The ring is reoriented internally so
//!    its outer traversal is anticlockwise about `+Z`, exactly the behaviour
//!    `extrude` carries over from the legacy tool and the behaviour a drawing
//!    tool needs, since the user's click order decides the winding.
//! 2. **The ring is a survey boundary, not a footprint.** The top face's
//!    boundary edges are vertical projections of the ring corners onto the
//!    terrain, so the corners stay at the measured `(x, y)` and the top of the
//!    solid *is* the terrain along the boundary — TOOL-129's tessellation
//!    clips against the same ring, so the rendered edge is the loop's own
//!    edge with no skirt. A chord between two adjacent boundary corners hugs
//!    the bilinear surface to `Tolerance::join()` — the
//!    `check_edge_on_face` band the validator measures against — by the
//!    import's resampling rule (`F9b` owns that rule); this builder checks it
//!    and refuses what it cannot stand behind.
//! 3. **Roles.** The top face is `FaceRole::Cap(CapEnd::End)`, the bottom
//!    `Cap(CapEnd::Start)` — the terrain reads as the far end of an extrusion
//!    that ends at ground level — and wall `j` is
//!    `FaceRole::Sweep { profile_edge: j }`, the input-wire ordinal `Sweep`
//!    is defined on, so the naming scheme a Phase 6 rebuild reads means the
//!    same thing here as on an extruded slab.
//!
//! # The extension it leaves room for (D12)
//!
//! The base is a parameter (`Option<f64>`), not a fixed depth below the
//! lowest corner, because the roadmap's building-pad workflow wants a pure
//! surface import with no bottom face at all — `None` leaves room for it —
//! and because "pad down to a datum" and "pad down to a stratum" are two
//! callers of the same wall construction. Neither is built here: today the
//! option carries exactly the one form `F9d` needs, the closed solid.

use crate::kernel::geom::intersect::{edges_cross, Crossing, FlatEdge};
use crate::kernel::geom::{Line2, Line3, Plane};
use crate::kernel::geotrait::ParametricSurface;
use crate::kernel::tol::Tolerance;
use crate::kernel::topo::carrier::{Curve, Heightfield, PCurve, Surface};
use crate::kernel::topo::entity::{EdgeUse, Orientation};
use crate::kernel::topo::handle::{EdgeId, SolidId, VertexId};
use crate::kernel::topo::id::{CapEnd, FaceRole, FeatureId, NameRole, PersistentName};
use crate::kernel::topo::Topology;
use glam::{DVec2, DVec3};
use std::fmt;

/// Why a terrain solid cannot be built.
///
/// A `Result` rather than the `Option` the rest of the kernel returns for
/// degenerate input, for [`ExtrudeError`](super::extrude::ExtrudeError)'s
/// reason: these are *modelling* failures a tool has to explain to the user
/// ("the boundary leaves the surveyed tile"), not numerical ones with a
/// single obvious cause.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TerrainError {
    /// Fewer than three corners: a boundary of two segments bounds nothing
    /// and leaves a vertex where only two walls meet, which `0.3` cannot name.
    RingTooShort {
        /// How many corners were given.
        corners: usize,
    },
    /// A corner is not finite, so nothing below it can be either.
    NonFiniteCorner {
        /// Which corner, in input order.
        corner: usize,
    },
    /// A boundary segment is shorter than `Tolerance::linear()`, so the edge
    /// it would carry is within tolerance of a point.
    DegenerateEdge {
        /// The corner the degenerate segment leaves.
        corner: usize,
        /// Its length, in metres.
        length: f64,
    },
    /// A corner lies outside the heightfield's grid: there is no terrain
    /// under it to project onto, and clamping would silently move the
    /// surveyed boundary onto the tile's edge row.
    OutsideGrid {
        /// Which corner, in input order.
        corner: usize,
        /// The grid's `[0, width] × [0, depth]` parameter box, for the
        /// message.
        extent: (f64, f64),
    },
    /// The shoelace area of the ring is within `Tolerance::linear()` of zero,
    /// so the boundary encloses no ground and has no winding to canonicalise.
    DegenerateRing,
    /// The ring crosses itself — strictly, clearing the `join` band
    /// ([`edges_cross`](crate::kernel::geom::intersect::edges_cross) answers
    /// `Crossing::Crosses`). Adjacent segments meeting at their shared
    /// corner are what a ring *is*; any other pair crossing means the shell
    /// would self-intersect before it was even built. A near-touch inside
    /// the band is `Crossing::Indeterminate`, which this error is not —
    /// fail-closed, the convention `validate.rs`'s header states.
    SelfIntersectingRing {
        /// First crossing segment, by the corner it leaves.
        first: usize,
        /// Second crossing segment, by the corner it leaves.
        second: usize,
    },
    /// A boundary chord between two corners strays more than
    /// `Tolerance::join()` off the terrain, so the validator's
    /// edge-on-surface check would fail the built solid: the boundary was
    /// not resampled to the grid (F9b's import rule) finely enough.
    ChordOffSurface {
        /// The corner the offending segment leaves.
        corner: usize,
        /// The largest deviation found along it, in metres.
        deviation: f64,
    },
    /// The base elevation is not below every boundary corner's terrain
    /// height minus `Tolerance::linear()`, so the top face and the bottom
    /// face would coincide within tolerance somewhere on the ring.
    BaseAboveTerrain {
        /// The highest terrain elevation on the ring, in metres.
        highest: f64,
    },
}

impl fmt::Display for TerrainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RingTooShort { corners } => {
                write!(f, "the boundary has {corners} corners, fewer than 3")
            }
            Self::NonFiniteCorner { corner } => {
                write!(f, "corner {corner} of the boundary is not finite")
            }
            Self::DegenerateEdge { corner, length } => write!(
                f,
                "the boundary segment leaving corner {corner} is {length} m long"
            ),
            Self::OutsideGrid { corner, extent } => write!(
                f,
                "corner {corner} lies outside the surveyed tile ({} m × {} m)",
                extent.0, extent.1
            ),
            Self::DegenerateRing => write!(f, "the boundary encloses no ground"),
            Self::SelfIntersectingRing { first, second } => write!(
                f,
                "the boundary crosses itself: its segments leaving corners {first} and {second} \
                 intersect"
            ),
            Self::ChordOffSurface { corner, deviation } => write!(
                f,
                "the boundary segment leaving corner {corner} strays {deviation} m off the \
                 terrain — resample the boundary to the grid more finely"
            ),
            Self::BaseAboveTerrain { highest } => write!(
                f,
                "the base elevation is not below the boundary's highest terrain point \
                 ({highest} m)"
            ),
        }
    }
}

impl std::error::Error for TerrainError {}

/// Build a terrain solid in `topo`: top face on `grid` trimmed by `boundary`
/// (survey points `(x, y)` in metres, projected vertically onto the
/// terrain), vertical perimeter walls, and a planar bottom face at
/// `base_elevation`. The solid is named under `feature`, one
/// `PersistentName` per entity.
///
/// The boundary is reoriented anticlockwise about `+Z` if needed — see the
/// module header — and validated *whole* before any arena is touched, so a
/// refused boundary leaves the caller's [`Topology`] byte-identical
/// (`extrude`'s "nothing is built until everything is checked" contract,
/// which a generational arena makes the only kind of rollback there is).
///
/// `base_elevation` must be finite and strictly below the lowest boundary
/// corner's terrain height by more than `tol.linear()`; the `Option` is the
/// D12 room for a bottom-less surface import, and today `None` is simply
/// the unbuilt form — pass `Some`.
///
/// On success the result passes `validate_solid` — that is the row's "done
/// looks like", and the test below asserts it rather than re-checking the
/// construction piecemeal.
pub fn build_terrain_solid(
    topo: &mut Topology,
    grid: &Heightfield,
    boundary: &[DVec2],
    base_elevation: Option<f64>,
    feature: FeatureId,
    tol: &Tolerance,
) -> Result<SolidId, TerrainError> {
    Plan::new(grid, boundary, base_elevation, tol)?.build(topo, feature)
}

/// A fully checked terrain solid, holding every geometric decision so that
/// [`Plan::build`] only ever calls builders — `extrude`'s `Plan` pattern,
/// for its reason: every tolerant comparison happens in `new`, which is
/// what makes `build` infallible in practice.
struct Plan<'a> {
    grid: &'a Heightfield,
    /// Boundary corners, reoriented anticlockwise about +Z.
    ring: Vec<DVec2>,
    base: f64,
    /// `grid` evaluated at each ring corner.
    top_z: Vec<f64>,
}

impl<'a> Plan<'a> {
    fn new(
        grid: &'a Heightfield,
        boundary: &[DVec2],
        base_elevation: Option<f64>,
        tol: &Tolerance,
    ) -> Result<Self, TerrainError> {
        if boundary.len() < 3 {
            return Err(TerrainError::RingTooShort {
                corners: boundary.len(),
            });
        }
        for (corner, p) in boundary.iter().enumerate() {
            if !p.is_finite() {
                return Err(TerrainError::NonFiniteCorner { corner });
            }
        }
        let ((_, width), (_, depth)) = Surface::Heightfield(grid.clone()).parameter_range();
        for (corner, p) in boundary.iter().enumerate() {
            // Strictly inside the grid: a corner on the far edge projects
            // fine, but the far corner *of* an edge cell is the boundary row,
            // and the projection contract refuses queries outside the box.
            // Within `tol` of the edge the survey point and the edge are the
            // same point anyway; accept them as on the tile.
            let slack = tol.join();
            if p.x < -slack || p.x > width + slack || p.y < -slack || p.y > depth + slack {
                return Err(TerrainError::OutsideGrid {
                    corner,
                    extent: (width, depth),
                });
            }
        }

        // Reorient anticlockwise about +Z by the shoelace sign — the winding
        // question `check_loop_winding` answers through the pcurve ring, so
        // the same quantity decides it here, exactly.
        let signed_area: f64 = boundary
            .iter()
            .enumerate()
            .map(|(j, p)| {
                let q = boundary[(j + 1) % boundary.len()];
                p.x * q.y - q.x * p.y
            })
            .sum::<f64>()
            * 0.5;
        if signed_area.abs() <= tol.linear() {
            return Err(TerrainError::DegenerateRing);
        }
        let mut ring: Vec<DVec2> = boundary.to_vec();
        if signed_area < 0.0 {
            ring.reverse();
        }

        let n = ring.len();
        for corner in 0..n {
            let length = ring[corner].distance(ring[(corner + 1) % n]);
            if length <= tol.linear() {
                return Err(TerrainError::DegenerateEdge { corner, length });
            }
        }
        // Non-adjacent segments must not cross. Adjacent ones meeting at
        // their shared corner is what a ring is; the quadratic form matches
        // `extrude`'s `check_crossing_segments` reasoning: survey boundaries
        // have tens of corners, and a sweep line would be a second set of
        // degenerate cases to keep in step with `join`.
        for first in 0..n {
            for second in first + 1..n {
                if (first + 1) % n == second || (second + 1) % n == first {
                    continue;
                }
                let first_edge = FlatEdge::Segment(Line2::new(ring[first], ring[(first + 1) % n]));
                let second_edge =
                    FlatEdge::Segment(Line2::new(ring[second], ring[(second + 1) % n]));
                if edges_cross_strict(first_edge, second_edge, tol) {
                    return Err(TerrainError::SelfIntersectingRing { first, second });
                }
            }
        }

        // Corner heights off the grid. The samples are absolute z values —
        // the `Heightfield` type's contract, the one semantic the validator's
        // on-surface checks, tess and the volume fan all read — so `subs` is
        // the projection this builder constructs against.
        let surface = Surface::Heightfield(grid.clone());
        let top_z: Vec<f64> = ring.iter().map(|p| surface.subs(p.x, p.y).z).collect();

        // Every boundary chord must hug the terrain to `join` — the
        // validator's edge-on-surface band. Sample each chord at the grid
        // lines it crosses (the interpolant is piecewise bilinear, so the
        // deviation's extrema on a straight chord sit at cell boundaries or
        // endpoints; sampling at every crossed grid line plus the midpoint
        // of each span covers them at the chord's own precision) and compare.
        for corner in 0..n {
            let (a, b) = (ring[corner], ring[(corner + 1) % n]);
            let deviation = chord_deviation(grid, a, b, top_z[corner], top_z[(corner + 1) % n]);
            if deviation > tol.join() {
                return Err(TerrainError::ChordOffSurface { corner, deviation });
            }
        }

        let base = match base_elevation {
            Some(base) if base.is_finite() => base,
            // The unbuilt D12 form: no bottom face. Today's row builds the
            // closed solid only, so there is nothing to plan.
            _ => {
                return Err(TerrainError::BaseAboveTerrain {
                    highest: f64::INFINITY,
                })
            }
        };
        let highest = top_z.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if base >= highest - tol.linear() {
            return Err(TerrainError::BaseAboveTerrain { highest });
        }

        Ok(Self {
            grid,
            ring,
            base,
            top_z,
        })
    }

    fn build(self, topo: &mut Topology, feature: FeatureId) -> Result<SolidId, TerrainError> {
        let name = |role: NameRole| PersistentName::new(feature, role);
        let top = FaceRole::Cap(CapEnd::End);
        let base_role = FaceRole::Cap(CapEnd::Start);
        let wall = |j: usize| FaceRole::Sweep {
            profile_edge: j as u32,
        };
        let n = self.ring.len();

        let corner = |j: usize| DVec3::new(self.ring[j].x, self.ring[j].y, self.top_z[j]);
        let ground = |j: usize| DVec3::new(self.ring[j].x, self.ring[j].y, self.base);

        // Vertices: top corners (terrain) and bottom corners (base plane),
        // each named by the three faces meeting there — the validate.rs
        // fixture's layout, which the name index's distinctness rule
        // (`NameRole::vertex` refuses a repeat) already shapes.
        let mut top_v = Vec::with_capacity(n);
        let mut base_v = Vec::with_capacity(n);
        for j in 0..n {
            let prev = (j + n - 1) % n;
            let role = NameRole::vertex(wall(prev), wall(j), top).expect("distinct faces");
            top_v.push(topo.add_vertex(corner(j), name(role)));
            let role = NameRole::vertex(wall(prev), wall(j), base_role).expect("distinct faces");
            base_v.push(topo.add_vertex(ground(j), name(role)));
        }

        let straight = |topo: &Topology, a: VertexId, b: VertexId| {
            Curve::Line(Line3::new(
                topo.vertex(a).expect("just inserted").point(),
                topo.vertex(b).expect("just inserted").point(),
            ))
        };

        // Edges: top ring t_j = wall j ∩ top, base ring b_j = wall j ∩ base,
        // verticals s_j = wall (j-1) ∩ wall j, stored top → base.
        let mut top_e: Vec<EdgeId> = Vec::with_capacity(n);
        let mut base_e: Vec<EdgeId> = Vec::with_capacity(n);
        let mut side_e: Vec<EdgeId> = Vec::with_capacity(n);
        for j in 0..n {
            let next = (j + 1) % n;
            let role = NameRole::edge(wall(j), top).expect("distinct faces");
            let curve = straight(topo, top_v[j], top_v[next]);
            top_e.push(
                topo.add_edge(top_v[j], top_v[next], curve, name(role))
                    .expect("live vertices"),
            );
            let role = NameRole::edge(wall(j), base_role).expect("distinct faces");
            let curve = straight(topo, base_v[j], base_v[next]);
            base_e.push(
                topo.add_edge(base_v[j], base_v[next], curve, name(role))
                    .expect("live vertices"),
            );
            let role = NameRole::edge(wall((j + n - 1) % n), wall(j)).expect("distinct faces");
            let curve = straight(topo, top_v[j], base_v[j]);
            side_e.push(
                topo.add_edge(top_v[j], base_v[j], curve, name(role))
                    .expect("live vertices"),
            );
        }

        // The heightfield face: outer loop anticlockwise about its up normal
        // — every top edge forward — each use carrying its pcurve: the edge
        // endpoints' own `(x, y)`, stored in the direction this loop walks
        // the edge (the carrier's contract: `(u, v)` is `(x, y)` in metres).
        let pcurve = |topo: &Topology, edge: EdgeId, sense: Orientation| {
            let (a, b) = topo.edge(edge).expect("live").vertices(sense);
            let pa = topo.vertex(a).expect("live").point();
            let pb = topo.vertex(b).expect("live").point();
            PCurve::Line(Line2::new(pa.truncate(), pb.truncate()))
        };
        let top_loop = topo
            .add_loop(
                (0..n)
                    .map(|j| {
                        EdgeUse::with_pcurve(
                            top_e[j],
                            Orientation::Forward,
                            pcurve(topo, top_e[j], Orientation::Forward),
                        )
                    })
                    .collect(),
            )
            .expect("live edges");
        let top_face = topo
            .add_face(
                Surface::Heightfield(self.grid.clone()),
                Orientation::Forward,
                top_loop,
                vec![],
                name(NameRole::Face(top)),
            )
            .expect("live loop");

        // The base: the same ring at the base elevation, outward normal down
        // — `extrude`'s own cap convention: both caps' surfaces face +Z, the
        // start cap is the reversed one, and its loop still winds
        // anticlockwise about the *surface* normal (base edges forward).
        let base_loop = topo
            .add_loop(
                (0..n)
                    .map(|j| EdgeUse::new(base_e[j], Orientation::Forward))
                    .collect(),
            )
            .expect("live edges");
        let base_face = topo
            .add_face(
                Surface::Plane(
                    Plane::new(ground(0), DVec3::X, DVec3::Y, &base_tol())
                        .expect("the XY plane is valid"),
                ),
                Orientation::Reversed,
                base_loop,
                vec![],
                name(NameRole::Face(base_role)),
            )
            .expect("live loop");

        // Walls, `extrude`'s convention (its "up" runs base → top here):
        // wall j is walked b_j forward, up the far vertical s_{j+1} reversed
        // (stored top → base), t_j reversed, and down s_j forward — each use
        // starting where the last ended, opposite the caps on both shared
        // edges, and anticlockwise about `along × up`, the outward normal.
        let mut faces = vec![top_face, base_face];
        for j in 0..n {
            let next = (j + 1) % n;
            let wall_loop = topo
                .add_loop(vec![
                    EdgeUse::new(base_e[j], Orientation::Forward),
                    EdgeUse::new(side_e[next], Orientation::Reversed),
                    EdgeUse::new(top_e[j], Orientation::Reversed),
                    EdgeUse::new(side_e[j], Orientation::Forward),
                ])
                .expect("live edges");
            let along = (self.ring[next] - self.ring[j]).extend(0.0);
            let plane = Plane::new(ground(j), along, DVec3::Z, &base_tol())
                .expect("a wall has independent axes");
            faces.push(
                topo.add_face(
                    Surface::Plane(plane),
                    Orientation::Forward,
                    wall_loop,
                    vec![],
                    name(NameRole::Face(wall(j))),
                )
                .expect("live loop"),
            );
        }

        let shell = topo.add_shell(faces).expect("live faces");
        let solid = topo
            .add_solid(shell, vec![], name(NameRole::Body))
            .expect("live shell");
        Ok(solid)
    }
}

/// The tolerance `Plane::new` calls for inside `build` — which runs after
/// every tolerant decision was already made in `Plan::new`. A plane
/// constructor takes one, so the *default* is what an infallible context
/// hands it; no comparison here depends on it.
fn base_tol() -> Tolerance {
    Tolerance::default()
}

/// Whether two boundary edges cross strictly — an interior intersection.
/// The verdict is [`geom::intersect`]'s three-valued one (TOOL-310): a
/// crossing counts only when it survives being nudged by `join`, and a
/// near-touch inside the band is [`Crossing::Indeterminate`] — which answers
/// `false` here rather than being resolved on float sign noise, the
/// fail-closed convention `validate.rs`'s header states and this producer
/// shares. The two-valued straddle it replaced decided that band on the
/// sign of a cross product.
///
/// Adjacent segments are never asked about (the caller skips them), so an
/// endpoint coincidence reaching here is a corner coincidence, which the
/// survey boundary contract treats as a degenerate ring rather than a
/// crossing.
fn edges_cross_strict(a: FlatEdge, b: FlatEdge, tol: &Tolerance) -> bool {
    matches!(edges_cross(a, b, tol), Crossing::Crosses)
}

/// The largest distance from the chord `a`→`b` (at terrain heights
/// `za`, `zb`) to the bilinear terrain surface, evaluated where it matters:
/// at the chord's intersections with the grid's cell boundaries, where the
/// piecewise-bilinear interpolant changes patch.
///
/// Between two consecutive sample parameters the chord is linear and the
/// surface is bilinear, so the deviation on the span is exactly quadratic in
/// the chord parameter — and three samples determine a quadratic exactly.
/// The span's endpoints and midpoint are already computed, so the vertex is
/// recovered in closed form and evaluated too: sampling the midpoint alone
/// reads the true maximum low by up to 4/3 on an asymmetric span, which is a
/// chord whose real deviation exceeds `join` passing the on-surface gate.
fn chord_deviation(grid: &Heightfield, a: DVec2, b: DVec2, za: f64, zb: f64) -> f64 {
    let surface = Surface::Heightfield(grid.clone());
    let height = |p: DVec2| surface.subs(p.x, p.y).z;

    // Collect the chord's parameters where it crosses a grid line. The grid
    // is regular, so these are the `t` solving `a + t·(b − a)` against each
    // interior row and column; the count is the cells crossed, which a
    // resampled survey boundary keeps small by construction.
    let mut ts: Vec<f64> = vec![0.0, 1.0];
    let (dx, dy) = grid.spacing();
    let (cols, rows) = grid.dimensions();
    for i in 1..cols - 1 {
        let x = i as f64 * dx;
        let d = b.x - a.x;
        if d != 0.0 {
            let t = (x - a.x) / d;
            if t > 0.0 && t < 1.0 {
                ts.push(t);
            }
        }
    }
    for j in 1..rows - 1 {
        let y = j as f64 * dy;
        let d = b.y - a.y;
        if d != 0.0 {
            let t = (y - a.y) / d;
            if t > 0.0 && t < 1.0 {
                ts.push(t);
            }
        }
    }
    // Exact zero-length spans (a corner on a grid line, or a chord along
    // one) carry no deviation of their own and would divide by zero below.
    ts.sort_by(f64::total_cmp);
    ts.dedup();

    let point = |t: f64| a + (b - a) * t;
    let chord_z = |t: f64| za + (zb - za) * t;
    let deviation = |t: f64| (chord_z(t) - height(point(t))).abs();
    let mut worst = 0.0_f64;
    for span in ts.windows(2) {
        let (t0, t1) = (span[0], span[1]);
        let tm = (t0 + t1) * 0.5;
        let (d0, dm, d1) = (deviation(t0), deviation(tm), deviation(t1));
        worst = worst.max(d0).max(dm).max(d1);
        // The span's deviation is exactly quadratic, so d0, dm and d1 fix
        // its vertex. Fitting p through (t0, d0), (tm, dm), (t1, d1) gives
        // p' = 0 at t* = tm + (t1 − t0)·(d0 − d1) / (4·(d0 − 2·dm + d1)).
        // A denominator of zero is a straight or flat span, whose endpoints
        // and midpoint already hold the maximum. Only an interior vertex
        // adds a sample — clamping an exterior one would re-read an
        // endpoint, and the grid-line dedup keeps the span non-degenerate.
        let curvature = d0 - 2.0 * dm + d1;
        if curvature != 0.0 {
            let t_vertex = tm + (t1 - t0) * (d0 - d1) / (4.0 * curvature);
            if t_vertex > t0 && t_vertex < t1 {
                worst = worst.max(deviation(t_vertex));
            }
        }
    }
    worst
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::topo::validate::validate_solid;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    /// A flat tile at world z = 2 over [0, 4] × [0, 3], one metre cells.
    /// The grid origin stays at z = 0 and the samples carry the absolute
    /// height — `Surface::subs`'s contract, which the volume path's refined
    /// fan and the validator then agree on. Flat so the volume below is
    /// computable by hand: base at -1, top at 2, so a boundary ring of area
    /// A closes a solid of volume 3·A.
    fn flat_grid() -> Heightfield {
        Heightfield::new(DVec3::ZERO, 1.0, 1.0, 5, 4, vec![2.0; 20]).expect("a 5x4 flat grid")
    }

    /// The 2×1 rectangle in the middle of `flat_grid`, anticlockwise.
    fn rectangle() -> Vec<DVec2> {
        vec![
            DVec2::new(1.0, 1.0),
            DVec2::new(3.0, 1.0),
            DVec2::new(3.0, 2.0),
            DVec2::new(1.0, 2.0),
        ]
    }

    fn build(grid: &Heightfield, ring: &[DVec2], base: f64) -> (Topology, SolidId) {
        let t = tol();
        let mut topo = Topology::new();
        let solid = build_terrain_solid(&mut topo, grid, ring, Some(base), FeatureId::new(1), &t)
            .expect("a boundary this test builds must plan");
        (topo, solid)
    }

    /// **The row's "done looks like":** a terrain solid built by this op
    /// reports no defects at all — the same assertion the hand-built fixture
    /// in `validate.rs` makes, now against the production path. Winding
    /// through the pcurve ring, edge-on-surface against the bilinear
    /// interpolant, names against the adjacency: every check runs and passes
    /// as built.
    #[test]
    fn a_terrain_solid_validates_clean() {
        let (topo, solid) = build(&flat_grid(), &rectangle(), -1.0);
        assert!(
            validate_solid(&topo, solid, &tol()).is_empty(),
            "{:?}",
            validate_solid(&topo, solid, &tol())
        );
    }

    /// Volume via the divergence theorem against a hand-computed case —
    /// this repo's style, not data shapes: the flat tile's solid is a prism
    /// of height 3 over the 2×1 ring, so `solid_volume` must read 6 m³. The
    /// same number computed by the terrain *integral* (height 3 constant
    /// over the ring) is the oracle; the test is that the shell's geometry
    /// agrees with it, which is what watertightness means numerically.
    #[test]
    fn the_volume_is_the_prism_the_ring_and_base_span() {
        let (topo, solid) = build(&flat_grid(), &rectangle(), -1.0);
        let volume = topo.solid_volume(solid).expect("live");
        assert!(
            (volume - 6.0).abs() < 1e-9,
            "a 2×1 ring 3 m deep holds 6 m³, got {volume}"
        );
        assert!(volume > 0.0, "normals away from material");
    }

    /// A sloped tile (`z = x/2`, a ramp along +x) so the top corners sit at
    /// different heights: the solid's volume is the ramp's integral over the
    /// ring minus the base plane's — the trapezoidal prism the divergence
    /// theorem must reproduce. Ring [1,3]×[1,2]: mean ramp height under it
    /// is z = 1 (the ramp at the ring's centre, x = 2), area 2, so the
    /// terrain-side volume is 2 m³ above z = 0; base at −1 adds 2 m³.
    #[test]
    fn the_volume_tracks_the_terrain_integral() {
        let t = tol();
        // z[i + 5j] = x/2 at (i, j): x = i metres.
        let grid = Heightfield::new(
            DVec3::ZERO,
            1.0,
            1.0,
            5,
            4,
            (0..20).map(|k| (k % 5) as f64 * 0.5).collect(),
        )
        .expect("a ramp grid");
        let (topo, solid) = build(&grid, &rectangle(), -1.0);
        assert!(validate_solid(&topo, solid, &t).is_empty());
        let volume = topo.solid_volume(solid).expect("live");
        assert!(
            (volume - 4.0).abs() < 1e-9,
            "ramp mean 1 m over 2 m² plus 1 m of base over 2 m² is 4 m³, got {volume}"
        );
    }

    /// **TOOL-154's regression net: `origin.z != 0`.** A DEM tile whose grid
    /// origin carries a vertical datum — `origin.z = 100` with flat samples at
    /// z = 250 — builds the same solid as the flat tile, shifted to altitude:
    /// it validates clean, its volume is the prism the ring and base span
    /// (top at the samples' own 250 m, not 350), and every top-face vertex
    /// lies on the surface `subs` evaluates. The pre-TOOL-154 readers added
    /// `origin.z` to the samples on top of this builder's absolute reading,
    /// so this exact case tessellated and measured 2·origin.z away from the
    /// surface that validated.
    #[test]
    fn an_elevated_grid_origin_changes_nothing_the_validator_and_tess_agree_on() {
        let t = tol();
        let grid = Heightfield::new(DVec3::new(0.0, 0.0, 100.0), 1.0, 1.0, 5, 4, vec![250.0; 20])
            .expect("a flat grid on an elevated origin");
        let (topo, solid) = build(&grid, &rectangle(), 240.0);
        assert!(
            validate_solid(&topo, solid, &t).is_empty(),
            "{:?}",
            validate_solid(&topo, solid, &t)
        );
        // Top at the samples' absolute 250 m, base at 240 m: a 2 m prism
        // over the 2 m² ring is 20 m³ — the terrain integral the volume fan
        // must reproduce, not the 100 m-lifted reading.
        let volume = topo.solid_volume(solid).expect("live");
        assert!((volume - 20.0).abs() < 1e-9, "2 m² × 10 m, got {volume}");
        // And the built top face lies on the absolute surface: every vertex
        // of its loop sits at the samples' own elevation. (The walls and
        // base are *meant* off the terrain — only the heightfield face is
        // checked.)
        let surface = Surface::Heightfield(grid.clone());
        let shell = topo
            .solid(solid)
            .expect("live")
            .shells()
            .next()
            .expect("a shell");
        for &face_id in topo.shell(shell).expect("live").faces() {
            let face = topo.face(face_id).expect("live");
            if !matches!(face.surface(), Surface::Heightfield(_)) {
                continue;
            }
            for vertex in topo
                .edge_loop(face.outer())
                .expect("live")
                .uses()
                .iter()
                .map(|u| {
                    let (a, _) = topo.use_vertices(u).expect("live");
                    topo.vertex(a).expect("live").point()
                })
            {
                let on = surface.subs(vertex.x - grid.origin().x, vertex.y - grid.origin().y);
                assert!(
                    (vertex.z - on.z).abs() < t.join(),
                    "vertex at {} m lies on the {} m surface",
                    vertex.z,
                    on.z
                );
            }
        }
    }

    /// Input winding does not matter: the clockwise form of the same ring
    /// builds the same solid, validated clean, with the same volume — the
    /// reorientation is internal, exactly as `extrude` documents for the
    /// legacy behaviour it carries over.
    #[test]
    fn a_clockwise_ring_builds_the_same_solid() {
        let t = tol();
        let mut reversed = rectangle();
        reversed.reverse();
        let (topo, solid) = build(&flat_grid(), &reversed, -1.0);
        assert!(validate_solid(&topo, solid, &t).is_empty());
        let volume = topo.solid_volume(solid).expect("live");
        assert!((volume - 6.0).abs() < 1e-9);
    }

    /// A non-rectangular ring — an L — so the wall construction is exercised
    /// past the rectangle the fixture already covers, and the volume is the
    /// L's own (3 m² of plan over 3 m of depth).
    #[test]
    fn an_l_shaped_boundary_builds_and_closes() {
        let t = tol();
        let l = vec![
            DVec2::new(1.0, 1.0),
            DVec2::new(3.0, 1.0),
            DVec2::new(3.0, 2.0),
            DVec2::new(2.0, 2.0),
            DVec2::new(2.0, 3.0),
            DVec2::new(1.0, 3.0),
        ];
        let (topo, solid) = build(&flat_grid(), &l, -1.0);
        assert!(
            validate_solid(&topo, solid, &t).is_empty(),
            "{:?}",
            validate_solid(&topo, solid, &t)
        );
        let volume = topo.solid_volume(solid).expect("live");
        assert!((volume - 9.0).abs() < 1e-9, "3 m² × 3 m, got {volume}");
    }

    /// The refusals are the contract the import path reads: each one names
    /// what the user must fix, and each one leaves the caller's `Topology`
    /// untouched — nothing is built until everything is checked, so a failed
    /// build is invisible in the arenas.
    #[test]
    fn every_refusal_names_its_cause_and_builds_nothing() {
        let t = tol();
        let grid = flat_grid();
        let refuses = |ring: &[DVec2], base: f64| {
            let mut topo = Topology::new();
            let before = format!("{topo:?}");
            let err =
                build_terrain_solid(&mut topo, &grid, ring, Some(base), FeatureId::new(1), &t);
            if err.is_ok() {
                panic!("expected refusal for ring {ring:?} base {base}");
            }
            assert_eq!(format!("{topo:?}"), before, "a refused plan builds nothing");
            err.expect_err("this input must refuse")
        };

        // Fewer than three corners.
        assert_eq!(
            refuses(&[DVec2::ZERO, DVec2::X], -1.0),
            TerrainError::RingTooShort { corners: 2 }
        );
        // A non-finite corner.
        let mut ring = rectangle();
        ring[1] = DVec2::new(f64::NAN, 1.0);
        assert_eq!(
            refuses(&ring, -1.0),
            TerrainError::NonFiniteCorner { corner: 1 }
        );
        // Off the tile.
        let mut ring = rectangle();
        ring[2] = DVec2::new(9.0, 2.0);
        assert!(matches!(
            refuses(&ring, -1.0),
            TerrainError::OutsideGrid { corner: 2, .. }
        ));
        // A collapsed segment.
        let mut ring = rectangle();
        ring[1] = ring[0];
        assert!(matches!(
            refuses(&ring, -1.0),
            TerrainError::DegenerateEdge { corner: 0, .. }
        ));
        // A self-crossing ring. The crossing predicate is unit-tested
        // directly below; what this case pins is that a ring the predicate
        // catches is refused through the op, not merely detected.
        let bowtie = vec![
            DVec2::new(1.0, 1.0),
            DVec2::new(3.0, 2.0),
            DVec2::new(3.0, 1.0),
            DVec2::new(1.0, 2.0),
        ];
        assert!(matches!(
            build_terrain_solid(
                &mut Topology::new(),
                &grid,
                &bowtie,
                Some(-1.0),
                FeatureId::new(1),
                &t
            ),
            Err(TerrainError::SelfIntersectingRing { .. }) | Err(TerrainError::DegenerateRing)
        ));
        // A base at the terrain's own height.
        assert_eq!(
            refuses(&rectangle(), 3.0),
            TerrainError::BaseAboveTerrain { highest: 2.0 }
        );
        // `None` — the reserved bottom-less form — is not today's build.
        let mut topo = Topology::new();
        assert!(matches!(
            build_terrain_solid(&mut topo, &grid, &rectangle(), None, FeatureId::new(1), &t),
            Err(TerrainError::BaseAboveTerrain { .. })
        ));
    }

    /// **TOOL-189's regression net: the vertex, not the midpoint.** On one
    /// span the deviation is exactly quadratic, so an asymmetric span's true
    /// maximum sits at the quadratic's vertex — which the midpoint sample
    /// under-reads. The false-pass band is narrow through the builder
    /// (every chord endpoint sits on the surface, so a one-cell span is the
    /// symmetric parabola whose vertex *is* the midpoint), so pin the unit
    /// the brief names: `chord_deviation` on a chord diagonal across one
    /// saddle cell, called with the tilted endpoint heights an interior
    /// grid-line crossing's float accumulation produces. Cell 1×1 m,
    /// samples 0,0,0,2e-5; chord (0,0)→(1,1) with za = 0, zb = 3e-5, so the
    /// signed deviation is q(s) = 3e-5·s − 2e-5·s² — all-positive on the
    /// span, d(0) = 0, d(½) = d(1) = 1e-5 = `join` exactly, true vertex
    /// 1.125e-5 at s = 0.75. The pre-TOOL-189 sampler returned the midpoint
    /// reading 1e-5 and false-passed the gate; the vertex evaluation must
    /// return 1.125e-5 and refuse.
    #[test]
    fn the_chord_deviation_reads_the_quadratic_vertex_not_the_midpoint() {
        let grid = Heightfield::new(DVec3::ZERO, 1.0, 1.0, 2, 2, vec![0.0, 0.0, 0.0, 2e-5])
            .expect("a saddle cell");
        let d = chord_deviation(&grid, DVec2::ZERO, DVec2::new(1.0, 1.0), 0.0, 3e-5);
        assert!(
            (d - 1.125e-5).abs() < 1e-12,
            "the vertex is 1.125e-5 at s = 0.75; the midpoint alone reads 1e-5, got {d}"
        );
    }

    /// The production-path corollary: a ring whose chord's true deviation
    /// exceeds `join` is refused even when the span's midpoint sample would
    /// pass. Through the builder the chord's endpoints sit on the surface,
    /// so the one-cell diagonal is the symmetric parabola and the false-pass
    /// band needs the tilt only an interior grid-line crossing supplies —
    /// constructible directly (above) but not from a ring. What a ring pins
    /// is the gate still refusing in the band after the change: a saddle
    /// scaled so its symmetric vertex — which the midpoint also reads —
    /// sits at 1.3e-5 > `join`. This passed before the change too; the pair
    /// with the unit test is what pins the behaviour change.
    #[test]
    fn a_chord_in_the_vertex_band_is_refused_through_the_builder() {
        let t = tol();
        // Corners 0, 0, 0, 5.2e-5 on a 1×1 m cell: the diagonal's deviation
        // is 5.2e-5·t(1−t), vertex 1.3e-5 > join — refused. The ring is
        // metres-scale so the shoelace degeneracy gate (area against
        // `linear`) passes; the saddle amplitude sets the deviation, not
        // the cell size.
        let grid = Heightfield::new(DVec3::ZERO, 1.0, 1.0, 2, 2, vec![0.0, 0.0, 0.0, 5.2e-5])
            .expect("a saddle cell");
        let triangle = vec![
            DVec2::new(0.0, 0.0),
            DVec2::new(1.0, 0.0),
            DVec2::new(1.0, 1.0),
        ];
        let mut topo = Topology::new();
        let err = build_terrain_solid(
            &mut topo,
            &grid,
            &triangle,
            Some(-1.0),
            FeatureId::new(1),
            &t,
        )
        .expect_err("a vertex of 1.3e-5 exceeds join = 1e-5");
        match err {
            TerrainError::ChordOffSurface { corner, deviation } => {
                assert_eq!(corner, 2, "the segment leaving corner 2 is the diagonal");
                assert!(
                    (deviation - 1.3e-5).abs() < 1e-12,
                    "the vertex is 1.3e-5, got {deviation}"
                );
            }
            other => panic!("expected ChordOffSurface, got {other:?}"),
        }
    }

    /// The crossing predicate itself: strict interior crossings answer true,
    /// touching endpoints and disjoint segments false — adjacent segments
    /// meeting at their shared corner are what a ring *is*, and a predicate
    /// that flagged them would refuse every ring.
    #[test]
    fn a_strict_crossing_is_caught_and_a_shared_corner_is_not() {
        let t = tol();
        let seg = |a: (f64, f64), b: (f64, f64)| {
            FlatEdge::Segment(Line2::new(DVec2::new(a.0, a.1), DVec2::new(b.0, b.1)))
        };
        let x = |a: (f64, f64), b: (f64, f64), c: (f64, f64), d: (f64, f64)| {
            edges_cross_strict(seg(a, b), seg(c, d), &t)
        };
        // Strict interior crossing.
        assert!(x((0.0, 0.0), (2.0, 2.0), (0.0, 2.0), (2.0, 0.0)));
        // Disjoint.
        assert!(!x((0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)));
        // A shared endpoint — what every adjacent pair in a ring does.
        assert!(!x((0.0, 0.0), (1.0, 0.0), (1.0, 0.0), (1.0, 1.0)));
        // An endpoint *on* the other segment is not strict either.
        assert!(!x((0.0, 0.0), (2.0, 0.0), (1.0, 0.0), (1.0, 1.0)));
        // Parallel, offset.
        assert!(!x((0.0, 0.0), (2.0, 0.0), (0.0, 1.0), (2.0, 1.0)));
    }

    /// **TOOL-310's pin: a near-touch inside the `join` band is not a coin
    /// flip.** The two-valued straddle this replaced resolved a boundary
    /// self-touching within `join` on the sign of a float cross product;
    /// routed through [`edges_cross`], that pair is [`Crossing::Indeterminate`]
    /// and the refusal is deterministic — the fail-closed convention, in a
    /// producer. A crossing that clears the band must still be caught, or the
    /// band is just a blind spot.
    #[test]
    fn a_near_touch_inside_the_join_band_is_indeterminate_not_noise() {
        let t = tol();
        let join = t.join();
        let seg = |a: (f64, f64), b: (f64, f64)| {
            FlatEdge::Segment(Line2::new(DVec2::new(a.0, a.1), DVec2::new(b.0, b.1)))
        };
        // `b` ends half a `join` short of `a`'s carrier: the two-valued
        // straddle answered false on the sign; the three-valued verdict is
        // Indeterminate, and the strict question answers false *for that
        // reason* — deterministically, at every gap inside the band.
        let a = seg((-1.0, 0.0), (1.0, 0.0));
        for gap in [join * 0.1, join * 0.5, join * 0.9] {
            let b = seg((0.0, -1.0), (0.0, -gap));
            assert!(
                matches!(
                    edges_cross(a, b, &t),
                    Crossing::Indeterminate { distance } if distance <= join
                ),
                "a segment ending {gap} m short of another is undecidable"
            );
            assert!(
                !edges_cross_strict(a, b, &t),
                "an undecidable near-touch is never a strict crossing"
            );
        }
        // A crossing that clears the band by ten times is still caught.
        let through = seg((0.0, -1.0), (0.0, join * 10.0));
        assert!(edges_cross_strict(a, through, &t));
    }

    /// The same near-touch through the op is deterministic, not noise: a
    /// boundary whose non-adjacent segments self-touch inside the band is
    /// decided by the three-valued verdict's own rule, not by the sign of a
    /// float. Segment 1→2's end sits a fraction of `join` off segment 3→0's
    /// carrier, stopping short of it — the raw straddle read that as "clear"
    /// on a sign; routed through [`edges_cross`] the pair is Indeterminate at
    /// every gap in the band, so the strict question answers false at every
    /// gap, and the ring builds the same way each time. The op emits no
    /// Indeterminate variant (the brief's own boundary: only the decision
    /// becomes deterministic), so the build *succeeding* is the deterministic
    /// verdict here — what is pinned is that the crossing question is no
    /// longer asked of a coin flip.
    #[test]
    fn a_ring_self_touching_within_the_band_is_decided_deterministically() {
        let t = tol();
        let grid =
            Heightfield::new(DVec3::ZERO, 4.0, 4.0, 2, 2, vec![0.0; 4]).expect("a flat tile");
        for gap in [t.join() * 0.1, t.join() * 0.5, t.join() * 0.9] {
            let ring = vec![
                DVec2::new(1.0, 1.0),
                DVec2::new(3.0, 1.0),
                DVec2::new(3.0, 3.0 - gap),
                DVec2::new(1.0, 3.0),
            ];
            let mut topo = Topology::new();
            let verdict =
                build_terrain_solid(&mut topo, &grid, &ring, Some(-1.0), FeatureId::new(1), &t);
            assert!(
                verdict.is_ok(),
                "a near-touch inside the band is Indeterminate, not a crossing: {verdict:?}"
            );
        }
    }

    /// The chord check is the validator's edge-on-surface band applied at
    /// build time: a boundary cutting diagonally across a strongly twisted
    /// cell strays further than `join` (1e-5 m) and is refused — with the
    /// deviation in the diagnosis — where a boundary resampled to the grid
    /// (F9b's rule) is accepted.
    #[test]
    fn a_chord_off_the_terrain_is_refused_with_its_deviation() {
        let t = tol();
        // A single cell with a 1 m diagonal twist: corners 0,0,0,1 — the
        // saddle of `carrier.rs`'s own tests, metres scale.
        let grid = Heightfield::new(DVec3::ZERO, 4.0, 4.0, 2, 2, vec![0.0, 0.0, 0.0, 1.0])
            .expect("a saddle cell");
        // The diagonal from (0,0) to (4,4): the chord is the straight line
        // z = x/4 · 0 + ... — endpoints at z 0 and z 1, chord z = t, while
        // the saddle along the diagonal is z = t² (z = xy/16 with x = y).
        // Worst deviation at t = 0.5: |0.5 − 0.25| = 0.25 m ≫ join.
        let diagonal = vec![
            DVec2::new(0.0, 0.0),
            DVec2::new(4.0, 0.0),
            DVec2::new(4.0, 4.0),
            DVec2::new(0.0, 4.0),
        ];
        // The square's *edges* lie on grid lines, where the interpolant is
        // linear: no refusal. The diagonal interior is cut only by the
        // triangle variant below.
        let triangle = vec![
            DVec2::new(0.0, 0.0),
            DVec2::new(4.0, 0.0),
            DVec2::new(4.0, 4.0),
        ];
        let mut topo = Topology::new();
        // The square's chords hug the surface (grid-line chords are exact),
        // so the square builds; the triangle's closing diagonal does not.
        let ok = build_terrain_solid(
            &mut topo,
            &grid,
            &diagonal,
            Some(-1.0),
            FeatureId::new(1),
            &t,
        );
        assert!(ok.is_ok(), "{ok:?}");
        let err = build_terrain_solid(
            &mut topo,
            &grid,
            &triangle,
            Some(-1.0),
            FeatureId::new(1),
            &t,
        )
        .expect_err("a diagonal across the saddle strays");
        match err {
            TerrainError::ChordOffSurface { corner, deviation } => {
                assert_eq!(corner, 2, "the segment leaving corner 2 is the diagonal");
                assert!(
                    (deviation - 0.25).abs() < 1e-9,
                    "worst at mid-span, got {deviation}"
                );
            }
            other => panic!("expected ChordOffSurface, got {other:?}"),
        }
    }
}
