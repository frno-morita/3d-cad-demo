### TOOL-499 -- Refresh README.md to the shipped surface and CREATE ROADMAP.md (user-ordered 2026-08-18): a date-stamped, human-facing summary table of shipped phases and the long-term horizon, generated from task.sh roadmap + PLAN.md; agents never hand-maintain it -- dedicated user-ordered runs regenerate/amend it, and the board stays the only truth (ROADMAP.md is a new path, so it cannot appear in the files column) … done 2026-08-18

Filed by scribe.20260818-070725-dec on 2026-08-18 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** User-ordered 2026-08-18 at the run-mode menu. `README.md`
was last trued up by TOOL-88 (landed 2026-08-11); since then the shipped
surface grew walls/openings, levels/CPlanes, terrain (import/drape/contours/
georef), sections, Trim/Extend/Offset/Rotate, quantities + `SchedulePanel`,
the 2D plan export, the Phase 8 look chain (sky/tone map, SSAO, contour
rings) and the `/perf` page — verified against the tree, not against memory:
`crate/src/command/tools/`, `crate/src/persist/export/`,
`src/lib/components/`. The gesture table in `README.md` also contradicted the app's own
`POINTER_GESTURES` (right-drag orbits; right-click is Enter), the exact
drift TOOL-406 records for `Viewport.svelte`. No document summarised
shipped-vs-horizon for a human reader; the user asked for one (`ROADMAP.md`)
maintained ONLY by dedicated runs.

**What done looks like.** `README.md` describes the current shipped surface
(commands, architecture tree, rendering chain, scripts, controls) and points
at `ROADMAP.md`. `ROADMAP.md` exists: a dated snapshot with tables for
shipped milestones, live-board themes, the D102 arcs/kernel ladder/parity
scorecard, a regeneration procedure, and a one-row-per-run snapshot history
(first row: 2026-08-18, commit `9cd0a82`, 2274 tests, board 489/40/75/1).
Both state that the board and `PLAN.md` remain the only truth.

**What it must not do.** It must not become a second live source: agents
never hand-maintain `ROADMAP.md` mid-task; only dedicated user-ordered runs
regenerate it, appending to the snapshot history rather than rewriting it.
It does not duplicate `AGENTS.md` process text into `README.md`, does not
edit `PLAN.md`'s "You are here" (that is TOOL-373's scope, untouched, no
shared file), and does not claim capabilities ahead of the tree (parametric
save round-trip is explicitly still open, TOOL-437/438). `ROADMAP.md` is a
new path, so the files column cannot list it (task.sh `file` refuses
non-existent paths); recorded here instead.

**The extension it leaves room for (D12).** The snapshot-history table is
append-only so future regeneration runs produce a comparable time series —
the named extension is exactly those runs (and TOOL-386's `task.sh roadmap`
stays the derivation they read). Nothing else: the simpler flat-Markdown
design wins over any generated-from-template scheme until a second consumer
exists.
