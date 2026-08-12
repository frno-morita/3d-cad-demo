### TOOL-96 — lint's overlap check skips pairs where either row is done — done 2026-08-12

Promoted from `IDEA-209`, sized by the task-orchestration evaluation of
2026-08-12 (`diffuse.20260812-130308-3b6`).

**The evidence.** `lint`'s every-pair loop lives in `scripts/task.sh#awk_lint_body`,
under the comment "Every pair, both directions of containment": for
every unordered pair of rows it calls `shared_desc`, and if the two share a file
with no dependency path either way it adds an `overlap` finding. It never asks
whether either row is **done**. Two numbers measured over the board on
2026-08-12, at 221 rows:

- **538 dep edges exist; 529 of them (98%) point at a row that is already
  done.** Only nine edges gate anything. 360 (67%) name a row they share a file
  with, i.e. they were added to satisfy this check rather than to record a
  prerequisite.
- **`.aurora/waivers` holds 33 `lint-waive:` lines and every one of them reads
  `overlap X Y -- Y is DONE`.** The file went 18 -> 33 in the 28 hours between
  2026-08-10 18:37 and 2026-08-11 23:01 (`git log -- .aurora/waivers`, counted
  per commit). It grows with (new rows x done rows sharing a file) and has no
  ceiling.

The cost lands on every filing session: `src/lib/aurora/state.svelte.ts` has 34
prior owners, `scripts/task.sh` 30, `scripts/task_selftest.sh` 28, so a row over
any of them must find and name — or waive — that many rows before `lint` goes
green. The 2026-08-12 general-evaluation session recorded the same treadmill
from the other side ("the IDEA-209 treadmill, where filing over a long-lived
file costs a waiver per done owner").

**Why the check can be narrowed safely.** The rule exists so that two rows which
are claimable *at the same moment* cannot both be editing one file — that is the
damage the `task-proposal` skill names ("both are claimable at the same moment,
both agents edit the same file, and the first to run `done` compiles the other's
half-written code"). A **done** row is never claimable again: `claim` refuses it
and `done` says "already marked done". So a pair in which either side is done
can produce no such collision, and the finding it raises is noise by
construction.

**What done looks like.**

1. The overlap loop skips any pair where either id is in the done set. The set is
   already in hand: `scripts/task.sh#cmd_lint()` already invokes the awk with
   `-v done_list="$done_list"`, and `scripts/task.sh#ordered_rows()` parses
   exactly that variable into a `done[]` set in its own `BEGIN`. So this is a
   `BEGIN` block and one `continue`, not new plumbing.
2. Every `# lint-waive: overlap ...` line whose finding the narrowed check no
   longer raises is **deleted** from `.aurora/waivers`, and the count in the
   report goes with it. Leaving a dead waiver behind keeps the treadmill's
   bookkeeping while removing its cause.
3. `lint` still ends `0 finding(s)` on both halves, and the waived count drops to
   whatever genuinely remains (expected: near zero on the `overlap` check).
4. `scripts/task_selftest.sh` gains a case for the property, both directions:
   two **not-done** rows sharing a file with no dep path still raise `overlap`
   (the rule that matters must not be weakened), and the same pair with one side
   marked done raises nothing.

**What it must not do.**

- **Do not stop recording lineage.** A dep edge onto a done row that a filer
  writes because it is a genuine prerequisite (`6.0` depending on `0.4b` because
  extrusion must exist first) stays valid and stays written. This row removes
  the *obligation* to invent one, not the ability to state one.
- **Do not widen to `deps` at large.** The `wave >= max(dep wave)`, cycle,
  unknown-id and field checks are unaffected; a done dep is still a legal dep.
- **Do not retire `.aurora/waivers`.** Its other uses (`idea-gap`, and any
  overlap between two live rows that is genuinely historical) are untouched, and
  `TOOL-81` owns the file's format.
- **Do not touch the ordering awk.** `status`/`next` derive their order from
  dependents (D70); this row changes what `lint` reports, not what the board
  ranks.

**The extension it leaves room for (D12).** Once the check is state-aware, the
natural next question — should a *claimed* row be treated like a live one for a
stricter warning? — becomes a one-line change at the same site, because the
state lookup is then already there. Do not build it now: `claim` already refuses
a second claim on one id, and no measurement asks for it.

**Shipped 2026-08-12** (`skerry.20260812-164339-20a`). The skip is two lines in
the pair loop (`scripts/task.sh#Every pair of NOT-DONE rows`), placed before
`shared_desc` because that call is the expensive half; `donemap` was already
built in `BEGIN` for the D70 stale-pin check, so no plumbing was added. All
**32** `overlap` waiver lines went stale under it and were deleted — the graph
section now reads `0 waiver line(s), 0 finding(s) waived` where it read 32 and
32. Five `idea-gap` waivers remain, untouched.

One correction to item 3 of "What done looks like": `lint` does **not** end
`0 finding(s)` on the graph half today, and that is not this row's doing. Two
genuine overlaps between NOT-DONE rows are open on the board — `7.1 + TOOL-106`
over `crate/src/model/document.rs` and `7.2 + TOOL-106` over
`crate/src/persist/doc.rs` — filed hours apart by the `7.0` and `5.2` sessions,
neither aware of the other. The pre-change lint reported both as well (verified
by running `HEAD`'s `task.sh` against the same tree: `2 finding(s)`, plus the 32
waived). They are exactly the collision the rule exists to prevent, so the fix
is a dep edge whoever owns those rows judges the direction of — not a waiver,
and not a guess from this session. Filed as `IDEA-218`.
