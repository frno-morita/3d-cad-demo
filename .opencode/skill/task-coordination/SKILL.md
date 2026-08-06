---
name: task-coordination
description: Use at the START of any Aurora implementation work, and when asked "what should I work on", "what's next", "pick up the next task", or when working in parallel with other agents on this repo. Claims a task from .aurora/tasks.tsv via scripts/task.sh so two agents never take the same work, and asks the user what to do when nothing is available. Use ONLY for implementation work on this repo, not for questions about the code.
---

# Aurora task coordination

Multiple agents work this repo in parallel. Task state lives on the filesystem,
not in your head. **Never guess what to work on and never assume a task is
free.** Claiming is atomic (`mkdir`-based), so the tool is the arbiter.

Design notes for each task ID are in `PLAN.md`. Invariants are in `AGENTS.md`
and are non-negotiable. The task graph is `.aurora/tasks.tsv`.

## Start of every session

```sh
./scripts/task.sh status     # the whole board
./scripts/task.sh next       # what you may actually claim
```

**There are two queues, and you owe the second one a report.**
`.aurora/tasks.tsv` is what you may claim; `.aurora/ideas.tsv` is the upstream
list it is fed from, including `decide` rows — questions only the user can answer,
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

1. Pick one. Prefer the **lowest wave number**; within a wave, prefer the task
   marked critical path in `PLAN.md` (currently `0.1` -> `0.2` -> `0.4`).
2. Claim it before writing any code:
   ```sh
   ./scripts/task.sh claim <id> <your-agent-name>
   ```
   If this fails, another agent won the race. Re-run `next` and pick again.
3. Read `PLAN.md` for that ID's design notes, and `AGENTS.md` for the invariants.
4. Work **only inside the files the claim printed.** If you need a change in a
   file you do not own, stop and report it — do not edit it.
5. When finished:
   ```sh
   ./scripts/task.sh done <id>
   ```
   This refuses unless `cargo test` and `clippy -D warnings` + `fmt --check` all
   pass. Then tick the checkbox in `PLAN.md` and append a line to its Session
   log. Both are required — that is how the next session knows where things are.
6. **Report the board to the user and stop.** Do not claim anything else.

## If `next` prints `NOTHING AVAILABLE` (exit 3)

Everything is done, claimed, or blocked. **Do not invent work, do not take a
claimed task, and do not start something not in the graph.**

Report the board to the user and ask what they want. Offer concretely:

- **Wait** — a dependency is mid-flight and will unblock shortly.
- **Take over a stale claim** — if a claim is hours old and its files show no
  progress, the owning agent probably died. Confirm with the user, then
  `./scripts/task.sh release <id>` and re-claim.
- **Add a task** — if the user wants work not in the graph, add a row to
  `.aurora/tasks.tsv` with explicit deps and file ownership, and design notes to
  `PLAN.md`, before starting.
- **Non-graph work** — review, docs, CI, or answering questions needs no claim.

## Abandoning work

If you cannot finish, release the claim so someone else can take it:

```sh
./scripts/task.sh release <id>
```

Leave a note in `PLAN.md` describing how far you got and what blocked you.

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

## Commands

| Command | Purpose |
| --- | --- |
| `./scripts/task.sh status` | Full board with states and owners |
| `./scripts/task.sh next` | Claimable tasks; exit 3 if none |
| `./scripts/task.sh claim <id> [who]` | Atomic claim |
| `./scripts/task.sh done <id>` | Verify tests+lint, then complete |
| `./scripts/task.sh release <id>` | Abandon a claim |
| `./scripts/task.sh show <id>` | Deps, files, state for one task |
| `./scripts/task.sh mine [who]` | Active claims |

## Your agent name — set it before you claim anything

```sh
export AURORA_AGENT=borealis    # then `claim <id>` needs no name argument
```

**Every concurrently running agent must use a different name.** This is not
cosmetic. Ownership, `mine`, and stale-claim takeover are all keyed on the name,
so two agents sharing one makes a genuine collision indistinguishable from your
own earlier claim — which has already happened once in this repo and cost real
time. `claim` now warns when a name already holds another live claim; if you see
that warning and it was not you, stop and rename.

Pick an unused name from the aurora vocabulary so they stay easy to tell apart —
`borealis`, `australis`, `corona`, `airglow`, `substorm`, `keogram`. Avoid
`opencode`, `agent`, `me`, and anything suffixed `-1` / `-a`: those are exactly
the names two agents pick independently. `mine` shows who holds what.
