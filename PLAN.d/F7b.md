### F7b — site coordinates at the seat: `SiteLocation`, and a survey readout … done 2026-08-13

Filed 2026-08-11 by `aurorae.20260811-203908-c7b` from the user-ordered
innovation evaluation. Filed on the F-track because georeferencing is, today,
purely an exchange concern — every reader of it is an exporter — and this row
is what turns it into something the person holding the mouse can use.

**Evidence — the math shipped, the seat never got it.**

`crate/src/model/georef.rs#pub struct MapConversion` is complete and
bidirectional: `crate/src/model/georef.rs#pub fn map_from_model` and
`crate/src/model/georef.rs#pub fn model_from_map`, an exact inverse up to f64
rounding, with EPSG identity in
`crate/src/model/georef.rs#pub struct ProjectedCrs` and IFC4 field-for-field
semantics recorded in the type's own doc comment.

It is stored on the document —
`crate/src/model/document.rs#pub fn set_georef`,
`crate/src/model/document.rs#fn georef`,
`crate/src/model/document.rs#fn is_georeferenced` — and **`set_georef` has no
non-test caller anywhere**. Every call site is a test, in `persist/tests.rs`
and in the plan, DXF and IFC export tests. A precise grep for
`georef|MapConversion|epsg` across `crate/src/command/` returns **zero**
matches: there is no verb. Compare `Units`, which is a real command reaching
`crate/src/model/document.rs#pub fn set_display_unit`.

Readers are already waiting: `crate/src/persist/export/ifc.rs#pub fn
export_ifc` emits the conversion field-for-field, the plan projection scales by
it, and the refusal `ExportError::NotGeoreferenced` is surfaced to the user by
the chrome today.

Why it is worth doing here rather than anywhere else: D7 and D8 — the kernel is
f64 ("f32 is ~0.1 mm at 1 km and degrades"), and invariant 3's model-origin
offset keeps the GPU honest at site scale. Typing a 6 500 000 northing and
getting it back exactly is a thing Rhino has no concept for and Revit does only
through the shared-coordinates workflow.

**What done looks like.**

1. A `SiteLocation` command authors the document's map conversion — the first
   non-test caller of `set_georef` — asking for the CRS and the parameters.
2. The status bar can show the pointer position in **map** coordinates as well
   as model coordinates, through `map_from_model`.
3. Point input accepts map-space coordinates, resolved through
   `model_from_map`.
4. An IFC export from a document located this way carries its map conversion
   with the values the user typed, and `NotGeoreferenced` stops being the
   normal case. `pnpm test:core` and `pnpm typecheck` green.

**Two design questions to settle at claim time, not during.**

- **Where the command lives.** The `Level` precedent says the boundary:
  `crate-wasm/src/wasm_api/commands.rs#fn command_registry`'s surrounding
  comment records that `Level` sits there rather than in `command/tools`
  because "it edits the `Document` directly and asks its questions through the
  session, so there is no `Tool` to register". `SiteLocation` is that same
  shape. Follow it unless the parsing earns a pure `Tool` — and if it does,
  note that invariant 6 prefers the pure side and the files column would have
  to change before you claim.
- **How map-space input is spelled** — a prompt mode, or a prefix on a typed
  coordinate. Invariant 8 applies with full force: an accepted syntax cannot be
  removed later. Pick one deliberately, reserve the other, write down which.

**What it must not do.**

- **Do not rewrite coordinates.** The doc comment on
  `crate/src/model/document.rs#pub fn set_georef` is explicit: it rewrites no
  coordinates. A georeference states where the model origin *is*; it is not a
  transform of the model, and invariant 3 depends on that.
- **Do not normalise the axis pair.**
  `crate/src/model/georef.rs#pub struct MapConversion` stores the abscissa and
  ordinate unnormalised on purpose, because IFC does.
- **Do not add a CRS database or a projection library** (D22).
  `crate/src/model/georef.rs#pub struct ProjectedCrs` is a name plus an
  optional EPSG code with a deliberately strict parser; this row does not do
  datum transformation.
- Ownership: `crate-wasm/src/wasm_api/commands.rs`,
  `crate-wasm/src/wasm_api/pointer.rs`, `src/lib/components/SnapBar.svelte`,
  `src/lib/aurora/state.svelte.ts`. **Not** `georef.rs` — it is complete, and
  no board row has ever owned it. Not the exporters.

**Ordering.** Behind 5.1 and 5.4 because it shares `commands.rs` and
`state.svelte.ts` with them and nothing else orders the pair. That is the
overlap rule, not a design claim.

**The extension it leaves room for (D12).**
`crate/src/model/georef.rs#pub struct MapConversion` already names it: IFC4.3's
per-axis scales beside today's single isotropic one. Also multi-building sites
and setout export, both named in D8's own rationale. None of them are this row.
