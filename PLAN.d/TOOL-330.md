### TOOL-330 -- Visible undo/redo buttons in the toolbar with disabled-reason readout: the single most-used safety net is keyboard-only (AppShell.svelte:70-86) with no affordance anywhere; aurora.undo()/redo() calls already exist

Filed by evalmenu.20260816-114340-48f on 2026-08-16 via `task.sh file` (TOOL-98).
Proposed by the Architect-seat usability member of the 2026-08-16 General evaluation panel.

**The evidence.** Undo/redo exist only as keyboard chords (Ctrl+Z /
Ctrl+Shift+Z / Ctrl+Y, AppShell.svelte:70-86). The toolbar's own comment says
"the toolbar is a set of shortcuts into it" (AppShell.svelte:279), yet undo —
the single most-used safety net for a new user mid-mistake — has no button and
no "you can undo" affordance anywhere in the chrome. The usability panel ranked
this the #1 first-hour gap: a first-hour user who mis-draws and does not know
Ctrl+Z is stranded. The `aurora.undo()`/`redo()` calls already exist
(AppShell.svelte:83-84), so the row is chrome-only.

**What done looks like.** Toolbar.svelte carries undo and redo buttons that
call the existing paths, render disabled-with-reason when the respective
history is empty (the chrome's established pattern — every toggle reads back
from core, disabled states carry reasons), and sit in the toolbar's existing
visual order without disturbing it. A new user can discover undo without the
keyboard.

**What it must not do.** Do not add per-frame JS/WASM traffic (invariant 6):
the disabled state must come from state the boundary already publishes (or a
value updated on command completion, not per frame). Do not restructure the
toolbar or touch the keyboard chords. Chrome only — no kernel change.

**The extension it leaves room for (D12).** None — chrome wiring over an
existing API; the simpler design wins.
