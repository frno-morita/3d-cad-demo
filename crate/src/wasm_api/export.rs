//! Exporting the model: meshes, and the drafting plan.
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

use wasm_bindgen::prelude::*;

use crate::command::history::Snapshot;
use crate::persist::{self, ExportError};

use super::app::{App, Aurora};
use super::js_error;
use super::mirrors::{LayerPolicy, PlanCoordinates};

impl App {
    /// Run one of `persist`'s writers over what is open (`F4b`, `F5b`).
    ///
    /// **The one place that decides which model an export is of**, and the
    /// reason the four entry points below share it rather than each naming
    /// `self.state`. Export-selected is the extension already on the roadmap
    /// (`2.3` owns selection): it changes *what is gathered*, so it arrives
    /// here as an argument beside `write` and the four exports keep their
    /// signatures. Four copies of `write(&self.state)` would make that a
    /// rewrite of each (**D12**).
    ///
    /// `impl FnOnce` rather than the `fn` pointer this took until `F5b`, which
    /// is what keeps a writer's **options** off this seam: `export_dxf` takes a
    /// [`DxfOptions`](crate::persist::DxfOptions) its caller composed, so the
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
    /// [`ExportError`](crate::persist::ExportError)'s text, which names the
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
    /// [`DxfOptions::default`](crate::persist::DxfOptions::default) here and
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
    /// [`DxfOptions`](crate::persist::DxfOptions)'s own builder was written to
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
            .export(|snapshot| persist::export_dxf(snapshot, &options).map(String::into_bytes))
            .map_err(js_error)
    }
}
