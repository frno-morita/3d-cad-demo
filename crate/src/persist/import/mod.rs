//! The interchange imports: the first is ASCII DXF (task `F7`,
//! PERSISTENCE.md §6.5).
//!
//! Import is **not export run backwards** (§6.5): the exporters walk our
//! invariant-checked model, while an importer receives arbitrary foreign
//! structure and must land it in a model that validates. So everything here is
//! written in the posture of `persist`'s own loader (§4.3.3): the bytes are
//! hostile, every refusal is typed, nothing panics, and nothing allocates on a
//! count it read out of the file.
//!
//! One importer lives here today — [`import_dxf`], the parser half of the
//! trace-the-survey workflow. The module is a directory rather than a file
//! because §6.5 names the second importer already (IFC in, geometry-as-imported)
//! and it will arrive beside this one, not inside it (**D12**). What is shared
//! between importers when there are two is decided then, not guessed now — the
//! export side's shared walk earned its place in `export/mod.rs` because three
//! writers consumed it on the day it was written.
//!
//! Nothing here is wired to anything: no boundary, no drag-drop, no
//! `History::push`. The app hook follows `F2`'s surface as a separate filing —
//! the `F7` brief is explicit that this row is the pure parser only.

mod dxf;

pub use dxf::{
    import_dxf, ChainVertex, DxfDrawing, DxfEntity, DxfGeometry, DxfImportError, DxfUnit,
    Footprint, FootprintError, ImportedPolyline, SkippedEntities,
};
