//! The `DOC ` chunk: the semantic [`Document`]. Task `F1`, PERSISTENCE.md §4.2.
//!
//! ```text
//! tolerance          linear | angular | join
//! display unit       tag
//! georef             flag [ crs name | eastings | northings | height | ax | ay | scale ]
//! levels             arena of { name | elevation }
//! elements           arena of Element
//! curves             arena of { kind tag | closed | corners }
//! relations          forward half | backward half
//! ```
//!
//! ## Why the tolerance is first
//!
//! Not tidiness: an element's [`Placement`] is a [`CPlane`], and rebuilding one
//! exactly needs a tolerance to check its axes against (`F1a`'s
//! `crate/src/cplane.rs#pub(crate) fn from_parts`). The document's own tolerance
//! is the honest band — it is the one every other operation on this document
//! uses (invariant 4) — so it has to be readable before the first element is.
//! Any other order needs either a second pass or a literal tolerance in a
//! decoder, and invariant 4 exists to forbid the second.
//!
//! ## Why every value goes back through its own constructor
//!
//! [`Tolerance::new`], [`Level::new`], [`MapConversion::new`],
//! `CPlane::from_parts`, [`PropertyValue::area`] — the decoder calls all of them
//! rather than assembling structs. §4.3.3 asks that a save/load cycle not be how
//! an invariant-violating state enters the app, and the only way to keep that
//! true *after* somebody changes a rule is to ask the type rather than to copy
//! the rule. Each refusal comes back as [`LoadError::Refused`] naming the
//! [`Part`].
//!
//! It works because every type here **stores what it was given** — a property
//! measured before this row was written and recorded in `PLAN.md` under `F1`.
//! Two types in the crate do not: `CPlane` and `Arc` normalise. `F1a` landed the
//! verbatim rebuild for the first; the second is reserved rather than accepted
//! (see [`topo`](super::topo)).
//!
//! ## A drawn curve carries a kind tag, and tag `1` is spent on the arc
//!
//! The curve arena is written like the other two — raw parts, so slot index,
//! generation and free list survive (§4.3.5) — but each curve is prefixed by a
//! **kind tag** rather than being a bare list of corners. `0` is
//! [`DrawnCurve::Polyline`]; `1` is the arc [`curve`](crate::model::curve)
//! reserves, and [`take_drawn_curve`] refuses it with [`LoadError::ReservedCurve`],
//! the same refusal [`topo`](super::topo) makes for a
//! [`Curve::Arc`](crate::kernel::topo::Curve::Arc).
//!
//! This is the one decision here that cannot be taken back later. A point list
//! with no tag cannot grow a second kind without a schema bump, so the tag is
//! spent now while spending it is free (**D12**, `AGENTS.md` invariant 8:
//! accepting a form is additive, withdrawing one is not). Nothing can *write* an
//! arc — [`put_drawn_curve`] has one arm because the type has one variant, and
//! the day a second lands, that `match` is a compile error rather than a curve
//! written as a polygon.
//!
//! ## A derived element's recipe rides *inside* the provenance tag (`7.2`)
//!
//! An element record carries its [`Recipe`] — the feature id, the profile
//! source and the sweep vector — and carries it only when the provenance tag
//! says `Derived`. An authored element writes the tag and nothing after it,
//! exactly as `F1` wrote it.
//!
//! **That is the version answer this row owes §4.3.2, and it is the
//! reserved-field one**: [`SchemaVersion::CURRENT`](super::SchemaVersion) stays
//! at 1, `fixtures/v1.aurora` is untouched, and both fixture tests still pass —
//! `the_frozen_v1_fixture_still_decodes` because no byte position that exists
//! in a v1 file changed meaning, and `this_build_still_writes_the_frozen
//! _fixture` because a document with no derived element encodes to the same
//! bytes it did yesterday. The option is available only because of what
//! [`put_element`]'s own note recorded when the tag was reserved: **no file
//! written before this row can contain a derived element at all**, since
//! nothing in the crate could put one into a [`Document`]. So the new bytes sit
//! at a position no existing file reaches, and a v1 reader and a v1 file never
//! disagree about one. A bump would have been the other honest choice and it
//! costs a new frozen fixture, a widened support window and a migration arm —
//! all of which P6 says to spend when a *released* file's bytes change meaning,
//! which is not this.
//!
//! One consequence is worth stating because it is a property rather than a
//! check: `Element`'s "a recipe implies [`Provenance::Derived`]" is
//! **unrepresentable otherwise** here. An authored element has nowhere in the
//! byte stream to put one, so no hand-edited file can produce the state
//! [`Element::derived_from`](crate::model::Element::derived_from) exists to
//! make impossible in memory.
//!
//! The recipe itself is tagged twice, per **D12** and for [`DrawnCurve`]'s
//! reason above: an **operation** tag (`0` = extrusion, the one
//! [`Recipe::extrusion`] mints) and a **profile source** tag (`0` = a drawn
//! curve, the one variant [`ProfileSource`] has). Both refuse an unknown tag
//! rather than taking it for the variant they know, so a revolution written by
//! a later Aurora is refused here instead of being rebuilt as an extrusion.
//! The profile source's payload is a [`DrawnCurveId`] stored whole (§4.3.5, no
//! remapping) and **not** resolved on load: a recipe may legitimately name a
//! curve the user has since deleted — `Document::remove_curve` cascades
//! nothing, and [`regenerate`](crate::model::regenerate) reports that as
//! `RegenError::MissingCurve` with the id in it — so a decoder that refused a
//! dangling handle would refuse a document the app can hold.
//!
//! ## Both halves of the relation store are written
//!
//! [`Document::relations`] reads the forward half, which is the *definition* of
//! the edge set — but the backward half is state the document's own `PartialEq`
//! compares, and for a kind bounded `Any` at both ends (`0.6d` names
//! `IfcRelConnectsPathElements`) its per-endpoint order is not derivable from
//! the forward half. Writing both costs a few bytes and is **checked rather than
//! trusted**: [`Document::validate`] proves the two agree and the file is
//! refused if they do not. Deriving one from the other would make a corrupt file
//! quietly loadable, and would have to be revisited by whoever adds that kind.

use super::bytes::{put_dvec3, put_f64, put_i64, put_present, put_raw, put_u32, put_u8, Reader};
use super::error::{LoadError, Part, SaveError};
use super::wire::{
    put_arena, put_count, put_entity, put_text, take_arena, take_entity, take_len, take_text,
};
use crate::cplane::CPlane;
use crate::kernel::tol::Tolerance;
use crate::kernel::topo::id::{EntityId, FeatureId};
use crate::kernel::topo::{SolidId, TopoHandle};
use crate::model::document::Direction;
use crate::model::store::Arena;
use crate::model::{
    Document, DrawnCurve, DrawnCurveId, Element, ElementClass, ElementId, GeometryError, Level,
    LevelId, MapConversion, ModelIssue, Placement, ProfileSource, ProjectedCrs, PropertySet,
    PropertyValue, Provenance, Recipe, RelationKind, Unit,
};

/// Bytes a generational handle occupies.
const ENTITY_BYTES: usize = 4 + 4;

/// Fewest bytes one relation entry can occupy: a kind tag, an endpoint handle
/// and a counterpart count.
const RELATION_ENTRY_BYTES: usize = 1 + ENTITY_BYTES + 4;

/// Fewest bytes a property set can occupy: a name length and a property count.
const PROPERTY_SET_BYTES: usize = 4 + 4;

/// Fewest bytes one property can occupy: a key length and a value tag.
const PROPERTY_BYTES: usize = 4 + 1;

/// Bytes one curve corner occupies: three `f64`s.
const POINT_BYTES: usize = 3 * 8;

/// Encode a document.
pub(super) fn encode(document: &Document) -> Result<Vec<u8>, SaveError> {
    let mut out = Vec::new();

    let tolerance = document.tolerance();
    put_f64(&mut out, tolerance.linear());
    put_f64(&mut out, tolerance.angular());
    put_f64(&mut out, tolerance.join());

    put_u8(&mut out, unit_tag(document.display_unit()));
    put_georef(&mut out, document.georef())?;

    let levels = document.level_arena();
    put_arena(
        &mut out,
        Part::Levels,
        levels.slots(),
        levels.free_list(),
        put_level,
    )?;

    let elements = document.element_arena();
    put_arena(
        &mut out,
        Part::Elements,
        elements.slots(),
        elements.free_list(),
        put_element,
    )?;

    let curves = document.curve_arena();
    put_arena(
        &mut out,
        Part::Curves,
        curves.slots(),
        curves.free_list(),
        put_drawn_curve,
    )?;

    for direction in [Direction::Forward, Direction::Backward] {
        let half: Vec<_> = document.relation_half(direction).collect();
        put_count(&mut out, Part::Relations, half.len())?;
        for (kind, endpoint, counterparts) in half {
            put_u8(&mut out, relation_kind_tag(kind));
            put_entity(&mut out, endpoint.entity());
            put_count(&mut out, Part::Relations, counterparts.len())?;
            for counterpart in counterparts {
                put_entity(&mut out, counterpart.entity());
            }
        }
    }

    Ok(out)
}

/// Decode a document, structurally. [`file`](super::file) runs
/// [`Document::validate`] over the result, which is where consistency — live
/// endpoints, symmetric halves, legal classes, cardinality — is decided.
pub(super) fn decode(payload: &[u8]) -> Result<Document, LoadError> {
    let mut reader = Reader::new(payload);

    let tolerance =
        Tolerance::new(reader.f64()?, reader.f64()?, reader.f64()?).ok_or(LoadError::Refused {
            part: Part::Tolerance,
        })?;
    let display_unit = take_unit(&mut reader)?;
    let georef = take_georef(&mut reader)?;

    let (level_slots, level_free) = take_arena(&mut reader, Part::Levels, take_level)?;
    let levels = Arena::from_raw_parts(level_slots, level_free)
        .ok_or(LoadError::MalformedArena { part: Part::Levels })?;

    // An element's level is applied *after* the document exists, through
    // `Document::assign_level` — the checked, public path. `Element`'s own level
    // setter is crate-private to `model` on purpose (an edge cannot be
    // maintained from one end), and routing the decoder through the document
    // means a file naming a level that is not there is refused by the model's
    // own rule rather than by a second copy of it here.
    let (element_slots, element_free) = take_arena(&mut reader, Part::Elements, |reader| {
        take_element(reader, &tolerance)
    })?;
    let mut assignments = Vec::new();
    let element_slots = element_slots
        .into_iter()
        .enumerate()
        .map(|(index, (generation, held))| {
            let held = held.map(|(element, level)| {
                if let Some(level) = level {
                    // Sound: the slot count came through `take_count`, which
                    // bounds it by `u32::MAX`, so no index reaches this cast.
                    assignments.push((EntityId::new(index as u32, generation), level));
                }
                element
            });
            (generation, held)
        })
        .collect();
    let elements =
        Arena::from_raw_parts(element_slots, element_free).ok_or(LoadError::MalformedArena {
            part: Part::Elements,
        })?;

    // The document's own tolerance, decoded first, is what checks each curve —
    // the same band `Document::add_curve`'s caller used to build one, so a file
    // this build wrote is a file this build accepts.
    let (curve_slots, curve_free) = take_arena(&mut reader, Part::Curves, |reader| {
        take_drawn_curve(reader, &tolerance)
    })?;
    let curves = Arena::from_raw_parts(curve_slots, curve_free)
        .ok_or(LoadError::MalformedArena { part: Part::Curves })?;

    let mut document =
        Document::from_parts(elements, levels, curves, tolerance, display_unit, georef);

    for (element, level) in assignments {
        let element = ElementId::from_entity(element);
        if !document.assign_level(element, Some(LevelId::from_entity(level))) {
            return Err(LoadError::InvalidDocument(ModelIssue::DanglingLevel(
                element,
            )));
        }
    }

    for direction in [Direction::Forward, Direction::Backward] {
        let entries = take_len(&mut reader, Part::Relations, RELATION_ENTRY_BYTES)?;
        for _ in 0..entries {
            let kind = take_relation_kind(&mut reader)?;
            let endpoint = ElementId::from_entity(take_entity(&mut reader)?);
            let count = take_len(&mut reader, Part::Relations, ENTITY_BYTES)?;
            let mut counterparts = Vec::with_capacity(count);
            for _ in 0..count {
                counterparts.push(ElementId::from_entity(take_entity(&mut reader)?));
            }
            if !document.link_half_unchecked(direction, kind, endpoint, counterparts) {
                return Err(LoadError::Refused {
                    part: Part::Relations,
                });
            }
        }
    }

    // What a decoder did not read, it did not check. The container refuses bytes
    // after `END` for the same reason, and a chunk is no different.
    if reader.remaining() != 0 {
        return Err(LoadError::TrailingBytes {
            part: Part::Document,
            extra: reader.remaining(),
        });
    }

    Ok(document)
}

// -- document-wide settings ---------------------------------------------------

/// Tags for [`Unit`], written out rather than taken from [`Unit::ALL`]'s order.
///
/// That array is documented as a convention that does not enforce itself, so a
/// variant inserted in the middle of it would silently reinterpret every stored
/// document — millimetres becoming centimetres in files already on disk. A tag
/// table is the thing that must not move, and it says so by existing.
const fn unit_tag(unit: Unit) -> u8 {
    match unit {
        Unit::Millimetre => 0,
        Unit::Centimetre => 1,
        Unit::Metre => 2,
        Unit::Kilometre => 3,
        Unit::Inch => 4,
        Unit::Foot => 5,
    }
}

fn take_unit(reader: &mut Reader<'_>) -> Result<Unit, LoadError> {
    Ok(match reader.tag(Part::DisplayUnit, 6)? {
        0 => Unit::Millimetre,
        1 => Unit::Centimetre,
        2 => Unit::Metre,
        3 => Unit::Kilometre,
        4 => Unit::Inch,
        _ => Unit::Foot,
    })
}

/// Write the georeference **as stored**.
///
/// The axis pair goes out with the length it came in with rather than
/// normalised: IFC's `XAxisAbscissa`/`XAxisOrdinate` are components, a file may
/// legitimately carry `(3, 4)`, and `crate/src/model/georef.rs` keeps them
/// verbatim precisely so an export writes back what an import read.
/// [`ProjectedCrs`] is its name alone, because its EPSG code is *derived* from
/// the name — storing both would store one fact twice and invite the two to
/// disagree, which is the failure that type was built to make unrepresentable.
fn put_georef(out: &mut Vec<u8>, georef: Option<&MapConversion>) -> Result<(), SaveError> {
    put_present(out, georef.is_some());
    let Some(georef) = georef else {
        return Ok(());
    };
    put_text(out, Part::Georef, georef.target_crs().name())?;
    put_f64(out, georef.eastings());
    put_f64(out, georef.northings());
    put_f64(out, georef.orthogonal_height());
    put_f64(out, georef.x_axis_abscissa());
    put_f64(out, georef.x_axis_ordinate());
    put_f64(out, georef.scale());
    Ok(())
}

fn take_georef(reader: &mut Reader<'_>) -> Result<Option<MapConversion>, LoadError> {
    if !reader.present(Part::Optional)? {
        return Ok(None);
    }
    let crs = ProjectedCrs::named(take_text(reader)?);
    let georef = MapConversion::new(
        crs,
        reader.f64()?,
        reader.f64()?,
        reader.f64()?,
        reader.f64()?,
        reader.f64()?,
        reader.f64()?,
    )
    .ok_or(LoadError::Refused { part: Part::Georef })?;
    Ok(Some(georef))
}

// -- levels -------------------------------------------------------------------

fn put_level(out: &mut Vec<u8>, level: &Level) -> Result<(), SaveError> {
    put_text(out, Part::Level, level.name())?;
    put_f64(out, level.elevation());
    Ok(())
}

fn take_level(reader: &mut Reader<'_>) -> Result<Level, LoadError> {
    let name = take_text(reader)?;
    Level::new(name, reader.f64()?).ok_or(LoadError::Refused { part: Part::Level })
}

// -- elements -----------------------------------------------------------------

const fn class_tag(class: ElementClass) -> u8 {
    match class {
        ElementClass::Wall => 0,
        ElementClass::Slab => 1,
        ElementClass::Column => 2,
        ElementClass::Beam => 3,
        ElementClass::Roof => 4,
        ElementClass::Opening => 5,
        ElementClass::Space => 6,
        ElementClass::Generic => 7,
    }
}

fn take_class(reader: &mut Reader<'_>) -> Result<ElementClass, LoadError> {
    Ok(match reader.tag(Part::ElementClass, 8)? {
        0 => ElementClass::Wall,
        1 => ElementClass::Slab,
        2 => ElementClass::Column,
        3 => ElementClass::Beam,
        4 => ElementClass::Roof,
        5 => ElementClass::Opening,
        6 => ElementClass::Space,
        _ => ElementClass::Generic,
    })
}

fn put_element(out: &mut Vec<u8>, element: &Element) -> Result<(), SaveError> {
    put_u8(out, class_tag(element.class()));

    put_present(out, element.name().is_some());
    if let Some(name) = element.name() {
        put_text(out, Part::Elements, name)?;
    }

    put_present(out, element.level().is_some());
    if let Some(level) = element.level() {
        put_entity(out, level.entity());
    }

    put_present(out, element.solid().is_some());
    if let Some(solid) = element.solid() {
        put_entity(out, solid.entity());
    }

    // D25's one distinction, and — since `7.2` — what rebuilds the geometry it
    // hands to regeneration. The recipe is written **inside the derived arm**:
    // an authored element's record ends at this tag exactly as it did in `F1`,
    // which is what leaves every file written before this row byte-identical
    // and the schema version where it is (see the module header). `Some`
    // implying `Provenance::Derived` is therefore a property of the format and
    // not a check anybody has to remember.
    put_u8(
        out,
        match element.provenance() {
            Provenance::Authored => 0,
            Provenance::Derived => 1,
        },
    );
    if element.provenance().is_derived() {
        // A derived element with **no** recipe is a real state, not a gap:
        // `Element::derived` mints one, and a v1 file's derived element is
        // honestly "derived, and this file does not say from what". The flag is
        // what tells that apart from a recipe the encoder forgot.
        put_present(out, element.recipe().is_some());
        if let Some(recipe) = element.recipe() {
            put_recipe(out, recipe);
        }
    }

    // The frame's four vectors, verbatim. `CPlane::from_parts` (`F1a`) puts them
    // back bit for bit; rebuilding through `CPlane::new` would re-normalise, and
    // `decode(encode(s)) == s` would be false for every rotated placement.
    let frame = element.placement().frame();
    put_dvec3(out, frame.origin());
    put_dvec3(out, frame.x_axis());
    put_dvec3(out, frame.y_axis());
    put_dvec3(out, frame.z_axis());

    put_present(out, element.color_override().is_some());
    if let Some(color) = element.color_override() {
        put_raw(out, &color);
    }

    put_count(out, Part::Elements, element.property_sets().len())?;
    for set in element.property_sets() {
        put_property_set(out, set)?;
    }
    Ok(())
}

/// Decode one element, and the level it claims — which the caller applies once
/// the document exists.
fn take_element(
    reader: &mut Reader<'_>,
    tolerance: &Tolerance,
) -> Result<(Element, Option<EntityId>), LoadError> {
    let class = take_class(reader)?;
    let name = reader
        .present(Part::Optional)?
        .then(|| take_text(reader))
        .transpose()?;
    let level = reader
        .present(Part::Optional)?
        .then(|| take_entity(reader))
        .transpose()?;
    let solid = reader
        .present(Part::Optional)?
        .then(|| take_entity(reader))
        .transpose()?;
    let derived = reader.tag(Part::Provenance, 2)? == 1;
    // Only a derived element carries one, and only a derived element has
    // anywhere to put one — see the module header.
    let recipe = derived
        .then(|| reader.present(Part::Optional))
        .transpose()?
        .unwrap_or(false)
        .then(|| take_recipe(reader))
        .transpose()?;

    let frame = CPlane::from_parts(
        reader.dvec3()?,
        reader.dvec3()?,
        reader.dvec3()?,
        reader.dvec3()?,
        tolerance,
    )
    .ok_or(LoadError::Refused {
        part: Part::Placement,
    })?;

    let color = reader
        .present(Part::Optional)?
        .then(|| reader.array::<4>())
        .transpose()?;

    let sets = take_len(reader, Part::Elements, PROPERTY_SET_BYTES)?;
    let mut property_sets = Vec::with_capacity(sets);
    for _ in 0..sets {
        property_sets.push(take_property_set(reader)?);
    }

    // Provenance chooses the constructor, because `Element` has no setter for it
    // and must not grow one: D25 fixes it at birth and `explode` is the one-way
    // exit. The recipe chooses between the two derived constructors for the same
    // reason — `derived_from` is the door, and a `set_recipe` for the decoder's
    // convenience is exactly what `element.rs` refuses to grow.
    let mut element = match (derived, recipe) {
        (true, Some(recipe)) => Element::derived_from(class, recipe),
        (true, None) => Element::derived(class),
        (false, _) => Element::new(class),
    };
    element.set_name(name);
    element.set_placement(Placement::from_frame(frame));
    element.set_color_override(color);
    for set in property_sets {
        element.add_property_set(set);
    }
    if let Some(solid) = solid {
        // `set_solid` refuses a derived element's geometry, and the decoder does
        // **not** work around that: a derived solid is regeneration's to write,
        // and the setter that will write one is Phase 7's to add. Nothing can
        // write such a file today (see `put_element`), so this refuses no
        // document anyone has — it refuses a hand-edited one, which is exactly
        // the input §4.3.3 is about.
        element
            .set_solid(Some(SolidId::from_entity(solid)))
            .map_err(|GeometryError::Derived| LoadError::DerivedGeometry)?;
    }

    Ok((element, level))
}

/// Write what rebuilds a derived element's solid: operation tag, feature id,
/// profile source, sweep vector (task `7.2`).
///
/// Infallible, like the recipe itself: every field is fixed-width, there is no
/// counted list in it, and `Recipe` validates nothing (`element.rs` argues why —
/// the replay is where a bad recipe is diagnosed, with the measurement
/// attached). A `SaveError` here would have nothing to report.
///
/// **The operation tag is the one thing in this file with no compile-time
/// guard**, and it is worth naming rather than discovering: `Recipe` names its
/// operation by *constructor* ([`Recipe::extrusion`]) and exposes no
/// discriminant, so the day `Recipe::revolution` lands, this function still
/// compiles and writes a revolution as tag `0` — an extrusion. Every other tag
/// table here is a `match` that stops compiling instead. The row that adds the
/// second operation adds the accessor and the arm together; until then the
/// single constructor is what makes the tag true.
fn put_recipe(out: &mut Vec<u8>, recipe: &Recipe) {
    put_u8(out, EXTRUSION);
    put_u32(out, recipe.feature().get());
    match recipe.profile() {
        // One arm, and the guard `put_drawn_curve` relies on: a second
        // `ProfileSource` — the literal footprint a box tool sweeps, or the hole
        // rings `extrude` already takes — is a compile error here rather than a
        // profile written as somebody else's curve.
        ProfileSource::Curve { outer } => {
            put_u8(out, CURVE_PROFILE);
            put_entity(out, outer.entity());
        }
    }
    put_dvec3(out, recipe.sweep());
}

/// The operation a [`Recipe`] replays. One today; the tag is spent on it.
const EXTRUSION: u8 = 0;

/// The [`ProfileSource`] a recipe sweeps. One today.
const CURVE_PROFILE: u8 = 0;

/// Read a recipe back, through [`Recipe`]'s own constructor.
///
/// The [`DrawnCurveId`] is adopted **as stored** and not resolved: §4.3.5
/// forbids remapping ids on load, and a recipe naming a curve the user deleted
/// is a document the app can hold — [`regenerate`](crate::model::regenerate)
/// answers `RegenError::MissingCurve` for it, which is a diagnosis this decoder
/// must not pre-empt by refusing the file.
///
/// The [`FeatureId`] is adopted as stored for a stronger reason: it is what
/// every [`PersistentName`](crate::kernel::topo::id::PersistentName) a rebuild
/// mints is derived from, so a decoder that reissued it would rename every
/// face, edge and vertex of the solid the next regeneration produced.
fn take_recipe(reader: &mut Reader<'_>) -> Result<Recipe, LoadError> {
    reader.tag(Part::Recipe, EXTRUSION + 1)?;
    let feature = FeatureId::new(reader.u32()?);

    reader.tag(Part::ProfileSource, CURVE_PROFILE + 1)?;
    let outer = DrawnCurveId::from_entity(take_entity(reader)?);

    Ok(Recipe::extrusion(
        feature,
        ProfileSource::Curve { outer },
        reader.dvec3()?,
    ))
}

fn put_property_set(out: &mut Vec<u8>, set: &PropertySet) -> Result<(), SaveError> {
    put_text(out, Part::PropertyValue, set.name())?;
    put_count(out, Part::PropertyValue, set.len())?;
    for (key, value) in set.iter() {
        put_text(out, Part::PropertyValue, key)?;
        put_property_value(out, value)?;
    }
    Ok(())
}

fn take_property_set(reader: &mut Reader<'_>) -> Result<PropertySet, LoadError> {
    let mut set = PropertySet::new(take_text(reader)?);
    let count = take_len(reader, Part::PropertyValue, PROPERTY_BYTES)?;
    for _ in 0..count {
        let key = take_text(reader)?;
        set.set(key, take_property_value(reader)?);
    }
    Ok(set)
}

fn put_property_value(out: &mut Vec<u8>, value: &PropertyValue) -> Result<(), SaveError> {
    match value {
        PropertyValue::Number(magnitude) => {
            put_u8(out, 0);
            put_f64(out, *magnitude);
        }
        PropertyValue::Length(magnitude) => {
            put_u8(out, 1);
            put_f64(out, *magnitude);
        }
        PropertyValue::Area(magnitude) => {
            put_u8(out, 2);
            put_f64(out, *magnitude);
        }
        PropertyValue::Volume(magnitude) => {
            put_u8(out, 3);
            put_f64(out, *magnitude);
        }
        PropertyValue::Count(count) => {
            put_u8(out, 4);
            put_i64(out, *count);
        }
        PropertyValue::Boolean(flag) => {
            put_u8(out, 5);
            put_present(out, *flag);
        }
        PropertyValue::Text(text) => {
            put_u8(out, 6);
            put_text(out, Part::PropertyValue, text)?;
        }
    }
    Ok(())
}

fn take_property_value(reader: &mut Reader<'_>) -> Result<PropertyValue, LoadError> {
    let refused = LoadError::Refused {
        part: Part::PropertyValue,
    };
    Ok(match reader.tag(Part::PropertyValue, 7)? {
        0 => PropertyValue::number(reader.f64()?).ok_or(refused)?,
        1 => PropertyValue::length(reader.f64()?).ok_or(refused)?,
        2 => PropertyValue::area(reader.f64()?).ok_or(refused)?,
        3 => PropertyValue::volume(reader.f64()?).ok_or(refused)?,
        4 => PropertyValue::count(reader.i64()?),
        5 => PropertyValue::boolean(reader.present(Part::Boolean)?),
        _ => PropertyValue::text(take_text(reader)?),
    })
}

// -- drawn curves -------------------------------------------------------------

/// Write one drawn curve: kind tag, then the variant's own fields.
///
/// One arm, because [`DrawnCurve`] has one variant — and that is the guard, not
/// a gap: the day an arc variant lands this stops compiling, which is the whole
/// reason the model type is an enum (see [`curve`](crate::model::curve)). Tag
/// `1` is the arc's and is **reserved**; the module header says why it is spent
/// today.
fn put_drawn_curve(out: &mut Vec<u8>, curve: &DrawnCurve) -> Result<(), SaveError> {
    match curve {
        DrawnCurve::Polyline(polyline) => {
            put_u8(out, 0);
            // Closedness is a flag and the first corner is stored **once**
            // (`3.6`): a ring written with its first corner repeated reads back
            // as a curve `Polyline::new` refuses.
            put_present(out, polyline.is_closed());
            put_count(out, Part::DrawnCurve, polyline.points().len())?;
            for &point in polyline.points() {
                put_dvec3(out, point);
            }
            Ok(())
        }
    }
}

/// Read one drawn curve, through [`DrawnCurve`]'s own constructors.
///
/// §4.3.3 again: a file is not a way past a check. Two corners a hair apart, a
/// `NaN` coordinate or a two-corner "ring" are refused here exactly as the
/// drawing tool that minted the curve would have refused them, and the band is
/// the document's own tolerance rather than a literal.
fn take_drawn_curve(
    reader: &mut Reader<'_>,
    tolerance: &Tolerance,
) -> Result<DrawnCurve, LoadError> {
    if reader.tag(Part::DrawnCurve, 2)? == 1 {
        return Err(LoadError::ReservedCurve);
    }
    let closed = reader.present(Part::Boolean)?;
    let count = take_len(reader, Part::DrawnCurve, POINT_BYTES)?;
    let mut points = Vec::with_capacity(count);
    for _ in 0..count {
        points.push(reader.dvec3()?);
    }

    let curve = match closed {
        true => DrawnCurve::closed_polyline(points, tolerance),
        false => DrawnCurve::polyline(points, tolerance),
    };
    curve.map_err(|_| LoadError::Refused {
        part: Part::DrawnCurve,
    })
}

// -- relations ----------------------------------------------------------------

const fn relation_kind_tag(kind: RelationKind) -> u8 {
    match kind {
        RelationKind::Voids => 0,
    }
}

/// One kind today, and the tag count is what refuses a second one from a newer
/// Aurora rather than taking it for `Voids`.
fn take_relation_kind(reader: &mut Reader<'_>) -> Result<RelationKind, LoadError> {
    reader.tag(Part::RelationKind, 1)?;
    Ok(RelationKind::Voids)
}
