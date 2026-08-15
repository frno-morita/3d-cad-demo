### TOOL-156 -- Quantities engine and a read-only Schedule panel: a pure model module computes per-element volume (solid_volume, divergence-theorem exact), footprint area and wall net area via Document::openings_of, grouped by class/level in a docked table refreshed on document_revision -- the first surface that makes the IFC-aligned model (D6) earn rather than cost … done 2026-08-15

Filed by polaris.20260813-234030-0aa on 2026-08-13 via `task.sh file` (TOOL-98),
from a user-ordered Innovation evaluation whose full report sits in this
session's transcript. The user accepted this proposal verbatim; the evaluation
ranked it second of four and the highest seat-value of the set.

**The evidence.** The IFC-aligned semantic model (D6, designed in from Phase
0 at real cost) has nobody writing to it from the user's side:
`ElementClass::{Wall,Slab,Column,Beam,Roof,Opening,Space,Site,Generic}`
(element.rs:126), `PropertySet` with unit-typed values (property.rs — the
`length`/`area`/`volume` constructors at property.rs:60–75 are already
unit-aware), and the IFC4 exporter (F6c) that consumes all of it — yet the
product exposes no quantity anywhere. Meanwhile the exact machinery sits
host-tested in the kernel: `Topology::solid_volume` by divergence theorem
over exact f64 geometry (validated to mutation-test standard — not the mesh
sums every polygonal-BIM tool reports), `Document::openings_of` enumerating a
wall's hosted openings (document.rs:1670, the 6.2 relation), and
`Document::elements_on_level` for the grouping (document.rs:1197). "How many
m² of facade, m³ of concrete, per storey" is asked on every project; in
Revit it is a schedule you fight, in Rhino it barely exists, in AutoCAD it
does not. Aurora's number comes from the solid — that is the differentiator,
and this row is the first surface that makes D6 earn rather than cost.

**What done looks like.** (a) A new pure `crate/src/model/quantities.rs` (in
`aurora-kernel` — never the boundary): per-element measured quantities through
the existing typed accessors — volume from `Topology::solid_volume`,
footprint area from the downward-face projection `plan.rs` already walks,
wall net area = gross minus hosted openings via `openings_of`, counts by
class. (b) A `documentQuantities()` export in `wasm_api/objects.rs` returning
the computed table. (c) A docked Schedule panel (a new component under
`src/lib/components/`, beside the ObjectPanel) grouping elements by
class/level and showing the computed quantities, refreshed on
`document_revision` — the PERF-1 stamp — never per frame. Read-only: no
edit-in-table in this row. Tests in the repo's style: volume against
divergence-theorem truths on exact geometry; wall net against a hand-cut
`6.2` opening; grouping against `elements_on_level`; the engine runs host-side
with no GPU. `pnpm typecheck` passes (run `pnpm install --offline
--frozen-lockfile` and `pnpm build:wasm:dev` first, per AGENTS.md).

**What it must not do.** Key the cache on `ElementId` + `document_revision`,
NEVER on `SolidId`/`FaceId`: Phase 7 regen (`7.0`–`7.3`) kills those on every
`replace_recipe`, and a solid-keyed cache is the known rewrite this row must
not bake in. It must not write quantities back into `PropertySet` storage or
into the IFC export — measured-on-read is the contract; the IFC arm
(`IfcElementQuantity` payloads) is a follow-up this row deliberately leaves,
so the exporter stays the honest consumer that keeps the rules table growing
straight. It must not invent units: `property.rs`'s typed constructors are
the only unit vocabulary. And it is not a per-frame surface: recompute on
revision, or not at all (invariant 6 — no per-frame work crosses the
boundary, and a schedule recomputed per frame is exactly the smell PERF-1
exists to refuse).

**The extension it leaves room for (D12).** Named on the roadmap: Phase 7's
parametric quantities — a recipe-driven wall re-derives its quantities on
`replace_recipe`, and a quantity engine keyed on `ElementId` + recomputed on
revision is exactly the shape that survives (TOOL-155, the parametric Box, is
already ordered ahead of this row). The per-class quantity rules are a
growing table — each new element class adds an arm — and the IFC export arm
is additive against the same engine. Land it on the revision key and no
breaking change is owed later.
