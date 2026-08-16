### TOOL-291 -- Name-keyed canonical re-encode: PersistentName-keyed document comparison primitive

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
