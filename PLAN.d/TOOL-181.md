### TOOL-181 -- Selection/wireframe must not fetch the EXACT cache key: Frame::outline calls meshes.mesh() (draw.rs:634) for anything outlined, building the exact 4 GB mesh of a terrain solid on selection even with strided display -- route outline through the frame's display stride

Filed by lightpillar.20260814-132105-7ee on 2026-08-14 via `task.sh file` (TOOL-98),
from the 2026-08-14 Performance evaluation panel (Scale seat; precondition for
TOOL-182 — "the display-side fix is defeated by its own overlay").

**The evidence.** `Frame::outline` (crate/src/geometry/draw.rs:594-651) fetches
the mesh for anything outlined via `self.meshes.mesh(...)` — the EXACT
`(SolidId, EXACT)` cache key (draw.rs:634). Selecting a terrain solid, or
turning wireframe mode on with one selected, builds the full exact mesh
(4.03 GB at the 8192² Stockholm fixture, per the Scale seat's vertex-sharing
correction) EVEN IF TOOL-146/TOOL-182 have the display on a strided mesh.
Every stride-aware saving on the display path leaks away the first time the
user clicks the ground — and selection is the single most frequent architect
interaction.

**What done looks like.** The outline/selection producers fetch the mesh at
the SAME stride the frame is actually drawing (the display key the
`sync_objects` path selected), not the exact key — for solids whose display
mesh is strided. Selecting a strided terrain solid builds no exact mesh;
a host test (stub-mesh store, the TOOL-56 pattern) asserts the cache key
requested for an outlined strided solid is its display key. Selection
appearance parity: the outline draws over the displayed geometry (which is
what the user sees), not over the invisible exact surface.

**What it must not do.**

- Do not change what the outline LOOKS like beyond following the displayed
  stride — same colours, same weights; this is a cache-key fix, not a
  restyle.
- Do not route NON-terrain outlines through stride logic they do not have —
  solids with no stride story keep the exact key (which for them IS the
  display key). The row adds a stride-following fetch where a stride exists.
- The heightfield-aware wireframe PRODUCER is TOOL-180's; this row owns the
  KEY the outline path asks for. Keep the two separable: 181 = which mesh,
  180 = how its edges are emitted.
- Ownership: `crate/src/geometry/draw.rs` (+ `tess.rs` for any key-plumbing
  the cache needs). Do not touch the wasm upload path (TOOL-182's).

**The extension it leaves room for (D12).** TOOL-182 (stride-aware pick and
display) is the consumer that makes this load-bearing; TOOL-175 (contour
labels) is why this row sits behind it in the dep chain (shared draw.rs).
Named extension: when TOOL-149 tiles terrain, the outline fetch must follow
per-tile display strides — the seam here (outline asks the frame for the
solid's current display key) already carries per-solid stride, so tiling
needs no new mechanism.
