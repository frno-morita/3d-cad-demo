//! Wavefront OBJ: the lowest common denominator that everything opens. Task
//! `F4`, PERSISTENCE.md §6.1.
//!
//! Text, one `o` per element, positions and normals, triangles. There is no
//! material library, no texture and no `.mtl` beside it: the model has no
//! materials to write yet, and an empty `usemtl` would be a promise the document
//! cannot keep.
//!
//! ## Three choices worth knowing about
//!
//! **Full-precision decimal, printed with `Display`.** Rust's `Display` for f64
//! is the shortest decimal that round-trips *and* never uses exponent notation —
//! `0.0000001`, not `1e-7`. Both are legal to a `strtod`-based reader, which is
//! nearly all of them, but OBJ's readers are forty years of hand-written
//! scanners and the exponent form is the one that finds the exceptions. There is
//! no cost: the digits round-trip either way.
//!
//! **Model space, Z-up, metres — stated in a comment because the format cannot
//! state it.** OBJ carries no unit and no axis convention, so importers guess,
//! and the two common guesses (Y-up, and "whatever the last file was") are both
//! wrong here. The comment is for the human who opens the file when the import
//! looks rotated; the fix is in the importer's axis setting, not in this writer,
//! because rewriting vertices would make the file disagree with every other
//! export of the same document.
//!
//! **The precision the per-object origin buys is real here.** A vertex is
//! written as `origin + local` computed in f64, where `local` is the f32
//! coordinate about the object's own centre — so a 5 cm sill on a building 8 km
//! from the model origin keeps its shape to well under a micron, where narrowing
//! the model coordinate directly would have quantised it to ~0.5 mm. What OBJ
//! cannot fix is that the *tessellation* is f32 to begin with (invariant 2); this
//! makes that the only loss instead of the smaller of two.

use std::fmt::Write as _;

use super::{objects, ExportError};
use crate::command::history::Snapshot;

/// Write `snapshot` as a Wavefront OBJ document.
///
/// One `o` group per visible element that has geometry, in document order.
/// Vertex indices are file-global and 1-based, as the format requires; each face
/// references position and normal with the same index because tessellation emits
/// per-face vertices (flat shading), so the two arrays run in step.
///
/// Refuses — naming the element — rather than omitting an object it could not
/// mesh. See the module header of `persist::export` for why.
pub fn export_obj(snapshot: &Snapshot) -> Result<String, ExportError> {
    let objects = objects(snapshot)?;

    let mut out = String::new();
    out.push_str("# Wavefront OBJ written by Aurora\n");
    out.push_str("# Model space: Z-up, right-handed, 1 unit = 1 metre\n");
    let _ = writeln!(out, "# {} object(s)", objects.len());

    // OBJ indices count every `v` in the file, from 1.
    let mut base = 0usize;
    for object in &objects {
        let _ = writeln!(
            out,
            "# element {}/{} class {:?}",
            object.element.entity().index(),
            object.element.entity().generation(),
            object.class
        );
        let _ = writeln!(out, "o {}", object.name);

        for index in 0..object.mesh.vertices.len() {
            let p = object.point(index);
            let _ = writeln!(out, "v {} {} {}", p.x, p.y, p.z);
        }
        for vertex in &object.mesh.vertices {
            let n = vertex.normal;
            let _ = writeln!(out, "vn {} {} {}", n[0], n[1], n[2]);
        }
        for triangle in object.mesh.indices.chunks_exact(3) {
            let a = base + triangle[0] as usize + 1;
            let b = base + triangle[1] as usize + 1;
            let c = base + triangle[2] as usize + 1;
            let _ = writeln!(out, "f {a}//{a} {b}//{b} {c}//{c}");
        }

        base += object.mesh.vertices.len();
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::super::tests_support::{add_box, box_snapshot, named, only_element, snapshot_with};
    use super::*;
    use crate::model::ElementClass;
    use glam::DVec3;

    /// Everything a reader needs from an OBJ file, read back the way a reader
    /// reads it: positions, per-face normals, and 1-based global indices.
    ///
    /// Deliberately not a general OBJ parser — it accepts exactly the forms this
    /// writer emits, so a change in what is emitted fails here rather than being
    /// absorbed.
    struct Obj {
        positions: Vec<DVec3>,
        normals: Vec<DVec3>,
        triangles: Vec<[usize; 3]>,
        objects: Vec<String>,
    }

    fn parse(text: &str) -> Obj {
        let mut obj = Obj {
            positions: Vec::new(),
            normals: Vec::new(),
            triangles: Vec::new(),
            objects: Vec::new(),
        };
        for line in text.lines() {
            if line.starts_with('#') || line.is_empty() {
                continue;
            }
            let (keyword, rest) = line
                .split_once(' ')
                .expect("every statement has an argument");
            match keyword {
                "o" => obj.objects.push(rest.to_string()),
                "v" | "vn" => {
                    let parts: Vec<f64> = rest
                        .split(' ')
                        .map(|n| n.parse().expect("a decimal number"))
                        .collect();
                    assert_eq!(parts.len(), 3, "a point has three components: {line}");
                    let point = DVec3::new(parts[0], parts[1], parts[2]);
                    if keyword == "v" {
                        obj.positions.push(point);
                    } else {
                        obj.normals.push(point);
                    }
                }
                "f" => {
                    let corners: Vec<usize> = rest
                        .split(' ')
                        .map(|corner| {
                            let (position, normal) =
                                corner.split_once("//").expect("position//normal");
                            assert_eq!(position, normal, "the two arrays run in step");
                            let index: usize = position.parse().expect("an index");
                            assert!(index >= 1, "OBJ indices are 1-based");
                            index - 1
                        })
                        .collect();
                    assert_eq!(corners.len(), 3, "the writer emits triangles: {line}");
                    obj.triangles.push([corners[0], corners[1], corners[2]]);
                }
                other => panic!("unexpected OBJ statement `{other}`"),
            }
        }
        obj
    }

    /// The divergence theorem over the *exported* triangles, in f64.
    fn volume(obj: &Obj) -> f64 {
        let origin = obj.positions[0];
        let mut total = 0.0;
        for [a, b, c] in &obj.triangles {
            let a = obj.positions[*a] - origin;
            let b = obj.positions[*b] - origin;
            let c = obj.positions[*c] - origin;
            total += a.dot(b.cross(c));
        }
        total / 6.0
    }

    /// §6.1's test: the volume of what was written matches the kernel's own
    /// answer for the solid it came from. Positive, so the triangles are also
    /// still wound counter-clockwise seen from outside — a mirrored export
    /// prints the same numbers with the opposite sign.
    #[test]
    fn the_exported_volume_is_the_kernels_volume() {
        let snapshot = box_snapshot();
        let solid = snapshot.topology.solids().ids().next().expect("one solid");
        let truth = snapshot
            .topology
            .solid_volume(solid)
            .expect("a live solid")
            .abs();

        let obj = parse(&export_obj(&snapshot).expect("a box exports"));
        assert!((truth - 48.0).abs() < 1.0e-9, "the fixture is 4x4x3");
        assert!(
            (volume(&obj) - truth).abs() < 1.0e-6,
            "exported {} against {truth}",
            volume(&obj)
        );
    }

    /// A face with an inner loop is where a mesh writer's winding goes wrong
    /// quietly: the hole's triangles must run the other way round the cap, or the
    /// volume comes out as if the hole were solid. The exported number is the
    /// kernel's, hole subtracted.
    #[test]
    fn a_solid_with_a_hole_exports_the_material_volume() {
        use crate::kernel::ops::extrude::{extrude, Profile};
        use crate::kernel::topo::id::FeatureId;

        let mut snapshot = Snapshot::default();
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
        let tol = *snapshot.document.tolerance();
        let solid = extrude(
            &mut snapshot.topology,
            &Profile::polygon(&outer, &[&hole]),
            DVec3::Z * 3.0,
            FeatureId::new(1),
            &tol,
        )
        .expect("a ring with a hole sweeps");
        let id = snapshot.document.add_element(ElementClass::Slab);
        snapshot
            .document
            .element_mut(id)
            .expect("just added")
            .set_solid(Some(solid))
            .expect("authored");

        let truth = snapshot
            .topology
            .solid_volume(solid)
            .expect("a live solid")
            .abs();
        assert!(
            (truth - 45.0).abs() < 1.0e-9,
            "4x4x3 less a 1x1 shaft is 45 m3, not {truth}"
        );

        let obj = parse(&export_obj(&snapshot).expect("the solid exports"));
        assert!(
            (volume(&obj) - truth).abs() < 1.0e-6,
            "exported {} against {truth}",
            volume(&obj)
        );
    }

    /// Indices are file-global: a second object's faces must count past the
    /// first object's vertices, which is the single most common way a
    /// hand-written OBJ writer is wrong — and it produces a file that opens,
    /// with one object folded onto another.
    #[test]
    fn a_second_object_indexes_past_the_first() {
        let mut snapshot = box_snapshot();
        let far = add_box(&mut snapshot, DVec3::new(20.0, 0.0, 0.0), 2.0, 2.0);
        let id = snapshot.document.add_element(ElementClass::Column);
        snapshot
            .document
            .element_mut(id)
            .expect("just added")
            .set_solid(Some(far))
            .expect("authored");

        let obj = parse(&export_obj(&snapshot).expect("two boxes export"));
        assert_eq!(obj.objects.len(), 2);
        assert_eq!(obj.positions.len(), obj.normals.len());
        // Every index resolves, and the highest one reaches the last vertex.
        let highest = obj
            .triangles
            .iter()
            .flatten()
            .copied()
            .max()
            .expect("triangles");
        assert_eq!(highest, obj.positions.len() - 1);
        // The two boxes are 20 m apart, so the second object's vertices must be
        // out there rather than folded onto the first.
        let far_out = obj.positions.iter().filter(|p| p.x > 15.0).count();
        assert_eq!(far_out, 24, "the 2 m box has 24 per-face vertices");
    }

    /// A name reaches the file intact, and a name that would break the format
    /// does not reach it at all: `o` runs to the end of the line.
    #[test]
    fn an_object_name_is_written_on_one_line() {
        let text = export_obj(&named(Some("Party wall \"A\"\nrogue"))).expect("exports");
        let obj = parse(&text);
        assert_eq!(obj.objects, vec!["Party wall \"A\" rogue".to_string()]);
    }

    /// The element is identified in a comment, because OBJ has nowhere else to
    /// put an id and two elements may legitimately share a name.
    #[test]
    fn each_object_carries_its_element_id_in_a_comment() {
        let snapshot = box_snapshot();
        let id = only_element(&snapshot);
        let text = export_obj(&snapshot).expect("exports");
        assert!(
            text.contains(&format!(
                "# element {}/{} class Wall",
                id.entity().index(),
                id.entity().generation()
            )),
            "{text}"
        );
    }

    /// An empty document is an empty file, not a refusal: a user who exports a
    /// new document gets a file that opens and holds nothing.
    #[test]
    fn an_empty_document_writes_a_header_and_nothing_else() {
        let text = export_obj(&Snapshot::default()).expect("nothing exports fine");
        assert!(text.contains("# 0 object(s)"));
        assert_eq!(parse(&text).positions.len(), 0);
    }

    /// Distance from the model origin costs a mesh format precision. The
    /// per-object origin is what keeps the loss proportional to the object
    /// rather than to the site, and this is the measurement: a 4 m box 8 km out
    /// still has 4 m sides to within a micron.
    #[test]
    fn an_object_far_from_the_model_origin_keeps_its_shape() {
        let snapshot = snapshot_with(DVec3::new(8_000.0, -6_000.0, 0.0), 4.0, 3.0);
        let obj = parse(&export_obj(&snapshot).expect("a distant box exports"));

        let xs: Vec<f64> = obj.positions.iter().map(|p| p.x).collect();
        let min = xs.iter().copied().fold(f64::INFINITY, f64::min);
        let max = xs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        assert!(
            (max - min - 4.0).abs() < 1.0e-6,
            "a 4 m side came out {} m",
            max - min
        );
        assert!(
            (min - 8_000.0).abs() < 1.0e-3,
            "the box moved: {min} instead of 8000"
        );
    }
}
