//! `Distance` — two points in, a readout out, nothing drawn. Task `TOOL-218`.
//!
//! The vocabulary's first **read-only query** command: the most-typed query in
//! any CAD seat, and until this row the only measurement surface was the live
//! pointer readout (`1.9`). Rhino's shape and Rhino's wording: "First point
//! for distance", "Second point for distance", and the command answers
//! distance plus the X/Y/Z deltas and is over.
//!
//! # The answer is a hand-off, not a prompt
//!
//! A tool composes its prompts in [`Tool::begin`] and [`Tool::advance`], but
//! the distance is known only at [`Tool::commit`] — and a committed command is
//! over, its prompt text cleared. The answer therefore rides
//! [`Tool::report`], the hand-off this row adds beside [`Tool::context`]: the
//! runner reads the sentence out of the tool before it drops and carries it
//! on [`Outcome::report`](runner::Outcome::report), and `settle` hands it to
//! the one channel that survives the command's end, `PromptState::error` —
//! `2.15`'s precedent, where a completed command's sentence (a refusal there,
//! a report here) is exactly what that field carries.
//!
//! **The unit suffix is composed into the sentence**, not left to the
//! `promptUnit` badge: the badge renders only at a length prompt, and this
//! command's prompts are point prompts — by the time the answer shows, the
//! command is idle. Composing against
//! [`Document::display_unit`](crate::model::Document::display_unit) at commit
//! is the same `1.7` seam [`ContourLabelTool`](contour_label::ContourLabelTool)
//! converts `Height=` through, and it cannot lag the document the way a badge
//! re-read could not either.
//!
//! # What it deliberately does not do
//!
//! - **No undo record.** Nothing is minted, drawn or written, so the effect is
//!   [`Effect::Nothing`] and the runner takes no snapshot — a query is not an
//!   undoable act, and recording one would push a snapshot identical to the
//!   last (D48's trap).
//! - **No refusal for coincident points.** Two picks in one place measure
//!   zero, which is an answer, not an error — unlike `Line`, which would have
//!   nothing to draw, this command has something to *say* either way.
//! - **Not a dimension.** A drawn dimension is a document object and a
//!   different, later row; this answers and is done.
//! - **No alias here.** The alias table is `TOOL-212`'s, in `registry.rs`,
//!   which this row does not own. `di` resolves `Distance` by unique prefix
//!   today (`Drape` and `Door` share only `d`); pinning it in
//!   `alias_plan` is one line there when a row that owns the table wants it.

use super::{Effect, Step, Tool, ToolError, Workspace};
use crate::command::registry::CommandSpec;
use crate::command::session::{Answer, Prompt};
use glam::DVec3;

/// Measures the distance and deltas between two picked points.
///
/// The state is the two points, each `None` until picked — [`Line`](super::Line)'s
/// shape, and deliberately so: what the command asks next is a function of
/// which points it has, and the two-point acquisition is the pattern the rest
/// of the read-only query family (Area, Radius, Angle) reuses.
///
/// The composed answer lives in `report` between commit and drop, which is the
/// one turn the runner needs to read it out — [`Tool::context`]'s terms, where
/// the hand-off survives exactly as long as the runner's own `commit` call.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Distance {
    first: Option<DVec3>,
    second: Option<DVec3>,
    /// The answer, composed at commit and read by the runner before the tool
    /// drops. `None` until then, and `None` forever from a run Enter ended
    /// early — which is what tells `settle` there is nothing to say.
    report: Option<String>,
}

impl Distance {
    /// The prompt for whichever point is still missing.
    ///
    /// Rhino's wording, because the command is Rhino's: a user who knows
    /// "First point for distance" should not have to learn a second phrasing.
    fn next_step(&self) -> Step {
        match (self.first, self.second) {
            (None, _) => Step::Ask(Prompt::point("First point for distance")),
            (Some(_), None) => Step::Ask(Prompt::point("Second point for distance")),
            (Some(_), Some(_)) => Step::Commit,
        }
    }
}

/// One length in the display unit, with its abbreviation: `5 m`, `3000 mm`.
///
/// Three decimals is a millimetre in metres and a micrometre in millimetres —
/// finer than any distance anyone queries — and the trim keeps the common
/// case short. The same shape `commands.rs`'s `format_length` composes for
/// the terrain report, re-stated here because that one lives in the boundary
/// crate, which a pure module cannot reach (invariant 1).
fn format_length(metres: f64, unit: crate::model::Unit) -> String {
    let value = unit.convert_from_metres(metres, 1);
    let value = if value == 0.0 { 0.0 } else { value };
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    format!("{text} {}", unit.abbreviation())
}

impl Tool for Distance {
    fn spec() -> CommandSpec {
        CommandSpec::new("Distance")
    }

    fn begin(&mut self) -> Step {
        self.next_step()
    }

    fn advance(&mut self, answer: &Answer) -> Step {
        let Answer::Point(point) = answer else {
            // Unreachable through the command line — both prompts are
            // `Expect::Point` — and re-asked rather than guessed for the
            // seam's reason at every other tool: a click, a snap and a
            // future inference engine answer through the same opening.
            return self.next_step();
        };
        match self.first {
            None => self.first = Some(*point),
            Some(_) => self.second = Some(*point),
        }
        self.next_step()
    }

    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        let (Some(first), Some(second)) = (self.first, self.second) else {
            // Enter at either prompt ends the command having asked nothing it
            // can answer — Rhino's behaviour, and not an error to report.
            return Ok(Effect::Nothing);
        };
        let delta = second - first;
        let unit = workspace.state.document.display_unit();
        self.report = Some(format!(
            "Distance: {}, dx: {}, dy: {}, dz: {}",
            format_length(delta.length(), unit),
            format_length(delta.x, unit),
            format_length(delta.y, unit),
            format_length(delta.z, unit),
        ));
        // Read-only: the document is untouched, so the runner takes no undo
        // record. The answer travels on `Tool::report`, below.
        Ok(Effect::Nothing)
    }

    fn report(&self) -> Option<&str> {
        self.report.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::history::Snapshot;
    use crate::command::tools::mint::FeatureSeq;
    use crate::model::Unit;

    /// A workspace with nothing in it, and the pieces to build one — the same
    /// bench every tool's unit tests build, kept apart from the `Workspace`
    /// itself because that borrows all of them.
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
    }

    fn point(x: f64, y: f64, z: f64) -> Answer {
        Answer::Point(DVec3::new(x, y, z))
    }

    #[test]
    fn it_answers_to_the_rhino_name() {
        let spec = Distance::spec();
        assert_eq!(spec.name(), "Distance");
        assert!(spec.options().is_empty());
    }

    #[test]
    fn it_asks_for_two_points_in_order() {
        let mut distance = Distance::default();
        assert_eq!(
            distance.begin(),
            Step::Ask(Prompt::point("First point for distance"))
        );
        assert_eq!(
            distance.advance(&point(0.0, 0.0, 0.0)),
            Step::Ask(Prompt::point("Second point for distance"))
        );
        assert_eq!(distance.advance(&point(3.0, 4.0, 0.0)), Step::Commit);
    }

    /// The answer is distance plus the three deltas, in the document's display
    /// unit, composed at commit — and the effect is `Nothing`, because a query
    /// writes nothing an undo record could hold.
    #[test]
    fn two_points_become_a_readout_and_no_undo_record() {
        let mut bench = Bench::default();
        let mut distance = Distance::default();
        distance.advance(&point(1.0, 1.0, 0.0));
        distance.advance(&point(4.0, 5.0, 12.0));

        assert_eq!(distance.commit(&mut bench.workspace()), Ok(Effect::Nothing));
        assert_eq!(
            distance.report(),
            Some("Distance: 13 m, dx: 3 m, dy: 4 m, dz: 12 m")
        );
        assert_eq!(
            bench.state,
            Snapshot::default(),
            "a query leaves the document exactly as it found it"
        );
    }

    /// The unit is the **document's**, not a default this module chose — the
    /// `1.7` seam: a millimetre document hears millimetre answers.
    #[test]
    fn the_unit_comes_from_the_document() {
        let mut bench = Bench::default();
        bench.state.document.set_display_unit(Unit::Millimetre);
        let mut distance = Distance::default();
        distance.advance(&point(0.0, 0.0, 0.0));
        distance.advance(&point(3.0, 4.0, 0.0));

        assert_eq!(distance.commit(&mut bench.workspace()), Ok(Effect::Nothing));
        assert_eq!(
            distance.report(),
            Some("Distance: 5000 mm, dx: 3000 mm, dy: 4000 mm, dz: 0 mm")
        );
    }

    /// Two picks in one place measure zero, and zero is an answer — this
    /// command's whole difference from `Line`, which refuses the same pair
    /// because it would have nothing to draw.
    #[test]
    fn coincident_points_are_an_answer_not_a_refusal() {
        let mut bench = Bench::default();
        let mut distance = Distance::default();
        distance.advance(&point(2.0, 2.0, 1.0));
        distance.advance(&point(2.0, 2.0, 1.0));

        assert_eq!(distance.commit(&mut bench.workspace()), Ok(Effect::Nothing));
        assert_eq!(
            distance.report(),
            Some("Distance: 0 m, dx: 0 m, dy: 0 m, dz: 0 m")
        );
    }

    /// Enter at either prompt ends the command with nothing measured and
    /// nothing said: `report` stays `None`, which is what tells the settle
    /// half there is no sentence owed.
    #[test]
    fn an_unfinished_query_says_nothing() {
        for picks in 0..2 {
            let mut bench = Bench::default();
            let mut distance = Distance::default();
            for i in 0..picks {
                distance.advance(&point(f64::from(i), 0.0, 0.0));
            }
            assert_eq!(
                distance.commit(&mut bench.workspace()),
                Ok(Effect::Nothing),
                "{picks} pick(s)"
            );
            assert_eq!(distance.report(), None, "{picks} pick(s)");
        }
    }

    /// An answer the tool did not ask for changes nothing and re-asks — the
    /// seam's rule, total over `Answer` for the route a click arrives by.
    #[test]
    fn an_answer_of_the_wrong_kind_re_asks_the_same_question() {
        let mut distance = Distance::default();
        assert_eq!(
            distance.advance(&Answer::Number(5.0)),
            Step::Ask(Prompt::point("First point for distance"))
        );
        assert_eq!(distance, Distance::default(), "nothing was recorded");

        distance.advance(&point(0.0, 0.0, 0.0));
        assert_eq!(
            distance.advance(&Answer::Keyword("Close".to_string())),
            Step::Ask(Prompt::point("Second point for distance"))
        );
        assert_eq!(distance.second, None);
    }
}
