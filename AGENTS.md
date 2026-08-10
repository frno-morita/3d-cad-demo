# Aurora — agent instructions

Architecture 3D drawing tool. Svelte 5 chrome over a Rust/WebGPU core compiled
to WASM. See `PLAN.md` for current progress and the decision log.

## Before writing any code

Multiple agents work this repo in parallel. **Claim a task first** so two agents
never take the same work:

```sh
./scripts/task.sh session corona           # mint a session id; any UNUSED single-word stem (the six-name vocabulary is a convenience, not a closed set -- D53; 33 stems served one day)
./scripts/task.sh next                     # what is claimable right now
./scripts/task.sh claim <id> corona.<tag>  # atomic; fails if another agent won the race
```

Pass the minted id to `claim` as the explicit argument — some agent harnesses do
not carry an exported `AURORA_AGENT` between commands, and a claim recorded under
a shell fallback name identifies nobody (measured twice, D37). Ownership keys on
the **stem** (everything before the first dot), so a claim from your earlier
session is still yours. The naming rules live in the `task-coordination` skill.
Keep the id for the end of the session too: `done` and `release` take it in the
same position — see "Finish the claim" below.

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
rows, commit your own work (D45, below), report — then end. Do not claim a
second task in the same session, even when `next` is full and the second task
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
- **A blocked task is not a licence to start another.** If `done` refuses because
  a neighbour's file is red, wait, or release and report. Do not fill the wait by
  claiming something else.
- **The user decides what comes next.** Report the board and stop, even if the
  next task is obvious.

## Ending a session

### Finish the claim, and name yourself (TOOL-40)

The command that completes the task, and the one that hands it back when you
could not finish it, both take your session id in the same position `claim`
takes it:

```sh
./scripts/task.sh done <id> corona.<tag>     # verify, then complete
./scripts/task.sh release <id> corona.<tag>  # could not finish; hand it back
```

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

### Commit your work (D45; mechanics D54/D56, run by `task.sh commit` since D59)

After `done`, the `PLAN.md`/session-log updates and any follow-up filings —
and before the final report — commit what YOUR session touched, with the
command that builds the pathspec for you:

```sh
git status --short          # know what is yours before committing anything
./scripts/task.sh commit <id> corona.<tag> -m "<what shipped, one line>"
```

That is the whole recipe. Do not hand-roll the `git add` / `git commit` pair
any more: the helper does what D54, D56 and D59 each had to be written down for,
at the one moment the pathspec exists.

- **What it names.** Your claim's `files:` list, plus whichever of `PLAN.md`,
  `.aurora/waivers` and `.aurora/pins` actually changed, plus every changed row
  file under `.aurora/tasks.d/` and `.aurora/ideas.d/` (your filings and status
  flips — each a named whole file since D69, listed in the report so a
  neighbour's in-flight row riding along is visible), plus every changed brief
  under `PLAN.d/` (D71 — same per-file treatment, same visibility), plus your
  own `SESSIONS.d/` fragment (matched on your stem — D68), plus
  `.aurora/done/<id>` — which it stages first, because `git commit -- <path>`
  refuses a pathspec git has never seen and the marker is always new (D56;
  eight markers went uncommitted in one evening without it).
- **What it refuses to name** (D59). A source file of yours that a LIVE claim
  also holds is dropped from the commit and reported. This is not fussiness:
  fe095c8 published another agent's half-written `state.svelte.ts` at HEAD
  eight minutes after a completely compliant `done`, because dependents unblock
  at the marker and the neighbour was already editing. Your edits to a dropped
  file stay in the working tree and ride that claim's own commit — an
  attribution smear, not a lost change. **Name it in your report.**
- **A file your task CREATED is staged for you, and named in the report**
  (`TOOL-58`, widening D56). Git commits only paths it already knows, and
  naming an unknown one aborts the whole commit — so the helper runs a second
  `git add`, over untracked paths at or under your own `files:` column and
  nothing else, a third for your new coordination rows under
  `.aurora/tasks.d/` and `.aurora/ideas.d/` (D69), a fourth for your new
  briefs under `PLAN.d/` (D71), and a fifth for your own new `SESSIONS.d/`
  fragment (D68).
  Those five are the only `git add`s in the ritual, and the only ones you
  should run. **Read the list it prints:** ownership is containment here as
  everywhere, so a scratch file left under a directory you own is in the
  commit too. If a path could not be staged at all it is reported as `NOT
  COMMITTED` with git's own error — that one is yours to explain, and widening
  the rule past your claim is still not the answer.
- **Why a pathspec at all** (D54). The index is ONE object shared by every
  agent, so stage-then-commit races in both directions: what you stage can be
  swept into a neighbour's commit landing in your window, and what you staged
  before a neighbour's commit silently *reverts them at the tip* when you
  commit after. A pathspec commit reads the working tree for exactly the paths
  named and disregards the index. Never `-A`, `.`, `-u`, and never a bare
  `git commit`.
- **`index.lock` is a neighbour committing right now.** The helper waits and
  retries; if it still refuses, nothing landed and you can simply run it again.
- **The shared docs are still a seam** (D45), though a smaller one since D69:
  `PLAN.md`, `.aurora/waivers` and `.aurora/pins` are committed WHOLE and are
  never dropped, so if `git status` shows hunks there you did not write,
  another session is mid-flight and your commit takes them with it. The
  helper lists who that can be — live claims, *and* sessions that have run
  `done` but not committed (their lock is gone while their write-up sits
  dirty; measured 2026-08-09, `TOOL-55` swept `F6`'s four files silently).
  Name the sweep in your report. Silence is not acceptable. The session log
  LEFT this seam under D68: fragments are per-session and stem-matched, so a
  neighbour's dirty entry is left for their own commit and named, never swept.
- **A broken `PLAN.md` anchor is reported here, after the commit has landed**
  (`TOOL-58`). `done` runs the citations leg *before* you write your section, so
  the helper re-runs it whenever `PLAN.md` is in the pathspec. It warns and
  never refuses — a refusal would strand the marker. Fix the anchor and run the
  same command again: left alone it turns the NEXT agent's `done` red for a
  line they did not write.
- **Never push, amend, or rebase, and do not touch the remote.** The user
  reviews and pushes. These are also denied by config: the repo-local
  `opencode.json` allows exactly `git add` and `git commit`, and it is
  tracked since D58 so a fresh clone actually carries the guard it reads
  about here.
- A **released** (not completed) claim commits nothing — leave the tree as your
  session-log fragment describes it, unless the user asks otherwise.

If the helper cannot run (no git, or a repo state it refuses), fall back to the
pathspec form it replaces — `git add .aurora/done/<id> SESSIONS.d/<your
fragment> <your new .aurora/tasks.d and .aurora/ideas.d rows> <your new PLAN.d
briefs> <any file your task created>` then `git commit -m "<id>: …" -- <your
files> PLAN.md SESSIONS.d/<your fragment> <those row files> <those briefs>
.aurora/done/<id>` — and check the live claims yourself with
`./scripts/task.sh status` before naming a source path.

### Report the queue, every session, whatever the task was (D18)

**This is unconditional and it does not depend on any skill**, and since D41 it
is mechanical, not composed by hand:

1. Run `./scripts/task.sh lint` and paste its **`idea queue` block** — the open
   count and every `decide` row with its question — into the final message
   verbatim. That block exists precisely so this duty costs one command;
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

1. **Purity split.** `geometry/`, `camera.rs`, `kernel/`, `model/`, `command/`,
   and all other pure modules carry NO `wgpu` / `wasm-bindgen` / `web-sys`
   dependency. Those deps are target-gated in `crate/Cargo.toml`, and
   `renderer.rs` / `scene.rs` / `wasm_api.rs` are `#[cfg(target_arch = "wasm32")]`.
   This is what keeps `cargo test` running on the host in ~1s without building
   the GPU stack. Protect it.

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

## Commands

| Command | Purpose |
| --- | --- |
| `pnpm dev` | Build WASM (dev) + Vite dev server |
| `pnpm build` | Build WASM (release) + production build |
| `pnpm test:core` | `cargo test` — the primary test suite |
| `pnpm typecheck` | `svelte-check` |
| `pnpm lint:core` | `cargo clippy -D warnings` + `cargo fmt --check` |
| `pnpm verify:supply-chain` | Assert the install-time hardening is in force |
| `./scripts/task.sh lint` | Assert the task graph is coherent |
| `rustfmt --edition 2021 <your files>` | Reformat — per-file ONLY, never crate-wide `cargo fmt` (D35, below) |

`~/.cargo/bin` must be on `PATH`.

### Format per file, never crate-wide (D35)

**`cargo fmt` takes no path argument.** It rewrites every file in the crate,
including the ones other agents have dirty in this shared tree right now, so it
is the one routine command that silently damages work you do not own. Reformat
only what your claim owns:

```sh
rustfmt --edition 2021 crate/src/kernel/tess.rs   # the files from your claim
```

*Checking* is always safe — `pnpm lint:core` and `rustfmt --check` write
nothing. It is the write that is banned crate-wide, and it has been run twice
anyway: `0.4d`'s session recorded that a crate-wide run would have reformatted
two other agents' dirty files (that record became D35), and on 2026-08-08 a
session ran one with eight files across three live claims dirty. `task.sh done`
prints this same advice, but only *after* its fmt leg fails — which is after the
damage, and is why the rule is here instead.

**One sharp edge, measured 2026-08-08:** `rustfmt` descends into the modules a
file declares, so running it on a `mod.rs` you own also rewrites every child
module, a neighbour's dirty file included (`--skip-children` is nightly-only;
stable rustfmt 1.9 rejects it, and `--unstable-features` with it). Name the leaf
files, and read `git status` afterwards.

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
