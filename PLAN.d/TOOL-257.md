### TOOL-257 -- package.json: a mid-session alias running all four done-gate legs (cargo test + clippy + fmt + build), named in AGENTS.md's commands table -- test:core:quiet's green proves nothing about done's clippy/fmt legs (TOOL-190's identity_op break in validate.rs escaped to the NEXT session's done, 2026-08-14); keep the break in the session that wrote it (IDEA-258, triaged 2026-08-15) ... done 2026-08-15

Filed by solstice.20260815-081515-fec on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `package.json` — `test:core` and `test:core:quiet`
**The evidence.** `package.json#test:core` — `test:core` and `test:core:quiet`
run `cargo test` only; clippy and fmt live behind `lint:core`.
AGENTS.md's mid-session advice names `test:core:quiet` as the run-mid-session
command, so a green mid-session run proves nothing about `done`'s clippy/fmt
legs. Measured 2026-08-14: TOOL-190 landed an `identity_op` clippy break in
`crate/src/model/validate.rs` that `test:core` could not see; the NEXT
session's `done` caught it and had to fix a file it did not own (IDEA-258).

**What done looks like.** One `package.json` script (e.g. `check:core`)
running all four legs `done` runs — `cargo test`, `clippy -D warnings`,
`fmt --check`, and the WASM dev build the typecheck reads (IDEA-203) — and
AGENTS.md's commands table names it as the mid-session check alongside
`test:core:quiet` (which stays: 48 lines vs the full suite's 1,322 is still
why it exists). The row edits `package.json` and the AGENTS.md table only.

**What it must not do.** Do not change `done`'s legs, order, or refusal
behaviour — the gate is right; the gap is what agents run before it. Do not
replace `test:core:quiet` (its token cost is measured and named in AGENTS.md).
Do not add a CI job here; CI already runs the legs separately.

**The extension it leaves room for (D12).** None named — this is a wiring
row, and the simpler design (one alias, one table line) wins. If `done`
gains a fifth leg, the alias gains it; no shape is reserved.
