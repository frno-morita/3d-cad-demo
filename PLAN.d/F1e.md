### F1e — `dump`'s feature-counter check reads the topology only … done 2026-08-13

Filed 2026-08-12 by `gegenschein.20260812-192925-909`, the session that landed
`F1d` and made `decode`'s cross-check read both halves of the file.

**The evidence, in the shipped code.**

`crate/src/persist/dump.rs#fn checks` computes the counter's verdict from the
topology alone:

```rust
let found = topo::highest_feature(topology);
```

and prints one of three sentences from it — `BEHIND — … so a load is refused`,
`next N is past M`, or `next N, nothing to be behind`. Since `F1d`,
`crate/src/persist/file.rs#pub fn decode` composes that walk with
`highest_recipe_feature` (`Option::max`) and refuses on either half.

So the diagnostic and the loader now disagree about exactly the files the
diagnostic exists for: a document whose only feature lives in a derived
element's `Recipe` — `parametric()` in `persist/tests.rs` is one — dumps as
`next 9 is past nothing`/`past 2` and then fails to open. `dump.rs`'s own module
header advertises the counter refusal as one of the things a dump explains, and
a tool that says "fine" about a file the app refuses sends the reader looking in
the wrong chunk. The `highest feature` field in the `topology` section is a
second, smaller instance: it is labelled as the file's highest feature and is
only the topology's.

**What done looks like.**

1. `checks` reports the same number `decode` refuses on — the max over the
   topology's names and every recipe in the `DOC ` chunk. The walk is already
   written and already visible: `file::highest_recipe_feature` is `pub(super)`,
   so this is a call, not a second copy (a second copy is the defect `F4d` and
   `TOOL-79` exist for).
2. The `document` half must be tolerated when it is missing: `checks` already
   takes `Option<&Document>` because `DOC` may be unreadable, and a dump of a
   file with a damaged `DOC ` chunk must still report the topology's half rather
   than fall to `unchecked`.
3. The `topology` section's `highest feature` field says which half it is
   measuring, or reports both.
4. A test in `dump.rs`'s own test module dumps a document whose only feature is
   in a recipe and asserts the report says `BEHIND` for a counter `decode`
   refuses — the two must be pinned together, or they drift again.

**What it must not do.**

- **Do not change what `decode` refuses.** `F1d` settled the rule; this row is
  the reporter catching up, and a dump that refused something `decode` accepts
  would be the same defect mirrored.
- **Do not move the walk into `doc.rs`** (owned by `TOOL-106`) or duplicate it.
- Ownership: `crate/src/persist/dump.rs` only. `file.rs`, `tests.rs` and
  `topo.rs` are not this row's.

**D12 — the extension is the same one `F1d` named.** Reading the composed value
through one accessor means a later recipe-bearing chunk (an assembly, a linked
document) reaches the dump for free, rather than needing a third site updated.
