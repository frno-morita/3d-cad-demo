### TOOL-331 -- Persistent display-unit readout and picker beside the corner grid legend: an architect checking metres-vs-millimetres before sending a file has only the legend 'grid 1 m / 10 m' (Viewport.svelte:576) and the type-only Units command; displayUnit/displayUnitScale mirrors already exist (state.svelte.ts:1254). Placement settled by the user 2026-08-16 (IDEA-278): Viewport, beside the grid legend.

Filed by evalmenu.20260816-114340-48f on 2026-08-16 via `task.sh file` (TOOL-98).
Proposed by the Architect-seat usability member of the 2026-08-16 General evaluation panel.

**The evidence.** `displayUnit`/`displayUnitScale` live in state
(state.svelte.ts:1254-1255, re-read :3331-3332) and the command line shows the
prompt unit (CommandLine.svelte:331), but the only PERSISTENT scale cue is the
corner legend "grid 1 m / 10 m" (Viewport.svelte:576) and the `Units` command
is type-only (crate/src/command/registry.rs:382). An architect checking "is
this metres or millimetres" before sending a file has no persistent readout.
The usability panel ranked this the #2 first-hour gap.

**What done looks like.** A persistent unit readout in the chrome that always
shows the current display unit, plus a picker (or click-through to the existing
Units flow) that changes it through the existing `displayUnit`/`displayUnitScale`
mirrors. The readout updates when the Units command changes the unit. Chrome
only. **Placement settled by the user 2026-08-16 (IDEA-278):** the Viewport
corner legend, beside `grid 1 m / 10 m` — the draw-time gaze, and no CPlane
control exists in the tree for the panel's original anchor to name.

**What it must not do.** Do not change the kernel's unit model (1 unit = 1
metre, invariant 5) — this is display-unit chrome over existing mirrors. No new
per-frame JS/WASM traffic (invariant 6): the readout reads existing state. Do
not duplicate the corner grid legend; complement it.

**The extension it leaves room for (D12).** None — chrome over existing state;
the simpler design wins.
