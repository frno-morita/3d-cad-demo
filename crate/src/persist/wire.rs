//! What DOC and TOPO both need: counted lists, text, ids, and the generational
//! arena framing. Task `F1`.
//!
//! Three shapes recur in every chunk this row adds, and each is written once
//! here rather than eight times between [`doc`](super::doc) and
//! [`topo`](super::topo).
//!
//! ## 1. A counted list is a *checked* counted list
//!
//! Every variable-length thing in the format is `u32 count` then that many
//! items, and both ends of that are a hazard:
//!
//! - **Writing**, the count comes from a `usize`, and `as u32` truncates. A
//!   truncated count writes a file that reads back *short* under a valid
//!   checksum, which is the worst failure a format has: silent, plausible, and
//!   indistinguishable from a document the user actually saved. So it is
//!   [`put_count`], which refuses.
//! - **Reading**, the count is a number out of hostile bytes, and reserving on
//!   it is how sixty bytes exhaust memory (§4.3.3). So it is [`take_count`],
//!   which needs to be told the smallest an item can be and checks the
//!   declaration against the bytes that are actually left.
//!
//! ## 2. An id is an index and a generation, and both are stored
//!
//! [`put_entity`] / [`take_entity`] carry an [`EntityId`] whole. Invariant 7 and
//! §4.3.5 meet here: a file stores the handles it stored, and a loader does not
//! renumber them — the moment ids are rewritten, anything outside the file that
//! held one breaks.
//!
//! ## 3. An arena is slots **and** a free list, not its live values
//!
//! [`put_arena`] / [`take_arena`] frame both, plus every empty slot's
//! generation. That is what makes a stale handle stay stale across a save and
//! the next allocation land in the slot it would have landed in anyway. The
//! rebuild itself belongs to the arena — `Arena::from_raw_parts`, in each
//! arena's own module — because what a generational arena may look like is that
//! type's rule and a second copy here would drift.

use super::bytes::{put_raw, put_u32, Reader};
use super::error::{LoadError, Part, SaveError};
use crate::kernel::topo::id::EntityId;

/// An arena as bytes describe it: `(generation, value)` per slot in slot order,
/// and the free list.
///
/// Exactly the shape `Arena::from_raw_parts` takes in both arena modules, and
/// named here because it is the *only* thing [`take_arena`] can honestly return
/// — assembling it needs the arena type, and the two live in two modules neither
/// of which is this one's to know.
pub(super) type RawArena<T> = (Vec<(u32, Option<T>)>, Vec<u32>);

/// Smallest number of bytes an arena slot can occupy: its generation, plus the
/// presence flag that says there is nothing else.
const EMPTY_SLOT_BYTES: usize = 4 + 1;

/// Bytes an [`EntityId`] occupies.
const ENTITY_BYTES: usize = 4 + 4;

/// Append a list length, refusing one the format cannot name.
pub(super) fn put_count(out: &mut Vec<u8>, part: Part, count: usize) -> Result<(), SaveError> {
    let count = u32::try_from(count).map_err(|_| SaveError::TooManyItems { part, count })?;
    put_u32(out, count);
    Ok(())
}

/// Append a length-prefixed UTF-8 string.
///
/// The prefix is the **byte** count: it is what a reader skips, and any other
/// count would make the decoder walk the encoding to find the end.
pub(super) fn put_text(out: &mut Vec<u8>, part: Part, value: &str) -> Result<(), SaveError> {
    put_count(out, part, value.len())?;
    put_raw(out, value.as_bytes());
    Ok(())
}

/// Read a list length, checked against the bytes that remain.
///
/// `each` is the fewest bytes one item can occupy — zero-length payloads
/// included, so a list of empty strings still has to fit its own length fields.
/// The check is deliberately a *lower* bound rather than an exact size: it is an
/// allocation guard, not a parse, and the parse that follows refuses a short
/// file on its own.
pub(super) fn take_count(
    reader: &Reader<'_>,
    part: Part,
    declared: u32,
    each: usize,
) -> Result<usize, LoadError> {
    let available = reader.remaining();
    let fits = (declared as usize)
        .checked_mul(each)
        .is_some_and(|need| need <= available);
    if !fits {
        return Err(LoadError::ImplausibleCount {
            part,
            declared,
            each,
            available,
        });
    }
    Ok(declared as usize)
}

/// Read a length-prefixed string as an owned `String`.
///
/// Owned rather than borrowed, unlike [`Reader::text`], because the values these
/// build go into arenas that outlive the buffer — and because [`take_arena`]'s
/// item closure erases the input's lifetime, so a borrow could not escape it
/// anyway.
pub(super) fn take_text(reader: &mut Reader<'_>) -> Result<String, LoadError> {
    Ok(reader.text()?.to_owned())
}

/// Read a list length written by [`put_count`], checked by [`take_count`].
pub(super) fn take_len(
    reader: &mut Reader<'_>,
    part: Part,
    each: usize,
) -> Result<usize, LoadError> {
    let declared = reader.u32()?;
    take_count(reader, part, declared, each)
}

/// Append a generational handle: slot index, then generation.
pub(super) fn put_entity(out: &mut Vec<u8>, id: EntityId) {
    put_u32(out, id.index());
    put_u32(out, id.generation());
}

/// Read a generational handle.
///
/// Nothing is checked here, and that is the design: a handle is checked by
/// *resolving* it, which needs the arena it points into and therefore happens
/// after the whole chunk is decoded — `Document::validate` for the model's two
/// id spaces, `validate_solid` for the topology's six.
pub(super) fn take_entity(reader: &mut Reader<'_>) -> Result<EntityId, LoadError> {
    let index = reader.u32()?;
    let generation = reader.u32()?;
    Ok(EntityId::new(index, generation))
}

/// Append an arena: slot count, then `generation | presence | value` per slot in
/// slot order, then the free list.
///
/// The free list is written in the arena's own order because that order is data:
/// `insert` pops the last entry, so reversing it would change which slot the
/// next allocation after a load lands in (§4.3.5).
pub(super) fn put_arena<'a, T: 'a>(
    out: &mut Vec<u8>,
    part: Part,
    slots: impl ExactSizeIterator<Item = (u32, Option<&'a T>)>,
    free: &[u32],
    mut value: impl FnMut(&mut Vec<u8>, &T) -> Result<(), SaveError>,
) -> Result<(), SaveError> {
    put_count(out, part, slots.len())?;
    for (generation, held) in slots {
        put_u32(out, generation);
        match held {
            Some(held) => {
                put_raw(out, &[1]);
                value(out, held)?;
            }
            None => put_raw(out, &[0]),
        }
    }

    put_count(out, part, free.len())?;
    for &index in free {
        put_u32(out, index);
    }
    Ok(())
}

/// Read an arena's raw parts: `(slots, free list)`, ready for
/// `Arena::from_raw_parts`.
///
/// Both counts go through [`take_len`], so neither allocates on a number the
/// file could not back up. The parts are returned rather than assembled because
/// the two arena types live in two modules and neither is this one's to know.
pub(super) fn take_arena<T>(
    reader: &mut Reader<'_>,
    part: Part,
    mut value: impl FnMut(&mut Reader<'_>) -> Result<T, LoadError>,
) -> Result<RawArena<T>, LoadError> {
    let count = take_len(reader, part, EMPTY_SLOT_BYTES)?;
    let mut slots = Vec::with_capacity(count);
    for _ in 0..count {
        let generation = reader.u32()?;
        let held = if reader.present(Part::Optional)? {
            Some(value(reader)?)
        } else {
            None
        };
        slots.push((generation, held));
    }

    let free_count = take_len(reader, part, 4)?;
    let mut free = Vec::with_capacity(free_count);
    for _ in 0..free_count {
        free.push(reader.u32()?);
    }

    Ok((slots, free))
}

/// Append a counted list of handles — a shell's faces, a face's inner loops.
pub(super) fn put_entities(
    out: &mut Vec<u8>,
    part: Part,
    ids: impl ExactSizeIterator<Item = EntityId>,
) -> Result<(), SaveError> {
    put_count(out, part, ids.len())?;
    for id in ids {
        put_entity(out, id);
    }
    Ok(())
}

/// Read a counted list of handles.
pub(super) fn take_entities(
    reader: &mut Reader<'_>,
    part: Part,
) -> Result<Vec<EntityId>, LoadError> {
    let count = take_len(reader, part, ENTITY_BYTES)?;
    let mut ids = Vec::with_capacity(count);
    for _ in 0..count {
        ids.push(take_entity(reader)?);
    }
    Ok(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The allocation guard, in the shape that matters: a small file declaring a
    /// huge list is refused **before** anything is reserved, and the refusal
    /// names the count so a reader can tell a bomb from a truncation.
    #[test]
    fn a_count_the_file_cannot_back_up_is_refused() {
        let bytes = [0u8; 16];
        let reader = Reader::new(&bytes);

        assert_eq!(
            take_count(&reader, Part::Elements, u32::MAX, 5),
            Err(LoadError::ImplausibleCount {
                part: Part::Elements,
                declared: u32::MAX,
                each: 5,
                available: 16,
            })
        );
        // Exactly fitting is fine; one more item is not.
        assert_eq!(take_count(&reader, Part::Elements, 3, 5), Ok(3));
        assert!(take_count(&reader, Part::Elements, 4, 5).is_err());
        // And the other way the check is evaded: a byte requirement that
        // overflows `usize` must refuse, not wrap into a small, plausible
        // product. `usize` is 32 bits on wasm32, which is where this is
        // reachable rather than theoretical.
        assert!(take_count(&reader, Part::Elements, u32::MAX, usize::MAX).is_err());
    }

    /// A list longer than the count field is refused rather than truncated: a
    /// truncating cast writes a file that reads back short under a checksum that
    /// still verifies.
    #[test]
    fn a_length_the_count_field_cannot_name_is_refused() {
        let mut out = Vec::new();
        let too_many = u32::MAX as usize + 1;
        assert_eq!(
            put_count(&mut out, Part::Faces, too_many),
            Err(SaveError::TooManyItems {
                part: Part::Faces,
                count: too_many,
            })
        );
        assert!(out.is_empty(), "a refused count must write nothing");
    }

    /// An arena round-trips **as an arena**: every generation, the empty slots,
    /// and the free list in its own order.
    #[test]
    fn arena_framing_carries_empty_slots_and_the_free_list() {
        let slots: Vec<(u32, Option<u32>)> =
            vec![(0, Some(10)), (3, None), (u32::MAX, None), (7, Some(20))];
        let free = vec![1u32];

        let mut out = Vec::new();
        put_arena(
            &mut out,
            Part::Vertices,
            slots.iter().map(|(g, v)| (*g, v.as_ref())),
            &free,
            |out, value| {
                put_u32(out, *value);
                Ok(())
            },
        )
        .expect("a small arena");

        let mut reader = Reader::new(&out);
        let (read_slots, read_free) =
            take_arena(&mut reader, Part::Vertices, |reader| reader.u32()).expect("its own bytes");

        assert_eq!(read_slots, slots);
        assert_eq!(read_free, free);
        assert_eq!(reader.remaining(), 0);
    }

    /// A handle keeps both halves: an index alone would resurrect every stale
    /// reference in the file the moment its slot was reused.
    #[test]
    fn an_entity_id_keeps_its_generation() {
        let mut out = Vec::new();
        put_entity(&mut out, EntityId::new(3, 9));
        assert_eq!(out.len(), ENTITY_BYTES);

        let mut reader = Reader::new(&out);
        assert_eq!(take_entity(&mut reader), Ok(EntityId::new(3, 9)));
    }

    /// Text is bytes and a length, so the empty string is a string and not an
    /// absence — `Element::set_name` distinguishes `None` from `Some("")` and an
    /// encoder that did not would round-trip a different document.
    #[test]
    fn text_round_trips_including_the_empty_string() {
        for value in ["", "Party wall", "Wand mit Öffnung", "壁", "a\0b"] {
            let mut out = Vec::new();
            put_text(&mut out, Part::Level, value).expect("a short string");

            let mut reader = Reader::new(&out);
            assert_eq!(reader.text(), Ok(value));
            assert_eq!(reader.remaining(), 0);
        }
    }

    /// Bytes that are not UTF-8 are refused rather than replaced: a name is what
    /// the user typed, and a lossy conversion changes it silently.
    #[test]
    fn text_that_is_not_utf8_is_refused() {
        let mut out = Vec::new();
        put_u32(&mut out, 2);
        put_raw(&mut out, &[0xff, 0xfe]);

        let mut reader = Reader::new(&out);
        assert_eq!(reader.text(), Err(LoadError::MalformedText));
    }
}
