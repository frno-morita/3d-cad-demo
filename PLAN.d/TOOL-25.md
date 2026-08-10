### TOOL-25 — the ideas queue gains a correction mechanism and the detector that feeds it (D34, resolves `IDEA-94`, done 2026-08-07)

**The evidence, measured rather than felt.** `IDEA-94` asked how a pass records a
correction to a row that stays `open`. Counting the queue answered a different
and better question:

| | Count | Rot class |
| --- | --- | --- |
| Open rows carrying a `file:line` citation | **5 of 45** | location — "what I pointed at moved" |
| Open rows naming a task id | **41 of 45** | premise — "what I asserted has changed" |
| Tasks `done` | **52** | — |
| Times `cmd_done` mentioned `ideas.tsv` | **0** | — |

So the dominant rot is not the class `IDEA-80`'s citation checker would catch. It
is premise rot, and every premise in that 41 is keyed to an event the script
already owns: a task reaching `done`. The instant of death was observable, and
nothing observed it.

**Why the two halves ship together.** They are useless apart. A detector with no
correction mechanism tells the finishing agent about a row it can only fix by
*ejecting it from the queue* — which is exactly the behaviour `IDEA-94` was filed
about, and the reason three deliberate corrections are parked inside `rejected`
rows today where nothing reads them (`scripts/task_selftest.sh` already says so
in a `TOOL-9` fixture comment, written before this row existed). A correction
mechanism with no detector waits for a triage pass that is already the most
expensive thing on the board.

**The cost asymmetry is the whole argument.** The finishing agent has the file
open, knows what it just changed, and is handed at most a handful of rows. The
triage pass has 45 rows, no context for any of them, and must re-derive the
session that spent each premise. Moving the judgement to the cheaper reader is
the entire mechanism; the correction form is just how the answer is written down.

**What was preserved, and why that is the delicate part.** The rule this replaces
— an open row's outcome must be `-` — was not arbitrary. It existed because a
half-filled *verdict* reads as triaged, and a row that reads as triaged is a row
silently lost from the queue. So `bad_correction` **narrows** the check rather
than removing it:

- an open row's outcome is `-`, **or** every ` || `-separated segment is a
  correction;
- a non-open row's segment 1 is its verdict and segments 2..n are corrections,
  because `idea-promoted` and `idea-settled` read the outcome's first token and
  a leading correction would hide the task id or the `D<n>` from them;
- a correction is `corrected <YYYY-MM-DD> by <agent>: <text>`, with the text
  non-empty for the same reason a rejection may not be blank.

`scripts/task_selftest.sh` keeps a bare verdict on an open row **failing**. If
that case ever goes green this row has made things worse, not better.

**One implementation note worth keeping, because it cost a red run.** The
separator is split with `index()`, never `split()`: awk's third argument is a
**regex**, so `split(s, seg, " || ")` reads as "space, or empty, or space" and
cuts the outcome at every word — it reported 32 segments for `IDEA-3` on the
first run. `scripts/task.sh#function count_token` already records this same
reasoning for `.`, a few hundred lines further down.

**`done`'s report is the same scan as `claim`'s, not a copy.** `xref_of` already
resolves ids and file paths with rules that took `TOOL-9` a session to get right
(delimited tokens, path-suffix forms, directory containment, ambiguous
basenames). `stale_ideas` passes `ONLYOPEN=1` to the same awk body rather than
restating any of it — `0.1a`'s discipline, one rule in one place. The two differ
only in the question they ask: `claim` asks *what has been written about this
row*, `done` asks *whose premise did I just spend*, where a triaged row is noise
at the worst possible moment.

**Silence when there is nothing to say.** `done` already prints four verification
legs, the completion marker and the unblocked list; a fifth always-on block is
how agents learn to stop reading the ones that matter. The suite asserts the
absence, not just the presence.

**What it must not do, and does not.** It is not triage: the report says so in
its own output, sets no status, and leaves the promotion cap and the
reject/decide/settled/merge vocabulary entirely to `RECUR-IDEAS`. Filers still
write `-`, so `.opencode/skill/idea-capture/SKILL.md` needed no edit and
`TOOL-16` keeps that file uncontested. `PLAN.md` remains where a design rule
lives (D15) — the outcome column carries what changed, never the rule.

