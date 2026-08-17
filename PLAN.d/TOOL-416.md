### TOOL-416 -- Live-draggable section plane: draw the active cut as a viewport handle, drag along its normal / rotate updating Document::sections live -- adjust the cut without re-running Section (user-ordered)

Filed by glacier.20260817-194528-0c0 on 2026-08-17 via `task.sh file` (TOOL-98).
User-ordered 2026-08-17: offered "toolbox reachability is enough" vs a
live-draggable plane, the user chose dragging. Dep: TOOL-294 owns
`crate/src/model/document.rs`, where the section-update API this row needs
must land after that row's work.

**The evidence.** The live cut already works end to end: `Section Name=A`
stores a frame on `Document::sections`
(`crate-wasm/src/wasm_api/commands.rs#fn perform_section`, TOOL-152), the
newest entry clips the viewport (`crate-wasm/src/wasm_api/section_view.rs`
module header, TOOL-204), and the
`crate-wasm/src/shaders/mesh.wgsl#globals.clip_plane.xyz` test discards the
cut side. But the plane
is invisible -- nothing draws it -- and the only way to move a cut is to
reposition the CPlane and cut again (section_view's header defers any
picker/adjustment as "additive on top"). The user asked for exactly the
adjustment half: grab the plane, slide it, watch the cut move.

**What done looks like.** When a live section exists: a subtle handle is
drawn at the cut -- the plane's boundary rectangle (sized to the scene's
bounds projection) plus a normal-direction arrow, through the existing
overlay producers in `crate-wasm/src/wasm_api/draw.rs` (session half,
`OverlayDepth::OnTop`, like the gumball's strokes -- the grid is proof
translucent reference geometry reads well). Pointer-down on the handle
starts a drag (`pointer.rs`, priority below object picking except when the
handle itself is hit); dragging translates the cut along its normal;
a rotate affordance may ship as a stretch goal but the translate-drag is
the acceptance bar. The document is the single source of truth: the drag
mutates the stored section through a `set_section_frame`-shaped API on
`Document` (replace-the-newest semantics consistent with section_view's
"newest is live" rule), the revision detector picks it up
(`App::sync_clip_view` already re-resolves per document revision -- zero
new plumbing), and the NEXT DXF export is the moved cut by construction
(the one-derivation promise TOOL-204 documents). Undo: one record per
completed drag, the gumball's pattern (4.1), never one per pointer-move.
Escape mid-drag restores the pre-drag frame.

**What it must not do.** Sections do not become objects or elements -- they
stay `Document::sections` entries (TOOL-152's shape); the handle is
overlay, not a solid, and is not selectable, only draggable. Do not poke
the renderer's clip directly from the drag -- mutate the document and let
`sync_clip_view` see it, or the viewport and the export drift, which is the
exact defect TOOL-204 exists to make impossible. Do not reuse the gumball
widget itself (it is bound to selection; this handle is
selection-independent) -- reuse its *patterns* (pixel-sized handles, one
undo per drag). Hidden-Site/stale rules for contours are not this row's
concern. `document.rs` changes are the minimal setter TOOL-294's landed
shape allows.

**The extension it leaves room for (D12).** Multiple stored sections and a
picker: section_view's header already names a picker as additive; this
handle binds to "the live (newest) section", so a picker later changes
*which* section is live, and the handle follows with no change here. A
rotate handle completes the same widget if the translate ships first --
design the handle struct with the rotation affordance as a variant, build
only translate if time presses, and say which shipped in the report.
