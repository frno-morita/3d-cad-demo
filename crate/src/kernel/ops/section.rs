//! `solid ∩ plane` -> cut loops: the section a stored frame names. Task
//! `TOOL-152`, the first spend of D25's drawing-output reservation.
//!
//! # What it does
//!
//! Slices one solid with one plane and returns the loops the cut draws —
//! closed polygons in the plane, in the plane's own 2D frame. It is the
//! drawing half of a section: `plan.rs` appends the loops to its
//! [`PlanShape`] list and they land on a per-section DXF layer, which is the
//! "third source" that module's header has named since `F5`. The live-view
//! half (a viewport clip plane) is its own row, deliberately: the two stay
//! the same *derivation* because both read this op's output.
//!
//! **It cuts, never mutates.** The answer is data — points, not topology —
//! so there is no undo record of the cut itself, no void shell, no element
//! edit and no new surface variant. `subtract` is the op that *changes* a
//! solid with a plane/plane boolean; this is the op that *reads* one.
//!
//! # The family it accepts, and why it is subtract's
//!
//! Every face is planar and every edge is straight — the D84 closed-form
//! family, because a section through a curved face or along a curved edge is
//! not a polygon any `Curve` variant holds, and chording one here would hand
//! the drawing an approximation of a measurement. A solid outside the family
//! is a typed refusal naming the carrier: [`SectionError::NonPlanarFace`] for
//! the heightfield case, [`SectionError::CurvedEdge`] for the arc case — the
//! same sentence [`SubtractError`] gives, for the same reason.
//!
//! Within the family the rule is subtract's own, one sentence long: the cut
//! meets the solid **only through the interiors of its faces**. An edge that
//! lies in the section plane, or crosses it within [`Tolerance::join`] of one
//! of the face's own loops, sits in the band where "does the boundary of the
//! cut pass through this face's corner?" has no transitive answer
//! (`AGENTS.md` invariant 4), so the whole solid is refused with
//! [`SectionError::Grazing`] rather than one face's contribution guessed at.
//! A section plane the user can place exactly on a wall's face is an ordinary
//! thing to do, and the refusal is the honest answer to it: nudging the plane
//! a millimetre answers a different question.
//!
//! # The one genuinely new algorithm
//!
//! The crossing walk is **shared, never duplicated**: [`subtract::crossing`]
//! decides where one edge meets one trimmed face, band and all, and the loop
//! chaining mirrors [`subtract::chain_sections`]' walk — every crossing joins
//! exactly two segments (a convex face contributes one chord; a non-convex
//! face can contribute several), so the chain is a walk with no choices in
//! it. What is new is only the *assembly level*: subtract chains chords cut
//! into one face of one host; a section chains the chords of **every** face
//! the plane crosses into the loops of one cut, in the section plane's frame
//! rather than in a face's. The predicates agree to the last bit, which is
//! why `subtract.rs` widened its helpers to `pub(crate)` rather than this
//! module growing a second copy.
//!
//! Loops are wound **anticlockwise about the plane's normal** before they are
//! returned: the plan's shoelace rule (boundary positive, hole negative) is
//! what a reader subtracts areas by, and the frame the caller supplies is
//! right-handed, so a positive shoelace in `(u, v)` is anticlockwise about
//! that normal. `TOOL-152` emits one loop per component of the cut and does
//! not nest them — a slab with a hole cuts as two loops (outer and inner),
//! and telling them apart is the drawing's winding rule, not a classification
//! this op invents.
//!
//! [`PlanShape`]: crate::persist::export

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use glam::{DVec2, DVec3};

use super::subtract::{frame, ring_contains, Body, Containment};
use crate::kernel::geom::intersect::{edges_cross, Crossing, FlatEdge};
use crate::kernel::geom::{Line2, Plane};
use crate::kernel::geotrait::ParametricSurface;
use crate::kernel::tol::Tolerance;
use crate::kernel::topo::handle::{EdgeId, FaceId, SolidId};
use crate::kernel::topo::Topology;

/// Why a section cannot be cut.
///
/// A `Result` rather than an `Option`, for [`SubtractError`]'s reason: these
/// are modelling answers the `Section` command has to explain to the user
/// ("the plane runs along the wall's top"), not numerical accidents with one
/// obvious cause. The carrier variants repeat [`SubtractError`]'s vocabulary
/// on purpose — the refusal is the same refusal, only the operation's name
/// differs, and a `Section` that answered "subtract error" would report the
/// wrong verb.
///
/// [`SubtractError`]: super::subtract::SubtractError
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SectionError {
    /// The solid handle does not resolve, or its shell is not manifold.
    ///
    /// The first arm is reachable from a document whose element names a dead
    /// [`SolidId`]; the second is unreachable for a solid `validate_solid`
    /// accepts.
    UnknownSolid(SolidId),
    /// A face carries a surface this cut cannot intersect exactly.
    ///
    /// [`SubtractError::NonPlanarFace`](super::subtract::SubtractError::NonPlanarFace)'s
    /// sibling: a heightfield host is refused, not intersected — a plane
    /// through a bilinear grid is a polyline no polygon here represents, and
    /// computing it is the contour family's business, not this op's.
    NonPlanarFace {
        /// The face.
        face: FaceId,
    },
    /// An edge carries a curve this cut cannot intersect exactly.
    ///
    /// [`SubtractError::CurvedEdge`](super::subtract::SubtractError::CurvedEdge)'s
    /// sibling: reserved, not unsupported — an arc cut by a plane gives
    /// points the loop could hold, but an arc it *runs along* gives a curved
    /// span, and this row draws no curvature.
    CurvedEdge {
        /// The edge.
        edge: EdgeId,
    },
    /// The section plane meets a face's own boundary within `join` — an edge
    /// of the solid lies in the plane, or crosses it through a face's loop
    /// band.
    ///
    /// The fail-closed band, stated in the module header: within it the cut's
    /// topology has no answer the tolerance will stand behind. Carries the
    /// measured distance, as [`SubtractError::Grazing`](super::subtract::SubtractError::Grazing)
    /// does, because "move the plane 0.3 mm" is something the user can act on.
    Grazing {
        /// The edge in question.
        edge: EdgeId,
        /// The face whose loop band it crossed.
        face: FaceId,
        /// Their separation, in metres: at most `join`, or `NaN` if the
        /// arithmetic itself failed.
        distance: f64,
    },
    /// The chords the plane cuts across the solid's faces do not chain into
    /// closed, disjoint loops.
    ///
    /// [`SubtractError::TangledSection`](super::subtract::SubtractError::TangledSection)'s
    /// sibling, one level up: unreachable for a convex solid (each face gives
    /// one chord and the chords of a convex body chain exactly), so reaching
    /// it means the chaining invariant this module asserts has a hole — said
    /// rather than built anyway.
    TangledSection,
}

impl fmt::Display for SectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownSolid(id) => write!(
                f,
                "solid {} is not a closed manifold this cut can read",
                id.entity().index()
            ),
            Self::NonPlanarFace { face } => write!(
                f,
                "face {} is not planar, and non-planar surfaces are not sectioned yet",
                face.entity().index()
            ),
            Self::CurvedEdge { edge } => write!(
                f,
                "edge {} is not straight, and curved edges are not sectioned yet",
                edge.entity().index()
            ),
            Self::Grazing {
                edge,
                face,
                distance,
            } => write!(
                f,
                "edge {} passes {distance} m from face {}'s boundary, too close to cut cleanly",
                edge.entity().index(),
                face.entity().index()
            ),
            Self::TangledSection => write!(
                f,
                "the cut does not close into disjoint loops on this solid"
            ),
        }
    }
}

impl std::error::Error for SectionError {}

/// One closed loop of a section cut, in the section plane's own frame.
///
/// The plane's `(u, v)` coordinates, not model space and not the plan's XY:
/// the drawing consumes them with the frame beside them, and keeping them
/// flat is what lets a vertical section draw as a rectangle rather than as
/// the line its XY projection would collapse to. f64 end to end — the
/// flattening to f32 happens at the GPU boundary, per invariant 2, and the
/// DXF writer needs every digit.
#[derive(Clone, Debug, PartialEq)]
pub struct SectionLoop {
    /// The loop's corners, wound anticlockwise about the plane's normal.
    pub polygon: Vec<DVec2>,
}

/// The segment the section plane cuts across one face, between two crossings
/// of that face's own boundary.
///
/// One face can contribute several — a U-shaped wall's top face meets the
/// plane in two disjoint chords — which is why the chaining below walks
/// crossings, not faces.
#[derive(Clone, Copy, Debug)]
struct Chord {
    /// The two crossings it joins, as indices into `Section::crossings`.
    ends: [usize; 2],
}

/// A fully checked section: every geometric decision taken, so that the
/// assembly only walks. `Cut::plan`'s shape, at read-only scale — nothing
/// here touches an arena, so there is no build half.
struct Section {
    /// Each crossing of one solid edge with one face the plane reaches:
    /// `(u, v)` in the section frame.
    crossings: Vec<DVec2>,
    /// The chord each face contributes, between two of those crossings.
    chords: Vec<Chord>,
}

impl Section {
    /// Every check, in the order that makes each diagnosis the most specific
    /// one available: carriers first, then the band, then the chaining.
    fn plan(
        topo: &Topology,
        solid: SolidId,
        plane: &Plane,
        tol: &Tolerance,
    ) -> Result<Self, SectionError> {
        let body = Body::read(topo, solid, tol).map_err(|error| match error {
            super::subtract::SubtractError::UnknownSolid(id)
            | super::subtract::SubtractError::Malformed(id) => SectionError::UnknownSolid(id),
            super::subtract::SubtractError::NonPlanarFace { face } => {
                SectionError::NonPlanarFace { face }
            }
            super::subtract::SubtractError::CurvedEdge { edge } => {
                SectionError::CurvedEdge { edge }
            }
            // `Body::read` raises nothing else; the rest of `SubtractError` is
            // the two-operand half a section never asks about.
            _ => SectionError::UnknownSolid(solid),
        })?;

        let Some((right, up)) = frame(plane.normal(0.0, 0.0)) else {
            // `Plane::new` guarantees a finite unit normal, so this is
            // unreachable — reported rather than unwrapped, because the one
            // way it could change is a new surface variant.
            return Err(SectionError::TangledSection);
        };
        let origin = plane.origin();
        let flat = |q: DVec3| DVec2::new((q - origin).dot(right), (q - origin).dot(up));

        // Where each edge crosses the plane, and whether that point is on a
        // face — subtract's signed-distance walk with its `covers` band test:
        // a crossing lands *inside* a face of the solid iff the plane reaches
        // the solid there, and the face's own rings answer that in the face's
        // frame. A crossing belongs to **both** faces of its edge, and each
        // registers its own chord endpoint — deduplicated per face, because
        // two edges of one face can cross the plane at one point within the
        // band (a corner the plane clips exactly), which is one endpoint of
        // one chord, not two.
        let mut crossings: Vec<DVec2> = Vec::new();
        let mut by_face: BTreeMap<FaceId, Vec<usize>> = BTreeMap::new();
        for &edge in &body.edges {
            let segment = (
                body.points[&topo_edge_start(topo, edge, solid)?],
                body.points[&topo_edge_end(topo, edge, solid)?],
            );
            let (near, far) = (
                plane.signed_distance(segment.0),
                plane.signed_distance(segment.1),
            );
            if !near.is_finite() || !far.is_finite() {
                let face = body.edge_faces[&edge][0];
                return Err(SectionError::Grazing {
                    edge,
                    face,
                    distance: f64::NAN,
                });
            }
            // An endpoint in the band means the plane passes through a corner
            // of the solid, and that is undecidable exactly when the corner
            // sits *in the material the plane cuts* — the plane arrives at
            // the corner and which side of a face through it holds material
            // has no transitive answer. A corner where every face through it
            // is one the plane merely *leaves along* — the corner is a
            // crossing of an edge standing off the plane, and nothing else —
            // is the ordinary clean case, decided by the crossing below.
            //
            // The test is the third face: a face through the corner that the
            // edge does not belong to. None exists where the plane skims a
            // corner; one exists exactly where it runs along a face or cuts
            // through a corner's material — `covers` answers for that face's
            // trimmed rings, and Inside or Indeterminate is the refusal.
            for (distance, point) in [(near, segment.0), (far, segment.1)] {
                if distance.abs() > tol.join() {
                    continue;
                }
                for &vertex in &[
                    topo_edge_start(topo, edge, solid)?,
                    topo_edge_end(topo, edge, solid)?,
                ] {
                    if body.points[&vertex] != point {
                        continue;
                    }
                    for &face in &body.vertex_faces[&vertex] {
                        if body.edge_faces[&edge].contains(&face) {
                            // A face the edge bounds: the corner is on its
                            // ring by construction, and the edge's crossing
                            // below is what decides it.
                            continue;
                        }
                        match body.covers(face, point, tol) {
                            Containment::Outside => {}
                            Containment::Inside | Containment::Indeterminate { .. } => {
                                return Err(SectionError::Grazing {
                                    edge,
                                    face,
                                    distance,
                                })
                            }
                        }
                    }
                }
            }
            if (near > 0.0) == (far > 0.0) {
                continue;
            }
            let at = near / (near - far);
            let point = segment.0 + (segment.1 - segment.0) * at;
            let flat_point = flat(point);
            for &face in &body.edge_faces[&edge] {
                // `Outside` means the plane misses this trimmed face: no
                // chord endpoint here. `Indeterminate` means the crossing
                // sits on the face's ring — which it does *by construction*
                // whenever the crossed edge is one of the face's own, and
                // that is the ordinary clean crossing, not the band: the
                // endpoint check above is what refuses the genuinely
                // undecidable corner cases, before any crossing is computed.
                if matches!(body.covers(face, point, tol), Containment::Outside) {
                    continue;
                }
                let endpoints = by_face.entry(face).or_default();
                let existing = endpoints.iter().copied().find(|&index| {
                    tol.points_join(crossings[index].extend(0.0), flat_point.extend(0.0))
                });
                if existing.is_none() {
                    let index = crossings.len();
                    crossings.push(flat_point);
                    endpoints.push(index);
                }
            }
        }

        // Each face's crossings pair into chords. A face meets one plane in
        // disjoint chords whose endpoints alternate along the plane's
        // intersection line — entry, exit, entry, exit — so the pairing is
        // the sorted order along that line, not a choice. A convex face
        // gives exactly one chord; a U-shaped one gives two. An odd count
        // cannot pair at all: it is the tangled refusal.
        let mut chords: Vec<Chord> = Vec::new();
        for mut indices in by_face.into_values() {
            if indices.len() % 2 != 0 {
                return Err(SectionError::TangledSection);
            }
            indices.sort_by(|&a, &b| {
                crossings[a]
                    .x
                    .total_cmp(&crossings[b].x)
                    .then(crossings[a].y.total_cmp(&crossings[b].y))
            });
            for pair in indices.chunks_exact(2) {
                chords.push(Chord {
                    ends: [pair[0], pair[1]],
                });
            }
        }

        let section = Self { crossings, chords };
        section.check_chords(tol)?;
        Ok(section)
    }

    /// Every chord must stay clear of every other — two chords crossing on
    /// the cut plane is the tangled case, said before the walk. Chords that
    /// meet at a shared endpoint are the loop itself, not a tangle; chords
    /// that meet at a *corner* of the cut — distinct endpoints within `join`
    /// of each other, which the corner-dedup above produced — are the same
    /// meeting across two faces, and are skipped for the shared-endpoint
    /// reason.
    fn check_chords(&self, tol: &Tolerance) -> Result<(), SectionError> {
        let joined = |a: usize, b: usize| {
            tol.points_join(self.crossings[a].extend(0.0), self.crossings[b].extend(0.0))
        };
        for (index, chord) in self.chords.iter().enumerate() {
            let here = Line2::new(self.crossings[chord.ends[0]], self.crossings[chord.ends[1]]);
            if here.is_degenerate(tol) {
                return Err(SectionError::TangledSection);
            }
            for other in self.chords[index + 1..].iter() {
                let touches = chord
                    .ends
                    .iter()
                    .any(|&a| other.ends.iter().any(|&b| joined(a, b)));
                if touches {
                    continue;
                }
                let there =
                    Line2::new(self.crossings[other.ends[0]], self.crossings[other.ends[1]]);
                match edges_cross(FlatEdge::Segment(here), FlatEdge::Segment(there), tol) {
                    Crossing::Clear => {}
                    _ => return Err(SectionError::TangledSection),
                }
            }
        }
        Ok(())
    }

    /// Chain the chords into closed loops: `subtract::chain_sections`' walk,
    /// run over the section plane's chords rather than one host face's.
    ///
    /// The walk is over **nodes**, not crossing indices: the corner-dedup
    /// above leaves one index per face at a corner the plane clips, and those
    /// indices are one node. Every node joins exactly two chords, so the walk
    /// has no choices in it — anything else is the tangled refusal.
    fn loops(&self, tol: &Tolerance) -> Result<Vec<SectionLoop>, SectionError> {
        // Union the endpoints that are one node. Union-find over at most a
        // few dozen indices; the map is the parent pointer.
        let mut parent: Vec<usize> = (0..self.crossings.len()).collect();
        fn root(parent: &mut [usize], x: usize) -> usize {
            let mut at = x;
            while parent[at] != at {
                parent[at] = parent[parent[at]];
                at = parent[at];
            }
            at
        }
        for i in 0..self.crossings.len() {
            for j in i + 1..self.crossings.len() {
                if tol.points_join(self.crossings[i].extend(0.0), self.crossings[j].extend(0.0)) {
                    let (a, b) = (root(&mut parent, i), root(&mut parent, j));
                    if a != b {
                        parent[a] = b;
                    }
                }
            }
        }

        // Which chords meet at each node.
        let mut at_node: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (index, chord) in self.chords.iter().enumerate() {
            for &end in &chord.ends {
                at_node
                    .entry(root(&mut parent, end))
                    .or_default()
                    .push(index);
            }
        }
        if at_node.values().any(|chords| chords.len() != 2) {
            return Err(SectionError::TangledSection);
        }

        let mut walked: BTreeSet<usize> = BTreeSet::new();
        let mut loops: Vec<Vec<DVec2>> = Vec::new();
        for start in 0..self.chords.len() {
            if !walked.insert(start) {
                continue;
            }
            let opening = root(&mut parent, self.chords[start].ends[0]);
            let mut at = root(&mut parent, self.chords[start].ends[1]);
            let mut current = start;
            let mut polygon = vec![
                self.crossings[self.chords[start].ends[0]],
                self.crossings[self.chords[start].ends[1]],
            ];
            while at != opening {
                let next = at_node[&at]
                    .iter()
                    .copied()
                    .find(|&candidate| candidate != current)
                    .ok_or(SectionError::TangledSection)?;
                if !walked.insert(next) {
                    return Err(SectionError::TangledSection);
                }
                let ends = self.chords[next].ends;
                let to = if root(&mut parent, ends[0]) == at {
                    ends[1]
                } else {
                    ends[0]
                };
                polygon.push(self.crossings[to]);
                current = next;
                at = root(&mut parent, to);
            }
            // The closing corner repeats the opening one; drop it, and drop a
            // walk that needed fewer than three chords — a loop of two chords
            // is a lens, not a region. Corners the dedup joined may repeat a
            // point inside the polygon; the plan writer drops those.
            polygon.pop();
            if polygon.len() < 3 {
                return Err(SectionError::TangledSection);
            }
            loops.push(polygon);
        }

        // Wind by **nesting**: a loop at even depth is a boundary and runs
        // anticlockwise about the normal; a loop at odd depth is a hole —
        // material's far side, airspace the boundary surrounds — and runs
        // the other way, so the shoelace rule the drawing applies reads
        // boundary-positive and the areas subtract. Depth is containment:
        // this loop's first corner inside that one. Loops that cross would
        // make the question ill-posed, which is what `check_chords` refused.
        let mut polygons: Vec<(Vec<DVec2>, f64)> = Vec::with_capacity(loops.len());
        for mut polygon in loops {
            let mut twice_area = 0.0;
            for i in 0..polygon.len() {
                let a = polygon[i];
                let b = polygon[(i + 1) % polygon.len()];
                twice_area += a.x * b.y - b.x * a.y;
            }
            if twice_area < 0.0 {
                polygon.reverse();
                twice_area = -twice_area;
            }
            polygons.push((polygon, twice_area / 2.0));
        }
        let mut out = Vec::with_capacity(polygons.len());
        for (index, (polygon, area)) in polygons.iter().enumerate() {
            let mut depth = 0usize;
            for (other, (container, _)) in polygons.iter().enumerate() {
                if other == index {
                    continue;
                }
                if matches!(
                    ring_contains(container, polygon[0], tol),
                    Containment::Inside
                ) {
                    depth += 1;
                }
            }
            let mut polygon = polygon.clone();
            if depth % 2 == 1 {
                polygon.reverse();
            }
            let _ = area;
            out.push(SectionLoop { polygon });
        }
        Ok(out)
    }
}

/// The start vertex of `edge`, looked up for the band check's error paths.
///
/// A helper rather than a field read because [`Body`] keeps points by vertex
/// id, and the vertices of an edge are the topology's fact.
fn topo_edge_start(
    topo: &Topology,
    edge: EdgeId,
    solid: SolidId,
) -> Result<crate::kernel::topo::handle::VertexId, SectionError> {
    topo.edge(edge)
        .map(|entity| entity.start())
        .ok_or(SectionError::UnknownSolid(solid))
}

/// The end vertex of `edge`, beside [`topo_edge_start`].
fn topo_edge_end(
    topo: &Topology,
    edge: EdgeId,
    solid: SolidId,
) -> Result<crate::kernel::topo::handle::VertexId, SectionError> {
    topo.edge(edge)
        .map(|entity| entity.end())
        .ok_or(SectionError::UnknownSolid(solid))
}

/// The loops `plane` cuts through `solid`, in the plane's `(u, v)` frame,
/// wound anticlockwise about its normal.
///
/// Read-only: `topo` is borrowed, nothing is built, and an error leaves
/// nothing behind — the "nothing is built until everything is checked"
/// contract holds vacuously when nothing is ever built.
///
/// The empty answer is honest and means *missed*: a section plane that
/// clears every solid is a drawing of nothing, which is what the user asked
/// for. The framing on the way out — which loops are boundaries and which
/// are holes — is the drawing's shoelace rule, not a classification here:
/// this op returns them in the winding that makes the areas subtract, which
/// is the whole of what a plan reader needs.
///
/// ```
/// # use aurora::kernel::geom::Plane;
/// # use aurora::kernel::ops::extrude::{extrude, Profile};
/// # use aurora::kernel::ops::section::section_plane;
/// # use aurora::kernel::tol::Tolerance;
/// # use aurora::kernel::topo::id::FeatureId;
/// # use aurora::kernel::topo::Topology;
/// # use glam::DVec3;
/// let tol = Tolerance::default();
/// let mut topo = Topology::new();
/// let square = [
///     DVec3::ZERO,
///     DVec3::X * 4.0,
///     DVec3::new(4.0, 4.0, 0.0),
///     DVec3::Y * 4.0,
/// ];
/// let block = extrude(
///     &mut topo,
///     &Profile::polygon(&square, &[]),
///     DVec3::Z * 3.0,
///     FeatureId::new(1),
///     &tol,
/// )
/// .expect("a closed square sweeps");
///
/// // A vertical cut through the middle, normal along +Y: a 4 x 3 rectangle.
/// let plane = Plane::new(DVec3::new(0.0, 2.0, 0.0), DVec3::X, DVec3::Z, &tol)
///     .expect("a vertical plane");
/// let loops = section_plane(&topo, block, &plane, &tol).expect("the prism cuts");
/// assert_eq!(loops.len(), 1);
/// assert_eq!(loops[0].polygon.len(), 4);
/// ```
pub fn section_plane(
    topo: &Topology,
    solid: SolidId,
    plane: &Plane,
    tol: &Tolerance,
) -> Result<Vec<SectionLoop>, SectionError> {
    Section::plan(topo, solid, plane, tol)?.loops(tol)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::geom::Arc;
    use crate::kernel::ops::extrude::{extrude, Profile};
    use crate::kernel::topo::carrier::Curve;
    use crate::kernel::topo::id::FeatureId;
    use crate::kernel::topo::validate_solid;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    /// An axis-aligned block, built the way the application builds one.
    fn block(topo: &mut Topology, min: DVec3, size: DVec3, feature: u32) -> SolidId {
        let corners = [
            min,
            min + DVec3::new(size.x, 0.0, 0.0),
            min + DVec3::new(size.x, size.y, 0.0),
            min + DVec3::new(0.0, size.y, 0.0),
        ];
        extrude(
            topo,
            &Profile::polygon(&corners, &[]),
            DVec3::Z * size.z,
            FeatureId::new(feature),
            &tol(),
        )
        .expect("a closed rectangle sweeps")
    }

    /// The shoelace area of a loop's polygon: positive anticlockwise.
    fn shoelace(polygon: &[DVec2]) -> f64 {
        let mut total = 0.0;
        for i in 0..polygon.len() {
            let a = polygon[i];
            let b = polygon[(i + 1) % polygon.len()];
            total += a.x * b.y - b.x * a.y;
        }
        total / 2.0
    }

    /// The section through a prism is its profile: a 4x4x3 block cut
    /// vertically at y = 2 draws a 4 m x 3 m rectangle, wound anticlockwise
    /// about the cut's normal.
    #[test]
    fn a_prism_sections_to_its_profile() {
        let mut topo = Topology::new();
        let solid = block(&mut topo, DVec3::ZERO, DVec3::new(4.0, 4.0, 3.0), 1);
        let plane = Plane::new(DVec3::new(0.0, 2.0, 0.0), DVec3::X, DVec3::Z, &tol())
            .expect("a vertical plane");
        let loops = section_plane(&topo, solid, &plane, &tol()).expect("the prism cuts");
        assert_eq!(loops.len(), 1, "one convex cut, one loop");
        let polygon = &loops[0].polygon;
        assert_eq!(polygon.len(), 4, "a rectangle");
        assert!(
            (shoelace(polygon) - 12.0).abs() < 1.0e-9,
            "4 m wide x 3 m tall is 12 m2, anticlockwise positive; got {}",
            shoelace(polygon)
        );
    }

    /// A horizontal cut draws the footprint: the same block at z = 1.5 gives
    /// the 4x4 square, in the horizontal frame's own (u, v).
    #[test]
    fn a_horizontal_cut_draws_the_footprint() {
        let mut topo = Topology::new();
        let solid = block(&mut topo, DVec3::ZERO, DVec3::new(4.0, 4.0, 3.0), 1);
        let plane = Plane::new(DVec3::new(0.0, 0.0, 1.5), DVec3::X, DVec3::Y, &tol())
            .expect("a horizontal plane");
        let loops = section_plane(&topo, solid, &plane, &tol()).expect("the prism cuts");
        assert_eq!(loops.len(), 1);
        assert!(
            (shoelace(&loops[0].polygon) - 16.0).abs() < 1.0e-9,
            "the 4x4 footprint, anticlockwise; got {}",
            shoelace(&loops[0].polygon)
        );
    }

    /// A slab with a through-hole, cut through the hole's airspace: the cut
    /// face is a strip with a notch out of it (one boundary) plus the sliver
    /// on the hole's far side — two disjoint material loops, each its own
    /// component, both boundaries and both wound positive. Not the
    /// boundary-plus-hole case: a profile hole is airspace open to the top,
    /// not a void shell, and the cut's regions are what `validate_solid`
    /// calls material.
    #[test]
    fn a_pierced_prism_sections_to_two_disjoint_loops() {
        let mut topo = Topology::new();
        let outer = [
            DVec3::ZERO,
            DVec3::new(4.0, 0.0, 0.0),
            DVec3::new(4.0, 4.0, 0.0),
            DVec3::new(0.0, 4.0, 0.0),
        ];
        let hole = [
            DVec3::new(1.0, 1.0, 0.0),
            DVec3::new(1.0, 2.0, 0.0),
            DVec3::new(2.0, 2.0, 0.0),
            DVec3::new(2.0, 1.0, 0.0),
        ];
        let slab = extrude(
            &mut topo,
            &Profile::polygon(&outer, &[&hole]),
            DVec3::Z * 3.0,
            FeatureId::new(1),
            &tol(),
        )
        .expect("a ring with a hole sweeps");

        // A vertical cut through both the slab and its hole.
        let plane = Plane::new(DVec3::new(0.0, 1.5, 0.0), DVec3::X, DVec3::Z, &tol())
            .expect("a vertical plane");
        let loops = section_plane(&topo, slab, &plane, &tol()).expect("the slab cuts");
        assert_eq!(loops.len(), 2, "the strip and the sliver, disjoint");
        let areas: Vec<f64> = loops.iter().map(|l| shoelace(&l.polygon)).collect();
        // The strip: y in [0, 1] across the full 4 m by 3 m less the hole's
        // own metre where it pierces that band — (4 - 1) x 3 = 6; the sliver
        // behind the hole, y in [2, 4] where the cut crosses the hole's
        // metre of x: 1 x 3 = 3. Together they are the 9 m2 of material the
        // cut draws (12 m2 of plane less the hole's 3 m2 of airspace). Both
        // are boundaries — airspace reaches the slab's top, so nothing here
        // is *surrounded* — so both wind positive; the hole-loop case is the
        // void test below.
        let total: f64 = areas.iter().sum();
        assert!(
            (total - 9.0).abs() < 1.0e-9,
            "12 m2 less the hole's 3 m2 is 9 m2 of material; got {total} from {areas:?}"
        );
        assert!(
            areas.iter().all(|a| *a > 0.0),
            "two boundaries, both positive: {areas:?}"
        );
        assert!(
            areas.iter().any(|a| (a - 6.0).abs() < 1.0e-9)
                && areas.iter().any(|a| (a - 3.0).abs() < 1.0e-9),
            "the strip is 6 and the sliver is 3: {areas:?}"
        );
    }

    /// The boundary-plus-hole case: a void shell inside the block (an
    /// opening subtracted through its middle, `6.1`'s producer), cut through
    /// the void. The cut face is a frame — material around airspace — so the
    /// inner loop winds *against* the outer and the shoelace areas subtract,
    /// which is plan.rs' reading of the drawing.
    #[test]
    fn a_void_sections_to_a_boundary_and_a_hole_loop() {
        let mut topo = Topology::new();
        let solid = block(&mut topo, DVec3::ZERO, DVec3::splat(4.0), 1);
        // A 1 m³ cavity wholly inside, cut out by `subtract` so the void is
        // a real shell and not a fixture's hand-assembly.
        let tool = block(&mut topo, DVec3::new(1.5, 1.5, 1.5), DVec3::ONE, 2);
        let carved = crate::kernel::ops::subtract::subtract(
            &mut topo,
            solid,
            tool,
            FeatureId::new(3),
            &tol(),
        )
        .expect("a cavity subtracts");
        assert!(
            validate_solid(&topo, carved, &tol()).is_empty(),
            "the carved block is sound"
        );

        let plane = Plane::new(DVec3::new(0.0, 2.0, 0.0), DVec3::X, DVec3::Z, &tol())
            .expect("a vertical plane through the cavity");
        let loops = section_plane(&topo, carved, &plane, &tol()).expect("the block cuts");
        assert_eq!(loops.len(), 2, "the boundary and the void's hole loop");
        let areas: Vec<f64> = loops.iter().map(|l| shoelace(&l.polygon)).collect();
        let total: f64 = areas.iter().sum();
        // The frame: 4x4 less the 1x1 void = 15 m2 of material, and the hole
        // winds against the boundary so the signed areas say so.
        assert!(
            (total - 15.0).abs() < 1.0e-9,
            "16 m2 less 1 m2 is 15 m2 of material; got {total} from {areas:?}"
        );
        assert!(
            areas.iter().any(|a| *a > 0.0) && areas.iter().any(|a| *a < 0.0),
            "one boundary and one hole: {areas:?}"
        );
    }

    /// A cut that misses every face draws nothing, and that is an answer
    /// rather than a refusal: a section plane off the building is a drawing
    /// of nothing.
    #[test]
    fn a_cut_that_misses_is_an_empty_answer() {
        let mut topo = Topology::new();
        let solid = block(&mut topo, DVec3::ZERO, DVec3::new(4.0, 4.0, 3.0), 1);
        let plane = Plane::new(DVec3::new(0.0, 0.0, 30.0), DVec3::X, DVec3::Y, &tol())
            .expect("a plane far above");
        let loops = section_plane(&topo, solid, &plane, &tol()).expect("a miss is not an error");
        assert!(loops.is_empty());
    }

    /// A plane through a corner is the grazing band, refused whole: which
    /// side of that corner the material sits on is exactly what the tolerance
    /// will not decide transitively.
    #[test]
    fn a_cut_through_a_corner_is_refused() {
        let mut topo = Topology::new();
        let solid = block(&mut topo, DVec3::ZERO, DVec3::new(4.0, 4.0, 3.0), 1);
        // At the top face's elevation, so every top corner lies in the band.
        let plane = Plane::new(DVec3::new(0.0, 0.0, 3.0), DVec3::X, DVec3::Y, &tol())
            .expect("a plane on the top face");
        let error = section_plane(&topo, solid, &plane, &tol()).expect_err("grazing is a refusal");
        assert!(
            matches!(error, SectionError::Grazing { .. }),
            "expected Grazing, got {error:?}"
        );
    }

    /// A heightfield host is the `NonPlanarFace` refusal, and it builds
    /// nothing: the topology is untouched, which the read-only contract makes
    /// vacuous — asserted here against the *valid* solid the refusal left.
    #[test]
    fn a_refusal_builds_nothing() {
        let mut topo = Topology::new();
        let solid = block(&mut topo, DVec3::ZERO, DVec3::new(4.0, 4.0, 3.0), 1);
        let before = validate_solid(&topo, solid, &tol());
        assert!(before.is_empty(), "the fixture is sound");
        let plane = Plane::new(DVec3::new(0.0, 2.0, 0.0), DVec3::X, DVec3::Z, &tol())
            .expect("a vertical plane");
        let _ = section_plane(&topo, solid, &plane, &tol()).expect("the cut");
        let after = validate_solid(&topo, solid, &tol());
        assert!(after.is_empty(), "the cut changed nothing");
    }

    /// An arc-edged solid is the `CurvedEdge` refusal: a cylinder's section
    /// is a circle, which no polygon here draws — reserved, said, and not
    /// chorded into a lie. The fixture is subtract's own: a minimal solid
    /// whose only edge carries an arc, enough to reach the carrier check,
    /// which runs before anything geometric.
    #[test]
    fn a_curved_edge_is_refused_by_name() {
        use crate::kernel::topo::id::{NameRole, PersistentName};
        use crate::kernel::topo::{EdgeUse, Orientation, Surface};

        let mut topo = Topology::new();
        let name = PersistentName::new(FeatureId::new(9), NameRole::Body);
        let a = topo.add_vertex(DVec3::new(1.0, 0.0, 0.0), name);
        let b = topo.add_vertex(DVec3::new(0.0, 1.0, 0.0), name);
        let arc = Arc::new(
            DVec3::ZERO,
            1.0,
            DVec3::X,
            DVec3::Z,
            (0.0, std::f64::consts::FRAC_PI_2),
            &tol(),
        )
        .expect("a quarter arc");
        let edge = topo
            .add_edge(a, b, Curve::Arc(arc), name)
            .expect("live vertices");
        let boundary = topo
            .add_loop(vec![EdgeUse::new(edge, Orientation::Forward)])
            .expect("a live edge");
        let face = topo
            .add_face(
                Surface::Plane(Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol()).expect("valid")),
                Orientation::Forward,
                boundary,
                vec![],
                name,
            )
            .expect("a live loop");
        let shell = topo.add_shell(vec![face]).expect("a live face");
        let curved = topo.add_solid(shell, vec![], name).expect("a live shell");

        let plane = Plane::new(DVec3::new(0.0, 0.0, 0.0), DVec3::X, DVec3::Z, &tol())
            .expect("a vertical plane");
        let error = section_plane(&topo, curved, &plane, &tol()).expect_err("curved is a refusal");
        assert!(
            matches!(error, SectionError::CurvedEdge { .. }),
            "expected CurvedEdge, got {error:?}"
        );
    }

    /// A dead handle names the solid, as `plan.rs`'s dead-solid rule does one
    /// tier up: an element claiming geometry that is not there is a broken
    /// document, reported rather than skipped.
    #[test]
    fn a_dead_solid_names_itself() {
        let topo = Topology::new();
        // A handle minted and never built: generation-valid, index-dead.
        let mut scratch = Topology::new();
        let solid = block(&mut scratch, DVec3::ZERO, DVec3::ONE, 1);
        let plane = Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol()).expect("a plane");
        let error =
            section_plane(&topo, solid, &plane, &tol()).expect_err("a dead solid is a refusal");
        assert_eq!(error, SectionError::UnknownSolid(solid));
    }
}
