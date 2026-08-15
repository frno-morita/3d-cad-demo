//! The boundary half of drawing: how a frame is composed, and the two producers
//! that draw *pointer* state rather than document state.
//!
//! **The math moved to [`aurora::geometry::draw`] in `TOOL-56`**, along the path
//! `2.1b` cut when it moved object bookkeeping out of `scene.rs`. Everything
//! this file used to compute about the document — where a solid sits, which
//! solids a frame shows, which lines the wireframe, the selection outline and
//! the drawn curves contribute — is host-compiled and host-tested there, and
//! what is left here is what genuinely names the GPU or the DOM stack: the
//! `App` fields, the `Renderer`'s overlay buffer, and the wgpu device a mesh
//! upload needs.
//!
//! Three things stayed, and each for a stated reason:
//!
//! * **[`App::rebuild_overlay`], the composition.** Which producers run, in
//!   what order, which of the two halves each writes into (`PERF-4`), and the
//!   clear that precedes each half. That is a fact about this boundary's frame
//!   — the pure module draws *into* an
//!   [`OverlayLines`](aurora::geometry::OverlayLines) it is handed and never
//!   decides who else writes to one.
//! * **[`App::draw_preview`] and [`App::draw_gumball`].** These read the
//!   pointer, the camera, the device pixel ratio and the live drag — session
//!   state, not document state — and they reach `command::acquire`'s screen
//!   helpers, which `geometry` must not import (`geometry` sits below
//!   `command`, and `pick` already depends on `geometry`; importing back would
//!   make the layering a cycle for two small functions). Their colours and
//!   screen-pixel sizes stayed with them.
//! * **The shims.** Each of the three model producers is an `App` destructure
//!   and one call. That destructure is the whole reason the pure functions take
//!   explicit arguments instead of `&App`: the fields they read are disjoint
//!   from the ones they write, and only this file can say so.
//!
//! **The overlay is a rebuild, not retained state.**
//! [`App::rebuild_overlay`] clears a half and re-runs *all* of that half's
//! producers whenever that half's key moves, which is why every `draw_*` is
//! idempotent and why none of them caches: a preview that survived the frame
//! that drew it would be a second copy of pointer state. What a half keeps
//! between the frames its key holds still for is the whole of that half — never
//! part of one.
//!
//! **Screen-space sizes here are in CSS pixels.** `3.9` and `4.4` both landed
//! as "x the device pixel ratio at the draw site": the overlay is sized in
//! *device* pixels, so an unscaled constant draws at half size on a 2x display.

use glam::DVec3;

use crate::scene::ObjectId;
use aurora::camera::Projection;
use aurora::command::acquire::{marker_ring, screen_axes};
use aurora::geometry::draw::{self as model_draw, ContourLabel, Frame};
use aurora::geometry::overlay::{digest_selection, Digest, OverlayKey};
use aurora::geometry::OverlayDepth;
use aurora::gumball::{Axis, Handle, HandleKind};
use aurora::model::DrawnCurveId;

use super::app::App;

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

/// Colour of a minted contour label's strokes (`TOOL-262`, persisted here by
/// `TOOL-269`): near-black, depth-tested beside the contour it names — the
/// constant the one-shot draw in `commands.rs` used before this file became the
/// label's producer.
const CONTOUR_LABEL_COLOR: [f32; 4] = [0.10, 0.11, 0.13, 1.0];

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

thread_local! {
    /// The label the last `ContourLabel` run minted, held for the model-half
    /// rebuild to draw (`TOOL-269`).
    ///
    /// `TOOL-262` minted the label and drew it once, into the camera-free
    /// overlay at settle time — which meant the *next* rebuild of that half
    /// (a selection change, a curve edit, the wireframe toggle) cleared the
    /// buffer and refilled it from the document, and the label was gone: it
    /// is drawn annotation, not document state, so no producer read it. The
    /// fix is the seam this file documents for every overlay line: a label is
    /// an input to a camera-free producer, so it is recorded here and
    /// [`App::draw_contour_label`] draws it on every rebuild like any other.
    ///
    /// **A thread-local rather than an `App` field, for the `CONTOUR_PICK`
    /// precedent in `commands.rs`:** `App` lives in `wasm_api/app.rs`, which
    /// this row does not own, and the label is state the draw composition
    /// alone reads — the same "state the command layer alone owns" shape
    /// `TerrainScratch` and `CONTOUR_PICK` already are. Written by
    /// [`record_contour_label`] as a `ContourLabel` run settles, read by
    /// [`App::draw_contour_label`] on the rebuild, and folded into the model
    /// half's key so the frame the label arrives on rebuilds that half even
    /// when nothing the document holds moved (the run reports
    /// `Effect::Nothing` and stamps no revision).
    ///
    /// Not in the session, for `SiteScratch`'s reason: the session is the
    /// parser and the prompt, and an annotation it was never asked to
    /// remember is not its business. One label at a time by design — a new
    /// run overwrites the cell, which is the command's own "the last pick is
    /// the label" reading; a *list* of persistent labels is a document
    /// entity (a `DrawnCurve::Text`), which `TOOL-262`'s brief ruled out.
    static CONTOUR_LABEL: std::cell::RefCell<Option<ContourLabel>> =
        const { std::cell::RefCell::new(None) };
}

/// Record the label a `ContourLabel` run minted (`TOOL-269`). `commands.rs`'s
/// `settle` calls this where it used to draw the label itself: the label
/// belongs to the model-half composition now, and `settle` no longer touches
/// the overlay.
pub(super) fn record_contour_label(label: ContourLabel) {
    CONTOUR_LABEL.with(|cell| *cell.borrow_mut() = Some(label));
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

/// The highlighted handle as one number, for [`App::overlay_session_key`]
/// (`PERF-1`, moved to the camera-dependent key by `PERF-4`).
///
/// Two `match`es rather than a cast, for [`axis_color`]'s reason one level on: a
/// [`HandleKind`] added later stops this compiling, where a discriminant cast
/// would have silently given the new kind an old number — and a widget whose
/// highlight moved to a handle the key calls the same one is a highlight that
/// does not appear until something else changes.
const fn handle_word(handle: Option<Handle>) -> u64 {
    let Some(handle) = handle else {
        return 0;
    };
    let kind = match handle.kind() {
        HandleKind::Translate => 1,
        HandleKind::PlanarTranslate => 2,
        HandleKind::Rotate => 3,
        HandleKind::Scale => 4,
    };
    let axis = match handle.axis() {
        Axis::X => 1,
        Axis::Y => 2,
        Axis::Z => 3,
    };
    kind * 8 + axis
}

/// The upload closure every sync pass shares, with `TOOL-134`'s metering
/// folded in: byte-counted from the mesh handed over and timed with the
/// probe's own clock, both summed into the probe's cumulative totals — a
/// document load is many small syncs and the interesting number is the sum.
///
/// A free function rather than an `App` method so the closure can hold
/// `perf` while the sync borrows the rest of the `App` apart — the
/// destructure at the call site is what makes those borrows disjoint.
#[allow(clippy::too_many_arguments)]
fn metered_upload(
    store: &mut aurora::geometry::objects::ObjectStore<crate::scene::GpuMesh>,
    grid_indices: &mut std::collections::HashMap<aurora::geometry::GridShape, wgpu::Buffer>,
    device: &wgpu::Device,
    perf: &mut super::perf::PerfProbe,
    label: &str,
    mesh: &aurora::geometry::MeshData,
    grid: Option<&aurora::geometry::GridMesh>,
    pick: Option<aurora::pick::PickMesh>,
    grid_pick: Option<aurora::pick::GridPick>,
) -> aurora::geometry::objects::MeshId {
    // `TOOL-147`: a heightfield solid uploads as a smooth grid mesh — one
    // vertex per kept sample (36 B) plus a shared index buffer per shape,
    // where the flat path paid 4 duplicated vertices per cell plus its own
    // index buffer. The bytes metered are the vertex upload; the shared
    // index buffer's one-time generation is `Scene::upload_mesh`'s.
    let bytes = match grid {
        Some(grid) => std::mem::size_of_val(grid.vertices.as_slice()),
        None => {
            std::mem::size_of_val(mesh.vertices.as_slice())
                + std::mem::size_of_val(mesh.indices.as_slice())
        }
    };
    let start = web_sys::window()
        .and_then(|w| w.performance())
        .map(|p| p.now());
    let id = crate::scene::Scene::upload_mesh(
        store,
        grid_indices,
        device,
        label,
        mesh,
        grid,
        pick,
        grid_pick,
    );
    if let Some(start) = start {
        if let Some(now) = web_sys::window()
            .and_then(|w| w.performance())
            .map(|p| p.now())
        {
            perf.mesh_upload_ms += now - start;
        }
    }
    perf.mesh_upload_bytes += bytes as u64;
    id
}

impl App {
    /// Make the GPU scene match `self.solids`.
    ///
    /// [`sync_objects`](aurora::geometry::draw::sync_objects) with the one line a
    /// host cannot run supplied: the mesh upload, which is the whole of what
    /// this boundary contributes to the sync. Everything else — the render
    /// origin, the rebuild's re-pointing, the display-mirror pass — is decided
    /// there and tested there.
    pub(super) fn sync_scene(&mut self) {
        let performance = web_sys::window().and_then(|w| w.performance());

        // `TOOL-146`'s frame hook, BEFORE the sync: the terrain LOD choice
        // runs per frame and re-tessellates only when the camera's chosen
        // stride actually changes — an unchanged frame costs one selection
        // call per heightfield solid, and a document with none never enters
        // the path. The re-mesh it pays is timed separately from the upload
        // below: the number the hysteresis is tuned against is the
        // tessellation, not the upload, and folding them would price the
        // band against the wrong half of the cost.
        //
        // `TOOL-183`: the trigger decides *whether to pay* through the byte
        // budget — a fired trigger whose charge estimate exceeds the frame
        // quantum records the entry's `pending` and hands its index over
        // rather than building here; the drain below spends the quantum.
        // The re-strides the budget admits still run inline, exactly as
        // they did.
        let mut stride_queued: Vec<usize> = Vec::new();
        let remesh_span = {
            let App {
                renderer,
                scene,
                state,
                camera,
                meshes,
                tol,
                solids,
                stride_policy,
                viewport_px,
                perf,
                ..
            } = self;
            let device = &renderer.device;
            let tess_start = performance.as_ref().map(web_sys::Performance::now);
            let mut remeshed = 0u64;
            // Split the scene's two halves: the pure sync walks the store, the
            // upload closure pairs the insert with the shared grid-index cache
            // (`TOOL-147`). Two disjoint field borrows, rejoined by
            // `Scene::upload_mesh`.
            let crate::scene::Scene {
                store,
                grid_indices,
            } = scene;
            let mut outcome = Some(model_draw::MeshOutcome::budgeted(&mut stride_queued));
            model_draw::sync_stride_meshes(
                stride_policy,
                &state.topology,
                camera,
                viewport_px.1,
                tol,
                meshes,
                solids,
                store,
                &mut outcome,
                |store, label, mesh, grid, pick, grid_pick| {
                    remeshed += 1;
                    // `TOOL-147`: a heightfield solid re-meshes as a smooth
                    // grid mesh (one vertex per kept sample, a shared index
                    // buffer per shape); a solid with no heightfield takes
                    // the flat path, which is what `grid == None` means.
                    // `TOOL-182`: the pick copy is the upload's own geometry
                    // — the strided walk for a grid mesh, the flat mesh
                    // otherwise — never a second retention beside it.
                    metered_upload(
                        store,
                        grid_indices,
                        device,
                        perf,
                        label,
                        mesh,
                        grid,
                        pick,
                        grid_pick,
                    )
                },
            );
            (remeshed, tess_start)
        };
        if remesh_span.0 > 0 {
            if let (Some(start), Some(now)) = (
                remesh_span.1,
                performance.as_ref().map(web_sys::Performance::now),
            ) {
                self.perf.stride_remesh_ms += now - start;
            }
            self.perf.stride_remesh_count += remesh_span.0;
        }

        // The one line a host cannot run is also the line `TOOL-134` meters:
        // a mesh upload is where a heavy document pays the GPU. Timed with the
        // same clock the frame probe uses, byte-counted from the `MeshData`
        // itself — both folded into the probe's cumulative totals, because a
        // document load is many small syncs and the interesting number is the
        // sum.
        //
        // `TOOL-183`: this pass gates on the same byte budget the stride
        // hook does — a build whose estimated charge exceeds the quantum is
        // held over (the entry's `pending` records it) and lands through the
        // drain below, so a fresh adopt of an un-tessellated site no longer
        // pays its 4.18 s inside the command that referenced it.
        let mut adopt_queued: Vec<usize> = Vec::new();
        {
            let App {
                renderer,
                scene,
                state,
                meshes,
                tol,
                solids,
                perf,
                ..
            } = self;
            let device = &renderer.device;
            let crate::scene::Scene {
                store,
                grid_indices,
            } = scene;
            let mut outcome = Some(model_draw::MeshOutcome::budgeted(&mut adopt_queued));
            model_draw::sync_objects(
                &state.topology,
                &state.document,
                tol,
                meshes,
                solids,
                store,
                &mut outcome,
                |store, label, mesh, grid, pick, grid_pick| {
                    metered_upload(
                        store,
                        grid_indices,
                        device,
                        perf,
                        label,
                        mesh,
                        grid,
                        pick,
                        grid_pick,
                    )
                },
            );
        }

        // `TOOL-183`'s drain: the frame's byte quantum of tessellate+upload
        // work, spent on the entries the two deciders held over, stride
        // hook first (it walked first). A queued entry keeps drawing its
        // previous mesh until its frame — never a wrong one — and the
        // pick-bounds rebuild is charged against the same spend, so the
        // first hover after a re-upload pays nothing the budget did not
        // already price.
        let drain_span = {
            let App {
                renderer,
                scene,
                state,
                meshes,
                tol,
                solids,
                mesh_queue,
                sync_budget,
                perf,
                ..
            } = self;
            let device = &renderer.device;
            let drain_start = performance.as_ref().map(web_sys::Performance::now);
            let crate::scene::Scene {
                store,
                grid_indices,
            } = scene;
            mesh_queue.enqueue(stride_queued);
            mesh_queue.enqueue(adopt_queued);
            // The level as the frame actually found it — enqueues included,
            // this drain's spend not yet subtracted — so the probe never
            // lags a frame behind the queue it describes.
            perf.mesh_queue_pending = mesh_queue.pending_count() as u64;
            let report = mesh_queue.drain(
                sync_budget,
                &state.topology,
                tol,
                meshes,
                solids,
                store,
                |store, label, mesh, grid, pick, grid_pick| {
                    metered_upload(
                        store,
                        grid_indices,
                        device,
                        perf,
                        label,
                        mesh,
                        grid,
                        pick,
                        grid_pick,
                    )
                },
                |store, mesh_id| {
                    // The pick-bounds rebuild, charged against the quantum
                    // (the brief's kernel-seat correction): the lazy refill
                    // this preempts is O(triangles) on the pointer path,
                    // which no frame budget owns. The retained copy the
                    // cache is built from lives in the `GpuMesh` — the one
                    // half of the scene the pure drain cannot name, which is
                    // why this closure is the boundary's.
                    if let (Some(mesh), Some(mut cache)) = (
                        store.mesh(mesh_id),
                        store
                            .pick_bounds(mesh_id)
                            .map(std::cell::RefCell::borrow_mut),
                    ) {
                        // A heightfield mesh holds no soup (`TOOL-226`) and
                        // needs no bounds cache either — its pick walks the
                        // grid's cells directly. Only a flat mesh's cache is
                        // ever synced.
                        if let Some(pick) = mesh.pick.as_ref() {
                            cache.sync(pick);
                        }
                    }
                },
            );
            perf.mesh_queue_uploaded += report.uploaded as u64;
            perf.mesh_queue_bytes += sync_budget.charged_last_drain();
            (report, drain_start)
        };
        if drain_span.0.uploaded > 0 {
            if let (Some(start), Some(now)) = (
                drain_span.1,
                performance.as_ref().map(web_sys::Performance::now),
            ) {
                // Queue build time meters against the upload counters, not
                // the stride remesh ones: the work it spreads is the same
                // kind the inline path paid.
                self.perf.mesh_upload_ms += now - start;
            }
        }
    }

    /// Refill the renderer's overlay for the frame about to be drawn — **each
    /// half of it, unless that half's producers' inputs are the ones it was
    /// built from** (`PERF-1`, split in `PERF-4`) — and push the frame's
    /// non-overlay session state with it (`5.3`: the grid's CPlane).
    ///
    /// **It is the per-frame hook this boundary owns.** `app.rs` calls exactly
    /// this and then [`Renderer::render`](crate::renderer::Renderer::render),
    /// which takes the scene, the camera and the render origin; anything else
    /// the renderer needs from the *session* — which is not document state and
    /// so is not in the scene — arrives here. Today that is one assignment, and
    /// it is stated at the top of the body rather than folded into a producer,
    /// because it is not a producer: it draws no line and clears nothing.
    ///
    /// # Two halves, and which producer is in which
    ///
    /// | half | producers | rebuilt when |
    /// | --- | --- | --- |
    /// | camera-free ([`Renderer::overlay_model`](crate::renderer::Renderer::overlay_model)) | [`App::draw_wireframe`], [`App::draw_curves`], [`App::draw_selection`], [`App::draw_contour_label`] | [`App::overlay_model_key`] moves |
    /// | camera-dependent ([`Renderer::overlay_session`](crate::renderer::Renderer::overlay_session)) | [`App::draw_preview`], [`App::draw_gumball`] | [`App::overlay_session_key`] moves |
    ///
    /// **The line between them is "does this producer read the camera", and
    /// nothing else.** Three of the five do not: overlay vertices are in render
    /// space, not screen space (see [`App::draw_preview`]'s note on `0.8b`), so
    /// an orbit moves the *view* of a wireframe line and never the line. The
    /// other two size themselves in screen pixels — the snap marker through
    /// `pixels_per_metre_at`, the widget through `world_per_pixel` and
    /// `screen_axes` — so an orbit genuinely changes what they draw.
    ///
    /// **A producer added later picks a half by that test**, adds its inputs to
    /// that half's key, and adds its call to that half's block below. Putting a
    /// camera-reading producer in the camera-free half is the failure this
    /// buys: it would freeze on screen while the camera moved, which is
    /// [`App::overlay_model_key`]'s incompleteness failure wearing a different
    /// hat.
    ///
    /// **What the split is worth**, measured native at 1000 boxes with the
    /// wireframe on and one solid selected: an orbit frame's overlay CPU went
    /// from 2.5 ms to 1.9 µs, and its upload from 1 369 200 B to 4 480 B —
    /// because the half an orbit changes is the small one, and it is small
    /// because it holds a marker and a widget rather than a walk over the
    /// model. See `PLAN.d/PERF-4.md` for the table and the harness.
    ///
    /// **Each half is rebuilt from scratch, never patched.** A half is cleared
    /// and refilled by all of its producers or by none of them, which is what
    /// keeps the composition honest: the stamp added by `PERF-1` decides
    /// *whether* to rebuild and never *what* the rebuild composes, so a sixth
    /// producer is still one call added below plus its inputs added to its
    /// half's key, and nothing here holds a line from a previous frame. What
    /// this reads is the mesh
    /// `TessCache` already holds, in the same frame `sync_scene` obtained it, so
    /// there is no second copy of the geometry and nothing that can go stale
    /// independently.
    ///
    /// **The cost it removes** is one
    /// [`MeshData::edges`](aurora::geometry::MeshData::edges) pass — a hash map
    /// over every triangle, then a sort — per drawn solid per frame, plus two
    /// overlay vertices per boundary edge. At the roadmap's thousands of objects
    /// that is an O(triangles) CPU pass at 60 Hz with the wireframe on and the
    /// user doing nothing. `PERF-1` removed it from the *idle* frame; `PERF-4`
    /// removed it from the frames the user spends the most time in, the ones
    /// where the camera is moving and the model is not. What is left on such a
    /// frame is the two keys and the small half's producers.
    ///
    /// **The producers are separate calls and the clear is not one of them.**
    /// There are six now — the wireframe view mode, the document's drawn curves
    /// (`3.8`), `2.10`'s selection outline, `TOOL-269`'s contour label, `3.4`'s
    /// drawing preview and `4.1`'s gumball — and they are independent: a rubber
    /// band must not vanish because the wireframe is off, and the selection
    /// outline must not vanish because it is. Clearing once per half here, and
    /// never inside a producer, is what let the third, fourth and fifth be added
    /// by adding a call, and is what lets a seventh be.
    ///
    /// **Order is blend order within a depth class, not a priority.** The three
    /// depth-tested producers overlap on screen, the wireframe's colour is
    /// translucent and the curve colour is not, so the curves go second and
    /// paint over an outline that crosses them rather than being tinted by it —
    /// and the selection outline goes after both, so the highlight wins where an
    /// unselected object's lines cross it. Order is a *tiebreak* here and never
    /// the mechanism: the selected solids' edges are drawn once, by
    /// [`App::draw_selection`] alone, because `draw_wireframe` skips them —
    /// leaving the colour to submission order would make it depend on which
    /// producer a later row happens to add a call before.
    ///
    /// **The split preserves that order rather than reopening it**: the
    /// camera-free half is drawn before the camera-dependent one within each
    /// depth class (`renderer.rs`'s four spans), which is exactly the order the
    /// five calls appended in when one buffer held them all.
    pub(super) fn rebuild_overlay(&mut self) {
        // The grid's frame, before either half (`5.3`): the ground quad is
        // drawn in the active CPlane, so the plane the user draws on is the
        // plane they see. Pushed rather than pulled — `Renderer::render` takes
        // the origin and the scene, and this boundary is what holds a
        // `Session`. An assignment of twelve f64s per frame, gated at the GPU
        // by the renderer's own key, so an unchanged plane costs no upload.
        self.renderer.ground_frame = self.session.cplane().to_world_transform();

        // What both keys are built on, folded once: the selection walk it
        // starts with is O(the selection), and a marquee can select thousands.
        // Two keys must not mean two walks — this row is here to take work out
        // of the orbit frame.
        let shared = self.overlay_shared_digest();

        // The camera-free half: everything derived from the document, none of
        // it a function of where the camera is.
        let model_key = self.overlay_model_key(shared);
        if self.renderer.overlay_model_built.needs_work(&model_key) {
            // Before any producer of this half runs: the previous frame's lines
            // are still in there, so a producer that returns early would
            // otherwise leave its last frame on screen after it stopped drawing.
            self.renderer.overlay_model.clear();
            self.draw_wireframe();
            self.draw_curves();
            self.draw_selection();
            self.draw_contour_label();
            // After the producers, never before: a key recorded first would
            // claim the composition happened if one of them panicked or an early
            // return was added between the two.
            self.renderer.overlay_model_built.done(model_key);
        }

        // The camera-dependent half: one marker, one widget, both sized in
        // screen pixels. This is the one an orbit frame pays for.
        let session_key = self.overlay_session_key(shared);
        if self.renderer.overlay_session_built.needs_work(&session_key) {
            self.renderer.overlay_session.clear();
            self.draw_preview();
            // Last, so the widget paints over anything it overlaps within its
            // depth class: it is the one overlay the user aims a pointer at, and
            // a rubber band drawn across a handle would hide the thing being
            // grabbed.
            self.draw_gumball();
            self.renderer.overlay_session_built.done(session_key);
        }
    }

    /// What **both** halves read, folded into a fresh digest (`PERF-4`).
    ///
    /// Two inputs are shared, and neither is a camera field:
    ///
    /// * the **selection**, which decides which producer owns a solid's edges
    ///   and what colour a curve is drawn in on the camera-free side, and
    ///   whether there is a gumball at all — and where — on the other;
    /// * the **render origin** every producer subtracts. A move re-points every
    ///   line in the frame, in both halves.
    ///
    /// Shared *inputs* are not a shared key: each half folds these and then its
    /// own, so a camera change moves one key and leaves the other where it was,
    /// which is the whole of what `PERF-4` bought.
    ///
    /// Folded **once per frame** by [`App::rebuild_overlay`] and handed to both
    /// key builders, because the selection walk it opens with is O(the
    /// selection) and a marquee selection is not small.
    fn overlay_shared_digest(&self) -> Digest {
        let mut digest = Digest::new();
        // Drawn curves are *not* here: `Document::document_revision` carries
        // them, in a field of its own in `overlay_key_from` (`PERF-2`).
        let selected_objects: Vec<ObjectId> = self.selected_objects().collect();
        let selected_curves: Vec<DrawnCurveId> =
            self.selected_curves.iter(self.selected_curve).collect();
        digest_selection(&mut digest, &selected_objects, &selected_curves);
        digest.vec3(self.meshes.origin().offset());
        digest
    }

    /// Finish either key: `digest` against the three revision stamps.
    ///
    /// **Both halves carry all three**, even though only the camera-free one
    /// walks the model. The camera-dependent half reads the *selection's
    /// bounds* through [`App::gumball`] — `entry_corners` over the topology,
    /// against a [`DocumentSolid::transform`](aurora::geometry::draw::DocumentSolid)
    /// the object store's stamp covers — so a geometry edit under an unmoved
    /// selection moves the widget. Three `u64` comparisons is the wrong thing
    /// to economise on against a gumball that stops following its object.
    ///
    /// Each stamp is exact and O(1), and covers an input without reading it:
    ///
    /// * every line derived from geometry, by
    ///   [`Topology::topology_revision`](aurora::kernel::topo::Topology::topology_revision);
    /// * every placement, colour, visibility and object arrival or departure, by
    ///   [`ObjectStore::object_revision`](aurora::geometry::objects::ObjectStore::object_revision)
    ///   — which is also what covers [`DocumentSolid::transform`], since
    ///   `App::move_object` writes the derived placement into the store in the
    ///   same statement it writes the entry;
    /// * every drawn curve `draw_curves` walks, by
    ///   [`Document::document_revision`](aurora::model::Document::document_revision)
    ///   (`PERF-2`) — which is what this key used to read point by point, at
    ///   10.7 µs per *idle* frame with 50 ten-point curves.
    fn overlay_key_from(&self, digest: Digest) -> OverlayKey {
        OverlayKey::new(
            self.state.topology.topology_revision(),
            self.scene.object_revision(),
            self.state.document.document_revision(),
            digest,
        )
    }

    /// Everything the **camera-free** producers read, as one comparable value
    /// (`PERF-1`, halved by `PERF-4`).
    ///
    /// Covers [`App::draw_wireframe`], [`App::draw_curves`],
    /// [`App::draw_selection`] and [`App::draw_contour_label`] — and nothing
    /// else. Adding a producer to that list means adding its inputs here;
    /// adding one that reads the camera means putting it in the other half
    /// instead ([`App::rebuild_overlay`]'s table).
    ///
    /// **The list below is the contract, and it is the thing to extend when a
    /// producer is added or an existing one learns to read something new.** An
    /// input left out of it is an overlay frozen on screen while the state
    /// behind it moves — the failure this whole mechanism can produce, and the
    /// reason each entry says which producer wants it. The split doubled the
    /// number of places that can be incomplete, which is what these two
    /// paragraphs are here to price.
    ///
    /// **What it must never read is a camera field.** Overlay vertices are in
    /// render space, so an orbit changes none of these lines — that fact is
    /// what makes the whole half skippable while the user is orbiting, and
    /// folding `self.camera` in here would silently restore the pre-`PERF-4`
    /// cost with every doc comment still claiming otherwise.
    ///
    /// Not included, deliberately: the [`Tolerance`](aurora::kernel::tol::Tolerance),
    /// which no producer's *output* depends on (the meshes it built are already
    /// in the cache and are not rebuilt by a frame), and `z_near`/`z_far`, which
    /// move nothing on the CPU side of an overlay line.
    fn overlay_model_key(&self, shared: Digest) -> OverlayKey {
        let mut digest = shared;
        // `draw_wireframe`'s view mode — one of the two inputs this half has
        // that the other does not.
        digest.bool(self.wireframe);
        // `draw_contour_label`'s cell (`TOOL-269`): a `ContourLabel` run
        // reports `Effect::Nothing` and stamps no revision, so without this
        // fold the frame the label arrives on would leave the half as it was
        // and the label would not appear until something else moved the key.
        // `TOOL-264`'s style writes do stamp `document_revision`, and both
        // land in the same rebuild either way. The text is folded byte-wise
        // through the same `u64` leg every other input takes — a label whose
        // text changed at the same spot is a different label.
        CONTOUR_LABEL.with(|cell| {
            let label = cell.borrow();
            match label.as_ref() {
                Some(label) => {
                    digest.bool(true);
                    digest.vec3(label.at);
                    digest.f64(label.height);
                    for byte in label.text.as_bytes() {
                        digest.u64(u64::from(*byte));
                    }
                }
                None => digest.bool(false),
            }
        });
        self.overlay_key_from(digest)
    }

    /// Everything the **camera-dependent** producers read, as one comparable
    /// value (`PERF-4`).
    ///
    /// Covers [`App::draw_preview`] and [`App::draw_gumball`]: the marker, the
    /// rubber band and the widget, each sized or oriented in screen pixels. It
    /// is the key an orbit frame moves, and rebuilding what it guards is
    /// deliberately cheap — one marker and one widget, both independent of how
    /// many objects the document holds. Keep it that way when the roadmap's
    /// next screen-space overlay arrives (SmartTrack's inference lines, which
    /// [`App::draw_preview`] already reserves room for): a producer here that
    /// walked the model would put an O(objects) pass back in the orbit frame
    /// through the other door.
    ///
    /// The same completeness contract as [`App::overlay_model_key`] applies,
    /// and this is the half where it is easy to under-read: the gumball is
    /// keyed **without being built**, so every input `gumball()` consults is
    /// either below or in one of [`App::overlay_key_from`]'s stamps.
    fn overlay_session_key(&self, shared: Digest) -> OverlayKey {
        let mut digest = shared;
        // The camera: `draw_preview` and `draw_gumball` size and orient
        // themselves through it (`pixels_per_metre_at`, `screen_axes`,
        // `world_per_pixel`). Field by field rather than through a composed
        // matrix, so what the key covers is legible — and so a field added to
        // `OrbitCamera` shows up here as a hole rather than as a matrix that
        // quietly stopped being total.
        digest.vec3(self.camera.target);
        digest.f64(self.camera.yaw);
        digest.f64(self.camera.pitch);
        digest.f64(self.camera.distance);
        digest.f64(self.camera.fov_y);
        digest.bool(matches!(self.camera.projection, Projection::Perspective));
        // The viewport and the pixel ratio: both glyphs are a constant number of
        // *screen* pixels, converted per frame through the height.
        digest.f64(self.viewport_px.0);
        digest.f64(self.viewport_px.1);
        digest.f64(self.acquire.device_pixel_ratio());
        // `draw_preview`: the point under the pointer, whether it snapped (the
        // marker), and the point the rubber band stretches from.
        digest.opt_vec3(self.preview.map(|preview| preview.point()));
        digest.bool(self.preview.is_some_and(|preview| preview.is_snapped()));
        digest.opt_vec3(self.session.last_point());
        // `draw_gumball`: the CPlane it is oriented to, and the handle drawn
        // highlighted.
        let cplane = self.session.cplane();
        digest.vec3(cplane.origin());
        digest.vec3(cplane.x_axis());
        digest.vec3(cplane.z_axis());
        digest.u64(handle_word(self.active_handle()));
        self.overlay_key_from(digest)
    }

    /// Outline every drawn solid with its face-boundary edges, if the view mode
    /// is on — **except the selected ones, which [`App::draw_selection`] owns**
    /// (`2.10`, enforced inside [`Frame::wireframe`]).
    ///
    /// **The toggle is tested here rather than passed down**, which is what
    /// keeps the producer a function of the model alone: `wireframe` is a view
    /// mode this boundary holds, and a pure producer that consulted it could not
    /// be exercised without one.
    pub(super) fn draw_wireframe(&mut self) {
        if !self.wireframe {
            return;
        }
        // Read before the destructure: membership is a question about two fields
        // at once ([`App::selected_objects`]), and the borrow below takes them
        // apart. A `HashSet` rather than a predicate closure, because the
        // closure would borrow `self` for the whole loop — and a set rather
        // than a slice, so the producer's per-entry keep-test is O(1) instead
        // of a scan of the selection (`TOOL-184`).
        let selected: std::collections::HashSet<ObjectId> = self.selected_objects().collect();
        let App {
            renderer,
            scene,
            state,
            meshes,
            tol,
            solids,
            ..
        } = self;
        Frame {
            topology: &state.topology,
            tol,
            meshes,
            solids,
            objects: scene,
        }
        .wireframe(&mut renderer.overlay_model, &selected);
    }

    /// Outline every selected solid's edges in the highlight colour (`2.10`).
    /// See [`Frame::selection`], which is where the rule lives.
    pub(super) fn draw_selection(&mut self) {
        // Read before the destructure, for `draw_wireframe`'s reason — and a
        // `HashSet` for its, so the per-entry keep-test is a lookup, not a
        // scan (`TOOL-184`).
        let selected: std::collections::HashSet<ObjectId> = self.selected_objects().collect();
        let App {
            renderer,
            scene,
            state,
            meshes,
            tol,
            solids,
            ..
        } = self;
        Frame {
            topology: &state.topology,
            tol,
            meshes,
            solids,
            objects: scene,
        }
        .selection(&mut renderer.overlay_model, &selected);
    }

    /// Draw every curve the document holds, the selected ones highlighted
    /// (`3.8`, `2.10`). See [`aurora::geometry::draw::draw_curves`].
    pub(super) fn draw_curves(&mut self) {
        // The selection is stored as an anchor and a remainder, and the producer
        // takes a plain set: putting the two back together is this boundary's
        // job, exactly as it is for objects above.
        let selected: Vec<DrawnCurveId> = self.selected_curves.iter(self.selected_curve).collect();
        let App {
            renderer,
            state,
            meshes,
            ..
        } = self;
        model_draw::draw_curves(
            &mut renderer.overlay_model,
            &state.document,
            meshes.origin(),
            &selected,
        );
    }

    /// Draw the label the last `ContourLabel` run minted, from the
    /// [`CONTOUR_LABEL`] cell (`TOOL-269`). Camera-free: the text is laid out
    /// in plan at a model point and reads no camera field, so it belongs to
    /// this half — the half a selection change rebuilds, which is exactly the
    /// rebuild that used to erase the one-shot draw this producer replaces.
    /// Does not clear: see [`App::rebuild_overlay`].
    pub(super) fn draw_contour_label(&mut self) {
        let label = CONTOUR_LABEL.with(|cell| cell.borrow().clone());
        let Some(label) = label else {
            return;
        };
        model_draw::draw_contour_label(
            &mut self.renderer.overlay_model,
            self.meshes.origin(),
            label.at,
            label.height,
            &label.text,
            CONTOUR_LABEL_COLOR,
        );
    }

    /// Draw the rubber band and the snap marker for the point under the pointer.
    ///
    /// **Render space, and the conversion is the whole of the care needed
    /// here.** `0.8b` settled that [`OverlayLines`](aurora::geometry::OverlayLines)
    /// does *not* subtract the render origin, and an acquired point is in model
    /// space — so every point below goes through
    /// [`RenderOrigin::to_render`](aurora::kernel::tess::RenderOrigin::to_render).
    /// Skipping it draws the preview one full offset away from the cursor with
    /// no error reported anywhere, which is the failure `0.8b` corrected this
    /// row's brief to prevent.
    ///
    /// **`OnTop`, unlike the wireframe**: a preview that is occluded by the
    /// model reads as the tool having lost the pick.
    ///
    /// **Here rather than in `geometry`, and that is the split's own line**
    /// (`TOOL-56`): this reads the pointer, the camera and the device pixel
    /// ratio — session state, not document state — through `command::acquire`'s
    /// screen helpers, which the pure geometry layer sits below.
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
            self.renderer.overlay_session.line(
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
            .overlay_session
            .polyline(&ring, SNAP_MARKER_COLOR, OverlayDepth::OnTop);
    }

    // --- the gumball (`4.1`) ------------------------------------------------
    //
    // Everything geometric below is `4.0`'s and is called, not restated: the
    // widget's handles, its hit test and its drag math all live in
    // `aurora::gumball`, where they are host-tested. What is this file's is the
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
    /// **[`HandleShape::region`](aurora::gumball::HandleShape::region) is not
    /// drawn as a fill, and nothing is missing.** The overlay is a `LineList`
    /// pipeline (`0.8`), so there is no filled primitive to draw it with — and
    /// the region's outline is already in
    /// [`strokes`](aurora::gumball::HandleShape::strokes) precisely so a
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
                    .overlay_session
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
                    .overlay_session
                    .polyline(&ring, color, OverlayDepth::OnTop);
            }
        }
    }
}
