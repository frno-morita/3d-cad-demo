<script lang="ts">
  import Box from "@lucide/svelte/icons/box";
  import CircleQuestionMark from "@lucide/svelte/icons/circle-question-mark";
  import Maximize from "@lucide/svelte/icons/maximize";
  import Redo2 from "@lucide/svelte/icons/redo-2";
  import Trash2 from "@lucide/svelte/icons/trash-2";
  import Undo2 from "@lucide/svelte/icons/undo-2";

  import {
    aurora,
    CPlaneKind,
    Projection,
    PromptMode,
    StandardView,
  } from "$lib/aurora/state.svelte";
  import { Button } from "$lib/components/ui/button";
  import * as Dialog from "$lib/components/ui/dialog";
  import { Separator } from "$lib/components/ui/separator";
  import { Toggle } from "$lib/components/ui/toggle";
  import * as ToggleGroup from "$lib/components/ui/toggle-group";
  import FileMenu from "./FileMenu.svelte";

  // The commands the row offers, grouped by what they do to the document.
  //
  // `command` is the canonical name from the core's registry
  // (`crate/src/command/tools/`), and it is both what the button submits and
  // what the button *says* — the label is the word to type next time, which is
  // the whole point of the row: a user who has not come from Rhino cannot
  // discover `ExtrudeCrv` from an input that says "Type a command".
  //
  // A table rather than blocks of markup because the next tool should be one
  // line here and nothing else; `title` describes what the command asks for,
  // since the button starts a conversation rather than drawing something.
  //
  // **Two groups and not one longer list** (`4.12`): the six Phase 3 commands
  // each *make* geometry out of the points they ask for, and `4.6`'s transform
  // verbs ask the same kind of questions about something that already exists.
  // Reading the second pair as a seventh and eighth way to draw is exactly the
  // misunderstanding a labelled break prevents — and `Rotate`, `Scale`,
  // `Mirror` and `Array` join that group as they land, one line each, which is
  // why it is a group rather than two more buttons in the drawing row.
  //
  // The group is a table too, so the label travels with its commands: a button
  // that ends up under the wrong heading is a worse lie than no heading.
  //
  // `needsSelection` is stated per group rather than per button, and it is
  // required rather than optional, so a group added later has to answer the
  // question instead of inheriting "no" by omission (`4.13`). It is the right
  // grain for it: every verb under `Transform` acts on what is already
  // selected, and `Rotate`, `Scale`, `Mirror` and `Array` join that group as
  // one line each — inheriting the gate rather than each remembering it.
  const groups: {
    label: string;
    needsSelection: boolean;
    tools: { command: string; title: string }[];
  }[] = [
    {
      // Curves first, then the solids that stand on one.
      label: "Draw",
      // These make geometry out of the points they ask for, so an empty
      // selection is the ordinary state to start one in.
      needsSelection: false,
      tools: [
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
        {
          command: "Wall",
          title:
            "Wall run along picked segments; Width=, Height= and Left/Center/Right beside the picks",
        },
        {
          command: "Door",
          title:
            "Door opening in a clicked wall; an along-distance, then Width= and Height= (0.915 × 2.04 m)",
        },
        {
          command: "Window",
          title:
            "Window opening in a clicked wall at the picked height; an along-distance, then Width= and Height= (1.2 × 1.2 m)",
        },
        {
          command: "ExtrudeCrv",
          title: "Extrude the selected curve, or the last one drawn, by a distance",
        },
      ],
    },
    {
      label: "Transform",
      needsSelection: true,
      tools: [
        // The titles name the *selection* as the subject, because that is the
        // one thing these ask for and never prompt about: the core takes
        // what is selected when the run starts and asks only for the points
        // (or the angle) — `command/tools/transform.rs`.
        { command: "Move", title: "Move the selection from a base point to a second point" },
        { command: "Copy", title: "Copy the selection from a base point to a second point" },
        {
          command: "Rotate",
          title:
            "Rotate the selection about a picked centre: type the degrees, or pick two points to show the angle",
        },
      ],
    },
    {
      // The curve edits (`TOOL-277`): like Transform they act on what already
      // exists, but the subject is *clicked*, not selected — a running Trim
      // asks for its curve, so an empty selection is the ordinary state to
      // start one in, exactly like Draw. A third group and not two more
      // Transform buttons, because gating these on a selection would grey
      // them out in precisely the state they run in.
      label: "Modify",
      needsSelection: false,
      tools: [
        {
          command: "Trim",
          title:
            "Trim a curve to where it meets another; click it near the end to keep, then click the boundary (tr)",
        },
        {
          command: "Extend",
          title:
            "Extend a curve to the boundary ahead of the clicked end; Enter reaches the nearest crossing (ex)",
        },
      ],
    },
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

  // Whether the document has nothing selected, which is what closes the
  // transform buttons (`4.13`).
  //
  // `Move` and `Copy` act on the selection and refuse an empty one at commit
  // (`ToolError::NothingSelected`) — a refusal `App::settle` writes to the
  // console rather than to the prompt, so with nothing selected the click was
  // silent until this gate, which is the failure `4.12` recorded here and
  // could not fix.
  //
  // **The count, of both kinds, and deliberately not the other two readings.**
  // `aurora.selection` is the anchor *solid* — `undefined` for the whole time a
  // drawn curve is selected, which is both a legitimate subject
  // (`command/tools/transform.rs` translates curves) and the commonest thing
  // this app can draw, so gating on it would grey `Move` out exactly when it
  // would have worked. `aurora.objects.length` is the solids in the *document*,
  // so a curves-only drawing would grey out with a movable curve on screen.
  // `selectionCount` is `2.12`'s one number for "how much is selected", curves
  // included, so it answers the only question this row has — and it keeps
  // answering it unchanged as the selection grows or the set gains a kind,
  // which is why nothing here asks for the members.
  //
  // The tooltip does not explain the closed button, because it cannot: the
  // button primitive is `disabled:pointer-events-none`, so no `title` renders
  // while it is off. What says why is the group's own titles, which name the
  // selection as the subject in the sentence a user reads before clicking.
  const nothingSelected = $derived(aurora.selectionCount === 0);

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
  // permanently. The dialog below is only the interlock — Clear stays
  // non-undoable, which is `2.5`'s call and not reopened here.
  //
  // **The chrome's dialog, not `globalThis.confirm`.** The interlock's first
  // spelling was the native browser confirm, with the comment here explaining
  // the chrome had no dialog primitive; `TOOL-219` has since landed one
  // (`components/ui/dialog/`), and the DXF/IFC export dialogs already compose
  // it, so `TOOL-332` routed this prompt through the same wrapper. A native
  // confirm also answers to the *browser's* chrome — unthemed, blocking the
  // whole tab — where the rest of this shell's questions are its own.
  //
  // **Not a two-step armed button.** Arming is a hidden mode on a row that has
  // no width to relabel (see the draw-toolbar comment below), and the second
  // click of an accidental double-click lands straight in it — which is the
  // gesture being defended against.
  //
  // The count is in the title because it is what distinguishes a mis-click
  // from an intended wipe: "Delete all 14 objects?" is recognisable in a way
  // "Are you sure?" is not.
  //
  // The open state lives here rather than in `state.svelte.ts`: what Clear
  // does and when its guard fires are unchanged, and the prompt is this bar's
  // own question — the DXF/IFC dialogs live in the store because the core
  // waits on their answer, which nothing does here. Closing without
  // confirming — Cancel, Escape, a click outside — returns without touching
  // the model, the undo ring or storage, exactly as the native confirm's
  // Cancel did.
  let clearConfirmOpen = $state(false);

  // The title's object count, derived at render rather than frozen at click:
  // the dialog can only be opened against this many objects, and it reads the
  // same sentence the native confirm built at click time.
  const clearCount = $derived(
    aurora.objects.length === 1 ? "1 object" : `${aurora.objects.length} objects`,
  );

  function clearAll() {
    clearConfirmOpen = false;
    aurora.clear();
  }

  // The construction-plane control: one `<select>` that both says which plane
  // geometry is being drawn on and switches to another (`5.4`).
  //
  // **One control and not an indicator plus a picker**, because the two would be
  // two renderings of one core answer sitting next to each other — and the day
  // they disagree is the day the readout is a lie. A closed `<select>` shows its
  // selected option, so the indicator *is* the picker at rest.
  //
  // **A native `<select>` and not a component.** `components/ui/` holds eight
  // wrappers (button, card, input, label, separator, toggle, toggle-group,
  // tooltip) and none of them is a menu; writing a ninth is a file this row does
  // not own, and D22 forbids fetching one. The header bar's `ToggleGroup` is the
  // established non-button selector here and was the other candidate — it is
  // wrong for this: a toggle group is as wide as the sum of its options, so a
  // building with twelve storeys would push the row past the 1440 px this
  // toolbar already fills. A `<select>` is one fixed-width control however many
  // frames the document holds, and it comes with keyboard navigation and
  // type-ahead that a hand-rolled menu would have to reimplement.
  //
  // **Right-aligned, past the command buttons.** It is the context those verbs
  // draw *in* rather than another verb, so it must not read as a third group —
  // and the left of this row is where the registry's next commands go, which the
  // row's own comment above says is what it is for.
  //
  // Every option's text is what a user would type to reach it: the keyword for
  // the world frame, the frame's name for the rest. That is this row's rule
  // ("the label is the word to type next time"), and it is why the control is
  // monospace like the buttons beside it.

  // Option values, which are deliberately *not* the labels. Two levels may share
  // a name and a level may legitimately be called `World`
  // (`model/document.rs` — the name is not reserved), so labels are ambiguous
  // and the row's position in the core's list is not.
  const WORLD_OPTION = "world";
  const CUSTOM_OPTION = "custom";

  // Which option the core's answer selects.
  //
  // Derived from `aurora.cplane`, never from the last click: a `CPlane` command
  // typed into the command line, three picks that finish `CPlane ThreePoint`,
  // and an undo that removes the level whose frame is active all move this
  // without touching the control.
  //
  // The `Named` case reads its row from `active` rather than by matching the
  // label, because the core decides which row is active — duplicate names would
  // otherwise select the wrong one, and equal frames tick two.
  const cplaneValue = $derived.by(() => {
    const active = aurora.cplane;
    // Only before the core is attached, when the control is closed anyway:
    // `attach` reads the plane in the same synchronous block that sets `ready`,
    // so nothing renders in between.
    if (!active) return WORLD_OPTION;
    if (active.kind === CPlaneKind.Custom) return CUSTOM_OPTION;
    if (active.kind === CPlaneKind.World) return WORLD_OPTION;
    const index = aurora.cplanes.findIndex((plane) => plane.active);
    return index < 0 ? CUSTOM_OPTION : String(index);
  });

  // Run the command the chosen option names.
  //
  // The control is put back on what the core last answered *before* the command
  // runs, and that is what makes it a mirror rather than a second source of
  // truth: a refused command — a frame deleted between the last refresh and this
  // click — leaves the readout on the plane that is actually active, with the
  // core's own sentence in the prompt. A command that succeeds moves
  // `cplaneValue`, and the reactive update lands after this handler returns.
  function selectCPlane(select: HTMLSelectElement) {
    const chosen = select.value;
    select.value = cplaneValue;
    if (chosen === CUSTOM_OPTION) return;
    if (chosen === WORLD_OPTION) {
      aurora.setCPlaneWorld();
      return;
    }
    const plane = aurora.cplanes[Number(chosen)];
    if (plane) aurora.setCPlaneNamed(plane.label);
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

  <!--
    Undo and redo, beside File: the safety net is a document operation, not a
    view one (`TOOL-330`). Until this row they were keyboard-only, and a user
    who has not come from a CAD package has no way to discover Ctrl+Z — the
    single most-used safety net was invisible in the first hour.

    The buttons call the same `aurora.undo()`/`redo()` the chords do
    (AppShell.svelte:83-84), so button, chord and the typed `Undo`/`Redo`
    commands cannot come to mean different things. `historyBlock` derives the
    disabled reason from prompt state rather than probing the core (see
    state.svelte.ts), so when the ring empties the reason shown is the
    sentence the click would have produced — and a button disabled because a
    command is running names the command and the way out, which is the
    refusal the core would have given.

    The reason rides a wrapper span's `title`, not the button's own: the
    primitive is `disabled:pointer-events-none`, so a title on the button
    itself renders nothing while the reason exists — which is the state this
    row was filed to explain. The span is `contents` so the header's `gap`
    still sees one item per button, and the button's own title holds the
    enabled-state hint (the chord, which is how the button teaches it).
  -->
  <span class="contents" title={aurora.historyBlock.undo ?? undefined}>
    <Button
      variant="ghost"
      size="sm"
      title="Undo the last command (Ctrl+Z)"
      disabled={!aurora.ready || aurora.historyBlock.undo !== null}
      onclick={() => aurora.undo()}
    >
      <Undo2 />
      Undo
    </Button>
  </span>
  <span class="contents" title={aurora.historyBlock.redo ?? undefined}>
    <Button
      variant="ghost"
      size="sm"
      title="Redo the last undone command (Ctrl+Shift+Z)"
      disabled={!aurora.ready || aurora.historyBlock.redo !== null}
      onclick={() => aurora.redo()}
    >
      <Redo2 />
      Redo
    </Button>
  </span>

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

  <!--
    The help door (`TOOL-371`). Until this row the command catalogue opened only
    for a user who typed `Commands` — help behind knowing help exists — and about
    ten of the registered commands have no click affordance anywhere, so a
    mouse-only seat could not find them at all.

    **It opens the overlay `TOOL-222` already built** (AppShell.svelte), now
    carrying the gesture, key and snap cheatsheet as well as the catalogue. No
    second surface, and no second copy of the registry: the rows are the core's
    own `commandCatalog`, read once at `attach`.

    **Not `commandInput("Commands")`, and so not gated on `idle`.** Every other
    button on these two rows submits its label and is therefore closed while a
    command runs — mid-command the string is an *answer* to the pending prompt.
    Help must survive exactly that moment, and it can: `toggleCommandHelp`
    touches no core state (see state.svelte.ts), so it is also live before the
    renderer has attached, when the catalogue section simply has nothing to list.

    **Icon-only, and before Clear rather than after it.** This bar already fills
    a 1440px window (see the draw-toolbar comment below), so the door costs 28px
    instead of a labelled button's width; `aria-label` carries the name a screen
    reader needs, and `aria-expanded` both states the disclosure and is what the
    ghost variant tints while the panel is up. Clear keeps the end of the row it
    has held since `2.5`, because moving a destructive button is how a learned
    aim lands on the wrong control.
  -->
  <Button
    variant="ghost"
    size="icon-sm"
    title="Help: mouse gestures, keys, object snaps and every command (or type Commands)"
    aria-label="Help"
    aria-expanded={aurora.showCommands}
    onclick={() => aurora.toggleCommandHelp()}
  >
    <CircleQuestionMark />
  </Button>

  <Separator orientation="vertical" class="mx-1 !h-5" />

  <Button
    variant="ghost"
    size="sm"
    title="Remove every object from the scene; asks first, and cannot be undone"
    disabled={!aurora.ready || aurora.objects.length === 0}
    onclick={() => (clearConfirmOpen = true)}
  >
    <Trash2 />
    Clear
  </Button>
</header>

<!--
  The Clear interlock (`TOOL-332`): the same `components/ui/dialog/` chrome
  the export dialogs compose, asking the one question Clear has. Escape,
  Cancel and a click outside all close it without touching the model; only
  the Delete button runs `aurora.clear()`. The button above opens it; nothing
  else does, and nothing waits on it in `state.svelte.ts`.
-->
<Dialog.Root bind:open={clearConfirmOpen}>
  <Dialog.Portal>
    <Dialog.Overlay />
    <Dialog.Content>
      <Dialog.Title>Delete all {clearCount}?</Dialog.Title>
      <Dialog.Description>
        Every object in the scene is removed. This cannot be undone.
      </Dialog.Description>

      <div class="mt-4 flex justify-end gap-2">
        <Button variant="ghost" size="sm" onclick={() => (clearConfirmOpen = false)}>
          Cancel
        </Button>
        <Button variant="destructive" size="sm" onclick={clearAll}>Delete</Button>
      </div>
    </Dialog.Content>
  </Dialog.Portal>
</Dialog.Root>

<!--
  The command tools, on their own row: the drawing group, then the transform
  group `4.6`'s verbs opened.

  `data-slot` still says `draw-toolbar`, the name `3.10` gave this row and
  `PLAN.d/3.10.md` cites — renaming an attribute nothing queries would cost a
  brief its reference and buy nothing.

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
  <!--
    One `{#each}` over the groups rather than a block of markup per group: how
    a command button looks, what it submits and when it is disabled are one
    decision each, and a second copy of them is how a group comes to be gated
    differently from its neighbour by an edit nobody made twice. The selection
    gate is the case in point: it is one term of the one `disabled`, keyed off
    the group's own `needsSelection`, so a verb added to `Transform` is a line
    in the table and nothing here (`4.13`).

    The separator is between the groups and not before each one, so the row
    still starts at its first label; `index` rather than a flag on the group,
    because "is this the first" is a fact about the list.
  -->
  {#each groups as group, index (group.label)}
    {#if index > 0}
      <Separator orientation="vertical" class="mx-1 !h-5" />
    {/if}

    <span class="text-muted-foreground mr-1 text-xs font-medium tracking-wide uppercase">
      {group.label}
    </span>

    {#each group.tools as tool (tool.command)}
      <Button
        variant="ghost"
        size="sm"
        class="font-mono"
        title={tool.title}
        disabled={!aurora.ready || !idle || (group.needsSelection && nothingSelected)}
        onclick={() => aurora.commandInput(tool.command)}
      >
        {tool.command}
      </Button>
    {/each}
  {/each}

  <div class="flex-1"></div>

  <span class="text-muted-foreground mr-1 text-xs font-medium tracking-wide uppercase">
    CPlane
  </span>

  <!--
    Closed while a command is running, for the command buttons' reason and one
    more: picking a frame submits three inputs, the last of which is Enter, so
    mid-command it would end whatever tool was asking. `state.svelte.ts` refuses
    the same case rather than trusting this gate.
  -->
  <select
    class="border-input focus-visible:border-ring focus-visible:ring-ring/50 h-7 rounded-md border bg-transparent px-2 font-mono text-sm outline-none focus-visible:ring-3 disabled:pointer-events-none disabled:opacity-50 dark:bg-input/30"
    value={cplaneValue}
    onchange={(event) => selectCPlane(event.currentTarget)}
    disabled={!aurora.ready || !idle}
    title="The construction plane new geometry is drawn on. Levels are named planes; World is the ground XY frame."
    aria-label="Active construction plane"
  >
    <!--
      The frame the document cannot name — three picked points, an object's
      face — is shown and not offered: there is nothing to submit for it, since
      the command that made it took picks rather than a name. Present only while
      it is the active one, so the list is otherwise exactly what can be chosen.
    -->
    {#if cplaneValue === CUSTOM_OPTION}
      <option value={CUSTOM_OPTION} disabled>{aurora.cplane?.label ?? "Custom"}</option>
    {/if}
    <option value={WORLD_OPTION}>World</option>
    {#each aurora.cplanes as plane, index (index)}
      <option value={String(index)}>{plane.label}</option>
    {/each}
  </select>
</div>
