### TOOL-240 -- Perf probe: main-thread cost of queue.write_buffer / create_buffer_init at terrain scale (64-256 MB) -- measures the upload half of the stride re-mesh stall (the Scale seat prices a 67 MB create_buffer_init at 10-20 ms GPU + one main-thread memcpy, unmeasured in-browser); feeds the worker-vs-timeslice decision (TOOL-243's gate) and TOOL-178's budget constant; the upload counter already exists at `crate-wasm/src/renderer.rs#pub frame_upload_bytes` ... done 2026-08-15

Filed by kimik3.20260815-051246-2c2 on 2026-08-15 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** The 2026-08-15 Performance evaluation panel (Scale &
memory seat). The stride re-mesh stall has two halves: the kernel-side
re-tessellation (TOOL-235's prune, measured) and the **upload** — a
`create_buffer_init` of the new mesh. The Scale seat prices a 67 MB
create_buffer_init at ~10-20 ms real GPU cost plus a one-time main-thread
memcpy, **unmeasured in-browser**: every browser-side number in the
diagnosis is native-harness or code-reading inference (no agent can drive a
browser). TOOL-147's shared index buffer already amortises the index half
(scene.rs:56-61, 272-302); the vertex half is what this probe prices. The
upload counter already exists at
`crate-wasm/src/renderer.rs#pub frame_upload_bytes`.

**What done looks like.** A browser-side probe (riding TOOL-134's /perf
harness and TOOL-176's probe coverage) that times `queue.write_buffer` /
`create_buffer_init` at 64 / 128 / 256 MB mesh sizes on the browser main
thread, printed in ms. The number feeds two consumers named in the title:
TOOL-243's worker-vs-timeslice decision (if upload is the dominant stall,
a worker that tessellates is solving the wrong half) and TOOL-178's TessCache
budget constant (eviction cost = re-upload on next request).

**What it must not do.** This is a *probe*, not a fix — it changes no
upload behaviour, only measures it. Do not move upload off the main thread
here (that is the decision this probe informs). Invariant 1: the timing
lives in `crate-wasm` (the GPU boundary); the kernel probe side in
crate/examples/perf/bench.rs stays pure. Ordered after TOOL-204 and
TOOL-236 (same renderer.rs / bench.rs) so the section-view and snap-index
work lands first.

**The extension it leaves room for (D12).** TOOL-239's CI job is where a
recorded version of this number eventually lives (advisory, on the pinned
runner); the probe's print format should match what baseline_web.tsv already
records so a future refresh is a copy, not a conversion.
