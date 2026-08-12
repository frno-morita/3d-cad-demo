//! Regeneration: rebuilding a derived element's solid from its
//! [`Recipe`](super::Recipe).
//! Task `7.0`, the first slice of **Phase 7**.
//!
//! [`Provenance::Derived`](super::Provenance::Derived) has meant "this geometry
//! is regeneration's to replace" since `0.6b`, and until now nothing could
//! replace it: [`Element::set_solid`](super::Element::set_solid) refuses a
//! derived element by design, and the write path that *does* belong to
//! regeneration was reserved rather than built. This module is that path, and
//! the whole of it is one loop:
//!
//! ```text
//! recipe -> profile -> extrude -> validate -> swap under the same element
//! ```
//!
//! # What survives a rebuild, and why that is the point
//!
//! A rebuild replaces a *solid*. Everything that identifies the object outlives
//! it, at both levels the crate has:
//!
//! - **The element.** [`rebuild`] mutates the [`Element`] in place, so its
//!   [`ElementId`](super::ElementId) — its name, its level, its properties, its
//!   placement, its colour, every relation it takes part in — is untouched.
//!   Nothing is removed from an arena and nothing is re-added, which is what
//!   invariant 7 buys: identity is a handle, not a position.
//! - **Its geometry's names.** The replay reuses the recipe's
//!   [`FeatureId`](crate::kernel::topo::id::FeatureId), so every
//!   [`PersistentName`](crate::kernel::topo::id::PersistentName) in the rebuilt
//!   solid is the name the previous one carried. The arena handles all change —
//!   that is what a rebuild *is* — and a downstream reference re-resolves through
//!   [`NameIndex`](crate::kernel::topo::NameIndex) rather than through the stale
//!   [`FaceId`](crate::kernel::topo::FaceId) it was holding. Naming the result by
//!   its position in the output is the FreeCAD failure `0.3` exists to avoid, and
//!   this is the first code that depends on `0.3` having avoided it.
//!
//! # Nothing is destroyed until the replacement is proven
//!
//! [`rebuild`] extrudes, validates, and only then swaps and frees the solid that
//! was there. So a refused rebuild — a curve that has been deleted, a ring that
//! no longer closes, a sweep that has become degenerate — leaves the element with
//! the geometry it already had rather than with none. That is the same rule
//! [`extrude`] applies inside itself ("nothing is built until everything is
//! checked") applied one level up, and it matters more here: a user who edits a
//! parameter into an illegal value must get a refusal, not an object that
//! vanishes.
//!
//! Freeing the old solid is **not** hygiene, it is correctness. Two solids built
//! from one feature id carry byte-identical names, so leaving the previous one in
//! the topology would make every name ambiguous — `NameIndex::resolve` would
//! answer with whichever the walk reached first, and `NameIndex::collisions`
//! would report the whole solid. The overlap exists only between the `extrude`
//! and the `remove_solid` inside [`rebuild`], where no index is built.
//!
//! # The door in [`Document`], since `7.1`
//!
//! `7.0` shipped with none: [`Document::add_element`](super::Document::add_element)
//! minted an authored element and there was no other way in, so the entry points
//! here take the [`Element`] by reference and the caller owns where it lives.
//! Task `7.1` opened both halves —
//! [`Document::add_derived_element`](super::Document::add_derived_element) mints a
//! derived element carrying its [`Recipe`](super::Recipe) (born with no solid: a
//! recipe is not geometry until it is replayed), and
//! [`Document::regenerate_element`](super::Document::regenerate_element) replays
//! one by [`ElementId`](super::ElementId). The pipeline below is therefore
//! reachable from a document, and no longer only from this module's tests.
//!
//! That door is why [`profile_of`] and [`rebuild`] are split rather than one
//! function: an element living *inside* a document cannot be handed the document
//! and itself-mutably at once, so the document-level composition reads the profile,
//! drops that borrow, then takes the element mutably. [`regenerate`] is the same
//! two calls in the same order for the caller who holds the element *apart* from
//! the document — which after `7.1` is the narrower of the two paths, not the only
//! one.
//!
//! # What regeneration deliberately still does not do
//!
//! - **No dependency between features.** One recipe, one element, one solid.
//!   Feature B consuming feature A's face is where topological naming actually
//!   bleeds, and it wants `NameIndex::collisions` promoted to a gate first.
//! - **No walk of a whole document.** Every entry point — [`rebuild`] and
//!   [`regenerate`] here, [`Document::regenerate_element`] there — rebuilds one
//!   element, named by the caller. There is no "regenerate everything that
//!   depends on X", because that
//!   is the feature-to-feature graph the bullet above rules out, and a walk built
//!   before the graph exists would have to be replaced rather than extended.
//! - **No placement resolution.** The profile is resolved in **model
//!   coordinates**, exactly as [`mint_extrusion`](crate::command::tools::mint)
//!   builds an authored one, and [`Placement`](super::Placement) is neither read
//!   nor applied. Its documentation names regeneration as the consumer that will
//!   eventually apply it, and that is still true — but applying it *here alone*
//!   would put derived geometry in a different space from every authored solid in
//!   the same document, since nothing downstream (tessellation, picking, the
//!   render mirror, every exporter) resolves a solid through its frame yet.
//!   Moving all of them is one coherent change, and it belongs to the row that
//!   moves them rather than to regeneration.
//!
//! [`extrude`]: crate::kernel::ops::extrude::extrude
//! [`Document`]: super::Document

use std::fmt;

use crate::kernel::ops::extrude::{extrude, ExtrudeError, Profile};
use crate::kernel::tol::Tolerance;
use crate::kernel::topo::{validate_solid, SolidId, Topology};

use super::{Document, DrawnCurve, DrawnCurveId, Element, ProfileSource};

/// Why a regeneration could not happen.
///
/// The first three arms are about the *element*, the rest about the geometry, and
/// the split is worth keeping: the first three mean a caller asked the wrong
/// thing, the rest mean the recipe no longer describes a solid — which is a
/// sentence a user has to read after editing a parameter.
///
/// [`ExtrudeError`] is carried whole rather than flattened, on
/// [`ToolError`](crate::command::tools::ToolError)'s precedent: it measures the
/// gap, names the ring and names the edge, and re-deriving any of that here would
/// be a second opinion about the same profile.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RegenError {
    /// The element is [`Provenance::Authored`](super::Provenance::Authored): its
    /// geometry is the user's, and regeneration does not own it (**D25**). The way
    /// in is not to explode it — that is the exit — but to build a derived element
    /// with [`Element::derived_from`](super::Element::derived_from).
    NotDerived,
    /// The element is derived but carries no [`Recipe`](super::Recipe), so there
    /// is nothing to replay. A **version 1** file decodes to exactly this: it
    /// stores the provenance tag and no recipe. Refused by name rather than
    /// guessed at, because every guess would be a solid the document never held.
    NoRecipe,
    /// The recipe names a drawn curve the document no longer holds.
    MissingCurve(DrawnCurveId),
    /// The curve the recipe names is not closed, so it bounds no area to sweep.
    ///
    /// Distinct from [`RegenError::Extrude`]'s
    /// [`OpenRing`](ExtrudeError::OpenRing): that one is a ring whose *edges* do
    /// not meet, this one a curve the model itself calls open — a
    /// [`Polyline`](super::Polyline) with
    /// [`is_closed`](super::Polyline::is_closed) false. Tracing it as if the
    /// closing segment were there would sweep a solid the user never drew.
    OpenProfile(DrawnCurveId),
    /// The replay refused the profile.
    Extrude(ExtrudeError),
    /// The rebuilt solid is defective, so it was thrown away and the element kept
    /// the geometry it had. The count is
    /// [`validate_solid`](crate::kernel::topo::validate_solid)'s.
    Defective(usize),
}

impl fmt::Display for RegenError {
    /// The house style [`GeometryError`](super::GeometryError) and
    /// [`ExtrudeError`] share: lower case, no trailing stop, so a caller may
    /// embed it in a longer sentence of its own.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotDerived => f.write_str(
                "this element's geometry is the user's, so there is nothing to regenerate",
            ),
            Self::NoRecipe => {
                f.write_str("this element is derived but carries no recipe to rebuild it from")
            }
            Self::MissingCurve(_) => f.write_str("the curve this element was derived from is gone"),
            Self::OpenProfile(_) => {
                f.write_str("the curve this element was derived from is not closed")
            }
            Self::Extrude(error) => write!(f, "the profile cannot be swept: {error}"),
            Self::Defective(defects) => write!(
                f,
                "the rebuilt solid has {defects} defect(s), so the previous geometry was kept"
            ),
        }
    }
}

impl std::error::Error for RegenError {}

/// The profile a [`ProfileSource`] resolves to, in model coordinates.
///
/// Separate from [`rebuild`] because the two borrow differently and a caller with
/// the element *inside* the document cannot do both at once: this reads the
/// document, that writes the element. The composition is [`regenerate`], for the
/// caller holding the element apart from the document;
/// [`Document::regenerate_element`](super::Document::regenerate_element) runs
/// these two in this order for the same reason (`7.1`).
///
/// # Errors
///
/// [`RegenError::MissingCurve`] if the document does not hold the curve, and
/// [`RegenError::OpenProfile`] if it holds one that is not closed. Everything
/// else a profile must satisfy — that it is planar, that it does not cross
/// itself, that its corners are distinct — is [`extrude`]'s to check and is
/// deliberately not re-checked here (`0.2b`: a second copy of a geometric
/// predicate is a defect, not a safety net).
pub fn profile_of(document: &Document, source: ProfileSource) -> Result<Profile, RegenError> {
    let ProfileSource::Curve { outer } = source;
    let curve = document
        .curve(outer)
        .ok_or(RegenError::MissingCurve(outer))?;
    // An irrefutable destructure on purpose: the day `DrawnCurve` grows the arc
    // variant it reserves, this is a compile error rather than an arc silently
    // swept as the polygon through its corners.
    let DrawnCurve::Polyline(line) = curve;
    if !line.is_closed() {
        return Err(RegenError::OpenProfile(outer));
    }
    Ok(Profile::polygon(line.points(), &[]))
}

/// Replay `element`'s recipe over `profile` and swap the result in under the same
/// element.
///
/// The sweep vector and the [`FeatureId`](crate::kernel::topo::id::FeatureId)
/// come from the element's own [`Recipe`](super::Recipe); only the profile is
/// passed in, because resolving it needs the document (see [`profile_of`]).
/// [`regenerate`] is the composition that cannot pair the wrong two.
///
/// On success the element's [`solid`](super::Element::solid) is the new handle,
/// the previous solid has been removed from `topology`, and nothing else about
/// the element has moved. On failure both are exactly as they were.
///
/// # Errors
///
/// [`RegenError::NotDerived`] or [`RegenError::NoRecipe`] before anything is
/// built; [`RegenError::Extrude`] if the profile cannot be swept;
/// [`RegenError::Defective`] if the sweep produced a defective B-rep, which is
/// thrown away — `0.4e`'s `remove_solid` takes its whole entity tree — leaving
/// the element's existing geometry in place.
pub fn rebuild(
    element: &mut Element,
    profile: &Profile,
    topology: &mut Topology,
    tol: &Tolerance,
) -> Result<SolidId, RegenError> {
    if !element.provenance().is_derived() {
        return Err(RegenError::NotDerived);
    }
    // Read the two scalars out and drop the borrow: the swap below needs the
    // element mutably, and both are `Copy`.
    let (feature, sweep) = element
        .recipe()
        .map(|recipe| (recipe.feature(), recipe.sweep()))
        .ok_or(RegenError::NoRecipe)?;

    let solid = extrude(topology, profile, sweep, feature, tol).map_err(RegenError::Extrude)?;

    let defects = validate_solid(topology, solid, tol);
    if !defects.is_empty() {
        topology.remove_solid(solid);
        return Err(RegenError::Defective(defects.len()));
    }

    // The order is the invariant: the replacement is attached before the previous
    // solid is freed, so no window exists in which the element points at geometry
    // that is not there.
    let previous = element.solid();
    let attached = element.set_derived_solid(solid);
    debug_assert!(
        attached,
        "a recipe implies a derived element, and only a derived element got here"
    );
    if let Some(previous) = previous {
        topology.remove_solid(previous);
    }
    Ok(solid)
}

/// Regenerate `element` against the document its recipe refers to: resolve, then
/// rebuild.
///
/// The tolerance is the document's, which is where invariant 4's explicit
/// tolerance comes from at this level — a rebuild is measured the way the
/// document that owns the parameters is measured, not the way the caller happens
/// to feel.
///
/// # Errors
///
/// Every [`RegenError`] [`profile_of`] and [`rebuild`] produce, in that order:
/// the document is consulted before anything is built, so a recipe naming a
/// deleted curve costs no arena work at all.
pub fn regenerate(
    element: &mut Element,
    document: &Document,
    topology: &mut Topology,
) -> Result<SolidId, RegenError> {
    let source = element.recipe().map(super::Recipe::profile).ok_or(
        match element.provenance().is_derived() {
            true => RegenError::NoRecipe,
            false => RegenError::NotDerived,
        },
    )?;
    let profile = profile_of(document, source)?;
    rebuild(element, &profile, topology, document.tolerance())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::topo::id::{CapEnd, FaceRole, FeatureId, NameRole, PersistentName};
    use crate::kernel::topo::NameIndex;
    use crate::model::store::Arena;
    use crate::model::{ElementClass, ElementId, PropertySet, Provenance, Recipe};
    use glam::DVec3;

    /// A 4 m x 3 m rectangle at `z = 0`, in draw order.
    fn footprint() -> Vec<DVec3> {
        vec![
            DVec3::ZERO,
            DVec3::new(4.0, 0.0, 0.0),
            DVec3::new(4.0, 3.0, 0.0),
            DVec3::new(0.0, 3.0, 0.0),
        ]
    }

    const HEIGHT: f64 = 2.5;
    const FEATURE: FeatureId = FeatureId::new(7);

    /// A document holding that rectangle as one closed drawn curve, and the
    /// recipe that sweeps it 2.5 m upwards.
    fn bench() -> (Document, Recipe) {
        let mut document = Document::new();
        let curve = DrawnCurve::closed_polyline(footprint(), document.tolerance())
            .expect("a rectangle is a ring");
        let outer = document.add_curve(curve);
        let recipe = Recipe::extrusion(FEATURE, ProfileSource::Curve { outer }, DVec3::Z * HEIGHT);
        (document, recipe)
    }

    /// The volume the divergence theorem gives for that sweep: the same number
    /// the authored path produces for the same footprint.
    const VOLUME: f64 = 4.0 * 3.0 * HEIGHT;

    /// A rebuild produces the solid the parameters describe, and it is a *valid*
    /// solid — measured by the two invariants the kernel already owns: the
    /// divergence-theorem volume, and `validate_solid` finding nothing.
    #[test]
    fn a_rebuild_produces_the_solid_the_recipe_describes() {
        let (document, recipe) = bench();
        let mut topology = Topology::new();
        let mut wall = Element::derived_from(ElementClass::Wall, recipe);

        let solid = regenerate(&mut wall, &document, &mut topology).expect("a closed ring sweeps");

        assert_eq!(wall.solid(), Some(solid), "the element holds the rebuild");
        assert_eq!(
            wall.provenance(),
            Provenance::Derived,
            "regenerating must not take ownership of the geometry"
        );
        assert!(
            validate_solid(&topology, solid, document.tolerance()).is_empty(),
            "regeneration must not emit a defective solid"
        );
        let volume = topology.solid_volume(solid).expect("a live solid");
        assert!(
            (volume - VOLUME).abs() < 1e-9,
            "{volume} m^3, expected {VOLUME}"
        );
    }

    /// **Idempotence**: replaying the same recipe over the same document gives the
    /// same geometry, however many times it runs. The handles differ every time —
    /// that is what a rebuild is — and nothing else does.
    ///
    /// The leak check rides along, and it is not tidiness: the topology must hold
    /// exactly one solid after each rebuild, because a second solid from the same
    /// feature id would carry the same names as the first (see
    /// `names_are_unambiguous_after_a_rebuild`).
    #[test]
    fn rebuilding_is_idempotent_and_leaves_one_solid() {
        let (document, recipe) = bench();
        let mut topology = Topology::new();
        let mut wall = Element::derived_from(ElementClass::Slab, recipe);

        let mut seen = Vec::new();
        for round in 0..4 {
            let solid = regenerate(&mut wall, &document, &mut topology).expect("a closed ring");
            assert!(!seen.contains(&solid), "round {round} reused a handle");
            for &old in &seen {
                assert!(
                    topology.solid(old).is_none(),
                    "round {round} left an earlier solid behind"
                );
            }
            seen.push(solid);

            assert_eq!(wall.solid(), Some(solid));
            assert_eq!(topology.solids().len(), 1, "round {round} leaked a solid");
            let volume = topology.solid_volume(solid).expect("a live solid");
            assert!(
                (volume - VOLUME).abs() < 1e-9,
                "round {round}: {volume} m^3, expected {VOLUME}"
            );
            assert!(validate_solid(&topology, solid, document.tolerance()).is_empty());
        }
        assert_eq!(seen.len(), 4);
    }

    /// **The names survive and the handles do not** — the property `0.3` was built
    /// for, exercised here for the first time.
    ///
    /// A downstream reference (a selection, a constraint, a later feature) holds a
    /// [`PersistentName`], and after a rebuild it must resolve to the *same
    /// derivation* even though every arena slot has moved. The
    /// [`FaceId`](crate::kernel::topo::FaceId) it would have cached instead is
    /// dead, which is the assertion that makes this test worth having: it fails if
    /// regeneration ever mints a fresh feature id.
    #[test]
    fn a_rebuild_keeps_every_name_and_no_handle() {
        let (document, recipe) = bench();
        let mut topology = Topology::new();
        let mut wall = Element::derived_from(ElementClass::Wall, recipe);

        let names = [
            PersistentName::new(FEATURE, NameRole::Face(FaceRole::Cap(CapEnd::Start))),
            PersistentName::new(FEATURE, NameRole::Face(FaceRole::Cap(CapEnd::End))),
            PersistentName::new(FEATURE, NameRole::Face(FaceRole::Sweep { profile_edge: 0 })),
            PersistentName::new(FEATURE, NameRole::Face(FaceRole::Sweep { profile_edge: 3 })),
        ];

        regenerate(&mut wall, &document, &mut topology).expect("the first build");
        let before = NameIndex::build(&topology);
        let picked: Vec<_> = names
            .iter()
            .map(|&name| before.face(name).unwrap_or_else(|| panic!("{name:?}")))
            .collect();

        regenerate(&mut wall, &document, &mut topology).expect("the rebuild");
        let after = NameIndex::build(&topology);

        for (&name, &was) in names.iter().zip(&picked) {
            let now = after
                .face(name)
                .unwrap_or_else(|| panic!("{name:?} did not survive the rebuild"));
            assert_ne!(now, was, "a rebuild reissues handles: {name:?}");
            assert!(
                topology.face(was).is_none(),
                "the stale handle still resolves, so nothing was rebuilt"
            );
        }
        assert_eq!(
            before.len(),
            after.len(),
            "the rebuild named a different number of entities"
        );
    }

    /// One feature id, one live solid: `resolve` is only an answer when the name
    /// belongs to one entity, so a rebuild that left the previous solid in the
    /// topology would make every name ambiguous at once.
    #[test]
    fn names_are_unambiguous_after_a_rebuild() {
        let (document, recipe) = bench();
        let mut topology = Topology::new();
        let mut wall = Element::derived_from(ElementClass::Wall, recipe);

        for _ in 0..3 {
            regenerate(&mut wall, &document, &mut topology).expect("a closed ring");
            let index = NameIndex::build(&topology);
            assert!(
                index.collisions().is_empty(),
                "two entities share a name after a rebuild: {:?}",
                index.collisions()
            );
            let body = PersistentName::new(FEATURE, NameRole::Body);
            assert_eq!(index.solids_named(body).len(), 1, "two bodies, one name");
            assert_eq!(index.solid(body), wall.solid());
        }
    }

    /// **Identity survives where identity lives**: in the arena the document keeps
    /// its elements in. The element is rebuilt *in place*, so the handle issued
    /// before the rebuild still resolves to it afterwards — nothing is removed and
    /// re-added, which is exactly what `AGENTS.md` invariant 7 is for.
    ///
    /// Built over [`Arena`] rather than a [`Document`] because nothing can put a
    /// derived element into one yet (see the module header); the arena *is* the
    /// mechanism a `Document` would use, and an [`ElementId`] is a newtype over
    /// the handle it issues.
    #[test]
    fn the_element_keeps_its_id_across_a_rebuild() {
        let (document, recipe) = bench();
        let mut topology = Topology::new();
        let mut elements: Arena<Element> = Arena::new();

        let mut wall = Element::derived_from(ElementClass::Wall, recipe);
        wall.set_name(Some("Party wall".to_string()));
        wall.add_property_set(PropertySet::new("Pset_WallCommon"));
        let id = ElementId::new(elements.insert(wall));
        let before = elements.get(id.entity()).expect("just inserted").clone();

        for _ in 0..2 {
            let element = elements.get_mut(id.entity()).expect("the same handle");
            regenerate(element, &document, &mut topology).expect("a closed ring");
        }

        let after = elements.get(id.entity()).expect("the id still resolves");
        assert_eq!(elements.len(), 1, "a rebuild must not mint an element");
        assert_ne!(after.solid(), before.solid(), "the geometry was rebuilt");
        assert_eq!(after.name(), before.name());
        assert_eq!(after.class(), before.class());
        assert_eq!(after.provenance(), before.provenance());
        assert_eq!(after.recipe(), before.recipe(), "the recipe is the input");
        assert_eq!(after.property_sets(), before.property_sets());
        assert_eq!(after.placement(), before.placement());
    }

    /// Regeneration is refused on an element whose geometry is not its own, and on
    /// a derived element that carries no parameters — the state a version 1 file
    /// decodes to. Neither refusal touches the topology.
    #[test]
    fn regeneration_refuses_what_it_does_not_own() {
        let (document, recipe) = bench();
        let mut topology = Topology::new();

        let mut authored = Element::new(ElementClass::Wall);
        assert_eq!(
            regenerate(&mut authored, &document, &mut topology),
            Err(RegenError::NotDerived)
        );

        // Exploding is the exit, and it takes the recipe with it: an exploded
        // element is refused for the same reason an authored one is.
        let mut exploded = Element::derived_from(ElementClass::Wall, recipe.clone());
        assert!(exploded.explode());
        assert_eq!(exploded.recipe(), None, "explode drops the parameters");
        assert_eq!(
            regenerate(&mut exploded, &document, &mut topology),
            Err(RegenError::NotDerived)
        );

        let mut recipeless = Element::derived(ElementClass::Wall);
        assert_eq!(
            regenerate(&mut recipeless, &document, &mut topology),
            Err(RegenError::NoRecipe)
        );
        assert_eq!(
            rebuild(
                &mut recipeless,
                &profile_of(&document, recipe.profile()).expect("a closed ring"),
                &mut topology,
                document.tolerance(),
            ),
            Err(RegenError::NoRecipe),
            "the low road refuses on the same grounds"
        );

        assert_eq!(topology.solids().len(), 0, "a refusal built something");
        assert_eq!(
            topology.topology_revision(),
            0,
            "a refusal touched the arena"
        );
    }

    /// A recipe whose curve is gone, or was never closed, is refused **before**
    /// anything is built — so a document that lost a curve costs no arena work and
    /// leaves no orphan solid.
    #[test]
    fn a_recipe_that_no_longer_resolves_is_refused_before_anything_is_built() {
        let mut document = Document::new();
        let ring = DrawnCurve::closed_polyline(footprint(), document.tolerance()).expect("a ring");
        let outer = document.add_curve(ring);
        let open = document.add_curve(
            DrawnCurve::polyline(footprint(), document.tolerance()).expect("three segments"),
        );

        assert!(document.remove_curve(outer));
        let gone = Recipe::extrusion(FEATURE, ProfileSource::Curve { outer }, DVec3::Z * HEIGHT);
        assert_eq!(
            profile_of(&document, gone.profile()),
            Err(RegenError::MissingCurve(outer))
        );

        let unclosed = Recipe::extrusion(
            FEATURE,
            ProfileSource::Curve { outer: open },
            DVec3::Z * HEIGHT,
        );
        assert_eq!(
            profile_of(&document, unclosed.profile()),
            Err(RegenError::OpenProfile(open))
        );

        let mut topology = Topology::new();
        let mut wall = Element::derived_from(ElementClass::Wall, gone);
        assert_eq!(
            regenerate(&mut wall, &document, &mut topology),
            Err(RegenError::MissingCurve(outer))
        );
        assert_eq!(wall.solid(), None);
        assert_eq!(topology.topology_revision(), 0, "the arena was touched");
    }

    /// **A refused rebuild keeps the geometry that was there.** A user who edits a
    /// parameter into something unsweepable must get a refusal, not an element
    /// whose solid has vanished — so the previous solid is still live, still
    /// attached, and still the only one in the topology.
    #[test]
    fn a_refused_rebuild_keeps_the_previous_solid() {
        let (document, recipe) = bench();
        let mut topology = Topology::new();
        let mut wall = Element::derived_from(ElementClass::Wall, recipe.clone());
        let first = regenerate(&mut wall, &document, &mut topology).expect("the first build");

        // The same profile, swept by nothing: `extrude` refuses a sweep shorter
        // than the tolerance at which two points are one point.
        let mut degenerate = Element::derived_from(
            ElementClass::Wall,
            Recipe::extrusion(FEATURE, recipe.profile(), DVec3::ZERO),
        );
        assert!(degenerate.set_derived_solid(first), "borrow the geometry");
        let refused = regenerate(&mut degenerate, &document, &mut topology)
            .expect_err("a zero sweep builds nothing");
        assert_eq!(refused, RegenError::Extrude(ExtrudeError::DegenerateSweep));

        assert_eq!(degenerate.solid(), Some(first), "the geometry was dropped");
        assert!(topology.solid(first).is_some(), "the solid was freed");
        assert_eq!(topology.solids().len(), 1, "a refusal left an orphan");
        let volume = topology.solid_volume(first).expect("still live");
        assert!(
            (volume - VOLUME).abs() < 1e-9,
            "the surviving solid is not the one that was built: {volume}"
        );
        assert_eq!(
            wall.solid(),
            Some(first),
            "the first element still holds it"
        );
    }

    /// The refusals say what happened, in the house style: a fragment a caller can
    /// embed, naming the cause rather than the type.
    #[test]
    fn every_refusal_states_its_cause() {
        let (document, recipe) = bench();
        let ProfileSource::Curve { outer } = recipe.profile();
        assert!(document.curve(outer).is_some());

        let cases = [
            (RegenError::NotDerived, "regenerate"),
            (RegenError::NoRecipe, "recipe"),
            (RegenError::MissingCurve(outer), "curve"),
            (RegenError::OpenProfile(outer), "closed"),
            (RegenError::Extrude(ExtrudeError::DegenerateSweep), "swept"),
            (RegenError::Defective(3), "defect"),
        ];
        for (error, needle) in cases {
            let text = error.to_string();
            assert!(text.contains(needle), "{error:?} reads {text:?}");
            assert!(!text.ends_with('.'), "not a fragment: {text}");
            assert_ne!(text, format!("{error:?}"), "Debug is not a sentence");
        }
    }
}
