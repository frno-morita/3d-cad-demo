//! Shared B-rep fixtures for this module's tests. Task `0.4`, test-only.
//!
//! Hand-writing a closed shell takes forty statements, so the tests for
//! [`topology`](super::topology) and [`validate`](super::validate) would
//! otherwise each grow their own copy. One prism builder serves the box, the
//! concave L-plan mass from the verification gate, a genus-1 prism with a
//! through hole, and a solid with a void.
//!
//! **Deliberately `#[cfg(test)]` and deliberately not an extrusion feature.**
//! The real `profile -> Solid` operation belongs in `kernel/ops/extrude.rs`,
//! which task `0.4` does not own, and it needs things this does not have — arc
//! profiles, a direction that is not `+Z`, a `FeatureId` from the history. What
//! is here is a fixture; treat the naming and winding conventions below as the
//! reference for that task, not the code.
//!
//! Conventions the builder assumes, and which the validator then checks
//! independently:
//!
//! - Ring 0 is the outer profile, wound **anticlockwise** seen from `+Z`; every
//!   other ring is a hole, wound **clockwise**. That single rule makes the caps'
//!   loop winding, the wall normals and the hole subtraction all come out right
//!   with no special case for holes.
//! - `FaceRole::Sweep { profile_edge }` numbers the *input* edges consecutively
//!   across all rings — an input-wire ordinal, never an output index (`0.3`).
//! - `CapEnd::Start` is the profile as drawn (here the bottom, since the sweep
//!   is `+Z`) and `CapEnd::End` the far end. They are **not** re-derived from
//!   which one has the larger `z`.

use super::carrier::{Curve, Surface};
use super::entity::{EdgeUse, Orientation};
use super::handle::{EdgeId, FaceId, LoopId, ShellId, SolidId, VertexId};
use super::id::{CapEnd, FaceRole, FeatureId, NameRole, PersistentName};
use super::topology::Topology;
use crate::kernel::geom::{Line3, Plane};
use crate::kernel::tol::Tolerance;
use glam::{DVec2, DVec3};

/// What [`add_prism`] built, so a test can assemble a shell itself — including
/// a deliberately broken one.
pub struct PrismParts {
    /// Lateral faces, in `profile_edge` order across all rings.
    pub walls: Vec<FaceId>,
    /// The cap at the profile as drawn (`CapEnd::Start`).
    pub start_cap: FaceId,
    /// The cap at the far end of the sweep (`CapEnd::End`).
    pub end_cap: FaceId,
    /// Every face: walls first, then both caps.
    pub faces: Vec<FaceId>,
    /// Vertices at the profile end, ring by ring.
    pub bottom: Vec<Vec<VertexId>>,
    /// Vertices at the far end, ring by ring.
    pub top: Vec<Vec<VertexId>>,
}

/// Build the faces of a prism over `rings`, swept from `z0` along `+Z` by
/// `height`, without assembling them into a shell.
///
/// `invert` flips every face's sense, which is how a **void** shell is built:
/// its normals must point away from the material, i.e. into the cavity.
pub fn add_prism(
    topo: &mut Topology,
    rings: &[&[DVec2]],
    z0: f64,
    height: f64,
    feature: u32,
    invert: bool,
) -> PrismParts {
    let tol = Tolerance::default();
    let feature = FeatureId::new(feature);
    let name = |role: NameRole| PersistentName::new(feature, role);
    let sense = |o: Orientation| if invert { o.reversed() } else { o };
    let wall = |ordinal: u32| FaceRole::Sweep {
        profile_edge: ordinal,
    };

    // Ordinals are assigned across rings in order, so a hole's edges continue
    // the outer profile's numbering rather than restarting.
    let mut first_ordinal = Vec::with_capacity(rings.len());
    let mut next = 0u32;
    for ring in rings {
        first_ordinal.push(next);
        next += ring.len() as u32;
    }

    let mut bottom: Vec<Vec<VertexId>> = Vec::new();
    let mut top: Vec<Vec<VertexId>> = Vec::new();
    let mut bottom_edges: Vec<Vec<EdgeId>> = Vec::new();
    let mut top_edges: Vec<Vec<EdgeId>> = Vec::new();
    let mut vertical_edges: Vec<Vec<EdgeId>> = Vec::new();

    for (r, ring) in rings.iter().enumerate() {
        let n = ring.len();
        let base = first_ordinal[r];
        let ordinal = |j: usize| base + j as u32;
        let previous = |j: usize| ordinal((j + n - 1) % n);

        let low: Vec<VertexId> = (0..n)
            .map(|j| {
                let role = NameRole::vertex(
                    wall(previous(j)),
                    wall(ordinal(j)),
                    FaceRole::Cap(CapEnd::Start),
                )
                .expect("three distinct generating faces");
                topo.add_vertex(DVec3::new(ring[j].x, ring[j].y, z0), name(role))
            })
            .collect();
        let high: Vec<VertexId> = (0..n)
            .map(|j| {
                let role = NameRole::vertex(
                    wall(previous(j)),
                    wall(ordinal(j)),
                    FaceRole::Cap(CapEnd::End),
                )
                .expect("three distinct generating faces");
                topo.add_vertex(DVec3::new(ring[j].x, ring[j].y, z0 + height), name(role))
            })
            .collect();

        let straight = |topo: &Topology, a: VertexId, b: VertexId| {
            Curve::Line(Line3::new(
                topo.vertex(a).expect("just inserted").point(),
                topo.vertex(b).expect("just inserted").point(),
            ))
        };

        let mut lows = Vec::with_capacity(n);
        let mut highs = Vec::with_capacity(n);
        let mut verticals = Vec::with_capacity(n);
        for j in 0..n {
            let k = (j + 1) % n;
            let role = NameRole::edge(wall(ordinal(j)), FaceRole::Cap(CapEnd::Start))
                .expect("distinct faces");
            let curve = straight(topo, low[j], low[k]);
            lows.push(
                topo.add_edge(low[j], low[k], curve, name(role))
                    .expect("live vertices"),
            );

            let role = NameRole::edge(wall(ordinal(j)), FaceRole::Cap(CapEnd::End))
                .expect("distinct faces");
            let curve = straight(topo, high[j], high[k]);
            highs.push(
                topo.add_edge(high[j], high[k], curve, name(role))
                    .expect("live vertices"),
            );

            let role = NameRole::edge(wall(previous(j)), wall(ordinal(j))).expect("distinct faces");
            let curve = straight(topo, low[j], high[j]);
            verticals.push(
                topo.add_edge(low[j], high[j], curve, name(role))
                    .expect("live vertices"),
            );
        }

        bottom.push(low);
        top.push(high);
        bottom_edges.push(lows);
        top_edges.push(highs);
        vertical_edges.push(verticals);
    }

    // Lateral faces. The loop runs bottom edge, up, top edge backwards, down —
    // anticlockwise about `direction x Z`, which is the outward normal for an
    // anticlockwise outer ring and, because the direction reverses with the
    // winding, also for a clockwise hole ring.
    let mut walls = Vec::new();
    for (r, ring) in rings.iter().enumerate() {
        let n = ring.len();
        for j in 0..n {
            let k = (j + 1) % n;
            let origin = topo.vertex(bottom[r][j]).expect("live").point();
            let along = topo.vertex(bottom[r][k]).expect("live").point() - origin;
            let surface = Surface::Plane(
                Plane::new(origin, along, DVec3::Z, &tol).expect("a wall has independent axes"),
            );
            let boundary = topo
                .add_loop(vec![
                    EdgeUse::new(bottom_edges[r][j], Orientation::Forward),
                    EdgeUse::new(vertical_edges[r][k], Orientation::Forward),
                    EdgeUse::new(top_edges[r][j], Orientation::Reversed),
                    EdgeUse::new(vertical_edges[r][j], Orientation::Reversed),
                ])
                .expect("live edges");
            let role = NameRole::Face(wall(first_ordinal[r] + j as u32));
            walls.push(
                topo.add_face(
                    surface,
                    sense(Orientation::Forward),
                    boundary,
                    vec![],
                    name(role),
                )
                .expect("live loop"),
            );
        }
    }

    // Caps. Both surfaces face `+Z`, so the start cap is the reversed one; its
    // loops still wind anticlockwise about the *surface* normal, which is what
    // keeps the hole rings subtracting.
    let cap_loops = |topo: &mut Topology, edges: &[Vec<EdgeId>]| -> Vec<LoopId> {
        edges
            .iter()
            .map(|ring| {
                topo.add_loop(
                    ring.iter()
                        .map(|&e| EdgeUse::new(e, Orientation::Forward))
                        .collect(),
                )
                .expect("live edges")
            })
            .collect()
    };

    let low_loops = cap_loops(topo, &bottom_edges);
    let start_cap = topo
        .add_face(
            Surface::Plane(
                Plane::new(DVec3::new(0.0, 0.0, z0), DVec3::X, DVec3::Y, &tol).expect("valid"),
            ),
            sense(Orientation::Reversed),
            low_loops[0],
            low_loops[1..].to_vec(),
            name(NameRole::Face(FaceRole::Cap(CapEnd::Start))),
        )
        .expect("live loops");

    let high_loops = cap_loops(topo, &top_edges);
    let end_cap = topo
        .add_face(
            Surface::Plane(
                Plane::new(DVec3::new(0.0, 0.0, z0 + height), DVec3::X, DVec3::Y, &tol)
                    .expect("valid"),
            ),
            sense(Orientation::Forward),
            high_loops[0],
            high_loops[1..].to_vec(),
            name(NameRole::Face(FaceRole::Cap(CapEnd::End))),
        )
        .expect("live loops");

    let mut faces = walls.clone();
    faces.push(start_cap);
    faces.push(end_cap);
    PrismParts {
        walls,
        start_cap,
        end_cap,
        faces,
        bottom,
        top,
    }
}

/// A closed prism over `profile` with `holes`, as a complete solid.
pub fn prism(profile: &[DVec2], holes: &[&[DVec2]], height: f64) -> (Topology, SolidId) {
    let mut topo = Topology::new();
    let mut rings: Vec<&[DVec2]> = vec![profile];
    rings.extend_from_slice(holes);
    let parts = add_prism(&mut topo, &rings, 0.0, height, 1, false);
    let shell = topo.add_shell(parts.faces).expect("live faces");
    let solid = topo
        .add_solid(
            shell,
            vec![],
            PersistentName::new(FeatureId::new(1), NameRole::Body),
        )
        .expect("live shell");
    (topo, solid)
}

/// An axis-aligned box with one corner at the origin.
pub fn box_solid(width: f64, depth: f64, height: f64) -> (Topology, SolidId) {
    prism(
        &rectangle(DVec2::ZERO, DVec2::new(width, depth)),
        &[],
        height,
    )
}

/// The anticlockwise rectangle from `min` to `max`.
pub fn rectangle(min: DVec2, max: DVec2) -> Vec<DVec2> {
    vec![min, DVec2::new(max.x, min.y), max, DVec2::new(min.x, max.y)]
}

/// The same rectangle wound clockwise — the winding a hole ring takes.
pub fn hole(min: DVec2, max: DVec2) -> Vec<DVec2> {
    let mut ring = rectangle(min, max);
    ring.reverse();
    ring
}

/// A 2 m box with a 1 m cubic void floating inside it: volume 8 - 1 = 7.
///
/// The void's faces are inverted, because a face normal points **away from
/// material** and the material here is outside the cavity.
pub fn box_with_void() -> (Topology, SolidId) {
    box_with_void_shifted(DVec2::ZERO)
}

/// The same box and void, with the void's ring moved by `shift` in XY.
///
/// Neither shell changes shape, so both still validate on their own and
/// `solid_volume` still answers `8 - 1 = 7` — for a body that, once the shift
/// carries the cavity out of the material, does not exist. That is the whole
/// point of the fixture: it is one translation away from
/// [`box_with_void`] and every *local* invariant survives it.
pub fn box_with_void_shifted(shift: DVec2) -> (Topology, SolidId) {
    let mut topo = Topology::new();
    let outer = rectangle(DVec2::ZERO, DVec2::splat(2.0));
    let inner = rectangle(DVec2::splat(0.5) + shift, DVec2::splat(1.5) + shift);

    let solid_parts = add_prism(&mut topo, &[&outer], 0.0, 2.0, 1, false);
    let void_parts = add_prism(&mut topo, &[&inner], 0.5, 1.0, 2, true);

    let outer_shell = topo.add_shell(solid_parts.faces).expect("live faces");
    let void_shell = topo.add_shell(void_parts.faces).expect("live faces");
    let solid = topo
        .add_solid(
            outer_shell,
            vec![void_shell],
            PersistentName::new(FeatureId::new(1), NameRole::Body),
        )
        .expect("live shells");
    (topo, solid)
}

/// A 3 m cubic box with two 1 m cubic voids, each placed with its low corner at
/// the given point — so the caller decides whether they are disjoint or
/// interpenetrating, which is the only difference between the two cases a
/// containment check has to tell apart.
///
/// Both voids are inverted, and the returned voids are in the order given.
pub fn box_with_two_voids(first: DVec3, second: DVec3) -> (Topology, SolidId) {
    let mut topo = Topology::new();
    let parts = add_prism(
        &mut topo,
        &[&rectangle(DVec2::ZERO, DVec2::splat(3.0))],
        0.0,
        3.0,
        1,
        false,
    );
    let outer_shell = topo.add_shell(parts.faces).expect("live faces");

    let voids: Vec<ShellId> = [first, second]
        .into_iter()
        .enumerate()
        .map(|(index, corner)| {
            let ring = rectangle(corner.truncate(), corner.truncate() + DVec2::ONE);
            let cavity = add_prism(&mut topo, &[&ring], corner.z, 1.0, index as u32 + 2, true);
            topo.add_shell(cavity.faces).expect("live faces")
        })
        .collect();

    let solid = topo
        .add_solid(
            outer_shell,
            voids,
            PersistentName::new(FeatureId::new(1), NameRole::Body),
        )
        .expect("live shells");
    (topo, solid)
}

/// A square prism with a square hole through it — genus 1, and the fixture that
/// exercises inner loops on a cap.
pub fn holed_prism() -> (Topology, SolidId) {
    let outer = rectangle(DVec2::ZERO, DVec2::splat(4.0));
    let inner = hole(DVec2::splat(1.0), DVec2::splat(3.0));
    prism(&outer, &[&inner], 2.0)
}

/// The outer shell of a solid, for tests that work at shell level.
pub fn outer_shell(topo: &Topology, solid: SolidId) -> ShellId {
    topo.solid(solid).expect("live solid").outer()
}

/// A standalone unit square loop in the XY plane, with no face around it.
pub fn unit_square() -> (Topology, LoopId) {
    let mut topo = Topology::new();
    let name = PersistentName::new(FeatureId::new(1), NameRole::Body);
    let corners = rectangle(DVec2::ZERO, DVec2::ONE);
    let vertices: Vec<VertexId> = corners
        .iter()
        .map(|p| topo.add_vertex(DVec3::new(p.x, p.y, 0.0), name))
        .collect();
    let uses: Vec<EdgeUse> = (0..4)
        .map(|j| {
            let k = (j + 1) % 4;
            let curve = Curve::Line(Line3::new(
                topo.vertex(vertices[j]).expect("live").point(),
                topo.vertex(vertices[k]).expect("live").point(),
            ));
            let edge = topo
                .add_edge(vertices[j], vertices[k], curve, name)
                .expect("live vertices");
            EdgeUse::new(edge, Orientation::Forward)
        })
        .collect();
    let boundary = topo.add_loop(uses).expect("live edges");
    (topo, boundary)
}
