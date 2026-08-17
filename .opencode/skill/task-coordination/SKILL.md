---
name: task-coordination
description: Use at the START of any Aurora implementation work, and when asked "what should I work on", "what's next", "pick up the next task", or when working in parallel with other agents on this repo. Claims a task from the .aurora/tasks.d/ board via scripts/task.sh so two agents never take the same work, and asks the user what to do when nothing is available. Use ONLY for implementation work on this repo, not for questions about the code.
---

# Aurora task coordination

Multiple agents work this repo in parallel. Task state lives in the tool, not
in your head. **Never guess what to work on and never assume a task is
free.** Claiming is an atomic ref-create on the `board` remote (D73 — the
same contract the old `mkdir` gave, now holding across worktrees and
machines), so the tool is the arbiter. If a command refuses because the board
remote is unreachable, say so and stop — do not reason about claims from
local files; there are none.

Design notes for each task ID are one file per id in `PLAN.d/<id>.md` (D71),
and `claim`/`show` print the claimed id's brief in full (D42; a few pre-D71
done rows keep notes in `PLAN.md`, scanned too). Invariants are in `AGENTS.md`
and are non-negotiable. The task graph is `.aurora/tasks.d/` — one row per
file, named by its id (D69).

## Start of every session

```sh
./scripts/task.sh status           # the whole board
./scripts/task.sh next             # what you may actually claim
./scripts/task.sh start <id> <stem>   # mint + claim + workspace, ONE call (TOOL-76)
```

`start` mints this session's id from the stem you name, claims the task, prints
its brief and builds your worktree — the three commands (`session`, `claim`,
`workspace`) the opening used to cost, each of them a whole LLM turn at ~116 k
of carried context (D76's stats; the floor measured was 36 turns and $5.79 for
a three-line diff). **Keep the `SESSION <stem>.<tag>` line it prints**:
that id goes to every later command. The split commands (`session`, `claim`,
`workspace`) still work and are documented below, because `start` is a thin
sequencer over exactly them — same refusals, same warnings, same exit codes.

**There are two queues, and you owe the second one a report.**
`.aurora/tasks.d/` is what you may claim; `.aurora/ideas.d/` is the upstream
queue it is fed from, including `decide` rows — questions only the user can answer,
which nothing in the repo repeats except an agent's closing message. You do not
act on that file, and you do not need to read it now. But your final message must
name its `open` count and every `decide` row, so read "Report the queue, every
session" in `AGENTS.md` before you write that message. Knowing this at the start
is the point: the rule used to live only in the skill loaded at the *end*, and
only when an agent had something to file.

## If `next` lists one or more tasks

**Pick exactly one, and end the session when it is done** — see "One task per
agent session" in `AGENTS.md` for why. `next` listing five more tasks is not an
invitation to take a second.

1. Pick one. `next` prints in priority order — DERIVED since D70: the user's
   pins lead, then rows by how much each unblocks — so take the **topmost**
   row unless the user directs otherwise.
2. Open the session on it before writing any code — claim and workspace in one
   call (TOOL-76):
   ```sh
   ./scripts/task.sh start <id> <stem>          # a BARE stem mints your id here
   ./scripts/task.sh start <id> <stem>.<tag>    # ...or pass the id you already have
   ```
   If the claim fails, another agent won the race — `start` refuses there and
   builds **no** workspace, so re-run `next` and pick again. If it refuses the
   *owner*, you handed it a string naming nobody — see "Your agent id" below;
   `claim` has not accepted those since D53. The split forms remain the right
   thing when you are not opening a session (re-attaching an existing worktree,
   claiming from a tree you will not work in):
   ```sh
   ./scripts/task.sh claim <id> <stem>.<session tag>
   ./scripts/task.sh workspace <id> <stem>.<session tag>   # prints the path
   ```

   Claimed? Name the window (TOOL-61): when a `session_title` tool is in your
   toolset — opencode TUI sessions have it — call it now with the claimed id
   and a very-short summary (task `F4a`, summary `glTF colour export`), so the
   TUI header says which agent holds which task. No such tool means a headless
   run, a subagent, or another harness: skip this, it gates nothing.
3. **Work in the workspace `start` printed** (D75) — the claim is board state,
   the work is not. cd to that path for the whole session. It is a worktree of
   the repo that is yours alone, detached at the integration line's tip, with
   its own build cache (first gate ~20 s cold, then ~2 s — measured; sharing one
   was tried and served stale cross-tree binaries, D75). Everything
   below runs from inside it. Rows owning `.svelte`/`.ts` files: run
   `pnpm install --offline --frozen-lockfile` there once (~0.3 s) before
   `pnpm typecheck`.
4. Read the brief `start` printed (`PLAN.d/<id>.md`, D71), and `AGENTS.md` for
   the invariants.
5. Work **only inside the files `start` printed.** If you need a change in a
   file you do not own, stop and report it — do not edit it.
6. When finished:
   ```sh
   ./scripts/task.sh done <id> <stem>.<session tag>
   ```
   Name yourself in `claim`'s position (TOOL-40, AGENTS.md "Finish the
   claim"): it is what lets the tool tell the claim you hold from an id you
   mistyped, and a mistyped id completes someone else's task silently. The
   check warns, never refuses, so a deliberate stale takeover still works.
   This refuses unless `cargo test`, `clippy -D warnings` + `fmt --check` and a
   `cargo clippy --target wasm32-unknown-unknown` all pass (the wasm leg is
   skipped, loudly, only when the target is not installed). In your workspace
   every red is YOURS — the neighbour-attribution exits (4/5) and `--wait`
   belong to the primary/shared flow only (D75). `done` KEEPS the claim: it is
   released at `land`, when the marker reaches the integration line. Then mark
   the task done in `PLAN.md` — a phase row ticks its checkbox,
   a `TOOL-*` row appends `… done YYYY-MM-DD` to its `###` heading — and write
   your **~10-line** session-log fragment (D42/D68): mint its path with
   `./scripts/task.sh log path <your session id>` (one file per session under
   `SESSIONS.d/`; `SESSIONS.md` is frozen), holding what shipped, what the
   next agent must know, and the test total from your own `done` run, never a
   delta (D41). Both are required — that is how the next session knows where
   things are.
7. Cut your stats row (D76) — after `done`, BEFORE `finish`, so the row rides
   the commit:
   ```sh
   # the session_info tool returns this session's opencode id (ses_...)
   ./scripts/task.sh stats <ses_id> <stem>.<session tag>
   ```
   The claim you still hold becomes the row's task attribution, and the
   printed block goes in your final report. No `session_info` tool in the
   toolset (headless run, subagent)? Skip, and say so in the report — a
   later `stats --backfill --update` writes the row from the database.
8. Finish — commit, land and the queue report in one call (TOOL-76; D75 and
   AGENTS.md "Finish: commit, land, report"):
   ```sh
   git status --short     # READ it: the commit takes the WHOLE tree
   ./scripts/task.sh finish <id> <stem>.<session tag> -m "<what shipped>"
   ```
   It commits your workspace's whole tree, fast-forwards the board's
   integration branch to it — rebasing and re-running the gate if someone
   landed first — releases the claim, and prints lint's `idea queue` block for
   the D18 duty your final message owes. Each step is the split command
   (`commit`, `land`, `lint`), and the first refusal stops the sequence with
   that command's own message: a red commit guard never reaches the push. Use
   the split forms when the ritual is not running end to end — in particular a
   replay stopped on a conflict is finished with
   `./scripts/task.sh land <id> <who> --continue` (or `--abort`), which
   `finish` deliberately does not absorb. Then, from the primary checkout,
   `./scripts/task.sh sync` both fast-forwards the user's checkout and SWEEPS
   landed, clean, claim-free workspaces — yours included, now that its claim is
   released (TOOL-66). `workspace remove <id>` still retires one tree by name;
   both refuse anything uncommitted, unlanded or claim-held, so nothing is lost
   silently.
9. **Report the board to the user and stop.** Do not claim anything else.

## Questions live off the claim (D90)

The seat is flat-rate — user attention, not dollars, is the scarce resource,
and a claim held through an unanswered long pause blocks the board while the
user is away (measured: 46.3 h of claim-held question time across 316
sessions, 86.5% of it in ten sessions). So:

- A question that can be asked is asked BEFORE `start` or AFTER `land`.
- A mid-claim pause you expect to outlast the work so far ENDS the session;
  the user's typed answer re-opens it. Never sit on a claim through an
  overnight question.
- Never add mandatory confirmations "because dollars are free" — the user's
  message budget (~1/session median) cannot be purchased.
- If long claim-held pauses become routine, the recorded upgrade path is a
  suspended-claim state (TOOL-167), built when measured parking says so.

## If `next` prints `NOTHING AVAILABLE` (exit 3)

Everything is done, claimed, or blocked. **Do not invent work, do not take a
claimed task, and do not start something not in the graph.**

Report the board to the user and ask what they want. Offer concretely:

- **Wait** — a dependency is mid-flight and will unblock shortly.
- **Take over a stale claim** — if a claim is hours old and its files show no
  progress, the owning agent probably died. Confirm with the user, then
  `./scripts/task.sh release <id>` and re-claim.
- **Add a task** — if the user wants work not in the graph, create its row
  file under `.aurora/tasks.d/` with explicit deps and file ownership, and
  its brief in `PLAN.d/<id>.md` (D71), before starting. Run
  `./scripts/task.sh lint` on the result (rule 7 below); the `task-proposal`
  skill has the row format. **Then `start` it** — the row is uncommitted, so
  it exists only in the tree you wrote it in, and `start`/`workspace` carry
  the claimed id's row and brief into the workspace for you (TOOL-97). Filing
  it in the primary and then working in a workspace that never received it is
  what made `done` there refuse `unknown task` for an id on screen, twice.
- **Non-graph work** — review, docs, CI, or answering questions needs no claim.

## Abandoning work

If you cannot finish, release the claim so someone else can take it, naming
yourself the way `done` does — same position, same reason (TOOL-40):

```sh
./scripts/task.sh release <id> <stem>.<session tag>
```

Leave a session-log fragment (`./scripts/task.sh log path <your id>`, D68)
describing how far you got and what blocked you. Your workspace is NOT removed
by release: it keeps the abandoned work for whoever picks the task up
(`release` prints the path; `workspace remove` refuses unlanded work, so
nothing disappears silently).

## Rules that cause real damage if broken

1. **Never edit `crate/src/lib.rs`** after `SETUP-1` is done. It is the worst
   merge-conflict magnet in the repo; module registration happens once.
2. **No new Cargo dependencies.** The pure crate is `glam` + `bytemuck` + `log`.
   A new dep requires an explicit decision recorded in `PLAN.md`.
3. **f64 in the kernel, f32 only at the GPU boundary.** See `AGENTS.md`.
4. **Do not split `0.4` (topology) or `GATE`.** Both are single-agent by design;
   splitting topology across agents produces exactly the inconsistent invariants
   `validate.rs` exists to catch.
5. **Leave the build green.** `pnpm test:core` and `pnpm lint:core` must pass
   before you mark anything done.
6. **Prefer the design that will not need a breaking change later**
   (`AGENTS.md` invariant 8, **D12**). Name the extension you are leaving room
   for — it should be something already on the roadmap, not speculation — and
   record it. This never justifies exceeding your claimed files or adding a
   dependency.
7. **A row you add or edit must leave `./scripts/task.sh lint` clean.** It reads
   the coordination files and checks fields, ids, deps, waves, cycles, and that
    every pair of rows sharing a file — PLAN.md excepted, whose append-only
    edits the leg no longer orders (TOOL-328), and a directory containing
    another row's file included — is ordered by a transitive dependency path.
    Two rows over one file
   with nothing ordering them means two agents editing it at once, and the first
   to reach `done` compiles the other's half-written code. A clean run exits 0
   and ends each section with **`0 finding(s)`**; read that last number, not the
   waived count beside it. That count no longer climbs with the board: since
   `TOOL-96` an overlap with a **done** side is not reported at all, and all 32
   `overlap` waivers went with the check that raised them, so the graph half
   reads `0 waiver line(s), 0 finding(s) waived` and a number that has moved is
   worth reading rather than background noise.
   `done` does **not** gate on `lint` — see the `task-proposal` skill, which is
   where the rest of this lives.

## Commands

| Command | Purpose |
| --- | --- |
| `./scripts/task.sh status` | Full board with states and owners |
| `./scripts/task.sh next` | Claimable tasks; exit 3 if none |
| `./scripts/task.sh start <id> <who>` | The opening in one call: mint (bare stem) + claim + workspace (TOOL-76) |
| `./scripts/task.sh finish <id> [who] -m "…"` | The close in one call: commit + land + the D18 queue block (TOOL-76) |
| `./scripts/task.sh claim <id> [who]` | Atomic claim; refuses an owner naming nobody (D53) |
| `./scripts/task.sh workspace <id> [who]` | Create/attach your isolated worktree; `list` and `remove <id>` too (D75) |
| `./scripts/task.sh done <id> [who]` | Verify tests + clippy/fmt + wasm32 clippy, then complete; claim stays until land (D75) |
| `./scripts/task.sh stats <ses_id> [who]` | Cut this session's telemetry row (D76); the id comes from the `session_info` tool |
| `./scripts/task.sh commit <id> [who] -m "…"` | Whole-tree finishing commit in your workspace (D75) |
| `./scripts/task.sh land <id> [who]` | Fast-forward the integration line to your commits; releases the claim (D75) |
| `./scripts/task.sh sync` | Primary checkout only: fast-forward it to the landed line; sweeps landed, claim-free workspaces (TOOL-66) |
| `./scripts/task.sh workspace sweep` | Reclaim every landed, clean, unclaimed workspace at once (TOOL-66) |
| `./scripts/task.sh release <id> [who]` | Abandon a claim; same owner check as `done`; the workspace keeps the work |
| `./scripts/task.sh show <id>` | Deps, files, state for one task |
| `./scripts/task.sh mine [who]` | Active claims |
| `./scripts/task.sh claims` | Every live claim on the board, stale ones flagged |
| `./scripts/task.sh session [stem]` | Mint your id and record it; no claim needed. No stem: echo it back |
| `./scripts/task.sh board init` | Bootstrap the board remote on a fresh machine (D63/D73) |
| `./scripts/task.sh lint` | Check the coordination files; exit 1 on findings |

## Your agent id — mint it before you claim anything

```sh
./scripts/task.sh start <id> borealis       # mints it, prints SESSION borealis.<tag>
```

or, when you are not opening a session with it:

```sh
./scripts/task.sh session borealis          # prints borealis.20260807-124512-1f3
./scripts/task.sh claim <id> borealis.20260807-124512-1f3   # pass it EXPLICITLY
```

Either way, **the printed id is what every later command wants** — `start`
minting it for you changes nothing about that, and `done`, `stats`, `finish`
and `release` all take it in `claim`'s position.

**Two commands, not an `export`, and that is the whole point of D53.** An
`export AURORA_AGENT="$(./scripts/task.sh session <stem>)"` in one tool call has
been measured **empty** in the next — three times now (2026-08-07 under
`australis` and `borealis`, 2026-08-08 under `borealis` again, with `env` showing
no `AURORA` variable at all and the shell pid changed in between). Some harnesses
simply do not carry it. Export it if yours does; never *rely* on it.

Two things follow, both enforced by `claim` rather than left to memory:

- **`claim` refuses an owner that names nobody.** Not warns — refuses, with exit
  2 and no lock created. An owner must be a vocabulary name (bare is fine) or an
  id `session` minted. There is no `whoami`-and-pid fallback any more: it is what
  recorded `deck-397636` as the owner of a real task, and a claim owned by
  nobody makes `mine`, the duplicate-stem warning and stale-claim takeover
  useless at once.
- **`session` records what it mints**, in `.aurora/session/<stem>` (your local
  identity) and at `refs/aurora/sessions/<id>` on the board (D74 — visibility:
  a session is an event agents outside this working tree may need to see). So
  the id is recoverable without the environment: `./scripts/task.sh session`
  with no argument echoes it back, and `claim` with no owner picks it up
  **when exactly one session was recorded today**. With two or more it refuses
  and lists them rather than attributing your claim to another agent — which
  is the normal case here, so expect to pass the id explicitly.

An id is `<stem>.<session tag>`. **The stem names the agent; the whole string
names this run** (**D33**), and the two are used for different things:

- **Ownership keys on the stem.** `claim`, `mine`, `release` and stale-claim
  takeover all split at the first dot, so a claim your *previous* session made is
  still yours — an agent that died and came back is the case this exists for.
- **Everything written down keeps the whole string.** `status`, `mine` and `show`
  print it, the `done` marker records it, and it is what goes in `raised-by` and
  in `PLAN.md`'s session log. That is the point: six names serve dozens of
  sessions, so a bare name cannot say *which run* filed a row. The old
  whole-file queue was already unreadable that way — 18 rows under `corona`,
  14 under `borealis`, spanning sessions nothing distinguishes.

`session` needs no claim and creates none, so run it first — before `next`, and
whether or not you end up claiming anything. The claimless `idea-capture` duty
needs an id too, and that is exactly the case a claim-time mint would miss.

Run with no argument and it echoes the id you already have — from `AURORA_AGENT`
when the harness kept it, otherwise from the record `session` wrote — so
re-reading your own id mid-session is safe. The suffix is optional and a bare
vocabulary name still works everywhere; you just lose the ability to tell your
runs apart.

**Every concurrently running agent must use a different stem.** A suffix does
*not* make a shared stem safe — the guards key on the stem, so two agents under
one stem are one agent to all of them. Pick an unused name from the aurora
vocabulary so they stay easy to tell apart: `borealis`, `australis`, `corona`,
`airglow`, `substorm`, `keogram`. `opencode`, `agent`, `me` and anything suffixed
`-1` / `-a` are *refused* since D53, not merely discouraged — they are exactly the
names two agents pick independently. Stems carry no dot, because that is the
separator.

A seventh name is not forbidden, just not free: `session seventh` mints
`seventh.<tag>`, and `claim` accepts any minted id whatever its stem, because an
id that came out of `session` names a run even when its stem is new. What is
refused is a string that is neither — one that identifies nobody at all.

`claim` warns when your stem already holds a live claim and names the holding
session in full, so you can tell "me, an hour ago" from "someone else on my
stem". If it was not you, stop and rename. `mine` shows who holds what.
