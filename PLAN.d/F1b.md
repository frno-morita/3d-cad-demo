### F1b — the `DOC ` chunk must carry the curve arena (filed by `3.5`, 2026-08-08) done 2026-08-08

**Evidence, and it is a defect rather than a gap.** `3.5` gave `Document` a
third arena (`crate/src/model/document.rs#pub fn add_curve`) and could **not**
extend the decoder to match: `crate/src/model/document.rs#pub(crate) const fn
from_parts` says in its own doc comment that it is "the one place that lists
every field, so a field added later is a compile error here rather than a value
silently dropped on load" — and honouring that guard produces a compile error
in `crate/src/persist/doc.rs`, which `F4` holds and `3.5` did not own. So the
arena is defaulted empty there, the exception is written into that doc comment,
and **a save/load cycle drops every drawn curve, silently**. That is the exact
state the guard exists to prevent.

**Why it is not yet urgent, and when it becomes so.** Nothing outside
`persist`'s own tests calls `encode` today, so the loss is latent. `F2` is the
row that puts save and load behind a file menu; the day it lands, a user draws
a plan, saves, reopens and finds their setting-out lines gone. `F2` is neither
a dependency nor a dependent of this row — they share no file — so the
ordering is the user's call, not the graph's.

**What done looks like.** `from_parts` takes the curve arena, so the guard
above is true again with no exception written into it. The `DOC ` chunk carries
the arena in raw-parts form beside the element and level arenas — slot index,
generation and free list preserved (PERSISTENCE.md §4.3.5) — a document with
curves round-trips to an equal document, and equal documents still encode to
identical bytes (§4.3.1). Each curve goes back through
`crate/src/model/curve.rs#pub fn polyline` or `closed_polyline` rather than
being assembled: the document's tolerance is decoded first (that is why it is
first), so the checked constructors are available and §4.3.3 applies unchanged.

**The one thing this row must get right: write a KIND TAG per curve.** A
`DrawnCurve` is an enum with one variant precisely because
`crate::kernel::topo::Curve::Arc` is the extension D17 gates, and the *file
format* is where that choice stops being reversible — a bare point list per
curve cannot later say "this one is an arc" without a version bump. Reserve
tag `1` and refuse it on both sides with a typed error, exactly as
`crate/src/persist/topo.rs#fn put_curve` already does for `Curve::Arc`. D12:
adding an accepted form later is backwards-compatible, removing one is not.

**What it must not do.** Do not widen `DrawnCurve` or `Polyline` to make
encoding convenient — `Polyline`'s fields are private so that every value has
been checked, and a `pub(crate)` verbatim rebuild is only justified if a
constructor genuinely cannot reproduce the stored value (the `CPlane`/`Arc`
case `F1a` records; a polyline is not one, because it stores what it is given).
Do not put curves in the `TOPO` chunk: a drawn curve is model state and carries
no topology.

**Shipped as written, and it cost three files the row did not list**
(`substorm.20260808-202757-351`, user-approved mid-session). Adding an arena to
`DOC ` moves every byte after the element arena, which no amount of care keeps
inside `doc.rs`:

- `crate/src/persist/tests.rs` asserts an empty payload's exact length — six
  arena counts now, not four — and is where the round-trip sweep's fixtures
  live, so `wall_with_opening` gained an open polyline and a closed ring. It has
  four new tests: the reserved kind tag, the three refusals a constructor makes
  through a file, the closed flag as *data*, and a curve handle resolving after
  a load.
- `crate/src/persist/error.rs` gained `Part::Curves` and `Part::DrawnCurve`.
  Reusing `Part::Curve` would have printed "an edge's curve" for a document
  curve — two types, two tag tables, and a refusal that names the wrong one
  sends a reader to the wrong half of the file. `LoadError::ReservedCurve` is
  **shared** with `TOPO`'s arc, deliberately: one refusal, because neither arc
  is constructible and the part is not what a reader needs.
- `crate/src/persist/fixtures/v1.aurora` was **re-minted**, keeping schema 1.
  PERSISTENCE.md §4.3.2 batches schema churn until the first release users store
  work in, and there has been none — so a v2 with a migration path would have
  been ceremony over a file nobody has. The licence expires with the first
  shipped build, not with `F2`; the constant's doc comment in `tests.rs` says so
  at the place the next agent will look.

**What the next agent should know.** The curve arena's free list is written and
checked but is always empty: `Document` has no `remove_curve` yet
(`crate/src/model/document.rs#pub fn curves` says removal "exists to be added").
The framing already carries it, so that row is a mutator and nothing here.

