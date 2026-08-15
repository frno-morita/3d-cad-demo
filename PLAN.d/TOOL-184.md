### TOOL-184 -- Selection keep-test as a set: Frame::selection's selected.contains over a &[ObjectId] slice (draw.rs:586-588) is O(n*m) -- a marquee selecting 1000 of 1000 objects is 10^6 comparisons; build the set once per rebuild (the digest walk at draw.rs:362-372 already collects it) ... done 2026-08-15

Filed by lightpillar.20260814-132105-7ee on 2026-08-14 via `task.sh file` (TOOL-98),
from the 2026-08-14 Performance evaluation panel (the surviving half of the
chair's Proposal 3; the edge-cache half was replaced by TOOL-180's
heightfield-aware producer).

**The evidence.** `Frame::selection`'s keep predicate is
`selected.contains(&object)` over a `&[ObjectId]` slice
(crate/src/geometry/draw.rs:586-588) — linear scan per drawn entry per
rebuild. A marquee selecting 1000 of 1000 objects is 10⁶ comparisons on top
of the walk, on every model-key change (selection change, drag end,
visibility toggle, undo — PERF-1/PERF-4 already removed it from idle and
orbit frames). The shared digest walk at draw.rs:362-372 already collects the
selection once per frame — the set can be built there and reused.

**What done looks like.** The selection keep-test is a set lookup built once
per rebuild (HashSet/BTreeSet of `ObjectId`), not a slice scan; the
1000-of-1000 marquee case drops from quadratic to linear in the overlay
rebuild. A host test (the TOOL-56 stub-store pattern) asserts identical
selection output before/after and, in the perf harness, the rebuild time at
1000 boxes improves (chair's estimate: the ~2.5 ms camera-free half drops
toward ~0.2 ms with TOOL-180's producer; this row owns the membership half
only).

**What it must not do.**

- This row is ONLY the membership filter. Do not add a general edge cache
  here (replaced by TOOL-180) and do not touch the outline mesh fetch
  (TOOL-181's).
- Selection SEMANTICS unchanged: same set of objects outlined, same order —
  this is an algorithmic substitution, asserted by test.
- `crate/src/geometry/draw.rs` only; pure layer, no boundary concerns.

**The extension it leaves room for (D12).** None named — the simpler design
wins: a per-rebuild set is the whole answer, and no roadmap item extends
selection membership semantics. (The digest walk already collecting the
selection is why no new pass is needed.)
