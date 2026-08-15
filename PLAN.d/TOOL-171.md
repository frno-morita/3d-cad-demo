### TOOL-171 -- Add the Surface (place-on-terrain) toggle to the snap bar: one row in SNAP_KINDS beside the existing seven, wired through the existing setSnapKind/isSnapKind crossing TOOL-141 landed -- the mode is unreachable from the UI until this row lands ... done 2026-08-15

Filed by zodiacal.20260814-071602-e80 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** TOOL-141 (done 2026-08-14) landed the place-on-terrain mode
end to end in the core: `SnapKind::Surface`, the wasm mirror variant, and the
existing generic `setSnapKind`/`isSnapKind` crossing in
`crate-wasm/src/wasm_api/pointer.rs`. The snap bar in
`src/lib/aurora/state.svelte.ts` (`SNAP_KINDS`, ~line 170) is data-driven —
seven rows today, rendered by `SnapBar.svelte` — and has no eighth row, so the
mode is reachable only from the browser console
(`aurora.setSnapKind(SnapKind.Surface, true)`), not from the UI.

**What done looks like.** One added entry in `SNAP_KINDS`:
`{ kind: SnapKind.Surface, label: "Surf", title: "Place points on the terrain surface" }`
(label/title at the claimer's discretion). With it on and a terrain Site in
the document, a free click in a plan view resolves to the ground; with it off
(the shipped default), the CPlane answers exactly as before. `pnpm typecheck`
passes; no other chrome file changes.

**What it must not do.** Not a settings page, not a keyboard shortcut, not a
mode label in the status bar — one snap-bar row, matching the existing seven.
The deps (`TOOL-156`, `TOOL-161`) are ordering edges over the same file, not
functional ones: the row is one additive line whoever lands it first.

**The extension it leaves room for (D12).** None — the chrome is a flat list
and the core's kind set is the extension point; a future kind lands the same
way (one row). No simpler design exists.
