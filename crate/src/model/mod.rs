//! Semantic / BIM element model, IFC-aligned. Owned by task `0.6`.
//!
//! [`ElementClass`] `{ Wall, Slab, Column, Beam, Roof, Opening, Space, Generic }`,
//! [`Level`] `{ name, elevation }`, typed [`PropertySet`], and the [`Document`]
//! root — which is also the undo snapshot unit.
//!
//! Per decision **D8**, georeferencing lives here rather than in the renderer:
//! the `Document` carries an optional [`MapConversion`] (field-for-field
//! equivalent to IFC4's `IfcMapConversion`), the active `Tolerance`, and a
//! [`Unit`] display unit. Stored coordinates are **always metres**; changing the
//! display unit must never rewrite them.
//!
//! ## What this layer is, and is not
//!
//! The model is the **semantic** half of an object — what it is, where it belongs,
//! what it is worth in a schedule. The geometry is the kernel's, and the two are
//! joined **by id, never by containment**: [`Element::solid`] holds a handle into
//! task `0.4`'s solid arena. That split is what lets geometry be regenerated
//! without rewriting semantics, and a property edit avoid invalidating a
//! tessellation.
//!
//! Since task `3.5` the document also holds geometry that is **not** an object in
//! that sense: a [`DrawnCurve`] has no class, no level and no properties, because
//! a construction line is not a building element and IFC does not call one either
//! ([`curve`] argues it at length). It is here because it is *authored* and must
//! therefore be undoable and saved — the document is the undo unit, so anything
//! the user creates and expects to keep belongs in it.
//!
//! Three invariants run through every module here:
//!
//! 1. **Metres, f64, model space.** Every stored magnitude. The display unit
//!    ([`unit`]) and the georeference ([`georef`]) are read-time transforms, applied
//!    at the UI and at import/export respectively — never in the kernel, never per
//!    frame.
//! 2. **Ids, not references** (`AGENTS.md` invariant 7). Nothing here holds an
//!    `Rc<RefCell<>>` or an index. That is what makes [`Document`] clone into a
//!    complete, acyclic undo snapshot for task `1.2`, and what makes
//!    [`ElementId`] / [`LevelId`] / [`DrawnCurveId`] newtypes over `EntityId`
//!    necessary rather than decorative: the model's three arenas and the kernel's
//!    topology arenas are id spaces whose raw handles are indistinguishable.
//! 3. **A relation is consistent or it is refused.** Every edge between two
//!    elements lives in one store on [`Document`], typed by [`RelationKind`] and
//!    held in both directions, so only [`Document`] may edit it and
//!    [`Document::validate`] proves the two halves agree. [`RelationKind::Voids`]
//!    (IFC's `IfcRelVoidsElement`) is the one kind today; the store is what makes
//!    the next four a variant rather than a rewrite.
//!
//! ## Module map
//!
//! | Module | Contents |
//! | --- | --- |
//! | [`store`] | The model's generational arena — its own id space |
//! | [`curve`] | `DrawnCurve` / `Polyline`: free-standing drawn geometry (`3.5`) |
//! | [`unit`] | Display units and dimension-aware conversion |
//! | [`property`] | Typed `PropertyValue` / `PropertySet` |
//! | [`georef`] | `MapConversion` / `ProjectedCrs` (D8) |
//! | [`level`] | `Level`: a named horizontal datum |
//! | [`element`] | `ElementClass`, `Element`, `Provenance`, `Placement`, `Recipe` |
//! | [`quantities`] | Measured quantities — volume, footprint, wall net area (`TOOL-156`) |
//! | [`regen`] | Replaying a derived element's `Recipe` under the same id (`7.0`) |
//! | [`document`] | `Document` root, the relation store, validation |
//!
//! ## The paper-space anchor (D96, `TOOL-288`)
//!
//! D25 reserves **paper space** as a fourth coordinate frame alongside D8's
//! three, and D96 decides its type ahead of the first sheet row: `PaperPoint`,
//! metres, f64, distinct from every model coordinate so the compiler — not a
//! comment — refuses to store one as the other. Its home will be a
//! `crate::model::paper` module beside these, added to the list above in the
//! same commit that mints it. The unit is **metres**, matching the DXF writer's
//! pinned `$INSUNITS=6`; mixed paper-units (mm paper, m model) is the classic
//! 1:1-reads-as-1:1000 import bug and is refused on that hazard. A viewport
//! NAMES a stored section/CPlane and positions it in paper coordinates — the
//! reference shape, never a baked transform, which is what keeps D25's two
//! frames distinct — and DXF R2000 (`AC1015`) viewports cannot carry a
//! per-viewport UCS, so section viewports are pre-transformed to the sheet, an
//! alignment `persist::export::plan`'s flat-at-z=0 section loops already
//! consume. The frame TYPE and its first consumer land with the first sheet
//! row; until then this anchor is the whole of paper space, and no paper
//! coordinate may be stored as a `DVec2`/`DVec3` in model space.
//!
//! ## What `use crate::model::…` reaches
//!
//! **Every public type of every module here**, which is the point of the list at
//! the bottom of this file and was not true until task `0.6d`: `0.6b` added
//! `Provenance` and `GeometryError` and `0.6c` added `Placement`, and neither row
//! owned this file, so three of `element`'s five public types were reachable only
//! as `crate::model::element::Placement` — a vocabulary that looked uniform and
//! was not. Nothing was blocked by that; the cost was an error message for the
//! Phase 3 tool author who guessed the obvious path. A new public type in any
//! module below belongs in that list in the same commit.

pub mod curve;
pub mod document;
pub mod element;
pub mod georef;
pub mod level;
pub mod property;
pub mod quantities;
pub mod regen;
pub mod store;
pub mod unit;

pub use curve::{CurveError, DrawnCurve, Polyline};
pub use document::{
    ChangeKind, Document, DrawnCurveId, ElementDiff, ElementFate, ElementId, LevelId, ModelIssue,
    ParamError, ParamValue, Relation, RelationKind, VoidError,
};
pub use element::{
    Element, ElementClass, GeometryError, Operation, Placement, ProfileSource, Provenance, Recipe,
};
pub use georef::{CrsResolution, DatumResolution, MapConversion, ProjectedCrs, VerticalDatum};
pub use level::Level;
pub use property::{PropertySet, PropertyValue};
pub use quantities::{
    document_quantities, element_quantities, DocumentQuantities, ElementQuantities, NamedQuantity,
    QuantityGroup, WallQuantities,
};
pub use regen::{regenerate, RegenError};
pub use store::Arena;
pub use unit::Unit;
