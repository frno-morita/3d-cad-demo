//! GPU uniform block layouts. Field order and padding must match the WGSL
//! `Globals` / `ObjectData` structs exactly.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};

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
    pub fn new(view_proj: Mat4, camera_pos: Vec3, light_dir: Vec3, grid: [f32; 4]) -> Self {
        let l = light_dir.normalize_or_zero();
        Self {
            view_proj: view_proj.to_cols_array_2d(),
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
    pub fn new(model: Mat4, color: [f32; 4]) -> Self {
        Self {
            model: model.to_cols_array_2d(),
            color,
        }
    }
}

impl Default for ObjectData {
    fn default() -> Self {
        Self::new(Mat4::IDENTITY, [1.0, 1.0, 1.0, 1.0])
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
}
