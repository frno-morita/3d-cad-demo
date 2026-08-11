### TOOL-11 — scope `done`'s gate to the task's own files (D23, 2026-08-06, done 2026-08-08)

**The rule is D23**; this row implements it. Read that entry first — it records
why both simpler answers were refused, and the npm `shellcheck` measurement, so
that neither is re-proposed here.

**What done looks like.**

1. `done` runs the four Rust legs for every task, unchanged.
2. It additionally runs `shellcheck` on the task's own `scripts/*.sh` **and**
   `scripts/task_selftest.sh` when the finishing row's `files` contain a `.sh`,
   and `pnpm typecheck` when they contain a `.svelte`, `.ts` or `tsconfig*`.
3. A pure-Rust task's output is byte-identical to today's: no Node, no
   `node_modules`, no `pkg/`, ~1 s.
4. When a required tool is absent, `done` **refuses** and prints the sanctioned
   install command (`brew install shellcheck` on macOS, `apt-get install
   shellcheck` on Linux) — never `SKIPPED`, and never an npm package (D22, D23).
5. `task_selftest.sh` gains cases for both directions: a synthetic Rust-only row
   must not invoke the shell leg, and a synthetic row owning a `.sh` must fail
   when that script is broken. The selftest already builds a synthetic graph and
   crate in a sandbox, so this is a new case, not new machinery.
6. **`scripts/check_citations.sh` runs on every `done`, unconditionally** — added
   to this row by `0.6a`, 2026-08-07, with the evidence below. It is the one leg
   here that is *not* scoped by `files`, and deliberately: the file it protects is
   `PLAN.md`, which **every** row edits (the session-log duty) and **no** row owns,
   so ownership cannot select it. It is also free by D23's own test — pure
   `awk`/`grep`, no Node, ~0.1 s — so it does not cost a pure-Rust task the
   property item 3 protects.
7. **The `pnpm typecheck` leg of item 2 must run `pnpm build:wasm:dev` first** —
   added to this row by `0.7c`, 2026-08-07, with the evidence below. `svelte-check`
   does not build anything; it reads the *generated* `pkg/*.d.ts` that
   `tsconfig.app.json` includes, so `pnpm typecheck` alone compares the chrome
   against whatever WASM surface happens to be on disk. Item 3 is unaffected: this
   is inside the leg that only fires when the row owns a `.svelte`/`.ts` file.

**Evidence for item 7, measured this session rather than argued.** `0.7c` changed
`add_extrusion`, then in `crate-wasm/src/wasm_api/objects.rs`, to take `&[f64]` and
`src/lib/aurora/state.svelte.ts` to build a `Float64Array`. (Quoted rather than
cited: `2.13` deleted that export, so the evidence is history and the anchor
would not resolve. The item it argues for is unaffected — the two-step order
is about `pkg/`, not about this call.) Against a stale `pkg/`
those two edits are a **type error** — the old `.d.ts` declares
`addExtrusion(footprint: Float32Array, …)` — so a `done` that ran `pnpm typecheck`
bare would have refused a correct change. The converse is worse and is the reason
this is item 7 rather than a note: a row that changes only the Rust signature
type-checks the *unchanged* chrome against the *old* `.d.ts` and passes, which is
a green leg that compared nothing. Both directions are the same missing step. CI's
`web` job already does it in the right order
(`.github/workflows/ci.yml#Build the WASM package (typecheck needs pkg/*.d.ts)`)
and its comment explains why; `done` needs the same two steps, not one.

**Evidence for item 6, measured rather than argued.** During `0.6a`'s session
`./scripts/task.sh done` printed `tests OK / clippy OK / fmt OK / wasm OK` while
`./scripts/check_citations.sh` was reporting a finding in the same tree:
`0.3b` was mid-flight and its rewrite of `crate/src/kernel/topo/id.rs` had already
removed the line that this file's `IDEA-54` session-log entry cites by anchor — the
finding is reproduced here in prose rather than in citation form, because writing
it as a citation would make this paragraph a second finding. So the gap is not
hypothetical — the first row to exercise D24 against a *rename* found that `done`
cannot see it, and `.github/workflows/ci.yml#run: ./scripts/check_citations.sh` is
the only thing that can, which means the discovery lands on CI after the push
rather than on the agent who caused it. That is precisely the shape of failure
`TOOL-4`'s wasm leg was added to prevent.

**What item 6 must not do:** it must not become a *scoped* leg keyed on whether
the finishing row's `files` are cited by `PLAN.md`. The citing prose and the cited
symbol are in different files by construction, so ownership is the wrong selector
and computing it would reintroduce exactly the blind spot. Run it always or not at
all.

**What it must not do.**

- **Do not make the Rust legs depend on Node.** That is the boundary D23 turns
  on, and `.github/workflows/ci.yml#is deliberately absent` is the precedent.
- Do not read the task's *diff* to decide which legs to run. The `files` column
  is the declared ownership and is what `claim` printed; a diff-driven gate would
  silently change behaviour when an agent edited less than it claimed.
- Do not fetch a tool. D22 is absolute, and D23 records the measurement for the
  one package that looks like an exception.

**Note on `typecheck`'s cost, so it is not a surprise:** it needs
`pnpm install` **and** `pnpm build:wasm:dev`, because `bridge.ts` imports
`../../../pkg` and `tsconfig.app.json` includes `pkg/*.d.ts` — `.github/workflows/ci.yml#Build the WASM package`
explains exactly this. That is ~1-2 minutes, paid only by a task that owns a
front-end file.

**As built (2026-08-08).** Seven legs, in cost order: `tests`, `clippy`, `fmt`,
`wasm`, `citations`, then `shellcheck` + `selftest`, then `pkg` + `typecheck`.
Selection reads `files:` through `scripts/task.sh#owned_shell_scripts` and
`scripts/task.sh#row_owns_web_input`, both of which resolve a declared
**directory** as well as a file — the same containment rule `overlaps()` applies,
so a future row owning `scripts` is gated rather than exempt.

Four decisions the brief left open:

- **`pnpm install` is refused, not run.** Item 2 needs `node_modules`, but a gate
  that fetches packages on an agent's behalf is the shape D22 exists to prevent,
  three-day quarantine or not. An absent `node_modules` is a missing prerequisite
  and takes the item-4 path like any other.
- **A declared script that is not on disk refuses too.** Checking only the
  scripts that happen to exist is item 4's silent skip one level down: a row
  whose `files:` column has drifted would gate on its neighbours and report OK.
- **The install command is chosen from the package manager actually present** —
  `brew`, `apt-get`, `pacman`, `dnf` — because the brief's two examples name
  neither of the two systems this repo has run on. Never npm, and the refusal
  cites D22 so the reader can check why.
- **The closing message reports, and does not rule.** It prints the *unticked
  checkbox* line and/or the row's own `###` heading line, whichever PLAN.md
  actually has, with line numbers. Most rows have only a heading; `2.2` has both;
  a row with neither is told so rather than sent looking.

**A missing tool is provable in only one direction per machine**, so
`task_selftest.sh` asserts both and skips the one it cannot run: with shellcheck
present the legs are exercised for real (clean script passes, unclean refuses,
red suite refuses), without it the refusal-not-skip path is. CI has shellcheck;
agent machines mostly do not. Neither direction is ever silently untested.

**One trap, met while writing this row:** a comment line that *opens* with
`# shellcheck` is parsed as a directive, so an ordinary wrapped sentence became
SC1073/SC1072 — an error, in the file that implements the check. Keep the word
mid-line.

