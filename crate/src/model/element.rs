//! Building elements and their IFC-aligned classification. Task `0.6`.
//!
//! An [`Element`] is the semantic half of an object: what it *is* (a wall, a slab),
//! which level it belongs to, what properties it carries, and which solid in the
//! kernel realises it. The geometry itself stays in `kernel::topo` — the two are
//! joined by id, never by containment, so a rebuild of the geometry does not
//! rewrite the semantics and a property edit does not invalidate a tessellation.
//!
//! The **voiding relation** (`Opening -> host`) is modelled now, as `PLAN.md`
//! requires, even though the boolean that realises it geometrically is Phase 6.
//! That ordering is deliberate: IFC keeps the relationship
//! (`IfcRelVoidsElement`) separate from the subtraction, so an opening is a
//! first-class element with a position and properties whether or not the hole has
//! been cut yet. Modelling it later would mean rewriting every element that had
//! meanwhile been given an ad-hoc "has a hole" flag.
//!
//! **It is not stored here.** Until task `0.6d` an element carried the relation as
//! two fields — `host` and `openings` — and only [`super::Document`] could write
//! them, because an edge cannot be maintained from one end. That reasoning was
//! right and its conclusion is stronger than the storage was: an edge is not a
//! property of either endpoint, so it now lives in the document's
//! [`Relations`](super::Relation) store, keyed by [`RelationKind`](super::RelationKind).
//! What `element.rs` keeps is the *rule* — [`ElementClass::is_void`] and
//! [`ElementClass::can_host_openings`] say which pairs may be joined, and
//! `Document` asks them.
//!
//! The level reference is the one cross-reference still held here, and it stays:
//! a [`super::LevelId`] is not an [`super::ElementId`], so it is not an edge the
//! relation store can express. Its setter remains crate-private for the same
//! reason the relation's was.
//!
//! ## Whose geometry is it? ([`Provenance`], task `0.6b`)
//!
//! Decision **D25** makes Aurora one product with two object kinds, and the whole
//! of the difference lands on one question: is an element's solid *authored* by the
//! user or *derived* by regeneration from parameters? [`Provenance`] records the
//! answer, and [`Element::set_solid`] enforces it — an authored solid is the user's
//! to edit, a derived one is regeneration's to replace wholesale, so a hand-edit of
//! a derived solid would be silently discarded by the next rebuild. Refusing it is
//! the only honest answer available before that rebuild exists.
//!
//! The parametric layer itself — element types, parameters, materials — is
//! **Phase 7**, and task `7.0` lands its first slice here: a derived element may
//! now carry the [`Recipe`] that rebuilds its solid, and
//! [`regen`](super::regen) replays it. Everything else of that layer is still
//! ahead. Nothing in the crate *mints* a derived element yet — the door
//! [`super::Document`] would need is a row of its own — so nothing changes
//! behaviour today.
//!
//! ## Where is it? ([`Placement`], task `0.6c`)
//!
//! The other half of D25's shape: a parametric element is defined in *its own*
//! frame and *placed*. [`Placement`] is that frame, and it is the field IFC calls
//! `IfcLocalPlacement`. As with [`Provenance`], the field lands before Phase 3's
//! six drawing tools mint elements — added afterwards, all six get revisited —
//! and as with [`Provenance`], **nothing applies it yet**: every element starts at
//! [`Placement::identity`], so no stored coordinate moves.
//!
//! ## What is it called, and what colour is it? (task `F0a`, **P5**)
//!
//! Both answers were render-mirror state — a `label` and a `color` on
//! [`DocumentSolid`](crate::geometry::draw::DocumentSolid), a cache keyed by
//! [`SolidId`] with no element behind it, since nothing there mints one yet. A
//! cache is not a document, so
//! the first save would have written a file that silently dropped what the user
//! typed and what the user picked. `PERSISTENCE.md`'s **P5** moves both here
//! *before* the encoder exists, because the alternative is discovering it
//! afterwards, in a released format, one migration too late.
//!
//! The label needed no new field: [`Element::name`] has held it since `0.6`. What
//! it needed was to be **declared** the single source of truth, so the chrome's
//! copy becomes a display cache rebuilt from the model — which is `F2`'s work,
//! not this row's.
//!
//! The colour is [`Element::color_override`], and the word in that name is the
//! whole of its contract: it is **one input to appearance, never the resolved
//! answer**. That is D20's rule for `visible` applied to the second channel, and
//! it is what lets Phase 7's materials — and any later layer — resolve *over* it
//! additively instead of fighting it. Nothing resolves anything today.
//!
//! The *encoding* those bytes carry is defined there too — sRGB colour, linear
//! alpha (D51) — so the decode that undoes it is [`srgb_bytes_to_linear`], in
//! this file, beside the definition rather than inside whichever consumer needed
//! it first (`F4d`). The render mirror and every exporter call that one
//! function; two copies of a transfer function are two answers to "what colour
//! did the user pick".
//!
//! ## Can it be seen? ([`DisplayState`], task `2.3`)
//!
//! Visibility is **document state**, not scene state, and the argument is not
//! about tidiness. `scene.rs` and `renderer.rs` are `#[cfg(target_arch =
//! "wasm32")]`, so a flag stored there is invisible to `cargo test` — this repo's
//! guarantees live in the host suite. And `1.2` records undo as one `Snapshot`
//! per completed command, so a hide that lived only in the scene would be
//! silently skipped by Ctrl-Z: invisible until a user hides something and undoes
//! it. Rhino restores hidden state on undo, and the flag being a field of a
//! `Clone + PartialEq` element is the whole of what makes that work.
//!
//! [`DisplayState`] is the *bundle* the render mirror reads, and it exists so
//! that a mirror refresh cannot learn one display channel and forget the other —
//! see its own documentation.

use std::fmt;

use glam::DVec3;

use crate::cplane::CPlane;
use crate::kernel::topo::id::FeatureId;
use crate::kernel::topo::SolidId;

use super::property::PropertySet;
use super::DrawnCurveId;

/// What kind of thing an element is, aligned with IFC 4.
///
/// A closed set rather than a free-form string, because the class decides real
/// behaviour — whether an element can be voided, whether it is physical, which
/// IFC entity it exports as. A string would push every one of those decisions to
/// the call site, where it would be spelled slightly differently each time.
///
/// [`ElementClass::Generic`] is the escape hatch for anything unclassified, so an
/// import never has to invent a classification it was not given. Adding a variant
/// later is additive; that is why the exhaustive checks below go through
/// [`ElementClass::ALL`] rather than being written out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ElementClass {
    /// `IfcWall`.
    Wall,
    /// `IfcSlab` — a floor, a roof deck, a landing.
    Slab,
    /// `IfcColumn`.
    Column,
    /// `IfcBeam`.
    Beam,
    /// `IfcRoof`.
    Roof,
    /// `IfcOpeningElement` — a void in a host element, not a physical thing. This
    /// is the only class that participates in the voiding relation as the void.
    Opening,
    /// `IfcSpace` — a bounded volume (a room), not a physical thing.
    Space,
    /// `IfcSite` — the ground a project sits on, as an element: imported
    /// terrain (a DEM surface) is this, never a Wall/Slab/Proxy (task `F9c`).
    Site,
    /// `IfcDoor` — the element that *fills* an opening, not the opening
    /// itself: IFC keeps the hole (`IfcOpeningElement`, voiding its host) and
    /// what closes it (`IfcDoor`, joined to the hole by `IfcRelFillsElement`)
    /// as two entities, and the filling relation
    /// ([`RelationKind::Fills`](super::RelationKind), task `TOOL-216`) is what
    /// joins this to one. Until task `TOOL-215` a "door" was only ever the
    /// void it leaves; this is the other half of the pair, physical matter the
    /// schedule lists. Early-design scope, per the brief: no swing semantics,
    /// no type operation — those are a follow-on row, and the class is
    /// deliberately not where they would live anyway (`IfcDoorTypeOperationEnum`
    /// belongs to the parametric layer, Phase 7).
    Door,
    /// `IfcWindow` — the other filling element, on exactly `Door`'s rule: a
    /// physical element joined to its opening by `IfcRelFillsElement`, not a
    /// void and not a host.
    Window,
    /// `IfcBuildingElementProxy` — classified as nothing more specific.
    Generic,
}

impl ElementClass {
    /// Every class. Adding a variant without extending this makes the exhaustive
    /// tests fail, which is the intent.
    pub const ALL: [Self; 11] = [
        Self::Wall,
        Self::Slab,
        Self::Column,
        Self::Beam,
        Self::Roof,
        Self::Opening,
        Self::Space,
        Self::Site,
        Self::Door,
        Self::Window,
        Self::Generic,
    ];

    /// The IFC 4 entity this class exports as.
    ///
    /// Pinned here rather than in an exporter so the mapping is one fact in one
    /// place: the export, the property-set naming convention and any IFC import all
    /// need to agree on it.
    pub const fn ifc_type(&self) -> &'static str {
        match self {
            Self::Wall => "IfcWall",
            Self::Slab => "IfcSlab",
            Self::Column => "IfcColumn",
            Self::Beam => "IfcBeam",
            Self::Roof => "IfcRoof",
            Self::Opening => "IfcOpeningElement",
            Self::Space => "IfcSpace",
            Self::Site => "IfcSite",
            Self::Door => "IfcDoor",
            Self::Window => "IfcWindow",
            Self::Generic => "IfcBuildingElementProxy",
        }
    }

    /// Whether this class is a void that subtracts from a host.
    pub const fn is_void(&self) -> bool {
        matches!(self, Self::Opening)
    }

    /// Whether this class denotes physical, built matter.
    ///
    /// An opening is an absence and a space is a bounded volume of air; neither has
    /// material, and neither should appear in a material takeoff. This is IFC's own
    /// split — `IfcOpeningElement` is a feature subtraction and `IfcSpace` is a
    /// spatial structure element, and neither is an `IfcBuildingElement`.
    ///
    /// A [`Site`](Self::Site) is physical: `IfcSite` is an `IfcElement` with a
    /// shape, the ground a project stands on is a thing a section cut passes
    /// through, and an imported terrain surface belongs in a takeoff of the
    /// site works. It is the one class here that is not an `IfcBuildingElement`
    /// and is still matter — the match excludes exactly the two absences.
    pub const fn is_physical(&self) -> bool {
        !matches!(self, Self::Opening | Self::Space)
    }

    /// Whether an [`ElementClass::Opening`] may be hosted in this class.
    ///
    /// Follows IFC: `IfcRelVoidsElement` relates an opening to an `IfcElement`. A
    /// space is not an `IfcElement`, so it cannot be voided — you do not cut a hole
    /// in a room, you bound it differently. An opening cannot host another opening
    /// either, which is what keeps the relation acyclic by construction rather than
    /// by a cycle check.
    ///
    /// This and [`ElementClass::is_void`] are the whole of the voiding relation's
    /// legality rule, and the document's store reads them through one predicate —
    /// see `RelationKind::permits` — so the rule is asked in exactly one place
    /// whether the caller is voiding or validating.
    pub const fn can_host_openings(&self) -> bool {
        self.is_physical()
    }

    /// Whether this class may **fill** an [`ElementClass::Opening`].
    ///
    /// The filling half of IFC's door/window contract (task `TOOL-216`): an
    /// `IfcDoor` or `IfcWindow` is joined to the `IfcOpeningElement` it closes by
    /// `IfcRelFillsElement`, and those are the only two classes that relation's
    /// legality admits — the same predicate-shape [`is_void`] gives the voiding
    /// relation, asked through the one place (`RelationKind::permits`) so the
    /// mutator and the validator cannot drift apart. A filling element is
    /// physical — it is the matter that closes the hole — but it is deliberately
    /// **not** a host and never a void: `can_host_openings` does not name it, and
    /// `is_physical`'s exclusion stays exactly the two absences.
    pub const fn can_fill_opening(&self) -> bool {
        matches!(self, Self::Door | Self::Window)
    }
}

/// Who owns an element's geometry: the user, or regeneration (**D25**).
///
/// This is the single place Aurora's two object kinds differ. Everything else — the
/// class, the level, the properties, the voiding relation — is identical for both,
/// which is why the distinction is one field here rather than two parallel types.
///
/// The rule is asymmetric and that asymmetry is the point:
///
/// - [`Provenance::Authored`] geometry is the user's. It may be edited, replaced or
///   detached at will, and nothing else will ever overwrite it. Every element the
///   crate creates today is authored.
/// - [`Provenance::Derived`] geometry is **regeneration's to replace wholesale**.
///   A hand-edit of it survives exactly until the next rebuild, so
///   [`Element::set_solid`] refuses one outright rather than accepting an edit it
///   knows will be discarded. The write path that *does* belong to regeneration is
///   Phase 7's to add, and adding it is additive; relaxing this refusal would not
///   be, which is why it is a refusal and not a warning.
///
/// [`Element::explode`] converts `Derived` to `Authored`. **There is no inverse**,
/// by construction: no method on [`Element`] sets this field back, and the only
/// other way to obtain `Derived` is [`Element::derived`], which mints a *new*
/// element rather than converting one.
///
/// **D12 — the payload the variant reserved is [`Recipe`], and task `7.0` built
/// it beside the variant rather than inside it.** The reservation was the right
/// call and the reasoning is unchanged — a `bool is_derived` would have had to be
/// replaced outright, where this is an addition — but the payload landed as
/// [`Element::recipe`] for a reason external to the design: `Provenance::Derived`
/// is matched as a **unit** variant in files `7.0` does not own, and the codec is
/// a separate row by that row's own instruction. `persist/doc.rs` maps the two
/// variants to a tag byte and back, and `persist/dump.rs` prints
/// `{:?}` of this enum as a document's provenance column; a payload here would
/// have been a compile error in the first and a silently changed dump format in
/// the second.
///
/// Nothing about D25 weakens for it. A recipe is reachable only through a derived
/// element ([`Element::derived_from`] is the only constructor that sets one),
/// [`Element::explode`] drops it with the ownership it belonged to, and no
/// authored element can hold one. Moving it inside the variant later is a change
/// to this file and to the codec row, not to any caller of
/// [`Provenance::is_derived`].
///
/// A *third* variant is still not reserved — if something needs one, that is a
/// third object kind D25 does not have, and it should be reported, not added here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Provenance {
    /// The user drew this solid and owns it. The default, and the only kind
    /// anything in the crate creates today.
    #[default]
    Authored,
    /// The solid was derived from parameters and belongs to regeneration.
    Derived,
}

impl Provenance {
    /// Whether the geometry belongs to regeneration rather than to the user.
    ///
    /// Written as an exhaustive `match` rather than the `matches!` clippy would
    /// prefer, because a third variant must not compile: it would mean an object
    /// kind D25 does not have. The `allow` is the guard, not an oversight.
    #[allow(clippy::match_like_matches_macro)]
    pub const fn is_derived(&self) -> bool {
        match self {
            Self::Authored => false,
            Self::Derived => true,
        }
    }
}

/// Where the profile a [`Recipe`] sweeps comes from (task `7.0`).
///
/// A [`Profile`](crate::kernel::ops::extrude::Profile) is a **transient value**,
/// not an arena entity: it is built, swept and dropped, and nothing issues a
/// handle to one. So a recipe cannot store the profile — it stores what rebuilds
/// it, and what rebuilds it is a thing the document *does* keep by id.
///
/// One variant, for the reason [`DrawnCurve`](super::DrawnCurve) has one: the
/// siblings are reserved rather than forgotten, and a reader that would treat a
/// future source as this one should be a compile error rather than a wrong solid.
/// Two are already named by the roadmap and neither changes this variant:
///
/// - **Holes.** [`extrude`](crate::kernel::ops::extrude::extrude) sweeps an outer
///   ring *and* hole rings today; a recipe reaches them by gaining a `holes` field
///   here, which is why the ring it does carry is a named field rather than a
///   tuple member called "the curve".
/// - **A profile no curve was drawn for.** The box tool sweeps a footprint it
///   computed and stores no [`DrawnCurve`](super::DrawnCurve), so a derived box
///   needs a literal source. That is a second variant, added beside this one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ProfileSource {
    /// Traced from one **closed** drawn curve, which is the profile's outer
    /// boundary. An open curve bounds no area and is refused at regeneration —
    /// see [`regen`](super::regen).
    Curve {
        /// The closed curve the boundary is traced from.
        outer: DrawnCurveId,
    },
}

/// The operation a [`Recipe`] replays (**TOOL-158**).
///
/// `Recipe` names its operation by *constructor* and exposes no discriminant
/// of its own — this is that discriminant, exposed so the two places that
/// must agree about what a recipe does are `match`es that stop compiling when
/// a second variant lands:
///
/// - `persist`'s codec, which spends one tag byte per operation and, without
///   this accessor, wrote tag `0` unconditionally — IDEA-219's catch: a
///   revolution would have saved as an extrusion, with no compile error, and
///   loaded back as a wrong solid;
/// - [`regen`](super::regen)'s replay, which sweeps the profile the way this
///   variant says to.
///
/// One variant, for [`ProfileSource`]'s reason: the siblings are reserved
/// rather than forgotten — a revolution is the one already named
/// (**TOOL-155**) — and a reader that would treat a future operation as this
/// one is a compile error rather than a wrong solid. The constants `persist`
/// spends the tag byte on stay its own: the format's numbering is not the
/// type's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Operation {
    /// Sweep the profile along the recipe's vector
    /// ([`extrude`](crate::kernel::ops::extrude::extrude)).
    Extrusion,
}

/// What rebuilds a derived element's solid: the whole input to one replay
/// (**D25**, task `7.0`).
///
/// This is the payload [`Provenance::Derived`] reserved, and the thing that makes
/// a parametric element parametric — geometry the user did not draw and cannot
/// edit, described by parameters that *can* be edited and re-swept. The replay
/// itself is [`regen::rebuild`](super::regen::rebuild).
///
/// # What is in it, and what deliberately is not
///
/// - The **[`ProfileSource`]** — see there for why a profile is named rather than
///   stored.
/// - The **sweep vector**, in model space, exactly as
///   [`extrude`](crate::kernel::ops::extrude::extrude) takes it. A vector and not
///   a height: `extrude`'s own D12 note reserves the leaning wall, and a recipe
///   that stored a scalar would be the one place that could not express one.
/// - The **[`FeatureId`]**, which is the load-bearing field and the one with no
///   other home. Every
///   [`PersistentName`](crate::kernel::topo::id::PersistentName) the replay mints
///   is derived from it, so a rebuild that issued a *fresh* feature id would
///   rename every face, edge and vertex of the solid it rebuilt — and every
///   downstream reference to them would resolve to nothing. Keeping it is the
///   whole of "identity survives regeneration" on the geometry side, exactly as
///   the element's own [`super::ElementId`] is on the semantic side.
///
/// **Not the element's class, its placement or its level.** Those are
/// [`Element`]'s own fields and a copy here would be a second answer to a question
/// the element already answers — the first edit to one of them would make the two
/// disagree, and nothing would say which won.
///
/// # A dumb carrier
///
/// Infallible to construct and validated nowhere, on
/// [`Profile`](crate::kernel::ops::extrude::Profile)'s precedent: every
/// diagnostic a bad recipe deserves — a curve that is gone, a ring that does not
/// close, a sweep in the profile's plane — is one the replay produces with the
/// measurement attached, and a second opinion here would either duplicate that or
/// contradict it.
///
/// **D12 — the extension is a second operation.** The op is named by the
/// constructor ([`Recipe::extrusion`]), not by a field, so `Recipe::revolution`
/// arrives beside it with a private tag and no change to this type's public
/// shape. It is `Clone` and deliberately **not** `Copy`: the first hole ring puts
/// a `Vec` in here, and withdrawing `Copy` afterwards would be the breaking change
/// D12 exists to avoid.
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    feature: FeatureId,
    profile: ProfileSource,
    sweep: DVec3,
}

impl Recipe {
    /// Sweep `profile` along `sweep`, naming everything it derives from
    /// `feature`.
    ///
    /// `feature` must be an id nothing else has used — one issued by the app's
    /// single `FeatureSeq` (`command::tools::mint`), which is monotonic and
    /// deliberately outside the undo ring. Two recipes sharing one feature id are
    /// two solids whose names a
    /// [`NameIndex`](crate::kernel::topo::NameIndex) cannot tell apart, and this
    /// type cannot check that: uniqueness is a property of the issuer, not of any
    /// one value it issued.
    pub const fn extrusion(feature: FeatureId, profile: ProfileSource, sweep: DVec3) -> Self {
        Self {
            feature,
            profile,
            sweep,
        }
    }

    /// The operation the replay runs — the discriminant the constructors
    /// otherwise name only by existing (`TOOL-158`).
    ///
    /// One variant today, and this accessor is what keeps that true at a
    /// compile error: `persist` and [`regen`](super::regen) both dispatch on
    /// it, so `Recipe::revolution` does not compile until its writer picks the
    /// tag it saves as and the sweep it replays as — an accessor this type did
    /// not expose is what IDEA-219 caught writing every operation as
    /// extrusion's tag.
    pub const fn operation(&self) -> Operation {
        Operation::Extrusion
    }

    /// The feature every name the replay mints is derived from. **Constant across
    /// rebuilds** — see the type's documentation.
    pub const fn feature(&self) -> FeatureId {
        self.feature
    }

    /// Where the swept profile comes from.
    pub const fn profile(&self) -> ProfileSource {
        self.profile
    }

    /// The sweep vector, in model space and metres.
    pub const fn sweep(&self) -> DVec3 {
        self.sweep
    }
}

/// Why a write to an element's geometry was refused.
///
/// An enum rather than a `bool` for [`VoidError`](super::VoidError)'s reason: a
/// caller that cannot tell refusals apart cannot report anything useful, and this
/// one has exactly one cause today and room for the ones Phase 7 will add.
///
/// **Adding that second variant is not free, and the cost is not in this file**
/// (measured by `7.0`): three call sites outside `model/` destructure the error
/// *irrefutably* — `|GeometryError::Derived| …` in `persist/doc.rs`,
/// `command/tools/transform.rs` and `crate-wasm`'s `wasm_api/gumball.rs` — so a
/// second variant is a compile error in each of them until it is matched. That is
/// the right failure (a caller must decide what to say about a new refusal), but
/// it means the row that adds one owns those three files too.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum GeometryError {
    /// The element is [`Provenance::Derived`], so its solid is regeneration's to
    /// replace and not the caller's to write. [`Element::explode`] takes ownership
    /// of the geometry first, and is the only way through.
    Derived,
    /// The verb names a Site — [`Document::replace_site_solid`] is the model's
    /// "the terrain moved" (`TOOL-196`) — and this element is not one.
    NotASite,
}

/// The refusal in the words a user should read, so no call site has to invent
/// them (`F4d`, folding `IDEA-185`).
///
/// `Debug` alone is what made `wasm_api`'s gumball drag write its own sentence
/// for this variant; every later `set_solid` caller would have written a
/// different one, and a user would meet two names for one rule. The wording
/// names the cause and the way out — [`Element::explode`] — because a refusal a
/// user cannot act on is a dead end.
///
/// [`ExtrudeError`](crate::kernel::ops::extrude::ExtrudeError) and
/// [`HistoryError`](crate::command::history::HistoryError) are the house
/// pattern: lower case, no trailing stop, so a caller may embed it in a longer
/// sentence of its own.
impl fmt::Display for GeometryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Derived => {
                "this element's geometry is derived, so regeneration owns it; explode it first"
            }
            Self::NotASite => "this verb replaces a Site's terrain, and this element is not a Site",
        };
        f.write_str(text)
    }
}

/// Where an element is: the frame its geometry is defined in, in model space
/// (**D25**, task `0.6c`).
///
/// A parametric element is defined in *its own* frame and then *placed* — a door
/// is 900 x 2100 about its own hinge line, and the wall it sits in decides where
/// that frame lands. IFC says the same with `IfcLocalPlacement` /
/// `IfcAxis2Placement3D`, and gives one to every element in the schema. [`Element`]
/// had no transform at all before this.
///
/// # What it does not do yet
///
/// **Nothing applies it.** Tessellation, the renderer and [`super::Document`] are
/// untouched, everything the crate creates sits at [`Placement::identity`], and an
/// element's solid still holds model coordinates exactly as it has since `0.4`.
/// Storing the frame is deliberately the whole of this change: applying it belongs
/// to the regeneration Phase 7 adds, and applying it here would silently move
/// every solid the seed data builds.
///
/// The contract a later consumer must implement is stated now, because stating it
/// afterwards would be a behaviour change: **an element's solid is defined in its
/// placement's frame**, so its model coordinates are `placement.to_model(local)`.
/// At the identity those two readings coincide, which is why nothing changes
/// today — and why [`Element::set_placement`] declares a frame rather than moving
/// geometry into it.
///
/// # A rigid motion, right-handed by construction
///
/// The frame is a [`CPlane`]: an origin plus unit, mutually perpendicular,
/// right-handed axes. So a placement rotates and translates and does nothing else
/// — no scale, no shear, no mirror. Three consequences, all of them wanted:
///
/// - It is **invertible exactly**, by transposing the basis rather than by a
///   general 3x3 inversion, so [`Placement::from_model`] is three dot products and
///   gives back what [`Placement::to_model`] took.
/// - It **preserves every length and angle**, so a tolerance means the same
///   distance inside an element's frame as outside it. A placement carrying a
///   scale would make `Tolerance::linear` a different physical length per element,
///   which is the property `AGENTS.md` invariant 4 exists to keep.
/// - A **mirrored placement cannot be constructed**. Every [`CPlane`] constructor
///   derives its third axis from the cross product of the other two, so the
///   determinant is `+1` always and no setter can break it afterwards. A
///   left-handed frame would invert every face normal in the solid it placed, and
///   nothing downstream — not tessellation, not `validate_solid` — checks for
///   that.
///
/// Reusing [`CPlane`] rather than restating an orthonormal basis is the point:
/// the "vector has no usable direction" band is one rule in one place as of task
/// `0.1a`, and a third copy of it here is precisely what that row deleted. It is
/// also the type Phase 3 will already be holding — a user draws *on* a
/// construction plane, and that plane is the element's frame.
///
/// **D12 — the extension is instancing.** Two elements sharing one [`SolidId`]
/// with different placements is what this makes expressible; 200 identical doors
/// are 200 solids today. The second extension it leaves room for is the *scaled*
/// mapped item (`IfcCartesianTransformationOperator3D`), which IFC keeps separate
/// from placement for the reasons above: a newtype gains that as a second field
/// additively, whereas a bare `DAffine3` would have accepted scale, shear and
/// mirror from the first commit — and withdrawing an accepted form is the breaking
/// change D12 says to avoid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    frame: CPlane,
}

impl Placement {
    /// The element's frame *is* model space: no rotation, no offset.
    ///
    /// The default, and what every element anything creates today carries, which
    /// is what makes this row observationally inert.
    pub const fn identity() -> Self {
        Self {
            frame: CPlane::world(),
        }
    }

    /// A world-aligned frame at `origin`: the translation-only case, and the one
    /// a placed instance of an unrotated type wants.
    ///
    /// `None` if `origin` is not finite — a `NaN` origin would poison every
    /// coordinate resolved through the frame, and the [`Placement::identity`] a
    /// fallback would return is a different placement than the caller asked for.
    ///
    /// Built through [`CPlane::from_normal`] with a +Z normal rather than by
    /// filling in axes here, so a world-aligned placement is the *same* frame the
    /// arbitrary-axis rule produces for a horizontal plane. Two ways to spell one
    /// frame is one too many.
    pub fn at(origin: DVec3) -> Option<Self> {
        CPlane::from_normal(origin, DVec3::Z).map(Self::from_frame)
    }

    /// Place the element in an existing frame — the general constructor.
    ///
    /// Infallible, and that is a property of [`CPlane`] rather than an omission:
    /// every one of its constructors is itself fallible and yields a finite origin
    /// with a unit, perpendicular, right-handed basis, so a `CPlane` that exists
    /// is already everything a placement has to be. Validating it again here would
    /// be a second opinion about an invariant that is not this module's to hold.
    pub const fn from_frame(frame: CPlane) -> Self {
        Self { frame }
    }

    /// The frame itself, for a caller that wants [`CPlane`]'s own operations —
    /// notably `to_world_transform` for transforming a whole buffer at once.
    pub const fn frame(&self) -> CPlane {
        self.frame
    }

    /// This placement shifted by `offset` in model space, axes untouched.
    ///
    /// **Composed, never re-derived** — the same guarantee
    /// [`CPlane::elevate`] gives for its own direction: a re-built frame would
    /// be resolved by the arbitrary-axis rule at the new origin and could come
    /// back rotated, and an element's placement is a *declared* frame whose
    /// axes are the element's own (`TOOL-217` reads this to re-seat a level's
    /// elements: the level's delta is a world-space shift, so the placement
    /// takes the same shift and every axis stays exactly what it was).
    ///
    /// `None` if `offset` is not finite or the shifted origin would not be —
    /// a `NaN` here would poison every coordinate resolved through the frame,
    /// and returning the unshifted placement would silently discard the
    /// caller's input, which is [`CPlane::elevate`]'s reason stated again.
    pub fn translated(&self, offset: DVec3) -> Option<Self> {
        if !offset.is_finite() {
            return None;
        }
        let origin = self.frame.origin() + offset;
        if !origin.is_finite() {
            return None;
        }
        Some(Self::from_frame(CPlane::from_frame_axes(
            origin,
            self.frame.x_axis(),
            self.frame.y_axis(),
            self.frame.z_axis(),
        )))
    }

    /// Where the element's local origin sits in model space.
    pub const fn origin(&self) -> DVec3 {
        self.frame.origin()
    }

    /// The element's own coordinates to model coordinates.
    ///
    /// `to_model`, not `to_world`: [`CPlane`] speaks of world space because a
    /// construction plane is a drafting frame, and in this layer that frame is
    /// model space (D8's first frame, metres, f64). Renaming it at the boundary
    /// keeps the three coordinate systems D8 separates from blurring into two.
    pub fn to_model(&self, local: DVec3) -> DVec3 {
        self.frame.to_world(local)
    }

    /// Model coordinates back to the element's own. The exact inverse of
    /// [`Placement::to_model`] up to rounding.
    pub fn from_model(&self, model: DVec3) -> DVec3 {
        self.frame.from_world(model)
    }
}

impl Default for Placement {
    /// [`Placement::identity`] — see [`Element::placement`] for why that is the
    /// only default this field can have.
    fn default() -> Self {
        Self::identity()
    }
}

/// Every display channel an element publishes, as one value (task `2.3`).
///
/// **This is a bundle rather than a pair of accessors for one reason, and it is
/// the reason the `2.3` row exists.** The render side keeps a mirror of these
/// fields, and a refresh that learns *one* channel and not the other is a second
/// filter over one document fact — which is exactly the divergence between draw,
/// pick and framing that this row was written to prevent. Reading them through
/// one value makes "refresh the mirror" a single call that cannot be half done,
/// and makes adding a channel a change to this struct and its one producer
/// instead of a new argument at every call site.
///
/// **D12 — the extension is `Lock`**, named on the same Phase 2 command list, and
/// after it Phase 7's layered appearance. Both land here additively.
///
/// Note what is *not* here: the resolved colour. `color_override` crosses exactly
/// as [`Element::color_override`] stores it — sRGB bytes, `None` meaning "no
/// override" (**D51**) — because resolving it needs a default the model does not
/// have and a conversion the model must not do (D8 keeps render state out of
/// `model/`). The mirror resolves; see `geometry::objects::DisplayMirror`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisplayState {
    /// [`Element::visible`].
    pub visible: bool,
    /// [`Element::color_override`].
    pub color_override: Option<[u8; 4]>,
}

/// A building element: the semantics of one object.
///
/// Everything an element points at is an id (`AGENTS.md` invariant 7), so the whole
/// [`super::Document`] clones for undo without a graph walk and serialises without
/// cycles.
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    class: ElementClass,
    name: Option<String>,
    level: Option<super::LevelId>,
    solid: Option<SolidId>,
    provenance: Provenance,
    /// The recipe that rebuilds [`Element::solid`], for a derived element that
    /// has one. **`Some` implies [`Provenance::Derived`]** — see
    /// [`Element::recipe`] for why the converse does not hold, and
    /// [`Element::explode`] for the one thing that clears it.
    recipe: Option<Recipe>,
    placement: Placement,
    visible: bool,
    color_override: Option<[u8; 4]>,
    property_sets: Vec<PropertySet>,
}

impl Element {
    /// An unnamed element of the given class, on no level, with no geometry and no
    /// properties.
    ///
    /// Every field beyond the class is optional on purpose. An element exists as
    /// soon as the user commits to *what* it is; a drawing tool assigns geometry a
    /// moment later, and an IFC import routinely supplies neither a name nor a
    /// level. A constructor demanding all of it would force every caller to invent
    /// placeholder values, which is how `"Unnamed"` and level `0.0` end up in a
    /// schedule.
    ///
    /// The element is [`Provenance::Authored`]: the geometry it is later given is
    /// the user's. See [`Element::derived`] for the other kind.
    pub const fn new(class: ElementClass) -> Self {
        Self::with_provenance(class, Provenance::Authored)
    }

    /// The one place every field is listed, so the two public constructors cannot
    /// drift apart as fields are added. Private: choosing a provenance freely is
    /// exactly what [`Element::derived`] explains must not be possible after birth.
    const fn with_provenance(class: ElementClass, provenance: Provenance) -> Self {
        Self {
            class,
            name: None,
            level: None,
            solid: None,
            provenance,
            recipe: None,
            placement: Placement::identity(),
            // Visible, and this is the only defensible default: an element the
            // user has just committed to must appear. `false` would make every
            // drawing tool responsible for un-hiding what it drew, and the first
            // one that forgot would look like a broken tool rather than a
            // wrongly-defaulted field.
            visible: true,
            color_override: None,
            property_sets: Vec::new(),
        }
    }

    /// An element whose geometry will be [`Provenance::Derived`] — regeneration's
    /// to write and to replace.
    ///
    /// A separate constructor rather than a setter, because provenance is fixed at
    /// birth in the only direction that matters: an element is *born* derived, and
    /// [`Element::explode`] is the one-way exit. A `set_provenance` would be the
    /// inverse D25 rules out, so it does not exist.
    ///
    /// **With no [`Recipe`], so nothing can rebuild it** — [`Element::derived_from`]
    /// is the constructor that gives one, and this is the door for the caller that
    /// has no recipe to give. There is exactly one today and it is not a
    /// placeholder: `persist`'s decoder reads a provenance tag from a **version 1**
    /// file, a format that predates the recipe and stores none, so the element it
    /// rebuilds is honestly "derived, and this file does not say from what".
    /// [`regen`](super::regen) refuses it by name rather than guessing.
    pub const fn derived(class: ElementClass) -> Self {
        Self::with_provenance(class, Provenance::Derived)
    }

    /// A [`Provenance::Derived`] element with the [`Recipe`] that rebuilds its
    /// geometry — the constructor a parametric element is actually born through
    /// (task `7.0`).
    ///
    /// A constructor and not a setter, for [`Element::derived`]'s reason carried
    /// one step further: a recipe on an *authored* element would be a set of
    /// parameters nothing replays, which reads as parametric and is not. There is
    /// therefore no `set_recipe` and no way to attach one after birth — the field
    /// is written here and cleared by [`Element::explode`], and nowhere else.
    ///
    /// **Editing** a parameter — the thing a user does to a parametric element all
    /// day — is not blocked by that and does not belong here: it replaces the
    /// element's recipe wholesale, which is a `Document`-level command with an undo
    /// snapshot around it, not a mutation this type can validate. Task `7.3` adds
    /// it as [`Document::replace_recipe`], over this type's
    /// [`Element::replace_recipe`] — the setter with the rebuild in the same
    /// breath, so a document can never hold a recipe its solid does not match.
    pub fn derived_from(class: ElementClass, recipe: Recipe) -> Self {
        let mut element = Self::with_provenance(class, Provenance::Derived);
        element.recipe = Some(recipe);
        element
    }

    /// What kind of element this is.
    ///
    /// There is no setter. Reclassifying a wall as a slab would invalidate the
    /// voiding relation it takes part in (`can_host_openings` differs by class) and
    /// the property sets attached to it, and neither can be fixed from inside this
    /// type. Delete and recreate; the document's checks then apply.
    pub const fn class(&self) -> ElementClass {
        self.class
    }

    /// The user-facing name, if it has one — **the one place an element's label
    /// lives** (**P5**, task `F0a`).
    ///
    /// Written as a rule rather than as a description, because the running app
    /// disagrees today and is the half that has to change:
    /// [`DocumentSolid`](crate::geometry::draw::DocumentSolid) carries a
    /// `label` string per *solid*, `state.svelte.ts` copies it again per
    /// mutation, and neither has an [`Element`] behind it.
    /// Those become caches rebuilt from this field at `F2`; the direction is
    /// settled now so that the first save writes the model's label rather than
    /// racing the chrome for it.
    ///
    /// A label is not identity — that is [`super::ElementId`] — so nothing here
    /// is unique, validated or normalised, and two elements may share a name.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Set or clear the name.
    ///
    /// Stored **verbatim**: no trimming, no case folding, no substituted
    /// placeholder for the empty case. `None` and `Some("")` are therefore
    /// different values and both survive — an element nobody has named is not an
    /// element named the empty string, and an encoder that conflated the two
    /// would lose the distinction on the first round trip (`F1`).
    pub fn set_name(&mut self, name: Option<String>) {
        self.name = name;
    }

    /// The level this element belongs to, if assigned.
    pub const fn level(&self) -> Option<super::LevelId> {
        self.level
    }

    /// The kernel solid that realises this element, if it has geometry yet.
    ///
    /// A [`SolidId`] rather than the raw `EntityId` this held until task `0.6a`:
    /// `0.4` has since introduced the newtype this field's docs said it would
    /// follow. The model still does not resolve or validate the handle — that is
    /// [`Topology`](crate::kernel::topo::Topology)'s to answer, and an element
    /// outliving its geometry is ordinary — but it can no longer *confuse* it.
    /// Counting the model's own two arenas there are eight `(u32, u32)` id spaces
    /// in the crate, so a bare handle here would let a [`super::LevelId`], or a
    /// face, be stored as an element's geometry and fail only as a lookup that
    /// silently resolves to whatever occupies that slot.
    pub const fn solid(&self) -> Option<SolidId> {
        self.solid
    }

    /// Attach or detach the kernel solid **of an authored element**.
    ///
    /// The handle is one a [`Topology`](crate::kernel::topo::Topology) issued;
    /// `model/` mints none itself, which is what keeps the two halves joined by id
    /// and never by containment.
    ///
    /// Refused with [`GeometryError::Derived`] when the element's geometry belongs
    /// to regeneration (**D25**). This is the whole enforcement of that rule, and
    /// detaching is refused on the same terms as attaching: clearing a derived solid
    /// by hand is as much a hand-edit as replacing it, and the next rebuild would
    /// put it straight back. A caller that means it calls [`Element::explode`]
    /// first, which is exactly the deliberate, irreversible step the product wants
    /// there.
    ///
    /// **This is not the regeneration path and must not be widened into one.** The
    /// setter regeneration will need — one that writes a derived solid *because* it
    /// derived it — is Phase 7's, and adding a second method later is additive;
    /// relaxing this refusal to accommodate it now would not be, because every
    /// caller written in between would depend on the refusal not happening.
    pub fn set_solid(&mut self, solid: Option<SolidId>) -> Result<(), GeometryError> {
        if self.provenance.is_derived() {
            return Err(GeometryError::Derived);
        }
        self.solid = solid;
        Ok(())
    }

    /// Whether this element's geometry is the user's or regeneration's (**D25**).
    ///
    /// There is no setter — see [`Element::derived`] and [`Element::explode`] for
    /// the only two ways this value is ever established or changed.
    pub const fn provenance(&self) -> Provenance {
        self.provenance
    }

    /// The [`Recipe`] that rebuilds this element's geometry, if it has one
    /// (task `7.0`).
    ///
    /// **`Some` implies [`Provenance::Derived`]**, because
    /// [`Element::derived_from`] is the only thing that sets one and
    /// [`Element::explode`] clears it. The converse is *not* implied: a derived
    /// element with no recipe is a real state — see [`Element::derived`] — and it
    /// is the reason this is an `Option` rather than a value every derived element
    /// is assumed to hold.
    ///
    /// By reference and not by value: the first hole ring puts a `Vec` inside a
    /// recipe (see [`ProfileSource`]), so a `Copy` return would have to be
    /// withdrawn later, and withdrawing is the breaking change D12 exists to
    /// avoid.
    pub const fn recipe(&self) -> Option<&Recipe> {
        self.recipe.as_ref()
    }

    /// **The parameter edit's write path** (task `7.3`): swap this element's
    /// [`Recipe`] for `recipe`, returning the one it replaced.
    ///
    /// This is the setter [`Element::derived_from`]'s documentation reserves —
    /// "the row that adds it adds the setter with the rebuild in the same breath"
    /// — and the breath is [`Document::replace_recipe`], the only caller: it
    /// replays the new recipe against the document and puts the old one back
    /// itself when the rebuild refuses, so a document can never hold a recipe its
    /// solid does not match. A *bare* setter — one without the rebuild beside it —
    /// is precisely the design this type was written to rule out, so nothing here
    /// checks or rebuilds anything: that composition cannot be written at this
    /// level (an element cannot be handed its own document mutably), and the
    /// visibility below is what keeps it from being written anywhere else.
    ///
    /// `bool` rather than a richer refusal, on [`Element::set_derived_solid`]'s
    /// precedent and for its reason: the one caller establishes the element is
    /// derived before it gets here — a recipe implies one, and an authored element
    /// or an exploded one is refused at the document in the same words
    /// [`regen::rebuild`](super::regen::rebuild) uses — so the `false` is a guard,
    /// not a diagnostic. Returning the old recipe is what makes the refusal
    /// *total* without a second mutable borrow of the element: the caller holds it
    /// and restores it in place, so the element an edit was refused on is `==` to
    /// the one it was asked of, both fields.
    ///
    /// `pub(super)` and no wider, for D25's reason stated on
    /// [`Element::set_derived_solid`]: the refusal is worth nothing if any caller
    /// outside the model can claim to be an edit.
    pub(super) fn replace_recipe(&mut self, recipe: Recipe) -> Option<Recipe> {
        if !self.provenance.is_derived() {
            return None;
        }
        self.recipe.replace(recipe)
    }

    /// **Regeneration's write path**: attach the solid a replay of this element's
    /// [`Recipe`] just produced (task `7.0`).
    ///
    /// This is the additive counterpart [`Element::set_solid`]'s documentation
    /// reserves, and the two refuse in **opposite** directions on purpose — a
    /// derived element's geometry is regeneration's, so a hand-edit of it is
    /// refused there, and an authored element's is the user's, so a *rebuild* of it
    /// is refused here. Returning `false` rather than the geometry it was asked to
    /// write is what keeps the pair total: neither path can be talked into the
    /// other's job, whatever a caller passes.
    ///
    /// `bool` and not [`GeometryError`], for a reason outside this file: three call
    /// sites destructure that error irrefutably (see its documentation), so a
    /// second variant is a compile error in files this row does not own. The
    /// answer here is the same shape [`Element::explode`] and
    /// [`Element::set_visible`] already return, and its one caller —
    /// [`regen::rebuild`](super::regen::rebuild) — has established the element is
    /// derived before it gets here, so the `false` is a guard rather than a
    /// diagnostic.
    ///
    /// `pub(crate)`, widened from `pub(super)` by TOOL-155, and no wider. The
    /// second caller is `command::tools::boxes`, whose parametric mint adopts
    /// the solid `mint_extrusion` built into a derived element that was just
    /// born with none — which *is* a rebuild, composed one function earlier
    /// and one arena over, so the adoption writes through the same door
    /// [`regen::rebuild`](super::regen::rebuild) does rather than claiming a
    /// second way in. D25's refusal stands: an authored element is still
    /// refused here, and no caller may claim to be a rebuild that did not
    /// happen.
    pub(crate) fn set_derived_solid(&mut self, solid: SolidId) -> bool {
        if !self.provenance.is_derived() {
            return false;
        }
        self.solid = Some(solid);
        true
    }

    /// **Regeneration's rollback path**: detach the solid a replay produced, when
    /// the rebuild that minted it is being refused after all (task `TOOL-114`'s
    /// naming gate).
    ///
    /// [`regen::rebuild`](super::regen::rebuild) attaches the replacement before
    /// it can know the commit is clean, and one of its refusals — a name the
    /// commit would alias — is only visible afterwards. Rolling a *first* build
    /// back means returning the element to the no-solid state it was born with,
    /// which is the one thing [`Element::set_derived_solid`] cannot express.
    /// Leaving the freed handle attached instead would put the element in the
    /// state regeneration's own ordering exists to forbid: pointing at geometry
    /// that is not there.
    ///
    /// Same guard, same `pub(super)`, same reason as its sibling: an authored
    /// element's geometry is the user's, and no caller outside the model may
    /// claim to be a rebuild. This is not a general "clear the geometry" —
    /// nothing but a refused rebuild may null an element's solid, and it takes
    /// no replacement because the rollback of a build that had a previous solid
    /// re-attaches *that* instead.
    pub(super) fn clear_derived_solid(&mut self) -> bool {
        if !self.provenance.is_derived() {
            return false;
        }
        self.solid = None;
        true
    }

    /// Take ownership of derived geometry: [`Provenance::Derived`] becomes
    /// [`Provenance::Authored`]. Returns whether anything changed.
    ///
    /// **There is no inverse, and that is the load-bearing half of D25.** A derived
    /// solid may be replaced wholesale by a regeneration, so the moment a user edits
    /// it by hand the element cannot own it any more — the edit and the rebuild
    /// cannot both win, and the product resolves that by letting the user win once,
    /// permanently. Exploding is therefore a decision, not a mode: an element that
    /// has been exploded is an ordinary authored object forever after.
    ///
    /// Exploding an already-authored element is a no-op returning `false`, not an
    /// error. It is a question with a true answer — *is this geometry mine?* — and
    /// the answer is already yes.
    ///
    /// The provenance moves and **the [`Recipe`] goes with it**. The solid, the
    /// class, the level, the [`Placement`], the properties and the voiding relation
    /// are all untouched, because none of them was ever the thing regeneration
    /// owned — the placement least of all, since it is regeneration's *input* (see
    /// [`Element::set_placement`]) and an exploded element keeps standing where it
    /// stood.
    ///
    /// The recipe is the exception this method's own documentation reserved before
    /// `7.0` built one, and dropping it is what makes the one-way rule true rather
    /// than merely stated: a set of parameters kept on an authored element would
    /// describe geometry nobody may replace, so the first thing to read it would
    /// have to decide whether the user's edits or the parameters were the truth.
    /// Keeping the *solid* and dropping the recipe answers that once — the user
    /// took the geometry, and how it was originally derived is no longer a fact
    /// about this element.
    pub fn explode(&mut self) -> bool {
        let was_derived = self.provenance.is_derived();
        self.provenance = Provenance::Authored;
        self.recipe = None;
        was_derived
    }

    /// The frame this element's geometry is defined in (**D25**, task `0.6c`).
    ///
    /// [`Placement::identity`] for everything the crate creates today, and the
    /// reason this row changes no behaviour: at the identity, an element's local
    /// coordinates *are* its model coordinates, which is the reading every solid
    /// built so far was authored under.
    pub const fn placement(&self) -> Placement {
        self.placement
    }

    /// Declare the frame this element's geometry is defined in.
    ///
    /// **This does not move geometry, and nothing reads it yet.** Task `0.6c`
    /// stores the frame and stops there; the consumer that resolves a solid
    /// through it is Phase 7's, and applying it in this setter would have moved
    /// every solid already authored in model space. So a caller that sets a
    /// non-identity placement on an element that already has a solid is asserting
    /// that the solid's coordinates were local all along — which is exactly what
    /// instancing means and exactly what nothing does yet.
    ///
    /// **Not refused for [`Provenance::Derived`]**, unlike [`Element::set_solid`],
    /// and the asymmetry is the substance of D25 rather than an oversight. A
    /// derived *solid* is regeneration's output, so a hand-edit of it is discarded
    /// by the next rebuild and is refused instead. A placement is regeneration's
    /// **input**: the rebuild derives geometry in this frame, so an edit here
    /// survives it. Moving a parametric wall is not a hand-edit of its geometry,
    /// and a product that made the user explode an element to move it would have
    /// misread the rule as "a derived element is frozen".
    pub fn set_placement(&mut self, placement: Placement) {
        self.placement = placement;
    }

    /// Whether this element is shown (task `2.3`).
    ///
    /// **A document fact, and the single predicate every render consumer reads
    /// through the mirror** — the draw walk, the raycast and the camera framing.
    /// The three used to be three loops that could each grow their own filter,
    /// which is how a click selects an object the user cannot see; they now read
    /// `geometry::objects::ObjectStore::draw_order`, and the filter is inside it.
    ///
    /// `true` for a new element, and hiding is **not** deleting: the element, its
    /// [`super::ElementId`], its solid and its properties are all untouched, so
    /// showing it again restores it rather than rebuilding it.
    pub const fn visible(&self) -> bool {
        self.visible
    }

    /// Hide or show this element. Returns whether anything changed.
    ///
    /// The `bool` is what `Hide`/`Show` needs and is not decoration: `1.2` takes
    /// one undo snapshot per completed command, and a `Hide` of an element that
    /// was already hidden would push a snapshot identical to the last — costing
    /// the user a Ctrl-Z that visibly does nothing. `explode` returns the same
    /// answer for the same reason.
    ///
    /// **Not refused for [`Provenance::Derived`]**, on the grounds
    /// [`Element::set_color_override`] gives: visibility is not geometry, so no
    /// rebuild overwrites it and no hand-edit of it is discarded. Hiding a
    /// parametric wall must not explode it.
    pub fn set_visible(&mut self, visible: bool) -> bool {
        let changed = self.visible != visible;
        self.visible = visible;
        changed
    }

    /// Every display channel at once, for the render mirror (task `2.3`).
    ///
    /// The single read a mirror refresh performs — see [`DisplayState`] for why
    /// it is one call and not one per channel.
    pub const fn display(&self) -> DisplayState {
        DisplayState {
            visible: self.visible,
            color_override: self.color_override,
        }
    }

    /// The colour the user pinned on this element, if any (**P5**, task `F0a`).
    ///
    /// **An override channel, never the final authority on appearance.** The name
    /// says so on purpose: D20 requires that a stored per-element display value is
    /// not named, documented or serialized as the resolved answer, so that Phase 7
    /// can compute one — material, then any later layer, then this — without
    /// changing what a call site that reads *this* means. A `color()` returning
    /// "the element's colour" would have claimed the resolution, and taking that
    /// claim back is the breaking change D12 exists to avoid.
    ///
    /// [`None`] is **not a colour**: it is the absence of an override, and the
    /// consumer resolves whatever it would have resolved anyway (today that is
    /// [`geometry::draw`](crate::geometry::draw)'s `DEFAULT_COLOR` grey).
    /// Storing that grey here instead would erase the difference between a user
    /// who chose it and a user who chose
    /// nothing — and the two must be told apart, because only the first survives a
    /// change of default.
    ///
    /// # What the bytes mean
    ///
    /// Non-premultiplied **RGBA**, one byte each, in that order: sRGB-encoded
    /// colour components and a **linear** alpha. That is the reading a hex triple
    /// has in every colour picker, every DXF true colour and every stylesheet the
    /// values will arrive from, and it is the encoding eight bits are *for* —
    /// eight bits of linear light bands visibly in the shadows, which is why byte
    /// colour is perceptually encoded everywhere it appears.
    ///
    /// Pinned here because a bare array cannot carry it, and an unstated encoding
    /// is one each consumer guesses separately: the render mirror (`2.3`) hands
    /// the GPU **linear** floats, so it must convert rather than divide by 255,
    /// and every exporter faces the same question with a different answer.
    ///
    /// Bytes rather than floats is **P5**, for exact equality and a deterministic
    /// encoding. Invariant 2 does not apply: colour is not geometry, so there is
    /// no f64 kernel value here being narrowed.
    ///
    /// **D12 — the extension is Phase 7's layered appearance.** This is one
    /// channel of it, and the resolution that reads several is a *different*
    /// function with a different name, so adding it is additive.
    pub const fn color_override(&self) -> Option<[u8; 4]> {
        self.color_override
    }

    /// Set or clear the colour override. [`None`] restores whatever the consumer
    /// resolves by default; it does not store a default.
    ///
    /// Infallible, and alone in this file for it: every other value an element
    /// takes can be malformed — a non-finite origin, a frame with no usable
    /// direction, a solid that belongs to regeneration — and each of those fails
    /// closed. All 2^32 byte quadruples are meaningful colours, so there is
    /// nothing here to refuse and no [`Result`] to invent.
    ///
    /// **Not refused for [`Provenance::Derived`]**, on the same grounds as
    /// [`Element::set_placement`] and for a reason even plainer: colour is not
    /// geometry at all, so no rebuild can overwrite it and no hand-edit of it is
    /// discarded. Recolouring a parametric wall must not explode it.
    pub fn set_color_override(&mut self, color: Option<[u8; 4]>) {
        self.color_override = color;
    }

    /// The property sets attached to this element, in the order they were added.
    ///
    /// A `Vec` rather than a map keyed by name: IFC allows several property sets on
    /// one element and does not require their names to be unique, and silently
    /// dropping the second `Pset_WallCommon` on import would lose data. The order is
    /// insertion order, hence deterministic for snapshots.
    pub fn property_sets(&self) -> &[PropertySet] {
        &self.property_sets
    }

    /// Attach a property set.
    pub fn add_property_set(&mut self, set: PropertySet) {
        self.property_sets.push(set);
    }

    /// The first property set with this name, if any.
    pub fn property_set(&self, name: &str) -> Option<&PropertySet> {
        self.property_sets.iter().find(|set| set.name() == name)
    }

    /// Mutable access to the first property set with this name.
    pub fn property_set_mut(&mut self, name: &str) -> Option<&mut PropertySet> {
        self.property_sets.iter_mut().find(|set| set.name() == name)
    }

    /// Remove every property set with this name, returning how many went.
    pub fn remove_property_sets(&mut self, name: &str) -> usize {
        let before = self.property_sets.len();
        self.property_sets.retain(|set| set.name() != name);
        before - self.property_sets.len()
    }

    // -- crate-private mutators for the one reference the document owns -------
    //
    // The level reference is an edge between entities, and an edge cannot be
    // maintained from one end: `Document` validates the other endpoint, and
    // exposing these would make it possible to point an element at a level that
    // does not exist. The voiding relation used to be maintained here on the same
    // grounds; task `0.6d` moved it into the document's relation store, where the
    // pair of half-edges is a pair by construction rather than by convention.

    pub(super) fn set_level_unchecked(&mut self, level: Option<super::LevelId>) {
        self.level = level;
    }

    /// Drop every reference to a level that no longer exists. Called by the
    /// document when a level is removed; an element outliving its level is
    /// ordinary (it keeps its coordinates), a dangling reference is not.
    pub(super) fn forget_level_unchecked(&mut self, level: super::LevelId) {
        if self.level == Some(level) {
            self.level = None;
        }
    }
}

/// A stored colour override as the **linear** RGBA a renderer or an exporter
/// multiplies with (`F4d`).
///
/// The decode that belongs to the encoding [`Element::color_override`] defines,
/// and it lives here for that reason: the bytes are sRGB-encoded colour with a
/// linear alpha (**D51**), which is a fact about the *document*, not about any
/// one consumer. It was written out twice before this — `geometry/objects.rs`
/// for the render mirror and `persist/export/gltf.rs` for `baseColorFactor` —
/// and two copies of one transfer function drift: correct the knee in one and
/// the viewport and the export disagree about the colour the user picked, which
/// is the single comparison this conversion exists to survive.
///
/// **f64, and the GPU narrows.** glTF carries JSON numbers and IFC carries
/// reals, so the wide value is what an exporter wants; the render mirror casts
/// to the f32 `ObjectData` holds at its own boundary, which is invariant 2's
/// habit even though colour is not geometry.
///
/// **Alpha is scaled and never decoded.** Coverage is not a perceptual quantity
/// and D51 stores it linear already; getting that backwards is a transparency
/// subtly wrong in every viewer and blamed on the viewer.
///
/// **This is not a resolved colour**, and it is deliberately not named as one:
/// it decodes bytes a caller already has. What Phase 7 resolves from material,
/// layer and override is a different function with a different name — see
/// [`Element::color_override`].
pub fn srgb_bytes_to_linear(color: [u8; 4]) -> [f64; 4] {
    let channel = |byte: u8| srgb_to_linear(f64::from(byte) / 255.0);
    [
        channel(color[0]),
        channel(color[1]),
        channel(color[2]),
        f64::from(color[3]) / 255.0,
    ]
}

/// One sRGB-encoded channel, in 0..1, as the linear value light is measured in.
///
/// The IEC 61966-2-1 transfer function, **not** the `x^2.2` approximation: the
/// two differ by nearly a factor of four at the knee, and the knee is the dark
/// end of the range, where eight-bit colour is spent and where a user comparing
/// an export against their colour picker looks first.
///
/// Private, because every consumer in the crate holds *bytes*: the public door
/// is [`srgb_bytes_to_linear`], which also carries the alpha rule that must not
/// be re-derived per call site.
fn srgb_to_linear(encoded: f64) -> f64 {
    if encoded <= 0.040_45 {
        encoded / 12.92
    } else {
        ((encoded + 0.055) / 1.055).powf(2.4)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn a_new_element_has_a_class_and_nothing_else() {
        let wall = Element::new(ElementClass::Wall);
        assert_eq!(wall.class(), ElementClass::Wall);
        assert_eq!(wall.name(), None);
        assert_eq!(wall.level(), None);
        assert_eq!(wall.solid(), None);
        assert_eq!(wall.provenance(), Provenance::Authored);
        assert_eq!(wall.placement(), Placement::identity());
        assert_eq!(wall.color_override(), None);
        assert!(wall.property_sets().is_empty());
        // Its relations are not among its fields: an element does not know what it
        // voids or what voids it, and since `0.6d` it does not store the answer
        // either. `Document` does.
    }

    /// Exactly one class is a void, and it is the one the relation is written
    /// against. If a second class ever becomes a void, every rule in
    /// `Document::void` needs rereading — so this is pinned rather than left to
    /// inspection.
    #[test]
    fn opening_is_the_only_void_class() {
        let voids: Vec<ElementClass> = ElementClass::ALL
            .into_iter()
            .filter(ElementClass::is_void)
            .collect();
        assert_eq!(voids, [ElementClass::Opening]);
    }

    /// Neither a void nor a space is physical, and a void is never a valid host.
    /// The second half is what makes the voiding relation acyclic without a cycle
    /// check: an opening cannot host, so no chain of hosts can return to its start.
    #[test]
    fn only_physical_classes_can_host_openings() {
        for class in ElementClass::ALL {
            assert_eq!(
                class.can_host_openings(),
                class.is_physical(),
                "{class:?} disagrees about hosting"
            );
            if class.is_void() {
                assert!(!class.is_physical(), "{class:?} is a void, not matter");
                assert!(!class.can_host_openings(), "an opening cannot be voided");
            }
        }
        assert!(!ElementClass::Space.is_physical(), "a room is not matter");
        assert!(!ElementClass::Space.can_host_openings());
        for class in [
            ElementClass::Wall,
            ElementClass::Slab,
            ElementClass::Column,
            ElementClass::Beam,
            ElementClass::Roof,
            ElementClass::Site,
            ElementClass::Door,
            ElementClass::Window,
            ElementClass::Generic,
        ] {
            assert!(
                class.is_physical() && class.can_host_openings(),
                "{class:?}"
            );
        }
    }

    /// Exactly the two filling classes answer [`ElementClass::can_fill_opening`],
    /// and they are the physical, non-void, non-host classes the filling
    /// relation's legality is written against. If a third class ever fills an
    /// opening, `RelationKind::permits` needs rereading — pinned here rather
    /// than left to inspection, for `opening_is_the_only_void_class`'s reason.
    #[test]
    fn door_and_window_are_the_only_filling_classes() {
        let fillings: Vec<ElementClass> = ElementClass::ALL
            .into_iter()
            .filter(ElementClass::can_fill_opening)
            .collect();
        assert_eq!(fillings, [ElementClass::Door, ElementClass::Window]);
        for class in ElementClass::ALL {
            if class.can_fill_opening() {
                assert!(class.is_physical(), "{class:?} fills, so it is matter");
                assert!(!class.is_void(), "{class:?} fills, so it is no void");
            } else {
                // A class that cannot fill is not excluded from anything else
                // by that fact — hosting and voiding are their own rules.
            }
        }
    }

    /// The IFC mapping must be injective: two classes exporting as one entity would
    /// make an export/import round trip lossy.
    #[test]
    fn every_class_maps_to_a_distinct_ifc_entity() {
        let mut seen = HashSet::new();
        for class in ElementClass::ALL {
            let ifc = class.ifc_type();
            assert!(ifc.starts_with("Ifc"), "{class:?} -> {ifc}");
            assert!(seen.insert(ifc), "{ifc} claimed twice");
        }
        assert_eq!(seen.len(), ElementClass::ALL.len());
    }

    #[test]
    fn a_name_is_a_label_that_does_not_affect_anything_else() {
        let mut wall = Element::new(ElementClass::Wall);
        wall.set_name(Some("Party wall".to_string()));
        assert_eq!(wall.name(), Some("Party wall"));
        assert_eq!(wall.class(), ElementClass::Wall);
        wall.set_name(None);
        assert_eq!(wall.name(), None);
        // Two elements may share a name; nothing treats it as identity.
        let mut other = Element::new(ElementClass::Wall);
        other.set_name(Some("Party wall".to_string()));
        wall.set_name(Some("Party wall".to_string()));
        assert_eq!(wall, other);
    }

    /// Several property sets with one name are legal in IFC, so they must survive.
    /// Dropping the second on import would lose data silently.
    #[test]
    fn property_sets_accumulate_in_order_and_duplicates_survive() {
        let mut wall = Element::new(ElementClass::Wall);
        wall.add_property_set(PropertySet::new("Pset_WallCommon"));
        wall.add_property_set(PropertySet::new("Pset_Custom"));
        wall.add_property_set(PropertySet::new("Pset_WallCommon"));
        assert_eq!(wall.property_sets().len(), 3);
        let names: Vec<&str> = wall.property_sets().iter().map(PropertySet::name).collect();
        assert_eq!(names, ["Pset_WallCommon", "Pset_Custom", "Pset_WallCommon"]);

        // Lookup by name reaches the first; removal takes every match.
        assert!(wall.property_set("Pset_WallCommon").is_some());
        assert!(wall.property_set("Pset_Missing").is_none());
        assert_eq!(wall.remove_property_sets("Pset_WallCommon"), 2);
        assert_eq!(wall.property_sets().len(), 1);
        assert_eq!(wall.remove_property_sets("Pset_WallCommon"), 0);
    }

    #[test]
    fn property_sets_are_editable_in_place() {
        use super::super::property::PropertyValue;

        let mut wall = Element::new(ElementClass::Wall);
        wall.add_property_set(PropertySet::new("Pset_WallCommon"));
        wall.property_set_mut("Pset_WallCommon")
            .expect("just added")
            .set("IsExternal", PropertyValue::boolean(true));
        assert_eq!(
            wall.property_set("Pset_WallCommon")
                .and_then(|set| set.boolean("IsExternal")),
            Some(true)
        );
        assert!(wall.property_set_mut("Pset_Missing").is_none());
    }

    /// Two solids built in **one** topology, so the handles genuinely differ.
    ///
    /// A second `Topology` would reissue slot `(0, 0)` and the replacement
    /// assertions below would then pass while comparing a handle with itself. The
    /// solids are extruded rather than conjured with `SolidId::from_entity`
    /// because that is how an element legitimately acquires one: the id space is
    /// the arena's to issue, and `model/` builds no `EntityId` of its own.
    fn two_solids() -> (SolidId, SolidId) {
        use crate::kernel::ops::extrude::{extrude, Profile};
        use crate::kernel::tol::Tolerance;
        use crate::kernel::topo::id::FeatureId;
        use crate::kernel::topo::Topology;
        use glam::DVec3;

        let tol = Tolerance::default();
        let mut topo = Topology::new();
        let square = [
            DVec3::ZERO,
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(1.0, 1.0, 0.0),
            DVec3::new(0.0, 1.0, 0.0),
        ];
        let mut build = |feature: u32| {
            extrude(
                &mut topo,
                &Profile::polygon(&square, &[]),
                DVec3::Z,
                FeatureId::new(feature),
                &tol,
            )
            .expect("a closed square sweeps")
        };
        (build(1), build(2))
    }

    /// Geometry is referenced, not owned: attaching or replacing a solid must not
    /// disturb the semantics, which is what lets the geometry be rebuilt without
    /// touching the model.
    #[test]
    fn attaching_geometry_leaves_the_semantics_untouched() {
        let (first, second) = two_solids();
        assert_ne!(first, second, "two extrusions must occupy two slots");

        let mut wall = Element::new(ElementClass::Wall);
        wall.set_name(Some("Party wall".to_string()));
        wall.add_property_set(PropertySet::new("Pset_WallCommon"));
        let before = wall.clone();

        assert_eq!(wall.set_solid(Some(first)), Ok(()));
        assert_eq!(wall.solid(), Some(first));
        // A regeneration hands back a different arena slot; nothing else moves.
        assert_eq!(wall.set_solid(Some(second)), Ok(()));
        assert_eq!(wall.solid(), Some(second));
        assert_eq!(wall.name(), before.name());
        assert_eq!(wall.class(), before.class());
        assert_eq!(wall.property_sets(), before.property_sets());
        assert_eq!(wall.provenance(), Provenance::Authored);

        assert_eq!(wall.set_solid(None), Ok(()));
        assert_eq!(wall, before);
    }

    /// The point of the newtype: an element's geometry slot accepts a solid handle
    /// and nothing else. A [`super::LevelId`] and a `FaceId` are byte-identical to
    /// a `SolidId`, and before `0.6a` either would have been stored here without
    /// complaint — the confusion would have surfaced as a `Topology::solid` lookup
    /// resolving to whatever body happened to occupy that slot.
    ///
    /// Written as a compile-fail note rather than an assertion because there is no
    /// run-time observation to make: `wall.set_solid(Some(level))` does not
    /// compile, which is the whole guarantee.
    #[test]
    fn the_geometry_slot_takes_a_solid_handle_and_only_that() {
        let (solid, _) = two_solids();
        let mut wall = Element::new(ElementClass::Wall);
        assert_eq!(wall.set_solid(Some(solid)), Ok(()));
        assert_eq!(wall.solid().map(SolidId::entity), Some(solid.entity()));
        // `wall.set_solid(Some(some_level_id))` would not compile — that is the
        // guarantee, and it cannot be asserted any other way.
    }

    // -- provenance: D25's one difference between the two object kinds (`0.6b`) --

    /// Authored is the default in both senses that matter: the enum's own
    /// [`Default`], and what every constructor anything calls today produces. D25
    /// requires that nothing in the crate changes behaviour, and this is the
    /// measurement of it — the only way to obtain `Derived` is to ask by name.
    #[test]
    fn everything_is_authored_unless_it_asks_not_to_be() {
        assert_eq!(Provenance::default(), Provenance::Authored);
        assert!(!Provenance::Authored.is_derived());
        assert!(Provenance::Derived.is_derived());

        for class in ElementClass::ALL {
            assert_eq!(
                Element::new(class).provenance(),
                Provenance::Authored,
                "{class:?} from the ordinary constructor"
            );
            assert_eq!(
                Element::derived(class).provenance(),
                Provenance::Derived,
                "{class:?} from the derived constructor"
            );
        }
    }

    /// The two constructors differ in exactly one field. A derived element is not a
    /// different kind of object — it is the same object with a different owner for
    /// its geometry — so if these ever diverge in anything else, D25 has been
    /// misread as "two element types".
    #[test]
    fn derived_and_authored_differ_only_in_provenance() {
        let mut derived = Element::derived(ElementClass::Wall);
        assert!(derived.explode(), "it was derived");
        assert_eq!(derived, Element::new(ElementClass::Wall));
    }

    /// The rule D25 exists to state: a derived solid is regeneration's to replace,
    /// so a hand-edit of one is refused rather than accepted and silently discarded
    /// by the next rebuild.
    ///
    /// Detaching is refused on the same terms as attaching. Clearing the field by
    /// hand is not a smaller edit than replacing it — the rebuild puts it straight
    /// back either way — and an exception for `None` would be the crack the rule
    /// leaks through.
    #[test]
    fn derived_geometry_refuses_a_hand_edit() {
        let (first, second) = two_solids();
        let mut wall = Element::derived(ElementClass::Wall);

        assert_eq!(wall.set_solid(Some(first)), Err(GeometryError::Derived));
        assert_eq!(wall.solid(), None, "the refusal must not half-apply");
        assert_eq!(wall.set_solid(None), Err(GeometryError::Derived));

        // Explode is the way through, and then the same call succeeds.
        assert!(wall.explode());
        assert_eq!(wall.set_solid(Some(first)), Ok(()));
        assert_eq!(wall.set_solid(Some(second)), Ok(()));
        assert_eq!(wall.solid(), Some(second));
    }

    /// The refusal carries its own wording, and the wording names the way out
    /// (`IDEA-185`, folded into `F4d`).
    ///
    /// With `Debug` alone every caller wrote its own sentence — `wasm_api`'s
    /// gumball drag did, and the next `set_solid` caller would have written a
    /// different one, so a user would meet two names for one rule. What is
    /// asserted is the contract a forwarding caller relies on, not the exact
    /// sentence: it names the cause, it names [`Element::explode`], and it is a
    /// fragment in the house style rather than `Debug`'s type name.
    #[test]
    fn the_geometry_refusal_states_the_way_out() {
        let mut wall = Element::derived(ElementClass::Wall);
        let refused = wall.set_solid(None).expect_err("derived geometry");
        let text = refused.to_string();

        assert!(text.contains("derived"), "the cause is not named: {text}");
        assert!(text.contains("explode"), "the way out is not named: {text}");
        assert!(
            !text.ends_with('.'),
            "a fragment a caller can embed, not a sentence: {text}"
        );
        assert_ne!(
            text,
            format!("{refused:?}"),
            "Debug is a type name, not something to show a user"
        );
    }

    /// The refusal is scoped to *geometry* and nothing else. A derived element is
    /// still an ordinary element semantically — it can be named, scheduled and
    /// classified — and a reading of D25 that froze the whole object would break
    /// every property edit on a parametric wall.
    #[test]
    fn a_derived_element_is_still_editable_everywhere_else() {
        let mut wall = Element::derived(ElementClass::Wall);
        wall.set_name(Some("Type A".to_string()));
        wall.add_property_set(PropertySet::new("Pset_WallCommon"));
        wall.set_level_unchecked(None);
        wall.set_placement(Placement::at(DVec3::new(1.0, 2.0, 3.0)).expect("finite"));
        wall.set_color_override(Some([200, 30, 30, 255]));

        assert_eq!(wall.name(), Some("Type A"));
        assert_eq!(wall.property_sets().len(), 1);
        assert_eq!(wall.remove_property_sets("Pset_WallCommon"), 1);
        assert_eq!(
            wall.provenance(),
            Provenance::Derived,
            "editing semantics must not explode the element by accident"
        );
    }

    /// `Derived -> Authored` and **no way back** — the half of D25 that keeps the
    /// one-way rule honest.
    ///
    /// The absence is enforced by the type, not by this test: `Element` exposes no
    /// `set_provenance`, and [`Element::derived`] mints a new element rather than
    /// converting one, so `wall.provenance = Provenance::Derived` does not compile
    /// outside this module. What is asserted here is the reachable half — that no
    /// sequence of public mutation returns an exploded element to `Derived`.
    #[test]
    fn explode_is_one_way() {
        let (solid, _) = two_solids();
        let mut wall = Element::derived(ElementClass::Wall);
        assert!(wall.explode(), "the first explode changes something");
        assert_eq!(wall.provenance(), Provenance::Authored);

        // Idempotent, and a no-op reports itself as one: exploding an authored
        // element asks a question whose answer is already yes.
        assert!(!wall.explode());
        assert!(!wall.explode());
        assert_eq!(wall.provenance(), Provenance::Authored);

        // Every other public mutator, in turn. None of them is a way back.
        wall.set_name(Some("Exploded".to_string()));
        assert_eq!(wall.set_solid(Some(solid)), Ok(()));
        assert_eq!(wall.set_solid(None), Ok(()));
        wall.add_property_set(PropertySet::new("Pset_WallCommon"));
        wall.remove_property_sets("Pset_WallCommon");
        wall.set_level_unchecked(None);
        wall.set_placement(Placement::at(DVec3::new(0.0, 0.0, 3.0)).expect("finite"));
        wall.set_color_override(Some([0, 0, 0, 255]));
        wall.set_color_override(None);
        assert_eq!(wall.provenance(), Provenance::Authored);
    }

    /// Explode moves the provenance and nothing else. The solid it hands over is
    /// the one that was already there — exploding is a change of ownership, not a
    /// rebuild — and the semantics are untouched for the same reason
    /// [`attaching_geometry_leaves_the_semantics_untouched`] holds.
    #[test]
    fn explode_hands_over_the_geometry_it_found() {
        let (solid, _) = two_solids();

        // Reach the state regeneration would leave: derived, with geometry. Only
        // this module can write that field, which is precisely the point of the
        // refusal in `set_solid`.
        let mut wall = Element::derived(ElementClass::Wall);
        wall.solid = Some(solid);
        wall.set_name(Some("Party wall".to_string()));
        wall.add_property_set(PropertySet::new("Pset_WallCommon"));
        let placement = Placement::at(DVec3::new(4.0, 0.0, 3.0)).expect("finite");
        wall.set_placement(placement);
        wall.set_color_override(Some([0x2e, 0x9f, 0x4a, 0xff]));

        let mut expected = wall.clone();
        expected.provenance = Provenance::Authored;

        assert!(wall.explode());
        assert_eq!(wall.solid(), Some(solid), "the same solid, not a rebuild");
        assert_eq!(
            wall.placement(),
            placement,
            "an exploded element stands where it stood"
        );
        assert_eq!(wall, expected, "provenance moved and nothing else did");
    }

    // -- the recipe: the payload `Derived` reserved (`7.0`, D25) --------------

    /// A recipe over a real curve in a real document, because a
    /// [`DrawnCurveId`] is only mintable by the arena that issues it — the same
    /// reason [`two_solids`] extrudes instead of conjuring a [`SolidId`].
    ///
    /// `pub(crate)` so `document.rs`'s `the_recipe_benches_agree_byte_for_byte`
    /// can hold this bench's recipe against its own: the two benches are the
    /// ones `persist`'s codec serves, and TOOL-158's cross-check lives there.
    pub(crate) fn a_recipe() -> (super::super::Document, Recipe) {
        use super::super::{Document, DrawnCurve};
        use crate::kernel::topo::id::FeatureId;

        let mut document = Document::new();
        let square = vec![
            DVec3::ZERO,
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(1.0, 1.0, 0.0),
            DVec3::new(0.0, 1.0, 0.0),
        ];
        let outer = document.add_curve(
            DrawnCurve::closed_polyline(square, document.tolerance()).expect("a square is a ring"),
        );
        let recipe = Recipe::extrusion(
            FeatureId::new(4),
            ProfileSource::Curve { outer },
            DVec3::Z * 2.0,
        );
        (document, recipe)
    }

    /// A recipe is carried verbatim and answers the four questions a replay
    /// asks. Nothing here is normalised, defaulted or re-derived: the type is a
    /// carrier, and every diagnostic about it belongs to the replay.
    #[test]
    fn a_recipe_carries_exactly_what_a_replay_asks_for() {
        use crate::kernel::topo::id::FeatureId;

        let (_document, recipe) = a_recipe();
        assert_eq!(recipe.operation(), Operation::Extrusion);
        assert_eq!(recipe.feature(), FeatureId::new(4));
        assert_eq!(recipe.sweep(), DVec3::Z * 2.0);
        let ProfileSource::Curve { outer } = recipe.profile();
        assert_eq!(recipe.profile(), ProfileSource::Curve { outer });

        // A sweep is a vector, not a height: an oblique one survives unchanged,
        // which is the extension `extrude`'s own interface reserves.
        let oblique = Recipe::extrusion(
            FeatureId::new(4),
            recipe.profile(),
            DVec3::new(0.2, -0.1, 3.0),
        );
        assert_eq!(oblique.sweep(), DVec3::new(0.2, -0.1, 3.0));
        assert_ne!(oblique, recipe, "the sweep is part of the recipe");
    }

    /// **A recipe implies derived geometry**, in the only direction the type can
    /// enforce: the constructor that sets one is the derived one, and no public
    /// mutator adds, replaces or clears it. The converse is deliberately open —
    /// [`Element::derived`] is a derived element with no recipe, which is what a
    /// version 1 file decodes to.
    #[test]
    fn only_a_derived_element_can_carry_a_recipe() {
        let (_document, recipe) = a_recipe();

        for class in ElementClass::ALL {
            assert_eq!(Element::new(class).recipe(), None, "{class:?} authored");
            assert_eq!(
                Element::derived(class).recipe(),
                None,
                "{class:?} derived without one"
            );
            let parametric = Element::derived_from(class, recipe.clone());
            assert_eq!(parametric.recipe(), Some(&recipe), "{class:?} parametric");
            assert_eq!(parametric.provenance(), Provenance::Derived);
        }

        // The two derived constructors differ in exactly that field, which is what
        // makes "recipe-less derived" a state rather than a different kind of
        // element.
        let mut with = Element::derived_from(ElementClass::Wall, recipe);
        with.recipe = None;
        assert_eq!(with, Element::derived(ElementClass::Wall));
    }

    /// **Explode drops the recipe and keeps the solid** — the half of D25's
    /// one-way rule that `7.0` had to build rather than merely state.
    ///
    /// The geometry is the thing the user takes ownership of; the parameters that
    /// derived it are not a fact about an authored element, and keeping them would
    /// leave the first reader to decide whether the user's edits or the recipe
    /// were the truth. Afterwards the element is `==` to the authored element it
    /// has become, which is the strongest form of "nothing of the parametric layer
    /// is left".
    #[test]
    fn explode_drops_the_recipe_and_keeps_the_geometry() {
        let (solid, _) = two_solids();
        let (_document, recipe) = a_recipe();

        let mut wall = Element::derived_from(ElementClass::Wall, recipe);
        assert!(wall.set_derived_solid(solid), "regeneration's write path");
        wall.set_name(Some("Party wall".to_string()));

        assert!(wall.explode());
        assert_eq!(wall.recipe(), None, "the parameters survived the explosion");
        assert_eq!(wall.solid(), Some(solid), "the geometry did not survive it");
        assert_eq!(wall.provenance(), Provenance::Authored);

        let mut authored = Element::new(ElementClass::Wall);
        assert_eq!(authored.set_solid(Some(solid)), Ok(()));
        authored.set_name(Some("Party wall".to_string()));
        assert_eq!(wall, authored, "an exploded element is an authored element");

        // And there is no way back: no public mutator returns a recipe to it.
        assert!(!wall.explode());
        assert_eq!(wall.recipe(), None);
    }

    /// The recipe is regeneration's **input**, so every edit that is not an
    /// explosion leaves it alone — the same asymmetry [`Element::set_placement`]
    /// documents, and for the same reason: a rebuild reads these, so an edit to
    /// them survives one.
    #[test]
    fn a_recipe_survives_every_edit_but_the_explosion() {
        let (_document, recipe) = a_recipe();
        let mut wall = Element::derived_from(ElementClass::Wall, recipe.clone());

        wall.set_name(Some("Type A".to_string()));
        wall.set_placement(Placement::at(DVec3::new(1.0, 2.0, 3.0)).expect("finite"));
        wall.set_color_override(Some([10, 20, 30, 255]));
        wall.set_visible(false);
        wall.add_property_set(PropertySet::new("Pset_WallCommon"));
        wall.set_level_unchecked(None);
        assert_eq!(wall.set_solid(None), Err(GeometryError::Derived));

        assert_eq!(wall.recipe(), Some(&recipe), "an edit rewrote the recipe");
        assert_eq!(wall.provenance(), Provenance::Derived);
    }

    /// **The two write paths refuse in opposite directions**, which is what keeps
    /// the pair total: a hand-edit of derived geometry is refused by
    /// [`Element::set_solid`], and a *rebuild* of authored geometry is refused by
    /// [`Element::set_derived_solid`]. Neither can be talked into the other's job.
    #[test]
    fn regeneration_writes_exactly_where_a_hand_edit_is_refused() {
        let (first, second) = two_solids();
        let (_document, recipe) = a_recipe();

        let mut parametric = Element::derived_from(ElementClass::Wall, recipe);
        assert_eq!(
            parametric.set_solid(Some(first)),
            Err(GeometryError::Derived)
        );
        assert!(parametric.set_derived_solid(first));
        assert_eq!(parametric.solid(), Some(first));
        // A rebuild replaces wholesale, which is the whole of what `Derived` means.
        assert!(parametric.set_derived_solid(second));
        assert_eq!(parametric.solid(), Some(second));

        let mut authored = Element::new(ElementClass::Wall);
        assert!(
            !authored.set_derived_solid(first),
            "regeneration must not write geometry the user owns"
        );
        assert_eq!(authored.solid(), None, "the refusal must not half-apply");
        assert_eq!(authored.set_solid(Some(first)), Ok(()));

        // And exploding closes the derived door behind it.
        assert!(parametric.explode());
        assert!(!parametric.set_derived_solid(first));
        assert_eq!(parametric.solid(), Some(second), "the refusal wrote anyway");
    }

    /// **The edit's setter swaps the recipe and hands the old one back**, which
    /// is what lets the one caller restore it in place when the rebuild refuses
    /// (`7.3`). The element stays derived, the solid it may carry is untouched —
    /// swapping the parameters is not swapping the geometry, which is the rebuild
    /// beside this call — and nothing else moves.
    #[test]
    fn replace_recipe_swaps_the_recipe_and_returns_the_old_one() {
        use crate::kernel::topo::id::FeatureId;

        let (_document, recipe) = a_recipe();
        let edited = Recipe::extrusion(FeatureId::new(4), recipe.profile(), DVec3::Z * 3.5);
        let (solid, _) = two_solids();

        let mut wall = Element::derived_from(ElementClass::Wall, recipe.clone());
        assert!(wall.set_derived_solid(solid), "regeneration's write path");
        wall.set_name(Some("Party wall".to_string()));

        assert_eq!(wall.replace_recipe(edited.clone()), Some(recipe.clone()));
        assert_eq!(wall.recipe(), Some(&edited), "the new parameters are held");
        assert_eq!(wall.solid(), Some(solid), "the geometry was not the edit");
        assert_eq!(wall.provenance(), Provenance::Derived);
        assert_eq!(wall.name(), Some("Party wall"));

        // And restoring the old one is the same call the other way, which is
        // exactly what the document does when a rebuild refuses.
        assert_eq!(wall.replace_recipe(recipe.clone()), Some(edited));
        assert_eq!(wall.recipe(), Some(&recipe));
    }

    /// **A recipe implies a derived element, so the setter refuses an authored
    /// one exactly as the rebuild does** (D25): no recipe is stored, and the
    /// element is unchanged. The refusal is the guard, not the diagnostic — the
    /// document names the refusal before it ever gets here.
    #[test]
    fn replace_recipe_refuses_an_authored_element() {
        let (_document, recipe) = a_recipe();

        let mut authored = Element::new(ElementClass::Wall);
        let before = authored.clone();
        assert_eq!(authored.replace_recipe(recipe.clone()), None);
        assert_eq!(authored.recipe(), None, "the refusal stored anyway");
        assert_eq!(authored, before);

        // Exploding is the exit, and it closes this door with the rest: an
        // exploded element refuses on the same grounds an authored one does.
        let mut exploded = Element::derived_from(ElementClass::Wall, recipe.clone());
        assert!(exploded.explode());
        let before = exploded.clone();
        assert_eq!(exploded.replace_recipe(recipe), None);
        assert_eq!(exploded, before);
    }

    /// A recipe is part of the element in the `PartialEq` sense, so `1.2`'s undo
    /// ring can see a parameter edit at all — the argument
    /// [`one_unit_of_any_channel_is_a_different_element`] makes for colour,
    /// applied to the field a parametric command will actually edit.
    #[test]
    fn a_recipe_is_visible_to_a_snapshot() {
        use crate::kernel::topo::id::FeatureId;

        let (_document, recipe) = a_recipe();
        let base = Element::derived_from(ElementClass::Wall, recipe.clone());

        for other in [
            Recipe::extrusion(FeatureId::new(4), recipe.profile(), DVec3::Z * 2.001),
            Recipe::extrusion(FeatureId::new(5), recipe.profile(), recipe.sweep()),
        ] {
            let edited = Element::derived_from(ElementClass::Wall, other);
            assert_ne!(base, edited, "a snapshot cannot see the parameter edit");
        }

        let restored = base.clone();
        assert_eq!(
            restored.recipe(),
            Some(&recipe),
            "it did not survive a clone"
        );
        assert_eq!(restored, base);
    }

    // -- placement: the frame an element is defined in (`0.6c`, D25) ----------

    /// Rounding slack for quantities that are unit or orthogonal **by
    /// construction**. Deliberately not `Tolerance::linear` (1e-7 m), which would
    /// let a genuinely skew or scaled frame pass: every claim below is about a
    /// handful of dot products, which is a few ulps. Same constant and same
    /// reasoning as `cplane.rs`'s own tests.
    const PLACEMENT_EPS: f64 = 1e-14;

    /// The identity, a pure translation, a tilted frame, and one built from a
    /// normal inside the arbitrary-axis pole cone — the four shapes a placement
    /// can take today. Every general property below is checked against all of
    /// them.
    fn sample_placements() -> Vec<Placement> {
        let tol = crate::kernel::tol::Tolerance::default();
        vec![
            Placement::identity(),
            Placement::at(DVec3::new(3.0, -4.0, 5.0)).expect("a finite origin"),
            Placement::from_frame(
                CPlane::new(
                    DVec3::new(-12.5, 8.0, 2.25),
                    DVec3::new(1.0, 1.0, 0.0),
                    DVec3::new(-1.0, 1.0, 0.5),
                    &tol,
                )
                .expect("two non-parallel directions span a frame"),
            ),
            Placement::from_frame(
                CPlane::from_normal(DVec3::new(0.0, 0.0, 4.0), DVec3::new(0.001, -0.002, 1.0))
                    .expect("a usable normal"),
            ),
        ]
    }

    fn local_points() -> [DVec3; 5] {
        [
            DVec3::ZERO,
            DVec3::X,
            DVec3::Y,
            DVec3::new(0.9, 2.1, 0.0),
            DVec3::new(-37.5, 82.25, 12.0),
        ]
    }

    /// The measurement that this row changes no behaviour: everything starts at
    /// the identity, and the identity is a no-op **in the bits**, not merely
    /// within a tolerance. A placement that perturbed a coordinate by an ulp would
    /// still have moved every solid in the document.
    #[test]
    fn every_element_starts_at_the_identity_and_the_identity_moves_nothing() {
        assert_eq!(Placement::default(), Placement::identity());
        assert_eq!(
            Placement::at(DVec3::ZERO),
            Some(Placement::identity()),
            "a world-aligned frame at the origin is the identity, spelled twice"
        );

        for class in ElementClass::ALL {
            assert_eq!(
                Element::new(class).placement(),
                Placement::identity(),
                "{class:?} from the ordinary constructor"
            );
            assert_eq!(
                Element::derived(class).placement(),
                Placement::identity(),
                "{class:?} from the derived constructor"
            );
        }

        let identity = Placement::identity();
        assert_eq!(identity.origin(), DVec3::ZERO);
        for point in local_points() {
            assert_eq!(identity.to_model(point), point);
            assert_eq!(identity.from_model(point), point);
        }
    }

    /// A placement rotates and translates and does nothing else: every distance
    /// and every angle survives it, and it inverts exactly.
    ///
    /// This is what lets a tolerance stated in the element's own frame mean the
    /// same physical distance in model space (`AGENTS.md` invariant 4). A
    /// placement carrying a scale would break that per element, silently.
    #[test]
    fn a_placement_is_a_rigid_motion() {
        for placement in sample_placements() {
            let points = local_points();
            for (i, &a) in points.iter().enumerate() {
                let there = placement.to_model(a);
                let back = placement.from_model(there);
                assert!(
                    back.distance(a) <= PLACEMENT_EPS * a.length().max(1.0),
                    "{a} -> {there} -> {back}"
                );
                for &b in &points[i + 1..] {
                    let local = (b - a).length();
                    let model = (placement.to_model(b) - placement.to_model(a)).length();
                    assert!(
                        (model - local).abs() <= PLACEMENT_EPS * local.max(1.0),
                        "distance {local} became {model}"
                    );
                }
            }

            let origin = placement.to_model(DVec3::ZERO);
            assert_eq!(origin, placement.origin(), "local zero is the frame origin");
            let arms = [
                DVec3::X,
                DVec3::Y,
                DVec3::Z,
                DVec3::new(1.0, 2.0, 3.0).normalize(),
            ];
            for (i, &u) in arms.iter().enumerate() {
                for &v in &arms[i + 1..] {
                    let before = u.angle_between(v);
                    let after = (placement.to_model(u) - origin)
                        .angle_between(placement.to_model(v) - origin);
                    assert!((before - after).abs() <= 1e-12, "{before} != {after}");
                }
            }
        }
    }

    /// No constructible placement is mirrored, and none carries a scale — the
    /// property the row required, asserted directly rather than inferred from
    /// [`CPlane`]'s documentation.
    ///
    /// A left-handed frame would invert every face normal in the solid it placed,
    /// and nothing downstream would catch it: tessellation trusts the winding it
    /// is given and `validate_solid` checks topology, not handedness.
    #[test]
    fn no_placement_can_be_mirrored_or_scaled() {
        for placement in sample_placements() {
            let frame = placement.frame();
            let (x, y, z) = (frame.x_axis(), frame.y_axis(), frame.z_axis());
            for (name, axis) in [("x", x), ("y", y), ("z", z)] {
                assert!(axis.is_finite(), "{name} axis must be finite");
                assert!(
                    (axis.length() - 1.0).abs() <= PLACEMENT_EPS,
                    "{name} axis is not unit: {}",
                    axis.length()
                );
            }
            assert!(x.dot(y).abs() <= PLACEMENT_EPS, "x . y != 0");
            assert!(y.dot(z).abs() <= PLACEMENT_EPS, "y . z != 0");
            assert!(z.dot(x).abs() <= PLACEMENT_EPS, "z . x != 0");
            let determinant = x.cross(y).dot(z);
            assert!(
                (determinant - 1.0).abs() <= PLACEMENT_EPS,
                "determinant {determinant}, must be +1"
            );
            assert!(placement.origin().is_finite());
        }
    }

    /// Fail closed, like every other frame in the crate. A `NaN` origin would
    /// poison every coordinate resolved through the placement, and falling back to
    /// the identity would silently substitute a different frame than the caller
    /// asked for.
    #[test]
    fn a_placement_with_no_usable_origin_or_direction_is_refused() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(Placement::at(DVec3::new(bad, 0.0, 0.0)).is_none(), "{bad}");
            assert!(Placement::at(DVec3::new(0.0, bad, 0.0)).is_none(), "{bad}");
            assert!(Placement::at(DVec3::new(0.0, 0.0, bad)).is_none(), "{bad}");
        }

        // The general path inherits every refusal `CPlane` makes, which is exactly
        // why `from_frame` is infallible: a frame that does not exist cannot be
        // placed, so there is nothing left here to validate a second time.
        let tol = crate::kernel::tol::Tolerance::default();
        assert!(CPlane::new(DVec3::ZERO, DVec3::X, DVec3::X, &tol).is_none());
        assert!(CPlane::new(DVec3::ZERO, DVec3::X, DVec3::ZERO, &tol).is_none());
        assert!(CPlane::new(DVec3::splat(f64::NAN), DVec3::X, DVec3::Y, &tol).is_none());
        assert!(CPlane::from_normal(DVec3::ZERO, DVec3::ZERO).is_none());
    }

    /// The boundary this row must not cross: storing a frame is the whole change.
    /// The solid handle is the one that was already there, every other field is
    /// untouched, and restoring the identity restores the element exactly — so
    /// nothing was moved *into* the frame.
    #[test]
    fn placing_an_element_frames_it_and_moves_nothing() {
        let (solid, _) = two_solids();
        let placement = Placement::at(DVec3::new(6.0, -2.5, 3.0)).expect("a finite origin");

        let mut wall = Element::new(ElementClass::Wall);
        wall.set_name(Some("Party wall".to_string()));
        wall.add_property_set(PropertySet::new("Pset_WallCommon"));
        assert_eq!(wall.set_solid(Some(solid)), Ok(()));
        let before = wall.clone();

        wall.set_placement(placement);
        assert_eq!(wall.placement(), placement);
        assert_eq!(
            wall.solid(),
            before.solid(),
            "geometry is framed, not moved"
        );
        assert_eq!(wall.name(), before.name());
        assert_eq!(wall.class(), before.class());
        assert_eq!(wall.provenance(), before.provenance());
        assert_eq!(wall.property_sets(), before.property_sets());

        // Reversible, unlike `explode`: a placement is a value, not a decision.
        wall.set_placement(Placement::identity());
        assert_eq!(wall, before);
    }

    /// D25's asymmetry, which is the substance of this field rather than an
    /// oversight: a derived element's **solid** is regeneration's output and a
    /// hand-edit of it is refused, while its **placement** is regeneration's
    /// input and survives every rebuild. Moving a parametric wall is not a
    /// hand-edit of its geometry, and a product that made the user explode an
    /// element to move it would have misread the rule as "derived means frozen".
    #[test]
    fn a_derived_element_can_be_moved_without_exploding_it() {
        let placement = Placement::at(DVec3::new(0.0, 0.0, 3.0)).expect("a finite origin");
        let mut wall = Element::derived(ElementClass::Wall);

        assert_eq!(wall.set_solid(None), Err(GeometryError::Derived));
        wall.set_placement(placement);

        assert_eq!(wall.placement(), placement);
        assert_eq!(
            wall.provenance(),
            Provenance::Derived,
            "moving an element must not explode it"
        );
    }

    // -- colour and label: the display state a save must not drop (`F0a`, P5) --

    /// The label is kept **verbatim**, and absence is not emptiness.
    ///
    /// Both halves are `F1`'s problem the moment an encoder exists: a writer that
    /// trimmed, case-folded or substituted a placeholder would round-trip a
    /// different document than it was handed, and one that wrote `None` and
    /// `Some("")` as the same bytes would lose a distinction the model can make.
    /// The model's promise is that there is nothing to guess.
    #[test]
    fn a_label_is_stored_verbatim_and_absence_is_not_emptiness() {
        let mut wall = Element::new(ElementClass::Wall);
        for label in ["", " ", "  Party wall  ", "Kjeller — nivå 2", "壁", "a\nb"] {
            wall.set_name(Some(label.to_string()));
            assert_eq!(wall.name(), Some(label), "{label:?} came back changed");
        }

        let mut unnamed = Element::new(ElementClass::Wall);
        let mut empty = Element::new(ElementClass::Wall);
        empty.set_name(Some(String::new()));
        assert_eq!(unnamed.name(), None);
        assert_eq!(empty.name(), Some(""));
        assert_ne!(unnamed, empty, "unnamed is not named the empty string");

        unnamed.set_name(Some(String::new()));
        assert_eq!(unnamed, empty);
        unnamed.set_name(None);
        assert_eq!(unnamed.name(), None, "a label clears back to absent");
    }

    /// Nothing is coloured unless someone colours it, and [`None`] is the absence
    /// of an override rather than a stored default.
    ///
    /// That distinction is the whole reason the field is an `Option`: "the user
    /// chose this grey" and "nobody chose" must stay distinguishable, because only
    /// the first should survive a change of the default the consumer resolves.
    #[test]
    fn nothing_is_coloured_unless_someone_colours_it() {
        for class in ElementClass::ALL {
            assert_eq!(
                Element::new(class).color_override(),
                None,
                "{class:?} from the ordinary constructor"
            );
            assert_eq!(
                Element::derived(class).color_override(),
                None,
                "{class:?} from the derived constructor"
            );
        }
    }

    /// Bytes are exact and positional: every value of every channel comes back
    /// unchanged, and the four channels neither permute nor bleed into each other.
    ///
    /// This is what P5 bought by storing bytes rather than floats — there is no
    /// quantisation step between what a caller set and what an encoder will write,
    /// so equality is equality and not a comparison within a tolerance.
    #[test]
    fn a_colour_override_stores_the_exact_bytes_it_was_given() {
        let one_channel = |channel: usize, value: u8| {
            let mut bytes = [0u8; 4];
            bytes[channel] = value;
            bytes
        };

        let mut wall = Element::new(ElementClass::Wall);
        wall.set_color_override(Some([1, 2, 3, 4]));
        assert_eq!(
            wall.color_override(),
            Some([1, 2, 3, 4]),
            "channels swapped"
        );

        for channel in 0..4 {
            for value in 0..=u8::MAX {
                let bytes = one_channel(channel, value);
                wall.set_color_override(Some(bytes));
                assert_eq!(wall.color_override(), Some(bytes), "{bytes:?}");
            }
        }

        // Fully transparent and fully opaque black are both colours, and neither
        // is the absence of one: an alpha of zero must not read as "unset".
        for bytes in [[0, 0, 0, 0], [0, 0, 0, 255], [255; 4]] {
            wall.set_color_override(Some(bytes));
            assert_eq!(wall.color_override(), Some(bytes));
        }
        wall.set_color_override(None);
        assert_eq!(wall.color_override(), None);
    }

    /// A recolour changes the element in the `PartialEq` sense, and one unit of
    /// any channel is enough.
    ///
    /// `1.2` records undo as one whole-`Document` snapshot per completed command,
    /// so a colour that compared equal either way would let a future `SetColor` be
    /// skipped by Ctrl-Z — invisible until a user recolours something and then
    /// presses it. That is the same argument `2.3` makes for putting `visible` in
    /// the document rather than in the scene, and it applies here for free only
    /// because the field is inside the value that gets snapshotted.
    #[test]
    fn one_unit_of_any_channel_is_a_different_element() {
        for channel in 0..4 {
            let base = [128u8; 4];
            let mut nudged = base;
            nudged[channel] = base[channel] + 1;

            let mut a = Element::new(ElementClass::Wall);
            let mut b = Element::new(ElementClass::Wall);
            a.set_color_override(Some(base));
            b.set_color_override(Some(nudged));
            assert_ne!(a, b, "channel {channel} is not compared");
        }

        let plain = Element::new(ElementClass::Wall);
        let mut black = plain.clone();
        black.set_color_override(Some([0, 0, 0, 255]));
        assert_ne!(plain, black, "an override is not the absence of one");
    }

    /// Colour is display state and touches nothing else: setting it moves no
    /// geometry, no semantics and no provenance, and clearing it restores the
    /// element exactly — an override is a value, not a decision, so unlike
    /// [`Element::explode`] it is reversible.
    #[test]
    fn colouring_an_element_changes_only_its_colour() {
        let (solid, _) = two_solids();
        let mut wall = Element::new(ElementClass::Wall);
        wall.set_name(Some("Party wall".to_string()));
        wall.add_property_set(PropertySet::new("Pset_WallCommon"));
        assert_eq!(wall.set_solid(Some(solid)), Ok(()));
        wall.set_placement(Placement::at(DVec3::new(6.0, -2.5, 3.0)).expect("finite"));
        let before = wall.clone();

        wall.set_color_override(Some([0x2e, 0x9f, 0x4a, 0xff]));
        assert_eq!(wall.color_override(), Some([0x2e, 0x9f, 0x4a, 0xff]));
        assert_eq!(wall.name(), before.name());
        assert_eq!(wall.class(), before.class());
        assert_eq!(wall.solid(), before.solid());
        assert_eq!(wall.placement(), before.placement());
        assert_eq!(wall.provenance(), before.provenance());
        assert_eq!(wall.property_sets(), before.property_sets());

        wall.set_color_override(None);
        assert_eq!(
            wall, before,
            "clearing restores; it does not store a default"
        );
    }

    /// A derived element can be recoloured without exploding it, and the reason is
    /// plainer than [`Element::set_placement`]'s: colour is not geometry at all, so
    /// no rebuild overwrites it and no edit of it is discarded. Refusing would only
    /// force a user to destroy a parametric element to change its colour.
    #[test]
    fn a_derived_element_can_be_recoloured_without_exploding_it() {
        let mut wall = Element::derived(ElementClass::Wall);
        assert_eq!(wall.set_solid(None), Err(GeometryError::Derived));

        wall.set_color_override(Some([10, 20, 30, 255]));
        assert_eq!(wall.color_override(), Some([10, 20, 30, 255]));
        assert_eq!(
            wall.provenance(),
            Provenance::Derived,
            "recolouring must not explode the element"
        );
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
    ///
    /// Moved here with the function (`F4d`); `persist/export/gltf.rs` keeps
    /// asserting the numbers that reach a file, so the pin exists at both ends.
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
    }

    /// The whole decode rule, which is what both consumers actually call: bytes
    /// over 255, the three colour channels through the curve **in place**, and
    /// the alpha scaled and never curved.
    ///
    /// The alpha half is the assertion worth having twice. Coverage is not a
    /// perceptual quantity and D51 stores it linear, so decoding it would make
    /// every translucent surface wrong in proportion to how transparent it is —
    /// and blamed on the viewer. Here the same byte sits in a colour slot and in
    /// the alpha slot, and the two must come out different.
    #[test]
    fn a_stored_colour_decodes_to_linear_with_its_alpha_left_alone() {
        assert_eq!(srgb_bytes_to_linear([0, 0, 0, 255]), [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(srgb_bytes_to_linear([255; 4]), [1.0; 4]);

        // Mid-grey is ~0.216 of the light, not 0.502 — the gap a naive division
        // by 255 would leave in every colour a user picked.
        let mid = srgb_bytes_to_linear([128; 4])[0];
        assert!((mid - 0.215_86).abs() < 1.0e-4, "{mid}");
        assert!(
            (mid - 128.0 / 255.0).abs() > 0.25,
            "the naive division would pass this test"
        );

        for alpha in [0u8, 1, 128, 254, 255] {
            let decoded = srgb_bytes_to_linear([alpha, 0, 0, alpha]);
            assert_eq!(decoded[3], f64::from(alpha) / 255.0, "alpha {alpha}");
            if alpha != 0 && alpha != u8::MAX {
                assert_ne!(
                    decoded[0], decoded[3],
                    "the curve was applied to alpha {alpha}"
                );
            }
        }

        // Channels do not permute or bleed.
        assert_eq!(srgb_bytes_to_linear([255, 0, 0, 0]), [1.0, 0.0, 0.0, 0.0]);
        assert_eq!(srgb_bytes_to_linear([0, 255, 0, 0]), [0.0, 1.0, 0.0, 0.0]);
        assert_eq!(srgb_bytes_to_linear([0, 0, 255, 0]), [0.0, 0.0, 1.0, 0.0]);
    }

    /// Everything the user commits to is visible, whichever constructor made it.
    ///
    /// The mutation this catches is a `false` default, which would look like six
    /// broken drawing tools rather than one wrong field.
    #[test]
    fn a_new_element_is_visible() {
        for class in ElementClass::ALL {
            assert!(Element::new(class).visible(), "{class:?} authored");
            assert!(Element::derived(class).visible(), "{class:?} derived");
        }
    }

    /// **Hiding is not deleting.** The class, the name, the level reference, the
    /// solid, the placement, the provenance and the properties all survive, and
    /// showing again restores the element *exactly* — `==` to what it was, which
    /// is the strongest form of "without re-adding it".
    #[test]
    fn hiding_an_element_keeps_everything_but_the_flag() {
        let (solid, _) = two_solids();
        let mut wall = Element::new(ElementClass::Wall);
        wall.set_name(Some("Party wall".to_string()));
        wall.add_property_set(PropertySet::new("Pset_WallCommon"));
        assert_eq!(wall.set_solid(Some(solid)), Ok(()));
        wall.set_placement(Placement::at(DVec3::new(6.0, -2.5, 3.0)).expect("finite"));
        wall.set_color_override(Some([0x2e, 0x9f, 0x4a, 0xff]));
        let shown = wall.clone();

        assert!(wall.set_visible(false));
        assert!(!wall.visible());
        assert_eq!(wall.name(), shown.name());
        assert_eq!(wall.class(), shown.class());
        assert_eq!(wall.solid(), shown.solid(), "the geometry is still there");
        assert_eq!(wall.placement(), shown.placement());
        assert_eq!(wall.provenance(), shown.provenance());
        assert_eq!(wall.color_override(), shown.color_override());
        assert_eq!(wall.property_sets(), shown.property_sets());

        assert!(wall.set_visible(true));
        assert_eq!(wall, shown, "showing restores; it does not rebuild");
    }

    /// Hiding changes the element in the `PartialEq` sense, and the change
    /// survives a clone — which together are the whole of "visibility is
    /// undoable".
    ///
    /// `1.2` records undo as one whole-`Document` snapshot per completed command,
    /// and a snapshot is a `Clone` compared with `==`. A `visible` that lived in
    /// `Scene` would be outside that snapshot and Ctrl-Z would silently skip a
    /// `Hide`; a `visible` that did not affect equality would push a snapshot
    /// identical to the last and cost the user a Ctrl-Z that does nothing. This
    /// pins both halves at the level the ring actually reads.
    #[test]
    fn hiding_is_visible_to_a_snapshot() {
        let shown = Element::new(ElementClass::Slab);
        let mut hidden = shown.clone();
        assert!(hidden.set_visible(false));
        assert_ne!(shown, hidden, "a snapshot cannot see the hide");

        let restored = hidden.clone();
        assert!(!restored.visible(), "the flag did not survive the clone");
        assert_eq!(restored, hidden);
    }

    /// `set_visible` answers *did anything change*, so a `Hide` of an already
    /// hidden element can decline to take an undo record rather than pushing a
    /// snapshot identical to the last one.
    #[test]
    fn set_visible_reports_whether_anything_changed() {
        let mut wall = Element::new(ElementClass::Wall);
        assert!(!wall.set_visible(true), "already shown");
        assert!(wall.set_visible(false));
        assert!(!wall.set_visible(false), "already hidden");
        assert!(wall.set_visible(true));
    }

    /// The mirror reads **one** value carrying **every** channel, so a refresh
    /// cannot learn visibility and forget colour. That is `2.3`'s correction to
    /// `F0a`, and the mutation it catches is a `display()` that hardcodes one
    /// field instead of reading it.
    #[test]
    fn display_carries_every_channel() {
        let mut wall = Element::new(ElementClass::Wall);
        assert_eq!(
            wall.display(),
            DisplayState {
                visible: true,
                color_override: None,
            }
        );

        wall.set_color_override(Some([1, 2, 3, 4]));
        wall.set_visible(false);
        assert_eq!(
            wall.display(),
            DisplayState {
                visible: false,
                color_override: Some([1, 2, 3, 4]),
            }
        );
        // Each accessor agrees with the bundle, so the two readings of one fact
        // cannot drift.
        assert_eq!(wall.display().visible, wall.visible());
        assert_eq!(wall.display().color_override, wall.color_override());
    }

    /// A derived element hides without exploding, on colour's grounds and not
    /// geometry's: visibility is not geometry, so no rebuild overwrites it.
    #[test]
    fn a_derived_element_can_be_hidden_without_exploding_it() {
        let mut wall = Element::derived(ElementClass::Wall);
        assert_eq!(wall.set_solid(None), Err(GeometryError::Derived));

        assert!(wall.set_visible(false));
        assert!(!wall.visible());
        assert_eq!(
            wall.provenance(),
            Provenance::Derived,
            "hiding must not explode the element"
        );
    }
}
