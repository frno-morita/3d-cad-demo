### TOOL-173 -- Suppress the run-mode auto-trigger when opencode continues an existing session (-s/--continue): an already-populated session is not a fresh session start ... done 2026-08-14

Filed by mirage.menu on 2026-08-14 via `task.sh file` (TOOL-98), on a direct
user order: the user hit this defect and asked for it to be put on the board.

**The evidence.** `.opencode/plugins/run-mode-menu.ts` fires the
`[auto: session start]` trigger from an unconditional `void cycle()` at plugin
init (line 121), re-armed on every `server.connected` (line 130). Its only
stand-down signal is `activity` (lines 84-88, 98-102), set by live bus events
(`session.created`, `session.status`, `message.updated`, `message.part.updated`,
lines 132-137). When opencode is started with `-s <id>` to continue a session
that ended abruptly, the session's *stored* history replays without emitting
those events, so `activity` stays false and the plugin submits the trigger into
a conversation that already has content (measured by the user on 2026-08-14;
the run-mode.md comment on lines 30-34 claims "`--continue` into live history"
is covered by bus activity, which is wrong for a session resume). The continued
session then gets the run-mode menu presented on top of its real context --
exactly the behaviour run-mode.md reserves for a *fresh* top-level session.

**What done looks like.** Starting opencode with `-s <id>` (or any
continue/resume flag that attaches to an existing, already-populated session)
never produces the auto-trigger: no toast, no appended prompt, no menu. A truly
fresh `opencode .` still gets the menu exactly as today, and the headless /
late-attach degradation paths (lines 110-115) still behave as documented.

**What it must not do.** Touch only `.opencode/plugins/run-mode-menu.ts` --
the run-mode.md specification itself is out of scope except that its lines
30-34 comment may need correcting to match the fixed detection. Do not weaken
the effect-verified delivery (phases 1-3) for the fresh-session case, and do
not suppress the menu when the user *types* "go"/"next" in a continued session
-- run-mode.md's typed-trigger path is intentional and stays. Detection must
not depend on prompt text: a continued session whose user later asks "what
should I do" is still a continued session. If the plugin API exposes a way to
query the current session's existing message count (or a session-resume event),
prefer that over a timing heuristic; if it does not, a startup query for
existing history before the first `attemptOnce` is the fix, and whatever the
API cannot tell the plugin must be said in the closing report, not worked
around silently.

**The extension it leaves room for (D12).** None applies -- this is a
correctness fix to a detection guard, not a design fork. The simpler design
(check for existing history before delivering) wins.
