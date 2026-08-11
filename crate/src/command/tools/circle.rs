//! `Circle` — a centre and a size, or three points on the rim. Task `3.6`.
//!
//! Rhino's two ways in, and Rhino's second prompt taking either measurement:
//!
//! | Keyword | Picks | What they mean |
//! | --- | --- | --- |
//! | (none) | centre + a number | the radius, or the `Diameter` if you say so |
//! | `ThreePoint` | 3 | three points the rim passes through |
//!
//! # It stores a chorded polygon, and that is the representation, not a shortcut
//!
//! A [`DrawnCurve`] is a list of corners, so this tool chords its own circle.
//! That is the right shape today rather than a compromise, because the kernel
//! cannot consume the alternative: [`extrude`](crate::kernel::ops::extrude)
//! refuses a curved profile edge outright, since sweeping an arc needs a
//! cylindrical `Surface` and `Surface` has exactly one variant, `Plane` (D17).
//! `curve.rs`'s module docs give the whole argument.
//!
//! **How many chords is [`ChordBudget`]'s answer, not this tool's** (D47). The
//! count is D47's own bound `n = ceil(span * sqrt(max|r''| / (8 * b)))` with the
//! two things a circle knows: `span = 2 * PI` and `|r''| = radius` everywhere.
//! So a drawn circle is chorded exactly as the tessellator would chord the arc
//! it stands in for, and at [`ChordBudget::DEFAULT`] it is true to within a
//! millimetre — the drawing tolerance of the domain.
//!
//! **D12 — the extension is the exact circle.** The day `Surface::Cylinder`
//! exists, a `DrawnCurve` gains a segment representation beside its points and
//! this tool stores the arc instead; the corner list forecloses nothing, because
//! every construction goes through a constructor. Until then, storing the arc
//! would mean storing something no consumer in the crate can extrude.
//!
//! # The circle lies in world XY, at the first pick's elevation
//!
//! [`Rectangle`](super::Rectangle)'s rule and
//! [`BoxTool`](super::BoxTool)'s before it: a profile has to be planar, so the
//! picks cannot each bring their own elevation. Under `ThreePoint` the rim is
//! therefore the circle through the three picks *projected into that plane*, not
//! the circle through them in space — the tilted one is Phase 5's active
//! `CPlane`, and the seam is [`Workspace`] gaining that plane.
//!
//! # What it deliberately does not have
//!
//! - **`Tangent`, `AroundCurve`, `FitPoints`, `Deformable`, `Vertical`.** Each
//!   needs selection, a frame out of the plane, or a fitting routine; all are
//!   additive, and none is what this row is for.
//! - **`Circumference` and `Area` at the size prompt.** Both are one division
//!   from the radius and both are additive keywords; `Diameter` is the one that
//!   proves a prompt can take either measurement.
//! - **An alias.** `Registry::resolve` prefix-matches, so `C` reaches `Circle`
//!   for as long as nothing else starts with `C`. Per D12 the reservation is the
//!   right way round.

use super::{Effect, Step, Tool, ToolError, Workspace};
use crate::command::registry::CommandSpec;
use crate::command::session::{Answer, Prompt};
use crate::kernel::geom::intersect::side_distance;
use crate::kernel::geom::Line2;
use crate::kernel::tess::ChordBudget;
use crate::kernel::tol::Tolerance;
use crate::model::DrawnCurve;
use glam::{DVec2, DVec3};

/// The keyword that reads three picks as points on the rim.
///
/// Spelt as a word rather than as Rhino's `3Point`, for the reason
/// [`Rectangle`](super::Rectangle) gives: a bare word may not begin with a digit,
/// so `3Point` would be a keyword nobody can type.
const THREE_POINT: &str = "ThreePoint";

/// The keyword that reads the number as a diameter.
const DIAMETER: &str = "Diameter";

/// The keyword that reads the number as a radius — the default, and offered at
/// the diameter prompt so the choice is reversible.
const RADIUS: &str = "Radius";

/// How many points on the rim `ThreePoint` needs.
const RIM_PICKS: usize = 3;

/// The fewest corners a ring can have. A chord budget can never ask for fewer
/// than three; the clamp is what says so rather than leaving it to arithmetic.
const MIN_CORNERS: usize = 3;

/// Which measurement the size prompt is taking.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Measure {
    #[default]
    Radius,
    Diameter,
}

impl Measure {
    /// The radius `value` describes when it is read as this measurement.
    fn radius(self, value: f64) -> f64 {
        match self {
            Self::Radius => value,
            Self::Diameter => value / 2.0,
        }
    }

    /// The prompt that takes it, offering the other measurement beside it.
    fn prompt(self) -> Prompt {
        match self {
            Self::Radius => Prompt::number("Radius").keyword(DIAMETER),
            Self::Diameter => Prompt::number("Diameter").keyword(RADIUS),
        }
    }
}

/// How the picks are to be read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
    /// A centre, then a radius or diameter.
    #[default]
    CenterSize,
    /// Three points on the rim.
    ThreePoint,
}

/// Draws one closed chorded circle.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Circle {
    mode: Mode,
    measure: Measure,
    center: Option<DVec3>,
    radius: Option<f64>,
    rim: Vec<DVec3>,
}

impl Circle {
    /// The prompt for whatever is still missing, or `Commit` once the mode has
    /// all it needs.
    ///
    /// Used to open the command and to re-ask after an answer the tool cannot
    /// use, so the two cannot drift apart.
    fn next_step(&self) -> Step {
        match self.mode {
            Mode::CenterSize => match (self.center, self.radius) {
                (None, _) => Step::Ask(Prompt::point("Center of circle").keyword(THREE_POINT)),
                (Some(_), None) => Step::Ask(self.measure.prompt()),
                (Some(_), Some(_)) => Step::Commit,
            },
            Mode::ThreePoint => match self.rim.len() {
                0 => Step::Ask(Prompt::point("First point on circle")),
                1 => Step::Ask(Prompt::point("Second point on circle")),
                2 => Step::Ask(Prompt::point("Third point on circle")),
                _ => Step::Commit,
            },
        }
    }

    /// The centre, the radius and the rim point to start the ring at, or `None`
    /// while a pick is missing.
    ///
    /// Starting at a *picked* point rather than at angle zero is what makes a
    /// three-point circle pass exactly through the first pick, so the corner a
    /// later snap finds is the point the user chose.
    fn circle(&self, tol: &Tolerance) -> Result<Option<(DVec3, f64, DVec3)>, ToolError> {
        match self.mode {
            Mode::CenterSize => match (self.center, self.radius) {
                (Some(center), Some(radius)) => {
                    let start = center + DVec3::X * radius;
                    Ok(Some((center, radius, start)))
                }
                _ => Ok(None),
            },
            Mode::ThreePoint => {
                let &[first, second, third, ..] = self.rim.as_slice() else {
                    return Ok(None);
                };
                let plane_z = first.z;
                let (a, b, c) = (flat(first), flat(second), flat(third));
                let (center, radius) = circumcircle(a, b, c, tol)?;
                let center = DVec3::new(center.x, center.y, plane_z);
                Ok(Some((center, radius, DVec3::new(a.x, a.y, plane_z))))
            }
        }
    }
}

/// A pick's position in the drawing plane. The elevation is the first pick's,
/// so every point after it contributes x and y only.
fn flat(point: DVec3) -> DVec2 {
    DVec2::new(point.x, point.y)
}

/// The circle through three points in a plane, or why there is none.
///
/// Refused when the three are one line: the circumcentre is where the
/// perpendicular bisectors meet, and parallel bisectors meet nowhere. Measured
/// as the third point's distance from the line through the first two — a
/// *length*, which is what [`Tolerance::linear`] is in, rather than the bare
/// cross product, whose magnitude is an area and would make the band depend on
/// how far apart the picks happened to be. Two picks in one place take the same
/// exit: the line through the remaining pair holds all three.
fn circumcircle(a: DVec2, b: DVec2, c: DVec2, tol: &Tolerance) -> Result<(DVec2, f64), ToolError> {
    let from_line = side_distance(Line2::new(a, b), c).abs();
    // `NaN` means `a` and `b` are one point, and then every one of the three
    // lies on the line through that point and `c` — a deviation of zero, which
    // is the honest measurement to report rather than a `NaN` in a message.
    let deviation = if from_line.is_finite() {
        from_line
    } else {
        0.0
    };
    if deviation <= tol.linear() {
        return Err(ToolError::NoCircleThrough { deviation });
    }
    // Solved with `a` at the origin: the coordinates that enter the products are
    // then edge lengths rather than model coordinates, which is what keeps the
    // cancellation from eating the answer at the far edge of the model, where a
    // coordinate is ~1e4 and its square is ~1e8.
    let (u, v) = (b - a, c - a);
    let denominator = 2.0 * u.perp_dot(v);
    let (u2, v2) = (u.length_squared(), v.length_squared());
    let offset = DVec2::new(v.y * u2 - u.y * v2, u.x * v2 - v.x * u2) / denominator;
    Ok((a + offset, offset.length()))
}

/// `corners` points of the circle about `center` through `start`, going
/// counter-clockwise in the plane of `center`.
fn ring(center: DVec3, radius: f64, start: DVec3, corners: usize) -> Vec<DVec3> {
    let from = start - center;
    let first = from.y.atan2(from.x);
    let step = std::f64::consts::TAU / corners as f64;
    (0..corners)
        .map(|i| {
            let angle = first + step * i as f64;
            center + DVec3::new(radius * angle.cos(), radius * angle.sin(), 0.0)
        })
        .collect()
}

impl Tool for Circle {
    /// **The exact alias `c` is a debt `4.6` paid, not a preference** (D12, and
    /// `1.6`'s `u` is the precedent this follows line for line). `c` resolved
    /// this command by unique prefix from the day it was registered until
    /// `Copy` joined the registry, at which point the prefix became ambiguous —
    /// and D12 forbids withdrawing an input the user has already been taught.
    /// The alias keeps yesterday's keystroke meaning what it meant; `co` is the
    /// unambiguous prefix for the new verb, and `ci` still reaches this one.
    fn spec() -> CommandSpec {
        CommandSpec::new("Circle").alias("c")
    }

    fn begin(&mut self) -> Step {
        self.next_step()
    }

    fn advance(&mut self, answer: &Answer) -> Step {
        match answer {
            Answer::Point(point) => match self.mode {
                Mode::CenterSize => self.center = self.center.or(Some(*point)),
                Mode::ThreePoint => {
                    if self.rim.len() < RIM_PICKS {
                        self.rim.push(*point);
                    }
                }
            },
            Answer::Number(value) => {
                if self.center.is_some() && self.radius.is_none() {
                    self.radius = Some(self.measure.radius(*value));
                }
            }
            Answer::Keyword(keyword) => match keyword.as_str() {
                // The mode is chosen before the first pick or not at all: after
                // it, the keyword would change what that pick meant, and the
                // prompt no longer offers it.
                THREE_POINT if self.center.is_none() => self.mode = Mode::ThreePoint,
                DIAMETER => self.measure = Measure::Diameter,
                RADIUS => self.measure = Measure::Radius,
                _ => {}
            },
        }
        self.next_step()
    }

    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        let Some((center, radius, start)) = self.circle(&workspace.tol)? else {
            // Enter before the circle is described ends the command with nothing
            // drawn, which is Rhino's behaviour and not an error to report.
            return Ok(Effect::Nothing);
        };
        // `is_finite` first, so the comparison never sees a `NaN` — which would
        // answer `false` to every ordering and fall straight through.
        if !radius.is_finite() || radius <= 0.0 {
            return Err(ToolError::DegenerateRadius { radius });
        }
        // D47's bound, asked of the budget itself, with the two things a circle
        // knows: its parameter span is a full turn and `|r''|` is the radius
        // everywhere. That is the same call `kernel/tess.rs` makes for the arc
        // this polygon stands in for, so the two cannot drift (`TOOL-45`).
        // `None` means the count is past `ChordBudget::MAX_SEGMENTS`, and a
        // circle nobody can chord within the vertex ceiling is refused rather
        // than drawn coarser than the budget promises.
        let corners = ChordBudget::DEFAULT
            .segments_for(std::f64::consts::TAU, radius)
            .ok_or(ToolError::RadiusTooLarge { radius })?
            .max(MIN_CORNERS);
        let ring = ring(center, radius, start, corners);
        let curve = DrawnCurve::closed_polyline(ring, &workspace.tol)?;
        workspace.state.document.add_curve(curve);
        // `Model` since `3.5`: a drawn curve is a document object, so it is in
        // the `Snapshot` and the runner owes this command one undo record. D48.
        Ok(Effect::Model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::history::Snapshot;
    use crate::command::tools::mint::FeatureSeq;
    use crate::model::{CurveError, Polyline};

    /// The model bound D8 works to, where a coordinate is ~1e4 m and its square
    /// is ~1e8: the case the circumcentre solve is translated for.
    const MODEL_BOUND: f64 = 1.0e4;

    #[derive(Debug, Default)]
    struct Bench {
        state: Snapshot,
        features: FeatureSeq,
    }

    impl Bench {
        fn workspace(&mut self) -> Workspace<'_> {
            let tol = *self.state.document.tolerance();
            Workspace {
                state: &mut self.state,
                features: &mut self.features,
                tol,
            }
        }

        /// The one curve the tool drew, panicking unless there is exactly one.
        /// Its polyline, not the `DrawnCurve` wrapping it: every assertion here
        /// is about corners, and the `match` is what an `Arc` variant would
        /// break loudly rather than silently (`model/curve.rs`).
        fn only_curve(&self) -> Polyline {
            assert_eq!(self.state.document.curve_count(), 1);
            let (_, curve) = self.state.document.curves().next().expect("one curve");
            let DrawnCurve::Polyline(polyline) = curve;
            polyline.clone()
        }

        fn curve_count(&self) -> usize {
            self.state.document.curve_count()
        }
    }

    fn point(x: f64, y: f64, z: f64) -> Answer {
        Answer::Point(DVec3::new(x, y, z))
    }

    fn keyword(word: &str) -> Answer {
        Answer::Keyword(word.to_string())
    }

    /// A circle about `center` of `radius`, drawn and committed.
    fn draw(bench: &mut Bench, center: (f64, f64, f64), radius: f64) -> Polyline {
        let mut tool = Circle::default();
        tool.advance(&point(center.0, center.1, center.2));
        tool.advance(&Answer::Number(radius));
        tool.commit(&mut bench.workspace()).expect("a circle");
        bench.only_curve()
    }

    /// Twice the signed area of a closed ring in XY — the shoelace sum.
    fn double_area(ring: &[DVec3]) -> f64 {
        ring.iter()
            .zip(ring.iter().cycle().skip(1))
            .map(|(a, b)| a.x * b.y - b.x * a.y)
            .sum()
    }

    #[test]
    fn it_answers_to_the_rhino_name() {
        let spec = Circle::spec();
        assert_eq!(spec.name(), "Circle");
        assert!(spec.options().is_empty());
        // `4.6` registered `Copy`, which made `c` an ambiguous prefix. The
        // alias is what keeps a keystroke the user already learned resolving to
        // the command it always resolved to (D12); see `Tool::spec` above.
        assert_eq!(spec.aliases(), ["c"]);
    }

    #[test]
    fn it_asks_for_a_centre_then_a_radius() {
        let mut tool = Circle::default();
        assert_eq!(
            tool.begin(),
            Step::Ask(Prompt::point("Center of circle").keyword(THREE_POINT))
        );
        assert_eq!(
            tool.advance(&point(0.0, 0.0, 0.0)),
            Step::Ask(Prompt::number("Radius").keyword(DIAMETER))
        );
        assert_eq!(tool.advance(&Answer::Number(2.0)), Step::Commit);
    }

    /// Every corner is exactly `radius` from the centre, in the centre's plane,
    /// and the ring closes without repeating its first corner.
    #[test]
    fn every_corner_sits_on_the_circle() {
        let mut bench = Bench::default();
        let curve = draw(&mut bench, (3.0, -4.0, 2.5), 5.0);
        let center = DVec3::new(3.0, -4.0, 2.5);

        assert!(curve.is_closed());
        assert_eq!(curve.segment_count(), curve.points().len());
        for corner in curve.points() {
            assert!(((*corner - center).length() - 5.0).abs() < 1.0e-12);
            assert_eq!(corner.z, 2.5, "the circle is in the centre's plane");
        }
        assert_ne!(
            bench.state,
            Snapshot::default(),
            "a drawn curve IS model state since 3.5"
        );
    }

    /// The chord count is D47's bound, so the polygon is true to the circle it
    /// stands in for to within the budget: the greatest distance from a chord's
    /// midpoint to the rim is the sagitta, and it is under a millimetre.
    #[test]
    fn the_polygon_stays_within_the_chord_budget() {
        for radius in [0.05, 1.0, 12.5, 500.0] {
            let mut bench = Bench::default();
            let curve = draw(&mut bench, (0.0, 0.0, 0.0), radius);
            let corners = curve.points();

            let worst = corners
                .iter()
                .zip(corners.iter().cycle().skip(1))
                .map(|(a, b)| radius - ((*a + *b) / 2.0).length())
                .fold(0.0_f64, f64::max);
            assert!(
                worst <= ChordBudget::DEFAULT.sagitta(),
                "r={radius}: {worst} m off, {} corners",
                corners.len()
            );
        }
    }

    /// And it does not spend more chords than the budget asks for: one fewer
    /// would miss it. That is what makes this the budget's count rather than a
    /// safe over-estimate.
    ///
    /// Counted off the **drawn** curve since `TOOL-45`, not off a private helper
    /// in this file — the helper is gone, and the property that matters is what
    /// the tool stored.
    #[test]
    fn the_chord_count_is_not_generous() {
        for radius in [1.0, 12.5, 500.0] {
            let mut bench = Bench::default();
            let corners = draw(&mut bench, (0.0, 0.0, 0.0), radius).points().len();
            let coarser = corners - 1;
            let half_angle = std::f64::consts::PI / coarser as f64;
            let sagitta = radius * (1.0 - half_angle.cos());
            assert!(
                sagitta > ChordBudget::DEFAULT.sagitta(),
                "r={radius}: {coarser} chords would already do"
            );
        }
    }

    /// The area is the circle's, approached **from below** as an inscribed
    /// polygon must: every corner is on the rim, so the polygon is inside it,
    /// and what it misses is the ring of circular segments between chord and
    /// rim. That deficit is bounded by the circumference times the budget —
    /// each segment being under `chord * sagitta` — which is the same shape of
    /// assertion `tess.rs` makes about a tessellated arc.
    #[test]
    fn the_area_is_the_circles_from_below() {
        let radius = 4.0;
        let mut bench = Bench::default();
        let curve = draw(&mut bench, (0.0, 0.0, 0.0), radius);
        let area = double_area(curve.points()) / 2.0;
        let exact = std::f64::consts::PI * radius * radius;
        let circumference = std::f64::consts::TAU * radius;

        assert!(area > 0.0, "counter-clockwise");
        assert!(area < exact, "an inscribed polygon is smaller: {area}");
        assert!(
            exact - area < circumference * ChordBudget::DEFAULT.sagitta(),
            "{area} against {exact}"
        );
    }

    /// `Diameter` reads the same number as half the circle, and the prompt
    /// offers the way back, so the choice is reversible before it is answered.
    #[test]
    fn diameter_halves_the_number_and_is_reversible() {
        let mut bench = Bench::default();
        let mut tool = Circle::default();
        tool.advance(&point(0.0, 0.0, 0.0));
        assert_eq!(
            tool.advance(&keyword(DIAMETER)),
            Step::Ask(Prompt::number("Diameter").keyword(RADIUS))
        );
        assert_eq!(
            tool.advance(&keyword(RADIUS)),
            Step::Ask(Prompt::number("Radius").keyword(DIAMETER)),
            "and back again"
        );
        tool.advance(&keyword(DIAMETER));
        tool.advance(&Answer::Number(10.0));
        tool.commit(&mut bench.workspace()).expect("a circle");

        for corner in bench.only_curve().points() {
            assert!((corner.length() - 5.0).abs() < 1.0e-12);
        }
    }

    /// Three points on the rim: the drawn circle passes through all three, and
    /// through the first one *exactly*, since the ring starts there.
    #[test]
    fn three_points_fix_the_circle_through_them() {
        let picks = [
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(0.0, 1.0, 0.0),
            DVec3::new(-1.0, 0.0, 0.0),
        ];
        let mut bench = Bench::default();
        let mut tool = Circle::default();
        tool.advance(&keyword(THREE_POINT));
        assert_eq!(
            tool.next_step(),
            Step::Ask(Prompt::point("First point on circle"))
        );
        for pick in picks {
            tool.advance(&Answer::Point(pick));
        }
        tool.commit(&mut bench.workspace()).expect("a circle");

        let curve = bench.only_curve();
        assert_eq!(curve.points()[0], picks[0], "the ring starts at the pick");
        let corners = curve.points();
        for pick in picks {
            assert!(
                (pick.length() - 1.0).abs() < 1.0e-12,
                "the unit circle is the answer here"
            );
            // Distance to the *polygon*, not to its nearest corner: a rim point
            // between two corners is half a chord from either, and it is the
            // drawn curve — the chords — that has to pass through the pick.
            let nearest = corners
                .iter()
                .zip(corners.iter().cycle().skip(1))
                .map(|(a, b)| {
                    crate::kernel::geom::intersect::segment_distance(flat(*a), flat(*b), flat(pick))
                })
                .fold(f64::INFINITY, f64::min);
            assert!(
                nearest <= ChordBudget::DEFAULT.sagitta(),
                "{pick} missed by {nearest} m"
            );
        }
    }

    /// The centre is found where the perpendicular bisectors meet, at the far
    /// edge of the model as well as at the origin: the solve is translated to
    /// the first pick precisely so a ~1e8 square does not eat the answer.
    #[test]
    fn the_circumcentre_is_found_at_the_model_bound() {
        let tol = Tolerance::default();
        let far = DVec2::splat(MODEL_BOUND);
        let (center, radius) = circumcircle(
            far + DVec2::new(3.0, 0.0),
            far + DVec2::new(0.0, 3.0),
            far + DVec2::new(-3.0, 0.0),
            &tol,
        )
        .expect("three points on a circle of radius 3");

        assert!((center - far).length() < 1.0e-9, "{center}");
        assert!((radius - 3.0).abs() < 1.0e-9, "{radius}");
    }

    /// Three points on one line fix no circle, and neither does a pick repeated:
    /// the line through the remaining pair holds all three. Both report the
    /// deviation that was measured, so the message can say how far off it was.
    #[test]
    fn points_on_one_line_fix_no_circle() {
        let tol = Tolerance::default();
        let collinear = [
            (DVec2::ZERO, DVec2::new(1.0, 1.0), DVec2::new(4.0, 4.0)),
            (DVec2::ZERO, DVec2::ZERO, DVec2::new(4.0, 4.0)),
            (
                DVec2::new(2.0, 2.0),
                DVec2::new(9.0, 1.0),
                DVec2::new(2.0, 2.0),
            ),
        ];
        for (a, b, c) in collinear {
            assert!(
                matches!(
                    circumcircle(a, b, c, &tol),
                    Err(ToolError::NoCircleThrough { .. })
                ),
                "{a} {b} {c}"
            );
        }

        // And a hair off the line is a circle, however large: the band is the
        // document's `linear`, not a judgement about how big a circle should be.
        let bent = circumcircle(
            DVec2::ZERO,
            DVec2::new(1.0, tol.linear() * 10.0),
            DVec2::new(2.0, 0.0),
            &tol,
        );
        assert!(bent.is_ok(), "{bent:?}");
    }

    /// A three-point circle reaches the same refusal through `commit`, which is
    /// the path a user is on.
    #[test]
    fn three_collinear_picks_are_refused_and_store_nothing() {
        let mut bench = Bench::default();
        let mut tool = Circle::default();
        tool.advance(&keyword(THREE_POINT));
        for x in [0.0, 1.0, 2.0] {
            tool.advance(&point(x, 0.0, 0.0));
        }

        assert!(matches!(
            tool.commit(&mut bench.workspace()),
            Err(ToolError::NoCircleThrough { .. })
        ));
        assert_eq!(bench.curve_count(), 0);
    }

    /// A radius that is not a positive length is refused with the number in it,
    /// and nothing is stored.
    #[test]
    fn a_radius_that_is_not_a_length_is_refused() {
        for radius in [0.0, -2.0, f64::INFINITY, f64::NAN] {
            let mut bench = Bench::default();
            let mut tool = Circle::default();
            tool.advance(&point(0.0, 0.0, 0.0));
            tool.advance(&Answer::Number(radius));

            assert!(
                matches!(
                    tool.commit(&mut bench.workspace()),
                    Err(ToolError::DegenerateRadius { .. })
                ),
                "{radius}"
            );
            assert_eq!(bench.curve_count(), 0, "{radius}");
        }
    }

    /// A circle too large to chord within the budget is **refused**, not drawn
    /// coarser than promised — D47's rule, and since `TOOL-45` literally the
    /// same code `tess.rs` follows. The threshold is past anything at site
    /// scale: 54 km of radius.
    ///
    /// Asked of the budget directly at the extremes, because drawing a 54 km
    /// circle to find out costs 15 708 corners of polyline for an arithmetic
    /// answer.
    #[test]
    fn a_circle_past_the_chord_budget_is_refused() {
        let span = std::f64::consts::TAU;
        assert!(
            ChordBudget::DEFAULT.segments_for(span, 50_000.0).is_some(),
            "54 km"
        );
        assert!(ChordBudget::DEFAULT.segments_for(span, 1.0e9).is_none());
        // A radius whose count overflows every integer there is takes the same
        // exit: the float-to-int cast saturates rather than wrapping round to a
        // plausible small count.
        assert!(ChordBudget::DEFAULT.segments_for(span, 1.0e300).is_none());

        let mut bench = Bench::default();
        let mut tool = Circle::default();
        tool.advance(&point(0.0, 0.0, 0.0));
        tool.advance(&Answer::Number(1.0e9));
        assert!(matches!(
            tool.commit(&mut bench.workspace()),
            Err(ToolError::RadiusTooLarge { .. })
        ));
        assert_eq!(bench.curve_count(), 0);
    }

    /// A circle so small that its corners are one point to the topology is
    /// refused by the curve, with the collapsed pair measured — the tool does
    /// not need a size rule of its own.
    #[test]
    fn a_circle_smaller_than_the_join_band_is_refused_by_the_curve() {
        let mut bench = Bench::default();
        let tol = *bench.state.document.tolerance();
        let mut tool = Circle::default();
        tool.advance(&point(0.0, 0.0, 0.0));
        tool.advance(&Answer::Number(tol.join() / 10.0));

        assert!(matches!(
            tool.commit(&mut bench.workspace()),
            Err(ToolError::Curve(CurveError::CoincidentPoints { .. }))
        ));
        assert_eq!(bench.curve_count(), 0);
    }

    /// Enter before the circle is described draws nothing, in either mode, and
    /// reports `Nothing` rather than `Context` so no record is taken.
    #[test]
    fn an_unfinished_circle_draws_nothing() {
        for picks in 0..RIM_PICKS {
            for mode in [None, Some(THREE_POINT)] {
                let mut bench = Bench::default();
                let mut tool = Circle::default();
                if let Some(mode) = mode {
                    tool.advance(&keyword(mode));
                }
                for i in 0..picks {
                    tool.advance(&point(i as f64, 0.0, 0.0));
                }
                assert_eq!(
                    tool.commit(&mut bench.workspace()),
                    Ok(Effect::Nothing),
                    "{mode:?} with {picks} pick(s)"
                );
                assert_eq!(bench.curve_count(), 0);
            }
        }
    }

    /// An answer of the wrong kind changes nothing and re-asks — reachable only
    /// past the command line, which is the seam `3.4` answers through.
    #[test]
    fn an_answer_of_the_wrong_kind_re_asks_the_same_question() {
        let mut tool = Circle::default();
        assert_eq!(
            tool.advance(&Answer::Number(5.0)),
            Step::Ask(Prompt::point("Center of circle").keyword(THREE_POINT)),
            "a radius with no centre is not a circle"
        );
        assert_eq!(tool, Circle::default(), "nothing was recorded");

        tool.advance(&point(0.0, 0.0, 0.0));
        assert_eq!(
            tool.advance(&point(1.0, 1.0, 0.0)),
            Step::Ask(Prompt::number("Radius").keyword(DIAMETER)),
            "a point is not a radius"
        );
        assert_eq!(tool.radius, None);
        assert_eq!(
            tool.advance(&keyword(THREE_POINT)),
            Step::Ask(Prompt::number("Radius").keyword(DIAMETER)),
            "the mode cannot change what the picked centre meant"
        );
        assert_eq!(tool.mode, Mode::CenterSize);
    }
}
