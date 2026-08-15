### TOOL-269 -- Contour label persistence: the ContourLabel minted at settle is drawn into the model overlay but vanishes on the next model-half rebuild (a selection change), because the camera-free overlay is cleared and refilled from the document and the label is not in it — a persistent producer in draw.rs's rebuild, reading the label from the CONTOUR_LABEL cell (TOOL-262), keyed on the label ... done 2026-08-15

Filed by kimik3.20260815-120159-2c1 on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `TOOL-262`'s `settle` arm in `crate-wasm/src/wasm_api/commands.rs`
drew the minted label straight into `renderer.overlay_model` at commit time.
`crate-wasm/src/wasm_api/draw.rs#fn rebuild_overlay` clears that half and
refills it from the document whenever `overlay_model_key` moves — a selection
change being the common case — and the label is drawn annotation, not document
state (D48: `Effect::Nothing`, no undo record), so no producer read it back.
The label vanished on the first rebuild after it appeared, which kimik3's
session log recorded as the row's filing evidence.

**What done looks like.** A label minted by a `ContourLabel` pick is on screen
after an arbitrary number of model-half rebuilds — selection changes, curve
edits, the wireframe toggle — and a *new* label replaces it on the frame that
run settles, even though the run stamps no revision. `settle` no longer
touches the overlay.

**What it must not do.** Owns `crate-wasm/src/wasm_api/draw.rs` alone; the
one-line `settle` change in `commands.rs` (record into the cell instead of
drawing, `LABEL_COLOR` moved with it) is the hand-off the row exists to make
— TOOL-262 is done, so no overlap is reported (TOOL-96). No `App` field:
`app.rs` is not this row's, and the `CONTOUR_PICK`/`TerrainScratch` precedent
is a thread-local beside its one reader. Not a list of labels: one cell, a
new run overwrites — a persistent *set* of labels is a document entity
(`DrawnCurve::Text`), which TOOL-262's brief ruled out. The label stays out
of the document and the undo ring (D48 unchanged).

**The extension it leaves room for (D12).** None named — the simpler design
wins. The cell is one label because the command's own reading is "the last
pick is the label"; multi-label persistence is the `DrawnCurve::Text` design
already recorded as rejected, not an extension of this seam. The key fold is
the instructive part: an `Effect::Nothing` annotation still has to move its
half's key, or it does not appear until something else rebuilds — the next
session-side overlay producer gets that fold by adding its cell beside
`CONTOUR_LABEL` in `overlay_model_key`.
