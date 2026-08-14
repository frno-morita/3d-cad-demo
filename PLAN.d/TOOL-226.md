### TOOL-226 -- Grid-indexed pick for heightfield shells: walk cells over the sample grid (DDA in plan, bilinear patch test per crossed cell) instead of a triangle soup -- the structural answer TOOL-208's cache budget is the bandage for. A grid already knows the cell under an (x,y); the 48 B/triangle PickBoundsCache (6.4 GB at 8192^2) and the f64 PickMesh copy (8.1 GB) both disappear for Surface::Heightfield at terrain scale. Bit-stable by construction: tests the same patches TOOL-185's contract declares (eval panel 2026-08-14, usability terrain seat b)

Filed by aurora.20260814-211647-f69 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** TOOL-208 (already filed) budgets PickBoundsCache with an uncached fallback -- the bandage. The structural answer: a grid already knows the cell under an (x,y), so a heightfield pick that resolves the ray's plan position and walks crossed cells (DDA over the sample grid, bilinear patch test per cell) is O(cells crossed) and needs neither the f64 PickMesh triangle soup (8.1 GB at 8192^2) nor the 48 B/triangle cache (6.4 GB). PickMesh today is a triangle soup built from the display mesh (scene.rs:112-153); TOOL-182 makes the display mesh the strided one, so the triangle route shrinks with LOD but never below the soup's floor. Bit-stable by construction: tests the same bilinear patches TOOL-185's contract declares (a click lands on the patch between kept samples).

**What done looks like.** For Surface::Heightfield shells, pick resolves via grid-cell walk (exact against the same patches); PickMesh/PickBoundsCache are not built for heightfields at all; pick results are bit-identical to the triangle walk on a pinned fixture at multiple strides. The non-heightfield path is untouched.

**What it must not do.** Honours TOOL-185's strided-pick contract (the patch-between-samples bound is declared, not hidden). Does not change snap -- SnapKind::Surface already refines exactly via subs() and never trusts the display mesh (snap.rs:529,1215). Does not remove PickMesh for non-heightfield solids.

**The extension it leaves room for (D12).** The cell-walk is also the seam for terrain LOS/visibility queries and for TOOL-208's fallback becoming the heightfield default rather than the overflow path.
