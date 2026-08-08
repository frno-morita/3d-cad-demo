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
//!
//! # Building away from the world origin
//!
//! Every solid builder takes a [`Placement`], because *where* a fixture sits is
//! a load-bearing test axis and not a decoration: `0.4h` measured a 1 mm cube at
//! 9999.9 m coming back as **-8.85e-5 m³** against a truth of 1e-9 — eight
//! orders too large and the wrong **sign**, which
//! [`validate`](super::validate) duly reported as an inverted shell for a
//! correctly wound solid. Before `0.4i` no fixture here could build that solid,
//! so both `topology.rs` and `validate.rs` grew local copies of the idea.
//!
//! **Two traps make a far-from-origin fixture silently vacuous rather than
//! merely weak.** Both were measured on 2026-08-07, so they read as warnings
//! rather than preferences, and each is restated where it is made:
//!
//! 1. **An exactly representable base defeats the test** — see
//!    [`Placement::far_corner`]. At 9000.0 m the corners are integers, every
//!    cross product lands well inside f64's 53 bits, the sum is exact, and the
//!    fixture passes against the *broken* implementation.
//! 2. **The feature must be small next to the distance**, not merely far from
//!    the origin — see [`box_with_cavity`]. A 2 m box with a 1 m void at such a
//!    base is also exact, by luck of the bit patterns.
//!
//! `fixture_placement_is_not_exact` below pins the first, so a later edit that
//! rounds the base off cannot quietly turn every far-from-origin test in the
//! kernel into a tautology.

use super::carrier::{Curve, Surface};
use super::entity::{EdgeUse, Orientation};
use super::handle::{EdgeId, FaceId, LoopId, ShellId, SolidId, VertexId};
use super::id::{CapEnd, FaceRole, FeatureId, NameRole, PersistentName};
use super::topology::Topology;
use crate::kernel::geom::{Line3, Plane};
use crate::kernel::tol::Tolerance;
use glam::{DVec2, DVec3};

/// Where a fixture is built.
///
/// A translation in model space, and deliberately an **opaque type** rather than
/// a bare `DVec3` (**D12**). The extension it leaves room for is named in this
/// module's own header: [`add_prism`] sweeps along `+Z` and caps on `X`/`Y` by
/// construction, and the real `profile -> Solid` operation in
/// `kernel/ops/extrude.rs` "needs a direction that is not `+Z`". The day a
/// fixture wants one, the rotation lands as a constructor here and a transformed
/// axis inside [`add_prism`] — additively, leaving every call site in
/// `topology.rs` and `validate.rs` alone. A `DVec3` parameter would instead make
/// that a signature change across files no single task owns, which is the exact
/// shape of the problem `0.4i` exists to end.
///
/// It is **not** `model::Element`'s placement, which is a full `DAffine3`: a
/// fixture that promised rotation and silently ignored it would be worse than
/// one that does not offer it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    at: DVec3,
}

impl Placement {
    /// The world origin — where every fixture sat before `0.4i`.
    pub const ORIGIN: Placement = Placement { at: DVec3::ZERO };

    /// A fixture translated by `at`.
    pub fn at(at: DVec3) -> Placement {
        Placement { at }
    }

    /// The far corner of the ±1e4 m model range for a body of size `extent`,
    /// placed so the whole body stays inside it.
    ///
    /// **9999.9, and deliberately not a round 9000** (trap 1, measured
    /// 2026-08-07 while writing `0.4h`'s tests). A base that is exactly
    /// representable in binary makes the entire sum exact and the test blind to
    /// the thing it is named for: with corners at 9000, 9001, … every cross
    /// product is an integer well inside f64's 53 bits, so a world-origin fan
    /// passes such a fixture completely unchanged. 9999.9 has no exact binary
    /// form — the ordinary case, and the one worth testing.
    pub fn far_corner(extent: DVec3) -> Placement {
        Placement::at(DVec3::splat(9999.9) - extent)
    }

    /// The translation, for a caller that needs the number itself — a bound in
    /// an assertion message, or the far corner of the body it just placed.
    pub fn translation(self) -> DVec3 {
        self.at
    }

    /// `point` placed.
    pub fn point(self, point: DVec3) -> DVec3 {
        point + self.at
    }

    /// A profile ring placed: the XY translation applied to every corner.
    ///
    /// The `Z` component rides on the sweep's `z0` instead, since [`add_prism`]
    /// takes the profile in 2D — which is why this is a translation and not yet
    /// a transform.
    pub fn ring(self, ring: &[DVec2]) -> Vec<DVec2> {
        ring.iter()
            .map(|corner| *corner + self.at.truncate())
            .collect()
    }
}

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

/// A closed prism over `profile` with `holes`, as a complete solid at the world
/// origin.
pub fn prism(profile: &[DVec2], holes: &[&[DVec2]], height: f64) -> (Topology, SolidId) {
    prism_placed(Placement::ORIGIN, profile, holes, height)
}

/// The same prism, built at `at`: the footprint translated in XY and the sweep
/// starting at the placement's `z`.
///
/// The shape does not change, only where it sits — so every closed-form volume,
/// winding and containment answer is the same number, and any *difference* a
/// test measures is the floating-point loss the placement was chosen to expose.
/// See this module's header for the two traps in choosing one.
pub fn prism_placed(
    at: Placement,
    profile: &[DVec2],
    holes: &[&[DVec2]],
    height: f64,
) -> (Topology, SolidId) {
    let rings: Vec<Vec<DVec2>> = std::iter::once(at.ring(profile))
        .chain(holes.iter().map(|ring| at.ring(ring)))
        .collect();
    let borrowed: Vec<&[DVec2]> = rings.iter().map(Vec::as_slice).collect();

    let mut topo = Topology::new();
    let parts = add_prism(&mut topo, &borrowed, at.translation().z, height, 1, false);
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
    block_with_cavity(Placement::ORIGIN, 2.0, 1.0, shift)
}

/// A `block` m cube with a centred `cavity` m cubic void, built at `at`: the
/// fixture for anything that has to stay right when a **small feature** sits
/// **far from the origin**.
///
/// **Make the cavity small next to the placement's distance, not merely far
/// away** (trap 2, measured 2026-08-07 by `0.4h`). A 2 m box with a 1 m void at
/// 9999.9 m is exact by luck of the bit patterns and passes against the broken
/// world-origin fan; `0.4h`'s cavity is 1 mm in a 2 m block for that reason. The
/// block itself is large enough to survive either way, which is the point — a
/// solid is a **sum of shells each fanned about its own first corner**, so this
/// fixture is what tells a per-shell origin apart from one origin shared across
/// the solid, where the cavity would still be measured from 2 m away.
///
/// The void's faces are inverted, so it encloses negative volume and
/// `solid_volume` answers `block³ - cavity³` as a plain sum.
pub fn box_with_cavity(at: Placement, block: f64, cavity: f64) -> (Topology, SolidId) {
    block_with_cavity(at, block, cavity, DVec2::ZERO)
}

/// The shared body of [`box_with_void_shifted`] and [`box_with_cavity`]: a
/// centred cubic void in a cubic block, with `shift` moving the void off centre
/// in XY and `at` moving both.
///
/// One builder rather than two, because the pair differ only in which freedom
/// their test needs: `box_with_void_shifted` walks the void out through a wall
/// where every *local* invariant survives, and `box_with_cavity` shrinks it
/// until only a shell-local origin can measure it.
fn block_with_cavity(at: Placement, block: f64, cavity: f64, shift: DVec2) -> (Topology, SolidId) {
    let margin = (block - cavity) / 2.0;
    let low = DVec2::splat(margin) + shift;
    let outer = at.ring(&rectangle(DVec2::ZERO, DVec2::splat(block)));
    let inner = at.ring(&rectangle(low, low + DVec2::splat(cavity)));

    let mut topo = Topology::new();
    let base = at.translation().z;
    let solid_parts = add_prism(&mut topo, &[&outer], base, block, 1, false);
    let void_parts = add_prism(&mut topo, &[&inner], base + margin, cavity, 2, true);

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

/// A `block` m cube with a **full-height shaft**: a void spanning the block's
/// own base and top planes, its `shaft` m square footprint placed with its low
/// corner at `corner` in the block's own XY frame, both built at `at`.
///
/// The fixture for a containment check that must not read *undetermined* as
/// *innocent* (`0.4j`). Because the shaft runs the whole height, **every one of
/// its eight corners lies on one of the block's cap planes** — so a predicate
/// that refuses near a face's unbounded surface refuses all eight, and the two
/// cases below arrive at the caller as one answer:
///
/// - `corner` outside the block's footprint: a body whose cavity is not in it.
///   Every shell is still sound, `solid_volume` still answers `block³ - shaft²
///   * block`, and only [`Defect::ShellNotContained`] can say otherwise.
/// - `corner` flush against a wall: a legitimate shaft, which must stay silent.
///   Its corners are then on a *wall* plane as well, and on that face's trimmed
///   boundary, where refusing is the correct answer and this fixture is the
///   regression guard for it.
///
/// [`Defect::ShellNotContained`]: super::validate::Defect::ShellNotContained
pub fn block_with_shaft(
    at: Placement,
    block: f64,
    shaft: f64,
    corner: DVec2,
) -> (Topology, SolidId) {
    let outer = at.ring(&rectangle(DVec2::ZERO, DVec2::splat(block)));
    let inner = at.ring(&rectangle(corner, corner + DVec2::splat(shaft)));

    let mut topo = Topology::new();
    let base = at.translation().z;
    let block_parts = add_prism(&mut topo, &[&outer], base, block, 1, false);
    let shaft_parts = add_prism(&mut topo, &[&inner], base, block, 2, true);

    let outer_shell = topo.add_shell(block_parts.faces).expect("live faces");
    let shaft_shell = topo.add_shell(shaft_parts.faces).expect("live faces");
    let solid = topo
        .add_solid(
            outer_shell,
            vec![shaft_shell],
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

/// Tests **of the fixtures**, which exist because a fixture that fails to do its
/// job does not fail — it makes every test written against it pass.
#[cfg(test)]
mod tests {
    use super::*;

    /// Trap 1, as an assertion rather than a comment: the placement the kernel's
    /// far-from-origin tests use must actually **lose bits**, or every one of
    /// them is a tautology.
    ///
    /// Measured 2026-08-07 (`0.4h`): placed at a round 9000 m with integer
    /// corners, the pre-`0.4h` world-origin volume fan — the defect those tests
    /// exist to catch — passes unchanged, because every coordinate, difference
    /// and cross product is exact. The counter-example is asserted below beside
    /// the real thing, so the two cannot drift apart.
    #[test]
    fn fixture_placement_is_not_exact() {
        let extent = DVec3::splat(1e-3);
        let at = Placement::far_corner(extent);
        let base = at.translation();

        assert!(
            base.max_element() + extent.max_element() <= 1e4,
            "the whole body must stay inside the ±1e4 m model range, not straddle it: {base}"
        );

        // A millimetre corner out there does not survive the addition: one ulp
        // at 9999.9 m is 2^-39 ≈ 1.8e-12 m, and 1e-3 is not a multiple of it.
        let corner = at.point(DVec3::new(1e-3, 0.0, 0.0));
        assert_ne!(
            corner.x - base.x,
            1e-3,
            "a placement that round-trips exactly tests nothing"
        );

        // And the trap itself: an exactly representable base with integer
        // corners keeps every bit, so a fixture placed there is far from the
        // origin and still measures nothing.
        let round = Placement::at(DVec3::splat(9000.0));
        assert_eq!(
            round.point(DVec3::X).x - 9000.0,
            1.0,
            "9000 + 1 is exact — which is why far_corner does not use it"
        );
    }

    /// A placement that quietly did nothing would leave every far-from-origin
    /// test green and vacuous, so the corners are checked to have moved, and to
    /// have moved by the translation and nothing else: the solid out there is
    /// the same shape, which is what makes its closed-form volume comparable.
    #[test]
    fn a_placement_moves_every_corner_and_only_translates() {
        let at = Placement::far_corner(DVec3::ONE);
        let square = rectangle(DVec2::ZERO, DVec2::ONE);
        let (here, unplaced) = prism(&square, &[], 1.0);
        let (there, placed) = prism_placed(at, &square, &[], 1.0);

        let corners = |topo: &Topology, solid: SolidId| -> Vec<DVec3> {
            topo.shell_vertices(outer_shell(topo, solid))
                .expect("live shell")
                .into_iter()
                .map(|v| topo.vertex(v).expect("live").point())
                .collect()
        };
        let (before, after) = (corners(&here, unplaced), corners(&there, placed));

        assert_eq!(before.len(), 8, "a unit cube has eight corners");
        assert_eq!(after.len(), before.len());
        for (from, to) in before.iter().zip(&after) {
            assert!(
                (*to - at.point(*from)).length() <= 1e-9,
                "corner {from} placed to {to}, expected {}",
                at.point(*from)
            );
            assert!(
                from.distance(*to) > 1.0,
                "corner {from} did not move: the placement was ignored"
            );
        }
    }

    /// The shaft's whole job is that **every one of its corners lies on a cap
    /// plane of the block**, which is what makes a containment test that refuses
    /// near an unbounded surface refuse all eight probes.
    ///
    /// A later edit that shortened the shaft, or started it above the base,
    /// would leave `validate.rs`'s `0.4j` test green and testing an ordinary
    /// floating void — so the property is asserted here rather than assumed from
    /// the two `block` arguments being the same variable.
    #[test]
    fn the_shaft_spans_both_cap_planes_of_its_block() {
        let at = Placement::far_corner(DVec3::new(3.5, 2.0, 2.0));
        let (topo, solid) = block_with_shaft(at, 2.0, 0.5, DVec2::new(3.0, 0.5));
        let (base, top) = (at.translation().z, at.translation().z + 2.0);

        let shaft = topo.solid(solid).expect("live solid").voids()[0];
        let corners: Vec<DVec3> = topo
            .shell_vertices(shaft)
            .expect("live shell")
            .into_iter()
            .map(|v| topo.vertex(v).expect("live").point())
            .collect();

        assert_eq!(corners.len(), 8, "a square shaft has eight corners");
        for corner in corners {
            assert!(
                corner.z == base || corner.z == top,
                "corner {corner} is on neither cap plane ({base}, {top}): \
                 the fixture no longer spans the block"
            );
        }
    }

    /// The shared cavity builder is the old fixture generalised, not a second
    /// one that happens to agree: at the origin with a 2 m block and a 1 m void
    /// it must reproduce [`box_with_void`] entity for entity, names and slot
    /// order included — which is what lets `validate.rs` and `name_index.rs`
    /// keep asserting against it.
    #[test]
    fn the_cavity_builder_reproduces_the_original_fixture() {
        let (original, _) = box_with_void();
        let (generalised, _) = box_with_cavity(Placement::ORIGIN, 2.0, 1.0);
        assert_eq!(original, generalised);
    }
}
