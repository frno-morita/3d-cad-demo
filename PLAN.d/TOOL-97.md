### TOOL-97 — a row filed during a session reaches that session's workspace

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
