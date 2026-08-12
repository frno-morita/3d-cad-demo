### TOOL-102 — the selftest and shellcheck legs skip when their input has not changed

Sized by the `task_selftest.sh` evaluation of 2026-08-12, alongside `TOOL-101`
(which removed the sleep) and `TOOL-103`.

**The evidence.** `done` runs `shellcheck` and the whole selftest for every row
owning a `scripts/*.sh` (`TOOL-11`, D23), and `land` re-runs the entire gate
after a rebase (`scripts/task.sh#land_replay_and_push`). Over the 125 gate runs
the D77 telemetry has recorded, split by whether the row owns a shell script:

| | owns a script | does not |
| --- | ---: | ---: |
| `done` gate, median | **168 s** | 20 s |
| `land` regate, median | **149 s** | 14 s |
| total gate seconds | 3690 s | 2246 s |

Script-owning rows are 18 % of gate runs and **62 % of every gate second the
repo has spent** — 61.5 of 98.9 minutes. Priced on a warm tree, one such gate is
citations 0.45 s + tests 2.73 s + clippy 6.92 s + fmt 0.40 s + wasm clippy
5.99 s + shellcheck 6.86 s + selftest 109.6 s: the last two are **86 %** of it.

Almost all of the repeats buy nothing, because the suite's result is a **pure
function** of the four scripts it copies in — `task.sh`, `task_selftest.sh`,
`agent_stats.sh`, `check_citations.sh` — plus which tools are installed. That is
not incidental: `TOOL-60`/D41 deliberately cut the suite's last dependency on the
real board after a neighbour's same-day mint reddened two unrelated completions,
and the reasoning is written at `scripts/task_selftest.sh#lint: waiver ACCOUNTING`.
Nothing under `.aurora/` is read. So:

- `TOOL-66`'s session went red at 56 s (citations), then green at 114 s, with
  none of the four scripts touched in between — the suite ran twice, identically.
- Nine recorded land regates on script rows cost 1448 s between them, every one
  of them re-running a suite whose inputs the rebase had not changed.
- `--wait` re-runs the WHOLE gate on every attempt by design
  (`scripts/task.sh#run_verification` is called from the retry loop), so a wait
  that polls four times pays the suite four times.

**What done looks like.**

1. A green selftest run records a key, and a later run with the same key skips
   the leg and says it skipped and why. The key is a content hash of the four
   scripts plus a fingerprint of the capabilities the suite branches on
   (`shellcheck`, `rustup` + the wasm32 target, `sqlite3`, git and bash
   versions) — content, never mtime.
2. `shellcheck`'s leg gets the same treatment from the same key; its inputs are
   a subset.
3. The cache lives **outside the tree** (`~/.cache/aurora/...` or equivalent),
   so a fresh D75 workspace inherits it instead of paying a cold 109.6 s on its
   first gate, and so nothing cacheable is ever committed.
4. Measured before and after on a real script-owning row, both for `done` and
   for a `land` that rebases: the numbers above are the baseline to beat.

**What it must not do.**

- **Never cache a red result.** A failure must always re-run; only a green
  outcome is a fact about the inputs.
- **Never let CI read the cache.** CI's `scripts` job is the gate that keeps the
  suite honest, and it is also the only place the concurrency soaks (the ten-agent
  land race, the twenty-workspace case) get run often enough for a flake to
  surface. A cached pass there would hide exactly the class of defect those
  sections exist to catch.
- **Do not narrow the suite to "the area the row touched".** That is the other
  obvious way to make this cheaper and it is the wrong one: the suite exists
  because `TOOL-5`'s one-character `mktemp` template refused every task for a
  whole session (`scripts/task_selftest.sh`, opening comment), which is precisely
  the failure whose blast radius its author would have mispredicted. Unchanged
  input skips; changed input runs everything.
- Do not make the cache load-bearing. A missing, unreadable or corrupt entry
  means "run the suite", never an error.

**The extension it leaves room for (D12).** The same key is what a future
parallel runner would use to skip whole boxes, and the same "green result of a
pure function" framing covers the citations leg if it ever grows expensive. Keep
the key derivation in one function so a third caller does not re-derive it.
