<script lang="ts">
  import { onMount } from "svelte";

  import { aurora } from "$lib/aurora/state.svelte";

  let container: HTMLDivElement;
  let canvas: HTMLCanvasElement;

  /** Radians of camera rotation per pixel dragged. */
  const ORBIT_SENSITIVITY = 0.006;
  /** Zoom units per wheel notch. */
  const ZOOM_SENSITIVITY = 0.0016;

  /** `PointerEvent.button` for the primary and secondary buttons. */
  const LEFT_BUTTON = 0;
  const RIGHT_BUTTON = 2;

  /**
   * How far the pointer may travel between press and release and still count as
   * a click rather than a camera drag, in CSS pixels.
   *
   * **Not zero.** A mouse moves a pixel or two under the force of its own
   * click, and a trackpad tap reports more, so an exact test would make picking
   * fail on the hardware most people use — and fail *silently*, as a click that
   * orbits by a hair instead of placing a point. Not large either: past a few
   * pixels the user is aiming the camera, and stealing that as a pick would drop
   * a point where they were not looking.
   */
  const CLICK_SLOP_PX = 4;

  /**
   * What the open gesture steers: the camera, or the gumball's live drag
   * (`4.2`). Decided once, on the press, and never re-decided mid-gesture.
   */
  type DragMode = "orbit" | "pan" | "gumball";
  let dragMode: DragMode | null = null;
  /** Which button opened the current gesture, so its release can be read. */
  let dragButton = LEFT_BUTTON;
  /** Has this gesture left {@link CLICK_SLOP_PX}? Once true it stays true. */
  let dragMoved = false;
  let downX = 0;
  let downY = 0;
  let lastX = 0;
  let lastY = 0;

  /** The devicePixelRatio as of the last `aurora.resize` call. */
  let sentDpr = 0;

  /**
   * Match the canvas backing store to its CSS size in device pixels, then tell
   * the Rust core so it can reconfigure the surface and depth/MSAA targets.
   * Skipping the second half is what previously left the view permanently
   * stretched after a resize.
   *
   * A devicePixelRatio change gets through even when the device-px size comes
   * out identical: `resize` is also where the core re-reads the ratio (the
   * snap radius and marker are screen-px values scaled by it, `3.9`), so a
   * dpr change that skipped the call would keep capturing at the old
   * display's density.
   */
  function syncSize() {
    if (!canvas || !container) return;
    const dpr = window.devicePixelRatio || 1;
    const rect = container.getBoundingClientRect();
    const width = Math.max(1, Math.round(rect.width * dpr));
    const height = Math.max(1, Math.round(rect.height * dpr));

    if (canvas.width === width && canvas.height === height && sentDpr === dpr) return;
    sentDpr = dpr;
    // Guarded: assigning canvas.width clears the backing store even when the
    // value is unchanged, and the pure-dpr-change path lands here with equal
    // sizes.
    if (canvas.width !== width) canvas.width = width;
    if (canvas.height !== height) canvas.height = height;
    aurora.resize(width, height);
  }

  onMount(() => {
    syncSize();

    const observer = new ResizeObserver(() => syncSize());
    observer.observe(container);

    // devicePixelRatio changes when the window moves between displays. The
    // query matches exactly one ratio, so it must be rebuilt at the new one
    // after each change: kept as-is it fires on the first move away from the
    // boot display and then never again — a later 2x -> 3x move matches a
    // query pinned at 1x neither before nor after, so no `change` fires.
    let dprQuery: MediaQueryList | null = null;
    const onDprChange = () => {
      syncSize();
      armDprQuery();
    };
    const armDprQuery = () => {
      dprQuery?.removeEventListener("change", onDprChange);
      dprQuery = window.matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
      dprQuery.addEventListener("change", onDprChange);
    };
    armDprQuery();

    void aurora.attach(canvas);

    return () => {
      observer.disconnect();
      dprQuery?.removeEventListener("change", onDprChange);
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

  /**
   * A press opens a gesture, and the gumball is offered it first (`4.2`).
   *
   * **The core is asked once, on the press, and its answer decides the
   * gesture.** `gumballDragBegin` both answers "is a handle there" and starts
   * the drag, so a fast drag that leaves the pointer off the handle it grabbed
   * keeps dragging that handle — re-hit-testing on every move is the bug this
   * shape prevents. Only the plain left press asks: a right drag must stay an
   * orbit and a right click Enter (D52), and middle or shift+drag say pan —
   * deliberate camera gestures the widget must not steal. Only this side knows
   * the button and the modifiers, which is why the gate is here and not in the
   * core.
   *
   * **Click-vs-drag is still not decided here, and that is the change `3.7`
   * made.** Press and release at the same place is a click — a pick, or Enter
   * — while press and travel is a drag, and the two are told apart in
   * `onPointerMove` by {@link CLICK_SLOP_PX}. So this does not clear the
   * preview: doing it on press made the rubber band blink off under every
   * click, including the ones that then placed a point on it. A grabbed handle
   * moves nothing inside the slop either — `gumballDragTo` is fed only past it
   * — so a click on a handle still picks instead of nudging the object by a
   * pixel.
   */
  function onPointerDown(event: PointerEvent) {
    if (!aurora.ready) return;
    const mode = modeFor(event);
    const [x, y] = devicePixels(event);
    dragMode =
      event.button === LEFT_BUTTON && mode === "orbit" && aurora.gumballDragBegin(x, y)
        ? "gumball"
        : mode;
    dragButton = event.button;
    dragMoved = false;
    downX = event.clientX;
    downY = event.clientY;
    lastX = event.clientX;
    lastY = event.clientY;
    canvas.setPointerCapture(event.pointerId);
    // Also keeps focus where it is, so the command line stays typeable across a
    // click in the viewport.
    event.preventDefault();
  }

  function onPointerMove(event: PointerEvent) {
    if (!dragMode) {
      // Not dragging: this is the acquisition path. The core decides whether
      // there is anything to do — the snap query runs only while a command is
      // asking for a point, and since `4.1` a hover also hit-tests the gumball
      // for its highlight, work that is bounded (a dozen handles) and exists
      // only while something is selected — so this stays cheap while merely
      // hovering.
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

    if (!dragMoved) {
      // Still within the slop, so this may yet be a click: neither the camera
      // nor a grabbed object moves at all, and the deltas above are discarded
      // rather than banked.
      if (Math.hypot(event.clientX - downX, event.clientY - downY) < CLICK_SLOP_PX) return;
      dragMoved = true;
      // A drag has begun, and the preview must not follow it: under a camera
      // gesture the rubber band would swing around the model as though it were
      // geometry, and under a gumball drag it would sit frozen at the press
      // point, because the hover path above no longer runs.
      aurora.clearPointer();
    }

    if (dragMode === "gumball") {
      // The press already chose the handle; each move only measures the drag
      // at the new pointer, in the same device pixels the press used. The core
      // holds the last measurable position on a momentary refusal, so the
      // return value needs no handling here.
      const [x, y] = devicePixels(event);
      aurora.gumballDragTo(x, y);
    } else if (dragMode === "orbit") {
      // Drag right turns the model right; drag up raises the eye.
      aurora.orbit(-dx * ORBIT_SENSITIVITY, dy * ORBIT_SENSITIVITY);
    } else {
      // Pan deltas are fractions of the viewport height so the model tracks
      // the cursor at any zoom level.
      const height = container.clientHeight || 1;
      aurora.pan(dx / height, dy / height);
    }
  }

  /**
   * Close the gesture, and act on it if it turned out to be a click.
   *
   * `acted` is false for `pointercancel`, which is the OS taking the pointer
   * away — a gesture that never finished must not place a point or end a
   * command, and it reaches here having moved no distance at all, which is
   * exactly what a click looks like.
   *
   * The two clicks, and why these two buttons (`3.7`, D52):
   *
   * - **Left click picks.** It answers the pending point prompt with whatever
   *   the preview was already showing, so what the user aimed at is what is
   *   taken.
   * - **Right click is Enter**, which is Rhino's convention: it ends the
   *   running command with what it has, and repeats the last command when idle.
   *   Right *drag* still orbits, which is also Rhino's, and the slop test is
   *   what separates them.
   */
  function endDrag(event: PointerEvent, acted: boolean) {
    if (!dragMode) return;
    const wasClick = !dragMoved;
    const wasGumball = dragMode === "gumball";
    const button = dragButton;
    dragMode = null;
    dragMoved = false;
    // However the gesture ends — a release, or the OS taking the pointer away
    // (`pointercancel`) — a live gumball drag must not outlive it; the export
    // is idempotent, and the object stays where the drag left it. A grab that
    // never crossed the slop moved nothing, and ending it before the click
    // dispatch below keeps a click on a handle a plain pick.
    if (wasGumball) aurora.gumballDragEnd();
    if (canvas.hasPointerCapture(event.pointerId)) {
      canvas.releasePointerCapture(event.pointerId);
    }
    if (!acted || !wasClick || !aurora.ready) return;

    if (button === RIGHT_BUTTON) {
      aurora.enterCommand();
    } else if (button === LEFT_BUTTON) {
      const [x, y] = devicePixels(event);
      aurora.pointerClick(x, y);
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

  /**
   * Keep the browser menu off the canvas.
   *
   * Load-bearing since `3.7`, not cosmetic: the secondary button is Enter here,
   * and a context menu opening over the viewport on every right click would put
   * the gesture out of reach.
   */
  function suppressContextMenu(event: MouseEvent) {
    event.preventDefault();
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
    onpointerup={(event) => endDrag(event, true)}
    onpointercancel={(event) => endDrag(event, false)}
    onpointerleave={onPointerLeave}
    onwheel={onWheel}
    oncontextmenu={suppressContextMenu}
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
      Z-up · grid 1 m / 10 m · click picks · right click enter · drag orbit · shift+drag
      pan · wheel zoom
    </div>
  {/if}
</div>
