//! The JavaScript-facing API.
//!
//! Exposes an `Aurora` handle rather than a fire-and-forget `start()`, so the UI
//! can drive the camera, resize the surface, and build geometry. Shared state
//! lives in an `Rc<RefCell<App>>` which the `requestAnimationFrame` closure and
//! every method both borrow.
//!
//! **Scalars crossing this boundary are `f64`.** A JavaScript `number` *is* an
//! f64, so the old `f32` parameters narrowed every coordinate on the way in and
//! bought nothing — TypeScript sees `number` either way, so widening them is
//! invisible to the chrome. Positions then reach the f64 camera and the f64
//! placement transform without a lossy hop. **There is no exception**, arrays
//! included: every coordinate array that crosses is a `Float64Array` —
//! [`ObjectSummary`]'s `extent` and a snap's `position` are the ones there are
//! today. The rule was written for `addExtrusion`'s inbound footprint, which
//! `2.13` retired along with the export: narrowing on the way *in* — before the
//! model-origin offset (invariant 3) that is the whole reason f32 is safe at
//! the GPU — hands the kernel coordinates already quantised coarser than the
//! `Tolerance` it then applies (`D30`). Nothing hands the boundary a coordinate
//! slice at all now; when something does again, it arrives as f64.
//!
//! # The surface is a directory, and each file is one domain (`TOOL-64`)
//!
//! It was a single 4,700-line file until `TOOL-64`, and the cost was not
//! reading it: it was **ownership**. Twenty of the board's twenty-six open rows
//! named `crate/src/wasm_api.rs` in their `files:` column, and the task graph
//! orders every pair of rows that share a file, so the whole frontier
//! serialised into one chain — about five claimable rows, then two. The export
//! surface already fell into domains that different rows edit for different
//! reasons, so the domains are files now and a row owns the one it edits:
//!
//! | Module | What it owns |
//! | --- | --- |
//! | `app` | `App` — the shared state — plus [`Aurora`], [`create`] and the `requestAnimationFrame` loop |
//! | `mirrors` | the D29 mirrors: a pure type's JS-facing twin, `From` both ways |
//! | `view` | camera, projection, standard views, wireframe, zoom extents |
//! | `draw` | everything that writes to the scene and the overlay, and every colour it writes |
//! | `commands` | the registry, the command line, undo/redo, and the commands the app performs |
//! | `pointer` | pointer events, snapping, drafting constraints, selection |
//! | `gumball` | the transform widget: hit test, drag, and the model edit a drag commits |
//! | `objects` | object handles, the private `add_solid` minting path and the seed scene |
//! | `document` | save, load, the dirty flag and the display unit |
//! | `export` | glTF, OBJ, STL and DXF |
//! | `cplane` | the construction-plane reads: the active frame and the named-frame list (`TOOL-121`) |
//! | `section_view` | which stored section the viewport is cut by, resolved into the renderer's clip plane (`TOOL-204`) |
//! | `perf` | the browser-side probe (`TOOL-134`): frame time, draw calls and upload counters, read on demand |
//!
//! **The split is code motion and nothing else.** No exported signature
//! changed, so the chrome cannot tell; `mod wasm_api` is still one
//! `#[cfg(target_arch = "wasm32")]` declaration in `lib.rs`, which is closed
//! (`SETUP-1`); and the whole directory is still the boundary invariant 1
//! names — `crate/tests/purity.rs` reads every file under it rather than one
//! file by name, so a module added here is scanned for `f32` in an exported
//! signature and for a test that would never compile, in the same edit that
//! lists it in `purity.rs`'s `BOUNDARY_MODULES`.
//!
//! Two rules for adding to it, both of which the split exists to keep true:
//!
//! * **A new export goes in the domain it belongs to**, not here. This file is
//!   the map, the re-export list and the shared refusal helper; a file that
//!   accumulates exports again rebuilds the chain the row undid.
//! * **State lives in `app`, behaviour lives in its domain.** The fields of
//!   `App` are `pub(super)` for exactly that reason: every module under
//!   `wasm_api` may read them, nothing outside may.

mod app;
mod commands;
mod cplane;
mod document;
mod draw;
mod export;
mod gumball;
mod mirrors;
mod objects;
mod perf;
mod pointer;
mod section_view;
mod view;

pub use app::{create, Aurora};
pub use cplane::{CPlaneKind, CPlaneSummary};
pub use mirrors::{
    Adopt, GumballHandle, LayerPolicy, PlanCoordinates, Projection, PromptKey, PromptMode,
    PromptState, SnapKind, StandardView,
};
pub use objects::{ObjectHandle, ObjectSummary};

use wasm_bindgen::prelude::*;

/// A refusal as JavaScript sees it: a thrown `Error`, never a bare string.
///
/// **An object rather than a string, and that is `D12` rather than taste**
/// (`F2`). A thrown `Error` already carries a stack for the console and reads
/// correctly in every `catch (e) { e.message }` the chrome writes, and it can
/// gain a field later — a machine-readable kind, once a row puts the classifier
/// in `persist` where it can be tested. A thrown string cannot become an object
/// without breaking every caller.
fn js_error(message: impl AsRef<str>) -> JsValue {
    js_sys::Error::new(message.as_ref()).into()
}

/// Write one field of any type onto a plain object under construction.
///
/// **One helper for the whole boundary, hoisted here by `TOOL-56`** — it was a
/// byte-for-byte copy in `objects.rs` and `pointer.rs`, because `TOOL-64` gave
/// each domain its own private one and `1.9` owned a single file when it needed
/// the second. Two things made the duplication awkward rather than merely
/// untidy: the name is not free to change (`crate/tests/purity.rs`'s
/// `PLAIN_OBJECT_WRITERS` is the literal list that gate scans for, so a writer
/// called anything else makes every key it sets read as declared-but-never-
/// written), and the third plain-object producer would have copied it again.
///
/// This file is where it belongs for the reason the module header gives: `mod`
/// holds the map, the re-export list and the shared refusal helper, and this is
/// the second of those helpers rather than a new export.
pub(super) fn set_value(object: &js_sys::Object, key: &str, value: &impl AsRef<JsValue>) {
    let set = js_sys::Reflect::set(object.as_ref(), &JsValue::from_str(key), value.as_ref());
    // Infallible on an extensible plain object the caller just created;
    // `Reflect::set` reports failure only for a frozen or exotic target. Checked
    // in dev builds rather than ignored, because the failure mode — a handle
    // missing a field — would reach the chrome as `undefined` and read as a
    // different object.
    debug_assert!(set.is_ok(), "setting `{key}` on a plain object cannot fail");
    let _ = set;
}
