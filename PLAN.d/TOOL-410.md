### TOOL-410 -- Always-on contour rings on terrain: fwidth-AA iso-lines in the mesh shader (grid.wgsl technique), interval + index weight -- visible without running Contour; minted curves stay for labels/export done 2026-08-17

Filed by glacier.20260817-194528-0c0 on 2026-08-17 via `task.sh file` (TOOL-98).
User-ordered: the user expected contour rings around imported heightfields
and saw none, because contours exist only as command-minted curves.

**The evidence.** Contours today are minted by the `Contour` command
(`crate-wasm/src/wasm_api/commands.rs#The contour command`, TOOL-142
marching squares over the selected Site), and the minted curves deliberately
vanish when the Site hides or the terrain moves out from under them
(`crate/src/geometry/draw.rs#pub fn draw_curves`, TOOL-142/TOOL-272). A user
who never types `Contour` sees no ring, ever. Meanwhile the display side
already has everything an in-shader ring needs: terrain draws through a
smooth-shaded grid path (TOOL-147, `crate-wasm/src/scene.rs#pub fn upload_grid`),
the fragment stage has render-space position and the offset back to model z
(`crate-wasm/src/shaders/mesh.wgsl#render_origin: vec4<f32>`, declared
unused there today), and `crate-wasm/src/shaders/grid.wgsl#fn grid_coverage`
is the proven fwidth-AA line recipe.

**What done looks like.** Terrain-flagged objects draw anti-aliased
iso-elevation rings in the mesh shader: model-space z is
`world_position.z + render_origin.z` (the shader works in render space --
renderer.rs module header -- and the offset field is already in the bound
uniform block); coverage per fragment from distance to the nearest multiple
of the interval, `fwidth`-normalized to ~1px exactly like `grid_coverage`;
every Nth ring (default 5, matching `Document::contour_index` conventions)
drawn heavier/darker as an index contour. Defaults: ON for terrain at 1 m.
A `view.rs` setter exposes on/off + interval (the TOOL-413 toolbox wires the
control; this row owns the setter). The flag that marks an object as terrain
rides `ObjectData` (`crate/src/uniforms.rs`) -- which means every WGSL
declaration of `ObjectData` and the offset/size assertions in
`crate-wasm/tests/shaders.rs` move in the same change (0.7a's rule). Rings
cannot go stale by construction -- they are derived per-fragment from the
mesh being drawn. The minted-curve system (labels, picking, DXF export)
changes by zero lines.

**What it must not do.** Do not touch the minted-contour chain
(TOOL-142/175/262/269: curves, index weighting of curves, label picking) --
this row is display-only and the two systems coexist; the brief's title says
which one survives where (curves for labels/export). No JS involvement
(invariant 6). The interval is metres (invariant 5) and arrives at the GPU
as f32, which is sound because z is render-relative (invariant 3's whole
point); no kernel f64 is narrowed anywhere else. Do not fork a second mesh
pipeline for terrain unless profiling forces it -- a per-object flag is the
intended shape. Non-terrain solids must render byte-identically when the
flag is off; the wasm32 clippy leg and shaders.rs are the gate.

**The extension it leaves room for (D12).** Per-Site interval overrides and
a "contours on any solid" display mode: the setter takes the flag + interval
as data rather than hardcoding "terrain", so widening which objects ring is
additive. Slope/aspect tinting (a sibling terrain-display feature the
roadmap does not yet name) would ride the same ObjectData flag; nothing else
is built for it now.
