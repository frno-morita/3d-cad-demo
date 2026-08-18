### TOOL-434 -- Environment lighting tier: procedural-sky/HDR IBL (irradiance + prefiltered specular) replacing the constant hemi ambient, sky pass unified with background.wgsl -- the presentation-grade step after materials

Filed by prism.20260818-052040-9e4 on 2026-08-18 via `task.sh file` (TOOL-98).
User-ordered (D101 / TOOL-429's programme): the last lighting tier
between the look chain and presentation grade. Deps run through
TOOL-432 (materials -- roughness is what the specular prefilter answers
to) and TOOL-433 (the factored pass composition this row extends serves
both targets once instead of twice).

**The evidence.** The ambient term is a constant: the lighting sum in
`crate-wasm/src/shaders/mesh.wgsl#Hemispheric ambient` interpolates two
fixed colours by the normal's z and adds it to one directional key --
physically a two-texel environment. Meanwhile the background pass
(`crate-wasm/src/shaders/background.wgsl`) draws a sky the lighting
never sees: an object lit from nowhere stands in front of a horizon it
ignores. Flat-parameter materials under that rig read dead -- PBR's
roughness response IS a response to incoming light variety, so
TOOL-432's materials only pay off over a real environment.

**What done looks like.** A procedural-sky environment (analytic
gradient + sun disc consistent with `light_dir`; the constants named)
prefiltered into the two standard IBL products -- an irradiance term for
diffuse and a roughness-indexed prefiltered specular chain -- consumed
by the mesh shading in place of the constant hemi pair, with the AO
factor (TOOL-411's, already landed by then) multiplying the environment
diffuse exactly as it multiplied the hemi term. The background pass
draws THE SAME environment, so the horizon an object reflects is the
horizon behind it. Solar position (TOOL-415) rotates the environment
with the sun. Acceptance on the seeded scene: a rough and a polished
material side by side read differently under the same sky, and turning
the sun warms both the sky and the massing consistently.

**What it must not do.** The direct sun term and its shadow map
(TOOL-412) are untouched -- the environment replaces AMBIENT only, and
AO never multiplies the direct term (TOOL-411's rule holds). No HDR
file import in v1 -- a loadable .hdr is an asset-pipeline question
(named extension), and the procedural sky needs no asset. No new
dependencies (D22). Grid and overlay stay outside lighting, as ever.
`Globals` growth moves every WGSL declaration and the
`crate-wasm/tests/shaders.rs` assertions in one change (0.7a).

**The extension it leaves room for (D12).** HDR environment import
(the asset door), and per-display-mode environments when the
`PLAN.d/1.4.md` display-modes rename lands -- both consume the same
prefiltered products, which is why the prefilter is written against an
environment *source* rather than against the procedural sky's formula.
