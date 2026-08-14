### F9d — Terrain import commands and wasm API (the user-facing whole) … done 2026-08-14

**Evidence.** The user asked (2026-08-13) for ground elevation of a real area
"in the model". Everything under this row — F9a kernel, F9b importer, F9c
model — is invisible until a user can *do* it. This row is the chrome: the
command and the wasm API that turn the three layers into an imported terrain
element.

**Depends on.**

- `F9c` — supplies the element class and the datum-resolution rule this row
  applies.
- `F8` — owns `FileMenu.svelte` and `state.svelte.ts`, where the file-picker /
  import-dialog seam lives. This row **consumes** that seam rather than
  duplicating it: F8 is the lineage-browser work on the same files, and two
  rows editing the dialog at once is exactly what lint forbids. If F8's
  landed shape does not expose a file-pick hook, extend *its* brief, do not
  fork the dialog here.
- `6.0a` — owns `crate-wasm/src/wasm_api/commands.rs` (the command registry
  every command row touches). Ordering past it keeps the registry edits
  sequential.

**What to build.**

- A `wasm_api` import entry point (in `objects.rs`, beside the existing import
  record machinery at `crate-wasm/src/wasm_api/objects.rs#IMPORT_SUMMARY_TS` that already reports "what one
  import brought in, and what it did not"): takes the DEM bytes the chrome
  read from a user-picked file, plus the document's georef, runs F9b's reader,
  applies F9c's datum resolution, and mints the **Authored `Site` element**
  whose solid is the F9a heightfield — windowed/decimated to the site bbox the
  user chose. **D88 settles the provenance question this brief originally got
  wrong**: the Site is Authored, attached through the existing public solid
  setter — no `Recipe` variant, no third provenance door, and `set_solid`'s
  Derived refusal is never in play. The D25 provenance story lives in the
  import record (the bullet below), not in the element's provenance flag; a
  later `Recipe::heightfield` migration is not foreclosed (D88).
- A command (`commands.rs`) driving the same flow for the command line,
  consistent with how F7b's SiteLocation asks its questions.
- The model origin passed to `into_heightfield` comes from
  `DemGrid::resolve_model_origin` (**TOOL-140**, done 2026-08-13): the
  document's georef eastings/northings when one exists, re-anchor to the
  window's SW corner when it does not — and a window placed outside the D8
  ±1e4 m band refuses (`DemImportError::OutsideModelDomain`), which the
  import record surfaces, never clamps. See the policy section of
  `crate/src/persist/import/dem.rs`'s module header.
- The import *record* the chrome shows — what came in, what datum was assumed,
  what was refused — via the existing import-record shape, never a silent
  partial.
- Chrome-side (only if F8's seam requires a touch this row cannot avoid):
  minimal, and declared in the row if so.

**Done looks like.** From the app: a user with a georeferenced document picks
a Lantmäteriet `.asc` covering their Stockholm site, chooses a window, and a
terrain element appears in the model at the right eastings/northings and the
right *height*; the import record states the datum decision; undo removes it
in one step; a datum mismatch refuses with words. `pnpm typecheck` green (this
row owns chrome-adjacent files — run the offline install + `build:wasm:dev`
first, per AGENTS.md), plus `pnpm test:core` / `pnpm lint:core`.

**Must not.** Do not edit the kernel (F9a), the importer (F9b), the model
(F9c), or `FileMenu.svelte`/`state.svelte.ts` (F8). No network fetch — file
bytes cross the boundary, nothing else. The element minted is `Authored` per
D88: the user owns its geometry directly, and the accepted cost is that
gumball/Move can edit the imported terrain like any authored solid.

**Extension left room for (D12).** A live-service fetch (Lantmäteriet API)
later as a *source* feeding the same wasm entry point — the API takes bytes +
georef, so a fetch layer is additive and needs no change here. Streaming /
tiled import for very large sites likewise.
