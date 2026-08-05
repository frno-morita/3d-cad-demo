//! Ear-clipping triangulation for simple (non-self-intersecting) polygons in
//! the XY plane. Handles convex and concave outlines. Holes are not supported
//! yet; that requires bridging inner rings into the outer contour first.

use glam::Vec2;

/// Twice the signed area of a polygon. Positive when wound counter-clockwise.
pub fn signed_area2(polygon: &[Vec2]) -> f32 {
    let n = polygon.len();
    if n < 3 {
        return 0.0;
    }
    let mut acc = 0.0;
    for i in 0..n {
        let a = polygon[i];
        let b = polygon[(i + 1) % n];
        acc += a.x * b.y - b.x * a.y;
    }
    acc
}

/// Signed area of a polygon. Positive when wound counter-clockwise.
pub fn signed_area(polygon: &[Vec2]) -> f32 {
    signed_area2(polygon) * 0.5
}

/// True when the polygon is wound counter-clockwise.
pub fn is_ccw(polygon: &[Vec2]) -> bool {
    signed_area2(polygon) > 0.0
}

/// Twice the signed area of triangle `abc`; positive when counter-clockwise.
fn cross2(a: Vec2, b: Vec2, c: Vec2) -> f32 {
    (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
}

/// Point-in-triangle test using barycentric sign checks. Boundary counts as
/// inside, which keeps degenerate ears from being clipped.
fn point_in_triangle(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    let d1 = cross2(a, b, p);
    let d2 = cross2(b, c, p);
    let d3 = cross2(c, a, p);
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}

/// Triangulate a simple polygon, returning triangles as index triples into the
/// original `polygon` slice.
///
/// The returned triangles are always wound **counter-clockwise** in XY
/// regardless of the winding of the input, so callers get a predictable
/// orientation (a +Z-facing cap under our Z-up convention).
///
/// Returns an empty vector for degenerate input (< 3 points or zero area).
pub fn triangulate(polygon: &[Vec2]) -> Vec<[u32; 3]> {
    let n = polygon.len();
    if n < 3 {
        return Vec::new();
    }
    if signed_area2(polygon).abs() <= f32::EPSILON {
        return Vec::new();
    }

    // Work on a list of remaining vertex indices, normalized to CCW so the
    // convexity test below has a consistent sign.
    let mut remaining: Vec<u32> = (0..n as u32).collect();
    if !is_ccw(polygon) {
        remaining.reverse();
    }

    let mut triangles = Vec::with_capacity(n.saturating_sub(2));
    // Each successful clip removes one vertex; the guard bounds the work in
    // case of numerically hostile input so we can never spin forever.
    let mut guard = 0;
    let max_iterations = n * n + 16;

    while remaining.len() > 3 {
        guard += 1;
        if guard > max_iterations {
            break;
        }

        let count = remaining.len();
        let mut clipped = false;

        for i in 0..count {
            let ia = remaining[(i + count - 1) % count];
            let ib = remaining[i];
            let ic = remaining[(i + 1) % count];

            let a = polygon[ia as usize];
            let b = polygon[ib as usize];
            let c = polygon[ic as usize];

            // Reflex or degenerate vertices cannot be ears.
            if cross2(a, b, c) <= 0.0 {
                continue;
            }

            // An ear must not contain any other remaining vertex.
            let contains_other = remaining.iter().any(|&idx| {
                if idx == ia || idx == ib || idx == ic {
                    return false;
                }
                point_in_triangle(polygon[idx as usize], a, b, c)
            });
            if contains_other {
                continue;
            }

            triangles.push([ia, ib, ic]);
            remaining.remove(i);
            clipped = true;
            break;
        }

        if !clipped {
            // No ear found (self-intersecting or numerically degenerate input);
            // stop rather than loop forever.
            break;
        }
    }

    if remaining.len() == 3 {
        triangles.push([remaining[0], remaining[1], remaining[2]]);
    }

    triangles
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Vec<Vec2> {
        vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(1.0, 0.0),
            Vec2::new(1.0, 1.0),
            Vec2::new(0.0, 1.0),
        ]
    }

    /// Concave "L" shape, which a naive fan triangulation would get wrong.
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

    fn area_of(polygon: &[Vec2], tris: &[[u32; 3]]) -> f32 {
        tris.iter()
            .map(|t| {
                let a = polygon[t[0] as usize];
                let b = polygon[t[1] as usize];
                let c = polygon[t[2] as usize];
                cross2(a, b, c) * 0.5
            })
            .sum()
    }

    #[test]
    fn signed_area_sign_follows_winding() {
        let ccw = square();
        assert!(signed_area(&ccw) > 0.0);
        assert!(is_ccw(&ccw));

        let mut cw = square();
        cw.reverse();
        assert!(signed_area(&cw) < 0.0);
        assert!(!is_ccw(&cw));
    }

    #[test]
    fn signed_area_matches_known_value() {
        assert!((signed_area(&square()) - 1.0).abs() < 1e-6);
        // L shape: 3x1 leg plus 1x2 leg = 5.
        assert!((signed_area(&l_shape()) - 5.0).abs() < 1e-6);
    }

    #[test]
    fn square_yields_two_triangles() {
        let poly = square();
        let tris = triangulate(&poly);
        assert_eq!(tris.len(), 2);
        assert!((area_of(&poly, &tris) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn concave_polygon_triangulates_with_correct_area() {
        let poly = l_shape();
        let tris = triangulate(&poly);
        // A simple polygon with n vertices always yields n-2 triangles.
        assert_eq!(tris.len(), poly.len() - 2);
        assert!((area_of(&poly, &tris) - 5.0).abs() < 1e-5);
    }

    #[test]
    fn output_is_ccw_even_for_cw_input() {
        let mut poly = l_shape();
        poly.reverse();
        let tris = triangulate(&poly);
        assert_eq!(tris.len(), poly.len() - 2);
        // Every emitted triangle must be counter-clockwise.
        for t in &tris {
            let a = poly[t[0] as usize];
            let b = poly[t[1] as usize];
            let c = poly[t[2] as usize];
            assert!(cross2(a, b, c) > 0.0, "triangle {t:?} is not CCW");
        }
        assert!(area_of(&poly, &tris) > 0.0);
    }

    #[test]
    fn degenerate_input_returns_no_triangles() {
        assert!(triangulate(&[]).is_empty());
        assert!(triangulate(&[Vec2::ZERO, Vec2::X]).is_empty());
        // Collinear points enclose no area.
        let collinear = [Vec2::ZERO, Vec2::new(1.0, 0.0), Vec2::new(2.0, 0.0)];
        assert!(triangulate(&collinear).is_empty());
    }
}
