### TOOL-136 -- DECIDE how an imported terrain Site carries its solid: Authored element vs Recipe::heightfield+regen arm vs a third provenance door -- F9d's brief mints a Derived Site but set_derived_solid is pub(super) and regen replays extrusion-only Recipes, so F9d cannot complete as written; record the decision in PLAN.md

Filed by kimik3 on 2026-08-13 via `task.sh file` (TOOL-98), from a
user-ordered evaluation pass whose full findings are the session's report.

**The evidence.** `PLAN.d/F9d.md` (its "What to build" list) says F9d mints
"the Derived Site element whose solid is the F9a heightfield". Today that is
impossible: `Recipe` is extrusion-only (feature + profile + sweep,
`crate/src/model/element.rs#pub const fn extrusion`), `regen::rebuild`
destructures exactly that and calls `extrude`
(`crate/src/model/regen.rs#pub fn rebuild`), `Element::set_solid` refuses a
Derived element (`crate/src/model/element.rs#pub fn set_solid`), and
`set_derived_solid` is crate-private -- only `model::regen` may attach derived
geometry (`crate/src/model/element.rs#pub(crate) fn set_derived_solid`). Every
`Surface::Heightfield` construction outside machinery is a test fixture (the
`Surface::Heightfield(grid)` literals in `crate/src/kernel/topo/validate.rs`,
`crate/src/kernel/tess.rs` and `crate/src/kernel/topo/topology.rs` test
modules).

**What done looks like.** A PLAN.md decision entry naming which of the three
shapes an imported Site takes, and F9d's brief amended to match. The options
as the evaluation laid them out:

- (a) Site minted **Authored** -- works today, no model change; drops the D25
  provenance story (the element no longer records that it came from an
  import), and the gumball/Move can edit it like any authored solid.
- (b) a `Recipe::heightfield` variant + regen arm -- keeps provenance, but
  the DEM grid (or a content-addressed reference) rides the recipe, hence
  every undo `Snapshot` (`crate/src/command/history.rs#pub struct Snapshot`
  clones Document+Topology whole) and the v2 codec.
- (c) a third provenance door beside `add_derived_element` -- the D25 one-way
  rule's open design space.

The smallest honest answer the evaluation recommended: (a) for v1, one
sentence in F9d's brief, recipe-ification later if provenance proves worth
its memory cost.

**What it must not do.** This row edits PLAN.md and PLAN.d/F9d.md only -- it
is a decision, not an implementation. It must not pick (b) without also
scoping the undo-snapshot memory cost (a 2048^2 grid is ~32 MB per snapshot
record, `crate/src/command/history.rs#pub struct Snapshot`) and the codec
change; if (b) is wanted, the row that implements it is TOOL-137's follow-up,
not this one.

**The extension it leaves room for (D12).** If (a) is chosen, the decision
should say explicitly that a later `Recipe::heightfield` migration is not
foreclosed -- an Authored element can be re-minted Derived by a later row,
whereas a (b) recipe baked into the v2 codec is permanent wire format.
