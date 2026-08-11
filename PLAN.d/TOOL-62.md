### TOOL-62 — `MIRRORS` does not name every mirror (filed by `F5b`, 2026-08-09) … done 2026-08-11

**Evidence.** `crate/tests/purity.rs#const MIRRORS` is documented as the
executable list of D29 mirrors — "**Adding one is adding a row here**" — and it
holds five. `crate/src/wasm_api.rs` has eight annotated types that mirror a pure
declaration one-for-one. Three are absent:

- `crate-wasm/src/wasm_api/mirrors.rs#pub enum PromptKey`, mirroring
  `crate/src/command/session.rs#pub enum Key`, unlisted since `1.3` shipped the
  check — the module header of `purity.rs` even names `Key` as one of the three
  `1.3` mirrored, so the prose and the constant already disagree;
- `crate-wasm/src/wasm_api/mirrors.rs#pub enum LayerPolicy` and
  `crate-wasm/src/wasm_api/mirrors.rs#pub enum PlanCoordinates`, mirroring
  `crate/src/persist/export/dxf.rs#pub enum LayerPolicy` and
  `crate/src/persist/export/dxf.rs#pub enum PlanCoordinates`, added by `F5b`,
  which does not own `purity.rs`.

`crate-wasm/src/wasm_api/mirrors.rs#pub enum GumballHandle` and
`crate-wasm/src/wasm_api/mirrors.rs#pub enum Adopt` are **correctly** absent and say so in
their own doc comments — a composition over two pure enums, and a boundary-only
type with no pure declaration. Do not add them.

**What this costs.** Exactly what D29's bill describes: a **renamed** or
**reordered** variant is invisible. `PlanCoordinates` is the sharp case, because
its discriminants are the JS ABI and its two values are not interchangeable —
swapping `Local` and `Site` in Rust turns every DXF the menu writes into a
refusal on an ungeoreferenced document, or worse, silently exports site
coordinates where the user asked for local. The compiler sees none of it; the
exhaustive `From` matches catch only an *added* variant.

**What done looks like.** Three rows in `MIRRORS`, the count updated, and
`every_mirror_matches_the_pure_type_it_mirrors` green — it compares members
after `MIRROR_TYPE_RENAMES`, and all three keep their pure spellings, so no
rename line is owed. Check the header's prose list while you are there: it is
what made this gap findable.

**Must not.** No new `crate/tests` file (`SETUP-3`'s under D31), and do not
touch the file's other three checkers (`TOOL-12`'s invariant 1, `TOOL-23`'s f32
scan, `TOOL-29`'s D40 legs). Do not "fix" the drift check by deriving the list
from the source: the constant is deliberately literal text (D24's reason), and
the anti-vacuity assertion is what turns a stale entry into a failure.

**D12 room.** None claimed. If a *fourth* mirror lands before this row does, it
is a fourth line in the same list, not a redesign.

