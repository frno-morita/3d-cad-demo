### TOOL-7 — nothing checks the task graph itself (promoted from `IDEA-4`, done 2026-08-06)

**Shipped as `./scripts/task.sh lint` plus a `claim` warning; the brief below is
kept as written, because the prediction in it turned out to be wrong in an
informative way. What landed, and where it departs from the brief, is recorded at
the end of this section.**

**Evidence.** The `task-proposal` skill documents two `awk` one-liners — a
five-field check and an ownership-overlap check — and asks every filing agent to
run them by hand. Three things are wrong with that, all verified against the live
file while promoting the idea:

1. **`IDEA-4`'s original case.** `TOOL-1` and `TOOL-3` both own
   `scripts/task.sh` with `deps` of `-`, so nothing ordered them. It stayed safe
   only because `TOOL-1` was wave 0 and happened to land first, and nobody
   noticed until the graph was audited by hand. A wave difference is **not**
   enforcement: `next` merely prefers lower waves.
2. **The documented overlap check is adjacent-pairs-only.** It sorts
   `file<TAB>id` and compares each line to the previous one, so for a file owned
   by *n* rows it reports *n-1* of the *n(n-1)/2* pairs. `crate-wasm/src/renderer.rs`
   is owned by `0.7`, `0.8`, `2.1`, `2.3`, `GATE`; the snippet prints four pairs
   and stays silent about `0.7+2.1`, `0.7+GATE`, `0.8+GATE` and three more. Those
   six happen to be transitively ordered today — but the check did not establish
   that, a reader did.
3. **It proves nothing on its own.** It reports 18 overlaps against today's file
   and leaves the human to trace a dep path for each, which is the step that gets
   skipped. It also compares exact strings, so directory containment is invisible:
   `0.6` owns `crate/src/model` while `0.6a` and `2.3` own
   `crate/src/model/element.rs`, and `0.4` owns `crate/src/kernel/topo` while
   `0.3`/`SETUP-2` own `crate/src/kernel/topo/id.rs`. Both are correctly ordered;
   neither is checked.

**A second, larger hole found while promoting.** `claim` warns about a duplicate
*owner name* (`TOOL-4`) but never about a duplicate *file*. Two agents can hold
live claims on rows that share `renderer.rs` with a legitimate dep edge between
them — the edge orders the rows, not the sessions — and D11 says that window is
exactly when the damage happens: the neighbour is mid-edit, the tree is red, and
the first to reach `done` compiles the other's half-written code. The static
graph can be perfectly coherent while this occurs, so it is a distinct check.

**What done looks like.**

- `./scripts/task.sh lint` exits 0 on a coherent graph, non-zero with one line
  per problem naming the rows involved. It checks, at minimum: field count;
  duplicate ids; `deps` that name a row that does not exist; `wave` lower than
  the highest wave among its deps; and **every** overlapping pair — including
  directory containment in either direction — having a dep path in one direction,
  computed transitively rather than eyeballed.
- Running it against the file as it stands today reports **exactly one** finding,
  `TOOL-1 + TOOL-3`, and nothing else. That is the acceptance test: it is a real
  measurement of both the checker and the graph, and any second finding is either
  a bug in the lint or a genuine defect that must be reported, not silenced.
- `TOOL-1 + TOOL-3` is then waived **explicitly and in the file** — a comment
  line the lint parses, naming the pair and the reason ("historical; both done").
  A permanent warning nobody can clear is the broken-window failure this repo
  already has instances of; a lint that is expected to print one line every run
  is a lint everybody learns to skim. Do not "fix" it by adding a retroactive dep
  edge to a done task, and do not blanket-exempt done rows: `2.3`+`GATE` overlap
  on `renderer.rs` and both are live.
- `claim` prints a warning, not a refusal, when another **live claim** owns any
  file the claimed row owns — naming the id, the owner, and the shared file(s).
  A warning because the dep edge may make it legitimate and the agent may be
  taking over a stale claim; the point is that the collision is visible at the
  moment it starts rather than at the `done` refusal an hour later. Follow the
  duplicate-owner warning's shape (`cmd_claim`, `scripts/task.sh#cmd_status()`): after
  `CLAIMED`, on stderr, saying what to do about it.
- `scripts/task_selftest.sh` covers both, and covers them **non-vacuously**:
  build a temp graph with a real unordered overlap and assert `lint` fails on it,
  as well as asserting it passes on the real file. `TOOL-2`'s lesson applies
  directly — a refusal-only test would have missed the `TOOL-1` bug, and a
  pass-only test here would miss a lint that can never fail.

**What it must not do.**

- **No CI leg, deliberately.** That needs `.github/workflows/ci.yml`, which
  `TOOL-6` owns and has not landed. More importantly the enforcement point is
  wrong: a graph defect is dangerous the moment two agents can claim into it, and
  CI runs after a push — of which there have been none (`IDEA-6`). `lint` running
  from the commands agents already type is the whole design. Whoever next owns
  `ci.yml` may add the leg; note it there, do not reach for the file here.
- **Do not add it to `done`'s gate.** `done` refuses on the finishing agent's
  behalf, and graph incoherence is usually not the finishing agent's doing.
  `IDEA-17` is the open question about `done` versus CI coverage; leave it there.
- **Do not restructure `tasks.tsv` to make linting easier** (no priority column,
  no state column, no JSON). Row order is the priority signal and mutable state
  lives in `.aurora/claims/`; both are recorded decisions. The lint reads the
  format that exists.
- Do not touch `.github/`, `crate/`, or `.aurora/ideas.tsv`. Editing `task.sh`
  in place while another agent is mid-`done` can corrupt its running parse — the
  existing caution for this file — so prefer a quiet board.

**Extension it leaves room for (D12).** The waiver syntax is the thing that will
need to survive: name it generically enough that a future check can be waived the
same way (a `# lint-waive: <check> <args...>  -- reason` line the lint reads and
reports as a waiver count), not a one-off `TOOL-1/TOOL-3` special case buried in
the overlap code. `TOOL-6`'s shader gate and any later `ideas.tsv` field check
are the named candidates for reusing it.

#### What landed (2026-08-06, as `airglow`)

`./scripts/task.sh lint`, exit 0 or 1, one `FINDING <check> <message>` line per
problem, then a summary line carrying the row count, the waiver-line count, how
many findings were waived and how many were printed. Seven checks: `fields`,
`id` (duplicates), `dep` (names a row that does not exist), `wave` (non-numeric,
or below a dependency's wave), `cycle`, `overlap`, and `waiver` (a malformed or
**stale** waiver). The dep path behind `overlap` is a Floyd-Warshall transitive
closure over the ~40 rows; the whole run is 60 ms, so there was never a reason to
approximate it.

**The waiver syntax, as the generic thing `TOOL-8` should reuse:**

```
# lint-waive: <check> <args...>  -- reason
```

Parsed anywhere in `.aurora/tasks.tsv` (findings are buffered and matched in
`END`, so a waiver may sit above or below the row it concerns). Four properties
worth not re-deciding: the reason is **mandatory** — a waiver without one is
itself a finding; an unknown check name is a finding rather than a silent no-op,
because a typo would otherwise waive nothing while looking like it waived
something; `overlap`'s two ids sort, so a waiver cannot depend on the order the
lint walked the rows; and a waiver matching nothing is reported as **stale**, so
the mechanism cannot accumulate licences nobody remembers granting. `TOOL-8` adds
its check names to the `known[]` table in `awk_lint_body` and gets all four free.

**Three findings, not one — see the Session log entry for the full argument.**
`TOOL-1` is unordered against `TOOL-3`, `TOOL-4` **and** `TOOL-5`; all three are
waived in the file with a reason. Whoever adds the next `scripts/task.sh` row
should expect the waiver count to be 3, and should give the new row a dep on the
most recent `TOOL-*` that owns the file rather than adding a fourth waiver.

**The overlap rule is defined once**, as `awk_overlap_fns` in `task.sh`, and used
by both `lint` (every pair of rows) and `claim` (the pair of live sessions). Two
copies would let the two commands disagree about what "shares a file" means,
which is the defect `0.1a` and `0.2a` are open to fix on the Rust side. It treats
`a` and `a/b` as overlapping in either direction but **not** `model` and
`model_test.rs` — the separator matters, and there is a fixture for that.

**What `claim` prints**, after `CLAIMED`, on stderr, following the duplicate-owner
warning's shape: every live claim whose files overlap, with id, owner and the
shared paths, then why it matters (a dep edge orders the rows, not the sessions —
D11) and what to do. A warning, not a refusal, exactly as the brief asked.

**Boundaries held:** no CI leg, `done` is not gated on `lint`, `tasks.tsv` was not
restructured (only comment lines added), and `.github/`, `crate/` and
`.aurora/ideas.tsv` were untouched.

**Not done, and deliberately not attempted:** `lint` does not check **row order**,
which `tasks.tsv`'s own header declares to be the priority signal ("critical path
first -> most tasks unblocked -> leaves last"). That convention is violated today —
`4.0` is a leaf and sits above `TOOL-7`, which unblocks two rows — and checking it
would have added a finding to the acceptance measurement for something no dep edge
can express — though the number *is* computable from the closure `lint` already
builds. Filed as `IDEA-46`, so it is a deferral rather than a silent omission.

