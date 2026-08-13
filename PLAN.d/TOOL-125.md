### TOOL-125 — an instance-unique stamp on `Topology` (promoted from IDEA-221, ideas pass 2026-08-13) ... done 2026-08-13

**The defect, demonstrated and pinned.** `crate/src/snap.rs#ShellBoundsCache`
(PERF-7) keys on [`Topology::topology_revision`], which is a *change detector
for one instance over time* — its own doc says numbers from different instances
mean nothing to each other, and `PartialEq` deliberately ignores it. But an undo
restores a **clone** carrying the number it was taken at, so the sequence
draw / undo / draw-something-else yields two live topologies that share one
revision while disagreeing about geometry. The cache then serves the first
shell's box for the second's, and the pointer **silently misses a snap it would
otherwise make** until the next edit. This is not hypothetical:
`snap.rs`'s `a_topology_swapped_at_one_revision_is_what_a_stamp_cannot_see`
builds exactly that pair and asserts the miss. The same blind spot is documented
in `pick.rs`'s `PickBoundsCache` (TOOL-123), which keys on triangle count and
names IDEA-221 in its header.

**What done looks like.** `crate/src/kernel/topo/topology.rs` — the only file —
gains an **instance-unique stamp**: a value no two `Topology` instances ever
share, so an equality key on `(stamp, revision)` is sound where a key on
`revision` alone is not. The natural shape is a process-unique `u64` issued from
a monotonic source at construction and on `from_arenas`/decode — anything that
guarantees two instances never collide, however each was built. Keep these
properties, which are the row's point:

- **Not persisted** and **not compared by `PartialEq`** — the existing
  content-not-provenance rule stands: a decoded document must still compare
  equal to the one it was saved from, and `F3b`'s snapshot equality must not go
  dirty on load. The stamp is cache identity, not document content.
- **No behaviour change to `topology_revision`**, which keeps its exact
  semantics (mutation count, `PartialEq`-ignored, unpersisted). The stamp is
  additive beside it.
- **D12 room.** `PERF-1`'s frame key and `pick.rs`'s count key are the two
  named consumers; choose the stamp's type/scope so it can serve both rather
  than only `ShellBoundsCache` — but do not rebuild either cache here.

**Out of scope.** Do not rewire `ShellBoundsCache`, `PickBoundsCache`, or
PERF-1's frame key to consume the stamp — that is each consumer's own row
(`snap.rs` is PERF-7's, `pick.rs` is TOOL-124's). Do not persist the stamp or
touch the codec. When the stamp exists, the snap.rs test named above flips to a
hit and its module docs lose a paragraph — leave that flip to the consumer row
that makes it pass.

**Tests.** The kernel side asserts the invariant, not a shape: two topologies
built by the same construction sequence hold **different** stamps (today they
hold the same revision), and a clone/restore does not reuse its source's stamp.
Follow the repo style — assert the uniqueness property, not the issuing
mechanism.
