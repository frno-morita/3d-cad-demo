<script lang="ts">
  import { aurora } from "$lib/aurora/state.svelte";
  import CommandLine from "./CommandLine.svelte";
  import ObjectPanel from "./ObjectPanel.svelte";
  import RecoveryPrompt from "./RecoveryPrompt.svelte";
  import SnapBar from "./SnapBar.svelte";
  import Toolbar from "./Toolbar.svelte";
  import Viewport from "./Viewport.svelte";

  // Undo/redo is bound here, at the shell, and not in a component that can lose
  // focus (`1.5`).
  //
  // **Deliberately global, including while the command line has focus.** The
  // browser's own Ctrl+Z would undo typing in that input, and a chord whose
  // meaning depends on where the caret happens to be is the failure this row
  // exists to fix: the command line is empty most of the time, so "Ctrl+Z did
  // nothing" would be the common case rather than the rare one. In a CAD
  // application Ctrl+Z means the model. The cost is stated because it is real —
  // a half-typed command line cannot be un-typed with the keyboard — and it is
  // cheap next to the alternative, since Escape already clears the line.
  //
  // Everything about *what* an undo does is the core's, and every refusal comes
  // back as `prompt.error` for `CommandLine` to render (invariant 6). This file
  // maps chords to two calls and nothing else.
  function onkeydown(event: KeyboardEvent) {
    // `metaKey` for macOS, where Cmd is the modifier; `altKey` excluded so
    // Ctrl+Alt+Z stays free for whatever wants it. `key` is lower-cased because
    // a shifted `z` arrives as `Z`.
    if (!(event.ctrlKey || event.metaKey) || event.altKey) return;
    if (!aurora.ready || aurora.recovery) return;

    const key = event.key.toLowerCase();
    // Ctrl+Y as well as Ctrl+Shift+Z: the first is the Windows convention and
    // the second the macOS one, and accepting an input is the backwards-
    // compatible direction (D12) — withdrawing one later would not be.
    const redo = (key === "z" && event.shiftKey) || (key === "y" && !event.shiftKey);
    const undo = key === "z" && !event.shiftKey;
    if (!undo && !redo) return;

    // Only for a chord actually handled, so an unrelated Ctrl+key still reaches
    // the browser.
    event.preventDefault();
    if (undo) aurora.undo();
    else aurora.redo();
  }

  // Closing a tab with unsaved work asks first (`F2`, PERSISTENCE.md §5).
  //
  // **The core answers the question, not this file.** `aurora.modified` is a
  // mirror of `isModified()`, which compares the document with the last saved
  // state — so a camera move does not prompt, and an undo back to where the
  // document was saved stops prompting. A second dirty bit kept here is the one
  // thing §5 rules out by name.
  //
  // Since `F3` an autosave is a save, so `modified` alone would go quiet the
  // moment one is *encoded* — but the encode and the OPFS write are separate
  // steps, and between them those bytes exist nowhere durable. That window is
  // `autosavePending`, and it warns too; once the write lands, closing is
  // genuinely safe and the recovery prompt is what brings the work back.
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
  // What arrives is bytes. Nothing here reads the extension or sniffs a magic
  // number: "is this an Aurora document" has one authoritative answer and it is
  // in Rust (PERSISTENCE.md §3, layer C).
  let dragging = $state(false);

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
    await aurora.openBytes(file.name, new Uint8Array(await file.arrayBuffer()));
  }
</script>

<svelte:window {onkeydown} {onbeforeunload} {onblur} {ondragover} {ondragleave} {ondrop} />
<svelte:document {onvisibilitychange} />

<div class="relative flex h-screen w-screen flex-col overflow-hidden">
  <!--
    Above the toolbar, which is where Rhino puts it: the command line is the
    primary input surface, and the toolbar is a set of shortcuts into it.
  -->
  <CommandLine />
  <Toolbar />
  <main class="flex min-h-0 flex-1">
    <div class="min-w-0 flex-1">
      <Viewport />
    </div>
    <ObjectPanel />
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
      Drop an .aurora document to open it
    </div>
  {/if}

  {#if aurora.recovery}
    <RecoveryPrompt offer={aurora.recovery} />
  {/if}
</div>
