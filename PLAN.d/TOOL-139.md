### TOOL-139 -- GeoTIFF DEM backend behind import_dem's reserved format door -- .asc carries no CRS and is not Lantmäteriet's default Markhöjdmodell delivery (TIFF+world file is); a codec/dependency decision in PLAN.md comes first per D22, so this row starts as a decision, not code — done 2026-08-14

Filed by kimik3 on 2026-08-13 via `task.sh file` (TOOL-98), from a
user-ordered evaluation pass whose full findings are the session's report.

**The evidence.** `import_dem`
(`crate/src/persist/import/dem.rs#pub fn import_dem`) has a
format-detecting door with GeoTIFF reserved, not built (the module header of
`crate/src/persist/import/dem.rs`).
Lantmäteriet's Markhöjdmodell downloads default to TIFF/grid formats; `.asc`
is an export option, so the first user who downloads default-format data hits
`UnknownFormat`. Additionally `.asc` carries no CRS and no vertical datum
(the "Not a datum authority" module-header bullet of
`crate/src/persist/import/dem.rs`) -- `DemGrid.crs_hint` is always `None`
(`crate/src/persist/import/dem.rs#pub struct DemHeader`) --
so format-level datum detection cannot exist until GeoTIFF/`.prj` lands.

**What done looks like.** Phase one is the D22 decision recorded in PLAN.md:
which GeoTIFF approach (a Rust crate, an in-house minimal reader for the
uncompressed/deflate cases Lantmäteriet ships, or defer), with the dependency
cost stated. Phase two, if the decision is go: the backend fills `DemGrid`
through the same struct the `.asc` path fills -- same nodata policy, same
window+stride discipline applied during the scan, same typed refusals -- and
sets `crs_hint` from the GeoTIFF keys when present. Tests use a committed
minimal fixture, host-run, like F9b's.

**What it must not do.** No dependency lands without the D22 decision -- AGENTS.md
is a hard rule here. Do not widen `DemQuery`/`DemGrid` in ways the `.asc`
backend cannot fill; the two backends stay behind one door with one query
shape. Not a projection engine: `crs_hint` is data for the datum/CRS
questions (TOOL-138, F9d), not an invitation to transform coordinates.

**The extension it leaves room for (D12).** A `crs_hint` that names the
horizontal CRS is exactly what a future horizontal-datum guard (the
evaluation's "silent misplacement" gap: an RT90 document importing a
SWEREF99 grid with no signal) needs to exist. Do not build that guard here;
leave the hint honest.

---

**Outcome (2026-08-14, `eval.20260813-232443-94f`).** Phase one recorded as
**D89** in PLAN.md's decision log: **defer the codec**. The pure-Rust
`geotiff-reader` 0.8.1 (MIT/Apache, `epsg()` + windowed band reads, the
shape `DemGrid` fills from) is the right crate the day one is taken — but it
was published 2026-08-13, inside D22's 3-day quarantine, and pulls
`ndarray`/`thiserror`/`lru`/`parking_lot` for a format the `.asc` backend
already covers. The CRS gap the row was filed against is closed cheaper by
TOOL-143's `.prj` sidecar reader (no dependency, no quarantine). Phase two
(the backend) therefore does NOT land under this row; it is re-opened by
TOOL-150 when the quarantine has lapsed AND a second use for a TIFF reader
exists. The `import_dem` door stays reserved and unblocked.
