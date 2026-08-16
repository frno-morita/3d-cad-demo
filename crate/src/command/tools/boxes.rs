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
//!
//! # `Parametric=` — the box that answers to its numbers (TOOL-155)
//!
//! With `Parametric=Yes` the minted element is
//! [`Provenance::Derived`](crate::model::Provenance::Derived) instead of
//! `Authored`: the footprint is kept in the document as a closed drawn curve,
//! the element carries the [`Recipe`](crate::model::Recipe) that re-sweeps it,
//! and an ObjectPanel edit re-sweeps it under the same `ElementId` — the
//! parametric half the authored path reserves. The default is `No`, under which
//! the tool mints through [`mint_extrusion`] exactly as before: same arenas,
//! same undo shape, and a document that never names the option is bit-identical
//! to one drawn before the option existed.
//!
//! Two carriers are spent on the derived path, deliberately:
//!
//! - **A drawn curve.** `7.0`'s only [`ProfileSource`] names one, and the
//!   alternative — a variant for a profile no curve was drawn for — is the
//!   extension `element.rs` itself reserves beside it. Spending a curve today
//!   leaves that variant additive; skipping the curve would make it
//!   prerequisite. The curve stays in the document, which is where `7.2`'s
//!   codec finds it and where the recipe's profile resolves: the
//!   [`MissingCurve`](crate::model::RegenError::MissingCurve) a spent carrier
//!   would invite is the refusal this path never takes, because the profile
//!   it needs is the one the document still holds.
//! - **A second [`FeatureId`]**, issued before the extrusion's own: the recipe
//!   records it so every rebuild re-derives the same persistent names, while
//!   the curve mint's extrusion — the solid the element is born holding —
//!   derives its names from the issuer's next id, exactly as the authored path
//!   does. The recipe's id is never extruded under, so nothing collides, and
//!   the first `replace_recipe` rebuild *re*-derives the names the
//!   [`NameIndex`](crate::kernel::topo::NameIndex) resolves — the same
//!   re-resolution a persisted derived element makes after a reload (`7.2`
//!   stores the recipe and no solid).
//!
//! The sweep parameter the panel edits is the recipe vector's z. The recipe is
//! built from the tool's own picks, so it always sweeps straight along Z; an
//! out-of-plane sweep is `extrude`'s reserved extension (the leaning wall), not
//! a box, and a vector stored but never minted is inert either way.

use super::mint::{mint_extrusion, ElementOptions};
use super::{Effect, Step, Tool, ToolError, Workspace};
use crate::command::registry::CommandSpec;
use crate::command::session::{Answer, Prompt};
use crate::model::{DrawnCurve, ProfileSource, Recipe};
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
    parametric: Option<bool>,
}

impl BoxTool {
    /// The canonical name of the parametric-minting option.
    pub const PARAMETRIC: &'static str = "Parametric";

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

    /// The base rectangle, in the first corner's plane.
    ///
    /// A box's base *is* an axis-aligned rectangle, so the ring comes from
    /// [`rectangle::axis_aligned`](super::rectangle::axis_aligned) rather than
    /// from a second copy of it here (`3.6`): that is where the reason it goes
    /// round rather than across is written down, and one copy is what stops one
    /// tool getting the winding right while another gets it wrong.
    fn footprint(first: DVec3, other: DVec3) -> [DVec3; 4] {
        super::rectangle::axis_aligned(first, other)
    }

    /// Mint the derived twin: the footprint as a closed drawn curve, the
    /// element through [`Document::add_derived_element`] carrying the recipe
    /// that re-sweeps it, and the element born holding the solid the recipe
    /// describes. See the module header for the two carriers this spends.
    ///
    /// The pieces are built in the order the refusals compose: the class is
    /// resolved **before** anything is minted, exactly as [`mint_extrusion`]
    /// does, so a typo in `Class=` leaves no curve behind; the extrusion
    /// reuses [`mint_extrusion`], so the authored and derived paths share one
    /// extrusion, one validation, one class heuristic and one placement rule —
    /// the derived element's level and placement read what the picks gave,
    /// which is what keeps a re-sweep in the same model space the authored box
    /// occupies.
    fn commit_parametric(
        &mut self,
        workspace: &mut Workspace<'_>,
        first: DVec3,
        other: DVec3,
        height: f64,
    ) -> Result<(), ToolError> {
        let footprint = Self::footprint(first, other);
        // Resolved before anything is minted, for `mint_extrusion`'s reason:
        // an option that names nothing must not leave an orphan curve. The
        // level resolves off the same reads the mint re-asks below, so the
        // derived element lands on the storey the picks chose exactly as the
        // authored one would.
        let class = self
            .options
            .resolve_class()?
            .unwrap_or_else(|| super::mint::classify(&footprint, height));
        let level = self.options.resolve_level(
            &workspace.state.document,
            super::mint::base_elevation(&footprint, height),
        )?;

        // The recipe's feature first: it is recorded, never extruded under,
        // and the mint below takes the issuer's next id — so the recipe's
        // names and the born solid's names are two derivations, and the
        // rebuild that swaps the solid is the swap the header describes. The
        // curve stays in the document, for the reason the header gives: the
        // recipe's profile resolves against this arena, and `7.2`'s codec
        // round-trips a recipe-held curve exactly as it round-trips a drawn
        // one.
        let recipe_feature = workspace.features.issue();
        let curve = DrawnCurve::closed_polyline(footprint.to_vec(), &workspace.tol)?;
        let document = &mut workspace.state.document;
        let recipe = Recipe::extrusion(
            recipe_feature,
            ProfileSource::Curve {
                outer: document.add_curve(curve),
            },
            DVec3::Z * height,
        );
        let id = document.add_derived_element(class, recipe);
        workspace.state.document.assign_level(id, level);

        // Born holding the solid, for the reason the header gives: a derived
        // element is born with none, and a parametric box that appeared at its
        // first edit is not the command the user ran. `mint_extrusion` hands
        // its mint to `add_element`, which must not stay, and which is exactly
        // the call `remove_element` can remove; its solid survives the removal
        // because the derived element takes it over first, through the same
        // door `regen::rebuild` writes an adopted solid through. The twin's
        // options carry `Class=` and `Name=` only (`forward`'s contract): the
        // level is the one resolved above — applied to the derived element
        // directly — and a forwarded `Level=` would both re-resolve what is
        // already read and turn a bare `Level=` into the twin's placement,
        // which is the derived element's to keep.
        let mut twin_options = ElementOptions::default();
        self.options.forward(&mut twin_options);
        let twin = mint_extrusion(workspace, &footprint, height, &twin_options)?;
        let (solid, placement, name) = workspace
            .state
            .document
            .element(twin)
            .map(|twin| {
                (
                    twin.solid().expect("mint_extrusion wired one"),
                    twin.placement(),
                    twin.name().map(str::to_string),
                )
            })
            .expect("the twin was minted this call");
        let adopted = workspace
            .state
            .document
            .element_mut(id)
            .is_some_and(|element| {
                element.set_placement(placement);
                // The name is adopted, not forwarded into the recipe: a name
                // is document data and the recipe is geometry (the brief's
                // boundary), so it takes the same door the placement takes —
                // written on the derived element before the twin it was
                // minted on is removed. A rebuild re-derives geometry only,
                // so this is the one write a typed `Name=` ever gets.
                element.set_name(name);
                element.set_derived_solid(solid)
            });
        debug_assert!(adopted, "the element was minted derived one call above");
        workspace.state.document.remove_element(twin);
        Ok(())
    }
}

impl Tool for BoxTool {
    fn spec() -> CommandSpec {
        ElementOptions::declare(CommandSpec::new("Box")).option(Self::PARAMETRIC)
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
        // Captured beside the shared three rather than inside them, because it
        // is this tool's own: `ElementOptions` deliberately ignores what it
        // does not own. Read at commit, so a run that sets it twice takes the
        // last answer — the registry's rule for every option. A bare
        // `Parametric=` declines an earlier `Yes`, and anything that is not
        // `Yes` keeps the default: the authored path is the one nothing can
        // observe a difference through, so it is what an unmatched word lands
        // on — and the room D12 asks to leave is `Yes` gaining a spelling,
        // which is additive.
        if key.eq_ignore_ascii_case(Self::PARAMETRIC) {
            self.parametric = Some(matches!(value, Some(word) if word.eq_ignore_ascii_case("yes")));
            return;
        }
        self.options.set(key, value);
    }

    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        let (Some(first), Some(other), Some(height)) = (self.first, self.other, self.height) else {
            // Enter at any prompt ends the command with nothing built, which is
            // Rhino's behaviour and not an error to report.
            return Ok(Effect::Nothing);
        };
        if self.parametric.unwrap_or(false) {
            self.commit_parametric(workspace, first, other, height)?;
            // `Model`, as below: a derived mint is still a `Snapshot` change,
            // so the runner owes this command exactly one undo record.
            return Ok(Effect::Model);
        }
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
    use crate::command::tools::mint::FeatureSeq;
    use crate::model::{ElementClass, Level, Placement, Provenance};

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
    fn it_answers_to_the_rhino_name_and_declares_all_four_overrides() {
        let spec = BoxTool::spec();
        assert_eq!(spec.name(), "Box");
        assert_eq!(spec.options(), ["Class", "Level", "Name", "Parametric"]);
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

    // ---- TOOL-155: `Parametric=` ------------------------------------------

    /// A parametric box is the same box, and something more: same volume, same
    /// class, same level rule, same placement — and `Derived`, carrying the
    /// recipe that re-sweeps it, born holding the solid the picks describe.
    #[test]
    fn a_parametric_box_mints_derived_with_the_recipe_and_the_solid() {
        let mut bench = Bench::default();
        let mut tool = BoxTool::default();
        tool.set_option("Parametric", Some("Yes"));
        draw(&mut tool, (1.0, 2.0, 0.0), (6.0, 6.0, 0.0), 3.0);

        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Model));
        assert!((bench.volume() - 60.0).abs() < 1.0e-9, "{}", bench.volume());

        let element = bench.only_element();
        assert_eq!(element.provenance(), Provenance::Derived);
        let recipe = element.recipe().expect("a parametric mint carries one");
        assert_eq!(recipe.sweep(), DVec3::Z * 3.0);
        assert_eq!(bench.state.document.element_count(), 1, "no authored twin");
    }

    /// The carrier stays: the curve the recipe names is in the document —
    /// where `7.2`'s codec finds it, where the recipe's profile resolves
    /// against, and where `7.0`'s curves arena was always the store. The
    /// profile resolves to the picks' rectangle, re-swept by the recipe's own
    /// z.
    #[test]
    fn a_parametric_box_keeps_its_curve_and_resolves_its_profile() {
        let mut bench = Bench::default();
        let mut tool = BoxTool::default();
        tool.set_option("Parametric", Some("Yes"));
        draw(&mut tool, (0.0, 0.0, 0.0), (5.0, 4.0, 0.0), 3.0);
        tool.commit(&mut bench.workspace()).expect("a box");

        assert_eq!(
            bench.state.document.curve_count(),
            1,
            "the recipe's profile"
        );
        let element = bench.only_element();
        let ProfileSource::Curve { outer } = element.recipe().expect("minted").profile();
        let profile = crate::model::regen::profile_of(
            &bench.state.document,
            element.recipe().expect("minted").profile(),
        );
        assert!(profile.is_ok(), "the recipe resolves: {profile:?}");
        assert!(
            bench.state.document.curve(outer).is_some(),
            "the curve is in the document"
        );
    }

    /// The first edit is the wedge the row exists for: re-sweep the same picks
    /// taller, and the element's own id holds while the solid rebuilds — one
    /// `replace_recipe`, one undo record, and the names the new solid carries
    /// re-resolve through the recipe's feature.
    #[test]
    fn a_parametric_box_rebuilds_under_its_own_id_when_the_height_moves() {
        let mut bench = Bench::default();
        let mut tool = BoxTool::default();
        tool.set_option("Parametric", Some("Yes"));
        draw(&mut tool, (0.0, 0.0, 0.0), (5.0, 4.0, 0.0), 3.0);
        tool.commit(&mut bench.workspace()).expect("a box");

        let (id, _) = bench.state.document.elements().next().expect("one element");
        let before = bench.state.document.element(id).expect("live").clone();
        let mut edited = before.recipe().expect("minted").clone();
        edited = Recipe::extrusion(edited.feature(), edited.profile(), DVec3::Z * 5.0);

        let rebuilt = bench
            .state
            .document
            .replace_recipe(id, edited, &mut bench.state.topology);
        assert!(matches!(rebuilt, Some(Ok(_))), "{rebuilt:?}");

        let after = bench.state.document.element(id).expect("still live");
        assert_eq!(after.provenance(), Provenance::Derived);
        assert_eq!(after.name(), before.name());
        assert_eq!(after.level(), before.level());
        assert_eq!(after.class(), before.class());
        assert_ne!(after.solid(), before.solid(), "the geometry was rebuilt");
        assert!(
            (bench.volume() - 100.0).abs() < 1.0e-9,
            "{}",
            bench.volume()
        );
        assert_eq!(bench.state.document.element_count(), 1);

        // The names the new solid carries re-resolve through the recipe's
        // feature: the `FeatureId` the recipe was minted with is constant
        // across the rebuild, so a `PersistentName` derived from it resolves
        // on the new solid exactly as `regen`'s own suite asserts for its
        // rebuilds — the property the parametric edit is *for*, asserted from
        // the panel's path.
        let feature = after.recipe().expect("still minted").feature();
        let index = crate::kernel::topo::NameIndex::build(&bench.state.topology);
        let body = crate::kernel::topo::id::PersistentName::new(
            feature,
            crate::kernel::topo::id::NameRole::Body,
        );
        assert_eq!(index.solid(body), after.solid());
        assert!(
            index.collisions().is_empty(),
            "one feature, one live solid: {:?}",
            index.collisions()
        );
    }

    /// `7.3`'s guarantee, asserted from the panel's path: an edit the rebuild
    /// refuses — a sweep too short to extrude — leaves the element with
    /// **both** the geometry and the recipe it had, byte-for-byte. A
    /// parametric box whose height is edited into something illegal gets a
    /// refusal, not a half-applied edit.
    #[test]
    fn a_refused_parametric_edit_restores_the_old_recipe_byte_for_byte() {
        let mut bench = Bench::default();
        let mut tool = BoxTool::default();
        tool.set_option("Parametric", Some("Yes"));
        draw(&mut tool, (0.0, 0.0, 0.0), (5.0, 4.0, 0.0), 3.0);
        tool.commit(&mut bench.workspace()).expect("a box");

        let (id, _) = bench.state.document.elements().next().expect("one element");
        let before = bench.state.document.element(id).expect("live").clone();
        // A degenerate sweep: shorter than the tolerance at which two points
        // are one point, so `extrude` refuses it.
        let degenerate = Recipe::extrusion(
            before.recipe().expect("minted").feature(),
            before.recipe().expect("minted").profile(),
            DVec3::ZERO,
        );

        let refused =
            bench
                .state
                .document
                .replace_recipe(id, degenerate, &mut bench.state.topology);
        assert!(matches!(refused, Some(Err(_))), "{refused:?}");

        let after = bench.state.document.element(id).expect("still live");
        assert_eq!(after.recipe(), before.recipe(), "the recipe is restored");
        assert_eq!(after.solid(), before.solid(), "the geometry is kept");
        assert!((bench.volume() - 60.0).abs() < 1.0e-9, "{}", bench.volume());
    }

    /// The boundary's `NotDerived`, asserted from the panel's path: an
    /// authored element asked for its recipe reports `NotDerived`, not a
    /// panic — the answer the chrome's `recipeOf` maps to `null`.
    #[test]
    fn an_authored_box_reports_not_derived_for_a_recipe_edit() {
        let mut bench = Bench::default();
        let mut tool = BoxTool::default();
        draw(&mut tool, (0.0, 0.0, 0.0), (5.0, 4.0, 0.0), 3.0);
        tool.commit(&mut bench.workspace()).expect("a box");

        let (id, _) = bench.state.document.elements().next().expect("one element");
        let recipe = Recipe::extrusion(
            crate::kernel::topo::id::FeatureId::new(99),
            // The profile is never resolved: the provenance check precedes it.
            bench
                .state
                .document
                .element(id)
                .expect("live")
                .recipe()
                .map(Recipe::profile)
                .unwrap_or_else(|| {
                    // An authored element has no recipe; a dummy curve source
                    // stands in, and the refusal must precede resolving it.
                    let curve = DrawnCurve::closed_polyline(
                        vec![DVec3::ZERO, DVec3::X, DVec3::new(1.0, 1.0, 0.0)],
                        bench.state.document.tolerance(),
                    )
                    .expect("a triangle");
                    ProfileSource::Curve {
                        outer: bench.state.document.add_curve(curve),
                    }
                }),
            DVec3::Z * 5.0,
        );

        let outcome = bench
            .state
            .document
            .replace_recipe(id, recipe, &mut bench.state.topology);
        assert_eq!(
            outcome,
            Some(Err(crate::model::RegenError::NotDerived)),
            "{outcome:?}"
        );
    }

    /// The authored path is bit-identical when the option is not `Yes`: same
    /// arenas, same provenance, same everything — including for `Parametric=No`,
    /// a bare `Parametric=`, and a word the option does not know, which all land
    /// on the default because that is the path nothing can observe a difference
    /// through.
    #[test]
    fn without_yes_the_mint_is_the_authored_path_bit_identical() {
        for set in [
            None,
            Some(("Parametric", None)),
            Some(("Parametric", Some("No"))),
            Some(("Parametric", Some("Maybe"))),
        ] {
            let mut bench = Bench::default();
            let mut tool = BoxTool::default();
            if let Some((key, value)) = set {
                tool.set_option(key, value);
            }
            draw(&mut tool, (1.0, 2.0, 0.0), (6.0, 6.0, 0.0), 3.0);
            assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Model));

            let element = bench.only_element();
            assert_eq!(element.provenance(), Provenance::Authored, "{set:?}");
            assert_eq!(element.recipe(), None, "{set:?}");
            assert!((bench.volume() - 60.0).abs() < 1.0e-9, "{set:?}");
            assert_eq!(bench.state.document.curve_count(), 0, "{set:?}");
        }
    }

    /// `Parametric=` composes with the overrides it shares the tool with: a
    /// `Class=` still decides the class, and a `Level=` still decides the
    /// storey — the derived path honours both because it reads them through
    /// the same `ElementOptions` the authored mint does.
    #[test]
    fn parametric_composes_with_class_and_level() {
        let mut bench = Bench::default();
        let first = bench
            .state
            .document
            .add_level(Level::new("First", 3.0).expect("finite"));

        let mut tool = BoxTool::default();
        tool.set_option("Class", Some("Column"));
        tool.set_option("Level", Some("First"));
        tool.set_option("Parametric", Some("Yes"));
        draw(&mut tool, (0.0, 0.0, 3.0), (0.4, 0.4, 3.0), 2.8);
        tool.commit(&mut bench.workspace()).expect("a column");

        let element = bench.only_element();
        assert_eq!(element.provenance(), Provenance::Derived);
        assert_eq!(element.class(), ElementClass::Column);
        assert_eq!(element.level(), Some(first));
        assert_eq!(
            element.placement(),
            super::super::mint::placement_on(&bench.state.document, Some(first)),
            "the D49 frame of the level it is on"
        );
    }

    /// A typed `Name=` survives the twin swap: the derived element — not the
    /// authored twin the name was forwarded to — carries it, before the twin
    /// is removed and after a rebuild (which re-derives geometry only, so the
    /// adoption write is the one the name ever gets). TOOL-283's regression:
    /// the twin was removed with the name still on it and the box the user
    /// kept was nameless.
    #[test]
    fn a_typed_name_lands_on_the_derived_box_and_survives_a_rebuild() {
        let mut bench = Bench::default();
        let mut tool = BoxTool::default();
        tool.set_option("Name", Some("W1"));
        tool.set_option("Parametric", Some("Yes"));
        draw(&mut tool, (0.0, 0.0, 0.0), (5.0, 4.0, 0.0), 3.0);
        tool.commit(&mut bench.workspace()).expect("a box");

        assert_eq!(
            bench.only_element().name(),
            Some("W1"),
            "adopted, not lost with the twin"
        );

        let (id, _) = bench.state.document.elements().next().expect("one element");
        let before = bench.state.document.element(id).expect("live").clone();
        let edited = Recipe::extrusion(
            before.recipe().expect("minted").feature(),
            before.recipe().expect("minted").profile(),
            DVec3::Z * 5.0,
        );
        let rebuilt = bench
            .state
            .document
            .replace_recipe(id, edited, &mut bench.state.topology);
        assert!(matches!(rebuilt, Some(Ok(_))), "{rebuilt:?}");
        assert_eq!(
            bench.state.document.element(id).expect("still live").name(),
            Some("W1"),
            "a rebuild re-derives geometry; the name is the element's"
        );
    }

    /// `Level=` on the derived path means what it means on the authored one:
    /// a bare `Level=` detaches the element from every storey — the override
    /// is *cleared*, not defaulted. The placement is the D49 frame of the
    /// storey the elevation rule put the twin on, exactly as the authored
    /// path's is: the level reference and the frame are two answers, and a
    /// detached element still sits where it was drawn.
    #[test]
    fn a_bare_level_option_detaches_the_parametric_box() {
        let mut bench = Bench::default();
        let first = bench
            .state
            .document
            .add_level(Level::new("First", 3.0).expect("finite"));

        let mut tool = BoxTool::default();
        tool.set_option("Level", None);
        tool.set_option("Parametric", Some("Yes"));
        draw(&mut tool, (0.0, 0.0, 3.0), (0.4, 0.4, 3.0), 2.8);
        tool.commit(&mut bench.workspace()).expect("a column");

        let element = bench.only_element();
        assert_eq!(element.provenance(), Provenance::Derived);
        assert_eq!(element.level(), None, "a bare Level= declines the storey");
        // The D49 frame of the storey the drawing sits on, which the authored
        // path's `placement_on` answers for the same picks: the level is
        // detached, the placement is not — the element is where it was drawn.
        assert_eq!(
            element.placement(),
            super::super::mint::placement_on(&bench.state.document, Some(first)),
            "the frame of the storey it sits on, exactly as the authored path"
        );
    }

    /// The refusal the authored path owns is the refusal this path reports: a
    /// base with no area is refused by the same kernel check, and it leaves no
    /// element, no curve and no orphan behind.
    #[test]
    fn a_degenerate_parametric_base_is_refused_and_mints_nothing() {
        let mut bench = Bench::default();
        let mut tool = BoxTool::default();
        tool.set_option("Parametric", Some("Yes"));
        draw(&mut tool, (2.0, 2.0, 0.0), (2.0, 6.0, 0.0), 3.0);

        assert!(tool.commit(&mut bench.workspace()).is_err());
        assert_eq!(bench.state, Snapshot::default(), "nothing was minted");
    }
}
