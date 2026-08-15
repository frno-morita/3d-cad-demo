### TOOL-207 -- perf-baseline: memory-keyed scale gate for the 8192 rows -- gate each row by predicted_heap vs available RAM (the pinned formula in `crate/examples/perf/heightfield.rs#fn probes` computes it without building the mesh) and skip-with-a-printed-line instead of dying (exit 143, IDEA-250), so perf:core:check runs on agent-class machines (eval panel 2026-08-14, perf seat) ... done 2026-08-15

Filed by skyfire on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** IDEA-250 measured the `heightfield/tess` 8192² row alone
peaking at 10.7 GB RSS and the full `--write-baseline`/`--check` run dying
with exit 143 on this 16 GB machine — so `perf:core:check` is un-runnable on
agent-class machines, and the host baseline is de facto advisory-off for
exactly the agents who run gates. The driver's heap formula is already pinned
arithmetic (`crate/examples/perf/heightfield.rs#fn probes` computes k=8 heap
arithmetic (`crate/examples/perf/heightfield.rs` computes the k=8 heap
without building the mesh).

**What done looks like.** Each perf row is gated by `predicted_heap vs
available RAM` before it runs: a row that cannot fit prints a skip line
naming the prediction and the limit, and the driver exits 0 with the fitting
rows measured. No row dies mid-alloc.

**What it must not do.** Never silently pass a skipped row in `--check` mode —
a skipped baseline comparison prints the skip loudly and does not count as a
pass. The formula stays the one pinned in heightfield.rs; do not add a second
heap estimate elsewhere. Owns only the two perf files; the mesh itself is
TOOL-147's.

**The extension it leaves room for (D12).** A machine-RAM detection seam (not
a hardcoded 16 GB constant) leaves room for CI runners and the big Mac to run
different subsets without a flag per machine.
