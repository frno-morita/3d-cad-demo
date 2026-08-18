<script lang="ts">
  import Pencil from "@lucide/svelte/icons/pencil";
  import { aurora, lengthText, objectKey, type ObjectEntry } from "$lib/aurora/state.svelte";
  import { Button } from "$lib/components/ui/button";
  import { Input } from "$lib/components/ui/input";
  import { Separator } from "$lib/components/ui/separator";
  import type { PropertySetSummary, RecipeSummary } from "../../../pkg/aurora.js";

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

  // -------------------------------------------------------------------------
  // Property sets (TOOL-455)
  //
  // The pset editor — the panel half of the row whose typed command is
  // `SetProperty`. The model has carried typed `PropertySet`s since `0.6` and
  // the IFC export transcribes them, but until this form nothing in the app
  // could write one, so a real export carried zero psets and answered no BEP
  // compliance check.
  //
  // The data is a **pull** (`psetsOf`), like every read here: the panel asks
  // after every model change and re-reads rather than caching, so the sets on
  // screen can never disagree with the document. What crosses is the model's
  // own data — set name, property key, and each value's `kind` plus magnitude
  // in metres — never a pre-formatted string, so this side renders the right
  // field for the kind and converts a length at render against `displayUnit`,
  // exactly as `ObjectEntry.detail` does.
  //
  // The editor is a **single "add / set a property" form**, not a per-row
  // inline edit: one set-name field, one key field, one kind selector and one
  // value field, committed as one `setObjectProperty` (one undo record). That
  // is the honest shape of the gesture — the same value, set — and it is what
  // keeps the typed boundary the core enforces (text/bool/length) visible
  // rather than hidden behind a free-text field that would coerce.
  // -------------------------------------------------------------------------

  // The psets of the *single* selected row, pulled after every model change.
  // Editing a pset is a one-element gesture, so the form renders only when
  // exactly one row is selected — a marquee over six rows is a selection the
  // form cannot honestly edit, exactly as the recipe form is selected-only.
  const selectedObject = $derived(
    aurora.selectionCount === 1 ? (aurora.selectedObjects[0] ?? null) : null,
  );
  const psets = $derived<PropertySetSummary[] | null>(
    selectedObject ? aurora.psetsOf(selectedObject) : null,
  );

  // The add/set form's draft fields. The kind switches which value field is
  // shown; the value is the display-unit text for a length (converted to
  // metres at commit), the raw string for text, and a checkbox for boolean.
  let psetSet = $state("Pset_WallCommon");
  let psetKey = $state("");
  let psetKind = $state<"text" | "boolean" | "length">("text");
  let psetValue = $state("");
  let psetBool = $state(false);

  /** The length the draft field holds, in metres, or `null` when it is not a
   *  finite number — the same refusal the core makes, checked here so the
   *  button can stay honest rather than fire a refused write. */
  function draftLengthMetres(): number | null {
    const parsed = Number(psetValue);
    if (!Number.isFinite(parsed)) return null;
    // `displayUnit` converts the display magnitude to metres by the value's
    // own dimension (1 for a length), exactly as a typed length in the
    // command line reads. `displayUnitScale` is the unit's own factor.
    return parsed * Math.pow(aurora.displayUnitScale, 1);
  }

  /** Whether the draft is committable: a set name, a key, and a value the
   *  kind accepts. The core re-checks every rule; this only keeps the button
   *  from firing a write that is refused on arrival. */
  function psetDraftValid(): boolean {
    if (psetSet.trim() === "" || psetKey.trim() === "") return false;
    if (psetKind === "length") return draftLengthMetres() !== null;
    if (psetKind === "text") return true; // empty text is a legitimate value
    return true; // boolean needs nothing but the checkbox
  }

  /** Commit the add/set form as one undo record, through the core's typed
   *  boundary. The payload is the kind's own: the text, `"true"`/`"false"`,
   *  or the length in metres. */
  function commitPset() {
    const object = selectedObject;
    if (object === null || !psetDraftValid()) return;
    const set = psetSet.trim();
    const key = psetKey.trim();
    if (psetKind === "text") {
      aurora.setObjectProperty(object, set, key, "text", psetValue);
    } else if (psetKind === "boolean") {
      aurora.setObjectProperty(object, set, key, "boolean", psetBool ? "true" : "false");
    } else {
      const metres = draftLengthMetres();
      if (metres === null) return;
      aurora.setObjectProperty(object, set, key, "length", String(metres));
    }
    // Clear the key and value, keep the set: a second property on the same
    // pset is the common next gesture (`Pset_WallCommon` holds several).
    psetKey = "";
    psetValue = "";
  }

  /** How a property's value is shown in the read list: text verbatim, a flag
   *  as yes/no, a length converted to the display unit — the one conversion
   *  the level rows already make. */
  function propertyText(entry: PropertySetSummary["properties"][number]): string {
    switch (entry.kind) {
      case "text":
        return entry.text ?? "";
      case "boolean":
        return entry.boolean ? "yes" : "no";
      case "length":
        return lengthText(entry.magnitude ?? 0, aurora.displayUnit, aurora.displayUnitScale);
      case "area":
        return `${(entry.magnitude ?? 0).toFixed(2)} m²`;
      case "volume":
        return `${(entry.magnitude ?? 0).toFixed(2)} m³`;
      case "number":
        return String(entry.magnitude ?? 0);
      case "count":
        return String(entry.count ?? 0);
    }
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

  <Separator />

  <!--
    Property sets (TOOL-455). The pset editor — the panel half of the row
    whose typed command is `SetProperty`. Shown only when exactly one row is
    selected (editing a pset is a one-element gesture, exactly as the recipe
    form is), and built from `psetsOf` — a pull, re-read after every model
    change — never from a list cached at click time, so the sets on screen
    cannot disagree with the document.

    The read half lists each set and its typed values; the write half is a
    single add/set form whose kind selector switches the value field, so the
    typed boundary the core enforces (text/bool/length) is visible rather
    than hidden behind a free-text field that would coerce. The commit is one
    `setObjectProperty` — one undo record.
  -->
  {#if selectedObject !== null && psets !== null}
    <div class="space-y-1">
      <div class="flex items-baseline justify-between">
        <h2 class="text-sm font-medium">Properties</h2>
        <span class="text-muted-foreground font-mono text-xs">
          {psets.reduce((n, set) => n + set.properties.length, 0)}
        </span>
      </div>

      {#if psets.length === 0}
        <p class="text-muted-foreground text-xs">
          No property sets yet. Add one below, or type
          <code class="font-mono">SetProperty</code> in the command line.
        </p>
      {:else}
        <div class="space-y-1.5">
          {#each psets as set (set.name)}
            <div class="bg-muted/40 space-y-0.5 rounded-md px-2 py-1.5">
              <p class="font-mono text-[11px] font-medium">{set.name}</p>
              {#if set.properties.length === 0}
                <p class="text-muted-foreground text-[11px]">empty</p>
              {:else}
                <ul class="space-y-0.5">
                  {#each set.properties as entry (entry.key)}
                    <li class="flex items-baseline justify-between gap-2 text-[11px]">
                      <span class="text-muted-foreground shrink-0">{entry.key}</span>
                      <span class="font-mono">{propertyText(entry)}</span>
                    </li>
                  {/each}
                </ul>
              {/if}
            </div>
          {/each}
        </div>
      {/if}

      <!-- The add/set form: one set name, one key, one kind, one value. -->
      <div class="bg-muted/40 space-y-1 rounded-md p-1.5">
        <label class="flex items-center gap-1.5 px-0.5">
          <span class="text-muted-foreground w-14 shrink-0 text-[11px]">set</span>
          <Input
            bind:value={psetSet}
            class="h-7 font-mono text-xs"
            aria-label="Property set name"
            spellcheck="false"
            placeholder="Pset_WallCommon"
          />
        </label>
        <label class="flex items-center gap-1.5 px-0.5">
          <span class="text-muted-foreground w-14 shrink-0 text-[11px]">key</span>
          <Input
            bind:value={psetKey}
            class="h-7 font-mono text-xs"
            aria-label="Property key"
            spellcheck="false"
            placeholder="IsExternal"
          />
        </label>
        <label class="flex items-center gap-1.5 px-0.5">
          <span class="text-muted-foreground w-14 shrink-0 text-[11px]">kind</span>
          <select
            bind:value={psetKind}
            class="border-input bg-background h-7 flex-1 rounded-md border px-1.5 font-mono text-xs"
            aria-label="Value kind"
          >
            <option value="text">text</option>
            <option value="boolean">boolean</option>
            <option value="length">length</option>
          </select>
        </label>
        {#if psetKind === "boolean"}
          <label class="flex items-center gap-1.5 px-0.5">
            <span class="text-muted-foreground w-14 shrink-0 text-[11px]">value</span>
            <input
              type="checkbox"
              bind:checked={psetBool}
              class="size-3.5"
              aria-label="Boolean value"
            />
          </label>
        {:else}
          <label class="flex items-center gap-1.5 px-0.5">
            <span class="text-muted-foreground w-14 shrink-0 text-[11px]">value</span>
            <Input
              bind:value={psetValue}
              class="h-7 font-mono text-xs"
              aria-label="Property value"
              inputmode={psetKind === "length" ? "decimal" : undefined}
              spellcheck="false"
              placeholder={psetKind === "length" ? `in ${aurora.displayUnit}` : ""}
            />
          </label>
        {/if}
        <Button
          variant="ghost"
          size="sm"
          class="w-full"
          disabled={!psetDraftValid()}
          title="Set the property as one undo record"
          onclick={commitPset}
        >
          Set property
        </Button>
      </div>
    </div>
  {/if}
</aside>
