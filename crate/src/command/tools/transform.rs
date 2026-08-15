//! `Move` and `Copy` — the two typed transform commands. Task `4.6`.
//!
//! # Why a tool and not a performed command
//!
//! The registry held no transform verb at all: the gumball (`4.3`, `4.5`) was
//! the only way to move anything, and a gumball is a *gesture* — an architect
//! does not drag a wall roughly into place, they type `Move`, pick a base point
//! and place by snap or typed coordinate. Precision is the whole feature, so
//! both verbs go through `3.2`'s tool contract rather than being performed by
//! the app the way `Delete` and `Level` are (`wasm_api/commands.rs`):
//!
//! - a [`Tool`] asks with a [`Prompt`], and a point prompt is the *only* thing
//!   `wasm_api/pointer.rs` will answer with a click. A performed command runs
//!   past the runner, and [`ToolRunner::answer`](super::runner::ToolRunner::answer)
//!   deliberately does nothing when no tool is running — so a `Move` performed
//!   the way `Units` is could be typed at but never *picked* at, which is
//!   exactly the half that matters;
//! - the seam a tool asks across (see the module docs of
//!   [`super`]) means osnaps, Ortho, typed absolute/relative/polar coordinates
//!   and `1.7`'s unit scaling all reach these two verbs with no work here.
//!   `r5,0,0` at the second prompt is a typed displacement, which is how a
//!   distance is entered exactly today;
//! - the runner's one-undo-record-per-command rule then applies structurally.
//!
//! # The shape both verbs share
//!
//! Base point, then second point; the displacement between them is what is
//! spent. That is deliberately the acquisition `Rotate`, `Scale` and `Mirror`
//! reuse (**D12**) — a base point plus one more answer — so it lives in
//! [`Displace`], which those verbs extend rather than copy. The named extension
//! left open is Rhino's mid-drag numeric distance, where a typed number is read
//! along the direction the cursor indicates: that needs a live cursor direction
//! at the prompt, which is `3.4`'s acquisition state and not a tool's.
//!
//! # What each verb spends the displacement on
//!
//! | Selected | `Move` | `Copy` |
//! | --- | --- | --- |
//! | an element | [`transform_solid`], then re-point the element | [`copy_element`] |
//! | a drawn curve | its corners, translated | a second curve at the image |
//!
//! Both walk *the selection* generically — [`Selection`] is slices of both
//! kinds — so `2.12`'s multi-select arrives without editing this file, and a
//! selected curve moves for the same reason `Delete` deletes one (`2.9`):
//! "what is selected" is one idea, not two commands.
//!
//! # Two things this file is honest about rather than quiet about
//!
//! **A moved curve keeps its handle** since `4.11`, and the reason it is worth
//! a paragraph is what it took: `4.6` shipped the move as add-then-remove
//! because the model had no in-place curve edit, so a `Move` spent the
//! [`DrawnCurveId`] the user had selected — and an id is identity (invariant
//! 7), so the app's selection was pruned rather than followed and any future
//! reference to a curve (a dimension, a `Loft` between two named curves) would
//! have been broken by the one operation that only changes where a thing is.
//! [`Document::curve_mut`] and
//! [`DrawnCurve::transform`](crate::model::DrawnCurve::transform) are that
//! path, and [`place_curve`] below is the only caller so far. The prune in
//! `wasm_api/commands.rs#follow_the_model` stays: an undo can still kill a
//! selected curve.
//!
//! **[`copy_element`] is a second duplication path today, and it is the one
//! that should survive.** `4.5` factored the gesture's clone step into
//! `wasm_api/gumball.rs#App::apply_copy` so this row could call it, and a
//! `#[cfg(target_arch = "wasm32")]` file is unreachable from a pure module
//! (invariant 1) — so the step is re-stated here instead, *purely*, where D40
//! lets it be tested at all. The policy is `4.5`'s, unchanged and re-argued at
//! [`copy_element`]; the follow-up row makes `apply_copy` delegate here, which
//! is the direction that ends with one path rather than two.

use super::{Effect, Selection, Step, Tool, ToolError, Workspace};
use crate::command::registry::CommandSpec;
use crate::command::session::{Answer, Prompt};
use crate::kernel::ops::transform::{copy_solid, transform_solid};
use crate::kernel::tol::Tolerance;
use crate::kernel::topo::SolidId;
use crate::model::{Document, DrawnCurveId, ElementId, GeometryError};
use glam::{DAffine3, DVec3};

/// Which verb a [`Displace`] is collecting for.
///
/// The two tools differ in exactly one step — whether the image replaces the
/// source or joins it — and agree on everything around it: the same two
/// prompts, the same selection, the same refusals, the same rollback. Two
/// copies of that would drift the first time either grew a step, and the half
/// that drifted would be the one nobody typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verb {
    /// The source moves: its geometry is replaced by the image.
    Move,
    /// The source stays and a duplicate appears at the image.
    Copy,
}

impl Verb {
    /// The prompt for the base point.
    ///
    /// Rhino's wording, because the command is Rhino's: a user who knows
    /// "Point to move from" should not have to learn a second phrasing.
    const fn base_prompt(self) -> &'static str {
        match self {
            Self::Move => "Point to move from",
            Self::Copy => "Point to copy from",
        }
    }

    /// The prompt for the second point.
    const fn second_prompt(self) -> &'static str {
        match self {
            Self::Move => "Point to move to",
            Self::Copy => "Point to copy to",
        }
    }
}

/// The base point, the second point, and what they are about: the acquisition
/// `Move` and `Copy` share, and the one `Rotate`, `Scale` and `Mirror` extend.
///
/// The state is the two points and the selection, which is also the whole state
/// machine: what it asks next is a function of which of them it has, so there is
/// no mode field that could disagree with them ([`Line`](super::Line)'s shape).
#[derive(Clone, Debug, Default, PartialEq)]
struct Displace {
    /// The base point, `None` until picked.
    from: Option<DVec3>,
    /// The second point, `None` until picked. The displacement is the
    /// difference, so a *relative* coordinate typed here (`r5,0,0`) is a typed
    /// distance and needs no second syntax.
    to: Option<DVec3>,
    /// The curves selected when the run started, kept as handles until commit
    /// resolves them against the document (invariant 7: an id can die in
    /// between, and the honest answer is a refusal).
    curves: Vec<DrawnCurveId>,
    /// The elements selected when the run started, on the same terms.
    elements: Vec<ElementId>,
}

impl Displace {
    /// Nothing is selected, so there is nothing either point could be about.
    fn nothing_selected(&self) -> bool {
        self.curves.is_empty() && self.elements.is_empty()
    }

    /// The prompt for whichever point is still missing.
    ///
    /// **[`Step::Commit`] with nothing selected, before either question.**
    /// Aurora has no "select objects" prompt mode to fall into — while a
    /// command runs, a click answers a point prompt rather than selecting
    /// (`wasm_api/pointer.rs` states that rule and reserves the other reading)
    /// — so asking twice would collect two points the command could not spend.
    /// The refusal is [`ToolError::NothingSelected`], raised at commit because
    /// that is the only place a tool may refuse.
    fn next_step(&self, verb: Verb) -> Step {
        if self.nothing_selected() {
            return Step::Commit;
        }
        match (self.from, self.to) {
            (None, _) => Step::Ask(Prompt::point(verb.base_prompt())),
            (Some(_), None) => Step::Ask(Prompt::point(verb.second_prompt())),
            (Some(_), Some(_)) => Step::Commit,
        }
    }

    /// Take one answer, ignoring one that is not a point.
    ///
    /// Re-asking rather than guessing: both prompts are `Expect::Point`, so the
    /// session refuses anything else before it becomes an [`Answer`], and a tool
    /// still has to be total for the seam a click and a future inference engine
    /// answer through.
    fn advance(&mut self, answer: &Answer, verb: Verb) -> Step {
        if let Answer::Point(point) = answer {
            match self.from {
                None => self.from = Some(*point),
                Some(_) => self.to = Some(*point),
            }
        }
        self.next_step(verb)
    }

    /// Take the selection this run is about.
    fn set_selection(&mut self, selection: Selection<'_>) {
        self.curves = selection.curves.to_vec();
        self.elements = selection.elements.to_vec();
    }

    /// Apply the collected displacement, or say why not.
    ///
    /// **Everything or nothing.** The snapshot is cloned before the first write
    /// and restored on any refusal, which is `4.3`'s rule at
    /// `App::end_gumball_drag` and is load-bearing rather than tidy: between
    /// [`transform_solid`] removing the source and
    /// [`Element::set_solid`](crate::model::Element::set_solid) accepting the
    /// image, an element points at a dead handle — geometry that silently
    /// vanishes — and with several things selected the second refusal would
    /// leave the first already moved. Restoring costs one clone on the path that
    /// was about to take an undo record anyway.
    ///
    /// **The [`FeatureSeq`](super::FeatureSeq) is deliberately not rolled
    /// back.** It is monotonic and outside the undo ring on purpose: a burnt id
    /// costs a number, a reused one costs two derivations the same
    /// [`PersistentName`](crate::kernel::topo::id::PersistentName).
    fn apply(&self, workspace: &mut Workspace<'_>, verb: Verb) -> Result<Effect, ToolError> {
        let (Some(from), Some(to)) = (self.from, self.to) else {
            if self.nothing_selected() {
                return Err(ToolError::NothingSelected);
            }
            // Enter at either prompt ends the command with nothing done, which
            // is Rhino's behaviour and not an error to report.
            return Ok(Effect::Nothing);
        };
        let vector = to - from;
        if verb == Verb::Move && vector == DVec3::ZERO {
            // A move that measured nothing costs nothing — `4.3`'s gate,
            // compared exactly because the two points came from one
            // acquisition path and an identical pair is what "the user picked
            // the same point twice" looks like. A *copy* in place is a
            // different thing: it is a legitimate request, and `0.4o` accepts
            // the identity transform for exactly this call.
            return Ok(Effect::Nothing);
        }

        let trans = DAffine3::from_translation(vector);
        let rollback = workspace.state.clone();
        match self.place(workspace, trans, verb) {
            Ok(()) => Ok(Effect::Model),
            Err(error) => {
                *workspace.state = rollback;
                Err(error)
            }
        }
    }

    /// The write half of [`Displace::apply`], every failure one `?` from that
    /// function's rollback.
    ///
    /// Elements first, then curves; within each, selection order. The order is
    /// unobservable while the app selects one thing at a time, and it is fixed
    /// rather than left to a `HashMap` walk so that `2.12`'s set does not make
    /// the refusal a caller sees depend on iteration order.
    fn place(
        &self,
        workspace: &mut Workspace<'_>,
        trans: DAffine3,
        verb: Verb,
    ) -> Result<(), ToolError> {
        for &element in &self.elements {
            match verb {
                Verb::Move => move_element(workspace, element, trans)?,
                // Two elements naming one solid would be duplicated twice,
                // which is right: each is its own element and each gets its own
                // copy. A *move* of that pair refuses instead, because
                // `transform_solid` consumes the source — `DeadSolid` on the
                // second, and the rollback puts the first back.
                Verb::Copy => {
                    copy_element(workspace, element, trans)?;
                }
            }
        }
        let tol = workspace.tol;
        for &curve in &self.curves {
            place_curve(&mut workspace.state.document, curve, trans, &tol, verb)?;
        }
        Ok(())
    }
}

/// Move `element`'s solid to its image under `trans` and re-point the element at
/// it.
///
/// The typed half of `4.3`'s `App::apply_move`, in the pure layer: the kernel op
/// builds the image and removes the source, so the element must be re-pointed
/// before anyone else reads it — which is why the caller's rollback wraps both
/// halves rather than each.
fn move_element(
    workspace: &mut Workspace<'_>,
    element: ElementId,
    trans: DAffine3,
) -> Result<(), ToolError> {
    let solid = solid_of(&workspace.state.document, element)?;
    let image = transform_solid(&mut workspace.state.topology, solid, trans, &workspace.tol)?;
    workspace
        .state
        .document
        .element_mut(element)
        .ok_or(ToolError::SelectedObjectGone)?
        .set_solid(Some(image))
        // Refused for a `Provenance::Derived` element, whose geometry is
        // regeneration's to write and not a command's (**D25**). The rollback
        // above is what makes checking it *here*, after the image exists,
        // equivalent to checking it first. `NotASite` is `replace_site_solid`'s
        // refusal (`TOOL-196`), unreachable through `set_solid` — matched so
        // this arm stays honest if the error ever gains a reachable variant.
        .map_err(|error| match error {
            GeometryError::Derived => ToolError::DerivedObject,
            GeometryError::NotASite => unreachable!("set_solid refuses only Derived"),
        })
}

/// What a duplication produced.
///
/// Both halves, because both callers need both: the element is what the
/// document holds and the solid is what a selection re-seats by (`4.5`'s
/// gesture re-seats by [`SolidId`] after the adoption scan re-keys the drawn
/// objects). Returning one and making the caller look up the other would put a
/// fallible read on a path that cannot fail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Copied {
    /// The new element.
    pub element: ElementId,
    /// The solid it references — [`copy_solid`]'s image.
    pub solid: SolidId,
}

/// Duplicate `element` and its solid, putting the copy at `trans`. The source is
/// left exactly as it was.
///
/// **The one duplication step this crate should have**, and the pure one:
/// `4.5`'s `wasm_api/gumball.rs#App::apply_copy` states the same policy in a
/// `#[cfg(target_arch = "wasm32")]` file, where invariant 1 keeps a pure module
/// from calling it and **D40** keeps a `#[cfg(test)]` module from existing. So
/// the tests below are the first that run against this policy at all, and the
/// follow-up row that makes the gesture delegate here leaves one path with one
/// set of tests.
///
/// # What the copy carries, and what it does not (`4.5`'s decisions, unchanged)
///
/// The class, level, placement, visibility, colour override and property sets:
/// a copy is the *same kind of thing* somewhere else, and a user who coloured a
/// column red expects a red column. The geometry is [`copy_solid`]'s image,
/// named as a derivation of a **fresh**
/// [`FeatureId`](crate::kernel::topo::id::FeatureId) from
/// [`Workspace::features`] — the kernel's own condition for the copy being
/// legal, since two live solids carrying one
/// [`PersistentName`](crate::kernel::topo::id::PersistentName) could not be told
/// apart.
///
/// **The name is cleared.** A label is not identity, so copying it is
/// *permitted*; it is refused because the label is what leaves the program —
/// `F5b`'s DXF layers and `F6b`/`F7a`'s IFC key human meaning to it, and a file
/// where two elements both say "Column A3" is a schedule nobody can reconcile.
/// Clearing is also the reversible direction (invariant 8). Nothing is written
/// here to do it: [`Document::add_element`] mints an unnamed element, and this
/// function simply does not copy the name over.
///
/// **Voiding relations are not copied**, so a copied host's openings would not
/// follow it. Nothing in the app creates a void yet, which makes this a stated
/// limitation rather than a defect; the command that first creates one owes the
/// decision.
///
/// # Errors
///
/// [`ToolError::SelectedObjectGone`] if the handle does not resolve or the
/// element has no geometry, [`ToolError::DerivedObject`] for a
/// [`Provenance::Derived`](crate::model::Provenance) source (**D25**: copying
/// regeneration's geometry into an authored element is an `explode` performed as
/// a side effect), and [`ToolError::Transform`] for whatever the kernel refused
/// — notably `AliasedName`, which a body assembled from more than one feature
/// really does produce. **The topology may have been written before the
/// refusal**, so a caller that cannot tolerate that restores a
/// [`Snapshot`](crate::command::history::Snapshot) it took first, as
/// [`Displace::apply`] does.
pub fn copy_element(
    workspace: &mut Workspace<'_>,
    element: ElementId,
    trans: DAffine3,
) -> Result<Copied, ToolError> {
    let source = workspace
        .state
        .document
        .element(element)
        .ok_or(ToolError::SelectedObjectGone)?;
    if source.provenance().is_derived() {
        return Err(ToolError::DerivedObject);
    }
    let solid = source.solid().ok_or(ToolError::SelectedObjectGone)?;
    // Read out before the topology is borrowed mutably, and by value: every one
    // of these is `Copy` but the property sets, so the clone is one `Vec` and
    // not a second borrow to sequence around.
    let (class, level, placement) = (source.class(), source.level(), source.placement());
    let (visible, color) = (source.visible(), source.color_override());
    let properties = source.property_sets().to_vec();

    // Issued before the op that may refuse, and not returned on refusal: see
    // `Displace::apply` on why the sequence is outside the rollback.
    let feature = workspace.features.issue();
    let image = copy_solid(
        &mut workspace.state.topology,
        solid,
        trans,
        feature,
        &workspace.tol,
    )?;

    let copy = workspace.state.document.add_element(class);
    workspace.state.document.assign_level(copy, level);
    let element = workspace
        .state
        .document
        .element_mut(copy)
        .ok_or(ToolError::SelectedObjectGone)?;
    element.set_placement(placement);
    element.set_visible(visible);
    element.set_color_override(color);
    for set in properties {
        element.add_property_set(set);
    }
    // Unreachable: `add_element` mints an `Authored` element and only a derived
    // one refuses geometry. Mapped rather than unwrapped so that a future
    // provenance-carrying constructor turns this into a refusal a user reads.
    element
        .set_solid(Some(image))
        .map_err(|error| match error {
            GeometryError::Derived => ToolError::DerivedObject,
            GeometryError::NotASite => unreachable!("set_solid refuses only Derived"),
        })?;
    Ok(Copied {
        element: copy,
        solid: image,
    })
}

/// The solid `element` references, refusing when the handle is dead or the
/// element carries no geometry.
///
/// One reading for both, because the user's move is the same: select something
/// again. See [`ToolError::SelectedObjectGone`].
fn solid_of(document: &Document, element: ElementId) -> Result<SolidId, ToolError> {
    document
        .element(element)
        .and_then(|element| element.solid())
        .ok_or(ToolError::SelectedObjectGone)
}

/// Put a drawn curve's image under `trans` in the document, and say which
/// curve now carries it.
///
/// **A move is an edit and a copy is a second curve**, which is the whole
/// difference between the arms (`4.11`):
///
/// - [`Verb::Move`] transforms the curve **in place** through
///   [`DrawnCurve::transform`](crate::model::DrawnCurve::transform), so the
///   [`DrawnCurveId`] the caller selected is still the id of the thing it
///   selected. Invariant 7 makes that id the curve's identity, and a move is
///   precisely the operation that must not change identity — until `4.11` this
///   was add-then-remove, which spent the handle and left the app's selection
///   to be pruned rather than kept.
/// - [`Verb::Copy`] transforms a **clone** and adds it, leaving the source
///   exactly as it was. One transform for both, so the closing segment of a
///   ring cannot be dropped by one path and kept by the other.
///
/// Either way the image is re-validated by the model and the refusal is a `?`
/// rather than an `expect`: a translation preserves every distance, so today
/// only a non-finite displacement can fail — but `Scale` shrinking a curve
/// below the join tolerance is the same call with a different matrix, and the
/// caller's rollback is already there for it.
fn place_curve(
    document: &mut Document,
    curve: DrawnCurveId,
    trans: DAffine3,
    tol: &Tolerance,
    verb: Verb,
) -> Result<DrawnCurveId, ToolError> {
    match verb {
        Verb::Move => {
            document
                .curve_mut(curve)
                .ok_or(ToolError::SelectedCurveGone)?
                .transform(trans, tol)?;
            Ok(curve)
        }
        Verb::Copy => {
            // Cloned before it is transformed, so a refusal leaves the source
            // untouched here as well as at the caller's rollback.
            let mut image = document
                .curve(curve)
                .ok_or(ToolError::SelectedCurveGone)?
                .clone();
            image.transform(trans, tol)?;
            Ok(document.add_curve(image))
        }
    }
}

/// `Move` — displace the selection by the vector between two picked points.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MoveTool(Displace);

impl Tool for MoveTool {
    fn spec() -> CommandSpec {
        // No alias. `M` already resolves this by unique prefix, and D12 makes an
        // accepted input impossible to withdraw — so the alias that costs
        // nothing is the one not taken (`Level`'s reasoning, unchanged).
        CommandSpec::new("Move")
    }

    fn begin(&mut self) -> Step {
        self.0.next_step(Verb::Move)
    }

    fn advance(&mut self, answer: &Answer) -> Step {
        self.0.advance(answer, Verb::Move)
    }

    fn set_selection(&mut self, selection: Selection<'_>) {
        self.0.set_selection(selection);
    }

    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        self.0.apply(workspace, Verb::Move)
    }
}

/// `Copy` — duplicate the selection at the vector between two picked points.
///
/// `CopyTool` rather than `Copy`, for [`BoxTool`](super::BoxTool)'s reason and
/// one more: a type called `Copy` would shadow [`std::marker::Copy`] in this
/// module's type namespace, so `#[derive(Copy)]` here would stop meaning what it
/// says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CopyTool(Displace);

impl Tool for CopyTool {
    fn spec() -> CommandSpec {
        CommandSpec::new("Copy")
    }

    fn begin(&mut self) -> Step {
        self.0.next_step(Verb::Copy)
    }

    fn advance(&mut self, answer: &Answer) -> Step {
        self.0.advance(answer, Verb::Copy)
    }

    fn set_selection(&mut self, selection: Selection<'_>) {
        self.0.set_selection(selection);
    }

    fn commit(&mut self, workspace: &mut Workspace<'_>) -> Result<Effect, ToolError> {
        self.0.apply(workspace, Verb::Copy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::history::Snapshot;
    use crate::command::tools::mint::{mint_extrusion, FeatureSeq};
    use crate::command::tools::ElementOptions;
    use crate::kernel::tess::solid_bounds;
    use crate::kernel::topo::{test_shapes, validate_solid, NameIndex};
    use crate::model::{CurveError, DrawnCurve, ElementClass, Level, Polyline, PropertySet};

    /// A document with the pieces a `Workspace` borrows, held apart because it
    /// borrows all of them at once.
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

        /// A 5 x 4 x 3 block minted the way `Box` mints one, so the element,
        /// its solid and its names come from the shipping path rather than from
        /// a fixture that could drift from it.
        fn block(&mut self) -> ElementId {
            let footprint = [
                DVec3::new(0.0, 0.0, 0.0),
                DVec3::new(5.0, 0.0, 0.0),
                DVec3::new(5.0, 4.0, 0.0),
                DVec3::new(0.0, 4.0, 0.0),
            ];
            mint_extrusion(
                &mut self.workspace(),
                &footprint,
                3.0,
                &ElementOptions::default(),
            )
            .expect("the block is a solid")
        }

        fn draw(&mut self, points: &[DVec3], closed: bool) -> DrawnCurveId {
            let tol = *self.state.document.tolerance();
            let curve = if closed {
                DrawnCurve::closed_polyline(points.to_vec(), &tol)
            } else {
                DrawnCurve::polyline(points.to_vec(), &tol)
            }
            .expect("a curve");
            self.state.document.add_curve(curve)
        }

        fn solid_of(&self, element: ElementId) -> SolidId {
            self.state
                .document
                .element(element)
                .expect("the element")
                .solid()
                .expect("geometry")
        }

        fn volume(&self, element: ElementId) -> f64 {
            self.state
                .topology
                .solid_volume(self.solid_of(element))
                .expect("a solid")
        }

        fn bounds(&self, element: ElementId) -> (DVec3, DVec3) {
            solid_bounds(&self.state.topology, self.solid_of(element)).expect("bounds")
        }

        fn only_polyline(&self) -> Polyline {
            assert_eq!(self.state.document.curve_count(), 1);
            let (_, curve) = self.state.document.curves().next().expect("one curve");
            let DrawnCurve::Polyline(polyline) = curve;
            polyline.clone()
        }
    }

    fn point(x: f64, y: f64, z: f64) -> Answer {
        Answer::Point(DVec3::new(x, y, z))
    }

    /// A selection of elements, the way the app hands one over.
    fn elements(ids: &[ElementId]) -> Selection<'_> {
        Selection {
            curves: &[],
            elements: ids,
        }
    }

    fn curves(ids: &[DrawnCurveId]) -> Selection<'_> {
        Selection {
            curves: ids,
            elements: &[],
        }
    }

    /// Drive a tool through both picks and commit it, the way the runner does.
    fn run<T: Tool + Default>(
        bench: &mut Bench,
        selection: Selection<'_>,
        from: DVec3,
        to: DVec3,
    ) -> Result<Effect, ToolError> {
        let mut tool = T::default();
        tool.set_selection(selection);
        tool.begin();
        tool.advance(&Answer::Point(from));
        tool.advance(&Answer::Point(to));
        tool.commit(&mut bench.workspace())
    }

    #[test]
    fn the_two_verbs_answer_to_their_rhino_names_with_no_options() {
        for spec in [MoveTool::spec(), CopyTool::spec()] {
            assert!(
                spec.options().is_empty(),
                "{} declares options",
                spec.name()
            );
        }
        assert_eq!(MoveTool::spec().name(), "Move");
        assert_eq!(CopyTool::spec().name(), "Copy");
    }

    #[test]
    fn each_verb_asks_for_a_base_point_then_a_second_point() {
        let mut bench = Bench::default();
        let selection = [bench.block()];

        let mut mover = MoveTool::default();
        mover.set_selection(elements(&selection));
        assert_eq!(
            mover.begin(),
            Step::Ask(Prompt::point("Point to move from"))
        );
        assert_eq!(
            mover.advance(&point(0.0, 0.0, 0.0)),
            Step::Ask(Prompt::point("Point to move to"))
        );
        assert_eq!(mover.advance(&point(1.0, 0.0, 0.0)), Step::Commit);

        let mut copier = CopyTool::default();
        copier.set_selection(elements(&selection));
        assert_eq!(
            copier.begin(),
            Step::Ask(Prompt::point("Point to copy from"))
        );
        assert_eq!(
            copier.advance(&point(0.0, 0.0, 0.0)),
            Step::Ask(Prompt::point("Point to copy to"))
        );
    }

    /// The subject is the selection, so with nothing selected there is nothing
    /// two points could be about: the command ends at once rather than
    /// collecting picks it cannot spend.
    #[test]
    fn nothing_selected_refuses_before_asking_anything() {
        let mut bench = Bench::default();
        bench.block();
        let before = bench.state.clone();

        let mut mover = MoveTool::default();
        assert_eq!(mover.begin(), Step::Commit, "no question to ask");
        assert_eq!(
            mover.commit(&mut bench.workspace()),
            Err(ToolError::NothingSelected)
        );

        let mut copier = CopyTool::default();
        assert_eq!(copier.begin(), Step::Commit);
        assert_eq!(
            copier.commit(&mut bench.workspace()),
            Err(ToolError::NothingSelected)
        );
        assert_eq!(
            bench.state, before,
            "a refusal writes nothing — and the drawn block is not a subject: \
             what is *selected* is"
        );
    }

    /// The invariant a move has to hold: the solid is the same shape, in a new
    /// place. Volume through the divergence theorem, position through the
    /// bounds — both translated by exactly the displacement.
    #[test]
    fn a_moved_element_keeps_its_volume_and_changes_its_place() {
        let mut bench = Bench::default();
        let element = bench.block();
        let (before_min, before_max) = bench.bounds(element);
        let volume = bench.volume(element);
        let source = bench.solid_of(element);

        let displacement = DVec3::new(2.0, -7.0, 1.5);
        assert_eq!(
            run::<MoveTool>(
                &mut bench,
                elements(&[element]),
                DVec3::new(1.0, 1.0, 0.0),
                DVec3::new(1.0, 1.0, 0.0) + displacement,
            ),
            Ok(Effect::Model)
        );

        assert_eq!(
            bench.state.document.element_count(),
            1,
            "a move mints no element"
        );
        let (after_min, after_max) = bench.bounds(element);
        assert!((after_min - (before_min + displacement)).length() < 1.0e-9);
        assert!((after_max - (before_max + displacement)).length() < 1.0e-9);
        assert!((bench.volume(element) - volume).abs() < 1.0e-9);

        let image = bench.solid_of(element);
        assert_ne!(image, source, "the element points at the image");
        assert!(
            bench.state.topology.solid_volume(source).is_none(),
            "the source handle is dead: a move is not a copy"
        );
        assert_eq!(bench.state.topology.solids().len(), 1);
        let tol = *bench.state.document.tolerance();
        assert!(validate_solid(&bench.state.topology, image, &tol).is_empty());
        assert!(bench.state.document.validate().is_empty());
    }

    /// And a copy leaves the source where it was: two solids, one shape, one
    /// displacement between them.
    #[test]
    fn a_copied_element_leaves_its_source_alone() {
        let mut bench = Bench::default();
        let element = bench.block();
        let (before_min, _) = bench.bounds(element);
        let volume = bench.volume(element);
        let source = bench.solid_of(element);

        let displacement = DVec3::new(9.0, 0.0, 0.0);
        assert_eq!(
            run::<CopyTool>(&mut bench, elements(&[element]), DVec3::ZERO, displacement,),
            Ok(Effect::Model)
        );

        assert_eq!(bench.state.document.element_count(), 2);
        assert_eq!(bench.state.topology.solids().len(), 2);
        assert_eq!(bench.solid_of(element), source, "the source is untouched");
        assert!((bench.bounds(element).0 - before_min).length() < 1.0e-9);

        let copy = bench
            .state
            .document
            .elements()
            .map(|(id, _)| id)
            .find(|&id| id != element)
            .expect("the copy");
        assert!((bench.volume(copy) - volume).abs() < 1.0e-9);
        assert!((bench.bounds(copy).0 - (before_min + displacement)).length() < 1.0e-9);
        let tol = *bench.state.document.tolerance();
        assert!(validate_solid(&bench.state.topology, bench.solid_of(copy), &tol).is_empty());
        assert!(bench.state.document.validate().is_empty());
    }

    /// The copy is the same *kind of thing* somewhere else — `4.5`'s decision,
    /// stated once here because this is the path that can be tested at all.
    #[test]
    fn a_copy_carries_the_source_s_semantics_and_not_its_name() {
        let mut bench = Bench::default();
        let level = bench
            .state
            .document
            .add_level(Level::new("Ground", 0.0).expect("a level"));
        let element = bench.block();
        {
            let source = bench
                .state
                .document
                .element_mut(element)
                .expect("the element");
            source.set_name(Some("Column A3".to_owned()));
            source.set_color_override(Some([12, 34, 56, 255]));
            source.set_visible(false);
            source.add_property_set(PropertySet::new("Pset_Test"));
        }
        bench.state.document.assign_level(element, Some(level));

        assert_eq!(
            run::<CopyTool>(&mut bench, elements(&[element]), DVec3::ZERO, DVec3::X),
            Ok(Effect::Model)
        );

        let copy = bench
            .state
            .document
            .elements()
            .map(|(id, _)| id)
            .find(|&id| id != element)
            .expect("the copy");
        let source = bench.state.document.element(element).expect("the source");
        let copy = bench.state.document.element(copy).expect("the copy");
        assert_eq!(copy.class(), source.class());
        assert_eq!(copy.level(), Some(level));
        assert_eq!(copy.placement(), source.placement());
        assert_eq!(copy.color_override(), source.color_override());
        assert_eq!(copy.visible(), source.visible());
        assert_eq!(copy.property_sets().len(), 1);
        assert_eq!(
            copy.name(),
            None,
            "a duplicated label is two elements claiming one identity"
        );
    }

    /// The kernel's condition for a copy being legal: the image's names are the
    /// copy's own, so nothing in the document answers to two solids.
    #[test]
    fn a_copy_is_reachable_by_name_and_collides_with_nothing() {
        let mut bench = Bench::default();
        let element = bench.block();
        run::<CopyTool>(
            &mut bench,
            elements(&[element]),
            DVec3::ZERO,
            DVec3::X * 6.0,
        )
        .expect("the copy");

        assert_eq!(
            NameIndex::build(&bench.state.topology).collisions(),
            vec![],
            "two live solids may not carry one persistent name"
        );
    }

    /// "Duplicate in place" is a real request, and the identity transform is how
    /// it is spent — `0.4o` accepts it for exactly this call. A *move* of zero
    /// is the opposite: nothing measured, nothing recorded.
    #[test]
    fn a_zero_displacement_duplicates_in_place_but_moves_nothing() {
        let mut bench = Bench::default();
        let element = bench.block();

        assert_eq!(
            run::<CopyTool>(&mut bench, elements(&[element]), DVec3::Y, DVec3::Y),
            Ok(Effect::Model)
        );
        assert_eq!(bench.state.document.element_count(), 2);

        let before = bench.state.clone();
        assert_eq!(
            run::<MoveTool>(&mut bench, elements(&[element]), DVec3::Y, DVec3::Y),
            Ok(Effect::Nothing),
            "a move that measured nothing takes no undo record"
        );
        assert_eq!(bench.state, before, "and writes nothing");
    }

    /// Enter at either prompt ends the command with nothing done and nothing to
    /// complain about — the same answer every drawing tool gives.
    #[test]
    fn enter_before_both_points_does_nothing() {
        for picks in 0..2 {
            let mut bench = Bench::default();
            let element = bench.block();
            let before = bench.state.clone();

            let mut tool = MoveTool::default();
            tool.set_selection(elements(&[element]));
            tool.begin();
            for i in 0..picks {
                tool.advance(&point(f64::from(i), 0.0, 0.0));
            }
            assert_eq!(
                tool.commit(&mut bench.workspace()),
                Ok(Effect::Nothing),
                "{picks} pick(s)"
            );
            assert_eq!(bench.state, before, "{picks} pick(s)");
        }
    }

    /// A dead handle is refused rather than resolved to whatever took the slot
    /// — the generational guarantee, spent (invariant 7). Reachable in the app
    /// through an undo taken between the command starting and its second pick.
    #[test]
    fn a_selection_that_died_in_between_is_refused() {
        let mut bench = Bench::default();
        let element = bench.block();
        let curve = bench.draw(&[DVec3::ZERO, DVec3::X], false);
        assert!(bench.state.document.remove_element(element));
        assert!(bench.state.document.remove_curve(curve));
        let before = bench.state.clone();

        assert_eq!(
            run::<MoveTool>(&mut bench, elements(&[element]), DVec3::ZERO, DVec3::X),
            Err(ToolError::SelectedObjectGone)
        );
        assert_eq!(
            run::<CopyTool>(&mut bench, elements(&[element]), DVec3::ZERO, DVec3::X),
            Err(ToolError::SelectedObjectGone)
        );
        assert_eq!(
            run::<MoveTool>(&mut bench, curves(&[curve]), DVec3::ZERO, DVec3::X),
            Err(ToolError::SelectedCurveGone)
        );
        assert_eq!(bench.state, before, "a refusal writes nothing");
    }

    /// A curve is part of "what is selected" (`2.9`'s rule), so it moves too:
    /// every corner translated by the displacement, and the ring still a ring.
    ///
    /// **And the handle the user selected is the handle they still hold**
    /// (`4.11`). This assertion was the opposite one until the model grew an
    /// in-place edit: a move rebuilt the curve and spent its
    /// [`DrawnCurveId`], which invariant 7 makes the curve's identity — so the
    /// app deselected the curve it had just moved, and anything that later
    /// refers to a curve by handle would have been broken by the one operation
    /// that must not break it.
    #[test]
    fn a_selected_curve_moves_with_its_corners_translated() {
        for closed in [false, true] {
            let mut bench = Bench::default();
            let corners = [
                DVec3::new(0.0, 0.0, 0.0),
                DVec3::new(4.0, 0.0, 0.0),
                DVec3::new(4.0, 3.0, 0.0),
            ];
            let curve = bench.draw(&corners, closed);
            let displacement = DVec3::new(-1.0, 2.0, 0.5);

            assert_eq!(
                run::<MoveTool>(&mut bench, curves(&[curve]), DVec3::ZERO, displacement),
                Ok(Effect::Model),
                "closed: {closed}"
            );

            assert_eq!(bench.state.document.curve_count(), 1, "closed: {closed}");
            let moved = bench.only_polyline();
            assert_eq!(moved.is_closed(), closed);
            for (was, now) in corners.iter().zip(moved.points()) {
                assert!((*now - (*was + displacement)).length() < 1.0e-12);
            }

            let DrawnCurve::Polyline(still_there) = bench
                .state
                .document
                .curve(curve)
                .expect("the handle the user selected still resolves: a move is an edit");
            assert_eq!(
                still_there.points(),
                moved.points(),
                "and it resolves to the curve that moved, closed: {closed}"
            );
        }
    }

    /// A move now writes *into* the curves rather than adding replacements, so
    /// the caller's rollback is the only thing standing between a refusal and
    /// a half-applied command: the first curve is moved, the second is refused,
    /// and what survives is the document from before either (`4.11`).
    ///
    /// The reachable refusal is an image that is not finite — the far curve
    /// sits where the displacement overflows and the near one does not. The
    /// model refuses it rather than storing a coordinate that would surface as
    /// a `NaN` volume several operations later.
    #[test]
    fn a_refused_curve_move_puts_back_the_curve_it_had_already_moved() {
        let mut bench = Bench::default();
        let huge = 1.0e308;
        let near = bench.draw(&[DVec3::ZERO, DVec3::Y], false);
        let far = bench.draw(
            &[DVec3::new(huge, 0.0, 0.0), DVec3::new(huge, 1.0, 0.0)],
            false,
        );
        let before = bench.state.clone();

        assert_eq!(
            run::<MoveTool>(
                &mut bench,
                curves(&[near, far]),
                DVec3::ZERO,
                DVec3::X * huge,
            ),
            Err(ToolError::Curve(CurveError::NonFinitePoint { at: 0 }))
        );
        assert_eq!(
            bench.state, before,
            "the near curve had already moved, and it is back"
        );
    }

    /// And a copied curve leaves the original where it was.
    #[test]
    fn a_copied_curve_is_a_second_curve() {
        let mut bench = Bench::default();
        let corners = [DVec3::ZERO, DVec3::new(3.0, 0.0, 0.0)];
        let curve = bench.draw(&corners, false);

        assert_eq!(
            run::<CopyTool>(&mut bench, curves(&[curve]), DVec3::ZERO, DVec3::Y * 2.0),
            Ok(Effect::Model)
        );

        assert_eq!(bench.state.document.curve_count(), 2);
        let DrawnCurve::Polyline(source) = bench.state.document.curve(curve).expect("the source");
        assert_eq!(source.points(), corners);
    }

    /// Both kinds at once, which is the state `2.12` makes reachable and this
    /// row is written for: one command, one displacement, everything selected
    /// moves.
    #[test]
    fn a_mixed_selection_moves_in_one_command() {
        let mut bench = Bench::default();
        let element = bench.block();
        let curve = bench.draw(&[DVec3::ZERO, DVec3::X], false);
        let (before_min, _) = bench.bounds(element);
        let displacement = DVec3::new(0.0, 0.0, 4.0);

        let selection = ([curve], [element]);
        let mut tool = MoveTool::default();
        tool.set_selection(Selection {
            curves: &selection.0,
            elements: &selection.1,
        });
        tool.begin();
        tool.advance(&Answer::Point(DVec3::ZERO));
        tool.advance(&Answer::Point(displacement));
        assert_eq!(tool.commit(&mut bench.workspace()), Ok(Effect::Model));

        assert!((bench.bounds(element).0 - (before_min + displacement)).length() < 1.0e-9);
        assert_eq!(bench.only_polyline().points()[0], displacement);
    }

    /// A refusal leaves the model exactly as it was, *including* the part the
    /// command had already written. `0.4o`'s `AliasedName` is the reachable
    /// refusal: a body assembled from two features cannot be reminted under one.
    #[test]
    fn a_refused_copy_rolls_back_what_it_had_already_done() {
        let mut bench = Bench::default();
        let element = bench.block();
        let curve = bench.draw(&[DVec3::ZERO, DVec3::X], false);
        // A second extrusion into the same element's solid is not expressible
        // from here, so the multi-feature body comes from the kernel's own test
        // shape and is adopted by an element the way the app adopts one.
        let (topology, solid) =
            test_shapes::box_with_cavity(test_shapes::Placement::ORIGIN, 4.0, 1.0);
        bench.state.topology = topology;
        let host = bench.state.document.add_element(ElementClass::Wall);
        bench
            .state
            .document
            .element_mut(host)
            .expect("the host")
            .set_solid(Some(solid))
            .expect("an authored element takes geometry");
        let before = bench.state.clone();

        let refused = run::<CopyTool>(
            &mut bench,
            Selection {
                curves: &[curve],
                elements: &[host, element],
            },
            DVec3::ZERO,
            DVec3::X * 20.0,
        );
        assert!(
            matches!(refused, Err(ToolError::Transform(_))),
            "{refused:?}"
        );
        assert_eq!(
            bench.state, before,
            "the topology, the elements and the curves are all as they were"
        );
    }

    /// An answer of the wrong kind re-asks rather than guessing a point from a
    /// number — the seam a click and a future inference engine answer through.
    #[test]
    fn an_answer_of_the_wrong_kind_re_asks_the_same_question() {
        let mut bench = Bench::default();
        let element = bench.block();
        let mut tool = MoveTool::default();
        tool.set_selection(elements(&[element]));
        tool.begin();

        assert_eq!(
            tool.advance(&Answer::Number(5.0)),
            Step::Ask(Prompt::point("Point to move from"))
        );
        tool.advance(&point(0.0, 0.0, 0.0));
        assert_eq!(
            tool.advance(&Answer::Keyword("Close".to_owned())),
            Step::Ask(Prompt::point("Point to move to"))
        );
    }
}
