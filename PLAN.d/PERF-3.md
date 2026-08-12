### PERF-3 — one topology walk per shell per pointer move, not two … done 2026-08-12

Filed 2026-08-12 by `vesper2`-lineage session `zenith` from the user-ordered
**performance** evaluation (run-mode menu; user override, Opus family rather
than the Fable-pinned `evaluate` agent). Measured before filing, in a scratch
harness outside the repo that path-depends on `aurora-kernel` unmodified, built
with the repo's own shipped profile (`opt-level = "s"`, `lto = true`).

**Evidence.**

`crate/src/snap.rs#fn push_shell` opens with

```rust
let vertices = match self.kinds.contains(SnapKind::End) {
    true => Some(topo.shell_vertices(shell)?),
    false => None,
};
let edges = topo.shell_edges(shell)?;
```

and `crate/src/kernel/topo/topology.rs#pub fn shell_vertices` is

```rust
for edge in self.shell_edges(id)? { ... }
```

so the first statement already computed the edge set the second one asks for
again. Each `shell_edges` is a full `edge_adjacency` build —
`BTreeMap<EdgeId, Vec<FaceUse>>` over every face, loop and edge-use of the
shell, **one heap allocation per edge** — so this is two whole adjacency builds
per shell per pointer move, and `Snapper::snap` runs `push_shell` over every
shell in the document.

The doc comment above the function states the opposite, in writing:

> *"The vertices and edges are gathered before the box is taken so the topology
> is walked once, not twice."*

That sentence is the one thing here that must change with the code, because it
is what a later reader would trust instead of re-measuring.

**Measured**, N unit boxes on a 4 m grid, one `Snapper::snap` with
`SnapKindSet::DEFAULT` (so `End` is on and the vertex walk runs):

| boxes | `snap` per move | of which the two walks | walk share |
| --- | --- | --- | --- |
| 1 | 3.0 µs | 1.2 µs | 39 % |
| 10 | 16.3 µs | 12.3 µs | 76 % |
| 50 | 70.4 µs | 62.7 µs | 89 % |
| 200 | 311.0 µs | 241.7 µs | 78 % |
| 1000 | 1416.2 µs | 1229.8 µs | 87 % |

and the redundancy alone, walking once and deriving the vertices from the edge
set in hand:

| boxes | as written | walked once | saving |
| --- | --- | --- | --- |
| 200 | 260.5 µs | 140.6 µs | **46 %** |
| 1000 | 1238.9 µs | 706.1 µs | **43 %** |

Native. The kernel code on this path is `BTreeMap`/`Vec`-allocation heavy, where
wasm32 typically runs 1.5–3× slower, so treat these as a lower bound for the
browser. The path runs **exactly while a command is asking for a point**
(`crate-wasm/src/wasm_api/pointer.rs#pub fn pointer_move` returns early outside
`AwaitingPoint`) — i.e. while the user is drawing.

**Why `TOOL-91`'s broad phase does not already cover this.** It cannot: the cull
needs the shell's bounding box, the box needs the walk, so a culled shell has
already been walked in full. `TOOL-91` bought the candidate *ranking*, which the
table above shows is the cheap 13 %. Nothing in that row was wrong; this is the
half it could not reach.

**What done looks like.**

1. `push_shell` calls `Topology::shell_edges` **once** and derives the vertex set
   from it — the same `BTreeSet<VertexId>` over `edge.start()`/`edge.end()` that
   `shell_vertices` builds, so the *set* is identical, not merely equivalent.
2. **The dead-handle behaviour is unchanged.** `push_shell`'s contract is that
   exactly the handles the generation pass would resolve are resolved, so the
   same broken shell fails and no other — see the existing doc comment's last
   paragraph and `Snapper::snap`'s `candidates.truncate(mark)`. In particular
   `shell_vertices` today returns `None` when an edge handle in the set is dead;
   the replacement must still answer `None` there, and must still skip the
   vertex walk entirely when `SnapKind::End` is off.
3. **The doc comment tells the truth.** Rewrite the "walked once, not twice"
   paragraph to describe what the code now does, and say why the vertices come
   from the edges rather than from `Topology`.
4. A test pins the property rather than the timing: for a shell, the candidate
   set `push_shell` produces is unchanged by this row (compare against
   `Snapper::shell_candidates`, the camera-free public generator, which is the
   same walk with `window: None`), and a shell with a dead edge handle still
   yields the failure it did before.
5. `pnpm test:core` and `pnpm lint:core` green.

**What it must not do.**

- **No API change, and nothing outside `crate/src/snap.rs`.**
  `Topology::shell_vertices` is a public kernel query with other callers and
  belongs to `0.4e`/`0.4h`/`0.4i`; making *it* cheaper is a different row over a
  file this one does not own. The waste is at this call site, and this call site
  is where it is removed.
- **Do not cache anything on `Snapper`.** It is a `Copy`-ish value type read from
  `Acquire` per query and holds no document; a cache there has no invalidation
  point, which is the reason `TOOL-91` refused one.
- **Do not fold in `TOOL-94`.** That row owns `crate/src/camera.rs` and is
  available in parallel; it addresses the 13 % this row does not touch.
- Stay f64 (invariant 2). The kernel stays pure (invariant 1).

**Room left (D12).** The remaining ~87 % is the *one* walk that survives, and the
named extension is a **per-shell bounds cache keyed on
`Topology::topology_revision`** — the stamp `PERF-1` already added for exactly
this class of skip. Write the single walk so the bounds it computes are produced
in one place and returned as a value, so lifting that value into a cache later is
a move and not a re-derivation. Do not build the cache here: it needs a home for
the map and an owner for its lifetime, which is a second row with those files in
it.
