### TOOL-114 — `NameIndex::collisions` becomes a gate, not a query … done 2026-08-13

Filed 2026-08-12 from the user-ordered innovation evaluation, on the row
`crate/src/model/regen.rs` names itself.

**The evidence.**

`crate/src/model/regen.rs` states the precondition in its own "what this row
deliberately does not do" section:

> **No dependency between features.** One recipe, one element, one solid.
> Feature B consuming feature A's face is where topological naming actually
> bleeds, and it wants `NameIndex::collisions` promoted to a gate first.

The mechanism exists and is load-bearing for nothing.
`crate/src/kernel/topo/name_index.rs#pub fn collisions` returns every
`PersistentName` carried by more than one entity, with the entities in arena
order, and `crate/src/kernel/topo/name_index.rs#pub struct Collision` is the
report type. Its callers across `crate/src` and `crate-wasm/src` are tests and
doc comments — `kernel/ops/transform.rs` builds one in three tests,
`model/regen.rs` in three more. Nothing in a shipping path consults it.

So a regeneration that makes a name ambiguous is not refused; it succeeds, and
the ambiguity surfaces later as `NameIndex::resolve` answering "with whichever
the walk reached first" (`regen.rs`'s own words). That is the failure mode every
parametric CAD tool ships and none detects. Aurora already computes the
detection.

**What done looks like.**

`rebuild` refuses a regeneration whose result leaves a name carried by more than
one entity, with a typed `RegenError` variant naming the collision — the same
posture `RegenError::Defective` already takes for a validator defect, and for the
same reason: *"a user who edits a parameter into an illegal value must get a
refusal, not an object that vanishes"* (`regen.rs`). The refusal restores the
caller's topology, exactly as the `Defective` arm does today with
`topology.remove_solid(solid)`.

A test that builds two elements sharing one `FeatureId` and asserts the second
regeneration is refused by name — not by defect count — is what proves the gate
is a gate.

**What it must not do.**

- **Do not place the check inside the swap window.** `rebuild` deliberately
  attaches the replacement before freeing the previous solid ("the order is the
  invariant... no window exists in which the element points at geometry that is
  not there"), and for the duration of that window *two solids built from one
  feature id carry byte-identical names* — `regen.rs` says so outright and calls
  the absence of an index there the reason it is safe. A gate built naively at
  the top of the window fires on every single regeneration. The check belongs
  after `topology.remove_solid(previous)`, or it must be scoped to exclude the
  outgoing solid.
- **Watch the cost, and measure it before choosing.** `collisions()` walks
  solids, faces, edges and vertices of the *whole* topology, and `NameIndex` is
  rebuilt from scratch each time (it "holds handles, and handles go dead"). A
  full-topology name walk per regeneration is a different complexity class from
  the rebuild itself. If it does not pay, scope the assertion to the names the
  rebuilt solid actually minted rather than weakening it to a debug assert — a
  gate that compiles out is not a gate.
- **Do not build the multi-feature dependency graph.** That is the thing this
  row is the precondition for, not the row. One recipe, one element, one solid
  stays true here.
- **Do not touch `crate/src/kernel/topo/name_index.rs`.** If `collisions()`
  needs a scoped sibling, that is a `0.3a`-owned change and a separate row —
  agree it before claiming, the way `6.2` is told to agree its `ToolError`
  widening.
- `TOOL-111` fixes this module's stale header first; this row will edit the same
  header again, and the dep edge exists for that overlap.

**The extension it leaves room for (D12).**

Two, and they are the reason the gate is worth more than its refusal.

`6.2` and Phase 6 booleans: D84 names a face born on a cut and warns that a
wall's `Sweep { profile_edge: 0 }` meeting a window tool's
`Sweep { profile_edge: 0 }` is exactly the collision that makes an edge
unnameable. A gate that reports collisions by name is how that class of bug is
caught at the operation instead of at the next resolve.

Annotation and dimensions: D25 records that *"annotation attached to a face needs
the same name resolver the parametric half needs"*, and a reference the user can
see is only as good as the guarantee that it resolves to one entity. Report the
`Collision` rather than a boolean, so a future surface can say *which*
references are unstable without this code changing.
