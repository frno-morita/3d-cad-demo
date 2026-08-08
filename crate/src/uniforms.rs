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
//! # The render origin is applied *here* (`0.7a`)
//!
//! The seam this module left for `0.5b`/`GATE` — "a document-origin offset
//! belongs in the arguments handed to these constructors" — is taken, and the
//! sentence that followed it ("needs no signature change here") turned out to be
//! wrong in the way that mattered: `renderer.rs` composed the offset into
//! `view_proj` *before* calling, and `renderer.rs` is `#[cfg(target_arch =
//! "wasm32")]`, so the only host test that could exist wrote the same formula a
//! second time and checked *that*. [`Globals::new`] now takes a [`RenderOrigin`]
//! and does the folding, which is what makes `crate/tests/gate.rs` able to call
//! the real composition rather than a copy of it.
//!
//! Three things happen to that one value, and they are three because a shader
//! needs the offset in three different places:
//!
//! * `view_proj` is post-multiplied by `translate(+offset)`, so the matrix
//!   uploaded maps **render** space to clip. Composing in f64 and narrowing once
//!   is the whole point — the product's translation column is measured from the
//!   render origin, so it is metres rather than site coordinates by the time it
//!   is f32.
//! * `camera_pos` is narrowed **in render space**, because `mesh.wgsl` and
//!   `grid.wgsl` subtract it from an interpolated vertex position that is itself
//!   render-space.
//! * `render_origin` carries the offset itself, for the one consumer that has to
//!   undo all of this: `grid.wgsl` draws lines and world axes at *model*
//!   coordinates, and adds it back.

use bytemuck::{Pod, Zeroable};
use glam::{DMat4, DVec3};

use crate::kernel::tess::RenderOrigin;

/// Per-frame data shared by every draw call. Bound at group 0.
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct Globals {
    /// **Render** space -> clip. See [`Globals::new`]: the caller supplies
    /// model -> clip and the offset is folded in here.
    pub view_proj: [[f32; 4]; 4],
    /// `xyz` = eye position **in render space**; `w` padding.
    pub camera_pos: [f32; 4],
    /// `xyz` = normalized direction toward the light; `w` padding.
    pub light_dir: [f32; 4],
    /// `x` minor spacing (m), `y` major spacing (m), `z` fade start, `w` fade end.
    pub grid: [f32; 4],
    /// `xyz` = [`RenderOrigin::offset`], so a shader recovers a **model**
    /// coordinate as `render_position + render_origin.xyz`; `w` padding.
    ///
    /// Last field rather than beside `camera_pos` so the offsets of everything
    /// already in the block are unchanged — `crate/tests/shaders.rs` compares
    /// every WGSL declaration against `offset_of!`, and three shaders declare
    /// this struct.
    pub render_origin: [f32; 4],
}

impl Globals {
    /// Narrow a frame's camera state for upload, folding in the render origin.
    ///
    /// `view_proj` and `camera_pos` are **model**-space (`AGENTS.md`
    /// invariant 3's document origin is applied here, not by the caller);
    /// `origin` is the origin *this frame's vertices were tessellated against*
    /// ([`TessCache::origin`](crate::kernel::tess::TessCache::origin)), which is
    /// the only value that may be used with them.
    ///
    /// `grid` is already `f32` because its entries are screen-space shader
    /// parameters (spacings and fade radii), not model coordinates — nothing
    /// downstream compares them against kernel geometry.
    pub fn new(
        view_proj: DMat4,
        origin: RenderOrigin,
        camera_pos: DVec3,
        light_dir: DVec3,
        grid: [f32; 4],
    ) -> Self {
        let offset = origin.offset();
        // `translate(+offset)` is render -> model, the inverse of
        // `RenderOrigin::to_render`, applied before the caller's model -> clip.
        let view_proj = view_proj * DMat4::from_translation(offset);
        // Normalise in f64: the light direction is a unit vector the shader
        // relies on, and normalising after narrowing would leave it off by the
        // f32 rounding of each component.
        let l = light_dir.normalize_or_zero().as_vec3();
        let camera_pos = origin.to_render(camera_pos).as_vec3();
        // The offset is the one *large* number in this block, and it survives
        // the narrowing exactly: `RenderOrigin::for_bounds` snaps to a 1024 m
        // grid, and an integer multiple of 1024 is exact in f32 up to 2^24 x
        // 1024 -- six orders of magnitude past the +-1e4 m model bound (D8).
        // So `render + render_origin` in the shader reintroduces no error the
        // f32 vertex did not already carry.
        let o = offset.as_vec3();
        Self {
            view_proj: view_proj.as_mat4().to_cols_array_2d(),
            camera_pos: [camera_pos.x, camera_pos.y, camera_pos.z, 1.0],
            light_dir: [l.x, l.y, l.z, 0.0],
            grid,
            render_origin: [o.x, o.y, o.z, 0.0],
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
    use glam::{Mat4, Vec3};

    /// A coordinate a surveyor would hand you, deliberately not a power of two:
    /// `1e4 + 3.0` is an exact f32, so a round fixture measures nothing (the
    /// `0.1` lesson).
    const SITE: DVec3 = DVec3::new(12345.6789, -9876.54321, 1234.5678);

    /// The origin a 4 m building at [`SITE`] derives. Non-zero by construction —
    /// asserted, because every test below is vacuous at `RenderOrigin::ZERO`.
    fn site_origin() -> RenderOrigin {
        let origin = RenderOrigin::for_bounds(SITE, SITE + DVec3::new(4.0, 4.0, 3.0))
            .expect("finite bounds derive an origin");
        assert_ne!(
            origin,
            RenderOrigin::ZERO,
            "the fixture must move the origin"
        );
        origin
    }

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
        // 4x4 matrix + 4 vec4 = 64 + 64 = 128 bytes.
        assert_eq!(std::mem::size_of::<Globals>(), 128);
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
            site_origin(),
            camera.eye(),
            DVec3::new(0.35, -0.55, 0.75),
            [1.0, 10.0, 100.0, 350.0],
        );
        assert!(globals.view_proj.iter().flatten().all(|v| v.is_finite()));
        assert!(globals.camera_pos.iter().all(|v| v.is_finite()));
        assert!(globals.light_dir.iter().all(|v| v.is_finite()));
        assert!(globals.render_origin.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn the_light_direction_arrives_normalised() {
        // Normalising before the narrowing, not after: the shader treats this as
        // a unit vector, and per-component f32 rounding of an already-unit vector
        // is smaller than rounding then re-normalising would be.
        let globals = Globals::new(
            DMat4::IDENTITY,
            RenderOrigin::ZERO,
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
        let globals = Globals::new(
            DMat4::IDENTITY,
            RenderOrigin::ZERO,
            DVec3::ZERO,
            DVec3::ZERO,
            [0.0; 4],
        );
        assert!(globals.light_dir.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn folding_the_offset_leaves_the_map_unchanged() {
        // The invariant the whole render origin rests on: a render-space vertex
        // under the uploaded matrix lands where the model-space vertex lands
        // under the camera's own matrix. `renderer.rs` used to compose this and
        // is wasm-gated, so this assertion could only ever be a second copy of
        // the formula; it now runs the real one.
        let origin = site_origin();
        let camera = OrbitCamera {
            target: SITE,
            ..Default::default()
        };
        let aspect = 16.0 / 9.0;
        let view_proj = camera.view_projection(aspect);
        let globals = Globals::new(view_proj, origin, camera.eye(), DVec3::Z, [0.0; 4]);

        let corner = SITE + DVec3::new(4.0, 4.0, 3.0);
        let truth = {
            let clip = view_proj * corner.extend(1.0);
            (clip.truncate() / clip.w).as_vec3()
        };
        // As the GPU does it: narrow the matrix and the position, then multiply.
        let clip = Mat4::from_cols_array_2d(&globals.view_proj)
            * origin.to_render(corner).as_vec3().extend(1.0);
        let folded = clip.truncate() / clip.w;
        assert!(
            (folded - truth).abs().max_element() < 1.0e-4,
            "folding the offset changed the map: {truth:?} vs {folded:?}"
        );

        // **The wrong sign is not a small error**, which is what makes this a
        // usable mutation test rather than a tolerance argument: `translate(-offset)`
        // displaces the vertex by twice the offset — kilometres — and puts it
        // outside the NDC cube entirely.
        let mirrored = {
            let clip = view_proj
                * DMat4::from_translation(-origin.offset())
                * origin.to_render(corner).extend(1.0);
            (clip.truncate() / clip.w).as_vec3()
        };
        assert!(
            (mirrored - truth).abs().max_element() > 1.0,
            "a flipped offset landed at {mirrored:?}, so this fixture no longer \
             demonstrates the failure"
        );
    }

    #[test]
    fn the_uploaded_origin_is_the_offset_the_shader_must_add_back() {
        // `grid.wgsl` computes `render_position + render_origin.xyz` and draws
        // its lines and world axes there. A negated field is the classic form of
        // that bug: the grid stays plausible and lands at -offset instead of 0.
        let origin = site_origin();
        let globals = Globals::new(DMat4::IDENTITY, origin, DVec3::ZERO, DVec3::Z, [0.0; 4]);
        let uploaded = Vec3::from_slice(&globals.render_origin[..3]);

        // Exactly, not approximately: `for_bounds` snaps to 1024 m and an
        // integer multiple of 1024 is exact in f32 well past the model bound.
        // If this ever fails the shader-side add-back has become lossy and the
        // grid will shimmer, which no other test here would notice.
        assert_eq!(uploaded.as_dvec3(), origin.offset());

        let recovered = (origin.to_render(SITE).as_vec3() + uploaded).as_dvec3();
        assert!(
            (recovered - SITE).length() < 1.0e-2,
            "render + origin recovered {recovered:?}, not {SITE:?}"
        );
        assert_eq!(globals.render_origin[3], 0.0, "w is padding");
    }

    #[test]
    fn the_camera_position_is_narrowed_in_render_space() {
        // `mesh.wgsl` and `grid.wgsl` subtract this from a render-space vertex,
        // so a model-space eye here makes the specular highlight and the grid
        // fade wrong by the whole offset.
        let origin = site_origin();
        let camera = OrbitCamera {
            target: SITE,
            ..Default::default()
        };
        let globals = Globals::new(
            camera.view_projection(1.6),
            origin,
            camera.eye(),
            DVec3::Z,
            [0.0; 4],
        );
        let uploaded = DVec3::new(
            f64::from(globals.camera_pos[0]),
            f64::from(globals.camera_pos[1]),
            f64::from(globals.camera_pos[2]),
        );
        assert!(
            (uploaded - origin.to_render(camera.eye())).length() < 1.0e-2,
            "the eye was uploaded at {uploaded:?}"
        );
        assert!(
            (uploaded - camera.eye()).length() > 1.0e3,
            "the model-space eye is indistinguishable from the render-space one \
             at this fixture, so the test proves nothing"
        );
        assert_eq!(globals.camera_pos[3], 1.0, "w marks a position");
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
