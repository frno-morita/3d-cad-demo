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
import type { ObjectHandle, PromptState } from "../../../pkg/aurora.js";
// `PromptKey` and `PromptMode` are `wasm-bindgen` enums, so unlike the two
// above they are needed as *values*: `PromptKey.Escape` is what `commandKey`
// takes. Imported from the same module for the same reason, and it costs
// nothing — `bridge` already imports it, and ES modules are instantiated once,
// so this adds a named binding rather than an edge. `bridge.ts` re-exports
// `Projection` and `StandardView` and would be the tidier door, but it is not
// this row's file.
import { PromptKey, PromptMode } from "../../../pkg/aurora.js";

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
 * How the starter scene's objects are named in the object list, in the order
 * `seed()` creates them.
 *
 * Names only. The geometry is `crate/src/geometry/seed.rs` and is not repeated
 * here in any form — a detail line reading "5 x 6 x 6.5 m" would be exactly the
 * second copy D44 removed, and would go on reading correctly after the scene
 * changed underneath it.
 */
const SEED_OBJECTS: ReadonlyArray<{ kind: string; detail: string }> = [
  { kind: "L-plan mass", detail: "Concave floor plan, extruded" },
  { kind: "Box", detail: "Block set back from the mass" },
  { kind: "Column", detail: "Regular prism" },
];

/** Used when the seed grows a shape before this list learns its name. */
const UNNAMED_SEED_OBJECT = { kind: "Object", detail: "Seed scene" } as const;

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

export class AuroraState {
  status = $state<Status>("idle");
  errorMessage = $state<string | null>(null);
  projection = $state<Projection>(Projection.Perspective);
  objects = $state<ObjectEntry[]>([]);
  /**
   * The command prompt, re-read after every input.
   *
   * **Pulled, never pushed.** Rust has no channel into JS (D1), so this is only
   * ever assigned from the return value of a call the chrome made — which is
   * why the three `command*` methods below all end the same way.
   */
  prompt = $state<Prompt>(idlePrompt());

  #aurora: Aurora | null = null;

  get ready(): boolean {
    return this.status === "ready" && this.#aurora !== null;
  }

  /** Initialize the renderer against `canvas`. Safe to call once per canvas. */
  async attach(canvas: HTMLCanvasElement): Promise<void> {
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
      this.seedExampleScene();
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

  zoom(amount: number): void {
    this.#aurora?.zoom(amount);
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

  /** Add a box; all dimensions in metres, base sitting at z. */
  addBox(x: number, y: number, z: number, width: number, depth: number, height: number): void {
    const id = this.#aurora?.addBox(x, y, z, width, depth, height);
    this.#record(id, "Box", `${fmt(width)} x ${fmt(depth)} x ${fmt(height)} m`);
  }

  /** Extrude an XY footprint (flat [x0,y0,x1,y1,...], metres) along +Z. */
  addExtrusion(footprint: number[], baseZ: number, height: number, label = "Extrusion"): void {
    const id = this.#aurora?.addExtrusion(new Float64Array(footprint), baseZ, height);
    this.#record(id, label, `${footprint.length / 2} pts, ${fmt(height)} m high`);
  }

  addPrism(
    x: number,
    y: number,
    z: number,
    radius: number,
    sides: number,
    height: number,
  ): void {
    const id = this.#aurora?.addPrism(x, y, z, radius, sides, height);
    this.#record(id, "Column", `r${fmt(radius)} x ${sides}, ${fmt(height)} m`);
  }

  clear(): void {
    this.#aurora?.clearObjects();
    this.objects = [];
  }

  /**
   * Submit one line of command input, exactly as typed.
   *
   * One submission is one input — the core's parser never splits on whitespace
   * — so `""` is Enter, which repeats the last command when idle and answers
   * the pending prompt's default keyword when one is running.
   */
  commandInput(text: string): void {
    this.prompt = readPrompt(this.#aurora?.commandInput(text));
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
   * Re-read the prompt without submitting anything.
   *
   * What the widget renders on mount. It is also the read for anything that
   * changes the prompt without input — a tool asking its next question, once
   * Phase 3's tool contract lands.
   */
  refreshPrompt(): void {
    this.prompt = readPrompt(this.#aurora?.commandState());
  }

  /**
   * A small starter scene so the viewport is not empty on first load.
   *
   * **The scene itself is Rust's** (D44): `seed()` builds it from
   * `crate/src/geometry/seed.rs`, which the Phase 0 gate reads too. This
   * function used to pass the footprint, box and prism numbers itself, and
   * `crate/tests/gate.rs` held a second copy of them because a host test cannot
   * reach TypeScript — so editing them here silently invalidated every "no
   * visible difference" number that gate asserts. There is one copy now, and it
   * is not this one.
   *
   * What crosses back is the new objects' ids, in the seed's order and never
   * with a gap, so `SEED_OBJECTS` can be paired with them positionally. Those
   * names are all that is left here, and deliberately: they are presentation,
   * they carry no dimension a change in Rust could falsify, and the object list
   * is a chrome concern.
   */
  private seedExampleScene(): void {
    const seeded = this.#aurora?.seed() ?? [];
    seeded.forEach((id, index) => {
      const named = SEED_OBJECTS[index] ?? UNNAMED_SEED_OBJECT;
      this.#record(id, named.kind, named.detail);
    });
    if (seeded.length < SEED_OBJECTS.length) {
      // `seed()` stops at the shape it could not build and logs the reason
      // there, so this is a kernel disagreement rather than input anyone can
      // fix. It is still surfaced: a starter scene that came up short would
      // otherwise look deliberate, and the shapes it does draw are all valid.
      this.errorMessage = "The starter scene is incomplete; see the console.";
    }
    this.zoomToFit();
  }

  /**
   * Add what the core just created to the object list, or report that it did
   * not create it.
   *
   * `undefined` means one thing since `2.1a`: the solid was refused. It used to
   * mean that *or* that a valid object's handle would not fit in a `number`,
   * which reached the user as "degenerate input" about a perfectly good shape.
   */
  #record(id: ObjectHandle | undefined, kind: string, detail: string): void {
    if (id === undefined) {
      this.errorMessage = `Could not create ${kind.toLowerCase()} (degenerate input)`;
      return;
    }
    this.objects = [...this.objects, { id, kind, detail }];
  }
}

function fmt(value: number): string {
  return Number.isInteger(value) ? String(value) : value.toFixed(2);
}

export const aurora = new AuroraState();
export { Projection, PromptMode, StandardView };
