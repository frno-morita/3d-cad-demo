<script lang="ts">
  import FileDown from "@lucide/svelte/icons/file-down";
  import FilePlus from "@lucide/svelte/icons/file-plus";
  import FolderOpen from "@lucide/svelte/icons/folder-open";
  import Save from "@lucide/svelte/icons/save";
  import Share from "@lucide/svelte/icons/share";

  import { aurora, MODEL_EXPORTS } from "$lib/aurora/state.svelte";
  import { Button } from "$lib/components/ui/button";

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
  // `dropdown-menu`, `dialog`, `select` and `popover` primitives — what is
  // missing is the styled wrapper over one, which is ordinary chrome work with
  // no install. Left uncorrected the sentence decides UI shape twice over on a
  // false premise (`F4b`'s three buttons, and the paragraph below).
  //
  // Export is five more buttons (`F4b`, DXF from `F5b`, IFC from `F6b`), for
  // the same reason and with one extra: the alternative to a submenu is a
  // dialog asking which format, and there is no dialog component here either.
  // Narrow buttons under one icon say the same thing in one click instead of
  // two. They are labelled by format rather than "Export…" because the format
  // is the whole of the decision — the receiving tool has already named it.
  //
  // The absent dialog is why DXF exports on its defaults: its two options
  // (which fact names a layer, local or site coordinates) are arguments the
  // core takes and `state.svelte.ts` fills in, so a real options dialog goes in
  // front of this button without anything below the chrome changing. Per class
  // and site coordinates are therefore not reachable from the UI yet.
  //
  // IFC (`F6b`) does not join that wait: its writer takes no options at all,
  // and the one value it needs — the document identity its GlobalIds derive
  // from — is the core's own header rather than anything to ask the user for.
  // The refusal it can throw ("save it to mint one") is the same
  // `aurora.fileError` sentence every other file action reports below.
  //
  // Import is still deliberately absent from these buttons: the mesh formats
  // are lossy by construction and have no reader (`persist::export`'s header
  // says why). DXF is the exception in the making — `persist::import` has a
  // reader and `F7a` is the row that gives it a door — and it will not be one
  // of these, because reading a plan back is an authoring action rather than a
  // file drop.
  //
  // The list comes from `MODEL_EXPORTS` rather than being spelled out here, so
  // a button cannot come to offer a format the core does not write.

  // The document's name, with the standard "unsaved changes" marker beside it.
  // A dot rather than an asterisk in the name itself: the name is what the file
  // is called, and editing it to say something else is how two things come to
  // claim to be the file name.
  const label = $derived(aurora.fileName);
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
    title={aurora.modified ? `${label} — unsaved changes` : label}
  >
    {label}{aurora.modified ? " •" : ""}
  </span>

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
  {/if}
</div>
