### TOOL-197 -- Contour/stride independence contract test: contour_heightfield output must be bit-identical whether the Site's DisplayStride is 1 or 64 -- today 'contours read the sample grid, never the display mesh' is a module comment; make it an asserted contract so TOOL-146's re-tessellation can never feed back into contour extraction (a contour that changes shape as the camera moves is the failure mode). 2026-08-14 math committee (heightfield + comp-geom seats) ... done 2026-08-15

Filed by parhelion.20260814-175830-542 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `crate/src/kernel/ops/contour.rs`'s module header stated
"the display stride (TOOL-145) is deliberately not read here -- contours are
not a LOD knob" as prose. Nothing asserted it: the only shared, camera-mutated
state that could carry the feedback is the `TessCache`
(`crate/src/kernel/tess.rs`), which `TOOL-146`'s stride rule re-meshes per
camera move, and a consumer that read the strided mesh instead of the grid
would produce a contour that changes shape as the camera moves.

**What done looks like.** A test in `contour.rs`'s test module --
`the_display_stride_cannot_reach_a_contour` -- builds the cone grid of the
existing closed-hill fixture (9x9, real relief, several closed rings so the
equality is not vacuous), extracts its contours once, then warms a shared
`TessCache` at stride 1 and stride 64 through `mesh_with_stride` (the real
mutation `TOOL-146` performs) and re-extracts after each, asserting the full
`Vec<ContourChain>` is bit-identical. The module header now names the test,
so the comment and the assertion point at each other.

**What it must not do.** No production-code change: the signature already
takes the `Heightfield`, which is the contract -- the test pins the
consequence, it does not add machinery. The tess fixture is a minimal
single-face solid built in the test module (`tess.rs`'s own fixture is
private there); the test never reads the mesh, only the cache mutation.

**The extension it leaves room for (D12).** None applicable -- a contract
test admits no extension; the simpler design wins.
