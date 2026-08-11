//! Objects at the boundary: the handle one crosses as, what the document says
//! about each object, and the starter scene.
//!
//! # There is one way to make a solid, and it is the command pipeline (`2.13`)
//!
//! This module exports no creation call. It used to export three — `addBox`,
//! `addExtrusion` and `addPrism`, driven by dev cards in the object panel — and
//! they were a second way in: no prompts, no snaps, no `Class=`/`Level=`, so the
//! elements they minted were `ByCaller` generics beside the typed `Box` and
//! `ExtrudeCrv` tools' provenanced ones. Two ways to make a box, one of which
//! bypassed the machinery the other honours, is the shape of seam a later
//! inspector or parametric editor would have been built on. The private
//! [`Aurora::add_solid`] below stays — it is what the starter scene is built
//! from — and everything a *user* draws arrives through
//! `command::tools`.
//!
//! # An object id is an opaque handle, not a position (`2.1`, `2.1a`)
//!
//! [`Aurora::seed`] returns the ids of the objects it created, and each is a
//! generational handle: it keeps naming the same object after another object
//! is deleted, and it never comes back to life naming the object that reused its
//! slot. It used to be `scene.objects.len() - 1`, a `Vec` index, which the first
//! deletion would have silently re-pointed (invariant 7).
//!
//! **It crosses as [`ObjectHandle`], a plain `{index, generation}` object, and
//! not as a `number`** (`2.1a`). It was a number until then, and the reason it
//! could not stay one is arithmetic rather than taste: an `EntityId` is two
//! `u32`s and a JavaScript `number` is an f64, exact only to 2^53, so no total
//! lossless packing exists. The packing that shipped with `2.1` spent all 53
//! bits and refused above them — and `add_solid` reported that refusal to the
//! user as a failed creation, so a perfectly good shape could come back as
//! "degenerate input". Carrying the two fields instead of an encoding of them
//! makes the boundary total: every handle an arena can issue crosses, at every
//! generation.
//!
//! Nothing in the chrome may do arithmetic on either field, index with it, or
//! assume it counts up: `objectCount` is the count, and this is identity.
//!
//! # Every shape here is a B-rep solid (`GATE`)
//!
//! The starter scene's three shapes each build one profile and hand it to
//! [`kernel::ops::extrude`](crate::kernel::ops::extrude), then
//! [`validate_solid`], then [`TessCache`]. Nothing in this file builds triangles.
//! That path — footprint -> `Solid` -> validator -> `MeshData` -> vertex buffer —
//! *is* the Phase 0 verification gate: the same three shapes as before, drawn from
//! the kernel instead of from `geometry::extrude`'s f32 mesh builders.
//!
//! Three things follow, and each is a decision rather than an accident:
//!
//! * **A solid carries absolute model coordinates and its placement is the
//!   identity.** The profile is built where the shape belongs, so there is no
//!   local frame to place. `Element::placement` (`0.6`) is where instancing will
//!   live; until an element owns a solid, inventing a placement here would mean
//!   choosing a local origin for every primitive and re-deriving it at every
//!   edit. **A gumball drag keeps this true rather than breaking it** (`4.3`):
//!   it moves the solid's own coordinates through
//!   [`kernel::ops::transform`](crate::kernel::ops::transform) when the pointer
//!   is released, and the placement it used to preview the gesture goes back to
//!   the identity.
//! * **The material colour moved from the vertices to the object.** `tess.rs`
//!   emits white vertices because `mesh.wgsl` multiplies the two, so
//!   [`DEFAULT_COLOR`] is now an `ObjectData` colour. Same pixels, one owner.
//! * **A solid that does not validate is not drawn.** `validate_solid` reporting
//!   a defect means the kernel disagrees with itself about the shape; rendering it
//!   anyway would turn the gate into decoration. The rejected solid does stay in
//!   the `Topology` — there is no solid-level deletion, and a generational arena
//!   cannot roll back — so it is an orphan nothing references.
//!
//! # The starter scene is content, and content is not the chrome's (`D44`)
//!
//! [`Aurora::seed`] builds the first-load scene from
//! [`crate::geometry::seed`] — plain f64 data in a pure module, so the host gate
//! reads the same constants this exports. Nothing new crosses the boundary for
//! it: `seed()` turns each constant into a footprint ring, hands it to
//! [`Aurora::add_solid`], and returns the ids that come back.
//!
//! Since `F2` it is also what a **new document** contains — see
//! [`Aurora::new_document`], which calls it. That is what makes the scene
//! conditional: a boot that restores a document never starts a new one, so it
//! never seeds.

use glam::DVec3;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use crate::command::history::Snapshot;
use crate::command::tools::mint::mint_extrusion;
use crate::command::tools::{ElementOptions, Workspace};
use crate::geometry::seed;
use crate::kernel::tess::{solid_bounds, RenderOrigin, TessCache};
use crate::model::{Element, ElementId};
use crate::scene::ObjectId;

use super::app::{App, Aurora, DocumentSolid};

// ---------------------------------------------------------------------------
// The object handle: a mirror, and a plain object rather than a class (`2.1a`)
//
// A mirror for D29's reason — `ObjectId` lives in `geometry/objects.rs`, which
// invariant 1 forbids from naming `wasm_bindgen` — but not the same *shape* of
// mirror as `Projection` and `StandardView` above. Those are C-like enums, which
// `wasm-bindgen` exports as plain numbers. A two-field handle has two ways
// across, and the choice between them is recorded here because they are not
// equivalent:
//
// * **A `#[wasm_bindgen] pub struct`** would be a **class**: a pointer into the
//   linear memory of the wasm module, with a `free()` and a finalizer. It is
//   also *moved* when passed back by value, which neuters the JS wrapper — so
//   the obvious future call, `hide(handle)`, would consume the caller's copy.
// * **A plain object** is a value the JS garbage collector owns outright.
//
// The plain object wins on the call sites that exist. Every handle this file
// produces goes straight into `state.svelte.ts`'s reactive `objects` list and
// lives as long as the list does, and `seed()` hands over three of them before
// the user has done anything at all — three pointer wrappers, three `free()`s
// owed, at first load. A plain object owes nothing. It also **parses**, which a
// class does not: the chrome can build `{index: 3, generation: 1}` itself, so
// the type is usable as an *argument* the moment something wants one, which is
// the room `D12` asks to be left for `2.3`'s `Hide`/`Show` and for `Delete`.
//
// The cost, stated because it is real: a plain object compares by identity in
// JavaScript, so two handles naming one object are `!==` and a `Set` of them
// de-duplicates nothing. A class has exactly the same problem, so this is not a
// difference between the options — but it is a trap either way, and the answer
// is a canonical string key, which `state.svelte.ts` provides as `objectKey`.
// ---------------------------------------------------------------------------

/// The TypeScript the chrome sees for [`ObjectHandle`].
///
/// Written out because the type below is an *imported* one: `wasm-bindgen`
/// generates a definition for a class it owns, and nothing at all for a shape it
/// merely names. That is the trade the plain object makes — the declaration is
/// here rather than derived, so it is asserted against in `state.svelte.ts` by
/// being the type the chrome's own signatures are written in.
#[wasm_bindgen(typescript_custom_section)]
const OBJECT_HANDLE_TS: &str = r#"
/**
 * A handle to one object in the scene: a plain value, with no `free()` and
 * nothing to keep alive.
 *
 * **Opaque.** `index` is an arena slot and `generation` is how many times that
 * slot has been reused. Neither counts objects, neither is a draw order, and
 * arithmetic on either is meaningless — `objectCount()` is the count. Two
 * handles name the same object exactly when *both* fields match; `===` compares
 * object identity and will say no to two handles for one object, so compare the
 * fields or a string built from them.
 */
export interface ObjectHandle {
    readonly index: number;
    readonly generation: number;
}
"#;

/// The TypeScript the chrome sees for [`ObjectSummary`].
///
/// Written out for [`OBJECT_HANDLE_TS`]'s reason, and pinned the same way: every
/// field named here must be one this file actually writes, which
/// `crate/tests/purity.rs` checks in both directions — a hand-written interface
/// and a hand-written builder are two copies of one shape, and a typo in either
/// reaches the chrome as `undefined`.
#[wasm_bindgen(typescript_custom_section)]
const OBJECT_SUMMARY_TS: &str = r#"
/**
 * One object on screen, as the object panel lists it: a plain value, with no
 * `free()` and nothing to keep alive.
 *
 * **The document is what produces this**, not the calls that created the
 * objects — a solid drawn by a typed command, one the starter scene built, and
 * one that arrived in a loaded file are all here on the same terms.
 */
export interface ObjectSummary {
    /** Which object this is. Opaque — see `ObjectHandle`. */
    readonly id: ObjectHandle;
    /**
     * What the model calls it: an element's name, that element's IFC class, or
     * the label a primitive was created with. Presentation is the chrome's, but
     * the words are the model's.
     */
    readonly label: string;
    /**
     * The name the *user* gave this element, or `null` when nobody has named
     * it — in which case `label` is the class's own word for it.
     *
     * Both fields, not one, and the difference is what a rename field starts
     * from (`2.8`): pre-filling it with `label` would turn Enter on an unnamed
     * element into a rename to its class name. That reads as doing nothing and
     * is not nothing — the element stops following its class from then on, and
     * a reclassification, a schedule and an IFC export all disagree with the
     * panel afterwards.
     *
     * Spelled `elementName` rather than `name` for a reason outside this
     * interface: `crate/tests/purity.rs` proves its own drift check by renaming
     * a real field to `name` and requiring the check to notice, so a boundary
     * field actually called `name` makes that proof vacuous. The longer
     * spelling is also the truer one here — it is the *element's* name, where
     * `label` is the row's words.
     */
    readonly elementName: string | null;
    /**
     * Whether the model shows this element.
     *
     * `false` is a hidden object, and it is still listed: the panel is the only
     * place a hidden object can be reached at all — the pick walks what is
     * drawn — so dropping it from the list would make `Hide` a one-way door.
     * It is not *selectable*, though: clicking its row clears the selection,
     * which is why this crosses rather than being left for the chrome to
     * infer. A row that looks live and answers a click by deselecting reads as
     * a broken click.
     */
    readonly visible: boolean;
    /**
     * The colour the user pinned on this element, or `null` when nobody has
     * pinned one (`2.11`).
     *
     * Four bytes, non-premultiplied **RGBA** in that order: sRGB-encoded
     * components and a linear alpha — `Element::color_override`'s own encoding,
     * crossing unchanged rather than as a CSS string, so no side of the
     * boundary parses a colour back out of presentation.
     *
     * **An override, not the colour this object is drawn in.** `null` means the
     * consumer resolves whatever it would have resolved anyway (today a default
     * grey), and it is emphatically not "white": the two must stay
     * distinguishable, because only a pinned colour survives a change of
     * default. A swatch that reads this to show what is set must therefore
     * offer "no override" as a state of its own, which is what makes clearing
     * reachable.
     */
    readonly color: Uint8Array | null;
    /**
     * The model-space bounding box's size in metres, `[x, y, z]`, or all zeros
     * for a solid with no finite bounds.
     *
     * Numbers rather than a formatted string: how many decimals to show, and in
     * what unit, is the chrome's business and changes with the document's
     * display unit.
     */
    readonly extent: Float64Array;
}
"#;

/// The TypeScript the chrome sees for [`ImportSummary`] (`F7a`).
///
/// Written out for [`OBJECT_HANDLE_TS`]'s reason and pinned the same way.
///
/// **Counts and names cross; the sentence is the chrome's** — the same split
/// [`ObjectSummary`] makes for `extent`. What an import is *worth saying* about
/// depends on where it is said (a toolbar line, a log, a dialog nobody has
/// written yet) and on the document's own words, while what happened is a fact
/// about the file: how much linework arrived, what the file also held, and
/// which unit it was read in. A pre-formatted sentence would put presentation
/// in a `#[cfg(target_arch = "wasm32")]` module, where **D40** guarantees no
/// test of it is ever compiled.
#[wasm_bindgen(typescript_custom_section)]
const IMPORT_SUMMARY_TS: &str = r#"
/**
 * What one import brought in, and what it did not: the record the chrome
 * reports so an import is never silently partial.
 */
export interface ImportSummary {
    /** How many curves the document gained. */
    readonly curves: number;
    /**
     * How much importable linework was refused because this build cannot
     * represent it — an arc no chord count within budget can honour, a chain
     * that is geometrically nothing.
     *
     * Distinct from `skipped`: that is what the *parser* did not carry across,
     * this is what arrived and could not become a curve.
     */
    readonly refused: number;
    /**
     * The drawing unit the file declared, spelled out (`"millimetres"`), or
     * `null` when it declared none — in which case one drawing unit was read
     * as one metre, which is a thing to say out loud rather than leave the
     * user to find with a tape measure.
     */
    readonly unit: string | null;
    /** What the file carried that is not importable linework, by kind. */
    readonly skipped: readonly ImportSkip[];
}

/** One kind of entity the file held and the import did not bring in. */
export interface ImportSkip {
    /** What the file called it: the DXF entity name. */
    readonly kind: string;
    /** How many of them there were. */
    readonly count: number;
}
"#;

#[wasm_bindgen]
extern "C" {
    /// An [`ObjectId`] as JavaScript sees it: `{index, generation}`.
    ///
    /// The boundary form only. `ObjectId` stays plain Rust in
    /// `geometry/objects.rs` and is what every module inside the crate passes
    /// around; this exists so the pair can cross without being encoded into one
    /// number, which is impossible to do losslessly (see the module header).
    #[wasm_bindgen(typescript_type = "ObjectHandle")]
    pub type ObjectHandle;

    /// One row of the object panel: `{id, label, extent}`.
    ///
    /// A plain object for [`ObjectHandle`]'s reason — the chrome parks these in
    /// a reactive list, and a class would owe a `free()` per row per refresh.
    #[wasm_bindgen(typescript_type = "ObjectSummary")]
    pub type ObjectSummary;

    /// What one import brought in: `{curves, refused, unit, skipped}` (`F7a`).
    ///
    /// A plain object for [`ObjectHandle`]'s reason, one step stronger: this one
    /// is read once and dropped, so a class would owe a `free()` for a value
    /// that lives for a single statement.
    #[wasm_bindgen(typescript_type = "ImportSummary")]
    pub type ImportSummary;
}

impl From<ObjectId> for ObjectHandle {
    fn from(id: ObjectId) -> Self {
        let object = js_sys::Object::new();
        set_u32(&object, "index", id.index());
        set_u32(&object, "generation", id.generation());
        object.unchecked_into()
    }
}

impl ObjectSummary {
    /// Build one row. Not a `From`, because it composes values that have no
    /// reason to be a tuple anywhere else in the crate.
    fn new(
        object: ObjectId,
        label: &str,
        name: Option<&str>,
        visible: bool,
        color: Option<[u8; 4]>,
        extent: DVec3,
    ) -> Self {
        let summary = js_sys::Object::new();
        set_value(&summary, "id", &ObjectHandle::from(object));
        set_value(&summary, "label", &JsValue::from_str(label));
        match name {
            Some(name) => set_value(&summary, "elementName", &JsValue::from_str(name)),
            // Written as `null` rather than left absent, for the reason
            // [`ImportSummary::new`] writes its own: "nobody has named this" is
            // an answer, and a missing key reads as one only until something
            // iterates the object.
            None => set_value(&summary, "elementName", &JsValue::NULL),
        }
        set_value(&summary, "visible", &JsValue::from_bool(visible));
        match color {
            // The bytes as the element stores them (`2.11`). A `Uint8Array`
            // for `extent`'s reason one type over: the model's own encoding
            // crosses, and how it is *shown* — a swatch, a hex field, a
            // schedule column — is the chrome's to decide.
            Some(bytes) => set_value(&summary, "color", &js_sys::Uint8Array::from(&bytes[..])),
            // `null` for `elementName`'s reason, and one stronger: the absence
            // of an override is a value the panel renders differently from
            // every colour, so it cannot be a missing key the chrome reads as
            // `undefined` and shrugs at.
            None => set_value(&summary, "color", &JsValue::NULL),
        }
        set_value(
            &summary,
            "extent",
            &js_sys::Float64Array::from(&extent.to_array()[..]),
        );
        summary.unchecked_into()
    }
}

impl ImportSummary {
    /// Build the record of one import (`F7a`).
    ///
    /// `skipped` is `(kind, count)` in the order the file first showed each
    /// kind, which is the parser's own order and is not re-sorted here: "the
    /// order they appear in the file" is a fact about the file, and a
    /// presentation order is the chrome's to impose.
    ///
    /// Counts saturate at `u32::MAX` rather than wrapping. A drawing with four
    /// billion entities is unreachable, and a wrapped count would report a
    /// small number for a huge import — the one direction of error that reads
    /// as success.
    pub(super) fn new(
        curves: usize,
        refused: usize,
        unit: Option<&str>,
        skips: &[(&str, usize)],
    ) -> Self {
        let summary = js_sys::Object::new();
        set_u32(&summary, "curves", saturating_u32(curves));
        set_u32(&summary, "refused", saturating_u32(refused));
        match unit {
            Some(unit) => set_value(&summary, "unit", &JsValue::from_str(unit)),
            // Written as `null` rather than left absent: "the file declared no
            // unit" is an answer the chrome reports out loud, and a missing key
            // and a key holding `null` read identically at the call site only
            // until someone iterates the object.
            None => set_value(&summary, "unit", &JsValue::NULL),
        }
        let skipped = js_sys::Array::new();
        for (kind, count) in skips {
            let skip = js_sys::Object::new();
            set_value(&skip, "kind", &JsValue::from_str(kind));
            set_u32(&skip, "count", saturating_u32(*count));
            skipped.push(skip.as_ref());
        }
        set_value(&summary, "skipped", &skipped);
        summary.unchecked_into()
    }
}

/// A count as the `u32` [`set_u32`] carries, saturating rather than wrapping.
fn saturating_u32(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// Write one `u32` field onto a plain object under construction.
///
/// `f64::from` is exact and always will be: a `u32` is 32 bits and a JavaScript
/// `number` carries 53 of them. That headroom is the whole reason two fields
/// cross where one 64-bit number could not.
fn set_u32(object: &js_sys::Object, key: &str, value: u32) {
    set_value(object, key, &JsValue::from_f64(f64::from(value)));
}

/// Read one `u32` field back off a plain object, refusing anything that is not
/// exactly a `u32`: missing, non-numeric, `NaN`, negative, fractional, or out
/// of range.
///
/// The reading mirror of [`set_u32`], for the *argument* direction of
/// [`ObjectHandle`]. Refusal is `None` rather than a clamp because a mangled
/// handle must resolve to nothing, never to whatever object a rounded or
/// wrapped index happens to name.
fn get_u32(object: &JsValue, key: &str) -> Option<u32> {
    let value = js_sys::Reflect::get(object, &JsValue::from_str(key)).ok()?;
    let number = value.as_f64()?;
    let exact = number.trunc() == number && (0.0..=f64::from(u32::MAX)).contains(&number);
    exact.then_some(number as u32)
}

/// The two fields of an [`ObjectHandle`], or `None` if either is malformed.
///
/// Malformed includes a handle-shaped object from the wrong place: this is the
/// one spot the chrome's `{index, generation}` values re-enter Rust, so the
/// checks live here and every consumer downstream sees only a real pair.
pub(super) fn handle_parts(handle: &ObjectHandle) -> Option<(u32, u32)> {
    let handle: &JsValue = handle.as_ref();
    Some((get_u32(handle, "index")?, get_u32(handle, "generation")?))
}

/// Write one field of any type onto a plain object under construction.
fn set_value(object: &js_sys::Object, key: &str, value: &impl AsRef<JsValue>) {
    let set = js_sys::Reflect::set(object.as_ref(), &JsValue::from_str(key), value.as_ref());
    // Infallible on an extensible plain object the caller just created;
    // `Reflect::set` reports failure only for a frozen or exotic target. Checked
    // in dev builds rather than ignored, because the failure mode — a handle
    // missing a field — would reach the chrome as `undefined` and read as a
    // different object.
    debug_assert!(set.is_ok(), "setting `{key}` on a plain object cannot fail");
    let _ = set;
}

impl App {
    /// Every object on screen, as the chrome's panel lists them.
    ///
    /// **The document is the source, not the `add_*` return values** — the
    /// defect `3.7` measured and left for this row. The chrome used to append an
    /// entry per call to the three creation exports `2.13` has since retired,
    /// so a solid that
    /// arrived any other way was invisible to the panel: a `Box` typed into the
    /// command line drew a wall the list did not have, `objectCount()` and the
    /// list disagreed, and the Clear button stayed disabled beside a viewport
    /// with geometry in it. A load would have made a third way in.
    ///
    /// Only entries that have an [`ObjectId`] — an entry between its push and
    /// its first tessellation is not on screen, and listing it would be the same
    /// disagreement in the other direction.
    ///
    /// The label is read from the live [`Element`](crate::model::Element) rather
    /// than from [`DocumentSolid::label`], which retires the last read of that
    /// cache for a document-held solid: `Element::name` is the label's one
    /// source of truth (`F0a`), and its class is what names an unnamed one.
    pub(super) fn object_summaries(&self) -> Vec<ObjectSummary> {
        self.solids
            .iter()
            .filter_map(|entry| {
                let object = entry.object?;
                let extent = solid_bounds(&self.state.topology, entry.solid)
                    .map_or(DVec3::ZERO, |(min, max)| max - min);
                // The live element answers four of the five fields (`2.8`
                // widened it from one, `2.11` again): the label, the name a
                // rename field edits, whether the row is a hidden object's,
                // and the colour a swatch shows as set.
                let element = self.state.document.element(entry.element);
                Some(ObjectSummary::new(
                    object,
                    &self.label_of(entry),
                    element.and_then(Element::name),
                    // A handle the document cannot resolve is the defect
                    // `DocumentSolid::display` logs and draws *shown*; the row
                    // says the same thing rather than inventing a second
                    // answer for the same disagreement.
                    element.is_none_or(Element::visible),
                    // `None` for that same dead handle, which is what the row
                    // is drawn in anyway: `DocumentSolid::display` falls back
                    // to the seed colour, and no *override* is what the
                    // document holds either way.
                    element.and_then(Element::color_override),
                    extent,
                ))
            })
            .collect()
    }

    /// The element one `{index, generation}` pair names, or `None` when the
    /// pair names no live entry.
    ///
    /// [`App::select_by_handle`]'s resolution — a search of the live entries,
    /// for the reason stated there — **without its drawn filter**, and that
    /// difference is the decision this function records. Selecting a hidden
    /// object is refused because everything downstream of a selection assumes
    /// the object is on screen (`App::hide_selection` says so). Editing one is
    /// not: the panel row is the only handle a hidden object still has, and
    /// hiding is not locking. A rename that silently did nothing on exactly the
    /// rows the user cannot see would be indistinguishable from a broken field.
    pub(super) fn element_by_handle(&self, index: u32, generation: u32) -> Option<ElementId> {
        self.solids
            .iter()
            .find(|entry| {
                entry.object.is_some_and(|object| {
                    object.index() == index && object.generation() == generation
                })
            })
            .map(|entry| entry.element)
    }

    /// What the document calls one solid: its element's name, or that element's
    /// IFC class when it has none.
    pub(super) fn label_of(&self, entry: &DocumentSolid) -> String {
        match self.state.document.element(entry.element) {
            Some(element) => element
                .name()
                .unwrap_or_else(|| element.class().ifc_type())
                .to_owned(),
            // The same disagreement `DocumentSolid::display` logs: the adoption
            // scan re-seats this handle, so a dead one is a defect here. The
            // cached label is a true thing to show meanwhile.
            None => entry.label.clone(),
        }
    }
}

// ---------------------------------------------------------------------------
// The starter scene's footprints (`2.13`)
//
// Free functions, and private, because they are geometry for exactly one
// caller: [`Aurora::seed`]. They are what is left of `addBox`/`addPrism`/
// `addExtrusion` once the *exports* are gone — the ring each of those built
// before handing it to `add_solid` — and keeping them here rather than in
// `geometry::seed` keeps that module what it is: plain f64 constants a pure
// host gate reads, with no opinion about how a ring is wound.
//
// Nothing else may call these. A shape a user asks for is minted by
// `command::tools`, which resolves its class, its level and its provenance
// first; a second ring builder feeding `add_solid` from anywhere else would be
// the bypass `2.13` removed, rebuilt.
// ---------------------------------------------------------------------------

/// The footprint of a box, centred on `(x, y)` at `z`.
///
/// Centred — where the f32 mesh builder's "centred on the local origin, then
/// translated" put it, so the box occupies the space it always did. Nothing
/// narrows: the profile is f64 because the kernel is (invariant 2).
fn box_ring(x: f64, y: f64, z: f64, width: f64, depth: f64) -> [DVec3; 4] {
    let (hx, hy) = (width * 0.5, depth * 0.5);
    [
        DVec3::new(x - hx, y - hy, z),
        DVec3::new(x + hx, y - hy, z),
        DVec3::new(x + hx, y + hy, z),
        DVec3::new(x - hx, y + hy, z),
    ]
}

/// The footprint of a regular `sides`-gon of radius `radius`, centred on
/// `(x, y)` at `z`.
///
/// Still an N-gon of straight edges, as the f32 builder drew it, so the
/// silhouette is unchanged. D9 wants a *cylinder* here eventually — an exact
/// `Arc` profile, which retires the 1% volume tolerance the mesh builder's test
/// carries — but `extrude` reserves curved profile edges rather than chording
/// them (`0.4b`), so that belongs to the task that adds a cylindrical surface,
/// not to this gate.
fn prism_ring(x: f64, y: f64, z: f64, radius: f64, sides: u32) -> Vec<DVec3> {
    (0..sides)
        .map(|i| {
            let angle = (f64::from(i) / f64::from(sides)) * std::f64::consts::TAU;
            DVec3::new(x + radius * angle.cos(), y + radius * angle.sin(), z)
        })
        .collect()
}

/// A flat `[x0, y0, x1, y1, ...]` list of XY points as a ring at `z`.
///
/// The seed's plan shapes are stored flat (`crate::geometry::seed::L_PLAN`), so
/// this is the one place that pairing happens. Winding does not matter:
/// `extrude` normalises it, so a clockwise footprint still yields outward
/// normals.
fn flat_ring(points: &[f64], z: f64) -> Vec<DVec3> {
    points
        .chunks_exact(2)
        .map(|pair| DVec3::new(pair[0], pair[1], z))
        .collect()
}

#[wasm_bindgen]
impl Aurora {
    /// Build the starter scene, so the viewport is not empty on first load.
    ///
    /// The shapes are [`crate::geometry::seed`]'s, in that module's order, each
    /// turned into a footprint ring above and swept by [`Aurora::add_solid`] —
    /// the same minting path a drawing tool takes. Returns the new objects'
    /// ids, which is all that crosses.
    ///
    /// Since `F4c` each shape lands as a typed document **element**, so the
    /// scene a new document opens with exports, saves and reloads like drawn
    /// geometry — a fresh tab that exported an 84-byte STL while its panel
    /// listed three objects was the measured defect that retired.
    ///
    /// **The normal route in is [`Aurora::new_document`]**, which calls this:
    /// the starter scene is what a *new document* holds, not what every boot
    /// shows (`F2`). It stays exported because the scene is a boundary
    /// operation of its own and withdrawing an accepted call is the breaking
    /// direction (`D12`) — a caller that wants the shapes without minting a
    /// document identity can still ask for them.
    ///
    /// **The returned ids are a prefix of the seed's own order**, so a caller
    /// may name them positionally. A seed shape is fixed, validated data — the
    /// host gate extrudes and validates all three — so a failure here is a
    /// kernel disagreement rather than bad input, and it stops the scene at the
    /// shape that failed instead of leaving a gap the caller cannot see. The
    /// reason is logged by [`Aurora::add_solid`], which is what refused.
    pub fn seed(&self) -> Vec<ObjectHandle> {
        let mut ids = Vec::with_capacity(3);
        // The heuristic classifies each shape, exactly as it does for a solid
        // a tool mints: the starter scene is content, and content that arrived
        // pre-classified by the boundary would be content only this call can
        // make.
        let options = ElementOptions::default();

        let plan = flat_ring(&seed::L_PLAN, seed::L_PLAN_BASE_Z);
        let Some(id) = self.add_solid("extrusion", &plan, seed::L_PLAN_HEIGHT, &options) else {
            return ids;
        };
        ids.push(id);

        let (x, y, z, width, depth, height) = seed::BOX;
        let ring = box_ring(x, y, z, width, depth);
        let Some(id) = self.add_solid("box", &ring, height, &options) else {
            return ids;
        };
        ids.push(id);

        let (x, y, z, radius, sides, height) = seed::PRISM;
        let ring = prism_ring(x, y, z, radius, sides);
        let Some(id) = self.add_solid("prism", &ring, height, &options) else {
            return ids;
        };
        ids.push(id);

        ids
    }

    /// Empty the scene: every drawn solid, and the model behind it.
    ///
    /// **The whole [`Snapshot`] goes, document included, and `3.7` is the row
    /// that had to decide that** — the note here used to say the `Document` was
    /// deliberately untouched because nothing put an `Element` in it yet, and
    /// named the element-minting row as the one to settle it. That row has
    /// landed, and once elements exist the old behaviour is not conservative but
    /// wrong: [`App::adopt_document_solids`] draws what the document references,
    /// so a clear that left the elements standing would put every shape back on
    /// screen at the next completed command. A button whose effect the next
    /// command silently reverses is worse than either honest answer.
    ///
    /// A fresh [`Topology`](crate::kernel::topo::Topology) reissues
    /// `SolidId(0, 0)`, so the [`TessCache`] goes
    /// with it: a cache fed from two topologies silently serves the first one's
    /// mesh for the second one's solid — which `0.5b` found with a test, not by
    /// reading.
    ///
    /// **Not undoable, not recorded, and since `1.5` not undoable *past*
    /// either — and that is now a decision, not a pending one.** `1.2` takes a
    /// record per completed *command*, and this is not one. Since `F4c`
    /// everything a clear discards is document-held, so an undo across it
    /// *would* genuinely reconstruct the scene — and `2.5`, the row the
    /// decision was deferred to, chose to keep the ring rebased
    /// ([`App::rebase_history`]) anyway: the button's label promises a reset,
    /// and the undoable removal is the `Delete` command it registered
    /// ([`App::delete_selection`]). Nothing before a clear is reachable, which
    /// is what "not undoable" was always meant to say.
    ///
    /// [`App::features`] is deliberately *not* reset: it is one issuer per
    /// session, so two solids never share a `PersistentName` derivation across a
    /// clear.
    #[wasm_bindgen(js_name = clearObjects)]
    pub fn clear_objects(&self) {
        let mut app = self.inner.borrow_mut();
        app.scene.clear();
        app.solids.clear();
        app.state = Snapshot::default();
        app.meshes = TessCache::new(RenderOrigin::ZERO);
        // The pointer may have been snapped to geometry that no longer exists.
        // Dropped rather than recomputed: this call has no pointer position, and
        // the next move re-acquires.
        app.preview = None;
        // Nothing is left to be selected. A stale selection is already harmless
        // — a generational handle resolves to nothing after its object is gone —
        // but a live *drag* would keep measuring against a widget the frame no
        // longer draws, so both go here rather than being left to expire.
        app.select(None);
        // Last, so the floor of the ring is the state this call leaves, not the
        // one it found.
        app.rebase_history();
    }

    #[wasm_bindgen(js_name = objectCount)]
    pub fn object_count(&self) -> usize {
        self.inner.borrow().scene.object_count()
    }

    /// Every object on screen, in creation order.
    ///
    /// **What the object panel is built from** (`F2`, closing the seam `3.7`
    /// measured). The list is derived from the document each time it is asked
    /// for, so it covers every way a solid can arrive — the `add_*` boundary, a
    /// typed or clicked drawing command, an undo that brought one back, and a
    /// loaded file — rather than only the three calls that return a handle.
    ///
    /// A pull, like every other read here (**D1**): the caller asks after doing
    /// something that could have changed the model. Cheap enough to do exactly
    /// that — one pass over the drawn solids, no tessellation — and deliberately
    /// not something to call per frame.
    #[wasm_bindgen(js_name = listObjects)]
    pub fn list_objects(&self) -> Vec<ObjectSummary> {
        self.inner.borrow().object_summaries()
    }

    /// Name the element a panel row names, or clear its name (`2.8`).
    ///
    /// **The producer `Element::name` never had.** That field has been the
    /// label's one source of truth since `F0a` — [`App::label_of`] reads it,
    /// the glTF export writes it, the IFC export names elements with it — and
    /// until this call nothing in the app could set one, so only the class
    /// labels (`Wall`, `Slab`) could ever leave the building.
    ///
    /// **Empty clears.** A name is trimmed here and an empty result is
    /// [`None`], which puts the class label back. The trim is the boundary's
    /// and the model is untouched by it — [`Element::set_name`] stores what it
    /// is given verbatim, and would faithfully keep a name of three spaces: a
    /// row that renders blank, cannot be told from a bug, and is not typeable
    /// again to undo. Clearing has to be *reachable*, and an emptied field is
    /// the only gesture that means it.
    ///
    /// **The answer is whether the document changed**, and it is not
    /// decoration: `true` means an undo record was taken and the chrome should
    /// re-read what a model edit alters (`gumballDragEnd`'s contract, and
    /// `Element::set_visible`'s bool one layer down). Re-affirming the name an
    /// element already has changes nothing, records nothing and dirties
    /// nothing — the gate `App::apply_display_unit` states, for the same
    /// reason: a Ctrl+Z that visibly does nothing is a bug the user cannot
    /// diagnose.
    ///
    /// A handle that is malformed, or that names no live entry, is `false` with
    /// the reason logged. That is ordinary rather than a defect: the row the
    /// chrome is holding can be one an undo, a delete or a load has retired
    /// since it was drawn.
    ///
    /// **Room this leaves** (`D12`): the shape is *address an element by its
    /// object handle, then set one document fact*, which is what a property
    /// panel needs for every other field — a `PropertySet` edit arrives as a
    /// sibling call, not as a second addressing scheme. Nothing here is keyed
    /// on the name: identity stays [`ElementId`] (invariant 7), so two elements
    /// may share a name and neither becomes unreachable.
    #[wasm_bindgen(js_name = setObjectName)]
    pub fn set_object_name(&self, id: ObjectHandle, name: &str) -> bool {
        let Some((index, generation)) = handle_parts(&id) else {
            log::warn!("aurora: setObjectName was passed something that is not an object handle");
            return false;
        };
        let mut borrow = self.inner.borrow_mut();
        let app = &mut *borrow;
        let Some(element) = app.element_by_handle(index, generation) else {
            log::warn!("aurora: setObjectName names no live object; nothing renamed");
            return false;
        };

        let trimmed = name.trim();
        let name = (!trimmed.is_empty()).then(|| trimmed.to_owned());
        let changed = app
            .state
            .document
            .element_mut(element)
            .is_some_and(|element| {
                let changed = element.name() != name.as_deref();
                if changed {
                    element.set_name(name);
                }
                changed
            });
        if changed {
            // After the change, which is `History::push`'s contract, and the
            // primitive rather than a tool because this edit comes from a panel
            // (`F4c`'s pattern, `Delete`'s and `Units`' precedent).
            app.history.push(&app.state);
        }
        // No adoption scan and no re-tessellation, deliberately: a name is not
        // a display channel. `DocumentSolid::label` is a cache read only when
        // the element handle is dead — the state `DocumentSolid::display` calls
        // a defect — and every live reader (`App::label_of`, both exports) goes
        // to the element, so there is nothing on screen to re-derive but the
        // panel's own pull.
        changed
    }

    /// Pin a colour on the element a panel row names, or clear the one it has
    /// (`2.11`).
    ///
    /// **The producer [`Element::color_override`] never had.** Every reader
    /// shipped first: the viewport resolves it into `ObjectData` through
    /// `DisplayMirror::from_element`, `F4a` carries it to glTF, `F6c` to IFC,
    /// DXF reads it, `F1` round-trips it — and until this call nothing in the
    /// app could set one, so the whole chain was reachable by no user. That is
    /// the repo's recurring shipped-but-unreachable shape one level up:
    /// reachable by no *write* path.
    ///
    /// # What crosses
    ///
    /// Four bytes — non-premultiplied RGBA, sRGB components and a linear alpha,
    /// [`Element::color_override`]'s own encoding — or nothing at all, which
    /// **clears** the override. `null` and `undefined` both mean clear;
    /// `wasm-bindgen` maps them to the same [`None`], and both are what a
    /// chrome means by "no colour".
    ///
    /// Exactly four, and any other length is refused with the reason logged
    /// rather than padded or truncated. A three-byte RGB triple is the obvious
    /// next accepted form and is deliberately **not** accepted today (`D12`):
    /// adding an accepted spelling later is backwards-compatible, and quietly
    /// inventing an alpha for one now would fix that guess forever.
    ///
    /// # What it does
    ///
    /// [`Element::set_color_override`], gated on the value actually changing —
    /// [`Aurora::set_object_name`]'s rule, for [`Element::set_visible`]'s
    /// reason: `1.2` takes one undo record per completed edit, and re-affirming
    /// the colour an element already has would cost a Ctrl+Z that visibly does
    /// nothing.
    ///
    /// **Then the adoption scan, which [`Aurora::set_object_name`] deliberately
    /// skips** — the difference between the two calls, and the reason this is
    /// not a copy of that one. A colour *is* a display channel: it reaches the
    /// GPU through `DocumentSolid::display`, which only `App::sync_scene`'s
    /// second pass reads. Left out, a recolour would change the document and
    /// reach the screen at the next unrelated command — the shape of bug where
    /// the model is right and the frame is not (`App::hide_selection` takes
    /// this same route for the same reason). Nothing re-tessellates: colour is
    /// not geometry, no mesh and no [`ObjectId`] changes, so the cost is the
    /// mirror pass, not a rebuild.
    ///
    /// The answer is whether the document changed, with
    /// [`Aurora::set_object_name`]'s contract: `true` means an undo record was
    /// taken and the chrome should re-read what a model edit alters. A handle
    /// that is malformed, or that names no live entry, is `false` — ordinary
    /// rather than a defect, since the row the chrome holds can be one an undo,
    /// a delete or a load has retired since it was drawn.
    ///
    /// **Room this leaves** (`D12`): this sets *one channel*, and says so in
    /// its name. Phase 7's layered appearance resolves material, then layer,
    /// then this, in a different function with a different name — so it lands
    /// additively, and no call site that reads an override has to be re-read
    /// as reading a resolved colour.
    #[wasm_bindgen(js_name = setObjectColor)]
    pub fn set_object_color(&self, id: ObjectHandle, color: Option<Box<[u8]>>) -> bool {
        let Some((index, generation)) = handle_parts(&id) else {
            log::warn!("aurora: setObjectColor was passed something that is not an object handle");
            return false;
        };
        // Read before the borrow, so a refusal has taken none.
        let color = match color.as_deref() {
            None => None,
            Some(bytes) => match <[u8; 4]>::try_from(bytes) {
                Ok(rgba) => Some(rgba),
                Err(_) => {
                    log::warn!(
                        "aurora: setObjectColor wants 4 bytes (RGBA) or nothing, got {} value(s); \
                         nothing recoloured",
                        bytes.len()
                    );
                    return false;
                }
            },
        };

        let mut borrow = self.inner.borrow_mut();
        let app = &mut *borrow;
        let Some(element) = app.element_by_handle(index, generation) else {
            log::warn!("aurora: setObjectColor names no live object; nothing recoloured");
            return false;
        };

        let changed = app
            .state
            .document
            .element_mut(element)
            .is_some_and(|element| {
                let changed = element.color_override() != color;
                if changed {
                    element.set_color_override(color);
                }
                changed
            });
        if changed {
            // After the change, which is `History::push`'s contract, and the
            // primitive rather than a tool because this edit comes from a panel
            // (`setObjectName`'s pattern, `Delete`'s and `Units`' precedent).
            app.history.push(&app.state);
            // The display mirror refresh is `sync_scene`'s second pass, and the
            // adoption runs it — same route every other document change takes.
            app.adopt_document_solids();
        }
        changed
    }

    /// Sweep `footprint` vertically by `height`, put the result in the document
    /// as one typed element, and draw it.
    ///
    /// **The same minting path the drawing tools take** — [`mint_extrusion`],
    /// which is `F4c`'s whole content: extrude, validate (and remove the solid
    /// again on defects), classify by `D50`'s heuristic unless `options` says
    /// otherwise, resolve the level and its D49 placement, and add an
    /// `Authored` element. Everything that walks `document.elements()` — export,
    /// save, the object panel — therefore sees this solid, which none of them
    /// did while this path minted nothing.
    ///
    /// What the boundary adds is the wiring a tool gets from its runner: one
    /// [`History::push`] — the primitive that API documents for a model change
    /// committed from a panel — so the change is *undoable*, where this path
    /// used to **discard the whole ring** ([`App::rebase_history`]) to keep its
    /// unowned solids from outliving the floor; and the adoption scan, so the
    /// new element is drawn by the same rule as every other.
    ///
    /// `options` is the D12 room the F4c brief asks to be left: a caller that
    /// knows the class better than the heuristic passes it here, rather than
    /// growing a second minting path.
    ///
    /// **Private since `2.13`, and it stays private.** Its only caller is
    /// [`Aurora::seed`]. Exporting it — or any wrapper of it — would put back
    /// the boundary bypass that row removed: a solid built from raw numbers,
    /// with no prompt, no snap and no `Class=`/`Level=` behind it.
    ///
    /// `None` — with the reason logged — if the footprint cannot be extruded or
    /// the solid does not validate. A seed shape is fixed, validated data, so
    /// that is a kernel disagreement rather than bad input.
    fn add_solid(
        &self,
        label: &str,
        footprint: &[DVec3],
        height: f64,
        options: &ElementOptions,
    ) -> Option<ObjectHandle> {
        let mut borrow = self.inner.borrow_mut();
        let app = &mut *borrow;

        // Copied out rather than borrowed in place: `Tolerance` is `Copy`, and
        // a live shared borrow of the whole `App` would collide with the two
        // `&mut` fields the workspace takes.
        let tol = app.tol;
        let element = match mint_extrusion(
            &mut Workspace {
                state: &mut app.state,
                features: &mut app.features,
                tol,
            },
            footprint,
            height,
            options,
        ) {
            Ok(element) => element,
            Err(err) => {
                log::warn!("aurora: refusing to add a {label}: {err}");
                return None;
            }
        };

        // After the change is applied, which is `History::record`'s documented
        // contract for the state a record holds. A refusal above records
        // nothing: `mint_extrusion` leaves the state untouched, so there is no
        // change for an undo to return to.
        app.history.push(&app.state);

        // Drawn by the same scan every completed command runs — the document
        // says what is on screen, and this path is no longer the exception.
        app.adopt_document_solids();

        // The adoption's `sync_scene` drops a solid it cannot tessellate, so an
        // entry is here — and carries an object — only if the whole path
        // succeeded. Found by `SolidId` rather than by position: a comparison
        // of two lengths could not tell "this one failed" from "an unrelated
        // one did".
        let solid = app
            .state
            .document
            .element(element)
            .and_then(|element| element.solid())?;
        let object = app
            .solids
            .iter()
            .find(|entry| entry.solid == solid)
            .and_then(|entry| entry.object)?;
        // Total since `2.1a`: every handle an arena can issue crosses, so a
        // `None` from here means the solid was not built or not meshable.
        Some(object.into())
    }
}
