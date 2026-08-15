<script lang="ts">
  import Pencil from "@lucide/svelte/icons/pencil";
  import { aurora, lengthText, objectKey, type ObjectEntry } from "$lib/aurora/state.svelte";
  import { Button } from "$lib/components/ui/button";
  import { Input } from "$lib/components/ui/input";
  import { Separator } from "$lib/components/ui/separator";
  import type { RecipeSummary } from "../../../pkg/aurora.js";

  // -------------------------------------------------------------------------
  // This panel reads the document; it does not create geometry (`2.13`)
  //
  // It used to open with two dev cards — W/D/H fields with an "Add box" button,
  // and a footprint textarea with "Extrude" — which called `addBox` /
  // `addExtrusion` straight through the boundary. That path took no prompt, no
  // snap and no `Class=`/`Level=`, so it minted `ByCaller` generics beside the
  // typed `Box` and `ExtrudeCrv` tools' provenanced elements: two ways to make
  // a box, one of which bypassed the machinery the other honours.
  //
  // Making a shape is the command line's and the toolbar's job now. What is
  // left here is what the panel is *for*: listing what the document holds, and
  // editing the facts a row can state about it — name, colour, selection.
  // Anything this panel grows next (a property inspector, a parametric edit)
  // goes through the same command pipeline, not through a second boundary API.
  // -------------------------------------------------------------------------

  // Every selected row's key, from the core's answer and nothing else
  // (`2.6`, widened by `2.14`): `aurora.selectedObjects` is re-pulled after
  // every event that can change the selection — including a gumball drag,
  // which re-seats it onto the moved object's *new* handle — so deriving from
  // it here is what keeps the highlight honest where a value cached at click
  // time would go stale.
  //
  // A `Set` of *keys*, because a handle compares by identity: two handles
  // naming one object are `!==`, so a `Set` of handles would match nothing
  // (`objectKey`'s own reason). Rebuilt when the selection changes and not per
  // row, which is what keeps a marquee over a long list one pass rather than
  // rows × members.
  //
  // The anchor is deliberately not distinguished here. It is a real
  // distinction in the core — the gumball hangs on it — but a second highlight
  // style for it would state a difference the panel offers no action on;
  // `aurora.selection` is where a row that needs the current object reads it.
  const selectedKeys = $derived(new Set(aurora.selectedObjects.map(objectKey)));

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
  // The parametric form (TOOL-155)
  //
  // A derived element's recipe, edited one parameter at a time — the second
  // half of the panel's edit-in-place precedent (`2.8`'s rename). The recipe
  // is the model's own record of *what re-sweeps this element*, so the form
  // is built from `aurora.recipeOf` and nothing else: a second list of "the
  // box's parameters" would drift from the recipe the moment a second recipe
  // variant arrived, which is exactly the free-text re-mint the row's brief
  // forbids. What crosses is the recipe's fields; what this side adds is the
  // edit gesture — a number field per named parameter, committed as one undo
  // record.
  //
  // Which row's form is open, and the height in its field. A *key*, for
  // `editingKey`'s reason — a handle compares by identity, and the recipe is
  // re-read from the core on every refresh, so nothing here is a second copy
  // of it for longer than one edit.
  // -------------------------------------------------------------------------

  let recipeKey = $state<string | null>(null);
  let draftHeight = $state("");
  let heightField = $state<HTMLInputElement | null>(null);

  // Focus and select the field the moment it exists, for the rename field's
  // reason: a parametric edit is typeable without a second click.
  $effect(() => {
    heightField?.focus();
    heightField?.select();
  });

  /** The recipe the selected row's element carries, or `null` when it is
   *  authored — the answer the whole form is built from. */
  function recipeOfSelected(object: ObjectEntry): RecipeSummary | null {
    return aurora.recipeOf(object.id);
  }

  function startRecipeEdit(object: ObjectEntry) {
    const recipe = recipeOfSelected(object);
    if (recipe === null) return;
    recipeKey = objectKey(object.id);
    // The sweep's z is the box's height, in metres — the core's own storage
    // unit, exactly as `ObjectEntry.detail` reads extents. One parameter
    // today; a second recipe variant adds a field, not a redesign.
    draftHeight = String(recipe.sweep[2]);
    // One editor at a time, and not beside a rename: the field replaces the
    // row it belongs to, so a rename field left open under it would be
    // hanging off a row that is no longer on screen.
    editingKey = null;
    paletteKey = null;
  }

  // Commit and cancel are both guarded on the row still being the one under
  // edit, for the rename field's reason: `blur` fires when the field is taken
  // away by anything at all, and a second commit must not resurrect a field
  // the first one closed.
  function commitRecipeEdit(object: ObjectEntry) {
    if (recipeKey !== objectKey(object.id)) return;
    recipeKey = null;
    const height = Number(draftHeight);
    // A finite number is the only value worth committing: the core refuses
    // a non-finite one anyway, and a field holding text that is not a number
    // is not an edit. The core's own refusal — the rebuild's — is reported
    // there and answered `false`, which re-reads nothing because the element
    // is exactly as it was.
    if (Number.isFinite(height)) {
      aurora.setRecipeParam(object.id, height);
    }
  }

  function cancelRecipeEdit() {
    recipeKey = null;
  }

  function onRecipeKey(event: KeyboardEvent, object: ObjectEntry) {
    if (event.key === "Enter") {
      event.preventDefault();
      commitRecipeEdit(object);
    } else if (event.key === "Escape") {
      // Kept off the shell's Escape, for the rename field's reason: while
      // the caret is in a text field this key means "abandon what I am
      // typing" and nothing else.
      event.preventDefault();
      cancelRecipeEdit();
    }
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

  /**
   * What a click on a row means (`2.14`).
   *
   * The modifiers are the viewport's, read the same way `Viewport.svelte`
   * reads them — Shift adds, Ctrl (or Cmd) removes — so one scheme covers the
   * list and the canvas. What they mean is the core's (`SelectOp`); nothing is
   * decided here beyond which of the two calls to make.
   *
   * A plain click means "this and nothing else", *except* on a row that is
   * already the whole selection, where it clears: that is the panel's "start
   * again", which `clearSelection`'s own doc names it as, and it is the only
   * gesture in the panel that reaches an empty selection. It is gated on the
   * count rather than on the row being selected, because with six selected the
   * useful meaning of a click on one of them is "narrow to this" — deselecting
   * all six there would need the click *and* a way to get back.
   */
  function onRowClick(event: MouseEvent, object: ObjectEntry, selected: boolean) {
    const add = event.shiftKey;
    const remove = event.ctrlKey || event.metaKey;
    if (add || remove) {
      aurora.selectObject(object.id, add, remove);
    } else if (selected && aurora.selectionCount === 1) {
      aurora.clearSelection();
    } else {
      aurora.selectObject(object.id);
    }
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
  <!--
    Levels (`1.8`, edits wired by `TOOL-217`). The producer is the typed
    `Level` command (creation, `Name=`) and the typed `Levels` command
    (edits): `Levels Rename From= To=`, `Levels Elevate Level= To=`,
    `Levels Delete Level=`. The occupancy answer the deferral below was
    waiting for is the core's now: a re-elevation re-seats every assigned
    element's placement so its world pose is unchanged (never a bare
    `set_elevation`, which would export the elements floating off their
    storey), and a delete refuses an occupied level, naming the count. Those
    are answers about the *model's* semantics, so the verbs live in the
    command line where every model edit does — this list is the read side,
    not a second producer.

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

  <!--
    Sections (TOOL-209). Read-only, and deliberately so, for the Levels
    list's reason: the producer is the typed `Section` command, and a rename
    or a delete would each need an answer about the drawing already
    exported. Until this list, a stored section was visible nowhere short of
    a DXF export — the command's own success message said so.

    The list is the core's, in the core's insertion order — the order the
    export draws them — so the empty state names the command, as the Levels
    one does. The detail is where the cut sits, formatted at render against
    the display unit, the one conversion the level rows already make.
  -->
  <div class="space-y-1">
    <div class="flex items-baseline justify-between">
      <h2 class="text-sm font-medium">Sections</h2>
      <span class="text-muted-foreground font-mono text-xs">{aurora.sections.length}</span>
    </div>
    {#if aurora.sections.length === 0}
      <p class="text-muted-foreground text-xs">
        No sections yet. Type <code class="font-mono">Section Name=&lt;a stored frame&gt;</code> in
        the command line to cut one.
      </p>
    {:else}
      <ul class="space-y-1">
        <!--
          Keyed on the index rather than the name: two sections may share a
          name, exactly as two levels may (`Document::sections` states why a
          name is not identity), and a keyed `{#each}` needs a key nothing
          else in the list carries.
        -->
        {#each aurora.sections as section, index (index)}
          <li class="bg-muted/40 flex items-baseline justify-between rounded-md px-2 py-1.5 text-xs">
            <span class="font-medium">{section.name}</span>
            <span class="text-muted-foreground font-mono text-[11px]">
              at {section.origin.map((metres) => lengthText(metres, aurora.displayUnit, aurora.displayUnitScale)).join(", ")}
            </span>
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
      <!--
        The empty state names the way in, as the Levels one does (`2.13`).
        Until this row the panel's own dev cards were the way in, and deleting
        them without saying what replaced them would leave a first-time user a
        blank list and no next move — the panel is a reader of the document
        now, so what it can offer is the command that writes one.
      -->
      <p class="text-muted-foreground text-xs">
        Nothing in the scene yet. Pick a tool, or type <code class="font-mono">Box</code> in the
        command line.
      </p>
    {:else}
      <ul class="space-y-1">
        <!--
          Keyed on the handle's string form, not on the handle: an object id is
          a `{index, generation}` value since `2.1a`, and two of them naming one
          object are `!==`, so keying on the value itself would make the key
          identity rather than identity the key. The highlight compares the
          same string form, for the same reason.

          A row click selects; Shift adds and Ctrl removes, exactly as in the
          viewport (`2.14`), and a plain click on a row that is the *whole*
          selection deselects — the panel's "start again", per
          `clearSelection`'s own doc. The core is the referee (`2.6`): a hidden
          or stale row clears instead of selecting, exactly like a viewport
          click on nothing.

          **Every selected row is highlighted**, not just the anchor: the
          selection has been a set since `2.12`, so a marquee over six columns
          lights six rows and the list says what `Delete` is about to take.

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
          {@const selected = selectedKeys.has(key)}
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
                  aria-pressed={selected}
                  title={hidden
                    ? "Hidden: not selectable — type Show to bring hidden objects back"
                    : selected
                      ? aurora.selectionCount === 1
                        ? "Deselect"
                        : "Select only this · ctrl-click removes it"
                      : "Select · shift-click adds"}
                  onclick={(event) => onRowClick(event, object, selected)}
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
                  The parametric form's affordance (TOOL-155), rendered only
                  when the row's element is derived: `recipeOfSelected` is
                  `null` for an authored one, so the button exists exactly
                  where a recipe does. Shown selected-only for the same
                  reason the rename pencil is always shown: an affordance
                  nobody can see is one nobody uses, and a recipe on a row
                  the user has not selected is a form for an object they may
                  not mean.
                -->
                {#if selected && recipeOfSelected(object) !== null}
                  <Button
                    variant="ghost"
                    size="icon-xs"
                    class="self-center font-mono"
                    title="Parameters; edit the recipe's numbers"
                    aria-expanded={recipeKey === key}
                    onclick={() => startRecipeEdit(object)}
                  >
                    <span class="text-[10px] tracking-wide">fx</span>
                    <span class="sr-only">Parameters of {object.kind}</span>
                  </Button>
                {/if}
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
              {#if recipeKey === key}
                <!--
                  Under the row rather than over it, for the palette's reason:
                  the panel is a column with room to grow. One field today —
                  the sweep's z, which is the box's height — and the label is
                  the recipe's own word for the shape it sweeps, so a second
                  recipe variant names its form from its `op` and `profile`,
                  never from a string this side invented.
                -->
                <div class="bg-muted/40 mt-1 space-y-1 rounded-md p-1.5">
                  <p class="text-muted-foreground px-0.5 text-[10px] tracking-wide uppercase">
                    {recipeOfSelected(object)?.op} · {recipeOfSelected(object)?.profile}
                  </p>
                  <label class="flex items-center gap-1.5 px-0.5">
                    <span class="text-muted-foreground w-14 shrink-0 text-[11px]">height</span>
                    <Input
                      bind:ref={heightField}
                      bind:value={draftHeight}
                      class="h-7 font-mono text-xs"
                      aria-label="Height"
                      inputmode="decimal"
                      spellcheck="false"
                      onkeydown={(event) => onRecipeKey(event, object)}
                      onblur={() => commitRecipeEdit(object)}
                    />
                    <span class="text-muted-foreground text-[11px]">m</span>
                  </label>
                </div>
              {/if}
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</aside>
