//! **Render** primitives. Z-up, metres.
//!
//! *Model* geometry is not built here. D9 retired `box_solid`, `prism` and
//! `plane` with the f32 `geometry::extrude` module they were built on (`0.8a`,
//! 2026-08-07): a model solid is a B-rep from `kernel::ops::extrude`, meshed by
//! `kernel::tess`, and f32 appears only at that narrowing point (invariant 2).
//! What is left is the one primitive that was never model geometry — a quad the
//! grid shader paints, which no `Solid` describes and no document owns.
//!
//! D9 also names the replacement for the two that were: a `kernel/` box builder
//! and an exact `Arc`-based cylinder in place of `prism`'s faceted N-gon. That
//! is deliberately *not* done here — `extrude` reserves curved profile edges
//! rather than chording them, so the cylinder needs a surface variant that does
//! not exist yet, and `wasm_api/objects.rs` already builds its N-gon from a
//! polygon profile in the meantime.

use glam::Vec3;

use super::{MeshData, Vertex};

/// The ground quad the procedural grid shader is painted onto. Large enough to
/// read as infinite once distance fade is applied.
pub fn ground_quad(half_extent: f32) -> MeshData {
    let mut mesh = MeshData::new();
    mesh.push_vertex(Vertex::new(
        Vec3::new(-half_extent, -half_extent, 0.0),
        Vec3::Z,
        [1.0; 3],
    ));
    mesh.push_vertex(Vertex::new(
        Vec3::new(half_extent, -half_extent, 0.0),
        Vec3::Z,
        [1.0; 3],
    ));
    mesh.push_vertex(Vertex::new(
        Vec3::new(half_extent, half_extent, 0.0),
        Vec3::Z,
        [1.0; 3],
    ));
    mesh.push_vertex(Vertex::new(
        Vec3::new(-half_extent, half_extent, 0.0),
        Vec3::Z,
        [1.0; 3],
    ));
    mesh.push_indices(0, 1, 2);
    mesh.push_indices(0, 2, 3);
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ground_quad_spans_extent() {
        let mesh = ground_quad(100.0);
        let (min, max) = mesh.bounds().unwrap();
        assert!((min.x + 100.0).abs() < 1e-6);
        assert!((max.y - 100.0).abs() < 1e-6);
        assert_eq!(mesh.triangle_count(), 2);
    }
}
