import { type Plugin, tool } from "@opencode-ai/plugin"

// Aurora session exit (user-ordered, 2026-08-09).
//
// Purpose: the end-of-run menus in .opencode/run-mode.md close with an "Exit"
// choice, and picking it should actually close opencode rather than leave the
// user to press ctrl+c themselves. The TUI already has an "app.exit" command
// (what ctrl+c's `app_exit` keybind runs, and what `/exit` names), and the
// server relays commands to the TUI via /tui/execute-command — so "exit" is
// one executeCommand away. This plugin hands the agent that call as a tool.
//
// Shape notes, measured against the 1.18.13 bundle rather than guessed
// (2026-08-09, after the first live exit silently did nothing, twice):
//
// - The command id is "app.exit", NOT "app_exit". `app_exit` is the KEYBIND
//   name (tui.json); the TUI translates it through an internal map
//   (`{app_exit: "app.exit", ...}`) and its bus handler dispatches
//   /tui/execute-command payloads BY COMMAND ID:
//   `on("tui.command.execute", ... dispatchCommand(properties.command))`.
//   The palette entry is `{name: "app.exit", title: "Exit the app",
//   slashName: "exit"}` — what `/exit` runs. Sending the keybind name is a
//   200-OK dispatch that matches no command and does nothing, which is why
//   the failure produced no error for `.catch` to see.
//
// - The exit is DELAYED (EXIT_DELAY_MS) and the tool returns immediately.
//   Firing the exit inline would kill the TUI mid-turn: the tool result, the
//   turn's completion, and the rendering of the sign-off the agent just wrote
//   would all race the shutdown. Scheduling lets the turn end cleanly and the
//   reader see the closing message before the window goes. The timer lives in
//   the server process, which survives until the exit lands. A second,
//   idempotent dispatch fires at RETRY_DELAY_MS in case the first races the
//   TUI's event subscription: if the TUI already exited, nobody is listening.
//
// - Failures are LOGGED (client.app.log, service "session-exit"), never
//   swallowed bare: two live calls failed invisibly because every error path
//   here was `.catch(() => {})`. Headless degradation stands (`opencode run`,
//   `opencode serve`: the dispatch reaches no TUI and nothing exits — a stray
//   call must not take down a server other clients may be using), but it now
//   leaves a log line instead of silence.

const EXIT_COMMAND = "app.exit" // the COMMAND id; `app_exit` is its keybind's name
const EXIT_DELAY_MS = 900
const RETRY_DELAY_MS = 3000

export const SessionExit: Plugin = async ({ client }) => {
  const log = (level: "info" | "warn", message: string) =>
    client.app.log({ body: { service: "session-exit", level, message } }).catch(() => {})

  const fireExit = (attempt: number) =>
    client.tui
      .executeCommand({ body: { command: EXIT_COMMAND } })
      .then((result) => {
        // Default responseStyle is "fields": an HTTP-level failure arrives
        // HERE as { error }, not in .catch — the branch that was silent.
        const error = (result as { error?: unknown } | undefined)?.error
        if (error !== undefined && error !== null) {
          return log(
            "warn",
            `executeCommand ${EXIT_COMMAND} rejected (attempt ${attempt}): ${JSON.stringify(error)}`,
          )
        }
        return log("info", `dispatched ${EXIT_COMMAND} (attempt ${attempt})`)
      })
      .catch((error) =>
        log("warn", `executeCommand ${EXIT_COMMAND} failed (attempt ${attempt}): ${String(error)}`),
      )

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
          setTimeout(() => void fireExit(1), EXIT_DELAY_MS)
          setTimeout(() => void fireExit(2), RETRY_DELAY_MS)
          return (
            `Exit scheduled: the TUI closes in ${EXIT_DELAY_MS} ms. ` +
            "Write nothing after this call — the closing message is already on screen."
          )
        },
      }),
    },
  }
}
