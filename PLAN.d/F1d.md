### F1d — the feature-counter cross-check ignores a recipe's `FeatureId` — done 2026-08-12

Filed 2026-08-12 by `tromso.20260812-164737-5c3`, the session that landed `7.2`
and put the first `FeatureId` into the `DOC ` chunk.

**Evidence, in the shipped code.**

`crate/src/persist/file.rs#pub fn decode` cross-checks `HEAD`'s counter against
**the topology only**:

```rust
if let Some(found) = topo::highest_feature(&topology) {
    if head.next_feature <= found { return Err(LoadError::FeatureCounterBehind { .. }); }
}
```

`crate/src/persist/topo.rs#pub(super) fn highest_feature` walks
`PersistentName`s in the topology arenas. Since `7.2`, a **second** place in the
file carries a `FeatureId`: a derived element's
`crate/src/model/element.rs#pub struct Recipe`, written by
`crate/src/persist/doc.rs#fn put_recipe` and read back verbatim (§4.3.5 — the id
is adopted, never reissued, because every name a rebuild mints is derived from
it).

So a file whose recipe names a feature at or past `head.next_feature` loads
clean today. The first regeneration of that element then mints
`PersistentName`s that already name entities — the **silent** corruption of the
one thing that survives a rebuild (PERSISTENCE.md §2), which is precisely what
`LoadError::FeatureCounterBehind` exists to prevent and why the counter is
cross-checked rather than trusted. The bytes are hostile input by §4.3.3, so
"nothing we write does that" is not the standard the check is held to — the
topology arm is not held to it either.

**What done looks like.**

1. The cross-check covers every `FeatureId` in the file: the topology's names
   **and** every recipe in the document, combined with `Option::max` so one
   refusal covers both halves.

   **The walk belongs in `file.rs`, not beside `topo::highest_feature`**, and
   that is an ownership fact rather than a taste: `crate/src/persist/doc.rs` is
   `TOOL-106`'s, and giving this row that file would make two rows queue for it
   for `TOOL-106`'s whole life. Nothing is lost — a document's recipes are
   reachable through public accessors (`Document::elements`, `Element::recipe`,
   `Recipe::feature`), so no `pub(crate)` door is needed. Moving it next to the
   topology's walk is free once `TOOL-106` lands, if anyone still wants the
   symmetry.
2. `LoadError::FeatureCounterBehind` is reused as-is: the refusal a user reads
   is the same sentence whichever half of the file was ahead, and its two
   numbers still say everything. No new variant.
3. A test in `crate/src/persist/tests.rs` beside
   `a_feature_counter_behind_the_file_is_refused`: a document holding a recipe
   whose feature is `head.next_feature` is refused, and one at
   `next_feature - 1` still loads. `parametric()` is the fixture — its
   `RECIPE_FEATURE` is deliberately a large distinctive number, so the test
   stamps the head rather than the recipe.

**What it must not do.**

- **Do not renumber anything on load.** §4.3.5 forbids remapping ids, and a
  decoder that "fixed" a recipe's feature would rename every face of the solid
  the next rebuild produced — the exact failure the check is about.
- **Do not push the counter up to fit the file.** `HEAD` is what the session's
  issuer will mint from; raising it silently accepts a file that is wrong about
  its own history.
- Ownership: `crate/src/persist/file.rs`, `doc.rs` and `tests.rs`. Not
  `head.rs` (no new field, no schema change), not `model/`.

**D12 — the extension is the second recipe-bearing chunk.** The composition is
`max` over one `Option<u32>` per chunk, so a later chunk that carries features
(an assembly, a linked document) adds a term rather than a new rule.
