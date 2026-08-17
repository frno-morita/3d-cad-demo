//! Where does a point sit relative to a bounded ring in a plane?
//!
//! One home for the 2D containment predicate, exactly as
//! [`intersect`](super::intersect) is one home for the crossing predicates and
//! for the same reason — `kernel/geom` sits **below** `kernel/ops`,
//! `kernel/topo` and `snap.rs`, all of which already import from it, so the
//! upward-dependency objection that makes **D21** a precedent for duplicating a
//! primitive is absent here.
//!
//! **This is a home, not a rewrite** (`0.2b`'s words, and its pattern).
//! `TOOL-322` moved one body here out of four private copies that had already
//! drifted:
//!
//! | Copy | Discipline it had |
//! | --- | --- |
//! | `kernel/topo/validate.rs`'s `polygon_contains_point` | the `join` band, `Option<bool>` |
//! | `kernel/topo/topology.rs`'s `ring_contains` | the band only since TOOL-319 — it promised one for two waves and summed without it |
//! | `kernel/ops/extrude.rs`'s `ring_contains_point` | the band, the measured distance, no degenerate-ring guard |
//! | `kernel/ops/subtract.rs`'s `ring_contains` | the band, the distance, the guard |
//!
//! The drift is the argument, not the line count: the topology copy's doc
//! comment described a refusal its body did not implement, which is the failure
//! a fourth private copy invites and which per-site documentation (`TOOL-304`)
//! can only describe rather than prevent. The body here takes the **strictest**
//! discipline of the four — every guard any copy had, none of the omissions —
//! and each of the four names survives in its own module as the call site's
//! seam: the tolerance a caller with no tolerance plumbing reads, the
//! `Option<bool>` shape a validator wants, the distance an error message needs.
//!
//! # The convention, the same one [`intersect`](super::intersect) states
//!
//! The answer is **three-valued and fails closed**. A point within `join` of the
//! ring has no answer, and a two-valued predicate would have to invent one in
//! the permissive direction — "outside" is the reply that lets an escaped hole
//! through. Non-finite input is reported the same way, never as a decision.
//!
//! # Why the signed angle sum rather than a crossing count
//!
//! The turn accumulated walking the ring as seen from `p` is `±2π` when `p` is
//! enclosed and `0` when it is not, whatever the ring's winding and whether or
//! not it is convex, so the test is `|turn| > π` — comfortably clear of both
//! values. A ray-crossing count would need a direction, and with it the
//! tie-breaking rules at a vertex exactly level with `p` that the sum does not
//! have. `0.4c` chose the sum in 3D for this reason and it holds more strongly
//! in the plane.
//!
//! # The extension this leaves room for (D12): the arc arm
//!
//! The ring here is a list of **corners**, so the predicate reads chords and is
//! exact only for a ring whose edges are straight. That is a real precondition
//! today — [`ExtrudeError::CurvedProfileEdge`](crate::kernel::ops::extrude::ExtrudeError)
//! is `extrude`'s guard, and a pcurve-fed ring in `topology.rs` satisfies it by
//! having none but line carriers — and it is item 4 of the arc-arm checklist in
//! [`intersect`](super::intersect)'s module header: a curved edge needs its own
//! sweep added and its chord corrected, with the band measured point-to-arc.
//! `TOOL-323` is that correction, and it lands **here**, in one body, which is
//! why the deduplication precedes it on the board: the alternative was the same
//! correction applied four times, with four chances to apply it differently.

use crate::kernel::geom::intersect::segment_distance;
use crate::kernel::tol::Tolerance;
use glam::DVec2;

/// Where a point sits relative to a ring, or a face bounded by rings.
///
/// Three-valued, not `bool`, for the reason the module header states: a point
/// within `join` of the boundary has no answer. It carries the measured
/// distance out with the refusal because a producer has to tell the user *how
/// close* — [`ExtrudeError::IndeterminateContainment`](crate::kernel::ops::extrude::ExtrudeError)
/// and `SubtractError`'s grazing refusals are the two messages that quote it.
///
/// The same contract as
/// [`shell_contains_point`](crate::kernel::topo::validate::shell_contains_point)
/// and its planar sibling, which spell it `Option<bool>` because they have no
/// distance to report; [`Containment::inside`] is the conversion between the two
/// spellings, so a caller that wants the shorter one does not re-derive it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Containment {
    Inside,
    Outside,
    /// Within `join` of the boundary, so neither.
    Indeterminate {
        /// Distance to the boundary, or `NaN` if the arithmetic failed.
        distance: f64,
    },
}

impl Containment {
    /// This answer in the `Option<bool>` shape: `Some(true)` inside,
    /// `Some(false)` outside, `None` for the refusal.
    ///
    /// The refusal maps to `None` and **not** to `Some(false)`; that is the
    /// whole of the fail-closed posture, and it is why this conversion lives
    /// here rather than at each call site, where a `matches!` reading
    /// `Indeterminate` as "not inside" would be one plausible line away.
    pub(crate) fn inside(self) -> Option<bool> {
        match self {
            Containment::Inside => Some(true),
            Containment::Outside => Some(false),
            Containment::Indeterminate { .. } => None,
        }
    }
}

/// Where `p` sits relative to the closed 2D ring `ring`, by the **signed angle
/// sum**.
///
/// `ring` is the ring's corners in traversal order, closing implicitly from the
/// last back to the first. Winding is irrelevant (a hole wound clockwise
/// reports its own interior as [`Containment::Inside`]), and so is convexity.
///
/// # The order of the two passes is load-bearing
///
/// The band pass runs to completion **before** any `atan2`. Each term of the
/// sum is `atan2` of a cross product over a dot product of two vectors from `p`
/// to consecutive corners, which is singular exactly at `p` on the ring — so
/// the band that refuses within `join` of every segment is also what keeps every
/// remaining term away from that singularity. Interleaving the two passes
/// answers the same way (a refusal discards the partial sum), but it makes the
/// guard look incidental; two passes make it structural, at the cost of one
/// extra walk of a ring with tens of corners.
///
/// # What each guard is for
///
/// - **Fewer than three corners, or a non-finite `p`**: refused rather than
///   summed. A two-corner "ring" bounds no area, so `|turn| > π` would answer
///   `Outside` for every point in the plane — the permissive reply, for input
///   that is not a ring at all. `subtract`'s copy had this guard and `extrude`'s
///   did not; taking the strict side is what TOOL-322 means by merging into the
///   strictest discipline.
/// - **A non-finite distance** from [`segment_distance`] (a corner at
///   infinity, a `NaN` coordinate): refused with that `NaN` carried out, never
///   compared into a decision. `NaN <= join` is false, so a bare comparison
///   would fall through to the sum and be answered by the arithmetic rather
///   than by the guard.
/// - **A non-finite sum**: unreachable once the band pass has passed, and kept
///   because `NaN > PI` is `false` — which would report an escaped hole as
///   safely outside, the one failure this predicate exists to prevent.
pub(crate) fn ring_contains(ring: &[DVec2], p: DVec2, tol: &Tolerance) -> Containment {
    if ring.len() < 3 || !p.is_finite() {
        return Containment::Indeterminate { distance: f64::NAN };
    }
    for (index, &from) in ring.iter().enumerate() {
        let distance = segment_distance(from, ring[(index + 1) % ring.len()], p);
        if !distance.is_finite() || distance <= tol.join() {
            return Containment::Indeterminate { distance };
        }
    }
    let mut turned = 0.0;
    for (index, &from) in ring.iter().enumerate() {
        let (a, b) = (from - p, ring[(index + 1) % ring.len()] - p);
        turned += a.perp_dot(b).atan2(a.dot(b));
    }
    if !turned.is_finite() {
        return Containment::Indeterminate { distance: f64::NAN };
    }
    if turned.abs() > std::f64::consts::PI {
        Containment::Inside
    } else {
        Containment::Outside
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    fn square() -> [DVec2; 4] {
        [
            DVec2::ZERO,
            DVec2::new(4.0, 0.0),
            DVec2::splat(4.0),
            DVec2::new(0.0, 4.0),
        ]
    }

    /// An L, so a point can be outside the ring while inside its bounding box
    /// and can see the ring's edges in both rotational senses — the shape that
    /// separates a winding sum from a bounding-box test.
    fn l_plan() -> [DVec2; 6] {
        [
            DVec2::ZERO,
            DVec2::new(3.0, 0.0),
            DVec2::new(3.0, 1.0),
            DVec2::new(1.0, 1.0),
            DVec2::new(1.0, 3.0),
            DVec2::new(0.0, 3.0),
        ]
    }

    /// The sum is indifferent to the ring's own winding: a hole is wound
    /// clockwise about the face normal and must still report its interior as
    /// inside.
    #[test]
    fn containment_ignores_the_rings_winding() {
        let mut reversed = square();
        reversed.reverse();
        for ring in [square(), reversed] {
            assert_eq!(
                ring_contains(&ring, DVec2::splat(2.0), &tol()),
                Containment::Inside
            );
            assert_eq!(
                ring_contains(&ring, DVec2::splat(9.0), &tol()),
                Containment::Outside
            );
        }
    }

    /// Concave: the notch is inside the bounding box and outside the ring, and
    /// the material corner is inside both.
    #[test]
    fn containment_handles_a_reflex_corner() {
        assert_eq!(
            ring_contains(&l_plan(), DVec2::splat(2.0), &tol()),
            Containment::Outside
        );
        assert_eq!(
            ring_contains(&l_plan(), DVec2::new(0.5, 0.5), &tol()),
            Containment::Inside
        );
    }

    /// The band is `join` wide and symmetric about the ring, a point in it
    /// carries its measured distance out, and ten times the band is decided —
    /// correctly on both sides.
    #[test]
    fn the_undecidable_band_is_join_wide_on_both_sides() {
        let join = tol().join();
        for offset in [-join * 0.5, 0.0, join * 0.5] {
            let p = DVec2::new(offset, 2.0);
            assert!(
                matches!(
                    ring_contains(&square(), p, &tol()),
                    Containment::Indeterminate { distance } if distance <= join
                ),
                "{p} should be undecidable"
            );
        }
        assert_eq!(
            ring_contains(&square(), DVec2::new(join * 10.0, 2.0), &tol()),
            Containment::Inside
        );
        assert_eq!(
            ring_contains(&square(), DVec2::new(-join * 10.0, 2.0), &tol()),
            Containment::Outside
        );
    }

    /// The band is the **caller's** `join`, not a constant: a document whose
    /// tolerance is coarser refuses a point the default would decide. This is
    /// the property that makes the tolerance parameter real (invariant 4) —
    /// four private copies with one hardcoded default between them is what the
    /// deduplication removed.
    #[test]
    fn the_band_is_the_callers_tolerance() {
        let default = Tolerance::default();
        let coarse = Tolerance::new(default.linear(), default.angular(), default.join() * 1.0e3)
            .expect("a coarser join is still a valid tolerance");
        let p = DVec2::new(default.join() * 100.0, 2.0);
        assert_eq!(ring_contains(&square(), p, &default), Containment::Inside);
        assert!(matches!(
            ring_contains(&square(), p, &coarse),
            Containment::Indeterminate { .. }
        ));
    }

    /// A non-finite point is never answered "outside" — the reply that lets a
    /// bad hole through. It has no answer at all.
    #[test]
    fn a_non_finite_point_is_never_decided() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                ring_contains(&square(), DVec2::new(bad, 2.0), &tol()).inside(),
                None
            );
        }
    }

    /// A non-finite **corner** is refused too, and by the band pass rather than
    /// by the sum: `NaN <= join` is false, so the guard has to read
    /// `is_finite()` explicitly or the arithmetic decides.
    #[test]
    fn a_non_finite_corner_is_never_decided() {
        let mut ring = square();
        ring[2] = DVec2::new(f64::NAN, 4.0);
        assert_eq!(
            ring_contains(&ring, DVec2::splat(2.0), &tol()).inside(),
            None
        );
    }

    /// Fewer than three corners bounds no area, so no point is inside it — and
    /// the refusal, not `Outside`, is the answer. `extrude`'s copy summed such a
    /// ring and reported every point outside it.
    #[test]
    fn a_ring_that_bounds_no_area_is_refused_rather_than_answered_outside() {
        let two = [DVec2::ZERO, DVec2::new(4.0, 0.0)];
        for ring in [&[][..], &two[..1], &two[..]] {
            // Matched rather than compared: `NaN != NaN`, and the distance is
            // deliberately not a number here — there is no boundary to measure
            // against, which is the whole reason the guard refuses.
            assert!(
                matches!(
                    ring_contains(ring, DVec2::splat(2.0), &tol()),
                    Containment::Indeterminate { distance } if distance.is_nan()
                ),
                "a {}-corner ring decides nothing",
                ring.len()
            );
        }
    }

    /// The `Option<bool>` conversion maps the refusal to `None`, not to
    /// `Some(false)`. The two validator call sites read it, and reading a
    /// refusal as "not inside" is the one-line mistake this method exists to
    /// prevent.
    #[test]
    fn the_option_shape_maps_a_refusal_to_none() {
        assert_eq!(Containment::Inside.inside(), Some(true));
        assert_eq!(Containment::Outside.inside(), Some(false));
        assert_eq!(Containment::Indeterminate { distance: 1e-9 }.inside(), None);
        assert_eq!(
            Containment::Indeterminate { distance: f64::NAN }.inside(),
            None
        );
    }

    /// The sum is exact for a point far outside a distant ring: no drift into
    /// `Inside` at site scale, where the terms are small angles that cancel.
    #[test]
    fn a_far_point_outside_a_site_scale_ring_stays_outside() {
        let ring = [
            DVec2::new(1.0e5, 1.0e5),
            DVec2::new(1.0e5 + 30.0, 1.0e5),
            DVec2::new(1.0e5 + 30.0, 1.0e5 + 20.0),
            DVec2::new(1.0e5, 1.0e5 + 20.0),
        ];
        assert_eq!(
            ring_contains(&ring, DVec2::new(1.0e5 + 15.0, 1.0e5 + 10.0), &tol()),
            Containment::Inside
        );
        assert_eq!(
            ring_contains(&ring, DVec2::new(1.0e5 + 15.0, 1.0e5 + 1000.0), &tol()),
            Containment::Outside
        );
    }
}
