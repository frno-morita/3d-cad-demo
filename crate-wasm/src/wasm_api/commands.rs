//! The command line, the registry behind it, and the commands the app performs
//! itself.
//!
//! # The command line: one [`Session`], and the caller drives it (`1.3`)
//!
//! [`commandInput`](Aurora::command_input), [`commandKey`](Aurora::command_key)
//! and [`commandState`](Aurora::command_state) are the whole of Phase 1's
//! boundary. The [`App`] holds **one** [`Session`] over **one** [`Registry`],
//! built by [`command_registry`] — the app's only one, with the
//! `#[cfg(test)]` fixtures inside `command/` being nothing of the sort. Since
//! `TOOL-289` the alias plan and reservations half of that build is the
//! kernel's [`apply_alias_plan_and_reservations`], so a headless consumer
//! builds the same table rather than a copy.
//!
//! Three properties, each of which is a decision made elsewhere and honoured
//! here rather than re-taken:
//!
//! * **The UI pulls; Rust never pushes.** There is no channel into JS (**D1**),
//!   so every export here hands back a [`PromptState`] the caller asked for.
//!   `commandInput` returning one is still a pull — it saves the round trip the
//!   widget would otherwise make immediately — and `commandState` exists for the
//!   read that follows no input, which is what the widget renders on mount.
//! * **The session is a coroutine this file advances.** `command/session.rs`
//!   says so: `handle` reports what happened and the *caller* decides whether to
//!   `ask` again or to `finish`. [`App::dispatch`] is that caller.
//! * **The undo record is taken here, never in `Session::finish`.** `1.2` proved
//!   it cannot be taken there — `finish` also runs from inside `handle`, so a
//!   snapshot taken in it predates the command's own effect. Every reply goes
//!   through [`History::record`], which takes a record for a completion and none
//!   for anything else, so the rule lives in one place and there is no call to
//!   forget.
//!
//! # Spending a record: [`undo`](Aurora::undo) and [`redo`](Aurora::redo) (`1.5`)
//!
//! The ring had taken a record per completed command since `1.2` and nothing
//! could spend one, so Ctrl+Z did nothing at all. Two exports close that, and
//! three rules around them are this file's rather than `History`'s:
//!
//! * **What a restore invalidates is derived state, and all of it goes**
//!   ([`App::resync`]). A restored [`Snapshot`] restores the topology's arena
//!   slots and generations, so a later mint reuses a [`SolidId`] the undone
//!   solid held — which makes both mesh caches, CPU and GPU, wrong rather than
//!   merely stale.
//! * **A running command refuses.** See [`App::rewind`]; `Polyline` already
//!   spells `Undo` as a prompt keyword meaning something else.
//! * **One caller-driven path still rebases the ring** ([`App::rebase_history`]):
//!   [`clearObjects`](Aurora::clear_objects) changes `state.topology` without
//!   taking a record, so the ring's floor would otherwise predate solids
//!   [`App::solids`] still holds. It is the only one left — the `add_*`
//!   boundary has taken a [`History::push`] since `F4c`, and `2.5`'s performed
//!   commands (`Delete`, `Hide`, `Show`, and the typed `Undo`/`Redo` that share
//!   [`App::rewind`] with the exports below) follow that pattern rather than
//!   this one.
//!
//! What is deliberately **not** here: no autocomplete, no line history, no
//! clickable option chips. Those are affordances over `PromptState` and belong
//! to the widget, not to the boundary.
//!
//! # A performed command that produces model state: `Level` (`1.8`)
//!
//! Most of what [`App::perform`] carries out moves the camera, the selection or
//! the undo ring. Two commands change the [`Document`] itself, and both are
//! here rather than in `command/tools/` because a [`Tool`](aurora::command::tools::Tool)
//! is a geometry pipeline — begin, ask, commit a solid — and neither of these
//! builds one: `Units` sets a document field, and `Level` adds a datum to the
//! document's level arena.
//!
//! `Level` is the *producer* the model had been missing since `0.6`:
//! `Document::add_level` had no caller outside its own tests, so `Level=Ground`
//! on a `Box` could only ever resolve against an empty list. It asks two
//! questions ([`App::ask_level`], [`App::ask_level_elevation`]), takes the name
//! from a `Name=` option because a [`Prompt`] cannot ask for free text, and
//! adds the level with one [`History::push`] — the `F4c` pattern every
//! non-tool document change here follows.
//!
//! **The registry and the performed commands are one file on purpose**
//! (`TOOL-64`). [`command_registry`] is the only place a name becomes
//! reachable, and [`App::perform`] is the only place a performed name becomes
//! behaviour; a name registered in one file and matched in another is a command
//! the user can start and the app cannot answer, which is the failure the
//! `const` names below already exist to prevent.

use std::collections::BTreeSet;

use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

use crate::scene::ObjectId;
use aurora::command::history::{History, HistoryError};
use aurora::command::registry::{CommandId, CommandSpec, Registry};
use aurora::command::session::{Answer, CommandEvent, Expect, Prompt, Reply};
use aurora::command::tools::{
    apply_alias_plan_and_reservations, BoxTool, CPlaneTool, Circle, ContourLabelTool, CopyTool,
    Distance, Door, Drape, Effect, Extend, ExtrudeCrv, LevelTool, Line, MoveTool, Offset, Outcome,
    Polyline, RecipeEditTool, Rectangle, RotateTool, Selection, SetPropertyTool, ToolContext,
    ToolRunner, Trim, WallTool, Window,
};
use aurora::kernel::topo::{SolidId, Surface};
use aurora::model::{
    Document, DrawnCurveId, ElementId, Level, MapConversion, ProjectedCrs, Unit, VerticalDatum,
};
use aurora::persist::NodataFill;

use super::app::{App, Aurora};
use super::mirrors::{PromptKey, PromptState};
use super::objects::{format_bytes, TerrainImport, TerrainOutcome};
use super::pointer::SelectOp;

use glam::DVec3;

/// Every solid the document's elements reference, as a set.
///
/// [`App::delete_selection`]'s before-and-after read: the difference across a
/// removal is exactly what that removal orphaned, cascaded openings included,
/// while a solid still referenced by *any* surviving element — two elements may
/// name one solid — is in both sets and therefore kept.
fn referenced_solids(document: &Document) -> BTreeSet<SolidId> {
    document
        .elements()
        .filter_map(|(_, element)| element.solid())
        .collect()
}

/// The five answers `SiteLocation` is collecting, held between its prompts
/// (`F7b`).
///
/// **A struct rather than five fields**, because the five are one value with one
/// invariant: they are collected in a fixed order, and `collected` is the only
/// read the command makes of "how far through am I". `Copy` so the whole thing
/// is cleared by assigning `SiteScratch::default()` when the command starts —
/// one assignment, and no path can carry a previous run's easting into this
/// one's scale.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct SiteScratch {
    /// Easting of the model origin, in metres.
    easting: Option<f64>,
    /// Northing of the model origin, in metres.
    northing: Option<f64>,
    /// Height of the model origin above the datum, in metres.
    height: Option<f64>,
    /// Rotation from grid east to the model's +X, in degrees. Optional.
    rotation: Option<f64>,
    /// Scale of the map grid. Optional.
    scale: Option<f64>,
}

impl SiteScratch {
    /// How many answers have been collected, which is which question the next
    /// one belongs to. The count is the state: the questions come in a fixed
    /// order, so "the easting is in" and "one answer is in" are the same fact.
    fn collected(&self) -> usize {
        [
            self.easting,
            self.northing,
            self.height,
            self.rotation,
            self.scale,
        ]
        .iter()
        .filter(|value| value.is_some())
        .count()
    }
}

/// The bytes and grid facts a running `ImportTerrain` is holding between its
/// first answer and its placement (`F9d`).
///
/// **A thread-local rather than an `App` field, for [`Before`]'s precedent one
/// struct down:** `App` lives in `wasm_api/app.rs`, which this row does not
/// own, and `commands.rs` is exactly where `Before` — the other "state the
/// command layer alone reads" — was put for the same reason. One command runs
/// at a time (the session is modal), so a single cell is the whole of the
/// contention story; an Escape drops the command and `ask_import_terrain`
/// overwrites the cell on the next start, so no path carries one run's bytes
/// into the next.
///
/// Not in the session, for [`SiteScratch`]'s reason: the session is the parser
/// and the prompt, and bytes it was never asked to remember are not its
/// business. Not a `Vec<u8>` field beside `site_scratch` on `App` either — a
/// Stockholm window is megabytes, and the app's own struct is not where a
/// command parks a file.
struct TerrainScratch {
    /// The DEM bytes the chrome read, consumed by the placement.
    bytes: Vec<u8>,
    /// The `.prj` sidecar's bytes beside them, when the chrome read one
    /// (task `TOOL-143`) — the grid family's horizontal-CRS declaration,
    /// delivered through its own export because a prompt cannot carry a
    /// file either.
    prj: Option<Vec<u8>>,
    /// The grid's declared south-west corner and far edge, shown so the user
    /// places a `Window=` against the file's own numbers rather than a guess.
    sw: (f64, f64),
    /// See `sw`.
    ne: (f64, f64),
    /// The full-resolution sample counts, for the stride question's message.
    dims: (usize, usize),
    /// The file's own cell size in metres (`TOOL-213`): the prompt states it
    /// so the full-resolution cost the guard names reads against the grid's
    /// own postings, and the decimated cell (`n × cell`) is what a typed
    /// `Stride=n` buys.
    cell: f64,
    /// The CRS name the sidecar declared, when it declared one — read at the
    /// door so the prompt can say what the file claims to be.
    crs: Option<String>,
    /// The window corners picked so far, model points — empty until the first
    /// pick, one entry until the second, which places.
    corners: Vec<DVec3>,
}

thread_local! {
    /// The one running import's scratch — see [`TerrainScratch`].
    static TERRAIN_SCRATCH: std::cell::RefCell<Option<TerrainScratch>> = const { std::cell::RefCell::new(None) };

    /// The contour a `ContourLabel` click picked, told to the tool on the way
    /// to its answer (`TOOL-262`): the curve under the click and the point on
    /// it. Written by `pointer.rs`'s click, read by [`App::answer`] as it
    /// hands the answer over — the one turn the pick lives, so a pick from an
    /// earlier command can never reach a later one.
    ///
    /// **A thread-local rather than an `App` field, for [`TerrainScratch`]'s
    /// precedent one struct up:** `App` lives in `wasm_api/app.rs`, which this
    /// row does not own, and the pick is state the command layer hands to its
    /// tool — the same "state the command layer alone owns" shape
    /// `TerrainScratch` is. Not in the session, for [`SiteScratch`]'s reason:
    /// the session is the parser and the prompt, and a pick it was never
    /// asked to remember is not its business.
    static CONTOUR_PICK: std::cell::RefCell<Option<(DrawnCurveId, glam::DVec3)>> =
        const { std::cell::RefCell::new(None) };

    /// The host element a `Door`/`Window` click picked, told to the tool on
    /// the way to its answer (`TOOL-215`): the element under the click and
    /// the click's world point. The same one-turn shape as `CONTOUR_PICK`
    /// above, for the same reason — the pick is state the command layer
    /// hands to its tool, and `App` lives in a file this row does not own.
    static HOST_PICK: std::cell::RefCell<Option<(ElementId, glam::DVec3)>> =
        const { std::cell::RefCell::new(None) };
}

/// Record the contour a click picked (`TOOL-262`). `pointer.rs` calls this as
/// it answers a `ContourLabel` prompt; the pick lives the one turn to
/// [`App::answer`], which hands it to the tool.
pub(super) fn set_contour_pick(curve: DrawnCurveId, at: glam::DVec3) {
    CONTOUR_PICK.with(|pick| *pick.borrow_mut() = Some((curve, at)));
}

/// Take the recorded contour pick, leaving none (`TOOL-262`). Read once, by
/// [`App::answer`], so a pick cannot outlive the answer it was recorded for.
fn take_contour_pick() -> Option<(DrawnCurveId, glam::DVec3)> {
    CONTOUR_PICK.with(|pick| pick.borrow_mut().take())
}

/// Record the host element a click picked (`TOOL-215`). `pointer.rs` calls
/// this as it answers a `Door`/`Window` host prompt; the pick lives the one
/// turn to [`App::answer`], which hands it to the tool.
pub(super) fn set_host_pick(element: ElementId, at: glam::DVec3) {
    HOST_PICK.with(|pick| *pick.borrow_mut() = Some((element, at)));
}

/// Take the recorded host pick, leaving none (`TOOL-215`). Read once, by
/// [`App::answer`], so a pick cannot outlive the answer it was recorded for.
fn take_host_pick() -> Option<(ElementId, glam::DVec3)> {
    HOST_PICK.with(|pick| pick.borrow_mut().take())
}

/// What the app knew before an event reached the runner, and cannot work out
/// again afterwards.
/// **Two facts, and `4.6` is what made both load-bearing.** Until a command
/// could *replace* geometry, every completed command either added solids or
/// removed them through [`App::delete_selection`], which takes this same
/// before-and-after read in one function. `Move` and `Copy` are neither: the
/// element survives, its [`SolidId`] does not, and by the time
/// [`App::settle`] runs the old value is gone from the document — so the two
/// things that follow the *old* geometry have to be read before the tool
/// commits.
///
/// Cheap enough to take unconditionally: one pass over the elements per command
/// event (a typed line or a click), against the same pass
/// [`App::adopt_document_solids`] already makes per completed command.
#[derive(Clone, Debug, Default)]
pub(super) struct Before {
    /// The elements the object selection named, anchor first, and only the ones
    /// that named a live entry.
    ///
    /// A `Vec` since `2.12`, where the selection became a set — and the tools
    /// needed no change for it, because [`Selection`] has always taken slices
    /// and `4.6`'s verbs have always walked them. What re-seats after a command
    /// walks this in the same order, so the anchor the user chose is still the
    /// anchor afterwards.
    elements: Vec<ElementId>,
    /// Every solid the document referenced.
    solids: BTreeSet<SolidId>,
}

/// One stored length as a prompt says it: converted into `unit`, trimmed of
/// trailing zeros, and suffixed with the unit's abbreviation.
///
/// **Formatted in Rust because the reader is a Rust-composed sentence.** The
/// chrome formats every length it renders itself (`state.svelte.ts`'s
/// `extentText`), which is right for a panel that must re-render when the
/// display unit changes; a prompt message is composed once, by the command that
/// answers, and shipping it as structured data for the widget to reassemble
/// would be a second copy of the sentence.
///
/// The conversion is `dimension = 1` — a level's elevation is a length, so the
/// factor is linear. Negative zero is normalised, since a datum at the origin
/// reads `0 m` rather than `-0 m` (the elevation of a level created at `-0` is
/// still the origin).
fn format_length(metres: f64, unit: Unit) -> String {
    let value = unit.convert_from_metres(metres, 1);
    let value = if value == 0.0 { 0.0 } else { value };
    // Three decimals is a millimetre in metres and a micrometre in millimetres:
    // finer than any elevation anyone types, and the trim keeps the common case
    // (`0 m`, `3000 mm`) short.
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    format!("{text} {}", unit.abbreviation())
}

/// The sentence one completed `ImportTerrain` owes the user (`F9d`): what
/// arrived, under which datum decision, and what was filled.
///
/// Composed here rather than in Rust's core for `format_length`'s reason one
/// paragraph up: the chrome's file notice composes its own from the same
/// facts, and a pre-composed string crossing the boundary would be a second
/// copy of the sentence. The command's reader is someone who just typed
/// answers, so the message answers those answers back — the kept grid, the
/// datum it ran under (said out loud when undeclared), the fill, and where
/// the terrain sits.
fn terrain_report(outcome: &TerrainOutcome) -> String {
    let datum = match &outcome.datum {
        Some(datum) if outcome.datum_offset != 0.0 => {
            format!(
                "datum {datum}, heights shifted {:+.3} m",
                outcome.datum_offset
            )
        }
        Some(datum) => format!("datum {datum}"),
        None => "no vertical datum declared — heights passed through as-is".to_owned(),
    };
    // TOOL-143's CRS fact rides the same sentence: the file's declaration
    // when one matched, said out loud when the file made none — "the same,
    // declared" and "taken as-is" are one placement and two facts.
    let crs = match &outcome.crs {
        Some(crs) => format!(", CRS {crs}"),
        None => ", no horizontal CRS declared — grid taken as-is".to_owned(),
    };
    let filled = match outcome.filled {
        Some((cells, elevation)) => format!(", {cells} nodata cell(s) filled at {elevation:.3} m"),
        None => String::new(),
    };
    // TOOL-144's size warning rides the same sentence: the import succeeded,
    // and the user who just chose the window is exactly the reader the
    // policy's sentence is for. Null under the threshold says nothing.
    let size = match &outcome.size_warning {
        Some(warning) => format!(" — {warning}"),
        None => String::new(),
    };
    let tiled = match outcome.tiles {
        1 => String::new(),
        n => format!(" in {n} tiles"),
    };
    format!(
        "terrain imported{tiled}: {} × {} samples at {:.3} m, {datum}{crs}{filled}, base {:.3} m{size}",
        outcome.kept.0, outcome.kept.1, outcome.kept.2, outcome.base
    )
}

/// The sentence one completed `Contour` owes the user (`TOOL-142`, widened by
/// `TOOL-199`): how many contours the run minted at the interval they typed,
/// **at how many of the levels it walked** — and, when the family reached
/// past the terrain, which levels crossed nothing. A level nudged above the
/// range top yields no chain, so a count of chains alone cannot say "12
/// contours at 11 levels (100 m above the terrain)"; `levels` is the
/// kernel-walked family, which is the only place the drop is visible, and
/// the chains carry their own levels, which is what measures the gap. When
/// the kernel refused a chain, that some were degenerate. Composed here for
/// `terrain_report`'s reason: the chrome shows the string, and the command's
/// reader just typed the interval, so the message answers it back in the
/// display unit.
fn contour_report(
    minted: usize,
    degenerate: usize,
    chains: &[aurora::kernel::ops::contour::ContourChain],
    levels: &[f64],
    interval: f64,
    unit: Unit,
) -> String {
    let interval_text = format_length(interval, unit);
    let crossed = levels
        .iter()
        .filter(|&&level| chains.iter().any(|c| c.level() == level))
        .count();
    let mut report = match (minted, levels.len(), crossed) {
        (0, 0, _) => {
            format!("no contours at a {interval_text} interval — the terrain crosses no level")
        }
        (0, n, _) => format!(
            "no contours at a {interval_text} interval — \
             the terrain crosses none of the {n} level(s) walked"
        ),
        (1, _, _) => format!("1 contour at a {interval_text} interval"),
        (n, _, _) => format!("{n} contours at a {interval_text} interval"),
    };
    if minted > 0 && crossed != levels.len() {
        report.push_str(&format!(
            " at {crossed} of the {} level(s) walked",
            levels.len()
        ));
    }
    if degenerate > 0 {
        report.push_str(&format!(" ({degenerate} degenerate chain(s) skipped)"));
    }
    // The family members that crossed nothing, named — the 100 m line of the
    // brief. Chains sit at the nudge, so membership is against the stamped
    // un-nudged level, exact by construction.
    let missed: Vec<f64> = levels
        .iter()
        .copied()
        .filter(|&level| !chains.iter().any(|c| c.level() == level))
        .collect();
    if !missed.is_empty() {
        let mut named = String::new();
        for (index, level) in missed.iter().enumerate() {
            if index > 0 {
                named.push_str(", ");
            }
            named.push_str(&format_length(*level, unit));
        }
        report.push_str(&format!("; above or below the terrain: {named}"));
    }
    report
}

/// The canonical name of the one command the **app itself** performs.
///
/// A constant because [`command_registry`] registers it and [`App::perform`]
/// dispatches on it, and a command registered under a name nothing performs is
/// a mode the user can enter and not leave.
const ZOOM_EXTENTS: &str = "ZoomExtents";

/// The selection, visibility and history commands the app performs (`2.5`).
///
/// Constants for [`ZOOM_EXTENTS`]'s reason: each name is written twice — once
/// registered, once matched — and a literal that drifts between the two is a
/// command the user can start and the app cannot answer.
const DELETE: &str = "Delete";

/// See [`DELETE`].
const HIDE: &str = "Hide";

/// See [`DELETE`].
const SHOW: &str = "Show";

/// See [`DELETE`].
const SEL_ALL: &str = "SelAll";

/// See [`DELETE`].
const SEL_NONE: &str = "SelNone";

/// See [`DELETE`].
const UNDO: &str = "Undo";

/// See [`DELETE`].
const REDO: &str = "Redo";

/// The display-unit command (`1.6`). See [`DELETE`] for why it is a constant —
/// and unlike its siblings it *prompts*: [`App::perform`] asks the question and
/// [`App::apply_display_unit`] applies the answer, so this name is matched in
/// both places.
const UNITS: &str = "Units";

/// The level command (`1.8`): the producer for a list nothing could add to.
///
/// A constant for [`DELETE`]'s reason, and a *prompting* one like [`UNITS`] —
/// [`App::ask_level`] asks, and [`App::settle`] routes both of its answers back
/// here — so the name is matched in three places rather than one.
const LEVEL: &str = "Level";

/// The keyword that turns the `Level` listing into a creation (`1.8`).
///
/// The listing prompt's only keyword, so Enter (which has no default to give)
/// ends the command and leaves the document untouched: `Level` on its own is a
/// question, and answering it costs nothing.
const NEW: &str = "New";

/// `Level`'s one option: what to call the level being created (`1.8`).
///
/// An option rather than a second prompt because a prompt cannot ask for free
/// text — [`Expect`] offers a point, a length or a keyword, and a level's name
/// is none of the three. `Name=Ground` is Rhino's own idiom for exactly this,
/// and the name it records is what `Level=Ground` resolves against afterwards
/// (`command/tools/mint.rs`).
const NAME: &str = "Name";

/// The site-location command (`F7b`): the producer for a georeference nothing
/// could set.
///
/// A constant for [`DELETE`]'s reason, and a *prompting* one like [`UNITS`] —
/// [`App::ask_site_location`] asks, and [`App::settle`] routes its answers
/// back here — so the name is matched in three places rather than one.
const SITE_LOCATION: &str = "SiteLocation";

/// `SiteLocation`'s CRS option (`F7b`): what the projected coordinate system
/// is called, e.g. `Crs=EPSG:25832`.
///
/// An option for [`NAME`]'s reason: a CRS name is free text — a local
/// engineering grid is legitimate and has no list to match against — and a
/// prompt cannot ask for free text. A `Crs=EPSG:27700` typed at any point in
/// the command replaces the default, which is the one the prompt already
/// holds or `"EPSG:25832"` when there is none.
const CRS: &str = "Crs";

/// `SiteLocation`'s vertical-datum option (`TOOL-138`): what the projected
/// heights are measured from, e.g. `Datum=RH2000`.
///
/// An option for [`CRS`]'s reason: a datum name is free text, stored verbatim
/// ([`VerticalDatum::named`]), and a prompt cannot ask for free text. Unset
/// means *not declared* — never a guessed sea level — which is the value
/// [`MapConversion::resolve_vertical_datum`] reads as
/// [`DatumResolution::Undeclared`](aurora::model::DatumResolution); a bare
/// `Datum=` re-declares nothing, lifting a datum the document already holds.
/// The answer-taking is [`App::site_location_datum`]'s, an option read shaped
/// exactly like [`App::site_location_crs`] so F9d's import flow — the `.asc`
/// case, whose format carries no datum and must ask — reuses the same seam
/// rather than inventing its own (**D12**; the import flow itself is F9d's,
/// not this row's).
const DATUM: &str = "Datum";

/// The keyword that clears the georeference instead of setting one (`F7b`).
///
/// The first prompt's only keyword, so Enter (which has no default to give)
/// ends the command and leaves the document untouched. Clearing is a setting
/// the document holds like any other — one record, one Ctrl+Z restores it.
const CLEAR: &str = "Clear";

/// The keyword that leaves a `SiteLocation` optional answer at its default
/// (`F7b`): `Skip` at the rotation question keeps north as north, and at the
/// scale question keeps the grid at 1×.
const SKIP: &str = "Skip";

/// The terrain-import command (`F9d`): the command-line door into
/// [`App::import_terrain`], for a user whose DEM is already at hand.
///
/// A constant for [`DELETE`]'s reason, and a *prompting* one like
/// [`SITE_LOCATION`]: the command asks for the file's bytes (the chrome reads
/// them off disk; no path crosses), then routes the answers back here, so the
/// name is matched in three places rather than one.
const IMPORT_TERRAIN: &str = "ImportTerrain";

/// `ImportTerrain`'s datum option (`F9d`): what the file's heights are
/// measured from, e.g. `Datum=RH2000`. An `.asc` carries no datum, so the
/// user is the only source — an option for [`CRS`]'s reason, with the same
/// three states [`App::site_location_datum`] reads: a name, an unset option
/// (carry the document's declaration), and a bare `Datum=` (declare nothing).
const TERRAIN_DATUM: &str = "Datum";

/// `ImportTerrain`'s base option (`F9d`): the elevation the terrain solid
/// seals at, **in the file's own heights** — what a surveyor reading the
/// DEM's numbers would type. Unset seals a metre under the lowest sample.
const BASE: &str = "Base";

/// `ImportTerrain`'s fill option (`F9d`): what a nodata hole becomes.
/// `Fill=0` fills at that elevation; `Fill=Lowest` fills from the grid's own
/// lowest measured sample. Unset is sea level — the Stockholm coastal case.
const FILL: &str = "Fill";

/// `ImportTerrain`'s stride option (`F9d`): the decimation factor,
/// `Stride=5` keeping one averaged sample per 5 × 5 block. Unset is full
/// resolution.
const STRIDE: &str = "Stride";

/// `ImportTerrain`'s tile option (`TOOL-149`): the tile size in metres,
/// `Tile=2000` splitting the window into per-tile `Site` elements that
/// share the document's one georef — LOD and culling act per tile, and an
/// undo snapshot prices one tile at a time. Unset is the single-window
/// import.
const TILE: &str = "Tile";

/// `ImportTerrain`'s window option (`F9d`): the map bbox to import,
/// `Window=658000,6582000,658400,658400` as the file's own easting/northing —
/// the numbers its header reports. Unset is the whole grid.
const WINDOW: &str = "Window";

/// The keyword that takes the whole grid at `ImportTerrain`'s first prompt
/// (`F9d`). The alternative the same prompt offers is two picked corners, so
/// the word names what neither a corner nor a number can.
const ALL: &str = "All";

/// The contour command (`TOOL-142`): marching squares over the selected
/// Site's heightfield, minting document curves parented to that Site.
///
/// A constant for [`DELETE`]'s reason, and a *prompting* one like [`UNITS`] —
/// [`App::ask_contour_interval`] asks for the z-interval, and [`App::settle`]
/// routes the number back here — so the name is matched in three places
/// rather than one. `Co` resolves it by unique prefix; `c` is `Circle`'s
/// exact alias and stays one (D12).
const CONTOUR: &str = "Contour";

/// `Contour`'s base option (`TOOL-142`): the elevation the level family is
/// anchored to, in the display unit like any typed length (`1.7`). Unset
/// anchors on zero — `Contour 5` levels at …, 0, 5, 10, …; `Base=12` shifts
/// the whole family to …, 2, 7, 12, …
const CONTOUR_BASE: &str = "Base";

/// `Contour`'s index option (`TOOL-175`): every Nth level's chains are marked
/// index and drawn heavier, so a 5-interval contour set reads like a
/// Rhino/AutoCAD topo — light intermediates, heavy index. Unset is `Index=5`;
/// `Index=0` switches the marking off (every chain intermediate).
const CONTOUR_INDEX: &str = "Index";

/// The section command (`TOOL-152`): store a section cut against the
/// document, on a named frame the document already holds.
///
/// A constant for [`DELETE`]'s reason, and a *one-shot* performed command
/// like [`DELETE`] itself rather than a prompting one: the frame's name rides
/// in as `Name=` (a prompt cannot ask for free text, which is `Name=`'s own
/// reason at [`NAME`]), so the command asks nothing — `Section Name=A` either
/// stores the cut or refuses, and `Section` bare lists what is stored, the
/// way `Level` bare lists the levels.
const SECTION: &str = "Section";

/// The commands-listing command (`TOOL-222`): the registry's canonical names
/// and aliases, typeable from inside the product.
///
/// A constant for [`DELETE`]'s reason, and a *one-shot* performed command like
/// [`SECTION`] rather than a prompting one: it asks nothing, so bare `Commands`
/// prints the listing and is over — [`App::commands_listing`] composes it from
/// the live registry, and [`App::perform`]'s usual report channel carries it
/// out. Rhino ships `CommandList` and the Help index for the same seat this
/// serves: completion (`TOOL-205`) helps when the first letter is known; this
/// is the answer when it is not.
const COMMANDS: &str = "Commands";

/// The application's one [`Registry`], and the [`ToolRunner`] that drives the
/// tools in it.
///
/// **Two halves, and only one of them is a list of names.** A drawing tool is
/// registered through [`ToolRunner::register`], which puts the spec in the
/// registry and the factory in the runner in one call — so a command cannot
/// reach the user with no behaviour behind it by someone forgetting a line
/// (`3.2` built it that way for exactly this call site). `ZoomExtents` is the
/// other half: the app performs it directly, because it moves the camera and a
/// camera is not something a `Tool` may write.
///
/// **Still short, and still because of `D12`.** A registered name is an accepted
/// input; accepting one is backwards-compatible and withdrawing one is not, so
/// this holds only what the app can carry out today. The selection, visibility
/// and history names — `Delete`, `Hide`, `Show`, `SelAll`, `SelNone`, `Undo`,
/// `Redo` — are `2.5`'s, performed by [`App::perform`]; `Lock` stays
/// unregistered, because [`Element`](aurora::model::Element) has no lock field
/// yet and a name with nothing behind it is exactly what this paragraph
/// refuses. `Level` is `1.8`'s, and it is here rather than in `command/tools`
/// for the same reason `Units` is: it edits the [`Document`] directly and asks
/// its questions through the session, so there is no `Tool` to register.
/// Phase 3's six drawing tools
/// are all here as of `TOOL-33` — `Line` (`3.2`), `Box` and `ExtrudeCrv`
/// (`3.3`), `Polyline`, `Rectangle` and `Circle` (`3.6`). `CPlane` is `5.1`'s,
/// and it is the first registered tool that writes no model state at all: it
/// reports [`Effect::Context`], which the runner applies to the session's
/// construction plane and the undo ring deliberately does not hold (D38).
/// Registering a name here before its tool exists would hand the user a command
/// that starts, asks nothing and never ends.
///
/// **A tool is registered by a row that owns this file, never by the row that
/// built it** — a seam in the ownership graph rather than a delay anyone chose.
/// `3.3` owned `command/tools` and this file is not in it, so the two tools it
/// built were unreachable from the browser for a day: a `Box` nobody can type is
/// a `Box` whose solid cannot fail to be drawn. `3.7` registered those two;
/// `TOOL-33` registered `3.6`'s three. A seventh tool arrives the same way —
/// built there, registered here by its own row.
///
/// **The policy is the kernel's since `TOOL-289`, and the table stays here.**
/// The alias plan and reserved-token application around the list — and the
/// type a refusal crosses as — is [`apply_alias_plan_and_reservations`], a
/// pure function a host test or a headless consumer calls with its own
/// policy; the boundary's policy stays log-and-skip, because taking the whole
/// renderer down at startup for a programming error in the table would trade
/// a missing command for a blank page. The *list* — the nineteen tool calls
/// and the performed specs — stays in this function verbatim: it is the seam
/// the `TOOL-50` gate scans, and the paragraph above is its rule.
pub(super) fn command_registry() -> (Registry, ToolRunner) {
    let mut registry = Registry::new();
    let mut runner = ToolRunner::new();

    // Evaluated in order, each borrow ending with its call, so this is six
    // registrations and one error path rather than six copies of it. Curve tools
    // first, then the two that mint elements: the order is the reader's, not the
    // registry's, which issues ids on insertion and matches names on lookup.
    for registration in [
        runner.register::<Line>(&mut registry),
        runner.register::<Polyline>(&mut registry),
        runner.register::<Rectangle>(&mut registry),
        runner.register::<Circle>(&mut registry),
        runner.register::<BoxTool>(&mut registry),
        runner.register::<ExtrudeCrv>(&mut registry),
        // `4.6`'s transform verbs, and the reason `Circle` above declares the
        // exact alias `c`: until this line existed, `c` resolved `Circle` by
        // unique prefix, and D12 forbids withdrawing an input the user has
        // already been taught. Same shape as `1.6`'s `u`, which `Units` took
        // from `Undo`. The verbs' own short forms (`m`, `co` — and D92's `cp`
        // for Copy) are attached from `Registry::alias_plan` below, not here.
        runner.register::<MoveTool>(&mut registry),
        runner.register::<CopyTool>(&mut registry),
        // `TOOL-370`'s `Rotate`: the family's third verb, over the gumball's
        // own `transform_solid` path. No alias: `Ro` resolves by unique
        // prefix (`Rectangle` shares only `r`..`re`), and the D12 argument
        // is `Move`'s.
        runner.register::<RotateTool>(&mut registry),
        // `5.1`'s `CPlane`, the first tool that writes drawing context rather
        // than the model: it reports `Effect::Context` and the runner sets the
        // session's plane from it, so nothing here changes. Its alias (`cpl`,
        // since `cp` became Copy's — D92) comes from `alias_plan` below.
        runner.register::<CPlaneTool>(&mut registry),
        // `6.0a`'s `Offset`: `6.0` built the kernel operation and stopped, as
        // `0.4b` did before `3.3` — the tool and its registration are this
        // row's, which is exactly why it owns this file. Its alias (`o`) comes
        // from `alias_plan` below.
        runner.register::<Offset>(&mut registry),
        // `TOOL-153`'s `Drape`: the recorded extension of `TOOL-141`'s
        // projection seam — the op and the tool are this row's, which is
        // exactly why it owns this file. `dr` is a pinned prefix in
        // `alias_plan`, not an attached alias.
        runner.register::<Drape>(&mut registry),
        // `TOOL-262`'s `ContourLabel`: the pick that drives `TOOL-175`'s
        // label producer — the tool is this row's, which is exactly why it
        // owns this file. `contourl` is a pinned prefix in `alias_plan`, not
        // an attached alias. Its `Height=` and `Decimals=` options
        // (`TOOL-264`) are declared on the tool's own `spec`, so the registry
        // takes them with the registration.
        runner.register::<ContourLabelTool>(&mut registry),
        // `TOOL-214`'s `Wall`: the direct route to the typed element `Box`'s
        // classify heuristic (D50) minted only by accident — a polyline-run
        // wall with Width=/Height=/Justify= beside its picks, minting through
        // `mint_extrusion` like every tool above. No alias: `w`/`wa` resolve
        // by unique prefix until something else starts with one (D12).
        runner.register::<WallTool>(&mut registry),
        // `TOOL-215`'s `Door` and `Window`: two thin wrappers over one
        // opening tool (they differ only in their schedule defaults), each
        // minting a hosted `Opening` through the same mint — click the host
        // wall, an along-distance, Width= then Height=, and 6.2's hosting
        // path fires with its refusals intact. No aliases: `do` and `wi`
        // resolve by unique prefix (D12).
        runner.register::<Door>(&mut registry),
        runner.register::<Window>(&mut registry),
        // `TOOL-217`'s `Levels`: the storey datum's *edit* verbs — rename,
        // re-elevate (re-seating), delete — beside `1.8`'s performed `Level`,
        // which lists and creates. The plural name is the registry's own
        // rule: two commands cannot share one, and `Lev` resolves this by
        // unique prefix. No alias, for `Level`'s own D12 argument.
        runner.register::<LevelTool>(&mut registry),
        // `TOOL-218`'s `Distance`: the vocabulary's first read-only query —
        // two points in, the distance and deltas out through the runner's
        // `report` hand-off, nothing drawn and nothing recorded. No alias
        // here: the table is TOOL-212's (`registry.rs`), and `di` resolves it
        // by unique prefix today (`Drape`/`Door` share only `d`).
        runner.register::<Distance>(&mut registry),
        // `TOOL-277`'s `Trim`/`Extend`: the pair PLAN.md's Phase 6 preamble
        // names, over `0.2b`'s crossing predicate — click a curve near the
        // end to keep, click the boundary (or Enter for the nearest
        // crossing). Both short forms are exact aliases on the specs: `tr`
        // is the AutoCAD/Rhino reflex, and `ex` is Extend's — which is what
        // the TOOL-212 reservation was holding the seat for, and *prefix*
        // resolution would leave it ambiguous with ExtrudeCrv, the exact
        // silent collision the reservation was filed to prevent.
        runner.register::<Trim>(&mut registry),
        runner.register::<Extend>(&mut registry),
        // `TOOL-455`'s `SetProperty`: the typed property-set edit the model
        // has had the value types for since `0.6` — one-shot and
        // options-driven (`Name=`/`Set=`/`Key=` plus one of `Text=`/`Bool=`/
        // `Length=`), so a real export carries a pset a BEP check can read.
        // No alias: `SetP` resolves by unique prefix today (`Section` shares
        // only `Se`), and the D12 argument is `SiteLocation`'s.
        runner.register::<SetPropertyTool>(&mut registry),
        // `TOOL-448`'s `RecipeEdit`: the typed twin of the ObjectPanel's
        // parametric edit (`Name=` the derived element, `Height=` the new
        // sweep z), one undo record through `Document::replace_recipe`, a
        // refusal relayed whole from `RegenError`. One-shot and
        // options-driven, `SetProperty`'s shape. No alias: `R` reaches
        // nothing today, and the D12 argument is `Rectangle`'s.
        runner.register::<RecipeEditTool>(&mut registry),
    ] {
        if let Err(error) = registration {
            log::error!("aurora: tool not registered: {error}");
        }
    }
    // Performed commands (`App::perform`), not tools. The two aliases here are
    // Rhino's `ze` — and `u`, which `1.6` *owes*: `u` resolved `Undo` by
    // unique prefix until `Units` was registered, and D12 forbids withdrawing
    // an accepted input, so the exact alias keeps yesterday's keystroke
    // meaning what it meant (`un` is honestly ambiguous now, and says so).
    // The short forms the plan teaches (`h`→Hide, `sa`→SelAll, `e`→Delete) are
    // attached from `alias_plan` below; the prefixes it pins (`red`, `sh`,
    // `seln`, `uni`) are asserted by the gate, not attached.
    for spec in [
        CommandSpec::new(ZOOM_EXTENTS).alias("ze"),
        CommandSpec::new(DELETE),
        CommandSpec::new(HIDE),
        CommandSpec::new(SHOW),
        CommandSpec::new(SEL_ALL),
        CommandSpec::new(SEL_NONE),
        CommandSpec::new(UNDO).alias("u"),
        CommandSpec::new(REDO),
        CommandSpec::new(UNITS),
        // `1.8`. No alias: `Le` already resolves it by unique prefix, `l` is
        // `Line`'s exact alias and stays one, and an alias accepted once
        // cannot be withdrawn (D12) — so the one that costs nothing is the one
        // not taken.
        CommandSpec::new(LEVEL).option(NAME),
        // `F7b`. No alias: `Si` already resolves it by unique prefix, and an
        // alias once accepted cannot be withdrawn (D12). Two options, both
        // free text for `Name=`'s reason: the CRS (`Crs=EPSG:25832`) and,
        // since TOOL-138, the vertical datum (`Datum=RH2000`).
        CommandSpec::new(SITE_LOCATION).option(CRS).option(DATUM),
        // `F9d`. No alias: `Im` resolves it by unique prefix, and the D12
        // argument is `SiteLocation`'s. Five options: the datum (`Datum=`),
        // free text for `Crs=`'s reason, and four numbers — the base and the
        // window come in the document's display unit like any typed length
        // (`1.7`), the stride is a count.
        CommandSpec::new(IMPORT_TERRAIN)
            .option(TERRAIN_DATUM)
            .option(BASE)
            .option(FILL)
            .option(STRIDE)
            .option(WINDOW),
        // `TOOL-142`. No alias: `Co` resolves it by unique prefix, and `c` is
        // `Circle`'s exact alias and stays one (D12). Two options: the base
        // elevation the levels anchor to (`Base=`), in the display unit like
        // any typed length, and since `TOOL-175` the index interval (`Index=`),
        // a count — every Nth level drawn heavier.
        CommandSpec::new(CONTOUR)
            .option(CONTOUR_BASE)
            .option(CONTOUR_INDEX),
        // `TOOL-152`. No alias: `Sec` resolves it by unique prefix, and the
        // D12 argument is `SiteLocation`'s. One option: the stored frame's
        // name (`Name=Section A`), free text for `Name=`'s reason — a frame
        // name is the user's, and a prompt cannot ask for it.
        CommandSpec::new(SECTION).option(NAME),
        // `TOOL-222`. No alias: `Comm` resolves it by unique prefix (`Copy`,
        // `ContourLabel` and `Contour` are all shorter), and the D12 argument
        // is `SiteLocation`'s. No options: the listing needs no arguments, and
        // `Help` stays unregistered rather than aliased to this — a synonym
        // reserved now keeps the day a richer help surface lands from breaking
        // a taught input (accepting is backwards-compatible; withdrawing is
        // not).
        CommandSpec::new(COMMANDS),
    ] {
        if let Err(error) = registry.insert(spec) {
            log::error!("aurora: command not registered: {error}");
        }
    }

    // `TOOL-212`'s one reviewed alias table and the reserved tokens, applied
    // by the kernel with this seat's refusal policy (`TOOL-289`): the exact
    // short forms (`l`, `pl`, `rec`, `m`, `co`, `o`, `sa`, `h`, plus D92's
    // `cp`→Copy/`cpl`→CPlane and D93's `e`→Delete) are attached by
    // `Registry::alias_plan`, and `x` stays reserved for Explode (D25). A plan
    // row that clashes with a name already registered is a programming error
    // in the table, logged and skipped like any refused registration.
    apply_alias_plan_and_reservations(&mut registry, &mut |error| {
        log::error!("aurora: {error}");
    });

    (registry, runner)
}

/// One row of the commands listing, shared by both routes (`TOOL-222`): the
/// typed `Commands` sentence and the chrome's overlay read the same registry,
/// so the row they print is composed once — `"Line (l)"`, or the bare name
/// when no alias is attached. Aliases are *attached* (TOOL-212's plan plus
/// the specs' own), never resolved for, so what prints is exactly what
/// resolves.
fn catalog_entry(spec: &CommandSpec) -> String {
    let aliases = spec.aliases();
    match aliases.is_empty() {
        true => spec.name().to_owned(),
        false => format!("{} ({})", spec.name(), aliases.join(", ")),
    }
}

/// The sentence one event owes the user, channelled.
///
/// **The channel is the type, not a convention.** [`App::settle`] learns which
/// of the two a sentence is — a tool's commit refusal, a performed command's
/// refusal, a query's readout, an import's report — and the export at the top
/// of the call stack honours it: a [`Settled::Refusal`] is written into
/// [`PromptState::error`] (the chrome's destructive `fileError` styling), a
/// [`Settled::Report`] into the session's message and so the muted `fileNotice`
/// record styling. Until TOOL-275 both crossed as the one `Option<String>`
/// return, which `command_input` wrote into `error` — so a *refusal* the
/// `ImportTerrain` placement produced (the memory guard's "would retain ~X past
/// the ceiling", `import_terrain_core`'s `Err`) styled itself as a record beside
/// genuine import reports: TOOL-220's lie in the other direction. Splitting the
/// type is what lets a refusal reach the error channel while a report keeps the
/// message one, with no change to what either says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Settled {
    /// Nothing to say — a command that asked its next question or ended with no
    /// readout owed.
    Silent,
    /// A refusal: the command did not happen. Crosses in `PromptState::error`.
    Refusal(String),
    /// A record or readout: the command happened, or answered a query. Crosses
    /// in the session's message (`PromptState::message`).
    Report(String),
}

impl Settled {
    /// The channel for a *performed* command's `Option<String>` (`perform` and
    /// the answers this file owns, which share its contract): the sentence is a
    /// refusal — the command did not happen — in every arm but the listing
    /// reports. A performed command that ran owes no sentence, so `Some` here is
    /// always a refusal.
    fn from_perform(sentence: Option<String>) -> Settled {
        match sentence {
            Some(sentence) => Settled::Refusal(sentence),
            None => Settled::Silent,
        }
    }

    /// The channel for an `ImportTerrain` run's `Result<Option<String>,
    /// String>`: `Ok(Some)` is the import's report (a record, the message
    /// channel), `Err` a refusal (the error channel), `Ok(None)` a mid-flight
    /// question (the first corner asked the second's — nothing to say yet).
    /// This is the seam TOOL-275 draws — a refusal that crossed as a message
    /// read as a record beside genuine import reports.
    fn from_import(result: Result<Option<String>, String>) -> Settled {
        match result {
            Ok(Some(report)) => Settled::Report(report),
            Ok(None) => Settled::Silent,
            Err(refusal) => Settled::Refusal(refusal),
        }
    }

    /// Collapse to the bare sentence for the one caller that predates the split
    /// and reports through the error channel either way — the click's refusal
    /// seam (`pointer.rs`), where every sentence it can carry is a refusal.
    pub(super) fn into_sentence(self) -> Option<String> {
        match self {
            Settled::Silent => None,
            Settled::Refusal(sentence) | Settled::Report(sentence) => Some(sentence),
        }
    }
}

/// Which way along the undo ring one step is taken.
///
/// **One parameter rather than two near-identical methods.** Undo and redo
/// differ in exactly one line — which [`History`] call is made — and agree on
/// everything around it: the same refusal while a command is running, the same
/// invalidation of both mesh caches, the same re-adoption of the document. Two
/// copies of that sequence would drift the first time either grows a step, and
/// the half that drifted would be the one nobody tested.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Rewind {
    /// Back one record, towards the oldest state the ring retains.
    Undo,
    /// Forward one record, towards the newest state that was undone.
    Redo,
}

impl App {
    /// Feed one event to the command line, through the tool runner.
    ///
    /// **The runner is the caller of the session's coroutine, and this is the
    /// caller of the runner.** `3.2` wrote the ask/answer/commit loop once so
    /// that no tool has to remember the undo rule; routing every event through
    /// it is what makes that true of the *application* and not only of the
    /// tests. `Session::handle` is called inside [`ToolRunner::handle`] and no
    /// longer here — two callers would be two state machines.
    ///
    /// **There is now exactly one caller of [`History::record`] in the whole
    /// crate, and it is not this one** (**D48**). This function used to gate a
    /// record on a `bool` returned by `App::perform`, meaning "did this change
    /// the `Snapshot`" — the ring holds `Snapshot`s, so a command that changed
    /// something outside one would push a snapshot identical to the last and
    /// cost the user a Ctrl+Z that appears to do nothing. The runner states that
    /// same rule with a type, [`Effect::Model`](aurora::command::tools::Effect),
    /// and `1.3` recorded in writing that the type is the one that survives. So
    /// the `bool` is gone, and with it the second call site `1.2` put in one
    /// place.
    ///
    /// The one thing left for this function is the command the runner has no
    /// tool for. `ToolRunner::handle` deliberately leaves such a command
    /// *running* — it belongs to whoever else drives the session, which is this
    /// file — so [`App::perform`] carries it out and ends it. What comes back is
    /// what `perform` refused with, if it did — see [`App::settle`] for why the
    /// refusal rides the return value rather than the session.
    ///
    /// **It also carries the one document fact input resolution needs** (`1.7`):
    /// the display unit an unsuffixed length is typed in. `Session` holds no
    /// `Document` on purpose, so the fact is pushed in here, per event — see the
    /// comment on the assignment for why that beats telling it at each of the
    /// four places a document's unit can change.
    pub(super) fn dispatch(&mut self, event: CommandEvent) -> Settled {
        // The session reads an unsuffixed typed length in the document's
        // display unit (`1.7`), and the georeference an `m`-prefixed survey
        // coordinate resolves through (`TOOL-127`) — and this is where it is
        // told both: the one path in the app that hands *text* to the parser.
        // `Session::set_document_facts` is the kernel's one-call form of the
        // *set* of facts input resolution needs (`TOOL-290`), so a fact added
        // there reaches the seat here with no second call site to forget.
        //
        // **Read from the document per event, not cached and not pushed**, for
        // [`App::draw_curves`]'s reason one layer up: each is a `Document`
        // fact, so undo, a load, `newDocument`, `Units` and `SiteLocation`
        // each change it by replacing or editing the `Snapshot`, and a session
        // told at those sites would be places to remember and one silent
        // 1000x error the day a fifth appears. One call per keystroke costs
        // nothing measurable beside parsing the line it precedes. `None`
        // georef is the honest state and makes the session refuse the
        // `m`-point naming `SiteLocation`, rather than resolve it against an
        // identity.
        //
        // [`App::answer`] deliberately does not do this: a click arrives as an
        // `Answer` in metres, already resolved, with no text and no unit to
        // read it in.
        self.session.set_document_facts(&self.state.document);

        // Copied out before the destructure below borrows the app: handles,
        // not the things they name.
        let before = self.before_command();
        let curves = self.selected_curve_ids();
        let App {
            session,
            state,
            history,
            runner,
            features,
            ..
        } = self;
        let outcome = runner.handle(
            event,
            &mut ToolContext {
                session,
                state,
                history,
                features,
                selection: Selection {
                    curves: &curves,
                    elements: &before.elements,
                },
            },
        );
        self.settle(outcome, &before)
    }

    /// Answer the pending prompt with something that did not come from the
    /// command line, and settle what came of it.
    ///
    /// The counterpart to [`App::dispatch`], and deliberately the *only* other
    /// way into the runner from this file:
    /// [`ToolRunner::answer`](aurora::command::tools::ToolRunner::answer) shares
    /// the advance/commit path a typed line takes, so a command finished by a
    /// click records exactly once, refuses on the same terms, and sets
    /// `last_point` for the relative coordinate that may follow.
    ///
    /// **Takes an [`Answer`], not a point** (`D12`). The one caller today is
    /// [`App::click`], but a gumball drag and a `2.3` selection click answer the
    /// same way, and `Answer::Number` is what a future "pick the height" would
    /// send — a `DVec3` parameter would have to be widened for each of them.
    ///
    /// **Returns the refusal the answer earned** (`2.15`), which on this route
    /// is a *commit* refusal: the pick that completes a command is the pick that
    /// can be refused by the kernel, and it is the last pick of the command, so
    /// there is no next prompt to carry the sentence. [`App::click`] hands it on
    /// to the export that can show it.
    pub(super) fn answer(&mut self, answer: &Answer) -> Settled {
        let before = self.before_command();
        let curves = self.selected_curve_ids();
        // The pick a click named, recorded by `pointer.rs` on the way here
        // and handed to the tool now — the same seam `set_selection` uses,
        // one pick rather than a set, told before the answer so the run
        // resolves the pick it is about to commit. `TOOL-262`'s contour for
        // `ContourLabel`; `TOOL-215`'s host element for `Door`/`Window`.
        let pick = match (take_contour_pick(), take_host_pick()) {
            (Some((curve, at)), _) => Some(aurora::command::tools::Pick::Curve { curve, at }),
            (None, Some((element, at))) => {
                Some(aurora::command::tools::Pick::Element { element, at })
            }
            (None, None) => None,
        };
        let App {
            session,
            state,
            history,
            runner,
            features,
            ..
        } = self;
        let outcome = runner.answer_with_pick(
            answer,
            pick,
            &mut ToolContext {
                session,
                state,
                history,
                features,
                selection: Selection {
                    curves: &curves,
                    elements: &before.elements,
                },
            },
        );
        // `settle`'s *other* return — `perform`'s refusal — cannot arise here:
        // `ToolRunner::answer` can only answer a command already running, never
        // start one. What is left is the commit refusal, which this route
        // produces as readily as the typed one does.
        self.settle(outcome, &before)
    }

    /// Read the two facts a completed command can destroy. See [`Before`].
    fn before_command(&self) -> Before {
        Before {
            elements: self.selected_elements(),
            solids: referenced_solids(&self.state.document),
        }
    }

    /// Put everything the app derives from the document back in step after a
    /// command changed it, given what it looked like [`Before`].
    ///
    /// Three steps, and the middle one is the one that has always been here:
    ///
    /// 1. **The meshes of solids the document no longer references go.** A
    ///    [`TessCache`](aurora::kernel::tess::TessCache) entry cannot observe that
    ///    its solid was removed — `tess.rs` says so, and
    ///    [`App::delete_selection`] pays the same debt from the other direction
    ///    — so a `Move`, whose kernel op consumes the source, would otherwise
    ///    leave one mesh per move behind for the rest of the session. Dropping
    ///    a mesh is never wrong: the next frame re-tessellates whatever is still
    ///    drawn.
    /// 2. **The adoption scan**, which is the one route from "the document
    ///    changed" to "the GPU knows".
    /// 3. **The selection follows the thing it was on, by
    ///    [`ElementId`]** — `4.3`'s re-seat discipline, keyed differently on
    ///    purpose. The gesture re-seats by [`SolidId`] because a drag knows
    ///    which solid it produced; a typed command does not, and the *element*
    ///    is what survives a transform that replaces its geometry. Without it
    ///    every `Move` would deselect what it just moved and take the gumball
    ///    off screen with it. A `Copy` re-seats nothing — the source's entry
    ///    survives, so the *source* stays selected, which is what makes a second
    ///    `Copy` from the same base point one command rather than a re-pick.
    ///    (The gesture's rule is the other one, deliberately: an Alt-drag
    ///    positions the copy, so the copy is what the user is holding.)
    ///
    /// The curve half is a **prune, not a follow**, and since `4.11` that says
    /// less than it used to: a moved curve keeps its [`DrawnCurveId`] now —
    /// [`Document::curve_mut`] and
    /// [`DrawnCurve::transform`](aurora::model::DrawnCurve::transform) are the
    /// in-place path, and `command/tools/transform.rs#place_curve` is its
    /// caller — so a `Move` leaves nothing here to follow. **The prune stays**,
    /// for the case that still spends a handle: an undo restores a `Document`
    /// in which the selected curve may simply not exist, and no re-seat can
    /// invent it. The handle is generational, so the stale selection is
    /// harmless (`2.9`); it is dropped by [`App::prune_selection`], which the
    /// adoption below runs, so that what the panel says is selected is
    /// something that exists.
    ///
    /// **The re-seat walks the whole set** (`2.12`) in `before`'s order, which
    /// is anchor first, so a `Move` of six columns leaves six selected and the
    /// gumball where the user left it. The rebuilt set is written through
    /// [`App::select_many`] rather than into the fields, so the one writer stays
    /// the one writer.
    fn follow_the_model(&mut self, before: &Before) {
        let after = referenced_solids(&self.state.document);
        for solid in before.solids.difference(&after) {
            self.meshes.invalidate(*solid);
        }
        // Prunes the selection of everything the document stopped referencing,
        // curves included.
        self.adopt_document_solids();

        if before.elements.is_empty() {
            return;
        }
        // Rebuilt from the elements rather than repaired in place: a `Move`
        // replaces every selected solid, so the surviving handles are the ones
        // the elements point at now. `select_many` re-adds them anchor-last, so
        // the walk is reversed to leave the anchor where it started.
        let objects: Vec<ObjectId> = before
            .elements
            .iter()
            .rev()
            .filter_map(|&element| {
                self.solids
                    .iter()
                    .find(|entry| entry.element == element)
                    .and_then(|entry| entry.object)
            })
            .collect();
        if objects.is_empty() {
            return;
        }
        // The curves survive the re-seat: `Add` leaves the curve half of the
        // selection alone, and the adoption above has already dropped any that
        // the command removed.
        self.select_many(&objects, &[], SelectOp::Add);
    }

    /// Act on what one event did: report a refusal, redraw what the model now
    /// holds, and carry out a command no tool answers to.
    ///
    /// **Shared by both routes into the runner, and that is the point.** A typed
    /// line and a click produce the same [`Outcome`], so anything keyed on one —
    /// the undo record, the adoption below — must be keyed in one place or the
    /// two routes drift the first time either grows a step.
    ///
    /// **Returns the sentence the event owes the user, from any of the three
    /// places one can arise** (`2.15`; the third since `TOOL-218`): a tool's
    /// *commit* refusal, said in the kernel's own terms (`ToolError`); a
    /// read-only query's *answer*, carried on [`Outcome::report`]; or
    /// [`App::perform`]'s refusal of a command no tool runs. `None` on every
    /// other path. No two can collide, and the guards below are what make that
    /// a property rather than a hope: `perform` is reached only while
    /// `outcome.commit` is `None`, and a commit is `Ok` or `Err` — so at most
    /// one of the three sentences exists.
    ///
    /// It rides the return value because the session cannot be handed an error
    /// from outside: its error field belongs to the *input* path, is private
    /// with its setter, and is cleared on the next event either way. Until
    /// `2.15` that argument was read as "a command that is over has no
    /// channel", so a commit refusal went to `log::warn!` and nowhere else —
    /// and a `Circle ThreePoint` through three near-collinear picks ended with
    /// nothing drawn and nothing said, which is indistinguishable from a broken
    /// app. The channel is this return: **both** exports at the top of this call
    /// stack ([`Aurora::command_input`] and [`Aurora::pointer_click`]) already
    /// hand back a [`PromptState`], and both write it into
    /// [`PromptState::error`].
    pub(super) fn settle(&mut self, outcome: Outcome, before: &Before) -> Settled {
        // A tool that refuses to commit says why in the kernel's own terms
        // (`ToolError`), and the command has already ended by the time it does.
        // The sentence is *both* logged and returned: the log is for whoever is
        // reading the console, and the return is the only thing the user sees.
        let refused = match &outcome.commit {
            Some(Err(error)) => {
                let sentence = error.to_string();
                log::warn!("aurora: the command could not be completed: {sentence}");
                Some(sentence)
            }
            _ => None,
        };
        // The query's answer (`TOOL-218`): a completed read-only command owes
        // its readout exactly where a refusal would have gone, and the two
        // cannot collide — a commit is either `Ok` or `Err`, so at most one of
        // the two sentences exists.
        let report = outcome.report.clone();

        // The one effect that touches the `Snapshot` is the one that can change
        // which solids the document references — which is the same condition the
        // runner takes its undo record on, and for the same reason.
        if matches!(outcome.commit, Some(Ok(Effect::Model))) {
            self.follow_the_model(before);
        }

        // The contour label hand-off (`TOOL-262`, re-seated by `TOOL-269`): a
        // `ContourLabel` run with no style option typed reports
        // `Effect::Nothing` — the model did not change — so no undo record is
        // taken, but the label the run minted is still owed to the overlay.
        // Since `TOOL-264` a run that set `Height=` or `Decimals=` reports
        // `Model` instead, so the settings write rides the run's one record —
        // and the label lands either way, because this hand-off is gated on
        // the label and not on the effect. It is *recorded* now, not drawn:
        // `TOOL-269` made the label an input to the model-half composition
        // (`wasm_api/draw.rs`'s `CONTOUR_LABEL` cell and producer), so the
        // text survives the next model-half rebuild — the selection change
        // that used to erase the one-shot draw this arm performed.
        if let Some(label) = outcome.contour_label {
            super::draw::record_contour_label(label);
        }

        // Three states are distinguishable here and only one of them is ours: a
        // tool asked a question (the runner is running), a tool ran and
        // committed (`commit` is `Some`), or no tool exists for the command —
        // which is the only case this file performs.
        if let Reply::Started(id) = outcome.reply {
            if !self.runner.is_running() && outcome.commit.is_none() {
                // A performed command's sentence is a refusal in every arm but
                // the listing reports, so the whole return takes the refusal
                // channel — see `Settled::from_perform`.
                return Settled::from_perform(self.perform(id));
            }
        }

        // The other replies this file owns (`1.6`, `1.8`): an answer to a
        // command no tool is running, which today is the `Units` prompt and the
        // two `Level` asks. The runner passed the answer through untouched —
        // its `advance` is a no-op with no active tool, deliberately ("that
        // command belongs to whoever else is driving this session"). The name
        // check is what keeps two prompting commands from landing in each
        // other's arm, and every tool path is excluded twice over: a mid-run
        // tool means `is_running`, and a committing one means `commit` is
        // `Some`.
        //
        // `refused` and `report` leave by this arm and only this one: a commit
        // that resolved either way is a `Some` commit, so the `perform` branch
        // above cannot have run, and neither can the match below (`2.15`). The
        // two sentences cannot coexist — a commit is `Ok` or `Err`, never both.
        if self.runner.is_running() || outcome.commit.is_some() {
            return refused
                .map(Settled::Refusal)
                .or_else(|| report.map(Settled::Report))
                .unwrap_or(Settled::Silent);
        }
        match (&outcome.reply, self.running_command().as_deref()) {
            (Reply::Answered(Answer::Keyword(keyword)), Some(UNITS)) => {
                let keyword = keyword.clone();
                Settled::from_perform(self.apply_display_unit(&keyword))
            }
            // `New` is the listing prompt's only keyword and the session
            // resolves an answer against that list, so the keyword is not
            // re-read here: there is nothing else it can be.
            (Reply::Answered(Answer::Keyword(_)), Some(LEVEL)) => {
                Settled::from_perform(self.ask_level_elevation())
            }
            (Reply::Answered(Answer::Number(elevation)), Some(LEVEL)) => {
                let elevation = *elevation;
                Settled::from_perform(self.create_level(elevation))
            }
            // Two keywords ride this command (`F7b`): `Clear` on the first
            // prompt, `Skip` on the two optional ones. The scratch count is
            // what tells them apart — `Clear` is only offered before anything
            // is collected, `Skip` only at the rotation and scale questions —
            // and each prompt declares only its own, so a word that resolved
            // is the one that prompt offered.
            (Reply::Answered(Answer::Keyword(_)), Some(SITE_LOCATION)) => {
                Settled::from_perform(match self.site_scratch.collected() {
                    0 => self.clear_georef(),
                    // Rotation skipped: ask the scale question instead of
                    // answering it.
                    3 => self.ask_site_scale(),
                    // Scale skipped: place with the defaults.
                    _ => self.place_site_location(),
                })
            }
            (Reply::Answered(Answer::Number(value)), Some(SITE_LOCATION)) => {
                let value = *value;
                Settled::from_perform(self.answer_site_location(value))
            }
            // The z-interval is the only number this command asks for.
            (Reply::Answered(Answer::Number(interval)), Some(CONTOUR)) => {
                let interval = *interval;
                Settled::from_perform(self.place_contour(interval))
            }
            // `ImportTerrain`, the row this split exists for. A run that ends
            // here either placed the terrain — its report is a record, the
            // message channel — or refused it (the memory guard's "would
            // retain ~X past the ceiling", `import_terrain_core`'s `Err`), and
            // a refusal styled as a record is the lie TOOL-275 removes. The
            // `Result` the placement now returns carries the difference.
            (Reply::Answered(Answer::Keyword(_)), Some(IMPORT_TERRAIN)) => {
                Settled::from_import(self.place_import_terrain())
            }
            (Reply::Answered(Answer::Point(point)), Some(IMPORT_TERRAIN)) => {
                let corner = *point;
                Settled::from_import(self.answer_import_terrain_window(corner))
            }
            _ => Settled::Silent,
        }
    }

    /// The canonical name of the command the session is running, if any.
    ///
    /// Owned rather than borrowed because every caller goes on to take
    /// `&mut self`, and the borrow of the spec would still be live.
    fn running_command(&self) -> Option<String> {
        self.session
            .active_command()
            .and_then(|id| self.session.registry().get(id))
            .map(|spec| spec.name().to_owned())
    }

    /// Step the document one record along the undo ring and put the scene back
    /// in step, or say why it was refused.
    ///
    /// **The ring has taken a record per completed command since `1.2`, and
    /// until now nothing spent one.** [`History::undo`] had no call site outside
    /// `command/`'s own tests, so a user drew a wall, pressed Ctrl+Z and watched
    /// nothing at all happen.
    ///
    /// The restore itself is one assignment — `History` overwrites the whole
    /// [`Snapshot`], document and topology together, so there is no half-state a
    /// caller can produce. What this adds is the three things that assignment
    /// invalidates, in [`App::resync`].
    ///
    /// **Refused while a command is running**, naming the command. Two reasons,
    /// and the second is the one that decides it. A mid-flight tool has been
    /// asked questions and has not yet been handed a [`Workspace`](aurora::command::tools::Workspace),
    /// so its own state is not in the ring and would survive an undo it knows
    /// nothing about — it would then commit against a topology that moved under
    /// it. And `3.6`'s `Polyline` already answers `Undo` as a *prompt keyword*,
    /// meaning "drop the last point"; one chord that means "drop the last point"
    /// during `Polyline` and "drop the last command" everywhere else is a chord
    /// whose effect the user cannot predict. Refusing reserves both readings
    /// (**D12**): accepting Ctrl+Z mid-command later is additive, withdrawing it
    /// would not be.
    ///
    /// The refusal is a `String` because it is bound for
    /// [`PromptState::error`], which is where a refused *input* is already
    /// reported — see [`Aurora::undo`]. A [`HistoryError`] is turned into one
    /// here rather than crossing the boundary as a type of its own: nothing in
    /// the chrome would branch on the variant, and its `Display` text is written
    /// for a reader.
    pub(super) fn rewind(&mut self, direction: Rewind) -> Result<(), String> {
        self.refuse_while_running()?;
        // A live gumball gesture is discarded first, for the same reason a
        // mid-flight tool refuses the whole call: since `4.3` a drag ends by
        // committing itself to the model, and one measured against a topology
        // the ring is about to replace would commit a move of geometry that no
        // longer exists. Discarded rather than refused — a drag is a gesture,
        // not a dialogue, and letting go of the button is not an answer the user
        // owes anyone.
        self.cancel_drag();

        // Disjoint fields: the ring assigns over the live state, which is the
        // shape `1.2a` settled on and the reason both live on `App`.
        let App { history, state, .. } = self;
        match direction {
            Rewind::Undo => history.undo(state),
            Rewind::Redo => history.redo(state),
        }
        .map_err(|err: HistoryError| err.to_string())?;

        self.resync();
        Ok(())
    }

    /// Refuse, naming the command, if one is mid-flight.
    ///
    /// **Three callers, one rule** (`1.5`, `F2`): undo, redo, and every route
    /// that replaces the whole [`Snapshot`] from outside the command line — a
    /// load, and a new document. A mid-flight tool has been asked questions and
    /// has not yet been handed a
    /// [`Workspace`](aurora::command::tools::Workspace), so its own state is not
    /// in the ring and would survive a replacement it knows nothing about; it
    /// would then commit into a [`Topology`](aurora::kernel::topo::Topology) that
    /// moved under it, writing an [`Element`](aurora::model::Element) whose
    /// [`SolidId`] names geometry from a document that is no longer open.
    ///
    /// Escape is the way out and the message says so, because "finish it" is the
    /// other one and a user halfway through a `Polyline` will want to hear both.
    pub(super) fn refuse_while_running(&self) -> Result<(), String> {
        match self.running_command() {
            Some(running) => Err(format!(
                "{running} is running; finish it or press Escape first"
            )),
            None => Ok(()),
        }
    }

    /// Make the ring's oldest reachable state the one the app is in now,
    /// discarding what it held.
    ///
    /// **[`Aurora::clear_objects`] is the one caller left** (`F4c`). The `add_*`
    /// boundary used to be the other and rebased for a real reason — it wrote
    /// solids no `Element` referenced, so the ring's floor predated geometry
    /// [`App::solids`] still held — but it now mints elements and takes a
    /// [`History::push`] like any other completed change, and the reason is
    /// gone with the [`ElementId`]-less entries.
    ///
    /// The clear is different: everything it discards is document-held too now,
    /// so an undo across it *would* genuinely reconstruct the scene — and that
    /// is exactly why the ring is still rebased rather than recorded. Whether
    /// the Clear button becomes an undoable command was `2.5`'s decision to
    /// take, and it took it: Clear **stays non-undoable** — its label promises
    /// a reset, and the undoable removal is the `Delete` command
    /// ([`App::delete_selection`]) — so this rebase is settled behaviour rather
    /// than a placeholder.
    ///
    /// Discarding is what the [`History`] API allows: there is no way to rewrite
    /// the floor of a ring in place. It is logged when something was actually
    /// discarded, because losing an undo stack silently is worse than losing it.
    pub(super) fn rebase_history(&mut self) {
        if self.history.can_undo() || self.history.can_redo() {
            log::info!(
                "aurora: clearObjects changed the model outside the undo ring; \
                 discarding {} undo(s) and {} redo(s)",
                self.history.undo_depth(),
                self.history.redo_depth()
            );
        }
        self.history = History::new(&self.state);
    }

    // -----------------------------------------------------------------------
    // Save and load (`F2`). See the module header for what is this file's and
    // what is `persist`'s.
    // -----------------------------------------------------------------------

    /// Carry out a command that has no tool behind it, and end it.
    ///
    /// Dispatch is on the **canonical name**, not on the [`CommandId`]: an id is
    /// opaque and scoped to the registry that issued it, so there is nothing
    /// else to match on until a spec can carry behaviour. The name comes out of
    /// the registry as an owned `String` because performing the command needs
    /// `&mut self` and the borrow of the spec would still be live.
    ///
    /// **The command is finished first, then carried out** (`2.5`). The order
    /// used to be the reverse and nothing cared; `Undo` and `Redo` do. They step
    /// the ring through the same [`App::rewind`] Ctrl+Z takes, and its
    /// running-command refusal must find the session idle: the typed command
    /// *is* the undo, not a mode the undo would be interrupting. Every other arm
    /// is indifferent to the order, and the fallback arm still ends the command,
    /// so an unanswered name cannot leave the user in a mode with no way out but
    /// Escape.
    ///
    /// **The prompting commands are the exception, and they run before the
    /// finish** (`1.6`, `1.8`): each has a question to ask, so finishing first
    /// would end the command the prompt belongs to. They leave the session
    /// running — in `Mode::AwaitingKeyword`, on the session's own tested
    /// machinery — and their answers come back through [`App::settle`]'s answer
    /// arms, the way a tool's answers come back through the runner. Escape
    /// meanwhile is the ordinary [`Session::cancel`], which applies nothing.
    ///
    /// **A model-changing arm takes its own [`History::push`]**, after applying,
    /// which is `F4c`'s pattern at [`Aurora::add_solid`] — this doc used to say
    /// "no undo record, on any path", and that was written when the only arm
    /// moved the camera, before the push-from-the-boundary primitive existed.
    /// `Delete`, `Hide` and `Show` change the [`Snapshot`] and push, so "one
    /// record per completed command" holds for a performed command exactly as it
    /// does for a tool. `ZoomExtents`, `SelAll` and `SelNone` still record
    /// nothing: the camera and the selection are not in a `Snapshot`, and Rhino
    /// does not undo either one.
    ///
    /// **Returns what the user must be told when the command refused** — nothing
    /// selected, nothing to undo — bound for [`PromptState::error`], the channel
    /// a refused input already uses. `None` on success, deliberately, for
    /// [`Aurora::undo`]'s reason: the model visibly changed, and that is the
    /// report.
    pub(super) fn perform(&mut self, id: CommandId) -> Option<String> {
        let name = self
            .session
            .registry()
            .get(id)
            .map(|spec| spec.name().to_owned());
        match name.as_deref() {
            Some(UNITS) => return self.ask_display_unit(),
            Some(LEVEL) => return self.ask_level(),
            Some(SITE_LOCATION) => return self.ask_site_location(),
            Some(IMPORT_TERRAIN) => return self.ask_import_terrain(),
            Some(CONTOUR) => return self.ask_contour_interval(),
            _ => {}
        }
        self.session.finish();
        match name.as_deref() {
            Some(ZOOM_EXTENTS) => {
                self.zoom_to_fit();
                None
            }
            Some(DELETE) => self.delete_selection(),
            Some(HIDE) => self.hide_selection(),
            Some(SHOW) => self.show_hidden(),
            Some(SEL_ALL) => self.select_all(),
            Some(SEL_NONE) => {
                // Nothing-selected is a legal state to ask for again, so there
                // is no refusal here — and no record: the selection is not in a
                // `Snapshot`.
                self.select(None);
                None
            }
            Some(UNDO) => self.rewind(Rewind::Undo).err(),
            Some(REDO) => self.rewind(Rewind::Redo).err(),
            Some(SECTION) => self.perform_section(),
            Some(COMMANDS) => Some(self.commands_listing()),
            Some(other) => {
                log::error!("aurora: `{other}` is registered but nothing performs it");
                None
            }
            None => {
                log::error!("aurora: a command started that its own registry cannot name");
                None
            }
        }
    }

    /// `Delete`: remove the selected element, and every solid that removal
    /// orphaned, as one undoable step (`2.5`).
    ///
    /// The element goes through [`Document::remove_element`], which cascades an
    /// opening with its host — so the topology is settled from a **diff** of
    /// the solids the document references, not from the one solid the selected
    /// entry names: whatever the cascade took goes too, and a solid another
    /// element still references (nothing forbids two naming one, and
    /// [`App::adopt_document_solids`] says so) stays. The sweep itself is
    /// `0.4e`'s [`Topology::remove_solid`](aurora::kernel::topo::Topology::remove_solid),
    /// whose contract also names the caller's half: nothing there can invalidate
    /// a mesh, so each orphan's entry is dropped from the [`TessCache`] here.
    ///
    /// The push comes after both halves are applied — [`History::push`]'s
    /// contract, the same as `add_solid`'s — so one Ctrl+Z restores the element
    /// *and* its geometry: `command/history.rs` pins that round trip in
    /// `undo_of_a_delete_restores_a_solid_the_element_still_references`.
    ///
    /// **This row also decides the Toolbar's Clear button, and decides to leave
    /// it alone** — the decision `F4c` and `2.3` both deferred to it. Clear
    /// stays a non-undoable reset: its label promises exactly that,
    /// [`App::rebase_history`] keeps the promise, and this command is the
    /// undoable removal.
    ///
    /// **The whole selection goes in one record** (`2.12`), objects and curves
    /// together: "select these six columns and delete them" is one act, and six
    /// records would take six Ctrl+Zs to undo an operation the user performed
    /// once. That is the same rule `Show` already follows for the elements it
    /// reveals, and the reason [`History::push`] comes after the last removal
    /// rather than inside the loop.
    ///
    /// **A selected drawn curve is deleted here too** (`2.9`), by the second
    /// loop and not by a second command: `Delete` means "remove what is
    /// selected", and a `DeleteCrv` would be a name the user has to know the
    /// answer to a question the pick already answered. The curve half is the
    /// shorter one because a curve has no semantics to cascade — no class, no
    /// level, no relation, no solid — so [`Document::remove_curve`] is the whole
    /// of it.
    pub(super) fn delete_selection(&mut self) -> Option<String> {
        let elements = self.selected_elements();
        let curves = self.selected_curve_ids();
        if elements.is_empty() && curves.is_empty() {
            return Some("nothing is selected: click an object or a curve, then Delete".to_owned());
        }

        // Referenced before, minus referenced after, is what the removals
        // orphaned — including anything an opening cascade took with them, and
        // including a solid two selected elements shared, which is dropped once.
        let before = referenced_solids(&self.state.document);
        for element in elements {
            if !self.state.document.remove_element(element) {
                // The adoption scan re-seats every entry's element handle, so a
                // dead one here means that scan and this read disagree — the
                // same defect `DocumentSolid::display` logs, reported the same
                // way. The rest of the selection still goes: a partial refusal
                // that also abandoned the objects it *could* remove would leave
                // the user unable to say which half happened.
                log::error!("aurora: the selection names an element the document does not hold");
            }
        }
        let mut removed_curves = 0_usize;
        for curve in curves {
            // A handle nothing re-seats, so an undo past the command that drew
            // the curve legitimately leaves one naming nothing (`2.9`); it is
            // counted rather than logged, and the count decides the refusal
            // below.
            removed_curves += usize::from(self.state.document.remove_curve(curve));
        }
        let after = referenced_solids(&self.state.document);
        let orphaned: Vec<SolidId> = before.difference(&after).copied().collect();
        for solid in &orphaned {
            self.state.topology.remove_solid(*solid);
            self.meshes.invalidate(*solid);
        }

        if orphaned.is_empty() && removed_curves == 0 {
            // Nothing actually left the document — every handle was stale — so
            // there is no record to take and nothing for Ctrl+Z to restore.
            self.select(None);
            self.adopt_document_solids();
            return Some("the selection is no longer in the document".to_owned());
        }

        self.history.push(&self.state);
        // The subject is gone. A stale selection would be harmless — the handles
        // are generational — but a live drag would keep measuring against an
        // object the frame no longer draws.
        self.select(None);
        self.adopt_document_solids();
        None
    }

    /// `Hide`: make every selected element invisible, undoably, and drop the
    /// selection that pointed at them (`2.5`, walking the set since `2.12`).
    ///
    /// The selection goes because everything downstream of it assumes the
    /// object is on screen: the pick cannot reach a hidden object (`2.2`'s walk
    /// is `draw_order`), and the gumball reads [`App::selected_entry`] with no
    /// visibility test — left selected, a hidden object would keep a live
    /// widget floating in empty space, draggable by a user who cannot see what
    /// it moves. Rhino deselects on `Hide` for the same reason.
    ///
    /// **One record for the whole set**, `Delete`'s rule and `Show`'s: hiding
    /// six columns is one act, and one Ctrl+Z brings all six back.
    ///
    /// The push is gated on [`Element::set_visible`]'s *changed* answer — the
    /// bool `element.rs` documents as existing for exactly this caller, so an
    /// already-hidden element cannot cost a Ctrl+Z that visibly does nothing.
    /// Today the gate cannot fire through the viewport: the pick cannot select
    /// what is not drawn. Answered rather than asserted, because a future
    /// selection route need not share the pick's filter.
    ///
    /// **A curve cannot be hidden and the refusal says so**: visibility is an
    /// [`Element`](aurora::model::Element) fact, and a `DrawnCurve` has no
    /// display state to set. Refusing names the reason rather than reporting
    /// "nothing is selected" at a user who can see that something is.
    pub(super) fn hide_selection(&mut self) -> Option<String> {
        let elements = self.selected_elements();
        if elements.is_empty() {
            return Some(if self.selection_len() > 0 {
                "a drawn curve cannot be hidden; select an object, then Hide".to_owned()
            } else {
                "nothing is selected: click an object, then Hide".to_owned()
            });
        }
        let mut hidden = 0_usize;
        for element in elements {
            // Through the document's verb, not `element_mut().set_visible`:
            // `set_element_visible` is where the curve consequence of a hide
            // is named (`TOOL-142`) — a contour parented to the element hides
            // with it, and this is the one path that documents the rule.
            hidden += usize::from(self.state.document.set_element_visible(element, false));
        }
        if hidden == 0 {
            return Some("the selected objects are already hidden".to_owned());
        }
        self.history.push(&self.state);
        self.select(None);
        // The display mirror refresh is `sync_scene`'s second pass, and the
        // adoption runs it — same route as every other document change.
        self.adopt_document_solids();
        None
    }

    /// `Show`: make every hidden element visible again, as one undoable step
    /// (`2.5`).
    ///
    /// All of them, not a selection's worth — and not only because Rhino's
    /// `Show` does: a hidden object is not pickable, so "the hidden elements"
    /// is a set the user has no way left to point at. One command, one record —
    /// eleven elements hidden one by one come back in one `Show`, and one
    /// Ctrl+Z re-hides all eleven.
    pub(super) fn show_hidden(&mut self) -> Option<String> {
        let hidden: Vec<ElementId> = self
            .state
            .document
            .elements()
            .filter(|(_, element)| !element.visible())
            .map(|(id, _)| id)
            .collect();
        if hidden.is_empty() {
            return Some("nothing is hidden".to_owned());
        }
        for id in hidden {
            // `hide_selection`'s verb, for its reason: `Show` is the other
            // half of one rule, and both halves go through the same door.
            self.state.document.set_element_visible(id, true);
        }
        self.history.push(&self.state);
        self.adopt_document_solids();
        None
    }

    /// `Units`, the question half (`1.6`): ask which unit the document should
    /// present lengths in, without ending the command.
    ///
    /// The keywords are [`Unit::ALL`]'s abbreviations — the same spellings the
    /// parser reads as input suffixes (`3500mm`), so the vocabulary is one
    /// vocabulary. `match_prefix`'s exact-match rule is what makes the short
    /// list unambiguous: `m` is exactly `Metre` even though it prefixes `mm`,
    /// and Enter keeps the current unit, which rides in as the default keyword.
    ///
    /// The machinery is all the session's own — [`Session::ask`],
    /// `Mode::AwaitingKeyword`, keyword resolution, Escape-cancels — so this
    /// function holds a question and no logic, per D40: what can be tested on
    /// the host already is, in `session.rs` and `unit.rs`.
    pub(super) fn ask_display_unit(&mut self) -> Option<String> {
        let current = self.state.document.display_unit();
        let mut prompt = Prompt::new("Display unit", Expect::Keyword);
        for unit in Unit::ALL {
            prompt = prompt.keyword(unit.abbreviation());
        }
        if !self.session.ask(prompt.default_to(current.abbreviation())) {
            // Unreachable: `perform` runs on `Started`, so the command is
            // active. Finishing beats leaving a mode with no question in it.
            log::error!("aurora: the Units prompt could not be asked");
            self.session.finish();
        }
        None
    }

    /// `Units`, the answer half (`1.6`): the keyword arrived, so set the
    /// document's display unit, end the command, and record.
    ///
    /// Apply, then finish, then push — the runner's own order (`1.2`), with
    /// [`History::push`] as the primitive because this change never goes
    /// through a tool (`F4c`'s pattern, `Delete`'s precedent). The push is
    /// gated on *changed*, like `Hide`'s: re-affirming the current unit (Enter
    /// at the default) must not cost a Ctrl+Z that visibly does nothing. The
    /// unit lives in the [`Document`], so the snapshot carries it, undo
    /// restores it, a save round-trips it (`persist/doc.rs` encodes it), and
    /// [`App::is_modified`] counts it — all by construction.
    ///
    /// A successful change says nothing, for [`Aurora::undo`]'s reason: the
    /// panel visibly re-reads, and `message` would overwrite the prompt label.
    ///
    /// **Typed input follows the new unit from the next keystroke on** (`1.7`)
    /// with nothing to do here: [`App::dispatch`] hands the session the
    /// document's unit on every event, so this arm changes the document and the
    /// input layer follows, exactly as it does after an undo or a load.
    pub(super) fn apply_display_unit(&mut self, keyword: &str) -> Option<String> {
        let Some(unit) = Unit::parse(keyword) else {
            // The session resolved the keyword against the prompt's own list,
            // so this is a programming error in the list, not user input.
            log::error!("aurora: the Units prompt answered `{keyword}`, which names no unit");
            self.session.finish();
            return None;
        };
        let changed = self.state.document.display_unit() != unit;
        if changed {
            self.state.document.set_display_unit(unit);
        }
        self.session.finish();
        if changed {
            self.history.push(&self.state);
        }
        None
    }

    /// `Level`, the listing half (`1.8`): say what levels the document holds,
    /// and offer to add one.
    ///
    /// **The command that makes `Document::add_level` reachable at all.** The
    /// model has carried levels since `0.6` and nothing outside its own tests
    /// ever called that function, so `Level=Ground` on a `Box` resolved against
    /// an empty candidate set, `D43`'s level-relative placement had no datum to
    /// be relative to, and `F6`'s IFC storeys were built from a list that could
    /// only ever be empty.
    ///
    /// The listing rides in the prompt's own message rather than in a second
    /// channel: `PromptState` carries a message, keywords and an error, and the
    /// message is the one of the three that is not already spoken for. The
    /// panel is where the list *lives* (`listLevels` below); this is the answer
    /// to someone who typed the command.
    ///
    /// **Enter ends it and changes nothing**, because the prompt declares no
    /// default keyword — `Session::input_active` finishes a command whose
    /// prompt has none. `Level` on its own is therefore a question, and asking
    /// it costs neither an undo record nor a modified document.
    pub(super) fn ask_level(&mut self) -> Option<String> {
        let prompt = Prompt::new(self.level_listing(), Expect::Keyword).keyword(NEW);
        if !self.session.ask(prompt) {
            // Unreachable for `ask_display_unit`'s reason: `perform` runs on
            // `Started`, so the command is active.
            log::error!("aurora: the Level prompt could not be asked");
            self.session.finish();
        }
        None
    }

    /// `Level`, the second question (`1.8`): `New` was answered, so ask where
    /// the new level sits.
    ///
    /// A [`Expect::Number`] prompt, which means the elevation is read in the
    /// document's display unit and arrives here in metres (`1.7`) — `3000`
    /// under a millimetre document is a level at 3 m, and `3000mm` is the same
    /// level, not one 3 km up. The unit is named in the message because that is
    /// the fact the number depends on, and a negative answer is ordinary: a
    /// basement is a level below the origin.
    ///
    /// The name is resolved for the *message* only. It is read again when the
    /// level is created, so a `Name=` typed after this question still names the
    /// level — the option outlives the prompt, and the last write wins.
    fn ask_level_elevation(&mut self) -> Option<String> {
        let name = self.new_level_name();
        let unit = self.state.document.display_unit();
        let prompt = Prompt::number(format!("Elevation of {name} ({})", unit.abbreviation()));
        if !self.session.ask(prompt) {
            log::error!("aurora: the Level elevation prompt could not be asked");
            self.session.finish();
        }
        None
    }

    /// `Level`, the answer half (`1.8`): the elevation arrived, so add the
    /// level, end the command, and record.
    ///
    /// Apply, then finish, then push — [`App::apply_display_unit`]'s order and
    /// `F4c`'s primitive, because this change never goes through a tool. The
    /// level lives in the [`Document`], so the snapshot carries it, one Ctrl+Z
    /// removes it, a save round-trips it (`persist/doc.rs` encodes the level
    /// arena) and [`Aurora::is_modified`] counts it — all by construction, and
    /// none of it re-implemented here.
    ///
    /// **A name that a level already answers to is refused**, case-insensitively,
    /// because `Level=` resolves a typed name through the same prefix match the
    /// command line uses everywhere: two levels called `Ground` would make
    /// *both* unnameable, and a datum nothing can be placed on is worse than a
    /// refused command. Refused now and accepted later is the reversible
    /// direction (`D12`) — the day levels carry a user-visible id, duplicate
    /// names stop being ambiguous and this check can go.
    ///
    /// Rename, re-elevation and deletion are deliberately not here: each needs
    /// an answer about what happens to the elements hosted on the level, and
    /// `D43` already states the re-elevation semantics a later row implements.
    /// Each arrives as another keyword on this command (`D12`).
    fn create_level(&mut self, elevation: f64) -> Option<String> {
        let name = self.new_level_name();
        if self.level_named(&name) {
            self.session.finish();
            return Some(format!(
                "a level called `{name}` already exists; \
                 type `Level` again with {NAME}=<another name>"
            ));
        }
        let Some(level) = Level::new(&name, elevation) else {
            // Unreachable: `Expect::Number` refuses a length that is not finite
            // in metres, so a non-finite elevation cannot arrive from the
            // command line. Reported rather than unwrapped, because the one way
            // it could change is a new answer route.
            log::error!("aurora: the Level prompt answered a non-finite elevation");
            self.session.finish();
            return Some("that elevation is not a number a level can sit at".to_owned());
        };
        self.state.document.add_level(level);
        self.session.finish();
        self.history.push(&self.state);
        // Nothing to say: the panel re-reads the list and the new level is in
        // it — `Aurora::undo`'s reason for staying quiet on success.
        None
    }

    /// The name the level being created will carry: what `Name=` set, or a
    /// minted one.
    ///
    /// Trimmed, and an all-blank value counts as unset — the same reading
    /// `ElementOptions` gives a bare `Level=`, so `Name=` and `Name=   ` mean
    /// "you choose" rather than naming a level nobody can type.
    fn new_level_name(&self) -> String {
        match self.session.option(NAME) {
            Some(Some(typed)) if !typed.trim().is_empty() => typed.trim().to_owned(),
            _ => self.minted_level_name(),
        }
    }

    /// `Level 1`, `Level 2`, … — the first such name no level answers to.
    ///
    /// Revit's convention, and it has to be unique for the same reason
    /// [`App::create_level`] refuses a duplicate: a minted name that collided
    /// would be a level the user could not name in `Level=`.
    ///
    /// The search is bounded by the pigeonhole principle rather than by a
    /// guess: among `count + 1` candidates at most `count` can be taken, so one
    /// of them is always free. The fallback is unreachable and total.
    fn minted_level_name(&self) -> String {
        (1..=self.state.document.level_count() + 1)
            .map(|n| format!("{LEVEL} {n}"))
            .find(|name| !self.level_named(name))
            .unwrap_or_else(|| LEVEL.to_owned())
    }

    /// Whether a level already answers to `name`, ASCII-case-insensitively.
    ///
    /// Case-insensitive because that is how `Level=ground` resolves against
    /// `Ground` — `command/registry.rs`'s `match_prefix` — so `ground` and
    /// `Ground` are one name as far as the user can tell.
    fn level_named(&self, name: &str) -> bool {
        self.state
            .document
            .levels()
            .any(|(_, level)| level.name().eq_ignore_ascii_case(name))
    }

    /// The document's levels as the `Level` prompt says them: lowest first,
    /// each with its elevation in the display unit.
    ///
    /// Lowest first is [`Document::levels_by_elevation`]'s order, which is what
    /// a storey selector shows and what a reader means by "the levels" —
    /// insertion order would put a basement wherever it was typed.
    fn level_listing(&self) -> String {
        let unit = self.state.document.display_unit();
        let levels: Vec<String> = self
            .state
            .document
            .levels_by_elevation()
            .into_iter()
            .filter_map(|id| self.state.document.level(id))
            .map(|level| {
                format!(
                    "{} {}",
                    level.name(),
                    format_length(level.elevation(), unit)
                )
            })
            .collect();
        let known = match levels.is_empty() {
            true => "No levels yet".to_owned(),
            false => format!("Levels: {}", levels.join(", ")),
        };
        format!("{known} — {NEW} adds one, {NAME}=<name> names it")
    }

    /// `Section`, the performed command (`TOOL-152`): store a section cut
    /// against the document, on a stored frame `Name=` gives.
    ///
    /// **The command that makes `Document::add_section` reachable at all** —
    /// the same gap `Level` filled for `add_level`, and the same shape of
    /// answer: this is the producer the drawing tier's third source had been
    /// missing, because a section the user cannot *name* is a cut nothing
    /// can draw. One shot, not a prompting command: the frame's name arrives
    /// as `Name=`, so `Section Name=A` either stores the cut or refuses, and
    /// a bare `Section` lists the stored sections the way a bare `Level`
    /// lists the levels.
    ///
    /// **The frame is resolved, then *copied*.** [`Document::frame_named`]
    /// answers "what is called that" today — a level's frame or a stored
    /// one — and the section stores the answer, not the reference: re-saving
    /// the frame under a new position afterwards does not move a drawing the
    /// user already made, which is what "the section stays where it was
    /// cut" means. The ambiguity and absence the `CPlane` command reports
    /// are this command's refusals too, in its words — a name nothing
    /// answers to, with the candidates named, is `ToolError::UnknownFrame`'s
    /// sentence at the performed-command layer.
    ///
    /// Apply, then push — [`App::create_level`]'s order and `F4c`'s
    /// primitive, because this change never goes through a tool: one record
    /// for the run, and one Ctrl+Z withdraws the section. The export reads
    /// the same list ([`Aurora::export_dxf`]), so the cut the user named is
    /// the cut the next DXF draws.
    fn perform_section(&mut self) -> Option<String> {
        let typed = match self.session.option(NAME) {
            Some(Some(typed)) if !typed.trim().is_empty() => typed.trim().to_owned(),
            _ => {
                // Bare `Section`: a question, and asking it costs nothing —
                // `ask_level`'s rule. The listing is the report.
                return Some(self.section_listing());
            }
        };
        let Some(frame) = self.state.document.frame_named(&typed) else {
            let candidates: Vec<String> = self
                .state
                .document
                .named_frames()
                .map(|(name, _)| name.to_owned())
                .collect();
            let known = match candidates.is_empty() {
                true => "nothing has a name yet".to_owned(),
                false => format!("the names are: {}", candidates.join(", ")),
            };
            return Some(format!(
                "no frame is called `{typed}` — {known}; store one with `CPlane Save Name=<name>` first"
            ));
        };
        self.state.document.add_section(&typed, frame);
        self.history.push(&self.state);
        // The report says where the cut landed and where it is seen: the
        // panel lists it from the next model change (`TOOL-209`), and the
        // next DXF export draws it on its own layer.
        let origin = frame.origin();
        Some(format!(
            "section `{typed}` stored — cut at ({:.3}, {:.3}, {:.3}), listed in the Sections panel and drawn on its own layer by the next DXF export",
            origin.x, origin.y, origin.z
        ))
    }

    /// The document's stored sections as a bare `Section` says them: a name
    /// and where its cut sits, in insertion order — the order the export
    /// draws them.
    fn section_listing(&self) -> String {
        let sections: Vec<String> = self
            .state
            .document
            .sections()
            .map(|(name, frame)| {
                let origin = frame.origin();
                format!(
                    "{name} at ({:.3}, {:.3}, {:.3})",
                    origin.x, origin.y, origin.z
                )
            })
            .collect();
        match sections.is_empty() {
            true => format!(
                "No sections yet — {NAME}=<a stored frame> cuts one; `CPlane Save` stores a frame"
            ),
            false => format!("Sections: {}", sections.join(", ")),
        }
    }

    /// `Commands`, the whole command (`TOOL-222`): every registered command's
    /// canonical name with its aliases, composed from the live registry.
    ///
    /// **Derived, never listed** — the same rule `command_names` already keeps
    /// for the dropdown: the content is `registry.iter()` read out, so a
    /// command registered tomorrow is listed with no edit here, and a hand-
    /// maintained table that drifts from the registry is impossible by
    /// construction. Canonical name first, then the aliases in their
    /// declaration order — the short forms are *attached* (TOOL-212's plan
    /// plus the specs' own), not resolved for, so what prints is exactly what
    /// resolves.
    ///
    /// Rides [`App::perform`]'s report channel, where `Section`'s listing and
    /// `Distance`'s readout already go — no new surface, and the chrome's
    /// overlay ([`Aurora::commandCatalog`], the D12 export the brief names)
    /// renders the same answer as a scrollable list.
    fn commands_listing(&self) -> String {
        let mut entries: Vec<String> = self
            .session
            .registry()
            .iter()
            .map(|(_, spec)| catalog_entry(spec))
            .collect();
        entries.sort_by_key(|a| a.to_ascii_lowercase());
        format!("Commands: {}", entries.join(", "))
    }

    /// `SiteLocation`, the question half (`F7b`): say where the document sits,
    /// and start collecting the five numbers that would move it.
    ///
    /// **The command that makes `Document::set_georef` reachable at all.** The
    /// model has carried a georeference since `0.6` and nothing outside its own
    /// tests and the exporters ever set one, so every IFC export landed
    /// `NotGeoreferenced` and `PlanCoordinates::Site` could only refuse. This is
    /// the producer the model had been missing, for `Level`'s reason at
    /// [`App::ask_level`], and it is here rather than in `command/tools` for
    /// the same reason `Units` and `Level` are: it edits the [`Document`]
    /// directly and asks its questions through the session, so there is no
    /// `Tool` to register.
    ///
    /// The current location rides in the prompt's own message, for `ask_level`'s
    /// reason. The prompt itself is the **first question** — the easting — with
    /// `Clear` as its one keyword: a number answers it and starts the sequence,
    /// `Clear` lifts the georeference off, and Enter (no default) ends the
    /// command and changes nothing. One prompt serves all three because
    /// `answer_keyword` resolves a typed word against the prompt's keywords
    /// whatever the prompt otherwise expects, so a `Clear` typed at a number
    /// prompt is still the `Clear` keyword.
    fn ask_site_location(&mut self) -> Option<String> {
        self.site_scratch = SiteScratch::default();
        let message = format!(
            "{} — {}",
            self.georef_listing(),
            self.site_location_prompt(0)
        );
        let prompt = Prompt::number(message).keyword(CLEAR);
        if !self.session.ask(prompt) {
            // Unreachable for `ask_display_unit`'s reason: `perform` runs on
            // `Started`, so the command is active.
            log::error!("aurora: the SiteLocation prompt could not be asked");
            self.session.finish();
        }
        None
    }

    /// `SiteLocation`, the answers (`F7b`): the numbers arrive one at a time,
    /// so collect each into the scratch and ask the next question, or place
    /// the site once the fifth is in.
    ///
    /// **The collected answers ride in [`App::site_scratch`], not in the
    /// session.** A tool keeps its mid-flight state on itself and the session
    /// holds none (`D38`), and this command is a tool in that respect if no
    /// other: the session is the parser and the prompt, and a value it has not
    /// been asked to remember is not its business. The scratch is cleared by
    /// `ask_site_location` when the command starts and read by
    /// `place_site_location` when it ends, and an Escape between the two drops
    /// the command without reading it, which costs nothing.
    ///
    /// The first three numbers are lengths, so they arrive in metres through
    /// the display unit (`1.7`) — an easting typed under a millimetre document
    /// is a real number of millimetres, which is the reading every length
    /// prompt gives and the one the `1.7` tag exists to keep. The last two are
    /// **dimensionless** — degrees, and a ratio — and `Expect::Number` is a
    /// *length* (`1.7`'s own doc says a count is a new variant rather than a
    /// widening of this one), so both arrive multiplied by the display unit's
    /// scale, and the multiply is undone here. `convert_from_metres` recovers
    /// the typed digits exactly: the unitless case is the multiply itself
    /// reversed, and a suffixed `0.9996mm` — meaningless, but lexable — lands
    /// on the same digits, which is the only reading a dimensionless answer
    /// can honestly give.
    fn answer_site_location(&mut self, value: f64) -> Option<String> {
        let step = self.site_scratch.collected();
        let unit = self.state.document.display_unit();
        match step {
            0 => self.site_scratch.easting = Some(value),
            1 => self.site_scratch.northing = Some(value),
            2 => self.site_scratch.height = Some(value),
            3 => self.site_scratch.rotation = Some(unit.convert_from_metres(value, 1)),
            4 => {
                let scale = unit.convert_from_metres(value, 1);
                // Refused at the prompt, not discovered at the placement: a
                // non-positive scale is no similarity (`MapConversion::new`
                // says why), and a refusal here leaves the command running so
                // the user can answer again, which a build error at the end
                // could not.
                if scale <= 0.0 {
                    return self.ask_site_scale_with("scale must be positive");
                }
                self.site_scratch.scale = Some(scale);
                return self.place_site_location();
            }
            _ => unreachable!("five questions are all there are"),
        }
        self.ask_site_step(step + 1)
    }

    /// Ask the `step`-th question, plain.
    fn ask_site_step(&mut self, step: usize) -> Option<String> {
        self.ask_site_prompt(self.site_location_prompt(step))
    }

    /// The scale question, from the rotation answer or a `Skip`.
    fn ask_site_scale(&mut self) -> Option<String> {
        self.ask_site_prompt(self.site_location_prompt(4))
    }

    /// The scale question again, after a refused answer, with the reason said.
    fn ask_site_scale_with(&mut self, reason: &str) -> Option<String> {
        self.ask_site_prompt(format!("{reason} — {}", self.site_location_prompt(4)))
    }

    /// Ask one `SiteLocation` number question, attaching `Skip` to the two
    /// optional ones.
    ///
    /// `Skip` rather than a default keyword: a default answers Enter with the
    /// keyword, which is the same routing either way — but a keyword chip that
    /// reads `0` or `1` would state a *value*, and `Skip` states what the user
    /// means, which is "leave it". Enter still ends the command at these two
    /// prompts (no default), and ending mid-sequence changes nothing.
    fn ask_site_prompt(&mut self, message: String) -> Option<String> {
        let mut prompt = Prompt::number(message);
        if self.site_scratch.collected() >= 3 {
            prompt = prompt.keyword(SKIP);
        }
        if !self.session.ask(prompt) {
            log::error!("aurora: the SiteLocation prompt could not be asked");
            self.session.finish();
        }
        None
    }

    /// `SiteLocation`, the `Clear` half (`F7b`): lift the georeference off.
    ///
    /// Apply, then finish, then push — `apply_display_unit`'s order and `F4c`'s
    /// primitive. Gated on *changed*, for `apply_display_unit`'s reason:
    /// clearing a document with no georeference must not cost a Ctrl+Z that
    /// visibly does nothing.
    fn clear_georef(&mut self) -> Option<String> {
        let changed = self.state.document.is_georeferenced();
        if changed {
            self.state.document.set_georef(None);
        }
        self.session.finish();
        if changed {
            self.history.push(&self.state);
        }
        None
    }

    /// Place the site: build the conversion from the collected answers, end
    /// the command, and record.
    ///
    /// The values come out of [`App::site_scratch`], and
    /// `MapConversion::with_rotation` re-checks them, for `create_level`'s
    /// reason: the number prompts refuse a non-finite value and the scale
    /// prompt refuses a non-positive one (see `site_location_prompt`), so a
    /// `None` here is a programming error, not user input. The CRS rides in as
    /// a `Crs=` option, defaulting to the document's current one when the user
    /// types nothing; the vertical datum rides in as a `Datum=` option
    /// (`TOOL-138`), staying undeclared when the user types nothing.
    fn place_site_location(&mut self) -> Option<String> {
        let scratch = self.site_scratch;
        let crs = self.site_location_crs();
        let datum = self.site_location_datum();
        // Rotation and scale default rather than unwrap: the two optional
        // answers, 0° and 1×, which the prompts state. The three lengths are
        // always present — the question sequence collects them in order — so
        // a missing one is a programming error, reported rather than unwrapped.
        let (Some(easting), Some(northing), Some(height)) =
            (scratch.easting, scratch.northing, scratch.height)
        else {
            log::error!("aurora: SiteLocation ended with a length uncollected");
            self.session.finish();
            return Some("the site location was not fully answered".to_owned());
        };
        let conversion = MapConversion::with_rotation(
            ProjectedCrs::named(crs),
            easting,
            northing,
            height,
            scratch.rotation.unwrap_or(0.0).to_radians(),
            scratch.scale.unwrap_or(1.0),
        );
        // The datum is a declaration layered on the built conversion
        // (`TOOL-138`), never a constructor argument — `with_vertical_datum`'s
        // own note says why: an optional attribute the IFC4 base type does not
        // have, so `None` only ever means *nobody said*, which is the value
        // the resolution rule reads.
        let conversion = conversion.map(|conversion| match datum {
            Some(datum) => conversion.with_vertical_datum(datum),
            None => conversion,
        });
        let Some(conversion) = conversion else {
            log::error!("aurora: the SiteLocation answers could not build a georeference");
            self.session.finish();
            return Some("that georeference is not one the document can hold".to_owned());
        };
        self.state.document.set_georef(Some(conversion));
        self.session.finish();
        self.history.push(&self.state);
        // Nothing to say: the status bar's site readout and the IFC export's
        // `NotGeoreferenced` both re-read the document — `Aurora::undo`'s
        // reason for staying quiet on success.
        None
    }

    /// The CRS the conversion being built will carry: what `Crs=` set, or the
    /// document's current one, or the default.
    ///
    /// Trimmed, and an all-blank value counts as unset — the same reading
    /// `new_level_name` gives a bare `Name=`, so `Crs=` and `Crs=   ` mean
    /// "keep what is there" rather than naming a grid nobody can type.
    fn site_location_crs(&self) -> String {
        match self.session.option(CRS) {
            Some(Some(typed)) if !typed.trim().is_empty() => typed.trim().to_owned(),
            _ => match self.state.document.georef() {
                Some(map) => map.target_crs().name().to_owned(),
                None => "EPSG:25832".to_owned(),
            },
        }
    }

    /// The vertical datum the conversion being built will declare (`TOOL-138`):
    /// what `Datum=` set, or the document's current one, or none.
    ///
    /// Shaped exactly like [`App::site_location_crs`] so F9d's import flow
    /// takes the same answer through the same seam (the option's own note says
    /// why that reuse matters). Three honest states, and none of them invents
    /// a value: a typed name is trimmed and declared verbatim
    /// ([`VerticalDatum::named`]'s contract — the codec round-trips what it
    /// was handed, and [`VerticalDatum::same_as`] owns the one comparison
    /// that may fold case and space); an unset option carries the document's
    /// existing declaration forward, the way `Crs=` carries its current
    /// value; and a bare `Datum=` is a declaration of *nothing*, which lifts
    /// a datum the document already holds — because `None` means *not
    /// recorded*, never "sea level", and clearing must be reachable from the
    /// chrome the same way [`CLEAR`] lifts the whole georeference.
    fn site_location_datum(&self) -> Option<VerticalDatum> {
        match self.session.option(DATUM) {
            Some(Some(typed)) if !typed.trim().is_empty() => {
                Some(VerticalDatum::named(typed.trim()))
            }
            Some(_) => None,
            None => self
                .state
                .document
                .georef()
                .and_then(|map| map.vertical_datum().cloned()),
        }
    }

    /// The document's georeference as the `SiteLocation` prompt says it.
    ///
    /// One line naming the CRS, the point it puts the model origin at, the
    /// rotation and scale it applies, and the vertical datum it declares — the
    /// facts a user needs to confirm before changing them, in metres and
    /// degrees as the readout states them. The datum is named like the others
    /// (`TOOL-138`): an undeclared one reads `datum none`, which is a fact
    /// about the document — *not recorded*, never "sea level" — and saying it
    /// is what tells the user a `Datum=` answer is theirs to give.
    fn georef_listing(&self) -> String {
        let known = match self.state.document.georef() {
            Some(map) => {
                let datum = match map.vertical_datum() {
                    Some(datum) => datum.name().to_owned(),
                    None => "none".to_owned(),
                };
                format!(
                    "{}: easting {:.3}, northing {:.3}, height {:.3}, rotation {:.2}°, scale {}, datum {}",
                    map.target_crs().name(),
                    map.eastings(),
                    map.northings(),
                    map.orthogonal_height(),
                    map.rotation().to_degrees(),
                    map.scale(),
                    datum,
                )
            }
            None => "No georeference".to_owned(),
        };
        format!("{known} — answer five numbers to place it, {CLEAR} lifts it off")
    }

    /// The message for the `step`-th question, in the order they are asked.
    ///
    /// The unit is named in the length questions because that is the fact the
    /// number depends on (`1.7`), and degrees are named in the rotation one
    /// because an angle is no kind of length. The two optional answers state
    /// their default, so the user knows Enter stands for something.
    fn site_location_prompt(&self, step: usize) -> String {
        let unit = self.state.document.display_unit();
        match step {
            0 => format!("Easting of the model origin ({})", unit.abbreviation()),
            1 => format!("Northing of the model origin ({})", unit.abbreviation()),
            2 => format!("Height of the model origin ({})", unit.abbreviation()),
            3 => format!("Rotation from grid east to the model's +X (degrees, {SKIP} keeps 0)"),
            4 => format!("Scale of the map grid ({SKIP} keeps 1)"),
            _ => unreachable!("five questions are all there are"),
        }
    }

    /// `ImportTerrain`, the question half (`F9d`): hold the file's bytes and
    /// ask how much of the grid to import.
    ///
    /// **The command-line door into [`App::import_terrain`]**, for a user whose
    /// DEM is already at hand — the chrome's file dialog is the other, and both
    /// land in the same method, so the two routes cannot drift. The bytes are
    /// delivered by [`Aurora::import_terrain_bytes`] before this runs (the
    /// chrome read them off disk; no path crosses the boundary), and the grid's
    /// declared extent rides in the prompt's message for `ask_level`'s reason:
    /// a `Window=` is placed against the file's own numbers, not a guess.
    ///
    /// The prompt expects a **point**, with `All` as its one keyword: `All`
    /// imports the whole grid (windowed by `Window=` when that option is set),
    /// and two corner picks trace the window in the viewport instead. The
    /// corners are model coordinates — the user is pointing at the ground the
    /// building stands on — so they cross into map coordinates through the
    /// georef, which this command therefore requires: an ungeoreferenced
    /// document imports its whole grid, re-anchored, and the prompt says so
    /// rather than offering corners it cannot honour.
    fn ask_import_terrain(&mut self) -> Option<String> {
        let held = TERRAIN_SCRATCH.with(|scratch| {
            scratch
                .borrow()
                .as_ref()
                .map(|held| (held.sw, held.ne, held.dims, held.cell, held.crs.clone()))
        });
        let Some((sw, ne, dims, cell, crs)) = held else {
            // The export that delivers the bytes runs first; reaching the
            // command without them is a programming error, not user input.
            log::error!("aurora: ImportTerrain started with no DEM bytes held");
            self.session.finish();
            return Some("no terrain file was read; pick a .asc first".to_owned());
        };
        let georeferenced = self.state.document.is_georeferenced();
        // TOOL-143's fact, said before the user places anything: the file's
        // own CRS declaration, or that it made none. A mismatch refuses at
        // the placement with both named; the prompt's job is that the user
        // is never *surprised* by what the file claimed.
        let crs_said = match &crs {
            Some(crs) => format!(", CRS {crs}"),
            None => ", no CRS declared".to_owned(),
        };
        // TOOL-213's cost, said before the user answers anything: the file's
        // own cell size, and what full resolution retains. The typed-answer
        // guard refuses a `Stride=` whose retained set passes the ceiling —
        // the prompt states the number so that refusal is advice seen
        // coming, not a wall discovered after the fact. The window the user
        // is about to place can only shrink the kept grid, so the whole-grid
        // figure is the honest upper bound to state here.
        let estimate = aurora::persist::estimate_retained_import(dims.0, dims.1);
        let cost_said = match estimate.stride_to_fit {
            Some(n) => format!(
                "; at {cell} m cells the whole grid retains ~{} — past the {} ceiling, \
                 so `Stride={n}` (~{} kept) is the least decimation admitted",
                format_bytes(estimate.retained_bytes),
                format_bytes(aurora::persist::RETAINED_IMPORT_CEILING_BYTES),
                format_bytes(aurora::persist::retained_import_bytes(
                    dims.0.div_ceil(n),
                    dims.1.div_ceil(n)
                )),
            ),
            None => format!(
                "; at {cell} m cells the whole grid retains ~{}",
                format_bytes(estimate.retained_bytes),
            ),
        };
        let message = format!(
            "the grid covers ({:.1}, {:.1}) to ({:.1}, {:.1}) at {} × {} samples{crs_said}{cost_said} — \
             {ALL} imports it whole{}",
            sw.0,
            sw.1,
            ne.0,
            ne.1,
            dims.0,
            dims.1,
            if georeferenced {
                ", or pick the window's first corner"
            } else {
                " (the document is not georeferenced, so the window re-anchors \
                 to the model origin; pick corners is unavailable)"
            }
        );
        let prompt = Prompt::new(message, Expect::Point).keyword(ALL);
        if !self.session.ask(prompt) {
            // Unreachable for `ask_display_unit`'s reason: `perform` runs on
            // `Started`, so the command is active.
            log::error!("aurora: the ImportTerrain prompt could not be asked");
            self.session.finish();
        }
        None
    }

    /// `ImportTerrain`, the corner picks (`F9d`): the first corner is held and
    /// asks for the second; the second places. Both arrive as model points and
    /// cross into the grid's easting/northing at the placement — one
    /// conversion, at the one place both are known.
    fn answer_import_terrain_window(&mut self, corner: DVec3) -> Result<Option<String>, String> {
        if !self.state.document.is_georeferenced() {
            // The prompt said corners are unavailable here; a scripted or
            // stale answer is ordinary input, refused with the reason.
            return Err(
                "the document is not georeferenced; answer `All` and the window re-anchors"
                    .to_owned(),
            );
        }
        let picked = TERRAIN_SCRATCH.with(|scratch| {
            let mut scratch = scratch.borrow_mut();
            let held = scratch.as_mut()?;
            held.corners.push(corner);
            Some(held.corners.len())
        });
        match picked {
            Some(1) => {
                let prompt = Prompt::new("Second corner of the window".to_owned(), Expect::Point);
                if !self.session.ask(prompt) {
                    log::error!("aurora: the ImportTerrain window prompt could not be asked");
                    self.session.finish();
                }
                // The first corner asked the second's question; the run is
                // mid-flight and owes no sentence yet.
                Ok(None)
            }
            // The second corner: place with both.
            Some(_) => self.place_import_terrain(),
            // No scratch held — the bytes never arrived, which
            // `ask_import_terrain` already refuses; a bare corner is the same
            // refusal one prompt later.
            None => {
                self.session.finish();
                Err("no terrain file was read; pick a .asc first".to_owned())
            }
        }
    }

    /// `ImportTerrain`, the placement (`F9d`): resolve the options, run the
    /// pipeline, end the command, and say what came of it.
    ///
    /// The options resolve first, so a typo in one refuses before any byte is
    /// parsed — `mint_extrusion`'s rule about not leaving orphans behind a
    /// failed option, applied where the orphan would be a read. The window is
    /// the `Window=` bbox, or the two picked corners crossed into the grid's
    /// coordinates through the georef (model metres are map metres, per
    /// TOOL-140's horizontal rule); `Base=`, `Stride=` and `Fill=` arrive in
    /// the units their questions state, and `Datum=` reads exactly like
    /// [`App::site_location_datum`], the seam TOOL-138 shaped for this reuse.
    fn place_import_terrain(&mut self) -> Result<Option<String>, String> {
        let import = match self.terrain_import_options() {
            Ok(import) => import,
            Err(refusal) => {
                self.session.finish();
                TERRAIN_SCRATCH.with(|scratch| *scratch.borrow_mut() = None);
                return Err(refusal);
            }
        };
        let held = TERRAIN_SCRATCH.with(|scratch| scratch.borrow_mut().take());
        let Some(held) = held else {
            log::error!("aurora: ImportTerrain placed with no DEM bytes held");
            self.session.finish();
            return Err("no terrain file was read; pick a .asc first".to_owned());
        };
        let mut import = import;
        // The sidecar rides with the bytes it was delivered beside: the CRS
        // guard reads it at the seam, and the two doors cannot drift because
        // both land in `import_terrain`.
        import.prj = held.prj.clone();
        // Two picked corners override nothing: `Window=` and a pick both
        // answer "how much of the grid", and the option wins because it is
        // the one the user typed last — the same last-write-wins rule `Name=`
        // follows through a `Level` run.
        if import.window.is_none() && held.corners.len() == 2 {
            import.window = self.state.document.georef().map(|map| {
                let a = map.map_from_model(held.corners[0]);
                let b = map.map_from_model(held.corners[1]);
                (
                    glam::DVec2::new(a.x.min(b.x), a.y.min(b.y)),
                    glam::DVec2::new(a.x.max(b.x), a.y.max(b.y)),
                )
            });
        }
        // TOOL-213's memory guard, on the typed-answer path where a stride
        // can be named: the retained set of the *answered* window at the
        // *answered* stride, estimated before a mesh exists, and refused —
        // with the measured numbers and the `Stride=` that fits — when it
        // passes the ceiling. This is the D88 amendment the row's brief
        // states: past the ceiling the import cannot succeed, it can only be
        // killed by the tab after the bytes are gone, so the refusal here is
        // the advice seen coming that the prompt already priced.
        //
        // Windowed imports skip the estimate when the user placed corners or
        // typed `Window=`: the kept shape then depends on the scan's own
        // window resolution, and pricing it here would duplicate
        // `plan_scan`'s arithmetic for the one case already shrunk by
        // intent. The whole-grid `All` answer is the trap the guard exists
        // for — it is the answer whose kept shape is the file's own.
        if import.window.is_none() && held.corners.len() < 2 {
            let (cols, rows) = held.dims;
            let kept = import
                .stride
                .map_or((cols, rows), |n| (cols.div_ceil(n), rows.div_ceil(n)));
            let estimate = aurora::persist::estimate_retained_import(kept.0, kept.1);
            if estimate.retained_bytes > aurora::persist::RETAINED_IMPORT_CEILING_BYTES {
                self.session.finish();
                TERRAIN_SCRATCH.with(|scratch| *scratch.borrow_mut() = None);
                let advice = match estimate.stride_to_fit {
                    Some(n) => format!(
                        "; `Stride={n}` keeps the import at ~{}",
                        format_bytes(aurora::persist::retained_import_bytes(
                            kept.0.div_ceil(n),
                            kept.1.div_ceil(n)
                        ))
                    ),
                    None => String::new(),
                };
                return Err(format!(
                    "this import would retain ~{} — the grid, its display meshes \
                     and undo records — past the {} ceiling the WASM tab \
                     holds (~4 GB; the measured 8192² tile is 5.7 GB at display \
                     stride 8 and ~16 GB at full resolution){advice}",
                    format_bytes(estimate.retained_bytes),
                    format_bytes(aurora::persist::RETAINED_IMPORT_CEILING_BYTES),
                ));
            }
        }
        let result = self.import_terrain(&held.bytes, &import);
        self.session.finish();
        match result {
            Ok((_, outcome)) => Ok(Some(terrain_report(&outcome))),
            Err(refusal) => Err(refusal),
        }
    }

    /// The options one `ImportTerrain` run resolves, each in the units its
    /// option states. A refusal names the option and stops before any work —
    /// `create_level`'s pattern of refusing at the prompt rather than after
    /// the fact.
    fn terrain_import_options(&self) -> Result<TerrainImport, String> {
        let unit = self.state.document.display_unit();
        let datum = match self.session.option(TERRAIN_DATUM) {
            Some(Some(typed)) if !typed.trim().is_empty() => {
                Some(VerticalDatum::named(typed.trim()))
            }
            // A bare `Datum=` declares nothing, lifting the document's own
            // declaration for this import — `site_location_datum`'s rule,
            // reused because the option was shaped for exactly this (TOOL-138).
            Some(_) => None,
            None => self
                .state
                .document
                .georef()
                .and_then(|map| map.vertical_datum().cloned()),
        };
        let base = match self.session.option(BASE) {
            Some(Some(typed)) => {
                let typed = typed.trim();
                let magnitude: f64 = typed
                    .parse()
                    .map_err(|_| format!("{BASE}= expects a number, got `{typed}`"))?;
                Some(unit.convert_to_metres(magnitude, 1))
            }
            Some(None) => None,
            None => None,
        };
        let stride = match self.session.option(STRIDE) {
            Some(Some(typed)) => {
                let stride: usize = typed
                    .trim()
                    .parse()
                    .map_err(|_| format!("{STRIDE}= expects a positive count, got `{typed}`"))?;
                if stride == 0 {
                    return Err(format!("{STRIDE}=0 keeps no samples"));
                }
                (stride > 1).then_some(stride)
            }
            Some(None) => None,
            None => None,
        };
        let tile_size = match self.session.option(TILE) {
            Some(Some(typed)) => {
                let typed = typed.trim();
                let magnitude: f64 = typed
                    .parse()
                    .map_err(|_| format!("{TILE}= expects a number of metres, got `{typed}`"))?;
                let metres = unit.convert_to_metres(magnitude, 1);
                if !(metres.is_finite() && metres > 0.0) {
                    return Err(format!("{TILE}= expects a positive number of metres"));
                }
                Some(metres)
            }
            Some(None) => None,
            None => None,
        };
        let fill = match self.session.option(FILL) {
            Some(Some(typed)) => {
                let typed = typed.trim();
                if typed.eq_ignore_ascii_case("lowest") {
                    Some(NodataFill::LowestMeasured)
                } else {
                    let magnitude: f64 = typed.parse().map_err(|_| {
                        format!("{FILL}= expects an elevation or `Lowest`, got `{typed}`")
                    })?;
                    Some(NodataFill::Constant(unit.convert_to_metres(magnitude, 1)))
                }
            }
            Some(None) => None,
            None => None,
        };
        let window = match self.session.option(WINDOW) {
            Some(Some(typed)) => {
                let numbers: Vec<f64> = typed
                    .split(',')
                    .map(|part| {
                        part.trim()
                            .parse::<f64>()
                            .map(|magnitude| unit.convert_to_metres(magnitude, 1))
                            .map_err(|_| format!("{WINDOW}= expects four numbers, got `{typed}`"))
                    })
                    .collect::<Result<_, _>>()?;
                let [x0, y0, x1, y1] = numbers[..] else {
                    return Err(format!(
                        "{WINDOW}= expects four numbers (x0,y0,x1,y1), got {}",
                        numbers.len()
                    ));
                };
                Some((
                    glam::DVec2::new(x0.min(x1), y0.min(y1)),
                    glam::DVec2::new(x0.max(x1), y0.max(y1)),
                ))
            }
            Some(None) => None,
            None => None,
        };
        Ok(TerrainImport {
            window,
            stride,
            tile_size,
            datum,
            base,
            fill,
            // The sidecar is not an option answer: it arrives with the
            // bytes, and `place_import_terrain` attaches it from the
            // scratch — the one place both are in hand.
            prj: None,
        })
    }

    /// `Contour`, the question half (`TOOL-142`): hold the selected Site and
    /// ask for the z-interval.
    ///
    /// **The command that makes the contour op reachable at all.** The kernel
    /// has marched squares over a heightfield since this row's kernel half
    /// landed, and nothing outside its own tests ever called it — the same
    /// gap `Level` filled for `Document::add_level`. The Site is the current
    /// selection rather than a pick, for `Delete`'s reason: the user has
    /// already pointed at the ground once, and a command that asks them to
    /// point again answers a question the click already settled. Refused now,
    /// before the prompt, when there is no Site to contour — a prompt the
    /// command cannot honour is a mode the user has to Escape out of.
    fn ask_contour_interval(&mut self) -> Option<String> {
        match self.contour_site() {
            Ok(_site) => {
                let unit = self.state.document.display_unit();
                let prompt = Prompt::number(format!(
                    "Contour interval ({}) — {CONTOUR_BASE}= shifts the levels",
                    unit.abbreviation()
                ));
                if !self.session.ask(prompt) {
                    // Unreachable for `ask_display_unit`'s reason.
                    log::error!("aurora: the Contour interval prompt could not be asked");
                    self.session.finish();
                }
                None
            }
            Err(refusal) => {
                self.session.finish();
                Some(refusal)
            }
        }
    }

    /// The Site the contour runs over: the selected element, checked to be a
    /// Site with a heightfield solid.
    ///
    /// Read before the prompt and again at the placement — the selection can
    /// change under a running command (an undo, a click), so the answer the
    /// prompt collected is honoured against what is selected *now*, and the
    /// two reads agreeing is the ordinary case. The refusal names what the
    /// user must do, in the words `Delete` and `Hide` use for a bad
    /// selection.
    fn contour_site(&self) -> Result<aurora::model::ElementId, String> {
        let elements = self.selected_elements();
        let site = match elements.as_slice() {
            [site] => *site,
            [] => {
                return Err(
                    "nothing is selected: click the Site to contour, then Contour".to_owned(),
                )
            }
            _ => return Err("contour one Site at a time: select only it, then Contour".to_owned()),
        };
        let element = self.state.document.element(site).ok_or_else(|| {
            "the selection names an element the document does not hold".to_owned()
        })?;
        if element.class() != aurora::model::ElementClass::Site {
            return Err(format!(
                "the selected {} is not a Site: click the terrain, then Contour",
                element.class().ifc_type()
            ));
        }
        Ok(site)
    }

    /// `Contour`, the placement (`TOOL-142`): resolve the interval and base,
    /// march the Site's heightfield, mint the curves parented to the Site,
    /// end the command, and say how many arrived.
    ///
    /// The interval arrives in metres through the display unit (`1.7`), as
    /// every length prompt's answer does; the base rides in as `Base=`, read
    /// exactly like [`App::terrain_import_options`]'s `Base=`. Apply, then
    /// finish, then push — `apply_display_unit`'s order and `F4c`'s
    /// primitive, because a minted curve is a [`Document`] change that never
    /// goes through a tool. One record for the whole run: a `Contour 5` that
    /// mints twelve curves is one act, and one Ctrl+Z removes all twelve.
    fn place_contour(&mut self, interval: f64) -> Option<String> {
        let unit = self.state.document.display_unit();
        // The option value out of the borrow first: `finish` takes the
        // session mutably, and a refusal below returns through it.
        let base_option = self
            .session
            .option(CONTOUR_BASE)
            .and_then(|typed| typed.map(str::to_owned));
        let base = match base_option {
            Some(typed) => {
                let typed = typed.trim();
                let magnitude: f64 = match typed.parse() {
                    Ok(magnitude) => magnitude,
                    Err(_) => {
                        self.session.finish();
                        return Some(format!("{CONTOUR_BASE}= expects a number, got `{typed}`"));
                    }
                };
                Some(unit.convert_to_metres(magnitude, 1))
            }
            _ => None,
        };
        // `Index=` (`TOOL-175`): every Nth level marked index and drawn
        // heavier. A count, not a length, so no unit conversion — `Index=5`
        // means the same thing under a millimetre document as under a metre
        // one. Unset keeps the document's existing setting (or 5 on a fresh
        // document); `Index=0` switches the marking off.
        let index_option = self
            .session
            .option(CONTOUR_INDEX)
            .and_then(|typed| typed.map(str::to_owned));
        let index_every: u32 = match index_option {
            Some(typed) => {
                let typed = typed.trim();
                match typed.parse::<u32>() {
                    Ok(n) => n,
                    Err(_) => {
                        self.session.finish();
                        return Some(format!(
                            "{CONTOUR_INDEX}= expects a whole-number count, got `{typed}`"
                        ));
                    }
                }
            }
            _ => self.state.document.contour_index_every(),
        };
        let site = match self.contour_site() {
            Ok(site) => site,
            Err(refusal) => {
                self.session.finish();
                return Some(refusal);
            }
        };

        // The Site's heightfield: its solid's heightfield face's surface.
        // An imported terrain carries exactly one; a Site built another way —
        // there is none today — has nothing to contour, and the refusal says
        // so rather than marching nothing.
        let Some(grid) = self.site_heightfield(site) else {
            self.session.finish();
            return Some("the selected Site carries no terrain surface to contour".to_owned());
        };

        let tol = *self.state.document.tolerance();
        let outcome =
            match aurora::kernel::ops::contour::contour_heightfield(&grid, interval, base, &tol) {
                Ok(outcome) => outcome,
                Err(error) => {
                    self.session.finish();
                    return Some(error.to_string());
                }
            };
        // The walked family beside the chains (`TOOL-199`): the report names
        // the levels that crossed nothing, which only `levels` can see.
        let aurora::kernel::ops::contour::ContourOutcome { chains, levels } = outcome;

        // Mint, then finish, then push. Each chain is one `DrawnCurve`,
        // parented to the Site so hide/show/delete of the Site takes the
        // contours with it (`TOOL-142`). A chain the constructor refuses —
        // the marching-squares output is already the level set, so a refusal
        // is a degenerate case the kernel missed — is logged and counted,
        // not unwrapped: eleven good contours and one degenerate are eleven
        // the user can see, not a refused command with nothing drawn.
        let mut minted = 0_usize;
        let mut degenerate = 0_usize;
        for chain in &chains {
            let curve = if chain.closed {
                aurora::model::DrawnCurve::closed_polyline(chain.points.clone(), &tol)
            } else {
                aurora::model::DrawnCurve::polyline(chain.points.clone(), &tol)
            };
            match curve {
                Ok(curve) => {
                    let id = self.state.document.add_curve(curve);
                    self.state.document.set_curve_site(id, Some(site));
                    minted += 1;
                }
                Err(error) => {
                    log::warn!("aurora: a contour chain was refused: {error}");
                    degenerate += 1;
                }
            }
        }
        // Record the contour view settings the draw producer reads (`TOOL-175`):
        // the interval this run minted at and the index cadence. Both are
        // document state inside the `Snapshot`, so undo restores them with the
        // curves they describe — but they are a view setting, not geometry, so
        // like the section list they ride the undo ring without a DOC schema
        // bump. One record for the whole run, unchanged: the curves and these
        // settings are one act.
        self.state.document.set_contour_index(index_every, interval);
        self.session.finish();
        if minted > 0 {
            self.history.push(&self.state);
        }
        Some(contour_report(
            minted, degenerate, &chains, &levels, interval, unit,
        ))
    }

    /// The heightfield one Site element's solid carries, if it carries one:
    /// the surface of its first heightfield face, cloned (the op walks it by
    /// value's borrow, and the grid is the friendly case — a few hundred
    /// bytes of header plus the sample slice the clone shares the cost of).
    fn site_heightfield(
        &self,
        site: aurora::model::ElementId,
    ) -> Option<aurora::kernel::topo::Heightfield> {
        let solid = self.state.document.element(site)?.solid()?;
        let solid = self.state.topology.solid(solid)?;
        for shell in solid.shells() {
            let shell = self.state.topology.shell(shell)?;
            for &face in shell.faces() {
                let face = self.state.topology.face(face)?;
                if let Surface::Heightfield(grid) = face.surface() {
                    return Some(grid.clone());
                }
            }
        }
        None
    }

    /// `SelAll`: select everything the document draws — every object and every
    /// curve (`2.5`, and the refusal it shipped with is spent by `2.12`).
    ///
    /// The refusal was a statement about the *storage*, not about the command:
    /// with the selection holding one thing, "select all" over several objects
    /// could only have picked one arbitrarily, and a user who types `SelAll`
    /// believes everything is selected — so the `Delete` that follows would have
    /// removed an object they did not choose. The set is here now, so the
    /// command means what its name says, which is the additive direction `2.5`
    /// named (`D12`). `SelAll` over a class or a level still arrives as
    /// arguments to this command rather than as new commands.
    ///
    /// What is selectable is what is drawn — the pick's own rule (`2.2`): a
    /// hidden element is not a candidate, so `SelAll` right after a `Hide`
    /// takes the survivors rather than re-selecting what was just hidden.
    /// Curves are all of them: a curve has no visibility state to filter on.
    pub(super) fn select_all(&mut self) -> Option<String> {
        let drawn: Vec<ObjectId> = self
            .solids
            .iter()
            .filter_map(|entry| entry.object)
            .filter(|&object| self.scene.object_is_drawn(object))
            .collect();
        let curves: Vec<DrawnCurveId> = self.state.document.curves().map(|(id, _)| id).collect();
        if drawn.is_empty() && curves.is_empty() {
            return Some("nothing to select".to_owned());
        }
        self.select_many(&drawn, &curves, SelectOp::Replace);
        None
    }
}

// ---------------------------------------------------------------------------
// The level row: a plain object, for `ObjectHandle`'s reason (`1.8`)
//
// `wasm_api/objects.rs` records the choice in full — a `#[wasm_bindgen] pub
// struct` crosses as a *class*, a pointer into linear memory with a `free()`
// owed per row per refresh, and these rows are parked in a reactive list. A
// plain JavaScript object owes nothing.
//
// The cost is the same one `2.1a` recorded: `wasm-bindgen` generates no type
// for a shape it merely names, so the interface below is hand-written and the
// object is hand-built, with no compiler between them. What closes that gap is
// `crate/tests/purity.rs`, which checks containment both ways across the whole
// boundary — a field declared here and never written, or written and never
// declared, is a finding — so the pair is checked rather than merely paired.
// ---------------------------------------------------------------------------

/// The TypeScript the chrome sees for [`LevelSummary`].
///
/// Hand-written for the reason `wasm_api/objects.rs` states for `ObjectSummary`
/// and pinned by the same test: every field named here must be one this file
/// writes, and every key it writes must be declared here.
#[wasm_bindgen(typescript_custom_section)]
const LEVEL_SUMMARY_TS: &str = r#"
/**
 * One building level, as the object panel lists it: a plain value, with no
 * `free()` and nothing to keep alive.
 *
 * **The document is what produces this**, so a level typed into the command
 * line, one restored by an undo and one that arrived in a loaded file are all
 * here on the same terms.
 */
export interface LevelSummary {
    /**
     * What the level is called: the name `Level=` resolves against.
     *
     * `label` rather than `name`, for the boundary's own vocabulary:
     * `ObjectSummary.label` is already "what the model calls this thing", and
     * one word for that meaning across the whole boundary is worth more than
     * matching what any one caller calls it — the panel reads this into a
     * `name` of its own.
     */
    readonly label: string;
    /**
     * Model-space Z of the datum, in **metres** — not a height above a survey
     * datum, which is the georeference's business.
     *
     * A number rather than a formatted string, like `ObjectSummary.extent` and
     * for the same reason: which unit to show it in, and to how many decimals,
     * changes with the document's display unit and is the chrome's business.
     */
    readonly elevation: number;
}
"#;

#[wasm_bindgen]
extern "C" {
    /// One row of the panel's level list: `{label, elevation}`.
    #[wasm_bindgen(typescript_type = "LevelSummary")]
    pub type LevelSummary;
}

impl LevelSummary {
    /// Build one row. Not a `From`, for `ObjectSummary::new`'s reason: it
    /// composes two values that are not a pair anywhere else in the crate.
    fn new(name: &str, elevation: f64) -> Self {
        let summary = js_sys::Object::new();
        set_value(&summary, "label", &JsValue::from_str(name));
        set_value(&summary, "elevation", &JsValue::from_f64(elevation));
        summary.unchecked_into()
    }
}

/// Write one field onto a plain object under construction.
///
/// A second copy of `wasm_api/objects.rs`'s helper of the same name, and the
/// name is load-bearing: `crate/tests/purity.rs` finds the keys the boundary
/// writes by scanning for calls to the writers it knows, so a differently named
/// helper would make every field here read as declared-but-never-written. The
/// copy exists because that one is private to its module and this row owns
/// neither it nor a shared home for both; hoisting them is a follow-up, not a
/// widening of this claim.
fn set_value(object: &js_sys::Object, key: &str, value: &impl AsRef<JsValue>) {
    let set = js_sys::Reflect::set(object.as_ref(), &JsValue::from_str(key), value.as_ref());
    debug_assert!(set.is_ok(), "setting `{key}` on a plain object cannot fail");
    let _ = set;
}

#[wasm_bindgen]
impl Aurora {
    /// Every level in the document, lowest first.
    ///
    /// **The list the `Level` command produces into** (`1.8`), and the panel's
    /// half of it: the command answers whoever typed it, this answers whoever
    /// is looking at the sidebar. Derived from the document on every call, so
    /// it covers every way a level can arrive or leave — the command, an undo,
    /// a loaded file — rather than only the one that created it, which is the
    /// rule `listObjects` had to be corrected into (`3.7`).
    ///
    /// A pull, like every other read here (**D1**): the chrome asks after doing
    /// something that could have changed the model. One pass over a handful of
    /// levels, and not something to call per frame.
    ///
    /// Ordered by elevation, ties by name — `Document::levels_by_elevation`,
    /// the order `level.rs` documents as "the order a storey selector shows".
    /// Sorting in the chrome instead would be a second copy of that rule, and
    /// the sort key is a model fact.
    #[wasm_bindgen(js_name = listLevels)]
    pub fn list_levels(&self) -> Vec<LevelSummary> {
        let app = self.inner.borrow();
        let document = &app.state.document;
        document
            .levels_by_elevation()
            .into_iter()
            .filter_map(|id| document.level(id))
            .map(|level| LevelSummary::new(level.name(), level.elevation()))
            .collect()
    }

    /// Deliver a DEM's bytes for an `ImportTerrain` command to consume
    /// (`F9d`): the chrome read the file off disk, and no path crosses.
    ///
    /// **The bytes arrive before the command starts, not after it asks.** A
    /// prompt cannot carry a file — [`Expect`] offers a point, a length or a
    /// keyword — so the chrome hands the bytes over first (this call), then
    /// submits `ImportTerrain` as an ordinary line, and the command's first
    /// prompt finds them waiting in [`TERRAIN_SCRATCH`]. The grid's header is
    /// read here, once, so the prompt can state the file's own extent — the
    /// numbers a `Window=` is placed against — and a file that does not parse
    /// is refused at this door, with the parser's own words, before any
    /// command has run.
    ///
    /// Returns `false` with the reason logged when the bytes name no DEM this
    /// build reads; the chrome shows that sentence and submits nothing.
    /// `true` means the scratch is parked and the command may be submitted.
    /// Bytes arriving while a command runs replace nothing — a mid-flight
    /// import is cancelled first, which is the same door Escape takes.
    #[wasm_bindgen(js_name = importTerrainBytes)]
    pub fn import_terrain_bytes(&self, bytes: &[u8]) -> bool {
        let parsed = aurora::persist::import_dem(bytes, &aurora::persist::DemQuery::default());
        let grid = match parsed {
            Ok(grid) => grid,
            Err(error) => {
                log::warn!("aurora: the terrain file could not be read: {error}");
                return false;
            }
        };
        let header = grid.header();
        let sw = header.origin();
        let ne = header.extent_ne();
        TERRAIN_SCRATCH.with(|scratch| {
            *scratch.borrow_mut() = Some(TerrainScratch {
                bytes: bytes.to_vec(),
                prj: None,
                sw: (sw.x, sw.y),
                ne: (ne.x, ne.y),
                dims: header.dimensions(),
                cell: header.cell_size(),
                crs: None,
                corners: Vec::new(),
            });
        });
        true
    }

    /// Deliver a DEM's `.prj` sidecar for an `ImportTerrain` command to
    /// consume (task `TOOL-143`): the one WKT line beside the `.asc` that
    /// declares the grid's horizontal CRS — the declaration the grid format
    /// itself never carries.
    ///
    /// **The same door as [`Aurora::import_terrain_bytes`], for its reason:**
    /// a prompt cannot carry a file, so the chrome hands the sidecar over
    /// before submitting `ImportTerrain`, and the command's placement finds
    /// it parked in [`TERRAIN_SCRATCH`]. Order matters: the sidecar attaches
    /// to the bytes already delivered, so it lands after them — a sidecar
    /// arriving with no grid waiting is logged and dropped, because a CRS
    /// with no terrain is nothing to import. The hint is read here, at the
    /// door, so the prompt can say what the file claims to be; the guard
    /// itself runs at the placement, against the document's georef, with
    /// both names in its refusal.
    ///
    /// An empty or whitespace-only sidecar is *no sidecar* — the CRS rule's
    /// `Undeclared` arm, surfaced in the record — not an error: the chrome
    /// can hand over what it found without pre-judging whether it parses,
    /// which is the reader's job. Returns `false` only when no import is
    /// waiting, which tells the chrome it submitted things out of order.
    #[wasm_bindgen(js_name = importTerrainPrj)]
    pub fn import_terrain_prj(&self, prj: &[u8]) -> bool {
        let attached = TERRAIN_SCRATCH.with(|scratch| {
            let mut scratch = scratch.borrow_mut();
            let held = scratch.as_mut()?;
            held.prj = Some(prj.to_vec());
            // The hint read at the door, for the prompt: the same reader the
            // placement's guard uses, so the prompt cannot promise a name the
            // guard will not read.
            let parsed = aurora::persist::import_dem_with_prj(
                &held.bytes,
                Some(prj),
                &aurora::persist::DemQuery::default(),
            );
            held.crs = parsed
                .ok()
                .and_then(|grid| grid.header().crs_hint().map(str::to_owned));
            Some(())
        });
        match attached {
            Some(()) => true,
            None => {
                log::warn!("aurora: a .prj arrived with no terrain file waiting; ignored");
                false
            }
        }
    }

    /// Submit one line of command input, exactly as typed, and read back the
    /// prompt it left behind.
    ///
    /// One submission is one input — the parser never splits on whitespace — so
    /// an empty string is Enter, which repeats the last command when idle and
    /// answers the pending prompt's default keyword when one is running.
    ///
    /// Returning the new [`PromptState`] is a **pull**, not a push: the widget
    /// would ask for it on the next line anyway, and handing it back saves a
    /// second crossing without giving Rust a channel it does not have (**D1**).
    ///
    /// A *performed* command's refusal — `Delete` with nothing selected, `Undo`
    /// with nothing to undo — comes back in [`PromptState::error`], written the
    /// way [`Aurora::undo`] writes its own refusals and for the same reason:
    /// the field a refused input already uses is the one channel the widget
    /// renders, and a command that silently does nothing is indistinguishable
    /// from a broken one.
    #[wasm_bindgen(js_name = commandInput)]
    pub fn command_input(&self, text: &str) -> PromptState {
        let mut app = self.inner.borrow_mut();
        let settled = app.dispatch(CommandEvent::Input(text.to_owned()));
        let mut prompt: PromptState = app.session.prompt_state().into();
        // A refusal crosses in `error`, for `rewind`'s reason: on any other
        // path the session's own message stands, and a performed command must
        // not dismiss one it had nothing to do with. A report crosses in
        // `message` — `finish` cleared the session's, so this is what the
        // chrome's `fileNotice` shows as the record. The `Settled` type
        // decides which; the string never carries its own channel (TOOL-275).
        match settled {
            Settled::Refusal(refusal) => prompt.error = Some(refusal),
            Settled::Report(report) => prompt.message = report,
            Settled::Silent => {}
        }
        prompt
    }

    /// Send a key the prompt reacts to that is not a submitted line, and read
    /// back the prompt it left behind.
    ///
    /// Escape only, today: it cancels the running command, or clears the message
    /// when idle. See [`PromptKey`] for why this is an enum and not the DOM's
    /// key string.
    #[wasm_bindgen(js_name = commandKey)]
    pub fn command_key(&self, key: PromptKey) -> PromptState {
        let mut app = self.inner.borrow_mut();
        // `dispatch` answers `None` here by construction, on both of the halves
        // it can carry (`2.15`): Escape cannot start a command, so there is no
        // performed-command refusal, and `Reply::Cancelled` commits nothing —
        // "a cancelled command applies nothing", `tools/runner.rs#handle` — so
        // there is no commit refusal either.
        let _ = app.dispatch(CommandEvent::Key(key.into()));
        app.session.prompt_state().into()
    }

    /// Everything the command widget needs, snapshotted.
    ///
    /// The read that follows no input: what the widget renders when it mounts,
    /// and what anything else that changes the prompt — a tool asking its next
    /// question, once `3.2` lands — is observed through.
    #[wasm_bindgen(js_name = commandState)]
    pub fn command_state(&self) -> PromptState {
        self.inner.borrow().session.prompt_state().into()
    }

    /// Every registered command's canonical name, in registration order
    /// (`TOOL-205`).
    ///
    /// The one list the idle prompt's completion dropdown offers: the widget's
    /// `commandNames` prop has waited for it since `1.11` shipped the dropdown
    /// with an empty list. A mid-command prompt needs nothing here — its
    /// keywords already cross in [`PromptState`] — so this answers the one
    /// question a prompt cannot: what commands exist at all.
    ///
    /// **Canonical names only — no aliases, no options.** The dropdown
    /// completes what the user is starting to type, and submitting a canonical
    /// name is always right where submitting an alias adds a second spelling
    /// to learn; an alias's whole job is to stay short and be typed. Options
    /// belong to a running command's own prompt, which already ships them.
    ///
    /// **Canonical names, not every resolvable token, is also the shape the
    /// named extension needs** (**D12**): argument/option completion asks
    /// "what does *this* command take", which is a per-name lookup — so the
    /// list crosses as names rather than a flat string that would need
    /// re-parsing the day a second column joins it.
    ///
    /// A constant per application: registrations are startup-only
    /// ([`command_registry`]), so the chrome reads it once on attach rather
    /// than re-pulling after every model change — the cheapest crossing there
    /// is, and a new command's absence until reload is a dev-cycle detail, not
    /// state a user can stale.
    #[wasm_bindgen(js_name = commandNames)]
    pub fn command_names(&self) -> Vec<String> {
        self.inner
            .borrow()
            .session
            .registry()
            .iter()
            .map(|(_, spec)| spec.name().to_owned())
            .collect()
    }

    /// Every registered command's canonical name **with its aliases**, in
    /// registration order (`TOOL-222`) — the structured half of the typed
    /// `Commands` listing.
    ///
    /// One flat string per command: `"Line (l)"`, or the bare name when no
    /// alias is attached. The chrome's `Commands` overlay renders these rows
    /// verbatim; the typed command composes its own sentence from the same
    /// registry, so the two routes can never disagree about what resolves —
    /// both are derived from `registry.iter()`, and neither is a list a
    /// hand-edit can let drift.
    ///
    /// **This is the D12 export the brief names**: any future palette or help
    /// surface consumes this rather than re-parsing the typed sentence's
    /// comma-joined prose, which is exactly the re-parse [`command_names`]'s
    /// own doc warns a flat string invites. Aliases ride TOOL-212's table via
    /// the attached specs, so the short forms a user taught themselves print
    /// beside the name they answer to.
    ///
    /// A constant per application for [`command_names`]'s reason —
    /// registrations are startup-only, so the chrome reads it once on attach
    /// and never re-pulls.
    #[wasm_bindgen(js_name = commandCatalog)]
    pub fn command_catalog(&self) -> Vec<String> {
        self.inner
            .borrow()
            .session
            .registry()
            .iter()
            .map(|(_, spec)| catalog_entry(spec))
            .collect()
    }

    /// Undo the last completed command.
    ///
    /// One record per completed command, which is the rule `1.2` built and
    /// `3.4` made true of every route into a tool: a command finished by a click
    /// and one finished by a typed line take exactly one record each, so one
    /// call here steps back exactly one command either way. Camera moves, view
    /// toggles and snap settings are not in the ring and are not stepped —
    /// Rhino does not undo them either.
    ///
    /// **Returns the [`PromptState`] it left behind, with a refusal in
    /// [`PromptState::error`]** — the field a refused input already uses, so the
    /// existing command line renders this with no new affordance. That matters
    /// more here than anywhere else on this boundary: "nothing to undo" and "the
    /// ring dropped it" mean very different things to someone who has just lost
    /// work, and reporting neither is indistinguishable from a broken key
    /// binding, which is the state this row found the app in.
    ///
    /// A successful undo says nothing, deliberately. The model visibly changes,
    /// and the only other channel is `message` — which the widget renders as the
    /// prompt *label*, so writing "Undo" into it would replace `Command` until
    /// the next input.
    ///
    /// Since `2.5`, `Undo` is also a registered command name: the typed word
    /// takes the same [`App::rewind`] this export takes, refusals included, so
    /// the chord and the word cannot come to mean different things.
    pub fn undo(&self) -> PromptState {
        self.rewind(Rewind::Undo)
    }

    /// Redo the last undone command.
    ///
    /// The exact counterpart of [`Aurora::undo`], including how a refusal comes
    /// back. Recording after an undo discards the forward states, so a redo is
    /// available only until the next completed command.
    pub fn redo(&self) -> PromptState {
        self.rewind(Rewind::Redo)
    }

    /// The shared half of [`Aurora::undo`] and [`Aurora::redo`]: step, then
    /// report the prompt with any refusal written into it.
    ///
    /// The prompt is read *after* the step because a step can change it — it
    /// cannot today, since a running command refuses, but it is the same pull
    /// every other export makes (**D1**) and reading it first would be a second
    /// rule to remember when that changes.
    fn rewind(&self, direction: Rewind) -> PromptState {
        let mut app = self.inner.borrow_mut();
        let refusal = app.rewind(direction).err();
        let mut prompt: PromptState = app.session.prompt_state().into();
        // Only on refusal. On success the session's own error stands: a
        // rejected input is still rejected, and clearing it here would make
        // Ctrl+Z a way to dismiss a message it had nothing to do with.
        if refusal.is_some() {
            prompt.error = refusal;
        }
        prompt
    }
}
