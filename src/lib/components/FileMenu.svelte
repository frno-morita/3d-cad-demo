<script lang="ts">
  import FileDown from "@lucide/svelte/icons/file-down";
  import FilePlus from "@lucide/svelte/icons/file-plus";
  import FolderOpen from "@lucide/svelte/icons/folder-open";
  import Save from "@lucide/svelte/icons/save";
  import Share from "@lucide/svelte/icons/share";

  import { aurora, MESH_EXPORTS } from "$lib/aurora/state.svelte";
  import { Button } from "$lib/components/ui/button";

  // New / Open / Save / Save As, as four buttons rather than a dropdown.
  //
  // PERSISTENCE.md §5 describes a File *group* in the toolbar, and a real menu
  // needs a dropdown-menu primitive the shadcn/bits-ui stack in this repo does
  // not have yet. Adding one means fetching a package, which D22 does not allow
  // for chrome polish — so the group is four buttons today, and the row that
  // lands the primitive turns them into a menu without changing anything below
  // this file: every call here is one method on `aurora`.
  //
  // Export is three more of them (`F4b`), for the same reason and with one
  // extra: the alternative to a submenu is a dialog asking which format, and
  // the chrome has no dialog primitive either. Three narrow buttons under one
  // icon says the same thing in one click instead of two. They are labelled by
  // format rather than "Export…" because the format is the whole of the
  // decision — the receiving tool has already named it.
  //
  // Import is still deliberately absent, and stays so: these formats are lossy
  // by construction and none of them has a reader (`persist::export`'s header
  // says why). A button that opens a picker for a file nothing can read is
  // worse than no button.
  //
  // The list comes from `MESH_EXPORTS` rather than being spelled out here, so a
  // button cannot come to offer a format the core does not write.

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
    The export group, marked by one icon rather than by a repeated word: three
    buttons reading "Export glTF / Export OBJ / Export STL" spend the toolbar's
    width saying the same thing three times.

    `title` on the wrapper as well as on each button, so the icon is not a
    mystery to a pointer that lands on it.
  -->
  <span class="ml-1 flex items-center gap-1" title="Export the model for another tool">
    <Share class="text-muted-foreground size-3.5" aria-hidden="true" />
    {#each MESH_EXPORTS as mesh (mesh.label)}
      <Button
        variant="ghost"
        size="sm"
        title={mesh.title}
        disabled={!aurora.ready || aurora.fileBusy}
        onclick={() => aurora.exportModel(mesh)}
      >
        {mesh.label}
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
