//! The transform widget at the boundary: hit test, drag, and the model edit a
//! completed drag commits.
//!
//! `crate::gumball` is the pure half — handle geometry, hit testing and the
//! drag math, all host-tested — and this is the wiring: where the widget is
//! ([`App::gumball`], from the selection's bounds), which handle the pointer is
//! over ([`App::active_handle`]), and the three-call gesture the chrome drives
//! ([`Aurora::gumball_drag_begin`], [`Aurora::gumball_drag_to`],
//! [`Aurora::gumball_drag_end`]).
//!
//! **A drag previews, and only the release edits the model** (`4.3`).
//! `pointermove` fires tens of times a second, so committing each step would
//! re-tessellate the solid, mint a fresh `SolidId` and take an undo record per
//! frame — a gesture would cost a hundred Ctrl+Zs. So the gesture is drawn
//! through the object's `RenderPlacement`, and the *whole* gesture becomes one
//! [`transform_solid`] call and one undo record when the pointer is released.
//! Between the two the transform lives in exactly one place — see
//! `DocumentSolid::transform`, and [`App::cancel_drag`], which every path that
//! abandons a gesture must go through.
//!
//! **[`HandleDrag`] lives here rather than beside the rest of the state**
//! (`TOOL-64`): it is this gesture's own scratch value — `4.0`'s [`Drag`] plus
//! the object it moves and the transform the gesture started from — and
//! `App` names it once, as a field.

use glam::DAffine3;
use wasm_bindgen::prelude::*;

use crate::camera::Ray;
use crate::gumball::{self, Drag, Gumball, Handle, HandleHit};
use crate::kernel::ops::transform::{copy_solid, transform_solid};
use crate::kernel::topo::SolidId;
use crate::model::{ElementId, GeometryError};
use crate::scene::ObjectId;

use super::app::{App, Aurora};
use super::draw::solid_placement;
use super::mirrors::GumballHandle;

/// One gumball drag in progress: `4.0`'s [`Drag`], plus what it is moving.
///
/// **The [`Drag`] holds the frame the gumball had when the drag began, so the
/// widget may be re-derived every frame without the anchor chasing it** — which
/// it does, since [`App::gumball`] recomputes the widget from the object's
/// current bounds. That is `4.0`'s stated reason for a drag being a separate
/// value rather than state on the `Gumball`, and it is what makes "the object
/// follows the pointer and the widget follows the object" safe.
pub(super) struct HandleDrag {
    /// `4.0`'s drag: the handle, its frame, and the anchor the delta is measured
    /// from. Not `Copy`, because a rotation accumulates.
    pub(super) drag: Drag,
    /// The object being transformed. Re-read at every step rather than resolved
    /// once, so a drag whose object is deleted mid-gesture moves nothing instead
    /// of moving whatever took its place.
    pub(super) object: ObjectId,
    /// The object's preview transform when the drag began — the identity in
    /// every path that exists today, since `4.3` made a completed drag a model
    /// edit and left this field at rest.
    ///
    /// **The delta is composed with this, never with the object's current
    /// transform.** A drag reports its total displacement from the anchor, so
    /// accumulating step by step would apply the whole of every intermediate
    /// move again and send the object off at a multiple of the pointer's speed.
    ///
    /// Kept rather than assumed to be the identity because it is also what
    /// [`App::cancel_drag`] restores and what
    /// [`App::end_gumball_drag`] compares against to tell "the pointer never
    /// moved" from "the drag measured something": that comparison is exact
    /// float equality on purpose — a gesture in which
    /// [`App::drag_gumball_to`] never once succeeded leaves the entry holding
    /// this value bit for bit, and costs no undo record.
    pub(super) start: DAffine3,
    /// Alt at the press: the gesture lands on a **duplicate**, and the source
    /// stays where it is (`4.5`).
    ///
    /// **Captured at the press and not read again**, which is what makes the
    /// modifier mean "Alt-drag" rather than "Alt-release": the user decides
    /// what the gesture is when they start it, and a flag re-read at the end
    /// would turn a key let go mid-drag into a move the object had already
    /// been previewed out of.
    ///
    /// It changes nothing until then. The duplicate is made by
    /// [`App::end_gumball_drag`], from this flag, in the same call that would
    /// otherwise have moved the source — so the preview, the cancel path and
    /// the "a gesture that measured nothing costs nothing" gate are the
    /// gesture's own, unchanged, and a drag begun with Alt held that never
    /// moves leaves no copy behind.
    pub(super) clone: bool,
}

impl App {
    /// The widget for the current selection, or `None` when nothing is selected.
    ///
    /// **Derived every time it is needed rather than stored**, for the reason
    /// `4.0` gives for a `Gumball` being stateless with respect to dragging: the
    /// widget is a function of the selection's bounds and the active CPlane, and
    /// a stored copy would be a second record of both, to be invalidated by
    /// every undo, load, hide and drag. A live [`HandleDrag`] carries the frame
    /// it started from, so re-deriving mid-drag cannot make the anchor chase the
    /// object it is measuring.
    ///
    /// Oriented to the session's construction plane, which is the Phase 4
    /// placement rule; "align to Object / World" is
    /// [`Gumball::align_to`] with a different [`CPlane`](crate::cplane::CPlane)
    /// and is the checklist item after this row.
    ///
    /// **Screen px -> device px before the widget is sized** (`4.7`), the same
    /// caller-side conversion [`App::gumball_pick`] applies to the pick radius
    /// and [`App::draw_preview`] to the snap marker's half-width:
    /// [`Gumball::DEFAULT_SIZE_PX`] is the size the look is tuned at in screen
    /// pixels, while `size_px` is spent against
    /// [`Gumball::world_per_pixel`] — metres per *device* pixel — so unscaled it
    /// drew the whole widget at half physical size on a 2x display. The intended
    /// look is the 1x look on every display, which is what this multiplication
    /// buys; it also restores `4.4`'s scale-handle marker to its intended
    /// fraction of the arrow, since that marker is already in screen px.
    ///
    /// The ratio is `3.9`'s stored, validated one, read from [`Acquire`] rather
    /// than kept a second time here — refreshed at construction and on every
    /// resize — and `with_size_px` is an `Option` because a non-positive size is
    /// twelve handles at one point, not a small widget. A ratio that could
    /// produce one never reaches here (`Acquire` refuses it), so the `?` is the
    /// honest form of "then there is no widget" rather than a case to fake a
    /// size for.
    pub(super) fn gumball(&self) -> Option<Gumball> {
        let bounds = self.selection_bounds()?;
        let size_device_px = Gumball::DEFAULT_SIZE_PX * self.acquire.device_pixel_ratio();
        Gumball::at_bounds_centre(&bounds, self.session.cplane(), &self.tol)?
            .with_size_px(size_device_px)
    }

    /// The widget, the pointer ray and the handle under it — everything a hit
    /// test or a drag start needs, resolved once.
    ///
    /// `None` when nothing is selected, when the widget has no screen scale (its
    /// origin is at or behind the eye), or when the pointer is further than
    /// [`gumball::DEFAULT_PICK_RADIUS_PX`] from every handle. The radius is
    /// converted from pixels by `hit_test` itself, which is why it is an
    /// argument there and not a widget dimension.
    ///
    /// **Screen px -> device px before it is passed** (`4.4`): the constant is
    /// screen (CSS) pixels, while `world_per_pixel` — and therefore every
    /// distance `hit_test` compares it against — is metres per *device* pixel,
    /// so on a 2x display the unscaled constant grabbed at 5 screen px. The
    /// ratio is `3.9`'s stored, validated one, read from [`Acquire`] rather than
    /// kept a second time here, so it is already refreshed at construction and
    /// on every resize.
    pub(super) fn gumball_pick(&self, x_px: f64, y_px: f64) -> Option<(Gumball, Ray, HandleHit)> {
        let gumball = self.gumball()?;
        let (_, height_px) = self.viewport_px;
        let world_per_pixel = gumball.world_per_pixel(&self.camera, height_px)?;
        let ray = self.pointer_ray(x_px, y_px)?;
        let radius_device_px = gumball::DEFAULT_PICK_RADIUS_PX * self.acquire.device_pixel_ratio();
        let hit = gumball.hit_test(&ray, world_per_pixel, radius_device_px, &self.tol)?;
        Some((gumball, ray, hit))
    }

    /// The handle drawn highlighted: the one being dragged, else the one under
    /// the pointer.
    ///
    /// The drag wins, and it matters at exactly the moment it is easiest to get
    /// wrong — a fast drag leaves the pointer off the handle it grabbed, and a
    /// highlight that followed the *pointer* would go out while the user was
    /// still dragging.
    pub(super) fn active_handle(&self) -> Option<Handle> {
        self.drag
            .as_ref()
            .map(|state| state.drag.handle())
            .or(self.hover)
    }

    /// Abandon a live drag, putting the object back where the model has it.
    ///
    /// **The one way a drag ends without becoming an edit**, and the reason
    /// there is one: since `4.3` the drag transform is a preview
    /// ([`DocumentSolid::transform`]), so dropping the drag and leaving the
    /// preview behind would strand the object at a position the topology, a
    /// save, a snap and undo all disagree with — visible, unselectable-back and
    /// impossible to explain.
    ///
    /// A no-op when nothing is being dragged, so every caller can call it
    /// unconditionally.
    pub(super) fn cancel_drag(&mut self) {
        if let Some(drag) = self.drag.take() {
            self.move_object(drag.object, drag.start);
        }
    }

    /// Start a drag on the handle under the pointer. `false` if there is no
    /// handle there, or the grab is degenerate.
    ///
    /// The refusals are `4.0`'s and are refusals rather than substitutions: a
    /// ray down the axis it is dragging, or one grabbing the frame origin where
    /// a scale has no length to measure against, has no well-defined anchor, and
    /// every substitute for one moves geometry in a direction the user did not
    /// point at.
    ///
    /// `clone` is Alt at the press (`4.5`): the gesture will land on a
    /// duplicate instead of on the object itself. It is recorded on the
    /// [`HandleDrag`] and spent by [`App::end_gumball_drag`] — see the field —
    /// so a refused grab carries no cost, and neither does a drag that never
    /// measures anything.
    pub(super) fn begin_gumball_drag(&mut self, x_px: f64, y_px: f64, clone: bool) -> bool {
        let Some((gumball, ray, hit)) = self.gumball_pick(x_px, y_px) else {
            return false;
        };
        let (Some(object), Some(entry)) = (self.selection, self.selected_entry()) else {
            return false;
        };
        let start = entry.transform;
        let Some(drag) = gumball.begin_drag(hit.handle(), &ray, &self.tol) else {
            return false;
        };
        self.hover = Some(hit.handle());
        self.drag = Some(HandleDrag {
            drag,
            object,
            start,
            clone,
        });
        true
    }

    /// Measure the live drag at a new pointer position and move the object to
    /// match. `false` when nothing is being dragged, or the pointer is somewhere
    /// the drag cannot be measured from.
    ///
    /// **A refusal holds the last good position rather than snapping back**,
    /// which is `4.0`'s instruction to its callers: `None` from
    /// `delta_from_ray` means the ray is momentarily parallel to the axis or
    /// lying in the rotation plane, and treating that as a zero delta would jump
    /// the object back to where the drag started.
    pub(super) fn drag_gumball_to(&mut self, x_px: f64, y_px: f64) -> bool {
        let Some(ray) = self.pointer_ray(x_px, y_px) else {
            return false;
        };
        // Destructured so the drag can be measured (`&mut`) while the tolerance
        // is read, then dropped before the object is moved.
        let (object, moved) = {
            let App { drag, tol, .. } = self;
            let Some(state) = drag.as_mut() else {
                return false;
            };
            let Some(delta) = state.drag.delta_from_ray(&ray, tol) else {
                return false;
            };
            let Some(transform) = state.drag.transform(delta) else {
                return false;
            };
            // Composed with where the object stood when the drag *began*: a
            // delta is measured from the anchor, so composing with the current
            // transform would re-apply every step and send the object off at a
            // multiple of the pointer's speed.
            (state.object, transform * state.start)
        };
        self.move_object(object, moved)
    }

    /// End the live drag, committing the whole gesture to the model as one
    /// undoable edit. `true` when a record was taken.
    ///
    /// **This is where a drag stops being a view and becomes an edit** (`4.3`).
    /// The preview [`DocumentSolid::transform`] the gesture accumulated is
    /// applied to the solid's own coordinates by
    /// [`transform_solid`](crate::kernel::ops::transform::transform_solid), the
    /// element is re-pointed at the image, and the preview goes back to the
    /// identity — so afterwards a save carries the move, an object snap snaps
    /// where the object now is, and one Ctrl+Z puts it back.
    ///
    /// **An Alt-drag lands the same gesture on a duplicate instead** (`4.5`):
    /// [`App::apply_copy`] builds the image as a *second* solid under a fresh
    /// element and leaves the source alone. Everything else on this path is
    /// shared and deliberately so — one undo record, one re-seat, one refusal
    /// route — because "copy" differs from "move" in exactly one step, and two
    /// commit paths would be two places for that record to go missing.
    ///
    /// # The order, and why each step is where it is
    ///
    /// 1. **The preview is reset first, whatever happens after.** Either the
    ///    model ends up holding the move or the gesture is discarded; in both
    ///    cases the object must not be drawn through a placement as well.
    /// 2. **A gesture that measured nothing costs nothing.** Compared by exact
    ///    equality against the value the drag began with, which is untouched
    ///    bit for bit unless [`App::drag_gumball_to`] actually moved something —
    ///    the same "no change, no record" gate [`App::hide_selection`] applies.
    /// 3. **A rollback snapshot, then the two halves of the edit.** The kernel
    ///    op removes the source solid, so a failure *between* it and
    ///    [`Element::set_solid`](crate::model::Element::set_solid) would leave an
    ///    element pointing at a dead handle — geometry that silently vanishes,
    ///    the worst failure this file has. Restoring the [`Snapshot`] closes
    ///    that window outright, and costs the clone [`History::push`] was about
    ///    to make on the same path anyway. The copy path has the mirror-image
    ///    window — a solid nothing references, and an element with no geometry
    ///    — and the same restore closes both, which is why the branch is inside
    ///    the snapshot rather than around it.
    /// 4. **The record, then the adoption.** [`History::push`]'s contract is the
    ///    state *after* the change, and the adoption is the one route from "the
    ///    document changed" to "the GPU knows" — the same order `add_solid` and
    ///    `delete_selection` use.
    /// 5. **The selection is re-seated by `SolidId`.** The image is a new solid,
    ///    so the adoption drops the old entry with its [`ObjectId`] and pushes a
    ///    new one; left alone, every drag would deselect the thing just dragged
    ///    and take the gumball off screen with it. After an Alt-drag the image
    ///    is the *copy*, so the selection lands there — which is both the
    ///    unchanged rule and the right answer: the copy is what the user just
    ///    positioned, and it is what a second Alt-drag should duplicate.
    pub(super) fn end_gumball_drag(&mut self) -> bool {
        let Some(drag) = self.drag.take() else {
            return false;
        };
        let Some(entry) = self
            .solids
            .iter()
            .find(|entry| entry.object == Some(drag.object))
        else {
            return false;
        };
        let (solid, element, moved) = (entry.solid, entry.element, entry.transform);

        self.move_object(drag.object, drag.start);
        if moved == drag.start {
            return false;
        }

        let rollback = self.state.clone();
        let applied = if drag.clone {
            self.apply_copy(solid, element, moved)
        } else {
            self.apply_move(solid, element, moved)
        };
        let image = match applied {
            Ok(image) => image,
            Err(reason) => {
                self.state = rollback;
                let gesture = if drag.clone { "copy" } else { "move" };
                log::warn!("aurora: refusing to {gesture} the object: {reason}");
                return false;
            }
        };

        if !drag.clone {
            // The source handle is dead now, and a cache entry cannot observe
            // that — `Topology::remove_solid` says so in its own contract, and
            // `delete_selection` pays the same debt. A copy leaves the source
            // live and untouched, so its mesh is still the mesh of the thing it
            // describes: invalidating there would re-tessellate every source a
            // user duplicates, for nothing.
            self.meshes.invalidate(solid);
        }
        self.history.push(&self.state);
        self.adopt_document_solids();
        self.selection = self
            .solids
            .iter()
            .find(|entry| entry.solid == image)
            .and_then(|entry| entry.object);
        true
    }

    /// Move `solid` to its image under `transform` and re-point `element` at it,
    /// or say why not.
    ///
    /// Split from [`App::end_gumball_drag`] so that **every** failure between
    /// the two halves is one `?` away from the caller's rollback: a partial
    /// application here is an element referencing a solid that no longer exists,
    /// and there is no repairing that afterwards.
    pub(super) fn apply_move(
        &mut self,
        solid: SolidId,
        element: ElementId,
        transform: DAffine3,
    ) -> Result<SolidId, String> {
        let image = transform_solid(&mut self.state.topology, solid, transform, &self.tol)
            .map_err(|err| err.to_string())?;
        let Some(element) = self.state.document.element_mut(element) else {
            return Err("the object is not in the document".to_owned());
        };
        // Refused for a `Provenance::Derived` element, whose geometry is
        // regeneration's to write and not a drag's (**D25**). Reported rather
        // than worked around: `Element::explode` is the documented way to take
        // ownership, and it is a command, not a side effect of a gesture.
        //
        // The sentence is written here because `GeometryError` implements
        // `Debug` and not `Display`, and `{err:?}` is not something to show a
        // user. It has one variant, so restating it cannot drift silently — the
        // day a second arrives this stops compiling as an irrefutable pattern.
        element
            .set_solid(Some(image))
            .map_err(|GeometryError::Derived| {
                "a derived object cannot be dragged; explode it first".to_owned()
            })?;
        Ok(image)
    }

    /// Duplicate `element` and its `solid`, putting the copy at `transform`, or
    /// say why not. The source is left exactly as it was.
    ///
    /// **This is the one duplication step, and `4.6`'s typed `Copy` is meant to
    /// call it** rather than grow a second one (D12): it is `pub(super)`, like
    /// [`App::apply_move`], so `wasm_api::commands` reaches it, and the
    /// transform is an argument precisely so a command with a base point and a
    /// second point spends it the same way a gesture spends a drag. The
    /// identity is admissible — "duplicate in place" is one call, not two.
    ///
    /// # What the copy carries, and what it does not
    ///
    /// The class, level, placement, visibility, colour override and property
    /// sets, because a copy is the *same kind of thing* somewhere else and a
    /// user who coloured a column red expects a red column. The geometry is
    /// [`copy_solid`]'s image, named as a derivation of a **fresh**
    /// [`FeatureId`](crate::kernel::topo::id::FeatureId) from [`App::features`]
    /// — the kernel's own condition for the copy being legal, since two live
    /// solids carrying one [`PersistentName`] could not be told apart.
    ///
    /// **The name is cleared, deliberately** — the question `4.5` was asked to
    /// settle. `Element::name` is a label and not identity, so copying it is
    /// *permitted*; it is refused anyway because the label is what leaves the
    /// program. `F5b`'s DXF layers and `F6b`/`F7a`'s IFC both key human
    /// meaning to it, and a file in which two elements both say "Column A3" is
    /// a schedule nobody can reconcile — while an unnamed copy is a copy the
    /// user names once, in the one place `2.8` gives them. Clearing is also the
    /// reversible choice (invariant 8): a later "copy the name and disambiguate
    /// it" is additive, whereas un-naming duplicates after the fact is not.
    ///
    /// **A [`Provenance::Derived`](crate::model::Provenance) source is refused**,
    /// for the reason [`App::apply_move`] refuses to drag one (**D25**):
    /// regeneration owns that geometry, and a copy of it into an
    /// [`Provenance::Authored`](crate::model::Provenance) element is an
    /// `Element::explode` performed as a side effect of a gesture. Refusing now
    /// reserves the case; accepting it later is the additive direction.
    ///
    /// **Voiding relations are not copied.** A copied host keeps its geometry —
    /// openings are cut into the solid before it gets here — but not its
    /// [`Document::void`](crate::model::Document::void) edges, so its openings
    /// would not follow it and an IFC export would emit the copy without them.
    /// Nothing in the app creates a void yet (only tests do), so this is a
    /// limitation and not a defect today; the command that first creates one
    /// owes this step a decision about what a copied host means.
    pub(super) fn apply_copy(
        &mut self,
        solid: SolidId,
        element: ElementId,
        transform: DAffine3,
    ) -> Result<SolidId, String> {
        let Some(source) = self.state.document.element(element) else {
            return Err("the object is not in the document".to_owned());
        };
        if source.provenance().is_derived() {
            return Err("a derived object cannot be copied; explode it first".to_owned());
        }
        // Read out before the topology is borrowed mutably, and by value: every
        // one of these is `Copy` but the property sets, so the clone is one
        // `Vec` and not a second borrow to sequence around.
        let (class, level, placement) = (source.class(), source.level(), source.placement());
        let (visible, color) = (source.visible(), source.color_override());
        let properties = source.property_sets().to_vec();

        // Issued before the op that may refuse, and *not* returned on refusal:
        // `FeatureSeq` is monotonic and deliberately outside the undo ring, so
        // a burnt id costs a number and a reused one costs two derivations the
        // same name. The caller's rollback restores the document and leaves the
        // counter where it is, which is exactly right.
        let feature = self.features.issue();
        let image = copy_solid(
            &mut self.state.topology,
            solid,
            transform,
            feature,
            &self.tol,
        )
        .map_err(|err| err.to_string())?;

        let copy = self.state.document.add_element(class);
        self.state.document.assign_level(copy, level);
        let Some(copy) = self.state.document.element_mut(copy) else {
            return Err("the copy left the document".to_owned());
        };
        copy.set_placement(placement);
        copy.set_visible(visible);
        copy.set_color_override(color);
        for set in properties {
            copy.add_property_set(set);
        }
        // Unreachable: `Document::add_element` mints an `Authored` element, and
        // only a derived one refuses geometry. Mapped rather than unwrapped so
        // that a future provenance-carrying constructor turns this into a
        // refusal the user reads, not a panic in a drag.
        copy.set_solid(Some(image))
            .map_err(|GeometryError::Derived| "the copy refused its geometry".to_owned())?;
        Ok(image)
    }

    /// Put one object at a model-space transform, and place the drawn object to
    /// match. `false` if the object is no longer in the document.
    ///
    /// The one writer of [`DocumentSolid::transform`], so the app's record and
    /// the GPU's placement are written in the same statement rather than by two
    /// callers that have to agree.
    pub(super) fn move_object(&mut self, object: ObjectId, transform: DAffine3) -> bool {
        let origin = self.meshes.origin();
        let Some(entry) = self
            .solids
            .iter_mut()
            .find(|entry| entry.object == Some(object))
        else {
            return false;
        };
        entry.transform = transform;
        self.scene
            .set_object_placement(object, solid_placement(origin, transform))
    }
}

#[wasm_bindgen]
impl Aurora {
    /// Which gumball handle is under the pointer, in **device pixels** — the
    /// units every pointer export here takes (`4.1`).
    ///
    /// `undefined` when nothing is selected, when the widget has no screen scale
    /// (its origin is at or behind the eye, where `4.0` says to draw nothing),
    /// or when the pointer is more than the pick radius from every handle.
    ///
    /// **A read, and the drag does not depend on it.** The chrome does not have
    /// to hit test before pressing: [`Aurora::gumball_drag_begin`] answers the
    /// same question and starts the drag in one call, which is what a
    /// `pointerdown` handler wants — asking twice would let the pointer move
    /// between the two. This exists for what happens *without* a press: the
    /// cursor shape, and a status readout naming the handle.
    ///
    /// The highlight is not the caller's job either: the widget draws the handle
    /// under the pointer in [`GUMBALL_ACTIVE_COLOR`] from
    /// [`Aurora::pointer_move`], on the Rust side, where the geometry already is
    /// (invariant 6).
    #[wasm_bindgen(js_name = gumballHitTest)]
    pub fn gumball_hit_test(&self, x_px: f64, y_px: f64) -> Option<GumballHandle> {
        self.inner
            .borrow()
            .gumball_pick(x_px, y_px)
            .map(|(_, _, hit)| GumballHandle::from(hit.handle()))
    }

    /// Grab the gumball handle under the pointer and start dragging it, in
    /// **device pixels**. `false` if there is no handle there.
    ///
    /// **This is the call a `pointerdown` makes before deciding to orbit**, and
    /// the `false` is what makes the two gestures share one button: the viewport
    /// starts a camera drag only when the gumball did not take the press. That
    /// ordering is the whole protocol, and it is the caller's because only the
    /// caller knows which button was pressed and whether the modifier keys say
    /// pan (D52 settles the click slop the same handler already applies).
    ///
    /// Refuses a degenerate grab rather than substituting one: a ray straight
    /// down the axis it would drag, or one grabbing the frame origin where a
    /// scale has no length to measure against, has no anchor, and `4.0` refuses
    /// those precisely so a caller cannot move geometry in a direction the user
    /// did not point at.
    ///
    /// # `clone`: Alt-drag copies (`4.5`)
    ///
    /// Pass the press's Alt (Option on macOS) here and the gesture lands on a
    /// **duplicate**: the source stays where it is, the copy takes the drag,
    /// and the whole thing is one undo record. Repeated elements — a bay of
    /// columns, a row of identical walls — are a drag each instead of a redraw
    /// each, which is what this buys.
    ///
    /// **The modifier is read at the press and only here**, because only this
    /// side knows the modifier keys at all — the same reason the button gate
    /// above is the caller's. A key let go mid-drag does not change the gesture
    /// the user started.
    ///
    /// **What the user sees mid-drag is the source moving**, and only on
    /// release does it return and the copy appear where the pointer left it.
    /// That is `4.3`'s preview rule holding rather than a bug: the document is
    /// untouched until the release, so there is no clone yet *to* draw, and
    /// minting one at the press would put an unrecorded element in every save
    /// taken mid-gesture and leave a duplicate behind on a drag that measured
    /// nothing. Previewing the copy instead of the source needs a second drawn
    /// image of one solid, which is the overlay's to produce and not this
    /// file's.
    ///
    /// **Optional in TypeScript, which is what makes the widening
    /// non-breaking**, exactly as [`Aurora::zoom`]'s cursor pair is and for the
    /// reason written there: `gumballDragBegin(x, y)` still compiles against
    /// the generated `.d.ts` and still means the plain drag, so the chrome
    /// adopts the copy gesture by adding an argument rather than by being
    /// broken until it does. A third bare `bool` would have refused every
    /// existing call site the moment this landed.
    #[wasm_bindgen(js_name = gumballDragBegin)]
    pub fn gumball_drag_begin(&self, x_px: f64, y_px: f64, clone: Option<bool>) -> bool {
        self.inner
            .borrow_mut()
            .begin_gumball_drag(x_px, y_px, clone.unwrap_or(false))
    }

    /// Continue the live drag at a new pointer position, in **device pixels**,
    /// moving the object with it. `false` when nothing is being dragged, or the
    /// pointer is momentarily somewhere the drag cannot be measured from.
    ///
    /// **A `false` mid-drag is not an error and needs no handling**: the object
    /// keeps the last position the drag could measure, which is `4.0`'s
    /// instruction — treating an unmeasurable pointer as a zero delta would snap
    /// the object back to where the drag started.
    ///
    /// # What a drag moves, and when (`4.3`)
    ///
    /// **Mid-gesture it moves what is drawn, picked and framed, and nothing
    /// else** — the object is previewed through its
    /// [`RenderPlacement`], the way [`App::preview`] shows a half-drawn shape.
    /// The document is unchanged until the pointer is released:
    /// [`Aurora::gumball_drag_end`] applies the *whole* gesture to the solid's
    /// own coordinates and takes one undo record for it.
    ///
    /// So a save taken mid-drag, or a snap taken mid-drag, still reads the
    /// authored coordinates — and there is no way for a user to take either
    /// without letting go of the button first. Stated on the boundary because
    /// the chrome decides when to re-read the document, and the answer is "on
    /// drag *end*", not on every step.
    #[wasm_bindgen(js_name = gumballDragTo)]
    pub fn gumball_drag_to(&self, x_px: f64, y_px: f64) -> bool {
        self.inner.borrow_mut().drag_gumball_to(x_px, y_px)
    }

    /// End the live drag, committing it to the document. `true` when that took
    /// an undo record.
    ///
    /// **The chrome should re-read the document when this answers `true`**
    /// (`4.3`): the drag is a model edit now, so the object list's extents and
    /// the dirty flag both change here. A `false` means nothing changed — the
    /// pointer never moved, nothing was being dragged, or the move was refused
    /// and logged — and needs no handling.
    ///
    /// Idempotent, and safe to call for a `pointercancel` as well as a
    /// `pointerup`: a drag that is not running ends as a no-op. `pointercancel`
    /// commits rather than reverting, which is deliberate and unchanged from
    /// `4.1` — there is still no "cancel and put it back" here, because Ctrl+Z
    /// is now exactly that, which is what this row bought.
    #[wasm_bindgen(js_name = gumballDragEnd)]
    pub fn gumball_drag_end(&self) -> bool {
        self.inner.borrow_mut().end_gumball_drag()
    }
}
