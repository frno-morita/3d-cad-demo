//! Building elements and their IFC-aligned classification. Task `0.6`.
//!
//! An [`Element`] is the semantic half of an object: what it *is* (a wall, a slab),
//! which level it belongs to, what properties it carries, and which solid in the
//! kernel realises it. The geometry itself stays in `kernel::topo` — the two are
//! joined by id, never by containment, so a rebuild of the geometry does not
//! rewrite the semantics and a property edit does not invalidate a tessellation.
//!
//! The **voiding relation** (`Opening -> host`) is modelled here and now, as
//! `PLAN.md` requires, even though the boolean that realises it geometrically is
//! Phase 6. That ordering is deliberate: IFC keeps the relationship
//! (`IfcRelVoidsElement`) separate from the subtraction, so an opening is a
//! first-class element with a position and properties whether or not the hole has
//! been cut yet. Modelling it later would mean rewriting every element that had
//! meanwhile been given an ad-hoc "has a hole" flag.
//!
//! The relation's *consistency* is [`super::Document`]'s responsibility, not this
//! type's: [`Element::host`] and [`Element::openings`] are two views of one edge,
//! and only the document can see both endpoints. That is why the setters are
//! crate-private.

use crate::kernel::topo::id::EntityId;

use super::property::PropertySet;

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
    /// `IfcBuildingElementProxy` — classified as nothing more specific.
    Generic,
}

impl ElementClass {
    /// Every class. Adding a variant without extending this makes the exhaustive
    /// tests fail, which is the intent.
    pub const ALL: [Self; 8] = [
        Self::Wall,
        Self::Slab,
        Self::Column,
        Self::Beam,
        Self::Roof,
        Self::Opening,
        Self::Space,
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
    pub const fn can_host_openings(&self) -> bool {
        self.is_physical()
    }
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
    solid: Option<EntityId>,
    host: Option<super::ElementId>,
    openings: Vec<super::ElementId>,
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
    pub const fn new(class: ElementClass) -> Self {
        Self {
            class,
            name: None,
            level: None,
            solid: None,
            host: None,
            openings: Vec::new(),
            property_sets: Vec::new(),
        }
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

    /// The user-facing name, if it has one.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Set or clear the name. Names are labels, never identity — identity is the
    /// [`super::ElementId`].
    pub fn set_name(&mut self, name: Option<String>) {
        self.name = name;
    }

    /// The level this element belongs to, if assigned.
    pub const fn level(&self) -> Option<super::LevelId> {
        self.level
    }

    /// The kernel solid that realises this element, if it has geometry yet.
    ///
    /// A raw [`EntityId`] rather than a newtype: this indexes task `0.4`'s solid
    /// arena, whose id space the model deliberately does not resolve or validate. If
    /// `0.4` introduces its own `SolidId` newtype, this field's type follows it —
    /// that is an additive change on their side, not a decision this module should
    /// pre-empt.
    pub const fn solid(&self) -> Option<EntityId> {
        self.solid
    }

    /// Attach or detach the kernel solid.
    pub fn set_solid(&mut self, solid: Option<EntityId>) {
        self.solid = solid;
    }

    /// The element this one voids, for an [`ElementClass::Opening`]. `None` for
    /// everything else.
    pub const fn host(&self) -> Option<super::ElementId> {
        self.host
    }

    /// The openings voiding this element, in the order they were added.
    pub fn openings(&self) -> &[super::ElementId] {
        &self.openings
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

    // -- crate-private mutators for relations the document owns ---------------
    //
    // The voiding relation and the level reference are edges between entities, and
    // an edge cannot be maintained from one end. `Document` validates the other
    // endpoint and keeps both directions in step; exposing these would make it
    // possible to point an element at a level that does not exist, or to give an
    // opening a host that has never heard of it.

    pub(super) fn set_level_unchecked(&mut self, level: Option<super::LevelId>) {
        self.level = level;
    }

    pub(super) fn set_host_unchecked(&mut self, host: Option<super::ElementId>) {
        self.host = host;
    }

    pub(super) fn push_opening_unchecked(&mut self, opening: super::ElementId) {
        self.openings.push(opening);
    }

    pub(super) fn remove_opening_unchecked(&mut self, opening: super::ElementId) {
        self.openings.retain(|held| *held != opening);
    }

    pub(super) fn take_openings_unchecked(&mut self) -> Vec<super::ElementId> {
        std::mem::take(&mut self.openings)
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn a_new_element_has_a_class_and_nothing_else() {
        let wall = Element::new(ElementClass::Wall);
        assert_eq!(wall.class(), ElementClass::Wall);
        assert_eq!(wall.name(), None);
        assert_eq!(wall.level(), None);
        assert_eq!(wall.solid(), None);
        assert_eq!(wall.host(), None);
        assert!(wall.openings().is_empty());
        assert!(wall.property_sets().is_empty());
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
            ElementClass::Generic,
        ] {
            assert!(
                class.is_physical() && class.can_host_openings(),
                "{class:?}"
            );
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

    /// Geometry is referenced, not owned: attaching or replacing a solid must not
    /// disturb the semantics, which is what lets the geometry be rebuilt without
    /// touching the model.
    #[test]
    fn attaching_geometry_leaves_the_semantics_untouched() {
        let mut wall = Element::new(ElementClass::Wall);
        wall.set_name(Some("Party wall".to_string()));
        wall.add_property_set(PropertySet::new("Pset_WallCommon"));
        let before = wall.clone();

        wall.set_solid(Some(EntityId::new(4, 0)));
        assert_eq!(wall.solid(), Some(EntityId::new(4, 0)));
        // A regeneration hands back a different arena slot; nothing else moves.
        wall.set_solid(Some(EntityId::new(11, 3)));
        assert_eq!(wall.solid(), Some(EntityId::new(11, 3)));
        assert_eq!(wall.name(), before.name());
        assert_eq!(wall.class(), before.class());
        assert_eq!(wall.property_sets(), before.property_sets());

        wall.set_solid(None);
        assert_eq!(wall, before);
    }
}
