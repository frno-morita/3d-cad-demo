### TOOL-374 -- Bundled sample DEM + 'load the sample site' affordance routing importTerrainBytes -- the site workflow (Drape/Contour/Section, surface snap) is dead surface until the user owns an Esri .asc; a few-KB synthetic license-free tile ships as a new asset (location claimer's, brief names options; usability eval P3, user-ordered 2026-08-16) done 2026-08-17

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

**What shipped (nordlys.20260817-201036-c6e, 2026-08-17).** The asset is
`src/lib/aurora/sample-site.asc`, imported with Vite's `?url` suffix rather
than dropped in a new `public/`: a `?url` import is resolved at BUILD time, so
a renamed or deleted asset is a build error instead of a 404 the user meets in
the affordance, and the emitted name is content-hashed so an edited grid can
never be served from a stale cache (`vite build` verified: emitted as
`dist/assets/sample-site-<hash>.asc`, 6.60 kB). `?raw` was rejected — it
inlines the grid into the JS bundle, which this brief's third section rules
out.

The grid is 33x33 samples at `cellsize 5` (a 160 m x 160 m tile), origin
`xllcorner 0` / `yllcorner 0` — a deliberately synthetic origin, so the file
claims no survey provenance and the window prompt's own easting/northing
numbers read 0..160. Heights are formula-generated, license-free by
construction, from

    z = 12 + 0.035x + 10*exp(-((x-70)^2+(y-95)^2)/(2*38^2))
             - 4*exp(-((x-120)^2+(y-40)^2)/(2*30^2))

giving a 12.08..24.30 m range: a broad rise, a gentle cross-slope and a
shallow swale, so 1 m contours read like a site rather than a plane. Row order
is ESRI's (north row first). `NODATA_value -9999` is declared for header
conformance but **no cell uses it** (`nodata_count() == 0`), which is what
keeps the flow to the window question alone: a hole would force a `Fill=`
answer, and the unset default (sea level) would punch a 12 m pit. Verified
against the real reader before commit -- a throwaway `crate/examples` probe
called `persist::import_dem` plus `into_heightfield` on the committed bytes
(33x33, origin (0,0), cell 5, 0 holes, heightfield 33x33) and was deleted in
the same step.

The affordance is a top-centre button in `Viewport.svelte`, shown exactly when
the refusal it answers is reachable: `status === "ready" && !hasSite &&
viewingRevision === null`. Not the first-run hint's own slot, and not
first-run-gated -- since TOOL-365 the starter scene seeds a `Site`, so a fresh
boot does not show it at all; it appears after Clear, on a new document, or on
an opened one with no terrain, which is where the site verbs are actually dead.
It offsets to `top-14` while the orientation hint is up, because the two can
coexist (a toolbar Clear submits no command, so it does not dismiss that hint).

`loadSampleSite` fetches on the click and calls the private `#terrain` door --
NOT the public `importTerrainBytes`, which is itself a `#whileBusy` wrapper: a
nested call hits the `fileBusy` guard and returns having done nothing, so the
route that reads more faithful would have been a silent no-op. Same door, same
`ImportTerrain` submit, same window/`Stride=`/`Datum=`/`Base=` questions.

One prose fact was corrected in passing, because this row's gating depends on
it: `hasSite`'s doc comment still said the starter scene holds no Site (true
when TOOL-333 wrote it, false since TOOL-365 added `seed_site`). The
BEHAVIOURAL consequence of that staleness -- the surface-snap note's stated
"never shows on a fresh boot" contract is no longer what the code does -- is
left alone as another row's call and filed as an idea row.

**What it must not do.** Do not bypass the ImportTerrain prompt flow (the
teaching value IS the flow — TOOL-365's seed already shows the result); do
not embed the DEM as a string in source; nothing minted at boot.

**The extension it leaves room for (D12).** More sample documents (a wall
set, a survey DXF) reuse the same fetch-asset-and-route-bytes shape.
