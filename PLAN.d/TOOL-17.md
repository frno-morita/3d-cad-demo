### TOOL-17 — CI runs `task.sh lint` as its own step (D31, promoted from `IDEA-52`, 2026-08-07)

*Cut from the board 2026-08-08 under D41 — implemented directly in that
session: CI runs `./scripts/task.sh lint` as its own step. Not claimable; the
brief below is kept as the record.*

**The evidence.** `.github/workflows/ci.yml#run: ./scripts/task_selftest.sh` is the
only thing in CI that reaches `.aurora/tasks.tsv` or `.aurora/ideas.tsv`, and it
reaches them **transitively**: `scripts/task_selftest.sh` copies the real files
into its lintbox and asserts they lint clean, as one case among 212. So a genuine
graph defect — an overlap with no dependency path, a duplicate idea id, a promoted
row naming a task that does not exist — surfaces in CI as a failure of the *test
harness*, with the `FINDING` lines buried in an indented output dump under a check
named after the selftest rather than after the thing that broke. The failure is
caught; it is just described as the wrong problem.

*(Both real-file assertions were deleted by `TOOL-60` on 2026-08-09: the step
this row added is now the only reach, which is the arrangement the brief argues
for. The transitive reach described above no longer exists, and the anchor that
used to name the assertion went with it.)*

That is not hypothetical, and this session is the instance: a concurrent
`idea-capture` append produced duplicate `IDEA-86` and `IDEA-87` ids, which
`./scripts/task.sh lint` named in two lines. Had it reached CI instead, it would
have read as one selftest case failing.

**Why it is claimable now.** `ci.yml` is co-declared by `TOOL-2`, `TOOL-6` and
`TOOL-14`, all done, and by `SETUP-3` in wave 8. Under **D31** that is legal rather
than a freeze, and the ordering `TOOL-2 -> TOOL-6 -> TOOL-14 -> TOOL-17 ->
SETUP-3` is a real dependency chain, so `lint`'s own overlap rule passes. `SETUP-3`
gained the dependency when this row was filed.

**What done looks like.**

1. A step in the `scripts` job that runs `./scripts/task.sh lint`, named for what
   it checks, failing on the command's own exit code. `lint` already exits nonzero
   on an unwaived finding, so this is a **step, not a new checker** — no new script
   and nothing added to `scripts/`, which `TOOL-9` owns.
2. The step's failure output is the `FINDING` lines themselves, at the top level of
   the log rather than nested inside another check's dump.
3. `task_selftest.sh`'s existing real-board case **stays**. It is not redundant:
   it pins that `lint` *can* pass on the real files as part of the harness's own
   contract, and deleting it would make the selftest's board fixtures the only
   thing it ever runs against. Two checks for one property is usually the smell
   `TOOL-10` was filed about; here they check different things — that the linter
   works, and that the board is clean.

**What it must not do.**

- **Do not touch `scripts/task.sh` or `scripts/task_selftest.sh`.** Both are
  `TOOL-9`'s and it is a live row. If `lint`'s output needs reshaping to satisfy
  item 2, report that rather than editing it — the step can pass through whatever
  `lint` prints today.
- **Do not add a Node step or a `pnpm` dependency to reach it.** `lint` is `awk`
  and `grep`, the same property D23 protects for `done`, and the `scripts` job is
  deliberately the one that does not build the crate.
- Do not fold it into the existing `check_citations.sh` step. They gate different
  files and a combined step reintroduces exactly the attribution problem above.

**Room left (D12).** `TOOL-13` will make row order a finding and `TOOL-9` will make
`show` surface cross-references; both extend `lint` rather than adding a checker,
so a step that runs `lint` needs no change when they land. Naming the step after
the *files* it gates rather than after today's rule list is what keeps that true.

