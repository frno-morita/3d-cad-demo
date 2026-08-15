//! Contours of a [`Heightfield`]: marching squares over the grid at a chosen
//! z-interval, minted as open and closed polylines in model space. Task
//! `TOOL-142` — the "and curves" half of the Stockholm ground ask, the
//! document-curve counterpart of the terrain solid `terrain.rs` builds.
//!
//! # Why marching squares, and why over the samples rather than the mesh
//!
//! A heightfield cell is a **bilinear patch** — the surface
//! [`Heightfield`](crate::kernel::topo::Heightfield) interpolates between its
//! four corner samples — so the level set at elevation *h* inside one cell is
//! found exactly, not approximated: along each cell edge the interpolant is
//! linear, so a level crossing is a single division, and between the crossings
//! of one cell it is one straight chord. That is the honest level set of the
//! surface the document holds: **every emitted corner evaluates back onto the
//! terrain within [`Tolerance::linear`]**, because it was *computed* on the
//! interpolant, not re-sampled from a display mesh. The display stride
//! (`TOOL-145`) is deliberately not read here — contours are not a LOD knob,
//! and the contract test at the bottom of this file pins that as an *asserted
//! invariant* rather than a comment (`TOOL-197`): the output of
//! [`contour_heightfield`] is identical for a grid read directly and for the
//! same grid behind a display-mesh build at stride 1 and stride 64 — the
//! re-tessellation `TOOL-146` performs can never feed back into contour
//! extraction, which is precisely the failure mode "a contour that changes
//! shape as the camera moves" names. The signature takes the grid, not the
//! mesh, and the test exists so that stays true.
//!
//! # The level is perturbed, and that is the whole numerical story
//!
//! A level that lands **exactly on a grid sample** is the degenerate case of
//! marching squares: the crossing sits at a corner, the cell emits a
//! zero-length chord, and two cells meeting at that sample disagree about
//! which of them owns it. The classical answer is to refuse or to nudge; this
//! module **nudges**, by `linear()` — a hundredth of the `join()` band, a
//! tenth of a micrometre at the default tolerance — which is:
//!
//! - **small enough** that no contour anyone draws moves measurably (a
//!   contour is read to the metre, not the micrometre), and
//! - **large enough** that no two distinct levels ever collide: the interval
//!   is refused below `1e3 · linear()`, four orders of magnitude above the
//!   nudge, so contours of successive levels cannot merge into one another.
//!
//! The nudge is applied once per level, not per cell, so every cell of one
//! level agrees on which side of a shared sample the level sits — the seams
//! below join by construction.
//!
//! # Segments are shared, so polylines join exactly
//!
//! Each crossing is computed **once per grid edge** and memoised, so the two
//! cells that share an edge emit the *same* `DVec3` — the marching-squares
//! seam problem answered by construction rather than by a tolerance weld. A
//! weld would be the alternative: compute per cell and rejoin afterwards,
//! which is a second, approximate definition of the same point, and the
//! reason contour code in the wild has a "snapping" parameter. This module
//! has none. The chains are then linked by exact point equality: a cell edge
//! on the grid boundary has one owner, so its crossing is an open end;
//! interior crossings have two, so they close. A chain that comes back to its
//! own start is a closed ring, minted through
//! [`DrawnCurve::closed_polyline`](crate::model::DrawnCurve::closed_polyline);
//! one that ends on the boundary is open.
//!
//! # What this is not
//!
//! Not a NURBS fit, not smoothing, not simplification: polylines at the
//! grid's own crossings are the level set, and a smoothed contour is a later
//! row with its own tolerance story. Not a new curve type: the output is
//! `Vec<DVec3>` chains, one per chain, handed to the existing
//! [`DrawnCurve`](crate::model::DrawnCurve) constructors. And not a render
//! producer: the curves enter the document and the existing curve producer
//! draws them like any other.
//!
//! # The seam: one chain carries exactly one level, and the run carries the
//! whole family it walked
//!
//! Every chain in one run's output sits at a single elevation, because the
//! walk marches one nudged level at a time and a chain never crosses cells
//! the level does not. The chain **carries** that level — the un-nudged
//! family member, stamped at mint, [`ContourChain::level`] — and the tests
//! assert every corner agrees with it within `2·linear()`. This is the seam
//! additive producers hang off (`TOOL-175`): an index-contour rule reads the
//! level to decide a weight, and a contour label reads it to know what text
//! to mint, and **neither re-marches the grid** — the extraction above is
//! the one answer to "where are the contours", and a label or weight that
//! re-walked the samples would be two answers to one question. The nudge
//! (`linear()`) is below the contour's own reading tolerance, so a label
//! that prints the level prints the un-nudged family member the user typed,
//! not the nudge — which is exactly what carrying it guarantees: the corners
//! sit *at* the nudge, so a level read off one would print it.
//!
//! The run carries the family too (`TOOL-199`): [`ContourOutcome::levels`]
//! is every level the walk marched, ascending, un-nudged, **including the
//! levels that crossed nothing** — a level nudged above the range top yields
//! no chain, and without the family beside the chains that drop was silent:
//! `Contour 5` over terrain topping at exactly 100.00 m said nothing about
//! the 100 m line. The command's report now names it ("above the terrain").

use crate::kernel::tol::Tolerance;
use crate::kernel::topo::Heightfield;
use glam::DVec3;
use std::collections::HashMap;
use std::fmt;

/// Why a contour run was refused.
///
/// A `Result` rather than an `Option`, matching
/// [`TerrainError`](super::terrain::TerrainError) and
/// [`ExtrudeError`](super::extrude::ExtrudeError): these are *modelling*
/// failures a tool has to explain to the user ("the interval is finer than
/// the tolerance permits"), not numerical ones with a single obvious cause.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ContourError {
    /// The interval is not finite, or is below the band two successive levels
    /// need to stay separable — see the module header. A contour every
    /// micrometre is not a drawing anyone can read, and at the nudge scale
    /// two levels would merge.
    IntervalTooSmall {
        /// What was asked for, in metres.
        interval: f64,
    },
    /// The base elevation is not finite, so no level can be derived from it.
    NonFiniteBase,
}

impl fmt::Display for ContourError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::IntervalTooSmall { interval } => write!(
                f,
                "the contour interval {interval} m is finer than the tolerance permits"
            ),
            Self::NonFiniteBase => write!(f, "the contour base elevation is not finite"),
        }
    }
}

impl std::error::Error for ContourError {}

/// One extracted chain: its corners in order, whether it closes, and the
/// family level it was walked at.
///
/// The two mint differently — a closed ring goes through
/// `closed_polyline`, an open one through `polyline` — and the difference is
/// load-bearing: a ring is stored with its first corner once and draws its
/// closing side (`3.6`), while an open chain ends on the grid boundary.
#[derive(Clone, Debug, PartialEq)]
pub struct ContourChain {
    /// The corners, in walk order. Model space, f64.
    pub points: Vec<DVec3>,
    /// Does the last corner join back to the first?
    pub closed: bool,
    /// The family level this chain was walked at — the un-nudged
    /// `base + k·interval`, which is the elevation the user typed the family
    /// in. Carried rather than re-derived because the corners sit at the
    /// *nudged* level `linear()` above it: a label printing a corner's z
    /// would print the nudge, and a caller re-deriving the level from one
    /// would be a second answer to the question this field is the one answer
    /// to.
    pub level: f64,
}

impl ContourChain {
    /// The elevation this chain sits at — the family level it was walked at,
    /// not a corner read. One chain carries exactly one level by
    /// construction (`assert_on_surface` pins every corner to it within
    /// `2·linear()`), and this is the level the label producer (`TOOL-175`)
    /// prints and the index-contour rule compares against the family
    /// interval — the un-nudged family member the user typed, never the
    /// nudge.
    pub fn level(&self) -> f64 {
        self.level
    }
}

/// What one [`contour_heightfield`] run walked, beside the chains it found.
///
/// `chains` is the level set, as before. `levels` is the walked family
/// itself: every `base + k·interval` the walk marched, in ascending order,
/// **whether or not it crossed the terrain**. That second half is why the
/// field exists (`TOOL-199`): a level nudged above the range top yields no
/// chain and no other trace, so a report derived from the chains alone
/// cannot say "12 contours at 11 levels (100 m above the terrain)" — the
/// `Contour 5` run over terrain topping at exactly 100.00 m silently dropped
/// the 100 m line. With the family here the caller counts levels, measures
/// the gap between the top chain and the top level, and names what fell
/// above (or below) the terrain.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContourOutcome {
    /// The extracted chains, in walk (level-ascending) order.
    pub chains: Vec<ContourChain>,
    /// The walked levels, ascending, un-nudged — the family the interval,
    /// base and range derived, including every level that crossed nothing.
    pub levels: Vec<f64>,
}

impl ContourOutcome {
    /// Flattening convenience for the caller that wants the level set alone:
    /// the chains, exactly as `contour_heightfield` returned them before
    /// `TOOL-199`. The levels are dropped, so a caller that would report
    /// against the family takes the struct, not this.
    pub fn into_chains(self) -> Vec<ContourChain> {
        self.chains
    }
}

/// Walk `grid` and extract the level sets at every multiple of `interval`
/// (offset by `base_elevation`) that the terrain's own z-range crosses, as
/// chains of corners in model space.
///
/// `base_elevation` of `None` anchors the levels on zero: `Contour 5` over a
/// site whose heights run 12–38 m produces levels at 15, 20, 25, 30, 35. A
/// `Some` base shifts the whole family — `Contour 5 Base=12` produces 17, 22,
/// 27, 32, 37. The interval is in metres and must clear `1e3 ·
/// tol.linear()`; the module header says why that band and not a smaller one.
///
/// The chains are the level set of the **bilinear interpolant**, so every
/// corner lies on the surface within `tol.linear()` — the invariant the tests
/// assert by evaluating each corner back through the grid.
///
/// A grid whose range crosses no level yields **no chains and no error**: a
/// flat site at one elevation is not a failure, it is a site with no
/// contours at this interval, and the caller reports the count it minted —
/// against [`ContourOutcome::levels`], which names the family it walked even
/// when every level crossed nothing.
pub fn contour_heightfield(
    grid: &Heightfield,
    interval: f64,
    base_elevation: Option<f64>,
    tol: &Tolerance,
) -> Result<ContourOutcome, ContourError> {
    // The nudge band, and the interval floor, are both stated against
    // `linear()` — the module header's whole numerical argument lives in
    // these two numbers.
    let nudge = tol.linear();
    if !(interval.is_finite() && interval >= 1.0e3 * nudge) {
        return Err(ContourError::IntervalTooSmall { interval });
    }
    let base = match base_elevation {
        Some(base) if base.is_finite() => base,
        Some(_) => return Err(ContourError::NonFiniteBase),
        None => 0.0,
    };

    // The z-range the levels must span. The samples are absolute z values
    // (the `Heightfield` type's contract), so the range is over the samples
    // directly; `origin.z` is not added — `tess::grid_point` and the
    // validator read the same numbers.
    let elevations = grid.elevations();
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for &z in elevations {
        lo = lo.min(z);
        hi = hi.max(z);
    }
    if !(lo.is_finite() && hi.is_finite()) {
        // A constructed grid holds only finite samples, so this is
        // unreachable; refused rather than unwrapped, for `contour`'s reason.
        return Err(ContourError::IntervalTooSmall { interval });
    }

    // The levels: every multiple of `interval` offset by `base` strictly
    // inside the range, each nudged by `linear()` so none lands exactly on a
    // sample. Nudging *up* — the direction is arbitrary, but it must be one
    // direction, so every cell agrees.
    //
    // The nudge moves each level *off* the sample grid, which is exactly what
    // excludes a level sitting at the range's own endpoints: k=first at
    // base+k·interval == lo is nudged up into the interior and crosses, and
    // k=last at == hi is nudged above every sample and crosses nothing. So the
    // walked family is the levels at `base + k·interval` for k in
    // [first, last], *as seen through the nudge* — a level exactly at the
    // range top yields no contour, which is the honest reading of "strictly
    // inside": the terrain reaches that height at isolated samples, and a
    // contour through a sample is the degenerate case the nudge exists to
    // avoid. The count invariant the brief names ("within one of R/h") is
    // exactly this fencepost, and the tests assert it as such.
    //
    // The family is recorded as it is walked, un-nudged and ascending — a
    // level that crossed nothing leaves no other trace, and
    // `ContourOutcome::levels` is the one place the drop is visible
    // (`TOOL-199`).
    let first = ((lo - base) / interval).ceil() as i64;
    let last = ((hi - base) / interval).floor() as i64;
    let mut chains = Vec::new();
    let mut levels = Vec::new();
    for k in first..=last {
        let family_level = base + k as f64 * interval;
        // A nudged level can land above the top sample (when
        // `base + k·interval == hi`): march it and it yields nothing, which
        // is the correct contour for a level the terrain never reaches — and
        // the level still lands in `levels`, so the caller can say so.
        march(grid, family_level + nudge, family_level, &mut chains);
        levels.push(family_level);
    }
    Ok(ContourOutcome { chains, levels })
}

// ---------------------------------------------------------------------------
// Marching squares, over the samples.
//
// The walk below is deliberately allocation-light: one pass per level, the
// crossing memo allocated per level, and the chain-link over a map from the
// crossing point to the chains touching it. A Stockholm tile is a million
// cells; the work is linear in cells crossed, not in cells.
// ---------------------------------------------------------------------------

/// One crossing, memoised per level: the grid edge it sits on and the point.
///
/// A grid edge is addressed by the sample at its low end and a direction, so
/// `(i, j, East)` is the edge from `(i, j)` to `(i+1, j)` and `(i, j, North)`
/// the edge from `(i, j)` to `(i, j+1)`. Each interior edge has exactly two
/// cells beside it; each boundary edge has one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Edge {
    i: usize,
    j: usize,
    dir: Dir,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Dir {
    East,
    North,
}

/// The one-cell lookup table: given the four corners' above/below pattern,
/// which pairs of cell edges the level crosses. Indexed by the 4-bit case
/// (SW, SE, NE, NW as bits 0..3), each entry a list of `(edge_a, edge_b)`
/// chord pairs — empty for the two uniform cases, one chord for the eight
/// single-crossing cases, two for the two saddles.
///
/// The saddle rule is the patch's own **centre sign** (the brief's rule):
/// the two chords hug the two diagonal corners on the OPPOSITE side of the
/// level from the centre. Derivation, stated once so the table below is never
/// re-inverted by hand: the bilinear patch's unique interior critical point
/// is its centre (no pure second partials; the centre's value is the corner
/// mean), so the separatrix of the saddle is the level through the centre.
/// A level *above* the centre separates the centre from the below corners,
/// and its two branches therefore wrap the two **above** corners — hug, not
/// join: straight chords across one cell cannot separate diagonal corner
/// pairs (both diagonal separations are the same X), they can only hug one
/// pair of corners or the other. Centre below is the mirror. Tested on the
/// `saddle()` fixture below, with edge-identity assertions that fail under
/// the inverted table.
fn cell_chords(case: usize, centre_above: bool) -> &'static [(u8, u8)] {
    // Cell edges, numbered: 0 = south (SW–SE), 1 = east (SE–NE), 2 = north
    // (NE–NW), 3 = west (NW–SW). A chord joins two.
    const S: u8 = 0;
    const E: u8 = 1;
    const N: u8 = 2;
    const W: u8 = 3;
    match case {
        0 | 15 => &[],
        1 | 14 => &[(W, S)],
        2 | 13 => &[(S, E)],
        3 | 12 => &[(W, E)],
        4 | 11 => &[(E, N)],
        6 | 9 => &[(S, N)],
        7 | 8 => &[(W, N)],
        // The saddles: corners alternate. Case 5 = SW and NE above, 10 = SE
        // and NW above. The centre's sign picks which diagonal corner pair
        // the chords hug — the pair on the OPPOSITE side of the level from
        // the centre (derivation at the module comment above). Case 5: the
        // (W,S) chord hugs SW and (E,N) hugs NE — the SW/NE pair — so those
        // two belong to the centre-BELOW arm, and vice versa.
        5 => {
            if centre_above {
                &[(S, E), (N, W)]
            } else {
                &[(W, S), (E, N)]
            }
        }
        10 => {
            if centre_above {
                &[(W, S), (E, N)]
            } else {
                &[(S, E), (N, W)]
            }
        }
        _ => unreachable!("a 4-bit case is 0..=15"),
    }
}

/// Run one level over the grid, appending its chains to `out`. `level` is
/// the nudged walk height; `family_level` is the un-nudged family member it
/// came from, stamped on every chain the level yields (`ContourChain::level`
/// is the one place the un-nudged value survives — the corners sit at the
/// nudge).
fn march(grid: &Heightfield, level: f64, family_level: f64, out: &mut Vec<ContourChain>) {
    let (cols, rows) = grid.dimensions();
    let (dx, dy) = grid.spacing();
    let origin = grid.origin();
    let z = grid.elevations();
    let at = |i: usize, j: usize| z[j * cols + i];

    // The crossing on each crossed grid edge, computed once — the seam
    // argument the module header makes. Keyed by the edge, valued by the
    // model-space point.
    let mut crossings: HashMap<Edge, DVec3> = HashMap::new();
    let mut crossing_at = |edge: Edge| -> DVec3 {
        if let Some(&p) = crossings.get(&edge) {
            return p;
        }
        let (i, j) = (edge.i, edge.j);
        // The two endpoints and their heights, and the linear parameter of
        // the crossing between them. `level` is nudged off every sample, so
        // `t` is strictly inside `(0, 1)` and the division never sees a zero
        // denominator from a level equal to both endpoints.
        let (p, q) = match edge.dir {
            Dir::East => (
                DVec3::new(origin.x + i as f64 * dx, origin.y + j as f64 * dy, at(i, j)),
                DVec3::new(
                    origin.x + (i + 1) as f64 * dx,
                    origin.y + j as f64 * dy,
                    at(i + 1, j),
                ),
            ),
            Dir::North => (
                DVec3::new(origin.x + i as f64 * dx, origin.y + j as f64 * dy, at(i, j)),
                DVec3::new(
                    origin.x + i as f64 * dx,
                    origin.y + (j + 1) as f64 * dy,
                    at(i, j + 1),
                ),
            ),
        };
        let t = (level - p.z) / (q.z - p.z);
        let point = p + (q - p) * t;
        crossings.insert(edge, point);
        point
    };

    // The chords, as (point, point) pairs with each point's grid edge beside
    // it for linking. Each cell of the 4-bit case table yields its chords.
    //
    // A chord endpoint carries its `Edge` because linking is by *shared grid
    // edge*: two chords whose endpoints sit on the same edge meet at the same
    // memoised point, and the edge is what proves it without a coordinate
    // comparison (f64 keys do not hash, and a tolerance weld is exactly what
    // this design refuses).
    let mut chords: Vec<(Edge, DVec3, Edge, DVec3)> = Vec::new();
    for j in 0..rows - 1 {
        for i in 0..cols - 1 {
            let (zsw, zse, zne, znw) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
            // Above/below against the nudged level: strict, so a sample never
            // sits exactly on the level (the nudge's whole job).
            let case = usize::from(zsw > level)
                | usize::from(zse > level) << 1
                | usize::from(zne > level) << 2
                | usize::from(znw > level) << 3;
            // The cell's four edges, in the numbering `cell_chords` uses.
            let edges = [
                Edge {
                    i,
                    j,
                    dir: Dir::East,
                }, // south
                Edge {
                    i: i + 1,
                    j,
                    dir: Dir::North,
                }, // east
                Edge {
                    i,
                    j: j + 1,
                    dir: Dir::East,
                }, // north
                Edge {
                    i,
                    j,
                    dir: Dir::North,
                }, // west
            ];
            let centre = 0.25 * (zsw + zse + zne + znw);
            for &(a, b) in cell_chords(case, centre > level) {
                let (ea, eb) = (edges[a as usize], edges[b as usize]);
                chords.push((ea, crossing_at(ea), eb, crossing_at(eb)));
            }
        }
    }

    // Link the chords into chains. Each crossing edge borders at most two
    // chords (one per adjacent cell); an edge bordering one is a chain end on
    // the boundary. Build edge -> chord-index list, then walk.
    let mut by_edge: HashMap<Edge, Vec<usize>> = HashMap::new();
    for (index, &(ea, _, eb, _)) in chords.iter().enumerate() {
        by_edge.entry(ea).or_default().push(index);
        by_edge.entry(eb).or_default().push(index);
    }

    let mut used = vec![false; chords.len()];
    for start in 0..chords.len() {
        if used[start] {
            continue;
        }
        // Walk an open chain from one boundary end, or a closed ring from
        // anywhere. First: is `start` on an open end? An open chain has two
        // chords touching a singly-owned edge; walk from either such chord.
        // Simplest correct walk: start a chain at `start`, extend both ways.
        let mut chain: Vec<DVec3> = Vec::new();
        let mut closed = false;
        used[start] = true;
        let (ea, pa, eb, pb) = chords[start];
        chain.push(pa);
        chain.push(pb);
        // Extend from the front (through edge `eb`) and then from the back
        // (through edge `ea`), each time following the shared edge to the
        // next unused chord.
        let mut front_edge = eb;
        loop {
            let next = by_edge[&front_edge].iter().copied().find(|&n| !used[n]);
            match next {
                Some(n) => {
                    used[n] = true;
                    let (na, npa, nb, npb) = chords[n];
                    // The shared edge is `front_edge`; the new chord's far
                    // endpoint is the other one.
                    let (far_edge, far_point) = if na == front_edge {
                        (nb, npb)
                    } else {
                        (na, npa)
                    };
                    chain.push(far_point);
                    front_edge = far_edge;
                }
                None => break,
            }
        }
        let mut back_edge = ea;
        loop {
            let next = by_edge[&back_edge].iter().copied().find(|&n| !used[n]);
            match next {
                Some(n) => {
                    used[n] = true;
                    let (na, npa, nb, npb) = chords[n];
                    let (far_edge, far_point) = if na == back_edge {
                        (nb, npb)
                    } else {
                        (na, npa)
                    };
                    chain.insert(0, far_point);
                    back_edge = far_edge;
                }
                None => break,
            }
        }
        // A chain whose two ends meet — the front and back edges are the same
        // edge, meaning the walk came back to where it started — is a ring.
        // The memoised crossing makes the two end *points* identical, so the
        // test is on the edge, and the duplicated closing corner comes off.
        if front_edge == back_edge && chain.len() >= 3 {
            closed = true;
            chain.pop(); // the repeated start corner
        }
        // A chain of two corners is a single chord — a legal open contour.
        // One of one corner cannot occur: every chord has two endpoints.
        if chain.len() >= 2 {
            out.push(ContourChain {
                points: chain,
                closed,
                level: family_level,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::geotrait::ParametricSurface;
    use crate::kernel::topo::Surface;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    /// Evaluate the terrain back at a corner — the level-set invariant's
    /// other half. `subs` is the surface's own evaluation, the one the
    /// validator trusts.
    fn height_at(grid: &Heightfield, p: DVec3) -> f64 {
        let surface = Surface::Heightfield(grid.clone());
        surface.subs(p.x - grid.origin().x, p.y - grid.origin().y).z
    }

    /// Every corner of every chain lies on the surface within `linear()`, and
    /// every corner of one chain sits at one level — the two halves of the
    /// invariant the module header states, asserted once here so each
    /// geometric test gets them for free. The level is read off the *chain*
    /// rather than passed in, because a run yields several levels and each
    /// chain carries exactly one by construction — the un-nudged family
    /// member, so the corner band around it is `2·linear()` (corners sit one
    /// nudge above it) exactly as it was when the level came off a corner.
    fn assert_on_surface(grid: &Heightfield, chains: &[ContourChain]) {
        let t = tol();
        for chain in chains {
            let level = chain.level();
            for &p in &chain.points {
                let back = height_at(grid, p);
                assert!(
                    (back - p.z).abs() <= t.linear(),
                    "corner {p:?} is {back} on the surface, off by more than linear"
                );
                assert!(
                    (p.z - level).abs() <= 2.0 * t.linear(),
                    "corner at {} is not at its chain's level {level}",
                    p.z
                );
            }
        }
    }

    /// A planar ramp: z = x over a 4 m × 4 m grid of 1 m cells. The level
    /// sets are straight, vertical, equally spaced lines — the case where
    /// marching squares has nothing to hide behind, so a wrong chord is a
    /// wrong answer with no approximation to blame.
    #[test]
    fn a_planar_ramp_yields_straight_equally_spaced_lines() {
        let t = tol();
        // z[i + 5j] = i, at spacing 1: a ramp along +x, 0..=4.
        let grid = Heightfield::new(
            DVec3::ZERO,
            1.0,
            1.0,
            5,
            5,
            (0..25).map(|k| (k % 5) as f64).collect(),
        )
        .expect("a ramp grid");
        let outcome = contour_heightfield(&grid, 1.0, None, &t).expect("a legal interval");
        let chains = &outcome.chains;

        // Levels at k·1 strictly inside [0, 4] after the nudge: k = 0, 1, 2,
        // 3 — k=4 lands at 4+nudge, above the top sample, and yields nothing.
        // So four lines, at x ≈ 0, 1, 2, 3. The count is within one of
        // R/h = 4 either way, which is the invariant the brief names; the
        // exact family is the fencepost the module header states.
        assert_eq!(
            chains.len(),
            4,
            "levels 0..=3 cross; 4 is nudged off the top"
        );
        // The walked family is all five multiples: the level the nudge pushed
        // off the top is IN the report (`TOOL-199`), un-nudged and ascending.
        assert_eq!(outcome.levels, vec![0.0, 1.0, 2.0, 3.0, 4.0]);
        for (index, chain) in chains.iter().enumerate() {
            assert!(!chain.closed, "a ramp contour ends on the boundary");
            assert_eq!(chain.level(), index as f64, "the un-nudged family level");
            let level = index as f64 + t.linear();
            // Each corner sits at x == level: the ramp reproduces a plane
            // exactly, so the crossing is the exact x, not an approximation.
            for &p in &chain.points {
                assert!(
                    (p.x - level).abs() <= 2.0 * t.linear(),
                    "corner at x={} on the level-{level} line",
                    p.x
                );
            }
            // The line spans the grid's 4 m depth: its extreme y corners are
            // the two boundary crossings.
            let (ymin, ymax) = chain
                .points
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                    (lo.min(p.y), hi.max(p.y))
                });
            assert!((ymin - 0.0).abs() <= t.linear());
            assert!((ymax - 4.0).abs() <= t.linear());
            // And it is *straight*: every corner has the same x, which the
            // assertion above already pinned — collinearity is the constant-x.
        }
        assert_on_surface(&grid, chains);
    }

    /// A closed hill — a cone peaking at the grid's centre — yields closed
    /// loops: the level set of a hill is a ring, and a ring that the walk
    /// fails to close is the seam bug the memoised crossings exist to
    /// prevent.
    #[test]
    fn a_closed_hill_yields_closed_loops() {
        let t = tol();
        // A 9x9 grid over 8 m × 8 m, peaking at 4 m at the centre (4, 4):
        // z = 4 - dist((i,j),(4,4)) clamped at 0. Rings at 1, 2, 3.
        let z: Vec<f64> = (0..81)
            .map(|k| {
                let (i, j) = (k % 9, k / 9);
                let d = (i as f64 - 4.0).hypot(j as f64 - 4.0);
                (4.0 - d).max(0.0)
            })
            .collect();
        let grid = Heightfield::new(DVec3::ZERO, 1.0, 1.0, 9, 9, z).expect("a hill");
        let outcome = contour_heightfield(&grid, 1.0, None, &t).expect("a legal interval");
        let chains = &outcome.chains;

        // Levels k·1 inside [0, 4] after the nudge: k = 0, 1, 2, 3 — the
        // base ring at z=0 is the *boundary* of the hill's support and the
        // nudge pulls k=0 up into it, so it closes too; k=4 is nudged off the
        // summit. Four rings, and the count (4) is within one of R/h = 4.
        assert_eq!(
            chains.len(),
            4,
            "levels 0..=3 close; 4 is nudged off the summit"
        );
        assert_eq!(outcome.levels, vec![0.0, 1.0, 2.0, 3.0, 4.0]);
        for chain in chains {
            assert!(chain.closed, "a hill contour closes");
            assert!(chain.points.len() >= 3, "a ring has at least three corners");
        }
        assert_on_surface(&grid, chains);
        // A ring whose cells were stitched on a wrong diagonal is not planar
        // — the guard that sees connectivity at scale, where per-cell edge
        // bookkeeping does not reach.
        assert_coplanar(chains);
    }

    /// The count invariant the brief names: at interval *h* over a z-range
    /// *R*, the number of contours is within one of *R/h* — the fencepost of
    /// "a level at each end" against "levels strictly inside".
    #[test]
    fn the_contour_count_is_within_one_of_the_range_over_the_interval() {
        let t = tol();
        let grid = Heightfield::new(
            DVec3::ZERO,
            1.0,
            1.0,
            5,
            5,
            (0..25).map(|k| (k % 5) as f64 * 0.5).collect(),
        )
        .expect("a ramp 0..=2");
        let outcome = contour_heightfield(&grid, 0.5, None, &t).expect("legal");
        let range = 2.0_f64;
        let expect = range / 0.5;
        assert!(
            (outcome.chains.len() as f64 - expect).abs() <= 1.0,
            "{} contours over range {range} at interval 0.5",
            outcome.chains.len()
        );
    }

    /// Which of the cell's four edges (S/E/N/W as the module's constants)
    /// a chain endpoint sits on, classified against the grid geometry up to
    /// `linear()`. This is the assertion the on-surface helper cannot give:
    /// both saddle diagonals are on the surface at the level, so only edge
    /// identity distinguishes the correct connectivity from the inverted X.
    fn endpoint_edge(grid: &Heightfield, p: DVec3) -> char {
        let (dx, dy) = grid.spacing();
        let (cols, rows) = grid.dimensions();
        let o = grid.origin();
        let checks = [
            ('S', (p.y - o.y).abs()),
            ('N', (p.y - (o.y + (rows - 1) as f64 * dy)).abs()),
            ('W', (p.x - o.x).abs()),
            ('E', (p.x - (o.x + (cols - 1) as f64 * dx)).abs()),
        ];
        checks
            .iter()
            .filter(|(_, d)| *d <= 1.0e-9)
            .map(|&(e, _)| e)
            .next()
            .unwrap_or_else(|| panic!("endpoint {p:?} sits on no grid boundary edge"))
    }

    /// The sorted pair of edges one two-corner chain joins.
    fn chain_edge_pair(grid: &Heightfield, chain: &ContourChain) -> (char, char) {
        assert_eq!(chain.points.len(), 2, "one chord per chain");
        let mut edges = [
            endpoint_edge(grid, chain.points[0]),
            endpoint_edge(grid, chain.points[1]),
        ];
        edges.sort();
        (edges[0], edges[1])
    }

    /// Every corner of every chain is coplanar with its chain within
    /// `linear()`. The inverted saddle diagonal crosses the cell centre,
    /// whose height is O(slope·cell) off each branch's plane — a million
    /// times above this band, so the guard sees ANY wrong connectivity, not
    /// just one known swap. Chains of fewer than four corners are trivially
    /// coplanar and skipped.
    fn assert_coplanar(chains: &[ContourChain]) {
        let t = tol();
        for chain in chains {
            let n = chain.points.len();
            if n < 4 {
                continue;
            }
            let normal =
                (chain.points[1] - chain.points[0]).cross(chain.points[2] - chain.points[0]);
            let len = normal.length();
            if len <= t.linear() {
                continue; // a degenerate (collinear) start has no plane to assert
            }
            let normal = normal / len;
            for &p in &chain.points[3..] {
                assert!(
                    normal.dot(p - chain.points[0]).abs() <= t.linear(),
                    "corner {p:?} lies off its chain's plane — a connectivity
                     defect the on-surface assertion cannot see"
                );
            }
        }
    }

    /// The saddle rule on one alternating cell: `cell_chords`'s cases 5 and
    /// 10, pinned by *edge identity* for both case parities and both centre
    /// signs — the four configurations the inverted table gets wrong
    /// independently. The rule (derivation at `cell_chords`): the chords hug
    /// the two diagonal corners on the OPPOSITE side of the level from the
    /// centre. On-surface and chain-count assertions are kept as auxiliaries
    /// only — both diagonals satisfy them, which is exactly how the inverted
    /// table shipped green under TOOL-142.
    #[test]
    fn a_saddle_resolves_by_the_centre_sign() {
        let t = tol();
        // The level family is `base + k·interval + linear()`: with interval
        // 0.5 the nudged level sits at base + 1e-7, so base a hair under 0.5
        // puts the level just ABOVE the centre (0.5), and base a hair over
        // puts it just BELOW. The 4·linear margins are 4e-7 m — forty times
        // the f64 ulp at 0.5 (1.1e-16), so the level's side of the centre is
        // exact, not a rounding accident. One cell, one saddle, two chords.
        for &(z, above_pair, below_pair, case_name) in &[
            // Row-major layout z[i + cols·j]: SW=z[0], SE=z[1], NW=z[2],
            // NE=z[3]. Case 10 = SE,NW above. Centre below ⇒ the chords hug
            // the above corners SE, NW: chains (S,E) and (N,W).
            (
                [0.0, 1.0, 1.0, 0.0],
                [('E', 'S'), ('N', 'W')],
                [('S', 'W'), ('E', 'N')],
                "case 10",
            ),
            // Case 5 = SW,NE above. Centre below ⇒ hug SW, NE.
            (
                [1.0, 0.0, 0.0, 1.0],
                [('S', 'W'), ('E', 'N')],
                [('E', 'S'), ('N', 'W')],
                "case 5",
            ),
        ] {
            for &(base, centre, expected) in &[
                // interval 1.0, so k=0 is the family's only level:
                // base 0.5 ⇒ level 0.5+linear() (centre BELOW it);
                // base 0.5−1e-6 ⇒ level 0.4999991 (centre ABOVE it). Both
                // margins (1e-7 and 9e-7) clear the f64 ulp at 0.5 by
                // orders of magnitude.
                (0.5, "below", above_pair),
                (0.5 - 1.0e-6, "above", below_pair),
            ] {
                let grid = Heightfield::new(DVec3::ZERO, 4.0, 3.0, 2, 2, z.to_vec())
                    .expect("an alternating saddle");
                let outcome = contour_heightfield(&grid, 1.0, Some(base), &t).expect("legal");
                let chains = &outcome.chains;
                assert_eq!(
                    chains.len(),
                    2,
                    "{case_name}, centre {centre}: two chords across the saddle"
                );
                let mut pairs: Vec<(char, char)> =
                    chains.iter().map(|c| chain_edge_pair(&grid, c)).collect();
                pairs.sort();
                let mut expected = expected.to_vec();
                expected.sort();
                assert_eq!(
                    pairs, expected,
                    "{case_name}, centre {centre}: chords hug the corners on the \
                     opposite side of the level from the centre"
                );
                for chain in chains {
                    assert!(!chain.closed);
                }
                assert_on_surface(&grid, chains);
            }
        }
    }

    /// The refusals: an interval at or below the nudge band, and a
    /// non-finite base. Both are the caller's to explain to the user, so both
    /// name what was asked.
    #[test]
    fn an_interval_at_the_tolerance_and_a_non_finite_base_are_refused() {
        let t = tol();
        let grid =
            Heightfield::new(DVec3::ZERO, 1.0, 1.0, 2, 2, vec![0.0, 1.0, 1.0, 0.0]).expect("grid");
        assert!(matches!(
            contour_heightfield(&grid, t.linear(), None, &t),
            Err(ContourError::IntervalTooSmall { .. })
        ));
        assert!(matches!(
            contour_heightfield(&grid, f64::NAN, None, &t),
            Err(ContourError::IntervalTooSmall { .. })
        ));
        assert!(matches!(
            contour_heightfield(&grid, 1.0, Some(f64::INFINITY), &t),
            Err(ContourError::NonFiniteBase)
        ));
    }

    /// A flat site crosses no level and is not an error: the brief's "a flat
    /// site is a site with no contours", asserted so the caller's count
    /// report ("0 contours") is the honest sentence.
    #[test]
    fn a_flat_site_crosses_no_level_and_is_not_an_error() {
        let t = tol();
        let grid = Heightfield::new(DVec3::ZERO, 1.0, 1.0, 4, 4, vec![3.0; 16]).expect("flat");
        let outcome = contour_heightfield(&grid, 1.0, None, &t).expect("legal");
        assert!(
            outcome.chains.is_empty(),
            "z = 3 constant crosses no integer level"
        );
        assert_eq!(outcome.levels, vec![3.0], "the one walked level, uncrossed");
        // And one whose range *touches* levels exactly: z in {2, 4} on a
        // checkerboard, so every level 2, 3, 4 is a multiple of 1. The nudge
        // pulls 2 and 3 up into the interior (both crossed) and pushes 4
        // above the summit (nothing). Two *levels*, but each level's set is
        // several disjoint pieces — the checkerboard puts an isolated ring or
        // line around each peak and pit — so the assertion is on the levels
        // present, not a chain count that would bake in one topology.
        let grid = Heightfield::new(
            DVec3::ZERO,
            1.0,
            1.0,
            3,
            3,
            vec![2.0, 3.0, 2.0, 3.0, 4.0, 3.0, 2.0, 3.0, 2.0],
        )
        .expect("a hill 2..=4");
        let outcome = contour_heightfield(&grid, 1.0, None, &t).expect("legal");
        assert!(!outcome.chains.is_empty(), "levels 2 and 3 both cross");
        // The family is 2, 3, 4: 4 is the level the nudge pushed above the
        // summit — walked, uncrossed, and now reported (`TOOL-199`).
        assert_eq!(outcome.levels, vec![2.0, 3.0, 4.0]);
        // Every chain sits at one of the two crossed levels, on the surface.
        assert_on_surface(&grid, &outcome.chains);
    }

    /// The report the row exists for (`TOOL-199`): terrain topping at
    /// **exactly** a family level — the `Contour 5` case the brief names —
    /// mints no contour at that level, and the outcome still names it, so
    /// the caller can say "above the terrain" instead of dropping the line.
    #[test]
    fn a_level_at_the_range_top_is_walked_and_reported() {
        let t = tol();
        // The brief's own fixture, reduced: a ramp peaking at exactly
        // 100.00 m, contoured at 5 m. The top family level (100) is nudged
        // above every sample and crosses nothing.
        let z: Vec<f64> = (0..25).map(|k| (k % 5) as f64 * 25.0).collect();
        let grid = Heightfield::new(DVec3::ZERO, 1.0, 1.0, 5, 5, z).expect("a 0..=100 ramp");
        let outcome = contour_heightfield(&grid, 5.0, None, &t).expect("legal");
        // 0, 5, …, 100 — 21 walked levels, the top one uncrossed.
        assert_eq!(outcome.levels.len(), 21);
        assert_eq!(outcome.levels[20], 100.0);
        let top_crossed = outcome
            .chains
            .iter()
            .fold(f64::NEG_INFINITY, |top, c| top.max(c.level()));
        assert_eq!(top_crossed, 95.0, "the 100 m line crosses nothing");
        // And every chain's stamped level is a family member, in order.
        for chain in &outcome.chains {
            assert!(
                outcome.levels.contains(&chain.level()),
                "a chain's level is one the walk walked"
            );
        }
        assert_on_surface(&grid, &outcome.chains);
    }

    /// **The contract this row exists to pin (`TOOL-197`): contours are the
    /// level set of the sample grid, never of the display mesh** — so the
    /// output of [`contour_heightfield`] is bit-identical whether the Site's
    /// display stride is 1 or 64. The failure mode is `TOOL-146`'s
    /// camera-driven re-tessellation feeding back into contour extraction: a
    /// contour that changes shape as the camera moves is a lie about the
    /// terrain. The one thing that could carry the feedback is the
    /// [`TessCache`](crate::kernel::tess::TessCache) — the shared,
    /// camera-mutated state the display path re-meshes into — and this
    /// function's signature takes the `Heightfield`, not the cache or the
    /// mesh. This test exists so that stays true: it re-meshes the shared
    /// cache at the stride extremes and asserts the contours do not notice.
    ///
    /// Equality is on the full `Vec<ContourChain>` — every corner, in order,
    /// exactly — because a contour "about the same" at a tolerance is
    /// precisely the shape change the contract forbids.
    #[test]
    fn the_display_stride_cannot_reach_a_contour() {
        use crate::kernel::tess::{DisplayStride, RenderOrigin, TessCache};

        let t = tol();
        // A grid with real relief: the cone of `a_closed_hill_yields_closed_loops`,
        // which closes rings at several levels, so the chains are many and the
        // equality is not vacuous. 9×9 over 8 m: at stride 64 the display
        // walk keeps the four corners alone — as far from the exact mesh as
        // the stride machinery can push.
        let z: Vec<f64> = (0..81)
            .map(|k| {
                let (i, j) = (k % 9, k / 9);
                let d = (i as f64 - 4.0).hypot(j as f64 - 4.0);
                (4.0 - d).max(0.0)
            })
            .collect();
        let grid = Heightfield::new(DVec3::ZERO, 1.0, 1.0, 9, 9, z).expect("a hill");

        // The one answer to "where are the contours", computed once.
        let exact = contour_heightfield(&grid, 1.0, None, &t).expect("a legal interval");
        assert!(
            !exact.chains.is_empty(),
            "the fixture crosses levels — an empty output would prove nothing"
        );

        // The display path's shared state, holding the same grid at the
        // camera's chosen stride. The heightfield-topped solid the cache
        // tessellates is built beside it — `tess.rs`'s own fixture is
        // private to that module, and what the test asserts never reads the
        // mesh: the cache is exercised for its *mutation*, which is what a
        // camera-driven stride change does to the one piece of shared state
        // a contour extractor could wrongly read.
        let (topo, solid) = heightfield_topped_solid_of(&grid);
        let mut cache = TessCache::new(RenderOrigin::ZERO);
        for k in [1, 64] {
            let stride = DisplayStride::new(k).expect("non-zero");
            cache
                .mesh_with_stride(&topo, solid, stride, &t)
                .expect("the fixture tessellates at any stride");
            let after = contour_heightfield(&grid, 1.0, None, &t).expect("a legal interval");
            assert_eq!(
                exact, after,
                "a display build at stride {k} changed the contours — the camera moved the terrain"
            );
        }
    }

    /// The smallest solid the shared-cache exercise above needs: `grid` on a
    /// full-extent boundary loop, as a single open face — `tess.rs`'s own
    /// heightfield fixture is private to that module, and the display entry
    /// point takes a `Topology`, so this builds the minimal carrier the walk
    /// reads. What the test asserts never touches the mesh; this exists so
    /// the cache mutation is the real one, not a stub.
    fn heightfield_topped_solid_of(
        grid: &Heightfield,
    ) -> (
        crate::kernel::topo::Topology,
        crate::kernel::topo::handle::SolidId,
    ) {
        use crate::kernel::geom::Line3;
        use crate::kernel::topo::entity::{EdgeUse, Orientation};
        use crate::kernel::topo::id::{FeatureId, NameRole, PersistentName};
        use crate::kernel::topo::{Curve, PCurve, Surface, Topology};

        let feature = FeatureId::new(1);
        let name = |role: NameRole| PersistentName::new(feature, role);
        // The full-extent boundary at the grid's own collar: the loop covers
        // every cell, so the tessellation is the whole-grid walk.
        let (dx, dy) = grid.spacing();
        let (cols, rows) = grid.dimensions();
        let o = grid.origin();
        let (w, h) = ((cols - 1) as f64 * dx, (rows - 1) as f64 * dy);
        let z0 = grid.elevations()[0];
        let corners = [
            DVec3::new(o.x, o.y, z0),
            DVec3::new(o.x + w, o.y, z0),
            DVec3::new(o.x + w, o.y + h, z0),
            DVec3::new(o.x, o.y + h, z0),
        ];
        let mut topo = Topology::new();
        let vs: Vec<_> = corners
            .iter()
            .map(|&p| topo.add_vertex(p, name(NameRole::Body)))
            .collect();
        let mut es = Vec::with_capacity(4);
        for j in 0..4 {
            let k = (j + 1) % 4;
            es.push(
                topo.add_edge(
                    vs[j],
                    vs[k],
                    Curve::Line(Line3::new(corners[j], corners[k])),
                    name(NameRole::Body),
                )
                .expect("live vertices"),
            );
        }
        let uses: Vec<_> = (0..4)
            .map(|j| {
                EdgeUse::with_pcurve(
                    es[j],
                    Orientation::Forward,
                    PCurve::Line(crate::kernel::geom::Line2::new(
                        corners[j].truncate(),
                        corners[(j + 1) % 4].truncate(),
                    )),
                )
            })
            .collect();
        let loop_id = topo.add_loop(uses).expect("live edges");
        let face = topo
            .add_face(
                Surface::Heightfield(grid.clone()),
                Orientation::Forward,
                loop_id,
                vec![],
                name(NameRole::Body),
            )
            .expect("live loop");
        let shell = topo.add_shell(vec![face]).expect("live face");
        let solid = topo
            .add_solid(shell, vec![], name(NameRole::Body))
            .expect("live shell");
        (topo, solid)
    }
}
