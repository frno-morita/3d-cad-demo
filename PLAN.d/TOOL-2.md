### TOOL-2 — CI, and a permanent selftest for the TOOL-1 bug class (done 2026-08-05)

Shipped as specified; the brief below is kept because it is the rationale, and
what changed against it is recorded at the end of this section.

Called for at 0.9 and now overdue: multi-agent work is exactly the situation
where nobody notices a break until three agents have built on it. Zero
dependencies, brand-new files, no conflict surface — ideal surplus-agent work.

Depends on `TOOL-3`, which changed `done`'s interface — otherwise the selftest
would be written against behaviour that is about to move, and `TOOL-3` would have
to edit a file `TOOL-2` owns.

- `.github/workflows/ci.yml` — run `pnpm test:core`, `pnpm lint:core`,
  `pnpm typecheck`, and **`cargo check --target wasm32-unknown-unknown`**. That
  last one is not optional: `renderer.rs`, `scene.rs` and `wasm_api.rs` are all
  wasm-gated, so `done`'s host-only `cargo test` cannot see them, and a task can
  leave the application broken with a green gate — exactly the trap waiting for
  `0.7`. `pnpm typecheck` matters for the same reason: `Projection` and
  `StandardView` cross into TS. Add `shellcheck scripts/*.sh` too: it is **not
  installed locally** (checked), so `TOOL-1`'s bug class has no automated gate at
  all. `SC2015` and friends would have caught it.
- **The selftest must execute `done`'s success path end to end**, on a synthetic
  task whose checks all pass — not merely assert exit codes around it. Added
  2026-08-05 after `done` was found broken for *every* task by a `mktemp`
  template with no `X`s (see the blocker section): `set -euo pipefail` aborted the
  function before the first check ran. `TOOL-1` fixed exit codes, `TOOL-3` and
  `TOOL-4` each extended `done`, and none of the three left a test that runs it
  green, which is how a one-character bug survived all of them. A test that only
  exercises the *refusal* path would still miss it, because refusal is what the
  bug looks like.
- `scripts/task_selftest.sh` — make `TOOL-1`'s throwaway harness permanent. The
  trick that makes this easy: `task.sh` derives `ROOT` from `BASH_SOURCE`, so
  copying it into a temp directory alongside a synthetic `.aurora/tasks.tsv`
  gives a fully isolated graph **without touching the script or the real
  `.aurora/` state**. Do not add env-var overrides for `TASKS`/`CLAIMS`/`DONE`;
  they are not needed and would widen the interface.
  `TOOL-3` built exactly this as a throwaway and it reached **41 checks**, so
  port it rather than starting over. It also needs a synthetic *crate* in the temp
  root (a two-line `Cargo.toml` plus a `lib.rs`) so `done` can be driven to both
  pass and fail on demand — that is what makes the failure paths testable at all.
  Cover: the exit-code matrix (`next` available → 0, **`next` with nothing
  available → 3**, `mine` with *and* without claims → 0, `claim` on held → 1,
  blocked → 1, unknown id → 2, unknown subcommand → 2, `release` twice → 0);
  usage **output**, not just its code — that omission is how `TOOL-1` shipped a
  regression; `done` on a red tree refusing while retaining the claim; the
  attribution block with and without a live foreign claim; and `--force` with a
  reason → 0, without → 2, plus the `forced` / `reason` / `forced_failure` fields
  in the marker and the `FORCED` flag in `status`.
  Verify the suite against a deliberately broken copy before trusting it — the
  `TOOL-3` harness was checked against the pre-`TOOL-1` script and caught 19
  regressions, so it is not vacuous.
  One trap worth repeating: when a task completes, its claim is released, so a
  test that expects a live foreign claim must hold a *different, still-claimed*
  task. Getting this wrong produced three false failures in `TOOL-3`.
- Do not run `cargo test` from the selftest — `done` shells out to it, so the
  selftest must exercise only the read-only subcommands plus `claim`/`release`.

#### What TOOL-2 shipped, and where it departed from the brief

The one deliberate departure is the last bullet above. It reads as "never run
cargo from the selftest", which is incompatible with the 2026-08-05 addition
requiring `done`'s **success path end to end** — and the success path is four
cargo invocations. Resolved by reading the bullet as what it was defending: the
selftest must never run cargo against the **real** crate, whose state belongs to
other agents and whose failures would be theirs. So the sandbox contains a
synthetic dependency-free fixture crate, and every cargo invocation is against
that. `ROOT` comes from `BASH_SOURCE`, so `.aurora/` and `crate/` in the repo are
never read or written. Runtime is a few seconds; the fixture pulls no
dependencies and therefore needs no network.

- **100 checks**, up from the `TOOL-3` harness's 54, and verified against six
  broken copies (listed in the session log). `scripts/task_selftest.sh [path]`
  takes the script under test as an argument, which is how that verification is
  reproduced — re-run it after any change to `task.sh`.
- **Assertions are on exit codes, marker-file contents and stable anchors only.**
  Never on full message wording: `done`'s prose belongs to `task.sh`'s owner, and
  `TOOL-5`'s brief already anticipated this conflict. Rewording a refusal must
  not turn the suite red.
- **The fixture crate has five modes, each failing exactly one leg** — so a check
  asserting "clippy refused" cannot be satisfied by an accidental test break. The
  `wasm_fail` mode reproduces `TOOL-4`'s non-vacuity proof in permanent form:
  host `cargo test` is asserted to **pass** on the same tree that the wasm32 leg
  refuses.
- **The wasm-dependent checks skip rather than fail** when the target is not
  installed, matching `done`'s own behaviour, and the skip is counted and printed
  so a silently degraded run cannot pass for a full one.
- **CI runs the pnpm scripts**, so CI and `done` cannot drift; the wasm32 check is
  the sole hand-written line because no pnpm script exists for it. The `web` job
  must run `pnpm build:wasm:dev` before `pnpm typecheck`, since `pkg/` is
  generated and gitignored but `tsconfig.app.json` includes `pkg/*.d.ts`.
- **`shellcheck` earned its place immediately**, flagging SC1010 in the new
  selftest (`run done A` parses `done` as the loop keyword). `scripts/task.sh`
  was already clean, so nothing outside this task's two files was touched.

