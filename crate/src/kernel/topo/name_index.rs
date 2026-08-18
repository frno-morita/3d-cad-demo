//! Resolving a [`PersistentName`] back to a live entity. Task `0.3a`.
//!
//! [`id`](super::id) landed the persistent-naming *type*; this is the
//! *mechanism*. Without it a name is a value nothing can look anything up with —
//! the proof was in `id.rs`'s own regeneration test, which built a `HashMap` by
//! hand to demonstrate the property the scheme exists for. **D25** needs the
//! lookup twice, for parametric hosting and for annotation that survives a
//! rebuild, and Phase 6's booleans need it a third time.
//!
//! # Four decisions worth reading before extending this
//!
//! 1. **Built from the arenas, never maintained incrementally.** [`NameIndex::build`]
//!    walks the four named arenas and is a pure function of them; there is no
//!    `insert` and no `remove`. A stale incremental index — one that still
//!    answers with a handle the arenas have moved on from — is precisely the
//!    failure mode persistent naming exists to prevent, and it is invisible: the
//!    lookup succeeds and returns the wrong entity. So the index is a
//!    **snapshot**, and a mutation invalidates it whole. Rebuilding is
//!    O(n log n) over the named entities and is what "rebuilt after
//!    regeneration" means.
//! 2. **The arena decides an entity's kind; the *role* only decides which arena
//!    is searched.** A face is a face because it lives in the face arena, not
//!    because its name says `NameRole::Face`. The two agree in a valid topology
//!    — that agreement is what `Defect::NameRoleMismatch` checks — and the
//!    typed lookups ([`NameIndex::face`] and its siblings) answer honestly when
//!    they do not, while [`NameIndex::resolve`] dispatches on the role and so
//!    finds nothing. Deriving the kind from the role instead would make the
//!    index quietly disagree with the arenas about what exists.
//! 3. **A name carried twice in one arena resolves to neither.** Picking the
//!    first, or the last, would be a guess presented as an answer — the same
//!    reason `FaceSet::new` refuses rather than truncates. The colliding
//!    entities stay reachable through [`NameIndex::faces_named`] and are
//!    reported by [`NameIndex::collisions`], because a naming scheme that has
//!    started aliasing is a defect someone must be able to see.
//! 4. **`BTreeMap`, keyed by the whole name.** Deterministic iteration, so two
//!    runs report collisions in one order (the reason `edge_adjacency` is a
//!    `BTreeMap` too); and the container needs only `Ord`, so it assumes
//!    nothing about the key's size or `Copy`-ness. That is the **D12** room the
//!    row was filed with: `NameRole`'s arity is a bounded `FaceSet` today
//!    (**D27**) and gains a disambiguating ordinal later, so the *key* is
//!    expected to change and the index is not.
//!
//! Loops are absent because they carry no name at all — see
//! [`entity`](super::entity)'s third shape decision. Shells were absent for
//! the same reason until `Shell::open` made an **open** shell nameable
//! (`TOOL-421`): this module gained the fifth map that sentence reserved, and
//! [`EntityRef`] already had the variant. Only *named* shells are indexed —
//! the anonymous closed shells under every solid stay out, so a document of
//! ordinary solids indexes exactly what it did before.
//!
//! **`Body` names two arenas since that change**, and [`NameIndex::resolve`]
//! keeps decision 2 honest across the pair: a solid body and a sheet body are
//! both `NameRole::Body`, so the role alone no longer picks one arena. The
//! lookup answers when exactly one of the two arenas carries the name and
//! declines when both do — the same refusal-over-guessing rule decision 3
//! applies within an arena, applied across two. The typed lookups
//! ([`NameIndex::solid`], [`NameIndex::shell`]) still answer each side
//! honestly.

use super::entity::{Edge, Face, Shell, Solid, Vertex};
use super::handle::{EdgeId, FaceId, ShellId, SolidId, TopoHandle, VertexId};
use super::id::{NameRole, PersistentName};
use super::store::Arena;
use super::topology::Topology;
use super::validate::EntityRef;
use std::collections::btree_map::Entry as MapEntry;
use std::collections::BTreeMap;

/// One name carried by more than one entity of one kind.
///
/// Reported rather than resolved: see decision 3 in the module docs. All the
/// entities are of one kind, since the four arenas are indexed separately — two
/// entities of *different* kinds sharing a name is not a collision, and a body
/// and its top face routinely do in a topology built by one feature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Collision {
    /// The name more than one entity carries.
    pub name: PersistentName,
    /// The entities carrying it, in arena order. Always at least two.
    pub entities: Vec<EntityRef>,
}

/// Every [`PersistentName`] in a [`Topology`], mapped back to the entity that
/// carries it.
///
/// Built by [`NameIndex::build`] and invalidated by any mutation of the
/// topology it was built from — it holds handles, and handles go dead.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NameIndex {
    solids: BTreeMap<PersistentName, Entries<SolidId>>,
    /// The fifth map (`TOOL-421`): open shell roots, by the body name each
    /// carries. Closed shells are anonymous and absent.
    shells: BTreeMap<PersistentName, Entries<ShellId>>,
    faces: BTreeMap<PersistentName, Entries<FaceId>>,
    edges: BTreeMap<PersistentName, Entries<EdgeId>>,
    vertices: BTreeMap<PersistentName, Entries<VertexId>>,
}

impl NameIndex {
    /// Index every named entity in `topo`.
    ///
    /// Reads the arenas directly rather than walking down from the solids, so an
    /// entity no root reaches is indexed too. That is deliberate: `remove_solid`
    /// leaves rootless entities alone by construction, and an index that
    /// silently disagreed with `Topology::vertex` about what exists would be a
    /// second answer to "is this alive?".
    pub fn build(topo: &Topology) -> Self {
        Self {
            solids: index_by_name(topo.solids(), Solid::name),
            shells: index_by_optional_name(topo.shells(), Shell::name),
            faces: index_by_name(topo.faces(), Face::name),
            edges: index_by_name(topo.edges(), Edge::name),
            vertices: index_by_name(topo.vertices(), Vertex::name),
        }
    }

    /// The entity `name` refers to, whatever its kind.
    ///
    /// The kind-agnostic form, for a caller that stored a name and not what it
    /// pointed at. The **role** picks the arena — `Body` a solid, `Face` a face,
    /// and so on — so an entity whose name disagrees with the arena it lives in
    /// is not reachable here. That disagreement is `Defect::NameRoleMismatch`,
    /// and a caller that wants it anyway asks the arena directly with
    /// [`NameIndex::face`] and its siblings.
    ///
    /// `None` if no entity carries the name, or more than one does.
    pub fn resolve(&self, name: PersistentName) -> Option<EntityRef> {
        // Rest patterns on the two struct variants, for the reason
        // `validate::check_edge_name` states: D27's named extension is a field
        // addition, and `{ .. }` is what keeps it free at this site.
        match name.role() {
            // `Body` is the one role naming two arenas — a solid body or a
            // sheet body (an open shell root, `TOOL-421`). Presence decides,
            // not uniqueness: a name present in both arenas is declined even
            // when one side is itself aliased, because answering with the
            // resolvable side would be choosing between kinds — the guess
            // this module exists to refuse (module doc, decision 3, applied
            // across arenas).
            NameRole::Body => {
                let in_solids = !self.solids_named(name).is_empty();
                let in_shells = !self.shells_named(name).is_empty();
                match (in_solids, in_shells) {
                    (true, false) => self.solid(name).map(EntityRef::Solid),
                    (false, true) => self.shell(name).map(EntityRef::Shell),
                    _ => None,
                }
            }
            NameRole::Face(_) => self.face(name).map(EntityRef::Face),
            NameRole::Edge { .. } => self.edge(name).map(EntityRef::Edge),
            NameRole::Vertex { .. } => self.vertex(name).map(EntityRef::Vertex),
        }
    }

    /// The one solid carrying `name`, if exactly one does.
    pub fn solid(&self, name: PersistentName) -> Option<SolidId> {
        self.solids.get(&name)?.one()
    }

    /// The one **named** shell carrying `name`, if exactly one does — a sheet
    /// body root; closed shells are anonymous and never found here.
    pub fn shell(&self, name: PersistentName) -> Option<ShellId> {
        self.shells.get(&name)?.one()
    }

    /// The one face carrying `name`, if exactly one does.
    pub fn face(&self, name: PersistentName) -> Option<FaceId> {
        self.faces.get(&name)?.one()
    }

    /// The one edge carrying `name`, if exactly one does.
    pub fn edge(&self, name: PersistentName) -> Option<EdgeId> {
        self.edges.get(&name)?.one()
    }

    /// The one vertex carrying `name`, if exactly one does.
    pub fn vertex(&self, name: PersistentName) -> Option<VertexId> {
        self.vertices.get(&name)?.one()
    }

    /// Every solid carrying `name`, in arena order.
    ///
    /// Empty, one, or — when the naming scheme has aliased — more. This and its
    /// three siblings are how a caller sees what [`NameIndex::solid`] refuses to
    /// choose between.
    pub fn solids_named(&self, name: PersistentName) -> &[SolidId] {
        self.solids.get(&name).map_or(&[], Entries::all)
    }

    /// Every **named** shell carrying `name`, in arena order.
    pub fn shells_named(&self, name: PersistentName) -> &[ShellId] {
        self.shells.get(&name).map_or(&[], Entries::all)
    }

    /// Every face carrying `name`, in arena order.
    pub fn faces_named(&self, name: PersistentName) -> &[FaceId] {
        self.faces.get(&name).map_or(&[], Entries::all)
    }

    /// Every edge carrying `name`, in arena order.
    pub fn edges_named(&self, name: PersistentName) -> &[EdgeId] {
        self.edges.get(&name).map_or(&[], Entries::all)
    }

    /// Every vertex carrying `name`, in arena order.
    pub fn vertices_named(&self, name: PersistentName) -> &[VertexId] {
        self.vertices.get(&name).map_or(&[], Entries::all)
    }

    /// Every aliased name, in downward entity order: solids first, then named
    /// shells, faces, edges and vertices.
    ///
    /// Empty for a topology whose names are what they claim to be, which is what
    /// makes this the honest report rather than a debugging aid: a non-empty
    /// answer means some stored reference cannot be resolved at all, and the
    /// feature that minted the names is where the bug is.
    ///
    /// Computed on demand, in `BTreeMap` order within each kind, so two calls —
    /// and two runs — agree.
    pub fn collisions(&self) -> Vec<Collision> {
        let mut out = Vec::new();
        collect_collisions(&self.solids, EntityRef::Solid, &mut out);
        collect_collisions(&self.shells, EntityRef::Shell, &mut out);
        collect_collisions(&self.faces, EntityRef::Face, &mut out);
        collect_collisions(&self.edges, EntityRef::Edge, &mut out);
        collect_collisions(&self.vertices, EntityRef::Vertex, &mut out);
        out
    }

    /// How many entities are reachable by name.
    ///
    /// Aliased names count for nothing, because nothing can be reached through
    /// them — so this equals the number of named entities exactly when naming is
    /// injective, which is the property every consumer depends on.
    pub fn len(&self) -> usize {
        resolvable(&self.solids)
            + resolvable(&self.shells)
            + resolvable(&self.faces)
            + resolvable(&self.edges)
            + resolvable(&self.vertices)
    }

    /// Whether nothing at all can be resolved — an empty topology, or one whose
    /// every name is aliased.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// The entities one name was found on: one in the case the scheme promises,
/// more when it has been broken.
///
/// `One` is not a one-element `Vec` because the common case is every entity in
/// the document, and a per-entity heap allocation to store a single handle would
/// be paid on every rebuild.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Entries<I> {
    One(I),
    Many(Vec<I>),
}

impl<I: Copy> Entries<I> {
    /// Record another entity under the same name.
    fn push(&mut self, id: I) {
        match self {
            Self::One(first) => *self = Self::Many(vec![*first, id]),
            Self::Many(ids) => ids.push(id),
        }
    }

    /// The entity, if the name is not aliased.
    fn one(&self) -> Option<I> {
        match self {
            Self::One(id) => Some(*id),
            Self::Many(_) => None,
        }
    }

    /// Every entity found under the name, in arena order.
    fn all(&self) -> &[I] {
        match self {
            Self::One(id) => std::slice::from_ref(id),
            Self::Many(ids) => ids,
        }
    }
}

/// Index one arena by the name each of its records carries.
///
/// Generic over the handle and the record so the four arenas share one
/// implementation — `Arena` already issues typed handles, so there is no way for
/// a face to end up in the vertex map.
fn index_by_name<I: TopoHandle, T>(
    arena: &Arena<I, T>,
    name_of: impl Fn(&T) -> PersistentName,
) -> BTreeMap<PersistentName, Entries<I>> {
    index_by_optional_name(arena, |value| Some(name_of(value)))
}

/// [`index_by_name`] for an arena whose records are only *sometimes* named —
/// shells, where an open root carries a body name and a closed shell carries
/// none. An anonymous record is simply not indexed, which is the honest
/// reading: there is no name to resolve it by.
fn index_by_optional_name<I: TopoHandle, T>(
    arena: &Arena<I, T>,
    name_of: impl Fn(&T) -> Option<PersistentName>,
) -> BTreeMap<PersistentName, Entries<I>> {
    let mut out = BTreeMap::new();
    for (id, value) in arena.iter() {
        let Some(name) = name_of(value) else {
            continue;
        };
        match out.entry(name) {
            MapEntry::Vacant(slot) => {
                slot.insert(Entries::One(id));
            }
            MapEntry::Occupied(mut slot) => slot.get_mut().push(id),
        }
    }
    out
}

/// Append one kind's aliased names to `out`.
fn collect_collisions<I: TopoHandle>(
    map: &BTreeMap<PersistentName, Entries<I>>,
    wrap: fn(I) -> EntityRef,
    out: &mut Vec<Collision>,
) {
    for (&name, entries) in map {
        if let Entries::Many(ids) = entries {
            out.push(Collision {
                name,
                entities: ids.iter().copied().map(wrap).collect(),
            });
        }
    }
}

/// How many of one kind's names resolve to exactly one entity.
fn resolvable<I>(map: &BTreeMap<PersistentName, Entries<I>>) -> usize {
    map.values()
        .filter(|entries| matches!(entries, Entries::One(_)))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::topo::id::{CapEnd, FaceRole, FeatureId};
    use crate::kernel::topo::test_shapes::{
        add_prism, box_solid, box_with_void, holed_prism, prism, rectangle, unit_square,
    };
    use glam::{DVec2, DVec3};

    fn body(feature: u32) -> PersistentName {
        PersistentName::new(FeatureId::new(feature), NameRole::Body)
    }

    /// The L-plan mass from the verification gate, as a profile.
    fn l_plan() -> Vec<DVec2> {
        vec![
            DVec2::new(0.0, 0.0),
            DVec2::new(6.0, 0.0),
            DVec2::new(6.0, 2.0),
            DVec2::new(2.0, 2.0),
            DVec2::new(2.0, 5.0),
            DVec2::new(0.0, 5.0),
        ]
    }

    /// **The property the whole scheme rests on**: over the four named arenas,
    /// "the name of" is injective. So the index holds exactly one entry per
    /// named entity, and every entity answers to its own name — stated as a
    /// count, because a lookup loop alone would still pass if two entities had
    /// merged into one entry and the second were unreachable.
    fn assert_naming_is_injective(topo: &Topology) {
        let index = NameIndex::build(topo);
        assert!(
            index.collisions().is_empty(),
            "aliased names: {:?}",
            index.collisions()
        );

        let named =
            topo.solids().len() + topo.faces().len() + topo.edges().len() + topo.vertices().len();
        assert_eq!(index.len(), named, "one resolvable name per named entity");

        for (id, solid) in topo.solids().iter() {
            assert_eq!(index.resolve(solid.name()), Some(EntityRef::Solid(id)));
            assert_eq!(index.solid(solid.name()), Some(id));
        }
        for (id, face) in topo.faces().iter() {
            assert_eq!(index.resolve(face.name()), Some(EntityRef::Face(id)));
            assert_eq!(index.faces_named(face.name()), &[id]);
        }
        for (id, edge) in topo.edges().iter() {
            assert_eq!(index.resolve(edge.name()), Some(EntityRef::Edge(id)));
        }
        for (id, vertex) in topo.vertices().iter() {
            assert_eq!(index.resolve(vertex.name()), Some(EntityRef::Vertex(id)));
        }
    }

    /// Every entity a real fixture builds is reachable by its own name, across
    /// the shapes that exercise every naming path: a box, a genus-1 prism whose
    /// hole ring continues the boundary's `profile_edge` ordinals, a solid with
    /// a void built by a second feature, and the concave L-plan.
    #[test]
    fn every_named_entity_is_reachable_by_its_name() {
        assert_naming_is_injective(&box_solid(3.0, 5.0, 7.0).0);
        assert_naming_is_injective(&holed_prism().0);
        assert_naming_is_injective(&box_with_void().0);
        assert_naming_is_injective(&prism(&l_plan(), &[], 3.0).0);
    }

    /// A box: 1 body + 6 faces + 12 edges + 8 vertices. The same 27 distinct
    /// derivations `id.rs` counts, now reachable rather than merely distinct.
    #[test]
    fn a_box_is_twenty_seven_resolvable_names() {
        let (topo, solid) = box_solid(1.0, 1.0, 1.0);
        let index = NameIndex::build(&topo);
        assert_eq!(index.len(), 27);
        assert!(!index.is_empty());

        let top = PersistentName::new(
            FeatureId::new(1),
            NameRole::Face(FaceRole::Cap(CapEnd::End)),
        );
        let cap = index.face(top).expect("the box has a far cap");
        assert_eq!(index.resolve(top), Some(EntityRef::Face(cap)));
        assert_eq!(topo.face(cap).expect("live").name(), top);
        assert_eq!(index.resolve(body(1)), Some(EntityRef::Solid(solid)));
    }

    /// The same prism, built into a topology whose slots have all been issued
    /// and freed once — so the real build reuses every slot at an advanced
    /// generation and **no entity lands on the id a fresh build would give it**.
    fn rebuilt_prism(profile: &[DVec2], height: f64) -> (Topology, SolidId) {
        fn add_body(topo: &mut Topology, profile: &[DVec2], height: f64, feature: u32) -> SolidId {
            let parts = add_prism(topo, &[profile], 0.0, height, feature, false);
            let shell = topo.add_shell(parts.faces).expect("live faces");
            topo.add_solid(shell, vec![], body(feature))
                .expect("live shell")
        }

        let mut topo = Topology::new();
        let scratch = add_body(&mut topo, profile, height, 99);
        assert!(topo.remove_solid(scratch), "frees every slot it used");
        let solid = add_body(&mut topo, profile, height, 1);
        (topo, solid)
    }

    /// **The reason this module exists.** A rebuild reassigns arena slots, so a
    /// reference held by id points at nothing or at the wrong entity; held by
    /// name it must still resolve, and to the entity with the same derivation.
    ///
    /// Asserted as a bijection between the two builds — same names, none
    /// missing, none aliased — with `assert_ne!` on every id to keep the test
    /// from passing vacuously against a rebuild that happened not to move
    /// anything.
    #[test]
    fn a_rebuild_that_moves_every_arena_slot_resolves_to_the_same_entities() {
        let profile = rectangle(DVec2::ZERO, DVec2::new(3.0, 2.0));
        let (first, first_solid) = prism(&profile, &[], 4.0);
        let (second, second_solid) = rebuilt_prism(&profile, 4.0);

        let before = NameIndex::build(&first);
        let after = NameIndex::build(&second);
        assert_eq!(before.len(), 27);
        assert_eq!(
            after.len(),
            before.len(),
            "the same names, either way round"
        );

        for (id, vertex) in first.vertices().iter() {
            let moved = after
                .vertex(vertex.name())
                .expect("the name carried across");
            assert_ne!(moved, id, "the id must not be assumed stable");
            assert_eq!(
                second.vertex(moved).expect("live").point(),
                vertex.point(),
                "and it must be the same corner"
            );
        }
        for (id, edge) in first.edges().iter() {
            let moved = after.edge(edge.name()).expect("the name carried across");
            assert_ne!(moved, id);
            let ends = |topo: &Topology, edge: &Edge| {
                (
                    topo.vertex(edge.start()).expect("live").point(),
                    topo.vertex(edge.end()).expect("live").point(),
                )
            };
            assert_eq!(
                ends(&second, second.edge(moved).expect("live")),
                ends(&first, edge)
            );
        }
        for (id, face) in first.faces().iter() {
            let moved = after.face(face.name()).expect("the name carried across");
            assert_ne!(moved, id);
            assert_eq!(
                second.face(moved).expect("live").normal(0.0, 0.0),
                face.normal(0.0, 0.0)
            );
        }

        let name = first.solid(first_solid).expect("live").name();
        assert_eq!(after.solid(name), Some(second_solid));
        assert_ne!(second_solid, first_solid);
        assert!((second.solid_volume(second_solid).expect("live") - 24.0).abs() < 1e-12);
    }

    /// The index is a **snapshot**, and the failure mode it is built to avoid is
    /// the one an incremental index would have: still answering, with a handle
    /// the arenas have moved on from. Generational handles make that detectable
    /// rather than silent, and rebuilding is the whole mechanism.
    #[test]
    fn the_index_is_a_snapshot_and_a_rebuild_is_how_it_keeps_up() {
        let (mut topo, solid) = box_solid(1.0, 1.0, 1.0);
        let stale = NameIndex::build(&topo);
        assert_eq!(stale.resolve(body(1)), Some(EntityRef::Solid(solid)));

        assert!(topo.remove_solid(solid));
        assert_eq!(
            stale.solid(body(1)),
            Some(solid),
            "the snapshot still answers"
        );
        assert!(
            topo.solid(solid).is_none(),
            "with a handle that is now dead"
        );

        let fresh = NameIndex::build(&topo);
        assert_eq!(fresh.resolve(body(1)), None);
        assert!(fresh.is_empty());
        assert_eq!(
            fresh,
            NameIndex::default(),
            "an empty topology names nothing"
        );
    }

    /// Two entities of one kind under one name resolve to **neither**. Choosing
    /// between them would be a guess returned as an answer; the alternative is
    /// that the caller learns the scheme has aliased, which it can only do if
    /// the lookup declines.
    ///
    /// `unit_square` is the fixture that does it: four vertices and four edges
    /// all named `Body`, since it exists to test traversal and not naming.
    #[test]
    fn a_name_carried_twice_in_one_arena_resolves_to_neither() {
        let (topo, _) = unit_square();
        let index = NameIndex::build(&topo);

        assert_eq!(index.vertex(body(1)), None, "four vertices carry it");
        assert_eq!(index.edge(body(1)), None, "and four edges");
        assert_eq!(index.resolve(body(1)), None);
        assert_eq!(index.len(), 0);
        assert!(index.is_empty(), "nothing here can be reached by name");

        assert_eq!(index.vertices_named(body(1)).len(), 4);
        assert_eq!(index.edges_named(body(1)).len(), 4);
        assert_eq!(
            index.vertices_named(body(1)),
            topo.vertices().ids().collect::<Vec<_>>(),
            "reported in arena order"
        );

        let collisions = index.collisions();
        assert_eq!(collisions.len(), 2, "one per kind, not one per entity");
        assert_eq!(collisions[0].name, body(1));
        assert!(
            matches!(collisions[0].entities[0], EntityRef::Edge(_)),
            "edges before vertices, deterministically"
        );
        assert_eq!(collisions[0].entities.len(), 4);
        assert!(matches!(collisions[1].entities[0], EntityRef::Vertex(_)));
    }

    /// Two entities of *different* kinds under one name are not a collision, and
    /// must not be treated as one: a body and a vertex are looked up in
    /// different arenas, so neither shadows the other.
    #[test]
    fn one_name_on_two_kinds_is_not_a_collision() {
        let (mut topo, solid) = box_solid(1.0, 1.0, 1.0);
        let stray = topo.add_vertex(DVec3::splat(9.0), body(1));

        let index = NameIndex::build(&topo);
        assert!(index.collisions().is_empty());
        assert_eq!(index.solid(body(1)), Some(solid));
        assert_eq!(
            index.vertex(body(1)),
            Some(stray),
            "a rootless entity is indexed too"
        );
        assert_eq!(index.len(), 28, "the box's 27, plus the stray");
    }

    /// The kind comes from the arena; the role only picks which arena `resolve`
    /// searches. A vertex mislabelled `Body` is therefore found by the typed
    /// lookup and not by `resolve` — the disagreement `Defect::NameRoleMismatch`
    /// exists to report, which this module reports by declining rather than by
    /// inventing an entity of the kind the name claims.
    #[test]
    fn the_arena_decides_the_kind_and_the_role_decides_the_lookup() {
        let mut topo = Topology::new();
        let mislabelled = body(1);
        let vertex = topo.add_vertex(DVec3::ZERO, mislabelled);

        let index = NameIndex::build(&topo);
        assert_eq!(index.vertex(mislabelled), Some(vertex));
        assert_eq!(index.solid(mislabelled), None, "there is no solid");
        assert_eq!(index.resolve(mislabelled), None, "the role says solid");
        assert_eq!(index.len(), 1, "it is indexed, just not under that role");
    }

    /// Names are scoped by feature, so a void built by its own feature does not
    /// alias the body it sits in — both prisms have a `Cap(End)` face, and they
    /// are two names.
    #[test]
    fn two_features_producing_the_same_derivation_stay_two_entities() {
        let (topo, _) = box_with_void();
        let index = NameIndex::build(&topo);
        assert!(index.collisions().is_empty());
        assert_eq!(
            index.len(),
            1 + 12 + 24 + 16,
            "two prisms' worth, plus a body"
        );

        let cap = |feature: u32| {
            PersistentName::new(
                FeatureId::new(feature),
                NameRole::Face(FaceRole::Cap(CapEnd::End)),
            )
        };
        let solid_cap = index.face(cap(1)).expect("the body's far cap");
        let void_cap = index.face(cap(2)).expect("the cavity's far cap");
        assert_ne!(solid_cap, void_cap);
        assert_eq!(index.resolve(cap(1)), Some(EntityRef::Face(solid_cap)));
        assert_ne!(
            topo.face(solid_cap).expect("live").normal(0.0, 0.0),
            topo.face(void_cap).expect("live").normal(0.0, 0.0),
            "the void's normals point into the cavity"
        );
    }

    /// A name nothing carries resolves to nothing, through every accessor —
    /// including one whose *role* matches entities that do exist.
    #[test]
    fn a_name_no_entity_carries_resolves_to_nothing() {
        let (topo, _) = box_solid(1.0, 1.0, 1.0);
        let index = NameIndex::build(&topo);
        let stranger = body(77);

        assert_eq!(index.resolve(stranger), None);
        assert_eq!(index.solid(stranger), None);
        assert!(index.solids_named(stranger).is_empty());
        assert!(index.faces_named(stranger).is_empty());
        assert!(index.edges_named(stranger).is_empty());
        assert!(index.vertices_named(stranger).is_empty());
        assert!(index.collisions().is_empty());
    }

    /// Building is a pure function of the arenas, so two builds over one
    /// topology are one index — the property that makes "rebuild after
    /// regeneration" a complete instruction.
    #[test]
    fn building_twice_over_one_topology_gives_one_index() {
        let (topo, _) = holed_prism();
        assert_eq!(NameIndex::build(&topo), NameIndex::build(&topo));
        assert_eq!(NameIndex::build(&Topology::new()), NameIndex::default());
    }

    /// A face for a sheet-body fixture. Geometry is irrelevant to the index;
    /// what matters is that no two entities of one kind share a name, so each
    /// takes its own feature from `base` up (four consumed).
    fn bare_face(topo: &mut Topology, base: u32) -> crate::kernel::topo::FaceId {
        use crate::kernel::geom::{Line3, Plane};
        use crate::kernel::tol::Tolerance;
        use crate::kernel::topo::carrier::{Curve, Surface};
        use crate::kernel::topo::entity::{EdgeUse, Orientation};

        let a = topo.add_vertex(DVec3::ZERO, body(base));
        let b = topo.add_vertex(DVec3::X, body(base + 1));
        let edge = topo
            .add_edge(
                a,
                b,
                Curve::Line(Line3::new(DVec3::ZERO, DVec3::X)),
                body(base + 2),
            )
            .expect("live vertices");
        let boundary = topo
            .add_loop(vec![EdgeUse::new(edge, Orientation::Forward)])
            .expect("live edge");
        let plane = Surface::Plane(
            Plane::new(DVec3::ZERO, DVec3::X, DVec3::Y, &Tolerance::default())
                .expect("independent axes"),
        );
        topo.add_face(
            plane,
            Orientation::Forward,
            boundary,
            vec![],
            body(base + 3),
        )
        .expect("live loop")
    }

    /// **The fifth map** (`TOOL-421`): an open shell root is reachable by its
    /// body name — through the typed lookup and through `resolve` — while the
    /// anonymous closed shells under every solid stay unindexed, so a document
    /// of ordinary solids counts exactly what it did before.
    #[test]
    fn a_sheet_body_resolves_by_its_body_name() {
        let (mut topo, solid) = box_solid(1.0, 1.0, 1.0);
        let sheet_name = body(2);
        let face = bare_face(&mut topo, 90);
        let sheet = topo.add_open_shell(vec![face], sheet_name).expect("live");

        let index = NameIndex::build(&topo);
        assert_eq!(index.shell(sheet_name), Some(sheet));
        assert_eq!(index.resolve(sheet_name), Some(EntityRef::Shell(sheet)));
        assert_eq!(index.shells_named(sheet_name), &[sheet]);
        assert!(index.collisions().is_empty());
        // The box's 27, plus the sheet's shell and the four entities minted
        // under it — every one resolvable, so the count says the fifth map
        // adds entries without disturbing the other four.
        assert_eq!(index.len(), 27 + 5);
        assert_eq!(index.solid(body(1)), Some(solid), "the solid is untouched");

        // The closed shell under the solid is anonymous: nothing indexes it.
        let boundary = topo.solid(solid).expect("live").outer();
        assert!(index.shells_named(body(1)).is_empty());
        assert_ne!(index.resolve(body(1)), Some(EntityRef::Shell(boundary)));
    }

    /// `Body` names two arenas since `TOOL-421`, and `resolve` refuses to
    /// choose between them: a name present on a solid *and* a shell answers
    /// `None` — presence, not uniqueness, is the test — while the typed
    /// lookups answer each side and `collisions` stays per kind (a solid and
    /// a shell under one name are not a collision, exactly as a body and a
    /// vertex never were).
    #[test]
    fn a_body_name_on_both_kinds_is_refused_not_guessed() {
        let (mut topo, solid) = box_solid(1.0, 1.0, 1.0);
        let shared = body(1); // the solid's own name, reused for the sheet
        let face = bare_face(&mut topo, 90);
        let sheet = topo.add_open_shell(vec![face], shared).expect("live");

        let index = NameIndex::build(&topo);
        assert_eq!(index.resolve(shared), None, "two kinds carry it");
        assert_eq!(
            index.solid(shared),
            Some(solid),
            "typed lookups still answer"
        );
        assert_eq!(index.shell(shared), Some(sheet));
        assert!(
            index.collisions().is_empty(),
            "cross-kind sharing is not a collision"
        );
    }

    /// Two sheets under one name are the ordinary within-kind collision: the
    /// lookup declines, the report names both shells, and the entities stay
    /// reachable through `shells_named`.
    #[test]
    fn two_sheets_under_one_name_collide_like_any_kind() {
        let mut topo = Topology::new();
        let name = body(3);
        let face = bare_face(&mut topo, 90);
        let first = topo.add_open_shell(vec![face], name).expect("live");
        let second = topo.add_open_shell(vec![face], name).expect("live");

        let index = NameIndex::build(&topo);
        assert_eq!(index.shell(name), None);
        assert_eq!(index.resolve(name), None);
        assert_eq!(index.shells_named(name), &[first, second]);
        let collisions = index.collisions();
        assert!(
            collisions.iter().any(|c| c.name == name
                && c.entities == vec![EntityRef::Shell(first), EntityRef::Shell(second)]),
            "the aliased shells are reported: {collisions:?}"
        );
    }
}
