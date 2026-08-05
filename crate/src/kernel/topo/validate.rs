//! Topological invariant checks. Owned by task `0.4`.
//!
//! Nothing in [`entity`](super::entity) can check itself: an entity holds
//! handles, and resolving one needs the arenas. So the entities are dumb records
//! and every invariant is here, which also means there is exactly one place to
//! read when asking "what does *valid* mean in this kernel".
//!
//! # The one tolerance rule
//!
//! **Every distance this module compares is compared against `tol.join()`, never
//! `tol.linear()`.** Validation asks *joining* questions — is this vertex the end
//! of that edge, do these two loops meet at one point — and `join` (~1e-5 m) is
//! the tolerance `0.1` defines for exactly that, where `linear` (~1e-7 m) is for
//! computational geometry. Mixing them would be worse than picking either: a
//! vertex accepted as an edge's endpoint at `join` but rejected as lying on the
//! adjacent surface at `linear` makes a legitimately built solid unrepresentable,
//! and which check fires first would depend on traversal order.
//!
//! The consequence, stated so it is not mistaken for a bug: this is a
//! *topological* validator. A face whose loop is 1e-6 m off its surface is
//! topologically sound and geometrically sloppy, and detecting the latter is a
//! different check that does not exist yet. Note also that tolerant comparison is
//! **not transitive** (`AGENTS.md` invariant 4) — three vertices can pairwise
//! pass a check that no single point satisfies, so no result here may be treated
//! as an equivalence class.
//!
//! # What is checked
//!
//! | Check | Defect |
//! | --- | --- |
//! | Every handle resolves | [`Defect::Dangling`], [`Defect::Unknown`] |
//! | Loops are non-empty closed cycles *of shared vertices* | [`Defect::EmptyLoop`], [`Defect::OpenLoop`] |
//! | Boundaries wind anticlockwise about the surface, holes clockwise | [`Defect::LoopWindingReversed`] |
//! | Curves and surfaces are non-degenerate | [`Defect::DegenerateCurve`], [`Defect::DegenerateSurface`] |
//! | An edge's vertices are its curve's endpoints | [`Defect::VertexOffCurve`] |
//! | A face's loops lie on its surface | [`Defect::LoopOffSurface`] |
//! | A recorded pcurve maps onto its edge | [`Defect::PCurveOffEdge`] |
//! | Each edge of a closed shell is used by exactly two faces | [`Defect::NonManifoldEdge`] |
//! | ...in opposite directions | [`Defect::InconsistentOrientation`] |
//! | No two vertices are the same point | [`Defect::CoincidentVertices`] |
//! | Normals point outward (voids inward) | [`Defect::InvertedShell`] |
//! | Euler-Poincare admits an integer genus | [`Defect::EulerInconsistent`] |
//! | Names agree with the adjacency they claim | [`Defect::NameRoleMismatch`], [`Defect::NameAdjacencyMismatch`], [`Defect::NonGenericVertex`] |
//!
//! Every check returns *all* defects rather than the first, in a deterministic
//! order: a broken solid usually has several, and fixing them one round trip at a
//! time is how a rebuild loop turns into an afternoon.

use super::handle::{EdgeId, FaceId, LoopId, ShellId, SolidId, VertexId};
use super::id::{FaceRole, NameRole};
use super::topology::Topology;
use crate::kernel::geotrait::{ParametricCurve, ParametricSurface, SearchNearestParameter};
use crate::kernel::tol::Tolerance;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// How many points along each edge are tested against the face's surface.
///
/// Endpoints alone would be enough for a straight edge on a plane, and that is
/// all of Phase 0 — but a chord's endpoints lying on a surface says nothing
/// about the arc between them, and the first curved face would silently pass.
const LOOP_SAMPLES: usize = 5;

/// A reference to any topological entity, for diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EntityRef {
    /// A vertex.
    Vertex(VertexId),
    /// An edge.
    Edge(EdgeId),
    /// A loop.
    Loop(LoopId),
    /// A face.
    Face(FaceId),
    /// A shell.
    Shell(ShellId),
    /// A solid.
    Solid(SolidId),
}

impl fmt::Display for EntityRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (kind, id) = match self {
            Self::Vertex(id) => ("vertex", id.entity()),
            Self::Edge(id) => ("edge", id.entity()),
            Self::Loop(id) => ("loop", id.entity()),
            Self::Face(id) => ("face", id.entity()),
            Self::Shell(id) => ("shell", id.entity()),
            Self::Solid(id) => ("solid", id.entity()),
        };
        write!(f, "{kind} {}v{}", id.index(), id.generation())
    }
}

/// Vertex, edge, face and inner-loop counts for a shell, from which its genus
/// follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EulerCounts {
    /// Distinct vertices.
    pub vertices: usize,
    /// Distinct edges.
    pub edges: usize,
    /// Faces.
    pub faces: usize,
    /// Inner loops ("rings") summed over all faces.
    pub rings: usize,
}

impl EulerCounts {
    /// `V - E + F - R`, the Euler characteristic of the shell.
    pub const fn characteristic(&self) -> i64 {
        self.vertices as i64 - self.edges as i64 + self.faces as i64 - self.rings as i64
    }

    /// Genus, from the Euler-Poincare formula `V - E + F - R = 2 - 2G`.
    ///
    /// `None` when no such `G` exists — an odd characteristic or one above 2 —
    /// which means the counts are mutually inconsistent and the shell is not a
    /// closed orientable surface, whatever the local checks say. This is the one
    /// invariant here that is *global*: it catches a shell that is locally
    /// perfect everywhere and still not a surface.
    pub const fn genus(&self) -> Option<u32> {
        let twice = 2 - self.characteristic();
        if twice < 0 || twice % 2 != 0 {
            return None;
        }
        Some((twice / 2) as u32)
    }
}

/// One way a topology can be wrong.
///
/// `PartialEq` but not `Eq`: several variants carry the measured distance, which
/// is what makes a diagnostic actionable ("0.004 m out" is a modelling mistake,
/// "1e-9 m out" is a tolerance that wants raising).
#[derive(Clone, Debug, PartialEq)]
pub enum Defect {
    /// The entity validation was asked about does not resolve.
    Unknown(EntityRef),
    /// `owner` references `target`, which does not resolve.
    Dangling {
        /// The entity holding the handle.
        owner: EntityRef,
        /// The handle that does not resolve.
        target: EntityRef,
    },
    /// A loop walks no edges.
    EmptyLoop(LoopId),
    /// A shell bounds no faces.
    EmptyShell(ShellId),
    /// Consecutive edge uses do not share a vertex, so the loop is not a cycle.
    OpenLoop {
        /// The loop.
        boundary: LoopId,
        /// Index of the use whose end vertex does not start the next one.
        at: usize,
    },
    /// An edge's curve is too short to be geometry.
    DegenerateCurve(EdgeId),
    /// A face's surface does not span two dimensions.
    DegenerateSurface(FaceId),
    /// An edge's bounding vertex is not where its curve ends.
    VertexOffCurve {
        /// The edge.
        edge: EdgeId,
        /// The vertex that does not sit on the curve's end.
        vertex: VertexId,
        /// How far off, in metres.
        distance: f64,
    },
    /// An edge of a face's loop does not lie on that face's surface.
    LoopOffSurface {
        /// The face.
        face: FaceId,
        /// The offending edge.
        edge: EdgeId,
        /// The largest deviation found along the edge, in metres.
        distance: f64,
    },
    /// A loop winds the wrong way about its face's surface normal: an outer
    /// boundary anticlockwise, a hole clockwise.
    ///
    /// Local orientation cannot see this — every edge still has two faces
    /// walking it in opposite directions — and neither can the counts. What it
    /// breaks is *area*: a hole wound like a boundary adds its area to the face
    /// instead of removing it, so the solid gains volume when a hole is punched
    /// through it.
    LoopWindingReversed {
        /// The face.
        face: FaceId,
        /// The loop that winds the wrong way.
        boundary: LoopId,
        /// Whether that loop is the face's outer boundary.
        outer: bool,
    },
    /// A projection needed by a check could not be computed at all — a
    /// degenerate surface, or a non-finite coordinate.
    UndeterminedProjection {
        /// The face whose surface was projected onto.
        face: FaceId,
        /// The edge being projected.
        edge: EdgeId,
    },
    /// A recorded pcurve does not trace its edge on the face's surface.
    PCurveOffEdge {
        /// The face whose parameter space the pcurve lives in.
        face: FaceId,
        /// The edge the pcurve claims to represent.
        edge: EdgeId,
        /// The largest deviation found, in metres.
        distance: f64,
    },
    /// An edge of a closed shell is not used by exactly two faces.
    NonManifoldEdge {
        /// The edge.
        edge: EdgeId,
        /// How many face uses it has.
        uses: usize,
    },
    /// Both faces walk an edge the same way, so the shell is not orientable.
    InconsistentOrientation {
        /// The edge.
        edge: EdgeId,
    },
    /// Two distinct vertices are the same point, so they should be one vertex.
    CoincidentVertices {
        /// The earlier vertex in arena order.
        first: VertexId,
        /// The later one.
        second: VertexId,
        /// Their separation, in metres.
        distance: f64,
    },
    /// A shell's normals point the wrong way: an outer shell must enclose
    /// positive volume and a void negative.
    InvertedShell {
        /// The shell.
        shell: ShellId,
        /// Its signed volume, in cubic metres.
        volume: f64,
    },
    /// The shell's counts admit no integer genus, so it is not a closed
    /// orientable surface.
    EulerInconsistent {
        /// The shell.
        shell: ShellId,
        /// The counts that failed.
        counts: EulerCounts,
    },
    /// More or fewer than three faces meet at a vertex. Not representable by
    /// `0.3`'s naming scheme, which names a vertex by exactly three generating
    /// faces, and non-generic geometry besides.
    NonGenericVertex {
        /// The vertex.
        vertex: VertexId,
        /// How many faces meet there.
        faces: usize,
    },
    /// An entity's name uses a role of the wrong arity — a face named as an
    /// edge, a solid not named `Body`.
    NameRoleMismatch(EntityRef),
    /// An entity's name claims generating faces that are not the ones the
    /// topology records as adjacent to it.
    NameAdjacencyMismatch(EntityRef),
}

impl fmt::Display for Defect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unknown(what) => write!(f, "{what} does not exist"),
            Self::Dangling { owner, target } => {
                write!(f, "{owner} references {target}, which does not exist")
            }
            Self::EmptyLoop(id) => write!(f, "loop {} walks no edges", id.entity().index()),
            Self::EmptyShell(id) => write!(f, "shell {} bounds no faces", id.entity().index()),
            Self::OpenLoop { boundary, at } => write!(
                f,
                "loop {} does not close: use {at} ends at a different vertex than use {} starts",
                boundary.entity().index(),
                at + 1
            ),
            Self::DegenerateCurve(id) => {
                write!(f, "edge {} has collapsed to a point", id.entity().index())
            }
            Self::DegenerateSurface(id) => write!(
                f,
                "face {}'s surface does not span two dimensions",
                id.entity().index()
            ),
            Self::VertexOffCurve {
                edge,
                vertex,
                distance,
            } => write!(
                f,
                "edge {}'s curve misses its {} by {distance} m",
                edge.entity().index(),
                EntityRef::Vertex(*vertex)
            ),
            Self::LoopOffSurface {
                face,
                edge,
                distance,
            } => write!(
                f,
                "edge {} strays {distance} m off face {}'s surface",
                edge.entity().index(),
                face.entity().index()
            ),
            Self::LoopWindingReversed {
                face,
                boundary,
                outer,
            } => write!(
                f,
                "loop {} winds the wrong way for {} of face {}",
                boundary.entity().index(),
                if *outer { "the boundary" } else { "a hole" },
                face.entity().index()
            ),
            Self::UndeterminedProjection { face, edge } => write!(
                f,
                "edge {} cannot be projected onto face {}'s surface",
                edge.entity().index(),
                face.entity().index()
            ),
            Self::PCurveOffEdge {
                face,
                edge,
                distance,
            } => write!(
                f,
                "the pcurve for edge {} on face {} strays {distance} m from the edge",
                edge.entity().index(),
                face.entity().index()
            ),
            Self::NonManifoldEdge { edge, uses } => write!(
                f,
                "edge {} is used by {uses} faces, not 2",
                edge.entity().index()
            ),
            Self::InconsistentOrientation { edge } => write!(
                f,
                "both faces walk edge {} the same way",
                edge.entity().index()
            ),
            Self::CoincidentVertices {
                first,
                second,
                distance,
            } => write!(
                f,
                "{} and {} are {distance} m apart",
                EntityRef::Vertex(*first),
                EntityRef::Vertex(*second)
            ),
            Self::InvertedShell { shell, volume } => write!(
                f,
                "shell {} encloses {volume} m3, so its normals point the wrong way",
                shell.entity().index()
            ),
            Self::EulerInconsistent { shell, counts } => write!(
                f,
                "shell {} has V{} - E{} + F{} - R{} = {}, which is no closed orientable surface",
                shell.entity().index(),
                counts.vertices,
                counts.edges,
                counts.faces,
                counts.rings,
                counts.characteristic()
            ),
            Self::NonGenericVertex { vertex, faces } => write!(
                f,
                "{faces} faces meet at {}, not 3",
                EntityRef::Vertex(*vertex)
            ),
            Self::NameRoleMismatch(what) => write!(f, "{what} carries a name of the wrong kind"),
            Self::NameAdjacencyMismatch(what) => write!(
                f,
                "{what}'s name claims generating faces it is not adjacent to"
            ),
        }
    }
}

/// Check a whole solid: every shell, plus the orientation rule that only a
/// solid can state — the outer shell encloses material, the voids remove it.
///
/// Returns every defect found, in a deterministic order, or an empty vector for
/// a valid solid.
pub fn validate_solid(topo: &Topology, solid: SolidId, tol: &Tolerance) -> Vec<Defect> {
    let Some(entity) = topo.solid(solid) else {
        return vec![Defect::Unknown(EntityRef::Solid(solid))];
    };
    let mut defects = Vec::new();
    if !matches!(entity.name().role(), NameRole::Body) {
        defects.push(Defect::NameRoleMismatch(EntityRef::Solid(solid)));
    }

    for (position, shell) in entity.shells().enumerate() {
        let shell_defects = validate_shell(topo, shell, tol);
        // The volume of a shell that is not a closed orientable surface is not
        // a number worth reporting on: a single missing face makes it arbitrary,
        // and an "inverted shell" defect on top of a "non-manifold edge" one
        // sends the reader after the wrong problem.
        let sound = shell_defects.is_empty();
        defects.extend(shell_defects);
        if !sound {
            continue;
        }
        let Some(volume) = topo.signed_volume(shell) else {
            continue;
        };
        let outer = position == 0;
        if (outer && volume <= 0.0) || (!outer && volume >= 0.0) {
            defects.push(Defect::InvertedShell { shell, volume });
        }
    }
    defects
}

/// Check one closed shell.
///
/// Every shell reachable from a [`Solid`](super::entity::Solid) must be closed,
/// so this reports an edge with anything other than two face uses. Open shells
/// are not representable yet by design — see
/// [`Shell`](super::entity::Shell).
pub fn validate_shell(topo: &Topology, shell: ShellId, tol: &Tolerance) -> Vec<Defect> {
    let Some(entity) = topo.shell(shell) else {
        return vec![Defect::Unknown(EntityRef::Shell(shell))];
    };
    let mut defects = Vec::new();
    if entity.is_empty() {
        defects.push(Defect::EmptyShell(shell));
    }

    for &face in entity.faces() {
        check_face(topo, EntityRef::Shell(shell), face, tol, &mut defects);
    }

    // Everything below needs adjacency, which needs every handle to resolve.
    // The dangling handles themselves were reported above.
    let Some(adjacency) = topo.edge_adjacency(shell) else {
        return defects;
    };
    let mut vertex_faces: BTreeMap<VertexId, BTreeSet<FaceId>> = BTreeMap::new();

    for (&edge_id, uses) in &adjacency {
        let Some(edge) = topo.edge(edge_id) else {
            continue;
        };
        if edge.curve().is_degenerate(tol) {
            defects.push(Defect::DegenerateCurve(edge_id));
        } else {
            check_edge_endpoints(topo, edge_id, tol, &mut defects);
        }
        for vertex in [edge.start(), edge.end()] {
            let entry = vertex_faces.entry(vertex).or_default();
            entry.extend(uses.iter().map(|u| u.face()));
        }

        if uses.len() != 2 {
            defects.push(Defect::NonManifoldEdge {
                edge: edge_id,
                uses: uses.len(),
            });
            continue;
        }
        if uses[0].orientation() == uses[1].orientation() {
            defects.push(Defect::InconsistentOrientation { edge: edge_id });
        }
        check_edge_name(topo, edge_id, uses[0].face(), uses[1].face(), &mut defects);
    }

    for (&vertex, faces) in &vertex_faces {
        check_vertex_name(topo, vertex, faces, &mut defects);
    }
    check_coincident_vertices(
        topo,
        &vertex_faces.keys().copied().collect::<Vec<_>>(),
        tol,
        &mut defects,
    );

    if let Some(counts) = euler_counts(topo, shell) {
        if counts.genus().is_none() {
            defects.push(Defect::EulerInconsistent { shell, counts });
        }
    }
    defects
}

/// Vertex, edge, face and ring counts for a shell — the inputs to the
/// Euler-Poincare formula. `None` if any handle in the shell is dead.
pub fn euler_counts(topo: &Topology, shell: ShellId) -> Option<EulerCounts> {
    let faces = topo.shell(shell)?.faces();
    let rings = faces
        .iter()
        .map(|&f| Some(topo.face(f)?.inners().len()))
        .sum::<Option<usize>>()?;
    Some(EulerCounts {
        vertices: topo.shell_vertices(shell)?.len(),
        edges: topo.shell_edges(shell)?.len(),
        faces: faces.len(),
        rings,
    })
}

/// Structure and geometry of one face: its loops close, and they lie on its
/// surface.
fn check_face(
    topo: &Topology,
    owner: EntityRef,
    face_id: FaceId,
    tol: &Tolerance,
    defects: &mut Vec<Defect>,
) {
    let Some(face) = topo.face(face_id) else {
        defects.push(Defect::Dangling {
            owner,
            target: EntityRef::Face(face_id),
        });
        return;
    };
    if face.surface().is_degenerate(tol) {
        defects.push(Defect::DegenerateSurface(face_id));
    }
    if !matches!(face.name().role(), NameRole::Face(_)) {
        defects.push(Defect::NameRoleMismatch(EntityRef::Face(face_id)));
    }

    for (position, loop_id) in face.loops().enumerate() {
        check_loop_winding(topo, face_id, loop_id, position == 0, tol, defects);
        let Some(boundary) = topo.edge_loop(loop_id) else {
            defects.push(Defect::Dangling {
                owner: EntityRef::Face(face_id),
                target: EntityRef::Loop(loop_id),
            });
            continue;
        };
        if boundary.is_empty() {
            defects.push(Defect::EmptyLoop(loop_id));
            continue;
        }

        let uses = boundary.uses();
        for (index, edge_use) in uses.iter().enumerate() {
            let Some((_, ends_at)) = topo.use_vertices(edge_use) else {
                defects.push(Defect::Dangling {
                    owner: EntityRef::Loop(loop_id),
                    target: EntityRef::Edge(edge_use.edge()),
                });
                continue;
            };
            let next = &uses[(index + 1) % uses.len()];
            // Vertex *identity*, not proximity: two coincident-but-distinct
            // vertices would leave the shell torn along that seam while every
            // distance check passed.
            if topo.use_vertices(next).map(|(starts, _)| starts) != Some(ends_at) {
                defects.push(Defect::OpenLoop {
                    boundary: loop_id,
                    at: index,
                });
            }
            check_edge_on_face(topo, face_id, edge_use, tol, defects);
        }
    }
}

/// A face's outer loop runs anticlockwise about its **surface's** normal and
/// its holes run clockwise. Checked by the sign of the loop's vector area
/// against that normal.
///
/// **Sign only, no tolerance** — the question is orientation, not magnitude, and
/// an area compared against a tolerance in metres would be a category error. A
/// loop of exactly zero vector area is skipped rather than guessed at; it is
/// degenerate, and the degenerate-curve and coincident-vertex checks are what
/// describe it.
///
/// Exact for planar faces, which is all of Phase 0. When curved faces arrive the
/// right form of this check is the sign of the **pcurve** loop's area in `(u, v)`
/// space, which is exact for any surface — that is the extension the pcurve slot
/// on [`EdgeUse`](super::entity::EdgeUse) leaves room for, and it wants a
/// decision recorded rather than a silent change of meaning here.
fn check_loop_winding(
    topo: &Topology,
    face_id: FaceId,
    loop_id: LoopId,
    outer: bool,
    tol: &Tolerance,
    defects: &mut Vec<Defect>,
) {
    let (Some(face), Some(polygon)) = (topo.face(face_id), topo.loop_polygon(loop_id)) else {
        return;
    };
    if polygon.len() < 3 {
        return;
    }
    let mut area = glam::DVec3::ZERO;
    for (index, &point) in polygon.iter().enumerate() {
        area += point.cross(polygon[(index + 1) % polygon.len()]);
    }
    let surface = face.surface();
    let Some((u, v)) = surface.search_nearest_parameter(polygon[0], None, tol, 32) else {
        return;
    };
    let sense = area.dot(surface.normal(u, v));
    if !sense.is_finite() || area.length() == 0.0 {
        return;
    }
    if (outer && sense < 0.0) || (!outer && sense > 0.0) {
        defects.push(Defect::LoopWindingReversed {
            face: face_id,
            boundary: loop_id,
            outer,
        });
    }
}

/// Every sample of the edge's curve — and of its pcurve, if it has one — must
/// lie on the face's surface.
fn check_edge_on_face(
    topo: &Topology,
    face_id: FaceId,
    edge_use: &super::entity::EdgeUse,
    tol: &Tolerance,
    defects: &mut Vec<Defect>,
) {
    let (Some(face), Some(edge)) = (topo.face(face_id), topo.edge(edge_use.edge())) else {
        return;
    };
    let surface = face.surface();
    let curve = edge.curve();

    let mut worst = 0.0f64;
    for t in curve.samples(LOOP_SAMPLES) {
        let Some(distance) = surface.distance_to_point(curve.subs(t), tol) else {
            defects.push(Defect::UndeterminedProjection {
                face: face_id,
                edge: edge_use.edge(),
            });
            return;
        };
        worst = worst.max(distance);
    }
    if worst > tol.join() {
        defects.push(Defect::LoopOffSurface {
            face: face_id,
            edge: edge_use.edge(),
            distance: worst,
        });
    }

    // A pcurve is optional (planar faces do not need one), but a *recorded* one
    // that disagrees with its edge is worse than none: it is the version curved
    // geometry will trust.
    let Some(pcurve) = edge_use.pcurve() else {
        return;
    };
    let mut worst = 0.0f64;
    for t in pcurve.samples(LOOP_SAMPLES) {
        let uv = pcurve.subs(t);
        let Some(distance) = curve.distance_to_point(surface.subs(uv.x, uv.y), tol) else {
            defects.push(Defect::UndeterminedProjection {
                face: face_id,
                edge: edge_use.edge(),
            });
            return;
        };
        worst = worst.max(distance);
    }
    if worst > tol.join() {
        defects.push(Defect::PCurveOffEdge {
            face: face_id,
            edge: edge_use.edge(),
            distance: worst,
        });
    }
}

/// An edge's bounding vertices must be where its curve actually starts and
/// ends. This is the one place topology and geometry can drift apart with no
/// other symptom.
fn check_edge_endpoints(
    topo: &Topology,
    edge_id: EdgeId,
    tol: &Tolerance,
    defects: &mut Vec<Defect>,
) {
    let Some(edge) = topo.edge(edge_id) else {
        return;
    };
    for (vertex_id, expected) in [
        (edge.start(), edge.curve().front()),
        (edge.end(), edge.curve().back()),
    ] {
        let Some(vertex) = topo.vertex(vertex_id) else {
            defects.push(Defect::Dangling {
                owner: EntityRef::Edge(edge_id),
                target: EntityRef::Vertex(vertex_id),
            });
            continue;
        };
        let distance = (vertex.point() - expected).length();
        if !distance.is_finite() || distance > tol.join() {
            defects.push(Defect::VertexOffCurve {
                edge: edge_id,
                vertex: vertex_id,
                distance,
            });
        }
    }
}

/// The generating faces an entity's name claims, if it is of the expected
/// arity.
fn face_roles(topo: &Topology, faces: impl IntoIterator<Item = FaceId>) -> Option<Vec<FaceRole>> {
    let mut roles: Vec<FaceRole> = faces
        .into_iter()
        .map(|f| match topo.face(f)?.name().role() {
            NameRole::Face(role) => Some(role),
            _ => None,
        })
        .collect::<Option<_>>()?;
    roles.sort_unstable();
    Some(roles)
}

/// An edge is named by the unordered pair of faces meeting along it, so the
/// name must match the pair the topology records. This cross-check is why
/// `NameRole::generators` exists.
fn check_edge_name(
    topo: &Topology,
    edge_id: EdgeId,
    first: FaceId,
    second: FaceId,
    defects: &mut Vec<Defect>,
) {
    let Some(edge) = topo.edge(edge_id) else {
        return;
    };
    let name = edge.name().role();
    if !matches!(name, NameRole::Edge(_)) {
        defects.push(Defect::NameRoleMismatch(EntityRef::Edge(edge_id)));
        return;
    }
    // A face with a malformed name is reported against that face; saying it
    // twice more against each of its edges would bury the real one.
    let Some(actual) = face_roles(topo, [first, second]) else {
        return;
    };
    if name.generators() != actual {
        defects.push(Defect::NameAdjacencyMismatch(EntityRef::Edge(edge_id)));
    }
}

/// Likewise a vertex, named by the three faces meeting at it.
fn check_vertex_name(
    topo: &Topology,
    vertex_id: VertexId,
    faces: &BTreeSet<FaceId>,
    defects: &mut Vec<Defect>,
) {
    let Some(vertex) = topo.vertex(vertex_id) else {
        return;
    };
    let name = vertex.name().role();
    if !matches!(name, NameRole::Vertex(_)) {
        defects.push(Defect::NameRoleMismatch(EntityRef::Vertex(vertex_id)));
        return;
    }
    if faces.len() != 3 {
        defects.push(Defect::NonGenericVertex {
            vertex: vertex_id,
            faces: faces.len(),
        });
        return;
    }
    let Some(actual) = face_roles(topo, faces.iter().copied()) else {
        return;
    };
    if name.generators() != actual {
        defects.push(Defect::NameAdjacencyMismatch(EntityRef::Vertex(vertex_id)));
    }
}

/// Two vertices at the same point are one vertex that was built twice, which
/// leaves the shell torn along an invisible seam.
///
/// Quadratic in the vertex count and deliberately so for now: the shells Phase 0
/// builds have tens of vertices, and a spatial hash is the extension to reach
/// for when a real building arrives — not before, since the grid cell size would
/// be a second tolerance to keep in step with `join`.
fn check_coincident_vertices(
    topo: &Topology,
    vertices: &[VertexId],
    tol: &Tolerance,
    defects: &mut Vec<Defect>,
) {
    for (index, &first) in vertices.iter().enumerate() {
        let Some(a) = topo.vertex(first) else {
            continue;
        };
        for &second in &vertices[index + 1..] {
            let Some(b) = topo.vertex(second) else {
                continue;
            };
            if tol.points_join(a.point(), b.point()) {
                defects.push(Defect::CoincidentVertices {
                    first,
                    second,
                    distance: (a.point() - b.point()).length(),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::geom::{Arc, Line2, Line3, Plane};
    use crate::kernel::geotrait::Transformed;
    use crate::kernel::topo::carrier::{Curve, PCurve, Surface};
    use crate::kernel::topo::entity::{EdgeUse, Orientation};
    use crate::kernel::topo::handle::TopoHandle;
    use crate::kernel::topo::id::{CapEnd, EntityId, FaceRole, FeatureId, PersistentName};
    use crate::kernel::topo::test_shapes::{
        add_prism, box_solid, box_with_void, hole, holed_prism, outer_shell, prism, rectangle,
    };
    use glam::{DAffine3, DVec2, DVec3};

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    fn body() -> PersistentName {
        PersistentName::new(FeatureId::new(1), NameRole::Body)
    }

    fn report(defects: &[Defect]) -> String {
        defects
            .iter()
            .map(Defect::to_string)
            .collect::<Vec<_>>()
            .join("; ")
    }

    fn assert_valid(topo: &Topology, solid: SolidId) {
        let defects = validate_solid(topo, solid, &tol());
        assert!(
            defects.is_empty(),
            "expected a valid solid: {}",
            report(&defects)
        );
    }

    /// The L-plan mass from the verification gate.
    fn l_plan() -> Vec<DVec2> {
        vec![
            DVec2::new(0.0, 0.0),
            DVec2::new(6.0, 0.0),
            DVec2::new(6.0, 2.0),
            DVec2::new(2.0, 2.0),
            DVec2::new(2.0, 5.0),
            DVec2::new(0.0, 5.0),
        ]
    }

    /// Rebuild a face with an overridden sense and/or name, reusing its surface
    /// and loops — the only way to introduce a *local* inconsistency into an
    /// otherwise well-formed shell through the public builders.
    fn variant_face(
        topo: &mut Topology,
        original: FaceId,
        orientation: Option<Orientation>,
        name: Option<PersistentName>,
    ) -> FaceId {
        let face = topo.face(original).expect("live face");
        let (surface, outer, inners, current, sense) = (
            face.surface().clone(),
            face.outer(),
            face.inners().to_vec(),
            face.name(),
            face.orientation(),
        );
        topo.add_face(
            surface,
            orientation.unwrap_or(sense),
            outer,
            inners,
            name.unwrap_or(current),
        )
        .expect("live loops")
    }

    fn shell_with(topo: &mut Topology, faces: &[FaceId], replace: FaceId, with: FaceId) -> ShellId {
        let swapped: Vec<FaceId> = faces
            .iter()
            .map(|&f| if f == replace { with } else { f })
            .collect();
        topo.add_shell(swapped).expect("live faces")
    }

    /// The headline case, and the shape the verification gate rebuilds: a box, a
    /// concave L-plan mass, a solid with an internal void and a genus-1 prism
    /// must all validate clean. A validator that reports nothing is worthless,
    /// so every other test here breaks one of these by one change.
    #[test]
    fn the_phase_zero_solids_are_all_valid() {
        let (topo, solid) = box_solid(3.0, 5.0, 7.0);
        assert_valid(&topo, solid);

        let (topo, solid) = prism(&l_plan(), &[], 3.0);
        assert_valid(&topo, solid);

        let (topo, solid) = box_with_void();
        assert_valid(&topo, solid);

        let (topo, solid) = holed_prism();
        assert_valid(&topo, solid);
    }

    /// Euler-Poincare is the one *global* check: it catches a shell that is
    /// locally perfect everywhere and still not a closed orientable surface.
    /// Genus is derived rather than assumed, so a through hole must come out as
    /// genus 1 without anything being told about it.
    #[test]
    fn genus_follows_from_the_counts_alone() {
        let (topo, solid) = box_solid(1.0, 1.0, 1.0);
        let counts = euler_counts(&topo, outer_shell(&topo, solid)).expect("live");
        assert_eq!(
            counts,
            EulerCounts {
                vertices: 8,
                edges: 12,
                faces: 6,
                rings: 0
            }
        );
        assert_eq!(counts.characteristic(), 2);
        assert_eq!(counts.genus(), Some(0));

        let (topo, solid) = holed_prism();
        let counts = euler_counts(&topo, outer_shell(&topo, solid)).expect("live");
        assert_eq!(
            counts,
            EulerCounts {
                vertices: 16,
                edges: 24,
                faces: 10,
                rings: 2
            }
        );
        assert_eq!(counts.characteristic(), 0);
        assert_eq!(counts.genus(), Some(1), "a through hole is a handle");

        // An odd characteristic admits no genus at all, and neither does a
        // characteristic above 2 (a sphere is the maximum).
        assert!(EulerCounts {
            vertices: 8,
            edges: 12,
            faces: 5,
            rings: 0
        }
        .genus()
        .is_none());
        assert!(EulerCounts {
            vertices: 9,
            edges: 12,
            faces: 6,
            rings: 0
        }
        .genus()
        .is_none());
    }

    /// The manifoldness invariant, stated as "every edge in exactly two faces of
    /// a closed shell". A box missing one face is the canonical open shell, and
    /// the failure must surface as several independent defects rather than one
    /// vague one.
    #[test]
    fn a_missing_face_leaves_the_shell_open() {
        let (mut topo, _) = box_solid(1.0, 1.0, 1.0);
        let parts: Vec<FaceId> = topo.faces().ids().collect();
        let shell = topo.add_shell(parts[..5].to_vec()).expect("live faces");
        let solid = topo.add_solid(shell, vec![], body()).expect("live shell");
        let defects = validate_solid(&topo, solid, &tol());

        let open: Vec<&Defect> = defects
            .iter()
            .filter(|d| matches!(d, Defect::NonManifoldEdge { uses: 1, .. }))
            .collect();
        assert_eq!(
            open.len(),
            4,
            "the hole has four edges: {}",
            report(&defects)
        );
        assert!(
            defects
                .iter()
                .any(|d| matches!(d, Defect::NonGenericVertex { faces: 2, .. })),
            "its corners now touch two faces: {}",
            report(&defects)
        );
        assert!(
            defects
                .iter()
                .any(|d| matches!(d, Defect::EulerInconsistent { .. })),
            "V - E + F = 1 is no closed surface: {}",
            report(&defects)
        );
        // The volume of an open shell is meaningless, so no orientation defect
        // is reported on top — that would send the reader after the wrong thing.
        assert!(
            !defects
                .iter()
                .any(|d| matches!(d, Defect::InvertedShell { .. })),
            "{}",
            report(&defects)
        );
    }

    /// Orientability: the two faces sharing an edge must walk it in opposite
    /// directions. Flipping one face's sense breaks that on all four of its
    /// edges while leaving every count and every distance intact — so this is
    /// the defect only the orientation check can find.
    #[test]
    fn one_flipped_face_makes_the_shell_non_orientable() {
        let (mut topo, solid) = box_solid(1.0, 1.0, 1.0);
        let faces: Vec<FaceId> = topo
            .shell(outer_shell(&topo, solid))
            .expect("live")
            .faces()
            .to_vec();
        let flipped = variant_face(&mut topo, faces[0], Some(Orientation::Reversed), None);
        let shell = shell_with(&mut topo, &faces, faces[0], flipped);
        let broken = topo.add_solid(shell, vec![], body()).expect("live shell");

        let defects = validate_solid(&topo, broken, &tol());
        let inconsistent = defects
            .iter()
            .filter(|d| matches!(d, Defect::InconsistentOrientation { .. }))
            .count();
        assert_eq!(
            inconsistent,
            4,
            "one quad face has four edges: {}",
            report(&defects)
        );
        // Counts are untouched, so the global check cannot see this at all.
        assert!(
            !defects
                .iter()
                .any(|d| matches!(d, Defect::EulerInconsistent { .. })),
            "{}",
            report(&defects)
        );
    }

    /// "Normals consistently outward", checked by the divergence theorem rather
    /// than by a point-in-solid test. A shell built inside out is locally
    /// perfect: every edge still has two faces walked in opposite directions.
    #[test]
    fn an_inside_out_shell_is_caught_by_its_volume() {
        let mut topo = Topology::new();
        let square = rectangle(DVec2::ZERO, DVec2::ONE);
        let parts = add_prism(&mut topo, &[&square], 0.0, 1.0, 1, true);
        let shell = topo.add_shell(parts.faces).expect("live faces");
        let solid = topo.add_solid(shell, vec![], body()).expect("live shell");

        let defects = validate_solid(&topo, solid, &tol());
        assert_eq!(defects.len(), 1, "{}", report(&defects));
        assert!(
            matches!(defects[0], Defect::InvertedShell { volume, .. } if (volume + 1.0).abs() < 1e-12),
            "{}",
            report(&defects)
        );
    }

    /// And the mirror image: a void must point *into* the cavity, because a face
    /// normal points away from material. A void built like an outer shell
    /// measures positive and is exactly as wrong.
    #[test]
    fn a_void_whose_normals_point_outward_is_reported() {
        let mut topo = Topology::new();
        let outer = add_prism(
            &mut topo,
            &[&rectangle(DVec2::ZERO, DVec2::splat(2.0))],
            0.0,
            2.0,
            1,
            false,
        );
        let cavity = add_prism(
            &mut topo,
            &[&rectangle(DVec2::splat(0.5), DVec2::splat(1.5))],
            0.5,
            1.0,
            2,
            false, // not inverted: the bug
        );
        let outer_shell = topo.add_shell(outer.faces).expect("live");
        let void_shell = topo.add_shell(cavity.faces).expect("live");
        let solid = topo
            .add_solid(outer_shell, vec![void_shell], body())
            .expect("live shells");

        let defects = validate_solid(&topo, solid, &tol());
        assert_eq!(defects.len(), 1, "{}", report(&defects));
        assert!(
            matches!(
                defects[0],
                Defect::InvertedShell { shell, volume } if shell == void_shell && volume > 0.0
            ),
            "{}",
            report(&defects)
        );
        // The volume itself is the giveaway: 8 + 1 rather than 8 - 1.
        assert!((topo.solid_volume(solid).expect("live") - 9.0).abs() < 1e-12);
    }

    /// A loop must close through *shared vertices*, not merely coincident ones.
    /// Two edges meeting at the same point but through different vertices leave
    /// the shell torn along that seam with every distance check passing, which
    /// is why the check compares ids.
    #[test]
    fn a_loop_must_close_through_shared_vertices() {
        let mut topo = Topology::new();
        let corners = rectangle(DVec2::ZERO, DVec2::ONE);
        let mut vertices: Vec<VertexId> = corners
            .iter()
            .map(|p| topo.add_vertex(DVec3::new(p.x, p.y, 0.0), body()))
            .collect();
        // A duplicate of corner 0, at exactly the same point.
        let twin = topo.add_vertex(DVec3::ZERO, body());

        let mut uses = Vec::new();
        for j in 0..4 {
            let k = (j + 1) % 4;
            let from = vertices[j];
            // The last edge returns to the *twin* rather than to corner 0.
            let to = if k == 0 { twin } else { vertices[k] };
            let curve = Curve::Line(Line3::new(
                topo.vertex(from).expect("live").point(),
                topo.vertex(to).expect("live").point(),
            ));
            let edge = topo.add_edge(from, to, curve, body()).expect("live");
            uses.push(EdgeUse::new(edge, Orientation::Forward));
        }
        vertices.push(twin);
        let boundary = topo.add_loop(uses).expect("live edges");
        let surface =
            Surface::Plane(Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol()).expect("valid"));
        let face = topo
            .add_face(surface, Orientation::Forward, boundary, vec![], body())
            .expect("live loop");
        let shell = topo.add_shell(vec![face]).expect("live face");

        let defects = validate_shell(&topo, shell, &tol());
        assert!(
            defects
                .iter()
                .any(|d| matches!(d, Defect::OpenLoop { at: 3, .. })),
            "the seam is at the last use: {}",
            report(&defects)
        );
        assert!(
            defects.iter().any(|d| matches!(
                d,
                Defect::CoincidentVertices { distance, .. } if *distance == 0.0
            )),
            "and the twin is reported as its own defect: {}",
            report(&defects)
        );
    }

    /// Geometry and topology can drift apart in exactly one place: an edge whose
    /// curve does not end where its vertices say it does. Nothing else notices —
    /// the loop still closes, the counts are right, the shell is orientable.
    #[test]
    fn an_edge_whose_curve_misses_its_vertex_is_reported() {
        let (mut topo, solid) = box_solid(1.0, 1.0, 1.0);
        assert_valid(&topo, solid);

        // Same vertices, a curve that stops a centimetre short.
        let mut topo2 = Topology::new();
        let a = topo2.add_vertex(DVec3::ZERO, body());
        let b = topo2.add_vertex(DVec3::X, body());
        let short = Curve::Line(Line3::new(DVec3::ZERO, DVec3::new(0.99, 0.0, 0.0)));
        let edge = topo2.add_edge(a, b, short, body()).expect("live");
        let boundary = topo2
            .add_loop(vec![EdgeUse::new(edge, Orientation::Forward)])
            .expect("live");
        let surface =
            Surface::Plane(Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol()).expect("valid"));
        let face = topo2
            .add_face(surface, Orientation::Forward, boundary, vec![], body())
            .expect("live");
        let shell = topo2.add_shell(vec![face]).expect("live");

        let defects = validate_shell(&topo2, shell, &tol());
        assert!(
            defects.iter().any(|d| matches!(
                d,
                Defect::VertexOffCurve { vertex, distance, .. }
                    if *vertex == b && (*distance - 0.01).abs() < 1e-12
            )),
            "{}",
            report(&defects)
        );
        // Removing the vertex entirely is a different, worse failure.
        let corner = topo.vertices().ids().next().expect("non-empty");
        topo.remove_for_test(EntityRef::Vertex(corner));
        assert!(validate_solid(&topo, solid, &tol())
            .iter()
            .any(|d| matches!(
                d,
                Defect::Dangling {
                    target: EntityRef::Vertex(_),
                    ..
                }
            )),);
    }

    /// "Loops lie on their surface within tolerance". A corner lifted off the
    /// plane leaves every other invariant intact — the shell is still closed,
    /// orientable and correctly counted — so only this check can see it.
    #[test]
    fn a_loop_off_its_surface_is_reported() {
        let mut topo = Topology::new();
        let corners = [
            DVec3::ZERO,
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(1.0, 1.0, 0.05),
            DVec3::new(0.0, 1.0, 0.0),
        ];
        let vertices: Vec<VertexId> = corners
            .iter()
            .map(|&p| topo.add_vertex(p, body()))
            .collect();
        let uses: Vec<EdgeUse> = (0..4)
            .map(|j| {
                let k = (j + 1) % 4;
                let curve = Curve::Line(Line3::new(corners[j], corners[k]));
                let edge = topo
                    .add_edge(vertices[j], vertices[k], curve, body())
                    .expect("live");
                EdgeUse::new(edge, Orientation::Forward)
            })
            .collect();
        let boundary = topo.add_loop(uses).expect("live");
        let surface =
            Surface::Plane(Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol()).expect("valid"));
        let face = topo
            .add_face(surface, Orientation::Forward, boundary, vec![], body())
            .expect("live");
        let shell = topo.add_shell(vec![face]).expect("live");

        let defects = validate_shell(&topo, shell, &tol());
        let strays = defects
            .iter()
            .filter(|d| matches!(d, Defect::LoopOffSurface { .. }))
            .count();
        assert_eq!(
            strays,
            2,
            "the lifted corner belongs to two edges: {}",
            report(&defects)
        );
    }

    /// Why the on-surface check samples the *interior* of an edge and not only
    /// its ends. An arc whose endpoints sit exactly on the plane can bulge a
    /// third of a metre out of it, and endpoint-only sampling calls that face
    /// perfect. Mutation-checked: reducing `LOOP_SAMPLES` to 2 fails only this
    /// test, because every other edge in the suite is straight.
    #[test]
    fn a_curved_edge_is_checked_between_its_ends_too() {
        let ends = [DVec3::new(1.0, 0.0, 0.0), DVec3::new(0.0, 1.0, 0.0)];
        let bulge = DVec3::new(0.7, 0.7, 0.3);
        let arc = Arc::from_three_points(ends[0], bulge, ends[1], &tol()).expect("not collinear");

        let mut topo = Topology::new();
        let corners = [DVec3::ZERO, ends[0], ends[1]];
        let vertices: Vec<VertexId> = corners
            .iter()
            .map(|&p| topo.add_vertex(p, body()))
            .collect();
        let curves = [
            Curve::Line(Line3::new(corners[0], corners[1])),
            Curve::Arc(arc),
            Curve::Line(Line3::new(corners[2], corners[0])),
        ];
        let uses: Vec<EdgeUse> = (0..3)
            .map(|j| {
                let edge = topo
                    .add_edge(
                        vertices[j],
                        vertices[(j + 1) % 3],
                        curves[j].clone(),
                        body(),
                    )
                    .expect("live");
                EdgeUse::new(edge, Orientation::Forward)
            })
            .collect();
        let curved = uses[1].edge();
        let boundary = topo.add_loop(uses).expect("live");
        let face = topo
            .add_face(
                Surface::Plane(Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol()).expect("valid")),
                Orientation::Forward,
                boundary,
                vec![],
                body(),
            )
            .expect("live");
        let shell = topo.add_shell(vec![face]).expect("live");

        // Both ends of the arc are exactly on the plane, so nothing an
        // endpoint-only check looks at is wrong.
        assert!(arc.front().z.abs() < 1e-15 && arc.back().z.abs() < 1e-15);

        let defects = validate_shell(&topo, shell, &tol());
        let strays: Vec<&Defect> = defects
            .iter()
            .filter(|d| matches!(d, Defect::LoopOffSurface { .. }))
            .collect();
        assert_eq!(strays.len(), 1, "{}", report(&defects));
        assert!(
            matches!(
                strays[0],
                Defect::LoopOffSurface { edge, distance, .. }
                    if *edge == curved && *distance > 0.1
            ),
            "{}",
            report(&defects)
        );
        assert!(
            !defects
                .iter()
                .any(|d| matches!(d, Defect::VertexOffCurve { .. })),
            "the arc does end at its vertices: {}",
            report(&defects)
        );
    }

    /// A defect must not be reported *because of* another one. The volume of a
    /// shell that is not closed is arbitrary — here it comes out negative purely
    /// because the box sits below z = 0 — and reporting "normals point the wrong
    /// way" on top of "this shell has a hole in it" sends the reader after a
    /// problem that does not exist.
    #[test]
    fn a_broken_shell_is_not_also_accused_of_facing_inward() {
        let mut topo = Topology::new();
        let square = rectangle(DVec2::ZERO, DVec2::ONE);
        let parts = add_prism(&mut topo, &[&square], -5.0, 1.0, 1, false);
        let open: Vec<FaceId> = parts
            .faces
            .iter()
            .copied()
            .filter(|&f| f != parts.start_cap)
            .collect();
        let shell = topo.add_shell(open).expect("live faces");
        let solid = topo.add_solid(shell, vec![], body()).expect("live shell");

        assert!(
            topo.signed_volume(shell).expect("live") < 0.0,
            "this fixture is only meaningful if the open shell measures negative"
        );
        let defects = validate_solid(&topo, solid, &tol());
        assert!(
            defects
                .iter()
                .any(|d| matches!(d, Defect::NonManifoldEdge { .. })),
            "{}",
            report(&defects)
        );
        assert!(
            !defects
                .iter()
                .any(|d| matches!(d, Defect::InvertedShell { .. })),
            "the volume is meaningless here and must not be judged: {}",
            report(&defects)
        );
    }

    /// A pcurve is optional, but a recorded one that disagrees with its edge is
    /// worse than none: it is the version curved geometry will trust. The
    /// correct pcurve for the same edge must pass, or the check is just noise.
    #[test]
    fn a_pcurve_is_checked_against_the_edge_it_claims() {
        let plane = Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol()).expect("valid");
        let build = |pcurve: PCurve| -> Vec<Defect> {
            let mut topo = Topology::new();
            let a = topo.add_vertex(DVec3::ZERO, body());
            let b = topo.add_vertex(DVec3::new(1.0, 0.0, 0.0), body());
            let curve = Curve::Line(Line3::new(DVec3::ZERO, DVec3::new(1.0, 0.0, 0.0)));
            let edge = topo.add_edge(a, b, curve, body()).expect("live");
            let boundary = topo
                .add_loop(vec![EdgeUse::with_pcurve(
                    edge,
                    Orientation::Forward,
                    pcurve,
                )])
                .expect("live");
            let face = topo
                .add_face(
                    Surface::Plane(plane),
                    Orientation::Forward,
                    boundary,
                    vec![],
                    body(),
                )
                .expect("live");
            let shell = topo.add_shell(vec![face]).expect("live");
            validate_shell(&topo, shell, &tol())
        };

        let right = PCurve::Line(Line2::new(DVec2::ZERO, DVec2::new(1.0, 0.0)));
        assert!(
            !build(right)
                .iter()
                .any(|d| matches!(d, Defect::PCurveOffEdge { .. })),
            "the pcurve that does trace the edge must pass"
        );

        let wrong = PCurve::Line(Line2::new(DVec2::ZERO, DVec2::new(0.0, 1.0)));
        let defects = build(wrong);
        assert!(
            defects.iter().any(|d| matches!(
                d,
                Defect::PCurveOffEdge { distance, .. } if (*distance - 1.0).abs() < 1e-12
            )),
            "{}",
            report(&defects)
        );
    }

    /// Degenerate carriers are refused rather than measured: a collapsed edge
    /// and a collapsed surface both make every distance question meaningless,
    /// and answering one anyway is how a validator starts lying.
    #[test]
    fn degenerate_carriers_are_reported_not_measured() {
        let mut topo = Topology::new();
        let a = topo.add_vertex(DVec3::ZERO, body());
        let point = Curve::Line(Line3::new(DVec3::ZERO, DVec3::ZERO));
        let edge = topo.add_edge(a, a, point, body()).expect("live");
        let boundary = topo
            .add_loop(vec![EdgeUse::new(edge, Orientation::Forward)])
            .expect("live");
        // A plane squashed onto a line by a singular transform — the only way to
        // reach a degenerate surface, since `Plane::new` refuses to build one.
        let squashed = Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol())
            .expect("valid")
            .transformed(DAffine3::from_scale(DVec3::new(1.0, 0.0, 1.0)));
        let face = topo
            .add_face(
                Surface::Plane(squashed),
                Orientation::Forward,
                boundary,
                vec![],
                body(),
            )
            .expect("live");
        let shell = topo.add_shell(vec![face]).expect("live");

        let defects = validate_shell(&topo, shell, &tol());
        assert!(
            defects
                .iter()
                .any(|d| matches!(d, Defect::DegenerateCurve(_))),
            "{}",
            report(&defects)
        );
        assert!(
            defects
                .iter()
                .any(|d| matches!(d, Defect::DegenerateSurface(_))),
            "{}",
            report(&defects)
        );
        assert!(
            defects
                .iter()
                .any(|d| matches!(d, Defect::UndeterminedProjection { .. })),
            "a collapsed surface cannot answer a projection: {}",
            report(&defects)
        );
    }

    /// The cross-check `NameRole::generators` exists for: a name must agree with
    /// the adjacency the topology actually records. Renaming one face leaves the
    /// geometry perfect and every name on its boundary lying about where it came
    /// from — which is precisely the failure that made FreeCAD's topological
    /// naming unreliable.
    #[test]
    fn a_name_must_match_the_adjacency_it_claims() {
        let (mut topo, solid) = box_solid(1.0, 1.0, 1.0);
        let faces: Vec<FaceId> = topo
            .shell(outer_shell(&topo, solid))
            .expect("live")
            .faces()
            .to_vec();
        let renamed = variant_face(
            &mut topo,
            faces[0],
            None,
            Some(PersistentName::new(
                FeatureId::new(1),
                NameRole::Face(FaceRole::Sweep { profile_edge: 99 }),
            )),
        );
        let shell = shell_with(&mut topo, &faces, faces[0], renamed);
        let broken = topo.add_solid(shell, vec![], body()).expect("live");

        let defects = validate_solid(&topo, broken, &tol());
        let edges = defects
            .iter()
            .filter(|d| matches!(d, Defect::NameAdjacencyMismatch(EntityRef::Edge(_))))
            .count();
        let vertices = defects
            .iter()
            .filter(|d| matches!(d, Defect::NameAdjacencyMismatch(EntityRef::Vertex(_))))
            .count();
        assert_eq!(
            edges,
            4,
            "the renamed face has four edges: {}",
            report(&defects)
        );
        assert_eq!(vertices, 4, "and four corners: {}", report(&defects));
        assert!(
            !defects
                .iter()
                .any(|d| matches!(d, Defect::InconsistentOrientation { .. })),
            "the geometry is untouched: {}",
            report(&defects)
        );
    }

    /// Arity is part of a name: a face named as an edge, or a solid not named
    /// `Body`, is a name that will resolve to the wrong kind of entity after a
    /// rebuild.
    #[test]
    fn a_name_of_the_wrong_arity_is_reported() {
        let (mut topo, solid) = box_solid(1.0, 1.0, 1.0);
        let shell = outer_shell(&topo, solid);
        let mislabelled = topo
            .add_solid(
                shell,
                vec![],
                PersistentName::new(
                    FeatureId::new(1),
                    NameRole::Face(FaceRole::Cap(CapEnd::Start)),
                ),
            )
            .expect("live shell");
        assert!(validate_solid(&topo, mislabelled, &tol())
            .contains(&Defect::NameRoleMismatch(EntityRef::Solid(mislabelled))),);

        let faces: Vec<FaceId> = topo.shell(shell).expect("live").faces().to_vec();
        let edge_named = variant_face(
            &mut topo,
            faces[0],
            None,
            Some(PersistentName::new(
                FeatureId::new(1),
                NameRole::edge(
                    FaceRole::Cap(CapEnd::Start),
                    FaceRole::Sweep { profile_edge: 0 },
                )
                .expect("distinct"),
            )),
        );
        let broken_shell = shell_with(&mut topo, &faces, faces[0], edge_named);
        let broken = topo.add_solid(broken_shell, vec![], body()).expect("live");
        assert!(validate_solid(&topo, broken, &tol())
            .contains(&Defect::NameRoleMismatch(EntityRef::Face(edge_named))),);
    }

    /// Validation must survive being handed rubble: a handle into nothing, or a
    /// shell whose faces have been deleted out from under it. Reporting is the
    /// whole job, so it may not panic and may not return "valid".
    #[test]
    fn missing_entities_are_reported_rather_than_assumed() {
        let (mut topo, solid) = box_solid(1.0, 1.0, 1.0);
        let nowhere = SolidId::from_entity(EntityId::new(404, 0));
        assert_eq!(
            validate_solid(&topo, nowhere, &tol()),
            vec![Defect::Unknown(EntityRef::Solid(nowhere))]
        );
        let no_shell = ShellId::from_entity(EntityId::new(404, 0));
        assert_eq!(
            validate_shell(&topo, no_shell, &tol()),
            vec![Defect::Unknown(EntityRef::Shell(no_shell))]
        );

        let shell = outer_shell(&topo, solid);
        let face = topo.shell(shell).expect("live").faces()[0];
        topo.remove_for_test(EntityRef::Face(face));
        let defects = validate_solid(&topo, solid, &tol());
        assert!(
            defects.contains(&Defect::Dangling {
                owner: EntityRef::Shell(shell),
                target: EntityRef::Face(face),
            }),
            "{}",
            report(&defects)
        );
        assert!(euler_counts(&topo, shell).is_none());

        let (mut topo, solid) = box_solid(1.0, 1.0, 1.0);
        let edge = topo.edges().ids().next().expect("non-empty");
        topo.remove_for_test(EntityRef::Edge(edge));
        let defects = validate_solid(&topo, solid, &tol());
        assert!(
            defects.iter().any(|d| matches!(
                d,
                Defect::Dangling {
                    target: EntityRef::Edge(_),
                    ..
                }
            )),
            "{}",
            report(&defects)
        );
    }

    /// A hole ring wound the same way as its outer loop stops subtracting: the
    /// cap's area becomes the sum rather than the difference, and the solid's
    /// volume goes up when a hole is punched through it.
    #[test]
    fn a_hole_wound_the_wrong_way_is_caught_by_the_volume() {
        let outer = rectangle(DVec2::ZERO, DVec2::splat(4.0));
        let correct = hole(DVec2::splat(1.0), DVec2::splat(3.0));
        let (topo, solid) = prism(&outer, &[&correct], 2.0);
        assert_valid(&topo, solid);
        assert!((topo.solid_volume(solid).expect("live") - 24.0).abs() < 1e-12);

        // The same ring wound anticlockwise, i.e. as if it were a second outer
        // boundary. Every *local* check still passes — each edge has two faces
        // walking it in opposite directions, the counts still give genus 1 — so
        // only the winding check can see it, and the volume shows what it costs.
        let backwards = rectangle(DVec2::splat(1.0), DVec2::splat(3.0));
        let (topo, solid) = prism(&outer, &[&backwards], 2.0);
        let defects = validate_solid(&topo, solid, &tol());
        let reversed = defects
            .iter()
            .filter(|d| matches!(d, Defect::LoopWindingReversed { outer: false, .. }))
            .count();
        assert_eq!(reversed, 2, "one hole on each cap: {}", report(&defects));
        assert!(
            !defects
                .iter()
                .any(|d| matches!(d, Defect::InconsistentOrientation { .. })),
            "the shell is still locally orientable: {}",
            report(&defects)
        );
        assert!(
            topo.solid_volume(solid).expect("live") > 24.0,
            "punching this hole *added* material, which is the damage"
        );
    }

    /// Diagnostics are read by humans and must name the entity and the measured
    /// number — "0.004 m out" is a modelling mistake, "1e-9 m out" is a
    /// tolerance that wants raising, and `Debug` output distinguishes neither.
    #[test]
    fn defects_describe_themselves() {
        let vertex = VertexId::from_entity(EntityId::new(3, 1));
        let edge = EdgeId::from_entity(EntityId::new(4, 0));
        let shown = Defect::VertexOffCurve {
            edge,
            vertex,
            distance: 0.25,
        }
        .to_string();
        assert!(shown.contains("vertex 3v1"), "{shown}");
        assert!(shown.contains("0.25"), "{shown}");

        let counts = EulerCounts {
            vertices: 8,
            edges: 12,
            faces: 5,
            rings: 0,
        };
        let shown = Defect::EulerInconsistent {
            shell: ShellId::from_entity(EntityId::new(0, 0)),
            counts,
        }
        .to_string();
        assert!(shown.contains("V8 - E12 + F5"), "{shown}");
        assert_eq!(
            EntityRef::Face(FaceId::from_entity(EntityId::new(2, 5))).to_string(),
            "face 2v5"
        );
    }
}
