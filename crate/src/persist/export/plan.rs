//! What the drafting tier draws, with no format in it. Task `F5`,
//! PERSISTENCE.md §6.2; the third source landed with `TOOL-152`.
//!
//! [`plan`] turns a [`Snapshot`] into a list of [`PlanShape`]s: closed and open
//! chains, straight segments and circles, in the coordinates the file will be
//! written in, each carrying the name of the layer it belongs on. `dxf.rs`
//! names them in DXF's vocabulary and knows nothing about elements, levels or
//! topology; this module knows nothing about group codes. The split is the
//! `F5` brief's own requirement, and the extension it leaves room for is
//! Phase 6's **sections**: a section cut is a third source that appends to the
//! same list, not a second writer (**D12**). That source is
//! [`Document::sections`](crate::model::Document::sections), landed as
//! `TOOL-152`: the caller passes the stored list in, and each section's cut
//! loops arrive as shapes on a per-section layer — see [`sections`] below.
//!
//! ## The plan is flat, and that is the whole design
//!
//! A plan is the **projection onto XY** of what faces downwards, which is
//! exactly what a 2D consultant opens the file to get (§6.2: "into the 2D
//! ecosystem — consultant handoff, site plans"). So every coordinate here is a
//! [`DVec2`]: `z` is dropped, not carried, and the writer puts `0.0` in the
//! third component of every entity it emits. Three consequences worth stating,
//! because each is a decision rather than an omission:
//!
//! - **Storeys stack onto one another**, and the layer is what separates them.
//!   That is why the layer policy exists at all, and why a DXF layer is an
//!   *export artefact* — D20's "the model has no Layer entity" is untouched by
//!   this module, which mints layer names and stores none.
//! - **A vertical face contributes nothing.** Its projection has no area. The
//!   test is [`Tolerance::angular`] on the outward normal's `z` — the
//!   component *is* the sine of the angle to horizontal, so this is the same
//!   fail-closed band `0.1a` made one rule for, applied to "is this face facing
//!   downwards at all".
//! - **Only the outer shell is drawn.** A void is an internal cavity: nothing
//!   sees it from above without a *cut*, and a cut is Phase 6's solid ∩ plane,
//!   which §6.2 forbids this task from re-inventing. A shaft through a slab is
//!   not a void but an inner loop of the bottom face, and is drawn.
//!
//! ## Why "downward-facing faces" and not "the silhouette"
//!
//! The silhouette of a solid in plan is the *union* of its faces' projections,
//! and a union is a 2D boolean — Phase 6 again. What needs no boolean is the
//! set of faces whose outward normal points below horizontal, each projected on
//! its own. For everything the kernel can build today that is exactly the
//! footprint: an extrusion along `+Z` has one downward cap, and its projection
//! is the profile it was swept from, holes included. For a shape with an
//! overhang the two answers differ — the overhang draws its own outline too,
//! which is what a plan of a stepped building shows anyway — and neither answer
//! is a lie about the other.
//!
//! ## Curves keep their curvature
//!
//! An arc whose plane is horizontal projects to itself, so it survives as an
//! arc: a lone full circle becomes a circle, and an arc inside a chain becomes
//! a *bulge* span, DXF's exact representation of a circular arc between two
//! polyline corners. Nothing is chorded away that does not have to be. An arc
//! on a *tilted* face projects to an ellipse, which no entity in §6.2's roster
//! names, so that one is chorded — at [`ChordBudget::DEFAULT`], the D47 budget
//! the tessellator already uses, because a second drawing tolerance invented
//! here would be a number nobody could reconcile with the one on screen. The
//! bound survives the projection: dropping `z` cannot lengthen a distance, so a
//! chord within 1 mm of its arc in space is within 1 mm of it in plan.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::FRAC_PI_2;

use glam::{DVec2, DVec3};

use super::dxf::{
    layer_base, layer_key, symbol_name, DxfOptions, LayerKey, LayerPolicy, PlanCoordinates,
    UNNAMED_LEVEL,
};
use super::ExportError;
use crate::command::history::Snapshot;
use crate::cplane::CPlane;
use crate::kernel::geom::{Arc, Plane};
use crate::kernel::geotrait::ParametricCurve;
use crate::kernel::ops::section::section_plane;
use crate::kernel::tess::{ChordBudget, TessError};
use crate::kernel::tol::Tolerance;
use crate::kernel::topo::{Curve, EdgeId, FaceId, LoopId, Orientation, SolidId, Topology};
use crate::model::{Document, DrawnCurve, DrawnCurveId, Element, ElementId, MapConversion};

/// The layer drawn curves land on under either policy.
///
/// One name for both because a drawn curve has neither of the things the
/// policies switch on: `model/curve.rs` states it outright — a curve is not an
/// element, has no class and no level, and "no semantic walk sees it".
const CURVE_LAYER: &str = "Curves";

/// What a section with no usable name is called, before de-duplication.
const UNNAMED_SECTION: &str = "Section";

/// The character height of a section label, in the drawing's metres.
///
/// Model space, not paper space: `TOOL-302`'s brief puts paper placement in
/// the future sheet row, so a label scales with the linework it names and a
/// plot at any scale shrinks or grows it with everything else. 2 m reads at a
/// building's own plan scale without covering a room's cut — the choice a
/// paper-space row revisits, not one it inherits.
const SECTION_LABEL_HEIGHT: f64 = 2.0;

/// One piece of plan linework, in the coordinates it will be written in.
pub(super) struct PlanShape {
    /// The layer name, already legal as a DXF symbol and unique per source.
    pub(super) layer: String,
    /// The geometry itself.
    pub(super) geometry: PlanGeometry,
}

/// Plan geometry, in the three shapes §6.2's entity roster can name exactly.
///
/// `ARC` is the fourth name on that roster and is deliberately **not** here:
/// every arc that reaches a plan today closes inside a loop, where a bulge span
/// carries it exactly and keeps the boundary one entity a reader can hatch and
/// measure. An *open* arc needs a source that produces one — Phase 6's sections
/// cutting a cylinder — and it arrives as a variant here plus a match arm in the
/// writer, which is the seam this enum exists to keep narrow.
pub(super) enum PlanGeometry {
    /// A single straight span: two distinct points.
    Segment {
        /// Where it starts.
        from: DVec2,
        /// Where it ends.
        to: DVec2,
    },
    /// A full circle.
    Circle {
        /// Its centre in plan.
        centre: DVec2,
        /// Its radius, after any site scale.
        radius: f64,
    },
    /// A chain of straight and circular spans through two or more corners.
    Chain {
        /// The corners, each carrying the bulge of the span that leaves it.
        vertices: Vec<PlanVertex>,
        /// Whether the last corner joins back to the first.
        closed: bool,
    },
    /// A run of annotation, placed in the same coordinates as the linework.
    ///
    /// The fourth shape, and the one the DXF module header's "no annotation in
    /// the document to write" caveat now admits one channel of: a label a cut
    /// *source* hands down with its linework, not a text the export authors.
    /// `TOOL-302` lands exactly one producer — a section's stored name beside
    /// its cut loops — and the variant is the seam every further channel
    /// (dimensions, tags) appends through: the writer gains the one match arm
    /// once, and each new channel is a new call site here, in plan space.
    Text {
        /// Where the text's first alignment point sits.
        at: DVec2,
        /// The nominal character height, in the drawing's own units (metres).
        height: f64,
        /// What it says — single-line, control characters already cleaned.
        content: String,
    },
}

/// A chain corner, and the shape of the span leaving it.
pub(super) struct PlanVertex {
    /// The corner.
    pub(super) point: DVec2,
    /// `tan(sweep / 4)` for the arc from this corner to the next, signed
    /// positive when that arc turns anticlockwise; `0.0` for a straight span.
    ///
    /// DXF's own encoding, and the reason a curved boundary stays one entity.
    /// Spans are cut at 90° or less ([`quadrant_spans`]), which keeps the
    /// magnitude at or under `tan(pi / 8)` — the encoding is exact at any
    /// sweep below a full turn, but its sensitivity to rounding grows without
    /// bound as the sweep approaches one.
    pub(super) bulge: f64,
}

/// Every shape the drafting tier draws for `snapshot`, in a deterministic order.
///
/// Elements in arena order first — the order §4.3.5 preserves across a save, so
/// two exports of one document are byte-identical — then drawn curves, also in
/// arena order, then the section cuts, in the stored list's order (`TOOL-152`).
///
/// What is exported is what the mesh tier exports: **every visible element whose
/// solid resolves**, with no filter by class. An `Opening` and a `Space` are
/// geometry the user can see on screen, and the fourth consumer of that
/// predicate should not be the first to disagree with it; the layer is where a
/// consultant freezes what they do not want.
///
/// `sections` is the document's stored list, passed rather than read so that
/// the caller decides which cuts a drawing carries — a sheet of one section
/// is the same call with a one-entry list, which is the additive direction
/// D12 leaves open. The empty list is the ordinary case and costs nothing.
pub(super) fn plan(
    snapshot: &Snapshot,
    sections: &[(&str, CPlane)],
    options: &DxfOptions,
) -> Result<Vec<PlanShape>, ExportError> {
    let document = &snapshot.document;
    let frame = Frame::new(document, options.coordinates())?;
    let tol = document.tolerance();
    let mut layers = Layers::new(options.layers());
    let mut shapes = Vec::new();

    for (id, element) in document.elements() {
        if !element.visible() {
            continue;
        }
        let Some(solid) = element.solid() else {
            continue;
        };
        let layer = layers.of(document, element);
        footprint(
            &snapshot.topology,
            id,
            solid,
            &frame,
            tol,
            &layer,
            &mut shapes,
        )?;
    }

    let layer = layers.curves();
    for (id, curve) in document.curves() {
        drawn_curve(id, curve, &frame, tol, &layer, &mut shapes)?;
    }

    for (index, (name, section_frame)) in sections.iter().enumerate() {
        let index = u32::try_from(index).expect("fewer sections than u32");
        let layer = layers.section(index, name);
        section(
            snapshot,
            *section_frame,
            &frame,
            tol,
            &layer,
            name,
            &mut shapes,
        )?;
    }

    Ok(shapes)
}

/// The coordinate choice §6 requires of every export: model space, or the
/// projected site coordinates the georeference places the model in.
///
/// Held as the conversion itself rather than as the enum, so the two questions a
/// caller asks — where does this point go, and how long is this radius — have
/// one answer each and no second match.
struct Frame<'a> {
    /// `None` for local coordinates; the georeference for site coordinates.
    georef: Option<&'a MapConversion>,
}

impl<'a> Frame<'a> {
    /// The frame `coordinates` asks for, or a refusal.
    ///
    /// Site coordinates without a georeference is [`ExportError::NotGeoreferenced`]
    /// rather than a silent fall back to local: a file whose numbers are metres
    /// from an arbitrary origin, handed over as survey coordinates, is discovered
    /// when somebody sets it out on site.
    fn new(document: &'a Document, coordinates: PlanCoordinates) -> Result<Self, ExportError> {
        match coordinates {
            PlanCoordinates::Local => Ok(Self { georef: None }),
            PlanCoordinates::Site => document
                .georef()
                .map(|georef| Self {
                    georef: Some(georef),
                })
                .ok_or(ExportError::NotGeoreferenced),
        }
    }

    /// A model point in plan, or `None` when the conversion overflows.
    ///
    /// The overflow is reachable, not defensive: a site transform multiplies by
    /// a scale and adds an easting, so a coordinate large enough — a document
    /// off a network, §4.3.3's case — can leave the finite range on the way out.
    fn point(&self, point: DVec3) -> Option<DVec2> {
        let placed = match self.georef {
            Some(georef) => georef.map_from_model(point),
            None => point,
        };
        let plan = DVec2::new(placed.x, placed.y);
        plan.is_finite().then_some(plan)
    }

    /// A model length in the same frame: the site scale is uniform (`georef.rs`
    /// pins that to IFC4's single `Scale`), so a circle stays a circle and only
    /// its radius changes.
    fn length(&self, length: f64) -> f64 {
        length * self.georef.map_or(1.0, MapConversion::scale)
    }
}

/// Layer names, minted once per level or class and never twice for two sources.
///
/// De-duplication is not fussiness: two levels may legitimately share a name —
/// `level.rs` has the case, an architectural and a structural datum on one floor
/// — while two DXF layers may not, so without a suffix the two storeys' linework
/// would merge into one layer and the distinction the user made would be gone
/// from the file.
///
/// The *rule* a name resolves from is not here: [`layer_base`] and [`layer_key`]
/// in `dxf.rs` own it, shared with the IFC export's layer assignment so the two
/// exports never diverge on one document (TOOL-227). What stays here is what is
/// this walk's own: curves and sections, which the IFC export does not draw.
struct Layers {
    policy: LayerPolicy,
    /// Which source has already been given which name.
    minted: BTreeMap<PlanLayerKey, String>,
    /// Every name handed out, so the next one can avoid it.
    taken: BTreeSet<String>,
}

/// What a plan layer name is minted *for*: the shared element key, or a source
/// only the plan draws. Ordered so the map is deterministic.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum PlanLayerKey {
    /// An element's own key, resolved through `dxf.rs`'s shared rule.
    Element(LayerKey),
    /// Every drawn curve.
    Curves,
    /// One stored section, by its index in the document's list — stable across
    /// a save the way the list is. Index, not name: two sections may share a
    /// name (`Document::sections`), and their layers must not merge — the
    /// de-duplication in [`Layers::resolve`] suffixes the second one's.
    Section(u32),
}

impl Layers {
    fn new(policy: LayerPolicy) -> Self {
        Self {
            policy,
            minted: BTreeMap::new(),
            taken: BTreeSet::new(),
        }
    }

    /// The layer `element` belongs on under this policy: the shared base name,
    /// de-duplicated against everything this walk has already handed out.
    fn of(&mut self, document: &Document, element: &Element) -> String {
        self.resolve(
            PlanLayerKey::Element(layer_key(element, self.policy)),
            &layer_base(document, element, self.policy),
        )
    }

    /// The layer drawn curves belong on.
    fn curves(&mut self) -> String {
        self.resolve(PlanLayerKey::Curves, CURVE_LAYER)
    }

    /// The layer one section's cut loops belong on: the section's own name,
    /// suffixed when another source took it first.
    ///
    /// The name arrives with an index because the caller walks the stored
    /// list; see [`PlanLayerKey::Section`]. A section with no usable name is a
    /// `Section`, not a `Level` — the fallback is the caller's, so an
    /// empty-named level and an empty-named section do not share one.
    fn section(&mut self, index: u32, name: &str) -> String {
        self.resolve_with(PlanLayerKey::Section(index), name, UNNAMED_SECTION)
    }

    /// The name for `key`, minting one from `base` the first time it is asked.
    ///
    /// The suffix loop terminates because [`Layers::taken`] is finite and each
    /// pass proposes a name it has not proposed before.
    fn resolve(&mut self, key: PlanLayerKey, base: &str) -> String {
        self.resolve_with(key, base, UNNAMED_LEVEL)
    }

    /// [`Layers::resolve`] with the caller's own empty-name fallback: a level
    /// falls back to `Level`, a section to `Section` — see
    /// [`Layers::section`].
    fn resolve_with(&mut self, key: PlanLayerKey, base: &str, fallback: &str) -> String {
        if let Some(name) = self.minted.get(&key) {
            return name.clone();
        }
        let base = symbol_name(base, fallback);
        let mut candidate = base.clone();
        let mut suffix = 0u32;
        while self.taken.contains(&candidate) {
            suffix += 1;
            candidate = symbol_name(&format!("{base}-{suffix}"), fallback);
        }
        self.taken.insert(candidate.clone());
        self.minted.insert(key, candidate.clone());
        candidate
    }
}

/// Draw one element's footprint: every downward-facing face of its outer shell,
/// projected.
fn footprint(
    topology: &Topology,
    element: ElementId,
    solid: SolidId,
    frame: &Frame<'_>,
    tol: &Tolerance,
    layer: &str,
    out: &mut Vec<PlanShape>,
) -> Result<(), ExportError> {
    let dead = ExportError::NoGeometry { element };
    let solid = topology.solid(solid).ok_or(dead)?;
    let shell = topology.shell(solid.outer()).ok_or(dead)?;

    for &id in shell.faces() {
        let face = topology.face(id).ok_or(dead)?;
        let outward = face.normal(0.0, 0.0);
        if !outward.is_finite() {
            return Err(ExportError::NonFiniteGeometry { element });
        }
        if outward.z >= -tol.angular() {
            continue;
        }
        // Loops wind anticlockwise about the *surface's* normal (topo's
        // convention 2), and plan wants anticlockwise about +Z for a boundary
        // and clockwise for a hole, so that the shoelace areas subtract. The
        // surface normal is the outward one times the face's sense.
        let reverse = outward.z * face.orientation().sign() < 0.0;
        for edge_loop in face.loops() {
            if let Some(geometry) =
                loop_shape(topology, element, id, edge_loop, reverse, frame, tol)?
            {
                out.push(PlanShape {
                    layer: layer.to_string(),
                    geometry,
                });
            }
        }
    }
    Ok(())
}

/// One loop of one face, in plan, or `None` when it has no linework in plan.
fn loop_shape(
    topology: &Topology,
    element: ElementId,
    face: FaceId,
    edge_loop: LoopId,
    reverse: bool,
    frame: &Frame<'_>,
    tol: &Tolerance,
) -> Result<Option<PlanGeometry>, ExportError> {
    let dead = ExportError::NoGeometry { element };
    let uses = topology.edge_loop(edge_loop).ok_or(dead)?.uses();
    // Walking a loop backwards reverses the order of its edges *and* the sense
    // of each one; doing only the first would traverse the same corners in the
    // right order along the wrong halves of the arcs.
    let steps: Vec<(EdgeId, Orientation)> = if reverse {
        uses.iter()
            .rev()
            .map(|u| (u.edge(), u.orientation().reversed()))
            .collect()
    } else {
        uses.iter().map(|u| (u.edge(), u.orientation())).collect()
    };

    // A loop that is one full circle is a circle: the only case in the roster
    // that is not a chain, and the reason `CIRCLE` is in it.
    if let [(edge, _)] = steps[..] {
        let curve = topology.edge(edge).ok_or(dead)?.curve();
        if let Curve::Arc(arc) = curve {
            if arc.is_full_circle(tol) && tol.parallel(arc.normal(), DVec3::Z) {
                let centre = frame
                    .point(arc.center())
                    .ok_or(ExportError::NonFiniteGeometry { element })?;
                return Ok(Some(PlanGeometry::Circle {
                    centre,
                    radius: frame.length(arc.radius()),
                }));
            }
        }
    }

    let mut vertices = Vec::new();
    for (edge, orientation) in steps {
        let edge_record = topology.edge(edge).ok_or(dead)?;
        let (from, _) = edge_record.vertices(orientation);
        let start = topology.vertex(from).ok_or(dead)?.point();
        let start = frame
            .point(start)
            .ok_or(ExportError::NonFiniteGeometry { element })?;
        match edge_record.curve() {
            Curve::Line(_) => vertices.push(PlanVertex {
                point: start,
                bulge: 0.0,
            }),
            Curve::Arc(arc) => {
                let forward = orientation == Orientation::Forward;
                push_arc(
                    &mut vertices,
                    arc,
                    start,
                    forward,
                    frame,
                    tol,
                    ArcSite {
                        element,
                        face,
                        edge,
                    },
                )?;
            }
        }
    }

    // Fewer than two corners is not linework any reader can draw. It cannot
    // arise from a solid `validate_solid` accepts — a one-edge loop is either
    // the full circle handled above or a defect it reports — so there is
    // nothing here to preserve.
    if vertices.len() < 2 {
        return Ok(None);
    }
    Ok(Some(PlanGeometry::Chain {
        vertices,
        closed: true,
    }))
}

/// Where an arc came from, for the one refusal this module raises about one.
#[derive(Clone, Copy)]
struct ArcSite {
    element: ElementId,
    face: FaceId,
    edge: EdgeId,
}

/// Append the corners of one arc edge, starting at `start` and stopping short of
/// its far end — which is the next edge's start corner.
///
/// A horizontal arc keeps its curvature as bulge spans; a tilted one projects to
/// an ellipse and is chorded instead.
fn push_arc(
    vertices: &mut Vec<PlanVertex>,
    arc: &Arc,
    start: DVec2,
    forward: bool,
    frame: &Frame<'_>,
    tol: &Tolerance,
    site: ArcSite,
) -> Result<(), ExportError> {
    let (first, last) = arc.parameter_range();
    let sweep = arc.sweep();

    if tol.parallel(arc.normal(), DVec3::Z) {
        // Anticlockwise in plan when the arc's own normal points up and it is
        // walked forwards, or when both are the other way round.
        let anticlockwise = (arc.normal().z > 0.0) == forward;
        let spans = quadrant_spans(sweep);
        let bulge = bulge_of(sweep / spans as f64, anticlockwise);
        for span in 0..spans {
            let point = if span == 0 {
                start
            } else {
                let fraction = span as f64 / spans as f64;
                let t = match forward {
                    true => first + sweep * fraction,
                    false => last - sweep * fraction,
                };
                frame
                    .point(arc.subs(t))
                    .ok_or(ExportError::NonFiniteGeometry {
                        element: site.element,
                    })?
            };
            vertices.push(PlanVertex { point, bulge });
        }
        return Ok(());
    }

    // Tilted: the projection is an ellipse, so the arc is chorded at the same
    // budget the tessellator uses. `|r''|` of an arc is its radius exactly, and
    // the refusal is the tessellator's own — same ceiling, same sentence.
    let chords = ChordBudget::DEFAULT
        .segments_for(sweep, arc.radius())
        .ok_or(ExportError::Tessellation {
            element: site.element,
            source: TessError::CurvedEdge {
                face: site.face,
                edge: site.edge,
            },
        })?;
    for chord in 0..chords {
        let point = if chord == 0 {
            start
        } else {
            let fraction = chord as f64 / chords as f64;
            let t = match forward {
                true => first + sweep * fraction,
                false => last - sweep * fraction,
            };
            frame
                .point(arc.subs(t))
                .ok_or(ExportError::NonFiniteGeometry {
                    element: site.element,
                })?
        };
        vertices.push(PlanVertex { point, bulge: 0.0 });
    }
    Ok(())
}

/// How many equal spans to cut a sweep of `sweep` radians into so that none
/// exceeds a quadrant.
///
/// Not a chording decision — every span is still an exact arc — but a
/// conditioning one: `tan(sweep / 4)` runs to infinity as a span approaches a
/// full turn, so a half-turn stored as one bulge is a number whose last digits
/// decide the radius. At a quadrant the bulge is `tan(pi / 8)`, comfortably
/// away from that.
fn quadrant_spans(sweep: f64) -> usize {
    let spans = (sweep / FRAC_PI_2).ceil();
    if spans.is_finite() && spans >= 1.0 {
        spans as usize
    } else {
        1
    }
}

/// DXF's bulge for a span of `sweep` radians, signed by its direction in plan.
fn bulge_of(sweep: f64, anticlockwise: bool) -> f64 {
    let signed = if anticlockwise { sweep } else { -sweep };
    (signed / 4.0).tan()
}

/// Draw one stored section's cut loops (`TOOL-152`): every visible element's
/// solid ∩ the section's plane, emitted as closed chains on the section's own
/// layer.
///
/// The loops arrive in the section frame's own `(u, v)` coordinates — the
/// plane the cut was made in, so a vertical section draws as the elevation it
/// is rather than as the line its XY projection would collapse to — and they
/// are *written there*: a section drawing is drawn in its own coordinates,
/// which is what every incumbent's `Section` command bakes and what a
/// paper-space layout (`D12`'s named extension) consumes directly. The
/// georeference is **not** applied to them: `Frame::point` answers "where in
/// the survey does this model point sit", and a cut loop is not a model point
/// — it lives in a plane the survey says nothing about. The section's origin
/// and axes ride in the DXF as the layer's provenance comment, so the file
/// still says where the cut was made.
///
/// A refusal is the kernel's own [`SectionError`] mapped onto
/// [`ExportError::Section`], naming the element — never a dropped loop, for
/// the tier's own rule: a drawing that looks complete and is missing a wall
/// is worse than no drawing.
///
/// The label (`TOOL-302`) is a [`PlanGeometry::Text`] naming the stored
/// section, placed beside the cut's linework in the same frame coordinates:
/// a drawing of a cut that says "Section A" somewhere on it is issueable, one
/// that does not is linework with a provenance comment. The name is the
/// stored one **as-is** — D25's name resolver is a separate row, and this
/// channel's whole job is to be data the sheet row can position, not to
/// reinterpret the document. A cut that produced no linework gets no label:
/// there is nothing to be adjacent to, and a floating `Section A` metres from
/// any geometry reads as a drawing defect rather than a note. Placement is
/// the linework's bounding-box max corner, nudged one label-height up and
/// right, so the text opens clear of every loop whatever the cut's shape —
/// inside the loops it would collide with a wall's own linework.
#[allow(clippy::too_many_arguments)]
fn section(
    snapshot: &Snapshot,
    frame: CPlane,
    _plan_frame: &Frame<'_>,
    tol: &Tolerance,
    layer: &str,
    name: &str,
    out: &mut Vec<PlanShape>,
) -> Result<(), ExportError> {
    // The section plane, from the stored frame: origin on the plane, u and v
    // along its axes. A `CPlane` is orthonormal by construction — its one
    // door checks it — so `Plane::new` cannot refuse this, and the expect
    // says why rather than inventing an error variant nothing can reach.
    let plane = Plane::new(frame.origin(), frame.x_axis(), frame.y_axis(), tol)
        .expect("a CPlane is orthonormal by construction");

    let mut extent: Option<(DVec2, DVec2)> = None;
    for (id, element) in snapshot.document.elements() {
        if !element.visible() {
            continue;
        }
        let Some(solid) = element.solid() else {
            continue;
        };
        let loops = section_plane(&snapshot.topology, solid, &plane, tol).map_err(|source| {
            ExportError::Section {
                element: id,
                source,
            }
        })?;
        for section_loop in loops {
            let vertices: Vec<PlanVertex> = section_loop
                .polygon
                .iter()
                .map(|point| PlanVertex {
                    point: *point,
                    bulge: 0.0,
                })
                .collect();
            if vertices.len() < 2 {
                continue;
            }
            for vertex in &vertices {
                extent = Some(match extent {
                    None => (vertex.point, vertex.point),
                    Some((min, max)) => (min.min(vertex.point), max.max(vertex.point)),
                });
            }
            out.push(PlanShape {
                layer: layer.to_string(),
                geometry: PlanGeometry::Chain {
                    vertices,
                    closed: true,
                },
            });
        }
    }

    // The label rides last, after the linework it names: a reader walking the
    // shape list meets the cut first and its name second, which is also the
    // order a sheet row consumes them in.
    if let Some((_, max)) = extent {
        let cleaned: String = name
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        let content = cleaned.trim();
        if !content.is_empty() {
            out.push(PlanShape {
                layer: layer.to_string(),
                geometry: PlanGeometry::Text {
                    at: max + DVec2::splat(SECTION_LABEL_HEIGHT),
                    height: SECTION_LABEL_HEIGHT,
                    content: content.to_string(),
                },
            });
        }
    }
    Ok(())
}

/// Draw one curve the user drew.
///
/// A curve is projected like everything else, so a run that stands vertical
/// collapses to a corner and is dropped: the plan of a vertical line *is* a
/// point, and a zero-length entity is junk in the file rather than information
/// in it. A curve that collapses entirely contributes nothing.
fn drawn_curve(
    id: DrawnCurveId,
    curve: &DrawnCurve,
    frame: &Frame<'_>,
    tol: &Tolerance,
    layer: &str,
    out: &mut Vec<PlanShape>,
) -> Result<(), ExportError> {
    let DrawnCurve::Polyline(polyline) = curve;
    let mut points: Vec<DVec2> = Vec::new();
    for point in polyline.points() {
        let plan = frame
            .point(*point)
            .ok_or(ExportError::NonFiniteCurve { curve: id })?;
        if points.last().is_some_and(|last| joins(tol, *last, plan)) {
            continue;
        }
        points.push(plan);
    }
    // The closing span is a span like any other, and it is the one `windows(2)`
    // above cannot see.
    let closed = polyline.is_closed();
    if closed {
        while points.len() > 1 && joins(tol, points[0], points[points.len() - 1]) {
            points.pop();
        }
    }

    let geometry = match points[..] {
        [] | [_] => return Ok(()),
        [from, to] => PlanGeometry::Segment { from, to },
        _ => PlanGeometry::Chain {
            vertices: points
                .into_iter()
                .map(|point| PlanVertex { point, bulge: 0.0 })
                .collect(),
            closed,
        },
    };
    out.push(PlanShape {
        layer: layer.to_string(),
        geometry,
    });
    Ok(())
}

/// Two plan corners the topology would call one vertex.
///
/// [`Tolerance::points_join`] rather than a fresh comparison, so "these are the
/// same corner" means the same thing here as it does in the kernel.
fn joins(tol: &Tolerance, a: DVec2, b: DVec2) -> bool {
    tol.points_join(a.extend(0.0), b.extend(0.0))
}

#[cfg(test)]
mod tests {
    use super::super::tests_support::{box_snapshot, snapshot_with};
    use super::*;
    use crate::kernel::ops::extrude::{extrude, Profile};
    use crate::kernel::topo::id::FeatureId;
    use crate::model::{ElementClass, Level};
    use std::f64::consts::TAU;

    /// The shoelace area of a chain, ignoring bulges: positive anticlockwise.
    fn shoelace(vertices: &[PlanVertex]) -> f64 {
        let mut total = 0.0;
        for i in 0..vertices.len() {
            let a = vertices[i].point;
            let b = vertices[(i + 1) % vertices.len()].point;
            total += a.x * b.y - b.x * a.y;
        }
        total / 2.0
    }

    fn chain(shape: &PlanShape) -> (&[PlanVertex], bool) {
        match &shape.geometry {
            PlanGeometry::Chain { vertices, closed } => (vertices, *closed),
            _ => panic!("expected a chain"),
        }
    }

    fn options() -> DxfOptions {
        DxfOptions::default()
    }

    /// The measurement the whole tier exists for: the area of the linework is
    /// the area of the thing. A 4 m box has a 16 m² footprint, drawn once,
    /// anticlockwise — the sign is what tells a reader boundary from hole.
    #[test]
    fn a_box_draws_its_own_footprint_once_and_anticlockwise() {
        let snapshot = box_snapshot();
        let shapes = plan(&snapshot, &[], &options()).expect("a box has a plan");

        assert_eq!(shapes.len(), 1, "one downward cap, one outline");
        let (vertices, closed) = chain(&shapes[0]);
        assert!(closed, "a footprint is a closed boundary");
        assert_eq!(vertices.len(), 4);
        assert!(
            (shoelace(vertices) - 16.0).abs() < 1.0e-9,
            "plan area came out {}",
            shoelace(vertices)
        );
        assert!(vertices.iter().all(|v| v.bulge == 0.0));
    }

    /// A hole is drawn the other way round, so the two shoelace areas subtract
    /// to the material area — the same property the mesh tier's winding test
    /// asserts about volume, one dimension down.
    #[test]
    fn a_hole_is_wound_against_its_boundary_so_the_areas_subtract() {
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

        let shapes = plan(&snapshot, &[], &options()).expect("a slab has a plan");
        assert_eq!(shapes.len(), 2, "a boundary and a hole");
        let areas: Vec<f64> = shapes.iter().map(|s| shoelace(chain(s).0)).collect();
        let total: f64 = areas.iter().sum();
        assert!(
            (total - 15.0).abs() < 1.0e-9,
            "4x4 less 1x1 is 15 m2, not {total} (from {areas:?})"
        );
        assert!(
            areas.iter().any(|a| *a > 0.0) && areas.iter().any(|a| *a < 0.0),
            "one of each sign: {areas:?}"
        );
    }

    /// A wall is a prism, so exactly one of its faces points downwards. The
    /// vertical ones are excluded because their projection has no area, and the
    /// top cap because it points the other way — draw both caps and every plan
    /// would carry its linework twice.
    #[test]
    fn only_the_downward_cap_of_a_prism_is_drawn() {
        let snapshot = snapshot_with(DVec3::new(1.0, 2.0, 5.0), 3.0, 2.5);
        let shapes = plan(&snapshot, &[], &options()).expect("a plan");
        assert_eq!(shapes.len(), 1);
        let (vertices, _) = chain(&shapes[0]);
        assert!(
            (shoelace(vertices) - 9.0).abs() < 1.0e-9,
            "a 3 m box has a 9 m2 plan"
        );
        // Flat: the cap is 5 m up and the plan says nothing about that.
        assert!(vertices.iter().all(|v| v.point.is_finite()));
    }

    /// Hiding is a document fact four walks honour; this is the fourth.
    #[test]
    fn a_hidden_element_has_no_plan() {
        let mut snapshot = box_snapshot();
        let (id, _) = snapshot.document.elements().next().expect("one element");
        assert!(snapshot
            .document
            .element_mut(id)
            .expect("live")
            .set_visible(false));
        assert!(plan(&snapshot, &[], &options())
            .expect("nothing to draw")
            .is_empty());
    }

    /// An element claiming a solid that is not there is a refusal that names it,
    /// not an outline quietly missing from a drawing that looks complete.
    #[test]
    fn a_dead_solid_names_its_element() {
        let mut snapshot = box_snapshot();
        let (id, _) = snapshot.document.elements().next().expect("one element");
        snapshot.topology = Topology::new();
        assert_eq!(
            plan(&snapshot, &[], &options()).err(),
            Some(ExportError::NoGeometry { element: id })
        );
    }

    /// Layers are the export artefact that separates storeys once the plan is
    /// flat, so the policy has to reach the shapes — and two levels sharing a
    /// name have to stay two layers, which `level.rs` says is a legitimate
    /// model.
    #[test]
    fn layers_follow_the_policy_and_never_merge_two_sources() {
        let mut snapshot = Snapshot::default();
        let architectural = snapshot
            .document
            .add_level(Level::new("Level 2", 7.0).expect("finite"));
        let structural = snapshot
            .document
            .add_level(Level::new("Level 2", 7.0).expect("finite"));

        let mut place = |class, level, at| {
            let solid = super::super::tests_support::add_box(&mut snapshot, at, 1.0, 1.0);
            let id = snapshot.document.add_element(class);
            snapshot
                .document
                .element_mut(id)
                .expect("just added")
                .set_solid(Some(solid))
                .expect("authored");
            snapshot.document.assign_level(id, level);
        };
        place(ElementClass::Wall, Some(architectural), DVec3::ZERO);
        place(ElementClass::Beam, Some(structural), DVec3::X * 4.0);
        place(ElementClass::Wall, None, DVec3::X * 8.0);

        let by_level = plan(
            &snapshot,
            &[],
            &options().with_layers(LayerPolicy::PerLevel),
        )
        .expect("three boxes draw");
        let names: Vec<&str> = by_level.iter().map(|s| s.layer.as_str()).collect();
        assert_eq!(
            names,
            ["Level 2", "Level 2-1", super::super::dxf::UNASSIGNED_LAYER]
        );

        let by_class = plan(
            &snapshot,
            &[],
            &options().with_layers(LayerPolicy::PerClass),
        )
        .expect("three boxes draw");
        let names: Vec<&str> = by_class.iter().map(|s| s.layer.as_str()).collect();
        assert_eq!(names, ["Wall", "Beam", "Wall"]);
    }

    /// A layer name is a DXF symbol name: no reserved punctuation, no control
    /// characters, never empty. A name that breaks the table breaks the file.
    #[test]
    fn a_layer_name_is_a_legal_symbol_name() {
        assert_eq!(symbol_name("Ground Floor", "x"), "Ground Floor");
        assert_eq!(symbol_name("Level<2>/A", "x"), "Level_2__A");
        assert_eq!(symbol_name("two\nlines", "x"), "two_lines");
        assert_eq!(symbol_name("   ", "x"), "x");
        assert_eq!(symbol_name("", "x"), "x");
        assert_eq!(symbol_name(&"n".repeat(400), "x").chars().count(), 255);
    }

    /// Site coordinates are one of §6's two shared answers to "where is this
    /// model": the plan is rigidly placed, so its area is unchanged and its
    /// corners land where the survey says. Without a georeference the export is
    /// refused rather than quietly handing over local metres as survey
    /// coordinates.
    #[test]
    fn site_coordinates_place_the_plan_without_deforming_it() {
        use crate::model::{MapConversion, ProjectedCrs};

        let mut snapshot = box_snapshot();
        let site = options().with_coordinates(PlanCoordinates::Site);
        assert_eq!(
            plan(&snapshot, &[], &site).err(),
            Some(ExportError::NotGeoreferenced)
        );

        snapshot.document.set_georef(Some(
            MapConversion::with_rotation(
                ProjectedCrs::from_epsg(25832),
                500_000.0,
                6_000_000.0,
                42.0,
                std::f64::consts::FRAC_PI_2,
                1.0,
            )
            .expect("a usable conversion"),
        ));

        let shapes = plan(&snapshot, &[], &site).expect("a georeferenced plan");
        let (vertices, _) = chain(&shapes[0]);
        assert!(
            (shoelace(vertices) - 16.0).abs() < 1.0e-6,
            "a rotation and a translation do not change an area"
        );
        // Model +X is grid north at this rotation, so the 4 m box runs from the
        // origin northwards and west.
        let corner = vertices
            .iter()
            .map(|v| v.point)
            .find(|p| (p.x - 500_000.0).abs() < 1.0e-6 && (p.y - 6_000_000.0).abs() < 1.0e-6);
        assert!(corner.is_some(), "the model origin is the survey point");
        assert!(vertices
            .iter()
            .all(|v| v.point.y >= 6_000_000.0 - 1.0e-6 && v.point.x <= 500_000.0 + 1.0e-6));
    }

    /// A drawn curve is the drafting tier's second source, and the only one that
    /// produces open linework — `model/curve.rs` is explicit that a curve is not
    /// an element, which is why it has a layer of its own.
    #[test]
    fn a_drawn_curve_is_drawn_and_a_vertical_one_is_not() {
        let mut snapshot = Snapshot::default();
        let tol = *snapshot.document.tolerance();
        snapshot.document.add_curve(
            DrawnCurve::polyline(vec![DVec3::ZERO, DVec3::new(3.0, 0.0, 0.0)], &tol)
                .expect("two points"),
        );
        snapshot.document.add_curve(
            DrawnCurve::closed_polyline(
                vec![DVec3::ZERO, DVec3::X, DVec3::new(1.0, 1.0, 0.0)],
                &tol,
            )
            .expect("a ring"),
        );
        snapshot.document.add_curve(
            DrawnCurve::polyline(vec![DVec3::ZERO, DVec3::Z * 4.0], &tol).expect("straight up"),
        );

        let shapes = plan(&snapshot, &[], &options()).expect("curves draw");
        assert_eq!(shapes.len(), 2, "the vertical one has no plan");
        assert!(shapes.iter().all(|s| s.layer == CURVE_LAYER));
        assert!(matches!(shapes[0].geometry, PlanGeometry::Segment { .. },));
        let (vertices, closed) = chain(&shapes[1]);
        assert!(closed);
        assert_eq!(vertices.len(), 3);
    }

    /// The same document draws the same shapes every time: the walk is arena
    /// order and nothing under it iterates a hash map. §4.3.1's property, which
    /// the writer above inherits and cannot restore if it is lost here.
    #[test]
    fn the_walk_is_deterministic() {
        let snapshot = box_snapshot();
        let once = plan(&snapshot, &[], &options()).expect("a plan");
        let twice = plan(&snapshot, &[], &options()).expect("a plan");
        let corners = |shapes: &[PlanShape]| -> Vec<(String, Vec<(f64, f64)>)> {
            shapes
                .iter()
                .map(|s| {
                    let points = match &s.geometry {
                        PlanGeometry::Chain { vertices, .. } => {
                            vertices.iter().map(|v| (v.point.x, v.point.y)).collect()
                        }
                        PlanGeometry::Segment { from, to } => {
                            vec![(from.x, from.y), (to.x, to.y)]
                        }
                        PlanGeometry::Circle { centre, radius } => {
                            vec![(centre.x, centre.y), (*radius, 0.0)]
                        }
                        PlanGeometry::Text { at, height, .. } => {
                            vec![(at.x, at.y), (*height, 0.0)]
                        }
                    };
                    (s.layer.clone(), points)
                })
                .collect()
        };
        assert_eq!(corners(&once), corners(&twice));
    }

    /// A bulge is `tan(sweep / 4)`, and a quadrant's is `tan(pi / 8)` — the
    /// number a reader multiplies back out to recover the arc. Signed by the
    /// direction of travel in plan, which is what keeps a curved boundary
    /// bulging outwards rather than biting into itself.
    #[test]
    fn a_bulge_encodes_its_arc_and_its_direction() {
        let quadrant = FRAC_PI_2;
        assert!((bulge_of(quadrant, true) - (quadrant / 4.0).tan()).abs() < 1.0e-15);
        assert!((bulge_of(quadrant, false) + (quadrant / 4.0).tan()).abs() < 1.0e-15);
        // A semicircle in one span would be a bulge of 1; the spans are cut at a
        // quadrant so that never happens.
        assert_eq!(quadrant_spans(quadrant), 1);
        assert_eq!(quadrant_spans(std::f64::consts::PI), 2);
        assert_eq!(quadrant_spans(TAU), 4);
        assert_eq!(quadrant_spans(0.1), 1);
    }

    // -- the third source: sections (`TOOL-152`) ------------------------------

    /// A section through a prism yields its profile polygon, on the section's
    /// own layer, drawn in the section's own frame — so the vertical cut of a
    /// 4 m box 3 m tall is a 4x3 rectangle, not the line XY would collapse it
    /// to.
    #[test]
    fn a_section_draws_the_cut_on_its_own_layer_in_its_own_frame() {
        let snapshot = box_snapshot();
        let tol = *snapshot.document.tolerance();
        let frame =
            CPlane::new(DVec3::new(0.0, 2.0, 0.0), DVec3::X, DVec3::Z, &tol).expect("a frame");
        let shapes = plan(&snapshot, &[("Section A", frame)], &options()).expect("a plan");
        // The footprint (one shape) plus the cut and its label.
        assert_eq!(shapes.len(), 3, "the plan, the section and its label");
        let cut = &shapes[1];
        assert_eq!(cut.layer, "Section A");
        let (vertices, closed) = chain(cut);
        assert!(closed);
        assert_eq!(vertices.len(), 4, "a rectangle");
        assert!(
            (shoelace(vertices) - 12.0).abs() < 1.0e-9,
            "4 m wide x 3 m tall is 12 m2 of cut; got {}",
            shoelace(vertices)
        );
    }

    /// The label (`TOOL-302`): a cut's linework carries a text naming the
    /// stored section it came from, on the same layer, in the same frame —
    /// the channel that makes the drawing issueable and gives the sheet row
    /// real content to position.
    #[test]
    fn a_sections_linework_carries_a_label_naming_the_section() {
        let snapshot = box_snapshot();
        let tol = *snapshot.document.tolerance();
        let frame =
            CPlane::new(DVec3::new(0.0, 2.0, 0.0), DVec3::X, DVec3::Z, &tol).expect("a frame");
        let shapes = plan(&snapshot, &[("Section A", frame)], &options()).expect("a plan");
        let label = shapes.last().expect("the label rides last");
        assert_eq!(label.layer, "Section A", "on the cut's own layer");
        let PlanGeometry::Text {
            at,
            height,
            content,
        } = &label.geometry
        else {
            panic!("the label is a text, not {:?}", "linework");
        };
        assert_eq!(content, "Section A", "the stored name, as-is");
        assert_eq!(*height, SECTION_LABEL_HEIGHT);
        // Beside the linework, never inside it: above and right of every
        // corner of the cut's bounding box.
        let (vertices, _) = chain(&shapes[1]);
        for vertex in vertices {
            assert!(
                at.x > vertex.point.x && at.y > vertex.point.y,
                "label at {at:?} collides with linework corner {:?}",
                vertex.point
            );
        }
    }

    /// Two same-named sections each label their own linework: the layers are
    /// de-duplicated (the test above) and the labels are not — each says the
    /// name the user stored, which is exactly what a sheet of two "Section A"
    /// drawings needs to say.
    #[test]
    fn two_same_named_sections_each_carry_their_own_label() {
        let snapshot = box_snapshot();
        let tol = *snapshot.document.tolerance();
        let first =
            CPlane::new(DVec3::new(0.0, 1.0, 0.0), DVec3::X, DVec3::Z, &tol).expect("a frame");
        let second =
            CPlane::new(DVec3::new(0.0, 3.0, 0.0), DVec3::X, DVec3::Z, &tol).expect("a frame");
        let shapes = plan(
            &snapshot,
            &[("Section A", first), ("Section A", second)],
            &options(),
        )
        .expect("a plan");
        let labels: Vec<(&str, &str)> = shapes
            .iter()
            .filter_map(|shape| match &shape.geometry {
                PlanGeometry::Text { content, .. } => {
                    Some((shape.layer.as_str(), content.as_str()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            labels,
            [("Section A", "Section A"), ("Section A-1", "Section A")],
            "each cut is labelled by its own stored name on its own layer"
        );
    }

    /// A section named only a control run carries no label — an MTEXT's own
    /// line-break escape is a control character, so a label that cannot be a
    /// single clean line is not written rather than written dirty. The layer
    /// falls back the way it always did; only the text needs a clean line.
    #[test]
    fn a_section_named_only_controls_carries_no_label() {
        let snapshot = box_snapshot();
        let tol = *snapshot.document.tolerance();
        let frame =
            CPlane::new(DVec3::new(0.0, 2.0, 0.0), DVec3::X, DVec3::Z, &tol).expect("a frame");
        let shapes = plan(&snapshot, &[("\t", frame)], &options()).expect("a plan");
        assert!(
            shapes
                .iter()
                .all(|s| !matches!(s.geometry, PlanGeometry::Text { .. })),
            "no single-line name, no label"
        );
    }

    /// A control character inside an otherwise usable name becomes a space —
    /// the rule the line-oriented exports already apply to element names — so
    /// the label stays a single clean line for the MTEXT it becomes.
    #[test]
    fn a_control_named_section_labels_its_cut_with_a_clean_line() {
        let snapshot = box_snapshot();
        let tol = *snapshot.document.tolerance();
        let frame =
            CPlane::new(DVec3::new(0.0, 2.0, 0.0), DVec3::X, DVec3::Z, &tol).expect("a frame");
        let shapes = plan(&snapshot, &[("A\ttwo", frame)], &options()).expect("a plan");
        let label = shapes.last().expect("a label");
        let PlanGeometry::Text { content, .. } = &label.geometry else {
            panic!("the label is a text");
        };
        assert_eq!(content, "A two", "a control character becomes a space");
    }

    /// A cut that produces no linework carries no label: there is nothing for
    /// it to sit beside, and a floating name is a drawing defect, not a note.
    #[test]
    fn a_section_that_misses_everything_carries_no_label() {
        let snapshot = box_snapshot();
        let tol = *snapshot.document.tolerance();
        let frame =
            CPlane::new(DVec3::new(0.0, 0.0, 30.0), DVec3::X, DVec3::Y, &tol).expect("a frame");
        let shapes = plan(&snapshot, &[("Section A", frame)], &options()).expect("a plan");
        assert!(
            shapes
                .iter()
                .all(|s| !matches!(s.geometry, PlanGeometry::Text { .. })),
            "no cut, no label"
        );
    }

    /// Two sections draw on two layers, and two sections sharing a name draw
    /// on two layers still — the de-duplication that keeps two levels apart
    /// keeps two cuts apart, or their linework would merge into one layer and
    /// the distinction the user made would be gone from the file.
    #[test]
    fn two_sections_never_merge_layers_even_when_the_names_match() {
        let snapshot = box_snapshot();
        let tol = *snapshot.document.tolerance();
        let first =
            CPlane::new(DVec3::new(0.0, 1.0, 0.0), DVec3::X, DVec3::Z, &tol).expect("a frame");
        let second =
            CPlane::new(DVec3::new(0.0, 3.0, 0.0), DVec3::X, DVec3::Z, &tol).expect("a frame");
        let shapes = plan(
            &snapshot,
            &[("Section A", first), ("Section A", second)],
            &options(),
        )
        .expect("a plan");
        // One cut chain and one label apiece, each pair on its own layer.
        let layers: Vec<&str> = shapes[1..].iter().map(|s| s.layer.as_str()).collect();
        assert_eq!(
            layers,
            ["Section A", "Section A", "Section A-1", "Section A-1"]
        );
    }

    /// A cut a solid refuses — here a heightfield-carrying Site, the
    /// `NonPlanarFace` case — refuses the export, naming the element, rather
    /// than dropping the loop from a drawing that would then look complete.
    #[test]
    fn a_section_refusal_names_the_element_and_writes_nothing() {
        use crate::kernel::topo::id::{NameRole, PersistentName};
        use crate::kernel::topo::{EdgeUse, Orientation, Surface};

        let mut snapshot = Snapshot::default();
        let tol = *snapshot.document.tolerance();
        // A minimal solid whose face is a heightfield: enough to reach the
        // carrier check, which runs before anything geometric — subtract's
        // own fixture pattern.
        let name = PersistentName::new(FeatureId::new(1), NameRole::Body);
        let grid = crate::kernel::topo::Heightfield::new(DVec3::ZERO, 1.0, 1.0, 2, 2, vec![0.0; 4])
            .expect("a grid");
        let a = snapshot.topology.add_vertex(DVec3::ZERO, name);
        let b = snapshot.topology.add_vertex(DVec3::X, name);
        let edge = snapshot
            .topology
            .add_edge(
                a,
                b,
                Curve::Line(crate::kernel::geom::Line3::new(DVec3::ZERO, DVec3::X)),
                name,
            )
            .expect("live vertices");
        let boundary = snapshot
            .topology
            .add_loop(vec![EdgeUse::new(edge, Orientation::Forward)])
            .expect("a live edge");
        let face = snapshot
            .topology
            .add_face(
                Surface::Heightfield(grid),
                Orientation::Forward,
                boundary,
                vec![],
                name,
            )
            .expect("a live loop");
        let shell = snapshot
            .topology
            .add_shell(vec![face])
            .expect("a live face");
        let solid = snapshot
            .topology
            .add_solid(shell, vec![], name)
            .expect("a live shell");
        let site = snapshot.document.add_element(ElementClass::Site);
        snapshot
            .document
            .element_mut(site)
            .expect("just added")
            .set_solid(Some(solid))
            .expect("authored");

        let frame = CPlane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &tol).expect("a frame");
        let result = plan(&snapshot, &[("Section A", frame)], &options());
        let error = match result {
            Ok(_) => panic!("a heightfield is not sectioned"),
            Err(error) => error,
        };
        assert!(
            matches!(
                error,
                ExportError::Section {
                    element,
                    source: crate::kernel::ops::section::SectionError::NonPlanarFace { .. },
                } if element == site
            ),
            "expected the Site's NonPlanarFace, got {error:?}"
        );
    }

    /// A section that misses every solid draws nothing and is not an error:
    /// the user asked for a drawing of nothing, and the empty layer is the
    /// honest answer.
    #[test]
    fn a_section_that_misses_is_empty_and_not_an_error() {
        let snapshot = box_snapshot();
        let tol = *snapshot.document.tolerance();
        let frame =
            CPlane::new(DVec3::new(0.0, 0.0, 30.0), DVec3::X, DVec3::Y, &tol).expect("a frame");
        let shapes = plan(&snapshot, &[("Section A", frame)], &options()).expect("a plan");
        assert_eq!(shapes.len(), 1, "only the footprint; the cut is empty");
    }
}
