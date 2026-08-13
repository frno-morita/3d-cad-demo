### F9b — DEM file importer into kernel heightfield topology — done 2026-08-13

**Evidence.** `crate/src/persist/import/` holds exactly one importer — the
ASCII DXF parser from F7 — and `crate/src/persist/import/mod.rs` *already
names the second importer* beside it (D12's recorded reservation: what two
importers share is decided when the second one exists, and this is it). The
user direction (2026-08-13) is **file-based DEM import first**: read an
elevation grid from a local file, no network, no API keys, host-testable —
Lantmäteriet exports arrive as files anyway, and a live service is a later
row.

**Depends on.** `F9a` (the importer's output is the heightfield `Surface`
variant — nothing to build against until it exists) and `F2` (the DXF import
hook: this is the second importer slot the hook was designed for, and the
import *surface* — what a caller is told about an import — must be consistent
across the two).

**What to build.**

- A DEM reader in `crate/src/persist/import/`. **ESRI ASCII grid (`.asc`)
  first** — trivially parseable, hand-written, no dependency, and a format
  Lantmäteriet and every GIS tool export. GeoTIFF is the real-world common
  case but pulls a codec; it is *reserved* in the reader's structure (a
  format-detecting front door with one implemented backend) rather than built
  — D12: name it, leave the room, write today's code.
- Output: the gridded elevations and their georeferencing metadata (CRS
  identifier if the format carries one, cell size, origin, nodata handling)
  in a form the caller turns into F9a topology. The importer yields *data*,
  not model elements — building the element is F9d's job, and the vertical
  datum question is F9c's.
- Nodata cells: state the policy (hole, clamp, or refuse) in the row and test
  it — Stockholm archipelago DEMs are full of nodata over water.
- Size handling: a 1–2 m national grid over Stockholm municipality is hundreds
  of millions of cells. The importer must support a **window** (bbox) and a
  **decimation/resampling factor** so the chrome can import a site-scale
  cutout rather than the county. Resampling method is a recorded choice
  (bilinear to start).

**Done looks like.** A real `.asc` fixture (small; committed under the
importer's test data if the repo has such a directory, generated in-test
otherwise) parses to the expected grid, nodata behaves as specified, windowed
and decimated reads return the right subgrid, and the result feeds F9a's
heightfield constructor without a copy. Pure crate, host tests, green
`pnpm test:core` and `pnpm lint:core`.

**Must not.** No new dependency — and D22 means if GeoTIFF later needs one it
is a *decision recorded in PLAN.md first*, not a line in Cargo.toml. Do not
wire this to the wasm API or the chrome (F9d). Do not interpret vertical
datums beyond surfacing the metadata (F9c). Keep the purity split: this is
`aurora-kernel` code and names no wgpu/wasm types.

**Extension left room for (D12).** GeoTIFF and binary grid backends behind
the same front door; LAZ/point-cloud ingestion as a *third* importer later —
the hook and the format-detect structure absorb both additively.
