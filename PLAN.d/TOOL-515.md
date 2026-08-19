### TOOL-515 -- WGSL gate misses the uniform-control-flow class the browser enforces: TOOL-412's textureSampleCompare sat in non-uniform control flow (if diffuse>0.0 over a per-fragment varying), naga ValidationFlags::all() passed it through done, and the browser's validator rejected aurora-mesh-shader at runtime -- the model never drew (black viewport, user-reported 2026-08-19). Pin or upgrade naga until its validator rejects this class, or add the control-flow check, so a broken shader is caught by the gate TOOL-6 built and not first seen as a blank canvas

Filed by nordlund on 2026-08-19 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** TOOL-412 (landed 2026-08-18, commit 743c1c7) put the sun
shadow PCF tap inside non-uniform control flow in `mesh.wgsl`:

```wgsl
var shadow = 1.0;
if (diffuse > 0.0) {                          // mesh.wgsl:277 -- non-uniform
    shadow = sun_shadow(in.world_position, diffuse);   // :278 -> :123 textureSampleCompare
}
```

`diffuse = max(dot(n, l), 0.0)` derives from `n = normalize(in.world_normal)`
(:254), a per-fragment varying, so the `if` is non-uniform control flow. The
WGSL spec (and wgpu's validator) requires `textureSampleCompare` to be called
from uniform control flow only, so the browser rejects the module at runtime:

```
error: 'textureSampleCompare' must only be called from uniform control flow
  ... While calling CreateShaderModule("aurora-mesh-shader")
[Invalid RenderPipeline "aurora-mesh-pipeline"] is invalid
```

The mesh pipeline never builds, nothing draws, and the seeded scene is black
(user-reported 2026-08-19). The point for THIS row: `crate-wasm/tests/shaders.rs`
runs `naga::Validator::new(ValidationFlags::all(), Capabilities::default())`
(shaders.rs:288) over every shader, and `done`'s tests leg runs it — yet this
invalid WGSL **passed** and landed. The pinned naga does not flag the
uniform-control-flow class that wgpu-native/Dawn/Tint enforce. That is exactly
the blank-canvas failure TOOL-6 built the gate to catch, escaping the gate.

**What done looks like.** A WGSL source with a `textureSampleCompare` (or
`textureSample`/`textureSampleLevel`/any derivative-needing builtin) under
non-uniform control flow FAILS `crate-wasm/tests/shaders.rs` on the host, with
a message naming the call and the non-uniform condition — so the next
TOOL-412-class break is red at `done`, not white in a browser console. The
existing shaders all still pass (none of them have the defect). Concretely:
pin/upgrade the `naga` version in `Cargo.toml` to one whose validator rejects
this class, OR add the control-flow check to `parse_and_validate` if the
ecosystem has no release that does.

**What it must not do.** Own `mesh.wgsl`'s *rendering* fix — that is the
separate black-viewport row this session filed alongside; this row owns only
the gate (`crate-wasm/tests/shaders.rs`) and the naga version pin
(`Cargo.toml`/`Cargo.lock`). It must not weaken the gate to make the broken
shader pass (no `ValidationFlags` relaxation, no allow-listing mesh.wgsl).
And it must not touch `crate-wasm/src/shaders/*.wgsl` source except to ADD a
test fixture proving the new check fires.

**The extension it leaves room for (D12).** Not applicable — this is a
correctness fix to a validator, not a design with a future shape. The simpler
design (make the existing gate actually enforce the class) wins. If a future
naga adds more validation classes the browser enforces, enabling them is a
one-line `Cargo.toml` bump, which needs no room left today.
