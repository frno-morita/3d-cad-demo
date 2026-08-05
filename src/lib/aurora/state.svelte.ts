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
    const id = this.#aurora?.addExtrusion(new Float32Array(footprint), baseZ, height);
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

  /** A small starter scene so the viewport is not empty on first load. */
  private seedExampleScene(): void {
    // A concave L-shaped floor plan extruded into a mass, exercising the
    // ear-clipping triangulator.
    this.addExtrusion(
      [0, 0, 12, 0, 12, 5, 5, 5, 5, 11, 0, 11],
      0,
      3.2,
      "L-plan mass",
    );
    // A smaller block set back from it, and a column.
    this.addBox(-7, 3, 0, 5, 6, 6.5);
    this.addPrism(-7, -5, 0, 0.4, 16, 3.2);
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
