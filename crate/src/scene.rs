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

use glam::Vec3;
use wgpu::util::DeviceExt;

use crate::geometry::objects::{DrawableMesh, ObjectStore};
use crate::geometry::{MeshData, Vertex};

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

/// A mesh resident on the GPU.
pub struct GpuMesh {
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    pub index_count: u32,
    /// Local-space bounds, used for framing the camera.
    pub bounds: (Vec3, Vec3),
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
}
