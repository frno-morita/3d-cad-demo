### TOOL-10 — the skills still teach the check `lint` replaced (filed by `TOOL-7`, 2026-08-06)

**Evidence, measured while building `lint`.** The `task-proposal` skill documents
two `awk` one-liners and asks every filing agent to run them by hand. Both are now
strictly worse than `./scripts/task.sh lint`, and one of them is actively
misleading:

1. The overlap snippet sorts `file<TAB>id` and compares each line with the
   previous one, so for a file owned by *n* rows it reports *n-1* of the
   *n(n-1)/2* pairs. Against today's graph that is **18 of 64** real overlapping
   pairs. `lint` checks all 64 and establishes the dep path transitively.
2. The skill says so itself — "The check compares exact strings, so it will not
   catch a directory containing another row's file … Read the `files` column
   yourself for containment" — and **7 of the 64** pairs are exactly that shape.
   `lint` reports them as `a <> b`.
3. Its "One historical exception is still in the file: `TOOL-1` and `TOOL-3`" is
   wrong in a way that matters, because it is the sentence an agent copies its
   mental model from: the exception is **three** pairs (`TOOL-1` against `TOOL-3`,
   `TOOL-4` and `TOOL-5`), and all three are now `# lint-waive:` lines in
   `.aurora/tasks.tsv` rather than folklore in a skill.

The `task-coordination` skill's command table and its "Rules that cause real
damage" list also predate `lint` and never mention it, so the agent most likely to
add a row is the one least likely to hear about the checker.

**What done looks like.**

- `task-proposal`'s "The rule that causes real damage" section tells the agent to
  run `./scripts/task.sh lint`, and the two `awk` blocks are **deleted**, not left
  beside it. Two checks for one property is how the weaker one keeps getting run.
- The `TOOL-1 + TOOL-3` folklore paragraph goes too. The waiver lines in
  `.aurora/tasks.tsv` carry that history now, with reasons, where the checker can
  see them; the replacement text should say how to waive, not what was waived.
- `task-coordination`'s command table gains `lint`, and its rule list says a row
  you add must pass it.
- Both skills state the expected output so a reader can tell a clean run from a
  broken one: `3 finding(s) waived, 0 finding(s)`.

**What it must not do.**

- **Do not touch `AGENTS.md`.** It is the file every agent must write and none
  owns, which is the open question `IDEA-13` — do not settle it by taking the file
  for a docs edit. `PLAN.md`'s "Run `./scripts/task.sh lint`" paragraph near the
  top already covers the agent who reads the plan.
- **Do not touch `scripts/`.** `TOOL-8` and `TOOL-9` own both scripts and are
  live rows; this is a documentation row only.
- Do not add a *second* description of the waiver syntax. Point at `TOOL-7`'s
  `PLAN.md` section, which is where the four properties of a waiver are recorded.

**Room left (D12).** `TOOL-8` extends `lint` to `.aurora/ideas.tsv`, so write the
skill text as "run `lint`, it checks the coordination files" rather than
"run `lint`, it checks `tasks.tsv`" — otherwise the sentence needs rewriting the
week `TOOL-8` lands, and the `idea-capture` skill's own by-hand `awk` line is the
next instance of exactly this row.

#### What landed (2026-08-07, as `keogram`)

Done as specified, with **one deliberate departure**: the literal
`3 finding(s) waived, 0 finding(s)` this brief asks both skills to state was not
written into either. The argument and its measurement are in the Session log entry
for this row; in short, the count is already 4 and
`scripts/task_selftest.sh#3 finding(s) waived` is **red today** for pinning it, so
the skills describe *which* number means clean (the last one, the unwaived count)
rather than quoting a figure that decays. The D12 note above was honoured: both
skills say `lint` reads "the coordination files", not `tasks.tsv`. `TOOL-16` is
the successor this note predicted.

