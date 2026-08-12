### TOOL-98 — `task.sh file`: one call mints, writes and lints a filing

Filed by the task-orchestration evaluation of 2026-08-12
(`diffuse.20260812-130308-3b6`). This is the write-path half of what `TOOL-76`
did for the ritual ends — and it is filed **because** `TOOL-76`'s measurement
came back null.

**The evidence.** Every number below was measured on 2026-08-12 from
`.aurora/stats.d/` (243 session rows) and the harness's own database (21,330
recorded tool calls).

- **`task.sh` is 20.5% of every assistant turn this repo has ever taken** —
  3,726 of 18,187 turns, about $527 at the measured $0.142/turn average.
- In the 18 product sessions since `TOOL-76` landed, `task.sh` is **18.6%** of
  turns, ranging from 11.8% on a large row (`1.10`) to **47.2%** on a small one
  (`4.10`, $1.68 total). The tax is regressive: it falls hardest on exactly the
  small rows that the one-task-per-session rule produces.
- **`TOOL-76`'s fusion did not reduce the count**: 14.7 `task.sh` calls per
  product session before it, **15.6** after, with 18/18 adoption of both `start`
  and `finish`. It fused the two *fixed* ends (~4 turns); the distribution is
  dominated by the *variable* calls it did not touch.
- The largest of those is `lint`, at **3.28 calls per post-fusion session** (542
  across product sessions, 533 of them in sessions that ran it more than once).
  That is not carelessness: `task-proposal` says "run the checker, after every
  edit to a row", `idea-capture` says "verify before you finish with lint", and
  D18 wants the queue block.
- **Filing one row is four turns**: `mint` (a turn), write `.aurora/tasks.d/<id>.tsv`
  (a turn), write `PLAN.d/<id>.md` (a turn), `lint` (a turn). Filing runs one to
  three times in every session, at the end, when the context window is fullest.
- The read-back shape has its own casualty list: **five ids were burned in one
  day** (`TOOL-70/71/72/85/87`), one of them recorded as "minted twice in a row
  while reading the id back out". This session minted two session ids for one
  session for the same reason.

**What done looks like.**

1. `./scripts/task.sh file task <who> -- <title>` (and `file idea <who> --
   <title>`) mints the id, writes the row file with its five fields, opens
   `PLAN.d/<id>.md` with the `### <id> — <summary>` heading, runs `lint` on the
   result, and prints the id and both paths. One call, one turn.
2. The `deps` and `files` columns are supplied by the caller (flags), and the
   command **refuses** rather than guessing either: a wrong `files` column is the
   one field that can let two agents edit one file.
3. `lint` runs inside the call, and a finding is reported with the row still
   written — not rolled back. A filer who must fix a dep edge should be editing a
   file that exists, and an id that was minted must not be silently un-minted.
4. On a refusal that happens *before* the row is written, the minted id is
   burned in the same call (`mint burn`, `TOOL-80`) or not minted at all. No path
   through this command may leave a reservation nothing will ever file.
5. The brief is a stub the agent then edits — `file` does not invent design
   notes. The measured saving is the mint round trip and the lint round trip, not
   the writing.
6. `AGENTS.md`'s command table and both filing skills name the new command as the
   normal route; the hand-written route stays documented and stays working, for
   the same reason the split `session`/`claim`/`workspace` commands survived
   `start`.
7. `scripts/task_selftest.sh` covers: a clean filing, a filing whose `files`
   column collides with a live row (lint finding reported, row still on disk),
   and a refusal before the write leaving no live reservation.

**What it must not do.**

- **Do not fuse `lint`'s D18 queue block into this.** The block belongs to
  `finish` and to `lint` itself (TOOL-76); printing it here would put the
  session's standing report in a mid-session command.
- **Do not fuse filing into `done` or `finish`.** `done`'s value is the
  fix-and-re-run loop and `AGENTS.md` says it is never fused; filing is a
  separate act with its own refusals.
- **Do not auto-claim what it files.** `AGENTS.md` forbids claiming a row you
  just filed, including in the same session.
- **Do not write outside the claimed tree.** `TOOL-97` settles which tree a row
  is written in; this command inherits that rule rather than restating it, and it
  is a dependency for exactly that reason.
- **Do not extend it to editing existing rows.** The skills' first instruction is
  still to extend an existing row's brief rather than file a new row; a `file`
  command that also edits would make the wrong choice cheaper.

**A filing that is written is not yet a filing that exists** (added 2026-08-12
by `fjell.20260812-191851-4bd`, which recovered one). An innovation pass minted
`TOOL-115` on the board, wrote its row and brief and a `PLAN.md` roadmap
section — and exited without committing any of it. The reservation was live,
the row was on disk, `lint` was clean, and every other checkout saw nothing: a
workspace cuts at the board tip, so the row was invisible exactly where an
agent would claim it. It survived only because the user noticed a dirty
`git status` and ordered this session to land it.

`lint` already runs inside `file` (point 1), so it is the cheap place to say
so: report untracked or uncommitted files under `.aurora/tasks.d/`,
`.aurora/ideas.d/` and `PLAN.d/` as a finding. That keeps filing a separate act
from committing — which the section above is right to insist on — while making
the gap between them visible on the command the filer is already running.
Cross-check the `files` column while there: `TOOL-115` shipped with a column
reading `service`, which names no path, so the row owned nothing and lint's
overlap check could never fire on it. Point 2 refuses to *guess* that column;
refusing a value that resolves to no path costs nothing and is not guessing.

**The extension it leaves room for (D12).** If the same shape later serves the
third filing kind — a decision number, which D72 says must be minted and
`IDEA-210` says no agent-facing doc mentions — `file decision` is a case in the
same dispatch, not a second command. Leave the kind argument open; build the two
kinds that are measured today.
