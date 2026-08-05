//! The [`Document`] root: the whole semantic model, and the undo snapshot unit.
//! Task `0.6`.
//!
//! Everything versioned with the model lives here — elements, levels, the active
//! [`Tolerance`] (D8: tolerance is a document property, as in Rhino, not a
//! compile-time constant), the display unit, and the optional georeference.
//!
//! Three properties this type has to have, and they shape the whole design:
//!
//! 1. **`Clone` is a complete, independent snapshot.** Task `1.2` implements undo
//!    as a capped ring of `Document` clones, one per completed command. That works
//!    only because nothing in here is shared or self-referential: every
//!    cross-reference is an id (`AGENTS.md` invariant 7), so a clone is a handful
//!    of `Vec` copies with no graph walk and no cycles.
//! 2. **Relations are consistent or they are absent.** The voiding relation
//!    (`Opening -> host`) is stored in both directions for O(1) traversal either
//!    way, so a partial edit could desynchronise it. Every mutator that touches it
//!    maintains both ends, deletion cascades, and [`Document::validate`] exists to
//!    prove it.
//! 3. **Georeferencing never moves a coordinate.** Setting, changing or clearing
//!    the map conversion is bookkeeping on the document, not a transform of the
//!    model. Same for the display unit. Both are pinned by tests, because both are
//!    the kind of invariant that survives review and then quietly breaks.

use crate::kernel::tol::Tolerance;
use crate::kernel::topo::id::EntityId;

use super::element::{Element, ElementClass};
use super::georef::MapConversion;
use super::level::Level;
use super::store::Arena;
use super::unit::Unit;

/// Handle to an [`Element`] in a [`Document`].
///
/// A newtype over [`EntityId`] rather than a bare `EntityId`, which `SETUP-2`
/// explicitly leaves room for (D10). The model's element arena, the model's level
/// arena and the kernel's topology arenas are three separate id spaces whose
/// handles are all `(u32, u32)` pairs; without the newtypes, passing a level handle
/// where an element handle belongs compiles, resolves to *something*, and is
/// undetectable at run time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ElementId(EntityId);

impl ElementId {
    /// The underlying arena handle. Public so ids can be stored, compared and
    /// serialised; only a [`Document`] can mint one.
    pub const fn entity(&self) -> EntityId {
        self.0
    }

    pub(super) const fn new(id: EntityId) -> Self {
        Self(id)
    }
}

/// Handle to a [`Level`] in a [`Document`]. See [`ElementId`] for why this is a
/// newtype.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LevelId(EntityId);

impl LevelId {
    /// The underlying arena handle.
    pub const fn entity(&self) -> EntityId {
        self.0
    }

    pub(super) const fn new(id: EntityId) -> Self {
        Self(id)
    }
}

/// Why a voiding relation was refused.
///
/// An enum rather than a `bool`, because these are five genuinely different
/// mistakes and a caller that cannot tell them apart cannot report anything useful.
/// Refusing is always better than storing a relation the geometry could not later
/// realise.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VoidError {
    /// The host id does not resolve to a live element.
    UnknownHost,
    /// The opening id does not resolve to a live element.
    UnknownOpening,
    /// The element offered as the void is not an [`ElementClass::Opening`].
    NotAnOpening,
    /// The host's class cannot be voided — a space or an opening. See
    /// [`ElementClass::can_host_openings`].
    HostCannotBeVoided,
    /// The opening already voids an element. IFC's `IfcRelVoidsElement` is
    /// one-to-one from the opening's side: an opening is a hole in *a* wall, and
    /// letting it be a hole in two would leave the Phase 6 boolean with no defined
    /// answer.
    AlreadyVoids,
}

/// Something [`Document::validate`] found wrong. An empty report is the invariant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ModelIssue {
    /// An element references a level that is not in the document.
    DanglingLevel(ElementId),
    /// An opening's host is not in the document.
    DanglingHost(ElementId),
    /// A host lists an opening that is not in the document.
    DanglingOpening(ElementId),
    /// The two directions of the voiding relation disagree: the opening names this
    /// host, or the host lists this opening, but not both.
    AsymmetricVoid {
        /// The element that should be hosting.
        host: ElementId,
        /// The element that should be voiding it.
        opening: ElementId,
    },
    /// A non-opening element has a host, or an opening is listed as voiding by
    /// something that cannot be voided.
    IllegalVoid {
        /// The purported host.
        host: ElementId,
        /// The purported void.
        opening: ElementId,
    },
    /// An element lists the same opening more than once.
    DuplicateOpening(ElementId),
}

/// The semantic model of one building project.
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    elements: Arena<Element>,
    levels: Arena<Level>,
    tolerance: Tolerance,
    display_unit: Unit,
    georef: Option<MapConversion>,
}

impl Document {
    /// An empty document: default tolerance, metres, no georeference.
    pub fn new() -> Self {
        Self {
            elements: Arena::new(),
            levels: Arena::new(),
            tolerance: Tolerance::default(),
            display_unit: Unit::default(),
            georef: None,
        }
    }

    // -- document-wide settings ----------------------------------------------

    /// The active tolerance, which every kernel algorithm takes explicitly
    /// (`AGENTS.md` invariant 4).
    pub const fn tolerance(&self) -> &Tolerance {
        &self.tolerance
    }

    /// Replace the active tolerance.
    ///
    /// Takes a constructed [`Tolerance`], so the `join >= linear` invariant is
    /// already established and cannot be bypassed here. Note that loosening a
    /// tolerance does not retroactively merge geometry: the tolerance applies to
    /// operations from now on, and existing topology was built under the old one.
    pub fn set_tolerance(&mut self, tolerance: Tolerance) {
        self.tolerance = tolerance;
    }

    /// The unit used for display and command entry. **Not** the storage unit —
    /// storage is always metres (D8).
    pub const fn display_unit(&self) -> Unit {
        self.display_unit
    }

    /// Change the display unit. This rewrites nothing; see the module header.
    pub fn set_display_unit(&mut self, unit: Unit) {
        self.display_unit = unit;
    }

    /// The georeference, if the project has been placed on a map.
    pub const fn georef(&self) -> Option<&MapConversion> {
        self.georef.as_ref()
    }

    /// Place the project on a map, or lift it off. Rewrites no coordinates.
    pub fn set_georef(&mut self, georef: Option<MapConversion>) {
        self.georef = georef;
    }

    /// Whether the project has a georeference.
    pub const fn is_georeferenced(&self) -> bool {
        self.georef.is_some()
    }

    // -- levels ---------------------------------------------------------------

    /// Add a level and return its handle.
    pub fn add_level(&mut self, level: Level) -> LevelId {
        LevelId::new(self.levels.insert(level))
    }

    /// Borrow a level.
    pub fn level(&self, id: LevelId) -> Option<&Level> {
        self.levels.get(id.entity())
    }

    /// Mutably borrow a level.
    pub fn level_mut(&mut self, id: LevelId) -> Option<&mut Level> {
        self.levels.get_mut(id.entity())
    }

    /// Every level, in arena order.
    pub fn levels(&self) -> impl Iterator<Item = (LevelId, &Level)> {
        self.levels
            .iter()
            .map(|(id, level)| (LevelId::new(id), level))
    }

    /// Number of levels.
    pub const fn level_count(&self) -> usize {
        self.levels.len()
    }

    /// Level handles ordered by elevation, ties broken by name — see
    /// [`Level::compare_by_elevation`]. This is the order a storey selector shows.
    pub fn levels_by_elevation(&self) -> Vec<LevelId> {
        let mut levels: Vec<(LevelId, &Level)> = self.levels().collect();
        levels.sort_by(|(a_id, a), (b_id, b)| {
            a.compare_by_elevation(b)
                .then_with(|| a_id.entity().cmp(&b_id.entity()))
        });
        levels.into_iter().map(|(id, _)| id).collect()
    }

    /// Remove a level. Returns `false` if the handle was already dead.
    ///
    /// Elements on the level are **kept** and their level reference cleared. An
    /// element's coordinates are its own; deleting a storey from the browser must
    /// not silently delete the building. Openings are the opposite case (see
    /// [`Document::remove_element`]) because an opening genuinely has no meaning
    /// without its host, whereas a wall is still a wall without a storey label.
    pub fn remove_level(&mut self, id: LevelId) -> bool {
        if self.levels.remove(id.entity()).is_none() {
            return false;
        }
        for element_id in self.elements.ids().collect::<Vec<_>>() {
            if let Some(element) = self.elements.get_mut(element_id) {
                element.forget_level_unchecked(id);
            }
        }
        true
    }

    // -- elements -------------------------------------------------------------

    /// Add an element of the given class and return its handle.
    pub fn add_element(&mut self, class: ElementClass) -> ElementId {
        ElementId::new(self.elements.insert(Element::new(class)))
    }

    /// Borrow an element.
    pub fn element(&self, id: ElementId) -> Option<&Element> {
        self.elements.get(id.entity())
    }

    /// Mutably borrow an element.
    ///
    /// The relation fields are not reachable through this handle — `Element`'s
    /// setters for them are crate-private, because an edge cannot be maintained
    /// from one end. Use [`Document::assign_level`] and [`Document::void`].
    pub fn element_mut(&mut self, id: ElementId) -> Option<&mut Element> {
        self.elements.get_mut(id.entity())
    }

    /// Every element, in arena order.
    pub fn elements(&self) -> impl Iterator<Item = (ElementId, &Element)> {
        self.elements
            .iter()
            .map(|(id, element)| (ElementId::new(id), element))
    }

    /// Number of elements, openings included.
    pub const fn element_count(&self) -> usize {
        self.elements.len()
    }

    /// Whether the handle resolves to a live element.
    pub fn contains_element(&self, id: ElementId) -> bool {
        self.elements.contains(id.entity())
    }

    /// Assign an element to a level, or clear its assignment with `None`.
    ///
    /// Returns `false` and changes nothing if either handle is dead — that is the
    /// point of routing this through the document rather than exposing a setter on
    /// `Element`, which could only store whatever it was given.
    pub fn assign_level(&mut self, element: ElementId, level: Option<LevelId>) -> bool {
        if level.is_some_and(|level| !self.levels.contains(level.entity())) {
            return false;
        }
        match self.elements.get_mut(element.entity()) {
            Some(element) => {
                element.set_level_unchecked(level);
                true
            }
            None => false,
        }
    }

    /// Every element assigned to a level, in arena order.
    pub fn elements_on_level(&self, level: LevelId) -> impl Iterator<Item = ElementId> + '_ {
        self.elements()
            .filter(move |(_, element)| element.level() == Some(level))
            .map(|(id, _)| id)
    }

    /// Remove an element and everything that only made sense with it.
    ///
    /// Returns `false` if the handle was already dead. Two cascades, both of which
    /// keep the relation consistent rather than leaving dangling ids behind:
    ///
    /// - Removing a **host** removes its openings. An opening is a hole *in
    ///   something*; the wall it perforated is gone, so it has no position, no
    ///   meaning, and nothing to subtract from. IFC agrees — `IfcRelVoidsElement`
    ///   is an ownership relation, and an opening is not an independent object.
    /// - Removing an **opening** detaches it from its host's list, leaving the host
    ///   otherwise untouched.
    pub fn remove_element(&mut self, id: ElementId) -> bool {
        let Some(element) = self.elements.get_mut(id.entity()) else {
            return false;
        };
        let host = element.host();
        let openings = element.take_openings_unchecked();

        if let Some(host) = host {
            if let Some(host) = self.elements.get_mut(host.entity()) {
                host.remove_opening_unchecked(id);
            }
        }
        for opening in openings {
            // The opening's own host reference points at the element being
            // removed; clearing it first keeps the recursion from trying to
            // detach from a corpse.
            if let Some(element) = self.elements.get_mut(opening.entity()) {
                element.set_host_unchecked(None);
            }
            self.remove_element(opening);
        }
        self.elements.remove(id.entity()).is_some()
    }

    // -- the voiding relation (IFC `IfcRelVoidsElement`) ----------------------

    /// Record that `opening` voids `host`.
    ///
    /// The geometric subtraction is Phase 6; this is the relation, which per
    /// `PLAN.md` is modelled now. Every refusal is a [`VoidError`] rather than a
    /// silent no-op, because a relation the boolean cannot later realise is worse
    /// than no relation.
    pub fn void(&mut self, host: ElementId, opening: ElementId) -> Result<(), VoidError> {
        let host_class = self
            .element(host)
            .map(Element::class)
            .ok_or(VoidError::UnknownHost)?;
        let opening_element = self.element(opening).ok_or(VoidError::UnknownOpening)?;

        if !opening_element.class().is_void() {
            return Err(VoidError::NotAnOpening);
        }
        if opening_element.host().is_some() {
            return Err(VoidError::AlreadyVoids);
        }
        // Covers self-voiding as a special case of the class rule: an opening
        // cannot host, so `host == opening` is already refused above by
        // `AlreadyVoids` or here by `HostCannotBeVoided`.
        if !host_class.can_host_openings() {
            return Err(VoidError::HostCannotBeVoided);
        }

        self.elements
            .get_mut(opening.entity())
            .expect("checked live above")
            .set_host_unchecked(Some(host));
        self.elements
            .get_mut(host.entity())
            .expect("checked live above")
            .push_opening_unchecked(opening);
        Ok(())
    }

    /// Undo a voiding relation, leaving both elements in place. Returns `false` if
    /// `opening` was not voiding anything.
    pub fn unvoid(&mut self, opening: ElementId) -> bool {
        let Some(host) = self.element(opening).and_then(Element::host) else {
            return false;
        };
        if let Some(host) = self.elements.get_mut(host.entity()) {
            host.remove_opening_unchecked(opening);
        }
        if let Some(opening) = self.elements.get_mut(opening.entity()) {
            opening.set_host_unchecked(None);
        }
        true
    }

    /// The element an opening voids.
    pub fn host_of(&self, opening: ElementId) -> Option<ElementId> {
        self.element(opening)?.host()
    }

    /// The openings voiding an element.
    pub fn openings_of(&self, host: ElementId) -> &[ElementId] {
        self.element(host).map_or(&[], Element::openings)
    }

    // -- validation -----------------------------------------------------------

    /// Every inconsistency in the document. **Empty is the invariant.**
    ///
    /// This is the model layer's counterpart to `kernel::topo::validate`: the
    /// mutators above are supposed to make it impossible to reach any of these
    /// states, so a non-empty report is a bug in this file, not a user error. It
    /// exists because "the mutators maintain it" is a claim, and an unverifiable
    /// claim about a relation stored in two directions is exactly how such a
    /// relation rots.
    pub fn validate(&self) -> Vec<ModelIssue> {
        let mut issues = Vec::new();
        for (id, element) in self.elements() {
            if element
                .level()
                .is_some_and(|level| !self.levels.contains(level.entity()))
            {
                issues.push(ModelIssue::DanglingLevel(id));
            }

            if let Some(host) = element.host() {
                match self.element(host) {
                    None => issues.push(ModelIssue::DanglingHost(id)),
                    Some(host_element) => {
                        if !element.class().is_void() || !host_element.class().can_host_openings() {
                            issues.push(ModelIssue::IllegalVoid { host, opening: id });
                        }
                        if !host_element.openings().contains(&id) {
                            issues.push(ModelIssue::AsymmetricVoid { host, opening: id });
                        }
                    }
                }
            }

            for (position, &opening) in element.openings().iter().enumerate() {
                if element.openings()[..position].contains(&opening) {
                    issues.push(ModelIssue::DuplicateOpening(id));
                }
                match self.element(opening) {
                    None => issues.push(ModelIssue::DanglingOpening(id)),
                    Some(opening_element) => {
                        if opening_element.host() != Some(id) {
                            issues.push(ModelIssue::AsymmetricVoid { host: id, opening });
                        }
                    }
                }
            }
        }
        issues
    }
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::georef::ProjectedCrs;
    use crate::model::property::{PropertySet, PropertyValue};
    use glam::DVec3;

    fn level(name: &str, elevation: f64) -> Level {
        Level::new(name, elevation).expect("finite elevation")
    }

    /// A wall on the ground floor with an opening in it — the smallest document
    /// that exercises both relations.
    fn wall_with_opening() -> (Document, LevelId, ElementId, ElementId) {
        let mut document = Document::new();
        let ground = document.add_level(level("Ground Floor", 0.0));
        let wall = document.add_element(ElementClass::Wall);
        let opening = document.add_element(ElementClass::Opening);
        assert!(document.assign_level(wall, Some(ground)));
        document.void(wall, opening).expect("a wall can be voided");
        (document, ground, wall, opening)
    }

    fn utm32n() -> MapConversion {
        MapConversion::with_rotation(
            ProjectedCrs::from_epsg(25832),
            512_345.678,
            6_179_876.543,
            42.5,
            0.3,
            1.0,
        )
        .expect("valid")
    }

    #[test]
    fn a_new_document_is_empty_with_default_tolerance_in_metres() {
        let document = Document::new();
        assert_eq!(document.element_count(), 0);
        assert_eq!(document.level_count(), 0);
        assert_eq!(document.tolerance(), &Tolerance::default());
        assert_eq!(document.display_unit(), Unit::Metre);
        assert!(!document.is_georeferenced());
        assert_eq!(document.georef(), None);
        assert_eq!(document, Document::default());
        assert!(document.validate().is_empty());
    }

    /// The relation is stored in both directions, so the two must agree. This is the
    /// property `validate` exists to check and every mutator has to preserve.
    #[test]
    fn a_voiding_relation_is_symmetric() {
        let (document, _, wall, opening) = wall_with_opening();
        assert_eq!(document.host_of(opening), Some(wall));
        assert_eq!(document.openings_of(wall), [opening]);
        assert_eq!(document.host_of(wall), None);
        assert!(document.openings_of(opening).is_empty());
        assert!(document.validate().is_empty());
    }

    /// Only an opening may void, only a physical element may be voided. Both rules
    /// come from IFC and both are refused with a distinguishable error rather than
    /// silently ignored.
    #[test]
    fn the_voiding_relation_refuses_illegal_pairs() {
        let mut document = Document::new();
        let wall = document.add_element(ElementClass::Wall);
        let slab = document.add_element(ElementClass::Slab);
        let space = document.add_element(ElementClass::Space);
        let opening = document.add_element(ElementClass::Opening);
        let dead = document.add_element(ElementClass::Wall);
        assert!(document.remove_element(dead));

        // A wall is not a void.
        assert_eq!(document.void(slab, wall), Err(VoidError::NotAnOpening));
        // A room cannot be perforated.
        assert_eq!(
            document.void(space, opening),
            Err(VoidError::HostCannotBeVoided)
        );
        // Nor can an opening host another opening — which is what keeps the
        // relation acyclic without a cycle check.
        let inner = document.add_element(ElementClass::Opening);
        assert_eq!(
            document.void(opening, inner),
            Err(VoidError::HostCannotBeVoided)
        );
        // An opening cannot void itself.
        assert!(document.void(opening, opening).is_err());
        // Dead handles, in both positions.
        assert_eq!(document.void(dead, opening), Err(VoidError::UnknownHost));
        assert_eq!(document.void(wall, dead), Err(VoidError::UnknownOpening));

        // Nothing above may have left a partial edge behind.
        assert!(document.validate().is_empty());
        assert_eq!(document.host_of(opening), None);
        assert!(document.openings_of(wall).is_empty());
        assert!(document.openings_of(space).is_empty());
    }

    /// IFC's relation is one-to-one from the opening's side: a hole is a hole in one
    /// wall. Allowing two hosts would leave the Phase 6 boolean without a defined
    /// answer.
    #[test]
    fn an_opening_voids_at_most_one_host() {
        let (mut document, _, wall, opening) = wall_with_opening();
        let other = document.add_element(ElementClass::Slab);
        assert_eq!(document.void(other, opening), Err(VoidError::AlreadyVoids));
        assert_eq!(document.host_of(opening), Some(wall));
        assert!(document.openings_of(other).is_empty());

        // Re-voiding the same pair is refused too, which is what stops the host's
        // list from accumulating duplicates.
        assert_eq!(document.void(wall, opening), Err(VoidError::AlreadyVoids));
        assert_eq!(document.openings_of(wall), [opening]);
        assert!(document.validate().is_empty());
    }

    /// A host may be perforated many times, and the relation stays consistent
    /// across all of them.
    #[test]
    fn a_host_may_carry_several_openings() {
        let mut document = Document::new();
        let wall = document.add_element(ElementClass::Wall);
        let openings: Vec<ElementId> = (0..3)
            .map(|_| {
                let opening = document.add_element(ElementClass::Opening);
                document.void(wall, opening).expect("a wall can be voided");
                opening
            })
            .collect();
        assert_eq!(document.openings_of(wall), openings.as_slice());
        for &opening in &openings {
            assert_eq!(document.host_of(opening), Some(wall));
        }
        assert!(document.validate().is_empty());
    }

    /// An opening has no meaning without its host, so removing the host takes the
    /// openings with it. The alternative is an element with a dangling host id,
    /// which `validate` would then have to report forever.
    #[test]
    fn removing_a_host_removes_its_openings() {
        let (mut document, _, wall, opening) = wall_with_opening();
        assert_eq!(document.element_count(), 2);
        assert!(document.remove_element(wall));
        assert_eq!(document.element_count(), 0);
        assert!(!document.contains_element(wall));
        assert!(
            !document.contains_element(opening),
            "an opening cannot outlive its host"
        );
        assert!(document.validate().is_empty());
        assert!(!document.remove_element(wall), "already gone");
    }

    /// The cascade must reach an arbitrary depth of the relation, even though the
    /// class rules currently cap it at one. A future voidable class must not turn
    /// this into a leak.
    #[test]
    fn removing_a_host_with_many_openings_leaves_nothing_behind() {
        let mut document = Document::new();
        let wall = document.add_element(ElementClass::Wall);
        let slab = document.add_element(ElementClass::Slab);
        for _ in 0..4 {
            let opening = document.add_element(ElementClass::Opening);
            document.void(wall, opening).expect("valid");
        }
        let survivor = document.add_element(ElementClass::Opening);
        document.void(slab, survivor).expect("valid");
        assert_eq!(document.element_count(), 7);

        assert!(document.remove_element(wall));
        assert_eq!(document.element_count(), 2, "the slab and its own opening");
        assert_eq!(document.host_of(survivor), Some(slab));
        assert_eq!(document.openings_of(slab), [survivor]);
        assert!(document.validate().is_empty());
    }

    /// The other direction: removing an opening detaches it and leaves the host
    /// alone.
    #[test]
    fn removing_an_opening_leaves_its_host_intact() {
        let (mut document, ground, wall, opening) = wall_with_opening();
        assert!(document.remove_element(opening));
        assert!(document.contains_element(wall));
        assert!(
            document.openings_of(wall).is_empty(),
            "the host must not keep a dangling id"
        );
        assert_eq!(
            document.element(wall).and_then(Element::level),
            Some(ground)
        );
        assert!(document.validate().is_empty());
    }

    /// Unvoiding is the reversible form, for a user who moves an opening out of a
    /// wall rather than deleting it.
    #[test]
    fn unvoiding_detaches_both_ends_and_keeps_both_elements() {
        let (mut document, _, wall, opening) = wall_with_opening();
        assert!(document.unvoid(opening));
        assert_eq!(document.host_of(opening), None);
        assert!(document.openings_of(wall).is_empty());
        assert_eq!(document.element_count(), 2);
        assert!(document.validate().is_empty());

        assert!(!document.unvoid(opening), "nothing left to detach");
        // And it can be re-voided, into a different host this time.
        let slab = document.add_element(ElementClass::Slab);
        document.void(slab, opening).expect("free to be re-voided");
        assert_eq!(document.host_of(opening), Some(slab));
        assert!(document.validate().is_empty());
    }

    /// Deleting a storey must not delete the building. An element's coordinates are
    /// its own; the level is a label it references.
    #[test]
    fn removing_a_level_keeps_its_elements_and_clears_the_reference() {
        let (mut document, ground, wall, _) = wall_with_opening();
        assert_eq!(document.elements_on_level(ground).count(), 1);
        assert!(document.remove_level(ground));

        assert!(document.contains_element(wall), "the wall survives");
        assert_eq!(
            document.element(wall).and_then(Element::level),
            None,
            "and holds no dangling level id"
        );
        assert_eq!(document.level_count(), 0);
        assert_eq!(document.elements_on_level(ground).count(), 0);
        assert!(document.validate().is_empty());
        assert!(!document.remove_level(ground));
    }

    /// A level assignment is validated against the document, which is why it is not
    /// a setter on `Element`: a setter could only store whatever it was handed.
    #[test]
    fn a_level_assignment_must_name_a_live_level() {
        let mut document = Document::new();
        let ground = document.add_level(level("Ground Floor", 0.0));
        let wall = document.add_element(ElementClass::Wall);
        let dead_level = document.add_level(level("Mezzanine", 3.0));
        assert!(document.remove_level(dead_level));

        assert!(!document.assign_level(wall, Some(dead_level)));
        assert_eq!(document.element(wall).and_then(Element::level), None);

        assert!(document.assign_level(wall, Some(ground)));
        assert_eq!(
            document.element(wall).and_then(Element::level),
            Some(ground)
        );

        // Clearing is always allowed; assigning a dead element never is.
        assert!(document.assign_level(wall, None));
        assert_eq!(document.element(wall).and_then(Element::level), None);
        let dead_element = document.add_element(ElementClass::Wall);
        assert!(document.remove_element(dead_element));
        assert!(!document.assign_level(dead_element, Some(ground)));
        assert!(!document.assign_level(dead_element, None));
        assert!(document.validate().is_empty());
    }

    /// Levels list in elevation order regardless of the order they were added, and
    /// deterministically for ties — this is what a storey selector shows.
    #[test]
    fn levels_list_in_elevation_order_whatever_the_insertion_order() {
        let build = |order: [(&str, f64); 4]| -> Vec<String> {
            let mut document = Document::new();
            for (name, elevation) in order {
                document.add_level(level(name, elevation));
            }
            document
                .levels_by_elevation()
                .into_iter()
                .map(|id| document.level(id).expect("live").name().to_string())
                .collect()
        };
        let expected = ["Basement", "Ground Floor", "Level 2", "Roof"];
        assert_eq!(
            build([
                ("Ground Floor", 0.0),
                ("Roof", 40.0),
                ("Basement", -3.5),
                ("Level 2", 7.0),
            ]),
            expected
        );
        assert_eq!(
            build([
                ("Roof", 40.0),
                ("Level 2", 7.0),
                ("Ground Floor", 0.0),
                ("Basement", -3.5),
            ]),
            expected
        );
    }

    /// **D8**, in the only place it can be measured: georeferencing is bookkeeping
    /// on the document, not a transform of the model. A 1e6 m easting must never
    /// reach a stored coordinate — that is what keeps the 1e-7 m linear tolerance
    /// meaningful.
    #[test]
    fn georeferencing_a_document_moves_no_coordinate() {
        let (mut document, ground, wall, _) = wall_with_opening();
        document.element_mut(wall).expect("live").add_property_set({
            let mut set = PropertySet::new("Pset_WallCommon");
            set.set("Length", PropertyValue::length(4.25).expect("finite"));
            set
        });
        let before = document.clone();

        document.set_georef(Some(utm32n()));
        assert!(document.is_georeferenced());
        assert_eq!(
            document.level(ground).expect("live").elevation(),
            before.level(ground).expect("live").elevation(),
            "the level's elevation is model space, not a survey height"
        );
        assert_eq!(
            document
                .element(wall)
                .and_then(|e| e.property_set("Pset_WallCommon"))
                .and_then(|set| set.length("Length")),
            Some(4.25)
        );
        assert_eq!(document.element(wall), before.element(wall));

        // The survey magnitude is reachable only by asking the conversion.
        let placed = document
            .georef()
            .expect("georeferenced")
            .map_from_model(DVec3::ZERO);
        assert!(placed.x > 5e5 && placed.y > 6e6, "{placed}");

        // And lifting it off again leaves the document as it started.
        document.set_georef(None);
        assert_eq!(document, before);
    }

    /// The display unit drives the UI only (D8). If changing it rewrote coordinates,
    /// a document would depend on the unit its author happened to be viewing in and
    /// could not round-trip through IFC.
    #[test]
    fn changing_the_display_unit_rewrites_nothing() {
        let (mut document, ground, wall, _) = wall_with_opening();
        document.element_mut(wall).expect("live").add_property_set({
            let mut set = PropertySet::new("Pset_QuantityTakeOff");
            set.set("NetArea", PropertyValue::area(12.5).expect("valid"));
            set
        });
        let before = document.clone();

        for unit in Unit::ALL {
            document.set_display_unit(unit);
            assert_eq!(document.display_unit(), unit);
            assert_eq!(
                document.level(ground).expect("live").elevation(),
                before.level(ground).expect("live").elevation()
            );
            assert_eq!(document.element(wall), before.element(wall));
            // Storage stays in metres; the unit only changes what is *shown*.
            let area = document
                .element(wall)
                .and_then(|e| e.property_set("Pset_QuantityTakeOff"))
                .and_then(|set| set.get("NetArea"))
                .expect("present")
                .clone();
            assert_eq!(area.as_area(), Some(12.5));
            assert_eq!(
                area.display_magnitude(unit),
                Some(unit.convert_from_metres(12.5, 2)),
                "a display conversion is a read, not a rewrite"
            );
        }
        document.set_display_unit(Unit::Metre);
        assert_eq!(document, before);
    }

    /// The tolerance is versioned with the document (D8), and arrives already
    /// satisfying its own `join >= linear` invariant because only a constructed
    /// `Tolerance` can be handed over.
    #[test]
    fn the_tolerance_is_a_document_property() {
        let mut document = Document::new();
        assert_eq!(document.tolerance(), &Tolerance::default());
        let coarse = Tolerance::new(1e-6, 1e-8, 1e-4).expect("valid");
        document.set_tolerance(coarse);
        assert_eq!(document.tolerance(), &coarse);
        assert!(document.tolerance().join() >= document.tolerance().linear());
        // It travels with a snapshot rather than being global state.
        let snapshot = document.clone();
        document.set_tolerance(Tolerance::default());
        assert_eq!(snapshot.tolerance(), &coarse);
    }

    /// The basis of undo (task `1.2`): a clone must be a complete, independent
    /// snapshot. Every subsequent edit must be invisible to it.
    #[test]
    fn a_clone_is_an_independent_snapshot() {
        let (mut document, ground, wall, opening) = wall_with_opening();
        let snapshot = document.clone();
        assert_eq!(document, snapshot);

        document.remove_element(wall);
        document.remove_level(ground);
        document.set_display_unit(Unit::Millimetre);
        document.set_georef(Some(utm32n()));
        document.add_element(ElementClass::Column);

        assert!(snapshot.contains_element(wall));
        assert!(snapshot.contains_element(opening));
        assert_eq!(snapshot.host_of(opening), Some(wall));
        assert_eq!(snapshot.level_count(), 1);
        assert_eq!(snapshot.display_unit(), Unit::Metre);
        assert!(!snapshot.is_georeferenced());
        assert_eq!(snapshot.element_count(), 2);
        assert!(snapshot.validate().is_empty());
        assert_ne!(document, snapshot);

        // And restoring the snapshot is a whole-document assignment, which is what
        // makes `1.2` a ring of clones rather than a command-inverse scheme.
        document = snapshot.clone();
        assert_eq!(document, snapshot);
        assert_eq!(document.host_of(opening), Some(wall));
    }

    /// Handles must survive a snapshot round trip, or undo would invalidate every
    /// id the UI is holding — a selection would not survive an undo.
    #[test]
    fn handles_resolve_identically_in_a_snapshot() {
        let (document, ground, wall, opening) = wall_with_opening();
        let snapshot = document.clone();
        assert_eq!(snapshot.element(wall), document.element(wall));
        assert_eq!(snapshot.element(opening), document.element(opening));
        assert_eq!(snapshot.level(ground), document.level(ground));
        assert_eq!(
            snapshot.elements().map(|(id, _)| id).collect::<Vec<_>>(),
            document.elements().map(|(id, _)| id).collect::<Vec<_>>()
        );
        assert_eq!(
            snapshot.levels_by_elevation(),
            document.levels_by_elevation()
        );
    }

    /// A deleted element's handle must not resurrect when its arena slot is reused,
    /// or an undo would restore a *different* element into the same reference. This
    /// is the `scene.rs:83` bug, which the model layer is where deletion makes real.
    #[test]
    fn a_reused_slot_does_not_resurrect_a_deleted_element() {
        let mut document = Document::new();
        let wall = document.add_element(ElementClass::Wall);
        document
            .element_mut(wall)
            .expect("live")
            .set_name(Some("Party wall".to_string()));
        assert!(document.remove_element(wall));

        let column = document.add_element(ElementClass::Column);
        assert_ne!(column, wall, "the handle must not be reissued");
        assert!(!document.contains_element(wall));
        assert_eq!(document.element(wall), None);
        assert_eq!(
            document.element(column).map(Element::class),
            Some(ElementClass::Column),
            "the new occupant is reachable only by its own handle"
        );
    }

    /// An element handle and a level handle can wrap the same arena slot, since the
    /// two arenas are separate id spaces. The newtypes are what stop one being used
    /// as the other — this test records that they *do* collide underneath, which is
    /// why the type distinction is load-bearing rather than decorative.
    #[test]
    fn element_and_level_handles_are_separate_id_spaces() {
        let mut document = Document::new();
        let wall = document.add_element(ElementClass::Wall);
        let ground = document.add_level(level("Ground Floor", 0.0));
        assert_eq!(
            wall.entity(),
            ground.entity(),
            "both are the first slot of their own arena"
        );
        // Yet each resolves only in its own arena, and the compiler refuses to
        // substitute one for the other.
        assert!(document.element(wall).is_some());
        assert!(document.level(ground).is_some());
        assert_eq!(document.element_count(), 1);
        assert_eq!(document.level_count(), 1);
    }

    /// `validate` must be able to fail, or the empty reports above prove nothing.
    /// The mutators make these states unreachable from outside, so they are built
    /// here through the crate-private setters that the document itself uses.
    #[test]
    fn validate_detects_an_inconsistent_relation() {
        let (mut document, _, wall, opening) = wall_with_opening();
        assert!(document.validate().is_empty());

        // Break the host's half of the edge.
        document
            .element_mut(wall)
            .expect("live")
            .remove_opening_unchecked(opening);
        assert_eq!(
            document.validate(),
            [ModelIssue::AsymmetricVoid {
                host: wall,
                opening
            }]
        );

        // Break the opening's half instead.
        let (mut document, _, wall, opening) = wall_with_opening();
        document
            .element_mut(opening)
            .expect("live")
            .set_host_unchecked(None);
        assert_eq!(
            document.validate(),
            [ModelIssue::AsymmetricVoid {
                host: wall,
                opening
            }]
        );

        // A duplicate in the host's list.
        let (mut document, _, wall, opening) = wall_with_opening();
        document
            .element_mut(wall)
            .expect("live")
            .push_opening_unchecked(opening);
        assert_eq!(document.validate(), [ModelIssue::DuplicateOpening(wall)]);

        // A non-opening pointed at a host.
        let (mut document, _, wall, _) = wall_with_opening();
        let column = document.add_element(ElementClass::Column);
        document
            .element_mut(column)
            .expect("live")
            .set_host_unchecked(Some(wall));
        let issues = document.validate();
        assert!(issues.contains(&ModelIssue::IllegalVoid {
            host: wall,
            opening: column
        }));

        // A dangling level reference.
        let (mut document, ground, wall, _) = wall_with_opening();
        document.levels.remove(ground.entity());
        assert_eq!(document.validate(), [ModelIssue::DanglingLevel(wall)]);
    }

    /// And a dangling id in either direction of the relation is reported rather
    /// than panicking or being silently skipped.
    #[test]
    fn validate_detects_dangling_relation_ids() {
        let (mut document, _, wall, opening) = wall_with_opening();
        // Remove the host from under the opening, bypassing the cascade.
        document.elements.remove(wall.entity());
        assert_eq!(document.validate(), [ModelIssue::DanglingHost(opening)]);

        let (mut document, _, wall, _) = wall_with_opening();
        let ghost = document.add_element(ElementClass::Opening);
        document.elements.remove(ghost.entity());
        document
            .element_mut(wall)
            .expect("live")
            .push_opening_unchecked(ghost);
        assert!(document
            .validate()
            .contains(&ModelIssue::DanglingOpening(wall)));
    }

    /// Iteration order is a function of the contents, since documents are compared
    /// and will be serialised.
    #[test]
    fn iteration_is_deterministic() {
        let (document, _, _, _) = wall_with_opening();
        let first: Vec<ElementId> = document.elements().map(|(id, _)| id).collect();
        let second: Vec<ElementId> = document.elements().map(|(id, _)| id).collect();
        assert_eq!(first, second);
        assert_eq!(first.len(), document.element_count());
        for id in first {
            assert!(document.contains_element(id));
        }
        let levels: Vec<LevelId> = document.levels().map(|(id, _)| id).collect();
        assert_eq!(levels, document.levels_by_elevation());
    }
}
