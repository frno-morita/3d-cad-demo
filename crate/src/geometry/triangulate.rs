//! Ear-clipping triangulation for polygons in the XY plane, with holes.
//!
//! Convex and concave outlines are both handled. Holes are supported by
//! *bridging*: each inner ring is spliced into the outer contour along a
//! zero-width slit, which reduces the problem to a single ring the ear clipper
//! can consume. No new dependencies.
//!
//! The bridge is chosen by searching for the nearest pair of mutually visible
//! vertices rather than by earcut's ray cast. The ray cast is cheaper and is
//! what the sketch in `PLAN.md` called for, but it aims at whatever edge it
//! hits first, and once one hole has been bridged that edge may be a slit — so
//! a second hole bridges to a vertex the first already used. Three ring
//! traversals then meet at one point, and ear clipping cannot take an ear
//! across such a pinch: no ear exists anywhere on the ring, though the region
//! triangulates perfectly well. Searching for visibility lets the choice
//! *avoid* vertices that are already spoken for, which the ray cast cannot.
//!
//! This is a **render-side** algorithm. It runs on `f32` `Vec2` after
//! `kernel/tess.rs` has narrowed model coordinates to f32 and subtracted the
//! model origin offset (`AGENTS.md` invariants 2 and 3), so it never sees
//! absolute site coordinates and f32 is sufficient here. Model geometry stays
//! f64 upstream of this module.

use std::fmt;

use glam::Vec2;

/// Why a triangulation could not be produced.
///
/// The hole-carrying entry point reports failure instead of returning a partial
/// or empty triangle list: a face that silently tessellates to nothing is
/// invisible at render time and near-impossible to trace back to its cause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TriangulationError {
    /// The outer ring has fewer than three vertices, encloses no area, or
    /// contains a non-finite coordinate.
    DegenerateOuter,
    /// Hole `k` has fewer than three vertices, encloses no area, or contains a
    /// non-finite coordinate.
    DegenerateHole(usize),
    /// Hole `k` can see no part of the boundary, so it is not inside the region
    /// it was given for — outside the outer ring, or swallowed by another hole.
    HoleNotInside(usize),
    /// The rings do not bound a region: the outline crosses itself, or two
    /// holes overlap.
    ///
    /// Detected two ways, both of which mean the same thing: ear clipping ran
    /// out of ears with vertices left over, or the triangles it did produce do
    /// not add up to the area the rings enclose.
    NotSimple,
}

impl fmt::Display for TriangulationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DegenerateOuter => f.write_str("outer ring is degenerate"),
            Self::DegenerateHole(k) => write!(f, "hole {k} is degenerate"),
            Self::HoleNotInside(k) => write!(f, "hole {k} is not inside the outer ring"),
            Self::NotSimple => f.write_str("rings self-intersect or overlap"),
        }
    }
}

impl std::error::Error for TriangulationError {}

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

/// True when the ray from corner `v` of counter-clockwise triangle `(a, b, c)`
/// toward `t` points strictly into that triangle. `v` must be one of `a`, `b`,
/// `c` by position.
///
/// Used where a ring vertex coincides exactly with a corner of a candidate ear,
/// which bridging makes routine: such a vertex lies on the ear's boundary, so
/// the containment test cannot decide anything, but the two polygon edges
/// leaving it can. If neither enters the ear, the boundary does not cross it.
fn ray_enters_triangle(v: Vec2, t: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
    let (next, prev) = if v == a {
        (b, c)
    } else if v == b {
        (c, a)
    } else {
        (a, b)
    };
    let d = t - v;
    // The interior wedge at a triangle corner is always less than a half turn,
    // so "strictly between the two edges" is a pair of sign tests.
    (next - v).perp_dot(d) > 0.0 && d.perp_dot(prev - v) > 0.0
}

/// Concatenate `outer` and `holes` into the flat vertex list that the indices
/// returned by [`triangulate_with_holes`] refer to.
///
/// The layout is `outer`, then each hole in the order given: hole `k` starts at
/// `outer.len() + holes[..k].iter().map(len).sum()`.
pub fn flatten_rings<H: AsRef<[Vec2]>>(outer: &[Vec2], holes: &[H]) -> Vec<Vec2> {
    let mut out = outer.to_vec();
    for hole in holes {
        out.extend_from_slice(hole.as_ref());
    }
    out
}

/// Triangulate a simple polygon, returning triangles as index triples into the
/// original `polygon` slice.
///
/// The returned triangles are always wound **counter-clockwise** in XY
/// regardless of the winding of the input, so callers get a predictable
/// orientation (a +Z-facing cap under our Z-up convention).
///
/// Returns an empty vector for input it cannot triangulate — fewer than three
/// points, zero enclosed area, or an outline that crosses itself. Use
/// [`triangulate_with_holes`] when you need to know *which*.
pub fn triangulate(polygon: &[Vec2]) -> Vec<[u32; 3]> {
    triangulate_rings(polygon, &[]).unwrap_or_default()
}

/// Triangulate `outer` with `holes` punched out of it.
///
/// Triangles are index triples into the concatenation of `outer` and the holes
/// — see [`flatten_rings`] for the exact layout — so the caller keeps its own
/// vertex data and no positions are duplicated in the output.
///
/// Winding of the inputs does not matter: `outer` is normalised to
/// counter-clockwise and every hole to clockwise, and every emitted triangle is
/// counter-clockwise in XY.
///
/// Each hole must lie inside `outer` and must not touch or overlap another
/// hole; violations are reported rather than silently producing junk.
pub fn triangulate_with_holes<H: AsRef<[Vec2]>>(
    outer: &[Vec2],
    holes: &[H],
) -> Result<Vec<[u32; 3]>, TriangulationError> {
    let holes: Vec<&[Vec2]> = holes.iter().map(AsRef::as_ref).collect();
    triangulate_rings(outer, &holes)
}

/// The non-generic body behind [`triangulate`] and [`triangulate_with_holes`].
fn triangulate_rings(
    outer: &[Vec2],
    holes: &[&[Vec2]],
) -> Result<Vec<[u32; 3]>, TriangulationError> {
    let outer_area2 = signed_area2(outer);
    if outer.len() < 3 || !outer_area2.is_finite() || outer_area2.abs() <= f32::EPSILON {
        return Err(TriangulationError::DegenerateOuter);
    }

    let verts = flatten_rings(outer, holes);

    // Outer ring, normalised to CCW so the convexity test in the ear clipper
    // has a consistent sign.
    let mut ring: Vec<u32> = (0..outer.len() as u32).collect();
    if outer_area2 < 0.0 {
        ring.reverse();
    }

    // Hole rings, normalised to CW — the opposite winding to the outer ring is
    // what makes the bridged slit traverse each hole the correct way round.
    let mut base = outer.len() as u32;
    let mut rings: Vec<Vec<u32>> = Vec::with_capacity(holes.len());
    for (k, hole) in holes.iter().enumerate() {
        let area2 = signed_area2(hole);
        if hole.len() < 3 || !area2.is_finite() || area2.abs() <= f32::EPSILON {
            return Err(TriangulationError::DegenerateHole(k));
        }
        let mut hole_ring: Vec<u32> = (base..base + hole.len() as u32).collect();
        if area2 > 0.0 {
            hole_ring.reverse();
        }
        rings.push(hole_ring);
        base += hole.len() as u32;
    }

    // Merge one hole at a time. The holes still queued are obstacles for the
    // bridge: a bridge is only valid if it crosses nothing, and a ring it has
    // not been spliced into yet is still solid boundary.
    for k in 0..rings.len() {
        let (ring_slot, hole_slot) = choose_bridge(&verts, &ring, &rings[k], &rings[k + 1..])
            .ok_or(TriangulationError::HoleNotInside(k))?;
        splice_hole(&mut ring, &rings[k], ring_slot, hole_slot);
    }

    ear_clip(&verts, ring)
}

/// Pick the bridge that splices `hole` into `ring`: a `(ring slot, hole slot)`
/// pair whose vertices can see each other through the material, with `queued`
/// (holes not yet merged) treated as obstacles.
///
/// Returns `None` when the hole can see no part of the ring at all, which means
/// it is not inside the region it was given for.
///
/// Ranking is deliberate, not incidental. A ring vertex that already carries a
/// bridge is taken only when nothing else is visible: two bridges meeting at
/// one vertex make a point where the ring touches itself three times, and ear
/// clipping cannot take an ear across such a pinch — no ear exists anywhere on
/// the ring, even though the region itself triangulates perfectly well. Among
/// equally-ranked candidates the nearest wins, which keeps bridges short and
/// the resulting triangles better shaped.
///
/// Cost is quadratic in the ring length per hole, since each candidate pair is
/// checked against every edge. That is the price of not guessing, and it is
/// paid on a face's outline — tens of vertices — not on a mesh.
fn choose_bridge(
    verts: &[Vec2],
    ring: &[u32],
    hole: &[u32],
    queued: &[Vec<u32>],
) -> Option<(usize, usize)> {
    // Which ring vertices already carry a bridge, by position: a bridge leaves
    // both its endpoints on the ring twice.
    let spoken_for: Vec<bool> = ring
        .iter()
        .map(|&x| {
            let p = verts[x as usize];
            ring.iter().filter(|&&y| verts[y as usize] == p).count() > 1
        })
        .collect();

    let mut best: Option<(bool, f32, usize, usize)> = None;
    for h in 0..hole.len() {
        let m = verts[hole[h] as usize];
        for r in 0..ring.len() {
            let t = verts[ring[r] as usize];
            let dist = (t - m).length_squared();
            let shared = spoken_for[r];
            let improves = match best {
                None => true,
                Some((best_shared, best_dist, _, _)) => {
                    (!shared && best_shared) || (shared == best_shared && dist < best_dist)
                }
            };
            if !improves {
                continue;
            }
            if bridge_is_clear(verts, ring, hole, queued, r, h) {
                best = Some((shared, dist, r, h));
            }
        }
    }
    best.map(|(_, _, r, h)| (r, h))
}

/// True when the segment from `hole[h]` to `ring[r]` lies wholly inside the
/// material: it leaves both rings on their interior side and meets no edge of
/// the ring, of the hole, or of any queued hole except at its own endpoints.
fn bridge_is_clear(
    verts: &[Vec2],
    ring: &[u32],
    hole: &[u32],
    queued: &[Vec<u32>],
    r: usize,
    h: usize,
) -> bool {
    let m = verts[hole[h] as usize];
    let t = verts[ring[r] as usize];
    if m == t {
        return false;
    }
    if !leaves_inward(verts, hole, h, t) || !leaves_inward(verts, ring, r, m) {
        return false;
    }
    !ring_blocks(verts, ring, m, t)
        && !ring_blocks(verts, hole, m, t)
        && queued.iter().all(|q| !ring_blocks(verts, q, m, t))
}

/// True when the ray from `ring[slot]` toward `target` points into the region
/// the ring bounds. Works for reflex corners, where the interior wedge is the
/// wider of the two.
fn leaves_inward(verts: &[Vec2], ring: &[u32], slot: usize, target: Vec2) -> bool {
    let n = ring.len();
    let v = verts[ring[slot] as usize];
    let next = verts[ring[(slot + 1) % n] as usize] - v;
    let prev = verts[ring[(slot + n - 1) % n] as usize] - v;
    let d = target - v;
    if next.perp_dot(prev) > 0.0 {
        next.perp_dot(d) > 0.0 && d.perp_dot(prev) > 0.0
    } else {
        next.perp_dot(d) > 0.0 || d.perp_dot(prev) > 0.0
    }
}

/// True when any edge of `ring` blocks the segment `pq`.
fn ring_blocks(verts: &[Vec2], ring: &[u32], p: Vec2, q: Vec2) -> bool {
    let n = ring.len();
    (0..n).any(|i| {
        let a = verts[ring[i] as usize];
        let b = verts[ring[(i + 1) % n] as usize];
        segments_conflict(p, q, a, b)
    })
}

/// True when segment `ab` blocks the diagonal `pq`: the two cross properly, or
/// an endpoint of one lies in the open interior of the other. Merely sharing an
/// endpoint is allowed, since a bridge is anchored at ring vertices.
///
/// The collinear cases compare cross products against exact zero. That is
/// deliberate: the inputs here are ring vertices, and the case being caught is
/// exact coincidence produced by an earlier bridge, not a near miss.
fn segments_conflict(p: Vec2, q: Vec2, a: Vec2, b: Vec2) -> bool {
    let d1 = cross2(p, q, a);
    let d2 = cross2(p, q, b);
    let d3 = cross2(a, b, p);
    let d4 = cross2(a, b, q);
    if d1 * d2 < 0.0 && d3 * d4 < 0.0 {
        return true;
    }
    (d1 == 0.0 && strictly_between(p, q, a))
        || (d2 == 0.0 && strictly_between(p, q, b))
        || (d3 == 0.0 && strictly_between(a, b, p))
        || (d4 == 0.0 && strictly_between(a, b, q))
}

/// True when `x`, already known to be collinear with `pq`, lies strictly inside
/// that segment.
fn strictly_between(p: Vec2, q: Vec2, x: Vec2) -> bool {
    if x == p || x == q {
        return false;
    }
    let d = q - p;
    let along = (x - p).dot(d);
    along > 0.0 && along < d.length_squared()
}

/// Splice `hole` into `ring`, entering and leaving at the chosen bridge.
///
/// The result is `ring[..=r]`, the hole walked once from `h`, `hole[h]` again,
/// then `ring[r..]`. Both bridge endpoints therefore appear twice, which is
/// what makes the slit zero-width and leaves the ring's area unchanged.
fn splice_hole(ring: &mut Vec<u32>, hole: &[u32], r: usize, h: usize) {
    let k = hole.len();
    let mut merged = Vec::with_capacity(ring.len() + k + 2);
    merged.extend_from_slice(&ring[..=r]);
    merged.extend((0..k).map(|j| hole[(h + j) % k]));
    merged.push(hole[h]);
    merged.extend_from_slice(&ring[r..]);
    *ring = merged;
}

/// Clip ears off a single CCW ring of indices until it is exhausted.
fn ear_clip(verts: &[Vec2], mut ring: Vec<u32>) -> Result<Vec<[u32; 3]>, TriangulationError> {
    // What a correct triangulation of this ring must add up to. Slit edges are
    // traversed once each way and cancel exactly, so this is the outer ring's
    // area less the holes'.
    let target = ring_area2(verts, &ring);
    let mut triangles = Vec::with_capacity(ring.len().saturating_sub(2));
    // Each clip removes one vertex and a failed search returns immediately, so
    // this always terminates without an iteration guard.
    while ring.len() > 3 {
        let Some(i) = find_ear(verts, &ring) else {
            return Err(TriangulationError::NotSimple);
        };
        let n = ring.len();
        triangles.push([ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]]);
        ring.remove(i);
    }

    if ring.len() == 3 {
        let a = verts[ring[0] as usize];
        let b = verts[ring[1] as usize];
        let c = verts[ring[2] as usize];
        // The last three can be collinear when the ring ends on a slit; a
        // zero-area triangle is not worth emitting.
        if cross2(a, b, c) > 0.0 {
            triangles.push([ring[0], ring[1], ring[2]]);
        }
    }

    // Ear clipping can also fail *quietly*: given an outline that crosses
    // itself it happily clips a few valid-looking ears and stops. Checking the
    // area it produced against the area it was asked for turns that into an
    // error, which is the whole point of returning a `Result` here.
    let produced: f32 = triangles
        .iter()
        .map(|t| {
            cross2(
                verts[t[0] as usize],
                verts[t[1] as usize],
                verts[t[2] as usize],
            )
        })
        .sum();
    if (produced - target).abs() > target.abs() * 1e-4 + f32::EPSILON {
        return Err(TriangulationError::NotSimple);
    }

    Ok(triangles)
}

/// Twice the signed area enclosed by a ring of indices.
fn ring_area2(verts: &[Vec2], ring: &[u32]) -> f32 {
    let n = ring.len();
    (0..n)
        .map(|i| {
            let a = verts[ring[i] as usize];
            let b = verts[ring[(i + 1) % n] as usize];
            a.x * b.y - b.x * a.y
        })
        .sum()
}

/// Slot of a clippable ear in `ring`, or `None` if there is none.
///
/// Candidates are tested by ring *slot*, not by vertex index, because bridging
/// puts the same index on the ring twice and those two occurrences are distinct
/// corners of the polygon.
fn find_ear(verts: &[Vec2], ring: &[u32]) -> Option<usize> {
    let n = ring.len();
    for i in 0..n {
        let prev_slot = (i + n - 1) % n;
        let next_slot = (i + 1) % n;
        let a = verts[ring[prev_slot] as usize];
        let b = verts[ring[i] as usize];
        let c = verts[ring[next_slot] as usize];

        // Reflex or degenerate vertices cannot be ears.
        if cross2(a, b, c) <= 0.0 {
            continue;
        }

        let blocked = (0..n).any(|j| {
            if j == prev_slot || j == i || j == next_slot {
                return false;
            }
            let r = verts[ring[j] as usize];
            // Only a reflex vertex can invalidate an ear.
            let rp = verts[ring[(j + n - 1) % n] as usize];
            let rn = verts[ring[(j + 1) % n] as usize];
            if cross2(rp, r, rn) > 0.0 {
                return false;
            }
            if r == a || r == b || r == c {
                // A bridge duplicate sitting on a corner of the ear. It is on
                // the boundary either way, so ask whether the boundary turns
                // into the ear there rather than where the point is.
                return ray_enters_triangle(r, rp, a, b, c) || ray_enters_triangle(r, rn, a, b, c);
            }
            point_in_triangle(r, a, b, c)
        });

        if !blocked {
            return Some(i);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Point strictly inside triangle `abc`, which **must** be counter-clockwise.
    /// Points on the boundary are excluded.
    fn point_strictly_in_triangle(p: Vec2, a: Vec2, b: Vec2, c: Vec2) -> bool {
        cross2(a, b, p) > 0.0 && cross2(b, c, p) > 0.0 && cross2(c, a, p) > 0.0
    }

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

    /// CCW axis-aligned rectangle.
    fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Vec<Vec2> {
        vec![
            Vec2::new(x0, y0),
            Vec2::new(x1, y0),
            Vec2::new(x1, y1),
            Vec2::new(x0, y1),
        ]
    }

    fn area_of(verts: &[Vec2], tris: &[[u32; 3]]) -> f32 {
        tris.iter()
            .map(|t| {
                let a = verts[t[0] as usize];
                let b = verts[t[1] as usize];
                let c = verts[t[2] as usize];
                cross2(a, b, c) * 0.5
            })
            .sum()
    }

    /// How many triangles strictly contain `p`.
    fn cover_count(verts: &[Vec2], tris: &[[u32; 3]], p: Vec2) -> usize {
        tris.iter()
            .filter(|t| {
                let a = verts[t[0] as usize];
                let b = verts[t[1] as usize];
                let c = verts[t[2] as usize];
                point_strictly_in_triangle(p, a, b, c)
            })
            .count()
    }

    fn assert_all_ccw(verts: &[Vec2], tris: &[[u32; 3]]) {
        for t in tris {
            let a = verts[t[0] as usize];
            let b = verts[t[1] as usize];
            let c = verts[t[2] as usize];
            assert!(cross2(a, b, c) > 0.0, "triangle {t:?} is not CCW");
        }
    }

    /// Ground truth containment, by crossing number — independent of anything
    /// the triangulator does.
    fn winding_contains(ring: &[Vec2], p: Vec2) -> bool {
        let n = ring.len();
        let mut inside = false;
        for i in 0..n {
            let a = ring[i];
            let b = ring[(i + 1) % n];
            if (a.y > p.y) != (b.y > p.y) {
                let x = a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x);
                if x > p.x {
                    inside = !inside;
                }
            }
        }
        inside
    }

    fn distance_to_segment(p: Vec2, a: Vec2, b: Vec2) -> f32 {
        let ab = b - a;
        let len2 = ab.length_squared();
        if len2 <= f32::EPSILON {
            return (p - a).length();
        }
        (p - (a + ab * ((p - a).dot(ab) / len2).clamp(0.0, 1.0))).length()
    }

    fn near_any_edge(p: Vec2, verts: &[Vec2], tris: &[[u32; 3]], eps: f32) -> bool {
        tris.iter().any(|t| {
            (0..3).any(|k| {
                let a = verts[t[k] as usize];
                let b = verts[t[(k + 1) % 3] as usize];
                distance_to_segment(p, a, b) < eps
            })
        })
    }

    /// Assert the triangulation of `outer` minus `holes` is a genuine partition
    /// of that region, and return it.
    ///
    /// The sampling grid is the substance of this check. An area sum cannot see
    /// a gap paired with an overlap of the same size, and probing a handful of
    /// chosen points cannot either — worse, a probe may land exactly on a
    /// bridge, where "strictly inside" is false on both sides and the test lies
    /// about a correct triangulation. Comparing every sample that is not within
    /// `eps` of an edge against an independent crossing-number test catches all
    /// three.
    fn assert_partitions(outer: &[Vec2], holes: &[Vec<Vec2>]) -> Vec<[u32; 3]> {
        let verts = flatten_rings(outer, holes);
        let tris = triangulate_with_holes(outer, holes).expect("triangulation failed");

        assert_all_ccw(&verts, &tris);

        let expected =
            signed_area(outer).abs() - holes.iter().map(|h| signed_area(h).abs()).sum::<f32>();
        let actual = area_of(&verts, &tris);
        assert!(
            (actual - expected).abs() < expected.abs() * 1e-5 + 1e-4,
            "area {actual} != expected {expected}"
        );

        // A dropped ring vertex can leave the total area right while the shape
        // is wrong, so check consumption separately.
        for v in 0..verts.len() as u32 {
            assert!(
                tris.iter().any(|t| t.contains(&v)),
                "vertex {v} never appears in the triangulation"
            );
        }

        let mut min = outer[0];
        let mut max = outer[0];
        for p in outer {
            min = min.min(*p);
            max = max.max(*p);
        }
        let span = max - min;
        let eps = span.max_element() * 1e-3;
        let steps = 60;
        let mut sampled = 0;
        for i in 0..=steps {
            for j in 0..=steps {
                let f = Vec2::new(i as f32, j as f32) / steps as f32;
                let p = min - span * 0.05 + span * 1.1 * f;
                if near_any_edge(p, &verts, &tris, eps) {
                    continue;
                }
                let inside =
                    winding_contains(outer, p) && holes.iter().all(|h| !winding_contains(h, p));
                assert_eq!(
                    cover_count(&verts, &tris, p),
                    usize::from(inside),
                    "wrong cover count at {p}"
                );
                sampled += 1;
            }
        }
        assert!(sampled > steps * steps / 2, "only {sampled} usable samples");

        tris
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
        assert_all_ccw(&poly, &tris);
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

    #[test]
    fn degenerate_input_is_reported_by_kind() {
        assert_eq!(
            triangulate_with_holes::<&[Vec2]>(&[], &[]),
            Err(TriangulationError::DegenerateOuter)
        );
        let outer = rect(0.0, 0.0, 10.0, 10.0);
        assert_eq!(
            triangulate_with_holes(&outer, &[vec![Vec2::ZERO, Vec2::X]]),
            Err(TriangulationError::DegenerateHole(0))
        );
        // Zero-area hole: three collinear points.
        let flat = vec![
            Vec2::new(1.0, 1.0),
            Vec2::new(2.0, 1.0),
            Vec2::new(3.0, 1.0),
        ];
        assert_eq!(
            triangulate_with_holes(&outer, &[rect(1.0, 1.0, 2.0, 2.0), flat]),
            Err(TriangulationError::DegenerateHole(1))
        );
    }

    #[test]
    fn hole_outside_outer_ring_is_rejected() {
        let outer = rect(0.0, 0.0, 10.0, 10.0);
        let away = rect(20.0, 20.0, 21.0, 21.0);
        assert_eq!(
            triangulate_with_holes(&outer, &[away]),
            Err(TriangulationError::HoleNotInside(0))
        );
    }

    #[test]
    fn single_hole_is_punched_out() {
        assert_partitions(&rect(0.0, 0.0, 10.0, 10.0), &[rect(3.0, 3.0, 7.0, 6.0)]);
    }

    #[test]
    fn multiple_holes_are_all_punched() {
        assert_partitions(
            &rect(0.0, 0.0, 10.0, 10.0),
            &[
                rect(1.0, 1.0, 3.0, 3.0),
                rect(6.0, 6.0, 9.0, 8.0),
                rect(4.0, 1.0, 5.0, 2.0),
            ],
        );
    }

    #[test]
    fn holes_stacked_on_one_horizontal_line() {
        // Every hole shares a y-range, the configuration that defeats a bridger
        // which ignores the holes it has not merged yet.
        assert_partitions(
            &rect(0.0, 0.0, 12.0, 6.0),
            &[
                rect(1.0, 2.0, 3.0, 4.0),
                rect(5.0, 2.0, 7.0, 4.0),
                rect(9.0, 2.0, 11.0, 4.0),
            ],
        );
    }

    #[test]
    fn holes_in_a_column_share_no_bridge_vertex() {
        assert_partitions(
            &rect(0.0, 0.0, 6.0, 12.0),
            &[
                rect(2.0, 1.0, 4.0, 3.0),
                rect(2.0, 5.0, 4.0, 7.0),
                rect(2.0, 9.0, 4.0, 11.0),
            ],
        );
    }

    #[test]
    fn many_holes_in_a_grid() {
        // Nine openings: enough that bridges must attach to earlier holes as
        // well as to the outer ring.
        let mut holes = Vec::new();
        for i in 0..3 {
            for j in 0..3 {
                let x = 1.0 + 3.0 * i as f32;
                let y = 1.0 + 3.0 * j as f32;
                holes.push(rect(x, y, x + 2.0, y + 2.0));
            }
        }
        assert_partitions(&rect(0.0, 0.0, 10.0, 10.0), &holes);
    }

    #[test]
    fn hole_winding_of_input_does_not_matter() {
        let outer = rect(0.0, 0.0, 10.0, 10.0);
        let mut cw_outer = outer.clone();
        cw_outer.reverse();
        let hole = rect(3.0, 3.0, 7.0, 6.0);
        let mut cw_hole = hole.clone();
        cw_hole.reverse();

        for o in [&outer, &cw_outer] {
            for h in [&hole, &cw_hole] {
                assert_partitions(o, std::slice::from_ref(h));
            }
        }
    }

    #[test]
    fn result_is_independent_of_hole_order() {
        let outer = rect(0.0, 0.0, 10.0, 10.0);
        let a = rect(1.0, 1.0, 3.0, 3.0);
        let b = rect(6.0, 6.0, 9.0, 8.0);
        // Both orders must partition the same region; the index spaces differ.
        assert_partitions(&outer, &[a.clone(), b.clone()]);
        assert_partitions(&outer, &[b, a]);
    }

    #[test]
    fn concave_outer_ring_with_a_hole() {
        // The L-plan from the verification gate, with an opening in its long leg.
        let outer: Vec<Vec2> = l_shape().iter().map(|p| *p * 4.0).collect();
        assert_partitions(&outer, &[rect(4.0, 1.0, 8.0, 3.0)]);
    }

    #[test]
    fn non_convex_hole_is_punched_correctly() {
        // Plus-shaped opening: the hole itself has reflex corners.
        let hole = vec![
            Vec2::new(4.0, 3.0),
            Vec2::new(5.0, 3.0),
            Vec2::new(5.0, 4.0),
            Vec2::new(6.0, 4.0),
            Vec2::new(6.0, 5.0),
            Vec2::new(5.0, 5.0),
            Vec2::new(5.0, 6.0),
            Vec2::new(4.0, 6.0),
            Vec2::new(4.0, 5.0),
            Vec2::new(3.0, 5.0),
            Vec2::new(3.0, 4.0),
            Vec2::new(4.0, 4.0),
        ];
        assert!((signed_area(&hole) - 5.0).abs() < 1e-6);
        assert_partitions(&rect(0.0, 0.0, 10.0, 10.0), &[hole]);
    }

    #[test]
    fn hole_hard_against_the_outer_ring_still_bridges() {
        // The gap between hole and boundary is far below the size of a
        // triangle, so the bridge has to thread it.
        assert_partitions(&rect(0.0, 0.0, 10.0, 10.0), &[rect(6.0, 4.0, 9.999, 6.0)]);
    }

    #[test]
    fn two_holes_bridging_toward_one_corner() {
        // Found by the sweep below. Both holes bridge to vertices that end up
        // coincident on the ring, and every candidate ear then has a duplicate
        // sitting exactly on one of its corners. Judging those by position
        // alone blocks the whole ring and the triangulation fails; judging them
        // by whether the boundary actually turns into the ear succeeds.
        assert_partitions(
            &rect(0.0, 0.0, 11.0, 9.0),
            &[rect(4.0, 3.0, 5.0, 5.0), rect(2.0, 2.0, 3.0, 3.0)],
        );
    }

    /// Deterministic pseudo-random rectilinear plans with openings.
    ///
    /// Hole *interaction* is where this algorithm goes wrong: bridges land on
    /// each other's vertices, and the layouts that defeat it are not ones a
    /// person picks by hand — the regression above came from here, not from
    /// reasoning. Success is a real assertion because the triangulator checks
    /// its own output area, so `Ok` already means the triangles add up.
    #[test]
    fn random_rectilinear_plans_all_triangulate() {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut roll = |n: i32| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % n as u64) as i32
        };

        let mut cases = 0;
        for _ in 0..300 {
            let (w, h) = (6 + roll(10), 6 + roll(10));
            let mut occupied = vec![false; (w * h) as usize];
            let mut holes: Vec<Vec<Vec2>> = Vec::new();
            for _ in 0..1 + roll(6) {
                let (x, y) = (1 + roll(w - 3), 1 + roll(h - 3));
                let (dw, dh) = (1 + roll(2), 1 + roll(2));
                if x + dw >= w || y + dh >= h {
                    continue;
                }
                // Keep one cell clear around each opening so the layout stays a
                // valid polygon-with-holes rather than a degenerate one.
                let clear = (x - 1..=x + dw)
                    .flat_map(|i| (y - 1..=y + dh).map(move |j| (i, j)))
                    .all(|(i, j)| {
                        i < 0 || j < 0 || i >= w || j >= h || !occupied[(j * w + i) as usize]
                    });
                if !clear {
                    continue;
                }
                for i in x..x + dw {
                    for j in y..y + dh {
                        occupied[(j * w + i) as usize] = true;
                    }
                }
                holes.push(rect(x as f32, y as f32, (x + dw) as f32, (y + dh) as f32));
            }
            if holes.is_empty() {
                continue;
            }
            cases += 1;

            let outer = rect(0.0, 0.0, w as f32, h as f32);
            let verts = flatten_rings(&outer, &holes);
            let tris = triangulate_with_holes(&outer, &holes)
                .unwrap_or_else(|e| panic!("{e} for outer {outer:?} holes {holes:?}"));
            assert_all_ccw(&verts, &tris);
            for v in 0..verts.len() as u32 {
                assert!(tris.iter().any(|t| t.contains(&v)), "vertex {v} unused");
            }
        }
        assert!(cases > 200, "only {cases} layouts had any openings");
    }

    #[test]
    fn no_holes_matches_the_simple_path() {
        let poly = l_shape();
        let with = triangulate_with_holes::<&[Vec2]>(&poly, &[]).unwrap();
        assert_eq!(with, triangulate(&poly));
    }

    #[test]
    fn flatten_rings_layout_is_outer_then_holes_in_order() {
        let outer = rect(0.0, 0.0, 10.0, 10.0);
        let holes = [rect(1.0, 1.0, 2.0, 2.0), rect(5.0, 5.0, 6.0, 7.0)];
        let flat = flatten_rings(&outer, &holes);
        assert_eq!(flat.len(), outer.len() + holes[0].len() + holes[1].len());
        assert_eq!(&flat[..outer.len()], outer.as_slice());
        assert_eq!(&flat[outer.len()..outer.len() + 4], holes[0].as_slice());
        assert_eq!(&flat[outer.len() + 4..], holes[1].as_slice());
    }
    #[test]
    fn input_that_bounds_no_region_is_rejected() {
        let outer = rect(0.0, 0.0, 10.0, 10.0);
        // Two holes overlapping each other.
        assert_eq!(
            triangulate_with_holes(
                &outer,
                &[rect(2.0, 2.0, 6.0, 6.0), rect(4.0, 4.0, 8.0, 8.0)]
            ),
            Err(TriangulationError::NotSimple)
        );
        // A hole straddling the outer ring.
        assert_eq!(
            triangulate_with_holes(&outer, &[rect(8.0, 4.0, 12.0, 6.0)]),
            Err(TriangulationError::NotSimple)
        );
        // A hole swallowed by another hole is not in the region at all, and is
        // named as such rather than being blamed on the rings in general.
        assert_eq!(
            triangulate_with_holes(
                &outer,
                &[rect(2.0, 2.0, 8.0, 8.0), rect(3.0, 3.0, 5.0, 5.0)]
            ),
            Err(TriangulationError::HoleNotInside(1))
        );
    }

    #[test]
    fn self_intersecting_outline_does_not_pass_as_partial_output() {
        // Non-zero enclosed area, so the degeneracy check cannot catch it: ear
        // clipping finds two plausible ears and then gives up. Without the area
        // postcondition this returns `Ok` with a wrong mesh.
        let bowtie = vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(4.0, 0.0),
            Vec2::new(4.0, 4.0),
            Vec2::new(2.0, -2.0),
            Vec2::new(0.0, 4.0),
        ];
        assert!(signed_area(&bowtie).abs() > 1.0);
        assert_eq!(
            triangulate_with_holes::<&[Vec2]>(&bowtie, &[]),
            Err(TriangulationError::NotSimple)
        );
        assert!(triangulate(&bowtie).is_empty());
    }
}
