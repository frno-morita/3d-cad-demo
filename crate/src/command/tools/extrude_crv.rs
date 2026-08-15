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
//! # Which curve: the selected one, else the last drawn (`3.11`)
//!
//! Rhino asks you to *select* curves, and since `2.9` Aurora can: a click puts a
//! [`DrawnCurveId`] in the app's selection slot. So [`target_curve`] resolves
//! **the selected curve when exactly one is selected, and the last curve drawn
//! when none is** — the rule `3.3` predicted in this header and left as the
//! extension, now taken.
//!
//! Until `3.11` this tool read `document.curves().last()` unconditionally, which
//! made every footprint but the newest unreachable: the only way to extrude the
//! first of two was to draw it again. That is what the row was filed for.
//!
//! Three consequences worth naming:
//!
//! - **The prompt says which curve it resolved**, rather than leaving the user
//!   to find out by looking at what appeared. That is the same reason the old
//!   rule was stated in the prompt, applied to a rule with two branches.
//! - **The curve is not consumed.** Extruding twice with different heights gives
//!   two elements from one curve, which is useful and matches Rhino, where
//!   `ExtrudeCrv` leaves the curve behind.
//! - **A curve is closed by the profile, not by the tool.**
//!   [`Profile::polygon`](crate::kernel::ops::extrude::Profile::polygon) closes
//!   each ring from its last point back to its first, so an open polyline
//!   extrudes as though it had been closed — and a two-point `Line` correctly
//!   fails [`ExtrudeError::RingTooShort`](crate::kernel::ops::extrude::ExtrudeError::RingTooShort)
//!   rather than silently sweeping a sliver with no thickness.
//!
//! **Two curves selected is a refusal, not a choice** — the honesty rule D29
//! applies to this tool: extruding one of N silently is the same class of lie
//! `curves().last()` told about which curve was meant. The selection arrives as
//! a slice for that reason, so the refusal is written and tested before `2.12`
//! makes a multi-selection reachable.
//!
//! **D12 — the extension is the next tool, not the next selection.**
//! [`target_curve`] is a free function over `(&[DrawnCurveId], &Document)`, so
//! the Loft and Sweep on the Phase 3 roadmap read one rule instead of minting a
//! third copy of it, and `2.12`'s set widens the input without touching the
//! rule. A tool that keeps an id until commit resolves it against the document
//! then: ids are generational (invariant 7), so a selection that outlived its
//! curve refuses rather than silently extruding whatever took the slot.
//!
//! # The sweep is vertical, and that is `AGENTS.md` invariant 5
//!
//! "Footprints in XY, extruded along +Z." A distance, not a direction: Rhino's
//! `Direction` option and its normal-following default both need a frame this
//! module does not have until Phase 5 gives it the active `CPlane`. Negative
//! sweeps downwards.

use super::mint::{mint_extrusion, ElementOptions};
use super::{Effect, Selection, Step, Tool, ToolError, Workspace};
use crate::command::registry::CommandSpec;
use crate::command::session::{Answer, Prompt};
use crate::model::{Document, DrawnCurve, DrawnCurveId};

/// Which curve a run extrudes: **the selected one when exactly one is selected,
/// the last drawn when none is.** Task `3.11`.
///
/// The row's one named helper, free rather than a method so that the Loft and
/// Sweep the Phase 3 roadmap lists read this rule instead of owning a third copy
/// of it (**D12**) — and so that it is testable against a bare `Document`, with
/// no tool, no runner and no app.
///
/// `selection` is what the app had selected when the command started, as a
/// slice: empty today whenever nothing is picked, one id when `2.9`'s slot is
/// full, and any length once `2.12` makes the selection a set. Each length is a
/// different answer, and none of them is a guess:
///
/// | Selection | Answer |
/// | --- | --- |
/// | none | the last curve drawn, or [`ToolError::NoCurveDrawn`] |
/// | one, still in the document | that curve |
/// | one, since removed | [`ToolError::SelectedCurveGone`] |
/// | several | [`ToolError::ManyCurvesSelected`], naming the count |
///
/// The "since removed" row is why this resolves an id against the `document`
/// rather than trusting it: a selection is app state and a curve can leave under
/// it (undo, `Delete`, a load), and invariant 7's generational ids are what turn
/// that into a dead handle instead of a live handle onto a different curve.
/// Falling back to the last drawn there would sweep a shape the user did not
/// select, which is exactly the failure this row was filed to end.
pub fn target_curve<'d>(
    selection: &[DrawnCurveId],
    document: &'d Document,
) -> Result<(DrawnCurveId, &'d DrawnCurve), ToolError> {
    match selection {
        // Arena order is insertion order, so the last entry is the last curve
        // drawn. That is a *fallback* since `3.11` and no longer the rule: a
        // removal makes the position wrong, and a selection makes it moot.
        [] => document.curves().last().ok_or(ToolError::NoCurveDrawn),
        [one] => document
            .curve(*one)
            .map(|curve| (*one, curve))
            .ok_or(ToolError::SelectedCurveGone),
        many => Err(ToolError::ManyCurvesSelected { count: many.len() }),
    }
}

/// Sweeps one drawn curve vertically into one typed element.
///
/// One question, so the collected state is one field. The options ride alongside
/// because they are set, not asked — and so does the selection, which is told
/// rather than asked for the same reason.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ExtrudeCrv {
    distance: Option<f64>,
    options: ElementOptions,
    /// What was selected when this run started, kept as handles until commit
    /// resolves them. `Vec` because [`Tool::set_selection`] hands over a slice
    /// and this outlives the call; empty is the ordinary case.
    selection: Vec<DrawnCurveId>,
}

impl ExtrudeCrv {
    fn next_step(&self) -> Step {
        match self.distance {
            None => Step::Ask(Prompt::number(self.question())),
            Some(_) => Step::Commit,
        }
    }

    /// The prompt, naming the target [`target_curve`] will resolve.
    ///
    /// Legibility before the distance is typed: the user reads which curve is
    /// about to be swept, instead of inferring it from what appears. The
    /// several-selected branch names the count rather than promising a curve —
    /// the command refuses at commit, and a prompt that said "the selected
    /// curve" there would be the lie this row removed.
    fn question(&self) -> String {
        match self.selection.len() {
            0 => "Extrusion distance for the last curve drawn".to_owned(),
            1 => "Extrusion distance for the selected curve".to_owned(),
            count => {
                format!("Extrusion distance ({count} curves selected; this command takes one)")
            }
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

    fn set_selection(&mut self, selection: Selection<'_>) {
        // The curve half only: a selected *element* is already a solid, and
        // sweeping one is not this command's meaning. `4.6` widened the
        // hand-over to carry both kinds; ignoring the one it cannot use is the
        // same answer this tool gives an empty selection.
        self.selection = selection.curves.to_vec();
    }

    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        let Some(distance) = self.distance else {
            // Enter at the prompt ends the command with nothing built — and
            // says nothing, including when the selection is one this tool would
            // have refused: Enter is a cancel, and a cancel owes no complaint.
            // That ordering is why this check precedes `target_curve`.
            return Ok(Effect::Nothing);
        };
        // Resolved here, not at `begin`: `begin` has no document to resolve
        // against, and the selection is a handle that can die in between.
        //
        // The points are cloned rather than borrowed because `mint_extrusion`
        // takes the workspace mutably and the document is part of it; a
        // polyline's corners are a handful of points.
        //
        // The `match` is the enum earning its keep: an `Arc` variant would land
        // here as a compile error, which is the right outcome — `extrude`
        // refuses a curved profile edge, so this tool would have to chord one
        // or refuse it, and neither is something to guess silently.
        let (_, curve) = target_curve(&self.selection, &workspace.state.document)?;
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

        /// Draw a curve through `points`, the way `Line` would, and answer the
        /// handle a click would have selected.
        fn draw(&mut self, points: &[DVec3]) -> DrawnCurveId {
            let tol = *self.state.document.tolerance();
            let curve = DrawnCurve::polyline(points.to_vec(), &tol).expect("a curve");
            self.state.document.add_curve(curve)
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

    /// A selection holding curves and no elements — every selection this tool
    /// can act on, and the app's own state whenever a curve is picked (`2.9`
    /// keeps the two slots exclusive).
    fn curves(ids: &[DrawnCurveId]) -> Selection<'_> {
        Selection {
            curves: ids,
            elements: &[],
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
    fn it_answers_to_the_rhino_name_and_declares_all_three_overrides() {
        let spec = ExtrudeCrv::spec();
        assert_eq!(spec.name(), "ExtrudeCrv");
        assert_eq!(spec.options(), ["Class", "Level", "Name"]);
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

    // ---- 3.11: the selected curve, else the last drawn --------------------

    /// The row's whole point, stated as the case that used to be impossible:
    /// draw the L, draw a square after it, select the L — and the L is what
    /// sweeps. Before `3.11` the square won and the L could only be redrawn.
    #[test]
    fn the_selected_curve_wins_over_the_last_drawn() {
        let mut bench = Bench::default();
        let l = bench.draw(&l_plan(0.0));
        bench.draw(&[
            DVec3::ZERO,
            DVec3::new(2.0, 0.0, 0.0),
            DVec3::new(2.0, 2.0, 0.0),
            DVec3::new(0.0, 2.0, 0.0),
        ]);

        let mut tool = ExtrudeCrv::default();
        tool.set_selection(curves(&[l]));
        tool.advance(&Answer::Number(3.0));
        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Model));
        assert!(
            (bench.volume() - 54.0).abs() < 1.0e-9,
            "the L at 18 m2 x 3 m, not the 2 x 2 drawn after it: {}",
            bench.volume()
        );
    }

    /// The fallback is the old rule, unchanged: nothing selected extrudes the
    /// last curve drawn. `the_last_curve_drawn_is_the_one_extruded` above is the
    /// same path through the tool; this one pins the helper directly, which is
    /// what a future Loft reads.
    #[test]
    fn with_nothing_selected_the_helper_answers_the_last_drawn() {
        let mut bench = Bench::default();
        bench.draw(&l_plan(0.0));
        let square = bench.draw(&[
            DVec3::ZERO,
            DVec3::new(2.0, 0.0, 0.0),
            DVec3::new(2.0, 2.0, 0.0),
            DVec3::new(0.0, 2.0, 0.0),
        ]);

        let (id, _) = target_curve(&[], &bench.state.document).expect("two curves are drawn");
        assert_eq!(id, square);
    }

    /// A selected *element* is not a curve, and `4.6`'s widened hand-over does
    /// not make it one: this tool reads the curve half of a [`Selection`] and
    /// falls back exactly as it does with nothing selected.
    #[test]
    fn a_selected_element_is_not_a_curve_this_tool_sweeps() {
        let mut bench = Bench::default();
        bench.draw(&l_plan(0.0));
        let element = bench.state.document.add_element(ElementClass::Wall);

        let mut tool = ExtrudeCrv::default();
        tool.set_selection(Selection {
            curves: &[],
            elements: &[element],
        });
        let Step::Ask(prompt) = tool.begin() else {
            panic!("it asks for a distance");
        };
        assert_eq!(
            prompt.message(),
            "Extrusion distance for the last curve drawn"
        );
        assert_eq!(tool.selection, Vec::new(), "the element is not carried");
    }

    /// The selected id is resolved against the document, not trusted: it names
    /// the curve it named at selection time or it names nothing.
    #[test]
    fn the_helper_answers_the_selected_curve() {
        let mut bench = Bench::default();
        let l = bench.draw(&l_plan(0.0));
        bench.draw(&[DVec3::ZERO, DVec3::new(2.0, 0.0, 0.0), DVec3::Y]);

        let (id, curve) = target_curve(&[l], &bench.state.document).expect("the L is selected");
        assert_eq!(id, l);
        let DrawnCurve::Polyline(polyline) = curve;
        assert_eq!(polyline.points().len(), 6, "the L's six corners");
    }

    /// `2.9` can delete a selected curve and `1.5` can undo one away, so the
    /// handle a run started with can be dead by the time it commits. Refuse:
    /// generational ids (invariant 7) make this detectable, and falling back to
    /// the last drawn would sweep a curve the user did not select.
    #[test]
    fn a_selection_whose_curve_has_gone_is_refused_not_replaced() {
        let mut bench = Bench::default();
        let doomed = bench.draw(&l_plan(0.0));
        bench.draw(&[DVec3::ZERO, DVec3::new(2.0, 0.0, 0.0), DVec3::Y]);
        assert!(bench.state.document.remove_curve(doomed));

        let mut tool = ExtrudeCrv::default();
        tool.set_selection(curves(&[doomed]));
        tool.advance(&Answer::Number(3.0));

        let before = bench.state.clone();
        assert_eq!(
            tool.commit(&mut bench.workspace()),
            Err(ToolError::SelectedCurveGone)
        );
        assert_eq!(bench.state, before, "the surviving curve was not swept");
    }

    /// D29's honesty rule: taking one of several silently is the same lie
    /// `curves().last()` told. Unreachable until `2.12` widens the app's slot to
    /// a set — which is why it is written now, against the slice the helper
    /// already takes.
    #[test]
    fn several_selected_curves_are_refused_with_the_count_named() {
        let mut bench = Bench::default();
        let first = bench.draw(&l_plan(0.0));
        let second = bench.draw(&[DVec3::ZERO, DVec3::new(2.0, 0.0, 0.0), DVec3::Y]);
        let third = bench.draw(&[DVec3::ZERO, DVec3::new(3.0, 0.0, 0.0), DVec3::Y]);

        let mut tool = ExtrudeCrv::default();
        tool.set_selection(curves(&[first, second, third]));
        tool.advance(&Answer::Number(3.0));

        let before = bench.state.clone();
        let error = tool
            .commit(&mut bench.workspace())
            .expect_err("three curves");
        assert_eq!(error, ToolError::ManyCurvesSelected { count: 3 });
        assert!(
            error.to_string().contains('3'),
            "the count is what the user acts on: {error}"
        );
        assert_eq!(bench.state, before, "nothing was minted");
    }

    /// The prompt is the only place the resolution is visible before the sweep
    /// happens, so it names which branch was taken.
    #[test]
    fn the_prompt_names_the_target_it_resolved() {
        let mut bench = Bench::default();
        let curve = bench.draw(&l_plan(0.0));

        let mut nothing_selected = ExtrudeCrv::default();
        let Step::Ask(prompt) = nothing_selected.begin() else {
            panic!("it asks for a distance");
        };
        assert_eq!(
            prompt.message(),
            "Extrusion distance for the last curve drawn"
        );

        let mut one_selected = ExtrudeCrv::default();
        one_selected.set_selection(curves(&[curve]));
        let Step::Ask(prompt) = one_selected.begin() else {
            panic!("it asks for a distance");
        };
        assert_eq!(
            prompt.message(),
            "Extrusion distance for the selected curve"
        );

        let mut two_selected = ExtrudeCrv::default();
        two_selected.set_selection(curves(&[curve, curve]));
        let Step::Ask(prompt) = two_selected.begin() else {
            panic!("it asks for a distance");
        };
        assert!(
            prompt.message().contains('2'),
            "it names the count rather than promising a curve: {}",
            prompt.message()
        );
    }

    /// Enter is a cancel, and a cancel owes no complaint — even when the
    /// selection is one the tool would have refused. This pins the ordering
    /// inside `commit`: the distance check precedes `target_curve`.
    #[test]
    fn enter_at_the_prompt_builds_nothing_even_with_a_refusable_selection() {
        let mut bench = Bench::default();
        let first = bench.draw(&l_plan(0.0));
        let second = bench.draw(&[DVec3::ZERO, DVec3::new(2.0, 0.0, 0.0), DVec3::Y]);

        let before = bench.state.clone();
        let mut tool = ExtrudeCrv::default();
        tool.set_selection(curves(&[first, second]));
        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Nothing));
        assert_eq!(bench.state, before);
    }

    /// With nothing drawn there is nothing selected either, so the empty branch
    /// is what a fresh document hits — and it still refuses by name.
    #[test]
    fn an_empty_document_refuses_through_the_helper() {
        let bench = Bench::default();
        assert_eq!(
            target_curve(&[], &bench.state.document).map(|(id, _)| id),
            Err(ToolError::NoCurveDrawn)
        );
    }
}
