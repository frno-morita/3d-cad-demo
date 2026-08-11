### PERF-2 — a `Document` revision stamp, so the frame key stops reading geometry (filed by `PERF-1`, 2026-08-11)

**Evidence, measured.** `PERF-1` landed the frame key that decides whether the
overlay is rebuilt. Every leg of it is O(1) — a stamp on `Topology`, a stamp on
`ObjectStore`, a handful of session scalars — except one: `Document` carried no
revision stamp, so `overlay::digest_curves` (deleted by this row; the key is
assembled in `crate-wasm/src/wasm_api/draw.rs#fn overlay_key`) folded
**every point of every drawn curve** into the key on every idle frame. At the
brief's own scale (`cargo test --release --manifest-path crate/Cargo.toml --lib
-- --ignored --nocapture what_an_idle_frame_costs`, 2 000 objects) the key costs
**10.7 µs** per frame with 50 ten-point curves and **30 ns** with none. The
whole of that difference is this row.

It is not only the frame's cost. `crate/src/geometry/draw.rs#pub fn
adopt_document_solids` has named the same missing stamp as its own mitigation
since `3.7` — it rescans every element after every completed command — and
`crate-wasm/src/wasm_api/app.rs`'s `saved` field names it a third time, for `F3b`'s
"is this modified?" deep `Snapshot` comparison.

**What done looks like.** [`Document`] carries a monotonically bumped revision,
in the shape `Topology::topology_revision` already sets: **every mutator that
lands bumps it, a refused one does not, `PartialEq` ignores it** (a decoded
document must compare equal to the one it was saved from, or `F3b` reports every
loaded file dirty — see `Topology`'s hand-written `PartialEq` and the test
`equality_is_content_and_ignores_the_revision`). `digest_curves` is then deleted
and its call site in `App::overlay_key` becomes one more `u64` in
`OverlayKey`, which already has room for it — the type is three fields precisely
so a third stamp is a field rather than a redesign. Re-run the measurement above
and put the new key figure in the session entry.

**What it must not do.**

- **No second stamp trying to be per-entity.** One number for the whole
  document, exactly as `Topology`'s is: a stamp that said *which* curve changed
  would be a second index to keep in step, and nothing needs it.
- **Not persisted.** It describes this session's edits, not the document; a
  decoder starts a fresh value at 0 (`F1`, PERSISTENCE.md §4.3).
- **Do not widen the key's contract.** `OverlayKey` stays "what the producers
  read"; `App::overlay_key`'s comment list is the contract, and swapping a
  digest leg for a stamp leg must leave every other entry alone.
- **Do not touch `Topology` or `ObjectStore`.** Their stamps are `PERF-1`'s and
  are done; this row is the third one only.

**Done, 2026-08-11 (`sunpillar.20260811-175359-d70`).** The stamp is
`crate/src/model/document.rs#pub const fn document_revision`, bumped by every
mutator that lands — the three `_mut` borrows included, because what a caller
does through one is not observable from the document and `curve_mut` moving a
polyline's points **in place** is exactly the edit the key must not miss. Equality
is hand-written and ignores it. `digest_curves` is gone and `OverlayKey` carries
a fourth field. Re-measured, same command, same scale: the key went from
**10.7 µs** to **27 ns** per idle frame at 50 curves, against **25 ns** over a
curveless document — the two now agree, which is the measurement that the frame
no longer reads the model.

**The row's file list was amended mid-session**, on the user's decision, to add
`crate/src/geometry/draw.rs`: the benchmark quoted above is `PERF-1`'s and lives
there, so deleting `digest_curves` and widening `OverlayKey::new` could not
compile without it. No live claim or other row held that file. Its two key loops
now run 200 000 samples rather than 20 — at tens of nanoseconds, 20 samples
measured `Instant`'s resolution and swung 2× between runs.

**D12 room.** `adopt_document_solids`'s per-command rescan is the second
consumer, and it is deliberately *not* in scope here: this row lands the stamp
and moves the frame key onto it, leaving the scan's own skip to whoever measures
that it matters. Leave the accessor named `document_revision` (not `revision`)
for the reason `topology_revision` carries: the three will be read side by side
in one key, and a bare `revision` in that list says nothing.
