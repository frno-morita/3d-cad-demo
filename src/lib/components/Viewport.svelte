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

  /**
   * Where the pointer is on the canvas, in **device pixels**.
   *
   * The core is resized in device pixels and its snap radius is documented in
   * them, so this is the one conversion the chrome owes it: CSS pixels from the
   * event, minus the canvas origin, times the device pixel ratio. Passing CSS
   * pixels straight through would work perfectly on a 1x display and snap to
   * the wrong place on every other one.
   */
  function devicePixels(event: PointerEvent): [number, number] {
    const rect = canvas.getBoundingClientRect();
    const dpr = window.devicePixelRatio || 1;
    return [(event.clientX - rect.left) * dpr, (event.clientY - rect.top) * dpr];
  }

  function onPointerDown(event: PointerEvent) {
    if (!aurora.ready) return;
    dragMode = modeFor(event);
    lastX = event.clientX;
    lastY = event.clientY;
    canvas.setPointerCapture(event.pointerId);
    // A camera drag is not a pick, and the preview must not follow it: the
    // rubber band would swing around the model as though it were geometry.
    aurora.clearPointer();
    event.preventDefault();
  }

  function onPointerMove(event: PointerEvent) {
    if (!dragMode) {
      // Not dragging: this is the acquisition path. The core decides whether
      // there is anything to do — it skips the whole query unless a command is
      // asking for a point — so this is cheap while merely hovering.
      if (aurora.ready) {
        const [x, y] = devicePixels(event);
        aurora.pointerMove(x, y);
      }
      return;
    }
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

  /**
   * The cursor left the canvas: drop the preview.
   *
   * Without this the last rubber band stays on screen anchored to a cursor that
   * is somewhere else entirely — over the snap bar, or outside the window.
   */
  function onPointerLeave() {
    aurora.clearPointer();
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
    onpointerleave={onPointerLeave}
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
