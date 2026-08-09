import type { Plugin } from "@opencode-ai/plugin"

// Aurora run-mode menu trigger (user-ordered, 2026-08-09).
//
// Purpose: `opencode .` alone must be enough to get the interactive run-mode
// choice (Normal run / Recurring ideas pass / Evaluation pass) — the user
// should never have to type "go" first. The menu itself is specified in
// .opencode/run-mode.md; this plugin only makes the first message exist.
//
// Three measured facts shaped this implementation (2026-08-09):
//
// 1. `session.created` never fires at TUI startup — the TUI creates its
//    session lazily, on the first submitted message, i.e. only after the
//    typing this plugin exists to remove.
//
// 2. `tui.appendPrompt` / `tui.submitPrompt` return true with NO TUI
//    attached: they broadcast to whatever is subscribed, and at plugin-init
//    time that is nobody. The return value is evidence of dispatch, not of
//    delivery — so delivery is verified by EFFECT: a message actually
//    observed on the event bus.
//
// 3. A fixed init-delay kick makes the user stare at an idle TUI for the
//    whole delay. So the wait is connect-preempted instead: poll until
//    `server.connected` flips (the TUI subscribing), settle briefly, then
//    submit — about a second after attach — and cover that second with a
//    toast, which is the closest thing to a loading screen the TUI API
//    offers a plugin.
//
// Degradation: headless modes (`opencode run`, `opencode serve`) have no TUI;
// the cycle drains and logs a warning. If a conversation is already active
// (opencode run's immediate prompt, `--continue` into live history), bus
// activity is seen and the plugin stands down. Any session this plugin fails
// to reach still shows the same menu when the user types anything, via
// run-mode.md.

const TRIGGER =
  "[auto: session start] Present the Aurora run-mode menu now, exactly as " +
  "specified in the run-mode instructions (.opencode/run-mode.md). Do nothing " +
  "else first. If this session already carries a real user instruction, skip " +
  "the menu and follow that instruction instead."

const WAIT_FOR_CONNECT_MS = 2500 // max wait for server.connected before trying blind
const CONNECT_POLL_MS = 100
const SETTLE_AFTER_CONNECT_MS = 350 // TUI subscribed -> prompt box usable
const ATTEMPTS = 10
const EFFECT_POLLS = 6 // per attempt: 6 × 250 ms to see the submit land
const EFFECT_POLL_MS = 250

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms))

export const RunModeMenu: Plugin = async ({ client }) => {
  let done = false // one delivered trigger (or one drained cycle) per process
  let running = false
  let connected = false // a client subscribed to the event bus
  let activity = false // ANY message/session traffic on the bus

  const log = (level: "info" | "warn", message: string) =>
    client.app.log({ body: { service: "run-mode-menu", level, message } }).catch(() => {})

  const toast = (message: string, variant: "info" | "warning") =>
    client.tui.showToast({ body: { message, variant } }).catch(() => {})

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

  async function cycle() {
    if (done || running) return
    running = true
    try {
      // Phase 1: wait for the TUI — but no longer than the old fixed kick,
      // in case server.connected fired before this hook existed.
      const start = Date.now()
      while (!connected && !activity && Date.now() - start < WAIT_FOR_CONNECT_MS) {
        await sleep(CONNECT_POLL_MS)
      }
      if (activity) {
        void log("info", "conversation already active; run-mode trigger not needed")
        done = true
        return
      }
      if (connected) {
        // The loading signal: announce the sub-second between the TUI
        // appearing and the menu arriving.
        void toast("Aurora: loading run-mode menu…", "info")
        await sleep(SETTLE_AFTER_CONNECT_MS)
      }

      // Phase 2: deliver, effect-verified.
      for (let attempt = 0; attempt < ATTEMPTS; attempt++) {
        if (activity) {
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

      // Phase 3: give up, loudly where anyone can see it.
      if (connected) {
        void toast("Run-mode menu didn't autostart — type anything to get it.", "warning")
      }
      void log("warn", "run-mode trigger never landed (headless, or TUI attached very late); type anything and run-mode.md takes over")
      done = true
    } finally {
      running = false
    }
  }

  void cycle()

  return {
    event: async ({ event }) => {
      switch (event.type) {
        case "server.connected":
          connected = true
          // Re-entry for a TUI attaching after the first cycle drained;
          // bounces off the running/done guards otherwise.
          void cycle()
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
