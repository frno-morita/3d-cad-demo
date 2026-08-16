### TOOL-368 -- build_tile_solid: resample the DEM boundary ring to every edge sample (the TOOL-365 seed's pattern) -- the 4-corner param-box ring refuses ChordOffSurface on any rough-edged tile (measured deviation 2.25 m, 2026-08-16), so ImportTerrain succeeds today only on tame fixtures

Filed by vega.20260816-203208-f20 on 2026-08-16 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `crate-wasm/src/wasm_api/objects.rs#fn build_tile_solid`
passes a boundary of exactly four corners (the grid's parameter box) to
`build_terrain_solid`. The builder checks every boundary chord against the
bilinear surface (`crate/src/kernel/ops/terrain.rs`, `ChordOffSurface`) —
verified live on 2026-08-16 with a host probe: a 5x4 grid with a rough south
edge (relief of metres, the shape every real survey tile has) refuses with
`ChordOffSurface { corner: 0, deviation: 2.25 }`. The whole call path is
wasm-gated, so no host test exercises it (D40) and the refusal is invisible
to `cargo test`; the shipped `ImportTerrain`/`importDem` succeed only on
tiles whose edge rows are within `join` of linear. TOOL-365's seed proved
the fix shape: a ring resampled to every edge sample has deviation exactly 0
(between adjacent samples the bilinear surface IS the chord), see
`crate/src/geometry/seed.rs#fn terrain_boundary`.

**What done looks like.** `build_tile_solid` builds its ring by walking the
kept grid's perimeter one sample at a time (the strided import's kept
samples, far edge included), instead of the four corners; a rough-edged
fixture that refuses today imports cleanly; the ring construction is shared
or mirrored with `crate/src/geometry/seed.rs#fn terrain_boundary` and says
so; the refusal path for genuinely bad boundaries is unchanged.

**What it must not do.** Do not touch `crate/src/kernel/ops/terrain.rs` —
the builder's chord check is correct and is TOOL-310's file; the fix is
entirely the caller's ring. Do not change stride semantics (every emitted
ring corner must be a KEPT sample). Do not widen to the placement question —
that is TOOL-369, deliberately behind this row.

**The extension it leaves room for (D12).** A survey-boundary (non-box)
import ring arrives through the same resample-to-grid rule — F9b's stated
import rule — so the per-sample walk is the general mechanism, not a special
case.
