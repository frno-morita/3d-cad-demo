import type { Plugin } from "@opencode-ai/plugin"

// Aurora run-mode menu trigger (user-ordered, 2026-08-09).
//
// Purpose: `opencode .` alone must be enough to get the interactive run-mode
// choice (Normal run / Recurring ideas pass / Evaluation pass / Show
// roadmap — the claimless fourth row TOOL-386 added) — the user
// should never have to type "go" first. The menu itself is specified in
// .opencode/run-mode.md; this plugin only makes the first message exist.
//
// Five measured facts shaped this implementation:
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
//
//    Every history-query gate built on that gap has failed the same way —
//    and the 2026-08-16 measurement closed the case: the newest session's
//    `time.updated` is stamped by the previous window's CLOSING turns, so
//    under the agent fleet (back-to-back windows are the normal day) a
//    recency gate reads a DEAD session as a live resume on most ordinary
//    starts (21 suppressions vs 3 deliveries that day, pairs of them
//    seconds apart — exactly TOOL-260's "dominant case" measurement,
//    reproduced). TOOL-260's own third leg (`session.status` busy) was no
//    better: busy also marks a CONCURRENT session mid-work in another
//    terminal, and suppressing on it cost the menu on clean starts while
//    protecting nothing (measured 2026-08-15). Timestamp and status both
//    answer the wrong question; the only signal that separates "displayed"
//    from "merely newest" is what ARRIVES on this process's own bus:
//
//    THIS TUI CREATES ITS OWN SESSION. A first prompt on the home screen
//    makes opencode CREATE a fresh session, and that creation is a bus
//    event (`session.created`). A resume displays a session created in
//    another process — nothing arrives. And subagent activity in OTHER
//    windows (the reason an own-created flag alone is not enough:
//    `task.sh start` spawns claim/mint subagents immediately, before the
//    fleet window's user can answer the menu) is identified on the SAME
//    bus the plugin already listens to: `session.created` /
//    `session.updated` carry the full Session object, whose `parentID`
//    marks a subagent (TOOL-260's brief asked for exactly this signal —
//    "any signal the opencode API exposes that separates displayed from
//    newest"; 1.18.13 exposes it, verified against the bundled SDK types
//    and the binary). So the gate is three legs, all local to this
//    process:
//
//      OWN-CREATED  a root session was created on this bus -> THIS TUI's
//                   home screen turned into a conversation: stand down.
//      OWN-ACTIVITY a bus event naming a session this process created
//                   (root or child): own pipeline at work: stand down.
//      FOREIGN      `parentID`-bearing `session.created`/`session.updated`
//                   with no root of ours on this bus: a concurrent
//                   window's fleet: stand down (the trigger would land on
//                   a home screen the user is not watching; the menu
//                   belongs to the window that opens on purpose).
//
//    No sessions on the bus at all after the TUI connects is a fresh
//    start and the menu fires — including the back-to-back fleet start
//    every recency gate killed, because a dead predecessor publishes
//    nothing. A resume stays silent and is stood down by the RESUME
//    grace below; an idle-open resume is equally silent, and equally
//    correct to skip.
//
//    The stand-down LATCHES (TOOL-377, measured 2026-08-17): the first
//    own/foreign/grace signal flips `stoodDown`, a plain boolean that
//    never flips back. The pre-latch code recomputed standDown from the
//    raw flags on every attemptOnce, and a resumed session keeps
//    replaying history / late bus traffic into noteForeignMessage after
//    the grace — so the suppression never settled, activity() stayed
//    false on a resume (its sessions are never ownSessions-created), and
//    the effect-verification loop re-submitted the trigger into the live
//    conversation on every attempt (dozens in one resumed session). A
//    latch is not a recency gate: it keys on the first OBSERVED signal,
//    not a timestamp, so clean back-to-back fleet starts — silent buses
//    — still fire, and a fleet subagent emitting after the latch still
//    flips it the first time it is seen. The raw flags stay: the latch
//    reads them, and the suppression log reports them.
//
// 5. The RESUME grace is the one conservative residue: a user can resume
//    and type within the window between `server.connected` and the first
//    own/foreign signal, and that typed prompt IS this TUI's activity —
//    it lands in the resumed session as `message.updated` naming a
//    session this process never created. That is indistinguishable from
//    noise by parentage alone, and injecting into a session the user is
//    actively typing in is the one failure this plugin was built to never
//    have. So any `message.*` traffic naming a non-own session inside
//    RESUME_GRACE_MS of connect still stands the trigger down; the same
//    traffic after the grace (a fleet window's subagent finally emitting)
//    is covered by the parentID legs and does not suppress.
//
// Degradation: headless modes (`opencode run`, `opencode serve`) have no TUI;
// the cycle drains and logs a warning. `opencode run <prompt>` submits
// immediately, so own-activity is seen and the plugin stands down. Any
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
const RESUME_GRACE_MS = 1500 // after connect, ANY message traffic naming a session
// this process did not create is treated as the user typing into a resumed
// session (the one case parentage cannot separate from noise) — stand down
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
  let connectedAt = 0 // when server.connected first fired (the grace clock)
  let ownRootCreated = false // a parentID-less session.created on THIS bus: this TUI's home
  // screen turned into a conversation (own first prompt / own delivered trigger)
  let ownActivity = false // any event naming a session this process created
  let foreignFleet = false // parentID-bearing session.created/updated with no root of
  // ours: a concurrent window's fleet at work
  let graceTraffic = false // message.* naming a non-own session inside the resume grace
  let stoodDown = false // the LATCH (TOOL-377): set once, by the first resume
  // evidence; never cleared. standDown() below reads the raw flags through
  // this, so suppression never depends on graceTraffic being continuously
  // re-observed while a resumed session replays history onto the bus.
  const ownSessions = new Set<string>() // sessions created on this process's bus

  // Effect-verification: a submit landed iff the bus shows own traffic. Any
  // delivery turns into ownSessions/ownRootCreated within one poll, so this
  // is also what makes attemptOnce honest.
  const activity = () => ownRootCreated || ownActivity

  const standDown = () => {
    if (ownRootCreated || ownActivity || foreignFleet || graceTraffic) stoodDown = true
    return stoodDown
  }

  const toast = (message: string, variant: "info" | "warning") =>
    client.tui.showToast({ body: { message, variant } }).catch(() => {})

  type EventProps = { properties?: Record<string, unknown> }

  // Read the Session object a session.created/session.updated carries and
  // sort it by parentage: no parentID -> a root session; with parentID -> a
  // subagent. A root created on THIS bus is this TUI's own conversation
  // starting; a subagent on this bus with no root of ours is another
  // window's fleet (their subagent creation is broadcast server-wide).
  function noteSessionLifecycle(props: EventProps["properties"], created: boolean) {
    if (!props || typeof props !== "object") return
    const info = props.info as { id?: unknown; parentID?: unknown } | undefined
    if (!info || typeof info.id !== "string") return
    const isChild = typeof info.parentID === "string" && info.parentID.length > 0
    if (isChild) {
      if (ownSessions.has(info.parentID as string)) {
        ownSessions.add(info.id)
        ownActivity = true
      } else if (!ownRootCreated) {
        foreignFleet = true
      }
      return
    }
    if (created) {
      ownSessions.add(info.id)
      ownRootCreated = true
      ownActivity = true
    } else if (ownSessions.has(info.id)) {
      ownActivity = true
    }
    // a parentID-less session.UPDATED we never created is another window's
    // root ticking by — nothing about this TUI; ignored
  }

  // Parentage alone never suppresses on UNKNOWN sessions: the event stream
  // is not replayed for a late subscriber, so a fleet window whose children
  // were created before this TUI attached shows up only as message traffic.
  // Treating that as foreign would silence the menu on every late-joining
  // start (the failure this rewrite exists to end); treating it as nothing
  // costs an append+submit into a home-screen prompt box the fleet user is
  // not watching — visible, never submitted into a conversation, and the
  // next attempt's standDown check re-reads the flags anyway.
  function noteForeignMessage(type: string, sessionID: string) {
    if (
      (type === "message.updated" || type === "message.part.updated") &&
      Date.now() - connectedAt < RESUME_GRACE_MS
    ) {
      void log("info", `grace-period traffic naming unknown session ${sessionID}; treating as a live resume`)
      graceTraffic = true
    }
  }

  // Any event that names a session this process created proves the own
  // pipeline is alive (message.updated / message.part.updated / session.status
  // / session.idle / ...). Message traffic naming a NON-own session inside
  // the grace window is the one resume signal the bus still gives: the user
  // typed into the resumed session before any lifecycle event could arrive.
  function noteSessionRef(props: EventProps["properties"], type: string) {
    if (!props || typeof props !== "object") return
    const sessionID = props.sessionID
    if (typeof sessionID !== "string") return
    if (ownSessions.has(sessionID)) {
      ownActivity = true
      return
    }
    noteForeignMessage(type, sessionID)
  }

  // One append+submit, believed only when the bus shows a message landing.
  // The stand-down latch is re-read between polls so a resume signal
  // arriving mid-verify stops the cycle instead of re-submitting (TOOL-377).
  async function attemptOnce(): Promise<boolean> {
    await client.tui.appendPrompt({ body: { text: TRIGGER } }).catch(() => {})
    await client.tui.submitPrompt().catch(() => {})
    for (let poll = 0; poll < EFFECT_POLLS; poll++) {
      if (activity()) return true
      if (standDown()) return false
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
      // covers both; what distinguishes them is what arrives on the bus,
      // not timing.
      const start = Date.now()
      while (!connected && !activity() && Date.now() - start < WAIT_FOR_CONNECT_MS) {
        await sleep(CONNECT_POLL_MS)
      }
      if (activity()) {
        void log("info", "conversation already active; run-mode trigger not needed")
        done = true
        return
      }

      if (connected) {
        // The gate (facts 4-5): the resume grace. A resumed session speaks
        // only when spoken to — the user typing into it inside this window
        // is the one signal that says "this TUI is not a fresh home screen"
        // before any own session exists. Wait it out; it is shorter than
        // the old fixed kick.
        const graceLeft = RESUME_GRACE_MS - (Date.now() - connectedAt)
        if (graceLeft > 0) await sleep(graceLeft)
      }

      if (standDown()) {
        void log(
          "info",
          `run-mode trigger suppressed (latched=${stoodDown} ownRoot=${ownRootCreated} own=${ownActivity} foreignFleet=${foreignFleet} grace=${graceTraffic})`,
        )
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
        if (standDown()) {
          void log(
            "info",
            `run-mode trigger suppressed (latched=${stoodDown} ownRoot=${ownRootCreated} own=${ownActivity} foreignFleet=${foreignFleet} grace=${graceTraffic})`,
          )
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
          if (!connected) connectedAt = Date.now()
          connected = true
          // Re-entry for a TUI attaching after the first cycle drained;
          // bounces off the running/done guards otherwise.
          void cycle()
          break
        case "session.created":
          noteSessionLifecycle((event as EventProps).properties, true)
          break
        case "session.updated":
          noteSessionLifecycle((event as EventProps).properties, false)
          break
        default:
          noteSessionRef((event as EventProps).properties, event.type)
          break
      }
    },
  }
}
