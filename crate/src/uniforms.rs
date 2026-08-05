//! GPU uniform block layouts. Field order and padding must match the WGSL
//! `Globals` / `ObjectData` structs exactly.
//!
//! **This module is the f64 -> f32 boundary** for camera and placement data
//! (`AGENTS.md` invariant 2), which is why the constructors take `DMat4`/`DVec3`
//! and the struct fields are `f32`. Doing the narrowing here rather than at each
//! call site means there is exactly one place to audit, and a caller cannot
//! accidentally do arithmetic in f32 before arriving.
//!
//! The struct fields must stay `f32`: they are `Pod` and memcpy'd straight into
//! a uniform buffer whose WGSL counterpart declares `mat4x4<f32>`. WebGPU has no
//! f64 in shaders at all, so widening them is not an option — the narrowing is
//! forced, and the design question is only *where* it happens.
//!
//! Seam left for `0.5b`/`GATE` (invariant 3): a document-origin offset belongs
//! in the arguments handed to these constructors, not in the structs. Subtracting
//! the origin from the camera's world position and folding it into `view_proj`
//! keeps every f32 value near zero at site scale, and needs no signature change
//! here — which is why the offset is not anticipated with a parameter now.

use bytemuck::{Pod, Zeroable};
use glam::{DMat4, DVec3};

/// Per-frame data shared by every draw call. Bound at group 0.
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct Globals {
    pub view_proj: [[f32; 4]; 4],
    /// `xyz` = eye position; `w` padding.
    pub camera_pos: [f32; 4],
    /// `xyz` = normalized direction toward the light; `w` padding.
    pub light_dir: [f32; 4],
    /// `x` minor spacing (m), `y` major spacing (m), `z` fade start, `w` fade end.
    pub grid: [f32; 4],
}

impl Globals {
    /// Narrow a frame's camera state for upload.
    ///
    /// `grid` is already `f32` because its entries are screen-space shader
    /// parameters (spacings and fade radii), not model coordinates — nothing
    /// downstream compares them against kernel geometry.
    pub fn new(view_proj: DMat4, camera_pos: DVec3, light_dir: DVec3, grid: [f32; 4]) -> Self {
        // Normalise in f64: the light direction is a unit vector the shader
        // relies on, and normalising after narrowing would leave it off by the
        // f32 rounding of each component.
        let l = light_dir.normalize_or_zero().as_vec3();
        let camera_pos = camera_pos.as_vec3();
        Self {
            view_proj: view_proj.as_mat4().to_cols_array_2d(),
            camera_pos: [camera_pos.x, camera_pos.y, camera_pos.z, 1.0],
            light_dir: [l.x, l.y, l.z, 0.0],
            grid,
        }
    }
}

/// Per-object data, bound at group 1 through a dynamic offset.
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct ObjectData {
    pub model: [[f32; 4]; 4],
    pub color: [f32; 4],
}

impl ObjectData {
    /// Narrow an object's placement for upload. The transform is a **model**
    /// coordinate and so is f64 upstream of here (invariant 2).
    pub fn new(model: DMat4, color: [f32; 4]) -> Self {
        Self {
            model: model.as_mat4().to_cols_array_2d(),
            color,
        }
    }
}

impl Default for ObjectData {
    fn default() -> Self {
        Self::new(DMat4::IDENTITY, [1.0, 1.0, 1.0, 1.0])
    }
}

/// Round `size` up to the next multiple of `alignment`.
///
/// Dynamic uniform offsets must be multiples of
/// `Limits::min_uniform_buffer_offset_alignment` (typically 256), which is far
/// larger than `size_of::<ObjectData>()`, so each object occupies a padded slot.
pub fn align_to(size: u64, alignment: u64) -> u64 {
    debug_assert!(alignment.is_power_of_two());
    (size + alignment - 1) & !(alignment - 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::OrbitCamera;

    #[test]
    fn align_to_rounds_up_to_power_of_two() {
        assert_eq!(align_to(1, 256), 256);
        assert_eq!(align_to(80, 256), 256);
        assert_eq!(align_to(256, 256), 256);
        assert_eq!(align_to(257, 256), 512);
        assert_eq!(align_to(0, 256), 0);
    }

    #[test]
    fn uniform_sizes_are_as_expected() {
        // 4x4 matrix + 3 vec4 = 64 + 48 = 112 bytes.
        assert_eq!(std::mem::size_of::<Globals>(), 112);
        // 4x4 matrix + vec4 = 80 bytes.
        assert_eq!(std::mem::size_of::<ObjectData>(), 80);
    }

    #[test]
    fn narrowing_the_camera_keeps_every_uploaded_value_finite() {
        // A view-projection built in f64 at the far end of the model bound must
        // still narrow to a usable f32 block: an inf or NaN reaching the shader
        // blanks the frame with no error anywhere.
        let camera = OrbitCamera {
            target: DVec3::new(1.0e4, -1.0e4, 1.0e3),
            ..Default::default()
        };
        let globals = Globals::new(
            camera.view_projection(1.6),
            camera.eye(),
            DVec3::new(0.35, -0.55, 0.75),
            [1.0, 10.0, 100.0, 350.0],
        );
        assert!(globals.view_proj.iter().flatten().all(|v| v.is_finite()));
        assert!(globals.camera_pos.iter().all(|v| v.is_finite()));
        assert!(globals.light_dir.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn the_light_direction_arrives_normalised() {
        // Normalising before the narrowing, not after: the shader treats this as
        // a unit vector, and per-component f32 rounding of an already-unit vector
        // is smaller than rounding then re-normalising would be.
        let globals = Globals::new(
            DMat4::IDENTITY,
            DVec3::ZERO,
            DVec3::new(3.0, 4.0, 0.0),
            [0.0; 4],
        );
        let length = (globals.light_dir[0].powi(2) + globals.light_dir[1].powi(2)).sqrt();
        assert!((length - 1.0).abs() < 1e-6, "light length was {length}");
        // `w` is padding and must stay zero: the shader reads it as a direction.
        assert_eq!(globals.light_dir[3], 0.0);
    }

    #[test]
    fn a_degenerate_light_direction_does_not_become_nan() {
        // `normalize_or_zero` rather than `normalize`, so a zero vector yields a
        // dark frame instead of a NaN that propagates through every fragment.
        let globals = Globals::new(DMat4::IDENTITY, DVec3::ZERO, DVec3::ZERO, [0.0; 4]);
        assert!(globals.light_dir.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn a_placement_transform_survives_narrowing_at_site_scale() {
        // Placement is a model coordinate, so it is f64 up to this point. At the
        // 1e4 m model bound f32 resolves ~1e-3 m, which is the error this
        // boundary is allowed to introduce -- and the reason invariant 3 wants a
        // document-origin offset folded in before we get here.
        let translation = DVec3::new(1.0e4, 1.0e4, 25.0);
        let data = ObjectData::new(DMat4::from_translation(translation), [1.0; 4]);
        let recovered = DVec3::new(
            data.model[3][0] as f64,
            data.model[3][1] as f64,
            data.model[3][2] as f64,
        );
        let error = (recovered - translation).length();
        assert!(
            error < 1.0e-2,
            "narrowing lost {error} m, more than f32 does"
        );
        assert!(data.model.iter().flatten().all(|v| v.is_finite()));
    }
}
