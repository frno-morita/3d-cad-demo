### TOOL-368 -- build_tile_solid: resample the DEM boundary ring to every edge sample (the TOOL-365 seed's pattern) -- the 4-corner param-box ring refuses ChordOffSurface on any rough-edged tile (measured deviation 2.25 m, 2026-08-16), so ImportTerrain succeeds today only on tame fixtures -- done 2026-08-17 (`kirkenes.20260817-200405-fef`)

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

**What shipped (2026-08-17, `kirkenes.20260817-200405-fef`).** The four-corner
parameter box in `crate-wasm/src/wasm_api/objects.rs#fn build_tile_solid` is
replaced by one call to a new `#fn tile_boundary`, which walks the kept grid's
perimeter one sample at a time — four runs of `0..last`, each stopping one
short so the next side's first corner is the shared one — anticlockwise about
`+Z`, in the grid's own parameter space, left open for the builder to close.
`2·(cols−1) + 2·(rows−1)` corners; the far edge is included exactly once and
no corner repeats, so `DegenerateEdge` cannot fire on the ring's own shape.

Two things the implementation pins beyond the brief. **The corners are index
forms, not offsets**: the north and west runs emit `(last − i) as f64 * dx`
rather than `width − i as f64 * dx`, because the two agree only for a
power-of-two cell size and can differ in the last bit for a 30 m or 2.7 m
DEM — and only the index form is bit-identical to the sample coordinates
`chord_deviation` solves its cell-boundary crossings against, which is what
makes the deviation *exactly* zero rather than merely small. **Stride is
honoured by construction**: `dimensions()`/`spacing()` are the kept grid's,
decimation already applied, so every emitted corner is a kept sample whatever
`Stride=` was, with no arithmetic in this function to get wrong.

Verified with a throwaway host probe (deleted before the commit — the call
path is wasm-gated, so `cargo test` cannot reach it, D40), replicating the
ring against the real `build_terrain_solid`: the brief's fixture reproduced
exactly (`ChordOffSurface { corner: 0, deviation: 2.25 }` for the four-corner
ring on a 5×4 tile with a rough south edge) and the resampled ring of 14
corners builds with `validate_solid` returning **no** defects; a 7×5 tile at
**30 m** cells rough on all four edges likewise refuses on four corners and
validates clean on 20. The refusal path is untouched — the builder's chord
check is still the gate, and a genuinely bad boundary still fails it.

Measured cost, release, whole `build_terrain_solid` call: 508 corners / 128²
grid 4.4 ms, 2044 / 512² 84 ms, 4092 / 1024² 295 ms, 8188 / 2048² 1.16 s —
quadratic in the ring, as the builder's pairwise self-intersection check — the
loop raising `crate/src/kernel/ops/terrain.rs#SelfIntersectingRing` — must be,
but a one-time import cost rather than a frame
cost, and the import's own size warning already stands between the user and
grids past that. Filed as TOOL-424 is the permanent home for this rule: a
pure-crate function the seed and the import both call, which is the host test
this fix could not carry and the end of the mirror `terrain_boundary` now is.
Suite: 2242 tests pass, 3 ignored; all four `check:core` legs green.
