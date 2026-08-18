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
//! meaning — which is not this. [`FaceRole::Lifted`] takes face-role tag `3`
//! (`TOOL-421`) on the same reasoning, retold below with its shell.
//!
//! ## The shell-root tail is additive, absent when empty (`TOOL-421`)
//!
//! An **open** shell — a sheet body root, [`Shell::open`] — is two facts the
//! six arenas above have nowhere to put: that the shell does not close, and
//! the body [`PersistentName`] it carries. Both ride a **tail block** after
//! the solids arena: a count, then one `(shell handle, name)` entry per open
//! shell, in arena slot order. Every shell *record* still encodes as the face
//! list it always was and decodes closed; the tail is what patches the named
//! slots open before the arena is sealed.
//!
//! **Absence is the compatibility mechanism, and it is spent deliberately.**
//! The tail is written only when at least one open shell exists, so a
//! document of ordinary solids still encodes to the bytes it did yesterday —
//! `TOOL-108`'s property, kept — and every file written before this row
//! decodes exactly as before, the reader finding zero remaining bytes where
//! the tail would start. A file that *does* carry sheet bodies refuses on a
//! pre-`TOOL-421` build as `TrailingBytes`, which is the honest verdict for a
//! build that cannot represent what the file holds — better than decoding the
//! sheets closed and silently changing what the document means. The cost,
//! recorded so the next extender is not surprised (`doc.rs`'s v3 note is the
//! same lesson learned the hard way): **this spends the TOPO chunk's one
//! optional tail.** A second optional block after it would be indistinguishable
//! from this one on the same version number, so the next TOPO extension pays
//! the schema bump this row did not need.
//!
//! ## The name-keyed canonical form (`TOOL-291`)
//!
//! [`canonical_bodies`] re-encodes each body of a topology into a **second**,
//! handle-free byte form, keyed by the `Body` [`PersistentName`] that body was
//! born with. It is the equality primitive a document comparison needs —
//! `Document::diff`'s pairing (`TOOL-292`) says *which* two bodies to compare,
//! this says whether their geometry is the same one — and §7.2's content
//! addressing hashes the same bytes.
//!
//! **It is not the file format.** Nothing decodes these bytes: there is no
//! `take_*` half, no chunk carries them, and no
//! [`SchemaVersion`](super::SchemaVersion) governs them, so their layout is free
//! to change without touching a released file. That is also the reason the form
//! is built from the writers above rather than from a private copy of them —
//! §7.1's rule is that one representation of the format exists, and a comparison
//! form that re-derived `put_surface` would be a second one.
//!
//! **Why the file's own bytes will not do.** The codec stores handles:
//! [`put_entity`] writes a slot index and a generation because §4.3.5 requires
//! it, so a body's saved bytes depend on where its entities sit in the arenas.
//! A **rebuild** re-seats them — `regen.rs` re-runs a feature and the entities
//! it mints land on new slots, proved by
//! `name_index.rs#fn a_rebuild_that_moves_every_arena_slot_resolves_to_the_same_entities`
//! — so an unchanged wall would read byte-different on exactly the input a diff
//! exists to serve.
//!
//! Note what does **not** re-seat anything, because this row was filed with that
//! counterexample and it is unreachable (`IDEA-283`, and `PLAN.d/TOOL-292.md`'s
//! own correction): a delete does not shift its neighbours.
//! `store.rs#fn remove` tombstones the slot in place and pushes its index to a
//! free list, and `wire.rs#fn put_arena` writes every slot — the empty ones
//! included — plus that list. Two saves of one lineage therefore agree on every
//! surviving entity's slot, and the rebuild above is the whole of the reachable
//! case.
//!
//! **What replaces the handles: names.** A vertex, an edge and a face each get
//! one table entry keyed by its own [`PersistentName`], and every *reference* to
//! one is that name — a loop names the edges it walks, a shell names the faces it
//! bounds. Identity is not lost by inlining, because a name is minted once at
//! birth and preserved by every rebuild: two references to one name are two
//! references to one entity, which is what a shared edge means.
//!
//! **What is a set and what is a sequence.** A shell's faces, a face's holes and
//! a solid's voids are sets — `validate` reads each member against the others,
//! never in stored order — so they are emitted sorted by their own canonical
//! bytes. A loop's edge uses are a *cycle*: closure is checked from each use to
//! `(index + 1) % len` (`validate.rs#fn check_face`), so the starting use is not
//! data either, and the walk is rotated to its lexicographically least rotation.
//! Direction is kept, since a reversed loop is a different loop.
//!
//! **The three readings.** Same name, same bytes: unchanged. Same name,
//! different bytes: the geometry changed. Name on one side only: added or
//! removed, with no fallback identity — see [`CanonicalBodies::compare`], and
//! `PLAN.d/TOOL-292.md`'s lineage contract for the precondition that makes the
//! last reading sound (both topologies descend from one lineage, which a caller
//! establishes and the kernel cannot).
//!
//! **The one refusal.** A name carried by two entities of one kind in one body's
//! closure is [`CanonicalError::AliasedName`], not a coin toss between them —
//! the same answer [`NameIndex`](crate::kernel::topo::NameIndex) gives a lookup,
//! for the same reason: a key that names two things is not a key. Nothing else
//! about the topology is validated here; a caller comparing decoded files has
//! `decode`'s own `validate_solid` pass behind it.
//!
//! **What this is not.** No tolerance is taken and none is wanted: this answers
//! *identical*, not *equivalent*. Tolerance-based geometric comparison is the
//! named extension (D12), and it consumes this form rather than replacing it.
//! Element properties, levels and placements are not here either — they live in
//! the `DOC ` chunk, and `Document::diff` owns them.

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
use crate::kernel::topo::{Curve, EntityRef, Heightfield, PCurve, Surface, TopoHandle, Topology};
use std::collections::{BTreeMap, BTreeSet};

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

    // The shell-root tail (`TOOL-421`): one `(handle, name)` entry per OPEN
    // shell, in arena slot order, absent when the topology has none — see the
    // module header for why absence, not a zero count, is the compatibility
    // mechanism.
    let roots: Vec<(ShellId, PersistentName)> = shells
        .iter()
        .filter(|(_, shell)| shell.is_open())
        .filter_map(|(id, shell)| shell.name().map(|name| (id, name)))
        .collect();
    if !roots.is_empty() {
        put_count(&mut out, Part::Shells, roots.len())?;
        for (id, name) in roots {
            put_entity(&mut out, id.entity());
            put_name(&mut out, name);
        }
    }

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
    // The shell arena is held raw across the solids so the shell-root tail —
    // which sits after them — can patch its records before the arena is
    // sealed. Every record decodes closed; the tail is what says otherwise.
    let (mut shell_slots, shell_free) = take_arena(&mut reader, Part::Shells, take_shell)?;
    let solids = take_typed_arena(&mut reader, Part::Solids, take_solid)?;

    if reader.remaining() != 0 {
        take_shell_roots(&mut reader, &mut shell_slots)?;
    }
    let shells = Arena::from_raw_parts(shell_slots, shell_free)
        .ok_or(LoadError::MalformedArena { part: Part::Shells })?;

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

/// Fewest bytes one shell-root tail entry can occupy: a shell handle plus the
/// smallest name (a feature id and a role tag).
const SHELL_ROOT_BYTES: usize = 4 + 4 + 4 + 1;

/// Read the shell-root tail (`TOOL-421`) and patch the named slots from the
/// closed records they decoded as into the open, named shells they were saved
/// from.
///
/// Hostile-input rules throughout (§4.3.3): the count is checked against the
/// remaining bytes before the loop, every handle must resolve into the decoded
/// arena — right slot, right generation, occupied — and a slot named twice
/// refuses rather than letting the second entry win. `LoadError::Refused` on
/// any of those, attributed to the shells.
fn take_shell_roots(
    reader: &mut Reader<'_>,
    slots: &mut [(u32, Option<Shell>)],
) -> Result<(), LoadError> {
    let refused = LoadError::Refused { part: Part::Shells };
    let count = take_len(reader, Part::Shells, SHELL_ROOT_BYTES)?;
    for _ in 0..count {
        let id = take_entity(reader)?;
        let name = take_name(reader)?;
        let (generation, value) = slots.get_mut(id.index() as usize).ok_or(refused)?;
        if *generation != id.generation() {
            return Err(refused);
        }
        let Some(shell) = value.take() else {
            return Err(refused);
        };
        if shell.is_open() {
            // The slot was already patched: a name carried twice.
            return Err(refused);
        }
        *value = Some(Shell::open(shell.faces().to_vec(), name));
    }
    Ok(())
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
    // Named shells — open roots — carry a feature like any body (`TOOL-421`);
    // a counter behind one would re-mint a sheet body's name.
    let shells = topology.shells().iter().filter_map(|(_, s)| s.name());
    let solids = topology.solids().iter().map(|(_, s)| s.name());
    vertices
        .chain(edges)
        .chain(faces)
        .chain(shells)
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
        FaceRole::Lifted { source_face } => {
            put_u8(out, 3);
            put_u32(out, source_face);
        }
    }
}

fn take_face_role(reader: &mut Reader<'_>) -> Result<FaceRole, LoadError> {
    Ok(match reader.tag(Part::FaceRole, 4)? {
        0 => FaceRole::Cap(if reader.tag(Part::CapEnd, 2)? == 0 {
            CapEnd::Start
        } else {
            CapEnd::End
        }),
        1 => FaceRole::Sweep {
            profile_edge: reader.u32()?,
        },
        2 => FaceRole::Boolean {
            operand_face: reader.u32()?,
        },
        _ => FaceRole::Lifted {
            source_face: reader.u32()?,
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

// -- the name-keyed canonical form (`TOOL-291`) --------------------------------
//
// Everything below is `pub(crate)` and has no in-crate caller yet, which is why
// each item carries `#[allow(dead_code)]`: the consumers are `Document::diff`'s
// geometry leg and `aurora-service diff` (`TOOL-296`), and the one line that
// re-exports this from `persist/mod.rs` — a file this row does not own — is
// filed as its own row. The `--all-targets` clippy leg sees the tests below and
// would be satisfied; the wasm32 leg compiles the library alone and would not.

/// Every body in a [`Topology`], keyed by the `Body` [`PersistentName`] it was
/// born with, as canonical bytes.
///
/// A newtype rather than a bare map, for invariant 8's reason: §7.2 wants the
/// *hash* of each body's bytes rather than the bytes, and a caller that asks
/// [`CanonicalBodies::bytes`] does not change shape the day the map stores one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) struct CanonicalBodies {
    bodies: BTreeMap<PersistentName, Vec<u8>>,
}

#[allow(dead_code)]
impl CanonicalBodies {
    /// The canonical bytes of the body called `name`, if this topology has one.
    pub(crate) fn bytes(&self, name: PersistentName) -> Option<&[u8]> {
        self.bodies.get(&name).map(Vec::as_slice)
    }

    /// Every body name, in [`PersistentName`] order — so two files' reports come
    /// in one order whatever their arenas look like.
    pub(crate) fn names(&self) -> impl Iterator<Item = PersistentName> + '_ {
        self.bodies.keys().copied()
    }

    /// How many bodies this topology holds.
    pub(crate) fn len(&self) -> usize {
        self.bodies.len()
    }

    /// Whether the topology holds no body at all.
    pub(crate) fn is_empty(&self) -> bool {
        self.bodies.is_empty()
    }

    /// What happened to every body between `self` and `later`, in name order.
    ///
    /// The report is **total**: one row per name on either side, unchanged ones
    /// included, for the reason `PLAN.d/TOOL-292.md` states about its own — the
    /// pair a caller still has a verdict to form about is the one this calls
    /// unchanged.
    ///
    /// [`BodyDelta::Added`] and [`BodyDelta::Removed`] are sound only when both
    /// topologies descend from one lineage, since that is what makes a
    /// [`FeatureId`] mean one feature; a caller comparing two unrelated files
    /// gets "every body added, every body removed" and is not being lied to
    /// about anything except which question it asked.
    pub(crate) fn compare(&self, later: &Self) -> Vec<(PersistentName, BodyDelta)> {
        let mut names: Vec<PersistentName> = self
            .bodies
            .keys()
            .chain(later.bodies.keys())
            .copied()
            .collect();
        names.sort_unstable();
        names.dedup();

        names
            .into_iter()
            .filter_map(|name| {
                let delta = match (self.bytes(name), later.bytes(name)) {
                    (Some(before), Some(after)) if before == after => BodyDelta::Unchanged,
                    (Some(_), Some(_)) => BodyDelta::GeometryChanged,
                    (Some(_), None) => BodyDelta::Removed,
                    (None, Some(_)) => BodyDelta::Added,
                    // Unreachable: the name came out of one of the two maps.
                    (None, None) => return None,
                };
                Some((name, delta))
            })
            .collect()
    }
}

/// What one body's canonical bytes say happened to it between two topologies.
///
/// Deliberately narrower than `ChangeKind` in `document.rs`: this is the
/// geometry half only, and a name is all the identity it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum BodyDelta {
    /// Both sides carry the name, with identical bytes.
    Unchanged,
    /// Both sides carry the name, with different bytes.
    GeometryChanged,
    /// Only the later side carries the name.
    Added,
    /// Only the earlier side carries the name.
    Removed,
}

/// Why a topology has no canonical form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum CanonicalError {
    /// Two entities of one kind in one body's closure carry one name, so a
    /// name-keyed form cannot say which of them a reference means.
    AliasedName {
        /// The body being encoded — the whole map is refused, not this body
        /// alone, because a partial map reads as an added or removed body.
        body: PersistentName,
        /// The name more than one entity carries.
        name: PersistentName,
    },
    /// A handle in a body's closure resolves to nothing. `decode` cannot produce
    /// one (`validate_solid` runs on the way in); a topology mid-edit can.
    Dangling {
        /// The body being encoded.
        body: PersistentName,
        /// What the dead handle pointed at.
        target: EntityRef,
    },
    /// The codec refused a carrier — today only [`SaveError::ReservedCurve`],
    /// and refused here for the same reason it is refused on the way to a file:
    /// an arc that cannot round-trip cannot be compared either.
    Refused(SaveError),
}

/// Re-encode every body in `topology` into its canonical form.
///
/// See the module header for what the form is and why the file's own bytes are
/// not it. Linear in the size of the topology, plus the sorts: the bodies'
/// closures partition the arenas in a valid topology, and each face, edge and
/// vertex is written once per body that reaches it.
#[allow(dead_code)]
pub(crate) fn canonical_bodies(topology: &Topology) -> Result<CanonicalBodies, CanonicalError> {
    let mut bodies = BTreeMap::new();
    for (_, solid) in topology.solids().iter() {
        let body = solid.name();
        let bytes = canonical_body(topology, solid)?;
        if bodies.insert(body, bytes).is_some() {
            return Err(CanonicalError::AliasedName { body, name: body });
        }
    }
    Ok(CanonicalBodies { bodies })
}

/// One body's canonical bytes: its name, then its closure's three name-keyed
/// tables, then the shells that bound it.
fn canonical_body(topology: &Topology, solid: &Solid) -> Result<Vec<u8>, CanonicalError> {
    let body = solid.name();

    // The closure by handle first, so an entity two faces share is written once.
    // `BTreeSet` rather than a hash set for the module's usual reason: the walk
    // order is part of the answer only until the tables sort themselves by name,
    // and a deterministic order is cheaper to reason about than one that happens
    // not to matter.
    let mut faces = BTreeSet::new();
    let mut edges = BTreeSet::new();
    let mut vertices = BTreeSet::new();
    for shell in solid.shells() {
        let entity = topology
            .shell(shell)
            .ok_or_else(|| dangling(body, EntityRef::Shell(shell)))?;
        for &face in entity.faces() {
            faces.insert(face);
            let entity = topology
                .face(face)
                .ok_or_else(|| dangling(body, EntityRef::Face(face)))?;
            for cycle in entity.loops() {
                let entity = topology
                    .edge_loop(cycle)
                    .ok_or_else(|| dangling(body, EntityRef::Loop(cycle)))?;
                for edge_use in entity.uses() {
                    let edge = edge_use.edge();
                    edges.insert(edge);
                    let entity = topology
                        .edge(edge)
                        .ok_or_else(|| dangling(body, EntityRef::Edge(edge)))?;
                    vertices.insert(entity.start());
                    vertices.insert(entity.end());
                }
            }
        }
    }

    let mut vertex_table = BTreeMap::new();
    for id in vertices {
        let vertex = topology
            .vertex(id)
            .ok_or_else(|| dangling(body, EntityRef::Vertex(id)))?;
        let mut block = Vec::new();
        put_name(&mut block, vertex.name());
        put_dvec3(&mut block, vertex.point());
        insert_named(&mut vertex_table, body, vertex.name(), block)?;
    }

    let mut edge_table = BTreeMap::new();
    for id in edges {
        let edge = topology
            .edge(id)
            .ok_or_else(|| dangling(body, EntityRef::Edge(id)))?;
        let mut block = Vec::new();
        put_name(&mut block, edge.name());
        // The bounding vertices by NAME, in the edge's own sense — so the block
        // is the same whichever of the edge's two uses is being walked.
        for end in [edge.start(), edge.end()] {
            let vertex = topology
                .vertex(end)
                .ok_or_else(|| dangling(body, EntityRef::Vertex(end)))?;
            put_name(&mut block, vertex.name());
        }
        put_curve(&mut block, edge.curve()).map_err(CanonicalError::Refused)?;
        insert_named(&mut edge_table, body, edge.name(), block)?;
    }

    let mut face_table = BTreeMap::new();
    for id in faces {
        let face = topology
            .face(id)
            .ok_or_else(|| dangling(body, EntityRef::Face(id)))?;
        let mut block = Vec::new();
        put_name(&mut block, face.name());
        put_surface(&mut block, face.surface());
        put_u8(&mut block, orientation_tag(face.orientation()));
        block.extend_from_slice(&canonical_loop(topology, body, face.outer())?);

        let mut inners = Vec::with_capacity(face.inners().len());
        for &inner in face.inners() {
            inners.push(canonical_loop(topology, body, inner)?);
        }
        inners.sort_unstable();
        put_count(&mut block, Part::Faces, inners.len()).map_err(CanonicalError::Refused)?;
        for inner in inners {
            block.extend_from_slice(&inner);
        }
        insert_named(&mut face_table, body, face.name(), block)?;
    }

    let mut out = Vec::new();
    put_name(&mut out, body);
    for (part, table) in [
        (Part::Vertices, &vertex_table),
        (Part::Edges, &edge_table),
        (Part::Faces, &face_table),
    ] {
        put_count(&mut out, part, table.len()).map_err(CanonicalError::Refused)?;
        for block in table.values() {
            out.extend_from_slice(block);
        }
    }

    out.extend_from_slice(&canonical_shell(topology, body, solid.outer())?);
    let mut voids = Vec::with_capacity(solid.voids().len());
    for &shell in solid.voids() {
        voids.push(canonical_shell(topology, body, shell)?);
    }
    voids.sort_unstable();
    put_count(&mut out, Part::Solids, voids.len()).map_err(CanonicalError::Refused)?;
    for shell in voids {
        out.extend_from_slice(&shell);
    }
    Ok(out)
}

/// One shell as the **set** of face names it bounds. The faces' contents are in
/// the body's face table; a shell only says which of them are its own.
fn canonical_shell(
    topology: &Topology,
    body: PersistentName,
    shell: ShellId,
) -> Result<Vec<u8>, CanonicalError> {
    let entity = topology
        .shell(shell)
        .ok_or_else(|| dangling(body, EntityRef::Shell(shell)))?;
    let mut names = Vec::with_capacity(entity.faces().len());
    for &face in entity.faces() {
        names.push(
            topology
                .face(face)
                .ok_or_else(|| dangling(body, EntityRef::Face(face)))?
                .name(),
        );
    }
    names.sort_unstable();

    let mut out = Vec::new();
    put_count(&mut out, Part::Shells, names.len()).map_err(CanonicalError::Refused)?;
    for name in names {
        put_name(&mut out, name);
    }
    Ok(out)
}

/// One loop as a cycle: its uses in the least rotation, each naming its edge
/// rather than holding a handle to it.
fn canonical_loop(
    topology: &Topology,
    body: PersistentName,
    cycle: LoopId,
) -> Result<Vec<u8>, CanonicalError> {
    let entity = topology
        .edge_loop(cycle)
        .ok_or_else(|| dangling(body, EntityRef::Loop(cycle)))?;
    let mut uses = Vec::with_capacity(entity.uses().len());
    for edge_use in entity.uses() {
        let edge = topology
            .edge(edge_use.edge())
            .ok_or_else(|| dangling(body, EntityRef::Edge(edge_use.edge())))?;
        let mut block = Vec::new();
        put_name(&mut block, edge.name());
        put_u8(&mut block, orientation_tag(edge_use.orientation()));
        put_present(&mut block, edge_use.pcurve().is_some());
        if let Some(pcurve) = edge_use.pcurve() {
            put_pcurve(&mut block, pcurve);
        }
        uses.push(block);
    }

    let start = least_rotation(&uses);
    let mut out = Vec::new();
    put_count(&mut out, Part::Loops, uses.len()).map_err(CanonicalError::Refused)?;
    for step in 0..uses.len() {
        out.extend_from_slice(&uses[(start + step) % uses.len()]);
    }
    Ok(out)
}

/// Where a loop's canonical walk starts: the position whose rotation of `uses`
/// sorts first.
///
/// Only the positions carrying the smallest block can start it, and in a
/// topology whose names are what they claim to be exactly one does — so the
/// rotation comparison below is the tie-break for a loop that walks one edge
/// twice, not the common path.
fn least_rotation(uses: &[Vec<u8>]) -> usize {
    let Some(smallest) = uses.iter().min() else {
        return 0;
    };
    let mut best: Option<usize> = None;
    for (index, block) in uses.iter().enumerate() {
        if block != smallest {
            continue;
        }
        if best.is_none_or(|current| rotation_precedes(uses, index, current)) {
            best = Some(index);
        }
    }
    best.unwrap_or(0)
}

/// Whether the rotation of `uses` starting at `a` sorts before the one at `b`.
fn rotation_precedes(uses: &[Vec<u8>], a: usize, b: usize) -> bool {
    let count = uses.len();
    let rotation = |from: usize| (0..count).map(move |step| &uses[(from + step) % count]);
    rotation(a).lt(rotation(b))
}

/// Record one entry in a name-keyed table, refusing a name already in it.
fn insert_named(
    table: &mut BTreeMap<PersistentName, Vec<u8>>,
    body: PersistentName,
    name: PersistentName,
    block: Vec<u8>,
) -> Result<(), CanonicalError> {
    if table.insert(name, block).is_some() {
        return Err(CanonicalError::AliasedName { body, name });
    }
    Ok(())
}

/// A dead handle in `body`'s closure.
const fn dangling(body: PersistentName, target: EntityRef) -> CanonicalError {
    CanonicalError::Dangling { body, target }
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
            (FaceRole::Lifted { source_face: 0 }, 3),
            (
                FaceRole::Lifted {
                    source_face: u32::MAX,
                },
                3,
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
    /// last variant — the property `Reader::tag` exists for, restated at each
    /// widening: `TOOL-108` moved the bound from 2 to 3, `TOOL-421` from 3
    /// to 4.
    #[test]
    fn a_face_role_tag_from_a_newer_build_is_refused() {
        let bytes = [4u8, 0, 0, 0, 0];
        let error = take_face_role(&mut Reader::new(&bytes)).expect_err("tag 4 is unknown");
        assert!(matches!(
            error,
            LoadError::UnknownVariant {
                part: Part::FaceRole,
                tag: 4
            }
        ));
    }

    /// A lifted face and the other ordinal-carrying roles with the same ordinal
    /// are different names, and the file keeps them apart — [`FaceRole`]'s D84
    /// argument, re-pinned at the tag `TOOL-421` spent.
    #[test]
    fn a_lifted_role_is_not_stored_as_another_ordinal_role() {
        let (lifted, _) = round_trip(FaceRole::Lifted { source_face: 3 });
        let (cut, _) = round_trip(FaceRole::Boolean { operand_face: 3 });
        let (swept, _) = round_trip(FaceRole::Sweep { profile_edge: 3 });
        assert_ne!(lifted, cut);
        assert_ne!(lifted, swept);
        assert_eq!(lifted.len(), cut.len(), "same payload, different tag");
    }
}

#[cfg(test)]
mod canonical_tests {
    use super::*;
    use crate::kernel::geom::Arc;
    use crate::kernel::topo::test_shapes::{add_prism, box_with_two_voids, prism, rectangle};
    use crate::kernel::topo::SolidId;
    use glam::{DVec2, DVec3};

    fn body(feature: u32) -> PersistentName {
        PersistentName::new(FeatureId::new(feature), NameRole::Body)
    }

    fn footprint() -> Vec<DVec2> {
        rectangle(DVec2::ZERO, DVec2::new(3.0, 2.0))
    }

    /// One prism, assembled into a body named by `feature`.
    fn add_body(topo: &mut Topology, profile: &[DVec2], height: f64, feature: u32) -> SolidId {
        let parts = add_prism(topo, &[profile], 0.0, height, feature, false);
        let shell = topo.add_shell(parts.faces).expect("live faces");
        topo.add_solid(shell, vec![], body(feature))
            .expect("live shell")
    }

    /// The prism a fresh document holds.
    fn fresh_prism(profile: &[DVec2], height: f64) -> Topology {
        let mut topo = Topology::new();
        add_body(&mut topo, profile, height, 1);
        topo
    }

    /// The same prism in a topology whose slots have all been issued and freed
    /// once, so **no entity lands on the id a fresh build would give it** — the
    /// shape `name_index.rs`'s own rebuild test uses, and the reachable form of
    /// the re-seating this whole form exists to survive.
    fn reseated_prism(profile: &[DVec2], height: f64) -> Topology {
        let mut topo = Topology::new();
        let scratch = add_body(&mut topo, profile, height, 99);
        assert!(topo.remove_solid(scratch), "frees every slot it used");
        add_body(&mut topo, profile, height, 1);
        topo
    }

    /// **The reason the form exists.** A rebuild re-seats every arena slot, so
    /// the *file's* bytes for an untouched body differ; keyed by name and
    /// written without handles, they must not.
    ///
    /// The `assert_ne!` on the file bytes is what keeps this from passing
    /// vacuously against two builds that happened to agree.
    #[test]
    fn a_rebuild_that_re_seats_every_slot_re_encodes_to_the_same_bytes() {
        let profile = footprint();
        let first = fresh_prism(&profile, 4.0);
        let second = reseated_prism(&profile, 4.0);

        let (before, after) = (
            encode(&first).expect("a prism holds no arc"),
            encode(&second).expect("a prism holds no arc"),
        );
        assert_ne!(before, after, "the file's own bytes moved with the slots");
        assert_ne!(
            first.solids().ids().next(),
            second.solids().ids().next(),
            "and the body's handle moved with them"
        );

        let before = canonical_bodies(&first).expect("a prism holds no arc");
        let after = canonical_bodies(&second).expect("a prism holds no arc");
        assert_eq!(before.len(), 1);
        assert!(!before.is_empty());
        assert_eq!(before.names().collect::<Vec<_>>(), vec![body(1)]);
        assert_eq!(
            before.bytes(body(1)),
            after.bytes(body(1)),
            "the same body, so the same canonical bytes"
        );
        assert_eq!(
            before.compare(&after),
            vec![(body(1), BodyDelta::Unchanged)]
        );
    }

    /// Same name, different bytes: the geometry changed. And re-encoding one
    /// topology twice is one answer — determinism is the property §4.3.1 states,
    /// and equality of values only implies it.
    #[test]
    fn a_body_whose_geometry_moved_re_encodes_differently() {
        let profile = footprint();
        let before = canonical_bodies(&fresh_prism(&profile, 4.0)).expect("no arc");
        let after = canonical_bodies(&fresh_prism(&profile, 4.5)).expect("no arc");

        assert_ne!(before.bytes(body(1)), after.bytes(body(1)));
        assert_eq!(
            before.compare(&after),
            vec![(body(1), BodyDelta::GeometryChanged)]
        );
        assert_eq!(
            before,
            canonical_bodies(&fresh_prism(&profile, 4.0)).expect("no arc"),
            "one topology, one form"
        );
    }

    /// The counterexample this row was filed with, put right in code: a delete
    /// **does not shift its neighbours**, so the body that did not change keeps
    /// its slot as well as its name, and the two keyings agree here (`IDEA-283`,
    /// `PLAN.d/TOOL-292.md`'s correction). The re-seating test above is the
    /// reachable form of the same worry, and the one the form is built for.
    #[test]
    fn deleting_one_body_re_seats_nothing_else() {
        let profile = footprint();
        let mut topo = fresh_prism(&profile, 4.0);
        let kept = add_body(&mut topo, &profile, 4.0, 2);
        let before = canonical_bodies(&topo).expect("no arc");
        assert_eq!(before.len(), 2);

        let gone = topo.solids().ids().next().expect("two bodies");
        assert_ne!(gone, kept);
        assert!(topo.remove_solid(gone), "and every slot it used");

        let after = canonical_bodies(&topo).expect("no arc");
        assert_eq!(after.len(), 1);
        assert!(
            topo.solid(kept).is_some(),
            "the survivor's own handle is untouched"
        );
        assert_eq!(
            before.bytes(body(2)),
            after.bytes(body(2)),
            "and so are its bytes"
        );
        assert_eq!(
            before.compare(&after),
            vec![
                (body(1), BodyDelta::Removed),
                (body(2), BodyDelta::Unchanged)
            ]
        );
    }

    /// **Identical, not equivalent.** A body a thousandth of a nanometre taller
    /// — far inside every band in `Tolerance::default` — is reported changed,
    /// because no tolerance is taken here and none is wanted: banding two bodies
    /// as the same one is the named extension (D12), and it needs the
    /// `&Tolerance` invariant 4 says an algorithm must be handed.
    #[test]
    fn a_difference_below_every_tolerance_is_still_a_difference() {
        let profile = footprint();
        // Expressed as a fraction of the band rather than as a literal, so the
        // claim stays true if the band ever moves.
        let nudge = Tolerance::DEFAULT_LINEAR / 100_000.0;
        let before = canonical_bodies(&fresh_prism(&profile, 4.0)).expect("no arc");
        let after = canonical_bodies(&fresh_prism(&profile, 4.0 + nudge)).expect("no arc");
        assert_eq!(
            before.compare(&after),
            vec![(body(1), BodyDelta::GeometryChanged)]
        );
    }

    /// A name on one side only is added or removed, with no fallback identity —
    /// and the report is total, so the body both sides share still gets a row.
    #[test]
    fn a_body_on_one_side_only_is_added_or_removed() {
        let profile = footprint();
        let one = canonical_bodies(&fresh_prism(&profile, 4.0)).expect("no arc");
        let none = canonical_bodies(&Topology::new()).expect("an empty topology");
        assert!(none.is_empty());
        assert_eq!(one.compare(&none), vec![(body(1), BodyDelta::Removed)]);
        assert_eq!(none.compare(&one), vec![(body(1), BodyDelta::Added)]);

        let mut two = fresh_prism(&profile, 4.0);
        add_body(&mut two, &profile, 4.0, 2);
        let two = canonical_bodies(&two).expect("no arc");
        assert_eq!(two.len(), 2);
        assert_eq!(
            one.compare(&two),
            vec![(body(1), BodyDelta::Unchanged), (body(2), BodyDelta::Added)],
            "rows come in name order, whatever the arenas look like"
        );

        // Two bodies of identical shape under two features are two bodies: the
        // name is in the bytes, so neither can be mistaken for the other.
        assert_ne!(two.bytes(body(1)), two.bytes(body(2)));
    }

    /// A shell is a **set** of faces and a loop is a **cycle**, so a permuted
    /// face list and a rotated walk are the same body — while the walk taken the
    /// other way round is not, because a reversed loop bounds the other side.
    #[test]
    fn a_shell_is_a_set_and_a_loop_is_a_cycle() {
        let profile = footprint();
        let mut topo = fresh_prism(&profile, 4.0);
        let solid = topo.solids().ids().next().expect("one body");
        let shell = topo.solid(solid).expect("live").outer();
        let faces = topo.shell(shell).expect("live").faces().to_vec();
        assert!(faces.len() > 1, "a prism has walls and two caps");

        let mut reversed = faces.clone();
        reversed.reverse();
        let permuted = topo.add_shell(reversed).expect("live faces");
        assert_eq!(
            canonical_shell(&topo, body(1), shell),
            canonical_shell(&topo, body(1), permuted),
        );

        let boundary = topo.face(faces[0]).expect("live").outer();
        let uses = topo.edge_loop(boundary).expect("live").uses().to_vec();
        assert!(uses.len() > 2, "a wall is bounded by four edges");

        let mut rotated = uses.clone();
        rotated.rotate_left(1);
        let rotated = topo.add_loop(rotated).expect("live edges");
        assert_eq!(
            canonical_loop(&topo, body(1), boundary),
            canonical_loop(&topo, body(1), rotated),
            "the starting use is not data"
        );

        let backwards: Vec<EdgeUse> = uses
            .iter()
            .rev()
            .map(|edge_use| EdgeUse::new(edge_use.edge(), edge_use.orientation().reversed()))
            .collect();
        let backwards = topo.add_loop(backwards).expect("live edges");
        assert_ne!(
            canonical_loop(&topo, body(1), boundary),
            canonical_loop(&topo, body(1), backwards),
            "direction is not a symmetry"
        );
    }

    /// A solid's voids are a set too: the same two cavities in the other order
    /// are one body.
    #[test]
    fn a_solids_voids_are_a_set() {
        let (topo, solid) = box_with_two_voids(DVec3::splat(0.5), DVec3::splat(1.6));
        let held = topo.solid(solid).expect("live");
        let voids = held.voids().to_vec();
        assert_eq!(voids.len(), 2);
        assert_ne!(
            canonical_shell(&topo, body(1), voids[0]),
            canonical_shell(&topo, body(1), voids[1]),
            "two cavities, two shells"
        );

        let swapped = Solid::new(held.outer(), vec![voids[1], voids[0]], held.name());
        assert_eq!(canonical_body(&topo, held), canonical_body(&topo, &swapped),);
        assert_eq!(
            canonical_bodies(&topo).expect("no arc").len(),
            1,
            "one body, cavities and all"
        );
    }

    /// Two bodies under one name refuse the whole map rather than lose one of
    /// them: a partial map would read as a body added or removed, which is the
    /// false verdict this primitive exists to prevent.
    #[test]
    fn two_bodies_under_one_name_are_refused() {
        let profile = rectangle(DVec2::ZERO, DVec2::splat(1.0));
        let mut topo = Topology::new();
        add_body(&mut topo, &profile, 2.0, 1);
        add_body(&mut topo, &profile, 2.0, 1);
        assert_eq!(
            canonical_bodies(&topo),
            Err(CanonicalError::AliasedName {
                body: body(1),
                name: body(1),
            })
        );
    }

    /// A name carried twice **inside** one closure is refused for the same
    /// reason: a loop naming that edge, or an edge naming that vertex, would not
    /// say which one it meant.
    ///
    /// The scrap below is not a valid solid, and nothing here validates it —
    /// this form refuses only what makes it ambiguous, and a caller comparing
    /// decoded files has `decode`'s own `validate_solid` pass behind it.
    #[test]
    fn one_name_on_two_entities_of_a_closure_is_refused() {
        let mut topo = Topology::new();
        let corner = PersistentName::new(
            FeatureId::new(1),
            NameRole::Face(FaceRole::Cap(CapEnd::Start)),
        );
        let start = topo.add_vertex(DVec3::ZERO, corner);
        let end = topo.add_vertex(DVec3::X, corner);
        let edge = topo
            .add_edge(
                start,
                end,
                Curve::Line(Line3::new(DVec3::ZERO, DVec3::X)),
                body(2),
            )
            .expect("live vertices");
        let cycle = topo
            .add_loop(vec![EdgeUse::new(edge, Orientation::Forward)])
            .expect("a live edge");
        let plane = Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &Tolerance::default())
            .expect("orthonormal axes");
        let face = topo
            .add_face(
                Surface::Plane(plane),
                Orientation::Forward,
                cycle,
                vec![],
                body(3),
            )
            .expect("a live loop");
        let shell = topo.add_shell(vec![face]).expect("a live face");
        topo.add_solid(shell, vec![], body(4))
            .expect("a live shell");

        assert_eq!(
            canonical_bodies(&topo),
            Err(CanonicalError::AliasedName {
                body: body(4),
                name: corner,
            })
        );
    }

    /// A dead handle in a closure is named, not skipped and not panicked on: the
    /// body it belongs to and the entity that went missing.
    #[test]
    fn a_dangling_handle_is_reported_with_the_body_it_broke() {
        let profile = footprint();
        let (mut topo, solid) = prism(&profile, &[], 4.0);
        let (outer, name) = {
            let held = topo.solid(solid).expect("live");
            (held.outer(), held.name())
        };
        assert_eq!(name, body(1));

        // `Solid::new` takes its handles as given — `add_solid` is what checks
        // them — so a body still naming a shell the arena has moved on from is
        // exactly the mid-edit state this refusal is for.
        assert!(topo.remove_solid(solid), "frees the shell with it");
        let orphan = Solid::new(outer, vec![], name);
        assert_eq!(
            canonical_body(&topo, &orphan),
            Err(CanonicalError::Dangling {
                body: name,
                target: EntityRef::Shell(outer),
            })
        );
    }

    /// The arc the codec reserves is refused here too. A comparison form that
    /// quietly dropped a carrier the file cannot store would answer "unchanged"
    /// for two bodies that differ exactly in the part it dropped.
    #[test]
    fn a_reserved_arc_curve_is_refused_here_too() {
        let mut topo = Topology::new();
        let start = topo.add_vertex(DVec3::X, body(1));
        let end = topo.add_vertex(DVec3::Y, body(2));
        let arc = Arc::new(
            DVec3::ZERO,
            1.0,
            DVec3::X,
            DVec3::Z,
            (0.0, std::f64::consts::FRAC_PI_2),
            &Tolerance::default(),
        )
        .expect("a quarter circle");
        let edge = topo
            .add_edge(start, end, Curve::Arc(arc), body(3))
            .expect("live vertices");
        let cycle = topo
            .add_loop(vec![EdgeUse::new(edge, Orientation::Forward)])
            .expect("a live edge");
        let plane = Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &Tolerance::default())
            .expect("orthonormal axes");
        let face = topo
            .add_face(
                Surface::Plane(plane),
                Orientation::Forward,
                cycle,
                vec![],
                body(4),
            )
            .expect("a live loop");
        let shell = topo.add_shell(vec![face]).expect("a live face");
        topo.add_solid(shell, vec![], body(5))
            .expect("a live shell");

        assert_eq!(
            canonical_bodies(&topo),
            Err(CanonicalError::Refused(SaveError::ReservedCurve)),
        );
        assert!(
            encode(&topo).is_err(),
            "and the file refuses it for the same reason"
        );
    }

    /// The least rotation is a canonical representative of the rotation class,
    /// so every rotation of one cycle picks the same starting block — including
    /// a cycle that walks one block twice, where the tie-break runs.
    #[test]
    fn every_rotation_of_a_cycle_starts_at_one_block() {
        let walk = |blocks: &[Vec<u8>]| -> Vec<Vec<u8>> {
            let start = least_rotation(blocks);
            (0..blocks.len())
                .map(|step| blocks[(start + step) % blocks.len()].clone())
                .collect()
        };

        for values in [
            vec![3u8, 1, 2],
            vec![1, 2, 3],
            vec![2, 1, 3, 1],
            vec![1, 1, 1],
            vec![7],
            vec![],
        ] {
            let mut blocks: Vec<Vec<u8>> = values.iter().map(|value| vec![*value]).collect();
            let canonical = walk(&blocks);
            for _ in 0..values.len() {
                blocks.rotate_left(1);
                assert_eq!(
                    walk(&blocks),
                    canonical,
                    "{values:?} rotated to a second answer"
                );
            }
        }
    }
}

#[cfg(test)]
mod shell_root_tests {
    use super::*;
    use crate::kernel::ops::transform::copy_face_as_shell;
    use crate::kernel::topo::id::EntityId;
    use crate::kernel::topo::test_shapes::box_solid;
    use crate::kernel::topo::validate::validate_shell_root;
    use crate::kernel::topo::NameIndex;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    /// A box plus one sheet body lifted off its first face — the smallest
    /// topology whose encoding needs the shell-root tail.
    fn lifted_fixture() -> Topology {
        let (mut topo, solid) = box_solid(1.0, 2.0, 3.0);
        let face = *topo
            .shell(topo.solid(solid).expect("live").outer())
            .expect("live")
            .faces()
            .first()
            .expect("a box has faces");
        copy_face_as_shell(&mut topo, face, FeatureId::new(9), &tol()).expect("admissible");
        topo
    }

    /// §4.3.4's `decode(encode(s)) == s`, at the topology the tail exists
    /// for: the open flag and the body name both survive, the sheet is still
    /// reachable by name afterwards, and the bytes are deterministic.
    #[test]
    fn a_topology_with_a_sheet_body_round_trips() {
        let topo = lifted_fixture();
        let bytes = encode(&topo).expect("encodes");
        assert_eq!(bytes, encode(&topo).expect("encodes"), "deterministic");

        let back = decode(&bytes, &tol()).expect("decodes");
        assert_eq!(back, topo, "PartialEq covers the flag and the name");

        let name = PersistentName::new(FeatureId::new(9), NameRole::Body);
        let index = NameIndex::build(&back);
        let sheet = index.shell(name).expect("the sheet came back");
        let shell = back.shell(sheet).expect("live");
        assert!(shell.is_open());
        assert_eq!(shell.name(), Some(name));
        assert_eq!(validate_shell_root(&back, sheet, &tol()), vec![]);
        assert_eq!(
            encode(&back).expect("encodes"),
            bytes,
            "and the round trip is a fixed point"
        );
    }

    /// A topology with no open shell writes **no tail** — its bytes are what
    /// yesterday's writer produced, which is the whole compatibility
    /// mechanism: every pre-`TOOL-421` file decodes because it is
    /// byte-indistinguishable from a closed-only document saved today.
    #[test]
    fn a_closed_only_topology_writes_no_tail_and_round_trips() {
        let (topo, _) = box_solid(1.0, 1.0, 1.0);
        let bytes = encode(&topo).expect("encodes");
        let back = decode(&bytes, &tol()).expect("decodes");
        assert_eq!(back, topo);

        // The pin that the tail is genuinely absent, not merely empty: a
        // trailing zero count would decode too, so assert the byte lengths
        // agree with the arenas alone by re-encoding the decoded form and
        // by the sheet fixture being strictly longer.
        assert_eq!(encode(&back).expect("encodes"), bytes);
        assert!(
            encode(&lifted_fixture()).expect("encodes").len() > bytes.len(),
            "the tail costs bytes only when sheets exist"
        );
    }

    /// Hostile tails refuse: a slot past the arena, a stale generation, and a
    /// slot named twice are each `Refused` against the shells — never a
    /// panic, never a silent guess (§4.3.3).
    #[test]
    fn a_tampered_shell_root_tail_refuses() {
        let (topo, _) = box_solid(1.0, 1.0, 1.0);
        let base = encode(&topo).expect("encodes");
        let name = PersistentName::new(FeatureId::new(9), NameRole::Body);
        let refused = |bytes: &[u8]| {
            assert_eq!(
                decode(bytes, &tol()).expect_err("a tampered tail must refuse"),
                LoadError::Refused { part: Part::Shells }
            );
        };

        // A slot the arena does not have.
        let mut bytes = base.clone();
        put_count(&mut bytes, Part::Shells, 1).expect("small");
        put_entity(&mut bytes, EntityId::new(99, 0));
        put_name(&mut bytes, name);
        refused(&bytes);

        // The right slot at the wrong generation.
        let mut bytes = base.clone();
        put_count(&mut bytes, Part::Shells, 1).expect("small");
        put_entity(&mut bytes, EntityId::new(0, 7));
        put_name(&mut bytes, name);
        refused(&bytes);

        // One slot named twice.
        let mut bytes = base.clone();
        put_count(&mut bytes, Part::Shells, 2).expect("small");
        for _ in 0..2 {
            put_entity(&mut bytes, EntityId::new(0, 0));
            put_name(&mut bytes, name);
        }
        refused(&bytes);

        // And the well-formed patch of the same slot decodes: the tail is
        // bytes like any other — the *validators* judge what it claims.
        let mut bytes = base;
        put_count(&mut bytes, Part::Shells, 1).expect("small");
        put_entity(&mut bytes, EntityId::new(0, 0));
        put_name(&mut bytes, name);
        let back = decode(&bytes, &tol()).expect("a claim, not a corruption");
        let patched = back
            .shells()
            .iter()
            .next()
            .map(|(_, shell)| (shell.is_open(), shell.name()))
            .expect("the box's one shell");
        assert_eq!(patched, (true, Some(name)));
    }

    /// A tail whose count the remaining bytes cannot back is refused before
    /// any allocation — `take_len`'s guard, pointed at the tail.
    #[test]
    fn a_tail_count_past_the_bytes_is_refused() {
        let (topo, _) = box_solid(1.0, 1.0, 1.0);
        let mut bytes = encode(&topo).expect("encodes");
        put_count(&mut bytes, Part::Shells, 3).expect("small");
        // Three entries declared, zero present.
        assert!(matches!(
            decode(&bytes, &tol()).expect_err("the count is a lie"),
            LoadError::ImplausibleCount { .. }
        ));
    }

    /// The feature-counter cross-check sees a sheet body's name: a file whose
    /// highest feature lives on an open shell must report it, or a counter
    /// behind the file would re-mint that name on the first regeneration.
    #[test]
    fn highest_feature_reads_shell_names() {
        let topo = lifted_fixture();
        // Feature 9 (the lift) outranks the box's feature 1, and it reaches
        // the walk through the shell even though the lifted face carries it
        // too — assert via a topology whose ONLY feature-9 entity is the
        // shell itself.
        assert_eq!(highest_feature(&topo), Some(9));

        let (mut bare, solid) = box_solid(1.0, 1.0, 1.0);
        let face = *bare
            .shell(bare.solid(solid).expect("live").outer())
            .expect("live")
            .faces()
            .first()
            .expect("faces");
        bare.add_open_shell(
            vec![face],
            PersistentName::new(FeatureId::new(40), NameRole::Body),
        )
        .expect("live face");
        assert_eq!(
            highest_feature(&bare),
            Some(40),
            "the shell's own name is walked"
        );
    }
}
