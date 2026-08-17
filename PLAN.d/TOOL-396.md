### TOOL-396 -- Selftest: wired ~500-row chain+fan graph asserts reference order; poisoned-cycle graph asserts the closure cap FIRES; one coarse SECONDS wall-clock bound (never RSS)

Filed by menu on 2026-08-17 via `task.sh file` (TOOL-98), from the
evaluation pass's Selftest & Verification seat.

**The evidence.** cite:unchecked -- line numbers quote the 2026-08-17
measurement the panel took, kept as written (TOOL-346). The suite's largest graph fixture today is ~6 rows (every
`lint_graph` call in the board-order chapter, `scripts/task_selftest.sh:3850-3939`).
`seq 1 30000` appears once (`:1594`) and is output filler for the SIGPIPE
case, not a graph. The 2026-08-17 wedge (500-row stale snapshot -> 27G
orphaned sorts) is completely unexercised by the 7,410-line suite. The suite
already owns the idioms this row reuses: `order_ids`-vs-expected reference
diffs (`:3859`, `:3874`), the planted-defect template (`:1548-1578`, plant the
defect in a COPY, assert the guard goes red), and `CHUNK_T0=$SECONDS` timing
plumbing (`:1464-1470`) that currently only prints telemetry. Suite header
(`:32`): "a suite nobody has seen fail is not evidence."

**What done looks like.** (1) A fixture builds a ~500-row tasks.d that is
WIRED, not sparse: a dense chain plus a wide fan, so `nid` is ~500 ACTIVE
nodes (dep-free rows skip the closure seeding loop and would pass vacuously).
The ordering/lint/roadmap paths run over it and the derived order matches a
computed reference (text diff, the existing idiom). (2) A second fixture
plants a dependency cycle in a COPY and asserts the closure/relaxation cap
FIRES: the command stops at its pass cap, exits with the named shallow-cycle
behaviour lint owns, and never hangs. This is the non-vacuity proof. (3) One
coarse wall-clock assertion per graph-scale chunk: `SECONDS - t0 < N` with N
generous (healthy awk does this in seconds; N ~60) -- a wedge fails the suite
instead of only slowing it. (4) `task_selftest.sh` run backgrounded with a
log passes green, and the new fixtures are seen to fail when TOOL-395's guard
is locally reverted (state that check in the done note).

**What it must not do.** Never assert RSS/memory: no portable RSS probe
exists on the macOS/bash-3.2 floor (`ps -o rss` differs, no /proc). RSS was
the symptom; unbounded pairs are the cause, and the cap is what the fixture
asserts. Do NOT simulate the stale worktree itself (git worktree plumbing the
assertion doesn't need); the mechanism under test is "more active rows than
the closure's asymptotics tolerate", not the narrative of how they arose. Do
NOT add a GNU-`timeout` dependency. Do NOT gate the whole suite on the 60s
bound in a way that flakes CI: the bound is per-chunk and generous by an
order of magnitude.

**The extension it leaves room for (D12).** The chain+fan generator is the
shape a future "board at 5,000 rows" scalability fixture reuses; parameterise
row count when writing it. No other extension named.
