### TOOL-242 -- Budget the undo ring at terrain scale: peak heap = ring depth x 512 MB per 8192² Site (the 2026-08-15 perf panel's Scale seat: 1.5-2.5 GB of elevation grids that neither TOOL-144's import warn nor TOOL-178's display-cache budget sees -- the quiet third wall); measured cap on ring depth or shallow-copy the heightfield carrier (Arc) in History snapshots; TOOL-144 priced the codec (D88), not the snapshots the Authored route pays per undo

Filed by kimik3.20260815-051246-2c2 on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** The 2026-08-15 Performance evaluation panel (Scale &
memory seat) — its most consequential *new* finding. An 8192² Site's
elevation grid is 8192² × 8 B = **512 MB** f64, and it rides **every** undo
snapshot (D88 priced the codec, not the history snapshots the Authored route
pays per undo — `crate/src/command/history.rs`). Ring depth × 512 MB per
Site: a 3-5 deep ring over one 8192² Site is **1.5-2.5 GB** of elevation
grids. Neither of the two filed budgets sees this: TOOL-144's 64 MiB import
warn is at import time and never refuses; TOOL-178's TessCache budget is the
*display* cache. The undo ring is the quiet third wall, invisible to both.
wasm32's practical tab limit is ~2-3.5 GB, so the ring alone can OOM a tab
before the display cache does.

**What done looks like.** A stated, measured bound on the undo ring's
heightfield bytes. Either (a) a measured cap on ring depth at terrain scale,
or (b) shallow-copy the heightfield carrier (`Arc`) in History snapshots so
an unchanged Site costs one grid, not depth-many. The choice is made on a
measured number (probe the ring's peak heap across N undos at 8192²), not
assumed — TOOL-145's rule: the gain is printed, not asserted from hope. A
host test drives the ring across undos and asserts peak heightfield bytes
stay under the stated bound.

**What it must not do.** Do not break undo/redo semantics (invariant 7:
arenas snapshot cleanly for undo) — an Arc-shared carrier must still
snapshot *logically*; the sharing is an optimisation under an unchanged
grid, a copy-on-write on first mutation. Do not touch TOOL-178's display
cache (a separate, already-filed budget). Do not change TOOL-144's import
warn threshold — that is import-time policy, this is history-runtime memory.
Ordered before TOOL-243 and TOOL-226 (same carrier.rs): the ring's carrier
representation is decided before the worker's shared-memory plan and the
grid-indexed pick build on it.

**The extension it leaves room for (D12).** TOOL-243's shared-memory plan is
the direct consumer: if the carrier is already Arc, the worker's
elevations-behind-shared-memory half has its seam; if it is copy-on-write,
the worker plan must say who owns the copy. This row's decision is the one
TOOL-243 cites.
