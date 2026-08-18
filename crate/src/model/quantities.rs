//! Measured quantities: the engine behind the Schedule panel (task `TOOL-156`).
//!
//! The IFC-aligned semantic model ([`super`]) has carried classes, levels and
//! typed properties since `0.6` — and until this row **no surface read a
//! measurement back**. "How many m² of facade, m³ of concrete, per storey" is
//! asked on every project, and the two answers the field's tools give are a
//! schedule you fight (Revit) or none (Rhino, AutoCAD). Aurora's number comes
//! from the solid: [`Topology::solid_volume`] is a divergence-theorem integral
//! over exact f64 geometry, not a sum over mesh triangles, so the volume this
//! module reports is the shape's volume rather than a discretisation of it.
//! That is what the semantic model was built at real cost to make possible
//! (D6), and this engine is the first surface that makes it earn rather than
//! cost.
//!
//! # Measured on read
//!
//! Nothing computed here is **stored** — not in a [`super::PropertySet`], not
//! in the document, not in a cache keyed by anything but the call. A stored
//! quantity is a second answer to a question the geometry already answers, and
//! the two drift at the first edit: the wall is stretched and the stored "12.4
//! m²" is still on it. Measured-on-read means the schedule and the model can
//! never disagree, and it is what makes undo, redo and a loaded file free —
//! every one of them changes the geometry and none of them owes this module a
//! notification. The chrome refreshes on `document_revision` for the same
//! reason.
//!
//! # Per-class rules are a growing table, not a list of exceptions
//!
//! The measurements an element gets are decided by its [`ElementClass`], in one
//! place: [`element_quantities`]. Every class gets its solid's volume and its
//! footprint (the projection of its downward-facing faces, which for anything
//! swept from a plan footprint is that footprint); a [`ElementClass::Wall`]
//! additionally reports **net area** — gross face area minus the area its
//! hosted openings subtract, walked through the `6.2` voiding relation by
//! [`Document::openings_of`]. The gross area of a swept wall is its whole
//! boundary's, top and bottom included, so the wall rule **divides by two**:
//! a vertical sweep has equal top and bottom areas, and half its boundary is
//! exactly the facade. The rule is stated on
//! [`WallQuantities::net_area`] and pinned on the kernel's own fixture; a
//! class whose boundary does not factor that way gets its own arm when it
//! arrives, which is what "a growing table" means — a new class adds an arm,
//! never a rewrite of the engine (**D12**, and the shape Phase 7's parametric
//! quantities take: a recipe re-derives its element's solid, and this engine
//! re-reads the measurements off the result with nothing keyed on `SolidId`).
//!
//! A `Heightfield`-carried face (an imported terrain) is **not polygonal** and
//! its plan projection is not its boundary's: the chord corners carry none of
//! the interior relief. Its footprint is its grid's own `(cols−1)·dx ×
//! (rows−1)·dy` — the bilinear patch's exact extent — and it takes no part in
//! the wall rule, which no heightfield face can satisfy (`build_terrain_solid`
//! builds `Site` elements, and a site cannot host openings).
//!
//! # The engine is pure, and it has to be
//!
//! This module lives in `aurora-kernel` and never in the boundary (invariant
//! 1): the tests below run on the host with no GPU, in the repo's style —
//! volumes against divergence-theorem truths on exact geometry, net area
//! against a hand-cut opening, grouping against [`Document::elements_on_level`].
//! The boundary's `documentQuantities()` is a thin serialisation of
//! [`document_quantities`] and holds no rule of its own.

use std::collections::BTreeMap;

use crate::kernel::topo::carrier::Surface;
use crate::kernel::topo::{FaceId, SolidId, Topology};

use super::document::{Document, ElementId, LevelId};
use super::element::ElementClass;
use super::property::PropertyValue;

/// What one element measures, already typed as property values.
///
/// Typed as [`PropertyValue`] rather than as bare `f64`s because the unit
/// vocabulary is that type's whole job: an `Area` can never be silently
/// reinterpreted as a `Length`, the display-unit conversion reads the value's
/// own dimension, and the IFC exporter's quantity arm hands these same values
/// to `IfcElementQuantity` without a second opinion about what a `NetArea` is
/// measured in. Every value is present or the whole measurement is absent: a
/// `None` field would be a quantity the engine half-computed, and a solid that
/// does not resolve yields no row at all rather than a row with holes.
#[derive(Clone, Debug, PartialEq)]
pub struct ElementQuantities {
    /// The element's class, which decided which measurements exist here.
    pub class: ElementClass,
    /// The level the element is assigned to, if any — the grouping key a
    /// schedule reads. Carried rather than re-asked so the group walk never
    /// re-resolves the element.
    pub level: Option<LevelId>,
    /// The solid's enclosed volume ([`Topology::solid_volume`], divergence-
    /// theorem exact for the polyhedral solids every tool builds today;
    /// refined per grid cell over a heightfield face — see there).
    pub volume: PropertyValue,
    /// The area the element occupies in plan: its downward-facing faces
    /// projected to the XY plane. For a solid swept from a plan footprint —
    /// every `Box` and `ExtrudeCrv` element — this is that footprint's area,
    /// so a slab reads its plan extent and a wall reads its plan shadow.
    pub footprint_area: PropertyValue,
    /// The wall rule's answer, present only for a [`ElementClass::Wall`]:
    /// gross face area less the area its hosted openings subtract. See
    /// [`WallQuantities::net_area`] for the halving rule.
    pub wall: Option<WallQuantities>,
    /// The standard-named view of this measurement, minted here in the rules
    /// table (TOOL-287): each entry names one of the fields above under the
    /// word buildingSMART's `Qto_<Class>BaseQuantities` names it, in that
    /// table's order. A report mints its names from this arm rather than
    /// holding a second mapping, so the schedule, the IFC export and any
    /// service report can never disagree about what a class's footprint is
    /// called. `Site` — the one class the quantity standard names no base set
    /// for — mints an empty arm, so "this class exports no quantities" is one
    /// fact here, not a second match every consumer writes.
    pub named: Vec<NamedQuantity>,
}

/// One quantity under its standard name: the word the class's
/// `Qto_<Class>BaseQuantities` table calls it, and the value the engine
/// measured, borrowed from the [`ElementQuantities`] it names so a report
/// never copies a number.
#[derive(Clone, Debug, PartialEq)]
pub struct NamedQuantity {
    /// The standard's name — `NetArea`, `CrossSectionArea`, `GrossSideArea`.
    pub name: &'static str,
    /// The measured value, under its own unit type.
    pub value: PropertyValue,
}

/// The measurements only a wall takes (the wall arm of the rules table).
///
/// The pair IS `Qto_WallBaseQuantities`' side-area pair — buildingSMART names
/// it `GrossSideArea`/`NetSideArea`, which is where those names are minted
/// ([`element_quantities`]); an IFC2x3 consumer, whose wall set calls the same
/// facts `GrossWallArea`/`NetWallArea`, is a rename of the reader, never of
/// this measurement.
#[derive(Clone, Debug, PartialEq)]
pub struct WallQuantities {
    /// Net wall area: the facade minus the wall's hosted openings.
    ///
    /// Gross is the solid's whole face area **divided by two**, and the
    /// halving is the rule this type exists to state. A wall is swept
    /// vertically from its plan footprint, so its boundary is the facade —
    /// front and back — plus a top and a bottom of equal area: exactly half
    /// the boundary is the wall the user sees. The division assumes a vertical
    /// sweep, which every minting tool produces today
    /// (`kernel::ops::extrude::extrude` sweeps a plan profile along a vector,
    /// and the `Box`/`ExtrudeCrv` tools sweep along `+Z`); a leaning wall
    /// (`extrude`'s own reserved extension) breaks the equal-top-and-bottom
    /// half of that, and the arm that serves it recomputes rather than reuses
    /// this constant. `openings_of` enumerates the subtractions; each opening
    /// contributes its **footprint** — the area it cuts out of the facade is
    /// its plan projection for a vertical cut, which is what the same sweep
    /// makes it.
    pub net_area: PropertyValue,
    /// The gross facade area before the openings, for the consumer that
    /// reports both (IFC4's `GrossSideArea` / `NetSideArea` pair).
    pub gross_area: PropertyValue,
}

/// One row of the schedule: the sums over a `(class, level)` group.
///
/// Groups are the schedule's whole shape — "per class, per storey" is the
/// question — and the engine emits them pre-aggregated so the boundary never
/// re-derives them: a sum taken twice over a float list is two answers. The
/// `level` is `None` for the group of elements assigned to no level, which is
/// a real group (an imported file routinely has none) and not an error.
#[derive(Clone, Debug, PartialEq)]
pub struct QuantityGroup {
    /// The class every element in the group shares.
    pub class: ElementClass,
    /// The level every element in the group shares, or `None` for the
    /// unassigned group.
    pub level: Option<LevelId>,
    /// How many elements the group holds — openings included when the class
    /// is `Opening`, which is the count a takeoff asks for ("12 windows"),
    /// not an absence to hide.
    pub count: usize,
    /// The sum of the group's volumes. Always present: every physical class
    /// measures a volume, and the two absences (`Opening`, `Space`) sum to
    /// their own zero, which is the honest answer for a group of holes.
    pub volume: f64,
    /// The sum of the group's footprint areas.
    pub footprint_area: f64,
    /// The sum of the group's wall net areas, `None` when the group's class
    /// is not `Wall` — the wall rule is the only per-class arm today, and a
    /// group of slabs has no net-area column rather than a zero one.
    pub wall_net_area: Option<f64>,
}

/// The whole schedule over a document: every element measured, every group
/// summed.
///
/// A flat list of groups rather than a nested map, because the boundary
/// serialises it to a plain JavaScript array and a map is one more shape to
/// pin on both sides. The order is deterministic — `(class, level)` in
/// `BTreeMap` order, levels by their arena id — so two reads of one document
/// answer identically and a test asserts against the order directly.
pub type DocumentQuantities = Vec<QuantityGroup>;

/// Measure every element in `document` against its geometry in `topology`,
/// grouped by class and level.
///
/// **The engine the Schedule panel reads.** One pass over
/// [`Document::elements`], one pass over the `(class, level)` map; no cache,
/// no stored state — measured-on-read is the contract (see the module
/// header). An element with no solid, or a solid `topology` does not resolve,
/// contributes **nothing** — not a zero row: a missing solid is a state the
/// model legitimately passes through (an element between mint and sweep, a
/// load mid-repair), and a row of zeros for it would read as a measurement of
/// a real shape rather than as the absence it is.
pub fn document_quantities(document: &Document, topology: &Topology) -> DocumentQuantities {
    let mut groups: BTreeMap<(ElementClass, Option<LevelId>), GroupAcc> = BTreeMap::new();
    for (id, element) in document.elements() {
        let Some(solid) = element.solid() else {
            continue;
        };
        let Some(quantities) = element_quantities(document, topology, id, solid) else {
            continue;
        };
        let acc = groups
            .entry((quantities.class, quantities.level))
            .or_default();
        acc.count += 1;
        if let Some(volume) = quantities.volume.magnitude() {
            acc.volume += volume;
        }
        if let Some(footprint) = quantities.footprint_area.magnitude() {
            acc.footprint_area += footprint;
        }
        if let Some(wall) = &quantities.wall {
            if let Some(net) = wall.net_area.magnitude() {
                *acc.wall_net_area.get_or_insert(0.0) += net;
            }
        }
    }
    groups
        .into_iter()
        .map(|((class, level), acc)| QuantityGroup {
            class,
            level,
            count: acc.count,
            volume: acc.volume,
            footprint_area: acc.footprint_area,
            wall_net_area: acc.wall_net_area,
        })
        .collect()
}

/// The accumulator [`document_quantities`] folds into. Private: a sum mid-
/// aggregation is not a quantity anyone should be able to read.
#[derive(Default)]
struct GroupAcc {
    count: usize,
    volume: f64,
    footprint_area: f64,
    wall_net_area: Option<f64>,
}

/// Measure one element: the per-class rules table, in one place.
///
/// `None` when the solid does not resolve in `topology` — see
/// [`document_quantities`] for why that is an absence and not a zero. Every
/// other element measures, including the two non-physical classes: an opening
/// has a volume (the void's extent, which a takeoff of formwork asks for) and
/// a footprint (the hole it cuts), and `is_physical` is a filter a *consumer*
/// applies, not a measurement this engine withholds.
pub fn element_quantities(
    document: &Document,
    topology: &Topology,
    id: ElementId,
    solid: SolidId,
) -> Option<ElementQuantities> {
    let element = document.element(id)?;
    let class = element.class();
    let volume = topology.solid_volume(solid)?;
    let footprint_area = footprint_area(topology, solid)?;
    let wall = match class {
        ElementClass::Wall => wall_quantities(document, topology, id, footprint_area),
        // The rules table's default arm: no per-class measurement beyond the
        // two every class takes. A class that gains one adds its arm here.
        _ => None,
    };
    // `solid_volume` is signed: positive for an outward-normalled solid,
    // which every builder and the validator together guarantee — so the
    // `abs` below never fires on a shape the app produced. It is still an
    // `abs` and not an assertion, because a hand-built or imported solid
    // that fails the convention has a real volume and a wrong sign, and
    // the schedule should report the shape rather than refuse it. The
    // validator is where the convention is enforced; this is a reader.
    let volume = PropertyValue::volume(volume.abs())?;
    let footprint_area = PropertyValue::area(footprint_area)?;
    let named = named_quantities(class, &volume, &footprint_area, wall.as_ref(), || {
        bounding_box(topology, solid)
    })
    .unwrap_or_default();
    Some(ElementQuantities {
        class,
        level: element.level(),
        volume,
        footprint_area,
        wall,
        named,
    })
}

/// The rules table's naming arm (TOOL-287): what each class's measured
/// quantities are CALLED, against buildingSMART's published IFC4
/// `Qto_<Class>BaseQuantities` tables, in the standard's order.
///
/// Every name here is an alias of a measurement the engine already takes —
/// this arm names, it never measures (the row's whole contract: a naming pass
/// changes no number). A class whose base set names a quantity the engine
/// does not measure omits it rather than guessing, and a class the standard
/// names no base set for (`Site`) mints an empty arm — "this class exports no
/// quantities" is then one fact here, and a consumer holds no second copy of
/// that match.
///
/// `bbox` is asked only of the arms that read it (door/window height, width
/// and perimeter), so the walk costs nothing to a class that does not; a box
/// that does not resolve empties that arm, the same absence the other arms'
/// measurements take.
fn named_quantities(
    class: ElementClass,
    volume: &PropertyValue,
    footprint_area: &PropertyValue,
    wall: Option<&WallQuantities>,
    bbox: impl FnOnce() -> Option<(glam::DVec3, glam::DVec3)>,
) -> Option<Vec<NamedQuantity>> {
    let named = |name: &'static str, value: &PropertyValue| NamedQuantity {
        name,
        value: value.clone(),
    };
    let arm = match class {
        // Qto_WallBaseQuantities: the wall arm IS the standard's pair (see
        // `WallQuantities`), plus the wall's volume and plan shadow.
        ElementClass::Wall => {
            let mut arm = vec![
                named("NetVolume", volume),
                named("NetFootprintArea", footprint_area),
            ];
            if let Some(wall) = wall {
                arm.push(named("GrossSideArea", &wall.gross_area));
                arm.push(named("NetSideArea", &wall.net_area));
            }
            arm
        }
        // Qto_SlabBaseQuantities names the slab's plan extent NetArea; every
        // kernel slab is swept from a plan profile, so that IS the footprint
        // — the standard's GrossArea is the profile before its holes, which
        // the solid no longer carries, so it is omitted rather than faked.
        ElementClass::Slab => vec![named("NetVolume", volume), named("NetArea", footprint_area)],
        // Qto_Column/BeamBaseQuantities name the profile the member is swept
        // from CrossSectionArea; a vertical sweep's plan footprint is exactly
        // that (the leaning-sweep caveat is `WallQuantities`' own).
        ElementClass::Column | ElementClass::Beam => vec![
            named("NetVolume", volume),
            named("CrossSectionArea", footprint_area),
        ],
        // Qto_OpeningElementBaseQuantities: the void's own extent and the
        // hole it cuts in plan.
        ElementClass::Opening => vec![named("Volume", volume), named("Area", footprint_area)],
        // Qto_Door/WindowBaseQuantities names the LEAF's lining dimensions
        // (the panel's own height and width, for a schedule ordering leaves),
        // not the opening it fills: a hosted filling element shares the
        // opening's solid, so these read the shared box, and the opening's
        // OverallHeight/OverallWidth stay the unset attributes TOOL-216
        // leaves for its follow-on. Area is the facade's — the leaf's largest
        // vertical face — read off the plan-extent pair.
        ElementClass::Door | ElementClass::Window => {
            let (min, max) = bbox()?;
            let size = max - min;
            vec![
                named(
                    "Area",
                    &PropertyValue::area((size.x * size.z).max(size.y * size.z))?,
                ),
                NamedQuantity {
                    name: "Height",
                    value: PropertyValue::length(size.z)?,
                },
                NamedQuantity {
                    name: "Width",
                    value: PropertyValue::length(size.x.max(size.y))?,
                },
                NamedQuantity {
                    name: "Perimeter",
                    value: PropertyValue::length(2.0 * (size.x + size.y))?,
                },
            ]
        }
        // Qto_Roof/BuildingElementProxyBaseQuantities: the volume-and-
        // footprint pair every physical class measures, named as the
        // standard names them.
        ElementClass::Roof => {
            vec![named("NetVolume", volume), named("NetArea", footprint_area)]
        }
        ElementClass::Generic => vec![
            named("NetVolume", volume),
            named("GrossFootprintArea", footprint_area),
        ],
        // Qto_SpaceBaseQuantities: the space's gross volume (openings and
        // recesses not taken into account, which is the solid's own volume),
        // its net floor area (the plan extent the footprint measures), the
        // gross perimeter of the plan bounding box (measured at floor level,
        // virtual boundaries included), and the space's height when constant
        // (the solid's vertical extent). The standard's wall/ceiling areas
        // name a measure off the space's *bounding elements*, which the
        // engine does not walk today, so they are omitted rather than faked.
        ElementClass::Space => {
            let (min, max) = bbox()?;
            let size = max - min;
            vec![
                named("GrossVolume", volume),
                named("NetFloorArea", footprint_area),
                NamedQuantity {
                    name: "GrossPerimeter",
                    value: PropertyValue::length(2.0 * (size.x + size.y))?,
                },
                NamedQuantity {
                    name: "Height",
                    value: PropertyValue::length(size.z)?,
                },
            ]
        }
        // The standard names no base set for a site (read from drawings
        // rather than a takeoff): no arm, so no consumer needs its own copy
        // of this match.
        ElementClass::Site => return None,
    };
    Some(arm)
}

/// A solid's model-space bounding box: the (min, max) corner pair over every
/// vertex of every shell. `None` when the solid does not resolve — the same
/// absence the caller's `?` then propagates.
fn bounding_box(topology: &Topology, solid: SolidId) -> Option<(glam::DVec3, glam::DVec3)> {
    let solid_ref = topology.solid(solid)?;
    let mut min = glam::DVec3::splat(f64::INFINITY);
    let mut max = glam::DVec3::splat(f64::NEG_INFINITY);
    for shell in solid_ref.shells() {
        for vertex in topology.shell_vertices(shell)? {
            let point = topology.vertex(vertex)?.point();
            min = min.min(point);
            max = max.max(point);
        }
    }
    Some((min, max))
}

/// The wall arm: gross facade area less the hosted openings' footprints.
///
/// Gross is `total_face_area / 2` — the halving rule is stated on
/// [`WallQuantities::net_area`]. Returns `None` (no wall measurement) only
/// when a number the rule needs does not resolve, which for a validated
/// document does not happen; the rule reports what it can rather than
/// refusing the whole row for one bad opening.
fn wall_quantities(
    document: &Document,
    topology: &Topology,
    wall: ElementId,
    wall_footprint: f64,
) -> Option<WallQuantities> {
    let gross = total_face_area(topology, document.element(wall)?.solid()?) / 2.0;
    // Each hosted opening subtracts the hole it cuts: the area of its
    // largest vertical face, which for a swept opening is the facade's own
    // cross-section — a door box's front and back faces are equal and largest,
    // and one of them is the hole the facade sees. The plan footprint would be
    // the wrong measure: an opening is drawn through the wall's thickness at
    // the wall's base elevation, so its downward face is coplanar with the
    // wall's base and reads nothing (and would measure thickness × width, not
    // width × height, if it did).
    let openings: f64 = document
        .openings_of(wall)
        .iter()
        .filter_map(|&opening| document.element(opening)?.solid())
        .map(|solid| largest_vertical_face(topology, solid))
        .sum();
    // A non-finite gross (a solid whose faces do not resolve) yields no wall
    // row rather than a NaN in a schedule; a validated document never reaches
    // it, and the wall is still reported without its arm when it does.
    if !wall_footprint.is_finite() {
        return None;
    }
    Some(WallQuantities {
        net_area: PropertyValue::area(gross - openings)?,
        gross_area: PropertyValue::area(gross)?,
    })
}

/// The sum of a solid's face areas: outer loops' polygon areas plus holes',
/// over every face of every shell.
///
/// Chord areas — [`Topology::loop_polygon`] samples vertices — which are exact
/// for the planar faces every tool builds today and for a heightfield face
/// are the flat boundary's area, not the relief's. No consumer of this number
/// reads a heightfield through it (the `Site` arm takes the grid extent), so
/// that chord reading reaches nothing.
fn total_face_area(topology: &Topology, solid: SolidId) -> f64 {
    let Some(solid_ref) = topology.solid(solid) else {
        return 0.0;
    };
    solid_ref
        .shells()
        .filter_map(|shell| topology.shell_faces(shell))
        .flatten()
        .map(|face| face_plan_area(topology, face).0)
        .sum()
}

/// One face's **surface** area and its **plan-projected** area, as a pair.
///
/// The pair is the point: a horizontal face has both equal, a vertical face
/// has a plan area of zero, and the two readings are what the footprint and
/// the wall rule each need. `plan` is the XY projection of the chord polygon
/// — exact for a planar face (every face but a heightfield's today) and, for
/// a heightfield, its grid's own extent (see [`heightfield_extent_area`]):
/// the boundary corners' chord area would read the flat top of a terrain,
/// which is not its footprint.
///
/// Returns `(surface, plan)`. Both are non-negative; holes subtract from both
/// (a face with a hole bounds less surface and projects less plan).
fn face_plan_area(topology: &Topology, face: FaceId) -> (f64, f64) {
    let Some(face_ref) = topology.face(face) else {
        return (0.0, 0.0);
    };
    // The heightfield arm: a grid's extent is exact, its chord boundary is
    // not. The surface area arm still walks the chord loops — a heightfield's
    // true surface area is the bilinear integral, which no consumer of the
    // wall rule needs (no wall is a terrain), and deriving it here would buy
    // a number nothing reads at real cost to every read.
    if let Surface::Heightfield(grid) = face_ref.surface() {
        let extent = heightfield_extent_area(grid);
        return (extent, extent);
    }
    let mut surface = 0.0;
    let mut plan = 0.0;
    for (sign, loop_id) in std::iter::once((1.0, face_ref.outer()))
        .chain(face_ref.inners().iter().map(|&inner| (-1.0, inner)))
    {
        let Some(polygon) = topology.loop_polygon(loop_id) else {
            continue;
        };
        surface += sign * polygon_area_3d(&polygon);
        plan += sign * polygon_area_plan(&polygon);
    }
    (surface, plan)
}

/// A heightfield grid's plan extent: `(cols−1)·dx × (rows−1)·dy` — the exact
/// area the bilinear patch covers in plan, which is what a terrain's
/// footprint is. The surface-area reading returns the same value: the true
/// relief area is the per-cell integral, and no consumer of this engine reads
/// a heightfield's surface area (see [`face_plan_area`]).
fn heightfield_extent_area(grid: &crate::kernel::topo::carrier::Heightfield) -> f64 {
    let (cols, rows) = grid.dimensions();
    let (dx, dy) = grid.spacing();
    // `dimensions` is the sample count; the patch spans one fewer cell.
    let spans = (cols.saturating_sub(1) as f64, rows.saturating_sub(1) as f64);
    spans.0 * dx * spans.1 * dy
}

/// The area a polygon encloses in 3D: the magnitude of the vector sum of
/// cross products, fan-triangulated from the first point.
///
/// Exact for a planar simple polygon even when concave (the L-plan mass is
/// the gate's own fixture): the fan triangles that fall outside the polygon
/// cancel, which is the same identity [`Topology::signed_volume`] relies on.
/// The vector form is what lets a non-horizontal face report its own area —
/// the XY projection below is the same sum read through its z component only.
fn polygon_area_3d(polygon: &[glam::DVec3]) -> f64 {
    if polygon.len() < 3 {
        return 0.0;
    }
    let origin = polygon[0];
    let sum = polygon[1..]
        .windows(2)
        .map(|w| (w[0] - origin).cross(w[1] - origin))
        .fold(glam::DVec3::ZERO, |acc, v| acc + v);
    sum.length() / 2.0
}

/// The area a polygon's XY projection encloses: the z component of the same
/// fan sum [`polygon_area_3d`] takes the magnitude of.
///
/// Signed in principle — the projection of a downward-facing polygon reads
/// negative — and returned `abs`, because a footprint is an area, not a
/// winding measurement: the caller reports how much plan the element covers.
fn polygon_area_plan(polygon: &[glam::DVec3]) -> f64 {
    if polygon.len() < 3 {
        return 0.0;
    }
    let origin = polygon[0];
    let sum: f64 = polygon[1..]
        .windows(2)
        .map(|w| {
            let a = w[0] - origin;
            let b = w[1] - origin;
            a.x * b.y - a.y * b.x
        })
        .sum();
    sum.abs() / 2.0
}

/// A solid's footprint: the plan area of its downward-facing faces.
///
/// "Downward-facing" is read off the chord polygon's signed plan area before
/// the `abs` above: a face whose projection winds clockwise in plan faces
/// down. For anything swept from a plan footprint — every element the tools
/// mint today — the downward faces are exactly the footprint's bottom copy,
/// so the sum is the footprint. A solid with no downward face (an open
/// shell, which nothing builds) reads zero, which is the honest footprint of
/// a shape with no underside.
fn footprint_area(topology: &Topology, solid: SolidId) -> Option<f64> {
    let solid_ref = topology.solid(solid)?;
    let mut area = 0.0;
    for shell in solid_ref.shells() {
        for face in topology.shell_faces(shell)?.into_iter() {
            let Some(face_ref) = topology.face(face) else {
                continue;
            };
            // The heightfield arm: a terrain's footprint is its grid extent,
            // read once off its one top face. A heightfield solid's other
            // faces are its skirt and base (planar), whose downward reading
            // the loop below takes — the base is the terrain's plan shadow,
            // and the grid extent and the base agree for a sealed terrain, so
            // reading the base alone is the same number the grid states. The
            // heightfield face itself is upward-facing and contributes
            // nothing downward.
            if matches!(face_ref.surface(), Surface::Heightfield(_)) {
                continue;
            }
            // The face's facing, read off its outward normal rather than its
            // winding: the extruder carries orientation on the face, so a
            // reversed bottom face winds like its top — the normal is the
            // honest read. Decided at the face level, not per loop, for the
            // winding rule's reason: a hole loop is less of the same face,
            // not a face of its own.
            let Some(outer) = topology.loop_polygon(face_ref.outer()) else {
                continue;
            };
            // Facing is the loop normal in the face's own sense: the extruder
            // carries orientation on the face, so a reversed bottom face's
            // loop winds +Z while the face itself looks down.
            let facing = polygon_normal(&outer)
                .map(|n| n.z * face_ref.orientation().sign())
                .unwrap_or(0.0);
            if facing >= 0.0 {
                continue;
            }
            let mut face_plan = signed_plan_area(&outer).abs();
            for &inner in face_ref.inners() {
                let Some(hole) = topology.loop_polygon(inner) else {
                    continue;
                };
                face_plan -= signed_plan_area(&hole).abs();
            }
            area += face_plan.max(0.0);
        }
    }
    Some(area)
}

/// A solid's largest **vertical** face: the facade cross-section a swept
/// opening cuts.
///
/// "Vertical" is read off the face's plan-projected area being ~zero: a face
/// whose normal lies in the XY plane projects to no plan. The wall rule's
/// opening measure takes the largest of these — a door box's front and back
/// faces are equal and both are the hole, and taking one rather than the sum
/// is what keeps the cut from being counted twice (front and back are the same
/// hole seen from two sides).
fn largest_vertical_face(topology: &Topology, solid: SolidId) -> f64 {
    let Some(solid_ref) = topology.solid(solid) else {
        return 0.0;
    };
    solid_ref
        .shells()
        .filter_map(|shell| topology.shell_faces(shell))
        .flatten()
        .map(|face| {
            let (surface, plan) = face_plan_area(topology, face);
            // A vertical face projects to nothing in plan. The threshold is
            // the repo's own band: below `Tolerance::linear`² the face is as
            // vertical as the kernel can measure. Reading it off `plan`
            // rather than the normal keeps the chord convention the whole
            // module already walks.
            if plan < 1e-12 {
                surface
            } else {
                0.0
            }
        })
        .fold(0.0, f64::max)
}

/// A polygon's outward direction: the normalised fan-sum vector, `None` when
/// the polygon degenerates to no area. This is [`polygon_area_3d`]'s same sum
/// read as a direction rather than a magnitude — the facing of a face is its
/// normal's sign, not its winding (the extruder carries orientation on the
/// face, so a reversed bottom face winds like its top).
fn polygon_normal(polygon: &[glam::DVec3]) -> Option<glam::DVec3> {
    if polygon.len() < 3 {
        return None;
    }
    let origin = polygon[0];
    let sum = polygon[1..]
        .windows(2)
        .map(|w| (w[0] - origin).cross(w[1] - origin))
        .fold(glam::DVec3::ZERO, |acc, v| acc + v);
    sum.try_normalize()
}

/// The signed plan area [`polygon_area_plan`] takes the magnitude of — kept
/// separate so [`footprint_area`] can read facing off it before the `abs`.
fn signed_plan_area(polygon: &[glam::DVec3]) -> f64 {
    if polygon.len() < 3 {
        return 0.0;
    }
    let origin = polygon[0];
    polygon[1..]
        .windows(2)
        .map(|w| {
            let a = w[0] - origin;
            let b = w[1] - origin;
            a.x * b.y - a.y * b.x
        })
        .sum::<f64>()
        / 2.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::ops::extrude::{extrude, Profile};
    use crate::kernel::tol::Tolerance;
    use crate::kernel::topo::id::FeatureId;
    use crate::model::Level;

    fn tol() -> Tolerance {
        Tolerance::default()
    }

    /// Sweep an axis-aligned rectangle from `z0` up by `height`, through the
    /// kernel's own op: the shape every `Box` mints, built the same way.
    fn box_solid(
        topology: &mut Topology,
        x: f64,
        y: f64,
        w: f64,
        d: f64,
        z0: f64,
        height: f64,
    ) -> SolidId {
        let t = tol();
        let origin = glam::DVec3::new(x, y, z0);
        let ring = [
            origin,
            origin + glam::DVec3::new(w, 0.0, 0.0),
            origin + glam::DVec3::new(w, d, 0.0),
            origin + glam::DVec3::new(0.0, d, 0.0),
        ];
        let profile = Profile::polygon(&ring, &[]);
        extrude(
            topology,
            &profile,
            glam::DVec3::new(0.0, 0.0, height),
            FeatureId::new(1),
            &t,
        )
        .expect("a rectangle sweeps into a solid")
    }

    /// Put a solid on a fresh element of `class` in `document`, returning the
    /// element's id. The two calls every mint composes.
    fn mint(document: &mut Document, class: ElementClass, solid: SolidId) -> ElementId {
        let id = document.add_element(class);
        let changed = document
            .element_mut(id)
            .expect("just added")
            .set_solid(Some(solid));
        assert!(changed.is_ok(), "an authored element takes its solid");
        id
    }

    /// A document holding one wall of `w x d` footprint and `height`, with
    /// the kernel's fixture built beside it.
    fn wall_document(w: f64, d: f64, height: f64) -> (Document, Topology, ElementId) {
        let mut document = Document::new();
        let mut topology = Topology::new();
        let solid = box_solid(&mut topology, 0.0, 0.0, w, d, 0.0, height);
        let id = mint(&mut document, ElementClass::Wall, solid);
        (document, topology, id)
    }

    /// The solid an element carries, unwrapped for the tests that just put it
    /// there.
    fn solid_of(document: &Document, id: ElementId) -> SolidId {
        document
            .element(id)
            .and_then(|e| e.solid())
            .expect("has a solid")
    }

    #[test]
    fn a_box_s_volume_is_the_divergence_theorem_s_own_answer() {
        let mut document = Document::new();
        let mut topology = Topology::new();
        // 3 x 4 footprint, 2.5 high: 30 cubic metres.
        let solid = box_solid(&mut topology, 0.0, 0.0, 3.0, 4.0, 0.0, 2.5);
        let id = mint(&mut document, ElementClass::Slab, solid);

        let quantities = element_quantities(&document, &topology, id, solid).expect("measured");
        let kernel_answer = topology.solid_volume(solid).expect("resolves");
        assert_eq!(
            quantities.volume.magnitude(),
            Some(kernel_answer),
            "the engine reports the kernel's own divergence-theorem volume"
        );
        assert!((kernel_answer - 30.0).abs() < 1e-9, "3x4x2.5 = 30 m³");
    }

    #[test]
    fn a_box_s_footprint_is_its_plan_extent() {
        let mut document = Document::new();
        let mut topology = Topology::new();
        let solid = box_solid(&mut topology, 0.0, 0.0, 3.0, 4.0, 0.0, 2.5);
        let id = mint(&mut document, ElementClass::Slab, solid);

        let quantities = element_quantities(&document, &topology, id, solid).expect("measured");
        let footprint = quantities.footprint_area.magnitude().expect("an area");
        assert!(
            (footprint - 12.0).abs() < 1e-9,
            "a 3x4 box covers 12 m² of plan, got {footprint}"
        );
    }

    #[test]
    fn a_wall_s_gross_is_half_its_boundary_and_net_lesses_the_opening() {
        // A 6 m long, 0.3 m thick, 3 m high wall: boundary 2*(6*0.3 + 6*3 +
        // 0.3*3) = 2*(1.8 + 18 + 0.9) = 41.4, gross facade 20.7. A door cut
        // 1 m wide across the wall's full 0.3 thickness (its solid spans the
        // wall so the boolean has something to cut) takes 1.0 m² of plan.
        let (mut document, mut topology, wall) = wall_document(6.0, 0.3, 3.0);
        let door_solid = box_solid(&mut topology, 2.0, 0.0, 1.0, 0.3, 0.0, 2.0);
        let door = mint(&mut document, ElementClass::Opening, door_solid);
        document.void(wall, door).expect("a wall hosts an opening");

        let quantities = element_quantities(&document, &topology, wall, solid_of(&document, wall))
            .expect("measured");
        let wall_q = quantities.wall.expect("a wall takes the wall arm");
        let gross = wall_q.gross_area.magnitude().expect("an area");
        let net = wall_q.net_area.magnitude().expect("an area");
        assert!(
            (gross - 20.7).abs() < 1e-9,
            "gross facade is half the 41.4 boundary: {gross}"
        );
        // The door spans the wall's thickness and rises 2 m: its facade cut
        // is its 1.0 x 2.0 front face = 2.0 m².
        assert!(
            (net - 18.7).abs() < 1e-9,
            "net is gross less the door's 2.0 m² facade cut: {net}"
        );
    }

    #[test]
    fn grouping_is_by_class_and_level_and_counts_openings() {
        let mut document = Document::new();
        let mut topology = Topology::new();
        let level = document.add_level(Level::new("Ground", 0.0).expect("finite"));

        // Two walls on the level, one slab off it.
        let wall_a = box_solid(&mut topology, 0.0, 0.0, 6.0, 0.3, 0.0, 3.0);
        let wall_b = box_solid(&mut topology, 0.0, 5.0, 6.0, 0.3, 0.0, 3.0);
        let slab = box_solid(&mut topology, 0.0, 0.0, 8.0, 8.0, -0.2, 0.2);
        let a = mint(&mut document, ElementClass::Wall, wall_a);
        let b = mint(&mut document, ElementClass::Wall, wall_b);
        mint(&mut document, ElementClass::Slab, slab);
        assert!(document.assign_level(a, Some(level)));
        assert!(document.assign_level(b, Some(level)));
        // The slab stays unassigned: the no-level group is a real group.

        // A door voiding wall a, for the count and the wall sum.
        let door_solid = box_solid(&mut topology, 2.0, 0.0, 1.0, 0.3, 0.0, 2.0);
        let door = mint(&mut document, ElementClass::Opening, door_solid);
        document.void(a, door).expect("a wall hosts an opening");

        let groups = document_quantities(&document, &topology);

        // Walls: one group, on the level, count 2, volumes summed.
        let wall_group = groups
            .iter()
            .find(|g| g.class == ElementClass::Wall && g.level == Some(level))
            .expect("a wall group on the level");
        assert_eq!(wall_group.count, 2);
        assert!(
            (wall_group.volume - 2.0 * 5.4).abs() < 1e-9,
            "two 6x0.3x3 walls"
        );
        // Net: both walls' 20.7 gross, one door's 2.0 facade cut off the first.
        let net = wall_group.wall_net_area.expect("walls report net");
        assert!((net - (41.4 - 2.0)).abs() < 1e-9);

        // The opening is its own group, counted, off any level.
        let opening_group = groups
            .iter()
            .find(|g| g.class == ElementClass::Opening)
            .expect("an opening group");
        assert_eq!(opening_group.count, 1);
        assert!(
            opening_group.wall_net_area.is_none(),
            "no wall arm for openings"
        );

        // The slab groups under no level.
        let slab_group = groups
            .iter()
            .find(|g| g.class == ElementClass::Slab)
            .expect("a slab group");
        assert_eq!(slab_group.level, None);
        assert!((slab_group.footprint_area - 64.0).abs() < 1e-9);
    }

    #[test]
    fn an_element_with_no_solid_measures_nothing_and_breaks_no_group() {
        let mut document = Document::new();
        let mut topology = Topology::new();
        // A wall with geometry and a slab with none: the slab is a real
        // element (drawn, then unswept) and contributes no row, no zero sum.
        let solid = box_solid(&mut topology, 0.0, 0.0, 6.0, 0.3, 0.0, 3.0);
        mint(&mut document, ElementClass::Wall, solid);
        document.add_element(ElementClass::Slab);

        let groups = document_quantities(&document, &topology);
        assert_eq!(groups.len(), 1, "only the solid-backed wall groups");
        assert_eq!(groups[0].class, ElementClass::Wall);
        assert_eq!(groups[0].count, 1, "the slab with no solid is not counted");
    }

    #[test]
    fn a_wall_with_no_openings_reports_net_equal_to_gross() {
        let (document, topology, wall) = wall_document(6.0, 0.3, 3.0);
        let quantities = element_quantities(&document, &topology, wall, solid_of(&document, wall))
            .expect("measured");
        let wall_q = quantities.wall.expect("the wall arm");
        assert_eq!(
            wall_q.net_area.magnitude(),
            wall_q.gross_area.magnitude(),
            "no openings: net is gross"
        );
    }

    /// The naming arm IS the rules table's per-class surface (TOOL-287):
    /// every name is minted against buildingSMART's IFC4
    /// `Qto_<Class>BaseQuantities` tables, in the standard's order, off the
    /// measurements the engine already takes. This pins the names per class
    /// so a refactor of the arm cannot silently rename a report's vocabulary.
    #[test]
    fn each_class_names_its_quantities_against_the_qto_standard() {
        let names_of = |class: ElementClass| {
            let mut document = Document::new();
            let mut topology = Topology::new();
            let solid = box_solid(&mut topology, 0.0, 0.0, 2.0, 0.3, 0.0, 2.5);
            let id = mint(&mut document, class, solid);
            element_quantities(&document, &topology, id, solid)
                .expect("measured")
                .named
                .iter()
                .map(|n| n.name)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names_of(ElementClass::Wall),
            [
                "NetVolume",
                "NetFootprintArea",
                "GrossSideArea",
                "NetSideArea"
            ]
        );
        assert_eq!(names_of(ElementClass::Slab), ["NetVolume", "NetArea"]);
        assert_eq!(
            names_of(ElementClass::Column),
            ["NetVolume", "CrossSectionArea"]
        );
        assert_eq!(
            names_of(ElementClass::Beam),
            ["NetVolume", "CrossSectionArea"]
        );
        assert_eq!(names_of(ElementClass::Opening), ["Volume", "Area"]);
        assert_eq!(
            names_of(ElementClass::Door),
            ["Area", "Height", "Width", "Perimeter"]
        );
        assert_eq!(
            names_of(ElementClass::Window),
            ["Area", "Height", "Width", "Perimeter"]
        );
        assert_eq!(names_of(ElementClass::Roof), ["NetVolume", "NetArea"]);
        assert_eq!(
            names_of(ElementClass::Generic),
            ["NetVolume", "GrossFootprintArea"]
        );
        assert_eq!(
            names_of(ElementClass::Space),
            ["GrossVolume", "NetFloorArea", "GrossPerimeter", "Height"]
        );
        assert_eq!(names_of(ElementClass::Site), Vec::<&'static str>::new());
    }

    /// Every named quantity aliases a measurement the engine already took:
    /// the arm names, it never measures. Pinned head-to-head on the fixture's
    /// own arithmetic — a 2 x 0.3 footprint, 2.5 high box: volume 1.5, plan
    /// extent 0.6, height 2.5, width 2.0, perimeter 2*(2.0+0.3).
    #[test]
    fn the_named_arm_aliases_the_engines_own_measurements() {
        for class in [
            ElementClass::Slab,
            ElementClass::Column,
            ElementClass::Door,
            ElementClass::Space,
        ] {
            let mut document = Document::new();
            let mut topology = Topology::new();
            let solid = box_solid(&mut topology, 0.0, 0.0, 2.0, 0.3, 0.0, 2.5);
            let id = mint(&mut document, class, solid);
            let q = element_quantities(&document, &topology, id, solid).expect("measured");
            let read = |name: &str| {
                q.named
                    .iter()
                    .find(|n| n.name == name)
                    .unwrap_or_else(|| panic!("no {name} in {:?}", q.named))
                    .value
                    .magnitude()
                    .expect("a magnitude")
            };
            match class {
                ElementClass::Slab => {
                    assert!((read("NetVolume") - 1.5).abs() < 1e-9);
                    assert!((read("NetArea") - q.footprint_area.magnitude().unwrap()).abs() < 1e-9);
                }
                ElementClass::Column => {
                    assert!(
                        (read("CrossSectionArea") - q.footprint_area.magnitude().unwrap()).abs()
                            < 1e-9
                    );
                }
                ElementClass::Door => {
                    // Area is the facade's: the largest vertical face,
                    // 2.0 x 2.5.
                    assert!((read("Area") - 5.0).abs() < 1e-9, "{}", read("Area"));
                    assert!((read("Height") - 2.5).abs() < 1e-9);
                    assert!((read("Width") - 2.0).abs() < 1e-9);
                    assert!((read("Perimeter") - 2.0 * 2.3).abs() < 1e-9);
                }
                ElementClass::Space => {
                    // The space arm aliases the engine's own pair plus the
                    // box's height and plan-box perimeter.
                    assert!((read("GrossVolume") - q.volume.magnitude().unwrap()).abs() < 1e-9);
                    assert!(
                        (read("NetFloorArea") - q.footprint_area.magnitude().unwrap()).abs() < 1e-9
                    );
                    assert!((read("GrossPerimeter") - 2.0 * 2.3).abs() < 1e-9);
                    assert!((read("Height") - 2.5).abs() < 1e-9);
                }
                _ => unreachable!(),
            }
        }
    }

    #[test]
    fn an_opening_voids_its_host_s_group_sum_exactly_once() {
        // Two doors in one wall: the subtractions add, and neither is read
        // from a cache — measured-on-read means a second read answers the
        // same. This is the test that pins `openings_of` as the enumerator.
        let (mut document, mut topology, wall) = wall_document(6.0, 0.3, 3.0);
        for x in [1.0, 3.0] {
            let door_solid = box_solid(&mut topology, x, 0.0, 1.0, 0.3, 0.0, 2.0);
            let door = mint(&mut document, ElementClass::Opening, door_solid);
            document.void(wall, door).expect("a wall hosts an opening");
        }
        let first = document_quantities(&document, &topology);
        let second = document_quantities(&document, &topology);
        assert_eq!(first, second, "measured-on-read is deterministic");
        let wall_group = first
            .iter()
            .find(|g| g.class == ElementClass::Wall)
            .expect("a wall group");
        let net = wall_group.wall_net_area.expect("net");
        assert!(
            (net - (20.7 - 4.0)).abs() < 1e-9,
            "two 2.0 m² doors subtract once each: {net}"
        );
        assert_eq!(
            document.openings_of(wall).len(),
            2,
            "the enumerator the sum read"
        );
    }
}
