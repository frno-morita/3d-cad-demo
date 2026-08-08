//! `Box` — two corners and a height, one typed element. Task `3.3`.
//!
//! Rhino's prompts and Rhino's shape: "First corner", "Other corner", "Height",
//! and the command is over. It is the shortest path to the thing `3.3` exists to
//! prove — that a drawing command mints an [`Element`](crate::model::Element)
//! with real geometry, a class, a level and a placement — because its footprint
//! needs no curve to have been drawn first.
//!
//! # The base plane is the **first** corner's
//!
//! Both corners contribute x and y; only the first contributes z. A profile has
//! to be planar (`extrude` refuses `NonPlanarProfile`), so the two corners
//! cannot each bring their own elevation, and taking the first is Rhino's answer
//! and the one that matches how the prompt reads: the first pick establishes
//! where you are drawing, the second says how big.
//!
//! **The height is a distance, not a second elevation**, so a base at `z = 3`
//! with `Height=2.5` spans 3 to 5.5 m. Negative is allowed and sweeps downwards,
//! which is what `-` in front of a storey height means to anyone who has typed
//! it; [`classify`](super::mint::classify) reads the magnitude, so a box drawn
//! downwards classes as the same thing drawn upwards.
//!
//! # What it deliberately does not have
//!
//! - **Rhino's `Diagonal`, `Vertical`, `Center` and 3Point options.** Each picks
//!   the footprint a different way and none of them changes what is minted;
//!   adding one is additive and is not what this row is for.
//! - **A base on the active `CPlane`.** The footprint is axis-aligned in world
//!   XY, which is `AGENTS.md` invariant 5's default and all a world CPlane can
//!   give. Drawing on a tilted plane is Phase 5, and the seam is
//!   [`Workspace`](super::Workspace) gaining the plane — see its docs, which name
//!   this exact case.
//! - **An alias.** `Registry::resolve` prefix-matches, so `B` reaches `Box` for
//!   as long as nothing else starts with `B`. Per D12, accepting a form later is
//!   backwards-compatible and withdrawing one is not, so the reservation is the
//!   right way round.

use super::mint::{mint_extrusion, ElementOptions};
use super::{Effect, Step, Tool, ToolError, Workspace};
use crate::command::registry::CommandSpec;
use crate::command::session::{Answer, Prompt};
use glam::DVec3;

/// Draws one rectangular prism from two base corners and a height.
///
/// The state is what has been picked, each `None` until it is, which is also the
/// whole state machine: what the tool asks next is a function of what it has, so
/// there is no mode field that could disagree with the picks. Same shape as
/// [`Line`](super::Line), deliberately.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoxTool {
    first: Option<DVec3>,
    other: Option<DVec3>,
    height: Option<f64>,
    options: ElementOptions,
}

impl BoxTool {
    /// The prompt for whichever pick is still missing.
    ///
    /// Used to open the command and to re-ask after an answer the tool cannot
    /// use, so the two cannot drift apart.
    fn next_step(&self) -> Step {
        match (self.first, self.other, self.height) {
            (None, _, _) => Step::Ask(Prompt::point("First corner of box")),
            (Some(_), None, _) => Step::Ask(Prompt::point("Other corner of base")),
            (Some(_), Some(_), None) => Step::Ask(Prompt::number("Height")),
            (Some(_), Some(_), Some(_)) => Step::Commit,
        }
    }

    /// The base rectangle, counter-clockwise from the first corner, in the first
    /// corner's plane.
    ///
    /// Winding is not this tool's problem — `extrude` normalises it — but going
    /// round rather than criss-crossing is: a ring visiting the corners in
    /// diagonal order is a bow tie, which is a self-intersection the kernel
    /// would have to catch instead of a rectangle.
    fn footprint(first: DVec3, other: DVec3) -> [DVec3; 4] {
        let z = first.z;
        [
            DVec3::new(first.x, first.y, z),
            DVec3::new(other.x, first.y, z),
            DVec3::new(other.x, other.y, z),
            DVec3::new(first.x, other.y, z),
        ]
    }
}

impl Tool for BoxTool {
    fn spec() -> CommandSpec {
        ElementOptions::declare(CommandSpec::new("Box"))
    }

    fn begin(&mut self) -> Step {
        self.next_step()
    }

    fn advance(&mut self, answer: &Answer) -> Step {
        match answer {
            Answer::Point(point) => match (self.first, self.other) {
                (None, _) => self.first = Some(*point),
                (Some(_), None) => self.other = Some(*point),
                // A point at the height prompt: the tool asked for a distance
                // and is not going to invent one from a coordinate. Re-asking is
                // what `Line` does with an answer of the wrong kind, and the
                // reason both are total over `Answer` is the seam `3.4` answers
                // through.
                (Some(_), Some(_)) => {}
            },
            Answer::Number(value) if self.first.is_some() && self.other.is_some() => {
                self.height = Some(*value);
            }
            Answer::Number(_) | Answer::Keyword(_) => {}
        }
        self.next_step()
    }

    fn set_option(&mut self, key: &str, value: Option<&str>) {
        self.options.set(key, value);
    }

    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        let (Some(first), Some(other), Some(height)) = (self.first, self.other, self.height) else {
            // Enter at any prompt ends the command with nothing built, which is
            // Rhino's behaviour and not an error to report.
            return Ok(Effect::Nothing);
        };
        mint_extrusion(
            workspace,
            &Self::footprint(first, other),
            height,
            &self.options,
        )?;
        // `Model`, not `Context`: an element is in the `Snapshot`, so the runner
        // owes this command exactly one undo record (D48).
        Ok(Effect::Model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::history::Snapshot;
    use crate::command::tools::curve::CurveStore;
    use crate::command::tools::mint::FeatureSeq;
    use crate::model::{ElementClass, Level, Placement, Provenance};

    #[derive(Debug, Default)]
    struct Bench {
        state: Snapshot,
        curves: CurveStore,
        features: FeatureSeq,
    }

    impl Bench {
        fn workspace(&mut self) -> Workspace<'_> {
            let tol = *self.state.document.tolerance();
            Workspace {
                state: &mut self.state,
                curves: &mut self.curves,
                features: &mut self.features,
                tol,
            }
        }

        /// The one element the tool minted, panicking if there is not exactly
        /// one — a test that read "the first of several" would pass while the
        /// tool built extra.
        fn only_element(&self) -> crate::model::Element {
            assert_eq!(self.state.document.element_count(), 1);
            let (_, element) = self.state.document.elements().next().expect("one element");
            element.clone()
        }

        fn volume(&self) -> f64 {
            let solid = self.only_element().solid().expect("geometry");
            self.state.topology.solid_volume(solid).expect("a solid")
        }
    }

    fn point(x: f64, y: f64, z: f64) -> Answer {
        Answer::Point(DVec3::new(x, y, z))
    }

    /// Two corners and a height, in that order.
    fn draw(tool: &mut BoxTool, first: (f64, f64, f64), other: (f64, f64, f64), height: f64) {
        tool.advance(&point(first.0, first.1, first.2));
        tool.advance(&point(other.0, other.1, other.2));
        tool.advance(&Answer::Number(height));
    }

    #[test]
    fn it_answers_to_the_rhino_name_and_declares_both_overrides() {
        let spec = BoxTool::spec();
        assert_eq!(spec.name(), "Box");
        assert_eq!(spec.options(), ["Class", "Level"]);
    }

    #[test]
    fn it_asks_for_two_corners_then_a_height() {
        let mut tool = BoxTool::default();
        assert_eq!(
            tool.begin(),
            Step::Ask(Prompt::point("First corner of box"))
        );
        assert_eq!(
            tool.advance(&point(0.0, 0.0, 0.0)),
            Step::Ask(Prompt::point("Other corner of base"))
        );
        assert_eq!(
            tool.advance(&point(5.0, 4.0, 0.0)),
            Step::Ask(Prompt::number("Height"))
        );
        assert_eq!(tool.advance(&Answer::Number(3.0)), Step::Commit);
    }

    /// The volume is the one the divergence theorem gives for the picks, which
    /// is the assertion that the footprint went round the corners rather than
    /// across them: a bow tie encloses a different volume.
    #[test]
    fn two_corners_and_a_height_become_a_solid_of_that_volume() {
        let mut bench = Bench::default();
        let mut tool = BoxTool::default();
        draw(&mut tool, (1.0, 2.0, 0.0), (6.0, 6.0, 0.0), 3.0);

        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Model));
        assert!((bench.volume() - 60.0).abs() < 1.0e-9, "{}", bench.volume());
        assert_eq!(bench.only_element().provenance(), Provenance::Authored);
    }

    /// Corners in any of the four diagonal orders describe the same box, so all
    /// four give the same volume. A footprint built by pairing the picks the
    /// wrong way round would fail for two of them.
    #[test]
    fn the_corners_may_be_picked_in_any_order() {
        for (first, other) in [
            ((0.0, 0.0, 0.0), (5.0, 4.0, 0.0)),
            ((5.0, 4.0, 0.0), (0.0, 0.0, 0.0)),
            ((5.0, 0.0, 0.0), (0.0, 4.0, 0.0)),
            ((0.0, 4.0, 0.0), (5.0, 0.0, 0.0)),
        ] {
            let mut bench = Bench::default();
            let mut tool = BoxTool::default();
            draw(&mut tool, first, other, 3.0);
            assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Model));
            assert!(
                (bench.volume() - 60.0).abs() < 1.0e-9,
                "{first:?} -> {other:?}: {}",
                bench.volume()
            );
        }
    }

    /// The base plane is the first corner's, so a second corner at another
    /// elevation does not tilt the profile — it would not be planar, and the
    /// kernel would refuse it.
    #[test]
    fn the_base_plane_is_the_first_corners() {
        let mut bench = Bench::default();
        let mut tool = BoxTool::default();
        draw(&mut tool, (0.0, 0.0, 2.0), (5.0, 4.0, 9.0), 3.0);

        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Model));
        assert!((bench.volume() - 60.0).abs() < 1.0e-9);
    }

    /// A negative height sweeps downwards and is the same box upside down: the
    /// volume is positive either way, because `solid_volume` measures a solid
    /// and not a signed sweep.
    #[test]
    fn a_negative_height_sweeps_downwards() {
        let mut bench = Bench::default();
        let mut tool = BoxTool::default();
        draw(&mut tool, (0.0, 0.0, 5.0), (5.0, 4.0, 5.0), -3.0);

        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Model));
        assert!((bench.volume() - 60.0).abs() < 1.0e-9);
    }

    /// The shape decides the class, and the two shapes the heuristic is written
    /// for are drawable with three picks.
    #[test]
    fn the_shape_picks_the_class() {
        for (other, height, class) in [
            ((5.0, 0.2, 0.0), 3.0, ElementClass::Wall),
            ((5.0, 4.0, 0.0), 0.2, ElementClass::Slab),
            ((5.0, 4.0, 0.0), 3.0, ElementClass::Generic),
        ] {
            let mut bench = Bench::default();
            let mut tool = BoxTool::default();
            draw(&mut tool, (0.0, 0.0, 0.0), other, height);
            tool.commit(&mut bench.workspace()).expect("a box");
            assert_eq!(bench.only_element().class(), class, "{other:?} x {height}");
        }
    }

    /// An option set mid-command reaches the tool and survives to commit, which
    /// is the trap `3.2` documented: reading `Session::options` back at commit
    /// would find nothing.
    #[test]
    fn an_option_set_mid_command_survives_to_commit() {
        let mut bench = Bench::default();
        let mut tool = BoxTool::default();
        tool.advance(&point(0.0, 0.0, 0.0));
        tool.set_option("Class", Some("Column"));
        tool.advance(&point(5.0, 4.0, 0.0));
        tool.advance(&Answer::Number(3.0));

        tool.commit(&mut bench.workspace()).expect("a box");
        assert_eq!(bench.only_element().class(), ElementClass::Column);
    }

    /// Enter at any prompt ends the command having built nothing — no element,
    /// no solid, and `Nothing` rather than `Model`, so the runner takes no undo
    /// record for a command that changed nothing.
    #[test]
    fn an_unfinished_box_builds_nothing() {
        for picks in 0..3 {
            let mut bench = Bench::default();
            let mut tool = BoxTool::default();
            if picks > 0 {
                tool.advance(&point(0.0, 0.0, 0.0));
            }
            if picks > 1 {
                tool.advance(&point(5.0, 4.0, 0.0));
            }
            assert_eq!(
                tool.commit(&mut bench.workspace()),
                Ok(Effect::Nothing),
                "{picks} pick(s)"
            );
            assert_eq!(bench.state, Snapshot::default(), "{picks} pick(s)");
        }
    }

    /// A base with no area is refused by the kernel, and the refusal leaves no
    /// element behind — the check that `mint_extrusion` unwinds its own solid.
    #[test]
    fn a_degenerate_base_is_refused_and_mints_nothing() {
        let mut bench = Bench::default();
        let mut tool = BoxTool::default();
        draw(&mut tool, (2.0, 2.0, 0.0), (2.0, 6.0, 0.0), 3.0);

        assert!(tool.commit(&mut bench.workspace()).is_err());
        assert_eq!(bench.state, Snapshot::default(), "nothing was minted");
    }

    /// An answer of the wrong kind changes nothing and re-asks. Reachable only
    /// past the command line, which is exactly the seam `3.4` answers through.
    #[test]
    fn an_answer_of_the_wrong_kind_re_asks_the_same_question() {
        let mut tool = BoxTool::default();
        assert_eq!(
            tool.advance(&Answer::Number(5.0)),
            Step::Ask(Prompt::point("First corner of box"))
        );
        assert_eq!(tool, BoxTool::default(), "nothing was recorded");

        tool.advance(&point(0.0, 0.0, 0.0));
        tool.advance(&point(5.0, 4.0, 0.0));
        assert_eq!(
            tool.advance(&point(1.0, 1.0, 1.0)),
            Step::Ask(Prompt::number("Height")),
            "a point is not a height"
        );
        assert_eq!(tool.height, None);
    }

    /// D49 end to end through a tool: drawn on a storey, the element carries the
    /// level and a placement that composes with it to the identity, so the solid
    /// is where it was drawn.
    #[test]
    fn a_box_drawn_on_a_storey_carries_that_storey_and_its_frame() {
        let mut bench = Bench::default();
        bench
            .state
            .document
            .add_level(Level::new("Ground", 0.0).expect("finite"));
        let first = bench
            .state
            .document
            .add_level(Level::new("First", 3.0).expect("finite"));

        let mut tool = BoxTool::default();
        draw(&mut tool, (0.0, 0.0, 3.0), (5.0, 0.2, 3.0), 3.0);
        tool.commit(&mut bench.workspace()).expect("a wall");

        let element = bench.only_element();
        assert_eq!(element.level(), Some(first));
        assert_eq!(element.class(), ElementClass::Wall);
        assert_ne!(element.placement(), Placement::identity());
        let corner = DVec3::new(0.0, 0.0, 3.0);
        assert!(
            (element.placement().to_model(corner) + DVec3::Z * 3.0 - corner).length() < 1.0e-12
        );
    }
}
