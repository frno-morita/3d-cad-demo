<script lang="ts">
  import { onMount } from "svelte";

  import { aurora } from "$lib/aurora/state.svelte";

  let container: HTMLDivElement;
  let canvas: HTMLCanvasElement;

  /** Radians of camera rotation per pixel dragged. */
  const ORBIT_SENSITIVITY = 0.006;
  /** Zoom units per wheel notch. */
  const ZOOM_SENSITIVITY = 0.0016;

  type DragMode = "orbit" | "pan";
  let dragMode: DragMode | null = null;
  let lastX = 0;
  let lastY = 0;

  /**
   * Match the canvas backing store to its CSS size in device pixels, then tell
   * the Rust core so it can reconfigure the surface and depth/MSAA targets.
   * Skipping the second half is what previously left the view permanently
   * stretched after a resize.
   */
  function syncSize() {
    if (!canvas || !container) return;
    const dpr = window.devicePixelRatio || 1;
    const rect = container.getBoundingClientRect();
    const width = Math.max(1, Math.round(rect.width * dpr));
    const height = Math.max(1, Math.round(rect.height * dpr));

    if (canvas.width === width && canvas.height === height) return;
    canvas.width = width;
    canvas.height = height;
    aurora.resize(width, height);
  }

  onMount(() => {
    syncSize();

    const observer = new ResizeObserver(() => syncSize());
    observer.observe(container);

    // devicePixelRatio changes when the window moves between displays.
    const dprQuery = window.matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
    dprQuery.addEventListener("change", syncSize);

    void aurora.attach(canvas);

    return () => {
      observer.disconnect();
      dprQuery.removeEventListener("change", syncSize);
    };
  });

  function modeFor(event: PointerEvent): DragMode {
    // Middle mouse or Shift+drag pans, matching common CAD conventions.
    return event.button === 1 || event.shiftKey ? "pan" : "orbit";
  }

  function onPointerDown(event: PointerEvent) {
    if (!aurora.ready) return;
    dragMode = modeFor(event);
    lastX = event.clientX;
    lastY = event.clientY;
    canvas.setPointerCapture(event.pointerId);
    event.preventDefault();
  }

  function onPointerMove(event: PointerEvent) {
    if (!dragMode) return;
    const dx = event.clientX - lastX;
    const dy = event.clientY - lastY;
    lastX = event.clientX;
    lastY = event.clientY;

    if (dragMode === "orbit") {
      // Drag right turns the model right; drag up raises the eye.
      aurora.orbit(-dx * ORBIT_SENSITIVITY, dy * ORBIT_SENSITIVITY);
    } else {
      // Pan deltas are fractions of the viewport height so the model tracks
      // the cursor at any zoom level.
      const height = container.clientHeight || 1;
      aurora.pan(dx / height, dy / height);
    }
  }

  function endDrag(event: PointerEvent) {
    if (!dragMode) return;
    dragMode = null;
    if (canvas.hasPointerCapture(event.pointerId)) {
      canvas.releasePointerCapture(event.pointerId);
    }
  }

  function onWheel(event: WheelEvent) {
    if (!aurora.ready) return;
    event.preventDefault();
    aurora.zoom(-event.deltaY * ZOOM_SENSITIVITY);
  }
</script>

<div bind:this={container} class="relative h-full w-full overflow-hidden">
  <canvas
    bind:this={canvas}
    class="block h-full w-full touch-none select-none"
    class:cursor-grabbing={dragMode !== null}
    onpointerdown={onPointerDown}
    onpointermove={onPointerMove}
    onpointerup={endDrag}
    onpointercancel={endDrag}
    onwheel={onWheel}
    oncontextmenu={(e) => e.preventDefault()}
  ></canvas>

  {#if aurora.status !== "ready"}
    <div
      class="text-muted-foreground absolute inset-0 flex items-center justify-center p-8 text-center text-sm"
    >
      {#if aurora.status === "unsupported"}
        <div class="max-w-md space-y-2">
          <p class="text-foreground font-medium">WebGPU is not available</p>
          <p>
            Aurora renders through WebGPU. Use a recent Chrome or Edge, Safari 26+, or
            Firefox with WebGPU enabled.
          </p>
        </div>
      {:else if aurora.status === "error"}
        <div class="max-w-md space-y-2">
          <p class="text-destructive font-medium">Renderer failed to start</p>
          <p class="font-mono text-xs">{aurora.errorMessage}</p>
        </div>
      {:else}
        <p>Starting renderer…</p>
      {/if}
    </div>
  {/if}

  <!-- Orientation hint; the grid is metric so this doubles as a scale legend. -->
  {#if aurora.status === "ready"}
    <div
      class="text-muted-foreground/70 pointer-events-none absolute bottom-2 left-3 font-mono text-[11px]"
    >
      Z-up · grid 1 m / 10 m · drag orbit · shift+drag pan · wheel zoom
    </div>
  {/if}
</div>
