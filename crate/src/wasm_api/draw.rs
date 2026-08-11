//! Everything that writes to the scene and to the overlay, and every colour it
//! writes.
//!
//! One module for one reason: **a frame is composed from several producers and
//! they must not disagree.** [`App::sync_scene`] rebuilds the solids' meshes
//! and placements, [`App::draw_wireframe`] outlines them,
//! [`App::draw_selection`] outlines the selected one in the highlight colour,
//! [`App::draw_curves`] draws the document's curves, [`App::draw_preview`]
//! draws the rubber band and the snap marker, and [`App::draw_gumball`] draws
//! the widget — and all six write through the same [`RenderPlacement`]
//! derivation ([`solid_placement`]) and the same [`OverlayDepth`] classes.
//! Split across the domains that *cause* each of them, the pairs that have to
//! agree would sit in different files: `sync_scene` and `draw_wireframe` place
//! one solid twice, and a placement derived twice is a wireframe that drifts
//! off the shape it outlines. `draw_wireframe` and `draw_selection` are that
//! same pair one step further on — they outline the *same* solid, so which of
//! them owns the selected one has to be one decision, stated once, and it is
//! stated in `draw_wireframe`.
//!
//! **The overlay is a per-frame rebuild, not retained state.**
//! [`App::rebuild_overlay`] clears it and re-runs the producers, which is why
//! every `draw_*` below is idempotent and why none of them caches: a preview
//! that survived the frame that drew it would be a second copy of pointer
//! state.
//!
//! **The colours are constants here, and screen-space sizes are in CSS
//! pixels.** `3.9` and `4.4` both landed as "× the device pixel ratio at the
//! draw site": the overlay is sized in *device* pixels, so an unscaled constant
//! draws at half size on a 2× display. Keeping the constants beside the draws
//! that scale them is what makes the two rows' fix one rule rather than two.

use glam::{DAffine3, DMat4, DVec3};

use crate::command::acquire::{marker_ring, screen_axes};
use crate::geometry::OverlayDepth;
use crate::gumball::Axis;
use crate::kernel::tess::RenderOrigin;
use crate::model::DrawnCurve;
use crate::scene::{ObjectDesc, ObjectId, RenderPlacement};

use super::app::App;

/// Default colour applied to new objects (a neutral architectural grey).
///
/// An **object** colour, not a vertex colour: tessellated vertices are white and
/// `mesh.wgsl` computes `in.color * object.color.rgb`, so this is the same grey
/// the f32 mesh builders used to bake into every vertex.
pub(super) const DEFAULT_COLOR: [f32; 4] = [0.72, 0.73, 0.76, 1.0];

/// Colour of the wireframe overlay: a dark, slightly transparent grey.
///
/// Darker than [`DEFAULT_COLOR`] because it is drawn *over* it — an overlay the
/// same value as the surface behind it is invisible on every lit face and
/// visible only on the silhouette, which reads as a broken wireframe rather than
/// as a subtle one.
const WIREFRAME_COLOR: [f32; 4] = [0.15, 0.16, 0.18, 0.85];

/// Colour of a curve the document holds — a line, polyline, rectangle or
/// circle the user drew and committed (`3.8`).
///
/// Opaque and darker than [`WIREFRAME_COLOR`], because the two say different
/// things and are drawn in the same depth class. A wireframe is an *annotation
/// over* a surface, so it is translucent and lets the shading through; a drawn
/// curve is a document object in its own right, with nothing behind it to show.
/// Deliberately not [`RUBBER_BAND_COLOR`] either: the preview answers "where
/// will this go?" and vanishes at commit, so a committed curve that kept the
/// preview's colour would leave the user unable to tell a live rubber band from
/// the four curves already on screen.
const CURVE_COLOR: [f32; 4] = [0.10, 0.11, 0.13, 1.0];

/// Colour that says **this is what is selected** (`2.10`) — the selected
/// solid's edges ([`App::draw_selection`]) and the segments of a selected drawn
/// curve ([`App::draw_curves`]).
///
/// **One constant for both kinds, and that is the point**: selection is one
/// state the user is in, and two highlight colours would have to be learned as
/// two. It is also the single home a later theme and `2.11`'s colour work
/// inherit, and the one a face/edge subset highlight (Phase 2 sub-object
/// selection) reuses by filtering the producers rather than adding a colour.
///
/// **Magenta, and deliberately none of the five colours above it.** Every one
/// of those can be on screen *at the same time as a selection* and most of them
/// on top of it: the gumball hangs on the selected object, so its red/green/blue
/// axes and its yellow [`GUMBALL_ACTIVE_COLOR`] handle are drawn over these very
/// edges — a highlight in any of those would read as a widget rather than as the
/// object — and a drawing command can run with something selected, which puts
/// [`RUBBER_BAND_COLOR`] (amber) and [`SNAP_MARKER_COLOR`] (cyan) beside it.
/// What is left, and what CAD tools that already spend yellow and orange
/// elsewhere also land on, is magenta: nothing in the model is that hue, so the
/// answer to "which object did my click take?" is the one thing on screen that
/// is not grey, and it survives a solid drawn in an override colour.
///
/// Opaque, for [`CURVE_COLOR`]'s reason: this is not an annotation over a
/// surface that should let the shading through, it is the answer to a question,
/// and a translucent one is tinted by whatever it lands on.
const SELECTION_COLOR: [f32; 4] = [0.93, 0.26, 0.86, 1.0];

/// Colour of the rubber-band line from the last picked point to the pointer.
///
/// Drawn [`OverlayDepth::OnTop`], unlike the wireframe: a preview is not part of
/// the model and must not be hidden by the model it is being drawn against —
/// half a rubber band disappearing behind a wall reads as the tool having lost
/// the pick.
const RUBBER_BAND_COLOR: [f32; 4] = [0.98, 0.76, 0.24, 0.9];

/// Colour of the object-snap marker. Deliberately not
/// [`RUBBER_BAND_COLOR`]: the marker is the answer to "what will this click
/// take?", and a user scanning for it should not have to distinguish it from the
/// line it sits on the end of.
const SNAP_MARKER_COLOR: [f32; 4] = [0.24, 0.84, 0.98, 1.0];

/// Half-width of the snap marker, in **screen (CSS) pixels** (`3.9`).
///
/// Scaled by the device pixel ratio at the draw site — the overlay is sized in
/// device pixels, so an unscaled 6 would draw at half size on a 2x display,
/// exactly the way the unscaled snap radius captured at half feel — then
/// converted to metres per frame through
/// [`OrbitCamera::pixels_per_metre_at`], so the glyph is a constant size on
/// screen at any zoom: the rule `4.0`'s gumball follows, and the only one that
/// makes a marker readable at both 1 m and 1 km.
const SNAP_MARKER_HALF_PX: f64 = 6.0;

/// The three axis colours of the gumball: X red, Y green, Z blue.
///
/// The convention every CAD gumball uses, and it is a convention worth keeping
/// rather than a palette choice — a user who has used Rhino, Revit or Blender
/// reads which arrow is which without a legend. Slightly desaturated so a
/// handle over a lit surface is a widget rather than a highlight, and opaque:
/// these are drawn [`OverlayDepth::OnTop`], where transparency would let the
/// model tint a control the user is aiming at.
const GUMBALL_AXIS_COLORS: [[f32; 4]; 3] = [
    [0.93, 0.29, 0.31, 1.0],
    [0.42, 0.80, 0.35, 1.0],
    [0.33, 0.55, 0.96, 1.0],
];

/// Colour of the handle under the pointer, or the one being dragged.
///
/// One colour for both states on purpose: "this is what you are about to grab"
/// and "this is what you have grabbed" are the same claim about the same
/// handle, and a second highlight colour would have to be told apart mid-drag,
/// when the pointer is moving and the widget is not what the user is looking at.
const GUMBALL_ACTIVE_COLOR: [f32; 4] = [1.0, 0.85, 0.25, 1.0];

/// Half-width of the square drawn at a scale handle's marker point, in
/// **screen (CSS) pixels** (`4.4`).
///
/// Scaled by the device pixel ratio at the draw site, the way
/// [`SNAP_MARKER_HALF_PX`] is: the widget's metres-per-pixel is metres per
/// *device* pixel, so an unscaled 4 drew the scale squares at half size on a 2x
/// display while the snap marker beside them was full size.
///
/// **Converted through the widget's own metres-per-pixel, not through
/// [`OrbitCamera::pixels_per_metre_at`] at the marker's position.** That is
/// `4.0`'s single-scale rule: every dimension of the widget is a fraction of one
/// conversion taken at the gumball origin, and a glyph scaled at its own depth
/// would swell on the near axis and shrink on the far one while the arrows
/// stayed put. The snap marker is the opposite case and is right to be — it
/// marks a point in the model, not part of a rigid widget.
const GUMBALL_MARKER_HALF_PX: f64 = 4.0;

/// Where a solid this file draws sits, in render space.
///
/// **Was a constant identity until `4.1`, and the comment it carried predicted
/// exactly this change**: the mesh carries absolute model coordinates with the
/// render origin already subtracted (see the module header), so a solid nobody
/// has moved is placed by the identity and there was nothing to store. A gumball
/// drag gives a solid a model-space transform, and this is the one function that
/// narrows it — both consumers call it ([`App::sync_scene`] writes the object's
/// placement, [`App::draw_wireframe`] places the outline), so the wireframe
/// cannot drift from the solid it outlines by one of the two being updated
/// alone.
///
/// [`RenderPlacement::for_render_mesh`] rather than `from_model`, and that
/// distinction is a whole offset: see its own docs. The transform is applied in
/// model space, so it is the same number whatever the render origin currently
/// is, which is what lets `sync_scene` re-derive every placement after the
/// origin moves instead of trying to correct the old ones.
pub(super) fn solid_placement(origin: RenderOrigin, transform: DAffine3) -> RenderPlacement {
    RenderPlacement::for_render_mesh(origin, DMat4::from(transform))
}

/// The colour of one gumball axis. See [`GUMBALL_AXIS_COLORS`].
///
/// A match rather than an index, because [`Axis`] is deliberately not a number
/// (`4.0`, invariant 7's reasoning applied to the frame) and turning it into one
/// here would be the same mistake one level down.
fn axis_color(axis: Axis) -> [f32; 4] {
    match axis {
        Axis::X => GUMBALL_AXIS_COLORS[0],
        Axis::Y => GUMBALL_AXIS_COLORS[1],
        Axis::Z => GUMBALL_AXIS_COLORS[2],
    }
}

impl App {
    /// Make the GPU scene match `self.solids`, re-deriving the render origin
    /// first.
    ///
    /// **Meshes are rebuilt; objects are not.** Every uploaded vertex buffer was
    /// built against the old origin, so when the origin moves they all go — but
    /// *which objects exist* has not changed, and dropping them would invalidate
    /// every [`ObjectId`] already handed to JavaScript. So the origin move clears
    /// [`Scene::clear_meshes`] only, each surviving object is re-pointed at its
    /// new mesh, and the ids outlive the rebuild by construction.
    ///
    /// The loop is therefore over *solids missing a drawable object*, which
    /// covers both jobs at once: a freshly pushed solid has no object yet, and a
    /// rebuilt one has an object whose mesh went away.
    ///
    /// **The display mirror is refreshed afterwards, over every entry** (`2.3a`).
    /// That is a second pass and not a line inside the loop above, because the
    /// two answer different questions: the loop asks *does this solid have
    /// geometry on the GPU*, and hiding an element changes neither the mesh nor
    /// the object nor the [`ObjectId`]. Folded into the loop, a hide would reach
    /// the frame only when something unrelated re-tessellated the solid — which
    /// is the shape of bug where the model is right and the screen is not.
    pub(super) fn sync_scene(&mut self) {
        if self.retarget_origin() {
            self.scene.clear_meshes();
        }
        let mut index = 0;
        while index < self.solids.len() {
            let entry = self.solids[index].clone();
            if entry
                .object
                .is_some_and(|object| self.scene.object_is_drawable(object))
            {
                index += 1;
                continue;
            }
            match self
                .meshes
                .mesh(&self.state.topology, entry.solid, &self.tol)
            {
                Ok(mesh) => {
                    let mesh_id = self
                        .scene
                        .add_mesh(&self.renderer.device, &entry.label, mesh);
                    match entry.object {
                        // Re-point, never re-create: this is the rebuild path and
                        // the handle is the thing being preserved.
                        Some(object) => {
                            self.scene.set_object_mesh(object, mesh_id);
                        }
                        None => {
                            let object = self.scene.add_object(ObjectDesc {
                                mesh: mesh_id,
                                placement: solid_placement(self.meshes.origin(), entry.transform),
                                color: entry.color,
                            });
                            self.solids[index].object = Some(object);
                        }
                    }
                    index += 1;
                }
                Err(err) => {
                    // Unreachable for anything `extrude` can build — it refuses
                    // curved profile edges — so this is a kernel disagreement,
                    // not user input. Drop the solid rather than spin on it.
                    log::error!(
                        "aurora: {} could not be tessellated: {err}; dropping it",
                        entry.label
                    );
                    if let Some(object) = entry.object {
                        self.scene.remove_object(object);
                    }
                    self.solids.remove(index);
                }
            }
        }

        // Every entry that has an object, including the ones just created: an
        // object is born [`DisplayMirror::shown`] in [`DEFAULT_COLOR`], and this
        // is what makes a hidden element's object hidden — and an overridden
        // colour its own — before the first frame that could show it otherwise.
        //
        // The placement is refreshed in the same pass, and for a reason the
        // display half does not have: it is *derived from the render origin*
        // (`solid_placement`), which the `retarget_origin` above may just have
        // moved. A dragged object whose placement was written once would be
        // correct until the document grew past the origin's threshold and then
        // shift by the whole offset — the failure `RenderPlacement` exists to
        // make impossible, arriving through the one door that is not a
        // constructor. Re-deriving from the model-space transform costs a matrix
        // multiply per object per sync, which is per completed command.
        let App {
            scene,
            state,
            solids,
            meshes,
            ..
        } = self;
        let origin = meshes.origin();
        for entry in solids.iter() {
            let Some(object) = entry.object else {
                continue;
            };
            scene.set_object_display(object, entry.display(&state.document));
            scene.set_object_placement(object, solid_placement(origin, entry.transform));
        }
    }

    /// Refill the renderer's overlay for the frame about to be drawn.
    ///
    /// **Rebuilt from scratch every frame, and deliberately not cached.** The
    /// overlay is one buffer shared by every producer the roadmap names —
    /// wireframe, selection outline, gumball, snap markers — and only a full
    /// rebuild keeps that composition honest: a cache would need to know when
    /// *any* of them changed, and `Topology` carries no revision stamp to hang
    /// that on. What this does read is the mesh [`TessCache`] already holds, in
    /// the same frame `sync_scene` obtained it, so there is no second copy of the
    /// geometry and nothing that can go stale independently.
    ///
    /// The cost is one [`MeshData::edges`](crate::geometry::MeshData::edges)
    /// pass per drawn solid per frame, and it is paid only while the toggle is
    /// on. If that ever shows up in a profile, the answer is a revision stamp on
    /// `Topology` — not a copy of the lines here.
    ///
    /// **The producers are separate functions and the clear is not one of
    /// them.** There are four now — the wireframe view mode, the document's
    /// drawn curves (`3.8`), `2.10`'s selection outline and `3.4`'s drawing
    /// preview — and they are independent: a rubber band must not vanish because
    /// the wireframe is off, and the selection outline must not vanish because
    /// it is. Clearing once here, and never inside a producer, is what let the
    /// third and fourth be added by adding a call, and is what lets a fifth be.
    ///
    /// **Order is blend order within a depth class, not a priority.** The three
    /// depth-tested producers overlap on screen, [`WIREFRAME_COLOR`] is
    /// translucent and [`CURVE_COLOR`] is not, so the curves go second and paint
    /// over an outline that crosses them rather than being tinted by it — and
    /// the selection outline goes after both, so the highlight wins where an
    /// unselected object's lines cross it. Order is a *tiebreak* here and never
    /// the mechanism: the selected solid's edges are drawn once, by
    /// [`App::draw_selection`] alone, because `draw_wireframe` skips them —
    /// leaving the colour to submission order would make it depend on which
    /// producer a later row happens to add a call before.
    pub(super) fn rebuild_overlay(&mut self) {
        // Unconditionally, before any producer runs: the previous frame's lines
        // are still in there, so a producer that returns early would otherwise
        // leave its last frame on screen after it stopped drawing.
        self.renderer.overlay.clear();
        self.draw_wireframe();
        self.draw_curves();
        self.draw_selection();
        self.draw_preview();
        // Last, so the widget paints over anything it overlaps within its depth
        // class: it is the one overlay the user aims a pointer at, and a rubber
        // band drawn across a handle would hide the thing being grabbed.
        self.draw_gumball();
    }

    /// Outline every drawn solid with its face-boundary edges, if the view mode
    /// is on — **except the selected one, which [`App::draw_selection`] owns**
    /// (`2.10`). Does not clear: see [`App::rebuild_overlay`].
    pub(super) fn draw_wireframe(&mut self) {
        // Destructured because the overlay lives in `renderer` while the meshes
        // live in `meshes`, and both are needed mutably at once.
        // Read before the destructure: membership is a question about two
        // fields at once ([`App::selected_objects`]), and the borrow below
        // takes them apart. A `Vec` of the selection rather than a predicate
        // closure, because the closure would borrow `self` for the whole loop.
        let selected: Vec<ObjectId> = self.selected_objects().collect();
        let App {
            renderer,
            scene,
            state,
            meshes,
            tol,
            solids,
            wireframe,
            ..
        } = self;
        let topo = &state.topology;

        if !*wireframe {
            return;
        }

        // Read before the loop: `meshes.mesh` borrows the cache for as long as
        // the `&MeshData` it returns is alive, and the origin is a `Copy` scalar
        // pair that the loop cannot change.
        let origin = meshes.origin();

        for entry in solids.iter() {
            // Only what the frame is actually drawing, asked through the one
            // predicate that answers that question: `object_is_drawn` is false
            // for the window between `clear_meshes` and the re-upload *and* for
            // an element the document hides, and it agrees with `draw_order` by
            // construction rather than by repeating its condition.
            //
            // This asked `object_is_drawable` until `2.3a`, under a comment
            // claiming that was "the same test `draw_order` applies". True when
            // `0.8b` wrote it, false the moment `2.3` made `draw_order`
            // visibility-aware: a hidden solid was then shaded by nothing and
            // outlined here, a wireframe ghost of an object that is not on
            // screen. `object_is_drawable` is deliberately *not* visibility-aware
            // — it is `sync_scene`'s "already set up" test, and inverting that
            // would re-upload a hidden mesh every sync — so the fix belongs to
            // this caller, not to it.
            if !entry
                .object
                .is_some_and(|object| scene.object_is_drawn(object))
            {
                continue;
            }
            // A selected solid's edges are [`App::draw_selection`]'s, and this
            // skip is the whole of what makes that true (`2.10`). Both producers
            // draw the same lines from the same mesh through the same placement,
            // and the overlay pipelines do not write depth — so drawing them
            // twice is not a z-fight but a blend, and the colour the user sees
            // would be decided by which call `rebuild_overlay` happens to make
            // last. One owner, stated here, is a rule that survives a fifth
            // producer being inserted between them.
            //
            // A *set* since `2.12`, which is the widened test `2.10` said this
            // loop would take rather than a second producer. `entry.object` is
            // `Some` by the check above, so an empty selection skips nothing.
            if entry
                .object
                .is_some_and(|object| selected.contains(&object))
            {
                continue;
            }
            // A cache hit for every solid that reached here: `sync_scene` built
            // this mesh and dropped the solid outright if it could not. Skipped
            // rather than logged because this runs once a frame, and a producer
            // that fills the console at 60 Hz costs more than the missing lines.
            let Ok(mesh) = meshes.mesh(topo, entry.solid, tol) else {
                continue;
            };
            renderer.overlay.wireframe(
                mesh,
                // The same derivation `sync_scene` wrote into the object, from
                // the same model-space transform: a dragged solid's outline
                // moves with its shaded faces, and there is one place that knows
                // how (`solid_placement`).
                solid_placement(origin, entry.transform),
                WIREFRAME_COLOR,
                // Occluded by the solids in front of it: a wireframe that shows
                // through walls reads as an x-ray of the model rather than as an
                // outline of it.
                OverlayDepth::Tested,
            );
        }
    }

    /// Outline the selected solid's edges in [`SELECTION_COLOR`] (`2.10`). Does
    /// not clear: see [`App::rebuild_overlay`].
    ///
    /// **The overlay's promised fourth producer, and the answer to "which
    /// object did my click take?"** Before this, a click's only feedback was a
    /// gumball at the object's pivot — which says where the widget is, not what
    /// it is attached to, and in a dense scene those are different questions.
    ///
    /// **[`App::draw_wireframe`] filtered to the selection, deliberately** —
    /// the same [`OverlayLines::wireframe`](crate::geometry::OverlayLines) call
    /// over the same cached [`MeshData`](crate::geometry::MeshData), placed
    /// through the same [`solid_placement`], so a selected solid mid-drag is
    /// outlined where its faces are for the reason that function exists. Not a
    /// new pipeline and not a new geometry pass: the mesh is the one
    /// `sync_scene` already built this frame.
    ///
    /// **No toggle, unlike the wireframe.** Selection is not a view mode: an
    /// outline that appeared only in wireframe mode would leave the shaded view
    /// — the default one — with no answer at all.
    ///
    /// **Depth-tested, with the wireframe rather than with the gumball.** The
    /// highlight describes model geometry, so a wall in front of it hides it,
    /// exactly as it hides the object itself; `OnTop` is for UI the user aims a
    /// pointer at, and would draw a selected object's silhouette through the
    /// wall standing in front of it.
    ///
    /// **Every member of the set, which is the widened test `2.10` predicted
    /// rather than a second producer** (`2.12`, D12): the loop is
    /// [`App::draw_wireframe`]'s with membership in place of the toggle, and
    /// Phase 2's sub-object selection narrows the same walk to a face or edge
    /// subset. The walk is over `solids` rather than over the selection so that
    /// the outline is drawn in arena order, exactly once per entry, whatever
    /// order the user clicked in.
    ///
    /// The selected *curves* are highlighted in [`App::draw_curves`] instead of
    /// here, and that is not an inconsistency: a curve's highlight replaces the
    /// line it would have drawn anyway rather than adding one — see there.
    pub(super) fn draw_selection(&mut self) {
        // Read before the destructure, for `draw_wireframe`'s reason.
        let selected: Vec<ObjectId> = self.selected_objects().collect();
        if selected.is_empty() {
            return;
        }
        let App {
            renderer,
            scene,
            state,
            meshes,
            tol,
            solids,
            ..
        } = self;
        // Read before the mesh, for `draw_wireframe`'s reason: `meshes.mesh`
        // borrows the cache for as long as the `&MeshData` it returns is alive,
        // and the origin is a `Copy` scalar pair.
        let origin = meshes.origin();
        for entry in solids.iter() {
            // A generational id (invariant 7), so a selection held across an
            // undo or a `clearObjects` matches nothing here rather than
            // outlining whatever took the slot — and the frame's own test, the
            // one `draw_wireframe` explains: an element the document hides is
            // not outlined either, or hiding the selection would leave a magenta
            // ghost of it on screen.
            let Some(object) = entry.object.filter(|&object| selected.contains(&object)) else {
                continue;
            };
            if !scene.object_is_drawn(object) {
                continue;
            }
            // A cache hit for a solid `sync_scene` kept — it drops the ones it
            // cannot tessellate — and silent for the same reason as there: this
            // runs once a frame.
            let Ok(mesh) = meshes.mesh(&state.topology, entry.solid, tol) else {
                continue;
            };
            renderer.overlay.wireframe(
                mesh,
                solid_placement(origin, entry.transform),
                SELECTION_COLOR,
                OverlayDepth::Tested,
            );
        }
    }

    /// Draw every curve the document holds, as its segments (`3.8`), the
    /// selected one in [`SELECTION_COLOR`] (`2.10`). Does not clear: see
    /// [`App::rebuild_overlay`].
    ///
    /// **Read from the document every frame, which is what makes undo work
    /// here.** A drawn curve has been a document object since `3.5`, so it is in
    /// the [`Snapshot`] the ring restores; a producer that read it once and
    /// cached would have to be told about undo, load and `newDocument`
    /// separately. There is no toggle either, unlike the wireframe: a curve is
    /// not a view mode, it is a thing the user drew and can save.
    ///
    /// Depth-**tested**, with the wireframe rather than with the preview: a
    /// curve is model geometry, so a wall in front of it hides it. An overlay
    /// that showed through would read as an x-ray of the model — the reason
    /// [`App::draw_wireframe`] gives — and the exception `OnTop` exists for is
    /// UI a user has to be able to grab.
    ///
    /// **The selected curve is the same loop with one comparison in it**
    /// (`2.10`), not a producer of its own, and the difference is one line per
    /// segment against two: a curve highlighted elsewhere would be drawn twice
    /// at identical coordinates, in a pipeline that does not write depth, so
    /// both copies survive and the visible colour becomes an artefact of
    /// submission order. Replacing the colour is the only form of this that
    /// cannot double-draw. It is also the more urgent half of the row: a
    /// selected solid at least shows a gumball, while before this a selected
    /// curve looked exactly like an unselected one — the click landed, `Delete`
    /// removed it, and nothing on screen had said which.
    pub(super) fn draw_curves(&mut self) {
        // Destructured because the overlay lives in `renderer` while the
        // document lives in `state` and the render origin in `meshes`.
        let App {
            renderer,
            state,
            meshes,
            selected_curve,
            selected_curves,
            ..
        } = self;
        // Model space to render space, subtracted exactly once and by the
        // caller: `OverlayLines` takes render coordinates and never offsets them
        // itself (invariant 3, and `geometry/mod.rs` says so at length). A curve
        // is stored in absolute model coordinates, so unlike a mesh straight
        // from `kernel::tess` it has not been through this yet.
        let origin = meshes.origin();

        for (id, curve) in state.document.curves() {
            // Irrefutable today, and deliberately written so that the day
            // `DrawnCurve::Arc` is minted this stops compiling: an arc drawn as
            // its defining polygon is the silent wrongness the enum exists to
            // prevent, and chording one belongs to whoever adds the variant.
            let DrawnCurve::Polyline(polyline) = curve;

            // The whole of the selection half here (`2.10`), over the set
            // `2.12` widened it to. Membership by id, so a stale handle — one
            // held across an undo or a load — highlights nothing rather than
            // whichever curve took the slot (invariant 7). Per curve rather than
            // per segment: every segment of one curve is one selection.
            let color = if selected_curves.contains(*selected_curve, id) {
                SELECTION_COLOR
            } else {
                CURVE_COLOR
            };

            // A plain loop over the one definition of the curve's segments,
            // closing side included (`2.4`, folding `IDEA-164`). The wrap-around
            // used to be restated here, in a wasm-gated body no runner compiles
            // (D40), where dropping it would have drawn three sides of every
            // rectangle on a green board; `Polyline::segments` states it once,
            // host-tested.
            for (start, end) in polyline.segments() {
                renderer.overlay.line(
                    origin.to_render(start),
                    origin.to_render(end),
                    color,
                    OverlayDepth::Tested,
                );
            }
        }
    }

    /// Draw the rubber band and the snap marker for the point under the pointer.
    ///
    /// **Render space, and the conversion is the whole of the care needed
    /// here.** `0.8b` settled that [`OverlayLines`](crate::geometry::OverlayLines)
    /// does *not* subtract the render origin, and an acquired point is in model
    /// space — so every point below goes through
    /// [`RenderOrigin::to_render`]. Skipping it draws the preview one full
    /// offset away from the cursor with no error reported anywhere, which is the
    /// failure `0.8b` corrected this row's brief to prevent.
    ///
    /// **`OnTop`, unlike the wireframe**: a preview that is occluded by the
    /// model reads as the tool having lost the pick.
    ///
    /// Nothing here hardcodes "exactly one segment": the band is a call per
    /// segment against the same producer, which is the room `D12` asks to be
    /// left for SmartTrack's inference lines.
    pub(super) fn draw_preview(&mut self) {
        let Some(preview) = self.preview else {
            return;
        };
        let origin = self.meshes.origin();
        let live = origin.to_render(preview.point());

        // From the last picked point, which is the session's — not a copy this
        // file keeps. `None` is the first pick of a command, where a rubber band
        // would have nothing to stretch from.
        if let Some(reference) = self.session.last_point() {
            self.renderer.overlay.line(
                origin.to_render(reference),
                live,
                RUBBER_BAND_COLOR,
                OverlayDepth::OnTop,
            );
        }

        if !preview.is_snapped() {
            return;
        }
        // Constant screen size: metres per pixel *at the marked point*, so the
        // glyph is the same size whether it is on the near corner or the far one.
        let (_, height_px) = self.viewport_px;
        let Some(per_metre) = self
            .camera
            .pixels_per_metre_at(preview.point(), height_px)
            .filter(|scale| *scale > 0.0)
        else {
            return;
        };
        let Some((right, up)) = screen_axes(&self.camera) else {
            return;
        };
        // Screen px -> device px (the overlay's unit) -> metres at the point.
        let half_device_px = SNAP_MARKER_HALF_PX * self.acquire.device_pixel_ratio();
        let ring = marker_ring(live, half_device_px / per_metre, right, up);
        self.renderer
            .overlay
            .polyline(&ring, SNAP_MARKER_COLOR, OverlayDepth::OnTop);
    }

    // --- the gumball (`4.1`) ------------------------------------------------
    //
    // Everything geometric below is `4.0`'s and is called, not restated: the
    // widget's handles, its hit test and its drag math all live in
    // `crate::gumball`, where they are host-tested. What is this file's is the
    // plumbing `4.0` could not have — a selection to attach the widget to, the
    // camera and viewport to scale it by, the overlay to draw it into, and the
    // pointer events to feed it (invariant 6, D1).

    /// Draw the gumball for the current selection. Does not clear: see
    /// [`App::rebuild_overlay`].
    ///
    /// **One screen scale for the whole widget** (`4.0`'s rule, and the detail
    /// it says most implementations get wrong): `world_per_pixel` is taken once,
    /// at the widget's origin, and passed whole to `shapes` — which is what
    /// makes the widget's image identical at every camera distance rather than
    /// merely similar. A per-point scale would shear it as it turned toward the
    /// viewer. The same number sizes the scale-handle marker below.
    ///
    /// **`None` from `world_per_pixel` draws nothing**, rather than falling back
    /// to some size: the origin is at or behind the eye, where every alternative
    /// is a widget drawn inside out.
    ///
    /// **`OnTop`**, unlike the wireframe: this is UI, and a handle you cannot
    /// see is a handle you cannot grab — the case `OverlayDepth::OnTop`
    /// documents itself with.
    ///
    /// **[`HandleShape::region`](crate::gumball::HandleShape::region) is not
    /// drawn as a fill, and nothing is missing.** The overlay is a `LineList`
    /// pipeline (`0.8`), so there is no filled primitive to draw it with — and
    /// the region's outline is already in
    /// [`strokes`](crate::gumball::HandleShape::strokes) precisely so a
    /// line-only consumer still draws the handle. The region is what the *hit
    /// test* uses, so a planar handle is grabbable anywhere inside the square it
    /// outlines, which is more forgiving than it looks rather than less.
    pub(super) fn draw_gumball(&mut self) {
        let Some(gumball) = self.gumball() else {
            return;
        };
        let (_, height_px) = self.viewport_px;
        let Some(world_per_pixel) = gumball.world_per_pixel(&self.camera, height_px) else {
            return;
        };
        let Some(shapes) = gumball.shapes(world_per_pixel) else {
            return;
        };
        // Model space to render space, subtracted exactly once and by the
        // caller — `OverlayLines` never offsets what it is given (invariant 3).
        let origin = self.meshes.origin();
        let active = self.active_handle();
        let screen = screen_axes(&self.camera);

        for shape in &shapes {
            let color = if Some(shape.handle()) == active {
                GUMBALL_ACTIVE_COLOR
            } else {
                axis_color(shape.handle().axis())
            };
            for stroke in shape.strokes() {
                let points: Vec<DVec3> = stroke.iter().map(|p| origin.to_render(*p)).collect();
                self.renderer
                    .overlay
                    .polyline(&points, color, OverlayDepth::OnTop);
            }
            // A scale handle is a point, and a point is not a line: it is drawn
            // as a small screen-facing square, the same glyph the snap marker
            // uses. Sized by the widget's own scale, not by the depth of the
            // marker — see `GUMBALL_MARKER_HALF_PX`. Screen px -> device px (the
            // unit `world_per_pixel` converts) -> metres, as `draw_preview`
            // does for the snap marker (`4.4`).
            if let (Some(marker), Some((right, up))) = (shape.marker(), screen) {
                let half_device_px = GUMBALL_MARKER_HALF_PX * self.acquire.device_pixel_ratio();
                let ring = marker_ring(
                    origin.to_render(marker),
                    world_per_pixel * half_device_px,
                    right,
                    up,
                );
                self.renderer
                    .overlay
                    .polyline(&ring, color, OverlayDepth::OnTop);
            }
        }
    }
}
