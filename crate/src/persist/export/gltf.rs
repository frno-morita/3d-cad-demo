//! glTF 2.0 binary (`.glb`): the mesh tier's first format. Task `F4`,
//! PERSISTENCE.md §6.1.
//!
//! One container, two chunks — a JSON header and a binary blob — written by
//! hand, because that is all a `.glb` is and P2 says the roster costs no
//! dependency.
//!
//! ## Why this one is first
//!
//! It is the only format in the mesh tier that can carry the *model* rather than
//! just its triangles. A scene graph gives one node per element, so the objects
//! stay apart and keep their names; `extras` gives every node an arbitrary JSON
//! payload, which is where an element's class, its IFC type, its level and its
//! property sets go. That is the escape hatch §6.1 names: **BIM data visible in a
//! viewer that will never open an IFC file**, at the cost of one JSON object per
//! node.
//!
//! ## The four decisions in this file
//!
//! **Y-up is a node, not a rewrite.** glTF's convention is Y-up; Aurora is Z-up
//! (invariant 5) and stays Z-up in the file. The whole scene hangs off one root
//! node carrying a -90° rotation about X, so a viewer stands the model up and
//! every vertex in the buffer still reads as the model's own coordinate. Baking
//! the rotation into the vertices would make the numbers in this file disagree
//! with the numbers in the OBJ and STL exports of the same document, and with
//! the model itself — for a viewer default.
//!
//! **The per-object origin becomes a node translation.** This is the format that
//! makes the walk's choice pay: a node's `translation` is a JSON number, so the
//! object's f64 centre survives *exactly*, and the f32 vertex data only ever
//! holds the small local coordinate. §6.1 asks for precisely this ("per-node
//! translations keep vertex magnitudes small"), and it is why glTF is the
//! accurate one of the three at site scale despite mandating f32 buffers.
//!
//! **Positions and normals are de-interleaved.** `Vertex` is 36 bytes of
//! position, normal and *colour*, and the colour third is white on every vertex
//! the tessellator emits — white is the identity in `mesh.wgsl`'s
//! `in.color * object.color.rgb`, and `tess.rs` asserts it. `COLOR_0` would
//! therefore multiply the material below by one, at a third of the file's size.
//! Two tight buffer views are smaller and simpler to describe.
//!
//! **Colour is a material, one per distinct colour** (task `F4a`). An element's
//! [`color_override`](crate::model::Element::color_override) becomes a
//! `pbrMetallicRoughness.baseColorFactor`, and objects sharing a colour share one
//! `materials` entry — a hundred walls of one colour cost one material, not a
//! hundred. An element with no override references none and keeps the viewer's
//! default, because [`None`] is the absence of an override rather than a stored
//! grey (D51), and inventing an entry for it here would make "the user chose the
//! default" and "the user chose nothing" the same file.
//!
//! The conversion is the substance of it and is not a file-format question:
//! `color_override` is non-premultiplied **sRGB** bytes with a **linear** alpha,
//! and `baseColorFactor` is **linear** RGBA in 0..1, so the IEC 61966-2-1
//! transfer function is applied per colour channel and the alpha is only scaled.
//! [`srgb_to_linear`] is the same curve `geometry/objects.rs` applies for the
//! render mirror, in f64 rather than f32 and written a second time because that
//! one is private to a module this file may not reach into; the two are pinned
//! against the same three points, and giving them one shared home is `F4d`
//! rather than a widening of this row's file ownership.
//!
//! **D12 — the extension is Phase 7's layered appearance.** `color_override` is
//! one channel of a resolution (material, then layer, then override) that does
//! not exist yet, and `element.rs` is explicit that the resolved answer will be a
//! *different* function. When it lands, [`palette`] is the one call site here
//! that has to learn it: what a material is built from changes, and the array,
//! the dedup and the per-primitive index do not.

use super::json::Json;
use super::{objects, ExportError, ExportObject};
use crate::command::history::Snapshot;
use crate::model::PropertyValue;
use crate::persist::bytes::{put_f32, put_raw, put_u32};

/// `glTF` as the little-endian `u32` the container starts with.
const MAGIC: u32 = 0x4654_6C67;

/// The container version this writer emits. glTF 2.0's is 2.
const CONTAINER_VERSION: u32 = 2;

/// `JSON`, the first chunk's type.
const CHUNK_JSON: u32 = 0x4E4F_534A;

/// `BIN\0`, the second chunk's type.
const CHUNK_BIN: u32 = 0x004E_4942;

/// glTF's `componentType` for `f32`.
const COMPONENT_F32: usize = 5126;

/// glTF's `componentType` for `u32`.
const COMPONENT_U32: usize = 5125;

/// glTF's `target` for a vertex attribute buffer (`ARRAY_BUFFER`).
const TARGET_ARRAY: usize = 34962;

/// glTF's `target` for an index buffer (`ELEMENT_ARRAY_BUFFER`).
const TARGET_ELEMENT_ARRAY: usize = 34963;

/// Half a right angle's cosine and sine: the -90°-about-X quaternion's two
/// non-zero components.
///
/// Written as `[x, y, z, w]`, glTF's order. It maps model `+Z` to glTF `+Y` and
/// model `+Y` to glTF `-Z`, which is the standard Z-up-to-Y-up correction.
const Z_UP_TO_Y_UP: [f64; 4] = [
    -std::f64::consts::FRAC_1_SQRT_2,
    0.0,
    0.0,
    std::f64::consts::FRAC_1_SQRT_2,
];

/// The alpha byte of a colour a viewer may draw without blending.
const OPAQUE: u8 = 255;

/// Which `materials` entry each exported object references, and what the entries
/// are.
///
/// One entry per **distinct** colour rather than per object: a hundred walls of
/// one colour are one material, and a viewer's material list stays readable. The
/// lookup is a linear scan over a list that holds one colour per distinct
/// override in the document, which is short by construction — and a `Vec` rather
/// than a map keeps the walk free of hash iteration order, which is what makes
/// two exports of one document byte-identical (`export/mod.rs`).
struct Palette {
    /// The distinct colours, in first-appearance order over the export walk —
    /// arena order, hence stable across a save and a load.
    colors: Vec<[u8; 4]>,
    /// Per object, in the walk's order: the index into [`Palette::colors`], or
    /// [`None`] for an object whose element pinned no colour.
    of_object: Vec<Option<usize>>,
}

impl Palette {
    /// Whether nothing in this export is coloured, in which case no `materials`
    /// array is written at all — glTF requires a defined array to be non-empty,
    /// so `"materials": []` is a file a strict viewer refuses.
    fn is_empty(&self) -> bool {
        self.colors.is_empty()
    }
}

/// Read every exported object's colour override and fold the duplicates.
///
/// The colour is read from the document rather than carried on
/// [`ExportObject`] because it is this format's business alone: OBJ's colour
/// lives in a sidecar `.mtl` and binary STL's is a convention with several
/// incompatible readings, so neither of the other two mesh writers wants the
/// field.
fn palette(snapshot: &Snapshot, objects: &[ExportObject]) -> Palette {
    let mut colors: Vec<[u8; 4]> = Vec::new();
    let mut of_object = Vec::with_capacity(objects.len());

    for object in objects {
        let color = snapshot
            .document
            .element(object.element)
            .and_then(crate::model::Element::color_override);
        of_object.push(color.map(
            |color| match colors.iter().position(|seen| *seen == color) {
                Some(index) => index,
                None => {
                    colors.push(color);
                    colors.len() - 1
                }
            },
        ));
    }

    Palette { colors, of_object }
}

/// One sRGB-encoded channel, in 0..1, as the linear value a renderer multiplies.
///
/// The IEC 61966-2-1 transfer function, **not** the `x^2.2` approximation: the
/// two differ by nearly a factor of four at the knee, which is the dark end of
/// the range where a user comparing an export against the colour they picked
/// looks first. `geometry/objects.rs` applies the same curve in f32 for the
/// render mirror; this one is f64 because glTF carries JSON numbers and there is
/// no GPU at the far end to narrow for.
fn srgb_to_linear(encoded: f64) -> f64 {
    if encoded <= 0.040_45 {
        encoded / 12.92
    } else {
        ((encoded + 0.055) / 1.055).powf(2.4)
    }
}

/// A stored colour override as glTF's `baseColorFactor`.
///
/// The colour channels are decoded; the **alpha is not**, because coverage is
/// not a perceptual quantity and `element.rs` stores it linear already. Getting
/// that backwards is a transparency that is subtly wrong in every viewer and
/// attributed to the viewer.
fn base_color_factor(color: [u8; 4]) -> [f64; 4] {
    let channel = |byte: u8| srgb_to_linear(f64::from(byte) / 255.0);
    [
        channel(color[0]),
        channel(color[1]),
        channel(color[2]),
        f64::from(color[3]) / 255.0,
    ]
}

/// Where one object's three arrays landed in the binary chunk.
struct Placed {
    positions: usize,
    normals: usize,
    indices: usize,
    vertices: usize,
    corners: usize,
    min: [f32; 3],
    max: [f32; 3],
}

impl Placed {
    /// Bytes the position and normal views each occupy.
    const fn attribute_bytes(&self) -> usize {
        self.vertices * 12
    }

    /// Bytes the index view occupies.
    const fn index_bytes(&self) -> usize {
        self.corners * 4
    }
}

/// Write `snapshot` as a glTF 2.0 binary document.
///
/// One node per visible element that has geometry, under one root node that
/// stands the Z-up model up for a Y-up viewer. Refuses — naming the element —
/// rather than omitting an object it could not mesh.
pub fn export_glb(snapshot: &Snapshot) -> Result<Vec<u8>, ExportError> {
    let objects = objects(snapshot)?;
    let (bin, placed) = binary(&objects);
    let json = document(snapshot, &objects, &placed, bin.len());
    container(&json, &bin)
}

/// The BIN chunk, and where each object's arrays went.
///
/// Every view is a whole number of 4-byte components and every one starts where
/// the last ended, so all offsets are 4-byte aligned by construction — which is
/// what the spec requires of an accessor into a `float` or a `uint32`.
fn binary(objects: &[ExportObject]) -> (Vec<u8>, Vec<Placed>) {
    let mut bin = Vec::new();
    let mut placed = Vec::with_capacity(objects.len());

    for object in objects {
        let positions = bin.len();
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for vertex in &object.mesh.vertices {
            for axis in 0..3 {
                let value = vertex.position[axis];
                put_f32(&mut bin, value);
                min[axis] = min[axis].min(value);
                max[axis] = max[axis].max(value);
            }
        }

        let normals = bin.len();
        for vertex in &object.mesh.vertices {
            for axis in 0..3 {
                put_f32(&mut bin, vertex.normal[axis]);
            }
        }

        let indices = bin.len();
        for index in &object.mesh.indices {
            put_u32(&mut bin, *index);
        }

        placed.push(Placed {
            positions,
            normals,
            indices,
            vertices: object.mesh.vertices.len(),
            corners: object.mesh.indices.len(),
            min,
            max,
        });
    }

    (bin, placed)
}

/// The JSON chunk.
fn document(
    snapshot: &Snapshot,
    objects: &[ExportObject],
    placed: &[Placed],
    bin_len: usize,
) -> String {
    let mut json = Json::new();
    json.begin_object();

    json.key("asset");
    json.begin_object();
    json.key("version");
    json.string("2.0");
    json.key("generator");
    json.string(
        "Aurora - Z-up model in a Y-up root node; positions are f32 metres local to each node",
    );
    json.end_object();

    json.key("scene");
    json.integer(0);
    json.key("scenes");
    json.begin_array();
    json.begin_object();
    json.key("nodes");
    json.begin_array();
    json.integer(0);
    json.end_array();
    json.end_object();
    json.end_array();

    nodes(&mut json, snapshot, objects);

    if objects.is_empty() {
        // A `buffers` entry must have a positive `byteLength` and an empty
        // `accessors` array is invalid, so an empty document simply has none of
        // them -- and no BIN chunk either. A scene with no nodes in it is legal.
        json.end_object();
        return json.finish();
    }

    let palette = palette(snapshot, objects);

    json.key("meshes");
    json.begin_array();
    for (index, object) in objects.iter().enumerate() {
        json.begin_object();
        json.key("name");
        json.string(&object.name);
        json.key("primitives");
        json.begin_array();
        json.begin_object();
        json.key("attributes");
        json.begin_object();
        json.key("POSITION");
        json.integer(index * 3);
        json.key("NORMAL");
        json.integer(index * 3 + 1);
        json.end_object();
        json.key("indices");
        json.integer(index * 3 + 2);
        if let Some(material) = palette.of_object[index] {
            json.key("material");
            json.integer(material);
        }
        // Mode 4 (TRIANGLES) is the default, and saying so costs a key on every
        // primitive in the file.
        json.end_object();
        json.end_array();
        json.end_object();
    }
    json.end_array();

    if !palette.is_empty() {
        materials(&mut json, &palette);
    }

    json.key("accessors");
    json.begin_array();
    for (index, place) in placed.iter().enumerate() {
        accessor(&mut json, place, index * 3);
    }
    json.end_array();

    json.key("bufferViews");
    json.begin_array();
    for place in placed {
        view(
            &mut json,
            place.positions,
            place.attribute_bytes(),
            TARGET_ARRAY,
        );
        view(
            &mut json,
            place.normals,
            place.attribute_bytes(),
            TARGET_ARRAY,
        );
        view(
            &mut json,
            place.indices,
            place.index_bytes(),
            TARGET_ELEMENT_ARRAY,
        );
    }
    json.end_array();

    json.key("buffers");
    json.begin_array();
    json.begin_object();
    json.key("byteLength");
    json.integer(bin_len);
    json.end_object();
    json.end_array();

    json.end_object();
    json.finish()
}

/// The node array: the Y-up root, then one node per object.
fn nodes(json: &mut Json, snapshot: &Snapshot, objects: &[ExportObject]) {
    json.key("nodes");
    json.begin_array();

    json.begin_object();
    json.key("name");
    json.string("Aurora model (Z-up)");
    json.key("rotation");
    json.numbers(Z_UP_TO_Y_UP);
    if !objects.is_empty() {
        json.key("children");
        json.begin_array();
        for index in 0..objects.len() {
            json.integer(index + 1);
        }
        json.end_array();
    }
    json.end_object();

    for (index, object) in objects.iter().enumerate() {
        json.begin_object();
        json.key("name");
        json.string(&object.name);
        json.key("mesh");
        json.integer(index);
        json.key("translation");
        json.numbers([object.origin.x, object.origin.y, object.origin.z]);
        json.key("extras");
        extras(json, snapshot, object);
        json.end_object();
    }

    json.end_array();
}

/// One node's `extras`: everything the model knows about the element that a mesh
/// cannot carry.
///
/// Keys are prefixed `aurora_` because `extras` is a shared namespace — every
/// exporter in a pipeline writes into the same object, and an unprefixed `class`
/// is the kind of key two tools collide on.
///
/// Magnitudes are **SI**: metres, square metres, cubic metres, whatever the
/// document's display unit is, because `model/unit.rs` stores metres always and a
/// display unit is a display unit. The typed carrier for these is IFC (`F6`);
/// this one is the readable carrier, and a viewer's property panel showing
/// `Width: 0.3` is the whole point of it.
fn extras(json: &mut Json, snapshot: &Snapshot, object: &ExportObject) {
    json.begin_object();

    json.key("aurora_element");
    json.string(&format!(
        "{}/{}",
        object.element.entity().index(),
        object.element.entity().generation()
    ));
    json.key("aurora_class");
    json.string(&format!("{:?}", object.class));
    json.key("aurora_ifc_type");
    json.string(object.class.ifc_type());

    let element = snapshot.document.element(object.element);
    if let Some(level) = element
        .and_then(crate::model::Element::level)
        .and_then(|level| snapshot.document.level(level))
    {
        json.key("aurora_level");
        json.string(level.name());
        json.key("aurora_level_elevation");
        json.number(level.elevation());
    }

    let sets = element
        .map(crate::model::Element::property_sets)
        .unwrap_or(&[]);
    if !sets.is_empty() {
        json.key("aurora_property_sets");
        json.begin_array();
        for set in sets {
            // An array of named sets rather than an object keyed by name: IFC
            // permits two property sets with one name on an element, the
            // document keeps both, and a JSON object cannot.
            json.begin_object();
            json.key("name");
            json.string(set.name());
            json.key("properties");
            json.begin_object();
            for (key, value) in set.iter() {
                json.key(key);
                match value {
                    PropertyValue::Number(v)
                    | PropertyValue::Length(v)
                    | PropertyValue::Area(v)
                    | PropertyValue::Volume(v) => json.number(*v),
                    PropertyValue::Count(v) => json.number(*v as f64),
                    PropertyValue::Boolean(v) => json.boolean(*v),
                    PropertyValue::Text(v) => json.string(v),
                }
            }
            json.end_object();
            json.end_object();
        }
        json.end_array();
    }

    json.end_object();
}

/// The `materials` array: one entry per distinct pinned colour, in the order
/// [`palette`] first met them.
///
/// `metallicFactor` is written and `roughnessFactor` is not, and the asymmetry is
/// the spec's: both default to `1`, and a fully metallic surface with nothing
/// around it to reflect renders near-black in every viewer — the colour a user
/// pinned would be invisible in the one format built to show it. Fully rough is
/// what a colour carrying no other material data should look like, so that
/// default stands.
///
/// `alphaMode` appears only on a colour that is not opaque, because the default
/// is `OPAQUE` and a viewer in that mode is required to *ignore* the alpha
/// channel: a half-transparent element would otherwise export as solid, with the
/// number that says so sitting right there in the file.
fn materials(json: &mut Json, palette: &Palette) {
    json.key("materials");
    json.begin_array();
    for color in &palette.colors {
        json.begin_object();
        json.key("name");
        json.string(&color_name(*color));
        json.key("pbrMetallicRoughness");
        json.begin_object();
        json.key("baseColorFactor");
        json.numbers(base_color_factor(*color));
        json.key("metallicFactor");
        json.number(0.0);
        json.end_object();
        if color[3] != OPAQUE {
            json.key("alphaMode");
            json.string("BLEND");
        }
        json.end_object();
    }
    json.end_array();
}

/// A material's name: the stored bytes as the hex a colour picker shows.
///
/// The **encoded** colour rather than the linear factor beside it, because the
/// name exists to be recognised — a user who typed `#2E9F4A` finds that string
/// in a viewer's material list, where `0.0319` is not a colour anybody knows by
/// sight. Alpha is always included so two colours differing only in coverage
/// cannot share a name.
fn color_name(color: [u8; 4]) -> String {
    format!(
        "#{:02X}{:02X}{:02X}{:02X}",
        color[0], color[1], color[2], color[3]
    )
}

/// The three accessors describing one object's arrays.
///
/// `first_view` is where this object's three buffer views start — every object
/// contributes three, in the same order, so the arithmetic is one multiplication
/// and getting it wrong points every object at the first one's geometry.
///
/// `min`/`max` are required on a `POSITION` accessor — a viewer uses them to
/// frame the scene without reading the buffer — and are written from the f32
/// data itself, so they agree with it exactly.
fn accessor(json: &mut Json, place: &Placed, first_view: usize) {
    let index = |json: &mut Json, view: usize| {
        json.key("bufferView");
        json.integer(first_view + view);
        json.key("byteOffset");
        json.integer(0);
    };

    json.begin_object();
    index(json, 0);
    json.key("componentType");
    json.integer(COMPONENT_F32);
    json.key("count");
    json.integer(place.vertices);
    json.key("type");
    json.string("VEC3");
    json.key("min");
    json.numbers(place.min.map(f64::from));
    json.key("max");
    json.numbers(place.max.map(f64::from));
    json.end_object();

    json.begin_object();
    index(json, 1);
    json.key("componentType");
    json.integer(COMPONENT_F32);
    json.key("count");
    json.integer(place.vertices);
    json.key("type");
    json.string("VEC3");
    json.end_object();

    json.begin_object();
    index(json, 2);
    json.key("componentType");
    json.integer(COMPONENT_U32);
    json.key("count");
    json.integer(place.corners);
    json.key("type");
    json.string("SCALAR");
    json.end_object();
}

/// One `bufferViews` entry.
fn view(json: &mut Json, offset: usize, length: usize, target: usize) {
    json.begin_object();
    json.key("buffer");
    json.integer(0);
    json.key("byteOffset");
    json.integer(offset);
    json.key("byteLength");
    json.integer(length);
    json.key("target");
    json.integer(target);
    json.end_object();
}

/// Frame the two chunks into a `.glb`.
///
/// Both chunks are padded to a 4-byte boundary, and the padding is
/// format-specified rather than free: spaces for JSON, so the text stays valid,
/// and zeros for the binary. The BIN chunk is omitted entirely when there is
/// nothing in it, which is legal and is what an empty document produces.
///
/// A `.glb` states its own total length in a `u32`, so a file past that is
/// refused rather than written with a wrapped header — the same rule the native
/// format applies to a list length, and for the same reason: the wrapped file
/// parses.
fn container(json: &str, bin: &[u8]) -> Result<Vec<u8>, ExportError> {
    let json_len = pad_to_four(json.len());
    let bin_len = pad_to_four(bin.len());
    let total = 12 + 8 + json_len + if bin.is_empty() { 0 } else { 8 + bin_len };
    let declared = u32::try_from(total).map_err(|_| ExportError::TooLarge { bytes: total })?;

    let mut out = Vec::with_capacity(total);
    put_u32(&mut out, MAGIC);
    put_u32(&mut out, CONTAINER_VERSION);
    put_u32(&mut out, declared);

    // Both chunk lengths are parts of a total that fits, so neither can not.
    put_u32(
        &mut out,
        u32::try_from(json_len).expect("part of a total that fits"),
    );
    put_u32(&mut out, CHUNK_JSON);
    put_raw(&mut out, json.as_bytes());
    for _ in json.len()..json_len {
        put_raw(&mut out, b" ");
    }

    if !bin.is_empty() {
        put_u32(
            &mut out,
            u32::try_from(bin_len).expect("part of a total that fits"),
        );
        put_u32(&mut out, CHUNK_BIN);
        put_raw(&mut out, bin);
        for _ in bin.len()..bin_len {
            put_raw(&mut out, &[0]);
        }
    }

    Ok(out)
}

/// `len` rounded up to the next multiple of four.
const fn pad_to_four(len: usize) -> usize {
    len.div_ceil(4) * 4
}

#[cfg(test)]
mod tests {
    use super::super::json::read::Value;
    use super::super::tests_support::{add_box, box_snapshot, named, only_element, snapshot_with};
    use super::*;
    use crate::model::{ElementClass, Level, PropertySet};
    use glam::DVec3;

    /// A `.glb` read back the way a viewer reads one: the container framed, the
    /// JSON parsed, and the geometry reached **through the accessors** rather
    /// than through the layout this writer happens to use.
    struct Glb {
        version: u32,
        total: usize,
        json: String,
        json_value: Value,
        bin: Vec<u8>,
    }

    /// One primitive's geometry, as a reader assembles it.
    struct Mesh {
        positions: Vec<DVec3>,
        normals: Vec<DVec3>,
        indices: Vec<usize>,
    }

    impl Glb {
        fn parse(bytes: &[u8]) -> Self {
            let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().expect("four"));
            assert_eq!(word(0), MAGIC, "not a glb");
            let total = word(8) as usize;

            let mut at = 12;
            let mut json = None;
            let mut bin = Vec::new();
            while at < bytes.len() {
                let length = word(at) as usize;
                let kind = word(at + 4);
                let body = &bytes[at + 8..at + 8 + length];
                match kind {
                    CHUNK_JSON => {
                        assert!(json.is_none(), "two JSON chunks");
                        json = Some(String::from_utf8(body.to_vec()).expect("UTF-8 JSON"));
                    }
                    CHUNK_BIN => bin = body.to_vec(),
                    other => panic!("unknown chunk type {other:#x}"),
                }
                at += 8 + length;
            }
            let json = json.expect("a glb has a JSON chunk");
            let json_value = Value::parse(&json);

            Self {
                version: word(4),
                total,
                json,
                json_value,
                bin,
            }
        }

        /// The bytes one accessor covers, resolved through its buffer view.
        fn accessor_bytes(&self, accessor: &Value) -> (&[u8], usize) {
            let view = &self.json_value.get("bufferViews").array()
                [accessor.get("bufferView").number() as usize];
            let offset = view.get("byteOffset").number() as usize
                + accessor.get("byteOffset").number() as usize;
            let length = view.get("byteLength").number() as usize;
            (
                &self.bin[offset..offset + length],
                accessor.get("count").number() as usize,
            )
        }

        fn vec3s(&self, accessor: &Value) -> Vec<DVec3> {
            assert_eq!(accessor.get("type").text(), "VEC3");
            assert_eq!(
                accessor.get("componentType").number() as usize,
                COMPONENT_F32
            );
            let (data, count) = self.accessor_bytes(accessor);
            assert_eq!(data.len(), count * 12);
            (0..count)
                .map(|i| {
                    let f = |axis: usize| {
                        let at = i * 12 + axis * 4;
                        f64::from(f32::from_le_bytes(
                            data[at..at + 4].try_into().expect("four"),
                        ))
                    };
                    DVec3::new(f(0), f(1), f(2))
                })
                .collect()
        }

        fn meshes(&self) -> Vec<Mesh> {
            let accessors = self.json_value.get("accessors").array();
            self.json_value
                .get("meshes")
                .array()
                .iter()
                .map(|mesh| {
                    let primitives = mesh.get("primitives").array();
                    assert_eq!(primitives.len(), 1, "one primitive per element");
                    let attributes = primitives[0].get("attributes");
                    let positions =
                        self.vec3s(&accessors[attributes.get("POSITION").number() as usize]);
                    let normals =
                        self.vec3s(&accessors[attributes.get("NORMAL").number() as usize]);

                    let accessor = &accessors[primitives[0].get("indices").number() as usize];
                    assert_eq!(accessor.get("type").text(), "SCALAR");
                    assert_eq!(
                        accessor.get("componentType").number() as usize,
                        COMPONENT_U32
                    );
                    let (data, count) = self.accessor_bytes(accessor);
                    assert_eq!(data.len(), count * 4);
                    let indices = (0..count)
                        .map(|i| {
                            u32::from_le_bytes(data[i * 4..i * 4 + 4].try_into().expect("four"))
                                as usize
                        })
                        .collect();

                    // The accessor's own bounds must describe its own data, or a
                    // viewer frames the scene somewhere else.
                    let declared_min = accessors[attributes.get("POSITION").number() as usize]
                        .get("min")
                        .numbers();
                    let lowest = positions.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
                    assert!(
                        (declared_min[0] - lowest).abs() < 1.0e-9,
                        "accessor min is wrong"
                    );

                    Mesh {
                        positions,
                        normals,
                        indices,
                    }
                })
                .collect()
        }
    }

    impl Mesh {
        /// The divergence theorem over the primitive a viewer would draw.
        fn volume(&self) -> f64 {
            assert_eq!(self.positions.len(), self.normals.len());
            let origin = self.positions[0];
            let mut total = 0.0;
            for triangle in self.indices.chunks_exact(3) {
                let a = self.positions[triangle[0]] - origin;
                let b = self.positions[triangle[1]] - origin;
                let c = self.positions[triangle[2]] - origin;
                total += a.dot(b.cross(c));
            }
            total / 6.0
        }
    }

    /// The container itself: magic, version, a self-consistent length, and two
    /// aligned chunks. A `.glb` that fails any of these is rejected before a
    /// viewer looks at the JSON, which is why it is asserted separately from
    /// everything the JSON says.
    #[test]
    fn the_container_is_a_well_formed_glb() {
        let bytes = export_glb(&box_snapshot()).expect("a box exports");
        let glb = Glb::parse(&bytes);

        assert_eq!(&bytes[0..4], b"glTF");
        assert_eq!(glb.version, 2);
        assert_eq!(glb.total, bytes.len());
        assert_eq!(glb.json.len() % 4, 0, "the JSON chunk must be 4-aligned");
        assert_eq!(glb.bin.len() % 4, 0, "the BIN chunk must be 4-aligned");
        assert!(
            glb.json.trim_end().ends_with('}'),
            "JSON padding is spaces, not zeros"
        );
    }

    /// §6.1's test, read back through the file's own accessors: the volume of
    /// the geometry a viewer would draw matches the kernel's. Going through the
    /// accessors rather than the raw buffer is the point — an off-by-one in a
    /// byte offset or a wrong component count produces a plausible mesh with the
    /// wrong volume, and nothing else in this file would catch it.
    #[test]
    fn the_exported_volume_is_the_kernels_volume() {
        let snapshot = box_snapshot();
        let solid = snapshot.topology.solids().ids().next().expect("one solid");
        let truth = snapshot
            .topology
            .solid_volume(solid)
            .expect("a live solid")
            .abs();

        let bytes = export_glb(&snapshot).expect("a box exports");
        let glb = Glb::parse(&bytes);
        let meshes = glb.meshes();
        assert_eq!(meshes.len(), 1);
        assert!(
            (meshes[0].volume() - truth).abs() < 1.0e-3,
            "exported {} against {truth}",
            meshes[0].volume()
        );
    }

    /// The node translation carries the object's f64 centre, so a distant
    /// building keeps full precision where OBJ keeps most of it and STL keeps a
    /// millimetre. Vertices stay local — asserted, because that is the half that
    /// makes the f32 buffer worth anything.
    #[test]
    fn a_distant_object_is_placed_by_its_node_and_meshed_locally() {
        let at = DVec3::new(8_000.0, -6_000.0, 0.0);
        let bytes = export_glb(&snapshot_with(at, 4.0, 3.0)).expect("a distant box exports");
        let glb = Glb::parse(&bytes);

        let node = &glb.json_value.get("nodes").array()[1];
        let translation = node.get("translation").numbers();
        assert!(
            (translation[0] - (at.x + 2.0)).abs() < 1.0e-9,
            "{translation:?}"
        );
        assert!(
            (translation[1] - (at.y + 2.0)).abs() < 1.0e-9,
            "{translation:?}"
        );

        let mesh = &glb.meshes()[0];
        for point in &mesh.positions {
            assert!(
                point.abs().max_element() <= 2.5,
                "a vertex was written in model space: {point}"
            );
        }
        // And the two halves compose back to where the model says it is.
        let lowest = mesh
            .positions
            .iter()
            .map(|p| p.x + translation[0])
            .fold(f64::INFINITY, f64::min);
        assert!((lowest - at.x).abs() < 1.0e-4, "{lowest}");
    }

    /// Z-up survives in the buffer and a Y-up viewer still stands the model up:
    /// the correction is one root rotation, and every object hangs off it.
    #[test]
    fn the_only_y_up_correction_is_the_root_node() {
        let bytes = export_glb(&box_snapshot()).expect("a box exports");
        let glb = Glb::parse(&bytes);
        let nodes = glb.json_value.get("nodes").array();

        let rotation = nodes[0].get("rotation").numbers();
        assert!((rotation[0] + std::f64::consts::FRAC_1_SQRT_2).abs() < 1.0e-15);
        assert_eq!(rotation[1], 0.0);
        assert_eq!(rotation[2], 0.0);
        assert!((rotation[3] - std::f64::consts::FRAC_1_SQRT_2).abs() < 1.0e-15);
        assert_eq!(nodes[0].get("children").numbers(), vec![1.0]);

        // The extruded box runs 0..3 m along model +Z. In the buffer that is
        // still Z, because the rotation is a node and not a rewrite.
        let mesh = &glb.meshes()[0];
        let tall = mesh
            .positions
            .iter()
            .map(|p| p.z)
            .fold(f64::NEG_INFINITY, f64::max)
            - mesh
                .positions
                .iter()
                .map(|p| p.z)
                .fold(f64::INFINITY, f64::min);
        assert!(
            (tall - 3.0).abs() < 1.0e-5,
            "height came out along Z as {tall}"
        );

        // Nothing below the root repeats the correction.
        for node in &nodes[1..] {
            assert!(matches!(node.get("rotation"), Value::Missing));
        }
    }

    /// The escape hatch §6.1 names: an element's class, its IFC type, its storey
    /// and its property sets, readable in a viewer that has never heard of IFC.
    #[test]
    fn extras_carry_the_bim_data_a_mesh_cannot() {
        let mut snapshot = named(Some("Party wall"));
        let id = only_element(&snapshot);
        let level = snapshot
            .document
            .add_level(Level::new("Ground Floor", 0.0).expect("finite"));
        assert!(snapshot.document.assign_level(id, Some(level)));

        let mut common = PropertySet::new("Pset_WallCommon");
        common.set("IsExternal", PropertyValue::boolean(true));
        common.set("Width", PropertyValue::length(0.3).expect("finite"));
        common.set("LayerCount", PropertyValue::count(3));
        common.set("Reference", PropertyValue::text("W-01"));
        let element = snapshot.document.element_mut(id).expect("live");
        element.add_property_set(common);
        // Two sets with one name: IFC permits it and the document keeps both, so
        // `extras` must be an array rather than an object keyed by name.
        element.add_property_set(PropertySet::new("Pset_WallCommon"));

        let bytes = export_glb(&snapshot).expect("a wall exports");
        let glb = Glb::parse(&bytes);
        let node = &glb.json_value.get("nodes").array()[1];
        assert_eq!(node.get("name").text(), "Party wall");

        let extras = node.get("extras");
        assert_eq!(extras.get("aurora_class").text(), "Wall");
        assert_eq!(extras.get("aurora_ifc_type").text(), "IfcWall");
        assert_eq!(extras.get("aurora_level").text(), "Ground Floor");

        let sets = extras.get("aurora_property_sets").array();
        assert_eq!(sets.len(), 2, "both sets of one name survive");
        let properties = sets[0].get("properties");
        assert!(properties.get("IsExternal").boolean());
        assert_eq!(properties.get("Width").number(), 0.3);
        assert_eq!(properties.get("LayerCount").number(), 3.0);
        assert_eq!(properties.get("Reference").text(), "W-01");
    }

    /// Two elements are two nodes and two meshes, each with its own accessors:
    /// the failure this catches is every object pointing at the first one's
    /// buffer view, which renders as one object drawn twice.
    #[test]
    fn each_element_gets_its_own_node_mesh_and_accessors() {
        let mut snapshot = box_snapshot();
        let second = add_box(&mut snapshot, DVec3::new(20.0, 0.0, 0.0), 2.0, 2.0);
        let id = snapshot.document.add_element(ElementClass::Column);
        snapshot
            .document
            .element_mut(id)
            .expect("just added")
            .set_solid(Some(second))
            .expect("authored");

        let bytes = export_glb(&snapshot).expect("two boxes export");
        let glb = Glb::parse(&bytes);
        assert_eq!(glb.json_value.get("nodes").array().len(), 3);
        assert_eq!(glb.json_value.get("meshes").array().len(), 2);
        assert_eq!(glb.json_value.get("accessors").array().len(), 6);
        assert_eq!(glb.json_value.get("bufferViews").array().len(), 6);

        let meshes = glb.meshes();
        assert!((meshes[0].volume() - 48.0).abs() < 1.0e-3);
        assert!((meshes[1].volume() - 8.0).abs() < 1.0e-3);
    }

    /// An empty document is a valid glTF with nothing in it — no buffer, because
    /// a zero-length one is invalid, and no BIN chunk to describe.
    #[test]
    fn an_empty_document_is_a_valid_empty_gltf() {
        let bytes = export_glb(&Snapshot::default()).expect("nothing exports fine");
        let glb = Glb::parse(&bytes);
        assert!(glb.bin.is_empty());
        assert_eq!(glb.total, bytes.len());
        assert!(matches!(glb.json_value.get("buffers"), Value::Missing));
        assert!(matches!(glb.json_value.get("accessors"), Value::Missing));
        assert_eq!(glb.json_value.get("nodes").array().len(), 1);
    }

    /// Every buffer view lies inside the buffer it names, and every accessor
    /// inside its view. This is the check a viewer performs before it draws, and
    /// the one an off-by-one in the placement arithmetic fails.
    #[test]
    fn every_accessor_lies_inside_the_buffer_it_names() {
        let mut snapshot = box_snapshot();
        let second = add_box(&mut snapshot, DVec3::new(20.0, 0.0, 0.0), 2.0, 2.0);
        let id = snapshot.document.add_element(ElementClass::Slab);
        snapshot
            .document
            .element_mut(id)
            .expect("just added")
            .set_solid(Some(second))
            .expect("authored");

        let bytes = export_glb(&snapshot).expect("two boxes export");
        let glb = Glb::parse(&bytes);
        let declared = glb.json_value.get("buffers").array()[0]
            .get("byteLength")
            .number() as usize;
        assert!(declared <= glb.bin.len());

        for view in glb.json_value.get("bufferViews").array() {
            let offset = view.get("byteOffset").number() as usize;
            let length = view.get("byteLength").number() as usize;
            assert_eq!(view.get("buffer").number() as usize, 0);
            assert_eq!(offset % 4, 0, "a float accessor needs a 4-aligned view");
            assert!(
                offset + length <= declared,
                "{offset} + {length} > {declared}"
            );
        }
    }

    // -- colour: `Element::color_override` as a glTF material (`F4a`) --

    /// The colour `element.rs` uses in its own tests, and its three channels as
    /// the standard says they decode.
    const GREEN: [u8; 4] = [0x2e, 0x9f, 0x4a, 0xff];
    const GREEN_LINEAR: [f64; 3] = [
        0.027_320_891_639_074_894,
        0.346_704_056_355_029_6,
        0.068_478_169_844_400_17,
    ];

    /// A 2 m box at `at`, held by a wall pinned to `color` — or deliberately not
    /// pinned, which is a different thing from pinned to the default (D51).
    fn add_coloured_box(snapshot: &mut Snapshot, at: DVec3, color: Option<[u8; 4]>) {
        let solid = add_box(snapshot, at, 2.0, 2.0);
        let id = snapshot.document.add_element(ElementClass::Wall);
        let element = snapshot.document.element_mut(id).expect("just added");
        element.set_solid(Some(solid)).expect("authored");
        element.set_color_override(color);
    }

    /// Which material one mesh's primitive references, if any.
    fn material_of(glb: &Glb, mesh: usize) -> Option<usize> {
        let meshes = glb.json_value.get("meshes").array();
        let primitives = meshes[mesh].get("primitives").array();
        match primitives[0].get("material") {
            Value::Missing => None,
            value => Some(value.number() as usize),
        }
    }

    /// The transfer function itself, at the three points that tell it from the
    /// `x^2.2` approximation everybody reaches for: black, the 0.04045 knee, and
    /// white.
    ///
    /// The endpoints are where the two agree, so they pin the *range* — a factor
    /// of 255 left in, or a decode applied twice, shows up here and nowhere else.
    /// The knee is where they disagree by nearly four times, and it is the dark
    /// end of the scale, which is exactly where eight-bit colour is spent and
    /// where a user comparing an export against their colour picker looks.
    #[test]
    fn the_transfer_function_is_srgb_and_not_a_gamma_approximation() {
        assert_eq!(srgb_to_linear(0.0), 0.0, "black must decode to black");
        assert_eq!(srgb_to_linear(1.0), 1.0, "white must decode to white");

        // At the knee the linear segment is the branch taken, and the curved one
        // meets it there — a discontinuity would band a gradient visibly.
        let knee = 0.040_45;
        assert_eq!(srgb_to_linear(knee), knee / 12.92);
        let curved = ((knee + 0.055) / 1.055).powf(2.4);
        assert!(
            (srgb_to_linear(knee) - curved).abs() < 1.0e-8,
            "the two segments must meet: {} vs {curved}",
            srgb_to_linear(knee)
        );

        // And this is the one an `x^2.2` shortcut fails: 3.6x too dark.
        assert!(
            srgb_to_linear(knee) / knee.powf(2.2) > 3.0,
            "a gamma approximation would have passed this test"
        );

        // Alpha is coverage, not light: it is scaled and never decoded.
        assert_eq!(base_color_factor([0, 0, 0, 128])[3], 128.0 / 255.0);
        assert_eq!(base_color_factor([0, 0, 0, 255])[3], 1.0);
    }

    /// A pinned colour reaches the file as a linear `baseColorFactor` on a
    /// material the object's primitive names — the whole point of the row, read
    /// back the way a viewer reads it.
    ///
    /// `metallicFactor` is asserted beside it because glTF's default is `1`, and
    /// a fully metallic surface with no environment renders near-black: the
    /// colour would be in the file and invisible on screen, which is the same
    /// symptom as not writing it at all.
    #[test]
    fn a_pinned_colour_becomes_a_linear_base_colour_on_the_objects_material() {
        let mut snapshot = box_snapshot();
        let id = only_element(&snapshot);
        snapshot
            .document
            .element_mut(id)
            .expect("live")
            .set_color_override(Some(GREEN));

        let bytes = export_glb(&snapshot).expect("a coloured box exports");
        let glb = Glb::parse(&bytes);

        let materials = glb.json_value.get("materials").array();
        assert_eq!(materials.len(), 1);
        assert_eq!(material_of(&glb, 0), Some(0));

        let pbr = materials[0].get("pbrMetallicRoughness");
        let factor = pbr.get("baseColorFactor").numbers();
        for (axis, expected) in GREEN_LINEAR.iter().enumerate() {
            assert!(
                (factor[axis] - expected).abs() < 1.0e-12,
                "channel {axis} came out {} against {expected}",
                factor[axis]
            );
        }
        assert_eq!(factor[3], 1.0, "an opaque colour stays opaque");
        assert_eq!(pbr.get("metallicFactor").number(), 0.0);
        assert_eq!(materials[0].get("name").text(), "#2E9F4AFF");

        // The colour is a material and not a vertex attribute: `COLOR_0` would
        // multiply it by the tessellator's white and cost a third of the buffer.
        let attributes = glb.json_value.get("meshes").array()[0]
            .get("primitives")
            .array()[0]
            .get("attributes");
        assert!(matches!(attributes.get("COLOR_0"), Value::Missing));
    }

    /// One material per distinct colour, not per object: two walls painted alike
    /// share an entry, an unpainted one references none, and the export stays
    /// byte-identical because the table is built in the walk's arena order rather
    /// than out of a hash map.
    #[test]
    fn objects_of_one_colour_share_a_material_and_an_unpainted_one_has_none() {
        let red = [200, 30, 30, 255];
        let mut snapshot = Snapshot::default();
        add_coloured_box(&mut snapshot, DVec3::ZERO, Some(GREEN));
        add_coloured_box(&mut snapshot, DVec3::new(10.0, 0.0, 0.0), None);
        add_coloured_box(&mut snapshot, DVec3::new(20.0, 0.0, 0.0), Some(GREEN));
        add_coloured_box(&mut snapshot, DVec3::new(30.0, 0.0, 0.0), Some(red));

        let bytes = export_glb(&snapshot).expect("four boxes export");
        let glb = Glb::parse(&bytes);

        let materials = glb.json_value.get("materials").array();
        assert_eq!(materials.len(), 2, "two distinct colours, two materials");
        assert_eq!(material_of(&glb, 0), Some(0));
        assert_eq!(material_of(&glb, 1), None, "unpainted keeps the default");
        assert_eq!(
            material_of(&glb, 2),
            Some(0),
            "the same colour is one entry"
        );
        assert_eq!(material_of(&glb, 3), Some(1));
        assert_eq!(materials[1].get("name").text(), "#C81E1EFF");

        assert_eq!(
            bytes,
            export_glb(&snapshot).expect("four boxes export"),
            "a coloured document must still export identical bytes"
        );
    }

    /// Alpha below opaque switches the material to `BLEND`, and an opaque one
    /// says nothing: glTF's default alpha mode is `OPAQUE`, and a viewer in that
    /// mode is required to *ignore* the alpha channel — so a half-transparent
    /// element would export with its transparency written down and drawn solid.
    #[test]
    fn a_colour_that_is_not_opaque_asks_the_viewer_to_blend() {
        let mut snapshot = Snapshot::default();
        add_coloured_box(&mut snapshot, DVec3::ZERO, Some([0x2e, 0x9f, 0x4a, 128]));
        add_coloured_box(&mut snapshot, DVec3::new(10.0, 0.0, 0.0), Some(GREEN));

        let glb = Glb::parse(&export_glb(&snapshot).expect("two boxes export"));
        let materials = glb.json_value.get("materials").array();

        assert_eq!(materials[0].get("alphaMode").text(), "BLEND");
        let factor = materials[0]
            .get("pbrMetallicRoughness")
            .get("baseColorFactor")
            .numbers();
        assert_eq!(factor[3], 128.0 / 255.0);
        // The colour channels of a translucent element decode exactly as an
        // opaque one's do: coverage is not premultiplied into them (D51).
        assert!((factor[0] - GREEN_LINEAR[0]).abs() < 1.0e-12);

        assert!(
            matches!(materials[1].get("alphaMode"), Value::Missing),
            "an opaque colour must not pay for a blended pass"
        );
        assert_eq!(materials[0].get("name").text(), "#2E9F4A80");
    }

    /// A document nobody has coloured has no `materials` array at all — glTF
    /// requires a defined array to hold at least one entry, so `"materials": []`
    /// is a file a strict validator rejects for a feature the document does not
    /// use.
    #[test]
    fn an_uncoloured_document_writes_no_materials_array() {
        let glb = Glb::parse(&export_glb(&box_snapshot()).expect("a box exports"));
        assert!(matches!(glb.json_value.get("materials"), Value::Missing));
        assert_eq!(material_of(&glb, 0), None);

        let empty = Glb::parse(&export_glb(&Snapshot::default()).expect("nothing exports"));
        assert!(matches!(empty.json_value.get("materials"), Value::Missing));
    }
}
