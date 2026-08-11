### F4b — F4's exporters reach the File menu (promoted from `IDEA-159` by user order, 2026-08-08) — done 2026-08-08

**Evidence.** `F4` shipped `export_glb`, `export_obj` and `export_stl` in
`crate/src/persist/export` — pure, tested, and with **no caller**: nothing in
`crate/src/wasm_api.rs` exports them, so no user can produce a file. `F4`'s own
brief deferred the hook to "a separate filing once `F2` exists"; `F2` exists.
The user placed this row **ahead of `4.1`** (small row before big row,
`IDEA-159` answered 2026-08-08); `4.1` and `F3` carry the dep edge, and the
`3.8`/`1.4` deps are the lint ordering for the files this row shares with
those two finished rows.

**What done looks like.** Three `wasm_bindgen` exports returning `Uint8Array`
(names in the JS convention, e.g. `exportGlb`), each one call per export —
invariant 6, no per-frame traffic. Refusals cross exactly as `F2`'s save does:
a thrown JS `Error` carrying the pure error's `Display` text (see
`wasm_api.rs`'s header for why not a D29 mirror), and a curved-edge refusal
surfaces per object, never as silent omission. Chrome: entries in
`FileMenu.svelte`; the bytes go through a `Destination` from `F2`'s
`DocumentFiles` — that interface exists precisely so a new producer needs no
new file plumbing (`F3`'s brief calls it the D12 room `F2` left; consuming it
is this row proving that room real). Suggested filenames derive from the
document name plus the format extension.

**Must not.** No new formats, no export options UI, no `RenderOrigin` in any
byte (`F4` already pins that; do not disturb it). Do not touch
`crate/src/persist` — the writers are done and owned by the `F5`–`F7` chain.
`IDEA-162`'s `Head::for_save` extraction is deliberately NOT folded in: it
wants a new file inside `crate/src/persist`, which drags this row into the
`F5` chain's ordering; it stays parked for a later `wasm_api.rs` row.

**D12 room.** Export-selected later passes ids into the same three entry
points; leave the internal gather step (document → element list) separable so
that arrives as a parameter, not a rewrite.

**What shipped (2026-08-08).** `crate-wasm/src/wasm_api/export.rs#exportGlb`, `#exportObj`
and `#exportStl`, each one call returning a `Uint8Array` — OBJ narrowed from
`String` to bytes on the way out, which is what lets the chrome hold **one**
destination path for all three instead of one per encoding. All three go
through `crate-wasm/src/wasm_api/export.rs#fn export`, a `&self` method taking the writer as a `fn`
pointer (`impl FnOnce` since `F5b`, 2026-08-09, so that a writer's *options*
ride the closure and this seam keeps deciding one thing): that is the D12 room
made real, since export-selected changes *what is
gathered* and so arrives beside `write` rather than as three rewrites. `&self`
is load-bearing — an export touches neither `Head`, nor the revision, nor
`App::saved`, because producing a `.stl` has not saved the drawing.

Chrome: `src/lib/aurora/state.svelte.ts#MODEL_EXPORTS` is one table carrying each format's
label, tooltip, picker filter and core call, and `FileMenu.svelte` is an
`{#each}` over it, so a button cannot offer a format nothing writes. (It read
`MESH_EXPORTS`, and its entry type `MeshExport`, until `F5b` renamed both on
2026-08-09: DXF is linework, so the table stopped being about meshes. Anchor
updated here rather than left to rot — the citation would otherwise resolve
against nothing.)
`DocumentFiles` gained `#exportDestination` beside `destination`, both over one
private `#choose`: the picking, the cancellation rule and the download fallback
stay in one place, and the **one** difference is that an export never becomes
`#handle`. That is not tidiness — remembering it would point the next silent
Save at the `.glb`, overwriting the exported mesh with document bytes under an
extension that then lies. The suggested name is `withExtension(fileName, …)`.
The fallback download does not `prompt` for a name where Save As does: there
the question is which existing file to become, here the answer is derived.

**Left standing, and it is user-visible.** The starter scene exports as
*nothing*. `crate-wasm/src/wasm_api/objects.rs#fn add_solid` mints no `Element` (`Held::ByCaller`) and
`persist::export`'s walk is over `document.elements()`, so a freshly booted
Aurora lists three objects in the panel and writes an 84-byte STL. Not fixed
here: minting elements for the seed changes `clearObjects`, the undo rebase and
what a save contains, which is several times this row's size. Filed as `F4c`.

