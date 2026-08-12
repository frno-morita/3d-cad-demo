### PERF-7 — cache the per-shell snap bounds on `Topology::topology_revision`

Filed 2026-08-12 by `kiruna.20260812-164923-e2a` from `PERF-6`'s own
measurements. `PERF-3` named this extension and deliberately did not build it
("it needs a home for the map and an owner for its lifetime, which is a second
row with those files in it"); this is that row, and the numbers below are why it
is now the *only* remaining item on this path.

**Evidence** (native, shipped profile — `opt-level = "s"`, `lto = true` — a
scratch harness outside the repo path-depending on `aurora-kernel`; medians of
7 interleaved runs, N unit boxes on a 4 m grid, one `Snapper::snap` per move
with `SnapKindSet::DEFAULT`):

| solids | `Snapper::snap` per pointer move | the candidate loop in it |
| --- | --- | --- |
| 200 | 200.4 µs | ~2 µs |
| 1 000 | 1 141.8 µs | ~10 µs |

`PERF-6` took `Snapper::best` from 49.5 ns to **8.4 ns per candidate**, of which
~4.7 ns is `pick::ray_point_distance`. There is nothing material left in the
ranking: what remains is `crate/src/snap.rs#fn push_shell` walking **every shell
in the document on every pointer move**, because the broad phase's cull needs a
bounding box and the box needs the walk (`TOOL-91`'s brief states this; `PERF-3`
measured the walk at ~87 % and removed only its *duplicated* half).

The walk is `Topology::shell_edges` — an `edge_adjacency` build,
`BTreeMap<EdgeId, Vec<FaceUse>>` with one heap allocation per edge — plus the
vertex set derived from it. Nothing about it changes between pointer moves
unless the model does, and `PERF-1` already added the stamp that says so:
`Topology::topology_revision`.

**What done looks like.**

1. A shell's snap bounds (the box `push_shell` computes, and whatever else the
   cull needs) are computed once per shell per *topology revision*, not once per
   pointer move. A move over an unedited document does no `shell_edges` call for
   a shell already in the cache.
2. **The cache has a named home and a named lifetime.** `Snapper` is not it — it
   is a value read from `Acquire` per query and holds no document (`TOOL-91`,
   `PERF-3`). `crate/src/command/acquire.rs` is the one caller of
   `Snapper::snap` and is where a per-session map can live; deciding that is
   part of this row, and the decision goes in this brief.
3. **Invalidation is proven by a test, not by inspection**: an edit that changes
   the topology (add/remove/move a vertex) must change what the next `snap`
   returns, and the test must fail if the stamp is ignored. A stale snap box is
   a snap that silently points at where geometry *used* to be.
4. A measurement in the same shape as the table above, at 200 and 1 000 solids,
   for a first move (cold cache) and a subsequent move (warm).
5. `pnpm test:core` and `pnpm lint:core` green.

**What it must not do.** Do not cache anything on `OrbitCamera` or on `Snapper`
— both are `Clone`/`Copy`-ish values with no invalidation point (recorded three
times now: `TOOL-91`, `TOOL-94`, `PERF-6`). Do not make `Topology` hold the
cache: it is the kernel's own model and belongs to `0.4*`; a cache keyed on its
revision is a *reader's* cache. Do not touch `crate/src/camera.rs` — after
`PERF-6` the screen scale is at its measured floor. Stay f64 (invariant 2) and
keep the kernel pure (invariant 1).

**Room left (D12).** The persistent index (grid or BVH) over document curves
that `crate/src/snap.rs`'s module docs already name — the `Capture::admits`
predicate is written to be asked by *any* caller, so an index replaces the
linear scan without changing the predicate. Write the cache so its
invalidation rule (the revision stamp) is the same one an index would use.
