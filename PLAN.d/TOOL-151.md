### TOOL-151 -- GeoTIFF DEM backend behind import_dem's reserved door, per D89: adopt geotiff-reader once its D22 quarantine has lapsed AND a second use for a TIFF reader exists (or a TIFF-only delivery with no .asc path shows up); fill DemGrid through the same struct and set crs_hint from GeoKeys ... done 2026-08-15

Filed by eval on 2026-08-14 via `task.sh file` (TOOL-98), as TOOL-139's
phase-two follow-up: the decision (D89, PLAN.md) is DEFER, so this row holds
the actual backend for the day the deferral's conditions lift.

**The evidence.** D89 weighed the three options and refused (a) the crate
today and (b) an in-house reader, taking (c) defer. The crate is real and
correct in shape: `geotiff-reader` 0.8.1 (MIT/Apache, pure Rust) exposes
`GeoTiffFile::open` + `epsg()` + `geo_bounds()` and windowed band reads —
exactly the `DemGrid` fill. Two facts keep it out TODAY: it was published
2026-08-13, inside D22's `minimumReleaseAge` 3-day floor (asserted in CI);
and the CRS signal GeoTIFF alone would add is already delivered by TOOL-143's
`.prj` sidecar reader with zero dependency. The gap that remains is FORMAT
coverage only — a user holding a TIFF with no `.asc` export path.

**What done looks like.** The preconditions are BOTH true before this row is
claimed: (1) the `geotiff-reader` version pinned has passed the D22
quarantine (`minimumReleaseAge` in `pnpm-workspace.yaml`, the resolved
value asserted by `scripts/check_supply_chain.sh`); AND (2) either a second
consumer for a TIFF reader exists in the repo (so the dependency is
amortised), OR a real user delivery is TIFF-only with no `.asc` re-export
path (Lantmäteriet's default Markhöjdmodell grid is such a delivery — name
the concrete file in the claim message). Then: add the dependency to
`crate/Cargo.toml` (kernel — pure, no GPU/DOM, so invariant 1 holds), and
behind `import_dem`'s format-detecting door
(`crate/src/persist/import/dem.rs#pub fn import_dem`) add the GeoTIFF arm:
fill `DemGrid` through the SAME struct the `.asc` path fills — same
`NodataFill` policy, same window+stride applied DURING the scan (never
materialising the county), same typed `DemImportError` refusals — and set
`DemHeader::crs_hint` from the GeoKeys' EPSG code. `crs_hint` widens from
`Option<&'static str>` to hold a parsed `String` (D89's named extension;
TOOL-143's brief flags it). Tests: a committed minimal GeoTIFF fixture,
host-run, like F9b's `.asc` fixture; a nodata-tagged cell round-trips the
policy; a window+stride on a multi-page TIFF keeps the streamed discipline.

**What it must not do.** No dependency without BOTH preconditions — D89 is
a locked decision and D22 a hard rule; if neither holds, this row stays
blocked and says so rather than landing a codec on plausibility (the exact
failure D22's shellcheck measurement recorded). Do not widen
`DemQuery`/`DemGrid` in ways the `.asc` backend cannot fill — one door, one
query shape (TOOL-139's boundary, unchanged). Not a projection engine:
`crs_hint` is data for TOOL-143's guard, not an invitation to transform.
Do not read the whole raster into memory — Lantmäteriet tiles are large;
the scan must stream the window exactly as the `.asc` backend does.

**The extension it leaves room for (D12).** COG (Cloud-Optimised GeoTIFF)
remote open via HTTP range requests is `geotiff-reader`'s own optional
feature — the seam for a future "import from URL" without a download step.
Do not build it: local files only, and the `reqwest`/`tokio` features stay
OFF (they are what pulls the async stack; the base reader is synchronous
and pure).
