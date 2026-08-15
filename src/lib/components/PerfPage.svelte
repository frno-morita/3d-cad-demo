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
  import type { UploadProbeResult } from "$lib/aurora/perf";

  /** A scale the build probe runs at: N×N boxes on a 10 m grid, 5 m tall. */
  const GRID_SIZES = [10, 32, 100] as const;
  /** Orbit probe: this many rAF ticks while the camera spins. */
  const ORBIT_FRAMES = 600;
  /** How long the live readout polls the core, ms. */
  const POLL_MS = 250;
  /**
   * The mesh sizes TOOL-240's upload probe times, in MiB: the three sizes
   * the brief names, run sequentially. Each fixture is dropped before the
   * next builds, so the WASM heap peak is ~1.1× one fixture (~300 MiB at the
   * largest) — never the sum, and nowhere near the 10.7 GB RSS the 8192²
   * perf-baseline row was OOM-killed at on the 16 GB machine (IDEA-250).
   */
  const UPLOAD_MIB = [64, 128, 256] as const;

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

  /**
   * TOOL-240's upload probe: time `create_buffer_init` and `write_buffer` at
   * each of UPLOAD_MIB, on the main thread, and print one row per call in
   * baseline_web.tsv's 5-column shape (probe / scale / field / value /
   * threshold) so TOOL-239's eventual refresh is a copy, never a conversion.
   *
   * The two numbers are the upload half of the stride re-mesh stall, priced
   * in-browser where pnpm perf:core cannot see it. `createMs` rides the real
   * Scene::upload_mesh path over a GridMesh (TOOL-147's shared-index
   * dispatch); `writeMs` is the same vertex bytes written into an
   * already-resident buffer. Both time the CPU SUBMISSION only —
   * `create_buffer_init` returns before the GPU copy completes — so each
   * understates the true upload wall, exactly as baseline_web.tsv's header
   * records for mesh_upload_ms. The main-thread stall is the number
   * TOOL-243's worker-vs-timeslice gate and TOOL-178's budget constant price.
   *
   * Deliberately OUT of `runAll`: the autorun capture (TOOL-245) reads
   * `window.__auroraPerf`'s rows, and this probe's 256 MiB fixture has no
   * place in a capture meant to run unattended on a quiet tree. A separate
   * button keeps the two harnesses independent — a click here is a user
   * driving one measurement, never the rAF loop.
   */
  async function runUploads() {
    if (!core || running) return;
    running = true;
    log(`# aurora upload probe (TOOL-240) — ${new Date().toISOString()}`);
    log(`# ${navigator.userAgent}`);
    log("# both spans time the main-thread submission only — create_buffer_init");
    log("# returns before the GPU copy completes, so each understates the true");
    log("# upload wall (the CPU-submit limit baseline_web.tsv's header records).");
    try {
      for (const mib of UPLOAD_MIB) {
        const bytes = mib * 1024 * 1024;
        // One rAF so a prior fixture's drop reaches the allocator before the
        // next builds; the peak stays ~1.1× one fixture, never the sum.
        await new Promise((r) => requestAnimationFrame(r));
        const r: UploadProbeResult = core.uploadProbe(bytes);
        const scale = `${(r.bytes / (1024 * 1024)).toFixed(0)} MiB mesh`;
        log(`web:upload/create_buffer_init\t${scale}\tms\t${r.createMs.toFixed(3)}\t-`);
        log(`web:upload/write_buffer\t${scale}\tms\t${r.writeMs.toFixed(3)}\t-`);
      }
      log("# done");
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      log(`# error: ${message}`);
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
        <button onclick={runUploads} disabled={running || !core} class="upload">
          {running ? "running…" : "Upload probes"}
        </button>
        <p class="upload-note">
          TOOL-240: time <code>create_buffer_init</code> / <code>write_buffer</code>
          at 64 / 128 / 256 MiB on the main thread — the upload half of the
          stride re-mesh stall, feeding TOOL-243's gate and TOOL-178's budget.
          Prints in <code>baseline_web.tsv</code>'s shape for TOOL-239.
        </p>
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
  button.upload { background: #4a5a2d; }
  .upload-note {
    font-size: 0.75rem;
    color: #999;
    max-width: 26rem;
    margin: 0.25rem 0 0.5rem;
  }
  .upload-note code { color: #bbb; }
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
