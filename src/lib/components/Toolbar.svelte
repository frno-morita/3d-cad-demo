<script lang="ts">
  import Box from "@lucide/svelte/icons/box";
  import Maximize from "@lucide/svelte/icons/maximize";
  import Trash2 from "@lucide/svelte/icons/trash-2";

  import { aurora, Projection, PromptMode, StandardView } from "$lib/aurora/state.svelte";
  import { Button } from "$lib/components/ui/button";
  import { Separator } from "$lib/components/ui/separator";
  import { Toggle } from "$lib/components/ui/toggle";
  import * as ToggleGroup from "$lib/components/ui/toggle-group";
  import FileMenu from "./FileMenu.svelte";

  // The six drawing commands Phase 3 built, curves first and then the solids
  // that stand on one.
  //
  // `command` is the canonical name from the core's registry
  // (`crate/src/command/tools/`), and it is both what the button submits and
  // what the button *says* — the label is the word to type next time, which is
  // the whole point of the row: a user who has not come from Rhino cannot
  // discover `ExtrudeCrv` from an input that says "Type a command".
  //
  // A table rather than six blocks of markup because the seventh tool should be
  // one line here and nothing else; `title` describes what the command asks for,
  // since the button starts a conversation rather than drawing something.
  const tools: { command: string; title: string }[] = [
    { command: "Line", title: "Line between two picked points" },
    {
      command: "Polyline",
      title: "Connected segments; Close joins the ends, Enter finishes the run",
    },
    {
      command: "Rectangle",
      title: "Rectangle from two opposite corners; Center and 3Point at the first prompt",
    },
    {
      command: "Circle",
      title: "Circle from a center and a radius; Diameter and 3Point at the prompts",
    },
    { command: "Box", title: "Box from two base corners and a height" },
    { command: "ExtrudeCrv", title: "Extrude the last curve drawn by a distance" },
  ];

  // Whether the session is between commands.
  //
  // The buttons are disabled while one is running, because mid-command the
  // string "Circle" is an *answer* to whatever the tool just asked — the core's
  // parser reads it against the pending prompt, so the click would produce a
  // rejection rather than a circle. Cancelling the running command first would
  // be this file deciding what a click means to a tool mid-prompt, and modality
  // is the session's (`crate/src/command/session.rs`), not the toolbar's.
  //
  // Read from the prompt the core hands back, never from a flag kept here: the
  // command line, a viewport pick and an undo all move the session, and a second
  // copy of "is something running" disagrees with the first one that does.
  const idle = $derived(aurora.prompt.mode === PromptMode.Idle);

  // Orthographic plan/elevation views are the main reason to support both
  // projections, so the presets sit next to the projection toggle.
  const views: { label: string; value: StandardView; title: string }[] = [
    { label: "Top", value: StandardView.Top, title: "Plan view (looking down -Z)" },
    { label: "Front", value: StandardView.Front, title: "Front elevation (looking along +Y)" },
    { label: "Right", value: StandardView.Right, title: "Right elevation (looking along -X)" },
    { label: "Iso", value: StandardView.Iso, title: "Isometric view" },
  ];

  function onProjectionChange(value: string | undefined) {
    if (!value) return;
    aurora.setProjection(
      value === "orthographic" ? Projection.Orthographic : Projection.Perspective,
    );
  }

  const projectionValue = $derived(
    aurora.projection === Projection.Orthographic ? "orthographic" : "perspective",
  );

  // Clear asks first, because it is the one control on this bar whose mistake
  // has no path back.
  //
  // Two mechanisms compose into that: `2.5` decided Clear keeps its label's
  // promise, and the core's `clear_objects` rebases the undo ring, so Ctrl+Z
  // cannot bring the objects back; then `F3`'s blur autosave writes the
  // emptied document over the OPFS recovery copy the moment the tab loses
  // focus. A mis-click plus a tab switch therefore destroys unsaved work
  // permanently. This function is only the interlock — Clear stays
  // non-undoable, which is `2.5`'s call and not reopened here.
  //
  // **`globalThis.confirm` and not a modal.** The chrome has no dialog
  // primitive and adding a package for one is what D22 refuses;
  // `state.svelte.ts`'s own discard-unsaved-work prompt already answers this
  // question the same way, so this is the established spelling rather than a
  // second convention. A future in-app modal system replaces this one call and
  // nothing else — which is why the call sits in a named function instead of
  // inline in the handler.
  //
  // **Not a two-step armed button.** Arming is a hidden mode on a row that has
  // no width to relabel (see the draw-toolbar comment below), and the second
  // click of an accidental double-click lands straight in it — which is the
  // gesture being defended against.
  //
  // The count is in the sentence because it is what distinguishes a mis-click
  // from an intended wipe: "Delete all 14 objects" is recognisable in a way
  // "Are you sure?" is not.
  //
  // Cancel returns without touching the model, the undo ring or storage. A
  // browser that fires window blur for its own dialog will run `F3`'s autosave
  // while the prompt is up, but that captures the model *as it still stands* —
  // the same write a tab switch would have made a moment earlier, and the
  // state worth recovering either way.
  function clearAll() {
    const count = aurora.objects.length;
    const objects = count === 1 ? "1 object" : `${count} objects`;
    if (!globalThis.confirm(`Delete all ${objects}? This cannot be undone.`)) return;
    aurora.clear();
  }
</script>

<header
  class="bg-card flex h-11 shrink-0 items-center gap-2 border-b px-3"
  data-slot="toolbar"
>
  <span class="text-primary flex items-center gap-1.5 text-sm font-semibold tracking-wide">
    <Box class="size-4" />
    AURORA
  </span>

  <Separator orientation="vertical" class="mx-1 !h-5" />

  <!--
    The File group sits before the view controls, which is where every CAD
    package a user has come from puts it (PERSISTENCE.md §5). Its own component
    because the group is four buttons plus a name and a dirty marker, and the
    row that adds a dropdown-menu primitive should have one file to change.
  -->
  <FileMenu />

  <Separator orientation="vertical" class="mx-1 !h-5" />

  <ToggleGroup.Root
    type="single"
    value={projectionValue}
    onValueChange={onProjectionChange}
    variant="outline"
    size="sm"
  >
    <ToggleGroup.Item value="perspective" title="Perspective projection">
      Persp
    </ToggleGroup.Item>
    <ToggleGroup.Item value="orthographic" title="Orthographic projection">
      Ortho
    </ToggleGroup.Item>
  </ToggleGroup.Root>

  <!--
    The view mode, beside the projection because both answer "how am I looking
    at this" rather than "what is in it".

    A `Toggle` and not a third `ToggleGroup.Item`: that group is single-select
    perspective-or-orthographic, and the wireframe is independent of it — plan
    view with edges on is an ordinary thing to want. It is also not exclusive
    with shading, which is what the tooltip spells out: the core draws the
    edges *over* the shaded solids rather than instead of them, so this is not
    Rhino's Wireframe display mode and must not read as one.

    `pressed` comes from `aurora.wireframe`, which is read back from the core
    after every call and on mount. Nothing here keeps a second copy, so the
    button cannot come to show a mode the viewport is not in.
  -->
  <Toggle
    variant="outline"
    size="sm"
    pressed={aurora.wireframe}
    onPressedChange={(pressed) => aurora.setWireframe(pressed)}
    disabled={!aurora.ready}
    title="Outline every solid with its face-boundary edges, over the shaded model"
    aria-label="Wireframe view mode"
  >
    Wire
  </Toggle>

  <Separator orientation="vertical" class="mx-1 !h-5" />

  <div class="flex items-center gap-1">
    {#each views as view (view.value)}
      <Button
        variant="ghost"
        size="sm"
        title={view.title}
        disabled={!aurora.ready}
        onclick={() => aurora.setStandardView(view.value)}
      >
        {view.label}
      </Button>
    {/each}
  </div>

  <Separator orientation="vertical" class="mx-1 !h-5" />

  <Button
    variant="ghost"
    size="sm"
    title="Zoom to fit the whole model"
    disabled={!aurora.ready}
    onclick={() => aurora.zoomToFit()}
  >
    <Maximize />
    Fit
  </Button>

  <div class="flex-1"></div>

  <Button
    variant="ghost"
    size="sm"
    title="Remove every object from the scene; asks first, and cannot be undone"
    disabled={!aurora.ready || aurora.objects.length === 0}
    onclick={clearAll}
  >
    <Trash2 />
    Clear
  </Button>
</header>

<!--
  The drawing tools, on their own row.

  **A second row and not a group in the header above**, which is a width
  decision and not a taste one: that bar already carries the File group's seven
  buttons and a file name, the projection pair, the wireframe toggle, four view
  presets, Fit and Clear, and it fills a 1440px window before this row exists.
  Six command names added to it would push Clear off the end on a laptop —
  buttons here are `whitespace-nowrap` and the shell clips its overflow, so the
  failure is silent. It is also where the tools that are not built yet go: the
  registry gains commands every phase, and a row that is only tools has room for
  them.

  **Each button submits its own label**, through the same `aurora.commandInput`
  the command line's Enter uses. That is the entire mechanism: no second way to
  start a command, no prompt logic here, no options on the buttons —
  `Class=`/`Level=` stay typed until something owns an inspector. Monospace for
  the same reason the command line's input and keyword row are: these strings
  *are* command input.
-->
<div
  class="bg-card flex h-9 shrink-0 items-center gap-1 border-b px-3"
  data-slot="draw-toolbar"
>
  <span class="text-muted-foreground mr-1 text-xs font-medium tracking-wide uppercase">
    Draw
  </span>

  {#each tools as tool (tool.command)}
    <Button
      variant="ghost"
      size="sm"
      class="font-mono"
      title={tool.title}
      disabled={!aurora.ready || !idle}
      onclick={() => aurora.commandInput(tool.command)}
    >
      {tool.command}
    </Button>
  {/each}
</div>
