### TOOL-227 -- Element naming + IFC layer assignment: Name= option on mint tools (W1, D05 -- the property bag exists, property.rs) and IfcPresentationLayerAssignment in the IFC export reusing DXF's LayerPolicy per-level/per-class split (dxf.rs:109-117). Verified gap: the export writes no IfcMaterial, no layer assignment, PredefinedType=$ for every class (ifc.rs:468-471); colour rides IfcStyledItem which displays fine, but a consultant filters and quantities by layer/material, not paint -- two walls of different construction are byte-identical except colour. D20 names why this is layer-ASSIGNMENT, not a model layer entity (eval panel 2026-08-14, usability T-c) ... done 2026-08-15

Filed by aurora.20260814-211647-f69 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** The panel's BIM seat measured the export gap: no IfcMaterial, no IfcPresentationLayerAssignment, PredefinedType=$ for every class (ifc.rs:468-471); colour rides IfcStyledItem (Reference-View-legal, displays fine) but a consultant filters and quantities by layer/material, not paint -- two walls of different construction are byte-identical except colour. The model has no material entity (D20), so this is layer-ASSIGNMENT and naming, not a material system. DXF's LayerPolicy per-level/per-class split already exists (dxf.rs:109-117) and is the shape to reuse. The property bag exists (property.rs).

**What done looks like.** Mint tools take Name= (stored on the element, exported as IfcRoot.Name); the IFC export emits IfcPresentationLayerAssignment per the LayerPolicy split (per level or per class, same enum DXF consumes); DXF layer naming and IFC layer assignment never diverge on the same document. Tests pin the assignment and the Name= round-trip.

**What it must not do.** No material entity, no IfcMaterial (D20 -- a model decision, explicitly deferred). No PredefinedType vocabulary work in this row ($ stays until a consumer names the need, the ifc.rs:84-87 precedent).

**The extension it leaves room for (D12).** Name= on elements is the handle a future schedules/quantities export groups by; layer assignment is the seam IfcMaterial would attach to if D20 is ever revisited with a named consumer.
