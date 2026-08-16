<script lang="ts">
  import { Popover, RadioGroup } from "bits-ui";
  import FileDown from "@lucide/svelte/icons/file-down";
  import FileInput from "@lucide/svelte/icons/file-input";
  import FilePlus from "@lucide/svelte/icons/file-plus";
  import FolderOpen from "@lucide/svelte/icons/folder-open";
  import History from "@lucide/svelte/icons/history";
  import Mountain from "@lucide/svelte/icons/mountain";
  import Save from "@lucide/svelte/icons/save";
  import Share from "@lucide/svelte/icons/share";

  import { aurora, MODEL_EXPORTS, type DxfOptions, type IfcOptions } from "$lib/aurora/state.svelte";
  import { Button } from "$lib/components/ui/button";
  import * as Dialog from "$lib/components/ui/dialog";
  import { Label } from "$lib/components/ui/label";

  // New / Open / Save / Save As, as four buttons rather than a dropdown.
  //
  // PERSISTENCE.md §5 describes a File *group* in the toolbar, and a real menu
  // needs a dropdown-menu component this repo has not written yet: there is no
  // wrapper for one under `components/ui/`, which holds eight (button, card,
  // input, label, separator, toggle, toggle-group, tooltip). So the group is
  // four buttons today, and the row that writes that component turns them into
  // a menu without changing anything below this file: every call here is one
  // method on `aurora`.
  //
  // **Corrected by `F5b`, 2026-08-09:** this comment used to say that adding a
  // dropdown "means fetching a package, which D22 does not allow". It does not.
  // `bits-ui` is already a pinned devDependency and its installed tree carries
  // `dropdown-menu`, `dialog`, `select` and `popover` primitives — the styled
  // wrapper over one is ordinary chrome work with no install (the dialog got
  // its own under `components/ui/dialog/` in `TOOL-219`). Left uncorrected the
  // sentence decides UI shape twice over on a false premise (`F4b`'s three
  // buttons, and the paragraph below).
  //
  // Export is five more buttons (`F4b`, DXF from `F5b`, IFC from `F6b`), for
  // the same reason: the alternative to a submenu is a dialog asking which
  // format, and a format picker adds a click to every export instead of the
  // one that wants something. Narrow buttons under one icon say the same
  // thing in one click instead of two. They are labelled by format rather
  // than "Export…" because the format is the whole of the decision — the
  // receiving tool has already named it.
  //
  // DXF is one of two exports that ask something (`TOOL-210`): its two
  // options (which fact names a layer, local or site coordinates) are
  // arguments the core takes, so the button opens the dialog below instead of
  // a picker, and `state.svelte.ts` holds the confirmed set. The dialog's
  // chrome is `components/ui/dialog/` (`TOOL-219`); its content is composed
  // here, because what the dialog *does* is this row's, not the wrapper's.
  //
  // IFC joined that wait in `TOOL-283`: its writer takes the layer policy as
  // an argument, which TOOL-227 added precisely so a dialog replaces the
  // constant — one radio group, the same choreography as DXF's. The one other
  // value it needs — the document identity its GlobalIds derive from — is the
  // core's own header rather than anything to ask the user for, and the
  // refusal it can throw ("save it to mint one") is the same
  // `aurora.fileError` sentence every other file action reports below.
  //
  // Import is one button and it is **not** in that group (`F7a`). The mesh
  // formats are lossy by construction and have no reader at all
  // (`persist::export`'s header says why), so DXF is the only format that goes
  // in either direction — and putting it under the Share icon beside five
  // buttons that all write a file would make the one that reads one look like a
  // sixth export. It sits with New/Open/Save because that is what it is: an
  // authoring action on the open document, which is also the one thing that
  // separates it from Open — nothing is replaced, so it asks about no unsaved
  // work.
  //
  // What it brings in is *linework*, and the button says so rather than saying
  // "Import": a user who expects walls back out of a DXF has been told before
  // they press it, not after.
  //
  // The list comes from `MODEL_EXPORTS` rather than being spelled out here, so
  // a button cannot come to offer a format the core does not write.

  // The document's name, with the standard "unsaved changes" marker beside it.
  // A dot rather than an asterisk in the name itself: the name is what the file
  // is called, and editing it to say something else is how two things come to
  // claim to be the file name.
  const label = $derived(aurora.fileName);

  // The lineage browser (`F8`): the saves and autosaves the store holds for
  // this document, as a chain behind one History button.
  //
  // The button is disabled exactly when the answer could not exist — no core,
  // a file operation in flight — and the popover re-reads the chain as it
  // opens rather than trusting a mirror refreshed on writes alone, because
  // another tab's retention can have emptied it since. Empty and unavailable
  // are different sentences: "no history kept" is the truth of a document
  // whose store is empty, "unavailable" the truth of one whose store this
  // browser cannot provide.
  //
  // A revision opens **read-only** — the banner below the toolbar says which
  // one, and the mutating doors in `state.svelte.ts` are shut while it is up
  // — and restores as a **new** revision on top of the chain. Nothing here
  // overwrites an old one, which is why there is no confirm on either action:
  // both are themselves recoverable from the same list.
  let lineageOpen = $state(false);

  function when(ms: number): string {
    return ms > 0 ? new Date(ms).toLocaleString() : "time unknown";
  }

  // The DXF options dialog's draft (`TOOL-210`): the answers as the radios
  // currently have them, re-seeded from the last confirmed set every time the
  // dialog opens — so a cancel changes nothing, and re-opening starts from
  // what was last exported rather than from a cancelled edit.
  //
  // The dialog itself is composed from the styled wrapper under
  // `components/ui/dialog/` (`TOOL-219`): the wrapper owns the overlay,
  // positioning and chrome classes; what happens inside it — the two radio
  // groups, the disabled-with-reason site option, the confirm — stays here,
  // because that is TOOL-210's content, not the wrapper's.
  let dxfDraft = $state<DxfOptions>({ layers: "PerLevel", coordinates: "Local" });

  // The IFC options dialog's draft (`TOOL-283`): `dxfDraft`'s twin for the
  // one question IFC asks — which fact names a presentation layer. Re-seeded
  // from the last confirmed set every time the dialog opens, so a cancel
  // changes nothing.
  let ifcDraft = $state<IfcOptions>({ layers: "PerLevel" });
</script>

<div class="flex min-w-0 items-center gap-1">
  <Button
    variant="ghost"
    size="sm"
    title="Start a new document"
    disabled={!aurora.ready || aurora.fileBusy}
    onclick={() => aurora.newDocument()}
  >
    <FilePlus />
    New
  </Button>

  <Button
    variant="ghost"
    size="sm"
    title="Open an .aurora document"
    disabled={!aurora.ready || aurora.fileBusy}
    onclick={() => aurora.openDocument()}
  >
    <FolderOpen />
    Open
  </Button>

  <Button
    variant="ghost"
    size="sm"
    title="Save this document"
    disabled={!aurora.ready || aurora.fileBusy}
    onclick={() => aurora.saveDocument()}
  >
    <Save />
    Save
  </Button>

  <Button
    variant="ghost"
    size="sm"
    title="Save this document under a new name"
    disabled={!aurora.ready || aurora.fileBusy}
    onclick={() => aurora.saveDocumentAs()}
  >
    <FileDown />
    Save As
  </Button>

  <Button
    variant="ghost"
    size="sm"
    title="Import a DXF drawing's linework into this document, to trace over"
    disabled={!aurora.ready || aurora.fileBusy}
    onclick={() => aurora.importDocument()}
  >
    <FileInput />
    Import DXF
  </Button>

  <!--
    Terrain import (`TOOL-161`): not another export, and not linework — a DEM
    off the user's disk becomes a Site solid through the core's `ImportTerrain`
    command, whose window and datum questions the user answers in the ordinary
    command line. It sits beside Import DXF because that is what it is: an
    authoring action on the open document. What it brings in is the *ground*,
    and the button says so — a user who expects a mesh import has been told
    before they press it that this reads an elevation grid.
  -->
  <Button
    variant="ghost"
    size="sm"
    title="Import an Esri ASCII grid DEM (.asc) as the site's terrain"
    disabled={!aurora.ready || aurora.fileBusy}
    onclick={() => aurora.importTerrain()}
  >
    <Mountain />
    Import Terrain
  </Button>

  <!--
    The lineage browser (`F8`). One button, one panel: the document's saves
    and autosaves as the chain the store holds, with two actions per row —
    look at it (read-only), or make it current as a new revision. The chain is
    re-read as the panel opens; see `state.svelte.ts` for the read-only
    contract the Open button enters into.
  -->
  <Popover.Root
    bind:open={lineageOpen}
    onOpenChange={(open) => {
      if (open) aurora.refreshLineage();
    }}
  >
    <Popover.Trigger
      disabled={!aurora.ready || aurora.fileBusy}
      title="Browse this document's saved revisions"
      class="inline-flex h-8 items-center gap-1.5 rounded-md px-3 text-sm font-medium hover:bg-accent hover:text-accent-foreground disabled:pointer-events-none disabled:opacity-50"
    >
      <History class="size-4" aria-hidden="true" />
      History
    </Popover.Trigger>
    <Popover.Portal>
      <Popover.Content
        side="bottom"
        align="start"
        sideOffset={4}
        class="border-border bg-popover text-popover-foreground z-50 max-h-96 w-80 overflow-y-auto rounded-md border p-2 shadow-md"
      >
        {#if aurora.lineage === null}
          <p class="text-muted-foreground px-2 py-3 text-xs">
            Revision history is unavailable: this browser provides no document store.
          </p>
        {:else if aurora.lineage.length === 0}
          <p class="text-muted-foreground px-2 py-3 text-xs">
            No history kept yet. Autosaves appear here as the document is edited.
          </p>
        {:else}
          <ol class="flex flex-col">
            {#each aurora.lineage as node (node.info.revision)}
              <li style:padding-left="{node.depth * 0.75}rem">
                <div class="flex items-center gap-2 rounded px-2 py-1.5 text-xs">
                  <span class="min-w-0 flex-1">
                    <span class="font-medium">
                      r{node.info.revision}{node.info.kind === "save" ? " · save" : ""}
                    </span>
                    <span class="text-muted-foreground"> — {when(node.info.savedAt)}</span>
                    {#if node.brokenBelow}
                      <span class="text-muted-foreground block" title="Older revisions were evicted">
                        ⤫ older history evicted
                      </span>
                    {/if}
                  </span>
                  {#if aurora.viewingRevision === node.info.revision}
                    <span class="text-primary font-medium">viewing</span>
                  {:else}
                    <Button
                      variant="ghost"
                      size="sm"
                      class="h-6 px-2 text-xs"
                      title="Open this revision read-only"
                      onclick={() => {
                        lineageOpen = false;
                        void aurora.openRevision(node.info.revision);
                      }}
                    >
                      Open
                    </Button>
                    <Button
                      variant="ghost"
                      size="sm"
                      class="h-6 px-2 text-xs"
                      title="Make this revision current, as a new revision on top of the history"
                      onclick={() => {
                        lineageOpen = false;
                        void aurora.restoreRevision(node.info.revision);
                      }}
                    >
                      Restore
                    </Button>
                  {/if}
                </div>
              </li>
            {/each}
          </ol>
        {/if}
      </Popover.Content>
    </Popover.Portal>
  </Popover.Root>

  <!--
    The export group, marked by one icon rather than by a repeated word: five
    buttons reading "Export IFC / Export glTF / …" spend the toolbar's width
    saying the same thing five times.

    `title` on the wrapper as well as on each button, so the icon is not a
    mystery to a pointer that lands on it. Each button's own `title` is where
    the difference lives, and it is load-bearing at both ends of the row: IFC
    is the only one that exports the building rather than its surfaces, and DXF
    the only one that exports a 2D plan rather than the model.
  -->
  <span class="ml-1 flex items-center gap-1" title="Export the model for another tool">
    <Share class="text-muted-foreground size-3.5" aria-hidden="true" />
    {#each MODEL_EXPORTS as format (format.label)}
      <Button
        variant="ghost"
        size="sm"
        title={format.title}
        disabled={!aurora.ready || aurora.fileBusy}
        onclick={() => aurora.exportModel(format)}
      >
        {format.label}
      </Button>
    {/each}
  </span>

  <span
    class="text-muted-foreground ml-1 max-w-40 truncate font-mono text-xs"
    title={aurora.modified && aurora.viewingRevision === null
      ? `${label} — unsaved changes`
      : label}
  >
    {label}{aurora.modified && aurora.viewingRevision === null ? " •" : ""}
  </span>

  <!--
    The DXF options dialog (`TOOL-210`). `aurora.dxfDialog` holds the entry
    waiting on it — DXF is the only format that sets the field, so its
    non-null is the open state. Two radio groups, site coordinates disabled
    with the reason shown when the document carries no georeference (the
    mirror re-reads on every document change, so the hint is the truth of
    this document). The chrome is `components/ui/dialog/`'s (`TOOL-219`);
    only the content lives here.
  -->
  <Dialog.Root
    open={aurora.dxfDialog !== null}
    onOpenChange={(open) => {
      if (open) dxfDraft = { ...aurora.dxfOptions };
      else aurora.cancelDxfOptions();
    }}
  >
    <Dialog.Portal>
      <Dialog.Overlay />
      <Dialog.Content>
        <Dialog.Title>DXF export options</Dialog.Title>
        <Dialog.Description>
          The plan as a consultant opens it: which fact names a layer, and whose
          coordinates the file is measured in.
        </Dialog.Description>

        <div class="mt-3 flex flex-col gap-1.5">
          <Label class="text-xs font-medium">Layers</Label>
          <RadioGroup.Root bind:value={dxfDraft.layers} class="flex flex-col gap-1">
            <div class="flex items-center gap-2">
              <RadioGroup.Item
                value="PerLevel"
                id="dxf-layers-level"
                class="border-border data-[state=checked]:border-primary data-[state=checked]:bg-primary/10 size-3.5 rounded-full border"
              />
              <Label for="dxf-layers-level" class="text-xs font-normal"
                >One layer per level</Label
              >
            </div>
            <div class="flex items-center gap-2">
              <RadioGroup.Item
                value="PerClass"
                id="dxf-layers-class"
                class="border-border data-[state=checked]:border-primary data-[state=checked]:bg-primary/10 size-3.5 rounded-full border"
              />
              <Label for="dxf-layers-class" class="text-xs font-normal"
                >One layer per element class</Label
              >
            </div>
          </RadioGroup.Root>
        </div>

        <div class="mt-3 flex flex-col gap-1.5">
          <Label class="text-xs font-medium">Coordinates</Label>
          <RadioGroup.Root bind:value={dxfDraft.coordinates} class="flex flex-col gap-1">
            <div class="flex items-center gap-2">
              <RadioGroup.Item
                value="Local"
                id="dxf-coords-local"
                class="border-border data-[state=checked]:border-primary data-[state=checked]:bg-primary/10 size-3.5 rounded-full border"
              />
              <Label for="dxf-coords-local" class="text-xs font-normal"
                >Local — metres from the document origin</Label
              >
            </div>
            <div class="flex items-center gap-2">
              <RadioGroup.Item
                value="Site"
                id="dxf-coords-site"
                disabled={!aurora.georeferenced}
                class="border-border data-[state=checked]:border-primary data-[state=checked]:bg-primary/10 size-3.5 rounded-full border disabled:opacity-50"
              />
              <Label
                for="dxf-coords-site"
                class="text-xs font-normal {!aurora.georeferenced
                  ? 'text-muted-foreground'
                  : ''}"
              >
                Site — projected through the georeference
                {#if !aurora.georeferenced}
                  <span class="text-muted-foreground block"
                    >No georeference set — place the site first</span
                  >
                {/if}
              </Label>
            </div>
          </RadioGroup.Root>
        </div>

        <div class="mt-4 flex justify-end gap-2">
          <Button variant="ghost" size="sm" onclick={() => aurora.cancelDxfOptions()}>
            Cancel
          </Button>
          <Button size="sm" onclick={() => void aurora.confirmDxfOptions(dxfDraft)}>
            Export
          </Button>
        </div>
      </Dialog.Content>
    </Dialog.Portal>
  </Dialog.Root>

  <!--
    The IFC options dialog (`TOOL-283`). `aurora.ifcDialog` holds the entry
    waiting on it — IFC and DXF are the only formats that set their fields,
    so its non-null is the open state. One radio group: which fact names a
    presentation layer (the DXF dialog's Layers half; IFC has no coordinates
    question). The chrome is `components/ui/dialog/`'s (`TOOL-219`); only the
    content lives here.
  -->
  <Dialog.Root
    open={aurora.ifcDialog !== null}
    onOpenChange={(open) => {
      if (open) ifcDraft = { ...aurora.ifcOptions };
      else aurora.cancelIfcOptions();
    }}
  >
    <Dialog.Portal>
      <Dialog.Overlay />
      <Dialog.Content>
        <Dialog.Title>IFC export options</Dialog.Title>
        <Dialog.Description>
          The building as a consultant filters it: which fact groups elements
          into presentation layers.
        </Dialog.Description>

        <div class="mt-3 flex flex-col gap-1.5">
          <Label class="text-xs font-medium">Layers</Label>
          <RadioGroup.Root bind:value={ifcDraft.layers} class="flex flex-col gap-1">
            <div class="flex items-center gap-2">
              <RadioGroup.Item
                value="PerLevel"
                id="ifc-layers-level"
                class="border-border data-[state=checked]:border-primary data-[state=checked]:bg-primary/10 size-3.5 rounded-full border"
              />
              <Label for="ifc-layers-level" class="text-xs font-normal"
                >One layer per level</Label
              >
            </div>
            <div class="flex items-center gap-2">
              <RadioGroup.Item
                value="PerClass"
                id="ifc-layers-class"
                class="border-border data-[state=checked]:border-primary data-[state=checked]:bg-primary/10 size-3.5 rounded-full border"
              />
              <Label for="ifc-layers-class" class="text-xs font-normal"
                >One layer per element class</Label
              >
            </div>
          </RadioGroup.Root>
        </div>

        <div class="mt-4 flex justify-end gap-2">
          <Button variant="ghost" size="sm" onclick={() => aurora.cancelIfcOptions()}>
            Cancel
          </Button>
          <Button size="sm" onclick={() => void aurora.confirmIfcOptions(ifcDraft)}>
            Export
          </Button>
        </div>
      </Dialog.Content>
    </Dialog.Portal>
  </Dialog.Root>

  {#if aurora.viewingRevision !== null}
    <!--
      The read-only banner (`F8`): which revision is on screen, that it
      cannot be saved over anything, and the way back. The mutating doors are
      shut in `state.svelte.ts`; this is what says so, so a greyed Save reads
      as the copy's rule rather than as a broken button.
    -->
    <span
      class="bg-muted text-muted-foreground ml-1 flex items-center gap-2 rounded px-2 py-1 text-xs"
    >
      Viewing r{aurora.viewingRevision} — read-only
      <button
        class="text-foreground font-medium underline underline-offset-2"
        title="Return to the current revision"
        onclick={() => void aurora.closeRevision()}
      >
        Back to current
      </button>
    </span>
  {/if}

  {#if aurora.fileError}
    <!--
      Shown, not swallowed: the core's refusals are sentences written for
      somebody whose file did not open, and the useful one ("this file was
      written by a newer Aurora") is the one a generic message would hide. The
      toolbar is narrow, so the full text is the `title` and the console has it
      too.
    -->
    <span class="text-destructive max-w-64 truncate text-xs" title={aurora.fileError}>
      {aurora.fileError}
    </span>
  {:else if aurora.fileNotice}
    <!--
      An import's record (`F7a`), in the ordinary text colour: what arrived,
      what the file declared, and what was left behind. Not a failure, so not
      destructive — but shown in the same place and truncated the same way,
      because it is the same kind of thing (the last file action, reporting
      itself) and the full sentence is in the `title` for a pointer that stops
      on it.

      `:else if`, so a refusal is never displaced by a record of an earlier
      success: both are cleared at the start of every file operation, so at most
      one of them describes the last one, and the error is the one to keep.
    -->
    <span class="text-muted-foreground max-w-64 truncate text-xs" title={aurora.fileNotice}>
      {aurora.fileNotice}
    </span>
  {/if}
</div>
