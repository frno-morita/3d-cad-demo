### TOOL-359 -- Heightfield wireframe: walk the drawn GridMesh + boundary appendix instead of decoding cut corners off the flat MeshData the object no longer shows (geometry/mod.rs#heightfield_wireframe_edges) -- the overlay's cut-corner half reads a mesh invisible since TOOL-231 (IDEA-268)

Filed by aurora.20260816-183751-a33 on 2026-08-16 via `task.sh file` (TOOL-98),
promoting IDEA-268 in the 2026-08-16 ideas pass.

**The evidence.** `crate/src/geometry/mod.rs#fn heightfield_wireframe_edges`
(TOOL-180) decodes boundary-cut corners off the flat `MeshData` it is handed.
Since TOOL-231 the display path draws the `GridMesh` plus its `boundary`
appendix (`GridMesh::boundary`, the piece fans), so the overlay's cut-corner
half is decoded from a mesh the object does not show. It reads correctly
today only because `sync_objects` keeps the flat key warm for the exact
volume (the wireframe fetch in `crate/src/geometry/draw.rs#fn outline` is by the entry's
display key, TOOL-181). A wireframe reading the appendix's own fan would
outline what is drawn — and would stop depending on the flat key staying
warm, which is a sync invariant nothing else needs.

**What done looks like.** The heightfield wireframe's boundary portion is
produced from the `GridMesh`'s boundary appendix (or the grid itself), so
every segment the overlay draws belongs to geometry the display path draws.
The producers' own tests (`geometry/mod.rs` wire tests at 2159/2274/2301)
are re-pointed or extended; an outline over a boundary-clipped terrain mesh
shows the same silhouette as the shaded view.

**What it must not do.** Do not change the display mesh, the appendix
layout, or `GridMesh::indices` (TOOL-231's invariants). Do not regress the
O(perimeter) walk into `MeshData::edges()`'s HashMap (TOOL-180's reason:
~10 GB transient on an exact terrain mesh). `crate/src/geometry/mod.rs` is
shared with TOOL-320 (wave 3, blocked behind TOOL-314) — dep recorded; if
TOOL-320 is in flight when this is claimed, land behind it.

**The extension it leaves room for (D12).** Reading the drawn mesh is the
precondition for dropping the flat-key sync invariant later; this row does
not drop it.
