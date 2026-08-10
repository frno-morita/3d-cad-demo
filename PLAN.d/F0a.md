### F0a — colour and label move model-side (filed 2026-08-08, done 2026-08-08)

**Evidence.** P5, PERSISTENCE.md §2: object colour and label live only in
the render mirror (`DocumentSolid` in `wasm_api.rs`), so the first save
would silently drop them. `crate/src/model/element.rs#pub struct Element`
already carries an optional name.

**What done looks like.** `Element`'s name documented as the label's single
source of truth (the JS-side duplicate dies at `F2`, not here). `Element`
gains a colour override: `Option<[u8; 4]>` — bytes, not floats: exact
equality, deterministic encoding, and colour is not geometry, so invariant 2
does not apply — with accessors in the file's existing style, documented as
an **override channel, never final authority**, exactly the rule D20 wrote
for `visible`, so Phase 7 materials layer on additively.

**Must not.** Do not wire the renderer or `wasm_api.rs` to read it — the
mirror sync is `2.3`-shaped work, and `2.3` now depends on this row. No
visibility (that is `2.3`'s), no materials, no per-face colour.

**D12 room.** Phase 7 resolves appearance from layered channels; this field
is one channel and its doc says so.

**What shipped, and the one thing P5 did not say (D51).** The field is
`crate/src/model/element.rs#pub const fn color_override`, exactly P5's
`Option<[u8; 4]>`, with `set_color_override` beside it and `name` /
`set_name` re-documented as the label's single source of truth — stored
verbatim, with `None` and `Some("")` distinct, because an encoder that
conflated them would round-trip a different document. **P5 fixed the storage
and not the meaning**, so `D51` pins the bytes as non-premultiplied sRGB with
a linear alpha and the accessor's name as the D20 override-channel form. Six
tests: nothing is coloured unless coloured, every byte of every channel
survives positionally, one unit of any channel makes the element `!=` (which
is what a snapshot-based undo reads), colouring touches nothing else and
clearing restores exactly, and a derived element recolours without exploding.

**Still nothing reads it, by design.** No consumer was wired and none is
scheduled by name: `2.3` mirrors `visible` and `F2` re-syncs the object list,
and neither row's brief mentions colour. Whoever claims either decides
whether the second display channel rides the same descriptor — it is one
mirror refresh, and a refresh that learns one channel and not the other is
the duplicate-record bug `2.3` exists to avoid.

