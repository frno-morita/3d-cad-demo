// Typed loader for the generated WASM core.
//
// `wasm-pack --target web` emits an ES module with a default `init()` that
// fetches and instantiates the `.wasm`, plus our exported `create()` entry
// point. This module guarantees initialization happens exactly once.

import init, {
  create,
  Projection,
  StandardView,
  type Aurora,
} from "../../../pkg/aurora.js";

let initialized: Promise<void> | null = null;

/** Instantiate the WASM module once; later calls reuse the same promise. */
export function ensureWasm(): Promise<void> {
  initialized ??= init().then(() => undefined);
  return initialized;
}

/**
 * Hand a canvas to the Rust/WebGPU core, which takes ownership of it and drives
 * its own render loop.
 */
export async function createRenderer(canvas: HTMLCanvasElement): Promise<Aurora> {
  await ensureWasm();
  return create(canvas);
}

/** Feature-detect WebGPU so the UI can explain itself instead of failing blankly. */
export function isWebGPUSupported(): boolean {
  return typeof navigator !== "undefined" && "gpu" in navigator;
}

export { Projection, StandardView };
export type { Aurora };
