//! Planar curve offset: a polyline moved sideways by a signed distance, in its
//! own plane. Task `6.0`.
//!
//! The operation `PLAN.md`'s Phase 6 section names first — "a 200 mm wall from a
//! centreline is an offset polyline, today picked point by point" — and the
//! cheapest modelling capability the roadmap has left. It needs no boolean
//! machinery and no new geometry type: the predicates it stands on are the ones
//! `0.2b` moved into [`kernel::geom::intersect`](crate::kernel::geom::intersect)
//! precisely so that a second consumer would not have to copy them.
//!
//! # What this module is, and what it is not
//!
//! It is **one pure function**, [`offset`], and the types it takes and refuses
//! with. There is no tool, no command and no registration here, following the
//! division `0.4b` / `3.3` / `3.7` already established for extrusion: the kernel
//! operation lands first and by itself. The `Offset` command is a later row and
//! deliberately not this one — it would put this work on
//! `crate-wasm/src/wasm_api/commands.rs`, which two open rows already own.
//!
//! It offers **miter joins only**. That is the join a mitred wall corner wants
//! and it is exact; round and bevel joins, and a miter *limit*, are the D12
//! extension named below rather than code written today.
//!
//! # Why the input is a kernel type and not [`Polyline`](crate::model::Polyline)
//!
//! `crate/src/kernel/topo/store.rs` states the layering the whole crate keeps:
//! "`kernel/` must not depend on `model/` (the dependency runs the other way:
//! `model/store.rs` imports `kernel::topo::id::EntityId`)". A drawn curve is a
//! *document* object, so consuming one here would invert that for the sake of a
//! `Vec<DVec3>` and a `bool`. [`PlanarCurve`] is this operation's own dumb
//! carrier, exactly as [`Profile`](super::extrude::Profile) is `extrude`'s, and
//! the bridge from [`DrawnCurve`](crate::model::DrawnCurve) belongs where
//! `ExtrudeCrv` already puts it: in the command layer, which sits above both.
//!
//! The one thing that had to be carried across rather than re-derived is the
//! **closing side** of a ring. `IDEA-164` caught a renderer that drew three
//! sides of every rectangle because the wrap-around was written a second time,
//! in a body no test compiled (D40). [`PlanarCurve::segments`] is this module's
//! single statement of what the curve covers, it is host-tested, and every walk
//! below is indexed from [`PlanarCurve::segment_count`] so the two cannot drift.
//!
//! # The extensions this shape leaves room for (D12)
//!
//! Both are on the roadmap, neither is built here:
//!
//! - **Arc segments.** [`PlanarCurve`] is an enum over one variant, the shape
//!   [`FlatEdge`] and [`DrawnCurve`](crate::model::DrawnCurve) both already
//!   take. A true arc offset is a concentric arc, so it is an arm of this
//!   function rather than a second public one — and every caller that cannot
//!   chord an arc becomes a compile error the day the variant lands, instead of
//!   a polygon drawn where a circle was meant.
//! - **Offset as a wall's own parameter.** `7.0` puts a recipe on
//!   `Provenance::Derived`; a wall generated from a centreline and a width is
//!   that recipe with this operation inside it. Returning a plain curve rather
//!   than mutating a document is what keeps that reachable.

use crate::kernel::geom::intersect::{edges_cross, Crossing, FlatEdge};
use crate::kernel::geom::Line2;
use crate::kernel::tol::{unit, Tolerance};
use glam::{DVec2, DVec3};
use std::fmt;

/// A curve in a plane, in the form [`offset`] both takes and returns.
///
/// An enum over a single variant, and deliberately so (**D12**) — see the module
/// header. Offsetting is one of the few operations whose output is the same kind
/// of thing as its input, so one type serves both ends and the arc arm lands in
/// one place rather than two.
///
/// **A dumb carrier**, like [`Profile`](super::extrude::Profile): the fields are
/// public and nothing is checked on construction, so that every diagnostic comes
/// from [`offset`] and there is only one place to read them. Planarity in
/// particular is *not* a property of this type — the plane is named by the
/// caller, at the call, because the same corners can be planar with respect to
/// one normal and not another.
#[derive(Clone, Debug, PartialEq)]
pub enum PlanarCurve {
    /// Straight segments through `corners`, in order.
    Polyline {
        /// The corners, in draw order, world coordinates, f64.
        ///
        /// A closed curve's first corner appears **once**: the closing side is
        /// `closed`, not a repeated point — the same representation
        /// [`Polyline`](crate::model::Polyline) stores and
        /// [`Profile::polygon`](super::extrude::Profile::polygon) takes.
        corners: Vec<DVec3>,
        /// Does the last corner join back to the first?
        closed: bool,
    },
}

impl PlanarCurve {
    /// A polyline through `corners`, open or closed.
    pub const fn polyline(corners: Vec<DVec3>, closed: bool) -> Self {
        Self::Polyline { corners, closed }
    }

    /// How many straight segments the curve has: one per corner when closed,
    /// one fewer when open.
    ///
    /// The below-minimum shapes are counted honestly rather than by the formula,
    /// because this type checks nothing and every loop in this module is indexed
    /// from here: a closed curve needs two corners before it has a closing side
    /// at all, so one corner closed is zero segments and not one. [`offset`]
    /// refuses those shapes long before the arithmetic matters — the walk still
    /// has to agree with itself.
    pub fn segment_count(&self) -> usize {
        let Self::Polyline { corners, closed } = self;
        match (closed, corners.len()) {
            (true, count) if count >= 2 => count,
            (true, _) => 0,
            (false, count) => count.saturating_sub(1),
        }
    }

    /// Every straight segment as its two endpoints, in draw order: each
    /// consecutive corner pair, then — when the curve is closed — the closing
    /// side from the last corner back to the first.
    ///
    /// **The one definition of what the curve covers in this crate half**, for
    /// the reason [`Polyline::segments`](crate::model::Polyline::segments)
    /// states on the model side: a wrap-around written twice is written wrong
    /// once. Yields exactly [`PlanarCurve::segment_count`] items.
    pub fn segments(&self) -> impl Iterator<Item = (DVec3, DVec3)> + '_ {
        let Self::Polyline { corners, closed } = self;
        // The closing side is the pair the wrap-around makes rather than a pair
        // in the list, so `windows(2)` cannot see it. A slice pattern rather
        // than indexing: it says "both ends exist" without a panic path.
        let closing = match (closed, corners.as_slice()) {
            (true, [first, .., last]) => Some((*last, *first)),
            _ => None,
        };
        corners
            .windows(2)
            .map(|pair| (pair[0], pair[1]))
            .chain(closing)
    }
}

/// Why a curve cannot be offset.
///
/// One variant per distinguishable cause, each carrying the ordinals a caller
/// can point at — the shape
/// [`ExtrudeError`](super::extrude::ExtrudeError) and
/// [`CurveError`](crate::model::CurveError) both take, and for their reason:
/// these are modelling failures a tool has to explain to the user ("that wall is
/// 200 mm wide and the notch is 150"), not numerical ones with a single obvious
/// cause.
///
/// **`segment` fields are indices into [`PlanarCurve::segments`]**, which for a
/// closed ring includes the closing side as its last item. A fault at a *corner*
/// is named by the segment **leaving** it, matching
/// [`ExtrudeError::HoleOutsideBoundary`](super::extrude::ExtrudeError::HoleOutsideBoundary);
/// `corner` fields, where they appear, are indices into the corner list itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum OffsetError {
    /// Fewer corners than the shape needs: two for an open chain, three for a
    /// closed ring, since two corners closed is one segment drawn twice.
    TooFewCorners {
        /// How many were given.
        corners: usize,
        /// Whether they were offered as a closed ring.
        closed: bool,
    },
    /// A corner is not a finite coordinate. Refused rather than passed on: an
    /// infinity here surfaces as a `NaN` corner several operations later with
    /// nothing left pointing at the input that caused it.
    NonFiniteCorner {
        /// Index of the offending corner.
        corner: usize,
    },
    /// The offset distance is not a finite number, so there is no curve to
    /// build.
    NonFiniteDistance {
        /// What was asked for.
        distance: f64,
    },
    /// The offset distance is no larger than `join`, so every corner of the
    /// result would be the same point as its source to the topology.
    ///
    /// The band is `join` rather than `linear` deliberately. A zero offset is
    /// the obvious case, but an offset of 1e-6 m is the same request wearing a
    /// number: `join` is the distance at which two points are one vertex, so
    /// such a curve is one the model cannot tell from the curve it came from —
    /// and D12 prefers refusing a form now to withdrawing it later.
    DistanceTooSmall {
        /// What was asked for.
        distance: f64,
    },
    /// The plane normal has no usable direction: zero, non-finite, or of a
    /// magnitude outside the band [`unit`] accepts.
    DegenerateNormal,
    /// A corner does not lie in the plane through the first corner with the
    /// given normal.
    ///
    /// Measured at `join`, the same band
    /// [`ExtrudeError::NonPlanarProfile`](super::extrude::ExtrudeError::NonPlanarProfile)
    /// uses, so a profile `extrude` would accept as planar is one this accepts
    /// too. A normal that is simply the wrong one for the curve arrives here.
    NonPlanarCurve {
        /// Index of the offending corner.
        corner: usize,
        /// Its distance from the plane, in metres.
        deviation: f64,
    },
    /// Two consecutive corners are one point in the plane, so the segment
    /// between them has no direction to offset sideways from.
    ///
    /// Measured **after projection into the plane**, which is the length this
    /// operation actually uses. For a curve that is planar to begin with that is
    /// its true length, so a curve
    /// [`DrawnCurve::polyline`](crate::model::DrawnCurve::polyline) accepted is
    /// never refused here; a segment leaning out of the plane is shorter seen
    /// from it, and [`OffsetError::NonPlanarCurve`] bounds how much shorter.
    CoincidentCorners {
        /// Which segment collapsed.
        segment: usize,
        /// Its length in the plane, in metres.
        distance: f64,
    },
    /// The curve doubles back on itself at a corner: the two segments meeting
    /// there are antiparallel within the angular tolerance, so their offset
    /// carriers are parallel and distinct and have no join point.
    ///
    /// Refused rather than capped, per D12: a spike wants an end treatment
    /// (round, square) and this operation offers only miters, so accepting one
    /// now would mean choosing a cap silently. Adding a join style later is
    /// backwards-compatible; changing what a mitred spike means is not.
    ReversedCorner {
        /// The segment leaving the corner.
        segment: usize,
    },
    /// A miter join landed on a non-finite point.
    ///
    /// Unreachable for a corner turning through anything the angular tolerance
    /// can resolve — [`OffsetError::ReversedCorner`] takes the rest — and kept
    /// for the reason
    /// [`ExtrudeError::BuilderRefusedHandle`](super::extrude::ExtrudeError::BuilderRefusedHandle)
    /// is kept: a bug here should fail closed rather than return a `NaN` corner.
    UnboundedCorner {
        /// The segment leaving the corner.
        segment: usize,
    },
    /// The offset ate a segment: at this distance the segment's two corners
    /// have met, or crossed over each other, so the curve has collapsed
    /// locally.
    ///
    /// This is the concave case — a 200 mm offset into a 150 mm notch — and it
    /// is reported here rather than trimmed, because a trimmed answer is a
    /// *different curve* from the one asked for and the caller is the one that
    /// can say whether that is acceptable. Returning the untrimmed curve
    /// instead is the outcome this whole check exists to prevent:
    /// [`extrude`](super::extrude::extrude) would then refuse it as
    /// `SelfIntersectingRing`, and the user would read a diagnostic about a
    /// profile they never drew.
    OffsetCollapsed {
        /// Which segment.
        segment: usize,
        /// Its signed length after offsetting, measured along the direction the
        /// source segment ran: zero when the corners met, negative when they
        /// crossed over.
        length: f64,
    },
    /// Two segments of the offset curve cross, so the result is not a simple
    /// curve however well each corner behaved locally.
    ///
    /// The non-local counterpart of [`OffsetError::OffsetCollapsed`]: an offset
    /// large enough to bring two distant parts of the curve together produces
    /// this without any single segment reversing.
    SelfIntersecting {
        /// One of the two segments.
        first: usize,
        /// ...and the other.
        second: usize,
    },
    /// Two segments of the offset curve pass within `join` of one another
    /// without crossing cleanly, so whether the result self-intersects has no
    /// answer.
    ///
    /// Reported rather than guessed, which is the convention
    /// [`Crossing`] states and the reason it is three-valued: "they do not
    /// cross" is the permissive reply, and settling this band by the sign of a
    /// float decides by luck what the tolerance says is undecidable.
    IndeterminateOffset {
        /// One of the two segments.
        first: usize,
        /// ...and the other.
        second: usize,
        /// Their separation, in metres: at most `join`, or `NaN` if the
        /// arithmetic itself failed.
        distance: f64,
    },
}

impl fmt::Display for OffsetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooFewCorners { corners, closed } => match closed {
                true => write!(f, "a closed curve needs three corners, got {corners}"),
                false => write!(f, "a curve needs two corners, got {corners}"),
            },
            Self::NonFiniteCorner { corner } => {
                write!(f, "corner {corner} is not a finite coordinate")
            }
            Self::NonFiniteDistance { distance } => {
                write!(f, "an offset of {distance} m is not a distance")
            }
            Self::DistanceTooSmall { distance } => write!(
                f,
                "an offset of {distance} m moves no corner further than the distance at which \
                 two points are one point"
            ),
            Self::DegenerateNormal => write!(f, "the plane normal has no usable direction"),
            Self::NonPlanarCurve { corner, deviation } => write!(
                f,
                "corner {corner} strays {deviation} m out of the curve's plane"
            ),
            Self::CoincidentCorners { segment, distance } => write!(
                f,
                "segment {segment} is {distance} m long in the plane: its two corners are one \
                 point"
            ),
            Self::ReversedCorner { segment } => write!(
                f,
                "the curve doubles back at the corner leading into segment {segment}, and a \
                 mitred offset has no join there"
            ),
            Self::UnboundedCorner { segment } => write!(
                f,
                "the miter at the corner leading into segment {segment} is not a finite point"
            ),
            Self::OffsetCollapsed { segment, length } => write!(
                f,
                "the offset eats segment {segment}, leaving {length} m of it"
            ),
            Self::SelfIntersecting { first, second } => write!(
                f,
                "the offset curve crosses itself: its segments {first} and {second} intersect"
            ),
            Self::IndeterminateOffset {
                first,
                second,
                distance,
            } => write!(
                f,
                "the offset curve's segments {first} and {second} pass {distance} m apart, too \
                 close to call crossing or clear"
            ),
        }
    }
}

impl std::error::Error for OffsetError {}

/// Offset `curve` by `distance` in the plane whose normal is `normal`.
///
/// # The sign
///
/// **A positive `distance` offsets to the left of the direction of travel**,
/// seen from the `normal` side — "left" in exactly the sense
/// [`side_distance`](crate::kernel::geom::intersect::side_distance) defines it,
/// positive to the left of `start -> end`. So every point of the result has
/// signed distance `+distance` from the segment it came from, and a negative
/// `distance` puts it on the right. Two consequences worth stating, because they
/// are what a caller actually reasons about:
///
/// - A ring wound **anticlockwise about the normal** has its interior on the
///   left, so a positive offset **shrinks** it and a negative one grows it.
///   Reversing the ring, or the normal, swaps that.
/// - For an open chain there is no inside, so the sign is the whole answer: a
///   200 mm wall face is the centreline offset by `+0.1` and by `-0.1`.
///
/// # Joins, and what is refused
///
/// Corners are **mitred**: the result's corner is the exact intersection of the
/// two neighbouring offset carriers, so offsetting a rectangle gives a rectangle
/// whose sides are `2 * distance` further apart, not a chorded approximation.
/// Collinear corners pass straight through. A corner where the curve doubles
/// back has no miter and is [`OffsetError::ReversedCorner`].
///
/// A miter is exact but unbounded: a corner turning through nearly half a turn
/// puts its join point arbitrarily far out, which is what a mitred join *is*. A
/// **miter limit**, and the round and bevel joins that make one useful, are left
/// for the row that first wants them (D12); adding a join-style parameter is
/// backwards-compatible, changing what a miter means is not.
///
/// The result is **checked before it is returned**: no segment may have been
/// eaten by the offset ([`OffsetError::OffsetCollapsed`]) and no two
/// non-adjacent segments may cross ([`OffsetError::SelfIntersecting`]). Between
/// them those cover the concave collapse locally and the fold-over globally, so
/// a curve that comes back from here is one
/// [`extrude`](super::extrude::extrude) will not reject as
/// `SelfIntersectingRing`. The collapse check's threshold is `max(join,
/// linear)` precisely so the same holds for `DegenerateProfileEdge`: extrude
/// refuses a profile edge at the `linear` band, and no segment this returns is
/// shorter than that (see `check_collapse`, TOOL-303).
///
/// # The result's plane
///
/// Corners are projected into the plane through the first corner with `normal`
/// and lifted back from it, so the result is **exactly** planar even when the
/// input strayed within the `join` band that [`OffsetError::NonPlanarCurve`]
/// allows. The corner *count* and the closed flag are preserved.
///
/// # Errors
///
/// Every refusal is an [`OffsetError`], and there is no partial answer: the
/// checks run before anything is built, so a rejected request costs the caller
/// nothing to unwind.
///
/// ```
/// use aurora::kernel::ops::offset::{offset, PlanarCurve};
/// use aurora::kernel::tol::Tolerance;
/// use glam::DVec3;
///
/// let tol = Tolerance::default();
/// // A 4 x 3 rectangle in the XY plane, wound anticlockwise about +Z.
/// let rectangle = PlanarCurve::polyline(
///     vec![
///         DVec3::ZERO,
///         DVec3::new(4.0, 0.0, 0.0),
///         DVec3::new(4.0, 3.0, 0.0),
///         DVec3::new(0.0, 3.0, 0.0),
///     ],
///     true,
/// );
///
/// // Negative is outward for an anticlockwise ring: a 5 x 4 rectangle.
/// let grown = offset(&rectangle, -0.5, DVec3::Z, &tol).expect("a convex ring offsets");
/// let PlanarCurve::Polyline { corners, closed } = &grown;
/// assert!(*closed && corners.len() == 4);
/// assert!((corners[0] - DVec3::new(-0.5, -0.5, 0.0)).length() < 1e-12);
/// assert!((corners[2] - DVec3::new(4.5, 3.5, 0.0)).length() < 1e-12);
///
/// // Inward by more than half the short side eats the rectangle.
/// assert!(offset(&rectangle, 2.0, DVec3::Z, &tol).is_err());
/// ```
pub fn offset(
    curve: &PlanarCurve,
    distance: f64,
    normal: DVec3,
    tol: &Tolerance,
) -> Result<PlanarCurve, OffsetError> {
    // The `match` the enum exists for (D12): an arc arm is a compile error here
    // the day one is minted, rather than an arc silently offset as a polygon.
    let PlanarCurve::Polyline { corners, closed } = curve;
    let closed = *closed;

    if !distance.is_finite() {
        return Err(OffsetError::NonFiniteDistance { distance });
    }
    if distance.abs() <= tol.join() {
        return Err(OffsetError::DistanceTooSmall { distance });
    }
    let normal = unit(normal).ok_or(OffsetError::DegenerateNormal)?;

    let count = corners.len();
    let minimum = match closed {
        true => 3,
        false => 2,
    };
    if count < minimum {
        return Err(OffsetError::TooFewCorners {
            corners: count,
            closed,
        });
    }
    for (corner, point) in corners.iter().enumerate() {
        if !point.is_finite() {
            return Err(OffsetError::NonFiniteCorner { corner });
        }
    }

    // The plane is the caller's normal through the first corner; every other
    // corner has to be in it before any of the plane geometry below means
    // anything.
    let origin = corners[0];
    for (corner, point) in corners.iter().enumerate() {
        let deviation = (*point - origin).dot(normal).abs();
        if deviation > tol.join() {
            return Err(OffsetError::NonPlanarCurve { corner, deviation });
        }
    }

    let (right, up) = plane_frame(origin, corners[1], normal)?;
    let flat: Vec<DVec2> = corners
        .iter()
        .map(|&p| DVec2::new((p - origin).dot(right), (p - origin).dot(up)))
        .collect();

    let segments = curve.segment_count();
    let mut along = Vec::with_capacity(segments);
    let mut left = Vec::with_capacity(segments);
    for segment in 0..segments {
        let step = flat[(segment + 1) % count] - flat[segment];
        let length = step.length();
        if !length.is_finite() || length <= tol.join() {
            return Err(OffsetError::CoincidentCorners {
                segment,
                distance: length,
            });
        }
        let direction = step / length;
        along.push(direction);
        // Left of `start -> end`: the direction in which `side_distance` grows.
        // `perp_dot(direction, left)` is `1`, which is the whole sign contract
        // and is pinned by a test rather than by this comment.
        left.push(DVec2::new(-direction.y, direction.x));
    }

    let frame = Frame {
        along: &along,
        left: &left,
    };
    let mut joined = Vec::with_capacity(count);
    for corner in 0..count {
        // A closed ring mitres at every corner, the wrap-around included. An
        // open chain has no neighbour at either end, so those two corners move
        // straight out from their own segment and the rest mitre.
        let point = if closed {
            miter(
                flat[corner],
                (corner + segments - 1) % segments,
                corner,
                &frame,
                distance,
                tol,
            )?
        } else if corner == 0 {
            flat[0] + left[0] * distance
        } else if corner == count - 1 {
            flat[count - 1] + left[segments - 1] * distance
        } else {
            miter(flat[corner], corner - 1, corner, &frame, distance, tol)?
        };
        joined.push(point);
    }

    check_collapse(&joined, &along, count, segments, tol)?;
    check_self_intersection(&joined, count, segments, closed, tol)?;

    Ok(PlanarCurve::Polyline {
        corners: joined
            .into_iter()
            .map(|q| origin + right * q.x + up * q.y)
            .collect(),
        closed,
    })
}

/// The unit directions of every segment and the left normal of each, in
/// [`PlanarCurve::segments`] order.
///
/// A struct rather than two parameters so [`miter`] stays under the argument
/// count clippy warns at, and because the two are meaningless apart: `left[i]`
/// is `along[i]` turned a quarter turn towards `side_distance`'s positive side.
struct Frame<'a> {
    along: &'a [DVec2],
    left: &'a [DVec2],
}

/// An orthonormal 2D frame for the curve's plane: `(right, up)` with
/// `right x up = normal`.
///
/// `right` comes from the curve's own first segment rather than from a world
/// axis, matching
/// [`flatten_profile`](super::extrude) — a footprint drawn on a tilted CPlane in
/// Phase 5 then projects with no axis-alignment luck to lose. The component
/// along the normal is removed first, so the frame is exactly orthonormal even
/// when the input strayed within the `join` band planarity allows.
///
/// # Errors
///
/// [`OffsetError::DegenerateNormal`] when the first segment has no direction in
/// the plane. Unreachable once the checks in [`offset`] have passed — a segment
/// lying along the normal would have failed planarity by its own length — and
/// kept so that a bug fails closed instead of building a frame of `NaN`.
fn plane_frame(origin: DVec3, next: DVec3, normal: DVec3) -> Result<(DVec3, DVec3), OffsetError> {
    let step = next - origin;
    let right = unit(step - normal * step.dot(normal)).ok_or(OffsetError::DegenerateNormal)?;
    let up = normal.cross(right);
    match up.is_finite() {
        true => Ok((right, up)),
        false => Err(OffsetError::DegenerateNormal),
    }
}

/// Where the offsets of two consecutive segments meet.
///
/// The closed form for a miter join. With `a` and `b` the two left normals, the
/// point is `corner + distance * (a + b) / (1 + a . b)`: the unique point at
/// signed distance `distance` from both carriers, exact for every turn the
/// angular tolerance can resolve. For a right angle the denominator is `1` and
/// the offset corner is the plain diagonal; for a collinear corner it is `2` and
/// the formula reduces to the segment's own offset, which is why that case needs
/// no special arm beyond the parallel test below.
///
/// The parallel test is [`Tolerance::parallel`] on the two directions lifted
/// into 3D, not a comparison of the denominator against a threshold. That is the
/// cross-product formulation `tol.rs` requires: `1 + a . b` near a reversal is
/// `1 - cos(theta)`, which underflows f64 well before the default 1e-9 rad
/// tolerance is reached, so a denominator test cannot resolve the band it is
/// trying to name.
fn miter(
    corner: DVec2,
    incoming: usize,
    outgoing: usize,
    frame: &Frame<'_>,
    distance: f64,
    tol: &Tolerance,
) -> Result<DVec2, OffsetError> {
    let (before, after) = (frame.along[incoming], frame.along[outgoing]);
    let lift = |v: DVec2| DVec3::new(v.x, v.y, 0.0);
    if tol.parallel(lift(before), lift(after)) {
        if before.dot(after) < 0.0 {
            return Err(OffsetError::ReversedCorner { segment: outgoing });
        }
        // Collinear: both offset carriers are the same line, so either segment's
        // own offset of this corner is the join.
        return Ok(corner + frame.left[incoming] * distance);
    }
    let (a, b) = (frame.left[incoming], frame.left[outgoing]);
    let point = corner + (a + b) * (distance / (1.0 + a.dot(b)));
    match point.is_finite() {
        true => Ok(point),
        false => Err(OffsetError::UnboundedCorner { segment: outgoing }),
    }
}

/// No segment may have been eaten by the offset.
///
/// The local half of the self-intersection question, and the cheaper half: each
/// offset segment is measured **along the direction its source ran**, so the
/// signed length is positive while the segment still points the way it did,
/// zero when its two corners have met, and negative once the miters have crossed
/// over each other. That is the concave collapse in one number, and it catches
/// the case the pairwise crossing check below cannot see — two *adjacent*
/// offset segments share their join point by construction, so no crossing test
/// can separate "they meet" from "they have folded through each other".
///
/// The refusal threshold is `max(join, linear)`, not `join` alone: a result
/// segment is about to be handed to [`extrude`](super::extrude::extrude) as a
/// profile edge, and extrude refuses an edge at the **`linear`** band
/// (`Line::is_degenerate`). With `join >= linear` enforced by
/// [`Tolerance::new`] the `max` is `join` today, but writing it as the max is
/// what keeps this refusal at least as strict as extrude's by construction —
/// otherwise a segment of length in `(linear, join]` would pass here and bounce
/// off extrude as `DegenerateProfileEdge`, a diagnostic about a segment the
/// user never drew, which is the outcome [`OffsetError::OffsetCollapsed`]
/// exists to prevent (TOOL-303).
fn check_collapse(
    joined: &[DVec2],
    along: &[DVec2],
    count: usize,
    segments: usize,
    tol: &Tolerance,
) -> Result<(), OffsetError> {
    let shortest_usable = tol.linear().max(tol.join());
    for segment in 0..segments {
        let step = joined[(segment + 1) % count] - joined[segment];
        let length = step.dot(along[segment]);
        if !length.is_finite() || length <= shortest_usable {
            return Err(OffsetError::OffsetCollapsed { segment, length });
        }
    }
    Ok(())
}

/// No two non-adjacent segments of the offset curve may cross.
///
/// The non-local half. Every pair, which is the quadratic form and matches the
/// reasoning already recorded for
/// [`check_crossing_segments`](super::extrude): the curves this offsets have
/// tens of corners, and a sweep line would be a second set of degenerate cases
/// to keep in step with `join`.
///
/// Adjacent segments are skipped because meeting at a shared join point is what
/// a corner *is* — they would be reported `Indeterminate` at distance zero on
/// every well-formed curve. [`check_collapse`] is what covers them instead, and
/// the two together are the whole guarantee this operation gives about its
/// result.
///
/// **The verdict is not here** (`0.2b`): "do these two cross?" is
/// [`edges_cross`]'s answer, in `kernel/geom/intersect.rs`. What stays here is
/// the traversal — which pairs to ask about, the adjacency rule, and which
/// [`OffsetError`] a crossing raises — because that is the part no other caller
/// of the predicate shares.
fn check_self_intersection(
    joined: &[DVec2],
    count: usize,
    segments: usize,
    closed: bool,
    tol: &Tolerance,
) -> Result<(), OffsetError> {
    let edges: Vec<Line2> = (0..segments)
        .map(|segment| Line2::new(joined[segment], joined[(segment + 1) % count]))
        .collect();
    for first in 0..segments {
        for second in (first + 1)..segments {
            // Consecutive, plus the wrap-around pair when the ring closes.
            let adjacent = second == first + 1 || (closed && first == 0 && second == segments - 1);
            if adjacent {
                continue;
            }
            match edges_cross(
                FlatEdge::Segment(edges[first]),
                FlatEdge::Segment(edges[second]),
                tol,
            ) {
                Crossing::Clear => {}
                Crossing::Crosses => return Err(OffsetError::SelfIntersecting { first, second }),
                Crossing::Indeterminate { distance } => {
                    return Err(OffsetError::IndeterminateOffset {
                        first,
                        second,
                        distance,
                    })
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::geom::intersect::side_distance;

    /// Distance assertions use a margin, never the exact tolerance boundary:
    /// `length()` is `sqrt(dot)` and `sqrt` of a non-power-of-two rounds *over*
    /// the tolerance. The `0.1` session-log entry in `PLAN.md` is the incident.
    const EPS: f64 = 1e-12;

    /// The model bound D8 works to.
    const MODEL_BOUND: f64 = 1.0e4;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    fn xy(x: f64, y: f64) -> DVec3 {
        DVec3::new(x, y, 0.0)
    }

    /// A 4 x 3 rectangle in the XY plane, wound anticlockwise about +Z.
    fn rectangle() -> PlanarCurve {
        PlanarCurve::polyline(
            vec![xy(0.0, 0.0), xy(4.0, 0.0), xy(4.0, 3.0), xy(0.0, 3.0)],
            true,
        )
    }

    fn corners(curve: &PlanarCurve) -> Vec<DVec3> {
        let PlanarCurve::Polyline { corners, .. } = curve;
        corners.clone()
    }

    fn assert_corners(curve: &PlanarCurve, expected: &[DVec3]) {
        let found = corners(curve);
        assert_eq!(found.len(), expected.len(), "{found:?}");
        for (index, (got, want)) in found.iter().zip(expected).enumerate() {
            assert!(
                (*got - *want).length() < EPS,
                "corner {index}: {got} != {want}"
            );
        }
    }

    /// Twice the signed area of a closed ring in the XY plane, by the shoelace
    /// sum. Positive for an anticlockwise winding about +Z.
    fn twice_area(curve: &PlanarCurve) -> f64 {
        curve
            .segments()
            .map(|(a, b)| a.x * b.y - b.x * a.y)
            .sum::<f64>()
    }

    // -- the walk ----------------------------------------------------------

    /// `IDEA-164`'s rule, restated on this side of the crate: the closing side
    /// is a segment like every other, and this walk is where that is said.
    #[test]
    fn segments_walk_the_corners_in_order_and_close_the_ring() {
        let points = vec![xy(0.0, 0.0), xy(4.0, 0.0), xy(4.0, 3.0), xy(0.0, 3.0)];
        let open = PlanarCurve::polyline(points.clone(), false);
        let closed = PlanarCurve::polyline(points.clone(), true);

        let open_segments: Vec<_> = open.segments().collect();
        assert_eq!(
            open_segments,
            vec![
                (points[0], points[1]),
                (points[1], points[2]),
                (points[2], points[3]),
            ]
        );
        let closed_segments: Vec<_> = closed.segments().collect();
        assert_eq!(closed_segments[..3], open_segments[..]);
        assert_eq!(closed_segments[3], (points[3], points[0]));

        for curve in [&open, &closed] {
            assert_eq!(curve.segments().count(), curve.segment_count());
        }
        // The shapes `offset` refuses still have to walk without panicking,
        // since `segment_count` is what every loop below is indexed from.
        for empty in [
            PlanarCurve::polyline(Vec::new(), true),
            PlanarCurve::polyline(Vec::new(), false),
            PlanarCurve::polyline(vec![DVec3::ZERO], true),
        ] {
            assert_eq!(empty.segments().count(), empty.segment_count());
        }
    }

    // -- the sign ----------------------------------------------------------

    /// The sign contract, pinned against the convention it is stated in:
    /// `side_distance` is positive to the left of `start -> end`, and every
    /// point of a positive offset is at `+distance` from its own segment.
    ///
    /// Asserted on the *predicate* rather than on a hand-computed coordinate,
    /// because the doc comment promises the predicate's convention and a
    /// coordinate assertion would still pass if the two drifted apart.
    #[test]
    fn a_positive_offset_lies_to_the_left_of_travel() {
        let t = tol();
        let chain = PlanarCurve::polyline(vec![xy(0.0, 0.0), xy(5.0, 0.0), xy(5.0, 4.0)], false);
        let moved = offset(&chain, 0.25, DVec3::Z, &t).expect("an open chain offsets");

        let source: Vec<_> = chain.segments().collect();
        let result = corners(&moved);
        for (segment, (from, to)) in source.iter().enumerate() {
            let carrier = Line2::new(DVec2::new(from.x, from.y), DVec2::new(to.x, to.y));
            for corner in [result[segment], result[segment + 1]] {
                let side = side_distance(carrier, DVec2::new(corner.x, corner.y));
                assert!(
                    (side - 0.25).abs() < EPS,
                    "segment {segment}: {side} is not 0.25 to the left"
                );
            }
        }
        // ...and a negative distance is the same distance on the other side.
        let back = offset(&chain, -0.25, DVec3::Z, &t).expect("the other side");
        for (a, b) in corners(&back).iter().zip(result) {
            assert!((*a - b).length() > 0.4, "the two sides are 0.5 m apart");
        }
    }

    /// The same rule read the way a caller reasons about a ring: anticlockwise
    /// about the normal puts the interior on the left, so a positive offset
    /// shrinks it. Reversing the normal reverses which side "left" is, without
    /// touching the curve.
    #[test]
    fn a_positive_offset_shrinks_an_anticlockwise_ring_and_the_normal_decides_which_way() {
        let t = tol();
        let ring = rectangle();
        assert!(twice_area(&ring) > 0.0, "the fixture is anticlockwise");

        let inward = offset(&ring, 0.5, DVec3::Z, &t).expect("a convex ring offsets");
        let outward = offset(&ring, 0.5, -DVec3::Z, &t).expect("and from the other side");
        assert!(twice_area(&inward).abs() < twice_area(&ring).abs());
        assert!(twice_area(&outward).abs() > twice_area(&ring).abs());
        // Flipping the normal is exactly flipping the sign, corner for corner.
        assert_corners(
            &outward,
            &corners(&offset(&ring, -0.5, DVec3::Z, &t).unwrap()),
        );
    }

    // -- convex corners are exact ------------------------------------------

    /// A mitred rectangle is a rectangle: the corner is the intersection of the
    /// two offset carriers, not a chord across it. The corner points are
    /// asserted, not just the area, because a chorded or rounded join would
    /// keep the area plausible while moving every corner.
    #[test]
    fn a_rectangle_offsets_to_a_rectangle_with_exact_corners() {
        let t = tol();
        let grown = offset(&rectangle(), -1.0, DVec3::Z, &t).expect("outward");
        assert_corners(
            &grown,
            &[xy(-1.0, -1.0), xy(5.0, -1.0), xy(5.0, 4.0), xy(-1.0, 4.0)],
        );
        // Opposite sides are 2 * distance further apart, which is the property
        // an architect actually uses.
        let sides = corners(&grown);
        assert!(((sides[1].x - sides[0].x) - 6.0).abs() < EPS);
        assert!(((sides[2].y - sides[1].y) - 5.0).abs() < EPS);
        assert!(matches!(grown, PlanarCurve::Polyline { closed: true, .. }));
    }

    /// The miter area law for a convex ring: offsetting outward by `d` adds
    /// `perimeter * d` of strip plus `d^2 * tan(theta/2)` at each corner, where
    /// `theta` is the exterior turn. Asserted on an equilateral triangle, whose
    /// three 120-degree turns make the corner term `3 * sqrt(3) * d^2` — a
    /// number a chorded join cannot produce and a rectangle would not
    /// distinguish, since `tan(45) = 1` hides the law behind the count.
    #[test]
    fn a_convex_offset_adds_the_miter_area_law_exactly() {
        let t = tol();
        let side = 6.0;
        let height = side * 3.0_f64.sqrt() / 2.0;
        let triangle = PlanarCurve::polyline(
            vec![xy(0.0, 0.0), xy(side, 0.0), xy(side / 2.0, height)],
            true,
        );
        assert!(twice_area(&triangle) > 0.0, "anticlockwise about +Z");

        let d = 0.75;
        let grown = offset(&triangle, -d, DVec3::Z, &t).expect("a convex ring offsets");
        let expected = twice_area(&triangle) / 2.0 + 3.0 * side * d + 3.0 * 3.0_f64.sqrt() * d * d;
        let found = twice_area(&grown) / 2.0;
        assert!(
            (found - expected).abs() < 1e-9,
            "{found} != {expected}: the joins are not exact miters"
        );
    }

    /// Offsetting out and back is the identity on a convex ring — every miter
    /// is invertible, so the composition has to return the corners it started
    /// from rather than merely a similar shape.
    #[test]
    fn offsetting_out_and_back_returns_the_original_corners() {
        let t = tol();
        let ring = rectangle();
        let grown = offset(&ring, -1.5, DVec3::Z, &t).expect("outward");
        let shrunk = offset(&grown, 1.5, DVec3::Z, &t).expect("and back");
        assert_corners(&shrunk, &corners(&ring));
    }

    /// An open chain keeps its corner count and its open flag, and its ends are
    /// square: the first and last corners move perpendicular to their own
    /// segment and nowhere else, because there is no neighbour to mitre with.
    #[test]
    fn an_open_chain_keeps_its_ends_square_and_its_corner_count() {
        let t = tol();
        let chain = PlanarCurve::polyline(vec![xy(0.0, 0.0), xy(4.0, 0.0), xy(4.0, 3.0)], false);
        let moved = offset(&chain, 0.5, DVec3::Z, &t).expect("an open chain offsets");
        assert!(matches!(moved, PlanarCurve::Polyline { closed: false, .. }));
        assert_corners(&moved, &[xy(0.0, 0.5), xy(3.5, 0.5), xy(3.5, 3.0)]);
    }

    /// A collinear corner is not a special case in the arithmetic and must not
    /// become one: three points in a line offset to three points in a line, the
    /// middle one included, and the corner count is preserved rather than
    /// quietly collapsed.
    #[test]
    fn a_collinear_corner_passes_straight_through() {
        let t = tol();
        let chain = PlanarCurve::polyline(vec![xy(0.0, 0.0), xy(2.0, 0.0), xy(5.0, 0.0)], false);
        let moved = offset(&chain, 0.5, DVec3::Z, &t).expect("collinear is not degenerate");
        assert_corners(&moved, &[xy(0.0, 0.5), xy(2.0, 0.5), xy(5.0, 0.5)]);
    }

    /// The plane is the caller's, not the world's: a ring on a tilted plane
    /// offsets in that plane, so every result corner stays in it and the
    /// distances are the ring's own.
    #[test]
    fn a_tilted_plane_offsets_in_its_own_plane() {
        let t = tol();
        let normal = DVec3::new(1.0, 1.0, 1.0).normalize();
        let u = DVec3::new(1.0, -1.0, 0.0).normalize();
        let v = normal.cross(u);
        let base = DVec3::new(2.0, -3.0, 7.0);
        let ring = PlanarCurve::polyline(
            vec![
                base,
                base + u * 4.0,
                base + u * 4.0 + v * 3.0,
                base + v * 3.0,
            ],
            true,
        );
        let grown = offset(&ring, -1.0, normal, &t).expect("a tilted ring offsets");
        for corner in corners(&grown) {
            assert!(
                (corner - base).dot(normal).abs() < EPS,
                "{corner} left the plane"
            );
        }
        assert_corners(
            &grown,
            &[
                base - u - v,
                base + u * 5.0 - v,
                base + u * 5.0 + v * 4.0,
                base - u + v * 4.0,
            ],
        );
    }

    /// Nothing here depends on the coordinates being small: the same ring at the
    /// far edge of the model, where an ulp is ~2e-12 m, offsets to the same
    /// shape. The frame is taken from the curve's own first segment, which is
    /// what makes this hold.
    #[test]
    fn an_offset_at_the_model_bound_is_the_same_offset() {
        let t = tol();
        let far = DVec3::splat(MODEL_BOUND);
        let ring = PlanarCurve::polyline(
            vec![
                far,
                far + DVec3::X * 4.0,
                far + DVec3::X * 4.0 + DVec3::Y * 3.0,
                far + DVec3::Y * 3.0,
            ],
            true,
        );
        let grown = offset(&ring, -1.0, DVec3::Z, &t).expect("distance is not position");
        assert_corners(
            &grown,
            &[
                far + DVec3::new(-1.0, -1.0, 0.0),
                far + DVec3::new(5.0, -1.0, 0.0),
                far + DVec3::new(5.0, 4.0, 0.0),
                far + DVec3::new(-1.0, 4.0, 0.0),
            ],
        );
    }

    // -- collapse and self-intersection ------------------------------------

    /// The concave case, and the row's load-bearing refusal: offsetting a
    /// rectangle inward by more than half its short side eats a segment. It is
    /// **refused**, naming the segment and how much of it is left, rather than
    /// returned as a ring that `extrude` would then reject as
    /// `SelfIntersectingRing` — a diagnostic about a profile the user never
    /// drew.
    #[test]
    fn an_offset_that_eats_a_segment_is_refused_and_says_which() {
        let t = tol();
        // Half the 3 m side exactly: segment 1 is the first to go, and its two
        // corners have met rather than crossed.
        match offset(&rectangle(), 1.5, DVec3::Z, &t) {
            Err(OffsetError::OffsetCollapsed { segment, length }) => {
                assert_eq!(segment, 1, "the short side is the first to go");
                assert!(length.abs() < EPS, "{length} m of it should be left");
            }
            other => panic!("expected a collapse, got {other:?}"),
        }
        // Past it, the corners have crossed over and the length is negative.
        match offset(&rectangle(), 1.6, DVec3::Z, &t) {
            Err(OffsetError::OffsetCollapsed { segment, length }) => {
                assert_eq!(segment, 1);
                assert!((length + 0.2).abs() < EPS, "{length} should be -0.2");
            }
            other => panic!("expected a collapse, got {other:?}"),
        }
        // Just inside it, the same ring offsets cleanly — so the refusal is
        // about the geometry, not about concavity in general.
        let ok = offset(&rectangle(), 1.4, DVec3::Z, &t).expect("1.4 < 1.5");
        assert_corners(
            &ok,
            &[xy(1.4, 1.4), xy(2.6, 1.4), xy(2.6, 1.6), xy(1.4, 1.6)],
        );
    }

    /// TOOL-303: the collapse band is aligned with extrude's degenerate band.
    /// Offsetting a `w`-wide square inward by `w/2 - d` leaves its middle
    /// segments `2d` long; for `2d` in `(linear, join]` those segments are
    /// longer than extrude's `linear` degenerate threshold yet shorter than
    /// `join`, so a `join`-only check would return them — and extrude would
    /// then refuse the ring as `DegenerateProfileEdge`, a diagnostic about a
    /// segment the user never drew. The refusal must come from here.
    #[test]
    fn a_result_segment_in_the_linear_join_dead_zone_is_refused_here_not_by_extrude() {
        let t = tol();
        assert!(t.join() > t.linear(), "the dead zone needs join > linear");
        let w = 1.0;
        let square =
            PlanarCurve::polyline(vec![xy(0.0, 0.0), xy(w, 0.0), xy(w, w), xy(0.0, w)], true);
        // Middle-segment length 2d across the whole dead zone (linear, join],
        // plus a clean control just above it. The band edges themselves sit a
        // factor away: `length()` is `sqrt(dot)` and rounds at the boundary, so
        // the EPS-absolute assertions below use the same margin convention as
        // the rest of this module.
        let band = t.join().max(t.linear());
        for two_d in [
            t.linear() * 2.0,
            (t.linear() + t.join()) / 2.0,
            band / 1.5,
            band * 1.5,
        ] {
            let d = two_d / 2.0;
            let result = offset(&square, w / 2.0 - d, DVec3::Z, &t);
            if two_d <= band {
                match result {
                    Err(OffsetError::OffsetCollapsed { segment: _, length }) => {
                        assert!(
                            (length - two_d).abs() < EPS,
                            "{length} should be the leftover {two_d}"
                        );
                    }
                    other => panic!(
                        "leftover {two_d} (linear {}, join {}) must be refused here, got {other:?}",
                        t.linear(),
                        t.join()
                    ),
                }
            } else {
                assert!(
                    result.is_ok(),
                    "leftover {two_d} is above both bands: {result:?}"
                );
            }
        }
    }

    /// The non-local case: a hooked chain whose far end passes close to its
    /// start. At 0.5 m the offset is a simple curve; at 2 m two segments that
    /// are nowhere near each other in the corner list cross, with no single
    /// segment reversing — which is exactly what the collapse check cannot see.
    #[test]
    fn an_offset_that_folds_across_itself_is_refused_and_names_both_segments() {
        let t = tol();
        let hook = PlanarCurve::polyline(
            vec![
                xy(0.0, 0.0),
                xy(10.0, 0.0),
                xy(10.0, 10.0),
                xy(0.0, 10.0),
                xy(0.0, 1.0),
            ],
            false,
        );
        assert!(
            offset(&hook, 0.5, DVec3::Z, &t).is_ok(),
            "half a metre clears the 1 m gap"
        );
        match offset(&hook, 2.0, DVec3::Z, &t) {
            Err(OffsetError::SelfIntersecting { first, second }) => {
                assert_eq!((first, second), (0, 3));
            }
            other => panic!("expected a self-intersection, got {other:?}"),
        }
    }

    /// The undecidable band is reported, not resolved: an offset that brings
    /// two segments to within `join` of each other without crossing them has no
    /// answer, and `Crossing`'s three-valued contract is what carries that up.
    #[test]
    fn an_offset_that_grazes_itself_is_undecidable() {
        let t = tol();
        // The hook again, with the return leg placed so that a 2 m offset puts
        // the two segments exactly `join / 2` apart.
        let gap = 2.0 + t.join() / 2.0;
        let hook = PlanarCurve::polyline(
            vec![
                xy(0.0, 0.0),
                xy(10.0, 0.0),
                xy(10.0, 10.0),
                xy(0.0, 10.0),
                xy(0.0, gap),
            ],
            false,
        );
        match offset(&hook, 2.0, DVec3::Z, &t) {
            Err(OffsetError::IndeterminateOffset {
                first,
                second,
                distance,
            }) => {
                assert_eq!((first, second), (0, 3));
                assert!(distance <= t.join(), "{distance}");
            }
            other => panic!("expected an undecidable pair, got {other:?}"),
        }
    }

    /// A curve that doubles back has no mitred join, so it is refused rather
    /// than capped: choosing a round or square end silently would decide
    /// something the caller never asked about.
    #[test]
    fn a_corner_that_doubles_back_is_refused() {
        let t = tol();
        let spike = PlanarCurve::polyline(vec![xy(0.0, 0.0), xy(2.0, 0.0), xy(0.5, 0.0)], false);
        assert_eq!(
            offset(&spike, 0.25, DVec3::Z, &t),
            Err(OffsetError::ReversedCorner { segment: 1 })
        );
        // The band is angular, so a sharp corner still mitres — the refusal is a
        // statement about direction, not about sharpness. This one turns through
        // 150 degrees, whose miter reaches 1 / (1 - cos 30) ~ 7.5 times the
        // offset distance and is still an exact join.
        let sharp = PlanarCurve::polyline(
            vec![
                xy(0.0, 0.0),
                xy(2.0, 0.0),
                xy(2.0 - 1.5 * 30f64.to_radians().cos(), 0.75),
            ],
            false,
        );
        let mitred = offset(&sharp, 0.01, DVec3::Z, &t).expect("150 degrees is not a reversal");
        let spike = corners(&mitred)[1];
        assert!(
            (spike - xy(2.0, 0.0)).length() > 0.03,
            "{spike} should be well outside the corner it mitres"
        );
    }

    // -- degenerate requests -----------------------------------------------

    /// Zero is refused, and so is every distance small enough that the result
    /// would be the same curve to the topology. The band is `join`, and it is
    /// asserted from both sides.
    #[test]
    fn a_distance_that_moves_nothing_is_refused() {
        let t = tol();
        let ring = rectangle();
        for distance in [0.0, -0.0, t.join() * 0.5, -t.join() * 0.5, t.join()] {
            assert_eq!(
                offset(&ring, distance, DVec3::Z, &t),
                Err(OffsetError::DistanceTooSmall { distance }),
                "{distance}"
            );
        }
        assert!(offset(&ring, t.join() * 2.0, DVec3::Z, &t).is_ok());
        assert!(offset(&ring, -t.join() * 2.0, DVec3::Z, &t).is_ok());
    }

    #[test]
    fn a_non_finite_distance_is_refused() {
        let t = tol();
        for distance in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(
                matches!(
                    offset(&rectangle(), distance, DVec3::Z, &t),
                    Err(OffsetError::NonFiniteDistance { .. })
                ),
                "{distance}"
            );
        }
    }

    /// A normal with no usable direction is refused rather than normalised into
    /// a `NaN` frame — including the magnitudes outside the band `unit` accepts,
    /// which look perfectly finite per component.
    #[test]
    fn a_normal_with_no_direction_is_refused() {
        let t = tol();
        for normal in [
            DVec3::ZERO,
            DVec3::new(f64::NAN, 0.0, 1.0),
            DVec3::new(f64::INFINITY, 0.0, 0.0),
            DVec3::splat(1e200),
            DVec3::splat(1e-200),
        ] {
            assert_eq!(
                offset(&rectangle(), 0.5, normal, &t),
                Err(OffsetError::DegenerateNormal),
                "{normal}"
            );
        }
    }

    /// A curve that leaves the named plane is refused, and the band is `join` —
    /// the same one `extrude` measures `NonPlanarProfile` at, so a profile it
    /// would accept as planar is one this accepts too.
    #[test]
    fn a_curve_out_of_the_named_plane_is_refused() {
        let t = tol();
        let mut points = vec![xy(0.0, 0.0), xy(4.0, 0.0), xy(4.0, 3.0), xy(0.0, 3.0)];
        points[2].z = 0.5;
        match offset(
            &PlanarCurve::polyline(points.clone(), true),
            0.5,
            DVec3::Z,
            &t,
        ) {
            Err(OffsetError::NonPlanarCurve { corner, deviation }) => {
                assert_eq!(corner, 2);
                assert!((deviation - 0.5).abs() < EPS, "{deviation}");
            }
            other => panic!("expected a non-planar refusal, got {other:?}"),
        }
        // Inside the band it is accepted, and the result is exactly planar —
        // the projection is what makes that true rather than nearly true.
        points[2].z = t.join() * 0.5;
        let flattened = offset(&PlanarCurve::polyline(points, true), 0.5, DVec3::Z, &t)
            .expect("inside the band");
        for corner in corners(&flattened) {
            assert_eq!(corner.z, 0.0, "the result is exactly planar");
        }
        // A perfectly good curve with the wrong normal lands here too, which is
        // the diagnosis a caller most often actually needs.
        assert!(matches!(
            offset(&rectangle(), 0.5, DVec3::X, &t),
            Err(OffsetError::NonPlanarCurve { .. })
        ));
    }

    #[test]
    fn a_curve_with_too_few_corners_is_refused() {
        let t = tol();
        for count in 0..3 {
            let points: Vec<DVec3> = (0..count).map(|i| xy(f64::from(i), 0.0)).collect();
            let closed = PlanarCurve::polyline(points.clone(), true);
            assert_eq!(
                offset(&closed, 0.5, DVec3::Z, &t),
                Err(OffsetError::TooFewCorners {
                    corners: count as usize,
                    closed: true
                })
            );
            if count < 2 {
                let open = PlanarCurve::polyline(points, false);
                assert_eq!(
                    offset(&open, 0.5, DVec3::Z, &t),
                    Err(OffsetError::TooFewCorners {
                        corners: count as usize,
                        closed: false
                    })
                );
            }
        }
        // Two corners is a curve; three closed is a ring.
        assert!(offset(
            &PlanarCurve::polyline(vec![xy(0.0, 0.0), xy(2.0, 0.0)], false),
            0.5,
            DVec3::Z,
            &t
        )
        .is_ok());
        assert!(offset(
            &PlanarCurve::polyline(vec![xy(0.0, 0.0), xy(4.0, 0.0), xy(2.0, 3.0)], true),
            0.5,
            DVec3::Z,
            &t
        )
        .is_ok());
    }

    /// Every non-finite form, at every position — an infinity that reaches the
    /// frame arithmetic becomes a `NaN` corner with nothing left pointing at the
    /// input.
    #[test]
    fn a_non_finite_corner_is_refused_wherever_it_sits() {
        let t = tol();
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            for corner in 0..4 {
                let mut points = vec![xy(0.0, 0.0), xy(4.0, 0.0), xy(4.0, 3.0), xy(0.0, 3.0)];
                points[corner].y = bad;
                assert_eq!(
                    offset(&PlanarCurve::polyline(points, true), 0.5, DVec3::Z, &t),
                    Err(OffsetError::NonFiniteCorner { corner }),
                    "{bad} at corner {corner}"
                );
            }
        }
    }

    /// Consecutive corners within `join` are refused, the closing side of a ring
    /// included — the pair `windows(2)` cannot see, and the one a wrap-around
    /// written twice gets wrong.
    #[test]
    fn corners_that_are_one_point_are_refused_closing_side_included() {
        let t = tol();
        let close = t.join() * 0.5;
        let mut points = vec![xy(0.0, 0.0), xy(4.0, 0.0), xy(4.0, 3.0), xy(0.0, 3.0)];
        points[2] = points[1] + DVec3::Y * close;
        match offset(&PlanarCurve::polyline(points, true), 0.5, DVec3::Z, &t) {
            Err(OffsetError::CoincidentCorners { segment, distance }) => {
                assert_eq!(segment, 1);
                assert!(distance <= t.join(), "{distance}");
            }
            other => panic!("expected coincident corners, got {other:?}"),
        }
        // The closing side is segment 3 of a four-corner ring.
        let ring = PlanarCurve::polyline(
            vec![
                xy(0.0, 0.0),
                xy(4.0, 0.0),
                xy(4.0, 3.0),
                xy(0.0, 0.0) + DVec3::X * close,
            ],
            true,
        );
        assert!(matches!(
            offset(&ring, 0.5, DVec3::Z, &t),
            Err(OffsetError::CoincidentCorners { segment: 3, .. })
        ));
    }

    // -- the error type ----------------------------------------------------

    /// Every variant renders something a tool could put in front of a user, and
    /// every ordinal it carries appears in the text — an error naming no
    /// segment is an error the user cannot act on.
    #[test]
    fn every_refusal_renders_with_the_ordinals_it_carries() {
        let cases = [
            (
                OffsetError::TooFewCorners {
                    corners: 2,
                    closed: true,
                },
                vec!["2", "three"],
            ),
            (OffsetError::NonFiniteCorner { corner: 3 }, vec!["3"]),
            (
                OffsetError::NonFiniteDistance { distance: f64::NAN },
                vec!["NaN"],
            ),
            (OffsetError::DistanceTooSmall { distance: 0.0 }, vec!["0"]),
            (OffsetError::DegenerateNormal, vec!["normal"]),
            (
                OffsetError::NonPlanarCurve {
                    corner: 2,
                    deviation: 0.5,
                },
                vec!["2", "0.5"],
            ),
            (
                OffsetError::CoincidentCorners {
                    segment: 1,
                    distance: 0.0,
                },
                vec!["1"],
            ),
            (OffsetError::ReversedCorner { segment: 4 }, vec!["4"]),
            (OffsetError::UnboundedCorner { segment: 5 }, vec!["5"]),
            (
                OffsetError::OffsetCollapsed {
                    segment: 6,
                    length: -1.0,
                },
                vec!["6", "-1"],
            ),
            (
                OffsetError::SelfIntersecting {
                    first: 0,
                    second: 3,
                },
                vec!["0", "3"],
            ),
            (
                OffsetError::IndeterminateOffset {
                    first: 1,
                    second: 7,
                    distance: 1e-6,
                },
                vec!["1", "7"],
            ),
        ];
        for (error, fragments) in cases {
            let rendered = error.to_string();
            assert!(!rendered.is_empty(), "{error:?}");
            for fragment in fragments {
                assert!(
                    rendered.contains(fragment),
                    "{rendered:?} does not mention {fragment:?}"
                );
            }
        }
    }
}
