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
    /// The `Height=` magnitude as captured, in the display unit (`TOOL-264`).
    /// Parsed at `set_option`, where a value that is not a number composes
    /// the refusal the run returns at commit (`TOOL-270` — a `log::warn` was
    /// the loudest surface this row could write before the variant existed).
    /// Converted to metres at commit, which is where the document declaring
    /// the unit is readable. A bare `Height=` sets nothing.
    height: Option<OptionCapture<f64>>,
    /// The `Decimals=` count as captured (`TOOL-264`), the same shape: a
    /// count that does not parse composes the refusal, and a bare
    /// `Decimals=` sets nothing.
    decimals: Option<OptionCapture<u8>>,
}

/// What one `set_option` call recorded (`TOOL-270`): the parsed value, or
/// the refusal the run composes for a value that would not parse.
///
/// Carried rather than dropped so the sentence travels with the run to
/// `commit` — `set_option`'s signature does not return an error (a capture
/// is a recording, not a refusal: the run that mistypes an option may still
/// have its pick to answer, and the answer to the run is the refusal at the
/// point the run would act). The value half keeps the parse *as typed* (the
/// height is a display-unit magnitude, converted at commit where the unit is
/// readable), so a good option costs exactly what the drop did.
#[derive(Clone, Debug, PartialEq)]
enum OptionCapture<T> {
    /// The value parsed.
    Value(T),
    /// The value did not parse; the refusal the run returns at commit.
    Refusal(ToolError),
}

impl<T> OptionCapture<T> {
    /// The capture of one option's parse: `Value` on success, `Refusal` with
    /// the [`ToolError::BadOption`] sentence on failure. `None` (a bare
    /// `Key=`) composes no capture at all — the caller's `Option` layer.
    fn parse(key: &'static str, expects: &'static str, typed: &str) -> Self
    where
        T: std::str::FromStr,
    {
        match typed.parse::<T>() {
            Ok(value) => Self::Value(value),
            Err(_) => Self::Refusal(ToolError::BadOption {
                key,
                expects,
                typed: typed.to_string(),
            }),
        }
    }
}

impl ContourLabelTool {
    /// The `Height=` option's canonical name, registered in [`Tool::spec`].
    const HEIGHT: &'static str = "Height";
    /// The `Decimals=` option's canonical name, registered in [`Tool::spec`].
    const DECIMALS: &'static str = "Decimals";

    /// The label the run minted, read by the runner when the run commits —
    /// the way `Tool::context` is read for `Effect::Context`. `None` from a
    /// run that never resolved a contour.
    pub fn label(&self) -> Option<&ContourLabel> {
        self.label.as_ref()
    }
}

impl Tool for ContourLabelTool {
    fn spec() -> CommandSpec {
        // `TOOL-264`: `Height=` and `Decimals=` write the document's label
        // style, the additive settings beside `contour_index`. No alias on
        // the command itself: `ContourL` resolves it by unique prefix, and
        // D12 makes the reservation the right way round.
        CommandSpec::new("ContourLabel")
            .option(Self::HEIGHT)
            .option(Self::DECIMALS)
    }

    /// The pick the run was given, told rather than asked — the same seam
    /// [`Tool::set_selection`] uses, one pick rather than a set. The runner
    /// calls this on the way to the answer; the default no-op is what every
    /// other tool sees. An element pick is not this tool's to read.
    fn set_pick(&mut self, pick: super::Pick) {
        if let super::Pick::Curve { curve, at } = pick {
            self.curve = Some(curve);
            self.anchor = Some(at);
        }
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

    /// `Height=` and `Decimals=` (`TOOL-264`): the label style the run draws
    /// at, written to the document at commit.
    ///
    /// A value that is not a number (the height) or not a whole-number count
    /// (the decimals) composes a [`ToolError::BadOption`] the capture carries
    /// to commit (`TOOL-270`), where the run refuses with the typed text
    /// quoted — leaving the document's style untouched. `TOOL-264`'s surface
    /// was a console `log::warn`, the loudest sentence this row could write
    /// while the error enum was no tool row's to extend; the variant makes
    /// the refusal one the user reads.
    ///
    /// The height is kept **as the typed magnitude**, converted against the
    /// display unit at commit: `set_option` holds no document, and the unit
    /// is a document property, so the conversion's factor is readable only
    /// where the level read already is. That is the same seam that keeps the
    /// level read in `commit` rather than in `advance`.
    fn set_option(&mut self, key: &str, value: Option<&str>) {
        if key.eq_ignore_ascii_case(Self::HEIGHT) {
            self.height =
                value.map(|typed| OptionCapture::parse(Self::HEIGHT, "a length", typed.trim()));
            return;
        }
        if key.eq_ignore_ascii_case(Self::DECIMALS) {
            self.decimals = value.map(|typed| {
                OptionCapture::parse(Self::DECIMALS, "a whole-number count", typed.trim())
            });
        }
    }

    /// The workspace is where the resolution lives: the document is not
    /// readable from `advance`, and the level read is a document read, so the
    /// refusal names the live state rather than the pick's memory of it.
    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        // An option whose value would not parse refuses the run with the
        // typed text quoted, and no label mints (`TOOL-270`): the sentence is
        // composed at the capture and carried here, the way every refusal
        // reaches the user — rather than the value being silently ignored,
        // which is `TOOL-264`'s `log::warn` half. A bad option is not the
        // run's data the way the pick is, so the gate reads the capture, not
        // the document.
        if let Some(OptionCapture::Refusal(error)) = &self.height {
            return Err(error.clone());
        }
        if let Some(OptionCapture::Refusal(error)) = &self.decimals {
            return Err(error.clone());
        }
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

        // The style this label mints at (`TOOL-264`): the document's record,
        // with the run's typed options applied over it. A `Height=` typed in
        // the display unit converts to metres here — the document that
        // declares the unit is readable only now — and both halves write back
        // through the checked door, so the next label mints at the style this
        // one set. A set option makes the run report `Effect::Model`, so the
        // write takes the run's one undo record (`contour_index`'s own ride):
        // undo restores the style with the pick that wrote it.
        let unit = document.display_unit();
        let (mut height, mut decimals) = document.contour_label_style();
        if let Some(OptionCapture::Value(magnitude)) = self.height {
            height = unit.convert_to_metres(magnitude, 1);
        }
        if let Some(OptionCapture::Value(count)) = self.decimals {
            decimals = count;
        }
        let styled = if self.height.is_some() || self.decimals.is_some() {
            // The refusal gate above took the non-number, so what is left to
            // refuse here is a magnitude whose conversion overflows — metres
            // are finite at any scale anyone models at (D8 bounds ~1e4 m),
            // but a display unit of millimetres against a typed 1e300 mm is
            // not. The door refusing leaves the document's style untouched
            // and the label minting at the style that was there.
            workspace
                .state
                .document
                .set_contour_label_style(height, decimals)
        } else {
            false
        };
        // The document's record is what the label draws at: the style just
        // written when the write landed, the one that was there otherwise.
        let (height, decimals) = workspace.state.document.contour_label_style();
        self.label = Some(ContourLabel {
            at: anchor,
            height,
            text: contour_label_format(level, unit, decimals),
        });
        // A label with no style write is annotation and nothing more
        // (`TOOL-262`): the undo ring holds only what changed, and nothing
        // did. A style write IS a document change — a view setting rather
        // than geometry, exactly `contour_index`'s kind — so it reports
        // `Model` and takes the run's one record. The label still lands in
        // the overlay either way: `settle`'s hand-off is not gated on the
        // effect, and `follow_the_model` on a settings-only change re-adopts
        // the solids the document still references, which is the same
        // re-seat a section store already pays (`5.2`).
        Ok(match styled {
            true => Effect::Model,
            false => Effect::Nothing,
        })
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
    use crate::model::{Document, DrawnCurve, DrawnCurveId, ElementClass};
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
        tool.set_pick(crate::command::tools::Pick::Curve {
            curve: contour,
            at: anchor,
        });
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
        // With no style option typed, the label mints at the document's
        // default style (`TOOL-264`): the half-metre box the constant drew at
        // before the setting existed.
        assert_eq!(
            label.height,
            Document::DEFAULT_CONTOUR_LABEL_STYLE.0,
            "the default height is the one labels already drew at"
        );
    }

    /// `TOOL-264`'s done: a changed height changes the label's box, a changed
    /// decimals changes the formatted text, and the settings land on the
    /// document as a `Snapshot` ride — the run reports `Model` so undo
    /// restores them with the pick that wrote them.
    #[test]
    fn the_style_options_write_the_document_and_style_the_label() {
        let mut bench = Bench::default();
        let contour = bench.contour_at(12.345);
        let anchor = DVec3::new(2.0, 0.0, 12.345);
        let mut tool = ContourLabelTool::default();
        tool.set_pick(crate::command::tools::Pick::Curve {
            curve: contour,
            at: anchor,
        });
        let _ = tool.begin();
        // Typed the way the session hands them over: `Height=2` in the
        // document's display unit (metres here), `Decimals=1` a bare count.
        tool.set_option("Height", Some("2"));
        tool.set_option("Decimals", Some("1"));
        let _ = tool.advance(&Answer::Point(anchor));
        let effect = tool.commit(&mut bench.workspace()).expect("labels");
        assert_eq!(
            effect,
            Effect::Model,
            "a style write takes the run's one record, like `contour_index`"
        );
        let label = tool.label().expect("a label was minted");
        assert_eq!(label.height, 2.0, "the typed height, in metres");
        assert_eq!(label.text, "12.3", "the typed decimals, zeros trimmed");
        // And the document holds what the next label mints at.
        assert_eq!(
            bench.state.document.contour_label_style(),
            (2.0, 1),
            "the style rode the Snapshot like `contour_index` does"
        );
    }

    /// A `Height=` typed under a millimetre document converts like every
    /// typed length: `Height=500` under mm is the half-metre box, not 500 m.
    #[test]
    fn the_height_option_reads_in_the_display_unit() {
        let mut bench = Bench::default();
        bench
            .state
            .document
            .set_display_unit(crate::model::Unit::Millimetre);
        let contour = bench.contour_at(5.0);
        let anchor = DVec3::new(2.0, 0.0, 5.0);
        let mut tool = ContourLabelTool::default();
        tool.set_pick(crate::command::tools::Pick::Curve {
            curve: contour,
            at: anchor,
        });
        let _ = tool.begin();
        tool.set_option("Height", Some("500"));
        let _ = tool.advance(&Answer::Point(anchor));
        tool.commit(&mut bench.workspace()).expect("labels");
        assert_eq!(tool.label().expect("minted").height, 0.5);
        assert_eq!(
            bench.state.document.contour_label_style().0,
            0.5,
            "stored in metres, the storage unit (D8)"
        );
    }

    /// An option that is not a number refuses the run with the typed text
    /// quoted, mints no label, and leaves the document's style untouched
    /// (`TOOL-270`'s done) — the sentence `TOOL-264` could only log.
    #[test]
    fn an_option_that_is_not_a_number_refuses_the_run() {
        let mut bench = Bench::default();
        let contour = bench.contour_at(5.0);
        let anchor = DVec3::new(2.0, 0.0, 5.0);
        let mut tool = ContourLabelTool::default();
        tool.set_pick(crate::command::tools::Pick::Curve {
            curve: contour,
            at: anchor,
        });
        let _ = tool.begin();
        tool.set_option("Height", Some("tall"));
        let _ = tool.advance(&Answer::Point(anchor));
        let error = tool
            .commit(&mut bench.workspace())
            .expect_err("a non-number height refuses");
        assert_eq!(
            error.to_string(),
            "Height= expects a length, got `tall`",
            "the refusal quotes what was typed"
        );
        assert!(tool.label().is_none(), "no label mints off a refused run");
        assert_eq!(
            bench.state.document.contour_label_style(),
            Document::DEFAULT_CONTOUR_LABEL_STYLE,
            "the document's style is untouched"
        );

        // The decimals half, the same shape.
        let mut tool = ContourLabelTool::default();
        tool.set_pick(crate::command::tools::Pick::Curve {
            curve: contour,
            at: anchor,
        });
        let _ = tool.begin();
        tool.set_option("Decimals", Some("few"));
        let _ = tool.advance(&Answer::Point(anchor));
        let error = tool
            .commit(&mut bench.workspace())
            .expect_err("a non-number count refuses");
        assert_eq!(
            error.to_string(),
            "Decimals= expects a whole-number count, got `few`"
        );
        assert!(tool.label().is_none());
        assert_eq!(
            bench.state.document.contour_label_style(),
            Document::DEFAULT_CONTOUR_LABEL_STYLE
        );
    }

    /// A run that sets no option keeps the document's style as it found it —
    /// and a document whose style was set earlier mints the label at that
    /// style, which is the record outliving the run that wrote it.
    #[test]
    fn the_document_style_styles_the_label_no_option_typed() {
        let mut bench = Bench::default();
        assert!(bench.state.document.set_contour_label_style(1.25, 2));
        let contour = bench.contour_at(7.654);
        let anchor = DVec3::new(2.0, 0.0, 7.654);
        let mut tool = ContourLabelTool::default();
        tool.set_pick(crate::command::tools::Pick::Curve {
            curve: contour,
            at: anchor,
        });
        let _ = tool.begin();
        let _ = tool.advance(&Answer::Point(anchor));
        let effect = tool.commit(&mut bench.workspace()).expect("labels");
        assert_eq!(
            effect,
            Effect::Nothing,
            "no option typed, nothing to record"
        );
        let label = tool.label().expect("minted");
        assert_eq!(label.height, 1.25, "the document's height, not a constant");
        assert_eq!(label.text, "7.65", "the document's decimals");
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
        tool.set_pick(crate::command::tools::Pick::Curve {
            curve: contour,
            at: anchor,
        });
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
        tool.set_pick(crate::command::tools::Pick::Curve {
            curve: line,
            at: DVec3::new(2.0, 0.0, 5.0),
        });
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
        tool.set_pick(crate::command::tools::Pick::Curve {
            curve: ramp,
            at: DVec3::new(2.0, 0.0, 0.5),
        });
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
        tool.set_pick(crate::command::tools::Pick::Curve {
            curve: contour,
            at: anchor,
        });
        let _ = tool.begin();
        let _ = tool.advance(&Answer::Point(anchor));
        assert!(bench.state.document.remove_curve(contour));
        let error = tool
            .commit(&mut bench.workspace())
            .expect_err("a dead contour refuses");
        assert!(matches!(error, ToolError::SelectedCurveGone));
    }
}
