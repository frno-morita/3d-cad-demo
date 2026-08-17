### TOOL-371 -- Help button in the header opening the TOOL-222 Commands overlay + gesture/osnap cheatsheet -- the catalogue is reachable today only by typing Commands, help locked behind knowing help exists (usability eval P4, user-ordered 2026-08-16) done 2026-08-17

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

**What shipped (aurorae.20260817-192617-418).** One icon button, one store
method, three tables, and no new component or boundary call.

1. **The door.** A `?` button at the right of the header
   (`src/lib/components/Toolbar.svelte#CircleQuestionMark`), icon-only because
   that bar already fills a 1440px window, carrying `aria-label="Help"` and
   `aria-expanded` — which the ghost variant tints while the panel is up, so the
   disclosure state is stated once and rendered for free. It sits *before*
   `Clear`: moving a destructive button is how a learned aim lands on the wrong
   control.
2. **Not a `commandInput("Commands")`.** The typed route sets the flag from the
   submitted word, so the obvious spelling was to submit the word — and it is
   wrong twice. Every other button on those two rows is closed while a command
   runs (`idle`), because mid-command the string is an *answer* to the pending
   prompt; that is exactly the moment a confused user reaches for help. So the
   button calls `src/lib/aurora/state.svelte.ts#toggleCommandHelp`, which
   touches no core state and therefore stays live mid-command *and* before
   `attach` — the catalogue was read once at attach and the cheatsheet is
   static copy, so raising the panel crosses the boundary not at all
   (invariant 6 kept by construction, not by care).
3. **Escape became a ladder rung.** `src/lib/components/AppShell.svelte` used to
   lower the panel on the *same* press that cancelled the running command.
   Harmless while the panel could only be raised by a finished submission;
   with a mid-command door it would throw away the command help was opened to
   finish. The panel now takes the press alone and a second Escape does what it
   always did — which is also what TOOL-222's own comment there claimed and the
   code did not.
4. **The content is three tables, two new and one reused.**
   `src/lib/aurora/state.svelte.ts#POINTER_GESTURES` and
   `src/lib/aurora/state.svelte.ts#KEY_BINDINGS` sit beside `SNAP_KINDS`, the
   established home for chrome-side copy several components share, and every
   row was read off the handler that owns the behaviour (`modeFor`,
   `onPointerDown`'s single question, `endDrag`'s two clicks; the shell's own
   `onkeydown`) rather than remembered. The snap section renders `SNAP_KINDS`
   *itself*, so the panel cannot list a snap the bar does not offer, and it
   states the core's priority order — `SnapKind::ALL` is asserted to be in
   priority order, and priority is compared before pixel distance, which is why
   `Near` ships off.
5. **Two deliberate presentation changes to TOOL-222's panel.** The cheatsheet
   sections lead and the catalogue follows: a user who types `Commands` has
   already found the command language, while the one who clicks `?` is after
   the gestures and keys, which no other mouse-reachable surface states except
   the viewport legend's single line. And the panel moved from `top-12` to
   `top-[7.25rem]` — the command line's `h-9` plus the header's `h-11` plus the
   draw row's `h-9` — so it starts where the viewport does instead of covering
   the very buttons it names.

**The copy it leaves for the next row.** The viewport legend states the same
gestures as a string literal in `src/lib/components/Viewport.svelte`, which
this row does not own, so there are now two renderings of one fact — one of
them a named, importable table. That is the state this row leaves on purpose;
the row that re-points the legend at `POINTER_GESTURES` is filed as TOOL-406.

Measured: the eight `done` legs green, 2211 tests pass, 2 ignored;
`svelte-check` 0 errors and 0 warnings after `pnpm build:wasm:dev`. Not
probed in a browser — this workspace has no WebGPU seat, so the visual
placement claims above are read off the Tailwind heights, not observed.
