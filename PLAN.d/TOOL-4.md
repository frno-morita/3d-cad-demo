### TOOL-4 — gate the wasm build; warn on duplicate owners (done 2026-08-05)

Two small guardrails, both prompted by real incidents this session rather than
by speculation.

**`done` now runs a fourth check: `cargo check --target wasm32-unknown-unknown`.**
`PLAN.md` warnings are advisory and `0.7` was about to walk into a gate that could
not see the damage. Skipped with a printed notice — not failed — when `rustup` is
absent or the target is not installed, so a differently-provisioned machine is
not blocked from completing work. The verification chain was also flattened from
nested `if/else` into a sequence of independent `[[ -z "$failed" ]]` blocks, so a
fifth check does not add a fifth level of indentation.

Proven non-vacuous, which matters more than the code: the harness builds a crate
whose only error is inside `#[cfg(target_arch = "wasm32")]` — the exact shape of
`renderer.rs` / `scene.rs` / `wasm_api.rs` — then asserts that **host `cargo test`
passes** while `done` refuses. Without that assertion the check could have been
silently inert.

**`claim` warns when the requested owner already holds another live claim.** Two
agents both defaulted to the name `opencode`, so a genuine collision was
indistinguishable from the reader's own earlier claim, and `mine` and stale-claim
takeover were both useless. The warning covers the legitimate case too (one agent
holding two tasks, which the critical path does not want). Naming convention now
lives in the `task-coordination` skill: distinct aurora-vocabulary names,
explicitly not `opencode` / `agent` / `-1` / `-a` suffixes, since those are what
two agents pick independently.

Harness is at 54 checks and is preserved outside the repo for `TOOL-2` to port.

