//! The `TOPO` chunk: the six B-rep arenas. Task `F1`, PERSISTENCE.md §4.2.
//!
//! ```text
//! vertices  arena of { point | name }
//! edges     arena of { start | end | curve | name }
//! loops     arena of [ edge | orientation | pcurve? ]
//! faces     arena of { surface | orientation | outer | inners | name }
//! shells    arena of [ face ]
//! solids    arena of { outer | voids | name }
//! ```
//!
//! Downward order, the order [`entity`](crate::kernel::topo::entity) declares
//! and the order a reader of the file wants: a handle is always defined before
//! the entities that hold it. Nothing *depends* on that — the arenas are
//! assembled whole and their handles are resolved by
//! [`validate_solid`](crate::kernel::topo::validate_solid) afterwards — but a
//! format whose declaration order contradicts its own type's is a format
//! somebody eventually reads backwards.
//!
//! ## The arc is reserved, not stored
//!
//! Every curve goes through [`put_curve`] / [`take_curve`], one function each
//! way, and both **refuse** [`Curve::Arc`]. That is not an oversight and it is
//! not "not implemented yet":
//!
//! - `Arc::new` re-derives its own basis, so an arc written today would not
//!   compare equal to the arc read back, and §4.3.4's `decode(encode(s)) == s`
//!   would be false for a file that saved without a word. Measured before this
//!   row: 184 869 of 200 000 random arcs came back changed (`PLAN.md`, `F1`).
//! - No production path can put one in a `Topology` anyway. The only two
//!   `Topology::add_edge` calls outside tests are in
//!   `crate/src/kernel/ops/extrude.rs`, and both take their curve from `chord`,
//!   which returns `Curve::Line` unconditionally for caps and laterals alike; a
//!   drawn curve lives as a point list in `CurveStore` and never reaches
//!   topology.
//!
//! So the tag is spent and the variant is refused, which is the
//! backwards-compatible direction (`AGENTS.md` invariant 8): *accepting* a form
//! later is additive, withdrawing one is not. Whichever row first makes an arc
//! reachable — a curved profile edge, a Circle tool that mints topology — lands
//! the exact rebuild in `crate/src/kernel/geom/arc.rs` and this codec arm
//! together.
//!
//! ## The boolean face role is additive, at version 1 (`TOOL-108`)
//!
//! [`FaceRole::Boolean`] joined `Cap` and `Sweep` when `subtract` stopped
//! borrowing sweep ordinals for the faces it mints on the cut (**D84**), and it
//! takes face-role tag `2` beside them. It lands here rather than in a row of
//! its own because the two are one change: the variant and this `match` are in
//! one crate, so a tree that has the first without the second does not compile.
//!
//! **The version answer is `7.2`'s** (see [`doc`](super::doc), which spells the
//! same reasoning out at length): [`SchemaVersion::CURRENT`](super::SchemaVersion)
//! stays at **1** and `fixtures/v1.aurora` is untouched, because no file written
//! before this row can contain the new tag — nothing outside `subtract`'s own
//! tests has ever called it, so no boolean face has ever reached a `Document`,
//! let alone a file. No byte position that exists in a v1 file changes meaning,
//! and a document that has no boolean face still encodes to the bytes it did
//! yesterday. A bump costs a frozen fixture, a widened window and a migration
//! arm, and P6 says to spend those when a *released* file's bytes change
//! meaning — which is not this.

use super::bytes::{put_dvec2, put_dvec3, put_f64, put_present, put_u32, put_u8, Reader};
use super::error::{LoadError, Part, SaveError};
use super::wire::{
    put_arena, put_count, put_entities, put_entity, take_arena, take_count, take_entities,
    take_entity, take_len,
};
use crate::kernel::geom::{Line2, Line3, Plane};
use crate::kernel::tol::Tolerance;
use crate::kernel::topo::entity::{Edge, EdgeUse, Face, Loop, Orientation, Shell, Solid, Vertex};
use crate::kernel::topo::handle::{EdgeId, FaceId, LoopId, ShellId, VertexId};
use crate::kernel::topo::id::{CapEnd, FaceRole, FeatureId, NameRole, PersistentName};
use crate::kernel::topo::store::Arena;
use crate::kernel::topo::{Curve, Heightfield, PCurve, Surface, TopoHandle, Topology};

/// Fewest bytes one edge use can occupy: an edge handle, an orientation tag and
/// a pcurve presence flag.
const EDGE_USE_BYTES: usize = 4 + 4 + 1 + 1;

/// Fewest bytes one [`FaceRole`] can occupy: its tag, plus the smallest payload
/// any variant has (a [`CapEnd`] tag).
const FACE_ROLE_BYTES: usize = 1 + 1;

/// Encode a topology.
pub(super) fn encode(topology: &Topology) -> Result<Vec<u8>, SaveError> {
    let mut out = Vec::new();

    let vertices = topology.vertices();
    put_arena(
        &mut out,
        Part::Vertices,
        vertices.slots(),
        vertices.free_list(),
        put_vertex,
    )?;

    let edges = topology.edges();
    put_arena(
        &mut out,
        Part::Edges,
        edges.slots(),
        edges.free_list(),
        put_edge,
    )?;

    let loops = topology.loops();
    put_arena(
        &mut out,
        Part::Loops,
        loops.slots(),
        loops.free_list(),
        put_loop,
    )?;

    let faces = topology.faces();
    put_arena(
        &mut out,
        Part::Faces,
        faces.slots(),
        faces.free_list(),
        put_face,
    )?;

    let shells = topology.shells();
    put_arena(
        &mut out,
        Part::Shells,
        shells.slots(),
        shells.free_list(),
        put_shell,
    )?;

    let solids = topology.solids();
    put_arena(
        &mut out,
        Part::Solids,
        solids.slots(),
        solids.free_list(),
        put_solid,
    )?;

    Ok(out)
}

/// Decode a topology, structurally.
///
/// `tolerance` is the decoded document's, and it reaches here for one reason:
/// [`Plane::new`] is a checked constructor and takes one (invariant 4). It
/// stores the axes it was given, so a plane rebuilt through it is the plane that
/// was saved.
pub(super) fn decode(payload: &[u8], tolerance: &Tolerance) -> Result<Topology, LoadError> {
    let mut reader = Reader::new(payload);

    let vertices = take_typed_arena(&mut reader, Part::Vertices, take_vertex)?;
    let edges = take_typed_arena(&mut reader, Part::Edges, take_edge)?;
    let loops = take_typed_arena(&mut reader, Part::Loops, take_loop)?;
    let faces = take_typed_arena(&mut reader, Part::Faces, |reader| {
        take_face(reader, tolerance)
    })?;
    let shells = take_typed_arena(&mut reader, Part::Shells, take_shell)?;
    let solids = take_typed_arena(&mut reader, Part::Solids, take_solid)?;

    if reader.remaining() != 0 {
        return Err(LoadError::TrailingBytes {
            part: Part::Topology,
            extra: reader.remaining(),
        });
    }

    Ok(Topology::from_arenas(
        vertices, edges, loops, faces, shells, solids,
    ))
}

/// The largest [`FeatureId`] any name in this topology carries, or `None` if it
/// holds no named entity.
///
/// `HEAD`'s feature counter is cross-checked against this on load: a counter
/// behind the file mints a [`PersistentName`] that already names something, and
/// that is a silent corruption of the one reference that survives a
/// regeneration (PERSISTENCE.md §2).
pub(super) fn highest_feature(topology: &Topology) -> Option<u32> {
    let vertices = topology.vertices().iter().map(|(_, v)| v.name());
    let edges = topology.edges().iter().map(|(_, e)| e.name());
    let faces = topology.faces().iter().map(|(_, f)| f.name());
    let solids = topology.solids().iter().map(|(_, s)| s.name());
    vertices
        .chain(edges)
        .chain(faces)
        .chain(solids)
        .map(|name| name.from().get())
        .max()
}

/// Read one arena and rebuild it, reporting which one failed.
fn take_typed_arena<I: TopoHandle, T>(
    reader: &mut Reader<'_>,
    part: Part,
    value: impl FnMut(&mut Reader<'_>) -> Result<T, LoadError>,
) -> Result<Arena<I, T>, LoadError> {
    let (slots, free) = take_arena(reader, part, value)?;
    Arena::from_raw_parts(slots, free).ok_or(LoadError::MalformedArena { part })
}

// -- entities -----------------------------------------------------------------

fn put_vertex(out: &mut Vec<u8>, vertex: &Vertex) -> Result<(), SaveError> {
    put_dvec3(out, vertex.point());
    put_name(out, vertex.name());
    Ok(())
}

fn take_vertex(reader: &mut Reader<'_>) -> Result<Vertex, LoadError> {
    let point = reader.dvec3()?;
    Ok(Vertex::new(point, take_name(reader)?))
}

fn put_edge(out: &mut Vec<u8>, edge: &Edge) -> Result<(), SaveError> {
    put_entity(out, edge.start().entity());
    put_entity(out, edge.end().entity());
    put_curve(out, edge.curve())?;
    put_name(out, edge.name());
    Ok(())
}

fn take_edge(reader: &mut Reader<'_>) -> Result<Edge, LoadError> {
    let start = VertexId::from_entity(take_entity(reader)?);
    let end = VertexId::from_entity(take_entity(reader)?);
    let curve = take_curve(reader)?;
    Ok(Edge::new(start, end, curve, take_name(reader)?))
}

fn put_loop(out: &mut Vec<u8>, cycle: &Loop) -> Result<(), SaveError> {
    put_count(out, Part::Loops, cycle.uses().len())?;
    for edge_use in cycle.uses() {
        put_entity(out, edge_use.edge().entity());
        put_u8(out, orientation_tag(edge_use.orientation()));
        put_present(out, edge_use.pcurve().is_some());
        if let Some(pcurve) = edge_use.pcurve() {
            put_pcurve(out, pcurve);
        }
    }
    Ok(())
}

fn take_loop(reader: &mut Reader<'_>) -> Result<Loop, LoadError> {
    let count = take_len(reader, Part::Loops, EDGE_USE_BYTES)?;
    let mut uses = Vec::with_capacity(count);
    for _ in 0..count {
        let edge = EdgeId::from_entity(take_entity(reader)?);
        let orientation = take_orientation(reader)?;
        uses.push(if reader.present(Part::Optional)? {
            EdgeUse::with_pcurve(edge, orientation, take_pcurve(reader)?)
        } else {
            EdgeUse::new(edge, orientation)
        });
    }
    Ok(Loop::new(uses))
}

fn put_face(out: &mut Vec<u8>, face: &Face) -> Result<(), SaveError> {
    put_surface(out, face.surface());
    put_u8(out, orientation_tag(face.orientation()));
    put_entity(out, face.outer().entity());
    put_entities(out, Part::Faces, face.inners().iter().map(|id| id.entity()))?;
    put_name(out, face.name());
    Ok(())
}

fn take_face(reader: &mut Reader<'_>, tolerance: &Tolerance) -> Result<Face, LoadError> {
    let surface = take_surface(reader, tolerance)?;
    let orientation = take_orientation(reader)?;
    let outer = LoopId::from_entity(take_entity(reader)?);
    let inners = take_entities(reader, Part::Faces)?
        .into_iter()
        .map(LoopId::from_entity)
        .collect();
    Ok(Face::new(
        surface,
        orientation,
        outer,
        inners,
        take_name(reader)?,
    ))
}

fn put_shell(out: &mut Vec<u8>, shell: &Shell) -> Result<(), SaveError> {
    put_entities(
        out,
        Part::Shells,
        shell.faces().iter().map(|id| id.entity()),
    )
}

fn take_shell(reader: &mut Reader<'_>) -> Result<Shell, LoadError> {
    Ok(Shell::new(
        take_entities(reader, Part::Shells)?
            .into_iter()
            .map(FaceId::from_entity)
            .collect(),
    ))
}

fn put_solid(out: &mut Vec<u8>, solid: &Solid) -> Result<(), SaveError> {
    put_entity(out, solid.outer().entity());
    put_entities(
        out,
        Part::Solids,
        solid.voids().iter().map(|id| id.entity()),
    )?;
    put_name(out, solid.name());
    Ok(())
}

fn take_solid(reader: &mut Reader<'_>) -> Result<Solid, LoadError> {
    let outer = ShellId::from_entity(take_entity(reader)?);
    let voids = take_entities(reader, Part::Solids)?
        .into_iter()
        .map(ShellId::from_entity)
        .collect();
    Ok(Solid::new(outer, voids, take_name(reader)?))
}

// -- orientation --------------------------------------------------------------

const fn orientation_tag(orientation: Orientation) -> u8 {
    match orientation {
        Orientation::Forward => 0,
        Orientation::Reversed => 1,
    }
}

fn take_orientation(reader: &mut Reader<'_>) -> Result<Orientation, LoadError> {
    Ok(if reader.tag(Part::Orientation, 2)? == 0 {
        Orientation::Forward
    } else {
        Orientation::Reversed
    })
}

// -- carriers -----------------------------------------------------------------

/// Write an edge's curve. Tag `1` is [`Curve::Arc`]'s and is **reserved** — see
/// the module header for the measurement behind that.
fn put_curve(out: &mut Vec<u8>, curve: &Curve) -> Result<(), SaveError> {
    match curve {
        Curve::Line(line) => {
            put_u8(out, 0);
            put_dvec3(out, line.start);
            put_dvec3(out, line.end);
            Ok(())
        }
        Curve::Arc(_) => Err(SaveError::ReservedCurve),
    }
}

fn take_curve(reader: &mut Reader<'_>) -> Result<Curve, LoadError> {
    if reader.tag(Part::Curve, 2)? == 1 {
        return Err(LoadError::ReservedCurve);
    }
    let start = reader.dvec3()?;
    let end = reader.dvec3()?;
    Ok(Curve::Line(Line3::new(start, end)))
}

fn put_pcurve(out: &mut Vec<u8>, pcurve: &PCurve) {
    match pcurve {
        PCurve::Line(line) => {
            put_u8(out, 0);
            put_dvec2(out, line.start);
            put_dvec2(out, line.end);
        }
    }
}

fn take_pcurve(reader: &mut Reader<'_>) -> Result<PCurve, LoadError> {
    reader.tag(Part::PCurve, 1)?;
    let start = reader.dvec2()?;
    let end = reader.dvec2()?;
    Ok(PCurve::Line(Line2::new(start, end)))
}

fn put_surface(out: &mut Vec<u8>, surface: &Surface) {
    match surface {
        Surface::Plane(plane) => {
            put_u8(out, 0);
            put_dvec3(out, plane.origin());
            put_dvec3(out, plane.u_axis());
            put_dvec3(out, plane.v_axis());
        }
        Surface::Heightfield(grid) => {
            put_u8(out, 1);
            put_dvec3(out, grid.origin());
            let (dx, dy) = grid.spacing();
            put_f64(out, dx);
            put_f64(out, dy);
            let (cols, rows) = grid.dimensions();
            put_u32(out, cols as u32);
            put_u32(out, rows as u32);
            let elevations = grid.elevations();
            put_count(out, Part::Surface, elevations.len())
                .expect("an existing grid's length already fit a u32");
            for &z in elevations {
                put_f64(out, z);
            }
        }
    }
}

/// Rebuild a face's surface. A plane goes through [`Plane::new`], which stores
/// the axes it is given — skew and unequal lengths included, because a face's
/// parameterisation is its own (see `geom/plane.rs`) — and a heightfield
/// through [`Heightfield::new`], which holds the elevations it is given
/// verbatim. What each refuses is a reading of its numbers that is not a
/// surface at all, which is exactly what the checked constructors exist to
/// say: the round trip is exact because both store rather than re-derive.
fn take_surface(reader: &mut Reader<'_>, tolerance: &Tolerance) -> Result<Surface, LoadError> {
    match reader.tag(Part::Surface, 2)? {
        0 => {
            let origin = reader.dvec3()?;
            let u_axis = reader.dvec3()?;
            let v_axis = reader.dvec3()?;
            let plane = Plane::new(origin, u_axis, v_axis, tolerance)
                .ok_or(LoadError::Refused { part: Part::Plane })?;
            Ok(Surface::Plane(plane))
        }
        _ => {
            let origin = reader.dvec3()?;
            let dx = reader.f64()?;
            let dy = reader.f64()?;
            let cols = reader.u32()? as usize;
            let rows = reader.u32()? as usize;
            let declared = reader.u32()?;
            // Eight bytes per elevation is the exact stride, so the guard is
            // also the completeness check: a count the remaining bytes cannot
            // hold is `ImplausibleCount`, never a surprise end-of-input halfway
            // through the loop (§4.3.3).
            let count = take_count(reader, Part::Surface, declared, 8)?;
            let mut z = Vec::with_capacity(count);
            for _ in 0..count {
                z.push(reader.f64()?);
            }
            let grid =
                Heightfield::new(origin, dx, dy, cols, rows, z).ok_or(LoadError::Refused {
                    part: Part::Surface,
                })?;
            Ok(Surface::Heightfield(grid))
        }
    }
}

// -- persistent names ---------------------------------------------------------

fn put_name(out: &mut Vec<u8>, name: PersistentName) {
    put_u32(out, name.from().get());
    match name.role() {
        NameRole::Body => put_u8(out, 0),
        NameRole::Face(role) => {
            put_u8(out, 1);
            put_face_role(out, role);
        }
        NameRole::Edge { faces } => {
            put_u8(out, 2);
            put_face_set(out, faces.generators());
        }
        NameRole::Vertex { faces } => {
            put_u8(out, 3);
            put_face_set(out, faces.generators());
        }
    }
}

/// Read a name, rebuilding an edge's or a vertex's generator set through
/// [`NameRole::edge_of`] / [`NameRole::vertex_of`].
///
/// Those are the checked constructors, and going through them is what keeps a
/// decoded name **canonical**: they sort, and they refuse a duplicate, an arity
/// below the dimension's minimum, or one past [`FaceSet::MAX`]. A stored set is
/// already sorted, so sorting it again is the identity — which is exactly why
/// the round trip is exact rather than merely close.
fn take_name(reader: &mut Reader<'_>) -> Result<PersistentName, LoadError> {
    let feature = FeatureId::new(reader.u32()?);
    let role = match reader.tag(Part::NameRole, 4)? {
        0 => NameRole::Body,
        1 => NameRole::Face(take_face_role(reader)?),
        2 => NameRole::edge_of(&take_face_set(reader)?).ok_or(LoadError::Refused {
            part: Part::FaceSet,
        })?,
        _ => NameRole::vertex_of(&take_face_set(reader)?).ok_or(LoadError::Refused {
            part: Part::FaceSet,
        })?,
    };
    Ok(PersistentName::new(feature, role))
}

fn put_face_role(out: &mut Vec<u8>, role: FaceRole) {
    match role {
        FaceRole::Cap(end) => {
            put_u8(out, 0);
            put_u8(
                out,
                match end {
                    CapEnd::Start => 0,
                    CapEnd::End => 1,
                },
            );
        }
        FaceRole::Sweep { profile_edge } => {
            put_u8(out, 1);
            put_u32(out, profile_edge);
        }
        FaceRole::Boolean { operand_face } => {
            put_u8(out, 2);
            put_u32(out, operand_face);
        }
    }
}

fn take_face_role(reader: &mut Reader<'_>) -> Result<FaceRole, LoadError> {
    Ok(match reader.tag(Part::FaceRole, 3)? {
        0 => FaceRole::Cap(if reader.tag(Part::CapEnd, 2)? == 0 {
            CapEnd::Start
        } else {
            CapEnd::End
        }),
        1 => FaceRole::Sweep {
            profile_edge: reader.u32()?,
        },
        _ => FaceRole::Boolean {
            operand_face: reader.u32()?,
        },
    })
}

fn put_face_set(out: &mut Vec<u8>, generators: &[FaceRole]) {
    // A `u8` count, not the format's usual `u32`: `FaceSet::MAX` is 4, the
    // constructor refuses anything past it, and raising that constant must not
    // need a schema bump — 255 is room D27 will not exhaust.
    put_u8(out, generators.len() as u8);
    for &role in generators {
        put_face_role(out, role);
    }
}

fn take_face_set(reader: &mut Reader<'_>) -> Result<Vec<FaceRole>, LoadError> {
    let declared = reader.u8()?;
    let count = take_count(reader, Part::FaceSet, u32::from(declared), FACE_ROLE_BYTES)?;
    let mut faces = Vec::with_capacity(count);
    for _ in 0..count {
        faces.push(take_face_role(reader)?);
    }
    Ok(faces)
}

#[cfg(test)]
mod surface_tests {
    use super::*;
    use glam::DVec3;

    fn saddle() -> Heightfield {
        // z = xy/12 on a 4x3 cell: interpolates exactly, twists, and is not
        // symmetric, so a transposed or re-derived read cannot pass by luck.
        Heightfield::new(
            DVec3::new(100.0, -40.0, 7.0),
            4.0,
            3.0,
            2,
            2,
            vec![0.0, 1.0, -2.0, 0.5],
        )
        .expect("a 2x2 grid")
    }

    /// §4.3.4's `decode(encode(s)) == s` at the carrier this row added, with
    /// the byte layout pinned beside it: tag 1, the header, then the
    /// elevations row-major. A codec that re-derived anything (a re-sorted
    /// grid, a recomputed spacing) would fail the equality; a layout change
    /// fails the length, which is the sum a reader of the format can check.
    #[test]
    fn a_heightfield_surface_round_trips_byte_identically() {
        let surface = Surface::Heightfield(saddle());
        let mut out = Vec::new();
        put_surface(&mut out, &surface);
        // 1 tag + 3 origin + 2 spacing + 2 dims + 1 count + 4 elevations.
        assert_eq!(out.len(), 1 + 24 + 16 + 8 + 4 + 32);
        assert_eq!(out[0], 1, "the heightfield takes surface tag 1");

        let back = take_surface(&mut Reader::new(&out), &Tolerance::default())
            .expect("a surface this build wrote");
        assert_eq!(back, surface);
        // And the re-encode is the same bytes: determinism is the property
        // §4.3.1 actually states, and equality of values only implies it.
        let mut again = Vec::new();
        put_surface(&mut again, &back);
        assert_eq!(again, out);
    }

    /// The plane arm must not move: tag 0, the same nine numbers, and a tag
    /// bound that now admits exactly two variants. The existing fixture pins
    /// the file format end to end; this pins the arm the new variant sits
    /// beside, which the fixture's age cannot cover.
    #[test]
    fn a_plane_surface_keeps_its_tag_and_layout() {
        let surface = Surface::Plane(
            Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &Tolerance::default()).expect("valid"),
        );
        let mut out = Vec::new();
        put_surface(&mut out, &surface);
        assert_eq!(out.len(), 1 + 72);
        assert_eq!(out[0], 0);
        let back = take_surface(&mut Reader::new(&out), &Tolerance::default())
            .expect("a surface this build wrote");
        assert_eq!(back, surface);

        // Tag 2 is refused as unknown, not read as a heightfield.
        let error = take_surface(&mut Reader::new(&[2u8; 1]), &Tolerance::default())
            .expect_err("tag 2 is unknown");
        assert!(matches!(
            error,
            LoadError::UnknownVariant {
                part: Part::Surface,
                tag: 2
            }
        ));
    }

    /// A malformed grid is refused by the *constructor*, not by an ad-hoc
    /// check here: the count disagreeing with the dimensions, a non-finite
    /// elevation, and a count that cannot fit the remaining bytes all land as
    /// typed refusals, never a panic and never a half-read.
    #[test]
    fn a_heightfield_surface_refuses_a_malformed_grid() {
        let good = |cols: u32, rows: u32, count: u32, z: &[f64]| -> Vec<u8> {
            let mut out = vec![1u8];
            put_dvec3(&mut out, DVec3::ZERO);
            put_f64(&mut out, 1.0);
            put_f64(&mut out, 1.0);
            put_u32(&mut out, cols);
            put_u32(&mut out, rows);
            put_u32(&mut out, count);
            for &h in z {
                put_f64(&mut out, h);
            }
            out
        };

        // 2x2 declared, 3 elevations given.
        let bytes = good(2, 2, 3, &[0.0; 3]);
        assert!(matches!(
            take_surface(&mut Reader::new(&bytes), &Tolerance::default()),
            Err(LoadError::Refused {
                part: Part::Surface
            })
        ));
        // A NaN elevation.
        let bytes = good(2, 2, 4, &[0.0, 1.0, f64::NAN, 2.0]);
        assert!(matches!(
            take_surface(&mut Reader::new(&bytes), &Tolerance::default()),
            Err(LoadError::Refused {
                part: Part::Surface
            })
        ));
        // The declared count cannot fit the bytes that remain (§4.3.3).
        let bytes = good(2, 2, u32::MAX, &[0.0; 4]);
        assert!(matches!(
            take_surface(&mut Reader::new(&bytes), &Tolerance::default()),
            Err(LoadError::ImplausibleCount { .. })
        ));
        // A zero spacing is not a grid.
        let mut bytes = good(2, 2, 4, &[0.0; 4]);
        bytes[25..33].copy_from_slice(&0.0f64.to_le_bytes());
        assert!(matches!(
            take_surface(&mut Reader::new(&bytes), &Tolerance::default()),
            Err(LoadError::Refused {
                part: Part::Surface
            })
        ));
    }
}

#[cfg(test)]
mod face_role_tests {
    use super::*;

    fn round_trip(role: FaceRole) -> (Vec<u8>, FaceRole) {
        let mut out = Vec::new();
        put_face_role(&mut out, role);
        let mut reader = Reader::new(&out);
        let read = take_face_role(&mut reader).expect("a role this build wrote");
        assert_eq!(
            reader.remaining(),
            0,
            "the reader consumed exactly the role"
        );
        (out, read)
    }

    /// §4.3.4's `decode(encode(s)) == s`, at the one type `TOOL-108` widened.
    /// The boolean role is the row's addition; the other two are here because a
    /// codec change that quietly moved an existing tag would be the expensive
    /// kind of mistake, and only asserting the new arm would not catch it.
    #[test]
    fn every_face_role_round_trips_under_its_own_tag() {
        for (role, tag) in [
            (FaceRole::Cap(CapEnd::Start), 0u8),
            (FaceRole::Cap(CapEnd::End), 0),
            (FaceRole::Sweep { profile_edge: 7 }, 1),
            (
                FaceRole::Sweep {
                    profile_edge: u32::MAX,
                },
                1,
            ),
            (FaceRole::Boolean { operand_face: 0 }, 2),
            (
                FaceRole::Boolean {
                    operand_face: u32::MAX,
                },
                2,
            ),
        ] {
            let (bytes, read) = round_trip(role);
            assert_eq!(read, role, "{role:?} came back changed");
            assert_eq!(bytes[0], tag, "{role:?} moved off tag {tag}");
        }
    }

    /// A cut face and a swept face with the same ordinal are different names,
    /// and the file has to keep them apart — the whole point of the variant
    /// (**D84**) would be lost if the codec flattened them back together.
    #[test]
    fn a_boolean_role_is_not_stored_as_the_sweep_with_its_ordinal() {
        let (cut, _) = round_trip(FaceRole::Boolean { operand_face: 3 });
        let (swept, _) = round_trip(FaceRole::Sweep { profile_edge: 3 });
        assert_ne!(cut, swept);
        assert_eq!(cut.len(), swept.len(), "same payload, different tag");
    }

    /// A tag past what this build knows is refused rather than taken for the
    /// last variant — the property `Reader::tag` exists for, restated here
    /// because this row is what moved the bound from 2 to 3.
    #[test]
    fn a_face_role_tag_from_a_newer_build_is_refused() {
        let bytes = [3u8, 0, 0, 0, 0];
        let error = take_face_role(&mut Reader::new(&bytes)).expect_err("tag 3 is unknown");
        assert!(matches!(
            error,
            LoadError::UnknownVariant {
                part: Part::FaceRole,
                tag: 3
            }
        ));
    }
}
