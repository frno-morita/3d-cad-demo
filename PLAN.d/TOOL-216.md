### TOOL-216 -- IfcDoor/IfcWindow filling: ElementClass::Door/Window variants + RelationKind::Fills (lives in document.rs:162, not a relation.rs), minted into a hosted Opening and exported as IFCRELFILLSELEMENT against it (ifc.rs:643-664s match has exactly one arm today). Verified gap: a consultant Revit import of a TOOL-215 opening shows the HOLE, no door object, no schedule row, no fire rating -- acceptable for massing exchange, not for a door schedule. Early-design scope: IfcDoor/IfcWindow with Name and OverallWidth/OverallHeight; swing semantics and psets are follow-on room, not this row (eval panel 2026-08-14, usability T-a) ... done 2026-08-15

Filed by aurora.20260814-211647-f69 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** The 2026-08-14 panel's BIM seat read the exporter: RelationKind lives in document.rs:162 and its IFC arm has exactly one case (ifc.rs:643-664, Voids); ElementClass (element.rs:126-147) has no Door/Window variant; so a consultant's Revit import of a TOOL-215 opening shows the hole, no door object, no schedule row, no fire rating. IFC's door/window contract is IfcDoor/IfcWindow FILLING the IfcOpeningElement via IfcRelFillsElement. Acceptable for massing exchange, not for a door schedule.

**What done looks like.** ElementClass::Door and ::Window exist and are mintable into a hosted opening (filling it); RelationKind::Fills with the exporter's second arm emitting IFCRELFILLSELEMENT (door/window relating to the opening) while the opening keeps its IFCRELVOIDSELEMENT to the host; containment unchanged. Entities carry Name and OverallWidth/OverallHeight. Tests pin: fills-relation present, voids-relation intact, containment correct, GlobalIds stable.

**What it must not do.** Early-design scope only: no IfcDoorTypeOperationEnum swing semantics, no psets, no hardware (follow-on room, not this row). RelationKind::permits (element.rs:214) is asked in exactly one place -- extend it there, not at call sites. Persisted schema: a new class variant and relation kind must round-trip; check schema-version policy with the persist owner pattern (additive-at-end, the F1b/TOOL-206 precedent) rather than bumping blindly.

**The extension it leaves room for (D12).** Swing-arc 2D symbols in DXF sections are the named follow-on (TOOL-152's section loops + this row's filling relation); the fills relation is also what a window schedule export would group by.
