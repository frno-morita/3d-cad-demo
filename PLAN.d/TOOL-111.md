### TOOL-111 — Fix regen.rs module header to match 7.1's shipped API — done 2026-08-12

**Evidence.**
`crate/src/model/regen.rs`'s module header still states:
> "No door in Document. Nothing can put a derived element INTO a document today ... the document-level command (add_derived_element, and the Regenerate that walks a whole document) is a row of its own."

Both `Document::add_derived_element` and `Document::regenerate` shipped in **7.1** (done 2026-08-12). The next reader of `regen.rs` is told the caller must own the element apart from the document, so a caller that already exists gets rebuilt or the row gets re-filed.

**What done looks like.**
The module header describes the current state: `add_derived_element` and `regenerate` exist on `Document`, and the regeneration pipeline they feed is the same one the header already documents for the local `Regenerate` type.

**What it must not do.**
- Change any function signatures or behaviour in `regen.rs` — this is a doc-only change.
- Introduce new types or move code across modules.

**Extension it leaves room for.**
None.
