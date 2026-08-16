//! Curves as **document objects**: what a drawing tool produces, held in the
//! [`Document`](super::Document) and therefore in the undo ring. Task `3.5`,
//! which lifts the limitation D48 stated when it put them in a session store.
//!
//! # Why a curve is a document object and not an `Element`
//!
//! `3.5` owned this question. The two candidates were an
//! [`Element`](super::Element) whose geometry is a curve instead of a
//! [`SolidId`](crate::kernel::topo::SolidId), and a second arena on the
//! document beside the elements. **It is the second**, and the reason is what
//! an `Element` means here rather than what it costs:
//!
//! - An `Element` is the **semantic** half of a building object — an
//!   [`ElementClass`](super::ElementClass), a [`Level`](super::Level), a
//!   [`Provenance`](super::Provenance), a [`Placement`](super::Placement),
//!   [`PropertySet`](super::PropertySet)s, and a place in the relation store.
//!   A construction line has none of those and answers to none of them: it is
//!   not on a storey, it is not voided by an opening, and it is not in a
//!   schedule. IFC agrees — free-standing geometry is an
//!   `IfcGeometricCurveSet` or an annotation, not an `IfcElement`.
//! - Making one an `Element` would put curves in
//!   [`Document::element_count`](super::Document::element_count),
//!   [`Document::elements_on_level`](super::Document::elements_on_level) and
//!   every cardinality walk [`Document::validate`](super::Document::validate)
//!   runs. Each of those would then need "unless it is a curve", which is the
//!   shape of a type that has been asked to be two things.
//!
//! So a curve is its own arena with its own id space, exactly as levels are.
//! **The bridge between the two is `ExtrudeCrv`**: a curve is drawing input,
//! and running it through the kernel is what produces the `Element` a building
//! is made of. That is Rhino's model too — a curve and a brep are both document
//! objects, and only one of them is a wall.
//!
//! **D12 — the extension is the rest of Rhino's object table.** Points, meshes,
//! text and dimensions are free-standing document geometry with no semantics
//! either, and each becomes a sibling arena (or a variant here) rather than a
//! change to `Element`.
//!
//! # What promoting them buys, and what it costs
//!
//! A [`DrawnCurve`] is in [`Snapshot::document`](crate::command::history::Snapshot),
//! so:
//!
//! - **A drawn curve is undoable.** A tool that writes one reports
//!   [`Effect::Model`](crate::command::tools::Effect::Model) and the runner
//!   takes exactly one record — with no change to the runner, which is the
//!   property `3.2` built for and D48 predicted.
//! - **It survives for as long as the document does**, so it is a thing to
//!   select, draw and save rather than a fact about the current session.
//!
//! It is also **saved**: the `DOC ` chunk carries the curve arena beside the
//! element and level arenas, in raw-parts form, so a drawn curve survives a
//! save and its handle still resolves afterwards (`F1b`; `3.5` shipped without
//! that, and until `F1b` a save/load cycle dropped every drawn curve
//! silently). Each curve goes back in through the two constructors below rather
//! than being assembled, so a file cannot be the way an unchecked curve enters
//! the document.
//!
//! # D12 — exact arcs, which is why [`DrawnCurve`] is an enum
//!
//! Everything drawable today is a chain of straight segments, because
//! [`extrude`](crate::kernel::ops::extrude::extrude) refuses a curved profile
//! edge outright and sweeping an arc needs a cylindrical
//! [`Surface`](crate::kernel::topo::Surface), which D17 records as unbuilt —
//! `3.6`'s `Circle` chords itself for that reason. A *document* curve outlives
//! that limit, though: it is saved, drawn and selected long before it is swept,
//! and a circle stored as 64 corners is a lie about what the user drew.
//!
//! So the type is an enum with **one variant**, the shape
//! [`Surface`](crate::kernel::topo::Surface) itself has, and
//! [`Curve::Arc`](crate::kernel::topo::Curve::Arc) is the variant it is holding
//! room for. The enum is the point: a reader has to name the variant it
//! handles, so the day an arc is minted every consumer that cannot chord one is
//! a **compile error** rather than a renderer quietly drawing a polygon. That
//! is worth the one `match` it costs today — `ExtrudeCrv` is the only reader
//! outside tests.
//!
//! **The file format spends a tag on it now** (`F1b`). Every stored curve
//! carries a kind tag, `0` is this variant's and `1` is the arc's: reserved,
//! refused on load, and unwritable because no arm mints it. That is the one
//! place the choice stops being reversible — a bare point list per curve could
//! not later say "this one is an arc" without a schema bump — and it is the
//! same trade `crate/src/persist/topo.rs` already makes for
//! [`Curve::Arc`](crate::kernel::topo::Curve::Arc): accepting a form later is
//! backwards-compatible, withdrawing one is not.
//!
//! # The arc guard, audited (TOOL-313, 2026-08-16) — who breaks the build, who refuses at runtime
//!
//! An arc enters the codebase through exactly **two doors**, and the doors are
//! guarded differently **by design**: a [`DrawnCurve`] is a closed enum, so
//! its readers hold a *compile* guard, while a kernel
//! [`Profile`](crate::kernel::ops::extrude::Profile) is an open struct of
//! [`Curve`](crate::kernel::topo::Curve) rings assembled by value, so the one
//! entry point there holds a *runtime* guard instead. This is the one place
//! the asymmetry is stated; it is a checklist, not a unification — each call
//! site's guard kind is that site's own design, and this audit changes none
//! of them.
//!
//! **Compile guard — the irrefutable destructure.** `let DrawnCurve::Polyline(..)`
//! with no fallback arm stops compiling the day the variant lands. Every live
//! consumer holds it:
//!
//! | Consumer | Site | What it would owe an arc |
//! | --- | --- | --- |
//! | `Trim`/`Extend` engine | `command/tools/trim.rs:343` (boundary 361, walk 369) | segment intersection over a curved boundary |
//! | `ExtrudeCrv` | `command/tools/extrude_crv.rs:198` | chord it, or refuse it — never sweep corners |
//! | `Offset` | `command/tools/offset.rs:154` | a curved offset curve (the kernel takes a `PlanarCurve`, so the guard rides `DrawnCurve`'s) |
//! | `Wall` axis | `command/tools/wall.rs:472` | a curved wall body — a wall is a swept profile |
//! | Regen `profile_of` | `model/regen.rs:250` | as `ExtrudeCrv`: chord, or refuse |
//! | `Drape` | `command/tools/drape.rs:152` | draping a curve reads its corners only |
//! | Plan export | `persist/export/plan.rs:756` | a `PlanShape` has no arc form — chord on export |
//! | `DOC ` save | `persist/doc.rs:1084` | the reserved tag `1`, in the section above |
//! | Scene draw | `geometry/draw.rs:1971` | chording the arc is the variant author's |
//! | Snap candidates | `snap.rs:1538` | an arc offers no `End`/`Mid`/`Center` as corners |
//!
//! (The remaining destructures are all in `#[cfg(test)]` code, which breaks
//! the build alongside them; `Document::add_curve`/`curve` and
//! [`DrawnCurve::transform`] handle the enum opaquely and need no guard.)
//!
//! **Runtime guard — the named refusal.** The `Profile` value channel cannot
//! hold a compile guard: `Profile::new` takes `Vec<Curve>` and the kernel's
//! [`Curve`](crate::kernel::topo::Curve) already has its `Arc` variant, so an
//! arc enters by value with no type error anywhere downstream. The guard is
//! [`ExtrudeError::CurvedProfileEdge`](crate::kernel::ops::extrude::ExtrudeError),
//! refused per edge in `ring_corners` (`kernel/ops/extrude.rs:807`) — a match
//! deliberately written without a catch-all so a *new* `Curve` variant is a
//! compile error there, while today's `Arc` is the typed `Err`. Its
//! load-bearing consequence is documented where it lives: containment is
//! decided from corners, which bound a ring only while every edge is
//! straight, so lifting the refusal is a behaviour change no compiler signs —
//! the day `Curve::Arc` becomes sweepable, `kernel/ops/extrude.rs:1004`
//! ("What it does not catch") owns that reasoning, and
//! `an_arc_reaches_the_curved_edge_guard_before_containment` ties the two
//! together.
//!
//! **The day `DrawnCurve::Arc` is minted:** the ten compile-guarded rows
//! above stop the build — that is the tripwire — and the runtime-guarded
//! `Profile` channel is this checklist's one written reminder that removing
//! `CurvedProfileEdge` is a semantic act, not a refactor. The audit found no
//! consumer holding neither guard.

use crate::kernel::tol::Tolerance;
use glam::{DAffine3, DVec3};
use std::fmt;

/// Why a curve was refused.
///
/// A `Result` rather than an `Option`, matching
/// [`ExtrudeError`](crate::kernel::ops::extrude::ExtrudeError): these are
/// failures a tool has to explain to the user ("those two points are the same
/// point, 0.4 mm apart"), so each carries where it happened and, where there is
/// one, the measured distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CurveError {
    /// Fewer than two points, so there is no segment.
    TooFewPoints {
        /// How many were given.
        points: usize,
    },
    /// A point is not finite. Refused here rather than passed on: an infinity
    /// that reaches the kernel surfaces as a `NaN` volume several operations
    /// later, with nothing left pointing at the input that caused it.
    NonFinitePoint {
        /// Index of the offending point.
        at: usize,
    },
    /// Two consecutive points are one point, so the segment between them has no
    /// direction.
    CoincidentPoints {
        /// Index of the first of the pair.
        at: usize,
        /// Their separation, in metres.
        distance: f64,
    },
    /// Fewer than three corners were offered as a **closed** ring. Two corners
    /// closed is one segment drawn twice, not a ring — distinct from
    /// [`CurveError::TooFewPoints`], which is the open curve's minimum.
    RingTooShort {
        /// How many were given.
        points: usize,
    },
    /// A closed ring was given its first corner again as its last, so the
    /// closing segment has no direction.
    ///
    /// Refused rather than quietly dropped, per D12: accepting the repeated
    /// corner later is backwards-compatible, withdrawing that acceptance is not.
    /// A closing corner is what [`Polyline::is_closed`] carries, so repeating it
    /// is asking for a segment from a point to itself.
    RingEndsWhereItStarts {
        /// Separation of the first and last corner, in metres.
        distance: f64,
    },
}

impl fmt::Display for CurveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooFewPoints { points } => {
                write!(f, "a curve needs two points, got {points}")
            }
            Self::NonFinitePoint { at } => write!(f, "point {at} is not a finite coordinate"),
            Self::CoincidentPoints { at, distance } => write!(
                f,
                "points {at} and {next} are the same point, {distance} m apart",
                next = at + 1
            ),
            Self::RingTooShort { points } => {
                write!(f, "a closed curve needs three corners, got {points}")
            }
            Self::RingEndsWhereItStarts { distance } => write!(
                f,
                "a closed curve is closed for you: its last corner is its first, \
                 {distance} m away"
            ),
        }
    }
}

impl std::error::Error for CurveError {}

/// A chain of straight segments through the given corners, in the order they
/// were picked, open or closed.
///
/// **Closed is a flag, never a repeated corner** (`3.6`). The corners of a
/// closed ring are stored exactly once and the closing segment runs from the
/// last back to the first, which is the representation
/// [`Profile::polygon`](crate::kernel::ops::extrude::Profile::polygon) already
/// takes — a curve that stored its first corner twice would extrude to
/// `CoincidentCorners` rather than to the shape that was drawn.
///
/// **Every value of this type has been checked**, which is what lets
/// [`Document::add_curve`](super::Document::add_curve) take one without asking
/// again: the fields are private and the only way in is
/// [`DrawnCurve::polyline`] or [`DrawnCurve::closed_polyline`]. The same
/// pattern as [`Tolerance`], and for the same reason — an invariant a
/// constructor establishes cannot be bypassed by a struct literal.
///
/// The one *mutator*, [`DrawnCurve::transform`], holds the same line by
/// re-establishing the checks rather than by trusting its caller, and it is
/// what lets an edit keep the curve's [`DrawnCurveId`](super::DrawnCurveId)
/// instead of spending it (`4.11`).
///
/// Closedness lives here rather than on [`DrawnCurve`] because it is a fact
/// about a *polyline*. A full circle is not "an arc with a flag set": its sweep
/// says so, and a shared field would let the two disagree.
#[derive(Clone, Debug, PartialEq)]
pub struct Polyline {
    points: Vec<DVec3>,
    closed: bool,
}

impl Polyline {
    /// The shared checks. One body so an open and a closed curve can never
    /// disagree about what a usable segment is.
    ///
    /// Private: [`DrawnCurve`]'s two constructors are the way in, so no caller
    /// has to name this type to build one — which also keeps `model::Polyline`
    /// from colliding with the `Polyline` *tool* at any call site.
    fn new(points: Vec<DVec3>, closed: bool, tol: &Tolerance) -> Result<Self, CurveError> {
        let minimum = if closed { 3 } else { 2 };
        if points.len() < minimum {
            let points = points.len();
            return Err(match closed {
                true => CurveError::RingTooShort { points },
                false => CurveError::TooFewPoints { points },
            });
        }
        for (at, point) in points.iter().enumerate() {
            if !point.is_finite() {
                return Err(CurveError::NonFinitePoint { at });
            }
        }
        for (at, pair) in points.windows(2).enumerate() {
            let (a, b) = (pair[0], pair[1]);
            if tol.points_join(a, b) {
                return Err(CurveError::CoincidentPoints {
                    at,
                    distance: (a - b).length(),
                });
            }
        }
        // The closing segment, checked like every other one: `windows(2)` cannot
        // see it, because it is the pair the wrap-around makes rather than a
        // pair in the list.
        if closed {
            let (first, last) = (points[0], points[points.len() - 1]);
            if tol.points_join(first, last) {
                return Err(CurveError::RingEndsWhereItStarts {
                    distance: (first - last).length(),
                });
            }
        }
        Ok(Self { points, closed })
    }

    /// Map every corner through `trans`, in place — the edit half of the
    /// constructor above, and the reason a moved curve keeps its handle.
    ///
    /// **It re-validates rather than trusting the caller** (`4.11`). A
    /// translation preserves every distance, so nothing it produces can break
    /// the rules [`Polyline::new`] enforces except a non-finite displacement;
    /// the verbs that come next can, and the one that arrives first is `Scale`
    /// — shrinking a curve until two corners fall inside
    /// [`Tolerance::points_join`] is a request the model has to refuse, not one
    /// it may store and let `extrude` discover later. Going back through
    /// `new` is what makes "every value of this type has been checked" a
    /// property of the type rather than of its callers.
    ///
    /// **A refusal changes nothing.** The image is built beside the corners it
    /// replaces and assigned only once it is a legal curve, so a caller that
    /// transforms several curves and is refused on the third has the first two
    /// to put back and no half-transformed third — `Move`'s snapshot rollback
    /// is the first half of that, and this is the second.
    ///
    /// Private: [`DrawnCurve::transform`] is the way in, so a reader that
    /// cannot handle the arc variant the module header reserves is a compile
    /// error rather than a silently unmoved arc.
    fn transform(&mut self, trans: DAffine3, tol: &Tolerance) -> Result<(), CurveError> {
        let points = self
            .points
            .iter()
            .map(|point| trans.transform_point3(*point))
            .collect();
        *self = Self::new(points, self.closed, tol)?;
        Ok(())
    }

    /// The corners, in pick order. World coordinates, f64.
    ///
    /// A closed curve's first corner appears **once**: the closing segment is
    /// [`Polyline::is_closed`], not a repeated point.
    pub fn points(&self) -> &[DVec3] {
        &self.points
    }

    /// Does the last corner join back to the first?
    pub const fn is_closed(&self) -> bool {
        self.closed
    }

    /// How many straight segments the curve has: one fewer than its corners when
    /// open, and one per corner when closed.
    pub fn segment_count(&self) -> usize {
        match self.closed {
            true => self.points.len(),
            false => self.points.len() - 1,
        }
    }

    /// Every straight segment as its two endpoints, in draw order: each
    /// consecutive corner pair, then — when [`Polyline::is_closed`] — the
    /// closing side from the last corner back to the first.
    ///
    /// **This is the one definition of what the curve covers** (`2.4`, folding
    /// `IDEA-164`). Until it existed, `draw_curves` in `wasm_api/draw.rs` was
    /// the only code that knew a closed ring draws its closing side, in a
    /// wasm-gated body no test runner compiles (D40) — an edit dropping that
    /// arm would have drawn three sides of every rectangle and a gap in every
    /// circle, silently, on a green board. The wrap-around is stated here
    /// once, host-tested, and yields exactly [`Polyline::segment_count`]
    /// items.
    /// The `index`-th segment as its two endpoints, in the same order
    /// [`Polyline::segments`] enumerates — the direct-access counterpart,
    /// for a walk that already knows which segments it wants (the snap
    /// broad phase's gathered list, `TOOL-236`) and must not pay the
    /// enumeration over the ones it does not. `None` at or past
    /// [`Polyline::segment_count`], rather than a panic: the caller is
    /// holding indices against a curve an edit may have replaced.
    pub fn segment(&self, index: usize) -> Option<(DVec3, DVec3)> {
        let open = self.points.len().saturating_sub(1);
        match index.cmp(&open) {
            std::cmp::Ordering::Less => Some((self.points[index], self.points[index + 1])),
            // A closed ring's last segment is the wrap-around pair
            // `segments` chains on; an open curve has no `open`-th segment.
            std::cmp::Ordering::Equal if self.closed => {
                Some((*self.points.last()?, self.points[0]))
            }
            _ => None,
        }
    }

    pub fn segments(&self) -> impl Iterator<Item = (DVec3, DVec3)> + '_ {
        // The closing side is the pair the wrap-around makes rather than a
        // pair in the list, so `windows(2)` cannot see it. A slice pattern
        // rather than indexing: a closed ring is refused below three corners,
        // so both ends are always there, and the pattern says so without a
        // panic path.
        let closing = match (self.closed, self.points.as_slice()) {
            (true, [first, .., last]) => Some((*last, *first)),
            _ => None,
        };
        self.points
            .windows(2)
            .map(|pair| (pair[0], pair[1]))
            .chain(closing)
    }

    /// The axis-aligned box around the curve — componentwise `(min, max)` over
    /// the corners, in model space, always finite and never empty because the
    /// constructors refuse a curve with no corners or a non-finite one.
    ///
    /// The corners are enough: a straight segment cannot leave the box of its
    /// two endpoints, so the closing side adds extent no corner has — the
    /// tests pin that by checking every [`Polyline::segments`] endpoint
    /// against this box, closed and open, so framing cannot drift from
    /// drawing. Zoom Extents is the consumer (`2.4`); the union over the whole
    /// arena is [`Document::curve_bounds`](super::Document::curve_bounds).
    pub fn bounds(&self) -> (DVec3, DVec3) {
        let mut min = self.points[0];
        let mut max = self.points[0];
        for &point in &self.points {
            min = min.min(point);
            max = max.max(point);
        }
        (min, max)
    }
}

/// A curve the user drew, as the document holds it.
///
/// One variant, and the module header says why it is an enum at all: an `Arc`
/// is the extension this is holding room for, and a reader that would draw one
/// as a polygon should be a compile error rather than a wrong picture.
#[derive(Clone, Debug, PartialEq)]
pub enum DrawnCurve {
    /// Straight segments through picked corners.
    Polyline(Polyline),
    // `Arc(Arc)` is reserved, not forgotten: it needs the cylindrical
    // `Surface` D17 records as unbuilt before anything can sweep one, and
    // nothing mints one today. See the module header.
}

impl DrawnCurve {
    /// An open polyline through `points`, refusing anything that has no shape.
    ///
    /// Three rules, and no more: at least one segment, every coordinate finite,
    /// and no segment collapsed to a point. Everything else a profile has to
    /// satisfy — that it closes, that it is planar, that it does not cross
    /// itself, that a hole is inside its boundary —
    /// [`extrude`](crate::kernel::ops::extrude::extrude) already checks at the
    /// segment level (`0.4g`), and a second copy of a geometric predicate is
    /// the defect `0.2b` was filed to remove. This checks what makes a *curve* a
    /// curve; the kernel checks what makes a profile a solid.
    ///
    /// The coincidence band is [`Tolerance::points_join`], not `same_point`:
    /// two corners that join are one vertex to the topology, which is the exact
    /// test `extrude` applies before it refuses `CoincidentCorners`
    /// (`kernel/ops/extrude.rs`). Using the finer `linear` band here would
    /// accept a curve the kernel then rejects, moving the diagnostic from the
    /// pick that caused it to an extrusion three commands later.
    ///
    /// ```
    /// use aurora::kernel::tol::Tolerance;
    /// use aurora::model::DrawnCurve;
    /// use glam::DVec3;
    ///
    /// let tol = Tolerance::default();
    /// let DrawnCurve::Polyline(line) =
    ///     DrawnCurve::polyline(vec![DVec3::ZERO, DVec3::X * 5.0], &tol).expect("two points");
    /// assert_eq!(line.points().len(), 2);
    /// assert!(DrawnCurve::polyline(vec![DVec3::ZERO, DVec3::ZERO], &tol).is_err());
    /// ```
    pub fn polyline(points: Vec<DVec3>, tol: &Tolerance) -> Result<Self, CurveError> {
        Polyline::new(points, false, tol).map(Self::Polyline)
    }

    /// A closed ring through `points`, with the closing segment running from the
    /// last corner back to the first.
    ///
    /// The same three rules as [`DrawnCurve::polyline`] and two more that only a
    /// ring can break: three corners at least, since two closed is one segment
    /// drawn twice; and a last corner that is not the first again, since the
    /// closing segment is implied and repeating the corner asks for one of zero
    /// length. Both are measured at [`Tolerance::points_join`], the same band as
    /// the open case, for the same reason — it is the band `extrude` refuses
    /// `CoincidentCorners` at.
    ///
    /// ```
    /// use aurora::kernel::tol::Tolerance;
    /// use aurora::model::DrawnCurve;
    /// use glam::DVec3;
    ///
    /// let tol = Tolerance::default();
    /// let corners = vec![DVec3::ZERO, DVec3::X, DVec3::new(1.0, 1.0, 0.0), DVec3::Y];
    /// let DrawnCurve::Polyline(square) =
    ///     DrawnCurve::closed_polyline(corners.clone(), &tol).expect("a ring");
    /// assert!(square.is_closed());
    /// assert_eq!(square.points().len(), 4, "the corners, each stored once");
    /// assert_eq!(square.segment_count(), 4, "and four sides, not three");
    ///
    /// // The first corner is not repeated: the ring closes itself.
    /// let mut repeated = corners;
    /// repeated.push(DVec3::ZERO);
    /// assert!(DrawnCurve::closed_polyline(repeated, &tol).is_err());
    /// ```
    pub fn closed_polyline(points: Vec<DVec3>, tol: &Tolerance) -> Result<Self, CurveError> {
        Polyline::new(points, true, tol).map(Self::Polyline)
    }

    /// Map the curve through `trans`, in place, keeping its identity.
    ///
    /// **The mutation the model owes a `Move`** (`4.11`). A
    /// [`DrawnCurveId`](super::DrawnCurveId) is generational and invariant 7
    /// makes it *the* identity of the curve, so the one operation that must not
    /// change it is the one that only changes where the curve is: without this,
    /// a move is add-then-remove and every handle anyone kept — a selection
    /// today, a dimension or a `Loft` between two named curves tomorrow —
    /// resolves to `None` afterwards, silently.
    ///
    /// A general [`DAffine3`] rather than a translation, because the verbs that
    /// share `Move`'s acquisition are `Rotate`, `Scale` and `Mirror` (**D12**)
    /// and each of them is this same edit with a different matrix. Whatever the
    /// matrix, the image is re-validated and a curve that would break the
    /// constructors' rules is **refused with the curve left as it was** —
    /// `Polyline`'s own mutator is where that is done, because that is where
    /// the rules are.
    ///
    /// # Errors
    ///
    /// Whatever the constructor for this curve's shape refuses: a non-finite
    /// image ([`CurveError::NonFinitePoint`]), a segment collapsed inside
    /// [`Tolerance::points_join`] ([`CurveError::CoincidentPoints`]), or a ring
    /// whose closing segment collapsed
    /// ([`CurveError::RingEndsWhereItStarts`]). The corner *count* cannot
    /// change, so the two length refusals are unreachable from here.
    ///
    /// ```
    /// use aurora::kernel::tol::Tolerance;
    /// use aurora::model::DrawnCurve;
    /// use glam::{DAffine3, DVec3};
    ///
    /// let tol = Tolerance::default();
    /// let mut curve =
    ///     DrawnCurve::polyline(vec![DVec3::ZERO, DVec3::X * 5.0], &tol).expect("two points");
    /// curve
    ///     .transform(DAffine3::from_translation(DVec3::Y * 2.0), &tol)
    ///     .expect("a translation moves any curve");
    ///
    /// // Scaling to a point collapses the segment, so it is refused — and the
    /// // curve is still the one the translation produced.
    /// assert!(curve.transform(DAffine3::from_scale(DVec3::ZERO), &tol).is_err());
    /// let DrawnCurve::Polyline(line) = &curve;
    /// assert_eq!(line.points(), [DVec3::Y * 2.0, DVec3::new(5.0, 2.0, 0.0)]);
    /// ```
    pub fn transform(&mut self, trans: DAffine3, tol: &Tolerance) -> Result<(), CurveError> {
        match self {
            Self::Polyline(polyline) => polyline.transform(trans, tol),
        }
    }

    /// The axis-aligned box around the curve, in model space.
    ///
    /// A `match` for the module header's reason: the day
    /// [`Curve::Arc`](crate::kernel::topo::Curve::Arc)'s variant lands here, a
    /// box measured from an arc's defining points would under-report its bulge
    /// and Zoom Extents would crop it — that must be a compile error for
    /// whoever adds the variant, not a camera that quietly frames too tight.
    pub fn bounds(&self) -> (DVec3, DVec3) {
        match self {
            Self::Polyline(polyline) => polyline.bounds(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DQuat;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    /// The model bound D8 works to: coincidence has to be *measured* there, not
    /// assumed away by a comparison that has run out of significant digits.
    const MODEL_BOUND: f64 = 1.0e4;

    /// The polyline inside a curve that is one. Every assertion below is about
    /// a polyline, and the `match` is the price of the enum the module header
    /// argues for.
    fn polyline(curve: DrawnCurve) -> Polyline {
        let DrawnCurve::Polyline(polyline) = curve;
        polyline
    }

    #[test]
    fn a_curve_needs_at_least_one_segment() {
        let t = tol();
        assert_eq!(
            DrawnCurve::polyline(Vec::new(), &t),
            Err(CurveError::TooFewPoints { points: 0 })
        );
        assert_eq!(
            DrawnCurve::polyline(vec![DVec3::ZERO], &t),
            Err(CurveError::TooFewPoints { points: 1 })
        );
    }

    #[test]
    fn a_two_point_curve_has_one_segment() {
        let curve = polyline(
            DrawnCurve::polyline(vec![DVec3::ZERO, DVec3::X * 5.0], &tol()).expect("finite"),
        );
        assert_eq!(curve.segment_count(), 1);
        assert_eq!(curve.points(), [DVec3::ZERO, DVec3::X * 5.0]);
    }

    /// Every non-finite form, at every position, in both components — an
    /// infinity that reaches the kernel becomes a `NaN` volume with nothing
    /// left pointing at the input.
    #[test]
    fn a_non_finite_coordinate_is_refused_wherever_it_sits() {
        let t = tol();
        for bad in [f64::INFINITY, f64::NEG_INFINITY, f64::NAN] {
            for at in 0..3 {
                let mut points = vec![DVec3::ZERO, DVec3::X, DVec3::Y];
                points[at].y = bad;
                assert_eq!(
                    DrawnCurve::polyline(points, &t),
                    Err(CurveError::NonFinitePoint { at }),
                    "{bad} at point {at}"
                );
            }
        }
    }

    #[test]
    fn a_collapsed_segment_is_refused_and_says_which() {
        let t = tol();
        let points = vec![DVec3::ZERO, DVec3::X, DVec3::X, DVec3::Y];
        match DrawnCurve::polyline(points, &t) {
            Err(CurveError::CoincidentPoints { at, distance }) => {
                assert_eq!(at, 1);
                assert_eq!(distance, 0.0);
            }
            other => panic!("expected coincident points, got {other:?}"),
        }
    }

    /// The band is `join`, the same one `extrude` refuses `CoincidentCorners`
    /// at — so a curve this accepts is one the kernel will not reject for being
    /// degenerate, and one it refuses is refused at the pick that caused it.
    #[test]
    fn the_coincidence_band_is_the_topological_one() {
        let t = tol();
        let inside = t.join() * 0.5;
        let outside = t.join() * 2.0;
        assert!(DrawnCurve::polyline(vec![DVec3::ZERO, DVec3::X * inside], &t).is_err());
        assert!(DrawnCurve::polyline(vec![DVec3::ZERO, DVec3::X * outside], &t).is_ok());
    }

    /// Same rule at the far edge of the model, where an ulp is ~2e-12 m: a
    /// separation of half the band is still refused and one of twice it is
    /// still accepted, so nothing here depends on the coordinates being small.
    #[test]
    fn coincidence_is_measured_at_the_model_bound() {
        let t = tol();
        let far = DVec3::splat(MODEL_BOUND);
        assert!(DrawnCurve::polyline(vec![far, far + DVec3::X * t.join() * 0.5], &t).is_err());
        assert!(DrawnCurve::polyline(vec![far, far + DVec3::X * t.join() * 2.0], &t).is_ok());
    }

    /// A ring needs three corners: two closed is one segment drawn twice, and
    /// the refusal says so in its own words rather than borrowing the open
    /// curve's minimum.
    #[test]
    fn a_ring_needs_three_corners() {
        let t = tol();
        for corners in 0..3 {
            let points: Vec<DVec3> = (0..corners).map(|i| DVec3::X * f64::from(i)).collect();
            assert_eq!(
                DrawnCurve::closed_polyline(points, &t),
                Err(CurveError::RingTooShort {
                    points: corners as usize
                })
            );
        }
        let triangle = vec![DVec3::ZERO, DVec3::X, DVec3::Y];
        assert!(DrawnCurve::closed_polyline(triangle, &t).is_ok());
    }

    /// The closing segment is checked like every other one, at the same band —
    /// `windows(2)` cannot see it, because it is the pair the wrap-around makes.
    #[test]
    fn the_closing_segment_is_measured_too() {
        let t = tol();
        let ring = |last: DVec3| vec![DVec3::ZERO, DVec3::X, DVec3::Y, last];
        match DrawnCurve::closed_polyline(ring(DVec3::X * t.join() * 0.5), &t) {
            Err(CurveError::RingEndsWhereItStarts { distance }) => {
                assert!(distance <= t.join(), "{distance}");
            }
            other => panic!("expected a collapsed closing segment, got {other:?}"),
        }
        assert!(DrawnCurve::closed_polyline(ring(DVec3::X * t.join() * 2.0), &t).is_ok());
    }

    /// `2.4` / `IDEA-164`: the closing side is a segment like every other, and
    /// this walk — not a renderer loop nobody compiles — is where that is
    /// stated. The open chain yields its consecutive pairs in pick order;
    /// closing the same corners appends exactly `(last, first)`.
    #[test]
    fn segments_walk_the_corners_in_order_and_close_the_ring() {
        let t = tol();
        let corners = vec![DVec3::ZERO, DVec3::X, DVec3::new(1.0, 1.0, 0.0), DVec3::Y];
        let open = polyline(DrawnCurve::polyline(corners.clone(), &t).expect("a curve"));
        let closed = polyline(DrawnCurve::closed_polyline(corners.clone(), &t).expect("a ring"));

        let open_segments: Vec<_> = open.segments().collect();
        assert_eq!(
            open_segments,
            vec![
                (corners[0], corners[1]),
                (corners[1], corners[2]),
                (corners[2], corners[3]),
            ]
        );

        let closed_segments: Vec<_> = closed.segments().collect();
        assert_eq!(
            closed_segments[..3],
            open_segments[..],
            "closing changes no segment that was already there"
        );
        assert_eq!(
            closed_segments[3],
            (corners[3], corners[0]),
            "the closing side runs from the last corner back to the first"
        );
    }

    /// [`Polyline::segment_count`] states the arithmetic and
    /// [`Polyline::segments`] is the walk; asserting they agree — at the
    /// minimum size of each shape too — is what keeps them one definition.
    #[test]
    fn segments_yield_exactly_segment_count_items() {
        let t = tol();
        let corners = vec![DVec3::ZERO, DVec3::X, DVec3::Y];
        let two = polyline(DrawnCurve::polyline(vec![DVec3::ZERO, DVec3::X], &t).expect("a curve"));
        let open = polyline(DrawnCurve::polyline(corners.clone(), &t).expect("a curve"));
        let closed = polyline(DrawnCurve::closed_polyline(corners, &t).expect("a ring"));

        for curve in [&two, &open, &closed] {
            assert_eq!(curve.segments().count(), curve.segment_count());
        }
    }

    /// The box is the corners' componentwise extremes — not the first and last
    /// corner, and not sensitive to closing, because a straight segment cannot
    /// leave the box of its own endpoints.
    #[test]
    fn bounds_are_the_componentwise_extremes_of_the_corners() {
        let t = tol();
        let corners = vec![
            DVec3::new(-3.0, 2.0, 5.0),
            DVec3::new(4.0, -1.0, 0.5),
            DVec3::new(0.0, 7.0, -2.0),
        ];
        let open = polyline(DrawnCurve::polyline(corners.clone(), &t).expect("a curve"));
        let closed = DrawnCurve::closed_polyline(corners, &t).expect("a ring");

        let (min, max) = open.bounds();
        assert_eq!(min, DVec3::new(-3.0, -1.0, -2.0));
        assert_eq!(max, DVec3::new(4.0, 7.0, 5.0));
        assert_eq!(
            closed.bounds(),
            (min, max),
            "closing adds a segment, not extent — and `DrawnCurve` delegates"
        );
    }

    /// Framing agrees with drawing by construction: every endpoint `segments`
    /// yields is inside `bounds`, closed or open, at the model bound as at the
    /// origin — the invariant Zoom Extents actually needs (`2.4`).
    #[test]
    fn every_segment_endpoint_is_inside_bounds() {
        let t = tol();
        let far = DVec3::splat(MODEL_BOUND);
        let curves = [
            DrawnCurve::polyline(vec![far, far + DVec3::X, far - DVec3::Y * 2.0], &t),
            DrawnCurve::closed_polyline(vec![far, far + DVec3::X, far + DVec3::Y], &t),
        ];
        for curve in curves {
            let line = polyline(curve.expect("finite, distinct corners"));
            let (min, max) = line.bounds();
            for (start, end) in line.segments() {
                for point in [start, end] {
                    assert!(
                        point.cmpge(min).all() && point.cmple(max).all(),
                        "{point} outside {min}..{max}"
                    );
                }
            }
        }
    }

    /// `4.11`: a rigid motion changes where the curve is and nothing about
    /// what it is — the same corners in the same order, each at its own image,
    /// every segment the same length, and a ring still a ring. That is the
    /// invariant a `Move` has to hold, and asserting it on the *mutator* is
    /// what lets the move keep the curve's handle instead of rebuilding it.
    #[test]
    fn a_rigid_transform_moves_every_corner_and_keeps_every_length() {
        let t = tol();
        let corners = vec![DVec3::ZERO, DVec3::X * 4.0, DVec3::new(4.0, 3.0, 0.0)];
        let trans = DAffine3::from_rotation_translation(
            DQuat::from_rotation_z(0.7),
            DVec3::new(-1.0, 2.0, 0.5),
        );
        for closed in [false, true] {
            let source = match closed {
                true => DrawnCurve::closed_polyline(corners.clone(), &t),
                false => DrawnCurve::polyline(corners.clone(), &t),
            }
            .expect("a curve");
            let mut moved = source.clone();
            moved.transform(trans, &t).expect("a rigid motion");

            let (before, after) = (polyline(source), polyline(moved));
            assert_eq!(after.is_closed(), closed, "closed: {closed}");
            assert_eq!(after.points().len(), before.points().len());
            for (was, now) in before.points().iter().zip(after.points()) {
                assert!((*now - trans.transform_point3(*was)).length() < 1.0e-12);
            }
            for ((from, to), (was_from, was_to)) in after.segments().zip(before.segments()) {
                let length = (to - from).length();
                assert!(
                    (length - (was_to - was_from).length()).abs() < 1.0e-12,
                    "closed: {closed}, {length}"
                );
            }
        }
    }

    /// The mutator is a constructor, not a setter (`4.11`): an image that
    /// breaks the rules is refused **and the curve is left exactly as it was**,
    /// which is what lets a caller transforming several curves put back only
    /// the ones it had already written.
    ///
    /// Both refusals are reachable from a real verb — the shrink is `Scale`
    /// past the point where two corners become one vertex, and the non-finite
    /// image is a displacement that overflowed — so neither is a hypothetical
    /// the caller could `expect` away.
    #[test]
    fn a_transform_the_constructors_would_refuse_is_refused_and_writes_nothing() {
        let t = tol();
        let corners = vec![DVec3::ZERO, DVec3::X, DVec3::new(1.0, 1.0, 0.0)];
        let mut curve = DrawnCurve::closed_polyline(corners, &t).expect("a ring");
        let before = curve.clone();

        let shrink = DAffine3::from_scale(DVec3::splat(t.join() * 0.1));
        assert!(
            matches!(
                curve.transform(shrink, &t),
                Err(CurveError::CoincidentPoints { at: 0, .. })
            ),
            "a curve scaled below the join band is one vertex, not a curve"
        );
        assert_eq!(curve, before, "and the source ring is untouched");

        for bad in [f64::INFINITY, f64::NAN] {
            assert_eq!(
                curve.transform(DAffine3::from_translation(DVec3::X * bad), &t),
                Err(CurveError::NonFinitePoint { at: 0 }),
                "{bad}"
            );
            assert_eq!(curve, before, "{bad}");
        }
    }

    /// A closed ring has one segment per corner and an open curve one fewer, so
    /// the four corners of a rectangle are four sides rather than three.
    #[test]
    fn a_ring_has_one_segment_per_corner() {
        let t = tol();
        let corners = vec![DVec3::ZERO, DVec3::X, DVec3::new(1.0, 1.0, 0.0), DVec3::Y];
        let open = polyline(DrawnCurve::polyline(corners.clone(), &t).expect("a curve"));
        let closed = polyline(DrawnCurve::closed_polyline(corners, &t).expect("a ring"));

        assert!(!open.is_closed());
        assert_eq!(open.segment_count(), 3);
        assert!(closed.is_closed());
        assert_eq!(closed.segment_count(), 4);
        assert_eq!(
            open.points(),
            closed.points(),
            "the same corners: closing adds a segment, not a point"
        );
        assert_ne!(open, closed, "and the two are not the same curve");
    }
}
