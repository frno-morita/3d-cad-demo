### TOOL-83 — the ideas pass still ends on a D54/D56 pathspec commit

**Evidence.** `.opencode/command/ideas-pass.md:29` closes its ritual with:

> End with the normal session ritual: session-log fragment (`./scripts/task.sh
> log path <your id>`, D68), **D54/D56 pathspec commit of exactly the files you
> touched**, and the D18 queue block in your final message.

D54, D56 and D59 each carry **"Superseded by D75"** in their own decision rows
(`PLAN.md:267`, `:269`, `:272`), and `AGENTS.md`'s finishing section is headed
"the pathspec era D45/D54/D56/D59 is superseded". So the one command that the
run-mode menu routes a triage pass through, on a pinned Fable model, still
prescribes a retired recipe.

It is wrong in the direction that bites. `git commit -- <paths>` **refuses an
untracked pathspec** — that refusal is the entire reason D56 had to exist — and
a promotion's outputs are all untracked: the new `.aurora/tasks.d/<id>.tsv`,
its `PLAN.d/<id>.md` brief (line 25 requires both), and the session-log
fragment. The measured responses to that exact dead end, before D56, were
rule-breaks with apologies (`9aa7ecd`, `648f71c`) and eight `.aurora/done/`
markers left `??` in one evening.

A second, milder instance of the same drift: `.opencode/agent/evaluate.md:135`
tells the orchestration evaluator to judge "the D54/D56 commit discipline",
i.e. to review a mechanism that no longer exists. One line.

**The question the fixer must answer, not skip.** The ideas pass is
**claimless** by design (`ideas-pass.md:16-17`, `:32` — "Claim nothing"), and
D75's replacement route is keyed to a claim at every step: `task.sh commit`,
`land` and `finish` all take `<id>` in the first position, and `workspace <id>`
needs one to name the tree. So "just say `task.sh finish`" is not a fix. Decide
and record which of these the pass uses:

- the **primary checkout**, whole-tree `git add -A` + `git commit` per
  AGENTS.md's stated fallback — with its one live guard (a dirty path inside a
  foreign claim refuses), noting the pass rewrites `.aurora/ideas.d/` rows that
  no claim covers; or
- a **workspace and the helper**, which requires giving the claimless pass an
  id `commit`/`land` accept — a change in `scripts/task.sh`, and therefore NOT
  this row's file list. If that is the answer, this row files it and stops.

**What done looks like.** `ideas-pass.md`'s closing bullet names the route a
claimless pass actually has, with no reference to D54/D56/D59 or to pathspecs,
and it stays a bullet — the command file is 32 lines and is not the place to
re-teach D75. `evaluate.md:135` names a discipline that exists. Nothing else in
either file changes.

**Must not.** Do not edit `scripts/task.sh` (not in `files:`; if the answer
needs a claimless `commit`, file that as its own row and say so in the report),
do not touch `.opencode/run-mode.md` or `.opencode/command/evaluate.md`
(TOOL-59's, and not implicated), and do not add a new commit ritual to
`AGENTS.md` — it already states the primary-checkout path. Verify edits with
`Read`, never by re-loading a skill or command: the Skill tool serves a copy
cached at session start (IDEA-86, re-confirmed 2026-08-11 when a post-edit load
of `task-proposal` still showed the pre-TOOL-82 wording).
