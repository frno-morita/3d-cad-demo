### TOOL-104 — the selftest stops paying 390 real cargo startups to test bash … done 2026-08-13

Found while answering a follow-up question during `TOOL-101`'s session
(2026-08-12), after that row had already landed — so it is filed rather than
done, and the measurements below are this session's own.

**The evidence.** Timing shims around every `git` and `cargo` process for a whole
run split the suite's 109.6 s as **git ≈ 38 s, cargo ≈ 33 s, fixer sleeps 10 s,
everything else ≈ 29 s**. The cargo half is **390 invocations at ~86 ms**.

That per-call cost is not compilation and cannot be optimised away:

- `cargo --version` — pure startup — is **9.1 ms**
- `cargo clippy` with nothing changed is **34.7 ms**
- the suite's calls cost ~86 ms because `write_crate` edits the fixture between
  cases, so each pays a fingerprint scan and a rebuild of a one-function crate

Two ways of making those calls *cheaper* were measured and both failed. A
per-variant `CARGO_TARGET_DIR`, so each fixture variant keeps a warm target
directory, gives **59.9 ms shared vs 59.1 ms split** — no difference, because
the cost is cargo's startup rather than the build. And `/tmp` is already tmpfs
on the machines in use, so there is no I/O to remove. The only lever left is
calling cargo **fewer times**.

**Why there are 390.** `run_verification` runs four cargo legs — test, clippy,
fmt, wasm32 clippy — and the suite calls `done` 66 times, plus the land regates.
But most of those `done` calls are not testing the cargo legs at all: they are
testing claim ownership, marker contents and `finished-by`, the attribution
verdicts, `--force`, `--wait`'s retry loop, `RECUR-*` refusal, and land's
rebase-and-regate. Each pays four real cargo startups to exercise bash.

**What done looks like.**

1. A stub `cargo` earlier on `PATH` serves the cases that do not assert leg
   behaviour, returning canned rustc/clippy-shaped output with an exit code the
   fixture chooses — the same way `write_crate green|clippy_fail` chooses today.
2. **The stub asserts the argv it is handed**, and that is the half that makes
   this a coverage improvement rather than a trade. Nothing in the suite checks
   *how* `task.sh` invokes cargo today, and that gap has already shipped a
   defect: a virtual workspace manifest without `--all` makes `cargo fmt` exit
   `Failed to find targets`, which reads at the gate as a rustfmt failure on a
   clean tree — measured while writing `SETUP-3` and recorded in
   `scripts/task.sh#run_verification`. The stub must fail when `--all`,
   `--workspace`, `--manifest-path` or `--target wasm32-unknown-unknown` is
   missing from the leg that owes it.
3. **Real cargo is kept where the leg itself is the subject**: the green path end
   to end, one refusal per leg, the wasm32 host-green/wasm-red case, and the
   `--> path:line:col` span parsing that `offending_files` attribution depends
   on. Roughly twenty cases; name them in the file so a later editor does not
   quietly stub them too.
4. Measured before and after. Expected ~33 s → ~2 s, i.e. **109.6 s → ~80 s**.
   Report the real figure and the resulting check count.

**What it must not do.**

- **Do not stub the cases in item 3.** A suite that never runs the real toolchain
  stops proving the gate works at all, which is the whole reason
  `scripts/task_selftest.sh` exists (`TOOL-5`'s `mktemp` template refused every
  task for a session, and only an end-to-end success path would have caught it).
  The split is the design; blurring it is the failure mode.
- **Do not put the stub on `PATH` for the whole run.** Scope it to the cases that
  opt in, so a future case gets real cargo by default and stubbing stays a
  deliberate act.
- Do not touch `scripts/task.sh`. The gate's leg order and content are
  `TOOL-74`'s and are not in question here; this row changes what the suite
  feeds them.
- Do not use this to shorten the fixer's `sleep 5` — that margin is `TOOL-101`'s
  and its reasoning stands in `PLAN.d/TOOL-101.md`.

**Where it sits.** Behind `TOOL-102`, which caches the whole suite on a content
hash of the scripts it reads: that row removes the *repeat* runs, which are most
of them, and this one removes a third of what a run that genuinely must execute
costs. Both are wanted, in that order. With both, plus sharding the suite's nine
already-independent sandbox boxes, the floor is ~10 s — set by the ten-agent
land soak (9.2 s), whose wall time is itself the measurement and so cannot be
divided.

**The extension it leaves room for (D12).** An argv-asserting stub is also how a
future leg (a `cargo deny`, a second target) gets its invocation form tested
without adding another real toolchain run, so keep the assertion table data-driven
rather than one `case` per leg.
