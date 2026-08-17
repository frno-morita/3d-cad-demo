### TOOL-83 — the ideas pass still ends on a D54/D56 pathspec commit … done 2026-08-11

**Evidence.** `.opencode/command/ideas-pass.md` closed its ritual by telling the
pass to end with a "D54/D56 pathspec commit of exactly the files you touched"
— the wording this row removed.
D54, D56 and D59 each carry `PLAN.md#Superseded by D75` in their own
decision rows, and `AGENTS.md`'s finishing section is headed "the pathspec era
D45/D54/D56/D59 is superseded". So the one command the run-mode menu routes a
triage pass through, on a pinned Fable model, still prescribes a retired recipe.

It is wrong in the direction that bites. `git commit -- <paths>` **refuses an
untracked pathspec** — that refusal is the entire reason D56 had to exist — and
a promotion's outputs are all untracked: the new `.aurora/tasks.d/<id>.tsv`, its
brief (the same file requires both, at
`.opencode/command/ideas-pass.md#a promotion also creates the task's row file AND its brief`),
and the session-log fragment. The measured responses to that exact dead end,
before D56, were rule-breaks with apologies (`9aa7ecd`, `648f71c`) and eight
`.aurora/done/` markers left untracked in one evening.

A second, milder instance of the same drift: `.opencode/agent/evaluate.md` told
the orchestration evaluator to judge "the D54/D56 commit discipline" — a
mechanism that no longer exists. One line, now
`.opencode/skill/eval-orchestration/SKILL.md#the D75` +
`.opencode/skill/eval-orchestration/SKILL.md#commit discipline` (the playbook
moved into the skill under TOOL-378; the phrase wraps a line break there, and
an anchor must be a single-line literal, so the two halves are cited).

**The question the fixer must answer, not skip.** The ideas pass is
**claimless** by design (`.opencode/command/ideas-pass.md#pass runs claimless`,
and `.opencode/command/ideas-pass.md#Claim nothing, and stop after it`), while
D75's replacement route is keyed to a claim at every step: `commit`, `land` and
`finish` all take `<id>` first, and `workspace <id>` needs one to name the tree.
So "just say `task.sh finish`" is not a fix. Decide and record which route the
pass uses:

- the **primary checkout**, whole-tree `git add -A` + `git commit` per
  AGENTS.md's stated fallback — with its one live guard (a dirty path inside a
  foreign claim refuses), noting the pass rewrites `.aurora/ideas.d/` rows no
  claim covers; or
- a **workspace and the helper**, which requires giving a claimless pass an id
  `commit`/`land` accept — a change in `scripts/task.sh`, and therefore NOT this
  row's file list. If that is the answer, this row files it and stops.

Measured while filing this row: the same gap bit immediately — the filing
session had already landed its tasks, held no claim, and `task.sh commit`
took the id of this unclaimed row to record a two-file filing.

**What done looks like.** The closing bullet names the route a claimless pass
actually has, with no reference to D54/D56/D59 or to pathspecs, and it stays a
bullet — the command file is 32 lines and is not the place to re-teach D75.
`evaluate.md` names a discipline that exists. Nothing else in either file
changes.

**Must not.** Do not edit `scripts/task.sh` (not in `files:`; if the answer
needs a claimless `commit`, file that as its own row and say so in the report),
do not touch `.opencode/run-mode.md` or `.opencode/command/evaluate.md`
(TOOL-59's, and not implicated), and do not add a new commit ritual to
`AGENTS.md` — it already states the primary-checkout path. Cite by
`file#anchor`, never by line number (D24): this brief's first draft carried
eight line-number citations and `commit` reported them red after the commit
landed. Verify edits with `Read`, never by re-loading a skill or command: the
Skill tool serves a copy cached at session start (IDEA-86, re-confirmed
2026-08-11 when a post-edit load of `task-proposal` still showed the
pre-TOOL-82 wording).

**Decided, 2026-08-11 (the answer the row asked for): the primary checkout,
plain git, published by `sync`.** Read off the helper rather than argued:
`commit` and `land` both require an id that `exists` in the graph
(`scripts/task.sh#exists "$id" || die_unknown_task "$id"`),
so a claimless pass can only reach them by naming a task it does not own —
the misattribution measured above — and `workspace` needs an id to name a
tree at all. The primary route is complete without one: `git add` +
`git commit` are the two typed git commands `opencode.json` allows, staging
takes untracked paths (the refusal that made the old recipe a dead end is
`git commit -- <pathspec>`, which nothing here uses), and
`scripts/task.sh#local '$branch' was ahead; the board is fast-forwarded to it`
means `sync` publishes the pass's commit to the board every workspace bases
on. So the second option — a claimless id for `commit`/`land` — is NOT
needed, and no `scripts/task.sh` row was filed. Named paths rather than
`git add -A` because the primary is the user's tree: a whole-tree commit
there would sweep their work in progress under the pass's message, and the
guard that catches that case lives inside the helper the pass cannot call.
The one residual failure mode is stated in the bullet: a workspace landing
mid-pass makes `sync` divergent, which is the user's call to reconcile.
