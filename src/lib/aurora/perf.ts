// The `/perf` page's bridge to the core (TOOL-134).
//
// Separate from `bridge.ts`, which is the app shell's door: the probe page
// needs its own renderer on its own canvas, and pulling in the app shell's
// state store would couple a measurement harness to autosave, recovery and
// document locking it has no use for. Everything here reuses the same
// generated package; only the wiring is the page's own.

import { ensureWasm, isWebGPUSupported } from "./bridge";
import type { Aurora, PerfSnapshot, UploadProbeResult } from "../../../pkg/aurora.js";

export { ensureWasm, isWebGPUSupported };
export type { Aurora, PerfSnapshot, UploadProbeResult };

/** One wall-clock span, milliseconds. */
export interface TimedResult {
  readonly ms: number;
}

/** Time `run` once, in milliseconds of wall clock. */
export async function timed(run: () => Promise<void> | void): Promise<TimedResult> {
  const start = performance.now();
  await run();
  return { ms: performance.now() - start };
}
