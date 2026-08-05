---
name: task-proposal
description: Use at the END of Aurora implementation work — after `task.sh done`, before the final report — to add follow-up rows to .aurora/tasks.tsv for work discovered while doing the task. Also use when asked to "add a task", "put that on the board", "file that as a task", or when you hit a seam, defect, or requirement in a file you do not own and cannot fix. Use ONLY for this repo's task graph, not for TODO comments or general planning.
---

# Proposing new Aurora tasks

You have just finished a task. You know things the board does not: a seam you
had to leave, a defect in a file you could not touch, a requirement the next
agent will trip over. **Write those down as rows, then stop.**

This runs *after* `./scripts/task.sh done <id>` and *before* your final report.
Adding a row is not starting work — you still hold no claim and still end the
session (`AGENTS.md`, one task per agent session).

## The bar: evidence, not ideas

Add a row only for work you **encountered**. If you cannot point at the file,
the line, or the failure that produced it, it does not go on the board.

Qualifies — all four of these are real rows from this repo's history:

- **A seam you were forced to leave.** `0.7` kept `addExtrusion`'s footprint as
  `&[f32]` because widening it would have broken `state.svelte.ts`, a file it did
  not own. Named, with the reason, and left for `GATE`.
- **A defect in a file you do not own.** `0.7` found `done` broken by a `mktemp`
  template; `scripts/task.sh` belonged to `TOOL-5`, so it reported instead of
  editing, and the fix was folded into that row.
- **A requirement you discovered for someone else's task.** `TOOL-5` learned that
  a selftest must exercise `done`'s *success* path, because a refusal-only test
  would have missed the bug it had just fixed. That went into `TOOL-2`'s notes.
- **Roadmap work with no row yet.** `PLAN.md` describes it, `tasks.tsv` does not.

Does **not** qualify:

- "While I was in there I noticed we could also…" — refactors for tidiness,
  speculative features, performance work with no measurement.
- Anything already inside an existing row's brief. Extend that row instead.
- Work you want to keep doing. A row is not a way to hold the session open.
- Future-proofing that D12 does not cover. D12 needs a **named** extension
  already on the roadmap, not a hypothetical.

**When in doubt, file it as an idea instead** — see the `idea-capture` skill and
`.aurora/ideas.tsv`. That is the whole point of having two lists: the bar for
capturing a thought is deliberately low, the bar for putting a claimable row on
the board is deliberately high, and `RECUR-IDEAS` moves things from the first to
the second once someone with clean context has judged them. A speculative row
costs an agent a whole session building something nobody needed; a speculative
idea costs one line.

## Prefer editing an existing row

If the work lands in a file another row already owns, **do not add a row** —
widen that row's title and add the detail to its `PLAN.md` notes. Two rows
against one file are two agents queueing for one lock, and neither can be marked
done while the other is mid-flight.

This is what happened with the `mktemp` fix: it went into `TOOL-5` (which already
owned `scripts/task.sh`) rather than becoming its own row, and `TOOL-5` was moved
to the head of its wave because it had become urgent.

Moving an existing row is also a legitimate edit. Row order within a wave *is*
the priority signal — `next` prints in file order — so a task that has become
blocking belongs at the top of its band.

## Row format

Five **tab**-separated fields. Spaces will parse as part of a field and corrupt
the row silently.

```
id <TAB> wave <TAB> deps(comma or -) <TAB> files(comma or -) <TAB> title
```

- **id** — `TOOL-<n>` for tooling and process work; the roadmap's phase number
  (`3.1`, `5.2`) for implementation. Never reuse an id, including a done one:
  ids appear in `.aurora/done/` markers and in `PLAN.md` section headings.
- **wave** — the priority band. Never lower than the highest wave among its
  `deps`. If it depends on nothing and unblocks nothing, it belongs in the wave
  its files belong to, at the bottom.
- **deps** — real ordering constraints only, comma separated, `-` for none. A dep
  you add "to be safe" serialises two agents for nothing.
- **files** — every file or directory the task may edit, comma separated. A
  directory (`crate/src/model`) covers everything beneath it. `-` means the task
  edits no source (see `GATE`).
- **title** — one line, imperative, specific enough to claim from. Say what the
  task *is*, not what it is about.

Position the row by how much it unblocks: critical path first, then most-
unblocking, leaves last. A leaf is the right pick only for a surplus agent, so
putting one high misdirects the next agent.

## The rule that causes real damage

**Overlapping `files` requires a dependency edge between the two rows.** Without
one, both are claimable at the same moment, both agents edit the same file, and
the first to run `done` compiles the other's half-written code.

Check before you commit to a row:

```sh
awk -F'\t' '!/^#/ && NF>=4 {n=split($4,f,","); for(i=1;i<=n;i++) if(f[i]!="-") print f[i]"\t"$1}' \
  .aurora/tasks.tsv | sort \
  | awk -F'\t' '{if($1==last) print "OVERLAP  "$1"  <-  "lastid" + "$2; last=$1; lastid=$2}'
```

Every overlap it prints must have a dependency path in one direction. Direct or
transitive both count — `0.2` and `SETUP-2` share `geotrait.rs` and are ordered
through `0.2 -> 0.1 -> SETUP-2`, while `0.8` depends on `0.7` directly because
both own `renderer.rs`.

One historical exception is still in the file: `TOOL-1` and `TOOL-3` both own
`scripts/task.sh` with `deps` of `-`, so nothing ordered them. That only stayed
safe because `TOOL-1` was wave 0 and happened to land first. **A wave difference
is not enforcement** — `next` merely *prefers* lower waves, and any available task
can be claimed by anyone. Do not copy that pattern.

The check compares exact strings, so it will not catch a directory containing
another row's file (`crate/src/model` vs `crate/src/model/store.rs`). Read the
`files` column yourself for containment.

## `PLAN.md` notes are mandatory

A row with no design notes is a trap: the next agent claims it, cannot tell what
"done" means, and either guesses or releases it. Add a section under the same id
recording:

1. **The evidence.** What you hit, in which file, at which line. This is what
   stops the row being re-litigated as speculation later.
2. **What done looks like.** The observable condition, not a vibe.
3. **What it must not do** — ownership boundaries, invariants in play, and any
   design already ruled out, so the next agent does not re-derive it.
4. **The extension it leaves room for**, if D12 applies, named explicitly.

Also tick nothing. The row is unstarted; the checkbox belongs to whoever does it.

## Sequence

```sh
./scripts/task.sh done <your-id>     # first: finish what you were doing
# ... read .aurora/tasks.tsv fresh, then edit it ...
./scripts/task.sh show <new-id>      # parses? deps and files as intended?
./scripts/task.sh next               # appears where you expect in the order?
./scripts/task.sh status             # whole board still coherent?
```

Re-read `tasks.tsv` immediately before editing. In a shared working tree another
agent may have added a row since you last looked, and a stale edit silently drops
theirs.

Verify the field count of anything you touched:

```sh
awk -F'\t' '!/^#/ && NF && NF!=5 {print "BAD ROW: "NR": "$0}' .aurora/tasks.tsv
```

## Then stop

Report the rows you added, with one line of justification each, and end the
session. **Do not claim what you just filed** — a fresh session reads `PLAN.md`
and `AGENTS.md` from a clean context, which is exactly what the task graph
assumes, and the residue of the task you just finished is the worst possible
starting point for the one you just invented.

The user decides what runs next.
