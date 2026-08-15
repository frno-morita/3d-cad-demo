### TOOL-268 -- IFC IfcElementQuantity export arm: feed document_quantities' measured volumes/areas/net-areas into the IFC4 exporter as Qto_* payloads (Qto_WallBaseQuantities NetSideArea et al) — TOOL-156's engine is measured-on-read and deliberately left this arm out, so the exporter stays the honest consumer of the same rules table

Filed by pulsars.20260815-120121-6d1 on 2026-08-15 via `task.sh file` (TOOL-98),
from the TOOL-156 session: the brief's own "what it must not do" names this arm
as the follow-up that row deliberately leaves.

**The evidence.** `crate/src/persist/export/ifc.rs` (the F6c exporter) writes
classes, psets, colour and georef for every element but no quantity anywhere —
the `Qto_*` property-set family (`Qto_WallBaseQuantities`,
`Qto_SlabBaseQuantities`, …) is the IFC4 quantity channel a consultant's
takeoff reads. `crate/src/model/quantities.rs` (TOOL-156) now computes exactly
those values measured-on-read from the solid: `volume`, `footprint_area`, and
per-wall `gross_area`/`net_area`, already typed as `PropertyValue`
(Area/Volume), which is the unit vocabulary an `IfcQuantityArea`/
`IfcQuantityVolume` payload carries. The engine's own module header names this
arm as its consumer: "the IFC export arm is additive against the same engine."

**What done looks like.** A mapping in `ifc.rs` from each physical
`ElementClass` to its `Qto_<Class>BaseQuantities` set, populated from
`element_quantities` (never re-derived — the rules table is the engine's, and a
second halving or opening measure here is the drift the row exists to refuse).
Net/gross wall area both export (IFC's `NetSideArea`/`GrossSideArea` pair).
Quantities are computed at export time from the live solid — measured-on-read
is the contract, so a saved document stores none of them and the exporter
cannot disagree with the schedule panel by construction. Tests in the repo's
style: a hand-cut wall exports a `NetSideArea` that matches the engine's own
number, and the value lands in the right pset on the right entity.

**What it must not do.** Store a quantity (the document holds none; the export
is a read), invent a per-class rule the engine does not already have (a class
with no arm exports no quantities rather than a wrong one), or key anything on
`SolidId` (Phase 7 regen kills those; the engine's `ElementId` keying is the
one this arm reads through). Ordered after TOOL-228 (the IFC consumer smoke
fixture) so the quantity assertions land in a fixture that already validates
against the schema.
