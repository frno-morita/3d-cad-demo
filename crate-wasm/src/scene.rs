//! GPU-resident meshes, and the `wgpu` half of the scene graph. Owned by `0.7`,
//! `2.1`, `2.1b`.
//!
//! **The object id space and the draw walk are not here.** They are pure — no
//! `wgpu`, no device — and they moved to [`aurora::geometry::objects`] so their
//! tests could run (`2.1b`). `lib.rs` gates this module to `wasm32`, and
//! `cargo check` does not compile `#[cfg(test)]` at all, so anything tested from
//! here is tested nowhere. Keep that split: if a thing does not name `wgpu`, it
//! does not belong in this file.
//!
//! What is left is what genuinely needs a device — [`GpuMesh`] and its upload,
//! [`vertex_layout`], and [`Scene::add_mesh`] — plus the re-exports below, which
//! are why `renderer.rs` and the `wasm_api/` modules did not have to change
//! when the rest moved.
//!
//! `2.2` adds to that list on the same terms. The CPU geometry picking runs
//! against is retained *here*, beside the vertex buffer it is a copy of, because
//! that is where the `&MeshData` exists and where a re-upload replaces both at
//! once. Every line of the intersection is in [`aurora::pick`], which is pure and
//! host-tested; [`Scene::raycast`] is three lines of adapter.

use std::cell::RefCell;

use glam::Vec3;
use wgpu::util::DeviceExt;

use aurora::camera::Ray;
use aurora::geometry::objects::{DrawableMesh, ObjectStore};
use aurora::geometry::MeshData;
use aurora::kernel::tol::Tolerance;
use aurora::pick::{ObjectHit, PickMesh};
use aurora::uniforms::{self, MESH_VERTEX_LAYOUT};

/// The names `renderer.rs` and the `wasm_api/` modules import from here, kept
/// working across `2.1b`'s move so neither had to be edited.
///
/// `Object` and `ObjectDesc` are deliberately absent: `mod scene` is
/// **private** (`lib.rs`), so an unused re-export is a warning rather than an
/// API, and nothing outside the pure module names either type — `draw_order`'s
/// consumers destructure `Object`, and since `TOOL-56` the one caller that
/// built an `ObjectDesc` is `geometry::draw::sync_objects`, which is on the
/// pure side and names it directly. Reach for
/// `aurora::geometry::objects::{Object, ObjectDesc}` if that ever changes.
pub use aurora::geometry::objects::{MeshId, ObjectId, RenderPlacement};

/// The scene graph: [`ObjectStore`] holding meshes that live on the GPU.
///
/// A type alias, not a newtype, so every method the store defines is reachable
/// without a wrapper delegating to it — `2.1b` moved the bookkeeping without
/// touching a single call site in `renderer.rs` or under `wasm_api/`.
pub type Scene = ObjectStore<GpuMesh>;

/// Translate one pure [`uniforms::VertexLayout`] into the `wgpu` array a
/// [`wgpu::VertexBufferLayout`] borrows (`TOOL-24`).
///
/// **The direction matters.** The table in `uniforms.rs` is the declaration
/// `crate/tests/shaders.rs` compares every shader against, and a table nothing
/// binds would let that gate report green over a pipeline built from something
/// else — `TOOL-18`'s defect, one level up. So the descriptors are derived from
/// it here rather than written beside it.
///
/// `const` because a `VertexBufferLayout<'static>` borrows its attributes: each
/// call site declares a `const` array of the table's own length and hands over a
/// reference. `N` is asserted against the table rather than trusted, since a
/// call site that wrote the wrong length would otherwise silently drop or invent
/// an attribute.
///
/// It lives in this file because it names `wgpu`, which is the only rule about
/// where anything in this module belongs (D40, module header).
pub const fn vertex_attributes<const N: usize>(
    table: &uniforms::VertexLayout,
) -> [wgpu::VertexAttribute; N] {
    assert!(
        N == table.attributes.len(),
        "the const array length must be the table's attribute count"
    );
    let mut attributes = [wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x3,
        offset: 0,
        shader_location: 0,
    }; N];
    let mut i = 0;
    while i < N {
        let attribute = &table.attributes[i];
        attributes[i] = wgpu::VertexAttribute {
            // Exhaustive by hand: adding a format to the pure enum must be a
            // build failure here, not a fallback to a plausible one.
            format: match attribute.format {
                uniforms::VertexFormat::Float32x3 => wgpu::VertexFormat::Float32x3,
                uniforms::VertexFormat::Float32x4 => wgpu::VertexFormat::Float32x4,
            },
            offset: attribute.offset,
            shader_location: attribute.location,
        };
        i += 1;
    }
    attributes
}

/// Vertex buffer layout for [`uniforms::MESH_VERTEX_LAYOUT`] — `geometry::Vertex`,
/// read by `mesh.wgsl` and `grid.wgsl`.
pub fn vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRS: [wgpu::VertexAttribute; MESH_VERTEX_LAYOUT.attributes.len()] =
        vertex_attributes(&MESH_VERTEX_LAYOUT);
    wgpu::VertexBufferLayout {
        array_stride: MESH_VERTEX_LAYOUT.stride,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &ATTRS,
    }
}

/// A mesh resident on the GPU, and the CPU copy picking needs.
pub struct GpuMesh {
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    pub index_count: u32,
    /// Local-space bounds, used for framing the camera.
    pub bounds: (Vec3, Vec3),
    /// The same triangles, kept on the CPU so that picking has something to
    /// intersect (`2.2`).
    ///
    /// **Retained rather than read back.** Both buffers above are created
    /// `VERTEX` / `INDEX` only, so a readback needs `COPY_SRC`, a staging buffer
    /// and an async map — per pick, across the JS boundary, against invariant 6.
    ///
    /// **Retained rather than re-tessellated.** `TessCache` could rebuild it
    /// from the solid, but then a click would pay for tessellation and, worse,
    /// picking and drawing would be two derivations of one solid that can
    /// disagree. Built here, they are one: [`PickMesh::from_mesh`] reads the
    /// same `&MeshData` in the same statement as the upload, and `clear_meshes`
    /// plus re-upload replaces both together when the render origin moves. It
    /// costs ~24 bytes per vertex and 12 per triangle.
    pub pick: PickMesh,
}

impl GpuMesh {
    pub fn upload(device: &wgpu::Device, label: &str, mesh: &MeshData) -> Self {
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("{label}-vertices")),
            contents: bytemuck::cast_slice(&mesh.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("{label}-indices")),
            contents: bytemuck::cast_slice(&mesh.indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        Self {
            vertex_buffer,
            index_buffer,
            index_count: mesh.indices.len() as u32,
            bounds: mesh.bounds().unwrap_or((Vec3::ZERO, Vec3::ZERO)),
            pick: PickMesh::from_mesh(mesh),
        }
    }
}

/// The two questions [`ObjectStore`] asks of a mesh, answered from the uploaded
/// buffers. Everything else about drawing an object is decided in the pure
/// module, which is what makes it testable.
impl DrawableMesh for GpuMesh {
    fn index_count(&self) -> u32 {
        self.index_count
    }

    fn bounds(&self) -> (Vec3, Vec3) {
        self.bounds
    }
}

/// The two operations on the store that need a `wgpu::Device` or a `GpuMesh`'s
/// CPU copy — everything else about a scene is decided in the pure module.
///
/// **A trait rather than an inherent impl, since `SETUP-3`.** [`ObjectStore`]
/// belongs to `aurora-kernel` now, and Rust does not allow an inherent impl on a
/// type from another package (E0116) — not even through the alias, which defines
/// no new type. The extension trait says exactly what the inherent impl said and
/// costs its callers one `use`: the alternative, a newtype wrapping the store,
/// would have to delegate every method `2.1b` moved out of this file by hand,
/// which is the wrapper that move existed to delete.
///
/// Implemented for `Scene` alone, not for `ObjectStore<M: DrawableMesh>`: both
/// bodies name `GpuMesh`.
pub trait SceneExt {
    /// Upload a mesh and return its handle.
    ///
    /// The bookkeeping half is `ObjectStore::insert_mesh`.
    fn add_mesh(&mut self, device: &wgpu::Device, label: &str, mesh: &MeshData) -> MeshId;

    /// Nearest object along `ray`, or `None` if it hits nothing. See the impl
    /// below for what space `ray` is in — it is not the camera's.
    fn raycast(&self, ray: &Ray, tol: &Tolerance) -> Option<ObjectHit>;
}

impl SceneExt for Scene {
    fn add_mesh(&mut self, device: &wgpu::Device, label: &str, mesh: &MeshData) -> MeshId {
        self.insert_mesh(GpuMesh::upload(device, label, mesh))
    }

    /// Nearest object along `ray`, or `None` if it hits nothing.
    ///
    /// `ray` is in **render** space — the space every [`RenderPlacement`] is
    /// expressed in, and the space this store's meshes were uploaded in — and
    /// the returned `t` is in render-space metres, which are model metres: the
    /// two spaces differ by a translation.
    ///
    /// **A camera ray is not already in it, and this line used to say it was**
    /// (corrected by `4.1`, the method's first caller). `OrbitCamera` is a
    /// *model*-space camera: `renderer.rs` hands `Globals::new` a model-space
    /// view-projection and the origin, and `uniforms.rs` folds
    /// `translate(+offset)` in there — so `OrbitCamera::ray_from_ndc` inverts a
    /// model-space matrix and yields a model-space ray. A caller passes it
    /// through
    /// [`RenderOrigin::to_render`](aurora::kernel::tess::RenderOrigin::to_render)
    /// first, exactly as the overlay producers do with their points. Skipping
    /// that picks nothing at all once a document sits far enough from the world
    /// origin for `RenderOrigin::for_bounds` to move it, and picks perfectly
    /// until then — which is why the claim survived from `2.2` until something
    /// called it.
    ///
    /// The walk is [`ObjectStore::draw_order`], so *pickable* and *drawn* are the
    /// same set by construction rather than by two filters agreeing. Since `2.3`
    /// that includes visibility: a hidden object is not returned here, because
    /// the walk skips it — picking geometry the user cannot see is the classic
    /// form of the divergence this composition prevents. All of the work is
    /// [`aurora::pick::raycast`]'s; the only thing this method knows that the pure
    /// module cannot is where a `GpuMesh` keeps its CPU copy.
    ///
    /// The whole of `2.2`'s definition-of-done is asserted against this shape in
    /// `pick.rs`'s tests, over a stub mesh and a real `ObjectStore`, because
    /// nothing in this file is compiled by `cargo test` (D40).
    ///
    /// `TOOL-124` swapped the walk to [`aurora::pick::raycast_cached`], which
    /// culls per triangle through the [`PickBoundsCache`] each mesh owns. The
    /// answers are bit-identical to `raycast`'s by construction — the cull's
    /// boxes are built from the same three points the narrow phase tests — so
    /// the only observable difference is `triangle_tests_taken`.
    fn raycast(&self, ray: &Ray, tol: &Tolerance) -> Option<ObjectHit> {
        aurora::pick::raycast_cached(
            ray,
            self.draw_order().map(|(id, object, mesh)| {
                (
                    id,
                    object.placement,
                    &mesh.pick,
                    self.pick_bounds(object.mesh).map(RefCell::borrow_mut),
                )
            }),
            tol,
        )
    }
}
