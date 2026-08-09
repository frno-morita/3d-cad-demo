import type { Plugin } from "@opencode-ai/plugin"

// Aurora run-mode menu trigger (user-ordered, 2026-08-09).
//
// Purpose: `opencode .` alone must be enough to get the interactive run-mode
// choice (Normal run / Recurring ideas pass / Evaluation pass) — the user
// should never have to type "go" first. The menu itself is specified in
// .opencode/run-mode.md; this plugin only makes the first message exist.
//
// Two measured failures shaped this implementation, both from 2026-08-09:
//
// 1. `session.created` never fires at TUI startup — the TUI creates its
//    session lazily, on the first submitted message, i.e. only after the
//    typing this plugin exists to remove.
//
// 2. `tui.appendPrompt` / `tui.submitPrompt` return true with NO TUI
//    attached: they broadcast to whatever is subscribed, and at plugin-init
//    time that is nobody (log line "run-mode menu trigger submitted to the
//    TUI" at 07:50:37 in a session whose TUI showed nothing). The return
//    value is therefore evidence of dispatch, not of delivery.
//
// So: wait for a client to attach (`server.connected`), give its prompt a
// moment to wire up, then append+submit — and treat it as delivered ONLY
// when a message actually lands on the event bus. Retry until one does.
//
// Degradation: headless modes (`opencode run`, `opencode serve`) have no TUI;
// the retry cycle drains and logs a warning. Any session this plugin fails to
// reach still shows the same menu when the user types anything, via
// run-mode.md. If a conversation is already active (opencode run's immediate
// prompt, `--continue` into live history), bus activity is seen before or
// between attempts and the plugin stands down.

const TRIGGER =
  "[auto: session start] Present the Aurora run-mode menu now, exactly as " +
  "specified in the run-mode instructions (.opencode/run-mode.md). Do nothing " +
  "else first. If this session already carries a real user instruction, skip " +
  "the menu and follow that instruction instead."

const SETTLE_AFTER_CONNECT_MS = 400 // TUI subscribed -> prompt box usable
const FALLBACK_KICK_MS = 2500 // in case server.connected predates our hook
const ATTEMPTS = 10
const EFFECT_POLLS = 6 // per attempt: 6 × 250 ms to see the submit land
const EFFECT_POLL_MS = 250

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms))

export const RunModeMenu: Plugin = async ({ client }) => {
  let done = false // one delivered trigger (or one drained cycle) per process
  let running = false
  let activity = false // ANY message/session traffic on the bus

  const log = (level: "info" | "warn", message: string) =>
    client.app.log({ body: { service: "run-mode-menu", level, message } }).catch(() => {})

  // One append+submit, believed only when the bus shows a message landing.
  async function attemptOnce(): Promise<boolean> {
    await client.tui.appendPrompt({ body: { text: TRIGGER } }).catch(() => {})
    await client.tui.submitPrompt().catch(() => {})
    for (let poll = 0; poll < EFFECT_POLLS; poll++) {
      if (activity) return true
      await sleep(EFFECT_POLL_MS)
    }
    return false
  }

  async function fire(initialDelayMs: number) {
    if (done || running) return
    running = true
    try {
      await sleep(initialDelayMs)
      for (let attempt = 0; attempt < ATTEMPTS; attempt++) {
        if (activity) {
          // A conversation is already underway (user typed first, opencode
          // run, --continue). The menu's moment has passed; run-mode.md
          // governs from here.
          void log("info", "conversation already active; run-mode trigger not needed")
          done = true
          return
        }
        if (await attemptOnce()) {
          void log("info", "run-mode trigger delivered (message observed on the bus)")
          done = true
          return
        }
      }
      void log("warn", "run-mode trigger never landed (headless, or TUI attached very late); type anything and run-mode.md takes over")
      done = true
    } finally {
      running = false
    }
  }

  // Normal path: the TUI subscribing is the signal. Fallback path: a delayed
  // kick in case that event fired before this hook existed. Both are gated by
  // done/running, and every attempt is effect-verified, so a spurious kick
  // cannot double-deliver.
  void fire(FALLBACK_KICK_MS)

  return {
    event: async ({ event }) => {
      switch (event.type) {
        case "server.connected":
          void fire(SETTLE_AFTER_CONNECT_MS)
          break
        case "session.created":
        case "session.status":
        case "message.updated":
        case "message.part.updated":
          activity = true
          break
      }
    },
  }
}
