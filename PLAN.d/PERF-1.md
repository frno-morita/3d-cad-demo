### PERF-1 — a revision stamp, so an idle frame stops paying O(model) (filed from the 2026-08-09 general evaluation pass) … done 2026-08-11

**Evidence.** Three per-frame costs run whether or not anything changed, and
two of them name their own mitigation in writing:
`crate-wasm/src/wasm_api/draw.rs#fn rebuild_overlay` rebuilds every overlay line each
frame and says "if that ever shows up in a profile, the answer is a revision
stamp on `Topology`"; the `TessCache` header in `crate/src/kernel/tess.rs`
records the same missing stamp; and `crate-wasm/src/renderer.rs` rewrites every
object's uniform block and issues one draw call per object per frame. At
today's tens of objects this is unmeasurable; at the roadmap's thousands of
objects the wireframe toggle alone is an O(triangles) CPU pass at 60 Hz. The
consequence of leaving it: the first big imported model is the profiler
session, under user-contact pressure.

**What done looks like.** `Topology` (in
`crate/src/kernel/topo/topology.rs`) carries a monotonically bumped revision;
`crate/src/kernel/tess.rs#pub fn invalidate`'s callers can then be driven by
it, the overlay rebuild skips when no producer's input changed (stamp, camera,
selection, hover, preview all unchanged), and the per-object uniform writes
skip for placements that did not move. **Measured before and after with a
~2k-object scene**, numbers in the session entry — a skip that saves nothing
measurable is complexity with no buyer, and the row's own evidence names the
scale at which it must pay.

**Must not.** No caching of overlay *lines* (the rebuild-from-scratch
composition rule in `rebuild_overlay`'s doc stands — the stamp decides
*whether* to rebuild, never *what*); no second copy of geometry; no stamp
consulted from JS (invariant 6 — the frame loop stays in Rust); the stamp is
not persisted (a save carries geometry, not cache state).

**D12 room.** A `Document` revision stamp for `adopt_document_solids` is the
same shape one level up; leave the field name room (`topology_revision`, not
`revision`) so the pair can coexist.

**Dep audit 2026-08-11 (`TOOL-68`).** `TOOL-56` **kept** — a genuine double
overlap: both rows own `crate/src/geometry`, and this row's
`crate-wasm/src/wasm_api/draw.rs` sits inside the directory `TOOL-56` owns whole.
It is also the extension `TOOL-56`'s own D12 note names. What changed: `1.10`
no longer waits on this row (its edge here was contention ordering, and its
brief said so) — it depends on `TOOL-56` directly now.

**Landed 2026-08-11 (`sprite.20260811-172013-b8c`).** Two stamps, not one:
`Topology::topology_revision` covers every line derived from geometry, and
`ObjectStore::object_revision` covers placements, colour, visibility and which
objects exist — the second was needed because the overlay reads placements the
topology knows nothing about, and it is what also lets `renderer.rs` skip the
per-object uniform writes. `crate/src/geometry/overlay.rs` holds the pure half
(`FrameCache`, `OverlayKey`, `UniformKey`, `Digest`), so the decision logic is
host-tested and the wasm-gated files hold only the comparison. **Measured at
2 000 objects / 50 curves** (`cargo test --release --lib -- --ignored
--nocapture what_an_idle_frame_costs`, kept in `geometry/draw.rs`): the
producers cost **4.68 ms** per frame (96 900 overlay vertices), the key that
now replaces them **10.7 µs** — and **30 ns** with no drawn curves, which is the
stamps-only floor. The 10.7 µs is entirely `digest_curves`, the one producer
input with no stamp behind it; a `Document` revision stamp (the D12 note above)
takes it to the floor, and is filed as `PERF-2`.

