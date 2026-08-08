//! Where a drawn curve lives: a **session-scoped** store of polylines, written
//! by the drawing tools and read by the ones that consume a profile. Task `3.2`
//! (**D48**).
//!
//! # Why this is not in the `Document`
//!
//! `model/` has no curve representation — an [`Element`](crate::model::Element)
//! carries a [`SolidId`](crate::kernel::topo::SolidId), and nothing in the
//! semantic model describes a wire. D48 answers the question that gap poses: a
//! drawn curve is **drawing context**, not a document object, so it lives here,
//! beside the tools, for as long as the session does. `ExtrudeCrv` (`3.3`) is
//! its consumer; a `Wall` is what reaches the document.
//!
//! Two consequences, both deliberate and both stated so nobody has to discover
//! them:
//!
//! - **A drawn curve is not undoable.** The undo ring holds
//!   [`Snapshot`](crate::command::history::Snapshot)s — document plus topology
//!   — and this store is in neither, so a tool that only writes here reports
//!   [`Effect::Context`](super::Effect) and the runner takes no record. That is
//!   the same line D38 already drew around `Session`'s `cplane` and
//!   `last_point`: Rhino does not undo the drawing *context*. It is a real
//!   limitation rather than a subtlety, and promoting curves to document
//!   objects is what lifts it.
//! - **A drawn curve does not survive the session**, is not selectable, and is
//!   not drawn. Nothing renders one today: the scene draws solids, and the
//!   rubber band is `3.4`'s overlay work.
//!
//! # D12 — the two extensions this leaves room for
//!
//! **Document-resident curves (Rhino's semantics)** are reachable by promoting
//! these entries: an `Element` that carries a curve instead of a solid, held in
//! `Snapshot::document`, at which point the tool reports `Effect::Model` and
//! undo starts working with no change to the runner. That is `model/` surgery,
//! which `3.2` does not own.
//!
//! **Exact arcs.** An entry is a list of *points*, so a `Circle` or `Arc` tool
//! would have to chord itself to store one — and that is the right shape today
//! rather than a shortcut, because the kernel cannot consume the alternative:
//! [`extrude`](crate::kernel::ops::extrude::extrude) refuses a curved profile
//! edge outright (`ExtrudeError::CurvedProfileEdge`, "reserved, not
//! unsupported"), since sweeping an arc needs a cylindrical `Surface` and
//! `Surface` has exactly one variant, `Plane` (D17). When that variant lands,
//! an entry gains a segment representation beside `points`; every buildable
//! profile between now and then is a polygon, which is exactly what
//! [`Profile::polygon`](crate::kernel::ops::extrude::Profile::polygon) takes.

use crate::kernel::tol::Tolerance;
use crate::kernel::topo::id::EntityId;
use crate::model::Arena;
use glam::DVec3;
use std::fmt;

/// Handle to a [`DrawnCurve`] in a [`CurveStore`].
///
/// A newtype over [`EntityId`] for the reason `kernel/topo/handle.rs` gives and
/// `0.6` gave before it: this is the **ninth** id space in the crate, every one
/// of them a `(u32, u32)` pair, and only the type system keeps a curve handle
/// out of a slot that holds an element. Generational, per `AGENTS.md`
/// invariant 7 — never a bare index into the store.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DrawnCurveId(EntityId);

impl DrawnCurveId {
    /// The untyped arena handle this wraps.
    pub const fn entity(self) -> EntityId {
        self.0
    }
}

/// Why a drawn curve was refused.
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
        }
    }
}

impl std::error::Error for CurveError {}

/// A curve as a drawing tool produced it: a chain of straight segments through
/// the given points, in the order they were picked.
///
/// **Open, always.** There is no closed flag, because no tool can produce one
/// yet — `Polyline`'s `Close` keyword and `Rectangle` are `3.3`'s fan-out — and
/// a flag whose only value is `false` is a convention to remember rather than a
/// fact to read. Adding it later is additive in both directions: the field is
/// private, every construction goes through a constructor, and
/// [`Profile::polygon`](crate::kernel::ops::extrude::Profile::polygon) closes
/// the ring itself, so a consumer that wants a ring already gets one.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawnCurve {
    points: Vec<DVec3>,
}

impl DrawnCurve {
    /// A polyline through `points`, refusing anything that has no shape.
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
    /// use aurora::command::tools::curve::DrawnCurve;
    /// use aurora::kernel::tol::Tolerance;
    /// use glam::DVec3;
    ///
    /// let tol = Tolerance::default();
    /// let line = DrawnCurve::polyline(vec![DVec3::ZERO, DVec3::X * 5.0], &tol)
    ///     .expect("two distinct points");
    /// assert_eq!(line.points().len(), 2);
    /// assert!(DrawnCurve::polyline(vec![DVec3::ZERO, DVec3::ZERO], &tol).is_err());
    /// ```
    pub fn polyline(points: Vec<DVec3>, tol: &Tolerance) -> Result<Self, CurveError> {
        if points.len() < 2 {
            return Err(CurveError::TooFewPoints {
                points: points.len(),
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
        Ok(Self { points })
    }

    /// The corners, in pick order. World coordinates, f64.
    pub fn points(&self) -> &[DVec3] {
        &self.points
    }

    /// How many straight segments the curve has: one fewer than its points.
    pub fn segment_count(&self) -> usize {
        self.points.len() - 1
    }
}

/// The session's drawn curves.
///
/// A [`Arena`](crate::model::Arena) rather than a `Vec`, so a handle stays
/// meaningful once removal exists: the arena bumps a slot's generation when it
/// frees it, and that is what stops a retained handle from aliasing the next
/// occupant. Iteration is in slot order, hence deterministic.
///
/// Owned by [`ToolRunner`](super::runner::ToolRunner), which is what makes it
/// session-scoped: it lives exactly as long as the object driving the tools.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CurveStore {
    curves: Arena<DrawnCurve>,
}

impl CurveStore {
    /// An empty store.
    pub const fn new() -> Self {
        Self {
            curves: Arena::new(),
        }
    }

    /// Store `curve` and return its handle.
    pub fn insert(&mut self, curve: DrawnCurve) -> DrawnCurveId {
        DrawnCurveId(self.curves.insert(curve))
    }

    /// The curve `id` refers to, or `None` if it has been removed.
    pub fn get(&self, id: DrawnCurveId) -> Option<&DrawnCurve> {
        self.curves.get(id.entity())
    }

    /// Every stored curve with its handle, in insertion (slot) order.
    pub fn iter(&self) -> impl Iterator<Item = (DrawnCurveId, &DrawnCurve)> {
        self.curves
            .iter()
            .map(|(id, curve)| (DrawnCurveId(id), curve))
    }

    /// How many curves are stored.
    pub fn len(&self) -> usize {
        self.curves.len()
    }

    /// Is the store empty?
    pub fn is_empty(&self) -> bool {
        self.curves.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    /// The model bound D8 works to: coincidence has to be *measured* there, not
    /// assumed away by a comparison that has run out of significant digits.
    const MODEL_BOUND: f64 = 1.0e4;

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
        let curve =
            DrawnCurve::polyline(vec![DVec3::ZERO, DVec3::X * 5.0], &tol()).expect("finite");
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

    #[test]
    fn the_store_hands_back_what_it_was_given() {
        let t = tol();
        let mut store = CurveStore::new();
        assert!(store.is_empty());

        let first = DrawnCurve::polyline(vec![DVec3::ZERO, DVec3::X], &t).expect("finite");
        let second = DrawnCurve::polyline(vec![DVec3::Y, DVec3::Z], &t).expect("finite");
        let first_id = store.insert(first.clone());
        let second_id = store.insert(second.clone());

        assert_ne!(first_id, second_id);
        assert_eq!(store.get(first_id), Some(&first));
        assert_eq!(store.get(second_id), Some(&second));
        assert_eq!(store.len(), 2);
        assert_eq!(
            store.iter().map(|(id, _)| id).collect::<Vec<_>>(),
            vec![first_id, second_id],
            "iteration is slot order"
        );
    }

    /// A handle is `(index, generation)`, not an index — invariant 7. The bytes
    /// are the same as every other id in the crate, so this is what stops a
    /// curve handle from being read as an element handle.
    #[test]
    fn a_handle_is_generational_and_typed() {
        let mut store = CurveStore::new();
        let id = store
            .insert(DrawnCurve::polyline(vec![DVec3::ZERO, DVec3::X], &tol()).expect("finite"));
        assert_eq!(
            std::mem::size_of::<DrawnCurveId>(),
            std::mem::size_of::<EntityId>()
        );
        assert_eq!(id.entity().generation(), 0);
    }
}
