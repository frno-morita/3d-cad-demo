### TOOL-374 -- Bundled sample DEM + 'load the sample site' affordance routing importTerrainBytes -- the site workflow (Drape/Contour/Section, surface snap) is dead surface until the user owns an Esri .asc; a few-KB synthetic license-free tile ships as a new asset (location claimer's, brief names options; usability eval P3, user-ordered 2026-08-16)

Filed by vega.20260816-203208-f20 on 2026-08-16 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `ImportTerrain` is the only terrain producer and requires
a user-owned Esri `.asc` (`ToolError::NoTerrain` names it); until that file
exists, Drape, Contour, ContourLabel, Section-on-site, `SnapKind::Surface`
and the survey readout are dead surface (2026-08-16 usability evaluation,
diagnosis 2). The boundary door already exists:
`importTerrainBytes` (`src/lib/aurora/state.svelte.ts`) — the command-line
flow's byte entry, reachable from chrome.

**What done looks like.** A small synthetic, license-free `.asc` (few KB —
e.g. a 33x33 tile of gentle relief, generated once, committed as an asset)
ships with the app; a "load the sample site" affordance in the first-run
hint area (`src/lib/components/Viewport.svelte`) or the NoTerrain refusal
path routes its bytes through `importTerrainBytes`, so the user answers the
same ImportTerrain window/stride prompts as with real survey data. Asset
location is the claimer's call — a new `public/` dir (Vite's default
publicDir, not yet created) or an imported-URL asset under `src/lib/`; the
files column deliberately owns only the two code files, the new asset being
path-disjoint by construction.

**What it must not do.** Do not bypass the ImportTerrain prompt flow (the
teaching value IS the flow — TOOL-365's seed already shows the result); do
not embed the DEM as a string in source; nothing minted at boot.

**The extension it leaves room for (D12).** More sample documents (a wall
set, a survey DXF) reuse the same fetch-asset-and-route-bytes shape.
