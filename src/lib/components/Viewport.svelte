<script lang="ts">
  import { onMount } from "svelte";
  import { Popover } from "bits-ui";

  import { aurora, POINTER_GESTURES } from "$lib/aurora/state.svelte";

  /**
   * The legend's gesture run: the `legend` fragments of the gestures table,
   * joined the way the panel joins its rows (`TOOL-406`). Static — the table
   * never changes at runtime — so this is computed once, not per frame. Rows
   * without a fragment (Enter on right click, the gumball handles) are the
   * ones the one-line legend does not carry.
   */
  const gestureLegend = POINTER_GESTURES.flatMap((row) => (row.legend ? [row.legend] : [])).join(
    " · ",
  );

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
   * What the open gesture steers: the camera, the gumball's live drag (`4.2`),
   * or the selection marquee (`2.12`). Decided once, on the press, and never
   * re-decided mid-gesture.
   */
  type DragMode = "orbit" | "pan" | "gumball" | "marquee";
  let dragMode: DragMode | null = null;
  /**
   * The marquee rectangle in **CSS** pixels within the canvas, while one is
   * being dragged (`2.12`).
   *
   * CSS pixels because this is what the overlay `<div>` below is positioned in;
   * the core is told the same gesture in device pixels, which is the unit every
   * pointer export takes. Two units, one conversion each, and neither derived
   * from the other after the fact.
   */
  let marquee: { x: number; y: number; width: number; height: number } | null = null;
  /**
   * Is the marquee a window (wholly enclosed) rather than a crossing (touched)?
   *
   * **The core's answer, not a local test of the drag direction.** D60 fixes
   * which direction means which, and a second copy of that rule here would let
   * the outline disagree with what the release actually selects.
   */
  let marqueeIsWindow = true;
  /** Which button opened the current gesture, so its release can be read. */
  let dragButton = LEFT_BUTTON;
  /** Has this gesture left {@link CLICK_SLOP_PX}? Once true it stays true. */
  let dragMoved = false;
  let downX = 0;
  let downY = 0;
  let lastX = 0;
  let lastY = 0;
  /** Where a marquee gesture was pressed, in CSS pixels within the canvas. */
  let marqueeStartX = 0;
  let marqueeStartY = 0;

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
      // The last scheduled hover would otherwise run against a canvas this
      // component no longer owns (`PERF-5`).
      cancelHover();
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
   *
   * Typed on `MouseEvent` — the ancestor of both `PointerEvent` and
   * `WheelEvent` — because the wheel owes the core the same conversion
   * (`0.7e`) and only `clientX`/`clientY` are read. Copying the body for the
   * wheel instead is how `3.9` and `4.4` each shipped a constant in the wrong
   * unit.
   */
  function devicePixels(event: MouseEvent): [number, number] {
    const rect = canvas.getBoundingClientRect();
    const dpr = window.devicePixelRatio || 1;
    return [(event.clientX - rect.left) * dpr, (event.clientY - rect.top) * dpr];
  }

  /**
   * Where the pointer is on the canvas, in **CSS** pixels — what the marquee
   * overlay is positioned in.
   */
  function cssPixels(event: PointerEvent): [number, number] {
    const rect = canvas.getBoundingClientRect();
    return [event.clientX - rect.left, event.clientY - rect.top];
  }

  /**
   * Redraw the marquee rectangle from its anchor to where the pointer is now.
   *
   * The rectangle is normalised here — `width`/`height` cannot be negative in
   * CSS — while *which rule* the drag stands for is the core's answer, kept in
   * {@link marqueeIsWindow}.
   */
  function updateMarquee(event: PointerEvent) {
    const [x, y] = cssPixels(event);
    marquee = {
      x: Math.min(x, marqueeStartX),
      y: Math.min(y, marqueeStartY),
      width: Math.abs(x - marqueeStartX),
      height: Math.abs(y - marqueeStartY),
    };
    const [deviceX, deviceY] = devicePixels(event);
    marqueeIsWindow = aurora.marqueeTo(deviceX, deviceY) ?? marqueeIsWindow;
  }

  /**
   * The hover position waiting to be handed to the core, in **device pixels**,
   * and the `requestAnimationFrame` handle that will hand it over (`PERF-5`).
   *
   * Pointer events are delivered at the input *device's* sampling rate — many
   * per frame from an ordinary 500–1000 Hz mouse — while what `pointerMove`
   * computes (`App::preview`) is read exactly once per frame, by the overlay
   * rebuild that draws the preview. Every event past the first in a frame
   * therefore ran a whole `Snapper::snap` — 180 µs at 200 boxes, 946 µs at
   * 1000, measured native — for an answer overwritten before anything rendered
   * it. Only the **last** position in a frame is sent, because it is the only
   * one that frame could have shown. The visible change is that the status-bar
   * readout updates at frame rate instead of at event rate.
   *
   * Two rules this shape lives or dies by:
   *
   * 1. **Only the hover path is coalesced.** Clicks, gumball drags and the
   *    marquee keep firing on their own events: a click that waits for a frame
   *    is a click that feels late, and `App::click` re-acquires the point
   *    itself, so it never depends on a pending hover call having landed.
   * 2. **A scheduled call must not outlive the hover it belongs to.** Once the
   *    pointer has left the canvas, the preview has been cleared, or a gesture
   *    has claimed the pointer, a callback that still ran would paint a rubber
   *    band from a pointer that is gone. Every one of those transitions
   *    cancels, and {@link flushHover} re-reads {@link dragMode} for the
   *    ordering a cancel cannot see.
   *
   * Position and scheduling stay in one helper rather than inlined in the
   * handler because that is the seam an *interpolated* preview would extend —
   * drawing at the frame's timestamp rather than at the last event's (D12).
   */
  let hoverPending: [number, number] | null = null;
  let hoverFrame = 0;

  function scheduleHover(x: number, y: number) {
    hoverPending = [x, y];
    // Already scheduled: this position simply replaces the one that frame would
    // have sent. Requesting a second frame here is what would make the path one
    // call per *event* again.
    if (hoverFrame !== 0) return;
    hoverFrame = requestAnimationFrame(flushHover);
  }

  function flushHover() {
    hoverFrame = 0;
    const point = hoverPending;
    hoverPending = null;
    // `dragMode` is re-read here, not trusted from schedule time: a press
    // between the two would have claimed the pointer (rule 2).
    if (!point || dragMode || !aurora.ready) return;
    aurora.pointerMove(point[0], point[1]);
  }

  /** Drop a scheduled hover — rule 2 above. Safe when none is due. */
  function cancelHover() {
    if (hoverFrame !== 0) cancelAnimationFrame(hoverFrame);
    hoverFrame = 0;
    hoverPending = null;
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
   *
   * **Alt at the press means copy** (`4.5`/`4.9`): the flag rides the same
   * single question, so the gesture that grabs a handle is also the one that
   * decides whether it drags the object or a duplicate of it. It is read only
   * on this path — the one already gated on a plain left press — so Alt+middle
   * and Alt+Shift stay the pans they were, and it is not re-read on move or
   * release: `HandleDrag::clone` is captured at the press, and re-deciding
   * mid-gesture is exactly what asking once prevents.
   */
  function onPointerDown(event: PointerEvent) {
    if (!aurora.ready) return;
    const mode = modeFor(event);
    const [x, y] = devicePixels(event);
    // The press is offered to the gumball first, then to the marquee, and what
    // is left is the camera. Both questions are asked once, here, and their
    // answers decide the whole gesture — see the paragraph above on why
    // re-deciding mid-drag is the defect this shape prevents.
    //
    // The marquee's own gate is the core's (`marqueeBegin`): it takes the press
    // only on empty space and only while no command is asking for a point, so a
    // left-drag that starts *on* an object still orbits — D60 reserved
    // left-drag-on-empty and deliberately left drag-on-object undecided.
    dragMode = mode;
    if (event.button === LEFT_BUTTON && mode === "orbit") {
      if (aurora.gumballDragBegin(x, y, event.altKey)) {
        dragMode = "gumball";
      } else if (aurora.marqueeBegin(x, y)) {
        dragMode = "marquee";
      }
    }
    // The gesture owns the pointer from here, so a hover scheduled by the last
    // move must not fire behind it (rule 2 on {@link hoverPending}). The
    // preview itself is deliberately NOT cleared — see the paragraph above on
    // why clearing on press blinked the rubber band under every click.
    cancelHover();
    dragButton = event.button;
    dragMoved = false;
    downX = event.clientX;
    downY = event.clientY;
    lastX = event.clientX;
    lastY = event.clientY;
    [marqueeStartX, marqueeStartY] = cssPixels(event);
    marquee = null;
    canvas.setPointerCapture(event.pointerId);
    // Also keeps focus where it is, so the command line stays typeable across a
    // click in the viewport.
    event.preventDefault();
  }

  function onPointerMove(event: PointerEvent) {
    if (!dragMode) {
      // Not dragging: this is the acquisition path, and it is scheduled rather
      // than called (`PERF-5`) — at most one crossing per animation frame,
      // carrying the newest position. The core decides whether there is
      // anything to do: the snap query runs only while a command is asking for
      // a point, and since `4.1` a hover also hit-tests the gumball for its
      // highlight, work that is bounded (a dozen handles) and exists only while
      // something is selected. The *hovering* case was always cheap; the case
      // this coalescing exists for is the other one, where a command is asking
      // for a point and every discarded event cost a full snap query.
      if (aurora.ready) {
        const [x, y] = devicePixels(event);
        scheduleHover(x, y);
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
    } else if (dragMode === "marquee") {
      // Nothing is selected until the release: the rectangle is drawn as it
      // grows, and the catch is decided once, from the two corners the gesture
      // actually had. Selecting per move would take an undoable-looking action
      // dozens of times for one drag and would flicker the outline through
      // every object the pointer swept past.
      updateMarquee(event);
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
    const wasMarquee = dragMode === "marquee";
    const button = dragButton;
    dragMode = null;
    dragMoved = false;
    marquee = null;
    // However the gesture ends — a release, or the OS taking the pointer away
    // (`pointercancel`) — a live gumball drag must not outlive it; the export
    // is idempotent, and the object stays where the drag left it. A grab that
    // never crossed the slop moved nothing, and ending it before the click
    // dispatch below keeps a click on a handle a plain pick.
    if (wasGumball) aurora.gumballDragEnd();
    if (canvas.hasPointerCapture(event.pointerId)) {
      canvas.releasePointerCapture(event.pointerId);
    }
    if (wasMarquee && acted && !wasClick && aurora.ready) {
      // A marquee that travelled is applied here and the gesture ends: the
      // click branch below must not also run, or the release would first select
      // the rectangle's catch and then replace it with whatever is under the
      // cursor.
      const [x, y] = devicePixels(event);
      aurora.marqueeEnd(x, y);
      return;
    }
    // Every other way a marquee can end — inside the click slop, cancelled by
    // the OS, or begun while the core was not ready — drops the anchor rather
    // than applying it. Idempotent, so it costs nothing when none was running.
    if (wasMarquee) aurora.marqueeCancel();
    if (!acted || !wasClick || !aurora.ready) return;

    if (button === RIGHT_BUTTON) {
      aurora.enterCommand();
    } else if (button === LEFT_BUTTON) {
      const [x, y] = devicePixels(event);
      // Shift adds to the selection and Ctrl removes (`2.12`); while a command
      // is asking for a point the core ignores both, because a pick is a pick
      // whatever is held. Only this side knows what was held, which is why the
      // modifiers ride the call rather than being read in the core.
      aurora.pointerClick(x, y, event.shiftKey, event.ctrlKey || event.metaKey);
    }
  }

  /**
   * The cursor left the canvas: drop the preview.
   *
   * Without this the last rubber band stays on screen anchored to a cursor that
   * is somewhere else entirely — over the snap bar, or outside the window.
   *
   * The pending hover goes first: a frame callback that fired after this would
   * re-acquire the point the clear just dropped, putting the band back with the
   * cursor no longer on the canvas (rule 2 on {@link hoverPending}).
   */
  function onPointerLeave() {
    cancelHover();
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

  /**
   * The wheel zooms toward the cursor (`0.7d`/`0.7e`).
   *
   * The cursor is passed in device pixels, so the point under it stays under it
   * — inspecting a corner of a site-scale model is one gesture instead of
   * zoom-then-pan-then-zoom. Nothing about *where* that point is or how the
   * camera holds it is decided here: the anchor solve and the dolly are the
   * core's, host-tested, and this side owes only the dpr crossing every other
   * pointer handler in this file already makes.
   */
  function onWheel(event: WheelEvent) {
    if (!aurora.ready) return;
    event.preventDefault();
    const [x, y] = devicePixels(event);
    aurora.zoom(-event.deltaY * ZOOM_SENSITIVITY, x, y);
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

  <!--
    The selection marquee (`2.12`). Drawn here rather than in the overlay
    renderer because it is a rectangle on the *screen*, not in the model: two
    pointer positions and a border, with nothing per frame crossing the
    boundary (invariant 6). What it must not decide is what it catches — the
    core answers that, and `marqueeIsWindow` is the core's answer too, so a
    dashed border always means the release will take what it touches.
  -->
  {#if marquee}
    <div
      class="border-primary/80 bg-primary/10 pointer-events-none absolute"
      class:border={marqueeIsWindow}
      class:border-dashed={!marqueeIsWindow}
      class:border-2={!marqueeIsWindow}
      style="left: {marquee.x}px; top: {marquee.y}px; width: {marquee.width}px; height: {marquee.height}px;"
    ></div>
  {/if}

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

  <!--
    First-run orientation hint (`TOOL-224`; scene wording `TOOL-365`). One
    line naming the starter site and pointing at the command line, shown
    exactly once: the first command submitted or the ✕ dismisses it, and the
    dismissal is persisted so a restored boot never re-shows it. Deliberately
    NOT pointer-events-none — the ✕ has to be clickable, which the gesture
    legend below never needed.
  -->
  <!--
    The sample-site affordance (`TOOL-374`). Terrain is the one thing the site
    verbs cannot be tried without: Drape, Contour, ContourLabel, Section-on-site
    and `SnapKind.Surface` all refuse with "import one with ImportTerrain first"
    while the document holds no `Site`, and until this button existed the only
    way past that sentence was owning an Esri `.asc`.

    Shown exactly when the refusal is reachable — the document has no terrain
    (`hasSite`) and is editable (`viewingRevision === null`; a viewing copy
    edits nothing, `F8`). Since `TOOL-365` the starter scene seeds a Site, so a
    fresh boot does NOT show this: it appears after Clear, on a new document, or
    on an opened one with no terrain, which is precisely when the verbs are dead
    surface. It offsets below the orientation hint when both are up, because the
    two can genuinely coexist (a toolbar Clear does not submit a command, so it
    does not dismiss that hint).

    The click routes the bundled grid through the ordinary import flow, so what
    follows is the `ImportTerrain` window prompt — the button supplies a file,
    not an outcome.
  -->
  {#if aurora.status === "ready" && !aurora.hasSite && aurora.viewingRevision === null}
    <div
      class="absolute left-1/2 -translate-x-1/2 {aurora.firstRunHint
        ? 'top-14'
        : 'top-3'}"
    >
      <button
        type="button"
        class="bg-background/90 text-muted-foreground hover:text-foreground flex items-center gap-1.5 rounded-md border px-3 py-1.5 text-xs shadow-sm disabled:opacity-50"
        title="Import a small bundled sample DEM, so the terrain commands have a site to work on"
        disabled={aurora.fileBusy}
        onclick={() => aurora.loadSampleSite()}
      >
        <span>No terrain in this document —</span>
        <span class="text-foreground font-medium">load the sample site</span>
      </button>
    </div>
  {/if}

  {#if aurora.status === "ready" && aurora.firstRunHint}
    <div
      class="bg-background/90 text-muted-foreground absolute top-3 left-1/2 flex -translate-x-1/2 items-center gap-2 rounded-md border px-3 py-1.5 text-xs shadow-sm"
    >
      <span>
        A starter site: terrain, a wall holding a door and a window, and three
        masses — yours to edit or delete. Type a command —
        try <span class="text-foreground font-medium">Wall</span>, or
        <span class="text-foreground font-medium">Contour</span> on the terrain.
      </span>
      <button
        type="button"
        class="text-muted-foreground hover:text-foreground -mr-1 px-1 leading-none"
        title="Dismiss"
        aria-label="Dismiss the orientation hint"
        onclick={() => aurora.dismissFirstRunHint()}>✕</button
      >
    </div>
  {/if}

  <!--
    Orientation hint; the grid is metric so this doubles as a scale legend.
    The gesture list is the one thing here that has to stay true: since `2.12` a
    left-drag on empty space selects instead of orbiting (D60), and a hint that
    still said "drag orbit" would teach the one gesture that changed. It renders
    the `legend` fragments of `POINTER_GESTURES` (`TOOL-406`) — the table the
    help overlay (`TOOL-371`) reads the full sentences from — so one edit in
    `state.svelte.ts` reaches both surfaces and a gesture added to the table
    appears here too.

    The `units=` readout beside it (`TOOL-331`, IDEA-278 settled the placement):
    the document's display unit as a persistent cue, complementing the legend's
    *grid* scale rather than duplicating it — one answers "how big is a square",
    the other "what unit does this file present". The readout is the picker's
    trigger: click opens the six abbreviations, one click sets one, through
    `aurora.setDisplayUnit`, which drives the core's own `Units` command so
    undo and the panel mirrors behave exactly as for the typed command. It is
    deliberately NOT pointer-events-none — the legend never needed a click, and
    this one is the whole point.
  -->
  {#if aurora.status === "ready"}
    <div
      class="text-muted-foreground/70 pointer-events-none absolute bottom-2 left-3 font-mono text-[11px]"
    >
      Z-up · grid 1 m / 10 m · {gestureLegend} · <Popover.Root>
        <Popover.Trigger
          title="Display unit — click to change (the Units command)"
          class="text-foreground/80 hover:text-foreground pointer-events-auto cursor-pointer underline decoration-dotted underline-offset-2"
          >units={aurora.displayUnit}</Popover.Trigger
        >
        <Popover.Portal>
          <Popover.Content
            side="top"
            align="start"
            sideOffset={4}
            class="border-border bg-popover text-popover-foreground z-50 rounded-md border p-1 shadow-md"
          >
            <div class="flex flex-col">
              {#each aurora.displayUnits as unit (unit)}
                <Popover.Close
                  onclick={() => aurora.setDisplayUnit(unit)}
                  class="hover:bg-accent hover:text-accent-foreground rounded px-3 py-1 text-left font-mono text-[11px] {unit ===
                  aurora.displayUnit
                    ? 'text-foreground font-semibold'
                    : 'text-muted-foreground'}"
                >
                  {unit}
                </Popover.Close>
              {/each}
            </div>
          </Popover.Content>
        </Popover.Portal>
      </Popover.Root>{#if aurora.selectionCount > 1}
        · <span class="text-foreground">{aurora.selectionCount} selected</span>
      {/if}
    </div>
  {/if}
</div>
