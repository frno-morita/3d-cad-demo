//! Extrusion of a 2D footprint into a closed solid.
//!
//! This is the core architectural modelling operation: draw an outline in the
//! XY plane (a floor plan) and pull it up along +Z to get walls/slabs/masses.
//!
//! Output triangles are wound counter-clockwise when viewed from **outside**
//! the solid, matching the renderer's `front_face: Ccw` + `cull_mode: Back`.

use glam::{Vec2, Vec3};

use super::triangulate::{is_ccw, triangulate};
use super::{MeshData, Vertex};

/// Extrude `footprint` (XY, metres) from `base_z` upward by `height` metres.
///
/// Input winding does not matter; it is normalized internally. Returns an empty
/// mesh for degenerate input (fewer than 3 points, zero area, or
/// non-positive height).
pub fn extrude_polygon(
    footprint: &[Vec2],
    base_z: f32,
    height: f32,
    color: [f32; 3],
) -> MeshData {
    let mut mesh = MeshData::new();
    if footprint.len() < 3 || height <= 0.0 {
        return mesh;
    }

    // Normalize to counter-clockwise so edge outward normals are consistent.
    let mut ring: Vec<Vec2> = footprint.to_vec();
    if !is_ccw(&ring) {
        ring.reverse();
    }

    let cap_tris = triangulate(&ring);
    if cap_tris.is_empty() {
        return mesh;
    }

    let top_z = base_z + height;
    let n = ring.len();

    // --- Top cap (+Z) ---------------------------------------------------
    // Triangulation is CCW in XY, which is CCW seen from +Z. Cap vertices are
    // shared within the cap since they all carry the same normal.
    let top_base = mesh.vertices.len() as u32;
    for p in &ring {
        mesh.vertices.push(Vertex::new(
            Vec3::new(p.x, p.y, top_z),
            Vec3::Z,
            color,
        ));
    }
    for t in &cap_tris {
        mesh.push_indices(top_base + t[0], top_base + t[1], top_base + t[2]);
    }

    // --- Bottom cap (-Z) ------------------------------------------------
    // Same triangles with reversed winding so they face -Z.
    let bottom_base = mesh.vertices.len() as u32;
    for p in &ring {
        mesh.vertices.push(Vertex::new(
            Vec3::new(p.x, p.y, base_z),
            -Vec3::Z,
            color,
        ));
    }
    for t in &cap_tris {
        mesh.push_indices(bottom_base + t[2], bottom_base + t[1], bottom_base + t[0]);
    }

    // --- Side walls -----------------------------------------------------
    // For a CCW ring, the outward normal of edge (p0 -> p1) with direction
    // d = p1 - p0 is perp(d) = (d.y, -d.x).
    for i in 0..n {
        let p0 = ring[i];
        let p1 = ring[(i + 1) % n];
        let d = p1 - p0;
        if d.length_squared() <= f32::EPSILON {
            continue; // skip duplicate points
        }
        let normal = Vec3::new(d.y, -d.x, 0.0).normalize();

        let b0 = Vec3::new(p0.x, p0.y, base_z);
        let b1 = Vec3::new(p1.x, p1.y, base_z);
        let t1 = Vec3::new(p1.x, p1.y, top_z);
        let t0 = Vec3::new(p0.x, p0.y, top_z);

        mesh.push_quad(b0, b1, t1, t0, normal, color);
    }

    mesh
}

/// Convenience: extrude an axis-aligned rectangle centred on the origin in XY,
/// rising from `base_z`. Used to build box primitives.
pub fn extrude_rect(
    width_x: f32,
    depth_y: f32,
    base_z: f32,
    height: f32,
    color: [f32; 3],
) -> MeshData {
    let hx = width_x * 0.5;
    let hy = depth_y * 0.5;
    let rect = [
        Vec2::new(-hx, -hy),
        Vec2::new(hx, -hy),
        Vec2::new(hx, hy),
        Vec2::new(-hx, hy),
    ];
    extrude_polygon(&rect, base_z, height, color)
}

#[cfg(test)]
mod tests {
    use super::*;

    const COLOR: [f32; 3] = [0.5, 0.5, 0.5];

    fn unit_square() -> Vec<Vec2> {
        vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(1.0, 0.0),
            Vec2::new(1.0, 1.0),
            Vec2::new(0.0, 1.0),
        ]
    }

    fn l_shape() -> Vec<Vec2> {
        vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(3.0, 0.0),
            Vec2::new(3.0, 1.0),
            Vec2::new(1.0, 1.0),
            Vec2::new(1.0, 3.0),
            Vec2::new(0.0, 3.0),
        ]
    }

    #[test]
    fn square_extrusion_has_expected_topology() {
        let mesh = extrude_polygon(&unit_square(), 0.0, 2.0, COLOR);
        // 4 top cap + 4 bottom cap + 4 walls * 4 = 24 vertices.
        assert_eq!(mesh.vertices.len(), 24);
        // 2 tris per cap + 2 tris per wall * 4 walls = 12 triangles.
        assert_eq!(mesh.triangle_count(), 12);
        assert_eq!(mesh.indices.len(), 36);
    }

    #[test]
    fn square_extrusion_volume_is_positive_and_correct() {
        let mesh = extrude_polygon(&unit_square(), 0.0, 2.0, COLOR);
        // 1m x 1m footprint x 2m high. Positive sign proves outward winding.
        assert!(
            (mesh.signed_volume() - 2.0).abs() < 1e-5,
            "volume was {}",
            mesh.signed_volume()
        );
    }

    #[test]
    fn winding_is_outward_regardless_of_input_winding() {
        let mut cw = unit_square();
        cw.reverse();
        let mesh = extrude_polygon(&cw, 0.0, 2.0, COLOR);
        assert!(mesh.signed_volume() > 0.0);
    }

    #[test]
    fn concave_footprint_volume_is_correct() {
        // L-shape area 5 m^2, extruded 3 m => 15 m^3.
        let mesh = extrude_polygon(&l_shape(), 0.0, 3.0, COLOR);
        assert!(
            (mesh.signed_volume() - 15.0).abs() < 1e-4,
            "volume was {}",
            mesh.signed_volume()
        );
    }

    #[test]
    fn normals_are_unit_length_and_face_outward() {
        let mesh = extrude_polygon(&unit_square(), 0.0, 2.0, COLOR);
        let centre = Vec3::new(0.5, 0.5, 1.0);
        for v in &mesh.vertices {
            let n = Vec3::from_array(v.normal);
            assert!((n.length() - 1.0).abs() < 1e-5, "normal not normalized: {n:?}");
            // Every face normal must point away from the solid's centre.
            let outward = Vec3::from_array(v.position) - centre;
            assert!(
                n.dot(outward) > 0.0,
                "normal {n:?} does not face outward at {:?}",
                v.position
            );
        }
    }

    #[test]
    fn base_z_offsets_the_solid() {
        let mesh = extrude_polygon(&unit_square(), 10.0, 2.0, COLOR);
        let (min, max) = mesh.bounds().unwrap();
        assert!((min.z - 10.0).abs() < 1e-6);
        assert!((max.z - 12.0).abs() < 1e-6);
        // Volume is translation-invariant.
        assert!((mesh.signed_volume() - 2.0).abs() < 1e-4);
    }

    #[test]
    fn degenerate_input_yields_empty_mesh() {
        assert!(extrude_polygon(&[], 0.0, 1.0, COLOR).is_empty());
        assert!(extrude_polygon(&unit_square(), 0.0, 0.0, COLOR).is_empty());
        assert!(extrude_polygon(&unit_square(), 0.0, -1.0, COLOR).is_empty());
    }

    #[test]
    fn extrude_rect_is_centred_in_xy() {
        let mesh = extrude_rect(4.0, 2.0, 0.0, 3.0, COLOR);
        let (min, max) = mesh.bounds().unwrap();
        assert!((min.x + 2.0).abs() < 1e-6 && (max.x - 2.0).abs() < 1e-6);
        assert!((min.y + 1.0).abs() < 1e-6 && (max.y - 1.0).abs() < 1e-6);
        assert!((min.z).abs() < 1e-6 && (max.z - 3.0).abs() < 1e-6);
        // 4 * 2 * 3 = 24 m^3
        assert!((mesh.signed_volume() - 24.0).abs() < 1e-4);
    }
}
