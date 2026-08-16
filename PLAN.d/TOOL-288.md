### TOOL-288 -- Decide the paper-space frame's type and unit: D25's fourth frame, decided ahead of the first sheet row

Filed by the 2026-08-16 Innovation evaluation pass (P3's precondition; the
interop seat's decision row). This is a DECISION row: its product is a PLAN.md
decision entry plus the type sketch in `model/mod.rs`; implementation rides with
the first sheet task per PLAN.md:610-611.

**The evidence.** D25 reserves paper space as "a fourth coordinate frame" and
states the obligation: a paper coordinate must never be stored as if it were a
model metre (PLAN.md:504-508). PLAN.md:591-620 adds the sequencing rule: the
frame type is minted in the SAME change as the first sheet feature, and the
rule's precondition is exactly the first sheet row. The panel's interop
findings that bound the decision: the DXF writer pins `$INSUNITS=6` (metres)
and `$ACADVER=AC1015` (R2000), both in `crate/src/persist/export/dxf.rs#fn header` — R2000 viewports
cannot carry a per-viewport UCS, so section viewports must be pre-transformed
to WCS (which `crate/src/persist/export/plan.rs#fn section` already does by emitting loops in the section
frame flat at z=0 — a lucky alignment worth naming in the decision). Mixed
paper-units (mm paper, m model) is the classic 1:1=1:1000 import bug; the
recommendation is paper = model = metres for v1. The viewport↔model association
is the REFERENCE shape (a viewport NAMES a stored section/CPlane and positions
it in paper coordinates), never the baked shape — that is what keeps D25's two
frames distinct.

**What done looks like.** A PLAN.md decision entry (D-series) recording: the
paper frame's type name and home (`crate/src/model/`), metres as the paper unit
with the mixed-unit hazard named, the reference-shape viewport association, and
the R2000 pre-transform rule. `model/mod.rs` gains the type sketch (or a stated
anchor for it). No sheet feature, no DXF writer change.

**What it must not do.** Do not build sheets — PLAN.md:610-611 binds the frame
MINT to the first sheet row; this row only records the decision so the sheet
row's claimer does not design in flight. Do not pick millimetres without
answering the `$INSUNITS=6` zoom-factor hazard in the entry.

**The extension it leaves room for (D12).** PDF export later renders the same
sheet model; the decision should not foreclose a non-DXF renderer (it is about
the FRAME, not the writer).
