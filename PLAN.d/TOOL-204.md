### TOOL-204 -- Live-view section: renderer clip-plane uniform driven from Document::sections (TOOL-152's stored derivation), so the viewport and the DXF drawing stay the same cut -- the view half the brief deliberately deferred … done 2026-08-15

**The evidence.** `TOOL-152` (done 2026-08-14) stored the section derivation —
`Document::sections: Vec<(String, CPlane)>`, fed by `Section Name=<stored
frame>` (`crate-wasm/src/wasm_api/commands.rs#perform_section`) and drawn by the DXF export
(`wasm_api/export.rs` collects the same list) — and its own brief named the
deferred half: "No viewport clip plane … the live-view half is its own row
(renderer clip uniform, GPU-side)". `crate/src/model/document.rs#sections`' doc
reserves the seam explicitly: "the *view* half reads this same list when its
row lands — a renderer clip uniform per section, added where this is read,
with no change to what is stored." Until this row, nothing read the list in
the view: `rg sections` over `crate-wasm/src` found the command, the export
and nothing else, and `renderer.rs` had no clip state. The view and the
drawing were therefore one edit away from drifting in the incumbent way
(Rhino: `ClippingPlane` is display-only, `Section` bakes curves) — the exact
defect TOOL-152's filing exists to prevent.

**What done looks like.** A new `clip_plane: [f32; 4]` field at the end of
`uniforms.rs`'s `Globals` (xyz = unit normal toward the kept side, w = signed
distance from the render-space origin), folded from a model-space
`(point, normal)` in `Globals::new` — the one f64→f32 boundary, so the plane
is the same derivation the DXF consumes. `mesh.wgsl`'s fragment stage
discards when `dot(world_position, xyz) - w < 0`; `NO_CLIP_PLANE =
[0,0,0,-f32::MAX]` is the no-section value, a keep-everything constant rather
than a mode branch. `Renderer::active_clip: Option<(DVec3, DVec3)>` is the
renderer state, written per frame by the new `wasm_api/section_view.rs`
(`App::sync_clip_view`), which resolves the newest entry of
`Document::sections` — insertion order is the answer to "what did the user
last cut" — keyed on `document_revision` so an idle frame costs one integer
compare. The kept side is the section frame's −Z (the side the building
stands on). Host tests in `uniforms.rs` assert the empty value, the fold
through a non-zero `RenderOrigin` (points either side of the cut classified
against the uploaded f32 plane), and degenerate-normal collapse;
`crate-wasm/tests/shaders.rs` compares the WGSL layout including the new
field; `purity.rs` lists the new boundary file.

**What it must not do.** No kernel changes beyond the `Globals` field: which
section is *live* is boundary policy (session state), and D40 puts the
policy's half in the boundary with the pure fold host-tested. No clipping of
the grid or the overlay — the grid is the reference the cut is read against,
and overlay lines are UI (a gumball handle behind the cut must still drag);
both shaders declare the field unused for the one-buffer reason. No picker
UI, no per-section visibility list, no hatching — the scope is the derivation
feeding the view. No second transform in `renderer.rs`: the offset folding
stays inside `Globals::new` (invariant 3's single-constructor rule).

**The extension it leaves room for (D12).** Named on the roadmap: a section
picker (per-viewport active-section selection) and multiple simultaneous clip
planes (Rhino's `ClippingPlane` parity). The picker is additive: it changes
which entry `section_view` resolves, not the field, the fold, or the shader —
`write_ground_slot`'s doc already records the per-viewport-CPlane precedent
("a per-viewport CPlane is one call per viewport from here"). Multiple planes
would widen the uniform to an array; the field is last in the block precisely
so a layout change is one edit with `shaders.rs` catching every declaration.
Neither is built; the room is left, not the structure.
