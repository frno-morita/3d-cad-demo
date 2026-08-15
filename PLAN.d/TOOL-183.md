### TOOL-183 -- Amortise mesh sync: BYTE-budgeted per-frame work quantum (not item-count -- a fresh adopt is 4 s, a re-stride 4 ms), heavy tessellate/upload queue with eviction so old+new copies never double-hold past the ceiling, pick-bounds rebuild inside the budget, PerfProbe numbers set the quantum … done 2026-08-15

Filed by lightpillar.20260814-132105-7ee on 2026-08-14 via `task.sh file` (TOOL-98),
from the 2026-08-14 Performance evaluation panel (the chair's Proposal 2,
re-scoped by the Renderer and Scale seats).

**The evidence.** TOOL-146's LOD trigger re-tessellates on a camera band
change; the sync path (`App::adopt_document_solids`/`sync_scene`,
crate-wasm/src/wasm_api/draw.rs:169-209) runs in the command/event flow and
the rAF closure (app.rs:494-532) has no budget guard — a band change
mid-orbit would hitch the frame by the full tessellate+upload. But the
panel's corrections to the naive fix:

- (Renderer seat) The quantum must be BYTES, not item-count: a re-stride is
  ~4 ms of kernel time at stride 8, a fresh adopt of an un-tessellated
  134-Mtri solid is 4.18 s (baseline.tsv:16) — one queue, one quantum, two
  wildly different payloads. And `mesh_upload_ms` is CPU queue-submit time,
  not GPU completion — the quantum constant must cite TOOL-176's browser
  numbers once they exist.
- (Scale seat) Rate-limiting alone makes the PEAK worse: a re-stride
  transiently holds old MeshData (still cached) + new MeshData + old GPU
  buffers + new GPU buffers simultaneously; spreading work across frames
  EXTENDS that overlap. The queue needs an eviction policy (TOOL-178's), not
  just a rate limit.
- (Kernel seat) The first pick after a re-upload pays a full
  `PickBoundsCache::sync` — O(triangles) — lazily on the pointer path
  (pick.rs:1009-1014, 757-758). A "worst frame <16 ms" criterion can be met
  while the worst HOVER is not; the pick-bounds rebuild belongs inside the
  budget (measured by TOOL-186).
- LOD pop is not mitigated by amortisation — the swap frame still swaps;
  TOOL-146's brief already defers pop mitigation to the deadband. The honest
  done-criterion is frame time, not pop.

**What done looks like.** A per-frame BYTE budget for tessellate+upload work
in the sync path: heavy solids queue, at most the budget's worth of work runs
per frame, queued solids draw their previous (stale) mesh until ready, and
eviction (TOOL-178) keeps old+new overlap under the ceiling. The
`PickBoundsCache` rebuild is charged against the same budget. `PerfProbe`'s
`mesh_upload_ms` (already measured at draw.rs:195-207) and TOOL-176's browser
numbers set the budget constant, cited in the code. Host tests (stub upload,
the TOOL-56 pattern): a queued heavy solid draws stale until its frame;
budget accounting never exceeds its byte quantum in one frame; a re-stride
overlap stays under the ceiling.

**What it must not do.**

- No item-count quantum ("one upload per frame") — refused by measurement
  above.
- Do not amortise by dropping correctness: a solid with NO prior mesh (fresh
  adopt) may draw nothing until ready, but never a wrong mesh; queued state
  is explicit ("pending"), not a silent skip.
- Do not move pop mitigation into scope — geomorphing/blends remain out
  (TOOL-146's brief), the deadband is the mitigation.
- Invariant 6 stays: the rAF loop crosses no JS boundary; the queue lives in
  the Rust frame/sync path.

**The extension it leaves room for (D12).** TOOL-149 (tiled import) makes the
queue multi-tile — the byte budget and eviction are already per-scene, so
tiling needs no new mechanism, only more queue entries. Named extension: a
priority order on the queue (camera-facing tiles first) once TOOL-148's
frustum cull exists to rank them.
