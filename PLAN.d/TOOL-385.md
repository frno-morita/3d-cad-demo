### TOOL-385 -- Make the aggregated cargo test total reachable mid-session: expose task.sh's test_totals as a read-only subcommand and have pnpm test:core:quiet append its one TOTAL line, so agents stop re-running the suite and mis-grepping per-binary output (measured: 13 'test result:' lines, a short tail cuts them, one awk summed the wrong column to 2211 vs real 2041) ... done 2026-08-17

Filed by zephyr.20260817-082328-ad4 on 2026-08-17 via `task.sh file` (TOOL-98).
Raised at the user's direction: "every agent has troubles running pnpm
test:core and has to run it twice and grep results because a short `tail`
doesn't get all test results."

**The evidence.** `cargo test --workspace` prints one `test result:` line per
test binary — 13 of them on 2026-08-17 — interleaved with `running N tests`
headers, so there is no single total to grep and a short `tail` cuts most of
them. Measured in this session: an agent ran `pnpm test:core:quiet | awk
'/test result:/{s+=$4} END{print s}'` and summed the WRONG column, printing
**2211** when the real total was **2041** — because `$4` is not the passed
count on every line shape. The repo ALREADY has the correct aggregator and
maintains it: `test_totals()` in `scripts/task.sh` (line ~4179) parses every
`test result:` line field-by-field (matching `passed;`/`ignored;` by name,
not position) and emits one sentence — `2041 tests pass, 2 ignored (2041 lib,
26 a_name, …)`. `done` already uses it and prints "copy the line, do not
re-run cargo test" (scripts/task.sh:5020). The gap is purely that this parser
is reachable only at `done`, not mid-session when an agent hand-runs the
suite — so agents re-derive the total, badly, and sometimes re-run the whole
suite for it. The expensive part (the parse) exists and is tested by use; the
fix is exposure, not new parsing.

Two routes were weighed and rejected on measurement, not taste:
- **JSON → summary** (`cargo test --format json` / nextest): the truly robust
  long-term shape, but UNAVAILABLE here — `--format json` is `-Z
  unstable-options`, and `cargo test … -Z unstable-options` fails on this
  stable 1.97.1 toolchain ("the option `Z` is only accepted on the nightly
  compiler"); nextest is a new dependency, which D22 forbids without an
  explicit user decision. Not this row.
- **A second awk summariser in `package.json` or a new script**: duplicates
  `test_totals`, and two parsers for one line-shape is how the weaker one
  keeps getting used (the skill's own warning). Refused.

**What done looks like.** One parser, two reachable surfaces:
1. A read-only subcommand — `./scripts/task.sh test-total <logfile>` — that
   runs `test_totals` on a saved cargo log and prints its one sentence
   (nothing when no `test result:` line is found; it must not answer "0").
2. `pnpm test:core:quiet` pipes `cargo test -q …` through `tee` to a temp log
   and appends `TOTAL: <the test_totals sentence>` as the LAST line, by
   invoking the subcommand above (one parser, no second copy). Per-binary
   output is unchanged above it, so any tail lands the total.
3. A selftest pin in `scripts/task_selftest.sh`: a fixture cargo log with
   several binaries and a non-trivial label mix yields the exact expected
   `TOTAL:` line (this is why `task_selftest.sh` is in `files:`).
4. AGENTS.md's Commands table notes `test:core:quiet` prints a final `TOTAL:`
   line, so the next agent greps for it instead of re-running.

**What it must not do.** Do not touch `done`'s gate, its green cache
(TOOL-102), `V_TESTS`, or `check:core` (the pre-`done` gate — changing its
output shape risks the leg TOOL-74 ordered first; it is out of scope). Do not
add a dependency, a nightly flag, or nextest. Do not write a second parser —
the whole point is reusing `test_totals`. Do not change the per-binary lines
`test:core`/`test:core:quiet` already print (only append). Respect the six
live `scripts/task.sh` rows this depends on (TOOL-340/342/346/347/350) and
TOOL-339 (`package.json`); land after them or rebase across them.

**The extension it leaves room for (D12).** Once `test-total <logfile>` is a
public read-only subcommand, the SAME surface serves `check:core`'s total, a
future `perf:core` summary, and the session-log "copy the total" step an
agent runs by hand — each is an additive caller of the one parser, none a
rewrite. If a nightly toolchain or nextest is ever adopted (a user decision),
the JSON parser replaces `test_totals`'s internals behind the same
subcommand, and no caller changes.
