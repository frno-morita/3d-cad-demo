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
import { PromptKey, PromptMode, SnapKind } from "../../../pkg/aurora.js";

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
];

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
      this.refreshPointerSettings();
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
  }

  /** Redo the last undone command. The counterpart of `undo`, refusals and all. */
  redo(): void {
    this.prompt = readPrompt(this.#aurora?.redo());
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
   * rubber band and snap marker itself on its next frame. Nothing comes back,
   * and nothing needs to: the preview is drawn in Rust, so this crosses the
   * boundary once per pointer event rather than once per frame (invariant 6).
   *
   * Cheap when idle — the core skips the whole query unless a command is
   * actually asking for a point.
   */
  pointerMove(xDevicePx: number, yDevicePx: number): void {
    this.#aurora?.pointerMove(xDevicePx, yDevicePx);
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
   */
  pointerClick(xDevicePx: number, yDevicePx: number): void {
    this.prompt = readPrompt(this.#aurora?.pointerClick(xDevicePx, yDevicePx));
  }

  /**
   * Forget where the pointer was: it left the canvas, or a camera drag started.
   *
   * Without it the last rubber band stays on screen anchored to a cursor that
   * is no longer there, and swings around the model while orbiting as though it
   * were geometry.
   */
  clearPointer(): void {
    this.#aurora?.clearPointer();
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
export { Projection, PromptMode, SnapKind, StandardView };
