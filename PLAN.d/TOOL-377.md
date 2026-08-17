### TOOL-377 -- run-mode-menu: re-entering a session re-fires the [auto: session start] trigger every message — RESUME_GRACE_MS is 1500 ms (.opencode/plugins/run-mode-menu.ts#const RESUME_GRACE_MS) but history replay / late bus traffic keeps noteForeignMessage setting graceTraffic after grace, so standDown never latches and attemptOnce re-submits into the resumed conversation (measured 2026-08-17: dozens of triggers in one session); gate on ownRootCreated/ownActivity latching, not on graceTraffic persisting ... done 2026-08-17

Filed by lumen.20260817-061255-94a on 2026-08-17 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** Re-entering an existing session (`opencode -s <id>`,
`--continue`, or re-opening the TUI on a populated conversation) fires the
`[auto: session start]` trigger again on every turn — measured 2026-08-17 as
dozens of identical injected messages in one resumed session. The plugin's
own comments name the cause: a resume is silent on the bus (fact 4 in the
header of `.opencode/plugins/run-mode-menu.ts`), so the only resume signal
is `noteForeignMessage` setting `graceTraffic` inside
`.opencode/plugins/run-mode-menu.ts#const RESUME_GRACE_MS` (1500 ms). Two things go wrong from
there:

- `graceTraffic` is a *sticky* flag set by ANY `message.*` event naming a
  non-own session inside the grace window — but history replay and late bus
  traffic after re-entry keep arriving, so the flag keeps being (re)set and
  `.opencode/plugins/run-mode-menu.ts#const standDown` never settles into a stable "this is a
  resume" state the trigger respects.
- The gate reads `standDown` fresh on every `attemptOnce`, and the
  effect-verification loop in `.opencode/plugins/run-mode-menu.ts#async function attemptOnce`
  re-submits whenever `activity()` stays false — which it does on a resume,
  because a resumed session is never `ownSessions`-created. So the
  append+submit fires into the live conversation instead of being
  suppressed.

**What done looks like.** Re-entering a populated session injects **zero**
`[auto: session start]` messages, on every re-entry, while a genuinely fresh
home screen still gets exactly one. The fix latches the stand-down: once any
resume evidence exists (own root created, own activity, foreign fleet, or
grace traffic), the trigger is permanently suppressed for that process —
the suppression must not depend on `graceTraffic` being continuously
re-observed. `run-mode.md`'s "skip when the session already carries a real
instruction" line then matches what the plugin actually delivers.

**What it must not do.** Do not re-introduce a timestamp/recency or
`session.status busy` gate — the plugin's comments (facts 4-5) measured both
as reading the wrong question, and a recency gate suppresses the menu on
clean back-to-back fleet starts, the failure this rewrite exists to end. Do
not widen the trigger or the menu spec in run-mode.md beyond what the plugin
fix makes true. This row owns the plugin and the one line of run-mode.md
that states resume behaviour; it does not own the menu's three options.

**The extension it leaves room for (D12).** None to name — the suppression
is a boolean latch, and the simpler design (latch it, not a time-windowed
heuristic) is the correct one. The roadmap's suspended-claim state
(TOOL-167) is a different seam and does not touch this trigger.
