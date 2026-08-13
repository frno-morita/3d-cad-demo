### TOOL-119 — fold the stored named-frame map into `Document::from_parts` … done 2026-08-13

Filed 2026-08-12 by `skyglow.20260812-192757-f1f`, finishing `TOOL-106`. This is
the one done-condition that row could not meet, and the reason is ownership
rather than design.

**The evidence.**

`PLAN.d/TOOL-106.md`'s third done-condition asks that `from_parts` take the
stored-frame map as a parameter, "so a later field is a compile error there and
not a silent drop" — `F1b`'s fix for the defect `3.5` left, where the curve
arena was defaulted in that constructor and a save/load cycle dropped every
drawn curve without a word.

`Document::from_parts` has three callers:
`crate/src/persist/doc.rs#pub(super) fn decode` (the only production one) and
two fixture builders in `crate/src/persist/tests.rs`. That second file was
claimed by `F1d` ninety seconds after `TOOL-106` was, so widening the signature
would have broken a file under a live foreign claim. `TOOL-106` therefore
defaults `stored_frames` empty in `from_parts` and fills it immediately
afterwards through `Document::store_frame` — the shape the relation halves and
an element's level already have in `decode` — and leaves the note in that
constructor's doc comment.

**What done looks like.**

1. `Document::from_parts` takes the map as a parameter; the default and the
   "two fields that arrive after this call" section of its doc comment shrink
   to the relations alone, which genuinely cannot be passed (they need the
   document to exist).
2. `crate/src/persist/doc.rs#pub(super) fn decode` hands it over at construction
   instead of looping afterwards. The block is still read from the **end** of
   the payload, so the read has to be hoisted above the `from_parts` call — the
   relation halves buffer into a `Vec` first, or the frames are read into one.
3. The two fixture builders in `crate/src/persist/tests.rs` pass
   `BTreeMap::new()`, and at least one of the representative documents in
   `representative()` carries a stored frame, so the shared round-trip and
   determinism sweeps cover the block that `persist::doc`'s own tests cover now.
4. `pnpm test:core` green, and `this_build_still_writes_the_frozen_fixture`
   still passes — an empty map must keep writing **no** bytes.

**What it must not do.**

- **Do not change the byte format.** The trailing-block layout, the ascending
  name order, the refusals and the "absence spells empty" rule are **D85** and
  are not this row's to revisit; this row moves where a decoded value is handed
  over, nothing else.
- Do not delete `persist::doc`'s test module in favour of `persist/tests.rs`:
  the codec's own refusals are tested next to the code that makes them.
- Ownership: the three files above. `crate/src/persist/error.rs` is not needed —
  `Part::NamedFrame` already exists.

**Ordering.** It depends on `F1d` (which holds `crate/src/persist/tests.rs`) and
on `TOOL-113` — the last of the Phase 7 rows queued over
`crate/src/model/document.rs` (`7.3` → `TOOL-112` → `TOOL-113`). Both edges are
there so nothing else is mid-flight in either file: this row is a cleanup with
no deadline, so it goes last rather than making four other rows wait on it.

**The extension it leaves room for (D12).** None beyond `TOOL-106`'s: an entry
stays a name plus a frame, so a per-frame provenance (Phase 7 regeneration's
shape) is still additive after this.
