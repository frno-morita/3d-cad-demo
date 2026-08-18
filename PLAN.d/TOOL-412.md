### TOOL-412 -- Viewport look 3: directional sun shadow map, single cascade with PCF, rendered and received in render space (mesh.wgsl) -- buildings cast real shadows from the existing light_dir sun ... done 2026-08-18

Filed by glacier.20260817-194528-0c0 on 2026-08-17 via `task.sh file` (TOOL-98).
User-ordered (the "look less ass" session); tier 3, after TOOL-411. Also the
prerequisite that makes TOOL-415's solar study visible.

**The evidence.** Nothing in the repo casts a shadow. The sun exists only as
`Globals::light_dir` (`crate-wasm/src/shaders/mesh.wgsl#light_dir: vec4<f32>`,
the toward-the-light convention), consumed exactly once, at
`crate-wasm/src/shaders/mesh.wgsl#let diffuse = max(dot(n, l), 0.0)`. The
depth attachment (`crate-wasm/src/renderer.rs#fn create_depth_view`) serves
the camera pass only. Because everything the renderer submits is render-space (renderer.rs
module header; invariant 3), scene coordinates near the origin are f32-safe,
which is what makes a fitted single cascade adequate at site scale without
cascade splits.

**What done looks like.** A depth-only pass from the sun's frame into a
dedicated shadow map (2048x2048 to start, a named constant): orthographic
light frustum fitted per frame to the visible scene bounds (per-mesh bounds
already exist -- `GpuMesh` stores them; TOOL-148's culling reads them), the
light view-projection computed in f64 in `crate/src/uniforms.rs`
(`Globals::new` is pure and host-tested -- that is where the matrix math
belongs, narrowed to f32 at upload exactly like `view_proj`) and carried in
`Globals`, which means every WGSL `Globals` declaration and the
offset/size assertions in `crate-wasm/tests/shaders.rs` move in the same
change (0.7a). `mesh.wgsl` receives with 3x3 PCF and a slope-scaled bias;
acceptance on the seeded scene: no visible acne on large flat roofs, no
peter-panning gap at wall/ground contact, at the default sun. The shadow
pass draws opaque solids only.

**What it must not do.** The grid quad neither casts nor receives (it is
blended reference linework; a shadowed grid reads as a rendering bug). The
overlay never participates (unlit UI by design). The depth pass must apply
the same TOOL-204 clip-plane discard as the main pass, or a live section
would show shadows of geometry the cut removed -- ghost shadows are the
named failure. Terrain casts and receives like any solid. No kernel edits
beyond `uniforms.rs` (which is already pure-side math); no new dependencies
(D22); MSAA of the main pass is untouched (the shadow map itself is 1x
depth). Do not build cascade splitting, shadow caching, or contact-hardening
-- single fitted cascade, PCF, done.

**The extension it leaves room for (D12).** Two, both named on the board:
TOOL-415 drives `light_dir` from solar position -- so derive the sun frame
from `light_dir` alone (a pure function), and 415 changes nothing here. And
cascade count: write the fit as the k=1 case of a loop with k a constant,
so a second cascade for kilometre sites is an addition, not a rewrite.
