### F5b — the DXF export reaches the File menu (filed by `F5`, 2026-08-08) done 2026-08-09

**Evidence.** `F5` shipped `crate/src/persist/export/dxf.rs#pub fn export_dxf`
— pure, tested, and with **no caller**, exactly as `F4` left the mesh writers
before `F4b`. Nothing in `crate/src/wasm_api.rs` exports it, so no user can
produce a DXF. This row is `F4b` again for one more format, and `F4b` has
already built everything it needs: `crate-wasm/src/wasm_api/export.rs#fn export` takes the
writer, `src/lib/aurora/state.svelte.ts#MODEL_EXPORTS` is a
table the menu iterates, and its `#exportDestination` is the download path.
(Both anchors are as this row left them: the table was `MESH_EXPORTS` when the
brief was written, and `export` took a `fn` pointer — see **Shipped** below.)

**What done looks like.** One `wasm_bindgen` export — `exportDxf`, returning
the text as a `Uint8Array` so it travels the destination path `F4b` built for
three formats rather than a fourth of its own — a row in the chrome's export
table with a `.dxf` filter, and refusals crossing as `F2`'s save does: a thrown
`Error` carrying the pure error's `Display` text. Two of those refusals are new
and both are *user* conditions rather than bugs, so the message has to arrive
intact: `NotGeoreferenced` (site coordinates asked for on a document with no
`MapConversion`) and a `Tessellation` refusal naming the element.

**The options are the interesting part.** `DxfOptions` carries a
`LayerPolicy` (per level, per class) and a `PlanCoordinates` (local, site), and
`F4b`'s brief explicitly excluded an export-options UI. Shipping
`DxfOptions::default()` and nothing else is a legitimate first cut — but it
makes site coordinates unreachable from the app, which is half of what §6's
"offset choice at export" asks for. Decide and record: either the entry point
takes the two options as arguments from a small dialog, or it takes them and
the menu passes defaults until a dialog exists. Do not bake the defaults into
`wasm_api.rs` in a way a dialog would have to unpick.

**Must not.** No new formats, and do not touch `crate/src/persist` — `F5`'s
writers are done and the directory belongs to the `F6`/`F7` chain. No section
cuts and no plan-elevation option (both are `F5`'s notes above, and one of them
is Phase 6's).

**D12 room.** Keep the option surface separable from the byte path, so that a
third option — a plan elevation, a per-level file split — is an argument rather
than a second entry point.

**Shipped (2026-08-09, `ionosphere.20260809-184650-649`).**
`crate-wasm/src/wasm_api/export.rs#pub fn export_dxf` takes **both options as arguments** —
the first of the two answers the brief offered, minus the dialog, which nobody
has written. `crate/src/persist#DxfOptions` is composed inside that call from the
arguments, so nothing is defaulted at the boundary and a dialog replaces two
literals in `src/lib/aurora/state.svelte.ts#aurora.exportDxf(LayerPolicy.PerLevel`
without touching Rust. Site coordinates are therefore *reachable* — one call
away, refused as `NotGeoreferenced` on a document with no `MapConversion` — where
`DxfOptions::default()` at the boundary would have made them unreachable and
then had to be unpicked.

Three consequences worth knowing before editing this seam:

- **`App::export` widened from a `fn` pointer to `impl FnOnce`**
  (`crate-wasm/src/wasm_api/export.rs#write: impl FnOnce`). An options-bearing writer cannot
  be a `fn` pointer, and the alternative — an options parameter on the shared
  seam — would have made "which model is this an export of" and "how is this one
  format written" the same question. The three mesh exports pass the same
  function items as before.
- **Two new D29 mirrors**, `crate-wasm/src/wasm_api/mirrors.rs#pub enum LayerPolicy` and
  `crate-wasm/src/wasm_api/mirrors.rs#pub enum PlanCoordinates`, keeping the pure spellings so
  no `MIRROR_TYPE_RENAMES` line is owed. Neither is registered in
  `crate/tests/purity.rs#const MIRRORS`, which is not this row's file — and
  `PromptKey` has been unregistered there since `1.3`, so the gap predates this.
  Filed as `TOOL-62`.
- **The chrome's table is `MODEL_EXPORTS`/`ModelExport`**, renamed from
  `MESH_EXPORTS`/`MeshExport` in the same edit: DXF is a 2D plan in linework, and
  a mesh-named table holding it is a name every later reader has to read past.
  Two `PLAN.md` citations were repointed with it, per the D30/`0.8a` rule that a
  rename fixes its own anchors.

**One recorded premise turned out to be false, and it is corrected in the two
files this row owns.** `src/lib/components/FileMenu.svelte` and
`src/lib/aurora/state.svelte.ts` both said a dropdown or a dialog "means
fetching a package, which D22 does not allow". Measured 2026-08-09: `bits-ui` is
already a pinned devDependency (`package.json#"bits-ui"`) and its installed tree
carries `dropdown-menu`, `dialog`, `select` and `popover`. What is missing is a
styled wrapper under `src/lib/components/ui`, which holds eight components and
none of those — ordinary chrome work, no install, no D22 question. The sentence
had already decided UI shape three times (`F4b`'s three export buttons, this
row's defaults-only DXF, and `src/lib/components/Toolbar.svelte#globalThis.confirm`,
which is `2.5a`'s file and is left for its claimer). Filed as `IDEA-184`.

