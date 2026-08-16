//! ASCII DXF, R2000 generation: the drafting tier's one writer. Task `F5`,
//! PERSISTENCE.md §6.2.
//!
//! Text out, no dependency, like every other export on the roster (P2). What it
//! writes is a **plan**: `plan.rs` gathers the linework and decides what a
//! footprint is; everything here is DXF's own vocabulary — group codes, the
//! symbol tables, handles, and the four entity names §6.2 lists.
//!
//! ## Why R2000 and not the R12 everyone hand-writes
//!
//! R12 (`AC1009`) is half the boilerplate and it cannot carry `LWPOLYLINE`,
//! which arrived with R14: a boundary would go out as a `POLYLINE` with a
//! `VERTEX` record each and a `SEQEND`, three times the bytes for a worse
//! object. §6.2 names `LWPOLYLINE` first, so the file has to be at least R14,
//! and R2000 (`AC1015`) is the generation every reader in the 2D ecosystem has
//! spoken for two decades. The cost is paid once, here: handles on every record,
//! `AcDb…` subclass markers, and the symbol tables and block records a reader
//! expects to exist even when they are empty.
//!
//! ## What is in the file, and what is deliberately not
//!
//! - **`$INSUNITS` is 6 — metres**, and `$MEASUREMENT` is metric. The model's
//!   unit is metres by invariant 5 and there is no conversion anywhere in this
//!   writer; a DXF that fails to say so is a DXF that arrives at 1:1000.
//! - **Layers carry the classification**, one per level or per element class,
//!   and they are an export artefact: D20's "the model has no `Layer` entity"
//!   holds, and nothing here writes one back.
//! - **No `$EXTMIN`/`$EXTMAX`.** They are a cached hint that every reader
//!   recomputes, and a bulged arc bows outside the corners it is drawn through,
//!   so stating them exactly would take a second bounding-box routine to be
//!   right about a number nobody reads. Omitting beats approximating.
//! - **One annotation channel: section labels** (`TOOL-302`). A stored
//!   section's cut loops carry an `MTEXT` naming the section they came from —
//!   data `plan.rs`'s cut-source call site already held, emitted as-is, in the
//!   section frame's own coordinates beside the linework. That is the one
//!   channel: the model holds no other annotation, and inventing room names
//!   or wall tags at export would be the export authoring the drawing.
//!   **No dimensions, no hatch** — a plan drawing wants both and the model
//!   holds neither.
//! - **No blocks.** Repeated elements are not instanced in the model yet — every
//!   solid is its own geometry — so a `BLOCK` per element type would carry one
//!   `INSERT` each and save nothing. The two block records that *are* here
//!   (`*Model_Space`, `*Paper_Space`) exist because R2000 entities are owned by
//!   one of them.
//!
//! ## Numbers
//!
//! Reals are printed with Rust's `Display`, which is the shortest decimal that
//! round-trips and never uses exponent notation — the same choice `obj.rs`
//! argues for, and for the same reason: DXF readers are forty years of
//! hand-written scanners. A value that lands on a whole number gets a `.0` back,
//! because a group-code 10 reading `4` is a real to `strtod` and an integer to
//! the stricter parsers. Nothing non-finite can reach the file: `plan.rs`
//! refuses a coordinate that does not survive its own frame.
//!
//! ```
//! use aurora::command::history::Snapshot;
//! use aurora::kernel::ops::extrude::{extrude, Profile};
//! use aurora::kernel::topo::id::FeatureId;
//! use aurora::model::ElementClass;
//! use aurora::persist::{export_dxf, DxfOptions, LayerPolicy};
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
//! let slab = snapshot.document.add_element(ElementClass::Slab);
//! snapshot
//!     .document
//!     .element_mut(slab)
//!     .expect("just added")
//!     .set_solid(Some(solid))
//!     .expect("authored");
//!
//! let options = DxfOptions::default().with_layers(LayerPolicy::PerClass);
//! let text = export_dxf(&snapshot, &[], &options).expect("a box has a plan");
//! assert!(text.starts_with("999\n"), "the provenance comment leads");
//! assert!(text.ends_with("0\nEOF\n"), "and the file ends where DXF says");
//! // One closed boundary, on the layer its class named.
//! assert_eq!(text.matches("\nLWPOLYLINE\n").count(), 1);
//! assert!(text.contains("\n8\nSlab\n"));
//! ```

use std::collections::BTreeSet;
use std::fmt;
use std::fmt::Write as _;

use super::plan::{plan, PlanGeometry, PlanShape};
use super::ExportError;
use crate::command::history::Snapshot;
use crate::model::{Document, Element, ElementClass};

/// Which fact about an element decides the export layer it lands on.
///
/// A layer is an **export artefact** (§6.2): the model has no `Layer` entity
/// and D20 says it never will, so this is a choice made at export and stored
/// nowhere. Both answers are useful to different readers — a consultant wants
/// storeys apart, a quantity surveyor wants classes apart — which is why it is
/// a choice and not a convention.
///
/// One enum serves both writers that group by it (TOOL-227): the DXF plan and
/// the IFC4 export's `IfcPresentationLayerAssignment`. The *name* each element
/// resolves to under the policy is [`layer_base`], here, so the two exports
/// can never diverge on one document.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum LayerPolicy {
    /// One layer per [`Level`](crate::model::Level), by name. Elements with no
    /// level share one layer of their own.
    ///
    /// The default, because the plan is flat: without it every storey's linework
    /// lands on top of every other's with nothing to separate them.
    #[default]
    PerLevel,
    /// One layer per [`ElementClass`](crate::model::ElementClass).
    PerClass,
}

/// The layer level-less elements land on under [`LayerPolicy::PerLevel`].
///
/// Named rather than dropped on DXF's own layer `0`: layer `0` has meaning to a
/// CAD user (it is the one blocks inherit from), and quietly filing a storey-less
/// wall there would put export output somewhere a consultant reads as "the
/// default", not as "Aurora had nothing to say about this".
pub(super) const UNASSIGNED_LAYER: &str = "Unassigned";

/// The layer name `element` resolves to under `policy`, before the caller's
/// de-duplication.
///
/// **The one place the naming rule lives** (TOOL-227): the DXF plan's shape
/// walk (`plan.rs`) and the IFC export's `IfcPresentationLayerAssignment` both
/// mint from this, so one document under one policy names the same element the
/// same way in both files — a consultant filtering the IFC by layer and the
/// DXF by layer is reading one grouping, not two that merely agree today.
/// De-duplication is *not* here: two levels may share a name, and how a
/// collision is suffixed is each walk's business (they must also agree, which
/// `plan.rs`'s `Layers` and `ifc.rs`'s minted map both guarantee by arena
/// order).
pub(super) fn layer_base(document: &Document, element: &Element, policy: LayerPolicy) -> String {
    match policy {
        LayerPolicy::PerClass => format!("{:?}", element.class()),
        LayerPolicy::PerLevel => match element.level() {
            None => UNASSIGNED_LAYER.to_string(),
            Some(level) => document
                .level(level)
                .map_or("", crate::model::Level::name)
                .to_string(),
        },
    }
}

/// What a level with no usable name is called, before de-duplication.
///
/// The fallback every layer mint shares — `plan.rs` for its shapes, `ifc.rs`
/// for its assignments — so an unnamed level is `Level` in both exports, and a
/// section's own fallback (`Section`) stays the plan's business.
pub(super) const UNNAMED_LEVEL: &str = "Level";

/// `raw` as a layer/symbol name, or `fallback` when nothing usable is left.
///
/// DXF's own constraint, stated here because it binds every layer name either
/// export mints (TOOL-227): R2000 symbol names may not carry control
/// characters or any of `< > / \ " : ; ? * | = '`, and are capped at 255
/// characters. Offending characters become `_` rather than being dropped, so
/// two names that differ only in punctuation stay two names. IFC layer names
/// pass through the same cleaner so the two exports spell one level's layer
/// identically — an IFC name has no reserved-character rule of its own, so
/// DXF's is the stricter and the shared one.
pub(super) fn symbol_name(raw: &str, fallback: &str) -> String {
    const RESERVED: [char; 12] = ['<', '>', '/', '\\', '"', ':', ';', '?', '*', '|', '=', '\''];
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_control() || RESERVED.contains(&c) {
                '_'
            } else {
                c
            }
        })
        .take(255)
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        fallback.to_string()
    } else {
        cleaned.to_string()
    }
}

/// One element's layer key under `policy`: the level's arena slot (stable
/// across a save, invariant 7), the shared level-less bucket, or the class.
/// `plan.rs`'s `LayerKey` and the IFC mint key on exactly this, so a layer in
/// one export covers the same elements as its twin in the other (TOOL-227).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum LayerKey {
    /// One level, by arena slot.
    Level(u32),
    /// Every element with no level.
    Unassigned,
    /// One element class.
    Class(ElementClass),
}

/// The key `element` falls under: [`layer_base`]'s de-duplication half, shared
/// for the same reason the base name is.
pub(super) fn layer_key(element: &Element, policy: LayerPolicy) -> LayerKey {
    match policy {
        LayerPolicy::PerClass => LayerKey::Class(element.class()),
        LayerPolicy::PerLevel => match element.level() {
            None => LayerKey::Unassigned,
            Some(level) => LayerKey::Level(level.entity().index()),
        },
    }
}

/// Which coordinates the file is written in — §6's "site coordinates vs local
/// coordinates" offset choice, for a format that cannot carry a georeference of
/// its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PlanCoordinates {
    /// Model space: metres from the document's own origin.
    ///
    /// The default, and the one to hand over unless a surveyor asked otherwise —
    /// model coordinates are small, so the file keeps the full precision D8's
    /// whole design exists to protect.
    #[default]
    Local,
    /// Projected site coordinates, through the document's
    /// [`MapConversion`](crate::model::MapConversion).
    ///
    /// Refused with [`ExportError::NotGeoreferenced`] when the document has no
    /// georeference. Note what it costs: at a 1e6 m easting f64 resolves about
    /// 1e-10 m, four orders above the kernel's linear tolerance, which is
    /// exactly why the model does not store coordinates this way.
    Site,
}

/// How to write the DXF.
///
/// Private fields with a builder rather than public ones, so that the option
/// this does not have yet — a plan elevation other than zero, a per-level file
/// split, a scale — is an additive change (**D12**) instead of one that breaks
/// every struct literal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DxfOptions {
    layers: LayerPolicy,
    coordinates: PlanCoordinates,
}

impl DxfOptions {
    /// Draw layers by this policy.
    #[must_use]
    pub const fn with_layers(mut self, layers: LayerPolicy) -> Self {
        self.layers = layers;
        self
    }

    /// Write coordinates in this frame.
    #[must_use]
    pub const fn with_coordinates(mut self, coordinates: PlanCoordinates) -> Self {
        self.coordinates = coordinates;
        self
    }

    /// The layer policy.
    pub const fn layers(&self) -> LayerPolicy {
        self.layers
    }

    /// The coordinate frame.
    pub const fn coordinates(&self) -> PlanCoordinates {
        self.coordinates
    }
}

/// Write `snapshot`'s plan as an ASCII DXF document.
///
/// The plan is the projection onto XY of every downward-facing face of every
/// visible element, plus every drawn curve — see `plan.rs` for what that means
/// and why it needs no boolean. `sections` is the third source `TOOL-152`
/// landed: each stored section's cut loops arrive on a per-section layer, in
/// the section's own frame coordinates — see `plan.rs`'s [`section`] for why
/// they are not projected and not georeferenced.
///
/// Refuses — naming the element or the curve — rather than dropping geometry it
/// could not draw, the same rule the mesh tier follows.
pub fn export_dxf(
    snapshot: &Snapshot,
    sections: &[(&str, crate::cplane::CPlane)],
    options: &DxfOptions,
) -> Result<String, ExportError> {
    let shapes = plan(snapshot, sections, options)?;

    // Layer records and entities are written first because both draw handles,
    // and the header has to state the next free one.
    let mut handles = Handles::new();
    let mut layers: BTreeSet<&str> = shapes.iter().map(|shape| shape.layer.as_str()).collect();
    // Layer 0 always exists in a DXF; a reader that meets an entity on a layer
    // the table does not hold is entitled to refuse the file, and some do.
    layers.insert(DEFAULT_LAYER);
    let table = layer_table(&layers, &mut handles);
    let entities = entities(&shapes, &mut handles);

    let mut out = String::new();
    provenance(&mut out, options, shapes.len(), layers.len(), sections);
    header(&mut out, handles.seed());
    out.push_str(TABLES_BEFORE_LAYERS);
    out.push_str(&table);
    out.push_str(TABLES_AFTER_LAYERS);
    out.push_str(BLOCKS);
    out.push_str("0\nSECTION\n2\nENTITIES\n");
    out.push_str(&entities);
    out.push_str("0\nENDSEC\n");
    out.push_str(OBJECTS_AND_EOF);
    Ok(out)
}

/// The layer every DXF has, and the one an entity of ours never lands on.
const DEFAULT_LAYER: &str = "0";

/// The first handle this writer allocates.
///
/// Everything below it is spoken for by the fixed records in the constants
/// further down — the symbol tables, the two block records, the dictionaries —
/// which are written with literal handles because they are the same records in
/// every file we produce.
const FIRST_FREE_HANDLE: u64 = 0x100;

/// The handle allocator.
///
/// Every record in an R2000 file carries a handle (group 5) that is unique
/// within the file, and the header's `$HANDSEED` states the next free one. A
/// duplicate handle is the classic hand-written-DXF defect: the file opens and
/// one of the two objects is silently discarded.
struct Handles(u64);

impl Handles {
    const fn new() -> Self {
        Self(FIRST_FREE_HANDLE)
    }

    /// The next handle, in the uppercase hex DXF writes them in.
    fn next(&mut self) -> String {
        let handle = self.0;
        self.0 += 1;
        format!("{handle:X}")
    }

    /// What `$HANDSEED` must say: the first handle nobody has used.
    fn seed(&self) -> String {
        format!("{:X}", self.0)
    }
}

/// The `999` comment block: what wrote the file, and in what frame.
///
/// DXF's one comment group, and the only place this writer can say the things
/// the format has no field for. It leads the file because that is where readers
/// tolerate comments; nothing further down carries one.
///
/// A stored section's loops are written in the section's *own* frame, so the
/// comment is where the file says where the cut was made: origin and axes, in
/// model coordinates. Without it a vertical section's linework would be a
/// drawing with no datum.
fn provenance(
    out: &mut String,
    options: &DxfOptions,
    shapes: usize,
    layers: usize,
    sections: &[(&str, crate::cplane::CPlane)],
) {
    let coordinates = match options.coordinates() {
        PlanCoordinates::Local => "local model coordinates, metres from the document origin",
        PlanCoordinates::Site => "projected site coordinates through the document georeference",
    };
    let policy = match options.layers() {
        LayerPolicy::PerLevel => "one layer per level",
        LayerPolicy::PerClass => "one layer per element class",
    };
    for line in [
        "DXF plan written by Aurora".to_string(),
        "Plan projection onto XY: every coordinate is flat at z = 0".to_string(),
        format!("Coordinates: {coordinates}"),
        format!("Layers: {policy} - an export artefact, not a model entity"),
        format!("{shapes} shape(s) on {layers} layer(s)"),
    ] {
        let _ = writeln!(out, "999\n{line}");
    }
    for (name, frame) in sections {
        let origin = frame.origin();
        let x = frame.x_axis();
        let y = frame.y_axis();
        let _ = writeln!(
            out,
            "999\nSection `{name}`: cut loops on its layer are in the section frame - \
             origin ({}, {}, {}), x ({}, {}, {}), y ({}, {}, {}), model metres",
            Real(origin.x),
            Real(origin.y),
            Real(origin.z),
            Real(x.x),
            Real(x.y),
            Real(x.z),
            Real(y.x),
            Real(y.y),
            Real(y.z),
        );
    }
}

/// The `HEADER` section: the four variables a reader acts on.
fn header(out: &mut String, seed: String) {
    out.push_str("0\nSECTION\n2\nHEADER\n");
    let _ = writeln!(out, "9\n$ACADVER\n1\nAC1015");
    let _ = writeln!(out, "9\n$HANDSEED\n5\n{seed}");
    // 6 is metres; 1 is metric. Both, because readers disagree about which one
    // they honour and a plan that arrives in inches is worse than useless.
    let _ = writeln!(out, "9\n$INSUNITS\n70\n6");
    let _ = writeln!(out, "9\n$MEASUREMENT\n70\n1");
    out.push_str("0\nENDSEC\n");
}

/// The `LAYER` table's records, in name order.
fn layer_table(layers: &BTreeSet<&str>, handles: &mut Handles) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "70\n{}", layers.len());
    for name in layers {
        let _ = writeln!(
            out,
            "0\nLAYER\n5\n{}\n100\nAcDbSymbolTableRecord\n100\nAcDbLayerTableRecord\n2\n{name}\n\
             70\n0\n62\n7\n6\nContinuous",
            handles.next()
        );
    }
    out
}

/// Every shape as its entity.
fn entities(shapes: &[PlanShape], handles: &mut Handles) -> String {
    let mut out = String::new();
    for shape in shapes {
        match &shape.geometry {
            PlanGeometry::Segment { from, to } => {
                entity_head(&mut out, "LINE", &shape.layer, handles);
                out.push_str("100\nAcDbLine\n");
                point(&mut out, 10, from.x, from.y);
                point(&mut out, 11, to.x, to.y);
            }
            PlanGeometry::Circle { centre, radius } => {
                entity_head(&mut out, "CIRCLE", &shape.layer, handles);
                out.push_str("100\nAcDbCircle\n");
                point(&mut out, 10, centre.x, centre.y);
                let _ = writeln!(out, "40\n{}", Real(*radius));
            }
            PlanGeometry::Chain { vertices, closed } => {
                entity_head(&mut out, "LWPOLYLINE", &shape.layer, handles);
                out.push_str("100\nAcDbPolyline\n");
                let _ = writeln!(out, "90\n{}", vertices.len());
                let _ = writeln!(out, "70\n{}", u8::from(*closed));
                for vertex in vertices {
                    let _ = writeln!(out, "10\n{}", Real(vertex.point.x));
                    let _ = writeln!(out, "20\n{}", Real(vertex.point.y));
                    // 42 is optional and means "straight" when absent, so a
                    // polygon writes none at all.
                    if vertex.bulge != 0.0 {
                        let _ = writeln!(out, "42\n{}", Real(vertex.bulge));
                    }
                }
            }
            PlanGeometry::Text {
                at,
                height,
                content,
            } => {
                // MTEXT rather than TEXT: R2000's own annotation entity, and
                // the one a paragraph of more than a few words needs when a
                // later channel arrives. The group set written here is the
                // minimum a reader honours — insertion point, height, the
                // string itself — with attachment point 1 (top-left) so the
                // box hangs below and right of `at`, the corner `plan.rs`
                // places clear of the linework.
                entity_head(&mut out, "MTEXT", &shape.layer, handles);
                out.push_str("100\nAcDbMText\n");
                point(&mut out, 10, at.x, at.y);
                let _ = writeln!(out, "40\n{}", Real(*height));
                let _ = writeln!(out, "71\n1");
                let _ = writeln!(out, "1\n{content}");
            }
        }
    }
    out
}

/// The groups every entity starts with: its name, handle, owner and layer.
///
/// The owner is `*Model_Space`'s block record. R2000 entities are owned by a
/// block record rather than floating in the entities section, and a reader that
/// rebuilds the ownership graph needs the back-pointer to land somewhere real.
fn entity_head(out: &mut String, name: &str, layer: &str, handles: &mut Handles) {
    let _ = writeln!(
        out,
        "0\n{name}\n5\n{}\n330\n{MODEL_SPACE}\n100\nAcDbEntity\n8\n{layer}",
        handles.next()
    );
}

/// A 3D point at plan elevation: `code`, `code + 10`, `code + 20`.
///
/// The `z` group is written and is always zero — see the module header on why
/// the plan is flat. Written rather than omitted because a reader that defaults
/// a missing group is a reader we are trusting to default it the way we meant.
fn point(out: &mut String, code: u16, x: f64, y: f64) {
    let _ = writeln!(out, "{code}\n{}", Real(x));
    let _ = writeln!(out, "{}\n{}", code + 10, Real(y));
    let _ = writeln!(out, "{}\n0.0", code + 20);
}

/// A real as DXF wants it: full precision, never an exponent, always a decimal
/// point.
struct Real(f64);

impl fmt::Display for Real {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        debug_assert!(
            self.0.is_finite(),
            "plan.rs refuses a non-finite coordinate before it reaches the file"
        );
        let text = format!("{}", self.0);
        f.write_str(&text)?;
        if text.contains('.') {
            Ok(())
        } else {
            f.write_str(".0")
        }
    }
}

/// The handle of the `*Model_Space` block record: every entity's owner.
const MODEL_SPACE: &str = "1F";

/// `TABLES`, from the section header down to the `LAYER` table's count.
const TABLES_BEFORE_LAYERS: &str = "\
0
SECTION
2
TABLES
0
TABLE
2
VPORT
5
8
100
AcDbSymbolTable
70
0
0
ENDTAB
0
TABLE
2
LTYPE
5
5
100
AcDbSymbolTable
70
3
0
LTYPE
5
14
100
AcDbSymbolTableRecord
100
AcDbLinetypeTableRecord
2
ByBlock
70
0
3

72
65
73
0
40
0.0
0
LTYPE
5
15
100
AcDbSymbolTableRecord
100
AcDbLinetypeTableRecord
2
ByLayer
70
0
3

72
65
73
0
40
0.0
0
LTYPE
5
16
100
AcDbSymbolTableRecord
100
AcDbLinetypeTableRecord
2
Continuous
70
0
3
Solid line
72
65
73
0
40
0.0
0
ENDTAB
0
TABLE
2
LAYER
5
2
100
AcDbSymbolTable
";

/// `TABLES`, from the end of the `LAYER` records to the end of the section.
const TABLES_AFTER_LAYERS: &str = "\
0
ENDTAB
0
TABLE
2
STYLE
5
3
100
AcDbSymbolTable
70
1
0
STYLE
5
17
100
AcDbSymbolTableRecord
100
AcDbTextStyleTableRecord
2
Standard
70
0
40
0.0
41
1.0
50
0.0
71
0
42
2.5
3
txt
4

0
ENDTAB
0
TABLE
2
VIEW
5
6
100
AcDbSymbolTable
70
0
0
ENDTAB
0
TABLE
2
UCS
5
7
100
AcDbSymbolTable
70
0
0
ENDTAB
0
TABLE
2
APPID
5
9
100
AcDbSymbolTable
70
1
0
APPID
5
12
100
AcDbSymbolTableRecord
100
AcDbRegAppTableRecord
2
ACAD
70
0
0
ENDTAB
0
TABLE
2
DIMSTYLE
5
A
100
AcDbSymbolTable
70
0
100
AcDbDimStyleTable
71
0
0
ENDTAB
0
TABLE
2
BLOCK_RECORD
5
1
100
AcDbSymbolTable
70
2
0
BLOCK_RECORD
5
1F
100
AcDbSymbolTableRecord
100
AcDbBlockTableRecord
2
*Model_Space
70
0
0
BLOCK_RECORD
5
1E
100
AcDbSymbolTableRecord
100
AcDbBlockTableRecord
2
*Paper_Space
70
0
0
ENDTAB
0
ENDSEC
";

/// The two blocks R2000 requires to exist, both empty.
const BLOCKS: &str = "\
0
SECTION
2
BLOCKS
0
BLOCK
5
20
330
1F
100
AcDbEntity
8
0
100
AcDbBlockBegin
2
*Model_Space
70
0
10
0.0
20
0.0
30
0.0
3
*Model_Space
1

0
ENDBLK
5
21
330
1F
100
AcDbEntity
8
0
100
AcDbBlockEnd
0
BLOCK
5
22
330
1E
100
AcDbEntity
8
0
67
1
100
AcDbBlockBegin
2
*Paper_Space
70
0
10
0.0
20
0.0
30
0.0
3
*Paper_Space
1

0
ENDBLK
5
23
330
1E
100
AcDbEntity
8
0
67
1
100
AcDbBlockEnd
0
ENDSEC
";

/// The root dictionary, and the end of the file.
const OBJECTS_AND_EOF: &str = "\
0
SECTION
2
OBJECTS
0
DICTIONARY
5
C
330
0
100
AcDbDictionary
281
1
3
ACAD_GROUP
350
D
0
DICTIONARY
5
D
330
C
100
AcDbDictionary
281
1
0
ENDSEC
0
EOF
";

#[cfg(test)]
mod tests {
    use super::super::tests_support::{add_box, box_snapshot};
    use super::*;
    use crate::kernel::geom::{Arc, Line3, Plane};
    use crate::kernel::geotrait::ParametricCurve as _;
    use crate::kernel::topo::id::{FaceRole, FeatureId, NameRole, PersistentName};
    use crate::kernel::topo::{Curve, EdgeUse, Orientation, Surface, Topology};
    use crate::model::{DrawnCurve, ElementClass, Level};
    use glam::DVec3;
    use std::collections::BTreeMap;
    use std::f64::consts::TAU;

    /// A name for a hand-built face. The role is not under test here — the
    /// naming scheme is `0.3`'s — but a face must carry one.
    fn face_name() -> PersistentName {
        PersistentName::new(
            FeatureId::new(1),
            NameRole::Face(FaceRole::Sweep { profile_edge: 0 }),
        )
    }

    /// A DXF as a reader reads it: a flat stream of (code, value) pairs.
    ///
    /// Deliberately not a general DXF parser — it accepts exactly the shape this
    /// writer emits, so a change in what is written fails here rather than being
    /// absorbed. Group codes are integers on their own line, values are the line
    /// after, and everything else is a malformed file.
    struct Dxf {
        tags: Vec<(u16, String)>,
    }

    fn parse(text: &str) -> Dxf {
        let mut lines = text.lines();
        let mut tags = Vec::new();
        while let Some(code) = lines.next() {
            let code: u16 = code
                .trim()
                .parse()
                .unwrap_or_else(|_| panic!("a group code, not `{code}`"));
            let value = lines.next().expect("every group code has a value");
            tags.push((code, value.to_string()));
        }
        Dxf { tags }
    }

    impl Dxf {
        /// Every entity, as the (code, value) run that follows its `0` tag.
        fn entities(&self) -> Vec<(&str, Vec<(u16, &str)>)> {
            let start = self
                .tags
                .iter()
                .position(|tag| *tag == (2, "ENTITIES".to_string()))
                .expect("an ENTITIES section");
            let mut out: Vec<(&str, Vec<(u16, &str)>)> = Vec::new();
            for (code, value) in &self.tags[start + 1..] {
                if *code == 0 {
                    if value == "ENDSEC" {
                        break;
                    }
                    out.push((value.as_str(), Vec::new()));
                } else if let Some(last) = out.last_mut() {
                    last.1.push((*code, value.as_str()));
                }
            }
            out
        }

        /// Every layer name the `LAYER` table declares.
        fn layers(&self) -> Vec<&str> {
            let start = self
                .tags
                .iter()
                .position(|tag| *tag == (2, "LAYER".to_string()))
                .expect("a LAYER table");
            let mut out = Vec::new();
            let mut in_record = false;
            for (code, value) in &self.tags[start + 1..] {
                match (*code, value.as_str()) {
                    (0, "LAYER") => in_record = true,
                    (0, "ENDTAB") => break,
                    (2, name) if in_record => out.push(name),
                    _ => {}
                }
            }
            out
        }
    }

    /// One entity's reals under a given code, in order.
    fn reals(entity: &(&str, Vec<(u16, &str)>), code: u16) -> Vec<f64> {
        entity
            .1
            .iter()
            .filter(|(c, _)| *c == code)
            .map(|(_, v)| v.parse::<f64>().expect("a real"))
            .collect()
    }

    /// The polyline's corners as (x, y).
    fn corners(entity: &(&str, Vec<(u16, &str)>)) -> Vec<(f64, f64)> {
        reals(entity, 10)
            .into_iter()
            .zip(reals(entity, 20))
            .collect()
    }

    fn shoelace(corners: &[(f64, f64)]) -> f64 {
        let mut total = 0.0;
        for i in 0..corners.len() {
            let (ax, ay) = corners[i];
            let (bx, by) = corners[(i + 1) % corners.len()];
            total += ax * by - bx * ay;
        }
        total / 2.0
    }

    fn export(snapshot: &Snapshot) -> String {
        export_dxf(snapshot, &[], &DxfOptions::default()).expect("a plan")
    }

    /// The structural invariants of the container, all at once: it is a stream
    /// of well-formed pairs, its sections balance, every handle is unique, and
    /// every entity sits on a layer the table declares. Each of these is a
    /// separate way a hand-written DXF opens as nothing at all.
    #[test]
    fn the_file_is_a_well_formed_group_code_stream() {
        let mut snapshot = box_snapshot();
        let far = add_box(&mut snapshot, DVec3::new(20.0, 0.0, 0.0), 2.0, 2.0);
        let id = snapshot.document.add_element(ElementClass::Column);
        snapshot
            .document
            .element_mut(id)
            .expect("just added")
            .set_solid(Some(far))
            .expect("authored");
        let text = export(&snapshot);
        let dxf = parse(&text);

        // Sections open and close in pairs, and the file ends with EOF.
        let mut depth = 0i32;
        for (code, value) in &dxf.tags {
            if *code == 0 {
                match value.as_str() {
                    "SECTION" => depth += 1,
                    "ENDSEC" => depth -= 1,
                    _ => {}
                }
                assert!(depth == 0 || depth == 1, "sections do not nest");
            }
        }
        assert_eq!(depth, 0, "every section is closed");
        assert_eq!(dxf.tags.last(), Some(&(0, "EOF".to_string())));

        // $HANDSEED is written with code 5 as well, so it is found first and
        // then left out of the count: it is the one handle in the file that must
        // name no record at all.
        let seed_at = dxf
            .tags
            .iter()
            .position(|tag| *tag == (9, "$HANDSEED".to_string()))
            .expect("a handle seed")
            + 1;
        let seed = dxf.tags[seed_at].1.clone();
        assert_eq!(dxf.tags[seed_at].0, 5);

        // Every other handle belongs to exactly one record. A duplicate is the
        // classic hand-written-DXF defect: the file opens and one of the two
        // objects is silently gone.
        let mut handles: BTreeMap<&str, usize> = BTreeMap::new();
        for (index, (code, value)) in dxf.tags.iter().enumerate() {
            if *code == 5 && index != seed_at {
                *handles.entry(value.as_str()).or_default() += 1;
            }
        }
        for (handle, count) in &handles {
            assert_eq!(*count, 1, "handle {handle} appears {count} times");
        }
        assert!(
            !handles.contains_key(seed.as_str()),
            "the seed names a used handle: {seed}"
        );

        // Every entity is on a declared layer, and layer 0 always exists.
        let layers = dxf.layers();
        assert!(layers.contains(&"0"));
        for entity in dxf.entities() {
            let layer = entity
                .1
                .iter()
                .find(|(code, _)| *code == 8)
                .expect("every entity names a layer");
            assert!(layers.contains(&layer.1), "undeclared layer {}", layer.1);
        }
    }

    /// The number that matters: what a reader measures off the drawing is the
    /// plan area of the thing that was drawn. Closed, four corners, 16 m².
    #[test]
    fn a_box_writes_one_closed_boundary_of_its_own_area() {
        let text = export(&box_snapshot());
        let dxf = parse(&text);
        let entities = dxf.entities();
        assert_eq!(entities.len(), 1);
        assert_eq!(entities[0].0, "LWPOLYLINE");

        let flags: Vec<&str> = entities[0]
            .1
            .iter()
            .filter(|(code, _)| *code == 70)
            .map(|(_, v)| *v)
            .collect();
        assert_eq!(flags, ["1"], "bit 1 is `closed`");
        assert_eq!(
            entities[0]
                .1
                .iter()
                .find(|(code, _)| *code == 90)
                .map(|(_, v)| *v),
            Some("4"),
            "the vertex count is the format's, not a guess"
        );

        let corners = corners(&entities[0]);
        assert_eq!(corners.len(), 4);
        assert!(
            (shoelace(&corners) - 16.0).abs() < 1.0e-9,
            "measured {} m2",
            shoelace(&corners)
        );
    }

    /// Every real reads back as a real, with a decimal point on it — the group
    /// codes a plan carries are all doubles, and `4` where `4.0` was meant is
    /// the kind of thing one strict reader in ten rejects.
    #[test]
    fn every_real_is_written_as_one() {
        let text = export(&box_snapshot());
        for (code, value) in parse(&text).tags {
            let is_real = matches!(code, 10..=59 | 140..=149 | 210..=239);
            if is_real {
                assert!(value.contains('.'), "group {code} wrote `{value}`");
                let parsed: f64 = value.parse().expect("a real");
                assert!(parsed.is_finite(), "group {code} wrote `{value}`");
            }
        }
        assert_eq!(format!("{}", Real(4.0)), "4.0");
        assert_eq!(format!("{}", Real(-0.5)), "-0.5");
        assert_eq!(
            format!("{}", Real(1.0e-7)),
            "0.0000001",
            "never an exponent"
        );
    }

    /// §4.3.1's property, carried into the exports: equal documents, identical
    /// bytes. Handles are allocated by a walk that is arena order, so nothing
    /// here churns between two runs.
    #[test]
    fn one_document_writes_identical_bytes_every_time() {
        let snapshot = box_snapshot();
        assert_eq!(export(&snapshot), export(&snapshot));
    }

    /// An empty document is a file that opens and holds nothing — not a refusal,
    /// and not a file with an entity section that never closes.
    #[test]
    fn an_empty_document_writes_a_drawing_with_no_entities() {
        let text = export(&Snapshot::default());
        let dxf = parse(&text);
        assert!(dxf.entities().is_empty());
        assert_eq!(dxf.layers(), ["0"], "only the layer every DXF has");
        assert_eq!(dxf.tags.last(), Some(&(0, "EOF".to_string())));
    }

    /// The layer policy reaches the table and the entities together: a layer an
    /// entity names and the table does not is a broken file, so the two are
    /// asserted as one fact.
    #[test]
    fn the_layer_policy_names_the_table_and_the_entities() {
        let mut snapshot = box_snapshot();
        let level = snapshot
            .document
            .add_level(Level::new("Ground Floor", 0.0).expect("finite"));
        let (id, _) = snapshot.document.elements().next().expect("one element");
        assert!(snapshot.document.assign_level(id, Some(level)));

        let by_level = export_dxf(&snapshot, &[], &DxfOptions::default()).expect("a plan");
        assert_eq!(parse(&by_level).layers(), ["0", "Ground Floor"]);

        let by_class = export_dxf(
            &snapshot,
            &[],
            &DxfOptions::default().with_layers(LayerPolicy::PerClass),
        )
        .expect("a plan");
        let dxf = parse(&by_class);
        assert_eq!(dxf.layers(), ["0", "Wall"]);
        assert_eq!(
            dxf.entities()[0]
                .1
                .iter()
                .find(|(code, _)| *code == 8)
                .map(|(_, v)| *v),
            Some("Wall")
        );
    }

    /// A drawn curve of two corners is a `LINE` — the entity §6.2 names that no
    /// footprint produces, since a footprint is always a closed boundary.
    #[test]
    fn a_two_point_curve_is_a_line() {
        let mut snapshot = Snapshot::default();
        let tol = *snapshot.document.tolerance();
        snapshot.document.add_curve(
            DrawnCurve::polyline(
                vec![DVec3::new(1.0, 2.0, 9.0), DVec3::new(4.0, 6.0, -3.0)],
                &tol,
            )
            .expect("two points"),
        );
        let dxf = parse(&export(&snapshot));
        let entities = dxf.entities();
        assert_eq!(entities.len(), 1);
        assert_eq!(entities[0].0, "LINE");
        assert_eq!(reals(&entities[0], 10), [1.0]);
        assert_eq!(reals(&entities[0], 20), [2.0]);
        assert_eq!(reals(&entities[0], 11), [4.0]);
        assert_eq!(reals(&entities[0], 21), [6.0]);
        // Flat, whatever height the curve was drawn at.
        assert_eq!(reals(&entities[0], 30), [0.0]);
        assert_eq!(reals(&entities[0], 31), [0.0]);
    }

    /// A footprint that is a disc is a `CIRCLE`, exactly — not a polygon
    /// standing in for one. The topology is hand-built because nothing in the
    /// kernel sweeps an arc yet (`extrude` refuses a curved profile edge, D17),
    /// which is precisely why the writer must already handle the carrier.
    #[test]
    fn a_circular_footprint_is_a_circle_entity() {
        let mut snapshot = Snapshot::default();
        let tol = *snapshot.document.tolerance();
        let name = face_name();
        let topology = &mut snapshot.topology;

        let centre = DVec3::new(2.0, 3.0, 0.0);
        let seam = topology.add_vertex(centre + DVec3::X * 1.5, name);
        let circle = Arc::circle(centre, 1.5, DVec3::X, DVec3::Z, &tol).expect("a circle");
        let edge = topology
            .add_edge(seam, seam, Curve::Arc(circle), name)
            .expect("live vertices");
        let ring = topology
            .add_loop(vec![EdgeUse::new(edge, Orientation::Forward)])
            .expect("a live edge");
        let plane = Plane::new(centre, DVec3::X, DVec3::Y, &tol).expect("a horizontal plane");
        // Reversed, so the face's own normal points down: this is a bottom cap.
        let face = topology
            .add_face(
                Surface::Plane(plane),
                Orientation::Reversed,
                ring,
                vec![],
                name,
            )
            .expect("a live loop");
        let shell = topology.add_shell(vec![face]).expect("a live face");
        let solid = topology
            .add_solid(shell, vec![], name)
            .expect("a live shell");

        let id = snapshot.document.add_element(ElementClass::Column);
        snapshot
            .document
            .element_mut(id)
            .expect("just added")
            .set_solid(Some(solid))
            .expect("authored");

        let dxf = parse(&export(&snapshot));
        let entities = dxf.entities();
        assert_eq!(entities.len(), 1);
        assert_eq!(entities[0].0, "CIRCLE");
        assert_eq!(reals(&entities[0], 10), [2.0]);
        assert_eq!(reals(&entities[0], 20), [3.0]);
        assert_eq!(reals(&entities[0], 40), [1.5]);
    }

    /// An arc inside a boundary keeps its curvature as a bulge, and the bulge is
    /// the arc: reconstructing the radius from the chord and the bulge gives the
    /// radius that was drawn. A writer that dropped the `42` group would produce
    /// a file that opens, looks plausible, and is a polygon.
    #[test]
    fn an_arc_in_a_boundary_survives_as_a_bulge() {
        let mut snapshot = Snapshot::default();
        let tol = *snapshot.document.tolerance();
        let name = face_name();
        let topology = &mut snapshot.topology;

        // A half-disc: the diameter, then a half-turn back over it.
        let radius = 2.0;
        let left = topology.add_vertex(DVec3::new(-radius, 0.0, 0.0), name);
        let right = topology.add_vertex(DVec3::new(radius, 0.0, 0.0), name);
        let diameter = topology
            .add_edge(
                left,
                right,
                Curve::Line(Line3::new(
                    DVec3::new(-radius, 0.0, 0.0),
                    DVec3::new(radius, 0.0, 0.0),
                )),
                name,
            )
            .expect("live vertices");
        let half = Arc::new(
            DVec3::ZERO,
            radius,
            DVec3::X,
            DVec3::Z,
            (0.0, std::f64::consts::PI),
            &tol,
        )
        .expect("a half turn");
        let bow = topology
            .add_edge(right, left, Curve::Arc(half), name)
            .expect("live vertices");
        let ring = topology
            .add_loop(vec![
                EdgeUse::new(diameter, Orientation::Forward),
                EdgeUse::new(bow, Orientation::Forward),
            ])
            .expect("live edges");
        let plane = Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol).expect("a plane");
        let face = topology
            .add_face(
                Surface::Plane(plane),
                Orientation::Reversed,
                ring,
                vec![],
                name,
            )
            .expect("a live loop");
        let shell = topology.add_shell(vec![face]).expect("a live face");
        let solid = topology
            .add_solid(shell, vec![], name)
            .expect("a live shell");
        let id = snapshot.document.add_element(ElementClass::Slab);
        snapshot
            .document
            .element_mut(id)
            .expect("just added")
            .set_solid(Some(solid))
            .expect("authored");

        let dxf = parse(&export(&snapshot));
        let entities = dxf.entities();
        assert_eq!(entities.len(), 1);
        assert_eq!(entities[0].0, "LWPOLYLINE");
        let bulges = reals(&entities[0], 42);
        assert_eq!(bulges.len(), 2, "a half turn is cut into two quadrants");

        // Chord and bulge give the radius back: r = c * (1 + b^2) / (4 |b|).
        let corners = corners(&entities[0]);
        let mut recovered = Vec::new();
        for (index, bulge) in bulges.iter().enumerate() {
            // The bulged spans are the last two corners of the chain.
            let from = corners[corners.len() - 2 + index];
            let to = corners[(corners.len() - 1 + index) % corners.len()];
            let chord = ((to.0 - from.0).powi(2) + (to.1 - from.1).powi(2)).sqrt();
            recovered.push(chord * (1.0 + bulge * bulge) / (4.0 * bulge.abs()));
        }
        for r in &recovered {
            assert!(
                (r - radius).abs() < 1.0e-9,
                "recovered {r} m, drew {radius}"
            );
        }
    }

    /// A tilted arc projects to an ellipse, which no entity in the roster names,
    /// so it is chorded at the same budget the tessellator uses — and the number
    /// of chords is that budget's answer, not a local invention. The area is the
    /// projected disc's, `pi r^2 cos(tilt)`, to within the chording.
    #[test]
    fn a_tilted_arc_is_chorded_at_the_drawing_budget() {
        use crate::kernel::tess::ChordBudget;

        let mut snapshot = Snapshot::default();
        let tol = *snapshot.document.tolerance();
        let name = face_name();
        let topology = &mut snapshot.topology;

        let radius = 1.0;
        let tilt = std::f64::consts::FRAC_PI_6;
        // A disc whose normal is tipped away from -Z but still points downwards.
        let normal = DVec3::new(0.0, tilt.sin(), -tilt.cos());
        let circle = Arc::circle(DVec3::ZERO, radius, DVec3::X, normal, &tol).expect("a circle");
        let seam = topology.add_vertex(circle.subs(0.0), name);
        let edge = topology
            .add_edge(seam, seam, Curve::Arc(circle), name)
            .expect("live vertices");
        let ring = topology
            .add_loop(vec![EdgeUse::new(edge, Orientation::Forward)])
            .expect("a live edge");
        let plane =
            Plane::new(DVec3::ZERO, circle.x_axis(), circle.y_axis(), &tol).expect("a plane");
        let face = topology
            .add_face(
                Surface::Plane(plane),
                Orientation::Forward,
                ring,
                vec![],
                name,
            )
            .expect("a live loop");
        let shell = topology.add_shell(vec![face]).expect("a live face");
        let solid = topology
            .add_solid(shell, vec![], name)
            .expect("a live shell");
        let id = snapshot.document.add_element(ElementClass::Roof);
        snapshot
            .document
            .element_mut(id)
            .expect("just added")
            .set_solid(Some(solid))
            .expect("authored");

        let dxf = parse(&export(&snapshot));
        let entities = dxf.entities();
        assert_eq!(entities.len(), 1);
        assert_eq!(entities[0].0, "LWPOLYLINE", "an ellipse is not a circle");
        assert!(reals(&entities[0], 42).is_empty(), "chords, not bulges");

        let expected = ChordBudget::DEFAULT
            .segments_for(TAU, radius)
            .expect("a 1 m circle is chordable");
        let corners = corners(&entities[0]);
        assert_eq!(corners.len(), expected);

        // A chord polygon is inscribed, so it under-measures — by no more than
        // the boundary swept through the budget, which is the bound the budget
        // itself promises: `perimeter * sagitta` over-bounds that band, and the
        // projected ellipse is shorter than the circle it came from.
        let area = shoelace(&corners).abs();
        let truth = std::f64::consts::PI * radius * radius * tilt.cos();
        let slack = TAU * radius * ChordBudget::DEFAULT.sagitta();
        assert!(
            area < truth && truth - area < slack,
            "projected disc measured {area} m2 against {truth}, slack {slack}"
        );
    }

    /// Site coordinates are the offset choice §6 asks every export to make, and
    /// the refusal is half of it: a file of local metres handed over as survey
    /// coordinates is discovered on site.
    #[test]
    fn site_coordinates_are_written_or_refused_never_substituted() {
        use crate::model::{MapConversion, ProjectedCrs};

        let mut snapshot = box_snapshot();
        let site = DxfOptions::default().with_coordinates(PlanCoordinates::Site);
        assert_eq!(
            export_dxf(&snapshot, &[], &site).err(),
            Some(ExportError::NotGeoreferenced)
        );

        snapshot.document.set_georef(Some(
            MapConversion::new(
                ProjectedCrs::from_epsg(25832),
                500_000.0,
                6_000_000.0,
                0.0,
                1.0,
                0.0,
                1.0,
            )
            .expect("a usable conversion"),
        ));
        let text = export_dxf(&snapshot, &[], &site).expect("a placed plan");
        assert!(text.contains("999\nCoordinates: projected site coordinates"));
        let dxf = parse(&text);
        let corners = corners(&dxf.entities()[0]);
        assert!(corners
            .iter()
            .all(|(x, y)| *x >= 500_000.0 && *y >= 6_000_000.0));
        assert!((shoelace(&corners) - 16.0).abs() < 1.0e-6, "still 16 m2");
    }

    /// The refusal the mesh tier makes, made here for the same reason: a
    /// drawing that is missing a wall looks complete.
    #[test]
    fn a_dead_solid_refuses_the_whole_drawing() {
        let mut snapshot = box_snapshot();
        let (id, _) = snapshot.document.elements().next().expect("one element");
        snapshot.topology = Topology::new();
        assert_eq!(
            export_dxf(&snapshot, &[], &DxfOptions::default()).err(),
            Some(ExportError::NoGeometry { element: id })
        );
    }

    /// A section lands on its own layer with its frame in the provenance: the
    /// linework is a polyline in the section's coordinates, and the `999`
    /// block is where the file says where the cut was made — without it a
    /// vertical section would be a drawing with no datum.
    #[test]
    fn a_section_writes_a_layer_a_polyline_and_its_frame() {
        let snapshot = box_snapshot();
        let tol = *snapshot.document.tolerance();
        let frame = crate::cplane::CPlane::new(
            glam::DVec3::new(0.0, 2.0, 0.0),
            glam::DVec3::X,
            glam::DVec3::Z,
            &tol,
        )
        .expect("a frame");
        let text = export_dxf(&snapshot, &[("Section A", frame)], &DxfOptions::default())
            .expect("a plan with a section");
        // The cut is the second LWPOLYLINE (the footprint is the first), on
        // the section's layer.
        assert_eq!(text.matches("\nLWPOLYLINE\n").count(), 2);
        assert!(text.contains("\n8\nSection A\n"), "the cut's layer");
        assert!(
            text.contains(
                "999\nSection `Section A`: cut loops on its layer are in the section frame"
            ),
            "the frame rides in the provenance"
        );
        // The layer table names it too: an entity on a layer the table does
        // not hold is a file some readers refuse.
        assert!(text.contains("2\nSection A\n"), "the layer record");
    }

    /// The label that makes the drawing issueable (`TOOL-302`): the cut's
    /// linework is followed by an `MTEXT` naming the stored section, on the
    /// same layer, in the section frame's coordinates — clear of every corner
    /// of the linework, at a model-space height that scales with the drawing.
    #[test]
    fn a_section_writes_an_mtext_naming_it_beside_its_linework() {
        let snapshot = box_snapshot();
        let tol = *snapshot.document.tolerance();
        let frame = crate::cplane::CPlane::new(
            glam::DVec3::new(0.0, 2.0, 0.0),
            glam::DVec3::X,
            glam::DVec3::Z,
            &tol,
        )
        .expect("a frame");
        let text = export_dxf(&snapshot, &[("Section A", frame)], &DxfOptions::default())
            .expect("a plan with a section");
        let dxf = parse(&text);
        let entities = dxf.entities();

        // Footprint, the cut's chains, then the label — last, after the
        // linework it names.
        let mtexts: Vec<&(&str, Vec<(u16, &str)>)> = entities
            .iter()
            .filter(|entity| entity.0 == "MTEXT")
            .collect();
        assert_eq!(mtexts.len(), 1, "one label");
        assert_eq!(
            entities.last().map(|entity| entity.0),
            Some("MTEXT"),
            "the label rides after the cut's linework"
        );
        assert!(
            entities
                .iter()
                .filter(|entity| entity.0 == "LWPOLYLINE")
                .count()
                >= 2,
            "the footprint and the cut both draw"
        );

        let label = mtexts[0];
        let find = |code: u16| {
            label
                .1
                .iter()
                .find(|(c, _)| *c == code)
                .map(|(_, v)| *v)
                .unwrap_or_else(|| panic!("the MTEXT carries group {code}"))
        };
        assert_eq!(find(8), "Section A", "on the cut's own layer");
        assert_eq!(find(1), "Section A", "the stored name, as-is");
        assert_eq!(find(71), "1", "top-left attachment below the anchor");

        // Beside the linework, in the same frame: the anchor hangs off the cut
        // chains' bounding-box max corner, above and right of every corner the
        // cut wrote (the chains on the section's layer, the label's own).
        let anchor_x: f64 = find(10).parse().expect("a real");
        let anchor_y: f64 = find(20).parse().expect("a real");
        for chain in entities
            .iter()
            .filter(|entity| entity.0 == "LWPOLYLINE")
            .filter(|entity| entity.1.iter().any(|(c, v)| (*c, *v) == (8, "Section A")))
        {
            for (x, y) in corners(chain) {
                assert!(
                    anchor_x > x && anchor_y > y,
                    "anchor ({anchor_x}, {anchor_y}) collides with linework corner ({x}, {y})"
                );
            }
        }
        let height: f64 = find(40).parse().expect("a real");
        assert!(height > 0.0, "a model-space height");
    }

    /// Every element's layer in the DXF is spelled exactly as the IFC export's
    /// assignment names it — the equality half of the non-divergence rule
    /// (TOOL-227), whose other half (`ifc.rs`'s subset test) runs in the BIM
    /// writer's own module. Curves and sections add layers only the plan
    /// draws, so the element keys must match as *sets* against the full DXF
    /// table minus the plan-only entries.
    #[test]
    fn every_element_layer_matches_the_ifc_assignments_name() {
        let mut snapshot = Snapshot::default();
        let ground = snapshot
            .document
            .add_level(Level::new("Ground Floor", 0.0).expect("finite"));
        let solid = add_box(&mut snapshot, DVec3::ZERO, 4.0, 3.0);
        let id = snapshot.document.add_element(ElementClass::Wall);
        snapshot
            .document
            .element_mut(id)
            .expect("live")
            .set_solid(Some(solid))
            .expect("authored");
        snapshot.document.assign_level(id, Some(ground));
        // A level-less element, exercising the shared bucket.
        let loose = add_box(&mut snapshot, DVec3::X * 8.0, 1.0, 1.0);
        let loose_id = snapshot.document.add_element(ElementClass::Slab);
        snapshot
            .document
            .element_mut(loose_id)
            .expect("live")
            .set_solid(Some(loose))
            .expect("authored");

        for policy in [LayerPolicy::PerLevel, LayerPolicy::PerClass] {
            let expected: BTreeSet<String> = [&id, &loose_id]
                .into_iter()
                .map(|element| {
                    let element = snapshot.document.element(*element).expect("live");
                    symbol_name(
                        &layer_base(&snapshot.document, element, policy),
                        UNNAMED_LEVEL,
                    )
                })
                .collect();
            let text = export_dxf(&snapshot, &[], &DxfOptions::default().with_layers(policy))
                .expect("a plan");
            let dxf_layers: BTreeSet<String> = parse(&text)
                .layers()
                .into_iter()
                .map(str::to_string)
                .collect();
            assert!(
                expected.is_subset(&dxf_layers),
                "policy {policy:?}: elements' layers {expected:?} missing from {dxf_layers:?}"
            );
        }
    }
}
