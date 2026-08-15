//! `ContourLabel` — a picked contour polyline mints its elevation as a
//! stroke-text label beside it in plan. Task `TOOL-262`: the trigger
//! [`draw_contour_label`](crate::geometry::draw::draw_contour_label) never had.
//!
//! # The seam is the level, not a re-extraction
//!
//! `TOOL-175` shipped the label *producer* and `contour.rs` shipped the seam
//! it reads: one contour chain is minted at exactly one level, readable off
//! any corner via
//! [`ContourChain::level`](crate::kernel::ops::contour::ContourChain::level).
//! This command is the pick that drives both — and it reads the level off the
//! curve's own corners, **never by re-walking the heightfield**. Re-marching
//! the grid to answer "what elevation is this contour" would be a second
//! extraction wearing a label's clothes: the chain was minted level-constant
//! by construction, so its level is already known, and the honest read is the
//! one the draw side already makes for the index weight (`draw.rs`'s own
//! comment: "the level is read off any corner").
//!
//! # The anchor is the picked point
//!
//! The tool asks for one point. A click answers through `pointer.rs`'s pick,
//! which hands over *the curve under the click* and the nearest point **on**
//! it — the contour the user meant, and the anchor on its own line, so the
//! label lands beside the contour rather than at an arbitrary plan position.
//! A typed point answers with no curve, and the run refuses rather than guess:
//! a label cannot be placed on a contour nobody pointed at. The picked point
//! on the curve is also what `pointer.rs` already returns — the tool never
//! re-projects.
//!
//! # What the label is, and what it is not
//!
//! A label is a [`ContourLabel`] — drawn annotation, minted fresh per run,
//! carried from the tool to the app's overlay in the run's reply. It is
//! **not** a `DrawnCurve::Text` variant (the enum's irrefutable-match guard
//! exists to stop exactly that), **not** a document object, and **not** in the
//! undo ring: it is a view artefact of a pick, so it reports
//! [`Effect::Nothing`], which is `D48`'s honest "the model did not change".
//! The overlay the app draws from it lives in the same `LineList` as the
//! contours it labels — invariant 6 keeps text off the JS/WASM boundary.
//!
//! # Which curves may be labelled
//!
//! A contour is a level-constant chain parented to a Site — `TOOL-142` mints
//! it and `TOOL-262` reads the parentage back. A free-standing polyline, even
//! one that happens to be level, is a *drawn line*, and labelling it as an
//! elevation is the silent wrongness the refusal exists to stop being. The
//! level-constant test is the same honesty `draw_curves` accepts for the index
//! weight: the draw is a *view* of level-constant curves, and the command is
//! the same view read as a label.

use super::{Effect, Step, Tool, ToolError, Workspace};
use crate::command::registry::CommandSpec;
use crate::command::session::{Answer, Prompt};
use crate::geometry::draw::{contour_label_format, ContourLabel};
use crate::model::{DrawnCurve, DrawnCurveId};

/// Mint one contour's elevation as stroke text at the picked anchor.
///
/// One question — which point — so the collected state is the pick and the
/// resolved label, and nothing else. The pick is *told* to the run by
/// `pointer.rs` (the curve under the click and the point on it), and the
/// label is built at `commit` from the live document and handed over in the
/// reply, so a contour that died between the pick and the commit refuses
/// against the state that is actually there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContourLabelTool {
    /// The curve under the click, if the pick named one. Kept as a handle
    /// until `commit` resolves it — generational (invariant 7), so a contour
    /// deleted between the pick and the commit resolves to nothing rather
    /// than to whatever took the slot.
    curve: Option<DrawnCurveId>,
    /// The anchor the pick named: the point on the curve nearest the click.
    /// `None` for a typed point, which is the refusal `commit` composes.
    anchor: Option<glam::DVec3>,
    /// The label, once `commit` resolves it. `None` until it does.
    label: Option<ContourLabel>,
}

impl ContourLabelTool {
    /// The glyph-box height the label draws at, in metres — readable beside a
    /// contour at architectural zoom. A constant until the label *style*
    /// setting the brief reserves arrives; `TOOL-264` names where that record
    /// would live.
    const HEIGHT: f64 = 0.5;

    /// The label the run minted, read by the runner when the run commits —
    /// the way `Tool::context` is read for `Effect::Context`. `None` from a
    /// run that never resolved a contour.
    pub fn label(&self) -> Option<&ContourLabel> {
        self.label.as_ref()
    }
}

impl Tool for ContourLabelTool {
    fn spec() -> CommandSpec {
        CommandSpec::new("ContourLabel")
    }

    /// The pick the run was given, told rather than asked — the same seam
    /// [`Tool::set_selection`] uses, one pick rather than a set. The runner
    /// calls this on the way to the answer; the default no-op is what every
    /// other tool sees.
    fn set_pick(&mut self, curve: DrawnCurveId, at: glam::DVec3) {
        self.curve = Some(curve);
        self.anchor = Some(at);
    }

    fn begin(&mut self) -> Step {
        Step::Ask(Prompt::point(
            "Point on the contour to label — click one; a typed point cannot name it",
        ))
    }

    fn advance(&mut self, answer: &Answer) -> Step {
        // A point is the only answer a point prompt resolves to. Anything else
        // is the seam's "an answer the tool did not ask for": the honest
        // response is to ask again.
        match answer {
            Answer::Point(_) => Step::Commit,
            _ => Step::Ask(Prompt::point("Point on the contour to label — click one")),
        }
    }

    /// The workspace is where the resolution lives: the document is not
    /// readable from `advance`, and the level read is a document read, so the
    /// refusal names the live state rather than the pick's memory of it.
    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        // A typed point names no curve, and a label cannot be placed on a
        // contour nobody pointed at — refused with the sentence that says so,
        // not silently anchored to nothing.
        let (Some(id), Some(anchor)) = (self.curve, self.anchor) else {
            return Err(ToolError::NoContourPicked);
        };
        let document = &workspace.state.document;
        let curve = document.curve(id).ok_or(ToolError::SelectedCurveGone)?;
        // Irrefutable today, and written so the day `DrawnCurve::Arc` is
        // minted this stops compiling — the same guard `draw_curves` and the
        // pick keep, for the same reason.
        let DrawnCurve::Polyline(polyline) = curve;

        // A contour is level-constant and parented to a Site. The parentage is
        // the command's own gate: a free-standing level line is a drawn line,
        // and labelling it an elevation is the silent wrongness the refusal
        // stops being. `draw_curves` reads the same parentage for the
        // hide/show cascade, so the two agree about what a contour is.
        if document.curve_site(id).is_none() {
            return Err(ToolError::NotAContour);
        }
        let level =
            contour_level(polyline, workspace.tol.linear()).ok_or(ToolError::NotAContour)?;

        let unit = document.display_unit();
        self.label = Some(ContourLabel {
            at: anchor,
            height: Self::HEIGHT,
            text: contour_label_format(level, unit),
        });
        // The model did not change: the label is annotation, minted fresh and
        // carried to the overlay, and the undo ring holds only what changed.
        Ok(Effect::Nothing)
    }
}

/// The one level a contour chain sits at, or `None` for a chain that is not
/// level-constant — the seam `contour.rs` names, read off the corners.
///
/// Free rather than a method, and over the polyline alone, so the read is
/// testable with no tool and no document — and so the honesty of it is stated
/// once: every corner of one contour is at one level by construction, so the
/// first answers for the chain, and a polyline that is not level-constant is
/// not a contour whatever it is parented to.
fn contour_level(polyline: &crate::model::Polyline, linear: f64) -> Option<f64> {
    let first = polyline.points().first()?;
    polyline
        .points()
        .iter()
        .all(|p| (p.z - first.z).abs() <= linear)
        .then_some(first.z)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::history::Snapshot;
    use crate::command::tools::mint::FeatureSeq;
    use crate::command::tools::Workspace;
    use crate::model::{DrawnCurve, DrawnCurveId, ElementClass};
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

        /// A level-constant contour at elevation `z`, parented to a Site the
        /// way `Contour` mints it.
        fn contour_at(&mut self, z: f64) -> DrawnCurveId {
            let tol = *self.state.document.tolerance();
            let curve = DrawnCurve::polyline(
                vec![
                    DVec3::new(0.0, 0.0, z),
                    DVec3::new(4.0, 0.0, z),
                    DVec3::new(4.0, 4.0, z),
                ],
                &tol,
            )
            .expect("a chain");
            let id = self.state.document.add_curve(curve);
            let site = self.state.document.add_element(ElementClass::Site);
            self.state.document.set_curve_site(id, Some(site));
            id
        }

        /// A drawn line at one level but parented to nothing.
        fn line_at(&mut self, z: f64) -> DrawnCurveId {
            let tol = *self.state.document.tolerance();
            let curve =
                DrawnCurve::polyline(vec![DVec3::new(0.0, 0.0, z), DVec3::new(4.0, 0.0, z)], &tol)
                    .expect("a line");
            self.state.document.add_curve(curve)
        }

        /// A chain whose corners are not at one level.
        fn ramp(&mut self) -> DrawnCurveId {
            let tol = *self.state.document.tolerance();
            let curve = DrawnCurve::polyline(
                vec![
                    DVec3::new(0.0, 0.0, 0.0),
                    DVec3::new(4.0, 0.0, 1.0),
                    DVec3::new(4.0, 4.0, 2.0),
                ],
                &tol,
            )
            .expect("a chain");
            let id = self.state.document.add_curve(curve);
            let site = self.state.document.add_element(ElementClass::Site);
            self.state.document.set_curve_site(id, Some(site));
            id
        }
    }

    /// The row's "done looks like": a picked contour at a known level produces
    /// a label at the picked anchor, and the level is read off the chain — the
    /// seam, never a second extraction.
    #[test]
    fn a_picked_contour_produces_a_label_at_the_anchor() {
        let mut bench = Bench::default();
        let contour = bench.contour_at(12.5);
        let anchor = DVec3::new(2.0, 0.0, 12.5);
        let mut tool = ContourLabelTool::default();
        tool.set_pick(contour, anchor);
        assert!(matches!(tool.begin(), Step::Ask(_)));
        let step = tool.advance(&Answer::Point(anchor));
        assert!(matches!(step, Step::Commit));
        let effect = tool
            .commit(&mut bench.workspace())
            .expect("a contour labels");
        assert_eq!(effect, Effect::Nothing, "the label is annotation");
        let label = tool.label().expect("a label was minted");
        assert_eq!(label.at, anchor, "the label sits at the picked anchor");
        assert_eq!(label.text, "12.5", "the level read off the chain");
    }

    /// The level comes off the chain's corners, not a re-walk of any grid:
    /// a contour minted at a level labels at that level even with no terrain
    /// in the document to re-derive it from.
    #[test]
    fn the_level_is_read_off_the_chain_not_recomputed() {
        let mut bench = Bench::default();
        // No Site solid, no heightfield: the only level anywhere is the one
        // the chain's own corners carry.
        let contour = bench.contour_at(1000.0);
        let anchor = DVec3::new(2.0, 0.0, 1000.0);
        let mut tool = ContourLabelTool::default();
        tool.set_pick(contour, anchor);
        let _ = tool.begin();
        let _ = tool.advance(&Answer::Point(anchor));
        tool.commit(&mut bench.workspace()).expect("labels");
        assert_eq!(tool.label().expect("minted").text, "1000");
    }

    /// A non-contour curve — a free-standing level line, or a chain that is
    /// not level-constant — is refused with a sentence, not silently labelled.
    #[test]
    fn a_non_contour_curve_is_refused_with_a_sentence() {
        // Free-standing level line: not parented to a Site.
        let mut bench = Bench::default();
        let line = bench.line_at(5.0);
        let mut tool = ContourLabelTool::default();
        tool.set_pick(line, DVec3::new(2.0, 0.0, 5.0));
        let _ = tool.begin();
        let _ = tool.advance(&Answer::Point(DVec3::new(2.0, 0.0, 5.0)));
        let error = tool
            .commit(&mut bench.workspace())
            .expect_err("a drawn line is not a contour");
        assert!(matches!(error, ToolError::NotAContour));
        assert!(error.to_string().contains("not a contour"), "{error}");

        // A ramp: parented, but not level-constant.
        let mut bench = Bench::default();
        let ramp = bench.ramp();
        let mut tool = ContourLabelTool::default();
        tool.set_pick(ramp, DVec3::new(2.0, 0.0, 0.5));
        let _ = tool.begin();
        let _ = tool.advance(&Answer::Point(DVec3::new(2.0, 0.0, 0.5)));
        let error = tool
            .commit(&mut bench.workspace())
            .expect_err("a ramp is not a contour");
        assert!(matches!(error, ToolError::NotAContour));
    }

    /// A typed point names no contour, and is refused with the sentence that
    /// says so — not silently anchored to nothing.
    #[test]
    fn a_typed_point_is_refused_for_naming_no_contour() {
        let mut bench = Bench::default();
        let _contour = bench.contour_at(5.0);
        let mut tool = ContourLabelTool::default();
        let _ = tool.begin();
        // No `set_pick`: a typed `5,5` answers the point prompt with no curve.
        let _ = tool.advance(&Answer::Point(DVec3::new(5.0, 5.0, 0.0)));
        let error = tool
            .commit(&mut bench.workspace())
            .expect_err("a typed point names no contour");
        assert!(matches!(error, ToolError::NoContourPicked));
        assert!(error.to_string().contains("click"), "{error}");
    }

    /// A contour deleted between the pick and the commit resolves to nothing —
    /// generational, so it reads as gone rather than as a survivor.
    #[test]
    fn a_contour_gone_by_commit_is_refused() {
        let mut bench = Bench::default();
        let contour = bench.contour_at(5.0);
        let anchor = DVec3::new(2.0, 0.0, 5.0);
        let mut tool = ContourLabelTool::default();
        tool.set_pick(contour, anchor);
        let _ = tool.begin();
        let _ = tool.advance(&Answer::Point(anchor));
        assert!(bench.state.document.remove_curve(contour));
        let error = tool
            .commit(&mut bench.workspace())
            .expect_err("a dead contour refuses");
        assert!(matches!(error, ToolError::SelectedCurveGone));
    }
}
