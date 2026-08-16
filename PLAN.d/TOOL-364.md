### TOOL-364 -- Re-export the diff vocabulary from model/mod.rs: ChangeKind, ElementDiff and ElementFate are the only public model types reachable only as model::document::, and TOOL-296 (their consumer, in crate-service) owns neither mod.rs nor document.rs -- close the same re-export seam 0.6d closed for Provenance/Placement

Filed by noctilucent.20260816-193731-caa on 2026-08-16 while landing TOOL-292,
whose files are `crate/src/model/document.rs` and nothing else.

**The evidence.** `crate/src/model/mod.rs`'s `pub use document::{...}` block is
the model layer's public vocabulary, and 0.6d exists in the graph partly because
half of `element.rs`'s public types were reachable only as `model::element::`
until it closed that seam. TOOL-292 has just re-opened it by one row's width:
`ChangeKind`, `ElementDiff` and `ElementFate` (with `Document::diff`, which is a
method and rides `Document`) are public and reachable only as
`aurora::model::document::ElementDiff`. The consumer is `TOOL-296`, which
creates `crate-service/src/diff.rs` and owns no file in `crate/src/model/`, so
the import it writes is the one this row decides.

**What done looks like.** The three names are in `model/mod.rs`'s
`pub use document::{...}` list, in the alphabetical position that block already
keeps, and `pnpm check:core` is green. One line of code; the row exists because
of who may write it, not because of its size.

**What it must not do.** Do not re-export `DiffKey` — it is private on purpose
(`document.rs` says why: which key a row matched on is reported as
`ElementDiff::body`, and the handle half is an implementation of the lineage
precondition rather than a promise). Do not touch `document.rs`: this row owns
`model/mod.rs` alone, and the module map table there is prose, not a re-export.

**The extension it leaves room for (D12).** None that is not already in
`document.rs`: the topology-taking `diff` variant named there widens `DiffKey`,
which is private, so it adds no name to this list.
