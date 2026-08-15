### TOOL-276 -- Re-price the terrain import retained-set estimate for TOOL-226: a heightfield no longer retains a PickMesh soup (24*V+12*T over the kept walk) or its PickBoundsCache (48 B/tri), so estimate_retained_import over-refuses at the 3 GiB ceiling -- imports that now fit are turned away at the typed Stride= prompt

Filed by zephyr.20260815-160225-ae1 on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** TOOL-213's retained-set guard
(`crate/src/persist/mod.rs#estimate_retained_import`, and the callers in
`persist/import/mod.rs` / `dem.rs` that gate the typed `Stride=` answer and
the no-stride routes) prices a heightfield import's kept set as: grid ×3,
the stride-1 display set (flat shell + `GridMesh` + f64 `PickMesh`,
96·V + 36·T), and the `PickBoundsCache` (48 B/tri under TOOL-208's cap).
TOOL-226 (done 2026-08-15) deleted the last two for heightfields: a
heightfield's pick geometry is now a `GridPick` — the `Arc`-shared
`Heightfield` itself, already counted in the grid ×3 — walked by
`crate/src/pick.rs#ray_heightfield_grid`, and `GpuMesh::pick` is `None` for
one, so no soup and no bounds cache are ever built. The estimate therefore
overstates the retained set by roughly the soup's share, and the guard
refuses imports (or pushes them to a coarser `Stride=`) that the post-226
heap would actually carry. The failure is fail-closed — the safe
direction — which is why it shipped; this row is the re-price.

**What done looks like.** `estimate_retained_import` charges what TOOL-226
actually retains for a heightfield (grid copies + the display `GridMesh`
vertex set + shared index buffers; no `PickMesh`, no `PickBoundsCache`),
and the guard's tests assert imports the new price admits at sizes the old
one refused — with the ceiling itself (`RETAINED_IMPORT_CEILING_BYTES`)
unchanged unless the re-price says otherwise in the commit message.

**What it must not do.** Does not touch the ceiling policy or D88's
warn-never-refuse stance below it — this is a price correction, not a
policy change. Does not re-introduce a per-triangle pick structure "for
estimation": the pick's cost model is the grid walk's, O(cells crossed)
per query with no retained triangles at all. Dep on TOOL-261 (BigTIFF,
same file) is ordering only.

**The extension it leaves room for (D12).** None named — the estimate
tracks what the display retains, and the simpler design (charge the real
retained set) wins.
