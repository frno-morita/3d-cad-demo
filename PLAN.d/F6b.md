### F6b — the IFC export reaches the File menu (filed by `F6`, 2026-08-09)

**Evidence.** `F6` shipped `crate/src/persist/export/ifc.rs#pub fn export_ifc`
and nothing calls it: the flagship export is unreachable from the app, exactly
the seam `F4b` closed for the mesh tier and `F5b` for DXF. `F6`'s claim did not
own `wasm_api.rs` or the chrome, so the wiring is this row.

**What done looks like.** An `exportIfc` binding in `wasm_api.rs` returning the
`.ifc` text (or its typed refusal, D29-mirrored like `exportDxf`'s), a File-menu
entry and a `Destination` download in `F4b`'s shape, extension `.ifc`.

**The one real decision: where the `DocumentId` comes from.** `export_ifc`
refuses `DocumentId::NIL` (`NoDocumentIdentity`) because GlobalIds derive from
that id and must differ across documents. The boundary already holds a `Head`
for save/load (`F2`) and autosave (`F3`) — pass **that** document's id, and
decide what a never-saved document does: mint-and-keep the id at first export
(so a later save shares it), or refuse with the error's own sentence ("save it
to mint one"). Do not invent a per-export random id — two exports of one
unsaved document would then diff as two different buildings, which is the exact
workflow GlobalId stability exists to protect.

**Must not.** No changes under `crate/src/persist` — `F7` owns that directory
for the DXF importer, and the export surface is complete. No `.ifczip`.

**Resequenced 2026-08-09 (usability evaluation, user-directed).** The
`PERF-1` dep was contention ordering, not semantics — nothing here reads the
revision stamp — and it queued the flagship export behind a refactor
(`TOOL-56`) and a perf row. Deps are now `F6, 2.7, 1.7`: IFC reaches the menu
straight after the first-hour keyboard/units fixes, and the rest of the
`wasm_api.rs` chain (`2.9 -> 2.10 -> 4.5 -> 2.8 -> 2.11 -> TOOL-56 ->
PERF-1`) orders itself behind this row instead. **Rider from the same
evaluation (finding 11):** if this row grows an export-options dialog, surface
`exportDxf`'s two hardcoded options in it too —
`src/lib/aurora/state.svelte.ts#LayerPolicy.PerLevel` passes constants and
`FileMenu.svelte`'s comment documents the missing dialog — but a plain menu
entry in `F4b`'s shape owes no dialog and stays the cheaper right answer
until a second option-taking format exists.

**Dep audit 2026-08-11 (`TOOL-68`).** `1.8` **kept** — shared
`src/lib/aurora/state.svelte.ts`, and the storeys this row exports are the
levels `1.8` produces, so the edge is semantic as well as structural. The
`wasm_api.rs` chain named above no longer exists as one chain: `TOOL-64` split
the file, and the rows that queued behind this one for it (`2.9`, `2.10`,
`4.5`) now order themselves on the files they actually share.

