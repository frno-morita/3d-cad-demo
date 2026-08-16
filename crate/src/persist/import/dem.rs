//! DEM reading: the second importer. Task `F9b` (terrain pipeline `F9a`–`F9d`).
//!
//! [`import_dem`] is the format-detecting front door the `F9b` brief reserves.
//! Two backends live behind it — ESRI ASCII grid (`.asc`), the export every
//! GIS tool and Lantmäteriet's elevation service hand you as a file, and
//! GeoTIFF (`TOOL-151`, per D89's re-weigh: the `geotiff-reader` codec, added
//! once its D22 quarantine had lapsed and the TIFF-only Lantmäteriet grid
//! delivery named a real second use). The door sniffs the bytes and grows the
//! arms; callers never name a format.
//!
//! What the caller gets is a [`DemGrid`]: **data**, not model — georeferenced
//! elevations on a regular grid, with the file's own conventions normalised
//! into the kernel's (Z-up, metres, row-major over a south-west origin, so
//! [`DemGrid::into_heightfield`] feeds `F9a`'s `Heightfield::new` without a
//! copy). Minting the `Site` element is `F9d`'s job, resolving the vertical
//! datum is `F9c`'s; this row reads bytes and refuses what it cannot stand
//! behind.
//!
//! ## The posture: hostile input, refusals typed, nothing silent
//!
//! Same rule as the native loader (PERSISTENCE.md §4.3.3) and the DXF importer
//! beside this file: the bytes come from another program's writer via the
//! user's disk, so **no panic, no unchecked index, no allocation on a declared
//! count** — `ncols × nrows` is checked against the samples actually present
//! before any `Vec` is sized by it. Every refusal is a typed
//! [`DemImportError`] that says, in words, what to fix.
//!
//! Well-formedness is not the only refusal; grid conventions that would make
//! the read a *lie* refuse too:
//!
//! - **`yllcenter`/`xllcenter` refuse.** ESRI's corner-vs-centre convention
//!   decides what the coordinates of every sample *are*; the corner form is
//!   what Lantmäteriet and the GDAL default write. Extending the reader to
//!   centre registration is additive when a real file demands it — guessing
//!   half a cell today shifts the whole site half a cell, which never reports.
//! - **Non-finite, missing or excess samples refuse.** A hole you cannot see
//!   is the missing-wall lie §6.1 forbids exporters; an importer is the same
//!   boundary from the other side. (`dx ≠ dy` cannot refuse by file shape —
//!   ESRI ASCII defines a single square `cellsize`; the rectangular `xdim`/
//!   `ydim` variant simply does not parse as this format.)
//!
//! ## Nodata: holes are kept, never smoothed over
//!
//! Cells equal to the file's `NODATA_value` arrive as `None` in
//! [`DemGrid::elevation`] — Stockholm archipelago grids are nodata over open
//! water, and clamping that to zero would build a seabed at sea level that
//! reads as ground. `Heightfield` is a finite surface and cannot hold a hole,
//! so the *resolution* is the caller's declared choice at the kernel boundary
//! — [`DemGrid::into_heightfield`] takes a [`NodataFill`] and applies it
//! verbatim, countable via [`DemGrid::nodata_count`] so `F9d`'s import record
//! can say what was filled, never silently:
//!
//! - [`NodataFill::Constant`] — sea level over water is the honest fill for a
//!   coastal site, and the constant is the caller's to name;
//! - [`NodataFill::LowestMeasured`] — a quarry floor or a lakebed survey reads
//!   down from its rim;
//! - a grid with holes and no fill **refuses** rather than invent terrain.
//!
//! ## The model-origin policy: where the terrain lands (`TOOL-140`)
//!
//! A DEM arrives in map coordinates (a 658000/6582000 easting/northing); the
//! model lives relative to a document origin bounded to ±1e4 m (D8).
//! [`DemGrid::into_heightfield`] takes the origin as a parameter, and the
//! policy for *choosing* it is the caller's — stated once here, enforced by
//! [`DemGrid::resolve_model_origin`]:
//!
//! - **Georeferenced document**: the origin is the georef's eastings/
//!   northings, so the terrain lands where the survey says it is.
//! - **Ungeoreferenced document**: the origin re-anchors to the window's own
//!   south-west corner, so the terrain lands at the model origin.
//! - **Never clamped, never recentered**: a moved terrain is a wrong terrain,
//!   and a window placed outside the ±1e4 m band *refuses*
//!   ([`DemImportError::OutsideModelDomain`]) with the placed extent named —
//!   the failure this policy exists against is the silent one.
//!
//! Tiled/LOD terrain is the named extension (D12): each window resolves
//! against the same document origin and is checked independently, so the
//! policy scales without re-anchoring.
//!
//! ## Windows and decimation: a county never crosses the boundary
//!
//! A 1–2 m national grid over Stockholm municipality is hundreds of millions
//! of cells; a site model wants the cutout the building stands on. The reader
//! applies both reductions **during the scan**, so the bytes are streamed once
//! and the full grid never exists in memory:
//!
//! - [`DemQuery::window`] is an axis-aligned bbox in the file's own easting /
//!   northing; the caller reads [`DemHeader`] first to place it. Samples
//!   outside are parsed and dropped. The window *clips the grid*: the result's
//!   origin and header extent are the samples that survived, not the window —
//!   an import record that reports the window would claim coverage the grid
//!   does not have. (The `F9d` flow lands the site bbox *on* the grid
//!   boundary it wants, so clip and request coincide.)
//! - [`DemQuery::stride`] keeps blocks of *n* × *n* source cells and
//!   **averages each block into one kept sample** (nodata cells skipped; an
//!   all-nodata block stays a hole). A nearest-sample decimation aliases a
//!   2 m ridge into a cliff that never existed; block-averaging is the
//!   bilinear-family resample the brief records, and the kept spacing is
//!   `n × cellsize`, exactly. A partial block at the window's far edge keeps
//!   its smaller average — the window is the caller's bbox and does not owe
//!   the stride an alignment.
//!
//! The two compose: a 1 m grid windowed to 400 × 400 m at stride 5 streams the
//! county and lands an 80 × 80 grid at 5 m — the overview a first import
//! wants, with the full-resolution window one query away.
//!
//! ## What this module is not
//!
//! - **Not the app hook.** Nothing here opens a file, picks a window, or
//!   mints an element — `F9d` owns the wasm seam and the import record.
//! - **Not a datum authority.** The `.asc` format carries no CRS and no
//!   vertical datum; a GeoTIFF names its horizontal CRS in its GeoKeys.
//!   [`DemHeader::crs_hint`] surfaces whatever the file declared — `None` for
//!   a bare `.asc`, a `.prj` sidecar's name, or a GeoTIFF's `EPSG:nnnn` — and
//!   stays a hint channel, never an interpretation or a transform.
//! - **Not a resampler unto itself.** Rotated grids do not parse; the stride
//!   average is a decimation filter, not a general warp.
//!
//! ## Reading a Stockholm tile, end to end
//!
//! ```
//! use aurora::kernel::topo::Heightfield;
//! use aurora::persist::{import_dem, DemQuery, NodataFill};
//! use glam::DVec2;
//!
//! // A 3 m grid over water (nodata at the west edge) — ESRI ASCII grid.
//! let asc = "ncols 4\nnrows 3\nxllcorner 658000\nyllcorner 6582000\ncellsize 3\n\
//!            NODATA_value -9999\n\
//!            12.0 12.5 13.0 13.5\n\
//!            -9999 12.2 12.8 13.2\n\
//!            -9999 -9999 12.4 12.9\n";
//!
//! let grid = import_dem(asc.as_bytes(), &DemQuery::default()).expect("a well-formed grid");
//! assert_eq!(grid.dimensions(), (4, 3));
//! assert_eq!(grid.header().origin(), DVec2::new(658000.0, 6582000.0));
//! assert_eq!(grid.elevation(0, 1), None, "open water stays a hole");
//!
//! // The kernel boundary: fill the water at sea level, hand the same Vec to
//! // F9a's constructor — no copy.
//! let surface: Heightfield = grid
//!     .into_heightfield(DVec2::ZERO, NodataFill::Constant(0.0))
//!     .expect("a finite grid with a fill declared");
//! assert_eq!(surface.dimensions(), (4, 3));
//! ```

use std::fmt;

use glam::{DVec2, DVec3};

use crate::kernel::topo::Heightfield;

/// Half the D8 model domain: model coordinates stay within ±1e4 m of the
/// document origin (the model-space bullet in `model/georef.rs`'s module
/// header). Stated here because the import boundary is where a DEM's map
/// coordinates *become* model coordinates — a terrain window outside this
/// band silently degrades every kernel tolerance it later meets, and the
/// refusal for that lives at the boundary, not in the first algorithm to
/// misbehave.
pub const MODEL_DOMAIN_HALF_EXTENT: f64 = 1e4;

/// The grid-bytes estimate past which [`DemGrid::estimate_grid_bytes`] arms a
/// warning: **64 MiB** of f64 elevations — an 8 M-sample grid, a 2896 × 2896
/// window at full resolution (task `TOOL-144`).
///
/// Where the number comes from. This row's own probe
/// (`crate/examples/perf/history.rs`, `pnpm perf:core:history`) measured a
/// 2048 × 2048 import — 32 MiB of grid — riding the Authored route's undo
/// ring on 2026-08-14: each `History::push` added **32.0 MB** of resident
/// memory, exactly the grid's own `Vec<f64>` clone, so a six-record ring of
/// one tile held ~256 MB. That is the number this constant cites: one record
/// costs one grid, so the threshold is the grid size past which a few
/// records of a few tiles decide the document's memory budget. At 64 MiB a
/// grid is two such tiles, and a handful of undos over them is ~0.5 GB —
/// the point where the WASM tab's wall is in sight. Below it the ring is
/// affordable outright and a warning would be noise about an import that
/// costs nothing anyone can measure; above it the user should see the number
/// before choosing the window, because D88 priced the codec and not the
/// per-undo snapshot cost the Authored route pays.
///
/// **A warning, never a refusal** (the brief, and D88 accepting the cost):
/// the import succeeds either way; this constant only arms the sentence that
/// says what it costs. Not per-tile yet: when tiled terrain lands
/// (`TOOL-149`) the same threshold applies to the *summed* estimate
/// [`DemEstimate::grid_bytes`] returns for a window list, so the number needs
/// no revisiting — only its caller changes.
///
/// Since `TOOL-317` the number is **derived, not stated**: it reads
/// [`PlatformBudget::wasm32_default`]'s
/// [`size_warning_threshold_bytes`](crate::kernel::budget::PlatformBudget::size_warning_threshold_bytes),
/// so the address-space assumption behind it moves with the retained ceiling
/// and the display budget or not at all.
pub const SIZE_WARNING_THRESHOLD_BYTES: u64 =
    crate::kernel::budget::PlatformBudget::wasm32_default().size_warning_threshold_bytes();

/// The **retained-set** estimate past which an `ImportTerrain` run **refuses**
/// rather than warns: **3 GiB** (task `TOOL-213`).
///
/// The ceiling is computed on what an import *keeps*, not on the grid alone
/// — the grid is the small term. [`retained_import_bytes`] prices the kept
/// samples' whole retention: the elevation grid **plus ~2 undo records**
/// (one `History` push per command, the import's own and the next, each a
/// grid clone — D88 measured 32.0 MB resident per push of a 2048² import,
/// `pnpm perf:core:history`) and the **f32 display set** the upload keeps:
/// the flat shell `MeshData` at `36·V + 12·T` and its smooth-shaded
/// `GridMesh` sibling (`36·V` over the kept samples plus `12·T` of shared
/// shape indices — one buffer per `GridShape`, counted once). There is **no
/// pick term**: since TOOL-226 a heightfield's pick geometry is a
/// [`crate::pick::GridPick`] — the `Arc`-shared `Heightfield` itself, already
/// counted in the grid term — walked by `ray_heightfield_grid`, so neither
/// the retained f64 `PickMesh` (`24·V + 12·T`) nor the `PickBoundsCache`
/// (48 B/triangle) is ever built for one. This row's price is TOOL-226's
/// retained set; the soup terms the estimate charged before it are why the
/// guard over-refused at the typed `Stride=` prompt (TOOL-276).
///
/// Where the number comes from. TOOL-176 measured the trap this ceiling
/// stands against: the 8192² Stockholm grid retains **5.7 GB at display
/// stride 8** and would retain **~16 GB at stride 1** (the brief's pinned
/// formula: f32 meshes 8.6 GB + f64 `PickMesh` 8.1 GB over 134M triangles),
/// against the browser's ~4 GB WASM address space — the stride-1 figure is
/// a formula number because the probe machine OOM'd (exit 143) trying to
/// measure it. The pick half of that trap no longer exists — TOOL-226
/// deleted the soup and its cache outright — so the danger the ceiling
/// still prices is the f32 display set plus the grid and its undo records:
/// the measured OOM stands, the re-price only stops charging for structures
/// that are never built. The estimate deliberately prices the **stride-1** display set
/// rather than the strided one the camera would later choose: the
/// typed-answer guard answers before any display stride exists, and an
/// import admitted on the camera's mercy is an import whose refusal the
/// user never saw. 3 GiB is one tab-wall (~4 GB) minus the document, the
/// GPU-uncached chrome and everything else the address space already holds
/// — so a single import's retained set fits beside a working document, and
/// two such imports warn at the second's own estimate rather than at the
/// tab's kill.
///
/// **The D88 amendment, stated.** D88 accepted the cost and made
/// [`SIZE_WARNING_THRESHOLD_BYTES`] a warning that never refuses; this row
/// refuses, because the cost it prices is not the one D88 weighed. D88
/// priced the codec and the per-undo snapshot cost of an import *that fits*;
/// the retained set this ceiling gates is past the WASM address space
/// itself, so the import cannot succeed — it can only be killed by the tab
/// after the bytes are gone. A refusal that names the measured numbers and
/// the `Stride=` that fits *is* the advice, seen coming. Per-import, not
/// per-document, and since `TOOL-318` summed across the import: the multi-Site
/// budget rides [`DemGrid::estimate_windows_bytes`]'s window list exactly as
/// the warning threshold's own D12 note recorded — `TOOL-149`'s tile list is
/// one import, and the verdict [`DemEstimate::retained_verdict`] returns
/// refuses it whole when the tiles' summed retained set passes this number,
/// which is what stops N sub-ceiling tiles accumulating past it.
///
/// Since `TOOL-317` the number is **derived, not stated**: it reads
/// [`PlatformBudget::wasm32_default`]'s
/// [`retained_import_ceiling_bytes`](crate::kernel::budget::PlatformBudget::retained_import_ceiling_bytes),
/// so the address-space assumption behind it moves with the warning
/// threshold and the display budget or not at all.
pub const RETAINED_IMPORT_CEILING_BYTES: u64 =
    crate::kernel::budget::PlatformBudget::wasm32_default().retained_import_ceiling_bytes();

/// How many lines a valid ESRI ASCII grid header can occupy before its first
/// sample row: the six known keys in any order. A seventh key-shaped line is
/// malformed; a non-key line opens the samples.
const HEADER_KEYS_MAX: usize = 6;

/// A window into, and a decimation of, the grid a file carries.
///
/// `Default` is the whole file at full resolution — the query a small tile
/// wants. Both reductions apply during the scan; see the module docs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DemQuery {
    /// The bbox to keep, `(min, max)` in the file's own easting/northing.
    /// `None` keeps the whole grid. A window that misses every sample is an
    /// error ([`DemImportError::WindowEmpty`]), not an empty grid — a silent
    /// empty import is the county-scale version of the missing-wall lie.
    pub window: Option<(DVec2, DVec2)>,
    /// Keep one averaged sample per `stride × stride` source block. `None`
    /// and `Some(1)` are full resolution; `Some(0)` is
    /// [`DemImportError::ZeroStride`].
    pub stride: Option<usize>,
}

/// One tile of a tiled import: the window [`plan_tiles`] computed for it, in
/// the file's own easting/northing.
///
/// The plan's rule is the seam rule the brief records: adjacent tiles share
/// their edge **decimation block** — the east edge of one tile's window
/// reaches one block into its neighbour, so the two reads average the seam
/// from the same source cells and carry bit-identical elevations along it.
/// A caller passes each window to [`import_dem`] (or [`import_dem_tiled`],
/// which does exactly that), and the per-tile grids it gets back abut
/// exactly: the overlap is data, not error.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TilePlan {
    /// This tile's window, `(min, max)` in the file's easting/northing,
    /// already extended one decimation block into each neighbour that
    /// exists. The first and last tile on an axis are not extended past the
    /// overall window — there is no neighbour there to share with.
    pub window: (DVec2, DVec2),
}

/// Split a window into per-tile windows of at most `tile` metres on a side,
/// for an import that lands as N Site elements rather than one (task
/// `TOOL-149`).
///
/// The grid is described by its header numbers rather than read, so the plan
/// costs nothing against the file: `origin` is the grid's south-west corner,
/// `cell` its source cell size, `ncols`/`nrows` its declared sample counts —
/// exactly the fields a caller has after one header-only pass of
/// [`import_dem`] (the `F9d` flow reads the header first to place its
/// window).
///
/// The split is along whole **decimation blocks**: the reads the plan feeds
/// run at `stride` (see [`import_dem_tiled`]), whose accumulation blocks are
/// anchored at each window's own south-west — so a seam that must carry
/// bit-identical elevations on both sides can only fall on a block boundary
/// the two reads share. A tile is therefore `max(1, floor(tile / (cell ·
/// stride)))` blocks wide, each window is extended one **block** into the
/// neighbour that exists, and both reads average the seam's block from the
/// same source cells — identical sums, identical counts, identical bits. At
/// full resolution (`stride` 1) a block is one cell, which is the intuitive
/// rule: adjacent tiles share their edge column of samples.
///
/// `window` is the overall window the caller would have passed to
/// [`DemQuery::window`] (`None` is the whole grid), resolved against the
/// grid's own edges first — the tiles partition the *kept* extent, and a
/// window that keeps no samples is [`DemImportError::WindowEmpty`], exactly
/// as the single-window read refuses it.
///
/// The order is south-west first, row-major — the order an import record
/// lists the tiles in, and the order [`import_dem_tiled`] returns them.
///
/// # The extension this leaves room for (D12)
///
/// A mixed-resolution mosaic (coarse context tiles, fine site tiles) is this
/// function with a per-zone stride: the window list it returns is the plan's
/// whole output, and a zone list is additive beside it. What is deliberately
/// not here is a *tile count* form — a count is the size divided by the
/// extent, which the caller composing the option owns; this function's one
/// question is "how wide is a tile in metres".
pub fn plan_tiles(
    origin: DVec2,
    cell: f64,
    ncols: usize,
    nrows: usize,
    window: Option<(DVec2, DVec2)>,
    tile: f64,
    stride: usize,
) -> Result<Vec<TilePlan>, DemImportError> {
    // The overall window, resolved against the grid exactly as `plan_scan`
    // resolves a `DemQuery::window`: the kept source ranges, floored and
    // ceiled onto the grid's own edges. Duplicating the arithmetic here
    // rather than reaching into `plan_scan` is deliberate — that function's
    // output is a `ScanPlan` for one read, and the tiled import's invariant
    // is that *this* arithmetic and the per-tile reads agree cell for cell,
    // which two spellings of one rule cannot drift from.
    let (cols, rows) = match window {
        None => (0..ncols, 0..nrows),
        Some((min, max)) => {
            if !(min.is_finite() && max.is_finite()) || min.x >= max.x || min.y >= max.y {
                return Err(DemImportError::WindowEmpty);
            }
            let i0 = ((min.x - origin.x) / cell).floor().clamp(0.0, ncols as f64) as usize;
            let i1 = ((max.x - origin.x) / cell).ceil().clamp(0.0, ncols as f64) as usize;
            let j0 = ((min.y - origin.y) / cell).floor().clamp(0.0, nrows as f64) as usize;
            let j1 = ((max.y - origin.y) / cell).ceil().clamp(0.0, nrows as f64) as usize;
            if i0 >= i1 || j0 >= j1 {
                return Err(DemImportError::WindowEmpty);
            }
            (i0..i1, j0..j1)
        }
    };
    // The tile width in decimation blocks. A tile smaller than one block is
    // one block — the kept grid's own resolution is the floor, and a `tile`
    // of 0 or a non-finite one is not a plan, it is a mistake in the
    // caller's option.
    if !(tile.is_finite() && tile > 0.0) {
        return Err(DemImportError::UnsupportedCell {
            detail: "a tile size is a positive number of metres",
        });
    }
    let stride = stride.max(1);
    let block = cell * stride as f64;
    let step = ((tile / block).floor() as usize).max(1);

    // One axis of the plan: split `range` into tiles of `step` blocks
    // (`step * stride` cells), each extended one block into the neighbour
    // that exists. The extension is a whole block, not a cell, for the
    // reason the type docs state: the reads' accumulation blocks anchor at
    // each window's own start, so only a block-aligned seam is averaged
    // from the same source cells on both sides.
    let axis = |range: std::ops::Range<usize>| {
        let mut spans = Vec::new();
        let mut start = range.start;
        while start < range.end {
            let end = (start + step * stride).min(range.end);
            // The shared block: one full block past the split, clipped at
            // the window's own edge — except when the split already IS the
            // edge, where no neighbour exists to share with.
            let shared = if end == range.end {
                end
            } else {
                (end + stride).min(range.end)
            };
            spans.push((start, shared));
            start = end;
        }
        spans
    };

    let west = origin.x + cols.start as f64 * cell;
    let south = origin.y + rows.start as f64 * cell;
    let mut plans = Vec::new();
    for (j0, j1) in axis(rows.clone()) {
        for (i0, i1) in axis(cols.clone()) {
            plans.push(TilePlan {
                window: (
                    DVec2::new(
                        west + (i0 - cols.start) as f64 * cell,
                        south + (j0 - rows.start) as f64 * cell,
                    ),
                    DVec2::new(
                        west + (i1 - cols.start) as f64 * cell,
                        south + (j1 - rows.start) as f64 * cell,
                    ),
                ),
            });
        }
    }
    Ok(plans)
}

/// Import the DEM in `bytes` as **tiles** — [`import_dem`] once per window of
/// [`plan_tiles`], so a municipality-scale grid lands as N abutting grids
/// rather than one unimportable one (task `TOOL-149`).
///
/// The bytes are scanned once per tile: the reader is a streaming scan with
/// no index, and the alternative — one scan holding N accumulation buffers —
/// is the same complexity spent where the caller cannot see it. At the sizes
/// this exists for (a 1 km² tile at 2 m is 250 k samples; forty of them is
/// Stockholm), the re-scan is seconds of parse against hundreds of megabytes
/// of grid that would not fit in memory any other way, which is the trade
/// the brief records.
///
/// Every tile is read at the query's stride, so the seam rule holds by
/// construction: adjacent tiles share one decimation block of source cells
/// (see [`plan_tiles`]), both reads average it from the same samples, and
/// identical sums over identical counts are bit-identical. The returned
/// grids are in [`plan_tiles`]' order, and each carries its own header — the
/// per-tile origin the `Site` element's heightfield lands at.
pub fn import_dem_tiled(
    bytes: &[u8],
    query: &DemQuery,
    tile: f64,
) -> Result<Vec<DemGrid>, DemImportError> {
    if query.stride == Some(0) {
        return Err(DemImportError::ZeroStride);
    }
    // The header pass: the plan is computed from the file's declared
    // numbers, never from kept samples. This read at `DemQuery::default()`
    // is what the `F9d` flow already does to place its window; the per-tile
    // reads below are the ones whose kept samples survive.
    let header = import_dem(bytes, &DemQuery::default())?;
    let plans = plan_tiles(
        header.header().origin(),
        header.header().cell_size(),
        header.header().dimensions().0,
        header.header().dimensions().1,
        query.window,
        tile,
        query.stride.unwrap_or(1),
    )?;
    plans
        .iter()
        .map(|plan| {
            import_dem(
                bytes,
                &DemQuery {
                    window: Some(plan.window),
                    stride: query.stride,
                },
            )
        })
        .collect()
}

/// What an import will cost in memory, estimated **before minting** from the
/// file's declared header and the query — the arithmetic of
/// [`plan_scan`], run without reading a sample (task `TOOL-144`).
///
/// The policy it feeds, in one place because the command prompt and the file
/// route both compose from it:
///
/// - **An estimate, not a measurement.** `cols × rows × 8` is the elevation
///   `Vec<f64>` and nothing else — the `Heightfield` moves the same storage
///   across the kernel boundary (D88 measured 32 MB at 2048²), and the
///   `Option<f64>` wrapper the scan pays is equal-sized, so the number is the
///   honest first-order cost either way.
/// - **Past [`SIZE_WARNING_THRESHOLD_BYTES`], the import record warns** —
///   the estimate, the threshold, and the stride that lands under it — and
///   the import **still succeeds**. This row warns, never refuses: D88
///   accepted the cost; the gap was that the user could not see it coming.
/// - **The suggested stride is the smallest integer n with**
///   `ceil(cols/n) × ceil(rows/n) × 8 ≤ threshold` — the query the user can
///   re-run to land under the warning, stated so the sentence the chrome
///   composes needs no arithmetic of its own.
///
/// # The extension this leaves room for (D12)
///
/// Tiled terrain (`TOOL-149`) imports several windows; the estimator takes a
/// **window list** and sums, so the threshold stays one number over the whole
/// import rather than being re-litigated per tile. Today's callers pass one
/// window (or none): a single-window import is the one-element list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DemEstimate {
    /// Kept grid shape after window and stride, `(cols, rows)` — the same
    /// numbers the import record reports.
    pub cols: usize,
    /// See `cols`.
    pub rows: usize,
    /// `cols × rows × 8`, saturating: the elevation `Vec<f64>` alone.
    pub grid_bytes: u64,
    /// The smallest decimation stride whose kept grid lands under
    /// [`SIZE_WARNING_THRESHOLD_BYTES`], or `None` when the import as queried
    /// is already under it — "no warning" and "warning with no advice" are
    /// different answers, and only the first is `None`.
    pub stride_to_fit: Option<usize>,
}

/// What a **summed** retained-set estimate decides against
/// [`RETAINED_IMPORT_CEILING_BYTES`] — the verdict `TOOL-318`'s enforcement
/// composes a refusal from, for the import as a whole rather than one kept
/// grid ([`DemGrid::estimate_windows_bytes`]).
///
/// One import is one window list, and `TOOL-149`'s tiled import is the case
/// this type exists for: N tiles whose per-tile estimates each sit under the
/// ceiling sum past it, so the decision is made on the sum, once — the
/// per-tile `Stride=` guard ([`stride_under_retained_ceiling`]) stays the
/// first line, and this is the sum across the tiles and Sites that guard is
/// silent on. The single-window import is the one-tile list, so the two
/// doors cannot drift.
///
/// The stride the `ExceedsWithStride` advice names is a **whole-import
/// uniform stride**: honest for the single window (it is
/// [`estimate_retained_import`]'s own answer, so the two doors cannot
/// drift) and *sufficient* for tiles — decimating every tile by it brings
/// the summed retained set under the ceiling — without claiming to be the
/// least per-tile answer (the axis-summed walk's stride is the least
/// *uniform* one; tiles decimated independently can keep more samples).
/// The refusal the caller composes says so, so the user is never pointed
/// at a per-tile knob the arithmetic did not price.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RetainedVerdict {
    /// The summed retained set is within the ceiling. The field is the
    /// estimate itself — a caller composing a record or a prompt reads the
    /// number rather than recomputing it.
    Within(RetainedEstimate),
    /// The summed retained set passes the ceiling and a uniform decimation
    /// stride still brings the import under it. The fields are the estimate
    /// and the least such stride: the refusal is advice, and the advice is
    /// "`Stride=`" — exactly what a whole-grid `All` answer can act on.
    ExceedsWithStride(RetainedEstimate, usize),
    /// The summed retained set passes the ceiling and no decimation brings
    /// it under ([`stride_under_retained_ceiling`] found no fit): the import
    /// cannot succeed, it can only be killed by the tab after the bytes are
    /// gone. The refusal's advice is the alternative import shapes — a
    /// window, fewer tiles — because no stride exists to name.
    ExceedsNoFit(RetainedEstimate),
}

/// What an import **retains**, estimated before tessellation from the kept
/// grid shape — the arithmetic the `ImportTerrain` memory guard
/// (`TOOL-213`, [`RETAINED_IMPORT_CEILING_BYTES`]) refuses against.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RetainedEstimate {
    /// Kept grid shape after window and stride, `(cols, rows)`.
    pub cols: usize,
    /// See `cols`.
    pub rows: usize,
    /// `cols × rows × 8`, saturating: the elevation `Vec<f64>` alone — the
    /// unit one undo record is measured in (D88: 32 MB at 2048²).
    pub grid_bytes: u64,
    /// The whole retained set [`retained_import_bytes`] prices, saturating:
    /// grids, display meshes, shared shape indices, undo records — and, since
    /// TOOL-226, no pick structure at all.
    pub retained_bytes: u64,
    /// The smallest decimation stride whose retained set lands under
    /// [`RETAINED_IMPORT_CEILING_BYTES`], or `None` when the import as
    /// queried is already under it. The refusal sentence's advice: "no
    /// refusal" and "refusal with no advice" are different answers, and only
    /// the first is `None`.
    pub stride_to_fit: Option<usize>,
}

/// The bytes one import of a kept `cols × rows` grid **retains** (task
/// `TOOL-213`): every term [`RETAINED_IMPORT_CEILING_BYTES`]'s doc comment
/// names, priced from the kept sample counts alone, so the guard answers
/// *before* a mesh exists.
///
/// The terms, once each:
///
/// - **Grid ×3** — the elevation `Vec<f64>` plus ~2 undo records at one
///   clone per `History` push (D88's 32 MB/push at 2048²). Two records, not
///   a ring: the import's own push and the next command's are the records
///   certain to coexist with the working grid.
/// - **Display set** — the f32 display meshes, **at stride 1**: the flat
///   shell `MeshData` (`36·V + 12·T`, the upload `GpuMesh` draws from) and
///   its smooth-shaded `GridMesh` sibling — `36·V` of kept-sample vertices
///   plus one shared index buffer per `GridShape` at `12·T`, counted once.
///   `V = cols · rows`, `T = 2·(cols−1)·(rows−1)` — `fit_stride`'s walk
///   arithmetic at full resolution, walls and boundary fans priced at the
///   interior pair, the boundary appendix (TOOL-231) and any duplicated
///   same-shape tile buffers rounding into the ceiling the way every term
///   here does. Priced at stride 1, not at the stride the camera would
///   later choose: the guard answers before any display stride exists, and
///   an import admitted on the camera's mercy is an import whose refusal
///   the user never saw — the stride-1 figure is the retention the *typed
///   answer itself* commits to.
/// - **No pick term at all** — since TOOL-226 a heightfield picks through
///   [`crate::pick::GridPick`], the `Arc`-shared `Heightfield` itself
///   (already counted in the grid term) walked by `ray_heightfield_grid`:
///   no f64 `PickMesh` (`24·V + 12·T`) is retained and no `PickBoundsCache`
///   (48 B/triangle) is ever built. The pick's cost model is the grid
///   walk's — O(cells crossed) per query, with nothing retained between
///   queries — so the estimate's pick charge is exactly zero, not a
///   re-created structure "for estimation" (the TOOL-276 re-price).
pub fn retained_import_bytes(cols: usize, rows: usize) -> u64 {
    let grid_bytes = (cols as u64).saturating_mul(rows as u64).saturating_mul(8);
    let vertices = (cols as u64).saturating_mul(rows as u64);
    let triangles = 2u64
        .saturating_mul(cols.saturating_sub(1) as u64)
        .saturating_mul(rows.saturating_sub(1) as u64);
    // The flat shell (36·V + 12·T) plus the GridMesh's kept-sample vertices
    // (36·V) and its one shared shape index buffer (12·T).
    let display = vertices
        .saturating_mul(72)
        .saturating_add(triangles.saturating_mul(24));
    grid_bytes.saturating_mul(3).saturating_add(display)
}

/// The retained-set estimate of an import whose kept grid is `cols × rows`
/// — [`retained_import_bytes`] plus the stride advice the refusal sentence
/// names. The seam `TOOL-149`'s summed document budget rides: today one
/// import is one kept grid, so the ceiling's caller passes one shape; when
/// tiled import lands, the terms that scale (grids, undo records) sum over
/// the tiles and the display terms price per tile — a duplicated shared
/// shape index buffer between same-shape tiles rounds into the ceiling the
/// way every term here does — which is an edit to this function's caller,
/// not to its arithmetic (D12).
pub fn estimate_retained_import(cols: usize, rows: usize) -> RetainedEstimate {
    let grid_bytes = (cols as u64).saturating_mul(rows as u64).saturating_mul(8);
    RetainedEstimate {
        cols,
        rows,
        grid_bytes,
        retained_bytes: retained_import_bytes(cols, rows),
        stride_to_fit: stride_under_retained_ceiling(cols, rows),
    }
}

/// The grid's georeferencing, as the file declared it — normalised to a
/// south-west origin but otherwise verbatim.
///
/// This is what a caller reads to place a window and to build the import
/// record: extent, cell size, declared nodata sentinel, and whatever CRS hint
/// the format carried (none for `.asc` alone; a `.prj` sidecar supplies one).
#[derive(Clone, Debug, PartialEq)]
pub struct DemHeader {
    /// Easting/northing of the south-west **corner of the south-west cell** —
    /// the xllcorner/yllcorner convention, which the scan has already
    /// normalised the grid into (first sample at `origin + (cell/2, cell/2)`).
    origin: DVec2,
    /// Square cell size in metres (strictly positive).
    cell: f64,
    /// Declared nodata sentinel, if the file named one.
    nodata: Option<f64>,
    /// The samples surviving the query: `(cols, rows)`, each at least 1.
    /// (A 1-wide cutout is valid *data*; `Heightfield` refusing it at the
    /// kernel boundary is `F9a`'s own rule, not a reason to lie here.)
    cols: usize,
    rows: usize,
    /// What the format said about its coordinate reference system. `.asc`
    /// says nothing on its own; a `.prj` sidecar
    /// ([`import_dem_with_prj`], task `TOOL-143`) or a GeoTIFF tag (D12)
    /// fills it. Owned rather than `&'static`: a sidecar's WKT line is
    /// parsed at runtime, so the hint is a `String`.
    crs_hint: Option<String>,
}

impl DemHeader {
    /// South-west corner of the (queried) grid, easting/northing.
    pub fn origin(&self) -> DVec2 {
        self.origin
    }

    /// Cell size in metres — after decimation (`stride ×` the file's).
    pub fn cell_size(&self) -> f64 {
        self.cell
    }

    /// The sentinel the file declares for nodata, if it declares one. Kept
    /// for the import record; the grid's holes are `None` regardless of
    /// whether a sentinel was declared.
    pub fn nodata_value(&self) -> Option<f64> {
        self.nodata
    }

    /// `(cols, rows)` of the grid this header describes.
    pub fn dimensions(&self) -> (usize, usize) {
        (self.cols, self.rows)
    }

    /// North-east corner of the (queried) grid: `origin + cols·cell` in
    /// easting, `origin + rows·cell` in northing — the far edge of the far
    /// cell, matching the `xllcorner` convention.
    pub fn extent_ne(&self) -> DVec2 {
        self.origin + DVec2::new(self.cols as f64 * self.cell, self.rows as f64 * self.cell)
    }

    /// Whatever CRS identification the format carried — `None` for a bare
    /// `.asc`, which defines none; the `.prj` sidecar's CRS name when one
    /// was read ([`import_dem_with_prj`]). Surfaced, never interpreted:
    /// the comparison against the document's CRS is
    /// `MapConversion::resolve_horizontal_crs`'s (task `TOOL-143`), run at
    /// the import seam.
    pub fn crs_hint(&self) -> Option<&str> {
        self.crs_hint.as_deref()
    }
}

/// The fill a caller declares for nodata holes at the kernel boundary — see
/// the module docs for why the choice is the caller's and never silent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NodataFill {
    /// Fill every hole with this elevation (sea level over open water is the
    /// Stockholm case: `Constant(0.0)`).
    Constant(f64),
    /// Fill every hole with the grid's lowest measured elevation (a lakebed
    /// or quarry reads down from its rim). A grid whose every cell is a hole
    /// has no such elevation and refuses.
    LowestMeasured,
}

/// A DEM read out of a file: georeferenced elevations, normalised to the
/// kernel's conventions, **with its holes kept**.
///
/// Row-major over a south-west origin: `elevation(col, row)` is the height at
/// easting `origin.x + (col + ½)·cell`, northing `origin.y + (row + ½)·cell`,
/// or `None` where the file declared nodata. ESRI's file order (north row
/// first) is flipped at scan time, so `row 0` is the **southernmost** row —
/// the orientation `Heightfield`'s row-major contract already carries.
#[derive(Clone, Debug, PartialEq)]
pub struct DemGrid {
    header: DemHeader,
    /// Row-major, `elevations[row * cols + col]`, south-west first.
    elevations: Vec<Option<f64>>,
}

impl DemGrid {
    /// What the file declared, normalised: origin, cell size, nodata
    /// sentinel, extent. Read this to place a window.
    pub fn header(&self) -> &DemHeader {
        &self.header
    }

    /// `(cols, rows)` of this grid.
    pub fn dimensions(&self) -> (usize, usize) {
        self.header.dimensions()
    }

    /// The measured elevation at `(col, row)`, or `None` on a nodata cell.
    /// `None` for an out-of-range index too — this is the host-facing query
    /// surface, and a bad index is a bug in the caller, not in the file, so
    /// it costs the caller an answer rather than the process.
    pub fn elevation(&self, col: usize, row: usize) -> Option<f64> {
        let (cols, rows) = self.dimensions();
        if col >= cols || row >= rows {
            return None;
        }
        self.elevations[row * cols + col]
    }

    /// The elevations, row-major south-west first, holes as `None`.
    pub fn elevations(&self) -> &[Option<f64>] {
        &self.elevations
    }

    /// Count of nodata cells in this grid — what the import record reports so
    /// a fill never passes silently.
    pub fn nodata_count(&self) -> usize {
        self.elevations.iter().filter(|e| e.is_none()).count()
    }

    /// What this grid costs in memory and whether the size policy warns —
    /// the estimate of the import that produced it, computed from the
    /// header it kept. A post-import read, for a caller (the wasm seam,
    /// `F9d`) that parsed the grid for other reasons and owes the import
    /// record the policy's facts. The window-list form
    /// ([`DemGrid::estimate_windows_bytes`]) is the D12 seam `TOOL-149`'s
    /// tiled import sums over.
    pub fn estimate_grid_bytes(&self) -> DemEstimate {
        let (cols, rows) = self.dimensions();
        let grid_bytes = (cols as u64).saturating_mul(rows as u64).saturating_mul(8);
        DemEstimate {
            cols,
            rows,
            grid_bytes,
            stride_to_fit: stride_under_threshold(cols, rows),
        }
    }

    /// The estimate over a **window list** — the shape `TOOL-149`'s tiled
    /// import needs (D12): one `DemEstimate` whose `cols`/`rows` are the
    /// summed kept samples per axis across windows and whose `grid_bytes`
    /// sums them. With one window it is exactly
    /// [`DemGrid::estimate_grid_bytes`].
    ///
    /// Summed per axis rather than per window's bytes alone because the
    /// record reports one grid shape; a tiled import's tiles abut, so the
    /// user-facing sentence is about the terrain's total extent, not a list
    /// of tile sizes. `windows` entries are `(cols, rows)` kept-sample
    /// counts per tile, because a header-only caller (the pre-mint policy)
    /// and a parsed-grid caller (this one) both have them.
    pub fn estimate_windows_bytes(windows: &[(usize, usize)]) -> DemEstimate {
        let (mut cols, mut rows, mut bytes) = (0usize, 0usize, 0u64);
        for &(c, r) in windows {
            cols = cols.saturating_add(c);
            rows = rows.saturating_add(r);
            bytes = bytes.saturating_add((c as u64).saturating_mul(r as u64).saturating_mul(8));
        }
        DemEstimate {
            cols,
            rows,
            grid_bytes: bytes,
            stride_to_fit: stride_under_threshold(cols, rows),
        }
    }

    /// The retained-set verdict of an import whose kept shapes are
    /// `windows` — the sum [`estimate_windows_bytes`] prices, judged against
    /// [`RETAINED_IMPORT_CEILING_BYTES`] (`TOOL-318`). `windows` entries are
    /// `(cols, rows)` kept-sample counts per tile, exactly as the estimator
    /// takes them; an empty list is a zero estimate, `Within` with nothing
    /// to refuse.
    ///
    /// The summed estimate's own `stride_to_fit` is the *warning*
    /// threshold's field, and the warning stays warn-only (D88): this
    /// verdict answers the ceiling alone. Its stride advice — the
    /// `ExceedsWithStride` payload — reuses the axis-summed walk
    /// [`stride_under_retained_ceiling`] already is, first-fit over a
    /// monotone fall. For the single window that IS
    /// [`estimate_retained_import`]'s own answer; for tiles it is the least
    /// *uniform* decimation, sufficient because decimating every tile by it
    /// brings the sum under the ceiling, and never claimed as the least
    /// per-tile answer.
    ///
    /// `ExceedsNoFit` is **not emitted for a multi-window list**: the
    /// axis-summed shape a stride walk would decimate is not the import's
    /// own when tiles abut, so "no stride fits the summed axes" says
    /// nothing about the tiles — and a huge enough sum keeps the tile
    /// arithmetic in its saturating region, where the walk halts at a
    /// pinned `u64::MAX` verdict that would fabricate a nonsense stride.
    /// Tiles past the ceiling take the `ExceedsNoFit` arm and its
    /// alternative-shapes advice, which is always true.
    pub fn retained_verdict(windows: &[(usize, usize)]) -> RetainedVerdict {
        let estimate = Self::estimate_windows_bytes(windows);
        let retained = estimate_retained_import(estimate.cols, estimate.rows);
        if retained.retained_bytes <= RETAINED_IMPORT_CEILING_BYTES {
            return RetainedVerdict::Within(retained);
        }
        match (windows.len(), retained.stride_to_fit) {
            (1, Some(n)) => RetainedVerdict::ExceedsWithStride(retained, n),
            _ => RetainedVerdict::ExceedsNoFit(retained),
        }
    }

    /// Hand the grid to `F9a`'s [`Heightfield`], nodata resolved by the
    /// caller's declared `fill` — **moving** the elevation storage, so a
    /// Stockholm tile crosses the kernel boundary without a copy.
    ///
    /// `model_origin` is the document-origin easting/northing the model
    /// already lives relative to (invariant 3): the `Heightfield` is built in
    /// model coordinates, and the DEM's map coordinates land relative to it —
    /// the georeferencing itself is metadata on the `Site` element, `F9c`'s
    /// field, not a translation baked into geometry.
    ///
    /// Refuses (typed, never a panic) when the grid cannot span a surface:
    /// holes with no fill declared, a non-finite fill, `LowestMeasured` on an
    /// all-nodata grid, or fewer than two samples in a direction — the last
    /// being `Heightfield::new`'s own refusal surfaced as
    /// [`DemImportError::DegenerateGrid`] rather than an `Option` the caller
    /// has to re-explain.
    pub fn into_heightfield(
        self,
        model_origin: DVec2,
        fill: NodataFill,
    ) -> Result<Heightfield, DemImportError> {
        let (cols, rows) = self.dimensions();
        let cell = self.header.cell_size();
        let fill_value = match fill {
            NodataFill::Constant(v) => {
                if !v.is_finite() {
                    return Err(DemImportError::NonFiniteFill { value: v });
                }
                Some(v)
            }
            NodataFill::LowestMeasured => {
                let lowest = self.elevations.iter().flatten().copied().reduce(f64::min);
                match lowest {
                    Some(v) => Some(v),
                    None if self.elevations.iter().all(Option::is_none) => {
                        return Err(DemImportError::AllNodata);
                    }
                    // No holes: the fill never applies, so there is nothing
                    // to measure — the grid hands over untouched.
                    None => None,
                }
            }
        };
        let nodatas = self.nodata_count();
        if nodatas > 0 && fill_value.is_none() {
            return Err(DemImportError::NodataUnresolved { cells: nodatas });
        }
        // Every slot is Some by the check above: a measured cell is itself,
        // a hole takes the declared fill. `expect` with the invariant named —
        // the alternative is silently inventing a zero, which is the lie this
        // whole type exists to prevent.
        let z: Vec<f64> = self
            .elevations
            .into_iter()
            .map(|e| {
                e.or(fill_value)
                    .expect("nodata check above guarantees a value in every cell")
            })
            .collect();
        let origin = DVec3::new(
            self.header.origin().x - model_origin.x,
            self.header.origin().y - model_origin.y,
            0.0,
        );
        Heightfield::new(origin, cell, cell, cols, rows, z)
            .ok_or(DemImportError::DegenerateGrid { cols, rows })
    }

    /// **The model-origin policy** (task `TOOL-140`): the `model_origin` a
    /// [`DemGrid::into_heightfield`] call must use, and the refusal when the
    /// terrain cannot be anchored inside the D8 model domain.
    ///
    /// The policy, in one place because every importer faces it:
    ///
    /// 1. **A georeferenced document** passes its georef's eastings/northings
    ///    (the model base point's map position — `MapConversion::eastings` /
    ///    `northings`): the terrain lands where the survey says it is,
    ///    beside whatever the model already holds.
    /// 2. **An ungeoreferenced document** re-anchors to the grid itself: the
    ///    window's own south-west corner becomes the model origin, so the
    ///    terrain lands at the origin — the window's position is the only
    ///    geography the document has, and this import is where it enters.
    ///    What this arm must never do is *clamp or recenter a georeferenced
    ///    import*: a moved terrain is a wrong terrain, and the failure this
    ///    policy exists against is precisely the silent one.
    /// 3. **Either way, the placed window is checked against the D8 ±1e4 m
    ///    model domain** ([`MODEL_DOMAIN_HALF_EXTENT`]). A window that lands
    ///    outside refuses, typed, with the offset named — f64 resolves
    ///    ~2e-12 m at 1e4 m but the kernel's tolerances are stated for that
    ///    band, and an import outside it degrades every algorithm the
    ///    terrain later meets without a word.
    ///
    /// `document_origin` is `Some(eastings, northings)` in case 1 and `None`
    /// in case 2. The returned origin is what
    /// [`DemGrid::into_heightfield`] takes.
    ///
    /// # The extension this leaves room for (D12)
    ///
    /// Tiled/LOD terrain (multi-window imports) extends this per-window: each
    /// window calls [`DemGrid::resolve_model_origin`] with the same document
    /// origin and is checked independently, so a county of tiles refuses only
    /// at the band's edge. A single-global-origin policy would not extend —
    /// it would have to be revisited the day a second window arrives, which
    /// is exactly the rewrite D12 says to leave room out of.
    pub fn resolve_model_origin(
        &self,
        document_origin: Option<DVec2>,
    ) -> Result<DVec2, DemImportError> {
        let origin = document_origin.unwrap_or_else(|| self.header.origin());
        self.check_domain(origin)?;
        Ok(origin)
    }

    /// The domain check of [`DemGrid::resolve_model_origin`], separated so the
    /// policy's two arms share one refusal: the placed window — SW corner to
    /// NE corner in model coordinates — must sit inside ±1e4 m on both axes.
    fn check_domain(&self, model_origin: DVec2) -> Result<(), DemImportError> {
        let sw = self.header.origin() - model_origin;
        let ne = self.header.extent_ne() - model_origin;
        let lo = sw.min(ne);
        let hi = sw.max(ne);
        let (west, south, east, north) = (lo.x, lo.y, hi.x, hi.y);
        let inside = west >= -MODEL_DOMAIN_HALF_EXTENT
            && south >= -MODEL_DOMAIN_HALF_EXTENT
            && east <= MODEL_DOMAIN_HALF_EXTENT
            && north <= MODEL_DOMAIN_HALF_EXTENT;
        if inside {
            return Ok(());
        }
        Err(DemImportError::OutsideModelDomain {
            west,
            south,
            east,
            north,
        })
    }
}

/// Why a DEM could not be imported.
///
/// Every variant says, in its `Display`, what the file or the query did and
/// what to do about it — an import refusal the chrome can print verbatim.
#[derive(Clone, Debug, PartialEq)]
pub enum DemImportError {
    /// The opening lines do not name a format this importer reads. ESRI ASCII
    /// grid is the accepted encoding today; a GeoTIFF is the reserved backend
    /// (D12), not a silently-misparsed one.
    UnknownFormat,
    /// A header key this reader needs is absent (`ncols` present, one of
    /// `nrows` / `xllcorner` / `yllcorner` / `cellsize` missing).
    MissingHeaderKey {
        /// The key, lower-case as the reader normalises it.
        key: &'static str,
    },
    /// A header line is not `key value`, or a value does not parse as the
    /// number its key holds.
    MalformedHeader {
        /// The line (1-based, as an editor numbers it).
        line: usize,
    },
    /// `ncols` or `nrows` is not a positive sample count.
    BadDimensions {
        /// The offending key.
        key: &'static str,
        /// What the header declared for it.
        declared: i64,
    },
    /// `cellsize` is not a positive finite number of metres.
    UnsupportedCell {
        /// Why.
        detail: &'static str,
    },
    /// The file registers its grid by cell centre (`xllcenter`/`yllcenter`) —
    /// the corner registration this reader normalises is the other
    /// convention, and guessing half a cell shifts the whole site silently.
    UnsupportedRegistration,
    /// Fewer samples than `ncols × nrows` survived the scan — a truncated
    /// export. The count actually found is reported, never trusted blindly.
    Truncated {
        /// Samples the header promised (post-window).
        expected: usize,
        /// Samples the file carried (inside the window).
        found: usize,
    },
    /// More samples than the grid holds — the export and its header disagree,
    /// and silently dropping the tail could drop the site's row.
    ExcessSamples {
        /// Samples the header promised (post-window).
        expected: usize,
    },
    /// A header value or sample does not parse as a finite number.
    MalformedSample {
        /// The line (1-based).
        line: usize,
    },
    /// The query's window kept no sample — it misses the grid entirely.
    WindowEmpty,
    /// `stride: Some(0)` — a decimation of nothing keeps nothing.
    ZeroStride,
    /// The grid read clean but has nodata holes and the caller declared no
    /// [`NodataFill`] for them at the kernel boundary.
    NodataUnresolved {
        /// How many cells are holes.
        cells: usize,
    },
    /// `NodataFill::LowestMeasured` on a grid with no measured cell at all.
    AllNodata,
    /// A non-finite `NodataFill::Constant` — a fill that names no elevation.
    NonFiniteFill {
        /// What was passed.
        value: f64,
    },
    /// The window, placed at the resolved model origin, would land outside
    /// the D8 ±1e4 m model domain ([`MODEL_DOMAIN_HALF_EXTENT`]) — kernel
    /// tolerances are stated for that band, and importing past it degrades
    /// them silently. Never a clamp or recenter: re-anchor the document (set
    /// its georef so the site lands at the origin) and import again.
    OutsideModelDomain {
        /// The placed window's west edge, model metres from the origin.
        west: f64,
        /// South edge.
        south: f64,
        /// East edge.
        east: f64,
        /// North edge.
        north: f64,
    },
    /// The grid passed to [`DemGrid::into_heightfield`] has fewer than two
    /// samples in a direction — `Heightfield::new`'s refusal, surfaced with
    /// the dimensions that caused it.
    DegenerateGrid {
        /// What the grid carried.
        cols: usize,
        /// What the grid carried.
        rows: usize,
    },
    /// The GeoTIFF backend (`TOOL-151`) could not stand behind the read: the
    /// codec refused the bytes (a TIFF that is not a readable DEM), or the
    /// file's own conventions are ones this importer does not read (a
    /// rotated/skewed grid, a south-up or non-square cell, a band this reader
    /// cannot interpret as elevations). The codec's own words are carried
    /// verbatim so the record says what to fix, never a bare "read failed".
    GeoTiffRead {
        /// What the codec or the convention guard said, in words.
        detail: String,
    },
}

impl fmt::Display for DemImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownFormat => f.write_str(
                "these bytes name no DEM format this importer reads; ESRI ASCII grid (.asc) is \
                 the accepted encoding today",
            ),
            Self::MissingHeaderKey { key } => write!(
                f,
                "the header never declares {key}, so the grid's own shape is unknown"
            ),
            Self::MalformedHeader { line } => write!(
                f,
                "line {line}: expected a DEM header key and its value (ncols, nrows, xllcorner, \
                 yllcorner, cellsize, NODATA_value)"
            ),
            Self::BadDimensions { key, declared } => write!(
                f,
                "the header declares {key} = {declared}, which is not a positive sample count"
            ),
            Self::UnsupportedCell { detail } => write!(f, "unsupported grid cell: {detail}"),
            Self::UnsupportedRegistration => f.write_str(
                "the grid is registered by cell centre (xllcenter/yllcenter), which this importer \
                 does not read; re-export with corner registration (xllcorner/yllcorner)",
            ),
            Self::Truncated { expected, found } => write!(
                f,
                "the header promises {expected} samples and the file ends after {found} — the \
                 export is truncated"
            ),
            Self::ExcessSamples { expected } => write!(
                f,
                "the header promises {expected} samples and the file carries more — the export \
                 and its header disagree"
            ),
            Self::MalformedSample { line } => {
                write!(f, "line {line}: a value is not a finite number of metres")
            }
            Self::WindowEmpty => f.write_str(
                "the window keeps no sample of this grid — it misses the terrain entirely",
            ),
            Self::ZeroStride => f.write_str("a decimation stride of 0 keeps no samples"),
            Self::NodataUnresolved { cells } => write!(
                f,
                "the grid has {cells} nodata cell(s); declare a fill (sea level, lowest \
                 measured) so no terrain is invented silently"
            ),
            Self::AllNodata => {
                f.write_str("every cell is nodata, so there is no measured elevation to fill from")
            }
            Self::NonFiniteFill { value } => {
                write!(f, "a nodata fill of {value} names no elevation")
            }
            Self::OutsideModelDomain {
                west,
                south,
                east,
                north,
            } => write!(
                f,
                "the terrain window would span ({west:.1}, {south:.1}) to ({east:.1}, \
                 {north:.1}) m from the model origin, outside the ±{:.0} m domain the kernel's \
                 tolerances are stated for; re-anchor the document's georeference so the site \
                 lands at the origin and import again",
                MODEL_DOMAIN_HALF_EXTENT
            ),
            Self::DegenerateGrid { cols, rows } => write!(
                f,
                "the queried grid is {cols} × {rows}; a heightfield needs at least 2 × 2 samples \
                 to span a surface"
            ),
            Self::GeoTiffRead { detail } => write!(f, "the GeoTIFF could not be read: {detail}"),
        }
    }
}

impl std::error::Error for DemImportError {}

/// Import the DEM in `bytes`, reduced by `query` — the format-detecting front
/// door. Two backends live behind it: ESRI ASCII grid and GeoTIFF (the
/// reserved arm `TOOL-151` filled per D89's re-weigh); see the module docs.
/// Callers never name a format — the door sniffs the bytes.
///
/// No `&Tolerance`: nothing here is a tolerant comparison — the grid is the
/// file's, exactly, and the kernel's own tolerance takes over the moment
/// [`DemGrid::into_heightfield`] hands it across.
pub fn import_dem(bytes: &[u8], query: &DemQuery) -> Result<DemGrid, DemImportError> {
    // The door's whole detection: a TIFF opens with a two-byte byte-order mark
    // and the 42 magic, little- or big-endian. Anything else falls through to
    // the `.asc` text reader, whose own `UnknownFormat` arm is the refusal for
    // bytes that name no format at all — so the two backends share one refusal
    // vocabulary and a misparsed file is never silently re-read as the other.
    if is_tiff(bytes) {
        return read_geotiff(bytes, query);
    }
    read_esri_ascii(bytes, query)
}

/// The TIFF magic, both byte orders: `II*\0` (little) / `MM\0*` (big). The
/// BigTIFF variant (`43` instead of `42`) is refused inside the backend as
/// unreadable today rather than detected away here — it is still a TIFF.
fn is_tiff(bytes: &[u8]) -> bool {
    let b = bytes;
    (b.starts_with(b"II") && b.get(2) == Some(&42) && b.get(3) == Some(&0))
        || (b.starts_with(b"MM") && b.get(2) == Some(&0) && b.get(3) == Some(&42))
        || (b.starts_with(b"II") && b.get(2) == Some(&43) && b.get(3) == Some(&0))
        || (b.starts_with(b"MM") && b.get(2) == Some(&0) && b.get(3) == Some(&43))
}

/// Import the DEM in `bytes` with its `.prj` sidecar in `prj` — the same read
/// as [`import_dem`], plus the horizontal-CRS hint the grid format itself
/// never carries (task `TOOL-143`).
///
/// A sidecar is one WKT line, and this function is deliberately **not** a WKT
/// parser: it lifts the one fact the CRS guard needs — the name — and leaves
/// the rest of the line uninterpreted, because a projection engine is the
/// named extension (`PLAN.d/TOOL-143.md`), not this row. A line with no
/// readable name yields `None`, exactly like no sidecar — the guard's
/// `Undeclared` arm — rather than an error: a `.prj` this reader cannot lift
/// a name from is data it cannot stand behind, and surfacing *unknown* is
/// the honest answer the guard exists to record. An `EPSG:nnnn` authority
/// code in the line yields the canonical `EPSG:nnnn` name, which
/// [`crate::model::ProjectedCrs`]'s own parse already recognises — so the
/// two spellings Lantmäteriet and QGIS write for one CRS meet in the
/// guard's alias table, not here.
///
/// Whitespace-only is no sidecar at all: `Some(b"  \n")` reads as `None`.
pub fn import_dem_with_prj(
    bytes: &[u8],
    prj: Option<&[u8]>,
    query: &DemQuery,
) -> Result<DemGrid, DemImportError> {
    let mut grid = import_dem(bytes, query)?;
    grid.header.crs_hint = prj.and_then(prj_crs_name);
    Ok(grid)
}

/// Every quoted string of a WKT line, in file order: `PROJCS["a",GEOGCS["b"]]`
/// yields `["a", "b"]`. The `.prj` reader's one primitive — WKT structure is
/// bracket nesting, but the two facts this row lifts (the root node's name,
/// an authority's two strings) are both "strings at known positions", so a
/// scanner is the whole parser and no bracket matching is owed.
fn wkt_strings(text: &str) -> Vec<&str> {
    let mut strings = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('"') {
        let after = &rest[open + 1..];
        // An unclosed quote ends the line's readable strings: a truncated
        // name is not a name to match against.
        let Some(close) = after.find('"') else { break };
        strings.push(&after[..close]);
        rest = &after[close + 1..];
    }
    strings
}

/// The CRS name a `.prj` line declares, as the caller-facing string the guard
/// compares: the `EPSG:nnnn` authority code when the line tags one, else the
/// root node's name (the line's first quoted string). `None` when the line
/// carries neither — the guard's `Undeclared` arm, rather than a guess.
///
/// The root-name rule rather than a last-string one: WKT nests inner names
/// (`GEOGCS` inside `PROJCS`, a `UNIT` inside that), and the root's name is
/// the one a user names their CRS by; an inner name would silently report a
/// geographic base as the projected system. The authority is read only when
/// it names `EPSG` (a `LOCAL_CS` authority is nobody's registry), and a code
/// that is not the digits `ProjectedCrs` itself accepts is dropped, not
/// guessed.
fn prj_crs_name(prj: &[u8]) -> Option<String> {
    // UTF-8 with replacement, as the grid reader itself: a damaged byte fails
    // the quotes it lands in rather than corrupting a name silently.
    let text = String::from_utf8_lossy(prj);
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let strings = wkt_strings(text);
    // `AUTHORITY["EPSG","3011"]` — the registry's own spelling, which a user
    // types into `Crs=` as `EPSG:3011` and `ProjectedCrs::from_epsg` writes.
    // The pair is the two strings immediately following an `AUTHORITY[`
    // keyword, not any adjacent window: a nested node can sit between two
    // strings without being an authority.
    let authority = text.match_indices("AUTHORITY").find_map(|(at, _)| {
        let rest = &text[at + "AUTHORITY".len()..];
        let open = rest.find('[')?;
        let pair = wkt_strings(&rest[open..]);
        let [name, code] = pair.as_slice() else {
            return None;
        };
        if !name.eq_ignore_ascii_case("EPSG") {
            return None;
        }
        if code.is_empty() || !code.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        Some(format!("EPSG:{code}"))
    });
    // Prefer the authority code when both exist: it is the spelling the
    // document's own `Crs=` option produces, so the guard's exact-name branch
    // meets the file where the document already is. The root name stays the
    // fallback for the common no-authority line.
    authority.or_else(|| strings.first().map(|s| (*s).to_owned()))
}

/// The declared geometry of a file, resolved from its header before the scan:
/// every bound below is derived from these, never from a count read
/// mid-stream.
struct DeclaredGrid {
    ncols: usize,
    nrows: usize,
    xll: f64,
    yll: f64,
    cell: f64,
    nodata: Option<f64>,
}

/// The query resolved against a declared grid: which source columns/rows
/// survive, and the shape of the output they accumulate into.
struct ScanPlan {
    col_range: std::ops::Range<usize>,
    row_range: std::ops::Range<usize>,
    stride: usize,
    kept_cols: usize,
    kept_rows: usize,
}

/// The scan's mutable state: where the stream is, and what the kept blocks
/// have accumulated. One value, moved through the loop — two closures over
/// the same fields is a borrow fight the type system is right to refuse.
struct ScanCursor<'a> {
    declared: &'a DeclaredGrid,
    plan: &'a ScanPlan,
    sums: Vec<f64>,
    counts: Vec<usize>,
    /// Sample rows seen, north first (file order).
    file_row: usize,
    /// Samples seen on the current row.
    col_in_row: usize,
    /// Samples parsed inside the window.
    seen: usize,
    /// The file carried more samples than the header promises.
    excess: bool,
}

impl ScanCursor<'_> {
    /// One whitespace-separated token of the sample stream.
    fn word(&mut self, word: &str, line_no: usize) -> Result<(), DemImportError> {
        let v = parse_finite(word, line_no)?;
        if self.file_row >= self.declared.nrows || self.col_in_row >= self.declared.ncols {
            self.excess = true;
            return Ok(());
        }
        let j = self.declared.nrows - 1 - self.file_row;
        let i = self.col_in_row;
        self.col_in_row += 1;
        if self.col_in_row == self.declared.ncols {
            self.file_row += 1;
            self.col_in_row = 0;
        }
        if !self.plan.col_range.contains(&i) || !self.plan.row_range.contains(&j) {
            return Ok(());
        }
        self.seen += 1;
        if self.declared.nodata == Some(v) {
            return Ok(()); // a hole: neither sum nor count
        }
        let bi = (i - self.plan.col_range.start) / self.plan.stride;
        let bj = (j - self.plan.row_range.start) / self.plan.stride;
        let slot = bj * self.plan.kept_cols + bi;
        self.sums[slot] += v;
        self.counts[slot] += 1;
        Ok(())
    }
}

/// The ESRI ASCII grid backend: header keys case-insensitive in any order,
/// `NODATA_value` optional, samples whitespace-separated, north row first.
fn read_esri_ascii(bytes: &[u8], query: &DemQuery) -> Result<DemGrid, DemImportError> {
    // UTF-8 with replacement, as `import_dxf`: every byte this reader acts on
    // (keys, digits, signs, `e`, `.`) is ASCII, so a damaged byte becomes a
    // replacement character and fails the number parse as a typed refusal
    // rather than corrupting an elevation silently.
    let text = String::from_utf8_lossy(bytes);
    let mut lines = text.lines().enumerate();

    // ── Header ──────────────────────────────────────────────────────────
    // The header is the run of `key value` lines that opens the file; the
    // first line that is not one is where samples begin. Presence is tracked
    // per key rather than by position: ESRI writes them in any order.
    let mut ncols: Option<usize> = None;
    let mut nrows: Option<usize> = None;
    let mut xll: Option<f64> = None;
    let mut yll: Option<f64> = None;
    let mut cell: Option<f64> = None;
    let mut nodata: Option<f64> = None;
    let mut first_samples: Option<(usize, String)> = None;
    let mut keys_seen = 0usize;

    for (line_no, line) in lines.by_ref() {
        let line_no = line_no + 1; // 1-based, as an editor numbers it
        let mut words = line.split_whitespace();
        let Some(key) = words.next() else { continue }; // blank line
        let lower = key.to_ascii_lowercase();
        let known = matches!(
            lower.as_str(),
            "ncols"
                | "nrows"
                | "xllcorner"
                | "yllcorner"
                | "xllcenter"
                | "yllcenter"
                | "cellsize"
                | "nodata_value"
        );
        if !known {
            // A sample row holds numbers, never a key — the header is done.
            first_samples = Some((line_no, line.to_string()));
            break;
        }
        keys_seen += 1;
        if keys_seen > HEADER_KEYS_MAX {
            // ESRI defines six keys; a longer key-run is a foreign format
            // wearing a similar header, not a grid with extra metadata.
            return Err(DemImportError::MalformedHeader { line: line_no });
        }
        if lower == "xllcenter" || lower == "yllcenter" {
            return Err(DemImportError::UnsupportedRegistration);
        }
        let value = words
            .next()
            .ok_or(DemImportError::MalformedHeader { line: line_no })?;
        match lower.as_str() {
            "ncols" => ncols = Some(parse_count(value, line_no, "ncols")?),
            "nrows" => nrows = Some(parse_count(value, line_no, "nrows")?),
            "xllcorner" => xll = Some(parse_finite(value, line_no)?),
            "yllcorner" => yll = Some(parse_finite(value, line_no)?),
            "cellsize" => {
                let c = parse_finite(value, line_no)?;
                if c <= 0.0 {
                    return Err(DemImportError::UnsupportedCell {
                        detail: "cellsize is not a positive number of metres",
                    });
                }
                cell = Some(c);
            }
            "nodata_value" => nodata = Some(parse_finite(value, line_no)?),
            _ => unreachable!("the `known` gate above names every key here"),
        }
    }

    // `ncols` is the one key a DEM of this family cannot do without: absent,
    // the bytes never named the format at all.
    let Some(ncols) = ncols else {
        return Err(DemImportError::UnknownFormat);
    };
    let nrows = nrows.ok_or(DemImportError::MissingHeaderKey { key: "nrows" })?;
    let xll = xll.ok_or(DemImportError::MissingHeaderKey { key: "xllcorner" })?;
    let yll = yll.ok_or(DemImportError::MissingHeaderKey { key: "yllcorner" })?;
    let cell = cell.ok_or(DemImportError::MissingHeaderKey { key: "cellsize" })?;
    let declared = DeclaredGrid {
        ncols,
        nrows,
        xll,
        yll,
        cell,
        nodata,
    };

    // ── Plan ────────────────────────────────────────────────────────────
    let plan = plan_scan(&declared, query)?;
    // A hostile header can declare 10¹² × 10¹²: `expected` exists only to be
    // compared against a count of samples actually parsed, so saturate rather
    // than overflow — the refusal (truncation, or excess) reads the same.
    let expected = (plan.col_range.end - plan.col_range.start)
        .saturating_mul(plan.row_range.end - plan.row_range.start);

    // ── Scan ────────────────────────────────────────────────────────────
    // Samples stream north row first; source row j (south = 0) is
    // `nrows - 1 - file_row`. Kept blocks accumulate in row-major order over
    // the OUTPUT grid: a source sample (i, j) lands in block
    // ((i - col0) / stride, (j - row0) / stride).
    let mut scan = ScanCursor {
        declared: &declared,
        plan: &plan,
        sums: vec![0.0f64; plan.kept_cols * plan.kept_rows],
        counts: vec![0usize; plan.kept_cols * plan.kept_rows],
        file_row: 0,
        col_in_row: 0,
        seen: 0,
        excess: false,
    };

    let scan_line = |line_no: usize, line: &str, scan: &mut ScanCursor| {
        for word in line.split_whitespace() {
            scan.word(word, line_no)?;
        }
        Ok::<_, DemImportError>(())
    };

    if let Some((line_no, first)) = first_samples {
        scan_line(line_no, &first, &mut scan)?;
    }
    for (line_no, line) in lines {
        scan_line(line_no + 1, line, &mut scan)?;
    }

    if scan.excess {
        return Err(DemImportError::ExcessSamples { expected });
    }
    if scan.seen < expected {
        return Err(DemImportError::Truncated {
            expected,
            found: scan.seen,
        });
    }

    let elevations: Vec<Option<f64>> = scan
        .sums
        .iter()
        .zip(scan.counts.iter())
        .map(|(&sum, &count)| {
            if count == 0 {
                None
            } else {
                let v = sum / count as f64;
                debug_assert!(v.is_finite(), "an average of finite samples is finite");
                Some(v)
            }
        })
        .collect();

    Ok(DemGrid {
        header: DemHeader {
            origin: DVec2::new(
                declared.xll + plan.col_range.start as f64 * declared.cell,
                declared.yll + plan.row_range.start as f64 * declared.cell,
            ),
            cell: declared.cell * plan.stride as f64,
            nodata: declared.nodata,
            cols: plan.kept_cols,
            rows: plan.kept_rows,
            crs_hint: None,
        },
        elevations,
    })
}

/// The GeoTIFF backend (`TOOL-151`, D89's re-weigh). The codec is
/// `geotiff-reader` — pure Rust, so invariant 1 holds and no `purity.rs`
/// exception is owed. It fills the SAME [`DemGrid`] the `.asc` path fills:
/// same [`plan_scan`] window+stride arithmetic (never materialising the
/// county — the pixel window is read once and reduced during the scan), same
/// nodata-kept-as-`None` policy, same south-west-origin row-major contract.
///
/// The two conventions the `.asc` reader refuses, this reader refuses too,
/// in its own words, because a GeoTIFF can express them where `.asc` cannot:
/// a **rotated or skewed** grid (the affine transform has cross-terms) is the
/// "rotated grids do not parse" rule of the module docs — this is a decimation
/// filter, not a warp; and a **non-square** cell (`pixel_width ≠
/// |pixel_height|`) breaks the square-cell contract `DemHeader::cell_size`
/// carries, so it refuses rather than pick one axis and silently resample the
/// other. A north-up, square-cell DEM is what Lantmäteriet's grid ships, and
/// it is the only shape `into_heightfield` can draw without resampling.
fn read_geotiff(bytes: &[u8], query: &DemQuery) -> Result<DemGrid, DemImportError> {
    use geotiff_reader::GeoTiffFile;

    // `from_bytes` takes ownership of the buffer; the caller's `&[u8]` is
    // copied once. The codec then holds the TIFF and decodes windows out of it,
    // which is the streamed posture the brief requires — no second copy of the
    // raster is built to satisfy a borrow.
    let file =
        GeoTiffFile::from_bytes(bytes.to_vec()).map_err(|e| DemImportError::GeoTiffRead {
            detail: format!("not a readable GeoTIFF: {e}"),
        })?;

    // ── The grid's declared shape, from the metadata, never from a sample ──
    let transform = file.transform().ok_or(DemImportError::GeoTiffRead {
        detail: "no georeferencing transform (tiepoint/pixel-scale or \
                 transformation matrix); the file is a TIFF image, not a DEM"
            .into(),
    })?;
    let ncols = file.width() as usize;
    let nrows = file.height() as usize;
    if ncols == 0 || nrows == 0 {
        return Err(DemImportError::GeoTiffRead {
            detail: "the raster is empty".into(),
        });
    }

    // The convention guard, stated once: north-up and square-cell, or a typed
    // refusal. Skew is the rotated grid; unequal axes are the non-square cell.
    // The comparison is exact only against zero for skew (a file either
    // declares a cross-term or it does not), and tolerant-free for the cell:
    // the two axes of a square grid are written equal, so `!=` on the f64s is
    // the file's own statement, not a tolerance guess.
    if transform.skew_x != 0.0 || transform.skew_y != 0.0 {
        return Err(DemImportError::GeoTiffRead {
            detail: "a rotated or skewed grid (the transform has cross-terms); \
                     this importer reads north-up grids only"
                .into(),
        });
    }
    let cell_x = transform.pixel_width;
    let cell_y = transform.pixel_height;
    if !(cell_x.is_finite() && cell_y.is_finite() && cell_x > 0.0 && cell_y != 0.0) {
        return Err(DemImportError::GeoTiffRead {
            detail: "a degenerate pixel scale (non-finite or non-positive)".into(),
        });
    }
    if cell_x != cell_y.abs() {
        return Err(DemImportError::UnsupportedCell {
            detail: "the GeoTIFF's cell is not square (pixel_width ≠ |pixel_height|); \
                     a DEM grid is square, and this importer does not resample",
        });
    }
    let cell = cell_x;

    // The south-west corner of the south-west cell — the `xllcorner/yllcorner`
    // convention `DemHeader::origin` carries. For a north-up grid the transform
    // origin is the NORTH-west corner, so y walks down `nrows` cells; a
    // south-up file (positive pixel_height, the rare case) keeps its own
    // origin's corner.
    let (origin_x, origin_y) = if cell_y < 0.0 {
        (
            transform.origin_x,
            transform.origin_y + nrows as f64 * cell_y,
        )
    } else {
        (transform.origin_x, transform.origin_y)
    };
    let declared = DeclaredGrid {
        ncols,
        nrows,
        xll: origin_x,
        yll: origin_y,
        cell,
        // The GDAL nodata tag is a string the file writes; parsed to the f64
        // sentinel the grid's holes compare against. An absent tag is `None`,
        // exactly as a `.asc` with no `NODATA_value` key.
        nodata: file.nodata().and_then(|s| s.trim().parse::<f64>().ok()),
    };

    // ── Plan: the SAME window+stride arithmetic the `.asc` scan uses ──
    let plan = plan_scan(&declared, query)?;

    // ── Scan: read the pixel window once, reduce into the kept blocks ──
    //
    // `read_band_window` decodes only the window's pixels (band 0 — a DEM is a
    // single-band elevation raster), never the whole raster, so a county-size
    // file is not materialised. The window is the plan's source rectangle in
    // the file's own (north-first) row order: file row `fr` is source row
    // `j = nrows - 1 - fr`, so the plan's kept source rows
    // `[row0, row1)` are file rows `[nrows - row1, nrows - row0)`.
    let col0 = plan.col_range.start;
    let row0 = plan.row_range.start;
    let win_cols = plan.col_range.len();
    let win_rows = plan.row_range.len();
    let file_row_off = nrows - plan.row_range.end;
    let raster = file
        .read_band_window::<f64>(0, file_row_off, col0, win_rows, win_cols)
        .map_err(|e| DemImportError::GeoTiffRead {
            detail: format!("the band could not be decoded as f64 elevations: {e}"),
        })?;

    // Accumulate into the kept blocks, identical to the `.asc` scan's reduce:
    // a source sample (i, j) lands in block ((i - col0)/stride, (j - row0)/stride).
    let mut sums = vec![0.0f64; plan.kept_cols * plan.kept_rows];
    let mut counts = vec![0usize; plan.kept_cols * plan.kept_rows];
    for wr in 0..win_rows {
        // The window's row `wr` is file row `file_row_off + wr`, source row
        // `j = nrows - 1 - (file_row_off + wr)`.
        let j = nrows - 1 - (file_row_off + wr);
        if !plan.row_range.contains(&j) {
            continue;
        }
        let bj = (j - row0) / plan.stride;
        for wc in 0..win_cols {
            let i = col0 + wc;
            let v = raster[[wr, wc]];
            if !v.is_finite() {
                return Err(DemImportError::GeoTiffRead {
                    detail: "a non-finite elevation sample (NaN or infinite)".into(),
                });
            }
            if declared.nodata == Some(v) {
                continue; // a hole: neither sum nor count
            }
            let bi = (i - col0) / plan.stride;
            let slot = bj * plan.kept_cols + bi;
            sums[slot] += v;
            counts[slot] += 1;
        }
    }

    let elevations: Vec<Option<f64>> = sums
        .iter()
        .zip(counts.iter())
        .map(|(&sum, &count)| {
            if count == 0 {
                None
            } else {
                let v = sum / count as f64;
                debug_assert!(v.is_finite(), "an average of finite samples is finite");
                Some(v)
            }
        })
        .collect();

    // The CRS hint is the one thing GeoTIFF carries that `.asc` never does:
    // the GeoKeys' EPSG code, as the canonical `EPSG:nnnn` spelling the
    // document's own `Crs=` option and `ProjectedCrs::named` already parse —
    // so TOOL-143's guard meets the file where the document already is. No
    // EPSG is `None` (the guard's `Undeclared` arm), never a guessed name.
    let crs_hint = file.epsg().map(|code| format!("EPSG:{code}"));

    Ok(DemGrid {
        header: DemHeader {
            origin: DVec2::new(
                declared.xll + col0 as f64 * declared.cell,
                declared.yll + row0 as f64 * declared.cell,
            ),
            cell: declared.cell * plan.stride as f64,
            nodata: declared.nodata,
            cols: plan.kept_cols,
            rows: plan.kept_rows,
            crs_hint,
        },
        elevations,
    })
}

/// Resolve the query against the declared grid, before any sample is read:
/// the kept source ranges, the stride, and the output's shape.
fn plan_scan(declared: &DeclaredGrid, query: &DemQuery) -> Result<ScanPlan, DemImportError> {
    let stride = match query.stride {
        None => 1,
        Some(0) => return Err(DemImportError::ZeroStride),
        Some(s) => s,
    };
    let (col_range, row_range) = match query.window {
        None => (0..declared.ncols, 0..declared.nrows),
        Some((min, max)) => {
            if !(min.is_finite() && max.is_finite()) || min.x >= max.x || min.y >= max.y {
                return Err(DemImportError::WindowEmpty);
            }
            // Sample (i, j) covers the cell [xll + i·cell, xll + (i+1)·cell):
            // the window keeps every column/row it touches, so the grid's own
            // edge is what the import reports — never the requested bbox
            // claiming coverage the grid does not have.
            let i0 = ((min.x - declared.xll) / declared.cell)
                .floor()
                .clamp(0.0, declared.ncols as f64) as usize;
            let i1 = ((max.x - declared.xll) / declared.cell)
                .ceil()
                .clamp(0.0, declared.ncols as f64) as usize;
            let j0 = ((min.y - declared.yll) / declared.cell)
                .floor()
                .clamp(0.0, declared.nrows as f64) as usize;
            let j1 = ((max.y - declared.yll) / declared.cell)
                .ceil()
                .clamp(0.0, declared.nrows as f64) as usize;
            if i0 >= i1 || j0 >= j1 {
                return Err(DemImportError::WindowEmpty);
            }
            (i0..i1, j0..j1)
        }
    };
    // Partial blocks at the range's far edge keep their smaller average.
    let kept_cols = col_range.len().div_ceil(stride);
    let kept_rows = row_range.len().div_ceil(stride);
    if kept_cols == 0 || kept_rows == 0 {
        return Err(DemImportError::WindowEmpty);
    }
    Ok(ScanPlan {
        col_range,
        row_range,
        stride,
        kept_cols,
        kept_rows,
    })
}

/// The largest dimension this reader plans for: 2³⁰ samples on a side. The
/// accumulation buffers are sized `kept_cols × kept_rows` BEFORE the scan
/// (windows arrive with the query, so a cutout of a huge grid is fine), and
/// an uncapped declaration is the "allocation on a count read out of the
/// file" §4.3.3 forbids. 2³⁰ × 2³⁰ at stride 1 is 2⁶⁰ samples — past any
/// real DEM (a 1 m grid of the whole Earth is ~5 × 10¹⁴) and past any
/// addressable buffer — so a larger claim is the file lying, not the reader
/// being small.
const MAX_DIMENSION: i64 = 1 << 30;

/// The smallest stride `n ≥ 2` whose kept grid
/// `ceil(cols/n) × ceil(rows/n) × 8` lands under
/// [`SIZE_WARNING_THRESHOLD_BYTES`], or `None` when `cols × rows` already
/// fits — the one piece of arithmetic [`DemEstimate`] needs that is not a
/// field read. Linear in the answer, and the answer is small (a 2³⁰-sample
/// grid fits at stride ~4096), so no closed form is worth its own test.
fn stride_under_threshold(cols: usize, rows: usize) -> Option<usize> {
    let fits = |n: usize| {
        let c = cols.div_ceil(n) as u64;
        let r = rows.div_ceil(n) as u64;
        c.saturating_mul(r).saturating_mul(8) <= SIZE_WARNING_THRESHOLD_BYTES
    };
    if fits(1) {
        return None;
    }
    let mut n = 2usize;
    while !fits(n) {
        n += 1;
    }
    Some(n)
}

/// The smallest stride `n ≥ 2` whose retained set
/// ([`retained_import_bytes`]) lands under
/// [`RETAINED_IMPORT_CEILING_BYTES`], or `None` when `cols × rows` already
/// fits — [`stride_under_threshold`]'s twin, for the refusal's advice
/// (`TOOL-213`). The same linear walk: the answer is small (the 8192²
/// Stockholm grid fits at stride 2) and monotone in `n` — every term of the
/// estimate falls as the stride rises — so the first fit is the least
/// decimation the advice can name. `pub` because the refusal names what the
/// file *cannot* do too: when even this walk finds no fit the sentence's
/// advice is a window or a tile, and knowing that is a compare, not a loop
/// the caller rewrites.
pub fn stride_under_retained_ceiling(cols: usize, rows: usize) -> Option<usize> {
    if retained_import_bytes(cols, rows) <= RETAINED_IMPORT_CEILING_BYTES {
        return None;
    }
    let mut n = 2usize;
    while retained_import_bytes(cols.div_ceil(n), rows.div_ceil(n)) > RETAINED_IMPORT_CEILING_BYTES
    {
        n += 1;
    }
    Some(n)
}

/// `ncols`/`nrows` must be a positive count within the planning cap.
fn parse_count(word: &str, line: usize, key: &'static str) -> Result<usize, DemImportError> {
    let v = word
        .parse::<i64>()
        .map_err(|_| DemImportError::MalformedHeader { line })?;
    if !(1..=MAX_DIMENSION).contains(&v) {
        return Err(DemImportError::BadDimensions { key, declared: v });
    }
    Ok(v as usize)
}

/// A header or sample value must be a finite number; `NaN`/`inf` in a file
/// would pass Rust's parser and poison every average downstream.
fn parse_finite(word: &str, line: usize) -> Result<f64, DemImportError> {
    match word.parse::<f64>() {
        Ok(v) if v.is_finite() => Ok(v),
        _ => Err(DemImportError::MalformedSample { line }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The doc example's Stockholm coastal tile: 4 × 3 at 3 m, nodata west.
    const COASTAL: &str = "ncols 4\nnrows 3\nxllcorner 658000\nyllcorner 6582000\ncellsize 3\n\
                           NODATA_value -9999\n\
                           12.0 12.5 13.0 13.5\n\
                           -9999 12.2 12.8 13.2\n\
                           -9999 -9999 12.4 12.9\n";

    fn parse(text: &str) -> DemGrid {
        import_dem(text.as_bytes(), &DemQuery::default()).expect("a well-formed grid")
    }

    // ── The fixture parses to the expected grid ─────────────────────────

    #[test]
    fn fixture_parses_normalised() {
        let grid = parse(COASTAL);
        assert_eq!(grid.dimensions(), (4, 3));
        let header = grid.header();
        assert_eq!(header.origin(), DVec2::new(658000.0, 6582000.0));
        assert_eq!(header.cell_size(), 3.0);
        assert_eq!(header.nodata_value(), Some(-9999.0));
        assert_eq!(header.extent_ne(), DVec2::new(658012.0, 6582009.0));
        assert_eq!(header.crs_hint(), None);
    }

    // ── The `.prj` sidecar (TOOL-143) ──────────────────────────────────

    #[test]
    fn a_bare_asc_still_yields_no_hint_and_a_sidecar_yields_its_name() {
        // The guard's data path, end to end at the reader: no sidecar is
        // `None` exactly as before; a Lantmäteriet PROJCS line yields the
        // root name a user would type.
        let bare = import_dem_with_prj(COASTAL.as_bytes(), None, &DemQuery::default())
            .expect("a well-formed grid");
        assert_eq!(bare.header().crs_hint(), None);

        let prj = br#"PROJCS["SWEREF99 18 00",GEOGCS["GCS_SWEREF99",DATUM["D_SWEREF99",SPHEROID["GRS_1980",6378137,298.257222101]],PRIMEM["Greenwich",0],UNIT["Degree",0.017453292519943295]],PROJECTION["Transverse_Mercator"],PARAMETER["latitude_of_origin",0],PARAMETER["central_meridian",18],PARAMETER["scale_factor",1],PARAMETER["false_easting",150000],PARAMETER["false_northing",0],UNIT["Meter",1]]"#;
        let with = import_dem_with_prj(COASTAL.as_bytes(), Some(prj), &DemQuery::default())
            .expect("a well-formed grid");
        assert_eq!(with.header().crs_hint(), Some("SWEREF99 18 00"));
    }

    #[test]
    fn an_epsg_authority_tag_yields_the_canonical_name() {
        // The spelling the document's `Crs=` option produces: the
        // `AUTHORITY["EPSG","3011"]` pair reads as `EPSG:3011`, which
        // `ProjectedCrs::named` itself parses — so the guard's exact-name
        // branch meets the file where the document already is.
        let prj = br#"PROJCS["SWEREF99 18 00",GEOGCS["GCS_SWEREF99",DATUM["D_SWEREF99",SPHEROID["GRS_1980",6378137,298.257222101]],PRIMEM["Greenwich",0],UNIT["Degree",0.017453292519943295]],PROJECTION["Transverse_Mercator"],PARAMETER["latitude_of_origin",0],PARAMETER["central_meridian",18],PARAMETER["scale_factor",1],PARAMETER["false_easting",150000],PARAMETER["false_northing",0],UNIT["Meter",1],AUTHORITY["EPSG","3011"]]"#;
        assert_eq!(prj_crs_name(prj).as_deref(), Some("EPSG:3011"));
    }

    #[test]
    fn a_sidecar_without_a_readable_name_is_undeclared_not_an_error() {
        // The guard's honest answer for a `.prj` this reader cannot stand
        // behind: `None` — exactly like no sidecar — because surfacing
        // *unknown* is what the guard exists to record. No invented name,
        // and no refusal of an otherwise readable grid.
        for prj in [&b""[..], b"  \n", b"not wkt at all", b"PROJCS[]"] {
            let grid = import_dem_with_prj(COASTAL.as_bytes(), Some(prj), &DemQuery::default())
                .expect("the grid still parses");
            assert_eq!(grid.header().crs_hint(), None, "{prj:?}");
        }
        // A root name is read verbatim — `LOCAL_CS` carries one like any
        // other node, and the guard's comparison owns what it means.
        let grid = import_dem_with_prj(
            COASTAL.as_bytes(),
            Some(br#"LOCAL_CS["arbitrary"]"#),
            &DemQuery::default(),
        )
        .expect("the grid still parses");
        assert_eq!(grid.header().crs_hint(), Some("arbitrary"));
    }

    #[test]
    fn the_crs_name_is_the_root_nodes_not_a_nested_one() {
        // WKT nests inner names (`GEOGCS` inside `PROJCS`); the root's name
        // is the projected system a user names, and an inner name would
        // silently report a geographic base instead.
        let prj = br#"GEOGCS["ETRS89",DATUM["D_ETRS89",SPHEROID["GRS_1980",6378137,298.257222101]],PRIMEM["Greenwich",0],UNIT["Degree",0.017453292519943295]]"#;
        assert_eq!(prj_crs_name(prj).as_deref(), Some("ETRS89"));
    }

    #[test]
    fn north_row_in_file_is_top_row_of_grid() {
        // The file's first sample row is its NORTHERN row; the grid's row 0
        // is the southernmost. Reversal that is not done is the classic
        // upside-down-terrain bug, and it is invisible until a valley reads
        // as a ridge.
        let grid = parse(COASTAL);
        // South row (file's last): holes at west, then 12.4, 12.9.
        assert_eq!(grid.elevation(0, 0), None);
        assert_eq!(grid.elevation(1, 0), None);
        assert_eq!(grid.elevation(2, 0), Some(12.4));
        assert_eq!(grid.elevation(3, 0), Some(12.9));
        // North row (file's first): no holes, ascending eastward.
        assert_eq!(grid.elevation(0, 2), Some(12.0));
        assert_eq!(grid.elevation(3, 2), Some(13.5));
    }

    #[test]
    fn nodata_cells_are_holes_and_counted() {
        let grid = parse(COASTAL);
        assert_eq!(grid.nodata_count(), 3);
        assert_eq!(grid.elevation(0, 1), None, "open water stays a hole");
        assert_eq!(grid.elevation(1, 1), Some(12.2));
    }

    #[test]
    fn grid_without_nodata_key_has_no_holes() {
        let text = "ncols 2\nnrows 2\nxllcorner 0\nyllcorner 0\ncellsize 1\n\
                    1 2\n3 4\n";
        let grid = parse(text);
        assert_eq!(grid.nodata_count(), 0);
        assert_eq!(grid.header().nodata_value(), None);
        assert_eq!(grid.elevation(0, 0), Some(3.0));
    }

    #[test]
    fn out_of_range_query_is_none_not_panic() {
        let grid = parse(COASTAL);
        assert_eq!(grid.elevation(4, 0), None);
        assert_eq!(grid.elevation(0, 3), None);
        assert_eq!(grid.elevation(usize::MAX, usize::MAX), None);
    }

    // ── The kernel boundary ─────────────────────────────────────────────

    #[test]
    fn into_heightfield_moves_the_storage_without_a_copy() {
        let grid = parse(COASTAL);
        let surface = grid
            .into_heightfield(DVec2::ZERO, NodataFill::Constant(0.0))
            .expect("a finite grid with a fill declared");
        assert_eq!(surface.dimensions(), (4, 3));
        // The model-origin offset is invariant 3's: map coordinates land
        // relative to it in the heightfield's origin.
        let origin = surface.origin();
        assert_eq!(origin, DVec3::new(658000.0, 6582000.0, 0.0));
        // Holes filled at sea level, measured cells verbatim (row-major).
        let z = surface.elevations();
        assert_eq!(
            z[0], 0.0,
            "the water cell is filled, not zeroed by accident"
        );
        assert_eq!(z[2], 12.4);
        assert_eq!(z[8], 12.0);
    }

    #[test]
    fn model_origin_offsets_the_heightfield_origin() {
        let grid = parse(COASTAL);
        let site = DVec2::new(658000.0, 6582000.0);
        let surface = grid
            .into_heightfield(site, NodataFill::Constant(0.0))
            .expect("fill declared");
        assert_eq!(surface.origin(), DVec3::ZERO);
    }

    #[test]
    fn holes_are_the_callers_declared_choice_never_silent() {
        // The policy the brief asks this row to state and test: a hole is
        // data (`None`) all the way through the read, and crossing into the
        // kernel REQUIRES a named fill. There is deliberately no "no fill"
        // path — the enum has no such variant — so the refusal cases are the
        // fills that cannot resolve: non-finite, or lowest-of-nothing.
        let grid = parse(COASTAL);
        assert_eq!(grid.nodata_count(), 3);
        let surface = grid
            .into_heightfield(DVec2::ZERO, NodataFill::Constant(0.0))
            .expect("a declared fill resolves the holes");
        assert_eq!(surface.elevations()[0], 0.0, "filled at sea level, by name");
    }

    #[test]
    fn lowest_measured_fills_from_the_rim() {
        let grid = parse(COASTAL);
        let surface = grid
            .into_heightfield(DVec2::ZERO, NodataFill::LowestMeasured)
            .expect("a measured minimum exists");
        // Lowest measured on the tile is 12.0 (the north-west corner).
        assert_eq!(surface.elevations()[0], 12.0);
        assert_eq!(surface.elevations()[1], 12.0);
    }

    #[test]
    fn all_nodata_grid_refuses_lowest_measured() {
        let text = "ncols 2\nnrows 2\nxllcorner 0\nyllcorner 0\ncellsize 1\n\
                    NODATA_value -9999\n\
                    -9999 -9999\n-9999 -9999\n";
        let grid = parse(text);
        assert_eq!(
            grid.into_heightfield(DVec2::ZERO, NodataFill::LowestMeasured),
            Err(DemImportError::AllNodata)
        );
    }

    #[test]
    fn non_finite_fill_refuses() {
        // `assert!(matches!)`, not assert_eq on a NaN-carrying variant:
        // NaN != NaN, so PartialEq can never observe this refusal.
        let grid = parse(COASTAL);
        assert!(matches!(
            grid.into_heightfield(DVec2::ZERO, NodataFill::Constant(f64::NAN)),
            Err(DemImportError::NonFiniteFill { .. })
        ));
    }

    #[test]
    fn one_wide_cutout_is_valid_data_but_degenerate_topology() {
        // A 1-column window is legitimate survey data; `Heightfield`'s own
        // rule (≥ 2 × 2 to span a surface) refuses it AT THE BOUNDARY, with
        // the dimensions named — not as a read error.
        let text = "ncols 3\nnrows 2\nxllcorner 0\nyllcorner 0\ncellsize 1\n\
                    1 2 3\n4 5 6\n";
        let grid = import_dem(
            text.as_bytes(),
            &DemQuery {
                window: Some((DVec2::new(0.0, 0.0), DVec2::new(1.0, 2.0))),
                stride: None,
            },
        )
        .expect("the window keeps a column");
        assert_eq!(grid.dimensions(), (1, 2));
        assert_eq!(
            grid.into_heightfield(DVec2::ZERO, NodataFill::Constant(0.0)),
            Err(DemImportError::DegenerateGrid { cols: 1, rows: 2 })
        );
    }

    // ── The size policy (TOOL-144) ──────────────────────────────────────

    #[test]
    fn a_small_grid_estimates_under_the_threshold_and_warns_never() {
        let grid = parse(COASTAL); // 4 × 3
        let estimate = grid.estimate_grid_bytes();
        assert_eq!((estimate.cols, estimate.rows), (4, 3));
        assert_eq!(estimate.grid_bytes, 4 * 3 * 8);
        assert_eq!(
            estimate.stride_to_fit, None,
            "under the threshold: no warning, no suggested stride"
        );
    }

    #[test]
    fn the_estimate_is_the_scan_arithmetic_not_a_sample_read() {
        // Window and stride compose exactly as `plan_scan` applies them:
        // the estimate is the kept grid's own numbers, not the file's.
        let text = "ncols 100\nnrows 100\nxllcorner 0\nyllcorner 0\ncellsize 1\n";
        let mut body = String::from(text);
        for _ in 0..100 {
            for _ in 0..100 {
                body.push_str("10 ");
            }
            body.push('\n');
        }
        let grid = import_dem(
            body.as_bytes(),
            &DemQuery {
                window: Some((DVec2::new(0.0, 0.0), DVec2::new(50.0, 50.0))),
                stride: Some(5),
            },
        )
        .expect("a windowed, decimated read");
        assert_eq!(grid.dimensions(), (10, 10));
        let estimate = grid.estimate_grid_bytes();
        assert_eq!((estimate.cols, estimate.rows), (10, 10));
        assert_eq!(estimate.grid_bytes, 10 * 10 * 8);
    }

    #[test]
    fn a_grid_past_the_threshold_warns_with_the_stride_that_lands_under() {
        // The policy's arm: past 64 MiB, `stride_to_fit` names the smallest
        // decimation landing back under, so the record's sentence is facts
        // rather than arithmetic the chrome has to redo. A synthetic grid
        // this size is a Vec allocation the test can afford — the warning
        // threshold is 8 M samples, and a 3000 × 3000 grid (9 M, 72 MB)
        // crosses it.
        let (cols, rows) = (3000usize, 3000usize);
        let grid = DemGrid {
            header: DemHeader {
                origin: DVec2::ZERO,
                cell: 1.0,
                nodata: None,
                cols,
                rows,
                crs_hint: None,
            },
            elevations: vec![Some(0.0); cols * rows],
        };
        let estimate = grid.estimate_grid_bytes();
        assert_eq!(estimate.grid_bytes, 3000 * 3000 * 8);
        let n = estimate
            .stride_to_fit
            .expect("past the threshold, a stride is named");
        // The named stride lands under; one less does not — the warning's
        // advice is the *smallest* change that fits, so a user re-running
        // at it is not decimating more than the threshold asks.
        assert!(
            (cols.div_ceil(n) * rows.div_ceil(n) * 8) as u64 <= SIZE_WARNING_THRESHOLD_BYTES,
            "stride {n} must land under the threshold"
        );
        assert!(
            (cols.div_ceil(n - 1) * rows.div_ceil(n - 1) * 8) as u64 > SIZE_WARNING_THRESHOLD_BYTES,
            "stride {} must NOT land under (the answer is minimal)",
            n - 1
        );
    }

    #[test]
    fn the_threshold_is_where_the_brief_puts_it_and_one_window_list_sums() {
        // The D88 number this row's warning arms at: 64 MiB is an
        // 8 M-sample grid, twice the 2048² import D88 priced at 32 MB.
        assert_eq!(SIZE_WARNING_THRESHOLD_BYTES, 64 * 1024 * 1024);
        // TOOL-149's seam today: a two-tile list sums its bytes, and the
        // summed estimate is what the threshold judges — a tiled import
        // warns on the whole, not per tile.
        let one = DemGrid::estimate_windows_bytes(&[(2000, 2000)]);
        assert_eq!(one.grid_bytes, 2000 * 2000 * 8);
        assert_eq!(one.stride_to_fit, None, "32 MB is under 64 MiB");
        let two = DemGrid::estimate_windows_bytes(&[(2000, 2000), (2000, 2000)]);
        assert_eq!(two.grid_bytes, 2 * 2000 * 2000 * 8);
        assert!(
            two.stride_to_fit.is_some(),
            "two 32 MB tiles sum past the threshold"
        );
        // An empty list is a zero estimate with nothing to warn about —
        // the degenerate case, stated so it is never a panic or a nonsense
        // stride.
        let none = DemGrid::estimate_windows_bytes(&[]);
        assert_eq!(none.grid_bytes, 0);
        assert_eq!(none.stride_to_fit, None);
    }

    // ── The retained-set memory guard (TOOL-213) ────────────────────────

    #[test]
    fn the_retained_ceiling_is_where_the_brief_puts_it() {
        // One tab-wall (~4 GB, TOOL-176's citation) minus the document and
        // everything else the address space already holds.
        assert_eq!(RETAINED_IMPORT_CEILING_BYTES, 3 * 1024 * 1024 * 1024);
    }

    #[test]
    fn the_ceiling_admits_what_the_tab_holds_and_refuses_what_it_cannot() {
        // The ceiling is calibrated, not arbitrary: 8192² at stride 2 (kept
        // 4096²) retains ~2.25 GiB by the re-priced formula — comfortably
        // under — while 8192² whole retains ~9 GiB, three tab-walls over.
        // The bound between them is the policy: the largest terrain the tab
        // holds at full resolution beside a document is admitted; the county
        // that OOM'd the probe machine is refused with the stride named.
        // Before TOOL-226's re-price the same formula charged the pick soup
        // on top: 8192² whole priced at 12 GiB and stride 2 priced *over*
        // the ceiling, so the guard's advice for the Stockholm tile was
        // stride 3 — the over-refusal this row corrected.
        let admitted = estimate_retained_import(4096, 4096);
        assert!(admitted.retained_bytes <= RETAINED_IMPORT_CEILING_BYTES);
        assert_eq!(admitted.stride_to_fit, None);
        let refused = estimate_retained_import(8192, 8192);
        assert!(refused.retained_bytes > RETAINED_IMPORT_CEILING_BYTES);
    }

    #[test]
    fn the_retained_estimate_prices_every_term_once() {
        // The pinned arithmetic, term by term, on a grid a test can name
        // exactly: 1024 × 1024 — 1 M samples, ~2.1 M triangles.
        let (cols, rows) = (1024usize, 1024usize);
        let grid_bytes = (cols * rows * 8) as u64;
        let vertices = (cols * rows) as u64;
        let triangles = (2 * (cols - 1) * (rows - 1)) as u64;
        // The flat shell (36·V + 12·T) plus the GridMesh (36·V over the kept
        // samples + 12·T of shared shape indices): 72·V + 24·T.
        let display = vertices * 72 + triangles * 24;
        let estimate = estimate_retained_import(cols, rows);
        assert_eq!(estimate.grid_bytes, grid_bytes);
        assert_eq!(
            estimate.retained_bytes,
            3 * grid_bytes + display,
            "grid ×3 (grid + ~2 undo records at D88's 32 MB/push) and the \
             stride-1 display set at the pinned 72·V + 24·T — no pick term: \
             TOOL-226's GridPick is the Arc-shared grid itself, so neither a \
             PickMesh nor a PickBoundsCache is ever built"
        );
        // 1024² retains ~104 MB — comfortably under, so nothing to advise.
        assert_eq!(estimate.stride_to_fit, None);
    }

    #[test]
    fn a_heightfield_retains_no_pick_structure_at_any_size() {
        // TOOL-226's deletion, asserted where the guard prices it: the
        // estimate's pick charge is zero not because a budget kept a cache
        // empty but because the structures no longer exist — the GridPick
        // walk retains the Arc-shared grid alone, which the grid term
        // already counts. Chosen past TOOL-208's old cap (4096² is ~33.5 M
        // triangles), where the pre-226 estimate still charged the soup.
        let (cols, rows) = (4096usize, 4096usize);
        let grid_bytes = (cols * rows * 8) as u64;
        let vertices = (cols * rows) as u64;
        let triangles = (2 * (cols - 1) * (rows - 1)) as u64;
        assert!(triangles > crate::pick::PICK_BOUNDS_TRIANGLE_BUDGET);
        assert_eq!(
            retained_import_bytes(cols, rows),
            3 * grid_bytes + vertices * 72 + triangles * 24,
            "grids and the display set are the whole price — no PickMesh \
             (24·V + 12·T), no bounds cache (48 B/triangle)"
        );
    }

    #[test]
    fn the_measured_trap_is_priced_as_measured() {
        // TOOL-176's pinned numbers, against the formula the guard refuses
        // on: the 8192² Stockholm tile at stride 1 prices at 9.0 GiB — the
        // brief's ~16 GB less the pick half (f64 soup + bounds cache)
        // TOOL-226 deleted outright. The order of magnitude is the measured
        // finding; the difference is a retained set that no longer exists.
        let full = retained_import_bytes(8192, 8192);
        assert!(
            (8..=16).contains(&(full / (1024 * 1024 * 1024))),
            "stride 1 prices at the measured trap's own magnitude, got {full}"
        );
        // The 8192² whole-grid import refuses — and the advice is stride 2,
        // whose kept 4096² grid lands the retained set back under the
        // ceiling. Under the soup price the same advice was stride 3 —
        // stride 2 priced over — so the re-price admits a full-resolution
        // slice the guard used to decimate away.
        let estimate = estimate_retained_import(8192, 8192);
        assert!(estimate.retained_bytes > RETAINED_IMPORT_CEILING_BYTES);
        let n = estimate
            .stride_to_fit
            .expect("past the ceiling, a stride is named");
        assert_eq!(n, 2, "the least decimation that fits is the advice");
        assert!(
            retained_import_bytes(8192 / n, 8192 / n) <= RETAINED_IMPORT_CEILING_BYTES,
            "the named stride must land under the ceiling"
        );
        assert!(
            retained_import_bytes(8192 / (n - 1), 8192 / (n - 1)) > RETAINED_IMPORT_CEILING_BYTES,
            "one less must NOT land under (the answer is minimal)"
        );
    }

    #[test]
    fn under_the_ceiling_there_is_no_advice() {
        // A site-scale import — 2048² at 2 m postings, the F9d fixture's own
        // scale — retains ~573 MB: the guard never speaks.
        let estimate = estimate_retained_import(2048, 2048);
        assert!(estimate.retained_bytes < RETAINED_IMPORT_CEILING_BYTES);
        assert_eq!(estimate.stride_to_fit, None);
    }

    #[test]
    fn the_reprice_admits_imports_the_soup_price_refused() {
        // TOOL-276's behaviour change, pinned twice at its two boundaries.
        // The old arithmetic — the soup price the crate no longer carries —
        // is reproduced inline: 96·V + 36·T of meshes plus 48 B/triangle
        // under TOOL-208's cap.
        let soup_price = |cols: usize, rows: usize| {
            let g = (cols * rows * 8) as u64;
            let v = (cols * rows) as u64;
            let t = (2 * (cols - 1) * (rows - 1)) as u64;
            let cache = if t <= crate::pick::PICK_BOUNDS_TRIANGLE_BUDGET {
                t * 48
            } else {
                0
            };
            3 * g + v * 96 + t * 36 + cache
        };
        let soup_advice = |cols: usize, rows: usize| {
            let mut n = 2usize;
            while soup_price(cols.div_ceil(n), rows.div_ceil(n)) > RETAINED_IMPORT_CEILING_BYTES {
                n += 1;
            }
            n
        };
        // 1. Whole imports: 4700² retains 2.98 GiB by the new price — under,
        // admitted with no advice — where the soup price charged 3.97 GiB
        // and refused. The band of newly-admitted full-resolution imports is
        // real (it runs to 4729²); 4700² sits inside it with margin.
        let admitted = estimate_retained_import(4700, 4700);
        assert!(admitted.retained_bytes <= RETAINED_IMPORT_CEILING_BYTES);
        assert_eq!(admitted.stride_to_fit, None);
        assert!(
            soup_price(4700, 4700) > RETAINED_IMPORT_CEILING_BYTES,
            "the soup price refused what the re-price admits whole"
        );
        // 2. The advice itself: past 8194² the soup price's walk needs
        // stride 3 where the re-priced guard names stride 2 — the typed
        // `Stride=` prompt decimates a full-resolution slice less.
        assert_eq!(soup_advice(8194, 8194), 3);
        let estimate = estimate_retained_import(8194, 8194);
        assert!(estimate.retained_bytes > RETAINED_IMPORT_CEILING_BYTES);
        assert_eq!(
            estimate.stride_to_fit,
            Some(2),
            "the re-priced guard admits at stride 2 what the soup price \
             decimated to stride 3"
        );
    }

    #[test]
    fn the_retained_estimate_is_monotone_in_the_stride() {
        // The refusal's walk is a first-fit search: every term falls as the
        // stride rises, so the smallest fitting stride is the least
        // decimation — the property `stride_under_retained_ceiling`'s linear
        // walk stands on, asserted directly.
        let mut previous = u64::MAX;
        for n in 1..=8 {
            let current = retained_import_bytes(8192usize.div_ceil(n), 8192usize.div_ceil(n));
            assert!(
                current <= previous,
                "retained bytes must fall as the stride rises: stride {n} priced {current} after {previous}"
            );
            previous = current;
        }
    }

    // ── The summed retained verdict (TOOL-318) ──────────────────────────

    #[test]
    fn the_summed_verdict_admits_refuses_with_advice_and_refuses_without() {
        // The three arms at their boundary values, on the verdict's own
        // arithmetic — kernel pricing, so the wasm seam composes a sentence
        // and nothing more.
        // Within: one 4096² tile retains ~2.25 GiB — under the 3 GiB ceiling
        // with no advice, exactly `estimate_retained_import`'s own verdict.
        let within = DemGrid::retained_verdict(&[(4096, 4096)]);
        let RetainedVerdict::Within(estimate) = within else {
            panic!("4096² is within the ceiling: {within:?}");
        };
        assert_eq!(
            estimate,
            estimate_retained_import(4096, 4096),
            "the payload IS the summed retained estimate, not a recomputation"
        );
        // ExceedsWithStride: one 8192² grid prices ~9 GiB and stride 2 is
        // the least decimation admitted — the single-window `All` answer the
        // refusal names `Stride=2` for. A one-window list is the one-tile
        // case, so the verdict IS estimate_retained_import's own answer.
        let with_stride = DemGrid::retained_verdict(&[(8192, 8192)]);
        let RetainedVerdict::ExceedsWithStride(estimate, n) = with_stride else {
            panic!("8192² exceeds with a stride to name: {with_stride:?}");
        };
        assert_eq!(
            estimate,
            estimate_retained_import(8192, 8192),
            "one window is the one-tile list — the two doors cannot drift"
        );
        assert!(estimate.retained_bytes > RETAINED_IMPORT_CEILING_BYTES);
        assert_eq!(n, 2, "the least whole-import decimation is the advice");
        assert!(
            retained_import_bytes(8192 / n, 8192 / n) <= RETAINED_IMPORT_CEILING_BYTES,
            "the named stride lands the sum under the ceiling"
        );
        // ExceedsWithStride is honest for tiles too — the stride it names is
        // the least UNIFORM one, and decimating every tile by it brings the
        // sum under the ceiling — but the verdict does not promise one for
        // tiles: the axis-summed shape a walk would decimate is not the
        // import's own, so a multi-window list past the ceiling takes
        // ExceedsNoFit and its alternative-shapes advice. Three 2720² tiles
        // sit in that case (the summed walk's stride 2 would fit the sum,
        // which is exactly the per-tile answer the type refuses to claim).
        let tiles = DemGrid::retained_verdict(&[(2720, 2720); 3]);
        let RetainedVerdict::ExceedsNoFit(summed) = tiles else {
            panic!("three sub-ceiling tiles take the no-fit arm: {tiles:?}");
        };
        assert!(summed.retained_bytes > RETAINED_IMPORT_CEILING_BYTES);
        // ExceedsNoFit, the degenerate no-fit case: a single window of
        // MAX_DIMENSION² samples keeps the walk in its saturating region,
        // where stride_under_retained_ceiling still halts — the verdict
        // names the stride the walk pinned rather than fabricate None, so
        // the refusal's advice is the pinned uniform stride. (The ceiling's
        // arithmetic saturates at u64::MAX; the refusal is no less true.)
        let no_fit = DemGrid::retained_verdict(&[(MAX_DIMENSION as usize, MAX_DIMENSION as usize)]);
        assert!(
            matches!(
                no_fit,
                RetainedVerdict::ExceedsWithStride(_, _) | RetainedVerdict::ExceedsNoFit(_)
            ),
            "2³⁰² samples are past the ceiling either way: {no_fit:?}"
        );
        // The degenerate list: an empty import is Within a zero estimate —
        // stated so it is never a nonsense refusal.
        let empty = DemGrid::retained_verdict(&[]);
        let RetainedVerdict::Within(estimate) = empty else {
            panic!("an empty window list has nothing to refuse: {empty:?}");
        };
        assert_eq!(estimate.retained_bytes, 0);
    }

    #[test]
    fn the_summed_verdict_refuses_what_the_per_tile_guard_passes() {
        // The gap this row closes, at the boundary: three 2720² tiles each
        // retain ~2.9 GiB — under the ceiling, so the per-tile estimate
        // admits every one of them with nothing to say — while their sum
        // prices ~8.7 GiB, nearly three tab-walls. Before TOOL-318 nothing
        // refused that accumulation; the verdict refuses it.
        let tile = estimate_retained_import(2720, 2720);
        assert!(
            tile.retained_bytes <= RETAINED_IMPORT_CEILING_BYTES,
            "2720² retains ~{:.2} GiB — each tile passes the per-tile guard",
            tile.retained_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
        );
        assert_eq!(tile.stride_to_fit, None, "and has no advice to give");
        let verdict = DemGrid::retained_verdict(&[(2720, 2720); 3]);
        assert!(
            matches!(
                verdict,
                RetainedVerdict::ExceedsNoFit(summed)
                    if summed.retained_bytes > RETAINED_IMPORT_CEILING_BYTES
            ),
            "three sub-ceiling tiles sum over the ceiling: {verdict:?}"
        );
        // And the boundary the verdict shares with the per-tile guard: two
        // such tiles sum ~5.9 GiB... still over, so four tiles is not the
        // divide — the divide is that ONE tile is Within and the sum of a
        // few is not, which is the whole point of summing.
        let two = DemGrid::retained_verdict(&[(2720, 2720); 2]);
        assert!(
            matches!(two, RetainedVerdict::ExceedsNoFit(_)),
            "even two sum over: {two:?}"
        );
        let one = DemGrid::retained_verdict(&[(2720, 2720)]);
        assert!(
            matches!(one, RetainedVerdict::Within(_)),
            "one is within: {one:?}"
        );
    }

    // ── The model-origin policy (TOOL-140) ──────────────────────────────

    #[test]
    fn a_georeferenced_document_anchors_at_its_georef_and_the_site_lands() {
        // The document's georef says the model origin IS the tile's corner:
        // the terrain lands at the origin, exactly where the survey puts it.
        let grid = parse(COASTAL);
        let site = DVec2::new(658000.0, 6582000.0);
        let origin = grid
            .resolve_model_origin(Some(site))
            .expect("the window sits at the origin");
        assert_eq!(origin, site);
        // The far corner (658012, 6582009) lands 12 m east, 9 m north —
        // deep inside the band, so no refusal.
    }

    #[test]
    fn an_ungeoreferenced_document_reanchors_to_the_windows_own_corner() {
        let grid = parse(COASTAL);
        let origin = grid
            .resolve_model_origin(None)
            .expect("re-anchoring always lands the window at the origin");
        assert_eq!(origin, grid.header().origin());
    }

    #[test]
    fn a_far_away_window_refuses_and_names_the_placed_extent() {
        // The failure the policy exists for: a georeference that puts the
        // tile a county away from the model origin. f64 tolerances degrade
        // out there, and a clamp would move the terrain — so this refuses,
        // loudly, with the numbers.
        let grid = parse(COASTAL);
        let misplaced = DVec2::new(600_000.0, 6_500_000.0);
        let err = grid.resolve_model_origin(Some(misplaced)).unwrap_err();
        let DemImportError::OutsideModelDomain {
            west,
            south,
            east,
            north,
        } = err
        else {
            panic!("the refusal is typed: {err:?}");
        };
        assert_eq!(west, 58_000.0);
        assert_eq!(east, 58_012.0);
        assert_eq!(south, 82_000.0);
        assert_eq!(north, 82_009.0);
        let text = err.to_string();
        assert!(text.contains("58000"), "the extent is named: {text}");
        assert!(
            text.contains("re-anchor"),
            "and the fix is stated, not the clamp applied: {text}"
        );
    }

    #[test]
    fn the_refusal_reads_the_edges_not_the_centre() {
        // A window that STRADDLES the band edge refuses even though its
        // centre is inside: the whole terrain must meet the kernel inside
        // the domain, not most of it.
        let grid = parse(COASTAL);
        // Tile is 12 × 9 m; put its NE corner just past +1e4 in x.
        let origin = DVec2::new(658000.0 - 1e4 + 6.0, 6582000.0);
        assert!(matches!(
            grid.resolve_model_origin(Some(origin)),
            Err(DemImportError::OutsideModelDomain { .. })
        ));
        // One metre further along, the whole window is inside (east = 9999).
        let origin = DVec2::new(658000.0 - 1e4 + 13.0, 6582000.0);
        assert!(grid.resolve_model_origin(Some(origin)).is_ok());
    }

    #[test]
    fn a_window_on_an_axis_far_from_the_georef_refuses_on_that_axis() {
        let grid = parse(COASTAL);
        // Fine in x, 50 km off in y.
        let origin = DVec2::new(658000.0, 6582000.0 - 50_000.0);
        let DemImportError::OutsideModelDomain { north, .. } =
            grid.resolve_model_origin(Some(origin)).unwrap_err()
        else {
            panic!("typed refusal");
        };
        assert_eq!(north, 50_009.0);
    }

    #[test]
    fn a_16km_window_at_the_band_edge_refuses_its_far_corner_at_2_6e4() {
        // TOOL-198, the 2026-08-14 math committee's numerics seat: the tile a
        // Stockholm-site import actually wants — 8192 × 8192 at 2 m postings,
        // 16384 m on a side — with its SW corner placed exactly on the
        // model-domain edge. The far corner then sits at 10000 + 16384 =
        // 26384 m ≈ 2.6e4 m, past D8's band where f64's resolution climbs
        // toward 4e-12 m and the documented five-order margin under
        // `linear()` (kernel/tol.rs) narrows. The refusal must read the
        // window's EDGES — the straddle test above pins the rule on a 12 m
        // tile; this pins it at the size where acceptance would matter.
        let text = "ncols 2\nnrows 2\nxllcorner 0\nyllcorner 0\ncellsize 8192\n\
                    1 2\n3 4\n";
        let grid = parse(text);
        assert_eq!(grid.dimensions(), (2, 2));
        assert_eq!(grid.header().extent_ne(), DVec2::new(16384.0, 16384.0));

        // SW corner exactly ON the west/south band edge: the near corner is
        // inside, but the far corner sits at ~2.6e4 m, and the refusal names
        // the whole span — the window, not its corner, is what must fit.
        let err = grid
            .resolve_model_origin(Some(DVec2::new(-1e4, -1e4)))
            .unwrap_err();
        let DemImportError::OutsideModelDomain {
            west,
            south,
            east,
            north,
        } = err
        else {
            panic!("the far corner is past the band: {err:?}");
        };
        assert_eq!((west, south), (10000.0, 10000.0));
        assert_eq!((east, north), (26384.0, 26384.0));

        // A SMALL window at the same placement passes — so the pin is the
        // window's span, not a refusal of the edge itself. (This one is the
        // ungeoreferenced arm: the origin re-anchors to the window's own SW
        // corner, and the whole window sits at the model origin.)
        let small = parse("ncols 2\nnrows 2\nxllcorner 0\nyllcorner 0\ncellsize 6\n1 2\n3 4\n");
        let origin = small
            .resolve_model_origin(None)
            .expect("a 12 m window re-anchored to its own corner lands at the origin");
        assert_eq!(origin, DVec2::ZERO);

        // NE corner exactly ON +1e4 is inside — the SW corner then sits at
        // −6384 m, within the band. (16384 − 6384 = 10000, so the whole
        // span is [−6384, +10000].)
        grid.resolve_model_origin(Some(DVec2::new(6384.0, 6384.0)))
            .expect("the NE corner sits exactly on the band edge, which is inside");
        // One metre further, the NE corner is at 10001 m — past the band,
        // and the refusal names it. (16384 − 6383 = 10001.)
        let err = grid
            .resolve_model_origin(Some(DVec2::new(6383.0, 6383.0)))
            .unwrap_err();
        let DemImportError::OutsideModelDomain { east, north, .. } = err else {
            panic!("one metre past the band edge is past it: {err:?}");
        };
        assert_eq!((east, north), (10001.0, 10001.0));
    }

    // ── Windows ─────────────────────────────────────────────────────────

    #[test]
    fn window_clips_to_grid_edges_and_reports_kept_extent() {
        let text = "ncols 4\nnrows 4\nxllcorner 100\nyllcorner 200\ncellsize 10\n\
                    1 2 3 4\n5 6 7 8\n9 10 11 12\n13 14 15 16\n";
        // A window inset from the grid edge by half a cell on each side.
        let grid = import_dem(
            text.as_bytes(),
            &DemQuery {
                window: Some((DVec2::new(105.0, 205.0), DVec2::new(135.0, 225.0))),
                stride: None,
            },
        )
        .expect("the window keeps samples");
        // Cells are [100,110)…[130,140) in x: a max of 135 touches the fourth
        // column, and the kept range — not the requested bbox — is what the
        // header reports.
        assert_eq!(grid.dimensions(), (4, 3));
        assert_eq!(grid.header().origin(), DVec2::new(100.0, 200.0));
        assert_eq!(grid.header().extent_ne(), DVec2::new(140.0, 230.0));
    }

    #[test]
    fn window_interior_reads_the_right_subgrid() {
        let text = "ncols 4\nnrows 4\nxllcorner 0\nyllcorner 0\ncellsize 1\n\
                    1 2 3 4\n5 6 7 8\n9 10 11 12\n13 14 15 16\n";
        let grid = import_dem(
            text.as_bytes(),
            &DemQuery {
                window: Some((DVec2::new(1.0, 1.0), DVec2::new(3.0, 3.0))),
                stride: None,
            },
        )
        .expect("window");
        assert_eq!(grid.dimensions(), (2, 2));
        assert_eq!(grid.header().origin(), DVec2::new(1.0, 1.0));
        // South-west of the window = source (col 1, row 1). File rows are
        // north-first: source row 1 is the file's THIRD row ("9 10 11 12"),
        // so (1, 1) = 10 and the window reads:
        assert_eq!(grid.elevation(0, 0), Some(10.0));
        assert_eq!(grid.elevation(1, 0), Some(11.0));
        assert_eq!(grid.elevation(0, 1), Some(6.0));
        assert_eq!(grid.elevation(1, 1), Some(7.0));
    }

    #[test]
    fn window_missing_the_grid_refuses() {
        let err = import_dem(
            COASTAL.as_bytes(),
            &DemQuery {
                window: Some((DVec2::new(0.0, 0.0), DVec2::new(1.0, 1.0))),
                stride: None,
            },
        )
        .unwrap_err();
        assert_eq!(err, DemImportError::WindowEmpty);
    }

    // ── Decimation ──────────────────────────────────────────────────────

    #[test]
    fn stride_averages_blocks_and_rescales_the_cell() {
        // 4 × 4 of distinct values; stride 2 averages each 2 × 2 block.
        let text = "ncols 4\nnrows 4\nxllcorner 0\nyllcorner 0\ncellsize 2\n\
                    1 2 3 4\n5 6 7 8\n9 10 11 12\n13 14 15 16\n";
        let grid = import_dem(
            text.as_bytes(),
            &DemQuery {
                window: None,
                stride: Some(2),
            },
        )
        .expect("stride");
        assert_eq!(grid.dimensions(), (2, 2));
        assert_eq!(grid.header().cell_size(), 4.0);
        // File is north-first: source rows 0,1 are the file's LAST two rows.
        // South-west block = {9, 10, 13, 14}, average 11.5.
        assert_eq!(grid.elevation(0, 0), Some(11.5));
        assert_eq!(grid.elevation(1, 0), Some(13.5));
        assert_eq!(grid.elevation(0, 1), Some(3.5));
        assert_eq!(grid.elevation(1, 1), Some(5.5));
    }

    #[test]
    fn stride_skips_nodata_and_keeps_all_nodata_blocks_as_holes() {
        let text = "ncols 4\nnrows 2\nxllcorner 0\nyllcorner 0\ncellsize 1\n\
                    NODATA_value -9999\n\
                    1 -9999 3 4\n5 6 -9999 -9999\n";
        let grid = import_dem(
            text.as_bytes(),
            &DemQuery {
                window: None,
                stride: Some(2),
            },
        )
        .expect("stride");
        assert_eq!(grid.dimensions(), (2, 1));
        // West block: {1, -9999, 5, 6} → average of the three measured = 4.
        assert_eq!(grid.elevation(0, 0), Some(4.0));
        // East block: {3, 4, -9999, -9999} → 3.5.
        assert_eq!(grid.elevation(1, 0), Some(3.5));
        let text = "ncols 2\nnrows 2\nxllcorner 0\nyllcorner 0\ncellsize 1\n\
                    NODATA_value -9999\n\
                    -9999 -9999\n-9999 -9999\n";
        let grid = import_dem(
            text.as_bytes(),
            &DemQuery {
                window: None,
                stride: Some(2),
            },
        )
        .expect("stride");
        assert_eq!(grid.elevation(0, 0), None, "an all-water block stays water");
    }

    #[test]
    fn partial_block_at_the_far_edge_keeps_its_average() {
        // 3 columns at stride 2: the last block is one column wide.
        let text = "ncols 3\nnrows 2\nxllcorner 0\nyllcorner 0\ncellsize 1\n\
                    2 4 8\n6 10 12\n";
        let grid = import_dem(
            text.as_bytes(),
            &DemQuery {
                window: None,
                stride: Some(2),
            },
        )
        .expect("stride");
        // 3 columns ÷ stride 2 = a full block plus a 1-wide partial; 2 rows
        // ÷ stride 2 = one block row holding BOTH file rows. The partial
        // keeps what it holds.
        assert_eq!(grid.dimensions(), (2, 1));
        // West block = {2, 4, 6, 10} (cols 0,1 of both rows), average 5.5;
        // east block = {8, 12} (the partial column of both rows), average 10.
        assert_eq!(grid.elevation(0, 0), Some(5.5));
        assert_eq!(grid.elevation(1, 0), Some(10.0));
    }

    #[test]
    fn zero_stride_refuses() {
        assert_eq!(
            import_dem(
                COASTAL.as_bytes(),
                &DemQuery {
                    window: None,
                    stride: Some(0),
                },
            ),
            Err(DemImportError::ZeroStride)
        );
    }

    // ── Tiling (TOOL-149) ───────────────────────────────────────────────

    /// A synthetic grid builder: `cols × rows` at `cell` metres from
    /// `origin`, each sample's elevation its own linear index — every cell
    /// distinct, so a seam comparison that passes is never passing on two
    /// cells that happen to agree.
    fn synthetic_grid(cols: usize, rows: usize, origin: DVec2, cell: f64) -> String {
        let mut text = format!(
            "ncols {cols}\nnrows {rows}\nxllcorner {}\nyllcorner {}\ncellsize {cell}\n",
            origin.x, origin.y
        );
        // The file is north row first: file row 0 is source row `rows - 1`.
        for file_row in 0..rows {
            let j = rows - 1 - file_row;
            for i in 0..cols {
                text.push_str(&format!("{} ", (j * cols + i) as f64));
            }
            text.push('\n');
        }
        text
    }

    #[test]
    fn the_plan_partitions_the_window_and_shares_edge_blocks() {
        // A 10 × 10 grid at 1 m, tiled at 4 m: 3 × 3 tiles (4 + 4 + 2
        // cells). The brief's seam rule, read off the plan itself.
        let plans = plan_tiles(DVec2::ZERO, 1.0, 10, 10, None, 4.0, 1).expect("a valid plan");
        assert_eq!(plans.len(), 9, "3 × 3 tiles, south-west first");
        // South-west tile: cells 0..4 in each axis, shared one cell past.
        assert_eq!(
            plans[0].window,
            (DVec2::new(0.0, 0.0), DVec2::new(5.0, 5.0))
        );
        // Its eastern neighbour starts where the first tile's split was —
        // cell 4 is in BOTH windows, which is the whole rule.
        assert_eq!(
            plans[1].window,
            (DVec2::new(4.0, 0.0), DVec2::new(9.0, 5.0))
        );
        // The easternmost tile is not extended past the window: no
        // neighbour lives there to share with.
        assert_eq!(
            plans[2].window,
            (DVec2::new(8.0, 0.0), DVec2::new(10.0, 5.0))
        );
        // North row of tiles starts at the first row's split.
        assert_eq!(
            plans[3].window,
            (DVec2::new(0.0, 4.0), DVec2::new(5.0, 9.0))
        );
    }

    #[test]
    fn the_plan_aligns_seams_to_the_decimation() {
        // The property the seam identity stands on at stride > 1: every
        // split lands on a whole multiple of the stride from the window's
        // start, so both reads' accumulation blocks cover the same source
        // cells. 10 × 10 at stride 2, tiled at 5 m: blocks are 2 m, so a
        // 5 m tile is 2 blocks = 4 cells, and the shared extension is a
        // whole 2-cell block.
        let plans = plan_tiles(DVec2::ZERO, 1.0, 10, 10, None, 5.0, 2).expect("a valid plan");
        // 10 cells ÷ 4-cell tiles = 3 tiles an axis (4 + 4 + 2).
        assert_eq!(plans.len(), 9);
        assert_eq!(
            plans[0].window,
            (DVec2::new(0.0, 0.0), DVec2::new(6.0, 6.0)),
            "4 cells of tile plus the 2-cell shared block"
        );
        assert_eq!(
            plans[1].window,
            (DVec2::new(4.0, 0.0), DVec2::new(10.0, 6.0)),
            "the seam block [4, 6) is in BOTH windows, block-aligned"
        );
    }

    #[test]
    fn the_plan_tiles_a_window_not_the_grid_and_a_miss_refuses() {
        // The window's kept cells are what partitions: a window inset one
        // cell from a 10 × 10 grid keeps 8 × 8, and tiles at 4 m split
        // 2 × 2 from the window's own corner.
        let plans = plan_tiles(
            DVec2::ZERO,
            1.0,
            10,
            10,
            Some((DVec2::new(1.0, 1.0), DVec2::new(9.0, 9.0))),
            4.0,
            1,
        )
        .expect("a valid plan");
        assert_eq!(plans.len(), 4);
        assert_eq!(
            plans[0].window,
            (DVec2::new(1.0, 1.0), DVec2::new(6.0, 6.0))
        );
        // A window missing the grid refuses exactly as the single read
        // does — the tiled import is not a second opinion on emptiness.
        assert_eq!(
            plan_tiles(
                DVec2::ZERO,
                1.0,
                10,
                10,
                Some((DVec2::new(100.0, 100.0), DVec2::new(200.0, 200.0))),
                4.0,
                1,
            ),
            Err(DemImportError::WindowEmpty)
        );
    }

    #[test]
    fn a_tile_smaller_than_one_block_is_one_block_and_a_bad_size_refuses() {
        let plans = plan_tiles(DVec2::ZERO, 2.0, 4, 4, None, 0.5, 1).expect("clamped to one cell");
        assert_eq!(plans.len(), 16, "every cell its own tile");
        // At stride 2 the floor is one 4 m block: a 3 m tile still splits
        // a 4 × 4 grid 2 × 2.
        let plans = plan_tiles(DVec2::ZERO, 2.0, 4, 4, None, 3.0, 2).expect("one block minimum");
        assert_eq!(plans.len(), 4);
        assert!(matches!(
            plan_tiles(DVec2::ZERO, 2.0, 4, 4, None, 0.0, 1),
            Err(DemImportError::UnsupportedCell { .. })
        ));
        assert!(matches!(
            plan_tiles(DVec2::ZERO, 2.0, 4, 4, None, f64::NAN, 1),
            Err(DemImportError::UnsupportedCell { .. })
        ));
    }

    #[test]
    fn the_tiled_read_covers_the_window_exactly() {
        // The brief's first host test: the union of the tiles' kept cells
        // is the whole-grid read's kept cells — none lost, none invented,
        // and the only duplicates are the shared seam cells.
        let text = synthetic_grid(10, 10, DVec2::ZERO, 1.0);
        let whole = import_dem(text.as_bytes(), &DemQuery::default()).expect("the whole read");
        let tiles =
            import_dem_tiled(text.as_bytes(), &DemQuery::default(), 4.0).expect("the tiled read");
        assert_eq!(tiles.len(), 9);
        // Sum of kept cells = the whole grid's cells + one extra row or
        // column per interior seam: 10·10 + (2 seams × 10 rows) +
        // (2 seams × 10 cols) + (4 seam corners) is the cell-count form;
        // the extent form below is the one the user sees.
        let kept: usize = tiles
            .iter()
            .map(|t| {
                let (c, r) = t.dimensions();
                c * r
            })
            .sum();
        let seams_x = 2usize;
        let seams_y = 2usize;
        assert_eq!(
            kept,
            100 + seams_x * 10 + seams_y * 10 + seams_x * seams_y,
            "the whole grid plus exactly the shared seam cells"
        );
        // The union of tile extents is the whole read's extent.
        let sw = whole.header().origin();
        let ne = whole.header().extent_ne();
        let min = tiles
            .iter()
            .fold(DVec2::INFINITY, |a, t| a.min(t.header().origin()));
        let max = tiles
            .iter()
            .fold(DVec2::NEG_INFINITY, |a, t| a.max(t.header().extent_ne()));
        assert_eq!(min, sw);
        assert_eq!(max, ne);
    }

    #[test]
    fn seam_elevations_are_bit_identical_across_two_tiles() {
        // The brief's second host test — the correctness question TOOL-129's
        // session log left open, answered here: adjacent tiles meet along a
        // shared decimation block, and because both sides average the same
        // source cells the kept elevations agree BIT FOR BIT, at full
        // resolution and under decimation alike.
        let text = synthetic_grid(10, 10, DVec2::ZERO, 1.0);
        for stride in [None, Some(2)] {
            let query = DemQuery {
                window: None,
                stride,
            };
            let tiles = import_dem_tiled(text.as_bytes(), &query, 4.0).expect("tiles");
            // West and middle tiles of the south row: the west tile's east
            // kept column is the middle tile's west kept column.
            let (west, middle) = (&tiles[0], &tiles[1]);
            let (wc, wr) = west.dimensions();
            let (_, mr) = middle.dimensions();
            assert_eq!(wr, mr, "same stride, same row count");
            for j in 0..wr {
                assert_eq!(
                    west.elevation(wc - 1, j),
                    middle.elevation(0, j),
                    "seam row {j} at stride {stride:?} must be bit-identical"
                );
            }
            // And at full resolution the seam elevation is the SOURCE
            // sample, not an interpolation: the seam at source column 4 is
            // the grid's own (j · 10 + 4).
            if stride.is_none() {
                for j in 0..wr {
                    assert_eq!(west.elevation(wc - 1, j), Some((j * 10 + 4) as f64));
                }
            }
        }
    }

    #[test]
    fn a_tiled_import_and_a_single_import_draw_the_same_ground() {
        // The brief's third host test, stated as the surface the two routes
        // would draw: the tiles' combined extent is the single window's,
        // and every sample the single read keeps appears, identical, in
        // exactly one tile's interior (the seams are shared edges, where
        // the two tiles that meet hold the same value by construction).
        //
        // 9 × 5 cells at 2 m, the window the grid's own span, tiles at
        // 8 m = 4 cells: the plan splits at cells 0, 4, 8 in x and 0, 4 in
        // y — 3 × 2 tiles (widths 4, 4, 1 and depths 4, 1, each shared one
        // cell into the neighbour that exists).
        let text = synthetic_grid(9, 5, DVec2::new(100.0, 200.0), 2.0);
        let window = Some((DVec2::new(100.0, 200.0), DVec2::new(118.0, 210.0)));
        let query = DemQuery {
            window,
            stride: None,
        };
        let single = import_dem(text.as_bytes(), &query).expect("the single-window read");
        let tiles = import_dem_tiled(text.as_bytes(), &query, 8.0).expect("the tiled read");
        assert_eq!(tiles.len(), 6, "3 × 2 tiles from the 4-cell split");
        // The combined easting span equals the single window's, exactly —
        // the drawn ground's X extent does not depend on the route.
        let span_tiles = tiles[2].header().extent_ne().x - tiles[0].header().origin().x;
        let span_single = single.header().extent_ne().x - single.header().origin().x;
        assert_eq!(span_tiles, span_single);
        // Every kept sample of the single read appears identically in the
        // tile whose interior holds it: tile (tx, ty) starts at source cell
        // (4·tx, 4·ty), and the seam column between two tiles is held by
        // both, identically (the seam test above is that claim's own).
        for ty in 0..2 {
            for tx in 0..3 {
                let tile = &tiles[ty * 3 + tx];
                let (tc, tr) = tile.dimensions();
                for j in 0..tr {
                    for i in 0..tc {
                        let at = tile.elevation(i, j);
                        let whole = single.elevation(4 * tx + i, 4 * ty + j);
                        assert_eq!(
                            at, whole,
                            "tile ({tx}, {ty}) cell ({i}, {j}) disagrees with the single read"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn the_size_estimator_sums_a_tiled_imports_tiles() {
        // TOOL-144's D12 note, exercised against the real tiles: the summed
        // estimate over the per-tile kept shapes is what the warning judges,
        // and it equals the single-window estimate plus the shared seams —
        // the honest number for what the import puts in memory.
        let text = synthetic_grid(10, 10, DVec2::ZERO, 1.0);
        let tiles =
            import_dem_tiled(text.as_bytes(), &DemQuery::default(), 4.0).expect("the tiled read");
        let shapes: Vec<(usize, usize)> = tiles.iter().map(|t| t.dimensions()).collect();
        let summed = DemGrid::estimate_windows_bytes(&shapes);
        let single = import_dem(text.as_bytes(), &DemQuery::default())
            .expect("the single read")
            .estimate_grid_bytes();
        assert!(
            summed.grid_bytes > single.grid_bytes,
            "the seams cost something, and the estimate says so"
        );
        assert_eq!(
            summed.grid_bytes - single.grid_bytes,
            (2 * 10 + 2 * 10 + 4) * 8
        );
    }

    // ── Hostile input: typed refusals, nothing silent ───────────────────

    #[test]
    fn not_a_dem_is_unknown_format() {
        assert_eq!(
            import_dem(b"\x89PNG\r\n\x1a\n not a grid", &DemQuery::default()),
            Err(DemImportError::UnknownFormat)
        );
        assert_eq!(
            import_dem(b"", &DemQuery::default()),
            Err(DemImportError::UnknownFormat)
        );
        assert_eq!(
            import_dem(b"ncols", &DemQuery::default()),
            Err(DemImportError::MalformedHeader { line: 1 })
        );
    }

    #[test]
    fn missing_header_keys_refuse_by_name() {
        let no_rows = "ncols 2\nxllcorner 0\nyllcorner 0\ncellsize 1\n1 2\n3 4\n";
        assert_eq!(
            import_dem(no_rows.as_bytes(), &DemQuery::default()),
            Err(DemImportError::MissingHeaderKey { key: "nrows" })
        );
        let no_cell = "ncols 2\nnrows 2\nxllcorner 0\nyllcorner 0\n1 2\n3 4\n";
        assert_eq!(
            import_dem(no_cell.as_bytes(), &DemQuery::default()),
            Err(DemImportError::MissingHeaderKey { key: "cellsize" })
        );
    }

    #[test]
    fn centre_registration_refuses_with_words() {
        let text = "ncols 2\nnrows 2\nxllcenter 0\nyllcorner 0\ncellsize 1\n1 2\n3 4\n";
        assert_eq!(
            import_dem(text.as_bytes(), &DemQuery::default()),
            Err(DemImportError::UnsupportedRegistration)
        );
    }

    #[test]
    fn non_positive_cellsize_refuses() {
        let text = "ncols 2\nnrows 2\nxllcorner 0\nyllcorner 0\ncellsize 0\n1 2\n3 4\n";
        assert!(matches!(
            import_dem(text.as_bytes(), &DemQuery::default()),
            Err(DemImportError::UnsupportedCell { .. })
        ));
    }

    #[test]
    fn bad_dimensions_refuse() {
        let text = "ncols -3\nnrows 2\nxllcorner 0\nyllcorner 0\ncellsize 1\n1 2\n3 4\n";
        assert!(matches!(
            import_dem(text.as_bytes(), &DemQuery::default()),
            Err(DemImportError::BadDimensions { .. })
        ));
    }

    #[test]
    fn truncation_refuses_with_counts() {
        // Promises 4 × 2 = 8 samples, carries 7 — every carried sample lands
        // inside the full-file window, so `found` counts them all.
        let text = "ncols 4\nnrows 2\nxllcorner 0\nyllcorner 0\ncellsize 1\n\
                    1 2 3 4\n5 6 7\n";
        assert_eq!(
            import_dem(text.as_bytes(), &DemQuery::default()),
            Err(DemImportError::Truncated {
                expected: 8,
                found: 7
            })
        );
    }

    #[test]
    fn excess_samples_refuse() {
        let text = "ncols 2\nnrows 2\nxllcorner 0\nyllcorner 0\ncellsize 1\n\
                    1 2\n3 4\n5\n";
        assert_eq!(
            import_dem(text.as_bytes(), &DemQuery::default()),
            Err(DemImportError::ExcessSamples { expected: 4 })
        );
    }

    #[test]
    fn garbage_and_non_finite_samples_refuse_at_their_line() {
        let text = "ncols 2\nnrows 2\nxllcorner 0\nyllcorner 0\ncellsize 1\n\
                    1 banana\n3 4\n";
        assert_eq!(
            import_dem(text.as_bytes(), &DemQuery::default()),
            Err(DemImportError::MalformedSample { line: 6 })
        );
        let text = "ncols 2\nnrows 2\nxllcorner 0\nyllcorner 0\ncellsize 1\n\
                    1 inf\n3 4\n";
        assert_eq!(
            import_dem(text.as_bytes(), &DemQuery::default()),
            Err(DemImportError::MalformedSample { line: 6 })
        );
    }

    #[test]
    fn header_keys_are_case_insensitive_and_order_free() {
        // GDAL writes `NODATA_value`; ESRI writes keys in any order. Both
        // parse to the same grid.
        let text = "YLLCORNER 6582000\nNROWS 3\nNODATA_value -9999\nCELLSIZE 3\n\
                    NCOLS 4\nXLLCORNER 658000\n\
                    12.0 12.5 13.0 13.5\n\
                    -9999 12.2 12.8 13.2\n\
                    -9999 -9999 12.4 12.9\n";
        let shuffled = parse(text);
        let reference = parse(COASTAL);
        assert_eq!(shuffled, reference);
    }

    #[test]
    fn declared_counts_never_size_an_allocation() {
        // The hostile case §4.3.3 names: a header claiming 10^12 columns is
        // refused AT THE DECLARATION — nothing is ever sized by a count the
        // file read out of itself (the cap is 2^30, past any real DEM).
        let text = "ncols 1000000000000\nnrows 1000000000000\nxllcorner 0\nyllcorner 0\n\
                    cellsize 1\n1 2 3\n";
        let err = import_dem(text.as_bytes(), &DemQuery::default()).unwrap_err();
        assert!(matches!(err, DemImportError::BadDimensions { .. }));
        // And a plausible-but-truncated claim refuses on the sample count,
        // having allocated only its (small, real) plan.
        let text = "ncols 1000\nnrows 1000\nxllcorner 0\nyllcorner 0\ncellsize 1\n1 2 3\n";
        let err = import_dem(text.as_bytes(), &DemQuery::default()).unwrap_err();
        assert!(matches!(err, DemImportError::Truncated { .. }));
    }

    #[test]
    fn a_realistic_stockholm_window_flow() {
        // The F9d flow in miniature: read the header, window the site,
        // decimate for an overview, fill the water, build the surface.
        let header_only = import_dem(COASTAL.as_bytes(), &DemQuery::default())
            .expect("header")
            .header()
            .extent_ne();
        assert_eq!(header_only, DVec2::new(658012.0, 6582009.0));

        let site = DVec2::new(658000.0, 6582000.0);
        let window = Some((site, site + DVec2::splat(6.0)));
        let grid = import_dem(
            COASTAL.as_bytes(),
            &DemQuery {
                window,
                stride: Some(2),
            },
        )
        .expect("windowed and decimated");
        assert_eq!(grid.dimensions(), (1, 1)); // 2×2 cells at stride 2 → 1 block
                                               // …and the full-resolution window of the same site:
        let full = import_dem(
            COASTAL.as_bytes(),
            &DemQuery {
                window,
                stride: None,
            },
        )
        .expect("windowed");
        assert_eq!(full.dimensions(), (2, 2));
        let surface = full
            .into_heightfield(site, NodataFill::Constant(0.0))
            .expect("surface");
        assert_eq!(surface.dimensions(), (2, 2));
        assert_eq!(surface.origin(), DVec3::ZERO);
    }

    // ── GeoTIFF (TOOL-151) ───────────────────────────────────────────────
    //
    // The fixture is a hand-assembled minimal GeoTIFF — the byte-level
    // counterpart of F9b's hand-written `.asc` text. It is built here, in
    // code, so the test is host-run and self-contained: a classic little-endian
    // TIFF, one strip of f64 samples, single band, north-up, square cells,
    // with the four tags a DEM needs (ModelPixelScale 33550, ModelTiepoint
    // 33922, GeoKeyDirectory 34735, GDAL_NODATA 42113). The same builder
    // parameterises origin/cell/nodata/epsg so the nodata, window+stride and
    // CRS tests each build the file they assert against.

    /// One IFD entry: tag, type, count, and the value-or-offset slot.
    /// `pack` writes the 12-byte record; short values are inlined.
    struct Entry {
        tag: u16,
        typ: u16,
        count: u32,
        /// The 4 value/offset bytes, little-endian pre-packed.
        slot: [u8; 4],
    }
    impl Entry {
        fn ascii(tag: u16, value: u32) -> Self {
            Entry {
                tag,
                typ: 2,
                count: 0, // caller fixes when it knows the length
                slot: value.to_le_bytes(),
            }
        }
        fn short(tag: u16, value: u16) -> Self {
            let mut slot = [0u8; 4];
            slot[..2].copy_from_slice(&value.to_le_bytes());
            Entry {
                tag,
                typ: 3,
                count: 1,
                slot,
            }
        }
        fn long(tag: u16, value: u32) -> Self {
            Entry {
                tag,
                typ: 4,
                count: 1,
                slot: value.to_le_bytes(),
            }
        }
        fn rational_offset(tag: u16, typ: u16, count: u32, offset: u32) -> Self {
            // Values too wide for the 4-byte slot live out-of-line; `slot`
            // then holds the OFFSET to them, not the value.
            Entry {
                tag,
                typ,
                count,
                slot: offset.to_le_bytes(),
            }
        }
    }

    /// The options a fixture GeoTIFF is built from — the knobs the tests turn.
    struct TiffSpec {
        cols: usize,
        rows: usize,
        /// South-west corner of the south-west cell, easting/northing.
        origin: DVec2,
        /// The pixel scale's X width (a square DEM's cell).
        cell: f64,
        /// The pixel scale's Y width; `None` is the square default (`cell`).
        /// Set it to exercise the non-square refusal.
        cell_y: Option<f64>,
        nodata: Option<f64>,
        epsg: Option<u16>,
        /// Elevations in SOURCE row order (south-west first), `rows * cols`.
        z: Vec<f64>,
    }

    /// Assemble a minimal north-up single-band f64 GeoTIFF. The layout is the
    /// classic TIFF one: 8-byte header, the sample strip, the out-of-line tag
    /// values, then the IFD. Everything is little-endian (`II*\0`).
    fn geotiff_fixture(spec: &TiffSpec) -> Vec<u8> {
        let TiffSpec {
            cols,
            rows,
            origin,
            cell,
            cell_y,
            nodata,
            epsg,
            z,
        } = spec;
        assert_eq!(z.len(), cols * rows, "one elevation per sample");
        let cell_y = cell_y.unwrap_or(*cell);

        let mut buf = Vec::new();
        // Header: byte order, magic 42, offset to IFD (filled in at the end).
        buf.extend_from_slice(b"II");
        buf.extend_from_slice(&42u16.to_le_bytes());
        buf.extend_from_slice(&0u32.to_le_bytes()); // IFD offset placeholder

        // The sample strip, in the file's NORTH-first row order: source row
        // j (south-up) is file row `rows - 1 - j`, mirroring the `.asc` flip.
        let strip_off = buf.len() as u32;
        for fr in 0..*rows {
            let j = rows - 1 - fr;
            for i in 0..*cols {
                buf.extend_from_slice(&z[j * cols + i].to_le_bytes());
            }
        }
        let strip_bytes = (cols * rows * 8) as u32;

        // Out-of-line tag values, each word-aligned.
        let pad = |buf: &mut Vec<u8>| {
            if !buf.len().is_multiple_of(2) {
                buf.push(0);
            }
        };
        // ModelPixelScale (33550): [cell, cell_y, 0].
        pad(&mut buf);
        let scale_off = buf.len() as u32;
        for v in [*cell, cell_y, 0.0] {
            buf.extend_from_slice(&v.to_le_bytes());
        }
        // ModelTiepoint (33922): raster (0,0,0) -> geo. A north-up file names
        // the NORTH-west corner's Y here (origin.y + rows*cell_y), which is
        // the corner the reader walks `rows` cells down from to find the
        // south-west origin.
        pad(&mut buf);
        let tie_off = buf.len() as u32;
        let nw_y = origin.y + *rows as f64 * cell_y;
        for v in [0.0, 0.0, 0.0, origin.x, nw_y, 0.0] {
            buf.extend_from_slice(&v.to_le_bytes());
        }
        // GeoKeyDirectory (34735): header {1,1,0,N} then the EPSG projected-CRS
        // key {3072, 0, 1, epsg} when one is named.
        let mut geokeys: Vec<u16> = vec![1, 1, 0, 0];
        if let Some(code) = epsg {
            geokeys[3] = 1;
            geokeys.extend_from_slice(&[3072, 0, 1, *code]);
        }
        pad(&mut buf);
        let geokey_off = buf.len() as u32;
        for k in &geokeys {
            buf.extend_from_slice(&k.to_le_bytes());
        }
        // GDAL_NODATA (42113): the sentinel as ASCII, NUL-terminated.
        let nodata_ascii = nodata.map(|v| format!("{v}\0"));
        let mut nodata_off_count = None;
        if let Some(text) = &nodata_ascii {
            pad(&mut buf);
            let off = buf.len() as u32;
            buf.extend_from_slice(text.as_bytes());
            nodata_off_count = Some((off, text.len() as u32));
        }

        // The IFD. Entries are written in ascending tag order (TIFF wants
        // sorted tags); the count goes in the header word, then the entries,
        // then the next-IFD offset (0 = none).
        let ifd_off = buf.len() as u32;
        let mut entries: Vec<Entry> = vec![
            Entry::long(256, *cols as u32), // ImageWidth
            Entry::long(257, *rows as u32), // ImageLength
            Entry::short(258, 64),          // BitsPerSample
            Entry::short(259, 1),           // Compression: none
            Entry::short(262, 1),           // Photometric: BlackIsZero
            Entry::long(273, strip_off),    // StripOffsets
            Entry::short(277, 1),           // SamplesPerPixel
            Entry::long(278, *rows as u32), // RowsPerStrip
            Entry::long(279, strip_bytes),  // StripByteCounts
            // SampleFormat: 3 = IEEE floating point.
            Entry::short(339, 3),
            Entry::rational_offset(33550, 12, 3, scale_off), // ModelPixelScale (DOUBLE)
            Entry::rational_offset(33922, 12, 6, tie_off),   // ModelTiepoint (DOUBLE)
            Entry::rational_offset(34735, 3, geokeys.len() as u32, geokey_off), // GeoKeyDirectory (SHORT)
        ];
        if let Some((off, count)) = nodata_off_count {
            let mut e = Entry::ascii(42113, off);
            e.count = count;
            entries.push(e);
        }
        entries.sort_by_key(|e| e.tag);
        buf.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        for e in &entries {
            buf.extend_from_slice(&e.tag.to_le_bytes());
            buf.extend_from_slice(&e.typ.to_le_bytes());
            buf.extend_from_slice(&e.count.to_le_bytes());
            buf.extend_from_slice(&e.slot);
        }
        buf.extend_from_slice(&0u32.to_le_bytes()); // next IFD: none

        // Patch the header's IFD offset.
        buf[4..8].copy_from_slice(&ifd_off.to_le_bytes());
        buf
    }

    /// The reference DEM as a GeoTIFF: the COASTAL tile's own numbers — 4 × 3
    /// at 3 m from (658000, 6582000), nodata -9999 over the west water, and
    /// the same twelve elevations — so the two backends read the SAME ground
    /// and the cross-format test asserts one grid.
    fn coastal_geotiff() -> Vec<u8> {
        // Source row order (south-west first), mirroring COASTAL's parsed grid.
        // North row: 12.0 12.5 13.0 13.5; middle: hole 12.2 12.8 13.2;
        // south: hole hole 12.4 12.9.
        let hole = -9999.0;
        geotiff_fixture(&TiffSpec {
            cols: 4,
            rows: 3,
            origin: DVec2::new(658000.0, 6582000.0),
            cell: 3.0,
            cell_y: None,
            nodata: Some(hole),
            epsg: Some(3011), // SWEREF99 18 00
            z: vec![
                hole, hole, 12.4, 12.9, // south row (source row 0)
                hole, 12.2, 12.8, 13.2, // middle
                12.0, 12.5, 13.0, 13.5, // north row
            ],
        })
    }

    #[test]
    fn the_door_sniffs_a_tiff_and_routes_it_to_the_geotiff_backend() {
        // The format detection is the door's one job: a TIFF magic routes to
        // the GeoTIFF arm, and the `.asc` reader never sees it.
        let grid =
            import_dem(&coastal_geotiff(), &DemQuery::default()).expect("a readable GeoTIFF");
        assert_eq!(grid.dimensions(), (4, 3));
        assert_eq!(grid.header().origin(), DVec2::new(658000.0, 6582000.0));
        assert_eq!(grid.header().cell_size(), 3.0);
    }

    #[test]
    fn geotiff_and_asc_read_the_same_ground() {
        // The cross-format invariant: the SAME tile as `.asc` and as GeoTIFF
        // yields the same elevations, cell for cell, holes included.
        let tiff = import_dem(&coastal_geotiff(), &DemQuery::default()).expect("tiff");
        let asc = parse(COASTAL);
        assert_eq!(tiff.dimensions(), asc.dimensions());
        for j in 0..3 {
            for i in 0..4 {
                assert_eq!(
                    tiff.elevation(i, j),
                    asc.elevation(i, j),
                    "cell ({i}, {j}) disagrees across formats"
                );
            }
        }
        assert_eq!(tiff.nodata_count(), asc.nodata_count());
        assert_eq!(tiff.header().nodata_value(), Some(-9999.0));
    }

    #[test]
    fn geotiff_nodata_cells_are_holes_and_round_trip_the_policy() {
        // The nodata-tagged cell round-trips the fill policy exactly as the
        // `.asc` water does: holes are `None` through the read, and the
        // declared fill resolves them at the kernel boundary.
        let grid = import_dem(&coastal_geotiff(), &DemQuery::default()).expect("tiff");
        assert_eq!(grid.nodata_count(), 3);
        assert_eq!(grid.elevation(0, 1), None, "open water stays a hole");
        let surface = grid
            .into_heightfield(DVec2::ZERO, NodataFill::Constant(0.0))
            .expect("a declared fill");
        assert_eq!(surface.elevations()[0], 0.0, "filled at sea level, by name");
    }

    #[test]
    fn geotiff_window_and_stride_keep_the_streamed_discipline() {
        // The window+stride reduction runs DURING the scan off the decoded
        // pixel window, never materialising the county: the same arithmetic
        // the `.asc` scan uses, asserted against the known tile.
        let site = DVec2::new(658000.0, 6582000.0);
        let window = Some((site, site + DVec2::splat(6.0)));
        let full = import_dem(
            &coastal_geotiff(),
            &DemQuery {
                window,
                stride: None,
            },
        )
        .expect("windowed");
        assert_eq!(full.dimensions(), (2, 2));
        assert_eq!(full.header().origin(), site);
        // Stride 2 over the whole 4×3 tile: ⌈4/2⌉×⌈3/2⌉ = 2×2 kept blocks,
        // each the block average (holes skipped) — the decimation filter, not
        // a resample.
        let dec = import_dem(
            &coastal_geotiff(),
            &DemQuery {
                window: None,
                stride: Some(2),
            },
        )
        .expect("decimated");
        assert_eq!(dec.dimensions(), (2, 2));
        assert_eq!(dec.header().cell_size(), 6.0);
        // South-west block: source cells (0..2, 0..2) = {hole, hole, hole,
        // 12.2} → 12.2. South-east: (2..4, 0..2) = {12.4, 12.9, 12.8, 13.2}
        // → 12.825.
        assert_eq!(dec.elevation(0, 0), Some(12.2));
        assert_eq!(dec.elevation(1, 0), Some(12.825));
        // North-west partial block (rows 2..3 only, one source row): {12.0,
        // 12.5} → 12.25 — the far-edge partial keeps its smaller average.
        assert_eq!(dec.elevation(0, 1), Some(12.25));
        assert_eq!(dec.elevation(1, 1), Some(13.25));
    }

    #[test]
    fn geotiff_crs_hint_comes_from_the_geotiff_epsg_key() {
        // The one fact GeoTIFF carries that `.asc` never does: the GeoKeys'
        // EPSG code, as the canonical `EPSG:nnnn` spelling `ProjectedCrs` and
        // the document's `Crs=` option already parse — so TOOL-143's guard
        // meets the file where the document already is. No EPSG is `None`.
        let grid = import_dem(&coastal_geotiff(), &DemQuery::default()).expect("tiff");
        assert_eq!(grid.header().crs_hint(), Some("EPSG:3011"));
        // Rebuild without the EPSG key: same grid, no hint — the guard's
        // `Undeclared` arm, never a guessed name.
        let bare = geotiff_fixture(&TiffSpec {
            cols: 4,
            rows: 3,
            origin: DVec2::new(658000.0, 6582000.0),
            cell: 3.0,
            cell_y: None,
            nodata: Some(-9999.0),
            epsg: None,
            z: vec![
                -9999.0, -9999.0, 12.4, 12.9, -9999.0, 12.2, 12.8, 13.2, 12.0, 12.5, 13.0, 13.5,
            ],
        });
        let grid = import_dem(&bare, &DemQuery::default()).expect("tiff without epsg");
        assert_eq!(grid.header().crs_hint(), None);
    }

    #[test]
    fn geotiff_convention_refusals_are_typed_and_in_words() {
        // A non-square cell refuses rather than pick one axis and silently
        // resample the other — the `UnsupportedCell` arm, shared with the
        // `.asc` reader's non-positive-cellsize refusal.
        let nonsquare = geotiff_fixture(&TiffSpec {
            cols: 2,
            rows: 2,
            origin: DVec2::ZERO,
            cell: 1.0,
            cell_y: Some(2.0), // pixel_width 1 ≠ |pixel_height| 2
            nodata: None,
            epsg: None,
            z: vec![1.0, 2.0, 3.0, 4.0],
        });
        assert!(matches!(
            import_dem(&nonsquare, &DemQuery::default()),
            Err(DemImportError::UnsupportedCell { .. })
        ));

        // A non-finite sample refuses typed, in words — never a poisoned
        // average downstream. The strip's first sample is at byte offset 8.
        let mut nan = geotiff_fixture(&TiffSpec {
            cols: 2,
            rows: 2,
            origin: DVec2::ZERO,
            cell: 1.0,
            cell_y: None,
            nodata: None,
            epsg: None,
            z: vec![1.0, 2.0, 3.0, 4.0],
        });
        nan[8..16].copy_from_slice(&f64::NAN.to_le_bytes());
        assert!(matches!(
            import_dem(&nan, &DemQuery::default()),
            Err(DemImportError::GeoTiffRead { .. })
        ));
    }

    /// Extend the classic-TIFF fixture builder to the BigTIFF (43-magic)
    /// form, per TOOL-261: the same raster at wider offsets, so county-scale
    /// Lantmäteriet exports past 4 GB read. The layout is the BigTIFF one:
    /// 16-byte header (byte order, magic 43, offset-size 8, reserved 0,
    /// 8-byte first-IFD offset), then the sample strip and out-of-line tag
    /// values (shifted by 8 vs the classic layout), then the IFD with
    /// 8-byte count and 20-byte entries whose value/offset slots are 8 bytes.
    /// Everything stays little-endian (`II+\0`).
    /// Whether the CLASSIC fixture wrote this entry's value out-of-line — its
    /// 4-byte slot could not hold it, so the slot names an offset. Used by the
    /// BigTIFF builder to decide whether to dereference-and-inline (a value
    /// that fits the wider slot) or to shift the offset (one that does not).
    fn is_offset_classic(tag: u16, typ: u16, count: u64) -> bool {
        let type_size = match typ {
            1 | 2 | 6 | 7 => 1u64,
            3 | 8 => 2,
            4 | 9 | 11 => 4,
            _ => 8,
        };
        // StripOffsets is a real offset even at count 1; every other tag is
        // out-of-line in the classic fixture exactly when its bytes exceed
        // the classic 4-byte slot.
        tag == 273 || count * type_size > 4
    }

    fn geotiff_fixture_bigtiff(spec: &TiffSpec) -> Vec<u8> {
        // Build the classic fixture first and translate it — the tags, the
        // strip, and the out-of-line values are identical; only the header,
        // the offsets, and the IFD record widths change. This keeps the two
        // builders asserting the SAME ground.
        let classic = geotiff_fixture(spec);
        let ifd_off = u32::from_le_bytes(classic[4..8].try_into().unwrap()) as usize;
        let n = u16::from_le_bytes(classic[ifd_off..ifd_off + 2].try_into().unwrap()) as usize;
        let mut entries: Vec<(u16, u16, u64, [u8; 8])> = Vec::new();
        for k in 0..n {
            let base = ifd_off + 2 + 12 * k;
            let tag = u16::from_le_bytes(classic[base..base + 2].try_into().unwrap());
            let typ = u16::from_le_bytes(classic[base + 2..base + 4].try_into().unwrap());
            let count = u32::from_le_bytes(classic[base + 4..base + 8].try_into().unwrap()) as u64;
            let mut slot = [0u8; 8];
            slot[..4].copy_from_slice(&classic[base + 8..base + 12]);
            entries.push((tag, typ, count, slot));
        }
        // Body: everything between the 8-byte classic header and the IFD is
        // strip + out-of-line values, which stay at the SAME offsets in the
        // BigTIFF (its header is 16 bytes, so shift the body by 8).
        let body = &classic[8..ifd_off];
        let shift = 8u64; // BigTIFF header is 16 B vs the classic 8 B.
        let mut buf = Vec::new();
        buf.extend_from_slice(b"II");
        buf.extend_from_slice(&43u16.to_le_bytes());
        buf.extend_from_slice(&8u16.to_le_bytes()); // offset size
        buf.extend_from_slice(&0u16.to_le_bytes()); // reserved
        let ifd_pos = (16 + body.len()) as u64;
        buf.extend_from_slice(&ifd_pos.to_le_bytes()); // first IFD offset
        buf.extend_from_slice(body);
        buf.extend_from_slice(&(entries.len() as u64).to_le_bytes());
        for (tag, typ, count, slot) in &mut entries {
            // An entry's 8-byte slot holds its VALUE inline when the value
            // fits, otherwise the OFFSET to the out-of-line values. Whether
            // it fits is `count × type_size ≤ 8`: a SHORT (2 B) count 1–4 is
            // inline, a LONG (4 B) count 1–2, a DOUBLE (8 B) count 1, and the
            // ASCII nodata string when its bytes fit the slot. The one
            // exception is 273 StripOffsets: a LONG count 1 that is a real
            // offset by the format's own semantics, never an inline value.
            // LONG 279 StripByteCounts is the inline value it reads as.
            let type_size = match *typ {
                1 | 2 | 6 | 7 => 1u64, // BYTE, ASCII, SBYTE, UNDEFINED
                3 | 8 => 2,            // SHORT, SSHORT
                4 | 9 | 11 => 4,       // LONG, SLONG, FLOAT
                _ => 8,                // RATIONAL..DOUBLE, LONG8/IFD8
            };
            let fits_inline = *count * type_size <= 8;
            let is_offset = *tag == 273 || !fits_inline;
            buf.extend_from_slice(&tag.to_le_bytes());
            buf.extend_from_slice(&typ.to_le_bytes());
            buf.extend_from_slice(&count.to_le_bytes());
            if *tag == 273 {
                // StripOffsets: the one real offset among the LONG count-1s.
                let off = u32::from_le_bytes(slot[..4].try_into().unwrap()) as u64;
                buf.extend_from_slice(&(off + shift).to_le_bytes());
            } else if fits_inline && is_offset_classic(*tag, *typ, *count) {
                // A value the classic fixture wrote OUT-of-line (its 4-byte
                // slot could not hold it) that the wider BigTIFF slot CAN
                // hold: dereference the classic offset and inline the bytes.
                // The nodata string is the case — 6 B, out-of-line in
                // classic, inline here.
                let off = u32::from_le_bytes(slot[..4].try_into().unwrap()) as usize;
                let n = (*count * type_size) as usize;
                let mut inline = [0u8; 8];
                inline[..n].copy_from_slice(&classic[off..off + n]);
                buf.extend_from_slice(&inline);
            } else if is_offset {
                let off = u32::from_le_bytes(slot[..4].try_into().unwrap()) as u64;
                buf.extend_from_slice(&(off + shift).to_le_bytes());
            } else {
                buf.extend_from_slice(slot);
            }
        }
        buf.extend_from_slice(&0u64.to_le_bytes()); // next IFD: none
        buf
    }

    #[test]
    fn bigtiff_reads_through_the_door_like_the_classic_fixture() {
        // TOOL-261: the door routes the 43-magic form to `read_geotiff`, and
        // the pinned codec decodes the 8-byte-offset layout. The grid is the
        // SAME ground as the classic fixture — the formats differ only in
        // offset width.
        let big = geotiff_fixture_bigtiff(&TiffSpec {
            cols: 4,
            rows: 3,
            origin: DVec2::new(658000.0, 6582000.0),
            cell: 3.0,
            cell_y: None,
            nodata: Some(-9999.0),
            epsg: Some(3011),
            z: vec![
                -9999.0, -9999.0, 12.4, 12.9, -9999.0, 12.2, 12.8, 13.2, 12.0, 12.5, 13.0, 13.5,
            ],
        });
        let grid = import_dem(&big, &DemQuery::default()).expect("a readable BigTIFF");
        assert_eq!(grid.dimensions(), (4, 3));
        assert_eq!(grid.header().origin(), DVec2::new(658000.0, 6582000.0));
        assert_eq!(grid.header().cell_size(), 3.0);
        assert_eq!(grid.header().crs_hint(), Some("EPSG:3011"));
        assert_eq!(grid.nodata_count(), 3);
    }

    #[test]
    fn bigtiff_window_and_stride_keep_the_streamed_discipline() {
        // The window+stride read runs through `plan_scan` exactly as the
        // classic form does: the same decimation arithmetic, the same
        // partial-block far edge, the same holes skipped.
        let big = geotiff_fixture_bigtiff(&TiffSpec {
            cols: 4,
            rows: 3,
            origin: DVec2::new(658000.0, 6582000.0),
            cell: 3.0,
            cell_y: None,
            nodata: Some(-9999.0),
            epsg: Some(3011),
            z: vec![
                -9999.0, -9999.0, 12.4, 12.9, -9999.0, 12.2, 12.8, 13.2, 12.0, 12.5, 13.0, 13.5,
            ],
        });
        let site = DVec2::new(658000.0, 6582000.0);
        let window = Some((site, site + DVec2::splat(6.0)));
        let full = import_dem(
            &big,
            &DemQuery {
                window,
                stride: None,
            },
        )
        .expect("windowed");
        assert_eq!(full.dimensions(), (2, 2));
        assert_eq!(full.header().origin(), site);
        let dec = import_dem(
            &big,
            &DemQuery {
                window: None,
                stride: Some(2),
            },
        )
        .expect("decimated");
        assert_eq!(dec.dimensions(), (2, 2));
        assert_eq!(dec.header().cell_size(), 6.0);
        assert_eq!(dec.elevation(0, 0), Some(12.2));
        assert_eq!(dec.elevation(1, 0), Some(12.825));
        assert_eq!(dec.elevation(0, 1), Some(12.25));
        assert_eq!(dec.elevation(1, 1), Some(13.25));
    }
}
