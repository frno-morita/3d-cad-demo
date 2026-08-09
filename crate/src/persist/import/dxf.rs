//! ASCII DXF reading: the first importer. Task `F7`, PERSISTENCE.md §6.5.
//!
//! [`import_dxf`] parses the drafting ecosystem's exchange format into a
//! neutral [`DxfDrawing`] — the five entities §6.5's export half already names
//! (`LWPOLYLINE`/`POLYLINE`/`LINE`/`ARC`/`CIRCLE`), in f64 model space, in
//! metres — and [`DxfDrawing::footprints`] turns its closed boundaries into the
//! flat rings the drawing tools and [`extrude`](crate::kernel::ops::extrude)
//! consume. That split is deliberate (**D12**): the *drawing* is the neutral
//! parsed model, because §6.5 names underlay display — a DXF drawn as reference
//! linework — as the next consumer, and an underlay wants the arcs it was
//! drawn with, not the chords a profile needs.
//!
//! ## The posture: hostile input, refusals typed, nothing silent
//!
//! The bytes come from another program's writer via the user's disk, which is
//! the same trust level as the native loader's (§4.3.3): **no panic, no
//! unchecked index, no allocation on a declared count** — `LWPOLYLINE`'s group
//! `90` is compared against the vertices actually present, never reserved.
//! Beyond well-formedness, entities take one of three dispositions, and which
//! one is a rule, not a case-by-case call:
//!
//! - **The five §6.5 entities are parsed exactly.** Bulges stay bulges, arcs
//!   stay arcs ([`Arc`] is the kernel's own carrier), and OCS placement — the
//!   extrusion direction under group 210 — is resolved through
//!   [`CPlane::from_normal`], which implements the DXF arbitrary-axis
//!   algorithm with the DXF constant precisely so an imported entity lands
//!   where AutoCAD put it.
//! - **A curve the kernel cannot hold refuses the whole import, by name**
//!   (`SPLINE`, `ELLIPSE`, `HELIX`, the unbounded `RAY`/`XLINE`, and the
//!   curve-fit/spline-fit `POLYLINE` variants). This is the `F7` brief's own
//!   rule: linework is what a survey is traced against, so approximating it
//!   (chording a spline) or dropping it silently are both the missing-wall lie
//!   §6.1 forbids exporters — refusing with [`DxfImportError::UnsupportedCurve`]
//!   tells the user to flatten that entity in their CAD, which is actionable.
//! - **What is not linework is skipped and counted** — `TEXT`, `DIMENSION`,
//!   `HATCH`, `INSERT`, mesh `POLYLINE`s, paper-space entities, and any entity
//!   name this parser has never heard of (DXF is forward-extensible by design,
//!   and refusing every proxy entity a civil package writes would refuse every
//!   real survey). Skipped is not silent: every kind lands in
//!   [`DxfDrawing::skipped`] with a count and a first line, so the app hook can
//!   say "imported 12 boundaries; skipped 3 TEXT, 1 INSERT" instead of nothing.
//!
//! ## Units are honoured, not guessed
//!
//! `$INSUNITS` is read from the header and every coordinate is scaled to
//! metres at parse (invariant 5 puts axis and unit conversion at the foreign-
//! format boundary, which is here). A file declaring a unit this table does
//! not carry is refused rather than imported at 1:1 — a drawing that arrives a
//! thousand times too large is `1.6`'s 3.5 km wall again, made worse by
//! looking plausible at first zoom. A file declaring nothing is taken at 1:1
//! and says so: [`DxfDrawing::declared_unit`] is `None`, and the named room
//! (**D12**) is a caller-supplied override the day the chrome asks the user —
//! an additive parameter, because the declared unit is recorded rather than
//! consumed and discarded.
//!
//! ## What this module is not
//!
//! - **Not the app hook.** Nothing here opens a file, mints an element, or
//!   touches `History::push` — that follows `F2`'s surface as its own row (the
//!   `F7` brief's "must not").
//! - **Not a block expander.** `INSERT` references are recorded as skipped,
//!   not exploded: block expansion (nested inserts, per-insert OCS and scale,
//!   recursion guards against a self-inserting block) is its own design round,
//!   and §6.5 names footprint *polylines* as this importer's charter.
//! - **Not a stitcher.** Loose `LINE`s that visually close a rectangle are
//!   four segments, not a boundary; joining them needs a tolerance-banded
//!   graph walk that belongs beside the drawing tools when tracing demands it.
//!   The segments are all in [`DxfDrawing::entities`] for that day.
//!
//! ## Tracing a survey, end to end
//!
//! ```
//! use aurora::kernel::ops::extrude::{extrude, Profile};
//! use aurora::kernel::tess::ChordBudget;
//! use aurora::kernel::tol::Tolerance;
//! use aurora::kernel::topo::id::FeatureId;
//! use aurora::kernel::topo::Topology;
//! use aurora::persist::import_dxf;
//! use glam::DVec3;
//!
//! // A 4 m x 4 m closed boundary on layer "Walls", drawn in millimetres.
//! let dxf = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n\
//!            0\nSECTION\n2\nENTITIES\n\
//!            0\nLWPOLYLINE\n8\nWalls\n90\n4\n70\n1\n\
//!            10\n0\n20\n0\n10\n4000\n20\n0\n10\n4000\n20\n4000\n10\n0\n20\n4000\n\
//!            0\nENDSEC\n0\nEOF\n";
//!
//! let tol = Tolerance::default();
//! let drawing = import_dxf(dxf.as_bytes(), &tol).expect("a well-formed survey");
//! let footprints = drawing.footprints(&tol, ChordBudget::DEFAULT).expect("chordable");
//! assert_eq!(footprints.len(), 1);
//! assert_eq!(footprints[0].layer(), "Walls");
//!
//! // The ring is the shape the drawing tools and extrude consume (§6.5).
//! let mut topology = Topology::new();
//! let solid = extrude(
//!     &mut topology,
//!     &Profile::polygon(footprints[0].ring(), &[]),
//!     DVec3::Z * 3.0,
//!     FeatureId::new(1),
//!     &tol,
//! )
//! .expect("a traced footprint sweeps");
//! let volume = topology.solid_volume(solid).expect("a closed solid");
//! assert!((volume - 48.0).abs() < 1.0e-9, "4 m x 4 m x 3 m, in metres");
//! ```

use std::collections::BTreeMap;
use std::f64::consts::TAU;
use std::fmt;

use glam::{DVec2, DVec3};

use crate::cplane::CPlane;
use crate::kernel::geom::Arc;
use crate::kernel::tess::ChordBudget;
use crate::kernel::tol::Tolerance;

/// The drawing unit a DXF header declared, of the ones this importer converts.
///
/// The variants are the architectural subset of the `$INSUNITS` table with
/// *exact* metric factors. The exotic rest of the table (light years, parsecs,
/// gigametres…) is refused at parse rather than carried: a survey declared in
/// parsecs is a damaged file, not a unit preference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DxfUnit {
    /// `$INSUNITS` 1: 0.0254 m.
    Inches,
    /// `$INSUNITS` 2: 0.3048 m.
    Feet,
    /// `$INSUNITS` 4: 0.001 m.
    Millimetres,
    /// `$INSUNITS` 5: 0.01 m.
    Centimetres,
    /// `$INSUNITS` 6: the model's own unit (invariant 5).
    Metres,
    /// `$INSUNITS` 7: 1000 m.
    Kilometres,
    /// `$INSUNITS` 14: 0.1 m.
    Decimetres,
}

impl DxfUnit {
    /// Exact metres per one drawing unit.
    pub const fn metres_per_unit(self) -> f64 {
        match self {
            Self::Inches => 0.0254,
            Self::Feet => 0.3048,
            Self::Millimetres => 1.0e-3,
            Self::Centimetres => 1.0e-2,
            Self::Metres => 1.0,
            Self::Kilometres => 1.0e3,
            Self::Decimetres => 0.1,
        }
    }

    /// The unit an `$INSUNITS` code names: `None` for 0 (explicitly unitless),
    /// the variant for a code in the table, and a typed refusal otherwise —
    /// including codes the DXF spec defines and this importer will not scale by.
    fn from_code(code: i64, line: usize) -> Result<Option<Self>, DxfImportError> {
        match code {
            0 => Ok(None),
            1 => Ok(Some(Self::Inches)),
            2 => Ok(Some(Self::Feet)),
            4 => Ok(Some(Self::Millimetres)),
            5 => Ok(Some(Self::Centimetres)),
            6 => Ok(Some(Self::Metres)),
            7 => Ok(Some(Self::Kilometres)),
            14 => Ok(Some(Self::Decimetres)),
            _ => Err(DxfImportError::UnsupportedUnit { code, line }),
        }
    }
}

impl fmt::Display for DxfUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Inches => "inches",
            Self::Feet => "feet",
            Self::Millimetres => "millimetres",
            Self::Centimetres => "centimetres",
            Self::Metres => "metres",
            Self::Kilometres => "kilometres",
            Self::Decimetres => "decimetres",
        })
    }
}

/// A parsed DXF: the model-space linework, in metres, plus the record of what
/// was in the file and is deliberately not here.
///
/// Fields are private behind accessors so the additions the roadmap names —
/// a caller-supplied unit override, block definitions the day expansion is
/// designed — arrive without breaking a struct literal (**D12**).
#[derive(Clone, Debug, PartialEq)]
pub struct DxfDrawing {
    unit: Option<DxfUnit>,
    entities: Vec<DxfEntity>,
    skipped: Vec<SkippedEntities>,
}

impl DxfDrawing {
    /// What `$INSUNITS` declared: `None` when the header declared nothing (or
    /// declared 0, "unitless"), in which case the coordinates were taken at
    /// one drawing unit = one metre.
    ///
    /// Recorded so the app hook can *say so* — "this file names no unit;
    /// imported at 1:1" — instead of the user discovering it with a tape
    /// measure.
    pub const fn declared_unit(&self) -> Option<DxfUnit> {
        self.unit
    }

    /// The model-space linework, in file order, in metres.
    pub fn entities(&self) -> &[DxfEntity] {
        &self.entities
    }

    /// What the file carried that is not importable linework, counted by kind
    /// in order of first appearance.
    ///
    /// Not silent by design: a caller that shows nothing from this list is
    /// re-creating the omission this record exists to prevent.
    pub fn skipped(&self) -> &[SkippedEntities] {
        &self.skipped
    }

    /// True when the file parsed but held no importable linework at all.
    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    /// The closed boundaries of the drawing as flat rings — the profile shape
    /// [`Profile::polygon`](crate::kernel::ops::extrude::Profile::polygon)
    /// takes and the drawing tools trace.
    ///
    /// A footprint is a **plan** object, so the selection and the flattening
    /// follow the exporter's own plan rules (`export/plan.rs`): a boundary
    /// must be closed and must lie in a horizontal plane (its normal parallel
    /// to Z under `tol`), and its corners land at `z = 0` whatever elevation
    /// it was drawn at — the storey a traced outline belongs to is the level's
    /// business, not the survey's. A closed 3D polyline qualifies by its XY
    /// projection, which for a boundary drawn over terrain is exactly the
    /// outline a tracer wants. Open chains, single segments, arcs and tilted
    /// boundaries stay in [`DxfDrawing::entities`]; they are linework, just
    /// not footprints.
    ///
    /// Bulges and circles are **chorded here**, at `budget` — the same
    /// [`ChordBudget`] currency the tessellator and the Circle tool spend
    /// (D47), because a profile edge must be straight for
    /// [`extrude`](crate::kernel::ops::extrude::extrude) (D17) and a second
    /// chording rule invented here would disagree with the one on screen. The
    /// neutral entities keep the exact arcs; only the rings returned here are
    /// chorded. Corners closer than `tol` collapse, and a ring with fewer than
    /// three corners left is no boundary and is not returned.
    ///
    /// The one refusal is an arc no legal chord count can honour
    /// ([`ChordBudget::MAX_SEGMENTS`]); it names the layer, because "which
    /// boundary" is the question the user can act on.
    pub fn footprints(
        &self,
        tol: &Tolerance,
        budget: ChordBudget,
    ) -> Result<Vec<Footprint>, FootprintError> {
        let mut out = Vec::new();
        for entity in &self.entities {
            match entity.geometry() {
                DxfGeometry::Chain {
                    vertices,
                    closed: true,
                    normal,
                } if tol.parallel(*normal, DVec3::Z) => {
                    // Bulge signs are counter-clockwise about the chain's own
                    // normal; flattened into the XY plane they read about +Z,
                    // so a mirrored boundary's arcs flip sign to keep bowing
                    // the way AutoCAD drew them.
                    let flip = normal.z < 0.0;
                    let mut ring = Vec::new();
                    for (i, vertex) in vertices.iter().enumerate() {
                        ring.push(DVec3::new(vertex.point.x, vertex.point.y, 0.0));
                        if vertex.bulge != 0.0 {
                            let next = &vertices[(i + 1) % vertices.len()];
                            let bulge = if flip { -vertex.bulge } else { vertex.bulge };
                            chord_bulge_span(
                                &mut ring,
                                xy(vertex.point),
                                xy(next.point),
                                bulge,
                                budget,
                                entity.layer(),
                            )?;
                        }
                    }
                    push_ring(&mut out, entity.layer(), ring, tol);
                }
                DxfGeometry::Circle(arc) if tol.parallel(arc.normal(), DVec3::Z) => {
                    let count = budget.segments_for(TAU, arc.radius()).ok_or_else(|| {
                        FootprintError::Unchordable {
                            layer: entity.layer().to_string(),
                            radius: arc.radius(),
                        }
                    })?;
                    let mut ring = Vec::with_capacity(count);
                    for i in 0..count {
                        let angle = TAU * (i as f64) / (count as f64);
                        let p = arc.center()
                            + arc.x_axis() * (arc.radius() * angle.cos())
                            + arc.y_axis() * (arc.radius() * angle.sin());
                        ring.push(DVec3::new(p.x, p.y, 0.0));
                    }
                    push_ring(&mut out, entity.layer(), ring, tol);
                }
                _ => {}
            }
        }
        Ok(out)
    }
}

/// One piece of imported linework: where it was filed, and what it is.
#[derive(Clone, Debug, PartialEq)]
pub struct DxfEntity {
    layer: String,
    geometry: DxfGeometry,
}

impl DxfEntity {
    /// The layer the entity was drawn on — the survey's own classification,
    /// and the handle a tracing UI filters by. Layer `0` when the entity named
    /// none, which is DXF's own default.
    pub fn layer(&self) -> &str {
        &self.layer
    }

    /// The geometry, in model space, in metres.
    pub const fn geometry(&self) -> &DxfGeometry {
        &self.geometry
    }
}

/// Imported linework, in the kernel's own vocabulary where a carrier exists.
#[derive(Clone, Debug, PartialEq)]
pub enum DxfGeometry {
    /// A `LINE`: one straight span. DXF stores these in world coordinates
    /// directly, so no OCS was involved.
    Segment {
        /// Where it starts.
        from: DVec3,
        /// Where it ends.
        to: DVec3,
    },
    /// An `ARC`, exactly — the kernel's own carrier, placed in world space
    /// with angle zero along the OCS X axis, which is what DXF's angles are
    /// measured from.
    Arc(Arc),
    /// A `CIRCLE`: a full-turn [`Arc`], kept distinct because a circle is a
    /// *closed* boundary — a footprint candidate — and an arc is not.
    Circle(Arc),
    /// An `LWPOLYLINE` or 2D/3D `POLYLINE`: corners with per-span bulges.
    Chain {
        /// The corners, in world space, in metres. Consecutive duplicates
        /// (and, on a closed chain, a last corner repeating the first) are
        /// already collapsed.
        vertices: Vec<ChainVertex>,
        /// Whether the last corner connects back to the first.
        closed: bool,
        /// Unit normal of the plane the chain was drawn in — the OCS Z axis,
        /// which bulge signs are counter-clockwise about. `+Z` for a 3D
        /// polyline, which can carry no bulge.
        normal: DVec3,
    },
}

/// One corner of a chain, plus the curvature of the span it starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChainVertex {
    point: DVec3,
    bulge: f64,
}

impl ChainVertex {
    /// The corner, in world space, in metres.
    pub const fn point(&self) -> DVec3 {
        self.point
    }

    /// The bulge of the span from this corner to the next: `tan(sweep / 4)`,
    /// positive counter-clockwise about the chain's normal, `0` for straight —
    /// DXF's own arc-in-polyline encoding, kept exact.
    pub const fn bulge(&self) -> f64 {
        self.bulge
    }
}

/// A kind of entity the parser saw and did not import, with how often and
/// where it first appeared.
#[derive(Clone, Debug, PartialEq)]
pub struct SkippedEntities {
    kind: String,
    count: usize,
    first_line: usize,
}

impl SkippedEntities {
    /// What the file called it — the DXF entity name, suffixed
    /// `(paper space)` or `(mesh)` where that is the reason it was skipped.
    pub fn kind(&self) -> &str {
        &self.kind
    }

    /// How many of them there were.
    pub const fn count(&self) -> usize {
        self.count
    }

    /// The line of the first one, for a user who wants to look at it.
    pub const fn first_line(&self) -> usize {
        self.first_line
    }
}

/// One closed boundary of the drawing, flattened and chorded — see
/// [`DxfDrawing::footprints`].
#[derive(Clone, Debug, PartialEq)]
pub struct Footprint {
    layer: String,
    ring: Vec<DVec3>,
}

impl Footprint {
    /// The layer the boundary was drawn on.
    pub fn layer(&self) -> &str {
        &self.layer
    }

    /// The ring's corners at `z = 0`, in metres, the closing edge implied —
    /// exactly the convention
    /// [`Profile::polygon`](crate::kernel::ops::extrude::Profile::polygon)
    /// expects. At least three corners, no two consecutive coincident.
    pub fn ring(&self) -> &[DVec3] {
        &self.ring
    }
}

/// Why a DXF could not be imported.
///
/// Every variant that is about a *place* in the file carries the 1-based line
/// number of the group code it is about, because "the file is bad" is not
/// actionable and "line 4 812 is" is — the user has the same file open in the
/// CAD that wrote it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DxfImportError {
    /// The file is binary DXF, which this parser does not read. Saving as
    /// ASCII DXF from the same CAD produces the same drawing in the accepted
    /// encoding.
    BinaryDxf,
    /// The file ended without the `EOF` marker every DXF carries — the §9
    /// truncation case: what follows a truncation point is gone, and a file
    /// missing its tail may be missing anything.
    Truncated {
        /// The line the file ended on.
        line: usize,
    },
    /// A line where a group code belongs does not hold a non-negative integer
    /// in DXF's code range.
    MalformedGroupCode {
        /// The offending line.
        line: usize,
    },
    /// A group code on the file's last line, with no value line after it.
    ValueMissing {
        /// The line of the code.
        line: usize,
    },
    /// The top-level structure broke: a `SECTION` without a name, tags outside
    /// any section, nested sections, or a stray `ENDSEC`.
    MalformedSection {
        /// Where.
        line: usize,
    },
    /// A section opened and never reached its `ENDSEC`.
    UnclosedSection {
        /// The section's name.
        section: String,
        /// The line its `SECTION` tag is on.
        line: usize,
    },
    /// A value this importer consumes did not parse as the number its group
    /// code makes it.
    MalformedNumber {
        /// The group code whose value it is.
        code: u16,
        /// The line of the value.
        line: usize,
    },
    /// A numeric value parsed but is not finite — `NaN` and infinity name no
    /// coordinate, and a coordinate that overflows once scaled to metres is
    /// the same refusal (§9 lists NaN coordinates by name).
    NonFinite {
        /// The group code whose value it is.
        code: u16,
        /// The line of the value.
        line: usize,
    },
    /// An entity is missing a group it cannot be built without.
    MissingGroup {
        /// The entity kind.
        entity: &'static str,
        /// The absent group code.
        code: u16,
        /// The line the entity starts on.
        line: usize,
    },
    /// A group arrived where nothing can own it — a `20` before any `10`, a
    /// bulge before the first vertex.
    OrphanGroup {
        /// What was being parsed.
        entity: &'static str,
        /// The orphaned code.
        code: u16,
        /// Its line.
        line: usize,
    },
    /// `LWPOLYLINE` declared one vertex count and carried another. The
    /// declaration is never trusted with an allocation, but a file that
    /// disagrees with itself about how much geometry it holds is refused
    /// rather than second-guessed (§4.3.3).
    VertexCountMismatch {
        /// What group `90` declared.
        declared: i64,
        /// How many vertices were actually present.
        found: usize,
        /// The line the polyline starts on.
        line: usize,
    },
    /// A `POLYLINE` ran out of file or into the next entity without its
    /// `SEQEND`.
    UnterminatedPolyline {
        /// The line the polyline starts on.
        line: usize,
    },
    /// A `VERTEX` or `SEQEND` appeared with no `POLYLINE` open.
    StrayEntity {
        /// Which of the two it was.
        kind: String,
        /// Its line.
        line: usize,
    },
    /// A curve entity the kernel cannot hold — see the module header for why
    /// this refuses the import rather than being skipped or approximated.
    UnsupportedCurve {
        /// The entity name, with the variant in parentheses where one entity
        /// name covers several (`POLYLINE (spline-fit)`).
        kind: String,
        /// Its line.
        line: usize,
    },
    /// `$INSUNITS` names a unit outside the table this importer scales by.
    UnsupportedUnit {
        /// The declared code.
        code: i64,
        /// The line of the declaration.
        line: usize,
    },
    /// An entity is well-formed and geometrically nothing: a zero-radius
    /// circle, an arc of no sweep, a two-corner chain collapsed to a point, a
    /// chord-less span claiming curvature.
    DegenerateEntity {
        /// The entity kind.
        entity: &'static str,
        /// The line it starts on.
        line: usize,
    },
}

impl fmt::Display for DxfImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BinaryDxf => {
                f.write_str("this is a binary DXF; save it as ASCII DXF and import that instead")
            }
            Self::Truncated { line } => write!(
                f,
                "the file ends at line {line} without DXF's EOF marker, so it is truncated"
            ),
            Self::MalformedGroupCode { line } => write!(
                f,
                "line {line}: expected a DXF group code (an integer 0..=1071)"
            ),
            Self::ValueMissing { line } => write!(
                f,
                "the group code on line {line} is the last line of the file; its value is missing"
            ),
            Self::MalformedSection { line } => write!(
                f,
                "line {line}: broken section structure (expected SECTION with a name, ENDSEC, \
                 or EOF)"
            ),
            Self::UnclosedSection { section, line } => write!(
                f,
                "the {section} section opened on line {line} never reaches its ENDSEC"
            ),
            Self::MalformedNumber { code, line } => write!(
                f,
                "line {line}: the value of group {code} is not the number that group holds"
            ),
            Self::NonFinite { code, line } => write!(
                f,
                "line {line}: group {code} holds a value that is not finite, which names no \
                 coordinate"
            ),
            Self::MissingGroup { entity, code, line } => {
                write!(f, "the {entity} on line {line} is missing its group {code}")
            }
            Self::OrphanGroup { entity, code, line } => write!(
                f,
                "line {line}: group {code} has nothing to belong to in this {entity}"
            ),
            Self::VertexCountMismatch {
                declared,
                found,
                line,
            } => write!(
                f,
                "the LWPOLYLINE on line {line} declares {declared} vertices and carries {found}"
            ),
            Self::UnterminatedPolyline { line } => {
                write!(f, "the POLYLINE on line {line} never reaches its SEQEND")
            }
            Self::StrayEntity { kind, line } => write!(
                f,
                "line {line}: {kind} appears with no POLYLINE open to own it"
            ),
            Self::UnsupportedCurve { kind, line } => write!(
                f,
                "line {line}: {kind} is a curve this kernel cannot hold exactly; flatten or \
                 explode it in the CAD that drew it, then re-export"
            ),
            Self::UnsupportedUnit { code, line } => write!(
                f,
                "line {line}: $INSUNITS declares unit code {code}, which this importer does not \
                 convert to metres"
            ),
            Self::DegenerateEntity { entity, line } => write!(
                f,
                "the {entity} on line {line} is degenerate: it has no extent to import"
            ),
        }
    }
}

impl std::error::Error for DxfImportError {}

/// Why a parsed drawing's boundaries could not become footprints.
#[derive(Clone, Debug, PartialEq)]
pub enum FootprintError {
    /// An arc's chord count exceeds [`ChordBudget::MAX_SEGMENTS`], so no
    /// polygon within budget can stand in for it — the same refusal the
    /// tessellator makes, for the same reason: a coarser polygon would be a
    /// silent lie about the boundary.
    Unchordable {
        /// The layer of the boundary that refused, which is how a user finds
        /// it in the file.
        layer: String,
        /// The radius that could not be chorded.
        radius: f64,
    },
}

impl fmt::Display for FootprintError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unchordable { layer, radius } => write!(
                f,
                "a boundary on layer {layer} carries an arc of radius {radius} m, which no \
                 chord count within budget can honour"
            ),
        }
    }
}

impl std::error::Error for FootprintError {}

/// Parse `bytes` as an ASCII DXF into a [`DxfDrawing`].
///
/// `tol` is threaded to every kernel carrier built from the file (invariant
/// 4): it decides when an arc's frame is degenerate, never how the text is
/// read.
///
/// The bytes are decoded as UTF-8 with invalid sequences replaced, which
/// cannot corrupt geometry silently: coordinates are ASCII digits, so a
/// damaged byte inside a number becomes a replacement character and fails the
/// number parse as a typed refusal, while a legacy-codepage byte inside a
/// layer *name* — the one place such bytes legitimately occur — degrades to a
/// replacement character instead of refusing the whole survey. (The native
/// container refuses invalid UTF-8 outright, but its bytes are our own
/// writer's; a foreign format's are not.)
pub fn import_dxf(bytes: &[u8], tol: &Tolerance) -> Result<DxfDrawing, DxfImportError> {
    if bytes.starts_with(b"AutoCAD Binary DXF") {
        return Err(DxfImportError::BinaryDxf);
    }
    let text = String::from_utf8_lossy(bytes);
    let tags = read_tags(&text)?;

    // Structural pass: validate the section skeleton, find the declared unit,
    // and remember where the entity tags are. Interpreting entities waits
    // until the unit is known, so a file whose sections arrive in an
    // unconventional order still scales correctly.
    let mut unit = None;
    let mut entity_ranges: Vec<std::ops::Range<usize>> = Vec::new();
    walk_sections(&tags, &mut unit, &mut entity_ranges)?;

    let scale = unit.map_or(1.0, DxfUnit::metres_per_unit);
    let mut entities = Vec::new();
    let mut skips: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for range in entity_ranges {
        parse_entities(&tags[range], scale, tol, &mut entities, &mut skips)?;
    }

    let mut skipped: Vec<SkippedEntities> = skips
        .into_iter()
        .map(|(kind, (count, first_line))| SkippedEntities {
            kind,
            count,
            first_line,
        })
        .collect();
    skipped.sort_by_key(|s| s.first_line);

    Ok(DxfDrawing {
        unit,
        entities,
        skipped,
    })
}

/// One group-code/value pair, with the line its code is on.
struct Tag {
    code: u16,
    value: String,
    line: usize,
}

/// Tokenise the text into tags, stopping at the `EOF` marker.
///
/// Stopping is spec behaviour, not leniency: a DXF reader reads to `EOF` and
/// no further, so bytes after it are not part of the drawing. Comments (group
/// `999`) are dropped here, which is also where the exporter's own provenance
/// block goes when a file of ours comes back.
fn read_tags(text: &str) -> Result<Vec<Tag>, DxfImportError> {
    let mut tags = Vec::new();
    let mut lines = text.lines().enumerate();
    let mut last_line = 0;
    while let Some((index, raw)) = lines.next() {
        let line = index + 1;
        let code_text = if index == 0 {
            raw.strip_prefix('\u{feff}').unwrap_or(raw)
        } else {
            raw
        };
        let code: u16 = code_text
            .trim()
            .parse()
            .ok()
            .filter(|code| *code <= 1071)
            .ok_or(DxfImportError::MalformedGroupCode { line })?;
        let Some((value_index, value_raw)) = lines.next() else {
            return Err(DxfImportError::ValueMissing { line });
        };
        last_line = value_index + 1;
        if code == 999 {
            continue;
        }
        let value = value_raw.trim().to_string();
        let is_eof = code == 0 && value == "EOF";
        tags.push(Tag { code, value, line });
        if is_eof {
            return Ok(tags);
        }
    }
    // The tag stream ended without EOF. Where the walk would discover a
    // half-open section, a clean tag boundary would sail through, so the
    // truncation is named here, where it is certain.
    Err(DxfImportError::Truncated { line: last_line })
}

/// Validate the section skeleton and harvest what the passes after need.
fn walk_sections(
    tags: &[Tag],
    unit: &mut Option<DxfUnit>,
    entity_ranges: &mut Vec<std::ops::Range<usize>>,
) -> Result<(), DxfImportError> {
    let mut i = 0;
    while i < tags.len() {
        let tag = &tags[i];
        if tag.code != 0 {
            return Err(DxfImportError::MalformedSection { line: tag.line });
        }
        match tag.value.as_str() {
            "EOF" => return Ok(()),
            "SECTION" => {
                let name = tags
                    .get(i + 1)
                    .filter(|t| t.code == 2)
                    .ok_or(DxfImportError::MalformedSection { line: tag.line })?;
                let body_start = i + 2;
                let body_end = section_end(tags, body_start, &name.value, tag.line)?;
                match name.value.as_str() {
                    "HEADER" => scan_header(&tags[body_start..body_end], unit)?,
                    "ENTITIES" => entity_ranges.push(body_start..body_end),
                    _ => {}
                }
                i = body_end + 1; // step past the ENDSEC
            }
            _ => return Err(DxfImportError::MalformedSection { line: tag.line }),
        }
    }
    // read_tags only returns without an EOF tag when the text held none, and
    // that already refused — but a defensive refusal beats an unreachable!.
    Err(DxfImportError::Truncated {
        line: tags.last().map_or(0, |t| t.line),
    })
}

/// The index of the `ENDSEC` closing a section whose body starts at `start`.
///
/// Sections do not nest, so a `SECTION` before the `ENDSEC` is structural
/// damage, not depth.
fn section_end(
    tags: &[Tag],
    start: usize,
    section: &str,
    section_line: usize,
) -> Result<usize, DxfImportError> {
    let mut i = start;
    while i < tags.len() {
        let tag = &tags[i];
        if tag.code == 0 {
            match tag.value.as_str() {
                "ENDSEC" => return Ok(i),
                "SECTION" | "EOF" => break,
                _ => {}
            }
        }
        i += 1;
    }
    Err(DxfImportError::UnclosedSection {
        section: section.to_string(),
        line: section_line,
    })
}

/// Find `$INSUNITS` in the header's body. Later declarations overwrite
/// earlier ones, which is assignment semantics — the same answer AutoCAD
/// gives a header variable stated twice.
fn scan_header(body: &[Tag], unit: &mut Option<DxfUnit>) -> Result<(), DxfImportError> {
    let mut i = 0;
    while i < body.len() {
        let tag = &body[i];
        if tag.code == 9 && tag.value == "$INSUNITS" {
            let value =
                body.get(i + 1)
                    .filter(|t| t.code == 70)
                    .ok_or(DxfImportError::MissingGroup {
                        entity: "$INSUNITS header variable",
                        code: 70,
                        line: tag.line,
                    })?;
            let code: i64 = value
                .value
                .parse()
                .map_err(|_| DxfImportError::MalformedNumber {
                    code: 70,
                    line: value.line,
                })?;
            *unit = DxfUnit::from_code(code, value.line)?;
            i += 2;
        } else {
            i += 1;
        }
    }
    Ok(())
}

/// The five entity names parsed here, the curve entities refused by name, and
/// everything else skipped with a record — see the module header for the rule.
fn parse_entities(
    tags: &[Tag],
    scale: f64,
    tol: &Tolerance,
    entities: &mut Vec<DxfEntity>,
    skips: &mut BTreeMap<String, (usize, usize)>,
) -> Result<(), DxfImportError> {
    let mut i = 0;
    while i < tags.len() {
        let head = &tags[i];
        if head.code != 0 {
            return Err(DxfImportError::OrphanGroup {
                entity: "ENTITIES section",
                code: head.code,
                line: head.line,
            });
        }
        let run_end = entity_run_end(tags, i + 1);
        let kind = head.value.as_str();
        match kind {
            "LINE" | "CIRCLE" | "ARC" | "LWPOLYLINE" => {
                let entity_name: &'static str = match kind {
                    "LINE" => "LINE",
                    "CIRCLE" => "CIRCLE",
                    "ARC" => "ARC",
                    _ => "LWPOLYLINE",
                };
                let run = EntityTags {
                    entity: entity_name,
                    tags: &tags[i + 1..run_end],
                    line: head.line,
                    scale,
                };
                if run.opt_i64(67)? == Some(1) {
                    record_skip(skips, format!("{kind} (paper space)"), head.line);
                } else {
                    let geometry = match entity_name {
                        "LINE" => parse_line(&run)?,
                        "CIRCLE" => parse_circle(&run, tol)?,
                        "ARC" => parse_arc(&run, tol)?,
                        _ => parse_lwpolyline(&run)?,
                    };
                    entities.push(DxfEntity {
                        layer: run.layer(),
                        geometry,
                    });
                }
                i = run_end;
            }
            "POLYLINE" => {
                let run = EntityTags {
                    entity: "POLYLINE",
                    tags: &tags[i + 1..run_end],
                    line: head.line,
                    scale,
                };
                i = parse_polyline(tags, run_end, &run, entities, skips)?;
            }
            "VERTEX" | "SEQEND" => {
                return Err(DxfImportError::StrayEntity {
                    kind: kind.to_string(),
                    line: head.line,
                });
            }
            "SPLINE" | "ELLIPSE" | "HELIX" | "RAY" | "XLINE" => {
                return Err(DxfImportError::UnsupportedCurve {
                    kind: kind.to_string(),
                    line: head.line,
                });
            }
            _ => {
                record_skip(skips, kind.to_string(), head.line);
                i = run_end;
            }
        }
    }
    Ok(())
}

/// The index just past the last tag of the entity whose own groups start at
/// `start` — that is, the index of the next `0` tag or the section's end.
fn entity_run_end(tags: &[Tag], start: usize) -> usize {
    let mut i = start;
    while i < tags.len() && tags[i].code != 0 {
        i += 1;
    }
    i
}

/// Count one more skipped entity of `kind`.
fn record_skip(skips: &mut BTreeMap<String, (usize, usize)>, kind: String, line: usize) {
    let entry = skips.entry(kind).or_insert((0, line));
    entry.0 += 1;
}

/// One entity's own tags, with the accessors the parsers share.
///
/// Scalar groups follow assignment semantics — the last occurrence wins —
/// which is how AutoCAD's own reader treats a repeated group. The exception
/// is `LWPOLYLINE`'s vertex stream, where repetition *is* the data and the
/// walk is positional.
struct EntityTags<'a> {
    entity: &'static str,
    tags: &'a [Tag],
    /// The line of the entity's `0` tag, which is what refusals cite.
    line: usize,
    /// Metres per drawing unit, applied to every length read through
    /// [`EntityTags::opt_len`] and friends — never to angles or bulges.
    scale: f64,
}

impl EntityTags<'_> {
    /// The layer, defaulting to DXF's own layer `0`.
    fn layer(&self) -> String {
        self.tags
            .iter()
            .rev()
            .find(|t| t.code == 8)
            .map_or_else(|| "0".to_string(), |t| t.value.clone())
    }

    fn last(&self, code: u16) -> Option<&Tag> {
        self.tags.iter().rev().find(|t| t.code == code)
    }

    /// A raw (unscaled) finite double, if the group is present.
    fn opt_raw(&self, code: u16) -> Result<Option<f64>, DxfImportError> {
        let Some(tag) = self.last(code) else {
            return Ok(None);
        };
        let value: f64 = tag
            .value
            .parse()
            .map_err(|_| DxfImportError::MalformedNumber {
                code,
                line: tag.line,
            })?;
        if !value.is_finite() {
            return Err(DxfImportError::NonFinite {
                code,
                line: tag.line,
            });
        }
        Ok(Some(value))
    }

    /// A raw finite double the entity cannot be built without.
    fn req_raw(&self, code: u16) -> Result<f64, DxfImportError> {
        self.opt_raw(code)?.ok_or(DxfImportError::MissingGroup {
            entity: self.entity,
            code,
            line: self.line,
        })
    }

    /// A length in drawing units, scaled to metres — with the overflow a
    /// hostile magnitude times a kilometre scale produces refused, not stored.
    fn opt_len(&self, code: u16) -> Result<Option<f64>, DxfImportError> {
        let Some(raw) = self.opt_raw(code)? else {
            return Ok(None);
        };
        let scaled = raw * self.scale;
        if !scaled.is_finite() {
            let line = self.last(code).map_or(self.line, |t| t.line);
            return Err(DxfImportError::NonFinite { code, line });
        }
        Ok(Some(scaled))
    }

    /// A required length in metres.
    fn req_len(&self, code: u16) -> Result<f64, DxfImportError> {
        self.opt_len(code)?.ok_or(DxfImportError::MissingGroup {
            entity: self.entity,
            code,
            line: self.line,
        })
    }

    /// An integer group, if present.
    fn opt_i64(&self, code: u16) -> Result<Option<i64>, DxfImportError> {
        let Some(tag) = self.last(code) else {
            return Ok(None);
        };
        let value: i64 = tag
            .value
            .parse()
            .map_err(|_| DxfImportError::MalformedNumber {
                code,
                line: tag.line,
            })?;
        Ok(Some(value))
    }

    /// A point whose x is `base`, y is `base + 10`, z is `base + 20` — z
    /// defaulting to zero, because a 2D writer omits it and a 2D drawing's z
    /// *is* zero. Scaled to metres.
    fn point(&self, base: u16) -> Result<DVec3, DxfImportError> {
        Ok(DVec3::new(
            self.req_len(base)?,
            self.req_len(base + 10)?,
            self.opt_len(base + 20)?.unwrap_or(0.0),
        ))
    }

    /// The OCS frame under the entity's extrusion direction (group `210`),
    /// resolved by the arbitrary-axis algorithm. The default is world Z — no
    /// OCS at all — and a partial or unusable normal is refused rather than
    /// completed, because completing it places geometry by guesswork.
    fn ocs(&self) -> Result<CPlane, DxfImportError> {
        let (x, y, z) = (self.opt_raw(210)?, self.opt_raw(220)?, self.opt_raw(230)?);
        let normal = match (x, y, z) {
            (None, None, None) => DVec3::Z,
            (Some(x), Some(y), Some(z)) => DVec3::new(x, y, z),
            _ => {
                let missing = if x.is_none() {
                    210
                } else if y.is_none() {
                    220
                } else {
                    230
                };
                return Err(DxfImportError::MissingGroup {
                    entity: self.entity,
                    code: missing,
                    line: self.line,
                });
            }
        };
        CPlane::from_normal(DVec3::ZERO, normal).ok_or(DxfImportError::DegenerateEntity {
            entity: self.entity,
            line: self.line,
        })
    }

    /// This entity, refused as degenerate.
    const fn degenerate(&self) -> DxfImportError {
        DxfImportError::DegenerateEntity {
            entity: self.entity,
            line: self.line,
        }
    }
}

/// `LINE`: two world-space points. The one entity here whose coordinates DXF
/// stores in WCS directly, so its `210` (a thickness direction) is ignored.
fn parse_line(run: &EntityTags<'_>) -> Result<DxfGeometry, DxfImportError> {
    let from = run.point(10)?;
    let to = run.point(11)?;
    if from == to {
        return Err(run.degenerate());
    }
    Ok(DxfGeometry::Segment { from, to })
}

/// `CIRCLE`: an OCS centre and radius, landed in world space as a full-turn
/// kernel [`Arc`].
fn parse_circle(run: &EntityTags<'_>, tol: &Tolerance) -> Result<DxfGeometry, DxfImportError> {
    let frame = run.ocs()?;
    let centre = frame.to_world(run.point(10)?);
    let radius = run.req_len(40)?;
    if radius <= 0.0 {
        return Err(run.degenerate());
    }
    let arc = Arc::circle(centre, radius, frame.x_axis(), frame.z_axis(), tol)
        .ok_or_else(|| run.degenerate())?;
    Ok(DxfGeometry::Circle(arc))
}

/// `ARC`: a `CIRCLE` plus start/end angles in degrees, counter-clockwise about
/// the OCS normal from the OCS X axis — which is exactly the frame
/// [`Arc::new`] takes, so the angles pass through with nothing invented.
fn parse_arc(run: &EntityTags<'_>, tol: &Tolerance) -> Result<DxfGeometry, DxfImportError> {
    let frame = run.ocs()?;
    let centre = frame.to_world(run.point(10)?);
    let radius = run.req_len(40)?;
    if radius <= 0.0 {
        return Err(run.degenerate());
    }
    let start_deg = run.req_raw(50)?;
    let end_deg = run.req_raw(51)?;
    // The angles are positions on the circle, so their difference is taken
    // modulo a full turn; 0..360 (how AutoCAD writes a full arc) comes out as
    // a whole circle, while equal angles are no arc at all.
    let sweep_deg = (end_deg - start_deg).rem_euclid(360.0);
    let sweep = if sweep_deg == 0.0 {
        if start_deg == end_deg {
            return Err(run.degenerate());
        }
        TAU
    } else {
        sweep_deg.to_radians()
    };
    let start = start_deg.to_radians().rem_euclid(TAU);
    let arc = Arc::new(
        centre,
        radius,
        frame.x_axis(),
        frame.z_axis(),
        (start, start + sweep),
        tol,
    )
    .ok_or_else(|| run.degenerate())?;
    Ok(DxfGeometry::Arc(arc))
}

/// `LWPOLYLINE`: a vertex stream of `10`/`20` pairs with optional per-vertex
/// bulges, at one OCS elevation.
fn parse_lwpolyline(run: &EntityTags<'_>) -> Result<DxfGeometry, DxfImportError> {
    let flags = run.opt_i64(70)?.unwrap_or(0);
    let closed = flags & 1 != 0;
    let declared = run.opt_i64(90)?.ok_or(DxfImportError::MissingGroup {
        entity: run.entity,
        code: 90,
        line: run.line,
    })?;
    let elevation = run.opt_len(38)?.unwrap_or(0.0);
    let frame = run.ocs()?;

    // The vertex stream is positional, so this is the one walk that reads the
    // tags in order instead of by group: a `10` opens a vertex, its `20`
    // completes it, a `42` curves the span it starts.
    let mut raw: Vec<(f64, Option<f64>, f64, usize)> = Vec::new();
    for tag in run.tags {
        match tag.code {
            10 | 20 | 42 => {
                let value: f64 =
                    tag.value
                        .parse()
                        .map_err(|_| DxfImportError::MalformedNumber {
                            code: tag.code,
                            line: tag.line,
                        })?;
                let scaled = if tag.code == 42 {
                    value
                } else {
                    value * run.scale
                };
                if !scaled.is_finite() {
                    return Err(DxfImportError::NonFinite {
                        code: tag.code,
                        line: tag.line,
                    });
                }
                match tag.code {
                    10 => {
                        if let Some((_, None, _, opened)) = raw.last() {
                            return Err(DxfImportError::MissingGroup {
                                entity: run.entity,
                                code: 20,
                                line: *opened,
                            });
                        }
                        raw.push((scaled, None, 0.0, tag.line));
                    }
                    20 => match raw.last_mut() {
                        Some(vertex) => vertex.1 = Some(scaled),
                        None => {
                            return Err(DxfImportError::OrphanGroup {
                                entity: run.entity,
                                code: 20,
                                line: tag.line,
                            });
                        }
                    },
                    _ => match raw.last_mut() {
                        Some(vertex) => vertex.2 = scaled,
                        None => {
                            return Err(DxfImportError::OrphanGroup {
                                entity: run.entity,
                                code: 42,
                                line: tag.line,
                            });
                        }
                    },
                }
            }
            _ => {}
        }
    }

    let mut vertices = Vec::with_capacity(raw.len());
    for (x, y, bulge, opened) in raw {
        let y = y.ok_or(DxfImportError::MissingGroup {
            entity: run.entity,
            code: 20,
            line: opened,
        })?;
        vertices.push(ChainVertex {
            point: frame.to_world(DVec3::new(x, y, elevation)),
            bulge,
        });
    }
    if declared != vertices.len() as i64 {
        return Err(DxfImportError::VertexCountMismatch {
            declared,
            found: vertices.len(),
            line: run.line,
        });
    }
    finish_chain(vertices, closed, frame.z_axis(), run)
}

/// Old-style `POLYLINE`, with its `VERTEX` children and `SEQEND` terminator.
/// Returns the index just past the `SEQEND`'s run.
///
/// Consumes the whole family before classifying, because a skipped mesh still
/// owns its vertices — leaving them in the stream would refuse them as
/// strays.
fn parse_polyline(
    tags: &[Tag],
    header_end: usize,
    run: &EntityTags<'_>,
    entities: &mut Vec<DxfEntity>,
    skips: &mut BTreeMap<String, (usize, usize)>,
) -> Result<usize, DxfImportError> {
    let flags = run.opt_i64(70)?.unwrap_or(0);
    if flags & 2 != 0 {
        return Err(DxfImportError::UnsupportedCurve {
            kind: "POLYLINE (curve-fit)".to_string(),
            line: run.line,
        });
    }
    if flags & 4 != 0 {
        return Err(DxfImportError::UnsupportedCurve {
            kind: "POLYLINE (spline-fit)".to_string(),
            line: run.line,
        });
    }
    let is_mesh = flags & (16 | 64) != 0;
    let is_3d = flags & 8 != 0;
    let keep = !is_mesh && run.opt_i64(67)? != Some(1);

    // For a 2D polyline the elevation rides in the header's own group 30
    // (its 10/20 are zero by spec); a 3D polyline's vertices are world-space
    // already and carry their own z.
    let elevation = run.opt_len(30)?.unwrap_or(0.0);
    let frame = run.ocs()?;

    let mut vertices: Vec<ChainVertex> = Vec::new();
    let mut i = header_end;
    loop {
        let Some(head) = tags.get(i) else {
            return Err(DxfImportError::UnterminatedPolyline { line: run.line });
        };
        // Only 0-tags can appear here: entity_run_end consumed to the next 0.
        let child_end = entity_run_end(tags, i + 1);
        match head.value.as_str() {
            "SEQEND" => {
                i = child_end;
                break;
            }
            "VERTEX" => {
                if keep {
                    let vertex = EntityTags {
                        entity: "VERTEX",
                        tags: &tags[i + 1..child_end],
                        line: head.line,
                        scale: run.scale,
                    };
                    let local = vertex.point(10)?;
                    let bulge = vertex.opt_raw(42)?.unwrap_or(0.0);
                    let (point, bulge) = if is_3d {
                        if bulge != 0.0 {
                            return Err(DxfImportError::UnsupportedCurve {
                                kind: "POLYLINE (3D with bulge)".to_string(),
                                line: head.line,
                            });
                        }
                        (local, 0.0)
                    } else {
                        (
                            frame.to_world(DVec3::new(local.x, local.y, elevation)),
                            bulge,
                        )
                    };
                    vertices.push(ChainVertex { point, bulge });
                }
                i = child_end;
            }
            _ => return Err(DxfImportError::UnterminatedPolyline { line: run.line }),
        }
    }

    if !keep {
        let kind = if is_mesh {
            "POLYLINE (mesh)"
        } else {
            "POLYLINE (paper space)"
        };
        record_skip(skips, kind.to_string(), run.line);
        return Ok(i);
    }

    let closed = flags & 1 != 0;
    let normal = if is_3d { DVec3::Z } else { frame.z_axis() };
    let geometry = finish_chain(vertices, closed, normal, run)?;
    entities.push(DxfEntity {
        layer: run.layer(),
        geometry,
    });
    Ok(i)
}

/// Collapse representation artefacts and refuse what is left degenerate.
///
/// Exactly coincident consecutive corners are one corner written twice — the
/// classic being a closed boundary whose writer repeated the first point at
/// the end *and* set the closed flag — and collapsing them loses nothing.
/// A span of zero chord that claims curvature is different: a bulge with no
/// chord describes no arc, and is refused rather than dropped. Sub-tolerance
/// (but not equal) corners are kept — the neutral model does not owe the
/// kernel's tolerance an opinion, and the footprint pass cleans rings under
/// its own `tol` where profile semantics demand it.
fn finish_chain(
    parsed: Vec<ChainVertex>,
    closed: bool,
    normal: DVec3,
    run: &EntityTags<'_>,
) -> Result<DxfGeometry, DxfImportError> {
    let mut vertices: Vec<ChainVertex> = Vec::with_capacity(parsed.len());
    for vertex in parsed {
        if let Some(last) = vertices.last_mut() {
            if last.point == vertex.point {
                if last.bulge != 0.0 {
                    return Err(run.degenerate());
                }
                // The dropped null span's corner keeps the survivor's bulge,
                // so the arc that *starts* at this point is preserved.
                last.bulge = vertex.bulge;
                continue;
            }
        }
        vertices.push(vertex);
    }
    if closed {
        while vertices.len() >= 2 && vertices[vertices.len() - 1].point == vertices[0].point {
            if vertices[vertices.len() - 1].bulge != 0.0 {
                return Err(run.degenerate());
            }
            vertices.pop();
        }
    }
    if vertices.len() < 2 {
        return Err(run.degenerate());
    }
    Ok(DxfGeometry::Chain {
        vertices,
        closed,
        normal,
    })
}

/// The XY shadow of a model point.
fn xy(p: DVec3) -> DVec2 {
    DVec2::new(p.x, p.y)
}

/// Chord one bulged span into `ring` (intermediate points only — the corners
/// are the chain's own), in the XY plane, bulge counter-clockwise about +Z.
///
/// The reconstruction is DXF's own: `bulge = tan(sweep / 4)`, so
/// `sweep = 4 atan(bulge)`, the radius follows from the chord, and the centre
/// sits on the chord's left normal at the signed apothem. The chord count is
/// the shared budget's answer for that sweep and radius — the same number the
/// tessellator would spend on the same arc (D47).
fn chord_bulge_span(
    ring: &mut Vec<DVec3>,
    a: DVec2,
    b: DVec2,
    bulge: f64,
    budget: ChordBudget,
    layer: &str,
) -> Result<(), FootprintError> {
    let chord = b - a;
    let chord_len = chord.length();
    let sweep = 4.0 * bulge.atan();
    let radius = chord_len * (1.0 + bulge * bulge) / (4.0 * bulge.abs());
    let unchordable = || FootprintError::Unchordable {
        layer: layer.to_string(),
        radius,
    };
    if !radius.is_finite() || chord_len <= 0.0 {
        return Err(unchordable());
    }
    let count = budget
        .segments_for(sweep.abs(), radius)
        .ok_or_else(unchordable)?;
    // Left normal of travel; the signed apothem puts the centre on the
    // correct side for either bow direction.
    let left = DVec2::new(-chord.y, chord.x) / chord_len;
    let apothem = chord_len * (1.0 - bulge * bulge) / (4.0 * bulge);
    let centre = (a + b) * 0.5 + left * apothem;
    let start = (a - centre).to_angle();
    for i in 1..count {
        let angle = start + sweep * (i as f64) / (count as f64);
        let p = centre + DVec2::from_angle(angle) * radius;
        ring.push(DVec3::new(p.x, p.y, 0.0));
    }
    Ok(())
}

/// Keep `ring` as a footprint if three corners survive `tol`-cleanup.
///
/// The collapse is a single linear pass plus a wrap check rather than a
/// fixed-point loop: tolerant comparison is not transitive (invariant 4), so
/// "collapse until stable" has no canonical answer anyway, and a hostile
/// chain of a million sub-tolerance steps must not buy a quadratic walk.
fn push_ring(out: &mut Vec<Footprint>, layer: &str, ring: Vec<DVec3>, tol: &Tolerance) {
    let mut cleaned: Vec<DVec3> = Vec::with_capacity(ring.len());
    for corner in ring {
        if cleaned
            .last()
            .is_some_and(|last| tol.same_point(*last, corner))
        {
            continue;
        }
        cleaned.push(corner);
    }
    while cleaned.len() >= 2
        && tol.same_point(cleaned[0], *cleaned.last().expect("len checked above"))
    {
        cleaned.pop();
    }
    if cleaned.len() >= 3 {
        out.push(Footprint {
            layer: layer.to_string(),
            ring: cleaned,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::history::Snapshot;
    use crate::kernel::ops::extrude::{extrude, Profile};
    use crate::kernel::topo::id::FeatureId;
    use crate::model::ElementClass;
    use crate::persist::{export_dxf, DxfOptions};
    use std::f64::consts::PI;

    /// A DXF holding exactly `body` as its entities section.
    fn dxf_of(body: &str) -> String {
        format!("0\nSECTION\n2\nENTITIES\n{body}0\nENDSEC\n0\nEOF\n")
    }

    fn parse_ok(text: &str) -> DxfDrawing {
        import_dxf(text.as_bytes(), &Tolerance::default()).expect("a well-formed DXF")
    }

    fn footprints_of(drawing: &DxfDrawing) -> Vec<Footprint> {
        drawing
            .footprints(&Tolerance::default(), ChordBudget::DEFAULT)
            .expect("chordable")
    }

    /// Signed area of a flat ring, positive counter-clockwise.
    fn shoelace(ring: &[DVec3]) -> f64 {
        let mut total = 0.0;
        for i in 0..ring.len() {
            let a = ring[i];
            let b = ring[(i + 1) % ring.len()];
            total += a.x * b.y - b.x * a.y;
        }
        total / 2.0
    }

    /// The invariant that ties `F7` to `F5`: a plan our own exporter writes
    /// comes back through the importer as the same boundary — same corner
    /// count, same area, same layer — with the provenance comments, tables
    /// and dictionaries of a full R2000 file walked over on the way.
    #[test]
    fn our_own_export_round_trips_to_the_same_footprint() {
        let mut snapshot = Snapshot::default();
        let square = [
            DVec3::ZERO,
            DVec3::new(4.0, 0.0, 0.0),
            DVec3::new(4.0, 4.0, 0.0),
            DVec3::new(0.0, 4.0, 0.0),
        ];
        let tol = *snapshot.document.tolerance();
        let solid = extrude(
            &mut snapshot.topology,
            &Profile::polygon(&square, &[]),
            DVec3::Z * 3.0,
            FeatureId::new(1),
            &tol,
        )
        .expect("a closed square sweeps");
        let wall = snapshot.document.add_element(ElementClass::Wall);
        snapshot
            .document
            .element_mut(wall)
            .expect("just added")
            .set_solid(Some(solid))
            .expect("authored");

        let text = export_dxf(&snapshot, &DxfOptions::default()).expect("a plan");
        let drawing = parse_ok(&text);
        assert_eq!(drawing.declared_unit(), Some(DxfUnit::Metres));
        assert!(drawing.skipped().is_empty(), "{:?}", drawing.skipped());

        let footprints = footprints_of(&drawing);
        assert_eq!(footprints.len(), 1);
        assert_eq!(footprints[0].layer(), "Unassigned");
        assert_eq!(footprints[0].ring().len(), 4);
        assert!(
            (shoelace(footprints[0].ring()).abs() - 16.0).abs() < 1.0e-9,
            "measured {}",
            shoelace(footprints[0].ring())
        );
    }

    /// A `CIRCLE` survives exactly in the neutral model, and its footprint is
    /// the budget's inscribed polygon: the same chord count the tessellator
    /// would spend, under-measuring by less than perimeter times sagitta.
    #[test]
    fn a_circle_is_exact_and_its_footprint_is_the_budgets_polygon() {
        let text = dxf_of("0\nCIRCLE\n8\nTanks\n10\n2\n20\n3\n30\n0\n40\n1.5\n");
        let drawing = parse_ok(&text);
        assert_eq!(drawing.entities().len(), 1);
        let DxfGeometry::Circle(arc) = drawing.entities()[0].geometry() else {
            panic!("a CIRCLE parses as a circle: {:?}", drawing.entities()[0]);
        };
        assert_eq!(arc.center(), DVec3::new(2.0, 3.0, 0.0));
        assert_eq!(arc.radius(), 1.5);
        assert!((arc.sweep() - TAU).abs() < 1.0e-12);

        let footprints = footprints_of(&drawing);
        assert_eq!(footprints.len(), 1);
        assert_eq!(footprints[0].layer(), "Tanks");
        let expected = ChordBudget::DEFAULT
            .segments_for(TAU, 1.5)
            .expect("a 1.5 m circle is chordable");
        assert_eq!(footprints[0].ring().len(), expected);

        let area = shoelace(footprints[0].ring()).abs();
        let truth = PI * 1.5 * 1.5;
        let slack = TAU * 1.5 * ChordBudget::DEFAULT.sagitta();
        assert!(
            area < truth && truth - area < slack,
            "inscribed {area} against {truth}, slack {slack}"
        );
    }

    /// A bulge is DXF's arc-in-polyline encoding, and the footprint pass must
    /// reconstruct the arc it encodes: a closed chain of one diameter and one
    /// bulge-1 span is a half-disc, to within the chord budget.
    #[test]
    fn a_bulge_reconstructs_the_arc_it_encodes() {
        let text = dxf_of("0\nLWPOLYLINE\n90\n2\n70\n1\n10\n-2\n20\n0\n42\n1\n10\n2\n20\n0\n");
        let drawing = parse_ok(&text);
        let DxfGeometry::Chain {
            vertices, closed, ..
        } = drawing.entities()[0].geometry()
        else {
            panic!("an LWPOLYLINE parses as a chain");
        };
        assert!(*closed);
        assert_eq!(vertices.len(), 2);
        assert_eq!(vertices[0].bulge(), 1.0, "the bulge is kept exact");

        let footprints = footprints_of(&drawing);
        assert_eq!(footprints.len(), 1);
        let area = shoelace(footprints[0].ring()).abs();
        let truth = PI * 2.0 * 2.0 / 2.0;
        let slack = PI * 2.0 * ChordBudget::DEFAULT.sagitta();
        assert!(
            area < truth && truth - area < slack,
            "half-disc measured {area} against {truth}, slack {slack}"
        );
    }

    /// The arbitrary-axis algorithm, exercised on the one OCS every real 2D
    /// file uses: a mirrored drawing (extrusion 0,0,-1) lands at (-x, y) with
    /// its area intact, which is where AutoCAD puts it.
    #[test]
    fn a_mirrored_ocs_lands_where_autocad_puts_it() {
        let text = dxf_of(
            "0\nLWPOLYLINE\n90\n4\n70\n1\n210\n0\n220\n0\n230\n-1\n\
             10\n0\n20\n0\n10\n4\n20\n0\n10\n4\n20\n4\n10\n0\n20\n4\n",
        );
        let drawing = parse_ok(&text);
        let DxfGeometry::Chain {
            vertices, normal, ..
        } = drawing.entities()[0].geometry()
        else {
            panic!("a chain");
        };
        assert_eq!(*normal, DVec3::NEG_Z);
        let corners: Vec<DVec3> = vertices.iter().map(ChainVertex::point).collect();
        assert_eq!(corners[1], DVec3::new(-4.0, 0.0, 0.0), "x negates");
        assert_eq!(corners[2], DVec3::new(-4.0, 4.0, 0.0), "y survives");

        let footprints = footprints_of(&drawing);
        assert_eq!(footprints.len(), 1);
        assert!((shoelace(footprints[0].ring()).abs() - 16.0).abs() < 1.0e-9);
    }

    /// A mirrored bulge still bows the way it was drawn: the same half-disc,
    /// authored in a mirrored OCS, keeps its half-disc area rather than
    /// folding into a lens or a sliver.
    #[test]
    fn a_mirrored_bulge_bows_the_drawn_way() {
        let text = dxf_of(
            "0\nLWPOLYLINE\n90\n2\n70\n1\n210\n0\n220\n0\n230\n-1\n\
             10\n-2\n20\n0\n42\n1\n10\n2\n20\n0\n",
        );
        let footprints = footprints_of(&parse_ok(&text));
        assert_eq!(footprints.len(), 1);
        let area = shoelace(footprints[0].ring()).abs();
        let truth = PI * 2.0 * 2.0 / 2.0;
        assert!(
            (truth - area).abs() < PI * 2.0 * ChordBudget::DEFAULT.sagitta(),
            "mirrored half-disc measured {area} against {truth}"
        );
    }

    /// `$INSUNITS` scales to metres at the boundary (invariant 5): the same
    /// square in millimetres, and a segment in feet with the exact factor.
    #[test]
    fn declared_units_scale_to_metres() {
        let text = format!(
            "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n{}",
            dxf_of("0\nLWPOLYLINE\n90\n4\n70\n1\n10\n0\n20\n0\n10\n4000\n20\n0\n10\n4000\n20\n4000\n10\n0\n20\n4000\n")
        );
        let drawing = parse_ok(&text);
        assert_eq!(drawing.declared_unit(), Some(DxfUnit::Millimetres));
        let footprints = footprints_of(&drawing);
        assert!((shoelace(footprints[0].ring()).abs() - 16.0).abs() < 1.0e-9);

        let feet = format!(
            "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n2\n0\nENDSEC\n{}",
            dxf_of("0\nLINE\n10\n0\n20\n0\n11\n10\n21\n0\n")
        );
        let drawing = parse_ok(&feet);
        assert_eq!(drawing.declared_unit(), Some(DxfUnit::Feet));
        let DxfGeometry::Segment { to, .. } = drawing.entities()[0].geometry() else {
            panic!("a LINE parses as a segment");
        };
        assert_eq!(to.x, 10.0 * DxfUnit::Feet.metres_per_unit());

        // No header at all: taken at 1:1 and *recorded* as undeclared.
        let bare = dxf_of("0\nLINE\n10\n0\n20\n0\n11\n10\n21\n0\n");
        assert_eq!(parse_ok(&bare).declared_unit(), None);

        // A unit outside the table is refused, not imported at 1:1 — light
        // years (code 19) name a scale, just not one a survey means.
        let alien = format!(
            "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n19\n0\nENDSEC\n{}",
            dxf_of("")
        );
        assert_eq!(
            import_dxf(alien.as_bytes(), &Tolerance::default()),
            Err(DxfImportError::UnsupportedUnit { code: 19, line: 7 })
        );
    }

    /// An `ARC` passes its frame and angles through exactly: DXF measures
    /// degrees counter-clockwise from the OCS X axis, which is the kernel
    /// arc's own parameterisation.
    #[test]
    fn an_arc_is_exact_in_the_kernels_own_carrier() {
        use crate::kernel::geotrait::ParametricCurve as _;

        let text = dxf_of("0\nARC\n10\n1\n20\n2\n30\n0\n40\n2\n50\n0\n51\n90\n");
        let drawing = parse_ok(&text);
        let DxfGeometry::Arc(arc) = drawing.entities()[0].geometry() else {
            panic!("an ARC parses as an arc");
        };
        assert_eq!(arc.center(), DVec3::new(1.0, 2.0, 0.0));
        assert_eq!(arc.radius(), 2.0);
        assert!((arc.sweep() - PI / 2.0).abs() < 1.0e-12);
        assert_eq!(arc.x_axis(), DVec3::X, "angle zero is the OCS X axis");
        assert_eq!(arc.subs(0.0), DVec3::new(3.0, 2.0, 0.0));

        // 0..360 is how AutoCAD writes a whole turn as an ARC.
        let full = dxf_of("0\nARC\n10\n0\n20\n0\n40\n1\n50\n0\n51\n360\n");
        let DxfGeometry::Arc(arc) = parse_ok(&full).entities()[0].geometry().clone() else {
            panic!("an ARC");
        };
        assert!((arc.sweep() - TAU).abs() < 1.0e-12);

        // An arc is open linework, so it is never a footprint.
        assert!(footprints_of(&parse_ok(&text)).is_empty());
    }

    /// Elevation rides into the neutral model and is flattened out of the
    /// footprint: a boundary drawn at +2.5 m is still a plan boundary, and
    /// which storey it belongs to is the level's business, not the file's.
    #[test]
    fn elevation_is_kept_neutral_and_flattened_in_the_footprint() {
        let text = dxf_of(
            "0\nLWPOLYLINE\n90\n3\n70\n1\n38\n2.5\n\
             10\n0\n20\n0\n10\n1\n20\n0\n10\n0\n20\n1\n",
        );
        let drawing = parse_ok(&text);
        let DxfGeometry::Chain { vertices, .. } = drawing.entities()[0].geometry() else {
            panic!("a chain");
        };
        assert!(vertices.iter().all(|v| v.point().z == 2.5));
        let footprints = footprints_of(&drawing);
        assert!(footprints[0].ring().iter().all(|p| p.z == 0.0));
    }

    /// What a footprint is not: open chains, lone arcs and tilted boundaries
    /// stay in the drawing — they are linework — and produce no ring.
    #[test]
    fn open_arc_and_tilted_linework_is_kept_but_is_no_footprint() {
        let text = dxf_of(
            // An open L of three corners, a half-turn arc, and a tilted ring.
            "0\nLWPOLYLINE\n90\n3\n70\n0\n10\n0\n20\n0\n10\n4\n20\n0\n10\n4\n20\n4\n\
             0\nARC\n10\n0\n20\n0\n40\n2\n50\n0\n51\n180\n\
             0\nLWPOLYLINE\n90\n3\n70\n1\n210\n1\n220\n0\n230\n1\n\
             10\n0\n20\n0\n10\n1\n20\n0\n10\n0\n20\n1\n",
        );
        let drawing = parse_ok(&text);
        assert_eq!(drawing.entities().len(), 3);
        assert!(footprints_of(&drawing).is_empty());
    }
    /// The brief's own rule: a curve entity the kernel cannot hold refuses
    /// the import by name and line, rather than being chorded or dropped.
    #[test]
    fn unsupported_curves_refuse_by_name_and_line() {
        let text = dxf_of("0\nSPLINE\n8\nWalls\n");
        assert_eq!(
            import_dxf(text.as_bytes(), &Tolerance::default()),
            Err(DxfImportError::UnsupportedCurve {
                kind: "SPLINE".to_string(),
                line: 5,
            })
        );
        for kind in ["ELLIPSE", "HELIX", "RAY", "XLINE"] {
            let text = dxf_of(&format!("0\n{kind}\n"));
            assert!(matches!(
                import_dxf(text.as_bytes(), &Tolerance::default()),
                Err(DxfImportError::UnsupportedCurve { kind: k, .. }) if k == kind
            ));
        }
    }

    /// §9's hostile-input catalogue, applied to a foreign format: every
    /// damaged file is a typed refusal, never a panic and never a drawing.
    #[test]
    fn hostile_input_refuses_typed() {
        let tol = Tolerance::default();
        let cases: Vec<(Vec<u8>, DxfImportError)> = vec![
            (
                b"AutoCAD Binary DXF\r\n\x1a\x00rest".to_vec(),
                DxfImportError::BinaryDxf,
            ),
            (
                b"not a dxf at all".to_vec(),
                DxfImportError::MalformedGroupCode { line: 1 },
            ),
            (
                // A group code as the last line of the file.
                b"0\nSECTION\n2\nENTITIES\n0".to_vec(),
                DxfImportError::ValueMissing { line: 5 },
            ),
            (
                // Ends cleanly on a pair boundary, but no EOF marker.
                b"0\nSECTION\n2\nENTITIES\n0\nENDSEC\n".to_vec(),
                DxfImportError::Truncated { line: 6 },
            ),
            (
                // A section that never closes.
                b"0\nSECTION\n2\nTABLES\n0\nEOF\n".to_vec(),
                DxfImportError::UnclosedSection {
                    section: "TABLES".to_string(),
                    line: 1,
                },
            ),
            (
                // An ENDSEC with no section open.
                b"0\nENDSEC\n0\nEOF\n".to_vec(),
                DxfImportError::MalformedSection { line: 1 },
            ),
            (
                // NaN parses as a float and names no coordinate.
                dxf_of("0\nLINE\n10\nNaN\n20\n0\n11\n1\n21\n1\n").into_bytes(),
                DxfImportError::NonFinite { code: 10, line: 7 },
            ),
            (
                // 1e999 overflows to infinity on parse.
                dxf_of("0\nLINE\n10\n1e999\n20\n0\n11\n1\n21\n1\n").into_bytes(),
                DxfImportError::NonFinite { code: 10, line: 7 },
            ),
            (
                // A coordinate that is no number at all.
                dxf_of("0\nLINE\n10\nx\n20\n0\n11\n1\n21\n1\n").into_bytes(),
                DxfImportError::MalformedNumber { code: 10, line: 7 },
            ),
            (
                // A damaged byte inside a number degrades to the replacement
                // character and fails the parse -- lossy decoding cannot turn
                // geometry into different geometry.
                {
                    let mut bytes = dxf_of("0\nLINE\n10\n4@4\n20\n0\n11\n1\n21\n1\n").into_bytes();
                    let at = bytes.iter().position(|b| *b == b'@').expect("marker");
                    bytes[at] = 0xFF;
                    bytes
                },
                DxfImportError::MalformedNumber { code: 10, line: 7 },
            ),
            (
                // A LINE missing its endpoint.
                dxf_of("0\nLINE\n10\n0\n20\n0\n").into_bytes(),
                DxfImportError::MissingGroup {
                    entity: "LINE",
                    code: 11,
                    line: 5,
                },
            ),
            (
                // A vertex y with no vertex open.
                dxf_of("0\nLWPOLYLINE\n90\n1\n20\n0\n").into_bytes(),
                DxfImportError::OrphanGroup {
                    entity: "LWPOLYLINE",
                    code: 20,
                    line: 9,
                },
            ),
            (
                // The declared count disagrees with the vertices present.
                dxf_of("0\nLWPOLYLINE\n90\n9\n70\n1\n10\n0\n20\n0\n10\n1\n20\n0\n10\n0\n20\n1\n")
                    .into_bytes(),
                DxfImportError::VertexCountMismatch {
                    declared: 9,
                    found: 3,
                    line: 5,
                },
            ),
            (
                // A zero-radius circle has no extent.
                dxf_of("0\nCIRCLE\n10\n0\n20\n0\n40\n0\n").into_bytes(),
                DxfImportError::DegenerateEntity {
                    entity: "CIRCLE",
                    line: 5,
                },
            ),
            (
                // An arc swept nowhere.
                dxf_of("0\nARC\n10\n0\n20\n0\n40\n1\n50\n45\n51\n45\n").into_bytes(),
                DxfImportError::DegenerateEntity {
                    entity: "ARC",
                    line: 5,
                },
            ),
            (
                // An unusable extrusion direction cannot place the entity.
                dxf_of("0\nCIRCLE\n10\n0\n20\n0\n40\n1\n210\n0\n220\n0\n230\n0\n").into_bytes(),
                DxfImportError::DegenerateEntity {
                    entity: "CIRCLE",
                    line: 5,
                },
            ),
            (
                // A partial extrusion direction is completed by nobody.
                dxf_of("0\nCIRCLE\n10\n0\n20\n0\n40\n1\n210\n1\n").into_bytes(),
                DxfImportError::MissingGroup {
                    entity: "CIRCLE",
                    code: 220,
                    line: 5,
                },
            ),
            (
                // A VERTEX with no POLYLINE open.
                dxf_of("0\nVERTEX\n10\n0\n20\n0\n").into_bytes(),
                DxfImportError::StrayEntity {
                    kind: "VERTEX".to_string(),
                    line: 5,
                },
            ),
            (
                // A group tag before any entity in the section.
                dxf_of("8\nWalls\n").into_bytes(),
                DxfImportError::OrphanGroup {
                    entity: "ENTITIES section",
                    code: 8,
                    line: 5,
                },
            ),
            (
                // A zero-length segment.
                dxf_of("0\nLINE\n10\n1\n20\n2\n11\n1\n21\n2\n").into_bytes(),
                DxfImportError::DegenerateEntity {
                    entity: "LINE",
                    line: 5,
                },
            ),
        ];
        for (bytes, expected) in cases {
            assert_eq!(
                import_dxf(&bytes, &tol),
                Err(expected),
                "for {:?}",
                String::from_utf8_lossy(&bytes)
            );
        }
    }

    /// The third disposition: what is not linework is skipped *on the
    /// record* — kind, count and first line — while the linework beside it
    /// imports untouched.
    #[test]
    fn what_is_not_linework_is_skipped_and_counted() {
        let text = dxf_of(
            "0\nTEXT\n1\nNorth\n\
             0\nLINE\n10\n0\n20\n0\n11\n1\n21\n1\n\
             0\nTEXT\n1\nSouth\n\
             0\nPOINT\n10\n0\n20\n0\n\
             0\nAECC_PROXY_THING\n90\n7\n\
             0\nLINE\n67\n1\n10\n0\n20\n0\n11\n1\n21\n1\n",
        );
        let drawing = parse_ok(&text);
        assert_eq!(drawing.entities().len(), 1, "the model-space LINE imports");

        let skipped: Vec<(&str, usize)> = drawing
            .skipped()
            .iter()
            .map(|s| (s.kind(), s.count()))
            .collect();
        assert_eq!(
            skipped,
            [
                ("TEXT", 2),
                ("POINT", 1),
                ("AECC_PROXY_THING", 1),
                ("LINE (paper space)", 1),
            ],
            "in order of first appearance"
        );
        assert_eq!(drawing.skipped()[0].first_line(), 5);
    }

    /// The old-style `POLYLINE` family: a 2D one with an elevation parses
    /// like its lightweight successor, and a 3D one carries its own z per
    /// vertex — with a closed 3D boundary footprinting as its XY projection,
    /// which is what a building outline drawn over terrain wants.
    #[test]
    fn old_style_polylines_parse_2d_and_3d() {
        let text = dxf_of(
            "0\nPOLYLINE\n66\n1\n70\n1\n30\n5\n\
             0\nVERTEX\n10\n0\n20\n0\n\
             0\nVERTEX\n10\n4\n20\n0\n\
             0\nVERTEX\n10\n4\n20\n4\n\
             0\nVERTEX\n10\n0\n20\n4\n\
             0\nSEQEND\n",
        );
        let drawing = parse_ok(&text);
        let DxfGeometry::Chain {
            vertices, closed, ..
        } = drawing.entities()[0].geometry()
        else {
            panic!("a chain");
        };
        assert!(*closed);
        assert!(vertices.iter().all(|v| v.point().z == 5.0), "the elevation");
        assert!((shoelace(footprints_of(&drawing)[0].ring()).abs() - 16.0).abs() < 1.0e-9);

        let text = dxf_of(
            "0\nPOLYLINE\n70\n9\n\
             0\nVERTEX\n10\n0\n20\n0\n30\n0\n\
             0\nVERTEX\n10\n4\n20\n0\n30\n1\n\
             0\nVERTEX\n10\n4\n20\n4\n30\n2\n\
             0\nVERTEX\n10\n0\n20\n4\n30\n1\n\
             0\nSEQEND\n",
        );
        let drawing = parse_ok(&text);
        let DxfGeometry::Chain { vertices, .. } = drawing.entities()[0].geometry() else {
            panic!("a chain");
        };
        assert_eq!(vertices[2].point(), DVec3::new(4.0, 4.0, 2.0), "own z");
        assert!(
            (shoelace(footprints_of(&drawing)[0].ring()).abs() - 16.0).abs() < 1.0e-9,
            "a closed 3D boundary footprints as its XY projection"
        );
    }

    /// The POLYLINE variants that are not plain chains: meshes are surfaces
    /// and skip with a record, fit variants are splines in polyline clothing
    /// and refuse, a bulge on a 3D polyline is a curve nothing carries, and a
    /// family with no SEQEND is truncation.
    #[test]
    fn polyline_variants_take_their_documented_dispositions() {
        let mesh = dxf_of(
            "0\nPOLYLINE\n70\n64\n\
             0\nVERTEX\n10\n0\n20\n0\n\
             0\nSEQEND\n\
             0\nLINE\n10\n0\n20\n0\n11\n1\n21\n1\n",
        );
        let drawing = parse_ok(&mesh);
        assert_eq!(drawing.entities().len(), 1, "the LINE after the mesh");
        assert_eq!(drawing.skipped()[0].kind(), "POLYLINE (mesh)");

        let fit = dxf_of("0\nPOLYLINE\n70\n4\n0\nSEQEND\n");
        assert!(matches!(
            import_dxf(fit.as_bytes(), &Tolerance::default()),
            Err(DxfImportError::UnsupportedCurve { kind, .. })
                if kind == "POLYLINE (spline-fit)"
        ));

        let bulged_3d = dxf_of(
            "0\nPOLYLINE\n70\n9\n\
             0\nVERTEX\n10\n0\n20\n0\n30\n0\n42\n1\n\
             0\nVERTEX\n10\n4\n20\n0\n30\n0\n\
             0\nSEQEND\n",
        );
        assert!(matches!(
            import_dxf(bulged_3d.as_bytes(), &Tolerance::default()),
            Err(DxfImportError::UnsupportedCurve { kind, .. })
                if kind == "POLYLINE (3D with bulge)"
        ));

        let unterminated = dxf_of(
            "0\nPOLYLINE\n70\n1\n\
             0\nVERTEX\n10\n0\n20\n0\n\
             0\nLINE\n10\n0\n20\n0\n11\n1\n21\n1\n",
        );
        assert_eq!(
            import_dxf(unterminated.as_bytes(), &Tolerance::default()),
            Err(DxfImportError::UnterminatedPolyline { line: 5 })
        );
    }

    /// The classic writer artefact — a closed boundary whose last corner
    /// repeats its first — collapses to the corner set, while a *bulge* on
    /// the null span refuses: a chord-less arc describes nothing.
    #[test]
    fn duplicate_corners_collapse_and_a_bulged_null_span_refuses() {
        let text = dxf_of(
            "0\nLWPOLYLINE\n90\n5\n70\n1\n\
             10\n0\n20\n0\n10\n4\n20\n0\n10\n4\n20\n4\n10\n0\n20\n4\n10\n0\n20\n0\n",
        );
        let DxfGeometry::Chain { vertices, .. } = parse_ok(&text).entities()[0].geometry().clone()
        else {
            panic!("a chain");
        };
        assert_eq!(vertices.len(), 4, "the repeated closing corner collapses");

        let bulged = dxf_of(
            "0\nLWPOLYLINE\n90\n5\n70\n1\n\
             10\n0\n20\n0\n10\n4\n20\n0\n10\n4\n20\n4\n10\n0\n20\n4\n10\n0\n20\n0\n42\n1\n",
        );
        assert_eq!(
            import_dxf(bulged.as_bytes(), &Tolerance::default()),
            Err(DxfImportError::DegenerateEntity {
                entity: "LWPOLYLINE",
                line: 5,
            })
        );
    }

    /// `error.rs`'s rule, applied to this module's refusals: every one prints
    /// a sentence, and every located one names its line.
    #[test]
    fn every_refusal_prints_something_locating() {
        let refusals = [
            DxfImportError::BinaryDxf,
            DxfImportError::Truncated { line: 41 },
            DxfImportError::MalformedGroupCode { line: 41 },
            DxfImportError::ValueMissing { line: 41 },
            DxfImportError::MalformedSection { line: 41 },
            DxfImportError::UnclosedSection {
                section: "ENTITIES".to_string(),
                line: 41,
            },
            DxfImportError::MalformedNumber { code: 10, line: 41 },
            DxfImportError::NonFinite { code: 10, line: 41 },
            DxfImportError::MissingGroup {
                entity: "LINE",
                code: 11,
                line: 41,
            },
            DxfImportError::OrphanGroup {
                entity: "LWPOLYLINE",
                code: 20,
                line: 41,
            },
            DxfImportError::VertexCountMismatch {
                declared: 9,
                found: 3,
                line: 41,
            },
            DxfImportError::UnterminatedPolyline { line: 41 },
            DxfImportError::StrayEntity {
                kind: "VERTEX".to_string(),
                line: 41,
            },
            DxfImportError::UnsupportedCurve {
                kind: "SPLINE".to_string(),
                line: 41,
            },
            DxfImportError::UnsupportedUnit { code: 19, line: 41 },
            DxfImportError::DegenerateEntity {
                entity: "CIRCLE",
                line: 41,
            },
        ];
        for refusal in refusals {
            let text = refusal.to_string();
            assert!(text.len() > 20, "{refusal:?} prints `{text}`");
            if !matches!(refusal, DxfImportError::BinaryDxf) {
                assert!(text.contains("41"), "{refusal:?} prints `{text}`");
            }
        }
        let unchordable = FootprintError::Unchordable {
            layer: "Walls".to_string(),
            radius: 9.0e9,
        }
        .to_string();
        assert!(unchordable.contains("Walls"), "prints `{unchordable}`");
    }

    /// Layer names survive as the survey classified them — including
    /// non-ASCII — and the same bytes parse to the same drawing every time.
    #[test]
    fn layers_survive_and_parsing_is_deterministic() {
        let text = dxf_of("0\nLINE\n8\nWände Süd\n10\n0\n20\n0\n11\n1\n21\n1\n");
        let drawing = parse_ok(&text);
        assert_eq!(drawing.entities()[0].layer(), "Wände Süd");
        assert_eq!(drawing, parse_ok(&text), "equal input, equal drawing");
    }

    /// The empty cases are drawings, not refusals: an entities section with
    /// nothing in it, and a file with no entities section at all.
    #[test]
    fn an_empty_file_is_an_empty_drawing() {
        let empty_section = dxf_of("");
        assert!(parse_ok(&empty_section).is_empty());

        let no_section = "0\nSECTION\n2\nHEADER\n0\nENDSEC\n0\nEOF\n";
        let drawing = parse_ok(no_section);
        assert!(drawing.is_empty());
        assert!(footprints_of(&drawing).is_empty());
    }

    /// Spec behaviour at both ends of the stream: a UTF-8 BOM before the
    /// first group code is tolerated, comments (group 999) vanish anywhere,
    /// and bytes after EOF are outside the drawing.
    #[test]
    fn bom_comments_and_bytes_after_eof_are_walked_over() {
        let text = format!(
            "\u{feff}999\nwritten by a survey package\n{}garbage after the marker",
            dxf_of("999\nmid-stream comment\n0\nLINE\n10\n0\n20\n0\n11\n1\n21\n1\n")
        );
        let drawing = parse_ok(&text);
        assert_eq!(drawing.entities().len(), 1);
    }

    /// A boundary an arc of absurd radius makes unchordable refuses by
    /// layer, because "which boundary" is what the user can act on.
    #[test]
    fn an_unchordable_boundary_refuses_by_layer() {
        let text = dxf_of("0\nCIRCLE\n8\nSite\n10\n0\n20\n0\n40\n1e8\n");
        let drawing = parse_ok(&text);
        assert!(matches!(
            drawing.footprints(&Tolerance::default(), ChordBudget::DEFAULT),
            Err(FootprintError::Unchordable { layer, .. }) if layer == "Site"
        ));
    }
}
