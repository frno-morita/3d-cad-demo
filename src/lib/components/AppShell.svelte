<script lang="ts">
  import { aurora, KEY_BINDINGS, POINTER_GESTURES, SNAP_KINDS } from "$lib/aurora/state.svelte";
  import CommandLine from "./CommandLine.svelte";
  import ObjectPanel from "./ObjectPanel.svelte";
  import RecoveryPrompt from "./RecoveryPrompt.svelte";
  import SchedulePanel from "./SchedulePanel.svelte";
  import SnapBar from "./SnapBar.svelte";
  import Toolbar from "./Toolbar.svelte";
  import Viewport from "./Viewport.svelte";

  // The global keys live here, at the shell, and not in a component that can
  // lose focus (`1.5`, widened by `2.7`). Two families, split by one question —
  // does this key edit text where the caret is? — because their focus rules
  // must differ:
  //
  // **Chords fire everywhere, a focused text field included.** The browser's
  // own Ctrl+Z would undo typing in that input, and a chord whose meaning
  // depends on where the caret happens to be is the failure `1.5` exists to
  // fix: the command line is empty most of the time, so "Ctrl+Z did nothing"
  // would be the common case rather than the rare one. In a CAD application
  // Ctrl+Z means the model, and Ctrl+S means the document — every seat saves
  // from anywhere, and the browser's own answer to Ctrl+S is the *Save Page*
  // dialog, a thing that looks like a save and leaves the `.aurora` file
  // stale. The cost is stated because it is real — a half-typed command line
  // cannot be un-typed with the keyboard — and it is cheap next to the
  // alternative, since Escape already clears the line.
  //
  // **Bare keys respect text fields.** Delete while the footprint textarea has
  // focus must edit text, not objects; a digit typed into a panel number input
  // must not be stolen by the command line; and a future rename field inherits
  // both rules by construction. `isTextField` is that one test.
  //
  // Everything about *what* a key does is the core's, and every refusal comes
  // back as `prompt.error` for `CommandLine` to render (invariant 6). This file
  // maps keys to calls and nothing else.
  let commandLine: CommandLine | undefined = $state();

  // True where a keystroke is text entry: the command line, the panel's number
  // inputs, the footprint textarea, any contenteditable. Input types whose
  // keys do not edit text (a checkbox, a button) are deliberately NOT fields —
  // Delete after clicking a toggle should still delete the selection.
  function isTextField(target: EventTarget | null): boolean {
    if (target instanceof HTMLTextAreaElement) return true;
    if (target instanceof HTMLInputElement) {
      const untyped = ["checkbox", "radio", "button", "submit", "reset", "range", "color", "file"];
      return !untyped.includes(target.type);
    }
    return target instanceof HTMLElement && target.isContentEditable;
  }

  function onkeydown(event: KeyboardEvent) {
    // A key mid-IME-composition is text entry whatever its `key` says.
    if (event.isComposing) return;

    // Ctrl+S / Ctrl+Shift+S (`metaKey` for macOS, where Cmd is the modifier).
    // The `preventDefault` is unconditional for this chord: the Save Page
    // dialog is never the right answer over a CAD document, not even while
    // the app is still loading or the recovery prompt is up — those two
    // states just swallow it.
    if ((event.ctrlKey || event.metaKey) && !event.altKey && event.key.toLowerCase() === "s") {
      event.preventDefault();
      if (!aurora.ready || aurora.recovery) return;
      if (event.shiftKey) void aurora.saveDocumentAs();
      else void aurora.saveDocument();
      return;
    }

    if (!aurora.ready || aurora.recovery) return;

    if ((event.ctrlKey || event.metaKey) && !event.altKey) {
      // `key` is lower-cased because a shifted `z` arrives as `Z`. Ctrl+Y as
      // well as Ctrl+Shift+Z: the first is the Windows convention and the
      // second the macOS one, and accepting an input is the backwards-
      // compatible direction (D12) — withdrawing one later would not be.
      const key = event.key.toLowerCase();
      const redo = (key === "z" && event.shiftKey) || (key === "y" && !event.shiftKey);
      const undo = key === "z" && !event.shiftKey;
      if (!undo && !redo) return;

      // Only for a chord actually handled, so an unrelated Ctrl+key still
      // reaches the browser.
      event.preventDefault();
      if (undo) aurora.undo();
      else aurora.redo();
      return;
    }

    // Any remaining modifier means a browser or OS accelerator (Alt menus,
    // Ctrl+Alt+Z), not drawing input; `altKey` also keeps AltGr-composed
    // characters out of focus-on-type below, which cannot deliver them.
    if (event.ctrlKey || event.metaKey || event.altKey) return;
    if (isTextField(event.target)) return;

    if (event.key === "Escape") {
      // Rhino's order, across presses: the first Escape cancels the running
      // command, the next deselects. `cancelCommand` runs when idle too, for
      // its documented idle half — clearing a leftover error message.
      event.preventDefault();
      // The help panel is the first rung of that ladder and takes the press
      // alone (TOOL-371). It used to ride the same press as the cancel, which
      // was harmless while the panel could only be raised by a submission that
      // had already finished — but the header's `?` button raises it *during* a
      // command, and Escape-to-close-the-help would then throw away the command
      // the user opened help to finish. So: panel down, nothing else, and a
      // second Escape does what it always did. This is also what TOOL-222's own
      // comment here claimed and the code did not — "an answer panel is not a
      // mode, so it goes first and the command line is untouched".
      if (aurora.showCommands) {
        aurora.showCommands = false;
        return;
      }
      const running = aurora.prompt.command !== undefined;
      aurora.cancelCommand();
      if (!running) aurora.clearSelection();
      return;
    }

    if (event.key === "Delete") {
      // Only when no command runs: mid-command, "Delete" typed into a point
      // prompt would be a parse error, and neither erroring nor deleting is
      // what the key meant there. Routed through the registered command —
      // the same path as typing it, the same refusal in `prompt.error` when
      // nothing is selected, no second delete path.
      if (aurora.prompt.command !== undefined) return;
      event.preventDefault();
      aurora.commandInput("Delete");
      return;
    }

    if (event.key === "F8") {
      // Rhino's own binding (D61): F8 TOGGLES persistent Ortho — off when on,
      // on when off — a modeless SnapBar toggle given a keyboard path, never
      // a held-temporary modifier (Shift is pan-and-extend, settled). It is
      // not Delete's "only when idle" case: Ortho redefines the *next* pick,
      // which is exactly what a running point prompt consumes, so toggling
      // mid-command is the binding's core use, not a conflict with one.
      // Through `setOrtho` and not `commandInput`: the change is modeless, so
      // the command line must not flash a command; the SnapBar reads the core
      // state back, so the bar and this key can never disagree. `state.svelte.ts`
      // owns the read-back (this file maps keys to calls and nothing else),
      // and a text field surrenders the key above — F8 while renaming edits
      // nothing the user meant.
      event.preventDefault();
      aurora.setOrtho(!aurora.ortho);
      return;
    }

    // Focus-on-type, Rhino's type-to-command: a printable key with the focus
    // on nothing that wants it puts the caret in the command line. No
    // `preventDefault`, deliberately — the browser's default action, inserting
    // the character into the now-focused input, IS the delivery; swallowing it
    // would eat the first keystroke of every command. `length === 1` is what
    // "printable" means in `KeyboardEvent.key` terms; space is excluded
    // because it would hijack activating a focused button, and a leading
    // space types nothing worth keeping.
    if (event.key.length === 1 && event.key !== " ") {
      commandLine?.focusInput();
    }
  }

  // Closing a tab with unsaved work asks first (`F2`, PERSISTENCE.md §5).
  //
  // **The core answers the question, not this file.** `aurora.modified` is a
  // mirror of `isModified()`, which compares the document with the last saved
  // state — so a camera move does not prompt, and an undo back to where the
  // document was saved stops prompting. A second dirty bit kept here is the one
  // thing §5 rules out by name.
  //
  // The two flags say different things (`F3a`). `modified` is "the document
  // differs from the user's file": an autosave encode is read-only and leaves
  // it up, so producing a recovery copy never silences the prompt. What the
  // recovery copy adds is the narrower window — `autosavePending`, an encode
  // whose OPFS write is still in flight, bytes that exist in this tab and
  // nowhere durable — and it warns too, because `visibilitychange` fires an
  // encode exactly when the tab may be about to die.
  //
  // `preventDefault()` is the modern spelling and `returnValue` the one older
  // browsers honour; the text is the browser's either way, and nothing here can
  // change it.
  function onbeforeunload(event: BeforeUnloadEvent) {
    if (!aurora.modified && !aurora.autosavePending) return;
    event.preventDefault();
    event.returnValue = "";
  }

  // Two of P8's three autosave triggers (`F3`); the timers live in the state
  // layer. Blur catches switching to another window, `visibilitychange` the
  // tab being hidden or closed — on close it fires after `beforeunload`, so
  // the encode still happens even when the user was not asked. Both are
  // best-effort by nature and `autosaveNow` skips itself when there is
  // nothing to write, so firing them freely costs nothing.
  function onblur() {
    void aurora.autosaveNow();
  }

  function onvisibilitychange() {
    if (document.visibilityState === "hidden") void aurora.autosaveNow();
  }

  // Drag-and-drop of a document onto the window (§5).
  //
  // **On the window, not on an element.** Partly because `Viewport.svelte` is
  // not this row's file, but mostly because a drop that lands two pixels
  // outside the canvas — on the object panel, on the snap bar — is a drop the
  // user meant, and because the browser's default for a file dropped *anywhere*
  // is to navigate away from the app. Preventing that is a window-level job.
  //
  // What arrives is bytes, and since `F7a` the extension picks which door they
  // go through: a `.dxf` is *imported* into the open document, a `.asc`
  // (`TOOL-161`) is *imported* as its terrain, anything else is *opened* as a
  // document. That is a routing decision and not a claim about
  // the contents — "is this an Aurora document" and "is this a DXF" each have
  // one authoritative answer and both are in Rust (PERSISTENCE.md §3, layer C),
  // which is why neither branch below sniffs a magic number or checks a byte.
  // A `.dxf` that is really a photograph is refused by the parser, with the
  // line it gave up on; a survey renamed `.aurora` is refused by the loader.
  // The alternative — trying one and falling back to the other — would replace
  // the user's document on a file they meant to trace over.
  let dragging = $state(false);

  /**
   * Whether a dropped file is one to import rather than to open.
   *
   * Case-insensitive because a file that came off a Windows CAD is as likely to
   * be `SITE.DXF`, and the extension is the whole of what this decides.
   */
  function isDrawingImport(name: string): boolean {
    return name.toLowerCase().endsWith(".dxf");
  }

  /**
   * Whether a dropped file is a DEM to import as terrain (`TOOL-161`).
   *
   * Routed exactly as a `.dxf` is — the extension decides the door, and the
   * parser's refusal, not a sniffed byte, says when the file is not what its
   * name claims. GeoTIFF is deliberately not an arm: D89 deferred that
   * backend, and a `.tif` dropped here would only reach a parser that
   * refuses it.
   */
  function isTerrainImport(name: string): boolean {
    return name.toLowerCase().endsWith(".asc");
  }

  function ondragover(event: DragEvent) {
    if (!aurora.ready || !event.dataTransfer) return;
    // Only a file drag. Without this, dragging selected text over the viewport
    // would light up the drop target and then do nothing.
    if (!event.dataTransfer.types.includes("Files")) return;
    event.preventDefault();
    event.dataTransfer.dropEffect = "copy";
    dragging = true;
  }

  function ondragleave(event: DragEvent) {
    // `relatedTarget` is what the pointer entered; `null` means it left the
    // window, which is the only case that ends the drag. Without the test,
    // crossing from the toolbar into the viewport would clear the highlight.
    if (event.relatedTarget === null) dragging = false;
  }

  async function ondrop(event: DragEvent) {
    const file = event.dataTransfer?.files?.[0];
    if (!file) return;
    // Before anything else, and before any early return below it: the default
    // for a file dropped on a page is to *navigate to the file*, which throws
    // the application away along with whatever was on screen.
    event.preventDefault();
    dragging = false;
    if (!aurora.ready) return;
    const bytes = new Uint8Array(await file.arrayBuffer());
    if (isDrawingImport(file.name)) {
      await aurora.importBytes(file.name, bytes);
      return;
    }
    if (isTerrainImport(file.name)) {
      await aurora.importTerrainBytes(file.name, bytes);
      return;
    }
    await aurora.openBytes(file.name, bytes);
  }
</script>

<svelte:window {onkeydown} {onbeforeunload} {onblur} {ondragover} {ondragleave} {ondrop} />
<svelte:document {onvisibilitychange} />

<div class="relative flex h-screen w-screen flex-col overflow-hidden">
  <!--
    Above the toolbar, which is where Rhino puts it: the command line is the
    primary input surface, and the toolbar is a set of shortcuts into it.
  -->
  <CommandLine bind:this={commandLine} commandNames={aurora.commandNames} />
  <Toolbar />
  <main class="flex min-h-0 flex-1">
    <div class="min-w-0 flex-1">
      <Viewport />
    </div>
    <!--
      The two docks stack in one column (TOOL-156): the Schedule measures what
      the Objects list names, and a second full-height column of chrome would
      take the viewport's width for a table that needs a fraction of it.
    -->
    <div class="flex shrink-0 flex-col overflow-hidden">
      <div class="min-h-0 flex-1 overflow-y-auto">
        <ObjectPanel />
      </div>
      <div class="max-h-[45%] min-h-0 shrink-0 overflow-y-auto border-t">
        <SchedulePanel />
      </div>
    </div>
  </main>
  <!--
    Below the viewport, which is where Rhino puts the snap bar: it reports and
    changes what the *next pick* will mean, so it belongs beside the drawing
    area rather than up with the view controls.
  -->
  <SnapBar />

  {#if dragging}
    <!--
      A drop target the pointer cannot hit: `pointer-events-none` keeps it out
      of the drag's way, so the events still land on the shell underneath.
    -->
    <div
      class="border-primary bg-primary/5 text-primary pointer-events-none absolute inset-0 z-50 flex items-center justify-center border-2 border-dashed text-sm font-medium"
    >
      Drop an .aurora document to open it, a .dxf to import its linework, or a .asc to import its terrain
    </div>
  {/if}

  {#if aurora.recovery}
    <RecoveryPrompt offer={aurora.recovery} />
  {/if}

  {#if aurora.showCommands}
    <!--
      The help panel (TOOL-222's `Commands` listing, widened by TOOL-371):
      the registry's canonical names and aliases, scrollable, over the viewport
      the way the completion dropdown hangs over the canvas — existing
      furniture, not a new surface. Command rows are the core's own
      `commandCatalog` verbatim, so a command registered tomorrow is listed
      with no edit here; the typed command's one-line answer still rides
      `prompt.error` for the seat that stays on the line. Escape (the shell's
      keydown), the header's `?` button, or any later submission lowers it.

      **What TOOL-371 added is the three sections above the catalogue**, and
      their order is the change with a cost worth naming. Typing `Commands`
      used to put the catalogue at the top of the panel; it is now one heading
      down. That is the right way round for the door this row built: a user who
      types `Commands` has already discovered the command language, while the
      one who clicks `?` is looking for the gestures and keys — and those are
      stated *nowhere else* a mouse can reach except the viewport legend's one
      line. The catalogue is still in the same panel, one scroll below, and the
      typed route still shows the core's own sentence in the prompt.

      Rows come from the tables in `state.svelte.ts` rather than being spelled
      here, so the viewport legend can later render the same gestures instead
      of keeping a third copy; the snap rows are `SNAP_KINDS` itself, the very
      table the snap bar's buttons are built from, so this panel cannot come to
      list a snap the bar does not offer.

      `data-slot` keeps TOOL-222's name — briefs cite it, and renaming an
      attribute nothing queries would cost a citation and buy nothing.

      **`top-[7.25rem]` clears the chrome instead of covering it**: 7.25rem is
      the command line's `h-9`, the header's `h-11` and the draw row's `h-9`
      added up (36 + 44 + 36 px), so the panel starts where the viewport does.
      TOOL-222's `top-12` put it *over* the header and the Draw buttons, which
      was survivable for a listing raised by typing and is not for one whose
      whole purpose is to name the controls the user should reach for next.
    -->
    <div
      class="bg-popover text-popover-foreground absolute top-[7.25rem] left-3 z-40 max-h-[60vh] w-96 space-y-3 overflow-y-auto rounded-lg border p-3 shadow-md"
      data-slot="commands-listing"
    >
      <div class="flex items-baseline justify-between gap-2">
        <span class="text-sm font-medium">Help</span>
        <!--
          Two facts the panel itself has to state: how to put it away, and that
          the shell reads Cmd wherever it reads Ctrl (`onkeydown` accepts
          `metaKey`) — said once here rather than in every chord row.
        -->
        <span class="text-muted-foreground text-xs">Escape closes · Cmd for Ctrl on macOS</span>
      </div>

      <div>
        <div class="text-muted-foreground pb-1 text-xs font-medium tracking-wide uppercase">
          Mouse
        </div>
        <dl class="grid grid-cols-[8.5rem_1fr] gap-x-3 gap-y-0.5 text-xs">
          {#each POINTER_GESTURES as row (row.keys)}
            <dt class="font-mono">{row.keys}</dt>
            <dd class="text-muted-foreground">{row.means}</dd>
          {/each}
        </dl>
      </div>

      <div>
        <div class="text-muted-foreground pb-1 text-xs font-medium tracking-wide uppercase">
          Keys
        </div>
        <dl class="grid grid-cols-[8.5rem_1fr] gap-x-3 gap-y-0.5 text-xs">
          {#each KEY_BINDINGS as row (row.keys)}
            <dt class="font-mono">{row.keys}</dt>
            <dd class="text-muted-foreground">{row.means}</dd>
          {/each}
        </dl>
      </div>

      <div>
        <div class="text-muted-foreground pb-1 text-xs font-medium tracking-wide uppercase">
          Object snaps
        </div>
        <!--
          The kinds and their wording are `SNAP_KINDS`, which the snap bar's
          toggles are also built from; *which* are armed is core state and is
          deliberately not shown here — the bar reads it back after every call,
          and a second rendering of a live toggle is the disagreement that bar's
          own comment refuses.
        -->
        <dl class="grid grid-cols-[8.5rem_1fr] gap-x-3 gap-y-0.5 text-xs">
          {#each SNAP_KINDS as snap (snap.kind)}
            <dt class="font-mono">{snap.label}</dt>
            <dd class="text-muted-foreground">{snap.title}</dd>
          {/each}
        </dl>
        <div class="text-muted-foreground pt-1 text-xs">
          Arm them in the bar below the viewport. The order is the core's:
          a kind listed higher wins over a lower one inside the snap radius,
          which is why Near is off by default.
        </div>
      </div>

      <!--
        Absent rather than empty before `attach` reads the catalogue: the `?`
        button is live while the renderer is still starting (it touches no core
        state), and a heading over nothing would read as a broken registry
        rather than as one not yet asked.
      -->
      {#if aurora.commandCatalog.length > 0}
        <div>
          <div class="text-muted-foreground pb-1 text-xs font-medium tracking-wide uppercase">
            Commands
          </div>
          <div class="text-muted-foreground pb-1 text-xs">
            Type a name, the alias in brackets, or any unique prefix.
          </div>
          {#each aurora.commandCatalog as entry (entry)}
            <div class="py-0.5 font-mono text-xs">{entry}</div>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
</div>
