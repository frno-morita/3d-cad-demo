//! `Polyline` — as many points as you like, one curve. Task `3.6`.
//!
//! Rhino's prompts and Rhino's shape: "Start of polyline", then "Next point of
//! polyline" for as long as you keep picking, with `Close` and `Undo` beside the
//! prompt. It is the tool that puts two paths of `3.2`'s contract under a real
//! user for the first time, which is why it is the first of the fan-out:
//!
//! - **A prompt with keywords beside its point.** Every tool before this asked
//!   for a point or a number and nothing else, so [`Prompt::keyword`] and the
//!   session's keyword matching were exercised only by tests.
//! - **A tool that never asks to commit.** [`Step::Commit`] is returned only for
//!   `Close`; otherwise this asks again forever and the command ends when the
//!   *session* ends it — Enter at a prompt with no default, which finishes
//!   inside `Session::handle` before [`ToolRunner`](super::runner::ToolRunner)
//!   sees the reply. The `Endless` fixture in `runner.rs` stood in for this
//!   until now and is gone.
//!
//! # `Close` needs three corners, and that is not an off-by-one
//!
//! The keyword appears at the third point, not the second. Two corners closed is
//! one segment drawn twice — a ring with no area, which
//! [`DrawnCurve::closed_polyline`] refuses and `extrude` would refuse after it.
//! Offering a keyword that can only produce a refusal is worse than not offering
//! it, so the prompt does not.
//!
//! # `Undo` takes back a *pick*, not a command
//!
//! It pops the last corner, which is Rhino's behaviour and is deliberately not
//! [`History`](crate::command::history::History)'s undo: nothing has been
//! committed yet, so there is no record to roll back. Undoing the first corner
//! puts the tool back at "Start of polyline", which is exactly the state it
//! began in.
//!
//! # What it deliberately does not have
//!
//! - **Rhino's `PersistentClose`, `Mode` and `Helpers` options.** Each is a
//!   preference rather than geometry, and options reach a tool through
//!   [`Tool::set_option`], which is additive.
//! - **An alias.** `Registry::resolve` prefix-matches, so `P` reaches `Polyline`
//!   for as long as nothing else starts with `P`. Per D12 the reservation is the
//!   right way round: accepting `PL` later is backwards-compatible, withdrawing
//!   it is not.

use super::{Effect, Step, Tool, ToolError, Workspace};
use crate::command::registry::CommandSpec;
use crate::command::session::{Answer, Prompt};
use crate::model::DrawnCurve;
use glam::DVec3;

/// The keyword that ends the command by joining the last corner to the first.
const CLOSE: &str = "Close";

/// The keyword that takes back the last corner.
const UNDO: &str = "Undo";

/// How many corners a ring needs before [`CLOSE`] can make one of it.
const CLOSABLE: usize = 3;

/// Draws one open or closed polyline through as many points as are picked.
///
/// The state is the corners so far plus whether `Close` ended the run, and what
/// the tool asks next is a function of the first of those — the same shape
/// [`Line`](super::Line) and [`BoxTool`](super::BoxTool) take, so there is no
/// mode field that could disagree with the picks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Polyline {
    points: Vec<DVec3>,
    closed: bool,
}

impl Polyline {
    /// The prompt for the next corner, carrying whichever keywords are
    /// answerable with the corners in hand.
    ///
    /// Used to open the command and to re-ask after an answer the tool cannot
    /// use, so the two cannot drift apart.
    fn next_step(&self) -> Step {
        if self.closed {
            return Step::Commit;
        }
        let prompt = match self.points.len() {
            0 => return Step::Ask(Prompt::point("Start of polyline")),
            // Nothing to close yet, but there is always a pick to take back.
            1..CLOSABLE => Prompt::point("Next point of polyline").keyword(UNDO),
            _ => Prompt::point("Next point of polyline")
                .keyword(CLOSE)
                .keyword(UNDO),
        };
        Step::Ask(prompt)
    }

    /// Whether `Close` is answerable right now. The prompt asks this rather than
    /// counting corners itself, so the keyword the user is offered and the
    /// keyword the tool accepts are one decision.
    fn can_close(&self) -> bool {
        self.points.len() >= CLOSABLE
    }
}

impl Tool for Polyline {
    fn spec() -> CommandSpec {
        CommandSpec::new("Polyline")
    }

    fn begin(&mut self) -> Step {
        self.next_step()
    }

    fn advance(&mut self, answer: &Answer) -> Step {
        match answer {
            Answer::Point(point) => self.points.push(*point),
            Answer::Keyword(keyword) if keyword == CLOSE => {
                // Reachable with too few corners only past the command line —
                // the prompt does not offer the keyword until there are three —
                // and the honest answer to a keyword the tool cannot act on is
                // to ask again, exactly as `Line` does with an answer of the
                // wrong kind. The seam is deliberately open; see `tools/mod.rs`.
                self.closed = self.can_close();
            }
            Answer::Keyword(keyword) if keyword == UNDO => {
                self.points.pop();
            }
            Answer::Keyword(_) | Answer::Number(_) => {}
        }
        self.next_step()
    }

    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        if self.points.len() < 2 {
            // Enter at the first or second prompt ends the command with nothing
            // drawn, which is Rhino's behaviour and not an error to report.
            return Ok(Effect::Nothing);
        }
        let points = std::mem::take(&mut self.points);
        let curve = match self.closed {
            true => DrawnCurve::closed_polyline(points, &workspace.tol)?,
            false => DrawnCurve::polyline(points, &workspace.tol)?,
        };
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
    use crate::model::{CurveError, Polyline as PolylineCurve};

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
        ///
        /// Aliased on import because this file's own `Polyline` is the *tool* —
        /// the only place in the crate where the two names meet, which is why
        /// `DrawnCurve`'s constructors are what tools call.
        fn only_curve(&self) -> PolylineCurve {
            assert_eq!(self.state.document.curve_count(), 1);
            let (_, curve) = self.state.document.curves().next().expect("one curve");
            let DrawnCurve::Polyline(polyline) = curve;
            polyline.clone()
        }

        fn curve_count(&self) -> usize {
            self.state.document.curve_count()
        }
    }

    fn point(x: f64, y: f64) -> Answer {
        Answer::Point(DVec3::new(x, y, 0.0))
    }

    fn keyword(word: &str) -> Answer {
        Answer::Keyword(word.to_string())
    }

    /// Pick `count` corners of a unit-ish staircase — distinct, finite, and
    /// never collinear enough to matter, since a polyline does not care.
    fn pick(tool: &mut Polyline, count: usize) {
        for i in 0..count {
            let i = i as f64;
            tool.advance(&point(i, i * i));
        }
    }

    #[test]
    fn it_answers_to_the_rhino_name() {
        let spec = Polyline::spec();
        assert_eq!(spec.name(), "Polyline");
        assert!(spec.options().is_empty());
    }

    /// The first prompt offers nothing to take back or close, and every prompt
    /// after it offers `Undo`. `Close` waits for the third corner: closing two
    /// is one segment drawn twice.
    #[test]
    fn the_keywords_appear_as_they_become_answerable() {
        let mut tool = Polyline::default();
        assert_eq!(tool.begin(), Step::Ask(Prompt::point("Start of polyline")));

        assert_eq!(
            tool.advance(&point(0.0, 0.0)),
            Step::Ask(Prompt::point("Next point of polyline").keyword(UNDO))
        );
        assert_eq!(
            tool.advance(&point(1.0, 0.0)),
            Step::Ask(Prompt::point("Next point of polyline").keyword(UNDO)),
            "two corners cannot close"
        );
        assert_eq!(
            tool.advance(&point(1.0, 1.0)),
            Step::Ask(
                Prompt::point("Next point of polyline")
                    .keyword(CLOSE)
                    .keyword(UNDO)
            )
        );
    }

    /// The tool never asks to commit while it is open, however many corners it
    /// has: only Enter — the session finishing the command — ends it.
    #[test]
    fn an_open_polyline_never_asks_to_commit() {
        let mut tool = Polyline::default();
        for _ in 0..8 {
            assert!(matches!(tool.next_step(), Step::Ask(_)));
            pick(&mut tool, 1);
        }
        assert!(matches!(tool.next_step(), Step::Ask(_)));
    }

    #[test]
    fn the_corners_picked_become_one_open_curve() {
        let mut bench = Bench::default();
        let mut tool = Polyline::default();
        pick(&mut tool, 4);

        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Model));
        let curve = bench.only_curve();
        assert!(!curve.is_closed());
        assert_eq!(curve.points().len(), 4);
        assert_eq!(curve.segment_count(), 3);
        assert_ne!(
            bench.state,
            Snapshot::default(),
            "a drawn curve IS model state since 3.5"
        );
    }

    /// `Close` ends the command itself — the one path on which this tool asks to
    /// commit — and the ring stores each corner once, the closing segment being
    /// the flag rather than a repeated point.
    #[test]
    fn close_ends_the_command_with_a_ring() {
        let mut bench = Bench::default();
        let mut tool = Polyline::default();
        pick(&mut tool, 3);
        assert_eq!(tool.advance(&keyword(CLOSE)), Step::Commit);

        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Model));
        let curve = bench.only_curve();
        assert!(curve.is_closed());
        assert_eq!(curve.points().len(), 3, "three corners, stored once each");
        assert_eq!(curve.segment_count(), 3, "and three sides");
    }

    /// `Close` with two corners is not answerable and does not end the command:
    /// the prompt does not offer it, and a caller past the command line that
    /// sends it anyway is asked again rather than handed a degenerate ring.
    #[test]
    fn close_with_two_corners_asks_again_instead_of_closing() {
        let mut bench = Bench::default();
        let mut tool = Polyline::default();
        pick(&mut tool, 2);

        assert_eq!(
            tool.advance(&keyword(CLOSE)),
            Step::Ask(Prompt::point("Next point of polyline").keyword(UNDO))
        );
        assert!(!tool.closed);
        tool.commit(&mut bench.workspace()).expect("two corners");
        assert!(!bench.only_curve().is_closed());
    }

    /// `Undo` takes back one pick, and the prompt goes back with it — including
    /// all the way to the opening prompt, which is the state the tool began in.
    #[test]
    fn undo_takes_back_one_corner_at_a_time() {
        let mut tool = Polyline::default();
        pick(&mut tool, 3);
        assert!(tool.can_close());

        assert_eq!(
            tool.advance(&keyword(UNDO)),
            Step::Ask(Prompt::point("Next point of polyline").keyword(UNDO)),
            "back below the closable count, so `Close` goes away with it"
        );
        tool.advance(&keyword(UNDO));
        assert_eq!(
            tool.advance(&keyword(UNDO)),
            Step::Ask(Prompt::point("Start of polyline"))
        );
        assert_eq!(tool, Polyline::default(), "back where it started");
    }

    /// Undo at the opening prompt has nothing to take back and must not panic —
    /// unreachable through the command line, since that prompt carries no
    /// keywords, and reachable through `ToolRunner::answer`.
    #[test]
    fn undo_with_nothing_picked_is_harmless() {
        let mut tool = Polyline::default();
        assert_eq!(
            tool.advance(&keyword(UNDO)),
            Step::Ask(Prompt::point("Start of polyline"))
        );
        assert_eq!(tool, Polyline::default());
    }

    /// Enter before there are two corners ends the command having drawn
    /// nothing, and reports `Nothing` rather than `Model` so the runner takes
    /// no record for a command that changed nothing.
    #[test]
    fn an_unfinished_polyline_draws_nothing() {
        for picks in 0..2 {
            let mut bench = Bench::default();
            let mut tool = Polyline::default();
            pick(&mut tool, picks);
            assert_eq!(
                tool.commit(&mut bench.workspace()),
                Ok(Effect::Nothing),
                "{picks} pick(s)"
            );
            assert_eq!(bench.curve_count(), 0, "{picks} pick(s)");
        }
    }

    /// A corner picked twice is refused with the pair named, by the same rule
    /// and the same band `Line` is refused at: the curve, not the tool, owns
    /// what makes a segment a segment.
    #[test]
    fn a_repeated_corner_is_refused_and_stores_nothing() {
        let mut bench = Bench::default();
        let mut tool = Polyline::default();
        tool.advance(&point(0.0, 0.0));
        tool.advance(&point(1.0, 0.0));
        tool.advance(&point(1.0, 0.0));

        assert_eq!(
            tool.commit(&mut bench.workspace()),
            Err(ToolError::Curve(CurveError::CoincidentPoints {
                at: 1,
                distance: 0.0
            }))
        );
        assert_eq!(bench.curve_count(), 0);
    }

    /// Closing a ring whose last corner is already its first is refused rather
    /// than silently dropped: the closing segment is the flag, so repeating the
    /// corner asks for a segment from a point to itself.
    #[test]
    fn closing_a_ring_that_already_ends_where_it_starts_is_refused() {
        let mut bench = Bench::default();
        let mut tool = Polyline::default();
        tool.advance(&point(0.0, 0.0));
        tool.advance(&point(1.0, 0.0));
        tool.advance(&point(1.0, 1.0));
        tool.advance(&point(0.0, 0.0));
        tool.advance(&keyword(CLOSE));

        assert_eq!(
            tool.commit(&mut bench.workspace()),
            Err(ToolError::Curve(CurveError::RingEndsWhereItStarts {
                distance: 0.0
            }))
        );
        assert_eq!(bench.curve_count(), 0);
    }

    /// An answer of the wrong kind changes nothing and re-asks — reachable only
    /// past the command line, which is the seam `3.4` answers through.
    #[test]
    fn an_answer_of_the_wrong_kind_re_asks_the_same_question() {
        let mut tool = Polyline::default();
        assert_eq!(
            tool.advance(&Answer::Number(5.0)),
            Step::Ask(Prompt::point("Start of polyline"))
        );
        assert_eq!(tool, Polyline::default(), "nothing was recorded");

        pick(&mut tool, 1);
        assert_eq!(
            tool.advance(&keyword("Rotate")),
            Step::Ask(Prompt::point("Next point of polyline").keyword(UNDO))
        );
        assert_eq!(tool.points.len(), 1);
    }
}
