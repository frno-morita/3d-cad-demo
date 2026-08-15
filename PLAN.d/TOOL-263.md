### TOOL-263 -- Persist the contour view settings (index cadence + interval) to DOC under schema v4, so a saved document reloads its contour weight — the from_parts reset TOOL-175 recorded is the seam; a migration arm reads v3 as the (5, 1.0) default

Filed by bowshock.20260815-110537-0d2 on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `TOOL-175` stored the contour view settings
(`index_every`, `interval`) in the `Document`, behind
[`Document::set_contour_index`](crate/src/model/document.rs#pub fn set_contour_index),
and deliberately did **not** persist them: it followed the
[`Document::sections`](crate/src/model/document.rs#pub fn sections) precedent,
where a document field rides the `Snapshot` (undo restores it) but
[`Document::from_parts`](crate/src/model/document.rs) resets it on load. So
today a saved-and-reloaded document comes back with the `(5, 1.0)` default and
the index weight recomputed against that — a document whose contours were
minted at a different interval reads them with the wrong band. The reset is
the named seam: `from_parts` sets `contour_index: (5, 1.0)` with a "not
persisted" comment, exactly as it does `sections: Vec::new()`.

**What done looks like.** The settings ride the DOC chunk: two small values
(`index_every: u32`, `interval: f64`) appended to the document settings block
in `crate/src/persist/doc.rs`, written by `encode` and read by `decode`,
gated on a schema bump to v4 in `crate/src/persist/head.rs`
(`SchemaVersion::CURRENT` 3 → 4). A **migration arm** reads a v3 file as the
`(5, 1.0)` default (the honest "the format had nowhere to put it" reading,
the same shape as the v2 georef datum arm), and `from_parts` stops resetting
the field and takes it from the decoder. `crate/src/persist/error.rs` gains
whatever `LoadError` a malformed block needs; `crate/src/persist/tests.rs`
round-trips a document with a non-default setting and asserts the weight
survives. The DOC determinism invariant (equal documents encode to identical
bytes, §4.3.1) is kept: two `f64`/`u32` writes in a fixed position.

**What it must not do.** Not a per-curve weight: the weight is derived from
each contour's own z at draw time (TOOL-175's design), and this row persists
only the two *view* numbers the derivation needs — never a per-curve mark,
which would be a schema change per curve and the wrong granularity. Not a
v3-in-place edit: the settings block has no room, and an appended field under
a v3 head is the "write v4 bytes under a v3 head" failure `encode`'s own doc
states — the bump is the whole point. The overlap waivers this row carries
are for the DOC schema singleton: `SchemaVersion::CURRENT` is one value, so
two persist rows cannot be dependency-ordered against each other honestly —
this bump must be sequenced by the user against whichever of
TOOL-156/158/195/196/203/206/211/216/217 lands a schema touch first, not
implied by an edge.

**The extension it leaves room for (D12).** The `sections` list is the other
`from_parts`-reset field, and a v4 schema is exactly the bump its own
follow-up needs — if this row lands first, the sections persist arm rides the
same v4 decoder branch for free; if sections lands first, this rides it. Named
so the two rows are not two bumps where one does.
