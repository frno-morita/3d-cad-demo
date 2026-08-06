---
name: idea-capture
description: Use at the very END of Aurora work — after `task.sh done` and after the `task-proposal` skill, immediately before the final report and sign-off — to append one-line entries to .aurora/ideas.tsv for things noticed but not worth a task row. Also use when asked to "capture that", "note that for later", "add to the ideas list", or when you are about to mention an observation only in your closing message. Use ONLY for this repo's idea list.
---

# Capturing ideas before you sign off

Last step of the session. You have `done` your task and filed any follow-up rows
with `task-proposal`. What is left is everything you *noticed* — the things about
to be lost the moment this conversation ends.

**If you are about to write "worth noting…" or "one thing I spotted…" in your
final message, that belongs in `.aurora/ideas.tsv` first.** A closing message is
read once by one person; the idea list is read by every agent that runs
`RECUR-IDEAS`.

## Idea or task?

`task-proposal` already ran. Anything that cleared its bar — evidenced, ownable
files, a definition of done — is a **row in `tasks.tsv`** and is not your problem
here.

An **idea** is what is left over: real enough to write down, not yet shaped
enough to claim.

| | Task row | Idea |
| --- | --- | --- |
| You can name the files it owns | yes | not necessarily |
| You can say what "done" looks like | yes | not yet |
| Someone could claim it tomorrow | yes | no — it needs shaping first |
| Where | `.aurora/tasks.tsv` + `PLAN.md` notes | one line in `.aurora/ideas.tsv` |

If you find yourself unsure which it is, it is an idea. `RECUR-IDEAS` exists to
make that call later, with clean context.

## The bar is low, but it is not zero

An idea must be **concrete enough for a future reader to act on without you**.
That almost always means a file, a line, or a named condition.

Good — these are seeded rows in the file:

- "Object ids are Vec indices (`scene.rs:83`) so deletion invalidates every later
  handle — this contradicts invariant 7"
- "`Scene::add_mesh` uploads and drops `MeshData` (`scene.rs:71`), so no CPU-side
  geometry survives for raycasting — `2.0` picking needs it"

Not good enough:

- "Improve performance" / "clean up the renderer" / "better error handling" —
  nothing to act on, and nobody can tell when it is finished.
- "Consider using a BVH" — a solution with no problem attached. Write the problem:
  what was slow, measured how.
- Anything you have not actually seen. This file is for observations, not
  brainstorming.

## Rules

1. **One line each.** No `PLAN.md` section. An idea earns prose when it is
   promoted to a task, not before — that is what keeps the design record free of
   things that never happen.
2. **A handful per session, at most.** Three or four is a full session's worth of
   genuine observation. Ten means you started inventing, and every one of them
   costs a future agent a read.
3. **Check for duplicates first.** `grep` the file before appending. A second copy
   of an existing idea makes the queue longer without making it better.
4. **Insert by priority, do not append by reflex.** Order among `open` rows *is*
   the priority. Putting yours at the top is a claim that it beats everything
   already there — be prepared to defend it, and put it in the middle or the
   bottom when that is honest.
5. **Do not promote your own ideas.** Converting an idea into a task is
   `RECUR-IDEAS`, in a later session, by a reader with clean context. Filing and
   judging in one breath defeats the queue.
6. **Never edit another row's status or outcome.** Those columns belong to
   whoever runs `RECUR-IDEAS`.
7. **Append; never rewrite the file.** Add your rows with an insert or an append
   that leaves every other byte alone — not a read-the-whole-file, edit, write-it-
   back. You hold no claim on this file and `RECUR-IDEAS` may be editing it right
   now (`IDEA-24`); a whole-file write silently drops whatever landed since your
   read. Same rule for `RECUR-IDEAS` itself, in the other direction.

## Format

Five tab-separated fields — tabs, not spaces:

```
id <TAB> status <TAB> raised-by <TAB> idea: what, and why it matters <TAB> outcome
```

- `id` — next free `IDEA-<n>`. Never reuse one, including rejected ones.
- `status` — `open` when you file it. Only `RECUR-IDEAS` writes the other four:
  `promoted` (became a task, outcome is its id), `rejected` (with a reason),
  `decide` (a question only the user can answer, so it left the queue and gets
  re-reported to them every pass — see `PLAN.md`, D13), or `settled` (the user
  answered it and no task was needed; the outcome cites the `D<n>` in the decision
  log that holds the actual rule — D15).
- `raised-by` — your `AURORA_AGENT` name.
- `idea` — one line covering **what** and **why it matters**. The "why" is what
  lets a later reader judge it without re-deriving your session.
- `outcome` — `-`.

Verify before you finish:

```sh
awk -F'\t' '!/^#/ && NF && NF!=5 {print "BAD ROW: "NR": "$0}' .aurora/ideas.tsv
grep -c '	open	' .aurora/ideas.tsv       # queue depth
grep -c '	decide	' .aurora/ideas.tsv     # questions waiting on the user
```

The two counts are for the queue report, and **that report is not this skill's
duty** — it belongs to `AGENTS.md`, under "Report the queue, every session"
(D18), which states it unconditionally for every session whether or not anything
was filed. Read it there and do not restate it here.

That split is the whole point. This page is about *appending* rows, so its own
description tells an agent to load it when it has something to file — which meant
the agent with nothing to file, whose report is shortest, never reached the
`decide` re-reporting rule that used to sit at this spot. Ten rows have reached
`decide` and two have left. A second copy of the rule here would also be the
divergence `0.1a` exists to remove.

## Then sign off

List the ideas you filed in your report, one line each, so the user can veto them
now rather than discovering them later. Then end the session — filing an idea is
not permission to start on it, and `RECUR-IDEAS` is a task like any other.
