### TOOL-26 — the detached-worktree escape hatch becomes a subcommand (D35, resolves `IDEA-70`, 2026-08-07)

*Cut from the board 2026-08-08 under D41 — dropped, reversing D35's mechanism
half: the worktree technique stays recorded (D35, `0.4d`) and is done by hand.
Not claimable; the brief below is kept as the record.*

**The evidence is two sessions, and the second one is why the scope is narrow.**

*It works, and it is being rediscovered rather than learned.* `0.4d`'s session
(Session log, 2026-08-07) could not run `cargo test` **at all** in the shared
tree: `0.3b`'s in-flight `id.rs` did not compile against `validate.rs`. Rather
than wait idle or "fix" a neighbour's file, that agent developed against a
detached `git worktree` at `HEAD` with only its own `extrude.rs` copied in, then
re-verified in the shared tree once `0.3b` landed — a blocked session turned into
a finished one. `AGENTS.md` still offers only "wait, or release and report".

*And it is usually the wrong reflex.* In `0.8a`'s session `done` refused because
`crate/tests/purity.rs` was red on `2.1`'s in-flight `wasm_api.rs`; waiting
cleared it in **about twenty seconds**. Both facts are the row: the hatch has to
exist and has to stay a hatch.

**Why a subcommand and not a paragraph** — the user's choice, (c) over (a),
recorded as D35. The technique has three boundaries and prose enforces none of
them: copy in only the files the claim owns, copy **nothing** back, and never run
crate-wide `cargo fmt` (that third one is `0.4d`'s own note — it would have
reformatted two other agents' dirty files). Each fails in the direction that
damages a neighbour, which is exactly the class an agent under context pressure
gets wrong. A subcommand executes the rules instead of asking an agent to
remember them, and it lands in a file rows already own.

**Done looks like:**

1. A `scripts/task.sh` subcommand that runs `done`'s verification against a
   throwaway detached worktree at `HEAD` carrying **only** the claiming task's
   own files, copied in from the working tree, and reports leg by leg. It reads
   the claim's `files` column — the same source `done` and `lint` use, not a
   second list.
2. It creates and removes that tree itself, including on failure. A crashed run
   must not leave a `git worktree` entry that `git worktree list` later presents
   as real, and must never write back into the shared tree.
3. Formatting is per-file, for `0.4d`'s recorded reason.
4. `scripts/task_selftest.sh` covers **both** directions: a red *neighbour* file
   that the isolated run passes, and a genuinely broken *owned* file that it
   still fails. A harness that can only pass is how `TOOL-2` first shipped, and
   this one is worth more than most — it is the check an agent reaches for
   precisely when it cannot trust the shared tree.

**The question this row must settle deliberately, not by accident (D12):** does a
green isolated run let `done` proceed, or is it advisory output the agent reports
and nothing more? Both are defensible — the first is the whole appeal of the
technique, the second preserves `done`'s promise that the *shared* tree is green,
which is what `GATE`'s `[FORCED past a failing verify]` marker exists to make
visible. **Record the answer in this section either way.** If it does gate,
the marker for it must be as loud as `--force`'s, because "green somewhere else"
is a materially weaker claim than "green here".

**What it must not do.**

- **Not a per-agent persistent worktree, and D28 is not reopened.** D28 keeps the
  repo single-tree for concurrent *work*, with the **fourth concurrent agent** as
  the trigger to revisit. This tree lives for one command.
- **Therefore not the claims move**, and this is worth stating because the two
  designs look alike: `PLAN.md` records that per-agent worktrees must first move
  claims out of the gitignored `.aurora/claims/` to
  `$(git rev-parse --git-common-dir)/aurora-claims/`, or the mechanism that stops
  two agents taking one task becomes the mechanism that guarantees they do. A
  verify-only tree claims nothing and reads nothing from `.aurora/claims/` — the
  claim is already held in the shared tree — so that precondition does not apply
  here. Do not build it.
- **Not a second `--force`.** `done`'s refusal and `TOOL-3`'s attribution of a
  failure to another live claim stay exactly as they are. This adds a way to
  *check*, not a way to bypass.
- **Not `AGENTS.md`.** `TOOL-22` owns that file, and (c) was chosen over (a)
  specifically so this stops being prose. A pointer there is the most this row
  may want, and it belongs in `TOOL-22`'s edit, not this one.

**Why it queues behind `TOOL-13` rather than jumping the `task.sh` chain.** It
shares `scripts/task.sh` with `TOOL-8` → `TOOL-9` → `TOOL-25` → `TOOL-11` →
`TOOL-13`, so *some* edge is required; the direction was chosen rather than
defaulted. `TOOL-11` restructures which legs `done` runs (D23), and this
subcommand *wraps* those legs — landing it first means writing the wrapper twice.
`TOOL-25` took the opposite placement (ahead of `TOOL-11`) because it changes the
data `lint` reads rather than the thing `done` runs, which is why the two rows
sit on opposite sides of the same chain.

**Room left (D12):** if D28's fourth-agent trigger ever fires, the file-copy rule
this subcommand implements is the piece per-agent isolation needs anyway — so the
extension is named and already on the roadmap rather than speculative.

