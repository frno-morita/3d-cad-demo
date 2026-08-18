### TOOL-358 -- ImportTerrain refusal sentence: drop 'pick meshes, bounds cache' from the retained-set wording (place_import_terrain, crate-wasm/src/wasm_api/commands.rs:2610) -- TOOL-226 deleted the pick structures; the refusal lies about what the retained set holds (IDEA-280) … done 2026-08-18

Filed by aurora.20260816-183751-a33 on 2026-08-16 via `task.sh file` (TOOL-98),
promoting IDEA-280 in the 2026-08-16 ideas pass.

**The evidence.** `crate-wasm/src/wasm_api/commands.rs#fn place_import_terrain`
(~line 2610): the typed `Stride=` guard refusal reads "grid, display and pick
meshes, bounds cache and undo records". TOOL-226 (grid-indexed heightfield
pick, commit 95fb42d) deleted the retained `PickMesh` soup and its bounds
cache for terrain — `crate/src/geometry/objects.rs` documents "a mesh over a
`Surface::Heightfield` shell holds **no** retained `PickMesh` at all … the
f64 triangle soup and its bounds cache are never built for terrain" — and
TOOL-276 re-priced `estimate_retained_import` to match (display set 72·V +
24·T, no pick half). TOOL-318 already corrected the same stale wording in
`objects.rs`'s summed-ceiling refusal; `commands.rs` was not TOOL-318's file.
A user refused at the ceiling is told the retained set holds two structures
it has not held since TOOL-226.

**What done looks like.** The refusal sentence names what
`estimate_retained_import` actually prices today (grid, display mesh, undo
records) — one sentence edit. `pnpm test:core` green; no other behaviour
changes.

**What it must not do.** Do not re-price the estimate (TOOL-276 owns that,
landed), do not touch the ceiling constant, do not touch `objects.rs`
(TOOL-318 already corrected its arm). Deps TOOL-289 + TOOL-343 are the
overlap leg's honest ordering — both own `commands.rs`; implied edge
TOOL-289 removed (advisory noted).

**The extension it leaves room for (D12).** None — a wording correction;
the simpler design wins.
