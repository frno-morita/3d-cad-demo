### TOOL-291 -- Name-keyed canonical re-encode: PersistentName-keyed document comparison primitive ... done 2026-08-17

Filed by the 2026-08-16 Innovation evaluation pass (kernel referee row 2; the
equality primitive TOOL-296's diff and §7.2's content addressing both need).

**The evidence.** Generational ids are stable across save/load by CONSTRUCTION
(`crate/src/persist/wire.rs#fn put_arena`/`crate/src/persist/wire.rs#fn take_arena` write slot generation
positionally, consumed by the DOC/TOPO codecs `persist/doc.rs` and
`persist/topo.rs`) — but entities are written in arena-slot
order, so a handle in a saved file is its slot index. CONCRETE COUNTEREXAMPLE
to ElementId-keyed diffing: lineage saves A and B where the middle save deleted
and re-minted one element shift subsequent slots; A's wall at slot 7 and B's
IDENTICAL wall at slot 8 have different ElementIds and different bytes, so
positional keying reports the unchanged wall as removed+added — on exactly the
input class the diff claims to serve (a linear lineage, so `--any` never fires).
The honest v1 key is the solid's body `PersistentName` (`crate/src/kernel/topo/id.rs#enum NameRole`'s
`Body` on the FeatureId; `crate/src/kernel/topo/name_index.rs#fn solid`): minted once
at birth, preserved by every rebuild (proved, `crate/src/model/regen.rs#fn a_rebuild_keeps_every_name_and_no_handle`), adopted on
load (`persist/file.rs` — the feature-counter cross-check walk). Canonical-bytes is a tested invariant
(`container.rs` round-trip payload tests, `bytes.rs` module docs §4.3.1, `crate/src/persist/tests.rs#fn equal_snapshots_encode_identically`), so re-encode-and-compare is
well-founded. Same name + same bytes = unchanged; same name + different bytes =
geometry-changed; name in one file only = added/removed.

**What done looks like.** A re-encoder producing a name-keyed map from body
PersistentName to canonical bytes for a decoded `Topology`/`Document`, with
tests including the deletion-shift counterexample above (must report the wall
UNCHANGED).

**What it must not do.** Do not attempt tolerance-based semantic comparison —
that is the named extension, not this row. Do not key on ElementId or arena
position (the refuted design). Property/level/placement comparison lives in the
DOC chunk, not here — TOOL-292 owns the semantic pairing layer.

**The extension it leaves room for (D12).** Tolerance-based geometric compare
and §7.2 content addressing both consume the name-keyed map.

**What landed (2026-08-17).** `canonical_bodies(&Topology) ->
Result<CanonicalBodies, CanonicalError>` in `crate/src/persist/topo.rs`, with
`CanonicalBodies::{bytes, names, len, is_empty, compare}`,
`BodyDelta::{Unchanged, GeometryChanged, Added, Removed}` and
`CanonicalError::{AliasedName, Dangling, Refused}`. Twelve host tests in the
file's own `canonical_tests` module; `check:core` green on all four legs, 2070
lib tests (2 ignored).

Five decisions the brief left open, and one correction it asked for.

1. **The bytes are HANDLE-FREE, and that is the whole mechanism.** Re-encoding a
   solid with the existing `put_solid` would not have worked: `put_entity` writes
   a slot index and a generation (§4.3.5 requires it), so the saved bytes of an
   untouched body move when its entities move. Instead each body's closure is
   emitted as three name-keyed tables — vertices (name, point), edges (name, both
   endpoint NAMES, curve), faces (name, surface, orientation, loops) — and every
   reference is a `PersistentName`: a loop names the edges it walks, a shell names
   the faces it bounds. Nothing is lost by inlining, because a name is the
   identity: two references to one name are two references to one entity, which
   is what a shared edge means.
2. **Set-vs-sequence is decided per container, from `validate`'s own reading.** A
   shell's faces, a face's holes and a solid's voids are emitted sorted by their
   canonical bytes (each member is read against the others, never in stored
   order); a loop's uses are a CYCLE — closure is checked to
   `(index + 1) % len` at `crate/src/kernel/topo/validate.rs#fn check_face` — so
   the walk is rotated to its lexicographically least rotation, while direction
   is kept because a reversed loop bounds the other side. Without this, a rebuild
   that emitted one shell's faces in another order would read as changed.
3. **An aliased name refuses the WHOLE map, rather than dropping a body.** A
   partial map reads as "body added" or "body removed" to `compare`, which is the
   exact false verdict this primitive exists to prevent, so
   `CanonicalError::AliasedName` names the body and the name and returns nothing.
   Two entities of one kind under one name is what
   `crate/src/kernel/topo/name_index.rs#fn collisions` reports and what
   `NameIndex::solid` declines to choose between; this is the same answer in the
   shape a comparison needs. Nothing else is validated here — a dangling handle
   is `CanonicalError::Dangling` with the entity named, and `decode`'s own
   `validate_solid` pass is what stands behind a caller comparing two files.
4. **It is a comparison form, not a file format.** Nothing decodes these bytes:
   there is no `take_*` half, no chunk carries them, and no `SchemaVersion`
   governs them — so the layout can change without touching a released file, and
   the field order is its own rather than `put_face`'s. It is still built from
   the module's existing writers, because §7.1's rule is that ONE representation
   of the format exists.
5. **`doc.rs` was in the row's files and is untouched, deliberately.** The
   DOC-side compare (properties, levels, placement, class) shipped with TOOL-292
   as `Document::diff`, and a second copy here would be the drift TOOL-115's
   header warns about. This row is the geometry half only: TOOL-292's pairing
   says WHICH two bodies to compare, `compare` says whether they are the same
   one.

**The correction (`IDEA-283`, and TOOL-292's own point 4).** The brief's mandated
fixture — "A's wall at slot 7 and B's IDENTICAL wall at slot 8" after a middle
save deleted and re-minted an element — is **unreachable**, and the session
verified it rather than taking it on trust: `crate/src/model/store.rs#fn remove`
tombstones the slot in place and pushes its index to a free list, and
`crate/src/persist/wire.rs#fn put_arena` writes every slot (the empty ones
included) plus that list, so no save shifts a neighbour. Two tests carry the
outcome: `deleting_one_body_re_seats_nothing_else` shows the survivor keeping its
slot AND its bytes across a delete (the corrected form of the mandated fixture),
and `a_rebuild_that_re_seats_every_slot_re_encodes_to_the_same_bytes` is the
REACHABLE version — a feature rebuilt into fresh slots, where `encode`'s bytes
differ (asserted, so the test cannot pass vacuously) and the canonical bytes do
not. `IDEA-283` can be settled by whoever next passes the queue.

**The seam left for the next row.** `canonical_bodies` and its types are
`pub(crate)` and carry `#[allow(dead_code)]`: `crate/src/persist/mod.rs` is not
this row's file, so the one `pub use` line that makes the primitive reachable
from `crate-service` (TOOL-296's driver) is filed as **TOOL-425**, which also
drops the allows. The host clippy leg (`--all-targets`) sees the tests and is
satisfied; the wasm32 leg compiles the library alone and is what the allows are
for — measured, not assumed.
