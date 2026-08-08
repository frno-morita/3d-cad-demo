<script lang="ts">
  import Box from "@lucide/svelte/icons/box";
  import Maximize from "@lucide/svelte/icons/maximize";
  import Trash2 from "@lucide/svelte/icons/trash-2";

  import { aurora, Projection, StandardView } from "$lib/aurora/state.svelte";
  import { Button } from "$lib/components/ui/button";
  import { Separator } from "$lib/components/ui/separator";
  import * as ToggleGroup from "$lib/components/ui/toggle-group";
  import FileMenu from "./FileMenu.svelte";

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
    title="Remove every object from the scene"
    disabled={!aurora.ready || aurora.objects.length === 0}
    onclick={() => aurora.clear()}
  >
    <Trash2 />
    Clear
  </Button>
</header>
