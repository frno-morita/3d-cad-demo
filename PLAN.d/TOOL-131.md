### TOOL-131 -- Benchmark harness: zero-dependency perf probes as crate/examples/perf/*.rs behind one pnpm perf:core entry point -- release-mode Instant + table printer, NO criterion (D22 supply-chain posture and kernel manifest purity), not a gate, no baseline ratchet in v1. Seed with the questions this repo has actually asked: F9a's heightfield probes (eval/normal/project/tess at 512/2048/8192 grids -- the code was written and measured in the F9a session then deleted, which is exactly the waste this row ends), tessellate_solid over the standard fixtures (box/L-plan/holed prism), topo codec round-trip at document scale, extrude/subtract throughput. Printed table: scale, ns/op, throughput, MB. Renderer/frame perf is browser-side and out of scope; a checked-in baseline with regression comparison is additive v2 (D12) ... done 2026-08-13

Filed by ragnarok.20260813-120812-cda on 2026-08-13 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** What you hit, in which file, at which line. This is what
stops the row being re-litigated as speculation later.

**What done looks like.** The observable condition, not a vibe.

**What it must not do.** Ownership boundaries, invariants in play, and any
design already ruled out, so the next agent does not re-derive it.

**The extension it leaves room for (D12).** If D12 applies, named explicitly;
if you cannot name one, the simpler design wins and this section says so.

**Done 2026-08-13** (twilight.20260813-140805-b60). Shipped as
`crate/examples/perf/{bench,heightfield,solid,codec}.rs` behind
`pnpm perf:core`; measured on this machine (Apple silicon, release mode):
heightfield queries 23–84 ns/point flat with grid size (bilinear is O(1);
only cache pressure shows), tessellation ~35 Mtri/s at every scale up to the
8192² grid's 134M-triangle mesh (~4.2 s), codec ~220 MB/s encode / ~135 MB/s
decode at document scale (64–1024 elements), extrude ~2.3–46 µs by profile
complexity, subtract ~30–102 µs by tool complexity. Design notes that matter
for the next agent: `bench.rs` is a `#[path]` module, NOT a target (cargo
auto-discovery does not descend into `examples/` subdirectories, so each
probe has an explicit `[[example]]` stanza in `crate/Cargo.toml`, and
`bench.rs` deliberately has none); the timed loop calibrates to a 500 ms span
and clamps at 50M iterations; no `#[cfg(test)]` module anywhere in the
directory (D40 — it would run on no runner), so probes assert fixtures in
`main` before timing; `test_shapes` is `#[cfg(test)]`-gated and invisible to
examples, so `perf-solid` rebuilds the same fixtures through `extrude`, which
is the public door anyway. TOOL-133 (baseline + `--check`) is the reserved
v2 and is now unblocked.
