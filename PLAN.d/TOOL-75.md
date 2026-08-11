### TOOL-75 — in-session test runs stop dumping 1,279 green lines … done 2026-08-11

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

**The name is already decided, and the row is now a doc-vs-reality repair
(measured by `0.7d`, 2026-08-11).** `AGENTS.md`'s Commands table in the primary
checkout already advertises `pnpm test:core:quiet` — "run this one mid-session:
it prints 48 lines where `test:core` prints 1,322" — while `package.json`
defines no such script. Running it as instructed fails:
`ERR_PNPM_RECURSIVE_EXEC_FIRST_FAIL Command "test:core:quiet" not found`, which
is what a session following AGENTS.md hits before falling back to a bare
`cargo test` and paying the ~12 k tokens this row exists to save. So take
option (b), the named variant, rather than `-q` on `test:core`: the advised
command must become real. Note the AGENTS.md line was not on the board's
integration line when this was measured, so check whether item 2 above is
already written before writing it twice.

**Must not.** Do not change what `done`'s tests leg executes or how its
`V_TESTS` totals are read. Do not silence failures anywhere. Do not add a JS
test runner or any dependency — this is a flag, not a tool. AGENTS.md gets
one line, not a section.

---

**Decided 2026-08-11 (`noctilucent.20260811-094920-072`): a `test:core:quiet`
variant, not `-q` on `test:core`.** Requirement 1 offered both; requirement 3
picks between them. `.github/workflows/ci.yml#- run: pnpm test:core` is the
only caller of the script that is not an agent's terminal, that file is **not**
in this row's ownership, and putting `-q` on `test:core` would therefore change
CI's verbosity with no way to compensate in CI's own file. The additive form
also matches invariant 8 / D12 directly — adding an accepted form is
backwards-compatible, redefining one that `README.md`, the `task-coordination`
skill, `PLAN.md` and `scripts/task.sh`'s failure string all name is not.

`done`'s gate was never at risk either way: its tests leg is
`scripts/task.sh#cargo test --manifest-path "$manifest"` — direct cargo, into
a captured log — so it neither reads `package.json` nor sees this change, and
`test_totals` parses the same `test result:` lines it always did.

**Measured in this workspace, warm (`crate` at 1,279 tests across 7 binaries).**

| run | lines | bytes |
| --- | --- | --- |
| `pnpm test:core` (green) | 1,322 | 105,371 |
| `pnpm test:core:quiet` (green) | 49 | 2,264 |

97.9 % fewer bytes, ~26 k transcript tokens saved per mid-session run. All
seven per-binary `test result: ok. N passed; …` lines survive, so requirement 4
needs nothing: the totals are cargo's own output, not a reformat.

**Failure output is unchanged**, verified in a throwaway crate outside the repo
(one deliberate `assert_eq!` failure): `-q` still prints the panic, the
`left`/`right` diff, the `src/lib.rs:8:25` span, the `failures:` list, the
`test result: FAILED` line and the `RUST_BACKTRACE` hint, and still exits 101.
Compiler errors and warnings are diagnostics, not cargo status lines, so `-q`
does not touch those either — also verified.

**Left for whoever wants it.** `README.md`'s command table and the
`task-coordination` skill still name `test:core` only; both are outside this
row's two files. Neither is wrong — `test:core` is still the suite — so this is
a discoverability nicety, not a defect, and it is not filed as a row.
