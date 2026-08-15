<script lang="ts">
  // The browser-side perf harness (TOOL-134).
  //
  // TOOL-131's `pnpm perf:core` probes measure the kernel half of a scene;
  // this page measures the GPU half — frame time, draw calls and buffer
  // upload — through the counters the renderer and the sync path record.
  // Rows print in TOOL-133's record shape (probe, scale, ms, rate, MB) so
  // the two harnesses read as one report.
  //
  // Deliberately separate from the app shell: a measurement page that boots
  // autosave, recovery and document locking would measure them too.

  import { onMount } from "svelte";

  import {
    createRenderer,
    isWebGPUSupported,
  } from "$lib/aurora/bridge";
  import type { Aurora, PerfSnapshot } from "$lib/aurora/perf";

  /** A scale the build probe runs at: N×N boxes on a 10 m grid, 5 m tall. */
  const GRID_SIZES = [10, 32, 100] as const;
  /** Orbit probe: this many rAF ticks while the camera spins. */
  const ORBIT_FRAMES = 600;
  /** How long the live readout polls the core, ms. */
  const POLL_MS = 250;

  /** One printed row, TOOL-133's column order. */
  interface Row {
    probe: string;
    scale: string;
    ms: string;
    rate: string;
    mb: string;
  }

  let canvas: HTMLCanvasElement;
  let core: Aurora | null = null;
  let webgpu = true;
  let running = false;
  let live: PerfSnapshot | null = null;
  let rows: Row[] = [];
  let logLines: string[] = [];

  // The ?autorun machine-readout channel (TOOL-245). The capture harness is
  // its own repository (D91) — it drives this page from outside with
  // `?autorun=1`, waits on the state below, and reads the rows off
  // `window.__auroraPerf` instead of scraping the DOM. The seam is exactly
  // the counters TOOL-134 already computes; the interactive page is
  // unchanged without the query flag.
  interface AutorunState {
    readonly state: "booting" | "ready" | "running" | "done" | "error";
    readonly rows?: readonly string[];
    readonly error?: string;
  }
  let autorun = false;
  let autorunState: AutorunState = { state: "booting" };

  function publishAutorun(next: AutorunState) {
    autorunState = next;
    (window as unknown as { __auroraPerf: AutorunState }).__auroraPerf = next;
  }

  function log(line: string) {
    logLines = [...logLines, line];
  }

  function row(r: Row) {
    rows = [...rows, r];
    log(`${r.probe}\t${r.scale}\t${r.ms}\t${r.rate}\t${r.mb}`);
  }

  /** Drive one `Box` command to completion through the command line. */
  function box(x: number, y: number, size: number, height: number) {
    core?.commandInput("Box");
    core?.commandInput(`${x},${y},0`);
    core?.commandInput(`${x + size},${y + size},0`);
    core?.commandInput(`${height}`);
  }

  /** Build an N×N grid of boxes and report the upload the sync paid. */
  async function buildProbe(n: number) {
    if (!core) return;
    core.clearObjects();
    core.perfReset();
    const start = performance.now();
    for (let i = 0; i < n; i++) {
      for (let j = 0; j < n; j++) {
        box(i * 12, j * 12, 10, 5);
      }
    }
    // The last command's sync runs inside `commandInput`; the totals are in
    // the probe already. Give the core one tick to finish any queued frame.
    await new Promise((r) => requestAnimationFrame(r));
    const ms = performance.now() - start;
    const snap = core.perfSnapshot();
    const solids = n * n;
    row({
      probe: "web:build",
      scale: `${solids} boxes`,
      ms: `${ms.toFixed(1)} ms total`,
      rate: `${(snap.meshUploadMs).toFixed(1)} ms upload`,
      mb: `${(snap.meshUploadBytes / 1e6).toFixed(2)} MB`,
    });
  }

  /** Spin the camera for a fixed number of frames and report the frame cost. */
  async function orbitProbe(scale: string) {
    if (!core) return;
    core.perfReset();
    await new Promise<void>((resolve) => {
      let left = ORBIT_FRAMES;
      const step = () => {
        core?.orbit(0.02, 0.0);
        left -= 1;
        if (left > 0) requestAnimationFrame(step);
        else resolve();
      };
      requestAnimationFrame(step);
    });
    const snap = core.perfSnapshot();
    row({
      probe: "web:orbit",
      scale,
      ms: `${snap.frameMsMean.toFixed(2)} ms/frame (worst ${snap.frameMsWorst.toFixed(1)})`,
      rate: `${snap.frameDrawCalls.toFixed(0)} draw calls`,
      mb: `${(snap.frameUploadBytes / 1024).toFixed(1)} KiB/frame`,
    });
  }

  async function runAll() {
    if (!core || running) return;
    running = true;
    rows = [];
    logLines = [];
    if (autorun) publishAutorun({ state: "running" });
    log(`# aurora web perf — ${new Date().toISOString()}`);
    log(`# ${navigator.userAgent}`);
    try {
      await orbitProbe("empty scene");
      for (const n of GRID_SIZES) {
        await buildProbe(n);
        core.zoomToFit();
        await orbitProbe(`${n * n} boxes`);
      }
      log("# done");
      if (autorun) publishAutorun({ state: "done", rows: logLines });
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      log(`# error: ${message}`);
      if (autorun) publishAutorun({ state: "error", error: message, rows: logLines });
    } finally {
      running = false;
    }
  }

  onMount(() => {
    autorun = new URLSearchParams(window.location.search).has("autorun");
    webgpu = isWebGPUSupported();
    if (autorun && !webgpu) {
      publishAutorun({ state: "error", error: "WebGPU is not available in this browser" });
    }
    if (!webgpu) return;
    let cancelled = false;
    let poll: ReturnType<typeof setInterval> | null = null;
    void (async () => {
      try {
        const handle = await createRenderer(canvas);
        if (cancelled) return;
        core = handle;
        core.start();
        core.seed();
        core.zoomToFit();
        poll = setInterval(() => {
          live = core?.perfSnapshot() ?? null;
        }, POLL_MS);
        if (autorun) {
          publishAutorun({ state: "ready" });
          // The harness waits on `ready`, so by this point its poller is
          // already attached; the extra rAF keeps the run off the same tick
          // the renderer booted on.
          requestAnimationFrame(() => void runAll());
        }
      } catch (err) {
        if (autorun) {
          publishAutorun({
            state: "error",
            error: err instanceof Error ? err.message : String(err),
          });
        } else {
          throw err;
        }
      }
    })();
    return () => {
      cancelled = true;
      if (poll) clearInterval(poll);
    };
  });

  const fmt = (v: number | undefined, digits = 2) =>
    v === undefined || Number.isNaN(v) ? "—" : v.toFixed(digits);
</script>

<div class="page">
  <header>
    <h1>Aurora /perf</h1>
    <p>
      Browser-side probe (TOOL-134): frame time, draw calls and buffer upload —
      the GPU half <code>pnpm perf:core</code> cannot see. Rows print in
      TOOL-133's shape so the two harnesses read as one report.
    </p>
    {#if autorun}
      <p class="autorun">
        autorun (TOOL-245): <code>{autorunState.state}</code> — the capture
        harness reads <code>window.__auroraPerf</code> for the rows.
      </p>
    {/if}
  </header>

  {#if !webgpu}
    <p class="warn">WebGPU is not available in this browser — the probe cannot run here.</p>
  {:else}
    <div class="layout">
      <div class="viewport">
        <canvas bind:this={canvas} width="960" height="600"></canvas>
      </div>
      <aside>
        <section class="live">
          <h2>Live</h2>
          {#if live}
            <dl>
              <dt>frames</dt><dd>{live.frames}</dd>
              <dt>ms/frame (ring mean)</dt><dd>{fmt(live.frameMsMean)}</dd>
              <dt>worst frame</dt><dd>{fmt(live.frameMsWorst)} ms</dd>
              <dt>draw calls (last frame)</dt><dd>{live.frameDrawCalls}</dd>
              <dt>upload (last frame)</dt><dd>{(live.frameUploadBytes / 1024).toFixed(1)} KiB</dd>
              <dt>mesh upload (since reset)</dt><dd>{(live.meshUploadBytes / 1e6).toFixed(2)} MB in {fmt(live.meshUploadMs)} ms</dd>
            </dl>
          {:else}
            <p>waiting for the core…</p>
          {/if}
        </section>
        <button onclick={runAll} disabled={running || !core}>
          {running ? "running…" : "Run probes"}
        </button>
        <section>
          <h2>Rows</h2>
          {#if rows.length}
            <table>
              <thead>
                <tr><th>probe</th><th>scale</th><th>ms</th><th>rate</th><th>MB</th></tr>
              </thead>
              <tbody>
                {#each rows as r}
                  <tr><td>{r.probe}</td><td>{r.scale}</td><td>{r.ms}</td><td>{r.rate}</td><td>{r.mb}</td></tr>
                {/each}
              </tbody>
            </table>
          {/if}
        </section>
        <section>
          <h2>Log</h2>
          <pre>{logLines.join("\n")}</pre>
        </section>
      </aside>
    </div>
  {/if}
</div>

<style>
  .page {
    padding: 1rem 1.5rem;
    color: #e6e6e6;
    font-family: system-ui, sans-serif;
  }
  h1 { font-size: 1.25rem; margin: 0 0 0.25rem; }
  h2 { font-size: 0.95rem; margin: 1rem 0 0.25rem; }
  .layout { display: flex; gap: 1.5rem; align-items: flex-start; }
  canvas {
    width: 960px;
    height: 600px;
    background: #0b0c10;
    border: 1px solid #333;
    border-radius: 4px;
  }
  aside { min-width: 26rem; }
  dl { display: grid; grid-template-columns: auto 1fr; gap: 0.1rem 1rem; margin: 0; }
  dt { color: #999; }
  dd { margin: 0; font-variant-numeric: tabular-nums; }
  button {
    margin: 0.75rem 0;
    padding: 0.4rem 1rem;
    background: #2d4f7c;
    color: #fff;
    border: 0;
    border-radius: 4px;
    cursor: pointer;
  }
  button:disabled { opacity: 0.5; cursor: default; }
  table { border-collapse: collapse; font-size: 0.8rem; }
  th, td { text-align: left; padding: 0.15rem 0.6rem 0.15rem 0; white-space: nowrap; }
  th { color: #999; font-weight: normal; }
  pre {
    font-size: 0.75rem;
    background: #14151a;
    padding: 0.5rem;
    border-radius: 4px;
    max-width: 40rem;
    overflow-x: auto;
  }
  .warn { color: #d8a03c; }
  .autorun { color: #7cb3f0; font-size: 0.85rem; }
</style>
