<script lang="ts">
  import { aurora, objectKey } from "$lib/aurora/state.svelte";
  import { Button } from "$lib/components/ui/button";
  import * as Card from "$lib/components/ui/card";
  import { Input } from "$lib/components/ui/input";
  import { Label } from "$lib/components/ui/label";
  import { Separator } from "$lib/components/ui/separator";

  // Box parameters, in the document's display unit (`1.6`). Height runs along
  // +Z. The values do not rescale when the unit changes — they are what the
  // user typed, reread in the new unit, which is a dev-card simplicity the
  // panel rework (2.6) inherits.
  let boxWidth = $state(6);
  let boxDepth = $state(4);
  let boxHeight = $state(3);

  // Footprint for extrusion: a flat "x,y" list in the XY plane. Defaults to a
  // concave L so the ear-clipping triangulator is visibly exercised.
  let footprintText = $state("0,0\n8,0\n8,4\n3,4\n3,9\n0,9");
  let extrudeHeight = $state(3.2);
  let footprintError = $state<string | null>(null);

  function addBox() {
    // Offset each new box so they do not land on top of one another. The
    // offsets are program placement and stay metres; the typed dimensions are
    // in the display unit and convert at this boundary — `addBox` itself takes
    // metres, always.
    const n = aurora.objects.length;
    const scale = aurora.displayUnitScale;
    aurora.addBox(
      (n % 4) * 8 - 12,
      Math.floor(n / 4) * 8 - 8,
      0,
      boxWidth * scale,
      boxDepth * scale,
      boxHeight * scale,
    );
  }

  function parseFootprint(text: string): number[] | null {
    const points: number[] = [];
    for (const rawLine of text.split(/\r?\n/)) {
      const line = rawLine.trim();
      if (line === "") continue;
      const parts = line.split(/[,\s]+/).filter(Boolean);
      if (parts.length !== 2) return null;
      const x = Number(parts[0]);
      const y = Number(parts[1]);
      if (!Number.isFinite(x) || !Number.isFinite(y)) return null;
      points.push(x, y);
    }
    return points.length >= 6 ? points : null;
  }

  function addExtrusion() {
    const footprint = parseFootprint(footprintText);
    if (!footprint) {
      footprintError = "Need at least 3 lines of `x, y` numbers.";
      return;
    }
    footprintError = null;
    // Typed values are in the display unit; the API takes metres (`1.6`).
    const scale = aurora.displayUnitScale;
    aurora.addExtrusion(footprint.map((v) => v * scale), 0, extrudeHeight * scale);
  }

  // The selected row's key, from the core's answer and nothing else (`2.6`):
  // `aurora.selection` is re-pulled after every event that can change it —
  // including a gumball drag, which re-seats the selection onto the moved
  // object's *new* handle — so deriving from it here is what keeps the
  // highlight honest where a value cached at click time would go stale.
  const selectedKey = $derived(aurora.selection ? objectKey(aurora.selection) : undefined);
</script>

<aside class="bg-card flex w-72 shrink-0 flex-col gap-3 overflow-y-auto border-l p-3">
  <Card.Root class="gap-3 py-3">
    <Card.Header class="px-3">
      <Card.Title class="text-sm">Box</Card.Title>
      <Card.Description class="text-xs">
        Lengths in {aurora.displayUnit}; height rises along +Z.
      </Card.Description>
    </Card.Header>
    <Card.Content class="space-y-2 px-3">
      <div class="grid grid-cols-3 gap-2">
        <div class="space-y-1">
          <Label for="bw" class="text-xs">W (x)</Label>
          <Input id="bw" type="number" min="0.1" step="0.1" bind:value={boxWidth} class="h-7" />
        </div>
        <div class="space-y-1">
          <Label for="bd" class="text-xs">D (y)</Label>
          <Input id="bd" type="number" min="0.1" step="0.1" bind:value={boxDepth} class="h-7" />
        </div>
        <div class="space-y-1">
          <Label for="bh" class="text-xs">H (z)</Label>
          <Input id="bh" type="number" min="0.1" step="0.1" bind:value={boxHeight} class="h-7" />
        </div>
      </div>
      <Button size="sm" class="w-full" disabled={!aurora.ready} onclick={addBox}>
        Add box
      </Button>
    </Card.Content>
  </Card.Root>

  <Card.Root class="gap-3 py-3">
    <Card.Header class="px-3">
      <Card.Title class="text-sm">Extrude footprint</Card.Title>
      <Card.Description class="text-xs">
        One `x, y` per line ({aurora.displayUnit}) in the XY plane. Concave outlines are supported.
      </Card.Description>
    </Card.Header>
    <Card.Content class="space-y-2 px-3">
      <textarea
        bind:value={footprintText}
        rows="6"
        spellcheck="false"
        class="border-input bg-background focus-visible:border-ring focus-visible:ring-ring/50 w-full rounded-md border px-2 py-1.5 font-mono text-xs outline-none focus-visible:ring-3"
      ></textarea>
      <div class="space-y-1">
        <Label for="eh" class="text-xs">Height ({aurora.displayUnit})</Label>
        <Input id="eh" type="number" min="0.1" step="0.1" bind:value={extrudeHeight} class="h-7" />
      </div>
      {#if footprintError}
        <p class="text-destructive text-xs">{footprintError}</p>
      {/if}
      <Button size="sm" class="w-full" disabled={!aurora.ready} onclick={addExtrusion}>
        Extrude
      </Button>
    </Card.Content>
  </Card.Root>

  <Separator />

  <!--
    Levels (`1.8`). Read-only, and deliberately so: the producer is the typed
    `Level` command, which is where the naming (`Name=`) and the elevation
    (in the display unit) are answered. A rename, a re-elevation or a delete
    each need an answer about the elements hosted on the level, so none of them
    is a button here yet.

    The list is the core's, in the core's order (lowest first), so the empty
    state names the command rather than offering a control the model has no
    semantics for.
  -->
  <div class="space-y-1">
    <div class="flex items-baseline justify-between">
      <h2 class="text-sm font-medium">Levels</h2>
      <span class="text-muted-foreground font-mono text-xs">{aurora.levels.length}</span>
    </div>
    {#if aurora.levels.length === 0}
      <p class="text-muted-foreground text-xs">
        No levels yet. Type <code class="font-mono">Level</code> in the command line to add one.
      </p>
    {:else}
      <ul class="space-y-1">
        <!--
          Keyed on the name, which is what the user typed and what `Level=`
          resolves against; the command refuses a duplicate name for exactly
          that reason, so it is unique for as long as this list is rendered.
        -->
        {#each aurora.levels as level (level.name)}
          <li class="bg-muted/40 flex items-baseline justify-between rounded-md px-2 py-1.5 text-xs">
            <span class="font-medium">{level.name}</span>
            <span class="text-muted-foreground font-mono text-[11px]">{level.detail}</span>
          </li>
        {/each}
      </ul>
    {/if}
  </div>

  <Separator />

  <div class="space-y-1">
    <div class="flex items-baseline justify-between">
      <h2 class="text-sm font-medium">Objects</h2>
      <span class="text-muted-foreground font-mono text-xs">{aurora.objects.length}</span>
    </div>
    {#if aurora.objects.length === 0}
      <p class="text-muted-foreground text-xs">Nothing in the scene yet.</p>
    {:else}
      <ul class="space-y-1">
        <!--
          Keyed on the handle's string form, not on the handle: an object id is
          a `{index, generation}` value since `2.1a`, and two of them naming one
          object are `!==`, so keying on the value itself would make the key
          identity rather than identity the key. The highlight compares the
          same string form, for the same reason.

          A row click selects; clicking the highlighted row deselects — the
          panel's "start again", per `clearSelection`'s own doc. The core is
          the referee (`2.6`): a hidden or stale row clears instead of
          selecting, exactly like a viewport click on nothing.
        -->
        {#each aurora.objects as object (objectKey(object.id))}
          {@const key = objectKey(object.id)}
          {@const selected = key === selectedKey}
          <li>
            <button
              type="button"
              class="w-full rounded-md px-2 py-1.5 text-left text-xs transition-colors {selected
                ? 'bg-primary/15 ring-primary/50 ring-1'
                : 'bg-muted/40 hover:bg-muted/70'}"
              title={selected ? "Deselect" : "Select"}
              onclick={() => (selected ? aurora.clearSelection() : aurora.selectObject(object.id))}
            >
              <span class="font-medium">{object.kind}</span>
              <span class="text-muted-foreground block font-mono text-[11px]">
                {object.detail}
              </span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</aside>
