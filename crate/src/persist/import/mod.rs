//! The interchange imports: ASCII DXF (task `F7`, PERSISTENCE.md §6.5) and
//! gridded DEM elevation (task `F9b`).
//!
//! Import is **not export run backwards** (§6.5): the exporters walk our
//! invariant-checked model, while an importer receives arbitrary foreign
//! structure and must land it in a model that validates. So everything here is
//! written in the posture of `persist`'s own loader (§4.3.3): the bytes are
//! hostile, every refusal is typed, nothing panics, and nothing allocates on a
//! count it read out of the file.
//!
//! Two importers live here today — [`import_dxf`], the parser half of the
//! trace-the-survey workflow, and [`import_dem`], the terrain pipeline's
//! file-based DEM reader (`F9b`). The module is a directory rather than a file
//! because §6.5 names the second importer already and it arrived beside the
//! first, not inside it (**D12**). What two importers share, measured on the
//! day the second landed: the **posture** (hostile bytes, typed refusals, no
//! allocation on a declared count), which is a rule each module states in its
//! own words rather than a trait — the two read different families (entity
//! soup vs. regular grid), produce different models (drawing vs. data), and a
//! shared abstraction over two instances would be the guessed-at coupling the
//! reservation above refused to build early.
//!
//! The wiring lives one crate out, in the boundary (`crate-wasm`): `F7a`'s
//! `importDxf` export routes DXF bytes through [`import_dxf`] and adopts the
//! drawing with one `History::push`, `F9d`'s `importDem` does the same for a
//! DEM, and the chrome hands both their bytes — the File-menu entries beside
//! each other and drag-drop routed by extension. This layer stays the pure
//! parser it was written as: hostile bytes in, typed refusals out, nothing
//! here naming the GPU/DOM stack (invariant 1).

mod dem;
mod dxf;

pub use dem::{
    estimate_retained_import, import_dem, import_dem_tiled, import_dem_with_prj, plan_tiles,
    retained_import_bytes, stride_under_retained_ceiling, DemEstimate, DemGrid, DemHeader,
    DemImportError, DemQuery, NodataFill, RetainedEstimate, RetainedVerdict, TilePlan,
    RETAINED_IMPORT_CEILING_BYTES, SIZE_WARNING_THRESHOLD_BYTES,
};
pub use dxf::{
    import_dxf, ChainVertex, DxfDrawing, DxfEntity, DxfGeometry, DxfImportError, DxfUnit,
    Footprint, FootprintError, ImportedPolyline, SkippedEntities,
};
