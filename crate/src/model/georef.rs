//! Georeferencing: [`MapConversion`] and [`ProjectedCrs`]. Task `0.6`, decision
//! **D8**.
//!
//! Three coordinate frames are kept explicitly separate, which is IFC's model and
//! the one that survives contact with real projects:
//!
//! 1. **Model space** — every stored coordinate. SI metres, f64, origin at the
//!    project base point, bounded to roughly ±1e4 m by construction.
//! 2. **Projected space** — the real-world CRS. This module. A 1e6 m easting lives
//!    *here*, never in the model, which is what keeps the 1e-7 m linear tolerance
//!    meaningful: f64 resolves ~2e-12 m at 1e4 m but only ~1e-10 m at 1e6 m.
//! 3. **Render space** — f32, relative to the render offset. Produced in
//!    `kernel/tess.rs`; never stored.
//!
//! **Applied only at import, export and coordinate annotation.** Never in the
//! kernel, never per frame. Georeferencing a document must not move a single
//! stored coordinate — a survey offset that reached the kernel would defeat the
//! whole scheme, and [`super::Document`]'s tests pin that it does not.

use std::fmt;

use glam::DVec3;

/// The target coordinate reference system of a [`MapConversion`], after IFC's
/// `IfcProjectedCRS`.
///
/// `name` is authoritative and is what round-trips through IFC; `epsg` is a parsed
/// convenience. The two cannot disagree, because [`ProjectedCrs::named`] derives
/// the code from the name and [`ProjectedCrs::from_epsg`] derives the name from the
/// code. A struct where a caller could set `name = "EPSG:25832"` alongside
/// `epsg = Some(27700)` would eventually be handed to a reprojection library, and
/// the disagreement would surface as a site in the wrong country.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ProjectedCrs {
    name: String,
    epsg: Option<u32>,
}

impl ProjectedCrs {
    /// A CRS from its name, e.g. `"EPSG:25832"` or `"Site Grid"`.
    ///
    /// An `EPSG:<digits>` name (case-insensitive) also yields the numeric code.
    /// Anything else is a named engineering grid with no EPSG identity, which is
    /// legitimate and common on projects with a local grid.
    pub fn named(name: impl Into<String>) -> Self {
        let name = name.into();
        let epsg = parse_epsg(&name);
        Self { name, epsg }
    }

    /// A CRS from an EPSG code, named canonically `EPSG:<code>`.
    pub fn from_epsg(code: u32) -> Self {
        Self {
            name: format!("EPSG:{code}"),
            epsg: Some(code),
        }
    }

    /// The CRS name as it will be written out.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The EPSG code, when the name carries one.
    pub const fn epsg(&self) -> Option<u32> {
        self.epsg
    }

    /// Whether two names name the same CRS, for the horizontal guard's
    /// "declared equal" branch (task `TOOL-143`).
    ///
    /// Three honest ways two spellings can agree, and nothing more:
    ///
    /// - **byte-equal after trim**, case-insensitive ASCII —
    ///   [`VerticalDatum::same_as`]'s latitude, for its reason: `"EPSG:3011"`
    ///   vs `"epsg:3011"` is one CRS spelled twice, and a byte-exact rule
    ///   would refuse to recognise it;
    /// - **the same EPSG code**, however spelled — `ProjectedCrs::named`'s
    ///   own parse (`"EPSG:3011"` ↔ `from_epsg(3011)`) makes the code and
    ///   the name unable to disagree, so two names that carry one code are
    ///   one CRS by construction;
    /// - **a recorded alias** in [`KNOWN_CRS_ALIASES`] — the tiny, declared
    ///   table of human spellings a file's `.prj` sidecar writes for a CRS
    ///   the document names by code (`"SWEREF99 18 00"` = `EPSG:3011`).
    ///
    /// What this deliberately is **not**: a CRS database, or a guess. Two
    /// names that differ past case, space, a shared code and the recorded
    /// aliases are two CRSs, and the guard's refusal names both — a guessed
    /// equality is the silent-kilometres shift the guard exists to forbid.
    pub fn same_crs_as(&self, other: &Self) -> bool {
        let a = self.name.trim();
        let b = other.name.trim();
        if a.eq_ignore_ascii_case(b) {
            return true;
        }
        match (self.epsg, other.epsg) {
            (Some(x), Some(y)) if x == y => return true,
            _ => {}
        }
        crs_alias(a, b).is_some()
    }
}

/// The vertical reference system the *z* of a projected coordinate lives in
/// (task `F9c`): a height datum, named — `"RH2000"`, `"EPSG:5613"`, `"RHB70"`.
///
/// [`MapConversion`] carries the horizontal similarity and an
/// `orthogonal_height`, but nothing that says **what those heights are
/// measured from**. A Lantmäteriet DEM arrives on RH2000 (metres over the
/// Swedish height datum), the document sits on its own sea-level convention,
/// and if neither side records the datum, an import offsets every elevation
/// by the datum difference — tens of metres, silently. That is the module
/// header's "site in the wrong country" failure, in the vertical: a
/// horizontal CRS disagreement puts the site in the wrong place on the map,
/// a vertical one puts the ground a whole datum away from the building.
///
/// # A name, not a transform
///
/// This type is deliberately `ProjectedCrs`'s shape — a name and a derived
/// EPSG-like convenience, with the two unable to disagree for the same reason
/// `ProjectedCrs` gives — and **not** a reprojection engine. Datum grids
/// (RH2000's geoid model, epoch handling) are IFC4.3's own vertical-datum
/// machinery and are the named extension this anticipates (**D12**): adding
/// one is additive on this field, whereas a bare `f64` "datum offset" stored
/// now would have to be reinterpreted the day a real transformation lands —
/// and *whose* offset it was would be unrecoverable.
///
/// The one thing the type does carry beyond the name is the resolution rule:
/// [`MapConversion::resolve_vertical_datum`] asks it what an imported z
/// means, and its three answers — pass through, apply a known offset, refuse
/// — are the whole of what F9c promises: a deliberate reprojection, never a
/// silent one.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct VerticalDatum {
    name: String,
}

impl VerticalDatum {
    /// A datum from its name, e.g. `"RH2000"`, `"RHB70"`, `"EPSG:5613"`,
    /// `"EVRS"`. Stored verbatim — see [`VerticalDatum::name`].
    pub fn named(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }

    /// The datum name, stored verbatim.
    ///
    /// Verbatim rather than normalised, for [`crate::model::Element::name`]'s
    /// reason: the codec round-trips what it was handed, and a reader that
    /// case-folded or trimmed would lose the difference between two names a
    /// file meant differently. The one comparison that must not be verbatim
    /// is the *equality* the resolution rule asks, and it is spelled there —
    /// [`VerticalDatum::same_as`] — not smuggled into a stored normal form.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether two names name the same datum, for the resolution rule's
    /// "declared equal" branch.
    ///
    /// Case-insensitive ASCII and whitespace-trimmed, and nothing more: datum
    /// names arrive from file headers and CRS registries with conventions a
    /// user did not type (`"RH2000"` vs `"rh2000"`), so a byte-exact
    /// comparison would refuse to recognise one datum spelled twice, and the
    /// refusal would send the user down the offset path for a match that was
    /// there. An alias table (`"RH2000"` = `"EPSG:5613"` = `"RH 2000"`) is
    /// **deliberately not** here: an alias the registry did not state is a
    /// guess, and a guessed equality is the silent reprojection this type
    /// exists to forbid. Two names that differ past case and space are two
    /// datums, and the rule below says what happens then.
    pub fn same_as(&self, other: &Self) -> bool {
        self.name.trim().eq_ignore_ascii_case(other.name.trim())
    }
}

/// The vertical-datum pairs Aurora knows an exact constant offset for, and
/// the offset: `(name_a, name_b, b_minus_a)` — a z measured in `a` plus
/// `b_minus_a` is the same height in `b`.
///
/// # The evidence bar for adding a pair (TOOL-254, from IDEA-232)
///
/// A proposed entry is exactly one of two kinds, and its evidence is stated
/// in the row's comment:
///
/// - **A declared identity**, recorded as `0.0`: the two names name one height
///   system, and the authority that owns the datums says so — a national
///   mapping agency's publication or the EPSG registry. "The two names
///   collate equal in some software" is not a declaration.
/// - **A measured constant**, recorded with its accuracy class and source:
///   an authoritative measurement states the pair's difference as one number
///   valid everywhere Aurora reads (site scale, nationally at most), with an
///   accuracy figure at or finer than decimetre class. The number, its
///   class, and its source are all written beside the entry.
///
/// Who may assert each: an identity is asserted by the registry or agency
/// that owns the datums; a measured constant is asserted by an authoritative
/// published measurement, with its class stated. Anything else — a rule of
/// thumb, a conversion one tool happens to apply, a number measured on one
/// site — is not evidence, and **a pair failing the bar is absent, never
/// approximate-and-unmarked**: an unrecorded guess reads as
/// [`DatumResolution::Refused`] at import, and a recorded guess is the
/// silent tens-of-metres shift under the table's blessing.
///
/// Why one constant per pair is the right architecture — and why the bar is
/// what it is — is visible in the seeded pair. Nationally RH2000 (Sweden,
/// EPSG:5613) and RHB70 (the older national system) differ by a *spatially
/// varying* amount — RHB70 sits about +0.2 m below RH2000 around Stockholm,
/// and the figure moves across the country — so the seeded `0.0` is not an
/// identity Lantmäteriet declared; it is "no measurable shift at drawing
/// scale" recorded as a number, decimetre-class at worst. The *regional*
/// differences inside RHB70's local height zones are the negative example:
/// a place-dependent difference is not a constant, and a constant stated for
/// one is the silent-shift failure under a registry's blessing. An entry
/// whose true difference grows past drawing tolerance is out — it belongs
/// to a geoid model, not to this table. A table that outgrows a const slice
/// (per-region varying shifts) is out of scope by construction: it is that
/// geoid model, not a longer table.
///
/// Comparison is [`VerticalDatum::same_as`]'s: case-insensitive, trimmed.
/// A pair not in this table is [`DatumResolution::Refused`] — never a
/// guessed offset. The table holds each pair **once**: `known_offset` reads
/// both directions off a single row, so a duplicated row is a defect the
/// tests pin against, not a convenience.
const KNOWN_DATUM_OFFSETS: &[(&str, &str, f64)] = &[
    // RH2000 and the RHB70 realisation Lantmäteriet delivers legacy data in
    // are treated as one height for import purposes: the offset a file gets
    // is zero, *recorded*, which is what makes "the same datum, declared"
    // and "a datum shift of zero, applied" answerable as two different facts
    // in the import record. The zero is approximate — decimetre-class, not
    // an identity; see the table-level note.
    ("RH2000", "RHB70", 0.0),
];

/// The constant offset between two datums, if this build knows one — the
/// table lookup [`MapConversion::resolve_vertical_datum`] applies.
///
/// Symmetric by construction: `known_offset(a, b)` returns `δ` with `a + δ =
/// b`, and `known_offset(b, a)` returns `-δ` — the table stores each pair
/// once and both directions are read from it.
fn known_offset(from: &VerticalDatum, to: &VerticalDatum) -> Option<f64> {
    KNOWN_DATUM_OFFSETS.iter().find_map(|&(a, b, delta)| {
        let a = VerticalDatum::named(a);
        let b = VerticalDatum::named(b);
        if from.same_as(&a) && to.same_as(&b) {
            Some(delta)
        } else if from.same_as(&b) && to.same_as(&a) {
            Some(-delta)
        } else {
            None
        }
    })
}

/// The EPSG code in an `EPSG:<digits>` name, if that is what this is.
///
/// Deliberately strict: exactly the prefix, then digits that fit a `u32`, and
/// nothing else. `"EPSG:25832 (ETRS89)"` is rejected rather than guessed at,
/// because a georeference that is *nearly* right is worse than one that is
/// explicitly unidentified.
fn parse_epsg(name: &str) -> Option<u32> {
    if !name.get(..5)?.eq_ignore_ascii_case("EPSG:") {
        return None;
    }
    let digits = name.get(5..)?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// The human spellings Aurora records as one CRS with an EPSG code, for the
/// horizontal guard's "declared equal" branch (task `TOOL-143`):
/// `(wkt_name, epsg_code)` — a `.prj` sidecar's root name that names the same
/// system as the code a document's `Crs=` option types.
///
/// **The bar for an entry is that a registry states it.** EPSG's own registry
/// names each code a human spelling (`"SWEREF99 18 00"` is EPSG:3011's
/// official name), and Lantmäteriet writes exactly that spelling in the
/// `.prj` sidecars it ships. This is not a CRS database and not a guess: the
/// Swedish national grids the terrain pipeline actually meets are here, a
/// pair not listed is the guard's *Refused* arm — never a guessed equality —
/// and an entry is added when a real file demands it, not ahead of one.
/// [`VerticalDatum::same_as`]'s note owns the reason: an alias the registry
/// did not state is a guessed equality, and a guessed equality is the
/// silent-kilometres failure the guard exists to forbid.
///
/// Comparison is [`ProjectedCrs::same_crs_as`]'s: case-insensitive, trimmed.
const KNOWN_CRS_ALIASES: &[(&str, u32)] = &[
    // SWEREF 99's national projected zones, the CRSs Lantmäteriet's
    // elevation downloads ship. EPSG names each zone for its central
    // meridian; the table is one row per zone the pipeline is known to
    // meet — Sweden's east coast (Stockholm) sits in 18 00, and the other
    // zones are the same system west of it.
    ("SWEREF99 12 00", 3008),
    ("SWEREF99 13 30", 3009),
    ("SWEREF99 15 00", 3010),
    ("SWEREF99 18 00", 3011),
    ("SWEREF99 14 15", 3012),
    ("SWEREF99 15 45", 3013),
    ("SWEREF99 17 15", 3014),
    ("SWEREF99 18 45", 3015),
    ("SWEREF99 20 15", 3016),
    ("SWEREF99 21 45", 3017),
    ("SWEREF99 23 15", 3018),
    // The Swedish TM and the six RT90 zones the evaluation named: an RT90
    // document against a SWEREF grid is the kilometres-off case the guard
    // exists to REFUSE, so both spellings of each side must be recognised
    // as *different* — which first means recognised as *themselves*.
    ("SWEREF99 TM", 3006),
    ("RT90 7.5 gon V", 3019),
    ("RT90 5 gon V", 3020),
    ("RT90 2.5 gon V", 3021),
    ("RT90 0 gon", 3022),
    ("RT90 2.5 gon O", 3023),
    ("RT90 5 gon O", 3024),
];

/// The EPSG code a WKT name is a recorded alias for, or the WKT name behind
/// a code — the [`KNOWN_CRS_ALIASES`] lookup [`ProjectedCrs::same_crs_as`]
/// applies. Returns the alias pair when `a` and `b` name one system in the
/// table's two spellings (either direction), `None` otherwise.
fn crs_alias(a: &str, b: &str) -> Option<()> {
    KNOWN_CRS_ALIASES.iter().find_map(|&(wkt, code)| {
        let wkt_side = |s: &str| s.eq_ignore_ascii_case(wkt);
        let code_side = |s: &str| parse_epsg(s) == Some(code);
        if (wkt_side(a) && code_side(b)) || (code_side(a) && wkt_side(b)) {
            Some(())
        } else {
            None
        }
    })
}

/// Model space to projected space, field-for-field equivalent to IFC4's
/// `IfcMapConversion`.
///
/// The transform is a **similarity**: rotate about +Z by the angle the x-axis
/// pair encodes, scale uniformly, translate. So it preserves angles and multiplies
/// every distance by exactly `scale` — pinned by tests, and the property that makes
/// it safe to state a tolerance in either frame.
///
/// Two design notes worth keeping:
///
/// - **The axis pair is stored as given and normalised on use.** IFC's
///   `XAxisAbscissa` / `XAxisOrdinate` are direction *components*, not a unit
///   vector, and a file may carry `(3, 4)`. Normalising at construction would
///   export different numbers than were imported; not normalising at all would let
///   the vector's length multiply into the transform, silently scaling the site by
///   5x in that example. Both are real failure modes, so the numbers are preserved
///   and [`MapConversion::basis`] divides the length out. A bulk caller can hoist
///   that one `sqrt`; per **D8** this runs at import and export only.
/// - **`scale` applies to all three axes.** IFC4 has a single `Scale`, documented
///   as converting the length unit of the engineering CRS to that of the map CRS —
///   a unit conversion, which is isotropic by nature. IFC4.3's `ScaleY` / `ScaleZ`
///   describe the anisotropic case; adding them is an additive change to this
///   struct (**D12**), whereas making `scale` mean "horizontal grid factor only"
///   later would silently reinterpret every stored document.
#[derive(Clone, Debug, PartialEq)]
pub struct MapConversion {
    target_crs: ProjectedCrs,
    eastings: f64,
    northings: f64,
    orthogonal_height: f64,
    x_axis_abscissa: f64,
    x_axis_ordinate: f64,
    scale: f64,
    /// The height system projected-space z values live in, when known (task
    /// `F9c`). `None` is an honest answer — a georeference written before
    /// F9c, or one whose source said nothing about heights — and
    /// [`MapConversion::resolve_vertical_datum`] says what an import may do
    /// with each side's `None`. Additive on this struct per **D12**, exactly
    /// as IFC4.3 adds its vertical-datum handling beside IFC4's
    /// `IfcMapConversion` rather than reinterpreting `OrthogonalHeight`.
    vertical_datum: Option<VerticalDatum>,
}

impl MapConversion {
    /// The IFC field-for-field constructor.
    ///
    /// `None` unless every value is finite, `scale` is strictly positive, and the
    /// axis pair has a usable length. Each rejection is a real import defect:
    /// a zero axis pair specifies no rotation at all, a zero or negative scale
    /// makes the transform non-invertible (and a mirrored coordinate system is not
    /// a similarity), and a non-finite field poisons every coordinate it touches.
    pub fn new(
        target_crs: ProjectedCrs,
        eastings: f64,
        northings: f64,
        orthogonal_height: f64,
        x_axis_abscissa: f64,
        x_axis_ordinate: f64,
        scale: f64,
    ) -> Option<Self> {
        let finite = [
            eastings,
            northings,
            orthogonal_height,
            x_axis_abscissa,
            x_axis_ordinate,
            scale,
        ]
        .iter()
        .all(|v| v.is_finite());
        if !finite || scale <= 0.0 {
            return None;
        }
        let conversion = Self {
            target_crs,
            eastings,
            northings,
            orthogonal_height,
            x_axis_abscissa,
            x_axis_ordinate,
            scale,
            // No datum is declared by a constructor that predates the field.
            // `None` — "not recorded" — is the one value every existing call
            // site is honestly making: nothing today reads a CRS's heights,
            // so nothing today knows its datum. Declaring one is
            // `with_vertical_datum`, below.
            vertical_datum: None,
        };
        // Rejects a pair with no usable direction: `(0, 0)`, or one whose length
        // overflows even `hypot`.
        conversion.basis().map(|_| conversion)
    }

    /// The ergonomic constructor: a rotation about +Z in radians, measured from
    /// grid east towards grid north, rather than a pair of axis components.
    ///
    /// Equivalent to [`MapConversion::new`] with `(cos(rotation), sin(rotation))`,
    /// which is a unit pair by construction and therefore always usable.
    pub fn with_rotation(
        target_crs: ProjectedCrs,
        eastings: f64,
        northings: f64,
        orthogonal_height: f64,
        rotation: f64,
        scale: f64,
    ) -> Option<Self> {
        if !rotation.is_finite() {
            return None;
        }
        Self::new(
            target_crs,
            eastings,
            northings,
            orthogonal_height,
            rotation.cos(),
            rotation.sin(),
            scale,
        )
    }

    /// The target CRS.
    pub const fn target_crs(&self) -> &ProjectedCrs {
        &self.target_crs
    }

    /// The height system this conversion's projected-space z values live in,
    /// when recorded (task `F9c`). See the field's own note and
    /// [`VerticalDatum`]: `None` means *not recorded*, never "sea level" or
    /// any other guess — the resolution rule is the only place a `None` is
    /// interpreted, and it interprets it as "unknown".
    pub const fn vertical_datum(&self) -> Option<&VerticalDatum> {
        self.vertical_datum.as_ref()
    }

    /// Declare the vertical datum, returning the conversion with it set
    /// (task `F9c`).
    ///
    /// A builder rather than a widened [`MapConversion::new`], and the
    /// distinction is the version story: `new`'s seven arguments are the IFC4
    /// `IfcMapConversion` field-for-field set, and the datum is an **optional
    /// attribute the base type does not have** — IFC4.3's own vertical-datum
    /// handling is the named extension this anticipates (D12). Folding it
    /// into `new` would put a `None` at every existing call site as if the
    /// caller had decided there was no datum; a separate method makes the
    /// declaration an act, so `None` only ever means *nobody said* — which is
    /// the value the resolution rule reads.
    ///
    /// Also why this is not `set_vertical_datum`: a `MapConversion` is a
    /// value, and the codec builds one through `new` then declares extras —
    /// `put_georef`/`take_georef`'s pattern of asking the type rather than
    /// copying its rule. Rebuild-and-return keeps that one door.
    pub fn with_vertical_datum(self, datum: VerticalDatum) -> Self {
        Self {
            vertical_datum: Some(datum),
            ..self
        }
    }

    /// Easting of the model origin, in the target CRS's length unit.
    pub const fn eastings(&self) -> f64 {
        self.eastings
    }

    /// Northing of the model origin.
    pub const fn northings(&self) -> f64 {
        self.northings
    }

    /// Height of the model origin (model `z = 0`) above the CRS's vertical datum.
    pub const fn orthogonal_height(&self) -> f64 {
        self.orthogonal_height
    }

    /// `XAxisAbscissa`: the easting component of the model's +X direction, as
    /// stored. Not normalised — see the type-level note.
    pub const fn x_axis_abscissa(&self) -> f64 {
        self.x_axis_abscissa
    }

    /// `XAxisOrdinate`: the northing component of the model's +X direction, as
    /// stored.
    pub const fn x_axis_ordinate(&self) -> f64 {
        self.x_axis_ordinate
    }

    /// The uniform scale factor.
    pub const fn scale(&self) -> f64 {
        self.scale
    }

    /// The normalised axis pair `(cos, sin)`, with the stored vector's length
    /// divided out.
    ///
    /// `None` only if the pair has no usable direction, which
    /// [`MapConversion::new`] already rejects — so it is `Some` for every value
    /// that exists. Public so a bulk import/export can hoist the `sqrt` out of a
    /// loop.
    ///
    /// `hypot` rather than `sqrt(a * a + b * b)`, which is not a micro-optimisation:
    /// squaring loses the whole magnitude band above ~1e154, and `kernel::tol`
    /// documents that band as a real fail-closed limit precisely because
    /// `DVec3::length` has it. `hypot` scales its inputs, so this normalisation
    /// holds across the full range of finite components.
    pub fn basis(&self) -> Option<(f64, f64)> {
        let length = self.x_axis_abscissa.hypot(self.x_axis_ordinate);
        if !length.is_finite() || length <= 0.0 {
            return None;
        }
        let (cos, sin) = (self.x_axis_abscissa / length, self.x_axis_ordinate / length);
        (cos.is_finite() && sin.is_finite()).then_some((cos, sin))
    }

    /// The rotation from grid east to the model's +X axis, in radians, in
    /// `(-pi, pi]`.
    ///
    /// Derived from the stored pair rather than stored separately: two
    /// representations of one angle is one representation too many.
    pub fn rotation(&self) -> f64 {
        self.x_axis_ordinate.atan2(self.x_axis_abscissa)
    }

    /// Model space to projected space: `(easting, northing, height)`.
    ///
    /// Packed into a `DVec3` because that is what the caller has, not because a
    /// projected coordinate is a vector in model space — the two frames must not be
    /// mixed, and the only functions that convert between them are this one and
    /// [`MapConversion::model_from_map`].
    pub fn map_from_model(&self, point: DVec3) -> DVec3 {
        let (cos, sin) = self.basis().unwrap_or((1.0, 0.0));
        DVec3::new(
            self.eastings + self.scale * (cos * point.x - sin * point.y),
            self.northings + self.scale * (sin * point.x + cos * point.y),
            self.orthogonal_height + self.scale * point.z,
        )
    }

    /// Projected space back to model space. The exact inverse of
    /// [`MapConversion::map_from_model`], up to f64 rounding.
    ///
    /// Note what the round trip costs: at a 1e6 m easting, f64 resolves about
    /// 1e-10 m, so a coordinate that has been through projected space and back
    /// carries error four orders of magnitude *above* the 1e-7 m linear tolerance.
    /// That is exactly why D8 keeps survey offsets out of the model instead of
    /// storing large coordinates and converting on the fly.
    pub fn model_from_map(&self, point: DVec3) -> DVec3 {
        let (cos, sin) = self.basis().unwrap_or((1.0, 0.0));
        let east = (point.x - self.eastings) / self.scale;
        let north = (point.y - self.northings) / self.scale;
        DVec3::new(
            cos * east + sin * north,
            cos * north - sin * east,
            (point.z - self.orthogonal_height) / self.scale,
        )
    }

    /// **The datum-resolution rule** (task `F9c`): what may an import do with a
    /// z measured in `source`, given that this document's heights live in
    /// `self.vertical_datum`?
    ///
    /// Three branches, and the third is the one the whole field exists for:
    ///
    /// - **Both sides name a datum and the names match**
    ///   ([`VerticalDatum::same_as`]): the two *are* one height system, and z
    ///   passes through with **no** offset — [`DatumResolution::SameDatum`].
    /// - **Both sides name a datum, the names differ, and
    ///   [`known_offset`] has the pair**: a recorded constant converts source
    ///   heights into the document's — [`DatumResolution::Offset`] with the
    ///   metres to add to a source z. This is still a *deliberate*
    ///   reprojection: the offset is named, finite, and ends up in the import
    ///   record.
    /// - **Both sides name a datum, the names differ, and no constant is
    ///   known**: [`DatumResolution::Refused`]. Aurora will not guess a
    ///   datum shift — the difference between two named height systems is a
    ///   geoid model and an epoch, not a number this table invents — and an
    ///   import that proceeded anyway would be the silent tens-of-metres
    ///   shift this type exists to forbid.
    ///
    /// The fourth combination — **either side silent** (`None`) — is
    /// [`DatumResolution::Undeclared`]: z passes through, *surfaced*. An
    /// `.asc` file carries no datum (F9b's `crs_hint` is `None` today), and
    /// an undeclared document is the pre-F9c state; neither is a reason to
    /// refuse, and both are a fact the import record must state rather than
    /// an assumption to bake into geometry. The importer (F9d) takes the
    /// user's word for that case and records it — which is exactly why this
    /// arm is a distinct variant and not folded into `SameDatum`: "the same,
    /// declared" and "unknown, passed through" are two different facts about
    /// one z.
    pub fn resolve_vertical_datum(&self, source: Option<&VerticalDatum>) -> DatumResolution {
        match (self.vertical_datum.as_ref(), source) {
            (Some(document), Some(source)) if document.same_as(source) => {
                DatumResolution::SameDatum
            }
            (Some(document), Some(source)) => match known_offset(source, document) {
                Some(offset) => DatumResolution::Offset(offset),
                None => DatumResolution::Refused {
                    document: document.clone(),
                    source: source.clone(),
                },
            },
            (document, source) => DatumResolution::Undeclared {
                document: document.cloned(),
                source: source.cloned(),
            },
        }
    }

    /// **The horizontal-CRS rule** (task `TOOL-143`),
    /// [`MapConversion::resolve_vertical_datum`]'s twin in the horizontal:
    /// what may an import do with a grid whose file names its CRS as
    /// `source`, given that this document's map lives in `self.target_crs`?
    ///
    /// Three branches — the vertical rule's four minus the offset arm,
    /// because a horizontal disagreement is kilometres and a projection
    /// engine is out of scope and out of invariants (`PLAN.d/TOOL-143.md`):
    ///
    /// - **Both sides name a CRS and the names match**
    ///   ([`ProjectedCrs::same_crs_as`] — trim/case latitude, a shared EPSG
    ///   code, or a recorded alias): the file and the document live in one
    ///   system, and the grid lands where the survey says —
    ///   [`CrsResolution::SameCrs`]. `"SWEREF99 18 00"` in a sidecar against
    ///   `Crs=EPSG:3011` on the document is *this* branch, not a refusal:
    ///   the alias is recorded, and the refusal would send the user to fix a
    ///   match that was there.
    /// - **Both sides name a CRS and the names differ**:
    ///   [`CrsResolution::Refused`], both named. An RT90 document against a
    ///   SWEREF 99 grid is kilometres of silent shift if it imports — the
    ///   exact failure this rule exists to forbid — and no constant offset
    ///   arm exists to save it: the difference between two projected systems
    ///   is a Transverse Mercator, not a number a table invents.
    /// - **Either side silent** (`source` is `None` — a bare `.asc` — or the
    ///   document names no CRS, which a `MapConversion` always does but an
    ///   absent georef means the caller has no rule to apply):
    ///   [`CrsResolution::Undeclared`], surfaced — the import proceeds and
    ///   the record states that the file's CRS was taken as-is. An `.asc`
    ///   without a sidecar is the common case today, and refusing it would
    ///   refuse the format; surfacing it is what keeps the fact in the
    ///   record rather than baked silently into geometry.
    ///
    /// `source` is the file's own declaration, read at the import seam from
    /// [`crate::persist::DemHeader::crs_hint`] — the `.prj` sidecar's name
    /// (or its `EPSG:nnnn` authority), never an interpretation of the grid.
    ///
    /// # The extension this leaves room for (D12)
    ///
    /// The day a projection engine IS wanted — mixed-CRS documents, lat/long
    /// ingestion — this call site is where it plugs in: a fifth
    /// `Reproject(from, to)` arm beside `Refused` is additive on this enum,
    /// and the enum's name already says a decision rather than a refusal.
    /// It is not built: the invariants own no projection math.
    pub fn resolve_horizontal_crs(&self, source: Option<&ProjectedCrs>) -> CrsResolution {
        match source {
            Some(source) if self.target_crs.same_crs_as(source) => CrsResolution::SameCrs,
            Some(source) => CrsResolution::Refused {
                document: self.target_crs.clone(),
                source: source.clone(),
            },
            None => CrsResolution::Undeclared {
                document: self.target_crs.clone(),
            },
        }
    }
}

/// What [`MapConversion::resolve_vertical_datum`] decided about one import's
/// heights (task `F9c`).
///
/// An enum and not an `Option<f64>`, on [`GeometryError`](crate::model::GeometryError)'s
/// precedent and for its reason: a caller that cannot tell the branches apart
/// cannot write the import record, and the record is the point — "passed
/// through undeclared" and "declared the same" are the same *number* (zero
/// shift) and two different facts. F9d's import record reads this exact type.
#[derive(Clone, Debug, PartialEq)]
pub enum DatumResolution {
    /// Both sides declared the same datum: z passes through, nothing added.
    SameDatum,
    /// The datums differ by a recorded constant: add this many metres to a
    /// source z to express it in the document's datum. Finite by construction
    /// (the registry holds literals) and deliberate: the importer states the
    /// offset in its record.
    Offset(f64),
    /// One or both sides declared no datum: z passes through, **surfaced** —
    /// the import record states that heights were taken as-is, and from
    /// which side(s) the declaration was missing. Carries the two `Option`s
    /// so the record can say *which* side was silent rather than implying
    /// the pair was.
    Undeclared {
        /// The document's datum, if it declares one.
        document: Option<VerticalDatum>,
        /// The source's datum, if it declares one.
        source: Option<VerticalDatum>,
    },
    /// The two sides name different datums and no constant offset is known:
    /// the import is refused rather than allowed to shift silently. Carries
    /// both names so the refusal can say *what* disagreed — a refusal that
    /// names neither datum sends the user to guess which side to fix.
    Refused {
        /// The document's declared datum.
        document: VerticalDatum,
        /// The source's declared, different datum.
        source: VerticalDatum,
    },
}

impl DatumResolution {
    /// The z translation this decision applies to a source height, if any:
    /// `Some(δ)` for [`DatumResolution::Offset`], `None` for every pass-through
    /// and every refusal. The importer's arithmetic reads this; its record
    /// reads the variant.
    pub fn offset(&self) -> Option<f64> {
        match self {
            Self::Offset(delta) => Some(*delta),
            Self::SameDatum | Self::Undeclared { .. } | Self::Refused { .. } => None,
        }
    }

    /// Whether the import may proceed with its heights (everything but
    /// [`DatumResolution::Refused`]). The refusal carries the names instead,
    /// so the "no" is inseparable from its explanation.
    pub fn permits_import(&self) -> bool {
        !matches!(self, Self::Refused { .. })
    }
}

/// The refusal in the words a user should read, so F9d's importer and the
/// command layer print one sentence rather than each inventing its own
/// (`GeometryError`'s precedent, `IDEA-185`). House style: lower case, no
/// trailing stop, and both datums named — a mismatch report that names only
/// one side sends the user to fix the wrong file.
impl fmt::Display for DatumResolution {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SameDatum => f.write_str("the source and the document declare the same vertical datum"),
            Self::Offset(delta) => {
                write!(f, "the source vertical datum is {delta:+.3} m from the document's")
            }
            Self::Undeclared { .. } => f.write_str(
                "no vertical datum is declared on one or both sides, so heights pass through as-is",
            ),
            Self::Refused { document, source } => write!(
                f,
                "the source heights are on {} and the document is on {}, and no datum offset is known between them",
                source.name(),
                document.name()
            ),
        }
    }
}

/// What [`MapConversion::resolve_horizontal_crs`] decided about one import's
/// placement on the map (task `TOOL-143`) — the horizontal twin of
/// [`DatumResolution`], three arms to its four.
///
/// An enum for [`DatumResolution`]'s reason: a caller that cannot tell the
/// branches apart cannot write the import record, and the record is the
/// point — "the file's CRS matched, declared" and "the file said nothing,
/// taken as-is" are the same *placement* (the grid lands verbatim) and two
/// different facts, and the refusal's whole value is that it names both
/// systems rather than leaving the user to guess which side to fix.
#[derive(Clone, Debug, PartialEq)]
pub enum CrsResolution {
    /// The file and the document declare one CRS (by
    /// [`ProjectedCrs::same_crs_as`]'s latitude): the grid lands where the
    /// survey says, nothing to record but the match itself.
    SameCrs,
    /// The file declares a **different** CRS than the document: the import
    /// is refused rather than allowed to shift the site kilometres
    /// silently. Carries both names so the refusal can say *what* disagreed
    /// — a refusal that names neither CRS sends the user to fix the wrong
    /// side.
    Refused {
        /// The document's target CRS.
        document: ProjectedCrs,
        /// The file's declared, different CRS.
        source: ProjectedCrs,
    },
    /// The file declared no CRS (a bare `.asc` — the sidecar's absence,
    /// read at the import seam): the import proceeds with the grid taken
    /// as-is, **surfaced** — the record states that the file's CRS was
    /// undeclared rather than letting the match pass silently. Carries the
    /// document's CRS so the record can say what the grid was taken to be
    /// in.
    Undeclared {
        /// The document's target CRS, which the import proceeded under.
        document: ProjectedCrs,
    },
}

impl CrsResolution {
    /// Whether the import may proceed with its placement (everything but
    /// [`CrsResolution::Refused`]). The refusal carries the names instead,
    /// so the "no" is inseparable from its explanation.
    pub fn permits_import(&self) -> bool {
        !matches!(self, Self::Refused { .. })
    }
}

/// The refusal and the pass-through in the words a user should read, so the
/// importer prints one sentence rather than each route inventing its own —
/// [`DatumResolution`]'s `Display` precedent: lower case, no trailing stop,
/// and both CRSs named in a mismatch.
impl fmt::Display for CrsResolution {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SameCrs => {
                f.write_str("the file and the document declare the same horizontal CRS")
            }
            Self::Refused { document, source } => write!(
                f,
                "the terrain file's horizontal CRS is {} and the document's is {}, so the \
                 terrain would land kilometres off; reproject the grid to {} (in QGIS, say) \
                 or clear the document's georeference and import again",
                source.name(),
                document.name(),
                document.name()
            ),
            Self::Undeclared { document } => write!(
                f,
                "the terrain file declares no horizontal CRS, so its grid was taken as {} as-is",
                document.name()
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

    /// Relative comparison. Projected coordinates reach 1e6 m, where f64 resolves
    /// ~1e-10 m, so an absolute tolerance would be testing the magnitude of the
    /// test data rather than the transform.
    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
    }

    fn close_point(a: DVec3, b: DVec3) -> bool {
        close(a.x, b.x) && close(a.y, b.y) && close(a.z, b.z)
    }

    fn crs() -> ProjectedCrs {
        ProjectedCrs::from_epsg(25832)
    }

    /// A realistic ETRS89/UTM32N site: a 1e6 m easting, a 6e6 m northing, rotated
    /// off grid north, at unit scale.
    fn utm32n() -> MapConversion {
        MapConversion::with_rotation(crs(), 512_345.678, 6_179_876.543, 42.5, 0.3, 1.0)
            .expect("a realistic georeference must be constructible")
    }

    fn model_points() -> [DVec3; 5] {
        [
            DVec3::ZERO,
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(0.0, 1.0, 0.0),
            DVec3::new(-37.5, 82.25, 12.0),
            // The far edge of the model domain (see D8).
            DVec3::new(1e4, -1e4, 1e3),
        ]
    }

    /// The defining property of a similarity: every distance is multiplied by
    /// exactly `scale`. This is what lets a tolerance stated in one frame mean
    /// something in the other.
    #[test]
    fn the_conversion_scales_every_distance_by_exactly_the_scale_factor() {
        for scale in [0.5, 1.0, 0.999_6, 3.280_839_895_013_123] {
            let conversion =
                MapConversion::with_rotation(crs(), 1e6, 6e6, 10.0, 0.7, scale).expect("valid");
            let points = model_points();
            for (i, &a) in points.iter().enumerate() {
                for &b in &points[i + 1..] {
                    let model_distance = (b - a).length();
                    let map_distance =
                        (conversion.map_from_model(b) - conversion.map_from_model(a)).length();
                    assert!(
                        close(map_distance, scale * model_distance),
                        "scale {scale}: {model_distance} -> {map_distance}"
                    );
                }
            }
        }
    }

    /// A similarity preserves angles. If it did not, a right angle in the model
    /// would not be a right angle on the survey drawing.
    #[test]
    fn the_conversion_preserves_angles() {
        let conversion = utm32n();
        let origin = DVec3::new(3.0, -4.0, 5.0);
        let arms = [
            DVec3::X,
            DVec3::Y,
            DVec3::Z,
            DVec3::new(1.0, 2.0, 3.0).normalize(),
        ];
        let mapped_origin = conversion.map_from_model(origin);
        for (i, &u) in arms.iter().enumerate() {
            for &v in &arms[i + 1..] {
                let before = u.angle_between(v);
                let after = (conversion.map_from_model(origin + v) - mapped_origin)
                    .angle_between(conversion.map_from_model(origin + u) - mapped_origin);
                assert!(close(before, after), "{before} != {after}");
            }
        }
    }

    /// Round trip, at realistic survey magnitudes. The relative bound is the point:
    /// this is the accuracy D8 gives up by converting, and it is why the model does
    /// not store projected coordinates.
    #[test]
    fn model_to_map_and_back_recovers_the_point() {
        for conversion in [
            utm32n(),
            MapConversion::new(crs(), 0.0, 0.0, 0.0, 1.0, 0.0, 1.0).expect("identity"),
            MapConversion::with_rotation(crs(), -1e5, 2e5, -30.0, -2.1, 0.5).expect("valid"),
        ] {
            for point in model_points() {
                let there = conversion.map_from_model(point);
                let back = conversion.model_from_map(there);
                assert!(close_point(back, point), "{point} -> {there} -> {back}");
            }
        }
    }

    /// And the other direction, starting from projected coordinates as an importer
    /// would.
    #[test]
    fn map_to_model_and_back_recovers_the_coordinate() {
        let conversion = utm32n();
        for point in [
            DVec3::new(512_345.678, 6_179_876.543, 42.5),
            DVec3::new(512_400.0, 6_179_900.0, 51.25),
            DVec3::new(500_000.0, 6_180_000.0, 0.0),
        ] {
            let model = conversion.model_from_map(point);
            let back = conversion.map_from_model(model);
            assert!(close_point(back, point), "{point} -> {model} -> {back}");
        }
    }

    /// The unrotated, unscaled, unshifted conversion is the identity. A transform
    /// that quietly reorders or flips axes would still pass a round-trip test, so
    /// this pins the actual mapping: model +X to easting, model +Y to northing,
    /// model +Z to height.
    #[test]
    fn the_null_conversion_is_the_identity_and_fixes_the_axis_mapping() {
        let identity = MapConversion::new(crs(), 0.0, 0.0, 0.0, 1.0, 0.0, 1.0).expect("valid");
        for point in model_points() {
            assert_eq!(identity.map_from_model(point), point);
            assert_eq!(identity.model_from_map(point), point);
        }
        assert_eq!(identity.rotation(), 0.0);

        // Z-up, right-handed (`AGENTS.md` invariant 5): +X is east, +Y is north.
        let offset = MapConversion::new(crs(), 100.0, 200.0, 300.0, 1.0, 0.0, 1.0).expect("valid");
        assert_eq!(
            offset.map_from_model(DVec3::ZERO),
            DVec3::new(100.0, 200.0, 300.0)
        );
        assert_eq!(
            offset.map_from_model(DVec3::X),
            DVec3::new(101.0, 200.0, 300.0)
        );
        assert_eq!(
            offset.map_from_model(DVec3::Y),
            DVec3::new(100.0, 201.0, 300.0)
        );
        assert_eq!(
            offset.map_from_model(DVec3::Z),
            DVec3::new(100.0, 200.0, 301.0)
        );
    }

    /// The rotation is about **+Z only**: height is a translation and a scale, never
    /// a rotation. A conversion that tilted the model would put a level's elevation
    /// at a different height depending on where on site it was measured.
    #[test]
    fn rotation_is_about_the_vertical_axis_alone() {
        let conversion =
            MapConversion::with_rotation(crs(), 1e6, 6e6, 25.0, FRAC_PI_2, 1.0).expect("valid");
        // A quarter turn: model +X becomes grid north, model +Y becomes grid west.
        let origin = conversion.map_from_model(DVec3::ZERO);
        assert!(close_point(
            conversion.map_from_model(DVec3::X) - origin,
            DVec3::Y
        ));
        assert!(close_point(
            conversion.map_from_model(DVec3::Y) - origin,
            -DVec3::X
        ));
        // Z is untouched by the rotation at any angle.
        for rotation in [0.0, 0.3, FRAC_PI_4, FRAC_PI_2, PI, -1.7] {
            let conversion =
                MapConversion::with_rotation(crs(), 0.0, 0.0, 0.0, rotation, 1.0).expect("valid");
            for z in [-10.0, 0.0, 3.5] {
                assert_eq!(conversion.map_from_model(DVec3::new(0.0, 0.0, z)).z, z);
            }
        }
    }

    /// The hazard the type-level note describes. IFC's axis attributes are
    /// components, not a unit vector, so a file may carry `(3, 4)`. If the length
    /// were not divided out it would multiply into the transform and scale the whole
    /// site by 5.
    #[test]
    fn the_axis_pairs_length_does_not_leak_into_the_transform() {
        let unit = MapConversion::new(crs(), 1e6, 6e6, 0.0, 0.6, 0.8, 1.0).expect("valid");
        let scaled = MapConversion::new(crs(), 1e6, 6e6, 0.0, 3.0, 4.0, 1.0).expect("valid");
        let tiny = MapConversion::new(crs(), 1e6, 6e6, 0.0, 6e-9, 8e-9, 1.0).expect("valid");
        // Far outside any plausible file, and the reason `basis` uses `hypot`: a
        // `sqrt(a * a + b * b)` normalisation overflows here and reports no usable
        // direction, which `kernel::tol` documents as a real limit of
        // `DVec3::length`. This module does not inherit it.
        let huge = MapConversion::new(crs(), 1e6, 6e6, 0.0, 3e200, 4e200, 1.0).expect("valid");

        for point in model_points() {
            let expected = unit.map_from_model(point);
            assert!(
                close_point(scaled.map_from_model(point), expected),
                "(3, 4)"
            );
            assert!(
                close_point(tiny.map_from_model(point), expected),
                "(6e-9, 8e-9)"
            );
            assert!(
                close_point(huge.map_from_model(point), expected),
                "(3e200, 4e200)"
            );
        }
        assert!(close(scaled.rotation(), unit.rotation()));
        // The stored numbers are preserved, so an export round-trips what it read.
        assert_eq!(scaled.x_axis_abscissa(), 3.0);
        assert_eq!(scaled.x_axis_ordinate(), 4.0);
        assert!(close(scaled.basis().expect("usable").0, 0.6));
        assert!(close(scaled.basis().expect("usable").1, 0.8));
    }

    #[test]
    fn rotation_round_trips_through_the_axis_pair() {
        // Endpoints excluded: at exactly pi the sign of `atan2` on the returned
        // branch is a boundary case, and at -pi the round trip legitimately lands
        // on +pi. The claim here is about the interior.
        for rotation in [0.0, 0.3, FRAC_PI_4, FRAC_PI_2, 2.0, -0.3, -FRAC_PI_2, -3.0] {
            let conversion =
                MapConversion::with_rotation(crs(), 0.0, 0.0, 0.0, rotation, 1.0).expect("valid");
            assert!(
                close(conversion.rotation(), rotation),
                "{rotation} -> {}",
                conversion.rotation()
            );
        }
    }

    /// `(0, 0)` specifies no rotation at all, and a pair whose length overflows
    /// even `hypot` has no direction this code can recover. Both fail closed rather
    /// than producing a `NaN` transform that would quietly poison every exported
    /// coordinate.
    #[test]
    fn a_conversion_with_no_usable_axis_direction_is_rejected() {
        for (abscissa, ordinate) in [(0.0, 0.0), (-0.0, 0.0), (0.0, -0.0), (f64::MAX, f64::MAX)] {
            assert!(
                MapConversion::new(crs(), 0.0, 0.0, 0.0, abscissa, ordinate, 1.0).is_none(),
                "({abscissa}, {ordinate}) must be rejected"
            );
        }
        // But a merely extreme pair is usable, since `hypot` does not square.
        assert!(MapConversion::new(crs(), 0.0, 0.0, 0.0, 1e-200, 1e-200, 1.0).is_some());
        assert!(MapConversion::new(crs(), 0.0, 0.0, 0.0, 1e200, 1e200, 1.0).is_some());
    }

    /// A non-positive scale is not a similarity: zero collapses the site to a point
    /// and negative mirrors it, which would turn a right-handed model into a
    /// left-handed one without saying so.
    #[test]
    fn a_non_positive_or_non_finite_scale_is_rejected() {
        for scale in [0.0, -1.0, -0.5, f64::NAN, f64::INFINITY] {
            assert!(
                MapConversion::new(crs(), 0.0, 0.0, 0.0, 1.0, 0.0, scale).is_none(),
                "scale {scale} must be rejected"
            );
        }
        assert!(MapConversion::new(crs(), 0.0, 0.0, 0.0, 1.0, 0.0, 1e-6).is_some());
    }

    #[test]
    fn non_finite_fields_are_rejected() {
        let bad = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY];
        for value in bad {
            assert!(MapConversion::new(crs(), value, 0.0, 0.0, 1.0, 0.0, 1.0).is_none());
            assert!(MapConversion::new(crs(), 0.0, value, 0.0, 1.0, 0.0, 1.0).is_none());
            assert!(MapConversion::new(crs(), 0.0, 0.0, value, 1.0, 0.0, 1.0).is_none());
            assert!(MapConversion::new(crs(), 0.0, 0.0, 0.0, value, 0.0, 1.0).is_none());
            assert!(MapConversion::new(crs(), 0.0, 0.0, 0.0, 1.0, value, 1.0).is_none());
            assert!(MapConversion::with_rotation(crs(), 0.0, 0.0, 0.0, value, 1.0).is_none());
        }
    }

    /// Every conversion that exists has a usable basis, so `map_from_model` never
    /// has to invent one. This pins the constructor's guarantee rather than the
    /// fallback.
    #[test]
    fn every_constructible_conversion_has_a_usable_basis() {
        for conversion in [
            utm32n(),
            MapConversion::new(crs(), 0.0, 0.0, 0.0, 1.0, 0.0, 1.0).expect("valid"),
            MapConversion::new(crs(), 1e6, 6e6, 0.0, 3.0, 4.0, 0.999_6).expect("valid"),
        ] {
            let (cos, sin) = conversion.basis().expect("constructible implies usable");
            assert!(close(cos * cos + sin * sin, 1.0), "the basis must be unit");
        }
    }

    /// Survey magnitude belongs to the conversion, not to the model — the D8
    /// invariant stated in the only place it can be measured. A 1e6 m easting is
    /// reachable in projected space while the model coordinate that produced it
    /// stays inside the ±1e4 m band where the kernel's tolerances are meaningful.
    #[test]
    fn survey_magnitude_lives_in_the_conversion_not_in_the_model() {
        let conversion = utm32n();
        let model = DVec3::new(12.5, -8.0, 3.0);
        let map = conversion.map_from_model(model);
        assert!(
            map.x > 5e5 && map.y > 6e6,
            "projected space is large: {map}"
        );
        assert!(
            model.length() < 1e4,
            "and the model coordinate stays small: {model}"
        );
        // f64 at 6e6 m resolves ~1e-9 m, so the 1e-7 m linear tolerance would sit
        // barely two orders above the noise floor if these coordinates were stored,
        // against five orders of margin inside the ±1e4 m model domain.
        let resolution_at = |magnitude: f64| magnitude.abs() * f64::EPSILON;
        assert!(resolution_at(map.y) > 1e-10 && resolution_at(map.y) < 1e-8);
        assert!(resolution_at(1e4) < 1e-11);
    }

    #[test]
    fn an_epsg_name_and_its_code_cannot_disagree() {
        let from_code = ProjectedCrs::from_epsg(25832);
        assert_eq!(from_code.name(), "EPSG:25832");
        assert_eq!(from_code.epsg(), Some(25832));
        // Naming it back yields the same CRS, so import and export agree.
        assert_eq!(ProjectedCrs::named("EPSG:25832"), from_code);
        assert_eq!(ProjectedCrs::named("epsg:25832").epsg(), Some(25832));
        assert_eq!(ProjectedCrs::named("EPSG:27700").epsg(), Some(27700));
    }

    /// A local engineering grid has no EPSG identity, and that is a legitimate
    /// state rather than a missing value to be guessed at.
    #[test]
    fn a_name_that_is_not_an_epsg_code_has_no_code() {
        for name in [
            "Site Grid",
            "",
            "EPSG:",
            "EPSG:25832 (ETRS89 / UTM 32N)",
            "EPSG-25832",
            "EPSG:abc",
            "EPSG: 25832",
            "25832",
            // `u32::from_str` accepts a leading `+`, so without the explicit
            // digit check this one would parse. A CRS name is matched, not
            // interpreted — no IFC file writes `EPSG:+25832`, and accepting a
            // spelling is far harder to withdraw later than to add (**D12**).
            "EPSG:+25832",
            "EPSG:-25832",
            // Beyond u32, so not a code this type can carry. Rejected rather than
            // truncated.
            "EPSG:99999999999",
        ] {
            let crs = ProjectedCrs::named(name);
            assert_eq!(crs.epsg(), None, "{name:?} must not yield a code");
            assert_eq!(crs.name(), name, "the name is preserved verbatim");
        }
    }

    // -- the vertical datum: the field, and the rule that reads it (`F9c`) ---

    /// Nothing declares a datum unless something declared one: every
    /// constructor that predates the field leaves it **absent**, which is
    /// what lets the resolution rule read `None` as *not recorded* rather
    /// than as a guess at sea level. This is `every_element_starts_at_the_
    /// identity`'s argument at one field: a default that invented a value
    /// would be indistinguishable from a declaration.
    #[test]
    fn no_conversion_has_a_datum_unless_one_was_declared() {
        for conversion in [
            utm32n(),
            MapConversion::new(crs(), 0.0, 0.0, 0.0, 1.0, 0.0, 1.0).expect("valid"),
            MapConversion::with_rotation(crs(), 1e6, 6e6, 10.0, 0.7, 0.999_6).expect("valid"),
        ] {
            assert_eq!(conversion.vertical_datum(), None);
        }

        let declared = utm32n().with_vertical_datum(VerticalDatum::named("RH2000"));
        assert_eq!(
            declared.vertical_datum().map(VerticalDatum::name),
            Some("RH2000")
        );
        // And the declaration moves nothing else: the similarity is the one
        // it was built with, field for field.
        let mut expected = utm32n();
        expected.vertical_datum = Some(VerticalDatum::named("RH2000"));
        assert_eq!(declared, expected);
        assert_eq!(
            declared.map_from_model(DVec3::new(1.0, 2.0, 3.0)),
            utm32n().map_from_model(DVec3::new(1.0, 2.0, 3.0))
        );
    }

    /// The name is stored verbatim — the codec round-trips what it was
    /// handed — and the one comparison that must not be verbatim is the rule's
    /// equality, which is spelled `same_as` and not smuggled into a stored
    /// normal form.
    #[test]
    fn a_datum_name_is_verbatim_but_equality_is_not() {
        let datum = VerticalDatum::named("  RH2000 ");
        assert_eq!(datum.name(), "  RH2000 ", "the bytes are kept");
        assert!(datum.same_as(&VerticalDatum::named("RH2000")));
        assert!(datum.same_as(&VerticalDatum::named("rh2000")));
        assert!(!datum.same_as(&VerticalDatum::named("RHB70")));
        // An alias the registry did not state is not an equality: the two
        // spellings name one EPSG code, but `same_as` is not a reprojection
        // authority and will not guess it.
        assert!(!VerticalDatum::named("RH2000").same_as(&VerticalDatum::named("EPSG:5613")));
    }

    /// Branch (a): the two sides declare **one** datum and z passes through —
    /// with the case/whitespace latitude `same_as` defines, because a refusal
    /// here would send the user down the offset path for a match that was
    /// there.
    #[test]
    fn the_same_declared_datum_passes_heights_through() {
        let document = utm32n().with_vertical_datum(VerticalDatum::named("RH2000"));
        for source in ["RH2000", "rh2000", " RH2000 "] {
            let resolution = document.resolve_vertical_datum(Some(&VerticalDatum::named(source)));
            assert_eq!(
                resolution,
                DatumResolution::SameDatum,
                "{source:?} is the document's own datum"
            );
            assert_eq!(resolution.offset(), None, "no shift is applied");
            assert!(resolution.permits_import());
        }
    }

    /// Branch (b): two declared, different datums the registry holds a
    /// constant for — the offset applies, in metres, in **both** directions,
    /// and it is still a *deliberate* reprojection: a named, finite number
    /// the import record states.
    #[test]
    fn a_known_datum_pair_applies_its_recorded_offset() {
        let document = utm32n().with_vertical_datum(VerticalDatum::named("RH2000"));
        let source = VerticalDatum::named("RHB70");
        let resolution = document.resolve_vertical_datum(Some(&source));
        let DatumResolution::Offset(delta) = resolution else {
            panic!("RH2000/RHB70 is a recorded pair: {resolution:?}");
        };
        assert_eq!(delta, 0.0, "the declared identity offset");
        assert!(resolution.permits_import());

        // Symmetric: the same pair read the other way negates the offset.
        let backwards = utm32n()
            .with_vertical_datum(VerticalDatum::named("RHB70"))
            .resolve_vertical_datum(Some(&VerticalDatum::named("RH2000")));
        assert_eq!(backwards, DatumResolution::Offset(-0.0));

        // Case/space latitude reaches the table too.
        let loose = utm32n()
            .with_vertical_datum(VerticalDatum::named("rh2000"))
            .resolve_vertical_datum(Some(&VerticalDatum::named(" rhb70")));
        assert_eq!(loose, DatumResolution::Offset(0.0));
    }

    /// The table-level invariants the evidence bar is enforced by, where
    /// construction can enforce them (TOOL-254): each pair is stored **once**
    /// and `known_offset` is symmetric, so a proposal that duplicated a row
    /// or recorded one direction only fails here rather than at an import.
    #[test]
    fn the_offset_table_stores_each_pair_once_and_reads_symmetrically() {
        // One row per pair: no two rows name the same pair in either order,
        // under the same comparison the lookup uses (`VerticalDatum::same_as`).
        // A duplicated row is not redundant — `find_map` returns the first
        // match, so the second row's offset would be silently unread.
        for (i, &(a1, b1, _)) in KNOWN_DATUM_OFFSETS.iter().enumerate() {
            for &(a2, b2, _) in &KNOWN_DATUM_OFFSETS[i + 1..] {
                let same_pair = (VerticalDatum::named(a1).same_as(&VerticalDatum::named(a2))
                    && VerticalDatum::named(b1).same_as(&VerticalDatum::named(b2)))
                    || (VerticalDatum::named(a1).same_as(&VerticalDatum::named(b2))
                        && VerticalDatum::named(b1).same_as(&VerticalDatum::named(a2)));
                assert!(
                    !same_pair,
                    "the pair ({a1}, {b1}) is stored more than once, as ({a2}, {b2})"
                );
            }
        }

        // Symmetry: with `a + δ = b` recorded once, the reverse read is -δ,
        // for every row — a table that returned `None` one way would make an
        // import's answer depend on which side happened to be the document.
        for &(a, b, delta) in KNOWN_DATUM_OFFSETS {
            let a = VerticalDatum::named(a);
            let b = VerticalDatum::named(b);
            assert_eq!(known_offset(&a, &b), Some(delta), "({a:?} -> {b:?})");
            assert_eq!(known_offset(&b, &a), Some(-delta), "({b:?} -> {a:?})");
            assert!(delta.is_finite(), "a recorded offset is a literal");
        }
    }

    /// Branch (c): two declared, different datums the registry does **not**
    /// know — the refusal, with both names in it. This is the branch the
    /// whole field exists for: the silent alternative is the tens-of-metres
    /// shift no one traces back.
    #[test]
    fn an_unknown_datum_pair_refuses_and_names_both_sides() {
        let document = utm32n().with_vertical_datum(VerticalDatum::named("RH2000"));
        let source = VerticalDatum::named("EPSG:5703"); // NAVD88 — no constant known
        let resolution = document.resolve_vertical_datum(Some(&source));
        let DatumResolution::Refused { document, source } = &resolution else {
            panic!("an unrecorded pair must refuse: {resolution:?}");
        };
        assert_eq!(document.name(), "RH2000");
        assert_eq!(source.name(), "EPSG:5703");
        assert!(!resolution.permits_import());
        assert_eq!(resolution.offset(), None);

        let text = resolution.to_string();
        assert!(
            text.contains("RH2000"),
            "the document's datum is named: {text}"
        );
        assert!(
            text.contains("EPSG:5703"),
            "the source's datum is named: {text}"
        );
        assert!(!text.ends_with('.'), "a fragment, not a sentence: {text}");
    }

    /// The fourth combination: either side silent. Heights pass through —
    /// an `.asc` carries no datum and refusing the import would refuse the
    /// format — but **surfaced**, as a distinct variant: "the same,
    /// declared" and "unknown, passed through" are one number and two facts,
    /// and the import record states which it was, and from which side the
    /// declaration was missing.
    #[test]
    fn an_undeclared_side_passes_through_and_says_so() {
        let declared_doc = utm32n().with_vertical_datum(VerticalDatum::named("RH2000"));
        let bare_doc = utm32n();

        // Document declared, source silent (the Lantmäteriet .asc case).
        let resolution = declared_doc.resolve_vertical_datum(None);
        assert_eq!(
            resolution,
            DatumResolution::Undeclared {
                document: Some(VerticalDatum::named("RH2000")),
                source: None,
            }
        );
        assert!(resolution.permits_import(), "passes through, surfaced");
        assert_eq!(resolution.offset(), None, "as-is: no invented shift");

        // Source declared, document silent.
        let resolution = bare_doc.resolve_vertical_datum(Some(&VerticalDatum::named("RH2000")));
        assert_eq!(
            resolution,
            DatumResolution::Undeclared {
                document: None,
                source: Some(VerticalDatum::named("RH2000")),
            }
        );
        assert!(resolution.permits_import());

        // Both silent — the pre-F9c document importing the .asc: still
        // surfaced, never folded into SameDatum.
        let resolution = bare_doc.resolve_vertical_datum(None);
        assert_eq!(
            resolution,
            DatumResolution::Undeclared {
                document: None,
                source: None,
            }
        );
        assert!(resolution.permits_import());
        assert_ne!(
            resolution,
            DatumResolution::SameDatum,
            "unknown is not 'the same'"
        );
    }

    // -- the horizontal CRS: the rule that reads a file's sidecar (`TOOL-143`) ---

    /// Two spellings of one CRS agree — trim/case latitude, a shared EPSG
    /// code, or a recorded alias — and two names that differ past those are
    /// two CRSs. The vertical rule's `same_as` note owns the reason an
    /// alias the registry did not state is not an equality.
    #[test]
    fn the_same_crs_is_recognised_across_spellings() {
        // Case/space latitude.
        assert!(ProjectedCrs::named("EPSG:3011").same_crs_as(&ProjectedCrs::named("epsg:3011")));
        assert!(ProjectedCrs::named(" SWEREF99 18 00 ")
            .same_crs_as(&ProjectedCrs::named("sweref99 18 00")));
        // A shared code: `from_epsg` and its canonical name are one CRS by
        // construction (`an_epsg_name_and_its_code_cannot_disagree`).
        assert!(ProjectedCrs::from_epsg(3011).same_crs_as(&ProjectedCrs::named("EPSG:3011")));
        // The recorded alias: a `.prj` sidecar's root name against the code
        // a document's `Crs=` types — the match the guard exists to
        // *recognise*, because a refusal here sends the user to fix a match
        // that was there.
        assert!(
            ProjectedCrs::named("SWEREF99 18 00").same_crs_as(&ProjectedCrs::named("EPSG:3011"))
        );
        assert!(
            ProjectedCrs::named("EPSG:3011").same_crs_as(&ProjectedCrs::named("SWEREF99 18 00"))
        );
        assert!(ProjectedCrs::named("sweref99 18 00").same_crs_as(&ProjectedCrs::from_epsg(3011)));
        // And two names that differ past those are two CRSs: a guessed
        // equality is the silent-kilometres failure the guard forbids.
        assert!(
            !ProjectedCrs::named("SWEREF99 18 00").same_crs_as(&ProjectedCrs::named("RT90 0 gon"))
        );
        assert!(
            !ProjectedCrs::named("SWEREF99 18 00").same_crs_as(&ProjectedCrs::named("EPSG:3022"))
        );
        assert!(!ProjectedCrs::named("Site Grid").same_crs_as(&ProjectedCrs::named("EPSG:3011")));
        assert!(
            !ProjectedCrs::named("SWEREF99 18 00").same_crs_as(&ProjectedCrs::named("SWEREF99 TM"))
        );
        // Two unparseable names that merely differ agree on nothing.
        assert!(!ProjectedCrs::named("Grid A").same_crs_as(&ProjectedCrs::named("Grid B")));
    }

    /// Branch (a): the file and the document declare **one** CRS and the
    /// grid lands verbatim — with the alias latitude, because a sidecar's
    /// `"SWEREF99 18 00"` against the document's `EPSG:3011` is this
    /// branch, not a refusal.
    #[test]
    fn the_same_declared_crs_lands_the_grid_verbatim() {
        let document = MapConversion::with_rotation(
            ProjectedCrs::named("EPSG:3011"),
            658_000.0,
            6_582_000.0,
            42.5,
            0.0,
            1.0,
        )
        .expect("a realistic Stockholm georeference");
        for source in ["EPSG:3011", "epsg:3011", "SWEREF99 18 00", "sweref99 18 00"] {
            let resolution = document.resolve_horizontal_crs(Some(&ProjectedCrs::named(source)));
            assert_eq!(resolution, CrsResolution::SameCrs, "{source:?}");
            assert!(resolution.permits_import());
        }
    }

    /// Branch (b): two declared, **different** CRSs — the refusal, with
    /// both named and the fix stated. This is the branch the whole rule
    /// exists for: an RT90 document importing a SWEREF grid is kilometres
    /// of silent shift if it lands.
    #[test]
    fn a_different_declared_crs_refuses_and_names_both_sides() {
        let rt90_document = MapConversion::with_rotation(
            ProjectedCrs::named("RT90 0 gon"),
            658_000.0,
            6_582_000.0,
            42.5,
            0.0,
            1.0,
        )
        .expect("a realistic georeference");
        let source = ProjectedCrs::named("EPSG:3011"); // SWEREF99 18 00
        let resolution = rt90_document.resolve_horizontal_crs(Some(&source));
        let CrsResolution::Refused { document, source } = &resolution else {
            panic!("a different declared CRS must refuse: {resolution:?}");
        };
        assert_eq!(document.name(), "RT90 0 gon");
        assert_eq!(source.name(), "EPSG:3011");
        assert!(!resolution.permits_import());

        let text = resolution.to_string();
        assert!(
            text.contains("RT90 0 gon"),
            "the document's CRS is named: {text}"
        );
        assert!(
            text.contains("EPSG:3011"),
            "the file's CRS is named: {text}"
        );
        assert!(
            text.contains("reproject"),
            "the fix is stated, not the shift applied: {text}"
        );
        assert!(!text.ends_with('.'), "a fragment, not a sentence: {text}");
    }

    /// The third combination: the file declares nothing (a bare `.asc`).
    /// The import proceeds — refusing it would refuse the format — but
    /// **surfaced**, as a distinct variant: "the same, declared" and
    /// "unknown, taken as-is" are one placement and two facts, and the
    /// import record states which it was.
    #[test]
    fn an_undeclared_source_lands_verbatim_and_says_so() {
        let document = MapConversion::with_rotation(
            ProjectedCrs::named("EPSG:3011"),
            658_000.0,
            6_582_000.0,
            42.5,
            0.0,
            1.0,
        )
        .expect("a realistic Stockholm georeference");
        let resolution = document.resolve_horizontal_crs(None);
        let CrsResolution::Undeclared { document: named } = &resolution else {
            panic!("a silent source surfaces Undeclared: {resolution:?}");
        };
        assert_eq!(named.name(), "EPSG:3011");
        assert!(resolution.permits_import(), "proceeds, surfaced");
        assert_ne!(
            resolution,
            CrsResolution::SameCrs,
            "unknown is not 'the same'"
        );
        let text = resolution.to_string();
        assert!(
            text.contains("no horizontal CRS") && text.contains("EPSG:3011"),
            "the record says what the grid was taken to be in: {text}"
        );
    }
}
