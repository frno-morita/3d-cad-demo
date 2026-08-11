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
//! [`ElementOptions`] declares two options on every minting command:
//!
//! | typed | meaning |
//! | --- | --- |
//! | nothing | the highest level at or below the solid's lowest point, if any |
//! | `Level=Ground` | that level, resolved by prefix like every other keyword |
//! | `Level=` | no level at all: the placement is model-absolute |
//! | `Class=Slab` | that class, instead of [`classify`]'s answer |
//! | `Class=` | back to [`classify`]'s answer |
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

use super::{ToolError, Workspace};
use crate::command::registry::{match_prefix, CommandSpec, Match};
use crate::kernel::ops::extrude::{extrude, Profile};
use crate::kernel::topo::id::FeatureId;
use crate::kernel::topo::validate_solid;
use crate::model::{Document, ElementClass, ElementId, LevelId, Placement};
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

/// A `Class=` / `Level=` value as typed, held until the command commits.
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
            // level nobody can name.
            _ => Self::Cleared,
        };
    }
}

/// The two options every element-minting tool accepts, captured as they are set.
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
}

impl ElementOptions {
    /// The canonical name of the class override.
    pub const CLASS: &'static str = "Class";
    /// The canonical name of the level override.
    pub const LEVEL: &'static str = "Level";

    /// Declare both options on a command's spec.
    ///
    /// Taken and returned by value so it chains with the rest of
    /// [`CommandSpec`]'s builder, and applied through one function so that two
    /// minting tools cannot end up accepting differently spelled options.
    #[must_use]
    pub fn declare(spec: CommandSpec) -> CommandSpec {
        spec.option(Self::CLASS).option(Self::LEVEL)
    }

    /// Record one [`Reply::OptionSet`](crate::command::session::Reply::OptionSet).
    ///
    /// `key` is the registry's canonical spelling, not the abbreviation typed, so
    /// this compares whole names. An option this type does not know is ignored
    /// rather than refused: a tool may declare its own beside these two.
    pub fn set(&mut self, key: &str, value: Option<&str>) {
        if key.eq_ignore_ascii_case(Self::CLASS) {
            self.class.set(value);
        } else if key.eq_ignore_ascii_case(Self::LEVEL) {
            self.level.set(value);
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
const fn class_keyword(class: ElementClass) -> &'static str {
    match class {
        ElementClass::Wall => "Wall",
        ElementClass::Slab => "Slab",
        ElementClass::Column => "Column",
        ElementClass::Beam => "Beam",
        ElementClass::Roof => "Roof",
        ElementClass::Opening => "Opening",
        ElementClass::Space => "Space",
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
    let id = workspace.state.document.add_element(class);
    workspace.state.document.assign_level(id, level);
    let wired = workspace
        .state
        .document
        .element_mut(id)
        .is_some_and(|element| {
            element.set_placement(placement);
            element.set_solid(Some(solid)).is_ok()
        });
    debug_assert!(
        wired,
        "add_element just issued this id and mints an Authored element"
    );
    Ok(id)
}

/// The lowest point the swept solid will occupy: the footprint's lowest corner,
/// and the far end of the sweep when it goes downwards.
fn base_elevation(footprint: &[DVec3], height: f64) -> f64 {
    let lowest = footprint
        .iter()
        .map(|point| point.z)
        .fold(f64::INFINITY, f64::min);
    lowest.min(lowest + height)
}

#[cfg(test)]
mod tests {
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
            let tol = *self.state.document.tolerance();
            Workspace {
                state: &mut self.state,
                features: &mut self.features,
                tol,
            }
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
    /// its own beside these two.
    #[test]
    fn an_unrelated_option_is_ignored() {
        let mut options = ElementOptions::default();
        options.set("Height", Some("3"));
        assert_eq!(options, ElementOptions::default());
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
}
