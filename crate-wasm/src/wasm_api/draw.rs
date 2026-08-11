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
//!   what order, and the single clear that precedes them. That is a fact about
//!   this boundary's frame — the pure module draws *into* an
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
//! **The overlay is a per-frame rebuild, not retained state.**
//! [`App::rebuild_overlay`] clears it and re-runs the producers, which is why
//! every `draw_*` is idempotent and why none of them caches: a preview that
//! survived the frame that drew it would be a second copy of pointer state.
//!
//! **Screen-space sizes here are in CSS pixels.** `3.9` and `4.4` both landed
//! as "x the device pixel ratio at the draw site": the overlay is sized in
//! *device* pixels, so an unscaled constant draws at half size on a 2x display.

use glam::DVec3;

use crate::scene::{ObjectId, SceneExt};
use aurora::camera::Projection;
use aurora::command::acquire::{marker_ring, screen_axes};
use aurora::geometry::draw::{self as model_draw, Frame};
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

/// The highlighted handle as one number, for [`App::overlay_key`] (`PERF-1`).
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

impl App {
    /// Make the GPU scene match `self.solids`.
    ///
    /// [`sync_objects`](aurora::geometry::draw::sync_objects) with the one line a
    /// host cannot run supplied: the mesh upload, which is the whole of what
    /// this boundary contributes to the sync. Everything else — the render
    /// origin, the rebuild's re-pointing, the display-mirror pass — is decided
    /// there and tested there.
    pub(super) fn sync_scene(&mut self) {
        let App {
            renderer,
            scene,
            state,
            meshes,
            tol,
            solids,
            ..
        } = self;
        let device = &renderer.device;
        model_draw::sync_objects(
            &state.topology,
            &state.document,
            tol,
            meshes,
            solids,
            scene,
            |store, label, mesh| store.add_mesh(device, label, mesh),
        );
    }

    /// Refill the renderer's overlay for the frame about to be drawn — **unless
    /// every producer's input is the one it was built from** (`PERF-1`).
    ///
    /// **Rebuilt from scratch, never patched.** The overlay is one buffer shared
    /// by every producer the roadmap names — wireframe, selection outline,
    /// gumball, snap markers — and only a full rebuild keeps that composition
    /// honest. The stamp added by `PERF-1` decides *whether* to rebuild and
    /// never *what* the rebuild composes, so a sixth producer is still one call
    /// added below plus its inputs added to [`App::overlay_key`], and nothing
    /// here holds a line from a previous frame. What this reads is the mesh
    /// `TessCache` already holds, in the same frame `sync_scene` obtained it, so
    /// there is no second copy of the geometry and nothing that can go stale
    /// independently.
    ///
    /// **The cost it removes** is one
    /// [`MeshData::edges`](aurora::geometry::MeshData::edges) pass — a hash map
    /// over every triangle, then a sort — per drawn solid per frame, plus two
    /// overlay vertices per boundary edge. At the roadmap's thousands of objects
    /// that is an O(triangles) CPU pass at 60 Hz with the wireframe on and the
    /// user doing nothing. What is left on an idle frame is the key: two `u64`
    /// comparisons and a digest of the drawn curves' points.
    ///
    /// **The producers are separate calls and the clear is not one of them.**
    /// There are five now — the wireframe view mode, the document's drawn curves
    /// (`3.8`), `2.10`'s selection outline, `3.4`'s drawing preview and `4.1`'s
    /// gumball — and they are independent: a rubber band must not vanish because
    /// the wireframe is off, and the selection outline must not vanish because
    /// it is. Clearing once here, and never inside a producer, is what let the
    /// third, fourth and fifth be added by adding a call, and is what lets a
    /// sixth be.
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
    pub(super) fn rebuild_overlay(&mut self) {
        let key = self.overlay_key();
        if !self.renderer.overlay_built.needs_work(&key) {
            // Every producer would draw exactly what is already in the buffer.
            // Returning *before* the clear is the whole skip: the lines from the
            // frame that key was built for are still there and still current.
            return;
        }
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
        // After the producers, never before: a key recorded first would claim
        // the composition happened if one of them panicked or an early return
        // was added between the two.
        self.renderer.overlay_built.done(key);
    }

    /// Everything the five producers above read, as one comparable value
    /// (`PERF-1`).
    ///
    /// **The list below is the contract, and it is the thing to extend when a
    /// producer is added or an existing one learns to read something new.** An
    /// input left out of it is an overlay frozen on screen while the state
    /// behind it moves — the failure this whole mechanism can produce, and the
    /// reason each entry says which producer wants it.
    ///
    /// The split follows the producers' own: what the document holds is folded
    /// by [`aurora::geometry::overlay`], which is host-tested, and what the
    /// *session* holds — pointer, camera, widget — is folded here, because those
    /// are the fields this boundary owns.
    ///
    /// Four of the inputs are covered without being read at all, by a stamp on
    /// the type that owns them:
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
    ///   10.7 µs per *idle* frame with 50 ten-point curves;
    /// * the gumball's own frame, which is a function of the selection, those
    ///   placements, the CPlane and the pixel ratio — all of them below or in a
    ///   stamp — so the widget is keyed without being built.
    ///
    /// Not included, deliberately: the [`Tolerance`](aurora::kernel::tol::Tolerance),
    /// which no producer's *output* depends on (the meshes it built are already
    /// in the cache and are not rebuilt by a frame), and `z_near`/`z_far`, which
    /// move nothing on the CPU side of an overlay line.
    fn overlay_key(&self) -> OverlayKey {
        let mut digest = Digest::new();

        // --- the model half (`geometry::overlay`) ---
        // Drawn curves are *not* here: `Document::document_revision` carries
        // them, in a field of its own below (`PERF-2`).
        // Selection: it decides which producer owns a solid's edges and what
        // colour a curve is drawn in, so it changes the picture with nothing in
        // the document moving.
        let selected_objects: Vec<ObjectId> = self.selected_objects().collect();
        let selected_curves: Vec<DrawnCurveId> =
            self.selected_curves.iter(self.selected_curve).collect();
        digest_selection(&mut digest, &selected_objects, &selected_curves);
        // The render origin every producer subtracts. A move re-points every
        // line in the frame.
        digest.vec3(self.meshes.origin().offset());

        // --- the session half ---
        // `draw_wireframe`'s view mode.
        digest.bool(self.wireframe);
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

        OverlayKey::new(
            self.state.topology.topology_revision(),
            self.scene.object_revision(),
            self.state.document.document_revision(),
            digest,
        )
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
        // apart. A `Vec` rather than a predicate closure, because the closure
        // would borrow `self` for the whole loop.
        let selected: Vec<ObjectId> = self.selected_objects().collect();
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
        .wireframe(&mut renderer.overlay, &selected);
    }

    /// Outline every selected solid's edges in the highlight colour (`2.10`).
    /// See [`Frame::selection`], which is where the rule lives.
    pub(super) fn draw_selection(&mut self) {
        // Read before the destructure, for `draw_wireframe`'s reason.
        let selected: Vec<ObjectId> = self.selected_objects().collect();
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
        .selection(&mut renderer.overlay, &selected);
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
            &mut renderer.overlay,
            &state.document,
            meshes.origin(),
            &selected,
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
