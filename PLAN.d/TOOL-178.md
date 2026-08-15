### TOOL-178 -- TessCache byte accounting + eviction: the (SolidId, DisplayStride) key accumulates one mesh per revisited stride band (tess.rs:781); add content-byte introspection and a stated LRU/budget policy so hysteresis cannot accumulate past the WASM heap ... done 2026-08-15

Filed by lightpillar.20260814-132105-7ee on 2026-08-14 via `task.sh file` (TOOL-98),
from the 2026-08-14 Performance evaluation panel (Scale seat).

**The evidence.** `TessCache` is keyed `(SolidId, DisplayStride)`
(crate/src/kernel/tess.rs:781). TOOL-146's hysteresis orbit revisits camera
distance bands, and each band change inserts another stride's mesh under a new
key — entries accumulate until `invalidate` fires. The Scale seat's corrected
accounting (heightfield meshes share vertices via the slot table
tess.rs:1365-1383, so V = kept_i × kept_j, not 3T/2): the 8192² Stockholm tile
is 4.03 GB MeshData at exact stride, 63 MB at stride 8, 15.8 MB at 16 — so "3
copies per object" is a MINIMUM, and one orbit can hold several bands at once.
wasm32's 4 GB address space (practically ~2–3.5 GB per tab) is the hard bound;
the MeshData copy trips it FIRST, before GPU buffers or the PickMesh.

**What done looks like.** TessCache exposes content-byte introspection (Σ
36·V + 12·T per entry — `Vertex` is 36 B, crate/src/geometry/mod.rs:28-32) and
enforces a STATED eviction policy (LRU or equivalent) against a named byte
budget, so a hysteresis orbit cannot accumulate the scene past the WASM heap.
A host test drives the cache across band revisits and asserts the byte total
stays under the budget and the evicted entry is the coldest. The budget
constant cites TOOL-176's measured numbers, not a guess (TOOL-145's rule: the
gain is printed, not asserted from hope).

**What it must not do.**

- The policy is stated and tested, not heuristic — no unbounded growth with a
  comment. The budget number itself is allowed to be revised when TOOL-176's
  probes land; the POLICY is this row's deliverable.
- Do not break the `(SolidId, DisplayStride)` key contract TOOL-145/146 rely
  on — eviction removes COLD entries; it does not merge strides or share
  meshes across keys.
- Do not police the GPU-side byte wall here (browser GPU-process buffer caps
  are a second, independent wall the WASM number never sees) — name it in the
  brief/tests as out of scope; WASM-side accounting only.
- Invariant 1: the accounting lives in the pure kernel (`crate/`); no wgpu
  types. `crate-wasm/src/scene.rs` is listed only for the upload-path call
  sites that must respect an eviction (a dropped entry re-tessellates on next
  request rather than dangling).

**The extension it leaves room for (D12).** TOOL-149 (tiled import) multiplies
tiles — per-tile budgets are what make a 1000-tile document a sum of bounded
pieces instead of one 11 GB object; the byte-accounting seam this row adds is
where a per-document or per-tile budget later hangs. GPU-side accounting is
the named follow-up once TOOL-176's browser probes can see it.

**2026-08-15 panel addendum (Scale & memory + Kernel seats).** Three
corrections to the accounting and policy, both challenging "as-scoped":

1. **Per-entry bytes are higher than the formula above.** The 36·V + 12·T
   MeshData figure is pre-TOOL-147 accounting: the strided display path
   today *also* mints a GridMesh (36 B/vert, uncached, GC'd per re-mesh — a
   churn cost) and retains a PickMesh (24·V + 12·T) the WASM heap holds.
   Against the probe-pinned 544 MB stride-8 live set, the honest per-entry
   figure is ≈ 36V+12T + 24V+12T ≈ **168 MB**, not 63 MB — the accumulation
   wall arrives ~2.7× sooner than the brief prices it. The introspection
   this row adds must count all three, not MeshData alone.
2. **The budget is scene-wide, not per-solid.** Hysteresis × TOOL-149's N
   tiles is the multiplicative case; per-solid budgets do not sum. State a
   document-level byte budget.
3. **Never evict `DisplayStride::EXACT` under memory pressure mid-edit** —
   volumes and exports read the exact mesh (Kernel seat). LRU over the
   display strides; the exact entry is pinned per solid.
