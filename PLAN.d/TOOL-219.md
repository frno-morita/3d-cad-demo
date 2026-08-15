### TOOL-219 -- Styled bits-ui dialog wrapper under components/ui/: bits-ui dialog is pinned (package.json:33, FileMenu.svelte:26-30 names the wrapper as missing) and only the styled component is absent -- TOOL-210's DXF options dialog is two toggles and a confirm once this exists, and any future format-with-options should not re-derive it. Options remembered per-session in state.svelte.ts, NOT persisted (persistence is a second decision); PlanCoordinates.Site on an un-georeferenced document surfaces as disabled-with-reason in the dialog, not a post-hoc error (export.rs:189-191) (eval panel 2026-08-14, usability P8-enabler/T-N5) ... done 2026-08-15

Filed by aurora.20260814-211647-f69 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** bits-ui's dialog primitive is pinned (package.json:33; FileMenu.svelte:26-30 names the styled wrapper as the missing piece). TOOL-210 (DXF export options) is 'two toggles and a confirm' once the wrapper exists; its boundary is already designed for the swap (export.rs:170-183 records PERSISTENCE.md's at-export-time choice; state.svelte.ts:755-759's closure is built for it). PlanCoordinates.Site throws NotGeoreferenced on an un-georeferenced document (export.rs:189-191) -- a dialog must surface that as disabled-with-reason, not a post-hoc error. The panel's chrome seat rejected the settings-pane shape: the choice is per-export intent, and there is no settings surface in the app at all today (building one to host a single dialog's content is new furniture).

**What done looks like.** A styled components/ui/dialog wrapper exists matching the app's ui component conventions; TOOL-210's row can consume it without further chrome plumbing. Options state lives per-session in state.svelte.ts (NOT persisted -- persistence is a second decision, stated in the consuming row).

**What it must not do.** The wrapper only: this row does NOT build TOOL-210's dialog itself (that row owns FileMenu.svelte + state.svelte.ts for the options). No settings/preferences pane. No persistence of the options across sessions.

**The extension it leaves room for (D12).** Any future format-with-options (glTF, IFC export options) consumes the same wrapper -- that is the D12 reason for filing the wrapper separately rather than inside TOOL-210.
