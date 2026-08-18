### TOOL-514 -- Cache the per-stride heightfield error bound against the grid so choose_stride is O(strides) not O(n^2 x strides): TOOL-334 measured choose_stride at ~1.0 s PER FRAME on a 3072^2 tile (the error walk re-reads every sample per candidate stride, every frame, per heightfield solid) -- memoise the bound per (grid, stride) keyed on the grid's revision, so a moving-camera frame pays one multiply per stride instead of a full re-walk

Filed by fimbulvet.20260818-134054-45b on 2026-08-18 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `choose_stride` (crate/src/geometry/draw.rs:683) loops strides
2..=cap and calls `heightfield_stride_error_bound` (crate/src/kernel/tess.rs:592)
per candidate; that bound walks every skipped sample of every strided cell —
O(n²) per stride, so a single `choose_stride` at 3072² is ~134M sample visits ×
up to 32 strides. TOOL-334's `stride/orbit-choice` row measured it at
**996,992,377 ns (~1.0 s) for ONE call** on a 3072² tile, and
`sync_stride_meshes` calls it once per heightfield solid **per frame** the
camera moves — the dominant per-frame cost of the whole terrain LOD, larger
than the rebuild it gates (TOOL-334's churn frames are the same order). The
bound depends only on (grid, stride) — never on the camera — so it is a pure
memoise candidate.

**What done looks like.** The per-(grid, stride) error bound is computed once
per grid revision and reused: `choose_stride` (and the `sync_stride_meshes`
band compare, which re-prices the drawn stride's bound per frame) reads a
cached value keyed on the grid's identity/revision, so a moving-camera frame
pays O(strides) multiplies instead of O(n² × strides) walks. TOOL-334's
`stride/orbit-choice` row is re-measured and drops by ~an order of magnitude or
better; the `stride/orbit-settle`/`-churn` rows drop correspondingly. The
cache invalidates on grid mutation (the document/topology revision stamps
PERF-1/PERF-2 already mint).

**What it must not do.** No new dependencies; the memo lives in the pure
kernel/geometry layer (invariant 1 — no wgpu/wasm-bindgen). It must NOT change
the bound's VALUE (TOOL-192 pins it as EXACT) or the stride choice itself —
same numbers, computed once. f64 stays in the kernel (invariant 2). Do not key
the cache on the camera (the bound is camera-independent; that would be a
second, wrong key). Deps TOOL-422/TOOL-432 (both own draw.rs) and TOOL-183 (the
amortise machinery this feeds) order the edit.

**The extension it leaves room for (D12).** TOOL-149's tiled import: once
terrain is N tiles, the per-grid memo is exactly the per-TILE cache the tiled
path wants (one bound set per tile, invalidated per tile edit) — keying on the
grid (not the document) leaves room for it without a breaking change.
