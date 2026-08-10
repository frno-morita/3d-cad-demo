### TOOL-61 — agents retitle the opencode session at claim time (user-ordered 2026-08-09) — done 2026-08-09

**Evidence.** User order, given through the run-mode menu's custom answer on
2026-08-09: the session title opencode shows in the TUI's upper-right corner
should be set by the agent to the claimed task id plus a very short summary,
so a user running several agent windows can tell which agent holds which task
at a glance. Today the title is whatever opencode's hidden `title` agent
derives from the first message — for auto-triggered sessions that is always a
paraphrase of `.opencode/plugins/run-mode-menu.ts`'s one fixed trigger line,
so every window reads the same.

**What done looks like.** A `session_title` tool exists in TUI sessions (an
auto-discovered plugin, `.opencode/plugins/session-title.ts`, in
`session-exit.ts`'s exact shape): args `task` (optional board id) and
`summary` (a few words), composed as `<task>: <summary>`, truncated
defensively, written over the SDK — `client.session.update` with the session
id from `ToolContext.sessionID` and the `directory` query the way
`session-exit.ts` passes it for workspace resolution. A failed update returns
a plain failure string and logs via `client.app.log` (service
`session-title`); it never throws mid-claim. The task-coordination skill's
claim step names the tool right after a successful claim, guarded with "when
the tool is in your toolset" — headless runs, subagents and non-opencode
harnesses do not have it and skip the line. Config loads once at startup, so
the tool is live from the next opencode session, not the one that builds it.

**Must not.** No automatic rename from a bash hook parsing `task.sh claim`
output — the summary half is the agent's own words, and a false match on
`show`/`status` output would retitle sessions that claimed nothing. No menu
or run-mode text moves into the plugin (TOOL-59's boundary). No new npm
dependency: `@opencode-ai/plugin` pinned in `.opencode/package.json` is the
whole surface, per D22. The skill edit is one short instruction in the claim
step — the one-task rule, the id discipline and every other step stay
byte-identical.

