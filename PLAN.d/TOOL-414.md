### TOOL-414 -- Reseed the demo as a full house on the terrain: multi-room walls with hosted door/window openings, slabs on both levels, flat roof, palette -- first launch reads as architecture, not a tech demo done 2026-08-18

Filed by glacier.20260817-194528-0c0 on 2026-08-17 via `task.sh file` (TOOL-98).
User-ordered 2026-08-17: the seeded scene "got utterly laughed at"; the ask
is "a full house on the curved ground".

**The evidence.** The seed today (the `crate/src/geometry/seed.rs` module
header lists it) is three masses, two named levels, ONE wall south of the
L-plan hosting a door and a window through the real hosted-subtract path,
and a synthetic heightfield Site (TOOL-365). Every ingredient of a house is
proven -- hosted openings (6.1/6.2), levels, terrain, palette
(`crate-wasm/src/wasm_api/objects.rs#fn seed_palette`) -- but the
assembly is a kernel test bed, not a building, and first-launch is the one
scene every visitor judges. Volumes of seeded solids are asserted in
`crate/tests/gate.rs` ("their gate literals with them", seed.rs header), so
a reseed owns those literals too.

**What done looks like.** First paint shows a small, recognizable dwelling
sitting on the existing curved terrain: perimeter walls forming 2-3 rooms
on the ground level, at least one interior wall with a hosted door, 2+
windows through exterior walls (the same subtract family the current wall
demonstrates), floor slabs on both existing levels, a flat roof slab
(parapet optional), and the palette extended so walls/slabs/roof/site read
as distinct muted materials rather than five greys. `classify` (D50) must
read the walls as `Wall` and slabs as `Slab` from their proportions -- the
seed demonstrating the classifier is part of the point. Gate literals in
`crate/tests/gate.rs` are recomputed for the new solids (they are
derivation cross-checks, not sacred numbers -- recompute via the divergence
theorem the way the existing literals were). Object count stays modest
(under ~30 solids) so cold start does not regress. The element NAMES the
object list shows read as a house ("North wall", "Roof", "Site"...); keep
"Site" for the terrain -- tests and the contour command's refusal text key
on a Site element existing.

**What it must not do.** No pitched roof: extrusion is footprint-in-XY
along +Z only (invariant 5), and a gable needs a kernel op nobody has --
flat-roof modern is the honest scope, and the brief says so precisely so
the claimer does not burn a session discovering it. No new kernel ops, no
`model/` or `persist/` edits (the seed is geometry-side; the palette write
path in objects.rs already exists). Do not delete the terrain or replace it
with a plane -- "on the curved ground" is the order. Check which tests
reference current seed names/volumes before renaming: gate.rs is owned;
references elsewhere (e.g. command tests using "L-plan mass") mean keeping
that mass or updating only tests this row's files cover -- if one outside
the files column blocks, stop and report rather than widening ownership.

**The extension it leaves room for (D12).** Phase 7's parametric elements
will re-mint walls/slabs from recipes; keeping the house's dimensions as
named constants (the wall/door/window constants --
`crate/src/geometry/seed.rs#pub const SOUTH_WALL_GROUND` and its
neighbours) lets the parametric version assert against the same numbers. A pitched-roof
kernel op, if ever wanted, is its own future row -- nothing here prepares
for it beyond not pretending it exists.
