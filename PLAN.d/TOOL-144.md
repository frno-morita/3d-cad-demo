### TOOL-144 -- Terrain size policy at import: estimate grid bytes (cols x rows x 8) before minting the Site, warn past a stated threshold in the import record with the stride that lands under it, and measure the undo-ring cost of a 2048x2048 import -- D88 priced the codec, not the history snapshots the Authored route pays per undo ... done 2026-08-14

Filed by eval on 2026-08-13 via `task.sh file` (TOOL-98), from the
user-ordered Stockholm evaluation (its Gap E, risk #2).

**The evidence.** D88 (PLAN.md decision log) measured and recorded: a
2048x2048 grid is ~32 MB of f64 elevations, and the Authored route means
the grid rides every undo snapshot rather than living behind a recipe.
`History` stores whole `Snapshot`s -- Document + Topology assigned over on
undo (`crate-wasm/src/wasm_api/app.rs` documents `History::undo` assigning
over the whole `Snapshot`; the ring itself is
`crate/src/command/history.rs`) -- and a `Heightfield` is cloned with its
`Vec<f64>`
(`crate/src/kernel/topo/carrier.rs#pub struct Heightfield` derives Clone).
So: import 3-4 sizeable tiles, undo a few times, and the WASM heap is the
wall (WASM32 address space ~2-4 GB; the browser tab is the hard limit).
Nothing estimates, caps, or warns. TOOL-134's GPU probe (in flight at
filing) measures frame/upload cost, not the history ring -- this cost
lives in `history.rs` where that probe cannot see it.

**What done looks like.** Two halves. (1) MEASURE: a host test or perf
example that imports a 2048x2048 grid, pushes N history records, and
prints resident memory per snapshot -- the number the policy below is
justified by, checked in beside the existing perf probes
(`crate/examples/perf/heightfield.rs` is the pattern). (2) POLICY at
import: before minting, estimate `cols * rows * 8` from the `DemQuery`
window/stride (`crate/src/persist/import/dem.rs#pub struct DemQuery`
already knows both); past a stated threshold, the import record carries a
warning naming the estimate, the threshold, and the stride that would land
under it -- the user-facing sentence, in the same record F9d mints. The
threshold is a named constant with the measurement from (1) cited in its
comment. The import still succeeds: this row warns, never refuses (D88
accepted the cost; the gap is that the USER cannot see it coming).

**What it must not do.** Not a hard cap and not an automatic stride
override -- the user chose the window; the tool informs. Not a chunked or
mmap'd heightfield (TOOL-149's tiling is the structural answer; this row
is the honest accounting). Do not change the Snapshot/undo model -- that
is an invariant-level redesign with its own row if ever. The measurement
is a probe, not a new CI gate (the repo's perf probes are opt-in, keep
it so). Ordered after F9d (import record exists), TOOL-134 (probe
pattern), TOOL-139/TOOL-140 (dem.rs is busy); re-read `dem.rs` at claim
time -- TOOL-143 also lands there first.

**The extension it leaves room for (D12).** When tiled terrain lands
(TOOL-149), the threshold becomes per-tile and the estimate sums tiles --
name the estimator so it takes a window list, but implement the
single-window version only.
