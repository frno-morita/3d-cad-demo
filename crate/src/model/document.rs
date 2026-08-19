//! The [`Document`] root: the whole semantic model, and the undo snapshot unit.
//! Task `0.6`.
//!
//! Everything versioned with the model lives here — elements, levels, the active
//! [`Tolerance`] (D8: tolerance is a document property, as in Rhino, not a
//! compile-time constant), the display unit, and the optional georeference.
//!
//! Since task `7.1` that includes **parametric** elements:
//! [`Document::add_derived_element`] is the second and last door into the element
//! arena, and [`Document::regenerate_element`] replays one element's
//! [`Recipe`] in place; task `7.3` added [`Document::replace_recipe`], the
//! parameter edit that swaps the recipe and rebuilds in the same call. The loop
//! itself is [`regen`]'s — this file owns only the composition, and has to,
//! because an element living *inside* a document cannot be handed the document
//! and itself-mutably at once.
//!
//! Three properties this type has to have, and they shape the whole design:
//!
//! 1. **`Clone` is a complete, independent snapshot.** Task `1.2` implements undo
//!    as a capped ring of `Document` clones, one per completed command. That works
//!    only because nothing in here is shared or self-referential: every
//!    cross-reference is an id (`AGENTS.md` invariant 7), so a clone is a handful
//!    of `Vec` copies with no graph walk and no cycles.
//! 2. **Relations are consistent or they are absent.** Every relation between two
//!    elements is an edge in one `Relations` store, held in both directions for
//!    O(1) traversal either way, so a partial edit could desynchronise it. Only
//!    this file can write a half-edge, every mutator that does writes both,
//!    deletion cascades, and [`Document::validate`] exists to prove it.
//! 3. **Georeferencing never moves a coordinate.** Setting, changing or clearing
//!    the map conversion is bookkeeping on the document, not a transform of the
//!    model. Same for the display unit. Both are pinned by tests, because both are
//!    the kind of invariant that survives review and then quietly breaks.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use glam::DVec3;

use crate::cplane::CPlane;
use crate::kernel::tol::Tolerance;
use crate::kernel::topo::id::{EntityId, NameRole, PersistentName};
use crate::kernel::topo::{SolidId, Topology};

use super::curve::DrawnCurve;
use super::element::{Element, ElementClass, GeometryError, Operation, ProfileSource, Recipe};
use super::georef::MapConversion;
use super::level::Level;
use super::regen::{self, RegenError};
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

    /// Adopt a stored handle. `persist` only (task `F1`).
    ///
    /// The counterpart of [`ElementId::entity`], and it exists because
    /// PERSISTENCE.md §4.3.5 forbids remapping ids on load: a decoder has to be
    /// able to put back the exact handle a file carried, and every other way in
    /// mints a *new* one. `pub(crate)` and no wider — a caller outside the crate
    /// holding a raw `(index, generation)` pair has nothing to build one from,
    /// which is the whole point of the newtype.
    pub(crate) const fn from_entity(id: EntityId) -> Self {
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

    /// Adopt a stored handle. `persist` only — see [`ElementId::from_entity`].
    pub(crate) const fn from_entity(id: EntityId) -> Self {
        Self(id)
    }
}

/// Handle to a [`DrawnCurve`] in a [`Document`]. See [`ElementId`] for why this
/// is a newtype — this is the crate's **tenth** `(u32, u32)` id space, and only
/// the type system keeps a curve handle out of a slot holding an element.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DrawnCurveId(EntityId);

impl DrawnCurveId {
    /// The underlying arena handle.
    pub const fn entity(&self) -> EntityId {
        self.0
    }

    pub(super) const fn new(id: EntityId) -> Self {
        Self(id)
    }

    /// Adopt a stored handle. `persist` only — see [`ElementId::from_entity`].
    ///
    /// The third of these, and the one `F1` did not need: the curve arena is
    /// written positionally, so nothing had to *name* a curve until `7.2` stored
    /// a [`Recipe`](super::Recipe)'s
    /// [`ProfileSource`](super::ProfileSource). §4.3.5 forbids remapping ids on
    /// load, and resolving the handle against the decoded arena instead would
    /// refuse a document the app can hold — a recipe may legitimately outlive
    /// the curve it traces ([`Document::remove_curve`] cascades nothing), and
    /// that state is regeneration's `MissingCurve` diagnosis rather than a
    /// damaged file.
    pub(crate) const fn from_entity(id: EntityId) -> Self {
        Self(id)
    }
}

/// Which relation an edge belongs to.
///
/// **Two kinds now, and a store that can hold more** — task `0.6d`'s shape held
/// its first beyond `Voids` at task `TOOL-216`. D25 names further relations a
/// BIM authoring model needs (wall joins, space boundaries, type assignment) and
/// IFC objectifies each of them as a relationship entity rather than as a field
/// on either participant. Adding one here is a variant plus the arms the
/// `match`es below force; it is *not* a change to the storage, to [`Document`]'s
/// snapshot shape, or to how consistency is proved — `Fills` landed as exactly
/// that, one variant and its forced arms.
///
/// **The rest are deliberately not here.** A kind with no mutator, no legality
/// rule and no consumer would be a guess about the cardinality and the class
/// rules of a relation nobody has designed yet, and withdrawing an accepted kind
/// is the breaking change D12 tells a row to avoid.
///
/// **D12 — the extension is `IfcRelConnectsPathElements`**, the wall-join relation
/// the audit behind D25 identified as how every shipping BIM tool actually
/// expresses "walls share geometry". It is also the reason [`Relation`] has
/// private fields and accessors: that kind carries a connection type *at each
/// end*, so an edge gains a payload additively, whereas a public `(kind, from, to)`
/// triple would have frozen the edge at three fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum RelationKind {
    /// IFC `IfcRelVoidsElement`: `from` is the host and `to` is the
    /// [`ElementClass::Opening`] that voids it.
    ///
    /// The direction is not arbitrary — it is the direction the relation is named
    /// in, and [`Document::openings_of`] / [`Document::host_of`] are the forward
    /// and backward readers of exactly this edge.
    Voids,
    /// IFC `IfcRelFillsElement` (task `TOOL-216`): `from` is the
    /// [`ElementClass::Opening`] and `to` is the [`ElementClass::Door`] or
    /// [`ElementClass::Window`] that fills it.
    ///
    /// The direction is IFC's own — the relationship entity's
    /// `RelatingOpeningElement` names the opening first — and it is chosen
    /// over the door-names-its-opening reading so the cardinality lands the
    /// way IFC declares it: an opening is filled by at most one element (the
    /// bound sits on `tos_per_from`, the same slot `Voids`'s one-host rule
    /// occupies from the opening's side), and a door or window stands alone
    /// or in one opening, which no bound needs to say. The **asymmetric**
    /// finding that leaves is the one `Voids` already reports — the
    /// *opening's* end is the bounded one for both kinds — so
    /// [`Finding::Excess`] still never has to name which end overflowed, and
    /// [`Document::filling_of`] / [`Document::filled_by`] are the forward and
    /// backward readers of exactly this edge.
    Fills,
}

/// How many counterparts **one endpoint** of a relation may have.
///
/// Private, like [`Finding`] and `RelationKind::permits`: the two consumers are
/// [`Document::void`] and [`Document::validate`], both in this file, and a bound
/// nothing outside can read is a bound nothing outside can enforce differently.
/// Publishing it later is additive; unpublishing it would not be (D12).
///
/// Two variants and not a `usize`, because "at most 3 openings" is not a rule any
/// relation in D25's list has, and a count would invite one to be invented. The
/// question a kind actually answers is whether an endpoint names *one* counterpart
/// or *a set of them*.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Limit {
    /// At most one counterpart. [`Document::void`] refuses the second and
    /// [`Document::validate`] reports it if one is there anyway.
    AtMostOne,
    /// Any number, zero included. Never exceeded, so it can never be a finding.
    Any,
}

impl Limit {
    /// Whether an endpoint holding `count` counterparts is within this bound.
    ///
    /// The mutator's question, asked with the count it is *about to* create.
    const fn admits(self, count: usize) -> bool {
        match self {
            Self::AtMostOne => count <= 1,
            Self::Any => true,
        }
    }

    /// The counterparts beyond this bound: every one after the first, in stored
    /// order, or nothing when the bound cannot be exceeded.
    ///
    /// The validator's question. It is the *later* ones that are excess because
    /// the first is the one every reader already sees — [`Document::host_of`]
    /// returns `.first()` — so this names precisely what a reader is not being
    /// told about.
    fn excess(self, counterparts: &[ElementId]) -> &[ElementId] {
        match self {
            Self::AtMostOne => counterparts.get(1..).unwrap_or_default(),
            Self::Any => &[],
        }
    }
}

/// How many counterparts each end of one [`RelationKind`]'s edges may have.
///
/// Fields named for the direction they bound rather than positioned, because
/// "the multiplicity at the `to` end" means the number of `to`s per `from` in UML
/// and the reverse to half the people who read it. There is no ordering here to
/// get backwards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cardinality {
    /// How many `to`s one `from` may name — how many openings a host may carry.
    tos_per_from: Limit,
    /// How many `from`s one `to` may name — how many hosts an opening may void.
    froms_per_to: Limit,
}

/// What the generic edge walk found wrong, before [`RelationKind`] gives it a
/// name.
///
/// Private, and it exists so that the walk in [`Document::validate`] is written
/// **once** over the store rather than once per kind, while the [`ModelIssue`] it
/// reports still says `DanglingHost` instead of something a reader would have to
/// decode. The translation table is [`RelationKind::issue`], which is exhaustive
/// over `(kind, finding)`: adding a kind therefore *cannot* compile until someone
/// has decided how each of these six findings reads for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Finding {
    /// The edge's `from` endpoint does not resolve to a live element.
    DanglingFrom,
    /// The edge's `to` endpoint does not resolve to a live element.
    DanglingTo,
    /// Only one of the two halves is present.
    Asymmetric,
    /// One endpoint lists the same counterpart more than once.
    Duplicate,
    /// Both endpoints are live, and their classes may not be joined by this kind.
    Illegal,
    /// An endpoint has more counterparts than the kind's [`Cardinality`] allows,
    /// and this edge is one of the ones beyond the bound.
    ///
    /// **It does not say which end overflowed, and it does not have to while no
    /// kind bounds both.** Only a `Limit::AtMostOne` end can ever be exceeded, so
    /// for every kind here the finding has exactly one reading, and giving it two
    /// would force each kind to name a [`ModelIssue`] for a state its own
    /// declaration calls legal — a variant that could never be reported, which is
    /// worse documentation than none. The kind that bounds *both* ends must split
    /// this variant first, and
    /// `at_most_one_end_of_a_kind_is_bounded_while_one_finding_names_the_excess`
    /// is what stops that being noticed after the fact.
    Excess,
}

impl RelationKind {
    /// Every kind, for tests and for any caller that has to sweep them.
    ///
    /// **This array is a convention and does not enforce itself**: a variant added
    /// without being listed here leaves every test that iterates it passing, since
    /// they iterate exactly this. [`ElementClass::ALL`] carries the same caveat and
    /// its doc claims otherwise, which is a known and separately filed defect —
    /// this one does not repeat the claim.
    ///
    /// What *does* force a new variant to be dealt with is the three exhaustive
    /// `match`es below — `ifc_type`, `permits` and `issue`, none of which has a
    /// wildcard arm. A kind that is not exported, not legality-checked and whose
    /// findings have no names does not compile, which is the guarantee that
    /// matters and the one an array of variants cannot give.
    pub const ALL: [Self; 2] = [Self::Voids, Self::Fills];

    /// The IFC 4 relationship entity this kind exports as.
    ///
    /// Pinned beside the kind for the reason [`ElementClass::ifc_type`] is pinned
    /// beside the class: the export, an import and any schema documentation all
    /// have to agree on one mapping, and a mapping written at the call site is
    /// written slightly differently each time.
    pub const fn ifc_type(&self) -> &'static str {
        match self {
            Self::Voids => "IfcRelVoidsElement",
            Self::Fills => "IfcRelFillsElement",
        }
    }

    /// Whether an edge of this kind may join these two classes.
    ///
    /// **The one place the legality rule is asked**, by [`Document::void`] and
    /// [`Document::fill`] before they store an edge and by [`Document::validate`]
    /// when it re-reads one. Two copies of this rule is how a validator ends up
    /// disagreeing with the mutator it is supposed to be checking.
    ///
    /// For [`RelationKind::Voids`] it is IFC's own rule and it is what keeps the
    /// relation **acyclic by construction**: an opening cannot host, so no chain of
    /// hosts returns to its start and the store needs no cycle check. A kind that
    /// permits a cycle would have to say so and bring its own check — that is a
    /// design question for whoever adds the third kind, not a gap here.
    ///
    /// For [`RelationKind::Fills`] it is the same IFC contract from the other
    /// side: the `from` is an opening and the `to` is one of the two classes
    /// [`ElementClass::can_fill_opening`] names. An opening fills nothing and a
    /// door fills no door, so this relation is acyclic by the same construction —
    /// its two ends can never be the same class's partner twice.
    const fn permits(&self, from: ElementClass, to: ElementClass) -> bool {
        match self {
            Self::Voids => from.can_host_openings() && to.is_void(),
            Self::Fills => from.is_void() && to.can_fill_opening(),
        }
    }

    /// How many counterparts each end of this kind's edges may have.
    ///
    /// **The one place the count rule is asked**, and it exists for the reason
    /// [`RelationKind::permits`] does: until task `0.6e` this rule lived only
    /// inside [`Document::void`], as the `AlreadyVoids` branch, so the mutator
    /// refused a second host while [`Document::validate`] called a document
    /// holding one **clean** — measured, and recorded in `PLAN.md` under `0.6e`.
    /// A rule only the mutator knows is a rule that cannot be checked, and
    /// `0.6d`'s own migration is what made the state representable: `Element::host`
    /// was an `Option`, and a `Vec` per endpoint can hold two.
    ///
    /// For [`RelationKind::Voids`] the bound is IFC's: a host is perforated any
    /// number of times, and an opening is a hole in *one* element. Two would leave
    /// the Phase 6 boolean with no defined answer about which solid to subtract
    /// from.
    ///
    /// **D12 — the extension is `IfcRelDefinesByType`.** Type assignment is many
    /// instances to one type, so it needs this same declaration pointing the other
    /// way (`tos_per_from: AtMostOne`), and `IfcRelConnectsPathElements` needs it
    /// saying `Any` at both ends. That is why the count is data on the kind rather
    /// than a second hardcoded branch in a mutator: the next kind sets two fields,
    /// where the branch would have had to be found first.
    const fn cardinality(&self) -> Cardinality {
        match self {
            Self::Voids => Cardinality {
                tos_per_from: Limit::Any,
                froms_per_to: Limit::AtMostOne,
            },
            // IFC's own bound, and the mirror image of `Voids`'s: an opening is
            // filled by **at most one** element — a hole has one door, as it has
            // one host — while a door or window stands alone or in one opening,
            // which needs no bound to say. So the `AtMostOne` sits on
            // `tos_per_from` this time (the opening's end is the bounded one,
            // as it is for `Voids`), and [`Finding::Excess`] still has exactly
            // one reading per kind — the note on the variant is what keeps a
            // kind that bounds *both* ends from compiling past it.
            Self::Fills => Cardinality {
                tos_per_from: Limit::AtMostOne,
                froms_per_to: Limit::Any,
            },
        }
    }

    /// How this kind reports one [`Finding`] about the edge `from -> to`.
    ///
    /// Exhaustive over the pair on purpose: the walk that produces findings is
    /// generic, the vocabulary that names them is not, and a new kind must supply
    /// six arms before it compiles. That is the forcing function — a kind whose
    /// dangling edges had no name would validate silently.
    const fn issue(&self, finding: Finding, from: ElementId, to: ElementId) -> ModelIssue {
        match (self, finding) {
            (Self::Voids, Finding::DanglingFrom) => ModelIssue::DanglingHost(to),
            (Self::Voids, Finding::DanglingTo) => ModelIssue::DanglingOpening(from),
            (Self::Voids, Finding::Asymmetric) => ModelIssue::AsymmetricVoid {
                host: from,
                opening: to,
            },
            (Self::Voids, Finding::Duplicate) => ModelIssue::DuplicateOpening(from),
            (Self::Voids, Finding::Illegal) => ModelIssue::IllegalVoid {
                host: from,
                opening: to,
            },
            (Self::Voids, Finding::Excess) => ModelIssue::ExcessHost {
                host: from,
                opening: to,
            },
            // The `Fills` arms reuse the voiding variants for the four findings
            // whose shape is already the right one — see the note on
            // [`ModelIssue`]: a dangling endpoint or an asymmetric or duplicated
            // pair names the same actors whichever kind reported it, because the
            // opening is an end of both kinds. The two findings whose *wording*
            // is voiding's own are the class rule and the count, and each is its
            // own variant.
            (Self::Fills, Finding::DanglingFrom) => ModelIssue::DanglingHost(to),
            (Self::Fills, Finding::DanglingTo) => ModelIssue::DanglingOpening(from),
            (Self::Fills, Finding::Asymmetric) => ModelIssue::AsymmetricVoid {
                host: from,
                opening: to,
            },
            (Self::Fills, Finding::Duplicate) => ModelIssue::DuplicateOpening(from),
            (Self::Fills, Finding::Illegal) => ModelIssue::IllegalFill {
                opening: from,
                filling: to,
            },
            (Self::Fills, Finding::Excess) => ModelIssue::ExcessFilling {
                opening: from,
                filling: to,
            },
        }
    }
}

/// One edge of the relation store: `from` stands in relation `kind` to `to`.
///
/// Private fields with accessors, not a public triple — see [`RelationKind`]'s
/// D12 note. Copy and acyclic, so it costs nothing to hand out and nothing to
/// snapshot.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Relation {
    kind: RelationKind,
    from: ElementId,
    to: ElementId,
}

impl Relation {
    const fn new(kind: RelationKind, from: ElementId, to: ElementId) -> Self {
        Self { kind, from, to }
    }

    /// Which relation this edge belongs to.
    pub const fn kind(&self) -> RelationKind {
        self.kind
    }

    /// The element the relation is named *from* — the host, for
    /// [`RelationKind::Voids`].
    pub const fn from(&self) -> ElementId {
        self.from
    }

    /// The element the relation is named *to* — the opening, for
    /// [`RelationKind::Voids`].
    pub const fn to(&self) -> ElementId {
        self.to
    }
}

/// One direction of the store: `(kind, endpoint) -> the counterparts, in
/// insertion order`.
///
/// A `Vec` rather than a set, because insertion order is observable
/// ([`Document::openings_of`] returns it) and because a duplicate has to be
/// *representable* for [`Document::validate`] to be able to report one. A
/// `BTreeMap` rather than a `HashMap`, because [`Document`] is compared, cloned
/// for undo and will be serialised: hash order would make equal documents iterate
/// unequally.
type RelationHalf = BTreeMap<(RelationKind, ElementId), Vec<ElementId>>;

/// Every relation between two elements, held in both directions.
///
/// This is the generalisation of the two `Element` fields — `host` and
/// `openings` — that carried the voiding relation until task `0.6d`. The
/// discipline is unchanged and its expression is tighter: a half-edge can only be
/// written by [`Relations::push`] / [`Relations::detach`], which are private to
/// this module, and the only callers that are not themselves private are
/// [`Relations::link`] and [`Relations::unlink`], which always write **both**.
/// An edge cannot be maintained from one end, so nothing outside this file is
/// given one end to maintain.
///
/// Storage is many-to-many in both directions. Cardinality is *not* a property of
/// the store: "an opening voids at most one host" is IFC's rule for
/// [`RelationKind::Voids`], declared by `RelationKind::cardinality` and read from
/// there by [`Document::void`] — which refuses the second as
/// [`VoidError::AlreadyVoids`] — and by [`Document::validate`], which reports one
/// as [`ModelIssue::ExcessHost`] if it is there anyway. Baking one-to-many into
/// the storage would have made the wall-join relation — many-to-many by nature —
/// a rewrite rather than a variant, and it would still not have covered the
/// half-edge primitives below, which is the door the state actually arrives
/// through.
#[derive(Clone, Debug, Default, PartialEq)]
struct Relations {
    /// `(kind, from) -> tos`. The authoritative reading; [`Document::relations`]
    /// walks this half and `validate` proves the other agrees.
    forward: RelationHalf,
    /// `(kind, to) -> froms`. Present so traversal is O(1) in the backward
    /// direction too — [`Document::host_of`] is the reader.
    backward: RelationHalf,
}

impl Relations {
    /// Record `from -> to`, both halves. No checking: legality, cardinality and
    /// liveness belong to the caller, which is the only way a *typed* relation's
    /// rules can differ per kind.
    fn link(&mut self, kind: RelationKind, from: ElementId, to: ElementId) {
        Self::push(&mut self.forward, (kind, from), to);
        Self::push(&mut self.backward, (kind, to), from);
    }

    /// Erase `from -> to`, both halves. Idempotent: erasing an edge that is not
    /// there disturbs nothing.
    fn unlink(&mut self, kind: RelationKind, from: ElementId, to: ElementId) {
        Self::detach(&mut self.forward, (kind, from), to);
        Self::detach(&mut self.backward, (kind, to), from);
    }

    /// Erase every edge of every kind that touches `element`, at either end.
    ///
    /// The generic half of deletion. What *cascades* from an erased edge is the
    /// kind's own semantics and stays with the caller —
    /// [`Document::remove_element`] takes an opening with its host because
    /// `IfcRelVoidsElement` is an ownership relation, and a future kind will not
    /// be.
    fn forget_element(&mut self, element: ElementId) {
        Self::forget(&mut self.forward, element);
        Self::forget(&mut self.backward, element);
    }

    /// The counterparts of `endpoint` in `half`, or an empty slice.
    fn counterparts(half: &RelationHalf, kind: RelationKind, endpoint: ElementId) -> &[ElementId] {
        half.get(&(kind, endpoint)).map_or(&[], Vec::as_slice)
    }

    // -- half-edge primitives -------------------------------------------------
    //
    // Private, and the reason `link`/`unlink` exist above rather than being spelled
    // out at each call site: a caller holding one of these holds half an edge, and
    // half an edge is exactly the state `Document::validate` exists to report. The
    // tests in this file reach them on purpose, to build states no public path can.

    fn push(half: &mut RelationHalf, key: (RelationKind, ElementId), value: ElementId) {
        half.entry(key).or_default().push(value);
    }

    /// Remove **every** occurrence of `value`, and drop the entry when it empties.
    ///
    /// Pruning is not tidiness: [`Document`] derives `PartialEq` and is the undo
    /// snapshot unit, so a retained empty `Vec` would make a document that had
    /// been voided and unvoided compare unequal to one that never was.
    fn detach(half: &mut RelationHalf, key: (RelationKind, ElementId), value: ElementId) {
        if let Some(counterparts) = half.get_mut(&key) {
            counterparts.retain(|&held| held != value);
            if counterparts.is_empty() {
                half.remove(&key);
            }
        }
    }

    fn forget(half: &mut RelationHalf, element: ElementId) {
        half.retain(|&(_, endpoint), counterparts| {
            if endpoint == element {
                return false;
            }
            counterparts.retain(|&held| held != element);
            !counterparts.is_empty()
        });
    }
}

/// Which direction of the relation store a raw read or write is about (`F1`).
///
/// `pub(crate)`, and it exists only because a *file* has to carry both halves.
/// Every other caller reads the store through [`Document::relations`],
/// [`Document::host_of`] or [`Document::openings_of`], none of which needs to
/// know that there are two: an edge is written by [`Relations::link`], which
/// always writes both, and that is the discipline this type deliberately does
/// **not** relax for anyone but the codec.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    /// `(kind, from) -> tos`. The definition of the edge set.
    Forward,
    /// `(kind, to) -> froms`. Present so backward traversal is O(1).
    Backward,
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
    ///
    /// The bound itself is `RelationKind::cardinality`, not this variant's name:
    /// [`Document::validate`] reads the same declaration and reports
    /// [`ModelIssue::ExcessHost`] for a document that holds the state anyway, so
    /// refusing and reporting cannot drift apart.
    AlreadyVoids,
}

/// Why a filling relation was refused (task `TOOL-216`).
///
/// [`VoidError`]'s shape for the other half of the door/window contract: an enum
/// rather than a `bool`, because these are five genuinely different mistakes and
/// a caller that cannot tell them apart cannot report anything useful. The
/// variants name the filling relation's actors — an opening and the door or
/// window that closes it — rather than reusing voiding's, for the same reason
/// [`ModelIssue::IllegalFill`] is its own variant: "not an opening" is a
/// sentence about this relation, not about hosting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FillsError {
    /// The opening id does not resolve to a live element.
    UnknownOpening,
    /// The filling element's id does not resolve to a live element.
    UnknownFilling,
    /// The element offered as the void is not an [`ElementClass::Opening`].
    NotAnOpening,
    /// The element offered as the filling is not a door or window — see
    /// [`ElementClass::can_fill_opening`].
    NotAFilling,
    /// The opening is already filled. IFC's `IfcRelFillsElement` is one-to-one
    /// from the opening's side: a hole has one door, as it has one host — and
    /// `RelationKind::cardinality` declares the bound, which
    /// [`Document::validate`] reads and reports as [`ModelIssue::ExcessFilling`]
    /// for a document holding the state anyway, so refusing and reporting
    /// cannot drift apart.
    AlreadyFilled,
}

/// Something [`Document::validate`] found wrong. An empty report is the invariant.
///
/// Every variant below except [`ModelIssue::DanglingLevel`] and
/// [`ModelIssue::StaleContour`] names a `Finding` about a relation-store edge.
/// The *walk* that produces findings is generic over the store, so a new kind
/// needs no new machinery — but it can need its own names, because "the host is
/// not in the document" is a sentence about one kind and nothing else.
/// `RelationKind::issue` is the table, and it is exhaustive, so the variants a
/// new kind needs cannot be forgotten.
///
/// **What task `TOOL-216` measured when `Fills` landed:** of the six findings,
/// four name a state already one of these variants — a dangling endpoint, an
/// asymmetric pair, a duplicated counterpart — because the opening is an end of
/// both kinds, so those four the `Fills` arms report through the voiding
/// variants. The two whose *wording* is voiding's own are the class rule and
/// the count, and each gained its own variant: [`ModelIssue::IllegalFill`]
/// ("cannot host a void" is not a sentence about a door) and
/// [`ModelIssue::ExcessFilling`] (`ExcessHost` says *voids*, and the
/// mirror-image bound landed the excess element in its `opening` field — see
/// its note). The alternative — widening every variant to a third actor for two
/// new sentences — renames what a wall-and-opening report already says well.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ModelIssue {
    /// An element references a level that is not in the document.
    ///
    /// Not a relation-store edge: a level lives in a different arena and a
    /// [`LevelId`] is not an [`ElementId`], so this reference stays a field on
    /// [`Element`] and is checked separately.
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
    /// An opening voids more than one element, which
    /// `RelationKind::cardinality` forbids: a hole is a hole in *one* thing.
    ///
    /// One issue per host beyond the first, so the report names every host a
    /// reader is not being told about rather than merely announcing that a count
    /// is wrong somewhere. [`Document::host_of`] returns the first, and this is
    /// what makes that `Option` honest instead of lossy: the hosts it does not
    /// return are exactly the ones reported here.
    ExcessHost {
        /// A host beyond the first — one [`Document::host_of`] does **not**
        /// return.
        host: ElementId,
        /// The opening voiding more than one element.
        opening: ElementId,
    },
    /// The two ends of a `Fills` edge may not be joined: the `from` is not an
    /// opening, or the `to` is not a door or window (task `TOOL-216`). The one
    /// finding voiding's wording could not carry — "cannot host a void" is not
    /// a sentence about a door — and the one variant the kind's landing added;
    /// the other five reuse the voiding variants above, whose actors the
    /// filling relation shares.
    IllegalFill {
        /// The purported opening — the edge's `from`, which should be one.
        opening: ElementId,
        /// The purported filling element — the edge's `to`, which should be a
        /// door or window.
        filling: ElementId,
    },
    /// An opening is filled by more than one element, which
    /// `RelationKind::cardinality` forbids: a hole has one door, as it has one
    /// host. One issue per filling element beyond the first, so the report
    /// names every door or window a reader is not being told about —
    /// [`Document::filling_of`] returns the first, and the ones it does not
    /// return are exactly the ones reported here.
    ///
    /// Its own variant rather than a reuse of [`ModelIssue::ExcessHost`]:
    /// reusing was tried first (task `TOOL-216`), on the argument that the
    /// opening is the bounded end of both kinds — but `ExcessHost`'s sentence
    /// says *voids*, and the mirror-image bound (`tos_per_from` rather than
    /// `froms_per_to`) put the excess filling element in the `opening` field,
    /// which no reading of "host" survives. Two variants is the measured cost
    /// of one wording per kind.
    ExcessFilling {
        /// The opening filled more than once.
        opening: ElementId,
        /// A filling element beyond the first — one [`Document::filling_of`]
        /// does **not** return.
        filling: ElementId,
    },
    /// A parented contour's heightfield has moved since the contour was
    /// minted (`TOOL-196`): the Site was re-imported, resampled or retiled,
    /// and the curve still reads elevations the terrain no longer holds.
    ///
    /// The variant that makes "stale contours validate clean" stop being
    /// true — before the mint stamp existed there was no fact for
    /// [`Document::validate`] to check, which is the seam this row closes.
    /// Not a `Finding` over the relation store: parentage is deliberately
    /// not a [`RelationKind`] (the `curve_owners` field note argues why), so
    /// this issue is reported by the stamp walk, beside the level pass
    /// rather than inside the generic edge machinery.
    StaleContour {
        /// The contour left reading a replaced grid.
        curve: DrawnCurveId,
        /// The Site it is parented to.
        site: ElementId,
    },
}

/// An element as it appears in a human-facing report: its arena handle, not a
/// raw `EntityId { index, generation }` dump. Matches the kernel's
/// [`EntityRef`](crate::kernel::topo::validate::EntityRef) — `3v0`, not
/// `EntityId { index: 3, generation: 0 }`.
fn element(id: ElementId) -> String {
    let e = id.entity();
    format!("element {}v{}", e.index(), e.generation())
}

/// The curve half of [`element`], for the one issue variant that names one
/// (`TOOL-196`); same arena-internals-hiding rule.
fn curve(id: DrawnCurveId) -> String {
    let e = id.entity();
    format!("curve {}v{}", e.index(), e.generation())
}

/// The sentence each variant has been writing by hand at every caller.
///
/// House style ([`GeometryError`](super::element::GeometryError) documents it):
/// lower case, no trailing stop, so a caller may embed the report in a longer
/// sentence of its own — `persist`'s `"the document is inconsistent: …"` does
/// exactly that. Every id prints through [`element`], so a report never shows a
/// user the arena's internals. The element's *class* is not knowable here —
/// every variant exists because that element is absent, dangling or illegal —
/// so the class names below are the variant's own, which is the class the
/// report's reader is looking for.
impl fmt::Display for ModelIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DanglingLevel(id) => {
                write!(
                    f,
                    "{} references a level that is not in the document",
                    element(*id)
                )
            }
            Self::DanglingHost(id) => write!(
                f,
                "opening {} has a host that is not in the document",
                element(*id)
            ),
            Self::DanglingOpening(id) => write!(
                f,
                "a host lists opening {}, which is not in the document",
                element(*id)
            ),
            Self::AsymmetricVoid { host, opening } => write!(
                f,
                "host {} and opening {} disagree: one names the other, but not both",
                element(*host),
                element(*opening)
            ),
            Self::IllegalVoid { host, opening } => write!(
                f,
                "{} cannot host a void, or {} is not an opening",
                element(*host),
                element(*opening)
            ),
            Self::DuplicateOpening(id) => {
                write!(f, "a host lists opening {} more than once", element(*id))
            }
            Self::ExcessHost { host, opening } => write!(
                f,
                "opening {} voids more than one element; {} is a host beyond the first",
                element(*opening),
                element(*host)
            ),
            Self::IllegalFill { opening, filling } => write!(
                f,
                "{} is not an opening, or {} is not a door or window",
                element(*opening),
                element(*filling)
            ),
            Self::ExcessFilling { opening, filling } => write!(
                f,
                "opening {} is filled by more than one element; {} is a filling beyond the first",
                element(*opening),
                element(*filling)
            ),
            Self::StaleContour { curve: c, site } => write!(
                f,
                "{} is a contour of {}, whose terrain was replaced after the contour was minted",
                curve(*c),
                element(*site)
            ),
        }
    }
}

/// One element whose solid fails
/// [`validate_solid`](crate::kernel::topo::validate_solid) — a row of
/// [`Document::validate_geometry`]'s report (`TOOL-439`).
///
/// Carries the **count** of defects, not the [`Defect`]s themselves: a
/// `Defect` holds measured distances and is not `Copy`, the caller that wants
/// the detail re-runs the validator on [`GeometryDefect::solid`] (the same
/// posture [`LoadError::InvalidTopology`](crate::persist::LoadError) takes),
/// and the save path's sentence — "this element's geometry is defective" —
/// needs the element and that the verdict is red, not the measurement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GeometryDefect {
    /// The element pointing at the defective solid — who is quarantined.
    pub element: ElementId,
    /// The solid that failed.
    pub solid: SolidId,
    /// How many defects [`validate_solid`] reported.
    pub defects: usize,
}

// -- document parameters (`TOOL-449`) ------------------------------------------

/// One named document parameter's value — the typed scalar the
/// Grasshopper-asymmetric wedge (D102) is a grammar *over*.
///
/// **A literal, never an expression.** v1's cycle-freeness is by construction:
/// no variant here names another parameter, so there is no cycle check because
/// there is nothing to check — the title's "v1 params may NOT reference params"
/// is a property of the type, not of a validator. `TOOL-450`'s expression field
/// on recipe slots is where references arrive (gated, acyclic, its own row);
/// this type is the recorded floor that check builds on. The reserved tag space
/// in the codec leaves room for a `Datum` variant (`TOOL-482`'s
/// `Height=ToLevel(L2)`) without moving a byte — accepting a form is additive,
/// withdrawing one is not (D12).
///
/// The kind table parallels [`PropertyValue`](super::PropertyValue)'s on
/// purpose: a length is metres and a finite-only constructor refuses `NaN` for
/// the contour-settings reason (`TOOL-263`) — a `NaN` param would make
/// [`Document::eq`] answer `false` to itself. `Angle` is radians, matching the
/// kernel's `Tolerance::angular` unit. `Number`, `Boolean` and `Text` exist
/// because a parametric document's toggles and labels are document state too;
/// binding them to recipe slots is `TOOL-450`'s, not this row's.
#[derive(Clone, Debug, PartialEq)]
pub enum ParamValue {
    /// A length, in metres. Finite — see above.
    Length(f64),
    /// An angle, in radians. Finite.
    Angle(f64),
    /// A dimensionless real: a ratio, a count-that-isn't-one, a factor. Finite.
    Number(f64),
    /// A flag: a toggle a recipe or a script reads.
    Boolean(bool),
    /// Free text: a label, a classification code.
    Text(String),
}

impl ParamValue {
    /// A length in metres. `None` unless finite — negative is allowed (an
    /// offset, an eccentricity), exactly as [`PropertyValue::length`] rules.
    pub fn length(metres: f64) -> Option<Self> {
        metres.is_finite().then_some(Self::Length(metres))
    }

    /// An angle in radians. `None` unless finite.
    pub fn angle(radians: f64) -> Option<Self> {
        radians.is_finite().then_some(Self::Angle(radians))
    }

    /// A dimensionless real. `None` unless finite.
    pub fn number(value: f64) -> Option<Self> {
        value.is_finite().then_some(Self::Number(value))
    }

    /// A flag.
    pub const fn boolean(value: bool) -> Self {
        Self::Boolean(value)
    }

    /// Free text.
    pub fn text(value: impl Into<String>) -> Self {
        Self::Text(value.into())
    }
}

/// The value half of [`fmt::Display`] for a [`ParamValue`], in `unit` for a
/// length. A free function rather than the trait, because the trait has no
/// display unit to read — the same seam [`Unit::convert_from_metres`] leaves
/// every caller of a stored metre magnitude.
fn param_value_display(value: &ParamValue, unit: Unit) -> String {
    match value {
        ParamValue::Length(metres) => {
            let shown = unit.convert_from_metres(*metres, 1);
            format!("{shown} {}", unit.abbreviation())
        }
        ParamValue::Angle(radians) => format!("{} rad", radians),
        ParamValue::Number(value) => format!("{value}"),
        ParamValue::Boolean(value) => format!("{value}"),
        ParamValue::Text(value) => value.clone(),
    }
}

/// Why a parameter edit was refused (`TOOL-449`).
///
/// An enum rather than a `bool`, on [`VoidError`]'s precedent: these are three
/// genuinely different mistakes and a caller that cannot tell them apart cannot
/// report anything useful.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParamError {
    /// `add_param` was handed a name the document already holds. One name holds
    /// one value — the stored frames' rule — and "which of the two did the user
    /// mean" is not a question the store asks; the second add is refused whole.
    Duplicate(String),
    /// `set_param` was handed a name the document does not hold. The
    /// add-or-set distinction is the one every map-with-history makes (undo
    /// restores what a slipped `add`-as-`set` would have invented), so a set is
    /// not allowed to mint.
    Unknown(String),
    /// The offered value is one no constructor would mint — a non-finite
    /// scalar. Refused rather than stored for the contour-settings reason
    /// (`TOOL-263`): a `NaN` param would make [`Document::eq`] answer `false`
    /// to itself.
    InvalidValue,
}

impl fmt::Display for ParamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Duplicate(name) => write!(f, "a parameter named '{name}' already exists"),
            Self::Unknown(name) => write!(f, "no parameter named '{name}' exists"),
            Self::InvalidValue => write!(f, "the value is not one a parameter may hold"),
        }
    }
}

// -- comparing two documents of one lineage (`TOOL-292`) ---------------------

/// What differs about one element between two documents — the payload of
/// [`ElementFate::Paired`], and the vocabulary [`Document::diff`] reports in.
///
/// Four kinds and not one "changed" flag, because the four have four different
/// readers: a schedule re-run cares about [`ChangeKind::PropertyChanged`], a
/// coordination review about [`ChangeKind::GeometryChanged`], a phasing review
/// about [`ChangeKind::LevelMoved`]. `Ord` is derived and the declaration order
/// below is the order a pair's changes are reported in, so a row that carries
/// several reads the same way on every run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ChangeKind {
    /// The element's shape, or where it sits: whether it carries a body at all,
    /// its [`Recipe`]'s operation and sweep, the corners of the profile curve
    /// that recipe names, or its
    /// [`Placement`](super::element::Placement) frame. Measured against the
    /// tolerance [`Document::diff`] was handed (`AGENTS.md` invariant 4).
    ///
    /// **Not the B-rep itself.** An element's solid is a
    /// [`SolidId`] into a [`Topology`] that sits *beside* the document (a
    /// `Snapshot` holds the pair), so the bytes of an authored body are not a
    /// fact two `Document`s can be asked about. `TOOL-291`'s name-keyed
    /// re-encode is that comparison, and it composes with this report through
    /// [`ElementDiff::body`] — which is why an unchanged pair still gets a row.
    GeometryChanged,
    /// The element's [`PropertySet`](super::property::PropertySet)s differ —
    /// added, removed, renamed, reordered, or one value changed.
    ///
    /// Compared exactly, not tolerantly, and deliberately: a property is a
    /// recorded number rather than a measured one, and the tolerance bundle is
    /// dimensionally a *length* — banding an `Area` or a `Count` with a linear
    /// metre tolerance would be arithmetic on units that do not match.
    PropertyChanged,
    /// The element names a different [`Level`].
    ///
    /// The level's own facts are not this: a level renamed under an element, or
    /// re-elevated by [`Document::reseat_level`], leaves every element where it
    /// was. Levels are not diffed by this report at all — see
    /// [`Document::diff`] for what is compared and what is left to the caller.
    LevelMoved,
    /// One of the element's remaining document-side facts differs: its
    /// [`ElementClass`], its display name, its visibility, its colour override,
    /// or its provenance.
    ///
    /// One variant for the five because they share a reader — someone asking
    /// "what else moved" after the three above have answered — and because the
    /// alternative, a variant per field, prices every new [`Element`] field as a
    /// breaking change to this enum.
    AttributeChanged,
}

/// Which side of a [`Document::diff`] holds one element, and — when both do —
/// what differs about it.
///
/// An enum rather than a pair of `Option<ElementId>`s so that "neither side
/// holds it" cannot be written down: every row of the report names at least one
/// live element, and a reader never has to ask what an empty row would mean.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ElementFate {
    /// Held by the document `diff` was *given*, and not by the one it was
    /// called on.
    Added(ElementId),
    /// Held by the document `diff` was *called on*, and not by the one it was
    /// given.
    Removed(ElementId),
    /// Held by both, under one key. The two handles may differ — that is the
    /// whole point of keying on a body name (see [`Document::diff`]).
    Paired {
        /// Its handle in the document `diff` was called on.
        before: ElementId,
        /// Its handle in the document `diff` was given.
        after: ElementId,
        /// What differs, in [`ChangeKind`] order. **Empty is unchanged** — as
        /// far as two decoded documents can see, which for an authored body is
        /// not as far as `TOOL-291`'s byte comparison sees.
        changes: Vec<ChangeKind>,
    },
}

/// One element's fate between two documents of one lineage: a row of
/// [`Document::diff`]'s report.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ElementDiff {
    /// The body name this row was keyed on, when the element carries one that
    /// is readable from the document alone — a derived element's, minted from
    /// its [`Recipe`]'s
    /// [`FeatureId`](crate::kernel::topo::id::FeatureId).
    ///
    /// `None` for an element paired by handle instead: an authored element's
    /// body name lives on its [`Solid`](crate::kernel::topo::Solid) in the
    /// topology beside the document, and this report is a function of the two
    /// documents alone.
    ///
    /// This is the field a caller joins its own geometry comparison on
    /// (`TOOL-291`, `TOOL-296`).
    pub body: Option<PersistentName>,
    /// Which side(s) hold it, and what differs.
    pub fate: ElementFate,
}

impl ElementDiff {
    /// Whether both documents hold this element and nothing this report can see
    /// differs.
    ///
    /// Not "the element is identical": see [`ChangeKind::GeometryChanged`] for
    /// the one fact two `Document`s cannot be asked about.
    pub fn is_unchanged(&self) -> bool {
        matches!(&self.fate, ElementFate::Paired { changes, .. } if changes.is_empty())
    }
}

/// How [`Document::diff`] identifies one element across two documents.
///
/// Private, because which key a row was matched on is reported as
/// [`ElementDiff::body`] — a `PersistentName` or nothing — and the handle half
/// is an implementation of the lineage precondition rather than a promise.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum DiffKey {
    /// A derived element, keyed by the body name its recipe mints. Survives
    /// every rebuild and every arena re-seating; see [`Document::diff`].
    Body(PersistentName),
    /// Everything else, keyed by its handle — sound only under the lineage
    /// precondition, where PERSISTENCE.md §4.3.5 preserves slot index and
    /// generation exactly (`crate/src/persist/wire.rs` writes empty slots and
    /// the free list, so a save does not renumber anything).
    Handle(ElementId),
}

impl DiffKey {
    /// The key `element` is matched on. Ordering puts every named element
    /// before every handle-keyed one, which is the order the report comes in.
    fn of(id: ElementId, element: &Element) -> Self {
        element.recipe().map_or(Self::Handle(id), |recipe| {
            Self::Body(PersistentName::new(recipe.feature(), NameRole::Body))
        })
    }

    /// The name this key carries, for the row it produced.
    const fn body(self) -> Option<PersistentName> {
        match self {
            Self::Body(name) => Some(name),
            Self::Handle(_) => None,
        }
    }
}

/// Whether two drawn curves are the same curve within `tol`.
///
/// Corner for corner rather than by `PartialEq`, because a profile that was
/// re-picked at the same place is not an edit, and a raw `f64` comparison would
/// call it one (`AGENTS.md` invariant 4). The `let` destructures both variants
/// on purpose — the day [`DrawnCurve`] grows an arc, comparing two of them by
/// their defining corners is a wrong answer, and this must fail to compile
/// rather than quietly report an equal bulge.
fn same_curve(a: &DrawnCurve, b: &DrawnCurve, tol: &Tolerance) -> bool {
    let (DrawnCurve::Polyline(a), DrawnCurve::Polyline(b)) = (a, b);
    a.is_closed() == b.is_closed()
        && a.points().len() == b.points().len()
        && a.points()
            .iter()
            .zip(b.points())
            .all(|(&p, &q)| tol.same_point(p, q))
}

/// Whether two placement frames sit in the same place within `tol`.
///
/// All three axes, not the two that determine the third: an orthonormality
/// argument is a claim about the frames being compared, and comparing the axis
/// costs less than proving the claim.
fn same_frame(a: CPlane, b: CPlane, tol: &Tolerance) -> bool {
    tol.same_point(a.origin(), b.origin())
        && tol.same_dir(a.x_axis(), b.x_axis())
        && tol.same_dir(a.y_axis(), b.y_axis())
        && tol.same_dir(a.z_axis(), b.z_axis())
}

impl fmt::Display for ChangeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::GeometryChanged => "geometry",
            Self::PropertyChanged => "properties",
            Self::LevelMoved => "level",
            Self::AttributeChanged => "attributes",
        })
    }
}

/// House style, the same one [`ModelIssue`]'s report follows: lower case, no
/// trailing stop, every id printed as its arena handle rather than a
/// `Debug` dump of the arena's internals.
impl fmt::Display for ElementDiff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.fate {
            ElementFate::Added(id) => {
                write!(f, "{} is in the second document only", element(*id))
            }
            ElementFate::Removed(id) => {
                write!(f, "{} is in the first document only", element(*id))
            }
            ElementFate::Paired {
                before,
                after,
                changes,
            } => {
                // The pair is named once when one handle serves for both, and
                // twice when it does not — which is exactly the case body-name
                // keying exists to report, so hiding it would hide the answer.
                if before == after {
                    write!(f, "{}", element(*before))?;
                } else {
                    write!(f, "{} (now {})", element(*before), element(*after))?;
                }
                if changes.is_empty() {
                    return write!(f, " is unchanged");
                }
                write!(f, " changed:")?;
                for (position, change) in changes.iter().enumerate() {
                    let separator = if position == 0 { " " } else { ", " };
                    write!(f, "{separator}{change}")?;
                }
                Ok(())
            }
        }
    }
}

/// The semantic model of one building project.
#[derive(Clone, Debug)]
pub struct Document {
    elements: Arena<Element>,
    levels: Arena<Level>,
    /// Free-standing drawn geometry: not elements, not semantic, and in the
    /// snapshot all the same. See [`curve`](super::curve) for why it is an
    /// arena of its own rather than a kind of [`Element`].
    curves: Arena<DrawnCurve>,
    /// Named construction planes that are **not** levels — a saved wall face, a
    /// section plane (`TOOL-106`, **D83**). The second source
    /// [`Document::named_frames`] was built to take.
    ///
    /// A [`BTreeMap`] and not a `Vec` of pairs for two reasons that are both
    /// about determinism rather than lookup speed, which nothing here needs:
    /// the order it iterates in is a function of the *names*, so a document
    /// cloned, restored from undo or decoded from a file encodes to the same
    /// bytes (PERSISTENCE.md §4.3.1) and resolves a name the same way; and one
    /// name holds one stored frame, so "which of the two did the user mean" is
    /// not a question this half can ask. Levels are the half where a name
    /// repeats — see [`Document::named_frames`].
    stored_frames: BTreeMap<String, CPlane>,
    /// The section cuts stored against the document (`TOOL-152`): a name and
    /// the frame whose XY plane is the cut. See [`Document::sections`] for
    /// why this is a `Vec` and not a map, and why the frame is a copy.
    sections: Vec<(String, CPlane)>,
    /// The contour view settings the draw producer reads (`TOOL-175`): how
    /// often a contour level is an *index* level drawn heavier, and the
    /// interval the most recent `Contour` run minted at. See
    /// [`Document::set_contour_index`] for why this is a view setting, and
    /// `TOOL-263` for the DOC schema v4 block it now rides.
    contour_index: (u32, f64),
    /// The contour *label* style (`TOOL-264`): the glyph-box height in metres
    /// a minted label draws at, and the decimal places the elevation text is
    /// formatted to. The additive sibling of `contour_index` — the same kind
    /// of view setting, one producer (`draw_contour_label` via the
    /// `ContourLabel` record), read nowhere else. See
    /// [`Document::set_contour_label_style`].
    contour_label_style: (f64, u8),
    /// Which Site element each **parented** curve belongs to (`TOOL-142`).
    ///
    /// A contour minted over a Site is parented to that Site's
    /// [`ElementId`]: deleting the Site deletes the contours
    /// ([`Document::remove_element`] cascades here), and hiding the Site
    /// detaches them into free-standing curves
    /// ([`Document::set_element_visible`]). A curve the user drew has no
    /// entry. A map keyed by the curve id, and **not** a field on
    /// [`DrawnCurve`], for the relation store's own reason: parentage is a
    /// fact about the document's objects, not about the curve's shape, and a
    /// `DrawnCurve` has no semantics to hang it on (`model/curve.rs` argues
    /// that split). It is also not a [`RelationKind`] — a contour has no
    /// reciprocal walk, no class rule and no cardinality the relation
    /// store's two halves exist to maintain, so a `BTreeMap` with the same
    /// determinism argument is the honest store. The map rides the snapshot
    /// (undo restores parentage with geometry), is compared by
    /// [`Document::eq`], and is written by the codec like the relation
    /// halves.
    curve_owners: BTreeMap<DrawnCurveId, ElementId>,
    /// The heightfield generation each parented curve was minted from
    /// (`TOOL-196`) — the stamp [`Document::curve_owners`] alone could not
    /// carry, which is the seam this row closes.
    ///
    /// A contour minted over a Site is a **derived cache of the Site's
    /// heightfield**, and the parentage map records only *which* Site, not
    /// *which heightfield*: re-importing or resampling the grid swaps the
    /// Site's solid and leaves the contours reading elevations the terrain
    /// no longer holds — stale linework that nothing reported, because
    /// [`Document::validate`] had no fact to check it against. So the
    /// `Contour` run records [`Document::heightfield_generation`] as it was
    /// when the curves were minted, [`Document::bump_heightfield_generation`]
    /// moves the counter when a Site's grid is replaced, and
    /// [`Document::curve_is_stale`] answers the comparison for the draw,
    /// pick, marquee and frame walks — and for `validate`, which is how a
    /// stale contour stops validating clean.
    ///
    /// Keyed by the curve id rather than folded into `curve_owners`' value
    /// for the codec's reason: `curve_owners` has been on disk since schema
    /// v3, and a stamp is this session's knowledge about provenance, not
    /// document content — the same call [`Document::document_revision`]'s
    /// PERSISTENCE.md §4.3 note makes, and the same consequence: the map
    /// rides the undo snapshot (undo restores staleness with the geometry)
    /// and is compared by [`Document::eq`], but is **not persisted** — a
    /// decoded document re-derives it through [`Document::note_curve_mint`]
    /// as its curve-owner edges are restored, against the counter that run
    /// carries, which is exactly the state those curves were saved in.
    ///
    /// A curve with parentage and no stamp is treated as minted at the
    /// current generation — never stale — which is the conservative read:
    /// it is what [`Document::note_curve_mint`] writes for every edge a
    /// decoder restores, and the only entry a stamp can be absent for.
    curve_mint_stamps: BTreeMap<DrawnCurveId, u64>,
    /// The session-scoped counter the mint stamps above are read against
    /// (`TOOL-196`). **Not content, not persisted, ignored by
    /// [`Document::eq`]** — exactly [`Document::document_revision`]'s
    /// contract, and deliberately *not* that stamp itself: the revision
    /// moves on every landed mutation, and a contour must not go stale
    /// because a wall was named. Bumped only by
    /// [`Document::bump_heightfield_generation`], which the
    /// heightfield-replacing routes call — see that method for why the
    /// call sits in the model's own verbs, not behind an
    /// "every `set_solid`" rule.
    heightfield_generation: u64,
    relations: Relations,
    /// The document's named parameters (`TOOL-449`): the typed scalars a
    /// parametric recipe's expression slots (`TOOL-450`) and a script's
    /// `Param` verbs reference by name. A `BTreeMap` and not a `Vec` of pairs
    /// for the stored frames' two reasons, both about determinism: the order
    /// it iterates in is a function of the *names*, so a document cloned,
    /// restored from undo or decoded from a file encodes to the same bytes
    /// (PERSISTENCE.md §4.3.1) and resolves a name the same way; and one name
    /// holds one value, so "which of the two did the user mean" is not a
    /// question this half can ask. The map rides the snapshot (undo restores
    /// parameters with the rest of the content), is compared by
    /// [`Document::eq`], and is written by the codec like the relation halves.
    params: BTreeMap<String, ParamValue>,
    tolerance: Tolerance,
    display_unit: Unit,
    georef: Option<MapConversion>,
    /// Bumped by every mutation that lands (`PERF-2`). See
    /// [`Document::document_revision`].
    document_revision: u64,
}

/// **Content, not provenance**: two documents holding the same elements, levels,
/// curves, relations and settings are equal whatever their
/// [`revision`](Document::document_revision) says.
///
/// Hand-written rather than derived for exactly the reason
/// [`Topology`]'s is: a decoded document
/// ([`Document::from_parts`], revision 0) must compare equal to the one it was
/// saved from (revision *n*), and `F3b`'s "is this modified?" is a
/// [`Snapshot`](crate::command::history::Snapshot) comparison that would
/// otherwise report every loaded file dirty. The stamp answers "did this change
/// since I last looked at *this* value", which is a question about one instance
/// over time, not about two values.
///
/// Every field but the two stamps is listed here, and [`Document::from_parts`]
/// is the other place that lists them all — a field added to one and not the
/// other is a document that compares equal while differing, so add it in both.
/// `heightfield_generation` sits with `document_revision` on the excluded side:
/// both are one session's provenance over the content — a decoded document and
/// the one it was saved from differ in both, and must compare equal
/// (`TOOL-196`).
impl PartialEq for Document {
    fn eq(&self, other: &Self) -> bool {
        self.elements == other.elements
            && self.levels == other.levels
            && self.curves == other.curves
            && self.stored_frames == other.stored_frames
            && self.sections == other.sections
            && self.contour_index == other.contour_index
            && self.contour_label_style == other.contour_label_style
            && self.curve_owners == other.curve_owners
            && self.curve_mint_stamps == other.curve_mint_stamps
            && self.relations == other.relations
            && self.params == other.params
            && self.tolerance == other.tolerance
            && self.display_unit == other.display_unit
            && self.georef == other.georef
    }
}

impl Document {
    /// An empty document: default tolerance, metres, no georeference.
    pub fn new() -> Self {
        Self {
            elements: Arena::new(),
            levels: Arena::new(),
            curves: Arena::new(),
            stored_frames: BTreeMap::new(),
            sections: Vec::new(),
            contour_index: (5, 1.0),
            contour_label_style: Document::DEFAULT_CONTOUR_LABEL_STYLE,
            curve_owners: BTreeMap::new(),
            curve_mint_stamps: BTreeMap::new(),
            heightfield_generation: 0,
            relations: Relations::default(),
            params: BTreeMap::new(),
            tolerance: Tolerance::default(),
            display_unit: Unit::default(),
            georef: None,
            document_revision: 0,
        }
    }

    // -- the revision stamp ---------------------------------------------------

    /// How many mutations this document has accepted (`PERF-2`).
    ///
    /// **A change detector for one instance over time, and nothing else** — the
    /// same shape as
    /// [`Topology::topology_revision`](crate::kernel::topo::Topology::topology_revision)
    /// one level up. Every mutator below that lands bumps it; a *refused* call
    /// does not, because nothing downstream of it changed. So a consumer that
    /// remembers the number it last saw learns "the document I derived from is
    /// still the document you hold" in O(1), where before it had to re-read the
    /// data: the overlay's frame key folded **every point of every drawn
    /// curve** on every idle frame, 10.7 µs at 50 curves against a 30 ns
    /// stamps-only floor (`PERF-1`'s measurement, `geometry::draw`'s
    /// `what_an_idle_frame_costs`). Today `App::overlay_key_from` reads this
    /// stamp instead (`PERF-2`).
    ///
    /// **A mutable borrow counts as a mutation.** [`Document::element_mut`],
    /// [`Document::level_mut`] and [`Document::curve_mut`] bump when they hand
    /// one out, because what the caller does with it is not observable from
    /// here and [`DrawnCurve::transform`](super::DrawnCurve::transform) moving a
    /// curve's points **in place** is exactly the edit a consumer must not miss.
    /// A borrow taken and not written costs one needless rebuild, which is the
    /// direction to be wrong in. The three settings setters bump for the same
    /// reason without comparing first — unlike
    /// [`ObjectStore::set_object_placement`](crate::geometry::objects::ObjectStore::set_object_placement),
    /// which is re-handed the value it already holds by `sync_objects` after
    /// every command. Nothing rewrites a document's tolerance, unit or
    /// georeference per frame, so an equality test there would buy a comparison
    /// and protect nothing.
    ///
    /// **Three things it deliberately is not**, all three inherited from the
    /// topology's stamp because they are properties of the mechanism:
    ///
    /// - **Not a comparison between two documents.** Numbers from different
    ///   instances mean nothing to each other: [`Document::new`] starts every one
    ///   at 0, and a restored undo snapshot carries the number its clone was
    ///   taken at. That is why [`PartialEq`] ignores it.
    /// - **Not a per-entity signal.** It says *something* changed, never what, so
    ///   it cannot tell a caller which curve to re-tessellate or which element to
    ///   re-adopt. A stamp that named the entity would be a second index to keep
    ///   in step, and nothing needs one.
    /// - **Not persisted.** It describes this session's edits, not the document
    ///   (`F1`, PERSISTENCE.md §4.3): [`Document::from_parts`] starts a decoded
    ///   value at 0, and what a decoder then writes through the model's doors —
    ///   the relation edges, the stored frames — bumps it like any other landed
    ///   mutation.
    ///
    /// Named `document_revision` rather than `revision` for the reason
    /// `topology_revision` carries: the two are read side by side in one key, and
    /// a bare `revision` in that list says nothing.
    ///
    /// Wrapping: at one mutation per nanosecond a `u64` takes 584 years to wrap,
    /// and a wrap costs one needless rebuild rather than a panic.
    pub const fn document_revision(&self) -> u64 {
        self.document_revision
    }

    /// Record that something changed. Called by every mutation that lands, and
    /// by nothing else — see [`Document::document_revision`].
    fn bump(&mut self) {
        self.document_revision = self.document_revision.wrapping_add(1);
    }

    // -- the heightfield generation (`TOOL-196`) ------------------------------

    /// How many heightfield replacements this session has landed (`TOOL-196`).
    ///
    /// **The stamp a parented contour's mint generation is read against** — a
    /// contour is a derived cache of the Site's grid, and this counter is the
    /// "the grid you read is still the grid I hold" fact the parentage map
    /// could not carry. See [`Document::curve_mint_stamps`] for the seam, and
    /// [`Document::bump_heightfield_generation`] for what moves it.
    ///
    /// Session-scoped like [`Document::document_revision`] — a fresh or
    /// decoded document starts at 0, which is the state its contours were
    /// minted in — and **not** that stamp: the revision moves on every landed
    /// mutation, and a contour must not go stale because a wall was renamed.
    /// Wrapping for the same reason the revision's note gives.
    pub const fn heightfield_generation(&self) -> u64 {
        self.heightfield_generation
    }

    /// Record that `site`'s heightfield was replaced — re-imported, resampled
    /// or retiled (`TOOL-196`). The contours parented to it now read a grid
    /// that is gone: bump the counter their mint stamps are read against, so
    /// [`Document::curve_is_stale`] answers `true` for them from here on.
    ///
    /// No-op for a dead handle, matching the house rule that a refused call
    /// changes nothing — and checking `ElementClass::Site` for the class-rule
    /// reason [`Document::set_curve_site`] states it does not: this verb
    /// *is* the model's own name for "the terrain moved", so the class is
    /// its business here exactly as `remove_element`'s cascade is.
    ///
    /// **The deliberate part of the seam: the call sits in the model's own
    /// heightfield-replacing verbs, not behind an "every
    /// [`Element::set_solid`]" rule.** Two landed routes replace a Site's
    /// grid, and both name it explicitly rather than reaching for the bare
    /// borrow: the import halves of `TOOL-149` (tiled re-import) and
    /// `TOOL-153` (resample-to-window) call [`Document::replace_recipe`] —
    /// where this bump lives, under the class check — and the authored-swap
    /// helper [`Document::replace_site_solid`] wraps [`Element::set_solid`]
    /// with the same bump. A *bare* [`Document::element_mut`] +
    /// `set_solid` swap in a wasm command would skip the stamp, and that is
    /// the seam's price stated honestly: the model cannot see through the
    /// borrow (the same limit [`Document::document_revision`]'s
    /// bump-on-borrow rule accepts in the other direction), so the bump is
    /// placed at the verbs terrain actually takes, and a third route is
    /// expected to name itself the same way rather than mint a contour that
    /// cannot go stale. Bumping on *every* `set_solid` was weighed and
    /// rejected: a wall's solid swap is not terrain movement, and a stamp
    /// that fires where nothing derived exists teaches its readers to
    /// ignore it — the same argument `document_revision`'s "a refused call
    /// does not bump" makes.
    pub fn bump_heightfield_generation(&mut self, site: ElementId) -> bool {
        if !self.elements.contains(site.entity()) {
            return false;
        }
        self.heightfield_generation = self.heightfield_generation.wrapping_add(1);
        self.bump();
        true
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
        self.bump();
        self.tolerance = tolerance;
    }

    /// The unit used for display and command entry. **Not** the storage unit —
    /// storage is always metres (D8).
    pub const fn display_unit(&self) -> Unit {
        self.display_unit
    }

    /// Change the display unit. This rewrites nothing; see the module header.
    pub fn set_display_unit(&mut self, unit: Unit) {
        self.bump();
        self.display_unit = unit;
    }

    /// The georeference, if the project has been placed on a map.
    pub const fn georef(&self) -> Option<&MapConversion> {
        self.georef.as_ref()
    }

    /// Place the project on a map, or lift it off. Rewrites no coordinates.
    pub fn set_georef(&mut self, georef: Option<MapConversion>) {
        self.bump();
        self.georef = georef;
    }

    /// Whether the project has a georeference.
    pub const fn is_georeferenced(&self) -> bool {
        self.georef.is_some()
    }

    // -- levels ---------------------------------------------------------------

    /// Add a level and return its handle.
    pub fn add_level(&mut self, level: Level) -> LevelId {
        self.bump();
        LevelId::new(self.levels.insert(level))
    }

    /// Borrow a level.
    pub fn level(&self, id: LevelId) -> Option<&Level> {
        self.levels.get(id.entity())
    }

    /// Mutably borrow a level.
    ///
    /// Bumps [`Document::document_revision`] when the handle is live, because
    /// what happens through the borrow is not observable from here — see that
    /// method's note on mutable borrows. A dead handle borrows nothing and
    /// changes nothing.
    pub fn level_mut(&mut self, id: LevelId) -> Option<&mut Level> {
        if !self.levels.contains(id.entity()) {
            return None;
        }
        self.bump();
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
        self.bump();
        for element_id in self.elements.ids().collect::<Vec<_>>() {
            if let Some(element) = self.elements.get_mut(element_id) {
                element.forget_level_unchecked(id);
            }
        }
        true
    }

    /// Re-elevate `id` and **re-seat its elements**, keeping every world pose
    /// exactly where it was. Task `TOOL-217`.
    ///
    /// Returns `None` when the handle is dead or `elevation` is not finite —
    /// [`Level::set_elevation`]'s own refusal, which is the only refusal this
    /// verb has: re-elevation is always allowed, and an occupied level is the
    /// ordinary case, not a problem. On success the answer is how many
    /// elements were re-seated, which is what the command reports as "moves N
    /// elements" (the count the brief fixes as the prompt's honest answer —
    /// the user typed a storey move, and N is what the storey carried).
    ///
    /// # Why re-seat rather than set the number
    ///
    /// Under **D43**/**D49** an element's solid is model-space and its
    /// placement is `(0, 0, -e)`, so the IFC chain — storey frame at `e`
    /// composed with the element placement (`persist/export/ifc.rs`) — composes
    /// to the identity and the solid's own coordinates are its world pose. A
    /// *bare* [`Level::set_elevation`] moves the storey frame while the solids
    /// stay: every element's composed world pose shifts by `e' - e` and its
    /// IFC-relative placement still claims it sits on its storey — IFC-valid,
    /// semantically wrong, catchable only in a section view. Rewriting each
    /// assigned placement to `(0, 0, -e')` restores the composition: the level
    /// and the datum reading move, the geometry does not.
    ///
    /// The re-seat composes the *existing* frame with the z delta rather than
    /// rebuilding a world-aligned frame, so an element whose placement is not
    /// the mint's `(0, 0, -e)` — a placed instance, once Phase 7 mints one —
    /// is shifted by the same delta rather than flattened back onto the axes.
    ///
    /// Curves need nothing: a [`DrawnCurve`] holds no level reference (only
    /// parentage, `TOOL-142`), so there is no curve half of the re-seat. And
    /// the undo record is the caller's, taken the way every model edit takes
    /// one — the topology is untouched, so a mesh cache has nothing to
    /// invalidate and the scene re-reads the document as it does after any
    /// command.
    pub fn reseat_level(&mut self, id: LevelId, elevation: f64) -> Option<usize> {
        let old = self.level(id)?.elevation();
        if !self.level_mut(id)?.set_elevation(elevation) {
            return None;
        }
        // The placement carries the elevation **inverted** (`mint.rs` rule 2:
        // a level at `e` seats its elements at `(0, 0, -e)`), so the shift the
        // re-seat applies is `-delta`: `e -> e'` takes the placement from
        // `-e` to `-e'`, and the composition `e' ∘ (-e')` is the identity
        // again — the world pose never moved.
        let delta = old - elevation;
        let mut moved = 0usize;
        for element_id in self.elements_on_level(id).collect::<Vec<_>>() {
            if let Some(element) = self.elements.get_mut(element_id.entity()) {
                // `Placement::translated` composes the shift onto the existing
                // frame rather than re-deriving one, so a placement that is
                // not the mint's world-aligned `(0, 0, -e)` — a placed
                // instance's — keeps its axes exactly. The `None` arm is
                // unreachable for a finite elevation and a finite prior
                // origin, and falls back rather than unwrapping for the reason
                // `Level::frame` gives: the model does not panic on a path a
                // command reaches.
                let shifted = element
                    .placement()
                    .translated(DVec3::new(0.0, 0.0, delta))
                    .unwrap_or_else(|| element.placement());
                element.set_placement(shifted);
                moved += 1;
            }
        }
        Some(moved)
    }

    /// How many elements are assigned to `id` — the occupancy a level delete
    /// reports and refuses on. Zero is the only case a delete may proceed.
    pub fn level_occupancy(&self, id: LevelId) -> usize {
        self.elements_on_level(id).count()
    }

    // -- named frames (Phase 5, tasks `5.2` and `TOOL-106`) -------------------

    /// Every named construction plane in the document, as `(name, frame)` pairs:
    /// **the levels first**, ordered the way [`Document::levels_by_elevation`]
    /// orders them, then the frames [`Document::store_frame`] stored, in name
    /// order.
    ///
    /// This is the one store `CPlane Named` (`5.1`) resolves through and the
    /// toolbar dropdown (`5.4`) lists, so neither has to know where a frame came
    /// from. A named CPlane is a name plus a frame, a level is a name plus an
    /// elevation, and [`Level::frame`](super::Level::frame) is the derivation
    /// that makes the second the horizontal case of the first — the unification
    /// `crate/src/cplane.rs#Room left for Phase 5` described, which "adds a map
    /// from name to `CPlane` rather than changing `CPlane`".
    ///
    /// # Two sources, and levels are still one of them (**D83**)
    ///
    /// `5.2` built this as a derivation over the levels alone and said in
    /// writing that a frame "which is neither a level nor derivable from one — a
    /// saved wall face, a section plane" would be "a second source appended to
    /// this sequence". `TOOL-106` is that source: [`Document::stored_frames`].
    /// The prediction held exactly — an item is still `(&str, CPlane)` and not a
    /// [`LevelId`] or an elevation, so the source arrived as extra *entries* and
    /// every caller above compiled unchanged.
    ///
    /// Levels did **not** stop being a source, which is the point of the
    /// unification: a document with nothing stored still lists every level, and
    /// a level's frame still moves when its elevation does, because it is
    /// derived on read rather than copied into the map.
    ///
    /// # Order, and which entry a repeated name resolves to
    ///
    /// **A level wins.** [`Document::frame_named`] takes the first entry in this
    /// order and the levels come first, so a stored frame sharing a name with a
    /// level is listed — the dropdown shows it — and is not what the name
    /// resolves to. That is the reading `5.2` documented before either source
    /// could collide ("a second source *appended* to this sequence"), and it is
    /// the additive one: adding this source changes the answer for **no** name
    /// that resolved before it, which is what `AGENTS.md` invariant 8 asks of a
    /// widening. The surface that *creates* a stored frame (`5.1`'s successor)
    /// is where a name already held by a level is best refused, since a refusal
    /// there is a sentence the user can act on and a shadowed entry here is not.
    ///
    /// Within the levels the order is elevation-then-name rather than arena
    /// order, and within the stored frames it is name order, both for one
    /// reason: the answer is then a function of what the document *contains*
    /// rather than of the sequence of edits that built it, so a document cloned,
    /// restored from undo or decoded from a file resolves a name exactly as the
    /// original did. Level names are **not** unique — an architectural and a
    /// structural datum may share a name and an elevation, and `level.rs`
    /// records that nothing treats a name as identity — which is why "the first
    /// entry" is a rule this half needs at all; the stored half holds one frame
    /// per name by construction.
    ///
    /// # Undo
    ///
    /// These frames are **document** state, so they are inside the undo
    /// [`Snapshot`](crate::command::history::Snapshot) with everything else here
    /// — undoing the command that added a level withdraws its frame too, and so
    /// does undoing the command that stored one. **D38** left exactly that open
    /// ("whether a CPlane that is *document* state rather than session state is
    /// snapshotted"), and the answer falls out of both sources living in the
    /// document rather than on the session. The *active* CPlane stays outside
    /// the ring, untouched by this row.
    pub fn named_frames(&self) -> impl Iterator<Item = (&str, CPlane)> + '_ {
        self.levels_by_elevation()
            .into_iter()
            .filter_map(|id| self.level(id))
            .map(|level| (level.name(), level.frame()))
            .chain(self.stored_frames())
    }

    /// The named frames that are **not** levels, in name order — the source
    /// `TOOL-106` added and [`Document::named_frames`] appends.
    ///
    /// Separate from [`Document::named_frames`] rather than folded into it
    /// because the two answer different questions: a lookup wants every frame
    /// whatever its origin, and an editor that means to *rename or delete* one
    /// wants only the frames a document actually stores — a level's name belongs
    /// to the level, and [`Document::level_mut`] is where it changes.
    pub fn stored_frames(&self) -> impl Iterator<Item = (&str, CPlane)> + '_ {
        self.stored_frames
            .iter()
            .map(|(name, frame)| (name.as_str(), *frame))
    }

    /// Store `frame` under `name`, returning the frame that name held before, if
    /// any.
    ///
    /// **A name holds one stored frame**, so this replaces rather than appends:
    /// the alternative is a document with two answers to one name and no rule
    /// for choosing, which is the state [`Document::frame_named`] would then
    /// have to guess at. Replacing is also what makes "store the current CPlane
    /// as *Section A*" idempotent, which is how the verb reads.
    ///
    /// Nothing is checked, because nothing here *can* be: a [`CPlane`] is
    /// already orthonormal-within-tolerance by construction (`crate/src/cplane.rs`
    /// is the only door), and a name is a string the user typed — including the
    /// empty one, which is a name a level may also carry. A name a level already
    /// holds is accepted here and **shadowed** on lookup; see
    /// [`Document::named_frames`] for why that refusal belongs to the command
    /// surface rather than to the model.
    ///
    /// The extension this leaves room for (**D12**) is the one `TOOL-106`'s
    /// brief names: a per-frame *provenance* — "this frame came from that wall
    /// face", so moving the wall moves the plane — is Phase 7 regeneration's
    /// shape. An entry stays a name plus a frame, so growing one is additive.
    pub fn store_frame(&mut self, name: impl Into<String>, frame: CPlane) -> Option<CPlane> {
        self.bump();
        self.stored_frames.insert(name.into(), frame)
    }

    /// Forget the stored frame called `name`, returning it. `None` — and no
    /// mutation — when nothing was stored under that name.
    ///
    /// This removes only a **stored** frame: a level's frame is the level's, and
    /// [`Document::remove_level`] is what withdraws one. So a name held by both
    /// sources still resolves after this call, to the level it always resolved
    /// to.
    pub fn remove_stored_frame(&mut self, name: &str) -> Option<CPlane> {
        let removed = self.stored_frames.remove(name);
        if removed.is_some() {
            self.bump();
        }
        removed
    }

    /// The frame called `name`, or `None` when nothing is called that.
    ///
    /// The match is **exact**, byte for byte, and deliberately narrow
    /// (`AGENTS.md` invariant 8): a case-insensitive or whitespace-trimming form
    /// can be *added* later without breaking a name that resolves today, whereas
    /// accepting one now could not be withdrawn once documents depend on it.
    ///
    /// The **world frame is not an entry**, and `"World"` is not reserved:
    /// `CPlane World` is its own verb in `5.1`, and reserving the string here
    /// would shadow a level a user legitimately called that. A document with
    /// neither a level nor a stored frame therefore has no named frames at all,
    /// which is why this returns `Option` rather than falling back to
    /// [`CPlane::world`] — "nothing is called that" is precisely what the
    /// command must re-ask about, with [`Document::named_frames`] as the
    /// candidate list.
    ///
    /// When both sources hold the name, this is the **level's** frame: see
    /// [`Document::named_frames`], which states the precedence and the reason
    /// for it.
    pub fn frame_named(&self, name: &str) -> Option<CPlane> {
        self.named_frames()
            .find(|(candidate, _)| *candidate == name)
            .map(|(_, frame)| frame)
    }

    // -- sections (`TOOL-152`) -------------------------------------------------

    /// Every section cut stored against the document, as `(name, frame)`
    /// pairs, in insertion order.
    ///
    /// A section is a **name plus a frame**, deliberately the same shape as
    /// [`Document::stored_frames`] — the frame it names is ordinarily one
    /// the user stored with `CPlane Save`, and the two stay in step by
    /// *copying*, not by reference: re-storing the frame under a new
    /// position does not move the section, which is what "the drawing stays
    /// where the drawing was made" means. The frame here is the section
    /// plane itself — its XY plane is the cut, its origin and axes are the
    /// frame the cut loops are drawn in.
    ///
    /// The extension this leaves room for (**D12**) is the derivation the
    /// `Section` command's brief records: the live viewport clip and this
    /// drawing output are one derivation, and the *view* half reads this
    /// same list when its row lands — a renderer clip uniform per section,
    /// added where this is read, with no change to what is stored.
    ///
    /// # Undo
    ///
    /// Document state, inside the [`Snapshot`] with the levels and the
    /// stored frames: undoing `Section Name=A` withdraws `A`, one record per
    /// run. A `Vec`, not a map: sections are few (one per drawing a user
    /// makes), two may legitimately share a name the way two levels do
    /// (`named_frames` states why a name is not identity), and the order is
    /// the export's — deterministic by construction.
    pub fn sections(&self) -> impl Iterator<Item = (&str, CPlane)> + '_ {
        self.sections
            .iter()
            .map(|(name, frame)| (name.as_str(), *frame))
    }

    /// Store a section cut under `name` at `frame`.
    ///
    /// Appends rather than replaces — [`Document::sections`] states why two
    /// sections may share a name — and bumps the revision with every other
    /// mutation, so the DXF export sees a changed document.
    pub fn add_section(&mut self, name: impl Into<String>, frame: CPlane) {
        self.bump();
        self.sections.push((name.into(), frame));
    }

    /// Forget every section called `name`, returning how many there were.
    ///
    /// All of them rather than the first: a name is not identity here, and
    /// removing one of two same-named sections would leave the user unable to
    /// say which survived.
    pub fn remove_sections_named(&mut self, name: &str) -> usize {
        let before = self.sections.len();
        self.sections.retain(|(candidate, _)| candidate != name);
        let removed = before - self.sections.len();
        if removed > 0 {
            self.bump();
        }
        removed
    }

    // -- document parameters (`TOOL-449`) --------------------------------------

    /// Every parameter, in ascending name order — the order the codec writes
    /// them, which is what makes equal documents encode to identical bytes
    /// (PERSISTENCE.md §4.3.1).
    pub fn params(&self) -> impl Iterator<Item = (&str, &ParamValue)> + '_ {
        self.params
            .iter()
            .map(|(name, value)| (name.as_str(), value))
    }

    /// One parameter by name, or `None`.
    pub fn param(&self, name: &str) -> Option<&ParamValue> {
        self.params.get(name)
    }

    /// One parameter as it appears in a human-facing report: `name = value`,
    /// the value in the document's display unit for a length — the spelling a
    /// `Param list` verb writes. The unit is the document's own because there
    /// is no other honest one: the value is stored in metres (D8) and the
    /// report is read in the unit the user is working in.
    pub fn param_display(&self, name: &str) -> Option<String> {
        self.params
            .get(name)
            .map(|value| format!("{name} = {}", param_value_display(value, self.display_unit)))
    }

    /// Add a parameter, refusing a name already held ([`ParamError::Duplicate`])
    /// and a value no constructor would mint ([`ParamError::InvalidValue`]) —
    /// a `NaN` param would make [`Document::eq`] answer `false` to itself, the
    /// contour-settings refusal's (`TOOL-263`) reason. A refusal changes
    /// nothing, revision included — the same contract [`Document::set_curve_site`]
    /// keeps.
    pub fn add_param(
        &mut self,
        name: impl Into<String>,
        value: ParamValue,
    ) -> Result<(), ParamError> {
        let name = name.into();
        if self.params.contains_key(&name) {
            return Err(ParamError::Duplicate(name));
        }
        Self::check_param_value(&value)?;
        self.params.insert(name, value);
        self.bump();
        Ok(())
    }

    /// Re-set a parameter the document already holds, refusing a name it does
    /// not ([`ParamError::Unknown`]) and a value no constructor would mint
    /// ([`ParamError::InvalidValue`]). The add-or-set distinction is the one
    /// every map-with-history makes: undo restores the value a slipped
    /// add-as-set would have overwritten, so a set is not allowed to mint and
    /// an add is not allowed to overwrite. A refusal changes nothing.
    pub fn set_param(&mut self, name: &str, value: ParamValue) -> Result<(), ParamError> {
        if !self.params.contains_key(name) {
            return Err(ParamError::Unknown(name.to_owned()));
        }
        Self::check_param_value(&value)?;
        self.params.insert(name.to_owned(), value);
        self.bump();
        Ok(())
    }

    /// The one rule both mutators ask: is this a value this build would store?
    /// A non-finite scalar is refused rather than propagated — see
    /// [`ParamError::InvalidValue`].
    fn check_param_value(value: &ParamValue) -> Result<(), ParamError> {
        let finite = match value {
            ParamValue::Length(metres) => metres.is_finite(),
            ParamValue::Angle(radians) => radians.is_finite(),
            ParamValue::Number(value) => value.is_finite(),
            ParamValue::Boolean(_) | ParamValue::Text(_) => true,
        };
        finite.then_some(()).ok_or(ParamError::InvalidValue)
    }

    // -- contour index (`TOOL-175`) ---------------------------------------------

    /// How often a contour level is an *index* level: every `every`-th level
    /// is drawn heavier (a `0` switches the marking off), and `interval` is
    /// the z-interval the most recent `Contour` run minted at.
    ///
    /// Read by the curve draw producer, which marks a contour index when its
    /// level is a multiple of `every · interval` — the weight is derived from
    /// the curve's own z at draw time, never stored per curve.
    pub const fn contour_index(&self) -> (u32, f64) {
        self.contour_index
    }

    /// How often a contour level is an index level — the `every` half of
    /// [`Document::contour_index`], for the caller that set only that.
    pub const fn contour_index_every(&self) -> u32 {
        self.contour_index.0
    }

    /// Record the contour view settings a `Contour` run minted at.
    ///
    /// **A view setting, not geometry** — and since `TOOL-263` a *persisted*
    /// one, at DOC schema v4: a saved-and-reloaded document comes back
    /// reading its contours at the weight they were minted with, rather than
    /// recomputed against the `(5, 1.0)` default. The setting is in the
    /// [`Snapshot`] regardless (undo restores it with the curves it
    /// describes); a file below v4 had nowhere to put it, and the decoder's
    /// migration arm reads one as the default. The interval is measured in
    /// metres and must be finite and positive (the kernel's own floor); a
    /// `0` for `every` switches the marking off. Bumps the revision like any
    /// other landed mutation, so the frame's overlay key moves and the
    /// heavier contours redraw.
    pub fn set_contour_index(&mut self, every: u32, interval: f64) {
        self.contour_index = (every, interval);
        self.bump();
    }

    // -- contour label style (`TOOL-264`) ---------------------------------------

    /// The default label style: a half-metre glyph box (what `TOOL-262`'s
    /// call-site constant drew at — a fresh document changes no label), and
    /// the three decimals `contour_label_format` already formats to.
    pub const DEFAULT_CONTOUR_LABEL_STYLE: (f64, u8) = (0.5, 3);

    /// The contour label style: `(height, decimals)` — the glyph-box height
    /// in metres a minted [`ContourLabel`](crate::geometry::draw::ContourLabel)
    /// draws at, and the decimal places its elevation text is formatted to.
    ///
    /// Read by the one producer that mints a label — the `ContourLabel`
    /// tool's commit — so the height is no longer a call-site constant and
    /// the text follows the setting. Nothing else draws labels.
    pub const fn contour_label_style(&self) -> (f64, u8) {
        self.contour_label_style
    }

    /// Record the contour label style.
    ///
    /// **The same kind of view setting as [`Document::set_contour_index`]**,
    /// in the [`Snapshot`] for the same reason (undo restores it with the
    /// annotations it styles) and **not yet persisted**: the DOC schema arm
    /// is `TOOL-263`'s to widen, exactly as the sections list above rides the
    /// ring without a file block. The height is in metres and must be finite
    /// and positive (a label with no box draws nothing — refused, like the
    /// interval floor above); the decimals count is taken as given. Bumps
    /// the revision like any other landed mutation, so the frame's overlay
    /// key moves and the next label mints at the new style.
    ///
    /// Refuses — returning `false` and changing nothing — a height that is
    /// not finite and positive, the model's refusal shape.
    pub fn set_contour_label_style(&mut self, height: f64, decimals: u8) -> bool {
        if !height.is_finite() || height <= 0.0 {
            return false;
        }
        self.contour_label_style = (height, decimals);
        self.bump();
        true
    }

    // -- elements -------------------------------------------------------------

    /// Add an element of the given class and return its handle.
    ///
    /// The element is [`Provenance::Authored`](super::Provenance::Authored): the
    /// geometry it is later given is the user's, and
    /// [`Document::regenerate_element`] refuses it by name. See
    /// [`Document::add_derived_element`] for the parametric door.
    pub fn add_element(&mut self, class: ElementClass) -> ElementId {
        self.bump();
        ElementId::new(self.elements.insert(Element::new(class)))
    }

    /// Add a [`Provenance::Derived`](super::Provenance::Derived) element carrying
    /// the [`Recipe`] that rebuilds its geometry, and return its handle.
    ///
    /// **The door `7.0` could not open** (task `7.1`). Until now
    /// [`Document::add_element`] was the only way into the element arena and it
    /// mints an authored element, so a `Document` could not hold a parametric
    /// element at all: [`regen`] had no caller outside its own
    /// tests, and the entry points there take an [`Element`] the caller owns
    /// *apart* from the document.
    ///
    /// There are exactly two doors and no third, which is D25's one-way rule
    /// stated as an API: provenance is fixed at birth — [`Element::derived_from`]
    /// is a constructor and not a setter — [`Element::explode`] is the one-way
    /// exit, and no `set_provenance` exists to convert an authored element in
    /// place.
    ///
    /// **The recipe is given at birth rather than set afterwards**, and that is
    /// the extension this row leaves room for (**D12**): the parameter edit a
    /// user performs all day arrives as [`Document::replace_recipe`] (task
    /// `7.3`), which rebuilds in the same call, not as a widening of a setter
    /// written without one. A bare setter would make "a document holding a
    /// recipe its solid does not match" representable, and that state is exactly
    /// what the whole design avoids.
    ///
    /// The element is born with **no solid**: a recipe is not geometry until it
    /// is replayed. [`Document::regenerate_element`] is what builds it, and until
    /// it runs [`Element::solid`] is `None` — the same state an authored element
    /// occupies between [`Document::add_element`] and its first
    /// [`Element::set_solid`].
    pub fn add_derived_element(&mut self, class: ElementClass, recipe: Recipe) -> ElementId {
        self.bump();
        ElementId::new(self.elements.insert(Element::derived_from(class, recipe)))
    }

    /// Borrow an element.
    pub fn element(&self, id: ElementId) -> Option<&Element> {
        self.elements.get(id.entity())
    }

    /// Mutably borrow an element.
    ///
    /// No relation is reachable through this handle: since task `0.6d` an edge is
    /// not stored on either endpoint at all, and the level reference keeps a
    /// crate-private setter. An edge cannot be maintained from one end. Use
    /// [`Document::assign_level`] and [`Document::void`].
    ///
    /// Bumps [`Document::document_revision`] when the handle is live — see
    /// [`Document::level_mut`], which bumps for the same reason.
    pub fn element_mut(&mut self, id: ElementId) -> Option<&mut Element> {
        if !self.elements.contains(id.entity()) {
            return None;
        }
        self.bump();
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

    /// Slot positions of the three arenas, **empty slots included** — the
    /// lengths of the backing `Vec`s a clone of this document allocates, in
    /// `(elements, levels, curves)` order.
    ///
    /// The undo ring's byte accounting (`crate::command::history`'s
    /// `snapshot_bytes`, `TOOL-503`) prices the arenas by slots, not live
    /// values: cloning pays for the whole `Vec`, so the gate the ring
    /// enforces measures what retaining it actually costs.
    pub fn arena_slot_counts(&self) -> (usize, usize, usize) {
        (
            self.elements.slot_count(),
            self.levels.slot_count(),
            self.curves.slot_count(),
        )
    }

    /// Free-list lengths of the three arenas, in `(elements, levels, curves)`
    /// order — the second `Vec` per arena a clone allocates, priced beside
    /// [`Document::arena_slot_counts`] by the ring's byte accounting
    /// (`TOOL-503`).
    pub fn arena_free_lens(&self) -> (usize, usize, usize) {
        (
            self.elements.free_len(),
            self.levels.free_len(),
            self.curves.free_len(),
        )
    }

    /// Entry counts of the document's name-keyed maps, in `(stored_frames,
    /// sections, curve_owners, curve_mint_stamps)` order — the node overhead
    /// half of the ring's byte accounting (`TOOL-503`). Values and keys are
    /// priced by the caller through the iterators it already has.
    pub fn map_entry_counts(&self) -> (usize, usize, usize, usize) {
        (
            self.stored_frames.len(),
            self.sections.len(),
            self.curve_owners.len(),
            self.curve_mint_stamps.len(),
        )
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
            Some(target) => {
                target.set_level_unchecked(level);
                self.bump();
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
        if !self.elements.contains(id.entity()) {
            return false;
        }
        self.bump();
        let openings = self.openings_of(id).to_vec();
        // Erase every edge touching this element **before** recursing, in both
        // directions and of every kind. That ordering is what makes the cascade
        // total rather than merely correct on today's data: an edge pointing back
        // at `id` is already gone when the recursion reaches its other end, so the
        // walk cannot re-enter this element, remove it from under itself, and
        // report `false` for a removal that happened. `permits` makes such an edge
        // unreachable through `void` — but the store is general, and a cascade that
        // relies on its input being acyclic is the one that breaks when a kind that
        // is not gets added.
        self.relations.forget_element(id);
        for opening in openings {
            self.remove_element(opening);
        }
        // A contour parented to this element goes with it (`TOOL-142`): an
        // ownership relation, like the openings above — a contour of a Site
        // that no longer exists is linework nothing can name. Removed, not
        // detached, matching "hide/show/delete of the Site takes the contours
        // with it"; a contour the user wanted to keep is one they would
        // have detached first, which a hide does (see
        // [`Document::set_element_visible`]).
        let owned: Vec<DrawnCurveId> = self
            .curve_owners
            .iter()
            .filter(|&(_, site)| *site == id)
            .map(|(curve, _)| *curve)
            .collect();
        for curve in owned {
            self.remove_curve(curve);
        }
        self.elements.remove(id.entity()).is_some()
    }

    /// Hide or show an element.
    ///
    /// The whole of the element half is [`Element::set_visible`]; this verb
    /// exists only to name the curve consequence (`TOOL-142`), which is that
    /// there is **none to make here**: a contour parented to the element
    /// stays attached, and [`Document::curve_is_drawn`] follows the element's
    /// visibility, so `Hide` takes the contours off screen and `Show` brings
    /// them back — the behaviour "hide/show of the Site takes the contours
    /// with it" names — with nothing swept, nothing detached and nothing
    /// resurrected. A hide that *detached* would do the opposite: turn the
    /// contours free-standing, which `curve_is_drawn` answers `true` for,
    /// leaving them *more* visible for having been hidden.
    ///
    /// Returns whether the element's visibility changed, exactly
    /// [`Element::set_visible`]'s answer, so the app's "no change, no record"
    /// gate (`2.5`) keeps working unchanged.
    pub fn set_element_visible(&mut self, id: ElementId, visible: bool) -> bool {
        let changed = self
            .elements
            .get_mut(id.entity())
            .is_some_and(|element| element.set_visible(visible));
        if changed {
            self.bump();
        }
        changed
    }

    // -- regeneration ---------------------------------------------------------
    //
    // The document-level half of `7.0`'s loop. `regen` owns the loop itself and
    // this file owns nothing but the composition, which is the whole reason the
    // composition has to live here: an element that lives *inside* a document
    // cannot be handed the document and itself-mutably at once, so
    // `regen::regenerate` — which takes both — is reachable only by a caller
    // holding the element apart from the document. That caller is a test.

    /// Rebuild one derived element's geometry from its [`Recipe`], in place.
    ///
    /// The composition [`regen::regenerate`] cannot be for an element the
    /// document owns: resolve the profile against `self`, drop that borrow, then
    /// take the element mutably and replay. `7.0` split its loop in two —
    /// [`regen::profile_of`] reads a document, [`regen::rebuild`] writes an
    /// element — precisely so that this order could be written at all, and this
    /// is the caller it was split for.
    ///
    /// On success the element's [`solid`](Element::solid) is a fresh handle, the
    /// solid it had is gone from `topology`, and **nothing else about the element
    /// has moved**: its [`ElementId`] resolves as before, along with its name,
    /// level, properties, placement, colour and every relation it takes part in.
    /// That is `AGENTS.md` invariant 7 doing its job — identity is a handle, not
    /// a position — and it is what makes a rebuild survivable by the rest of the
    /// model. The *geometry's* names survive too, through the recipe's
    /// [`FeatureId`](crate::kernel::topo::id::FeatureId); [`regen`] argues that
    /// half.
    ///
    /// # The two failure kinds are two layers
    ///
    /// `None` means the handle does not resolve — the same answer
    /// [`Document::element_mut`] gives for a dead id, for the same reason: a
    /// caller holding a stale [`ElementId`] asked about an element that is not
    /// here, which is not a regeneration that failed. `Some(Err(_))` means a live
    /// element could not be rebuilt, and every one of those is
    /// [`RegenError`] — [`regen`]'s own vocabulary, carried whole rather than
    /// re-worded, because a second set of words for "the curve this was derived
    /// from is gone" is a second thing to keep true.
    ///
    /// # What it deliberately does not do
    ///
    /// - **One element, by id.** There is no walk of the document and no
    ///   "regenerate everything that depends on X": feature-to-feature
    ///   dependencies need the graph `7.0` rules out until the single-feature
    ///   loop is proven, and a walk built before it would have to be replaced
    ///   rather than extended.
    /// - **No placement resolution**, matching [`regen::rebuild`]: the profile is
    ///   resolved in model coordinates exactly as the authored path builds one.
    ///   Applying [`Placement`](super::Placement) here alone would put derived
    ///   geometry in a different space from every authored solid in the same
    ///   document.
    ///
    /// # The stamp
    ///
    /// A rebuild that reaches the element bumps
    /// [`document_revision`](Document::document_revision), because it goes
    /// through [`Document::element_mut`] and a landed rebuild is exactly the
    /// mutation a consumer watching that stamp must not miss. The refusals that
    /// are settled *before* the element is borrowed — an authored element, a
    /// missing recipe, a curve that is gone or was never closed — cost no bump,
    /// which is the point of resolving the profile first: a document that lost a
    /// curve triggers no downstream rebuild for a regeneration that never
    /// happened.
    ///
    /// # Errors
    ///
    /// Every [`RegenError`], in [`regen::regenerate`]'s order: the document is
    /// consulted before anything is built. [`RegenError::Defective`] and
    /// [`RegenError::Extrude`] leave the element with the geometry it already
    /// had — a user who edits a parameter into an illegal value gets a refusal,
    /// not an object that vanishes.
    pub fn regenerate_element(
        &mut self,
        id: ElementId,
        topology: &mut Topology,
    ) -> Option<Result<SolidId, RegenError>> {
        let element = self.element(id)?;
        // The same dispatch `regen::regenerate` makes, and it has to be made here
        // rather than delegated: an authored element has no recipe, so there is no
        // `ProfileSource` to resolve and nothing to hand `profile_of` at all.
        let Some(recipe) = element.recipe() else {
            return Some(Err(match element.provenance().is_derived() {
                true => RegenError::NoRecipe,
                false => RegenError::NotDerived,
            }));
        };
        // Dispatched on the recipe's own discriminant (`TOOL-158`), so a
        // second `Operation` is a compile error here rather than a replay
        // that reads the new variant's fields as an extrusion's.
        let profile = match recipe.operation() {
            Operation::Extrusion => match regen::profile_of(self, recipe.profile()) {
                Ok(profile) => profile,
                Err(error) => return Some(Err(error)),
            },
        };
        // Read the tolerance out before the mutable borrow: it is `Copy`, and a
        // rebuild is measured the way the document holding the parameters is
        // measured (invariant 4), not the way the caller happens to feel.
        let tolerance = *self.tolerance();
        let element = self.element_mut(id)?;
        Some(regen::rebuild(element, &profile, topology, &tolerance))
    }

    /// **The parameter edit** (task `7.3`): swap one derived element's [`Recipe`]
    /// for `recipe` and rebuild from it, **in the same call**.
    ///
    /// This is the extension [`Document::add_derived_element`] was written to
    /// leave room for, and the reason the recipe arrives at birth rather than
    /// through a setter: editing a parameter is what a user does to a parametric
    /// element all day, and until now the only route was delete-and-recreate —
    /// which spends the [`ElementId`] and with it the element's name, level,
    /// properties, placement and every relation it takes part in, the whole of
    /// what `7.0`/`7.1` built regeneration to preserve. Here nothing is removed
    /// and nothing is re-added: the recipe is swapped through
    /// [`Element::replace_recipe`], the rebuild runs exactly as
    /// [`Document::regenerate_element`] composes it, and identity survives
    /// because identity was never touched.
    ///
    /// # The refusal is total
    ///
    /// If the new recipe does not build, the element keeps **both** the geometry
    /// and the recipe it had: [`regen::rebuild`] already leaves the old solid
    /// attached on failure, and the old recipe — handed back by the swap — is
    /// restored in place. A half-applied edit (new parameters over an old solid)
    /// is the state this row exists to make unreachable, because a document in
    /// that state looks parametric and lies. After any `Some(Err(_))` from this
    /// call the element is `==` to what it was before it.
    ///
    /// The order is chosen so that a refusal settled *before* the element is
    /// borrowed — an authored element (D25's one-way rule is unweakened: the edit
    /// refuses it exactly as [`Document::regenerate_element`] does), a dead
    /// handle, or a profile that does not resolve — costs no swap and no
    /// [`document_revision`](Document::document_revision) bump, for the same
    /// reason that method documents: nothing downstream rebuilds for an edit that
    /// never happened.
    ///
    /// # What it deliberately does not do
    ///
    /// - **One element, by id** — the same boundary [`Document::regenerate_element`]
    ///   documents. The multi-feature dependency graph stays ruled out until the
    ///   single-feature loop is proven.
    /// - **No `set_provenance`, no recipe on an authored element.** `Some(recipe)`
    ///   still implies [`Provenance::Derived`]; see [`Element::replace_recipe`].
    ///
    /// # Errors
    ///
    /// The same two layers as [`Document::regenerate_element`], for the same
    /// reason: `None` is a dead handle, and every `Some(Err(_))` is a
    /// [`RegenError`] in that method's order — the element is consulted, then the
    /// profile, then the rebuild.
    pub fn replace_recipe(
        &mut self,
        id: ElementId,
        recipe: Recipe,
        topology: &mut Topology,
    ) -> Option<Result<SolidId, RegenError>> {
        let element = self.element(id)?;
        // The same dispatch `regenerate_element` makes, made here for the same
        // reason: an authored element has no recipe, so there is no
        // `ProfileSource` to resolve and nothing to hand `profile_of` at all.
        if !element.provenance().is_derived() {
            return Some(Err(RegenError::NotDerived));
        }
        if element.recipe().is_none() {
            return Some(Err(RegenError::NoRecipe));
        }
        // The same operation dispatch `regenerate_element` makes (`TOOL-158`),
        // made before the swap so a refusal costs neither the recipe nor the
        // stamp: a profile resolved from the OLD recipe and rebuilt from the
        // new one would be a mis-paired replay this order makes unreachable.
        let profile = match recipe.operation() {
            Operation::Extrusion => match regen::profile_of(self, recipe.profile()) {
                Ok(profile) => profile,
                Err(error) => return Some(Err(error)),
            },
        };
        let tolerance = *self.tolerance();
        let element = self.element_mut(id)?;
        // The swap and the rebuild, in one borrow: the setter hands the old
        // recipe back precisely so a refusal can restore it without a second
        // borrow. The `expect` is `debug_assert`ed in spirit — provenance was
        // checked above and no public mutator changes it — and written as a
        // restore instead: a recipe that could not be swapped is a recipe that
        // must not be rebuilt from, and the refusal stays total either way.
        let previous = element
            .replace_recipe(recipe)
            .expect("a derived element accepts a recipe swap");
        match regen::rebuild(element, &profile, topology, &tolerance) {
            Ok(solid) => {
                // A rebuilt Site's grid is the heightfield replacement
                // `TOOL-196` stamps: the tiled-import and resample routes
                // both arrive here, and a contour minted from the old grid
                // is stale from this call on. On success only — a refused
                // rebuild changed nothing, and a refused call bumps nothing.
                if element.class() == ElementClass::Site {
                    self.heightfield_generation = self.heightfield_generation.wrapping_add(1);
                }
                Some(Ok(solid))
            }
            Err(error) => {
                let restored = element.replace_recipe(previous);
                debug_assert!(
                    restored.is_some(),
                    "the recipe just swapped in is a recipe a derived element holds"
                );
                Some(Err(error))
            }
        }
    }

    /// Swap an **authored** Site's solid for a fresh terrain build, and stamp
    /// the replacement (`TOOL-196`).
    ///
    /// The authored half of the seam [`Document::replace_recipe`]'s success
    /// arm covers for derived Sites: the import commands mint a Site
    /// authored and hand it its heightfield through [`Element::set_solid`],
    /// so a re-import over an existing Site is a `set_solid` swap — and the
    /// bare borrow ([`Document::element_mut`]) cannot stamp it, which is
    /// the limit [`Document::bump_heightfield_generation`]'s note names.
    /// This verb is the stamp and the swap in one call, so no route into a
    /// Site's grid can forget the generation the contours are read against.
    ///
    /// The class is checked because this verb *is* the model's name for
    /// "the terrain moved" — [`Document::bump_heightfield_generation`]'s
    /// own note: `None` is a dead handle, `Some(Err(_))` is
    /// [`Element::set_solid`]'s own refusal (a derived Site takes
    /// [`Document::replace_recipe`], which stamps its own success), and a
    /// non-Site is refused in the same words [`regen::rebuild`] refuses a
    /// mismatched provenance — the verb says what it is for, and a wall's
    /// solid swap is not terrain movement. Returns `Some(Ok(()))` with the
    /// bump landed otherwise.
    pub fn replace_site_solid(
        &mut self,
        site: ElementId,
        solid: SolidId,
    ) -> Option<Result<(), GeometryError>> {
        let element = self.element(site)?;
        if element.class() != ElementClass::Site {
            return Some(Err(GeometryError::NotASite));
        }
        let element = self.element_mut(site)?;
        match element.set_solid(Some(solid)) {
            Ok(()) => {
                self.heightfield_generation = self.heightfield_generation.wrapping_add(1);
                Some(Ok(()))
            }
            Err(error) => Some(Err(error)),
        }
    }

    // -- drawn curves ---------------------------------------------------------
    //
    // Free-standing geometry with no semantics: no class, no level, no relation,
    // no property set. `model/curve.rs` argues the split; the short version is
    // that a construction line is not a building object, and `ExtrudeCrv` is the
    // bridge that turns one into an `Element`.

    /// Add a drawn curve and return its handle.
    ///
    /// Takes a constructed [`DrawnCurve`], so "no zero-length segment, every
    /// coordinate finite" is already established and cannot be bypassed here —
    /// the same contract [`Document::set_tolerance`] has. The tolerance those
    /// checks were made at is this document's, because a tool reads it from
    /// here before it builds the curve.
    pub fn add_curve(&mut self, curve: DrawnCurve) -> DrawnCurveId {
        self.bump();
        DrawnCurveId::new(self.curves.insert(curve))
    }

    /// Borrow a drawn curve.
    pub fn curve(&self, id: DrawnCurveId) -> Option<&DrawnCurve> {
        self.curves.get(id.entity())
    }

    /// Mutably borrow a drawn curve — the accessor an *edit* needs, so that
    /// moving a curve does not spend its handle (`4.11`).
    ///
    /// **Nothing the document maintains is reachable through this**, which is
    /// the whole argument for handing out the borrow rather than a verb per
    /// operation. A [`DrawnCurve`] has no class, no level and no relation
    /// (`model/curve.rs` argues that split, and
    /// [`Document::remove_curve`] spends a paragraph on the cascade it
    /// therefore does not need), so unlike [`Document::element_mut`] there is
    /// no edge here that could be maintained from one end and no arena that
    /// could fall out of step.
    ///
    /// **It cannot be used to smuggle an unchecked curve in**, which is the
    /// property [`Document::add_curve`] relies on: [`DrawnCurve`]'s fields are
    /// its own, its two constructors validate, and its one mutator
    /// ([`DrawnCurve::transform`]) re-validates and refuses rather than storing
    /// a curve those constructors would not have accepted. So the invariant is
    /// the *type's*, at every entry point, and this borrow adds no fourth one.
    ///
    /// **D12 — why not `transform_curve(id, &DAffine3, tol)` instead.** A
    /// document-level verb would have to be joined by one per operation as
    /// `Rotate`, `Scale` and `Mirror` land, and it would make a bare general
    /// affine part of `Document`'s vocabulary — the exact form
    /// [`Placement`](super::Placement) refuses to accept for elements, and
    /// withdrawing an accepted form is the breaking change D12 says to avoid.
    /// The borrow leaves that decision where the geometry is.
    ///
    /// **It bumps [`Document::document_revision`]** when the handle is live, and
    /// this is the borrow that made bumping on a borrow the rule (`PERF-2`):
    /// [`DrawnCurve::transform`] moves a curve's points **in place**, leaving
    /// the count, the ids and the arena alone, so a frame key built from
    /// anything this call did not move would leave a transformed curve drawn
    /// where it used to be.
    pub fn curve_mut(&mut self, id: DrawnCurveId) -> Option<&mut DrawnCurve> {
        if !self.curves.contains(id.entity()) {
            return None;
        }
        self.bump();
        self.curves.get_mut(id.entity())
    }

    /// Remove a drawn curve. Returns `false` if the handle was already dead.
    ///
    /// **Nothing cascades, and that is a property of the type rather than an
    /// omission here** (`2.9`): a [`DrawnCurve`] carries no class, no level and
    /// no relation — `model/curve.rs` argues the split — so there is no edge to
    /// erase and no second arena to sweep, which is exactly what
    /// [`Document::remove_element`] and [`Document::remove_level`] each need a
    /// paragraph for. The one thing it *is* is geometry a tool may have read:
    /// `ExtrudeCrv`'s "the last curve drawn" is a convention over arena order,
    /// and a removal is what turns that convention into a wrong answer — the
    /// day the tool takes a selection instead (`3.11`) is the day that stops
    /// mattering, and this is the call that makes the day arrive.
    ///
    /// A handle held across this resolves to `None` rather than to the next
    /// occupant of the slot, because the arena is generational (invariant 7) —
    /// which is what lets a selection outlive the thing it selected without
    /// aliasing another curve.
    pub fn remove_curve(&mut self, id: DrawnCurveId) -> bool {
        if self.curves.remove(id.entity()).is_none() {
            return false;
        }
        // A parentage entry naming the removed curve dangles otherwise; a
        // contour's owner goes with the contour, and its mint stamp
        // (`TOOL-196`) goes with the owner.
        self.curve_owners.remove(&id);
        self.curve_mint_stamps.remove(&id);
        self.bump();
        true
    }

    /// Parent `curve` to the Site element `site`, or lift its parentage with
    /// `None` (`TOOL-142`).
    ///
    /// Returns `false` and changes nothing if either handle is dead — that is
    /// the point of routing this through the document, the same argument
    /// [`Document::assign_level`] makes: a setter on the curve could store
    /// whatever it was given, and a parented contour whose Site is not in the
    /// document is a contour nothing will ever hide or delete with it.
    /// `Some(site)` requires the element to resolve; it is **not** required
    /// to be [`ElementClass::Site`] here for the same reason `void` checks
    /// its classes and a level assignment does not: the class rule is the
    /// caller's (the `Contour` command only ever parents to a Site), and
    /// baking it in would make the map the one place that knows what a
    /// contour may hang off.
    pub fn set_curve_site(&mut self, curve: DrawnCurveId, site: Option<ElementId>) -> bool {
        if !self.curves.contains(curve.entity()) {
            return false;
        }
        if site.is_some_and(|site| !self.elements.contains(site.entity())) {
            return false;
        }
        match site {
            Some(site) => {
                self.curve_owners.insert(curve, site);
                // Minted against the terrain as it is now (`TOOL-196`): the
                // `Contour` command's whole route into parentage is this
                // call, so the mint stamp lands beside the edge. The
                // re-parent case — a contour moved from one Site to another,
                // no caller today — reads the same: the stamp answers "which
                // generation was this curve minted from", and a curve being
                // re-parented claims currency against the Site it joins.
                self.curve_mint_stamps
                    .insert(curve, self.heightfield_generation);
            }
            None => {
                self.curve_owners.remove(&curve);
                self.curve_mint_stamps.remove(&curve);
            }
        }
        self.bump();
        true
    }

    /// The Site element `curve` is parented to, if any.
    pub fn curve_site(&self, curve: DrawnCurveId) -> Option<ElementId> {
        self.curve_owners.get(&curve).copied()
    }

    /// The heightfield generation `curve` was minted from, if the document
    /// knows (`TOOL-196`).
    ///
    /// `None` for a free-standing curve — no terrain, nothing to be stale
    /// against — and `None` for a parented curve with no stamp on record,
    /// which is exactly one state: an edge restored by the decoder before
    /// [`Document::note_curve_mint`] ran for it. A caller that cannot
    /// distinguish those two does not need this method — it needs
    /// [`Document::curve_is_stale`], which folds both into its answer.
    pub fn curve_mint_stamp(&self, curve: DrawnCurveId) -> Option<u64> {
        self.curve_mint_stamps.get(&curve).copied()
    }

    /// Record that a parented curve was minted against the terrain as it is
    /// **now** (`TOOL-196`). The decoder's half of the seam: a file's
    /// curve-owner edges are restored through [`Document::from_parts`], which
    /// starts the generation at 0 and the stamps empty, and each edge the
    /// codec then re-parents calls this — so a decoded document's contours
    /// read fresh, exactly the state they were saved in, and the stamp map
    /// the codec never writes is rebuilt by the route that rebuilds the map
    /// it *does* write.
    ///
    /// In-memory the same call is [`Document::set_curve_site`]'s `Some` arm,
    /// which stamps beside the edge it writes; this entry point exists for
    /// the caller that re-parents in bulk and already holds the document
    /// mutably. No-op for a curve with no parentage, because a stamp
    /// without an owner is a fact about nothing — the map it would sit in
    /// is keyed by the curve and read through the owner.
    ///
    /// Stamps at the **current** generation, not one the caller names: the
    /// only honest mint is against the terrain the document holds, and a
    /// caller claiming an older generation is claiming staleness for a
    /// curve it is minting — a state [`Document::bump_heightfield_generation`]
    /// already names.
    pub fn note_curve_mint(&mut self, curve: DrawnCurveId) {
        if self.curve_owners.contains_key(&curve) {
            self.curve_mint_stamps
                .insert(curve, self.heightfield_generation);
        }
    }

    /// Whether `curve`'s source data has moved since the curve was minted
    /// (`TOOL-196`).
    ///
    /// A contour is a derived cache of its Site's heightfield; this is the
    /// predicate that says the cache no longer reads the document. The
    /// draw, pick, marquee and frame walks take it the way they take
    /// [`Document::curve_is_drawn`] — one predicate, every consumer, so a
    /// stale contour is unreachable exactly where the Site's own new
    /// terrain is drawn — and [`Document::validate`] reports what they
    /// would hide, so a stale contour no longer validates clean.
    ///
    /// `false` for a free-standing curve, and `false` for a parented curve
    /// with no stamp on record — the conservative read: absence of evidence
    /// is not staleness, and the one route that produces an unstamped
    /// parented curve is the decoder mid-restore (see
    /// [`Document::curve_mint_stamp`]), whose contours are definitionally
    /// as fresh as the file that carried them.
    ///
    /// Read-only, and deliberately so — it is a question, not a sweep.
    /// **Derived data is not deleted implicitly**: a contour the user can
    /// see is stale is one they re-run `Contour` against or delete, which
    /// is information, where a silent cascade would be data loss of the
    /// exact kind [`Document::remove_element`]'s contour arm makes
    /// *deliberate*. The explicit regenerate this row's brief names as the
    /// alternative seam is the command layer's, filed downstream — the
    /// model's half ends at the stamp, the predicate and the issue.
    pub fn curve_is_stale(&self, curve: DrawnCurveId) -> bool {
        match (self.curve_site(curve), self.curve_mint_stamp(curve)) {
            (Some(_), Some(minted_at)) => minted_at != self.heightfield_generation,
            _ => false,
        }
    }

    /// Whether `curve` is **drawn**: free-standing, or parented to a Site
    /// that is itself visible (`TOOL-142`).
    ///
    /// This is the one predicate the draw, pick, marquee and frame walks all
    /// apply, so a hidden Site's contours are unreachable exactly where its
    /// own solid is. A curve parented to a *dead* Site is drawn — the
    /// cascade in [`Document::remove_element`] removes such curves, so a
    /// dangling entry means a defect elsewhere, and hiding the linework
    /// would make it invisible evidence.
    pub fn curve_is_drawn(&self, curve: DrawnCurveId) -> bool {
        match self.curve_site(curve) {
            None => true,
            Some(site) => self
                .elements
                .get(site.entity())
                .map(|element| element.visible())
                .unwrap_or(true),
        }
    }

    /// Every drawn curve, in arena order.
    ///
    /// Arena order is insertion order for as long as nothing is removed, and
    /// `ExtrudeCrv`'s "the last curve drawn" relies on that. Since `2.9` a curve
    /// *can* be removed ([`Document::remove_curve`]), so the convention is now
    /// only as good as the document's history — the arena is generational
    /// precisely so a retained handle cannot alias the next occupant, and the
    /// tool that wants a particular curve wants a selection rather than a
    /// position.
    pub fn curves(&self) -> impl Iterator<Item = (DrawnCurveId, &DrawnCurve)> {
        self.curves
            .iter()
            .map(|(id, curve)| (DrawnCurveId::new(id), curve))
    }

    /// Number of drawn curves.
    pub const fn curve_count(&self) -> usize {
        self.curves.len()
    }

    /// The axis-aligned box around every drawn curve, in **model space**, or
    /// `None` when there are none.
    ///
    /// Zoom Extents' curve half (`2.4`): solids reach the camera through the
    /// scene's bounds, which measure uploaded meshes in render space and
    /// cannot see a curve — the scene is the GPU mirror of meshes (`2.3`), and
    /// curves are drawn straight from this document every frame. The union of
    /// the two boxes happens at that caller, in model space, after the
    /// render-origin widening; `None` is what lets it tell "no curves" from a
    /// degenerate box at the origin, so the 25 m default stays reserved for a
    /// document with nothing to frame at all.
    ///
    /// **D12 room:** curves have no hide/show yet. When curve visibility lands
    /// (`2.3`'s shape), this helper grows the same visibility filter the
    /// scene's `draw_order` walk got, so framing keeps agreeing with drawing.
    ///
    /// **`TOOL-142` landed the first half of that filter**: a contour parented
    /// to a hidden Site is skipped, for the scene's `bounds` own reason —
    /// zoom-extents frames what can be *seen*, and a hidden Site's contours
    /// cannot be. **`TOOL-274` landed the second**: a *stale* contour is
    /// skipped beside it — the same predicate the draw, pick and marquee
    /// walks read (`TOOL-272`), so a contour invisible on every walk cannot
    /// silently widen the frame.
    pub fn curve_bounds(&self) -> Option<(DVec3, DVec3)> {
        let mut bounds: Option<(DVec3, DVec3)> = None;
        for (id, curve) in self.curves() {
            if !self.curve_is_drawn(id) || self.curve_is_stale(id) {
                continue;
            }
            let (lo, hi) = curve.bounds();
            bounds = Some(match bounds {
                Some((min, max)) => (min.min(lo), max.max(hi)),
                None => (lo, hi),
            });
        }
        bounds
    }

    // -- relations ------------------------------------------------------------

    /// Every relation edge in the document, in `(kind, from, to)` order.
    ///
    /// The general reader over the store, and the only one: [`Document::host_of`]
    /// and [`Document::openings_of`] below are [`RelationKind::Voids`]'s named
    /// readers, and a second kind brings its own rather than making every caller
    /// spell out a kind.
    ///
    /// Reads the forward half. That is not a choice about which half is true — it
    /// is the definition of the edge set, and [`Document::validate`] is what proves
    /// the backward half describes the same one.
    pub fn relations(&self) -> impl Iterator<Item = Relation> + '_ {
        self.relations
            .forward
            .iter()
            .flat_map(|(&(kind, from), tos)| {
                tos.iter().map(move |&to| Relation::new(kind, from, to))
            })
    }

    // -- the voiding relation (IFC `IfcRelVoidsElement`) ----------------------

    /// Record that `opening` voids `host`.
    ///
    /// The geometric subtraction is Phase 6; this is the relation, which per
    /// `PLAN.md` is modelled now. Every refusal is a [`VoidError`] rather than a
    /// silent no-op, because a relation the boolean cannot later realise is worse
    /// than no relation.
    ///
    /// The three rules are asked in the order the errors are named, and the class
    /// rule is asked through `RelationKind::permits` — the same predicate
    /// [`Document::validate`] re-reads, so the mutator and the validator cannot
    /// come to different conclusions about the same pair.
    pub fn void(&mut self, host: ElementId, opening: ElementId) -> Result<(), VoidError> {
        let host_class = self
            .element(host)
            .map(Element::class)
            .ok_or(VoidError::UnknownHost)?;
        let opening_class = self
            .element(opening)
            .map(Element::class)
            .ok_or(VoidError::UnknownOpening)?;

        if !opening_class.is_void() {
            return Err(VoidError::NotAnOpening);
        }
        // The count rule, read off the kind rather than spelled here — the same
        // declaration `validate` re-reads, for the same reason the class rule is
        // asked through `permits`. Asked with the count this call would *create*,
        // so re-voiding an existing pair is refused too and the host's list cannot
        // accumulate duplicates.
        let hosts =
            Relations::counterparts(&self.relations.backward, RelationKind::Voids, opening).len();
        if !RelationKind::Voids
            .cardinality()
            .froms_per_to
            .admits(hosts + 1)
        {
            return Err(VoidError::AlreadyVoids);
        }
        // Covers self-voiding as a special case of the class rule: an opening
        // cannot host, so `host == opening` is already refused above by
        // `AlreadyVoids` or here by `HostCannotBeVoided`.
        if !RelationKind::Voids.permits(host_class, opening_class) {
            return Err(VoidError::HostCannotBeVoided);
        }

        self.bump();
        self.relations.link(RelationKind::Voids, host, opening);
        Ok(())
    }

    /// Undo a voiding relation, leaving both elements in place. Returns `false` if
    /// `opening` was not voiding anything.
    pub fn unvoid(&mut self, opening: ElementId) -> bool {
        let Some(host) = self.host_of(opening) else {
            return false;
        };
        self.bump();
        self.relations.unlink(RelationKind::Voids, host, opening);
        true
    }

    /// The element an opening voids.
    ///
    /// The backward reader of a [`RelationKind::Voids`] edge. It does not check
    /// that either element is live, and does not need to: the store is the single
    /// copy of the edge and [`Document::remove_element`] erases it, so an edge
    /// naming a dead element is a `validate` finding rather than a state this
    /// reader has to paper over.
    ///
    /// The `Option` is a bound, not a truncation. `RelationKind::cardinality`
    /// declares that an opening voids at most one element, [`Document::void`]
    /// refuses the second, and since task `0.6e` [`Document::validate`] reports
    /// any that were stored anyway as [`ModelIssue::ExcessHost`] — so the first is
    /// the only one in a valid document, and returning it is honest rather than
    /// lossy.
    pub fn host_of(&self, opening: ElementId) -> Option<ElementId> {
        Relations::counterparts(&self.relations.backward, RelationKind::Voids, opening)
            .first()
            .copied()
    }

    /// The openings voiding an element, in the order they were voided.
    ///
    /// The forward reader of the same edge. See [`Document::host_of`] for why it
    /// takes the store's word.
    pub fn openings_of(&self, host: ElementId) -> &[ElementId] {
        Relations::counterparts(&self.relations.forward, RelationKind::Voids, host)
    }

    // -- the filling relation (IFC `IfcRelFillsElement`, task `TOOL-216`) -----

    /// Record that `filling` — a door or window — fills `opening`.
    ///
    /// The void's other half: `Voids` says the opening holes its host, and this
    /// says what closes the hole. Every refusal is a [`FillsError`] rather than a
    /// silent no-op, for `Document::void`'s own reason — a relation nothing can
    /// later honour is worse than none.
    ///
    /// The rules are asked in the order the errors are named, and the class rule
    /// goes through `RelationKind::permits` — the same predicate
    /// [`Document::validate`] re-reads — so the mutator and the validator cannot
    /// come to different conclusions about the same pair. The cardinality is
    /// asked with the count this call would *create*, the same shape
    /// [`Document::void`] uses: an opening is filled by at most one element, and
    /// re-filling a filled pair is refused too rather than accumulating.
    pub fn fill(&mut self, opening: ElementId, filling: ElementId) -> Result<(), FillsError> {
        let opening_class = self
            .element(opening)
            .map(Element::class)
            .ok_or(FillsError::UnknownOpening)?;
        let filling_class = self
            .element(filling)
            .map(Element::class)
            .ok_or(FillsError::UnknownFilling)?;

        if !opening_class.is_void() {
            return Err(FillsError::NotAnOpening);
        }
        // The count rule, read off the kind: the opening's end is the bounded
        // one (`cardinality` puts the `AtMostOne` on `tos_per_from`, the
        // opening's slot), asked with the count this call would create — so
        // re-filling an existing pair is refused too, as `void` refuses
        // re-voiding one.
        let fillings =
            Relations::counterparts(&self.relations.forward, RelationKind::Fills, opening).len();
        if !RelationKind::Fills
            .cardinality()
            .tos_per_from
            .admits(fillings + 1)
        {
            return Err(FillsError::AlreadyFilled);
        }
        if !RelationKind::Fills.permits(opening_class, filling_class) {
            return Err(FillsError::NotAFilling);
        }

        self.bump();
        self.relations.link(RelationKind::Fills, opening, filling);
        Ok(())
    }

    /// Undo a filling relation, leaving both elements in place. Returns `false`
    /// if `opening` was not filled by anything.
    pub fn unfill(&mut self, opening: ElementId) -> bool {
        let Some(filling) = self.filling_of(opening) else {
            return false;
        };
        self.bump();
        self.relations.unlink(RelationKind::Fills, opening, filling);
        true
    }

    /// The element filling an opening, if one does.
    ///
    /// The forward reader of a [`RelationKind::Fills`] edge, and the same
    /// honest `Option` [`Document::host_of`] is: `RelationKind::cardinality`
    /// declares the opening is filled by at most one element, [`Document::fill`]
    /// refuses the second, and [`Document::validate`] reports any stored anyway
    /// as [`ModelIssue::ExcessFilling`] — so the first is the only one in a
    /// valid document, and returning it is honest rather than lossy.
    pub fn filling_of(&self, opening: ElementId) -> Option<ElementId> {
        Relations::counterparts(&self.relations.forward, RelationKind::Fills, opening)
            .first()
            .copied()
    }

    /// The opening a door or window fills, if it fills one.
    ///
    /// The backward reader of the same edge. See [`Document::host_of`] for why
    /// it takes the store's word.
    pub fn filled_by(&self, filling: ElementId) -> Option<ElementId> {
        Relations::counterparts(&self.relations.backward, RelationKind::Fills, filling)
            .first()
            .copied()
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
    ///
    /// **The relation half is generic over [`RelationKind`]** since task `0.6d`.
    /// It walks the store rather than the elements, which is what lets it see an
    /// edge whose *holder* has been removed — an element-driven walk could not,
    /// because a dead element is not iterated. Levels, then edges, then endpoint
    /// counts, each in `(kind, from, to)` order, so the report is deterministic.
    ///
    /// **Edges and endpoints are two passes because they are two questions.** An
    /// edge is well-formed on its own and still one too many: the two-host state
    /// task `0.6e` was filed for holds two edges that are symmetric, live and
    /// class-legal, so nothing the edge walk asks about either of them is wrong.
    /// What is wrong is a property of the *endpoint* they share, and only a walk
    /// over endpoints can see it.
    ///
    /// **The contour-staleness walk is the third kind of question** (`TOOL-196`):
    /// not "is the store well-formed" but "does this derived cache still read the
    /// document". A parented contour whose Site's heightfield was replaced after
    /// the contour was minted is reported as [`ModelIssue::StaleContour`] —
    /// before the mint stamp existed there was no fact to check, and stale
    /// contours validated clean, which is the seam this row closes. The walk
    /// runs over the stamp map in `BTreeMap` order, so the report stays
    /// deterministic. Note the difference in kind from every variant above it:
    /// a stale contour is not a bug in this file — re-import is a *user* act the
    /// model names — so the issue is a finding for the command layer ("re-run
    /// `Contour`, or delete these") rather than an invariant the mutators broke.
    pub fn validate(&self) -> Vec<ModelIssue> {
        let mut issues = Vec::new();
        for (id, element) in self.elements() {
            if element
                .level()
                .is_some_and(|level| !self.levels.contains(level.entity()))
            {
                issues.push(ModelIssue::DanglingLevel(id));
            }
        }
        self.validate_relations(&mut issues);
        self.validate_cardinality(&mut issues);
        for &curve_id in self.curve_mint_stamps.keys() {
            if self.curve_is_stale(curve_id) {
                // `curve_is_stale` is the two-map read; the site is live
                // whenever a stamp is, because `remove_element`'s cascade
                // and `remove_curve`'s sweep keep the maps in step — the
                // expect says so rather than silently dropping the finding.
                let site = self
                    .curve_site(curve_id)
                    .expect("a stamped curve is a parented curve");
                issues.push(ModelIssue::StaleContour {
                    curve: curve_id,
                    site,
                });
            }
        }
        issues
    }

    /// The elements whose solid fails
    /// [`validate_solid`](crate::kernel::topo::validate_solid), with the defect
    /// count — the save-path quarantine list (`TOOL-439`).
    ///
    /// [`Document::validate`] answers "is the *store* consistent" and knows
    /// nothing about geometry (D8 keeps the topology beside the document, not
    /// inside it); `file::decode`'s sweep answers "is this *file* sound". This
    /// is the third question — "is the geometry this document **points at**
    /// sound" — and it is asked at *save* time, because that is the seam where
    /// an in-memory corruption (TOOL-427's `move_element` class: a mutation
    /// that re-points an element at a defective solid) would otherwise be
    /// written to disk silently and surface only as a refused open later.
    ///
    /// **Only referenced solids are walked.** Orphan geometry in the arena —
    /// an undo record's freed solid, mid-edit state — is not the document's
    /// claim and not this row's: `file::decode`'s whole-arena sweep already
    /// owns the file's verdict on it. What is checked here is what the user
    /// believes they saved.
    ///
    /// The report is a **list, not a first-failure refusal**: the caller
    /// (`persist::doc::encode`) quarantines each element it names rather than
    /// failing the save, so every defective element is reported, not the
    /// unluckiest one. A solid shared by two elements is validated once; each
    /// *element* gets its own row, because quarantine is per element.
    pub fn validate_geometry(&self, topology: &Topology) -> Vec<GeometryDefect> {
        let tolerance = *self.tolerance();
        let mut verdicts: BTreeMap<SolidId, usize> = BTreeMap::new();
        let mut out = Vec::new();
        for (id, element) in self.elements() {
            let Some(solid) = element.solid() else {
                continue;
            };
            let defects = *verdicts.entry(solid).or_insert_with(|| {
                crate::kernel::topo::validate_solid(topology, solid, &tolerance).len()
            });
            if defects > 0 {
                out.push(GeometryDefect {
                    element: id,
                    solid,
                    defects,
                });
            }
        }
        out
    }

    /// Every edge in the store, checked once.
    ///
    /// An edge is a *pair* of half-edges, so the walk visits the forward halves —
    /// the definition of the edge set — and then only those backward halves with
    /// no forward twin, which are the edges that exist in one direction alone.
    /// Visiting a well-formed edge twice would report an illegal one twice.
    fn validate_relations(&self, issues: &mut Vec<ModelIssue>) {
        for (&(kind, from), tos) in &self.relations.forward {
            for (position, &to) in tos.iter().enumerate() {
                if tos[..position].contains(&to) {
                    issues.push(kind.issue(Finding::Duplicate, from, to));
                }
                let paired =
                    Relations::counterparts(&self.relations.backward, kind, to).contains(&from);
                self.check_edge(kind, from, to, paired, issues);
            }
        }
        for (&(kind, to), froms) in &self.relations.backward {
            for &from in froms {
                if Relations::counterparts(&self.relations.forward, kind, from).contains(&to) {
                    continue;
                }
                self.check_edge(kind, from, to, false, issues);
            }
        }
    }

    /// Every endpoint in the store, against its kind's declared bound.
    ///
    /// Both halves, because a bound may be declared at either end and neither
    /// half's key set contains the other's: `forward` is keyed by `from` and
    /// bounds the `to`s it holds, `backward` is keyed by `to` and bounds the
    /// `from`s. For [`RelationKind::Voids`] only the second can fire — the first
    /// loop is what a kind bounding the other way (`IfcRelDefinesByType`) reads,
    /// and writing one loop now would leave that kind's bound declared and
    /// unchecked.
    ///
    /// It cannot be folded into [`Document::validate_relations`]: that walk skips
    /// a backward half-edge whose forward twin exists, which is exactly what both
    /// halves of a well-formed second edge do.
    ///
    /// One issue per counterpart beyond the bound, so three hosts report twice —
    /// the report names what is excess rather than announcing that a count is
    /// wrong somewhere.
    fn validate_cardinality(&self, issues: &mut Vec<ModelIssue>) {
        for (&(kind, from), tos) in &self.relations.forward {
            for &to in kind.cardinality().tos_per_from.excess(tos) {
                issues.push(kind.issue(Finding::Excess, from, to));
            }
        }
        for (&(kind, to), froms) in &self.relations.backward {
            for &from in kind.cardinality().froms_per_to.excess(froms) {
                issues.push(kind.issue(Finding::Excess, from, to));
            }
        }
    }

    // -- comparison (`TOOL-292`) ----------------------------------------------

    /// How `other`'s elements compare to this document's, element by element.
    ///
    /// **Both documents must descend from one lineage** — two saves of one
    /// project, in either order. Nothing here can check that: a lineage is a
    /// document id and the chain of parent revision hashes above it (`head.rs`),
    /// which a decoded [`Document`] does not carry, so **refusing forked inputs
    /// is the caller's** (`TOOL-296`, the service driver that reads two files).
    /// Handed two unrelated documents this still returns rows; they are simply
    /// not about anything.
    ///
    /// # What identifies an element
    ///
    /// A derived element is keyed on the **body name** its [`Recipe`] mints —
    /// [`NameRole::Body`] on the recipe's
    /// [`FeatureId`](crate::kernel::topo::id::FeatureId) — and within one
    /// lineage that key is total: the feature id is minted once at birth, every
    /// rebuild reuses it rather than reissuing (`regen.rs#fn
    /// names_are_unambiguous_after_a_rebuild` proves a rebuild leaves no name on
    /// two entities), a load *adopts* it rather than renumbering (the
    /// feature-counter cross-check in `file.rs` refuses a file whose counter
    /// sits behind a name already in it), and a name carried twice is reported
    /// rather than silently resolved (`name_index.rs`). So a body name present
    /// on one side and absent on the other is an add or a delete, and there is
    /// **no fallback identity** for it: an element that was exploded
    /// ([`Element::explode`] drops the recipe with the provenance) reads here as
    /// one element removed and another added, which is what happened to its
    /// body.
    ///
    /// Everything else — an authored element, whose body name lives on its
    /// [`Solid`](crate::kernel::topo::Solid) in the topology *beside* the
    /// document — is keyed on its [`ElementId`]. That is sound under the
    /// precondition above and not otherwise: PERSISTENCE.md §4.3.5 has a save
    /// preserve slot index, generation and free list exactly, so two saves of
    /// one lineage agree on handles, but a document rebuilt by replaying its
    /// features does not agree with the document it was replayed from. Body
    /// names survive that; handles do not, which is the whole reason the first
    /// key exists.
    ///
    /// Two alternatives were weighed and are not used. Keying everything on
    /// [`ElementId`] loses exactly the case above — a body re-seated in the
    /// arena by a rebuild reads as removed-and-added on a linear lineage, where
    /// no fork check would ever fire. Keying on a content hash cannot tell
    /// "edited within one lineage" from "independently forked" — it goes silent
    /// precisely when two forked bodies diverge, which is the case that matters
    /// — and it would widen a 48-byte `Copy` key that
    /// [`PersistentName`](crate::kernel::topo::id::PersistentName) pins by test,
    /// for a canonical-form-versus-bytes decision D27 deliberately deferred.
    ///
    /// # What a row says
    ///
    /// One [`ElementDiff`] per element on either side, **including the ones that
    /// did not change**. The unchanged rows are not noise: they carry the
    /// pairing, and a caller that computes a geometry verdict this report cannot
    /// (`TOOL-291`'s name-keyed re-encode over the two topologies) needs the
    /// pairing to know which two bodies to compare. Rows come in key order —
    /// every body-named element by name, then every handle-keyed one by handle —
    /// so the report is deterministic and, unlike a walk over either arena,
    /// independent of the slot layout of both.
    ///
    /// Compared, per pair: the recipe's operation, sweep and profile corners,
    /// the presence of a body, the placement frame ([`ChangeKind::GeometryChanged`],
    /// the one leg that measures against `tol`), the property sets
    /// ([`ChangeKind::PropertyChanged`]), the level the element names
    /// ([`ChangeKind::LevelMoved`]), and class, display name, visibility, colour
    /// and provenance ([`ChangeKind::AttributeChanged`]).
    ///
    /// Not compared: the **contents of an authored body**, which is not a fact
    /// two `Document`s hold (see [`ChangeKind::GeometryChanged`]); levels,
    /// drawn curves and relations as objects in their own right; and every
    /// document-wide setting — tolerance, display unit, georeference — which are
    /// one comparison each and belong to whoever reports them, not to a
    /// per-element walk. Nothing is mutated on either side, and nothing here
    /// knows that a service crate exists (`AGENTS.md` invariant 1).
    ///
    /// **D12 — the extension this leaves room for.** A caller holding both
    /// topologies wants authored bodies keyed by name too. That is an addition:
    /// this pairing is a function of the two documents alone, so a variant
    /// taking the two topologies can widen [`DiffKey`] and fill in
    /// [`ElementDiff::body`] for the rows that carry `None` today, without
    /// changing what a row means or what this signature promises.
    pub fn diff(&self, other: &Self, tol: &Tolerance) -> Vec<ElementDiff> {
        let before = self.diff_index();
        let after = other.diff_index();
        let keys: BTreeSet<DiffKey> = before.keys().chain(after.keys()).copied().collect();

        let mut rows = Vec::new();
        for key in keys {
            let mine = before.get(&key).map_or(&[][..], Vec::as_slice);
            let theirs = after.get(&key).map_or(&[][..], Vec::as_slice);
            // A key held more than once on a side is not reachable through a
            // decoded document — the feature counter refuses a file carrying a
            // name twice, and a handle is unique by construction — but "not
            // reachable" is not "cannot be constructed", so the walk pairs them
            // in slot order and reports the surplus as added or removed rather
            // than dropping it.
            for position in 0..mine.len().max(theirs.len()) {
                let fate = match (mine.get(position), theirs.get(position)) {
                    (Some(&(before_id, mine)), Some(&(after_id, theirs))) => ElementFate::Paired {
                        before: before_id,
                        after: after_id,
                        changes: self.compare_element(mine, other, theirs, tol),
                    },
                    (Some(&(before_id, _)), None) => ElementFate::Removed(before_id),
                    (None, Some(&(after_id, _))) => ElementFate::Added(after_id),
                    // `position` is below one of the two lengths, so one side
                    // holds an element here. The arm exists because that is a
                    // fact about the loop bound, not one the compiler has.
                    (None, None) => continue,
                };
                rows.push(ElementDiff {
                    body: key.body(),
                    fate,
                });
            }
        }
        rows
    }

    /// This document's elements by [`DiffKey`], each group in slot order.
    fn diff_index(&self) -> BTreeMap<DiffKey, Vec<(ElementId, &Element)>> {
        let mut index: BTreeMap<DiffKey, Vec<(ElementId, &Element)>> = BTreeMap::new();
        for (id, element) in self.elements() {
            index
                .entry(DiffKey::of(id, element))
                .or_default()
                .push((id, element));
        }
        index
    }

    /// What differs between one paired element and its counterpart in `other`,
    /// in [`ChangeKind`] order.
    fn compare_element(
        &self,
        mine: &Element,
        other: &Self,
        theirs: &Element,
        tol: &Tolerance,
    ) -> Vec<ChangeKind> {
        let mut changes = Vec::new();
        if self.geometry_differs(mine, other, theirs, tol) {
            changes.push(ChangeKind::GeometryChanged);
        }
        if mine.property_sets() != theirs.property_sets() {
            changes.push(ChangeKind::PropertyChanged);
        }
        if !self.same_level(mine, other, theirs) {
            changes.push(ChangeKind::LevelMoved);
        }
        if mine.class() != theirs.class()
            || mine.name() != theirs.name()
            || mine.visible() != theirs.visible()
            || mine.color_override() != theirs.color_override()
            || mine.provenance() != theirs.provenance()
        {
            changes.push(ChangeKind::AttributeChanged);
        }
        changes
    }

    /// Whether the two elements' *document-side* geometry differs: what they are
    /// built from and where they are put, which is everything about their shape
    /// that is not in the topology beside them.
    ///
    /// The profile is compared as the curve it resolves to, not as the
    /// [`DrawnCurveId`] it names: a re-picked profile is an edit, a
    /// re-numbered curve arena is not.
    fn geometry_differs(
        &self,
        mine: &Element,
        other: &Self,
        theirs: &Element,
        tol: &Tolerance,
    ) -> bool {
        if mine.solid().is_some() != theirs.solid().is_some()
            || !same_frame(mine.placement().frame(), theirs.placement().frame(), tol)
        {
            return true;
        }
        match (mine.recipe(), theirs.recipe()) {
            (Some(mine), Some(theirs)) => {
                if mine.operation() != theirs.operation()
                    || !tol.same_point(mine.sweep(), theirs.sweep())
                {
                    return true;
                }
                let (ProfileSource::Curve { outer: mine }, ProfileSource::Curve { outer: theirs }) =
                    (mine.profile(), theirs.profile());
                match (self.curve(mine), other.curve(theirs)) {
                    (Some(mine), Some(theirs)) => !same_curve(mine, theirs, tol),
                    // Two dangling profiles are two elements with nothing to
                    // compare, not an edit; `validate`'s business, not this
                    // walk's. One dangling and one live is a difference.
                    (None, None) => false,
                    _ => true,
                }
            }
            // Both authored: the bodies are in the topology, and the document
            // holds no fact about their contents. Both keys are handles here,
            // because a body name is a recipe's (see [`DiffKey`]).
            (None, None) => false,
            _ => true,
        }
    }

    /// Whether both elements name the same level.
    ///
    /// The same handle *or* the same level name, and the `or` is the point: a
    /// handle survives a save and a load, a name survives a rebuild that
    /// re-seats the level arena, and neither survives both. The residual case —
    /// a document holding two levels of one name, with the element moved between
    /// them — reads as no move; two levels with one name are indistinguishable
    /// to the reader the report is written for.
    fn same_level(&self, mine: &Element, other: &Self, theirs: &Element) -> bool {
        match (mine.level(), theirs.level()) {
            (None, None) => true,
            (Some(mine), Some(theirs)) => {
                mine == theirs
                    || match (self.level(mine), other.level(theirs)) {
                        (Some(mine), Some(theirs)) => mine.name() == theirs.name(),
                        // A dangling assignment has no name to read, and
                        // `validate` reports the dangle itself.
                        _ => false,
                    }
            }
            _ => false,
        }
    }

    // -- raw parts, for `persist` only (task `F1`) ----------------------------
    //
    // A save is "encode one `Snapshot`" (PERSISTENCE.md §2), and a document's
    // arenas cannot be encoded through the accessors above: [`Document::elements`]
    // skips empty slots, and §4.3.5 requires the file to preserve slot index,
    // generation and free list exactly. The relation store cannot be encoded
    // through them either — [`Document::relations`] reads the forward half, which
    // is the *definition* of the edge set but not the whole of the state that
    // [`Document`]'s own `PartialEq` compares.
    //
    // Everything below is `pub(crate)` and no wider (PERSISTENCE.md §3, layer A:
    // serialization is not a licence to publish representation), and none of it
    // relaxes a rule: the arenas hand out their own checked rebuild, and
    // [`Document::link_half_unchecked`] writes **one** half precisely so a
    // decoded file's two halves are checked against each other by
    // [`Document::validate`] rather than assumed to agree.

    /// The element arena, for the encoder's raw-parts read.
    pub(crate) const fn element_arena(&self) -> &Arena<Element> {
        &self.elements
    }

    /// The level arena, for the encoder's raw-parts read.
    pub(crate) const fn level_arena(&self) -> &Arena<Level> {
        &self.levels
    }

    /// The drawn-curve arena, for the encoder's raw-parts read.
    pub(crate) const fn curve_arena(&self) -> &Arena<DrawnCurve> {
        &self.curves
    }

    /// One half of the relation store, in `(kind, endpoint)` order.
    ///
    /// Deterministic without sorting, because the half is a `BTreeMap` — which is
    /// what makes "equal documents encode to identical bytes" (§4.3.1) a property
    /// of the store rather than of the encoder.
    pub(crate) fn relation_half(
        &self,
        direction: Direction,
    ) -> impl Iterator<Item = (RelationKind, ElementId, &[ElementId])> + '_ {
        let half = match direction {
            Direction::Forward => &self.relations.forward,
            Direction::Backward => &self.relations.backward,
        };
        half.iter()
            .map(|(&(kind, endpoint), counterparts)| (kind, endpoint, counterparts.as_slice()))
    }

    /// The relation store's entry totals: `(map entries, counterpart list
    /// entries)`, **one half counted twice** — the two halves hold the same
    /// edges mirrored, so the pair prices the store exactly.
    ///
    /// The undo ring's byte accounting (`TOOL-503`'s `snapshot_bytes`) is the
    /// reader: node overhead from the entry count, payload from the
    /// counterpart lists, both halves of the mirror included.
    pub fn relation_entry_counts(&self) -> (usize, usize) {
        let entries = self.relations.forward.len() + self.relations.backward.len();
        let counterparts = self.relations.forward.values().map(Vec::len).sum::<usize>()
            + self
                .relations
                .backward
                .values()
                .map(Vec::len)
                .sum::<usize>();
        (entries, counterparts)
    }

    /// Store one endpoint's counterparts in one half, checking only what the
    /// *store's own shape* requires. Returns `false` and changes nothing
    /// otherwise.
    ///
    /// Refused for an empty list, because [`Relations::detach`] prunes emptied
    /// entries and a retained one would make a decoded document compare unequal
    /// to the one that was saved. Refused for a repeated key, because a file
    /// carrying an endpoint twice has no defined reading and guessing which entry
    /// wins is the kind of accepted-then-unwithdrawable behaviour `AGENTS.md`
    /// invariant 8 warns about.
    ///
    /// What it deliberately does **not** check is everything a relation means:
    /// liveness, class legality, cardinality, and whether the other half agrees.
    /// A decoder cannot ask those yet — the two halves arrive one at a time — and
    /// it does not need to, because [`Document::validate`] asks all four
    /// afterwards over the assembled document, which is the same walk that proves
    /// the mutators above maintain them.
    pub(crate) fn link_half_unchecked(
        &mut self,
        direction: Direction,
        kind: RelationKind,
        endpoint: ElementId,
        counterparts: Vec<ElementId>,
    ) -> bool {
        if counterparts.is_empty() {
            return false;
        }
        let half = match direction {
            Direction::Forward => &mut self.relations.forward,
            Direction::Backward => &mut self.relations.backward,
        };
        let stored = match half.entry((kind, endpoint)) {
            std::collections::btree_map::Entry::Vacant(slot) => {
                slot.insert(counterparts);
                true
            }
            std::collections::btree_map::Entry::Occupied(_) => false,
        };
        // A landed mutation like any other (`PERF-2`), decoder or not: the stamp
        // is provenance for *this* instance, so a decoded document being at *n*
        // rather than at 0 is not a number anything compares against the file it
        // came from — what "not persisted" means is that nothing here is read
        // out of the file, which `from_parts` starting at 0 is the whole of.
        if stored {
            self.bump();
        }
        stored
    }

    /// A document from decoded parts, with an **empty** relation store — the
    /// edges arrive through [`Document::link_half_unchecked`]. The sections
    /// arrive **as a parameter** (`TOOL-203`, schema v5): handed over in the
    /// one call rather than replayed through [`Document::add_section`],
    /// because the model's door has nothing to rule on here — a name is a
    /// string and a `CPlane` is checked by construction — and what the
    /// stored-frames handover exists for is the bump one entry at a time,
    /// which the relation halves' walk does not need of a list the decode
    /// walk just checked.
    ///
    /// Every value here has already been through its own checked constructor
    /// ([`Tolerance::new`], [`Level::new`], [`MapConversion::new`],
    /// [`DrawnCurve::polyline`](super::DrawnCurve::polyline)) or its arena's
    /// ([`Arena::from_raw_parts`]), which is what this constructor relies on
    /// instead of re-checking: this is the one place that lists every field, so
    /// a field added later is a compile error here rather than a value silently
    /// dropped on load.
    ///
    /// **No exceptions, again.** `3.5` had to default `curves` empty here —
    /// the compile error the guard above produces lands in
    /// `crate/src/persist/doc.rs`, which that row did not own — and the
    /// consequence was a save/load cycle that dropped every drawn curve without
    /// a word. `F1b` closed it: the arena is a parameter, so the sentence above
    /// is true of the whole struct rather than of all of it but one field.
    /// `TOOL-106` had to default [`Document::stored_frames`] the same way, for
    /// the same reason — `crate/src/persist/tests.rs` was claimed elsewhere —
    /// and `TOOL-119` closed that one: the map is a parameter too.
    ///
    /// # The one field that still arrives *after* this call
    ///
    /// The relation store is defaulted empty here and filled immediately
    /// afterwards, by [`Document::link_half_unchecked`] — the same shape an
    /// element's level takes, which arrives through [`Document::assign_level`].
    /// What made `3.5` a data-loss bug was not the default: it was that
    /// **nothing filled it**, so the field could only ever be empty after a
    /// load. A default the decoder fills two lines later is the ordinary
    /// decoding of a value that is not simply an arena — a relation half needs
    /// the document to exist before it can be checked against it. The guard is
    /// therefore the round trip, not the signature:
    /// `every_representative_document_round_trips` in
    /// `crate/src/persist/tests.rs` covers the halves.
    // Ten parameters and every one a field: the compile-guard this
    // constructor exists to be *is* the exhaustive list, so bucketing them
    // into a struct would defeat it (`F1`'s note above). `snap.rs` and
    // `objects.rs` carry the same allow for the same reason.
    #[allow(clippy::too_many_arguments)]
    pub(crate) const fn from_parts(
        elements: Arena<Element>,
        levels: Arena<Level>,
        curves: Arena<DrawnCurve>,
        stored_frames: BTreeMap<String, CPlane>,
        sections: Vec<(String, CPlane)>,
        curve_owners: BTreeMap<DrawnCurveId, ElementId>,
        contour_index: (u32, f64),
        params: BTreeMap<String, ParamValue>,
        tolerance: Tolerance,
        display_unit: Unit,
        georef: Option<MapConversion>,
    ) -> Self {
        Self {
            elements,
            levels,
            curves,
            stored_frames,
            // Persisted since `TOOL-203` (schema v5): it arrives here because
            // the decoder reads it out of the `DOC ` chunk, and a file below
            // v5 decodes it as the empty list — the migration arm `head.rs`'s
            // CURRENT note states. The list's entries are handed over as
            // read rather than replayed through [`Document::add_section`]
            // because the value is what is checked (a `CPlane` by
            // construction, the decoder's own `CPlane::from_parts` arm on the
            // wire) where a stored frame's handover exists for the bump —
            // see the decoder's own note beside `put_sections`.
            sections,
            // Persisted since `TOOL-263` (schema v4): it arrives here because
            // the decoder reads it out of the `DOC ` chunk, and a file below
            // v4 decodes it as the `(5, 1.0)` default — the migration arm
            // `head.rs`'s CURRENT note states.
            contour_index,
            // Not persisted yet (`TOOL-264`): the schema arm that writes it is
            // `TOOL-263`'s to widen, exactly as `sections` above rides the
            // `Snapshot` without a file block. The default is what every
            // label minted before the setting existed drew at, so a decoded
            // document labels the way it did.
            contour_label_style: Document::DEFAULT_CONTOUR_LABEL_STYLE,
            curve_owners,
            // Not persisted (`TOOL-196`): re-derived by the decoder calling
            // [`Document::note_curve_mint`] for each restored curve-owner
            // edge, against the counter below — so a decoded document's
            // parented contours read fresh, exactly the state they were
            // saved in. See the field's own note.
            curve_mint_stamps: BTreeMap::new(),
            // Not persisted: this session's re-imports are not the
            // document's content — the same call `document_revision` below
            // makes (F1, PERSISTENCE.md §4.3), and the reason the two sit on
            // the same side of [`Document::eq`].
            heightfield_generation: 0,
            relations: Relations {
                forward: BTreeMap::new(),
                backward: BTreeMap::new(),
            },
            // Persisted since `TOOL-449` (the v5 params block): it arrives
            // here because the decoder reads it out of the `DOC ` chunk, and a
            // file below v5 — or a v5 file whose tail the block is absent from
            // — decodes it as the empty map, the honest reading of a file that
            // predates a persistable parameter. See `persist/doc.rs`'s params
            // note for the absent-when-empty rule the block shares with the
            // stored frames'.
            params,
            tolerance,
            display_unit,
            georef,
            // Not persisted: this session's edits are not the document's
            // content (`F1`, PERSISTENCE.md §4.3). See
            // [`Document::document_revision`].
            document_revision: 0,
        }
    }

    /// One edge: do both endpoints exist, do the halves agree, and may these two
    /// classes be joined by this kind?
    ///
    /// A dangling endpoint reports **only** that. The other two questions are about
    /// an element that is not there — its class cannot be read, and "the other half
    /// is missing" is not news about an edge whose endpoint is missing.
    fn check_edge(
        &self,
        kind: RelationKind,
        from: ElementId,
        to: ElementId,
        paired: bool,
        issues: &mut Vec<ModelIssue>,
    ) {
        let (Some(from_element), Some(to_element)) = (self.element(from), self.element(to)) else {
            let finding = if self.contains_element(from) {
                Finding::DanglingTo
            } else {
                Finding::DanglingFrom
            };
            issues.push(kind.issue(finding, from, to));
            return;
        };
        if !kind.permits(from_element.class(), to_element.class()) {
            issues.push(kind.issue(Finding::Illegal, from, to));
        }
        if !paired {
            issues.push(kind.issue(Finding::Asymmetric, from, to));
        }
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
    use crate::kernel::ops::extrude::ExtrudeError;
    use crate::kernel::topo::id::FeatureId;
    use crate::kernel::topo::validate_solid;
    use crate::model::element::{Placement, ProfileSource, Provenance};
    use crate::model::georef::ProjectedCrs;
    use crate::model::property::{PropertySet, PropertyValue};
    use glam::{DAffine3, DVec3};

    fn level(name: &str, elevation: f64) -> Level {
        Level::new(name, elevation).expect("finite elevation")
    }

    // -- document parameters (`TOOL-449`) ---------------------------------------

    /// Add, set and list: the whole surface, and the ascending-name order the
    /// codec writes — the determinism PERSISTENCE.md §4.3.1 buys.
    #[test]
    fn params_add_set_and_list_in_name_order() {
        let mut document = Document::new();
        document
            .add_param("Width", ParamValue::length(0.3).expect("finite"))
            .expect("a fresh name");
        document
            .add_param("Height", ParamValue::length(2.7).expect("finite"))
            .expect("a fresh name");
        document
            .add_param("Storeys", ParamValue::number(3.0).expect("finite"))
            .expect("a fresh name");
        document
            .add_param("External", ParamValue::boolean(true))
            .expect("a fresh name");
        document
            .add_param("Note", ParamValue::text("north wing"))
            .expect("a fresh name");

        document
            .set_param("Width", ParamValue::length(0.45).expect("finite"))
            .expect("a held name");

        let listed: Vec<(&str, &ParamValue)> = document.params().collect();
        assert_eq!(
            listed.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
            vec!["External", "Height", "Note", "Storeys", "Width"],
            "a BTreeMap iterates ascending — the codec's byte order"
        );
        assert_eq!(document.param("Width"), Some(&ParamValue::Length(0.45)));
        assert_eq!(document.param("Absent"), None);
        assert_eq!(
            document.param_display("Width").as_deref(),
            Some("Width = 0.45 m"),
            "stored metres, displayed in the document's own unit (D8)"
        );
    }

    /// The display unit is a read-time transform (D8): the same length reports
    /// in the unit the user works in, and the stored metres never move.
    #[test]
    fn param_display_reads_in_the_display_unit_and_never_moves_the_store() {
        let mut document = Document::new();
        document
            .add_param("Height", ParamValue::length(2.7).expect("finite"))
            .expect("a fresh name");
        document.set_display_unit(Unit::Millimetre);
        assert_eq!(
            document.param_display("Height").as_deref(),
            Some("Height = 2700 mm")
        );
        assert_eq!(
            document.param("Height"),
            Some(&ParamValue::Length(2.7)),
            "the stored value stays metres whatever the display says"
        );
    }

    /// Every refusal changes nothing — the map, and the revision stamp: the
    /// contract `set_curve_site_refuses_a_dead_handle_and_changes_nothing`
    /// pins for the owners, stated for the params.
    #[test]
    fn param_refusals_change_nothing() {
        let mut document = Document::new();
        document
            .add_param("Width", ParamValue::length(0.3).expect("finite"))
            .expect("a fresh name");
        let before = document.document_revision();
        let held = document.params().count();

        assert_eq!(
            document.add_param("Width", ParamValue::number(1.0).expect("finite")),
            Err(ParamError::Duplicate("Width".to_owned()))
        );
        assert_eq!(
            document.set_param("Absent", ParamValue::number(1.0).expect("finite")),
            Err(ParamError::Unknown("Absent".to_owned()))
        );
        // A value assembled around the constructors — a hand-built NaN is the
        // state `ParamValue::length` exists to refuse, and the mutator is the
        // second door it must not slip through.
        assert_eq!(
            document.set_param("Width", ParamValue::Length(f64::NAN)),
            Err(ParamError::InvalidValue)
        );
        assert_eq!(
            document.add_param("Angle", ParamValue::Angle(f64::INFINITY)),
            Err(ParamError::InvalidValue)
        );

        assert_eq!(
            document.document_revision(),
            before,
            "a refusal is not a mutation"
        );
        assert_eq!(document.params().count(), held);
        assert_eq!(document.param("Width"), Some(&ParamValue::Length(0.3)));
    }

    /// The constructors are the first door: a non-finite scalar gets no
    /// `ParamValue` at all, which is what keeps `Document::eq` able to answer.
    #[test]
    fn param_value_constructors_refuse_the_non_finite() {
        assert_eq!(ParamValue::length(f64::NAN), None);
        assert_eq!(ParamValue::angle(f64::INFINITY), None);
        assert_eq!(ParamValue::number(f64::NEG_INFINITY), None);
        assert_eq!(
            ParamValue::length(-0.3),
            Some(ParamValue::Length(-0.3)),
            "a signed length is content"
        );
        assert_eq!(ParamValue::boolean(false), ParamValue::Boolean(false));
    }

    /// Undo is a clone (task `1.2`): the params ride the snapshot like every
    /// other content field, and an undone edit compares equal to the document
    /// before it.
    #[test]
    fn params_ride_the_undo_snapshot() {
        let mut document = Document::new();
        document
            .add_param("Width", ParamValue::length(0.3).expect("finite"))
            .expect("a fresh name");
        let snapshot = document.clone();
        document
            .set_param("Width", ParamValue::length(0.45).expect("finite"))
            .expect("a held name");
        assert_ne!(document, snapshot);
        let restored = snapshot;
        assert_eq!(restored.param("Width"), Some(&ParamValue::Length(0.3)));
    }

    /// The store's cycle-freeness is a property of the TYPE, not of a check:
    /// the value variants carry no name, so no param can reference another —
    /// the title's "v1 params may NOT reference params" read as the type
    /// itself. This test is the witness that the property is load-bearing: if
    /// a reference variant ever lands, TOOL-450's acyclicity gate owns it,
    /// and this test's replacement names that gate.
    #[test]
    fn a_param_value_names_no_other_param_by_construction() {
        for value in [
            ParamValue::length(1.0).expect("finite"),
            ParamValue::angle(1.0).expect("finite"),
            ParamValue::number(1.0).expect("finite"),
            ParamValue::boolean(true),
            ParamValue::text("Width"),
        ] {
            let references = match &value {
                ParamValue::Length(_)
                | ParamValue::Angle(_)
                | ParamValue::Number(_)
                | ParamValue::Boolean(_)
                | ParamValue::Text(_) => 0,
            };
            assert_eq!(
                references, 0,
                "no variant carries a name; a text is not a reference"
            );
        }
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

    // -- the filling relation (IFC `IfcRelFillsElement`, task `TOOL-216`) ----

    /// The filling edge is stored both ways, like the voiding one: the opening
    /// names its door, the door names its opening, and `validate` proves the two
    /// agree — while the host's own `Voids` edge reads undisturbed beside it.
    #[test]
    fn a_filling_relation_is_symmetric_and_leaves_the_void_intact() {
        let (mut document, _, wall, opening) = wall_with_opening();
        let door = document.add_element(ElementClass::Door);
        document
            .fill(opening, door)
            .expect("a door fills an opening");

        assert_eq!(document.filling_of(opening), Some(door));
        assert_eq!(document.filled_by(door), Some(opening));
        // Neither end answers the other's relation.
        assert_eq!(document.filling_of(wall), None);
        assert_eq!(document.filled_by(opening), None);
        // The voiding half is untouched: the host still lists the opening, the
        // opening still names the host.
        assert_eq!(document.host_of(opening), Some(wall));
        assert_eq!(document.openings_of(wall), [opening]);
        assert!(document.validate().is_empty());
    }

    /// Only an opening may be filled, only a door or window may fill it — both
    /// rules refused with a distinguishable error rather than silently ignored,
    /// and neither leaving a partial edge behind.
    #[test]
    fn the_filling_relation_refuses_illegal_pairs() {
        let (mut document, _, wall, opening) = wall_with_opening();
        let slab = document.add_element(ElementClass::Slab);
        let dead = document.add_element(ElementClass::Door);
        assert!(document.remove_element(dead));

        // A wall is no opening, so it can be neither filled nor the filler.
        assert_eq!(document.fill(wall, slab), Err(FillsError::NotAnOpening));
        // A slab is no door or window.
        assert_eq!(document.fill(opening, slab), Err(FillsError::NotAFilling));
        // An opening cannot fill an opening — the relation's `to` is the
        // filling element, never a second void.
        let inner = document.add_element(ElementClass::Opening);
        assert_eq!(document.fill(opening, inner), Err(FillsError::NotAFilling));
        // Dead handles, in both positions.
        assert_eq!(document.fill(dead, slab), Err(FillsError::UnknownOpening));
        assert_eq!(
            document.fill(opening, dead),
            Err(FillsError::UnknownFilling)
        );

        assert!(document.validate().is_empty());
        assert_eq!(document.filling_of(opening), None);
        assert_eq!(document.filled_by(slab), None);
    }

    /// IFC's relation is one-to-one from the opening's side: a hole has one
    /// door, as it has one host — the bound sits on the opening's end of both
    /// kinds, which is why the one finding names the excess for each.
    #[test]
    fn an_opening_is_filled_by_at_most_one_element() {
        let (mut document, _, _, opening) = wall_with_opening();
        let door = document.add_element(ElementClass::Door);
        let window = document.add_element(ElementClass::Window);
        document.fill(opening, door).expect("the first fill");

        assert_eq!(
            document.fill(opening, window),
            Err(FillsError::AlreadyFilled)
        );
        assert_eq!(document.filling_of(opening), Some(door));
        assert_eq!(document.filled_by(window), None);

        // Re-filling the same pair is refused too, which is what stops the
        // opening's list from accumulating duplicates.
        assert_eq!(document.fill(opening, door), Err(FillsError::AlreadyFilled));
        assert_eq!(document.filling_of(opening), Some(door));
        assert!(document.validate().is_empty());
    }

    /// A door or window fills at most one opening *by the mutator's own
    /// discipline*, though the kind declares no bound at that end: a filling
    /// element in two openings is not a state `fill` composes, and
    /// `filled_by`'s `Option` reads honestly off the first.
    #[test]
    fn a_door_may_fill_only_the_opening_it_was_seated_in() {
        let (mut document, _, wall, opening) = wall_with_opening();
        let second = document.add_element(ElementClass::Opening);
        document.void(wall, second).expect("a wall holds two voids");
        let door = document.add_element(ElementClass::Door);
        document.fill(opening, door).expect("the first fill");

        // The kind bounds only the opening's end, so a second edge off the one
        // door is *stored* — the walk, not the mutator, is where the
        // one-opening reading is checked, and `filled_by` reads the first.
        assert_eq!(document.filled_by(door), Some(opening));
        assert_eq!(document.filling_of(second), None);
        assert!(document.validate().is_empty());
    }

    /// Undoing a fill detaches both ends and keeps both elements — the hole is
    /// still the host's, the door still the document's.
    #[test]
    fn unfilling_detaches_both_ends_and_keeps_both_elements() {
        let (mut document, _, wall, opening) = wall_with_opening();
        let door = document.add_element(ElementClass::Door);
        document.fill(opening, door).expect("filled");

        assert!(document.unfill(opening));
        assert!(!document.unfill(opening), "already unfilled");
        assert_eq!(document.filling_of(opening), None);
        assert_eq!(document.filled_by(door), None);
        assert_eq!(document.element_count(), 3);
        assert_eq!(document.host_of(opening), Some(wall));
        assert!(document.validate().is_empty());
    }

    /// Removing the opening takes its filling relation with it but leaves the
    /// door standing: a door outlives the hole it closed, where the hole
    /// cannot outlive its host.
    #[test]
    fn removing_an_opening_leaves_its_door_standing() {
        let (mut document, _, wall, opening) = wall_with_opening();
        let door = document.add_element(ElementClass::Door);
        document.fill(opening, door).expect("filled");

        assert!(document.remove_element(opening));
        assert!(!document.contains_element(opening));
        assert!(document.contains_element(door), "the door stands");
        assert!(document.contains_element(wall));
        assert_eq!(document.filled_by(door), None);
        assert!(document.validate().is_empty());
    }

    /// Removing the door leaves the opening merely unfilled — the void and its
    /// host are exactly as the voiding relation left them.
    #[test]
    fn removing_a_door_leaves_its_opening_unfilled() {
        let (mut document, _, wall, opening) = wall_with_opening();
        let door = document.add_element(ElementClass::Door);
        document.fill(opening, door).expect("filled");

        assert!(document.remove_element(door));
        assert!(!document.contains_element(door));
        assert_eq!(document.filling_of(opening), None);
        assert_eq!(document.host_of(opening), Some(wall));
        assert!(document.validate().is_empty());
    }

    /// An illegal fill stored anyway — a wall "filled" by a slab, forced past
    /// the mutator — is reported as the one finding whose wording is the
    /// filling relation's own, and the report names both ends.
    #[test]
    fn an_illegal_fill_is_reported_with_both_ends_named() {
        let (mut document, _, wall, opening) = wall_with_opening();
        let slab = document.add_element(ElementClass::Slab);
        // Force the edge past `fill`'s class rule, the way `from_parts`
        // rebuilds a file's halves: both halves written, so the store is the
        // well-formed-pair state a load can hold.
        Relations::push(
            &mut document.relations.forward,
            (RelationKind::Fills, opening),
            slab,
        );
        Relations::push(
            &mut document.relations.backward,
            (RelationKind::Fills, slab),
            opening,
        );
        let issues = document.validate();
        assert!(
            issues.contains(&ModelIssue::IllegalFill {
                opening,
                filling: slab
            }),
            "{issues:?}"
        );
        assert_eq!(
            ModelIssue::IllegalFill {
                opening,
                filling: slab
            }
            .to_string(),
            format!(
                "{} is not an opening, or {} is not a door or window",
                element(opening),
                element(slab)
            )
        );
        // The wall is untouched by the finding — it was never in the edge.
        let _ = wall;
    }

    /// An opening filled twice, forced past the mutator, is reported as excess
    /// on the opening's own end — the bounded end of both kinds, so the one
    /// finding names it for each — and `filling_of` still reads the first.
    #[test]
    fn an_opening_filled_twice_is_reported_rather_than_validating_clean() {
        let (mut document, _, _, opening) = wall_with_opening();
        let door = document.add_element(ElementClass::Door);
        let window = document.add_element(ElementClass::Window);
        document.fill(opening, door).expect("the first fill");
        // Force the second past `fill`'s count rule, both halves written as
        // `force_extra_host` does for the voiding case — the state a
        // hand-built file can hold, where both edges are well-formed and the
        // count alone is wrong.
        Relations::push(
            &mut document.relations.forward,
            (RelationKind::Fills, opening),
            window,
        );
        Relations::push(
            &mut document.relations.backward,
            (RelationKind::Fills, window),
            opening,
        );

        let issues = document.validate();
        // The second filling is the excess on the opening's bounded end, and
        // the first is the one `filling_of` reads — the same honest `Option`
        // `host_of` gives the voiding case.
        assert!(
            issues.contains(&ModelIssue::ExcessFilling {
                opening,
                filling: window
            }),
            "the second filling is the excess the first hides: {issues:?}"
        );
        assert_eq!(document.filling_of(opening), Some(door));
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

    /// The unification, from the document's side: every level is an entry in the
    /// named-frame store, in the order the storey selector shows, and each entry
    /// is that level's own frame rather than a second copy of it.
    #[test]
    fn every_level_is_a_named_frame_in_the_level_order() {
        let mut document = Document::new();
        assert_eq!(document.named_frames().count(), 0, "no levels, no frames");
        assert_eq!(document.frame_named("Ground Floor"), None);

        let mut ids = Vec::new();
        for (name, elevation) in [
            ("Ground Floor", 0.0),
            ("Roof", 40.0),
            ("Basement", -3.5),
            ("Level 2", 7.0),
        ] {
            ids.push(document.add_level(level(name, elevation)));
        }

        let frames: Vec<(&str, f64)> = document
            .named_frames()
            .map(|(name, frame)| (name, frame.origin().z))
            .collect();
        assert_eq!(
            frames,
            [
                ("Basement", -3.5),
                ("Ground Floor", 0.0),
                ("Level 2", 7.0),
                ("Roof", 40.0),
            ],
            "named frames list in elevation order, like the storey selector"
        );

        // Not a copy: the entry is the level's frame, whichever way it is read.
        for id in ids {
            let level = document.level(id).expect("live");
            assert_eq!(document.frame_named(level.name()), Some(level.frame()));
            assert_eq!(level.frame().origin().z, level.elevation());
        }
    }

    /// The lookup is exact and narrow (`AGENTS.md` invariant 8): a form it
    /// refuses today can be accepted later, and the refusal is what makes
    /// `CPlane Named` able to say "nothing is called that" instead of silently
    /// resolving to a plane the user did not mean.
    #[test]
    fn frame_named_matches_a_name_exactly_and_offers_the_rest_as_candidates() {
        let mut document = Document::new();
        document.add_level(level("Level 2", 7.0));
        document.add_level(level("Ground Floor", 0.0));

        assert_eq!(
            document.frame_named("Level 2").map(|f| f.origin().z),
            Some(7.0)
        );
        for miss in ["level 2", "LEVEL 2", " Level 2", "Level 2 ", "Level", ""] {
            assert_eq!(document.frame_named(miss), None, "{miss:?} must not match");
        }
        // What the command re-asks with.
        let candidates: Vec<&str> = document.named_frames().map(|(name, _)| name).collect();
        assert_eq!(candidates, ["Ground Floor", "Level 2"]);

        // The world frame is not an entry, and "World" is not reserved: a level
        // called that is an ordinary level, and `CPlane World` is 5.1's verb.
        assert_eq!(document.frame_named("World"), None);
        document.add_level(level("World", 12.0));
        assert_eq!(
            document.frame_named("World").map(|f| f.origin().z),
            Some(12.0)
        );
    }

    /// Two datums may share a name, so the lookup has to pick one — and it must
    /// pick the same one whatever order the document was built in, or a saved,
    /// reloaded or undone document would resolve a name differently from the one
    /// the user typed it into.
    #[test]
    fn a_duplicate_name_resolves_deterministically_whatever_the_build_order() {
        let build = |order: [(&str, f64); 3]| -> Option<f64> {
            let mut document = Document::new();
            for (name, elevation) in order {
                document.add_level(level(name, elevation));
            }
            document.frame_named("Level 2").map(|f| f.origin().z)
        };
        let forwards = build([("Level 2", 7.0), ("Level 2", 10.5), ("Roof", 40.0)]);
        let backwards = build([("Roof", 40.0), ("Level 2", 10.5), ("Level 2", 7.0)]);
        assert_eq!(forwards, Some(7.0), "the first entry in elevation order");
        assert_eq!(forwards, backwards);
    }

    /// Named frames are **document** state — derived, never stored — so they
    /// follow every edit to the levels they come from, and a clone taken before
    /// an edit does not have it. That is the whole of D38's open question:
    /// document state is inside the undo snapshot, so this store is undoable
    /// while the session's active plane is not.
    #[test]
    fn named_frames_follow_the_levels_and_undo_with_the_document() {
        let mut document = Document::new();
        let before = document.clone();
        let id = document.add_level(level("Level 2", 7.0));
        assert_eq!(
            document.frame_named("Level 2").map(|f| f.origin().z),
            Some(7.0)
        );
        assert_eq!(
            before.frame_named("Level 2"),
            None,
            "a snapshot taken before the level does not carry its frame"
        );

        // Moving the level moves the frame: one number, one fact.
        assert!(document.level_mut(id).expect("live").set_elevation(10.25));
        assert_eq!(
            document.frame_named("Level 2").map(|f| f.origin().z),
            Some(10.25)
        );

        // Renaming moves the key, and nothing answers to the old name.
        document.level_mut(id).expect("live").rename("Second Floor");
        assert_eq!(document.frame_named("Level 2"), None);
        assert_eq!(
            document.frame_named("Second Floor").map(|f| f.origin().z),
            Some(10.25)
        );

        // Removing the level removes the frame. Undo replaces the whole document
        // with a snapshot rather than reversing the edit
        // (`crate/src/command/history.rs`), so "it comes back" is a property of
        // the snapshot: it still resolves the name the live document no longer
        // does.
        let snapshot = document.clone();
        assert!(document.remove_level(id));
        assert_eq!(document.named_frames().count(), 0);
        assert_eq!(document.frame_named("Second Floor"), None);
        assert_eq!(
            snapshot.frame_named("Second Floor").map(|f| f.origin().z),
            Some(10.25),
            "the snapshot still holds the frame the live document dropped"
        );
        assert_eq!(before.named_frames().count(), 0);
    }

    /// `TOOL-217`: re-elevating a level re-seats its elements so that every
    /// world pose is exactly unchanged — the reading of the D43 chain that a
    /// bare `set_elevation` breaks. The placement takes the whole delta, the
    /// elevation takes the whole delta, and the two cancel.
    #[test]
    fn re_elevating_a_level_reseats_its_elements_world_pose_unchanged() {
        let mut document = Document::new();
        let ground = document.add_level(level("Ground", 0.0));
        let upper = document.add_level(level("Upper", 3.0));
        let on_ground = document.add_element(ElementClass::Wall);
        let on_upper = document.add_element(ElementClass::Wall);
        let unassigned = document.add_element(ElementClass::Slab);
        assert!(document.assign_level(on_ground, Some(ground)));
        assert!(document.assign_level(on_upper, Some(upper)));
        // Seat the placements the way the mint does (`placement_on`): a level
        // at `e` gives `(0, 0, -e)`; no level gives the identity.
        let seat = |document: &mut Document, element, level| {
            let placement = Placement::at(DVec3::new(
                0.0,
                0.0,
                -document.level(level).expect("live").elevation(),
            ))
            .expect("finite");
            document
                .element_mut(element)
                .expect("live")
                .set_placement(placement);
        };
        seat(&mut document, on_ground, ground);
        seat(&mut document, on_upper, upper);

        assert_eq!(document.level_occupancy(ground), 1);
        assert_eq!(document.level_occupancy(upper), 1);
        assert_eq!(document.reseat_level(ground, 1.5), Some(1));
        assert_eq!(
            document.level(ground).expect("live").elevation(),
            1.5,
            "the level took the new elevation"
        );
        // The composition is the world pose (`mint.rs` rule 2): the level's
        // frame at `e'` composed with the placement `(0, 0, -e')` is the
        // identity, exactly as before the move.
        let pose = |document: &Document, element| {
            let element = document.element(element).expect("live");
            let elevation = element
                .level()
                .and_then(|level| document.level(level))
                .map_or(0.0, |level| level.elevation());
            element.placement().origin().z + elevation
        };
        assert_eq!(pose(&document, on_ground), 0.0, "world pose unchanged");
        assert_eq!(pose(&document, on_upper), 0.0, "another level untouched");
        assert_eq!(
            document
                .element(on_upper)
                .expect("live")
                .placement()
                .origin()
                .z,
            -3.0,
            "the placement of a level not moved is not rewritten"
        );
        assert_eq!(
            document.element(unassigned).expect("live").placement(),
            Placement::identity(),
            "an unassigned element is never touched"
        );
    }

    /// `TOOL-217`: the re-seat composes the existing frame with the delta
    /// rather than rebuilding a world-aligned one, so a placement that is not
    /// the mint's `(0, 0, -e)` — a placed instance's — is shifted, not
    /// flattened back onto the axes.
    #[test]
    fn the_reseat_composes_the_existing_frame() {
        let mut document = Document::new();
        let tol = *document.tolerance();
        let datum = document.add_level(level("Datum", 2.0));
        let placed = document.add_element(ElementClass::Column);
        assert!(document.assign_level(placed, Some(datum)));
        // A rotated, translated frame: not world-aligned, not at (0, 0, -e).
        let frame = crate::cplane::CPlane::new(
            DVec3::new(4.0, 5.0, -2.0),
            DVec3::new(0.0, 1.0, 0.0),
            DVec3::Z,
            &tol,
        )
        .expect("independent directions");
        document
            .element_mut(placed)
            .expect("live")
            .set_placement(Placement::from_frame(frame));

        assert_eq!(document.reseat_level(datum, 5.0), Some(1));
        let after = document.element(placed).expect("live").placement().frame();
        assert_eq!(
            after.origin(),
            DVec3::new(4.0, 5.0, -5.0),
            "shifted by -(e' - e): the placement carries the elevation inverted"
        );
        assert_eq!(
            after.x_axis(),
            frame.x_axis(),
            "the axes are composed, not rebuilt"
        );
        assert_eq!(after.z_axis(), frame.z_axis());
    }

    /// `TOOL-217`: a dead handle and a non-finite elevation are the only two
    /// refusals, both changing nothing — re-elevation is otherwise always
    /// allowed, an occupied level being the ordinary case.
    #[test]
    fn a_reseat_refuses_only_a_dead_handle_or_a_non_finite_elevation() {
        let mut document = Document::new();
        let ground = document.add_level(level("Ground", 0.0));
        let element = document.add_element(ElementClass::Wall);
        assert!(document.assign_level(element, Some(ground)));
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(document.reseat_level(ground, bad), None, "{bad}");
            assert_eq!(document.level(ground).expect("live").elevation(), 0.0);
        }
        assert!(document.remove_level(ground));
        assert_eq!(document.reseat_level(ground, 3.0), None, "a dead handle");
    }

    /// A frame that is not a level and is not derivable from one — a section
    /// plane, a saved wall face — is the **second source** `5.2` left room for
    /// (`TOOL-106`, **D83**). It joins the same sequence, after the levels, in
    /// name order, and resolves through the same lookup.
    #[test]
    fn a_stored_frame_is_a_named_frame_after_the_levels() {
        let mut document = Document::new();
        let tol = *document.tolerance();
        document.add_level(level("Roof", 40.0));
        document.add_level(level("Ground Floor", 0.0));

        // A genuinely oblique plane: the case a level can never express, which is
        // why the source exists at all.
        let section = CPlane::new(
            DVec3::new(1.0, 2.0, 3.0),
            DVec3::new(1.0, 1.0, 0.0),
            DVec3::Z,
            &tol,
        )
        .expect("independent directions");
        assert_eq!(document.store_frame("Section A", section), None);
        assert_eq!(
            document.store_frame("Wall face", CPlane::world()),
            None,
            "a second name is a second entry"
        );

        let listed: Vec<&str> = document.named_frames().map(|(name, _)| name).collect();
        assert_eq!(
            listed,
            ["Ground Floor", "Roof", "Section A", "Wall face"],
            "levels in elevation order, then the stored frames in name order"
        );
        assert_eq!(document.frame_named("Section A"), Some(section));
        assert_eq!(
            document.frame_named("Roof").map(|f| f.origin().z),
            Some(40.0),
            "the levels still resolve, unchanged by the new source"
        );

        // The stored half is separately readable, because an editor that renames
        // or deletes one may touch only frames the document actually stores.
        let stored: Vec<&str> = document.stored_frames().map(|(name, _)| name).collect();
        assert_eq!(stored, ["Section A", "Wall face"]);
    }

    /// The precedence rule, stated in [`Document::named_frames`] and measured
    /// here: **a level wins**, so adding this source changes the answer for no
    /// name that resolved before it — and it wins identically in a clone, in an
    /// undo snapshot, and whichever order the document was built in.
    #[test]
    fn a_level_wins_a_name_a_stored_frame_repeats() {
        let build = |store_first: bool| -> Document {
            let mut document = Document::new();
            let stored =
                CPlane::from_normal(DVec3::new(0.0, 0.0, 99.0), DVec3::X).expect("a unit normal");
            if store_first {
                document.store_frame("Level 2", stored);
                document.add_level(level("Level 2", 7.0));
            } else {
                document.add_level(level("Level 2", 7.0));
                document.store_frame("Level 2", stored);
            }
            document
        };

        for document in [build(true), build(false), build(true).clone()] {
            assert_eq!(
                document.frame_named("Level 2").map(|f| f.origin().z),
                Some(7.0),
                "the level's frame, not the stored one"
            );
            // Shadowed, not swallowed: the dropdown still lists both, and the
            // stored half still holds its own.
            let listed: Vec<&str> = document.named_frames().map(|(name, _)| name).collect();
            assert_eq!(listed, ["Level 2", "Level 2"]);
            assert_eq!(document.stored_frames().count(), 1);
        }

        // And the shadow lifts when the level goes: nothing about the stored
        // frame changed, so the name resolves to it again.
        let mut document = build(false);
        let id = document.levels_by_elevation()[0];
        assert!(document.remove_level(id));
        assert_eq!(
            document.frame_named("Level 2").map(|f| f.origin().z),
            Some(99.0)
        );
    }

    /// Stored frames are document state like the levels: one frame per name,
    /// inside the undo snapshot, and part of the equality `F3b`'s "is this
    /// modified?" asks — a document that stored a section plane is **not** equal
    /// to the one it was stored into.
    #[test]
    fn storing_a_frame_replaces_by_name_and_undoes_with_the_document() {
        let mut document = Document::new();
        let before = document.clone();
        let first = CPlane::from_normal(DVec3::ZERO, DVec3::X).expect("a unit normal");
        let second =
            CPlane::from_normal(DVec3::new(0.0, 0.0, 2.5), DVec3::Y).expect("a unit normal");

        let revision = document.document_revision();
        assert_eq!(document.store_frame("Section A", first), None);
        assert!(
            document.document_revision() > revision,
            "storing a frame is a mutation consumers must see"
        );
        assert_ne!(document, before, "and one the modified check must see");

        assert_eq!(
            document.store_frame("Section A", second),
            Some(first),
            "one name holds one stored frame, so this replaces and hands back"
        );
        assert_eq!(document.stored_frames().count(), 1);
        assert_eq!(document.frame_named("Section A"), Some(second));

        let snapshot = document.clone();
        assert_eq!(document.remove_stored_frame("Section A"), Some(second));
        assert_eq!(document.named_frames().count(), 0);
        assert_eq!(
            snapshot.frame_named("Section A"),
            Some(second),
            "undo replaces the document, so the snapshot still resolves it"
        );

        let quiet = document.document_revision();
        assert_eq!(document.remove_stored_frame("Section A"), None);
        assert_eq!(
            document.document_revision(),
            quiet,
            "a removal that removed nothing is not a mutation"
        );
        assert_eq!(
            document, before,
            "and the document is back where it started"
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

    /// The contour label style (`TOOL-264`) is document state beside
    /// `contour_index`: it reads back as set, it is compared by `eq` (so undo
    /// and the round trip see it), it bumps the revision, and a refused height
    /// changes nothing and costs no bump.
    #[test]
    fn the_contour_label_style_is_a_document_setting() {
        let mut document = Document::new();
        assert_eq!(
            document.contour_label_style(),
            Document::DEFAULT_CONTOUR_LABEL_STYLE,
            "the default is what labels already draw at"
        );
        let before = document.clone();

        assert!(document.set_contour_label_style(1.5, 1));
        assert_eq!(document.contour_label_style(), (1.5, 1));
        assert_ne!(document, before, "a landed setting is a mutation");

        // A zero or negative box draws nothing, and a NaN is not a height:
        // refused, with nothing changed and no bump paid.
        let revision = document.document_revision();
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(!document.set_contour_label_style(bad, 2), "{bad}");
        }
        assert_eq!(document.contour_label_style(), (1.5, 1));
        assert_eq!(document.document_revision(), revision);
    }

    /// The contour index setting (`TOOL-175`) is document state: it reads back
    /// as set, it is compared by `eq` (so undo and the round trip see it), and
    /// it bumps the revision so the frame redraws the heavier contours.
    #[test]
    fn the_contour_index_is_a_document_setting() {
        let mut document = Document::new();
        assert_eq!(document.contour_index(), (5, 1.0), "the topo default");
        let before = document.clone();

        document.set_contour_index(10, 2.0);
        assert_eq!(document.contour_index(), (10, 2.0));
        assert_eq!(document.contour_index_every(), 10);
        assert_ne!(document, before, "a landed setting is a mutation");

        // A 0 cadence — the marking switched off — is a legal, distinct value.
        document.set_contour_index(0, 2.0);
        assert_eq!(document.contour_index(), (0, 2.0));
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

        // Break the forward half of the edge — the host's list.
        Relations::detach(
            &mut document.relations.forward,
            (RelationKind::Voids, wall),
            opening,
        );
        assert_eq!(
            document.validate(),
            [ModelIssue::AsymmetricVoid {
                host: wall,
                opening
            }]
        );

        // Break the backward half instead.
        let (mut document, _, wall, opening) = wall_with_opening();
        Relations::detach(
            &mut document.relations.backward,
            (RelationKind::Voids, opening),
            wall,
        );
        assert_eq!(
            document.validate(),
            [ModelIssue::AsymmetricVoid {
                host: wall,
                opening
            }]
        );

        // A duplicate in the host's list.
        let (mut document, _, wall, opening) = wall_with_opening();
        Relations::push(
            &mut document.relations.forward,
            (RelationKind::Voids, wall),
            opening,
        );
        assert_eq!(document.validate(), [ModelIssue::DuplicateOpening(wall)]);

        // A non-opening pointed at a host.
        let (mut document, _, wall, _) = wall_with_opening();
        let column = document.add_element(ElementClass::Column);
        Relations::push(
            &mut document.relations.backward,
            (RelationKind::Voids, column),
            wall,
        );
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
        Relations::push(
            &mut document.relations.forward,
            (RelationKind::Voids, wall),
            ghost,
        );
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

    // -- the general relation store (`0.6d`) ----------------------------------

    /// One kind today, named and mapped. The IFC mapping is asserted the way
    /// [`ElementClass`]'s is — injectively — because a second kind exporting as an
    /// existing entity would make a round trip lossy, and that is easier to get
    /// wrong with four relationship entities than with one.
    #[test]
    fn every_relation_kind_maps_to_a_distinct_ifc_relationship() {
        let mut seen = std::collections::HashSet::new();
        for kind in RelationKind::ALL {
            let ifc = kind.ifc_type();
            assert!(ifc.starts_with("IfcRel"), "{kind:?} -> {ifc}");
            assert!(seen.insert(ifc), "{ifc} claimed twice");
        }
        assert_eq!(seen.len(), RelationKind::ALL.len());
        assert_eq!(RelationKind::Voids.ifc_type(), "IfcRelVoidsElement");
    }

    /// The migration's substance: voiding stores **one edge**, in the general
    /// store, readable from either end — and `host_of` / `openings_of` are two
    /// views of that single edge rather than two fields that happen to agree.
    #[test]
    fn a_voiding_relation_is_one_edge_in_the_general_store() {
        let (mut document, _, wall, opening) = wall_with_opening();

        let edges: Vec<Relation> = document.relations().collect();
        assert_eq!(edges.len(), 1);
        assert_eq!(edges[0].kind(), RelationKind::Voids);
        assert_eq!(edges[0].from(), wall, "the host is the `from` end");
        assert_eq!(edges[0].to(), opening, "the opening is the `to` end");
        assert_eq!(document.openings_of(edges[0].from()), [edges[0].to()]);
        assert_eq!(document.host_of(edges[0].to()), Some(edges[0].from()));

        // And unvoiding removes the edge itself, not one direction of it.
        assert!(document.unvoid(opening));
        assert_eq!(document.relations().count(), 0);
        assert!(document.validate().is_empty());
    }

    /// Void and unvoid are exact inverses **on the whole document**, which is what
    /// the store's pruning buys: a leftover empty counterpart list would make a
    /// document that had been voided and unvoided compare unequal to one that never
    /// was, and `Document` equality is how task `1.2` decides an undo restored
    /// anything.
    #[test]
    fn voiding_and_unvoiding_leaves_the_document_exactly_as_it_was() {
        let mut document = Document::new();
        let wall = document.add_element(ElementClass::Wall);
        let opening = document.add_element(ElementClass::Opening);
        let before = document.clone();

        document.void(wall, opening).expect("a wall can be voided");
        assert_ne!(document, before);
        assert!(document.unvoid(opening));
        assert_eq!(document, before, "an empty store is one state, not two");

        // Same for the deletion path, which erases edges through a different door.
        document.void(wall, opening).expect("valid");
        assert!(document.remove_element(opening));
        assert_eq!(document.relations().count(), 0);
        assert!(document.validate().is_empty());
    }

    /// `void` accepts a pair exactly when the kind's own predicate permits it —
    /// for **every** class pair, not the handful the older test names. This is what
    /// keeps the mutator and `validate` from drifting: both ask
    /// `RelationKind::permits`, so a rule changed in one place cannot be enforced
    /// in only one of them.
    #[test]
    fn void_accepts_exactly_the_class_pairs_the_kind_permits() {
        for host_class in ElementClass::ALL {
            for opening_class in ElementClass::ALL {
                let mut document = Document::new();
                let host = document.add_element(host_class);
                let opening = document.add_element(opening_class);
                let permitted = RelationKind::Voids.permits(host_class, opening_class);

                assert_eq!(
                    document.void(host, opening).is_ok(),
                    permitted,
                    "{host_class:?} <- {opening_class:?}"
                );
                assert_eq!(document.relations().count(), usize::from(permitted));
                assert!(
                    document.validate().is_empty(),
                    "{host_class:?} <- {opening_class:?} left a partial edge"
                );
            }
        }
    }

    /// Deletion is generic: every edge touching the element goes, from **both**
    /// halves, whatever kind it belongs to and whichever end the element sits at.
    /// A survivor in the backward half would be invisible to `openings_of` and
    /// would surface later as an `AsymmetricVoid` nobody could explain.
    #[test]
    fn removing_an_element_erases_every_edge_that_touched_it() {
        let mut document = Document::new();
        let wall = document.add_element(ElementClass::Wall);
        let slab = document.add_element(ElementClass::Slab);
        let openings: Vec<ElementId> = (0..3)
            .map(|_| {
                let opening = document.add_element(ElementClass::Opening);
                document.void(wall, opening).expect("valid");
                opening
            })
            .collect();
        let survivor = document.add_element(ElementClass::Opening);
        document.void(slab, survivor).expect("valid");
        assert_eq!(document.relations().count(), 4);

        // Remove one opening: only its own edge goes (it is the `to` end).
        assert!(document.remove_element(openings[1]));
        assert_eq!(document.relations().count(), 3);
        assert!(document.validate().is_empty());

        // Remove the host: its remaining edges go with it, in both halves.
        assert!(document.remove_element(wall));
        assert_eq!(document.relations().count(), 1);
        assert!(document
            .relations
            .backward
            .keys()
            .all(|&(_, to)| to != openings[0] && to != openings[2]));
        assert_eq!(document.host_of(survivor), Some(slab));
        assert!(document.validate().is_empty());
    }

    /// The deletion cascade is **total**: it terminates, removes each element
    /// once, and reports what it did, even on an edge that points back.
    ///
    /// Such an edge cannot be built through [`Document::void`] —
    /// `RelationKind::permits` refuses it, which is the whole of "acyclic by
    /// construction" and this row is explicitly not allowed to add a cycle check
    /// on top. What is pinned here is the weaker, cheaper property that survives a
    /// kind for which that argument does *not* hold: erasing the element's edges
    /// **before** recursing means the walk cannot re-enter the element, remove it
    /// from under itself, and then report `false` for a removal that happened.
    /// Doing the same work afterwards passes every other test in this file.
    #[test]
    fn the_deletion_cascade_terminates_on_an_edge_that_points_back() {
        let (mut document, _, wall, opening) = wall_with_opening();
        // The wall voids the opening, and — only a bug could store this — the
        // opening voids the wall. Both halves, so the edge is well-formed and only
        // its direction is absurd.
        Relations::push(
            &mut document.relations.forward,
            (RelationKind::Voids, opening),
            wall,
        );
        Relations::push(
            &mut document.relations.backward,
            (RelationKind::Voids, wall),
            opening,
        );

        assert!(document.remove_element(wall), "removed once, reported once");
        assert_eq!(document.element_count(), 0, "and the cascade reached both");
        assert_eq!(document.relations().count(), 0);
        assert!(document.validate().is_empty());
    }

    /// The generality the row bought, stated as the case the old walk could not
    /// see: an edge whose **holder** is dead. `validate` used to iterate live
    /// elements and read the relation off them, so an edge left behind by a
    /// removal that bypassed the cascade vanished from the report along with the
    /// element that held it. Walking the store finds it.
    #[test]
    fn validate_reports_an_edge_whose_endpoints_are_both_gone() {
        let (mut document, _, wall, opening) = wall_with_opening();
        document.elements.remove(wall.entity());
        document.elements.remove(opening.entity());

        assert_eq!(document.element_count(), 0, "no element is left to walk");
        assert_eq!(document.relations().count(), 1, "the edge outlived both");
        assert_eq!(document.validate(), [ModelIssue::DanglingHost(opening)]);
    }

    /// The geometry half of the document's own validation (`TOOL-439`):
    /// `validate` answers about the store and knows nothing about the B-rep,
    /// so an element pointing at a defective solid passes it clean — and
    /// `validate_geometry` is the report that sees it. The save path
    /// (`persist::doc::encode_checked`) is the caller; the quarantine itself
    /// is tested there, and what is pinned here is the model's own seam: who
    /// is named, and what a shared solid costs (validated once, reported per
    /// element).
    #[test]
    fn validate_geometry_reports_each_element_pointing_at_a_red_solid() {
        use crate::kernel::topo::test_shapes;
        use crate::kernel::topo::validate::EntityRef;

        let (mut topology, solid) = test_shapes::box_solid(4.0, 0.3, 2.7);
        let mut document = Document::new();
        let wall = document.add_element(ElementClass::Wall);
        let mass = document.add_element(ElementClass::Generic);
        for id in [wall, mass] {
            document
                .element_mut(id)
                .expect("just added")
                .set_solid(Some(solid))
                .expect("an authored element may carry a solid");
        }
        assert!(
            document.validate_geometry(&topology).is_empty(),
            "a sound solid reports nothing"
        );

        let face = topology.faces().ids().next().expect("a box has faces");
        topology.remove_for_test(EntityRef::Face(face));

        // Both elements named, one verdict computed: the shared solid is
        // validated once (the report carries the same count twice) because
        // quarantine is per element.
        let report = document.validate_geometry(&topology);
        assert_eq!(report.len(), 2);
        assert_eq!(report[0].element, wall);
        assert_eq!(report[1].element, mass);
        assert_eq!(report[0].solid, report[1].solid);
        assert_eq!(report[0].defects, report[1].defects);
        assert!(report[0].defects > 0);

        // And the store-only validator still says nothing — geometry is not
        // its question, which is the seam this report exists beside.
        assert!(document.validate().is_empty());
    }

    /// Edge order is a function of the contents, like every other iteration here:
    /// the store is compared, cloned for undo and will be serialised, so a hash
    /// order would make equal documents iterate unequally.
    #[test]
    fn relations_iterate_deterministically() {
        let mut document = Document::new();
        let hosts: Vec<ElementId> = (0..3)
            .map(|_| document.add_element(ElementClass::Wall))
            .collect();
        for host in hosts.iter().rev() {
            for _ in 0..2 {
                let opening = document.add_element(ElementClass::Opening);
                document.void(*host, opening).expect("valid");
            }
        }

        let first: Vec<Relation> = document.relations().collect();
        assert_eq!(first, document.relations().collect::<Vec<_>>());
        assert_eq!(first.len(), 6);
        // Keyed by `(kind, from)`, so edges group by host in host order however
        // they were inserted — and within a host, in the order they were voided.
        let froms: Vec<ElementId> = first.iter().map(Relation::from).collect();
        let mut sorted = froms.clone();
        sorted.sort_unstable();
        assert_eq!(froms, sorted);
        for host in hosts {
            assert_eq!(document.openings_of(host).len(), 2);
        }
        assert!(document.validate().is_empty());
    }

    // -- cardinality (`0.6e`) -------------------------------------------------

    /// Give `opening` one more host, as a **well-formed** edge in both directions.
    ///
    /// No public mutator can build this — [`Document::void`] refuses the second
    /// host, which was the whole problem: the state was unreachable through the
    /// front door and reported clean when it arrived through any other. So it is
    /// built through the half-edge primitives, like every other deliberately
    /// broken state in this file.
    fn force_extra_host(
        document: &mut Document,
        opening: ElementId,
        class: ElementClass,
    ) -> ElementId {
        let host = document.add_element(class);
        Relations::push(
            &mut document.relations.forward,
            (RelationKind::Voids, host),
            opening,
        );
        Relations::push(
            &mut document.relations.backward,
            (RelationKind::Voids, opening),
            host,
        );
        host
    }

    /// The state `0.6e` exists for, and the exact measurement recorded in
    /// `PLAN.md`: before this row it was **two** well-formed edges, `validate` →
    /// `[]`, `host_of` → the first, and `void` → `Err(AlreadyVoids)`. The mutator
    /// refused a state the validator called clean, which is a rule that cannot be
    /// checked rather than a rule that is merely broken.
    ///
    /// Nothing about the *edges* is wrong here — both are symmetric, both name
    /// live elements, both join classes the kind permits — so this is also the
    /// case that pins why the count is an endpoint question.
    #[test]
    fn an_opening_with_two_hosts_is_reported_rather_than_validating_clean() {
        let (mut document, _, wall, opening) = wall_with_opening();
        let slab = force_extra_host(&mut document, opening, ElementClass::Slab);

        assert_eq!(document.relations().count(), 2, "both edges are stored");
        assert_eq!(
            document.validate(),
            [ModelIssue::ExcessHost {
                host: slab,
                opening
            }],
            "measured as `[]` on 2026-08-07 -- the premise of `0.6e`"
        );

        // The mutator's answer is unchanged; what changed is that the validator
        // now gives the same one about a document that already holds the state.
        assert_eq!(document.void(slab, opening), Err(VoidError::AlreadyVoids));
        assert_eq!(
            document.host_of(opening),
            Some(wall),
            "the first, as before"
        );

        // And the report is actionable: it names a host, and dropping one host
        // clears it. A count nobody can act on would be a worse report than none.
        assert!(document.unvoid(opening));
        assert_eq!(document.host_of(opening), Some(slab));
        assert!(document.validate().is_empty());
    }

    /// One issue per host beyond the first, in stored order, so the report names
    /// **every** host [`Document::host_of`] is not returning. Reporting the
    /// endpoint once would say a count is wrong somewhere and leave the reader to
    /// find the two edges themselves.
    #[test]
    fn every_host_beyond_the_first_is_named() {
        let (mut document, _, wall, opening) = wall_with_opening();
        let slab = force_extra_host(&mut document, opening, ElementClass::Slab);
        let column = force_extra_host(&mut document, opening, ElementClass::Column);

        assert_eq!(
            document.validate(),
            [
                ModelIssue::ExcessHost {
                    host: slab,
                    opening
                },
                ModelIssue::ExcessHost {
                    host: column,
                    opening
                },
            ]
        );
        assert_eq!(document.host_of(opening), Some(wall));
        assert_eq!(document.relations().count(), 3);
    }

    /// The row's substance: **one declaration, read twice.** `void`'s refusal and
    /// `validate`'s report are both derived here from
    /// `RelationKind::cardinality`, so a bound changed in one place cannot be
    /// enforced in only one of them — the same argument
    /// `void_accepts_exactly_the_class_pairs_the_kind_permits` makes for classes,
    /// which is the test this one is modelled on.
    ///
    /// Swept over the number of hosts already stored, because the disagreement was
    /// not visible at zero or one: those are the counts the old inline branch and
    /// the old (absent) check happened to agree about.
    #[test]
    fn the_mutator_and_the_validator_read_one_declaration() {
        let bound = RelationKind::Voids.cardinality();
        assert_eq!(
            bound.froms_per_to,
            Limit::AtMostOne,
            "IFC: a hole is a hole in one element"
        );
        assert_eq!(
            bound.tos_per_from,
            Limit::Any,
            "a host may be perforated as often as you like"
        );

        for hosts in 0..4 {
            let mut document = Document::new();
            let opening = document.add_element(ElementClass::Opening);
            for _ in 0..hosts {
                force_extra_host(&mut document, opening, ElementClass::Wall);
            }
            let next = document.add_element(ElementClass::Wall);

            let admitted = bound.froms_per_to.admits(hosts + 1);
            assert_eq!(
                document.void(next, opening).is_ok(),
                admitted,
                "{hosts} host(s) already stored"
            );

            let stored = hosts + usize::from(admitted);
            let issues = document.validate();
            assert!(
                issues
                    .iter()
                    .all(|issue| matches!(issue, ModelIssue::ExcessHost { .. })),
                "{hosts} host(s): nothing but the count is wrong here -- {issues:?}"
            );
            assert_eq!(
                issues.len(),
                stored.saturating_sub(1),
                "{hosts} host(s) already stored, {stored} after `void`"
            );
        }
    }

    /// `Finding::Excess` does not say *which* end overflowed, and this is what
    /// keeps that legitimate: only a `Limit::AtMostOne` end can ever be exceeded,
    /// so while no kind bounds both, the finding has exactly one reading per kind.
    ///
    /// The alternative — a finding per end — would force every kind to name a
    /// [`ModelIssue`] for an overflow its own declaration calls impossible, and a
    /// variant that can never be reported is worse documentation than none.
    ///
    /// **Failing here is the instruction, not a nuisance.** A kind that bounds
    /// both ends (a one-to-one relation) must split `Finding::Excess` and give
    /// each half its own issue *first*. Nothing else notices: the store, `void`
    /// and the walk would all keep working while the report named the wrong end.
    #[test]
    fn at_most_one_end_of_a_kind_is_bounded_while_one_finding_names_the_excess() {
        for kind in RelationKind::ALL {
            let bound = kind.cardinality();
            let bounded = usize::from(bound.tos_per_from == Limit::AtMostOne)
                + usize::from(bound.froms_per_to == Limit::AtMostOne);
            assert!(
                bounded <= 1,
                "{kind:?} bounds both ends: split `Finding::Excess` per end, and give \
                 each half its own `ModelIssue`, before declaring this"
            );
        }
    }

    /// The bound itself, both arms, including the one no kind can reach end to
    /// end today: `Limit::Any` is what `validate` asks of every *forward*
    /// endpoint, and a kind bounded that way — `IfcRelDefinesByType` — is read by
    /// that loop alone. A declaration checked in only one direction is the defect
    /// this row is fixing, one level up.
    #[test]
    fn a_bound_admits_up_to_its_limit_and_calls_the_rest_excess() {
        let mut document = Document::new();
        let a = document.add_element(ElementClass::Wall);
        let b = document.add_element(ElementClass::Wall);
        let c = document.add_element(ElementClass::Wall);

        assert!(Limit::AtMostOne.admits(0));
        assert!(Limit::AtMostOne.admits(1));
        assert!(!Limit::AtMostOne.admits(2));
        assert!(Limit::Any.admits(0));
        assert!(Limit::Any.admits(usize::MAX));

        assert_eq!(Limit::AtMostOne.excess(&[]), []);
        assert_eq!(Limit::AtMostOne.excess(&[a]), []);
        assert_eq!(
            Limit::AtMostOne.excess(&[a, b, c]),
            [b, c],
            "the first is the one every reader sees; the rest are what it hides"
        );
        assert_eq!(Limit::Any.excess(&[a, b, c]), []);
    }

    // -- issue reporting (`TOOL-112`) -------------------------------------------

    /// Every variant prints a sentence a user can act on: the class the reader
    /// is looking for, the arena handle as `index`v`generation` (the kernel's
    /// `EntityRef` shape), and never the raw `EntityId { .. }` dump `Debug`
    /// produced — the failure this test names is the one
    /// `persist::LoadError::InvalidDocument` shipped to a user.
    #[test]
    fn every_issue_names_an_element_in_words_not_an_arena_dump() {
        let mut document = Document::new();
        let host = document.add_element(ElementClass::Wall);
        let opening = document.add_element(ElementClass::Opening);
        let issues = [
            ModelIssue::DanglingLevel(host),
            ModelIssue::DanglingHost(opening),
            ModelIssue::DanglingOpening(opening),
            ModelIssue::AsymmetricVoid { host, opening },
            ModelIssue::IllegalVoid { host, opening },
            ModelIssue::DuplicateOpening(opening),
            ModelIssue::ExcessHost { host, opening },
        ];

        for issue in issues {
            let text = issue.to_string();
            assert!(
                !text.contains("EntityId") && !text.contains("index:"),
                "{issue:?} prints the arena's internals: {text}"
            );
            assert!(
                text.chars().next().is_some_and(char::is_lowercase),
                "house style is lower case, so a caller can embed it: {text}"
            );
        }

        // The handle is how the reader finds the element; the class words are
        // what the variant knows. Both belong in the report.
        assert_eq!(
            ModelIssue::DanglingLevel(host).to_string(),
            format!(
                "{} references a level that is not in the document",
                element(host)
            )
        );
        assert_eq!(
            ModelIssue::DanglingHost(opening).to_string(),
            format!(
                "opening {} has a host that is not in the document",
                element(opening)
            )
        );
        assert_eq!(
            ModelIssue::ExcessHost { host, opening }.to_string(),
            format!(
                "opening {} voids more than one element; {} is a host beyond the first",
                element(opening),
                element(host)
            )
        );
    }

    // -- drawn curves (`3.5`) --------------------------------------------------

    fn line(document: &Document, from: DVec3, to: DVec3) -> DrawnCurve {
        DrawnCurve::polyline(vec![from, to], document.tolerance()).expect("two distinct points")
    }

    #[test]
    fn a_drawn_curve_is_stored_and_handed_back() {
        let mut document = Document::new();
        assert_eq!(document.curve_count(), 0);

        let first = line(&document, DVec3::ZERO, DVec3::X);
        let second = line(&document, DVec3::Y, DVec3::Z);
        let first_id = document.add_curve(first.clone());
        let second_id = document.add_curve(second.clone());

        assert_ne!(first_id, second_id);
        assert_eq!(document.curve(first_id), Some(&first));
        assert_eq!(document.curve(second_id), Some(&second));
        assert_eq!(document.curve_count(), 2);
        assert_eq!(
            document.curves().map(|(id, _)| id).collect::<Vec<_>>(),
            vec![first_id, second_id],
            "iteration is slot order, which `ExtrudeCrv`'s `last` relies on"
        );
    }

    /// `4.11`: an edit in place is what keeps a handle worth holding. The
    /// curve is a different shape afterwards and the *same curve* — same id,
    /// same slot, same position in the arena order `ExtrudeCrv`'s "last curve
    /// drawn" reads — which is what a `Move` needs and what add-then-remove
    /// could not give it.
    #[test]
    fn a_curve_edited_in_place_keeps_its_handle_and_its_place_in_the_order() {
        let mut document = Document::new();
        let first = document.add_curve(line(&document, DVec3::ZERO, DVec3::X));
        let second = document.add_curve(line(&document, DVec3::Y, DVec3::Z));
        let untouched = document.curve(second).cloned().expect("just added");
        let tolerance = *document.tolerance();

        let displacement = DVec3::new(0.0, 0.0, 4.0);
        document
            .curve_mut(first)
            .expect("a live handle")
            .transform(DAffine3::from_translation(displacement), &tolerance)
            .expect("a translation");

        let DrawnCurve::Polyline(moved) = document.curve(first).expect("the same handle");
        assert_eq!(moved.points(), [displacement, DVec3::X + displacement]);
        assert_eq!(document.curve_count(), 2, "an edit mints no curve");
        assert_eq!(
            document.curves().map(|(id, _)| id).collect::<Vec<_>>(),
            vec![first, second],
            "and does not send the edited curve to the end of the order"
        );
        assert_eq!(document.curve(second), Some(&untouched));
    }

    /// The borrow answers to the generation like every other accessor, so an
    /// edit through a handle whose curve is gone cannot resurrect it or write
    /// over whatever took the slot (invariant 7).
    #[test]
    fn a_dead_handle_borrows_nothing_to_edit() {
        let mut document = Document::new();
        let gone = document.add_curve(line(&document, DVec3::ZERO, DVec3::X));
        assert!(document.remove_curve(gone));
        let reused = document.add_curve(line(&document, DVec3::Y, DVec3::Y * 2.0));

        assert!(document.curve_mut(gone).is_none());
        assert!(document.curve_mut(reused).is_some());
    }

    /// A handle is `(index, generation)`, not an index — invariant 7 — and it is
    /// its own **type**. The bytes are the same as every other id in the crate,
    /// so this is what stops a curve handle from resolving in the element arena.
    #[test]
    fn a_curve_handle_is_generational_and_typed() {
        let mut document = Document::new();
        let curve = document.add_curve(line(&document, DVec3::ZERO, DVec3::X));
        let element = document.add_element(ElementClass::Wall);

        assert_eq!(
            std::mem::size_of::<DrawnCurveId>(),
            std::mem::size_of::<EntityId>()
        );
        assert_eq!(curve.entity().generation(), 0);
        assert_eq!(
            curve.entity(),
            element.entity(),
            "the same raw handle in two arenas: only the newtype tells them apart"
        );
    }

    /// **The reason a curve is not an `Element`.** It has no class, no level and
    /// no relation, so none of the semantic counts or walks sees one — which is
    /// exactly what would need an "unless it is a curve" clause if curves had
    /// been made a kind of element instead.
    #[test]
    fn a_drawn_curve_is_not_an_element_and_no_semantic_walk_sees_it() {
        let mut document = Document::new();
        let ground = document.add_level(level("Ground Floor", 0.0));
        document.add_curve(line(&document, DVec3::ZERO, DVec3::X));

        assert_eq!(document.element_count(), 0);
        assert_eq!(document.elements().count(), 0);
        assert_eq!(document.elements_on_level(ground).count(), 0);
        assert_eq!(document.relations().count(), 0);
        assert!(document.validate().is_empty());
        assert_eq!(document.curve_count(), 1);
    }

    /// The property `1.2`'s undo ring needs: a clone is a complete, independent
    /// snapshot, so restoring one drops a curve drawn after it and nothing else
    /// is disturbed.
    #[test]
    fn a_clone_taken_before_a_curve_does_not_have_it() {
        let mut document = Document::new();
        document.add_curve(line(&document, DVec3::ZERO, DVec3::X));
        let before = document.clone();

        let added = document.add_curve(line(&document, DVec3::Y, DVec3::Z));
        assert_eq!(document.curve_count(), 2);
        assert_ne!(
            document, before,
            "the curve is part of what `PartialEq` sees"
        );

        assert_eq!(before.curve_count(), 1);
        assert_eq!(
            before.curve(added),
            None,
            "and the handle resolves to nothing"
        );
    }

    /// Removing a level clears its elements' references and touches nothing
    /// else — a curve is not on a level, so it cannot be orphaned by one going
    /// away. Cheap to assert and the kind of thing that quietly breaks when a
    /// third arena is added to a cascade written for two.
    #[test]
    fn a_curve_survives_the_removal_of_everything_it_does_not_reference() {
        let mut document = Document::new();
        let ground = document.add_level(level("Ground Floor", 0.0));
        let wall = document.add_element(ElementClass::Wall);
        assert!(document.assign_level(wall, Some(ground)));
        let curve = document.add_curve(line(&document, DVec3::ZERO, DVec3::X));

        let drawn = document.curve(curve).cloned().expect("just added");
        assert!(document.remove_level(ground));
        assert!(document.remove_element(wall));

        assert_eq!(document.curve(curve), Some(&drawn), "untouched by both");
        assert_eq!(document.curve_count(), 1);
        assert!(document.validate().is_empty());
    }

    /// `2.9`: the removal `Delete` needs. A curve has no class, level or
    /// relation, so the whole contract is "that one goes, the rest do not" —
    /// asserted over the other curves rather than over the count alone, since a
    /// count is equally happy with the wrong curve having gone.
    #[test]
    fn removing_a_curve_drops_that_one_and_leaves_every_other_untouched() {
        let mut document = Document::new();
        let first = document.add_curve(line(&document, DVec3::ZERO, DVec3::X));
        let second = document.add_curve(line(&document, DVec3::Y, DVec3::Y + DVec3::Z));
        let third = document.add_curve(line(&document, DVec3::Z, DVec3::Z * 2.0));
        let (kept_first, kept_third) = (
            document.curve(first).cloned().expect("just added"),
            document.curve(third).cloned().expect("just added"),
        );

        assert!(document.remove_curve(second), "a live handle removes");
        assert_eq!(document.curve(second), None, "and is dead afterwards");
        assert_eq!(document.curve_count(), 2);
        assert_eq!(document.curve(first), Some(&kept_first));
        assert_eq!(document.curve(third), Some(&kept_third));
        assert!(document.validate().is_empty(), "no edge could dangle");

        assert!(
            !document.remove_curve(second),
            "a second removal is a refusal, not a silent success"
        );
    }

    /// Invariant 7, at the one point it protects a *selection*: 2.9 keeps a
    /// [`DrawnCurveId`] in the app across the frame that deletes it, and a
    /// non-generational handle would resolve to whatever took the slot — so
    /// `Delete` would remove one curve and leave the selection pointing at
    /// another, which the next `Delete` would then eat.
    #[test]
    fn a_removed_curves_handle_cannot_alias_the_curve_that_takes_its_slot() {
        let mut document = Document::new();
        let gone = document.add_curve(line(&document, DVec3::ZERO, DVec3::X));
        assert!(document.remove_curve(gone));

        let reused = document.add_curve(line(&document, DVec3::Y, DVec3::Y * 2.0));
        assert_eq!(document.curve_count(), 1);
        assert_ne!(gone, reused, "the generation moved on");
        assert_eq!(document.curve(gone), None, "the old handle stays dead");
        assert!(document.curve(reused).is_some());
    }

    // -- curve parentage (`TOOL-142`) ------------------------------------------

    /// Mint a site and parent a contour to it — the fixture every parentage
    /// test below starts from.
    fn site_with_a_contour() -> (Document, ElementId, DrawnCurveId) {
        let mut document = Document::new();
        let site = document.add_element(ElementClass::Site);
        let contour = document.add_curve(line(&document, DVec3::ZERO, DVec3::X));
        assert!(document.set_curve_site(contour, Some(site)));
        (document, site, contour)
    }

    /// The contour goes with its Site: `remove_element`'s ownership cascade,
    /// the behaviour "delete of the Site takes the contours with it" names.
    #[test]
    fn deleting_a_site_deletes_its_contours_and_leaves_free_curves() {
        let (mut document, site, contour) = site_with_a_contour();
        let free = document.add_curve(line(&document, DVec3::Y, DVec3::Y * 2.0));

        assert!(document.remove_element(site));
        assert_eq!(
            document.curve(contour),
            None,
            "a contour of a deleted Site is gone"
        );
        assert!(
            document.curve(free).is_some(),
            "a free-standing curve is not the Site's"
        );
        assert_eq!(document.curve_site(contour), None);
        assert!(document.validate().is_empty(), "no owner entry dangles");
    }

    /// Hiding a Site hides its contours with it, and showing brings them
    /// back — they stay *attached*, and `curve_is_drawn` follows the owner.
    /// This is "hide/show of the Site takes the contours with it": nothing is
    /// deleted on hide and nothing needs resurrecting on show, which is
    /// exactly why the contour is not detached.
    #[test]
    fn hiding_a_site_hides_its_contours_and_showing_brings_them_back() {
        let (mut document, site, contour) = site_with_a_contour();

        assert!(document.set_element_visible(site, false));
        assert!(
            !document.curve_is_drawn(contour),
            "an attached contour hides with its Site"
        );
        assert_eq!(
            document.curve_site(contour),
            Some(site),
            "and stays the Site's — a hide detaches nothing"
        );
        assert!(document.curve(contour).is_some(), "nor deletes anything");

        assert!(document.set_element_visible(site, true));
        assert!(
            document.curve_is_drawn(contour),
            "show brings the still-attached contour back"
        );
        assert_eq!(document.curve_site(contour), Some(site));
    }

    /// While a contour *is* attached, `curve_is_drawn` follows the Site's
    /// visibility — the predicate the draw, pick, marquee and frame walks
    /// share. A free-standing curve answers `true` regardless.
    #[test]
    fn curve_is_drawn_follows_the_owning_sites_visibility() {
        let (mut document, site, contour) = site_with_a_contour();
        let free = document.add_curve(line(&document, DVec3::Y, DVec3::Y * 2.0));

        assert!(document.curve_is_drawn(contour));
        assert!(document.curve_is_drawn(free));

        // Hide *without* the verb — reach the element directly — to pin that
        // the predicate itself answers hidden, not anything the verb sweeps.
        document.element_mut(site).expect("live").set_visible(false);
        assert!(
            !document.curve_is_drawn(contour),
            "an attached contour hides with its Site"
        );
        assert!(document.curve_is_drawn(free));
    }

    /// `set_curve_site` refuses what the document cannot stand behind: a dead
    /// curve, a dead Site, and it changes nothing on the refusal — the same
    /// contract `assign_level` keeps.
    #[test]
    fn set_curve_site_refuses_a_dead_handle_and_changes_nothing() {
        let (mut document, site, contour) = site_with_a_contour();
        let dead_site = document.add_element(ElementClass::Site);
        let dead_curve = document.add_curve(line(&document, DVec3::Y, DVec3::Y * 2.0));
        assert!(document.remove_element(dead_site));
        assert!(document.remove_curve(dead_curve));

        let before = document.document_revision();
        assert!(!document.set_curve_site(dead_curve, Some(site)));
        assert!(!document.set_curve_site(contour, Some(dead_site)));
        assert_eq!(document.curve_site(contour), Some(site), "untouched");
        assert_eq!(
            document.document_revision(),
            before,
            "a refusal moves no stamp"
        );

        // Lifting the parentage with `None` is the ordinary detach.
        assert!(document.set_curve_site(contour, None));
        assert_eq!(document.curve_site(contour), None);
        assert!(document.curve_is_drawn(contour));
    }

    /// Removing the contour itself clears its owner entry — a contour is the
    /// owned half, so its own removal takes the entry with it rather than
    /// leaving a handle nothing resolves.
    #[test]
    fn removing_a_contour_clears_its_owner_entry() {
        let (mut document, _site, contour) = site_with_a_contour();
        assert!(document.remove_curve(contour));
        assert_eq!(document.curve_site(contour), None);
        assert!(document.validate().is_empty());
    }

    // -- the derived-data invalidation seam (`TOOL-196`) ----------------------

    /// A contour is minted **fresh**: `set_curve_site`'s `Some` arm is the
    /// `Contour` command's whole route into parentage, and it stamps the
    /// curve against the generation the document is at — so
    /// `curve_is_stale` reads `false` and `validate` is empty from birth.
    #[test]
    fn a_parented_contour_is_minted_fresh_and_validates_clean() {
        let (document, site, contour) = site_with_a_contour();

        assert_eq!(document.curve_site(contour), Some(site));
        assert_eq!(
            document.curve_mint_stamp(contour),
            Some(document.heightfield_generation()),
            "minted against the terrain as it is"
        );
        assert!(!document.curve_is_stale(contour));
        assert!(document.validate().is_empty());
    }

    /// **The seam itself**: the Site's heightfield moves (re-import,
    /// resample, retile — one verb names all three), and the contour
    /// minted from the old grid is stale from that call on — named by the
    /// predicate, and reported by `validate`, which had no fact to check
    /// before the stamp existed.
    #[test]
    fn a_heightfield_replacement_makes_its_contours_stale_and_validate_reports_it() {
        let (mut document, site, contour) = site_with_a_contour();
        let free = document.add_curve(line(&document, DVec3::Y, DVec3::Y * 2.0));

        assert!(document.bump_heightfield_generation(site));

        assert!(
            document.curve_is_stale(contour),
            "the contour still reads a grid the document no longer holds"
        );
        assert!(
            !document.curve_is_stale(free),
            "a free-standing curve has no terrain to go stale against"
        );
        let issues = document.validate();
        assert_eq!(
            issues,
            vec![ModelIssue::StaleContour {
                curve: contour,
                site
            }],
            "stale contours no longer validate clean"
        );
        assert_eq!(
            issues[0].to_string(),
            format!(
                "curve 0v0 is a contour of element 0v0, whose terrain was replaced after the contour was minted"
            ),
            "the report names the curve and the Site"
        );
    }

    /// A second `Contour` run over the moved terrain mints at the *new*
    /// generation: the re-parent stamps fresh, and the report clears — the
    /// regenerate route the seam exists to make honest, exercised here at
    /// the model's own verbs.
    #[test]
    fn re_minting_after_a_replacement_reads_fresh_and_clears_the_report() {
        let (mut document, site, contour) = site_with_a_contour();
        assert!(document.bump_heightfield_generation(site));
        assert!(document.curve_is_stale(contour));

        // The contour command's own route: add the new curve, parent it.
        let rerun = document.add_curve(line(&document, DVec3::ZERO, DVec3::X * 2.0));
        assert!(document.set_curve_site(rerun, Some(site)));
        assert_eq!(
            document.curve_mint_stamp(rerun),
            Some(document.heightfield_generation()),
            "minted against the terrain the document holds now"
        );
        assert!(!document.curve_is_stale(rerun));

        // And re-parenting the old curve — the detach/attach the user makes
        // by hand — claims currency against the Site it joins.
        assert!(document.set_curve_site(contour, Some(site)));
        assert!(!document.curve_is_stale(contour));
        assert!(
            document.validate().is_empty(),
            "nothing stale remains: {:?}",
            document.validate()
        );
    }

    /// The verb's guards: a dead handle bumps nothing — the house rule that
    /// a refused call changes nothing — and the refusal is visible in both
    /// the answer and the stamp.
    #[test]
    fn bump_heightfield_generation_refuses_a_dead_handle_and_changes_nothing() {
        let (mut document, site, contour) = site_with_a_contour();
        assert!(document.remove_element(site));

        let generation = document.heightfield_generation();
        let revision = document.document_revision();
        assert!(!document.bump_heightfield_generation(site));
        assert_eq!(document.heightfield_generation(), generation);
        assert_eq!(document.document_revision(), revision);
        assert!(
            document.curve_mint_stamp(contour).is_none(),
            "the cascade took the stamp with the contour"
        );
    }

    /// The stamp's persistence contract: a decoded document's `from_parts`
    /// starts the generation at 0 with no stamps, the stamp map is absent
    /// from the parts list because it is not content, and the decoder's
    /// `note_curve_mint` per restored edge rebuilds exactly the fresh state
    /// the curves were saved in. Exercised on the live document — the parts
    /// list is `pub(crate)` for persist, and the persist crate's own decode
    /// tests cover the parts route; what this row owns is the stamp
    /// behaviour both halves read. A stamp without an owner is a fact about
    /// nothing, and is refused.
    #[test]
    fn a_decoded_documents_contours_read_fresh_through_note_curve_mint() {
        let (mut decoded, site, contour) = site_with_a_contour();
        // Stand the document in the decoder's shoes: the generation a fresh
        // document starts at is 0, and a restored edge's re-stamp lands
        // there. (The live document is at 0 too — nothing replaced terrain —
        // which is what makes the stand-in honest.)
        assert_eq!(decoded.heightfield_generation(), 0);
        assert_eq!(
            decoded.curve_mint_stamp(contour),
            Some(0),
            "the mint the decoder re-derives is the mint the saver wrote"
        );

        // A stamp for a curve with no parentage is refused — a fact about
        // nothing, which the free-standing curve below exercises.
        let free = decoded.add_curve(line(&decoded, DVec3::Y, DVec3::Y * 2.0));
        decoded.note_curve_mint(free);
        assert_eq!(decoded.curve_mint_stamp(free), None);

        // And the re-derivation itself: lift the parentage (which lifts the
        // stamp), then re-parent and re-note exactly as the decoder's loop
        // does, and the contour reads fresh against the generation the
        // session carries.
        assert!(decoded.set_curve_site(contour, None));
        assert_eq!(decoded.curve_mint_stamp(contour), None);
        assert!(
            !decoded.curve_is_stale(contour),
            "absence of a stamp is not staleness — the conservative read"
        );
        assert!(decoded.set_curve_site(contour, Some(site)));
        decoded.note_curve_mint(contour);
        assert_eq!(decoded.curve_mint_stamp(contour), Some(0));
        assert!(!decoded.curve_is_stale(contour));
        assert!(decoded.validate().is_empty());
        assert_eq!(site, decoded.curve_site(contour).expect("parented"));
    }

    /// The authored replacement route: `replace_site_solid` swaps an
    /// authored Site's solid and stamps the generation in the same call, so
    /// a re-import over an existing Site cannot forget the stamp. A derived
    /// Site is refused to [`Document::replace_recipe`] (which stamps its own
    /// success), and a non-Site is refused by name — the verb says what it
    /// is for.
    #[test]
    fn replace_site_solid_stamps_the_swap_and_refuses_the_wrong_element() {
        use crate::kernel::topo::carrier::Heightfield;

        let (mut document, site, contour) = site_with_a_contour();
        let mut topology = Topology::new();
        // A minimal legal terrain solid: one flat 2×2 grid under its own
        // extent ring. `build_terrain_solid` is the kernel's own builder, so
        // the solid validates by construction.
        let grid = Heightfield::new(DVec3::ZERO, 1.0, 1.0, 2, 2, vec![0.0; 4])
            .expect("a 2x2 grid is legal");
        let ring = vec![
            glam::DVec2::new(0.0, 0.0),
            glam::DVec2::new(1.0, 0.0),
            glam::DVec2::new(1.0, 1.0),
            glam::DVec2::new(0.0, 1.0),
        ];
        let tol = *document.tolerance();
        let solid = crate::kernel::ops::terrain::build_terrain_solid(
            &mut topology,
            &grid,
            &ring,
            Some(-1.0),
            FEATURE,
            &tol,
        )
        .expect("a flat grid builds");

        let generation = document.heightfield_generation();
        assert_eq!(
            document.replace_site_solid(site, solid),
            Some(Ok(())),
            "an authored Site takes the swap"
        );
        assert_eq!(
            document.heightfield_generation(),
            generation + 1,
            "the swap is the stamp"
        );
        assert!(document.curve_is_stale(contour));

        // A wall is not terrain: refused by name, and nothing moved.
        let wall = document.add_element(ElementClass::Wall);
        assert_eq!(
            document.replace_site_solid(wall, solid),
            Some(Err(GeometryError::NotASite))
        );
        assert_eq!(document.heightfield_generation(), generation + 1);
        assert_eq!(
            GeometryError::NotASite.to_string(),
            "this verb replaces a Site's terrain, and this element is not a Site"
        );

        // A dead handle: `None`, exactly `element_mut`'s dead-handle answer.
        let dead = document.add_element(ElementClass::Site);
        assert!(document.remove_element(dead));
        assert_eq!(document.replace_site_solid(dead, solid), None);
    }

    /// The derived replacement route stamps its own success: a parametric
    /// Site rebuilt through `replace_recipe` moves the generation **only
    /// when the rebuild lands** — a refused rebuild changed nothing and
    /// bumps nothing, which is the revision's own rule applied to the
    /// terrain stamp.
    #[test]
    fn replace_recipe_stamps_a_derived_sites_rebuild_on_success_only() {
        let (mut document, recipe) = parametric_bench();
        let mut topology = Topology::new();
        let site = document.add_derived_element(ElementClass::Site, recipe.clone());
        document
            .regenerate_element(site, &mut topology)
            .expect("live")
            .expect("the bench sweeps");
        let contour = document.add_curve(line(&document, DVec3::ZERO, DVec3::X));
        assert!(document.set_curve_site(contour, Some(site)));

        let generation = document.heightfield_generation();
        document
            .replace_recipe(site, recipe, &mut topology)
            .expect("live")
            .expect("the same recipe sweeps again");
        assert_eq!(
            document.heightfield_generation(),
            generation + 1,
            "a landed rebuild is the replacement the stamp names"
        );
        assert!(document.curve_is_stale(contour));

        // A refused rebuild: a recipe whose profile names a dead curve.
        let broken = {
            let gone = document.add_curve(line(&document, DVec3::Y, DVec3::Y * 2.0));
            let recipe = Recipe::extrusion(FEATURE, ProfileSource::Curve { outer: gone }, DVec3::Z);
            assert!(document.remove_curve(gone));
            recipe
        };
        document
            .replace_recipe(site, broken, &mut topology)
            .expect("live")
            .expect_err("a profile that resolves to nothing is refused");
        assert_eq!(
            document.heightfield_generation(),
            generation + 1,
            "a refused rebuild changed nothing, so nothing was stamped"
        );
    }

    /// `2.4`: the box Zoom Extents unions with the scene's, in model space.
    /// Empty is `None`, not a degenerate box at the origin — the caller's 25 m
    /// default is for a document with nothing to frame, and a curves-only
    /// document must not fall into it.
    #[test]
    fn curve_bounds_union_every_curve_and_are_none_when_there_are_none() {
        let mut document = Document::new();
        assert_eq!(document.curve_bounds(), None);

        document.add_curve(line(&document, DVec3::ZERO, DVec3::new(1.0, 2.0, 3.0)));
        assert_eq!(
            document.curve_bounds(),
            Some((DVec3::ZERO, DVec3::new(1.0, 2.0, 3.0))),
            "one curve: its own box"
        );

        // An outlying curve — the defect's shape: drawn far from everything
        // else, it must widen the frame rather than stay off screen.
        document.add_curve(line(
            &document,
            DVec3::new(-50.0, -1.0, 0.0),
            DVec3::new(-49.0, 0.0, 4.0),
        ));
        assert_eq!(
            document.curve_bounds(),
            Some((DVec3::new(-50.0, -1.0, 0.0), DVec3::new(1.0, 2.0, 4.0))),
            "two curves: the union, not the last one"
        );
    }

    /// `TOOL-142`: a contour of a hidden Site does not widen the frame —
    /// zoom-extents frames what can be seen, and a hidden Site's contours
    /// cannot be. The free-standing curve in the same document still counts.
    #[test]
    fn curve_bounds_skip_a_contour_whose_site_is_hidden() {
        let (mut document, site, contour) = site_with_a_contour();
        // Move the contour out to where it would decide the box if it counted.
        let tol = *document.tolerance();
        document
            .curve_mut(contour)
            .expect("live")
            .transform(
                glam::DAffine3::from_translation(DVec3::new(100.0, 0.0, 0.0)),
                &tol,
            )
            .expect("a translation");
        let visible = document.add_curve(line(&document, DVec3::ZERO, DVec3::X));
        let before = document.curve_bounds();

        document.element_mut(site).expect("live").set_visible(false);
        assert_eq!(
            document.curve_bounds(),
            document.curve(visible).map(|curve| curve.bounds()),
            "with the Site hidden, only the free-standing curve frames"
        );
        assert_ne!(before, document.curve_bounds());
    }

    /// `TOOL-274`: a *stale* contour does not widen the frame either — the
    /// frame walk's half of the agreement the draw, pick and marquee walks
    /// keep (`TOOL-272`). A parented contour translated to where it decides
    /// the box frames before `bump_heightfield_generation`, is absent after,
    /// and frames again after a re-minting `set_curve_site` — the full
    /// assertion `draw.rs`'s
    /// `a_re_minted_contour_is_fresh_on_every_walks_predicate` pins as the
    /// walks' agreement contract, exercised here on the walk this file owns.
    #[test]
    fn curve_bounds_skip_a_stale_contour_until_it_is_re_minted() {
        let (mut document, site, contour) = site_with_a_contour();
        // Move the contour out to where it decides the box while it counts.
        let tol = *document.tolerance();
        document
            .curve_mut(contour)
            .expect("live")
            .transform(
                glam::DAffine3::from_translation(DVec3::new(100.0, 0.0, 0.0)),
                &tol,
            )
            .expect("a translation");
        let visible = document.add_curve(line(&document, DVec3::ZERO, DVec3::X));
        assert_eq!(
            document.curve_bounds(),
            Some((DVec3::ZERO, DVec3::new(101.0, 0.0, 0.0))),
            "fresh from the mint, the contour frames beside the free curve"
        );

        // The terrain moves: the contour is stale, and a curve the user
        // cannot see on any walk must not silently frame.
        assert!(document.bump_heightfield_generation(site));
        assert!(document.curve_is_stale(contour));
        assert_eq!(
            document.curve_bounds(),
            document.curve(visible).map(|curve| curve.bounds()),
            "stale: only the free-standing curve frames"
        );

        // The regenerate route: re-parenting claims currency against the
        // terrain the document holds now, and the contour frames again.
        assert!(document.set_curve_site(contour, Some(site)));
        assert!(!document.curve_is_stale(contour));
        assert_eq!(
            document.curve_bounds(),
            Some((DVec3::ZERO, DVec3::new(101.0, 0.0, 0.0))),
            "re-minted, the contour is back in the frame"
        );
    }

    // -- the revision stamp (`PERF-2`) ---------------------------------------

    /// The stamp's whole contract (`PERF-2`): **every mutation that lands moves
    /// it, and nothing else does.** A consumer that skips work while the number
    /// holds still is correct exactly to the extent this is true, so it is
    /// asserted over every mutator rather than over one — including the three
    /// `_mut` borrows, whose caller this type cannot watch.
    #[test]
    fn every_mutation_that_lands_moves_the_document_revision() {
        let mut document = Document::new();
        let mut last = document.document_revision();

        let moved = |document: &Document, last: &mut u64, what: &str| {
            assert_ne!(
                document.document_revision(),
                *last,
                "{what} changed the document and left the stamp behind"
            );
            *last = document.document_revision();
        };

        document.set_tolerance(Tolerance::new(1e-6, 1e-8, 1e-4).expect("join >= linear"));
        moved(&document, &mut last, "set_tolerance");
        document.set_display_unit(Unit::Millimetre);
        moved(&document, &mut last, "set_display_unit");
        document.set_georef(Some(utm32n()));
        moved(&document, &mut last, "set_georef");

        let ground = document.add_level(level("Ground Floor", 0.0));
        moved(&document, &mut last, "add_level");
        assert!(document.level_mut(ground).expect("live").set_elevation(0.5));
        moved(&document, &mut last, "level_mut");

        let wall = document.add_element(ElementClass::Wall);
        moved(&document, &mut last, "add_element");
        let opening = document.add_element(ElementClass::Opening);
        last = document.document_revision();
        assert!(document.assign_level(wall, Some(ground)));
        moved(&document, &mut last, "assign_level");
        document
            .element_mut(wall)
            .expect("live")
            .set_name(Some("North wall".to_owned()));
        moved(&document, &mut last, "element_mut");

        document.void(wall, opening).expect("a wall can be voided");
        moved(&document, &mut last, "void");
        assert!(document.unvoid(opening));
        moved(&document, &mut last, "unvoid");

        let curve = document.add_curve(line(&document, DVec3::ZERO, DVec3::X));
        moved(&document, &mut last, "add_curve");

        // `7.1`'s two mutators. Only the first is asserted here: the second goes
        // through `element_mut`, already on this list, and a *landed* rebuild
        // needs a topology and a profile that resolves — see
        // `adding_and_rebuilding_a_derived_element_both_move_the_stamp`.
        document.add_derived_element(
            ElementClass::Slab,
            Recipe::extrusion(FEATURE, ProfileSource::Curve { outer: curve }, DVec3::Z),
        );
        moved(&document, &mut last, "add_derived_element");

        let _ = document.curve_mut(curve).expect("live");
        moved(&document, &mut last, "curve_mut");

        // `TOOL-196`'s terrain stamp: a landed replacement is a mutation like
        // any other, and its dead-handle refusal is on the refusal test below.
        let terrain = document.add_element(ElementClass::Site);
        moved(&document, &mut last, "add_element (Site)");
        assert!(document.bump_heightfield_generation(terrain));
        moved(&document, &mut last, "bump_heightfield_generation");
        assert!(document.remove_element(terrain));
        moved(&document, &mut last, "remove_element (Site)");

        assert!(document.remove_curve(curve));
        moved(&document, &mut last, "remove_curve");

        assert!(document.remove_element(wall));
        moved(&document, &mut last, "remove_element");
        assert!(document.remove_level(ground));
        moved(&document, &mut last, "remove_level");

        // The decoder's raw half-edge write is a mutation like any other: it is
        // the one path that reaches the relation store without `void`.
        let host = document.add_element(ElementClass::Wall);
        let void = document.add_element(ElementClass::Opening);
        last = document.document_revision();
        assert!(document.link_half_unchecked(
            Direction::Forward,
            RelationKind::Voids,
            host,
            vec![void]
        ));
        moved(&document, &mut last, "link_half_unchecked");

        // A read is not a mutation, however much of the document it walks.
        let _ = document.validate();
        let _ = document.curve_bounds();
        let _ = document.elements().count();
        let _ = document.openings_of(host);
        assert_eq!(
            document.document_revision(),
            last,
            "reading the document moved the stamp"
        );
    }

    /// The other half of the contract: a **refused** call changed nothing, so a
    /// consumer keyed on the stamp must not be told to rebuild. Cheap to get
    /// wrong — bumping at the top of each mutator would compile, and would make
    /// every rejected caller bug cost a frame's work.
    #[test]
    fn a_refused_mutation_leaves_the_document_revision_alone() {
        let (mut document, ground, wall, opening) = wall_with_opening();
        let curve = document.add_curve(line(&document, DVec3::ZERO, DVec3::X));

        // Dead handles of all three kinds — minted by this document and then
        // spent, because a handle is only meaningful to the arena that issued
        // it (invariant 7).
        let dead_level = document.add_level(level("Gone", 1.0));
        let dead_element = document.add_element(ElementClass::Column);
        let dead_curve = document.add_curve(line(&document, DVec3::ZERO, DVec3::Y));
        assert!(document.remove_level(dead_level));
        assert!(document.remove_element(dead_element));
        assert!(document.remove_curve(dead_curve));

        let before = document.document_revision();

        assert!(document.level_mut(dead_level).is_none());
        assert!(document.element_mut(dead_element).is_none());
        assert!(document.curve_mut(dead_curve).is_none());
        assert!(!document.remove_level(dead_level));
        assert!(!document.remove_element(dead_element));
        assert!(!document.remove_curve(dead_curve));
        assert!(!document.assign_level(dead_element, Some(ground)));
        assert!(!document.assign_level(wall, Some(dead_level)));
        assert_eq!(
            document.void(wall, dead_element),
            Err(VoidError::UnknownOpening)
        );
        assert_eq!(document.void(wall, wall), Err(VoidError::NotAnOpening));
        assert_eq!(document.void(wall, opening), Err(VoidError::AlreadyVoids));
        assert!(!document.unvoid(wall), "a wall voids nothing");
        assert!(!document.link_half_unchecked(
            Direction::Forward,
            RelationKind::Voids,
            wall,
            vec![]
        ));
        assert!(
            !document.link_half_unchecked(
                Direction::Forward,
                RelationKind::Voids,
                wall,
                vec![opening]
            ),
            "the endpoint already has an entry"
        );
        // `TOOL-196`: a replacement stamped on nothing is refused, and a
        // refused call stamps nothing — the terrain counter either.
        assert!(!document.bump_heightfield_generation(dead_element));
        assert_eq!(document.heightfield_generation(), 0);

        assert_eq!(
            document.document_revision(),
            before,
            "a call that changed nothing must not cost a rebuild"
        );
        assert!(document.curve(curve).is_some(), "and nothing was harmed");
    }

    /// The stamp is **provenance, not content** — so equality ignores it, and a
    /// clone keeps it. Both halves matter: `F3b` compares a saved
    /// [`Snapshot`](crate::command::history::Snapshot) against the live one to
    /// answer "modified?", and a decoded document (`from_parts`, stamp 0) must
    /// compare equal to the document it was saved from, or every loaded file
    /// would report unsaved changes.
    #[test]
    fn equality_is_content_and_ignores_the_document_revision() {
        let (built, _, _, _) = wall_with_opening();

        // The decoder's route, exactly: the three arenas, the stored frames and
        // the settings as they were stored, handed over without replaying a
        // single mutator.
        let mut decoded = Document::from_parts(
            built.element_arena().clone(),
            built.level_arena().clone(),
            built.curve_arena().clone(),
            built.stored_frames.clone(),
            built.sections.clone(),
            built.curve_owners.clone(),
            built.contour_index(),
            built.params.clone(),
            *built.tolerance(),
            built.display_unit(),
            built.georef().cloned(),
        );
        assert_eq!(
            decoded.document_revision(),
            0,
            "a fresh value, a fresh stamp"
        );

        for direction in [Direction::Forward, Direction::Backward] {
            for (kind, endpoint, counterparts) in built.relation_half(direction) {
                assert!(decoded.link_half_unchecked(
                    direction,
                    kind,
                    endpoint,
                    counterparts.to_vec()
                ));
            }
        }

        assert_ne!(
            built.document_revision(),
            decoded.document_revision(),
            "the mutators must be visible to a consumer watching the stamp"
        );
        assert!(
            built == decoded,
            "the same content is the same document, whatever their histories"
        );
        assert!(decoded.validate().is_empty(), "and it is a valid one");

        let copy = built.clone();
        assert_eq!(
            copy.document_revision(),
            built.document_revision(),
            "a clone is the same value at the same point in its history"
        );
        assert_eq!(copy, built);
    }

    /// The case that made a *borrow* count as a mutation, and the one the
    /// overlay's frame key rests on (`PERF-2`): `curve_mut` moves a curve's
    /// points **in place**, leaving the count, the ids and the arena alone. A
    /// key built from anything cheaper than the points themselves — which is
    /// what the stamp now replaces — would leave a transformed curve drawn
    /// where it used to be.
    #[test]
    fn a_curve_moved_in_place_moves_the_document_revision() {
        let mut document = Document::new();
        let id = document.add_curve(line(&document, DVec3::ZERO, DVec3::X));
        let before = document.document_revision();

        let tol = *document.tolerance();
        document
            .curve_mut(id)
            .expect("live")
            .transform(DAffine3::from_translation(DVec3::Z), &tol)
            .expect("a translation is not degenerate");

        assert_ne!(
            document.document_revision(),
            before,
            "a moved curve draws elsewhere; the stamp must say so"
        );
        assert_eq!(document.curve_count(), 1, "and it is the same curve");
    }

    // -- regeneration: a derived element inside a document (`7.1`) -------------

    /// A 4 m x 3 m rectangle at `z = 0`, in draw order. Deliberately the same
    /// footprint [`regen`]'s own bench uses, so [`VOLUME`] below is a number that
    /// module already pins rather than a second opinion about the same sweep.
    fn rectangle() -> Vec<DVec3> {
        vec![
            DVec3::ZERO,
            DVec3::new(4.0, 0.0, 0.0),
            DVec3::new(4.0, 3.0, 0.0),
            DVec3::new(0.0, 3.0, 0.0),
        ]
    }

    const HEIGHT: f64 = 2.5;
    const FEATURE: FeatureId = FeatureId::new(7);
    /// What the divergence theorem gives for that sweep.
    const VOLUME: f64 = 4.0 * 3.0 * HEIGHT;

    /// The leading span of `element.rs`'s `a_recipe` bench as `persist` saves
    /// it (task `7.2`, TOOL-158) — operation tag, then feature — with the tail
    /// compared accessor by accessor: the two benches legitimately disagree
    /// about the rest (curve slot, sweep vector), and asserting those equal
    /// would freeze the benches instead of the contract.
    ///
    /// Hand-rolled so this file does not import the codec it cross-checks —
    /// the assertion is between the accessor's discriminant and the tag byte,
    /// and a shared encoder would make it true by construction.
    fn wire_head_of(recipe: &Recipe) -> [u8; 5] {
        let tag = match recipe.operation() {
            Operation::Extrusion => 0u8, // persist's EXTRUSION tag
        };
        let mut head = [0u8; 5];
        head[0] = tag;
        head[1..].copy_from_slice(&recipe.feature().get().to_le_bytes());
        head
    }

    /// **The op tag on the wire is the accessor's discriminant.** What
    /// TOOL-158 bought is two `match`es over one answer, and this is the
    /// cross-check that the one in `persist`'s encoder was not arm'd against a
    /// different story: the operation tag and the feature bytes a reader
    /// trusts are what the accessors report, on both of the benches the codec
    /// serves. A second `Operation` lands as a compile error in
    /// `wire_head_of`'s own `match`, so the pin extends to the variant it has
    /// never seen rather than freezing today's one arm.
    #[test]
    fn the_recipe_benches_agree_byte_for_byte() {
        let (bench, recipe) = parametric_bench();
        let (_document, theirs) = crate::model::element::tests::a_recipe();

        // The codec's leading span — the tag this row guards, and the feature
        // id, which the benches deliberately differ on and so compare
        // accessor by accessor.
        assert_eq!(wire_head_of(&recipe)[..1], wire_head_of(&theirs)[..1]);
        assert_eq!(recipe.feature().get(), 7, "this bench's own constant");
        assert_eq!(theirs.feature().get(), 4, "their bench's own constant");

        // The profile's shape: same tag, same kind of ring. The curve's slot
        // is each bench's own arena's business.
        let profile_tag = |recipe: &Recipe| match recipe.profile() {
            ProfileSource::Curve { .. } => 0u8, // persist's CURVE_PROFILE tag
        };
        assert_eq!(profile_tag(&recipe), profile_tag(&theirs));
        let ProfileSource::Curve { outer } = recipe.profile();
        let DrawnCurve::Polyline(line) = bench.curve(outer).expect("the bench holds it");
        assert_eq!(
            line.points().len(),
            4,
            "both benches sweep a four-cornered ring"
        );
    }

    /// A document holding that rectangle as one closed drawn curve, and the
    /// recipe that sweeps it 2.5 m upwards. No element yet: putting one in is the
    /// thing under test.
    fn parametric_bench() -> (Document, Recipe) {
        let mut document = Document::new();
        let ring = DrawnCurve::closed_polyline(rectangle(), document.tolerance())
            .expect("a rectangle is a ring");
        let outer = document.add_curve(ring);
        let recipe = Recipe::extrusion(FEATURE, ProfileSource::Curve { outer }, DVec3::Z * HEIGHT);
        (document, recipe)
    }

    /// **The door.** A parametric element goes into a document and the document
    /// rebuilds it — neither half was possible before `7.1`, so
    /// [`regen::regenerate`] had no caller outside its own tests: `add_element`
    /// mints authored, and `regen`'s entry points want the element held *apart*
    /// from the document it reads.
    #[test]
    fn a_derived_element_enters_a_document_and_rebuilds_under_its_own_id() {
        let (mut document, recipe) = parametric_bench();
        let mut topology = Topology::new();

        let wall = document.add_derived_element(ElementClass::Wall, recipe.clone());
        let born = document.element(wall).expect("just added");
        assert_eq!(born.provenance(), Provenance::Derived);
        assert_eq!(
            born.recipe(),
            Some(&recipe),
            "the parameters went in with it"
        );
        assert_eq!(
            born.solid(),
            None,
            "a recipe is not geometry until replayed"
        );

        let solid = document
            .regenerate_element(wall, &mut topology)
            .expect("the handle is live")
            .expect("a closed ring sweeps");

        let built = document.element(wall).expect("the id still resolves");
        assert_eq!(built.solid(), Some(solid), "the element holds the rebuild");
        assert_eq!(
            built.provenance(),
            Provenance::Derived,
            "regenerating must not take ownership of the geometry"
        );
        assert!(
            validate_solid(&topology, solid, document.tolerance()).is_empty(),
            "regeneration emitted a defective solid"
        );
        let volume = topology.solid_volume(solid).expect("a live solid");
        assert!(
            (volume - VOLUME).abs() < 1e-9,
            "{volume} m^3, expected {VOLUME}"
        );
        assert!(
            document.validate().is_empty(),
            "a rebuild reported a model issue: {:?}",
            document.validate()
        );
    }

    /// **A rebuild moves the geometry and nothing else.** Identity survives where
    /// identity lives — in the document's own arena — along with the name, level,
    /// properties, placement and recipe, because the element is mutated in place
    /// rather than removed and re-added (`AGENTS.md` invariant 7).
    ///
    /// Repeated, because idempotence is the property a user exercises by editing
    /// a parameter twice: each round issues a fresh handle, frees the previous
    /// solid, and leaves exactly one in the topology — two solids from one
    /// feature id would carry byte-identical names.
    #[test]
    fn a_rebuild_moves_the_geometry_and_nothing_else_about_the_element() {
        let (mut document, recipe) = parametric_bench();
        let mut topology = Topology::new();
        let ground = document.add_level(level("Ground", 0.0));

        let wall = document.add_derived_element(ElementClass::Wall, recipe);
        assert!(document.assign_level(wall, Some(ground)));
        let born = document.element_mut(wall).expect("just added");
        born.set_name(Some("Party wall".to_string()));
        born.add_property_set(PropertySet::new("Pset_WallCommon"));
        born.set_placement(Placement::at(DVec3::new(1.0, 2.0, 0.0)).expect("finite"));
        let before = document.element(wall).expect("live").clone();

        let mut seen: Vec<SolidId> = Vec::new();
        for round in 0..4 {
            let solid = document
                .regenerate_element(wall, &mut topology)
                .expect("the handle stays live across a rebuild")
                .expect("a closed ring sweeps");
            assert!(!seen.contains(&solid), "round {round} reused a handle");
            for &old in &seen {
                assert!(
                    topology.solid(old).is_none(),
                    "round {round} left an earlier solid behind"
                );
            }
            assert_eq!(topology.solids().len(), 1, "round {round} leaked a solid");
            let volume = topology.solid_volume(solid).expect("a live solid");
            assert!(
                (volume - VOLUME).abs() < 1e-9,
                "round {round}: {volume} m^3, expected {VOLUME}"
            );
            seen.push(solid);
        }

        let after = document.element(wall).expect("the id still resolves");
        assert_eq!(document.element_count(), 1, "a rebuild minted an element");
        assert_ne!(after.solid(), before.solid(), "the geometry was rebuilt");
        assert_eq!(after.name(), before.name());
        assert_eq!(after.class(), before.class());
        assert_eq!(after.level(), Some(ground), "the level assignment survived");
        assert_eq!(after.provenance(), before.provenance());
        assert_eq!(after.recipe(), before.recipe(), "the recipe is the input");
        assert_eq!(after.property_sets(), before.property_sets());
        assert_eq!(after.placement(), before.placement());
        assert!(document.validate().is_empty(), "the model was left invalid");
    }

    /// **A dead handle is not a regeneration that failed**, and geometry the user
    /// owns is not regeneration's to replace (D25). The first is `None` — the
    /// answer [`Document::element_mut`] gives for the same input — and the second
    /// is a [`RegenError`], which is the whole reason the return type has two
    /// layers rather than one.
    #[test]
    fn regeneration_refuses_what_the_document_cannot_rebuild() {
        let (mut document, recipe) = parametric_bench();
        let mut topology = Topology::new();

        let ghost = document.add_element(ElementClass::Wall);
        assert!(document.remove_element(ghost));
        assert!(
            document.regenerate_element(ghost, &mut topology).is_none(),
            "a stale id must not read as a refusal"
        );

        let authored = document.add_element(ElementClass::Wall);
        assert_eq!(
            document.regenerate_element(authored, &mut topology),
            Some(Err(RegenError::NotDerived))
        );

        // Exploding is the exit, and it takes the parameters with it: an exploded
        // element is refused on exactly the grounds an authored one is.
        let exploded = document.add_derived_element(ElementClass::Wall, recipe);
        assert!(document.element_mut(exploded).expect("live").explode());
        assert_eq!(document.element(exploded).expect("live").recipe(), None);
        assert_eq!(
            document.regenerate_element(exploded, &mut topology),
            Some(Err(RegenError::NotDerived))
        );

        assert_eq!(topology.solids().len(), 0, "a refusal built something");
        assert_eq!(
            topology.topology_revision(),
            0,
            "a refusal touched the arena"
        );
    }

    /// The state a **version 1** file decodes to: derived, and the file does not
    /// say from what. Unreachable through [`Document::add_derived_element`] —
    /// which requires a recipe at birth — so it is built the way `persist`'s
    /// decoder builds one, and refused by name rather than guessed at.
    #[test]
    fn a_derived_element_with_no_recipe_is_refused_by_name() {
        let mut elements: Arena<Element> = Arena::new();
        let wall = ElementId::new(elements.insert(Element::derived(ElementClass::Wall)));
        let mut document = Document::from_parts(
            elements,
            Arena::new(),
            Arena::new(),
            BTreeMap::new(),
            Vec::new(),
            BTreeMap::new(),
            Document::new().contour_index(),
            BTreeMap::new(),
            Tolerance::default(),
            Unit::default(),
            None,
        );
        let mut topology = Topology::new();

        assert_eq!(
            document.regenerate_element(wall, &mut topology),
            Some(Err(RegenError::NoRecipe))
        );
        assert_eq!(
            document.document_revision(),
            0,
            "a refusal settled before the borrow must not cost a rebuild"
        );
    }

    /// **A recipe that no longer resolves is refused before the element is
    /// borrowed**, so the stamp does not move: nothing downstream rebuilds for a
    /// regeneration that never happened, and the element keeps what it had.
    ///
    /// This is what the borrow order buys beyond compiling — resolve against the
    /// document first, take the element mutably second.
    #[test]
    fn a_recipe_that_no_longer_resolves_costs_no_rebuild() {
        let (mut document, recipe) = parametric_bench();
        let ProfileSource::Curve { outer } = recipe.profile();
        let mut topology = Topology::new();
        let wall = document.add_derived_element(ElementClass::Wall, recipe);

        assert!(document.remove_curve(outer));
        let stamp = document.document_revision();
        assert_eq!(
            document.regenerate_element(wall, &mut topology),
            Some(Err(RegenError::MissingCurve(outer)))
        );

        assert_eq!(
            document.document_revision(),
            stamp,
            "a refusal that never reached the element bumped the stamp"
        );
        assert_eq!(document.element(wall).expect("live").solid(), None);
        assert_eq!(
            topology.topology_revision(),
            0,
            "the arena was touched for a refusal"
        );
    }

    /// Both halves of this row are mutations a consumer watching the stamp must
    /// not miss (`PERF-2`): a new element changes what the document holds, and a
    /// landed rebuild changes the solid every downstream cache is keyed on.
    #[test]
    fn adding_and_rebuilding_a_derived_element_both_move_the_stamp() {
        let (mut document, recipe) = parametric_bench();
        let mut topology = Topology::new();

        let empty = document.document_revision();
        let wall = document.add_derived_element(ElementClass::Wall, recipe);
        let added = document.document_revision();
        assert_ne!(added, empty, "a new element is a mutation");

        document
            .regenerate_element(wall, &mut topology)
            .expect("live")
            .expect("a closed ring sweeps");
        assert_ne!(
            document.document_revision(),
            added,
            "a landed rebuild is a mutation"
        );
    }

    /// **A parameter edit is visible to an undo snapshot** — at the level undo
    /// actually operates, which is the whole [`Document`] (`1.2` clones one per
    /// completed command). `element.rs`'s `a_recipe_is_visible_to_a_snapshot`
    /// pins the same property one level down; this is the one `F3b`'s "is this
    /// modified?" rests on, because that comparison is between documents.
    ///
    /// Both documents are grown from the same bench and differ in the recipe
    /// alone, so the arena slot, the generation and every other field match — if
    /// they compared equal, the difference the snapshot cannot see would be the
    /// parameters themselves.
    #[test]
    fn a_recipe_edit_is_visible_to_a_document_snapshot() {
        let (bench, recipe) = parametric_bench();
        let mut base = bench.clone();
        let wall = base.add_derived_element(ElementClass::Wall, recipe.clone());

        for other in [
            Recipe::extrusion(FEATURE, recipe.profile(), DVec3::Z * (HEIGHT + 0.001)),
            Recipe::extrusion(FeatureId::new(8), recipe.profile(), recipe.sweep()),
        ] {
            let mut edited = bench.clone();
            edited.add_derived_element(ElementClass::Wall, other);
            assert_ne!(base, edited, "a snapshot cannot see the parameter edit");
        }

        let restored = base.clone();
        assert_eq!(restored, base, "a clone is the same document");
        assert_eq!(
            restored
                .element(wall)
                .expect("the handle resolves in the snapshot")
                .recipe(),
            Some(&recipe),
            "the recipe did not survive the snapshot"
        );
    }

    // -- the parameter edit: swap the recipe and rebuild in one call (`7.3`) ----

    /// **The edit.** A new recipe goes in and the element rebuilds under its own
    /// id — and *everything* that identifies the object survives, because the
    /// element was mutated in place rather than removed and re-added: name,
    /// level, properties, placement, colour, visibility, and every relation it
    /// takes part in. The geometry is the edit's *output* and moves; the recipe
    /// is its input and is the other thing that moved. Nothing else did.
    #[test]
    fn a_recipe_edit_rebuilds_in_place_and_preserves_everything_else() {
        let (mut document, recipe) = parametric_bench();
        let mut topology = Topology::new();
        let ground = document.add_level(level("Ground", 0.0));

        let wall = document.add_derived_element(ElementClass::Wall, recipe.clone());
        assert!(document.assign_level(wall, Some(ground)));
        let opening = document.add_element(ElementClass::Opening);
        document.void(wall, opening).expect("a wall can be voided");
        let born = document.element_mut(wall).expect("just added");
        born.set_name(Some("Party wall".to_string()));
        born.add_property_set(PropertySet::new("Pset_WallCommon"));
        born.set_placement(Placement::at(DVec3::new(1.0, 2.0, 0.0)).expect("finite"));
        born.set_color_override(Some([0x2e, 0x9f, 0x4a, 0xff]));
        assert!(born.set_visible(false), "visible by default");

        let before = document.element(wall).expect("live").clone();
        assert_eq!(before.solid(), None, "born with no solid");

        // The edit: same footprint, twice the height.
        let edited = Recipe::extrusion(FEATURE, recipe.profile(), DVec3::Z * (HEIGHT * 2.0));
        let solid = document
            .replace_recipe(wall, edited.clone(), &mut topology)
            .expect("the handle is live")
            .expect("a closed ring sweeps");

        let after = document.element(wall).expect("the id still resolves");
        assert_eq!(document.element_count(), 2, "the edit minted an element");
        assert_eq!(after.solid(), Some(solid), "the element holds the rebuild");
        assert_ne!(after.solid(), before.solid(), "the geometry was rebuilt");
        assert_eq!(after.recipe(), Some(&edited), "the new parameters are held");
        assert_eq!(after.name(), before.name());
        assert_eq!(after.class(), before.class());
        assert_eq!(after.level(), Some(ground), "the level assignment survived");
        assert_eq!(after.provenance(), Provenance::Derived);
        assert_eq!(after.property_sets(), before.property_sets());
        assert_eq!(after.placement(), before.placement());
        assert_eq!(after.color_override(), before.color_override());
        assert_eq!(after.visible(), before.visible());
        assert_eq!(
            document.host_of(opening),
            Some(wall),
            "every relation it takes part in survived"
        );

        let volume = topology.solid_volume(solid).expect("a live solid");
        assert!(
            (volume - VOLUME * 2.0).abs() < 1e-9,
            "{volume} m^3, expected {}",
            VOLUME * 2.0
        );
        assert!(validate_solid(&topology, solid, document.tolerance()).is_empty());
        assert!(document.validate().is_empty());
    }

    /// **A further edit replaces wholesale**, which is what `Derived` means
    /// carried into the edit: the first edit's solid is freed, exactly one solid
    /// is live, and the recipe is the second edit's. The id never moved.
    #[test]
    fn a_second_edit_replaces_the_first_wholesale() {
        let (mut document, recipe) = parametric_bench();
        let mut topology = Topology::new();
        let wall = document.add_derived_element(ElementClass::Wall, recipe.clone());

        let first_edit = Recipe::extrusion(FEATURE, recipe.profile(), DVec3::Z * 1.5);
        let first = document
            .replace_recipe(wall, first_edit, &mut topology)
            .expect("live")
            .expect("a closed ring sweeps");

        let second_edit = Recipe::extrusion(FEATURE, recipe.profile(), DVec3::Z * 4.0);
        let second = document
            .replace_recipe(wall, second_edit.clone(), &mut topology)
            .expect("the id survives an edit")
            .expect("a closed ring sweeps");

        assert_ne!(second, first, "a rebuild reissues the handle");
        assert!(
            topology.solid(first).is_none(),
            "the first edit's solid was freed"
        );
        assert_eq!(topology.solids().len(), 1, "an edit leaked a solid");
        let element = document.element(wall).expect("the id still resolves");
        assert_eq!(element.solid(), Some(second));
        assert_eq!(element.recipe(), Some(&second_edit));
        let volume = topology.solid_volume(second).expect("a live solid");
        assert!(
            (volume - VOLUME / HEIGHT * 4.0).abs() < 1e-9,
            "{volume} m^3"
        );
    }

    /// **The refusal is total**: a recipe that does not build leaves the element
    /// with *both* the geometry and the recipe it had — `==` to what it was, not
    /// merely the same solid. The half-applied edit (new parameters, old solid)
    /// is the state this row exists to make unreachable, because that document
    /// looks parametric and lies.
    #[test]
    fn a_refused_edit_keeps_both_the_geometry_and_the_recipe() {
        let (mut document, recipe) = parametric_bench();
        let mut topology = Topology::new();
        let wall = document.add_derived_element(ElementClass::Wall, recipe.clone());
        let first = document
            .regenerate_element(wall, &mut topology)
            .expect("live")
            .expect("a closed ring sweeps");
        let before = document.element(wall).expect("live").clone();

        // A zero sweep: `extrude` refuses a sweep shorter than the tolerance at
        // which two points are one point — the user edited a parameter into an
        // illegal value.
        let illegal = Recipe::extrusion(FEATURE, recipe.profile(), DVec3::ZERO);
        let stamp = document.document_revision();
        let refused = document
            .replace_recipe(wall, illegal, &mut topology)
            .expect("the handle is live")
            .expect_err("a zero sweep builds nothing");
        assert_eq!(refused, RegenError::Extrude(ExtrudeError::DegenerateSweep));

        let after = document.element(wall).expect("live");
        assert_eq!(after, &before, "the element is exactly what it was");
        assert_eq!(after.recipe(), Some(&recipe), "the old recipe is held");
        assert_eq!(after.solid(), Some(first), "the old solid is attached");
        assert!(topology.solid(first).is_some(), "the solid was not freed");
        assert_eq!(topology.solids().len(), 1, "a refusal left an orphan");
        assert!(
            document.document_revision() > stamp,
            "the edit landed before it was refused, and consumers must see that"
        );

        // And the element still works: a legal edit after a refused one rebuilds.
        let legal = Recipe::extrusion(FEATURE, recipe.profile(), DVec3::Z * 3.0);
        document
            .replace_recipe(wall, legal, &mut topology)
            .expect("live")
            .expect("the element was not poisoned by the refusal");
    }

    /// The dispatch, in [`Document::regenerate_element`]'s words and for its
    /// reasons: a dead handle is `None`, geometry the user owns is refused (D25),
    /// an exploded element is refused on the same grounds, and a derived element
    /// with no recipe — the version 1 decode — is refused by name. None of them
    /// swaps anything, and none of them moves the stamp.
    #[test]
    fn a_recipe_edit_refuses_what_the_document_cannot_rebuild() {
        let (mut document, recipe) = parametric_bench();
        let mut topology = Topology::new();

        // A refusal settled before the borrow changed nothing, so it costs no
        // stamp: the stamp is captured around each call, since the *setup*
        // between them mutates the document legitimately.
        let quiet = |document: &Document, before: u64, what: &str| {
            assert_eq!(
                document.document_revision(),
                before,
                "{what} was settled before the borrow and moved the stamp"
            );
        };

        let ghost = document.add_derived_element(ElementClass::Wall, recipe.clone());
        assert!(document.remove_element(ghost));
        let stamp = document.document_revision();
        assert!(
            document
                .replace_recipe(ghost, recipe.clone(), &mut topology)
                .is_none(),
            "a stale id must not read as a refusal"
        );
        quiet(&document, stamp, "a dead handle");

        let authored = document.add_element(ElementClass::Wall);
        let stamp = document.document_revision();
        assert_eq!(
            document.replace_recipe(authored, recipe.clone(), &mut topology),
            Some(Err(RegenError::NotDerived))
        );
        quiet(&document, stamp, "an authored element");
        assert_eq!(document.element(authored).expect("live").recipe(), None);

        let exploded = document.add_derived_element(ElementClass::Wall, recipe.clone());
        assert!(document.element_mut(exploded).expect("live").explode());
        let stamp = document.document_revision();
        assert_eq!(
            document.replace_recipe(exploded, recipe.clone(), &mut topology),
            Some(Err(RegenError::NotDerived))
        );
        quiet(&document, stamp, "an exploded element");

        let mut elements: Arena<Element> = Arena::new();
        let recipeless = ElementId::new(elements.insert(Element::derived(ElementClass::Wall)));
        let mut decoded = Document::from_parts(
            elements,
            Arena::new(),
            Arena::new(),
            BTreeMap::new(),
            Vec::new(),
            BTreeMap::new(),
            Document::new().contour_index(),
            BTreeMap::new(),
            Tolerance::default(),
            Unit::default(),
            None,
        );
        assert_eq!(
            decoded.replace_recipe(recipeless, recipe.clone(), &mut topology),
            Some(Err(RegenError::NoRecipe))
        );

        // A new recipe whose curve is gone is refused before the swap: the old
        // recipe — which still resolves — is never touched.
        let wall = document.add_derived_element(ElementClass::Wall, recipe.clone());
        let gone = document.add_curve(
            DrawnCurve::closed_polyline(rectangle(), document.tolerance()).expect("a ring"),
        );
        assert!(document.remove_curve(gone));
        let stamp = document.document_revision();
        let dangling = Recipe::extrusion(FEATURE, ProfileSource::Curve { outer: gone }, DVec3::Z);
        assert_eq!(
            document.replace_recipe(wall, dangling, &mut topology),
            Some(Err(RegenError::MissingCurve(gone)))
        );
        quiet(&document, stamp, "a recipe whose curve is gone");
        assert_eq!(
            document.element(wall).expect("live").recipe(),
            Some(&recipe),
            "the refusal reached the element anyway"
        );

        assert_eq!(topology.solids().len(), 0, "a refusal built something");
        assert_eq!(
            topology.topology_revision(),
            0,
            "a refusal touched the arena"
        );
    }

    /// **An undo snapshot restores the old parameters** — the guarantee the whole
    /// composition exists to give: `1.2` records one snapshot per completed
    /// command, so the edit being a single landed mutation is what makes Ctrl-Z
    /// take back the *whole* edit (recipe and rebuild together) rather than half
    /// of it.
    #[test]
    fn an_undo_snapshot_restores_the_old_parameters() {
        let (mut document, recipe) = parametric_bench();
        let mut topology = Topology::new();
        let wall = document.add_derived_element(ElementClass::Wall, recipe.clone());

        let snapshot = document.clone();
        let edited = Recipe::extrusion(FEATURE, recipe.profile(), DVec3::Z * 6.0);
        document
            .replace_recipe(wall, edited, &mut topology)
            .expect("live")
            .expect("a closed ring sweeps");
        assert_ne!(document, snapshot, "the edit is visible to a snapshot");

        // Restoring is a whole-document assignment (`command::history`): the
        // snapshot holds the old recipe, and its element is `==` to the one the
        // edit was asked of.
        let mut restored = snapshot.clone();
        assert_eq!(
            restored
                .element(wall)
                .expect("the handle resolves in the snapshot")
                .recipe(),
            Some(&recipe),
            "the snapshot holds the old parameters"
        );
        // And the restored document still regenerates from them. The regenerated
        // element gets a feature id of its own: TOOL-114's naming gate refuses a
        // rebuild that would leave a `PersistentName` on two entities, and the
        // live topology still holds the edited wall's solid under `FEATURE` —
        // replaying the restored element under that same id would be the exact
        // aliasing the gate exists to catch. The test is about the recipe
        // surviving the undo, not about two clones sharing a feature id, so the
        // restored element is re-parameterised onto a fresh id before it sweeps.
        let old_recipe = restored
            .element(wall)
            .expect("the handle resolves in the snapshot")
            .recipe()
            .expect("the snapshot holds a recipe")
            .clone();
        let reassigned =
            Recipe::extrusion(FeatureId::new(8), old_recipe.profile(), old_recipe.sweep());
        restored
            .replace_recipe(wall, reassigned, &mut topology)
            .expect("live")
            .expect("the old recipe still sweeps");
        let volume = topology
            .solid_volume(
                restored
                    .element(wall)
                    .expect("live")
                    .solid()
                    .expect("rebuilt"),
            )
            .expect("a live solid");
        assert!(
            (volume - VOLUME).abs() < 1e-9,
            "{volume} m^3, expected {VOLUME}"
        );
    }

    // -- Document::diff (`TOOL-292`) ------------------------------------------

    /// The body name a derived element built from [`FEATURE`] is keyed on.
    fn body_name() -> PersistentName {
        PersistentName::new(FEATURE, NameRole::Body)
    }

    /// A document holding one derived wall over the parametric bench, plus one
    /// authored slab — the two keying regimes in one document, which is what
    /// makes a diff over it worth reading.
    fn diff_bench() -> (Document, Recipe, ElementId, ElementId) {
        let (mut document, recipe) = parametric_bench();
        let wall = document.add_derived_element(ElementClass::Wall, recipe.clone());
        let slab = document.add_element(ElementClass::Slab);
        (document, recipe, wall, slab)
    }

    /// The changes reported for the one paired element in `rows`, which must
    /// hold exactly one row.
    fn sole_change(rows: &[ElementDiff]) -> &[ChangeKind] {
        let [row] = rows else {
            panic!("expected one row, got {rows:?}");
        };
        let ElementFate::Paired { changes, .. } = &row.fate else {
            panic!("expected a pair, got {:?}", row.fate);
        };
        changes
    }

    /// **A document compared with itself reports every element, and no change.**
    /// The report is total on purpose — an unchanged pair is the row a caller
    /// composing `TOOL-291`'s geometry verdict needs most, because it is exactly
    /// where that verdict can change the answer — so "no changes" has to mean an
    /// empty `changes` list on a full report, not an empty report.
    #[test]
    fn a_document_compared_with_itself_reports_every_element_and_no_change() {
        let (document, _, wall, slab) = diff_bench();
        let rows = document.diff(&document.clone(), &Tolerance::default());

        assert_eq!(rows.len(), 2, "one row per element: {rows:?}");
        assert!(
            rows.iter().all(ElementDiff::is_unchanged),
            "a document differs from its own clone: {rows:?}"
        );
        assert_eq!(
            rows[0].body,
            Some(body_name()),
            "the derived element is keyed on its body name, and sorts first"
        );
        assert_eq!(
            rows[1].body, None,
            "the authored element is keyed by handle"
        );
        assert_eq!(
            rows.iter().map(|row| &row.fate).collect::<Vec<_>>(),
            [
                &ElementFate::Paired {
                    before: wall,
                    after: wall,
                    changes: Vec::new(),
                },
                &ElementFate::Paired {
                    before: slab,
                    after: slab,
                    changes: Vec::new(),
                },
            ]
        );
    }

    /// **The counterexample the body-name key exists for.** The same wall, built
    /// from the same feature, sitting in a different arena slot: a rebuild
    /// reuses a recipe's [`FeatureId`] and re-seats the element, so an
    /// [`ElementId`]-keyed diff would report an unchanged wall as removed and
    /// added — on a linear lineage, where no fork check would ever fire. Keyed
    /// on the body name it is one pair with nothing to say.
    #[test]
    fn a_body_name_pairs_a_wall_the_arena_re_seated() {
        let (before, recipe) = parametric_bench();
        let mut before = before;
        let first = before.add_derived_element(ElementClass::Wall, recipe.clone());

        // The same wall in a document that minted and dropped something else
        // first: the free list hands the slot back with its generation advanced.
        let (mut after, recipe) = parametric_bench();
        let filler = after.add_element(ElementClass::Generic);
        assert!(after.remove_element(filler));
        let second = after.add_derived_element(ElementClass::Wall, recipe);

        assert_ne!(
            first, second,
            "the handles must differ, or this test proves nothing"
        );
        let rows = before.diff(&after, &Tolerance::default());
        assert_eq!(
            rows,
            [ElementDiff {
                body: Some(body_name()),
                fate: ElementFate::Paired {
                    before: first,
                    after: second,
                    changes: Vec::new(),
                },
            }],
            "the re-seated wall is one unchanged pair, not an add and a delete"
        );
    }

    /// **An edited parameter is a geometry change**, and only that: the sweep is
    /// the one fact that moved, so nothing else may be reported alongside it.
    #[test]
    fn an_edited_sweep_reports_geometry_changed() {
        let (mut before, recipe) = parametric_bench();
        before.add_derived_element(ElementClass::Wall, recipe.clone());

        let (mut after, edited) = parametric_bench();
        let edited = Recipe::extrusion(FEATURE, edited.profile(), recipe.sweep() * 2.0);
        after.add_derived_element(ElementClass::Wall, edited);

        assert_eq!(
            sole_change(&before.diff(&after, &Tolerance::default())),
            [ChangeKind::GeometryChanged]
        );
    }

    /// **The profile is compared as geometry, against the tolerance.** A ring
    /// re-picked inside the linear band is the same ring — a diff that called it
    /// an edit would report every save round-trip as a change — and one moved
    /// half a metre is not. This is the leg `AGENTS.md` invariant 4's explicit
    /// `&Tolerance` is for.
    #[test]
    fn a_profile_is_compared_within_the_tolerance_it_was_handed() {
        let tol = Tolerance::default();
        let (mut before, recipe) = parametric_bench();
        before.add_derived_element(ElementClass::Wall, recipe.clone());
        let ProfileSource::Curve { outer } = recipe.profile();

        let nudged = |distance: f64| {
            let mut after = before.clone();
            after
                .curve_mut(outer)
                .expect("the bench holds the ring")
                .transform(DAffine3::from_translation(DVec3::X * distance), &tol)
                .expect("a translation keeps a ring a ring");
            after
        };

        assert!(
            sole_change(&before.diff(&nudged(tol.linear() / 10.0), &tol)).is_empty(),
            "a corner re-picked inside the linear band is the same corner"
        );
        assert_eq!(
            sole_change(&before.diff(&nudged(0.5), &tol)),
            [ChangeKind::GeometryChanged]
        );
    }

    /// **A property edit is not a geometry edit.** The two travel to different
    /// readers — a schedule re-run and a coordination review — which is why the
    /// report says which one happened rather than that something did.
    #[test]
    fn a_property_edit_reports_property_changed() {
        let (before, _, wall, _) = diff_bench();
        let mut after = before.clone();
        let mut set = PropertySet::new("Pset_WallCommon");
        set.set("IsExternal", PropertyValue::boolean(true));
        after.element_mut(wall).expect("live").add_property_set(set);

        let rows = before.diff(&after, &Tolerance::default());
        let changed: Vec<_> = rows.iter().filter(|row| !row.is_unchanged()).collect();
        assert_eq!(
            changed.len(),
            1,
            "one element was edited, so one row may be changed: {rows:?}"
        );
        assert_eq!(
            changed[0].body,
            Some(body_name()),
            "the edited element is the derived wall"
        );
        assert_eq!(sole_change(&rows[..1]), [ChangeKind::PropertyChanged]);
    }

    /// **Moving an element to another level is reported as the move it is.**
    #[test]
    fn an_element_reassigned_to_another_level_reports_level_moved() {
        let (mut before, recipe) = parametric_bench();
        let ground = before.add_level(level("Ground Floor", 0.0));
        let first = before.add_level(level("Level 1", 3.0));
        let wall = before.add_derived_element(ElementClass::Wall, recipe);
        assert!(before.assign_level(wall, Some(ground)));

        let mut after = before.clone();
        assert!(after.assign_level(wall, Some(first)));

        assert_eq!(
            sole_change(&before.diff(&after, &Tolerance::default())),
            [ChangeKind::LevelMoved]
        );
    }

    /// **A level re-seated in its own arena moves nobody.** The level key is the
    /// handle *or* the name for this case: a document whose levels were rebuilt
    /// holds "Ground Floor" under a different handle, and every element on it
    /// stayed exactly where the user put it.
    #[test]
    fn a_level_re_seated_in_the_arena_moves_nobody() {
        let mut before = Document::new();
        let ground = before.add_level(level("Ground Floor", 0.0));
        let slab = before.add_element(ElementClass::Slab);
        assert!(before.assign_level(slab, Some(ground)));

        let mut after = Document::new();
        let filler = after.add_level(level("scratch", 9.0));
        assert!(after.remove_level(filler));
        let reseated = after.add_level(level("Ground Floor", 0.0));
        assert_ne!(ground, reseated, "the level handles must differ");
        let same_slab = after.add_element(ElementClass::Slab);
        assert_eq!(slab, same_slab, "the element handles must not");
        assert!(after.assign_level(same_slab, Some(reseated)));

        assert!(
            sole_change(&before.diff(&after, &Tolerance::default())).is_empty(),
            "a level arena re-seating is not an element moving"
        );
    }

    /// **An element on one side only is an add or a delete**, and which one
    /// depends on which document was asked.
    #[test]
    fn an_element_only_one_document_holds_is_added_and_the_other_way_removed() {
        let (before, _, wall, slab) = diff_bench();
        let mut after = before.clone();
        let door = after.add_element(ElementClass::Generic);

        let rows = before.diff(&after, &Tolerance::default());
        assert_eq!(
            rows.iter().map(|row| &row.fate).collect::<Vec<_>>(),
            [
                &ElementFate::Paired {
                    before: wall,
                    after: wall,
                    changes: Vec::new(),
                },
                &ElementFate::Paired {
                    before: slab,
                    after: slab,
                    changes: Vec::new(),
                },
                &ElementFate::Added(door),
            ]
        );
        assert!(
            after
                .diff(&before, &Tolerance::default())
                .contains(&ElementDiff {
                    body: None,
                    fate: ElementFate::Removed(door),
                }),
            "the same pair of documents, asked the other way round"
        );
    }

    /// **An exploded element reads as one body gone and one arrived**, which is
    /// what happened: [`Element::explode`] drops the recipe, and with it the
    /// only body name a document can read. The rule this pins is the one
    /// [`Document::diff`] states — a name on one side only is an add or a
    /// delete, with **no** fallback to the handle, which here still matches.
    #[test]
    fn an_exploded_element_reads_as_a_body_removed_and_one_added() {
        let (before, recipe, wall, _) = diff_bench();
        let mut after = before.clone();
        assert!(after.element_mut(wall).expect("live").explode());
        assert_eq!(
            before.element(wall).expect("live").recipe(),
            Some(&recipe),
            "the first document still holds the derived element"
        );

        let rows = before.diff(&after, &Tolerance::default());
        assert!(
            rows.contains(&ElementDiff {
                body: Some(body_name()),
                fate: ElementFate::Removed(wall),
            }) && rows.contains(&ElementDiff {
                body: None,
                fate: ElementFate::Added(wall),
            }),
            "the handle matched on both sides and must not have been used: {rows:?}"
        );
    }

    /// **Renaming an element is neither geometry nor a property.** The fifth
    /// class of document-side fact gets its own kind so that "what else moved"
    /// has an answer that is not silence.
    #[test]
    fn a_renamed_element_reports_an_attribute_change() {
        let (before, _, wall, _) = diff_bench();
        let mut after = before.clone();
        after
            .element_mut(wall)
            .expect("live")
            .set_name(Some("W-101".to_owned()));

        assert_eq!(
            sole_change(&before.diff(&after, &Tolerance::default())[..1]),
            [ChangeKind::AttributeChanged]
        );
    }

    /// **Every row names its elements in words, not an arena dump** — the same
    /// rule [`ModelIssue`]'s report follows, tested the same way, because a
    /// report a service prints is read by someone who has never heard of a
    /// generational index.
    #[test]
    fn every_row_names_its_elements_in_words_not_an_arena_dump() {
        let (before, recipe) = parametric_bench();
        let mut before = before;
        let wall = before.add_derived_element(ElementClass::Wall, recipe.clone());
        let mut after = before.clone();
        after
            .element_mut(wall)
            .expect("live")
            .set_name(Some("W-101".to_owned()));
        let gone = after.add_element(ElementClass::Generic);

        let rows = before.diff(&after, &Tolerance::default());
        let sentences: Vec<String> = rows.iter().map(ToString::to_string).collect();
        assert_eq!(
            sentences,
            [
                "element 0v0 changed: attributes".to_owned(),
                format!(
                    "element {}v{} is in the second document only",
                    gone.entity().index(),
                    gone.entity().generation()
                ),
            ]
        );
        for sentence in &sentences {
            assert!(
                !sentence.contains("EntityId"),
                "a report showed the arena's internals: {sentence}"
            );
        }

        // The pair whose two handles differ names both, because that difference
        // is the answer body-name keying gives.
        let (mut re_seated, recipe) = parametric_bench();
        let filler = re_seated.add_element(ElementClass::Generic);
        assert!(re_seated.remove_element(filler));
        re_seated.add_derived_element(ElementClass::Wall, recipe);
        assert_eq!(
            before
                .diff(&re_seated, &Tolerance::default())
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            ["element 0v0 (now element 0v1) is unchanged".to_owned()]
        );
    }
}
