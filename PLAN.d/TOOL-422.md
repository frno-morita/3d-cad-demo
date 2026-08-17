### TOOL-422 -- Explode solid->sheets: Element geometry widens to Solid|Sheet (doc codec), explode_solid_element retires the parent and mints one Generic sheet element per face in one undo record, tess/draw adopt shell roots -- Rhino parity for x

Filed by zenith.20260817-192517-ffe on 2026-08-17 (user-ordered: the Explode
roadmap arc). Fourth of four; deps TOOL-421 (the kernel substrate), TOOL-420
(the command chain), TOOL-293/TOOL-320 (file ordering on persist/doc.rs and
tess.rs).

**The evidence.** With TOOL-421 landed the kernel can hold N sheet bodies
copied from a solid's faces, but nothing above it can: an element's geometry
is `crate/src/model/element.rs#solid: Option<SolidId>` — a sheet is not
representable at the model layer, not persisted, not tessellated, not drawn.
The mesher itself already handles the shape — the tess fixture builds
"`an open shell of one face`" (crate/src/kernel/tess.rs) — so the display leg
is adoption, not new math. Per-piece naming is solved by TOOL-421's
fresh-FeatureId copy driven from `crate/src/command/tools/mint.rs#struct
FeatureSeq` (monotonic, outside the undo ring, one per Topology), and the
no-alias window rule in `crate/src/kernel/ops/transform.rs` (a moved solid
retires its source inside the call) fixes the shape of the door: the parent
solid and its pieces must never coexist as live roots carrying one name.

**What done looks like.** (1) Element geometry becomes a two-variant ref —
Solid(SolidId) | Sheet(ShellId) — with `element.rs` accessors so existing
solid-path callers read exactly as today; class for minted pieces is
`Generic` (IfcBuildingElementProxy, the stated escape hatch). (2)
`Document::explode_solid_element(id)` in `document.rs`: reads the element's
solid, calls TOOL-421's face copy once per face with a FeatureSeq-issued
feature each, removes the parent solid and its element, mints one sheet
element per piece (name, level, visibility, color inherited; placement
identity), bumps revision — ONE undo record at the command layer. (3)
`persist/doc.rs` codec for the widened ref + round-trip test (P6 window). (4)
tess/draw adoption: sheet-rooted bodies tessellate (both faces visible —
open shells have no material side yet; state the chosen convention in the
mesh) and draw/pick them as whole objects through the existing per-object
mesh path; `geometry/draw.rs`'s adoption scan learns shell roots. (5) The
Explode command (TOOL-419/420's explode.rs) gains the solid arm: `x` on a
selected solid element yields its faces as independently selectable sheet
elements — Rhino parity. (6) Exporters are OUT of v1 by stated policy: a
sheet element does not export to IFC/DXF; if a counted-skip advisory line
requires editing an exporter, stop and report (not this row's files) — the
follow-up is filed when this lands.

**What it must not do.** No sub-object selection — Explode acts on the WHOLE
selected solid, so no face-pick is needed; do not build one. Do not extend
ElementClass. Do not let parent and pieces coexist across any observable
boundary (undo restores the parent WITH its pieces gone — one record). Do
not edit exporters, `pick.rs` (expected untouched via the mesh path; stop
and report if not), or `wasm_api` files. TOOL-294 was amended (deps += this
row) so the wall-recipe slice mints against the widened geometry ref rather
than being rebased across it.

**The extension it leaves room for (D12).** ExtractSurface — ONE face out,
parent kept — is the verb that needs the sub-object pick this row refuses to
build; it reuses the same face copy and the same sheet element, so it is one
command plus the pick when Phase 2's sub-object selection lands. Join
(sheets -> solid, Explode's inverse) reuses the same ref and codec. Blocks
stay out until their phase.
