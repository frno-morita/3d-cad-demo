### TOOL-27 — which columns are scannable and which are records (D36, promoted from `IDEA-53`, 2026-08-07)

*Cut from the board 2026-08-08 under D41 — dropped: the caps landed as header
conventions in `.aurora/ideas.tsv` rather than a lint check (a lint enforcing
prose budgets is more process to police process). Not claimable; the brief
below is kept as the record.*

**The row asked whether the `outcome` column gets a length cap. Measuring the
file answered a different question and inverted the premise.**

| Column | Mean | Max | Read when? |
| --- | --- | --- | --- |
| `ideas.tsv` `idea` | 551 | 1941 | **every pass**, and `lint` prints it as `next up` |
| `ideas.tsv` `outcome` | 487 | 2544 | only when someone deliberately opens a row |
| `outcome`, rows still open | **16** | — | — |
| `outcome`, rows that left the queue | 777–909 | — | — |

`IDEA-53` is exactly right that `IDEA-35` is 2544 characters and `IDEA-26` is
2366. It is wrong about what that means. **The long outcomes belong to rows that
have already left the queue** — promoted 909, rejected 790, settled 777 — while
the 51 open rows average **16**, which is `-`. So the column it wants capped is
history nobody scans, and the column nobody mentioned is the one every pass
reads first and is just as long.

**Hence the rule, and note it is a decision rather than a concession.** `outcome`
is unbounded *on purpose*: it holds the verdict, the reasoning and D34's
corrections, and it is where prose belongs **precisely so the scannable line does
not have to carry it**. The `idea` column is capped because it is the only
scannable surface the queue has.

**The cap binds only `open` and `decide` rows.** History's `idea` column is as
unscanned as its outcome, so 62 of the 116 rows are out of scope by construction.

**Land it green — that is part of the row, not a follow-up.** Six rows exceed 900
today (`IDEA-94`, `-100`, `-108`, `-109`, `-111`, `-114`) and tightening them is
inside this row's scope, so `lint` never goes red on arrival and `TOOL-17`'s CI
step never sees a failure it did not cause. `IDEA-110` poses exactly this
green-first-or-`KNOWN`-list question for `TOOL-11`; this row takes green-first
and is the precedent either way.

**What 900 is, and what it is not.** It is p90 of the current distribution. It
stops `IDEA-100` at 1941 and changes nothing for a typical row at the 526 median.
It is a ratchet against growth, **not** a reformation of how agents write, and
claiming more for it would be dishonest.

**Why `tasks.tsv`'s `title` is deliberately NOT capped.** Titles are bimodal —
median 283, p90 1351 — because the old rows predate a practice and the new ones
embody it: this repo folds an instruction for an *unclaimed* row into that row's
title, since `cmd_claim` prints `cmd_show` and that is the only channel reaching
its claimer. `IDEA-90`, `-95`, `-86`, `-47`, `-103` and `-104` were all disposed
of that way. A title cap would fight the mechanism that makes those folds work.
The title column's real problem is that `show` and `next` print a **record** in
full where they should print a scannable form — a presentation change, filed
separately as `IDEA-117`. Do not fold it in here.

**What it must not do.** No waiver mechanism: six rows is a cleanup, not a debt
register, and a waiver list would make the cap permanent debt instead of a
one-time tightening. No check on `outcome` at all — its absence is D36's content.
Report the cap the way `TOOL-8` reports queue depth, so the number stays measured
rather than remembered.

