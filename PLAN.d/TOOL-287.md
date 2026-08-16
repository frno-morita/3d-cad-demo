### TOOL-287 -- Per-class QTO names in the quantities rules table (Slab NetArea, Column/Beam CrossSectionArea, Door/Window Area+Height+Width)

Filed by the 2026-08-16 Innovation evaluation pass (interop seat; precondition
of the P4 report, filed as TOOL-286's sibling).

**The evidence.** The IFC quantity arm (`crate/src/persist/export/ifc.rs:617-648`)
writes `NetVolume`, `NetFootprintArea`, `GrossSideArea`, `NetSideArea` on EVERY
armed class. Checked against buildingSMART's published IFC4x3 QTO tables:
`Qto_DoorBaseQuantities` names only Width/Height/Perimeter/Area (NO volume);
`Qto_SlabBaseQuantities` names `GrossArea`/`NetArea` (no footprint); Column/Beam
have `CrossSectionArea` (no footprint); only `Qto_WallBaseQuantities` matches
what Aurora writes today (the pinned test at `ifc.rs:2702-2707` is wall-shaped).
The engine vocabulary (`crate/src/model/quantities.rs:83-103`: `volume`,
`footprint_area`, `wall.net_area`, `wall.gross_area`) is the same wall-shaped
dialect, and the JSON side (`objects.rs:1787` `documentQuantities`) inherits it.
A JSON report whose keys are a private dialect is a deliverable whose entire
value is the vocabulary.

**What done looks like.** The per-class rules table (`quantities.rs:247-252`)
names its outputs per class against the QTO standard: Slab emits `NetArea`
(aliasing today's `footprint_area` — all kernel slabs are prismatic), Column/Beam
emit `CrossSectionArea`, Door/Window emit `Area`/`Height`/`Width`/`Perimeter`,
Opening emits `Area`/`Volume`, Wall keeps the existing correct trio. The IFC arm
AND any JSON report mint names from that ONE table. Existing wall pins keep
passing; a per-class name pin test is added.

**What it must not do.** Do not change what is MEASURED — the engine is
measured-on-read off divergence-theorem solids and this row is naming only. Do
not rename `wall.*` fields (they are correct and pinned).

**The extension it leaves room for (D12).** One naming arm per class is the
shape every future class (Stair, Space, Roof-as-tool) plugs into without a
second naming pass.
