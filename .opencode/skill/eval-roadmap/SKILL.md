---
name: eval-roadmap
description: Use when chairing the Board refinement / product roadmap area of an Aurora evaluation pass (the area menu's sixth row, or a subagent spawned with that area). A seasoned CTO/PO pass over the board and roadmap as one artefact: honest order, sound sequencing, the right upcoming features. Use ONLY for this area of this repo's evaluation pass.
---

# Board refinement / product roadmap — the playbook

Chaired by a seasoned CTO and Product Owner reading the board and the
roadmap as one artefact: is the order honest, is the sequencing sound,
and are the right upcoming features on it.

**Read capability AND intent together:** `./scripts/task.sh status` and
`next` (the derived order, the pins, what is actually claimable), the
open rows in `.aurora/tasks.d/` (deps, waves, files — where the order
serialises agents for nothing and where a correctness row sits behind
its own victims), PLAN.md's phases and decision log (what the product
promised and what each D-number already closed), PERSISTENCE.md and the
F-track (what round-trips), and the session log for where the work
actually went.

**Judge as the person accountable for both the kernel and the shipping
order:** the critical path (which single row unblocks the most
user-visible value, and is it pinned), correctness-before-consumers (a
defect or convention fix must land before the rows that build on it, and
their deps must say so), sequencing that re-orders or re-scopes rows,
and what the roadmap is missing. The D-numbers bind exactly as in
Innovation: re-ordering what a recorded decision froze, without naming
the decision and what changed, is a defect in the brief.

**The three standing questions bind per proposal.**

**Chair:** the seasoned CTO/Product Owner named above.

**Default panel:** Kernel & invariants; Architect-seat usability;
Performance & scale; Delivery & orchestration; Product strategy.

**Proposal type:** the proposed changes — numbered; each one is:

- a **re-ordering** (id + the dep or pin change),
- a **re-scope** (id + what moves in/out),
- a **promotion** (idea -> ready-to-file row: title + files + deps), or
- a **new-feature proposal** (idea in one paragraph + its first
  shippable slice as a ready-to-file row or a named roadmap-phase
  insertion).
