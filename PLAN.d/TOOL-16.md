### TOOL-16 — `idea-capture` still teaches by-hand checks `lint` subsumes (filed by `TOOL-10`, 2026-08-07)

*Cut from the board 2026-08-08 under D41 — implemented directly in that
session: the `idea-capture` skill now points at `task.sh lint` and forbids
hand-rolled counts. Not claimable; the brief below is kept as the record.*

**Evidence.** `TOOL-10` cleaned the two skills it owned and named this one as the
next instance, and it is worse than a duplicate check. The skill's "Verify before
you finish" block runs three shell lines against `.aurora/ideas.tsv`: a
field-count `awk`, and `grep -c` for the `open` and `decide` counts. `TOOL-8`
already ships all of that inside `./scripts/task.sh lint` — five fields, plus
gapless ids, the status vocabulary, outcome-versus-status, and the promotion and
decision citations — and `lint` prints the queue report itself: the `open` count,
the 15-row flag `AGENTS.md` asks for, the topmost `open` row, and every `decide`
row with its question.

**The `grep -c` pair is not merely redundant, it is blind to its own failure
mode.** A row whose `status` is typo'd is invisible to a literal `open` count and
is silently missing from the queue depth reported to the user — while `lint`
reports that same row as a vocabulary finding. So the skill's own check
under-reports exactly the number D18 exists to surface, and the checker that would
catch it is the one the skill does not mention.

**What done looks like.** The three-line block is **deleted**, not left beside a
`lint` mention (`TOOL-10`'s rule: two checks for one property is how the weaker one
keeps getting run), and the skill tells the filing agent to run
`./scripts/task.sh lint` after appending, saying that a clean run ends each section
with `0 finding(s)`.

**What it must not do.**

- **Do not restate the D18 reporting duty.** The skill already defers to
  `AGENTS.md` for it, deliberately and with the reason written down; that pointer
  is correct and stays a pointer.
- **Do not quote an expected finding or waiver count.** That is the trap this
  row's parent refused and `scripts/task_selftest.sh#3 finding(s) waived` is red
  for; say which number means clean instead.
- **Do not touch `AGENTS.md`, `scripts/`, or the other two skills.** `IDEA-13` is
  unresolved, `TOOL-9`/`TOOL-11`/`TOOL-13` queue on the scripts, and `TOOL-10`
  already did the other two.
- Rule 7 of the append discipline (append, never rewrite the whole file) is
  `IDEA-24`'s mitigation and is unrelated to this change — leave it.

