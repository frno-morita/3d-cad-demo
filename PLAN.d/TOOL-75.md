### TOOL-75 — in-session test runs stop dumping 1,279 green lines

**Evidence.** `package.json#test:core` is plain
`cargo test --manifest-path crate/Cargo.toml`; a green run prints ~1,279
result lines (~50 KB ≈ 12 k tokens). The done gate is already clean — it
captures output to a log and prints totals — but session logs show agents run
`pnpm test:core` directly 1–3× per session while iterating, and each run's
output is carried in the transcript for the rest of the session
(~0.4–0.8 M cache-read tokens per the 2026-08-11 stats evaluation). The
information an agent needs from a green run is one line: the totals.

**What done looks like.**

1. `pnpm test:core` prints per-test lines no more: either `-q` on the cargo
   invocation in `package.json`, or a `test:core:quiet` variant that becomes
   the advised mid-session form — decide which and record it in the row's
   PLAN.md section or here. `cargo test -q` keeps full failure output
   (panics, assertions, the failing test list), so a red run loses nothing.
2. One line in AGENTS.md's Commands table (or its Testing conventions
   section) says what to run mid-session and why the quiet form exists.
3. CI and the done gate keep whatever verbosity they have today — the gate
   reads a log file, not the terminal, and CI's job output is not transcript
   context.
4. If a totals line is not printed by the quiet form (cargo prints one per
   test binary), the wrapper does not grow post-processing to synthesize one
   — the per-binary summary lines are the deliverable, not a reformat.

**Must not.** Do not change what `done`'s tests leg executes or how its
`V_TESTS` totals are read. Do not silence failures anywhere. Do not add a JS
test runner or any dependency — this is a flag, not a tool. AGENTS.md gets
one line, not a section.
