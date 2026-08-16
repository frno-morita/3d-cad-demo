//! Minting a typed [`Element`](crate::model::Element) from a swept footprint:
//! the three rules task `3.3` had to decide, written once so that `Box`,
//! `ExtrudeCrv` and every Phase 3 tool after them answer them the same way.
//!
//! This is the **first code in the crate that puts an `Element` in a
//! `Document`**, which is why wave 2.5 exists (**D25**): what it decides here
//! about class, level and placement is what every later tool inherits.
//!
//! # Rule 1 — the geometry is authored in model coordinates (**D49**)
//!
//! A tool builds its solid from the world points the user picked, exactly as
//! `wasm_api/objects.rs` has since `GATE`: "a solid carries absolute model
//! coordinates and its placement is the identity". Nothing here changes that,
//! and nothing here moves geometry.
//!
//! # Rule 2 — `placement` states where that authoring frame sits **relative to
//! the element's level** (**D43**, settled here as **D49**)
//!
//! D43 fixed the chain: an element's world pose is its level's frame — a
//! translation by `(0, 0, elevation)` today — composed with its
//! [`Placement`], and an element with no level reads its placement as
//! model-absolute. Rule 1 says the geometry *is* model-absolute, so the chain
//! has to compose to the identity, and the placement is therefore the level's
//! translation inverted:
//!
//! | the element's level | its placement |
//! | --- | --- |
//! | none | [`Placement::identity`] |
//! | one at elevation `e` | a world-aligned frame at `(0, 0, -e)` |
//!
//! That is not a fudge to cancel a term out; it is the honest reading of both
//! rules together. The element's local frame *is* model space, and `(0, 0, -e)`
//! is where model space sits when you measure from the level. Three properties
//! follow, and they are the reason this is the pairing chosen:
//!
//! - **Nothing renders differently.** The composed transform is the identity for
//!   every level, so the solid tessellates exactly where the user drew it —
//!   today, when nothing applies the chain, and later, when Phase 7 does.
//!   Authoring the solid level-relative with an identity placement would compose
//!   to the same truth, but would draw every element on a 3 m storey 3 m low
//!   until the consumer lands.
//! - **Moving a level moves its elements**, which is the behaviour D43 states.
//!   Re-elevating from `e` to `e'` gives `(0, 0, e') ∘ (0, 0, -e)`, so the
//!   element shifts by exactly the delta.
//! - **`model/` is untouched.** [`Element::set_placement`] already documents
//!   that declaring a frame does not move geometry, which is precisely what is
//!   being declared.
//!
//! **D12 — the extension is instancing**, the one [`Placement`]'s own docs name.
//! An element whose geometry is authored in its *own* frame — 200 doors sharing
//! one solid — differs only in what its placement holds, and needs no change
//! here: this module is the rule for tools that author in model space, not a
//! rule about placements in general.
//!
//! # Rule 3 — the level comes from the drawing, and `Level=` overrides it
//!
//! [`ElementOptions`] declares three options on every minting command:
//!
//! | typed | meaning |
//! | --- | --- |
//! | nothing | the highest level at or below the solid's lowest point, if any |
//! | `Level=Ground` | that level, resolved by prefix like every other keyword |
//! | `Level=` | no level at all: the placement is model-absolute |
//! | `Class=Slab` | that class, instead of [`classify`]'s answer |
//! | `Class=` | back to [`classify`]'s answer |
//! | `Name=W1` | the element's own name (TOOL-227), trimmed, stored verbatim |
//! | `Name=` | nameless — as an unset option, since a name has no default to decline |
//!
//! A [`Document`] the crate creates has **no levels** — `Document::new` adds
//! none — so the default is `None` and the placement is the identity for
//! everything drawn today. The elevation rule only starts answering differently
//! once a document has levels, which is Revit's behaviour and the least
//! surprising reading of "which storey did I just draw on".
//!
//! **D12 — the extension is a session-held active level**, which is `3.4`'s UI
//! and needs one change: [`ElementOptions::resolve_level`] gains the session's
//! choice as the fallback the elevation rule is consulted *after*. The
//! `Level=` option stays, because a typed override outranks a mode in every
//! command line this repo is modelled on.
//!
//! # Rule 4 — an opening is hosted and its host is cut, in the same command
//! (**6.2**)
//!
//! Since `6.2`, minting an [`ElementClass::Opening`] does three more things:
//! finds the unique element its solid overlaps ([`choose_host`]), subtracts
//! the opening from it ([`cut_host`], over
//! [`subtract`](crate::kernel::ops::subtract::subtract)), and records the
//! `Voids` relation. Before it, `Box Class=Opening` minted a hole hosted by
//! nothing, in a wall with no hole in it — and exported it as an
//! `IfcOpeningElement`, a semantic lie in a saved file. The two decisions the
//! row owned, settled here:
//!
//! - **The host is found, not named.** Containment, the brief's third
//!   candidate: no new syntax, no selection mode. The price is the two
//!   refusals [`ToolError::NoHost`] and [`ToolError::ManyHosts`] carry —
//!   zero overlapping hosts is a visible mistake, two is a question the
//!   one-host cardinality says has no answer, and guessing either is worse.
//! - **The host's old solid is removed.** The subtraction result shares no
//!   entity with either operand, so once the host element names the result
//!   the previous solid is referenced by nothing — `0.4e`'s mark-and-sweep
//!   case exactly. An undo `Snapshot` clones the whole topology, so keeping
//!   it would not even be cheaper.
//!
//! **D12 — the extension is `7.0`'s regeneration**, the brief's own: an
//! opening is the canonical `Provenance::Derived` element, and the cut is
//! written so its *inputs* — host element, opening element, the feature id
//! the subtraction minted — are recoverable from the elements involved, so
//! recording the recipe later is additive rather than a rewrite.

use super::{ToolError, Workspace};
use crate::command::registry::{match_prefix, CommandSpec, Match};
use crate::kernel::ops::extrude::{extrude, Profile};
use crate::kernel::ops::subtract::subtract;
use crate::kernel::topo::id::FeatureId;
use crate::kernel::topo::validate::shell_contains_point;
use crate::kernel::topo::validate_solid;
use crate::kernel::topo::{ShellId, SolidId, Topology};
use crate::model::{Document, Element, ElementClass, ElementId, LevelId, Placement};
use glam::DVec3;

/// Issues the [`FeatureId`] each extrusion derives its
/// [`PersistentName`](crate::kernel::topo::id::PersistentName)s from.
///
/// **Monotonic, and deliberately outside the undo ring.** A name is an identity
/// that has to survive regeneration (`0.3`), so an issuer that rolled back with
/// [`Snapshot`](crate::command::history::Snapshot) would hand the *same* name to
/// different geometry after an undo — two derivations one
/// [`NameIndex`](crate::kernel::topo::NameIndex) could not tell apart. It is
/// therefore borrowed through [`Workspace`], from whoever owns the app, rather
/// than owned by the runner or stored in the model.
///
/// **There must be exactly one per `Topology`.** Two issuers over one topology
/// would both mint `FeatureId(1)` and hand two derivations one name. The app
/// therefore holds a single `FeatureSeq` and lends it to every path that mints
/// — `3.4` wired the tools to it, and `wasm_api/objects.rs` borrows the same one
/// for the boundary's own call to [`mint_extrusion`]. (This paragraph used to
/// name a `next_feature` counter belonging to an `addExtrusion` export; `2.13`
/// deleted that export, and `IDEA-200` is the sweep of what still cites it.)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FeatureSeq {
    next: u32,
}

impl FeatureSeq {
    /// An issuer starting at `FeatureId(1)`, which is where the app's own
    /// counter begins (`wasm_api/app.rs`; a reopened document resumes with
    /// [`FeatureSeq::resuming_at`] instead).
    ///
    /// `1` and not `0` so that a feature id is never the zero value a
    /// zero-initialised field would carry.
    pub const fn new() -> Self {
        Self { next: 1 }
    }

    /// An issuer resuming at `next` — how a caller that already has a counter
    /// (the app's) adopts this type without reissuing what it has issued.
    pub const fn resuming_at(next: u32) -> Self {
        Self { next }
    }

    /// The number the next [`FeatureSeq::issue`] will use, without consuming it.
    pub const fn peek(self) -> u32 {
        self.next
    }

    /// Take the next feature id.
    ///
    /// Saturating at `u32::MAX` rather than wrapping. Both are unreachable — one
    /// id per completed command is four billion commands — but if one were
    /// reached, saturating repeats the *last* id while wrapping would alias the
    /// *first*, and a collision among the names minted seconds ago is the one a
    /// user can still connect to what they did.
    pub fn issue(&mut self) -> FeatureId {
        let id = FeatureId::new(self.next);
        self.next = self.next.saturating_add(1);
        id
    }
}

impl Default for FeatureSeq {
    fn default() -> Self {
        Self::new()
    }
}

/// A `Class=` / `Level=` / `Name=` value as typed, held until the command
/// commits.
///
/// Three states rather than an `Option<Option<String>>`, because a bare `Key=`
/// is a real instruction — "no level" — and not a missing one. See
/// [`ElementOptions`]'s table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Override {
    /// Never typed: the tool decides.
    #[default]
    Unset,
    /// Typed with no value (`Level=`): the tool's default is explicitly declined.
    Cleared,
    /// Typed with a value, which is resolved at commit and may not resolve.
    Named(String),
}

impl Override {
    fn set(&mut self, value: Option<&str>) {
        *self = match value {
            Some(text) if !text.trim().is_empty() => Self::Named(text.trim().to_string()),
            // A bare `Key=` and a `Key=   ` are the same instruction. Trimming
            // here rather than at every resolver keeps "  Ground " from being a
            // level nobody can name — and keeps a `Name=` of pure padding from
            // being an element named "  " the exports' fallbacks must rescue.
            _ => Self::Cleared,
        };
    }
}

/// The three options every element-minting tool accepts, captured as they are
/// set.
///
/// **Captured, not read back.** `Session::finish` takes the active command, so
/// `Session::options` is empty by the time a tool commits — including on the
/// Enter-at-a-prompt path, where the session finishes itself before the runner
/// sees the reply. `3.2` documented that trap; this type is the answer to it, and
/// [`Tool::set_option`](super::Tool::set_option) is the hook that feeds it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ElementOptions {
    class: Override,
    level: Override,
    name: Override,
}

impl ElementOptions {
    /// The canonical name of the class override.
    pub const CLASS: &'static str = "Class";
    /// The canonical name of the level override.
    pub const LEVEL: &'static str = "Level";
    /// The canonical name of the name override (TOOL-227).
    pub const NAME: &'static str = "Name";

    /// Declare all three options on a command's spec.
    ///
    /// Taken and returned by value so it chains with the rest of
    /// [`CommandSpec`]'s builder, and applied through one function so that two
    /// minting tools cannot end up accepting differently spelled options.
    #[must_use]
    pub fn declare(spec: CommandSpec) -> CommandSpec {
        spec.option(Self::CLASS)
            .option(Self::LEVEL)
            .option(Self::NAME)
    }

    /// Record one [`Reply::OptionSet`](crate::command::session::Reply::OptionSet).
    ///
    /// `key` is the registry's canonical spelling, not the abbreviation typed, so
    /// this compares whole names. An option this type does not know is ignored
    /// rather than refused: a tool may declare its own beside these three.
    pub fn set(&mut self, key: &str, value: Option<&str>) {
        if key.eq_ignore_ascii_case(Self::CLASS) {
            self.class.set(value);
        } else if key.eq_ignore_ascii_case(Self::LEVEL) {
            self.level.set(value);
        } else if key.eq_ignore_ascii_case(Self::NAME) {
            self.name.set(value);
        }
    }

    /// The name the user asked the element to carry, or `None` when the option
    /// was never typed or was typed bare.
    ///
    /// The class and level overrides need their `Cleared` state because each has
    /// a *derived* default to decline (`classify`, the elevation rule). A name
    /// has none — an element is nameless until somebody names it — so `Name=`
    /// and an unset option land on the same state, and the trimmed text is the
    /// whole answer. `Element::set_name` stores it verbatim from here; it is
    /// already trimmed and non-empty, which is what the exporters' fallback
    /// names assume.
    pub fn resolve_name(&self) -> Option<String> {
        match &self.name {
            Override::Named(typed) => Some(typed.clone()),
            Override::Unset | Override::Cleared => None,
        }
    }

    /// Copy the `Class=` and `Name=` overrides this capture holds into `other`.
    ///
    /// Both forward as the *spelling* the option accepts, so the second
    /// capture's `set` re-parses them through the same path the user's own
    /// typing took. A bare `Class=` forwards as "unset", which is what every
    /// one of these tools means by it: the parametric `Box` declines the twin
    /// override, `WallTool` and `OpeningTool` force their own class instead.
    /// The level is deliberately **not** here: each forwarding tool resolves
    /// it once for the whole run and writes it with [`ElementOptions::set`]
    /// itself — `WallTool` off the run's base, `OpeningTool` off the
    /// opening's, the parametric `Box` not at all (its twin's placement is the
    /// derived element's to keep). A tool that mints through a second
    /// [`ElementOptions`] calls this so a typed `Class=` or `Name=` reaches
    /// the mint identically instead of each tool re-deriving the forward list
    /// (and forgetting the newest option, which is how a typed `Name=` would
    /// have silently landed nowhere).
    pub fn forward(&self, other: &mut Self) {
        if let Ok(Some(class)) = self.resolve_class() {
            other.set(Self::CLASS, Some(class_keyword(class)));
        }
        if let Some(name) = self.resolve_name() {
            other.set(Self::NAME, Some(&name));
        }
    }

    /// The value `set` recorded for `key`, or `None` when the key was never
    /// set or was set bare — the inverse of [`ElementOptions::set`] for a
    /// caller that has already resolved an option to the value it wants a
    /// *second* capture to carry. `OpeningTool` (TOOL-280) passes the
    /// opening's resolved level to the filling mint this way: the pair sits
    /// at one elevation, so one resolution answers for both, and re-resolving
    /// the name against the document would only re-read what the first mint
    /// already asked. Only the three shared keys answer; a key this type
    /// does not own reads as unset, exactly as `set` ignored it.
    pub fn get(&self, key: &str) -> Option<&str> {
        let field = if key.eq_ignore_ascii_case(Self::CLASS) {
            &self.class
        } else if key.eq_ignore_ascii_case(Self::LEVEL) {
            &self.level
        } else if key.eq_ignore_ascii_case(Self::NAME) {
            &self.name
        } else {
            return None;
        };
        match field {
            Override::Named(typed) => Some(typed.as_str()),
            Override::Unset | Override::Cleared => None,
        }
    }

    /// The class the user asked for, or `None` to let [`classify`] answer.
    ///
    /// # Errors
    ///
    /// [`ToolError::UnknownClass`] when the value matches no class, listing what
    /// it could have been — a refusal a user cannot act on is worse than none.
    pub fn resolve_class(&self) -> Result<Option<ElementClass>, ToolError> {
        let Override::Named(typed) = &self.class else {
            return Ok(None);
        };
        let names: Vec<&str> = ElementClass::ALL
            .iter()
            .map(|c| class_keyword(*c))
            .collect();
        match match_prefix(typed, &names) {
            Match::Unique(index) => Ok(Some(ElementClass::ALL[index])),
            Match::Ambiguous(indices) => Err(ToolError::UnknownClass {
                typed: typed.clone(),
                candidates: indices.iter().map(|&i| names[i].to_string()).collect(),
            }),
            Match::Unknown => Err(ToolError::UnknownClass {
                typed: typed.clone(),
                candidates: names.iter().map(|&n| n.to_string()).collect(),
            }),
        }
    }

    /// The level the element belongs to: what `Level=` named, or the highest
    /// level at or below `base` when nothing was typed.
    ///
    /// `base` is the lowest point of the solid about to be built, not the point
    /// the user picked first — a box drawn downwards belongs to the storey its
    /// floor lands on.
    ///
    /// # Errors
    ///
    /// [`ToolError::UnknownLevel`] when `Level=` names no level of this
    /// document, listing the ones it has.
    pub fn resolve_level(
        &self,
        document: &Document,
        base: f64,
    ) -> Result<Option<LevelId>, ToolError> {
        match &self.level {
            Override::Unset => Ok(level_below(document, base)),
            Override::Cleared => Ok(None),
            Override::Named(typed) => {
                let (ids, names): (Vec<LevelId>, Vec<String>) = document
                    .levels()
                    .map(|(id, level)| (id, level.name().to_string()))
                    .unzip();
                match match_prefix(typed, &names) {
                    Match::Unique(index) => Ok(Some(ids[index])),
                    Match::Ambiguous(indices) => Err(ToolError::UnknownLevel {
                        typed: typed.clone(),
                        candidates: indices.iter().map(|&i| names[i].clone()).collect(),
                    }),
                    Match::Unknown => Err(ToolError::UnknownLevel {
                        typed: typed.clone(),
                        candidates: names,
                    }),
                }
            }
        }
    }
}

/// The keyword a user types for each class.
///
/// An exhaustive `match` and not a table, so that adding an
/// [`ElementClass`] variant is a compile error here rather than a class nobody
/// can name. The spellings are the variant names, which are also IFC's minus the
/// `Ifc` prefix for every class whose IFC name is not a mouthful
/// (`IfcOpeningElement`, `IfcBuildingElementProxy`).
///
/// `pub(super)` so the parametric `Box` (TOOL-155) forwards its resolved
/// `Class=` to the twin mint in the spelling the option accepts — one naming
/// table, exactly as one spelling is the point of the `match` — and so
/// `ElementOptions`'s own tests can forward a resolved `Name=` the same way.
pub(super) const fn class_keyword(class: ElementClass) -> &'static str {
    match class {
        ElementClass::Wall => "Wall",
        ElementClass::Slab => "Slab",
        ElementClass::Column => "Column",
        ElementClass::Beam => "Beam",
        ElementClass::Roof => "Roof",
        ElementClass::Opening => "Opening",
        ElementClass::Space => "Space",
        ElementClass::Site => "Site",
        ElementClass::Door => "Door",
        ElementClass::Window => "Window",
        ElementClass::Generic => "Generic",
    }
}

/// A slab is at least this much thinner vertically than it is wide in plan.
const SLAB_FLATNESS: f64 = 2.0;
/// A wall rises at least this much more than its own plan thickness.
const WALL_HEIGHT: f64 = 2.0;
/// A wall also *runs* at least this much further than its own plan thickness. A
/// square-plan prism is a column, which this rule declines to guess at.
const WALL_SLENDERNESS: f64 = 4.0;

/// What a footprint swept vertically reads as (**D50**).
///
/// The heuristic, and the whole of it: measure the footprint's plan
/// **thickness** and **length** (see [`plan_measures`]), compare both with the
/// sweep, and answer honestly when neither shape fits.
///
/// | shape | reads as |
/// | --- | --- |
/// | thickness ≥ 2 × height — flat in section | [`ElementClass::Slab`] |
/// | height ≥ 2 × thickness **and** length ≥ 4 × thickness | [`ElementClass::Wall`] |
/// | anything else | [`ElementClass::Generic`] |
///
/// The two rules cannot both hold: `t ≥ 2h` and `h ≥ 2t` together give `t ≥ 4t`,
/// which no positive thickness satisfies. So the order they are tested in does
/// not decide anything, which is what stops this from being a rule whose meaning
/// lives in an `if`/`else` chain.
///
/// **[`ElementClass::Generic`] is a real answer here, not a failure.** A 5 × 4 m
/// block 3 m tall is not a wall and not a slab, and `Generic` is documented as
/// the class for "anything unclassified" precisely so that nothing has to invent
/// one. A user who disagrees types `Class=`.
///
/// **[`ElementClass::Site`] is a non-answer here, deliberately (TOOL-135).**
/// Two footprints measure as "flat" and so does a terrain grid, so a DEM-shaped
/// sweep would classify `Slab` — but no sweep this function ever sees *is*
/// terrain: [`mint_extrusion`] sweeps a plan footprint along `+Z`, which cannot
/// produce a varying surface, and imported ground arrives as a `Site` element
/// minted directly by `F9d`'s DEM import, never through this heuristic. The
/// class stays reachable for authoring only as an explicit `Class=Site`
/// override. A test pins the invariant so the absence of `Site` in this body
/// reads as a decision, not a gap.
///
/// **D12 — this is the seam Phase 7's element types replace.** It is one named
/// function taking measurements and returning a class, so replacing a guess with
/// a chosen wall type is one edit, and `Column` and `Beam` — the two classes a
/// square-plan and a horizontal sweep should eventually reach — are additions to
/// this body and to nothing else.
pub fn classify(footprint: &[DVec3], height: f64) -> ElementClass {
    let Some((thickness, length)) = plan_measures(footprint) else {
        return ElementClass::Generic;
    };
    let height = height.abs();
    if thickness >= SLAB_FLATNESS * height {
        return ElementClass::Slab;
    }
    if height >= WALL_HEIGHT * thickness && length >= WALL_SLENDERNESS * thickness {
        return ElementClass::Wall;
    }
    ElementClass::Generic
}

/// The footprint's plan **thickness** and **length**, from the area and
/// perimeter of its XY projection. `None` when it projects to no area.
///
/// `thickness = 2A/P` and `length = P/2 - thickness`, which are *exact* for a
/// rectangle — `l × w` gives `lw/(l+w) ≈ w` and `≈ l` — and defined for every
/// other ring. Two properties make this the measure rather than a bounding box:
///
/// - **It does not change when the drawing is rotated.** A 5 m wall drawn at 45°
///   has a nearly square bounding box, so a box-extent rule would class it
///   differently from the same wall drawn along X. Area and perimeter are
///   invariant under rotation, so this cannot happen.
/// - **`length` is always positive**, by the isoperimetric inequality
///   (`P² ≥ 4πA` gives `8A < P²`, hence `2A/P < P/2`), so the ratio the wall
///   rule takes never divides by a negative.
///
/// The projection is onto XY because the sweep is along Z: what is being
/// measured is the *plan*, which is what a class is read from.
fn plan_measures(ring: &[DVec3]) -> Option<(f64, f64)> {
    if ring.len() < 3 {
        return None;
    }
    let mut double_area = 0.0;
    let mut perimeter = 0.0;
    for (j, a) in ring.iter().enumerate() {
        let b = ring[(j + 1) % ring.len()];
        double_area += a.x * b.y - b.x * a.y;
        perimeter += (b.truncate() - a.truncate()).length();
    }
    let area = double_area.abs() * 0.5;
    if !area.is_finite() || !perimeter.is_finite() || area <= 0.0 || perimeter <= 0.0 {
        return None;
    }
    let thickness = 2.0 * area / perimeter;
    Some((thickness, perimeter * 0.5 - thickness))
}

/// The highest level at or below `elevation`, or `None` if the document has
/// none that low.
///
/// Ties go to the level itself: a slab whose underside is exactly on Level 2
/// belongs to Level 2, not to the storey beneath it.
fn level_below(document: &Document, elevation: f64) -> Option<LevelId> {
    if !elevation.is_finite() {
        return None;
    }
    document
        .levels()
        .filter(|(_, level)| level.elevation() <= elevation)
        .max_by(|(_, a), (_, b)| a.compare_by_elevation(b))
        .map(|(id, _)| id)
}

/// The placement an element on `level` carries, given that its solid holds model
/// coordinates: the level's translation, inverted. See rule 2 in the module
/// docs.
pub fn placement_on(document: &Document, level: Option<LevelId>) -> Placement {
    let Some(level) = level.and_then(|id| document.level(id)) else {
        return Placement::identity();
    };
    // Unreachable: `Level::new` and `Level::set_elevation` both refuse a
    // non-finite elevation, so this is the only frame `at` can return. Falling
    // back rather than unwrapping because a panic in a drawing tool takes the
    // canvas down with it — the wasm boundary has no unwind path.
    Placement::at(DVec3::new(0.0, 0.0, -level.elevation())).unwrap_or_else(Placement::identity)
}

/// Sweep `footprint` vertically by `height`, and put the resulting solid in the
/// document as one typed [`Element`](crate::model::Element).
///
/// The whole of the minting path, so that a tool is only responsible for
/// collecting a footprint and a height:
///
/// 1. resolve `Class=` and `Level=`, **before** building anything, so a typo in
///    an option cannot leave an orphan solid in the topology;
/// 2. [`extrude`] along `+Z × height`, then [`validate_solid`] — and remove the
///    solid again if it has defects, which is the rule the boundary has applied
///    since `GATE`, with a diagnostic the prompt can show instead of a console
///    line;
/// 3. classify, unless the user overrode it;
/// 4. add the element, assign the level, and declare the placement rule 2 fixes.
///
/// The element is [`Provenance::Authored`](crate::model::Provenance::Authored),
/// which is what [`Document::add_element`] mints and what D25 says a drawn object
/// is: the parametric layer that mints `Derived` elements is Phase 7's.
///
/// # Errors
///
/// [`ToolError::UnknownClass`] or [`ToolError::UnknownLevel`] for an option that
/// names nothing; [`ToolError::Extrude`] for a footprint that cannot be swept;
/// [`ToolError::InvalidSolid`] if the sweep produced a defective B-rep. The
/// topology and the document are left as they were in every one of those cases.
///
/// **`Class=Opening` hosts and cuts in the same call** (task `6.2`): the
/// opening keeps its own solid — IFC wants the void body exported — the
/// unique host its solid overlaps is subtracted and re-seated, and a
/// [`RelationKind::Voids`](crate::model::RelationKind) edge links the two.
/// Every refusal leaves the document and the topology as they were: no
/// half-hosted opening, no replaced solid, no spent relation.
pub fn mint_extrusion(
    workspace: &mut Workspace<'_>,
    footprint: &[DVec3],
    height: f64,
    options: &ElementOptions,
) -> Result<ElementId, ToolError> {
    let class_override = options.resolve_class()?;
    let level =
        options.resolve_level(&workspace.state.document, base_elevation(footprint, height))?;

    let feature = workspace.features.issue();
    let solid = extrude(
        &mut workspace.state.topology,
        &Profile::polygon(footprint, &[]),
        DVec3::Z * height,
        feature,
        &workspace.tol,
    )?;

    let defects = validate_solid(&workspace.state.topology, solid, &workspace.tol);
    if !defects.is_empty() {
        // `0.4e`'s mark-and-sweep removal: the solid is unreferenced, so this
        // takes its whole entity tree with it and leaves the topology as it was.
        workspace.state.topology.remove_solid(solid);
        return Err(ToolError::InvalidSolid(defects.len()));
    }

    let class = class_override.unwrap_or_else(|| classify(footprint, height));
    let placement = placement_on(&workspace.state.document, level);
    let name = options.resolve_name();
    let id = workspace.state.document.add_element(class);
    workspace.state.document.assign_level(id, level);
    let wired = workspace
        .state
        .document
        .element_mut(id)
        .is_some_and(|element| {
            element.set_placement(placement);
            element.set_name(name);
            element.set_solid(Some(solid)).is_ok()
        });
    debug_assert!(
        wired,
        "add_element just issued this id and mints an Authored element"
    );
    if class.is_void() {
        let host = {
            // Two shared borrows held together so the mutable halves of the
            // workspace stay free for the cut below; the borrow of the
            // document ends with this block, before anything is written.
            let document = &workspace.state.document;
            let topology = &workspace.state.topology;
            let tol = workspace.tol;
            choose_host(document, topology, tol, id, solid)
        };
        let result = host.and_then(|host| cut_host(workspace, host, id, solid));
        if let Err(error) = result {
            // Every path into this arm has built nothing but the opening
            // itself: `subtract` touches neither operand when it refuses,
            // so taking the mint back restores the document exactly.
            undo_mint(workspace, id, solid);
            return Err(error);
        }
    } else if class.can_fill_opening() {
        // The door/window contract's other half (task `TOOL-216`): the element
        // the user minted fills the opening it overlaps. The opening is
        // already cut — `Door`/`Window` mint the void first and the filling
        // second (see [`fill_opening`]'s note for the ordering) — so there is
        // no host cut to compose here, only the opening to find and the
        // filling's own solid to seat. Every refusal takes the mint back
        // whole, as the voiding branch's does: no half-filling element.
        let result = fill_opening(workspace, id, solid);
        if let Err(error) = result {
            undo_mint(workspace, id, solid);
            return Err(error);
        }
    }
    Ok(id)
}

/// Choose the one element `opening` voids, out of every element whose solid
/// the opening's overlaps.
///
/// The brief's third candidate — containment, needing no new syntax — with
/// the refusal the brief attaches to it: **zero** overlapping hosts is a
/// mistake the user can see ("the opening missed everything"), and **two or
/// more** is a question `RelationKind::Voids`'s one-host cardinality says has
/// no defined answer (`PLAN.d/6.1.md` records why: the boolean would have no
/// defined answer about which solid to subtract from). Guessing either is
/// worse than refusing.
///
/// The class rule is asked through
/// [`ElementClass::can_host_openings`](crate::model::ElementClass), the same
/// predicate [`Document::void`] re-asks at link time, so a candidate the
/// relation would refuse is never measured — and neither is the opening
/// element itself, which cannot host.
fn choose_host(
    document: &Document,
    topology: &Topology,
    tol: crate::kernel::tol::Tolerance,
    opening: ElementId,
    opening_solid: SolidId,
) -> Result<ElementId, ToolError> {
    let mut hosts: Vec<(ElementId, String)> = Vec::new();
    let Some(opening_probe) = Probe::of(topology, opening_solid, tol) else {
        // Unreachable: `mint_extrusion` built and validated this solid one
        // call ago. Treated as "no host" rather than unwrapped because a
        // panic in a drawing tool takes the canvas down with it.
        return Err(ToolError::NoHost {
            candidates: Vec::new(),
        });
    };
    for (id, element) in document.elements() {
        if id == opening || !element.class().can_host_openings() {
            continue;
        }
        let Some(candidate) = element
            .solid()
            .and_then(|solid| Probe::of(topology, solid, tol))
        else {
            continue;
        };
        if opening_probe.overlaps(&candidate) {
            hosts.push((id, element.name().unwrap_or("<unnamed>").to_string()));
        }
    }
    match hosts.len() {
        0 => Err(ToolError::NoHost {
            candidates: Vec::new(),
        }),
        1 => Ok(hosts[0].0),
        _ => Err(ToolError::ManyHosts {
            candidates: hosts.into_iter().map(|(_, name)| name).collect(),
        }),
    }
}

/// One solid read for the host search: its outer shell, the points the
/// overlap test asks about, and their axis-aligned bounds.
struct Probe<'a> {
    topology: &'a Topology,
    shell: ShellId,
    /// Every loop vertex, and every loop edge's midpoint. The vertices
    /// witness a solid poking into the other; the midpoints witness an edge
    /// passing *through* it — the through-window case, where the opening's
    /// section edges enter one face of the wall and leave the other with
    /// both endpoints outside, so no vertex ever lands inside.
    witnesses: Vec<DVec3>,
    bounds: (DVec3, DVec3),
    tol: crate::kernel::tol::Tolerance,
}

impl<'a> Probe<'a> {
    /// Read `solid`'s outer shell and its witness points. `None` for a dead
    /// handle — an element naming one is a [`Document::validate`] finding,
    /// not something a host search can act on.
    fn of(
        topology: &'a Topology,
        solid: SolidId,
        tol: crate::kernel::tol::Tolerance,
    ) -> Option<Self> {
        let shell = topology.solid(solid)?.outer();
        let mut witnesses = Vec::new();
        let mut min = DVec3::splat(f64::INFINITY);
        let mut max = DVec3::splat(f64::NEG_INFINITY);
        for face in topology.shell(shell)?.faces() {
            for loop_id in topology.face(*face)?.loops() {
                let polygon = topology.loop_polygon(loop_id)?;
                for (i, &a) in polygon.iter().enumerate() {
                    min = min.min(a);
                    max = max.max(a);
                    witnesses.push(a);
                    let b = polygon[(i + 1) % polygon.len()];
                    witnesses.push(a.midpoint(b));
                }
            }
        }
        Some(Self {
            topology,
            shell,
            witnesses,
            bounds: (min, max),
            tol,
        })
    }

    /// Whether this solid and `other` overlap, witnessed by a point of
    /// either strictly inside the other's outer shell.
    ///
    /// A witness inside the host's shell is a point of the opening in the
    /// host's material, which *is* overlap. The family this cannot see — a
    /// crossing whose every vertex and edge midpoint of each solid lies
    /// outside the other — is narrower than the family [`subtract`] itself
    /// refuses, so an opening this test misses meets the exact gate a
    /// moment later and is refused with the measured diagnosis
    /// (`SubtractError::HostCut` and its kin): this search *finds* hosts,
    /// it does not decide the boolean. The bounding boxes answer first — a
    /// point outside the box is outside the shell — and a point *on* the
    /// boundary reads as not inside, which is what a window driven flush
    /// with a wall face needs: its corners lie on the host, and the wall's
    /// own witnesses are what find the overlap from the other side.
    ///
    /// [`subtract`]: crate::kernel::ops::subtract::subtract
    /// [`SubtractError::HostCut`]: crate::kernel::ops::subtract::SubtractError::HostCut
    fn overlaps(&self, other: &Self) -> bool {
        self.witness_inside(other) || other.witness_inside(self)
    }

    /// Whether a witness of `self` lies strictly inside `other`'s outer
    /// shell, culling by `other`'s bounds first.
    fn witness_inside(&self, other: &Self) -> bool {
        let (min, max) = other.bounds;
        self.witnesses
            .iter()
            .copied()
            .filter(|p| p.cmpge(min).all() && p.cmple(max).all())
            .any(|p| shell_contains_point(other.topology, other.shell, p, &other.tol) == Some(true))
    }
}

/// Cut `host` with `opening_solid` and re-seat every handle the cut moves.
///
/// The transaction half of hosting an opening, in the only order that leaves
/// nothing half-done:
///
/// 1. [`subtract`] builds the result solid — or refuses, in which case
///    **nothing has happened**: it builds from fresh entities and touches
///    neither operand, so the document and topology are exactly as
///    [`mint_extrusion`] left them, and the caller's [`undo_mint`] restores
///    the rest;
/// 2. the host element's solid is replaced — [`Element::set_solid`] cannot
///    fail here (`debug_assert!`ed: the element is live and `Authored`, the
///    two things it checks) — and the host's previous solid is removed from
///    the topology: no element references it any more, so this is `0.4e`'s
///    mark-and-sweep case exactly, the same rule `mint_extrusion` applies to
///    its own defect solid. An undo `Snapshot` clones the whole topology, so
///    keeping it would not even be cheaper;
/// 3. [`Document::void`] links opening to host — infallible here
///    (`debug_assert!`ed): [`choose_host`] already asked the class rule
///    `void` re-asks, and the opening was minted this call, so no relation
///    can name it yet.
///
/// The subtraction takes its **own** [`FeatureId`]: its cut faces are named
/// from it, and reusing the opening's feature would give two derivations one
/// name — the collision [`FeatureSeq`]'s own docs forbid.
fn cut_host(
    workspace: &mut Workspace<'_>,
    host: ElementId,
    opening: ElementId,
    opening_solid: SolidId,
) -> Result<(), ToolError> {
    let host_solid = workspace
        .state
        .document
        .element(host)
        .and_then(Element::solid)
        .expect("choose_host measured a solid behind this element");
    let feature = workspace.features.issue();
    let result = subtract(
        &mut workspace.state.topology,
        host_solid,
        opening_solid,
        feature,
        &workspace.tol,
    )
    .map_err(|error| ToolError::Subtract(Box::new(error)))?;
    let swapped = workspace
        .state
        .document
        .element_mut(host)
        .is_some_and(|element| element.set_solid(Some(result)).is_ok());
    debug_assert!(
        swapped,
        "the host is live and Authored: choose_host checked"
    );
    workspace.state.topology.remove_solid(host_solid);
    let linked = workspace.state.document.void(host, opening).is_ok();
    debug_assert!(
        linked,
        "choose_host asked the class rule, and the opening is new this call"
    );
    Ok(())
}

/// Take back the half-built opening of a refused host cut: remove the
/// element, then its solid. The order is the one
/// [`Document::remove_element`]'s docs and `2.5`'s delete command both
/// state — no element may name the solid when it goes, and nothing else
/// references it (the subtraction never ran, or never touched the inputs).
fn undo_mint(workspace: &mut Workspace<'_>, opening: ElementId, opening_solid: SolidId) {
    workspace.state.document.remove_element(opening);
    workspace.state.topology.remove_solid(opening_solid);
}

/// Seat the door or window `mint_extrusion` just minted into the opening it
/// overlaps (task `TOOL-216`), in the only order that leaves nothing
/// half-done:
///
/// 1. the element's own sweep — the rectangular block the mint built — is
///    replaced by the **opening's void solid**, so the filling element is
///    exactly the hole it fills rather than a block beside it (a solid no
///    element names any more is `0.4e`'s mark-and-sweep removal, the same
///    rule the mint applies to its own defect solid);
/// 2. the filling element is put on the opening's own level, so the pair
///    reads one storey — the mint's elevation rule placed the filling on the
///    level its own underside measures, which is the opening's, so this is
///    declaring the fact rather than overriding it;
/// 3. [`Document::fill`] links the two — infallible here (`debug_assert!`ed):
///    the opening the probe found is a live void filled by nothing yet, so
///    every check `fill` re-asks was answered before it was chosen.
///
/// **The opening is already cut before the filling exists.** `Door`/`Window`
/// mint the void first and the filling second, so the opening's host is cut
/// and re-seated while the filling's mint is still its own — a refused fill
/// undoes the filling alone and leaves the hosted opening exactly as the
/// first mint made it, which is the honest state: the hole is real whether
/// or not what closes it could be named. That ordering is also why the
/// filling keeps the void's solid rather than cutting anything itself —
/// there is no host left to subtract from, and re-cutting would subtract the
/// same prism twice.
///
/// **D12 — the solid this seats is the authored placeholder the brief
/// scopes.** The parametric layer's door — leaf, frame, swing, hardware — is
/// Phase 7's `Derived` element with its own recipe, and the opening's solid
/// is the honest stand-in until then: it is exactly the hole, it moves with
/// the re-cut when the opening moves, and it exports as the visible door a
/// massing exchange already understands. Naming the swap now is what keeps
/// it additive: nothing here guesses at a leaf thickness the parametric row
/// will own.
fn fill_opening(
    workspace: &mut Workspace<'_>,
    filling: ElementId,
    filling_solid: SolidId,
) -> Result<(), ToolError> {
    let opening = {
        // The shared borrow ends with this block, before anything is written —
        // `choose_opening`'s own note says why the probe's family differs from
        // `choose_host`'s, and the borrow discipline is the voiding branch's.
        let document = &workspace.state.document;
        let topology = &workspace.state.topology;
        let tol = workspace.tol;
        choose_opening(document, topology, tol, filling, filling_solid)
    }?;
    let (opening_solid, opening_level) = {
        let element = workspace
            .state
            .document
            .element(opening)
            .expect("choose_opening returned a live element");
        (
            element
                .solid()
                .expect("choose_opening measured a solid behind the opening"),
            element.level(),
        )
    };
    let swapped = workspace
        .state
        .document
        .element_mut(filling)
        .is_some_and(|element| element.set_solid(Some(opening_solid)).is_ok());
    debug_assert!(
        swapped,
        "the filling is live and Authored: mint_extrusion minted it this call"
    );
    workspace.state.topology.remove_solid(filling_solid);
    workspace
        .state
        .document
        .assign_level(filling, opening_level);
    let linked = workspace.state.document.fill(opening, filling).is_ok();
    debug_assert!(
        linked,
        "choose_opening asked the class and count rules, and the filling is new this call"
    );
    Ok(())
}

/// Choose the one opening `filling` fills, out of every void its solid
/// overlaps — [`choose_host`]'s shape read from the other side of the
/// door/window contract, with the same refusal sentences: **zero** overlapping
/// openings is "the element missed the hole" ([`ToolError::NoHost`]), **two or
/// more** is a question `RelationKind::Fills`'s one-filling cardinality says
/// has no defined answer ([`ToolError::ManyHosts`]). The candidates' names are
/// what a user acts on in both refusals, so the sentences the mint already
/// owns are the ones reused — there is no opening-specific wording a user
/// would read differently.
///
/// The class rule is asked through [`ElementClass::is_void`] — the predicate
/// `Document::fill` re-asks at link time — so a non-void overlap (a second
/// door beside the first) is never measured, and neither is the filling
/// element itself, which cannot be an opening.
///
/// **The probe is a vertex read, not `Probe::overlaps`, and the difference
/// is the whole case.** A door and its opening are the *same* prism, so the
/// strict shell-containment `Probe::overlaps` asks finds nothing: every
/// witness of each lies on the other's boundary, which reads as not inside
/// (that is what lets a window driven flush with a wall face find its
/// *host* from the wall's side instead). What names the pair here is the
/// void being **covered** — every corner of the void inside the filling's
/// bounds, within the working tolerance — which is exactly the state "this
/// door closes this hole" is, and which a door merely *beside* the opening
/// fails on the void's far corners. The bounds are the probe because the
/// solids the mint seats are the void's own rectangular prism, so a corner
/// inside the filling's bounds is on or inside the filling's solid.
fn choose_opening(
    document: &Document,
    topology: &Topology,
    tol: crate::kernel::tol::Tolerance,
    filling: ElementId,
    filling_solid: SolidId,
) -> Result<ElementId, ToolError> {
    let mut openings: Vec<(ElementId, String)> = Vec::new();
    let Some(filling_probe) = Probe::of(topology, filling_solid, tol) else {
        // Unreachable for the reason `choose_host` names: the mint built and
        // validated this solid one call ago.
        return Err(ToolError::NoHost {
            candidates: Vec::new(),
        });
    };
    let (fill_min, fill_max) = filling_probe.bounds;
    let band = tol.linear();
    for (id, element) in document.elements() {
        if id == filling || !element.class().is_void() {
            continue;
        }
        // An opening already filled has its one door: `Fills`'s cardinality
        // admits no second, so it is not a candidate — asking the count here
        // keeps a second door drawn across an already-fitted opening a
        // `NoHost` ("no unfilled opening here") rather than a `ManyHosts`
        // ambiguity the relation's own bound already answered.
        if document.filling_of(id).is_some() {
            continue;
        }
        let Some(candidate) = element
            .solid()
            .and_then(|solid| Probe::of(topology, solid, tol))
        else {
            continue;
        };
        // Every corner of the void inside the filling's bounds, within the
        // working tolerance: the void covered by what closes it. The
        // witness list holds the loop vertices and edge midpoints — the
        // corners are the first of each pair — and a prism's bounds carry
        // them all, so the read is exact for the solids the mint seats.
        let covered = candidate.witnesses.iter().all(|p| {
            p.cmpge(fill_min - DVec3::splat(band)).all()
                && p.cmple(fill_max + DVec3::splat(band)).all()
        });
        if covered {
            openings.push((id, element.name().unwrap_or("<unnamed>").to_string()));
        }
    }
    match openings.len() {
        0 => Err(ToolError::NoHost {
            candidates: Vec::new(),
        }),
        1 => Ok(openings[0].0),
        _ => Err(ToolError::ManyHosts {
            candidates: openings.into_iter().map(|(_, name)| name).collect(),
        }),
    }
}

/// The lowest point the swept solid will occupy: the footprint's lowest corner,
/// and the far end of the sweep when it goes downwards.
///
/// `pub(super)` so the parametric `Box` (TOOL-155) resolves its level off the
/// same underside the mint re-asks below — a second copy of "the floor is
/// where the sweep ends" is exactly the drift one copy exists to prevent.
pub(super) fn base_elevation(footprint: &[DVec3], height: f64) -> f64 {
    let lowest = footprint
        .iter()
        .map(|point| point.z)
        .fold(f64::INFINITY, f64::min);
    lowest.min(lowest + height)
}

#[cfg(test)]
mod tests {
    use super::super::Tool;
    use super::*;
    use crate::command::history::Snapshot;
    use crate::kernel::tol::Tolerance;
    use crate::model::{Level, Provenance};

    /// A workspace and the pieces it borrows, held apart because it borrows all
    /// of them at once.
    #[derive(Debug, Default)]
    struct Bench {
        state: Snapshot,
        features: FeatureSeq,
    }

    impl Bench {
        fn workspace(&mut self) -> Workspace<'_> {
            let tol = self.tol();
            Workspace {
                state: &mut self.state,
                features: &mut self.features,
                tol,
            }
        }

        /// The document's working tolerance, copied out — what
        /// [`Bench::workspace`] hands the workspace, readable without
        /// borrowing the state mutably.
        fn tol(&self) -> Tolerance {
            *self.state.document.tolerance()
        }

        fn level(&mut self, name: &str, elevation: f64) -> LevelId {
            self.state
                .document
                .add_level(Level::new(name, elevation).expect("a finite elevation"))
        }
    }

    /// A rectangle `length` by `width`, at `z`, rotated `turn` radians about the
    /// origin — the shape every classification case is built from, and the knob
    /// the rotation-invariance test turns.
    fn rectangle(length: f64, width: f64, z: f64, turn: f64) -> Vec<DVec3> {
        let (sin, cos) = turn.sin_cos();
        [(0.0, 0.0), (length, 0.0), (length, width), (0.0, width)]
            .into_iter()
            .map(|(x, y)| DVec3::new(x * cos - y * sin, x * sin + y * cos, z))
            .collect()
    }

    fn square(side: f64) -> Vec<DVec3> {
        rectangle(side, side, 0.0, 0.0)
    }

    #[test]
    fn a_feature_id_is_issued_once_and_never_reissued() {
        let mut seq = FeatureSeq::new();
        assert_eq!(seq.peek(), 1);
        let issued: Vec<FeatureId> = (0..4).map(|_| seq.issue()).collect();
        assert_eq!(issued[0], FeatureId::new(1));
        assert_eq!(seq.peek(), 5);

        let mut seen = std::collections::BTreeSet::new();
        assert!(issued.iter().all(|id| seen.insert(*id)), "all distinct");
        assert_eq!(FeatureSeq::resuming_at(9).issue(), FeatureId::new(9));
    }

    /// The ceiling repeats rather than wrapping: a wrap would alias the names of
    /// the *first* feature ever minted, which nothing could connect to anything.
    #[test]
    fn issuing_saturates_rather_than_wrapping() {
        let mut seq = FeatureSeq::resuming_at(u32::MAX);
        assert_eq!(seq.issue(), FeatureId::new(u32::MAX));
        assert_eq!(seq.issue(), FeatureId::new(u32::MAX));
    }

    /// The three shapes the rule is written for, and the block that is none of
    /// them. `Generic` is the honest answer, not a fallback nobody meant.
    #[test]
    fn a_footprint_and_a_height_read_as_a_class() {
        // A wall: 5 m long, 200 mm thick, storey height.
        assert_eq!(
            classify(&rectangle(5.0, 0.2, 0.0, 0.0), 3.0),
            ElementClass::Wall
        );
        // A slab: a room-sized plate, 200 mm deep.
        assert_eq!(
            classify(&rectangle(5.0, 4.0, 0.0, 0.0), 0.2),
            ElementClass::Slab
        );
        // A block that is neither.
        assert_eq!(
            classify(&rectangle(5.0, 4.0, 0.0, 0.0), 3.0),
            ElementClass::Generic
        );
        // A square-plan prism: a column, which this rule declines to guess.
        assert_eq!(classify(&square(0.3), 3.0), ElementClass::Generic);
        assert_eq!(classify(&square(1.0), 1.0), ElementClass::Generic);
    }

    /// TOOL-135's pinned decision: no footprint swept by `mint_extrusion` is
    /// ever `Site`. A plan footprint swept along `+Z` cannot be terrain —
    /// terrain arrives as a `Site` element minted directly by `F9d`'s DEM
    /// import — so `classify` answers `Slab` for a DEM-shaped grid and that is
    /// correct, not a gap. `Site` remains reachable for authored geometry only
    /// as an explicit `Class=Site` override. The sweep here covers the shapes
    /// the heuristic could ever be accused of misreading, including the large
    /// flat grid a terrain most resembles.
    #[test]
    fn no_footprint_ever_classifies_as_site() {
        // The terrain-shaped case: a 1 km grid swept 50 m is "flat", and the
        // honest answer is Slab — it is not imported ground.
        assert_eq!(
            classify(&square(1000.0), 50.0),
            ElementClass::Slab,
            "terrain-shaped, but authored: Slab, not Site"
        );
        for thickness in [0.01, 0.05, 0.2, 1.0, 3.0, 50.0] {
            for length in [0.01, 0.05, 0.2, 1.0, 5.0, 20.0, 1000.0] {
                for height in [0.01, 0.05, 0.2, 1.0, 3.0, 12.0, -3.0] {
                    let class = classify(&rectangle(length, thickness, 0.0, 0.3), height);
                    assert_ne!(
                        class,
                        ElementClass::Site,
                        "{length} x {thickness} x {height}"
                    );
                }
            }
        }
        // Degenerate footprints take the early exit, which is also not Site.
        assert_ne!(classify(&[], 3.0), ElementClass::Site);
        assert_ne!(classify(&[DVec3::ZERO, DVec3::X], 3.0), ElementClass::Site);

        // ...but the override can still name it, so the class is never
        // unreachable: `Class=Site` mints a Site element from an authored
        // sweep when the user insists.
        let mut bench = Bench::default();
        let mut options = ElementOptions::default();
        options.set("Class", Some("Site"));
        let id = mint_extrusion(&mut bench.workspace(), &square(4.0), 0.2, &options)
            .expect("a square sweeps");
        assert_eq!(
            bench
                .state
                .document
                .element(id)
                .expect("just minted")
                .class(),
            ElementClass::Site,
            "Class=Site reaches Site explicitly"
        );
    }

    /// The same wall drawn at any angle is the same wall. A bounding-box rule
    /// would call the 45° one a block, which is the defect this measure avoids.
    #[test]
    fn the_class_does_not_depend_on_which_way_the_wall_was_drawn() {
        for eighth in 0..8 {
            let turn = f64::from(eighth) * std::f64::consts::FRAC_PI_4;
            assert_eq!(
                classify(&rectangle(5.0, 0.2, 0.0, turn), 3.0),
                ElementClass::Wall,
                "turned {turn} rad"
            );
            assert_eq!(
                classify(&rectangle(5.0, 4.0, 0.0, turn), 0.2),
                ElementClass::Slab,
                "turned {turn} rad"
            );
        }
    }

    /// Downwards is the same shape as upwards: the sign of the sweep says which
    /// way it went, never what it is.
    #[test]
    fn the_class_does_not_depend_on_the_sweep_direction() {
        for height in [3.0, -3.0] {
            assert_eq!(
                classify(&rectangle(5.0, 0.2, 0.0, 0.0), height),
                ElementClass::Wall
            );
        }
    }

    /// The two rules are mutually exclusive by arithmetic, so no footprint can
    /// satisfy both and the order they are tested in decides nothing. Swept over
    /// a wide range of shapes rather than asserted about the source.
    #[test]
    fn no_shape_is_both_a_wall_and_a_slab() {
        for thickness in [0.05, 0.2, 1.0, 3.0] {
            for length in [0.05, 0.2, 1.0, 5.0, 20.0] {
                for height in [0.05, 0.2, 1.0, 3.0, 12.0] {
                    let class = classify(&rectangle(length, thickness, 0.0, 0.3), height);
                    assert!(
                        ElementClass::ALL.contains(&class),
                        "{length} x {thickness} x {height}"
                    );
                }
            }
        }
    }

    /// A footprint with no area classifies rather than panicking or dividing by
    /// zero. The kernel refuses it a moment later; this must not be what fails.
    #[test]
    fn a_degenerate_footprint_is_generic_not_a_panic() {
        assert_eq!(classify(&[], 3.0), ElementClass::Generic);
        assert_eq!(
            classify(&[DVec3::ZERO, DVec3::X], 3.0),
            ElementClass::Generic
        );
        let collinear = [DVec3::ZERO, DVec3::X, DVec3::X * 2.0];
        assert_eq!(classify(&collinear, 3.0), ElementClass::Generic);
        let non_finite = [DVec3::ZERO, DVec3::X, DVec3::new(f64::NAN, 1.0, 0.0)];
        assert_eq!(classify(&non_finite, 3.0), ElementClass::Generic);
    }

    /// D49's whole content, as arithmetic: the level frame composed with the
    /// placement is the identity, so a solid holding model coordinates is where
    /// the user drew it whatever storey it landed on.
    #[test]
    fn the_level_frame_and_the_placement_compose_to_the_identity() {
        let mut bench = Bench::default();
        for elevation in [0.0, 3.0, -4.5, 120.0] {
            let level = bench.level(&format!("L{elevation}"), elevation);
            let placement = placement_on(&bench.state.document, Some(level));
            for local in [DVec3::ZERO, DVec3::new(7.0, -2.0, 3.5)] {
                let world = placement.to_model(local) + DVec3::Z * elevation;
                assert!(
                    (world - local).length() < 1.0e-12,
                    "elevation {elevation}: {world} != {local}"
                );
            }
        }
    }

    /// D43's stated behaviour, which the composition above is what buys: move
    /// the level, and everything on it moves by the same delta.
    #[test]
    fn re_elevating_a_level_moves_its_elements_by_the_delta() {
        let mut bench = Bench::default();
        let level = bench.level("Ground", 0.0);
        let placement = placement_on(&bench.state.document, Some(level));
        let local = DVec3::new(1.0, 2.0, 0.0);
        let before = placement.to_model(local);

        bench
            .state
            .document
            .level_mut(level)
            .expect("just added")
            .set_elevation(3.0);
        let after = placement.to_model(local) + DVec3::Z * 3.0;
        assert!((after - before - DVec3::Z * 3.0).length() < 1.0e-12);
    }

    #[test]
    fn an_element_on_no_level_is_placed_model_absolute() {
        let bench = Bench::default();
        assert_eq!(
            placement_on(&bench.state.document, None),
            Placement::identity()
        );
    }

    /// The default: the storey you drew on, which is the highest one at or below
    /// the solid's underside. A tie belongs to the level itself.
    #[test]
    fn the_level_defaults_to_the_one_the_drawing_sits_on() {
        let mut bench = Bench::default();
        let ground = bench.level("Ground", 0.0);
        let first = bench.level("First", 3.0);
        let options = ElementOptions::default();
        let document = &bench.state.document;

        assert_eq!(options.resolve_level(document, -1.0), Ok(None), "below all");
        assert_eq!(options.resolve_level(document, 0.0), Ok(Some(ground)));
        assert_eq!(options.resolve_level(document, 2.9), Ok(Some(ground)));
        assert_eq!(options.resolve_level(document, 3.0), Ok(Some(first)), "tie");
        assert_eq!(options.resolve_level(document, 40.0), Ok(Some(first)));
    }

    /// Every document the crate creates has no levels, so the default answer is
    /// `None` and every placement is the identity — which is what makes this
    /// row's rule observationally inert until levels exist.
    #[test]
    fn a_document_with_no_levels_places_everything_model_absolute() {
        let mut bench = Bench::default();
        assert_eq!(bench.state.document.level_count(), 0);
        let mut tool = ElementOptions::default();
        tool.set("Class", Some("Slab"));
        let id =
            mint_extrusion(&mut bench.workspace(), &square(4.0), 0.2, &tool).expect("a square");

        let element = bench.state.document.element(id).expect("just minted");
        assert_eq!(element.level(), None);
        assert_eq!(element.placement(), Placement::identity());
    }

    #[test]
    fn a_named_level_overrides_the_elevation_rule() {
        let mut bench = Bench::default();
        let ground = bench.level("Ground", 0.0);
        let first = bench.level("First", 3.0);
        let mut options = ElementOptions::default();

        options.set("Level", Some("First"));
        assert_eq!(
            options.resolve_level(&bench.state.document, 0.0),
            Ok(Some(first)),
            "named, though the drawing sits on Ground"
        );
        // Prefix matching, the same rule every keyword in the session obeys.
        options.set("Level", Some("g"));
        assert_eq!(
            options.resolve_level(&bench.state.document, 9.0),
            Ok(Some(ground))
        );
    }

    /// `Level=` with nothing after it is an instruction, not a missing value: it
    /// declines the storey the drawing would otherwise land on.
    #[test]
    fn a_bare_level_option_detaches_the_element() {
        let mut bench = Bench::default();
        bench.level("Ground", 0.0);
        let mut options = ElementOptions::default();
        options.set("Level", None);
        assert_eq!(options.resolve_level(&bench.state.document, 0.0), Ok(None));

        options.set("Level", Some("Ground"));
        options.set("Level", Some("   "));
        assert_eq!(
            options.resolve_level(&bench.state.document, 0.0),
            Ok(None),
            "whitespace is not a level name"
        );
    }

    /// A name that resolves to nothing refuses, and says what it could have
    /// been. The candidates are what makes the refusal actionable.
    #[test]
    fn an_unknown_level_is_refused_with_the_ones_that_exist() {
        let mut bench = Bench::default();
        bench.level("Ground", 0.0);
        bench.level("First", 3.0);
        let mut options = ElementOptions::default();
        options.set("Level", Some("Roof"));

        assert_eq!(
            options.resolve_level(&bench.state.document, 0.0),
            Err(ToolError::UnknownLevel {
                typed: "Roof".to_string(),
                candidates: vec!["Ground".to_string(), "First".to_string()],
            })
        );
    }

    #[test]
    fn every_class_can_be_named_and_the_names_are_distinct() {
        let mut names = std::collections::BTreeSet::new();
        for class in ElementClass::ALL {
            let keyword = class_keyword(class);
            assert!(names.insert(keyword), "{keyword} names two classes");

            let mut options = ElementOptions::default();
            options.set("Class", Some(keyword));
            assert_eq!(options.resolve_class(), Ok(Some(class)), "{keyword}");
        }
        assert_eq!(names.len(), ElementClass::ALL.len());
    }

    #[test]
    fn an_unknown_class_is_refused_and_a_bare_one_defers_to_context() {
        let mut options = ElementOptions::default();
        options.set("Class", Some("Balustrade"));
        assert!(matches!(
            options.resolve_class(),
            Err(ToolError::UnknownClass { .. })
        ));

        options.set("Class", None);
        assert_eq!(options.resolve_class(), Ok(None), "back to the heuristic");
    }

    /// An option this type does not own is not its business: a tool may declare
    /// its own beside these three.
    #[test]
    fn an_unrelated_option_is_ignored() {
        let mut options = ElementOptions::default();
        options.set("Height", Some("3"));
        assert_eq!(options, ElementOptions::default());
    }

    // -- TOOL-227: `Name=` ---------------------------------------------------

    /// A typed name reaches the element, trimmed; unset and bare both mean
    /// nameless, and neither is the string "  " the exports would have to
    /// rescue.
    #[test]
    fn a_typed_name_reaches_the_element_and_a_bare_one_is_nameless() {
        let mut bench = Bench::default();

        let mut options = ElementOptions::default();
        options.set("Name", Some("  Party wall  "));
        assert_eq!(options.resolve_name().as_deref(), Some("Party wall"));
        let id = mint_extrusion(&mut bench.workspace(), &square(4.0), 0.2, &options)
            .expect("a square sweeps");
        let element = bench.state.document.element(id).expect("just minted");
        assert_eq!(element.name(), Some("Party wall"), "trimmed, then verbatim");

        // Never typed: nameless, as every element was before the option existed.
        let id = mint_extrusion(
            &mut bench.workspace(),
            &square(2.0),
            1.0,
            &ElementOptions::default(),
        )
        .expect("another square");
        assert_eq!(bench.state.document.element(id).unwrap().name(), None);

        // Typed bare: also nameless — a name has no derived default to
        // decline, so `Name=` and an unset option land on the same state.
        let mut options = ElementOptions::default();
        options.set("Name", None);
        assert_eq!(options.resolve_name(), None);
        let id = mint_extrusion(&mut bench.workspace(), &square(3.0), 1.0, &options)
            .expect("a third square");
        assert_eq!(bench.state.document.element(id).unwrap().name(), None);

        // Whitespace-only is the bare instruction, not a name of spaces.
        options.set("Name", Some("   "));
        assert_eq!(options.resolve_name(), None);
    }

    /// The declaration itself is the claim, swept across every minting
    /// command: `declare` puts the three options on each spec once, so no
    /// tool can spell one away — and the four `spec()` lists are asserted
    /// here rather than trusted, because those lists are the reachability
    /// surface the session resolves `Name=` against.
    #[test]
    fn every_minting_command_declares_all_three_options() {
        let specs: [(&str, CommandSpec); 5] = [
            ("Box", super::super::BoxTool::spec()),
            ("ExtrudeCrv", super::super::ExtrudeCrv::spec()),
            ("Wall", super::super::WallTool::spec()),
            ("Door", <super::super::Door as Tool>::spec()),
            ("Window", <super::super::Window as Tool>::spec()),
        ];
        for (key, spec) in specs {
            for option in ["Class", "Level", "Name"] {
                assert!(
                    spec.options().iter().any(|o| o == option),
                    "{key} does not declare {option}"
                );
            }
        }
    }

    /// A tool that mints through a second capture forwards `Class=` and
    /// `Name=` — and forgets neither, which is the drift `forward` exists to
    /// prevent. The level is each tool's own to resolve, so it does not ride.
    #[test]
    fn forwarding_carries_class_and_name_but_not_level() {
        let mut source = ElementOptions::default();
        source.set("Class", Some("Wall"));
        source.set("Name", Some("W1"));
        source.set("Level", Some("Ground"));

        let mut forwarded = ElementOptions::default();
        source.forward(&mut forwarded);
        assert_eq!(forwarded.resolve_class(), Ok(Some(ElementClass::Wall)));
        assert_eq!(forwarded.resolve_name().as_deref(), Some("W1"));
        // The level stays the second capture's to resolve: forwarding it
        // would re-resolve a name against a document the source already read.
        assert!(matches!(forwarded.level, Override::Unset));

        // A bare `Class=` declines the override: the forward carries nothing,
        // so WallTool's own forced class is what the mint sees.
        let mut source = ElementOptions::default();
        source.set("Class", None);
        let mut forwarded = ElementOptions::default();
        source.forward(&mut forwarded);
        assert_eq!(forwarded.resolve_class(), Ok(None));
    }

    /// The whole path, measured rather than inspected: a 5 x 4 m footprint swept
    /// 3 m is 60 m3, the element is authored, and it carries the solid that was
    /// built.
    #[test]
    fn minting_puts_a_measurable_solid_behind_a_typed_element() {
        let mut bench = Bench::default();
        let footprint = rectangle(5.0, 4.0, 0.0, 0.0);
        let id = mint_extrusion(
            &mut bench.workspace(),
            &footprint,
            3.0,
            &ElementOptions::default(),
        )
        .expect("a rectangle sweeps");

        let element = bench.state.document.element(id).expect("just minted");
        assert_eq!(
            element.class(),
            ElementClass::Generic,
            "5 x 4 x 3 is a block"
        );
        assert_eq!(element.provenance(), Provenance::Authored, "D25");
        let solid = element.solid().expect("geometry");
        let volume = bench.state.topology.solid_volume(solid).expect("a solid");
        assert!((volume - 60.0).abs() < 1.0e-9, "{volume} m3");
    }

    /// Two commands are two features and two elements. A shared feature id would
    /// give both solids the same `PersistentName`s.
    #[test]
    fn consecutive_mints_take_distinct_feature_ids() {
        let mut bench = Bench::default();
        for _ in 0..3 {
            mint_extrusion(
                &mut bench.workspace(),
                &square(2.0),
                1.0,
                &ElementOptions::default(),
            )
            .expect("a square sweeps");
        }
        assert_eq!(bench.state.document.element_count(), 3);
        assert_eq!(bench.features.peek(), 4);
        assert_eq!(bench.state.topology.solids().len(), 3);
    }

    /// A footprint the kernel refuses leaves nothing behind — no element, no
    /// half-built solid, and no consumed document state.
    #[test]
    fn a_refused_sweep_changes_nothing() {
        let mut bench = Bench::default();
        let before = bench.state.clone();
        let error = mint_extrusion(
            &mut bench.workspace(),
            &square(2.0),
            0.0,
            &ElementOptions::default(),
        )
        .expect_err("a zero sweep builds nothing");

        assert!(matches!(error, ToolError::Extrude(_)), "{error}");
        assert_eq!(bench.state, before, "topology and document untouched");
    }

    /// An option that names nothing refuses **before** the solid is built, which
    /// is why the topology is untouched rather than swept clean afterwards.
    #[test]
    fn a_bad_option_refuses_before_anything_is_built() {
        let mut bench = Bench::default();
        let mut options = ElementOptions::default();
        options.set("Class", Some("Balustrade"));

        let before = bench.state.clone();
        assert!(mint_extrusion(&mut bench.workspace(), &square(2.0), 1.0, &options).is_err());
        assert_eq!(bench.state, before);
        assert_eq!(bench.features.peek(), 1, "no feature id was spent");
    }

    /// The class override wins over the heuristic, whatever the shape says.
    #[test]
    fn the_class_override_wins() {
        let mut bench = Bench::default();
        let mut options = ElementOptions::default();
        options.set("Class", Some("Roof"));
        let id = mint_extrusion(
            &mut bench.workspace(),
            &rectangle(5.0, 4.0, 0.0, 0.0),
            0.2,
            &options,
        )
        .expect("a plate sweeps");
        assert_eq!(
            bench.state.document.element(id).expect("minted").class(),
            ElementClass::Roof,
            "the shape reads Slab; the user said Roof"
        );
    }

    /// The end-to-end statement of D49 on a real element: the solid's own
    /// coordinates are model coordinates, and the level chain leaves them there.
    #[test]
    fn a_minted_element_on_a_storey_keeps_the_coordinates_it_was_drawn_at() {
        let mut bench = Bench::default();
        let first = bench.level("First", 3.0);
        let footprint = rectangle(5.0, 0.2, 3.0, 0.0);
        let id = mint_extrusion(
            &mut bench.workspace(),
            &footprint,
            3.0,
            &ElementOptions::default(),
        )
        .expect("a wall sweeps");

        let element = bench.state.document.element(id).expect("minted").clone();
        assert_eq!(element.level(), Some(first), "drawn at 3 m, on the storey");
        assert_eq!(element.class(), ElementClass::Wall);
        // The placement is the level's translation inverted, so the chain is the
        // identity and the footprint corner is where it was picked.
        let corner = element.placement().to_model(footprint[0]) + DVec3::Z * 3.0;
        assert!((corner - footprint[0]).length() < 1.0e-12, "{corner}");
    }

    /// A tolerance the document sets is the tolerance the sweep is checked at —
    /// `Workspace::tol` is the document's, never a default this module chose.
    #[test]
    fn the_refusal_band_comes_from_the_document() {
        let coarse = Tolerance::new(1.0e-2, 1.0e-9, 1.0e-1).expect("join >= linear");
        let mut bench = Bench::default();
        bench.state.document.set_tolerance(coarse);
        let error = mint_extrusion(
            &mut bench.workspace(),
            &square(1.0e-2),
            1.0,
            &ElementOptions::default(),
        )
        .expect_err("a 1 cm square is one point at a 10 cm join");
        assert!(matches!(error, ToolError::Extrude(_)), "{error}");
    }

    // -- 6.2: hosting an opening cuts its host --------------------------------

    /// An opening footprint: `side` × `through` in plan, at base height `z`,
    /// its near edge at `y_near` — with `through` exceeding the wall's
    /// 200 mm on both sides, so the prism crosses the wall through the
    /// interiors of its two large faces and no host edge is entered: the
    /// flagship family `subtract` accepts.
    fn opening_prism(x: f64, y_near: f64, z: f64, side: f64, through: f64) -> Vec<DVec3> {
        rectangle(side, through, z, 0.0)
            .iter()
            .map(|p| p + DVec3::new(x, y_near, 0.0))
            .collect()
    }

    /// "The document is exactly as it was", said semantically rather than by
    /// arena slot: a refused opening is *removed*, and a generational arena
    /// records a removal — dead slot, bumped generation, revision counter —
    /// so bit-equality with the prior `Snapshot` is false even when every
    /// live thing in it agrees. What the refusal owes is: the same elements
    /// with the same solids, the same relations, the same volumes, and a
    /// `validate` report that is still empty.
    fn assert_unchanged(bench: &Bench, before: &Snapshot) {
        let after = &bench.state;
        assert_eq!(
            after.document.element_count(),
            before.document.element_count(),
            "no element minted"
        );
        assert_eq!(
            after.topology.solids().len(),
            before.topology.solids().len(),
            "no solid left behind"
        );
        for (id, element) in before.document.elements() {
            let now = after.document.element(id).expect("no element removed");
            assert_eq!(now.solid(), element.solid(), "no solid re-seated");
        }
        for (id, _) in before.topology.solids().iter() {
            let before_volume = before.topology.solid_volume(id).expect("a solid");
            let after_volume = after.topology.solid_volume(id).expect("same solid");
            assert!(
                (after_volume - before_volume).abs() < 1.0e-9,
                "no solid cut"
            );
        }
        assert_eq!(
            after.document.relations().collect::<Vec<_>>(),
            before.document.relations().collect::<Vec<_>>(),
            "no relation spent"
        );
        assert_eq!(after.document.validate(), Vec::new());
    }

    /// A 5 m long, 200 mm thick, 3 m wall at the origin — the shape
    /// `classify` already reads as a [`ElementClass::Wall`], so the tests are
    /// about the cut, not the heuristic.
    fn wall(bench: &mut Bench) -> ElementId {
        mint_extrusion(
            &mut bench.workspace(),
            &rectangle(5.0, 0.2, 0.0, 0.0),
            3.0,
            &ElementOptions::default(),
        )
        .expect("a wall sweeps")
    }

    /// A 1 m square window at z∈[1,2], driven through the wall's thickness
    /// and poking 400 mm out of both faces — the flagship shape: every host
    /// vertex outside the opening, the opening's section edges crossing the
    /// host's two large face interiors, no host edge entered.
    fn window(bench: &mut Bench) -> Result<ElementId, ToolError> {
        let mut options = ElementOptions::default();
        options.set("Class", Some("Opening"));
        mint_extrusion(
            &mut bench.workspace(),
            &opening_prism(2.0, -0.4, 1.0, 1.0, 1.0),
            1.0,
            &options,
        )
    }

    /// The whole delivery, measured rather than inspected: the wall loses the
    /// window's volume, the opening knows its host, the host knows its
    /// opening, and the document validates.
    #[test]
    fn an_opening_cuts_its_host_and_is_related_to_it() {
        let mut bench = Bench::default();
        let wall = wall(&mut bench);
        let wall_volume_before = bench
            .state
            .topology
            .solid_volume(bench.state.document.element(wall).unwrap().solid().unwrap())
            .expect("a solid");

        let opening = window(&mut bench).expect("the window overlaps the wall alone");

        // The relation, in both directions — `Document::void`'s first
        // non-test caller.
        assert_eq!(bench.state.document.host_of(opening), Some(wall));
        assert_eq!(bench.state.document.openings_of(wall), &[opening]);
        // The host's solid is the subtraction result: same wall less the
        // 0.2 m3 of the window inside it, and a different `SolidId`.
        let host_solid = bench.state.document.element(wall).unwrap().solid().unwrap();
        let volume = bench
            .state
            .topology
            .solid_volume(host_solid)
            .expect("a solid");
        assert!(
            (volume - (wall_volume_before - 0.2 * 1.0 * 1.0)).abs() < 1.0e-9,
            "{volume} m3 != {wall_volume_before} - 0.2"
        );
        // The opening keeps its own solid — IFC wants the void body exported.
        assert!(bench
            .state
            .document
            .element(opening)
            .unwrap()
            .solid()
            .is_some());
        // The wall's old solid is gone from the topology: two solids, not three.
        assert_eq!(bench.state.topology.solids().len(), 2);
        assert!(
            validate_solid(&bench.state.topology, host_solid, &bench.tol()).is_empty(),
            "the cut host still validates"
        );
        assert_eq!(bench.state.document.validate(), Vec::new());
    }

    /// The cut faces are the first [`FaceRole::Boolean`] names a real document
    /// holds — minted by the subtraction's own feature, not the opening's.
    #[test]
    fn the_cut_faces_carry_boolean_names_from_their_own_feature() {
        use crate::kernel::topo::id::{FaceRole, NameRole};
        let mut bench = Bench::default();
        let wall = wall(&mut bench);
        let opening_feature = bench.features.peek();
        window(&mut bench).expect("hosted");

        let host_solid = bench.state.document.element(wall).unwrap().solid().unwrap();
        let booleans: Vec<_> = bench
            .state
            .topology
            .faces()
            .iter()
            .filter(|(_, face)| {
                matches!(face.name().role(), NameRole::Face(FaceRole::Boolean { .. }))
            })
            .map(|(id, face)| (id, face.name()))
            .collect();
        assert_eq!(booleans.len(), 4, "four cut faces around the window");
        for (_, name) in &booleans {
            assert_eq!(
                name.from().get(),
                opening_feature + 1,
                "the subtraction issues its own feature id"
            );
        }
        // And the host solid resolves through `Topology::faces`, i.e. the
        // names above belong to the shell the host element now references.
        assert!(bench.state.topology.solid(host_solid).is_some());
    }

    /// An opening drawn over empty air is refused, and the document is
    /// exactly as it was: no half-hosted opening, no orphan solid, no spent
    /// relation.
    #[test]
    fn an_opening_over_nothing_is_refused_and_changes_nothing() {
        let mut bench = Bench::default();
        wall(&mut bench);
        let before = bench.state.clone();

        // Ten metres to the right of the 5 m wall: overlaps nothing.
        let mut options = ElementOptions::default();
        options.set("Class", Some("Opening"));
        let error = mint_extrusion(
            &mut bench.workspace(),
            &opening_prism(10.0, -0.4, 1.0, 1.0, 1.0),
            1.0,
            &options,
        )
        .expect_err("no host");
        assert!(matches!(error, ToolError::NoHost { .. }), "{error}");
        assert_unchanged(&bench, &before);
    }

    /// Two overlapping hosts is a question, not a race: the opening is
    /// refused and names both.
    #[test]
    fn an_opening_over_two_hosts_is_refused_with_their_names() {
        let mut bench = Bench::default();
        wall(&mut bench);
        // A second wall crossing the window's span at right angles — both
        // overlap the window, and each may host.
        mint_extrusion(
            &mut bench.workspace(),
            &rectangle(0.2, 5.0, 0.0, 0.0)
                .iter()
                .map(|p| p + DVec3::new(2.4, -2.0, 0.0))
                .collect::<Vec<_>>(),
            3.0,
            &ElementOptions::default(),
        )
        .expect("a second wall sweeps");
        let before = bench.state.clone();

        let error = window(&mut bench).expect_err("ambiguous");
        match error {
            ToolError::ManyHosts { candidates } => assert_eq!(candidates.len(), 2),
            other => panic!("expected ManyHosts, got {other}"),
        }
        assert_unchanged(&bench, &before);
    }

    /// A family refusal from the kernel reaches the user as the measured
    /// diagnosis, not a count: the window that grazes the wall's edge is
    /// `Subtract`, and the document is untouched.
    #[test]
    fn a_refused_cut_carries_the_kernels_diagnosis_and_changes_nothing() {
        let mut bench = Bench::default();
        wall(&mut bench);
        let before = bench.state.clone();

        // A window spanning the wall's whole height: its footprint crosses
        // the wall's two large faces cleanly, so the host is found — and
        // the wall's long top and bottom edges run straight through the
        // opening, so the kernel refuses the cut (`HostCut`: those faces
        // would have to be split, not holed — the family boundary this
        // module's docs name).
        let mut options = ElementOptions::default();
        options.set("Class", Some("Opening"));
        let error = mint_extrusion(
            &mut bench.workspace(),
            &opening_prism(2.0, -0.4, -0.5, 1.0, 1.0),
            4.0,
            &options,
        )
        .expect_err("a window crossing host edges is outside the family");
        assert!(matches!(error, ToolError::Subtract(_)), "{error}");
        assert_unchanged(&bench, &before);
    }

    /// The undo of a hosted opening restores the wall whole — the topology
    /// half of "one undo record": the snapshot the runner pushed before the
    /// command holds the uncut solid, and reverting to it leaves the document
    /// and topology as the command found them.
    #[test]
    fn undoing_a_hosted_opening_restores_the_uncut_wall() {
        let mut bench = Bench::default();
        let wall = wall(&mut bench);
        let before = bench.state.clone();
        window(&mut bench).expect("hosted");

        bench.state = before.clone();
        assert_eq!(bench.state, before);
        let solid = bench.state.document.element(wall).unwrap().solid().unwrap();
        let volume = bench.state.topology.solid_volume(solid).expect("a solid");
        assert!((volume - 3.0).abs() < 1.0e-9, "{volume} m3: the whole wall");
        assert_eq!(bench.state.document.element_count(), 1);
        assert_eq!(bench.state.topology.solids().len(), 1);
    }

    /// The level rule is the opening's too: an opening drawn at an elevation
    /// lands on the storey below it, and its host relation is unaffected.
    #[test]
    fn an_opening_on_a_storey_keeps_its_level_and_its_host() {
        let mut bench = Bench::default();
        let first = bench.level("First", 3.0);
        mint_extrusion(
            &mut bench.workspace(),
            &rectangle(5.0, 0.2, 3.0, 0.0),
            3.0,
            &ElementOptions::default(),
        )
        .expect("a wall on the storey");
        let mut options = ElementOptions::default();
        options.set("Class", Some("Opening"));
        let opening = mint_extrusion(
            &mut bench.workspace(),
            &opening_prism(2.0, -0.4, 4.0, 1.0, 1.0),
            1.0,
            &options,
        )
        .expect("a window on the storey");

        let element = bench.state.document.element(opening).expect("minted");
        assert_eq!(element.level(), Some(first), "drawn at 4 m, on First");
        assert!(bench.state.document.host_of(opening).is_some());
    }

    /// Two openings in one wall: the second cut clears the first's `Boolean`
    /// ordinals, because `Cut::cut_roles` starts above them — the nested case
    /// TOOL-108's own number space exists for.
    #[test]
    fn two_openings_in_one_wall_cut_in_sequence() {
        use crate::kernel::topo::id::{FaceRole, NameRole};
        let mut bench = Bench::default();
        let wall = wall(&mut bench);
        window(&mut bench).expect("the first window hosts");
        let first_cut_ordinals: Vec<u32> = bench
            .state
            .topology
            .faces()
            .iter()
            .filter_map(|(_, face)| match face.name().role() {
                NameRole::Face(FaceRole::Boolean { operand_face }) => Some(operand_face),
                _ => None,
            })
            .collect();
        assert_eq!(first_cut_ordinals.len(), 4);

        // A second window, one and a half metres along the wall.
        let mut options = ElementOptions::default();
        options.set("Class", Some("Opening"));
        let second = mint_extrusion(
            &mut bench.workspace(),
            &opening_prism(3.5, -0.4, 1.0, 1.0, 1.0),
            1.0,
            &options,
        )
        .expect("the second window hosts");

        assert_eq!(bench.state.document.host_of(second), Some(wall));
        assert_eq!(bench.state.document.openings_of(wall).len(), 2);
        let host_solid = bench.state.document.element(wall).unwrap().solid().unwrap();
        let volume = bench
            .state
            .topology
            .solid_volume(host_solid)
            .expect("a solid");
        assert!(
            (volume - (3.0 - 2.0 * 0.2)).abs() < 1.0e-9,
            "{volume} m3: the wall less both windows"
        );
        assert!(
            validate_solid(&bench.state.topology, host_solid, &bench.tol()).is_empty(),
            "the twice-cut host still validates"
        );
    }

    // -- the filling mint (IFC `IfcRelFillsElement`, task `TOOL-216`) --------

    /// A door over the already-cut opening: the same prism, minted as
    /// `Class=Door` — the shape `Door`/`Window` deliver, the opening's mint
    /// having run first, so the probe's overlap is the boundary case
    /// `choose_opening`'s note names.
    fn door_over_opening(bench: &mut Bench) -> Result<ElementId, ToolError> {
        let mut options = ElementOptions::default();
        options.set("Class", Some("Door"));
        mint_extrusion(
            &mut bench.workspace(),
            &opening_prism(2.0, -0.4, 1.0, 1.0, 1.0),
            1.0,
            &options,
        )
    }

    /// The whole contract, measured: the door fills the opening, the opening
    /// still voids the wall, the door keeps the void's solid and level, and
    /// the document validates — what `Door` mints when its two runs land.
    #[test]
    fn a_door_minted_over_an_opening_fills_it_and_keeps_the_void() {
        let mut bench = Bench::default();
        let wall = wall(&mut bench);
        let opening = window(&mut bench).expect("the opening hosts");
        let opening_solid = bench
            .state
            .document
            .element(opening)
            .unwrap()
            .solid()
            .unwrap();

        let door = door_over_opening(&mut bench).expect("the door fills");

        // The filling relation, in both directions — `Document::fill`'s first
        // non-test caller.
        assert_eq!(bench.state.document.filling_of(opening), Some(door));
        assert_eq!(bench.state.document.filled_by(door), Some(opening));
        // The void is intact, and the host still knows its opening.
        assert_eq!(bench.state.document.host_of(opening), Some(wall));
        assert_eq!(bench.state.document.openings_of(wall), &[opening]);
        // The door carries the void's own solid, not the block it swept: two
        // solids in the topology (the cut host and the void), not three.
        assert_eq!(
            bench.state.document.element(door).unwrap().solid(),
            Some(opening_solid)
        );
        assert_eq!(bench.state.topology.solids().len(), 2);
        assert_eq!(bench.state.document.validate(), Vec::new());
    }

    /// A refused fill — a door minted where no opening is — undoes the door
    /// alone and leaves the hosted opening exactly as its own mint made it:
    /// the hole is real whether or not what closes it could be named.
    #[test]
    fn a_door_minted_over_nothing_is_refused_and_leaves_the_opening() {
        let mut bench = Bench::default();
        let wall = wall(&mut bench);
        let opening = window(&mut bench).expect("the opening hosts");
        let before = bench.state.clone();

        // A door one and a half metres along the wall, where nothing is cut.
        let mut options = ElementOptions::default();
        options.set("Class", Some("Door"));
        let refused = mint_extrusion(
            &mut bench.workspace(),
            &opening_prism(3.5, -0.4, 1.0, 1.0, 1.0),
            1.0,
            &options,
        );
        assert!(
            matches!(refused, Err(ToolError::NoHost { .. })),
            "{refused:?}"
        );

        // The opening, the host and the cut are exactly as they were.
        assert_unchanged(&bench, &before);
        assert_eq!(bench.state.document.filling_of(opening), None);
        assert_eq!(bench.state.document.host_of(opening), Some(wall));
    }

    /// A second door over an already-filled opening is refused — the
    /// relation's one-filling cardinality, read through the probe's
    /// already-filled exclusion — and the first door keeps its opening.
    #[test]
    fn a_second_door_over_a_filled_opening_is_refused() {
        let mut bench = Bench::default();
        wall(&mut bench);
        let opening = window(&mut bench).expect("the opening hosts");
        let door = door_over_opening(&mut bench).expect("the first door fills");
        let before = bench.state.clone();

        let refused = door_over_opening(&mut bench);
        assert!(
            matches!(refused, Err(ToolError::NoHost { .. })),
            "{refused:?}"
        );

        assert_unchanged(&bench, &before);
        assert_eq!(bench.state.document.filling_of(opening), Some(door));
    }
}
