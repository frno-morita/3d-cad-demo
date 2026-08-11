<script lang="ts">
  import Pencil from "@lucide/svelte/icons/pencil";
  import { aurora, objectKey, type ObjectEntry } from "$lib/aurora/state.svelte";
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

  // Which row is being renamed, and the text in its field (`2.8`).
  //
  // A *key*, not a handle and not an index: two handles naming one object are
  // `!==` (`objectKey`'s own reason), and a position would follow whichever row
  // took that slot when the list refreshed under the field — an undo, an
  // autosave-triggered refresh, another object arriving. Editing state is the
  // chrome's alone; the name itself lives in the model and is re-read from it
  // every refresh, so nothing here is a second copy of it for longer than one
  // edit.
  let editingKey = $state<string | null>(null);
  let draftName = $state("");
  let renameField = $state<HTMLInputElement | null>(null);

  // Focus and select the field the moment it exists, so a rename is typeable
  // without a second click, and the existing name is replaced by typing rather
  // than appended to. Keyed on the element reference: it becomes non-null when
  // a row enters edit mode and null when it leaves, and nothing else can run
  // this.
  $effect(() => {
    renameField?.focus();
    renameField?.select();
  });

  function startRename(object: ObjectEntry) {
    editingKey = objectKey(object.id);
    // One editor at a time: the field replaces the row it belongs to, so a
    // palette strip left open under it would be hanging off a row that is no
    // longer on screen.
    paletteKey = null;
    // The element's own name, not the row heading: an unnamed element opens an
    // empty field whose placeholder is the class label, so Enter on it is a
    // no-op rather than a silent rename to `Wall` (`ObjectEntry.name`).
    draftName = object.name ?? "";
  }

  // Commit and cancel are both guarded on the row still being the one under
  // edit, which is what makes them idempotent: `blur` fires when the field is
  // taken away by anything at all — a commit, another row's rename button,
  // a refresh — and a second commit must not resurrect a field the first one
  // closed.
  function commitRename(object: ObjectEntry) {
    if (editingKey !== objectKey(object.id)) return;
    editingKey = null;
    // Even when the text is unchanged: the core answers `false` and re-reads
    // nothing, which is cheaper than comparing here and cannot disagree with
    // its own trimming rule.
    aurora.setObjectName(object.id, draftName);
  }

  function cancelRename() {
    editingKey = null;
  }

  // -------------------------------------------------------------------------
  // Colour (`2.11`)
  //
  // A fixed palette, not a colour picker. Two reasons, and neither is taste:
  // a picker component is a package (`D22` — nothing is installed to reach a
  // feature), and the native `<input type="color">` fires while the user drags
  // inside it, so a single visit to it would take an undo record per frame and
  // has no way at all to say "no colour" — which is the state this panel most
  // needs to be able to set, because clearing an override is what puts an
  // element back under its class default.
  //
  // Bytes rather than hex strings, all the way down: this is the core's own
  // encoding (`ObjectEntry.color`), so the chips hand back exactly what they
  // were painted from and nothing parses a colour out of a CSS string.
  // -------------------------------------------------------------------------

  type Rgba = readonly [number, number, number, number];

  const PALETTE: ReadonlyArray<{ label: string; rgba: Rgba }> = [
    { label: "Slate", rgba: [100, 116, 139, 255] },
    { label: "Red", rgba: [220, 38, 38, 255] },
    { label: "Orange", rgba: [234, 88, 12, 255] },
    { label: "Amber", rgba: [217, 119, 6, 255] },
    { label: "Green", rgba: [22, 163, 74, 255] },
    { label: "Teal", rgba: [13, 148, 136, 255] },
    { label: "Blue", rgba: [37, 99, 235, 255] },
    { label: "Violet", rgba: [124, 58, 237, 255] },
  ];

  // Which row's palette is open. A key for `editingKey`'s reason — a handle
  // compares by identity and a position follows whichever row lands in it.
  let paletteKey = $state<string | null>(null);

  /**
   * The CSS a swatch is painted with. sRGB components and a linear alpha, which
   * is exactly what `rgb()` means, so the bytes go straight in.
   */
  function cssColor(bytes: Uint8Array | Rgba): string {
    const [r, g, b, a] = bytes;
    return a === 255 ? `rgb(${r} ${g} ${b})` : `rgb(${r} ${g} ${b} / ${a / 255})`;
  }

  /** Whether this row's override is exactly this palette entry. */
  function isColor(current: Uint8Array | null, rgba: Rgba): boolean {
    return current !== null && rgba.every((byte, i) => current[i] === byte);
  }

  function togglePalette(key: string) {
    paletteKey = paletteKey === key ? null : key;
  }

  /**
   * Set or clear the override, and close the strip.
   *
   * `null` clears — the first-class action, not a set-to-white: the core keeps
   * "no override" distinct from every colour, and only that state follows a
   * later change of the class default.
   *
   * Closing even when nothing changed (re-picking the lit chip) keeps the
   * gesture one click long in every case; the core answers `false` there and
   * re-reads nothing, so the panel is not churned by it either.
   */
  function setColor(object: ObjectEntry, rgba: Rgba | null) {
    paletteKey = null;
    aurora.setObjectColor(object.id, rgba === null ? null : new Uint8Array(rgba));
  }

  function onRenameKey(event: KeyboardEvent, object: ObjectEntry) {
    if (event.key === "Enter") {
      event.preventDefault();
      commitRename(object);
    } else if (event.key === "Escape") {
      // Kept off the shell's Escape, which cancels the running command and
      // then deselects: while the caret is in a text field this key means
      // "abandon what I am typing" and nothing else. `AppShell` already
      // ignores keys aimed at a text field, so this only has to stop the
      // field's own edit.
      event.preventDefault();
      cancelRename();
    }
  }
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

          A hidden row says so (`2.8`, closing the seam `2.6` left). It is
          listed because the panel is the only place a hidden object can still
          be reached, and it is muted and tagged because its click *clears* the
          selection — correct, and indistinguishable from a broken click while
          the row looks like every other one.

          The pencil renames, in place. A button rather than a double-click:
          the row's own click already toggles the selection, so a double-click
          would select and deselect on its way into the field, and an
          affordance nobody can see is one nobody uses.
        -->
        {#each aurora.objects as object (objectKey(object.id))}
          {@const key = objectKey(object.id)}
          {@const selected = key === selectedKey}
          {@const hidden = !object.visible}
          <li>
            {#if editingKey === key}
              <!--
                The field replaces the row rather than sitting inside it: an
                input nested in a button is invalid HTML, and every click that
                lands on it would toggle the selection underneath.
              -->
              <Input
                bind:ref={renameField}
                bind:value={draftName}
                class="h-7 text-xs"
                placeholder={object.kind}
                aria-label="Object name"
                spellcheck="false"
                onkeydown={(event) => onRenameKey(event, object)}
                onblur={() => commitRename(object)}
              />
            {:else}
              <div class="flex items-stretch gap-1">
                <button
                  type="button"
                  class="flex-1 rounded-md px-2 py-1.5 text-left text-xs transition-colors {selected
                    ? 'bg-primary/15 ring-primary/50 ring-1'
                    : hidden
                      ? 'bg-muted/20 hover:bg-muted/40'
                      : 'bg-muted/40 hover:bg-muted/70'}"
                  title={hidden
                    ? "Hidden: not selectable — type Show to bring hidden objects back"
                    : selected
                      ? "Deselect"
                      : "Select"}
                  onclick={() =>
                    selected ? aurora.clearSelection() : aurora.selectObject(object.id)}
                >
                  <span class="font-medium {hidden ? 'text-muted-foreground' : ''}">
                    {object.kind}
                  </span>
                  {#if hidden}
                    <span
                      class="text-muted-foreground bg-muted ml-1 rounded px-1 align-middle text-[10px] tracking-wide uppercase"
                    >
                      hidden
                    </span>
                  {/if}
                  <span class="text-muted-foreground block font-mono text-[11px]">
                    {object.detail}
                  </span>
                </button>
                <Button
                  variant="ghost"
                  size="icon-xs"
                  class="self-center"
                  title="Rename; empty restores the class name"
                  onclick={() => startRename(object)}
                >
                  <Pencil />
                  <span class="sr-only">Rename {object.kind}</span>
                </Button>
                <!--
                  The swatch is the button, not an icon beside one (`2.11`):
                  what it opens is a colour, and the colour it currently holds
                  is the one thing the row cannot say in words. An outlined,
                  muted square is "no override" — a state of its own, never
                  white, because clearing must stay something the user can see
                  is or is not in force.
                -->
                <Button
                  variant="ghost"
                  size="icon-xs"
                  class="self-center"
                  title={object.color
                    ? "Colour; Default restores the class colour"
                    : "Colour: none set"}
                  aria-expanded={paletteKey === key}
                  onclick={() => togglePalette(key)}
                >
                  {#if object.color}
                    <span
                      class="border-foreground/20 size-3.5 rounded-[3px] border"
                      style="background-color: {cssColor(object.color)}"
                    ></span>
                  {:else}
                    <span class="border-muted-foreground/50 size-3.5 rounded-[3px] border border-dashed"
                    ></span>
                  {/if}
                  <span class="sr-only">Colour {object.kind}</span>
                </Button>
              </div>
              {#if paletteKey === key}
                <!--
                  Under the row rather than over it: a floating layer would need
                  outside-click handling and a stacking context, and the panel
                  is a column with room to grow. Wraps, because the strip is
                  wider than the panel at small widths and a clipped chip is a
                  colour nobody can pick.
                -->
                <div class="bg-muted/40 mt-1 flex flex-wrap items-center gap-1 rounded-md p-1.5">
                  {#each PALETTE as swatch (swatch.label)}
                    {@const active = isColor(object.color, swatch.rgba)}
                    <button
                      type="button"
                      class="size-5 rounded-[4px] border transition-shadow {active
                        ? 'border-foreground ring-foreground/40 ring-2'
                        : 'border-foreground/20 hover:border-foreground/50'}"
                      style="background-color: {cssColor(swatch.rgba)}"
                      title={swatch.label}
                      aria-pressed={active}
                      aria-label={swatch.label}
                      onclick={() => setColor(object, swatch.rgba)}
                    ></button>
                  {/each}
                  <button
                    type="button"
                    class="rounded-[4px] px-1.5 py-0.5 text-[11px] {object.color
                      ? 'text-muted-foreground hover:text-foreground hover:bg-background'
                      : 'text-foreground bg-background ring-foreground/40 ring-2'}"
                    title="Clear the override; the class colour comes back"
                    aria-pressed={object.color === null}
                    onclick={() => setColor(object, null)}
                  >
                    Default
                  </button>
                </div>
              {/if}
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</aside>
