### PERF-7 — cache the per-shell snap bounds on `Topology::topology_revision` … done 2026-08-12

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

---

## What shipped, 2026-08-12 (`alpenglow.20260812-192949-663`)

**The decision item 2 asked for: the home is `Acquire`, the lifetime is the
session, and the type is `snap::ShellBoundsCache`.**

- `ShellBoundsCache` is `snap.rs`'s: it holds `Snapper::shell_bounds`' own value
  (one box per `ShellId`) plus the revision they were taken at. The *owner* is
  `command::acquire::Acquire`, which is the only value on the snap path that
  lives as long as the session — a `Snapper` is copied out per query
  (`TOOL-91`/`TOOL-94`/`PERF-6`) and a `Topology` is the kernel's model, so
  neither can hold a reader's cache with a lifetime.
- **`Snapper::snap_cached` takes it as a `&mut` argument** rather than reading a
  field, so `Snapper` stays the settings value it is and no other caller has to
  grow a field to use one. `Snapper::snap` is unchanged and uncached; the two
  answer identically and differ only in what they walk.
- **It sits behind a `RefCell` inside `Acquire`.** `Acquire::point`/`snap` are
  called through `&self` from `crate-wasm/src/wasm_api/pointer.rs` — a file this
  row does not own — so making the query `&mut` would have spread the row across
  the boundary. The borrow is taken and dropped inside one call. `Acquire` loses
  `Copy` (nothing required it), keeps `Debug`, and gets a hand-written
  `PartialEq` (settings only) and `Clone` (settings, empty memo): the memo is
  provenance, and two `Acquire`s armed the same way are equal whatever either has
  bounded.
- **Entry key is `(ShellId, End armed)`, dropped wholesale when the revision
  moves in *either* direction.** The arming is part of the key because it is part
  of the box: `End` generates from vertex points, which are unioned in only when
  it is armed, so a snap-bar toggle must not cull against a box taken without
  them.

**Measured** (item 4; same harness shape as the table above — outside the repo,
`opt-level = "s"`, `lto = true`, medians of 7 interleaved runs, N unit boxes on a
4 m grid, `SnapKindSet::DEFAULT`, one `snap` per move):

| solids | uncached (`snap`) | cold cache (first move after an edit) | warm cache | warm speedup |
| --- | --- | --- | --- | --- |
| 200 | 177.4 µs | 187.1 µs | **7.3 µs** | 24.3x |
| 1 000 | 967.4 µs | 1 055.0 µs | **38.0 µs** | 25.5x |

The cold column is the honest cost of the fill: +5 % at 200 solids, +9 % at
1 000, paid once per edit and repaid by the first move after it. The warm column
is still linear in shells (~38 ns each: a `BTreeMap` lookup and a ray/box test),
which is the level the spatial index above would attack next — the invalidation
rule it would use is the one this cache uses.

**Invalidation** (item 3) is `snap.rs`'s
`an_edit_drops_the_box_the_pointer_was_culling_against`: a shell bounded 30 m off
the aim, then a restored snapshot in which the *same* `ShellId` sits under the
pointer. It goes red when the stamp is ignored (verified by disabling the
comparison in `ShellBoundsCache::sync`). The edit had to be a whole restored
snapshot rather than a vertex move, and that is a fact about the kernel worth
recording: `Topology`'s arenas are add-and-remove only and ids are generational,
so **within one instance a live shell's box can never change** — the stamp is
what covers instance *replacement*, which is what `History::undo` does.

**The hole that leaves**, stated in the module docs and pinned by
`a_topology_swapped_at_one_revision_is_what_a_stamp_cannot_see`: two topologies
can carry the same revision and disagree (draw / undo / draw-something-else), and
the cache then serves the first one's box for the second one's shell. The
consequence is bounded — the cache decides *whether to walk*, never what a walk
produces, so every candidate still comes from live geometry and the residue is a
snap that can be missed, never a point in the wrong place — and any query at an
intervening revision clears it. Closing it wants an instance-unique stamp on
`Topology` (`0.4*`'s file, and the same hole `PERF-1`'s frame key carries with a
heavier consequence); filed as `IDEA-221`.
