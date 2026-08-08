//! `Rectangle` — four corners from two or three picks. Task `3.6`.
//!
//! Rhino's three ways of describing one, all of which end in the same closed
//! four-corner ring:
//!
//! | Keyword | Picks | What they mean |
//! | --- | --- | --- |
//! | (none) | 2 | opposite corners of an axis-aligned rectangle |
//! | `Center` | 2 | the centre, then one corner |
//! | `ThreePoint` | 3 | one edge end to end, then a point giving the width |
//!
//! The keywords are offered at the **first** prompt only, because each chooses
//! what the *following* picks mean; changing your mind after picking would make
//! a pick already taken mean something else.
//!
//! # The rectangle lies in world XY, at the first pick's elevation
//!
//! [`BoxTool`](super::BoxTool)'s rule, for its reason: a profile has to be
//! planar, so the picks cannot each bring their own elevation, and the first
//! pick is the one that says where you are drawing. Only x and y are read from
//! the picks after it. Drawing on a tilted plane is Phase 5's active `CPlane`,
//! and the seam is [`Workspace`] gaining that plane — see its docs, which name
//! this case.
//!
//! `ThreePoint` is therefore a rectangle *rotated within* XY rather than out of
//! it, which is the whole reason it exists beside the two-corner form.
//!
//! # `ThreePoint` reads a width, not a third corner
//!
//! The first two picks are an edge, end to end. The third gives the width as its
//! **perpendicular distance from that edge**, signed, so the rectangle lands on
//! the side the pick is on; whatever the pick contributes *along* the edge is
//! ignored, exactly as Rhino's "Width" prompt does. The measurement is
//! [`side_distance`], the routine `validate.rs` already sides with, not a second
//! copy of it.
//!
//! # What it deliberately does not have
//!
//! - **`Rounded` and `Vertical`.** The first needs arcs in a `DrawnCurve` (see
//!   [`curve`](super::curve), and D17 on why the kernel has no cylinder yet);
//!   the second needs a frame out of the XY plane, which is Phase 5's.
//! - **Element minting.** A rectangle is a *curve*. Turning one into a `Wall` is
//!   [`ExtrudeCrv`](super::ExtrudeCrv)'s job through [`mint`](super::mint),
//!   which is already written.
//! - **An alias.** `Registry::resolve` prefix-matches, so `R` reaches
//!   `Rectangle` for as long as nothing else starts with `R`. Per D12 the
//!   reservation is the right way round: accepting `Rec` later is
//!   backwards-compatible, withdrawing it is not.

use super::{Effect, Step, Tool, ToolError, Workspace};
use crate::command::registry::CommandSpec;
use crate::command::session::{Answer, Prompt};
use crate::kernel::geom::intersect::side_distance;
use crate::kernel::geom::Line2;
use crate::model::DrawnCurve;
use glam::{DVec2, DVec3};

/// The keyword that reads the first pick as the centre.
const CENTER: &str = "Center";

/// The keyword that reads the first two picks as one edge.
///
/// Spelt as a word rather than as Rhino's `3Point`: a bare word may not begin
/// with a digit (`parser::is_command_word`), so `3Point` would be a keyword the
/// chip row shows and nobody can type. Accepting `3Point` too, the day the
/// parser can read it back, is backwards-compatible; withdrawing this spelling
/// would not be (D12).
const THREE_POINT: &str = "ThreePoint";

/// The four corners of the axis-aligned rectangle spanned by two opposite
/// corners, going **round** rather than across, in `first`'s plane.
///
/// Shared with [`BoxTool`](super::BoxTool), whose base is this same rectangle:
/// winding is not a tool's problem — `extrude` normalises it — but going round
/// is, because a ring visiting opposite corners in diagonal order is a bow tie,
/// which is a self-intersection the kernel would have to catch instead of a
/// rectangle. One copy, so a tool cannot get it right while another gets it
/// wrong.
pub(super) fn axis_aligned(first: DVec3, other: DVec3) -> [DVec3; 4] {
    let z = first.z;
    [
        DVec3::new(first.x, first.y, z),
        DVec3::new(other.x, first.y, z),
        DVec3::new(other.x, other.y, z),
        DVec3::new(first.x, other.y, z),
    ]
}

/// How the picks are to be read.
///
/// A mode field is justified here where [`Line`](super::Line) and
/// [`BoxTool`](super::BoxTool) refuse one: the user *chooses* it with a keyword,
/// so it is state no pick can imply. What the tool asks next is still a function
/// of the mode and the picks together, never of a second count that could
/// disagree with them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
    /// Two opposite corners.
    #[default]
    Corners,
    /// The centre, then one corner.
    Center,
    /// One edge end to end, then the width.
    ThreePoint,
}

impl Mode {
    /// How many picks this mode needs before there is a rectangle.
    const fn picks(self) -> usize {
        match self {
            Self::Corners | Self::Center => 2,
            Self::ThreePoint => 3,
        }
    }

    /// The prompt for pick number `taken`.
    fn prompt(self, taken: usize) -> Prompt {
        match (self, taken) {
            (Self::Corners, 0) => Prompt::point("First corner of rectangle")
                .keyword(THREE_POINT)
                .keyword(CENTER),
            (Self::Corners, _) => Prompt::point("Other corner of rectangle"),
            (Self::Center, 0) => Prompt::point("Center of rectangle"),
            (Self::Center, _) => Prompt::point("Corner of rectangle"),
            (Self::ThreePoint, 0) => Prompt::point("Start of edge"),
            (Self::ThreePoint, 1) => Prompt::point("End of edge"),
            (Self::ThreePoint, _) => Prompt::point("Width of rectangle"),
        }
    }

    /// The keyword's mode, or `None` for a word this tool does not answer to.
    fn from_keyword(keyword: &str) -> Option<Self> {
        match keyword {
            CENTER => Some(Self::Center),
            THREE_POINT => Some(Self::ThreePoint),
            _ => None,
        }
    }
}

/// Draws one closed four-corner ring from two or three picks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rectangle {
    mode: Mode,
    points: Vec<DVec3>,
}

impl Rectangle {
    /// The prompt for whichever pick is still missing, or `Commit` once the mode
    /// has all it needs.
    ///
    /// Used to open the command and to re-ask after an answer the tool cannot
    /// use, so the two cannot drift apart.
    fn next_step(&self) -> Step {
        let taken = self.points.len();
        match taken < self.mode.picks() {
            true => Step::Ask(self.mode.prompt(taken)),
            false => Step::Commit,
        }
    }

    /// The four corners the picks describe, or `None` while a pick is missing.
    fn corners(&self) -> Option<[DVec3; 4]> {
        let first = *self.points.first()?;
        let second = *self.points.get(1)?;
        match self.mode {
            Mode::Corners => Some(axis_aligned(first, second)),
            // A corner and the centre give the opposite corner by reflection,
            // and the rectangle between them is the one above.
            Mode::Center => {
                let half = DVec2::new(second.x - first.x, second.y - first.y);
                let near = DVec3::new(first.x - half.x, first.y - half.y, first.z);
                let far = DVec3::new(first.x + half.x, first.y + half.y, first.z);
                Some(axis_aligned(near, far))
            }
            Mode::ThreePoint => {
                let third = *self.points.get(2)?;
                let (start, end) = (flat(first), flat(second));
                // A base edge with no direction has no perpendicular either, and
                // `side_distance` says so with a `NaN`. Reading it as zero width
                // keeps the corners finite, so the refusal the user sees is the
                // coincident pair `DrawnCurve` measures rather than a `NaN`
                // coordinate several steps downstream.
                let offset = side_distance(Line2::new(start, end), flat(third));
                let width = if offset.is_finite() { offset } else { 0.0 };
                let along = end - start;
                let across = DVec2::new(-along.y, along.x).normalize_or_zero() * width;
                let across = DVec3::new(across.x, across.y, 0.0);
                let base = DVec3::new(second.x, second.y, first.z);
                Some([first, base, base + across, first + across])
            }
        }
    }
}

/// A pick's position in the drawing plane. The elevation is the first pick's
/// throughout, so every point after it contributes x and y only.
fn flat(point: DVec3) -> DVec2 {
    DVec2::new(point.x, point.y)
}

impl Tool for Rectangle {
    fn spec() -> CommandSpec {
        CommandSpec::new("Rectangle")
    }

    fn begin(&mut self) -> Step {
        self.next_step()
    }

    fn advance(&mut self, answer: &Answer) -> Step {
        match answer {
            Answer::Point(point) => self.points.push(*point),
            // The mode is chosen before the first pick or not at all: a keyword
            // arriving later would change what an existing pick meant. Ignoring
            // it and re-asking is what every tool here does with an answer it
            // cannot use, and the prompt stops offering the keywords at that
            // point, so this is reachable only past the command line.
            Answer::Keyword(keyword) => {
                if let (true, Some(mode)) = (self.points.is_empty(), Mode::from_keyword(keyword)) {
                    self.mode = mode;
                }
            }
            Answer::Number(_) => {}
        }
        self.next_step()
    }

    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        let Some(corners) = self.corners() else {
            // Enter before the last pick ends the command with nothing drawn,
            // which is Rhino's behaviour and not an error to report.
            return Ok(Effect::Nothing);
        };
        let curve = DrawnCurve::closed_polyline(corners.to_vec(), &workspace.tol)?;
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

    /// Twice the signed area of a closed ring in XY — the shoelace sum.
    ///
    /// This is the assertion that the corners go *round*: a bow tie's two lobes
    /// cancel, so a ring that crosses itself measures a different area than the
    /// rectangle its picks describe, and for a symmetric one it measures zero.
    fn double_area(ring: &[DVec3]) -> f64 {
        ring.iter()
            .zip(ring.iter().cycle().skip(1))
            .map(|(a, b)| a.x * b.y - b.x * a.y)
            .sum()
    }

    /// The area a closed drawn ring encloses, in m2.
    fn area(curve: &Polyline) -> f64 {
        double_area(curve.points()).abs() / 2.0
    }

    /// Draw with `mode` (if any) and the given picks, then commit.
    fn draw(bench: &mut Bench, mode: Option<&str>, picks: &[(f64, f64, f64)]) -> Effect {
        let mut tool = Rectangle::default();
        if let Some(mode) = mode {
            tool.advance(&keyword(mode));
        }
        for &(x, y, z) in picks {
            tool.advance(&point(x, y, z));
        }
        tool.commit(&mut bench.workspace()).expect("a rectangle")
    }

    #[test]
    fn it_answers_to_the_rhino_name() {
        let spec = Rectangle::spec();
        assert_eq!(spec.name(), "Rectangle");
        assert!(spec.options().is_empty());
    }

    /// Both keywords are offered at the opening prompt and nowhere else, because
    /// each says what the picks after it mean.
    #[test]
    fn the_mode_keywords_are_offered_at_the_first_prompt_only() {
        let mut tool = Rectangle::default();
        assert_eq!(
            tool.begin(),
            Step::Ask(
                Prompt::point("First corner of rectangle")
                    .keyword(THREE_POINT)
                    .keyword(CENTER)
            )
        );
        assert_eq!(
            tool.advance(&point(0.0, 0.0, 0.0)),
            Step::Ask(Prompt::point("Other corner of rectangle"))
        );
    }

    /// Each keyword re-asks the opening question in its own words, and asks for
    /// as many picks as that mode needs.
    #[test]
    fn each_mode_asks_its_own_prompts() {
        let mut tool = Rectangle::default();
        assert_eq!(
            tool.advance(&keyword(CENTER)),
            Step::Ask(Prompt::point("Center of rectangle"))
        );
        assert_eq!(
            tool.advance(&point(0.0, 0.0, 0.0)),
            Step::Ask(Prompt::point("Corner of rectangle"))
        );
        assert_eq!(tool.advance(&point(2.0, 3.0, 0.0)), Step::Commit);

        let mut tool = Rectangle::default();
        assert_eq!(
            tool.advance(&keyword(THREE_POINT)),
            Step::Ask(Prompt::point("Start of edge"))
        );
        assert_eq!(
            tool.advance(&point(0.0, 0.0, 0.0)),
            Step::Ask(Prompt::point("End of edge"))
        );
        assert_eq!(
            tool.advance(&point(4.0, 0.0, 0.0)),
            Step::Ask(Prompt::point("Width of rectangle"))
        );
        assert_eq!(tool.advance(&point(0.0, 3.0, 0.0)), Step::Commit);
    }

    /// Two opposite corners, four corners stored once each, closed — and the
    /// area the picks describe, which is what says the ring went round.
    #[test]
    fn two_corners_become_a_closed_ring_of_that_area() {
        let mut bench = Bench::default();
        assert_eq!(
            draw(&mut bench, None, &[(1.0, 2.0, 0.0), (6.0, 5.0, 0.0)]),
            Effect::Model
        );

        let curve = bench.only_curve();
        assert!(curve.is_closed());
        assert_eq!(curve.points().len(), 4);
        assert_eq!(curve.segment_count(), 4, "four sides, not three");
        assert!((area(&curve) - 15.0).abs() < 1.0e-12, "{}", area(&curve));
        assert_ne!(
            bench.state,
            Snapshot::default(),
            "a drawn curve IS model state since 3.5"
        );
    }

    /// Any of the four diagonal orders describes the same rectangle, so all four
    /// enclose the same area. Pairing the picks the wrong way round would make a
    /// bow tie of two of them, and the shoelace sum would say so.
    #[test]
    fn the_corners_may_be_picked_in_any_order() {
        for (first, other) in [
            ((0.0, 0.0, 0.0), (5.0, 4.0, 0.0)),
            ((5.0, 4.0, 0.0), (0.0, 0.0, 0.0)),
            ((5.0, 0.0, 0.0), (0.0, 4.0, 0.0)),
            ((0.0, 4.0, 0.0), (5.0, 0.0, 0.0)),
        ] {
            let mut bench = Bench::default();
            draw(&mut bench, None, &[first, other]);
            let measured = area(&bench.only_curve());
            assert!((measured - 20.0).abs() < 1.0e-12, "{first:?} {other:?}");
        }
    }

    /// `Center` puts the centre where it was picked and the corner where it was
    /// picked, which makes the rectangle twice as wide and twice as tall as the
    /// offset between them.
    #[test]
    fn center_reflects_the_corner_through_the_centre() {
        let mut bench = Bench::default();
        draw(
            &mut bench,
            Some(CENTER),
            &[(10.0, 10.0, 0.0), (12.0, 11.5, 0.0)],
        );

        let curve = bench.only_curve();
        assert!(
            (area(&curve) - 4.0 * 3.0).abs() < 1.0e-12,
            "{}",
            area(&curve)
        );
        let centroid: DVec3 = curve.points().iter().sum::<DVec3>() / 4.0;
        assert!((centroid - DVec3::new(10.0, 10.0, 0.0)).length() < 1.0e-12);
    }

    /// `ThreePoint` reads the third pick as a perpendicular width: sliding it
    /// *along* the edge cannot change the rectangle, and the area is the edge
    /// length times that perpendicular distance however far along it sits.
    #[test]
    fn three_point_reads_only_the_perpendicular_part_of_the_third_pick() {
        let mut reference = None;
        for along in [-20.0, 0.0, 1.5, 400.0] {
            let mut bench = Bench::default();
            draw(
                &mut bench,
                Some(THREE_POINT),
                &[(0.0, 0.0, 0.0), (4.0, 0.0, 0.0), (along, 3.0, 0.0)],
            );
            let curve = bench.only_curve();
            assert!((area(&curve) - 12.0).abs() < 1.0e-12, "along {along}");

            let corners = curve.points().to_vec();
            match &reference {
                None => reference = Some(corners),
                Some(first) => assert_eq!(&corners, first, "along {along}"),
            }
        }
    }

    /// The edge need not be axis-aligned: a rotated one gives a rotated
    /// rectangle, of the area its edge length and width say. The two-corner mode
    /// cannot draw this, which is why `ThreePoint` exists.
    #[test]
    fn three_point_rotates_the_rectangle_within_the_plane() {
        let mut bench = Bench::default();
        // A 3-4-5 edge, so the edge length is exactly 5.
        draw(
            &mut bench,
            Some(THREE_POINT),
            &[(0.0, 0.0, 0.0), (3.0, 4.0, 0.0), (-2.0, 1.5, 0.0)],
        );

        let curve = bench.only_curve();
        let width = side_distance(
            Line2::new(DVec2::ZERO, DVec2::new(3.0, 4.0)),
            DVec2::new(-2.0, 1.5),
        );
        assert!((area(&curve) - 5.0 * width.abs()).abs() < 1.0e-12);
        // Right angles: each side meets the next at 90 degrees, which is what
        // makes it a rectangle rather than a parallelogram.
        let corners = curve.points();
        for i in 0..4 {
            let a = corners[(i + 1) % 4] - corners[i];
            let b = corners[(i + 2) % 4] - corners[(i + 1) % 4];
            assert!(a.dot(b).abs() < 1.0e-12, "corner {i}");
        }
    }

    /// The width is signed, so the rectangle lands on the side the pick is on.
    #[test]
    fn three_point_lands_on_the_side_the_width_was_picked() {
        for side in [3.0, -3.0] {
            let mut bench = Bench::default();
            draw(
                &mut bench,
                Some(THREE_POINT),
                &[(0.0, 0.0, 0.0), (4.0, 0.0, 0.0), (2.0, side, 0.0)],
            );
            let curve = bench.only_curve();
            assert!(
                curve.points().iter().all(|p| p.y * side >= 0.0),
                "{side}: {:?}",
                curve.points()
            );
        }
    }

    /// The plane is the first pick's, in every mode: a later pick at another
    /// elevation contributes x and y only, so the ring stays planar and the
    /// kernel is never handed a profile it must refuse.
    #[test]
    fn the_plane_is_the_first_picks_in_every_mode() {
        for (mode, picks) in [
            (None, vec![(0.0, 0.0, 2.0), (5.0, 4.0, 9.0)]),
            (Some(CENTER), vec![(0.0, 0.0, 2.0), (2.5, 2.0, -9.0)]),
            (
                Some(THREE_POINT),
                vec![(0.0, 0.0, 2.0), (5.0, 0.0, 9.0), (0.0, 4.0, -1.0)],
            ),
        ] {
            let mut bench = Bench::default();
            draw(&mut bench, mode, &picks);
            let curve = bench.only_curve();
            assert!(
                curve.points().iter().all(|p| p.z == 2.0),
                "{mode:?}: {:?}",
                curve.points()
            );
            assert!((area(&curve) - 20.0).abs() < 1.0e-12, "{mode:?}");
        }
    }

    /// Enter before the last pick ends the command having drawn nothing, and
    /// reports `Nothing` rather than `Context`, so the runner records nothing
    /// for a command that changed nothing.
    #[test]
    fn an_unfinished_rectangle_draws_nothing() {
        for (mode, picks) in [(None, 0), (None, 1), (Some(THREE_POINT), 2)] {
            let mut bench = Bench::default();
            let mut tool = Rectangle::default();
            if let Some(mode) = mode {
                tool.advance(&keyword(mode));
            }
            for i in 0..picks {
                tool.advance(&point(f64::from(i), 0.0, 0.0));
            }
            assert_eq!(
                tool.commit(&mut bench.workspace()),
                Ok(Effect::Nothing),
                "{mode:?} with {picks} pick(s)"
            );
            assert_eq!(bench.curve_count(), 0);
        }
    }

    /// A rectangle with no width is refused with the collapsed side named, by
    /// the curve rather than by the tool — one degenerate-segment rule, not one
    /// per tool. Both the picked-twice corner and the width-on-the-edge case
    /// land there.
    #[test]
    fn a_rectangle_with_no_area_is_refused_and_stores_nothing() {
        for (mode, picks) in [
            (None, vec![(2.0, 2.0, 0.0), (2.0, 6.0, 0.0)]),
            (
                Some(THREE_POINT),
                vec![(0.0, 0.0, 0.0), (4.0, 0.0, 0.0), (2.0, 0.0, 0.0)],
            ),
            // A base edge with no direction at all: the width is unmeasurable,
            // and the refusal still names a coincident pair rather than a `NaN`.
            (
                Some(THREE_POINT),
                vec![(1.0, 1.0, 0.0), (1.0, 1.0, 0.0), (4.0, 4.0, 0.0)],
            ),
        ] {
            let mut bench = Bench::default();
            let mut tool = Rectangle::default();
            if let Some(mode) = mode {
                tool.advance(&keyword(mode));
            }
            for &(x, y, z) in &picks {
                tool.advance(&point(x, y, z));
            }
            assert!(
                matches!(
                    tool.commit(&mut bench.workspace()),
                    Err(ToolError::Curve(CurveError::CoincidentPoints { .. }))
                ),
                "{mode:?} {picks:?}"
            );
            assert_eq!(bench.curve_count(), 0, "{mode:?} {picks:?}");
        }
    }

    /// An answer of the wrong kind changes nothing and re-asks — reachable only
    /// past the command line, which is the seam `3.4` answers through. A mode
    /// keyword arriving after the first pick is one of those: it would change
    /// what that pick meant.
    #[test]
    fn an_answer_of_the_wrong_kind_re_asks_the_same_question() {
        let mut tool = Rectangle::default();
        assert_eq!(
            tool.advance(&Answer::Number(5.0)),
            Step::Ask(
                Prompt::point("First corner of rectangle")
                    .keyword(THREE_POINT)
                    .keyword(CENTER)
            )
        );
        assert_eq!(tool, Rectangle::default(), "nothing was recorded");

        tool.advance(&point(0.0, 0.0, 0.0));
        assert_eq!(
            tool.advance(&keyword(CENTER)),
            Step::Ask(Prompt::point("Other corner of rectangle"))
        );
        assert_eq!(
            tool.mode,
            Mode::Corners,
            "the picked corner still means one"
        );
    }
}
