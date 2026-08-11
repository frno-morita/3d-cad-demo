### TOOL-67 — a conflicted `land` is finishable by the agent that hit it (promotes IDEA-189; user-ordered "Do fixes/actions", 2026-08-11) … done 2026-08-11

**Evidence — one session, five manual interventions.** `1.11` finished green,
committed, and could not land: `1.7` had appended to the tail of
`PLAN.d/1.11.md` while it worked, so `land`'s rebase onto the board tip
conflicted in that one file. `land` aborted cleanly, as designed, and printed

```
    git rebase 3072860   # in this workspace, fix conflicts as git directs
```

which **no agent can run**: the tracked `opencode.json` denies `git rebase*`
(D58). Three further facts, all measured that afternoon and none of them
guessable from the code:

1. **Relaxing the rule mid-session does nothing.** `git rebase*` was flipped
   `deny` → `ask` in `opencode.json` and the very next call was refused
   against the *old* rule set: the permission map is read once, at session
   start. So "just allow it" is not a workaround, and neither is any wording
   an agent could type — an env-prefixed `GIT_EDITOR=true git rebase …`
   evades the deny by *pattern* rather than by permission, which is the one
   thing a guard like this must not reward.
2. **The user's by-hand run stops too.** `git rebase --continue` opens the
   commit-message editor, and this machine has no `vim`: `error: cannot run
   vim: No such file or directory`. The recovery therefore needs
   `GIT_EDITOR=true` (or `-c core.editor=true`) even from a human shell.
3. **The agent CAN do the interesting half.** Resolving the conflict is
   reading two prose blocks and keeping both — Edit/Write work, `git add` is
   permitted. Only the three git verbs around it are out of reach.

This is not a rare shape. Four sessions landed on 2026-08-11 within one hour,
`land` rebased on nearly every one of them, and the conflicting file was a
`PLAN.d/<id>.md` two sessions both appended to — which is exactly what D71's
one-brief-per-id design *invites* when a neighbour folds a requirement into
your row's brief mid-flight.

**What done looks like.** A conflicted land is finished from inside
`task.sh`, with no `git` verb typed by the agent:

- `land` detects the conflict it already causes and **leaves the rebase in
  progress** rather than aborting — conflicted paths in the tree, everything
  else staged — and says which files are the agent's to resolve and what to
  run next. (Today it aborts; that is the line to change, and the abort must
  stay reachable for whoever wants it — see "must not".)
- A second entry point (`land` re-run, or `land --continue`; the claimer
  picks) verifies no unmerged path remains, runs the continue with a
  no-op editor, replays the rest, then **re-runs the gate and pushes** —
  the D65 regate is not optional and is what makes resolving-in-place safe.
- An abandoned resolution has one command that puts the tree back where the
  abort would have left it, and says so.
- `AGENTS.md`'s "Commit, then land" section stops printing a recovery its
  own reader is denied, and its "never rebase by hand mid-ritual" line
  becomes true rather than contradicted by the tool's own advice.
- `task_selftest.sh` covers the conflict path end to end: two commits over
  one file, land, resolve, continue, land — the success path, not only the
  refusal (TOOL-2's rule, learned the same way).

**Worth weighing first, because it may delete most of the problem.** A
`.gitattributes` giving `PLAN.d/*.md` and `SESSIONS.d/*.md` `merge=union`
would have resolved today's conflict *without a human*: both sides appended
distinct blocks at EOF, and union is precisely "keep both, in order" — the
resolution done by hand. Union merge on prose is not universally safe (two
sessions editing one paragraph interleave into nonsense), so scope it to the
append-only files and leave `PLAN.md` alone. Do this as well as the flow
above, never instead of it: union merge narrows *which* lands conflict, the
flow decides whether a conflict is survivable at all.

**Must not.** Do not widen the permission rules to fix this — the deny is
D58's, it survives a fresh clone deliberately, and the whole point of the fix
is that `task.sh` is the one place git is driven (D63). Do not auto-resolve a
source conflict: a rebase that silently picks a side in `crate/src/**` is how
two green changes become one broken tree, and D65's regate is a check, not a
licence. Do not leave the rebase in progress on a *failed* regate without
saying exactly how to get out — a workspace stuck mid-rebase blocks its own
`commit`, and `workspace remove` refuses it. Keep every existing refusal:
dirty tree, missing marker, and the five-loss race report.

**D12 room.** The resolve-in-place flow is the same shape a future
`land --queue` (MIGRATION.md Stage D, deferred by D78) would need — one
session's commits, replayed, regated, published — so put the continue/regate
half behind a named function rather than inline in `land`, and a queue runner
calls it instead of reimplementing it.

**What shipped (2026-08-11).** All of the above, plus one thing the brief did
not anticipate. `land` stops the replay in the tree and names the conflicted
files, the two ways out, and why `git rebase` is not one of them;
`land --continue` refuses while conflict markers remain, otherwise stages the
resolution itself (`git add` is the only verb needed once the markers are
gone), drives `rebase --continue` with **no editor at all** — the brief's
measured `GIT_EDITOR=true`, plus `GIT_SEQUENCE_EDITOR` and `-c core.editor` so
no environment can reintroduce vim — stops again on a later commit that
conflicts, skips one the resolution emptied, then re-gates and pushes;
`land --abort` restores exactly the state the old abort imposed. `commit`,
`done` and a plain `land` all refuse mid-replay, naming the two ways out:
`git commit` there folds the resolution into a rebase git is still driving,
and a gate over a half-applied merge measures nothing. The publish half is
`land_replay_and_push()`, which is the named function the D12 note asks for.

The unanticipated part is the **regate debt**. D65's regate had been a
consequence of *this command having rebased*, so a resolution that also left
an unrelated file dirty — resolve, `commit`, `land` again — would have pushed
an untested combination with no rebase in the final land to trigger a gate.
The debt is now a file in the per-worktree git dir, written when a replay
stops and cleared only by a green regate or by `--abort`, so it survives as
many commands as the agent needs.

`.gitattributes` (new file) gives `PLAN.d/*.md` and `SESSIONS.d/*.md`
`merge=union`, scoped exactly as the brief argues and measured both ways: the
union case rebases clean and keeps both blocks in order, the same fixture
without the file conflicts. `task_selftest.sh` covers the conflict path end to
end — stop, guards, marker refusal, abort-restores, resolve-and-continue with
its regate and push, and the union merge — 969 checks pass, and a deliberately
regressed copy of `task.sh` (conflict aborts again) turns 26 of them red.
