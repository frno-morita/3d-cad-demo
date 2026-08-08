//! `Line` — two points, one curve. The tool task `3.2` proves the contract
//! with, and the first of Phase 3's six.
//!
//! Rhino's prompts and Rhino's shape: "Start of line", "End of line", and the
//! command is over. What it deliberately does **not** have yet, because each is
//! a different tool's proof rather than this one's:
//!
//! - **`BothSides`, `Normal`, `Angled`** — Rhino's `Line` options. Options reach
//!   a tool through `Reply::OptionSet`, which is the seam described in the
//!   module above; adding one is additive and is not what this row is for.
//! - **An alias.** `Registry::resolve` already prefix-matches, so `L` reaches
//!   `Line` for as long as nothing else starts with `L`. Declaring the alias now
//!   would fix that answer permanently — and per D12, accepting a form later is
//!   backwards-compatible while removing one is not, so the reservation is the
//!   right way round.
//! - **A rubber band.** Nothing draws the line being dragged; that is `3.4`'s
//!   overlay work, over the seam `0.8b` settled.

use super::{Effect, Step, Tool, ToolError, Workspace};
use crate::command::registry::CommandSpec;
use crate::command::session::{Answer, Prompt};
use crate::model::DrawnCurve;
use glam::DVec3;

/// Draws one straight segment between two picked points.
///
/// The state is the two points, each `None` until picked, which is also the
/// tool's whole state machine: what it asks next is a function of which of them
/// it has, so there is no separate mode field that could disagree with them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Line {
    start: Option<DVec3>,
    end: Option<DVec3>,
}

impl Line {
    /// The prompt for whichever point is still missing.
    ///
    /// Used both to open the command and to re-ask after an answer the tool
    /// cannot use, so the two can never drift apart. With both points in hand
    /// there is nothing left to ask and the tool is ready to commit.
    fn next_step(&self) -> Step {
        match (self.start, self.end) {
            (None, _) => Step::Ask(Prompt::point("Start of line")),
            (Some(_), None) => Step::Ask(Prompt::point("End of line")),
            (Some(_), Some(_)) => Step::Commit,
        }
    }
}

impl Tool for Line {
    fn spec() -> CommandSpec {
        CommandSpec::new("Line")
    }

    fn begin(&mut self) -> Step {
        self.next_step()
    }

    fn advance(&mut self, answer: &Answer) -> Step {
        let Answer::Point(point) = answer else {
            // Unreachable through the command line: both prompts are
            // `Expect::Point` and carry no keywords, so the session refuses a
            // number or a word before it can become an answer. Re-asking rather
            // than ignoring or guessing is what keeps that true for a caller
            // that answers by some other route -- the seam is deliberately open,
            // so being total here is not defensive clutter.
            return self.next_step();
        };
        match self.start {
            None => self.start = Some(*point),
            Some(_) => self.end = Some(*point),
        }
        self.next_step()
    }

    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        let (Some(start), Some(end)) = (self.start, self.end) else {
            // Enter at either prompt ends the command with nothing drawn, which
            // is Rhino's behaviour and not an error to report.
            return Ok(Effect::Nothing);
        };
        let curve = DrawnCurve::polyline(vec![start, end], &workspace.tol)?;
        workspace.state.document.add_curve(curve);
        // `Model`, not `Context`: since `3.5` a drawn curve is a document
        // object, so it is in the `Snapshot` and the runner owes this command
        // exactly one undo record. D48 named this the moment curves moved.
        Ok(Effect::Model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::history::Snapshot;
    use crate::command::tools::mint::FeatureSeq;
    use crate::kernel::tol::Tolerance;
    use crate::model::{CurveError, Polyline};

    /// A workspace with nothing in it, and the pieces to build one. Held apart
    /// from the `Workspace` itself because that borrows all of them.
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

    fn point(x: f64, y: f64) -> Answer {
        Answer::Point(DVec3::new(x, y, 0.0))
    }

    #[test]
    fn it_answers_to_the_rhino_name() {
        let spec = Line::spec();
        assert_eq!(spec.name(), "Line");
        assert!(spec.options().is_empty());
    }

    #[test]
    fn it_asks_for_two_points_in_order() {
        let mut line = Line::default();
        assert_eq!(line.begin(), Step::Ask(Prompt::point("Start of line")));
        assert_eq!(
            line.advance(&point(0.0, 0.0)),
            Step::Ask(Prompt::point("End of line"))
        );
        assert_eq!(line.advance(&point(5.0, 0.0)), Step::Commit);
    }

    /// The curve lands in the **document**, and the effect says so: `3.5` moved
    /// it there, which is what makes the command undoable.
    #[test]
    fn two_points_become_one_document_curve() {
        let mut bench = Bench::default();
        let mut line = Line::default();
        line.advance(&point(1.0, 2.0));
        line.advance(&point(4.0, 6.0));

        assert_eq!(line.commit(&mut bench.workspace()), Ok(Effect::Model));
        assert_eq!(
            bench.only_curve().points(),
            [DVec3::new(1.0, 2.0, 0.0), DVec3::new(4.0, 6.0, 0.0)]
        );
        assert_ne!(
            bench.state,
            Snapshot::default(),
            "a drawn curve IS model state now, which is what Effect::Model reports"
        );
    }

    /// Drawing a curve touches the curve arena and nothing else: no element is
    /// minted, and no topology. The assertion that a curve is not quietly an
    /// `Element` — the design question `3.5` decided, argued in `model/curve.rs`.
    #[test]
    fn a_drawn_curve_is_not_an_element_and_has_no_geometry() {
        let mut bench = Bench::default();
        let mut line = Line::default();
        line.advance(&point(0.0, 0.0));
        line.advance(&point(5.0, 0.0));
        line.commit(&mut bench.workspace()).expect("a line");

        assert_eq!(bench.state.document.element_count(), 0);
        assert_eq!(bench.state.topology.solids().len(), 0);
        assert!(bench.state.document.validate().is_empty());
    }

    /// Enter at either prompt ends the command. Nothing is drawn, nothing is
    /// reported as an error, and — the part that matters for undo — the effect
    /// is `Nothing`, not `Context`.
    #[test]
    fn an_unfinished_line_draws_nothing() {
        for picks in 0..2 {
            let mut bench = Bench::default();
            let mut line = Line::default();
            for i in 0..picks {
                line.advance(&point(f64::from(i), 0.0));
            }
            assert_eq!(
                line.commit(&mut bench.workspace()),
                Ok(Effect::Nothing),
                "{picks} pick(s)"
            );
            assert_eq!(bench.curve_count(), 0, "{picks} pick(s)");
        }
    }

    #[test]
    fn a_zero_length_line_is_refused_and_stores_nothing() {
        let mut bench = Bench::default();
        let mut line = Line::default();
        line.advance(&point(3.0, 3.0));
        line.advance(&point(3.0, 3.0));

        assert_eq!(
            line.commit(&mut bench.workspace()),
            Err(ToolError::Curve(CurveError::CoincidentPoints {
                at: 0,
                distance: 0.0
            }))
        );
        assert_eq!(bench.curve_count(), 0);
    }

    /// The tolerance is the *document's*, not a default this module chose: a
    /// document set to a coarse tolerance refuses a line that a default-tolerance
    /// document accepts. D8 makes that the document's call, and `Workspace::tol`
    /// is how a tool receives it.
    #[test]
    fn the_refusal_band_comes_from_the_document() {
        let coarse = Tolerance::new(1.0e-2, 1.0e-9, 1.0e-1).expect("join >= linear");
        let separation = 1.0e-2;

        let mut bench = Bench::default();
        let mut line = Line::default();
        line.advance(&point(0.0, 0.0));
        line.advance(&point(separation, 0.0));
        assert_eq!(
            line.commit(&mut bench.workspace()),
            Ok(Effect::Model),
            "1 cm is a line at the default tolerance"
        );

        let mut bench = Bench::default();
        bench.state.document.set_tolerance(coarse);
        let mut line = Line::default();
        line.advance(&point(0.0, 0.0));
        line.advance(&point(separation, 0.0));
        assert!(
            line.commit(&mut bench.workspace()).is_err(),
            "and is two names for one point at a 10 cm join"
        );
    }

    /// An answer the tool did not ask for changes nothing and re-asks. Reachable
    /// only past the command line — which is precisely the seam `3.4` and a
    /// future click-to-pick use.
    #[test]
    fn an_answer_of_the_wrong_kind_re_asks_the_same_question() {
        let mut line = Line::default();
        assert_eq!(
            line.advance(&Answer::Number(5.0)),
            Step::Ask(Prompt::point("Start of line"))
        );
        assert_eq!(line, Line::default(), "nothing was recorded");

        line.advance(&point(0.0, 0.0));
        assert_eq!(
            line.advance(&Answer::Keyword("Close".to_string())),
            Step::Ask(Prompt::point("End of line"))
        );
        assert_eq!(line.end, None);
    }
}
