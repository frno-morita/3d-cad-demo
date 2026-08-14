### TOOL-229 -- Document the DEM formats ImportTerrain reads: ESRI ASCII .asc + .prj sidecar, where to get them (Lantmateriet Markhojdmodell export as .asc), and the GeoTIFF status (TOOL-151, D22 quarantine per D89). The format door is .asc-only (dem.rs:751-753) and Lantmateriet default delivery is TIFF -- a Swedish user with the national dataset in hand has no path and no sentence telling them so. TOOL-213s refusal and prompt can both point here (eval panel 2026-08-14, usability terrain seat c) ... done 2026-08-14

Filed by aurora.20260814-211647-f69 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** The format door is .asc-only (dem.rs:751-753); TOOL-151 holds GeoTIFF behind a D22 quarantine decision (D89); Lantmateriet's default delivery is TIFF -- a Swedish user with the national dataset in hand has no path and no sentence telling them so. TOOL-213's refusal and the import prompt both want a docs target to point at.

**What done looks like.** PERSISTENCE.md (the repo's format doc) states: the DEM formats ImportTerrain reads (ESRI ASCII .asc + .prj sidecar), where a Swedish user obtains them (Lantmateriet Markhojdmodell, exported as .asc), and the GeoTIFF status with its row pointer. One section, no code.

**What it must not do.** Documentation only. No new import path, no conversion tool recommendation that fetches anything (D22).

**The extension it leaves room for (D12).** When TOOL-151 lands, the section gains the TIFF paragraph in place.
