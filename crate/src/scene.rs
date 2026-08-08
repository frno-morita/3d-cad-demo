//! GPU-resident meshes, and the `wgpu` half of the scene graph. Owned by `0.7`,
//! `2.1`, `2.1b`.
//!
//! **The object id space and the draw walk are not here.** They are pure — no
//! `wgpu`, no device — and they moved to [`crate::geometry::objects`] so their
//! tests could run (`2.1b`). `lib.rs` gates this module to `wasm32`, and
//! `cargo check` does not compile `#[cfg(test)]` at all, so anything tested from
//! here is tested nowhere. Keep that split: if a thing does not name `wgpu`, it
//! does not belong in this file.
//!
//! What is left is what genuinely needs a device — [`GpuMesh`] and its upload,
//! [`vertex_layout`], and [`Scene::add_mesh`] — plus the re-exports below, which
//! are why `renderer.rs` and `wasm_api.rs` did not have to change when the rest
//! moved.
//!
//! `2.2` adds to that list on the same terms. The CPU geometry picking runs
//! against is retained *here*, beside the vertex buffer it is a copy of, because
//! that is where the `&MeshData` exists and where a re-upload replaces both at
//! once. Every line of the intersection is in [`crate::pick`], which is pure and
//! host-tested; [`Scene::raycast`] is three lines of adapter.

use glam::Vec3;
use wgpu::util::DeviceExt;

use crate::camera::Ray;
use crate::geometry::objects::{DrawableMesh, ObjectStore};
use crate::geometry::{MeshData, Vertex};
use crate::kernel::tol::Tolerance;
use crate::pick::{ObjectHit, PickMesh};

/// The names `renderer.rs` and `wasm_api.rs` import from here, kept working
/// across `2.1b`'s move so neither had to be edited.
///
/// `Object` is deliberately absent: `mod scene` is **private** (`lib.rs`), so an
/// unused re-export is a warning rather than an API, and nothing outside the
/// pure module names the type — `draw_order`'s consumers destructure it. Reach
/// for `crate::geometry::objects::Object` if that ever changes.
pub use crate::geometry::objects::{MeshId, ObjectDesc, ObjectId, RenderPlacement};

/// The scene graph: [`ObjectStore`] holding meshes that live on the GPU.
///
/// A type alias, not a newtype, so every method the store defines is reachable
/// without a wrapper delegating to it — `2.1b` moved the bookkeeping without
/// touching a single call site in `renderer.rs` or `wasm_api.rs`.
pub type Scene = ObjectStore<GpuMesh>;

/// Vertex buffer layout matching `geometry::Vertex` and the WGSL inputs.
pub fn vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    const ATTRS: [wgpu::VertexAttribute; 3] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3];
    wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Vertex>() as wgpu::BufferAddress,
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

impl Scene {
    /// Upload a mesh and return its handle.
    ///
    /// The only method on the store that needs a `wgpu::Device`, which is why it
    /// is an inherent impl on the concrete instantiation rather than part of
    /// [`ObjectStore`]. The bookkeeping half is `ObjectStore::insert_mesh`.
    pub fn add_mesh(&mut self, device: &wgpu::Device, label: &str, mesh: &MeshData) -> MeshId {
        self.insert_mesh(GpuMesh::upload(device, label, mesh))
    }

    /// Nearest object along `ray`, or `None` if it hits nothing.
    ///
    /// `ray` is in **render** space — the space `OrbitCamera::ray_from_ndc`
    /// produces and every [`RenderPlacement`] is expressed in — and the returned
    /// `t` is in render-space metres, which are model metres: the two spaces
    /// differ by a translation.
    ///
    /// The walk is [`ObjectStore::draw_order`], so *pickable* and *drawable* are
    /// the same set by construction rather than by two filters agreeing. All of
    /// the work is [`crate::pick::raycast`]'s; the only thing this method knows
    /// that the pure module cannot is where a `GpuMesh` keeps its CPU copy.
    ///
    /// The whole of `2.2`'s definition-of-done is asserted against this shape in
    /// `pick.rs`'s tests, over a stub mesh and a real `ObjectStore`, because
    /// nothing in this file is compiled by `cargo test` (D40).
    pub fn raycast(&self, ray: &Ray, tol: &Tolerance) -> Option<ObjectHit> {
        crate::pick::raycast(
            ray,
            self.draw_order()
                .map(|(id, object, mesh)| (id, object.placement, &mesh.pick)),
            tol,
        )
    }
}
