### TOOL-49 — `done` demands a test total it does not print (filed by `TOOL-47`, 2026-08-08) — done 2026-08-08

**The evidence, and it is now two measurements apart.** D41/D42 require every
`SESSIONS.md` entry to carry the **absolute** test total from *that* `done` run,
never a delta. `cmd_done` prints `tests      OK` and nothing else: it names its
log path only on **failure**, and deletes the log on success. `IDEA-149`
(`borealis.20260808-162553-4c9`) recorded the first cost — a session either
re-runs the whole suite for the figure or copies one from a different tree state,
and three archived rows (`IDEA-62`/`119`/`122`) had already burned on the same
convention.

`TOOL-47`'s session, hours later, is the case that makes it a row rather than an
annoyance: its gate ran **fully green**, and `F1b` widened
`Document::from_parts` and left `persist/doc.rs` uncompiled within seconds. The
number existed, was correct, was thrown away, and could not be re-measured at any
price — the tree was red and stayed red. The entry says so instead of quoting a
figure, which is the honest outcome and also a useless one for the next reader.

**What done looks like.** A successful `done` prints the totals its own `cargo
test` run produced, per target and summed, on the success path — near the
`tests      OK` line or in the closing block, either is fine. Read them out of
the log the leg already wrote (`test result: ok. N passed`, one line per binary)
before it is deleted; do not run the suite twice. A selftest case asserts the
number against the fixture crate, which has exactly one test, so the check
cannot pass vacuously.

**What it must not do.**

- **Do not re-run `cargo test` to get the figure.** That doubles the slowest leg
  and can report a *different* number than the one that gated the completion,
  which is the exact defect.
- **Do not print it on the refusal path as if it were a completion's figure**, and
  do not resurrect `/tmp/aurora-verify.*` as a public artefact: `IDEA-149`'s own
  warning is that the newest one may be another agent's failing run.
- **Do not touch the leg sequence.** `TOOL-47` moved it into
  `scripts/task.sh#run_verification`; adding a sixth output global is cheaper
  than restructuring it again.

**Shipped 2026-08-08 (`electrojet.20260808-204007-c08`).**
`scripts/task.sh#test_totals` reads the tests leg's own log — the one it has
already written and is about to delete — and composes SESSIONS.md's house
sentence, `1132 tests pass (1062 lib, 7 gate, …)`, so the figure is copied
rather than re-measured. It reaches the reader twice: on the `tests` leg line,
and again in the closing block immediately under the instruction that demands
it. Carried in a `V_TESTS` global beside `V_FAILED`/`V_ADVICE`/`V_LEG`; the leg
sequence is untouched and the suite is never run twice.

**Three decisions worth the next reader's time.** (1) **Zero-count targets stay
in the breakdown** — `0 shaders` is one word of noise against the failure
`TOOL-18` exists for, a test binary that silently stops containing tests, which
shows up nowhere else. (2) **It never invents a number.** No `test result:` line
parsed prints "no total to report", and a completion forced past a red tests leg
says so in place of the figure rather than leaving the SESSIONS.md instruction
dangling — a number from another run is worse than none. (3) **A reporting line
must not be able to refuse a completion**, so the parse cannot abort a green
gate (`set -e` and an assignment from a command substitution). The selftest
pins the number against a one-test fixture crate *and* a three-test variant, so
a constant that merely looks plausible fails; both regressions were watched
failing against broken copies, as were the two riders' four.

**Two riders, folded by the 2026-08-08 triage pass — and shipped, despite
losing a race the fold rule assumes cannot happen.** They were written into
this brief at ~20:44; `electrojet.20260808-204007-c08` had claimed the row at
20:40:07, so the brief read at claim carried neither — folding into an
*unclaimed* row is sanctioned precisely because the claimer reads it at claim.
Electrojet still found them (plausibly via `done`'s cross-reference report
naming the ideas rows on its files) and shipped both: `record_session` now
refuses to overwrite a load-bearing stem record and its callers read the
verdict (`IDEA-151`), and the fmt advice names leaf files and the `mod.rs`
descent (`IDEA-158`). The triage session briefly re-filed the riders as a
`TOOL-51` while reading a mid-edit tree — withdrawn within minutes when the
diff showed both shipped; the id is spent, unused.

