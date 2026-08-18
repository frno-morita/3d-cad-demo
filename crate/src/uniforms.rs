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
//! * `render_origin` carries the offset itself, so a shader can recover a
//!   *model* coordinate as `render_position + render_origin.xyz`. **No shader
//!   reads it today** (`TOOL-117`): `grid.wgsl` did, adding it back to draw
//!   lines and world axes at model coordinates, until `5.3` moved the grid
//!   onto a plane-local varying — world XY of a point on a tilted CPlane is a
//!   projection, so the old expression gave spacing that was not metres on
//!   the plane. The field stays for the next consumer that wants model
//!   coordinates (a world-axis overlay, a model-space texture); do not put
//!   the add-back into `grid.wgsl` on finding it absent — that silently
//!   breaks the grid on every non-world CPlane.
//!
//! # The layout table lives here too (`TOOL-24`)
//!
//! Field offsets were never the only thing the two sides had to agree on. A
//! `@group(1)` written where the pipeline binds group 0, or a four-component
//! vertex attribute declared for a `vec3<f32>` input, is the same class of
//! defect — legal on both sides, caught by nothing, first seen as a blank
//! canvas. It was unchecked for the same reason the offsets nearly were:
//! `renderer.rs` and `scene.rs` are `#[cfg(target_arch = "wasm32")]`, so no host
//! test can read a vertex buffer layout or a bind group layout out of them.
//!
//! So the table is **plain data, here**: [`UNIFORM_BLOCKS`] for the bind
//! indices, [`MESH_VERTEX_LAYOUT`] and [`OVERLAY_VERTEX_LAYOUT`] for the vertex
//! attributes. `renderer.rs` and `scene.rs` *build* their descriptors from it —
//! that half is not optional, since a table nothing binds would let the gate
//! compare shaders against a declaration no pipeline uses and report green — and
//! `crate/tests/shaders.rs` asserts every shader against the same values. It is
//! data rather than a `wgpu` type because invariant 1 forbids this module naming
//! the GPU stack in any form, which `crate/tests/purity.rs` enforces.
//!
//! Three links, each checked somewhere that runs on the host:
//!
//! | Link | Checked by |
//! | --- | --- |
//! | table -> `geometry::Vertex` / `LineVertex` | `the_declared_vertex_layouts_pack_their_rust_structs` below |
//! | table -> the descriptors the GPU receives | construction: the descriptors are built from it |
//! | table -> WGSL | `crate/tests/shaders.rs` |

use bytemuck::{Pod, Zeroable};
use glam::{DMat4, DVec3};

use core::mem::{offset_of, size_of};

use crate::geometry::{LineVertex, Vertex};
use crate::kernel::tess::RenderOrigin;

/// No active section: the `clip_plane` value that keeps everything. The w
/// component is the whole point — `dot(p, normal) - w` is then positive for
/// every finite `p`, including the render-space origin, and `f32::MAX` (not
/// `INF`) keeps the subtraction finite so the comparison never consults a
/// NaN. Written as a constant so `Globals::new`'s `Option` arm and the host
/// tests share one definition.
pub const NO_CLIP_PLANE: [f32; 4] = [0.0, 0.0, 0.0, -f32::MAX];

/// Per-frame data shared by every draw call. Bound at [`GLOBALS_BLOCK`].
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
    /// **Read by one shader** (`TOOL-410`): `mesh.wgsl` adds `.z` back to the
    /// interpolated render-space z to recover *model* elevation for the
    /// terrain contour rings — the first consumer of exactly the kind this
    /// field was kept for after `5.3` moved the grid onto a plane-local
    /// varying (`TOOL-117`). The add-back is sound because the offset snaps
    /// to 1024 m and is exact in f32 (see [`Globals::new`]); do NOT put it
    /// back into `grid.wgsl`, whose lines are plane-local on purpose — that
    /// silently breaks the grid on every non-world CPlane.
    ///
    /// Placed after `grid` rather than beside `camera_pos` so the offsets of
    /// everything before it were unchanged when it landed — `crate/tests/shaders.rs`
    /// compares every WGSL declaration against `offset_of!`, and three
    /// shaders declare this struct.
    pub render_origin: [f32; 4],
    /// The live section cut (`TOOL-204`): `xyz` = unit plane normal pointing
    /// toward the **kept** side, `w` = signed distance from the render-space
    /// origin — a fragment at `p` is discarded when
    /// `dot(p, xyz) - w < 0`. All in **render** space, the space every
    /// interpolated fragment position already lives in, so the test needs no
    /// matrix. `[0, 0, 0, -f32::MAX]` when no section is active: every point
    /// clears it by the whole float range, so the same field serves both
    /// states and the shader has no branch on a mode flag.
    ///
    /// Placed after `render_origin` for its reason: the offsets of everything
    /// before it are unchanged, which is what lets the three WGSL
    /// declarations and `crate/tests/shaders.rs`'s size check move in one
    /// edit.
    pub clip_plane: [f32; 4],
    /// The always-on terrain contour display (`TOOL-410`): `x` = iso-line
    /// interval in **metres** (invariant 5), `0` when the display is off —
    /// one value serves both states, `clip_plane`'s pattern, so the shader
    /// has no mode branch; `y` = every Nth ring drawn heavier as an index
    /// contour (`Document::contour_index`'s convention, default 5); `z`/`w`
    /// reserved (slope/aspect tinting is the named sibling, D12).
    ///
    /// f32 is sound here because the shader compares it against
    /// **render-relative** z plus the exact 1024 m-snapped origin — no model
    /// coordinate is narrowed (invariant 3's whole point). Set by
    /// [`Globals::with_contour`]; [`Globals::new`] leaves it all-zero (off),
    /// which is what keeps the constructor's signature — and its callers in
    /// `crate/tests/gate.rs` — unchanged.
    ///
    /// Placed after `clip_plane` for its reason: everything before it keeps
    /// its offset, so the WGSL declarations move in one mechanical edit.
    pub contour: [f32; 4],
    /// **Clip -> render** space: the exact f64 inverse of [`Globals::view_proj`],
    /// narrowed once (`TOOL-411`). The SSAO pass reconstructs a render-space
    /// position from `(uv, depth)` with it — and because it is the inverse of
    /// the *whole* view-projection, the reconstruction is correct under both
    /// projections [`CameraProjection`](crate::camera::CameraProjection)
    /// offers, perspective and orthographic, with no per-mode branch.
    ///
    /// Inverted **in f64, before narrowing**: inverting the narrowed matrix
    /// would compound f32 rounding through the adjugate; inverting the f64
    /// product and narrowing the result keeps the same one-narrowing rule the
    /// forward matrix follows (invariant 2).
    ///
    /// Last field for `clip_plane`'s reason: everything before it keeps its
    /// offset, so the five WGSL declarations and `crate-wasm/tests/shaders.rs`'s
    /// size assertion move in one mechanical edit.
    pub inv_view_proj: [[f32; 4]; 4],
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
    ///
    /// `clip` is the live section cut, when one is: `(origin, normal)` in
    /// **model** space, with `normal` unit and pointing toward the side of
    /// the plane that stays visible. It is folded into render space here,
    /// for the module header's reason — the plane is the same derivation the
    /// DXF drawing consumes ([`Document::sections`], `TOOL-152`), so doing
    /// the transform at the f64 -> f32 boundary keeps the cut the view and
    /// the cut the drawing literally one value. The **caller** decides which
    /// stored section is live; this constructor only narrows.
    pub fn new(
        view_proj: DMat4,
        origin: RenderOrigin,
        camera_pos: DVec3,
        light_dir: DVec3,
        grid: [f32; 4],
        clip: Option<(DVec3, DVec3)>,
    ) -> Self {
        let offset = origin.offset();
        // `translate(+offset)` is render -> model, the inverse of
        // `RenderOrigin::to_render`, applied before the caller's model -> clip.
        let view_proj = view_proj * DMat4::from_translation(offset);
        // Inverted here, in f64, from the render-space product — the one
        // matrix the SSAO reconstruction must undo (`TOOL-411`). See the
        // field doc for why the inversion precedes the narrowing.
        let inv_view_proj = view_proj.inverse();
        // Normalise in f64: the light direction is a unit vector the shader
        // relies on, and normalising after narrowing would leave it off by the
        // f32 rounding of each component.
        let l = light_dir.normalize_or_zero().as_vec3();
        let camera_pos = origin.to_render(camera_pos).as_vec3();
        let clip_plane = match clip {
            Some((point, normal)) => {
                // Normalise in f64, for the light's reason: the shader's sign
                // test is only as stable as the direction it is taken against.
                // A zero or non-finite normal cannot normalise and collapses
                // to NO_CLIP_PLANE — a section that cannot say which side it
                // keeps keeps everything, rather than discarding the model
                // behind a silent NaN.
                let n = normal.normalize_or_zero();
                if n.length_squared() == 0.0 || !point.is_finite() {
                    NO_CLIP_PLANE
                } else {
                    // Translate the plane into render space along the normal:
                    // d_render = n . (point - offset), exactly — the offset
                    // snaps to 1024 m, so its dot with a unit vector is an
                    // integer multiple of 1024 and the narrowing loses nothing
                    // the vertex never had. The alternative, transforming the
                    // plane as four coefficients, is the general form for a
                    // matrix with a non-uniform inverse-transpose; a pure
                    // translation needs only this.
                    let d = n.dot(origin.to_render(point));
                    let n = n.as_vec3();
                    [n.x, n.y, n.z, d as f32]
                }
            }
            None => NO_CLIP_PLANE,
        };
        // The offset is the one *large* number in this block, and it survives
        // the narrowing exactly: `RenderOrigin::for_bounds` snaps to a 1024 m
        // grid, and an integer multiple of 1024 is exact in f32 up to 2^24 x
        // 1024 -- six orders of magnitude past the +-1e4 m model bound (D8).
        // So a shader computing `render + render_origin` reintroduces no error
        // the f32 vertex did not already carry.
        let o = offset.as_vec3();
        Self {
            view_proj: view_proj.as_mat4().to_cols_array_2d(),
            camera_pos: [camera_pos.x, camera_pos.y, camera_pos.z, 1.0],
            light_dir: [l.x, l.y, l.z, 0.0],
            grid,
            render_origin: [o.x, o.y, o.z, 0.0],
            clip_plane,
            contour: [0.0; 4],
            inv_view_proj: inv_view_proj.as_mat4().to_cols_array_2d(),
        }
    }

    /// Set the terrain contour display (`TOOL-410`): `interval_m` metres
    /// between iso-lines — `0.0` is the off state, uploaded as-is — and every
    /// `index_every`th ring drawn heavier as an index contour.
    ///
    /// A builder rather than two more parameters on [`Globals::new`], so the
    /// constructor's existing callers (`crate/tests/gate.rs` among them) keep
    /// compiling unchanged and a caller with no opinion gets the honest
    /// default: no rings. The values are shader parameters like `grid`'s
    /// spacings — metres, but compared only against render-relative z — so
    /// they arrive already narrowed for `grid`'s reason.
    ///
    /// Non-finite or negative input collapses to the off state rather than
    /// uploading a NaN the fragment stage divides by
    /// (`normalize_or_zero`'s reason, one field over).
    pub fn with_contour(mut self, interval_m: f32, index_every: f32) -> Self {
        let interval = if interval_m.is_finite() && interval_m > 0.0 {
            interval_m
        } else {
            0.0
        };
        let every = if index_every.is_finite() && index_every >= 1.0 {
            index_every
        } else {
            1.0
        };
        self.contour = [interval, every, 0.0, 0.0];
        self
    }
}

/// Per-object data, bound at [`OBJECT_BLOCK`] through a dynamic offset.
#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
pub struct ObjectData {
    pub model: [[f32; 4]; 4],
    pub color: [f32; 4],
    /// Per-object display flags (`TOOL-410`): `x` = `1.0` for a terrain
    /// (heightfield display) object, which is what lets `mesh.wgsl` draw its
    /// contour rings while every other solid renders exactly as before —
    /// data handed to the write, never a "terrain" special case in the
    /// shader, so widening which objects ring is an upload-side change
    /// (D12: the "contours on any solid" display mode). `y` reserved for a
    /// per-object interval override (0 = the global interval; per-Site
    /// overrides are the brief's named extension), `z` for slope/aspect
    /// tinting, `w` padding.
    ///
    /// A `vec4` of floats rather than a packed `u32` because every field in
    /// this block is f32 (invariant 2's boundary) and the comparisons the
    /// shader makes are threshold tests, where f32 flags cost nothing.
    ///
    /// Last field: everything before it keeps its offset, so the three WGSL
    /// declarations and `crate/tests/shaders.rs`'s assertions move in one
    /// mechanical edit (`render_origin`'s rule).
    pub flags: [f32; 4],
}

impl ObjectData {
    /// Narrow an object's placement for upload. The transform is a **model**
    /// coordinate and so is f64 upstream of here (invariant 2).
    ///
    /// Flags start all-zero — not terrain, no overrides — so every existing
    /// caller uploads exactly the object it always did; see
    /// [`ObjectData::with_terrain`].
    pub fn new(model: DMat4, color: [f32; 4]) -> Self {
        Self {
            model: model.as_mat4().to_cols_array_2d(),
            color,
            flags: [0.0; 4],
        }
    }

    /// Mark this object as terrain (`TOOL-410`), which is what turns the
    /// mesh shader's contour rings on for it when the global display is on.
    /// A builder for [`Globals::with_contour`]'s reason: the plain
    /// constructor keeps its signature and its meaning.
    pub fn with_terrain(mut self, terrain: bool) -> Self {
        self.flags[0] = if terrain { 1.0 } else { 0.0 };
        self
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

// ---------------------------------------------------------------------------
// The layout table (`TOOL-24`)
//
// See the module header for why it is here, why it is data rather than a
// descriptor, and what checks each of its three links.
// ---------------------------------------------------------------------------

/// Where a pipeline finds one bound resource.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct BindSlot {
    /// `@group(n)` in WGSL, and the **position** of the layout in the pipeline
    /// layout's list — the list is positional, so a group index is an array
    /// index on the Rust side rather than a field.
    pub group: u32,
    /// `@binding(n)` in WGSL, and the entry's binding number in the bind group
    /// layout and the bind group.
    pub binding: u32,
}

/// One uniform block, as both sides of the boundary must agree on it.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct UniformBlock {
    /// The WGSL struct declared at this slot. A **name**, because the far side
    /// of the comparison is shader text: `crate/tests/shaders.rs` reads the
    /// declared type of every bound global variable and looks it up here.
    pub wgsl_type: &'static str,
    /// The group and binding indices, written once for all three shaders.
    pub slot: BindSlot,
}

/// [`Globals`]: per-frame, shared by every draw call, no dynamic offset.
pub const GLOBALS_BLOCK: UniformBlock = UniformBlock {
    wgsl_type: "Globals",
    slot: BindSlot {
        group: 0,
        binding: 0,
    },
};

/// [`ObjectData`]: per-object, addressed by a dynamic offset into one buffer.
pub const OBJECT_BLOCK: UniformBlock = UniformBlock {
    wgsl_type: "ObjectData",
    slot: BindSlot {
        group: 1,
        binding: 0,
    },
};

/// Every bound uniform **buffer** the pipelines in this crate declare; the
/// non-buffer resources (textures, samplers) live in [`RESOURCE_BINDINGS`].
///
/// The gate reads this list in the direction that matters: **every** binding a
/// shader declares must appear here, with the same declared type. The converse
/// is deliberately not required — a shader need not use every group — so adding
/// a shader that binds only [`GLOBALS_BLOCK`] stays clean.
///
/// A dynamic offset is not a field of this table: WGSL cannot express one, so
/// it is not something the two sides could disagree about, and a field the gate
/// cannot check is a field that drifts.
pub const UNIFORM_BLOCKS: [UniformBlock; 2] = [GLOBALS_BLOCK, OBJECT_BLOCK];

/// The class of one bound non-buffer resource, as WGSL declares it
/// (`TOOL-411`). The gate matches a shader's global variable against this by
/// naga type *shape* rather than by name — texture and sampler types are
/// anonymous on the WGSL side, so a name field would compare nothing.
///
/// Three variants because the AO chain binds exactly these three shapes; a
/// later consumer adds what it needs (a comparison sampler for TOOL-412's
/// shadow receive is the named next tenant) — adding a variant is
/// backwards-compatible, so D12 does not ask for one early.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ResourceKind {
    /// `texture_depth_2d`, sampled (not multisampled).
    DepthTexture,
    /// `texture_2d<f32>`, sampled (not multisampled).
    ColorTexture,
    /// `sampler` (filtering, never comparison).
    FilteringSampler,
}

/// One bound non-buffer resource: what it is and where every pipeline that
/// binds it must put it. The slot is **globally unique across both tables** —
/// one flat `(group, binding)` namespace even though the AO pipelines use
/// different bind group layouts — so the gate can stay a single lookup and two
/// pipelines can never teach one slot two meanings.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ResourceBinding {
    pub kind: ResourceKind,
    pub slot: BindSlot,
}

/// The SSAO pass's scene depth input (`TOOL-411`): the 1x prepass depth.
/// Group 1 (beside [`OBJECT_BLOCK`]'s slot, never over it): the SSAO pipeline
/// layout is `[globals, ssao-inputs]`, so its inputs live at group 1 with
/// bindings starting at 1 — binding 0 there stays [`ObjectData`]'s in the one
/// flat namespace.
pub const AO_PREPASS_DEPTH_BINDING: ResourceBinding = ResourceBinding {
    kind: ResourceKind::DepthTexture,
    slot: BindSlot {
        group: 1,
        binding: 1,
    },
};

/// The SSAO pass's normal input (`TOOL-411`): the 1x prepass normal target.
pub const AO_PREPASS_NORMAL_BINDING: ResourceBinding = ResourceBinding {
    kind: ResourceKind::ColorTexture,
    slot: BindSlot {
        group: 1,
        binding: 2,
    },
};

/// The blur pass's input (`TOOL-411`): the raw AO the SSAO pass wrote. Group 0
/// with bindings from 1, for the SSAO inputs' reason — binding 0 at group 0
/// stays [`Globals`]'s slot in the flat namespace, though the blur pipeline
/// (layout `[blur-inputs]`) binds no globals at all.
pub const AO_RAW_BINDING: ResourceBinding = ResourceBinding {
    kind: ResourceKind::ColorTexture,
    slot: BindSlot {
        group: 0,
        binding: 1,
    },
};

/// The blur pass's bilinear sampler (`TOOL-411`): four taps placed between
/// texel centers read a 4x4 neighbourhood through the filter.
pub const AO_SAMPLER_BINDING: ResourceBinding = ResourceBinding {
    kind: ResourceKind::FilteringSampler,
    slot: BindSlot {
        group: 0,
        binding: 2,
    },
};

/// The blurred AO map the mesh shader composites (`TOOL-411`), multiplying
/// the hemispheric ambient term only. Group 2: the mesh/grid/overlay pipeline
/// layout grows to `[globals, object, ao-map]`, and grid/overlay simply do not
/// declare the third group — AO touches solids alone.
pub const AO_MAP_BINDING: ResourceBinding = ResourceBinding {
    kind: ResourceKind::ColorTexture,
    slot: BindSlot {
        group: 2,
        binding: 0,
    },
};

/// Every bound non-buffer resource, the [`UNIFORM_BLOCKS`] contract one shape
/// over (`TOOL-411`): every texture or sampler a shader declares must appear
/// here with the same kind at the same slot. `renderer.rs` builds its AO bind
/// group layouts from these constants; `crate-wasm/tests/shaders.rs` compares
/// every shader against them.
pub const RESOURCE_BINDINGS: [ResourceBinding; 5] = [
    AO_PREPASS_DEPTH_BINDING,
    AO_PREPASS_NORMAL_BINDING,
    AO_RAW_BINDING,
    AO_SAMPLER_BINDING,
    AO_MAP_BINDING,
];

/// How many bind groups the widest pipeline layout declares.
///
/// **Derived from [`UNIFORM_BLOCKS`] and [`RESOURCE_BINDINGS`], never written
/// down.** A literal here would be a third copy of the group indices, which is
/// the defect this whole table exists to remove. A second binding added to an
/// existing group does not raise it; a block in a new group does.
pub const BIND_GROUP_COUNT: usize = {
    let mut highest = 0u32;
    let mut i = 0;
    while i < UNIFORM_BLOCKS.len() {
        if UNIFORM_BLOCKS[i].slot.group > highest {
            highest = UNIFORM_BLOCKS[i].slot.group;
        }
        i += 1;
    }
    let mut j = 0;
    while j < RESOURCE_BINDINGS.len() {
        if RESOURCE_BINDINGS[j].slot.group > highest {
            highest = RESOURCE_BINDINGS[j].slot.group;
        }
        j += 1;
    }
    highest as usize + 1
};

/// The type of one vertex attribute, as the pipeline declares it.
///
/// **f32 only, and that is the invariant rather than an omission.** Invariant 2
/// puts the f64 -> f32 narrowing at this boundary and nothing crosses it as
/// anything else; `crate/tests/shaders.rs` already refuses a WGSL vertex input
/// that is not a 32-bit float, and `crate/tests/purity.rs` refuses a widened
/// export. There is nothing to reserve for a later integer format either:
/// adding a variant is backwards-compatible, so D12 does not ask for one to be
/// written before it is needed.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum VertexFormat {
    Float32x3,
    Float32x4,
}

impl VertexFormat {
    /// How many f32 components the format carries. This is the number the WGSL
    /// side is compared against: `vec3<f32>` has three.
    pub const fn components(self) -> usize {
        match self {
            Self::Float32x3 => 3,
            Self::Float32x4 => 4,
        }
    }

    /// Size in bytes.
    pub const fn size(self) -> u64 {
        self.components() as u64 * 4
    }
}

/// One vertex attribute: which `@location` it feeds, what it is, and where in
/// the vertex it starts.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct VertexAttribute {
    /// `@location(n)` in WGSL, and `shader_location` in the descriptor.
    pub location: u32,
    pub format: VertexFormat,
    /// Byte offset into the vertex. Taken from `offset_of!` at every
    /// declaration below rather than transcribed, so it cannot drift from the
    /// struct it describes.
    pub offset: u64,
}

/// One vertex buffer: its stride and the attributes read out of it.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct VertexLayout {
    /// Byte stride, always `size_of` of the Rust vertex struct.
    pub stride: u64,
    /// In `@location` order, which for these buffers is also declaration order.
    pub attributes: &'static [VertexAttribute],
}

/// The mesh vertex buffer: [`crate::geometry::Vertex`], read by `mesh.wgsl` and
/// `grid.wgsl`.
pub const MESH_VERTEX_LAYOUT: VertexLayout = VertexLayout {
    stride: size_of::<Vertex>() as u64,
    attributes: &[
        VertexAttribute {
            location: 0,
            format: VertexFormat::Float32x3,
            offset: offset_of!(Vertex, position) as u64,
        },
        VertexAttribute {
            location: 1,
            format: VertexFormat::Float32x3,
            offset: offset_of!(Vertex, normal) as u64,
        },
        VertexAttribute {
            location: 2,
            format: VertexFormat::Float32x3,
            offset: offset_of!(Vertex, color) as u64,
        },
    ],
};

/// The overlay vertex buffer: [`crate::geometry::LineVertex`], read by
/// `overlay.wgsl`.
///
/// A different table rather than a second entry in the one above because it is
/// a different buffer with a different stride — the overlay pipelines are the
/// only consumers, which is also why the descriptor built from it lives in
/// `renderer.rs` rather than beside the mesh one in `scene.rs`.
pub const OVERLAY_VERTEX_LAYOUT: VertexLayout = VertexLayout {
    stride: size_of::<LineVertex>() as u64,
    attributes: &[
        VertexAttribute {
            location: 0,
            format: VertexFormat::Float32x3,
            offset: offset_of!(LineVertex, position) as u64,
        },
        VertexAttribute {
            location: 1,
            format: VertexFormat::Float32x4,
            offset: offset_of!(LineVertex, color) as u64,
        },
    ],
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::{OrbitCamera, Projection};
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

    /// Where a declared [`VertexLayout`] disagrees with the bytes a vertex
    /// actually supplies. One message per finding; empty is clean.
    ///
    /// A pure function of the table so the fixtures below can provoke each
    /// direction with a synthetic layout rather than by breaking the real one —
    /// a check that has never once failed is how `TOOL-2` first shipped.
    ///
    /// **Exact packing is required, not merely non-overlap.** Both vertex
    /// structs are `#[repr(C)]` with nothing but f32 arrays in them, so neither
    /// can acquire padding while invariant 2 holds; a gap therefore means the
    /// table claims a component the struct does not supply, or a stride wider
    /// than the data. If a vertex struct ever genuinely needs padding, this rule
    /// is what forces that to be a recorded decision rather than an absorbed
    /// one.
    fn packing_findings(name: &str, layout: &VertexLayout) -> Vec<String> {
        let mut findings = Vec::new();
        if layout.attributes.is_empty() {
            findings.push(format!("{name} declares no attributes at all"));
            return findings;
        }

        let mut cursor = 0u64;
        for (index, attribute) in layout.attributes.iter().enumerate() {
            if attribute.location as usize != index {
                findings.push(format!(
                    "{name}: attribute {index} is at location {}, but locations must \
                     be 0..n in order -- the buffer supplies them consecutively",
                    attribute.location
                ));
            }
            if attribute.offset != cursor {
                findings.push(format!(
                    "{name}: location {} starts at byte {}, but the attributes \
                     before it end at byte {cursor}",
                    attribute.location, attribute.offset
                ));
            }
            cursor = attribute.offset + attribute.format.size();
        }

        if cursor != layout.stride {
            findings.push(format!(
                "{name}: the declared attributes span {cursor} bytes, but the \
                 stride is {} -- one of the formats disagrees with the struct",
                layout.stride
            ));
        }
        findings
    }

    #[test]
    fn the_declared_vertex_layouts_pack_their_rust_structs() {
        // The first of the table's three links: what the descriptors are built
        // from must describe the bytes the vertex buffer actually holds.
        // Offsets and strides come from `offset_of!` / `size_of`, so only the
        // formats are hand-written -- and this is what checks them.
        for (name, layout) in [
            ("MESH_VERTEX_LAYOUT", &MESH_VERTEX_LAYOUT),
            ("OVERLAY_VERTEX_LAYOUT", &OVERLAY_VERTEX_LAYOUT),
        ] {
            let findings = packing_findings(name, layout);
            assert!(findings.is_empty(), "{}", findings.join("\n"));
        }
    }

    #[test]
    fn a_format_that_disagrees_with_the_struct_is_a_finding() {
        // The failing fixture, in the direction the row was filed for: the
        // colour of a `Vertex` is three f32s, and a table declaring four reads
        // 4 bytes past the end of every vertex. Nothing about it is illegal --
        // it is a legal descriptor over a legal struct.
        const TOO_WIDE: VertexLayout = VertexLayout {
            stride: size_of::<Vertex>() as u64,
            attributes: &[
                VertexAttribute {
                    location: 0,
                    format: VertexFormat::Float32x3,
                    offset: 0,
                },
                VertexAttribute {
                    location: 1,
                    format: VertexFormat::Float32x4,
                    offset: 12,
                },
                VertexAttribute {
                    location: 2,
                    format: VertexFormat::Float32x3,
                    offset: 24,
                },
            ],
        };
        let findings = packing_findings("TOO_WIDE", &TOO_WIDE);
        assert!(
            findings.iter().any(|f| f.contains("starts at byte 24")),
            "a widened attribute did not displace the one after it: {findings:?}"
        );

        // A location out of order, which `vertex_attr_array!` assigns
        // consecutively and a shader therefore cannot see.
        const SWAPPED: VertexLayout = VertexLayout {
            stride: 24,
            attributes: &[
                VertexAttribute {
                    location: 1,
                    format: VertexFormat::Float32x3,
                    offset: 0,
                },
                VertexAttribute {
                    location: 0,
                    format: VertexFormat::Float32x3,
                    offset: 12,
                },
            ],
        };
        assert!(packing_findings("SWAPPED", &SWAPPED)
            .iter()
            .any(|f| f.contains("locations must be 0..n")));
    }

    #[test]
    fn no_two_uniform_blocks_share_a_slot() {
        // The gate resolves a shader's `@group`/`@binding` by looking it up in
        // `UNIFORM_BLOCKS`, so two blocks at one slot would make the first
        // silently shadow the second and the second unverifiable. Since
        // `TOOL-411` the same holds across BOTH tables: the resource bindings
        // share the one flat `(group, binding)` namespace with the uniform
        // blocks, and a texture landing on `ObjectData`'s slot would teach one
        // slot two meanings the per-kind lookups cannot see.
        let mut slots: Vec<(BindSlot, String)> = UNIFORM_BLOCKS
            .iter()
            .map(|block| (block.slot, block.wgsl_type.to_string()))
            .collect();
        slots.extend(
            RESOURCE_BINDINGS
                .iter()
                .map(|resource| (resource.slot, format!("{:?}", resource.kind))),
        );
        for (i, (a_slot, a_name)) in slots.iter().enumerate() {
            for (b_slot, b_name) in &slots[i + 1..] {
                assert_ne!(
                    a_slot, b_slot,
                    "`{a_name}` and `{b_name}` are both declared at {a_slot:?}"
                );
            }
        }
        // Derived, so this is the check that it derives the value the widest
        // pipeline layout must have rather than merely some value: the AO map
        // at group 2 is what takes it past the two uniform groups (TOOL-411).
        assert_eq!(BIND_GROUP_COUNT, 3);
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
        // 2 4x4 matrices + 6 vec4 = 128 + 96 = 224 bytes.
        assert_eq!(std::mem::size_of::<Globals>(), 224);
        // 4x4 matrix + 2 vec4 = 64 + 32 = 96 bytes.
        assert_eq!(std::mem::size_of::<ObjectData>(), 96);
    }

    #[test]
    fn the_contour_display_defaults_off_and_uploads_what_it_is_given() {
        // `Globals::new` must leave the rings off: its callers include tests
        // and paths that predate TOOL-410, and "no opinion" has to mean "no
        // rings" or every non-terrain frame changes.
        let base = Globals::new(
            DMat4::IDENTITY,
            RenderOrigin::ZERO,
            DVec3::ZERO,
            DVec3::Z,
            [0.0; 4],
            None,
        );
        assert_eq!(base.contour, [0.0; 4], "the constructor's state is OFF");

        // The builder uploads interval and index period as given: metres in
        // x (0 = off is the same field, clip_plane's one-value pattern),
        // count in y.
        let on = base.with_contour(2.5, 5.0);
        assert_eq!(on.contour, [2.5, 5.0, 0.0, 0.0]);

        // Degenerate input collapses to the off state rather than uploading
        // a value the fragment stage divides by: a NaN interval would smear
        // every terrain fragment with no error anywhere.
        for bad in [f32::NAN, f32::INFINITY, -1.0, 0.0] {
            let off = base.with_contour(bad, 5.0);
            assert_eq!(off.contour[0], 0.0, "interval {bad} must read as off");
            assert!(off.contour.iter().all(|v| v.is_finite()));
        }
        // A degenerate index period clamps to 1 (every ring an index ring)
        // rather than reaching the shader's modulus as 0 or NaN.
        let clamped = base.with_contour(1.0, f32::NAN);
        assert_eq!(clamped.contour[1], 1.0);
    }

    #[test]
    fn the_terrain_flag_is_data_and_defaults_to_not_terrain() {
        // Non-terrain solids must upload byte-identically to before the
        // field existed (the brief's gate): all-zero flags is that claim.
        let plain = ObjectData::new(DMat4::IDENTITY, [1.0; 4]);
        assert_eq!(plain.flags, [0.0; 4]);

        // The builder writes lane x alone; y/z/w stay reserved-zero so the
        // named extensions (per-object interval, slope tint) start from a
        // known value.
        let terrain = ObjectData::new(DMat4::IDENTITY, [1.0; 4]).with_terrain(true);
        assert_eq!(terrain.flags, [1.0, 0.0, 0.0, 0.0]);
        let off_again = terrain.with_terrain(false);
        assert_eq!(off_again.flags, [0.0; 4], "the flag is not sticky");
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
            None,
        );
        assert!(globals.view_proj.iter().flatten().all(|v| v.is_finite()));
        assert!(globals.camera_pos.iter().all(|v| v.is_finite()));
        assert!(globals.light_dir.iter().all(|v| v.is_finite()));
        assert!(globals.render_origin.iter().all(|v| v.is_finite()));
        assert!(globals
            .inv_view_proj
            .iter()
            .flatten()
            .all(|v| v.is_finite()));
    }

    #[test]
    fn the_uploaded_inverse_reconstructs_a_projected_point_under_both_projections() {
        // The SSAO pass's whole reconstruction (`TOOL-411`): a render-space
        // point projected by the uploaded `view_proj` must come back from its
        // NDC through the uploaded `inv_view_proj` — run with the f32 values
        // the shader actually gets, as the fragment stage would. Both
        // projection modes, because the inverse of the whole product is the
        // one construction that needs no per-mode branch, and only running
        // both proves that.
        let origin = site_origin();
        for projection in [Projection::Perspective, Projection::Orthographic] {
            let camera = OrbitCamera {
                target: SITE,
                projection,
                ..Default::default()
            };
            let globals = Globals::new(
                camera.view_projection(1.6),
                origin,
                camera.eye(),
                DVec3::Z,
                [0.0; 4],
                None,
            );
            let forward = Mat4::from_cols_array_2d(&globals.view_proj);
            let inverse = Mat4::from_cols_array_2d(&globals.inv_view_proj);

            // A point on the model, in render space — near the NDC centre,
            // where a frame's geometry actually is.
            let render = origin.to_render(SITE + DVec3::new(2.0, 1.0, 1.5)).as_vec3();
            let clip = forward * render.extend(1.0);
            assert!(
                clip.w > 0.0,
                "{projection:?}: the fixture point projects behind the eye"
            );
            let ndc = clip.truncate() / clip.w;
            // As `ssao.wgsl` does it: inverse times (ndc, 1), then the
            // perspective divide.
            let back = inverse * ndc.extend(1.0);
            assert!(
                back.w.abs() > 1.0e-12,
                "{projection:?}: reconstruction divided by ~zero"
            );
            let reconstructed = back.truncate() / back.w;
            // 5 cm, not tighter: the render-space point sits up to ~512 m from
            // the origin (the 1024 m snap's half-cell), and the f32
            // project-then-invert roundtrip loses ~1e-5 relative — ~1 cm
            // measured at this fixture. The shader is not hurt by the absolute
            // term: its occlusion test consumes *differences* of neighbouring
            // reconstructions, where the smoothly-varying rounding cancels,
            // and its self-occlusion guard is a world-space normal offset
            // applied before projection, not an absolute threshold.
            assert!(
                (reconstructed - render).abs().max_element() < 5.0e-2,
                "{projection:?}: reconstructed {reconstructed:?}, expected {render:?}"
            );
        }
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
            None,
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
            None,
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
        let globals = Globals::new(view_proj, origin, camera.eye(), DVec3::Z, [0.0; 4], None);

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
    fn the_uploaded_origin_recovers_the_model_point_exactly() {
        // `mesh.wgsl` now reads `.z` of this field to recover model elevation
        // for the terrain contour rings (`TOOL-410`), so this stopped being a
        // dormant-field fact (`TOOL-117`) and became the ring spacing's own
        // correctness: the uploaded value is exactly `RenderOrigin::offset`,
        // and `render + origin` recovers the model point. A negated field is
        // the classic form of that bug, and only this test would catch the
        // sign being flipped.
        let origin = site_origin();
        let globals = Globals::new(
            DMat4::IDENTITY,
            origin,
            DVec3::ZERO,
            DVec3::Z,
            [0.0; 4],
            None,
        );
        let uploaded = Vec3::from_slice(&globals.render_origin[..3]);

        // Exactly, not approximately: `for_bounds` snaps to 1024 m and an
        // integer multiple of 1024 is exact in f32 well past the model bound.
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
            None,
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
    fn no_section_uploads_the_keep_everything_plane() {
        // The `None` arm is a value, not a mode: the shader tests every
        // fragment against the same field, so the empty case must be a plane
        // nothing fails. `-MAX` rather than `-INF` keeps the subtraction
        // finite, and the exact constant is shared so this asserts a fact
        // about `Globals::new` rather than a copy of it.
        let globals = Globals::new(
            DMat4::IDENTITY,
            RenderOrigin::ZERO,
            DVec3::ZERO,
            DVec3::Z,
            [0.0; 4],
            None,
        );
        assert_eq!(globals.clip_plane, NO_CLIP_PLANE);
        // The invariant the shader relies on, stated as the shader states it:
        // `dot(p, n) - w > 0` for any finite render-space point, including the
        // origin itself.
        let origin_side = -f64::from(globals.clip_plane[3]);
        assert!(
            origin_side > 1.0e30,
            "the origin must be kept: {origin_side}"
        );
        assert!(globals.clip_plane[..3].iter().all(|v| *v == 0.0));
    }

    #[test]
    fn a_section_plane_survives_the_fold_into_render_space() {
        // The cut the view draws and the cut the DXF exports are one model-space
        // plane; this is the assertion that the narrowing moves it without
        // changing it. Cut a horizontal section at `SITE.z + 2`, keeping
        // everything below (+normal points down).
        let origin = site_origin();
        let cut = SITE + DVec3::new(1.0, 1.0, 2.0);
        let globals = Globals::new(
            DMat4::IDENTITY,
            origin,
            DVec3::ZERO,
            DVec3::Z,
            [0.0; 4],
            Some((cut, -DVec3::Z)),
        );
        let n = DVec3::new(
            f64::from(globals.clip_plane[0]),
            f64::from(globals.clip_plane[1]),
            f64::from(globals.clip_plane[2]),
        );
        assert!((n - -DVec3::Z).length() < 1.0e-6, "the normal moved: {n}");
        let d = f64::from(globals.clip_plane[3]);
        // Signed distance of the cut plane's own point from the render origin,
        // along the kept-side normal: the plane equation the shader tests.
        let truth = (-DVec3::Z).dot(origin.to_render(cut));
        assert!(
            (d - truth).abs() < 1.0e-2,
            "the plane constant is {d}, expected {truth}"
        );
        // A point just above the cut (in model space) must fail the shader's
        // test; one just below must pass. Both checks run the *uploaded* f32
        // values, as the fragment stage would.
        for (model_point, kept) in [
            (cut + DVec3::new(0.0, 0.0, 0.01), false),
            (cut - DVec3::new(0.0, 0.0, 0.01), true),
        ] {
            let p = origin.to_render(model_point);
            let side = n.dot(p) - d;
            assert_eq!(
                side > 0.0,
                kept,
                "{model_point:?} is on the wrong side of the uploaded plane"
            );
        }
    }

    #[test]
    fn a_degenerate_section_normal_keeps_everything() {
        // A section plane whose normal cannot normalise has no kept side; the
        // only honest upload is the keep-everything plane, for
        // `a_degenerate_light_direction_does_not_become_nan`'s reason.
        let globals = Globals::new(
            DMat4::IDENTITY,
            RenderOrigin::ZERO,
            DVec3::ZERO,
            DVec3::Z,
            [0.0; 4],
            Some((DVec3::ZERO, DVec3::ZERO)),
        );
        assert_eq!(globals.clip_plane, NO_CLIP_PLANE);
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
