### TOOL-332 -- Route the Clear confirmation through the bits-ui dialog wrapper (TOOL-219, landed) instead of globalThis.confirm: the one destructive action uses a native browser confirm (Toolbar.svelte:228) one directory from the polished dialog primitive; the comment at Toolbar.svelte:203-209 still claims the chrome has none

Filed by evalmenu.20260816-114340-48f on 2026-08-16 via `task.sh file` (TOOL-98).
Proposed by the Architect-seat usability member of the 2026-08-16 General evaluation panel.

**The evidence.** Clear's guard is `globalThis.confirm` (Toolbar.svelte:228) —
a native browser dialog, visually and behaviourally inconsistent with the
bits-ui dialog wrapper TOOL-219 built one directory away
(src/lib/components/ui/dialog/) and which the DXF/IFC export dialogs already
compose (FileMenu.svelte:332-483). The comment at Toolbar.svelte:203-209
predates the wrapper and still claims "the chrome has no dialog primitive."
Ranked #4 on the usability panel's first-hour list.

**What done looks like.** Clear asks through the same ui/dialog wrapper the
export dialogs use, carrying the existing guarded count; the stale comment is
updated; Escape/confirm semantics match the other dialogs. Chrome only.

**What it must not do.** Do not change what Clear does or its guard condition —
only the prompt's presentation. Do not fork the dialog wrapper.

**The extension it leaves room for (D12).** None — a consistency fix; the
simpler design wins.
