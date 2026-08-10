### TOOL-13 — row order is the priority signal and nothing checks it (promoted from `IDEA-46`, 2026-08-06)

*Cut from the board 2026-08-08 under D41 — replaced by a one-time reorder plus
the standing rule that `tasks.tsv` file order IS the priority list. Not
claimable; the brief below is kept in case it is ever re-filed.*

`.aurora/tasks.d/README.md#There is no priority column` states the scheduling rule: there is no priority column,
**wave** is the priority band, and `status`/`next` print rows in **file order**
(`rows()` is a plain `grep` — it does not sort), so within a wave rows are ordered
"critical path first -> most tasks unblocked -> leaves last". `PLAN.md#the only non-stale` tells
every agent that `next` "lists in priority order". Nothing verifies either claim,
and both are wrong on today's board.

**Measured this pass, by reverse transitive closure over the graph** (how many
rows can only run after this one):

| wave | file order, with unblock counts |
| --- | --- |
| 3 | `0.5b` 9, `0.4b` 9, `GATE` 7, **`3.0` 0**, `0.6a` 3, **`0.4c` 0**, **`0.4d` 0**, **`1.2` 0**, **`0.1a` 0**, **`0.2a` 0**, `TOOL-8` 3, **`TOOL-10` 0**, `TOOL-12` 1, `RECUR-IDEAS` 0 |
| 4 | `2.1` 5, **`0.5c` 0**, `0.8a` 4, `TOOL-9` 2 |

So `next` currently heads wave 3 with `3.0`, which unblocks **nothing**, above
`0.6a` and `TOOL-8`, which unblock **three each** — and an agent that follows the
documented convention ("prefer the lowest wave; within a wave prefer the critical
path") takes the leaf. **Eight rows are misplaced under the rule below, and every
one of them is `available`** — none is `done`. That is the measurement that decides
the design: the check needs no claim state and stays a pure function of the file.

**The rule, deliberately narrow — a leaf above a non-leaf, same wave.** A row is a
**leaf** when nothing transitively depends on it. Finding: a leaf that appears
before a non-leaf of the same wave in file order. One finding per misplaced leaf,
naming the rows it should sit below — **not one per pair**, which is 14 lines for
today's 8 defects.

This is how `IDEA-46`'s open question ("is a mis-ordered row a finding or advisory
output?") is answered, and the narrowness is the whole answer:

- It is the case `.aurora/tasks.d/README.md#A leaf task unblocks nothing` **already** states in prose — "a leaf task unblocks
  nothing, so it is the right pick only for a surplus agent".
- It **cannot collide with "critical path first"**, because a critical-path row is
  never a leaf. Ordering between two *non-leaves* stays unchecked, exactly as
  `TOOL-7` left it (`scripts/task.sh#cmd_next()`: "it does not look at row ORDER, which is the
  priority signal and a human judgement"). That comment is now half wrong and this
  row must correct it, not delete it: the human-judgement half survives.
- A **finding**, not advisory output, because "advisory" is already false in
  practice: `cmd_lint` says so at `scripts/task.sh#cmd_lint()`, but `scripts/task_selftest.sh#lint_graph()`
  pins the **real board** to exit 0, and CI runs the selftest. A note nothing can
  redden would be the only check in this file that cannot fail — `TOOL-2`'s lesson.

**What done looks like.**

1. `lint` computes the unblock count from the transitive closure it **already
   builds** (`reach[i,j]`, `awk_lint_body`) — `unblocks(x)` is the number of `i`
   with `reach[i,x]`. No new pass over the file, no new data structure.
2. A new waivable check name `order`, keyed per row (`order <id>`), reusing the
   existing `# lint-waive:` dialect rather than inventing a second one (D12 — the
   waiver syntax was written generic for this).
3. **`RECUR-*` ids are exempt on both sides.** `RECUR-IDEAS` is a standing row that
   never completes and never unblocks anything; it is not competing for scheduling
   priority, and it sits last in wave 3 today only by luck — the next appended
   wave-3 row would make it a finding forever.
4. **Reorder the real board so `lint` is green**, in the same session: move the
   six wave-3 leaves below `0.6a`/`TOOL-8`/`TOOL-12`, and `0.5c` below
   `0.8a`/`TOOL-9`. Findings say "fix the ROW, not the lint" and this row is no
   exception — a check that ships red teaches agents to ignore output.
5. Selftest cases in the sandbox, per `TOOL-2`: a leaf above a non-leaf in one wave
   **fails**; the same two rows in different waves **passes**; a waiver for
   `order <id>` suppresses it and goes **stale** when the row is moved; and the
   real board passes. Also assert the `RECUR-*` exemption, which is the one clause
   a future reader will be tempted to delete as arbitrary.
6. Fix `PLAN.md#the only non-stale` and `scripts/task.sh#cmd_next()` in passing, both of which currently
   assert the unchecked property as fact.

**What it must not do.**

- **Do not read claim/done state.** Measured above: all eight of today's findings
  are on `available` rows, so state buys nothing and would make `lint` output
  depend on `.aurora/done/`, which the selftest sandbox does not copy.
- **Do not check strict non-increasing unblock counts.** It looks like the same
  rule and is not: wave 1 alone would report `1.0` (2) above `0.5a`/`0.6` (10 each)
  and five more pairs, all on `done` rows, all of them the deliberate grouping of
  the phase families. That is the false-positive wall that would get `order`
  waived en masse in a week.
- **Do not reorder rows for readability**, only to clear findings. File order is a
  decision each author made about what a row beats.

**Ownership.** `deps: TOOL-11`, which is the minimum that orders this row against
every other owner of both files: `TOOL-11 -> TOOL-9 -> TOOL-8 -> TOOL-7 ->
TOOL-1,TOOL-5,TOOL-2`, and `TOOL-5 -> TOOL-4 -> TOOL-3`. Wave 6, behind `TOOL-11`
at 5. `SETUP-3` gained a dep on it in the same edit (it owns `scripts/task.sh`).
`lint` reports zero findings and three waived with the row added — verified, not
assumed. **`.aurora/tasks.tsv` is deliberately *not* in the `files` column** even
though step 4 edits it: every finishing agent appends rows to that file under the
`task-proposal` duty, so declaring it would nominally forbid that duty — the same
objection `IDEA-13` raises for `PLAN.md`, one file over, and still unanswered.

**Room left (D12).** The unblock count is a number the graph did not previously
expose. Print it in `show` (and therefore `claim`, `scripts/task.sh#cmd_next()`) only if it is
free — it answers "why is this row here rather than lower down" for the agent
being handed the task — but that is a `TOOL-9`-shaped addition and not this row's
definition of done.

