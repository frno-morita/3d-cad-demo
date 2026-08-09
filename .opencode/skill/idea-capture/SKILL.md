---
name: idea-capture
description: Use at the very END of Aurora work — after `task.sh done` and after the `task-proposal` skill, immediately before the final report and sign-off — to append one-line entries to .aurora/ideas.tsv for things noticed but not worth a task row. Also use when asked to "capture that", "note that for later", "add to the ideas list", or when you are about to mention an observation only in your closing message. Use ONLY for this repo's idea list.
---

# Capturing ideas before you sign off

Last step of the session. You have `done` your task and filed any follow-up rows
with `task-proposal`. What is left is the small number of things you *found* that
someone will otherwise trip over.

(Editing this file? The Skill tool serves a copy cached at session start, so
re-loading the skill after an edit returns the pre-edit text — verify with Read,
never by re-loading.)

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

If you find yourself unsure which it is, it is an idea — a later triage pass
(user-ordered, D42) makes that call with clean context. If you are unsure it
even clears the bar below, it does not: do not file it.

## The bar (D41): a defect, a blocker, or a requirement — nothing else

The queue reached 62 open rows in four days under a lower bar, and re-reading
them cost more than they were worth. A row must clear **all three**:

1. **It is a defect, a blocker, or a requirement** — something is wrong, in the
   way, or needed. Not an observation, not a style preference, not "worth
   noting".
2. **It names a file and a consequence** — what breaks, or what a later task hits.
3. **Nobody reachable can act on it now.** Advice addressed to one unclaimed row
   goes in that row's *title* (its claimer reads it at claim time); a fact whose
   natural reader is the next editor of a file goes in a comment at the call
   site. A row here is the fallback, not the default.

Good — these are seeded rows in the file:

- "Object ids are Vec indices (`scene.rs:83`) so deletion invalidates every later
  handle — this contradicts invariant 7"
- "`Scene::add_mesh` uploads and drops `MeshData` (`scene.rs:71`), so no CPU-side
  geometry survives for raycasting — `2.0` picking needs it"

Not filed:

- "Improve performance" / "clean up the renderer" — nothing to act on.
- "Consider using a BVH" — a solution with no problem attached.
- A restatement of a recorded decision, or of another row.
- Anything you have not actually seen in this tree.
- Anything whose only reader would be a triage pass that rejects it. When in
  doubt, do not file — a real defect will be found again; a filler row costs
  every future pass a read.

**Keep the idea column under ~500 characters.** It is the queue's only
scannable surface; the argument belongs in the row that promotes it.

## Rules

1. **One line each.** No `PLAN.md` section. An idea earns prose when it is
   promoted to a task, not before — that is what keeps the design record free of
   things that never happen.
2. **Zero to two per session is normal.** Filing nothing is a fine outcome and
   the usual one. Five or more means the bar above was not applied, and every
   one of them costs a future agent a read.
3. **Check for duplicates first.** `grep` the file before appending. A second copy
   of an existing idea makes the queue longer without making it better.
4. **Insert by priority, do not append by reflex.** Order among `open` rows *is*
   the priority. Putting yours at the top is a claim that it beats everything
   already there — be prepared to defend it, and put it in the middle or the
   bottom when that is honest.
5. **Do not promote your own ideas.** Converting an idea into a task happens in
   a later, user-ordered triage pass, by a reader with clean context. Filing and
   judging in one breath defeats the queue.
6. **Never edit another row's status or outcome.** Those columns belong to a
   triage pass.
7. **Append; never rewrite the file.** Add your rows with an insert or an append
   that leaves every other byte alone — not a read-the-whole-file, edit, write-it-
   back. You hold no claim on this file and another session may be writing it
   right now (`IDEA-24`); a whole-file write silently drops whatever landed since
   your read. A dropped row leaves an id gap `task.sh lint` reports against the
   archive's ids as the floor.
8. **The archive is read-only.** `.aurora/ideas-archive.tsv` (D42) is frozen
   history: grep it to avoid re-filing a known duplicate, never append to it or
   edit it. A defect it holds that you just re-hit is re-filed HERE, fresh id,
   with today's evidence.

## Format

Five tab-separated fields — tabs, not spaces:

```
id <TAB> status <TAB> raised-by <TAB> idea: what, and why it matters <TAB> outcome
```

- `id` — **minted, never read off the file**: `./scripts/task.sh mint idea`
  prints the next free `IDEA-<n>` and records it atomically, so two sessions
  filing at once cannot take one number (TOOL-52 — the read-and-pick workflow
  is how ids collided four times in two days). Mint immediately before
  appending: your reservation fills its slot for today, but a number still
  unfiled tomorrow is an attributed gap finding until someone waives it.
  Never reuse an id, including rejected ones.
- `status` — `open` when you file it. Only a triage pass writes the other four:
  `promoted` (became a task, outcome is its id), `rejected` (with a reason),
  `decide` (a question only the user can answer, so it left the queue and gets
  re-reported to them every pass — see `PLAN.md`, D13), or `settled` (the user
  answered it and no task was needed; the outcome cites the `D<n>` in the decision
  log that holds the actual rule — D15).
- `raised-by` — your **whole** `AURORA_AGENT` value, session suffix included:
  `corona.20260807-124512-1f3`, not `corona`. The stem alone names an agent, and
  six of those serve dozens of sessions — 18 rows here already say `corona` and
  14 say `borealis` with nothing telling the runs apart (**D33**). If you have no
  id yet, `./scripts/task.sh session <stem>` mints one and needs no claim, which
  is the case this duty is: you are filing rows holding nothing.
- `idea` — one line covering **what** and **why it matters**. The "why" is what
  lets a later reader judge it without re-deriving your session.
- `outcome` — `-`.

Verify before you finish with **`./scripts/task.sh lint`** — its ideas half
checks fields, ids (unique and gapless), status vocabulary and outcomes, and it
prints the `idea queue` block the queue report needs. Do not hand-roll `awk` or
`grep -c` counts: a typo'd status is invisible to a grep but is a lint finding.

The queue report itself is **not this skill's duty** — it belongs to `AGENTS.md`,
under "Report the queue, every session" (D18), which states it unconditionally
for every session whether or not anything was filed. Read it there and do not
restate it here.

That split is the whole point. This page is about *appending* rows, so its own
description tells an agent to load it when it has something to file — which meant
the agent with nothing to file, whose report is shortest, never reached the
`decide` re-reporting rule that used to sit at this spot. Ten rows have reached
`decide` and two have left. A second copy of the rule here would also be the
divergence `0.1a` exists to remove.

## Then sign off

List the ideas you filed in your report, one line each, so the user can veto them
now rather than discovering them later. Then end the session — filing an idea is
not permission to start on it, and triage happens only when the user orders a
pass (D42).
