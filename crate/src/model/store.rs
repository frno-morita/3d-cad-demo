//! Generational storage for the semantic model. Task `0.6`.
//!
//! [`EntityId`] is deliberately a dumb `(index, generation)` pair with no
//! allocation policy (`SETUP-2`, D10), so each arena owns its own policy. This is
//! the model layer's arena; the topology arenas in `kernel/topo` are task `0.4`'s
//! and are a **separate id space**. Nothing here is shared with them, which is why
//! [`super::ElementId`] and [`super::LevelId`] wrap `EntityId` in newtypes: an
//! element handle and a face handle are both `(u32, u32)` and would otherwise
//! substitute for each other silently.
//!
//! Two properties are load-bearing and both are pinned by tests:
//!
//! 1. **A stale handle never aliases a recycled slot.** Removing a value bumps
//!    the slot's generation, so a handle retained across the removal compares
//!    unequal to the next occupant. That is the bug the `Vec`-index scheme in
//!    `scene.rs:83` has today, and the model is where deletion actually happens.
//! 2. **Iteration is in slot order, hence deterministic.** `Document` is the undo
//!    snapshot unit (task `1.2`) and will be serialised; an arena that iterated in
//!    hash order would make equal documents compare and serialise unequally.

use crate::kernel::topo::id::EntityId;

/// One arena slot. `generation` advances on every removal and is meaningful even
/// while the slot is empty — that is what invalidates handles into it.
#[derive(Clone, Debug, PartialEq)]
struct Slot<T> {
    generation: u32,
    value: Option<T>,
}

/// Generational arena: stable [`EntityId`] handles, O(1) access, and cheap
/// `Clone` for snapshots.
///
/// Values are stored in a `Vec` and reached by index, so a clone is one
/// allocation per arena rather than a graph walk. Nothing stores a reference to
/// anything else here; cross-references are ids (`AGENTS.md` invariant 7), which
/// is what lets a whole `Document` be cloned for undo without cycles.
#[derive(Clone, Debug, PartialEq)]
pub struct Arena<T> {
    slots: Vec<Slot<T>>,
    /// Indices of empty, still-reusable slots. LIFO, so reuse is deterministic.
    free: Vec<u32>,
    len: usize,
}

impl<T> Arena<T> {
    /// An empty arena.
    pub const fn new() -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
            len: 0,
        }
    }

    /// Store `value` and return a handle to it.
    ///
    /// Reuses a freed slot when one is available. The returned handle carries the
    /// slot's *current* generation, so handles issued before the slot was freed
    /// stay invalid.
    ///
    /// # Panics
    ///
    /// If the arena would exceed `u32::MAX` slots — `EntityId` cannot address
    /// beyond that, and silently wrapping would alias two live entities. A
    /// document with four billion elements is not a case this tool serves.
    pub fn insert(&mut self, value: T) -> EntityId {
        self.len += 1;
        if let Some(index) = self.free.pop() {
            let slot = &mut self.slots[index as usize];
            slot.value = Some(value);
            return EntityId::new(index, slot.generation);
        }
        let index = u32::try_from(self.slots.len()).expect("arena exceeded u32::MAX slots");
        self.slots.push(Slot {
            generation: 0,
            value: Some(value),
        });
        EntityId::new(index, 0)
    }

    /// The slot `id` refers to, if `id` is live — i.e. the slot is occupied *and*
    /// its generation still matches.
    fn slot(&self, id: EntityId) -> Option<&Slot<T>> {
        let slot = self.slots.get(id.index() as usize)?;
        (slot.generation == id.generation()).then_some(slot)
    }

    /// Borrow the value `id` refers to. `None` if `id` was removed, or if its
    /// slot has since been reused by another entity.
    pub fn get(&self, id: EntityId) -> Option<&T> {
        self.slot(id)?.value.as_ref()
    }

    /// Mutably borrow the value `id` refers to.
    pub fn get_mut(&mut self, id: EntityId) -> Option<&mut T> {
        let slot = self.slots.get_mut(id.index() as usize)?;
        if slot.generation != id.generation() {
            return None;
        }
        slot.value.as_mut()
    }

    /// Whether `id` resolves to a live value.
    pub fn contains(&self, id: EntityId) -> bool {
        self.get(id).is_some()
    }

    /// Remove and return the value `id` refers to. `None` if `id` was already
    /// dead, in which case nothing is disturbed.
    ///
    /// The slot's generation advances, invalidating every outstanding handle to
    /// it. A slot whose generation cannot advance any further is **retired**
    /// rather than reused — see [`next_generation`].
    pub fn remove(&mut self, id: EntityId) -> Option<T> {
        let slot = self.slots.get_mut(id.index() as usize)?;
        if slot.generation != id.generation() {
            return None;
        }
        let value = slot.value.take()?;
        self.len -= 1;
        // When the generation cannot advance, the slot is left at its maximum and
        // *not* pushed to the free list: it can never be reused, so no future
        // handle can collide with one already issued for it.
        if let Some(next) = next_generation(slot.generation) {
            slot.generation = next;
            self.free.push(id.index());
        }
        Some(value)
    }

    /// Number of live values.
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Number of slot positions, **empty slots included** — the length of the
    /// backing `Vec`, which is what a clone of the arena allocates.
    ///
    /// The undo ring's byte accounting (`crate::command::history`'s
    /// `snapshot_bytes`, `TOOL-503`) prices an arena by its slots, not its
    /// live values: cloning pays for the whole `Vec`, so the gate the ring
    /// enforces measures what retaining it actually costs.
    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }

    /// Number of entries on the free list — the second `Vec` a clone of the
    /// arena allocates, priced beside [`Arena::slot_count`] by the ring's
    /// byte accounting (`TOOL-503`).
    pub fn free_len(&self) -> usize {
        self.free.len()
    }

    /// Whether the arena holds no live values.
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Live `(id, value)` pairs in slot order — deterministic, and stable across
    /// clones. Insertion order only for an arena that has never had a removal.
    pub fn iter(&self) -> impl Iterator<Item = (EntityId, &T)> {
        self.slots.iter().enumerate().filter_map(|(index, slot)| {
            let value = slot.value.as_ref()?;
            // The cast is sound: `insert` refuses to create a slot at an index
            // beyond `u32::MAX`.
            Some((EntityId::new(index as u32, slot.generation), value))
        })
    }

    /// Live ids in slot order.
    pub fn ids(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.iter().map(|(id, _)| id)
    }

    // -- raw parts, for `persist` only (task `F1`) ----------------------------
    //
    // PERSISTENCE.md §4.3.5 requires a saved file to preserve **slot index,
    // generation and free list exactly**: every `ElementId` and `LevelId` a
    // document holds is an index+generation into this arena, so a load that
    // rebuilt the arena by replaying inserts would renumber every id in the
    // file. [`Arena::iter`] cannot express any of the three — it skips empty
    // slots, and an empty slot's generation is precisely what keeps a stale
    // handle dead.
    //
    // So the three below exist, and they are `pub(crate)` and no wider:
    // serialization is not a licence to publish representation (PERSISTENCE.md
    // §3, layer A). The read side is deliberately split into two narrow
    // accessors rather than one `&Slot` view, so `Slot` itself stays private.

    /// Every slot in slot order as `(generation, value)`, **empty slots
    /// included**.
    pub(crate) fn slots(&self) -> impl ExactSizeIterator<Item = (u32, Option<&T>)> + '_ {
        self.slots
            .iter()
            .map(|slot| (slot.generation, slot.value.as_ref()))
    }

    /// The free list, in the order [`Arena::insert`] consumes it — **the last
    /// entry is the next slot reused**.
    ///
    /// Order is data, not incidental: LIFO reuse is what makes the next
    /// allocation after a load land in the same slot it would have without one.
    pub(crate) fn free_list(&self) -> &[u32] {
        &self.free
    }

    /// Rebuild an arena from [`Arena::slots`] and [`Arena::free_list`].
    ///
    /// **Checked**, because the caller is a decoder and decoding is
    /// hostile-input parsing (PERSISTENCE.md §4.3.3). `None` unless the parts
    /// describe an arena this type could actually have reached:
    ///
    /// - no more slots than an [`EntityId`] can address;
    /// - every free index in range, listed once, and naming an **empty** slot —
    ///   a free list pointing at a live value would hand the next `insert` a
    ///   slot that is already occupied, silently overwriting an entity;
    /// - every empty slot either free or **retired** at `u32::MAX`. Those are
    ///   the only two states [`Arena::remove`] can leave behind, and a third
    ///   would be a slot no `insert` ever reuses — a leak that grows with every
    ///   save/load cycle rather than an error anyone would trace.
    ///
    /// `len` is recomputed rather than trusted: it is derived state, and a file
    /// that carried it could disagree with the slots it also carried.
    pub(crate) fn from_raw_parts(slots: Vec<(u32, Option<T>)>, free: Vec<u32>) -> Option<Self> {
        u32::try_from(slots.len()).ok()?;

        let mut listed = vec![false; slots.len()];
        for &index in &free {
            let entry = listed.get_mut(index as usize)?;
            if *entry || slots[index as usize].1.is_some() {
                return None;
            }
            *entry = true;
        }

        let mut len = 0;
        for (index, (generation, value)) in slots.iter().enumerate() {
            match value {
                Some(_) => len += 1,
                None if !listed[index] && *generation != u32::MAX => return None,
                None => {}
            }
        }

        Some(Self {
            slots: slots
                .into_iter()
                .map(|(generation, value)| Slot { generation, value })
                .collect(),
            free,
            len,
        })
    }
}

impl<T> Default for Arena<T> {
    fn default() -> Self {
        Self::new()
    }
}

/// The generation a slot takes on being freed, or `None` when it has run out.
///
/// Split out as a free function purely so the exhaustion case is testable: the
/// alternative is 4.3 billion insert/remove pairs. Exhaustion must **retire** the
/// slot, because the only other options are to wrap — which reissues a handle
/// that some earlier caller may still hold, i.e. exactly the aliasing bug
/// generations exist to prevent — or to panic, which would lose a user's document
/// over a bookkeeping detail.
pub const fn next_generation(current: u32) -> Option<u32> {
    current.checked_add(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arena_of(values: [&str; 3]) -> (Arena<String>, Vec<EntityId>) {
        let mut arena = Arena::new();
        let ids = values.iter().map(|v| arena.insert(v.to_string())).collect();
        (arena, ids)
    }

    #[test]
    fn a_stored_value_is_reachable_by_its_handle() {
        let (arena, ids) = arena_of(["a", "b", "c"]);
        assert_eq!(arena.len(), 3);
        assert!(!arena.is_empty());
        for (id, expected) in ids.iter().zip(["a", "b", "c"]) {
            assert_eq!(arena.get(*id).map(String::as_str), Some(expected));
            assert!(arena.contains(*id));
        }
    }

    /// The reason generations exist. A handle held across a removal must not come
    /// back to life pointing at whatever took the slot over.
    #[test]
    fn a_recycled_slot_does_not_resurrect_a_stale_handle() {
        let (mut arena, ids) = arena_of(["a", "b", "c"]);
        let stale = ids[1];
        assert_eq!(arena.remove(stale).as_deref(), Some("b"));
        assert!(!arena.contains(stale));

        let reused = arena.insert("replacement".to_string());
        assert_eq!(
            reused.index(),
            stale.index(),
            "the slot should have been reused, or this test proves nothing"
        );
        assert_ne!(reused, stale, "the generation must discriminate");
        assert!(arena.get(stale).is_none());
        assert!(arena.get_mut(stale).is_none());
        assert_eq!(arena.get(reused).map(String::as_str), Some("replacement"));
    }

    /// Removing one entity must leave every other handle valid: deletion is a
    /// local operation, not a reindexing.
    #[test]
    fn removal_does_not_disturb_other_handles() {
        let (mut arena, ids) = arena_of(["a", "b", "c"]);
        arena.remove(ids[0]);
        assert_eq!(arena.get(ids[1]).map(String::as_str), Some("b"));
        assert_eq!(arena.get(ids[2]).map(String::as_str), Some("c"));
        assert_eq!(arena.len(), 2);
    }

    #[test]
    fn removing_a_dead_handle_is_a_no_op() {
        let (mut arena, ids) = arena_of(["a", "b", "c"]);
        assert!(arena.remove(ids[0]).is_some());
        assert!(
            arena.remove(ids[0]).is_none(),
            "second removal removes nothing"
        );
        assert_eq!(arena.len(), 2);
        // A handle that was never issued by this arena is dead too.
        assert!(arena.remove(EntityId::new(99, 0)).is_none());
        assert!(arena.remove(EntityId::new(0, 7)).is_none());
        assert_eq!(arena.len(), 2);
    }

    #[test]
    fn mutation_through_a_live_handle_is_visible() {
        let (mut arena, ids) = arena_of(["a", "b", "c"]);
        arena.get_mut(ids[0]).expect("live").push_str("-edited");
        assert_eq!(arena.get(ids[0]).map(String::as_str), Some("a-edited"));
    }

    /// `Document` is the undo snapshot unit and will be serialised, so equal
    /// contents must iterate in equal order regardless of how they got there.
    #[test]
    fn iteration_order_is_deterministic_and_survives_a_clone() {
        let (mut arena, ids) = arena_of(["a", "b", "c"]);
        arena.remove(ids[1]);
        arena.insert("d".to_string());

        let first: Vec<_> = arena.iter().map(|(id, v)| (id, v.clone())).collect();
        let second: Vec<_> = arena.iter().map(|(id, v)| (id, v.clone())).collect();
        assert_eq!(first, second, "two walks of one arena must agree");

        let clone = arena.clone();
        let cloned: Vec<_> = clone.iter().map(|(id, v)| (id, v.clone())).collect();
        assert_eq!(first, cloned);
        assert_eq!(arena, clone);
        assert_eq!(
            arena.ids().collect::<Vec<_>>(),
            clone.ids().collect::<Vec<_>>()
        );
    }

    /// A snapshot must be independent: editing the live arena afterwards may not
    /// reach into the copy. This is the whole basis of undo in task `1.2`.
    #[test]
    fn a_clone_is_an_independent_snapshot() {
        let (mut arena, ids) = arena_of(["a", "b", "c"]);
        let snapshot = arena.clone();

        arena.get_mut(ids[0]).expect("live").push_str("-edited");
        arena.remove(ids[2]);
        arena.insert("new".to_string());

        assert_eq!(snapshot.get(ids[0]).map(String::as_str), Some("a"));
        assert_eq!(snapshot.get(ids[2]).map(String::as_str), Some("c"));
        assert_eq!(snapshot.len(), 3);
        assert_ne!(arena, snapshot);
    }

    #[test]
    fn iteration_visits_exactly_the_live_values() {
        let (mut arena, ids) = arena_of(["a", "b", "c"]);
        arena.remove(ids[0]);
        let seen: Vec<&str> = arena.iter().map(|(_, v)| v.as_str()).collect();
        assert_eq!(seen, ["b", "c"]);
        assert_eq!(arena.iter().count(), arena.len());
    }

    /// An id obtained by iteration must **resolve**, and resolve to the value it
    /// was yielded with. The case that matters is a *recycled* slot, whose live
    /// generation is no longer zero: iteration that reported the slot index with a
    /// stale generation would hand out handles that fail to resolve, and every
    /// caller that walks the arena to collect ids — `Document::remove_level`, the
    /// validator, any exporter — would silently skip that entity.
    #[test]
    fn an_iterated_id_resolves_to_the_value_it_was_yielded_with() {
        let (mut arena, ids) = arena_of(["a", "b", "c"]);
        arena.remove(ids[1]);
        let recycled = arena.insert("d".to_string());
        assert_ne!(
            recycled.generation(),
            0,
            "the point of this test is a live slot past generation 0"
        );

        let mut walked = 0;
        for (id, value) in arena.iter() {
            assert_eq!(
                arena.get(id).map(String::as_str),
                Some(value.as_str()),
                "iteration yielded {id:?}, which does not resolve to {value}"
            );
            assert!(arena.contains(id));
            walked += 1;
        }
        assert_eq!(walked, arena.len());
        assert_eq!(arena.ids().collect::<Vec<_>>().len(), arena.len());
        assert!(arena.ids().any(|id| id == recycled));
    }

    #[test]
    fn an_empty_arena_has_nothing_live() {
        let arena: Arena<String> = Arena::new();
        assert!(arena.is_empty());
        assert_eq!(arena.len(), 0);
        assert_eq!(arena.iter().count(), 0);
        assert!(arena.get(EntityId::new(0, 0)).is_none());
        assert_eq!(arena, Arena::default());
    }

    /// Exhaustion is tested through the free function rather than through 4.3
    /// billion insert/remove pairs. The invariant is that the generation never
    /// wraps — wrapping would reissue a handle that an earlier caller may still
    /// be holding.
    #[test]
    fn a_generation_never_wraps() {
        assert_eq!(next_generation(0), Some(1));
        assert_eq!(next_generation(u32::MAX - 1), Some(u32::MAX));
        assert_eq!(next_generation(u32::MAX), None);
    }

    // -- raw parts (`F1`) ------------------------------------------------------

    /// Collect the raw parts the way `persist` does, so the tests below read as
    /// one round trip rather than as two halves of an encoding.
    fn raw_parts(arena: &Arena<String>) -> (Vec<(u32, Option<String>)>, Vec<u32>) {
        (
            arena
                .slots()
                .map(|(generation, value)| (generation, value.cloned()))
                .collect(),
            arena.free_list().to_vec(),
        )
    }

    /// The property PERSISTENCE.md §4.3.5 is about: the parts carry **slot,
    /// generation and free list**, so the rebuilt arena is not merely equal but
    /// allocates its next slot exactly where the original would have. An arena
    /// rebuilt by replaying `insert` passes an equality test on its live values
    /// and fails this one.
    #[test]
    fn raw_parts_preserve_the_slot_the_next_insert_lands_in() {
        let (mut arena, ids) = arena_of(["a", "b", "c"]);
        arena.remove(ids[0]);
        arena.remove(ids[2]);

        let (slots, free) = raw_parts(&arena);
        let mut rebuilt = Arena::from_raw_parts(slots, free).expect("its own parts");
        assert_eq!(rebuilt, arena);
        assert_eq!(rebuilt.len(), 1);

        let expected = arena.insert("d".to_string());
        assert_eq!(rebuilt.insert("d".to_string()), expected);
        assert_eq!(rebuilt, arena);
    }

    /// A stale handle stays stale across the rebuild, and a retired slot stays
    /// retired — the two halves of "ids survive" (§4.3.5) that an empty slot's
    /// generation carries and nothing else does.
    #[test]
    fn raw_parts_keep_dead_handles_dead() {
        let (mut arena, ids) = arena_of(["a", "b", "c"]);
        let stale = ids[1];
        arena.remove(stale);
        // Drive a second slot past its last generation, so it is empty, absent
        // from the free list, and must stay that way.
        arena.slots[ids[2].index() as usize].generation = u32::MAX;
        let exhausted = EntityId::new(ids[2].index(), u32::MAX);
        arena.remove(exhausted);

        let (slots, free) = raw_parts(&arena);
        let rebuilt = Arena::from_raw_parts(slots, free).expect("its own parts");

        assert!(rebuilt.get(stale).is_none());
        assert!(rebuilt.get(exhausted).is_none());
        assert_eq!(rebuilt.get(ids[0]).map(String::as_str), Some("a"));
        assert_eq!(rebuilt.free_list(), [stale.index()]);
    }

    /// Every parts combination the arena itself cannot reach is refused, since
    /// the caller is a decoder reading somebody else's bytes.
    #[test]
    fn incoherent_raw_parts_are_refused() {
        let live = |value: &str| (0u32, Some(value.to_string()));
        let freed = |generation: u32| (generation, None);

        // A free index past the end.
        assert!(Arena::from_raw_parts(vec![live("a")], vec![7]).is_none());
        // The same slot freed twice: `insert` would hand it out twice.
        assert!(Arena::<String>::from_raw_parts(vec![freed(1), freed(1)], vec![0, 0]).is_none());
        // A free list naming a live slot: the next `insert` would overwrite it.
        assert!(Arena::from_raw_parts(vec![live("a")], vec![0]).is_none());
        // An empty slot that is neither free nor retired: a slot no `insert`
        // ever reuses.
        assert!(Arena::<String>::from_raw_parts(vec![freed(3)], vec![]).is_none());

        // And the two states that *are* reachable both rebuild.
        assert!(Arena::<String>::from_raw_parts(vec![freed(3)], vec![0]).is_some());
        assert!(Arena::<String>::from_raw_parts(vec![freed(u32::MAX)], vec![]).is_some());
        let empty = Arena::<String>::from_raw_parts(vec![], vec![]).expect("an empty arena");
        assert_eq!(empty, Arena::new());
    }

    /// And the arena acts on that: a slot that cannot advance is dropped from the
    /// free list instead of being handed out again.
    #[test]
    fn an_exhausted_slot_is_retired_rather_than_reused() {
        let mut arena = Arena::new();
        let id = arena.insert("a");
        // Drive the slot to the last generation it can represent.
        arena.slots[id.index() as usize].generation = u32::MAX;
        let exhausted = EntityId::new(id.index(), u32::MAX);
        assert_eq!(arena.remove(exhausted), Some("a"));
        assert!(
            arena.free.is_empty(),
            "the slot must not be offered for reuse"
        );

        let next = arena.insert("b");
        assert_ne!(
            next.index(),
            exhausted.index(),
            "a retired slot must not be handed out again"
        );
        assert!(arena.get(exhausted).is_none());
        assert_eq!(arena.len(), 1);
    }
}
