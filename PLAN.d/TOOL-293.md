### TOOL-293 -- persist: retire the stale put_recipe guard comment; unify the Operation tag table with TOOL-158's accessor

Filed by the 2026-08-16 Innovation evaluation pass (sequencing referee new task
2). Depends on TOOL-291 (both own `persist/doc.rs`; that row's codec work lands
first).

**The evidence.** `crate/src/persist/doc.rs#fn put_recipe` still carries the comment
claiming the recipe codec has "no discriminant, no compile-time guard" — but
TOOL-158 (done 2026-08-15) planted exactly that guard: `crate/src/model/element.rs#fn operation`
(`Recipe::operation()`), with compile-failing matches at the element accessor and both
document dispatch sites. TOOL-158 deliberately left the encoder line
`put_u8(out, EXTRUSION)` (in `crate/src/persist/doc.rs#fn put_recipe`) untouched because doc.rs was not its file.
The stale comment now tells the next agent the guard does not exist — precisely
the mis-signposting that wastes a session. This row is doc-plus-table cleanup:
one claim, keeps the codec window's signposts true.

**What done looks like.** The comment on `crate/src/persist/doc.rs#fn put_recipe` states the actual
invariant (one `Operation` variant = tag 0 today; the compile guard lives at
`crate/src/model/element.rs#fn operation`; a second variant is additive bytes while the
schema version is unbumped); the encoder names the tag from the same constant
the accessor uses, so the tag table exists in exactly one place.

**What it must not do.** Do not add the second `Operation` variant — that is
TOOL-294's wall recipe. Do not bump the schema version (the window is open;
additive bytes only).

**The extension it leaves room for (D12).** This row IS the D12 signpost for
TOOL-294: the wall recipe's codec arm lands where this row points.
