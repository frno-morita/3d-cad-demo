<script lang="ts">
  import ObjectPanel from "./ObjectPanel.svelte";
  import Toolbar from "./Toolbar.svelte";
  import Viewport from "./Viewport.svelte";
</script>

<div class="flex h-screen w-screen flex-col overflow-hidden">
  <Toolbar />
  <main class="flex min-h-0 flex-1">
    <div class="min-w-0 flex-1">
      <Viewport />
    </div>
    <ObjectPanel />
  </main>
</div>
