### TOOL-220 -- Terrain import chrome route, second half of TOOL-161: the .asc drag-drop branch in AppShell.svelte:194-196 (today .dxf imports, everything else opens -- .asc is neither) plus the picker mirroring DXF_IMPORT_FORMAT (state.svelte.ts:361-364). MUST land after TOOL-213's memory guard: the importDem door imports at full-resolution defaults (objects.rs:1538-1542), the one route that can never name a stride -- a newly-visible menu item in front of an OOM trap is a worse failure than no menu item. A refused import surfaces the refusal in the file notice (eval panel 2026-08-14, usability T-N1) ... done 2026-08-15

Filed by aurora.20260814-211647-f69 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** TOOL-161's own brief wires the File-menu Import Terrain item; the panel's chrome seat found the remaining gaps: AppShell.svelte:194-196 routes .dxf to import and everything else to open -- a dropped .asc is neither, so drag-drop terrain dies silently; the picker pattern exists (DXF_IMPORT_FORMAT, state.svelte.ts:361-364); and TOOL-161 as written calls importDem at full-resolution defaults (objects.rs:1538-1542), the one route that can never name a stride. With TOOL-213's guard in place, a refused import must surface the refusal sentence in the file notice -- a newly-visible menu item in front of an OOM trap is a worse failure than no menu item, and an invisible refusal is nearly as bad.

**What done looks like.** A dropped or picked .asc routes to the terrain import door; the import goes through TOOL-213's guard (a refused import surfaces the refusal in the file notice, with the Stride= advice); TerrainSummary surfaces in the file notice (TOOL-161's own scope -- this row adds the drag-drop branch and the guard-facing refusal surface).

**What it must not do.** Does not re-wire what TOOL-161 owns (the menu item itself); this row is the .asc drag-drop branch + picker + refusal surfacing, filed separately because it must land after TOOL-213 while TOOL-161 sits at wave 19. No GeoTIFF route (TOOL-151's, behind D22 quarantine).

**The extension it leaves room for (D12).** The refusal-in-notice pattern is the route every guarded import after this (GeoTIFF, IFC import if it comes) surfaces its refusals through.
