### TOOL-143 -- Horizontal-CRS guard at DEM import: read .prj sidecar/GeoTIFF tag into crs_hint, compare document CRS vs source -- same declared name passes, different names refuse with both named, silent source surfaces Undeclared (the F9c vertical-datum rule's twin). Without it an RT90 document + SWEREF DEM lands kilometres off, silently ... done 2026-08-14

Filed by eval on 2026-08-13 via `task.sh file` (TOOL-98), from the
user-ordered Stockholm evaluation. This is the evaluation's Gap D, ranked
its risk #1: the only silent-kilometres failure in the whole terrain
pipeline.

**The evidence.** `.asc` carries no CRS and no datum
(`crate/src/persist/import/dem.rs#pub struct DemHeader` -- `crs_hint` is
hard-coded `None` at the only construction site), so every import today
lands with no horizontal-CRS signal at all. `MapConversion` carries the
document's `target_crs`
(`crate/src/model/georef.rs#pub struct MapConversion`, accessor
`#pub const fn target_crs`), and nothing compares the two at import time.
A user with an RT90 georef who imports a SWEREF 99 18 00 tile gets terrain
placed kilometres off -- silently, and every existing test passes because
each side is internally honest. F9c already built the exact pattern for the
vertical twin: `resolve_vertical_datum`'s four-way rule -- same declared
datum passes, a known constant pair offsets, two named datums with no known
constant REFUSE loudly, either side silent surfaces Undeclared
(`crate/src/model/georef.rs#pub fn resolve_vertical_datum`, plus
`VerticalDatum::same_as`'s name-equality-with-latitude at
`#pub fn same_as`).

**What done looks like.** (1) `crs_hint` stops being always-`None`: read
the `.prj` sidecar when one sits beside an `.asc` (one WKT line; recognise
at least SWEREF 99 / RT90 names and EPSG codes -- `ProjectedCrs::from_epsg`
already parses `EPSG:nnnn`), and TOOL-139's GeoTIFF backend fills it from
the tag. The field's type may need to stop being `Option<&'static str>` --
a parsed String is fine, that is part of this row. (2) A
`resolve_horizontal_crs` beside the vertical resolver with the same four
outcomes: same declared name (with `same_as`-style latitude -- "SWEREF 99
18 00" vs "EPSG:3011" SHOULD match if the model already maps one to the
other; if it does not, that mapping table is this row too, kept tiny and
declared) passes; two different named CRSs REFUSE with both named in the
user-facing sentence; a silent source (no `.prj`, no tag) surfaces
`Undeclared` and imports with the fact recorded in the import record. (3)
F9d's import path calls it next to the datum resolution; the refusal text
tells the user the two names and what to do (reproject in QGIS, or clear
the georef). Host tests for all four branches, mirroring the vertical
rule's tests (`crate/src/model/georef.rs` test module already has the
shape).

**What it must not do.** NO projection math, no reprojection engine --
data arrives pre-projected in metres and the single-window case needs none
(TOOL-139's brief already names this a non-goal; a Transverse Mercator
implementation is out of scope and out of invariants). Not a warning that
imports anyway on mismatch: different named CRSs REFUSE, exactly like the
datum rule -- a silent or lazy pass here is the defect this row exists to
kill. Do not touch the vertical rule. Keep the name-equality latitude
narrow and declared; do not build a CRS database. This row is ordered
after TOOL-139 (the hint's second source), F9d (the caller), and TOOL-144
(same two files); at claim time re-read all three.

**The extension it leaves room for (D12).** The day a projection engine IS
wanted (mixed-CRS documents, lat/long ingestion), `resolve_horizontal_crs`
is the call site it plugs into -- name the enum so a fifth `Reproject`
arm is additive. Do not build it.
