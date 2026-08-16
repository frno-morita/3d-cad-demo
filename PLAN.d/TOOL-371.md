### TOOL-371 -- Help button in the header opening the TOOL-222 Commands overlay + gesture/osnap cheatsheet -- the catalogue is reachable today only by typing Commands, help locked behind knowing help exists (usability eval P4, user-ordered 2026-08-16)

Filed by vega.20260816-203208-f20 on 2026-08-16 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** The command catalogue overlay (TOOL-222) opens only when
the user types `Commands` (`src/lib/aurora/state.svelte.ts`) — a help
surface locked behind knowing help exists. ~10 of 34 registered commands
have no click affordance anywhere (2026-08-16 usability evaluation,
diagnosis 4), and the gesture/osnap legend at the viewport edge is the only
discovery surface a mouse reaches.

**What done looks like.** A `?`/Help button in the header
(`src/lib/components/AppShell.svelte` / `Toolbar.svelte`) opening the
existing Commands overlay, extended with the gesture + osnap cheatsheet the
viewport legend already states. Zero new Rust: the overlay and
commandCatalog exist; this is one button plus overlay content.

**What it must not do.** No new overlay component — extend TOOL-222's. No
per-frame work, no new boundary calls (the catalogue is already pulled).

**The extension it leaves room for (D12).** Per-command help pages hang off
the same overlay's rows when they exist; the button is the fixed door.
