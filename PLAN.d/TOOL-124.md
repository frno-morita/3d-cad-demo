### TOOL-124 — wire `raycast_cached` into `Scene::raycast` ... done 2026-08-13

**The evidence.** TOOL-123 (2026-08-13) shipped the per-triangle broad phase in
`crate/src/pick.rs` — `PickBoundsCache`, one flat `Vec<Option<Aabb>>` of
per-triangle boxes per mesh, and `raycast_cached`, the cache-taking twin of
`raycast` — but the scene still calls plain `raycast`
(`crate-wasm/src/scene.rs#fn raycast`, one expression over `draw_order`). So
the shipped app pays O(scene triangles) per click and per gumball hover
exactly as before; only the kernel half exists, and the brief's "hover pick
is O(shells)" is not felt until this row lands.

**What done looks like.** `ObjectStore` (or `Scene`) holds one
`PickBoundsCache` per live `MeshId`; `insert_mesh` — the only place a mesh is
created or replaced — resets that mesh's cache, which is the whole
invalidation story (a `PickMesh` is immutable once built; TOOL-123's cache
already re-syncs on triangle count as a second line). `Scene::raycast` maps
the draw walk to `raycast_cached` with each object's mesh's cache. The
`pick.rs` test `store_raycast_cached` (added in TOOL-123) is the shape of the
adapter; extend the host-side coverage to assert the *scene* path culls —
`triangle_tests_taken` before/after a cast over a stubbed `ObjectStore`
whose ray misses every mesh. Selection behaviour identical from every seat:
answers are bit-identical by TOOL-123's construction, so no app-side change
should be observable at all.

**What it must not do.**

- Do not change `pick.rs`'s public surface again — the cache API landed with
  TOOL-123 and `raycast` stays for callers without a cache.
- Do not hold caches in `PickMesh` itself — it is `PartialEq`-compared and
  cloned into the GPU upload path; TOOL-123's type docs say why the owner is
  the store.
- Do not add a per-object cache keyed on `ObjectId`: two objects sharing one
  mesh share one cache (placements never reach the boxes — they are
  mesh-local; see `placed_hit_within_cached`'s doc).
- `pointer.rs` needs no signature change of its own beyond what
  `Scene::raycast` already gives it; if the adapter can keep
  `Scene::raycast(&self)` by interior mutability (`RefCell` per cache, the
  `Acquire` precedent from PERF-7) prefer that over touching the pointer
  file's call shape.

**The extension it leaves room for (D12).** Curved tessellation (Phase 6,
`Surface::Cylinder`) multiplies triangle counts — with this row wired, that
arrival changes only how full the caches get, not the pick path's shape. A
later per-mesh index (grid/BVH) slots behind the same `sync` contract, as
TOOL-123's header records.

Ordered after **F7b** by dep: F7b owns `pointer.rs` first (the SnapBar
eastings/northings readout), so this row's adapter change lands on the file
after that one, not across it.
