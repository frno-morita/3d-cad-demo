import { type Plugin, tool } from "@opencode-ai/plugin"

// Aurora session exit (user-ordered, 2026-08-09).
//
// Purpose: the end-of-run menus in .opencode/run-mode.md close with an "Exit"
// choice, and picking it should actually close opencode rather than leave the
// user to press ctrl+c themselves. The TUI's own exit is the palette command
// `{name: "app.exit", title: "Exit the app", slashName: "exit"}` — what /exit
// runs — and the server can hand the TUI a command over its event bus. This
// plugin gives the agent that dispatch as a tool.
//
// Route notes, measured against the installed 1.18.13 ELF (dd + grep of the
// embedded bundle, 2026-08-09, after EVERY prior variant was a silent no-op —
// eight "dispatched" log lines across four windows, zero exits, zero errors):
//
// - /tui/execute-command CANNOT SAY "exit" AT ALL. Its handler translates the
//   payload through a keybind-name map before publishing:
//   `executeCommand(z){ return m(OX[z.payload.command]) }` with
//   `OX = {session_new, session_share, session_interrupt, session_compact,
//   messages_*, agent_cycle}` — and NO app_exit/app.exit entry. Both spellings
//   this plugin ever sent hit `OX[cmd] === undefined`, publishing
//   `{command: undefined}`: HTTP 200, "dispatched" in the log, nothing for the
//   TUI to match. (IDEA-169's "absorbed mid-turn" theory is corrected by this:
//   the four 15:40Z dispatches came from idle windows and died the same way.)
//
// - /tui/publish forwards the event UNmapped:
//   `if (payload.type === CommandExecute.type) publish(CommandExecute,
//   payload.properties)` — so the COMMAND id "app.exit" reaches the TUI's
//   `dispatchCommand`, whose palette entry runs the real exit. The event
//   schema accepts any command string, so this stays valid if ids move.
//
// - The TUI DROPS events for another workspace — its subscriber is
//   `on("tui.command.execute", (e, {workspace}) => { if (workspace !==
//   current()) return; dispatchCommand(...) })`, toasts identically — and the
//   TUI stamps `directory` + `workspace` query params on its own calls. So
//   every call here passes the plugin's `directory`, letting the server
//   resolve the same workspace the TUI sits in rather than a default.
//
// - The exit is DELAYED (EXIT_DELAY_MS) and the tool returns immediately.
//   Firing inline would kill the TUI mid-turn: the tool result, the turn's
//   completion, and the rendering of the sign-off would all race the
//   shutdown. The timer lives in the server process, which survives until the
//   exit lands. A second, idempotent dispatch fires at RETRY_DELAY_MS — and
//   it is not only a race guard: an open modal can OVERRIDE app.exit (the
//   permission-rejection dialog rebinds it to "Cancel permission rejection"),
//   in which case the first dispatch closes the modal and the second exits.
//
// - Failures are LOGGED (client.app.log, service "session-exit"), never
//   swallowed bare. Headless degradation stands (`opencode run` /
//   `opencode serve`: no TUI subscribes, nothing exits, and a stray call must
//   not take down a server other clients may be using) — it leaves a log line
//   instead of silence. The toast doubles as the visible canary: it rides the
//   same workspace-guarded channel, so "toast but no exit" and "neither"
//   point at different suspects.

const EXIT_COMMAND = "app.exit" // the palette command id (/exit); NOT for /tui/execute-command, which only speaks its keybind map
const EXIT_DELAY_MS = 900
const RETRY_DELAY_MS = 3000

export const SessionExit: Plugin = async ({ client, directory }) => {
  const log = (level: "info" | "warn", message: string) =>
    client.app.log({ body: { service: "session-exit", level, message } }).catch(() => {})

  const fireExit = (attempt: number) =>
    client.tui
      .publish({
        directory,
        body: {
          type: "tui.command.execute",
          properties: { command: EXIT_COMMAND },
        },
      })
      .then((result) => {
        // Default responseStyle is "fields": an HTTP-level failure arrives
        // HERE as { error }, not in .catch — the branch that was once silent.
        const error = (result as { error?: unknown } | undefined)?.error
        if (error !== undefined && error !== null) {
          return log(
            "warn",
            `publish ${EXIT_COMMAND} rejected (attempt ${attempt}): ${JSON.stringify(error)}`,
          )
        }
        return log("info", `published ${EXIT_COMMAND} (attempt ${attempt})`)
      })
      .catch((error) =>
        log("warn", `publish ${EXIT_COMMAND} failed (attempt ${attempt}): ${String(error)}`),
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
              directory,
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
