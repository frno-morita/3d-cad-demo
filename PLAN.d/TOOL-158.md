### TOOL-158 -- Give Recipe's operation tag a compile-time guard: Recipe names its operation by constructor and exposes no discriminant, so Recipe::revolution saves as an extrusion with no compile error (IDEA-219) -- an accessor + match arm landed together, before any second variant exists to mis-save

Filed by eval.20260814-000000-000 on 2026-08-14 via `task.sh file` (TOOL-98).
Done by noctilucent.20260815-123205-212 on 2026-08-15.

**The evidence.** What you hit, in which file, at which line. This is what
stops the row being re-litigated as speculation later.

`crate/src/persist/doc.rs#fn put_recipe` wrote the recipe's operation tag
unconditionally as `EXTRUSION` (`0`), and its own doc comment said why that
was the one tag table in the file with no compile-time guard: `Recipe` named
its operation by constructor (`Recipe::extrusion`) and exposed no
discriminant, so a `Recipe::revolution` landing later would still compile
here and would save a revolve as tag `0` — an extrusion — which loads back as
a wrong solid (IDEA-219, rejected then only as "advice for a future row";
this row is that advice landed early, before the second variant exists).
Every other tag table in that file (`PropertyValue`, `DrawnCurve`,
provenance) is a `match` that stops compiling when a variant is added.

**What done looks like.** The observable condition, not a vibe.

- `crate/src/model/element.rs` gains a public `Operation` enum (one variant,
  `Extrusion`, for `ProfileSource`'s one-variant reason: the siblings are
  reserved rather than forgotten, and a reader that would treat a future
  operation as this one is a compile error rather than a wrong solid) and
  `Recipe::operation() -> Operation`, the discriminant the constructors
  otherwise named only by existing.
- `crate/src/model/document.rs` — the replay dispatch this row owns —
  matches on `recipe.operation()` in BOTH `regenerate_element` and
  `replace_recipe`: a second `Operation` variant is now a compile error in
  the model rather than a silent mis-replay. The `replace_recipe` match runs
  on the NEW recipe before the swap, so a profile is always resolved from
  the recipe it will be rebuilt from (a refusal costs no swap and no stamp,
  exactly as `7.3` specified).
- Tests: `element.rs`'s carrier test asserts the accessor answers
  `Operation::Extrusion`; `document.rs` gains
  `the_recipe_benches_agree_byte_for_byte`, which hand-rolls the codec's
  leading span (op tag, feature id) for BOTH recipe benches the codec serves
  and asserts the tag byte is the accessor's discriminant — with the tag
  spelled as a `match` on `Operation`, so the pin extends to a variant it
  has never seen instead of freezing today's one arm.
- `element.rs`'s `mod tests` and its `a_recipe` bench go `pub(crate)` so the
  cross-check can hold one bench against the other; nothing else widened.

**What it must not do.** Ownership boundaries, invariants in play, and any
design already ruled out, so the next agent does not re-derive it.

- **`crate/src/persist/doc.rs` is NOT owned by this row** (TOOL-236's idea
  rows and the persist family live there), so the encoder's own
  `put_u8(out, EXTRUSION)` line is deliberately untouched — the row's guard
  is that any second variant now fails to compile in `element.rs`'s
  accessor, `document.rs`'s dispatch and the new cross-check, three `match`es
  the revolution row cannot dodge; and `put_recipe`'s own doc comment
  already orders that row to add the accessor's consumer and the persist arm
  together. The constants `persist` spends the tag byte on stay its own: the
  format's numbering is not the type's.
- `regen.rs` is not owned either: its `rebuild` reads `feature()`/`sweep()`
  off the recipe, which is honest for one variant; the dispatch that must
  not mis-pair a profile with a sweep lives in `document.rs`, and that is
  the file this row owns.
- No new `Operation` variant, no `Recipe::revolution`, no change to the
  wire format or the frozen v1 fixture. `Operation` is re-exported through
  `model/mod.rs` exactly as `ProfileSource` is.

**The extension it leaves room for (D12).** Named explicitly: the second
operation. `Recipe::revolution` is already named by TOOL-155's brief (and
IDEA-219), and `geotrait.rs`/`geom/mod.rs` defer revolved surfaces, not
forget them. When it lands, the author adds the variant, one arm in
`Recipe::operation()`, one arm in `document.rs`'s two dispatches, and
`persist`'s tag arm — each a compile error until written, which is the whole
purchase. Adding an accepted form is backwards-compatible (invariant 8):
today's files decode unchanged because tag `0` still means extrusion.
