### TOOL-406 -- Re-point the viewport gesture legend at state.svelte.ts POINTER_GESTURES: Viewport.svelte still spells 'click picks / drag selects / right drag orbits / shift+drag pans / wheel zoom' as its own string literal while TOOL-371's help panel renders the named table, so one behaviour has two renderings that can drift (2.12's own comment says this legend has to stay true) done 2026-08-18

Filed by aurorae.20260817-192617-418 on 2026-08-17 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** TOOL-371 needed the mouse gestures in the header's help
panel and could not reach the place that already states them: the legend at the
viewport's bottom-left is a literal sentence inside
`src/lib/components/Viewport.svelte`, a file TOOL-371 did not own. So the
gestures now exist twice — once as that sentence, once as the exported table
`src/lib/aurora/state.svelte.ts#POINTER_GESTURES`, which the help panel renders
(`src/lib/components/AppShell.svelte`). Both were true on 2026-08-17 and
nothing keeps them so. The legend's own comment states the stake: since `2.12`
a left-drag on empty space selects instead of orbiting (D60), and "a hint that
still said drag orbit would teach the one gesture that changed" — the drift this
row removes is the one that file already went red on once.

**What done looks like.** The legend renders from `POINTER_GESTURES` rather than
from a literal, so one edit to the table changes both surfaces. The legend is a
single line of terse fragments and the panel is a two-column table, so the row
is not a copy-paste: the likely shape is a short `keys`-only join for the legend
(`click · shift+click · drag empty space …` is already too long — it is the
*labels* that fit, not the sentences), or a `legend` field added to `HelpRow` for
the fragments that differ. Either way the deciding test is that a gesture added
to the table appears in both places, and that the legend still fits one line at
1440px with `units=` and the selection count beside it.

**What it must not do.** It owns `Viewport.svelte` only — `POINTER_GESTURES` and
`HelpRow` live in `state.svelte.ts`, which TOOL-374 owns, so a field added to
`HelpRow` is TOOL-374's to land or a later row's, not this one's (the dep edge on
TOOL-374 is what orders them). It must not move the legend, make it
pointer-interactive beyond the `units=` popover it already has, or drop the
non-gesture facts that share the line (`Z-up`, `grid 1 m / 10 m`,
`units=`) — those are not gestures and do not belong in the table. No per-frame
work: the legend is static text beside a canvas.

**The extension it leaves room for (D12).** The same table then feeds any third
surface that has to name a gesture — a per-command help page hanging off the
help panel's rows (TOOL-371's own named extension), or a keymap the user can
rebind — without a fourth copy. That is the whole reason the table exists rather
than a second literal.
