import { type Plugin, tool } from "@opencode-ai/plugin"

// Aurora session info (D76, user-ordered 2026-08-11).
//
// Purpose: the session-stats step of the finishing ritual (`task.sh stats
// <ses_id> <who>`, AGENTS.md "Ending a session") needs the OPENCODE session
// id, and the agent has no reliable way to know it: it is not in the
// environment, and "the newest session in the database for this directory"
// is exactly wrong when several agents run in parallel from one checkout --
// the ambiguity that made claims remote refs (D73) would here attribute one
// agent's token burn to another's task. The tool context carries the real
// id; this plugin just hands it over.
//
// Deliberately dumber than it could be: no SDK call, no database read, no
// stats computed here. scripts/agent_stats.sh owns every number (host-side,
// selftested, shellchecked); a plugin that computed its own would be a
// second implementation that drifts. This tool returns identity, nothing
// else, so there is nothing in it to disagree with the collector.
//
// Subagents: a subagent calling this gets its own CHILD session id, which
// the collector refuses by design (its burn folds into the parent's row).
// That refusal names the parent id, which is the recovery.

export const SessionInfo: Plugin = async ({ directory }) => {
  return {
    tool: {
      session_info: tool({
        description:
          "Return this opencode session's id (ses_...) and working directory. " +
          "Call it during the finishing ritual, right before `task.sh stats " +
          "<ses_id> <who>` (AGENTS.md, Ending a session), and pass the id it " +
          "returns. The id identifies THIS session unambiguously where " +
          "several agents share one machine.",
        args: {},
        async execute(_args, ctx) {
          const dir = ctx.directory ?? directory
          return (
            `session_id: ${ctx.sessionID}\n` +
            `directory: ${dir}\n` +
            `next: ./scripts/task.sh stats ${ctx.sessionID} <your-aurora-id>`
          )
        },
      }),
    },
  }
}
