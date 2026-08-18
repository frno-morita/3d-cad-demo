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
//! [`kernel::ops::extrude`](aurora::kernel::ops::extrude), then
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
//!   [`kernel::ops::transform`](aurora::kernel::ops::transform) when the pointer
//!   is released, and the placement it used to preview the gesture goes back to
//!   the identity.
//! * **The material colour moved from the vertices to the object.** `tess.rs`
//!   emits white vertices because `mesh.wgsl` multiplies the two, so
//!   [`DEFAULT_COLOR`](aurora::geometry::draw::DEFAULT_COLOR) is now an
//!   `ObjectData` colour. Same pixels, one owner.
//! * **A solid that does not validate is not drawn.** `validate_solid` reporting
//!   a defect means the kernel disagrees with itself about the shape; rendering it
//!   anyway would turn the gate into decoration. The rejected solid does stay in
//!   the `Topology` — there is no solid-level deletion, and a generational arena
//!   cannot roll back — so it is an orphan nothing references.
//!
//! # The starter scene is content, and content is not the chrome's (`D44`)
//!
//! [`Aurora::seed`] builds the first-load scene from
//! [`aurora::geometry::seed`] — plain f64 data in a pure module, so the host gate
//! reads the same constants this exports. Nothing new crosses the boundary for
//! it: `seed()` turns each constant into a footprint ring for
//! [`Aurora::add_solid`] (the terrain, which has no footprint, mirrors the DEM
//! import's `Site` mint), and returns the drawn objects' ids.
//!
//! Since `F2` it is also what a **new document** contains — see
//! [`Aurora::new_document`], which calls it. That is what makes the scene
//! conditional: a boot that restores a document never starts a new one, so it
//! never seeds.

use glam::{DVec2, DVec3};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use crate::scene::ObjectId;
use aurora::command::history::Snapshot;
use aurora::command::tools::mint::{mint_extrusion, placement_on};
use aurora::command::tools::{ElementOptions, FeatureSeq, Workspace};
use aurora::geometry::draw::DocumentSolid;
use aurora::geometry::seed;
use aurora::kernel::ops::terrain::build_terrain_solid;
use aurora::kernel::tess::{solid_bounds, RenderOrigin, TessCache};
use aurora::kernel::tol::Tolerance;
use aurora::kernel::topo::validate_solid;
use aurora::kernel::topo::{Heightfield, SolidId, Topology};
use aurora::model::{
    CrsResolution, DatumResolution, Document, Element, ElementClass, ElementId, Level, LevelId,
    MapConversion, ProjectedCrs, PropertyValue, Recipe, VerticalDatum,
};
use aurora::persist::{
    import_dem_tiled, import_dem_with_prj, DemGrid, DemImportError, DemQuery, NodataFill,
};

use super::app::{App, Aurora};
use super::set_value;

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
// lives as long as the list does, and `seed()` hands over a handful of them
// before the user has done anything at all — that many pointer wrappers, that
// many `free()`s owed, at first load. A plain object owes nothing. It also **parses**, which a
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

/// The TypeScript the chrome sees for [`RecipeSummary`] (TOOL-155).
///
/// Written out for [`OBJECT_HANDLE_TS`]'s reason and pinned the same way, with
/// [`OBJECT_SUMMARY_TS`]'s rule applied one field at a time: **numbers and a
/// word cross; the form is the chrome's.** The recipe is the model's own
/// record of *what re-sweeps this element*, so every parameter the form shows
/// is a field of it, not a copy — a second list of "the box's parameters"
/// would drift from the recipe the moment a second recipe variant arrived.
///
/// One recipe variant today, and the word says which: `op` names the
/// constructor ([`Recipe::extrusion`]'s, so `"extrusion"`), which is what a
/// panel switches on to draw the form for *this* recipe rather than guessing
/// from the fields. `sweep` is the vector in model space and metres, exactly
/// as the recipe carries it; `profile` is the word for where the swept shape
/// comes from (`"curve"` — `ProfileSource::Curve`'s one variant), so a panel
/// labels the shape without re-deriving it from the geometry. The per-
/// parameter edit surface the row's brief asks for is the form the chrome
/// builds *over these named fields*, never a free-text re-mint.
#[wasm_bindgen(typescript_custom_section)]
const RECIPE_SUMMARY_TS: &str = r#"
/**
 * One derived element's recipe, as the object panel's parametric form edits
 * it: the operation word, the sweep vector, and the profile's source word.
 *
 * `null` from `recipeOf` is an answer, not an omission: the element is
 * `Authored`, so there is no recipe to edit — the panel renders no form, and
 * the distinction between "authored" and "derived but recipeless" never
 * crosses, because the second is a state a well-formed document does not
 * hold. Numbers and words cross; the sentence is the chrome's.
 */
export interface RecipeSummary {
    /**
     * Which rebuild this recipe runs: `"extrusion"` today, the constructor's
     * own word. A second recipe variant arrives with a new word beside it —
     * the form switches on this, never on a field being present.
     */
    readonly op: string;
    /**
     * The sweep vector in model space and metres, `[x, y, z]` — the
     * parameter the form edits. For a `Box` it is always `[0, 0, height]`,
     * because the tool's own picks sweep straight along Z; the leaning wall
     * is `extrude`'s reserved extension, not a box.
     */
    readonly sweep: Float64Array;
    /**
     * Where the swept profile comes from: `"curve"` — one closed drawn
     * curve, `ProfileSource::Curve`'s one variant today. The form labels the
     * shape from this word rather than re-deriving it from the geometry.
     */
    readonly profile: string;
}
"#;

/// The TypeScript the chrome sees for [`PropertySetSummary`] (TOOL-455).
///
/// Written out for [`OBJECT_HANDLE_TS`]'s reason and pinned the same way, with
/// [`OBJECT_SUMMARY_TS`]'s rule applied one field at a time: **the model's own
/// words and magnitudes cross; the form is the chrome's.** A property set is
/// the model's record — `Pset_WallCommon` and friends — so the set name and
/// each property's key cross unchanged, and a typed value crosses as its kind
/// plus its magnitude in the model's own storage (metres for a length), never
/// a pre-formatted string the panel would have to parse back.
///
/// A value is a **discriminated union** (`kind` is the tag), which is the
/// honest shape of `PropertyValue`: a `Text("3")` and a `Length(3)` are
/// different facts the model keeps distinct, and flattening them to one
/// string would be the coercion `property.rs` exists to refuse. The panel
/// switches on `kind` to render the right field — a checkbox for `boolean`,
/// a number for `length` — exactly as it switches on `RecipeSummary.op`.
#[wasm_bindgen(typescript_custom_section)]
const PROPERTY_SET_SUMMARY_TS: &str = r#"
/**
 * One property set attached to an element, as the object panel's pset editor
 * reads and edits it: the set's name and its properties, in the set's own
 * key order.
 *
 * `null` from `psetsOf` is an answer, not an omission: the handle names no
 * live element (stale, or one an undo retired), which the panel renders as
 * no form rather than as an error. Numbers and words cross; the sentence is
 * the chrome's.
 */
export interface PropertySetSummary {
    /** The set's name — conventionally an IFC pset name such as `Pset_WallCommon`. */
    readonly name: string;
    /** The set's properties, in key order (the model's `BTreeMap` order, so two refreshes of equal content order identically). */
    readonly properties: readonly PropertyEntry[];
}

/**
 * One property in a set: its key and its typed value. `kind` discriminates
 * the union — exactly one of the value fields is present for a given `kind`,
 * matching the `PropertyValue` variant the model holds.
 */
export interface PropertyEntry {
    /** The property's key — what `Key=` names in `SetProperty`. */
    readonly key: string;
    /** The value's kind: the `PropertyValue` variant's own word. */
    readonly kind: "text" | "boolean" | "length" | "number" | "area" | "volume" | "count";
    /** The text, present exactly when `kind` is `"text"`. */
    readonly text?: string;
    /** The flag, present exactly when `kind` is `"boolean"`. */
    readonly boolean?: boolean;
    /** The magnitude in metres (or m²/m³), present exactly when `kind` is a quantity. */
    readonly magnitude?: number;
    /** The count, present exactly when `kind` is `"count"`. */
    readonly count?: number;
}
"#;

/// The TypeScript the chrome sees for [`TerrainSummary`] (`F9d`).
///
/// Written out for [`OBJECT_HANDLE_TS`]'s reason and pinned the same way, with
/// [`IMPORT_SUMMARY_TS`]'s rule one level up: **numbers and words cross; the
/// sentence is the chrome's.** A terrain import has more to answer for than a
/// DXF's — the datum decision is the user's own, taken against a file that
/// cannot state its height system — so every fact that decision was made from
/// crosses, and nothing here pre-composes the report.
#[wasm_bindgen(typescript_custom_section)]
const TERRAIN_SUMMARY_TS: &str = r#"
/**
 * What one terrain import brought in, and under which decisions: the record
 * the chrome reports so a terrain is never silently placed, filled or
 * datum-shifted.
 */
export interface TerrainSummary {
    /**
     * The first `Site` element minted, so the chrome can name it, select it
     * or point a later call at it. Opaque — see `ObjectHandle`. A tiled
     * import (`tiles > 1`) mints one element per tile; the object panel
     * lists them all, and this handle names the first.
     */
    readonly id: ObjectHandle;
    /**
     * How many tiles the import split into (`TOOL-149`). `1` for the
     * ordinary single-window import.
     */
    readonly tiles: number;
    /**
     * Kept sample columns of the grids that arrived — summed across tiles
     * (`TOOL-144`'s window-list rule: the record speaks of the terrain's
     * total extent, not a list of tile sizes).
     */
    readonly cols: number;
    /** Kept sample rows, summed across tiles. */
    readonly rows: number;
    /**
     * Kept cell size in metres — after decimation, so the record says what
     * the terrain *is*, not what the file happened to hold.
     */
    readonly cellSize: number;
    /**
     * Nodata cells a declared fill replaced, or `null` when the grid had
     * none — "no holes" and "holes filled at sea level" are different facts
     * about one terrain, and a count of zero would erase the difference.
     */
    readonly filledCells: number | null;
    /**
     * The fill elevation used, or `null` when the grid had no holes.
     * Measured in the source's own heights, exactly as asked.
     */
    readonly fillElevation: number | null;
    /**
     * The vertical datum the import proceeded under: the `Datum=` answer,
     * or the document's declaration, or `null` when neither side said — in
     * which case the heights passed through undeclared and the chrome says
     * so out loud.
     */
    readonly datum: string | null;
    /**
     * Metres added to every source height by the datum decision. `0` for
     * both "declared the same datum" and "passed through undeclared", which
     * are the same number and two different facts — `datum` tells them
     * apart.
     */
    readonly datumOffset: number;
    /**
     * The base elevation the solid was sealed at, in the document's heights.
     */
    readonly base: number;
    /**
     * The map window the terrain occupies: south-west and north-east
     * corners in the grid's own easting/northing — the document's CRS when
     * one is declared. Flat `[x0, y0, x1, y1]`, for `ObjectSummary.extent`'s
     * reason: which unit to show, and to how many decimals, is the chrome's.
     */
    readonly window: Float64Array;
    /**
     * The size policy's warning (`TOOL-144`), or `null` when the imported
     * grid sits under the memory threshold. The sentence names the estimate,
     * the threshold, and the stride that would land under it — composed in
     * Rust because it is the import record's own words, and composed once
     * rather than per consumer. The import **succeeded**: this is the
     * record saying what it costs, never a refusal.
     */
    readonly sizeWarning: string | null;
    /**
     * The horizontal CRS the file's `.prj` sidecar declared, as the file
     * wrote it, when one was read and matched the document's CRS
     * (`TOOL-143`); `null` when the file declared nothing and its grid was
     * taken as the document's CRS as-is — in which case the chrome says so
     * out loud. A **different** declared CRS never produces a summary: the
     * import is refused, both CRSs named, before the document is touched.
     */
    readonly crs: string | null;
}
"#;

/// The TypeScript the chrome sees for [`QuantityRow`] (TOOL-156).
///
/// Written out for [`OBJECT_HANDLE_TS`]'s reason and pinned the same way, with
/// [`OBJECT_SUMMARY_TS`]'s rule: **numbers and a word cross; the form is the
/// chrome's.** The engine's own grouping — one row per `(class, level)` — is
/// the schedule's shape, so the row carries the class's word and the level's
/// name (resolved here, where the document is in hand, so the chrome never
/// matches a handle back). Magnitudes cross in metres/m²/m³ exactly as the
/// engine measures them; which unit to show, and to how many decimals, is the
/// chrome's — the same split `ObjectSummary.extent` makes, and the reason no
/// formatted string crosses.
#[wasm_bindgen(typescript_custom_section)]
const QUANTITY_ROW_TS: &str = r#"
/**
 * One row of the Schedule panel: the summed quantities of a `(class, level)`
 * group, measured on read from the solid — never stored, never cached.
 *
 * The grouping is the engine's (`document_quantities`): the panel renders it,
 * it does not re-derive it. `wallNetArea` is `null` for every class but Wall
 * — a slab group has no net-area column, rather than a zero one.
 */
export interface QuantityRow {
    /** The group's class, as the IFC entity word names it (`"Wall"`). */
    readonly classLabel: string;
    /** The group's level's name, or `null` for the unassigned group. */
    readonly levelName: string | null;
    /** How many elements the group holds — openings counted too. */
    readonly count: number;
    /** The summed volumes, in cubic metres. */
    readonly volume: number;
    /** The summed plan footprints, in square metres. */
    readonly footprintArea: number;
    /** The summed wall net areas, in square metres, or `null` off `Wall`. */
    readonly wallNetArea: number | null;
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

    /// What one terrain import brought in (`F9d`): the element's handle, the
    /// kept grid's shape, the fill and datum decisions, and the map window.
    ///
    /// A plain object for [`ImportSummary`]'s reason.
    #[wasm_bindgen(typescript_type = "TerrainSummary")]
    pub type TerrainSummary;

    /// One derived element's recipe (TOOL-155): `{op, sweep, profile}`.
    ///
    /// A plain object for [`ImportSummary`]'s reason, one call stronger: this
    /// one is read into a form and dropped, and a class would owe a `free()`
    /// for a value that lives for one edit.
    #[wasm_bindgen(typescript_type = "RecipeSummary")]
    pub type RecipeSummary;

    /// One schedule row (TOOL-156): a `(class, level)` group's summed
    /// quantities.
    ///
    /// A plain object for [`ImportSummary`]'s reason: the whole table is read
    /// into the chrome's reactive state on each refresh and dropped, so a
    /// class would owe a `free()` per row per refresh.
    #[wasm_bindgen(typescript_type = "QuantityRow")]
    pub type QuantityRow;

    /// One property set on an element (TOOL-455): `{name, properties}`.
    ///
    /// A plain object for [`ImportSummary`]'s reason: the panel re-reads the
    /// sets after every model change and drops them, so a class would owe a
    /// `free()` per set per refresh.
    #[wasm_bindgen(typescript_type = "PropertySetSummary")]
    pub type PropertySetSummary;
}

impl TerrainSummary {
    /// Build the record from what the pipeline established. A helper rather
    /// than a `From`, for `ObjectSummary::new`'s reason: the summary composes
    /// values that have no reason to be a tuple anywhere else in the crate.
    fn from_outcome(id: ObjectHandle, outcome: &TerrainOutcome) -> Self {
        let summary = js_sys::Object::new();
        set_value(&summary, "id", &id);
        set_u32(&summary, "tiles", saturating_u32(outcome.tiles));
        set_u32(&summary, "cols", saturating_u32(outcome.kept.0));
        set_u32(&summary, "rows", saturating_u32(outcome.kept.1));
        set_value(&summary, "cellSize", &JsValue::from_f64(outcome.kept.2));
        match outcome.filled {
            Some((cells, elevation)) => {
                set_u32(&summary, "filledCells", saturating_u32(cells));
                set_value(&summary, "fillElevation", &JsValue::from_f64(elevation));
            }
            // `null`s, for `ImportSummary::new`'s `unit` reason: "no holes"
            // is an answer, and a missing key reads as one only until
            // something iterates the object.
            None => {
                set_value(&summary, "filledCells", &JsValue::NULL);
                set_value(&summary, "fillElevation", &JsValue::NULL);
            }
        }
        match &outcome.datum {
            Some(datum) => set_value(&summary, "datum", &JsValue::from_str(datum)),
            // `null` for the same reason, one stronger: an undeclared datum
            // is the case the record exists to say out loud, and `undefined`
            // and `null` must not be two ways the chrome can miss it.
            None => set_value(&summary, "datum", &JsValue::NULL),
        }
        set_value(
            &summary,
            "datumOffset",
            &JsValue::from_f64(outcome.datum_offset),
        );
        set_value(&summary, "base", &JsValue::from_f64(outcome.base));
        set_value(
            &summary,
            "window",
            &js_sys::Float64Array::from(&outcome.window[..]),
        );
        match &outcome.size_warning {
            Some(warning) => set_value(&summary, "sizeWarning", &JsValue::from_str(warning)),
            // `null` for `filledCells`' reason: "under the threshold" is an
            // answer — the policy looked and had nothing to say — and a
            // missing key and a key holding `null` read identically only
            // until something iterates the object.
            None => set_value(&summary, "sizeWarning", &JsValue::NULL),
        }
        match &outcome.crs {
            Some(crs) => set_value(&summary, "crs", &JsValue::from_str(crs)),
            // `null` for `datum`'s reason, and the same strength: an
            // undeclared source CRS is the case the CRS guard exists to say
            // out loud, so it is a key holding `null`, never a missing one.
            None => set_value(&summary, "crs", &JsValue::NULL),
        }
        summary.unchecked_into()
    }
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

impl QuantityRow {
    /// Build one row from the engine's group and its level's resolved name
    /// (TOOL-156).
    ///
    /// A helper rather than a `From`, for `ObjectSummary::new`'s reason: the
    /// level name is resolved at the boundary (the engine carries the id, the
    /// chrome carries the word), so the row composes values that have no
    /// reason to be a tuple anywhere else. Magnitudes cross exactly as the
    /// engine measures them — metres/m²/m³ — for `ObjectSummary.extent`'s
    /// reason: which unit to show is the chrome's, and a formatted string
    /// would bake it in on the wrong side of the boundary. `null` for the
    /// level name and the wall column, for `elementName`'s reason: an
    /// unassigned group and a non-wall class are answers, and a missing key
    /// reads as one only until something iterates the object.
    fn new(group: &aurora::model::QuantityGroup, level_name: Option<String>) -> Self {
        let row = js_sys::Object::new();
        // The class word is `ifc_type`'s own, so the schedule and the IFC
        // export name one class one way — a second spelling here would be a
        // second vocabulary for the user to learn.
        set_value(
            &row,
            "classLabel",
            &JsValue::from_str(group.class.ifc_type()),
        );
        match &level_name {
            Some(name) => set_value(&row, "levelName", &JsValue::from_str(name)),
            None => set_value(&row, "levelName", &JsValue::NULL),
        }
        set_u32(&row, "count", saturating_u32(group.count));
        set_value(&row, "volume", &JsValue::from_f64(group.volume));
        set_value(
            &row,
            "footprintArea",
            &JsValue::from_f64(group.footprint_area),
        );
        match group.wall_net_area {
            Some(net) => set_value(&row, "wallNetArea", &JsValue::from_f64(net)),
            None => set_value(&row, "wallNetArea", &JsValue::NULL),
        }
        row.unchecked_into()
    }
}

impl RecipeSummary {
    /// Build one summary from the recipe the element carries (TOOL-155).
    ///
    /// A helper rather than a `From`, for `ObjectSummary::new`'s reason: the
    /// summary composes values that have no reason to be a tuple anywhere
    /// else in the crate. The words are the constructor's and the source
    /// variant's own, so a second recipe variant is a new word here and a
    /// form in the chrome, not a redesign — and neither is a guess the
    /// boundary invents.
    fn new(recipe: &aurora::model::Recipe) -> Self {
        let summary = js_sys::Object::new();
        // `op` and `profile` are the two words the form switches and labels
        // on. Written as literals for the variant they name, for the same
        // reason `OBJECT_SUMMARY_TS` writes its fields by hand: a second
        // variant arrives as a compile error here until it is named, which is
        // the pin that stops a new recipe crossing as an unlabelled
        // `"extrusion"`.
        set_value(&summary, "op", &JsValue::from_str("extrusion"));
        set_value(
            &summary,
            "sweep",
            &js_sys::Float64Array::from(&recipe.sweep().to_array()[..]),
        );
        set_value(&summary, "profile", &JsValue::from_str("curve"));
        summary.unchecked_into()
    }
}

impl PropertySetSummary {
    /// Build one summary from the set the element carries (TOOL-455).
    ///
    /// A helper rather than a `From`, for `ObjectSummary::new`'s reason: the
    /// summary composes values that have no reason to be a tuple anywhere else
    /// in the crate. The words and magnitudes are the model's own — the set
    /// name, each key, and each value's kind plus magnitude in metres — so a
    /// second value variant is a new `kind` here and a field in the chrome,
    /// not a redesign. The display unit rides along only to compute nothing
    /// here: magnitudes cross in metres (D8), and the panel converts at render
    /// exactly as `ObjectEntry.detail` does, so the unit argument is the
    /// boundary's acknowledgement that conversion is the chrome's, not a thing
    /// this side does. It is named and unused to keep the call honest about
    /// that split.
    fn new(set: &aurora::model::PropertySet, unit: aurora::model::Unit) -> Self {
        let _ = unit;
        let summary = js_sys::Object::new();
        set_value(&summary, "name", &JsValue::from_str(set.name()));
        let properties = js_sys::Array::new();
        for (key, value) in set.iter() {
            let entry = js_sys::Object::new();
            set_value(&entry, "key", &JsValue::from_str(key));
            // The kind tag and its one value field, written for every variant
            // so a new `PropertyValue` variant is a compile error here until
            // it is named — the pin that stops a new variant crossing as an
            // unlabelled `"text"`.
            match value {
                PropertyValue::Text(text) => {
                    set_value(&entry, "kind", &JsValue::from_str("text"));
                    set_value(&entry, "text", &JsValue::from_str(text));
                }
                PropertyValue::Boolean(flag) => {
                    set_value(&entry, "kind", &JsValue::from_str("boolean"));
                    set_value(&entry, "boolean", &JsValue::from_bool(*flag));
                }
                PropertyValue::Length(metres) => {
                    set_value(&entry, "kind", &JsValue::from_str("length"));
                    set_value(&entry, "magnitude", &JsValue::from_f64(*metres));
                }
                PropertyValue::Number(value) => {
                    set_value(&entry, "kind", &JsValue::from_str("number"));
                    set_value(&entry, "magnitude", &JsValue::from_f64(*value));
                }
                PropertyValue::Area(square_metres) => {
                    set_value(&entry, "kind", &JsValue::from_str("area"));
                    set_value(&entry, "magnitude", &JsValue::from_f64(*square_metres));
                }
                PropertyValue::Volume(cubic_metres) => {
                    set_value(&entry, "kind", &JsValue::from_str("volume"));
                    set_value(&entry, "magnitude", &JsValue::from_f64(*cubic_metres));
                }
                PropertyValue::Count(count) => {
                    set_value(&entry, "kind", &JsValue::from_str("count"));
                    set_value(&entry, "count", &JsValue::from_f64(*count as f64));
                }
            }
            properties.push(entry.as_ref());
        }
        set_value(&summary, "properties", &properties);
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

impl TerrainSummary {
    /// Build the record of one terrain import (`F9d`), from what the pipeline
    /// established plus the object the adoption drew.
    ///
    /// The record crosses with every fact the import's decisions were made
    /// from — the kept grid's shape, the fill, the datum, the offset, the
    /// base, the window — because the chrome, not this side, composes the
    /// sentence the user reads (see [`TERRAIN_SUMMARY_TS`]). Counts saturate
    /// for [`ImportSummary::new`]'s reason.
    pub(super) fn new(id: ObjectHandle, outcome: &TerrainOutcome) -> Self {
        Self::from_outcome(id, outcome)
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

// ---------------------------------------------------------------------------
// Terrain import (`F9d`)
//
// The user-facing whole of the terrain pipeline: F9b reads the bytes, F9c's
// rule resolves the datum, TOOL-140 places the window, TOOL-137 builds the
// solid, and this seam mints the `Site` element and its record. The pure core
// — everything up to the adoption scan — is one free function over the four
// fields involved, so the command-line flow and the `importDem` export share
// it rather than each wiring the pipeline to a borrow of the whole `App`.
// ---------------------------------------------------------------------------

/// The decisions one terrain import is made under, already resolved against
/// the document — the flow's scratch, which the command fills from its
/// prompts and options and the `importDem` export fills with defaults.
///
/// A struct rather than six parameters, because the command collects these
/// one prompt at a time and the export sets none of them: two call sites with
/// six arguments is where a `0.0` and a `None` trade places silently.
#[derive(Clone, Debug, Default)]
pub(super) struct TerrainImport {
    /// The map window to import, `(min, max)` in the grid's own
    /// easting/northing. `None` is the whole grid.
    pub window: Option<(glam::DVec2, glam::DVec2)>,
    /// The decimation stride. `None` is full resolution.
    pub stride: Option<usize>,
    /// The tile size in metres (`Tile=2000`): `Some` splits the window into
    /// per-tile Site elements sharing the document's one georef, so LOD and
    /// culling act per tile and an undo snapshot prices one tile at a time
    /// (task `TOOL-149`). `None` is the single-window import — the default,
    /// and the only path today a caller who never names the option takes.
    pub tile_size: Option<f64>,
    /// The source's vertical datum, as declared by the user (`Datum=RH2000`)
    /// — an `.asc` carries none, so the file never answers this itself.
    /// `None` leaves the resolution to the document's own declaration.
    pub datum: Option<VerticalDatum>,
    /// The base elevation the solid seals at, in **source** heights (what a
    /// surveyor reading the DEM's own numbers would type). `None` seals a
    /// metre under the grid's lowest sample.
    pub base: Option<f64>,
    /// The fill for nodata holes. `None` is sea level over water — the
    /// Stockholm coastal case, and the one fill that needs no asking.
    pub fill: Option<NodataFill>,
    /// The `.prj` sidecar's bytes, when the caller has one beside the grid
    /// (task `TOOL-143`): the horizontal-CRS declaration the file family
    /// never carries in the grid itself. `None` is no sidecar — the CRS
    /// rule's `Undeclared` arm, surfaced in the record.
    pub prj: Option<Vec<u8>>,
}

/// What [`import_terrain_core`] established and the caller still needs: the
/// minted solids, and every fact the import record is built from.
pub(super) struct TerrainOutcome {
    /// The solids the `Site` elements carry, in tile order (one for the
    /// single-window path) — the caller finds the drawn objects from them
    /// after adoption.
    pub solids: Vec<SolidId>,
    /// Kept grid shape, `(cols, rows)`, and cell size after decimation —
    /// summed per axis over the tiles (`TOOL-144`'s window-list rule: the
    /// record speaks of the terrain's total extent, not a list of tile
    /// sizes). The cell size is every tile's, which is one number because
    /// every tile reads at the same stride.
    pub kept: (usize, usize, f64),
    /// How many tiles the window split into — 1 for the single-window
    /// path, so a record that never names it is never wrong about it.
    pub tiles: usize,
    /// The fill applied: `(cells, elevation)`, summed over the tiles, or
    /// `None` when no tile had holes.
    pub filled: Option<(usize, f64)>,
    /// The datum the import proceeded under — the user's declaration, else
    /// the document's — or `None` when neither side said, which the record
    /// states out loud.
    pub datum: Option<String>,
    /// Metres added to each source height by the datum decision.
    pub datum_offset: f64,
    /// The base the solids sealed at, in model heights.
    pub base: f64,
    /// The map window the terrain occupies: `[x0, y0, x1, y1]` in the grid's
    /// own easting/northing — the tiles' union, which is the single-window
    /// read's own extent when there is one tile.
    pub window: [f64; 4],
    /// The size policy's warning (`TOOL-144`): `Some(sentence)` when the
    /// kept grids' estimated bytes pass
    /// [`SIZE_WARNING_THRESHOLD_BYTES`](aurora::persist::SIZE_WARNING_THRESHOLD_BYTES),
    /// naming the estimate, the threshold and the stride that lands under
    /// it. `None` under the threshold. The import succeeded either way —
    /// the record informs, never refuses.
    pub size_warning: Option<String>,
    /// The horizontal-CRS fact the record states (task `TOOL-143`):
    /// `Some(name)` when the file's sidecar declared a CRS the document
    /// matched (the name as the file wrote it), `None` when the file
    /// declared nothing and the grid was taken as-is — the record says so
    /// out loud. A mismatch never reaches here: it refuses before the
    /// document is touched.
    pub crs: Option<String>,
}

/// Why a terrain import could not complete. Strings, because every consumer
/// is one call away from a JavaScript `Error` or a prompt sentence — the
/// typed refusals live one layer down ([`DemImportError`],
/// [`TerrainError`](aurora::kernel::ops::terrain::TerrainError),
/// [`DatumResolution`]) and their `Display`s are written for exactly this.
pub(super) type TerrainRefusal = String;

/// Run the whole terrain pipeline up to the adoption scan, against the four
/// fields of `App` it touches.
///
/// Free-standing so `App::import_terrain` and the `ImportTerrain` command's
/// placement share it: the command collects its answers, then both routes
/// take the same parse, the same datum rule, the same builder and the same
/// gate. Refuses with the whole state untouched: the parse, the origin
/// policy, the datum resolution and the solid's validation all complete
/// before the document is written, and a solid that fails the gate is removed
/// from the topology it never joined the document through.
///
/// The horizontal placement is **origin-anchored** (`TOOL-369`): a
/// topology-resident heightfield's parameter space *is* model `(x, y)` — the
/// projection machinery, the terrain builder's vertices and the tessellator
/// agree only when the grid's origin x/y is exactly `(0, 0)` (measured: a
/// flat grid at origin `(100, 50)` reports `UndeterminedProjection` on every
/// heightfield edge, and a solid built at zero then translated there reports
/// `LoopOffSurface` at the translation's own length). So every imported grid
/// re-anchors to its own south-west corner before it reaches the topology,
/// and any tile whose surveyed position sits more than `join` off the shared
/// anchor — the georef's base point, or the ungeoreferenced import's own
/// south-west corner — refuses loudly *before* anything is built, naming the
/// convention and the fix. Off-origin placement is the named extension
/// (D12): the day the kernel holds a nonzero-origin grid, the refusal lifts
/// and the re-anchor becomes the no-op it already is for the working paths.
///
/// The z placement still follows F9c: map heights are model heights. A
/// georeferenced document's terrain lands at
/// `source + datum offset − orthogonal height`, so a site surveyed at 43 m
/// over a document origin at 42.5 m lands at z 0.5; an ungeoreferenced one
/// keeps the source heights verbatim — they are the only heights the
/// document has.
#[allow(clippy::too_many_arguments)]
pub(super) fn import_terrain_core(
    document: &mut Document,
    topology: &mut Topology,
    features: &mut FeatureSeq,
    tol: Tolerance,
    bytes: &[u8],
    import: &TerrainImport,
) -> Result<TerrainOutcome, TerrainRefusal> {
    // 1. F9b's reader: the bytes become grids, windowed and decimated
    //    during the scan so the full county never exists in memory. TOOL-149's
    //    tiled import reads one grid per tile — adjacent tiles share their
    //    edge decimation block, so the seam elevations are bit-identical by
    //    construction — and the single-window path is the one-tile list, so
    //    everything below loops and the two doors cannot drift. The `.prj`
    //    sidecar's CRS hint (TOOL-143) is a fact about the file, so it is
    //    lifted once, beside the reads, and the guard below applies it to
    //    the import as a whole.
    let query = DemQuery {
        window: import.window,
        stride: import.stride,
    };
    let (grids, crs_hint): (Vec<DemGrid>, Option<String>) = match import.tile_size {
        Some(tile) => {
            let grids = import_dem_tiled(bytes, &query, tile)
                .map_err(|error: DemImportError| error.to_string())?;
            let hint = match import.prj.as_deref() {
                Some(prj) => import_dem_with_prj(bytes, Some(prj), &DemQuery::default())
                    .map_err(|error: DemImportError| error.to_string())?
                    .header()
                    .crs_hint()
                    .map(str::to_owned),
                None => None,
            };
            (grids, hint)
        }
        None => {
            let grid = import_dem_with_prj(bytes, import.prj.as_deref(), &query)
                .map_err(|error: DemImportError| error.to_string())?;
            let hint = grid.header().crs_hint().map(str::to_owned);
            (vec![grid], hint)
        }
    };

    // 2. TOOL-140's origin policy, with ONE anchor over the whole import
    //    (TOOL-369): the georef's position when there is one, the import
    //    window's own south-west corner when there is not. The old per-tile
    //    self-anchor re-anchored each ungeoreferenced tile to its own
    //    corner, which stacked a tiled import into one superimposed pile at
    //    the model origin; the shared anchor keeps the tiles' surveyed
    //    layout. Each tile still takes the D8 band check against the
    //    anchor — the typed `OutsideModelDomain` refusal — so a county of
    //    tiles refuses only at the band's edge.
    let georef = document.georef();
    let document_origin = georef.map(|map| glam::DVec2::new(map.eastings(), map.northings()));
    let anchor = document_origin.unwrap_or_else(|| {
        grids
            .iter()
            .map(|grid| grid.header().origin())
            .reduce(glam::DVec2::min)
            .expect("the DEM readers never return zero grids (`grids[0]` below relies on it)")
    });
    for grid in &grids {
        grid.resolve_model_origin(Some(anchor))
            .map_err(|error: DemImportError| error.to_string())?;
    }

    // 3. TOOL-143's CRS rule, F9c's twin in the horizontal: the file's
    //    sidecar declaration against the document's target CRS. A mismatch
    //    refuses with both named — an RT90 document against a SWEREF grid
    //    lands kilometres off, silently, which is exactly the failure this
    //    guard exists to forbid. No georef is no authority at all, as for
    //    the datum rule: the import proceeds with nothing to compare, and
    //    the record states the file's declaration as a fact, not a match.
    let source_crs = crs_hint.as_deref().map(ProjectedCrs::named);
    let crs = match georef {
        Some(map) => {
            let resolution = map.resolve_horizontal_crs(source_crs.as_ref());
            if let CrsResolution::Refused { .. } = &resolution {
                return Err(resolution.to_string());
            }
            // The file's own spelling rides the record: a matched alias
            // says what the *file* declared, and `None` is the Undeclared
            // arm the record says out loud.
            crs_hint.clone()
        }
        None => crs_hint.clone(),
    };

    // 3b. The origin-zero topology convention (TOOL-369), checked after the
    //    CRS rule so a wrong-system grid refuses as a CRS mismatch and not
    //    as a placement it never had. A tile within `join` of the anchor is
    //    the same place in this repo's meaning of "same" (invariant 4) and
    //    re-anchors to its own corner without comment — refusing over a
    //    sub-tolerance discrepancy would be theatre, and TOOL-140's
    //    never-recenter rule is about *moving* terrain, which a move the
    //    validator cannot measure is not. Everything past `join` refuses
    //    with the convention and the fix named, before any solid or element
    //    exists.
    for grid in &grids {
        let offset = grid.header().origin() - anchor;
        if offset.x.abs() <= tol.join() && offset.y.abs() <= tol.join() {
            continue;
        }
        let sw = grid.header().origin();
        return Err(match georef {
            Some(_) => format!(
                "this terrain sits {:.3} m east and {:.3} m north of the document \
                 base point, and terrain topology is anchored at the model origin \
                 today: an imported grid lands with its south-west corner AT the \
                 base point, exactly. Set the georeference's base point at the \
                 terrain's south-west corner (E {:.3}, N {:.3}) and re-import, or \
                 import into an ungeoreferenced document, which anchors there \
                 itself; placing terrain away from the origin is not supported yet",
                offset.x, offset.y, sw.x, sw.y,
            ),
            None => format!(
                "a tiled import lays each tile at its surveyed offset — this one \
                 {:.3} m east and {:.3} m north of the window's south-west \
                 corner — and terrain topology is anchored at the model origin \
                 today, so only the south-west tile can land. Import the window \
                 whole (drop `Tile=`); laying tiles out side by side is not \
                 supported yet",
                offset.x, offset.y,
            ),
        });
    }

    // 4. F9c's datum rule, against the document's declaration and the one
    //    the user gave for this file. No georef is no authority at all, so
    //    the import proceeds undeclared — surfaced, never guessed.
    let resolution = match georef {
        Some(map) => map.resolve_vertical_datum(import.datum.as_ref()),
        None => DatumResolution::Undeclared {
            document: None,
            source: import.datum.clone(),
        },
    };
    if let DatumResolution::Refused { .. } = resolution {
        return Err(format!(
            "{resolution}; declare the source datum with Datum=<name> so the two can be resolved"
        ));
    }
    let datum_offset = resolution.offset().unwrap_or(0.0);
    let datum = import
        .datum
        .as_ref()
        .map(VerticalDatum::name)
        .or_else(|| {
            georef
                .and_then(MapConversion::vertical_datum)
                .map(VerticalDatum::name)
        })
        .map(str::to_owned);

    // The kept facts, read before the grids move into the heightfields: the
    // record reports what the terrain *is* — the summed kept samples per
    // axis (TOOL-144's window-list rule), the tiles' union window, the
    // holes over all tiles, and the lowest measured elevation anywhere in
    // the import, which the base and the `LowestMeasured` fill both read.
    let tiles = grids.len();
    let cell = grids[0].header().cell_size();
    let mut kept = (0usize, 0usize, cell);
    let (mut sw, mut ne) = (glam::DVec2::INFINITY, glam::DVec2::NEG_INFINITY);
    let mut holes = 0usize;
    let mut lowest: Option<f64> = None;
    let mut shapes = Vec::with_capacity(tiles);
    for grid in &grids {
        let header = grid.header();
        kept.0 = kept.0.saturating_add(header.dimensions().0);
        kept.1 = kept.1.saturating_add(header.dimensions().1);
        shapes.push(header.dimensions());
        sw = sw.min(header.origin());
        ne = ne.max(header.extent_ne());
        holes += grid.nodata_count();
        let tile_lowest = grid.elevations().iter().flatten().copied().reduce(f64::min);
        lowest = match (lowest, tile_lowest) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
    }
    let window = [sw.x, sw.y, ne.x, ne.y];

    // TOOL-144's size policy, over the whole import as its D12 note
    // records: the estimate sums the tiles, so the threshold stays one
    // number over the import rather than being re-litigated per tile. The
    // warning is composed here — the one place the estimate, the threshold
    // and the suggested stride are all in hand — and crosses as the
    // record's own sentence; the import proceeds regardless, which is the
    // policy's whole point.
    let size_warning = {
        let estimate = DemGrid::estimate_windows_bytes(&shapes);
        estimate.stride_to_fit.map(|n| {
            format!(
                "this terrain is ~{} of grid, past the {} size policy; \
                 `Stride={n}` would land under it at ~{}.",
                format_bytes(estimate.grid_bytes),
                format_bytes(aurora::persist::SIZE_WARNING_THRESHOLD_BYTES),
                format_bytes(kept_bytes_at_stride(estimate.cols, estimate.rows, n)),
            )
        })
    };

    // TOOL-318's summed ceiling, enforced where the tiles are known: the
    // retained verdict over the whole import's kept shapes, refused BEFORE
    // the heightfields exist. Three cases. Under the ceiling the D88 policy
    // stands exactly as written: the record warns, the import succeeds. Past
    // it WITH a stride to name — a single-window import past the ceiling,
    // the whole-grid `All` answer whose command-line guard the user declined
    // or a full-file `importDem` call — the refusal is the advice seen
    // coming: the number, the ceiling, and the `Stride=` that fits. Past it
    // with NO stride to name the import cannot succeed at any stride, which
    // is TOOL-213's backstop for the route that can never name one — and,
    // since TOOL-149, the multi-tile case the per-tile guard is silent on:
    // N sub-ceiling tiles whose sum passes the ceiling, refused whole,
    // because a user may not re-run the import in pieces. It can only be
    // killed by the tab after the bytes are gone, so the refusal names the
    // sum, the ceiling, and the alternative shapes the import CAN take.
    match aurora::persist::DemGrid::retained_verdict(&shapes) {
        aurora::persist::RetainedVerdict::Within(_) => {}
        aurora::persist::RetainedVerdict::ExceedsWithStride(retained, n) => {
            let (cols, rows) = (retained.cols, retained.rows);
            return Err(format!(
                "this terrain would retain ~{} — the grid, its display meshes \
                 and undo records — past the {} ceiling the WASM tab holds \
                 (~4 GB; the measured 8192² tile is 5.7 GB at display \
                 stride 8 and ~16 GB at full resolution). `Stride={n}` keeps \
                 the whole import at ~{}; raise the stride, or import a \
                 window of it",
                format_bytes(retained.retained_bytes),
                format_bytes(aurora::persist::RETAINED_IMPORT_CEILING_BYTES),
                format_bytes(aurora::persist::retained_import_bytes(
                    cols.div_ceil(n),
                    rows.div_ceil(n)
                )),
            ));
        }
        aurora::persist::RetainedVerdict::ExceedsNoFit(retained) => {
            return Err(format!(
                "this terrain would retain ~{} — the grid, its display meshes \
                 and undo records — past the {} ceiling the WASM tab holds \
                 (~4 GB; the measured 8192² tile is 5.7 GB at display \
                 stride 8 and ~16 GB at full resolution), and no decimation \
                 stride brings it under. Import a window of it instead{}",
                format_bytes(retained.retained_bytes),
                format_bytes(aurora::persist::RETAINED_IMPORT_CEILING_BYTES),
                if tiles > 1 {
                    ", or import fewer tiles at a stride (`Tile=` with `Stride=`)"
                } else {
                    ""
                },
            ));
        }
    }

    // 5. The nodata fill, declared or defaulted — never silent either way:
    //    the record carries the count and the elevation.
    let fill = import.fill.unwrap_or(NodataFill::Constant(0.0));
    let fill_elevation = match fill {
        NodataFill::Constant(v) => Some(v),
        NodataFill::LowestMeasured => lowest,
    };

    // Heights become model heights here: the datum offset is F9c's, and the
    // orthogonal height is where the georef puts the model origin — an
    // ungeoreferenced document has neither, so the source heights stand.
    let z_shift = datum_offset - georef.map_or(0.0, MapConversion::orthogonal_height);
    let base = match import.base {
        Some(base) => base + z_shift,
        None => lowest.unwrap_or(0.0) + z_shift - 1.0,
    };

    // 6. Per tile: F9a's surface, TOOL-137's builder, the validation gate,
    //    and the `Site` element (authored, D88; levelled like any minted
    //    element; the D49 placement rule applied to the shared base). Every
    //    refusal above lands before a solid exists; a tile whose solid
    //    fails the gate is removed, as are the tiles already built — the
    //    document is only ever written with a complete import, which is the
    //    single-window path's own refusal contract widened to the loop.
    let level = level_below(document, base);
    let placement = placement_on(document, level);
    let mut solids = Vec::with_capacity(tiles);
    let mut elements = Vec::with_capacity(tiles);
    for grid in grids {
        let solid = match build_tile_solid(topology, features, &tol, grid, fill, z_shift, base) {
            Ok(solid) => solid,
            Err(refusal) => {
                // A complete import or none of it: the solids already built
                // go, and so do the `Site` elements already minted for them
                // (TOOL-369) — the history push happens only after this
                // function succeeds, so an element left behind here would
                // sit in the panel as a ghost naming a removed solid, with
                // no undo record to take it back out.
                for &built in &solids {
                    topology.remove_solid(built);
                }
                for &minted in &elements {
                    document.remove_element(minted);
                }
                return Err(refusal);
            }
        };
        solids.push(solid);
        // The element: `Site`, one per tile, so LOD (TOOL-146) and culling
        // (TOOL-148) act per tile and an undo snapshot prices one tile.
        let element = document.add_element(ElementClass::Site);
        elements.push(element);
        document.assign_level(element, level);
        let wired = document.element_mut(element).is_some_and(|element| {
            element.set_placement(placement);
            element.set_solid(Some(solid)).is_ok()
        });
        debug_assert!(
            wired,
            "add_element just issued this id and mints an Authored element"
        );
    }

    Ok(TerrainOutcome {
        solids,
        kept,
        tiles,
        filled: match (holes, fill_elevation) {
            (0, _) => None,
            (cells, Some(elevation)) => Some((cells, elevation)),
            // Unreachable: holes with no fill would have refused inside
            // `into_heightfield` as `NodataUnresolved`.
            (cells, None) => {
                debug_assert!(false, "{cells} hole(s) survived the fill");
                None
            }
        },
        datum,
        datum_offset,
        base,
        window,
        size_warning,
        crs,
    })
}

/// Build one tile's terrain solid: the grid re-anchored to its own
/// south-west corner (`TOOL-369` — the caller has already refused any
/// placement this drops), TOOL-137's builder over the grid's perimeter ring
/// ([`tile_boundary`]), and the `validate_solid` gate every minted solid
/// passes.
///
/// Free-standing out of [`import_terrain_core`]'s loop so the per-tile work
/// reads as one numbered step of the single-window path it was factored
/// from — the two doors cannot drift because there is one function. A solid
/// that fails the gate is removed here, before the caller's loop learns of
/// it, which is `add_solid`'s own rule.
fn build_tile_solid(
    topology: &mut Topology,
    features: &mut FeatureSeq,
    tol: &Tolerance,
    grid: DemGrid,
    fill: NodataFill,
    z_shift: f64,
    base: f64,
) -> Result<SolidId, TerrainRefusal> {
    // Passing the grid's own origin zeroes the heightfield's x/y anchor —
    // `into_heightfield` subtracts it — which is the convention the seed
    // (`Aurora::seed_site`), the validator's projection and the tessellator
    // all share. See `import_terrain_core`'s header for why this is the only
    // placement the topology can hold today.
    let own_origin = grid.header().origin();
    let surface = grid
        .into_heightfield(own_origin, fill)
        .map_err(|error: DemImportError| error.to_string())?;
    let boundary = tile_boundary(&surface);
    let feature = features.issue();
    let solid = build_terrain_solid(
        topology,
        &shift_heightfield(surface, z_shift),
        &boundary,
        Some(base),
        feature,
        tol,
    )
    .map_err(|error| error.to_string())?;
    let defects = validate_solid(topology, solid, tol);
    if !defects.is_empty() {
        topology.remove_solid(solid);
        return Err(format!(
            "a terrain tile did not validate ({} defect(s)); nothing was imported",
            defects.len()
        ));
    }
    Ok(solid)
}

/// The tile's import boundary: the kept grid's perimeter walked **one sample
/// at a time**, anticlockwise about `+Z`, in the grid's own parameter space
/// (`(0, 0)` at the south-west sample, `x` to `width`, `y` to `depth`). Left
/// open — the builder closes it, corner `n - 1` to corner `0`.
///
/// # Why every sample, and not the four corners of the parameter box
///
/// `build_terrain_solid` checks every boundary chord against the
/// piecewise-bilinear interpolant and refuses `ChordOffSurface` past
/// `Tolerance::join()`, because the validator's edge-on-surface check would
/// then fail the built solid. A chord spanning a whole edge is *linear*,
/// while the surface along that edge is piecewise-linear through every
/// sample on it, so **any** relief on an edge row is deviation. That is not
/// an edge case: it is the shape of every real survey tile, and the
/// four-corner ring this function replaced refused them all. Measured on a
/// 5×4 tile with a rough south edge — `ChordOffSurface { corner: 0,
/// deviation: 2.25 }`, 2.25 m off a 1 m grid (2026-08-16, re-measured
/// 2026-08-17 against this ring). `ImportTerrain` and `importDem` therefore
/// succeeded only on tiles whose edge rows were already within `join` of
/// linear — tame fixtures — and the whole path is wasm-gated, so no host
/// test could see it (D40).
///
/// Between **adjacent** samples the deviation is not small but exactly zero,
/// which is why this ring cannot be refused: restricted to a grid line the
/// bilinear patch is linear in the running coordinate, and the chord's two
/// endpoints are the surface's own samples there, so chord and surface are
/// the same function on the span. The exactness is arithmetic, not tolerance:
/// each corner is `i as f64 * dx`, the identical expression `chord_deviation`
/// solves its cell-boundary crossings against, so no epsilon separates them.
///
/// # Stride, and the far edge
///
/// [`Heightfield::dimensions`] and [`Heightfield::spacing`] are the **kept**
/// grid's, decimation already applied, so the walk lands on kept samples
/// whatever `Stride=` was — the row's requirement, met by construction rather
/// than by arithmetic here. Each side runs `0..last` and stops one short: its
/// end sample is the next side's first corner, so the far edge is included
/// exactly once and no corner is duplicated (a duplicate is `DegenerateEdge`).
///
/// This mirrors `aurora::geometry::seed::terrain_boundary`, which resamples
/// the showcase document's terrain ring the same four-run way for the same
/// reason. It is a mirror rather than a shared call because that function
/// carries the seed profile's own extent, and this module may not add a
/// kernel export; the two must stay in step — a change to the rule belongs
/// in both.
///
/// # Cost
///
/// The ring grows with the perimeter, `2·(cols−1) + 2·(rows−1)` corners, and
/// the builder's ring checks are quadratic in it. Measured (release,
/// 2026-08-17, whole `build_terrain_solid` call): 508 corners / 128² grid
/// 4.4 ms, 2044 / 512² 84 ms, 4092 / 1024² 295 ms, 8188 / 2048² 1.16 s. A
/// one-time import cost, not a frame cost, and the size warning already
/// stands between the user and grids past that.
///
/// # The extension this leaves room for (D12)
///
/// A survey boundary — F9b's non-box import ring — arrives through the same
/// resample-to-the-grid rule, so a per-sample walk is the general mechanism
/// and not a special case for rectangles: the ring source changes, the rule
/// this function encodes does not.
fn tile_boundary(surface: &Heightfield) -> Vec<DVec2> {
    let (dx, dy) = surface.spacing();
    let (cols, rows) = surface.dimensions();
    // `Heightfield` guarantees `cols >= 2` and `rows >= 2`, so both are >= 1.
    let (last_col, last_row) = (cols - 1, rows - 1);
    let width = last_col as f64 * dx;
    let depth = last_row as f64 * dy;
    let mut ring = Vec::with_capacity(2 * (last_col + last_row));
    for i in 0..last_col {
        ring.push(DVec2::new(i as f64 * dx, 0.0));
    }
    for j in 0..last_row {
        ring.push(DVec2::new(width, j as f64 * dy));
    }
    // Back along the north and west sides by INDEX, `(last - i) as f64 * dx`
    // rather than `width - i as f64 * dx`: the two agree for a power-of-two
    // cell size and can differ in the last bit for any other (a 30 m or 2.7 m
    // DEM), and only the index form is bit-identical to the sample coordinates
    // the interpolant and `chord_deviation` are written against.
    for i in 0..last_col {
        ring.push(DVec2::new((last_col - i) as f64 * dx, depth));
    }
    for j in 0..last_row {
        ring.push(DVec2::new(0.0, (last_row - j) as f64 * dy));
    }
    ring
}

/// `cols × rows` decimated by `n`, in `Vec<f64>` bytes — the number the size
/// warning quotes as what a re-run at `Stride=n` would cost. The estimator's
/// own arithmetic, repeated here because the sentence wants the *bytes at
/// that stride*, a number the estimate deliberately does not carry (it names
/// the stride, not its consequence — the consequence is the sentence's job).
fn kept_bytes_at_stride(cols: usize, rows: usize, n: usize) -> u64 {
    let c = cols.div_ceil(n) as u64;
    let r = rows.div_ceil(n) as u64;
    c.saturating_mul(r).saturating_mul(8)
}

/// A byte count as the policy's sentences say it: `64 MB`, `3 GB`.
/// Mebibytes, as the estimate's own `8` is a power of two — the threshold
/// and the grid sizes are both binary, so the words match the arithmetic
/// without a rounding. `pub(super)` since `TOOL-213`: the `ImportTerrain`
/// command's prompt and refusal compose over the same estimates, and one
/// wording keeps the two doors' sentences identical.
pub(super) fn format_bytes(bytes: u64) -> String {
    const GIB: u64 = 1024 * 1024 * 1024;
    if bytes >= GIB {
        format!("{} GB", bytes / GIB)
    } else {
        format!("{} MB", bytes / (1024 * 1024))
    }
}

/// `surface` with every elevation moved by `z_shift` — the datum offset and
/// the document origin's height, applied before the solid is built so the
/// builder, the validator and the tessellator all see model heights.
///
/// Rebuilt through [`Heightfield::new`], which re-checks finiteness: a shift
/// that could produce a non-finite sample (a datum offset of 1e308) is a
/// refusal here rather than a poisoned mesh. The horizontal placement is the
/// surface's own, untouched — map metres are model metres, per TOOL-140.
fn shift_heightfield(surface: Heightfield, z_shift: f64) -> Heightfield {
    let (dx, dy) = surface.spacing();
    let (cols, rows) = surface.dimensions();
    let origin = surface.origin();
    let z: Vec<f64> = surface.elevations().iter().map(|z| z + z_shift).collect();
    Heightfield::new(origin, dx, dy, cols, rows, z).unwrap_or(surface)
}

/// The level whose datum is at or below `elevation`, for `mint_extrusion`'s
/// rule — a terrain seals under the ground, so it belongs to the level its
/// *base* sits on, and ties go to the level itself.
fn level_below(document: &Document, elevation: f64) -> Option<LevelId> {
    if !elevation.is_finite() {
        return None;
    }
    document
        .levels()
        .filter(|(_, level)| level.elevation() <= elevation)
        .max_by(|(_, a), (_, b)| a.compare_by_elevation(b))
        .map(|(id, _)| id)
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
    /// The label is read from the live [`Element`](aurora::model::Element) rather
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

    /// The Schedule panel's rows: the engine's groups, with each level's name
    /// resolved against the document (TOOL-156).
    ///
    /// A thin serialisation of [`aurora::model::document_quantities`] — every
    /// rule (the halving, the opening measure, the grouping) lives in the
    /// pure module, where the host tests reach it; this resolves the display
    /// words and nothing else. The level name is the document's own
    /// (`Level::name`), `None` for the unassigned group, which the panel
    /// labels rather than drops.
    pub(super) fn quantity_rows(&self) -> Vec<QuantityRow> {
        aurora::model::document_quantities(&self.state.document, &self.state.topology)
            .into_iter()
            .map(|group| {
                let level_name = group
                    .level
                    .and_then(|id| self.state.document.level(id))
                    .map(|level| level.name().to_owned());
                QuantityRow::new(&group, level_name)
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

    /// The recipe one `{index, generation}` pair names, or `None` when the
    /// pair names no live entry — or names an authored one, which is the
    /// answer the panel's form is built on: no recipe, no form. `Some` only
    /// when the element is derived and carries one, because the two are the
    /// same state by [`Element::replace_recipe`]'s own rule.
    pub(super) fn recipe_by_handle(&self, index: u32, generation: u32) -> Option<Recipe> {
        self.element_by_handle(index, generation)
            .and_then(|id| self.state.document.element(id))
            .and_then(Element::recipe)
            .cloned()
    }

    /// Swap one derived element's recipe's sweep z and rebuild, taking one
    /// undo record — the panel's parametric edit, in the only shape the model
    /// offers it (`7.3`'s [`Document::replace_recipe`], which restores the
    /// old recipe byte-for-byte on a refusal, so an edit that does not build
    /// leaves the element exactly as it was).
    ///
    /// The sweep x and y are read back off the recipe the element carries:
    /// the form edits *one parameter* — the box's height, which is the z —
    /// and the other two are the recipe's own, never retyped by the chrome.
    /// A `Box`'s sweep is `[0, 0, height]` by construction, so the read-back
    /// is the identity for the one recipe the app mints today; the leaning
    /// wall is `extrude`'s reserved extension, and when it arrives the form
    /// edits the same three fields rather than a new shape.
    ///
    /// Returns `false` for the answers a panel edit can meet: a stale handle,
    /// an element that is not derived (the form should not have been open),
    /// or a recipe with no sweep z to set. The rebuild's own refusal is
    /// logged and also answers `false` — the element is untouched either
    /// way, which is the whole of `7.3`'s guarantee.
    pub(super) fn set_recipe_sweep_z(&mut self, index: u32, generation: u32, z: f64) -> bool {
        if !z.is_finite() {
            log::warn!("aurora: setRecipeParam was passed a non-finite sweep z; nothing rebuilt");
            return false;
        }
        let Some(element) = self.element_by_handle(index, generation) else {
            log::warn!("aurora: setRecipeParam names no live object; nothing rebuilt");
            return false;
        };
        let Some(recipe) = self
            .state
            .document
            .element(element)
            .and_then(Element::recipe)
            .cloned()
        else {
            log::warn!(
                "aurora: setRecipeParam names an authored element, which has no recipe; nothing rebuilt"
            );
            return false;
        };
        let mut sweep = recipe.sweep();
        sweep.z = z;
        let edited = Recipe::extrusion(recipe.feature(), recipe.profile(), sweep);
        match self
            .state
            .document
            .replace_recipe(element, edited, &mut self.state.topology)
        {
            Some(Ok(_)) => {
                // After the change, which is `History::push`'s contract, and
                // the primitive rather than a tool because this edit comes
                // from a panel (`setObjectName`'s pattern, `Delete`'s and
                // `Units`' precedent). One record for the whole edit.
                self.history.push(&self.state);
                // The solid the element carries changed, so the scene's own
                // copy of it must be re-derived: a rebuild is a geometry
                // change, not a display-channel one, and `resync` is the call
                // that rebuilds the meshes a `Snapshot` restore would.
                self.resync();
                true
            }
            // `None` is a dead handle, ruled out by the resolution above;
            // `Some(Err(_))` is the rebuild's own refusal, which `7.3` makes
            // total — the element keeps the recipe and the solid it had, and
            // nothing is recorded, which is the refusal's own shape.
            other => {
                log::warn!(
                    "aurora: setRecipeParam was refused; the element is unchanged: {other:?}"
                );
                false
            }
        }
    }

    /// The property sets one `{index, generation}` pair names, or `None` when
    /// the pair names no live entry — the answer the ObjectPanel's pset editor
    /// is built from (TOOL-455).
    ///
    /// A pull, like every read here (D1): the panel asks after doing something
    /// that could have changed the model, and re-reads rather than caching, so
    /// a stale handle is the same `None` as a malformed one rather than a panic
    /// across the boundary. The sets cross as data — name, key, typed value —
    /// with the magnitudes in the model's own storage (metres), and the
    /// document's display unit beside them so the panel formats a length at
    /// render exactly as `ObjectEntry.detail` does.
    pub(super) fn psets_by_handle(
        &self,
        index: u32,
        generation: u32,
    ) -> Option<Vec<PropertySetSummary>> {
        let element = self.element_by_handle(index, generation)?;
        let element = self.state.document.element(element)?;
        let unit = self.state.document.display_unit();
        Some(
            element
                .property_sets()
                .iter()
                .map(|set| PropertySetSummary::new(set, unit))
                .collect(),
        )
    }

    /// Set one typed property on the element a panel row names — the reserved
    /// sibling call `set_object_name`'s D12 note leaves room for (TOOL-455).
    ///
    /// **The write half of the pset editor**, in `set_object_name`'s exact
    /// shape: address the element by its object handle, set one document fact,
    /// take one undo record *after* the change, gated on the value actually
    /// changing so a re-affirmation costs no Ctrl+Z. The set is created if the
    /// element has none by that name — IFC allows several, and
    /// `Element::property_set_mut` resolves the first. The value arrives
    /// already a [`PropertyValue`]: the boundary constructs the variant the
    /// `kind` names, so the typed-ness `property.rs` guarantees is never a
    /// string parsed here. A `length` magnitude is in **metres**, converted
    /// chrome-side from the display unit — the model stores metres (D8) and
    /// the conversion is the panel's, as it is for every typed length.
    ///
    /// The answer is whether the document changed, with `set_object_name`'s
    /// contract: `true` means an undo record was taken and the chrome should
    /// re-read what a model edit alters. A malformed handle, one naming no
    /// live element, or a value identical to the one held is `false` —
    /// ordinary, for `set_object_name`'s reason: the row the chrome holds can
    /// be one an undo retired since it was drawn.
    pub(super) fn set_element_property(
        &mut self,
        index: u32,
        generation: u32,
        set: &str,
        key: &str,
        value: PropertyValue,
    ) -> bool {
        let Some(element) = self.element_by_handle(index, generation) else {
            log::warn!("aurora: setObjectProperty names no live object; nothing set");
            return false;
        };
        let changed = self
            .state
            .document
            .element_mut(element)
            .is_some_and(|element| {
                if element.property_set(set).is_none() {
                    element.add_property_set(aurora::model::PropertySet::new(set));
                }
                element
                    .property_set_mut(set)
                    .expect("just ensured")
                    .set(key, value.clone())
                    != Some(value)
            });
        if changed {
            // After the change, which is `History::push`'s contract, and the
            // primitive rather than a tool because this edit comes from a
            // panel (`setObjectName`'s pattern, `Delete`'s and `Units`'
            // precedent). No adoption scan and no re-tessellation: a property
            // is not a display channel, exactly as `setObjectName` states —
            // every reader (the IFC/glTF exports, this panel) goes to the
            // element, so there is nothing on screen to re-derive.
            self.history.push(&self.state);
        }
        changed
    }

    /// Run one terrain import to completion: the pipeline, one undo record,
    /// the adoption scan, and the record the chrome shows.
    ///
    /// The wiring [`Aurora::add_solid`] documents for the boundary's other
    /// mint: [`import_terrain_core`] does the work against the four fields
    /// involved, then one [`History::push`] — taken after the change, which
    /// is the primitive's contract — makes the whole import one undo step,
    /// and the adoption scan draws the new element by the same rule as every
    /// other. The command-line flow (`ImportTerrain`, `F9d`) calls this same
    /// method after collecting its answers, so the two routes cannot drift.
    ///
    /// The object the record names is found by [`SolidId`] after the scan,
    /// for `add_solid`'s reason: `sync_scene` drops a solid it cannot
    /// tessellate, and a comparison of two lengths could not tell "this one
    /// failed" from "an unrelated one did".
    pub(super) fn import_terrain(
        &mut self,
        bytes: &[u8],
        import: &TerrainImport,
    ) -> Result<(TerrainSummary, TerrainOutcome), TerrainRefusal> {
        let tol = self.tol;
        let outcome = import_terrain_core(
            &mut self.state.document,
            &mut self.state.topology,
            &mut self.features,
            tol,
            bytes,
            import,
        )?;
        self.history.push(&self.state);
        self.adopt_document_solids();
        // Every tile must have tessellated and drawn — one missing object is
        // the same refusal the single-window path names, because a seam the
        // user can see into is worse than no import. The record's handle is
        // the first tile's, which the doc comment on `TerrainSummary.id`
        // states; the panel lists every tile regardless.
        let mut objects = Vec::with_capacity(outcome.solids.len());
        for &solid in &outcome.solids {
            let object = self
                .solids
                .iter()
                .find(|entry| entry.solid == solid)
                .and_then(|entry| entry.object)
                .ok_or_else(|| {
                    "a terrain tile validated but did not tessellate; nothing is drawn".to_owned()
                })?;
            objects.push(object);
        }
        let summary = TerrainSummary::new(objects[0].into(), &outcome);
        Ok((summary, outcome))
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

#[wasm_bindgen]
impl Aurora {
    /// Build the starter scene, so the viewport is not empty on first load —
    /// and, since `TOOL-414`, so what it shows is a building.
    ///
    /// The shapes are [`aurora::geometry::seed`]'s, in that module's order:
    /// a small flat-roofed house — two storeys of slabs and a roof on two
    /// named levels, wall runs `classify` reads as `Wall` from their
    /// proportions alone, hosting doors and windows, each a `Class=Opening`
    /// void cut through [`mint_extrusion`]'s host-find-and-subtract, then
    /// the `Door`/`Window` filling that adopts the void's own solid — standing
    /// on the flat apron of the `Site`-class terrain solid from the synthetic
    /// heightfield ([`Aurora::seed_site`]). Everything sweeps through
    /// [`Aurora::add_solid`] — the same minting path the drawing tools take,
    /// `Class=`/`Name=` spelled exactly as a user could type them — except
    /// the terrain, which mirrors the DEM import's own `Site` mint (there is
    /// no footprint to sweep).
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
    /// **The returned ids are the drawn objects in document-element order,
    /// one per drawn solid** — a door or window shares its opening's solid
    /// (that is `fill_opening`'s contract), so the pair crosses as one
    /// handle. A seed shape is fixed, validated data — the host gate rebuilds
    /// the plates, the hosted runs and the terrain — so a refusal here is a
    /// kernel disagreement rather than bad input, and it stops the scene at
    /// the shape that failed (palette and all): the reason is logged by the
    /// mint that refused, and what was built up to it still crosses.
    pub fn seed(&self) -> Vec<ObjectHandle> {
        self.seed_levels();

        let named = |name: &str| {
            let mut options = ElementOptions::default();
            options.set(ElementOptions::NAME, Some(name));
            options
        };
        let classed = |class: &str, name: &str| {
            let mut options = named(name);
            options.set(ElementOptions::CLASS, Some(class));
            options
        };

        // A `(x, y, z, w, d, h)` box constant through the one minting path —
        // `classify` (D50) reads the walls as `Wall` and the slabs as `Slab`
        // from their proportions, so only the roof and the openings force a
        // class: a roof is a function, not a shape, and the openings force
        // theirs as `OpeningTool` does.
        let add_box = |label: &str,
                       c: (f64, f64, f64, f64, f64, f64),
                       options: &ElementOptions|
         -> Option<ObjectHandle> {
            let (x, y, z, width, depth, height) = c;
            let ring = box_ring(x, y, z, width, depth);
            self.add_solid(label, &ring, height, options)
        };

        // The floors, lowest first, then the ground storey, the upper storey
        // and the roof — a refusal stops the scene at the shape that failed
        // (palette and all): the reason is logged by the mint that refused,
        // and what was built up to it still crosses.
        if add_box("ground slab", seed::GROUND_SLAB, &named("Ground slab")).is_none()
            || add_box("upper slab", seed::UPPER_SLAB, &named("Upper slab")).is_none()
        {
            return self.seed_handles();
        }

        // Every wall mints unclassed: the proportions are the demonstration
        // (`crate::geometry::seed#The scene`).
        for (label, c, name) in [
            (
                "south ground wall",
                seed::SOUTH_WALL_GROUND,
                "South wall, ground",
            ),
            (
                "north ground wall",
                seed::NORTH_WALL_GROUND,
                "North wall, ground",
            ),
            ("west gable, ground", seed::WEST_WALL_GROUND, "West gable"),
            ("east gable, ground", seed::EAST_WALL_GROUND, "East gable"),
            (
                "living partition",
                seed::INTERIOR_WALL_SOUTH,
                "Living partition",
            ),
            (
                "kitchen partition",
                seed::INTERIOR_WALL_NORTH,
                "Kitchen partition",
            ),
        ] {
            if add_box(label, c, &named(name)).is_none() {
                return self.seed_handles();
            }
        }

        // Each opening mints the void first and its filling second,
        // `OpeningTool`'s own order — the filling's cover-probe then finds
        // exactly the fresh, unfilled void, and the host is cut exactly once,
        // by the void's mint.
        for (void_label, c, void_name, fill_class, fill_name) in [
            (
                "entry door opening",
                seed::ENTRY_DOOR,
                "Entry opening",
                "Door",
                "Entry door",
            ),
            (
                "garden door opening",
                seed::GARDEN_DOOR,
                "Garden opening",
                "Door",
                "Garden door",
            ),
            (
                "kitchen window opening",
                seed::KITCHEN_WINDOW,
                "Kitchen opening",
                "Window",
                "Kitchen window",
            ),
            (
                "bedroom window opening",
                seed::BEDROOM_WINDOW,
                "Bedroom opening",
                "Window",
                "Bedroom window",
            ),
        ] {
            if add_box(void_label, c, &classed("Opening", void_name)).is_none()
                || add_box(fill_name, c, &classed(fill_class, fill_name)).is_none()
            {
                return self.seed_handles();
            }
        }
        for (i, c) in seed::LIVING_WINDOWS.iter().enumerate() {
            let void = format!("Living opening {}", i + 1);
            let fill = format!("Living window {}", i + 1);
            if add_box("living window opening", *c, &classed("Opening", &void)).is_none()
                || add_box("living window", *c, &classed("Window", &fill)).is_none()
            {
                return self.seed_handles();
            }
        }
        for (i, c) in seed::INTERIOR_DOORS.iter().enumerate() {
            let void = format!("Interior opening {}", i + 1);
            let fill = format!("Interior door {}", i + 1);
            if add_box("interior door opening", *c, &classed("Opening", &void)).is_none()
                || add_box("interior door", *c, &classed("Door", &fill)).is_none()
            {
                return self.seed_handles();
            }
        }

        for (label, c, name) in [
            (
                "south upper wall",
                seed::SOUTH_WALL_UPPER,
                "South wall, upper",
            ),
            (
                "north upper wall",
                seed::NORTH_WALL_UPPER,
                "North wall, upper",
            ),
            (
                "west gable, upper",
                seed::WEST_WALL_UPPER,
                "West gable, upper",
            ),
            (
                "east gable, upper",
                seed::EAST_WALL_UPPER,
                "East gable, upper",
            ),
            (
                "interior wall, upper",
                seed::INTERIOR_WALL_UPPER,
                "Upper partition",
            ),
        ] {
            if add_box(label, c, &named(name)).is_none() {
                return self.seed_handles();
            }
        }
        if add_box(
            "landing window opening",
            seed::LANDING_WINDOW,
            &classed("Opening", "Landing opening"),
        )
        .is_none()
            || add_box(
                "landing window",
                seed::LANDING_WINDOW,
                &classed("Window", "Landing window"),
            )
            .is_none()
        {
            return self.seed_handles();
        }
        for (i, c) in seed::UPPER_BEDROOM_WINDOWS.iter().enumerate() {
            let void = format!("Upper bedroom opening {}", i + 1);
            let fill = format!("Upper bedroom window {}", i + 1);
            if add_box(
                "upper bedroom window opening",
                *c,
                &classed("Opening", &void),
            )
            .is_none()
                || add_box("upper bedroom window", *c, &classed("Window", &fill)).is_none()
            {
                return self.seed_handles();
            }
        }

        // The roof forces its class — a flat slab classifies `Slab`, and a
        // roof is a function, not a shape `classify` can see.
        if add_box("roof", seed::ROOF_SLAB, &classed("Roof", "Roof")).is_none() {
            return self.seed_handles();
        }

        if self.seed_site().is_none() {
            return self.seed_handles();
        }

        self.seed_palette();
        self.seed_handles()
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
    /// A fresh [`Topology`](aurora::kernel::topo::Topology) reissues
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

    /// The Schedule panel's table: every element's measured quantities,
    /// grouped by class and level (TOOL-156).
    ///
    /// **A pull, like every other read here (D1), and the same one the object
    /// list makes** — the chrome asks after every model change, on
    /// `document_revision`, never per frame (invariant 6). The engine is
    /// [`aurora::model::document_quantities`]: measured on read off the solid,
    /// so the numbers and the model cannot disagree, and nothing here keys a
    /// cache — a `SolidId`-keyed one is the known rewrite the row's brief
    /// forbids (Phase 7 regen kills those handles), and measured-on-read is
    /// what makes undo, redo and a load free.
    ///
    /// The level's *name* crosses rather than its handle: the panel groups
    /// and labels by it, and matching a `LevelId` back across the boundary
    /// would be a second resolution for a word the document already holds.
    /// Magnitudes cross in metres/m²/m³ as the engine measures them — the
    /// display unit is the chrome's to apply, as it is for
    /// `ObjectSummary.extent`.
    #[wasm_bindgen(js_name = documentQuantities)]
    pub fn document_quantities(&self) -> Vec<QuantityRow> {
        self.inner.borrow().quantity_rows()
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

    /// The recipe one panel row's element carries, or `null` when it is
    /// authored — the answer the ObjectPanel's parametric form is built from
    /// (TOOL-155).
    ///
    /// **A pull, like every read here (D1).** The panel asks after doing
    /// something that could have changed the model — a selection, an edit, an
    /// undo — and `null` and a summary are equally answers: `null` is
    /// "authored, so there is nothing to edit", which is why the form renders
    /// only when this returns a value, and a malformed or stale handle is the
    /// same `null` rather than a panic across the boundary.
    ///
    /// The summary crosses with the recipe's own fields and nothing else:
    /// the operation word, the sweep vector, the profile's source word. A
    /// second recipe variant arrives with a new `op` beside it and a form in
    /// the chrome, not a redesign of this call — additive, as D12 requires.
    #[wasm_bindgen(js_name = recipeOf)]
    pub fn recipe_of(&self, id: ObjectHandle) -> Option<RecipeSummary> {
        let (index, generation) = handle_parts(&id)?;
        self.inner
            .borrow()
            .recipe_by_handle(index, generation)
            .as_ref()
            .map(RecipeSummary::new)
    }

    /// Set one parameter of the recipe one panel row's element carries —
    /// today the sweep's z, which is a parametric box's height — and rebuild
    /// the solid under the same element, as exactly one undo record
    /// (TOOL-155).
    ///
    /// **The write half of the pair.** The form edits one named field of the
    /// recipe, never the whole recipe as free text: the chrome reads the
    /// sweep x and y back off the recipe and sets only the z, so the shape
    /// the edit arrives in is the shape a second recipe variant edits — a
    /// form over named fields, not a re-mint (the row's own D12 rule).
    ///
    /// `true` means the rebuild landed and the chrome should re-read what a
    /// model edit alters: the panel's own fields, the dirty flag, the
    /// autosave clock. `false` — a stale handle, an authored element, a
    /// non-finite z, or the rebuild's own refusal — leaves the element
    /// exactly as it was, which is `7.3`'s total-refusal guarantee asserted
    /// from the panel path: a refusal restores the old recipe byte-for-byte,
    /// and nothing is recorded.
    ///
    /// Refuses while a command is running, for [`App::refuse_while_running`]'s
    /// reason: a parametric edit that landed under a half-answered `Box`
    /// would take its undo record in the middle of the command's own.
    #[wasm_bindgen(js_name = setRecipeParam)]
    pub fn set_recipe_param(&self, id: ObjectHandle, z: f64) -> Result<bool, JsValue> {
        let Some((index, generation)) = handle_parts(&id) else {
            log::warn!("aurora: setRecipeParam was passed something that is not an object handle");
            return Ok(false);
        };
        let mut app = self.inner.borrow_mut();
        app.refuse_while_running().map_err(super::js_error)?;
        Ok(app.set_recipe_sweep_z(index, generation, z))
    }

    /// The property sets one panel row's element carries, or `null` when the
    /// handle names no live element — the answer the ObjectPanel's pset editor
    /// is built from (TOOL-455).
    ///
    /// **A pull, like every read here (D1).** The panel asks after doing
    /// something that could have changed the model — a selection, an edit, an
    /// undo — and re-reads rather than caching, so `null` (a stale handle) and
    /// an empty list (no sets yet) are equally answers, never a panic across
    /// the boundary. The sets cross as data — name, key, and each value's kind
    /// plus magnitude in metres — never a pre-formatted string, so the panel
    /// renders the right field for the kind and converts a length at render
    /// against the display unit, exactly as `ObjectEntry.detail` does.
    #[wasm_bindgen(js_name = psetsOf)]
    pub fn psets_of(&self, id: ObjectHandle) -> Option<Vec<PropertySetSummary>> {
        let (index, generation) = handle_parts(&id)?;
        self.inner.borrow().psets_by_handle(index, generation)
    }

    /// Set one typed property on the element a panel row names, taking exactly
    /// one undo record (TOOL-455) — the reserved sibling call
    /// [`Aurora::set_object_name`]'s D12 note leaves room for.
    ///
    /// **The write the pset editor makes.** `kind` names the
    /// [`PropertyValue`] variant — `"text"`, `"boolean"` or `"length"` today —
    /// and `value` is its payload: the text, `"true"`/`"false"`, or the length
    /// **in metres** (the chrome converts from the display unit before
    /// calling, as it does for every typed length). The boundary constructs
    /// the variant, so the typed-ness `property.rs` guarantees is never a
    /// string coerced here — a `"length"` with a non-numeric payload, or a
    /// `kind` nothing knows, is refused with the reason logged and `false`,
    /// never a best guess.
    ///
    /// `true` means the document changed and the chrome should re-read what a
    /// model edit alters (the panel's own pull, the dirty flag, the autosave
    /// clock). `false` — a stale handle, a re-affirmation of the value already
    /// held, or a malformed payload — writes nothing and records nothing.
    ///
    /// Refuses while a command is running, for [`App::refuse_while_running`]'s
    /// reason: an edit that landed under a half-answered command would take
    /// its undo record in the middle of the command's own.
    #[wasm_bindgen(js_name = setObjectProperty)]
    pub fn set_object_property(
        &self,
        id: ObjectHandle,
        set: &str,
        key: &str,
        kind: &str,
        value: &str,
    ) -> Result<bool, JsValue> {
        let Some((index, generation)) = handle_parts(&id) else {
            log::warn!(
                "aurora: setObjectProperty was passed something that is not an object handle"
            );
            return Ok(false);
        };
        let parsed = match kind {
            "text" => Some(PropertyValue::text(value)),
            "boolean" => match value {
                "true" => Some(PropertyValue::boolean(true)),
                "false" => Some(PropertyValue::boolean(false)),
                _ => None,
            },
            // The payload is in metres, converted chrome-side from the display
            // unit — the model stores metres (D8) and the conversion is the
            // panel's. `PropertyValue::length` refuses a non-finite, which is
            // the `None` arm below.
            "length" => value.parse::<f64>().ok().and_then(PropertyValue::length),
            _ => None,
        };
        let Some(parsed) = parsed else {
            log::warn!(
                "aurora: setObjectProperty got kind `{kind}` with payload `{value}`; nothing set"
            );
            return Ok(false);
        };
        let mut app = self.inner.borrow_mut();
        app.refuse_while_running().map_err(super::js_error)?;
        Ok(app.set_element_property(index, generation, set, key, parsed))
    }

    /// Import `bytes` as a DEM, minting one `Site` element whose solid is the
    /// terrain the grid carries (`F9d`).
    ///
    /// **The user-facing whole of the terrain pipeline.** F9b reads the bytes,
    /// TOOL-140 places the window (the georef's position, or the window's own
    /// corner), F9c's rule resolves the datum — a mismatch throws, both datums
    /// named — F9a's surface takes the grid with its nodata filled (sea level
    /// by default), and TOOL-137 builds the solid, which `validate_solid`
    /// gates exactly as [`Aurora::add_solid`] gates an extrusion. The element
    /// mints as [`ElementClass::Site`] with
    /// [`Provenance::Authored`](aurora::model::Provenance::Authored) — D88
    /// settled the provenance question: the user owns the geometry directly,
    /// and the D25 story lives in the record below, not in a third door.
    ///
    /// **What comes back is the record** ([`TerrainSummary`]): the element's
    /// handle, the kept grid's shape, the fill count and elevation, the datum
    /// the import proceeded under (`null` when neither the caller nor the
    /// document declared one — the chrome says so out loud), the offset
    /// applied, the base the solid sealed at, and the map window in the
    /// grid's own easting/northing.
    ///
    /// Every refusal throws a JavaScript `Error` carrying the refusal's own
    /// text — an unreadable file, a datum mismatch, a window outside the D8
    /// domain, a boundary the terrain builder cannot stand behind — and
    /// leaves the document untouched: the parse, the placement and the
    /// validation all resolve before the topology's change joins the
    /// document. Refused while a command is running, for
    /// [`App::refuse_while_running`]'s reason. One undo record for the whole
    /// import, the rule PERSISTENCE.md §6.5 states for importers.
    ///
    /// The whole grid at full resolution, sea-level fill, one metre of pad:
    /// the command-line flow (`ImportTerrain`) is the route that asks the
    /// questions — a window, a stride, a datum, a base — and it arrives
    /// through the same [`App::import_terrain`], so the two doors cannot
    /// drift. An options argument is the room D12 leaves here (a caller that
    /// already knows the window passes it rather than growing a second
    /// import), and it is deliberately not built: no caller has it today.
    #[wasm_bindgen(js_name = importDem)]
    pub fn import_dem(&self, bytes: &[u8]) -> Result<TerrainSummary, JsValue> {
        let mut app = self.inner.borrow_mut();
        app.refuse_while_running().map_err(super::js_error)?;
        app.import_terrain(bytes, &TerrainImport::default())
            .map(|(summary, _)| summary)
            .map_err(super::js_error)
    }

    /// Sweep `footprint` vertically by `height`, put the result in the document
    /// as one typed element, and draw it.
    ///
    /// **The same minting path the drawing tools take** — [`mint_extrusion`]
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

    /// The two named levels a new document opens with (`TOOL-365`):
    /// [`aurora::geometry::seed::LEVELS`], added before any mint so every
    /// shape resolves its storey through the ordinary `level_below` rule.
    ///
    /// Direct document writes with no history push of their own: in the
    /// [`Aurora::new_document`] route the whole seed is the ring's floor, and
    /// a bare-`seed()` caller (the perf harness) has no ring worth guarding.
    fn seed_levels(&self) {
        let mut borrow = self.inner.borrow_mut();
        let app = &mut *borrow;
        for (name, elevation) in seed::LEVELS {
            // `Level::new` refuses only a non-finite elevation, which a seed
            // constant is not; skipping is still the honest degradation.
            let Some(level) = Level::new(name, elevation) else {
                continue;
            };
            app.state.document.add_level(level);
        }
    }

    /// Mint the seed terrain: [`aurora::geometry::seed`]'s synthetic
    /// heightfield as one `Site` element (`TOOL-365`).
    ///
    /// The mirror of `import_terrain_core`'s per-tile mint — grid to
    /// [`build_terrain_solid`] over the resampled boundary ring, the
    /// `validate_solid` gate with removal on defects, then the `Site`
    /// element with the D49 placement — because there is no footprint to
    /// sweep through [`mint_extrusion`]: `classify` never answers `Site`
    /// (TOOL-135), and terrain arrives as a `Site` minted directly. The grid
    /// origin stays `(0, 0, 0)`: a topology-resident heightfield's parameter
    /// space is model `(x, y)` (see `geometry::seed`'s module notes — a
    /// nonzero x/y origin fails validation, measured).
    fn seed_site(&self) -> Option<ObjectHandle> {
        let mut borrow = self.inner.borrow_mut();
        let app = &mut *borrow;
        let tol = app.tol;

        let cols = seed::TERRAIN_X_PROFILE.len();
        let rows = seed::TERRAIN_Y_PROFILE.len();
        let Some(grid) = Heightfield::new(
            DVec3::ZERO,
            seed::TERRAIN_SPACING,
            seed::TERRAIN_SPACING,
            cols,
            rows,
            seed::terrain_heights(),
        ) else {
            log::warn!("aurora: the seed terrain grid is not constructible; no terrain seeded");
            return None;
        };
        let ring: Vec<DVec2> = seed::terrain_boundary()
            .into_iter()
            .map(|(x, y)| DVec2::new(x, y))
            .collect();

        let feature = app.features.issue();
        let solid = match build_terrain_solid(
            &mut app.state.topology,
            &grid,
            &ring,
            Some(seed::TERRAIN_BASE_Z),
            feature,
            &tol,
        ) {
            Ok(solid) => solid,
            Err(err) => {
                log::warn!("aurora: refusing to seed the terrain: {err}");
                return None;
            }
        };
        let defects = validate_solid(&app.state.topology, solid, &tol);
        if !defects.is_empty() {
            app.state.topology.remove_solid(solid);
            log::warn!(
                "aurora: the seed terrain did not validate ({} defect(s)); no terrain seeded",
                defects.len()
            );
            return None;
        }

        // The `Site` element, exactly as the DEM import mints one: levelled
        // by its sealed base (below "Level 1", so unlevelled today), the D49
        // placement rule applied to that answer.
        let level = level_below(&app.state.document, seed::TERRAIN_BASE_Z);
        let placement = placement_on(&app.state.document, level);
        let element = app.state.document.add_element(ElementClass::Site);
        app.state.document.assign_level(element, level);
        let wired = app
            .state
            .document
            .element_mut(element)
            .is_some_and(|element| {
                element.set_placement(placement);
                element.set_name(Some("Site".to_owned()));
                element.set_solid(Some(solid)).is_ok()
            });
        debug_assert!(
            wired,
            "add_element just issued this id and mints an Authored element"
        );

        // `add_solid`'s own tail: record after the change, draw by the same
        // scan as every completed command, and answer with the drawn object.
        app.history.push(&app.state);
        app.adopt_document_solids();
        let object = app
            .solids
            .iter()
            .find(|entry| entry.solid == solid)
            .and_then(|entry| entry.object)?;
        Some(object.into())
    }

    /// Colour the seed's elements (`TOOL-365`, extended for the house in
    /// `TOOL-414`): a muted palette so the first-load scene reads as a
    /// building — walls, slabs, roof, doors, windows and ground as distinct
    /// materials — rather than grey prisms.
    ///
    /// Keyed by **class**, on the names the seed just set — element ids do
    /// not survive a wall's re-seat under its opening cuts, names do, and a
    /// class-keyed table needs no entry per element (the openings stay
    /// uncoloured: a void is not a material). The name guards keep the
    /// palette the seed's own: `seed()` is also the perf harness's call, on
    /// a document that may already hold drawn work, and a class a *user*
    /// minted is not the seed's to recolour. Batched as one history push +
    /// one adoption scan (the per-element [`Aurora::set_object_color`] would
    /// pay both per colour). sRGB bytes, [`Element::set_color_override`]'s
    /// own encoding.
    fn seed_palette(&self) {
        const SITE: [u8; 4] = [126, 148, 108, 255];
        const WALL: [u8; 4] = [226, 220, 208, 255];
        const SLAB: [u8; 4] = [172, 164, 152, 255];
        const ROOF: [u8; 4] = [112, 116, 122, 255];
        const DOOR: [u8; 4] = [148, 106, 68, 255];
        const WINDOW: [u8; 4] = [136, 178, 212, 255];
        let mut borrow = self.inner.borrow_mut();
        let app = &mut *borrow;
        let targets: Vec<(ElementId, [u8; 4])> = app
            .state
            .document
            .elements()
            .filter_map(|(id, element)| {
                let name = element.name()?;
                let seed_wall = name.ends_with("gable")
                    || name.ends_with("gable, upper")
                    || name.contains("wall")
                    || name.contains("partition");
                let color = match element.class() {
                    ElementClass::Site if name == "Site" => SITE,
                    ElementClass::Wall if seed_wall => WALL,
                    ElementClass::Slab if name.ends_with("slab") => SLAB,
                    ElementClass::Roof if name == "Roof" => ROOF,
                    ElementClass::Door if name.ends_with("door") => DOOR,
                    ElementClass::Window if name.ends_with("window") => WINDOW,
                    _ => return None,
                };
                (element.color_override() != Some(color)).then_some((id, color))
            })
            .collect();
        if targets.is_empty() {
            return;
        }
        for (id, color) in targets {
            if let Some(element) = app.state.document.element_mut(id) {
                element.set_color_override(Some(color));
            }
        }
        app.history.push(&app.state);
        app.adopt_document_solids();
    }

    /// The drawn seed, as handles: every document element's solid in element
    /// order, one handle per drawn **solid** (`TOOL-365`).
    ///
    /// The dedup is the door/window contract showing through: a filling
    /// element shares its opening's solid (`fill_opening` swaps it in), so
    /// the pair is one drawn object and crosses once. Walked from the
    /// document rather than accumulated per mint because the wall's own
    /// solid is re-seated by each opening cut — a handle taken at its mint
    /// names a solid that no longer exists.
    fn seed_handles(&self) -> Vec<ObjectHandle> {
        let borrow = self.inner.borrow();
        let app = &*borrow;
        let mut seen: Vec<ObjectId> = Vec::new();
        let mut ids = Vec::new();
        for (_, element) in app.state.document.elements() {
            let Some(solid) = element.solid() else {
                continue;
            };
            let Some(object) = app
                .solids
                .iter()
                .find(|entry| entry.solid == solid)
                .and_then(|entry| entry.object)
            else {
                continue;
            };
            if seen.contains(&object) {
                continue;
            }
            seen.push(object);
            ids.push(object.into());
        }
        ids
    }
}
