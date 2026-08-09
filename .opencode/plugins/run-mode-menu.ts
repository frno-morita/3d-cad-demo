import type { Plugin } from "@opencode-ai/plugin"

// Aurora run-mode menu trigger (user-ordered, 2026-08-09).
//
// Purpose: `opencode .` alone must be enough to get the interactive run-mode
// choice (Normal run / Recurring ideas pass / Evaluation pass) — the user
// should never have to type "go" first.
//
// Why the TUI route and not session.created: the TUI creates its session
// LAZILY, on the first submitted message. Measured 2026-08-09 — a plugin
// waiting on `session.created` sits silent forever at startup, because the
// event it waits for is only emitted after the typing it exists to remove.
// So instead this plugin types for the user: once the TUI is attached, it
// appends the trigger text to the prompt box and submits it. The TUI then
// creates and owns the session exactly as if the user had typed, and the
// agent presents the menu per .opencode/run-mode.md (loaded via
// opencode.json `instructions`).
//
// Degradation: headless modes (`opencode run`, `opencode serve`) have no TUI,
// appendPrompt never succeeds, and the retry loop drains quietly. In any
// session the plugin failed to reach, typing anything still triggers the
// same menu via run-mode.md.
//
// Known edge, accepted: launching into an existing conversation (e.g.
// `opencode --continue`) also receives the trigger; run-mode.md tells the
// agent to skip the menu when the session already carries a real instruction.

const TRIGGER =
  "[auto: session start] Present the Aurora run-mode menu now, exactly as " +
  "specified in the run-mode instructions (.opencode/run-mode.md). Do nothing " +
  "else first. If this session already carries a real user instruction, skip " +
  "the menu and follow that instruction instead."

const ATTEMPTS = 24 // × 350 ms ≈ 8.4 s window for the TUI to attach
const DELAY_MS = 350

export const RunModeMenu: Plugin = async ({ client }) => {
  let done = false
  let running = false

  const log = (level: "info" | "warn", message: string) =>
    client.app.log({ body: { service: "run-mode-menu", level, message } }).catch(() => {})

  // The SDK client's response style is configuration-dependent: "fields"
  // wraps the payload as { data }, "data" returns it bare. Accept both.
  const okay = (res: unknown): boolean =>
    res === true || (typeof res === "object" && res !== null && (res as { data?: unknown }).data === true)

  async function fire() {
    if (done || running) return
    running = true
    try {
      for (let attempt = 0; attempt < ATTEMPTS; attempt++) {
        try {
          const appended = await client.tui.appendPrompt({ body: { text: TRIGGER } })
          if (okay(appended)) {
            await client.tui.submitPrompt()
            done = true
            void log("info", "run-mode menu trigger submitted to the TUI")
            return
          }
        } catch {
          // TUI not attached yet (or headless) — fall through to the retry.
        }
        await new Promise((resolve) => setTimeout(resolve, DELAY_MS))
      }
      void log("warn", "no TUI accepted the run-mode trigger; type anything and run-mode.md takes over")
    } finally {
      running = false
    }
  }

  // Kick once at plugin init (the normal path: plugins load during server
  // startup, the TUI attaches moments later, an early retry catches it)...
  void fire()

  return {
    // ...and once more if a client connects after the init window drained —
    // a slow terminal, or a TUI attaching to an already-running server.
    event: async ({ event }) => {
      if (event.type === "server.connected") void fire()
    },
  }
}
