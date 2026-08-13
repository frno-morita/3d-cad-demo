### TOOL-121 — the CPlane reads want a domain module of their own … done 2026-08-13

Filed 2026-08-12 by `nordkapp.20260812-192720-5f4`, the session that put them in
the wrong file on purpose and said so in both places.

**The evidence.** `crate-wasm/src/wasm_api/mod.rs` states the rule the split
bought (`TOOL-64`): *"A new export goes in the domain it belongs to"*, and its
own table gives `mirrors` exactly one job — "the D29 mirrors: a pure type's
JS-facing twin, `From` both ways". `5.4` added to `mirrors.rs` a
`typescript_custom_section`, a plain-object builder, a resolution helper reading
`App`, and a `#[wasm_bindgen] impl Aurora` block with two reads
(`activeCPlane`, `listCPlanes`). None of that is a mirror. It is there because
`5.4`'s `files:` column was `Toolbar.svelte`, `state.svelte.ts` and
`mirrors.rs`, and a row does not widen its column mid-session — the alternative
was `commands.rs`, which is `5.1`'s and now `2.15`'s. Both the module header and
`CPlaneKind`'s doc comment record the compromise and point here.

**Why it is worth a row rather than a note.** Two other rows reach for the same
surface: `5.3` (the grid follows the CPlane) needs the active frame's
`to_world_transform` at the boundary, and `TOOL-106` adds a second source of
named frames whose rows go through `listCPlanes`. Both would otherwise widen
`mirrors.rs` again, and `mirrors.rs` is the one boundary file every mirror-adding
row touches — which is the ownership chain `TOOL-64` split the file to break.

**What done looks like.**

1. `crate-wasm/src/wasm_api/cplane.rs` exists and holds `CPlaneSummary`, its
   `typescript_custom_section`, `CPlaneKind`, `CPlaneSummary::new`,
   `active_named_frame` and the `impl Aurora` block — moved, not rewritten.
2. `mod.rs` declares `mod cplane;`, gains its row in the module table, and its
   `pub use mirrors::{…}` list loses nothing (the two types are not in it today,
   for the ownership reason above; put them in `pub use cplane::{…}` if the file
   wants the convention kept).
3. `mirrors.rs`'s module header loses the "The one `impl Aurora` in this file"
   section, because it is no longer true.
4. **No exported signature changes.** `js_name = activeCPlane` /
   `js_name = listCPlanes` travel with the functions, so `pkg/aurora.d.ts` is
   byte-identical apart from ordering and the chrome is untouched — that is the
   test. `pnpm build:wasm:dev` then `pnpm typecheck` proves it.

**What it must not do.**

- **Not a redesign.** The resolution rule (named frames before the world frame,
  matched by index rather than by label) is `5.4`'s decision, argued in
  `active_named_frame`'s doc from `Level::frame` being `world().elevate(e)`.
  Moving code is the whole job; changing that rule is a different row and needs
  the same argument made against it first.
- **Do not fold `commands.rs`'s `LevelSummary` in.** It is a level row, not a
  frame row, and `2.15` owns that file.
- `crate/tests/purity.rs` is **not** in this row's files and does not need to be:
  it reads `BOUNDARY_MODULES`, whose entry is the `wasm_api` directory list — but
  check it, because a new file under `wasm_api/` may owe a line there
  (`boundary_modules_are_exactly_the_modules_lib_rs_gates`). If it does, that is
  a `files:` negotiation before the claim, not during.

**The extension it leaves room for (D12).** `5.3`'s grid transform and
`TOOL-106`'s stored name-to-frame map both land in `cplane.rs` as additions
rather than as another widening of `mirrors.rs`.
