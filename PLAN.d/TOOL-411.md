### TOOL-411 -- Viewport look 2: SSAO pass (depth+normal reconstruction, blur, composite into the main pass) -- contact shading so massing reads as volume; the largest single visual win at site scale done 2026-08-18

Filed by glacier.20260817-194528-0c0 on 2026-08-17 via `task.sh file` (TOOL-98).
User-ordered (the "look less ass" session); tier 2 of the look chain
TOOL-409 -> TOOL-410 -> this -> TOOL-412.

**The evidence.** The lighting sum
(`crate-wasm/src/shaders/mesh.wgsl#Hemispheric ambient` and the lines below
it) is hemi + diffuse + specular with no occlusion term of any kind, so a
wall meeting a slab shows zero contact darkening -- the single biggest
"flat render" tell on architectural massing. The renderer has a depth
attachment (`crate-wasm/src/renderer.rs#fn create_depth_view`) but nothing
reads it back, there is no normal target, and the main pass renders at 4x
MSAA straight to a resolve (`crate-wasm/src/renderer.rs#aurora-main-pass`),
so an AO pass has no non-multisampled inputs today.

**What done looks like.** An ambient-occlusion factor multiplies the
*ambient/hemi* term only (never the directional sun -- AO on direct light is
physically wrong and reads muddy) for opaque solids. Implementation shape is
the claimer's within these constraints: AO computed at 1x (from a resolved
or separate depth, with normals reconstructed from depth or written by a
thin prepass), blurred (bilateral or 4-tap), composited in the mesh shader
or a composite pass. New WGSL files land beside the existing three and are
auto-covered by `crate-wasm/tests/shaders.rs` (TOOL-18 pairing; Globals
declarations must match byte-for-byte if bound). Radius/intensity are named
constants in metres (site scale: ~0.5-1.0 m radius, not screen-space
guesswork). The grid and overlay are untouched by AO (the grid is blended
reference geometry, the overlay is UI). Measured before/after frame cost on
the seeded scene goes in the finishing report; the feature is not accepted
on looks alone if it costs more than ~2 ms at 1080p on the dev box
(`wasm_api/perf.rs` counters are the measuring stick, PERF-row culture).

**What it must not do.** No kernel involvement at all (invariant 1: this is
pure `crate-wasm`). Do not reorder the existing pass structure semantics:
opaque solids first, then the blended grid depth-testing against them
(`crate-wasm/src/renderer.rs#Opaque solids first`), and the TOOL-204
clip-plane discard must also hold in
any AO prepass or clipped-away geometry will still darken its surroundings.
Do not break MSAA -- the main pass stays multisampled; AO running at 1x is
the accepted quality trade and a per-sample AO is explicitly not wanted.
No new dependencies (D22); wgpu as manifested is enough.

**The extension it leaves room for (D12).** The 1x depth/normal targets this
row creates are exactly what TOOL-412's shadow receive and any future
post-processing (outline modes, depth-of-field for presentation views) read.
Name the target-creation helper and size it with the surface so TOOL-412
reuses rather than duplicates; building any of those consumers now is out
of scope.
