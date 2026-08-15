//! Exporting the model: meshes, the drafting plan, and the building.
//!
//! # Mesh export: the same boundary, a different producer (`F4b`)
//!
//! [`exportGlb`](Aurora::export_glb), [`exportObj`](Aurora::export_obj) and
//! [`exportStl`](Aurora::export_stl) hand back a byte string per call, the way
//! `saveDocument` does, and for the same two reasons: one crossing per user
//! action (invariant 6), and no format knowledge on this side of the line.
//! `persist::export` decides what an export contains — which elements, where
//! their origin is, and what a refusal says — and it decided all three of those
//! once so the formats cannot drift.
//!
//! Three properties are worth stating because they are easy to break here:
//!
//! * **An export is a read.** It takes no clock, mints no identity, does not
//!   touch [`App::head`] and does not mark the document saved: producing a
//!   `.stl` is not saving the drawing, and telling the user it was would lose
//!   work. That is the whole difference between this and [`App::save`].
//! * **OBJ crosses as bytes, not as a string.** It is the one writer that
//!   returns text, and narrowing all three to `Uint8Array` is what lets the
//!   chrome hold one destination path for every format (`F2`'s `Destination`)
//!   instead of one per encoding.
//! * **Every element gets tessellated, so this is not a per-frame call**, and
//!   nothing here caches the result: the [`TessCache`] is keyed to the render
//!   origin, and an export is deliberately about the object's own centre.
//!
//! # The drafting export, and where its options live (`F5b`)
//!
//! [`exportDxf`](Aurora::export_dxf) joins them for a format that is not a mesh
//! — a plan, in linework — and it is the first export that takes **options**:
//! which fact names a layer, and whether the coordinates are the document's or
//! the site's. They cross as arguments from the chrome rather than as a default
//! chosen here, so that the options dialog nobody has written yet replaces two
//! constants in `state.svelte.ts` instead of unpicking this boundary (**D12**).
//!
//! That is also why [`App::export`] now takes `impl FnOnce` instead of a `fn`
//! pointer: the options travel *with the writer*, in the closure, so the shared
//! seam keeps deciding one thing — which model an export is of — and gains
//! nothing per format.
//!
//! # The BIM export, and the one value it needs that a snapshot does not hold
//!
//! [`exportIfc`](Aurora::export_ifc) is the fifth, and the only writer that asks
//! this side for something beyond "which model": the document's
//! [`DocumentId`](aurora::persist::DocumentId), because every IFC GlobalId is
//! derived from it. It rides the closure exactly as `exportDxf`'s options do —
//! read from [`App::head`], the one identity the boundary holds — so
//! [`App::export`] still knows nothing about it.
//!
//! **Read, never minted.** A document that has never been given an identity
//! exports nothing: `persist::export_ifc` refuses
//! [`DocumentId::NIL`](aurora::persist::DocumentId) and its sentence says to save
//! it, and the refusal crosses intact. Minting one here was the alternative and
//! it is wrong twice over — an export is a read (above), so an export that wrote
//! `head` would make `.ifc` the one format that changes the document; and the
//! mint would have to happen in a call with no entropy and no clock, which is
//! the whole reason `newDocument` takes both as arguments (`document`'s module
//! header). The chrome mints at `newDocument` and every loaded file carries one,
//! so the refusal is a boundary the app does not reach rather than a wall in
//! front of the user.

use wasm_bindgen::prelude::*;

use aurora::command::history::Snapshot;
use aurora::persist::{self, ExportError};

use super::app::{App, Aurora};
use super::js_error;
use super::mirrors::{LayerPolicy, PlanCoordinates};

impl App {
    /// Run one of `persist`'s writers over what is open (`F4b`, `F5b`).
    ///
    /// **The one place that decides which model an export is of**, and the
    /// reason the five entry points below share it rather than each naming
    /// `self.state`. Export-selected is the extension already on the roadmap
    /// (`2.3` owns selection): it changes *what is gathered*, so it arrives
    /// here as an argument beside `write` and the five exports keep their
    /// signatures. Five copies of `write(&self.state)` would make that a
    /// rewrite of each (**D12**).
    ///
    /// `impl FnOnce` rather than the `fn` pointer this took until `F5b`, which
    /// is what keeps a writer's **options** off this seam: `export_dxf` takes a
    /// [`DxfOptions`](aurora::persist::DxfOptions) its caller composed, so the
    /// closure carries them and "which model" stays the only question asked
    /// here. A second options-bearing format therefore adds nothing to this
    /// signature.
    ///
    /// `&self`, and that is load-bearing: an export must not touch the header,
    /// the revision or [`App::saved`]. Compare [`App::save`], which does all
    /// three.
    ///
    /// The refusal is [`ExportError`]'s own text, which names the element that
    /// could not be meshed — see the module header for why it is not a D29
    /// mirror.
    pub(super) fn export(
        &self,
        write: impl FnOnce(&Snapshot) -> Result<Vec<u8>, ExportError>,
    ) -> Result<Vec<u8>, String> {
        write(&self.state).map_err(|error| error.to_string())
    }
}

#[wasm_bindgen]
impl Aurora {
    /// The visible model as a glTF 2.0 binary (`.glb`).
    ///
    /// The richest of the three: it carries each element's name, its IFC class
    /// and its property sets, and it puts every object under a node whose
    /// translation restores the model coordinate — so vertex magnitudes stay
    /// small at site scale (invariant 3's argument, applied to somebody else's
    /// format).
    ///
    /// Throws a JavaScript `Error` carrying
    /// [`ExportError`](aurora::persist::ExportError)'s text, which names the
    /// element that could not be meshed. A refusal produces **no file**: the
    /// alternative is one that opens, looks complete, and is missing a wall.
    #[wasm_bindgen(js_name = exportGlb)]
    pub fn export_glb(&self) -> Result<Vec<u8>, JsValue> {
        self.inner
            .borrow()
            .export(persist::export_glb)
            .map_err(js_error)
    }

    /// The visible model as Wavefront OBJ, one `o` group per element.
    ///
    /// **Bytes, not a string**, so the chrome writes it through the same
    /// destination as the other two — see the module header. The text is UTF-8
    /// and full-precision decimal in model space, which is what makes it the
    /// format to reach for when the numbers matter more than the metadata.
    ///
    /// Throws as [`exportGlb`](Aurora::export_glb) does.
    #[wasm_bindgen(js_name = exportObj)]
    pub fn export_obj(&self) -> Result<Vec<u8>, JsValue> {
        self.inner
            .borrow()
            .export(|snapshot| persist::export_obj(snapshot).map(String::into_bytes))
            .map_err(js_error)
    }

    /// The visible model as binary STL: triangles and facet normals, nothing
    /// else.
    ///
    /// No names, no classes, no per-object structure — the format has nowhere
    /// to put them. It is here because it is what a mesher or a printer asks
    /// for, and the chrome should not be the thing that decides one of these
    /// three is unnecessary.
    ///
    /// Throws as [`exportGlb`](Aurora::export_glb) does.
    #[wasm_bindgen(js_name = exportStl)]
    pub fn export_stl(&self) -> Result<Vec<u8>, JsValue> {
        self.inner
            .borrow()
            .export(persist::export_stl)
            .map_err(js_error)
    }

    /// The visible model's **plan** as an ASCII DXF (`.dxf`) — the drafting
    /// tier's one format, and the only export here that is not a mesh (`F5b`).
    ///
    /// What it contains is `persist::export`'s to decide, as with the three
    /// above: the projection onto XY of every downward-facing face plus every
    /// drawn curve, in metres, on layers this export invents. There are no
    /// sections and no annotation, and neither is a gap this side can close.
    ///
    /// **Bytes, not a string**, for [`exportObj`](Aurora::export_obj)'s reason —
    /// one destination path in the chrome for every format.
    ///
    /// # The options are arguments, and that is the decision `F5b` had to make
    ///
    /// Both of them come from the caller. The alternative — taking
    /// [`DxfOptions::default`](aurora::persist::DxfOptions::default) here and
    /// exposing nothing — would put site coordinates out of the app's reach
    /// entirely, and PERSISTENCE.md §6 asks for that offset choice *at export*.
    /// It would also have to be unpicked the day an options dialog lands, which
    /// is precisely the breaking change **D12** says to design out: the chrome
    /// has no options dialog written yet, so `state.svelte.ts` passes the two
    /// values as constants, and a dialog replaces those constants without
    /// touching this signature.
    ///
    /// A *third* option — a plan elevation, a per-level file split — widens this
    /// argument list rather than adding a second entry point, which is the room
    /// [`DxfOptions`](aurora::persist::DxfOptions)'s own builder was written to
    /// leave. `default()` is the builder's starting point here, not a policy:
    /// every field the boundary knows about is set from an argument below it.
    ///
    /// Throws as [`exportGlb`](Aurora::export_glb) does, and two of its refusals
    /// are new: `NotGeoreferenced` when [`PlanCoordinates::Site`] is asked of a
    /// document with no georeference, and a tessellation refusal naming the
    /// element it could not draw. Both are conditions the user can act on, so
    /// the message crosses intact rather than as a category.
    #[wasm_bindgen(js_name = exportDxf)]
    pub fn export_dxf(
        &self,
        layers: LayerPolicy,
        coordinates: PlanCoordinates,
    ) -> Result<Vec<u8>, JsValue> {
        let options = persist::DxfOptions::default()
            .with_layers(layers.into())
            .with_coordinates(coordinates.into());
        self.inner
            .borrow()
            .export(|snapshot| {
                let sections: Vec<(&str, aurora::cplane::CPlane)> =
                    snapshot.document.sections().collect();
                persist::export_dxf(snapshot, &sections, &options).map(String::into_bytes)
            })
            .map_err(js_error)
    }

    /// The whole document as IFC4 Reference View (`.ifc`) — the BIM tier, and
    /// the richest thing this boundary can hand another tool (`F6b`).
    ///
    /// What it carries is `persist::export_ifc`'s to decide: the spatial
    /// structure (project, site, building, one storey per level), each element
    /// under its class's pinned IFC entity with its property sets, the
    /// georeference when the document has one, and exact f64 boundary geometry
    /// rather than a mesh. It is not a mesh export with more metadata — a
    /// consumer opens it as a building.
    ///
    /// **Bytes, not a string**, for [`exportObj`](Aurora::export_obj)'s reason:
    /// one destination path in the chrome for every format, whatever the
    /// encoding underneath.
    ///
    /// # The [`DocumentId`](aurora::persist::DocumentId) comes from [`App::head`]
    ///
    /// Not from an argument, and not minted here. Every GlobalId in the file is
    /// a function of the document's identity, so two exports of *this* document
    /// must derive the same ids — that is the whole point of a GlobalId, and it
    /// is what lets a consultant diff this drop against the last one instead of
    /// seeing every wall deleted and re-added. `head` is the identity the
    /// boundary already keeps across saves (§4.3.6), so it is the only honest
    /// source: a per-export random id would make two exports of one document
    /// look like two different buildings, and an id from the chrome would be a
    /// second place identity lives.
    ///
    /// A document that has no identity yet — `DocumentId::NIL`, which is what
    /// [`App::head`] starts at — is **refused**, with
    /// [`ExportError::NoDocumentIdentity`]'s own sentence telling the user to
    /// save it. See the module header for why this call does not mint one
    /// instead.
    ///
    /// Throws as [`exportGlb`](Aurora::export_glb) does, plus that refusal and
    /// one more of IFC's own: an element whose solid has a curved edge, which
    /// `IfcPolygonalFaceSet` cannot carry exactly and which the export declines
    /// to chord silently.
    #[wasm_bindgen(js_name = exportIfc)]
    pub fn export_ifc(&self, layers: LayerPolicy) -> Result<Vec<u8>, JsValue> {
        let app = self.inner.borrow();
        // Copied out before the closure, which borrows nothing of `app` itself:
        // `DocumentId` is `Copy`, so this is a read of the header and not a
        // second handle on it. The layer policy crosses as an argument exactly
        // as `exportDxf`'s two options do — the chrome passes a constant until
        // an options dialog replaces it, per this module's D12 seam.
        let document = app.head.document;
        let layers = persist::LayerPolicy::from(layers);
        app.export(|snapshot| {
            persist::export_ifc(snapshot, document, layers).map(String::into_bytes)
        })
        .map_err(js_error)
    }

    /// Whether the open document carries a georeference (`TOOL-210`).
    ///
    /// The one question the DXF options dialog cannot answer for itself:
    /// [`PlanCoordinates::Site`] exports through the georeference and refuses
    /// without one, so the dialog disables that option *with the reason* rather
    /// than letting the refusal arrive after the fact — the read exists so the
    /// refusal becomes unreachable, the way [`documentId`](Aurora::document_id)
    /// made `NoDocumentIdentity` unreachable. It rides the same paths
    /// (`SiteLocation`, an undo of one, a load), so the chrome re-reads it with
    /// every other document mirror rather than tracking it.
    #[wasm_bindgen(js_name = hasGeoreference)]
    pub fn has_georeference(&self) -> bool {
        self.inner.borrow().state.document.is_georeferenced()
    }
}
