# Aurora — agent instructions

Architecture 3D drawing tool. Svelte 5 chrome over a Rust/WebGPU core compiled
to WASM. See `PLAN.md` for current progress and the decision log.

## Before writing any code

Multiple agents work this repo in parallel. **Claim a task first** so two agents
never take the same work:

```sh
./scripts/task.sh next                # what is claimable right now
./scripts/task.sh start <id> corona   # mint + claim + workspace, in ONE call (TOOL-76)
```

`start` is the whole opening (D76's round-trip accounting is why it exists —
every command is a full LLM turn). It mints this session's id from the stem you
name, claims atomically — failing if another agent won the race, and creating no
workspace when it does — prints the task's brief, and builds the worktree you
work in. **Use any UNUSED single-word stem**: the six-name vocabulary is a
convenience, not a closed set (D53; 33 stems served one day).

**Keep the id `start` prints** (`SESSION corona.<tag>`) and pass it explicitly to
every later command — some agent harnesses do not carry an exported
`AURORA_AGENT` between commands, and a claim or completion recorded under a shell
fallback name identifies nobody (measured twice, D37). Ownership keys on the
**stem** (everything before the first dot), so a claim from your earlier session
is still yours. The naming rules live in the `task-coordination` skill. `done`,
`release`, `stats` and `finish` all take the id in that same position — see
"Finish the claim" below.

The split commands still exist and still work — `session`, `claim`,
`workspace` — and are the right thing when you are not opening a session:
re-attaching to an existing worktree, claiming from a tree you will not work
in, minting a second id. `start` is a thin sequencer over exactly them, so
every refusal and every warning you would have seen is the one it prints.

**Work in the workspace, not in this checkout** (D75). `workspace` prints the
path of a worktree that is yours alone — private working tree, private index,
private build cache (a shared one served stale cross-tree binaries — D75), so
the FIRST gate pays a one-time cold build (~20 s measured; ~2 s after,
creation 0.065 s). Everything runs the same from inside it:
`pnpm test:core`, `task.sh done`, the finishing commit. The primary checkout
is the user's; a session that edits it shares a tree with whoever else does,
which is the configuration every superseded rule below existed to survive.

Load the **`task-coordination`** skill for the full workflow. The task graph is
`.aurora/tasks.d/` — one row per file, named by its id (D69), ordered for you
by `status`/`next` (derived priority, D70) — and per-task design notes are one
file per id in `PLAN.d/<id>.md` (D71), printed in full when you claim.
If nothing is claimable, ask the user — do not invent work and do not take a
task another agent holds.

When you *finish*, two skills run in order before you report:

1. **`task-proposal`** — work you discovered that is ready to claim (a seam you
   had to leave, a defect in a file you did not own, a requirement the next agent
   will hit) becomes a row file under `.aurora/tasks.d/`.
2. **`idea-capture`** — a **defect**, a **blocker**, or a **requirement** — with
   a named file and a stated consequence — becomes a one-row file under
   `.aurora/ideas.d/`. Nothing else does (D41): an observation that changes
   nothing anyone will build is not filed, a restatement of a recorded decision
   is not filed, and advice addressed to one unclaimed row goes in that row's
   title, where its claimer reads it. Most sessions file zero to two rows; the
   queue reached 62 open in four days under the old "everything you noticed"
   rule, and re-reading it cost more than the ideas were worth — it is archived
   (D42), and there is no standing triage task: the queue is expected to stay
   near empty, and the user orders a pass when it does not.
   **Reporting the queue is not part of this skill**: see "Report the queue,
   every session" under "Ending a session" below, which states it
   unconditionally, so that an agent with nothing to file still repeats the
   open questions.

Filing either is not starting it; the one-task-per-session rule below still ends
the session.

**One task per agent session. Stop after it.** Finish the task, `done` it, update
`PLAN.md` and write your session-log fragment (one ~10-line file under
`SESSIONS.d/` — mint the path with `./scripts/task.sh log path <your id>`;
D42/D68; `SESSIONS.md` is frozen and takes no new entries), file any follow-up
rows, **`finish`** it (commit + land + the queue block, D75/TOOL-76 below),
report — then end. Do not claim
a second task in the same session, even when `next` is full and the second task
looks small — including a row you just filed yourself.

The reason is context, not tidiness. By the end of one task the window is already
carrying that task's files, its test output, and every `done` refusal along the
way; a second task starts from that residue rather than from a clean read of the
code. That is when an agent starts pattern-matching against what it happens to
remember instead of what is in the file — which in this repo means guessing at a
tolerance, an ownership boundary or an invariant it half-recalls. A fresh session
re-reads `PLAN.md` and `AGENTS.md`, which is exactly the behaviour the task graph
assumes. Two sequential sessions cost a few seconds of startup; one over-long
session costs a silent violation nobody traces back for days.

Corollaries:

- **Hold exactly one claim at a time.** `claim` warns when a name already holds a
  live claim — treat that warning as a stop, not a note.
- **A blocked task is not a licence to start another.** If `done` refuses in
  your workspace, the break is yours to read — fix it, or release and report.
  (Only the primary/shared flow still has a neighbour to wait out, and `--wait`
  covers it there.) Do not fill a wait by claiming something else.
- **The user decides what comes next.** Report the board and stop, even if the
  next task is obvious.
- **Questions live OFF the claim (D90).** The seat is flat-rate: the scarce
  resource is user attention, and a claim held through an unanswered long
  pause blocks the board while the user is away (measured: 46.3 h of
  claim-held question time across 316 sessions, 86.5% of it in ten). So a
  question that can be asked is asked BEFORE `task.sh start` or AFTER
  `land`. A mid-claim pause you expect to outlast the work so far — the
  user going away, a decision with no deadline pressure — ENDS the session
  instead: the answer re-opens it (the menu protocol already treats a typed
  answer as a session instruction). Do not add mandatory confirmations
  "because dollars are free" — the user's message budget (~1/session
  median) cannot be purchased, and flat-rate buys zero-question autonomous
  completion, not more questions. If long claim-held pauses become routine,
  the recorded upgrade path is a suspended-claim state (TOOL-167), built
  when measured parking says so — not incident count.
- **Model choice is a recommendation, never a pin (D90).** Route by task
  shape on wall-clock, attention and gate-pass-first-try — not on dollars,
  which the flat-rate seat makes uniform. The passive per-model comparison
  lives in TOOL-163's report; no imposed alternation, and no fixed gate
  (D55's ideas-pass gate is a special case, not a precedent). A claimless
  session on a premium model names the user's order in its first report
  block — a premium session is a claim on the user's next decision, and the
  record is what distinguishes user-chosen from agent-drifted.

## Ending a session

### Finish the claim, and name yourself (TOOL-40)

The command that completes the task, and the one that hands it back when you
could not finish it, both take your session id in the same position `claim`
takes it:

```sh
./scripts/task.sh done <id> corona.<tag>     # verify, then complete
./scripts/task.sh release <id> corona.<tag>  # could not finish; hand it back
```

`done` no longer releases the claim (D75): the task stays yours until `land`
puts the completion marker on the integration line, because a released claim
plus an unlanded marker would read as claimable from every other checkout.
`release` still frees it immediately when you are abandoning the work — and
says where the workspace holding that work is.

Name yourself there for the same reason you name yourself when claiming (D37,
above): it is the only thing that lets the tool tell the claim you hold from an
id you mistyped, and a mistyped id completes someone else's task silently — the
lock is theirs, and it disappears either way. The check is advisory. It warns
and never refuses, so taking over a stale claim on purpose still works exactly
as described under "Abandoning work" in the `task-coordination` skill.

Leaving the id off is allowed and changes nothing else: with `AURORA_AGENT`
dropped by the harness and several sessions recorded today, the tool cannot
work out who you are and says nothing rather than guess. You just lose the one
check, on the command where losing it costs the most.

### Cut the session's stats row (D76)

Between `done` and the finishing commit, record what this session cost:

```sh
# the session_info TOOL prints this session's opencode id (ses_...)
./scripts/task.sh stats <ses_id> corona.<tag>
```

One row lands in `.aurora/stats.d/` — tokens, cost estimate, and a measured
`llm/tool/stall/idle` time split, with your live claim recorded as the task
attribution — and the printed block goes in your final report beside the D18
queue block. The numbers come read-only from the harness's own database; the
row rides your finishing commit, and a later `stats --backfill --update`
trues up the tail no cut can see (your own closing turns). A session without
the `session_info` tool (headless runs, subagents) skips the step and says so
in the report — the backfill writes its row eventually either way.

### Finish: commit, land, report (D75/TOOL-76; the pathspec era D45/D54/D56/D59 is superseded)

After `done`, the `PLAN.md`/session-log updates and any follow-up filings —
and before the final report — publish your workspace:

```sh
git status --short          # READ the list: a whole-tree commit takes all of it
./scripts/task.sh finish <id> corona.<tag> -m "<what shipped, one line>"
```

`finish` is the closing sequence in one call (TOOL-76): the whole-tree
**commit**, the **land** that publishes it and releases the claim, and the
**D18 queue block** your final message owes the user, printed at the moment
you are writing that message. The filings those steps land are themselves
one call each (TOOL-98): `./scripts/task.sh file <task|idea> <who> --deps
<csv|-> --files <csv|-> -- <title>` mints the id, writes the row (and a
task's `PLAN.d/<id>.md` stub), and runs `lint`, so a follow-up row costs one
turn, not four — the skills name it as the normal route. `finish` is a thin
sequencer over

```sh
./scripts/task.sh commit <id> corona.<tag> -m "<what shipped, one line>"
./scripts/task.sh land <id> corona.<tag>
./scripts/task.sh lint      # its `idea queue` block is the third step
```

which stay as they are: use them singly when the ritual is not running end to
end — landing after a conflicted replay, committing work in progress you are
not landing yet. `done` is **never** part of either fusion: its value is the
fix-and-re-run loop, and hiding that behind a command whose next step is a
push would be exactly the wrong trade.

Everything below is unchanged by the fusion, because `finish` runs these same
two acts in this same order — publishing is a separate act from recording
(D75), and the first refusal stops the sequence with its own message:

- **`commit` records the WHOLE tree.** Your workspace holds nothing but this
  session's work, so there is no pathspec to build and nothing to hold back —
  the five `git add` classes of the old ritual collapsed into one `git add -A`.
  The safety is containment, not magic: a scratch file left in the tree lands
  at HEAD under your message, so read `git status` before and the printed
  file list after.
- **`land` publishes it.** A fast-forward-only push of your workspace HEAD to
  the board’s copy of the integration branch — the push’s own fast-forward
  rule is the compare-and-swap (D65). If someone landed since you based,
  `land` rebases your commits onto their tip and RE-RUNS the done gate on the
  result — two individually green changes can be red combined — then pushes.
  A lost race is a retry, bounded; five losses in a row means too many agents
  are landing at once — report it.
- **A conflicted replay stops IN your workspace, and you finish it there**
  (TOOL-67). When your work and the landed work touched the same lines, `land`
  leaves the rebase in progress rather than aborting: the conflicted files sit
  in your tree with both sides in them, and it names them. Resolve with your
  ordinary editing tools — keep BOTH sides where they are independent
  additions, read before dropping either side in source — then:

  ```sh
  ./scripts/task.sh land <id> corona.<tag> --continue   # stages, replays, RE-GATES, pushes
  ./scripts/task.sh land <id> corona.<tag> --abort      # or undo it: tree back as it was
  ```

  `--continue` stages what you resolved (it refuses while conflict markers are
  still in a file), finishes the replay and re-runs the gate before pushing —
  the regate is not optional, and it is still owed if you need an extra commit
  in between. Until you do one or the other, `commit`, `done` and a plain
  `land` all refuse and say so — `finish` too, at its commit step, and it
  never absorbs `--continue`/`--abort`: a replay you are resolving by hand is
  not a step in a sequence. The index belongs to git mid-replay. **Do not
  type `git rebase` yourself** — it is denied to agents (D58), relaxing that
  mid-session does not work (the permission map is read once at session start),
  and this flow is the replacement. Fewer conflicts reach you at all since
  `.gitattributes` gives `PLAN.d/*.md` and `SESSIONS.d/*.md` `merge=union`:
  two sessions appending distinct blocks to one brief merge with no human.
- **The claim is released at `land`, not at `done`.** Between the marker
  existing in your tree and existing on the integration line the task is still
  yours; releasing earlier would let another checkout claim a finished task.
  Landing without a marker is allowed (work-in-progress) and keeps the claim.
- **A broken `PLAN.md`/brief anchor is reported by `commit`, after the commit
  lands** (`TOOL-58` unchanged): `done` ran the citations leg before you wrote
  your section, so the helper re-runs it whenever `PLAN.md` or a `PLAN.d/`
  brief is in the commit. It warns and never refuses. Fix the anchor and
  commit again — left alone it turns the NEXT lander’s regate red for a line
  they did not write.
- **Afterwards, from the primary checkout:** `./scripts/task.sh sync`
  fast-forwards the user’s checkout to the landed line when wanted — and
  **sweeps** every landed, clean, claim-free workspace while it is there
  (TOOL-66: each holds ~1 GB of build cache, so reclamation is the default,
  not a chore). `./scripts/task.sh workspace remove <id>` retires one tree
  by name, `workspace sweep` retires all reclaimable ones; every path
  refuses while anything is uncommitted, unlanded or still claimed, so all
  three are safe to type.
- **Remove your own scratch files outside the repo before you report.** `sync`
  reclaims the workspace, but scratch written outside it — under `/tmp` or the
  opencode temp dir (extraction staging, `sed`/`cp` scratch, probe outputs) —
  is yours to delete, and nothing else sweeps it. Delete only what your own
  session wrote. `opencode.json` deliberately grants no blanket `rm`/temp-dir
  `allow`, so the deletion still prompts the user to accept; this line is the
  duty, not a permission (TOOL-383).
- **The primary checkout works too** (the user’s solo flow): `commit` is the
  same whole-tree commit with ONE guard kept from the shared-tree era — it
  REFUSES outright when a dirty path is inside a live foreign claim, because
  that is two sessions’ work in one tree (the fe095c8 shape) — and `land`
  pushes the local branch up to the board so workspaces base on it.
- **Never push to `origin`, never amend, never rebase by hand.** The user
  reviews and pushes `origin`; every board push and every rebase happens
  inside `task.sh` (D63) — including the conflicted one above, which is what
  makes this rule followable rather than a dead end (TOOL-67). The repo-local
  `opencode.json` still allows exactly `git add` and `git commit` as typed git
  commands (tracked since D58).
- A **released** (not completed) claim commits nothing — and its workspace
  KEEPS the abandoned work for inspection (`release` prints the path).
  `workspace remove` refuses unlanded work, so nothing is lost silently.

If the helper cannot run (no git, or a repo state it refuses), the fallback is
now honest to the model: commit everything in YOUR OWN worktree with plain
`git add -A` and `git commit -m "<id>: …"` — never in a tree another session
might share — and leave landing for a re-run of `task.sh land`.

### Claimless filings and the busy board (TOOL-423)

A session holding no claim still files rows — task-proposal follow-ups after
`land`, an evaluation's "Do now" filings, user-ordered roadmap work — and its
landing route is `task.sh file … --land`, which works under a BUSY board:
the artifacts are new, path-disjoint files (enforced — a path already in
HEAD refuses), the lost-push race retries itself, and the only refusals left
are a dirty tree and a filer that itself holds a live claim (a claimed
filing rides the finishing commit instead). Do not hand-commit a filing the
route can land — the hand route below exists for the one thing `--land`
refuses to touch.

**The one shared-file edit a claimless filing may need** is the ordering
edge lint demands when the new row overlaps an existing row that must run
AFTER it (blocking a near-term row behind a wave-90 one is not ordering, it
is burying). That edit goes in the FOREIGN row — a dep added, a dated note
appended to its title naming who and why (the TOOL-305 in-row shape) — and
it takes the guarded hand route, measured twice on 2026-08-17:

1. verify the primary agrees with the board (`git fetch board` — the tips
   must match; `task.sh sync` if behind);
2. `git add` ONLY the enumerated filing artifacts and the amended row, then
   commit;
3. `./scripts/task.sh land <new-id> <who>` in the same breath;
4. re-verify the tips agree. A lost race is: `git stash -u`, `task.sh sync`,
   `git stash pop`, re-verify, re-commit, land again — never `git rebase` by
   hand (D58), and never leave the commit sitting unlanded: an unlanded
   primary commit plus a neighbour's landing is exactly the main/board
   divergence that needed a human on 2026-08-17.

Anything wider than an ordering edge — rewriting another row's scope, a
brief you did not file, `PLAN.md` — still needs a claim (TOOL-247).

### Report the queue, every session, whatever the task was (D18)

**This is unconditional and it does not depend on any skill**, and since D41 it
is mechanical, not composed by hand:

1. Paste the **`idea queue` block** — the open count and every `decide` row with
   its question — into the final message verbatim. `finish` prints it as its
   last step (TOOL-76), so in the ordinary session it is already in front of
   you; `./scripts/task.sh lint` prints the same block any time you need it
   again. That block exists precisely so this duty costs no command of its own;
   `decide` means only the user can answer, and nothing else in the repo
   repeats those questions, so a bare id or a skipped block silences them
   (measured: of the ten rows that ever reached `decide`, the only two exits
   happened in the one session where the user had the questions in front of
   them).
2. When the open count is **15 or more**, say so and recommend the user order
   a triage pass — since D42 no standing task runs one.
3. **Recommend one question only when it is actually urgent** — an *available*
   task will make the answer expensive if it lands first. Name that task. When
   nothing is at risk, recommend nothing rather than manufacture a ranking.

Do not restate this rule anywhere else. It was previously stated only inside the
`idea-capture` skill, whose own description scopes it to *appending* rows, so the
agent with nothing to file — the one whose report is shortest — never loaded it.
That is why it lives here, in the section every agent reads on the way out.

### The sign-off

When the work is genuinely finished — the task is `done`, `PLAN.md` is updated,
the board is reported, and you are not waiting on anything — close the final
message with this line, as its own paragraph, exactly:

    Done for now 🎉 Thank you for your cooperation.

The emoji is requested explicitly by the user, which overrides the usual
no-emoji default. Keep it.

It is a **signal, not decoration**: it is how a reader tells an agent that
finished apart from an agent that merely stopped. So do not write it when:

- you are mid-task, or `done` refused;
- you released a claim without completing the work — say what blocked you;
- you are asking a question or offering options, including "what next?";
- you are reporting a blocker and waiting on someone.

**The D18 queue report is not "asking a question" for this purpose.** It is a
standing re-report of questions that were already open before your session and
will still be open after it, so it never blocks the sign-off — otherwise the rule
above would retire the sign-off entirely, which is not the intent. The test is
whether *your work* is waiting on an answer: if you can end the session either
way, sign off; if you genuinely cannot proceed until the user chooses, do not.

If in doubt, leave it off. A missing sign-off costs nothing; a false one claims
the work is complete when it is not.

## Non-negotiable invariants

Violating any of these requires an explicit decision recorded in `PLAN.md`.

1. **Purity split — two packages since `SETUP-3`.** `geometry/`, `camera.rs`,
   `kernel/`, `model/`, `command/` and every other pure module live in
   **`crate/`** (`aurora-kernel`, the `aurora` crate), whose manifest names
   glam, bytemuck and log and **cannot** name `wgpu` / `wasm-bindgen` /
   `web-sys` / `js-sys`. The GPU/DOM boundary — `renderer.rs`, `scene.rs`,
   `wasm_api/` and the WGSL — is **`crate-wasm/`** (`aurora-wasm`), which
   depends on the kernel; there is no edge back. So a pure module naming the
   GPU stack is a **compile error**, not a convention: that is what the split
   bought, and it is why `crate/tests/purity.rs` now scans the kernel with an
   empty allow-list.
   Inside `aurora-wasm` the three modules stay `#[cfg(target_arch = "wasm32")]`
   and its GPU dependencies stay target-gated with them, which is what keeps
   `cargo test` running on the host in ~1s without building the GPU stack.
   Protect both halves.

   The converse holds too (**D40**): a wasm-gated module holds only code that
   genuinely names the GPU/DOM stack, and never a `#[cfg(test)]` module — no
   runner compiles one (`cargo check` does not build `#[cfg(test)]` at all), so
   such tests silently do not exist. Logic and its tests go in a pure module.

2. **f64 in the kernel, f32 at the GPU.** All geometry, topology, tolerance and
   camera math is f64 (`glam::DVec3` / `DMat4`). Conversion to f32 happens only
   in `kernel/tess.rs` and at `Globals`/`ObjectData` upload. Never store model
   coordinates as f32.

3. **Model-origin offset.** Coordinates handed to the GPU are relative to a
   document origin offset, so f32 precision holds at site scale.

4. **Tolerance is explicit.** Every kernel algorithm takes `&Tolerance`. No
   global, no default parameter. Tolerant comparison is NOT transitive — do not
   write code that assumes it is.

5. **Z-up, right-handed, 1 unit = 1 metre.** Matching Revit/AutoCAD/Rhino, not
   the Y-up graphics convention. Footprints in XY, extruded along +Z.

6. **The JS layer is thin chrome.** Rust owns the canvas and its own
   `requestAnimationFrame` loop. No per-frame work crosses the JS/WASM boundary.
   Command parsing, tool state machines, and all geometry live in Rust.

7. **Entities are referenced by generational id, not index or `Rc<RefCell<>>`.**
   Arenas snapshot cleanly for undo and serialize without cycles.

8. **When two designs both satisfy the invariants above, take the one that will
   not need a breaking change later** (**D12**). Name the extension you are
   leaving room for; if you cannot name one, this rule does not apply and the
   simpler design wins.

   The roadmap is the evidence, not speculation. `PLAN.md` already warns that
   hardcoding `z = 0` means rewriting all six Phase 3 tools — CPlanes are Phase 5,
   so a point type with no frame field is a known future rewrite, not a
   hypothetical one. The same test applies to units (`Angle`, not a bare `f64`
   whose degrees-or-radians depends on a field name), to identity (an opaque id,
   not a raw index), and to accepting syntax (adding an accepted form is
   backwards-compatible; removing one is not — so when unsure, reject it now and
   reserve it).

   Two things this rule is **not**: it is not licence to build the extension
   before it is needed — leave *room*, write the code for today — and it is not a
   reason to add a dependency, widen file ownership, or exceed your claimed task.
   Future-proofing that violates invariants 1-7 or the ownership rules is just a
   violation with a nicer excuse.

9. **A doc-only row shadowing code rows' files is purchasable only with the
   trade recorded in the buyer's brief** (TOOL-300 precedent): the price paid
   (the overlaps accepted), the un-gating it buys, and the narrowing plan. An
   unrecorded shadow is a lint finding; the pattern itself is not forbidden.

## Commands

| Command | Purpose |
| --- | --- |
| `pnpm dev` | Build WASM (dev) + Vite dev server |
| `pnpm build` | Build WASM (release) + production build |
| `pnpm test:core` | `cargo test` — the primary test suite |
| `pnpm test:core:quiet` | The same suite, per-binary totals only, plus one final `TOTAL: <n> tests pass, …` line (TOOL-385 — the one aggregated number; grep for `^TOTAL:` instead of re-running or hand-summing the per-binary lines) — **run this one mid-session**: it prints 48 lines where `test:core` prints 1,322 (~26 k tokens a run, carried in context for the rest of the session), and a failure still prints in full. On a terminal stderr also carries a `binary k of M` counter (TOOL-392); piped it stays byte-identical |
| `pnpm check:core` | The four **Rust** legs `done` runs, quiet: tests + host `clippy -D warnings` + `fmt --check` + the wasm32 clippy the host legs never read. Four of `done`'s legs, **not all of them** — see "The `done` gate" below for the other four, one of which refuses rows that never touch Rust. **Run this before `done` — and any time you touch Rust** — a green `test:core:quiet` proves nothing about the clippy/fmt legs (TOOL-190's break escaped to the next session's `done`, 2026-08-14). Needs the wasm32 target installed; without it the fourth leg fails on any machine — that is `done`'s own hard refusal, not the alias being wrong |
| `pnpm typecheck` | `svelte-check` |
| `pnpm lint:core` | `cargo clippy -D warnings` + `cargo fmt --check` |
| `pnpm verify:supply-chain` | Assert the install-time hardening is in force |
| `./scripts/task.sh lint` | Assert the task graph is coherent |
| `./scripts/task.sh selftest` | Run `scripts/task_selftest.sh` (the task-graph suite) — **the full suite is for the `done` gate and CI, not for iteration; debug ONE chunk at a time** (TOOL-393, recipe below). **Run it backgrounded with a log, never in the foreground of a tool call** — it is minutes long by design, and a wedged fixture otherwise burns the turn to the harness timeout with nothing captured: `setsid nohup env AURORA_PROGRESS=1 bash scripts/task_selftest.sh > /tmp/selftest.log 2>&1 < /dev/null &`, then poll `kill -0 <pid> 2>/dev/null && echo running || echo done` and read the log. **Both of those extra words are load-bearing, measured 2026-08-17.** `setsid`: a plain `nohup … &` is killed with the process group when the launching tool call hits its own timeout — a full run died that way at chunk 12 with no summary line, and only the log's mtime said so. `AURORA_PROGRESS=1`: the `chunk k/N` counter (TOOL-392) auto-detects a **terminal** on stderr, so redirecting into a log — i.e. doing what this row tells you — suppresses the one signal that distinguishes progress from a wedge; forcing it on puts all 14 `chunk k of 14 started: <section>` lines *into the log*, where a poll can read them. Piped output is otherwise byte-identical. (Measured 2026-08-17: an awk function missing a loop variable from its local list clobbered the caller's loop counter and printed one row in an infinite loop, wedging the downstream `sort`/`cut` on a pipe that never closed.) |
| `./scripts/task.sh file <task|idea> <who> --deps <csv|-> --files <csv|-> -- <title>` | File a follow-up row: mint + write row/brief + lint in one call (TOOL-98) |
| `./scripts/task.sh start <id> <who>` | Open the session: mint + claim + workspace in one call (TOOL-76) |
| `./scripts/task.sh finish <id> <who> -m "…"` | Close it: commit + land + the D18 queue block, in one call (TOOL-76) |
| `./scripts/task.sh workspace <id> <who>` | Your isolated worktree for the session (D75) |
| `./scripts/task.sh land <id> <who>` | Publish commits to the integration line (D75) |
| `./scripts/task.sh land <id> <who> --continue` | Finish a land whose replay stopped on a conflict you resolved (TOOL-67); `--abort` undoes it |
| `./scripts/task.sh sync` | Fast-forward the primary checkout to the landed line; sweeps landed, claim-free workspaces (TOOL-66) |
| `./scripts/task.sh roadmap` | Read-only graph dataset for the show-roadmap skill (TOOL-386): counts, pins, critical path, per-row unblock closures — one derivation, surfaced for rendering, never re-parsed elsewhere |
| `cargo fmt --manifest-path Cargo.toml --all` | Reformat both members — workspace-wide is SAFE since D75: the tree is yours alone |

`~/.cargo/bin` must be on `PATH`.

### The `done` gate: every leg, and how to read a refusal (TOOL-393)

**`done` runs eight legs, not four**, and the ones nobody expects are the ones
that refuse. In order, stopping at the first red:

| Leg | When it runs |
| --- | --- |
| `citations` | always — plus your own `PLAN.d/<id>.md` anchors |
| `tests` | always (`cargo test`) |
| `clippy` | always (host, `-D warnings`) |
| `fmt` | always (`cargo fmt --check`) |
| `wasm` | always (`clippy --target wasm32-unknown-unknown`); a missing target is a hard refusal, never a skip |
| `shellcheck` | **when your row owns any `.sh`** — and it always includes `scripts/task_selftest.sh`, *even when your row does not declare it* |
| `selftest` | same trigger: your row owns a shell script |
| `web` (`typecheck`) | when your row owns `.svelte` / `.ts` / `tsconfig` — builds `pkg/` first, then `svelte-check` |

The last three are why a row that touches no Rust at all still takes minutes,
and the `shellcheck` leg is the one measured to surprise people: mid-TOOL-396 a
session editing **only** the selftest was refused by a leg it did not know the
gate had, because nothing outside `task.sh` named it.

**On a refusal, log the run and read the file — do not grep the stream.**

```sh
./scripts/task.sh done <id> <who> > /tmp/done.log 2>&1; rc=$?
```

One run writes the whole verdict, and the failing leg reads in full. The
measured anti-pattern (mid-TOOL-396) was re-running the multi-minute gate once
per `grep FINDING|FAILED` guess: minutes per guess, for output that was already
on the floor the first time. The user's words: "log it to a file so we can read
all instead of guessing with grep."

#### Debug the selftest CHUNK-FIRST, never the full suite

The suite is 14 independent chunks. A chunk is seconds; the whole suite is
minutes plus reassembly. So when a check is red, re-run **its chunk alone**
until it is green, and only then pay for a full run:

```sh
SELFTEST_CHUNK=<n> SELFTEST_COUNTS=/tmp/selftest.counts bash scripts/task_selftest.sh
```

**You do not have to work out `<n>` yourself.** Every red check now names where
it lives, and the tail of a red log names the chunk plus the exact command to
type next:

```
  FAIL  <the check>
        chunk 5 of 14 -- section "<the chapter it sits under>"
        ---- last output (exit 1) ----
...
failing chunk(s): 5 (<label>), 9 (<label>)
debug ONE chunk first (seconds, not the whole suite):
  SELFTEST_CHUNK=5 SELFTEST_COUNTS=/tmp/selftest.counts bash scripts/task_selftest.sh
```

The full suite stays the gate: `done` and CI run all of it, `--jobs 1` is the
sequential reference the parallel run must agree with check for check, and
`--lint-chunks` asserts every chunk still parses alone. Iterating on it is what
this rule forbids — measured mid-TOOL-386, a session ran the whole suite to
observe one fixture defect and had started a second full run before the user
stopped it.

#### Coordination shell must be BSD-clean, and bash 3.2 is the floor

`scripts/task.sh`, `scripts/task_selftest.sh` and `scripts/check_citations.sh`
run on **macOS as well as Linux**, so a GNU-only construct is not a style
problem — it reddens the gate for every script-owning row on a Mac, on a tree
where nothing is actually wrong. `shellcheck` does **not** catch this class, so
prose is the only guard:

- **bash 3.2** is the floor (macOS ships it): no associative arrays, no
  `wait -n`, no `${var^^}`, no `mapfile`.
- **`sed`**: use the two-line `a\` append form, never GNU's one-line
  `a TEXT`; no `sed -i` without an argument (BSD requires one).
- **`awk`**: no `gensub`, no `length(array)`, no literal newline in a string;
  pass values with `-v`.
- **`sort`** has no `-V`; **`grep`** has no `-P`; **`mktemp -t`** differs
  between the two — check the existing call sites before adding one.
- **`date`**, **`stat`** and **`readlink -f`** all differ; the scripts already
  carry portable spellings. Copy the neighbouring one rather than inventing a
  new one.

The price of not writing this down was four board rows on one defect class:
TOOL-157 (six macOS base-tree reds — every script-owning row's `done` was red
on a Mac until it landed), TOOL-172, TOOL-174 (needed a real Mac to reproduce,
so it cost a round trip to hardware the agent did not have) and TOOL-387 (the
BSD `sed` append form). If you cannot test on macOS, prefer the spelling
already used in these files and say in your report that the portability leg is
untested on your machine.

### Progress indication (TOOL-392)

On a terminal, the long gates name their position on **stderr**: the selftest
prints one `chunk k/N` line per chunk (the chunk's own first section header,
from its own `# @chunk` manifest), `done`'s tests leg counts cargo binaries
(`binary k of M`, M from `cargo metadata`), and `finish`/`land` name their
current step (`finish step 2 of 3`, `land attempt k/N`). **Piped output is
byte-identical to before** — the selftest pins that — so CI logs and `OUT=`
captures never change shape. `AURORA_PROGRESS=1` forces the lines on (the
selftest's own seam, and the CI-wedge debugging tool: force it in a CI log
and a stalled chunk names itself); `AURORA_PROGRESS=0` forces them off.

**Set `AURORA_PROGRESS=1` on every backgrounded run you intend to poll.** The
auto-detection is right about the pipe and wrong about your intent: an agent
redirecting to a log is not a CI job that wants clean output, it is the reader
who most needs to know which chunk is running. Measured 2026-08-17: four
logged runs in one session emitted zero progress lines, and a run that died
mid-suite was diagnosed from file mtime instead of from the `chunk 12 of 14
started` line that would have named it.

### Formatting (crate-wide since D75; the D35 leaf-file rule is superseded)

`cargo fmt --manifest-path Cargo.toml --all` is the normal way to format now.
**`--all` is not optional at a workspace root**: without it cargo formats "the
current package", and the root manifest is virtual, so it exits with
`Failed to find targets` (`SETUP-3`).
It rewrites every file in both crates — which is exactly why it was banned for
two days of this repo's history and why it is fine today: in the shared tree
it twice reformatted (or nearly reformatted) other agents' in-flight work
(`0.4d`'s near-miss became D35; on 2026-08-08 a session ran one with eight
files across three live claims dirty), and in a D75 workspace there is no
other agent's work in the tree to damage. The incidents stand in the decision
log under D35, now superseded; the sharp edge that `rustfmt <file>` descends
into declared child modules stopped mattering for the same reason.

In a workspace: format freely. In the primary checkout: it is the user's tree
— format crate-wide only when your session is the only thing editing it,
which under D75 is what the primary is for.

Rows owning `.svelte`/`.ts` files: `node_modules` is per-workspace and
on-demand — `pnpm install --offline --frozen-lockfile` links it from the
store in ~0.3 s (measured, D75) before `pnpm typecheck`.

**And `pnpm build:wasm:dev` before that typecheck, every time** (`IDEA-203`):
`svelte-check` reads the GENERATED `pkg/*.d.ts`, so it is comparing the chrome
against whatever WASM surface was last built — not against your source. A
fresh workspace has no `pkg/` at all and prints unresolved-module errors that
read as your own breakage; a `pkg/` left over from an earlier commit prints
*false* type errors against a boundary that has since changed. Both were
measured on 2026-08-12, when a stale `pkg/` in the primary checkout produced
**23 phantom errors** naming methods that exist in Rust. The build is ~10 s.
`task.sh done` already does this for you (it runs the build first, then the
typecheck) — it is only the hand-run mid-session check that misleads.

### Never `npx`, `pnpm dlx`, or `npm install <pkg>` (D22)

**Not even to check your own work, and not with `--yes`.** If a tool is not
already in `devDependencies` or on the system, you do not have it; say so in your
report and move on. This is a hard rule, not a preference, because fetching a
package is the one action in this repo that runs someone else's code on the user's
machine — and every guard the repo has is a **pnpm** guard, which `npx` and `npm`
do not read:

| Guard | `pnpm install` | `npx` / `npm install` |
| --- | --- | --- |
| `minimumReleaseAge` (3-day quarantine) | enforced | **ignored** |
| `onlyBuiltDependencies` allowlist | enforced | **ignored** |
| `pnpm-lock.yaml` version pinning | enforced | **bypassed** |

Measured, not assumed: `npx --yes shellcheck@latest` was run in this repo on
2026-08-06 to lint a shell script. It installed `shellcheck@4.1.0` **published
minutes-to-days earlier for all the quarantine knew**, plus five transitive
dependencies, and its binary is not in the package — a script fetches and
decompresses a 70 MB tarball at runtime. The manifest also carries a `prepare`
lifecycle script (`npx ts-patch install`, `npx husky install`); `prepare` is a
standard lifecycle hook and is **not** covered by `enablePrePostScripts`, which
governs only `pre`/`post` hooks around our own named scripts. One command, `@latest`,
zero quarantine, arbitrary code. That cache entry has been deleted.

So: **shellcheck comes from `brew install shellcheck` or from CI, never from npm.**
CI's `scripts` job apt-installs it and is the gate; if you do not have it locally,
that is the correct state and the CI job is your check.

The narrow exception is a **system** package manager the user controls (`brew`,
`apt`, `rustup`, `cargo install --locked`) — and even then, ask first rather than
installing on someone's machine unprompted.

## Testing conventions

Tests assert **mathematical invariants**, not data shapes — volumes via the
divergence theorem, matrix finiteness, NDC depth ranges, struct sizes matching
WGSL, topology validity. Follow that style. There is deliberately no JS test
runner; keep logic in Rust so `pnpm test:core` covers it.
