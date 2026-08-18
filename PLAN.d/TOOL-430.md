### TOOL-430 -- High-res snapshot: offscreen re-render through the full pass chain at Nx print resolution, PNG download via the export door -- the take-a-picture step; batch render queue named as extension

Filed by prism.20260818-052040-9e4 on 2026-08-18 via `task.sh file` (TOOL-98).
User-ordered (D101 / TOOL-429's programme): the architect composes the
view interactively in the look-chain viewport, then takes the picture.
Tier order: after TOOL-415, so the picture contains SSAO, shadows and the
solar-study sun from day one.

**The evidence.** The renderer draws only to the canvas surface at canvas
resolution: the main pass resolves 4x MSAA straight to the surface view
(`crate-wasm/src/renderer.rs#aurora-main-pass`), and nothing renders to a
texture a caller could read back. The export surface has geometry doors
only -- `crate-wasm/src/wasm_api/export.rs#pub fn export_glb` and its
OBJ/STL/DXF/IFC siblings -- so the composed *image* has no door at all: a
reviewer today screenshots the browser at screen resolution, losing the
composition work the TOOL-409..415 chain paid for.

**What done looks like.** One capture call renders the CURRENT camera
through the full pass chain -- background, contours, SSAO, shadows,
tone-mapped mesh pass, everything the frame draws except the UI overlay
(selection highlights, gumball, rubber band: UI is not the picture) --
into an offscreen target at N times the canvas resolution (N and the
print presets are named constants), reads the pixels back, and hands
them across the boundary ONCE as encodable bytes; the chrome turns them
into a PNG download (a one-shot `toBlob`/OffscreenCanvas hop is thin
chrome, not per-frame work). Grid inclusion is a parameter, default off
(presentation shots are gridless; the viewport keeps it). The button
lands beside the display controls in the components dir (TOOL-413's
toolbox era owns the layout; this row adds its control, which is why the
dep and the shared `files:` run through TOOL-415/413). Acceptance: a
4x-resolution PNG of the seeded scene whose pixels visibly carry AO +
shadows, produced without the interactive frame loop stalling more than
the capture itself.

**What it must not do.** No per-frame JS and no per-frame readback
(invariant 6 -- capture is one-shot by construction). The interactive
path's MSAA and pass structure are untouched: supersampling IS the
offscreen quality mechanism, not a second MSAA config. No `Globals`
growth without moving every WGSL declaration and the
`crate-wasm/tests/shaders.rs` offset assertions in the same change
(0.7a). No new dependencies (D22): PNG encoding stays on the browser
side of the boundary rather than pulling an image crate into the wasm.
The clip-plane discard (TOOL-204) applies in the capture exactly as in
the live frame -- a sectioned view captures as sectioned.

**The extension it leaves room for (D12).** Two, both on the board's
horizon: the **batch render queue** -- capture(view) over TOOL-431's
named-view list, one call per view, which is why the capture entry takes
a camera rather than reading the live one from inside; and TOOL-433's
native headless renderer, which ports exactly this offscreen
render-to-texture path off the browser. Write the offscreen entry as a
camera-parameterised function and both consumers arrive without a
rewrite.
