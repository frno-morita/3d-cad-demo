### TOOL-261 -- BigTIFF (43-magic) support in read_geotiff: is_tiff already routes it to the GeoTIFF arm, but tiff-reader 0.8 refuses the 8-byte-offset variant; adopt it when the codec does, so county-scale Lantmäteriet exports >4GB read ... done 2026-08-15

Filed by magnetic.20260815-110941-e81 on 2026-08-15 via `task.sh file` (TOOL-98).

**The evidence.** `TOOL-151`'s door (`crate/src/persist/import/dem.rs`,
`fn is_tiff`) detects BOTH the classic 42-magic TIFF and the BigTIFF 43-magic
variant, and routes either to `read_geotiff`. The codec it hands to,
`tiff-reader` 0.8 (via `geotiff-reader` 0.8.0), reads the classic variant; the
BigTIFF 8-byte-offset form is the one thing in the TIFF family the door
detects but the codec refuses, surfacing today as a typed
`DemImportError::GeoTiffRead` with the codec's own "unsupported" message.
BigTIFF exists precisely for rasters past 4 GB — a county-scale Lantmäteriet
Markhöjdmodell export at full resolution is exactly the file that crosses
that line, and TOOL-149's tiled import is the flow that would read it.

**What done looks like.** When a `tiff-reader` release that decodes the
BigTIFF IFD/offset layout exists AND has lapsed its D22 quarantine, adopt it
(bump the pin in `crate/Cargo.toml`), and `read_geotiff` reads a BigTIFF DEM
through the same `plan_scan` window+stride path with no change to
`DemGrid`/`DemQuery`. A committed minimal BigTIFF fixture (the same
hand-assembled builder extended to the 43-magic header and 8-byte offsets)
round-trips a window+stride read, host-run, like TOOL-151's classic fixture.

**What it must not do.** Do NOT hand-roll a BigTIFF parser — D89 (b) refused
an in-house TIFF reader for exactly the hostile-input reason that stands
unchanged, and the door detecting a format the codec refuses is a typed
refusal, not a bug to patch over. Do not widen `DemGrid`/`DemQuery` (one
door, one query shape). Do not adopt a codec still inside its 3-day
`minimumReleaseAge` floor — the pin is the mechanism, exactly as TOOL-151
pinned 0.8.0 over the still-quarantined 0.8.1.

**The extension it leaves room for (D12).** None beyond the codec bump
itself: BigTIFF is the same raster at wider offsets, and the streamed
window+stride discipline already bounds what is read, so the 4 GB line is a
format detail, not a memory one. The simpler design (wait for the codec)
wins; this row exists only so the gap is named rather than rediscovered.
