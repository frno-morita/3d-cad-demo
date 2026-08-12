### TOOL-97 — a row filed during a session reaches that session's workspace — done 2026-08-12

Promoted from `IDEA-192` (filed by `substorm.20260811-082130-cec`, corrected by
`keogram2.20260811-185129-179` when the ownership blocker lifted), sized by the
task-orchestration evaluation of 2026-08-12.

**The evidence.** `task.sh workspace` cuts the worktree at the **board tip**
(D75). A row file written in the primary checkout after that cut is untracked
there and simply does not exist in the workspace, so the workspace's `done`
answers `unknown task` for an id the agent can see on screen. Measured twice:

- 2026-08-11, `TOOL-69` hit it directly — that is the incident `IDEA-192`
  records.
- 2026-08-12, `zenith.20260812-091845-d74` (PERF-3) hit it again and wrote the
  recovery into its session log by hand: *"a row filed in the primary is
  invisible to the workspace `start` cuts at the board tip, and the unwritten
  recovery — copy row + brief across, delete the primary's untracked copies — is
  what this session did by hand."*

Two follow-on failures make it worse than a confusing message: copies left in
the primary are untracked files that make the later `task.sh sync`
fast-forward refuse, and a row that never reaches the workspace never rides the
finishing commit, so it is lost when the workspace is swept.

This is the most-travelled write path in the pipeline. `AGENTS.md` ends **every**
session with `task-proposal` then `idea-capture`, both of which write files of
exactly this kind, at exactly the point in the session where the workspace is
the tree the agent is standing in.

**What done looks like.**

1. Filing from inside a workspace works with no hand-copying: a row written in
   the workspace is visible to that workspace's `show`, `lint`, `done` and
   `commit`, and lands with the finishing commit. Whichever direction the fix
   takes — teaching `workspace`/`start` to carry the claimed id's uncommitted
   row and brief across (the idea's own suggestion), or making the skills say
   "file in the workspace, never in the primary" and having `lint`/`show` say so
   when they find a row only in the primary — the observable condition is that
   an agent following the written procedure never has to copy a file by hand.
2. **The recovery is written down** in `.opencode/skill/task-proposal/SKILL.md`
   and `.opencode/skill/idea-capture/SKILL.md`: where the file goes, and what to
   do with a copy already stranded in the primary (delete it, or `sync` refuses
   later). Today neither skill mentions workspaces at all.
3. A refusal that fires on this path **names the cause**. `unknown task 'X'` in a
   workspace, for an id that exists in the primary, must say which tree it looked
   in — a bare "unknown task" is what sent two sessions hunting.
4. `scripts/task_selftest.sh` covers it end to end in its sandbox: claim, cut a
   workspace, file a row from inside it, `done`, `commit` — and asserts the row
   is in the commit.

**What it must not do.**

- **Do not make `workspace` copy arbitrary untracked files.** The whole value of
  a workspace under D75 is that it holds this session's work and nothing else; a
  general sync of untracked paths from the primary reintroduces the shared-tree
  contamination that D75 exists to end. Scope anything that moves to the claimed
  id's own row and brief.
- **Do not let a workspace write into the primary.** The primary is the user's
  tree (`AGENTS.md`); the traffic that is broken here is primary -> workspace.
- **Do not rebuild filing itself.** A one-call `task.sh file` command is
  `TOOL-98`, which depends on this row; keep this one to making the existing
  hand-written path correct and documented.
- Do not touch the claim, land or sweep flows. `workspace remove` already
  refuses unlanded work and that guard is what keeps a stranded row recoverable.

**The extension it leaves room for (D12).** `TOOL-98` will write the row, the
brief and the mint record in one call; whatever this row decides about *which
tree a row is written in* becomes that command's default, so state it as a rule
("rows are written in the tree that holds the claim") rather than as a special
case of copying.

**Rider from `TOOL-96` (2026-08-12, `skerry.20260812-164339-20a`) — two stale
sentences in the skills this row already owns, so they belong here rather than
in a row of their own.** `lint`'s overlap check now skips any pair with a
**done** side, and all 32 `overlap` waiver lines were deleted with it. Two
passages still describe the old world:

- `.opencode/skill/task-proposal/SKILL.md`, under "Fix the row, not the lint":
  "Waiving is only for an overlap that is genuinely historical … never a
  retroactive dep edge onto an already-done row." A done-side overlap is no
  longer *reported*, so neither a dep edge nor a waiver is owed for it. What a
  waiver is for now is the rare pair of **not-done** rows that genuinely cannot
  be ordered.
- `.opencode/skill/task-coordination/SKILL.md`, rule 7: "the waived count
  beside it, which grows legitimately as overlaps are recorded". It does not
  grow any more — the graph half reads `0 waiver line(s), 0 finding(s) waived`
  as of this change, and a climbing count is now a signal worth reading, not
  background noise. "Read the last number" survives unchanged.

Neither is wrong in a way that breaks a filing today; both re-teach the
treadmill `TOOL-96` removed, which is why they should not wait for a third row.

**Shipped 2026-08-12** (`zenithal.20260812-192639-e20`). One rule, stated in
the tool and in both skills: **rows are written in the tree that holds the
claim.** Three mechanisms carry it, and none of them copies untracked paths
wholesale — the containment this brief forbids breaking is intact.

1. **`carry_claim_files`** (`scripts/task.sh`), called by `workspace` on both
   the create and the attach path, and so by `start`. It carries exactly two
   files, both named by the CLAIMED id — `.aurora/tasks.d/<id>.tsv` and
   `PLAN.d/<id>.md` — and only when the workspace does not already have them.
   Untracked in the source tree means MOVE (one copy survives, and the copy
   that used to strand in the primary is what made `sync` refuse there);
   tracked means copy, because a tracked file is the tree's history, not this
   command's to delete. Nothing moves for an **unclaimed** id: a workspace may
   be built speculatively and never worked — the suite builds twenty in one
   pass — and taking the only copy of a row into a tree nobody claimed would
   strand it and make the tree unreclaimable. Re-attaching after the claim
   carries it, and the no-claim note says so when the row is untracked here.
2. **`die_unknown_task`**, now the single body of all eight `exists` refusals.
   It names the tree it looked in, and `row_elsewhere` looks in the one other
   place a row can be — the primary from a workspace, the workspaces from the
   primary — printing the `mv` (and why MOVE, not copy) when it finds one.
3. **`warn_stranded_rows`**, run by `commit` from a workspace, before staging:
   untracked files under `.aurora/tasks.d`, `.aurora/ideas.d`, `PLAN.d` and
   `SESSIONS.d` **in the primary** are named, because this commit records this
   tree alone. A warning, never a refusal — the files may be another session's
   filing in a tree this command does not own.

Both skills gained the rule, the recovery and the "move, never copy" reason;
`task-coordination`'s "Add a task" bullet now ends at `start`, which is what
closes the loop the incident opened. The `TOOL-96` rider is done in the same
pass, including the sibling sentence in `task-proposal`'s lint block (the
example output there still showed the four-waiver era). The row's `files`
column gained `.opencode/skill/task-coordination/SKILL.md`, which the rider
requires and the column had never listed; every other row owning that file is
done, so `lint` stays at `0 finding(s)`.

25 new selftest checks in the fused-ritual chapter run the whole round trip in
the commit box: a row filed in the primary and carried by `start`, an
unrelated untracked row that must NOT travel, the workspace's own `show`
finding the carried row and its brief, a row filed inside the workspace, the
refusal naming the tree for a row that reached neither, the stranding warning
at `commit`, and the filed row reaching the integration line at `land`.
Suite: 1233 checks, 2 skipped. Gate: 1561 tests pass, 1 ignored.
