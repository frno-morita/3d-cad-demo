//! The acquisition loop: a pointer ray becomes the world point a tool receives.
//!
//! Task `3.4`. This is the step `3.0` (snaps) and `3.1` (constraints) were both
//! built for and neither could call: `snap.rs` ranks candidates but is never
//! told what to do with the winner, and `constraint.rs` pulls a raw point onto
//! an axis but is never handed one.
//!
//! # Why this is a pure module and not four lines in `wasm_api.rs`
//!
//! The obvious home is the boundary file that owns the pointer events. It is the
//! wrong one: `wasm_api.rs` is `#[cfg(target_arch = "wasm32")]`, and **D40** says
//! a gated module may hold no `#[cfg(test)]` — no runner compiles one, so such a
//! test silently does not exist. The precedence rule below is a decision that can
//! be got wrong in a way no compiler sees, so it lives where `cargo test` reaches
//! it. `wasm_api.rs` keeps only what genuinely names the DOM: reading the pointer
//! event and handing the result to the overlay.
//!
//! # Rhino's precedence: an object snap is final
//!
//! ```text
//! pointer ray ──▶ Snapper::snap ──hit──▶ the snapped point, unmodified
//!                      │
//!                    miss
//!                      ▼
//!              ray ∩ CPlane ──▶ Constraints::apply ──▶ the constrained point
//! ```
//!
//! **A snapped point is not then pulled onto an Ortho axis, and not flattened by
//! Planar either.** That is Rhino's behaviour and it is the only self-consistent
//! one: the whole value of snapping to an endpoint is landing *exactly* on it, so
//! a constraint that moved the result afterwards would produce a point that is
//! neither on the geometry nor on the axis, and the user would have no way to ask
//! for the thing they clicked. The constraints apply to the free pointer, which
//! is the case where the user has expressed no other intent.
//!
//! The converse matters too and is why the snap runs *first* rather than being
//! skipped when a constraint is on: with Ortho armed, an endpoint off the axis is
//! still reachable, exactly as in Rhino, because the snap outranks it.
//!
//! # D12 room
//!
//! [`Acquired`] carries the [`SnapHit`] rather than only the point, so a caller
//! can draw the marker, name the kind in a tooltip, or later record *what* was
//! snapped to as a constraint on the geometry — none of which is reachable from a
//! bare `DVec3`. SmartTrack (the Phase 3 stretch) arrives as a second source of
//! `reference`, which is already a parameter here and not a field.

use glam::{DVec2, DVec3};

use crate::camera::{OrbitCamera, Ray};
use crate::command::constraint::Constraints;
use crate::cplane::CPlane;
use crate::kernel::geom::ray::ray_plane;
use crate::kernel::tol::Tolerance;
use crate::kernel::topo::{SolidId, Topology};
use crate::snap::{SnapHit, SnapKindSet, Snapper};

/// What the view contributes to one acquisition: the ray under the pointer, the
/// camera it was cast from, and the viewport height the pixel radius is measured
/// against.
///
/// Grouped because all three come from the same place and change together — and
/// because [`Snapper::best`] already takes the last two as a pair. The
/// alternative is a ten-argument function, which is both unreadable and over
/// clippy's limit.
///
/// **Pixels here are device pixels**, the unit
/// [`Snapper::radius_px`] is documented in and the unit the renderer is resized
/// in. A caller working in CSS pixels multiplies by the device pixel ratio
/// before it gets here.
#[derive(Clone, Copy, Debug)]
pub struct PointerView<'a> {
    /// The ray from the eye through the pointer.
    pub ray: &'a Ray,
    /// The camera that cast it. Read only for its pixel scale.
    pub camera: &'a OrbitCamera,
    /// Viewport height in device pixels.
    pub viewport_height_px: f64,
}

/// One acquired point, and how it was made.
///
/// The `snap` is what tells a rubber-band preview whether to draw a marker, and
/// what a later feature would read to record the snapped entity. `None` means
/// the point came from the CPlane, constrained or not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Acquired {
    point: DVec3,
    snap: Option<SnapHit>,
}

impl Acquired {
    /// The point, in world (model) coordinates — f64, with no render origin
    /// applied. Invariant 3's offset is a GPU-boundary concern and is subtracted
    /// by whoever uploads this, not here.
    pub const fn point(&self) -> DVec3 {
        self.point
    }

    /// The snap this point came from, if it came from one.
    pub const fn snap(&self) -> Option<SnapHit> {
        self.snap
    }

    /// Did an object snap produce this point?
    pub const fn is_snapped(&self) -> bool {
        self.snap.is_some()
    }
}

/// The pointer settings the status bar drives: which snaps are armed, which
/// drawing constraints are on, and how the screen's pixel density scales the
/// capture radius.
///
/// Settings, not per-query inputs — the same split [`Snapper`] already makes.
/// These change when the user clicks a toggle or drags the window to another
/// display; everything in [`PointerView`] changes on every pointer move.
///
/// Held here rather than on `Session` because `Session` deliberately holds no
/// constraint state (**D38**, and `3.1` says so in as many words), and
/// `session.rs` belongs to another row.
///
/// # The capture radius is a screen-px setting in a device-px query space (`3.9`)
///
/// The pointer, the viewport height and every distance [`Snapper::best`] ranks
/// are in **device** pixels, while the ~10 px feel Rhino tunes a snap radius
/// against is in **screen** (CSS) pixels — on a 2x display the same physical
/// distance is twice as many device pixels. So the stored radius is screen px
/// ([`Acquire::snap_radius_screen_px`], one value with a default so a future
/// settings row changes a source and not call sites — D12), and the [`Snapper`]
/// is always rebuilt carrying `screen radius * device pixel ratio`, which is
/// the device-px radius the query space needs. At ratio 1.0 the two units
/// coincide and nothing changes, which is why the defect survived on 1x
/// displays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Acquire {
    snapper: Snapper,
    constraints: Constraints,
    /// The capture radius, in screen (CSS) pixels. The one stored value the
    /// scaled [`Snapper`] radius is derived from.
    radius_screen_px: f64,
    /// Device pixels per screen pixel, as last told to
    /// [`Acquire::set_device_pixel_ratio`]. 1.0 until the boundary reports one.
    device_pixel_ratio: f64,
}

impl Default for Acquire {
    fn default() -> Self {
        Self {
            snapper: Snapper::default(),
            constraints: Constraints::default(),
            radius_screen_px: Snapper::DEFAULT_RADIUS_PX,
            device_pixel_ratio: 1.0,
        }
    }
}

impl Acquire {
    /// Default snaps ([`SnapKindSet::DEFAULT`] — everything but `Near`), both
    /// constraints off — the state Rhino ships — and a device pixel ratio of
    /// 1.0, under which screen and device pixels coincide.
    pub fn new() -> Self {
        Self::default()
    }

    /// Which snap kinds are armed.
    pub const fn snap_kinds(&self) -> SnapKindSet {
        self.snapper.kinds()
    }

    /// Arm exactly `kinds`. [`SnapKindSet::EMPTY`] is how "snapping off" is
    /// spelled; there is no separate flag.
    ///
    /// Rebuilds the [`Snapper`] through the same scaling every other rebuild
    /// uses, so the stored ratio **survives a kinds toggle** — the rebuild used
    /// to be a bare `Snapper::new(kinds)`, which would have silently reset a
    /// HiDPI radius to its unscaled default the first time the user clicked the
    /// snap bar.
    pub fn set_snap_kinds(&mut self, kinds: SnapKindSet) {
        self.snapper = Self::scaled_snapper(kinds, self.radius_screen_px, self.device_pixel_ratio);
    }

    /// The capture radius setting, in screen (CSS) pixels.
    pub const fn snap_radius_screen_px(&self) -> f64 {
        self.radius_screen_px
    }

    /// The radius the [`Snapper`] actually captures at, in device pixels —
    /// always `snap_radius_screen_px() * device_pixel_ratio()`.
    pub const fn snap_radius_px(&self) -> f64 {
        self.snapper.radius_px()
    }

    /// Device pixels per screen pixel, as last accepted.
    pub const fn device_pixel_ratio(&self) -> f64 {
        self.device_pixel_ratio
    }

    /// Record the display's device pixel ratio and rescale the capture radius.
    ///
    /// The boundary calls this whenever it learns the ratio — at construction
    /// and on every resize, since a window dragged to another display changes
    /// it without any toggle being clicked.
    ///
    /// A ratio that is not finite and positive is **refused and the previous
    /// one kept**: zero would silently disable snapping (a state that already
    /// has a spelling, [`SnapKindSet::EMPTY`]), and a NaN — say, an `undefined`
    /// that crossed the boundary as a number — would poison every distance
    /// comparison. Same fail-closed rule as [`Snapper::with_radius_px`].
    pub fn set_device_pixel_ratio(&mut self, ratio: f64) {
        if !(ratio.is_finite() && ratio > 0.0) {
            return;
        }
        self.device_pixel_ratio = ratio;
        self.snapper = Self::scaled_snapper(self.snapper.kinds(), self.radius_screen_px, ratio);
    }

    /// The one construction site of the scaled [`Snapper`]: `kinds`, capturing
    /// at `radius_screen_px * device_pixel_ratio` device pixels.
    ///
    /// Both inputs are validated at their setters and default finite, so the
    /// product is finite and non-negative and `with_radius_px` cannot refuse
    /// it; the fallback to the unscaled default is defence in depth, not a
    /// reachable state.
    fn scaled_snapper(
        kinds: SnapKindSet,
        radius_screen_px: f64,
        device_pixel_ratio: f64,
    ) -> Snapper {
        Snapper::new(kinds)
            .with_radius_px(radius_screen_px * device_pixel_ratio)
            .unwrap_or_else(|| Snapper::new(kinds))
    }

    /// The drawing constraints, for reading.
    pub const fn constraints(&self) -> Constraints {
        self.constraints
    }

    /// The drawing constraints, for toggling.
    pub const fn constraints_mut(&mut self) -> &mut Constraints {
        &mut self.constraints
    }

    /// Resolve the pointer to a world point.
    ///
    /// `solids` is what the pointer may snap to — the drawn document, as the
    /// caller knows it. `reference` is the point constraints measure from and
    /// the point `Perpendicular`/`Tangent` are constructed from: it is
    /// `Session::last_point`, and `None` (the first pick of a command) means
    /// neither constraint applies, since there is nothing yet to be orthogonal
    /// to.
    ///
    /// `None` when the pointer resolves to nothing: no snap was in range *and*
    /// the ray does not meet the CPlane in front of the eye (an edge-on view, or
    /// the plane behind the camera). That is a real state — the pointer is above
    /// the horizon — and it is reported rather than substituted, because any
    /// substitute would be a point the user did not indicate.
    pub fn point(
        &self,
        topo: &Topology,
        solids: &[SolidId],
        view: &PointerView<'_>,
        cplane: &CPlane,
        reference: Option<DVec3>,
        tol: &Tolerance,
    ) -> Option<Acquired> {
        // Object snaps first, and a hit ends it: see the module docs for why a
        // snapped point is never then constrained.
        if let Some(hit) = self.snap(topo, solids, view, reference, tol) {
            return Some(Acquired {
                point: hit.point(),
                snap: Some(hit),
            });
        }
        let raw = ray_cplane(view.ray, cplane, tol)?;
        let point = self.constraints.apply(raw, reference, cplane, tol)?;
        Some(Acquired { point, snap: None })
    }

    /// The snap half alone, gathered over every shell of every solid.
    ///
    /// Separate so the precedence in [`Acquire::point`] is one readable `if`,
    /// and so a caller that wants to highlight what it would snap to without
    /// acquiring anything has a way in.
    ///
    /// A dead `SolidId` is skipped, not propagated: the same rule
    /// [`Snapper::snap`] applies to a dead shell, and for the same reason — a
    /// stale handle must not stop the pointer snapping to the rest of the model.
    pub fn snap(
        &self,
        topo: &Topology,
        solids: &[SolidId],
        view: &PointerView<'_>,
        reference: Option<DVec3>,
        tol: &Tolerance,
    ) -> Option<SnapHit> {
        if self.snapper.kinds().is_empty() {
            return None;
        }
        let shells: Vec<_> = solids
            .iter()
            .filter_map(|&solid| topo.solid(solid))
            .flat_map(|solid| solid.shells().collect::<Vec<_>>())
            .collect();
        self.snapper.snap(
            topo,
            &shells,
            view.ray,
            view.camera,
            view.viewport_height_px,
            reference,
            tol,
        )
    }
}

/// Where the pointer ray meets the construction plane.
///
/// The arithmetic is
/// [`kernel::geom::ray::ray_plane`](crate::kernel::geom::ray::ray_plane) and no
/// longer lives here: `0.2c` gave it one home once `gumball.rs` was found to
/// carry the same body and the same band, which is what this doc comment used
/// to say was still outstanding. What remains is the adaptation, and it is the
/// reason the shared routine takes a point and a normal rather than a frame —
/// unpacking a `CPlane` is one line here, while the gumball has no `CPlane` to
/// unpack and would have had to build one per drag.
///
/// The unit preconditions the shared band needs are both met by construction:
/// [`CPlane::z_axis`] is unit because `CPlane` guarantees an orthonormal frame,
/// and [`Ray`]'s constructor normalises its direction. So
/// `direction . normal` **is** the sine of the angle between ray and plane, and
/// `tol.angular()` is a scale-free band on it.
///
/// `None` for an edge-on ray and for a plane behind the pointer: under
/// perspective everything past the vanishing line maps to negative `t`, and
/// accepting it would put the point on the opposite side of the model from the
/// cursor.
fn ray_cplane(ray: &Ray, cplane: &CPlane, tol: &Tolerance) -> Option<DVec3> {
    ray_plane(
        ray.origin(),
        ray.direction(),
        cplane.origin(),
        cplane.z_axis(),
        tol,
    )
}

/// The camera's right and up directions in world space, for anything that must
/// face the screen.
///
/// Taken from the view matrix rather than rebuilt from the orbit angles: the
/// view matrix is what the vertices are actually transformed by, so a marker
/// built on these axes stays square under every projection and every standard
/// view, including the ones where a yaw/pitch reconstruction hits a pole.
///
/// `None` if the view matrix is not finite, which means the camera is already
/// unusable.
pub fn screen_axes(camera: &OrbitCamera) -> Option<(DVec3, DVec3)> {
    let view = camera.view();
    // Rows, not columns: the view matrix maps world to eye, so its first two
    // rows are the eye frame's axes expressed in world coordinates.
    let right = view.row(0).truncate();
    let up = view.row(1).truncate();
    (right.is_finite() && up.is_finite()).then_some((right, up))
}

/// A screen-facing square around `point`, `half_extent` metres to the half-side,
/// as a closed ring of five points.
///
/// Closed — the last point repeats the first — so a caller can hand it straight
/// to a polyline producer without knowing to close it. `right` and `up` come
/// from [`screen_axes`]; scaling `half_extent` by the metres-per-pixel at
/// `point` is what makes the glyph a constant size on screen, the same rule
/// `4.0`'s gumball follows.
pub fn marker_ring(point: DVec3, half_extent: f64, right: DVec3, up: DVec3) -> [DVec3; 5] {
    let (dx, dy) = (right * half_extent, up * half_extent);
    [
        point - dx - dy,
        point + dx - dy,
        point + dx + dy,
        point - dx + dy,
        point - dx - dy,
    ]
}

/// Pixel coordinates within the viewport to normalised device coordinates.
///
/// The one place the y flip lives: pointer events count down from the top of the
/// canvas and NDC counts up from the centre, so a caller that forgets this gets
/// a snap that works and a rubber band that mirrors about the horizon — visible
/// only once the pointer leaves the middle row of the viewport.
///
/// `None` for a degenerate viewport, where there is no coordinate to return.
pub fn ndc_from_pixels(x_px: f64, y_px: f64, width_px: f64, height_px: f64) -> Option<DVec2> {
    if !(width_px > 0.0 && height_px > 0.0) || !x_px.is_finite() || !y_px.is_finite() {
        return None;
    }
    let ndc = DVec2::new(
        (x_px / width_px) * 2.0 - 1.0,
        1.0 - (y_px / height_px) * 2.0,
    );
    ndc.is_finite().then_some(ndc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::Projection;
    use crate::kernel::ops::extrude::{extrude, Profile};
    use crate::kernel::topo::id::FeatureId;
    use crate::snap::SnapKind;

    const HEIGHT_PX: f64 = 800.0;
    const WIDTH_PX: f64 = 1200.0;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    /// A 4 x 4 x 3 m box with its base on the world XY plane and its near-lower
    /// corner at the origin, so every corner is a round number and an `End`
    /// candidate sits exactly at `(0, 0, 0)`.
    fn box_topology() -> (Topology, Vec<SolidId>) {
        let mut topo = Topology::new();
        let ring = [
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(4.0, 0.0, 0.0),
            DVec3::new(4.0, 4.0, 0.0),
            DVec3::new(0.0, 4.0, 0.0),
        ];
        let solid = extrude(
            &mut topo,
            &Profile::polygon(&ring, &[]),
            DVec3::Z * 3.0,
            FeatureId::new(1),
            &tol(),
        )
        .expect("a box extrudes");
        (topo, vec![solid])
    }

    /// A camera looking at `target` from far enough away that the whole box is
    /// in view, in orthographic so the pixel scale is constant and a test can
    /// reason about it.
    fn camera_on(target: DVec3) -> OrbitCamera {
        let mut camera = OrbitCamera {
            target,
            distance: 40.0,
            ..OrbitCamera::default()
        };
        camera.set_projection(Projection::Orthographic);
        camera
    }

    /// The ray through the pixel the given world point projects to — the inverse
    /// trip a real pointer makes, so a test can aim at geometry without knowing
    /// the camera's arithmetic.
    fn ray_at(camera: &OrbitCamera, world: DVec3, offset_px: DVec2) -> Ray {
        let aspect = WIDTH_PX / HEIGHT_PX;
        let ndc = camera
            .world_to_ndc(world, aspect)
            .expect("in front of the eye");
        let px = DVec2::new(
            (ndc.x + 1.0) * 0.5 * WIDTH_PX + offset_px.x,
            (1.0 - ndc.y) * 0.5 * HEIGHT_PX + offset_px.y,
        );
        let ndc = ndc_from_pixels(px.x, px.y, WIDTH_PX, HEIGHT_PX).expect("a real viewport");
        camera.ray_from_ndc(ndc, aspect).expect("a usable ray")
    }

    fn view<'a>(ray: &'a Ray, camera: &'a OrbitCamera) -> PointerView<'a> {
        PointerView {
            ray,
            camera,
            viewport_height_px: HEIGHT_PX,
        }
    }

    /// The pointer within a few pixels of a box corner acquires that corner
    /// *exactly*, not the point on the CPlane under the cursor. Exactness is the
    /// whole purpose of a snap: an endpoint that came back a millimetre off
    /// would be indistinguishable from no snap at all in a picture and wrong in
    /// every dimension read off it afterwards.
    #[test]
    fn a_snapped_corner_is_the_corner_exactly() {
        let (topo, solids) = box_topology();
        let corner = DVec3::new(4.0, 4.0, 3.0);
        let camera = camera_on(DVec3::new(2.0, 2.0, 1.5));
        let ray = ray_at(&camera, corner, DVec2::new(3.0, -2.0));

        let acquired = Acquire::new()
            .point(
                &topo,
                &solids,
                &view(&ray, &camera),
                &CPlane::world(),
                None,
                &tol(),
            )
            .expect("the pointer is over the model");

        assert_eq!(acquired.point(), corner, "exactly, not nearly");
        assert_eq!(
            acquired.snap().map(|hit| hit.kind()),
            Some(SnapKind::End),
            "a corner is an End"
        );
    }

    /// Rhino's precedence, and the reason this module exists: Ortho does **not**
    /// get to move a point the user snapped to. Deleting the early return in
    /// `point` turns this red — the corner would be pulled onto the X axis
    /// through the reference and land somewhere on neither.
    #[test]
    fn an_object_snap_outranks_ortho() {
        let (topo, solids) = box_topology();
        let corner = DVec3::new(4.0, 4.0, 3.0);
        let camera = camera_on(DVec3::new(2.0, 2.0, 1.5));
        let ray = ray_at(&camera, corner, DVec2::ZERO);

        let mut acquire = Acquire::new();
        acquire.constraints_mut().set_ortho(true);
        acquire.constraints_mut().set_planar(true);
        // A reference the corner is emphatically not orthogonal to, and at a
        // different height, so both constraints would move it if either applied.
        let reference = Some(DVec3::new(1.0, 0.5, 0.0));

        let acquired = acquire
            .point(
                &topo,
                &solids,
                &view(&ray, &camera),
                &CPlane::world(),
                reference,
                &tol(),
            )
            .expect("the pointer is over the model");

        assert!(acquired.is_snapped());
        assert_eq!(
            acquired.point(),
            corner,
            "neither Ortho nor Planar moved it"
        );
    }

    /// With nothing under the pointer the point comes from the CPlane, and the
    /// constraints are what shape it. Ortho on: the result is on the reference's
    /// CPlane axis, so one of the two in-plane offsets is zero.
    #[test]
    fn a_free_pointer_lands_on_the_cplane_and_ortho_applies() {
        let (topo, solids) = box_topology();
        let cplane = CPlane::world();
        let camera = camera_on(DVec3::new(2.0, 2.0, 0.0));
        // Well away from the box, so no snap is in range.
        let aim = DVec3::new(-30.0, -8.0, 0.0);
        let ray = ray_at(&camera, aim, DVec2::ZERO);
        let reference = DVec3::new(0.0, 0.0, 0.0);

        let free = Acquire::new()
            .point(
                &topo,
                &solids,
                &view(&ray, &camera),
                &cplane,
                Some(reference),
                &tol(),
            )
            .expect("the ray meets the plane");
        assert!(!free.is_snapped(), "nothing is near the pointer out here");
        assert!(
            cplane.contains_point(free.point(), &tol()),
            "an unconstrained pointer point is on the construction plane"
        );

        let mut ortho = Acquire::new();
        ortho.constraints_mut().set_ortho(true);
        let pulled = ortho
            .point(
                &topo,
                &solids,
                &view(&ray, &camera),
                &cplane,
                Some(reference),
                &tol(),
            )
            .expect("the ray meets the plane");

        let delta = pulled.point() - reference;
        let (du, dv) = (delta.dot(cplane.x_axis()), delta.dot(cplane.y_axis()));
        assert!(
            du.abs() < 1e-9 || dv.abs() < 1e-9,
            "Ortho leaves exactly one in-plane coordinate: ({du}, {dv})"
        );
    }

    /// No reference means the first pick of a command, where neither constraint
    /// has anything to hold the point against — so an armed Ortho must not
    /// silently measure from the CPlane origin instead. `3.1` made that decision;
    /// this is the acquisition loop honouring it.
    #[test]
    fn the_first_pick_of_a_command_is_unconstrained() {
        let (topo, solids) = box_topology();
        let cplane = CPlane::world();
        let camera = camera_on(DVec3::new(2.0, 2.0, 0.0));
        let ray = ray_at(&camera, DVec3::new(-30.0, -8.0, 0.0), DVec2::ZERO);

        let mut acquire = Acquire::new();
        acquire.constraints_mut().set_ortho(true);
        let with_reference =
            acquire.point(&topo, &solids, &view(&ray, &camera), &cplane, None, &tol());
        let unconstrained =
            Acquire::new().point(&topo, &solids, &view(&ray, &camera), &cplane, None, &tol());

        assert_eq!(
            with_reference.map(|a| a.point()),
            unconstrained.map(|a| a.point()),
            "with no reference, Ortho is the identity"
        );
    }

    /// Snapping off is `SnapKindSet::EMPTY`, and it really is off: the same ray
    /// that hit a corner above now falls through to the CPlane.
    #[test]
    fn empty_snap_kinds_disarm_the_snap_entirely() {
        let (topo, solids) = box_topology();
        let corner = DVec3::new(4.0, 4.0, 3.0);
        let camera = camera_on(DVec3::new(2.0, 2.0, 1.5));
        let ray = ray_at(&camera, corner, DVec2::ZERO);

        let mut acquire = Acquire::new();
        acquire.set_snap_kinds(SnapKindSet::EMPTY);
        let acquired = acquire
            .point(
                &topo,
                &solids,
                &view(&ray, &camera),
                &CPlane::world(),
                None,
                &tol(),
            )
            .expect("the ray still meets the CPlane");

        assert!(!acquired.is_snapped());
        assert_ne!(acquired.point(), corner);
    }

    /// A ray that runs along the construction plane meets it everywhere or
    /// nowhere, and there is no point to return. Reported, never substituted —
    /// the alternative is a point flying off to the horizon as the view goes
    /// edge-on, which reads as a bug in the tool rather than in the view.
    #[test]
    fn an_edge_on_ray_acquires_nothing() {
        let (topo, solids) = box_topology();
        let mut camera = camera_on(DVec3::ZERO);
        // Looking along the plane: the eye is level with it and aimed across it.
        camera.set_standard_view(crate::camera::StandardView::Front);
        let aspect = WIDTH_PX / HEIGHT_PX;
        let ray = camera
            .ray_from_ndc(DVec2::ZERO, aspect)
            .expect("a usable ray");

        // A CPlane containing the view direction: the front view looks along +Y,
        // so a plane whose normal is +Y is seen edge-on.
        let edge_on = CPlane::from_normal(DVec3::ZERO, camera.forward().cross(DVec3::Z))
            .expect("a usable frame");
        let mut acquire = Acquire::new();
        acquire.set_snap_kinds(SnapKindSet::EMPTY);

        assert_eq!(
            acquire.point(&topo, &solids, &view(&ray, &camera), &edge_on, None, &tol()),
            None
        );
    }

    /// The plane behind the camera is not acquirable: under perspective the far
    /// side of the vanishing line solves to a negative `t`, and taking it would
    /// mirror the point to the opposite side of the model.
    #[test]
    fn a_plane_behind_the_pointer_acquires_nothing() {
        let (topo, solids) = box_topology();
        let mut camera = camera_on(DVec3::ZERO);
        camera.set_projection(Projection::Perspective);
        let aspect = WIDTH_PX / HEIGHT_PX;
        let ray = camera
            .ray_from_ndc(DVec2::ZERO, aspect)
            .expect("a usable ray");
        // A plane parallel to the one through the target, but well behind the eye.
        let behind = CPlane::from_normal(camera.eye() - camera.forward() * 10.0, camera.forward())
            .expect("a usable frame");

        let mut acquire = Acquire::new();
        acquire.set_snap_kinds(SnapKindSet::EMPTY);
        assert_eq!(
            acquire.point(&topo, &solids, &view(&ray, &camera), &behind, None, &tol()),
            None
        );
    }

    /// The y flip is real: the top of the viewport is `+1` in NDC and the bottom
    /// is `-1`, while pixels count the other way. Centre maps to the origin.
    #[test]
    fn pixels_to_ndc_flips_y_and_centres() {
        let centre = ndc_from_pixels(WIDTH_PX * 0.5, HEIGHT_PX * 0.5, WIDTH_PX, HEIGHT_PX)
            .expect("a real viewport");
        assert!(centre.abs_diff_eq(DVec2::ZERO, 1e-12));

        let top_left = ndc_from_pixels(0.0, 0.0, WIDTH_PX, HEIGHT_PX).expect("a real viewport");
        assert!(
            top_left.abs_diff_eq(DVec2::new(-1.0, 1.0), 1e-12),
            "{top_left}"
        );

        let bottom_right =
            ndc_from_pixels(WIDTH_PX, HEIGHT_PX, WIDTH_PX, HEIGHT_PX).expect("a real viewport");
        assert!(bottom_right.abs_diff_eq(DVec2::new(1.0, -1.0), 1e-12));
    }

    #[test]
    fn a_degenerate_viewport_has_no_coordinates() {
        assert_eq!(ndc_from_pixels(10.0, 10.0, 0.0, HEIGHT_PX), None);
        assert_eq!(ndc_from_pixels(10.0, 10.0, WIDTH_PX, 0.0), None);
        assert_eq!(ndc_from_pixels(f64::NAN, 10.0, WIDTH_PX, HEIGHT_PX), None);
    }

    /// The screen axes really face the screen: stepping along `right` moves the
    /// projection right, and along `up` moves it up. Asserted through
    /// `world_to_ndc` rather than against a hand-written matrix, so the test
    /// measures the property the marker needs rather than the derivation.
    #[test]
    fn the_screen_axes_face_the_screen() {
        let aspect = WIDTH_PX / HEIGHT_PX;
        for view in [
            crate::camera::StandardView::Top,
            crate::camera::StandardView::Front,
            crate::camera::StandardView::Iso,
        ] {
            let mut camera = camera_on(DVec3::new(1.0, 2.0, 0.5));
            camera.set_standard_view(view);
            let (right, up) = screen_axes(&camera).expect("a usable camera");

            let at = camera.target;
            let base = camera.world_to_ndc(at, aspect).expect("in view");
            let moved_right = camera.world_to_ndc(at + right, aspect).expect("in view");
            let moved_up = camera.world_to_ndc(at + up, aspect).expect("in view");

            assert!(moved_right.x > base.x, "{view:?}: right is rightwards");
            assert!(
                (moved_right.y - base.y).abs() < 1e-9,
                "{view:?}: right does not drift vertically"
            );
            assert!(moved_up.y > base.y, "{view:?}: up is upwards");
            assert!(
                (moved_up.x - base.x).abs() < 1e-9,
                "{view:?}: up does not drift horizontally"
            );
        }
    }

    /// The marker is a closed, planar square centred on the point: four equal
    /// sides, and the ring returns to where it started so a polyline producer
    /// draws all four.
    #[test]
    fn the_marker_is_a_closed_square_about_the_point() {
        let point = DVec3::new(3.0, -1.0, 2.0);
        let ring = marker_ring(point, 0.25, DVec3::X, DVec3::Y);

        assert_eq!(ring[0], ring[4], "closed");
        let centre = ring[..4].iter().copied().sum::<DVec3>() / 4.0;
        assert!(centre.abs_diff_eq(point, 1e-12), "centred: {centre}");
        for pair in ring.windows(2) {
            let side = (pair[1] - pair[0]).length();
            assert!(
                (side - 0.5).abs() < 1e-12,
                "every side is 2 x the half extent, got {side}"
            );
        }
    }

    // -- the device pixel ratio (`3.9`) ------------------------------------

    /// **The regression guard.** A ratio of 1.0 is the identity: screen and
    /// device pixels coincide, so the whole struct — radius included — is
    /// exactly what `new()` built. This is the 1x display, the configuration
    /// in which the original defect was invisible.
    #[test]
    fn a_device_pixel_ratio_of_one_changes_nothing() {
        let mut acquire = Acquire::new();
        acquire.set_device_pixel_ratio(1.0);
        assert_eq!(acquire, Acquire::new());
        assert_eq!(acquire.snap_radius_px(), Snapper::DEFAULT_RADIUS_PX);
    }

    /// The capture radius in device pixels is the screen-px setting times the
    /// ratio — pinned at 2x, the display the defect was measured on.
    #[test]
    fn the_capture_radius_scales_with_the_device_pixel_ratio() {
        let mut acquire = Acquire::new();
        acquire.set_device_pixel_ratio(2.0);
        assert_eq!(acquire.snap_radius_screen_px(), Snapper::DEFAULT_RADIUS_PX);
        assert_eq!(
            acquire.snap_radius_px(),
            Snapper::DEFAULT_RADIUS_PX * 2.0,
            "device-px radius is the screen-px setting scaled by the ratio"
        );
    }

    /// **The trap this row exists for**: `set_snap_kinds` rebuilds the
    /// [`Snapper`] from scratch, so a stored ratio must survive a kinds toggle
    /// — under the old bare `Snapper::new(kinds)` rebuild, one click on the
    /// snap bar silently reset a 2x radius to half its size.
    #[test]
    fn the_ratio_survives_a_kinds_toggle() {
        let mut acquire = Acquire::new();
        acquire.set_device_pixel_ratio(2.0);
        acquire.set_snap_kinds(SnapKindSet::EMPTY.with(SnapKind::End));

        assert_eq!(acquire.snap_kinds(), SnapKindSet::EMPTY.with(SnapKind::End));
        assert_eq!(acquire.device_pixel_ratio(), 2.0);
        assert_eq!(
            acquire.snap_radius_px(),
            Snapper::DEFAULT_RADIUS_PX * 2.0,
            "toggling a kind must not reset the scaled radius"
        );
    }

    /// A ratio that is not finite and positive is refused and the previous one
    /// kept: zero is "snapping off" wearing a different spelling, and NaN — an
    /// `undefined` that crossed the boundary as a number — would poison every
    /// distance comparison.
    #[test]
    fn an_unusable_ratio_is_refused() {
        let mut acquire = Acquire::new();
        acquire.set_device_pixel_ratio(2.0);
        for bad in [0.0, -1.5, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            acquire.set_device_pixel_ratio(bad);
            assert_eq!(acquire.device_pixel_ratio(), 2.0, "refused {bad}");
            assert_eq!(acquire.snap_radius_px(), Snapper::DEFAULT_RADIUS_PX * 2.0);
        }
    }

    /// **The defect, made executable.** The same pointer aim, the same
    /// geometry, one physical screen: a corner ~15 device px away is outside
    /// the default radius at ratio 1 — but on a 2x display those 15 device px
    /// are 7.5 screen px, well inside the ~10-screen-px feel the radius is
    /// tuned to, so with the ratio recorded the same aim snaps.
    #[test]
    fn a_hidpi_display_captures_the_same_screen_distance() {
        let (topo, solids) = box_topology();
        let corner = DVec3::new(4.0, 4.0, 3.0);
        let camera = camera_on(DVec3::new(2.0, 2.0, 1.5));
        let ray = ray_at(&camera, corner, DVec2::new(15.0, 0.0));

        let mut acquire = Acquire::new();
        let missed = acquire
            .point(
                &topo,
                &solids,
                &view(&ray, &camera),
                &CPlane::world(),
                None,
                &tol(),
            )
            .expect("the ray still meets the CPlane");
        assert!(
            !missed.is_snapped(),
            "at ratio 1, 15 device px is outside the 10 px radius"
        );

        acquire.set_device_pixel_ratio(2.0);
        let snapped = acquire
            .point(
                &topo,
                &solids,
                &view(&ray, &camera),
                &CPlane::world(),
                None,
                &tol(),
            )
            .expect("the pointer is over the model");
        assert!(snapped.is_snapped(), "the same aim on a 2x display snaps");
        assert_eq!(snapped.point(), corner, "and to the corner exactly");
    }
}
