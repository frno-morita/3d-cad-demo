import { type Plugin, tool } from "@opencode-ai/plugin"

// Aurora session exit (user-ordered, 2026-08-09).
//
// Purpose: the end-of-run menus in .opencode/run-mode.md close with an "Exit"
// choice, and picking it should actually close opencode rather than leave the
// user to press ctrl+c themselves. The TUI already has an `app_exit` command
// (what ctrl+c is bound to), and the server relays commands to the TUI via
// /tui/execute-command — so "exit" is one executeCommand away. This plugin
// hands the agent that call as a tool.
//
// Shape notes, measured against the docs rather than guessed:
//
// - The exit is DELAYED (EXIT_DELAY_MS) and the tool returns immediately.
//   Firing app_exit inline would kill the TUI mid-turn: the tool result, the
//   turn's completion, and the rendering of the sign-off the agent just wrote
//   would all race the shutdown. Scheduling lets the turn end cleanly and the
//   reader see the closing message before the window goes. The timer lives in
//   the server process, which survives until app_exit lands.
//
// - Headless degradation (`opencode run`, `opencode serve`): executeCommand
//   dispatches to no TUI and nothing exits — the same degradation the
//   run-mode-menu plugin documents for appendPrompt. Correct here too: the
//   end-of-run menus never fire headless, and a stray call must not be able
//   to take down a server other clients may be using.

const EXIT_DELAY_MS = 900

export const SessionExit: Plugin = async ({ client }) => {
  return {
    tool: {
      opencode_exit: tool({
        description:
          "Close this opencode session (the whole TUI), the way ctrl+c does. " +
          "Call ONLY as the very last action of a session, after the closing " +
          "message and sign-off are already sent — the Exit branch of the " +
          "run-mode end-of-run menus is the one caller. The exit fires about " +
          "a second after this tool returns; it is a no-op when no TUI is " +
          "attached (headless runs, subagents).",
        args: {},
        async execute() {
          await client.tui
            .showToast({
              body: { message: "Session complete — closing opencode…", variant: "info" },
            })
            .catch(() => {})
          setTimeout(() => {
            void client.tui
              .executeCommand({ body: { command: "app_exit" } })
              .catch(() => {})
          }, EXIT_DELAY_MS)
          return (
            `Exit scheduled: the TUI closes in ${EXIT_DELAY_MS} ms. ` +
            "Write nothing after this call — the closing message is already on screen."
          )
        },
      }),
    },
  }
}
