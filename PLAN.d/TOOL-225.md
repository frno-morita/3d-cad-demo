### TOOL-225 -- ExtrudeCrv tooltip accuracy: Toolbar.svelte:74 titles the button 'Extrude the last curve drawn by a distance' while the command accepts a selection -- tooltip-as-documentation must not contradict the command it launches. One string: 'Extrude the selected curve, or the last one drawn' (eval panel 2026-08-14, usability T-N4) … done 2026-08-15

Filed by aurora.20260814-211647-f69 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** Toolbar.svelte:74 titles the button 'Extrude the last curve drawn by a distance' while the command accepts a selection (the discrepancy the 2026-08-14 chair flagged: tooltip-as-documentation contradicting the command it launches). One string.

**What done looks like.** The tooltip reads 'Extrude the selected curve, or the last one drawn' (or equivalent covering both routes).

**What it must not do.** Tooltip only -- ExtrudeCrv's select-first click-parity prompt is a separate, deliberate row (do not grow this one into it).

**The extension it leaves room for (D12).** None; the simpler design wins.
