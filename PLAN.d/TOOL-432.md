### TOOL-432 -- Materials v1: per-element Material (flat PBR params) beside color_override, doc codec round-trip, palette UI, glTF carry-through -- glass/OIT, textures/UVs and IFC materials are named extensions

Filed by prism.20260818-052040-9e4 on 2026-08-18 via `task.sh file` (TOOL-98).
User-ordered (D101 / TOOL-429's programme), explicitly LATER-tier: the
deps run through TOOL-294/414/428/430 because element.rs, doc.rs,
draw.rs and objects.rs are all mid-rewrite under the explode/BIM
programme, and materials must land on the settled shapes.

**The evidence.** Every solid on screen is the same grey:
`crate/src/geometry/draw.rs#pub const DEFAULT_COLOR`. The per-element
plumbing half-exists -- `crate/src/geometry/draw.rs#Element::color_override`
documents that an element's override reaches the GPU -- but nothing
user-facing sets it, there is no roughness/metalness anywhere, and the
glTF writer (`crate/src/persist/export/gltf.rs`) emits geometry with no
material at all. That last one is the silent break in the programme's
compose-here-render-elsewhere story (D101): an exported model arrives in
Blender/Twinmotion as unmaterialed mesh, so every downstream render
restarts the dressing work from zero.

**What done looks like.** A `Material` value type -- base colour +
roughness + metallic, flat, no textures -- carried per element beside
`color_override` (the override keeps its meaning; material is what the
element IS, the override what the user momentarily forces); DOC-codec
round-trip in `crate/src/persist/doc.rs` as an additive field (an old
file reads as all-default, an old reader skips it -- the chunk
versioning already supports exactly this); the mesh path consumes it
(per-object data grows only with every WGSL declaration and the
`crate-wasm/tests/shaders.rs` assertions moved in the same change,
0.7a's rule); a palette UI (swatches in the components dir + state
wiring) assigns it to the selection; and the glTF writer emits
`pbrMetallicRoughness` so the export story closes. Acceptance: assign,
save, reload, export -- the colour survives all four, and the seeded
scene's palette (TOOL-414) rides the same type.

**What it must not do.** No textures and no UVs -- the tessellator emits
positions and normals only, and growing the vertex format is its own
programme (named extension). No transparency/glass -- alpha below 1.0
needs sorted blending or OIT, a pass-structure change that belongs to a
row that owns the renderer (named extension; refuse alpha in v1 rather
than render it wrong). No IFC material emission (extension -- IFC
surface styles are a schema question, not a colour). Do not repurpose
`color_override` as the material store -- two meanings in one field is
the bug the split exists to prevent.

**The extension it leaves room for (D12).** Named: glass/OIT as its own
renderer row; the UV/texture pipeline; IFC surface styles on the
existing writer; and the display-modes rename (`PLAN.d/1.4.md`) whose
per-mode parameters would consume Material rather than bypass it.
