//! What PERSISTENCE.md §9 asks of a document format, measured. Task `F1`.
//!
//! The five properties, and where each one is:
//!
//! | §9 | Here |
//! | --- | --- |
//! | Round-trip `decode(encode(s)) == s` | [`every_representative_document_round_trips`] |
//! | Determinism, `a == b` implies equal bytes | [`equal_snapshots_encode_identically`] |
//! | Id stability across a load | [`ids_survive_a_load_and_stale_ones_still_miss`] |
//! | Migration fixtures | [`the_frozen_v1_fixture_still_decodes`] |
//! | Hostile input, typed refusals, never a panic | [`no_single_bit_of_damage_can_panic_a_decode`] and below |
//!
//! Two of §9's cases are pinned one layer down rather than here, because that is
//! the layer where they are reachable at all: a **retired** arena slot needs a
//! generation of `u32::MAX`, which no public mutator can reach in the four
//! billion steps it would take, so `model/store.rs` and `kernel/topo/store.rs`
//! each drive one directly and prove their raw parts carry it. The wire framing
//! carries such a slot too ([`wire`](super::wire)'s own tests). What is here is
//! everything a document can actually be built into.

use super::*;
use crate::camera::{OrbitCamera, Projection};
use crate::command::history::Snapshot;
use crate::cplane::CPlane;
use crate::kernel::geom::Line3;
use crate::kernel::ops::extrude::{extrude, Profile};
use crate::kernel::tol::Tolerance;
use crate::kernel::topo::id::{CapEnd, FaceRole, FeatureId, NameRole, PersistentName};
use crate::kernel::topo::{Curve, SolidId, Topology};
use crate::model::{
    Arena, Document, DrawnCurve, DrawnCurveId, Element, ElementClass, ElementId, Level,
    MapConversion, Placement, ProfileSource, ProjectedCrs, PropertySet, PropertyValue, Provenance,
    Recipe, Unit,
};
use glam::DVec3;

// -- fixtures -----------------------------------------------------------------

fn tol() -> Tolerance {
    Tolerance::default()
}

/// A header with distinguishable values in every field the writer does not
/// choose. The id and the clock come from the boundary (`F2`), so a test is
/// exactly as entitled to invent them as `wasm_api` will be.
fn head() -> Head {
    Head {
        revision: 3,
        parent: RevisionHash::from_bytes([0x5a; 32]),
        next_feature: 9,
        modified: Timestamp::from_millis(1_775_000_999_999),
        ..Head::new(
            DocumentId::from_bytes([
                0x67, 0xe5, 0x50, 0x44, 0x10, 0xb1, 0x42, 0x6f, 0x9a, 0x47, 0x24, 0x9b, 0xc5, 0xf9,
                0x53, 0x24,
            ]),
            Timestamp::from_millis(1_775_000_000_000),
        )
    }
}

/// [`head`] over `snapshot`, with the feature counter advanced past every
/// feature the snapshot names — the topology's and every recipe's, through the
/// same walks [`decode`] cross-checks with, so a fixture cannot drift from the
/// check.
///
/// A real save stamps exactly this (`Head::for_save` reads the session's issuer,
/// which is monotonic and past everything the session minted), so the counter is
/// not a fixture detail to be held fixed: [`parametric`]'s `RECIPE_FEATURE` is a
/// large distinctive number on purpose, and a header frozen at
/// [`head`]'s literal 9 would make that document unopenable rather than
/// representative. The fixtures whose features are small — every other one here,
/// including the frozen v1 fixture's — keep [`head`]'s value untouched and
/// therefore their bytes.
fn saved(snapshot: Snapshot) -> DocumentFile {
    let highest = topo::highest_feature(&snapshot.topology)
        .max(file::highest_recipe_feature(&snapshot.document));
    let mut head = head();
    if let Some(highest) = highest {
        head.next_feature = head.next_feature.max(highest.saturating_add(1));
    }
    DocumentFile::new(head, snapshot)
}

/// The whole-file refusal, for the tests that assert one. [`DocumentFile`] holds
/// an [`OrbitCamera`], which has no `PartialEq`, so a `Result` carrying one
/// cannot be compared directly.
fn refusal(bytes: &[u8]) -> LoadError {
    decode(bytes).expect_err("these bytes must be refused")
}

fn rectangle(width: f64, depth: f64) -> [DVec3; 4] {
    [
        DVec3::ZERO,
        DVec3::new(width, 0.0, 0.0),
        DVec3::new(width, depth, 0.0),
        DVec3::new(0.0, depth, 0.0),
    ]
}

/// A prism, built the way production builds one: through
/// [`extrude`](crate::kernel::ops::extrude::extrude), so the
/// [`PersistentName`]s in the file are the ones a real document carries.
fn prism(
    topology: &mut Topology,
    outer: &[DVec3],
    holes: &[&[DVec3]],
    height: f64,
    feature: u32,
) -> SolidId {
    extrude(
        topology,
        &Profile::polygon(outer, holes),
        DVec3::Z * height,
        FeatureId::new(feature),
        &tol(),
    )
    .expect("a closed ring sweeps")
}

/// The empty document: no elements, no levels, no geometry, no georeference.
///
/// The case that is easiest to get wrong by accident and impossible to notice —
/// a "new document" that will not save is a product with no first five minutes.
fn empty() -> Snapshot {
    Snapshot::default()
}

/// One wall with an opening in it: a level, a voiding relation, property sets of
/// every value kind, a colour override, a **rotated** placement, a
/// georeference whose axis pair is deliberately not unit length, and the two
/// shapes a drawn curve comes in.
fn wall_with_opening() -> Snapshot {
    let mut topology = Topology::new();
    let wall_solid = prism(&mut topology, &rectangle(4.0, 0.3), &[], 2.7, 1);
    let opening_solid = prism(&mut topology, &rectangle(0.9, 0.3), &[], 2.1, 2);

    let mut document = Document::new();
    document.set_display_unit(Unit::Millimetre);
    document.set_tolerance(Tolerance::new(1e-7, 1e-9, 2e-5).expect("join above linear"));
    document.set_georef(Some(
        // `(3, 4)` rather than `(0.6, 0.8)`: IFC's axis attributes are
        // components, `georef.rs` stores them verbatim, and a codec that
        // normalised on the way through would scale the site by five.
        MapConversion::new(
            ProjectedCrs::from_epsg(25832),
            512_345.678,
            6_179_876.543,
            42.5,
            3.0,
            4.0,
            0.999_6,
        )
        .expect("a realistic georeference"),
    ));

    let ground = document.add_level(Level::new("Ground Floor", 0.0).expect("finite"));
    let upper = document.add_level(Level::new("Level 2", 3.2).expect("finite"));

    let wall = document.add_element(ElementClass::Wall);
    assert!(document.assign_level(wall, Some(ground)));
    let frame = CPlane::new(
        DVec3::new(1.5, -2.25, 0.75),
        DVec3::new(1.0, 2.0, 3.0),
        DVec3::new(-2.0, 1.0, 0.5),
        &tol(),
    )
    .expect("independent directions");
    {
        let element = document.element_mut(wall).expect("just added");
        element.set_name(Some("Party wall".to_string()));
        element.set_solid(Some(wall_solid)).expect("authored");
        element.set_color_override(Some([0x2e, 0x9f, 0x4a, 0xff]));
        element.set_placement(Placement::from_frame(frame));

        let mut common = PropertySet::new("Pset_WallCommon");
        common.set("IsExternal", PropertyValue::boolean(true));
        common.set("LoadBearing", PropertyValue::boolean(false));
        common.set(
            "ThermalTransmittance",
            PropertyValue::number(0.18).expect("finite"),
        );
        common.set("Reference", PropertyValue::text("W-01"));
        common.set("Width", PropertyValue::length(0.3).expect("finite"));
        common.set("GrossArea", PropertyValue::area(10.8).expect("valid"));
        common.set("NetVolume", PropertyValue::volume(3.24).expect("valid"));
        common.set("LayerCount", PropertyValue::count(-3));
        element.add_property_set(common);
        // Two sets with one name: IFC permits it, so the file must keep both.
        element.add_property_set(PropertySet::new("Pset_WallCommon"));
    }

    let opening = document.add_element(ElementClass::Opening);
    {
        let element = document.element_mut(opening).expect("just added");
        // The empty name is a name, and distinct from no name at all.
        element.set_name(Some(String::new()));
        element.set_solid(Some(opening_solid)).expect("authored");
    }
    document.void(wall, opening).expect("a wall hosts openings");

    // An unnamed, unplaced element on the upper level, so the file carries an
    // element with nothing but a class as well as one with everything.
    let slab = document.add_element(ElementClass::Slab);
    assert!(document.assign_level(slab, Some(upper)));

    // Setting-out geometry (`3.5`, carried by `F1b`): one open and one closed,
    // because closedness is a stored flag and a codec that dropped it would
    // round-trip the corners and lose a side. The ring's first corner is
    // **not** repeated — that is what `closed` means — and both are off the
    // world plane, so a decoder that rebuilt them flat would be caught.
    let curve_tol = *document.tolerance();
    document.add_curve(
        DrawnCurve::polyline(
            vec![
                DVec3::new(-1.0, -1.0, 0.0),
                DVec3::new(5.0, -1.0, 0.0),
                DVec3::new(5.0, 2.5, 1.25),
            ],
            &curve_tol,
        )
        .expect("three distinct corners"),
    );
    document.add_curve(
        DrawnCurve::closed_polyline(
            vec![
                DVec3::new(0.0, 0.0, 3.2),
                DVec3::new(4.0, 0.0, 3.2),
                DVec3::new(4.0, 0.3, 3.2),
                DVec3::new(0.0, 0.3, 3.2),
            ],
            &curve_tol,
        )
        .expect("a ring of four"),
    );

    Snapshot { document, topology }
}

/// A document whose arenas have all been **worked**: elements, levels and a
/// whole solid removed, so every free list is non-empty and generations have
/// advanced.
///
/// This is the fixture §4.3.5 is really about. A codec that stored only live
/// values would round-trip its contents and quietly renumber every id in it.
fn worked_free_lists() -> Snapshot {
    let mut topology = Topology::new();
    let kept = prism(&mut topology, &rectangle(2.0, 2.0), &[], 1.0, 1);
    let doomed = prism(&mut topology, &rectangle(1.0, 1.0), &[], 1.0, 2);
    assert!(topology.remove_solid(doomed), "the second solid was live");
    assert!(
        !topology.vertices().free_list().is_empty(),
        "a worked arena"
    );

    let mut document = Document::new();
    let scratch = document.add_level(Level::new("Scratch", -1.0).expect("finite"));
    let ground = document.add_level(Level::new("Ground Floor", 0.0).expect("finite"));
    assert!(document.remove_level(scratch));

    let discarded = document.add_element(ElementClass::Generic);
    let column = document.add_element(ElementClass::Column);
    assert!(document.remove_element(discarded));
    assert!(document.assign_level(column, Some(ground)));
    document
        .element_mut(column)
        .expect("just added")
        .set_solid(Some(kept))
        .expect("authored");

    // Re-fill one freed slot, so the file carries a generation past zero on a
    // *live* value as well as on an empty one.
    let beam = document.add_element(ElementClass::Beam);
    assert_ne!(
        beam.entity().generation(),
        0,
        "the test needs a recycled slot"
    );

    Snapshot { document, topology }
}

/// A prism with a **through hole**: a face with an inner loop, and the extra
/// ring of walls it sweeps.
fn through_hole() -> Snapshot {
    let mut topology = Topology::new();
    let hole = [
        DVec3::new(1.0, 1.0, 0.0),
        DVec3::new(1.0, 2.0, 0.0),
        DVec3::new(2.0, 2.0, 0.0),
        DVec3::new(2.0, 1.0, 0.0),
    ];
    let holed = prism(&mut topology, &rectangle(3.0, 3.0), &[&hole], 1.0, 1);

    let mut document = Document::new();
    let slab = document.add_element(ElementClass::Slab);
    document
        .element_mut(slab)
        .expect("just added")
        .set_solid(Some(holed))
        .expect("authored");

    Snapshot { document, topology }
}

/// A solid with a **void shell** — a cavity inside a block. The only shape whose
/// `Solid::voids` is non-empty, so it is the only one that proves the codec
/// carries more than a solid's outer boundary.
fn void_shell() -> Snapshot {
    let (topology, cavity) = crate::kernel::topo::test_shapes::box_with_void();
    assert!(
        !topology
            .solid(cavity)
            .expect("just built")
            .voids()
            .is_empty(),
        "the fixture must have a void, or this proves nothing"
    );

    let mut document = Document::new();
    let mass = document.add_element(ElementClass::Generic);
    document
        .element_mut(mass)
        .expect("just added")
        .set_solid(Some(cavity))
        .expect("authored");

    Snapshot { document, topology }
}

/// A **parametric** document (`7.2`): one derived element carrying the
/// [`Recipe`] that rebuilds it, one derived element carrying none, and one
/// authored element, over the closed curve the recipe sweeps.
///
/// Built through [`Document::from_parts`] rather than through a mutator,
/// because there is no door into the element arena that mints a derived element
/// — `Document::add_element` calls `Element::new` and `add_derived_element` is
/// `7.1`'s. The arena is the same one the decoder rebuilds, so a fixture
/// assembled this way is exactly the document a file has to be able to carry.
fn parametric() -> Snapshot {
    let mut document = Document::new();
    let curve_tol = *document.tolerance();
    let outer = document.add_curve(
        DrawnCurve::closed_polyline(
            vec![
                DVec3::new(0.0, 0.0, 0.0),
                DVec3::new(4.0, 0.0, 0.0),
                DVec3::new(4.0, 0.3, 0.0),
                DVec3::new(0.0, 0.3, 0.0),
            ],
            &curve_tol,
        )
        .expect("a ring of four"),
    );

    let mut elements = Arena::new();
    elements.insert(Element::derived_from(ElementClass::Wall, the_recipe(outer)));
    // The other derived state, and the one a v1 file's provenance tag decodes
    // to: derived, and this file does not say from what.
    elements.insert(Element::derived(ElementClass::Slab));
    elements.insert(Element::new(ElementClass::Column));

    // One stored frame (`TOOL-106`'s block), so the shared round-trip and
    // determinism sweeps cover what `persist::doc`'s own tests pin byte for
    // byte — and `from_parts` hands the map over exactly as the decoder does.
    let mut stored_frames = std::collections::BTreeMap::new();
    stored_frames.insert(
        "Section A".to_owned(),
        CPlane::from_parts(
            DVec3::new(1.5, -2.0, 3.25),
            DVec3::X,
            DVec3::Y,
            DVec3::Z,
            &curve_tol,
        )
        .expect("orthonormal within tolerance"),
    );

    let document = Document::from_parts(
        elements,
        document.level_arena().clone(),
        document.curve_arena().clone(),
        stored_frames,
        document
            .sections()
            .map(|(n, f)| (n.to_owned(), f))
            .collect(),
        std::collections::BTreeMap::new(),
        document.contour_index(),
        std::collections::BTreeMap::new(),
        *document.tolerance(),
        document.display_unit(),
        document.georef().cloned(),
    );

    Snapshot {
        document,
        topology: Topology::new(),
    }
}

/// The recipe [`parametric`] carries: a distinctive feature id, an oblique
/// sweep — a leaning wall, which is exactly what a stored *vector* can express
/// and a stored height cannot — and the curve it traces.
fn the_recipe(outer: DrawnCurveId) -> Recipe {
    Recipe::extrusion(
        FeatureId::new(RECIPE_FEATURE),
        ProfileSource::Curve { outer },
        DVec3::new(0.35, -0.15, 2.7),
    )
}

/// The feature id [`the_recipe`] names. Distinctive on purpose: it is what a
/// rebuild derives every persistent name from, so a codec that dropped or
/// reissued it would rename every face of the solid the next regeneration
/// produced.
const RECIPE_FEATURE: u32 = 0x5a3c_1907;

/// Every document the round-trip and determinism tests sweep.
fn representative() -> Vec<(&'static str, Snapshot)> {
    vec![
        ("empty", empty()),
        ("wall with an opening", wall_with_opening()),
        ("worked free lists", worked_free_lists()),
        ("a through hole", through_hole()),
        ("a void shell", void_shell()),
        ("a parametric element", parametric()),
    ]
}

// -- round trip ---------------------------------------------------------------

/// §4.3.4 and §9's first line: `decode(encode(s)) == s`, under the same
/// `PartialEq` undo already relies on — so the equality's meaning is pinned by
/// something other than this test.
#[test]
fn every_representative_document_round_trips() {
    for (name, snapshot) in representative() {
        let file = saved(snapshot.clone());
        let bytes = encode(&file).unwrap_or_else(|e| panic!("{name}: {e}"));
        let back = decode(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));

        assert_eq!(
            back.snapshot.document, snapshot.document,
            "{name}: document"
        );
        assert_eq!(
            back.snapshot.topology, snapshot.topology,
            "{name}: topology"
        );
        assert_eq!(back.snapshot, snapshot, "{name}");
        assert_eq!(back.head, file.head, "{name}: header");
    }
}

/// The georeference is document state and travels **as stored** — including the
/// axis pair's length, which IFC allows to be anything and which `georef.rs`
/// keeps verbatim so an export writes back what an import read.
#[test]
fn a_georeference_survives_with_its_axis_pair_unnormalised() {
    let snapshot = wall_with_opening();
    let bytes = encode(&saved(snapshot)).expect("a georeferenced document");
    let georef = decode(&bytes)
        .expect("its own bytes")
        .snapshot
        .document
        .georef()
        .cloned()
        .expect("the georeference was set");

    assert_eq!(georef.x_axis_abscissa(), 3.0);
    assert_eq!(georef.x_axis_ordinate(), 4.0);
    assert_eq!(georef.scale(), 0.999_6);
    assert_eq!(georef.target_crs().epsg(), Some(25832));
    // And a document without one still says so, rather than acquiring a null
    // conversion that would look like a georeference at the origin.
    let plain = encode(&saved(empty())).expect("an empty document");
    assert!(!decode(&plain)
        .expect("its own bytes")
        .snapshot
        .document
        .is_georeferenced());
}

/// The datum rides the georef record end-to-end (`F9c`): a declared one
/// round-trips verbatim, and an absent one stays absent — the distinction the
/// resolution rule reads. The fixture documents declare none, so the frozen
/// v2 bytes pin only the absent half; this is the declared half.
#[test]
fn a_vertical_datum_survives_the_round_trip() {
    let mut snapshot = wall_with_opening();
    let declared = snapshot
        .document
        .georef()
        .cloned()
        .expect("the fixture is georeferenced")
        .with_vertical_datum(crate::model::VerticalDatum::named("RH2000"));
    snapshot.document.set_georef(Some(declared));

    let bytes = encode(&saved(snapshot)).expect("a datum-bearing document");
    let georef = decode(&bytes)
        .expect("its own bytes")
        .snapshot
        .document
        .georef()
        .cloned()
        .expect("the georeference was set");
    assert_eq!(
        georef
            .vertical_datum()
            .map(crate::model::VerticalDatum::name),
        Some("RH2000")
    );

    // Absent stays absent — never a guess, and never conflated with the
    // declared case above.
    let plain = encode(&saved(wall_with_opening())).expect("no datum declared");
    assert_eq!(
        decode(&plain)
            .expect("its own bytes")
            .snapshot
            .document
            .georef()
            .and_then(|g| g.vertical_datum().cloned()),
        None
    );
}

/// Every element class survives the codec, including `Site` (`F9c`): the tag
/// is the class's own, not `Generic`'s fallback — which is the assertion that
/// would fail if the `Site` arm ever collided with the unknown-tag rule.
#[test]
fn every_element_class_survives_the_codec() {
    for class in ElementClass::ALL {
        let mut snapshot = empty();
        snapshot.document.add_element(class);
        let bytes = encode(&saved(snapshot)).expect("a one-element document");
        let back = decode(&bytes).expect("its own bytes");
        let (_, element) = back
            .snapshot
            .document
            .elements()
            .next()
            .expect("the element was set");
        assert_eq!(element.class(), class, "{class:?} came back changed");
    }
}

/// `F1a`'s whole reason, at the level that motivated it: a **rotated** frame
/// comes back bit for bit. Rebuilt through `CPlane::new` instead, this fails —
/// measured at 188 476 of 200 000 random frames before the row landed.
#[test]
fn a_rotated_placement_survives_bit_for_bit() {
    let snapshot = wall_with_opening();
    let before: Vec<Placement> = snapshot
        .document
        .elements()
        .map(|(_, element)| element.placement())
        .collect();
    assert!(
        before
            .iter()
            .any(|placement| *placement != Placement::identity()),
        "the fixture must carry a rotated frame or this proves nothing"
    );

    let bytes = encode(&saved(snapshot)).expect("a placed document");
    let after: Vec<Placement> = decode(&bytes)
        .expect("its own bytes")
        .snapshot
        .document
        .elements()
        .map(|(_, element)| element.placement())
        .collect();

    assert_eq!(after, before);
}

// -- determinism --------------------------------------------------------------

/// §4.3.1, and the property §7.2 stakes content addressing on. Twice over:
/// encoding one document twice, and encoding two documents that are equal but
/// were **built differently** — which is the version that would fail if any map
/// in the model iterated in hash order.
#[test]
fn equal_snapshots_encode_identically() {
    for (name, snapshot) in representative() {
        let once = encode(&saved(snapshot.clone())).unwrap_or_else(|e| panic!("{name}: {e}"));
        let twice = encode(&saved(snapshot)).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(once, twice, "{name}");
    }

    // Two property sets with the same contents, filled in opposite orders. The
    // documents are equal, so the bytes must be.
    let build = |keys: [&str; 3]| {
        let mut document = Document::new();
        let wall = document.add_element(ElementClass::Wall);
        let mut set = PropertySet::new("Pset_WallCommon");
        for key in keys {
            set.set(key, PropertyValue::boolean(true));
        }
        document
            .element_mut(wall)
            .expect("just added")
            .add_property_set(set);
        Snapshot {
            document,
            topology: Topology::new(),
        }
    };
    let forwards = build(["IsExternal", "LoadBearing", "FireRating"]);
    let backwards = build(["FireRating", "LoadBearing", "IsExternal"]);
    assert_eq!(forwards, backwards, "the fixtures must be equal documents");
    assert_eq!(
        encode(&saved(forwards)).expect("a small document"),
        encode(&saved(backwards)).expect("a small document")
    );
}

/// P4, in bytes: the camera is written and **is not part of model identity**, so
/// a camera move must leave the critical chunks — the ones a revision hash and
/// every skip-write comparison are computed over — byte for byte unchanged.
#[test]
fn a_camera_move_changes_no_critical_chunk() {
    let mut still = saved(wall_with_opening());
    still.view = Some(OrbitCamera::default());
    let mut moved = still.clone();
    let camera = moved.view.as_mut().expect("just set");
    camera.yaw += 0.5;
    camera.projection = Projection::Orthographic;

    let still_bytes = encode(&still).expect("a document");
    let moved_bytes = encode(&moved).expect("a document");
    assert_ne!(still_bytes, moved_bytes, "the view chunk did change");

    let critical = |bytes: &[u8]| -> Vec<u8> {
        let container = Container::read(bytes, &[DOC, TOPO]).expect("a written file");
        let mut out = container.payload(DOC).expect("DOC").to_vec();
        out.extend_from_slice(container.payload(TOPO).expect("TOPO"));
        out
    };
    assert_eq!(critical(&still_bytes), critical(&moved_bytes));
}

// -- ids and the feature counter ----------------------------------------------

/// §4.3.5. Live handles resolve to the same entities, **stale ones still miss**,
/// and the next allocation lands in the slot it would have landed in without the
/// save — which is the half that a codec storing only live values gets wrong
/// while passing every equality test.
#[test]
fn ids_survive_a_load_and_stale_ones_still_miss() {
    let mut snapshot = worked_free_lists();

    // A handle deliberately killed before the save.
    let doomed = snapshot.document.add_element(ElementClass::Generic);
    assert!(snapshot.document.remove_element(doomed));

    let live: Vec<ElementId> = snapshot.document.elements().map(|(id, _)| id).collect();
    let solids: Vec<SolidId> = snapshot.topology.solids().ids().collect();
    assert!(!live.is_empty() && !solids.is_empty());

    let bytes = encode(&saved(snapshot.clone())).expect("a worked document");
    let mut back = decode(&bytes).expect("its own bytes").snapshot;

    for id in &live {
        assert_eq!(
            back.document.element(*id).map(crate::model::Element::class),
            snapshot
                .document
                .element(*id)
                .map(crate::model::Element::class),
            "{id:?} did not survive"
        );
    }
    for id in &solids {
        assert!(back.topology.solid(*id).is_some(), "{id:?} did not survive");
    }
    assert!(
        back.document.element(doomed).is_none(),
        "a handle dead before the save must stay dead after it"
    );

    // No remap-on-load: the next id minted is the one the un-saved document
    // would have minted, slot and generation both.
    assert_eq!(
        back.document.add_element(ElementClass::Beam),
        snapshot.document.add_element(ElementClass::Beam)
    );
}

/// §2's silent corruption, refused: the counter that outlives the session has to
/// be past every feature in the file, and minting after a load must not produce
/// a [`PersistentName`] the topology already holds.
#[test]
fn the_feature_counter_continues_without_minting_a_duplicate_name() {
    let snapshot = wall_with_opening();
    let highest = topo::highest_feature(&snapshot.topology).expect("the fixture is extruded");

    let mut source = saved(snapshot);
    source.head.next_feature = highest + 1;
    let bytes = encode(&source).expect("a document");
    let mut back = decode(&bytes).expect("its own bytes");

    // Mint the next feature the way the app would, and check the names it
    // produces are new to this topology.
    let minted = FeatureId::new(back.head.next_feature);
    back.head.next_feature += 1;
    let existing: Vec<PersistentName> = back
        .snapshot
        .topology
        .faces()
        .iter()
        .map(|(_, face)| face.name())
        .collect();
    let fresh = PersistentName::new(minted, NameRole::Face(FaceRole::Cap(CapEnd::Start)));
    assert!(
        !existing.contains(&fresh),
        "the counter minted a name the file already carries"
    );
    assert!(
        existing.iter().all(|name| name.from().get() <= highest),
        "the fixture's names must all be behind the counter"
    );
}

/// And the file that would cause it is refused rather than loaded.
#[test]
fn a_feature_counter_behind_the_file_is_refused() {
    let snapshot = wall_with_opening();
    let highest = topo::highest_feature(&snapshot.topology).expect("the fixture is extruded");

    let mut source = saved(snapshot);
    source.head.next_feature = highest;
    let bytes = encode(&source).expect("a document");

    assert_eq!(
        refusal(&bytes),
        LoadError::FeatureCounterBehind {
            next: highest,
            found: highest,
        }
    );

    // One past is the boundary, and it loads.
    source.head.next_feature = highest + 1;
    assert!(decode(&encode(&source).expect("a document")).is_ok());
}

/// The other half of the same corruption (`F1d`). Since `7.2` a **recipe**
/// carries a [`FeatureId`] as well, and the decoder adopts it verbatim (§4.3.5),
/// so a counter behind *it* mints duplicate [`PersistentName`]s at the first
/// regeneration rather than at the first extrude — later, and just as silent.
/// This fixture's topology is empty, so the recipe is the only thing that can
/// raise the refusal: before `F1d` the file below loaded clean.
#[test]
fn a_recipe_naming_a_spent_feature_is_refused() {
    let snapshot = parametric();
    assert!(
        topo::highest_feature(&snapshot.topology).is_none(),
        "the fixture must name its feature in the recipe alone, or this proves nothing"
    );

    // The head is stamped, never the recipe: the id in the file is what every
    // name a rebuild mints is derived from, so a test that moved it would be
    // testing a document no session could have produced.
    let mut source = saved(snapshot);
    source.head.next_feature = RECIPE_FEATURE;
    let bytes = encode(&source).expect("a parametric document");

    assert_eq!(
        refusal(&bytes),
        LoadError::FeatureCounterBehind {
            next: RECIPE_FEATURE,
            found: RECIPE_FEATURE,
        },
        "the same refusal the topology's half raises, with the same two numbers"
    );

    // One past is the boundary, and it loads.
    source.head.next_feature = RECIPE_FEATURE + 1;
    assert!(decode(&encode(&source).expect("a parametric document")).is_ok());
}

/// The two halves **compose** rather than shadow each other: a counter
/// comfortably past every name the topology holds is still refused when a recipe
/// names a spent feature. That is the whole shape of the defect `F1d` closed —
/// the topology arm answering for a file it had only half read.
#[test]
fn a_counter_past_the_topology_is_still_refused_by_a_recipe() {
    let mut snapshot = wall_with_opening();
    let (curve, _) = snapshot
        .document
        .curves()
        .next()
        .expect("the fixture draws setting-out curves");
    snapshot
        .document
        .add_derived_element(ElementClass::Wall, the_recipe(curve));

    let in_topology = topo::highest_feature(&snapshot.topology).expect("the fixture is extruded");
    assert!(
        in_topology < RECIPE_FEATURE,
        "the recipe must be the higher of the two, or the composition is untested"
    );

    let mut source = saved(snapshot);
    source.head.next_feature = in_topology + 1;
    let bytes = encode(&source).expect("a document with one derived element");

    assert_eq!(
        refusal(&bytes),
        LoadError::FeatureCounterBehind {
            next: in_topology + 1,
            found: RECIPE_FEATURE,
        },
        "the reported `found` is the largest feature in the file, whichever half holds it"
    );
}

// -- the reserved arc ---------------------------------------------------------

/// The tag is spent and the variant is refused, on **both** sides. Encoding one
/// is a typed refusal rather than a file that saves and comes back changed;
/// decoding the tag is a typed refusal rather than an arc rebuilt through a
/// constructor that re-derives its own basis.
#[test]
fn an_arc_is_reserved_on_both_sides() {
    use crate::kernel::geom::Arc;
    use std::f64::consts::FRAC_PI_2;

    let mut topology = Topology::new();
    let name = PersistentName::new(FeatureId::new(1), NameRole::Body);
    let start = topology.add_vertex(DVec3::new(2.0, 0.0, 0.0), name);
    let end = topology.add_vertex(DVec3::new(0.0, 2.0, 0.0), name);
    let arc = Arc::new(
        DVec3::ZERO,
        2.0,
        DVec3::X,
        DVec3::Z,
        (0.0, FRAC_PI_2),
        &tol(),
    )
    .expect("a quarter circle");
    topology
        .add_edge(start, end, Curve::Arc(arc), name)
        .expect("both vertices are live");

    let snapshot = Snapshot {
        document: Document::new(),
        topology,
    };
    assert_eq!(
        encode(&saved(snapshot)),
        Err(SaveError::ReservedCurve),
        "an arc must not be written as something it is not"
    );

    // The decode side, reached by putting the reserved tag where a straight
    // edge's tag is.
    let mut lined = Topology::new();
    let start = lined.add_vertex(DVec3::ZERO, name);
    let end = lined.add_vertex(DVec3::X, name);
    lined
        .add_edge(
            start,
            end,
            Curve::Line(Line3::new(DVec3::ZERO, DVec3::X)),
            name,
        )
        .expect("both vertices are live");

    let mut payload = topo::encode(&lined).expect("a straight edge");
    // The vertex arena — count, two slots of `generation | present | point |
    // name`, an empty free list — then the edge arena's count, its one slot's
    // generation and presence flag, and the two vertex handles.
    let vertex_slot = 4 + 1 + 3 * 8 + BODY_NAME_BYTES;
    let tag = 4 + 2 * vertex_slot + 4 + 4 + 4 + 1 + 8 + 8;
    assert_eq!(
        payload[tag], 0,
        "a line's tag is 0, or this hits the wrong byte"
    );

    payload[tag] = 1;
    assert_eq!(
        topo::decode(&payload, &tol()),
        Err(LoadError::ReservedCurve)
    );
}

/// Bytes a `NameRole::Body` name occupies: a feature id and the role tag.
const BODY_NAME_BYTES: usize = 4 + 1;

// -- the camera ---------------------------------------------------------------

/// The viewpoint round-trips, and its absence is a state of its own — a file
/// saved without one must not come back with a default camera pretending to be
/// the one the user left.
#[test]
fn the_view_chunk_round_trips_and_its_absence_is_not_a_default() {
    let mut source = saved(wall_with_opening());
    let camera = OrbitCamera {
        target: DVec3::new(1.5, -2.0, 0.75),
        yaw: 0.9,
        pitch: -0.4,
        distance: 42.0,
        fov_y: 0.7,
        projection: Projection::Orthographic,
        z_near: 0.25,
        z_far: 900.0,
    };
    source.view = Some(camera.clone());

    let back = decode(&encode(&source).expect("a document")).expect("its own bytes");
    let read = back.view.expect("the view chunk was written");
    assert_eq!(read.target, camera.target);
    assert_eq!(
        [
            read.yaw,
            read.pitch,
            read.distance,
            read.fov_y,
            read.z_near,
            read.z_far
        ],
        [
            camera.yaw,
            camera.pitch,
            camera.distance,
            camera.fov_y,
            camera.z_near,
            camera.z_far
        ]
    );
    assert_eq!(read.projection, camera.projection);

    source.view = None;
    assert!(decode(&encode(&source).expect("a document"))
        .expect("its own bytes")
        .view
        .is_none());
}

/// **An unreadable `view` costs the viewpoint, never the document.** Both ways
/// it can be unreadable: a projection tag from a newer Aurora, and a pose that
/// is not a pose. Refusing either would make an ancillary chunk critical for the
/// person whose drawing will not open — which is the one thing the case bit
/// exists to prevent.
#[test]
fn an_unreadable_view_costs_the_viewpoint_not_the_document() {
    let mut source = saved(wall_with_opening());
    source.view = Some(OrbitCamera::default());
    let document = decode(&encode(&source).expect("a document"))
        .expect("its own bytes")
        .snapshot;

    for damage in [
        // A projection this build has never heard of.
        |payload: &mut Vec<u8>| payload[3 * 8 + 4 * 8] = 7,
        // A yaw that is not a number.
        |payload: &mut Vec<u8>| payload[3 * 8..3 * 8 + 8].copy_from_slice(&f64::NAN.to_le_bytes()),
        // A payload from a newer Aurora that grew a field.
        |payload: &mut Vec<u8>| payload.push(0),
        // Or one from an older one that had fewer.
        |payload: &mut Vec<u8>| {
            payload.pop();
        },
    ] {
        let mut payload = view::encode(&OrbitCamera::default());
        damage(&mut payload);

        let mut writer = Writer::new(&head());
        writer
            .push(
                DOC,
                &doc::encode(&document.document, SchemaVersion::CURRENT).expect("a document"),
            )
            .expect("a fresh id");
        writer
            .push(TOPO, &topo::encode(&document.topology).expect("a topology"))
            .expect("a fresh id");
        writer.push(VIEW, &payload).expect("a fresh id");
        let bytes = writer.finish();

        let back = decode(&bytes).expect("the document must still open");
        assert!(back.view.is_none(), "an unreadable pose must be dropped");
        assert_eq!(back.snapshot, document);
    }
}

// -- hostile input ------------------------------------------------------------

/// **No prefix of a document is a document.** A save cut short by a crash, a
/// quota or a closed tab is refused wherever it stopped, typed rather than by
/// panicking.
#[test]
fn no_prefix_of_a_document_is_a_document() {
    let bytes = encode(&saved(through_hole())).expect("a document");
    for cut in 0..bytes.len() {
        assert!(
            decode(&bytes[..cut]).is_err(),
            "accepted the first {cut} of {} bytes",
            bytes.len()
        );
    }
    assert!(decode(&bytes).is_ok());
}

/// **Nothing a decoder is handed can panic it** (§4.3.3). Every byte of a whole
/// file, flipped two ways: the container's checksums catch the damage, and the
/// point of the sweep is that the *decode path* survives being asked.
#[test]
fn no_single_bit_of_damage_can_panic_a_decode() {
    let clean = encode(&saved(wall_with_opening())).expect("a document");
    for byte in 0..clean.len() {
        for bit in [0x01u8, 0x80] {
            let mut damaged = clean.clone();
            damaged[byte] ^= bit;
            assert!(
                decode(&damaged).is_err(),
                "byte {byte} bit {bit:#04x} passed the checksum"
            );
        }
    }
}

/// And the same sweep **inside** a chunk, where the checksum cannot help. This
/// is the one that exercises the payload codecs themselves: every mutation is
/// either a value the constructors accept or a typed refusal, and never a panic,
/// an unchecked index, or an allocation on a number out of the file.
#[test]
fn no_mutation_of_a_payload_can_panic_its_codec() {
    let snapshot = wall_with_opening();
    let document = doc::encode(&snapshot.document, SchemaVersion::CURRENT).expect("a document");
    let topology = topo::encode(&snapshot.topology).expect("a topology");

    for byte in 0..document.len() {
        for bit in [0x01u8, 0x40, 0x80] {
            let mut damaged = document.clone();
            damaged[byte] ^= bit;
            let _ = doc::decode(&damaged, SchemaVersion::CURRENT);
        }
    }
    for byte in 0..topology.len() {
        for bit in [0x01u8, 0x40, 0x80] {
            let mut damaged = topology.clone();
            damaged[byte] ^= bit;
            let _ = topo::decode(&damaged, &tol());
        }
    }

    // And the arm `wall_with_opening` cannot reach, because nothing in it is
    // derived: a recipe's two tags, its feature id and its curve handle are as
    // much hostile input as any other field (`7.2`).
    let parametric =
        doc::encode(&parametric().document, SchemaVersion::CURRENT).expect("a parametric document");
    for byte in 0..parametric.len() {
        for bit in [0x01u8, 0x40, 0x80] {
            let mut damaged = parametric.clone();
            damaged[byte] ^= bit;
            let _ = doc::decode(&damaged, SchemaVersion::CURRENT);
        }
    }
}

/// The allocation guard, at the level a chunk checksum would not catch: an empty
/// document's `DOC ` payload has a known shape, so its counts can be reached by
/// offset and made hostile.
#[test]
fn a_count_larger_than_the_chunk_is_refused_before_anything_is_reserved() {
    let mut payload =
        doc::encode(&Document::new(), SchemaVersion::CURRENT).expect("an empty document");
    // tolerance (3 f64) | unit tag | georef flag | 6 counts, all zero
    // (slots and free list for each of the three arenas) | 2 relation halves
    // | the v3 curve-owner count (`TOOL-142`) | the v4 contour settings
    // (`TOOL-263`: a u32 cadence and an f64 interval, the (5, 1.0) default)
    // | the v5 section count (`TOOL-203`, zero — no cut stored)
    // | the v6 param count (`TOOL-449`, zero — no param held)
    assert_eq!(
        payload.len(),
        3 * 8 + 1 + 1 + 6 * 4 + 2 * 4 + 4 + 4 + 8 + 4 + 4
    );

    let level_slots = 3 * 8 + 1 + 1;
    payload[level_slots..level_slots + 4].copy_from_slice(&u32::MAX.to_le_bytes());

    assert_eq!(
        doc::decode(&payload, SchemaVersion::CURRENT),
        Err(LoadError::ImplausibleCount {
            part: Part::Levels,
            declared: u32::MAX,
            each: 5,
            available: payload.len() - level_slots - 4,
        })
    );
}

/// A tag from a newer Aurora is refused, not taken for the last variant this
/// build knows. The display unit is the cheapest place to say so and the worst
/// place to get it wrong: a document silently reinterpreted from millimetres is
/// a drawing that is off by a thousand.
#[test]
fn a_variant_tag_this_build_does_not_know_is_refused() {
    let mut payload =
        doc::encode(&Document::new(), SchemaVersion::CURRENT).expect("an empty document");
    payload[3 * 8] = 6;

    assert_eq!(
        doc::decode(&payload, SchemaVersion::CURRENT),
        Err(LoadError::UnknownVariant {
            part: Part::DisplayUnit,
            tag: 6,
        })
    );
}

// -- drawn curves (`F1b`) ------------------------------------------------------

/// A document holding one three-corner open polyline and **nothing else**, so
/// every byte of the curve arena can be reached by arithmetic.
fn one_curve() -> Document {
    let mut document = Document::new();
    let tol = *document.tolerance();
    document.add_curve(
        DrawnCurve::polyline(
            vec![
                DVec3::ZERO,
                DVec3::new(3.0, 0.0, 0.0),
                DVec3::new(3.0, 2.0, 0.0),
            ],
            &tol,
        )
        .expect("three distinct corners"),
    );
    document
}

/// Tolerance (3 f64), display unit tag, georef flag.
const DOC_PREFIX: usize = 3 * 8 + 1 + 1;

/// An arena with no slots and no free list: two zero counts.
const EMPTY_ARENA: usize = 4 + 4;

/// Where [`one_curve`]'s kind tag lands: the prefix, two empty arenas (levels,
/// elements), then the curve arena's slot count, the slot's generation and its
/// presence flag.
const KIND_TAG: usize = DOC_PREFIX + 2 * EMPTY_ARENA + 4 + 4 + 1;

/// And the three fields behind it: the closed flag, the corner count, the first
/// corner.
const CLOSED_FLAG: usize = KIND_TAG + 1;
const CORNER_COUNT: usize = CLOSED_FLAG + 1;
const FIRST_CORNER: usize = CORNER_COUNT + 4;

/// The arc tag is **spent and refused**, on the document's curves exactly as on
/// the topology's (`persist/topo.rs`). A build that took tag `1` for a polyline
/// would read a future file's arc as a straight chord through its endpoints and
/// say nothing.
#[test]
fn a_reserved_curve_kind_is_refused_rather_than_read_as_a_polyline() {
    let mut payload = doc::encode(&one_curve(), SchemaVersion::CURRENT).expect("one curve");
    assert_eq!(payload[KIND_TAG], 0, "the polyline tag is where it is said");

    payload[KIND_TAG] = 1;
    assert_eq!(
        doc::decode(&payload, SchemaVersion::CURRENT),
        Err(LoadError::ReservedCurve)
    );

    // And a kind neither this build nor the reservation knows is a refusal that
    // names the drawn curve, not the edge carrier that shares the word.
    payload[KIND_TAG] = 2;
    assert_eq!(
        doc::decode(&payload, SchemaVersion::CURRENT),
        Err(LoadError::UnknownVariant {
            part: Part::DrawnCurve,
            tag: 2,
        })
    );
}

/// §4.3.3 where it bites hardest for this chunk: a file is **not** a way past
/// `DrawnCurve`'s constructor. Each of these is a curve the drawing tool that
/// minted it would have refused, and the refusal comes from the model type
/// rather than from a second copy of its rule in the codec.
#[test]
fn a_curve_its_own_constructor_refuses_does_not_enter_through_a_file() {
    let clean = doc::encode(&one_curve(), SchemaVersion::CURRENT).expect("one curve");
    let second_corner = FIRST_CORNER + 3 * 8;

    // Two corners in one place: a segment with no direction.
    let mut collapsed = clean.clone();
    collapsed.copy_within(FIRST_CORNER..FIRST_CORNER + 3 * 8, second_corner);
    assert_eq!(
        doc::decode(&collapsed, SchemaVersion::CURRENT),
        Err(LoadError::Refused {
            part: Part::DrawnCurve
        })
    );

    // A coordinate that is not a coordinate.
    let mut infinite = clean.clone();
    infinite[FIRST_CORNER..FIRST_CORNER + 8].copy_from_slice(&f64::INFINITY.to_le_bytes());
    assert_eq!(
        doc::decode(&infinite, SchemaVersion::CURRENT),
        Err(LoadError::Refused {
            part: Part::DrawnCurve
        })
    );

    // A count of one: below the minimum for either kind of polyline, and the
    // trailing corners then read as the relation halves, which is why the
    // constructor's refusal has to come first.
    let mut single = clean;
    single[CORNER_COUNT..CORNER_COUNT + 4].copy_from_slice(&1u32.to_le_bytes());
    assert_eq!(
        doc::decode(&single, SchemaVersion::CURRENT),
        Err(LoadError::Refused {
            part: Part::DrawnCurve
        })
    );
}

/// Closedness is a **flag**, and it is data: the same four corners are two
/// different curves depending on it, so the file has to carry it and a reader
/// has to refuse a flag that is neither.
#[test]
fn closedness_is_stored_and_its_flag_is_checked() {
    let corners = vec![
        DVec3::ZERO,
        DVec3::new(3.0, 0.0, 0.0),
        DVec3::new(3.0, 2.0, 0.0),
    ];
    let build = |closed: bool| {
        let mut document = Document::new();
        let tol = *document.tolerance();
        let curve = match closed {
            true => DrawnCurve::closed_polyline(corners.clone(), &tol),
            false => DrawnCurve::polyline(corners.clone(), &tol),
        };
        document.add_curve(curve.expect("three distinct corners"));
        document
    };

    let open = build(false);
    let closed = build(true);
    assert_ne!(open, closed, "the flag is what distinguishes them");

    for document in [&open, &closed] {
        let payload = doc::encode(document, SchemaVersion::CURRENT).expect("one curve");
        assert_eq!(
            &doc::decode(&payload, SchemaVersion::CURRENT).expect("its own bytes"),
            document
        );
    }

    // The flag itself is a tag, not a truthiness test: `2` is refused rather
    // than taken for `true`, or two files would encode one document (§4.3.1).
    let mut payload = doc::encode(&open, SchemaVersion::CURRENT).expect("one curve");
    payload[CLOSED_FLAG] = 2;
    assert_eq!(
        doc::decode(&payload, SchemaVersion::CURRENT),
        Err(LoadError::UnknownVariant {
            part: Part::Boolean,
            tag: 2,
        })
    );
}

/// A curve handle resolves to the same curve after a load, for the same reason
/// an element handle does (§4.3.5): the arena's slot and generation are stored,
/// not renumbered.
#[test]
fn a_curve_handle_still_resolves_after_a_load() {
    let snapshot = wall_with_opening();
    let before: Vec<_> = snapshot
        .document
        .curves()
        .map(|(id, curve)| (id, curve.clone()))
        .collect();
    assert_eq!(before.len(), 2, "the fixture must carry curves");

    let bytes = encode(&saved(snapshot)).expect("a document with curves");
    let document = decode(&bytes).expect("its own bytes").snapshot.document;

    assert_eq!(document.curve_count(), before.len());
    for (id, curve) in before {
        assert_eq!(document.curve(id), Some(&curve), "{id:?}");
    }
}

/// A tolerance that is not a tolerance is refused by `Tolerance::new`, not by a
/// second copy of its rule here. Same for the values below it: the decoder asks
/// the type.
#[test]
fn a_value_its_own_constructor_refuses_is_refused() {
    let clean = doc::encode(&Document::new(), SchemaVersion::CURRENT).expect("an empty document");

    for (offset, value) in [
        (0, f64::NAN), // linear
        (0, -1.0),     // linear, non-positive
        (8, 0.0),      // angular, zero
        (16, 1e-12),   // join below linear
        (16, f64::INFINITY),
    ] {
        let mut payload = clean.clone();
        payload[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
        assert_eq!(
            doc::decode(&payload, SchemaVersion::CURRENT),
            Err(LoadError::Refused {
                part: Part::Tolerance
            }),
            "tolerance field at {offset} set to {value}"
        );
    }
}

/// A file whose relation halves disagree is refused by `Document::validate` —
/// the model's own walk, not a check the codec invented. This is §4.3.3's rule
/// in its sharpest form: the two halves are written independently *because* they
/// are then checked against each other.
#[test]
fn a_document_whose_relation_halves_disagree_is_refused() {
    let snapshot = wall_with_opening();
    let payload = doc::encode(&snapshot.document, SchemaVersion::CURRENT).expect("a document");

    // The backward half ends just before the v3 curve-owner count
    // (`TOOL-142`, four bytes), the v4 contour settings (`TOOL-263`,
    // twelve), the v5 section count (`TOOL-203`, four — a `0` count,
    // this document storing no cut) and the v6 param count (`TOOL-449`,
    // four — a `0` count, this document holding none), and its last four
    // bytes are its one counterpart's generation. Moving that on leaves
    // the forward half naming an edge the backward half no longer agrees
    // about.
    let mut damaged = payload;
    let at = damaged.len() - 4 - 4 - 12 - 4 - 4;
    damaged[at..at + 4].copy_from_slice(&9u32.to_le_bytes());
    let asymmetric = doc::decode(&damaged, SchemaVersion::CURRENT).expect("structurally sound");
    assert!(
        !asymmetric.validate().is_empty(),
        "the halves must disagree, or this proves nothing"
    );

    // And through the whole file, where the refusal is the one a user sees.
    let mut writer = Writer::new(&head());
    writer.push(DOC, &damaged).expect("a fresh id");
    writer
        .push(TOPO, &topo::encode(&snapshot.topology).expect("a topology"))
        .expect("a fresh id");
    let bytes = writer.finish();

    assert!(matches!(refusal(&bytes), LoadError::InvalidDocument(_)));
}

/// An element naming a level that is not in the file is refused, and by the
/// model's rule: `Document::assign_level` is the checked path a decoder is made
/// to go through, so the answer here and the answer to a user doing it by hand
/// are the same answer.
#[test]
fn an_element_on_a_level_that_is_not_there_is_refused() {
    let mut document = Document::new();
    let level = document.add_level(Level::new("Ground Floor", 0.0).expect("finite"));
    let wall = document.add_element(ElementClass::Wall);
    assert!(document.assign_level(wall, Some(level)));
    let payload = doc::encode(&document, SchemaVersion::CURRENT).expect("a document");

    // Move the level's slot on: the element's stored handle then names a
    // generation the arena does not have.
    let level_generation = 3 * 8 + 1 + 1 + 4;
    let mut damaged = payload;
    damaged[level_generation..level_generation + 4].copy_from_slice(&9u32.to_le_bytes());

    assert!(matches!(
        doc::decode(&damaged, SchemaVersion::CURRENT),
        Err(LoadError::InvalidDocument(
            crate::model::ModelIssue::DanglingLevel(_)
        ))
    ));
}

/// A topology that does not validate does not enter the app through a file
/// (§4.3.3). The damage is a face deleted out from under a shell, which is
/// exactly the state `Defect::Dangling` exists to report — and it is built with
/// the topology's own test-only remover rather than by patching bytes, so the
/// file being refused is a file this codec would happily have written.
#[test]
fn a_solid_that_fails_validation_is_refused() {
    use crate::kernel::topo::validate::EntityRef;

    let mut snapshot = through_hole();
    let face = snapshot
        .topology
        .faces()
        .ids()
        .next()
        .expect("the fixture has faces");
    snapshot.topology.remove_for_test(EntityRef::Face(face));

    let bytes = encode(&saved(snapshot)).expect("the arenas are still coherent");
    assert!(matches!(refusal(&bytes), LoadError::InvalidTopology { .. }));
}

// -- a derived element's recipe (`7.2`) ---------------------------------------

/// Where [`parametric`]'s first element record puts its provenance tag: the
/// prefix, the empty level arena, the element arena's slot count, then slot
/// zero's generation and presence flag, then the class tag and the three
/// presence flags — name, level, solid — that precede it.
const PROVENANCE_TAG: usize = DOC_PREFIX + EMPTY_ARENA + 4 + (4 + 1) + (1 + 1 + 1 + 1);

/// The recipe's presence flag, written **only** because that tag says derived.
const RECIPE_FLAG: usize = PROVENANCE_TAG + 1;

/// And the recipe itself: which operation, from which feature, over which
/// profile source, swept how far.
const RECIPE_OPERATION: usize = RECIPE_FLAG + 1;
const RECIPE_FEATURE_AT: usize = RECIPE_OPERATION + 1;
const PROFILE_TAG: usize = RECIPE_FEATURE_AT + 4;
const PROFILE_CURVE: usize = PROFILE_TAG + 1;
const RECIPE_SWEEP: usize = PROFILE_CURVE + 8;

/// Everything after the presence flag: operation tag, feature id, profile tag,
/// the curve handle whole (§4.3.5), and the sweep vector.
const RECIPE_BYTES: usize = 1 + 4 + 1 + 8 + 3 * 8;

/// The recipe a derived element carries survives a save — **and it is the whole
/// recipe**, because each of its three fields is a different kind of loss.
///
/// A dropped feature id renames every face the next rebuild mints
/// (PERSISTENCE.md §2); a dropped profile source leaves an element that says it
/// is regeneration's and carries nothing to regenerate from
/// (`RegenError::NoRecipe`, the state this row exists to make unreachable); a
/// sweep rounded through anything but its own IEEE-754 bytes moves the wall.
#[test]
fn a_derived_elements_recipe_survives_a_round_trip() {
    let snapshot = parametric();
    let outer = only_curve(&snapshot.document);
    let before: Vec<_> = snapshot
        .document
        .elements()
        .map(|(id, element)| (id, element.provenance(), element.recipe().cloned()))
        .collect();
    assert_eq!(
        before.len(),
        3,
        "the fixture must carry all three states or this proves nothing"
    );
    assert!(before
        .iter()
        .any(|(_, provenance, recipe)| *provenance == Provenance::Derived && recipe.is_some()));
    assert!(before
        .iter()
        .any(|(_, provenance, recipe)| *provenance == Provenance::Derived && recipe.is_none()));
    assert!(before
        .iter()
        .any(|(_, provenance, _)| *provenance == Provenance::Authored));

    let bytes = encode(&saved(snapshot)).expect("a parametric document");
    let document = decode(&bytes).expect("its own bytes").snapshot.document;

    for (id, provenance, recipe) in before {
        let element = document.element(id).expect("the handle survives a load");
        assert_eq!(element.provenance(), provenance, "{id:?}");
        assert_eq!(element.recipe(), recipe.as_ref(), "{id:?}");
    }

    // And the fields by name, so a symmetric pair of codec bugs cannot pass:
    // the curve handle comes back as the *same* handle, not a renumbered one.
    let recipe = the_only_recipe(&document);
    assert_eq!(recipe.feature().get(), RECIPE_FEATURE);
    assert_eq!(recipe.profile(), ProfileSource::Curve { outer });
    assert_eq!(recipe.sweep(), the_recipe(outer).sweep());
    assert_ne!(
        recipe.sweep(),
        DVec3::Z * recipe.sweep().z,
        "the fixture's sweep must be oblique, or a stored height would pass"
    );
}

/// A recipe may legitimately name a curve the document no longer holds —
/// `Document::remove_curve` cascades nothing — so the decoder **adopts the
/// handle without resolving it**. Refusing here would refuse a file the app can
/// write, and would replace a diagnosis the user can act on
/// (`RegenError::MissingCurve`, with the id in it) with a drawing that will not
/// open.
#[test]
fn a_recipe_outliving_its_curve_loads_and_is_diagnosed_rather_than_refused() {
    let mut snapshot = parametric();
    let outer = only_curve(&snapshot.document);
    assert!(snapshot.document.remove_curve(outer), "the curve was live");

    let bytes = encode(&saved(snapshot)).expect("a recipe may outlive its curve");
    let document = decode(&bytes).expect("its own bytes").snapshot.document;

    let recipe = the_only_recipe(&document);
    assert_eq!(recipe.profile(), ProfileSource::Curve { outer });
    assert!(
        document.curve(outer).is_none(),
        "the curve stayed removed across the save"
    );
    assert!(
        matches!(
            crate::model::regen::profile_of(&document, recipe.profile()),
            Err(crate::model::RegenError::MissingCurve(missing)) if missing == outer
        ),
        "the loaded document must reach regeneration's own diagnosis"
    );
}

/// **An authored element pays nothing for this field**, which is the whole of
/// the version answer (§4.3.2): the recipe is written inside the provenance
/// tag's derived arm, so every file written before this row encodes to the same
/// bytes it did — `this_build_still_writes_the_frozen_fixture` is the evidence,
/// and this is the accounting behind it.
#[test]
fn the_recipe_costs_an_authored_element_no_bytes() {
    let one = |element: Element| {
        let mut elements = Arena::new();
        elements.insert(element);
        let blank = Document::new();
        doc::encode(
            &Document::from_parts(
                elements,
                blank.level_arena().clone(),
                blank.curve_arena().clone(),
                std::collections::BTreeMap::new(),
                Vec::new(),
                std::collections::BTreeMap::new(),
                blank.contour_index(),
                std::collections::BTreeMap::new(),
                *blank.tolerance(),
                blank.display_unit(),
                None,
            ),
            SchemaVersion::CURRENT,
        )
        .expect("one element")
    };

    let authored = one(Element::new(ElementClass::Wall));
    let derived = one(Element::derived(ElementClass::Wall));
    // A handle to a curve this document does not hold: the encoder stores what
    // it is given (§4.3.5) and the length is what is being measured.
    let dangling = DrawnCurveId::from_entity(crate::kernel::topo::id::EntityId::new(0, 0));
    let parametric = one(Element::derived_from(
        ElementClass::Wall,
        the_recipe(dangling),
    ));

    assert_eq!(
        derived.len(),
        authored.len() + 1,
        "a derived element pays one presence flag"
    );
    assert_eq!(
        parametric.len(),
        derived.len() + RECIPE_BYTES,
        "and a recipe pays exactly its fields"
    );
}

/// A tag from a newer Aurora is refused rather than read as the one variant this
/// build knows — the rule the whole format is built on, at the two places `7.2`
/// adds. A revolution taken for an extrusion, or a literal footprint taken for a
/// traced curve, is a wrong solid nobody is told about.
#[test]
fn a_recipe_tag_this_build_does_not_know_is_refused() {
    let clean =
        doc::encode(&parametric().document, SchemaVersion::CURRENT).expect("a parametric document");

    assert_eq!(
        clean[PROVENANCE_TAG], 1,
        "the derived tag is where it is said"
    );
    assert_eq!(clean[RECIPE_FLAG], 1, "the recipe is present");
    assert_eq!(clean[RECIPE_OPERATION], 0, "the extrusion tag");
    assert_eq!(
        clean[RECIPE_FEATURE_AT..RECIPE_FEATURE_AT + 4],
        RECIPE_FEATURE.to_le_bytes(),
        "or these offsets hit the wrong byte"
    );
    assert_eq!(clean[PROFILE_TAG], 0, "the drawn-curve profile tag");
    assert_eq!(
        clean[RECIPE_SWEEP..RECIPE_SWEEP + 8],
        the_recipe(only_curve(&parametric().document))
            .sweep()
            .x
            .to_le_bytes(),
        "the sweep vector follows the handle"
    );

    for (offset, tag, part) in [
        (RECIPE_OPERATION, 1, Part::Recipe),
        (PROFILE_TAG, 1, Part::ProfileSource),
        // The presence flag is a tag as well: `2` is neither present nor
        // absent, and accepting it would let two files encode one document.
        (RECIPE_FLAG, 2, Part::Optional),
    ] {
        let mut damaged = clean.clone();
        damaged[offset] = tag;
        assert_eq!(
            doc::decode(&damaged, SchemaVersion::CURRENT),
            Err(LoadError::UnknownVariant { part, tag }),
            "byte {offset} set to {tag}"
        );
    }
}

/// The document's only drawn curve, by handle.
fn only_curve(document: &Document) -> DrawnCurveId {
    let mut curves = document.curves();
    let (id, _) = curves.next().expect("the fixture holds a curve");
    assert!(curves.next().is_none(), "the fixture holds exactly one");
    id
}

/// The document's only recipe.
fn the_only_recipe(document: &Document) -> Recipe {
    let mut recipes = document
        .elements()
        .filter_map(|(_, element)| element.recipe().cloned());
    let recipe = recipes.next().expect("the fixture holds a recipe");
    assert!(recipes.next().is_none(), "the fixture holds exactly one");
    recipe
}

// -- the frozen fixture (P6) --------------------------------------------------

/// The bytes of the first schema version, committed on the day it shipped.
///
/// P6: **every version bump commits a frozen fixture, from v0 either way.** A
/// fixture that stops decoding is a released user's file that stopped opening,
/// and that is a thing you find out from a test or from a user. The pre-release
/// migration window (current and current−1) is narrow precisely because these
/// exist to widen it later.
///
/// # Re-minted once, on 2026-08-08, and why that was allowed (`F1b`)
///
/// `F1b` put the curve arena in the `DOC ` chunk, which moves every byte after
/// the element arena. The schema number did **not** move with it: §4.3.2 batches
/// schema churn until the first release users store work in, and there has been
/// none — `F2` put save behind a File menu hours earlier the same day, so the
/// only `.aurora` files that exist are this one and the ones these tests build.
/// It was regenerated from the new encoder rather than pinned beside a v2.
///
/// **That licence expires with the first shipped build**, not with `F2`. From
/// then on this file is evidence rather than a convenience: a format change
/// bumps [`SchemaVersion::CURRENT`], leaves this fixture untouched, and adds a
/// v2 beside it.
const FIXTURE_V1: &[u8] = include_bytes!("fixtures/v1.aurora");

/// The oldest file this build can read still reads, and reads as the document it
/// was written from.
///
/// The assertions are about *content*, not about bytes: a later schema version
/// will legitimately encode this document differently, and the promise P6 makes
/// is that the old file still opens — not that the new writer reproduces it.
#[test]
fn the_frozen_v1_fixture_still_decodes() {
    let file = decode(FIXTURE_V1).expect("v1 must keep opening forever");

    assert_eq!(file.head.schema, SchemaVersion::new(1));
    assert_eq!(file.snapshot, wall_with_opening());
    assert_eq!(file.view.as_ref().map(|camera| camera.distance), Some(42.0));
    assert!(!file.head.document.is_nil());
}

/// The fixture is not a snapshot of whatever the encoder happened to do: it is
/// the document [`wall_with_opening`] describes, and the build that froze it
/// wrote exactly those bytes. **Retired by the v2 bump (`F9c`)** — this build
/// writes v2, and [`the_frozen_v1_fixture_still_decodes`] is the standing
/// promise about v1. The v2 pair lives beside the fixture below.
///
/// The bytes of the **second** schema version, committed with `F9c`: the
/// georef record carries the vertical datum (here: absent — the fixture
/// document declares none, so the whole of the format change in this file is
/// one flag byte after `scale`), and the class tag's bound is 9.
///
/// The bump itself is documented at [`SchemaVersion::CURRENT`]: the
/// reserved-field trick `7.2` and `TOOL-106` used is not available where the
/// next bytes — a level arena's header — are a valid optional-flag pair.
const FIXTURE_V2: &[u8] = include_bytes!("fixtures/v2.aurora");

/// v2 decodes, and decodes as the same document v1 did: a datum the file does
/// not record is *absent*, never invented — that is the whole of what the v1
/// walk reads into the model.
#[test]
fn the_frozen_v2_fixture_still_decodes() {
    let file = decode(FIXTURE_V2).expect("v2 must keep opening forever");

    assert_eq!(file.head.schema, SchemaVersion::new(2));
    assert_eq!(file.snapshot, wall_with_opening());
    assert_eq!(
        file.snapshot
            .document
            .georef()
            .and_then(|georef| georef.vertical_datum()),
        None,
        "a file that records no datum has none"
    );
    assert_eq!(file.view.as_ref().map(|camera| camera.distance), Some(42.0));
    assert!(!file.head.document.is_nil());
}

/// The bytes of the **third** schema version, committed with `TOOL-142`: the
/// `DOC ` chunk carries the curve → Site parentage map after the relation
/// halves — here a `0` count, the fixture document holding no contours, so
/// the whole of the format change in this file is four zero bytes.
///
/// The bump is documented at [`SchemaVersion::CURRENT`]: two optional
/// count-prefixed tail blocks cannot share one version number, and the
/// owner block joins the stored-frames tail. The v1 and v2 fixtures stand
/// beside it and decode forever.
const FIXTURE_V3: &[u8] = include_bytes!("fixtures/v3.aurora");

/// v3 decodes, and decodes as the same document v1 and v2 did: no contours
/// are parented, which the `0` count reads as *absent* — never invented.
/// The writer half of the pair, `this_build_writes_the_v3_fixture`, is
/// **retired by the v4 bump (`TOOL-263`)** exactly as v1's was by v2: this
/// build writes v4, and this test is the standing promise about v3. The v4
/// pair lives beside the fixture below.
#[test]
fn the_frozen_v3_fixture_still_decodes() {
    let file = decode(FIXTURE_V3).expect("v3 must keep opening forever");

    assert_eq!(file.head.schema, SchemaVersion::new(3));
    assert_eq!(file.snapshot, wall_with_opening());
    assert_eq!(
        file.snapshot.document.contour_index(),
        (5, 1.0),
        "a file that records no contour settings has the default"
    );
    assert_eq!(file.view.as_ref().map(|camera| camera.distance), Some(42.0));
    assert!(!file.head.document.is_nil());
}

/// The bytes of the **fourth** schema version, committed with `TOOL-263`:
/// the `DOC ` chunk carries the contour view settings after the curve-owner
/// block — here the `(5, 1.0)` default, the fixture document never having
/// run a `Contour`, so the whole of the format change in this file is four
/// bytes of `5` and eight of `1.0`.
///
/// The bump is documented at [`SchemaVersion::CURRENT`]: the stored-frames
/// tail is optional and may be absent entirely, so the settings' twelve
/// bytes and the frame count cannot share one version number. The v1, v2
/// and v3 fixtures stand beside it and decode forever.
const FIXTURE_V4: &[u8] = include_bytes!("fixtures/v4.aurora");

/// v4 decodes, and decodes as the same document v1, v2 and v3 did — the
/// settings riding the file are the default, which is what every earlier
/// fixture's migration arm answers too. The writer half of the pair,
/// `this_build_writes_the_v4_fixture`, is **retired by the v5 bump
/// (`TOOL-203`)** exactly as v3's was by v4: this build writes v5, and this
/// test is the standing promise about v4. The v5 pair lives beside the
/// fixture below.
#[test]
fn the_frozen_v4_fixture_still_decodes() {
    let file = decode(FIXTURE_V4).expect("v4 must keep opening forever");

    assert_eq!(file.head.schema, SchemaVersion::new(4));
    assert_eq!(file.snapshot, wall_with_opening());
    assert_eq!(
        file.snapshot.document.sections().count(),
        0,
        "a file that records no sections has none"
    );
    assert_eq!(file.view.as_ref().map(|camera| camera.distance), Some(42.0));
    assert!(!file.head.document.is_nil());
}

/// The bytes of the **fifth** schema version, committed with `TOOL-203`: the
/// `DOC ` chunk carries the sections block after the contour settings — here
/// a `0` count, the fixture document storing no cut, so the whole of the
/// format change in this file is four zero bytes.
///
/// The bump is documented at [`SchemaVersion::CURRENT`]: the stored-frames
/// tail is optional and may be absent entirely, so the section count and the
/// frame count cannot share one version number — the same sentence v3 and v4
/// carry. The v1, v2, v3 and v4 fixtures stand beside it and decode forever.
const FIXTURE_V5: &[u8] = include_bytes!("fixtures/v5.aurora");

/// v5 decodes, and decodes as the same document v1 through v4 did: no cut is
/// stored, which the `0` count reads as *absent* — never invented.
#[test]
fn the_frozen_v5_fixture_still_decodes() {
    let file = decode(FIXTURE_V5).expect("v5 must keep opening forever");

    assert_eq!(file.head.schema, SchemaVersion::new(5));
    assert_eq!(file.snapshot, wall_with_opening());
    assert_eq!(file.view.as_ref().map(|camera| camera.distance), Some(42.0));
    assert!(!file.head.document.is_nil());
}

/// This build writes exactly the v5 bytes for the fixture document **at v5**
/// — the pair of [`the_frozen_v5_fixture_still_decodes`], and the assertion
/// that the v5 walk is untouched by every bump since: a frozen fixture is
/// pinned against the version it was minted at, not against
/// [`SchemaVersion::CURRENT`], so the head declares the schema the file was
/// frozen with.
///
/// **Minting the fixture** (done once, at the bump):
/// `cargo test -p aurora-kernel --lib persist::tests::mint_the_v5_fixture --
/// --ignored` writes `fixtures/v5.aurora` from the same document, and this
/// test then pins it. The bytes are deterministic — the document's handles
/// and names are fixed — so a mismatch here means the v5 encoder walk changed.
#[test]
fn this_build_writes_the_v5_fixture() {
    let mut source = saved(wall_with_opening());
    source.head.schema = SchemaVersion::new(5);
    source.view = Some(OrbitCamera {
        distance: 42.0,
        ..OrbitCamera::default()
    });

    assert_eq!(
        encode(&source).expect("the fixture document"),
        FIXTURE_V5,
        "the v5 walk changed: a frozen fixture is pinned against its own \
         schema, so mint a new fixture only at a schema bump"
    );
}

/// The generator [`this_build_writes_the_v5_fixture`] names: write the v5
/// fixture from the document the assertion builds. `#[ignore]`d so the suite
/// never rewrites a frozen file; run it explicitly, once, at the bump.
#[test]
#[ignore = "rewrites the frozen v5 fixture; run only at a schema bump"]
fn mint_the_v5_fixture() {
    let mut source = saved(wall_with_opening());
    source.view = Some(OrbitCamera {
        distance: 42.0,
        ..OrbitCamera::default()
    });
    let bytes = encode(&source).expect("the fixture document");
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/persist/fixtures/v5.aurora"
    );
    std::fs::write(path, bytes).expect("the fixture is writable");
}

/// The bytes of the **sixth** schema version, committed with `TOOL-449`: the
/// `DOC ` chunk carries the document's named parameters — here a `0` count,
/// the fixture document holding none, so the whole of the format change in
/// this file is four zero bytes.
///
/// The bump is documented at [`SchemaVersion::CURRENT`]: the stored-frames
/// tail is optional and may be absent entirely, so the param count and the
/// frame count cannot share one version number — the same sentence v3, v4
/// and v5 carry. The v1 through v5 fixtures stand beside it and decode
/// forever.
const FIXTURE_V6: &[u8] = include_bytes!("fixtures/v6.aurora");

/// v6 decodes, and decodes as the same document v1 through v5 did: no param
/// is held, which the `0` count reads as *absent* — never invented.
#[test]
fn the_frozen_v6_fixture_still_decodes() {
    let file = decode(FIXTURE_V6).expect("v6 must keep opening forever");

    assert_eq!(file.head.schema, SchemaVersion::new(6));
    assert_eq!(file.snapshot, wall_with_opening());
    assert_eq!(file.view.as_ref().map(|camera| camera.distance), Some(42.0));
    assert!(!file.head.document.is_nil());
}

/// This build writes exactly the v6 bytes for the fixture document — the
/// pair of [`the_frozen_v6_fixture_still_decodes`], and the assertion that
/// the encoder change rode the bump rather than slipping past it.
///
/// **Minting the fixture** (done once, at the bump):
/// `cargo test -p aurora-kernel --lib persist::tests::mint_the_v6_fixture --
/// --ignored` writes `fixtures/v6.aurora` from the same document, and this
/// test then pins it. The bytes are deterministic — the document's handles
/// and names are fixed — so a mismatch here means the encoder changed without
/// a schema bump.
#[test]
fn this_build_writes_the_v6_fixture() {
    let mut source = saved(wall_with_opening());
    source.view = Some(OrbitCamera {
        distance: 42.0,
        ..OrbitCamera::default()
    });

    assert_eq!(
        encode(&source).expect("the fixture document"),
        FIXTURE_V6,
        "the encoder changed without a schema bump and a new fixture"
    );
}

/// The generator [`this_build_writes_the_v6_fixture`] names: write the v6
/// fixture from the document the assertion builds. `#[ignore]`d so the suite
/// never rewrites a frozen file; run it explicitly, once, at the bump.
#[test]
#[ignore = "rewrites the frozen v6 fixture; run only at a schema bump"]
fn mint_the_v6_fixture() {
    let mut source = saved(wall_with_opening());
    source.view = Some(OrbitCamera {
        distance: 42.0,
        ..OrbitCamera::default()
    });
    let bytes = encode(&source).expect("the fixture document");
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/persist/fixtures/v6.aurora"
    );
    std::fs::write(path, bytes).expect("the fixture is writable");
}

// -- sections (`TOOL-203`) ------------------------------------------------------

/// A **stored section** survives the round trip — the whole of what the row
/// exists for: a cut made before the save comes back from its own bytes
/// rather than vanishing from the drawing list it was stored into.
#[test]
fn a_section_survives_the_round_trip() {
    let mut document = wall_with_opening().document;
    let tolerance = *document.tolerance();
    let frame = CPlane::from_parts(
        DVec3::new(1.5, -2.0, 3.25),
        DVec3::X,
        DVec3::Y,
        DVec3::Z,
        &tolerance,
    )
    .expect("orthonormal within tolerance");
    document.add_section("Section A", frame);
    document.add_section("Section A", CPlane::world());

    let back = doc::decode(
        &doc::encode(&document, SchemaVersion::CURRENT).expect("a document"),
        SchemaVersion::CURRENT,
    )
    .expect("its own bytes");

    let sections: Vec<(&str, CPlane)> = back.sections().collect();
    assert_eq!(sections.len(), 2, "both cuts under one name survive");
    assert_eq!(sections[0].0, "Section A");
    assert_eq!(sections[0].1, frame);
    assert_eq!(sections[1].1, CPlane::world(), "insertion order is content");
    assert_eq!(back, document);
}

/// **A file below v5 had nowhere to put a section** — the migration arm
/// `head.rs`'s CURRENT note states: the v4 fixture decodes to the empty
/// list, which is the honest reading of a file written before a section
/// could be saved at all, and the encoder writing that document *at* v4
/// drops the list the same way — the honest lossiness of "save as the old
/// format", matching the datum note on `doc::encode`.
#[test]
fn a_section_saved_as_v4_is_dropped_as_the_format_demands() {
    let mut document = wall_with_opening().document;
    document.add_section("Section A", CPlane::world());

    let back = doc::decode(
        &doc::encode(&document, SchemaVersion::new(4)).expect("a v4 spelling"),
        SchemaVersion::new(4),
    )
    .expect("its own bytes");

    assert_eq!(back.sections().count(), 0, "v4 has nowhere to put a cut");
    assert_eq!(back, wall_with_opening().document);
}

/// The stamp contract `TOOL-196`'s note on this row's brief asks to pin: a
/// saved document whose parented contour was **fresh** decodes with
/// `curve_is_stale == false` and `validate()` empty — so the day somebody
/// moves the stamp write out of [`Document::set_curve_site`], the decode
/// path fails a test rather than silently saving documents whose contours
/// all read stale.
#[test]
fn a_fresh_contour_decodes_fresh() {
    let mut document = wall_with_opening().document;
    let site = document.add_element(ElementClass::Site);
    let tolerance = *document.tolerance();
    let contour = document.add_curve(
        DrawnCurve::polyline(
            vec![DVec3::new(0.0, 0.0, 1.0), DVec3::new(1.0, 0.0, 1.0)],
            &tolerance,
        )
        .expect("a contour"),
    );
    assert!(document.set_curve_site(contour, Some(site)));
    assert!(
        !document.curve_is_stale(contour),
        "minted at the current generation"
    );

    let back = doc::decode(
        &doc::encode(&document, SchemaVersion::CURRENT).expect("a document"),
        SchemaVersion::CURRENT,
    )
    .expect("its own bytes");

    assert!(
        !back.curve_is_stale(contour),
        "a decoded document's parented contour reads fresh — the state it \
         was saved in, re-stamped at 0 by the decode loop's own door"
    );
    assert!(
        back.validate().is_empty(),
        "and nothing reports it: {:?}",
        back.validate()
    );
    assert_eq!(back, document);
}

// -- the contour view settings (`TOOL-263`) -------------------------------------

/// A **non-default** contour setting survives the round trip — the whole of
/// what the row exists for: a document whose contours were minted at a 2 m
/// interval with every fourth level an index comes back from its own bytes
/// reading them at that weight, not at the `(5, 1.0)` default the v3 seam
/// reset them to.
#[test]
fn the_contour_settings_survive_the_round_trip() {
    let mut document = wall_with_opening().document;
    document.set_contour_index(4, 2.0);
    let back = doc::decode(
        &doc::encode(&document, SchemaVersion::CURRENT).expect("a document"),
        SchemaVersion::CURRENT,
    )
    .expect("its own bytes");

    assert_eq!(back.contour_index(), (4, 2.0));
    assert_eq!(back, document);
}

/// Every way the twelve bytes can be a thing this build would never write is
/// a refusal, not a repair (§4.3.3): the interval is finite and positive by
/// the setter's own words, and a file saying otherwise is damage. The
/// **kernel's own floor is not re-stated here** — an interval below `1e3 ·
/// linear()` is stored fine and refused by the next `Contour` run, exactly
/// as a stored tolerance is stored as given — so the legal small values sit
/// beside the illegal ones to say so.
#[test]
fn a_contour_interval_this_build_would_not_write_is_refused() {
    let mut document = wall_with_opening().document;
    document.set_contour_index(4, 2.0);
    let clean = doc::encode(&document, SchemaVersion::CURRENT).expect("a document");
    // The settings are the v4 block: twelve bytes ahead of the v5 section
    // count (`TOOL-203`, four — a `0` count, this document storing no cut)
    // and the v6 param count (`TOOL-449`, four — a `0` count, this document
    // holding none) at the chunk's end (no stored frames follow either),
    // the interval the last eight of the twelve.
    let interval_at = clean.len() - 4 - 4 - 8;
    let interval_to = interval_at + 8;

    for value in [f64::NAN, f64::INFINITY, 0.0, -1.0] {
        let mut damaged = clean.clone();
        damaged[interval_at..interval_to].copy_from_slice(&value.to_le_bytes());
        assert_eq!(
            doc::decode(&damaged, SchemaVersion::CURRENT),
            Err(LoadError::Refused {
                part: Part::ContourIndex
            }),
            "interval {value} was not refused"
        );
    }

    // And the small-but-legal: below the kernel's run-time floor, stored
    // exactly as `Tolerance` stores what it is given.
    let mut small = clean.clone();
    small[interval_at..interval_to].copy_from_slice(&1e-5f64.to_le_bytes());
    let back = doc::decode(&small, SchemaVersion::CURRENT).expect("a legal small interval");
    assert_eq!(back.contour_index(), (4, 1e-5));
}

/// The migration arm: a document encoded **at v3** — the writer's own "save
/// as the old format" case, where the block is dropped because the format
/// has nowhere to put it — decodes as the `(5, 1.0)` default, and its tail
/// is byte-identical to the v2 walk's: no settings bytes are invented, and
/// none are read that are not there.
#[test]
fn a_v3_file_decodes_the_contour_settings_as_the_default() {
    let mut document = wall_with_opening().document;
    document.set_contour_index(4, 2.0);
    let v3 = doc::encode(&document, SchemaVersion::new(3)).expect("the old format");
    let back = doc::decode(&v3, SchemaVersion::new(3)).expect("a v3 file");

    assert_eq!(
        back.contour_index(),
        (5, 1.0),
        "the v3 format has nowhere to put it, so the default is the honest reading"
    );
    // The rest of the document survived the "save as v3" write untouched —
    // which is also what pins the settings as the only loss.
    assert_eq!(
        back,
        doc::decode(
            &doc::encode(&wall_with_opening().document, SchemaVersion::new(3))
                .expect("the default document at v3"),
            SchemaVersion::new(3),
        )
        .expect("a v3 file")
    );
}
