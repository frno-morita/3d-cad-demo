### TOOL-352 -- One-line chord-blindness contract on extrude.rs's ring_contains_point and subtract.rs's ring_contains -- both name the signed-angle-sum mechanism but neither names the arc-between-corners invisibility the validate.rs header states; add the contract line at both predicates (or delete this row into TOOL-322 if dedup lands first and leaves one site)

Filed by noctilucent.20260816-175946-ddf on 2026-08-16 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `crate/src/kernel/ops/extrude.rs#fn ring_contains_point` names the
signed-angle-sum mechanism but not the arc-between-corners invisibility the
`validate.rs` module header states ("an arc bulging across a
boundary between its corners is invisible"). Same at
`crate/src/kernel/ops/subtract.rs#fn ring_contains`. The 2026-08-16 evaluation's
kernel-architecture seat measured both as "landed, wrong shape" — mechanism
documented, blindness not. TOOL-322's dedup decision may leave one site, in
which case this row deletes into it.

**What done looks like.** One line at each predicate's contract: "the ring is
read as its chord polygon; an arc bulging across a boundary between corners
is invisible to this predicate — an arc-serving caller must build
`FlatEdge::Arc` first." Doc-only; no behaviour change. If TOOL-322 lands
first and leaves one copy, this row closes as superseded.

**What it must not do.** Must not implement the arc arm. Must not duplicate
TOOL-304's remaining two sites (terrain, validate.rs genus). Must not touch
the predicates' logic.

**The extension it leaves room for (D12).** The `FlatEdge::Arc` arm itself —
the preconditions at `crate/src/kernel/geom/intersect.rs` are the checklist
this row's doc lines point at.
