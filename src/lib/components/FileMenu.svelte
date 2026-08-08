<script lang="ts">
  import FileDown from "@lucide/svelte/icons/file-down";
  import FilePlus from "@lucide/svelte/icons/file-plus";
  import FolderOpen from "@lucide/svelte/icons/folder-open";
  import Save from "@lucide/svelte/icons/save";

  import { aurora } from "$lib/aurora/state.svelte";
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
  // Import and Export are deliberately absent. `F4`–`F7` own those formats, and
  // a button that opens a picker for a format nothing can read is worse than no
  // button.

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
