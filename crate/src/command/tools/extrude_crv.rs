//! `ExtrudeCrv` — a drawn curve becomes a typed element. Task `3.3`.
//!
//! The command that closes `3.2`'s loop: `Line` puts a
//! [`DrawnCurve`](crate::model::DrawnCurve) in the document, and this takes one
//! out and mints an [`Element`](crate::model::Element) from it. Between them
//! they are the whole of "draw something, make it a thing", which is what Phase
//! 3 is for — and since `3.5` they are also **the boundary between the two
//! kinds of thing the document holds**: a curve is authored geometry with no
//! semantics, and running it through the kernel is what produces a building
//! element.
//!
//! # Which curve: the last one drawn
//!
//! Rhino asks you to *select* curves. Aurora has no selection yet — picking is
//! `3.4`'s row and `3.0`'s snaps feed it — so this extrudes **the most recently
//! drawn curve**, which is the one the user is looking at and the only choice
//! that needs no machinery that does not exist. It is stated in the prompt for
//! that reason rather than left to be discovered.
//!
//! Two consequences worth naming:
//!
//! - **The curve is not consumed.** Extruding twice with different heights gives
//!   two elements from one curve, which is useful and matches Rhino, where
//!   `ExtrudeCrv` leaves the curve behind. It is also what
//!   [`Document::curves`](crate::model::Document::curves) can promise: nothing
//!   removes a curve yet, so "the last one" is well defined, and the day
//!   deletion arrives this tool needs a selection rather than a convention.
//! - **A curve is closed by the profile, not by the tool.**
//!   [`Profile::polygon`](crate::kernel::ops::extrude::Profile::polygon) closes
//!   each ring from its last point back to its first, so an open polyline
//!   extrudes as though it had been closed — and a two-point `Line` correctly
//!   fails [`ExtrudeError::RingTooShort`](crate::kernel::ops::extrude::ExtrudeError::RingTooShort)
//!   rather than silently sweeping a sliver with no thickness.
//!
//! **D12 — the extension is selection.** When `3.4` can hand over a picked
//! object, this tool gains a way to be told *which* curve; the rule here becomes
//! the default for "nothing selected", which is what Rhino does too. That is a
//! new field and a new prompt, and it does not disturb what is written here.
//!
//! # The sweep is vertical, and that is `AGENTS.md` invariant 5
//!
//! "Footprints in XY, extruded along +Z." A distance, not a direction: Rhino's
//! `Direction` option and its normal-following default both need a frame this
//! module does not have until Phase 5 gives it the active `CPlane`. Negative
//! sweeps downwards.

use super::mint::{mint_extrusion, ElementOptions};
use super::{Effect, Step, Tool, ToolError, Workspace};
use crate::command::registry::CommandSpec;
use crate::command::session::{Answer, Prompt};
use crate::model::DrawnCurve;

/// Sweeps the last drawn curve vertically into one typed element.
///
/// One question, so the state is one field. The options ride alongside because
/// they are set, not asked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExtrudeCrv {
    distance: Option<f64>,
    options: ElementOptions,
}

impl ExtrudeCrv {
    fn next_step(&self) -> Step {
        match self.distance {
            None => Step::Ask(Prompt::number(
                "Extrusion distance for the last curve drawn",
            )),
            Some(_) => Step::Commit,
        }
    }
}

impl Tool for ExtrudeCrv {
    fn spec() -> CommandSpec {
        ElementOptions::declare(CommandSpec::new("ExtrudeCrv"))
    }

    fn begin(&mut self) -> Step {
        self.next_step()
    }

    fn advance(&mut self, answer: &Answer) -> Step {
        if let Answer::Number(value) = answer {
            self.distance = Some(*value);
        }
        self.next_step()
    }

    fn set_option(&mut self, key: &str, value: Option<&str>) {
        self.options.set(key, value);
    }

    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        let Some(distance) = self.distance else {
            // Enter at the prompt ends the command with nothing built.
            return Ok(Effect::Nothing);
        };
        // Slot order is insertion order and nothing removes a curve yet, so the
        // last entry is the last curve drawn. Cloned rather than borrowed
        // because `mint_extrusion` takes the workspace mutably and the document
        // is part of it; a polyline's corners are a handful of points.
        //
        // The `match` is the enum earning its keep: an `Arc` variant would land
        // here as a compile error, which is the right outcome — `extrude`
        // refuses a curved profile edge, so this tool would have to chord one
        // or refuse it, and neither is something to guess silently.
        let (_, curve) = workspace
            .state
            .document
            .curves()
            .last()
            .ok_or(ToolError::NoCurveDrawn)?;
        let DrawnCurve::Polyline(polyline) = curve;
        let footprint = polyline.points().to_vec();
        mint_extrusion(workspace, &footprint, distance, &self.options)?;
        Ok(Effect::Model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::history::Snapshot;
    use crate::command::tools::mint::FeatureSeq;
    use crate::model::{Element, ElementClass};
    use glam::DVec3;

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

        /// Draw a curve through `points`, the way `Line` would.
        fn draw(&mut self, points: &[DVec3]) {
            let tol = *self.state.document.tolerance();
            let curve = DrawnCurve::polyline(points.to_vec(), &tol).expect("a curve");
            self.state.document.add_curve(curve);
        }

        fn only_element(&self) -> Element {
            assert_eq!(self.state.document.element_count(), 1);
            let (_, element) = self.state.document.elements().next().expect("one element");
            element.clone()
        }

        fn volume(&self) -> f64 {
            let solid = self.only_element().solid().expect("geometry");
            self.state.topology.solid_volume(solid).expect("a solid")
        }
    }

    /// An L-plan: the shape `GATE` measured the kernel with, and a footprint no
    /// bounding box describes.
    fn l_plan(z: f64) -> Vec<DVec3> {
        [
            (0.0, 0.0),
            (6.0, 0.0),
            (6.0, 2.0),
            (2.0, 2.0),
            (2.0, 5.0),
            (0.0, 5.0),
        ]
        .into_iter()
        .map(|(x, y)| DVec3::new(x, y, z))
        .collect()
    }

    #[test]
    fn it_answers_to_the_rhino_name_and_declares_both_overrides() {
        let spec = ExtrudeCrv::spec();
        assert_eq!(spec.name(), "ExtrudeCrv");
        assert_eq!(spec.options(), ["Class", "Level"]);
    }

    #[test]
    fn it_asks_once_and_commits() {
        let mut tool = ExtrudeCrv::default();
        assert!(matches!(tool.begin(), Step::Ask(_)));
        assert_eq!(tool.advance(&Answer::Number(3.0)), Step::Commit);
    }

    /// The L-plan's area is 18 m2 — a 6 x 2 leg plus a 2 x 3 leg above it — so a
    /// 3 m sweep is 54 m3. The volume comes out of the divergence theorem via
    /// `solid_volume`, not out of this test's arithmetic repeated in the kernel.
    #[test]
    fn the_last_drawn_curve_becomes_a_solid_of_its_swept_volume() {
        let mut bench = Bench::default();
        bench.draw(&l_plan(0.0));

        let mut tool = ExtrudeCrv::default();
        tool.advance(&Answer::Number(3.0));
        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Model));
        assert!((bench.volume() - 54.0).abs() < 1.0e-9, "{}", bench.volume());
    }

    /// "The last one drawn" is a promise the store's ordering has to keep: draw
    /// two, and the second is the one that gets swept.
    #[test]
    fn the_last_curve_drawn_is_the_one_extruded() {
        let mut bench = Bench::default();
        bench.draw(&l_plan(0.0));
        bench.draw(&[
            DVec3::ZERO,
            DVec3::new(2.0, 0.0, 0.0),
            DVec3::new(2.0, 2.0, 0.0),
            DVec3::new(0.0, 2.0, 0.0),
        ]);

        let mut tool = ExtrudeCrv::default();
        tool.advance(&Answer::Number(1.0));
        tool.commit(&mut bench.workspace()).expect("a square");
        assert!(
            (bench.volume() - 4.0).abs() < 1.0e-9,
            "the 2 x 2, not the L"
        );
    }

    /// The curve stays in the document, so a second `ExtrudeCrv` extrudes it
    /// again. Two elements, one curve.
    #[test]
    fn extruding_does_not_consume_the_curve() {
        let mut bench = Bench::default();
        bench.draw(&l_plan(0.0));

        for distance in [3.0, 1.0] {
            let mut tool = ExtrudeCrv::default();
            tool.advance(&Answer::Number(distance));
            tool.commit(&mut bench.workspace()).expect("the L sweeps");
        }
        assert_eq!(bench.state.document.curve_count(), 1);
        assert_eq!(bench.state.document.element_count(), 2);
    }

    /// With nothing drawn there is nothing to extrude, and the refusal says so
    /// rather than reporting a geometric failure the user cannot connect to what
    /// they did.
    #[test]
    fn with_nothing_drawn_the_command_refuses_and_says_why() {
        let mut bench = Bench::default();
        let mut tool = ExtrudeCrv::default();
        tool.advance(&Answer::Number(3.0));

        assert_eq!(
            tool.commit(&mut bench.workspace()),
            Err(ToolError::NoCurveDrawn)
        );
        assert_eq!(bench.state, Snapshot::default());
    }

    /// A two-point line is a ring of two edges, which bounds nothing. It must
    /// fail as a *ring*, not sweep a sliver: `Profile::polygon` closes the ring,
    /// so the failure has to come from the kernel counting its edges.
    #[test]
    fn a_two_point_line_is_not_a_profile() {
        let mut bench = Bench::default();
        bench.draw(&[DVec3::ZERO, DVec3::new(5.0, 0.0, 0.0)]);

        let before = bench.state.clone();
        let mut tool = ExtrudeCrv::default();
        tool.advance(&Answer::Number(3.0));
        let error = tool.commit(&mut bench.workspace()).expect_err("two edges");
        assert!(matches!(error, ToolError::Extrude(_)), "{error}");
        assert_eq!(
            bench.state, before,
            "nothing was minted, and the curve stayed"
        );
    }

    /// An open polyline is closed by the profile, so three picks are enough for
    /// a triangle: 0.5 * 4 * 3 * 2 = 12 m3.
    #[test]
    fn an_open_polyline_is_closed_by_the_profile() {
        let mut bench = Bench::default();
        bench.draw(&[
            DVec3::ZERO,
            DVec3::new(4.0, 0.0, 0.0),
            DVec3::new(0.0, 3.0, 0.0),
        ]);

        let mut tool = ExtrudeCrv::default();
        tool.advance(&Answer::Number(2.0));
        tool.commit(&mut bench.workspace()).expect("a triangle");
        assert!((bench.volume() - 12.0).abs() < 1.0e-9, "{}", bench.volume());
    }

    #[test]
    fn enter_at_the_prompt_builds_nothing() {
        let mut bench = Bench::default();
        bench.draw(&l_plan(0.0));

        let before = bench.state.clone();
        let mut tool = ExtrudeCrv::default();
        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Nothing));
        assert_eq!(
            bench.state, before,
            "the curve is untouched, and nothing built"
        );
    }

    #[test]
    fn the_class_override_reaches_the_minted_element() {
        let mut bench = Bench::default();
        bench.draw(&l_plan(0.0));

        let mut tool = ExtrudeCrv::default();
        tool.set_option("Class", Some("Roof"));
        tool.advance(&Answer::Number(0.2));
        tool.commit(&mut bench.workspace()).expect("the L sweeps");
        assert_eq!(bench.only_element().class(), ElementClass::Roof);
    }

    /// An answer of the wrong kind re-asks rather than guessing a distance from
    /// a point — the seam `3.4` answers through, again.
    #[test]
    fn an_answer_of_the_wrong_kind_re_asks() {
        let mut tool = ExtrudeCrv::default();
        assert!(matches!(
            tool.advance(&Answer::Point(DVec3::new(1.0, 2.0, 3.0))),
            Step::Ask(_)
        ));
        assert_eq!(tool.distance, None);
    }
}
