### F6b — the IFC export reaches the File menu (filed by `F6`, 2026-08-09) — done 2026-08-11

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

#### What landed (done 2026-08-11 by `substorm.20260811-094611-1b0`)

Three files, no new type at the boundary and no new option anywhere.

- **`crate-wasm/src/wasm_api/export.rs#pub fn export_ifc`** — `exportIfc()`,
  returning the `.ifc` text as bytes for `exportObj`'s stated reason (one
  destination path in the chrome for every format). It reuses `App::export`
  unchanged: the `DocumentId` rides the closure exactly as `F5b`'s
  `DxfOptions` do, so the shared seam still decides only *which model an export
  is of*. Refusals cross as `ExportError`'s own text, as the other four do.
- **`src/lib/aurora/state.svelte.ts#MODEL_EXPORTS`** — a fifth entry, **first**
  in the list: IFC is the only export that hands over the building rather than
  a picture of it, which is glTF's own leading argument one step further. The
  format is `.ifc` / `model/step` — the registered media type for ISO 10303-21
  physical files, which an IFC-SPF file is; there is no registered `*/ifc`.
  `exportModel` needed no change at all, which is what `F4b`'s table was for.
- **`src/lib/components/FileMenu.svelte`** — no new markup: the `{#each}` over
  `MODEL_EXPORTS` picks the entry up, so the edit is the comments that counted
  four buttons and the paragraph that had this row waiting on the absent
  options dialog. It is not waiting: see below.

**The decision the brief asked for — where the `DocumentId` comes from — is
`App::head`, read, never minted, and a never-saved document is refused.**
`export_ifc` derives every GlobalId from that id, and the point of a GlobalId is
that a consultant can diff this drop against the last one instead of seeing
every wall deleted and re-added; the header is the identity the boundary already
keeps across saves (§4.3.6), so it is the only source that survives two exports
of one document. Mint-and-keep was the other option in the brief and it is wrong
twice over: `export.rs`'s own module header states that an export is a **read**
— no clock, no identity, `App::head` untouched — so `.ifc` would have become the
one format that changes the document; and the mint has no entropy and no clock
to draw on, which is exactly why `newDocument` takes both as arguments. So
`DocumentId::NIL` refuses with `ExportError::NoDocumentIdentity`'s own sentence
("save it to mint one"), and the boot path makes that unreachable in the app:
`#openOnBoot` ends at `newDocument`, which mints.

**No options dialog is owed here** (the rider above, and `IDEA-184`'s
prediction that this row would hit the missing-dialog wall). The IFC writer
takes no options at all — `export_ifc(snapshot, document)` is the whole
signature — so the wall belongs to `exportDxf`'s two constants alone, and
`IDEA-184` is corrected to say so.

Gate: 1,279 tests green (`pnpm test:core`), clippy/fmt clean on both targets,
`svelte-check` 0 errors against a freshly built `pkg/`.

