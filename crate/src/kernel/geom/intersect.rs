//! Do two bounded curves in a plane cross, and how far apart are they?
//! Moved here intact by task `0.2b`.
//!
//! **This is a home, not a rewrite.** `0.4g` needed these predicates for
//! `extrude`'s profile check, owned `crate/src/kernel/ops` and nothing else, and
//! so wrote them inside `extrude.rs` — movable on purpose, naming no `Ring`, no
//! `Profile`, no `ExtrudeError` and no `profile_edge` ordinal. `0.2b` is that
//! move. The bodies and `0.4g`'s tests came across unchanged, and not one
//! assertion was edited; if that had been necessary, something other than a move
//! had happened.
//!
//! # Why one home rather than a copy each
//!
//! Three callers want this question answered. `extrude`'s
//! `check_crossing_segments` asks it today; `terrain`'s survey-boundary
//! crossing check routes here since TOOL-310 (its two-valued straddle was the
//! fourth private copy this section once warned stood unmentioned);
//! `check_loop_containment` in `kernel/topo/validate.rs` shares the same
//! corner-level blind spot and is the third (`IDEA-69`); `snap.rs`'s unbuilt
//! `Intersection` is the fourth. **D21**
//! is the repo's precedent for duplicating a primitive instead of sharing it,
//! and it turns entirely on refusing an *upward* dependency — that reason is
//! absent here, because `kernel/geom` sits **below** `kernel/ops`, `kernel/topo`
//! and `snap.rs`, all of which already import from it. Three private copies of
//! one `join` band with nothing keeping them in step is `IDEA-15`'s shape, and
//! `0.1a` is the precedent for what merging them after the fact costs.
//!
//! # What does not live here
//!
//! The **leaves** — a verdict about two curves — are shared. The **traversal**
//! is not: which pairs to ask about, which ring an edge came from, whether two
//! edges meeting at a corner should be skipped, and which error a crossing
//! raises are all questions about the caller's own data, and
//! `check_crossing_segments` in `kernel/ops/extrude.rs` is the worked example of
//! what stays behind (`terrain.rs`'s `Plan::new` loop is the second).
//!
//! # The extension this shape leaves room for (D12): the arc arm
//!
//! [`FlatEdge`] is an enum over a single variant and [`edges_cross`] dispatches
//! on a *pair* of them, so the `(Segment, Arc)` and `(Arc, Arc)` arms have
//! somewhere to land that is not a caller's traversal. The consumer that forces
//! it is the third one: `snap.rs`'s `Intersection` (Rhino's `Int`) walks
//! topology carrying `Line` **and** `Arc`, so it needs curve/curve where the
//! other two need segment/segment. The arms are deliberately **not** built here
//! — the room is what D12 asks for, not the code.
//!
//! ## Preconditions for arming it (2026-08-14 math committee, comp-geom seat)
//!
//! The checklist a curved-profile traversal author must satisfy **at this
//! seam**, so the preconditions are not rediscovered mid-implementation. Each
//! is stated where the arc arm lands because each is a property of the leaf
//! predicates and their one construction point, not of any caller's traversal.
//!
//! 1. **The crossing predicates stay three-valued with the `join`-margin
//!    straddle.** Arc–segment and arc–arc arms answer the same
//!    [`Crossing`] discipline: a crossing is only reported when it survives
//!    being nudged by `join`, everything nearer is [`Crossing::Indeterminate`],
//!    and non-finite input is never [`Crossing::Clear`]. The intersections
//!    themselves are roots in **closed form** — circle–line for the
//!    `(Segment, Arc)` arm, circle–circle for `(Arc, Arc)` — and each root is
//!    then classified against **both bounded domains** (the segment's
//!    parameter interval and the arc's sweep), exactly as the segment/segment
//!    arm classifies the straddle against the segment rather than its carrier.
//!
//! 2. **Point-to-arc distance projects onto the circle and clamps to the
//!    sweep**, keeping [`segment_distance`]'s NaN-fails-closed convention: a
//!    non-finite or degenerate input yields a value that fails every `<=`, so
//!    it can only ever be read as "not clear", never silently as far.
//!
//! 3. **The adjacency skip in `ring_self_crosses` (and `adjacent` in
//!    `extrude.rs`'s `check_crossing_segments`) must be RE-DECIDED as
//!    semantics when arcs land, not carried over by default.** Today the skip
//!    is provably structural for `Segment`/`Segment`: two segments sharing an
//!    endpoint cannot be reported `Crosses`, because the shared endpoint lies
//!    on both carriers and the straddle test wants a `join` margin on each
//!    side. An arc and a segment sharing an endpoint **can** straddle cleanly,
//!    so that proof does not extend — the skip's comment must cite the
//!    structural fact it rests on, not the 2026-08-08 measurement, and the
//!    arc case is decided on its own geometry.
//!
//! 4. **Winding needs the arc's sweep plus chord correction.** The
//!    signed-angle sum (`ring_contains_point` in `extrude.rs`) accumulates the
//!    turn of the polygon's chords; an arc arm must add the arc's own sweep
//!    and correct for its chord, and the band test that guards the
//!    singularity at `p` on the ring must measure **point-to-arc** (item 2),
//!    not point-to-chord. **This item is landed** (`TOOL-323`): the ring
//!    walkers never construct a `FlatEdge`, so the correction lives at the
//!    sum itself — `contain::ring_contains_edges` carries the closed form
//!    (chord turn plus `±2π` exactly when the arc–chord lune encloses the
//!    query) and the point-to-arc band, with the proofs at its two helpers.
//!    The crossing arms this checklist mainly serves remain reserved.
//!
//! 5. **Flatness is asserted at [`flat_edges`] construction, the single choke
//!    point** (`validate.rs`): the one place an in-plane edge is built from a
//!    loop's flattened corners, so the arc variant's planarity is established
//!    once there rather than re-derived in each arm and each traversal.
//!
//! 6. **Every extremum this seam takes over an arc is stated with its
//!    candidate set and that set's proof** (`TOOL-314`). Items 1, 2 and 4 each
//!    reduce to "where on this arc is the quantity extremal", and for an arc
//!    each answer is closed form and short, so the arm states it rather than
//!    searching: the point-to-arc distance of item 2 is unimodal in the sweep
//!    angle (it depends on the angle only through `cos(phi − phi_p)`), so its
//!    candidates are the radial foot plus the two sweep ends — three, exact,
//!    with the foot dropped when it falls outside the sweep; and the deviation
//!    of an arc from its chord, which item 4's chord correction and any
//!    refinement both need, peaks at the arc's **angular midpoint**, at
//!    `r·(1 − cos(theta/2))`, monotonically in `|phi|`. The general obligation
//!    — including why an arc arm must NOT inherit the sampled candidate set
//!    the heightfield drape uses — is written once at
//!    `tess.rs#Every carrier's extremum candidates carry their own proof`.
//!
//! # The convention every predicate here follows
//!
//! Answers are **three-valued and fail closed**. Two curves within `join` of one
//! another without cleanly crossing have no answer, and returning one would mean
//! inventing it in the permissive direction — "they do not cross" is the reply
//! that lets a bad profile through. Non-finite input is reported the same way,
//! for the same reason, and never as [`Crossing::Clear`].

use crate::kernel::geom::line::Line2;
use crate::kernel::tol::Tolerance;
use glam::DVec2;

/// Whether two edges in a plane cross.
///
/// Three-valued for the same reason `extrude`'s `Containment` is: two edges
/// within `join` of each other but not cleanly crossing have no answer, and a
/// two-valued predicate would have to invent one — in the direction that lets a
/// bad profile through, since "not crossing" is the permissive reply.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Crossing {
    /// Further apart than `join` everywhere, so they cannot meet.
    Clear,
    /// They intersect, unambiguously: each edge's ends are clear of the other's
    /// carrier line by more than `join`, on opposite sides.
    Crosses,
    /// Within `join` of one another without crossing cleanly.
    Indeterminate {
        /// Their separation, or `NaN` if the arithmetic failed.
        distance: f64,
    },
}

/// One edge, in the plane its caller flattened it into.
///
/// An enum over a single variant, and deliberately so (**D12**). A caller's
/// traversal — `check_crossing_segments` in `kernel/ops/extrude.rs` and the
/// survey-boundary loop in `kernel/ops/terrain.rs`'s `Plan::new` are the two
/// that exist — asks one question of every pair of edges, "do these two
/// cross?", and routes it through [`edges_cross`]. When a curved profile edge
/// becomes legal, or when `snap.rs`'s `Intersection` arrives carrying arcs, an
/// in-plane arc lands here as a second variant and the pairwise dispatch grows a
/// `(Segment, Arc)` and an `(Arc, Arc)` arm. Every traversal, its pair
/// enumeration, its adjacency rule and its diagnoses are untouched by that
/// change, which is the property this shape exists for; a bare [`Line2`] here
/// would put the arc case in each traversal instead.
///
/// Arming it has preconditions — the three-valued `join`-margin discipline on
/// closed-form roots, point-to-arc distance with the NaN-fails-closed
/// convention, the re-decided adjacency skip, the sweep-plus-chord winding
/// correction, and flatness asserted at the `flat_edges` choke point — recorded
/// as the checklist in the module header's D12 section so they are satisfied
/// once here rather than rediscovered per traversal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FlatEdge {
    /// A straight edge, as a bounded segment in the plane.
    Segment(Line2),
}

/// Whether two edges cross, dispatched on what they are.
///
/// The single point where edge geometry is interpreted, so that admitting arcs
/// adds arms here rather than in any caller — see [`FlatEdge`].
pub fn edges_cross(a: FlatEdge, b: FlatEdge, tol: &Tolerance) -> Crossing {
    match (a, b) {
        (FlatEdge::Segment(a), FlatEdge::Segment(b)) => segments_cross(a, b, tol),
    }
}

/// Whether two 2D segments cross, by the **straddle test**, tolerance-scaled.
///
/// Two segments intersect exactly when each straddles the other's carrier line,
/// which is the textbook predicate. What is not textbook is the margin: an
/// endpoint is required to clear the other carrier by more than `join` before
/// its side counts, so [`Crossing::Crosses`] is only ever returned for a
/// crossing that survives being nudged by the distance at which two points are
/// one point. Everything closer than that falls through to the band test below
/// and is reported as undecidable rather than resolved by the sign of a float.
///
/// The order matters: a genuine crossing has separation zero, so asking
/// "do they straddle?" first and "how far apart are they?" second is what keeps
/// a clean crossing out of the undecidable band it would otherwise land in.
pub fn segments_cross(a: Line2, b: Line2, tol: &Tolerance) -> Crossing {
    let join = tol.join();
    if straddles(a, b, join) && straddles(b, a, join) {
        return Crossing::Crosses;
    }
    // Two segments that do not cross are nearest at an endpoint of one of them,
    // so four point-to-segment distances are the whole minimum.
    let distances = [
        segment_distance(b.start, b.end, a.start),
        segment_distance(b.start, b.end, a.end),
        segment_distance(a.start, a.end, b.start),
        segment_distance(a.start, a.end, b.end),
    ];
    if distances.iter().any(|d| !d.is_finite()) {
        // Unreachable from `extrude`, whose non-finite corners are already
        // `DegenerateProfileEdge` by the time this runs. Kept because a caller
        // without that guard would otherwise get `inf > join`, which is *true*
        // and reports the pair as safely clear — the permissive answer, and the
        // failure this whole function exists to prevent.
        return Crossing::Indeterminate { distance: f64::NAN };
    }
    let distance = distances.into_iter().fold(f64::INFINITY, f64::min);
    if distance > join {
        Crossing::Clear
    } else {
        Crossing::Indeterminate { distance }
    }
}

/// True when `other`'s two ends lie on opposite sides of `line`'s carrier, each
/// more than `clearance` away from it.
///
/// Private because it is half of [`segments_cross`]'s answer and not an answer
/// itself: on its own it reports `false` both for "clearly apart" and for "too
/// close to tell", which is exactly the collapse the three-valued [`Crossing`]
/// exists to prevent. Callers want the whole predicate.
fn straddles(line: Line2, other: Line2, clearance: f64) -> bool {
    let (start, end) = (
        side_distance(line, other.start),
        side_distance(line, other.end),
    );
    start.abs() > clearance && end.abs() > clearance && (start < 0.0) != (end < 0.0)
}

/// Signed perpendicular distance from `p` to `line`'s carrier, in metres,
/// positive to the left of `start -> end`.
///
/// A distance rather than the bare cross product, because `clearance` is in
/// metres: comparing an area against a length is the category error `validate.rs`
/// warns about, and it would make the margin depend on how long the segment
/// happens to be. `NaN` when the segment has no direction, which fails every
/// comparison in [`straddles`] and so can only make it answer `false`.
///
/// Note the **carrier**, not the segment: this is a side test, so a point beyond
/// either end still has a signed distance. [`segment_distance`] is the bounded
/// question.
pub fn side_distance(line: Line2, p: DVec2) -> f64 {
    let along = line.end - line.start;
    let length = along.length();
    if !length.is_finite() || length <= 0.0 {
        return f64::NAN;
    }
    along.perp_dot(p - line.start) / length
}

/// Distance from `p` to the segment `from -> to`, clamped to its ends. `NaN` for
/// non-finite input, which fails every `<=` and so cannot silence a check.
pub fn segment_distance(from: DVec2, to: DVec2, p: DVec2) -> f64 {
    let along = to - from;
    let length_squared = along.length_squared();
    if !length_squared.is_finite() || length_squared <= 0.0 {
        return (p - from).length();
    }
    let t = ((p - from).dot(along) / length_squared).clamp(0.0, 1.0);
    (p - (from + along * t)).length()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    /// The straddle test is symmetric in its arguments and indifferent to each
    /// segment's own direction — four spellings of one crossing, which is the
    /// property a hand-rolled orientation test gets wrong first.
    #[test]
    fn a_crossing_is_seen_from_either_side_and_either_direction() {
        let a = Line2::new(DVec2::new(-1.0, 0.0), DVec2::new(1.0, 0.0));
        let b = Line2::new(DVec2::new(0.0, -1.0), DVec2::new(0.0, 1.0));
        for first in [a, Line2::new(a.end, a.start)] {
            for second in [b, Line2::new(b.end, b.start)] {
                assert_eq!(segments_cross(first, second, &tol()), Crossing::Crosses);
                assert_eq!(segments_cross(second, first, &tol()), Crossing::Crosses);
            }
        }
    }

    /// A segment stopping short of another does not cross it, however nearly it
    /// does: the straddle test must read the *segment*, not its carrier line.
    #[test]
    fn a_segment_stopping_short_of_another_is_clear_of_it() {
        let a = Line2::new(DVec2::new(-1.0, 0.0), DVec2::new(1.0, 0.0));
        let short = Line2::new(DVec2::new(0.0, -1.0), DVec2::new(0.0, -0.5));
        assert_eq!(segments_cross(a, short, &tol()), Crossing::Clear);
        // ...and the same segment extended past the crossing does cross.
        let through = Line2::new(DVec2::new(0.0, -1.0), DVec2::new(0.0, 0.5));
        assert_eq!(segments_cross(a, through, &tol()), Crossing::Crosses);
    }

    /// The undecidable band is `join` wide, symmetric, and carries the measured
    /// separation out — the same contract `ring_contains_point` has, because it
    /// is the same tolerance question one dimension up.
    #[test]
    fn the_crossing_band_is_join_wide_and_carries_its_distance() {
        let join = tol().join();
        let a = Line2::new(DVec2::new(-1.0, 0.0), DVec2::new(1.0, 0.0));
        for gap in [-join * 0.5, 0.0, join * 0.5] {
            // A T-junction: `b` ends on `a`, give or take half the band. It
            // neither crosses cleanly nor clears.
            let b = Line2::new(DVec2::new(0.0, -1.0), DVec2::new(0.0, gap));
            assert!(
                matches!(
                    segments_cross(a, b, &tol()),
                    Crossing::Indeterminate { distance } if distance <= join
                ),
                "a segment ending {gap} m from another is undecidable"
            );
        }
        // Ten times the band is decided, and decided both ways.
        let clear = Line2::new(DVec2::new(0.0, -1.0), DVec2::new(0.0, -join * 10.0));
        assert_eq!(segments_cross(a, clear, &tol()), Crossing::Clear);
        let crossing = Line2::new(DVec2::new(0.0, -1.0), DVec2::new(0.0, join * 10.0));
        assert_eq!(segments_cross(a, crossing, &tol()), Crossing::Crosses);
    }

    /// Collinear overlap has no crossing point to find and no side to be on, so
    /// the straddle test answers `false` for the right reason and the band test
    /// catches it. Answering `Clear` here would let a hole edge run along a
    /// boundary edge.
    #[test]
    fn collinear_overlapping_segments_are_undecidable() {
        let a = Line2::new(DVec2::ZERO, DVec2::new(2.0, 0.0));
        let b = Line2::new(DVec2::new(1.0, 0.0), DVec2::new(3.0, 0.0));
        assert!(matches!(
            segments_cross(a, b, &tol()),
            Crossing::Indeterminate { distance } if distance == 0.0
        ));
        // Collinear and disjoint is genuinely clear, and must stay so.
        let apart = Line2::new(DVec2::new(3.0, 0.0), DVec2::new(4.0, 0.0));
        assert_eq!(segments_cross(a, apart, &tol()), Crossing::Clear);
    }

    /// A non-finite segment must never be answered `Clear`, which is the reply
    /// that lets a bad profile through. `inf > join` is *true*, so the guard is
    /// not the same one `NaN` needs.
    #[test]
    fn a_non_finite_segment_is_never_reported_clear() {
        let a = Line2::new(DVec2::new(-1.0, 0.0), DVec2::new(1.0, 0.0));
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let b = Line2::new(DVec2::new(0.0, -1.0), DVec2::new(0.0, bad));
            assert!(
                matches!(
                    segments_cross(a, b, &tol()),
                    Crossing::Indeterminate { .. } | Crossing::Crosses
                ),
                "a segment reaching {bad} is not clear of anything"
            );
        }
    }

    /// The straddle margin is a distance in metres, not a cross product in m².
    /// A long segment scales its cross products with its length, so an area
    /// compared against `join` would make the margin depend on how far away the
    /// other end of the edge happens to be.
    #[test]
    fn the_straddle_margin_is_a_distance_not_an_area() {
        let join = tol().join();
        // 1 km long, and a point half `join` off its carrier: inside the band,
        // whose cross product is 1e3 * 5e-6 = 5e-3, five hundred times `join`.
        let long = Line2::new(DVec2::ZERO, DVec2::new(1e3, 0.0));
        let near = DVec2::new(500.0, join * 0.5);
        assert!(
            side_distance(long, near).abs() < join,
            "{near} is in the band"
        );
        let clear = DVec2::new(500.0, join * 2.0);
        assert!(side_distance(long, clear).abs() > join, "{clear} is not");
        // Sign follows the left of `start -> end`, and flips with the segment.
        assert!(side_distance(long, near) > 0.0);
        assert!(side_distance(Line2::new(long.end, long.start), near) < 0.0);
    }

    /// The dispatch is a pass-through today and must stay one: a segment pair
    /// routed through [`edges_cross`] answers exactly what [`segments_cross`]
    /// answers. This is the seam the arc arm lands on (**D12**), so a divergence
    /// here would mean the traversals and the leaves had drifted apart before
    /// the second variant even exists.
    #[test]
    fn the_edge_dispatch_agrees_with_the_segment_predicate() {
        let a = Line2::new(DVec2::new(-1.0, 0.0), DVec2::new(1.0, 0.0));
        for b in [
            Line2::new(DVec2::new(0.0, -1.0), DVec2::new(0.0, 1.0)),
            Line2::new(DVec2::new(0.0, -1.0), DVec2::new(0.0, -0.5)),
            Line2::new(DVec2::new(0.0, -1.0), DVec2::ZERO),
        ] {
            assert_eq!(
                edges_cross(FlatEdge::Segment(a), FlatEdge::Segment(b), &tol()),
                segments_cross(a, b, &tol())
            );
        }
    }
}
