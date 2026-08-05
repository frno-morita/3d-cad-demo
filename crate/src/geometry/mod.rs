//! Platform-independent geometry. Deliberately free of `wgpu`/`wasm-bindgen`
//! dependencies so it compiles and unit-tests on the host via `cargo test`.
//!
//! Coordinate system: **Z-up**, right-handed, following architecture/CAD
//! convention (Revit/AutoCAD/Rhino). Footprints are drawn in the XY plane and
//! extruded along +Z. One unit equals **one metre**.

pub mod extrude;
pub mod primitives;
pub mod triangulate;

use bytemuck::{Pod, Zeroable};
use glam::Vec3;

/// A single vertex. `normal` is required for lighting; faces are flat-shaded,
/// so vertices are not shared between faces with differing normals.
///
/// 3 + 3 + 3 `f32` = 36 bytes with no padding, so `Pod` is sound.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub color: [f32; 3],
}

impl Vertex {
    pub fn new(position: Vec3, normal: Vec3, color: [f32; 3]) -> Self {
        Self {
            position: position.to_array(),
            normal: normal.to_array(),
            color,
        }
    }
}

/// An indexed triangle mesh in local space.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshData {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl MeshData {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// Append a vertex, returning its index.
    pub fn push_vertex(&mut self, v: Vertex) -> u32 {
        let i = self.vertices.len() as u32;
        self.vertices.push(v);
        i
    }

    /// Append a triangle by existing vertex indices.
    pub fn push_indices(&mut self, a: u32, b: u32, c: u32) {
        self.indices.extend_from_slice(&[a, b, c]);
    }

    /// Append a flat-shaded quad `(a, b, c, d)` wound counter-clockwise when
    /// viewed from the side the normal points toward. Emits 4 vertices and 2
    /// triangles.
    pub fn push_quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, normal: Vec3, color: [f32; 3]) {
        let base = self.vertices.len() as u32;
        for p in [a, b, c, d] {
            self.vertices.push(Vertex::new(p, normal, color));
        }
        self.push_indices(base, base + 1, base + 2);
        self.push_indices(base, base + 2, base + 3);
    }

    /// Merge `other` into `self`, offsetting its indices.
    pub fn merge(&mut self, other: &MeshData) {
        let offset = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&other.vertices);
        self.indices
            .extend(other.indices.iter().map(|i| i + offset));
    }

    /// Axis-aligned bounding box as `(min, max)`, or `None` when empty.
    pub fn bounds(&self) -> Option<(Vec3, Vec3)> {
        let first = self.vertices.first()?;
        let mut min = Vec3::from_array(first.position);
        let mut max = min;
        for v in &self.vertices[1..] {
            let p = Vec3::from_array(v.position);
            min = min.min(p);
            max = max.max(p);
        }
        Some((min, max))
    }

    /// Signed volume via the divergence theorem. Positive for a closed mesh
    /// whose triangles are wound counter-clockwise when seen from outside, so
    /// this doubles as an orientation check in tests.
    pub fn signed_volume(&self) -> f32 {
        let mut total = 0.0;
        for tri in self.indices.chunks_exact(3) {
            let a = Vec3::from_array(self.vertices[tri[0] as usize].position);
            let b = Vec3::from_array(self.vertices[tri[1] as usize].position);
            let c = Vec3::from_array(self.vertices[tri[2] as usize].position);
            total += a.dot(b.cross(c));
        }
        total / 6.0
    }
}
