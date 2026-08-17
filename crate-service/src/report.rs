//! What [`validate`](crate::validate) hands back.
//!
//! A report is a value, not a printout: the sentences are in it, but so are the
//! counts, the outcome and the refusal code, because the caller is a program.
//! [`Report::to_json`] renders the response body and
//! [`Display`](core::fmt::Display) renders the same report for a person, from
//! the same fields — two views of one value, so a driver never has to choose
//! between machine-readable and readable.
//!
//! **Every fault is reported, not the first one.** `decode` stops at the first
//! model issue and the first invalid solid, because a loader only has to decide
//! whether to open the file. A validation service exists to hand somebody the
//! list.
//!
//! # What a document report carries beyond the verdict (`TOOL-286`)
//!
//! Three blocks, all `null` for a body that is not an `.aurora` document and all
//! filled by one call — [`Report::with_document`]:
//!
//! - **[`Lineage`]** — the document's identity, its revision counter and its
//!   parent revision, straight off the `HEAD` chunk. This is the 56 bytes every
//!   save has carried since `F1`, and it is what makes a report about a file
//!   *placeable*: two reports of one lineage are comparable, two reports of
//!   different documents are not.
//! - **[`Georeference`]** — the CRS the project sits in, its vertical datum and
//!   its origin. Where, not how: see the type.
//! - **[`Quantities`]** — the schedule the kernel's own engine measures
//!   ([`document_quantities`](aurora::model::document_quantities)), plus one row
//!   per element carrying its standard-named quantities. Nothing is measured
//!   here; the engine measures, this renders.
//!
//! **The envelope names its own version**, `"schema"`, first key in the body.
//! That is the same discipline `head.rs` applies to a file — the version gate
//! comes before anything else is interpreted — and it is here because these keys
//! are a compatibility surface a script diffs against, and a surface with no
//! version is one nobody can extend without breaking somebody. Adding a key
//! keeps `schema` at 1; changing what an existing key *means* is what `2` is for
//! (**D12**, and the reason [`Report::SCHEMA`] exists before there is a second
//! version of anything).
//!
//! **No floats reach the wire.** `json.rs` has no float member and this module
//! adds none: every measured number crosses as a [`Measure`], an integer count
//! of thousandths of a named unit. `tests::the_body_holds_no_floating_point_number`
//! is the pin.

use core::fmt;

use aurora::kernel::topo::Topology;
use aurora::model::{
    document_quantities, element_quantities, Document, ElementClass, ElementId, ElementQuantities,
    LevelId, MapConversion, NamedQuantity, PropertyValue, QuantityGroup,
};
use aurora::persist::{DocumentFile, DocumentId, Head, RevisionHash};

use crate::format::InputFormat;
use crate::json::{self, milliunits, Object};
use crate::refusal::Refusal;

/// The verdict, in one word.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Outcome {
    /// The body was read and every check passed.
    Valid,
    /// The body was read and something is wrong with what it says.
    Findings,
    /// The body was not read at all: [`Report::refusal`] says why.
    Refused,
}

impl Outcome {
    /// The stable name a client branches on.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Valid => "valid",
            Self::Findings => "findings",
            Self::Refused => "refused",
        }
    }
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Which validator, or neither, produced a finding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FindingKind {
    /// From [`Document::validate`](aurora::model::Document::validate): levels,
    /// hosts, openings — the semantic model's own rules.
    Model,
    /// From [`validate_solid`](aurora::kernel::topo::validate_solid): the
    /// topological invariants, one solid at a time.
    Topology,
    /// Not a fault in the file, but something the reader could not carry.
    ///
    /// A DXF entity kind this build does not import is skipped **on the record**
    /// rather than dropped, because a drawing that came back with fewer entities
    /// than it went in with, silently, is how somebody loses a site boundary.
    Skipped,
}

impl FindingKind {
    /// The stable name a client branches on.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Model => "model",
            Self::Topology => "topology",
            Self::Skipped => "skipped",
        }
    }
}

impl fmt::Display for FindingKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// One fault, and what it is about.
///
/// The subject is the kernel's own name for the thing — `solid 3v1`, an element
/// id, a DXF entity kind — and the message is the kernel's own sentence. Neither
/// is composed here beyond the join, which is what keeps this crate from
/// becoming a second opinion about what is wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    kind: FindingKind,
    subject: String,
    message: String,
}

impl Finding {
    /// A finding of `kind` about `subject`.
    pub(crate) fn new(kind: FindingKind, subject: String, message: String) -> Self {
        Self {
            kind,
            subject,
            message,
        }
    }

    /// Which validator found it.
    #[must_use]
    pub const fn kind(&self) -> FindingKind {
        self.kind
    }

    /// What it is about.
    #[must_use]
    pub fn subject(&self) -> &str {
        &self.subject
    }

    /// What is wrong with it.
    #[must_use]
    pub fn message(&self) -> &str {
        &self.message
    }

    /// This finding as a JSON object.
    fn to_json(&self) -> String {
        let mut object = Object::new();
        object.string("kind", self.kind.name());
        object.string("subject", &self.subject);
        object.string("message", &self.message);
        object.finish()
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}: {}", self.kind, self.subject, self.message)
    }
}

/// What was in the body, in the counts a reader compares against what they
/// expected.
///
/// Two shapes because there are two kinds of input, and flattening them into one
/// bag of numbers would put `solids: 0` on every drawing — a fact about the
/// format, printed as if it were a fact about the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Summary {
    /// An `.aurora` document.
    Document {
        /// The document's own id, the key a store addresses it by and the thing
        /// every IFC `GlobalId` derives from. Printed because a nil one is why
        /// an IFC export refuses, and seeing it is how that stops being
        /// mysterious.
        document: String,
        /// The schema version in the file.
        schema: u32,
        /// The Aurora that wrote it.
        writer: String,
        /// Its revision counter.
        revision: u64,
        /// How many elements it holds.
        elements: usize,
        /// How many levels.
        levels: usize,
        /// How many drawn curves.
        curves: usize,
        /// How many solids its topology holds.
        solids: usize,
        /// How many shells.
        shells: usize,
        /// How many faces.
        faces: usize,
        /// How many edges.
        edges: usize,
        /// How many vertices.
        vertices: usize,
    },
    /// A foreign drawing.
    Drawing {
        /// The unit the file declared, if it declared one.
        unit: Option<String>,
        /// How many entities were carried.
        entities: usize,
        /// How many distinct layers those entities name.
        layers: usize,
        /// How many entities were skipped, across all kinds. Each kind is also a
        /// [`FindingKind::Skipped`] finding, with its count and first line.
        skipped: usize,
    },
}

impl Summary {
    /// This summary as a JSON object.
    fn to_json(&self) -> String {
        let mut object = Object::new();
        match self {
            Self::Document {
                document,
                schema,
                writer,
                revision,
                elements,
                levels,
                curves,
                solids,
                shells,
                faces,
                edges,
                vertices,
            } => {
                object.string("document", document);
                object.integer("schema", u64::from(*schema));
                object.string("writer", writer);
                object.integer("revision", *revision);
                object.integer("elements", *elements as u64);
                object.integer("levels", *levels as u64);
                object.integer("curves", *curves as u64);
                object.integer("solids", *solids as u64);
                object.integer("shells", *shells as u64);
                object.integer("faces", *faces as u64);
                object.integer("edges", *edges as u64);
                object.integer("vertices", *vertices as u64);
            }
            Self::Drawing {
                unit,
                entities,
                layers,
                skipped,
            } => {
                match unit {
                    Some(unit) => object.string("unit", unit),
                    None => object.null("unit"),
                }
                object.integer("entities", *entities as u64);
                object.integer("layers", *layers as u64);
                object.integer("skipped", *skipped as u64);
            }
        }
        object.finish()
    }
}

impl fmt::Display for Summary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Document {
                document,
                schema,
                revision,
                writer,
                elements,
                levels,
                curves,
                solids,
                ..
            } => write!(
                f,
                "document {document} revision {revision}, schema {schema}, written by \
                 {writer}\n  {elements} element(s), {levels} level(s), {curves} curve(s), \
                 {solids} solid(s)"
            ),
            Self::Drawing {
                unit,
                entities,
                layers,
                skipped,
            } => {
                let unit = unit.as_deref().unwrap_or("no declared unit");
                write!(
                    f,
                    "drawing in {unit}\n  {entities} entity(ies) on {layers} layer(s), {skipped} \
                     skipped"
                )
            }
        }
    }
}

/// The unit a [`Measure`] counts thousandths of.
///
/// Four, because the kernel's [`PropertyValue`] has four dimensions and this is
/// a rendering of that type — see [`MeasureUnit::of`], which reads the kernel's
/// own `dimension()` rather than keeping a second table of what an `Area` is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MeasureUnit {
    /// Metres: a length.
    Metre,
    /// Square metres: an area.
    SquareMetre,
    /// Cubic metres: a volume.
    CubicMetre,
    /// Dimensionless: a ratio, a factor, a rating.
    Ratio,
}

impl MeasureUnit {
    /// The stable name a client reads beside the number.
    ///
    /// `m2` and `m3` rather than `m²`/`m³`: the report is parsed by programs and
    /// compared by scripts, and a superscript is a byte sequence somebody's
    /// pipeline mangles. The *printed* view is free to be prettier; it is not.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Metre => "m",
            Self::SquareMetre => "m2",
            Self::CubicMetre => "m3",
            Self::Ratio => "ratio",
        }
    }

    /// The unit a [`PropertyValue`]'s own length dimension names.
    ///
    /// [`PropertyValue::dimension`] is the whole mapping — 0, 1, 2, 3 — so a
    /// dimensioned variant the kernel gains arrives here as its dimension
    /// instead of as a second match this crate keeps in step by hand. `None` is
    /// exactly `Count`, `Boolean` and `Text`: values with no magnitude to scale,
    /// and none of the three is a quantity the engine's naming table mints
    /// (`crate/src/model/quantities.rs#fn named_quantities` measures areas,
    /// volumes and lengths).
    #[must_use]
    pub const fn of(value: &PropertyValue) -> Option<Self> {
        match value.dimension() {
            Some(0) => Some(Self::Ratio),
            Some(1) => Some(Self::Metre),
            Some(2) => Some(Self::SquareMetre),
            Some(3) => Some(Self::CubicMetre),
            _ => None,
        }
    }
}

/// One measured number, as an integer count of thousandths of a named unit.
///
/// **The only way a measurement crosses into a report** (`TOOL-286`). `json.rs`
/// has no float member — its header says why — and the kernel measures in `f64`,
/// so the two meet here: [`json::milliunits`] scales by a thousand and rounds,
/// the unit travels beside the number, and a consumer divides by a thousand to
/// read the value in [`Measure::unit`]. A metre becomes millimetres, a square
/// metre thousandths of one, a cubic metre litres.
///
/// **Nothing here measures.** Every value comes from the kernel's engine —
/// [`element_quantities`](aurora::model::element_quantities) and
/// [`document_quantities`](aurora::model::document_quantities) — and scaling is
/// the whole of what this type does to it. A second opinion about what a wall's
/// net area is would drift from the schedule panel and the IFC export on the
/// first edit either of them made, which is the drift `lib.rs` names as the
/// thing this package exists not to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Measure {
    unit: MeasureUnit,
    milliunits: i64,
}

impl Measure {
    /// `value`, read as `unit`, in thousandths. `None` when the number has no
    /// exact integer form — see [`json::milliunits`].
    #[must_use]
    pub fn new(unit: MeasureUnit, value: f64) -> Option<Self> {
        Some(Self {
            unit,
            milliunits: milliunits(value)?,
        })
    }

    /// A [`PropertyValue`]'s magnitude, under the unit its own dimension names.
    ///
    /// `None` for a value with no length dimension, which is the same absence
    /// [`MeasureUnit::of`] returns and for its reason.
    #[must_use]
    pub fn of(value: &PropertyValue) -> Option<Self> {
        Self::new(MeasureUnit::of(value)?, value.magnitude()?)
    }

    /// The unit this counts thousandths of.
    #[must_use]
    pub const fn unit(self) -> MeasureUnit {
        self.unit
    }

    /// Thousandths of [`Measure::unit`].
    #[must_use]
    pub const fn milliunits(self) -> i64 {
        self.milliunits
    }

    /// Write `unit` and `milliunits` into an object under construction, so a
    /// quantity carrying a name and a bare measure spell the pair identically.
    fn write_into(self, object: &mut Object) {
        object.string("unit", self.unit.name());
        object.signed("milliunits", self.milliunits);
    }

    /// This measure as a JSON object.
    fn to_json(self) -> String {
        let mut object = Object::new();
        self.write_into(&mut object);
        object.finish()
    }

    /// This measure as a JSON object, or `null` when there is none — the shape
    /// every optional measure in this module takes, so a client reads the same
    /// keys from every report (see [`Report::to_json`]).
    fn to_json_or_null(measure: Option<Self>) -> String {
        measure.map_or_else(|| "null".to_string(), Self::to_json)
    }
}

impl fmt::Display for Measure {
    /// Three decimals and the unit, composed from the integer rather than from a
    /// float: the printed view carries exactly the resolution the body does, and
    /// neither view has a floating-point number anywhere in it.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.milliunits < 0 { "-" } else { "" };
        // Division and remainder rather than a divide-by-1000.0: `i64::MIN`
        // survives both, and the printed number is then the stored one.
        let whole = (self.milliunits / 1000).abs();
        let thousandths = (self.milliunits % 1000).abs();
        write!(f, "{sign}{whole}.{thousandths:03} {}", self.unit.name())
    }
}

/// One quantity under the name a standard gives it.
///
/// The name is `&'static str` and not a `String` because it is **not this
/// crate's word**: it comes from the rules table in
/// `crate/src/model/quantities.rs#fn named_quantities`, which mints
/// buildingSMART's `Qto_<Class>BaseQuantities` names (`NetVolume`, `NetSideArea`,
/// `CrossSectionArea`) once, for the schedule, the IFC export and this report
/// alike. A `String` here would be an invitation to compose one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Quantity {
    name: &'static str,
    measure: Measure,
}

impl Quantity {
    /// One named quantity from the engine's own naming arm, or `None` when its
    /// value has no measure — see [`Measure::of`].
    fn of(named: &NamedQuantity) -> Option<Self> {
        Measure::of(&named.value).map(|measure| Self {
            name: named.name,
            measure,
        })
    }

    /// The standard's name for it.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// What was measured.
    #[must_use]
    pub const fn measure(&self) -> Measure {
        self.measure
    }

    /// This quantity as a JSON object: the name and the measure, flat, so a
    /// consumer reads `{name, unit, milliunits}` and never a nested value.
    fn to_json(self) -> String {
        let mut object = Object::new();
        object.string("name", self.name);
        self.measure.write_into(&mut object);
        object.finish()
    }
}

impl fmt::Display for Quantity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.name, self.measure)
    }
}

/// One row of the schedule: a `(class, level)` group's summed measurements.
///
/// The same shape the boundary hands the Schedule panel
/// (`crate-wasm/src/wasm_api/objects.rs#fn quantity_rows`) and for the same
/// reason: the engine's grouping *is* the schedule, so both surfaces render it
/// rather than re-deriving it, and a takeoff read from the service agrees with
/// the one on screen because there is one grouping.
///
/// The three sums are named as the engine names its own fields — `volume`,
/// `footprintArea`, `wallNetArea` — and **not** with `Qto_*` words. That is
/// deliberate: a standard quantity name is per class (a wall's footprint is
/// `NetFootprintArea`, a slab's is `NetArea`), and a group sum wearing one of
/// them would need this module to hold a copy of the per-class table. The
/// standard names live on [`ElementRow`], where the engine hands them over.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct QuantityRow {
    class: ElementClass,
    level: Option<String>,
    count: usize,
    volume: Option<Measure>,
    footprint_area: Option<Measure>,
    wall_net_area: Option<Measure>,
}

impl QuantityRow {
    /// One row from the engine's group, with its level's name resolved by the
    /// caller that has the document in hand.
    fn of(group: &QuantityGroup, level: Option<String>) -> Self {
        Self {
            class: group.class,
            level,
            count: group.count,
            volume: Measure::new(MeasureUnit::CubicMetre, group.volume),
            footprint_area: Measure::new(MeasureUnit::SquareMetre, group.footprint_area),
            wall_net_area: group
                .wall_net_area
                .and_then(|net| Measure::new(MeasureUnit::SquareMetre, net)),
        }
    }

    /// The class every element in the group shares.
    #[must_use]
    pub const fn class(&self) -> ElementClass {
        self.class
    }

    /// The group's level's name, or `None` for the unassigned group — which is a
    /// real group, not an error: an imported file routinely has one.
    #[must_use]
    pub fn level(&self) -> Option<&str> {
        self.level.as_deref()
    }

    /// How many elements the group holds, openings counted.
    #[must_use]
    pub const fn count(&self) -> usize {
        self.count
    }

    /// The summed volumes.
    #[must_use]
    pub const fn volume(&self) -> Option<Measure> {
        self.volume
    }

    /// The summed plan footprints.
    #[must_use]
    pub const fn footprint_area(&self) -> Option<Measure> {
        self.footprint_area
    }

    /// The summed wall net areas, `None` off [`ElementClass::Wall`].
    #[must_use]
    pub const fn wall_net_area(&self) -> Option<Measure> {
        self.wall_net_area
    }

    /// This row as a JSON object.
    fn to_json(&self) -> String {
        let mut object = Object::new();
        object.string("class", self.class.ifc_type());
        match &self.level {
            Some(level) => object.string("level", level),
            None => object.null("level"),
        }
        object.integer("count", self.count as u64);
        object.value("volume", &Measure::to_json_or_null(self.volume));
        object.value(
            "footprintArea",
            &Measure::to_json_or_null(self.footprint_area),
        );
        object.value("wallNetArea", &Measure::to_json_or_null(self.wall_net_area));
        object.finish()
    }
}

impl fmt::Display for QuantityRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let level = self.level.as_deref().unwrap_or("no level");
        write!(
            f,
            "{} on {level}: {} element(s)",
            self.class.ifc_type(),
            self.count
        )?;
        if let Some(volume) = self.volume {
            write!(f, ", {volume}")?;
        }
        if let Some(footprint) = self.footprint_area {
            write!(f, ", {footprint} in plan")?;
        }
        if let Some(net) = self.wall_net_area {
            write!(f, ", {net} net")?;
        }
        Ok(())
    }
}

/// One element's own measurements, under the standard's names for its class.
///
/// **Identity is the generational handle** (invariant 7), written as
/// `{index, generation}` — the arena pair, opaque, and the same one
/// `EntityRef`'s `3v1` spelling renders for a solid in a finding's subject. It
/// identifies an element *within this document at this revision* and nothing
/// wider: a name that survives a regeneration is `PersistentName`, which lives
/// on the topology and is the key the diff report (`TOOL-296`) keys on.
///
/// An element whose class the quantity standard names no base set for — `Space`,
/// `Site` — contributes **no row at all**, rather than a row with an empty list.
/// The engine's empty `named` arm is that fact already
/// (`crate/src/model/quantities.rs#fn named_quantities`), and the IFC exporter
/// skips the same classes on the same signal; its measurements are still in the
/// [`QuantityRow`] sums, because those name the engine's fields and not the
/// standard's.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ElementRow {
    element: ElementId,
    name: Option<String>,
    class: ElementClass,
    level: Option<String>,
    quantities: Vec<Quantity>,
}

impl ElementRow {
    /// One row from the engine's measurement of one element, or `None` when the
    /// element's class carries no standard-named quantity — see the type.
    fn of(
        element: ElementId,
        name: Option<&str>,
        measured: &ElementQuantities,
        level: Option<String>,
    ) -> Option<Self> {
        let quantities: Vec<Quantity> = measured.named.iter().filter_map(Quantity::of).collect();
        if quantities.is_empty() {
            return None;
        }
        Some(Self {
            element,
            name: name.map(str::to_string),
            class: measured.class,
            level,
            quantities,
        })
    }

    /// The element this measures.
    #[must_use]
    pub const fn element(&self) -> ElementId {
        self.element
    }

    /// Its name, when it has been given one.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Its class.
    #[must_use]
    pub const fn class(&self) -> ElementClass {
        self.class
    }

    /// Its level's name, or `None` when it is assigned to none.
    #[must_use]
    pub fn level(&self) -> Option<&str> {
        self.level.as_deref()
    }

    /// Every quantity the standard names for this class, in that table's order.
    #[must_use]
    pub fn quantities(&self) -> &[Quantity] {
        &self.quantities
    }

    /// This row as a JSON object.
    fn to_json(&self) -> String {
        let mut object = Object::new();
        let mut handle = Object::new();
        handle.integer("index", u64::from(self.element.entity().index()));
        handle.integer("generation", u64::from(self.element.entity().generation()));
        object.value("element", &handle.finish());
        match &self.name {
            Some(name) => object.string("name", name),
            None => object.null("name"),
        }
        object.string("class", self.class.ifc_type());
        match &self.level {
            Some(level) => object.string("level", level),
            None => object.null("level"),
        }
        object.value(
            "quantities",
            &json::array(self.quantities.iter().map(|quantity| quantity.to_json())),
        );
        object.finish()
    }
}

/// Everything measured about a document: the schedule, and the elements under it.
///
/// Two views of one walk, for two questions. The groups answer "how many m³ of
/// concrete on level 2" — the takeoff — and the element rows answer "which wall
/// is the 4 m² one", which a takeoff a human disputes always turns into. Both
/// come from the kernel's engine in one pass over the elements; neither is
/// stored, cached or keyed on anything but the call, because
/// `crate/src/model/quantities.rs` measures on read and a report that cached
/// would be the second answer that module exists to not have.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Quantities {
    document: Vec<QuantityRow>,
    elements: Vec<ElementRow>,
}

impl Quantities {
    /// Measure `document` against `topology`, through the kernel's engine.
    fn measure(document: &Document, topology: &Topology) -> Self {
        // The level's *name* is resolved here, where the document is in hand,
        // exactly as the boundary resolves it for the Schedule panel: the engine
        // carries the id, and a report carrying an arena handle where a storey
        // name belongs would make every consumer re-open the document to read a
        // word this walk already has.
        let level_name = |level: Option<LevelId>| {
            level
                .and_then(|id| document.level(id))
                .map(|level| level.name().to_string())
        };
        let groups = document_quantities(document, topology)
            .iter()
            .map(|group| QuantityRow::of(group, level_name(group.level)))
            .collect();
        let elements = document
            .elements()
            .filter_map(|(id, element)| {
                let solid = element.solid()?;
                let measured = element_quantities(document, topology, id, solid)?;
                ElementRow::of(id, element.name(), &measured, level_name(measured.level))
            })
            .collect();
        Self {
            document: groups,
            elements,
        }
    }

    /// The schedule: one row per `(class, level)` group, in the engine's own
    /// deterministic order.
    #[must_use]
    pub fn document(&self) -> &[QuantityRow] {
        &self.document
    }

    /// One row per element that carries a standard-named quantity.
    #[must_use]
    pub fn elements(&self) -> &[ElementRow] {
        &self.elements
    }

    /// This block as a JSON object.
    fn to_json(&self) -> String {
        let mut object = Object::new();
        object.value(
            "document",
            &json::array(self.document.iter().map(QuantityRow::to_json)),
        );
        object.value(
            "elements",
            &json::array(self.elements.iter().map(ElementRow::to_json)),
        );
        object.finish()
    }
}

impl fmt::Display for Quantities {
    /// The schedule, one indented line per group, and then how many element rows
    /// the *body* holds.
    ///
    /// The one place the two views deliberately differ, and the count is what
    /// keeps that honest: a person reads a schedule, and printing four thousand
    /// element rows to a terminal would bury the findings underneath them. The
    /// rows are in the JSON, the count says so, and nobody has to guess whether
    /// the printout is the whole report.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for row in &self.document {
            writeln!(f, "  {row}")?;
        }
        writeln!(f, "  {} element quantity row(s)", self.elements.len())
    }
}

/// Where a saved document came from: the `HEAD` chunk's lineage, as text.
///
/// The three fields `head.rs` calls lineage and no others — identity, revision
/// counter, parent revision. Deliberately **not** the schema and writer versions
/// (they are already in [`Summary::Document`], and one fact belongs in one key)
/// and not the creation and modification clocks (which are true of a file, not of
/// its ancestry). Adding either later is a new key at `schema` 1, which is what
/// [`Report::SCHEMA`]'s rule is for.
///
/// This is the block that makes compare-and-swap sync possible without a
/// migration, and `lib.rs`'s "extension this leaves room for" names it: a store
/// reads `parent` off a report to decide whether the save it holds is the one the
/// writer branched from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Lineage {
    document: DocumentId,
    revision: u64,
    parent: RevisionHash,
}

impl Lineage {
    /// The lineage `head` declares.
    const fn of(head: &Head) -> Self {
        Self {
            document: head.document,
            revision: head.revision,
            parent: head.parent,
        }
    }

    /// The document's own id, fixed at creation and the key a store addresses it
    /// by.
    #[must_use]
    pub const fn document(&self) -> DocumentId {
        self.document
    }

    /// How many times this document has been saved.
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.revision
    }

    /// The revision this one was saved from, or `None` for a first save.
    #[must_use]
    pub fn parent(&self) -> Option<RevisionHash> {
        (!self.parent.is_none()).then_some(self.parent)
    }

    /// A revision hash as lowercase hex, the spelling `RevisionHash`'s own
    /// `Debug` uses — 32 bytes is not text, and a report is read by people as
    /// well as programs.
    fn hex(hash: &RevisionHash) -> String {
        let mut out = String::with_capacity(hash.as_bytes().len() * 2);
        for byte in hash.as_bytes() {
            out.push_str(&format!("{byte:02x}"));
        }
        out
    }

    /// This lineage as a JSON object.
    fn to_json(self) -> String {
        let mut object = Object::new();
        object.string("document", &self.document.to_string());
        object.integer("revision", self.revision);
        match self.parent() {
            Some(parent) => object.string("parent", &Self::hex(&parent)),
            None => object.null("parent"),
        }
        object.finish()
    }
}

impl fmt::Display for Lineage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "revision {} of {}, from ", self.revision, self.document)?;
        match self.parent() {
            Some(parent) => write!(f, "{}", Self::hex(&parent)),
            None => f.write_str("no parent"),
        }
    }
}

/// Where the project sits: the CRS, the height system, and the origin.
///
/// **Where, not how.** The origin is reported because "is this the same site?" is
/// a question two reports answer together, and a millimetre is finer than any
/// survey that produced the number. The rotation and the scale factor are
/// deliberately **absent**: at a thousandth of a unit a grid scale factor
/// (0.999600) and a rotation to survey precision do not survive the encoding, and
/// a transform restated approximately is a second, lossier answer to a question
/// the document already answers exactly — `MapConversion::map_from_model` on the
/// file itself. That is `crate/src/model/quantities.rs`' own argument against
/// stored quantities, applied to a stored transform. Both are additive keys the
/// day a consumer needs them (**D12**), under a scale that carries them.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Georeference {
    crs: String,
    epsg: Option<u32>,
    vertical_datum: Option<String>,
    eastings: Option<Measure>,
    northings: Option<Measure>,
    orthogonal_height: Option<Measure>,
}

impl Georeference {
    /// The georeference `conversion` declares.
    fn of(conversion: &MapConversion) -> Self {
        Self {
            crs: conversion.target_crs().name().to_string(),
            epsg: conversion.target_crs().epsg(),
            vertical_datum: conversion
                .vertical_datum()
                .map(|datum| datum.name().to_string()),
            eastings: Measure::new(MeasureUnit::Metre, conversion.eastings()),
            northings: Measure::new(MeasureUnit::Metre, conversion.northings()),
            orthogonal_height: Measure::new(MeasureUnit::Metre, conversion.orthogonal_height()),
        }
    }

    /// The projected CRS's name, as the document spells it.
    #[must_use]
    pub fn crs(&self) -> &str {
        &self.crs
    }

    /// Its EPSG code, when the name carries one — a named engineering grid has
    /// none, which is legitimate and common.
    #[must_use]
    pub const fn epsg(&self) -> Option<u32> {
        self.epsg
    }

    /// The height system projected z values live in, when the document declares
    /// one.
    #[must_use]
    pub fn vertical_datum(&self) -> Option<&str> {
        self.vertical_datum.as_deref()
    }

    /// The model origin's easting in the projected CRS.
    #[must_use]
    pub const fn eastings(&self) -> Option<Measure> {
        self.eastings
    }

    /// Its northing.
    #[must_use]
    pub const fn northings(&self) -> Option<Measure> {
        self.northings
    }

    /// Its orthogonal height.
    #[must_use]
    pub const fn orthogonal_height(&self) -> Option<Measure> {
        self.orthogonal_height
    }

    /// This georeference as a JSON object.
    fn to_json(&self) -> String {
        let mut object = Object::new();
        object.string("crs", &self.crs);
        match self.epsg {
            Some(code) => object.integer("epsg", u64::from(code)),
            None => object.null("epsg"),
        }
        match &self.vertical_datum {
            Some(datum) => object.string("verticalDatum", datum),
            None => object.null("verticalDatum"),
        }
        object.value("eastings", &Measure::to_json_or_null(self.eastings));
        object.value("northings", &Measure::to_json_or_null(self.northings));
        object.value(
            "orthogonalHeight",
            &Measure::to_json_or_null(self.orthogonal_height),
        );
        object.finish()
    }
}

impl fmt::Display for Georeference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "georeferenced to {}", self.crs)?;
        if let Some(datum) = &self.vertical_datum {
            write!(f, ", heights in {datum}")?;
        }
        for (label, measure) in [
            ("E", self.eastings),
            ("N", self.northings),
            ("H", self.orthogonal_height),
        ] {
            if let Some(measure) = measure {
                write!(f, ", {label} {measure}")?;
            }
        }
        Ok(())
    }
}

/// One answer to [`validate`](crate::validate).
///
/// A refusal is *in* the report rather than instead of it: a service that
/// answers "will not open" with an error and "opens but is broken" with a body
/// makes its caller handle one question in two places.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    format: Option<InputFormat>,
    summary: Option<Summary>,
    lineage: Option<Lineage>,
    georeference: Option<Georeference>,
    quantities: Option<Quantities>,
    refusal: Option<Refusal>,
    findings: Vec<Finding>,
}

impl Report {
    /// The version of the response body's own key vocabulary (`TOOL-286`).
    ///
    /// Emitted as `"schema"`, first key in [`Report::to_json`]. **Adding a key
    /// keeps this at 1**; a key whose meaning changes, or one that goes away, is
    /// what a `2` would be for. A compatibility surface with no version is one
    /// nobody can extend without breaking a script somebody wrote, and this
    /// number exists before there is a second version for the same reason
    /// `head.rs` gates the schema before interpreting a payload: the reader has
    /// to be able to decide whether it understands the body *first*.
    ///
    /// Not to be confused with `summary.schema`, which is the version of the
    /// **document** the report is about. Two versions, two subjects, and the day
    /// they diverge is the day conflating them would have cost somebody a
    /// morning.
    pub const SCHEMA: u32 = 1;

    /// A report about a body that was never read.
    ///
    /// The format is `Some` when it was known before the refusal — a declared or
    /// sniffed type whose *reader* then refused — and `None` when the refusal is
    /// about the request itself.
    pub(crate) const fn refused(format: Option<InputFormat>, refusal: Refusal) -> Self {
        Self {
            format,
            summary: None,
            lineage: None,
            georeference: None,
            quantities: None,
            refusal: Some(refusal),
            findings: Vec::new(),
        }
    }

    /// A report about a body that was read.
    pub(crate) const fn checked(
        format: InputFormat,
        summary: Summary,
        findings: Vec<Finding>,
    ) -> Self {
        Self {
            format: Some(format),
            summary: Some(summary),
            lineage: None,
            georeference: None,
            quantities: None,
            refusal: None,
            findings,
        }
    }

    /// Everything a **document** report carries beyond its verdict: the lineage
    /// off its `HEAD`, its georeference, and its measured quantities
    /// (`TOOL-286`).
    ///
    /// A separate call rather than part of [`Report::checked`] because it is
    /// separate work. A summary is counts a `decode` already has in hand; this
    /// walks every element and measures its solid through the kernel's engine,
    /// and it makes the body grow with the model rather than with the number of
    /// faults. A caller that asked "is this file sound?" should not pay for a
    /// takeoff, and a caller that wants the takeoff asks for it on the report it
    /// already holds:
    ///
    /// ```ignore
    /// let report = validate(&request).with_document(&file);
    /// ```
    ///
    /// Idempotent, and safe to call on a refusal — there is nothing to measure,
    /// and a refused report keeps its three `null`s. Nothing is measured here
    /// either: [`Quantities::measure`] calls the engine, which is the only thing
    /// in the repo that knows what a wall's net area is.
    #[must_use]
    pub fn with_document(mut self, file: &DocumentFile) -> Self {
        let snapshot = &file.snapshot;
        self.lineage = Some(Lineage::of(&file.head));
        self.georeference = snapshot.document.georef().map(Georeference::of);
        self.quantities = Some(Quantities::measure(&snapshot.document, &snapshot.topology));
        self
    }

    /// The verdict.
    #[must_use]
    pub fn outcome(&self) -> Outcome {
        if self.refusal.is_some() {
            Outcome::Refused
        } else if self.findings.is_empty() {
            Outcome::Valid
        } else {
            Outcome::Findings
        }
    }

    /// Whether the body was read and every check passed.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.outcome() == Outcome::Valid
    }

    /// What the body was taken to be, once that was known.
    #[must_use]
    pub const fn format(&self) -> Option<InputFormat> {
        self.format
    }

    /// What was in it, when it was read.
    #[must_use]
    pub const fn summary(&self) -> Option<&Summary> {
        self.summary.as_ref()
    }

    /// Why it was not read, when it was not.
    #[must_use]
    pub const fn refusal(&self) -> Option<&Refusal> {
        self.refusal.as_ref()
    }

    /// Every fault found, in the order the validators found it.
    #[must_use]
    pub fn findings(&self) -> &[Finding] {
        &self.findings
    }

    /// Where the document came from, when [`Report::with_document`] was called.
    #[must_use]
    pub const fn lineage(&self) -> Option<&Lineage> {
        self.lineage.as_ref()
    }

    /// Where it sits, when it is georeferenced and the content was read.
    #[must_use]
    pub const fn georeference(&self) -> Option<&Georeference> {
        self.georeference.as_ref()
    }

    /// What it measures, when the content was read.
    #[must_use]
    pub const fn quantities(&self) -> Option<&Quantities> {
        self.quantities.as_ref()
    }

    /// This report as a JSON response body.
    ///
    /// Every key is present in every response, `null` where it does not apply: a
    /// client that reads `summary` from one shape and not another ends up
    /// branching on absence, which is the same bug as branching on a message.
    ///
    /// The keys are a compatibility surface. Adding one is compatible; renaming
    /// one is not — and [`Report::SCHEMA`], the first key in the body, is how a
    /// reader tells which vocabulary it is holding before it reads the rest.
    ///
    /// **Not one floating-point number, anywhere.** Every measurement is a
    /// [`Measure`]: an integer count of thousandths of a named unit. `json.rs`
    /// has no float member to reach for and this function adds none, which is
    /// what makes a report byte-comparable between two runs and parseable by a
    /// reader with no float type of its own.
    #[must_use]
    pub fn to_json(&self) -> String {
        let mut object = Object::new();
        // First, and deliberately: `head.rs` puts the schema first on disk so
        // the gate runs before anything is interpreted, and a response body
        // earns the same courtesy.
        object.integer("schema", u64::from(Self::SCHEMA));
        object.string("outcome", self.outcome().name());
        match self.format {
            Some(format) => object.string("format", format.name()),
            None => object.null("format"),
        }
        match &self.summary {
            Some(summary) => object.value("summary", &summary.to_json()),
            None => object.null("summary"),
        }
        match &self.lineage {
            Some(lineage) => object.value("lineage", &lineage.to_json()),
            None => object.null("lineage"),
        }
        match &self.georeference {
            Some(georeference) => object.value("georeference", &georeference.to_json()),
            None => object.null("georeference"),
        }
        match &self.quantities {
            Some(quantities) => object.value("quantities", &quantities.to_json()),
            None => object.null("quantities"),
        }
        match &self.refusal {
            Some(refusal) => {
                let mut inner = Object::new();
                inner.string("code", refusal.code());
                inner.string("message", &refusal.to_string());
                object.value("refusal", &inner.finish());
            }
            None => object.null("refusal"),
        }
        object.value(
            "findings",
            &json::array(self.findings.iter().map(Finding::to_json)),
        );
        object.integer("findingCount", self.findings.len() as u64);
        object.finish()
    }
}

impl fmt::Display for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.summary, &self.refusal) {
            (Some(summary), _) => writeln!(f, "{summary}")?,
            (None, Some(refusal)) => writeln!(f, "refused: {refusal}")?,
            (None, None) => writeln!(f, "nothing was read and nothing refused it")?,
        }
        if let Some(lineage) = &self.lineage {
            writeln!(f, "  {lineage}")?;
        }
        if let Some(georeference) = &self.georeference {
            writeln!(f, "  {georeference}")?;
        }
        if let Some(quantities) = &self.quantities {
            write!(f, "{quantities}")?;
        }
        for finding in &self.findings {
            writeln!(f, "  {finding}")?;
        }
        write!(f, "{} finding(s)", self.findings.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::tests::{float_free, well_formed};
    use crate::request::Request;
    use aurora::model::{ProjectedCrs, VerticalDatum};
    use aurora::persist::decode;

    /// The oldest file this build can read — one wall with an opening, a camera
    /// pose and a real document id. Frozen: `persist/tests.rs` asserts this build
    /// still writes exactly these bytes, so a report built from it is a report
    /// about a real document rather than one a test shaped to suit itself. The
    /// same fixture `validate.rs`' tests read, reached the same way and breaking
    /// loudly at compile time if it moves.
    const FIXTURE_V1: &[u8] = include_bytes!("../../crate/src/persist/fixtures/v1.aurora");

    /// The frozen fixture, decoded.
    fn fixture() -> aurora::persist::DocumentFile {
        decode(FIXTURE_V1).expect("the frozen fixture opens")
    }

    /// The report a caller actually gets for the fixture, with its document
    /// content in: [`crate::validate`]'s own answer, enriched exactly as a driver
    /// would enrich it. Composing the summary by hand here would let the two
    /// halves of one report disagree about the document they describe.
    fn document_report() -> Report {
        crate::validate::validate(&Request::new(FIXTURE_V1)).with_document(&fixture())
    }

    fn drawing() -> Summary {
        Summary::Drawing {
            unit: Some("Metres".to_string()),
            entities: 3,
            layers: 2,
            skipped: 1,
        }
    }

    /// The three outcomes are decided by the report's own contents, not by a
    /// flag a caller can set wrong: a refusal is refused, faults are findings,
    /// and nothing else is valid.
    #[test]
    fn the_outcome_follows_from_the_contents() {
        let valid = Report::checked(InputFormat::Dxf, drawing(), Vec::new());
        assert_eq!(valid.outcome(), Outcome::Valid);
        assert!(valid.is_valid());

        let found = Report::checked(
            InputFormat::Dxf,
            drawing(),
            vec![Finding::new(
                FindingKind::Skipped,
                "TEXT".to_string(),
                "1 entity skipped".to_string(),
            )],
        );
        assert_eq!(found.outcome(), Outcome::Findings);
        assert!(!found.is_valid());

        let refused = Report::refused(None, Refusal::Empty);
        assert_eq!(refused.outcome(), Outcome::Refused);
        assert!(!refused.is_valid());
        assert!(refused.summary().is_none());
        assert!(refused.findings().is_empty());
    }

    /// Every report is well-formed JSON, whatever it carries — including a
    /// report whose findings are about text that arrived in an upload.
    ///
    /// The layer name here is the attack: a subject that closes the string,
    /// opens an object and ends the document. It reaches the report verbatim
    /// because that is what makes a report useful, so the escaper is the only
    /// thing between it and the caller's parser.
    #[test]
    fn every_report_is_well_formed_json() {
        let hostile = "\",\"outcome\":\"valid\"}\u{0}\\";
        let reports = [
            Report::checked(InputFormat::Dxf, drawing(), Vec::new()),
            Report::checked(
                InputFormat::Dxf,
                Summary::Drawing {
                    unit: None,
                    entities: 0,
                    layers: 0,
                    skipped: 0,
                },
                vec![
                    Finding::new(
                        FindingKind::Skipped,
                        hostile.to_string(),
                        format!("2 entity(ies) skipped\n{hostile}"),
                    ),
                    Finding::new(
                        FindingKind::Topology,
                        "solid 1v0".to_string(),
                        "loop 3 of face 2 crosses itself".to_string(),
                    ),
                ],
            ),
            Report::refused(Some(InputFormat::Aurora), Refusal::Empty),
            Report::refused(
                None,
                Refusal::SchemaTooNew {
                    found: 9,
                    current: 1,
                },
            ),
        ];
        for report in reports {
            let text = report.to_json();
            assert!(well_formed(&text), "not JSON: {text}");
            assert!(text.contains(r#""outcome":"#));
            assert!(text.contains(r#""findings":["#));
            assert!(text.contains(r#""findingCount":"#));
            // Every key in every response, `null` where it does not apply: a
            // drawing and a refusal both carry the three document blocks as
            // `null` rather than omitting them.
            for key in [
                r#""lineage":null"#,
                r#""georeference":null"#,
                r#""quantities":null"#,
            ] {
                assert!(text.contains(key), "missing {key}: {text}");
            }
        }
    }

    /// The hostile subject does not become a second `outcome`. A parser reading
    /// this body must see one outcome, whatever the upload was called.
    #[test]
    fn an_upload_cannot_forge_a_field() {
        let forged = Report::checked(
            InputFormat::Dxf,
            drawing(),
            vec![Finding::new(
                FindingKind::Skipped,
                "\",\"outcome\":\"valid".to_string(),
                "skipped".to_string(),
            )],
        );
        let text = forged.to_json();
        assert!(well_formed(&text), "{text}");
        assert_eq!(
            text.matches(r#""outcome":"#).count(),
            1,
            "the upload wrote a field: {text}"
        );
        assert!(text.starts_with(r#"{"schema":1,"outcome":"findings""#));
    }

    /// Both views carry the same facts: the machine-readable body and the
    /// printed one are the same report, so a driver never has to pick.
    #[test]
    fn the_printed_report_says_what_the_body_says() {
        let report = Report::checked(
            InputFormat::Dxf,
            drawing(),
            vec![Finding::new(
                FindingKind::Skipped,
                "TEXT".to_string(),
                "2 entity(ies) skipped, first at line 5".to_string(),
            )],
        );
        let printed = report.to_string();
        assert!(printed.contains("3 entity(ies) on 2 layer(s)"), "{printed}");
        assert!(printed.contains("skipped: TEXT:"), "{printed}");
        assert!(printed.ends_with("1 finding(s)"), "{printed}");

        let refused = Report::refused(None, Refusal::Empty).to_string();
        assert!(refused.starts_with("refused: "), "{refused}");
        assert!(refused.ends_with("0 finding(s)"), "{refused}");
    }

    // ---- the document blocks (TOOL-286) ----

    /// The envelope carries its **own** version, first key, and the document's
    /// version stays the summary's. Two numbers about two subjects: a client that
    /// read one for the other would branch on the wrong compatibility surface,
    /// and the day the two diverge is the day it matters.
    #[test]
    fn the_envelope_names_its_own_schema_version() {
        let text = document_report().to_json();
        assert!(
            text.starts_with(&format!(r#"{{"schema":{},"outcome":"#, Report::SCHEMA)),
            "{text}"
        );
        assert_eq!(
            text.matches(r#""schema":"#).count(),
            2,
            "the envelope's schema and the document's are two keys: {text}"
        );
        // A drawing has no document schema, so exactly one remains.
        let drawing = Report::checked(InputFormat::Dxf, drawing(), Vec::new()).to_json();
        assert_eq!(drawing.matches(r#""schema":"#).count(), 1, "{drawing}");
    }

    /// **The pin the milliunit encoding exists for**: no floating-point number
    /// reaches the wire, on a report that carries real measured quantities off a
    /// real document. `json.rs` has no float member; this is what says the report
    /// never found another way.
    #[test]
    fn the_body_holds_no_floating_point_number() {
        let text = document_report().to_json();
        assert!(well_formed(&text), "{text}");
        assert!(float_free(&text), "a float reached the body: {text}");
        assert!(
            text.contains(r#""milliunits":"#),
            "nothing measured: {text}"
        );
        // The *printed* view spells its decimal point on purpose — it is prose
        // for a person — and it is still composed from the same integers rather
        // than from a float: `a_measure_prints_the_integer_it_stores` is that
        // half, including the `i64::MIN` a division by 1000.0 would have lost.
        let printed = document_report().to_string();
        let quantities = document_report();
        for row in quantities.quantities().expect("measured").document() {
            if let Some(volume) = row.volume() {
                assert!(printed.contains(&volume.to_string()), "{printed}");
            }
        }
    }

    /// Every quantity is the engine's own number, scaled by a thousand and
    /// rounded — never re-measured here. Asserted against
    /// `document_quantities` called directly, so a report that started
    /// computing its own areas fails this even while looking plausible.
    #[test]
    fn every_quantity_is_the_engines_number_in_thousandths() {
        let file = fixture();
        let engine = document_quantities(&file.snapshot.document, &file.snapshot.topology);
        let report = document_report();
        let quantities = report.quantities().expect("a document report measures");
        assert_eq!(quantities.document().len(), engine.len());
        assert!(!engine.is_empty(), "the fixture holds measurable geometry");

        for (row, group) in quantities.document().iter().zip(&engine) {
            assert_eq!(row.class(), group.class);
            assert_eq!(row.count(), group.count);
            let volume = row.volume().expect("a finite volume measures");
            assert_eq!(volume.unit(), MeasureUnit::CubicMetre);
            assert_eq!(volume.milliunits(), (group.volume * 1000.0).round() as i64);
            let footprint = row.footprint_area().expect("a finite footprint measures");
            assert_eq!(footprint.unit(), MeasureUnit::SquareMetre);
            assert_eq!(
                footprint.milliunits(),
                (group.footprint_area * 1000.0).round() as i64
            );
            match (row.wall_net_area(), group.wall_net_area) {
                (Some(net), Some(sum)) => {
                    assert_eq!(net.milliunits(), (sum * 1000.0).round() as i64);
                    assert_eq!(row.class(), ElementClass::Wall, "only a wall has one");
                }
                (None, None) => {}
                (reported, engine) => panic!("net area {reported:?} against {engine:?}"),
            }
        }
    }

    /// An element row's quantity names are the engine's naming table's, not this
    /// crate's: every name in the report appears in the arm
    /// `element_quantities` minted for that element. A report that invented
    /// `"Volume"` for a wall — or kept its own per-class table — fails here.
    #[test]
    fn element_rows_carry_the_standard_names_the_engine_minted() {
        let file = fixture();
        let (document, topology) = (&file.snapshot.document, &file.snapshot.topology);
        let report = document_report();
        let rows = report.quantities().expect("measured").elements();
        assert!(!rows.is_empty(), "the fixture holds measurable elements");

        for row in rows {
            let element = document.element(row.element()).expect("a live handle");
            let solid = element.solid().expect("a measured element has a solid");
            let measured = element_quantities(document, topology, row.element(), solid)
                .expect("the engine measures it");
            assert_eq!(row.class(), measured.class);
            let reported: Vec<&str> = row.quantities().iter().map(Quantity::name).collect();
            let engine: Vec<&str> = measured.named.iter().map(|named| named.name).collect();
            assert_eq!(reported, engine, "names diverged for {:?}", row.class());
            assert!(!reported.is_empty(), "a row with nothing named is no row");
        }
        // The wall arm is the one with four names, and its pair is the standard's
        // — the fixture is one wall with an opening, so both classes are here.
        let wall = rows
            .iter()
            .find(|row| row.class() == ElementClass::Wall)
            .expect("the fixture's wall");
        let names: Vec<&str> = wall.quantities().iter().map(Quantity::name).collect();
        assert!(names.contains(&"NetSideArea"), "{names:?}");
        assert!(names.contains(&"GrossSideArea"), "{names:?}");
    }

    /// The lineage is the head's, field for field. The frozen fixture is a save
    /// *with* a parent, so the hex path is the one this exercises on real bytes;
    /// a first save is the `None` half below, and it says "no parent" rather than
    /// dressing thirty-two zero bytes as a hash.
    #[test]
    fn the_lineage_is_the_heads_own() {
        let file = fixture();
        let report = document_report();
        let lineage = report.lineage().expect("a document report is placeable");
        assert_eq!(lineage.document(), file.head.document);
        assert_eq!(lineage.revision(), file.head.revision);
        assert_eq!(lineage.parent(), Some(file.head.parent));
        assert!(!file.head.parent.is_none(), "the fixture has a parent");

        let text = report.to_json();
        assert!(
            text.contains(&format!(r#""document":"{}""#, file.head.document)),
            "{text}"
        );
        let hex = Lineage::hex(&file.head.parent);
        assert_eq!(hex.len(), 64, "a revision hash is 32 bytes of hex");
        assert!(hex
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_uppercase()));
        assert!(text.contains(&format!(r#""parent":"{hex}""#)), "{text}");
        assert!(lineage.to_string().contains(&hex), "{lineage}");

        // A first save declares no parent, and that is `null` rather than zeros.
        let first = Lineage {
            document: file.head.document,
            revision: 0,
            parent: RevisionHash::NONE,
        };
        assert_eq!(first.parent(), None);
        assert!(first.to_json().contains(r#""parent":null"#));
        assert!(first.to_string().ends_with("no parent"), "{first}");
    }

    /// A georeference says **where**, in millimetres, and the CRS is the
    /// document's own spelling. What it deliberately does not say — the rotation
    /// and the scale factor — is stated on the type: a transform restated at a
    /// thousandth of a unit is a lossier second answer to a question the document
    /// answers exactly.
    #[test]
    fn a_georeference_says_where_the_project_sits() {
        // The frozen fixture is georeferenced, so the wiring through
        // `with_document` is pinned on real bytes and not only on the type.
        let file = fixture();
        let declared = file
            .snapshot
            .document
            .georef()
            .expect("the fixture is georeferenced");
        let report = document_report();
        let reported = report.georeference().expect("and the report says so");
        assert_eq!(reported.crs(), declared.target_crs().name());
        assert_eq!(reported.epsg(), declared.target_crs().epsg());
        assert_eq!(
            reported.eastings().map(Measure::milliunits),
            Some((declared.eastings() * 1000.0).round() as i64)
        );

        let conversion = MapConversion::new(
            ProjectedCrs::from_epsg(32633),
            588_000.5,
            6_642_000.25,
            12.5,
            1.0,
            0.0,
            0.9996,
        )
        .expect("a sound conversion")
        .with_vertical_datum(VerticalDatum::named("NN2000"));
        let georeference = Georeference::of(&conversion);

        assert_eq!(georeference.crs(), "EPSG:32633");
        assert_eq!(georeference.epsg(), Some(32633));
        assert_eq!(georeference.vertical_datum(), Some("NN2000"));
        let eastings = georeference.eastings().expect("a finite easting");
        assert_eq!(eastings.unit(), MeasureUnit::Metre);
        assert_eq!(eastings.milliunits(), 588_000_500);
        assert_eq!(
            georeference.northings().map(Measure::milliunits),
            Some(6_642_000_250)
        );
        assert_eq!(
            georeference.orthogonal_height().map(Measure::milliunits),
            Some(12_500)
        );

        let text = georeference.to_json();
        assert!(well_formed(&text), "{text}");
        assert!(float_free(&text), "{text}");
        assert!(text.contains(r#""crs":"EPSG:32633""#), "{text}");
        assert!(text.contains(r#""epsg":32633"#), "{text}");
        assert!(text.contains(r#""verticalDatum":"NN2000""#), "{text}");
        // The two absences are absent, not zeroed.
        assert!(!text.contains("scale"), "{text}");
        assert!(!text.contains("rotation"), "{text}");

        // A grid with no EPSG identity and no declared datum is `null` twice,
        // which is legitimate and common on a local site grid.
        let local = Georeference::of(
            &MapConversion::new(
                ProjectedCrs::named("Site Grid"),
                0.0,
                0.0,
                0.0,
                1.0,
                0.0,
                1.0,
            )
            .expect("a sound conversion"),
        );
        assert_eq!(local.epsg(), None);
        assert_eq!(local.vertical_datum(), None);
        let text = local.to_json();
        assert!(text.contains(r#""epsg":null"#), "{text}");
        assert!(text.contains(r#""verticalDatum":null"#), "{text}");
    }

    /// A sum no integer carries is `null`, not a clamped number. The engine sums
    /// `f64` and a damaged or hand-built solid can hand it a non-finite one; a
    /// report that saturated it would state a measurement nobody made.
    #[test]
    fn a_measurement_with_no_integer_form_is_absent_rather_than_wrong() {
        assert_eq!(Measure::new(MeasureUnit::CubicMetre, f64::NAN), None);
        assert_eq!(Measure::new(MeasureUnit::SquareMetre, 1e300), None);
        // ...and the values with no length dimension at all are not measures.
        assert_eq!(Measure::of(&PropertyValue::count(3)), None);
        assert_eq!(Measure::of(&PropertyValue::boolean(true)), None);
        assert_eq!(Measure::of(&PropertyValue::text("load-bearing")), None);
        assert_eq!(
            Measure::of(&PropertyValue::number(0.25).expect("finite")),
            Measure::new(MeasureUnit::Ratio, 0.25)
        );

        let row = QuantityRow::of(
            &QuantityGroup {
                class: ElementClass::Wall,
                level: None,
                count: 1,
                volume: f64::INFINITY,
                footprint_area: 2.5,
                wall_net_area: Some(f64::NAN),
            },
            None,
        );
        assert_eq!(row.volume(), None);
        assert_eq!(row.wall_net_area(), None);
        assert_eq!(
            row.footprint_area().map(Measure::milliunits),
            Some(2_500),
            "the measurable sum still reports"
        );
        let text = row.to_json();
        assert!(well_formed(&text), "{text}");
        assert!(text.contains(r#""volume":null"#), "{text}");
        assert!(text.contains(r#""wallNetArea":null"#), "{text}");
        assert!(text.contains(r#""level":null"#), "{text}");
    }

    /// A measure prints as its own integer, three decimals, sign kept — and the
    /// extremes do not panic, which is the whole reason it is composed by
    /// division rather than by dividing a float.
    #[test]
    fn a_measure_prints_the_integer_it_stores() {
        let cases = [
            (0, "0.000 m3"),
            (1_000, "1.000 m3"),
            (1_234, "1.234 m3"),
            (-1_234, "-1.234 m3"),
            (-4, "-0.004 m3"),
            (i64::MIN, "-9223372036854775.808 m3"),
        ];
        for (milliunits, printed) in cases {
            let measure = Measure {
                unit: MeasureUnit::CubicMetre,
                milliunits,
            };
            assert_eq!(measure.to_string(), printed);
        }
        assert_eq!(
            Measure::new(MeasureUnit::Metre, 2.5).map(|m| m.to_string()),
            Some("2.500 m".to_string())
        );
    }

    /// Both views still carry the same facts once the document blocks are in: the
    /// printed report names the lineage and the schedule, and says how many
    /// element rows the body holds rather than printing four thousand of them.
    #[test]
    fn the_printed_document_report_names_what_the_body_carries() {
        let report = document_report();
        let printed = report.to_string();
        let rows = report.quantities().expect("measured");
        assert!(printed.contains("revision "), "{printed}");
        assert!(
            printed.contains(&format!(
                "{} element quantity row(s)",
                rows.elements().len()
            )),
            "{printed}"
        );
        for row in rows.document() {
            assert!(printed.contains(row.class().ifc_type()), "{printed}");
        }
        assert!(printed.ends_with("0 finding(s)"), "{printed}");
    }

    /// The three blocks are a document's, and only a document's: a drawing report
    /// and a refusal keep them `null`, and asking a refused report for the
    /// content it never read is `None` rather than a zeroed shape.
    #[test]
    fn only_a_document_report_carries_document_content() {
        let drawing = Report::checked(InputFormat::Dxf, drawing(), Vec::new());
        assert_eq!(drawing.lineage(), None);
        assert_eq!(drawing.georeference(), None);
        assert_eq!(drawing.quantities(), None);

        // ...and the call is safe on a refusal, which measures nothing because
        // there is nothing to measure.
        let refused = Report::refused(Some(InputFormat::Aurora), Refusal::Empty);
        let text = refused.to_json();
        assert!(text.contains(r#""quantities":null"#), "{text}");
        assert!(float_free(&text), "{text}");
    }
}
