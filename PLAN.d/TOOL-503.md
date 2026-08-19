### TOOL-503 -- Bound the undo ring by full snapshot bytes: 65 Document+Topology clones are 97.6% of wasm heap, the 4 GiB death at 8554 boxes (TOOL-500); snapshot_bytes() + PlatformBudget gate via TOOL-326, oldest-first eviction, typed notice … done 2026-08-19

Filed by magnetar.20260818-072744-a64 on 2026-08-18 via `task.sh file`
(TOOL-98), out of TOOL-500's measured growth profile.

**The evidence.** TOOL-500's profile (PLAN.d/TOOL-500.md, "Measured
2026-08-18", both tables). `crate/src/command/history.rs#fn push` deep-clones
the whole `Snapshot` — `Document` AND `Topology`, no structural sharing
except terrain elevation `Arc`s — once per completed command, and the ring
retains 65 of them. On the /perf build probe's box stream that is 5.7 KB per
box per snapshot, so retention is ~369 KB/box: 97.6% of ALL live heap at
every measured scale (host attribution), 3.69 GB of 3.78 GB at 10k boxes.
In-browser (the D91 memprobe, this counter): linear memory hits the wasm32
4 GiB wall at box 8554 — `unreachable executed`, the alloc-abort, the
probe's recorded death. `History::heightfield_bytes` (history.rs:345) prices
terrain grids only and answers 0 for this whole model class. Fragmentation
matters too: linear memory ran 1.36× live bytes at death (dlmalloc slack
from the O(N²) clone churn, unreturnable on wasm), so a budget priced at the
live set alone still dies — the gate needs headroom.

**What done looks like.** `History` gains a full-snapshot byte measure
beside `heightfield_bytes` — `snapshot_bytes()` (or an incrementally
maintained equivalent), distinct-`Arc`-aware so terrain is not double
counted — and `push` consults a `PlatformBudget` read (TOOL-326's consult
mechanism, generalised from heightfield bytes to snapshot bytes), evicting
oldest snapshots first past the budget while always keeping at least one
undo, with the typed truncation notice TOOL-326 specifies. Host test: build
N synthetic solids through `History::push`, assert retained bytes stay under
the budget while `undo_depth` degrades gracefully, and that undo still
restores the newest retained state. Chain acceptance (TOOL-500's brief, the
clause this row inherits): the D91 memprobe completes 10 000 boxes on the
dev box without hitting the wall.

**What it must not do.** Must not change the count cap's meaning (65 stays
the ceiling; the byte budget is a second, tighter gate — TOOL-435's brief
leans on History budgets as a designed surface). Must not switch the ring to
deltas or command inverses — history.rs's module doc records
"Snapshots, not command inverses" as the design; this row bounds the
existing design, it does not replace it. Must not price the budget at the
full 4 GiB: the measured fragmentation ratio (1.36× at death) and the live
model, TessCache and GPU-side staging all share the same wall — the budget
constant belongs in `PlatformBudget` (crate/src/kernel/budget.rs) with the
derivation stated, beside the existing 3 GiB import ceiling's reasoning.
Ordered behind TOOL-326 (same file, same consult seam; 326 builds it for
heightfields, this row generalises it).

**The extension it leaves room for (D12).** Structural sharing across
snapshots — persistent/`Arc`-shared arenas so an unchanged solid costs one
clone ever, which collapses ring cost from O(65·N) to O(changed) and fixes
the O(N²) clone TIME the profile also measured (0.4 → 27 ms/box; ~2.5 min
of the 10k build is snapshot cloning). That is a Topology/Document redesign
with its own row when the byte gate proves insufficient; keeping the byte
accounting behind one `snapshot_bytes()` seam is what lets the sharing land
without the gate, the notice or the budget read changing.
