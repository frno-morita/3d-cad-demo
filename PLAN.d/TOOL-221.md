### TOOL-221 -- F8 Ortho toggle on the binding D61 reserved: one keydown branch in AppShell.svelte beside the existing Delete/Escape handling (lines 50-114), wired to the existing setOrtho/isOrtho round-trip (state.svelte.ts:1703-1704,1732) with SnapBar read-back (already reactive). D61 (PLAN.md:290) settled Shift as pan-and-extend and named F8 the conventional companion -- held-Shift temporary Ortho is rejected (double-booked across the seats this repo mirrors; the press-once pointer contract at Viewport.svelte:31-35 cannot host it). Rhino semantics: F8 TOGGLES persistent Ortho (also off when on); acquire.rs:29-39's snap-outranks-Ortho precedence is untouched. Half-day; the most-pressed muscle in CAD currently has no keyboard path at all (eval panel 2026-08-14, usability P5 rescoped)

Filed by aurora.20260814-211647-f69 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** D61 (PLAN.md:290), recorded user-ordered 2026-08-10: 'Shift is the pan-and-extend modifier, never Rhino's held-Shift temporary Ortho... a temporary-ortho affordance, if ever adopted, arrives on a different binding through the future keymap row -- F8 as the Ortho toggle being the conventional companion.' The 2026-08-14 usability evaluation proposed Shift-hold (P5) and two panel seats independently rejected it: the command seat found D61, the chrome seat found the press-once pointer contract (Viewport.svelte:31-35, 'Decided once, on the press, and never re-decided mid-gesture'; Shift read only at pointerdown, line 136). Meanwhile Ortho is a modeless SnapBar toggle with NO keyboard path (SnapBar.svelte:57-63; zero bindings reach setOrtho; AppShell.svelte:50-114 holds the only key handler). The wiring exists: Constraints::toggle_ortho (constraint.rs:152-155), setOrtho/isOrtho round-trip (state.svelte.ts:1703-1704,1732).

**What done looks like.** F8 toggles persistent Ortho from anywhere the shell key handler reaches (Rhino's own binding and semantics: a toggle, turns it OFF when on); SnapBar reflects state (already reactive); acquire.rs:29-39's snap-hit-outranks-Ortho precedence untouched. The row's PLAN.md entry records the Shift-hold rejection so the next evaluation does not re-propose it.

**What it must not do.** No Shift binding of any kind (D61). No mid-gesture re-decision of pointer mode (the press-once contract). No keymap framework -- D61 names the future keymap row as the home for anything beyond F8.

**The extension it leaves room for (D12).** The future keymap row D61 names is the room; F8 is its first occupant in spirit, hardcoded the way Ctrl+Z/Ctrl+S already are.
