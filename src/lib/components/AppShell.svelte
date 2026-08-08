<script lang="ts">
  import { aurora } from "$lib/aurora/state.svelte";
  import CommandLine from "./CommandLine.svelte";
  import ObjectPanel from "./ObjectPanel.svelte";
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
    if (!aurora.ready) return;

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
</script>

<svelte:window {onkeydown} />

<div class="flex h-screen w-screen flex-col overflow-hidden">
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
</div>
