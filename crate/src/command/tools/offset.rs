//! `Offset` — a drawn curve becomes the curve a signed distance beside it.
//! Task `6.0a`: the command-layer seat of `6.0`'s
//! [`offset`](crate::kernel::ops::offset::offset).
//!
//! Phase 6's opening line names the case: "a 200 mm wall from a centreline is
//! an offset polyline, today picked point by point". `6.0` built the operation
//! and stopped there, following the division `0.4b` / `3.3` / `3.7` set for
//! extrusion — the kernel operation by itself, the tool that calls it here, the
//! registration beside it. This row is the tool.
//!
//! # The bridge is here and nowhere else
//!
//! `kernel/` must not depend on `model/` (`kernel/topo/store.rs` says so, and
//! the purity test enforces it), so `6.0` takes its own
//! [`PlanarCurve`] rather than a document [`Polyline`]. The conversion —
//! [`Polyline::points`] / [`Polyline::is_closed`] in,
//! [`DrawnCurve::polyline`] / [`DrawnCurve::closed_polyline`] out — lives in
//! this file, exactly as `ExtrudeCrv` already bridges a `DrawnCurve` into a
//! kernel [`Profile`](crate::kernel::ops::extrude::Profile). And like that
//! bridge, the result is a **plain `DrawnCurve` in the document**, not
//! something only a command can produce (**D12**): `7.0` puts a recipe on
//! `Provenance::Derived`, a wall generated from a centreline and a width is
//! that recipe with `kernel::ops::offset` inside it, and a regeneration has to
//! be able to replay the same call without going through this state machine.
//!
//! # Which curve, which plane, which side
//!
//! - **The curve** is [`target_curve`](super::extrude_crv::target_curve)'s
//!   answer — the selected one when exactly one is selected, the last drawn
//!   when none is — read, not copied: a second curve-consuming tool takes the
//!   rule in, it does not mint another.
//! - **The normal is the session's CPlane's**, pushed through
//!   [`Tool::set_context`] before the first prompt. A hardcoded `+Z` is the
//!   exact shape `AGENTS.md` invariant 8's worked example names: with CPlanes
//!   on the roadmap, a tool that assumes `z = 0` is a known future rewrite.
//!   Offsets computed with a vertical normal are vertical moves — genuinely
//!   useful, and unreachable from any assumption this tool could have made.
//! - **The side is the sign the user types**, not a picked point. `6.0`
//!   documents positive as *left of travel*, seen from the normal side — so on
//!   screen it is the left of the direction the ring was drawn, which way the
//!   ring's orientation decides. A point-picked side the way Rhino's `Offset`
//!   takes one is worth more than a signed number typed blind, and it is
//!   **additive**: the distance prompt can grow a point-reading arm the day
//!   acquisition wants it. A signed number is the honest base form because it
//!   is the one a script or a `7.0` recipe has to be able to replay — a recipe
//!   cannot re-click.
//!
//! # What the kernel already guarantees, and what this file adds
//!
//! [`offset`] refuses a zero-or-`join`-sized distance, a non-finite one, a
//! degenerate normal, a non-planar curve, coincident corners, a corner that
//! doubles back, a segment the offset has eaten (`OffsetCollapsed`) and a
//! result that crosses itself (`SelfIntersecting` / `IndeterminateOffset`).
//! Every variant's `Display` string is put in front of the user **unchanged**
//! — the error text is the kernel's, deliberately, so a refusal reads the same
//! wherever it comes from. This file adds exactly one decision of its own:
//! which curve, which normal, and how a refusal reaches the prompt.
//!
//! What it does not do: trim a collapsed offset, offer join styles, or add
//! kernel code. `6.0` refuses a collapse rather than trimming it, on purpose;
//! turning that refusal into a trimmed answer is a change to the kernel
//! operation's contract and not this row's to make.

use super::extrude_crv::target_curve;
use super::{Effect, Selection, Step, Tool, ToolError, Workspace};
use crate::command::registry::CommandSpec;
use crate::command::session::{Answer, Prompt};
use crate::cplane::CPlane;
use crate::kernel::ops::offset::{offset, PlanarCurve};
use crate::model::{DrawnCurve, DrawnCurveId};

/// Offsets one drawn curve sideways by a signed distance, in its own plane.
///
/// One question, so the collected state is two fields beside the ones the
/// runner pushes: the selection is told, the plane is pushed, and the distance
/// is all that is asked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offset {
    /// The signed distance, in metres. Positive is left of travel, seen from
    /// the normal side — `6.0`'s contract, not a choice this tool re-makes.
    distance: Option<f64>,
    /// What was selected when this run started, kept as handles until commit
    /// resolves them — the way `ExtrudeCrv` keeps its own.
    selection: Vec<DrawnCurveId>,
    /// The session's construction plane when this run started, pushed by the
    /// runner before [`Tool::begin`]. Its normal is the offset's: the plane
    /// is the user's, not the world's.
    active: CPlane,
}

impl Offset {
    fn next_step(&self) -> Step {
        match self.distance {
            None => Step::Ask(Prompt::number(self.question())),
            Some(_) => Step::Commit,
        }
    }

    /// The prompt, naming the target [`target_curve`] will resolve — the same
    /// legibility `ExtrudeCrv`'s prompt owes, applied to a command whose
    /// answer moves the curve rather than sweeping it.
    fn question(&self) -> String {
        match self.selection.len() {
            0 => "Offset distance for the last curve drawn".to_owned(),
            1 => "Offset distance for the selected curve".to_owned(),
            count => {
                format!("Offset distance ({count} curves selected; this command takes one)")
            }
        }
    }
}

impl Tool for Offset {
    fn spec() -> CommandSpec {
        CommandSpec::new("Offset")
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

    fn set_selection(&mut self, selection: Selection<'_>) {
        // The curve half only, as with `ExtrudeCrv`: a selected *element* is
        // already a solid, and offsetting one is not this command's meaning.
        self.selection = selection.curves.to_vec();
    }

    fn set_context(&mut self, cplane: CPlane) {
        self.active = cplane;
    }

    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        let Some(distance) = self.distance else {
            // Enter at the prompt ends the command with nothing built — and
            // says nothing, including when the selection is one this tool
            // would have refused: Enter is a cancel, and a cancel owes no
            // complaint. That ordering is why this check precedes
            // `target_curve`.
            return Ok(Effect::Nothing);
        };
        // Resolved here, not at `begin`: `begin` has no document to resolve
        // against, and the selection is a handle that can die in between. The
        // points are cloned rather than borrowed for the same reason
        // `ExtrudeCrv`'s are: `add_curve` takes the document mutably, and a
        // polyline's corners are a handful of points.
        let (_, curve) = target_curve(&self.selection, &workspace.state.document)?;
        let DrawnCurve::Polyline(polyline) = curve;
        let bridge = PlanarCurve::polyline(polyline.points().to_vec(), polyline.is_closed());
        // The kernel's answer, or the kernel's refusal verbatim: the user acts
        // on "segment 1 is eaten by the offset", and a second wording composed
        // here would only ever drift from the one the operation states.
        let moved = offset(&bridge, distance, self.active.z_axis(), &workspace.tol)
            .map_err(ToolError::Offset)?;
        let PlanarCurve::Polyline { corners, closed } = moved;
        let curve = match closed {
            true => DrawnCurve::closed_polyline(corners, &workspace.tol),
            false => DrawnCurve::polyline(corners, &workspace.tol),
        }
        .map_err(ToolError::Curve)?;
        workspace.state.document.add_curve(curve);
        Ok(Effect::Model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::history::Snapshot;
    use crate::command::tools::mint::FeatureSeq;
    use crate::cplane::CPlane;
    use crate::model::DrawnCurveId;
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

        /// Draw a closed ring through `points`, the way `Rectangle` would.
        fn ring(&mut self, points: &[DVec3]) -> DrawnCurveId {
            let tol = *self.state.document.tolerance();
            let curve = DrawnCurve::closed_polyline(points.to_vec(), &tol).expect("a ring");
            self.state.document.add_curve(curve)
        }

        /// The document's last-drawn curve — the one an `Offset` commit just
        /// added, when it added one.
        fn last_curve(&self) -> &DrawnCurve {
            self.state.document.curves().last().expect("a curve").1
        }

        /// The corners of the document's last-drawn curve.
        fn corners(&self) -> Vec<DVec3> {
            let DrawnCurve::Polyline(polyline) = self.last_curve();
            polyline.points().to_vec()
        }
    }

    /// A selection holding curves and no elements — every selection this tool
    /// can act on.
    fn curves(ids: &[DrawnCurveId]) -> Selection<'_> {
        Selection {
            curves: ids,
            elements: &[],
        }
    }

    fn assert_corners(found: &[DVec3], expected: &[DVec3]) {
        assert_eq!(found.len(), expected.len(), "{found:?}");
        for (index, (got, want)) in found.iter().zip(expected).enumerate() {
            assert!(
                (*got - *want).length() < 1e-12,
                "corner {index}: {got} != {want}"
            );
        }
    }

    /// A 4 x 3 rectangle in the XY plane, wound anticlockwise about +Z — the
    /// ring `6.0`'s own tests measure the operation with.
    fn rectangle(z: f64) -> Vec<DVec3> {
        [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0)]
            .into_iter()
            .map(|(x, y)| DVec3::new(x, y, z))
            .collect()
    }

    #[test]
    fn it_answers_to_the_rhino_name() {
        assert_eq!(Offset::spec().name(), "Offset");
    }

    #[test]
    fn it_asks_once_and_commits() {
        let mut tool = Offset::default();
        assert!(matches!(tool.begin(), Step::Ask(_)));
        assert_eq!(tool.advance(&Answer::Number(0.2)), Step::Commit);
    }

    /// The bridge in, the offset, and the bridge out — measured on the corners
    /// the document holds afterwards, which is the thing a user draws from.
    #[test]
    fn a_closed_ring_offsets_outward_to_a_larger_ring() {
        let mut bench = Bench::default();
        bench.ring(&rectangle(0.0));

        let mut tool = Offset::default();
        tool.set_context(CPlane::world());
        tool.advance(&Answer::Number(-0.5));
        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Model));

        assert_eq!(bench.state.document.curve_count(), 2);
        let corners = bench.corners();
        assert_corners(
            &corners,
            &[
                DVec3::new(-0.5, -0.5, 0.0),
                DVec3::new(4.5, -0.5, 0.0),
                DVec3::new(4.5, 3.5, 0.0),
                DVec3::new(-0.5, 3.5, 0.0),
            ],
        );
        let DrawnCurve::Polyline(polyline) = bench.last_curve();
        assert!(polyline.is_closed(), "a ring offsets to a ring");
    }

    /// The sign is the user's to choose, and positive is left of travel: an
    /// anticlockwise ring has its interior on the left, so a positive offset
    /// shrinks it — asserted on the corners, which is the property `6.0`'s
    /// sign contract actually promises a caller.
    #[test]
    fn a_positive_offset_shrinks_an_anticlockwise_ring() {
        let mut bench = Bench::default();
        bench.ring(&rectangle(0.0));

        let mut tool = Offset::default();
        tool.set_context(CPlane::world());
        tool.advance(&Answer::Number(0.5));
        tool.commit(&mut bench.workspace())
            .expect("a convex ring offsets");

        assert_corners(
            &bench.corners(),
            &[
                DVec3::new(0.5, 0.5, 0.0),
                DVec3::new(3.5, 0.5, 0.0),
                DVec3::new(3.5, 2.5, 0.0),
                DVec3::new(0.5, 2.5, 0.0),
            ],
        );
    }

    /// An open chain has no inside, so the sign is the whole answer: the first
    /// and last corners move perpendicular to their own segment and nowhere
    /// else.
    #[test]
    fn an_open_chain_offsets_with_square_ends() {
        let mut bench = Bench::default();
        bench.draw(&[
            DVec3::ZERO,
            DVec3::new(4.0, 0.0, 0.0),
            DVec3::new(4.0, 3.0, 0.0),
        ]);

        let mut tool = Offset::default();
        tool.set_context(CPlane::world());
        tool.advance(&Answer::Number(0.5));
        tool.commit(&mut bench.workspace())
            .expect("an open chain offsets");

        assert_eq!(bench.state.document.curve_count(), 2);
        assert_corners(
            &bench.corners(),
            &[
                DVec3::new(0.0, 0.5, 0.0),
                DVec3::new(3.5, 0.5, 0.0),
                DVec3::new(3.5, 3.0, 0.0),
            ],
        );
        let DrawnCurve::Polyline(polyline) = bench.last_curve();
        assert!(!polyline.is_closed(), "an open curve stays open");
    }

    /// The normal comes from the session's CPlane, not from a hardcoded +Z:
    /// a plane stood on its side makes the same ring offset in its own plane,
    /// which no world-frame assumption could have produced. This is the whole
    /// reason `set_context` is read here rather than ignored.
    #[test]
    fn the_offset_runs_in_the_active_planes_frame_not_the_worlds() {
        let mut bench = Bench::default();
        // The ring, in the XZ plane — what a tilted CPlane sees as its own XY.
        bench.ring(&[
            DVec3::ZERO,
            DVec3::new(4.0, 0.0, 0.0),
            DVec3::new(4.0, 0.0, 3.0),
            DVec3::new(0.0, 0.0, 3.0),
        ]);

        // The plane whose XY that ring lies in: origin at the world's, X along
        // world X, Y along world Z, so its normal is world -Y.
        let tol = *bench.state.document.tolerance();
        let tilted = CPlane::new(DVec3::ZERO, DVec3::X, DVec3::Z, &tol).expect("a frame");
        let mut tool = Offset::default();
        tool.set_context(tilted);
        tool.advance(&Answer::Number(-0.5));
        tool.commit(&mut bench.workspace())
            .expect("a ring offsets in its own plane");

        assert_corners(
            &bench.corners(),
            &[
                DVec3::new(-0.5, 0.0, -0.5),
                DVec3::new(4.5, 0.0, -0.5),
                DVec3::new(4.5, 0.0, 3.5),
                DVec3::new(-0.5, 0.0, 3.5),
            ],
        );
    }

    /// The source curve is not consumed: offsetting twice gives two new
    /// curves from one, which is useful and matches Rhino, where `Offset`
    /// leaves the curve behind.
    #[test]
    fn offsetting_does_not_consume_the_curve() {
        let mut bench = Bench::default();
        bench.ring(&rectangle(0.0));

        for distance in [-0.5, -0.25] {
            let mut tool = Offset::default();
            tool.set_context(CPlane::world());
            tool.advance(&Answer::Number(distance));
            tool.commit(&mut bench.workspace())
                .expect("the ring offsets");
        }
        assert_eq!(bench.state.document.curve_count(), 3);
    }

    /// With nothing drawn there is nothing to offset, and the refusal says so
    /// rather than reporting a geometric failure the user cannot connect to
    /// what they did.
    #[test]
    fn with_nothing_drawn_the_command_refuses_and_says_why() {
        let mut bench = Bench::default();
        let mut tool = Offset::default();
        tool.advance(&Answer::Number(0.5));

        assert_eq!(
            tool.commit(&mut bench.workspace()),
            Err(ToolError::NoCurveDrawn)
        );
        assert_eq!(bench.state, Snapshot::default());
    }

    /// The selected curve wins over the last drawn — the rule `3.11` wrote and
    /// `ExtrudeCrv` already follows, read here rather than re-stated.
    #[test]
    fn the_selected_curve_wins_over_the_last_drawn() {
        let mut bench = Bench::default();
        let ring = bench.ring(&rectangle(0.0));
        bench.draw(&[DVec3::ZERO, DVec3::X * 5.0]);

        let mut tool = Offset::default();
        tool.set_selection(curves(&[ring]));
        tool.set_context(CPlane::world());
        tool.advance(&Answer::Number(-0.5));
        tool.commit(&mut bench.workspace())
            .expect("the ring offsets");

        // The new curve is the rectangle's, not the line's.
        assert_eq!(bench.corners().len(), 4);
    }

    /// A selection whose curve has gone is refused, not replaced: generational
    /// ids (invariant 7) make this detectable, and falling back to the last
    /// drawn would offset a curve the user did not select.
    #[test]
    fn a_selection_whose_curve_has_gone_is_refused_not_replaced() {
        let mut bench = Bench::default();
        let doomed = bench.ring(&rectangle(0.0));
        bench.draw(&[DVec3::ZERO, DVec3::X * 5.0]);
        assert!(bench.state.document.remove_curve(doomed));

        let mut tool = Offset::default();
        tool.set_selection(curves(&[doomed]));
        tool.advance(&Answer::Number(0.5));

        let before = bench.state.clone();
        assert_eq!(
            tool.commit(&mut bench.workspace()),
            Err(ToolError::SelectedCurveGone)
        );
        assert_eq!(bench.state, before, "the surviving curve was not offset");
    }

    /// Several selected curves are refused with the count named — taking one
    /// of N silently is the refusal this row exists to stop being.
    #[test]
    fn several_selected_curves_are_refused_with_the_count_named() {
        let mut bench = Bench::default();
        let first = bench.ring(&rectangle(0.0));
        let second = bench.draw(&[DVec3::ZERO, DVec3::X * 5.0]);
        let third = bench.draw(&[DVec3::ZERO, DVec3::Y * 5.0]);

        let mut tool = Offset::default();
        tool.set_selection(curves(&[first, second, third]));
        tool.advance(&Answer::Number(0.5));

        let before = bench.state.clone();
        let error = tool
            .commit(&mut bench.workspace())
            .expect_err("three curves");
        assert_eq!(error, ToolError::ManyCurvesSelected { count: 3 });
        assert!(
            error.to_string().contains('3'),
            "the count is what the user acts on: {error}"
        );
        assert_eq!(bench.state, before, "nothing was built");
    }

    /// The kernel's refusal reaches the user **unchanged** — the error text is
    /// the operation's, deliberately, so a refusal reads the same wherever it
    /// comes from. Asserted on the sentence, which is what the prompt shows.
    #[test]
    fn a_refusal_is_the_kernels_own_sentence() {
        let mut bench = Bench::default();
        bench.ring(&rectangle(0.0));

        let mut tool = Offset::default();
        tool.set_context(CPlane::world());
        // Half the short side exactly: the offset eats segment 1.
        tool.advance(&Answer::Number(1.5));
        let error = tool
            .commit(&mut bench.workspace())
            .expect_err("a collapse is refused");
        assert!(
            matches!(error, ToolError::Offset(_)),
            "the variant is the kernel's: {error}"
        );
        assert!(
            error.to_string().contains("segment 1"),
            "and so is the wording: {error}"
        );
        assert_eq!(
            bench.state.document.curve_count(),
            1,
            "nothing was built on a refusal"
        );
    }

    /// A distance that moves nothing is refused by the kernel, and the tool
    /// passes that on rather than accepting it and producing a duplicate
    /// curve.
    #[test]
    fn a_zero_distance_is_refused_by_the_kernel() {
        let mut bench = Bench::default();
        bench.ring(&rectangle(0.0));

        let mut tool = Offset::default();
        tool.set_context(CPlane::world());
        tool.advance(&Answer::Number(0.0));
        let error = tool
            .commit(&mut bench.workspace())
            .expect_err("zero is refused");
        assert!(matches!(error, ToolError::Offset(_)), "{error}");
        assert_eq!(bench.state.document.curve_count(), 1);
    }

    /// Enter at the prompt builds nothing, even with a selection this tool
    /// would have refused — a cancel owes no complaint.
    #[test]
    fn enter_at_the_prompt_builds_nothing() {
        let mut bench = Bench::default();
        let first = bench.ring(&rectangle(0.0));
        let second = bench.draw(&[DVec3::ZERO, DVec3::X * 5.0]);

        let before = bench.state.clone();
        let mut tool = Offset::default();
        tool.set_selection(curves(&[first, second]));
        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Nothing));
        assert_eq!(bench.state, before);
    }

    /// An answer of the wrong kind re-asks rather than guessing a distance
    /// from a point — the seam `3.4` answers through, again.
    #[test]
    fn an_answer_of_the_wrong_kind_re_asks() {
        let mut tool = Offset::default();
        assert!(matches!(
            tool.advance(&Answer::Point(DVec3::new(1.0, 2.0, 3.0))),
            Step::Ask(_)
        ));
        assert_eq!(tool.distance, None);
    }

    /// The prompt names the target it resolved, so the user reads which curve
    /// is about to be offset instead of inferring it from what appears.
    #[test]
    fn the_prompt_names_the_target_it_resolved() {
        let mut bench = Bench::default();
        let curve = bench.ring(&rectangle(0.0));

        let mut nothing_selected = Offset::default();
        let Step::Ask(prompt) = nothing_selected.begin() else {
            panic!("it asks for a distance");
        };
        assert_eq!(prompt.message(), "Offset distance for the last curve drawn");

        let mut one_selected = Offset::default();
        one_selected.set_selection(curves(&[curve]));
        let Step::Ask(prompt) = one_selected.begin() else {
            panic!("it asks for a distance");
        };
        assert_eq!(prompt.message(), "Offset distance for the selected curve");

        let mut two_selected = Offset::default();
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

    /// The result is a plain `DrawnCurve` in the document — the shape a `7.0`
    /// regeneration has to be able to replay, not something only this command
    /// can produce.
    #[test]
    fn the_result_is_a_drawn_curve_like_any_other() {
        let mut bench = Bench::default();
        bench.ring(&rectangle(0.0));

        let mut tool = Offset::default();
        tool.set_context(CPlane::world());
        tool.advance(&Answer::Number(-0.5));
        tool.commit(&mut bench.workspace())
            .expect("the ring offsets");

        // Two curves, one per add, and the newest is the offset's.
        assert_eq!(bench.state.document.curve_count(), 2);
        let newest = bench.state.document.curves().last().expect("two curves").1;
        let DrawnCurve::Polyline(polyline) = newest;
        // The points are the offset's corners, each stored once — not a
        // re-opened ring with the first corner repeated.
        assert_eq!(polyline.points().len(), 4);
        assert!(polyline.is_closed());
    }

    /// The offset's own plane is where the corners stay: a ring drawn off the
    /// world plane offsets in its own plane, not projected onto z = 0.
    #[test]
    fn a_ring_off_the_world_plane_offsets_in_its_own_plane() {
        let mut bench = Bench::default();
        let elevated = rectangle(2.0);
        bench.ring(&elevated);

        let mut tool = Offset::default();
        tool.set_context(CPlane::world());
        tool.advance(&Answer::Number(-0.5));
        tool.commit(&mut bench.workspace())
            .expect("a ring offsets in its own plane");

        for corner in bench.corners() {
            assert!(
                (corner.z - 2.0).abs() < 1e-12,
                "{corner} left the ring's plane"
            );
        }
    }

    // ---- the bridge's other half -----------------------------------------

    /// The conversion the module header puts here and nowhere else: a
    /// `Polyline`'s corners and closed flag become a `PlanarCurve`'s, and the
    /// offset's corners become a `DrawnCurve` of the matching constructor.
    /// Pinned directly rather than only through a commit, because it is the
    /// piece `7.0`'s recipe replays without the tool.
    #[test]
    fn the_bridge_preserves_corners_and_the_closed_flag() {
        let bench = Bench::default();
        let tol = *bench.state.document.tolerance();

        let DrawnCurve::Polyline(open) = DrawnCurve::polyline(
            vec![DVec3::ZERO, DVec3::X * 4.0, DVec3::new(4.0, 3.0, 0.0)],
            &tol,
        )
        .expect("an open chain");
        let DrawnCurve::Polyline(closed) =
            DrawnCurve::closed_polyline(rectangle(0.0), &tol).expect("a ring");

        for (polyline, closed_flag) in [(&open, false), (&closed, true)] {
            let bridge = PlanarCurve::polyline(polyline.points().to_vec(), polyline.is_closed());
            let PlanarCurve::Polyline { corners, closed } = &bridge;
            assert_eq!(closed, &closed_flag);
            assert_eq!(corners, polyline.points());
        }
    }
}
