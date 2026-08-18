### TOOL-453 -- Qto_SpaceBaseQuantities: the quantities.rs comment -- the standard names no base set for a space -- is FALSE in IFC4; add the Space arm (NetFloorArea, GrossVolume, height, perimeter) plus exporter block and SchedulePanel column; space areas are the most-demanded quantity in practice (BIM seat)

Filed by svalbard.20260818-060709-493 on 2026-08-18 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `crate/src/model/quantities.rs#fn named_quantities` said
"The standard names no base set for a space ... `ElementClass::Space |
ElementClass::Site => return None`". That is false in IFC4:
`Qto_SpaceBaseQuantities` is a published base set (IFC 4.3 docs §5.4.5.6,
"New resource" in IFC4), naming `GrossVolume`, `NetFloorArea`,
`GrossPerimeter`, `Height` and more. The false comment hid the most-demanded
quantity in practice (BIM seat: room areas) from the schedule, the IFC
exporter's quantity arm, and the service report — all three read the one
`named` table.

**What done looks like.** `named_quantities`'s `Space` arm returns
`GrossVolume` (the solid's own volume), `NetFloorArea` (the footprint), the
plan bounding-box `GrossPerimeter` and `Height` (vertical extent) — each an
alias of a measurement the engine already takes, in the standard's order.
`Site` keeps the empty arm (the standard genuinely names it no base set).
Both quantities.rs tests pin the names and the head-to-head values; a
solid-backed space now flows to the exporter's `IfcElementQuantity` and the
service report's `ElementRow` by the same empty-arm signal those consumers
already read. The SchedulePanel names the standard's word
(`NetFloorArea`) on a Space row's footprint cell — presentation only, the
number is the engine's unchanged `footprintArea`.

**What it must not do.** The wall/ceiling area quantities
(`GrossWallArea`/`NetWallArea`/`GrossCeilingArea`/`NetCeilingArea`) are
omitted, not faked: they measure the space's *bounding elements* (walls,
ceilings), which the engine does not walk — the row's own contract is that a
class whose base set names a quantity the engine does not measure omits it
rather than guessing. `FinishCeilingHeight`/`FinishFloorHeight` likewise (no
flooring model today). `NetPerimeter` (excluding virtual boundaries) needs a
boundary model the footprint does not carry; `GrossPerimeter` off the plan
bbox is the honest alias. Stale "no base set for Space" comments in
`crate/src/persist/export/ifc.rs` and `crate-service/src/report.rs` are in
files this row does not own and their *behavior* is driven by the empty arm,
which is now correct — the words are follow-up, not this row's edit.

**The extension it leaves room for (D12).** The `Space` arm is one more arm
in the rules table — the "growing table" the module header states — so a
future bounding-elements walk (space→wall boundary areas) adds the wall-area
quantities as more entries in this same arm, never a rewrite. `NetPerimeter`
and the finish heights join when the model carries boundaries and flooring.
The simpler design (no Space arm) loses because the standard names the set
and the BIM seat asks for it first.
