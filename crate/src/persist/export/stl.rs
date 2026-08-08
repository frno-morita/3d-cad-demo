//! Binary STL: triangles, facet normals, nothing else. Task `F4`,
//! PERSISTENCE.md §6.1.
//!
//! Near-free given [`MeshData`](crate::geometry::MeshData), and the void
//! convention does the one thing that usually needs special-casing: tessellation
//! gives a cavity inward normals, so **printed volume is material volume** with
//! no arithmetic here at all.
//!
//! ## What the format cannot do, and what this writer does about it
//!
//! - **No objects.** A binary STL is one flat triangle soup with an 80-byte
//!   comment. That is why there are two entry points rather than one:
//!   [`export_stl`] merges the document, and [`export_stl_element`] writes one
//!   element, which §6.1 names as the default for the printing case. Neither is
//!   a mode flag on the other, because a caller that wants five files wants five
//!   `Vec<u8>`s and a caller that wants one wants one.
//! - **No transforms and no f64.** Every coordinate is an absolute f32 in one
//!   space, so the per-object origin the walk chose cannot be carried in the
//!   file: it is added back and the sum is narrowed. At the model's own ±1e4 m
//!   bound that is ~1 mm — the format's own limit, shared with every other STL
//!   ever written, and the reason glTF is first in the roster and this is
//!   "alongside". The narrowing is checked once per object against its bounds
//!   rather than per vertex, and a document that would write `inf` is refused as
//!   [`ExportError::NonFiniteGeometry`] instead.
//! - **No way to say "this is binary".** The convention is negative: a reader
//!   decides a file is ASCII STL when it starts with `solid`. So the header must
//!   not, and this one starts with `Aurora`. It is not decoration — a binary file
//!   whose header happens to begin `solid` is read as an empty ASCII solid by
//!   half the tools in existence.

use super::{object, objects, triangle_count, ExportError, ExportObject};
use crate::command::history::Snapshot;
use crate::model::ElementId;
use crate::persist::bytes::{put_f32, put_raw, put_u16, put_u32};
use glam::DVec3;

/// The fixed-size preamble: 80 bytes of comment and a `u32` facet count.
const HEADER_BYTES: usize = 84;

/// One facet: a normal, three corners, and the attribute count nothing uses.
const FACET_BYTES: usize = 4 * 3 * 4 + 2;

/// What goes in the 80-byte header. Must not start with `solid`.
const HEADER: &[u8] = b"Aurora binary STL - model space, Z-up, 1 unit = 1 metre";

/// Write every visible element of `snapshot` as one binary STL.
///
/// Merged, because STL has no object structure to keep them apart — if the
/// objects need to stay separate, that is [`export_stl_element`] and one file
/// each.
pub fn export_stl(snapshot: &Snapshot) -> Result<Vec<u8>, ExportError> {
    write(&objects(snapshot)?)
}

/// Write one element of `snapshot` as a binary STL — §6.1's per-solid default.
///
/// Refuses an id this document does not hold
/// ([`ExportError::UnknownElement`]) and an element with no geometry to write
/// ([`ExportError::NoGeometry`]), rather than producing the empty file both
/// would otherwise silently yield. A *hidden* element is refused the same way:
/// the caller named it, so "nothing came out" has to be a sentence rather than a
/// zero-triangle file.
pub fn export_stl_element(snapshot: &Snapshot, element: ElementId) -> Result<Vec<u8>, ExportError> {
    if snapshot.document.element(element).is_none() {
        return Err(ExportError::UnknownElement { element });
    }
    let Some(object) = object(snapshot, element)? else {
        return Err(ExportError::NoGeometry { element });
    };
    write(std::slice::from_ref(&object))
}

/// The format itself, over a list the callers above have already chosen.
fn write(objects: &[ExportObject]) -> Result<Vec<u8>, ExportError> {
    let triangles: usize = objects.iter().map(|o| o.mesh.triangle_count()).sum();
    let count = triangle_count(triangles)?;

    let mut out = Vec::with_capacity(HEADER_BYTES + triangles * FACET_BYTES);
    let mut header = [0u8; 80];
    header[..HEADER.len()].copy_from_slice(HEADER);
    put_raw(&mut out, &header);
    put_u32(&mut out, count);

    for object in objects {
        // One check for the whole object: every vertex is inside these bounds,
        // so if both corners narrow finitely, so does every coordinate between
        // them.
        for corner in [object.bounds.0, object.bounds.1] {
            if !corner.as_vec3().is_finite() {
                return Err(ExportError::NonFiniteGeometry {
                    element: object.element,
                });
            }
        }

        for triangle in object.mesh.indices.chunks_exact(3) {
            // Flat shading: all three corners carry the same normal, so the
            // facet normal is any of them. It is already unit and already points
            // away from material.
            let normal = object.mesh.vertices[triangle[0] as usize].normal;
            put_f32(&mut out, normal[0]);
            put_f32(&mut out, normal[1]);
            put_f32(&mut out, normal[2]);
            for corner in triangle {
                put_point(&mut out, object.point(*corner as usize));
            }
            // "Attribute byte count": zero. Some tools smuggle a colour in here;
            // there is no agreed meaning, so writing anything else is writing
            // noise one importer in ten will act on.
            put_u16(&mut out, 0);
        }
    }

    Ok(out)
}

/// One model-space point, narrowed to the f32 triple the format stores.
fn put_point(out: &mut Vec<u8>, point: DVec3) {
    let point = point.as_vec3();
    put_f32(out, point.x);
    put_f32(out, point.y);
    put_f32(out, point.z);
}

#[cfg(test)]
mod tests {
    use super::super::tests_support::{add_box, box_snapshot, only_element, snapshot_with};
    use super::*;
    use crate::kernel::topo::id::EntityId;
    use crate::model::ElementClass;

    /// Binary STL as a reader reads it: 84 bytes of preamble, then fixed 50-byte
    /// records. Asserts the framing on the way through, so a writer that drifted
    /// by a field fails here rather than producing plausible garbage.
    fn parse(bytes: &[u8]) -> Vec<[DVec3; 3]> {
        assert!(
            !bytes.starts_with(b"solid"),
            "a binary STL beginning `solid` is read as an ASCII one"
        );
        let count = u32::from_le_bytes(bytes[80..84].try_into().expect("four bytes")) as usize;
        assert_eq!(
            bytes.len(),
            HEADER_BYTES + count * FACET_BYTES,
            "the declared count and the file length must agree"
        );

        let mut triangles = Vec::with_capacity(count);
        for index in 0..count {
            let at = HEADER_BYTES + index * FACET_BYTES;
            let float = |offset: usize| -> f64 {
                let start = at + offset * 4;
                let bits = bytes[start..start + 4].try_into().expect("four bytes");
                f64::from(f32::from_le_bytes(bits))
            };
            let normal = DVec3::new(float(0), float(1), float(2));
            assert!(
                (normal.length() - 1.0).abs() < 1.0e-6,
                "a facet normal must be unit: {normal}"
            );
            let corner =
                |n: usize| DVec3::new(float(3 + n * 3), float(4 + n * 3), float(5 + n * 3));
            let triangle = [corner(0), corner(1), corner(2)];

            // The facet normal must agree with the winding, or a slicer picks
            // one of the two and they disagree about which side is inside.
            let geometric = (triangle[1] - triangle[0])
                .cross(triangle[2] - triangle[0])
                .normalize();
            assert!(
                geometric.dot(normal) > 0.9,
                "normal {normal} disagrees with winding {geometric}"
            );

            let attribute = u16::from_le_bytes(
                bytes[at + 48..at + 50]
                    .try_into()
                    .expect("the attribute field"),
            );
            assert_eq!(attribute, 0);
            triangles.push(triangle);
        }
        triangles
    }

    /// The divergence theorem over the exported facets.
    fn volume(triangles: &[[DVec3; 3]]) -> f64 {
        let Some(origin) = triangles.first().map(|t| t[0]) else {
            return 0.0;
        };
        let mut total = 0.0;
        for [a, b, c] in triangles {
            let a = *a - origin;
            let b = *b - origin;
            let c = *c - origin;
            total += a.dot(b.cross(c));
        }
        total / 6.0
    }

    /// §6.1's test. f32 coordinates at 4 m give about six digits, so the
    /// agreement is asserted at 1e-3 m³ rather than at the kernel's own
    /// precision — which is the honest limit of the format, not of the writer.
    #[test]
    fn the_exported_volume_is_the_kernels_volume() {
        let snapshot = box_snapshot();
        let solid = snapshot.topology.solids().ids().next().expect("one solid");
        let truth = snapshot
            .topology
            .solid_volume(solid)
            .expect("a live solid")
            .abs();

        let triangles = parse(&export_stl(&snapshot).expect("a box exports"));
        assert_eq!(triangles.len(), 12);
        assert!(
            (volume(&triangles) - truth).abs() < 1.0e-3,
            "exported {} against {truth}",
            volume(&triangles)
        );
    }

    /// The whole document is one soup, and the count field says how big.
    #[test]
    fn every_element_lands_in_one_file() {
        let mut snapshot = box_snapshot();
        let second = add_box(&mut snapshot, DVec3::new(20.0, 0.0, 0.0), 2.0, 2.0);
        let id = snapshot.document.add_element(ElementClass::Column);
        snapshot
            .document
            .element_mut(id)
            .expect("just added")
            .set_solid(Some(second))
            .expect("authored");

        let bytes = export_stl(&snapshot).expect("two boxes export");
        assert_eq!(bytes.len(), HEADER_BYTES + 24 * FACET_BYTES);
        let triangles = parse(&bytes);
        assert_eq!(triangles.len(), 24);
        // Both boxes are there: 8 m3 out at x = 20 plus 48 m3 at the origin.
        assert!((volume(&triangles) - 56.0).abs() < 1.0e-2);
    }

    /// The per-element file is the printing default, and it holds only that
    /// element.
    #[test]
    fn one_element_can_be_written_on_its_own() {
        let mut snapshot = box_snapshot();
        let first = only_element(&snapshot);
        let second_solid = add_box(&mut snapshot, DVec3::new(20.0, 0.0, 0.0), 2.0, 2.0);
        let second = snapshot.document.add_element(ElementClass::Column);
        snapshot
            .document
            .element_mut(second)
            .expect("just added")
            .set_solid(Some(second_solid))
            .expect("authored");

        let triangles = parse(&export_stl_element(&snapshot, first).expect("the wall exports"));
        assert_eq!(triangles.len(), 12);
        assert!((volume(&triangles) - 48.0).abs() < 1.0e-3);
    }

    /// Naming an element that cannot be written is a sentence, not an empty
    /// file: the caller asked for that one, so silence would be a lie about it.
    #[test]
    fn an_element_with_nothing_to_write_is_refused_by_name() {
        let mut snapshot = box_snapshot();
        let ghost = ElementId::from_entity(EntityId::new(97, 3));
        assert_eq!(
            export_stl_element(&snapshot, ghost),
            Err(ExportError::UnknownElement { element: ghost })
        );

        let empty = snapshot.document.add_element(ElementClass::Space);
        assert_eq!(
            export_stl_element(&snapshot, empty),
            Err(ExportError::NoGeometry { element: empty })
        );

        let hidden = only_element(&snapshot);
        assert!(snapshot
            .document
            .element_mut(hidden)
            .expect("live")
            .set_visible(false));
        assert_eq!(
            export_stl_element(&snapshot, hidden),
            Err(ExportError::NoGeometry { element: hidden })
        );
    }

    /// An empty document is 84 bytes: the header and a zero count. A reader must
    /// still be able to open it.
    #[test]
    fn an_empty_document_is_a_header_and_a_zero_count() {
        let bytes = export_stl(&Snapshot::default()).expect("nothing exports fine");
        assert_eq!(bytes.len(), HEADER_BYTES);
        assert!(parse(&bytes).is_empty());
        assert!(bytes.starts_with(b"Aurora"));
        // The unused tail of the header is zeroed rather than left uninitialised
        // -- determinism, and no stack bytes in a file the user sends somebody.
        assert!(bytes[HEADER.len()..80].iter().all(|&b| b == 0));
    }

    /// STL has one coordinate space and no transforms, so a distant object is
    /// written at its absolute position and pays f32 for it. The site-scale
    /// error is the format's; what must not happen is the object landing
    /// somewhere else.
    #[test]
    fn a_distant_object_is_written_in_model_space() {
        let snapshot = snapshot_with(DVec3::new(8_000.0, -6_000.0, 0.0), 4.0, 3.0);
        let triangles = parse(&export_stl(&snapshot).expect("a distant box exports"));
        let lowest = triangles
            .iter()
            .flatten()
            .map(|p| p.x)
            .fold(f64::INFINITY, f64::min);
        assert!(
            (lowest - 8_000.0).abs() < 1.0e-2,
            "the box moved: {lowest} instead of 8000"
        );
    }
}
