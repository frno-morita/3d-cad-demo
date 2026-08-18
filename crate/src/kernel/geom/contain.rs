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
//! # The arc arm (D12, landed by `TOOL-323`)
//!
//! The ring in [`ring_contains`] is a list of **corners**, so that predicate
//! reads chords and is exact only for a ring whose edges are straight. That is
//! a real precondition today —
//! [`ExtrudeError::CurvedProfileEdge`](crate::kernel::ops::extrude::ExtrudeError)
//! is `extrude`'s guard, and a pcurve-fed ring in `topology.rs` satisfies it by
//! having none but line carriers — and it is item 4 of the arc-arm checklist in
//! [`intersect`](super::intersect)'s module header: a curved edge needs its own
//! sweep added and its chord corrected, with the band measured point-to-arc.
//!
//! [`ring_contains_edges`] is that correction, landed **here**, in one body,
//! which is why the deduplication preceded it on the board: the alternative was
//! the same correction applied four times, with four chances to apply it
//! differently. A ring that carries an arc edge routes through it; a
//! line-only caller keeps the corner list and the chord sum, which are exact
//! for it. What stays reserved is everything *around* the predicate: no
//! producer un-reserves curved profiles here (`CurvedProfileEdge` stands), the
//! pcurve enum stays line-only (`kernel/topo/carrier.rs` reserves its 2D arc),
//! and the crossing arms of [`FlatEdge`](super::intersect::FlatEdge) — checklist
//! items 1, 3 and 5 — remain `TOOL-310`/`TOOL-314`'s seam, untouched.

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
/// **Precondition: every edge between consecutive corners is straight.** The
/// sum below reads chords, which are the edges themselves only then; an arc
/// edge contributes its *sweep* about `p`, not its chord angle, and the two
/// differ by exactly `2π` when the arc wraps the query (the module header's
/// item-4 case). A ring carrying an arc routes through
/// [`ring_contains_edges`], which is this same two-pass body with the arc's
/// closed-form turn and a point-to-arc band. Every production caller today is
/// line-only, so this corner predicate stays their entry.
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

/// One edge of a ring in the plane, starting at its own corner and ending at
/// the next edge's corner — the ring closes implicitly from the last edge back
/// to the first, exactly as [`ring_contains`]'s corner slice does.
///
/// Carrying only the *start* corner is the point of the shape: an edge list
/// where every edge also named its end would let the two disagree at a joint,
/// and the predicate would need a per-joint coincidence check with a tolerance
/// question attached. Here adjacency is structural, as it is for corners.
///
/// An arc names its centre and its direction of travel; everything else is
/// derived. The radius is the distance from the centre to the start corner,
/// and the end corner must sit on that same circle within `join` — see the
/// preconditions on [`ring_contains_edges`]. Of the two circle arcs joining
/// the corners, `ccw: true` means the one traversed counterclockwise (angle
/// increasing about the centre), `false` the clockwise one; together with the
/// corners that picks exactly one, minor or major. A full circle is not
/// representable — its chord degenerates, and with it the side test the
/// winding correction rests on — which is no loss for a *ring* edge: an edge
/// whose ends coincide within `join` is below topological identity anyway.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "no production ring carries an arc until the pcurve enum grows its \
                  reserved Arc variant (carrier.rs, D12); the compiler reclaims this \
                  licence at the first caller, the cplane::from_parts pattern"
    )
)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum RingEdge {
    /// A straight edge from `from` to the next edge's corner.
    Line { from: DVec2 },
    /// A circular arc from `from` to the next edge's corner, about `center`,
    /// traversed counterclockwise when `ccw` (the mathematical positive
    /// direction), clockwise otherwise.
    Arc {
        from: DVec2,
        center: DVec2,
        ccw: bool,
    },
}

impl RingEdge {
    /// The corner this edge starts at; the previous edge ends here.
    #[cfg_attr(not(test), expect(dead_code, reason = "see RingEdge"))]
    fn from(&self) -> DVec2 {
        match *self {
            RingEdge::Line { from } | RingEdge::Arc { from, .. } => from,
        }
    }
}

/// Where `p` sits relative to a closed ring of line and arc edges — the
/// curve-aware [`ring_contains`], satisfying item 4 of the arc-arm checklist
/// in [`intersect`](super::intersect)'s module header (`TOOL-323`).
///
/// The structure is the same two-pass body: a band pass that refuses within
/// `join` of the boundary *before* any `atan2` (the order is load-bearing for
/// the same singularity reason), then a signed turn sum tested against `±2π`
/// via `|turn| > π`. Two things change, both per-edge and both closed form:
///
/// - the band measures **point-to-arc** for an arc edge ([`arc_distance`]),
///   never point-to-chord — a query hugging the bulge of an arc is on the
///   boundary even though it is far from the chord, and the converse query on
///   the chord of a fat arc is decidable even though a chord band would
///   refuse it;
/// - the turn adds the arc's **sweep about the query** ([`arc_turn`]), which
///   is the chord's turn plus `±2π` exactly when the arc wraps the query.
///   The chord angle alone misclassifies once an edge spans more than `π`
///   about `p` — the row's named defect.
///
/// # Preconditions, all refused rather than trusted
///
/// - **At least two edges**, and a two-edge ring must carry an arc: two
///   straight edges bound no area, and the sum would answer `Outside`
///   everywhere — the permissive reply, for input that is not a ring. (Two
///   arcs bound a lens; an arc and its chord bound a circular segment; both
///   are real rings this predicate answers.)
/// - **An arc's corners must resolve**: consecutive corners further apart
///   than `join`. An arc edge whose ends coincide within `join` is ambiguous
///   between a null edge and a full circle — `2π` of winding hangs on the
///   difference — so the ring is refused, not guessed at.
/// - **An arc's end corner must sit on its circle**: the radius through the
///   start corner and the radius through the end corner must agree within
///   `join`. Within that agreement the modelled arc (the circle through the
///   start corner) and the caller's intent differ by less than the band the
///   first pass already refuses, so no decided answer can be wrong for the
///   mismatch; beyond it the input is not an arc edge at all.
///
/// Non-finite input fails each of those checks in the accepting direction
/// (`NaN` passes no `<=`), so it is refused with `NaN` carried out, never
/// decided — [`segment_distance`]'s convention, kept by [`arc_distance`].
#[cfg_attr(not(test), expect(dead_code, reason = "see RingEdge"))]
pub(crate) fn ring_contains_edges(ring: &[RingEdge], p: DVec2, tol: &Tolerance) -> Containment {
    let join = tol.join();
    let refused = Containment::Indeterminate { distance: f64::NAN };
    if ring.len() < 2 || !p.is_finite() {
        return refused;
    }
    if ring.len() == 2
        && ring
            .iter()
            .all(|edge| matches!(edge, RingEdge::Line { .. }))
    {
        return refused;
    }
    // Validity pass: every arc edge's derived circle must be real before any
    // distance to it means anything. Both checks are written in the accepting
    // form so a NaN anywhere falls through to the refusal.
    for (index, edge) in ring.iter().enumerate() {
        if let RingEdge::Arc { from, center, .. } = *edge {
            let to = ring[(index + 1) % ring.len()].from();
            let corners_resolve = from.distance_squared(to) > join * join;
            let radii_agree = ((from - center).length() - (to - center).length()).abs() <= join;
            if !(corners_resolve && radii_agree) {
                return refused;
            }
        }
    }
    for (index, edge) in ring.iter().enumerate() {
        let to = ring[(index + 1) % ring.len()].from();
        let distance = match *edge {
            RingEdge::Line { from } => segment_distance(from, to, p),
            RingEdge::Arc { from, center, ccw } => arc_distance(from, center, ccw, to, p),
        };
        if !distance.is_finite() || distance <= join {
            return Containment::Indeterminate { distance };
        }
    }
    let mut turned = 0.0;
    for (index, edge) in ring.iter().enumerate() {
        let to = ring[(index + 1) % ring.len()].from();
        turned += match *edge {
            RingEdge::Line { from } => {
                let (a, b) = (from - p, to - p);
                a.perp_dot(b).atan2(a.dot(b))
            }
            RingEdge::Arc { from, center, ccw } => arc_turn(from, center, ccw, to, p),
        };
    }
    if !turned.is_finite() {
        return refused;
    }
    if turned.abs() > std::f64::consts::PI {
        Containment::Inside
    } else {
        Containment::Outside
    }
}

/// The continuous turn of the vector `x − p` as `x` traverses the arc from
/// `from` to `to` — "the angular span of the arc as seen from `p`", in closed
/// form: **the chord's principal turn, plus `±2π` exactly when the arc wraps
/// the query.**
///
/// # The closed form, and its proof
///
/// Two paths from `A` to `B` that avoid `p` accumulate turns differing by
/// `2π · w`, where `w` is the winding number about `p` of the loop that
/// follows the first path and returns along the second (the paths are
/// homotopic in the punctured plane exactly when `w = 0`). Take the second
/// path to be the chord. The loop — arc out, chord back — is a Jordan curve
/// (a circle meets a line at most twice, so the arc meets its own chord only
/// at the shared endpoints) bounding the **lune** between arc and chord, so
/// `w` is `±1` for `p` inside the lune and `0` outside, signed by the
/// traversal direction: the lune sits on the arc's concave side, which a
/// counterclockwise arc keeps on its left, so `w = +1` for `ccw`, `−1`
/// otherwise. Hence
///
/// ```text
/// turn = atan2(cross(A−p, B−p), dot(A−p, B−p)) + direction · 2π · [p in lune]
/// ```
///
/// with the lune membership itself two closed-form tests:
///
/// - **inside the circle**: `|p − c| < r`, strictly — the circle part of the
///   lune's boundary is the arc, and a query within `join` of it never
///   reaches this function (the band pass refused it), so the comparison is
///   never asked to split a hair;
/// - **on the arc's side of the chord**: the chord line splits the disk into
///   two lunes, one per arc; ours is the side the arc departs toward. The
///   departure tangent at `A` — `perp(A − c)` for `ccw`, its negation
///   otherwise — is transverse to the chord for every sweep in `(0, 2π)`
///   (the inscribed-angle theorem puts `sweep/2 ∈ (0, π)` between chord and
///   tangent), so `sign(cross(B − A, departure))` names the arc's side with
///   no trigonometry and no degenerate case left open.
///
/// # Why the branch cut cannot disagree with the side test
///
/// Both discontinuities sit on the open chord segment: crossing it flips the
/// principal value by `2π` *and* toggles lune membership, and the two cancel
/// — that is what makes `turn` continuous there, as the true sweep is. That
/// cancellation survives floating point because both readers key on **the
/// same `cross` value**: `cross(A−p, B−p)` is algebraically
/// `cross(B−A, p−A)`, so its sign *is* `p`'s side of the chord, and `atan2`
/// resolves `±π` by that sign too — including the signed zero, since
/// `atan2(±0, x<0) = ±π` and [`f64::is_sign_positive`] reads the same bit.
/// A query exactly on the chord therefore gets one of the two agreeing
/// answers, never a `2π` tear. (`p` on the chord of an arc is a legitimate,
/// decidable query — the chord is not the boundary, the arc is.)
///
/// The caller guarantees `p` clear of the **arc** by more than `join` (band
/// pass) and the chord resolvable (validity pass); nothing here divides, so
/// finite input yields a finite turn.
#[cfg_attr(not(test), expect(dead_code, reason = "see RingEdge"))]
fn arc_turn(from: DVec2, center: DVec2, ccw: bool, to: DVec2, p: DVec2) -> f64 {
    let (a, b) = (from - p, to - p);
    let cross = a.perp_dot(b);
    let turn = cross.atan2(a.dot(b));
    let inside_circle = (p - center).length_squared() < (from - center).length_squared();
    let radial = from - center;
    let departure = if ccw {
        DVec2::new(-radial.y, radial.x)
    } else {
        DVec2::new(radial.y, -radial.x)
    };
    let arc_side_positive = (to - from).perp_dot(departure) > 0.0;
    if inside_circle && cross.is_sign_positive() == arc_side_positive {
        turn + if ccw {
            std::f64::consts::TAU
        } else {
            -std::f64::consts::TAU
        }
    } else {
        turn
    }
}

/// Distance from `p` to the arc from `from` to `to` about `center`, clamped
/// to the sweep. `NaN` for non-finite input, which fails every `<=` and so
/// cannot silence a check — [`segment_distance`]'s convention, as item 2 of
/// the arc-arm checklist in [`intersect`](super::intersect) requires.
///
/// # The candidate set, and its proof (the `TOOL-314` obligation)
///
/// `d(p, x(θ))² = |p−c|² + r² − 2r|p−c|cos(θ − θ_p)` depends on `θ` only
/// through `cos(θ − θ_p)`, so over any angular interval it has one interior
/// extremum candidate — the **radial foot** `θ = θ_p`, where the distance is
/// `| |p−c| − r |` — and otherwise takes its minimum at an **endpoint**. The
/// candidates are therefore the foot, kept only when its angle lies inside
/// the sweep, plus the two ends: three, exact, no search. (The same set
/// `intersect`'s checklist item 6 states for the crossing arms.)
///
/// The in-sweep test wraps angles with `rem_euclid`, whose one hazard — a
/// tiny negative input rounding *up* to the divisor (`acquire.rs` documents
/// it) — can only drop the foot at the sweep's very start, where the start
/// endpoint is the same candidate to first order: the switch is continuous,
/// so the answer moves by nothing measurable. A degenerate query at the
/// exact centre keeps every candidate at distance `r` and needs no case.
#[cfg_attr(not(test), expect(dead_code, reason = "see RingEdge"))]
fn arc_distance(from: DVec2, center: DVec2, ccw: bool, to: DVec2, p: DVec2) -> f64 {
    if !(from.is_finite() && center.is_finite() && to.is_finite() && p.is_finite()) {
        return f64::NAN;
    }
    let tau = std::f64::consts::TAU;
    let ends = (p - from).length().min((p - to).length());
    let radius = (from - center).length();
    let v = p - center;
    let foot = (v.length() - radius).abs();
    let theta_from = (from.y - center.y).atan2(from.x - center.x);
    let theta_to = (to.y - center.y).atan2(to.x - center.x);
    let theta_p = v.y.atan2(v.x);
    let (sweep, offset) = if ccw {
        (
            (theta_to - theta_from).rem_euclid(tau),
            (theta_p - theta_from).rem_euclid(tau),
        )
    } else {
        (
            (theta_from - theta_to).rem_euclid(tau),
            (theta_from - theta_p).rem_euclid(tau),
        )
    };
    if offset <= sweep {
        foot.min(ends)
    } else {
        ends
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

    // ---- the arc arm (`ring_contains_edges`, TOOL-323) ----

    /// The row's named shape: a pac-man — one unit-circle arc from `(1, 0)`
    /// counterclockwise through the top and left to `(0, −1)` (sweep `3π/2`),
    /// closed by two radii through the centre. Seen from interior queries on
    /// the left, the arc spans well over `π` (≈ 5.18 rad from `(−0.5, 0)`),
    /// which is exactly the case a chord sum misclassifies.
    fn pac_man() -> [RingEdge; 3] {
        [
            RingEdge::Arc {
                from: DVec2::new(1.0, 0.0),
                center: DVec2::ZERO,
                ccw: true,
            },
            RingEdge::Line {
                from: DVec2::new(0.0, -1.0),
            },
            RingEdge::Line { from: DVec2::ZERO },
        ]
    }

    /// A ring of straight edges is the corner predicate with different
    /// spelling: same verdicts on the square, both ways of asking.
    #[test]
    fn line_only_edge_rings_agree_with_the_corner_predicate() {
        let corners = square();
        let edges: Vec<RingEdge> = corners
            .iter()
            .map(|&from| RingEdge::Line { from })
            .collect();
        for p in [
            DVec2::splat(2.0),
            DVec2::splat(9.0),
            DVec2::new(tol().join() * 0.5, 2.0),
        ] {
            assert_eq!(
                ring_contains_edges(&edges, p, &tol()),
                ring_contains(&corners, p, &tol()),
                "the two spellings disagree at {p}"
            );
        }
    }

    /// **The defect this arm exists for.** From `(−0.5, 0)` the pac-man's arc
    /// sweeps ≈ 297°: the true turn wraps once, so the point is inside, and
    /// the arc-aware sum says so — while the same ring read as chord corners
    /// (the triangle of the two endpoints and the centre) answers `Outside`
    /// for the same query. That pinned pair is the misclassification the row
    /// names, demonstrated rather than described.
    #[test]
    fn an_arc_spanning_over_pi_about_the_query_wraps_the_sum() {
        let p = DVec2::new(-0.5, 0.0);
        assert_eq!(
            ring_contains_edges(&pac_man(), p, &tol()),
            Containment::Inside
        );
        let chords = [DVec2::new(1.0, 0.0), DVec2::new(0.0, -1.0), DVec2::ZERO];
        assert_eq!(ring_contains(&chords, p, &tol()), Containment::Outside);
    }

    /// A two-edge ring is real once an arc is involved: two semicircles make
    /// a disk, and the on-chord query `(0.3, 0)` sits on BOTH edges' chords —
    /// the signed-zero seam of both terms at once — yet lands exactly `2π`.
    #[test]
    fn a_lens_of_two_arcs_bounds_area() {
        let lens = [
            RingEdge::Arc {
                from: DVec2::new(-1.0, 0.0),
                center: DVec2::ZERO,
                ccw: true,
            },
            RingEdge::Arc {
                from: DVec2::new(1.0, 0.0),
                center: DVec2::ZERO,
                ccw: true,
            },
        ];
        assert_eq!(
            ring_contains_edges(&lens, DVec2::new(0.0, 0.5), &tol()),
            Containment::Inside
        );
        assert_eq!(
            ring_contains_edges(&lens, DVec2::new(0.0, 1.5), &tol()),
            Containment::Outside
        );
        assert_eq!(
            ring_contains_edges(&lens, DVec2::new(0.3, 0.0), &tol()),
            Containment::Inside
        );
    }

    /// Two straight edges bound no area, and the refusal — not `Outside` — is
    /// the answer, exactly as the corner predicate refuses fewer than three
    /// corners. One edge refuses too, arc or not.
    #[test]
    fn a_ring_of_edges_that_bounds_no_area_is_refused() {
        let two_lines = [
            RingEdge::Line { from: DVec2::ZERO },
            RingEdge::Line {
                from: DVec2::new(4.0, 0.0),
            },
        ];
        let one_arc = [RingEdge::Arc {
            from: DVec2::new(1.0, 0.0),
            center: DVec2::ZERO,
            ccw: true,
        }];
        assert!(matches!(
            ring_contains_edges(&two_lines, DVec2::splat(2.0), &tol()),
            Containment::Indeterminate { distance } if distance.is_nan()
        ));
        assert!(matches!(
            ring_contains_edges(&one_arc, DVec2::splat(2.0), &tol()),
            Containment::Indeterminate { distance } if distance.is_nan()
        ));
    }

    /// Winding is irrelevant with arcs too: the pac-man traversed backwards —
    /// edge order reversed, every corner handed to the following edge, the
    /// arc flipped to clockwise — answers identically.
    #[test]
    fn reversing_the_ring_preserves_the_verdicts() {
        let reversed = [
            RingEdge::Line {
                from: DVec2::new(1.0, 0.0),
            },
            RingEdge::Line { from: DVec2::ZERO },
            RingEdge::Arc {
                from: DVec2::new(0.0, -1.0),
                center: DVec2::ZERO,
                ccw: false,
            },
        ];
        for (p, verdict) in [
            (DVec2::new(-0.5, 0.0), Containment::Inside),
            (DVec2::new(-1.5, 0.0), Containment::Outside),
            (DVec2::new(0.5, -0.5), Containment::Outside),
        ] {
            assert_eq!(ring_contains_edges(&reversed, p, &tol()), verdict, "at {p}");
        }
    }

    /// The band is measured to the ARC, in both directions of the contrast: a
    /// query hugging the bulge is refused although it is ~1.4 m from the
    /// chord, and a query ON the chord — 0.29 m from the arc — is decided.
    /// A chord-measured band would get both wrong.
    #[test]
    fn the_band_measures_point_to_arc_not_point_to_chord() {
        let join = tol().join();
        for p in [
            DVec2::new(0.0, 1.0 - join * 0.5),
            DVec2::new(0.0, 1.0 + join * 0.5),
        ] {
            assert!(
                matches!(
                    ring_contains_edges(&pac_man(), p, &tol()),
                    Containment::Indeterminate { distance } if distance <= join
                ),
                "{p} hugs the bulge and must be refused with its distance"
            );
        }
        assert_eq!(
            ring_contains_edges(&pac_man(), DVec2::new(0.5, -0.5), &tol()),
            Containment::Outside
        );
    }

    /// The mouth of the pac-man lies ON the arc's full circle, but not on the
    /// arc: the sweep clamp keeps the band from refusing it, and the winding
    /// decides `Outside`. A full-circle distance would refuse every query
    /// here as boundary.
    #[test]
    fn the_gap_side_of_the_circle_is_the_mouth_not_the_boundary() {
        let p = DVec2::new(
            std::f64::consts::FRAC_1_SQRT_2,
            -std::f64::consts::FRAC_1_SQRT_2,
        );
        assert_eq!(
            ring_contains_edges(&pac_man(), p, &tol()),
            Containment::Outside
        );
    }

    /// The band is the caller's `join` on the arc path too (invariant 4): a
    /// coarser document refuses a bulge-adjacent query the default decides.
    #[test]
    fn the_arc_band_is_the_callers_tolerance() {
        let default = Tolerance::default();
        let coarse = Tolerance::new(default.linear(), default.angular(), 1.0e-2)
            .expect("a coarser join is still a valid tolerance");
        let p = DVec2::new(0.0, 1.0 - 1.0e-3);
        assert_eq!(
            ring_contains_edges(&pac_man(), p, &default),
            Containment::Inside
        );
        assert!(matches!(
            ring_contains_edges(&pac_man(), p, &coarse),
            Containment::Indeterminate { .. }
        ));
    }

    /// Mirroring the plane flips counterclockwise to clockwise: the mirrored
    /// pac-man (arc through the bottom, mouth in the upper-right quadrant)
    /// answers the mirrored queries identically.
    #[test]
    fn a_clockwise_ring_mirrors_the_counterclockwise_one() {
        let mirrored = [
            RingEdge::Arc {
                from: DVec2::new(1.0, 0.0),
                center: DVec2::ZERO,
                ccw: false,
            },
            RingEdge::Line {
                from: DVec2::new(0.0, 1.0),
            },
            RingEdge::Line { from: DVec2::ZERO },
        ];
        for (p, verdict) in [
            (DVec2::new(-0.5, 0.0), Containment::Inside),
            (DVec2::new(-1.5, 0.0), Containment::Outside),
            (
                DVec2::new(
                    std::f64::consts::FRAC_1_SQRT_2,
                    std::f64::consts::FRAC_1_SQRT_2,
                ),
                Containment::Outside,
            ),
        ] {
            assert_eq!(ring_contains_edges(&mirrored, p, &tol()), verdict, "at {p}");
        }
    }

    /// The closed form is exact at a site-scale offset, like the chord sum:
    /// the same pac-man 100 km out answers the same three ways.
    #[test]
    fn an_arc_ring_at_site_scale_offset_answers_the_same() {
        let offset = DVec2::splat(1.0e5);
        let shifted: Vec<RingEdge> = pac_man()
            .iter()
            .map(|edge| match *edge {
                RingEdge::Line { from } => RingEdge::Line {
                    from: from + offset,
                },
                RingEdge::Arc { from, center, ccw } => RingEdge::Arc {
                    from: from + offset,
                    center: center + offset,
                    ccw,
                },
            })
            .collect();
        for (p, verdict) in [
            (DVec2::new(-0.5, 0.0), Containment::Inside),
            (DVec2::new(-1.5, 0.0), Containment::Outside),
            (DVec2::new(0.5, -0.5), Containment::Outside),
        ] {
            assert_eq!(
                ring_contains_edges(&shifted, p + offset, &tol()),
                verdict,
                "at {p} + 1e5"
            );
        }
    }

    /// An arc whose end corner leaves the circle through its start corner is
    /// not an arc edge: refused with `NaN`, never modelled as one circle or
    /// the other.
    #[test]
    fn an_arc_whose_end_corner_leaves_its_circle_is_refused() {
        let join = tol().join();
        let broken = [
            RingEdge::Arc {
                from: DVec2::new(1.0, 0.0),
                center: DVec2::ZERO,
                ccw: true,
            },
            RingEdge::Line {
                from: DVec2::new(0.0, -1.0 - 10.0 * join),
            },
            RingEdge::Line { from: DVec2::ZERO },
        ];
        assert!(matches!(
            ring_contains_edges(&broken, DVec2::new(-0.5, 0.0), &tol()),
            Containment::Indeterminate { distance } if distance.is_nan()
        ));
    }

    /// An arc whose corners coincide within `join` is ambiguous between a
    /// null edge and a full circle — `2π` of winding apart — so the ring is
    /// refused rather than guessed at.
    #[test]
    fn an_arc_below_topological_resolution_is_refused() {
        let near_full = [
            RingEdge::Arc {
                from: DVec2::new(1.0, 0.0),
                center: DVec2::ZERO,
                ccw: true,
            },
            RingEdge::Line {
                from: DVec2::new(1.0, tol().join() * 0.1),
            },
        ];
        assert!(matches!(
            ring_contains_edges(&near_full, DVec2::ZERO, &tol()),
            Containment::Indeterminate { distance } if distance.is_nan()
        ));
    }

    /// Non-finite input — the query or the arc's own data — is never decided,
    /// the same fail-closed reply as the corner predicate's.
    #[test]
    fn a_non_finite_arc_ring_or_query_is_never_decided() {
        let bad_center = [
            RingEdge::Arc {
                from: DVec2::new(1.0, 0.0),
                center: DVec2::new(f64::NAN, 0.0),
                ccw: true,
            },
            RingEdge::Line {
                from: DVec2::new(0.0, -1.0),
            },
            RingEdge::Line { from: DVec2::ZERO },
        ];
        assert_eq!(
            ring_contains_edges(&bad_center, DVec2::new(-0.5, 0.0), &tol()).inside(),
            None
        );
        assert_eq!(
            ring_contains_edges(&pac_man(), DVec2::new(f64::NAN, 0.0), &tol()).inside(),
            None
        );
    }

    /// The circular segment the `transform.rs` fixture bounds — its radius-2
    /// quarter arc plus the closing chord — with a query in the lune between
    /// chord and arc: inside to the arc-aware sum, invisible to the corner
    /// predicate, which holds two corners and refuses. That pair is what the
    /// arm adds over the chord reading for the fixtures that exist today.
    #[test]
    fn the_transform_fixtures_segment_ring_is_answered_here() {
        let segment_ring = [
            RingEdge::Arc {
                from: DVec2::new(2.0, 0.0),
                center: DVec2::ZERO,
                ccw: true,
            },
            RingEdge::Line {
                from: DVec2::new(0.0, 2.0),
            },
        ];
        let in_lune = DVec2::new(1.2, 1.2);
        assert_eq!(
            ring_contains_edges(&segment_ring, in_lune, &tol()),
            Containment::Inside
        );
        assert_eq!(
            ring_contains_edges(&segment_ring, DVec2::new(1.5, 1.5), &tol()),
            Containment::Outside
        );
        let chords = [DVec2::new(2.0, 0.0), DVec2::new(0.0, 2.0)];
        assert_eq!(ring_contains(&chords, in_lune, &tol()).inside(), None);
    }
}
