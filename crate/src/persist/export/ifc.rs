//! IFC4 (Reference View) export — the BIM tier's flagship (task `F6`,
//! PERSISTENCE.md §6.3, P7).
//!
//! The model has paid the IFC alignment cost since Phase 0, and this file
//! collects the dividend as a **transcription, not a design**: every mapping it
//! applies is pinned in the model next to the type it maps —
//! [`ElementClass::ifc_type`] for entities,
//! [`RelationKind::ifc_type`](crate::model::RelationKind::ifc_type) for
//! relationships, [`MapConversion`](crate::model::MapConversion) field-for-field
//! for georeferencing, storage-always-metres for the SI units block. What this
//! file adds is only what IFC requires beyond the model's own vocabulary:
//!
//! - **Spatial structure.** `IfcProject → IfcSite → IfcBuilding →
//!   IfcBuildingStorey` with the aggregation and containment relations. Site
//!   and building are synthesized (one each) until the model grows them; a
//!   storey is a [`Level`](crate::model::Level), and an element attaches to its
//!   level's storey. A level-less element attaches to the building — except an
//!   `IfcSpace`, which the schema aggregates into a storey or the **site**
//!   (IfcSpace's "Spatial Decomposition" concept names site, storey and space
//!   as the permitted parents; the building is not one), and a hosted opening,
//!   which participates through `IfcRelVoidsElement` alone, the IFC convention
//!   for voids.
//! - **Geometry.** Faces are exact planar polygons, so the body is an
//!   `IfcPolygonalFaceSet` in f64 **model coordinates** — no triangulation, no
//!   f32, voids included as extra closed shells in the same face set so a
//!   divergence-theorem volume over the file equals the kernel's
//!   [`solid_volume`](crate::kernel::topo::Topology::solid_volume). Winding
//!   follows the schema's note on `IfcPolygonalFaceSet`: outer loops
//!   counter-clockwise seen from outside, inner loops opposite — which is the
//!   topology's own storage convention with the face's sense applied, exactly
//!   as `plan.rs` derives it.
//! - **Placement.** Every element gets an `IfcLocalPlacement` **relative to its
//!   storey** (site placement at the world origin, storey placement at `(0, 0,
//!   elevation)`), and the relative frame subtracts the storey's elevation so
//!   the composed absolute placement is exactly the element's own
//!   [`Placement`](crate::model::element::Placement) — identity today — and the
//!   face set's model coordinates land where the model says.
//! - **Colour.** An element's
//!   [`color_override`](crate::model::Element::color_override) styles its body
//!   through IFC's minimal appearance chain — `IfcStyledItem` on the
//!   representation item → `IfcSurfaceStyle` → `IfcSurfaceStyleRendering` —
//!   with one style per **distinct** colour, which is `F4a`'s shape for glTF's
//!   materials and holds for the same reasons. Three rules carry the
//!   correctness. IFC states **transparency** where the model stores coverage,
//!   so the alpha is written as `1 − alpha`, and omitted entirely when the
//!   colour is opaque — `$` is the one spelling no reader can invert.
//!   `IfcColourRgb` carries plain 0..1 reals and the schema mandates **no
//!   transfer function**, unlike glTF, whose spec makes `baseColorFactor`
//!   linear: the bytes here divide by 255 and are *not* linearised, so the
//!   sRGB decode stays the two copies `F4d` is about rather than three. And an
//!   element with no override gets **no style entity at all** — viewer-default
//!   appearance is a different statement from "painted the default colour"
//!   (D51) — so an uncoloured document's bytes are exactly what they were
//!   before styles existed.
//! - **Layers.** One `IfcPresentationLayerAssignment` per level or per class,
//!   grouping the face sets (TOOL-227): the consultant's filter axis, which is
//!   what the brief's "two walls of different construction are byte-identical
//!   except colour" measurement came down to. The grouping follows the same
//!   [`LayerPolicy`] the DXF plan consumes and the names come from the same
//!   rule (`dxf.rs`'s [`layer_base`]), so a layer in one export covers the
//!   same elements in the other. The assignment groups the **face set**, the
//!   representation item IFC4's `AssignedItems` admits — a body-less element
//!   is assigned to nothing, the style mint's orphan rule.
//! - **Quantities.** One `IfcElementQuantity` per armed element, the
//!   IFC4 quantity channel a consultant's takeoff reads (TOOL-268, per-class
//!   names TOOL-287): the class's `Qto_<Class>BaseQuantities` set, populated
//!   from [`element_quantities`](crate::model::element_quantities) — the
//!   schedule panel's own engine, measured-on-read off the live solid, never
//!   re-derived here, so the file and the panel cannot disagree by
//!   construction. The quantity NAMES are the engine's too: its per-class
//!   arm aliases each measurement under the word buildingSMART's table calls
//!   it (a slab's plan extent is `NetArea`, a column's `CrossSectionArea`, a
//!   door's lining `Area`/`Height`/`Width`/`Perimeter`), so this arm writes
//!   what it is handed and holds no mapping of its own. A class the standard
//!   names no base set for (`Space`, `Site`) mints an empty arm and exports
//!   none rather than a wrong one.
//!
//!   `IfcSurfaceStyleRendering` rather than its supertype
//!   `IfcSurfaceStyleShading`, which in IFC4 carries the same two facts:
//!   a consumer keyed on the supertype accepts either, one keyed on the
//!   subtype accepts only this, so the subtype is the strictly wider read for
//!   the price of seven `$`s and a `ReflectanceMethod` the model has no
//!   opinion about (`.NOTDEFINED.`, the enumeration's own word for it).
//!   `IfcPresentationStyleAssignment` is deprecated in IFC4 and is not
//!   written: `IfcStyledItem.Styles` takes the style directly.
//! - **GlobalIds** derive deterministically from the document's
//!   [`DocumentId`] plus entity identity, so they are **stable across exports
//!   of the same document** — consumers diff successive IFC drops by GlobalId,
//!   and §4.3.5's arena-slot stability across save/load extends the promise
//!   across sessions. An imported element will keep the GUID it arrived with;
//!   that field appears with import work, not before (**D12**: named, not
//!   built).
//!
//! Three more D12 rooms are named rather than built: the parametric
//! `IfcExtrudedAreaSolid` body is the D25 dividend for *Derived* elements,
//! later and additive; a curved solid edge — impossible today, because
//! `extrude` rejects arc profiles and the Circle tool chords before extruding
//! (D17) — is refused as [`ExportError::CurvedEdge`] rather than silently
//! chorded, becoming chording under the shared
//! [`ChordBudget`](crate::kernel::tess::ChordBudget) when curved carriers land;
//! and Phase 7's layered appearance resolves **through** the styled-item attach
//! point above, so a colour that later comes from a layer or a material rather
//! than the element's own override changes what [`Styles`] is asked for, not
//! where the answer is hung.
//!
//! What this is **not**: no IFC2x3 (P7 — a second, lossy schema, built only
//! when a real consumer is named), no `.ifczip`, no owner history (IFC4 makes
//! it optional, and inventing an author or a clock would break §9's
//! byte-for-byte determinism).

use std::collections::{BTreeMap, BTreeSet};

use glam::DVec3;

use super::super::head::DocumentId;
use super::dxf::{layer_base, layer_key, symbol_name, LayerKey, LayerPolicy, UNNAMED_LEVEL};
use super::spf::{Spf, SpfId, Value};
use super::ExportError;
use crate::command::history::Snapshot;
use crate::kernel::topo::id::EntityId;
use crate::kernel::topo::{Curve, LoopId, SolidId, Topology, VertexId};
use crate::model::{element_quantities, Document, ElementClass, ElementId, RelationKind};

/// GUID derivation namespaces, one per entity family, so two IFC entities keyed
/// by the same arena id (an element and its property set, say) can never
/// collide by construction of the inputs alone.
mod tag {
    pub const PROJECT: u8 = 1;
    pub const SITE: u8 = 2;
    pub const BUILDING: u8 = 3;
    pub const STOREY: u8 = 4;
    pub const ELEMENT: u8 = 5;
    pub const PROPERTY_SET: u8 = 6;
    pub const REL_DEFINES: u8 = 7;
    pub const AGG_PROJECT: u8 = 8;
    pub const AGG_SITE: u8 = 9;
    pub const AGG_BUILDING: u8 = 10;
    pub const AGG_STOREY_SPACES: u8 = 11;
    pub const AGG_SITE_SPACES: u8 = 12;
    pub const CONTAINED_STOREY: u8 = 13;
    pub const CONTAINED_BUILDING: u8 = 14;
    pub const REL_VOIDS: u8 = 15;
    pub const AGG_SITE_ELEMENTS: u8 = 16;
    pub const REL_FILLS: u8 = 17;
    pub const QUANTITY_SET: u8 = 18;
    pub const REL_DEFINES_QTO: u8 = 19;
}

/// Export the whole document as an IFC4 (Reference View) STEP Part 21 text.
///
/// Pure and deterministic: the same snapshot under the same [`DocumentId`]
/// renders identical bytes, and every GlobalId in the file is a function of
/// that id plus the entity's arena identity — which survives a save/load
/// round-trip unchanged (§4.3.5), so the ids are stable across sessions too.
///
/// What is exported is what the document says: every **visible** element, with
/// its class's pinned IFC entity, its property sets, its level's storey, and —
/// when it has a solid — its exact f64 boundary. An element with no solid
/// exports without a representation rather than being dropped: a BIM consumer
/// still wants its name, class and properties. A hidden element is omitted
/// because hiding is a document fact every other consumer walk honours
/// (`export::objects` states the rule for the mesh tier; this walk is one more
/// reader of the same predicate).
///
/// A nil [`DocumentId`] is refused as [`ExportError::NoDocumentIdentity`]:
/// GlobalIds derived from nowhere would be identical across *different*
/// documents, which silently breaks the diff-by-GlobalId workflow the ids
/// exist for.
///
/// `layers` chooses how the file groups elements into
/// `IfcPresentationLayerAssignment`s — per level or per class, the same
/// [`LayerPolicy`] the DXF plan consumes (TOOL-227). It is an argument rather
/// than a hardcoded default for `export_dxf`'s own reason, written where that
/// argument was added: options are the caller's to compose, and a constant
/// chosen here would be the breaking change an options dialog forces later.
/// The layer *names* come from `dxf.rs`'s [`layer_base`]/[`symbol_name`], so a
/// consultant filtering the IFC and the DXF of one document reads one
/// grouping, never two that merely agree today.
///
/// ```
/// use aurora::command::history::Snapshot;
/// use aurora::kernel::ops::extrude::{extrude, Profile};
/// use aurora::kernel::topo::id::FeatureId;
/// use aurora::model::ElementClass;
/// use aurora::persist::{export_ifc, DocumentId, LayerPolicy};
/// use glam::DVec3;
///
/// let mut snapshot = Snapshot::default();
/// let square = [
///     DVec3::ZERO,
///     DVec3::new(4.0, 0.0, 0.0),
///     DVec3::new(4.0, 4.0, 0.0),
///     DVec3::new(0.0, 4.0, 0.0),
/// ];
/// let tol = *snapshot.document.tolerance();
/// let solid = extrude(
///     &mut snapshot.topology,
///     &Profile::polygon(&square, &[]),
///     DVec3::Z * 3.0,
///     FeatureId::new(1),
///     &tol,
/// )
/// .expect("a closed square sweeps");
/// let wall = snapshot.document.add_element(ElementClass::Wall);
/// snapshot
///     .document
///     .element_mut(wall)
///     .expect("just added")
///     .set_solid(Some(solid))
///     .expect("authored");
///
/// let ifc = export_ifc(&snapshot, DocumentId::from_bytes([7; 16]), LayerPolicy::PerLevel)
///     .expect("a box exports");
/// assert!(ifc.starts_with("ISO-10303-21;"));
/// assert!(ifc.contains("FILE_SCHEMA(('IFC4'));"));
/// assert!(ifc.contains("IFCWALL("));
/// assert!(ifc.contains("IFCPOLYGONALFACESET("));
/// ```
pub fn export_ifc(
    snapshot: &Snapshot,
    document: DocumentId,
    layers: LayerPolicy,
) -> Result<String, ExportError> {
    if document.is_nil() {
        return Err(ExportError::NoDocumentIdentity);
    }
    let doc = &snapshot.document;
    // Minted against the whole document, before the visibility walk, so a
    // hidden element's storey keeps the same layer name it had when it was
    // drawn: de-duplication order is arena order, and filtering first would
    // let visibility rename the survivors.
    let layer_names = LayerNames::new(doc, layers);
    let topo = &snapshot.topology;
    let guids = GuidSpace::new(document);
    let mut spf = Spf::new("ViewDefinition [ReferenceView_V1.2]", "IFC4");

    // SI units: storage is always metres (model/unit.rs), so the units block is
    // a declaration, never a conversion.
    let metre = spf.instance(
        "IFCSIUNIT",
        vec![
            Value::Derived,
            Value::Enumeration("LENGTHUNIT"),
            Value::Unset,
            Value::Enumeration("METRE"),
        ],
    );
    let square_metre = spf.instance(
        "IFCSIUNIT",
        vec![
            Value::Derived,
            Value::Enumeration("AREAUNIT"),
            Value::Unset,
            Value::Enumeration("SQUARE_METRE"),
        ],
    );
    let cubic_metre = spf.instance(
        "IFCSIUNIT",
        vec![
            Value::Derived,
            Value::Enumeration("VOLUMEUNIT"),
            Value::Unset,
            Value::Enumeration("CUBIC_METRE"),
        ],
    );
    let units = spf.instance(
        "IFCUNITASSIGNMENT",
        vec![Value::List(vec![
            Value::Id(metre),
            Value::Id(square_metre),
            Value::Id(cubic_metre),
        ])],
    );

    // The one geometric context. Its world coordinate system is the model
    // origin — coordinates in the body face sets are model-space already — and
    // its precision is the document's own linear tolerance.
    let wcs = axis(&mut spf, DVec3::ZERO, DVec3::Z, DVec3::X);
    let context = spf.instance(
        "IFCGEOMETRICREPRESENTATIONCONTEXT",
        vec![
            Value::Unset,
            Value::text("Model"),
            Value::Int(3),
            Value::Real(doc.tolerance().linear()),
            Value::Id(wcs),
            Value::Unset,
        ],
    );

    // IfcProject.Name is mandatory (`HasName` where rule); the model has no
    // project name yet, so a neutral constant keeps the file valid without
    // inventing user data.
    let project = spf.instance(
        "IFCPROJECT",
        vec![
            Value::text(guids.derive(tag::PROJECT, 0, 0, 0)),
            Value::Unset,
            Value::text("Project"),
            Value::Unset,
            Value::Unset,
            Value::Unset,
            Value::Unset,
            Value::List(vec![Value::Id(context)]),
            Value::Id(units),
        ],
    );

    // Georeference: written back exactly as stored — the axis pair is IFC's
    // own representation and `MapConversion` preserves the numbers it was
    // given precisely so an export round-trips an import (`georef.rs`).
    if let Some(map) = doc.georef() {
        let crs = spf.instance(
            "IFCPROJECTEDCRS",
            vec![
                Value::text(map.target_crs().name()),
                Value::Unset,
                Value::Unset,
                Value::Unset,
                Value::Unset,
                Value::Unset,
                Value::Unset,
            ],
        );
        spf.instance(
            "IFCMAPCONVERSION",
            vec![
                Value::Id(context),
                Value::Id(crs),
                Value::Real(map.eastings()),
                Value::Real(map.northings()),
                Value::Real(map.orthogonal_height()),
                Value::Real(map.x_axis_abscissa()),
                Value::Real(map.x_axis_ordinate()),
                Value::Real(map.scale()),
            ],
        );
    }

    // The synthesized site and building, placed at the model origin.
    let site_axis = axis(&mut spf, DVec3::ZERO, DVec3::Z, DVec3::X);
    let site_placement = spf.instance(
        "IFCLOCALPLACEMENT",
        vec![Value::Unset, Value::Id(site_axis)],
    );
    let site = spf.instance(
        "IFCSITE",
        vec![
            Value::text(guids.derive(tag::SITE, 0, 0, 0)),
            Value::Unset,
            Value::text("Site"),
            Value::Unset,
            Value::Unset,
            Value::Id(site_placement),
            Value::Unset,
            Value::Unset,
            Value::Enumeration("ELEMENT"),
            Value::Unset,
            Value::Unset,
            Value::Unset,
            Value::Unset,
            Value::Unset,
        ],
    );
    let building_axis = axis(&mut spf, DVec3::ZERO, DVec3::Z, DVec3::X);
    let building_placement = spf.instance(
        "IFCLOCALPLACEMENT",
        vec![Value::Id(site_placement), Value::Id(building_axis)],
    );
    let building = spf.instance(
        "IFCBUILDING",
        vec![
            Value::text(guids.derive(tag::BUILDING, 0, 0, 0)),
            Value::Unset,
            Value::text("Building"),
            Value::Unset,
            Value::Unset,
            Value::Id(building_placement),
            Value::Unset,
            Value::Unset,
            Value::Enumeration("ELEMENT"),
            Value::Unset,
            Value::Unset,
            Value::Unset,
        ],
    );

    // One storey per level, in arena order (stable across save/load, §4.3.5).
    // The storey placement carries the elevation, so a consumer reading the
    // structure tree sees each storey at its height.
    let mut storeys: Vec<Storey> = Vec::new();
    let mut storey_of_level = BTreeMap::new();
    for (level_id, level) in doc.levels() {
        let storey_axis = axis(
            &mut spf,
            DVec3::new(0.0, 0.0, level.elevation()),
            DVec3::Z,
            DVec3::X,
        );
        let placement = spf.instance(
            "IFCLOCALPLACEMENT",
            vec![Value::Id(building_placement), Value::Id(storey_axis)],
        );
        let storey = spf.instance(
            "IFCBUILDINGSTOREY",
            vec![
                Value::text(guids.entity(tag::STOREY, level_id.entity(), 0)),
                Value::Unset,
                Value::text(level.name()),
                Value::Unset,
                Value::Unset,
                Value::Id(placement),
                Value::Unset,
                Value::Unset,
                Value::Enumeration("ELEMENT"),
                Value::Real(level.elevation()),
            ],
        );
        storey_of_level.insert(level_id, storeys.len());
        storeys.push(Storey {
            level: level_id.entity(),
            elevation: level.elevation(),
            placement,
            storey,
            contained: Vec::new(),
            spaces: Vec::new(),
        });
    }

    // Every visible element, in arena order: placement, body, entity, psets.
    let mut exported: BTreeMap<ElementId, SpfId> = BTreeMap::new();
    let mut rows: Vec<Row> = Vec::new();
    let mut styles = Styles::default();
    for (id, element) in doc.elements() {
        if !element.visible() {
            continue;
        }
        let class = element.class();
        // A dangling level id cannot survive `Document::validate`, but this
        // walk runs on live snapshots too, so it degrades to level-less rather
        // than trusting the reference.
        let storey_index = element
            .level()
            .and_then(|level| storey_of_level.get(&level).copied());
        let (parent_placement, parent_elevation) = match storey_index {
            Some(i) => (storeys[i].placement, storeys[i].elevation),
            // A space with no storey aggregates to the site; a `Site` element
            // IS the site's ground, so it hangs off the site placement too.
            None if class == ElementClass::Space || class == ElementClass::Site => {
                (site_placement, 0.0)
            }
            None => (building_placement, 0.0),
        };

        // Relative-to-storey placement whose composition with the storey's own
        // frame is exactly the element's placement — geometry stays in model
        // coordinates, and the chain still reads storey-relative to a consumer.
        let frame = element.placement().frame();
        let relative = axis(
            &mut spf,
            frame.origin() - DVec3::new(0.0, 0.0, parent_elevation),
            frame.z_axis(),
            frame.x_axis(),
        );
        let placement = spf.instance(
            "IFCLOCALPLACEMENT",
            vec![Value::Id(parent_placement), Value::Id(relative)],
        );

        let (representation, layer) = match element.solid() {
            Some(solid) => {
                // The style is minted here rather than beside the colour read
                // so a coloured element with **no** body leaves no orphan in
                // the file: `IfcStyledItem` is a style's only user, and it has
                // nothing to attach to without a representation item.
                let style = element
                    .color_override()
                    .map(|color| styles.style(&mut spf, color));
                let body = body(&mut spf, context, topo, id, solid, style)?;
                // The layer's key rides beside the face-set id: `AssignedItems`
                // is SET [1:?], so a layer that named a body-less element would
                // point at nothing the file holds — the same orphan rule the
                // style mint above already follows.
                (
                    Value::Id(body.shape),
                    Some((body.face_set, layer_names.key(element))),
                )
            }
            None => (Value::Unset, None),
        };

        let mut attributes = vec![
            Value::text(guids.entity(tag::ELEMENT, id.entity(), 0)),
            Value::Unset,
            element.name().map_or(Value::Unset, Value::text),
            Value::Unset,
            Value::Unset,
            Value::Id(placement),
            representation,
            Value::Unset,
        ];
        if class == ElementClass::Space {
            // …, CompositionType, PredefinedType, ElevationWithFlooring.
            attributes.push(Value::Enumeration("ELEMENT"));
            attributes.push(Value::Unset);
            attributes.push(Value::Unset);
        } else if class == ElementClass::Site {
            // `IfcSite` is an `IfcSpatialStructureElement`, not an
            // `IfcBuildingElement`, and takes no `PredefinedType`: after the
            // shared `IfcProduct` eight come CompositionType, then
            // RefLatitude, RefLongitude, RefElevation, LandTitleNumber and
            // SiteAddress (IFC4 Add2 TC1 arities, as the test table records).
            // The exporter invents no geodetic facts — the document's
            // georeference is the `IfcMapConversion`, already written — so
            // all five site-specifics stay unset.
            attributes.push(Value::Enumeration("ELEMENT"));
            attributes.push(Value::Unset);
            attributes.push(Value::Unset);
            attributes.push(Value::Unset);
            attributes.push(Value::Unset);
            attributes.push(Value::Unset);
        } else if class == ElementClass::Door || class == ElementClass::Window {
            // `IfcDoor` / `IfcWindow` (task `TOOL-216`): after the shared
            // `IfcProduct` eight come OverallHeight, OverallWidth,
            // PredefinedType, OperationType — and, for the door only,
            // UserDefinedOperationType (IFC4 Add2 TC1 arities, as the test
            // table records). Early-design scope, per the brief: no swing
            // semantics and no psets, so the four stay unset — the door's and
            // window's Name and class are what the schedule reads today, and
            // the dimensions the opening already carries are the
            // follow-on row's to name, not a guess to write here.
            attributes.push(Value::Unset);
            attributes.push(Value::Unset);
            attributes.push(Value::Unset);
            attributes.push(Value::Unset);
            if class == ElementClass::Door {
                attributes.push(Value::Unset);
            }
        } else {
            // …, PredefinedType.
            attributes.push(Value::Unset);
        }
        let entity = spf.instance(&class.ifc_type().to_ascii_uppercase(), attributes);

        // Property sets, in stored order; keys inside each are BTreeMap-ordered.
        // The ordinal continues past them into the quantity set below, so a
        // pset's GlobalId — a diff key a consumer files against — is not
        // renumbered when the `Qto_*` arm arrives at or leaves an element.
        let mut ordinal = 0_u32;
        for set in element.property_sets() {
            let mut properties = Vec::new();
            for (key, value) in set.iter() {
                let nominal = match value {
                    crate::model::PropertyValue::Number(v) => {
                        Value::Typed("IFCREAL", Box::new(Value::Real(*v)))
                    }
                    crate::model::PropertyValue::Length(v) => {
                        Value::Typed("IFCLENGTHMEASURE", Box::new(Value::Real(*v)))
                    }
                    crate::model::PropertyValue::Area(v) => {
                        Value::Typed("IFCAREAMEASURE", Box::new(Value::Real(*v)))
                    }
                    crate::model::PropertyValue::Volume(v) => {
                        Value::Typed("IFCVOLUMEMEASURE", Box::new(Value::Real(*v)))
                    }
                    crate::model::PropertyValue::Count(v) => {
                        Value::Typed("IFCCOUNTMEASURE", Box::new(Value::Int(*v)))
                    }
                    crate::model::PropertyValue::Boolean(v) => {
                        Value::Typed("IFCBOOLEAN", Box::new(Value::Boolean(*v)))
                    }
                    crate::model::PropertyValue::Text(v) => {
                        Value::Typed("IFCTEXT", Box::new(Value::text(v.clone())))
                    }
                };
                properties.push(Value::Id(spf.instance(
                    "IFCPROPERTYSINGLEVALUE",
                    vec![Value::text(key), Value::Unset, nominal, Value::Unset],
                )));
            }
            // IfcPropertySet.HasProperties is SET [1:?]: an empty set has
            // nothing to say and no legal spelling, so it is not written.
            if properties.is_empty() {
                continue;
            }
            let pset = spf.instance(
                "IFCPROPERTYSET",
                vec![
                    Value::text(guids.entity(tag::PROPERTY_SET, id.entity(), ordinal)),
                    Value::Unset,
                    Value::text(set.name()),
                    Value::Unset,
                    Value::List(properties),
                ],
            );
            spf.instance(
                "IFCRELDEFINESBYPROPERTIES",
                vec![
                    Value::text(guids.entity(tag::REL_DEFINES, id.entity(), ordinal)),
                    Value::Unset,
                    Value::Unset,
                    Value::Unset,
                    Value::List(vec![Value::Id(entity)]),
                    Value::Id(pset),
                ],
            );
            ordinal = ordinal.saturating_add(1);
        }

        // The quantity arm (TOOL-268): one `IfcElementQuantity` per physical
        // class, measured-on-read off the live solid by the engine — never
        // re-derived here, so the exporter and the schedule panel cannot
        // disagree by construction. The GUID ordinal shares the psets'
        // counter (the continue above keeps the relation's ordinal matching
        // its set's), so an edited pset list renumbers no quantity id.
        if let Some(solid) = element.solid() {
            if let Some(q) = element_quantities(doc, topo, id, solid) {
                // The names come from the engine's own per-class arm
                // (TOOL-287), never re-mapped here: one table names the
                // quantities, so the file, the schedule panel and any
                // service report cannot disagree by construction. An empty
                // arm — a class the quantity standard names no base set for
                // — exports no `IfcElementQuantity` at all.
                if !q.named.is_empty() {
                    let name = qto_set_name(q.class).unwrap_or_else(|| {
                        unreachable!("an armed class is one the standard names a set for")
                    });
                    let quantities: Vec<Value> = q
                        .named
                        .iter()
                        .map(|n| {
                            let (entity, kind) = match &n.value {
                                crate::model::PropertyValue::Volume(_) => {
                                    ("IFCQUANTITYVOLUME", "IFCVOLUMEMEASURE")
                                }
                                crate::model::PropertyValue::Area(_) => {
                                    ("IFCQUANTITYAREA", "IFCAREAMEASURE")
                                }
                                crate::model::PropertyValue::Length(_) => {
                                    ("IFCQUANTITYLENGTH", "IFCLENGTHMEASURE")
                                }
                                other => unreachable!(
                                    "a quantity arm holds a volume, area or length, not {other:?}"
                                ),
                            };
                            quantity(
                                &mut spf,
                                n.name,
                                entity,
                                kind,
                                Value::Real(n.value.magnitude().unwrap_or(0.0)),
                            )
                        })
                        .collect();
                    let set = spf.instance(
                        "IFCELEMENTQUANTITY",
                        vec![
                            Value::text(guids.entity(tag::QUANTITY_SET, id.entity(), ordinal)),
                            Value::Unset,
                            Value::text(name),
                            Value::Unset,
                            Value::List(quantities),
                            Value::Unset,
                        ],
                    );
                    spf.instance(
                        "IFCRELDEFINESBYPROPERTIES",
                        vec![
                            Value::text(guids.entity(tag::REL_DEFINES_QTO, id.entity(), ordinal)),
                            Value::Unset,
                            Value::Unset,
                            Value::Unset,
                            Value::List(vec![Value::Id(entity)]),
                            Value::Id(set),
                        ],
                    );
                }
            }
        }

        exported.insert(id, entity);
        rows.push(Row {
            id,
            class,
            storey_index,
            entity,
            layer,
        });
    }

    // Route every exported element into the spatial tree. A hosted opening is
    // deliberately absent: it participates through `IfcRelVoidsElement` below,
    // which is IFC's own convention for voids. A *hosted filling element* — a
    // door or window in an exported opening — is absent for the same reason
    // (task `TOOL-216`): it participates through `IfcRelFillsElement`, and
    // containing it too would list it twice, once as the hole's content and
    // once as the storey's. An *unhosted* one — a door or window in no
    // opening, or in one hidden from the export — is contained normally
    // rather than orphaned, exactly as an unhosted opening is.
    let mut building_contained = Vec::new();
    let mut site_spaces = Vec::new();
    let mut site_elements = Vec::new();
    for row in &rows {
        let voided = row.class.is_void()
            && doc
                .host_of(row.id)
                .is_some_and(|host| exported.contains_key(&host));
        let fills_hosted = row.class.can_fill_opening()
            && doc
                .filled_by(row.id)
                .is_some_and(|opening| exported.contains_key(&opening));
        if voided || fills_hosted {
            continue;
        }
        // A `Site` element is the site's own ground: it aggregates to the
        // site, beside the level-less spaces — never into a storey or the
        // building's containment, neither of which is where terrain lives.
        if row.class == ElementClass::Site {
            site_elements.push(row.entity);
            continue;
        }
        let is_space = row.class == ElementClass::Space;
        match (is_space, row.storey_index) {
            (true, Some(i)) => storeys[i].spaces.push(row.entity),
            (true, None) => site_spaces.push(row.entity),
            (false, Some(i)) => storeys[i].contained.push(row.entity),
            (false, None) => building_contained.push(row.entity),
        }
    }

    // The aggregation spine, then per-storey aggregation and containment, then
    // voids. Relationship lists are never empty — every `RelatedObjects` /
    // `RelatedElements` is LIST [1:?] — so empty groups are simply not written.
    aggregates(
        &mut spf,
        guids.derive(tag::AGG_PROJECT, 0, 0, 0),
        project,
        vec![site],
    );
    aggregates(
        &mut spf,
        guids.derive(tag::AGG_SITE, 0, 0, 0),
        site,
        vec![building],
    );
    if !storeys.is_empty() {
        aggregates(
            &mut spf,
            guids.derive(tag::AGG_BUILDING, 0, 0, 0),
            building,
            storeys.iter().map(|s| s.storey).collect(),
        );
    }
    for storey in &storeys {
        if !storey.spaces.is_empty() {
            aggregates(
                &mut spf,
                guids.entity(tag::AGG_STOREY_SPACES, storey.level, 0),
                storey.storey,
                storey.spaces.clone(),
            );
        }
    }
    if !site_spaces.is_empty() {
        aggregates(
            &mut spf,
            guids.derive(tag::AGG_SITE_SPACES, 0, 0, 0),
            site,
            site_spaces,
        );
    }
    if !site_elements.is_empty() {
        aggregates(
            &mut spf,
            guids.derive(tag::AGG_SITE_ELEMENTS, 0, 0, 0),
            site,
            site_elements,
        );
    }
    for storey in &storeys {
        if !storey.contained.is_empty() {
            contained(
                &mut spf,
                guids.entity(tag::CONTAINED_STOREY, storey.level, 0),
                storey.contained.clone(),
                storey.storey,
            );
        }
    }
    if !building_contained.is_empty() {
        contained(
            &mut spf,
            guids.derive(tag::CONTAINED_BUILDING, 0, 0, 0),
            building_contained,
            building,
        );
    }
    // The layer assignments (TOOL-227): one `IfcPresentationLayerAssignment`
    // per layer any exported body landed on, its `AssignedItems` the face
    // sets. Written after the element walk so every face-set id exists; the
    // names were minted before it, so a hidden element's storey keeps the
    // layer name it had when drawn. An item belongs to at most one layer
    // (IFC4's `LayerAssignment` is [0:1]), and each face set is one item, so
    // the pairing is total over the exported bodies.
    let mut assigned: BTreeMap<LayerKey, Vec<SpfId>> = BTreeMap::new();
    for row in &rows {
        if let Some((set, key)) = &row.layer {
            assigned.entry(*key).or_default().push(*set);
        }
    }
    for (key, items) in assigned {
        spf.instance(
            "IFCPRESENTATIONLAYERASSIGNMENT",
            vec![
                Value::text(layer_names.name(key)),
                Value::Unset,
                Value::List(items.into_iter().map(Value::Id).collect()),
                Value::Unset,
            ],
        );
    }

    for relation in doc.relations() {
        match relation.kind() {
            RelationKind::Voids => {
                let (Some(&host), Some(&opening)) =
                    (exported.get(&relation.from()), exported.get(&relation.to()))
                else {
                    // One end is hidden, so the relation has nothing exported
                    // to relate — the omission is the user's, as with hiding.
                    continue;
                };
                spf.instance(
                    "IFCRELVOIDSELEMENT",
                    vec![
                        Value::text(guids.entity(tag::REL_VOIDS, relation.to().entity(), 0)),
                        Value::Unset,
                        Value::Unset,
                        Value::Unset,
                        Value::Id(host),
                        Value::Id(opening),
                    ],
                );
            }
            // IFC's door/window contract: the `from` is the opening
            // (`RelatingOpeningElement`) and the `to` the door or window
            // (`RelatedBuildingElement`) — the relation's own direction,
            // keyed for GUID stability by the filling element's id, so a
            // door that re-fills the same opening keeps its GlobalId.
            RelationKind::Fills => {
                let (Some(&opening), Some(&filling)) =
                    (exported.get(&relation.from()), exported.get(&relation.to()))
                else {
                    // One end is hidden, as above.
                    continue;
                };
                spf.instance(
                    "IFCRELFILLSELEMENT",
                    vec![
                        Value::text(guids.entity(tag::REL_FILLS, relation.to().entity(), 0)),
                        Value::Unset,
                        Value::Unset,
                        Value::Unset,
                        Value::Id(opening),
                        Value::Id(filling),
                    ],
                );
            }
        }
    }

    Ok(spf.finish())
}

/// One storey's worth of running state while the element walk fills it.
struct Storey {
    /// The level's arena identity, for GUID derivation.
    level: EntityId,
    elevation: f64,
    placement: SpfId,
    storey: SpfId,
    /// Elements contained via `IfcRelContainedInSpatialStructure`.
    contained: Vec<SpfId>,
    /// Spaces aggregated via `IfcRelAggregates`.
    spaces: Vec<SpfId>,
}

/// One exported element, remembered for the routing pass.
struct Row {
    id: ElementId,
    class: ElementClass,
    storey_index: Option<usize>,
    entity: SpfId,
    /// The face-set id paired with its layer's key — `None` for a body-less
    /// element, which no `AssignedItems` may name.
    layer: Option<(SpfId, LayerKey)>,
}

/// The alpha byte of a colour a viewer may draw without blending.
const OPAQUE: u8 = 255;

/// The file's surface styles: one per **distinct** colour, minted on first use.
///
/// One style per colour rather than one per element is `F4a`'s shape for glTF
/// materials, and holds for its two reasons: a hundred walls painted alike cost
/// one style, and a viewer's appearance list stays readable. The lookup is a
/// linear scan of a list holding one entry per distinct override in the
/// document — short by construction — and a `Vec` rather than a map keeps the
/// walk free of hash iteration order, which is what keeps two exports of one
/// document byte-identical (§9).
#[derive(Default)]
struct Styles {
    /// Colours in first-appearance order over the element walk (arena order,
    /// hence stable across a save and a load), each with the style it minted.
    minted: Vec<([u8; 4], SpfId)>,
}

impl Styles {
    /// The `IfcSurfaceStyle` for `color`, writing its chain on first use.
    fn style(&mut self, spf: &mut Spf, color: [u8; 4]) -> SpfId {
        if let Some(&(_, id)) = self.minted.iter().find(|(seen, _)| *seen == color) {
            return id;
        }
        let channel = |byte: u8| f64::from(byte) / 255.0;
        // Plain 0..1 reals: `IfcColourRgb` mandates no transfer function, so
        // the stored sRGB byte divides by 255 and is **not** linearised. See
        // the module header for why a third copy of that decode is refused.
        let rgb = spf.instance(
            "IFCCOLOURRGB",
            vec![
                Value::Unset,
                Value::Real(channel(color[0])),
                Value::Real(channel(color[1])),
                Value::Real(channel(color[2])),
            ],
        );
        // IFC states transparency where the model stores coverage. An opaque
        // colour says nothing rather than `0.0`: the attribute is optional,
        // and `$` is the one spelling a reader cannot get inverted.
        let transparency = if color[3] == OPAQUE {
            Value::Unset
        } else {
            Value::Real(1.0 - channel(color[3]))
        };
        // The five optional colour factors and the specular highlight stay
        // unset, and the reflectance method is the enumeration's own word for
        // "not defined": the surface colour is the whole statement the model
        // has, and a specular term nobody authored is invented shading data.
        let rendering = spf.instance(
            "IFCSURFACESTYLERENDERING",
            vec![
                Value::Id(rgb),
                transparency,
                Value::Unset, // DiffuseColour
                Value::Unset, // TransmissionColour
                Value::Unset, // DiffuseTransmissionColour
                Value::Unset, // ReflectionColour
                Value::Unset, // SpecularColour
                Value::Unset, // SpecularHighlight
                Value::Enumeration("NOTDEFINED"),
            ],
        );
        let style = spf.instance(
            "IFCSURFACESTYLE",
            vec![
                Value::text(color_name(color)),
                // Both sides: a viewer that culls nothing would otherwise draw
                // the inside of a cut-through-able wall in its default grey.
                Value::Enumeration("BOTH"),
                Value::List(vec![Value::Id(rendering)]),
            ],
        );
        self.minted.push((color, style));
        style
    }
}

/// Layer names, minted once per [`LayerKey`] against the whole document, in
/// arena order — the rule `plan.rs`'s `Layers` applies to the DXF walk, run
/// here so the IFC file's `IfcPresentationLayerAssignment`s spell the same
/// names (TOOL-227). The base name and the key are `dxf.rs`'s
/// [`layer_base`]/[`layer_key`]; the cleaner and the empty-name fallback are
/// its [`symbol_name`]/[`UNNAMED_LEVEL`]; what is this walk's own is only the
/// de-duplication suffix loop, identical to `Layers::resolve`'s so two levels
/// sharing a name stay two layers in both exports.
///
/// Minted for **every** element, visible or not, so hiding an element does not
/// rename the survivors' layers: the walk's order is the de-duplication order,
/// and filtering first would make a layer's suffix a function of the user's
/// visibility toggles.
struct LayerNames {
    policy: LayerPolicy,
    minted: BTreeMap<LayerKey, String>,
}

impl LayerNames {
    fn new(document: &Document, policy: LayerPolicy) -> Self {
        let mut taken = std::collections::BTreeSet::new();
        let mut minted = BTreeMap::new();
        for (_, element) in document.elements() {
            let key = layer_key(element, policy);
            if minted.contains_key(&key) {
                continue;
            }
            let base = symbol_name(&layer_base(document, element, policy), UNNAMED_LEVEL);
            let mut candidate = base.clone();
            let mut suffix = 0u32;
            while taken.contains(&candidate) {
                suffix += 1;
                candidate = symbol_name(&format!("{base}-{suffix}"), UNNAMED_LEVEL);
            }
            taken.insert(candidate.clone());
            minted.insert(key, candidate);
        }
        Self { policy, minted }
    }

    /// The key `element` lands under, re-derived rather than stored: the
    /// constructor's walk keyed on exactly this.
    fn key(&self, element: &crate::model::Element) -> LayerKey {
        layer_key(element, self.policy)
    }

    /// The resolved name for `key`. `expect` rather than a fallback: the
    /// constructor minted every element's key, so a miss is a bug in this
    /// module, not data.
    fn name(&self, key: LayerKey) -> String {
        self.minted
            .get(&key)
            .expect("the constructor minted every element's key")
            .clone()
    }
}

/// A style's name: the stored bytes as the hex a colour picker shows.
///
/// The **encoded** bytes, not the components beside them, for `gltf.rs`'s
/// reason — a user recognises `#2E9F4AFF` in an appearance list, where
/// `0.180392` is not a colour anybody knows by sight — and deliberately the
/// same spelling as that writer's material names, so one document's two
/// exports name one colour one way.
fn color_name(color: [u8; 4]) -> String {
    format!(
        "#{:02X}{:02X}{:02X}{:02X}",
        color[0], color[1], color[2], color[3]
    )
}

/// An `IfcAxis2Placement3D` at `origin`, with `$` defaults where the axes are
/// exactly the world's — which they are for every placement in existence today,
/// keeping the common file compact.
fn axis(spf: &mut Spf, origin: DVec3, z: DVec3, x: DVec3) -> SpfId {
    let location = spf.instance(
        "IFCCARTESIANPOINT",
        vec![Value::List(vec![
            Value::Real(origin.x),
            Value::Real(origin.y),
            Value::Real(origin.z),
        ])],
    );
    let axis_direction = if z == DVec3::Z {
        Value::Unset
    } else {
        Value::Id(direction(spf, z))
    };
    let ref_direction = if x == DVec3::X {
        Value::Unset
    } else {
        Value::Id(direction(spf, x))
    };
    spf.instance(
        "IFCAXIS2PLACEMENT3D",
        vec![Value::Id(location), axis_direction, ref_direction],
    )
}

/// An `IfcDirection` from a vector.
fn direction(spf: &mut Spf, d: DVec3) -> SpfId {
    spf.instance(
        "IFCDIRECTION",
        vec![Value::List(vec![
            Value::Real(d.x),
            Value::Real(d.y),
            Value::Real(d.z),
        ])],
    )
}

/// An `IfcRelAggregates` from `relating` to `related`.
fn aggregates(spf: &mut Spf, guid: String, relating: SpfId, related: Vec<SpfId>) -> SpfId {
    spf.instance(
        "IFCRELAGGREGATES",
        vec![
            Value::Text(guid),
            Value::Unset,
            Value::Unset,
            Value::Unset,
            Value::Id(relating),
            Value::List(related.into_iter().map(Value::Id).collect()),
        ],
    )
}

/// An `IfcRelContainedInSpatialStructure` gathering `elements` into `structure`.
fn contained(spf: &mut Spf, guid: String, elements: Vec<SpfId>, structure: SpfId) -> SpfId {
    spf.instance(
        "IFCRELCONTAINEDINSPATIALSTRUCTURE",
        vec![
            Value::Text(guid),
            Value::Unset,
            Value::Unset,
            Value::Unset,
            Value::List(elements.into_iter().map(Value::Id).collect()),
            Value::Id(structure),
        ],
    )
}

/// The `Qto_*` set a class's quantity arm lands under (TOOL-268), or `None`
/// for a class the quantity standard names no base set for. Since TOOL-287
/// the engine's own table decides WHICH classes arm (an empty `named` arm
/// exports nothing); this mapping only names the set an already-armed
/// element's quantities land under, so the `unreachable!` at the call site
/// is the two tables agreeing by construction.
fn qto_set_name(class: ElementClass) -> Option<&'static str> {
    match class {
        ElementClass::Wall => Some("Qto_WallBaseQuantities"),
        ElementClass::Slab => Some("Qto_SlabBaseQuantities"),
        ElementClass::Column => Some("Qto_ColumnBaseQuantities"),
        ElementClass::Beam => Some("Qto_BeamBaseQuantities"),
        ElementClass::Roof => Some("Qto_RoofBaseQuantities"),
        ElementClass::Opening => Some("Qto_OpeningElementBaseQuantities"),
        ElementClass::Door => Some("Qto_DoorBaseQuantities"),
        ElementClass::Window => Some("Qto_WindowBaseQuantities"),
        ElementClass::Generic => Some("Qto_BuildingElementProxyBaseQuantities"),
        ElementClass::Space | ElementClass::Site => None,
    }
}

/// One `IfcQuantity*` inside an `IfcElementQuantity`: name, no description,
/// the typed value under IFC's own measure type, and no unit — the project's
/// unit assignment declares metres throughout (storage-always-metres), which
/// is what an unset unit attribute means.
fn quantity(spf: &mut Spf, name: &str, entity: &str, kind: &'static str, value: Value) -> Value {
    Value::Id(spf.instance(
        entity,
        vec![
            Value::text(name),
            Value::Unset,
            Value::Unset,
            Value::Typed(kind, Box::new(value)),
            Value::Unset,
        ],
    ))
}

/// One element's body: every shell of its solid — voids included — as a single
/// closed `IfcPolygonalFaceSet` in exact f64 model coordinates, wrapped in a
/// `Body`/`Tessellation` shape representation, and carrying `style` as an
/// `IfcStyledItem` when the element pinned a colour.
///
/// One face set rather than one per shell, deliberately: the outer shell's
/// faces wind outward and a void shell's wind into the cavity ("normals point
/// away from material", the topology's convention), so the whole set is closed
/// in the schema's sense and its divergence-theorem volume is outer minus
/// voids — the kernel's own [`Topology::solid_volume`], which is what §6.3's
/// volume-match requirement is tested against. Splitting the shells into
/// separate items would hand a consumer a cavity shell that reads as an
/// inside-out solid on its own.
fn body(
    spf: &mut Spf,
    context: SpfId,
    topo: &Topology,
    element: ElementId,
    solid: SolidId,
    style: Option<SpfId>,
) -> Result<BodyIds, ExportError> {
    let dead = ExportError::NoGeometry { element };
    let shells: Vec<_> = topo.solid(solid).ok_or(dead)?.shells().collect();

    // The shared point list: every vertex of every shell, in id order —
    // deterministic, and stable across save/load because arena slots are.
    let mut vertex_ids: BTreeSet<VertexId> = BTreeSet::new();
    for &shell in &shells {
        vertex_ids.extend(topo.shell_vertices(shell).ok_or(dead)?);
    }
    if vertex_ids.is_empty() {
        return Err(dead);
    }
    let mut index_of = BTreeMap::new();
    let mut coordinates = Vec::with_capacity(vertex_ids.len());
    for (i, &vertex) in vertex_ids.iter().enumerate() {
        let point = topo.vertex(vertex).ok_or(dead)?.point();
        if !point.is_finite() {
            return Err(ExportError::NonFiniteGeometry { element });
        }
        index_of.insert(vertex, i as i64 + 1);
        coordinates.push(Value::List(vec![
            Value::Real(point.x),
            Value::Real(point.y),
            Value::Real(point.z),
        ]));
    }
    let points = spf.instance("IFCCARTESIANPOINTLIST3D", vec![Value::List(coordinates)]);

    let mut faces = Vec::new();
    for &shell_id in &shells {
        let face_ids = topo.shell(shell_id).ok_or(dead)?.faces().to_vec();
        for face_id in face_ids {
            let face = topo.face(face_id).ok_or(dead)?;
            // Loops are stored counter-clockwise about the *surface* normal
            // (topo convention 2); the schema wants them counter-clockwise
            // about the *outward* normal, which differs exactly when the
            // face's sense is reversed — the same derivation `plan.rs` makes.
            let reverse = face.orientation().is_reversed();
            let (outer, inners) = (face.outer(), face.inners().to_vec());
            let Some(ring) = ring_indices(topo, element, outer, reverse, &index_of)? else {
                continue;
            };
            let mut voids = Vec::new();
            for inner in inners {
                if let Some(ring) = ring_indices(topo, element, inner, reverse, &index_of)? {
                    voids.push(Value::List(ring));
                }
            }
            let ring = Value::List(ring);
            let instance = if voids.is_empty() {
                spf.instance("IFCINDEXEDPOLYGONALFACE", vec![ring])
            } else {
                spf.instance(
                    "IFCINDEXEDPOLYGONALFACEWITHVOIDS",
                    vec![ring, Value::List(voids)],
                )
            };
            faces.push(Value::Id(instance));
        }
    }
    if faces.is_empty() {
        return Err(dead);
    }

    let set = spf.instance(
        "IFCPOLYGONALFACESET",
        vec![
            Value::Id(points),
            Value::Boolean(true),
            Value::List(faces),
            Value::Unset,
        ],
    );
    // The appearance hangs on the face set, because `IfcStyledItem.Item` is a
    // *representation item* and `IfcShapeRepresentation` — the wrapper below —
    // is a representation, not one. `Styles` is written directly:
    // `IfcPresentationStyleAssignment` is deprecated in IFC4.
    if let Some(style) = style {
        spf.instance(
            "IFCSTYLEDITEM",
            vec![
                Value::Id(set),
                Value::List(vec![Value::Id(style)]),
                Value::Unset,
            ],
        );
    }
    let representation = spf.instance(
        "IFCSHAPEREPRESENTATION",
        vec![
            Value::Id(context),
            Value::text("Body"),
            Value::text("Tessellation"),
            Value::List(vec![Value::Id(set)]),
        ],
    );
    let shape = spf.instance(
        "IFCPRODUCTDEFINITIONSHAPE",
        vec![
            Value::Unset,
            Value::Unset,
            Value::List(vec![Value::Id(representation)]),
        ],
    );
    Ok(BodyIds {
        shape,
        face_set: set,
    })
}

/// The two ids one element's body mints, handed back together (TOOL-227): the
/// `IfcProductDefinitionShape` the element's `Representation` attribute names,
/// and the `IfcPolygonalFaceSet` inside it, which is the representation item a
/// layer's `AssignedItems` groups — IFC4 assigns layers to items, and the
/// shape representation wrapper above is a representation, not one (the same
/// reason `IfcStyledItem` hangs on the set and not the wrapper).
struct BodyIds {
    /// The `IfcProductDefinitionShape` id.
    shape: SpfId,
    /// The `IfcPolygonalFaceSet` id.
    face_set: SpfId,
}

/// One loop's corner indices into the shared point list, in export winding, or
/// `None` when the loop has fewer than three corners — which cannot arise from
/// a solid `validate_solid` accepts, so there is nothing to preserve
/// (`plan.rs` applies the identical rule to its two-corner case).
///
/// A curved edge is refused: its chord would silently replace the arc, and the
/// face-set volume would no longer be the kernel's. See the module header for
/// why refusal is correct today and what it becomes when curved carriers land.
fn ring_indices(
    topo: &Topology,
    element: ElementId,
    ring: LoopId,
    reverse: bool,
    index_of: &BTreeMap<VertexId, i64>,
) -> Result<Option<Vec<Value>>, ExportError> {
    let dead = ExportError::NoGeometry { element };
    let uses = topo.edge_loop(ring).ok_or(dead)?.uses();
    // Walking backwards reverses both the order of the edges and the sense of
    // each one; doing only the first would visit the right corners in the
    // wrong order.
    let steps: Vec<_> = if reverse {
        uses.iter()
            .rev()
            .map(|u| (u.edge(), u.orientation().reversed()))
            .collect()
    } else {
        uses.iter().map(|u| (u.edge(), u.orientation())).collect()
    };
    let mut indices = Vec::with_capacity(steps.len());
    for (edge, orientation) in steps {
        let record = topo.edge(edge).ok_or(dead)?;
        if !matches!(record.curve(), Curve::Line(_)) {
            return Err(ExportError::CurvedEdge { element });
        }
        let (from, _) = record.vertices(orientation);
        indices.push(Value::Int(*index_of.get(&from).ok_or(dead)?));
    }
    if indices.len() < 3 {
        return Ok(None);
    }
    Ok(Some(indices))
}

/// The deterministic GlobalId space of one document.
///
/// A GUID is 128 bits mixed from the document's [`DocumentId`] and the
/// entity's identity — a namespace tag plus up to three `u32`s (arena index,
/// generation, ordinal). The mixer is splitmix64's finalizer, chosen because
/// it is tiny, dependency-free and platform-independent; the derivation is not
/// reversible and does not need to be, it only needs to be **stable** (same
/// inputs, same GUID, forever — changing this function orphans every consumer
/// diff) and collision-free in practice (128 bits against a document's few
/// thousand entities).
struct GuidSpace {
    d0: u64,
    d1: u64,
}

impl GuidSpace {
    fn new(document: DocumentId) -> Self {
        let bytes = document.as_bytes();
        let mut half = [0_u8; 8];
        half.copy_from_slice(&bytes[..8]);
        let d0 = u64::from_le_bytes(half);
        half.copy_from_slice(&bytes[8..]);
        let d1 = u64::from_le_bytes(half);
        Self { d0, d1 }
    }

    /// The GUID for `(tag, a, b, c)` under this document.
    fn derive(&self, tag: u8, a: u32, b: u32, c: u32) -> String {
        let p0 = (u64::from(tag) << 32) ^ u64::from(a);
        let p1 = (u64::from(b) << 32) ^ u64::from(c);
        let h0 = mix64(self.d0 ^ mix64(p0 ^ 0x9e37_79b9_7f4a_7c15));
        let h1 = mix64(self.d1 ^ mix64(p1 ^ 0xc2b2_ae3d_27d4_eb4f));
        let hi = mix64(h0 ^ h1.rotate_left(31));
        let lo = mix64(h1 ^ hi.rotate_left(29));
        encode_guid(hi, lo)
    }

    /// [`GuidSpace::derive`] keyed by an arena identity plus an ordinal.
    fn entity(&self, tag: u8, id: EntityId, ordinal: u32) -> String {
        self.derive(tag, id.index(), id.generation(), ordinal)
    }
}

/// splitmix64's avalanche finalizer.
fn mix64(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// IFC's base-64 alphabet, in its own order — not RFC 4648's.
const GUID_ALPHABET: &[u8; 64] =
    b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz_$";

/// 128 bits as IFC's 22-character GlobalId: the first byte as two characters
/// (2 + 6 bits, so the first character is always `0`–`3`), then five groups of
/// three bytes as four characters each.
fn encode_guid(hi: u64, lo: u64) -> String {
    let mut bytes = [0_u8; 16];
    bytes[..8].copy_from_slice(&hi.to_be_bytes());
    bytes[8..].copy_from_slice(&lo.to_be_bytes());
    let mut out = String::with_capacity(22);
    out.push(GUID_ALPHABET[usize::from(bytes[0] >> 6)] as char);
    out.push(GUID_ALPHABET[usize::from(bytes[0] & 0x3F)] as char);
    for group in bytes[1..].chunks_exact(3) {
        let v = (u32::from(group[0]) << 16) | (u32::from(group[1]) << 8) | u32::from(group[2]);
        for shift in [18_u32, 12, 6, 0] {
            out.push(GUID_ALPHABET[((v >> shift) & 0x3F) as usize] as char);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::tests_support::{box_snapshot, named, only_element, snapshot_with};
    use super::*;
    use crate::kernel::geom::{Arc, Line, Plane};
    use crate::kernel::tol::Tolerance;
    use crate::kernel::topo::entity::EdgeUse;
    use crate::kernel::topo::id::{FeatureId, NameRole, PersistentName};
    use crate::kernel::topo::test_shapes;
    use crate::kernel::topo::{Orientation, Surface, Topology};
    use crate::model::{Document, Level, MapConversion, ProjectedCrs, PropertySet, PropertyValue};
    use glam::DVec2;

    fn doc_id() -> DocumentId {
        DocumentId::from_bytes([7; 16])
    }

    fn export(snapshot: &Snapshot) -> String {
        export_ifc(snapshot, doc_id(), LayerPolicy::PerLevel).expect("the fixture exports")
    }

    /// [`export`] under a policy: the layer tests run the same fixture through
    /// both groupings.
    fn export_with(snapshot: &Snapshot, layers: LayerPolicy) -> String {
        export_ifc(snapshot, doc_id(), layers).expect("the fixture exports")
    }

    /// A snapshot owning `topology` with one element of `class` holding `solid`.
    fn snapshot_of(topology: Topology, solid: crate::kernel::topo::SolidId) -> Snapshot {
        let mut snapshot = Snapshot {
            document: Document::new(),
            topology,
        };
        let id = snapshot.document.add_element(ElementClass::Wall);
        snapshot
            .document
            .element_mut(id)
            .expect("just added")
            .set_solid(Some(solid))
            .expect("authored");
        snapshot
    }

    // ---- a tiny STEP reader, enough to check our own output ----

    struct Instance {
        id: u32,
        entity: String,
        attributes: String,
    }

    /// Every `#n=ENTITY(…);` line of the DATA section.
    fn instances(text: &str) -> Vec<Instance> {
        text.lines()
            .filter_map(|line| {
                let line = line.strip_suffix(';')?;
                let rest = line.strip_prefix('#')?;
                let (id, rest) = rest.split_once('=')?;
                let open = rest.find('(')?;
                Some(Instance {
                    id: id.parse().ok()?,
                    entity: rest[..open].to_string(),
                    attributes: rest[open + 1..rest.len() - 1].to_string(),
                })
            })
            .collect()
    }

    /// Split one attribute list at its top-level commas, respecting nesting
    /// and strings (with `''` escapes).
    fn split_top(attributes: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut current = String::new();
        let mut depth = 0_i32;
        let mut in_string = false;
        let mut chars = attributes.chars().peekable();
        while let Some(c) = chars.next() {
            if in_string {
                current.push(c);
                if c == '\'' {
                    if chars.peek() == Some(&'\'') {
                        current.push(chars.next().expect("peeked"));
                    } else {
                        in_string = false;
                    }
                }
                continue;
            }
            match c {
                '\'' => {
                    in_string = true;
                    current.push(c);
                }
                '(' => {
                    depth += 1;
                    current.push(c);
                }
                ')' => {
                    depth -= 1;
                    current.push(c);
                }
                ',' if depth == 0 => out.push(std::mem::take(&mut current)),
                _ => current.push(c),
            }
        }
        if !current.is_empty() {
            out.push(current);
        }
        out
    }

    fn strip_parens(text: &str) -> &str {
        text.strip_prefix('(')
            .and_then(|t| t.strip_suffix(')'))
            .unwrap_or(text)
    }

    fn find<'a>(all: &'a [Instance], entity: &str) -> &'a Instance {
        all.iter()
            .find(|i| i.entity == entity)
            .unwrap_or_else(|| panic!("no {entity} in the file"))
    }

    /// Divergence-theorem volume of the file's (single) polygonal face set,
    /// computed from the text exactly as a consumer would read it. Fanned
    /// about the first point rather than the origin for the same reason
    /// `signed_volume` fans about a shell-local one (`0.4h`): the far-placed
    /// fixture would otherwise drown in cancellation.
    fn face_set_volume(text: &str) -> f64 {
        let all = instances(text);
        let list = find(&all, "IFCCARTESIANPOINTLIST3D");
        let coords = split_top(&list.attributes);
        let points: Vec<DVec3> = split_top(strip_parens(&coords[0]))
            .iter()
            .map(|triple| {
                let c = split_top(strip_parens(triple));
                DVec3::new(
                    c[0].parse().expect("x"),
                    c[1].parse().expect("y"),
                    c[2].parse().expect("z"),
                )
            })
            .collect();
        let by_id: BTreeMap<u32, &Instance> = all.iter().map(|i| (i.id, i)).collect();
        let set = find(&all, "IFCPOLYGONALFACESET");
        let attributes = split_top(&set.attributes);
        let origin = points[0];
        let mut volume = 0.0;
        for reference in split_top(strip_parens(&attributes[2])) {
            let id: u32 = reference
                .trim_start_matches('#')
                .parse()
                .expect("a face id");
            let face = by_id[&id];
            let fattrs = split_top(&face.attributes);
            let mut rings: Vec<Vec<usize>> = vec![split_top(strip_parens(&fattrs[0]))
                .iter()
                .map(|i| i.parse().expect("an index"))
                .collect()];
            if face.entity == "IFCINDEXEDPOLYGONALFACEWITHVOIDS" {
                for inner in split_top(strip_parens(&fattrs[1])) {
                    rings.push(
                        split_top(strip_parens(&inner))
                            .iter()
                            .map(|i| i.parse().expect("an index"))
                            .collect(),
                    );
                }
            }
            for ring in rings {
                let corners: Vec<DVec3> = ring.iter().map(|&i| points[i - 1] - origin).collect();
                for i in 1..corners.len() - 1 {
                    volume += corners[0].dot(corners[i].cross(corners[i + 1]));
                }
            }
        }
        volume / 6.0
    }

    fn assert_volume_matches(snapshot: &Snapshot) {
        let solid = snapshot
            .document
            .elements()
            .find_map(|(_, e)| e.solid())
            .expect("the fixture has a solid");
        let kernel = snapshot
            .topology
            .solid_volume(solid)
            .expect("the kernel can measure it");
        let ifc = face_set_volume(&export(snapshot));
        assert!(
            (ifc - kernel).abs() <= 1.0e-9 * kernel.abs().max(1.0),
            "IFC volume {ifc} vs kernel volume {kernel}"
        );
    }

    // ---- structure ----

    /// The frame and the mandatory backbone: schema name, project, synthesized
    /// site and building, and the aggregation spine relating them.
    #[test]
    fn a_document_exports_the_ifc4_backbone() {
        let text = export(&box_snapshot());
        assert!(text.starts_with("ISO-10303-21;\nHEADER;\n"));
        assert!(text.contains("FILE_SCHEMA(('IFC4'));"));
        assert!(text.contains("FILE_DESCRIPTION(('ViewDefinition [ReferenceView_V1.2]'),'2;1');"));
        assert!(text.ends_with("ENDSEC;\nEND-ISO-10303-21;\n"));

        let all = instances(&text);
        let project = find(&all, "IFCPROJECT");
        let site = find(&all, "IFCSITE");
        let building = find(&all, "IFCBUILDING");
        // Project -> site -> building, each one aggregation.
        let aggs: Vec<_> = all
            .iter()
            .filter(|i| i.entity == "IFCRELAGGREGATES")
            .collect();
        assert_eq!(aggs.len(), 2);
        let spine: Vec<(String, String)> = aggs
            .iter()
            .map(|a| {
                let attrs = split_top(&a.attributes);
                (attrs[4].clone(), attrs[5].clone())
            })
            .collect();
        assert!(spine.contains(&(format!("#{}", project.id), format!("(#{})", site.id))));
        assert!(spine.contains(&(format!("#{}", site.id), format!("(#{})", building.id))));
        // The project is named (its schema `HasName` rule) and owns the units
        // and the context.
        let attrs = split_top(&project.attributes);
        assert_eq!(attrs[2], "'Project'");
        assert!(attrs[7].starts_with("(#"));
        assert!(attrs[8].starts_with('#'));
    }

    /// An empty document is still a valid exchange: the backbone alone.
    #[test]
    fn an_empty_document_exports_the_backbone_alone() {
        let text = export(&Snapshot::default());
        let all = instances(&text);
        assert!(all.iter().any(|i| i.entity == "IFCPROJECT"));
        assert!(!all.iter().any(|i| i.entity == "IFCBUILDINGSTOREY"));
        assert!(!all
            .iter()
            .any(|i| i.entity == "IFCRELCONTAINEDINSPATIALSTRUCTURE"));
    }

    /// Every attribute list in the file has exactly the arity IFC4 Add2 TC1
    /// gives that entity, and no entity outside this table is ever emitted.
    /// This is the EXPRESS-driven structural half of §6.3's "exported files
    /// check clean"; the counts are transcribed from the published schema.
    #[test]
    fn every_instance_matches_the_schema_arity() {
        let expected: BTreeMap<&str, usize> = [
            ("IFCPROJECT", 9),
            ("IFCSITE", 14),
            ("IFCBUILDING", 12),
            ("IFCBUILDINGSTOREY", 10),
            ("IFCSPACE", 11),
            ("IFCWALL", 9),
            ("IFCSLAB", 9),
            ("IFCCOLUMN", 9),
            ("IFCBEAM", 9),
            ("IFCROOF", 9),
            ("IFCOPENINGELEMENT", 9),
            ("IFCDOOR", 13),
            ("IFCWINDOW", 12),
            ("IFCBUILDINGELEMENTPROXY", 9),
            ("IFCRELAGGREGATES", 6),
            ("IFCRELCONTAINEDINSPATIALSTRUCTURE", 6),
            ("IFCRELVOIDSELEMENT", 6),
            ("IFCRELFILLSELEMENT", 6),
            ("IFCRELDEFINESBYPROPERTIES", 6),
            ("IFCPROPERTYSET", 5),
            ("IFCPROPERTYSINGLEVALUE", 4),
            // TOOL-268: Name, Description, Quantities, MethodOfMeasurement.
            ("IFCELEMENTQUANTITY", 6),
            ("IFCQUANTITYAREA", 5),
            ("IFCQUANTITYVOLUME", 5),
            // TOOL-287: the door/window arm's lining dimensions ride the
            // same five-attribute shape under IFC's length entity.
            ("IFCQUANTITYLENGTH", 5),
            ("IFCLOCALPLACEMENT", 2),
            ("IFCAXIS2PLACEMENT3D", 3),
            ("IFCCARTESIANPOINT", 1),
            ("IFCDIRECTION", 1),
            ("IFCCARTESIANPOINTLIST3D", 1),
            ("IFCPOLYGONALFACESET", 4),
            ("IFCINDEXEDPOLYGONALFACE", 1),
            ("IFCINDEXEDPOLYGONALFACEWITHVOIDS", 2),
            ("IFCSHAPEREPRESENTATION", 4),
            ("IFCPRODUCTDEFINITIONSHAPE", 3),
            ("IFCSTYLEDITEM", 3),
            ("IFCSURFACESTYLE", 3),
            ("IFCSURFACESTYLERENDERING", 9),
            ("IFCCOLOURRGB", 4),
            ("IFCGEOMETRICREPRESENTATIONCONTEXT", 6),
            ("IFCSIUNIT", 4),
            ("IFCUNITASSIGNMENT", 1),
            ("IFCMAPCONVERSION", 8),
            ("IFCPROJECTEDCRS", 7),
            // Name, Description, AssignedItems, Identifier — IFC4 Add2 TC1's
            // direct direction (TOOL-227).
            ("IFCPRESENTATIONLAYERASSIGNMENT", 4),
        ]
        .into_iter()
        .collect();

        // One fixture through every code path: levels, a space, a hosted
        // opening, property sets, georef, a holed profile.
        let text = export(&everything_snapshot());
        for instance in instances(&text) {
            let Some(&arity) = expected.get(instance.entity.as_str()) else {
                panic!("{} is not in the schema table", instance.entity);
            };
            assert_eq!(
                split_top(&instance.attributes).len(),
                arity,
                "#{}={}({})",
                instance.id,
                instance.entity,
                instance.attributes
            );
        }
        for entity in [
            "IFCSPACE",
            "IFCOPENINGELEMENT",
            "IFCDOOR",
            "IFCRELFILLSELEMENT",
            "IFCMAPCONVERSION",
            "IFCSTYLEDITEM",
            "IFCSURFACESTYLERENDERING",
        ] {
            assert!(
                instances(&text).iter().any(|i| i.entity == entity),
                "the fixture was meant to exercise {entity}"
            );
        }
    }

    /// Every `#n` written anywhere in the DATA section names an instance the
    /// file defines, and instance names are unique and ascending.
    #[test]
    fn every_reference_resolves() {
        let text = export(&everything_snapshot());
        let all = instances(&text);
        let mut defined = BTreeSet::new();
        let mut previous = 0;
        for instance in &all {
            assert!(instance.id > previous, "#{} out of order", instance.id);
            previous = instance.id;
            defined.insert(instance.id);
        }
        for instance in &all {
            let mut in_string = false;
            let mut chars = instance.attributes.chars().peekable();
            while let Some(c) = chars.next() {
                if in_string {
                    if c == '\'' {
                        if chars.peek() == Some(&'\'') {
                            chars.next();
                        } else {
                            in_string = false;
                        }
                    }
                    continue;
                }
                match c {
                    '\'' => in_string = true,
                    '#' => {
                        let mut number = String::new();
                        while chars.peek().is_some_and(char::is_ascii_digit) {
                            number.push(chars.next().expect("peeked"));
                        }
                        let id: u32 = number.parse().expect("a reference");
                        assert!(defined.contains(&id), "#{id} is not defined");
                    }
                    _ => {}
                }
            }
        }
    }

    /// The consumer smoke gate (TOOL-228): the committed fixture below IS the
    /// document a consultant's viewer reads, so this test pins its whole
    /// instance census — how many of every entity the file holds, not just
    /// that each is schema-legal. A regression that silently drops a storey,
    /// a property set, the georeference or a layer assignment changes a count
    /// here, where the arity sweep alone stays green. The counts are derived
    /// from the fixture's construction, commented family by family, so a
    /// deliberate fixture change updates one line with its reason beside it.
    #[test]
    fn the_consumer_smoke_fixture_exports_its_pinned_census() {
        let text = export(&everything_snapshot());
        let all = instances(&text);
        let count = |entity: &str| all.iter().filter(|i| i.entity == entity).count();
        let expected: [(&str, usize); 41] = [
            // The backbone: one project, the synthesized site and building,
            // one storey per level (Ground, First), and the aggregation
            // spine project->site->building plus one per storey.
            ("IFCPROJECT", 1),
            ("IFCSITE", 1),
            ("IFCBUILDING", 1),
            ("IFCBUILDINGSTOREY", 2),
            // Aggregation: the spine (project->site, site->building), the
            // building's storeys, Ground's space, the site's level-less
            // space — one relation per non-empty group.
            ("IFCRELAGGREGATES", 5),
            // Elements: slab, wall, opening, door, two spaces, one proxy.
            ("IFCSLAB", 1),
            ("IFCWALL", 1),
            ("IFCOPENINGELEMENT", 1),
            ("IFCDOOR", 1),
            ("IFCSPACE", 2),
            ("IFCBUILDINGELEMENTPROXY", 1),
            // Relations: containment is one relation per non-empty group —
            // Ground's storey holds {slab, room}, First's {wall}, the
            // building catches the level-less proxy. The opening and door
            // relate through voids/fills alone: one void, one fill.
            ("IFCRELCONTAINEDINSPATIALSTRUCTURE", 3),
            ("IFCRELVOIDSELEMENT", 1),
            ("IFCRELFILLSELEMENT", 1),
            // Properties: one pset with two values on the wall, plus one
            // IfcElementQuantity per solid-backed element (slab, wall,
            // opening, door — the two spaces and the proxy are body-less,
            // and a body-less element measures nothing), each defining one
            // more relation (TOOL-268). The names inside are the engine's
            // per-class arm (TOOL-287): the wall carries its side-area pair
            // beside volume and footprint, and the door names its lining
            // dimensions — Area/Height/Width/Perimeter — which is why the
            // area count holds at six while the door drops the volume its
            // opening-shaped solid used to write (volumes 4 -> 3) and adds
            // the three lengths.
            ("IFCELEMENTQUANTITY", 4),
            ("IFCQUANTITYVOLUME", 3),
            ("IFCQUANTITYAREA", 6),
            ("IFCQUANTITYLENGTH", 3),
            ("IFCRELDEFINESBYPROPERTIES", 5),
            ("IFCPROPERTYSET", 1),
            ("IFCPROPERTYSINGLEVALUE", 2),
            // Placement: site + building + 2 storeys + one per element
            // (slab, wall, opening, door, two spaces, proxy) — an element
            // with no representation still places.
            ("IFCLOCALPLACEMENT", 11),
            // Representation: five bodies (the door shares the opening's
            // solid but exports its own shape), each a face set in a shape
            // representation under one product definition shape.
            ("IFCPOLYGONALFACESET", 4),
            ("IFCSHAPEREPRESENTATION", 4),
            ("IFCPRODUCTDEFINITIONSHAPE", 4),
            ("IFCCARTESIANPOINTLIST3D", 4),
            // Colour: two distinct overrides (the slab's green, the wall's
            // translucent), one styled item per painted body.
            ("IFCSTYLEDITEM", 2),
            ("IFCSURFACESTYLE", 2),
            ("IFCSURFACESTYLERENDERING", 2),
            ("IFCCOLOURRGB", 2),
            // Georef, units and the one context.
            ("IFCMAPCONVERSION", 1),
            ("IFCPROJECTEDCRS", 1),
            ("IFCGEOMETRICREPRESENTATIONCONTEXT", 1),
            ("IFCSIUNIT", 3),
            ("IFCUNITASSIGNMENT", 1),
            // Layers: one assignment per level under the default policy.
            ("IFCPRESENTATIONLAYERASSIGNMENT", 2),
            // Axis placements and their points/directions are checked by the
            // arity sweep; the census pins only the families a consumer
            // filters on. $-valued optional attributes never mint instances.
            ("IFCAXIS2PLACEMENT3D", count("IFCAXIS2PLACEMENT3D")),
            ("IFCCARTESIANPOINT", count("IFCCARTESIANPOINT")),
            ("IFCDIRECTION", count("IFCDIRECTION")),
            ("IFCINDEXEDPOLYGONALFACE", count("IFCINDEXEDPOLYGONALFACE")),
            (
                "IFCINDEXEDPOLYGONALFACEWITHVOIDS",
                count("IFCINDEXEDPOLYGONALFACEWITHVOIDS"),
            ),
        ];
        let mut failures = String::new();
        for (entity, want) in expected {
            let got = count(entity);
            if got != want {
                failures.push_str(&format!("\n  {entity}: want {want}, got {got}"));
            }
        }
        assert!(failures.is_empty(), "census drifted:{failures}");
        // The fixture's holed slab exists so this family appears at all —
        // assert it positively, since the census above takes its count as
        // read and a regression to plain faces would otherwise pass.
        assert!(
            all.iter()
                .any(|i| i.entity == "IFCINDEXEDPOLYGONALFACEWITHVOIDS"),
            "the fixture was meant to exercise IFCINDEXEDPOLYGONALFACEWITHVOIDS"
        );
    }

    /// The committed fixture's layers are the DXF plan's layers, name for
    /// name (`TOOL-283`): a consultant filtering the IFC by the layer names
    /// they already know from the plan finds the same split under both
    /// policies, because the two exports name them through the one shared
    /// rule (`layer_names`). The census pins the *count*; this pins the
    /// *names* and their parity with the drafting tier, where the divergence
    /// a second naming rule would cause is the kind that ships silently.
    #[test]
    fn the_consumer_smoke_fixture_s_ifc_layers_are_its_dxf_layers() {
        use super::super::dxf::{export_dxf, DxfOptions};
        let snapshot = everything_snapshot();

        for policy in [LayerPolicy::PerLevel, LayerPolicy::PerClass] {
            let ifc_layers: BTreeSet<String> = layer_assignments(&export_with(&snapshot, policy))
                .into_iter()
                .map(|(name, _)| name)
                .collect();
            let dxf = export_dxf(&snapshot, &[], &DxfOptions::default().with_layers(policy))
                .expect("a plan");
            let dxf_layers: BTreeSet<String> = parse_dxf_tags(&dxf)
                .into_iter()
                .filter(|(code, _)| *code == 8)
                .map(|(_, value)| value)
                .collect();
            // As in `dxf_and_ifc_never_diverge_on_a_documents_layer_names`:
            // the plan adds its own curve and section layers, which are not
            // elements, so the IFC's set is a subset — and here it is a
            // non-empty one, since the fixture holds bodies on two storeys.
            assert!(
                ifc_layers.is_subset(&dxf_layers),
                "policy {policy:?}: IFC {ifc_layers:?} vs DXF {dxf_layers:?}"
            );
            assert!(!ifc_layers.is_empty(), "the fixture exports bodies");
        }

        // The names themselves, under each policy: per-level the two storeys
        // (the fixture's level-less elements are body-less, so the
        // `Unassigned` bucket has nothing to hold), per-class the classes a
        // body was minted for. These are the strings a consultant reads;
        // pinning them is what makes a rename in the shared rule a deliberate
        // act.
        let per_level: Vec<String> = layer_assignments(&export(&snapshot))
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(per_level, ["Ground", "First"]);
        let per_class: BTreeSet<String> =
            layer_assignments(&export_with(&snapshot, LayerPolicy::PerClass))
                .into_iter()
                .map(|(name, _)| name)
                .collect();
        assert_eq!(
            per_class,
            ["Door", "Opening", "Slab", "Wall"]
                .into_iter()
                .map(str::to_string)
                .collect()
        );
    }

    /// The fixture behind the two structural sweeps and the consumer smoke
    /// gate: two levels, a wall and a slab on them, a space on a level, a
    /// level-less space and proxy, a hosted opening, property sets and a
    /// georeference, with a holed profile so `IFCINDEXEDPOLYGONALFACEWITHVOIDS`
    /// appears. This IS the committed document TOOL-228's brief names: any
    /// change to it re-pins the census above in the same commit.
    fn everything_snapshot() -> Snapshot {
        let mut snapshot = Snapshot::default();
        let tol = *snapshot.document.tolerance();

        let ground = snapshot
            .document
            .add_level(Level::new("Ground", 0.0).expect("finite"));
        let first = snapshot
            .document
            .add_level(Level::new("First", 3.0).expect("finite"));

        // A holed slab through the real extrusion path.
        let outer = [
            DVec3::ZERO,
            DVec3::new(8.0, 0.0, 0.0),
            DVec3::new(8.0, 8.0, 0.0),
            DVec3::new(0.0, 8.0, 0.0),
        ];
        let hole = [
            DVec3::new(3.0, 3.0, 0.0),
            DVec3::new(3.0, 5.0, 0.0),
            DVec3::new(5.0, 5.0, 0.0),
            DVec3::new(5.0, 3.0, 0.0),
        ];
        let slab_solid = crate::kernel::ops::extrude::extrude(
            &mut snapshot.topology,
            &crate::kernel::ops::extrude::Profile::polygon(&outer, &[&hole]),
            DVec3::Z * 0.3,
            FeatureId::new(1),
            &tol,
        )
        .expect("a holed slab sweeps");
        let slab = snapshot.document.add_element(ElementClass::Slab);
        let element = snapshot.document.element_mut(slab).expect("live");
        element.set_solid(Some(slab_solid)).expect("authored");
        element.set_name(Some("Holed slab".into()));
        element.set_color_override(Some(GREEN));
        snapshot.document.assign_level(slab, Some(ground));

        // A wall with property sets, on the first level.
        let wall_solid = test_add_box(&mut snapshot, DVec3::new(10.0, 0.0, 3.0), 4.0, 3.0, 2);
        let wall = snapshot.document.add_element(ElementClass::Wall);
        let element = snapshot.document.element_mut(wall).expect("live");
        element.set_solid(Some(wall_solid)).expect("authored");
        element.set_name(Some("Wand mit Öffnung".into()));
        element.set_color_override(Some(TRANSLUCENT));
        let mut set = PropertySet::new("Pset_WallCommon");
        set.set("IsExternal", PropertyValue::boolean(true));
        set.set("Height", PropertyValue::length(3.0).expect("finite"));
        element.add_property_set(set);
        snapshot.document.assign_level(wall, Some(first));

        // A hosted opening voiding the wall, with a door filling it (task
        // `TOOL-216`): the filling element shares the void's solid, as the
        // mint seats it, so the arity sweep exercises `IFCDOOR` and
        // `IFCRELFILLSELEMENT` on a document shaped the way the tool makes one.
        let opening_solid = test_add_box(&mut snapshot, DVec3::new(11.0, 1.0, 4.0), 1.0, 1.0, 3);
        let opening = snapshot.document.add_element(ElementClass::Opening);
        snapshot
            .document
            .element_mut(opening)
            .expect("live")
            .set_solid(Some(opening_solid))
            .expect("authored");
        snapshot.document.assign_level(opening, Some(first));
        snapshot.document.void(wall, opening).expect("legal void");
        let door = snapshot.document.add_element(ElementClass::Door);
        snapshot
            .document
            .element_mut(door)
            .expect("live")
            .set_solid(Some(opening_solid))
            .expect("authored");
        snapshot.document.assign_level(door, Some(first));
        snapshot.document.fill(opening, door).expect("legal fill");

        // A space on a level, a level-less space, a level-less proxy.
        let room = snapshot.document.add_element(ElementClass::Space);
        snapshot.document.assign_level(room, Some(ground));
        snapshot.document.add_element(ElementClass::Space);
        snapshot.document.add_element(ElementClass::Generic);

        snapshot.document.set_georef(MapConversion::new(
            ProjectedCrs::from_epsg(25832),
            512_345.678,
            6_179_876.543,
            42.5,
            3.0,
            4.0,
            1.0,
        ));

        snapshot
    }

    /// A box built through `extrude`, with an explicit feature id so several
    /// can coexist in one topology.
    fn test_add_box(
        snapshot: &mut Snapshot,
        at: DVec3,
        side: f64,
        height: f64,
        feature: u32,
    ) -> crate::kernel::topo::SolidId {
        let square = [
            at,
            at + DVec3::new(side, 0.0, 0.0),
            at + DVec3::new(side, side, 0.0),
            at + DVec3::new(0.0, side, 0.0),
        ];
        let tol = *snapshot.document.tolerance();
        crate::kernel::ops::extrude::extrude(
            &mut snapshot.topology,
            &crate::kernel::ops::extrude::Profile::polygon(&square, &[]),
            DVec3::Z * height,
            FeatureId::new(feature),
            &tol,
        )
        .expect("a closed square sweeps")
    }

    // ---- geometry and volumes ----

    /// §6.3: element volumes in the IFC match the kernel's. The coordinates
    /// are exact f64 transcriptions, so the agreement is to rounding noise,
    /// not to a mesh approximation.
    #[test]
    fn the_face_set_volume_is_the_kernel_volume() {
        assert_volume_matches(&box_snapshot());

        // A holed prism: the hole pierces the caps, so the caps write
        // IFCINDEXEDPOLYGONALFACEWITHVOIDS and the walls double.
        let (topology, solid) = test_shapes::prism(
            &[
                DVec2::ZERO,
                DVec2::new(6.0, 0.0),
                DVec2::new(6.0, 6.0),
                DVec2::new(0.0, 6.0),
            ],
            &[&test_shapes::hole(
                DVec2::new(2.0, 2.0),
                DVec2::new(4.0, 4.0),
            )],
            3.0,
        );
        let snapshot = snapshot_of(topology, solid);
        assert!(export(&snapshot).contains("IFCINDEXEDPOLYGONALFACEWITHVOIDS("));
        assert_volume_matches(&snapshot);

        // An enclosed cavity: the void shell's faces join the set and their
        // fans subtract.
        let (topology, solid) = test_shapes::box_with_void();
        assert_volume_matches(&snapshot_of(topology, solid));
    }

    /// The far-placed fixture (`0.4i`): model coordinates are written
    /// absolutely, in f64, so distance from the origin costs nothing a
    /// divergence sum cannot recover.
    #[test]
    fn a_far_placed_solid_keeps_its_volume_and_its_coordinates() {
        let far = DVec3::new(8_000.0, -6_000.0, 40.0);
        let snapshot = snapshot_with(far, 4.0, 3.0);
        assert_volume_matches(&snapshot);
        assert!(export(&snapshot).contains("8000.0"));
    }

    /// Winding: the box's face set must enclose *positive* volume — outer
    /// loops counter-clockwise seen from outside, per the schema's note —
    /// and the cavity fixture strictly less than its outer block.
    #[test]
    fn winding_encloses_positive_volume_and_voids_subtract() {
        assert!(face_set_volume(&export(&box_snapshot())) > 0.0);

        let (topology, solid) = test_shapes::box_with_void();
        let outer_alone = 4.0 * 4.0 * 4.0;
        let with_void = face_set_volume(&export(&snapshot_of(topology, solid)));
        assert!(
            with_void > 0.0 && with_void < outer_alone,
            "cavity volume {with_void} against outer {outer_alone}"
        );
    }

    /// An element with no solid still exports — name, class, psets are BIM
    /// data — just with no representation.
    #[test]
    fn an_element_without_geometry_exports_without_a_representation() {
        let mut snapshot = box_snapshot();
        let empty = snapshot.document.add_element(ElementClass::Space);
        snapshot
            .document
            .element_mut(empty)
            .expect("live")
            .set_name(Some("Unbuilt room".into()));
        let text = export(&snapshot);
        let all = instances(&text);
        let space = find(&all, "IFCSPACE");
        let attrs = split_top(&space.attributes);
        assert_eq!(attrs[2], "'Unbuilt room'");
        assert_eq!(attrs[6], "$", "no representation");
    }

    /// Hiding is a document fact every consumer walk honours; the BIM tier is
    /// one more reader of the same predicate.
    #[test]
    fn a_hidden_element_is_not_exported() {
        let mut snapshot = box_snapshot();
        let id = only_element(&snapshot);
        assert!(snapshot
            .document
            .element_mut(id)
            .expect("live")
            .set_visible(false));
        let text = export(&snapshot);
        assert!(!text.contains("IFCWALL("));
        assert!(!text.contains("IFCRELCONTAINEDINSPATIALSTRUCTURE("));
    }

    // ---- spatial structure ----

    /// Storeys carry their level's name and elevation; a levelled element is
    /// contained in its storey, a level-less one in the building.
    #[test]
    fn elements_attach_to_their_storey_and_the_building_catches_the_rest() {
        let mut snapshot = box_snapshot();
        let level = snapshot
            .document
            .add_level(Level::new("First floor", 3.0).expect("finite"));
        let wall = only_element(&snapshot);
        snapshot.document.assign_level(wall, Some(level));
        let loose = snapshot.document.add_element(ElementClass::Generic);
        let solid = test_add_box(&mut snapshot, DVec3::new(20.0, 0.0, 0.0), 1.0, 1.0, 9);
        snapshot
            .document
            .element_mut(loose)
            .expect("live")
            .set_solid(Some(solid))
            .expect("authored");

        let text = export(&snapshot);
        let all = instances(&text);
        let storey = find(&all, "IFCBUILDINGSTOREY");
        let storey_attrs = split_top(&storey.attributes);
        assert_eq!(storey_attrs[2], "'First floor'");
        assert_eq!(storey_attrs[9], "3.0");

        let wall_id = find(&all, "IFCWALL").id;
        let proxy_id = find(&all, "IFCBUILDINGELEMENTPROXY").id;
        let building_id = find(&all, "IFCBUILDING").id;
        let containments: Vec<Vec<String>> = all
            .iter()
            .filter(|i| i.entity == "IFCRELCONTAINEDINSPATIALSTRUCTURE")
            .map(|i| split_top(&i.attributes))
            .collect();
        assert_eq!(containments.len(), 2);
        assert!(containments
            .iter()
            .any(|a| a[4] == format!("(#{wall_id})") && a[5] == format!("#{}", storey.id)));
        assert!(containments
            .iter()
            .any(|a| a[4] == format!("(#{proxy_id})") && a[5] == format!("#{building_id}")));
    }

    /// The storey sits at its elevation and the element's relative placement
    /// subtracts it, so the composed absolute placement is the element's own
    /// — which is what keeps the face set's model coordinates honest.
    #[test]
    fn storey_relative_placement_composes_back_to_the_model_frame() {
        let mut snapshot = box_snapshot();
        let level = snapshot
            .document
            .add_level(Level::new("First", 3.0).expect("finite"));
        snapshot
            .document
            .assign_level(only_element(&snapshot), Some(level));
        let text = export(&snapshot);
        assert!(
            text.contains("IFCCARTESIANPOINT((0.0,0.0,3.0))"),
            "storey at +3"
        );
        assert!(
            text.contains("IFCCARTESIANPOINT((0.0,0.0,-3.0))"),
            "element at -3 relative, composing to identity"
        );
    }

    /// IfcSpace aggregates into the spatial structure rather than being
    /// contained by it — into its storey when levelled, into the site when
    /// not (the schema's own list of permitted parents; the building is not
    /// one).
    #[test]
    fn spaces_aggregate_into_storey_or_site() {
        let mut snapshot = Snapshot::default();
        let level = snapshot
            .document
            .add_level(Level::new("Ground", 0.0).expect("finite"));
        let room = snapshot.document.add_element(ElementClass::Space);
        snapshot.document.assign_level(room, Some(level));
        snapshot.document.add_element(ElementClass::Space);

        let text = export(&snapshot);
        let all = instances(&text);
        let storey_id = find(&all, "IFCBUILDINGSTOREY").id;
        let site_id = find(&all, "IFCSITE").id;
        let spaces: Vec<u32> = all
            .iter()
            .filter(|i| i.entity == "IFCSPACE")
            .map(|i| i.id)
            .collect();
        assert_eq!(spaces.len(), 2);
        let aggregations: Vec<Vec<String>> = all
            .iter()
            .filter(|i| i.entity == "IFCRELAGGREGATES")
            .map(|i| split_top(&i.attributes))
            .collect();
        assert!(aggregations
            .iter()
            .any(|a| a[4] == format!("#{storey_id}") && a[5] == format!("(#{})", spaces[0])));
        assert!(aggregations
            .iter()
            .any(|a| a[4] == format!("#{site_id}") && a[5] == format!("(#{})", spaces[1])));
        assert!(!text.contains("IFCRELCONTAINEDINSPATIALSTRUCTURE("));
    }

    /// A `Site` element exports as `IfcSite` with that entity's own arity —
    /// not a building-element-shaped record with the wrong attribute count
    /// (`F9c`) — and aggregates to the site backbone, beside the level-less
    /// spaces, rather than into a storey or the building's containment.
    #[test]
    fn a_site_element_exports_as_an_ifc_site_on_the_site() {
        let mut snapshot = box_snapshot();
        let ground = snapshot.document.add_element(ElementClass::Site);
        let solid = test_add_box(&mut snapshot, DVec3::new(30.0, 30.0, 1.0), 1.0, 1.0, 11);
        snapshot
            .document
            .element_mut(ground)
            .expect("live")
            .set_solid(Some(solid))
            .expect("authored");

        let text = export(&snapshot);
        let all = instances(&text);
        // Two `IfcSite` records: the synthesized spatial backbone's and the
        // element's. The element's carries the fourteen attributes IFC4 Add2
        // TC1 gives the entity — pinned by the arity test's table.
        let sites: Vec<&Instance> = all.iter().filter(|i| i.entity == "IFCSITE").collect();
        assert_eq!(sites.len(), 2, "{text}");
        for site in &sites {
            assert_eq!(
                split_top(&site.attributes).len(),
                14,
                "#{}={}({})",
                site.id,
                site.entity,
                site.attributes
            );
        }

        // The element aggregates to the backbone site and is contained
        // nowhere — terrain is not inside the building it surrounds. The
        // backbone site is the one the project aggregates; the element's id
        // must appear in some aggregation's related list off a site.
        let site_ids: Vec<u32> = sites.iter().map(|i| i.id).collect();
        let aggregations: Vec<Vec<String>> = all
            .iter()
            .filter(|i| i.entity == "IFCRELAGGREGATES")
            .map(|i| split_top(&i.attributes))
            .collect();
        let aggregated_to_a_site = |id: u32| {
            aggregations.iter().any(|a| {
                site_ids.iter().any(|s| a[4] == format!("#{s}")) && a[5].contains(&format!("#{id}"))
            })
        };
        assert!(
            site_ids.iter().any(|&id| aggregated_to_a_site(id)),
            "one site record carries the other: {text}"
        );
        for containment in all
            .iter()
            .filter(|i| i.entity == "IFCRELCONTAINEDINSPATIALSTRUCTURE")
        {
            for id in &site_ids {
                assert!(
                    !split_top(&containment.attributes)[4].contains(&format!("#{id}")),
                    "a site element is not contained: {text}"
                );
            }
        }
    }

    /// A hosted opening participates through IfcRelVoidsElement alone — never
    /// contained — which is IFC's convention for voids.
    #[test]
    fn a_hosted_opening_voids_its_host_and_is_not_contained() {
        let mut snapshot = box_snapshot();
        let wall = only_element(&snapshot);
        let solid = test_add_box(&mut snapshot, DVec3::new(1.0, 1.0, 1.0), 1.0, 1.0, 5);
        let opening = snapshot.document.add_element(ElementClass::Opening);
        snapshot
            .document
            .element_mut(opening)
            .expect("live")
            .set_solid(Some(solid))
            .expect("authored");
        snapshot.document.void(wall, opening).expect("legal");

        let text = export(&snapshot);
        let all = instances(&text);
        let wall_id = find(&all, "IFCWALL").id;
        let opening_id = find(&all, "IFCOPENINGELEMENT").id;
        let voids = find(&all, "IFCRELVOIDSELEMENT");
        let attrs = split_top(&voids.attributes);
        assert_eq!(attrs[4], format!("#{wall_id}"));
        assert_eq!(attrs[5], format!("#{opening_id}"));
        for containment in all
            .iter()
            .filter(|i| i.entity == "IFCRELCONTAINEDINSPATIALSTRUCTURE")
        {
            assert!(
                !split_top(&containment.attributes)[4].contains(&format!("#{opening_id}")),
                "the opening must not also be contained"
            );
        }
    }

    /// The door/window contract whole (task `TOOL-216`): the opening keeps its
    /// `IFCRELVOIDSELEMENT` against the host, the door relates to the opening
    /// by `IFCRELFILLSELEMENT`, and neither the opening nor the hosted door is
    /// contained — containment is unchanged for everything else.
    #[test]
    fn a_door_fills_its_opening_which_keeps_its_void_and_neither_is_contained() {
        let mut snapshot = box_snapshot();
        let wall = only_element(&snapshot);
        let opening_solid = test_add_box(&mut snapshot, DVec3::new(0.2, 0.2, 0.0), 0.4, 1.0, 5);
        let opening = snapshot.document.add_element(ElementClass::Opening);
        snapshot
            .document
            .element_mut(opening)
            .expect("live")
            .set_solid(Some(opening_solid))
            .expect("authored");
        snapshot.document.void(wall, opening).expect("legal");
        let door = snapshot.document.add_element(ElementClass::Door);
        snapshot
            .document
            .element_mut(door)
            .expect("live")
            .set_solid(Some(opening_solid))
            .expect("authored");
        snapshot
            .document
            .element_mut(door)
            .expect("live")
            .set_name(Some("D1".to_string()));
        snapshot.document.fill(opening, door).expect("legal");

        let text = export(&snapshot);
        let all = instances(&text);
        let wall_id = find(&all, "IFCWALL").id;
        let opening_id = find(&all, "IFCOPENINGELEMENT").id;
        let door_id = find(&all, "IFCDOOR").id;

        // The void is intact: the opening still voids the host.
        let voids = find(&all, "IFCRELVOIDSELEMENT");
        let attrs = split_top(&voids.attributes);
        assert_eq!(attrs[4], format!("#{wall_id}"));
        assert_eq!(attrs[5], format!("#{opening_id}"));

        // The fills relation is present: opening relating, door related, and
        // the door's Name rides its own entity.
        let fills = find(&all, "IFCRELFILLSELEMENT");
        let attrs = split_top(&fills.attributes);
        assert_eq!(attrs[4], format!("#{opening_id}"));
        assert_eq!(attrs[5], format!("#{door_id}"));
        assert_eq!(split_top(&find(&all, "IFCDOOR").attributes)[2], "'D1'");

        // Containment is unchanged: neither the hosted opening nor its hosted
        // door is contained — each participates through its relation alone.
        for containment in all
            .iter()
            .filter(|i| i.entity == "IFCRELCONTAINEDINSPATIALSTRUCTURE")
        {
            let related = split_top(&containment.attributes)[4].clone();
            for id in [opening_id, door_id] {
                assert!(
                    !related.contains(&format!("#{id}")),
                    "a hosted opening or door is not contained: {text}"
                );
            }
        }
    }

    /// The TOOL-280 contract, end to end: a **`Door` command run** — the
    /// tool the user actually drives, not a hand-built document — mints the
    /// opening and the door filling it in one commit, and the export of what
    /// it drew shows `IFCDOOR` + `IFCRELFILLSELEMENT` beside the opening's
    /// `IFCOPENINGELEMENT` + `IFCRELVOIDSELEMENT`. This is the test TOOL-216's
    /// brief was one tool-wiring short of: the same export assertions as the
    /// hand-built pair above, reached through the tool's own two mints.
    #[test]
    fn a_drawn_door_exports_the_door_filling_its_opening() {
        use crate::command::session::Answer;
        use crate::command::tools::{Door, FeatureSeq, Pick, Tool, WallTool, Workspace};

        // A 5 m x 0.2 m x 3 m wall drawn through the real `Wall` tool, then a
        // `Door` run: the host clicked at the axis's midpoint at floor
        // height, the along-distance typed — the exact sentence a user
        // drives, and the document TOOL-280's commit leaves.
        let mut snapshot = Snapshot::default();
        let mut features = FeatureSeq::new();
        {
            let tol = *snapshot.document.tolerance();
            let mut workspace = Workspace {
                state: &mut snapshot,
                features: &mut features,
                tol,
            };
            let mut wall = WallTool::default();
            wall.set_context(crate::cplane::CPlane::world());
            wall.advance(&Answer::Point(DVec3::ZERO));
            wall.advance(&Answer::Point(DVec3::new(5.0, 0.0, 0.0)));
            assert!(matches!(
                wall.commit(&mut workspace),
                Ok(crate::command::tools::Effect::Model)
            ));
            let host = workspace
                .state
                .document
                .elements()
                .next()
                .map(|(id, _)| id)
                .expect("one wall");
            let mut door = Door::default();
            door.set_pick(Pick::Element {
                element: host,
                at: DVec3::new(2.5, 0.0, 0.0),
            });
            door.advance(&Answer::Point(DVec3::new(2.5, 0.0, 0.0)));
            door.advance(&Answer::Number(2.5));
            assert!(matches!(
                door.commit(&mut workspace),
                Ok(crate::command::tools::Effect::Model)
            ));
        }

        let text = export(&snapshot);
        let all = instances(&text);
        let wall_id = find(&all, "IFCWALL").id;
        let opening_id = find(&all, "IFCOPENINGELEMENT").id;
        let door_id = find(&all, "IFCDOOR").id;
        // The void: the opening voids the wall the run cut.
        let voids = find(&all, "IFCRELVOIDSELEMENT");
        let attrs = split_top(&voids.attributes);
        assert_eq!(attrs[4], format!("#{wall_id}"));
        assert_eq!(attrs[5], format!("#{opening_id}"));
        // The fill: the door the same run minted fills the opening.
        let fills = find(&all, "IFCRELFILLSELEMENT");
        let attrs = split_top(&fills.attributes);
        assert_eq!(attrs[4], format!("#{opening_id}"));
        assert_eq!(attrs[5], format!("#{door_id}"));
    }

    /// A window is the other filling class, on exactly the door's rule.
    #[test]
    fn a_window_fills_its_opening_and_exports_as_an_ifc_window() {
        let mut snapshot = box_snapshot();
        let wall = only_element(&snapshot);
        let solid = test_add_box(&mut snapshot, DVec3::new(0.2, 0.2, 0.9), 0.4, 1.0, 5);
        let opening = snapshot.document.add_element(ElementClass::Opening);
        snapshot
            .document
            .element_mut(opening)
            .expect("live")
            .set_solid(Some(solid))
            .expect("authored");
        snapshot.document.void(wall, opening).expect("legal");
        let window = snapshot.document.add_element(ElementClass::Window);
        snapshot
            .document
            .element_mut(window)
            .expect("live")
            .set_solid(Some(solid))
            .expect("authored");
        snapshot.document.fill(opening, window).expect("legal");

        let text = export(&snapshot);
        let all = instances(&text);
        let opening_id = find(&all, "IFCOPENINGELEMENT").id;
        let window_id = find(&all, "IFCWINDOW").id;
        let fills = find(&all, "IFCRELFILLSELEMENT");
        let attrs = split_top(&fills.attributes);
        assert_eq!(attrs[4], format!("#{opening_id}"));
        assert_eq!(attrs[5], format!("#{window_id}"));
    }

    /// The GlobalIds of the two relationships are stable functions of the
    /// document id and the arena identities they are keyed on: the voids edge
    /// by the opening's, the fills edge by the filling element's — so the same
    /// document under the same id exports byte-identical ids, and a door that
    /// re-fills the same opening keeps its own.
    #[test]
    fn the_voids_and_fills_global_ids_are_stable_across_exports() {
        let build = || {
            let mut snapshot = box_snapshot();
            let wall = only_element(&snapshot);
            let solid = test_add_box(&mut snapshot, DVec3::new(0.2, 0.2, 0.0), 0.4, 1.0, 5);
            let opening = snapshot.document.add_element(ElementClass::Opening);
            snapshot
                .document
                .element_mut(opening)
                .expect("live")
                .set_solid(Some(solid))
                .expect("authored");
            snapshot.document.void(wall, opening).expect("legal");
            let door = snapshot.document.add_element(ElementClass::Door);
            snapshot
                .document
                .element_mut(door)
                .expect("live")
                .set_solid(Some(solid))
                .expect("authored");
            snapshot.document.fill(opening, door).expect("legal");
            snapshot
        };
        let first = export(&build());
        let second = export(&build());
        let guid_of = |text: &str, entity: &str| {
            let all = instances(text);
            split_top(&find(&all, entity).attributes)[0].clone()
        };
        assert_eq!(
            guid_of(&first, "IFCRELVOIDSELEMENT"),
            guid_of(&second, "IFCRELVOIDSELEMENT")
        );
        assert_eq!(
            guid_of(&first, "IFCRELFILLSELEMENT"),
            guid_of(&second, "IFCRELFILLSELEMENT")
        );
        // And the two relationships' ids differ from each other — distinct
        // derivation tags, so no collision by construction of the inputs.
        assert_ne!(
            guid_of(&first, "IFCRELVOIDSELEMENT"),
            guid_of(&first, "IFCRELFILLSELEMENT")
        );
    }

    // ---- data ----

    /// Property sets transcribe with their IFC value types, and the defining
    /// relationship points at the element.
    #[test]
    fn property_sets_transcribe_with_typed_values() {
        let mut snapshot = box_snapshot();
        let id = only_element(&snapshot);
        let mut set = PropertySet::new("Pset_WallCommon");
        set.set("IsExternal", PropertyValue::boolean(true));
        set.set("Height", PropertyValue::length(3.5).expect("finite"));
        set.set("GrossArea", PropertyValue::area(12.0).expect("finite"));
        set.set("GrossVolume", PropertyValue::volume(48.0).expect("finite"));
        set.set("Panels", PropertyValue::count(3));
        set.set("UValue", PropertyValue::number(0.3).expect("finite"));
        set.set("Note", PropertyValue::text("load-bearing"));
        snapshot
            .document
            .element_mut(id)
            .expect("live")
            .add_property_set(set);

        let text = export(&snapshot);
        for needle in [
            "IFCBOOLEAN(.T.)",
            "IFCLENGTHMEASURE(3.5)",
            "IFCAREAMEASURE(12.0)",
            "IFCVOLUMEMEASURE(48.0)",
            "IFCCOUNTMEASURE(3)",
            "IFCREAL(0.3)",
            "IFCTEXT('load-bearing')",
        ] {
            assert!(text.contains(needle), "missing {needle}");
        }
        let all = instances(&text);
        let wall_id = find(&all, "IFCWALL").id;
        let pset = find(&all, "IFCPROPERTYSET");
        assert_eq!(split_top(&pset.attributes)[2], "'Pset_WallCommon'");
        let defines = find(&all, "IFCRELDEFINESBYPROPERTIES");
        let attrs = split_top(&defines.attributes);
        assert_eq!(attrs[4], format!("(#{wall_id})"));
        assert_eq!(attrs[5], format!("#{}", pset.id));
    }

    // ---- quantities (TOOL-268) ----

    /// The quantity set `element`'s entity defines: the `IfcElementQuantity`
    /// among its defined property definitions — an element with authored
    /// psets defines both, and only the entity type tells them apart.
    fn quantity_set_of<'a>(
        all: &'a [Instance],
        by_id: &BTreeMap<u32, &'a Instance>,
        element: &'a Instance,
    ) -> &'a Instance {
        all.iter()
            .filter(|i| i.entity == "IFCRELDEFINESBYPROPERTIES")
            .filter(|i| split_top(&i.attributes)[4] == format!("(#{})", element.id))
            .map(|i| {
                by_id[&split_top(&i.attributes)[5]
                    .trim_start_matches('#')
                    .parse()
                    .expect("an id")]
            })
            .find(|i| i.entity == "IFCELEMENTQUANTITY")
            .unwrap_or_else(|| panic!("{} defines no quantity set", element.entity))
    }

    /// A quantity set's `(name, value)` pairs, in written order.
    fn quantities_of(set: &Instance, by_id: &BTreeMap<u32, &Instance>) -> Vec<(String, f64)> {
        let attrs = split_top(&set.attributes);
        split_top(strip_parens(&attrs[4]))
            .iter()
            .map(|reference| {
                let q: &Instance = by_id[&reference
                    .trim_start_matches('#')
                    .parse()
                    .expect("a quantity id")];
                let qattrs = split_top(&q.attributes);
                let name = qattrs[0]
                    .strip_prefix('\'')
                    .and_then(|n| n.strip_suffix('\''))
                    .expect("a string name")
                    .to_string();
                let typed = qattrs[3]
                    .strip_prefix("IFCAREAMEASURE(")
                    .or_else(|| qattrs[3].strip_prefix("IFCVOLUMEMEASURE("))
                    .or_else(|| qattrs[3].strip_prefix("IFCLENGTHMEASURE("))
                    .and_then(|v| v.strip_suffix(')'))
                    .unwrap_or_else(|| panic!("{} is not an area, volume or length", qattrs[3]));
                (name, typed.parse().expect("a real"))
            })
            .collect()
    }

    /// A hand-cut wall exports a `NetSideArea` that IS the engine's own
    /// number — the wall's gross less the opening's facade cut — and the
    /// pair lands on the wall's `Qto_WallBaseQuantities`, defined against the
    /// wall's entity. This is the brief's pinned case: the exporter is the
    /// engine's consumer, never a second measurer.
    #[test]
    fn a_cut_wall_exports_the_engines_net_and_gross_side_areas() {
        let mut snapshot = Snapshot::default();
        // A wall-shaped box: 6 m long, 0.3 m thick, 3 m high, swept as one
        // square-profile ring at a time — `test_add_box` sweeps a square, so
        // the wall is the 6 x 0.3 ring risen 3 m.
        let wall_solid = {
            let ring = [
                DVec3::ZERO,
                DVec3::new(6.0, 0.0, 0.0),
                DVec3::new(6.0, 0.3, 0.0),
                DVec3::new(0.0, 0.3, 0.0),
            ];
            let tol = *snapshot.document.tolerance();
            crate::kernel::ops::extrude::extrude(
                &mut snapshot.topology,
                &crate::kernel::ops::extrude::Profile::polygon(&ring, &[]),
                DVec3::Z * 3.0,
                FeatureId::new(1),
                &tol,
            )
            .expect("a wall profile sweeps")
        };
        let wall = snapshot.document.add_element(ElementClass::Wall);
        snapshot
            .document
            .element_mut(wall)
            .expect("live")
            .set_solid(Some(wall_solid))
            .expect("authored");
        // A 1 m wide, 0.3 m thick (the wall's own), 2 m high door void: its
        // facade cut is 1 x 2 = 2 m² off the wall's 20.7 m² gross.
        let door_solid = {
            let ring = [
                DVec3::new(2.0, 0.0, 0.0),
                DVec3::new(3.0, 0.0, 0.0),
                DVec3::new(3.0, 0.3, 0.0),
                DVec3::new(2.0, 0.3, 0.0),
            ];
            let tol = *snapshot.document.tolerance();
            crate::kernel::ops::extrude::extrude(
                &mut snapshot.topology,
                &crate::kernel::ops::extrude::Profile::polygon(&ring, &[]),
                DVec3::Z * 2.0,
                FeatureId::new(2),
                &tol,
            )
            .expect("a door profile sweeps")
        };
        let door = snapshot.document.add_element(ElementClass::Opening);
        snapshot
            .document
            .element_mut(door)
            .expect("live")
            .set_solid(Some(door_solid))
            .expect("authored");
        snapshot.document.void(wall, door).expect("legal void");

        let engine = crate::model::element_quantities(
            &snapshot.document,
            &snapshot.topology,
            wall,
            wall_solid,
        )
        .expect("the engine measures the wall");
        let engine_wall = engine.wall.expect("the wall arm");
        let engine_net = engine_wall.net_area.magnitude().expect("an area");
        let engine_gross = engine_wall.gross_area.magnitude().expect("an area");
        assert!(
            (engine_net - 18.7).abs() < 1e-9,
            "the fixture's own arithmetic: {engine_net}"
        );

        let text = export(&snapshot);
        let all = instances(&text);
        let by_id: BTreeMap<u32, &Instance> = all.iter().map(|i| (i.id, i)).collect();
        let set = quantity_set_of(&all, &by_id, find(&all, "IFCWALL"));
        let attrs = split_top(&set.attributes);
        assert_eq!(attrs[2], "'Qto_WallBaseQuantities'");
        let quantities = quantities_of(set, &by_id);
        let read = |name: &str| {
            quantities
                .iter()
                .find(|(n, _)| n == name)
                .unwrap_or_else(|| panic!("no {name} in {quantities:?}"))
                .1
        };
        assert_eq!(read("NetSideArea"), engine_net);
        assert_eq!(read("GrossSideArea"), engine_gross);
        assert_eq!(
            read("NetVolume"),
            engine.volume.magnitude().expect("a volume")
        );
        assert_eq!(
            read("NetFootprintArea"),
            engine.footprint_area.magnitude().expect("an area")
        );
    }

    /// Every solid-backed armed class maps to its own
    /// `Qto_<Class>BaseQuantities` — the pinned mapping table — and the set
    /// is defined against that class's entity. The names inside each set are
    /// the engine's own per-class arm (TOOL-287), asserted here class by
    /// class so the file's vocabulary is pinned, not just its structure.
    #[test]
    fn each_physical_class_exports_its_own_qto_set() {
        let text = export(&everything_snapshot());
        let all = instances(&text);
        let by_id: BTreeMap<u32, &Instance> = all.iter().map(|i| (i.id, i)).collect();
        for (entity, qto) in [
            ("IFCSLAB", "Qto_SlabBaseQuantities"),
            ("IFCWALL", "Qto_WallBaseQuantities"),
            ("IFCOPENINGELEMENT", "Qto_OpeningElementBaseQuantities"),
            ("IFCDOOR", "Qto_DoorBaseQuantities"),
        ] {
            let set = quantity_set_of(&all, &by_id, find(&all, entity));
            assert_eq!(
                split_top(&set.attributes)[2],
                format!("'{qto}'"),
                "{entity}'s quantity set"
            );
        }
        // The per-class names against the QTO standard: the wall keeps its
        // pinned four, the slab's plan extent is NetArea (no footprint), the
        // opening carries its void's pair, and the door — filling the
        // opening's 1 x 1 x 1 solid — names its lining dimensions and no
        // volume.
        let names_of = |entity: &str| {
            quantities_of(quantity_set_of(&all, &by_id, find(&all, entity)), &by_id)
                .into_iter()
                .map(|(n, _)| n)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names_of("IFCWALL"),
            [
                "NetVolume",
                "NetFootprintArea",
                "GrossSideArea",
                "NetSideArea"
            ]
        );
        assert_eq!(names_of("IFCSLAB"), ["NetVolume", "NetArea"]);
        assert_eq!(names_of("IFCOPENINGELEMENT"), ["Volume", "Area"]);
        assert_eq!(
            names_of("IFCDOOR"),
            ["Area", "Height", "Width", "Perimeter"]
        );
    }

    /// A column's and a beam's swept profile is named `CrossSectionArea`,
    /// not a footprint — pinned on boxes through the export, against the
    /// engine's own footprint number, so the alias can never drift from the
    /// measurement it names.
    #[test]
    fn a_column_and_a_beam_export_cross_section_area() {
        for class in [ElementClass::Column, ElementClass::Beam] {
            let mut snapshot = Snapshot::default();
            let solid = test_add_box(&mut snapshot, DVec3::ZERO, 0.4, 2.5, 1);
            let id = snapshot.document.add_element(class);
            snapshot
                .document
                .element_mut(id)
                .expect("live")
                .set_solid(Some(solid))
                .expect("authored");
            let text = export(&snapshot);
            let all = instances(&text);
            let by_id: BTreeMap<u32, &Instance> = all.iter().map(|i| (i.id, i)).collect();
            let entity = match class {
                ElementClass::Column => find(&all, "IFCCOLUMN"),
                ElementClass::Beam => find(&all, "IFCBEAM"),
                _ => unreachable!(),
            };
            let set = quantity_set_of(&all, &by_id, entity);
            let quantities = quantities_of(set, &by_id);
            let names: Vec<_> = quantities.iter().map(|(n, _)| n.as_str()).collect();
            assert_eq!(names, ["NetVolume", "CrossSectionArea"], "{class:?}");
            let cross_section = quantities
                .iter()
                .find(|(n, _)| n == "CrossSectionArea")
                .expect("named")
                .1;
            let engine =
                crate::model::element_quantities(&snapshot.document, &snapshot.topology, id, solid)
                    .expect("measured");
            assert_eq!(
                cross_section,
                engine.footprint_area.magnitude().expect("an area"),
                "{class:?}'s CrossSectionArea aliases the engine's footprint"
            );
        }
    }

    /// A class with no base set in the quantity standard exports no
    /// `IfcElementQuantity` at all — not an empty one, not a guessed one. A
    /// body-less element measures nothing either: the export is a read of
    /// the live solid, and there is none to read.
    #[test]
    fn a_class_with_no_arm_and_an_element_with_no_solid_export_no_quantities() {
        let mut snapshot = Snapshot::default();
        snapshot.document.add_element(ElementClass::Space);
        let text = export(&snapshot);
        assert!(!text.contains("IFCELEMENTQUANTITY("));
        assert!(!text.contains("IFCQUANTITYAREA("));

        // And a site element WITH a solid: measured by the engine, armed by
        // no standard set — the honest export is still silence, not a wrong
        // name.
        let mut snapshot = Snapshot::default();
        let solid = test_add_box(&mut snapshot, DVec3::ZERO, 4.0, 1.0, 1);
        let site = snapshot.document.add_element(ElementClass::Site);
        snapshot
            .document
            .element_mut(site)
            .expect("live")
            .set_solid(Some(solid))
            .expect("authored");
        let text = export(&snapshot);
        assert!(!text.contains("IFCELEMENTQUANTITY("), "{text}");
    }

    /// A quantity set's GlobalId shares the psets' ordinal counter under its
    /// own derivation tag, so the two families never collide — pinned here
    /// head-to-head on one wall, and in the uniqueness sweep's rooted table.
    #[test]
    fn a_quantity_set_globalid_cannot_collide_with_a_psets() {
        let mut snapshot = box_snapshot();
        let wall = only_element(&snapshot);
        snapshot
            .document
            .element_mut(wall)
            .expect("live")
            .add_property_set({
                let mut set = PropertySet::new("Pset_WallCommon");
                set.set("IsExternal", PropertyValue::boolean(true));
                set
            });
        let text = export(&snapshot);
        let all = instances(&text);
        let by_id: BTreeMap<u32, &Instance> = all.iter().map(|i| (i.id, i)).collect();
        let pset = find(&all, "IFCPROPERTYSET");
        let qto = quantity_set_of(&all, &by_id, find(&all, "IFCWALL"));
        assert_ne!(
            split_top(&pset.attributes)[0],
            split_top(&qto.attributes)[0],
            "distinct derivation tags, one ordinal space"
        );
    }

    /// The georeference writes back exactly the stored numbers — the axis
    /// pair unnormalised, because `MapConversion` preserves what it was given
    /// precisely so an export round-trips an import.
    #[test]
    fn the_georeference_is_written_back_exactly_as_stored() {
        let mut snapshot = box_snapshot();
        snapshot.document.set_georef(MapConversion::new(
            ProjectedCrs::from_epsg(25832),
            512_345.678,
            6_179_876.543,
            42.5,
            3.0,
            4.0,
            0.999_6,
        ));
        let text = export(&snapshot);
        let all = instances(&text);
        let crs = find(&all, "IFCPROJECTEDCRS");
        assert_eq!(split_top(&crs.attributes)[0], "'EPSG:25832'");
        let map = find(&all, "IFCMAPCONVERSION");
        let attrs = split_top(&map.attributes);
        assert_eq!(
            &attrs[2..],
            ["512345.678", "6179876.543", "42.5", "3.0", "4.0", "0.9996"]
        );
        let context_id = find(&all, "IFCGEOMETRICREPRESENTATIONCONTEXT").id;
        assert_eq!(attrs[0], format!("#{context_id}"));

        assert!(!export(&box_snapshot()).contains("IFCMAPCONVERSION"));
    }

    /// Storage is metres and the units block says so: SI, no conversion.
    #[test]
    fn the_units_block_declares_si_metres() {
        let text = export(&box_snapshot());
        assert!(text.contains("IFCSIUNIT(*,.LENGTHUNIT.,$,.METRE.)"));
        assert!(text.contains("IFCSIUNIT(*,.AREAUNIT.,$,.SQUARE_METRE.)"));
        assert!(text.contains("IFCSIUNIT(*,.VOLUMEUNIT.,$,.CUBIC_METRE.)"));
    }

    /// A name survives the trip out in Part 21's own encoding.
    #[test]
    fn names_escape_rather_than_break_the_record() {
        let text = export(&named(Some("Wand mit Öffnung")));
        assert!(text.contains("'Wand mit \\X2\\00D6\\X0\\ffnung'"));
        let unnamed = export(&named(None));
        let all = instances(&unnamed);
        assert_eq!(split_top(&find(&all, "IFCWALL").attributes)[2], "$");
    }

    // ---- colour (`F6c`) ----

    /// The colour `element.rs` and `gltf.rs` both use in their own tests, so
    /// the two exporters' expectations can be read side by side.
    const GREEN: [u8; 4] = [0x2e, 0x9f, 0x4a, 0xff];

    /// The same hue at half coverage, which is the only case that exercises
    /// the transparency attribute at all.
    const TRANSLUCENT: [u8; 4] = [0x2e, 0x9f, 0x4a, 128];

    /// A second, unmistakably different colour, for the dedup sweep.
    const RED: [u8; 4] = [0xb2, 0x3f, 0x1f, 0xff];

    /// [`box_snapshot`] with its wall painted `color`.
    fn painted(color: [u8; 4]) -> Snapshot {
        let mut snapshot = box_snapshot();
        let id = only_element(&snapshot);
        snapshot
            .document
            .element_mut(id)
            .expect("live")
            .set_color_override(Some(color));
        snapshot
    }

    /// Every instance of `entity`, in file order.
    fn all_of<'a>(all: &'a [Instance], entity: &str) -> Vec<&'a Instance> {
        all.iter().filter(|i| i.entity == entity).collect()
    }

    /// The whole chain, joint by joint: the styled item hangs on the *face
    /// set* (the representation item the schema demands, not the shape
    /// representation above it), names the surface style directly — IFC4
    /// deprecates `IfcPresentationStyleAssignment` — and the style carries one
    /// rendering whose colour is the `IfcColourRgb`.
    ///
    /// `.BOTH.` is asserted beside it because a one-sided style leaves the
    /// inside of every wall the viewer's default grey, which is the same
    /// symptom as writing no colour at all.
    #[test]
    fn a_pinned_colour_styles_the_face_set_through_the_ifc4_chain() {
        let text = export(&painted(GREEN));
        let all = instances(&text);
        let set = find(&all, "IFCPOLYGONALFACESET");
        let styled = find(&all, "IFCSTYLEDITEM");
        let style = find(&all, "IFCSURFACESTYLE");
        let rendering = find(&all, "IFCSURFACESTYLERENDERING");
        let rgb = find(&all, "IFCCOLOURRGB");

        let attrs = split_top(&styled.attributes);
        assert_eq!(
            attrs[0],
            format!("#{}", set.id),
            "the style attaches to the representation item"
        );
        assert_eq!(attrs[1], format!("(#{})", style.id));

        let attrs = split_top(&style.attributes);
        assert_eq!(attrs[0], "'#2E9F4AFF'", "named as a colour picker shows it");
        assert_eq!(attrs[1], ".BOTH.");
        assert_eq!(attrs[2], format!("(#{})", rendering.id));

        let attrs = split_top(&rendering.attributes);
        assert_eq!(attrs[0], format!("#{}", rgb.id));
        assert_eq!(attrs[1], "$", "an opaque colour states no transparency");
        assert_eq!(attrs[8], ".NOTDEFINED.", "the model authored no shading");
    }

    /// `IfcColourRgb` carries plain 0..1 reals — the schema mandates no
    /// transfer function — so the stored byte divides by 255 and is **not**
    /// linearised. The second assertion is the failure this test exists for:
    /// copying `gltf.rs`'s sRGB decode, which glTF's spec requires and IFC's
    /// does not, would put the red channel nearly seven times too dark.
    #[test]
    fn the_colour_components_are_the_stored_bytes_over_255_and_not_linearised() {
        let all = instances(&export(&painted(GREEN)));
        let components = split_top(&find(&all, "IFCCOLOURRGB").attributes);
        assert_eq!(
            components[0], "$",
            "the style carries the name, not the colour"
        );
        for (channel, byte) in GREEN[..3].iter().enumerate() {
            let written: f64 = components[channel + 1].parse().expect("a real");
            let expected = f64::from(*byte) / 255.0;
            assert_eq!(
                written, expected,
                "channel {channel} came out {written} against {expected}"
            );
        }
        let red: f64 = components[1].parse().expect("a real");
        let linearised = ((red + 0.055) / 1.055).powf(2.4);
        assert!(
            red / linearised > 6.0,
            "an sRGB decode would have passed this test: {red} against {linearised}"
        );
    }

    /// IFC states transparency where the model stores coverage, so the two are
    /// complements: half-covered is half-transparent. Shipping the alpha
    /// straight through would make every translucent surface exactly as wrong
    /// as it is transparent, and a viewer would be blamed for it.
    #[test]
    fn transparency_is_one_minus_the_stored_alpha() {
        let all = instances(&export(&painted(TRANSLUCENT)));
        let attrs = split_top(&find(&all, "IFCSURFACESTYLERENDERING").attributes);
        let transparency: f64 = attrs[1].parse().expect("a real");
        let alpha = f64::from(TRANSLUCENT[3]) / 255.0;
        assert!(
            (transparency - (1.0 - alpha)).abs() < 1.0e-12,
            "{transparency} is not 1 - {alpha}"
        );
        assert!(
            transparency < 0.5 && alpha > 0.5,
            "the fixture must be able to tell the two apart"
        );
    }

    /// One style per **distinct** colour, `F4a`'s shape: two walls painted
    /// alike share one style and one colour, a third gets its own, and an
    /// unpainted one is styled by nothing — the viewer default, which is a
    /// different statement from painting it the default colour (D51).
    #[test]
    fn one_style_serves_every_element_painted_alike() {
        let mut snapshot = painted(GREEN);
        for (ordinal, color) in [Some(GREEN), Some(RED), None].into_iter().enumerate() {
            let feature = u32::try_from(ordinal).expect("three") + 2;
            let at = DVec3::new(10.0 * f64::from(feature), 0.0, 0.0);
            let solid = test_add_box(&mut snapshot, at, 1.0, 1.0, feature);
            let id = snapshot.document.add_element(ElementClass::Wall);
            let element = snapshot.document.element_mut(id).expect("live");
            element.set_solid(Some(solid)).expect("authored");
            element.set_color_override(color);
        }

        let all = instances(&export(&snapshot));
        assert_eq!(all_of(&all, "IFCSURFACESTYLE").len(), 2);
        assert_eq!(all_of(&all, "IFCCOLOURRGB").len(), 2);
        assert_eq!(all_of(&all, "IFCPOLYGONALFACESET").len(), 4);

        let styled: Vec<Vec<String>> = all_of(&all, "IFCSTYLEDITEM")
            .iter()
            .map(|i| split_top(&i.attributes))
            .collect();
        assert_eq!(styled.len(), 3, "the unpainted wall is styled by nothing");
        assert_eq!(
            styled[0][1], styled[1][1],
            "two walls painted alike must share one style"
        );
        assert_ne!(
            styled[0][1], styled[2][1],
            "a different colour, a different style"
        );

        // And the styles are attached to three *different* face sets — one
        // shared style is not one shared body.
        let items: BTreeSet<&String> = styled.iter().map(|a| &a[0]).collect();
        assert_eq!(items.len(), 3);
    }

    /// An unpainted document is byte-for-byte the file it was before styles
    /// existed: no chain entity appears anywhere. The second half is the
    /// orphan check — a colour on an element with no body has no
    /// representation item to hang on, so it mints nothing rather than
    /// leaving an `IfcSurfaceStyle` no consumer can apply.
    #[test]
    fn an_unpainted_document_writes_no_style_entities() {
        let text = export(&everything_snapshot_unpainted());
        for entity in [
            "IFCSTYLEDITEM(",
            "IFCSURFACESTYLE(",
            "IFCSURFACESTYLERENDERING(",
            "IFCCOLOURRGB(",
        ] {
            assert!(!text.contains(entity), "{entity} in an unpainted document");
        }

        let mut snapshot = Snapshot::default();
        let bodiless = snapshot.document.add_element(ElementClass::Space);
        snapshot
            .document
            .element_mut(bodiless)
            .expect("live")
            .set_color_override(Some(GREEN));
        let text = export(&snapshot);
        assert!(!text.contains("IFCSURFACESTYLE("), "an orphan style");
        assert!(!text.contains("IFCCOLOURRGB("));
    }

    /// [`everything_snapshot`] with both overrides cleared, for the test that
    /// asserts the whole writer is silent about colour when nothing is
    /// painted — every other path (levels, spaces, voids, psets, georef)
    /// still walked.
    fn everything_snapshot_unpainted() -> Snapshot {
        let mut snapshot = everything_snapshot();
        let painted: Vec<ElementId> = snapshot
            .document
            .elements()
            .filter(|(_, e)| e.color_override().is_some())
            .map(|(id, _)| id)
            .collect();
        assert_eq!(painted.len(), 2, "the fixture is meant to paint two");
        for id in painted {
            snapshot
                .document
                .element_mut(id)
                .expect("live")
                .set_color_override(None);
        }
        snapshot
    }

    // ---- layers (TOOL-227) ----

    /// Every `IFCPRESENTATIONLAYERASSIGNMENT` in the file, as
    /// (name, assigned ids).
    fn layer_assignments(text: &str) -> Vec<(String, Vec<u32>)> {
        instances(text)
            .iter()
            .filter(|i| i.entity == "IFCPRESENTATIONLAYERASSIGNMENT")
            .map(|i| {
                let attrs = split_top(&i.attributes);
                let name = attrs[0]
                    .strip_prefix('\'')
                    .and_then(|n| n.strip_suffix('\''))
                    .expect("a string name")
                    .to_string();
                let items = split_top(strip_parens(&attrs[2]))
                    .iter()
                    .map(|reference| {
                        reference
                            .trim_start_matches('#')
                            .parse()
                            .expect("an item id")
                    })
                    .collect();
                (name, items)
            })
            .collect()
    }

    /// The `IFCPOLYGONALFACESET` ids, in file order.
    fn face_set_ids(text: &str) -> Vec<u32> {
        instances(text)
            .iter()
            .filter(|i| i.entity == "IFCPOLYGONALFACESET")
            .map(|i| i.id)
            .collect()
    }

    /// Per level, the default: one assignment per storey holding every
    /// exported body on it, the level-less bucket shared, and a body-less
    /// element assigned to nothing.
    #[test]
    fn layers_follow_the_level_and_never_name_a_bodiless_element() {
        let mut snapshot = Snapshot::default();
        let ground = snapshot
            .document
            .add_level(Level::new("Ground", 0.0).expect("finite"));
        let first = snapshot
            .document
            .add_level(Level::new("First", 3.0).expect("finite"));

        let on_ground = test_add_box(&mut snapshot, DVec3::ZERO, 1.0, 1.0, 1);
        let on_first = test_add_box(&mut snapshot, DVec3::X * 4.0, 1.0, 1.0, 2);
        let level_less = test_add_box(&mut snapshot, DVec3::X * 8.0, 1.0, 1.0, 3);
        for (solid, level) in [
            (on_ground, Some(ground)),
            (on_first, Some(first)),
            (level_less, None),
        ] {
            let id = snapshot.document.add_element(ElementClass::Wall);
            let element = snapshot.document.element_mut(id).expect("live");
            element.set_solid(Some(solid)).expect("authored");
            snapshot.document.assign_level(id, level);
        }
        // A body-less element: exports, but has no representation item a
        // layer's AssignedItems may name.
        snapshot.document.add_element(ElementClass::Space);

        let text = export(&snapshot);
        let layers = layer_assignments(&text);
        let names: Vec<&str> = layers.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["Ground", "First", "Unassigned"], "{text}");

        // Every exported face set is assigned exactly once, and the level-less
        // wall shares the one bucket rather than landing on a storey.
        let mut assigned: Vec<u32> = layers
            .iter()
            .flat_map(|(_, items)| items.iter().copied())
            .collect();
        assigned.sort_unstable();
        assert_eq!(assigned, face_set_ids(&text));
        let unassigned = &layers[2].1;
        assert_eq!(unassigned.len(), 1, "the level-less wall alone");
    }

    /// Per class: the grouping a quantity surveyor filters by, and two classes
    /// on one storey stay two layers.
    #[test]
    fn layers_can_group_by_class_instead() {
        let mut snapshot = Snapshot::default();
        let ground = snapshot
            .document
            .add_level(Level::new("Ground", 0.0).expect("finite"));
        for (class, feature) in [(ElementClass::Wall, 1), (ElementClass::Slab, 2)] {
            let solid = test_add_box(
                &mut snapshot,
                DVec3::X * 4.0 * f64::from(feature),
                1.0,
                1.0,
                feature,
            );
            let id = snapshot.document.add_element(class);
            snapshot
                .document
                .element_mut(id)
                .expect("live")
                .set_solid(Some(solid))
                .expect("authored");
            snapshot.document.assign_level(id, Some(ground));
        }

        let layers = layer_assignments(&export_with(&snapshot, LayerPolicy::PerClass));
        let names: Vec<&str> = layers.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(
            names,
            ["Wall", "Slab"],
            "arena order, as the walk drew them"
        );
    }

    /// Two levels sharing a name stay two layers — `level.rs`'s architectural/
    /// structural datum case — exactly as the DXF walk keeps them apart.
    #[test]
    fn two_levels_sharing_a_name_stay_two_layers() {
        let mut snapshot = Snapshot::default();
        let architectural = snapshot
            .document
            .add_level(Level::new("Level 2", 7.0).expect("finite"));
        let structural = snapshot
            .document
            .add_level(Level::new("Level 2", 7.0).expect("finite"));
        for (level, feature) in [(architectural, 1), (structural, 2)] {
            let solid = test_add_box(
                &mut snapshot,
                DVec3::X * 4.0 * f64::from(feature),
                1.0,
                1.0,
                feature,
            );
            let id = snapshot.document.add_element(ElementClass::Wall);
            snapshot
                .document
                .element_mut(id)
                .expect("live")
                .set_solid(Some(solid))
                .expect("authored");
            snapshot.document.assign_level(id, Some(level));
        }

        let text = export(&snapshot);
        let layers = layer_assignments(&text);
        let names: Vec<&str> = layers.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, ["Level 2", "Level 2-1"], "{text}");
        assert_eq!(layers[0].1.len(), 1);
        assert_eq!(layers[1].1.len(), 1);
    }

    /// A hidden element's storey keeps the layer name it had when the element
    /// was drawn: the mint walks the whole document, so visibility cannot
    /// rename the survivors.
    #[test]
    fn hiding_an_element_does_not_rename_the_surviving_layers() {
        let build = |hide_second: bool| {
            let mut snapshot = Snapshot::default();
            let architectural = snapshot
                .document
                .add_level(Level::new("Level 2", 7.0).expect("finite"));
            let structural = snapshot
                .document
                .add_level(Level::new("Level 2", 7.0).expect("finite"));
            let mut ids = Vec::new();
            for (level, feature) in [(architectural, 1), (structural, 2)] {
                let solid = test_add_box(
                    &mut snapshot,
                    DVec3::X * 4.0 * f64::from(feature),
                    1.0,
                    1.0,
                    feature,
                );
                let id = snapshot.document.add_element(ElementClass::Wall);
                snapshot
                    .document
                    .element_mut(id)
                    .expect("live")
                    .set_solid(Some(solid))
                    .expect("authored");
                snapshot.document.assign_level(id, Some(level));
                ids.push(id);
            }
            if hide_second {
                snapshot
                    .document
                    .element_mut(ids[1])
                    .expect("live")
                    .set_visible(false);
            }
            snapshot
        };
        let visible: Vec<String> = layer_assignments(&export(&build(false)))
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        let hidden: Vec<String> = layer_assignments(&export(&build(true)))
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(visible, ["Level 2", "Level 2-1"]);
        assert_eq!(hidden, ["Level 2"], "the hidden body exports no layer");
        // And the surviving name is the FIRST level's — not re-minted as if
        // the hidden one's storey had never existed.
        assert_eq!(hidden[0], visible[0]);
    }

    /// DXF and IFC name one element's layer identically on one document —
    /// the divergence the shared naming rule exists to prevent, pinned at the
    /// exports where a consultant would read it.
    #[test]
    fn dxf_and_ifc_never_diverge_on_a_documents_layer_names() {
        use super::super::dxf::{export_dxf, DxfOptions};
        let mut snapshot = Snapshot::default();
        let ground = snapshot
            .document
            .add_level(Level::new("Ground Floor", 0.0).expect("finite"));
        let solid = test_add_box(&mut snapshot, DVec3::ZERO, 1.0, 1.0, 1);
        let id = snapshot.document.add_element(ElementClass::Wall);
        snapshot
            .document
            .element_mut(id)
            .expect("live")
            .set_solid(Some(solid))
            .expect("authored");
        snapshot.document.assign_level(id, Some(ground));
        let loose = test_add_box(&mut snapshot, DVec3::X * 4.0, 1.0, 1.0, 2);
        let loose_id = snapshot.document.add_element(ElementClass::Slab);
        snapshot
            .document
            .element_mut(loose_id)
            .expect("live")
            .set_solid(Some(loose))
            .expect("authored");

        for policy in [LayerPolicy::PerLevel, LayerPolicy::PerClass] {
            let ifc_layers: BTreeSet<String> = layer_assignments(&export_with(&snapshot, policy))
                .into_iter()
                .map(|(name, _)| name)
                .collect();
            let dxf = export_dxf(&snapshot, &[], &DxfOptions::default().with_layers(policy))
                .expect("a plan");
            // The DXF carries its layers on the entities' group-8 records; the
            // IFC's set must be a subset of them (the plan adds its own curve
            // and section layers, which are not elements).
            let dxf_layers: BTreeSet<String> = parse_dxf_tags(&dxf)
                .into_iter()
                .filter(|(code, _)| *code == 8)
                .map(|(_, value)| value)
                .collect();
            assert!(
                ifc_layers.is_subset(&dxf_layers),
                "policy {policy:?}: IFC {ifc_layers:?} vs DXF {dxf_layers:?}"
            );
            assert_eq!(
                ifc_layers.len(),
                2,
                "two elements, two layers under {policy:?}"
            );
        }
    }

    /// A flat read of a DXF's (code, value) pairs — the smallest slice of
    /// `dxf.rs`'s own test reader, duplicated here rather than shared so the
    /// two writers' test rigs stay their own.
    fn parse_dxf_tags(text: &str) -> Vec<(u16, String)> {
        let mut lines = text.lines();
        let mut tags = Vec::new();
        while let Some(code) = lines.next() {
            let code: u16 = code.trim().parse().expect("a group code");
            let value = lines.next().expect("every code has a value").to_string();
            tags.push((code, value));
        }
        tags
    }

    // ---- GlobalIds ----

    /// Every GlobalId in the file is 22 characters of IFC's base-64 alphabet,
    /// starts `0`–`3` (2 bits in the first character), and no two instances
    /// share one.
    #[test]
    fn globalids_are_well_formed_and_unique() {
        let rooted = [
            "IFCPROJECT",
            "IFCSITE",
            "IFCBUILDING",
            "IFCBUILDINGSTOREY",
            "IFCSPACE",
            "IFCWALL",
            "IFCSLAB",
            "IFCOPENINGELEMENT",
            "IFCDOOR",
            "IFCBUILDINGELEMENTPROXY",
            "IFCRELAGGREGATES",
            "IFCRELCONTAINEDINSPATIALSTRUCTURE",
            "IFCRELVOIDSELEMENT",
            "IFCRELFILLSELEMENT",
            "IFCRELDEFINESBYPROPERTIES",
            "IFCPROPERTYSET",
            "IFCELEMENTQUANTITY",
        ];
        let text = export(&everything_snapshot());
        let mut seen = BTreeSet::new();
        let mut counted = 0;
        for instance in instances(&text) {
            if !rooted.contains(&instance.entity.as_str()) {
                continue;
            }
            counted += 1;
            let first = split_top(&instance.attributes).remove(0);
            let guid = first
                .strip_prefix('\'')
                .and_then(|g| g.strip_suffix('\''))
                .unwrap_or_else(|| panic!("{first} is not a string"))
                .to_string();
            assert_eq!(guid.len(), 22, "{guid}");
            assert!(
                guid.bytes().all(|b| GUID_ALPHABET.contains(&b)),
                "{guid} strays from the alphabet"
            );
            assert!(('0'..='3').contains(&guid.chars().next().expect("22 chars")));
            assert!(seen.insert(guid.clone()), "{guid} repeats");
        }
        assert!(counted >= 12, "the sweep looked at {counted} instances");
    }

    /// §6.3's stability requirement, all three layers: the same snapshot
    /// exports identical bytes; a save/load round-trip through the native
    /// container preserves every GlobalId (arena identity survives, §4.3.5);
    /// and a different document id changes them.
    #[test]
    fn globalids_are_stable_across_exports_and_saves_and_differ_across_documents() {
        let snapshot = everything_snapshot();
        let first = export(&snapshot);
        assert_eq!(first, export(&snapshot), "two exports of one document");

        let mut head =
            crate::persist::Head::new(doc_id(), crate::persist::Timestamp::from_millis(0));
        // The container refuses a feature counter at or below the highest
        // feature id in the topology; the fixture minted features 1–3.
        head.next_feature = 100;
        let file = crate::persist::DocumentFile::new(head, snapshot);
        let bytes = crate::persist::encode(&file).expect("the fixture saves");
        let reloaded = crate::persist::decode(&bytes).expect("and loads");
        assert_eq!(
            first,
            export(&reloaded.snapshot),
            "a save/load round-trip must not churn a single GlobalId"
        );

        let other = export_ifc(
            &reloaded.snapshot,
            DocumentId::from_bytes([8; 16]),
            LayerPolicy::PerLevel,
        )
        .expect("exports under any identity");
        assert_ne!(first, other, "a different document derives different ids");
    }

    // ---- refusals ----

    /// A nil document id derives GlobalIds from nowhere — identical across
    /// different documents — so it is refused, not defaulted.
    #[test]
    fn a_nil_document_id_is_refused() {
        assert_eq!(
            export_ifc(&box_snapshot(), DocumentId::NIL, LayerPolicy::PerLevel).err(),
            Some(ExportError::NoDocumentIdentity)
        );
    }

    /// A one-face "solid" assembled by hand: three vertices, three edges (the
    /// first optionally replaced), a loop, a planar face, a shell, a solid.
    /// Not closed — irrelevant, because export refuses at the offending edge
    /// or vertex long before any closure question arises, and no producer can
    /// mint either state through the kernel's own operations.
    fn single_face_solid(points: [DVec3; 3], first_curve: Option<Curve>) -> (Topology, SolidId) {
        let mut topology = Topology::new();
        let mint = |ordinal| PersistentName::new(FeatureId::new(ordinal), NameRole::Body);
        let [p0, p1, p2] = points;
        let a = topology.add_vertex(p0, mint(1));
        let b = topology.add_vertex(p1, mint(2));
        let c = topology.add_vertex(p2, mint(3));
        let line = |from: DVec3, to: DVec3| {
            Curve::Line(Line {
                start: from,
                end: to,
            })
        };
        let first = first_curve.unwrap_or_else(|| line(p0, p1));
        let ab = topology
            .add_edge(a, b, first, mint(4))
            .expect("live vertices");
        let bc = topology
            .add_edge(b, c, line(p1, p2), mint(5))
            .expect("live vertices");
        let ca = topology
            .add_edge(c, a, line(p2, p0), mint(6))
            .expect("live vertices");
        let ring = topology
            .add_loop(vec![
                EdgeUse::new(ab, Orientation::Forward),
                EdgeUse::new(bc, Orientation::Forward),
                EdgeUse::new(ca, Orientation::Forward),
            ])
            .expect("live edges");
        let tol = Tolerance::default();
        let plane = Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol).expect("a plane");
        let face = topology
            .add_face(
                Surface::Plane(plane),
                Orientation::Forward,
                ring,
                vec![],
                mint(7),
            )
            .expect("a live loop");
        let shell = topology.add_shell(vec![face]).expect("a live face");
        let solid = topology
            .add_solid(shell, vec![], mint(8))
            .expect("a live shell");
        (topology, solid)
    }

    /// A curved edge cannot be carried exactly by a polygonal face set, and
    /// chording it silently would break the volume promise — refused, naming
    /// the element. See the module header for what this refusal becomes when
    /// curved carriers land.
    #[test]
    fn a_curved_edge_is_refused_by_name() {
        let tol = Tolerance::default();
        let arc = Arc::new(
            DVec3::new(0.5, 0.0, 0.0),
            0.5,
            DVec3::X,
            DVec3::Z,
            (0.0, std::f64::consts::PI),
            &tol,
        )
        .expect("a half circle");
        let (topology, solid) = single_face_solid(
            [DVec3::ZERO, DVec3::X, DVec3::new(1.0, 1.0, 0.0)],
            Some(Curve::Arc(arc)),
        );
        let snapshot = snapshot_of(topology, solid);
        let element = only_element(&snapshot);
        assert_eq!(
            export_ifc(&snapshot, doc_id(), LayerPolicy::PerLevel).err(),
            Some(ExportError::CurvedEdge { element })
        );
    }

    /// A vertex that is not finite would write a token no reader parses; the
    /// refusal names the element, per `error.rs`'s rule. The check guards
    /// against states, not producers — no constructor mints a NaN vertex, so
    /// the fixture plants one by hand.
    #[test]
    fn a_non_finite_vertex_is_refused_by_name() {
        let nan = DVec3::new(f64::NAN, 0.0, 0.0);
        let (topology, solid) = single_face_solid([nan, DVec3::X, DVec3::Y], None);
        let snapshot = snapshot_of(topology, solid);
        let element = only_element(&snapshot);
        assert_eq!(
            export_ifc(&snapshot, doc_id(), LayerPolicy::PerLevel).err(),
            Some(ExportError::NonFiniteGeometry { element })
        );
    }
}
