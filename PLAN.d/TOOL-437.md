### TOOL-437 -- put_element must not write a derived element's solid: 7.2's wire design is recipe-and-no-solid, but the encoder writes the in-memory solid its own decoder refuses (DerivedGeometry) -- so no save of a parametric element (Box Parametric=Yes) round-trips today, the seat's save path included; TOOL-295's run refuses Parametric= at the save until this lands (its derived-not-savable refusal lifts then), and the fix is the encoder writing no solid for a derived element (the recipe already rides inside the provenance arm), which is also what makes a loaded parametric document re-savable at all

Filed by umbra.20260818-054405-8aa on 2026-08-18 via `task.sh file` (TOOL-98)
while finishing TOOL-295, which met the hole at its own save and refused
loudly rather than write a file nothing re-reads.

**The evidence.** `crate/src/persist/doc.rs#fn put_element` writes
`element.solid()` for every element, derived included; the same file's decode
arm (`take_element`, the `DerivedGeometry` map) refuses a solid attached to a
derived element, with the note "a derived solid is regeneration's to write …
Nothing can write such a file today (see `put_element`)". The note is wrong
today: `Box Parametric=Yes` at the seat mints a derived element *with* its
solid (boxes.rs's derived twin), so a save writes exactly the file decode
refuses. Measured end to end by TOOL-295's `run`: replay a script minting a
parametric box over a blank document, encode, re-open — `LoadError::
DerivedGeometry`. `crate/src/command/tools/boxes.rs`'s own module docs state
the design the encoder must honour: "a persisted derived element … (`7.2`
stores the recipe and no solid)".

**What done looks like.** `put_element` writes no solid for a derived
element (the recipe already rides inside the provenance arm, so the record
loses nothing); a host test round-trips a document holding a derived element
with a built solid — encode → decode → the element arrives derived, with its
recipe, and `solid() == None` — and `validate` accepts the re-opened file.
TOOL-295's `derived-not-savable` refusal in `crate-service/src/run.rs` lifts
(its test `a_parametric_mint_is_refused_until_the_format_carries_it` inverts).

**What it must not do.** Do not relax the decoder's `DerivedGeometry` refusal
— it guards a hand-edited file, which is §4.3.3's whole point. Do not strip
solids in `Document`/`Element` mutators: the in-memory derived solid is
regeneration's own product and must exist at the seat; the format's
recipe-only rule is the *encoder's* to honour. Do not touch TOPO chunk
ownership (TOOL-421/TOOL-425's seam): an orphaned solid in TOPO is the other
half of this fix only if the encoder's `put_element` change leaves one —
decide there, in this row, with the measurement.

**The extension it leaves room for (D12).** None — this is a defect repair,
not a design fork. The follow-up it *unblocks* is the seat-side hydration on
load (a decoded parametric element arrives with no solid, and the seat's
`adopt_file` never regenerates, so it renders empty until the first
`replace_recipe`) — that row belongs to whoever owns `wasm_api/document.rs`.
