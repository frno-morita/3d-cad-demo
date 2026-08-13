### TOOL-127 — typed map-space point input, reserved by F7b … done 2026-08-13

Filed 2026-08-13 by `skyglow.20260813-093507-057` from `F7b`, whose brief made
map-space *input* one of two design questions to settle deliberately. This row
records the settlement: **the syntax was reserved, not accepted**, and this is
the row that adds it.

**The evidence — why it could not ship in F7b.**

F7b's owned files were `wasm_api/commands.rs`, `wasm_api/pointer.rs`,
`SnapBar.svelte` and `state.svelte.ts`. Typed point input resolves in
`crate/src/command/session.rs#fn place`, which reads a `Frame` from
`crate/src/command/parser.rs#pub enum Frame` — and neither file was F7b's.
`crate/src/command/parser.rs` is `1.0`'s, and its grammar note states plainly
that a prefix is only a prefix when something numeric follows it: adding `m`
is an **accepted syntax**, which D12 says cannot be withdrawn, so it had to
be chosen deliberately rather than shipped from a row that could not test it.
The third file, `crate/src/command/acquire.rs#pub struct Readout`, is where
the map-space readout belongs if the bar should show the *typed* frame — D40
says that logic is pure and host-tested, and the wasm boundary is not.

**What done looks like.**

1. `parser.rs` gains a third `Frame` variant — `Map`, prefix `m` — so
   `m512400,6179900` lexes as a point in the projected frame. The prefix is
   free today (`m` resolves no command by prefix at the point grammar; the
   lexer only sees it before a number).
2. `crate/src/command/session.rs#fn place` resolves `Frame::Map` through the document's
   georeference (`MapConversion::model_from_map`), which means the session
   gains read access to the georef the same way `1.7` gave it the display
   unit — pushed in per event by `App::dispatch`, the one path that hands
   text to the parser. A `Map` input with no georeference is refused with a
   sentence saying so, not resolved against an identity.
3. `acquire.rs`'s `Readout` (or a sibling) states the typed frame, so the
   status bar confirms an `m`-point in the numbers the user is typing, for
   `1.9`'s reason: a readout that disagrees with the keyboard confirms the
   wrong pick.
4. The readout field crosses `wasm_api/pointer.rs` — which this row
   deliberately does **not** own, because `TOOL-124` (unblocked by F7b)
   claims it with no ordering between them. Whichever of the two lands second
   carries the field; if this row is second, add
   `crate-wasm/src/wasm_api/pointer.rs` to its `files` at claim time (TOOL-124
   will be done by then, and a done row orders by construction).
5. Tests: the round trip — `m<E,N>` typed lands within the georef's own
   round-trip tolerance of the model point `model_from_map` states, under a
   rotated and scaled conversion, and the refusal with no georef says
   "SiteLocation" in the sentence.

**What it must not do.**

- **Do not read a bare large coordinate as map-space.** A 6 500 000 typed
  with no prefix is a model-space point today, and reinterpreting it by
  magnitude is the one change that silently re-reads every existing input —
  the failure `parser.rs`'s "accepted syntax cannot be removed" note exists
  to prevent. The prefix is the whole point.
- **Do not store projected coordinates in the model.** D8 is explicit: the
  conversion happens at the input boundary and the model coordinate stays in
  the ±1e4 m band. `model_from_map`'s own doc comment states the round-trip
  cost (error four orders above the 1e-7 m linear tolerance at a 1e6 m
  easting), which is the accuracy accepted by typing in projected space at
  all — the row's tests should say so.
- **`@` stays reserved** (`crate/src/command/parser.rs#const RESERVED_LEADING`):
  AutoCAD's relative spelling is a different reservation and this row does not
  spend it.
- Do not widen `Frame` for polar input without deciding what `m5<45` means —
  refusing it (as this row should, at first) is additive; accepting it is the
  hard-to-withdraw direction (D12).

**The extension it leaves room for (D12).** A `Map` frame is where a CPlane
named in the CRS, a setout export and a surveyor's datum shift all arrive —
each named in `PLAN.d/F7b.md`'s extension note. None of them is this row.
