<!--
  The status bar: object snaps on the left, drawing constraints and the pointer
  readout on the right.

  Rhino's layout, and Rhino's semantics — every button here is a *modeless*
  toggle. It changes what the next pick means and never runs a command, which is
  why nothing in this file touches the command line.

  **The core owns every one of these toggles.** This renders `aurora.ortho`,
  `aurora.planar` and `aurora.snapKinds`, which are read back from Rust after
  each call rather than set optimistically here: a copy of a toggle in the
  chrome disagrees with the core the first time anything but a click changes it,
  and the disagreement is invisible until a pick lands somewhere unexpected.

  **The readout is the same rule applied to numbers** (`1.9`): the core resolves
  the point and converts it into the display unit, `state.svelte.ts` formats it,
  and this file places it. Nothing here computes a coordinate, and nothing polls
  for one — it changes when a pointer event changes it, and blanks when there is
  no pick in flight to confirm.
-->
<script lang="ts">
  import { aurora, SNAP_KINDS } from "$lib/aurora/state.svelte";
  import { Separator } from "$lib/components/ui/separator";
  import { Toggle } from "$lib/components/ui/toggle";

  // Bound once so the template narrows: the fields below exist only when there
  // is a readout at all, and `aurora.readout` is a property that could in
  // principle change between two reads of it.
  const readout = $derived(aurora.readout);
</script>

<footer
  class="bg-card text-muted-foreground flex h-8 shrink-0 items-center gap-1 border-t px-3 text-xs"
  data-slot="snapbar"
>
  <span class="mr-1 font-medium tracking-wide uppercase">Osnap</span>

  {#each SNAP_KINDS as snap (snap.kind)}
    <Toggle
      size="sm"
      class="h-6 px-2 font-mono text-[11px]"
      pressed={aurora.snapKinds[snap.kind] ?? false}
      onPressedChange={(pressed) => aurora.setSnapKind(snap.kind, pressed)}
      disabled={!aurora.ready}
      title={snap.title}
      aria-label={snap.title}
    >
      {snap.label}
    </Toggle>
  {/each}

  <Separator orientation="vertical" class="mx-2 !h-4" />

  <Toggle
    size="sm"
    class="h-6 px-2 text-[11px]"
    pressed={aurora.ortho}
    onPressedChange={(pressed) => aurora.setOrtho(pressed)}
    disabled={!aurora.ready}
    title="Constrain the next point to a construction plane axis through the last one (F8)"
    aria-label="Ortho constraint (F8)"
  >
    Ortho
  </Toggle>

  <Toggle
    size="sm"
    class="h-6 px-2 text-[11px]"
    pressed={aurora.planar}
    onPressedChange={(pressed) => aurora.setPlanar(pressed)}
    disabled={!aurora.ready}
    title="Hold the next point at the last point's height above the construction plane"
    aria-label="Planar constraint"
  >
    Planar
  </Toggle>

  <div class="flex-1"></div>

  <!--
    The pick in flight, in numbers (`1.9`).

    Present only while a command is asking for a point, which is what makes it
    readable at all: a coordinate that is always on screen is one nobody looks
    at, and this appears exactly when the user is aiming. The distance and the
    angle join it at the second point of a command, when there is a rubber band
    for them to be about — `null` until then, and `null` is not `0`.

    No `aria-live` here, deliberately: this changes with every pointer move, and
    announcing it would talk over everything else on the page. It is a
    confirmation for the eye that is already on the cursor.
  -->
  {#if readout}
    <span class="font-mono" title="The point this pick would take, in the document's unit">
      {readout.position}
    </span>
    <!--
      The same point in survey coordinates (`F7b`): eastings/northings/height
      through the document's georeference, beside the model-space one rather
      than instead of it — the pair are two readings of one pick, and the
      model-space one is what the command line reads back. Absent when the
      document has no georeference: a bar that always shows one is a bar
      nobody reads.
    -->
    {#if readout.site !== null}
      <span
        class="font-mono"
        title="The same point as eastings/northings/height in {readout.site.crs}"
      >
        <span class="mr-0.5 opacity-60">E</span>{readout.site.eastings}<span
          class="mx-0.5 opacity-60">N</span
        >{readout.site.northings}<span class="mx-0.5 opacity-60">H</span>{readout.site.height}
        <span class="ml-0.5 opacity-60">{readout.site.crs}</span>
      </span>
    {/if}
    {#if readout.distance !== null}
      <span class="font-mono" title="Distance from the last point">
        <span class="mr-0.5 opacity-60">dist</span>{readout.distance}
      </span>
    {/if}
    {#if readout.angle !== null}
      <span class="font-mono" title="Angle from the construction plane's X axis, anticlockwise">
        <span class="mr-0.5 opacity-60">ang</span>{readout.angle}
      </span>
    {/if}
    <Separator orientation="vertical" class="mx-2 !h-4" />
  {/if}

  <!--
    Grid is listed in the Phase 3 checklist beside Ortho and Planar, and is
    deliberately absent rather than shown disabled: there is no grid snap in the
    core, so a button here would be a control that does nothing. Adding one when
    it exists is additive; withdrawing a toggle a user has come to rely on is
    not.
  -->
  <span class="font-mono">
    {aurora.ortho || aurora.planar ? "constrained" : "free"}
  </span>
</footer>
