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

export type Status = "idle" | "initializing" | "ready" | "unsupported" | "error";

/** A scene object as far as the UI is concerned. */
export interface ObjectEntry {
  id: number;
  kind: string;
  detail: string;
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

export class AuroraState {
  status = $state<Status>("idle");
  errorMessage = $state<string | null>(null);
  projection = $state<Projection>(Projection.Perspective);
  objects = $state<ObjectEntry[]>([]);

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
    const seeded = Array.from(this.#aurora?.seed() ?? []);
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

  #record(id: number | undefined, kind: string, detail: string): void {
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
export { Projection, StandardView };
