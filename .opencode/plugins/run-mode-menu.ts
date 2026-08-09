import type { Plugin } from "@opencode-ai/plugin"

// Aurora run-mode menu trigger (user-ordered, 2026-08-09).
//
// Purpose: `opencode .` alone must be enough to get the interactive run-mode
// choice (Normal run / Recurring ideas pass / Evaluation pass) — the user
// should never have to type "go" first. Instructions files only activate once
// a message exists, so this plugin injects the first message itself whenever a
// fresh top-level session appears.
//
// The menu itself — rows, recommendation rule, what each choice does — is
// specified in .opencode/run-mode.md, which opencode.json loads as an
// instructions file. This plugin knows nothing about the menu's content; it
// only fires the starting gun. If this event never arrives (older opencode,
// `opencode run`, a restored session), run-mode.md still catches the first
// typed message, so the feature degrades to "type anything" rather than
// breaking.
export const RunModeMenu: Plugin = async ({ client, directory }) => {
  // One trigger per session, ever. session.created should only fire once per
  // id, but a Set costs nothing and a duplicate menu costs the user a prompt.
  const triggered = new Set<string>()

  return {
    event: async ({ event }) => {
      if (event.type !== "session.created") return

      const info = (event.properties as { info?: { id?: string; parentID?: string; directory?: string } })?.info
      if (!info?.id) return

      // Subagent sessions (task tool) must never show a user menu.
      if (info.parentID) return

      // Another project's session on a shared server instance is not ours.
      if (info.directory && directory && info.directory !== directory) return

      if (triggered.has(info.id)) return
      triggered.add(info.id)

      // Fire and forget: prompt() resolves only when the assistant finishes
      // responding, and the response here is an interactive menu that waits
      // on the user — awaiting it would park this hook for the whole
      // conversation turn.
      client.session
        .prompt({
          path: { id: info.id },
          body: {
            parts: [
              {
                type: "text",
                text:
                  "[auto: session start] Present the Aurora run-mode menu now, exactly as " +
                  "specified in the run-mode instructions (.opencode/run-mode.md). Do nothing " +
                  "else first. If this session already carries a real user instruction, skip " +
                  "the menu and follow that instruction instead.",
              },
            ],
          },
        })
        .catch(() => {
          // A failed injection must never take the session down; the user
          // just types normally and run-mode.md handles it.
        })
    },
  }
}
