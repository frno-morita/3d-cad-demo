<script lang="ts">
  import CommandLine from "./CommandLine.svelte";
  import ObjectPanel from "./ObjectPanel.svelte";
  import Toolbar from "./Toolbar.svelte";
  import Viewport from "./Viewport.svelte";
</script>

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
</div>
