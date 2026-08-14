//! The interchange exports: the **mesh tier** — glTF 2.0 (`.glb`), OBJ and
//! binary STL (task `F4`, PERSISTENCE.md §6.1) — the **drafting tier**, ASCII
//! DXF (task `F5`, §6.2), and the **BIM tier**, IFC4 Reference View (task
//! `F6`, §6.3).
//!
//! Five writers, three walks. Everything here is pure Rust over a [`Snapshot`],
//! host-tested, with **no new dependency** — which is the reason this roster is
//! the roster (P2): every format on it is plain text or simple binary
//! generation.
//!
//! The tiers share this module's error type and nothing else, because they
//! answer different questions. The mesh tier tessellates: it asks the
//! tessellator for triangles and inherits its refusals. The drafting tier
//! projects: `dxf.rs` and `plan.rs` read the topology's faces and curves directly
//! in f64 and never narrow to f32 at all, since DXF carries doubles and there is
//! no GPU at the far end. The BIM tier transcribes: `ifc.rs` writes the exact
//! f64 boundary and the model's own IFC-aligned vocabulary over the
//! schema-agnostic Part 21 encoder in `spf.rs`. The four decisions below are
//! the mesh tier's; the drafting tier's are in `plan.rs`, and the BIM tier's in
//! `ifc.rs`, where their walks live.
//!
//! ## The walk is shared because the *decisions* are shared
//!
//! [`objects`] turns a snapshot into one [`ExportObject`] per element that has
//! geometry, and every writer consumes that list. Four questions get one answer
//! each, here, rather than three answers that drift:
//!
//! 1. **What is exported.** Every visible element whose
//!    [`Element::solid`](crate::model::Element::solid) resolves. An element with
//!    no solid contributes nothing because it *has* nothing — a `Space` or a wall
//!    whose geometry has not been built — and a hidden one is omitted because
//!    hiding is what the user said about it: the draw walk, the raycast and the
//!    camera framing all read that same predicate, and an exporter is a fourth
//!    consumer of the same kind. The omission is the user's, made in the
//!    document and reversible by unhiding; it is not a refusal being swallowed,
//!    which is the case the rule below is about.
//! 2. **Where the origin is.** Each object is tessellated about **its own
//!    bounds centre**, and the centre travels beside the mesh in
//!    [`ExportObject::origin`]. PERSISTENCE.md §6 forbids scavenging render-space
//!    vertices — `RenderOrigin` as *the render side chose it* never leaks into an
//!    export — and requires "a caller-chosen export origin"; this is that choice,
//!    made per object for precision. [`MeshData`] is f32 (the GPU boundary,
//!    invariant 2), so a vertex 8 km from the model origin quantises to ~0.5 mm
//!    before any writer sees it. Tessellating about the object's own centre
//!    leaves the *local* coordinate small, and each format puts the f64 centre
//!    back its own way: OBJ and STL add it as they print, glTF carries it as a
//!    node translation, which is exactly §6.1's "per-node translations keep
//!    vertex magnitudes small". What every writer emits is therefore model-space
//!    geometry, whatever origin it was tessellated about.
//! 3. **What a refusal does.** A tessellation that fails is
//!    [`ExportError::Tessellation`], and it **names the element**. §6.1 requires
//!    the mesh tier to surface such a refusal per object "not as a silent
//!    omission", so no writer here skips a face, an object or a shell it could
//!    not build: the whole export fails and says which object failed. A partial
//!    file is the silent omission the rule forbids — it opens, it looks
//!    complete, and the missing wall is discovered by somebody downstream.
//! 4. **What the name is.** [`ExportObject::name`] is the element's own name
//!    when it has one, and `Class-index` when it does not. Control characters are
//!    replaced with spaces because two of the three formats are line-oriented and
//!    a newline in a name would end the statement early.
//!
//! ## What these exports are *not*
//!
//! - **Not the `.aurora` format.** Nothing here reuses
//!   [`Writer`](super::Writer) or [`Container`](super::Container); a foreign
//!   format is not a chunked container and pretending otherwise would put our
//!   framing inside somebody else's file. The shared vocabulary that *is* reused
//!   is one level down: the little-endian `put_*` writers in `persist::bytes`,
//!   so "the format's bytes do not inherit the host's endianness" stays a
//!   property of one file.
//! - **Not round-trippable.** An export is lossy by construction — a mesh is not
//!   a B-rep — so none of these has a reader, and [`ExportError`] has no `Load`
//!   half. That is also why this error type is not in `persist::error`, whose
//!   subject is parsing hostile bytes back into an Aurora document.
//! - **Not wired to anything.** No boundary, no menu, no file picker: those
//!   follow on `F2`'s surface once both exist, as a separate filing.
//! - **Not placement-aware, because nothing is yet.**
//!   [`Element::placement`](crate::model::Element::placement) is
//!   `Placement::identity()` on every element in existence and solids already
//!   hold model coordinates — `element.rs` says so where the field is defined.
//!   Applying it here would double-transform every element the day the first
//!   caller sets one. When placements start being applied to geometry, this walk
//!   is one of the call sites that has to learn it, and [`ExportObject::origin`]
//!   is where the composed frame would land.
//!
//! ## Which format to reach for
//!
//! | Format | Entry point | Carries | Coordinates |
//! | --- | --- | --- | --- |
//! | glTF 2.0 binary | [`export_glb`] | names, class, IFC type, property sets, colour as materials, per-object nodes | f32 local + f64 node translation |
//! | OBJ | [`export_obj`] | one `o` per element, normals | full-precision decimal, model space |
//! | binary STL | [`export_stl`], [`export_stl_element`] | triangles and facet normals only | f32, model space |
//! | ASCII DXF | [`export_dxf`] | plan linework, one layer per level or class | f64, model or site coordinates, flat |
//! | IFC4 RV (`.ifc`) | [`export_ifc`] | spatial structure, classes, psets, colour as styles, georef, stable GlobalIds | f64, model space, exact |
//!
//! ```
//! use aurora::command::history::Snapshot;
//! use aurora::kernel::ops::extrude::{extrude, Profile};
//! use aurora::kernel::topo::id::FeatureId;
//! use aurora::model::ElementClass;
//! use aurora::persist::{export_glb, export_obj, export_stl};
//! use glam::DVec3;
//!
//! let mut snapshot = Snapshot::default();
//! let square = [
//!     DVec3::ZERO,
//!     DVec3::new(4.0, 0.0, 0.0),
//!     DVec3::new(4.0, 4.0, 0.0),
//!     DVec3::new(0.0, 4.0, 0.0),
//! ];
//! let tol = *snapshot.document.tolerance();
//! let solid = extrude(
//!     &mut snapshot.topology,
//!     &Profile::polygon(&square, &[]),
//!     DVec3::Z * 3.0,
//!     FeatureId::new(1),
//!     &tol,
//! )
//! .expect("a closed square sweeps");
//!
//! let slab = snapshot.document.add_element(ElementClass::Slab);
//! let element = snapshot.document.element_mut(slab).expect("just added");
//! element.set_name(Some("Ground slab".to_string()));
//! element.set_solid(Some(solid)).expect("authored");
//!
//! let obj = export_obj(&snapshot).expect("a box exports");
//! assert!(obj.contains("o Ground slab"));
//! assert!(export_glb(&snapshot).expect("a box exports").starts_with(b"glTF"));
//! // 84 bytes of header and count, then 50 per triangle: 12 for a box.
//! assert_eq!(export_stl(&snapshot).expect("a box exports").len(), 84 + 50 * 12);
//! ```

mod dxf;
mod gltf;
mod ifc;
mod json;
mod obj;
mod plan;
mod spf;
mod stl;

pub use dxf::{export_dxf, DxfOptions, LayerPolicy, PlanCoordinates};
pub use gltf::export_glb;
pub use ifc::export_ifc;
pub use obj::export_obj;
pub use stl::{export_stl, export_stl_element};

use crate::command::history::Snapshot;
use crate::geometry::MeshData;
use crate::kernel::ops::section::SectionError;
use crate::kernel::tess::{solid_bounds, tessellate_solid, RenderOrigin, TessError};
use crate::model::{DrawnCurveId, Element, ElementClass, ElementId};
use glam::DVec3;
use std::fmt;

/// Why a document could not be written to a foreign format.
///
/// Almost every variant **names the thing it is about**, which is the whole
/// point: PERSISTENCE.md §6.1 requires a refusal to be per object rather than a
/// silent omission, and an error a user cannot locate in their own model is one
/// they cannot act on. The exceptions are the three that are about the *file* or
/// the *document* rather than any one object — [`ExportError::TooManyTriangles`],
/// [`ExportError::TooLarge`] and [`ExportError::NotGeoreferenced`].
///
/// Separate variants where the *user-visible meaning* differs, following
/// [`LoadError`](super::LoadError)'s rule: "this object's geometry is broken" and
/// "this object has no geometry" lead to different next actions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ExportError {
    /// An element's solid could not be tessellated.
    ///
    /// The mesh tier inherits tessellation's refusals verbatim (§6.1) — it does
    /// not chord, simplify or skip around one — so this carries the kernel's own
    /// [`TessError`] as its `source`.
    Tessellation {
        /// The element whose geometry failed.
        element: ElementId,
        /// What the tessellator refused.
        source: TessError,
    },
    /// An element holds a [`SolidId`](crate::kernel::topo::SolidId) that does not
    /// resolve in this snapshot's topology, or one that carries no vertices.
    ///
    /// Not skipped, because an element *claiming* geometry and having none is a
    /// broken document rather than an empty one — an element with no solid at all
    /// is the empty case, and it is skipped without comment.
    NoGeometry {
        /// The element whose solid is missing.
        element: ElementId,
    },
    /// An element's geometry reaches coordinates that are not finite, or that no
    /// longer are once narrowed to the f32 every one of these formats mandates.
    ///
    /// Fails here rather than writing `inf` into a vertex buffer, which is a file
    /// that opens and draws nothing.
    NonFiniteGeometry {
        /// The element whose bounds are unusable.
        element: ElementId,
    },
    /// A drawn curve reaches coordinates that are not finite once the export's
    /// coordinate frame has been applied.
    ///
    /// The same condition as [`ExportError::NonFiniteGeometry`], for the one
    /// source that is not an element: `model/curve.rs` is explicit that a drawn
    /// curve has no class, no level and no element id, so it needs its own
    /// locator rather than a borrowed one.
    NonFiniteCurve {
        /// The curve whose coordinates are unusable.
        curve: DrawnCurveId,
    },
    /// Site coordinates were asked for and the document has no georeference.
    ///
    /// Refused rather than falling back to local coordinates, which is the one
    /// failure in this list that a user cannot see in the file they receive:
    /// metres from an arbitrary origin and metres from a survey origin look
    /// alike until somebody sets the drawing out.
    NotGeoreferenced,
    /// [`export_stl_element`] was handed an id this document does not hold.
    UnknownElement {
        /// The id that did not resolve.
        element: ElementId,
    },
    /// More triangles than the format's count field can name — binary STL counts
    /// its facets in a `u32`.
    ///
    /// Refused rather than truncated, for the reason `persist::wire::put_count`
    /// refuses a long list: a truncating cast writes a file that reads back
    /// short and plausible.
    TooManyTriangles {
        /// How many there were.
        count: usize,
    },
    /// The file would be longer than its own length field can describe — a
    /// `.glb` states its total size in a `u32`.
    ///
    /// Separate from [`ExportError::TooManyTriangles`] because it is a different
    /// sentence: the geometry is nameable and the *container* is not, so
    /// splitting the export would help where dropping triangles would not.
    TooLarge {
        /// How many bytes it came to.
        bytes: usize,
    },
    /// An element's solid carries a curved edge, which the IFC export's
    /// `IfcPolygonalFaceSet` cannot represent exactly.
    ///
    /// Refused rather than silently chorded, because §6.3 promises the IFC's
    /// exact f64 polygons and a volume that matches the kernel's — a chord
    /// would quietly break both. No producer can mint a curved solid edge
    /// today (`extrude` rejects arc profiles; the Circle tool chords before
    /// extruding, D17), so this refusal also names its own extension (**D12**):
    /// when curved carriers land, the IFC body learns to chord under the
    /// shared [`ChordBudget`](crate::kernel::tess::ChordBudget) instead.
    CurvedEdge {
        /// The element whose geometry has the curved edge.
        element: ElementId,
    },
    /// The IFC export was asked to run under a nil
    /// [`DocumentId`](super::DocumentId), which derives every GlobalId from
    /// nowhere — two *different* documents would export identical ids, and
    /// consumers diff successive drops by GlobalId (§6.3).
    NoDocumentIdentity,
    /// A section cut could not be computed against one element's solid
    /// (`TOOL-152`; [`SectionError`] is re-exported from
    /// `crate::kernel::ops::section`, and the variant lives here because the
    /// export's caller matches on this type alone).
    ///
    /// Carries the kernel's own [`SectionError`] rather than re-wording it,
    /// for [`ExportError::Tessellation`]'s reason: the refusal is the
    /// modelling answer ("face 12 is not planar"), and the drafting tier
    /// inherits it verbatim rather than dropping the section from a drawing
    /// that would then look complete.
    Section {
        /// The element whose solid refused the cut.
        element: ElementId,
        /// What the section op refused.
        source: SectionError,
    },
}

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Tessellation { element, source } => write!(
                f,
                "element {} cannot be meshed for export: {source}",
                Located(*element)
            ),
            Self::NoGeometry { element } => write!(
                f,
                "element {}'s solid is not in this document's topology",
                Located(*element)
            ),
            Self::NonFiniteGeometry { element } => write!(
                f,
                "element {} reaches coordinates no mesh format can hold",
                Located(*element)
            ),
            Self::NonFiniteCurve { curve } => write!(
                f,
                "drawn curve {}/{} reaches coordinates this export cannot write",
                curve.entity().index(),
                curve.entity().generation()
            ),
            Self::NotGeoreferenced => f.write_str(
                "this document has no georeference, so it has no site coordinates to export",
            ),
            Self::UnknownElement { element } => {
                write!(
                    f,
                    "there is no element {} in this document",
                    Located(*element)
                )
            }
            Self::TooManyTriangles { count } => write!(
                f,
                "this export holds {count} triangle(s), more than the format's count field can name"
            ),
            Self::TooLarge { bytes } => write!(
                f,
                "this export comes to {bytes} byte(s), more than the container's length field can \
                 describe"
            ),
            Self::CurvedEdge { element } => write!(
                f,
                "element {} has a curved edge, which the IFC polygonal face set cannot carry \
                 exactly",
                Located(*element)
            ),
            Self::NoDocumentIdentity => f.write_str(
                "this document has no identity yet, so stable IFC GlobalIds cannot be derived; \
                 save it to mint one",
            ),
            Self::Section { element, source } => write!(
                f,
                "element {} cannot be sectioned for export: {source}",
                Located(*element)
            ),
        }
    }
}

impl std::error::Error for ExportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Tessellation { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// An [`ElementId`] as it reads in a sentence: `index/generation`.
///
/// `ElementId`'s own `Debug` is the arena pair wrapped in two type names, which
/// is the right thing in a test failure and the wrong thing in a message shown to
/// somebody whose export did not run.
struct Located(ElementId);

impl fmt::Display for Located {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let id = self.0.entity();
        write!(f, "{}/{}", id.index(), id.generation())
    }
}

/// One element, tessellated and ready for any of the three writers.
///
/// The mesh is in **local** coordinates about [`ExportObject::origin`]; the model
/// coordinate of a vertex is `origin + position`, computed in f64. See the module
/// header for why the origin is per object.
pub(super) struct ExportObject {
    /// Which element this is, for a refusal and for glTF's `extras`.
    pub(super) element: ElementId,
    /// Its class, for `extras` and the fallback name.
    pub(super) class: ElementClass,
    /// A non-empty, single-line name — the element's own, or `Class-index`.
    pub(super) name: String,
    /// The model-space point the mesh's coordinates are relative to.
    pub(super) origin: DVec3,
    /// The model-space bounds of the solid, before the origin was subtracted.
    ///
    /// Kept because the writers that must narrow a *model* coordinate to f32
    /// (STL) can check the whole object in two comparisons instead of six per
    /// vertex: every vertex lies inside these bounds by construction.
    pub(super) bounds: (DVec3, DVec3),
    /// The mesh itself: per-face vertices, CCW from outside, voids inward.
    pub(super) mesh: MeshData,
}

impl ExportObject {
    /// The model-space position of one of the mesh's vertices, in f64.
    ///
    /// The addition is the point of the whole per-object origin: the f32 vertex
    /// carries the *local* magnitude, so what is lost is a fraction of the
    /// object's own size rather than of its distance from the model origin.
    pub(super) fn point(&self, vertex: usize) -> DVec3 {
        let p = self.mesh.vertices[vertex].position;
        self.origin + DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2]))
    }
}

/// Tessellate every exportable element of `snapshot`, in document order.
///
/// Document order is arena order, which is stable across a save and a load
/// (invariant 7, §4.3.5), so two exports of one document are byte-identical —
/// the property §4.3.1 asks of the native format, and free here because nothing
/// in the walk iterates a hash map.
pub(super) fn objects(snapshot: &Snapshot) -> Result<Vec<ExportObject>, ExportError> {
    let mut out = Vec::new();
    for (id, _) in snapshot.document.elements() {
        if let Some(object) = object(snapshot, id)? {
            out.push(object);
        }
    }
    Ok(out)
}

/// One element, or `None` when it has nothing to export.
///
/// `None` covers the two states that are *not* failures: an element with no
/// solid, and a hidden one. A caller that named this element specifically —
/// [`export_stl_element`] — turns that into a refusal, because "nothing came
/// out" has to be a sentence when somebody asked for one thing by name; the
/// whole-document walk simply skips it.
///
/// Per element rather than only in bulk so that exporting one object cannot fail
/// on a *different* object's broken geometry.
pub(super) fn object(
    snapshot: &Snapshot,
    id: ElementId,
) -> Result<Option<ExportObject>, ExportError> {
    let Some(element) = snapshot.document.element(id) else {
        return Ok(None);
    };
    if !element.visible() {
        return Ok(None);
    }
    let Some(solid) = element.solid() else {
        return Ok(None);
    };

    let topology = &snapshot.topology;
    let bounds = solid_bounds(topology, solid).ok_or(ExportError::NoGeometry { element: id })?;
    let centre = (bounds.0 + bounds.1) * 0.5;
    let origin = RenderOrigin::new(centre).ok_or(ExportError::NonFiniteGeometry { element: id })?;
    let mesh = tessellate_solid(topology, solid, origin, snapshot.document.tolerance()).map_err(
        |source| ExportError::Tessellation {
            element: id,
            source,
        },
    )?;
    if mesh.is_empty() {
        // Unreachable through the kernel as it stands — a solid with no
        // triangles has no vertices either, and `solid_bounds` refused that
        // above. Checked anyway because what it prevents is not a wrong number:
        // glTF forbids a zero-count accessor, so an empty mesh writes a file no
        // viewer opens, and OBJ writes an `o` with nothing under it. "Nothing to
        // write" is the same answer either way.
        return Err(ExportError::NoGeometry { element: id });
    }

    Ok(Some(ExportObject {
        element: id,
        class: element.class(),
        name: object_name(id, element),
        origin: centre,
        bounds,
        mesh,
    }))
}

/// A name for one element that a line-oriented format can hold.
///
/// The element's own name wins, with control characters replaced by spaces: OBJ's
/// `o` statement runs to the end of the line, so a newline in a name would split
/// one object into an object and a syntax error. An element with no name — or one
/// whose name is only whitespace once the control characters are gone — is named
/// after its class and arena slot, which is stable across a save and unique
/// within a document.
fn object_name(id: ElementId, element: &Element) -> String {
    let cleaned: String = element
        .name()
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        format!("{:?}-{}", element.class(), id.entity().index())
    } else {
        cleaned.to_string()
    }
}

/// A count the format's `u32` field can name, or [`ExportError::TooManyTriangles`].
fn triangle_count(count: usize) -> Result<u32, ExportError> {
    u32::try_from(count).map_err(|_| ExportError::TooManyTriangles { count })
}

#[cfg(test)]
mod tests {
    use super::tests_support::{box_snapshot, named, snapshot_with};
    use super::*;
    use crate::kernel::topo::id::EntityId;
    use crate::kernel::topo::Topology;

    /// The refusal that §6.1 asks for by name: an object whose geometry cannot be
    /// meshed stops the export and **says which object**, rather than being
    /// dropped from a file that then looks complete.
    #[test]
    fn a_solid_that_cannot_be_meshed_names_its_element() {
        let mut snapshot = box_snapshot();
        let (id, _) = snapshot
            .document
            .elements()
            .next()
            .expect("the fixture has one element");
        // The solid is gone but the element still claims it -- exactly the state
        // a dropped handle leaves behind.
        snapshot.topology = Topology::new();

        assert_eq!(
            objects(&snapshot).err(),
            Some(ExportError::NoGeometry { element: id })
        );
        assert_eq!(
            export_obj(&snapshot).err(),
            Some(ExportError::NoGeometry { element: id })
        );
        assert_eq!(
            export_stl(&snapshot).err(),
            Some(ExportError::NoGeometry { element: id })
        );
        assert_eq!(
            export_glb(&snapshot).err(),
            Some(ExportError::NoGeometry { element: id })
        );
    }

    /// An element with no solid is not a failure and not a refusal: it has
    /// nothing to write. The distinction matters because the *other* case —
    /// claiming a solid that is not there — must not be quietly folded into it.
    #[test]
    fn an_element_without_geometry_is_skipped_rather_than_refused() {
        let mut snapshot = box_snapshot();
        snapshot.document.add_element(ElementClass::Space);

        let objects = objects(&snapshot).expect("one box and one empty element");
        assert_eq!(objects.len(), 1);
    }

    /// Hiding is a document fact the render walk, the raycast and the camera
    /// framing all honour; an export is a fourth consumer of the same predicate.
    #[test]
    fn a_hidden_element_is_not_exported() {
        let mut snapshot = box_snapshot();
        let (id, _) = snapshot.document.elements().next().expect("one element");
        assert!(snapshot
            .document
            .element_mut(id)
            .expect("live")
            .set_visible(false));

        assert!(objects(&snapshot).expect("nothing to mesh").is_empty());
        assert_eq!(export_stl(&snapshot).expect("an empty export").len(), 84);
    }

    /// The mesh is local and the origin is the object's own centre, so a
    /// building 8 km out is meshed about itself rather than about the model
    /// origin. Both halves are asserted, because the property only holds if the
    /// writers add the origin back: the *model* point must land where the model
    /// says, to well under a millimetre, while the *local* coordinates stay
    /// small.
    #[test]
    fn geometry_is_local_to_its_own_centre_and_recomposes_in_model_space() {
        let far = DVec3::new(8_000.0, -6_000.0, 0.0);
        let snapshot = snapshot_with(far, 4.0, 3.0);
        let objects = objects(&snapshot).expect("a distant box meshes");
        let object = &objects[0];

        let (min, max) = object.mesh.bounds().expect("a box has vertices");
        assert!(
            min.abs().max_element() <= 2.5 && max.abs().max_element() <= 2.5,
            "local coordinates must stay near the object: {min} {max}"
        );

        let model_min = object.bounds.0;
        let mut lowest = f64::INFINITY;
        for i in 0..object.mesh.vertices.len() {
            lowest = lowest.min(object.point(i).x);
        }
        assert!(
            (lowest - model_min.x).abs() < 1.0e-9,
            "recomposed model coordinate drifted: {lowest} vs {}",
            model_min.x
        );
    }

    /// Determinism, §4.3.1's property applied to the exports: the same document
    /// writes the same bytes, because the walk is arena order and nothing below
    /// it iterates a hash map.
    #[test]
    fn one_document_exports_identical_bytes_every_time() {
        let snapshot = box_snapshot();
        assert_eq!(
            export_obj(&snapshot).expect("obj"),
            export_obj(&snapshot).expect("obj")
        );
        assert_eq!(
            export_stl(&snapshot).expect("stl"),
            export_stl(&snapshot).expect("stl")
        );
        assert_eq!(
            export_glb(&snapshot).expect("glb"),
            export_glb(&snapshot).expect("glb")
        );
    }

    /// A name has to survive two line-oriented formats, so it is single-line and
    /// never empty. The fallback is the class and the arena slot, which is stable
    /// across a save.
    #[test]
    fn a_name_is_single_line_and_never_empty() {
        let cases = [
            (None, "Wall-0"),
            (Some(""), "Wall-0"),
            (Some("   "), "Wall-0"),
            (Some("Party wall"), "Party wall"),
            (Some("two\nlines"), "two lines"),
            (Some("\ttabbed\r\n"), "tabbed"),
            (Some("Wand mit Öffnung"), "Wand mit Öffnung"),
        ];
        for (given, expected) in cases {
            let snapshot = named(given);
            let objects = objects(&snapshot).expect("a box meshes");
            assert_eq!(objects[0].name, expected, "for {given:?}");
        }
    }

    /// The first curve of a fresh document, which is slot `4`'s neighbour in
    /// nobody's arena — a `DrawnCurveId` cannot be built outside `model`, so the
    /// locator test below mints a real one.
    fn curve_id_of_a_new_document() -> crate::model::DrawnCurveId {
        let mut document = crate::model::Document::new();
        let tol = *document.tolerance();
        let curve = crate::model::DrawnCurve::polyline(vec![DVec3::ZERO, DVec3::X], &tol)
            .expect("two points");
        document.add_curve(curve)
    }

    /// Every refusal prints something, and prints the element it is about —
    /// `error.rs`'s rule, which exists because an error nobody can read is an
    /// error nobody can act on.
    #[test]
    fn every_refusal_prints_something_locating() {
        let element = ElementId::from_entity(EntityId::new(4, 2));
        let refusals = [
            ExportError::Tessellation {
                element,
                source: TessError::DeadHandle,
            },
            ExportError::NoGeometry { element },
            ExportError::NonFiniteGeometry { element },
            ExportError::NonFiniteCurve {
                curve: curve_id_of_a_new_document(),
            },
            ExportError::NotGeoreferenced,
            ExportError::UnknownElement { element },
            ExportError::TooManyTriangles { count: 9 },
            ExportError::TooLarge { bytes: 9 },
            ExportError::CurvedEdge { element },
            ExportError::NoDocumentIdentity,
            ExportError::Section {
                element,
                source: SectionError::TangledSection,
            },
        ];
        for refusal in refusals {
            let text = refusal.to_string();
            assert!(text.len() > 20, "{refusal:?} prints `{text}`");
            match refusal {
                ExportError::TooManyTriangles { .. } | ExportError::TooLarge { .. } => {
                    assert!(text.contains('9'), "{refusal:?} prints `{text}`");
                }
                // Refusals about the document rather than a thing in it.
                ExportError::NotGeoreferenced => {
                    assert!(text.contains("georeference"), "prints `{text}`");
                }
                ExportError::NoDocumentIdentity => {
                    assert!(text.contains("GlobalIds"), "prints `{text}`");
                }
                // Located, but in the curve arena rather than the element one.
                ExportError::NonFiniteCurve { .. } => {
                    assert!(text.contains("curve 0/0"), "prints `{text}`");
                }
                _ => assert!(text.contains("4/2"), "{refusal:?} prints `{text}`"),
            }
        }
    }

    /// A count that does not fit the format's field is refused rather than
    /// truncated: a wrapped count writes a file that reads back short under a
    /// header that still parses.
    #[test]
    fn a_triangle_count_the_format_cannot_name_is_refused() {
        assert_eq!(triangle_count(12), Ok(12));
        let too_many = u32::MAX as usize + 1;
        assert_eq!(
            triangle_count(too_many),
            Err(ExportError::TooManyTriangles { count: too_many })
        );
    }
}

#[cfg(test)]
pub(super) mod tests_support {
    //! Fixtures the three writers' own test modules share.
    //!
    //! One box, built through [`extrude`](crate::kernel::ops::extrude::extrude)
    //! so the topology is the one a real document carries, with knobs for the two
    //! things the exporters are sensitive to: where it is (the per-object origin)
    //! and what it is called (the line-oriented formats).

    use crate::command::history::Snapshot;
    use crate::kernel::ops::extrude::{extrude, Profile};
    use crate::kernel::topo::id::FeatureId;
    use crate::kernel::topo::SolidId;
    use crate::model::{ElementClass, ElementId};
    use glam::DVec3;

    /// A `side` × `side` × `height` box with its lower corner at `at`.
    pub(super) fn add_box(snapshot: &mut Snapshot, at: DVec3, side: f64, height: f64) -> SolidId {
        let square = [
            at,
            at + DVec3::new(side, 0.0, 0.0),
            at + DVec3::new(side, side, 0.0),
            at + DVec3::new(0.0, side, 0.0),
        ];
        let tol = *snapshot.document.tolerance();
        let feature = u32::try_from(snapshot.topology.solids().len() + 1).expect("a few solids");
        extrude(
            &mut snapshot.topology,
            &Profile::polygon(&square, &[]),
            DVec3::Z * height,
            FeatureId::new(feature),
            &tol,
        )
        .expect("a closed square sweeps")
    }

    /// One wall element holding a box at `at`.
    pub(super) fn snapshot_with(at: DVec3, side: f64, height: f64) -> Snapshot {
        let mut snapshot = Snapshot::default();
        let solid = add_box(&mut snapshot, at, side, height);
        let id = snapshot.document.add_element(ElementClass::Wall);
        snapshot
            .document
            .element_mut(id)
            .expect("just added")
            .set_solid(Some(solid))
            .expect("authored");
        snapshot
    }

    /// The default fixture: a 4 m × 4 m × 3 m box at the origin, so its volume is
    /// 48 m³ and every writer's volume test has the same number to hit.
    pub(super) fn box_snapshot() -> Snapshot {
        snapshot_with(DVec3::ZERO, 4.0, 3.0)
    }

    /// [`box_snapshot`] with the element's name set (or deliberately not).
    pub(super) fn named(name: Option<&str>) -> Snapshot {
        let mut snapshot = box_snapshot();
        let (id, _) = snapshot.document.elements().next().expect("one element");
        snapshot
            .document
            .element_mut(id)
            .expect("live")
            .set_name(name.map(str::to_string));
        snapshot
    }

    /// The only element of a one-element fixture.
    pub(super) fn only_element(snapshot: &Snapshot) -> ElementId {
        let (id, _) = snapshot.document.elements().next().expect("one element");
        id
    }
}
