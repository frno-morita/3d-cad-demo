import type { Plugin } from "@opencode-ai/plugin"

// Aurora run-mode menu trigger (user-ordered, 2026-08-09).
//
// Purpose: `opencode .` alone must be enough to get the interactive run-mode
// choice (Normal run / Recurring ideas pass / Evaluation pass) — the user
// should never have to type "go" first. The menu itself is specified in
// .opencode/run-mode.md; this plugin only makes the first message exist.
//
// Four measured facts shaped this implementation:
//
// 1. `session.created` never fires at TUI startup — the TUI creates its
//    session lazily, on the first submitted message, i.e. only after the
//    typing this plugin exists to remove. (2026-08-09)
//
// 2. `tui.appendPrompt` / `tui.submitPrompt` return true with NO TUI
//    attached: they broadcast to whatever is subscribed, and at plugin-init
//    time that is nobody. The return value is evidence of dispatch, not of
//    delivery — so delivery is verified by EFFECT: a message actually
//    observed on the event bus. (2026-08-09)
//
// 3. A fixed init-delay kick makes the user stare at an idle TUI for the
//    whole delay. So the wait is connect-preempted instead: poll until
//    `server.connected` flips (the TUI subscribing), settle briefly, then
//    submit — about a second after attach — and cover that second with a
//    toast, which is the closest thing to a loading screen the TUI API
//    offers a plugin. (2026-08-09)
//
// 4. A session RESUME (`opencode -s <id>` / `--continue`) is silent on the
//    event bus: the TUI loads the continued session's history with plain
//    HTTP fetches and publishes nothing when it navigates to it (verified
//    2026-08-14: no bus event, no `time.updated` bump from navigation, no
//    displayed-session getter — the CLI `-s` path calls the TUI's local
//    navigate() directly). So the plugin fundamentally cannot distinguish "TUI
//    showing a resumed populated session" from "TUI showing a fresh home
//    screen in a project that has history". An append+submit fired during
//    the blind window lands in the RESUMED conversation as an LLM turn
//    (measured: injected ~2.2 s, processed as a turn ~3.4 s into the resume).
//    The soundest gate available without that signal is a startup history
//    query over the session list, combining the two facts that DO
//    separate the common cases: a resume displays a populated session, and —
  //    in the dominant resume-after-crash / resume-of-recent-work case — that
  //    session's `time.updated` is recent. So the trigger stands down when the
  //    newest session here is populated AND updated within RESUME_FRESH_MS
  //    AND still has a live worker (`session.status` ≠ idle) — TOOL-260 added
  //    the third leg after measuring that recency alone matched every
  //    back-to-back start in the fleet's normal day. A fresh `opencode .` the
  //    next morning has a newest session whose `time.updated` is
  //    hours-to-days old, so the menu still fires. The residue the API gap
  //    cannot cover: a resumed session sitting open at IDLE (suppressed by
  //    the timestamp alone — conservative and correct), and resuming a
  //    session last touched long ago — both are documented, the typed path
  //    (run-mode.md) covers them, and if opencode later exposes a
  //    session-resume/selected event or a displayed-session getter this gate
  //    should be replaced by it.
//
// Degradation: headless modes (`opencode run`, `opencode serve`) have no TUI;
// the cycle drains and logs a warning. `opencode run <prompt>` submits
// immediately, so bus activity is seen and the plugin stands down. Any
// session this plugin fails to reach still shows the same menu when the user
// types anything, via run-mode.md.

const TRIGGER =
  "[auto: session start] Present the Aurora run-mode menu now, exactly as " +
  "specified in the run-mode instructions (.opencode/run-mode.md). Do nothing " +
  "else first. If this session already carries a real user instruction, skip " +
  "the menu and follow that instruction instead."

const WAIT_FOR_CONNECT_MS = 2500 // max wait for server.connected before deciding blind
const CONNECT_POLL_MS = 100
const SETTLE_AFTER_CONNECT_MS = 350 // TUI subscribed -> prompt box usable
const RESUME_FRESH_MS = 30000 // a session updated this recently was just resumed
const ATTEMPTS = 10
const EFFECT_POLLS = 6 // per attempt: 6 × 250 ms to see the submit land
const EFFECT_POLL_MS = 250

const sleep = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms))

export const RunModeMenu: Plugin = async ({ client }) => {
  const log = (level: "info" | "warn", message: string) =>
    client.app.log({ body: { service: "run-mode-menu", level, message } }).catch(() => {})

  let done = false // one delivered trigger (or one drained cycle) per process
  let running = false
  let connected = false // a TUI subscribed to the event bus
  let activity = false // ANY message/session traffic on the bus

  const noteActivity = (type: string) => {
    switch (type) {
      case "session.created":
      case "session.status":
      case "message.updated":
      case "message.part.updated":
        activity = true
        break
    }
  }

  const toast = (message: string, variant: "info" | "warning") =>
    client.tui.showToast({ body: { message, variant } }).catch(() => {})

  // Positive confirmation that delivering the trigger is safe (fact 4): the
  // newest session is NOT a live resume. Unsafe = newest session is populated
  // (has messages) AND updated within RESUME_FRESH_MS AND still ALIVE — and
  // alive is measured, not assumed: `session.status` reports `busy`/`retry`
  // only while a processor is attached and working that session. A session
  // the user just CLOSED (or a finished agent session) is `idle` in the same
  // window, and TOOL-260's measurement is why the distinction matters: under
  // the multi-agent fleet a start within 30 s of the previous process exiting
  // is the DOMINANT case, so recency alone suppressed the menu on almost
  // every ordinary start while firing it in exactly the crash-recovery window
  // the gate exists to exclude. A resume sitting OPEN at idle still
  // suppresses on the timestamp alone (the `connected` TUI attached to it is
  // why this cycle runs at all); what the status probe removes is the dead
  // process's residue. Everything else — no sessions, an empty newest, or a
  // newest last touched long ago — is a fresh start and the menu fires.
  async function safeToDeliver(): Promise<boolean> {
    try {
      const sessions = (await client.session.list()).data ?? []
      if (sessions.length === 0) return true // nothing exists yet: fresh start
      const newest = sessions.reduce((a, b) => (b.time.updated > a.time.updated ? b : a))
      const fresh = Date.now() - newest.time.updated < RESUME_FRESH_MS
      if (!fresh) return true // newest is old: no live resume — safe
      const messages =
        (await client.session.messages({ path: { id: newest.id } })).data ?? []
      if (messages.length === 0) return true // a just-updated EMPTY session is a fresh start
      // The TOOL-260 leg: a populated, recently-updated newest session is
      // still safe when NOTHING is working it — the process that stamped
      // `time.updated` has exited (a clean close or a finished agent
      // session), and this fresh start is not its resume. A live resume
      // being actively processed reports busy/retry and keeps suppressing.
      const status = (await client.session.status()).data ?? {}
      return status[newest.id]?.type === "idle"
    } catch {
      // Cannot prove it is safe: treat as not safe. The typed path
      // (run-mode.md) still gives the menu when the user asks for it.
      return false
    }
  }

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
      // in case server.connected fired before this hook existed. A resume's
      // TUI also connects (it subscribes to the event stream), so this wait
      // covers both; what distinguishes them is the gate below, not timing.
      const start = Date.now()
      while (!connected && !activity && Date.now() - start < WAIT_FOR_CONNECT_MS) {
        await sleep(CONNECT_POLL_MS)
      }
      if (activity) {
        void log("info", "conversation already active; run-mode trigger not needed")
        done = true
        return
      }

      // The gate (fact 4): before any TUI write, prove no session is being
      // resumed right now. This check runs whether or not a TUI connected —
      // firing blind is exactly what lands a trigger in a resumed
      // conversation.
      if (!(await safeToDeliver())) {
        void log("info", "a populated session is live (resumed and busy); run-mode trigger suppressed")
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
        default:
          noteActivity(event.type)
          break
      }
    },
  }
}
