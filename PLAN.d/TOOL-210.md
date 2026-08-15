### TOOL-210 -- DXF export options dialog: per-class layer policy and site coordinates are core-reachable but chrome-unreachable (the export table in `src/lib/aurora/state.svelte.ts` hardcodes `exportDxf(LayerPolicy.PerLevel, PlanCoordinates.Local)`); the closure is built for the swap (same file, `interface ModelExport`'s doc) and bits-ui's dialog primitive is already a pinned dependency (eval panel 2026-08-14, usability T3) ... done 2026-08-15

Filed by skyfire on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `src/lib/aurora/state.svelte.ts` hardcodes the DXF export
options (`PerLevel` layer policy + `Local` coordinates, the export-table
closure) though the core export takes both as parameters and the closure is
built for the swap (its own comment: an options dialog "edits this closure
and nothing across the boundary"). An architect exporting site-coordinated,
**The evidence.** `src/lib/aurora/state.svelte.ts` hardcodes the DXF
export options (`exportDxf(LayerPolicy.PerLevel, PlanCoordinates.Local)`) though the
core export takes both as parameters and the closure is built for the swap
(same file, the export closure). An architect exporting site-coordinated,
per-class DXF for a consultant cannot reach either option from the chrome.
bits-ui's dialog primitive is already a pinned dependency (FileMenu.svelte
uses it).

**What done looks like.** The DXF export menu item opens a small dialog:
layer policy (per-level / per-class / single) and coordinate space
(local / site, site disabled with a hint when no georeference is set).
Choosing export calls the existing closure with the selected options.

**What it must not do.** No new export *capability* — both options already
exist core-side; this row is chrome only. No preview pane, no remembered
presets (a settings store is its own conversation). Deps order it behind
TOOL-155/161/171/209's state.svelte.ts regions.

**The extension it leaves room for (D12).** The dialog's options struct is
the seam for the named Phase 6 export extensions (per-section layers from
TOOL-206's persisted sections, IFC export options) — adding a field to the
dialog state is backwards-compatible; removing one is not.
