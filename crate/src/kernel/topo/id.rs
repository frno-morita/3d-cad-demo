//! Entity identity. [`EntityId`] and [`FeatureId`] are landed **real and frozen**
//! by `SETUP-2` (**D10**); `PersistentName` is task `0.3`.
//!
//! Two layers, and both are needed — building only the arena is building the bug
//! that hobbled FreeCAD's topological naming:
//!
//! 1. [`EntityId`] — a generational arena handle. Cheap, `Copy`, and stable only
//!    within one document session.
//! 2. `PersistentName` (task `0.3`) — a *derivation-based* name that survives
//!    regeneration, e.g. "the side wall face produced by feature 7". This is what
//!    lets a feature reference a face that no longer has the same arena slot.
//!
//! Entities reference each other by id, never by index or `Rc<RefCell<>>`
//! (`AGENTS.md` invariant 7), so arenas snapshot cleanly for undo and serialise
//! without cycles.

/// Generational handle into an entity arena.
///
/// Deliberately dumb: a plain `(index, generation)` pair with no allocation or
/// recycling policy, so the arena in task `0.4` owns those decisions. The public
/// API is frozen at `new` / `index` / `generation` precisely to keep the frozen
/// surface small — a smaller contract constrains `0.4` less.
///
/// The generation is what makes deletion safe. Reusing an arena slot bumps its
/// generation, so a handle retained across the deletion compares unequal to the
/// new occupant instead of silently aliasing it. That is the bug the current
/// `Vec`-index scheme in `scene.rs:83` has today.
///
/// If typed ids turn out to be wanted (`VertexId`, `FaceId`), add newtypes over
/// this — `struct VertexId(EntityId)` — rather than making `EntityId` generic.
/// That is a purely additive change and does not touch this frozen API.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EntityId {
    index: u32,
    generation: u32,
}

impl EntityId {
    /// Construct a handle. Arena code owns what the values mean.
    pub const fn new(index: u32, generation: u32) -> Self {
        Self { index, generation }
    }

    /// Slot within the arena.
    pub const fn index(&self) -> u32 {
        self.index
    }

    /// Generation of the slot at the time this handle was issued.
    pub const fn generation(&self) -> u32 {
        self.generation
    }
}

/// Identifies the modelling operation that produced an entity.
///
/// Landed here because `PersistentName` is defined in terms of it and both `0.3`
/// and the feature history need to agree on the type. The numbering scheme is the
/// history's business, not this module's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FeatureId(u32);

impl FeatureId {
    /// Construct a feature id.
    pub const fn new(id: u32) -> Self {
        Self(id)
    }

    /// The raw value.
    pub const fn get(&self) -> u32 {
        self.0
    }
}

/// Which end of a sweep a cap face closes.
///
/// Named by sweep parameter, not by direction: `Start` is the cap at the profile
/// as drawn and `End` the one at the far end of the sweep. Calling them
/// bottom/top would be a lie the moment a wall is extruded downwards, and a name
/// that flips meaning under a sign change is not a persistent name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CapEnd {
    /// The cap at the profile as drawn (sweep parameter 0).
    Start,
    /// The cap at the far end of the sweep (sweep parameter 1).
    End,
}

/// How a face came to exist. Faces are the atoms of this scheme: every other
/// entity is named by the faces that generate it, so only faces need a
/// derivation of their own.
///
/// Adding a variant here is additive and does not invalidate names already in a
/// document, provided existing variants keep their meaning. Changing what
/// `Sweep { profile_edge }` counts *is* a breaking change to every stored name.
/// [`FaceRole::Boolean`] is the variant that rule was written for — reserved
/// here in prose from `0.3`, added by `TOOL-108` once Phase 6 had a producer
/// (**D84**), and it changed the meaning of nothing already stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FaceRole {
    /// A planar cap closing one end of the sweep.
    Cap(CapEnd),
    /// A lateral face swept from one edge of the source profile.
    ///
    /// `profile_edge` is the ordinal of that edge **in the input wire**, not an
    /// arena slot and not an index into the output shell. That distinction is
    /// the entire point of this type: the input ordinal is what the user's
    /// sketch determines and is therefore what survives a regeneration, whereas
    /// output indices shuffle whenever the topology is rebuilt. Naming faces by
    /// their position in the result is precisely the mistake that made
    /// FreeCAD's topological naming unreliable.
    Sweep {
        /// Ordinal of the generating edge in the source profile.
        profile_edge: u32,
    },
    /// A face born on the cut of a boolean operation: a face of one operand,
    /// trimmed by the other.
    ///
    /// Nothing swept it and it closes no sweep, so before this variant existed
    /// `subtract` had to borrow `Sweep` ordinals for such faces and say "swept
    /// from input curve 7" about a face nothing swept (**D84**). The variant
    /// says what the face is instead — and, being a distinct variant, it also
    /// cannot collide with the roles of the host faces it meets, which is the
    /// property the borrowing had to arrange by hand.
    ///
    /// `operand_face` distinguishes the cut faces of **one** operation from
    /// each other. The producing operation assigns it — from the canonical
    /// role order of the operand the face comes from, offset clear of any
    /// boolean ordinal its other operand already carries, so that no two faces
    /// of the result share a role. Two properties are load-bearing and both
    /// are `Sweep`'s:
    ///
    /// - it is derived from the **inputs** — their roles and their order — and
    ///   never from an arena slot or a position in the result, which is what
    ///   makes it survive a regeneration;
    /// - it is scoped by the [`PersistentName`] that carries it, so the same
    ///   ordinal minted by two different features is two different names.
    ///
    /// A struct variant deliberately (**D12**), for [`NameRole::Edge`]'s
    /// reason: union and intersection produce cut faces from the same pair of
    /// operands and want the same name, and if either ever needs to say
    /// *which* operand a face came from, that arrives as a field beside this
    /// one rather than as a change to the variant's shape. Nothing here
    /// encodes "subtract".
    Boolean {
        /// Ordinal of the generating face among the operand faces the
        /// operation derives its cut faces from.
        operand_face: u32,
    },
    /// A face lifted out of another body: the copy `copy_face_as_shell` mints
    /// when a face of a solid becomes a sheet body of its own (`TOOL-421`,
    /// the substrate of Explode's solid→sheets step).
    ///
    /// Nothing swept it, it closes no sweep, and no boolean cut it — the same
    /// argument that earned [`FaceRole::Boolean`] its variant (**D84**) earns
    /// this one: borrowing the source face's role would make the fresh feature
    /// claim a derivation ("swept from profile edge 2") that feature never
    /// performed. The variant says what the face is instead. Added last, so
    /// every ordering among the existing variants is unchanged, and — per this
    /// enum's own rule — it invalidates no stored name.
    ///
    /// `source_face` distinguishes the lifted faces of **one** feature from
    /// each other, with `Boolean`'s two load-bearing properties: it is derived
    /// from the **inputs** — the ordinal of the source face among the faces
    /// the lift takes, `0` for today's single-face lift — never from an arena
    /// slot or a position in the result; and it is scoped by the
    /// [`PersistentName`] that carries it, so the same ordinal minted by two
    /// features is two names. A multi-face lift (an imported patch landing as
    /// one sheet, a connected region extracted whole) is the extension the
    /// field leaves room for (**D12**): it assigns ordinals from its input
    /// face order, and no single-face name changes meaning.
    Lifted {
        /// Ordinal of the source face among the faces the lift derives from.
        source_face: u32,
    },
}

/// Storage bound for [`FaceSet`]. Private because the array length is
/// representation; [`FaceSet::MAX`] is the number callers may read.
const FACE_SET_MAX: usize = 4;

/// A canonical, bounded, allocation-free set of the faces that generate an
/// entity (**D27**).
///
/// Canonical means sorted and distinct, so an entity discovered by two
/// different traversal orders gets one set rather than two — the failure mode
/// that makes a naming scheme quietly useless.
///
/// **Padding is representation, not identity.** The array is [`FaceSet::MAX`]
/// long whatever the arity, and the slots at or past `len` hold whatever the
/// constructor happened to leave there. Every identity trait below is therefore
/// hand-written over [`FaceSet::generators`] — the used prefix — and **none is
/// derived**. That is the whole of D27's future-proofing: a name built while
/// `MAX` is 4 has the same equality, the same ordering and the same hash once
/// `MAX` is 8, so raising the bound rewrites no stored name and invalidates no
/// map keyed by one. A derive over the padded array would be silently correct
/// today and silently wrong that day.
#[derive(Clone, Copy)]
pub struct FaceSet {
    /// Sorted and distinct in `faces[..len]`. Slots from `len` on are padding
    /// and carry no meaning — see the trait impls below.
    faces: [FaceRole; FACE_SET_MAX],
    /// How many leading slots are real. Never zero: a set with no generators
    /// names nothing.
    len: u8,
}

impl FaceSet {
    /// The most faces one set can hold. Above this, construction refuses.
    ///
    /// Four, because it is the smallest value covering what is demonstrably
    /// reachable in this kernel — a four-face vertex where two grid-aligned
    /// solids meet exactly (**D25** makes that ordinary in architecture, not a
    /// degeneracy), and a three-face non-manifold edge, both already
    /// representable in `Topology`. It is deliberately **not** a prediction: no
    /// fixed bound is total, since a pyramid apex has as many faces as its base
    /// has edges. The design makes the guess cheap to revise instead — see the
    /// type's own doc — so the first legitimate refusal is the evidence for
    /// raising it, which is why `0.4f` reports the arity and this ceiling
    /// rather than a bare rejection.
    pub const MAX: usize = FACE_SET_MAX;

    /// Canonicalise `faces` into a set: sorted, distinct, non-empty.
    ///
    /// `None` if `faces` is empty, holds a duplicate, or is longer than
    /// [`FaceSet::MAX`]. **Refusing beats truncating**: a silently shortened set
    /// would alias two different entities under one name, which is the exact
    /// failure the scheme exists to prevent.
    pub fn new(faces: &[FaceRole]) -> Option<Self> {
        let len = faces.len();
        if len == 0 || len > Self::MAX {
            return None;
        }
        // The filler is arbitrary — it is never read — so reuse an input rather
        // than inventing a `Default` that would suggest an empty set is a thing.
        let mut buf = [faces[0]; FACE_SET_MAX];
        buf[..len].copy_from_slice(faces);
        buf[..len].sort_unstable();
        if buf[..len].windows(2).any(|pair| pair[0] == pair[1]) {
            return None;
        }
        Some(Self {
            faces: buf,
            len: len as u8,
        })
    }

    /// The generating faces, in canonical order. Never empty.
    pub fn generators(&self) -> &[FaceRole] {
        &self.faces[..self.len as usize]
    }

    /// How many faces generate the entity. `0.4f`'s ceiling check reports this
    /// alongside [`FaceSet::MAX`].
    pub fn arity(&self) -> usize {
        self.len as usize
    }
}

// The five impls below are the row's whole point: each reads `generators()` and
// none touches the padding. Slice `Hash` mixes the length in, so an edge's set
// cannot hash-collide with a longer set sharing its prefix.

impl PartialEq for FaceSet {
    fn eq(&self, other: &Self) -> bool {
        self.generators() == other.generators()
    }
}

impl Eq for FaceSet {}

impl PartialOrd for FaceSet {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for FaceSet {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.generators().cmp(other.generators())
    }
}

impl std::hash::Hash for FaceSet {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.generators().hash(state);
    }
}

impl std::fmt::Debug for FaceSet {
    /// Also hand-written, for the same reason: a derived `Debug` would print
    /// the padding, so two sets that are `Eq` could render differently and a
    /// failing assertion would blame bytes that carry no meaning.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.generators()).finish()
    }
}

/// What a named entity is, in terms of the faces that generate it.
///
/// This is the standard generating-face formulation rather than an invention:
/// faces meet in an edge, and faces meet at a vertex. The **variant** carries
/// the dimension and the [`FaceSet`] carries the generators, so a three-face
/// non-manifold edge and a three-face vertex are different names rather than
/// one collision — which is what lets arity vary at all (**D27**).
///
/// Four or more faces meeting at a vertex is therefore *nameable*. It is not
/// thereby *valid*: `Defect::NonManifoldEdge` stands as validator policy
/// (**D25**), and the arity ceiling in `validate.rs` is `0.4f`'s.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NameRole {
    /// The solid a feature produces, as a whole.
    Body,
    /// A face, named by its own derivation.
    Face(FaceRole),
    /// An edge, named by the unordered set of faces that meet along it — two
    /// in the manifold case, more where the shell is pinched.
    ///
    /// A struct variant deliberately (**D12**). A canonical generator set is
    /// not unique in general: in a non-convex configuration the same faces can
    /// meet twice, which is why commercial naming schemes carry a
    /// disambiguating ordinal. That ordinal is not built here and must not be —
    /// but in this form it arrives later as `Edge { faces, ordinal }`, a field
    /// addition, rather than as a change to the variant's shape and therefore
    /// to every name already stored.
    ///
    /// **Both open questions here are cheap to reopen, and deliberately so.**
    /// Raising [`FaceSet::MAX`] costs one constant, because identity is defined
    /// over the generators present and `padding_is_not_identity` pins that.
    /// Adding the ordinal costs this declaration and the constructors, because
    /// every pattern match on these two variants is written `{ .. }` — see
    /// `validate.rs`'s `check_edge_name`. Neither is a migration: no stored
    /// name changes meaning, no map keyed by one needs rebuilding. If a later
    /// task finds otherwise, that is a defect in this claim, not a reason to
    /// live with the bound.
    Edge {
        /// The faces meeting along the edge.
        faces: FaceSet,
    },
    /// A vertex, named by the unordered set of faces that meet at it — three in
    /// the generic case, four where two grid-aligned solids meet exactly.
    ///
    /// Struct form for the same reason as [`NameRole::Edge`].
    Vertex {
        /// The faces meeting at the vertex.
        faces: FaceSet,
    },
}

impl NameRole {
    /// The edge where `a` and `b` meet. `None` if they are the same face: a face
    /// does not bound an edge against itself, so that input is a caller bug
    /// rather than a degenerate-but-valid derivation.
    ///
    /// Argument order does not matter — `edge(a, b) == edge(b, a)`.
    pub fn edge(a: FaceRole, b: FaceRole) -> Option<Self> {
        Self::edge_of(&[a, b])
    }

    /// The vertex where `a`, `b` and `c` meet. `None` unless all three are
    /// distinct, for the same reason as [`NameRole::edge`].
    ///
    /// Argument order does not matter: all six permutations produce one name.
    pub fn vertex(a: FaceRole, b: FaceRole, c: FaceRole) -> Option<Self> {
        Self::vertex_of(&[a, b, c])
    }

    /// The edge where an arbitrary set of faces meets — the general form of
    /// [`NameRole::edge`], for the non-manifold case a boolean can produce.
    ///
    /// `None` unless the faces are distinct and number between two and
    /// [`FaceSet::MAX`]. Fewer than two is not an edge: one face bounds no edge
    /// against itself.
    pub fn edge_of(faces: &[FaceRole]) -> Option<Self> {
        if faces.len() < 2 {
            return None;
        }
        Some(Self::Edge {
            faces: FaceSet::new(faces)?,
        })
    }

    /// The vertex where an arbitrary set of faces meets — the general form of
    /// [`NameRole::vertex`].
    ///
    /// `None` unless the faces are distinct and number between three and
    /// [`FaceSet::MAX`]. Fewer than three is not a vertex: two faces meet in an
    /// edge.
    pub fn vertex_of(faces: &[FaceRole]) -> Option<Self> {
        if faces.len() < 3 {
            return None;
        }
        Some(Self::Vertex {
            faces: FaceSet::new(faces)?,
        })
    }

    /// The faces this derivation is built from, in canonical order. Empty for
    /// [`NameRole::Body`].
    ///
    /// `0.4`'s `validate.rs` is the intended caller: an edge's name must agree
    /// with the faces the topology actually records as adjacent to it, and
    /// checking that requires reading the generators back out.
    pub fn generators(&self) -> &[FaceRole] {
        match self {
            Self::Body => &[],
            Self::Face(role) => std::slice::from_ref(role),
            Self::Edge { faces } | Self::Vertex { faces } => faces.generators(),
        }
    }
}

/// A name that survives regeneration, because it says *how* an entity was
/// derived rather than *where* it currently sits.
///
/// [`EntityId`] is stable only within one document session: rebuilding a solid
/// reassigns arena slots, so a feature that referenced a face by id references
/// either nothing or the wrong face afterwards. A `PersistentName` is stable
/// across that rebuild, which is what lets feature history, selection and
/// constraints keep pointing at "the face the user picked".
///
/// The pair is not redundant and both layers are needed. Ids are the fast
/// in-memory currency of the arenas; names are the durable reference. Building
/// only the arena is building the bug that hobbled FreeCAD.
///
/// `Copy` and allocation-free, since one is stored per topological entity —
/// that is what lets a whole document's topology clone in a handful of
/// allocations, and it is why **D27** refused a `Vec<FaceRole>` inside the
/// name. It holds no `String` either: a name is structural data, and rendering
/// it for a human is a separate concern that must not become the identity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PersistentName {
    from: FeatureId,
    role: NameRole,
}

impl PersistentName {
    /// Name an entity derived by feature `from`.
    pub const fn new(from: FeatureId, role: NameRole) -> Self {
        Self { from, role }
    }

    /// The feature that produced the entity. Two features producing structurally
    /// identical geometry still produce different names.
    pub const fn from(&self) -> FeatureId {
        self.from
    }

    /// How the entity was derived within that feature.
    pub const fn role(&self) -> NameRole {
        self.role
    }
}

#[cfg(test)]
mod name_tests {
    use super::*;
    use std::cmp::Ordering;
    use std::collections::hash_map::DefaultHasher;
    use std::collections::{HashMap, HashSet};
    use std::hash::{Hash, Hasher};
    use std::mem::size_of;

    const F: FeatureId = FeatureId::new(7);

    fn wall(profile_edge: u32) -> FaceRole {
        FaceRole::Sweep { profile_edge }
    }

    fn name(role: NameRole) -> PersistentName {
        PersistentName::new(F, role)
    }

    fn hash_of<T: Hash>(value: &T) -> u64 {
        let mut hasher = DefaultHasher::new();
        value.hash(&mut hasher);
        hasher.finish()
    }

    /// All 24 orderings of four items, built without a dependency.
    fn permutations_of_four(items: [FaceRole; 4]) -> Vec<[FaceRole; 4]> {
        let mut out = Vec::new();
        for a in 0..4 {
            for b in 0..4 {
                if b == a {
                    continue;
                }
                for c in 0..4 {
                    if c == a || c == b {
                        continue;
                    }
                    let d = 6 - a - b - c; // 0+1+2+3 == 6
                    out.push([items[a], items[b], items[c], items[d]]);
                }
            }
        }
        out
    }

    /// One name is stored per topological entity, so its size and `Copy`-ness
    /// are load-bearing rather than trivia.
    ///
    /// The budget was 32 bytes while an edge was `[FaceRole; 2]`; under D27 a
    /// `FaceSet` of `MAX = 4` costs 12 more (`FeatureId` 4 + tag 4 +
    /// `[FaceRole; 4]` 32 + `len`, padded). The ceiling is restated rather than
    /// deleted: it is the reason the name stays inline, and D27 traded those
    /// bytes for a revisable bound with its eyes open.
    #[test]
    fn persistent_name_is_copy_and_stays_small() {
        assert!(size_of::<PersistentName>() <= 48);
        let a = name(NameRole::Body);
        let b = a; // a move here would fail to compile without `Copy`
        assert_eq!(a, b);
    }

    /// The reason this type exists. Regenerating a solid reassigns arena slots;
    /// a reference held by name must still resolve, and to the same entity.
    #[test]
    fn a_name_survives_a_regeneration_that_moves_the_arena_slot() {
        let top = name(NameRole::Face(FaceRole::Cap(CapEnd::End)));

        // First build: the cap happens to land in slot 4.
        let mut first = HashMap::new();
        first.insert(top, EntityId::new(4, 0));
        // Rebuild: same derivation, different slot and generation.
        let mut second = HashMap::new();
        second.insert(top, EntityId::new(11, 3));

        let before = first[&top];
        let after = second[&top];
        assert_ne!(before, after, "the id must not be assumed stable");
        assert_eq!(
            first.keys().collect::<Vec<_>>(),
            second.keys().collect::<Vec<_>>(),
            "the name is what carries across the rebuild"
        );
        assert!(second.contains_key(&top));
    }

    /// An edge is where two faces meet, and "meet" is symmetric. If argument
    /// order leaked into the name, one edge would acquire two names depending on
    /// which face the traversal reached first.
    #[test]
    fn an_edge_name_is_the_unordered_pair_of_its_faces() {
        let (a, b) = (wall(0), FaceRole::Cap(CapEnd::Start));
        let ab = NameRole::edge(a, b).expect("distinct faces");
        let ba = NameRole::edge(b, a).expect("distinct faces");
        assert_eq!(ab, ba);
        assert_eq!(name(ab), name(ba));
    }

    /// Same argument for vertices, over all six permutations.
    #[test]
    fn a_vertex_name_is_the_unordered_triple_of_its_faces() {
        let (a, b, c) = (wall(3), wall(4), FaceRole::Cap(CapEnd::End));
        let canonical = NameRole::vertex(a, b, c).expect("distinct faces");
        for (x, y, z) in [
            (a, b, c),
            (a, c, b),
            (b, a, c),
            (b, c, a),
            (c, a, b),
            (c, b, a),
        ] {
            assert_eq!(
                NameRole::vertex(x, y, z).expect("distinct faces"),
                canonical,
                "permutation ({x:?}, {y:?}, {z:?}) must not produce a second name"
            );
        }
    }

    /// A face bounds no edge against itself and three faces cannot meet at a
    /// vertex if two of them are one face. Rejected rather than accepted as a
    /// degenerate name, because such an input is a caller bug and a name that
    /// silently collapses would alias two real entities.
    #[test]
    fn a_derivation_requires_distinct_faces() {
        let (a, b) = (wall(0), wall(1));
        assert!(NameRole::edge(a, a).is_none());
        assert!(NameRole::vertex(a, a, b).is_none());
        assert!(NameRole::vertex(a, b, a).is_none());
        assert!(NameRole::vertex(b, a, a).is_none());
        assert!(NameRole::vertex(a, a, a).is_none());
        assert!(NameRole::edge(a, b).is_some());
        assert!(NameRole::vertex(a, b, FaceRole::Cap(CapEnd::Start)).is_some());
    }

    /// **This is the row.** Two sets with the same generators and different
    /// trailing bytes are one value — equal, order-equal and hash-equal — at
    /// every level a name is used at.
    ///
    /// Without this property `FaceSet::MAX` is a commitment: raising it would
    /// change the padded representation of every name already stored, so every
    /// map keyed by one would have to be rebuilt and every serialised name
    /// re-derived. With it, the bound is an implementation detail. A derived
    /// `PartialEq`/`Ord`/`Hash` passes every other test in this file and fails
    /// this one, which is exactly why it is written out.
    #[test]
    fn padding_is_not_identity() {
        let (a, b) = (wall(0), FaceRole::Cap(CapEnd::Start));
        // Same two generators; deliberately different junk in the tail.
        let one = FaceSet {
            faces: [a, b, wall(97), wall(98)],
            len: 2,
        };
        let two = FaceSet {
            faces: [a, b, FaceRole::Cap(CapEnd::End), wall(4)],
            len: 2,
        };
        assert_ne!(
            one.faces, two.faces,
            "the test is vacuous unless the padding really differs"
        );

        assert_eq!(one, two);
        assert_eq!(one.cmp(&two), Ordering::Equal);
        assert_eq!(hash_of(&one), hash_of(&two));

        // And through both layers that wrap it.
        let (role_one, role_two) = (NameRole::Edge { faces: one }, NameRole::Edge { faces: two });
        assert_eq!(role_one, role_two);
        assert_eq!(role_one.cmp(&role_two), Ordering::Equal);
        assert_eq!(hash_of(&role_one), hash_of(&role_two));
        assert_eq!(name(role_one), name(role_two));
        assert_eq!(hash_of(&name(role_one)), hash_of(&name(role_two)));

        let mut set = HashSet::new();
        assert!(set.insert(name(role_one)));
        assert!(
            !set.insert(name(role_two)),
            "padding must not make a second key"
        );
    }

    /// Order independence is asserted for three faces above; it must not be an
    /// accident of the fixed-arity sort, so assert it again at four — the arity
    /// D27 exists to admit.
    #[test]
    fn order_independence_survives_widening() {
        let faces = [
            wall(3),
            wall(4),
            FaceRole::Cap(CapEnd::End),
            FaceRole::Cap(CapEnd::Start),
        ];
        let canonical = NameRole::vertex_of(&faces).expect("four distinct faces");
        let orderings = permutations_of_four(faces);
        assert_eq!(orderings.len(), 24);
        for ordering in orderings {
            let role = NameRole::vertex_of(&ordering).expect("four distinct faces");
            assert_eq!(
                role, canonical,
                "permutation {ordering:?} must not produce a second name"
            );
            assert_eq!(hash_of(&role), hash_of(&canonical));
        }
    }

    /// Past the ceiling the constructor **refuses**. A truncated set would name
    /// two different entities identically, which is the failure the whole
    /// scheme exists to prevent — so refusing is the safe direction, and the
    /// refusal is the evidence for raising `MAX` (`0.4f` reports it).
    #[test]
    fn the_ceiling_refuses_rather_than_truncates() {
        let too_many: Vec<FaceRole> = (0..=FaceSet::MAX as u32).map(wall).collect();
        assert_eq!(too_many.len(), FaceSet::MAX + 1);
        assert!(FaceSet::new(&too_many).is_none());
        assert!(NameRole::edge_of(&too_many).is_none());
        assert!(NameRole::vertex_of(&too_many).is_none());

        let at_ceiling = &too_many[..FaceSet::MAX];
        let set = FaceSet::new(at_ceiling).expect("exactly MAX distinct faces fit");
        assert_eq!(set.arity(), FaceSet::MAX);
        assert_eq!(set.generators(), at_ceiling);
    }

    /// D27's reason the arity may vary at all: the variant carries the
    /// dimension the arity used to imply, so a pinched (non-manifold) edge and
    /// a vertex generated by the same three faces stay two names.
    #[test]
    fn a_non_manifold_edge_and_a_vertex_do_not_collide_on_the_same_faces() {
        let faces = [wall(0), wall(1), FaceRole::Cap(CapEnd::Start)];
        let edge = NameRole::edge_of(&faces).expect("three distinct faces");
        let vertex = NameRole::vertex_of(&faces).expect("three distinct faces");
        assert_ne!(edge, vertex);
        assert_eq!(edge.generators(), vertex.generators());

        let mut set = HashSet::new();
        assert!(set.insert(name(edge)));
        assert!(set.insert(name(vertex)));
        assert_eq!(set.len(), 2);
    }

    /// The variant `0.3` reserved in prose and `TOOL-108` added (**D84**): a
    /// boolean-derived face is a *third* kind of derivation, not a swept face
    /// with an unused ordinal.
    ///
    /// Distinctness is what earns the variant its keep. `validate.rs` compares
    /// the roles of the two faces meeting along an edge with the feature id
    /// **dropped**, so a cut face sharing a role with the host face it pierced
    /// would make every edge between them unnameable — the collision
    /// `subtract` used to avoid by borrowing `Sweep` ordinals above the host's.
    /// A distinct variant makes that arrangement unnecessary at the roles the
    /// two operands contribute.
    #[test]
    fn a_boolean_face_is_a_distinct_derivation_from_a_swept_one() {
        let cut = |operand_face: u32| FaceRole::Boolean { operand_face };
        assert_ne!(cut(0), wall(0), "same ordinal, different derivation");
        assert_ne!(cut(0), FaceRole::Cap(CapEnd::Start));
        assert_ne!(cut(0), cut(1), "the ordinal still discriminates");

        // So the edge where a cut face meets the face it was trimmed against
        // has a name at all — and every derivation around it stays distinct.
        let pierced = NameRole::edge(cut(0), wall(0)).expect("distinct derivations");
        let mut expected = [cut(0), wall(0)];
        expected.sort_unstable();
        assert_eq!(pierced.generators(), &expected);
        let mut names = HashSet::new();
        assert!(names.insert(name(NameRole::Face(cut(0)))));
        assert!(names.insert(name(NameRole::Face(wall(0)))));
        assert!(names.insert(name(pierced)));
        assert!(names.insert(name(
            NameRole::vertex(cut(0), cut(1), wall(0)).expect("distinct derivations")
        )));
        assert_eq!(names.len(), 4);
    }

    /// The ordinal is scoped by the name that carries it, exactly as a sweep's
    /// is: the same cut ordinal minted by two boolean features is two names.
    /// That is what lets a second opening in a wall reuse a small ordinal
    /// without ever aliasing the first opening's faces.
    #[test]
    fn a_cut_ordinal_is_scoped_by_the_feature_that_minted_it() {
        let role = NameRole::Face(FaceRole::Boolean { operand_face: 2 });
        let first = PersistentName::new(FeatureId::new(4), role);
        let second = PersistentName::new(FeatureId::new(5), role);
        assert_ne!(first, second);
        assert_eq!(first.role(), second.role());
    }

    /// The fourth derivation (`TOOL-421`), by [`FaceRole::Boolean`]'s argument:
    /// a face lifted out of another body is not a swept face, not a cap and
    /// not a cut, and its ordinal discriminates within one feature while the
    /// feature scopes it — two lifts of ordinal 0 by two features are two
    /// names, which is exactly what lets Explode mint one piece per source
    /// face with no collisions.
    #[test]
    fn a_lifted_face_is_a_distinct_derivation_with_a_scoped_ordinal() {
        let lifted = |source_face: u32| FaceRole::Lifted { source_face };
        assert_ne!(lifted(0), wall(0), "same ordinal, different derivation");
        assert_ne!(lifted(0), FaceRole::Cap(CapEnd::Start));
        assert_ne!(lifted(0), FaceRole::Boolean { operand_face: 0 });
        assert_ne!(lifted(0), lifted(1), "the ordinal still discriminates");

        let role = NameRole::Face(lifted(0));
        let first = PersistentName::new(FeatureId::new(7), role);
        let second = PersistentName::new(FeatureId::new(8), role);
        assert_ne!(first, second, "the feature scopes the ordinal");
        assert_eq!(first.role(), second.role());

        // And the derivation composes into edge and vertex names like any
        // other, so a future multi-face lift can name its interior edges.
        let seam = NameRole::edge(lifted(0), lifted(1)).expect("distinct derivations");
        let mut expected = [lifted(0), lifted(1)];
        expected.sort_unstable();
        assert_eq!(seam.generators(), &expected);
    }

    /// The general forms keep the minimum arity the fixed forms enforced by
    /// their signature: one face bounds no edge, and two faces meet in an edge
    /// rather than at a vertex. An empty set names nothing at all.
    #[test]
    fn the_general_forms_still_require_a_minimum_arity() {
        let (a, b, c) = (wall(0), wall(1), FaceRole::Cap(CapEnd::End));
        assert!(FaceSet::new(&[]).is_none());
        assert!(NameRole::edge_of(&[]).is_none());
        assert!(NameRole::edge_of(&[a]).is_none());
        assert!(NameRole::vertex_of(&[a, b]).is_none());
        assert!(NameRole::edge_of(&[a, a]).is_none(), "duplicates refused");
        assert!(NameRole::vertex_of(&[a, b, b]).is_none());

        assert_eq!(NameRole::edge_of(&[a, b]), NameRole::edge(a, b));
        assert_eq!(NameRole::vertex_of(&[a, b, c]), NameRole::vertex(a, b, c));
    }

    /// Names are scoped by feature: two extrusions of the same profile produce
    /// structurally identical derivations that must still be distinguishable.
    #[test]
    fn the_same_derivation_from_different_features_is_a_different_name() {
        let role = NameRole::Face(wall(2));
        let one = PersistentName::new(FeatureId::new(1), role);
        let two = PersistentName::new(FeatureId::new(2), role);
        assert_ne!(one, two);
        assert_eq!(one.role(), two.role());
        assert_eq!(one.from(), FeatureId::new(1));
    }

    /// Every distinct derivation of a unit box's topology must be a distinct
    /// name. A collision here would let one feature's reference resolve to a
    /// different entity than the user picked.
    #[test]
    fn distinct_derivations_never_collide() {
        let caps = [FaceRole::Cap(CapEnd::Start), FaceRole::Cap(CapEnd::End)];
        let walls: Vec<FaceRole> = (0..4).map(wall).collect();
        let faces: Vec<FaceRole> = caps.iter().copied().chain(walls.iter().copied()).collect();

        let mut names = HashSet::new();
        names.insert(name(NameRole::Body));
        for &f in &faces {
            assert!(names.insert(name(NameRole::Face(f))), "face {f:?} collided");
        }
        // The 4 vertical edges plus 4 per cap.
        for w in 0..4u32 {
            let next = wall((w + 1) % 4);
            let vertical = NameRole::edge(wall(w), next).expect("distinct");
            assert!(names.insert(name(vertical)), "vertical edge {w} collided");
            for &cap in &caps {
                let horizontal = NameRole::edge(wall(w), cap).expect("distinct");
                assert!(names.insert(name(horizontal)), "cap edge {w} collided");
                let corner = NameRole::vertex(wall(w), next, cap).expect("distinct");
                assert!(names.insert(name(corner)), "corner {w} collided");
            }
        }
        // 1 body + 6 faces + 4 vertical + 8 cap edges + 8 corners.
        assert_eq!(names.len(), 27);
    }

    /// An edge and a vertex sharing generating faces are different entities, so
    /// arity must discriminate rather than being incidental to the encoding.
    #[test]
    fn arity_discriminates_edges_from_vertices_and_faces() {
        let (a, b, c) = (wall(0), wall(1), FaceRole::Cap(CapEnd::Start));
        let edge = NameRole::edge(a, b).expect("distinct");
        let vertex = NameRole::vertex(a, b, c).expect("distinct");
        assert_ne!(edge, vertex);
        assert_ne!(NameRole::Face(a), edge);
        assert_ne!(NameRole::Face(a), NameRole::Body);
    }

    /// Names key the maps that resolve a stored reference back to a live entity,
    /// so `Hash` must agree with the canonicalisation above.
    #[test]
    fn hashing_agrees_with_equality() {
        let (a, b) = (wall(0), FaceRole::Cap(CapEnd::End));
        let mut set = HashSet::new();
        assert!(set.insert(name(NameRole::edge(a, b).expect("distinct"))));
        assert!(
            !set.insert(name(NameRole::edge(b, a).expect("distinct"))),
            "the reversed pair is the same edge and must collide"
        );
        assert!(set.insert(name(NameRole::Face(a))));
        assert!(set.insert(PersistentName::new(FeatureId::new(8), NameRole::Face(a))));
        assert_eq!(set.len(), 3);
    }

    /// `Ord` exists so topology output and validation diagnostics can be sorted
    /// into a stable order. The invariant is determinism, not any particular
    /// order, so this asserts that two different input permutations sort alike
    /// rather than baking in the current variant ordering.
    #[test]
    fn ordering_is_deterministic_regardless_of_input_order() {
        let build = |ids: [u32; 4]| -> Vec<PersistentName> {
            let mut v: Vec<PersistentName> = ids
                .iter()
                .map(|&i| PersistentName::new(FeatureId::new(i), NameRole::Face(wall(i))))
                .chain([name(NameRole::Body)])
                .collect();
            v.sort();
            v
        };
        assert_eq!(build([1, 2, 3, 4]), build([4, 2, 1, 3]));
        assert_eq!(build([3, 1, 4, 2]), build([4, 2, 1, 3]));
    }

    /// `validate.rs` reads the generators back out to check a name against the
    /// adjacency the topology actually recorded.
    #[test]
    fn generators_report_the_faces_a_name_derives_from() {
        let (a, b, c) = (wall(0), wall(1), FaceRole::Cap(CapEnd::Start));
        assert_eq!(NameRole::Body.generators(), &[]);
        assert_eq!(NameRole::Face(a).generators(), &[a]);

        let edge = NameRole::edge(b, a).expect("distinct");
        let mut expected = [a, b];
        expected.sort_unstable();
        assert_eq!(edge.generators(), &expected);

        let vertex = NameRole::vertex(c, b, a).expect("distinct");
        let mut expected = [a, b, c];
        expected.sort_unstable();
        assert_eq!(vertex.generators(), &expected);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::mem::size_of;

    /// Ids are copied into every topology record, so their size is a real
    /// constraint, not a curiosity.
    #[test]
    fn entity_id_is_two_words_and_copy() {
        assert_eq!(size_of::<EntityId>(), 8);
        let a = EntityId::new(3, 1);
        let b = a; // moves would fail to compile if `Copy` were dropped
        assert_eq!(a, b);
    }

    #[test]
    fn accessors_round_trip() {
        let id = EntityId::new(7, 42);
        assert_eq!(id.index(), 7);
        assert_eq!(id.generation(), 42);
    }

    /// The core invariant: a recycled slot must not alias a stale handle.
    #[test]
    fn same_slot_different_generation_is_a_different_entity() {
        let stale = EntityId::new(5, 1);
        let recycled = EntityId::new(5, 2);
        assert_ne!(stale, recycled);
        assert_eq!(stale.index(), recycled.index());
    }

    /// Distinct slots at the same generation are distinct entities.
    #[test]
    fn same_generation_different_slot_is_a_different_entity() {
        assert_ne!(EntityId::new(1, 1), EntityId::new(2, 1));
    }

    /// Arenas and validation code key maps and sets by id, so `Hash`/`Eq` must
    /// agree with the equality above.
    #[test]
    fn hashing_agrees_with_equality() {
        let mut set = HashSet::new();
        assert!(set.insert(EntityId::new(5, 1)));
        assert!(!set.insert(EntityId::new(5, 1)), "equal ids must collide");
        assert!(
            set.insert(EntityId::new(5, 2)),
            "generation must discriminate"
        );
        assert!(set.insert(EntityId::new(6, 1)), "index must discriminate");
        assert_eq!(set.len(), 3);
    }

    /// `Ord` exists so topology output can be sorted into a deterministic order —
    /// validation diagnostics and serialisation both need stable ordering.
    #[test]
    fn ordering_is_by_index_then_generation() {
        let mut ids = [
            EntityId::new(2, 1),
            EntityId::new(1, 9),
            EntityId::new(2, 0),
        ];
        ids.sort();
        assert_eq!(
            ids,
            [
                EntityId::new(1, 9),
                EntityId::new(2, 0),
                EntityId::new(2, 1)
            ]
        );
    }

    #[test]
    fn feature_id_round_trips_and_discriminates() {
        assert_eq!(FeatureId::new(9).get(), 9);
        assert_ne!(FeatureId::new(1), FeatureId::new(2));
        assert_eq!(size_of::<FeatureId>(), 4);
    }
}
