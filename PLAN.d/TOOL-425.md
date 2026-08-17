### TOOL-425 -- Export the name-keyed canonical re-encode from persist: one pub use in persist/mod.rs for canonical_bodies/CanonicalBodies/BodyDelta/CanonicalError, and drop TOOL-291's dead_code allows -- TOOL-296's driver is in crate-service and cannot reach a pub(crate) item

Filed by sunpillar.20260817-201150-deb on 2026-08-17 via `task.sh file` (TOOL-98),
at the end of TOOL-291.

**The evidence.** TOOL-291 landed `canonical_bodies` and its three types in
`crate/src/persist/topo.rs`, and they are `pub(crate)`, because `mod topo;` is
private inside `persist` and `crate/src/persist/mod.rs` — the file holding every
`pub use` of the module's surface — was **not** in TOOL-291's files column.
`TOOL-296` (aurora-service diff) lives in `crate-service`, a separate crate, and
cannot see a `pub(crate)` item at all: without this line the primitive is
reachable only from its own tests. The same visibility gap forced
`#[allow(dead_code)]` onto each item — measured, not assumed: with the allows
removed, `cargo clippy -p aurora-kernel --lib` reports "struct
`CanonicalBodies` is never constructed" plus four more, which is exactly the
shape of `done`'s wasm32 leg (it compiles the library WITHOUT `--all-targets`, so
the tests that use these items are not built). `TOOL-364` is the same class of
row for the model half of the vocabulary and is the precedent for pricing it
separately.

**What done looks like.** One `pub use topo::{BodyDelta, CanonicalBodies,
CanonicalError, canonical_bodies};` (order as rustfmt wants it) beside the
existing `pub use` block in `crate/src/persist/mod.rs`, the six
`#[allow(dead_code)]` attributes and the paragraph of the section comment that
explains them removed from `crate/src/persist/topo.rs`, and `check:core` green on
all four legs — the wasm32 leg is the one that proves the export did the job,
since it is what the allows were standing in for. Add the module-header line
`persist`'s doc comment owes a new public surface (the four properties list names
what crosses the boundary).

**What it must not do.** Do not widen the surface while you are there: the
canonical form is deliberately write-only (no decoder, no `SchemaVersion`), and
exporting a `take_*` half or a hash type is a different row's design decision —
§7.2's content addressing is TOOL-291's named D12 extension, not this line's. Do
not re-export the private byte writers (`put_name`, `put_surface`) — one
representation of the format is §7.1's rule. Do not touch `topo.rs`'s codec arms
or its tests; the only edit there is deleting attributes.

**The extension it leaves room for (D12).** `TOOL-296`'s driver consumes the
exported name (that is the point), and the tolerance-based geometric compare
TOOL-291 names as its extension re-exports through the same line rather than
adding a second one.
