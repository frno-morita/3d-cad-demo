//! Generational storage for topology. Task `0.4`.
//!
//! **Deliberately not `model/store.rs`.** That arena is the semantic model's and
//! its notes say so explicitly: "nothing here constrains their allocation
//! policy". Two differences make the duplication worth its cost rather than a
//! copy-paste accident:
//!
//! 1. This arena is **typed** — it issues [`VertexId`](super::handle::VertexId)
//!    or [`FaceId`](super::handle::FaceId), not a bare `EntityId`, so the six
//!    topology id spaces cannot be crossed by accident. The model's arena hands
//!    back untyped ids and lets `ElementId`/`LevelId` wrap them at the call site.
//! 2. `kernel/` must not depend on `model/` (the dependency runs the other way:
//!    `model/store.rs` imports `kernel::topo::id::EntityId`). Reusing that type
//!    here would invert the layering for the sake of ~100 lines.
//!
//! The two properties `model/store.rs` pins are load-bearing here too and are
//! pinned again by this module's own tests: a stale handle never aliases a
//! recycled slot, and iteration is in slot order and therefore deterministic —
//! validation diagnostics are order-sensitive and a `Solid` will be serialised.

use super::handle::TopoHandle;
use super::id::EntityId;
use std::marker::PhantomData;

/// One arena slot. `generation` advances on every removal and is meaningful
/// while the slot is empty — that is what invalidates handles into it.
#[derive(Clone, Debug, PartialEq)]
struct Slot<T> {
    generation: u32,
    value: Option<T>,
}

/// Generational arena issuing typed handles.
///
/// Values live in a `Vec` and are reached by index, so a clone is one allocation
/// rather than a graph walk. Entities reference each other by handle
/// (`AGENTS.md` invariant 7), never by `Rc<RefCell<>>`, which is what lets a
/// whole [`Topology`](super::topology::Topology) be cloned for undo and
/// serialised without cycles.
#[derive(Clone, Debug, PartialEq)]
pub struct Arena<I, T> {
    slots: Vec<Slot<T>>,
    /// Indices of empty, still-reusable slots. LIFO, so reuse is deterministic.
    free: Vec<u32>,
    len: usize,
    /// `fn() -> I` rather than `I`: the arena issues handles, it does not own
    /// one, so this must not affect variance or auto traits.
    handle: PhantomData<fn() -> I>,
}

impl<I: TopoHandle, T> Arena<I, T> {
    /// An empty arena.
    pub const fn new() -> Self {
        Self {
            slots: Vec::new(),
            free: Vec::new(),
            len: 0,
            handle: PhantomData,
        }
    }

    /// Store `value` and return a handle to it.
    ///
    /// Reuses a freed slot when one is available. The handle carries the slot's
    /// *current* generation, so handles issued before the slot was freed stay
    /// invalid.
    ///
    /// # Panics
    ///
    /// If the arena would exceed `u32::MAX` slots: [`EntityId`] cannot address
    /// beyond that, and wrapping would alias two live entities.
    pub fn insert(&mut self, value: T) -> I {
        self.len += 1;
        if let Some(index) = self.free.pop() {
            let slot = &mut self.slots[index as usize];
            slot.value = Some(value);
            return I::from_entity(EntityId::new(index, slot.generation));
        }
        let index = u32::try_from(self.slots.len()).expect("arena exceeded u32::MAX slots");
        self.slots.push(Slot {
            generation: 0,
            value: Some(value),
        });
        I::from_entity(EntityId::new(index, 0))
    }

    /// The slot `id` refers to, if `id` is live.
    fn slot(&self, id: I) -> Option<&Slot<T>> {
        let id = id.into_entity();
        let slot = self.slots.get(id.index() as usize)?;
        (slot.generation == id.generation()).then_some(slot)
    }

    /// Borrow the value `id` refers to. `None` if it was removed, or if its slot
    /// has since been reused by another entity.
    pub fn get(&self, id: I) -> Option<&T> {
        self.slot(id)?.value.as_ref()
    }

    /// Mutably borrow the value `id` refers to.
    pub fn get_mut(&mut self, id: I) -> Option<&mut T> {
        let id = id.into_entity();
        let slot = self.slots.get_mut(id.index() as usize)?;
        if slot.generation != id.generation() {
            return None;
        }
        slot.value.as_mut()
    }

    /// Whether `id` resolves to a live value.
    pub fn contains(&self, id: I) -> bool {
        self.get(id).is_some()
    }

    /// Remove and return the value `id` refers to, advancing the slot's
    /// generation so every outstanding handle to it goes dead.
    ///
    /// Removing a topological entity in isolation leaves the *neighbours*
    /// dangling — that is a modelling error, not an arena error, and
    /// [`validate`](super::validate) is where it is reported.
    pub fn remove(&mut self, id: I) -> Option<T> {
        let id = id.into_entity();
        let slot = self.slots.get_mut(id.index() as usize)?;
        if slot.generation != id.generation() {
            return None;
        }
        let value = slot.value.take()?;
        self.len -= 1;
        // A slot whose generation cannot advance is retired rather than reused:
        // wrapping would reissue a handle an earlier caller may still hold.
        if let Some(next) = slot.generation.checked_add(1) {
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

    /// Live `(handle, value)` pairs in slot order — deterministic, and stable
    /// across clones.
    pub fn iter(&self) -> impl Iterator<Item = (I, &T)> {
        self.slots.iter().enumerate().filter_map(|(index, slot)| {
            let value = slot.value.as_ref()?;
            // Sound: `insert` refuses to create a slot beyond `u32::MAX`.
            let id = I::from_entity(EntityId::new(index as u32, slot.generation));
            Some((id, value))
        })
    }

    /// Live handles in slot order.
    pub fn ids(&self) -> impl Iterator<Item = I> + '_ {
        self.iter().map(|(id, _)| id)
    }

    // -- raw parts, for `persist` only (task `F1`) ----------------------------
    //
    // The same three accessors `model/store.rs` grows, for the same reason and
    // with the same reasoning behind each check — PERSISTENCE.md §4.3.5 requires
    // a file to preserve slot index, generation and free list exactly, and
    // `iter` expresses none of the three because it skips empty slots. The
    // duplication is this module's existing one (see the header): the two arenas
    // differ in the id space they issue into, and merging them would invert the
    // `kernel` -> `model` layering.

    /// Every slot in slot order as `(generation, value)`, **empty slots
    /// included**.
    pub(crate) fn slots(&self) -> impl ExactSizeIterator<Item = (u32, Option<&T>)> + '_ {
        self.slots
            .iter()
            .map(|slot| (slot.generation, slot.value.as_ref()))
    }

    /// The free list, in the order [`Arena::insert`] consumes it — the last
    /// entry is the next slot reused.
    pub(crate) fn free_list(&self) -> &[u32] {
        &self.free
    }

    /// Rebuild an arena from [`Arena::slots`] and [`Arena::free_list`].
    ///
    /// **Checked**, because the caller is a decoder and decoding is
    /// hostile-input parsing (PERSISTENCE.md §4.3.3). `None` unless the parts
    /// describe an arena this type could have reached: no more slots than an
    /// [`EntityId`] can address, every free index in range and listed once and
    /// naming an empty slot, and every empty slot either free or **retired** at
    /// `u32::MAX`. Those are the only two states [`Arena::remove`] leaves
    /// behind. `len` is recomputed rather than trusted.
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
            handle: PhantomData,
        })
    }
}

impl<I: TopoHandle, T> Default for Arena<I, T> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::topo::handle::{FaceId, VertexId};

    fn arena_of(values: [&str; 3]) -> (Arena<VertexId, String>, Vec<VertexId>) {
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

    /// The reason generations exist. Phase 6 booleans delete topology, and a
    /// handle held across a deletion must not come back to life pointing at
    /// whatever took the slot over.
    #[test]
    fn a_recycled_slot_does_not_resurrect_a_stale_handle() {
        let (mut arena, ids) = arena_of(["a", "b", "c"]);
        let stale = ids[1];
        assert_eq!(arena.remove(stale).as_deref(), Some("b"));
        assert!(!arena.contains(stale));

        let reused = arena.insert("replacement".to_string());
        assert_eq!(
            reused.entity().index(),
            stale.entity().index(),
            "the slot should have been reused, or this test proves nothing"
        );
        assert_ne!(reused, stale, "the generation must discriminate");
        assert!(arena.get(stale).is_none());
        assert!(arena.get_mut(stale).is_none());
        assert_eq!(arena.get(reused).map(String::as_str), Some("replacement"));
    }

    #[test]
    fn removal_leaves_other_handles_alone_and_is_idempotent() {
        let (mut arena, ids) = arena_of(["a", "b", "c"]);
        assert!(arena.remove(ids[0]).is_some());
        assert!(arena.remove(ids[0]).is_none(), "already dead");
        assert_eq!(arena.get(ids[1]).map(String::as_str), Some("b"));
        assert_eq!(arena.get(ids[2]).map(String::as_str), Some("c"));
        assert_eq!(arena.len(), 2);
        assert!(arena
            .remove(VertexId::from_entity(EntityId::new(99, 0)))
            .is_none());
    }

    #[test]
    fn mutation_through_a_live_handle_is_visible() {
        let (mut arena, ids) = arena_of(["a", "b", "c"]);
        arena.get_mut(ids[0]).expect("live").push_str("-edited");
        assert_eq!(arena.get(ids[0]).map(String::as_str), Some("a-edited"));
    }

    /// Validation walks the arenas and reports defects in the order it finds
    /// them, so two walks of one arena must agree — and a clone must agree with
    /// its original, since a `Solid` is a snapshot unit.
    #[test]
    fn iteration_is_deterministic_and_survives_a_clone() {
        let (mut arena, ids) = arena_of(["a", "b", "c"]);
        arena.remove(ids[1]);
        arena.insert("d".to_string());

        let walk = |a: &Arena<VertexId, String>| -> Vec<(VertexId, String)> {
            a.iter().map(|(id, v)| (id, v.clone())).collect()
        };
        assert_eq!(walk(&arena), walk(&arena));
        let clone = arena.clone();
        assert_eq!(walk(&arena), walk(&clone));
        assert_eq!(arena, clone);
    }

    /// An id obtained by iteration must resolve, and to the value it was
    /// yielded with. The case that matters is a recycled slot, whose live
    /// generation is no longer zero.
    #[test]
    fn an_iterated_id_resolves_to_the_value_it_was_yielded_with() {
        let (mut arena, ids) = arena_of(["a", "b", "c"]);
        arena.remove(ids[1]);
        let recycled = arena.insert("d".to_string());
        assert_ne!(
            recycled.entity().generation(),
            0,
            "test needs a reused slot"
        );

        for (id, value) in arena.iter() {
            assert_eq!(arena.get(id).map(String::as_str), Some(value.as_str()));
        }
        assert_eq!(arena.iter().count(), arena.len());
        assert!(arena.ids().any(|id| id == recycled));
    }

    #[test]
    fn an_empty_arena_has_nothing_live() {
        let arena: Arena<FaceId, u8> = Arena::default();
        assert!(arena.is_empty());
        assert_eq!(arena.len(), 0);
        assert_eq!(arena.iter().count(), 0);
        assert!(arena
            .get(FaceId::from_entity(EntityId::new(0, 0)))
            .is_none());
    }

    // -- raw parts (`F1`) ------------------------------------------------------

    /// PERSISTENCE.md §4.3.5's property, in the arena that holds the geometry:
    /// the parts carry slot, generation and free list, so the rebuilt arena
    /// allocates its next handle exactly where the original would have — and a
    /// handle held across a removal stays dead through the round trip.
    #[test]
    fn raw_parts_preserve_slots_generations_and_the_free_list() {
        let (mut arena, ids) = arena_of(["a", "b", "c"]);
        let stale = ids[1];
        arena.remove(stale);

        let slots: Vec<(u32, Option<String>)> = arena
            .slots()
            .map(|(generation, value)| (generation, value.cloned()))
            .collect();
        let mut rebuilt =
            Arena::<VertexId, String>::from_raw_parts(slots, arena.free_list().to_vec())
                .expect("its own parts");

        assert_eq!(rebuilt, arena);
        assert!(rebuilt.get(stale).is_none(), "a stale handle stays stale");
        assert_eq!(
            rebuilt.insert("d".to_string()),
            arena.insert("d".to_string())
        );
        assert_eq!(rebuilt, arena);
    }

    /// Parts the arena itself could never have produced are refused: the caller
    /// is a decoder reading somebody else's bytes.
    #[test]
    fn incoherent_raw_parts_are_refused() {
        type A = Arena<VertexId, u8>;

        assert!(
            A::from_raw_parts(vec![(0, Some(1))], vec![9]).is_none(),
            "out of range"
        );
        assert!(
            A::from_raw_parts(vec![(1, None), (1, None)], vec![0, 0]).is_none(),
            "twice"
        );
        assert!(
            A::from_raw_parts(vec![(0, Some(1))], vec![0]).is_none(),
            "live yet free"
        );
        assert!(
            A::from_raw_parts(vec![(3, None)], vec![]).is_none(),
            "neither free nor retired"
        );

        assert!(A::from_raw_parts(vec![(3, None)], vec![0]).is_some());
        assert!(
            A::from_raw_parts(vec![(u32::MAX, None)], vec![]).is_some(),
            "retired"
        );
        assert_eq!(A::from_raw_parts(vec![], vec![]).expect("empty"), A::new());
    }

    /// Exhaustion must retire the slot rather than wrap: wrapping reissues a
    /// handle an earlier caller may still hold, which is the aliasing bug
    /// generations exist to prevent.
    #[test]
    fn an_exhausted_slot_is_retired_rather_than_reused() {
        let mut arena: Arena<VertexId, &str> = Arena::new();
        let id = arena.insert("a");
        arena.slots[id.entity().index() as usize].generation = u32::MAX;
        let exhausted = VertexId::from_entity(EntityId::new(id.entity().index(), u32::MAX));

        assert_eq!(arena.remove(exhausted), Some("a"));
        assert!(arena.free.is_empty(), "must not be offered for reuse");
        let next = arena.insert("b");
        assert_ne!(next.entity().index(), exhausted.entity().index());
        assert!(arena.get(exhausted).is_none());
        assert_eq!(arena.len(), 1);
    }
}
