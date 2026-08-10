### TOOL-21 — `raised-by` identifies a session, not an agent (D33, promoted from `IDEA-73`, 2026-08-07)

**The evidence, and it is the file rather than an anecdote.** Six names serve
dozens of sessions, so reuse is the norm. `.aurora/ideas.tsv` carries **18 rows
under `corona` and 14 under `borealis`**, spanning sessions nothing
distinguishes; `IDEA-70`'s text says "used this session" and no reader can now
tell which one. Two `corona` sessions and two `borealis` sessions ran on
2026-08-07 alone — *that* is why a bare date is not a sufficient tag, and it is a
measurement rather than a worry.

**The load-bearing half is the stem, and `IDEA-73` got it wrong.** The row says
`claim` "only warns on a LIVE duplicate, which is correct for ownership", implying
ownership is safe and only attribution is broken. It is not:
`scripts/task.sh#owner_other_claims` compares the full owner string with `==`, and
`scripts/task.sh#owner_of` returns whatever was written to the lock. So the moment
a suffix exists, `airglow.<tagA>` and `airglow.<tagB>` are two different agents to
the **only** duplicate guard the repo has — a naive (a) therefore *deletes* the
warning that D33 exists to preserve. Split the stem before comparing, not merely
in what is printed.

**The tag must be mintable with no claim.** The `idea-capture` duty runs
claimless by design, which is exactly why `claim`'s warning stayed silent when a
second `corona` appended rows during the pass that re-reported this row. A
session id reachable only through `claim` would miss the duty that most needs it.

**What done looks like.**

1. `AURORA_AGENT` may carry a per-session suffix (`airglow.<tag>`), and `<tag>`
   distinguishes two sessions on **one day**. The six-name vocabulary is
   unchanged; the stem is still one of them.
2. Ownership keys on the **stem** everywhere it is compared:
   `scripts/task.sh#owner_other_claims`, `scripts/task.sh#cmd_mine`'s filter, and
   the stale-claim/neighbour paths. `release` and `done` must accept a claim made
   by a different session of the same stem — an agent that dies and returns is the
   case that motivates this, not an edge case.
3. Display keeps the **full** string. `status`, `mine` and `show` print the
   session, since printing only the stem would discard exactly what the row is
   for.
4. A subcommand mints or echoes the session id **without a claim**, so the
   `idea-capture` duty can reach it. It must be usable before any task is claimed
   and must not create claim state as a side effect.
5. `scripts/task_selftest.sh` gains cases for each direction: two suffixed
   sessions of one stem **do** warn, two different stems do not, and `mine` /
   `release` still find a claim made under a different suffix. The existing claim,
   duplicate-warning and neighbour cases stay green — they are the regression
   surface, and rewording `task.sh`'s output must not turn the suite red, as the
   selftest's own header already says.
6. `.opencode/skill/task-coordination/SKILL.md`'s naming section and
   `.opencode/skill/idea-capture/SKILL.md`'s `raised-by` field line both describe
   the suffix and where to get one.

**What it must not do.**

- **Do not touch the `3 finding(s) waived` pin** in `scripts/task_selftest.sh`.
  It is red today and it is `TOOL-9`'s, whose brief prescribes the fix — a `lint`
  flag printing the waiver **list** — and forbids bumping `3` to `4`. This row
  owns the file only for its own cases; leave that one failing as it found it and
  say so in the report.
- **Do not rewrite historical `raised-by` values.** Ninety-odd rows were filed
  before sessions were distinguishable and inventing tags for them would fabricate
  a record. They stay bare stems; that is what makes the change visible.
- **Do not make the suffix mandatory.** A bare `AURORA_AGENT=airglow` must keep
  working exactly as it does now, or every existing claim, done marker and
  `PLAN.md` entry becomes a special case.
- **Do not add a dependency or a Node step.** `task.sh` is `awk`, `grep` and
  `date` (D23).

**Room left (D12).** The extension already on the roadmap is **`IDEA-70`'s
detached-worktree option and D28's four-agent trigger**, both of which want to
say *which run* did something. A session id that is a first-class field rather
than a formatting convention is what lets either be recorded later without
re-opening `claim`. `IDEA-62` (session-log test counts attributed to the wrong
session) is the same want one file over, and is deliberately **not** in scope
here.

