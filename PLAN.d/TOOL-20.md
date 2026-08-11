### TOOL-20 — the baseline moves to `BASELINE.md` (D32, promoted from `IDEA-13`, done 2026-08-07)

**The evidence, re-measured at promotion and not taken from the row.** `PLAN.md`'s
last section is headed `## Baseline: what exists today` and carries a seven-bullet
list, "Known gaps as of baseline". **Three of the seven are false, not stale**:

1. "No unprojection — `camera.rs` has `view_projection()` but no screen->world
   ray" — `0.7` shipped `ray_from_ndc`, `world_to_ndc` and `pixels_per_metre_at`,
   and `3.0` and `4.0` both consume them.
2. "Only a `TriangleList` pipeline — no lines" — `0.8` shipped two `LineList`
   pipelines and `MeshData::edges()`.
3. "No linter, formatter, or CI" — `TOOL-2` shipped `pnpm lint:core` and
   `.github/workflows/ci.yml`, which now runs six jobs.

A fourth ("`Object` has no id, name, layer or visibility") has already been
patched in place with a "now split across tasks" clause, which is the failure
mode rather than a counter-example: the list is being *maintained* as if it were
current, one bullet at a time, under a heading that promises currency. Four more
bullets carry five raw line citations between them — into `crate-wasm/src/scene.rs`,
`crate-wasm/src/renderer.rs` and `crate/src/geometry/primitives.rs` — which `TOOL-14`
deliberately **froze** rather than migrate to anchors under D24. That is the
tell: the section is already treated as history by the one tool that had to
classify it, while its heading still says "today".

**What done looks like.**

1. `BASELINE.md` exists at the repo root, carrying the moved content under a
   heading that **states the date the snapshot was true and does not claim
   currency** — the whole point of D32, so a heading like "as of 2026-08-05" and
   not "what exists today". Its line-number citations move with it unchanged;
   they are a description of a tree at a date and re-anchoring them would be
   fiction.
2. The `## Baseline: what exists today` section is **gone** from `PLAN.md`,
   replaced by nothing. `PLAN.md`'s "You are here" section is the current-state
   record and `.aurora/tasks.tsv` is the work record; a pointer would be a third
   claim on the same ground.
3. Each of the three false bullets is marked in `BASELINE.md` with what closed it
   and when — `0.7`, `0.8`, `TOOL-2`. A frozen snapshot that is *known* wrong in
   three places and does not say so is a trap with a date on it.

**What it must not do.**

- **Do not edit `scripts/check_citations.sh`.** `FROZEN_SECTIONS` names
  `"## Baseline: what exists today"` and that entry goes stale the moment this
  lands — but the file belongs to `TOOL-15` (in flight) and `TOOL-19`, and
  `TOOL-19` has been widened to remove the entry and given a dep on this row so
  the order is right. An entry matching no heading is inert, not red, so the gap
  between the two rows is safe. Removing it here would be a co-declaration of a
  file another agent is editing right now.
- **Do not re-anchor the moved line citations** (see 1). `check_citations.sh`
  reads `PLAN.md` alone, so `BASELINE.md` is unchecked — that is `IDEA-80`'s
  territory, not this row's, and it is the reason the citations may move verbatim.
- **Do not delete the content.** That was option (c) and D32 refused it.
- **Do not add `PLAN.md` to this row's `files`.** D32 makes that prohibition a
  stated rule. The one-time excision is an ordinary `PLAN.md` edit of the kind
  every session already makes under the session-log duty.

**Why `files` is `BASELINE.md` alone, which is the substance of D32 rather than a
formality.** The row is claimable *because* the thing it owns from here on is a
real file. The excision is a single edit in a file with no owner; the
maintenance — which is where `IDEA-13` says the rot happened, one silent patch at
a time — lands somewhere `lint` can see it and a future row can claim it.

**D12 — the extension is `IDEA-80`.** Once citation checking widens past
`PLAN.md`, `BASELINE.md` is already a separate file with its own heading and its
own date, so it can be added to the checked set or explicitly exempted as history
without moving a line of prose. Leaving the baseline inside `PLAN.md` would have
forced that choice to be made per-section instead, in the file where sections are
exactly what cannot be owned.

