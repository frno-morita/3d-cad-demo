### TOOL-231 -- Smooth-shade a heightfield face's boundary-clipped cells: TOOL-147's GridMesh smooths the kept interior but the face's clipped cells (TOOL-129's exact per-cell cut corners) shade flat in the pick/exact MeshData, and the object no longer draws that flat mesh -- emit the clipped cells' normals smooth (grid central differences at cut corners) so the terrain's edge reads continuous with its interior

Filed by vesta.20260814-212632-ea8 on 2026-08-14 via `task.sh file` (TOOL-98),
as the follow-up TOOL-147's own brief deferred.

**The evidence.** TOOL-147 (this session) made a heightfield solid's *object*
draw a smooth-shaded `GridMesh` (one vertex per kept sample, central-difference
normals) instead of the flat-shaded `MeshData`. But `MeshData` is flat-shaded
by construction (`crate/src/geometry/mod.rs#pub struct MeshData` — "vertices
are not shared between faces with differing normals"), and `tess.rs`'s
heightfield walk emits *every* vertex of the face — interior whole cells AND
boundary-clipped cells — into that one flat mesh
(`crate/src/kernel/tess.rs#fn append_heightfield_face`). The `GridMesh` covers
the kept grid samples (the interior); the boundary clip's cut corners
(`TOOL-129`) are the exact per-cell geometry the grid deliberately does not
share. So the terrain's *edge* — where the boundary clip cuts cells — reads
flat-shaded against a smooth interior, a visible shading discontinuity along
the face's perimeter. The exact mesh the pick and export read is unaffected
(flat is correct there); this is a *display* shading gap at the boundary only.

**What done looks like.** The boundary-clipped cells of a heightfield face are
drawn with smooth normals (the grid's central-difference normal evaluated at
each cut corner), so a clipped terrain edge shades continuously with the
smooth interior the `GridMesh` draws. Concretely: the display path emits the
clipped cells with smooth normals rather than the flat per-face normal — either
by extending the `GridMesh` representation to carry the clipped cells' cut
corners as additional smooth-shaded vertices (not shared across cells, per
TOOL-129), or by a second smooth-shaded producer beside it. A host test
asserts the cut-corner normals match central differences and the winding
matches the face's sign; the flat per-face normal no longer appears on a
clipped cell's drawn vertices.

**What it must not do.**

- Do NOT share clipped corners across strided cells — TOOL-129's whole point
  is that the cut corners are exact per-cell, and two cells cannot agree on
  which dropped samples a corner interpolates between. Smooth normals at the
  corners, yes; welded corner vertices, no.
- Do NOT change the pick's or the exact volume's mesh — those read the flat
  `MeshData`, which is correct for them. This is display-shading only.
- Do NOT weaken `MeshData`'s flat contract for solids (boxes keep exact face
  normals) — the same rule TOOL-147 kept.
- Invariant 1: pure kernel/geometry only; no GPU types. The change is in how
  `tess.rs` / the geometry layer emits the clipped cells' normals, not in the
  upload path (TOOL-147 already owns drawing the result).

**The extension it leaves room for (D12).** TOOL-180 (heightfield wireframe
producer over the grid) walks the same kept-sample grid; a clipped-cell smooth
representation here is the vertex data its perimeter outline reads, so the two
share the grid walk rather than re-deriving it. Named explicitly: this row is
depped behind TOOL-197 (the terrain-display chain tip) precisely so the
wireframe/pick display path has settled before the boundary shading is built
on it.
