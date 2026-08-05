//! Z-up orbit camera with interchangeable perspective / orthographic
//! projection. Pure math: no `wgpu` or DOM dependency, so it unit-tests on the
//! host.
//!
//! Conventions: right-handed, **+Z up**, one unit = one metre. `glam`'s
//! `perspective_rh` / `orthographic_rh` both produce the `[0, 1]` depth range
//! that WebGPU expects (the `_gl` variants would be wrong here).

use glam::{Mat4, Vec3};

/// Projection mode. Architectural workflows need orthographic for plans and
/// elevations, and perspective for eye-level views.
#[cfg_attr(
    target_arch = "wasm32",
    wasm_bindgen::prelude::wasm_bindgen
)]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum Projection {
    #[default]
    Perspective,
    Orthographic,
}

/// Canonical CAD viewpoints.
#[cfg_attr(
    target_arch = "wasm32",
    wasm_bindgen::prelude::wasm_bindgen
)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum StandardView {
    Top,
    Bottom,
    Front,
    Back,
    Left,
    Right,
    Iso,
}

/// Pitch is clamped just short of straight up/down: at exactly +/-90 degrees the
/// view direction becomes parallel to the up axis and `look_at` degenerates.
const PITCH_LIMIT: f32 = 89.0 * std::f32::consts::PI / 180.0;
const MIN_DISTANCE: f32 = 0.05;
const MAX_DISTANCE: f32 = 20_000.0;

#[derive(Clone, Debug)]
pub struct OrbitCamera {
    /// Pivot point the camera orbits and looks at, in world space.
    pub target: Vec3,
    /// Azimuth around +Z, in radians.
    pub yaw: f32,
    /// Elevation above the XY plane, in radians.
    pub pitch: f32,
    /// Distance from `target` to the eye, in metres.
    pub distance: f32,
    /// Vertical field of view in radians (also drives orthographic extents).
    pub fov_y: f32,
    pub projection: Projection,
    pub z_near: f32,
    pub z_far: f32,
}

impl Default for OrbitCamera {
    fn default() -> Self {
        let mut cam = Self {
            target: Vec3::ZERO,
            yaw: 0.0,
            pitch: 0.0,
            distance: 25.0,
            fov_y: 55.0_f32.to_radians(),
            projection: Projection::Perspective,
            z_near: 0.1,
            z_far: 5_000.0,
        };
        cam.set_standard_view(StandardView::Iso);
        cam
    }
}

impl OrbitCamera {
    /// Eye position derived from the orbit parameters (Z-up spherical coords).
    pub fn eye(&self) -> Vec3 {
        let (sp, cp) = self.pitch.sin_cos();
        let (sy, cy) = self.yaw.sin_cos();
        self.target + self.distance * Vec3::new(cp * cy, cp * sy, sp)
    }

    pub fn view(&self) -> Mat4 {
        Mat4::look_at_rh(self.eye(), self.target, Vec3::Z)
    }

    /// Half-height of the orthographic view volume at the pivot plane. Derived
    /// from the perspective FOV and distance so toggling projection preserves
    /// the framing.
    pub fn ortho_half_height(&self) -> f32 {
        self.distance * (self.fov_y * 0.5).tan()
    }

    pub fn projection_matrix(&self, aspect: f32) -> Mat4 {
        let aspect = if aspect.is_finite() && aspect > 0.0 {
            aspect
        } else {
            1.0
        };
        match self.projection {
            Projection::Perspective => {
                Mat4::perspective_rh(self.fov_y, aspect, self.z_near, self.z_far)
            }
            Projection::Orthographic => {
                let half_h = self.ortho_half_height().max(1e-4);
                let half_w = half_h * aspect;
                // Orthographic permits a negative near plane, so use a wide
                // symmetric range: nothing behind the pivot gets clipped.
                Mat4::orthographic_rh(
                    -half_w,
                    half_w,
                    -half_h,
                    half_h,
                    -self.z_far,
                    self.z_far,
                )
            }
        }
    }

    pub fn view_projection(&self, aspect: f32) -> Mat4 {
        self.projection_matrix(aspect) * self.view()
    }

    /// Orbit by pointer deltas in radians.
    pub fn orbit(&mut self, delta_yaw: f32, delta_pitch: f32) {
        self.yaw = (self.yaw + delta_yaw).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch + delta_pitch).clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }

    /// Pan the pivot within the camera's screen plane. `dx`/`dy` are fractions
    /// of the viewport (1.0 == a full viewport height), so panning tracks the
    /// cursor at any zoom level.
    pub fn pan(&mut self, dx: f32, dy: f32, aspect: f32) {
        let view = self.view();
        // Rows of the view matrix are the camera basis vectors in world space.
        let right = Vec3::new(view.x_axis.x, view.y_axis.x, view.z_axis.x);
        let up = Vec3::new(view.x_axis.y, view.y_axis.y, view.z_axis.y);

        let half_h = self.ortho_half_height();
        let world_per_unit_y = 2.0 * half_h;
        let world_per_unit_x = world_per_unit_y * aspect.max(1e-4);

        self.target += right * (-dx * world_per_unit_x) + up * (dy * world_per_unit_y);
    }

    /// Zoom multiplicatively. Positive `amount` moves closer.
    pub fn zoom(&mut self, amount: f32) {
        let factor = (-amount).exp();
        self.distance = (self.distance * factor).clamp(MIN_DISTANCE, MAX_DISTANCE);
    }

    pub fn set_projection(&mut self, projection: Projection) {
        self.projection = projection;
    }

    /// Snap to a canonical viewpoint, preserving `target` and `distance`.
    pub fn set_standard_view(&mut self, view: StandardView) {
        let (yaw, pitch) = match view {
            // Looking straight down / up: clamped off the pole to stay stable.
            StandardView::Top => (-std::f32::consts::FRAC_PI_2, PITCH_LIMIT),
            StandardView::Bottom => (-std::f32::consts::FRAC_PI_2, -PITCH_LIMIT),
            // Front looks along +Y, so the eye sits on -Y.
            StandardView::Front => (-std::f32::consts::FRAC_PI_2, 0.0),
            StandardView::Back => (std::f32::consts::FRAC_PI_2, 0.0),
            StandardView::Left => (std::f32::consts::PI, 0.0),
            StandardView::Right => (0.0, 0.0),
            StandardView::Iso => (
                -135.0_f32.to_radians(),
                35.264_f32.to_radians(), // classic isometric elevation
            ),
        };
        self.yaw = yaw.rem_euclid(std::f32::consts::TAU);
        self.pitch = pitch.clamp(-PITCH_LIMIT, PITCH_LIMIT);
    }

    /// Frame an axis-aligned bounding box, centring the pivot and backing off
    /// far enough to fit it in view.
    pub fn fit_bounds(&mut self, min: Vec3, max: Vec3, aspect: f32) {
        self.target = (min + max) * 0.5;
        let extent = (max - min).length();
        if extent <= f32::EPSILON {
            self.distance = 10.0;
            return;
        }
        // Radius of the bounding sphere, with margin.
        let radius = extent * 0.5 * 1.25;
        let vertical = (self.fov_y * 0.5).tan();
        let horizontal = vertical * aspect.max(1e-4);
        let limiting = vertical.min(horizontal).max(1e-4);
        self.distance = (radius / limiting).clamp(MIN_DISTANCE, MAX_DISTANCE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() < eps
    }

    #[test]
    fn eye_respects_z_up_spherical_coords() {
        let mut cam = OrbitCamera::default();
        cam.target = Vec3::ZERO;
        cam.distance = 10.0;

        // Looking from +X: yaw 0, pitch 0.
        cam.yaw = 0.0;
        cam.pitch = 0.0;
        let eye = cam.eye();
        assert!(approx(eye.x, 10.0, 1e-4), "eye was {eye:?}");
        assert!(approx(eye.y, 0.0, 1e-4));
        assert!(approx(eye.z, 0.0, 1e-4));

        // Straight overhead means the eye is on +Z.
        cam.pitch = std::f32::consts::FRAC_PI_2;
        let eye = cam.eye();
        assert!(approx(eye.z, 10.0, 1e-4), "eye was {eye:?}");
    }

    #[test]
    fn pitch_is_clamped_off_the_poles() {
        let mut cam = OrbitCamera::default();
        cam.orbit(0.0, 10.0);
        assert!(cam.pitch <= PITCH_LIMIT);
        cam.orbit(0.0, -100.0);
        assert!(cam.pitch >= -PITCH_LIMIT);
        // A degenerate view matrix would contain NaNs.
        assert!(cam.view().is_finite());
    }

    #[test]
    fn top_view_looks_down_and_is_finite() {
        let mut cam = OrbitCamera::default();
        cam.set_standard_view(StandardView::Top);
        let eye = cam.eye();
        assert!(eye.z > 0.0, "top view eye should be above target: {eye:?}");
        assert!(cam.view().is_finite());
        assert!(cam.view_projection(1.5).is_finite());
    }

    #[test]
    fn front_view_places_eye_on_negative_y() {
        let mut cam = OrbitCamera::default();
        cam.target = Vec3::ZERO;
        cam.set_standard_view(StandardView::Front);
        let eye = cam.eye();
        assert!(eye.y < 0.0, "front view eye should be on -Y: {eye:?}");
        assert!(approx(eye.z, 0.0, 1e-3));
    }

    #[test]
    fn all_standard_views_produce_finite_matrices() {
        for view in [
            StandardView::Top,
            StandardView::Bottom,
            StandardView::Front,
            StandardView::Back,
            StandardView::Left,
            StandardView::Right,
            StandardView::Iso,
        ] {
            let mut cam = OrbitCamera::default();
            cam.set_standard_view(view);
            assert!(cam.view().is_finite(), "{view:?} view not finite");
            for projection in [Projection::Perspective, Projection::Orthographic] {
                cam.set_projection(projection);
                assert!(
                    cam.view_projection(1.777).is_finite(),
                    "{view:?} + {projection:?} not finite"
                );
            }
        }
    }

    #[test]
    fn projections_use_zero_to_one_depth() {
        let cam = OrbitCamera::default();
        for projection in [Projection::Perspective, Projection::Orthographic] {
            let mut cam = cam.clone();
            cam.set_projection(projection);
            let vp = cam.view_projection(1.0);
            // A point at the pivot must land inside the [0,1] depth range.
            let clip = vp * cam.target.extend(1.0);
            let ndc_z = clip.z / clip.w;
            assert!(
                (0.0..=1.0).contains(&ndc_z),
                "{projection:?} depth {ndc_z} outside [0,1]"
            );
        }
    }

    #[test]
    fn zoom_moves_closer_and_clamps() {
        let mut cam = OrbitCamera::default();
        let start = cam.distance;
        cam.zoom(0.5);
        assert!(cam.distance < start);
        // Excessive zoom must not invert or collapse to zero.
        for _ in 0..500 {
            cam.zoom(1.0);
        }
        assert!(cam.distance >= MIN_DISTANCE);
        for _ in 0..500 {
            cam.zoom(-1.0);
        }
        assert!(cam.distance <= MAX_DISTANCE);
    }

    #[test]
    fn orthographic_framing_matches_perspective_at_pivot() {
        let cam = OrbitCamera::default();
        // Half-height at the pivot should agree between both projections,
        // which is what makes toggling visually continuous.
        let expected = cam.distance * (cam.fov_y * 0.5).tan();
        assert!(approx(cam.ortho_half_height(), expected, 1e-5));
    }

    #[test]
    fn pan_moves_target_perpendicular_to_view() {
        let mut cam = OrbitCamera::default();
        cam.set_standard_view(StandardView::Top);
        let before = cam.target;
        cam.pan(0.1, 0.0, 1.5);
        assert!((cam.target - before).length() > 0.0);
        assert!(cam.target.is_finite());
    }

    #[test]
    fn fit_bounds_centres_and_frames() {
        let mut cam = OrbitCamera::default();
        let min = Vec3::new(-5.0, -5.0, 0.0);
        let max = Vec3::new(5.0, 5.0, 10.0);
        cam.fit_bounds(min, max, 1.6);
        let centre = (min + max) * 0.5;
        assert!((cam.target - centre).length() < 1e-5);
        assert!(cam.distance > 0.0 && cam.distance.is_finite());
        assert!(cam.view_projection(1.6).is_finite());
    }

    #[test]
    fn fit_bounds_handles_degenerate_box() {
        let mut cam = OrbitCamera::default();
        cam.fit_bounds(Vec3::ZERO, Vec3::ZERO, 1.6);
        assert!(cam.distance > 0.0);
        assert!(cam.view_projection(1.6).is_finite());
    }
}
