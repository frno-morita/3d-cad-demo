<script lang="ts">
  import { aurora } from "$lib/aurora/state.svelte";
  import type { QuantityRow } from "../../../pkg/aurora.js";

  // -------------------------------------------------------------------------
  // The Schedule panel (TOOL-156): the first surface that reads a measurement
  // back from the semantic model (D6). Read-only by the row's own brief — no
  // edit-in-table. The numbers come from the solid (divergence-theorem exact,
  // not mesh sums), grouped by class and level, refreshed on every model
  // change; "how many m² of facade, m³ of concrete, per storey" is the
  // question every project asks and the one this panel answers.
  //
  // **The panel renders; it does not compute.** The grouping, the halving
  // rule, the opening measure and the unit-typed values are the engine's
  // (`model::quantities`); what this side adds is the presentation — the
  // table, the empty state, and the display-unit formatting, which is the one
  // conversion the chrome owns (`extentText`'s rule: metres cross the
  // boundary, the unit is applied here).
  // -------------------------------------------------------------------------

  /**
   * A magnitude in the document's display unit, with its unit suffix.
   *
   * `dimension` is the power of length (2 for an area, 3 for a volume), so an
   * area converts by the scale squared and a volume cubed — the same
   * dimension-aware conversion `PropertyValue::display_magnitude` makes in the
   * model, applied here because the row crosses as raw metres and the unit is
   * presentation. `scale` is metres per display unit.
   */
  function quantity(metres: number, dimension: 2 | 3, unit: string, scale: number): string {
    const value = metres / Math.pow(scale, dimension);
    const text = Math.abs(value) >= 100 ? value.toFixed(1) : value.toFixed(2);
    return `${text} ${unit}${dimension === 2 ? "²" : "³"}`;
  }

  /** A row's level label: the level's name, or the honest word for none. */
  function levelLabel(row: QuantityRow): string {
    return row.levelName ?? "Unassigned";
  }
</script>

<aside class="bg-card flex w-72 shrink-0 flex-col gap-3 border-l p-3">
  <div class="space-y-1">
    <div class="flex items-baseline justify-between">
      <h2 class="text-sm font-medium">Schedule</h2>
      <span class="text-muted-foreground font-mono text-xs">{aurora.schedule.length}</span>
    </div>
    {#if aurora.schedule.length === 0}
      <!--
        The empty state names the way in, as the Objects one does (`2.13`):
        the schedule measures what the document holds, so an empty document
        has no rows and the next move is a tool, not a control here.
      -->
      <p class="text-muted-foreground text-xs">
        Nothing to measure yet. Draw a wall or a box and its quantities appear here.
      </p>
    {:else}
      <!--
        One table, grouped by the engine's own `(class, level)` rows — the
        schedule's shape is the grouping, and re-deriving it here would be a
        second sum over the same floats. The wall column renders only where a
        row carries it (`wallNetArea` is `null` off Wall), so a slab table
        never shows a zero that is not a measurement.
      -->
      <table class="w-full text-xs">
        <thead>
          <tr class="text-muted-foreground border-b text-left text-[11px]">
            <th class="py-1 pr-2 font-medium">Class</th>
            <th class="py-1 pr-2 font-medium">Level</th>
            <th class="py-1 pr-2 text-right font-medium">Qty</th>
            <th class="py-1 pr-2 text-right font-medium">Volume</th>
            <th class="py-1 pr-2 text-right font-medium">Footprint</th>
            <th class="py-1 text-right font-medium">Wall net</th>
          </tr>
        </thead>
        <tbody>
          {#each aurora.schedule as row (row.classLabel + ":" + levelLabel(row))}
            <tr class="border-border/60 border-b last:border-0">
              <td class="py-1 pr-2 font-medium">{row.classLabel}</td>
              <td class="py-1 pr-2 {row.levelName === null ? 'text-muted-foreground italic' : ''}">
                {levelLabel(row)}
              </td>
              <td class="py-1 pr-2 text-right font-mono text-[11px]">{row.count}</td>
              <td class="py-1 pr-2 text-right font-mono text-[11px]">
                {quantity(row.volume, 3, aurora.displayUnit, aurora.displayUnitScale)}
              </td>
              <td class="py-1 pr-2 text-right font-mono text-[11px]">
                <!--
                  A space's plan extent IS Qto_SpaceBaseQuantities'
                  NetFloorArea (TOOL-453) — the most-demanded quantity in
                  practice — so the cell names the standard's word for it.
                  The number is the engine's same footprintArea.
                -->
                <span title={row.classLabel === "Space" ? "NetFloorArea (Qto_SpaceBaseQuantities)" : undefined}>
                  {quantity(row.footprintArea, 2, aurora.displayUnit, aurora.displayUnitScale)}
                </span>
              </td>
              <td class="py-1 text-right font-mono text-[11px]">
                {#if row.wallNetArea !== null}
                  {quantity(row.wallNetArea, 2, aurora.displayUnit, aurora.displayUnitScale)}
                {:else}
                  <span class="text-muted-foreground">—</span>
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  </div>
</aside>
