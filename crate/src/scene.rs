//! Scene graph: uploaded meshes plus the objects that instance them.
//!
//! Kept deliberately flat (a `Vec` of objects, each referencing a mesh by id)
//! which is enough for architectural massing and keeps draw submission simple.

use glam::{DMat4, DVec3, Vec3};
use wgpu::util::DeviceExt;

use crate::geometry::{MeshData, Vertex};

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

/// A placed instance of a mesh.
///
/// The transform is **f64**: where an object sits is a model coordinate, and
/// invariant 2 keeps those out of f32. It narrows once, at `ObjectData::new`.
/// The mesh it instances stays f32 — that is vertex data already resident on the
/// GPU, not something the kernel will ever compare against.
pub struct Object {
    pub mesh_id: usize,
    pub transform: DMat4,
    pub color: [f32; 4],
}

#[derive(Default)]
pub struct Scene {
    pub meshes: Vec<GpuMesh>,
    pub objects: Vec<Object>,
}

impl Scene {
    pub fn new() -> Self {
        Self::default()
    }

    /// Upload a mesh and return its id.
    pub fn add_mesh(&mut self, device: &wgpu::Device, label: &str, mesh: &MeshData) -> usize {
        self.meshes.push(GpuMesh::upload(device, label, mesh));
        self.meshes.len() - 1
    }

    /// Place a mesh in the world, returning the object index.
    pub fn add_object(&mut self, mesh_id: usize, transform: DMat4, color: [f32; 4]) -> usize {
        self.objects.push(Object {
            mesh_id,
            transform,
            color,
        });
        self.objects.len() - 1
    }

    pub fn clear_objects(&mut self) {
        self.objects.clear();
    }

    /// World-space bounds across every object, or `None` when the scene is empty.
    ///
    /// Returned in f64 because the only consumer is `OrbitCamera::fit_bounds`.
    /// The mesh-local bounds are widened rather than the placement narrowed: a
    /// mesh spans metres, while its placement can sit at the 1e4 m model bound
    /// where f32 rounds to the nearest millimetre.
    pub fn bounds(&self) -> Option<(DVec3, DVec3)> {
        let mut min = DVec3::splat(f64::INFINITY);
        let mut max = DVec3::splat(f64::NEG_INFINITY);
        let mut any = false;

        for object in &self.objects {
            let (lo, hi) = self.meshes.get(object.mesh_id)?.bounds;
            // Transform all 8 corners: the transform may include rotation.
            for i in 0..8 {
                let corner = Vec3::new(
                    if i & 1 == 0 { lo.x } else { hi.x },
                    if i & 2 == 0 { lo.y } else { hi.y },
                    if i & 4 == 0 { lo.z } else { hi.z },
                );
                let world = object.transform.transform_point3(corner.as_dvec3());
                min = min.min(world);
                max = max.max(world);
                any = true;
            }
        }

        if any {
            Some((min, max))
        } else {
            None
        }
    }
}
