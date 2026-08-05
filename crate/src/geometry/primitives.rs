//! Primitive mesh builders. All are Z-up and measured in metres.

use glam::{Vec2, Vec3};

use super::extrude::{extrude_polygon, extrude_rect};
use super::{MeshData, Vertex};

/// A flat rectangular slab of zero thickness in the XY plane at `z`, facing +Z.
/// Useful as a floor/reference surface.
pub fn plane(width_x: f32, depth_y: f32, z: f32, color: [f32; 3]) -> MeshData {
    let mut mesh = MeshData::new();
    let hx = width_x * 0.5;
    let hy = depth_y * 0.5;
    mesh.push_quad(
        Vec3::new(-hx, -hy, z),
        Vec3::new(hx, -hy, z),
        Vec3::new(hx, hy, z),
        Vec3::new(-hx, hy, z),
        Vec3::Z,
        color,
    );
    mesh
}

/// A solid box whose footprint is centred on the local origin in XY and which
/// rises from `z = 0` to `z = height`. Placing it via a translation therefore
/// positions its **base**, which matches how buildings and walls are placed.
pub fn box_solid(width_x: f32, depth_y: f32, height_z: f32, color: [f32; 3]) -> MeshData {
    extrude_rect(width_x, depth_y, 0.0, height_z, color)
}

/// A regular N-gon prism, handy for columns. `sides` is clamped to at least 3.
pub fn prism(radius: f32, sides: u32, height_z: f32, color: [f32; 3]) -> MeshData {
    let sides = sides.max(3);
    let ring: Vec<Vec2> = (0..sides)
        .map(|i| {
            let a = (i as f32 / sides as f32) * std::f32::consts::TAU;
            Vec2::new(radius * a.cos(), radius * a.sin())
        })
        .collect();
    extrude_polygon(&ring, 0.0, height_z, color)
}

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

    const COLOR: [f32; 3] = [0.7, 0.7, 0.7];

    #[test]
    fn plane_is_a_single_quad_facing_up() {
        let mesh = plane(10.0, 4.0, 0.0, COLOR);
        assert_eq!(mesh.vertices.len(), 4);
        assert_eq!(mesh.triangle_count(), 2);
        for v in &mesh.vertices {
            assert_eq!(v.normal, [0.0, 0.0, 1.0]);
        }
        let (min, max) = mesh.bounds().unwrap();
        assert!((min.x + 5.0).abs() < 1e-6 && (max.x - 5.0).abs() < 1e-6);
        assert!((min.y + 2.0).abs() < 1e-6 && (max.y - 2.0).abs() < 1e-6);
    }

    #[test]
    fn box_base_sits_on_z_zero() {
        let mesh = box_solid(2.0, 2.0, 5.0, COLOR);
        let (min, max) = mesh.bounds().unwrap();
        assert!(min.z.abs() < 1e-6, "base should be at z=0, got {}", min.z);
        assert!((max.z - 5.0).abs() < 1e-6);
        // 2 * 2 * 5 = 20 m^3, positive => outward winding.
        assert!((mesh.signed_volume() - 20.0).abs() < 1e-4);
    }

    #[test]
    fn prism_volume_approaches_cylinder() {
        let r = 1.0;
        let h = 2.0;
        let mesh = prism(r, 64, h, COLOR);
        let expected = std::f32::consts::PI * r * r * h;
        // A 64-gon slightly under-estimates the circle; 1% is plenty.
        assert!(
            (mesh.signed_volume() - expected).abs() / expected < 0.01,
            "volume {} vs expected {expected}",
            mesh.signed_volume()
        );
    }

    #[test]
    fn prism_clamps_side_count() {
        let mesh = prism(1.0, 1, 1.0, COLOR);
        assert!(!mesh.is_empty());
        assert!(mesh.signed_volume() > 0.0);
    }

    #[test]
    fn ground_quad_spans_extent() {
        let mesh = ground_quad(100.0);
        let (min, max) = mesh.bounds().unwrap();
        assert!((min.x + 100.0).abs() < 1e-6);
        assert!((max.y - 100.0).abs() < 1e-6);
        assert_eq!(mesh.triangle_count(), 2);
    }
}
