### TOOL-8 — the idea queue is unchecked and its depth is remembered, not measured (promoted from `IDEA-24`, 2026-08-06)

`.aurora/ideas.tsv` is 29 rows and is now load-bearing: it is where task rows come
from, and `AGENTS.md` asks every agent to report its depth. Nothing reads it.
`rg ideas.tsv scripts/ .github/` returns exactly one hit — a synthetic fixture
header reading "Synthetic graph for scripts/task_selftest.sh" (quoted here
because D69's fragment rewrite, 2026-08-10, retired the whole-file fixture
headers that carried it) — so no `done` leg, no CI job and no lint has ever
looked at the real file. The only check that exists is an `awk` line in the
`idea-capture` skill that agents are asked to run by hand, which is precisely the
arrangement `TOOL-7` was promoted to end for `tasks.tsv`.

**Scope it to detection, not prevention.** `IDEA-24` names a write race: finishing
agents append while holding no claim, `RECUR-IDEAS` edits the status and outcome
columns while holding one, and a whole-file read-modify-write from either side
silently drops whatever landed since its read. Two measurements bound how much
that is worth:

- **The race has fired zero times in 29 filings.** Ids are never reused
  (`idea-capture` rule, format section), so a dropped row leaves a hole in the
  sequence — and `IDEA-1` … `IDEA-29` are contiguous with no duplicates. That is
  the only evidence available either way, and it says the process mitigation
  (skill rule 7 plus the file header) has held.
- **Prevention cannot be enforced from a shell script.** The hazard is an agent
  writing the whole file from a stale buffer; a lock or a mediated
  `task.sh idea add` writer only helps if the writer chooses to use it, which is
  the same cooperation rule 7 already asks for. Detection needs no cooperation:
  the gap is still there tomorrow.

So `TOOL-8` buys the audit, not the mutex, and the id-gap check is the load-bearing
one — it is the only check here that catches the failure `IDEA-24` is actually
about.

**What done looks like.** `lint` gains an `ideas.tsv` section, reported the same
way as the graph findings (one line per problem, non-zero exit):

- Five tab-separated fields on every non-comment, non-blank row.
- Ids unique **and gapless** — `IDEA-1` … `IDEA-N` with none missing. A gap is
  reported as a possibly-lost row, naming the missing id and `IDEA-24`, not as a
  numbering nit.
- `status` in `open | promoted | rejected | decide | settled` (five since D15) —
  anything else is a typo that makes a row invisible to `grep '\topen\t'`,
  including the queue-depth count the skill asks for.
- Outcome versus status: `open` ⇒ outcome is exactly `-`; every other status ⇒
  outcome is not `-`. A `rejected` row with no reason is the one shape that makes
  the idea come back next quarter.
- `promoted` ⇒ the first whitespace-delimited token of the outcome is an id
  present in `tasks.tsv`. Not the converse: task rows exist that no idea raised.
- `settled` ⇒ the first token of the outcome is a `D<n>` that exists in the
  decision log — the mirror of the `promoted` check, and the thing that stops an
  answered question being recorded as a one-line opinion in a TSV column.
- `lint` prints the `open` count and every `decide` row in full. **This is the
  half that changes behaviour rather than catching typos.** `AGENTS.md` and the
  `idea-capture` skill currently ask each agent to report the depth when it is 15
  or more, and to repeat the `decide` questions — a duty landed in prose in the
  2026-08-06 pass only because `TOOL-7` had just taken the file. It has a
  mechanical home now.

  **Amended 2026-08-06 (D18): `lint` is the backstop, not the home.** The duty is
  now stated unconditionally in `AGENTS.md` under "Report the queue, every
  session", because what matters is what reaches *the user* and `lint` prints to
  an agent's terminal. So this check does not discharge the reporting rule and
  must not be written as though it does — it makes the rule *measurable* by an
  agent who chose to run `lint`. Two consequences for whoever builds it: print
  each `decide` row's question, not just its id (`PLAN.d/TOOL-8.md#one-function change at the` is the failure
  mode), and do not gate the `decide` output on the 15-row `open` threshold — the
  two are independent, and D18 makes the `decide` half unconditional.
- Acceptance is a measurement, as `TOOL-7`'s is: **zero findings against the file
  as it stands**. Zero, not one: unlike the graph, this file has no historical
  waiver. Deliberately **no expected row tally here** — the first draft of this
  section pinned one, and it was stale within the hour when `D16`/`D17` settled two
  rows. A count in a spec is the `IDEA-13`/`IDEA-26` failure mode reproduced inside
  the very section that promotes a checker for it; "zero findings" is the part that
  does not rot.
- `task_selftest.sh` covers the gap check **non-vacuously** — a fixture with
  `IDEA-2` removed must fail, and the real file must pass. `TOOL-2`'s lesson again:
  every other check here would pass today whether or not it was implemented, so a
  pass-only test proves nothing.

**What it must not do.**

- **Do not write `.aurora/ideas.tsv`.** `RECUR-IDEAS` owns that file, and a lint
  that repairs its own input destroys the evidence the gap check exists to
  surface. Read-only, and `TOOL-7`'s section already states the same boundary.
- **No lock, no `idea add` subcommand, no advisory claim on the file** — see the
  two measurements above. If a gap ever appears, that is the moment to revisit,
  and the finding will say so.
- **No CI leg here.** `.github/workflows/ci.yml` belongs to `TOOL-6`. Worth
  recording that `TOOL-7`'s stated reason for skipping CI ("of which there have
  been none (`IDEA-6`)") is now stale — CI has run and passed on a runner (run
  `31039599194`) — but the enforcement point is still `lint` from the commands
  agents already type, and the file is not this row's.
- **Do not reformat or reorder `ideas.tsv` to make linting easier.** Row order is
  the priority signal (D13), exactly as it is in `tasks.tsv`.

**Reuse `TOOL-7`'s waiver syntax rather than inventing one (D12).** `TOOL-7`'s own
D12 note names "any later `ideas.tsv` field check" as the intended second consumer
of its `# lint-waive: <check> <args...>  -- reason` line, so this row is the case
that syntax was generalised for. If it does not fit, say so in the session log —
that is a finding about `TOOL-7`, not a licence for a second waiver dialect.

**Ownership.** `deps: TOOL-7` alone, and that is deliberate: it is the minimum
that gives a dep path to every other owner of both files —
`TOOL-7 -> TOOL-1`, `-> TOOL-5 -> TOOL-4 -> TOOL-3` for `scripts/task.sh`, and
`TOOL-7 -> TOOL-2` for `scripts/task_selftest.sh`. So adding this row does **not**
add a finding to `TOOL-7`'s acceptance measurement: that count stays at exactly one
(`TOOL-1 + TOOL-3`). Check it, rather than trusting this paragraph, if the number
comes out at two.

**Corrected 2026-08-06, having built the checker:** the count was never one. It is
**three** — `TOOL-1` is unordered against `TOOL-4` and `TOOL-5` as well as
`TOOL-3` — and all three are now waived in `.aurora/tasks.tsv`. The reasoning
above still holds where it matters: this row adds **no** finding, and
`./scripts/task.sh lint` will say so. Expect `3 finding(s) waived, 0 finding(s)`.

#### What landed (2026-08-06, as `riometer`)

Done, exactly as specified: seven `idea-*` checks, the queue report, zero findings
against the live file and zero waived. The prediction in the paragraph above held —
the graph half still reports `3 finding(s) waived, 0 finding(s)`. Full reasoning is
in the Session log entry; three things belong here because the *next* owner of
`scripts/task.sh` needs them:

- **`lint` now reads three files in one `awk` pass**, dispatched on `FILENAME`:
  `.aurora/tasks.tsv`, `.aurora/ideas.tsv`, and `PLAN.md` for its decision log
  alone. `PLAN.md` is matched **first** and always `next`s, because it documents the
  waiver syntax in a fenced block and would otherwise report its own example as a
  malformed waiver. Do not move that rule below the waiver rule.
- **Every existing pattern is now guarded by `FILENAME`.** The old bare `{ ... }`
  row block would have consumed `ideas.tsv` rows as task rows. A new check must say
  which file it reads.
- **Check names for a new file must be prefixed.** `fields` and `id` are the graph's;
  `idea-fields` and `idea-id` are the queue's. A waiver keys on the check name plus
  its args, and `fields` keys on a *line number*, which is not unique across files.

`TOOL-7`'s waiver syntax was reused unchanged and needed no extension beyond seven
entries in `known[]`, which settles the D12 note above: it did fit, and there is no
second dialect. One widening, for the same reason as the prefixes — a stale-waiver
finding now names the file the waiver lives in.

**Still open after this row, and deliberately:** no CI leg (`ci.yml` is `TOOL-6`'s),
no gate on `done` (`TOOL-11` scopes that), and no write path of any kind to
`ideas.tsv`. `IDEA-47` — pinning the waiver *count* in the selftest rather than the
waiver *list* — is untouched and still open; this row added no waiver, so the pinned
`3` is still correct, but the row's argument is unaffected.

