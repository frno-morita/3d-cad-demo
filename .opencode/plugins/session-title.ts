import { type Plugin, tool } from "@opencode-ai/plugin"

// Aurora session title (TOOL-61, user-ordered 2026-08-09).
//
// Purpose: several agent windows run this repo in parallel, and every
// auto-triggered session carries the same generated title (a paraphrase of
// run-mode-menu.ts's one fixed trigger line), so the TUI header cannot say
// which agent holds which task. This plugin gives the agent a tool to set
// the title to the claimed board id plus its own very short summary —
// "F4a: glTF colour export" — right after `task.sh claim` succeeds. The
// task-coordination skill names the tool in its claim step.
//
// Route notes:
//
// - The rename is the server's own session PATCH: `client.session.update`
//   with the session id the tool context carries. The context's `directory`
//   rides along as the query param the same way session-exit.ts passes it,
//   so the server resolves the workspace the session actually sits in
//   rather than a default.
//
// - The title agent is not raced: opencode generates a title from the FIRST
//   user message, and a claim happens several turns later (menu, skills,
//   board reads), so the update lands on top and sticks. If a rename ever
//   is overwritten, calling the tool again is the whole recovery.
//
// - Failures DEGRADE, never throw: a title is cosmetic, and an exception
//   here would land in the middle of the claim ritual. An HTTP-level error
//   arrives in the result's `error` field under the default "fields"
//   responseStyle (the branch session-exit.ts measured silent), so it is
//   read there, logged (client.app.log, service "session-title"), and
//   reported in the tool's return string.
//
// - Subagents calling this rename their own child session, not the TUI
//   header — harmless, and it names the subagent in the session list.
//   Headless runs have no header at all; the PATCH still lands and is
//   equally harmless.

const MAX_TITLE_CHARS = 100 // defensive cap; the TUI truncates visually anyway

export const SessionTitle: Plugin = async ({ client, directory }) => {
  const log = (level: "info" | "warn", message: string) =>
    client.app.log({ body: { service: "session-title", level, message } }).catch(() => {})

  return {
    tool: {
      session_title: tool({
        description:
          "Set this opencode session's title (the TUI header, upper right). " +
          "Call it right after `task.sh claim` succeeds, with the claimed " +
          "board id as `task` and a very short summary of the work in " +
          "`summary`; call it again if the session's goal changes. Omit " +
          "`task` only for work that holds no claim.",
        args: {
          task: tool.schema
            .string()
            .optional()
            .describe('The claimed board id, e.g. "F4a" — omit when no task is claimed'),
          summary: tool.schema
            .string()
            .min(1)
            .describe('Very short summary of the work, a few words, e.g. "glTF colour export"'),
        },
        async execute(args, ctx) {
          const task = args.task?.trim()
          const summary = args.summary.trim()
          const composed = task ? `${task}: ${summary}` : summary
          const title =
            composed.length > MAX_TITLE_CHARS
              ? `${composed.slice(0, MAX_TITLE_CHARS - 1)}…`
              : composed
          try {
            const result = await client.session.update({
              path: { id: ctx.sessionID },
              query: { directory: ctx.directory ?? directory },
              body: { title },
            })
            // Default responseStyle is "fields": an HTTP-level failure
            // arrives HERE as { error }, not as a rejection.
            const error = (result as { error?: unknown } | undefined)?.error
            if (error !== undefined && error !== null) {
              const detail = JSON.stringify(error)
              void log("warn", `session.update rejected for ${ctx.sessionID}: ${detail}`)
              return `Could not set the session title (${detail}). Carry on — the title is cosmetic.`
            }
            void log("info", `session ${ctx.sessionID} retitled: ${title}`)
            return `Session title set to "${title}".`
          } catch (error) {
            void log("warn", `session.update failed for ${ctx.sessionID}: ${String(error)}`)
            return `Could not set the session title (${String(error)}). Carry on — the title is cosmetic.`
          }
        },
      }),
    },
  }
}
