### TOOL-428 -- Off-origin terrain placement: lift TOOL-369's refusal once the kernel holds nonzero-origin heightfields, so georef and tiled DEM imports land at their surveyed offsets

Filed by tromso.20260817-203731-24a on 2026-08-17 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** TOOL-369 (D100) gated the terrain import on the
origin-zero topology convention: `crate-wasm/src/wasm_api/objects.rs#fn
import_terrain_core` step 3b refuses, before building, any tile whose
south-west corner sits more than `join` off the import's shared anchor, and
`build_tile_solid` re-anchors every grid to its own corner. The refusal
messages say "not supported yet" — this row is that yet. The user-visible
cost today: a georeferenced document can import terrain only with its base
point at the tile's SW corner, and a tiled import cannot lay tiles side by
side at all (both refuse with the fix named). The kernel walls were measured
in TOOL-369's probe and are owned by TOOL-426 (projection frame mix) and
TOOL-427 (transform pcurves + tool re-validate); the terrain builder's own
raw-ring convention (`ops/terrain.rs` vertices at ring coords, pcurves from
vertex `(x, y)`) is a third wall whose fix belongs where those rows land it.

**What done looks like.** With the kernel holding nonzero-origin
heightfields (TOOL-426/427 landed, plus whatever `ops/terrain.rs` follow-up
they name): the step-3b refusal and its two messages are DELETED, placement
is carried per D100's recorded shape — build at zero, then
`transform_solid` by the tile's offset (the D12 note in
`import_terrain_core`'s header), or native nonzero-origin build if the
kernel goes that far — and a georeferenced import lands at
`tile SW − base point` while a tiled import lays tiles at their surveyed
offsets. The re-anchor stays for the sub-`join` band (it is a no-op there
either way). Verified in the browser on a georeferenced fixture with a
nonzero map origin; the kernel-side round trip (build at zero + translate +
validate clean) is TOOL-426/427's test surface, cited rather than
re-proved here.

**What it must not do.** Do not lift the refusal before the kernel rows land
(TOOL-369 measured exactly what ships otherwise: `UndeterminedProjection` on
every heightfield edge, or `LoopOffSurface` at the offset's own length). Do
not recentre a georeferenced import past `join` silently — TOOL-140's rule
stands; placement must be real, not a snap-to-origin. Keep the CRS-refusal
precedence (step 3 before 3b).

**The extension it leaves room for (D12).** None beyond what it delivers —
this row IS D100's named extension; when it lands, the decision's refusal
clause retires and the convention paragraph in `import_terrain_core`'s
header is rewritten to describe carried placement.
