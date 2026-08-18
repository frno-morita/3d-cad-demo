// Reactive application state bridging the Svelte UI and the Rust core.
//
// The Rust side owns the canvas and its own render loop, so this holds no
// per-frame state — only the handle plus whatever the chrome needs to display.

import {
  createRenderer,
  isWebGPUSupported,
  Projection,
  StandardView,
  type Aurora,
} from "./bridge";
// Straight from the generated package rather than through `bridge`, which is
// the *initialization* door and re-exports only what it loads. A type-only
// import adds no runtime edge, and taking the handle's shape from anywhere but
// the generator would be a second copy of an ABI (D44's lesson, in miniature):
// rename a field in Rust and this import fails, a hand-written interface would
// not.
import type {
  CPlaneSummary,
  DocumentHead,
  ImportSummary,
  LevelSummary,
  ObjectHandle,
  ObjectSummary,
  PointerReadout,
  PromptState,
  PropertySetSummary,
  QuantityRow,
  RecipeSummary,
  SectionSummary,
} from "../../../pkg/aurora.js";
// `PromptKey` and `PromptMode` are `wasm-bindgen` enums, so unlike the two
// above they are needed as *values*: `PromptKey.Escape` is what `commandKey`
// takes. Imported from the same module for the same reason, and it costs
// nothing — `bridge` already imports it, and ES modules are instantiated once,
// so this adds a named binding rather than an edge. `bridge.ts` re-exports
// `Projection` and `StandardView` and would be the tidier door, but it is not
// this row's file. `Adopt` joins them for `loadDocument`'s second argument
// (`F3b`), and `LayerPolicy`/`PlanCoordinates` for `exportDxf`'s two (`F5b`).
// `CPlaneKind` joins them for the toolbar's construction-plane readout (`5.4`):
// the chrome switches on it to tell "the world frame" from "a frame the
// document can name" from "a frame it cannot", which is the one decision that
// would otherwise be a string comparison against a label.
import {
  Adopt,
  CPlaneKind,
  LayerPolicy,
  PlanCoordinates,
  PromptKey,
  PromptMode,
  SnapKind,
} from "../../../pkg/aurora.js";
import {
  acquireDocumentLock,
  AutosaveScheduler,
  evictForQuota,
  findRecovery,
  lineageChain,
  newestRevision,
  openDocumentStore,
  pruneRevisions,
  type DocumentLock,
  type DocumentStore,
  type LineageNode,
  type RevisionInfo,
} from "./persistence";
// The bundled sample DEM (`TOOL-374`), as an emitted asset URL rather than
// module content — see `SAMPLE_SITE_URL` for why `?url` and not `public/` or
// `?raw`. Vite's client types declare the `?url` suffix; the value is the
// hashed path the browser fetches.
import sampleSiteUrl from "./sample-site.asc?url";

export type Status = "idle" | "initializing" | "ready" | "unsupported" | "error";

export type { ObjectHandle };

/** A scene object as far as the UI is concerned. */
export interface ObjectEntry {
  /**
   * Which object this is, as the core names it — opaque, and never an index
   * into `objects` or anything else.
   *
   * A `{index, generation}` value rather than a number since `2.1a`: an
   * `EntityId` is 64 bits and a JavaScript number carries 53, so the packing
   * this replaced had to refuse the handles it could not fit and the core
   * reported those as failed creations.
   */
  id: ObjectHandle;
  kind: string;
  detail: string;
  /**
   * The name the user gave this element, or `null` when it has none and `kind`
   * is the class's own word for it (`2.8`).
   *
   * Kept beside `kind` rather than folded into it because they are edited and
   * displayed differently: `kind` is what a row *shows*, capitalised for a
   * heading, and this is what a rename field starts from — the user's own text,
   * unchanged. Starting that field from `kind` would rename an unnamed element
   * to its class on a bare Enter.
   */
  name: string | null;
  /**
   * Whether the model shows it. `false` is a hidden object.
   *
   * Hidden objects stay in the list — the panel is the only place one can still
   * be reached — but they are **not selectable**: the core's click-on-nothing
   * rule means a click on such a row clears the selection. That is correct and
   * needs saying on screen, which is what this field is for.
   */
  visible: boolean;
  /**
   * The colour pinned on this element, as four RGBA bytes, or `null` when
   * nobody has pinned one (`2.11`).
   *
   * The core's own encoding, carried rather than converted: the swatch derives
   * a CSS colour from it for display and hands these same bytes back to set
   * one, so no hex string is ever parsed on either side of the boundary.
   *
   * `null` is **not white and not the default colour** — it is the absence of
   * an override, which the panel shows as a state of its own so that clearing
   * is something the user can point at. Only a pinned colour survives a change
   * of the default, so the two can never be merged here.
   */
  color: Uint8Array | null;
}

/**
 * A building level as the UI lists it (`1.8`).
 *
 * `elevation` stays a **number in metres**, the core's own storage unit, and is
 * formatted for display beside it: the panel re-renders when the display unit
 * changes, so baking the unit into the string here would be the same staleness
 * `ObjectEntry.detail` avoids by being rebuilt on every refresh.
 */
export interface LevelEntry {
  /** The level's name — what `Level=` resolves against in the command line. */
  name: string;
  /** Model-space Z of the datum, in metres. */
  elevation: number;
  /** The elevation as the panel shows it: converted, trimmed, unit suffixed. */
  detail: string;
}

/**
 * A stored section cut as the UI lists it (TOOL-209).
 *
 * The cut's origin and axes stay **numbers in metres**, the core's own
 * storage unit, for `LevelEntry`'s reason: the panel formats at render
 * against the display unit, so nothing here bakes a unit in. The frame is
 * kept whole — name plus frame is what a section *is* (`Document::sections`
 * states it) — because the row this list leaves room for ("zoom to section",
 * a live-clip toggle) reads these numbers, not the string.
 */
export interface SectionEntry {
  /** The section's name — what `Section Name=` stored it under. */
  name: string;
  /** The cut frame's origin in model space, metres, as `[x, y, z]`. */
  origin: [number, number, number];
  /** The frame's axes as `[x, y, z]` triples, in `[xAxis, yAxis, zAxis]` order. */
  frame: [number, number, number][];
}

/**
 * A handle as a string, for the one thing JavaScript cannot do with the handle
 * itself: compare it.
 *
 * Two handles naming one object are two distinct values, so `===`, `Set` and
 * `Map` all treat them as different — and a keyed `{#each}` is exactly where
 * that shows up. This is the canonical form to key, index and de-duplicate on.
 * It is **not** an id: it is derived, and nothing may parse it back.
 */
export function objectKey(handle: ObjectHandle): string {
  return `${handle.index}:${handle.generation}`;
}

/**
 * What an unnamed document is called until it is saved or opened.
 *
 * The extension is the core's format and the only place the chrome names it;
 * what is *in* a `.aurora` file is not knowledge this side has (PERSISTENCE.md
 * §3, layer C).
 */
const DEFAULT_FILE_NAME = "untitled.aurora";

/**
 * The object snaps the snap bar offers, in the core's own priority order.
 *
 * **The order and the membership are the core's, not a choice made here**: this
 * is `SnapKind::ALL`, and the enum is imported rather than re-spelled, so a kind
 * added in Rust fails to type-check here until it is listed. Only the labels are
 * the chrome's — Rhino's abbreviations, which is what a CAD user is scanning for.
 *
 * Which of them are *armed* is not here and must not be: that is core state, and
 * `AuroraState.snapKinds` reads it back.
 */
export const SNAP_KINDS: ReadonlyArray<{ kind: SnapKind; label: string; title: string }> = [
  { kind: SnapKind.End, label: "End", title: "Snap to an edge endpoint" },
  { kind: SnapKind.Mid, label: "Mid", title: "Snap to an edge midpoint" },
  { kind: SnapKind.Center, label: "Cen", title: "Snap to an arc centre" },
  { kind: SnapKind.Quadrant, label: "Quad", title: "Snap to an arc quadrant" },
  { kind: SnapKind.Perpendicular, label: "Perp", title: "Snap perpendicular from the last point" },
  { kind: SnapKind.Tangent, label: "Tan", title: "Snap tangent from the last point" },
  { kind: SnapKind.Near, label: "Near", title: "Snap to the nearest point on an edge" },
  { kind: SnapKind.Surface, label: "Surf", title: "Place points on the terrain surface" },
];

/**
 * One row of the help overlay's cheatsheet (`TOOL-371`): the gesture or the
 * chord, and what it does.
 *
 * Two strings and no icon, because the left column is what the user performs
 * and the right is the sentence they read before performing it — the same
 * division the toolbar's `title` already makes ("the label is the word to type
 * next time", `Toolbar.svelte`).
 */
export interface HelpRow {
  /** The gesture or key, spelled the way the viewport legend spells it. */
  keys: string;
  /** What it does, in one sentence. */
   means: string;
   /**
    * The terse fragment the viewport legend renders for this row
    * (`TOOL-406`), where one line must hold what the panel gives a sentence.
    * Omitted on rows the legend does not carry at all.
    */
   legend?: string;
 }

/**
 * The mouse gestures, for the help overlay (`TOOL-371`).
 *
 * **Every row restates something a handler actually does**, read off
 * `Viewport.svelte` rather than remembered: `modeFor` (middle or shift pans,
 * otherwise orbit), `onPointerDown`'s single question (the gumball first, then
 * the marquee's core-side gate, then the camera — which is why a left drag that
 * starts *on* an object orbits, D60), and `endDrag`'s two clicks (left picks,
 * right is Enter — D52). A cheatsheet that teaches a gesture the app does not
 * have is worse than no cheatsheet, so the wording follows the viewport
 * legend's, which `2.12`'s own comment says has to stay true.
 *
 * **A table in this module rather than markup in the overlay**, for one
 * reason: the viewport legend in `Viewport.svelte` renders the same gestures
 * from the `legend` fragments (`TOOL-406`), so one edit here reaches both
 * surfaces and there is no second copy to drift. A row with no `legend`
 * fragment is one the one-line legend does not carry (Enter on right click,
 * the gumball handles) — the panel's sentences are theirs alone. It sits
 * beside {@link SNAP_KINDS} because that is the established home for
 * chrome-side copy the components share.
 */
export const POINTER_GESTURES: ReadonlyArray<HelpRow> = [
  {
    keys: "click",
    means: "Pick what is under the cursor, or answer a point prompt with it",
    legend: "click picks",
  },
  { keys: "shift+click", means: "Add to the selection", legend: "shift+click adds" },
  { keys: "ctrl+click", means: "Remove from the selection", legend: "ctrl+click removes" },
  {
    keys: "drag empty space",
    means:
      "Select by rectangle: a solid border takes what it encloses, a dashed one what it touches",
    legend: "drag selects",
  },
  { keys: "right click", means: "Enter — finish the running command, or repeat the last one" },
  {
    keys: "right drag",
    means: "Orbit the camera (a left drag on an object orbits too)",
    legend: "right drag orbits",
  },
  { keys: "shift+drag, middle drag", means: "Pan", legend: "shift+drag pans" },
  { keys: "wheel", means: "Zoom towards the cursor", legend: "wheel zoom" },
  {
    keys: "drag a gumball handle",
    means: "Move the selection along that handle; alt+drag leaves a copy behind",
  },
];

/**
 * The keyboard, for the help overlay (`TOOL-371`).
 *
 * Read off `AppShell.svelte`'s `onkeydown`, which is the one place a key
 * becomes a call, plus the command line's Enter (`commandInput` — `""` is
 * Enter). Ctrl is written throughout and the macOS Cmd is stated once by the
 * overlay rather than in nine rows: the shell accepts `metaKey` wherever it
 * accepts `ctrlKey`, so a per-row spelling would be nine copies of one fact.
 *
 * Focus-on-type leads because it is the binding the whole command language
 * hangs off and the one a user cannot guess: nothing on screen says that a
 * bare letter puts the caret in the command line (`TOOL-224` states it for the
 * first run only, once).
 */
export const KEY_BINDINGS: ReadonlyArray<HelpRow> = [
  { keys: "any letter", means: "Jump to the command line and start typing that command" },
  { keys: "Enter", means: "Repeat the last command, or take the running prompt's default" },
  { keys: "Escape", means: "Cancel the running command; again to deselect. Closes this panel" },
  { keys: "Delete", means: "Delete the selection" },
  { keys: "Ctrl+Z", means: "Undo" },
  { keys: "Ctrl+Shift+Z, Ctrl+Y", means: "Redo" },
  { keys: "Ctrl+S", means: "Save the document" },
  { keys: "Ctrl+Shift+S", means: "Save as a new file" },
  { keys: "F8", means: "Toggle the Ortho constraint" },
];

/**
 * The pointer readout as the status bar renders it (`1.9`): the numbers the core
 * resolved, already formatted, each carrying its own unit.
 *
 * **Strings, because everything left to decide about them is presentation.** The
 * core hands over values in the display unit (`PointerReadout`), so nothing on
 * this side converts; what is done here is how many decimals and where the unit
 * sits, which is the same division `ObjectEntry.detail` makes.
 *
 * `null` in the two optional fields is "there is nothing to say", not "zero":
 * before the first pick of a command there is no band, so a distance of `0`
 * would be a measurement nobody took.
 */
export interface Readout {
  /** The resolved point, in the frame and unit a typed coordinate is read in. */
  position: string;
  /** Distance from the rubber band's base point, or `null` when there is none. */
  distance: string | null;
  /** Direction from that base point in degrees, or `null` when there is none. */
  angle: string | null;
  /**
   * The resolved point as eastings/northings/height in the projected CRS, or
   * `null` when the document has no georeference (`F7b`). The values are in
   * the CRS's own length unit, so they carry no display-unit suffix — `crs`
   * names what they are measured against.
   */
  site: { eastings: string; northings: string; height: string; crs: string } | null;
}

/**
 * The command prompt as the widget sees it: a plain value, with no `free()` and
 * nothing to keep alive.
 *
 * A copy of the core's `PromptState` rather than the thing itself, because that
 * one is a `wasm-bindgen` **class** — a pointer into the module's linear memory
 * with a `free()` — and parking a pointer wrapper in reactive state is exactly
 * the leak `2.1a` refused for object ids. The copy is taken and the original
 * freed in `readPrompt` below, which is the only place in the codebase that
 * calls `free()`.
 *
 * Field names are camelCase here and snake_case across the boundary
 * (`default_keyword`): this is the chrome's own type, and `readPrompt` is the
 * one place the two spellings meet.
 */
export interface Prompt {
  /** What the session is waiting for. */
  mode: PromptMode;
  /** Canonical name of the running command, if any. */
  command: string | undefined;
  /**
   * The prompt text. **Empty when idle**, by the core's design: the widget
   * renders its own `Command` label rather than having one baked into Rust.
   */
  message: string;
  /** Keywords the prompt accepts, in declaration order. */
  keywords: string[];
  /** Which keyword Enter would answer with. */
  defaultKeyword: string | undefined;
  /** Names offered after an ambiguous token. */
  candidates: string[];
  /** The last input's failure, if it failed. */
  error: string | undefined;
}

/**
 * What the prompt is before the core exists, and what it falls back to if a
 * call is made without one.
 *
 * A fresh object each time rather than a shared constant: it is assigned into
 * `$state`, and one value handed out twice would be one proxy shared by two
 * assignments.
 */
function idlePrompt(): Prompt {
  return {
    mode: PromptMode.Idle,
    command: undefined,
    message: "",
    keywords: [],
    defaultKeyword: undefined,
    candidates: [],
    error: undefined,
  };
}

/**
 * Copy a `PromptState` out of wasm memory and free it.
 *
 * The `finally` is the point: the copy is seven field reads, and any of them
 * throwing would otherwise leak the allocation. One `free()`, one place.
 */
function readPrompt(raw: PromptState | undefined): Prompt {
  if (raw === undefined) return idlePrompt();
  try {
    return {
      mode: raw.mode,
      command: raw.command,
      message: raw.message,
      keywords: raw.keywords,
      defaultKeyword: raw.default_keyword,
      candidates: raw.candidates,
      error: raw.error,
    };
  } finally {
    raw.free();
  }
}

// ---------------------------------------------------------------------------
// Where bytes come from and where they go (`F2`)
//
// **This is the only part of the chrome that touches the file system, and it
// knows nothing about documents.** It moves an opaque `Uint8Array`; what those
// bytes mean is `crate/src/persist`'s and is never parsed here — the moment
// TypeScript can read a document there are two parsers to keep in sync
// (PERSISTENCE.md §3, layer C).
//
// It is a class rather than four loose functions because there is one piece of
// state to keep: the handle a save picker returned, which is what makes the
// *second* Save silent. `F3` slotted in beside it as promised, without touching
// the menu: recovery arrives as another source of `PickedFile`, and autosave
// writes through the `DocumentStore` seam in `persistence.ts` rather than
// through `Destination`, because a background write has no picker, no download
// and no name to ask for.
//
// **What a `PickedFile` does not say is where it came from**, and since `F3b`
// each caller of `#adopt` says it separately, as an `Adopt`: the bytes are
// interchangeable, the claim they make about the user's file is not. That was
// the defect — a restored autosave was indistinguishable from a picked file
// here, so it opened clean while being newer than anything on disk.
// ---------------------------------------------------------------------------

/** A file the user chose, as bytes plus the name to show. */
interface PickedFile {
  name: string;
  bytes: Uint8Array;
}

/** Somewhere one save can be written. */
interface Destination {
  /** What the file ends up called. */
  readonly name: string;
  write(bytes: DocumentBytes): Promise<void>;
}

/**
 * A file format as the two file-placing mechanisms need to describe it: the
 * picker's filter, and the blob a download carries.
 *
 * Deliberately the *whole* of what `DocumentFiles` knows about a format. It
 * does not know which core call produces the bytes, or that `.glb` is a mesh —
 * this file moves an opaque `Uint8Array` and that rule did not change when a
 * second producer arrived (`F4b`).
 */
interface FileFormat {
  /** Including the dot, as `withExtension` splices it on. */
  readonly extension: string;
  /** What the picker calls this kind of file. */
  readonly description: string;
  readonly mime: string;
}

/** The native format: what Open filters for, and what Save writes. */
const AURORA_FORMAT: FileFormat = {
  extension: ".aurora",
  description: "Aurora document",
  mime: "application/octet-stream",
};

/**
 * What Import filters for (`F7a`).
 *
 * Deliberately **not** the `.dxf` row of `MODEL_EXPORTS`, though both name the
 * same extension and the same registered type: that row describes what this app
 * *writes* — R2000, one flavour, ours — and this one describes what the parser
 * accepts, which is any ASCII DXF whatever wrote it. Sharing one constant would
 * make the picker's description a claim about the file the user is choosing,
 * which is the one thing nobody here knows yet.
 *
 * Binary DXF is filtered *in*, not out: the extension is the same, the picker
 * cannot tell them apart, and the core's refusal for one is a sentence saying
 * exactly what to do about it ("save it as ASCII DXF and import that instead").
 */
const DXF_IMPORT_FORMAT: FileFormat = {
  extension: ".dxf",
  description: "AutoCAD DXF (ASCII)",
  mime: "image/vnd.dxf",
};

/**
 * What Import Terrain filters for (`F9d`, wired by `TOOL-161`).
 *
 * The Esri ASCII grid is the format Lantmäteriet's elevation service hands
 * out, and the one `persist::import_dem` reads today. There is no registered
 * MIME type for it — `application/octet-stream` is the honest entry, and the
 * picker filters on the extension either way. GeoTIFF is deliberately *not*
 * filtered in: D89 deferred that backend (its codec sat inside the
 * quarantine), and filtering it in would route a file the parser refuses.
 */
const TERRAIN_IMPORT_FORMAT: FileFormat = {
  extension: ".asc",
  description: "Esri ASCII grid DEM",
  mime: "application/octet-stream",
};

/**
 * The bundled sample site's bytes, as a URL Vite emits (`TOOL-374`).
 *
 * A `?url` import rather than a `public/` path on purpose: Vite resolves it at
 * build time, so a renamed or deleted asset is a **build error** instead of a
 * 404 the user meets in the affordance — and the emitted name is
 * content-hashed, so a later edit to the grid cannot be served from a stale
 * cache. `?raw` would inline the grid into the JS bundle, which is the one
 * thing this row's brief rules out.
 *
 * The extension the fetch-and-route shape leaves room for (D12): further
 * sample documents (a wall set, a survey DXF) are one more import and one more
 * call to the door below — no loader, no manifest, no boot-time work.
 */
const SAMPLE_SITE_URL: string = sampleSiteUrl;

/**
 * What the sample site is called when it reaches the import flow.
 *
 * The name the file notice and the import record quote, so it reads like the
 * file a user would have picked — a synthetic tile, named as one, never
 * implying survey provenance it does not have.
 */
const SAMPLE_SITE_NAME = "sample-site.asc";

/**
 * `name` with `extension` in place of the one it has.
 *
 * A suggestion, not a rule: the user renames it in the picker, and every one of
 * these formats is identified by its content rather than its name. A leading
 * dot is left alone, so `.aurora` stays a name rather than becoming an empty
 * one.
 */
function withExtension(name: string, extension: string): string {
  const dot = name.lastIndexOf(".");
  return `${dot > 0 ? name.slice(0, dot) : name}${extension}`;
}

/**
 * A document as bytes the DOM will accept.
 *
 * The buffer is spelled out because a `Uint8Array` over wasm memory is
 * `Uint8Array<ArrayBufferLike>`, which `Blob` and `FileSystemWritableFileStream`
 * both refuse — they will not take a view that might be over a
 * `SharedArrayBuffer`. `copyOf` below is where one becomes the other, and the
 * copy is wanted anyway: a view into the module's memory is invalidated by the
 * next allocation, and a save is `await`ed.
 */
type DocumentBytes = Uint8Array<ArrayBuffer>;

function copyOf(bytes: Uint8Array): DocumentBytes {
  return new Uint8Array(bytes);
}

/**
 * The File System Access API, as much of it as this file uses.
 *
 * Declared locally and reached through a cast rather than imported: the API is
 * not in every browser and its `lib.dom` typings differ between TypeScript
 * versions, so a local minimal shape is both feature-detectable and stable. It
 * is also the whole of the surface — if a call is not here, it is not made.
 */
interface FileHandle {
  readonly name: string;
  getFile(): Promise<File>;
  createWritable(): Promise<{
    write(data: BufferSource): Promise<void>;
    close(): Promise<void>;
  }>;
}

interface FilePickers {
  showOpenFilePicker?: (options?: unknown) => Promise<FileHandle[]>;
  showSaveFilePicker?: (options?: unknown) => Promise<FileHandle>;
}

/** What a picker offers for `format`, so the right file is the obvious choice. */
function pickerOptions(format: FileFormat) {
  const accept = { [format.mime]: [format.extension] };
  return { types: [{ description: format.description, accept }] };
}

function pickers(): FilePickers {
  return globalThis as unknown as FilePickers;
}

/**
 * Whether a rejection is the user having cancelled a picker.
 *
 * Cancellation is not a failure and must not be reported as one; the API says
 * so with `AbortError`, which is the one rejection this file swallows.
 */
function isCancellation(error: unknown): boolean {
  return error instanceof DOMException && error.name === "AbortError";
}

/**
 * What one call to `DocumentFiles.#choose` is choosing.
 *
 * An object rather than four positional arguments because two of them are
 * booleans that mean opposite things — `askForName: false, remember: true` and
 * its mirror both read as `(…, false, true)` at the call site, and getting them
 * the wrong way round silently points the next Save at an exported mesh.
 */
interface Choice {
  /** The name to offer, already carrying `format`'s extension. */
  readonly suggested: string;
  readonly format: FileFormat;
  /** Whether the fallback download asks rather than taking `suggested`. */
  readonly askForName: boolean;
  /** Whether a handle the picker returns becomes where the *document* saves. */
  readonly remember: boolean;
}

class DocumentFiles {
  /**
   * The handle the last save or open picker returned, when the browser has the
   * API. `null` means the next save has nowhere to go silently — either nothing
   * has been picked yet, or the bytes arrived by a route that carries no handle
   * (a drag-drop, or `F3`'s restore).
   */
  #handle: FileHandle | null = null;

  /**
   * Where the next save goes, or `null` if the user cancelled.
   *
   * Resolved **before** the document is encoded, and that ordering is the
   * point: the core marks the document unmodified as part of producing the
   * bytes, so encoding first and then discovering the user cancelled the picker
   * would leave unsaved work reported as saved.
   *
   * Without the File System Access API every save is a download, which is a
   * one-way street — the browser may still put a dialog in front of it and this
   * side never learns the outcome. That is stated rather than worked around:
   * there is no way to detect it, and the alternative (never marking the
   * document saved) would prompt on every close.
   */
  async destination(suggested: string, fresh = false): Promise<Destination | null> {
    if (!fresh && this.#handle) return this.#writable(this.#handle);
    // `remember` is what makes the *second* Save silent, and it is true only
    // here: this is the document's own file.
    return this.#choose({
      suggested,
      format: AURORA_FORMAT,
      askForName: fresh,
      remember: true,
    });
  }

  /**
   * Where one export goes (`F4b`). Never remembered.
   *
   * **Every export asks, and none of them becomes where the document saves.**
   * Remembering an export handle would point the next silent Save at the
   * `.glb` — the user would ask to save their drawing and overwrite the mesh
   * they exported, with a file whose extension now lies about its contents.
   * That is the whole of what separates this from `destination`; the picking is
   * shared.
   *
   * It does not ask for a name in the fallback, where `Save As` does. There the
   * question is which of several *existing* files to become, and only the user
   * knows; here the answer is the document's own name with a new extension, and
   * a `prompt` before every download would be friction with a default nobody
   * needs to change.
   */
  async exportDestination(suggested: string, format: FileFormat): Promise<Destination | null> {
    return this.#choose({ suggested, format, askForName: false, remember: false });
  }

  /** Ask for a document to open, or `null` if the user cancelled. */
  async open(): Promise<PickedFile | null> {
    return this.#pick(AURORA_FORMAT, true);
  }

  /**
   * Ask for a file to import *into* the open document (`F7a`).
   *
   * **Never remembered, and that is the whole of what separates it from
   * `open`** — `exportDestination`'s argument in the other direction. The
   * document's file is unchanged by an import: pointing the next silent Save at
   * the survey would write `.aurora` bytes over the DXF the user is tracing,
   * under a name that then lies about its contents. Nor is the old handle
   * *forgotten*, as the `<input type=file>` path does when opening: the
   * document still lives where it lived.
   */
  async openForImport(format: FileFormat): Promise<PickedFile | null> {
    return this.#pick(format, false);
  }

  /**
   * The open picker, and the `<input type=file>` browsers without one fall back
   * to. `remember` says whether what is picked becomes the document's own file.
   */
  async #pick(format: FileFormat, remember: boolean): Promise<PickedFile | null> {
    const picker = pickers().showOpenFilePicker;
    if (picker) {
      try {
        const [handle] = await picker({ multiple: false, ...pickerOptions(format) });
        if (!handle) return null;
        if (remember) this.#handle = handle;
        return readPicked(await handle.getFile());
      } catch (error) {
        if (isCancellation(error)) return null;
        throw error;
      }
    }

    const file = await pickWithInput(format.extension);
    if (file === null) return null;
    // An `<input type=file>` yields no writable handle, so the next Save has to
    // ask where to put it. Forgetting the old one is the honest state: writing
    // this document over whatever was picked last would be a silent overwrite.
    if (remember) this.#handle = null;
    return readPicked(file);
  }

  /** Forget where the last save went: these bytes came from somewhere else. */
  forget(): void {
    this.#handle = null;
  }

  /**
   * The picker, and the download the browsers without one fall back to.
   *
   * Shared by both producers so that "how a file gets placed" is decided once —
   * the `Destination` interface exists precisely so a new producer needs no new
   * file plumbing, and an export that hand-rolled its own would be a second
   * answer to cancellation, to the missing API, and to the blob type.
   */
  async #choose(choice: Choice): Promise<Destination | null> {
    const picker = pickers().showSaveFilePicker;
    if (picker) {
      try {
        const handle = await picker({
          suggestedName: choice.suggested,
          ...pickerOptions(choice.format),
        });
        if (choice.remember) this.#handle = handle;
        return this.#writable(handle);
      } catch (error) {
        if (isCancellation(error)) return null;
        throw error;
      }
    }

    // The fallback: a download, named by the user when they asked for Save As
    // and by the suggestion otherwise (§5, "every save is a Save As, name
    // remembered"). `prompt` rather than a dialog component because this repo
    // has written none — see `#discardUnsavedWork`, which corrects the D22
    // reading this line used to carry.
    const name = choice.askForName
      ? globalThis.prompt("Save document as", choice.suggested)
      : choice.suggested;
    if (name === null || name.trim() === "") return null;
    const trimmed = name.trim();
    const { mime } = choice.format;
    return { name: trimmed, write: (bytes) => Promise.resolve(download(bytes, trimmed, mime)) };
  }

  #writable(handle: FileHandle): Destination {
    return {
      name: handle.name,
      write: async (bytes) => {
        const stream = await handle.createWritable();
        try {
          await stream.write(bytes);
        } finally {
          await stream.close();
        }
      },
    };
  }
}

/** A `File` as the bytes and name the core and the chrome each need. */
async function readPicked(file: File): Promise<PickedFile> {
  return { name: file.name, bytes: new Uint8Array(await file.arrayBuffer()) };
}

/**
 * The pre-File-System-Access way to open: a detached `<input type=file>`.
 *
 * Resolves `null` when the user cancels. `cancel` is the modern event for that
 * and is not everywhere, so a `change` carrying no file counts too.
 *
 * `accept` is the caller's since `F7a`: the same fallback opens documents and
 * imports drawings, and a filter naming the wrong extension hides every file
 * the user came for.
 */
function pickWithInput(accept: string): Promise<File | null> {
  return new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = accept;
    input.addEventListener("change", () => resolve(input.files?.[0] ?? null), { once: true });
    input.addEventListener("cancel", () => resolve(null), { once: true });
    input.click();
  });
}

/**
 * The localStorage key the first-run hint's dismissal lives under (`TOOL-224`).
 *
 * One key for the whole surface, not one per hint: the first hint is the only
 * one today, and a second surface gets its own constant over the same two
 * helpers — the seam D12 says to leave room for, without inventing the
 * registry that would generalise it before it exists.
 */
const FIRST_RUN_HINT_KEY = "aurora.firstRunHintDismissed";

/**
 * The localStorage key the surface-snap note's dismissal lives under
 * (`TOOL-333`).
 *
 * Separate from {@link FIRST_RUN_HINT_KEY} on purpose: the two notes are
 * dismissed on different acts — the orientation hint on the first command,
 * this one on arming the mode it names — and one shared key would make the
 * first Line a user draws retire a note they may never have been shown. The
 * seam `FIRST_RUN_HINT_KEY`'s own comment leaves room for is exactly this: a
 * second surface, its own constant, the same two helpers generalised.
 */
const SURFACE_SNAP_HINT_KEY = "aurora.surfaceSnapHintDismissed";

/**
 * Read the dismissal, `false` when none was recorded — including where
 * localStorage itself is unavailable (private mode, a denied permission): an
 * unreadable store shows the hint, which is the state a first launch is in.
 */
function readFirstRunHintDismissed(): boolean {
  try {
    return globalThis.localStorage?.getItem(FIRST_RUN_HINT_KEY) === "1";
  } catch {
    return false;
  }
}

/** Record the dismissal. Best-effort: a refused write costs one re-show. */
function writeFirstRunHintDismissed(): void {
  try {
    globalThis.localStorage?.setItem(FIRST_RUN_HINT_KEY, "1");
  } catch {
    // Nothing to do: the hint shows once more next launch.
  }
}

/**
 * The two dismissal helpers above, generalised over the key (`TOOL-333`):
 * `SURFACE_SNAP_HINT_KEY` is the second surface the seam was left for, and a
 * third copy of the try/catch is where a helper stops paying for itself. The
 * first-run helpers stay named call sites over it — their failure comments
 * are their own.
 */
function readHintDismissed(key: string): boolean {
  try {
    return globalThis.localStorage?.getItem(key) === "1";
  } catch {
    return false;
  }
}

/** The write half of {@link readHintDismissed}; best-effort for its reason. */
function writeHintDismissed(key: string): void {
  try {
    globalThis.localStorage?.setItem(key, "1");
  } catch {
    // Nothing to do: the note shows once more next launch.
  }
}

/** The pre-File-System-Access way to save: hand the browser a blob to download. */
function download(bytes: DocumentBytes, name: string, mime: string): void {
  const url = URL.createObjectURL(new Blob([bytes], { type: mime }));
  const link = document.createElement("a");
  link.href = url;
  link.download = name;
  link.click();
  // On the next turn, not now: revoking the URL in the same tick as the click
  // races the download the click started, and a cancelled download is silent.
  setTimeout(() => URL.revokeObjectURL(url), 0);
}

/**
 * Sixteen bytes of document identity, minted here because the core cannot mint
 * them (PERSISTENCE.md §4.3.6).
 *
 * `crypto.randomUUID()` where it exists, which is everywhere a secure context
 * does; `getRandomValues` otherwise, which is available in an insecure one and
 * is what a plain-http dev server gets. The core deliberately does not enforce
 * the RFC 4122 version and variant bits, so the fallback's bytes are as valid
 * an id as the UUID's — what it does enforce is that they are not all zero.
 */
function mintDocumentId(): Uint8Array {
  const bytes = new Uint8Array(16);
  if (typeof crypto.randomUUID === "function") {
    const hex = crypto.randomUUID().replaceAll("-", "");
    for (let i = 0; i < bytes.length; i += 1) {
      bytes[i] = Number.parseInt(hex.slice(i * 2, i * 2 + 2), 16);
    }
    return bytes;
  }
  crypto.getRandomValues(bytes);
  return bytes;
}

/** `mintDocumentId`'s sixteen bytes as the hex string the storage layer keys on. */
function hexId(bytes: Uint8Array): string {
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

/**
 * A storage lineage id for a document whose real identity is out of reach.
 *
 * **The fallback, not the rule, since `F3c`**: every document that exists
 * answers `documentId()`, so this is reached only where there is no answer to
 * key by — no core attached, or a store index this tab could not read. A
 * surrogate is the safe thing there precisely because it is random: it cannot
 * collide with a lineage the store already holds, so the worst it costs is an
 * orphan lineage nobody recovers, where a guessed key would overwrite real
 * revisions of a real document.
 *
 * It is never a way to *avoid* asking. Parsing the bytes to find the id would
 * make the chrome a second parser (PERSISTENCE.md §3, layer C); asking the
 * boundary is what `F3c` added instead.
 */
function mintStorageId(): string {
  return hexId(mintDocumentId());
}

/**
 * The recovery question, as the prompt renders it: what would be restored,
 * and from when. Answered through `AuroraState.respondToRecovery`.
 */
export interface RecoveryOffer {
  readonly name: string;
  /** Wall-clock ms of the autosave's write; 0 when the backend lost it. */
  readonly savedAt: number;
}

/**
 * How a document restored on boot arrives, when a *caller* holds the bytes.
 *
 * **The seam that makes the starter scene conditional** (§5: "opening on boot
 * suppresses the seed"). `F3` took the other way in — `#openOnBoot` consults
 * the `DocumentStore` directly, because `Viewport.svelte` makes the `attach`
 * call and was not `F3`'s to edit — so this parameter remains what it was
 * filed as: the hook for a future caller that already has bytes in hand, and
 * it takes precedence over the store's recovery offer when both exist.
 */
export type RestoreDocument = () => Promise<PickedFile | null>;

// ---------------------------------------------------------------------------
// The exports (`F4b`, the drafting tier `F5b`, the BIM tier `F6b`)
// ---------------------------------------------------------------------------

/**
 * One interchange format, as the File menu offers it and as this file performs
 * it.
 *
 * **One table, not a list of buttons beside a switch on a format name.** The
 * writers are `persist::export`'s and their roster is closed — the row that
 * adds a format is a Rust row first — so what the chrome needs is exactly this:
 * the words, the picker's filter, and the call that produces the bytes. Keeping
 * them in one entry is what makes the menu an `{#each}` and makes it impossible
 * for a button to offer a format nothing writes.
 *
 * `ModelExport` and not `MeshExport` since `F5b`: DXF is linework, not
 * triangles, and a table called `MESH_EXPORTS` with a plan drawing in it is a
 * name that has to be read past. What the entry means did not change.
 */
export interface ModelExport {
  /** The word on the button. */
  readonly label: string;
  /** Its tooltip: what this format carries, so the choice is an informed one. */
  readonly title: string;
  readonly format: FileFormat;
  /**
   * The one core call that produces these bytes.
   *
   * Every one of them is a single crossing returning a byte string (invariant
   * 6), and every one throws an `Error` whose message names the element it
   * could not write.
   *
   * **Where an export's options are chosen, when it has any.** `exportDxf`
   * takes two, read from {@link AuroraState.dxfOptions} below rather than
   * defaulted in Rust — the core deliberately refused to pick them (`F5b`), so
   * the options dialog edits that field and nothing across the boundary.
   */
  readonly write: (aurora: Aurora) => Uint8Array;
}

/**
 * The DXF export's two answers, as the options dialog edits them (`TOOL-210`).
 *
 * **The seam the Phase 6 export extensions land in** (`D12`): a per-section
 * layer split from `TOOL-206`'s persisted sections, and IFC's options when it
 * grows some, arrive as *fields added here* — adding to a dialog's state is
 * backwards-compatible where removing is not. Strings, not the boundary's
 * enums, so the dialog's radio values and this object are the same values with
 * no mapping table between them; `writeDxf` is the one place they cross.
 *
 * Session state, deliberately not persisted: the choice is per-export intent
 * (whose tool is this file going into?), not a preference about the drawing —
 * a settings store is its own conversation, and the brief rules one out of
 * this row.
 */
export interface DxfOptions {
  /** Which fact names a layer: `LayerPolicy.PerLevel` or `.PerClass`. */
  layers: string;
  /** Which frame the plan is written in: `PlanCoordinates.Local` or `.Site`. */
  coordinates: string;
}

/**
 * The IFC export's one answer, as the options dialog edits it (`TOOL-283`).
 *
 * Same shape as {@link DxfOptions} and for the same reason: the string is the
 * radio's value and the boundary's enum name at once, so the dialog and this
 * object are the same values with no mapping table between them; `writeIfc`
 * is the one place it crosses. This interface is the seam the brief's `D12`
 * paragraph names: every future IFC option (a PredefinedType vocabulary, an
 * IFC2x3 fallback when a consumer is named) arrives as a field added here.
 *
 * Session state, deliberately not persisted, for `DxfOptions`'s reason: the
 * choice is per-export intent, not a preference about the drawing.
 */
export interface IfcOptions {
  /** Which fact groups the presentation layers: `LayerPolicy.PerLevel` or `.PerClass`. */
  layers: string;
}

/**
 * The five, in the order the menu shows them: the BIM tier, then the mesh tier
 * richest first, then the drafting tier.
 *
 * **IFC leads since `F6b`**, and it displaces glTF for glTF's own reason one
 * step further: it is the only export that hands over the *building* rather
 * than a picture of it — spatial structure, classes, property sets and
 * GlobalIds a consultant can diff one drop against the next by. That is what
 * the receiving tool in this trade opens, so it is the right default for anyone
 * who has not already been told which format they need.
 *
 * glTF follows because it is the richest of the meshes: names and IFC types
 * survive it, which is what makes it the one to hand a visualiser. OBJ and STL
 * are there because a receiving tool asks for them by name. DXF is last because
 * it is a different thing rather than a poorer one: a 2D plan, which is what a
 * consultant asks for and what none of the others can be.
 */
export const MODEL_EXPORTS: readonly ModelExport[] = [
  {
    label: "IFC",
    title:
      "Export the building as IFC4 Reference View: storeys, IFC classes, property sets " +
      "and exact geometry, with GlobalIds that are stable across exports",
    // `model/step` is the registered type for ISO 10303-21 physical files,
    // which an IFC-SPF file is — there is no registered `*/ifc` — so it is what
    // the picker filters on beside the extension the user recognises.
    format: { extension: ".ifc", description: "IFC4 (STEP Part 21)", mime: "model/step" },
    // The layer policy is the dialog's answer since TOOL-283, exactly as
    // `exportDxf`'s two options became TOOL-210's: the core takes it as an
    // argument so the options dialog replaces the constant and nothing across
    // the boundary changes. Kept the constant as the entry's fallback rather
    // than a throw, for the DXF entry's reason: a call that skips
    // `exportModel` — there is none today — gets the core's own default, not
    // a broken export. The document's identity, which every GlobalId derives
    // from, is still read from the core's own header rather than passed from
    // here, so there is no second place identity lives; a document that has
    // never had one refuses with a sentence saying to save it, which the boot
    // path makes unreachable: `newDocument` mints one.
    write: (aurora) => aurora.exportIfc(LayerPolicy.PerLevel),
  },
  {
    label: "glTF",
    title: "Export the visible model as glTF 2.0 binary, with element names and IFC types",
    format: { extension: ".glb", description: "glTF 2.0 binary", mime: "model/gltf-binary" },
    write: (aurora) => aurora.exportGlb(),
  },
  {
    label: "OBJ",
    title: "Export the visible model as Wavefront OBJ, one group per element",
    format: { extension: ".obj", description: "Wavefront OBJ", mime: "model/obj" },
    write: (aurora) => aurora.exportObj(),
  },
  {
    label: "STL",
    title: "Export the visible model as binary STL: triangles only, no names",
    format: { extension: ".stl", description: "Binary STL", mime: "model/stl" },
    write: (aurora) => aurora.exportStl(),
  },
  {
    label: "DXF",
    title:
      "Export the plan as DXF R2000: 2D linework in metres, with the layers and " +
      "coordinate space the options dialog chose",
    // `image/vnd.dxf` is the registered type; a picker filters on it and the
    // download fallback labels the blob with it.
    format: { extension: ".dxf", description: "AutoCAD DXF (R2000)", mime: "image/vnd.dxf" },
    // The options cross as the enums the closure's `aurora` parameter cannot
    // see: `write` takes only the handle, so the dialog's answers reach the
    // core through the export door below rather than through this entry.
    // `F5b` passed two constants here for the same signature reason, which is
    // why the swap touches nothing across the boundary. Kept the constants
    // rather than a throw: a call that skips `exportModel` — there is none
    // today — gets the core's own defaults, not a broken export.
    write: (aurora) => aurora.exportDxf(LayerPolicy.PerLevel, PlanCoordinates.Local),
  },
];

/**
 * The DXF entry's writer, with the options the dialog last confirmed
 * (`TOOL-210`).
 *
 * `MODEL_EXPORTS` is module scope and `write` takes only the core handle, so
 * the one route from dialog state to the export call is the state object
 * itself: {@link AuroraState.exportModel} swaps this in for `chosen.write`
 * when the entry is DXF — the label comparison is the closed roster's own
 * key, and it cannot collide because the table is closed. The other four
 * formats take no options, so they pass straight through.
 */
function writeDxf(aurora: Aurora, options: DxfOptions): Uint8Array {
  return aurora.exportDxf(
    options.layers === "PerClass" ? LayerPolicy.PerClass : LayerPolicy.PerLevel,
    options.coordinates === "Site" ? PlanCoordinates.Site : PlanCoordinates.Local,
  );
}

/**
 * The IFC entry's writer, with the option the dialog last confirmed
 * (`TOOL-283`).
 *
 * `writeDxf`'s twin, on its own door: `write` takes only the core handle, so
 * the one route from dialog state to the export call is
 * {@link AuroraState.exportModel} swapping this in — the label comparison is
 * the closed roster's own key, and it cannot collide because the table is
 * closed.
 */
function writeIfc(aurora: Aurora, options: IfcOptions): Uint8Array {
  return aurora.exportIfc(
    options.layers === "PerClass" ? LayerPolicy.PerClass : LayerPolicy.PerLevel,
  );
}

// ---------------------------------------------------------------------------
// The import report (`F7a`)
// ---------------------------------------------------------------------------

/** `count` of `noun`, pluralised the only way English does here. */
function plural(count: number, noun: string): string {
  return `${count} ${noun}${count === 1 ? "" : "s"}`;
}

/**
 * One import as a sentence.
 *
 * **The words are the chrome's and the facts are the core's** — the split
 * `ImportSummary` is built for. Three of the four clauses are here because the
 * alternative is silence about something the user would otherwise discover by
 * measuring:
 *
 * * **The unit.** A DXF that declares none was read at one drawing unit to the
 *   metre, which is the only defensible reading of a file that says nothing and
 *   is wrong for every plan drawn in millimetres. Saying it is what makes the
 *   1000x mistake catchable in the second it happens.
 * * **What was refused.** Linework that arrived and could not be represented.
 * * **What was skipped.** Text, dimensions, hatches — everything the parser
 *   deliberately does not carry. A survey is full of them, so this is the
 *   common case rather than an alarm, and it is phrased as a record rather than
 *   as a warning.
 */
function importReport(name: string, summary: ImportSummary): string {
  const clauses = [
    summary.curves === 0
      ? `No linework imported from ${name}`
      : `Imported ${plural(summary.curves, "curve")} from ${name}`,
    summary.unit === null
      ? "the file declares no unit, so it was read at one drawing unit to the metre"
      : `the file declares ${summary.unit}`,
  ];
  if (summary.refused > 0) {
    clauses.push(`${plural(summary.refused, "piece")} could not be represented`);
  }
  if (summary.skipped.length > 0) {
    const kinds = summary.skipped.map((skip) => `${skip.count} ${skip.kind}`).join(", ");
    clauses.push(`skipped ${kinds}`);
  }
  return `${clauses.join("; ")}.`;
}

export class AuroraState {
  status = $state<Status>("idle");
  errorMessage = $state<string | null>(null);
  projection = $state<Projection>(Projection.Perspective);
  /**
   * Whether every drawn solid is outlined with its face-boundary edges.
   *
   * A mirror of the core's flag, never the flag itself: the app owns the view
   * mode and is asked for it (`refreshViewMode`, and again after every
   * `setWireframe`). Initialised to the core's own default rather than guessed
   * — the guess would be right today and silently wrong the day the default
   * changes, which is the same reason `projection` is re-read after a load.
   */
  wireframe = $state(false);
  objects = $state<ObjectEntry[]>([]);
  /**
   * Whether the document holds a `Site` element — terrain exists to place
   * points on (`TOOL-333`).
   *
   * Derived in {@link refreshObjects} from the same pull that rebuilds
   * `objects` (a summary whose label is `IfcSite`), not a separate boundary
   * read: the label is already "what the model calls this thing".
   *
   * `false` before the first refresh, and `true` on a fresh boot **since
   * `TOOL-365`**, whose seed scene mints a `Site` from a synthetic heightfield
   * exactly as the DEM import does (`objects.rs#fn seed_site`). The clause
   * here previously said the starter scene held none; that was true when
   * `TOOL-333` wrote it and is not true now. What reads this: the surface-snap
   * note, and the sample-site affordance (`TOOL-374`), which offers itself
   * only while this is `false` — a cleared, new or opened document with no
   * terrain in it.
   */
  hasSite = $state(false);
  /**
   * The Schedule panel's rows: every element's measured quantities, grouped by
   * class and level (TOOL-156).
   *
   * A mirror of `documentQuantities()`, re-read on every model change for
   * `objects`'s reason — a draw, an undo, a load and a parameter edit each
   * change what the solid measures, and none of them tells the panel.
   * Measured-on-read in the core means this copy can never disagree with the
   * document either: it is rebuilt whole from the pull, never adjusted
   * incrementally. The numbers cross in metres/m²/m³ and are formatted at
   * render against `displayUnit`, exactly as `ObjectEntry.detail` is — the
   * same one conversion the levels list already makes.
   */
  schedule = $state<QuantityRow[]>([]);
  /**
   * The document's levels, lowest first (`1.8`).
   *
   * A mirror of `listLevels()`, re-read on every model change like `objects`
   * and never appended to by whatever created a level: the typed `Level`
   * command, an undo of one, and a loaded file all put levels in the document,
   * and asking the core is what makes the panel see all three. The order is the
   * core's (`levels_by_elevation`), so nothing here sorts.
   */
  levels = $state<LevelEntry[]>([]);
  /**
   * The document's stored section cuts, in insertion order — the order the
   * DXF export draws them (TOOL-209).
   *
   * A mirror of `listSections()`, re-read on every model change like
   * `levels` and for its reason: the typed `Section` command, an undo and a
   * loaded file each change what is stored, and none of them tells the
   * panel. Straight copies of the boundary's rows — `label` read into the
   * panel's `name`, the frame numbers kept raw — so which unit to show, and
   * to how many decimals, is decided at render against `displayUnit`, the
   * one conversion `levels` already makes.
   */
  sections = $state<SectionEntry[]>([]);
  /**
   * The construction plane geometry is being drawn on, or `undefined` before
   * the core is attached (`5.4`).
   *
   * A mirror of `activeCPlane()`, pulled on mount and after every model change,
   * and **never assumed** — the rule `#readConstraints` states for the ortho and
   * planar toggles, one step stronger. Ortho can only change through its own
   * setter; this changes through the `CPlane` command, through the three
   * viewport picks that finish `CPlane ThreePoint`, and through a `Level`
   * command or an undo that renames the frame under it without moving it. There
   * is no setter to hang a read on, which is why there is no local copy to go
   * stale.
   *
   * `undefined` rather than a guessed `World` row: every document does start on
   * the world frame, but the label and the kind are the core's answer, and
   * writing them here would put a second copy of that answer in the chrome for
   * the few hundred milliseconds before the first read — the window in which a
   * recovery prompt can hold the boot open.
   */
  cplane = $state<CPlaneSummary | undefined>(undefined);
  /**
   * Every construction plane the document knows by name, in the order
   * `CPlane Name=` resolves them (`5.4`).
   *
   * A mirror of `listCPlanes()`, re-read on every model change for
   * `levels`'s reason: named frames are document state, so a `Level` command, an
   * undo and a loaded file each change this list and none of them tells the
   * toolbar. Exactly one row is `active` when the active plane is one of them,
   * and none is when it is the world frame or a frame with no name — the core
   * decides which, because a frame carries no identity to compare here.
   */
  cplanes = $state<CPlaneSummary[]>([]);
  /**
   * The selected object's handle, or `undefined` when nothing is selected.
   *
   * A mirror of the core's `selection()` (`2.6`), pulled after every call that
   * can change it — a viewport or panel click, a typed command, undo, a load,
   * a finished gumball drag — and never a second source of truth. Holding a
   * copy anywhere else is exactly what `4.3` made wrong: a completed drag
   * re-seats the selection onto the moved solid's *new* handle, so a value
   * cached at click time is stale one drag later. The handle is a plain
   * `{index, generation}` object with no `free()`, so parking it in `$state`
   * keeps nothing wasm-owned alive.
   */
  selection = $state<ObjectHandle | undefined>(undefined);
  /**
   * Every selected object, the anchor first — what the panel highlights
   * (`2.14`).
   *
   * A mirror of the core's `selectedObjects()`, written by the same
   * `refreshSelection` pull that writes `selection` and `selectionCount`, so
   * the three can never disagree about what is selected. `selection` above
   * stays the *anchor* — the current row, the object the gumball hangs on —
   * and this is the membership; a panel that highlighted the anchor alone lit
   * one row out of six after a marquee, which is the defect this closes.
   *
   * **Handles, not keys.** The core answers handles, so this holds handles;
   * `objectKey` is how a consumer compares them (a handle compares by identity,
   * so `===` says no to two handles for one object). A component that needs a
   * membership test derives a `Set` of keys from this — presentation built from
   * the core's answer, never a second store of what is selected: the reason
   * `selection` is a mirror rather than a cached copy applies here in full,
   * one drag or one undo later.
   *
   * **Objects only**, like the panel it feeds: a selected drawn curve is not
   * here, so an empty array does not mean nothing is selected —
   * `selectionCount` is the number that counts both kinds.
   */
  selectedObjects = $state<ObjectHandle[]>([]);
  /**
   * How many things are selected, objects and drawn curves together (`2.12`).
   *
   * A mirror of `selectionCount()`, written by the same `refreshSelection` that
   * writes `selection` and `selectedObjects` — one pull, so the three can never
   * disagree about whether anything is selected.
   *
   * **The count, and not the handles**, and it stays the count now that
   * `selectedObjects` above holds them: this is the only one of the three that
   * counts drawn curves, which is why the toolbar gates `Move`/`Copy` on it
   * and the viewport hint states it. Narrowing it to solids would grey out a
   * movable curve rather than merely miscount.
   */
  selectionCount = $state(0);
  /**
   * The command prompt, re-read after every input.
   *
   * **Pulled, never pushed.** Rust has no channel into JS (D1), so this is only
   * ever assigned from the return value of a call the chrome made — which is
   * why the three `command*` methods below all end the same way.
   */
  prompt = $state<Prompt>(idlePrompt());
  /**
   * Whether an undo or a redo is on offer, and why one is not (TOOL-330).
   *
   * **Derived from evidence, never probed.** The boundary publishes no
   * `canUndo` — adding one would be a kernel-boundary change this row does
   * not own — and the toolbar's buttons are `disabled:pointer-events-none`,
   * so a disabled button shows no tooltip: the reason has to live in the
   * `disabled` decision itself, readable off state the chrome already
   * holds. Three facts suffice, and all three are already here:
   *
   * * `status` — before the core attaches, there is nothing to undo.
   * * `prompt.command` — mid-command the core refuses
   *   (`refuse_while_running`): a tool has been asked questions its own
   *   state is not in the ring for, and the refusal sentence names the way
   *   out.
   * * `prompt.error` — an emptied ring is knowable only after the fact.
   *   The first click arrives at the core's refusal, which `undo()` and
   *   `redo()` below — and the typed `Undo`/`Redo` commands beside them —
   *   all write into this field. It is replaced by the next input's own
   *   outcome, so it never outlives the state it describes.
   *
   * The price of deriving rather than probing is stated: between a model
   * change that empties the ring (`Clear` rebases it) and the next
   * attempt, the button is enabled and the refusal arrives on click —
   * exactly as the keyboard chord already behaves, and one refresh of
   * these fields later the button greys with the reason. The ring's depth
   * is core state the boundary does not publish, and a value re-pulled on
   * every model change would still be a copy that disagrees one click
   * later; the refusal sentence is the one reading that cannot lie.
   */
  historyBlock = $derived.by((): { undo: string | null; redo: string | null } => {
    if (this.status !== "ready") {
      return { undo: "the core is not ready", redo: "the core is not ready" };
    }
    const running = this.prompt.command;
    if (running !== undefined) {
      const reason = `${running} is running; finish it or press Escape first`;
      return { undo: reason, redo: reason };
    }
    const error = this.prompt.error;
    if (error === "nothing to undo" || error === "the undo limit has been reached") {
      return { undo: error, redo: null };
    }
    if (error === "nothing to redo") return { undo: null, redo: error };
    return { undo: null, redo: null };
  });
  /**
   * Every registered command's canonical name, for the idle prompt's
   * completion dropdown (`TOOL-205`).
   *
   * **Read once on `attach`, never refreshed** — and that is a property of
   * the list, not an optimisation: registrations are startup-only
   * (`command_registry`), so the answer cannot change within a session, and
   * the cheapest crossing is the one not made. It is a straight copy of the
   * boundary's list rather than a mirror like `objects` precisely because
   * there is nothing to mirror: no undo, load or command can edit it.
   */
  commandNames = $state<string[]>([]);
  /**
   * Every registered command with its aliases, one row per command
   * (`TOOL-222`) — the scrollable listing the `Commands` overlay shows.
   *
   * A straight copy of `commandCatalog()`, read once on `attach` beside
   * `commandNames` and for its reason: registrations are startup-only, so
   * the list is a constant per session and the cheapest crossing is the one
   * not made again. Kept beside the names rather than derived from them —
   * the aliases are the core's to name (TOOL-212's table), and re-parsing
   * them out of a joined string here would be the second copy D12 forbids.
   */
  commandCatalog = $state<string[]>([]);
  /**
   * Whether the help overlay is on screen (`TOOL-222`, widened by `TOOL-371`).
   *
   * Two writers, and they are the two doors: `commandInput` when the typed word
   * resolves to `Commands`, and {@link toggleCommandHelp} for the header's `?`
   * button. Nothing else — the core's own report still arrives in
   * `prompt.error` as the one-line answer, and this flag is only the chrome's
   * scrollable presentation of the same registry plus the gesture, key and snap
   * cheatsheet it now carries. Escape and any later submission lower it, so the
   * overlay is a transient answer, not a mode.
   *
   * **The button's door is deliberately not a `commandInput("Commands")`.** The
   * catalogue is a constant read at `attach` and the cheatsheet is static copy,
   * so raising the panel crosses the boundary not at all — and a submission
   * would be an *answer* to whatever prompt is running (`Toolbar.svelte`'s
   * `idle` gate exists for exactly that), which would close help off in the
   * mid-command moment a confused user reaches for it.
   */
  showCommands = $state(false);
  /**
   * The drawing constraints and object snaps, as the core holds them.
   *
   * Mirrors of core state, refreshed after every call that could change one —
   * never a second source of truth. The core is asked on mount
   * (`refreshPointerSettings`) rather than initialised to a guess here, so the
   * bar shows what is actually armed even though the defaults live in Rust.
   */
  ortho = $state(false);
  planar = $state(false);
  snapKinds = $state<Record<SnapKind, boolean>>({} as Record<SnapKind, boolean>);
  /**
   * Where the pointer resolved to, while a command is asking for a point
   * (`1.9`); `null` whenever there is nothing to confirm.
   *
   * **Written by the pointer calls and by nothing else**, which is what keeps it
   * from outliving what it describes: `pointerMove` assigns whatever that move
   * returned, and `pointerClick` and `clearPointer` — the cursor leaving the
   * canvas, a camera or gumball drag starting — set it back to `null`. There is
   * no refresher for it and there must not be: a readout re-read at a moment of
   * the chrome's choosing would state a position the pointer has left.
   *
   * A plain object with no `free()`, so parking it in `$state` keeps nothing
   * wasm-owned alive — the property `2.1a` chose plain objects for.
   */
  readout = $state<Readout | null>(null);

  /**
   * Whether the document has unsaved changes.
   *
   * A mirror of the core's answer, refreshed after everything that could change
   * it — never a second dirty bit (§5 says so explicitly: the model is in Rust,
   * so the question is answered there). A camera move never sets it.
   */
  modified = $state(false);
  /**
   * The document's display unit, as its abbreviation (`"mm"`, `"m"`, `"ft"`),
   * and the metres one of it is worth (`1.6`).
   *
   * Mirrors of a `Document` fact, refreshed with `modified` above: the typed
   * `Units` command, an undo and a load can each change them. The scale is the
   * **length** factor only — an area converts by its square, which is why
   * nothing in the chrome formats one: typed lengths are multiplied by it on
   * the way into the core, stored lengths divided by it for display, and that
   * is the whole of the unit arithmetic this layer may do.
   */
  displayUnit = $state("m");
  displayUnitScale = $state(1);

  /**
   * The display-unit choices a picker may offer (`TOOL-331`): the
   * abbreviations of the core's `Unit::ALL`, in its order.
   *
   * A mirror of the same registry the `Units` prompt reads, restated here
   * because the core does not export it — the prompt's keyword list is the
   * proof the two spellings are one vocabulary (`1.6`). If the core adds a
   * unit, this list is stale in the safe direction: the readout still shows
   * the new abbreviation (`displayUnit` is the document's own), and the
   * picker offers one choice fewer until it is updated.
   */
  readonly displayUnits: readonly string[] = ["mm", "cm", "m", "km", "in", "ft"];

  /**
   * Set the display unit, as the viewport picker's click (`TOOL-331`).
   *
   * Two submissions through the ordinary door: `Units` opens the core's own
   * command and the abbreviation answers its keyword prompt. Never a direct
   * document poke — the command path is the one that pushes the history entry
   * undo restores (`apply_display_unit`), skips the push when the unit is
   * already current, and runs `#afterModelChange`, whose `refreshDisplayUnit`
   * re-reads the mirrors above. A picker that wrote the document itself would
   * redo all three, second.
   */
  setDisplayUnit(unit: string): void {
    if (unit === this.displayUnit) return;
    this.commandInput("Units");
    this.commandInput(unit);
  }

  /** What the open document is called: the last name opened or saved. */
  fileName = $state(DEFAULT_FILE_NAME);
  /**
   * Why the last file operation failed, if it did.
   *
   * Separate from `errorMessage`, which the viewport renders only when the
   * renderer itself failed to start. A refusal from the core carries a sentence
   * written for somebody whose file did not open, and it is shown beside the
   * File buttons rather than swallowed into a console nobody has open.
   */
  fileError = $state<string | null>(null);
  /**
   * What the last file operation is owed a word about, when it succeeded
   * (`F7a`).
   *
   * The counterpart of `fileError`, and a separate field rather than a
   * differently-coloured use of it: an import that brought in eleven of
   * fourteen boundaries did not *fail*, and reporting it as a failure would
   * teach the user to ignore the one line that says what actually arrived.
   * Cleared at the start of every file operation, so it always describes the
   * most recent one.
   */
  fileNotice = $state<string | null>(null);
  /** Whether a picker or a write is in flight, so the File buttons can wait. */
  fileBusy = $state(false);
  /**
   * The DXF export's options as the dialog last confirmed them (`TOOL-210`).
   *
   * Session state, per the interface's doc: the choice is per-export intent,
   * not a preference, so it starts at the core's own defaults on every load
   * rather than being remembered in storage. Written only by
   * {@link AuroraState.confirmDxfOptions}; read by {@link writeDxf} at the
   * export itself.
   */
  dxfOptions = $state<DxfOptions>({ layers: "PerLevel", coordinates: "Local" });
  /**
   * The IFC export's option as the dialog last confirmed it (`TOOL-283`).
   *
   * Session state, per the interface's doc: the choice is per-export intent,
   * not a preference, so it starts at the core's own default on every load
   * rather than being remembered in storage. Written only by
   * {@link AuroraState.confirmIfcOptions}; read by {@link writeIfc} at the
   * export itself.
   */
  ifcOptions = $state<IfcOptions>({ layers: "PerLevel" });
  /**
   * The export waiting on its options dialog, or `null` when none is
   * (`TOOL-210`).
   *
   * The dialog's whole choreography in one field: non-null opens it (DXF is
   * the only format that sets it, so the entry is the one being asked about),
   * confirm writes the answers to `dxfOptions` and re-enters `exportModel`,
   * cancel clears it and nothing is written — the destination picker has not
   * run yet, so abandoning the dialog abandons nothing.
   */
  dxfDialog = $state<ModelExport | null>(null);
  /**
   * The IFC export waiting on its options dialog, or `null` (`TOOL-283`).
   *
   * `dxfDialog`'s twin on a second field: the two dialogs are different
   * content (IFC has no coordinates question), so the format whose dialog is
   * open is the field that is non-null, and `exportModel`'s re-entry reads
   * the one it set.
   */
  ifcDialog = $state<ModelExport | null>(null);
  /**
   * The recovery question boot is waiting on, or `null` outside that moment.
   *
   * Non-null exactly while `#recoverFromStore` awaits an answer, which is
   * before any document exists — so the prompt component renders over an
   * empty viewport, and everything else that could write storage
   * (`autosaveNow`) declines to run until it is answered.
   */
  recovery = $state<RecoveryOffer | null>(null);

  // -------------------------------------------------------------------------
  // The first-run orientation hint (`TOOL-224`, usability T-N2)
  //
  // One dismissible line over the viewport naming the three starter shapes and
  // pointing at the command line. It exists because the starter scene (D44) is
  // load-bearing — so on first launch the object list is NOT empty and the
  // ObjectPanel empty-state onboarding copy is never seen; this is the
  // orientation that copy would have given.
  //
  // Dismissal is persisted in **localStorage, not the document store**: the
  // hint is about the *app*, not the drawing, so the answer follows the user
  // across documents. A per-document answer would re-show it on the first
  // restore of every drawing the user ever opens — the exact boot the brief
  // says must not show it — and a document that came from someone else's file
  // would inherit their dismissal or lack of it. localStorage is also the
  // seam a future what's-new or hint surface wants (D12): one read on boot,
  // one write on dismiss, and no schema to migrate.
  // -------------------------------------------------------------------------

  /**
   * Whether the first-run orientation hint is on screen.
   *
   * Read once from localStorage at construction — `true` only when no
   * dismissal was ever recorded — and lowered exactly once, by
   * {@link dismissFirstRunHint}, which writes the same store. Never re-armed
   * within a session: a `newDocument` after dismissing is not a first run,
   * and the hint's whole point is that it answers "what am I looking at" once
   * per user, not once per drawing.
   */
  firstRunHint = $state(readFirstRunHintDismissed() === false);

  /**
   * Dismiss the orientation hint — the explicit ✕, or the first command
   * submitted (`commandInput`, the door every command comes through: the
   * command line, the toolbar, right-click Enter). Idempotent, and the write
   * it makes is the one the next boot reads; a storage failure only means the
   * hint shows once more next launch, which is the failure direction the
   * hint's purpose prefers.
   */
  dismissFirstRunHint(): void {
    if (!this.firstRunHint) return;
    this.firstRunHint = false;
    writeFirstRunHintDismissed();
  }

  /**
   * Whether the SnapBar's surface-snap note is on screen (`TOOL-333`).
   *
   * The one discoverability surface for `SnapKind.Surface` beyond the toggle's
   * own label: the mode is default-off by design (armed, it captures every
   * free click over terrain — `snap.rs`'s `DEFAULT`), so a user who wants to
   * drape onto a Site may never learn it exists. `true` while all three hold —
   * no dismissal is recorded in localStorage (the same follow-the-user store
   * {@link firstRunHint} keeps, for its reason), the document lists a `Site`
   * element (terrain exists to place on; the starter scene holds none, so a
   * fresh boot never shows it), and `snapKinds` reports Surface off — and
   * lowered by arming the mode itself (the note's whole text is "arm this",
   * so the arm retires it: nothing below calls a dismiss method), by the ✕,
   * or by the terrain going away.
   *
   * Never re-armed once dismissed: a second Site in the same or a later
   * document is not a new user, for {@link firstRunHint}'s own argument.
   */
  surfaceSnapHint = $state(readHintDismissed(SURFACE_SNAP_HINT_KEY) === false);

  /**
   * Dismiss the surface-snap note — the explicit ✕. Arming `Surface` needs no
   * call here: the note's condition includes the mode being off, so the arm
   * clears it for the session, and `setSnapKind` persists it on the same act
   * — a user who found the toggle through the note must not meet the note
   * again next launch.
   */
  dismissSurfaceSnapHint(): void {
    if (!this.surfaceSnapHint) return;
    this.surfaceSnapHint = false;
    writeHintDismissed(SURFACE_SNAP_HINT_KEY);
  }

  // -------------------------------------------------------------------------
  // The lineage browser (`F8`)
  //
  // What the File menu shows, and the one flag that makes an old revision
  // safe to look at. The chain is a *mirror of the store*, re-read rather
  // than tracked: a write, a restore and another tab's retention all change
  // it, and none of them tells the menu, so the menu asks. `viewingRevision`
  // is the one piece of state that is genuinely this layer's — which copy of
  // the document is on screen is a fact about this tab, not about the store
  // and not about the file.
  // -------------------------------------------------------------------------

  /**
   * The open document's lineage as the File menu lists it, newest first —
   * or `null` when the store cannot say (`F8`).
   *
   * A mirror of the store's answer, rebuilt by `refreshLineage` after every
   * write and every identity change. `null` is the honest answer where there
   * is no store or no document, and it renders as the menu saying so rather
   * than as an empty history, because "no history kept" and "history
   * unavailable" are different facts about the user's work.
   */
  lineage = $state<readonly LineageNode[] | null>(null);
  /**
   * The store revision number of the copy on screen, or `null` when the live
   * document is open.
   *
   * **What makes opening an old revision safe.** While this is non-null the
   * document is a *viewing copy*: every mutating door — Save, Import, the
   * autosave clock — is closed, and the banner says which revision it is and
   * how to leave. Storage is left exactly as it was: the copy sits outside
   * the lineage it came from, so nothing it does can be mistaken for new
   * work on it. The two exits are {@link AuroraState.closeRevision} (back to
   * the live head) and {@link AuroraState.restoreRevision} (forward, as a
   * new revision on top).
   */
  viewingRevision = $state<number | null>(null);
  /**
   * The open document's header, or `undefined` before there is one (`F8`).
   *
   * A mirror of the boundary's `documentHead()`, pulled after every document
   * change like `objects` is: the header moves on every save (revision,
   * modified stamp) and is replaced wholesale by a load, and neither of those
   * tells the chrome. Kept so the banner and the menu read one answer rather
   * than each crossing the boundary for it.
   */
  head = $state<DocumentHead | undefined>(undefined);
  /**
   * Whether the open document carries a georeference (`TOOL-210`).
   *
   * A mirror of the boundary's `hasGeoreference()`, pulled from
   * `#afterDocumentChange` beside the header's read and for its reason:
   * `SiteLocation` and its `Clear` set or lift one, an undo walks either back,
   * and a load replaces it, and none of those tells the chrome. The DXF options
   * dialog reads it to disable the site-coordinates choice *with the reason
   * shown* — so the `NotGeoreferenced` refusal the export would throw is one
   * the chrome makes unreachable rather than one it reports after the fact.
   */
  georeferenced = $state(false);

  #aurora: Aurora | null = null;
  #files = new DocumentFiles();
  /**
   * The file name of a terrain import whose command is running, armed by
   * `#terrain` and spent by `#settleTerrainNotice` when the command ends
   * (`TOOL-161`, D94; the refusal arm is `TOOL-220`). `null` outside that
   * window — a typed `ImportTerrain` arms nothing and reports only in the
   * command line, which is the difference between the chrome's route and the
   * user's.
   */
  #pendingTerrainNotice: string | null = null;

  // -------------------------------------------------------------------------
  // Autosave and recovery (`F3`, corrected by `F3a`): the storage seam under
  // `DocumentFiles`.
  //
  // One deliberate semantic is decided here and inherited by everything below:
  // **an autosave is not a save.** It encodes through `snapshotDocument`, the
  // boundary's read-only encoder, which produces the same bytes `saveDocument`
  // would and marks nothing (`F3a`) — so after an autosave `modified` is still
  // true, the dirty dot is still up, and `beforeunload` still warns. That is
  // the honest reading: the work is recoverable from browser storage, and the
  // file the user saved, mailed or put in a project folder is still the old
  // one. `F3` had autosave go through `saveDocument` and inherit its
  // `mark_saved`, which made a user who edited a file they had opened, waited
  // 30 s and closed the tab believe their file was current.
  //
  // The cost of the correction is that `modified` can no longer double as P8's
  // skip-write test — it stays true across autosaves — so "has the model moved
  // since the last encode" is tracked beside it as `#dirtySinceAutosave`. It is
  // set from the same `isModified()` reads, never from a guess about which
  // calls mutate: `#afterModelChange` raises it whenever the core reports the
  // document modified, and only an encode lowers it. Its one imprecision is
  // worth stating — an edit undone back to the autosaved state raises it again
  // and costs one duplicate revision — which is a wasted retention slot and
  // never a wrong answer.
  // -------------------------------------------------------------------------

  /** The storage seam, or `null` when this browser cannot provide one. */
  #store: DocumentStore | null = null;
  /** The open document's storage lineage; `null` until a document exists. */
  #storageId: string | null = null;
  /** The next revision number to mint for `#storageId`. Monotone, not gapless. */
  #nextRevision = 1;
  /** The single-writer lock for `#storageId`; `null` while one is in flight. */
  #lock: DocumentLock | null = null;
  #scheduler = new AutosaveScheduler(() => void this.autosaveNow());
  /**
   * An encoded autosave that has not reached storage yet.
   *
   * Kept until a write succeeds or the lineage changes, so the next trigger
   * retries it rather than dropping the work: `#dirtySinceAutosave` is already
   * down by then, so nothing else would encode it again. `beforeunload` reads
   * it beside `modified`, which since `F3a` is true here anyway.
   */
  #pendingAutosave: { revision: number; bytes: DocumentBytes; name: string } | null = null;
  /**
   * Whether the model has changed since the last autosave encode (`F3a`).
   *
   * P8's skip-write test, and the half of it `modified` used to answer for
   * free. See the block comment above: `modified` compares against the last
   * *explicit* save and therefore stays true across autosaves, so a trigger
   * that fired with nothing new would re-encode and burn a retention slot on
   * bytes already in the store.
   */
  #dirtySinceAutosave = false;
  /** Reentrancy guard: blur and a timer can both call `autosaveNow`. */
  #autosaveBusy = false;
  #recoveryDecision: ((accept: boolean) => void) | null = null;

  get ready(): boolean {
    return this.status === "ready" && this.#aurora !== null;
  }

  /**
   * Initialize the renderer against `canvas`. Safe to call once per canvas.
   *
   * `restore` is how a document opens on boot, and passing none means none was
   * restored — in which case the document store is consulted (`F3`) and only
   * then is a new document started, which is what brings up the starter scene.
   * **The seed is bound to "new document", not to "boot"** (§5), so a restored
   * autosave is not quietly stacked on top of three demo shapes.
   */
  async attach(canvas: HTMLCanvasElement, restore?: RestoreDocument): Promise<void> {
    if (this.status === "initializing" || this.status === "ready") return;

    if (!isWebGPUSupported()) {
      this.status = "unsupported";
      return;
    }

    this.status = "initializing";
    try {
      const aurora = await createRenderer(canvas);
      this.#aurora = aurora;
      aurora.start();
      this.status = "ready";
      // The registry's command names are a startup constant (see the field),
      // so they are read once here and never re-pulled: a command added to
      // the registry appears on the next reload, which is the only way one
      // ever appears.
      this.commandNames = aurora.commandNames();
      this.commandCatalog = aurora.commandCatalog();
      // App state before document state: `#openOnBoot` can wait on the
      // recovery prompt for as long as the user leaves it open, and the snap
      // bar and view toggles should not show guesses meanwhile. Both read
      // settings no document change touches.
      this.refreshPointerSettings();
      this.refreshViewMode();
      // The active construction plane is session state like those two, so it is
      // read here for their reason: `#openOnBoot` can sit on the recovery prompt
      // indefinitely, and the toolbar's readout should say what the core holds
      // rather than nothing meanwhile (`5.4`). The named-frame list it also
      // reads is empty until a document opens, which is the truth.
      this.refreshCPlanes();
      await this.#openOnBoot(restore);
      this.refreshPrompt();
    } catch (error) {
      this.status = "error";
      this.errorMessage = error instanceof Error ? error.message : String(error);
      console.error("Aurora: failed to initialize renderer", error);
    }
  }

  resize(width: number, height: number): void {
    this.#aurora?.resize(width, height);
  }

  orbit(deltaYaw: number, deltaPitch: number): void {
    this.#aurora?.orbit(deltaYaw, deltaPitch);
  }

  pan(dx: number, dy: number): void {
    this.#aurora?.pan(dx, dy);
  }

  /**
   * Zoom; positive moves closer.
   *
   * The cursor is optional and carried in **device pixels** within the canvas —
   * the units `resize` and the pointer calls already speak. Given one, the core
   * holds the world point under it while the camera dollies (`0.7d`); omitted,
   * it is the pivot-centred dolly a programmatic zoom has always meant. The
   * pair is forwarded straight through: which anchor the cursor names, and how
   * the camera keeps it, are the core's (invariant 6), and a second dpr
   * conversion or a canvas-centre fallback here would be chrome inventing
   * camera math.
   */
  zoom(amount: number, xDevicePx?: number, yDevicePx?: number): void {
    this.#aurora?.zoom(amount, xDevicePx, yDevicePx);
  }

  setProjection(projection: Projection): void {
    this.projection = projection;
    this.#aurora?.setProjection(projection);
  }

  setStandardView(view: StandardView): void {
    this.#aurora?.setStandardView(view);
  }

  zoomToFit(): void {
    this.#aurora?.zoomToFit();
  }

  /**
   * Switch the wireframe view mode on or off, and re-read what the core now
   * holds.
   *
   * **Read back rather than assumed**, the rule `setOrtho` and `setProjection`
   * already follow: the core owns the mode (`isWireframe` exists to say so),
   * and a copy of a toggle in the chrome disagrees with it the first time
   * anything but a click changes one.
   *
   * What the mode *is* is the core's too — face-boundary edges drawn over the
   * shaded model, not instead of it — so nothing here decides how it looks.
   */
  setWireframe(on: boolean): void {
    this.#aurora?.setWireframe(on);
    this.refreshViewMode();
  }

  /**
   * Re-read the view mode the core holds. What the toolbar's toggle mounts on.
   *
   * Called once on `attach`, and that is currently enough: the flag is app
   * state, not document state — `loadDocument` restores the saved camera but
   * never touches the view mode — so nothing but `setWireframe` can change it
   * afterwards. If the mode ever joins the saved VIEW chunk, this call belongs
   * in `#afterDocumentChange` beside the projection's read, which is there for
   * exactly that reason.
   */
  refreshViewMode(): void {
    this.wireframe = this.#aurora?.isWireframe() ?? false;
  }

  // No `addBox` / `addExtrusion` / `addPrism` here, and that is deliberate
  // (`2.13`). They were thin wrappers over three boundary exports that built a
  // solid from raw numbers — no prompt, no snap, no `Class=`/`Level=` — and
  // the elements they minted were generics beside the typed tools'
  // provenanced ones. Geometry is created by `commandInput`, `pointerClick`
  // and the toolbar; the exports went with the panel cards that called them.

  clear(): void {
    this.#aurora?.clearObjects();
    this.#afterModelChange();
  }

  /**
   * Submit one line of command input, exactly as typed.
   *
   * One submission is one input — the core's parser never splits on whitespace
   * — so `""` is Enter, which repeats the last command when idle and answers
   * the pending prompt's default keyword when one is running.
   */
  commandInput(text: string): void {
    // First, before the core answers: submitting *any* line is the user's own
    // orientation (TOOL-224), so the hint goes whatever the submission does —
    // a typo the core refuses is still proof the command line was found.
    this.dismissFirstRunHint();
    // The `Commands` overlay (TOOL-222): the typed word still goes through the
    // core — which resolves the name, runs the performed command and answers
    // in `prompt.error` like any other — and this flag is the chrome's
    // scrollable presentation of the same registry, read from the constant
    // catalog rather than re-parsed out of the sentence. The word resolves
    // exactly the way the core would (`Commands` in full, or the unique
    // prefix `comm` — `Copy`/`Contour`/`ContourLabel` are all shorter), so
    // the flag can never read a submission the core would refuse. Any other
    // submission lowers it, so the overlay never outlives the answer it shows.
    const typed = text.trim().toLowerCase();
    this.showCommands = typed === "commands" || typed === "comm";
    this.#settleTerrainNotice(readPrompt(this.#aurora?.commandInput(text)));
    this.#afterModelChange();
  }

  /**
   * Raise or lower the help overlay from a click (`TOOL-371`).
   *
   * The header's `?` button, which is the door for a user who does not yet know
   * that typing `Commands` opens the same panel — the failure this row was filed
   * for: help locked behind knowing help exists. A toggle rather than an open,
   * because the button is the thing on screen the user will aim at to put it
   * away again; Escape (the shell's keydown) still lowers it too.
   *
   * **Touches the core not at all**, which is what lets it stay live in every
   * state the rest of the header is closed in — before `attach`, and while a
   * command is asking for a point. The catalogue it renders was read once at
   * `attach` (`commandCatalog`) and the rest is static copy, so there is no
   * crossing to make here and no prompt to disturb.
   */
  toggleCommandHelp(): void {
    this.showCommands = !this.showCommands;
  }

  /**
   * Cancel the running command, or clear the message when idle.
   *
   * Named for what Escape *means* rather than for the key, because the key is
   * the caller's business and the core takes a `PromptKey`, not a DOM key
   * string.
   */
  cancelCommand(): void {
    this.prompt = readPrompt(this.#aurora?.commandKey(PromptKey.Escape));
  }

  /**
   * Enter, from the viewport rather than from the command line.
   *
   * A right click in the viewport is Enter — Rhino's convention, and the
   * gesture Aurora adopted in `3.7`. It ends the running command with what it
   * has, and repeats the last command when idle, because that is what Enter
   * already does; `""` is Enter, so this is deliberately the *same* call the
   * command line makes rather than a second path that could come to differ.
   *
   * Named for what the gesture means rather than for the button, for the reason
   * `cancelCommand` is not called `escape`: which input produces it is the
   * caller's business.
   */
  enterCommand(): void {
    this.commandInput("");
  }

  /**
   * Draw on the world XY frame — `CPlane World`, typed (`5.4`).
   *
   * **Two submissions, because one submission is one input**: the core's parser
   * never splits on whitespace, so `"CPlane World"` would arrive as a single
   * command word that no registry entry answers to. The command name starts the
   * tool and the keyword answers its first prompt, which is exactly the pair a
   * user types.
   *
   * Refused unless the session is idle, and that is a guard rather than a second
   * copy of the toolbar's `disabled`: mid-command these strings are *answers* to
   * whatever a tool just asked, and the sequence below ends in one that would be
   * read as Enter — which commits a running tool with what it has. The toolbar
   * closes its control for the same reason its command buttons are closed; this
   * is what makes a caller that forgets harmless instead of destructive.
   */
  setCPlaneWorld(): void {
    if (this.prompt.mode !== PromptMode.Idle) return;
    this.commandInput("CPlane");
    this.commandInput("World");
  }

  /**
   * Draw on the frame the document calls `name` — `CPlane Name=<name>`, typed
   * (`5.4`).
   *
   * Three submissions, for `setCPlaneWorld`'s reason plus one: naming a frame
   * sets an *option*, and setting an option does not answer the pending prompt,
   * so the empty third input is the Enter that commits. Preconditions are that
   * method's too.
   *
   * **Not validated here.** A name the document does not know comes back as the
   * core's own refusal in `prompt.error` — "no CPlane called X; try …" — which
   * is the sentence a typed command produces, and the list this is called from
   * came from the core one refresh ago. Checking it here would be a second copy
   * of a lookup that can go stale between the check and the command anyway.
   */
  setCPlaneNamed(name: string): void {
    if (this.prompt.mode !== PromptMode.Idle) return;
    this.commandInput("CPlane");
    this.commandInput(`Name=${name}`);
    this.commandInput("");
  }

  /**
   * Undo the last completed command.
   *
   * One call steps back exactly one command, however it was finished — a click
   * and a typed line take one record each. What is *not* stepped: the camera,
   * the view toggles and the snap bar, none of which are in the core's undo
   * ring, which is Rhino's behaviour too.
   *
   * **Refusals arrive as `prompt.error`**, the same field a rejected command
   * line input uses, so the command line renders them with no extra wiring.
   * That is the whole reason this returns a prompt rather than nothing:
   * "nothing to undo" and "the ring dropped it" are different facts, and
   * showing neither is indistinguishable from a dead key.
   */
  undo(): void {
    this.prompt = readPrompt(this.#aurora?.undo());
    this.#afterModelChange();
  }

  /** Redo the last undone command. The counterpart of `undo`, refusals and all. */
  redo(): void {
    this.prompt = readPrompt(this.#aurora?.redo());
    this.#afterModelChange();
  }

  /**
   * Re-read the prompt without submitting anything.
   *
   * What the widget renders on mount, and the read for anything that changes
   * the prompt without input — a tool asking its next question, which since
   * `3.4` is every drawing command.
   */
  refreshPrompt(): void {
    this.prompt = readPrompt(this.#aurora?.commandState());
  }

  /**
   * Tell the core where the pointer is, in **device pixels** within the canvas
   * — the same units `resize` takes.
   *
   * The core decides what that means: it snaps to model geometry, or falls back
   * to the construction plane with Ortho and Planar applied, and draws the
   * rubber band and snap marker itself on its next frame. The *drawing* still
   * needs nothing from this side: the preview is drawn in Rust, so this crosses
   * the boundary once per pointer event rather than once per frame (invariant
   * 6).
   *
   * What does come back is the readout (`1.9`) — the resolved point, and the
   * distance and angle from the rubber band's base — and it rides this call
   * rather than a second one for the same reason: a separate accessor would be
   * a second crossing per event, and could answer differently from the marker
   * the user is looking at. `undefined` means there was nothing to resolve, and
   * blanks the bar.
   *
   * Cheap when idle — the snap query runs only while a command is asking for
   * a point, and the one other thing a hover does (`4.1`, the gumball's
   * hover highlight) is a bounded hit test that exists only while something
   * is selected.
   */
  pointerMove(xDevicePx: number, yDevicePx: number): void {
    this.readout = readoutText(this.#aurora?.pointerMove(xDevicePx, yDevicePx));
  }

  /**
   * Pick: answer the pending point prompt with the point under the pointer, in
   * **device pixels** within the canvas — the same units `pointerMove` takes.
   *
   * The core resolves the position exactly as the preview did — object snaps
   * first, then the construction plane with Ortho and Planar applied — and
   * hands the result to the running tool. A click and a typed coordinate are
   * indistinguishable by the time a tool sees one, so a command finished by a
   * click takes the same single undo record, and a relative coordinate typed
   * afterwards is relative to the click.
   *
   * Does nothing unless a command is actually asking for a point, and nothing
   * when the pointer resolves to no point at all — the core decides, and says
   * so by returning the prompt as it now stands.
   *
   * The prompt comes back because a pick usually changes the question, and it
   * is assigned here for the same reason `commandInput` assigns it: state is
   * pulled from the core, never pushed by it (D1).
   *
   * **The readout is dropped rather than kept or recomputed** (`1.9`). The pick
   * has just moved the base point every distance and angle in it was measured
   * from, so what is on screen has become a statement about a band that no
   * longer exists; the next pointer move — a pixel of travel — replaces it with
   * one about the new one. Blank for that moment is the honest reading, and a
   * second crossing to re-ask would state a distance of zero, which is a
   * measurement nobody took.
   */
  pointerClick(xDevicePx: number, yDevicePx: number, add = false, remove = false): void {
    this.prompt = readPrompt(this.#aurora?.pointerClick(xDevicePx, yDevicePx, add, remove));
    this.readout = null;
    this.#afterModelChange();
  }

  /**
   * Begin a marquee at a press on empty space, in **device pixels** (`2.12`).
   * `false` when this press is not one — over an object or a curve, or with a
   * command asking for a point — and the caller's own gesture stands.
   *
   * Asked once, on the press, exactly as `gumballDragBegin` is: the answer
   * decides the gesture, so a drag that later passes over an object is still
   * the marquee it started as.
   */
  marqueeBegin(xDevicePx: number, yDevicePx: number): boolean {
    return this.#aurora?.marqueeBegin(xDevicePx, yDevicePx) ?? false;
  }

  /**
   * How the marquee as it now stands would catch: `true` for a window (wholly
   * enclosed, dragged left to right), `false` for a crossing (touched, dragged
   * right to left), `undefined` when no marquee is running.
   *
   * Asked so the rubber band is styled from the rule that will actually be
   * applied. Deriving it here from the sign of the drag would be a second copy
   * of D60's test, and a viewport whose outline says "enclosed" while the
   * release takes everything it touched is worse than one with no outline.
   */
  marqueeTo(xDevicePx: number, yDevicePx: number): boolean | undefined {
    return this.#aurora?.marqueeTo(xDevicePx, yDevicePx);
  }

  /**
   * Finish the marquee and select what it caught, in **device pixels**.
   *
   * Selection is view state, not a model edit — so, like `selectObject`, only
   * the selection is re-read, and it is re-read rather than assumed from what
   * the rectangle looked like on this side (D1: pull, never push).
   */
  marqueeEnd(xDevicePx: number, yDevicePx: number): void {
    if (this.#aurora?.marqueeEnd(xDevicePx, yDevicePx)) this.refreshSelection();
  }

  /**
   * Abandon a marquee without applying it: the OS took the pointer, or the
   * press turned out to be a click.
   *
   * Idempotent in the core, so it can be called on every gesture end without
   * this side tracking whether one was running.
   */
  marqueeCancel(): void {
    this.#aurora?.marqueeCancel();
  }

  /**
   * Forget where the pointer was: it left the canvas, or a camera drag started.
   *
   * Without it the last rubber band stays on screen anchored to a cursor that
   * is no longer there, and swings around the model while orbiting as though it
   * were geometry.
   *
   * The readout goes with it (`1.9`), and for the same reason: a position left
   * in the status bar while the cursor is over the snap bar, or while the camera
   * is turning under it, is a number about nowhere.
   */
  clearPointer(): void {
    this.#aurora?.clearPointer();
    this.readout = null;
  }

  /**
   * Select the object a panel row names (`2.6`).
   *
   * The core applies its own rules — a stale, hidden or malformed handle
   * clears instead, its click-on-nothing rule — so the selection is re-read
   * rather than assumed from the argument (D1: pull, never push). Selection
   * is view state, not a model edit: the object list and the dirty flag have
   * nothing to re-read, so only the selection is pulled.
   *
   * `add` (Shift) and `remove` (Ctrl) are the viewport's own modifiers applied
   * to a row click (`2.14`): omitted means "this and nothing else", which is
   * what every caller before that row meant. The rules for combining them —
   * Ctrl wins when both are held, a modified click that resolves to nothing
   * changes nothing — are the core's, applied there and not re-implemented on
   * this side.
   */
  selectObject(id: ObjectHandle, add = false, remove = false): void {
    this.#aurora?.selectObject(id, add, remove);
    this.refreshSelection();
  }

  /**
   * Name the element a panel row names, or clear its name (`2.8`).
   *
   * Blank clears, and the class label comes back — the core's rule, applied
   * there and not re-implemented here (it trims, so a field of spaces clears
   * too). Nothing is validated on this side: a name is not identity, so
   * duplicates are ordinary and there is nothing to refuse.
   *
   * A rename **is** a model edit, so the answer is acted on the way
   * `gumballDragEnd`'s is: `true` means the core took an undo record and
   * everything a model change can alter is re-read — the labels in the panel,
   * the dirty flag, the autosave clock. `false` — a stale row, or the name
   * already being what was typed — deliberately re-reads nothing, so
   * re-affirming a name neither churns the panel nor dirties the document.
   */
  setObjectName(id: ObjectHandle, name: string): void {
    if (this.#aurora?.setObjectName(id, name)) this.#afterModelChange();
  }

  /**
   * Pin a colour on the element a panel row names, or clear the one it has
   * (`2.11`).
   *
   * `color` is four RGBA bytes — the core's encoding, unchanged — and `null`
   * clears the override, putting the element back to whatever the viewport
   * resolves by default. Clearing is a first-class action rather than setting
   * a pale colour: the core keeps "no override" distinct from every colour, so
   * this side must be able to say it.
   *
   * A recolour **is** a model edit, so the answer is acted on exactly as
   * `setObjectName`'s is: `true` means the core took an undo record and
   * everything a model change can alter is re-read — the swatches in the
   * panel, the dirty flag, the autosave clock. `false` — a stale row, a
   * malformed colour, or the colour already being the one asked for —
   * re-reads nothing, so re-picking the swatch that is already lit neither
   * churns the panel nor dirties the document.
   *
   * Nothing is validated here: the core refuses anything that is not exactly
   * four bytes and says so in the console, and a second length check on this
   * side would be a second rule to keep in step with it.
   */
  setObjectColor(id: ObjectHandle, color: Uint8Array | null): void {
    if (this.#aurora?.setObjectColor(id, color)) this.#afterModelChange();
  }

  /**
   * The recipe one panel row's element carries, or `null` when it is
   * authored — the answer the ObjectPanel's parametric form is built from
   * (TOOL-155).
   *
   * A pull, exactly as `recipeOf` is on the core: the panel asks when a row
   * is selected, and `null` and a summary are equally answers. `null` is
   * "authored, so there is nothing to edit" — the form renders only for a
   * derived element, and the panel never invents one. The summary's fields
   * are the recipe's own (`op`, `sweep`, `profile`), so a second recipe
   * variant arrives with a new `op` and a form here, not a redesign.
   */
  recipeOf(id: ObjectHandle): RecipeSummary | null {
    return this.#aurora?.recipeOf(id) ?? null;
  }

  /**
   * Set one parameter of a derived element's recipe — today the sweep's z,
   * which is a parametric box's height — rebuilding the solid under the same
   * element as exactly one undo record (TOOL-155).
   *
   * A parametric edit **is** a model edit, so the answer is acted on exactly
   * as `setObjectName`'s is: `true` means the core took an undo record and
   * everything a model change can alter is re-read — the panel's own fields,
   * the viewport, the dirty flag, the autosave clock. `false` — a stale
   * handle, an authored element, or the rebuild's own refusal — re-reads
   * nothing, because the element is exactly as it was (`7.3`'s guarantee:
   * the old recipe is restored byte-for-byte, and nothing is recorded).
   */
  setRecipeParam(id: ObjectHandle, z: number): void {
    if (this.#aurora?.setRecipeParam(id, z)) this.#afterModelChange();
  }

  /**
   * The property sets one panel row's element carries, or `null` when the
   * handle names no live element — the answer the ObjectPanel's pset editor
   * is built from (TOOL-455).
   *
   * A pull, exactly as `recipeOf` is on the core: the panel asks when a row
   * is selected and after every model change, and `null` (a stale handle) and
   * a list (possibly empty) are equally answers. The sets cross as data —
   * name, key, and each value's kind plus magnitude in metres — never a
   * pre-formatted string, so the panel renders the right field for the kind
   * and converts a length at render against `displayUnit`, exactly as
   * `ObjectEntry.detail` does.
   */
  psetsOf(id: ObjectHandle): PropertySetSummary[] | null {
    return this.#aurora?.psetsOf(id) ?? null;
  }

  /**
   * Set one typed property on the element a panel row names, taking exactly
   * one undo record (TOOL-455).
   *
   * `kind` names the `PropertyValue` variant — `"text"`, `"boolean"` or
   * `"length"` — and `value` is its payload as the core expects it: the text,
   * `"true"`/`"false"`, or the length **in metres** (the panel converts from
   * `displayUnit` before calling, as it does for every typed length). The
   * core constructs the variant, so the typed-ness the model guarantees is
   * never a string coerced on this side.
   *
   * A property edit **is** a model edit, so the answer is acted on exactly as
   * `setObjectName`'s is: `true` means the core took an undo record and
   * everything a model change can alter is re-read — the panel's own fields,
   * the dirty flag, the autosave clock. `false` — a stale handle, a
   * re-affirmation of the value already held, or a malformed payload —
   * re-reads nothing.
   */
  setObjectProperty(
    id: ObjectHandle,
    set: string,
    key: string,
    kind: "text" | "boolean" | "length",
    value: string,
  ): void {
    if (this.#aurora?.setObjectProperty(id, set, key, kind, value)) this.#afterModelChange();
  }

  /**
   * Deselect everything, taking the gumball off screen.
   *
   * A panel click on the already-highlighted row lands here: the core's own
   * doc names this the call that makes a panel click mean "start again".
   */
  clearSelection(): void {
    this.#aurora?.clearSelection();
    this.refreshSelection();
  }

  /**
   * Grab the gumball handle under the pointer and start dragging it, in
   * **device pixels** — the same units `pointerMove` takes. `false` when no
   * handle is there, or the grab is degenerate and the core refused it.
   *
   * `false` is the viewport's cue to open a camera gesture instead: the core
   * is asked once, on the press, and the answer decides the whole gesture
   * (`4.2`). The hit test and the drag math live in Rust with the widget's
   * geometry (invariant 6); nothing on this side knows where the handles are.
   *
   * `clone` is the press's Alt (Option on macOS) and lands the whole gesture on
   * a **duplicate** instead: the source stays put, the copy takes the drag, and
   * the release records one undo (`4.5`). It is asked at the press for the same
   * reason the handle is — the answer decides the gesture, so a key let go
   * mid-drag changes nothing — and it defaults to the plain drag, which keeps
   * every existing call site meaning what it did.
   */
  gumballDragBegin(xDevicePx: number, yDevicePx: number, clone = false): boolean {
    return this.#aurora?.gumballDragBegin(xDevicePx, yDevicePx, clone) ?? false;
  }

  /**
   * Measure the live gumball drag at a new pointer position, in **device
   * pixels**, moving the grabbed object to match.
   *
   * The `false` needs no handling, per the boundary's own contract: it means
   * nothing is being dragged, or the pointer is momentarily somewhere the drag
   * cannot be measured from — the object holds the last measurable position
   * rather than snapping back to where the drag started.
   */
  gumballDragTo(xDevicePx: number, yDevicePx: number): boolean {
    return this.#aurora?.gumballDragTo(xDevicePx, yDevicePx) ?? false;
  }

  /**
   * End the live gumball drag, leaving the object where it was dragged.
   * Idempotent, so `pointerup` and `pointercancel` can both land here.
   *
   * Since `4.3` a completed drag **is a model edit**: the core answers `true`
   * when it took an undo record — the solid replaced, the selection re-seated
   * onto the new handle — and `false` when nothing changed (nothing was being
   * dragged, the pointer never produced a measurable move, or the move was
   * refused and logged). `true` is the cue to re-read what a model edit can
   * alter: the panel's extents, the dirty flag, and the re-seated selection.
   * `false` deliberately re-reads nothing, so a click that merely grazed a
   * handle does not churn the panel.
   */
  gumballDragEnd(): void {
    if (this.#aurora?.gumballDragEnd()) this.#afterModelChange();
  }

  /**
   * Switch a drawing constraint on or off, and re-read what the core now holds.
   *
   * **Read back rather than assumed.** The core owns the toggle (the same rule
   * `isWireframe` follows), so this assigns from `is*` rather than from the
   * argument: two copies of a toggle disagree the first time anything but a
   * click changes one.
   */
  setOrtho(on: boolean): void {
    this.#aurora?.setOrtho(on);
    this.#readConstraints();
  }

  setPlanar(on: boolean): void {
    this.#aurora?.setPlanar(on);
    this.#readConstraints();
  }

  /**
   * Arm or disarm one kind of object snap.
   *
   * Per kind, because that is what a snap bar is: `End` on and `Near` off is
   * the state the core ships, and no boolean expresses it. Every kind off *is*
   * snapping off — there is no separate flag.
   */
  setSnapKind(kind: SnapKind, on: boolean): void {
    this.#aurora?.setSnapKind(kind, on);
    this.#readSnapKinds();
    // Arming the mode the surface-snap note names IS its dismissal
    // (`TOOL-333`): the arm clears the note for the session through the
    // note's own condition, and this persists it so next launch does not
    // re-teach a mode the user has already found.
    if (kind === SnapKind.Surface && on) this.dismissSurfaceSnapHint();
  }

  /** Re-read every pointer setting the core holds. What the snap bar mounts on. */
  refreshPointerSettings(): void {
    this.#readConstraints();
    this.#readSnapKinds();
  }

  #readConstraints(): void {
    this.ortho = this.#aurora?.isOrtho() ?? false;
    this.planar = this.#aurora?.isPlanar() ?? false;
  }

  #readSnapKinds(): void {
    const aurora = this.#aurora;
    // A fresh object, not a mutation: `$state` tracks the assignment, and
    // writing into the old one would leave a bar that only updates when
    // something else happens to re-render it.
    this.snapKinds = Object.fromEntries(
      SNAP_KINDS.map(({ kind }) => [kind, aurora?.isSnapKind(kind) ?? false]),
    ) as Record<SnapKind, boolean>;
  }

  // -------------------------------------------------------------------------
  // The document: new, open, save (`F2`)
  //
  // Every one of these ends the same way, in `#afterDocumentChange`: the object
  // list and the dirty flag are re-read from the core rather than predicted
  // here. That is the same rule the snap bar follows and the reason the panel
  // no longer misses a solid a typed command created.
  // -------------------------------------------------------------------------

  /**
   * Start a new document: a fresh identity, an empty model, and the starter
   * scene in it.
   *
   * The two values the core cannot produce are minted here and nowhere else —
   * sixteen bytes of identity and the wall clock. Refuses, and says so, if the
   * user has unsaved work they do not want to discard.
   */
  newDocument(): void {
    // While a revision is viewed: leave the copy and start fresh, rather
    // than refuse with nowhere to go — `#discardUnsavedWork` would say yes
    // anyway, and the copy is recoverable from the History list it came from.
    if (this.viewingRevision !== null) this.viewingRevision = null;
    if (!this.#discardUnsavedWork("Start a new document")) return;
    this.#tryFileOperation("Could not start a new document", () => {
      const id = mintDocumentId();
      this.#aurora?.newDocument(id, Date.now());
      this.#files.forget();
      this.fileName = DEFAULT_FILE_NAME;
      // Keyed from the id in hand rather than read back through
      // `documentId()`: this is the one path that *mints* the identity, so
      // the two are the same sixteen bytes by construction and a round trip
      // through the boundary could only disagree by being broken. The
      // revision starts at 1 because the id is new — no store can hold a
      // lineage under it. Every other door takes `F3c`'s route below.
      this.#rekeyStorage(hexId(id), 1);
      this.#afterDocumentChange();
      this.zoomToFit();
    });
  }

  /** Open a document the user picks. */
  async openDocument(): Promise<void> {
    if (!this.#discardUnsavedWork("Open another document")) return;
    await this.#whileBusy("Could not open the document", async () => {
      const picked = await this.#files.open();
      if (picked === null) return;
      // Listed BEFORE the adopt, so no `await` separates the document
      // changing from its storage key following it: an autosave landing in
      // that window would write the new document's bytes into the old
      // document's lineage. `fileBusy` covers this one, and the ordering
      // means it does not have to.
      const revisions = await this.#storedRevisions();
      // The document is byte-for-byte the file the user just chose, so it
      // opens clean: a dirty dot here would prompt on close for nothing.
      this.#adopt(picked, Adopt.Saved);
      // After a successful adopt only: a refused file leaves the open
      // document, whose lineage must survive with it.
      this.#rekeyToOpenDocument(revisions);
    });
  }

  /**
   * Open bytes that arrived without a picker: a drag-drop today, `F3`'s
   * restored autosave tomorrow.
   *
   * The core decides whether they are a document at all — nothing here so much
   * as checks the extension, because "is this an Aurora file" is a question
   * with one authoritative answer and it is not in TypeScript.
   *
   * **Adopted clean, decided rather than inherited** (`F3b`). Two readings were
   * available: dropped bytes carry no writable handle, which argues a save is
   * owed, and dropped bytes *are* a file the user still has, which argues
   * nothing is. The second is what `isModified` answers — "does this document
   * differ from the file it came from" — and the first is a question about
   * where the next Save goes, which `#files.forget()` below already settles.
   * Marking an untouched drop dirty would put a prompt in front of a user who
   * has lost nothing, which is how a close prompt stops being read at all.
   */
  async openBytes(name: string, bytes: Uint8Array): Promise<void> {
    if (!this.#discardUnsavedWork("Open this document")) return;
    await this.#whileBusy("Could not open the document", async () => {
      // Dropped bytes carry no writable handle, so the first Save asks where
      // to put them rather than overwriting whatever was picked last.
      this.#files.forget();
      const revisions = await this.#storedRevisions();
      this.#adopt({ name, bytes }, Adopt.Saved);
      // The dropped file is the same document as the one dropped yesterday
      // when its bytes say so, and its autosaves continue that lineage
      // (`F3c`) — a drag-drop was one of the three doors minting a surrogate.
      this.#rekeyToOpenDocument(revisions);
    });
  }

  /**
   * Import a DXF the user picks, adding its linework to the open document
   * (`F7a`).
   *
   * **Not an open**: nothing is replaced, so there is no unsaved work to
   * discard and nothing to confirm. The document keeps its name and its file;
   * what it gains is curves, and the dirty flag says so afterwards like any
   * other edit.
   */
  async importDocument(): Promise<void> {
    await this.#whileBusy("Could not import the drawing", async () => {
      // An import is an edit, and a viewing copy edits nothing (`F8`).
      if (this.viewingRevision !== null) return;
      const picked = await this.#files.openForImport(DXF_IMPORT_FORMAT);
      if (picked === null) return;
      this.#import(picked);
    });
  }

  /**
   * Import bytes that arrived without a picker: a `.dxf` dropped on the window.
   *
   * The extension is what routed them here (`AppShell.svelte`), and it is a
   * *routing* decision rather than a claim about the contents — whether these
   * bytes are a DXF at all is the parser's answer, and its refusal names the
   * line it gave up on.
   */
  async importBytes(name: string, bytes: Uint8Array): Promise<void> {
    await this.#whileBusy("Could not import the drawing", async () => {
      if (this.viewingRevision !== null) return;
      this.#import({ name, bytes });
    });
  }

  /**
   * Import a DEM the user picks: hand its bytes to the core, then submit
   * `ImportTerrain` so its window/datum prompts run exactly as if typed
   * (`TOOL-161`).
   *
   * **Not an open**, for `importDocument`'s reason: nothing is replaced, and
   * the document keeps its name and its file. But where a DXF import finishes
   * inside one call, a terrain import is a *command* — the bytes cross first
   * (`importTerrainBytes`, which reads the header at the door and refuses an
   * unreadable file before any command runs), and the submitted line then
   * finds them parked and asks how much of the grid to import. The user
   * answers the window prompt exactly as if they had typed `ImportTerrain`.
   */
  async importTerrain(): Promise<void> {
    await this.#whileBusy("Could not import the terrain", async () => {
      if (this.viewingRevision !== null) return;
      const picked = await this.#files.openForImport(TERRAIN_IMPORT_FORMAT);
      if (picked === null) return;
      this.#terrain(picked);
    });
  }

  /**
   * Terrain bytes that arrived without a picker: a `.asc` dropped on the
   * window. Routed here by the extension, exactly as `importBytes` is — and
   * with the same rule that the extension decided nothing about the contents,
   * which the parser's refusal states in its own words.
   */
  async importTerrainBytes(name: string, bytes: Uint8Array): Promise<void> {
    await this.#whileBusy("Could not import the terrain", async () => {
      if (this.viewingRevision !== null) return;
      this.#terrain({ name, bytes });
    });
  }

  /**
   * Load the bundled sample site: fetch the shipped synthetic `.asc` and hand
   * its bytes to the same door a dropped file takes (`TOOL-374`).
   *
   * **The teaching value is the flow, so the flow is not bypassed.** This
   * arrives at `#terrain` exactly where `importTerrainBytes` does, which parks
   * the bytes and submits `ImportTerrain` — so the user answers the same
   * window/`All`, `Stride=`, `Datum=` and `Base=` questions as with survey
   * data, and the grid is the only thing that came pre-supplied. Nothing is
   * minted at boot: the fetch happens on the click and nowhere else.
   *
   * It calls the private door rather than the public {@link importTerrainBytes}
   * because that method is itself a `#whileBusy` wrapper, and a nested call
   * would hit the `fileBusy` guard and return having done **nothing** — the
   * failure would be a silent no-op, which is the worst shape available here.
   * One wrapper, one guard, and the fetch inside it so a slow network disables
   * the File buttons for its duration like any other file operation.
   *
   * A failed fetch is a *notice*, not an error: the bundled asset is missing
   * or unreachable, which the user cannot act on and did not cause, so it
   * reads as one sentence rather than a thrown-error banner.
   */
  async loadSampleSite(): Promise<void> {
    await this.#whileBusy("Could not load the sample site", async () => {
      if (this.viewingRevision !== null) return;
      const response = await fetch(SAMPLE_SITE_URL);
      if (!response.ok) {
        this.fileNotice = `No sample site loaded: the bundled ${SAMPLE_SITE_NAME} could not be read (${response.status}).`;
        return;
      }
      const bytes = new Uint8Array(await response.arrayBuffer());
      this.#terrain({ name: SAMPLE_SITE_NAME, bytes });
    });
  }

  /**
   * The shared door behind every terrain route (`TOOL-161`): deliver the
   * bytes, then submit the command. Three reach it today — the picker
   * (`importTerrain`), a dropped file (`importTerrainBytes`) and the bundled
   * sample (`loadSampleSite`, `TOOL-374`) — and they differ only in where the
   * bytes came from, which is the whole reason this is one method.
   *
   * A `false` return from `importTerrainBytes` is the parser's refusal, which
   * the door logs as a warning rather than throwing — so the notice here is
   * the one sentence the user gets, and it names the file rather than
   * repeating words the console already has. `true` means the scratch is
   * parked and the command may be submitted; the report of what arrived rides
   * the prompt's message on completion (`#noteTerrainImport`, D94).
   */
  #terrain(picked: PickedFile): void {
    // An import is an edit, and a viewing copy edits nothing (`F8`). The
    // callers check `viewingRevision` first; this is the same guard at the
    // door itself, so a future byte source cannot forget it.
    if (this.viewingRevision !== null) return;
    // Bytes while a command runs would strand them behind that command's
    // prompts, so the running command is cancelled first — the same door
    // Escape takes, which is the seam's own rule for a mid-flight import.
    if (this.prompt.mode !== PromptMode.Idle) this.cancelCommand();
    const held = this.#aurora?.importTerrainBytes(picked.bytes) ?? false;
    if (!held) {
      this.fileNotice = `No terrain imported from ${picked.name}: the file could not be read.`;
      return;
    }
    this.#noteTerrainImport(picked.name);
    this.commandInput("ImportTerrain");
  }

  /**
   * Arrange for one completed `ImportTerrain` to report itself in the file
   * notice, beside the DXF import's record (`D94`).
   *
   * **The report crosses as the prompt's message, not as a record.** The
   * command path reports by sentence (`terrain_report` in `commands.rs`,
   * which `PromptState` carries to the widget) and the chrome composes no
   * sentence of its own here — `TerrainSummary` stays `importDem`'s record
   * for a caller that never asks a question, and routing it through the
   * command flow would be a second copy of the same words. A terrain import
   * ends `Idle` with a message where every other command ends `Idle` with
   * none (`Command::perform`'s contract: `Some(sentence)` lands in the
   * prompt), so "the command that just ended was the one this armed" is a
   * fact the prompt itself states. The refusal crosses the same prompt's
   * `error` field instead (`TOOL-220`, in `#settleTerrainNotice`) — the
   * performed-command refusal channel `commandInput` already documents.
   */
  #noteTerrainImport(name: string): void {
    this.#pendingTerrainNotice = name;
  }

  /**
   * Called with every submitted line's resulting prompt: when the armed
   * `ImportTerrain` has ended, its report becomes the file notice — or its
   * refusal the file error (`TOOL-220`).
   *
   * Only the completion of *that* command qualifies — an Escape leaves no
   * message, no error, and nothing to show, which is the truth of the import
   * not happening. The arm is spent either way: it names the file whose
   * bytes started this run, and a stale one would otherwise outlive it.
   * Takes the prompt rather than reading the field so the corner picks that
   * leave the command running cannot be mistaken for its end.
   */
  #settleTerrainNotice(prompt: Prompt): void {
    this.prompt = prompt;
    const armed = this.#pendingTerrainNotice;
    if (armed === null) return;
    if (prompt.mode === PromptMode.Idle) {
      this.#pendingTerrainNotice = null;
      if (prompt.command !== "ImportTerrain") return;
      if (prompt.error !== undefined) {
        // TOOL-213's typed-path guard refuses through `prompt.error`, the
        // performed-command refusal channel (`command_input`'s contract) — an
        // over-ceiling `All` or `Stride=` ends the command with the measured
        // numbers and the `Stride=` that fits in that field, not in
        // `message`. Mirroring it here is what the row exists for: the
        // refusal names the file beside the import's other records rather
        // than dying in a command line the user may have left hours ago.
        // `fileError`, not `fileNotice`: a refusal is not a record, and the
        // destructive styling is what keeps it from reading as one.
        this.fileError = `${armed}: ${prompt.error}`;
        return;
      }
      if (prompt.message !== "") {
        this.fileNotice = `${armed}: ${prompt.message}`;
      }
    }
  }

  /**
   * Hand picked bytes to the importer and say what came of it.
   *
   * The zoom is conditional on something having arrived: framing everything
   * because an import brought in nothing would move the camera to report a
   * failure. When linework *did* arrive it is what the user is here for — the
   * survey they are about to trace — and it may be nowhere near the model they
   * had on screen.
   */
  #import(picked: PickedFile): void {
    // An import is an edit, and a viewing copy edits nothing (`F8`). The
    // callers check `viewingRevision` first; this is the same guard at the
    // door itself, so a future byte source cannot forget it.
    if (this.viewingRevision !== null) return;
    const summary = this.#aurora?.importDxf(picked.bytes);
    if (summary === undefined) return;
    this.#afterModelChange();
    this.fileNotice = importReport(picked.name, summary);
    if (summary.curves > 0) this.zoomToFit();
  }

  /** Save to where this document already lives, asking only if nowhere. */
  async saveDocument(): Promise<void> {
    await this.#write(false);
  }

  /** Save somewhere new, always asking. */
  async saveDocumentAs(): Promise<void> {
    await this.#write(true);
  }

  /**
   * Encode and write, in that order — after the destination is known.
   *
   * The core marks the document unmodified as it produces the bytes, so asking
   * where they go *first* is what keeps a cancelled picker from reporting
   * unsaved work as saved. See `DocumentFiles.destination`.
   */
  async #write(fresh: boolean): Promise<void> {
    await this.#whileBusy("Could not save the document", async () => {
      // A viewing copy has no file of its own and writes nothing (`F8`):
      // saving it would overwrite the live head's slot in the store, which
      // is the one outcome the read-only copy exists to rule out. Restore is
      // the door forward.
      if (this.viewingRevision !== null) return;
      const destination = await this.#files.destination(this.fileName, fresh);
      if (destination === null) return;
      const bytes = this.#aurora?.saveDocument(Date.now());
      if (bytes === undefined) return;
      const copy = copyOf(bytes);
      await destination.write(copy);
      this.fileName = destination.name;
      this.#afterDocumentChange();
      // The same bytes, retained in the store (P8: "the last explicit save").
      // This copy is the baseline recovery compares autosaves against, and a
      // failure to keep it must not turn a save that reached the user's file
      // into a reported failure — hence off the await path, warning only.
      void this.#storeSavedCopy(copy);
    });
  }

  /**
   * Write the visible model to a file in `chosen`'s format (`F4b`, `F5b`).
   *
   * **An export is not a save, and none of what a save does happens here**: the
   * document keeps its name, keeps its dirty flag, and does not remember where
   * these bytes went. Producing a `.glb` has not made the drawing safe, and
   * anything on screen that implied it had would be a lie the user acts on.
   *
   * The destination is still resolved before the bytes exist, as in `#write`,
   * though for a smaller reason: tessellating the whole model for a picker the
   * user then cancels is work nobody asked for.
   *
   * A refusal — an element whose geometry cannot be written, or site
   * coordinates asked of a document with no georeference — arrives as a thrown
   * `Error` naming what it is about, and `#whileBusy` shows its sentence. There
   * is no partial file: the core refuses the whole export rather than omitting
   * the object, because a file that opens with one wall missing is the failure
   * nobody notices.
   */
  async exportModel(chosen: ModelExport): Promise<void> {
    // The options dialog goes first, before the busy flag and before the
    // picker (`TOOL-210`): DXF and IFC are the formats whose writers take
    // answers, and asking after the destination is chosen would strand a
    // cancelled dialog with a file already picked. The label is the closed
    // roster's own key — see `writeDxf`/`writeIfc`.
    if (chosen.label === "DXF" && this.dxfDialog === null) {
      this.dxfDialog = chosen;
      return;
    }
    if (chosen.label === "IFC" && this.ifcDialog === null) {
      this.ifcDialog = chosen;
      return;
    }
    await this.#whileBusy(`Could not export ${chosen.label}`, async () => {
      const aurora = this.#aurora;
      if (aurora === null) return;
      const destination = await this.#files.exportDestination(
        withExtension(this.fileName, chosen.format.extension),
        chosen.format,
      );
      if (destination === null) return;
      const write =
        chosen.label === "DXF"
          ? (a: Aurora) => writeDxf(a, this.dxfOptions)
          : chosen.label === "IFC"
            ? (a: Aurora) => writeIfc(a, this.ifcOptions)
            : chosen.write;
      await destination.write(copyOf(write(aurora)));
    });
  }

  /**
   * The options dialog's Export button (`TOOL-210`): keep the answers and run
   * the export the dialog was opened for.
   *
   * The answers are copied out of the dialog's draft rather than bound
   * straight into `dxfOptions`, so a cancel leaves the *previous* confirmed
   * set standing — the dialog edits its own draft, and this is the one write
   * of the shared field.
   */
  async confirmDxfOptions(options: DxfOptions): Promise<void> {
    const chosen = this.dxfDialog;
    if (chosen === null) return;
    this.dxfOptions = { ...options };
    this.dxfDialog = null;
    await this.exportModel(chosen);
  }

  /** The options dialog's Cancel: nothing chosen, nothing exported. */
  cancelDxfOptions(): void {
    this.dxfDialog = null;
  }

  /**
   * The IFC options dialog's Export button (`TOOL-283`): keep the answer and
   * run the export the dialog was opened for. `confirmDxfOptions`' twin: the
   * answer is copied out of the dialog's draft, so a cancel leaves the
   * *previous* confirmed set standing.
   */
  async confirmIfcOptions(options: IfcOptions): Promise<void> {
    const chosen = this.ifcDialog;
    if (chosen === null) return;
    this.ifcOptions = { ...options };
    this.ifcDialog = null;
    await this.exportModel(chosen);
  }

  /** The IFC options dialog's Cancel: nothing chosen, nothing exported. */
  cancelIfcOptions(): void {
    this.ifcDialog = null;
  }

  /**
   * Take a picked file as the open document, or report why it is not one.
   *
   * `adopt` is required rather than defaulted, and that is the whole of `F3b`
   * here: a default would be the answer three of the four sources happen to
   * want, and the fourth — recovery — is the one that loses work when it is
   * wrong. Making every caller state it means a new byte source cannot inherit
   * a claim about the user's file that nobody made for it.
   */
  #adopt(picked: PickedFile, adopt: Adopt): void {
    this.#aurora?.loadDocument(picked.bytes, adopt);
    this.fileName = picked.name;
    this.#afterDocumentChange();
    this.zoomToFit();
  }

  /**
   * Restore on boot, or start a new document — never both.
   *
   * Three sources in precedence order: a caller-supplied `restore` hook, the
   * document store's recovery offer (`F3`), and a fresh document with the
   * starter scene in it. A restore that throws is reported and falls through:
   * a damaged autosave must not leave the app with no document at all.
   */
  async #openOnBoot(restore?: RestoreDocument): Promise<void> {
    // Opened before any branch, because every path after this may write to
    // it — including the fresh document the last line starts.
    this.#store = await openDocumentStore();
    // The chain's mirror starts from the store's own answer: `null` here is
    // what makes the History menu say "unavailable" rather than "empty"
    // (`F8`), which are different facts about the user's work.
    this.refreshLineage();
    if (restore) {
      try {
        const restored = await restore();
        if (restored) {
          // Before the adopt, as in `openDocument`: the key follows the
          // document with nothing awaited in between.
          const revisions = await this.#storedRevisions();
          // A caller that already holds bytes holds them for a reason of its
          // own, and nothing about the hook says a save is owed — `F3b` reads
          // it as the picker's case. A future caller that means otherwise adds
          // the answer to `RestoreDocument`'s return value; `#adopt` takes it
          // as an argument, so that is additive here (D12).
          this.#adopt(restored, Adopt.Saved);
          this.#rekeyToOpenDocument(revisions);
          return;
        }
      } catch (error) {
        this.#reportFileError("Could not restore the last document", error);
      }
    }
    try {
      if (await this.#recoverFromStore()) return;
    } catch (error) {
      this.#reportFileError("Could not check for autosaved work", error);
    }
    this.newDocument();
  }

  /**
   * Offer the newest autosaved-but-never-saved work, and restore it if taken.
   *
   * `false` — sending boot on to a fresh document — for every way there is
   * nothing to do: no store, no candidate (§5: a document whose newest
   * revision is its explicit save has nothing to recover), another tab
   * holding the document's lock, a declined prompt, or bytes that no longer
   * load. Declining discards the candidate's autosaves, so the question is
   * asked once rather than on every boot forever; the last explicit save
   * stays, mirroring the file the user holds.
   */
  async #recoverFromStore(): Promise<boolean> {
    const store = this.#store;
    if (store === null) return false;
    const revisions = await store.list();
    const candidate = findRecovery(revisions);
    if (candidate === null) return false;

    // Before the prompt, not after: if another tab is already autosaving this
    // document, the work is alive over there and this tab has nothing to
    // recover — asking would offer a stale copy of an open document.
    const lock = await acquireDocumentLock(candidate.documentId);
    if (lock.state === "busy") return false;

    const accepted = await new Promise<boolean>((resolve) => {
      this.#recoveryDecision = resolve;
      this.recovery = {
        name: candidate.name || DEFAULT_FILE_NAME,
        savedAt: candidate.savedAt,
      };
    });
    this.recovery = null;
    this.#recoveryDecision = null;

    if (!accepted) {
      if (lock.state === "held") lock.release();
      await this.#discardAutosaves(store, candidate.documentId, revisions);
      return false;
    }

    try {
      const bytes = await store.read(candidate.documentId, candidate.revision);
      // Restored bytes carry no writable handle; the next Save asks where to
      // put them. `#adopt` re-reads everything else from the core.
      this.#files.forget();
      // **Modified, and this is the row's whole point** (`F3b`). The offer only
      // exists because these bytes are newer than the last explicit save
      // (`findRecovery`'s rule), so the work is in browser storage — which is
      // evictable — and in no file the user holds. Opening it clean armed
      // nothing: no dirty dot, a quiet `beforeunload`, and one crash later the
      // work was gone with nothing having asked for a save.
      this.#adopt({ name: candidate.name || DEFAULT_FILE_NAME, bytes }, Adopt.Modified);
    } catch (error) {
      this.#reportFileError("Could not restore the autosaved document", error);
      if (lock.state === "held") lock.release();
      return false;
    }

    // The same continuation every other door now performs (`F3c`), which is
    // why it is `persistence.ts`'s function rather than this one's loop.
    this.#rekeyStorage(
      candidate.documentId,
      newestRevision(revisions, candidate.documentId) + 1,
      lock,
    );
    return true;
  }

  /** Answer the recovery prompt. A no-op outside the moment it is shown. */
  respondToRecovery(accept: boolean): void {
    this.#recoveryDecision?.(accept);
  }

  // -------------------------------------------------------------------------
  // The lineage browser (`F8`): list, view read-only, restore as a new
  // revision. See the fields above for the two rules everything here keeps:
  // the chain is a mirror of the store, and a viewing copy never writes.
  // -------------------------------------------------------------------------

  /**
   * Re-read the open document's lineage from the store.
   *
   * Called after every write (the chain gained a node), after every identity
   * change (`#rekeyStorage`, where a missing read would leave the *previous*
   * document's chain on screen), and from the File menu's own open. The store
   * is the source for the same reason the object panel re-reads the document
   * rather than tracking creation calls: retention and another tab can both
   * change the answer, and nothing they do reaches this layer.
   */
  refreshLineage(): void {
    const store = this.#store;
    const documentId = this.#storageId;
    if (store === null || documentId === null) {
      this.lineage = null;
      return;
    }
    // Awaited without blocking: the menu reads the last mirror while a new
    // one is in flight, exactly as it did before the click that opened it.
    void store.list().then(
      (revisions) => {
        // The identity may have moved on while the store was listing; a chain
        // for a lineage this tab has left is dropped, not shown.
        if (this.#storageId !== documentId) return;
        this.lineage = lineageChain(revisions, documentId);
      },
      (error: unknown) => {
        console.warn("Aurora: could not read the stored lineage", error);
        this.lineage = null;
      },
    );
  }

  /**
   * Open one stored revision to look at, read-only (`F8`).
   *
   * The bytes come through the same `#adopt` every byte source uses, adopted
   * **clean** — they are a file that exists, in the store — and the whole of
   * what makes the copy safe is `viewingRevision`: while it is set, every
   * mutating door is closed, so there is nothing to make dirty and nothing
   * to write. The viewing copy sits **outside** the store's lineage: the
   * lineage key stays live (this is a look at the live document's own
   * history, so `#viewingSaved` is left `null`), and writing is off because
   * the mutating doors check `viewingRevision` before they check
   * `#storeWritable`. A mid-view second pick replaces the first.
   */
  async openRevision(revision: number): Promise<void> {
    await this.#whileBusy("Could not open the revision", async () => {
      const store = this.#store;
      const documentId = this.#storageId;
      if (store === null || documentId === null) return;
      const bytes = await store.read(documentId, revision);
      // The lineage may have moved on under the await — another document
      // opened on a second click, a restore accepted in another tab — and
      // adopting these bytes now would label them with a lineage they are
      // not from.
      if (this.#storageId !== documentId) return;
      // The dirty flag and the close prompt stand down for a viewing copy:
      // there is nothing here the user can lose, so `Adopt.Saved` is the
      // honest answer rather than the recovered-autosave one.
      this.#adopt({ name: this.fileName, bytes }, Adopt.Saved);
      this.viewingRevision = revision;
      this.refreshLineage();
    });
  }

  /** Leave the viewing copy and return to the live document head (`F8`). */
  async closeRevision(): Promise<void> {
    if (this.viewingRevision === null) return;
    await this.#whileBusy("Could not return to the current document", async () => {
      const store = this.#store;
      const documentId = this.#storageId;
      if (store === null || documentId === null) return;
      // The head is the newest revision of the lineage — re-listed rather
      // than remembered, because the live document may have been autosaved
      // forward while the user was looking at its past. If it is gone the
      // copy stays open and says why, rather than closing onto nothing.
      const revisions = await store.list();
      const head = newestRevision(revisions, documentId);
      if (head === 0) {
        this.#reportFileError(
          "Could not return to the current document",
          new Error("its lineage is no longer in browser storage"),
        );
        return;
      }
      const bytes = await store.read(documentId, head);
      if (this.#storageId !== documentId) return;
      this.viewingRevision = null;
      this.#adopt({ name: this.fileName, bytes }, Adopt.Saved);
      this.refreshLineage();
    });
  }

  /**
   * Make a viewed revision the live document, as a **new** revision on top
   * of the lineage — never an overwrite (`F8`).
   *
   * The restore is the viewing copy promoted: storage is re-pointed at the
   * lineage with its counter continuing where the live head left off, the
   * document is adopted **modified** (it is not the last explicit save — it
   * differs from it by exactly the work the user is restoring over), and the
   * next autosave or explicit save writes it as the new head. History is
   * appended, so a restore is itself recoverable from the chain — which is
   * why there is no overwrite door to offer.
   */
  async restoreRevision(revision: number): Promise<void> {
    await this.#whileBusy("Could not restore the revision", async () => {
      const store = this.#store;
      const documentId = this.#storageId;
      if (store === null || documentId === null) return;
      const bytes = await store.read(documentId, revision);
      const revisions = await store.list();
      const next = newestRevision(revisions, documentId) + 1;
      if (this.#storageId !== documentId) return;
      this.viewingRevision = null;
      // Modified, for `#recoverFromStore`'s own reason (`F3b`): what is now
      // on screen is not the user's last saved file, and the dirty dot is
      // what says so. The next save gives it a baseline.
      this.#adopt({ name: this.fileName, bytes }, Adopt.Modified);
      this.#rekeyStorage(documentId, next);
      this.refreshLineage();
    });
  }

  /** Drop a declined candidate's autosaves, keeping its last explicit save. */
  async #discardAutosaves(
    store: DocumentStore,
    documentId: string,
    revisions: readonly RevisionInfo[],
  ): Promise<void> {
    const doomed = revisions.filter(
      (info) => info.documentId === documentId && info.kind === "autosave",
    );
    for (const info of doomed) {
      try {
        await store.remove(documentId, info.revision);
      } catch (error) {
        console.warn("Aurora: could not discard an autosave revision", error);
      }
    }
  }

  /**
   * Whether an encoded autosave is still on its way to storage.
   *
   * `beforeunload` reads this beside `modified`. Since `F3a` the encode leaves
   * `modified` true, so this no longer *has* to be consulted to keep the prompt
   * honest — it stays because it is the more precise statement of the window:
   * these bytes are work that exists in this tab and nowhere else.
   */
  get autosavePending(): boolean {
    return this.#pendingAutosave !== null;
  }

  /**
   * Encode and store an autosave revision now, if there is anything to store.
   *
   * The three P8 triggers all land here: the scheduler's 30 s idle and 2 min
   * ceiling timers, and the shell's blur/`visibilitychange`. The skip-write is
   * the `#dirtySinceAutosave` check — see the field block above for why the
   * dirty flag stopped being able to answer that since `F3a` — so callers fire
   * it freely.
   *
   * **`snapshotDocument`, not `saveDocument`**: the same bytes, without
   * becoming the save the user has not made.
   *
   * Skipped entirely while a file operation is in flight (`fileBusy`): a save
   * picker blurs the window, and an autosave sneaking between its
   * destination-resolve and its encode would race the explicit save's own
   * bytes. `#whileBusy` re-arms the scheduler when the operation ends.
   */
  async autosaveNow(): Promise<void> {
    if (!this.ready || this.fileBusy || this.recovery !== null) return;
    // A viewing copy never autosaves (`F8`): its bytes are an old revision
    // already in the store, and writing them under a new number would fork
    // the chain with work nobody did. `#storageId` is `null` for the
    // duration, so `#storeWritable` below says no too — this is the readable
    // half of the same guard.
    if (this.viewingRevision !== null) return;
    if (this.#autosaveBusy || !this.#storeWritable()) return;
    this.#autosaveBusy = true;
    try {
      if (this.#dirtySinceAutosave) {
        let bytes: Uint8Array;
        try {
          bytes = this.#aurora?.snapshotDocument(Date.now()) ?? new Uint8Array();
        } catch (error) {
          // A document the format cannot hold yet. Surfaced, not swallowed:
          // the user should know autosave is not protecting this drawing.
          // `#dirtySinceAutosave` stays up, so the next edit's timer tries
          // again; nothing re-arms on a refusal alone, which would report the
          // same sentence every 30 s at a user who cannot act on it.
          this.#reportFileError("Could not autosave", error);
          return;
        }
        if (bytes.length === 0) return;
        // The model as it now stands is captured. The dirty flag is
        // deliberately untouched: it answers about the user's file.
        this.#dirtySinceAutosave = false;
        this.#scheduler.noteSettled();
        this.#pendingAutosave = {
          // An unflushed predecessor never reached storage, so its number is
          // still free — reusing it keeps "newest revision" meaning newest.
          revision: this.#pendingAutosave?.revision ?? this.#nextRevision++,
          bytes: copyOf(bytes),
          name: this.fileName,
        };
      }
      await this.#flushAutosave();
    } finally {
      this.#autosaveBusy = false;
    }
  }

  /**
   * Push the pending autosave into the store, keeping it on any failure.
   *
   * Failures stay in the console rather than `fileError`: a background write
   * that will be retried on the next trigger is not something the user can
   * act on, where `autosaveNow`'s encode refusal is.
   */
  async #flushAutosave(): Promise<void> {
    const pending = this.#pendingAutosave;
    const store = this.#store;
    const documentId = this.#storageId;
    if (pending === null || store === null || documentId === null) return;
    try {
      await evictForQuota(store, documentId, pending.bytes.byteLength);
      await store.write(
        { documentId, revision: pending.revision, kind: "autosave", name: pending.name },
        pending.bytes,
      );
    } catch (error) {
      console.warn("Aurora: autosave could not be written; kept to retry", error);
      return;
    }
    this.#pendingAutosave = null;
    try {
      await pruneRevisions(store, documentId);
    } catch (error) {
      console.warn("Aurora: could not prune old autosave revisions", error);
    }
    // The chain gained a node (and retention may have dropped some): the
    // menu's mirror follows the store, here as after every write (`F8`).
    this.refreshLineage();
  }

  /** Retain an explicit save's bytes in the store (P8). Never user-visible. */
  async #storeSavedCopy(bytes: DocumentBytes): Promise<void> {
    const store = this.#store;
    const documentId = this.#storageId;
    if (store === null || documentId === null || !this.#storeWritable()) return;
    // Whatever autosave was still unflushed is strictly older than this save
    // and can never be offered for recovery again; the save supersedes it.
    this.#pendingAutosave = null;
    const stamp = {
      documentId,
      revision: this.#nextRevision++,
      kind: "save" as const,
      name: this.fileName,
    };
    try {
      await evictForQuota(store, documentId, bytes.byteLength);
      await store.write(stamp, bytes);
      await pruneRevisions(store, documentId);
    } catch (error) {
      console.warn("Aurora: could not keep a copy of the save in browser storage", error);
    }
    this.refreshLineage();
  }

  /**
   * Whether this tab may write `#storageId`'s lineage.
   *
   * `busy` is another tab holding the document — never write. A `null` lock
   * is one still in flight, which only lasts moments; declining to write
   * during them is cheaper than writing before the answer arrives.
   * `unsupported` writes unguarded, stated in `DocumentLock`'s own terms.
   */
  #storeWritable(): boolean {
    return (
      this.#store !== null &&
      this.#storageId !== null &&
      this.#lock !== null &&
      this.#lock.state !== "busy"
    );
  }

  /**
   * Every revision the store holds, or `null` when this tab cannot know
   * (`F3c`).
   *
   * The two `null`s are one answer on purpose — "no index to reason from" —
   * and both send `#rekeyToOpenDocument` to a surrogate rather than to
   * revision 1 of a real lineage. A store that is absent holds nothing, so
   * keying the document properly would be harmless; a store whose index this
   * tab failed to read may hold ten revisions of exactly this document, and
   * the difference between those two cases is invisible from here.
   */
  async #storedRevisions(): Promise<readonly RevisionInfo[] | null> {
    const store = this.#store;
    if (store === null) return null;
    try {
      return await store.list();
    } catch (error) {
      console.warn("Aurora: could not read the stored revisions", error);
      return null;
    }
  }

  /**
   * The open document's own id as a storage key, or `null` when there is no
   * document to ask about (`F3c`).
   *
   * Sixteen bytes cross and the hex is made here, which is the whole of the
   * chrome's involvement with the identity: `documentId()` is the boundary's
   * answer about the document it has open, and nothing in TypeScript reads a
   * byte of the file to get it.
   */
  #openDocumentKey(): string | null {
    const id = this.#aurora?.documentId();
    return id === undefined ? null : hexId(id);
  }

  /**
   * Point storage at the document that is now open, continuing whatever
   * lineage the store already holds for it (`F3c`).
   *
   * **Call it straight after `#adopt`, with revisions listed before it.** The
   * revision must continue the lineage rather than restart: an opened
   * document keys by its own id now, so the store may already hold revisions
   * 1..n of it from an earlier session — writing 1 again would overwrite a
   * stored revision, and `findRecovery` would rank this session's work below
   * that older explicit save and never offer it back.
   *
   * The surrogate is the honest answer where there is nothing to key by, and
   * costs exactly what it cost before this row: one orphan lineage, never a
   * collision. See `mintStorageId`.
   */
  #rekeyToOpenDocument(revisions: readonly RevisionInfo[] | null): void {
    const documentId = this.#openDocumentKey();
    if (documentId === null || revisions === null) {
      this.#rekeyStorage(mintStorageId(), 1);
      return;
    }
    this.#rekeyStorage(documentId, newestRevision(revisions, documentId) + 1);
  }

  /**
   * The open document changed identity: point storage at the new lineage.
   *
   * Drops any unflushed autosave — it captured the document being left, which
   * was either saved or discarded on the user's own say-so to get here — and
   * swaps the single-writer lock. `lock` is passed when the caller already
   * holds one (recovery); otherwise one is acquired in the background, and
   * `#storeWritable` declines to write until it lands.
   */
  #rekeyStorage(documentId: string, nextRevision: number, lock?: DocumentLock): void {
    this.#storageId = documentId;
    this.#nextRevision = nextRevision;
    this.#pendingAutosave = null;
    // A re-key is an identity change, so any viewing copy is over: the copy
    // belonged to the lineage being left, and holding its flag into the new
    // one would lock the new document's own Save button (`F8`).
    this.viewingRevision = null;
    const previous = this.#lock;
    if (previous !== null && previous.state === "held") previous.release();
    this.#lock = lock ?? null;
    if (lock === undefined) void this.#acquireLock(documentId);
    // The chain is the new lineage's, and a missed read would leave the old
    // one's on screen beside it.
    this.refreshLineage();
  }

  async #acquireLock(documentId: string): Promise<void> {
    const lock = await acquireDocumentLock(documentId);
    // The document may have changed again while the request was in flight;
    // a lock for a lineage this tab has already left is released, not kept.
    if (this.#storageId !== documentId) {
      if (lock.state === "held") lock.release();
      return;
    }
    this.#lock = lock;
  }

  /**
   * Ask before throwing away unsaved work. `true` to go ahead.
   *
   * Two answers, not §5's three: discarding and cancelling are a `confirm`,
   * while "save first" needs a dialog with three buttons and this repo has
   * written no dialog component (`components/ui/` holds eight, none of them a
   * dialog). **Not** a package problem, whatever this comment said before
   * `F5b`: `bits-ui` is a pinned devDependency and its installed tree carries
   * the primitive, so D22 is not what is in the way — nobody has written the
   * wrapper. The user can still save first; this only stops them doing it by
   * accident.
   */
  #discardUnsavedWork(action: string): boolean {
    if (!this.modified) return true;
    // A viewing copy has nothing to lose (`F8`): it is already in the store,
    // so leaving it for another document asks no question. `modified` is
    // false for one anyway; this is the readable half of the same answer.
    if (this.viewingRevision !== null) return true;
    return globalThis.confirm(`${action} and discard unsaved changes?`);
  }

  /**
   * Run a file operation, reporting a refusal instead of throwing it.
   *
   * Both halves refuse while the recovery prompt is open: the overlay blocks
   * the pointer, but keyboard focus can still reach a File button, and a
   * document adopted *under* the prompt would be silently replaced the moment
   * the pending answer arrives. The prompt's own path runs only after the
   * answer clears `recovery`, so it is never caught by its own guard.
   */
  #tryFileOperation(what: string, run: () => void): void {
    if (this.recovery !== null) return;
    try {
      this.fileError = null;
      this.fileNotice = null;
      run();
    } catch (error) {
      this.#reportFileError(what, error);
    }
  }

  /** The async half of `#tryFileOperation`, with the buttons disabled meanwhile. */
  async #whileBusy(what: string, run: () => Promise<void>): Promise<void> {
    if (this.fileBusy || this.recovery !== null) return;
    this.fileBusy = true;
    try {
      this.fileError = null;
      this.fileNotice = null;
      await run();
    } catch (error) {
      this.#reportFileError(what, error);
    } finally {
      this.fileBusy = false;
      // An autosave trigger that fired during the operation was skipped
      // (`autosaveNow` declines while busy); re-arm so that dirt is not left
      // waiting for an edit that may never come. Since `F3a` this asks whether
      // anything is *unencoded* rather than whether the document is dirty: a
      // document autosaved a second ago is dirty until the user saves it, and
      // re-arming on that alone would re-encode after every file operation.
      if (this.#dirtySinceAutosave) this.#scheduler.noteChange();
    }
  }

  /**
   * Show why a file operation failed.
   *
   * The core throws an `Error` whose message is written for a reader — "this
   * file was written by a newer Aurora" and "this file is damaged" are
   * different sentences — so it is shown as it stands rather than replaced with
   * a generic one. The console gets the original, stack and all.
   */
  #reportFileError(what: string, error: unknown): void {
    const detail = error instanceof Error ? error.message : String(error);
    this.fileError = `${what}: ${detail}`;
    console.error(`Aurora: ${what}`, error);
  }

  /**
   * Re-read what a change to the model can alter: the object list and the
   * dirty flag.
   *
   * Deliberately **not** the prompt. Every caller has just been handed one as a
   * return value, and a refusal — "nothing to undo" — lives in it; re-reading
   * would replace that with the session's idle state and the message would
   * never be seen.
   */
  #afterModelChange(): void {
    // Unit before objects: the extent strings bake the unit in, so a `Units`
    // command (or an undo of one) must re-read the unit first or the list
    // formats one refresh behind. The level list is formatted the same way and
    // is refreshed here for the same reason it is refreshed at all — `Level`,
    // an undo and a load each change it, and none of them tells the panel.
    this.refreshDisplayUnit();
    this.refreshObjects();
    this.refreshLevels();
    // The section list rides the same paths (TOOL-209): `Section Name=`
    // stores one, an undo withdraws it, a load replaces the whole list, and
    // none of them tells the panel — until this read the cut was visible
    // nowhere short of a DXF export.
    this.refreshSections();
    // The schedule rides the same paths (TOOL-156): a draw, a stretch, an
    // opening cut, a parameter edit, an undo and a load each change what the
    // solids measure, and measured-on-read means the only refresh is a full
    // re-pull — there is no stored quantity to adjust. Pulled after the unit,
    // for `objects`'s reason: the panel formats against the display unit at
    // render, so a `Units` command's own refresh reads the new unit.
    this.refreshSchedule();
    // The construction plane rides these paths too, and by two routes rather
    // than one: the `CPlane` command and its viewport picks move the active
    // plane, while `Level`, an undo and a load change which frames the document
    // can name — and a renamed or deleted level changes what the *active* one is
    // called without moving it (`5.4`).
    this.refreshCPlanes();
    // The selection rides every one of these paths too: a click selects, a
    // typed command can select (`SelAll`) or delete the selected object, undo
    // can drop one, a load replaces it, and a finished drag re-seats it onto
    // a new handle (`4.3`). One re-read here keeps the panel highlight honest
    // on all of them (`2.6`).
    this.refreshSelection();
    this.modified = this.#aurora?.isModified() ?? false;
    // The autosave clock reads the same answer (P8's triggers are edits, not
    // keystrokes): each dirty read restarts the idle timer, the first arms
    // the ceiling, and a clean read — a save, an undo back to saved — stands
    // both down and leaves nothing to encode.
    //
    // `#dirtySinceAutosave` is raised here and nowhere else, which is what
    // keeps it honest: any path that changes the model comes through this
    // function to refresh the panel, so none of them has to remember a flag
    // (`saved`'s own argument in `wasm_api.rs`, one layer up).
    this.#dirtySinceAutosave = this.modified;
    if (this.modified) this.#scheduler.noteChange();
    else this.#scheduler.noteSettled();
  }

  /** Re-read everything about the document that the chrome displays. */
  #afterDocumentChange(): void {
    this.#afterModelChange();
    // The projection rides in the saved camera, so a load can change it under
    // the toolbar's toggle. Read back rather than assumed, like every other
    // core-owned setting here.
    this.projection = this.#aurora?.projection() ?? Projection.Perspective;
    // The header rides every one of these paths too (`F8`): a save advances
    // it, a load replaces it, and the lineage banner reads it — so it is a
    // mirror re-read here, not a value each caller sets.
    this.head = this.#aurora?.documentHead();
    // And the georeference with it (`TOOL-210`): `SiteLocation` sets or clears
    // one and a load replaces it, so the DXF dialog's site-coordinates answer
    // re-reads it on the same paths rather than holding a guess.
    this.georeferenced = this.#aurora?.hasGeoreference() ?? false;
    this.refreshPrompt();
  }

  /**
   * Re-read the object list from the core.
   *
   * **The document is the source, not the calls that built it.** The list used
   * to be appended to by the three creation exports `2.13` has since retired,
   * which made it
   * blind to every other way a solid can appear: a `Box` typed into the command
   * line drew a wall the panel did not list, `objectCount()` disagreed with
   * `objects.length`, and the Clear button stayed disabled beside a viewport
   * with geometry in it (`3.7` measured exactly that and left it here). Undo,
   * redo and opening a file are three more ways, and all of them fall out of
   * asking the core instead.
   */
  refreshObjects(): void {
    const summaries: ObjectSummary[] = this.#aurora?.listObjects() ?? [];
    // A load or a Clear changes whether terrain exists, which is one of the
    // surface-snap note's three conditions (`TOOL-333`) — and this re-read is
    // the one place that change is observed.
    this.hasSite = summaries.some((summary) => summary.label === "IfcSite");
    this.objects = summaries.map((summary) => ({
      id: summary.id,
      kind: capitalize(summary.label),
      detail: extentText(summary.extent, this.displayUnit, this.displayUnitScale),
      // Not capitalized, unlike `kind`: this one goes back into an edit field,
      // and a capital the user did not type is the chrome quietly rewriting
      // the model's own words. `capitalize` is presentation, and this is the
      // value. Spelled `name` on this side and `elementName` across the
      // boundary — the same one-place meeting of two spellings `refreshLevels`
      // makes for `label`, and the core's own doc says why it is the longer
      // word over there.
      name: summary.elementName,
      visible: summary.visible,
      // The bytes as they are, not a CSS string: the swatch needs both a
      // colour to paint and a value to hand back, and deriving the first from
      // the second is one line where parsing the second out of the first is a
      // hex reader nobody should own (`2.11`).
      color: summary.color,
    }));
  }

  /**
   * Re-read the level list from the core (`1.8`).
   *
   * The document is the source, for `refreshObjects`'s reason: a level arrives
   * by the typed `Level` command, by an undo that brought one back, or in a
   * loaded file, and a list appended to at creation time would be blind to two
   * of the three.
   */
  refreshLevels(): void {
    const summaries: LevelSummary[] = this.#aurora?.listLevels() ?? [];
    this.levels = summaries.map((summary) => ({
      // `label` is the boundary's word for "what the model calls this"; the
      // panel's word for a level is its name, and the level's name is what it
      // is (`LevelSummary` says why the field is spelled the other way).
      name: summary.label,
      elevation: summary.elevation,
      detail: lengthText(summary.elevation, this.displayUnit, this.displayUnitScale),
    }));
  }

  /**
   * Re-read the section list from the core (TOOL-209).
   *
   * The document is the source, for `refreshObjects`'s reason: a section
   * arrives by the typed `Section` command, by an undo that brought one
   * back, or in a loaded file, and a list appended to at creation time would
   * be blind to two of the three. The order is the core's (insertion order,
   * the order the DXF export draws them), so nothing here sorts.
   */
  refreshSections(): void {
    const summaries: SectionSummary[] = this.#aurora?.listSections() ?? [];
    this.sections = summaries.map((summary) => ({
      // `label` is the boundary's word for "what the model calls this"; the
      // panel's word for a section is its name — the same one-place meeting
      // of two spellings `refreshLevels` makes.
      name: summary.label,
      origin: [summary.origin[0], summary.origin[1], summary.origin[2]],
      frame: [0, 1, 2].map((axis) => [
        summary.frame[axis * 3],
        summary.frame[axis * 3 + 1],
        summary.frame[axis * 3 + 2],
      ]),
    }));
  }

  /**
   * Re-read the schedule from the core (TOOL-156).
   *
   * The solid is the source, measured on read — the one pull that cannot go
   * stale, because the core stores no quantity to drift from its geometry.
   * Straight copy, for `refreshCPlanes`'s reason: the rows carry their own
   * class word, level name and raw magnitudes, so nothing here decides what a
   * group is or converts a unit (invariant 6 — presentation formats at
   * render, where `displayUnit` is in hand).
   */
  refreshSchedule(): void {
    this.schedule = this.#aurora?.documentQuantities() ?? [];
  }

  /**
   * Re-read the construction plane — which one is active, and which ones the
   * document can name (`5.4`).
   *
   * One method for both, because they are one answer: the core resolves the
   * active frame against the same list it returns, so reading them apart is how
   * a readout comes to name a plane no row of the dropdown is ticked for. Kept
   * as a straight copy of what the boundary hands over — the rows carry a
   * `kind`, so nothing here has to decide what a frame is (invariant 6).
   *
   * Called from `#afterModelChange` and from `attach`, and the two are not the
   * same case: the list is document state, so it moves with every model change,
   * while the *active* plane is session state that no document change need touch
   * — `refreshPointerSettings`'s case, and the reason the mount-time read exists
   * at all. Between `status = "ready"` and the first document opening, a
   * recovery prompt can hold the boot for as long as the user leaves it up.
   */
  refreshCPlanes(): void {
    this.cplane = this.#aurora?.activeCPlane();
    this.cplanes = this.#aurora?.listCPlanes() ?? [];
  }

  /**
   * Re-read what is selected from the core: the anchor, the membership and the
   * count.
   *
   * The one write to all three, so the mirrors can only ever hold what the core
   * last answered — see the fields' declarations for why a cached copy is wrong
   * the moment a drag ends. One pull rather than three call sites for the same
   * reason `2.12` put the count here: three reads taken together cannot
   * disagree about whether anything is selected, and three taken apart can.
   */
  refreshSelection(): void {
    this.selection = this.#aurora?.selection();
    this.selectedObjects = this.#aurora?.selectedObjects() ?? [];
    this.selectionCount = this.#aurora?.selectionCount() ?? 0;
  }

  /** Re-read the display-unit mirrors. See their declaration for the rules. */
  refreshDisplayUnit(): void {
    this.displayUnit = this.#aurora?.displayUnit() ?? "m";
    this.displayUnitScale = this.#aurora?.displayUnitScale() ?? 1;
  }

}

function fmt(value: number): string {
  return Number.isInteger(value) ? String(value) : value.toFixed(2);
}

/**
 * A bounding-box size as the panel shows it.
 *
 * The numbers are the model's and the formatting is the chrome's, which is why
 * the core hands over three f64s and not a string: how many decimals, and in
 * what unit, changes with the document's display unit and is presentation —
 * since `1.6` the unit really does arrive as a parameter rather than as a
 * hardcoded ` m`. `scale` is metres per display unit, so the division reads a
 * stored metre value out in the document's unit; extents are three *lengths*,
 * which is what keeps a linear factor honest here.
 * All-zero means the solid had no finite bounds, and a size of nothing is
 * better said with nothing.
 */
function extentText(extent: Float64Array, unit: string, scale: number): string {
  const [x = 0, y = 0, z = 0] = extent;
  if (x === 0 && y === 0 && z === 0) return "";
  return `${fmt(x / scale)} x ${fmt(y / scale)} x ${fmt(z / scale)} ${unit}`;
}

/**
 * One stored length as the panel shows it: a level's elevation (`1.8`).
 *
 * The core hands over metres and the chrome converts, for `extentText`'s
 * reason — the unit is a display fact, and dividing by `scale` here is the one
 * piece of unit arithmetic this layer may do. Negative elevations are ordinary
 * (a basement sits below the origin) and `-0` prints as `0`, which is what
 * `String(-0)` already gives.
 */
export function lengthText(metres: number, unit: string, scale: number): string {
  return `${fmt(metres / scale)} ${unit}`;
}

/**
 * One readout number as the status bar shows it: up to three decimals, trailing
 * zeros trimmed.
 *
 * Finer than `fmt`, and a second function rather than a change to it: two
 * decimals summarise an extent in a panel, where a centimetre either way is
 * nothing, while this confirms the point a user is about to pick — at metres a
 * third decimal is a millimetre, which is the resolution a snapped endpoint
 * deserves and the one `wasm_api/commands.rs#fn format_length` already chose for
 * a prompt. The trim keeps the common case (`0`, `3.5`) short.
 *
 * A value that rounds to nothing from below prints `0` rather than `-0`: the
 * sign is real and the magnitude is not, and a status bar is the wrong place to
 * learn that.
 */
function readoutNumber(value: number): string {
  const text = value.toFixed(3).replace(/0+$/, "").replace(/\.$/, "");
  return text === "-0" ? "0" : text;
}

/**
 * The core's readout as the status bar renders it (`1.9`), or `null` when there
 * was nothing to resolve.
 *
 * **No arithmetic here, and that is the rule this function exists to keep**: the
 * values arrive already in the document's display unit, so unlike `extentText`
 * and `lengthText` below nothing is divided by a scale. Doing it in the core is
 * what makes the number on screen the number the command line would read back
 * (`1.7`) — one conversion, one place — and doing it twice is how a readout
 * comes to disagree with the keyboard under a millimetre document.
 *
 * The coordinates are comma-separated in the order and frame typed input takes,
 * so the bar reads like the line the user would otherwise have typed.
 */
function readoutText(raw: PointerReadout | undefined): Readout | null {
  if (raw === undefined) return null;
  const [x = 0, y = 0, z = 0] = raw.position;
  // The survey triple arrives in the CRS's own length unit, not the display
  // unit, so it gets no unit suffix — the CRS name labels it instead. Checked
  // as `null` for `distance`'s reason below: a coordinate of exactly 0 is a
  // real answer, and the georeference being absent is what `null` says.
  const site =
    raw.site === null || raw.siteCrs === null
      ? null
      : {
          eastings: readoutNumber(raw.site[0] ?? 0),
          northings: readoutNumber(raw.site[1] ?? 0),
          height: readoutNumber(raw.site[2] ?? 0),
          crs: raw.siteCrs,
        };
  return {
    position: `${readoutNumber(x)}, ${readoutNumber(y)}, ${readoutNumber(z)} ${raw.unit}`,
    // `null`, not zero, and checked as `null` rather than as falsy: a distance
    // of exactly 0 is a real measurement — the pointer back on the base point —
    // and `0 m` is what a user watching for it needs to see.
    distance: raw.distance === null ? null : `${readoutNumber(raw.distance)} ${raw.unit}`,
    angle: raw.angle === null ? null : `${readoutNumber(raw.angle)}°`,
    site,
  };
}

/**
 * A model label as a heading reads it.
 *
 * Presentation only, and the whole of it: the words come from the document —
 * an element's name, its IFC class, or a primitive's label — and this changes
 * no more than the first letter.
 */
function capitalize(label: string): string {
  return label.charAt(0).toUpperCase() + label.slice(1);
}

export const aurora = new AuroraState();
export { CPlaneKind, Projection, PromptMode, SnapKind, StandardView };
export type { CPlaneSummary };
