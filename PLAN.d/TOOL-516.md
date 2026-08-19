### TOOL-516 -- Black viewport: mesh.wgsl calls textureSampleCompare under non-uniform control flow (if diffuse>0.0 over per-fragment world_normal, TOOL-412), the browser's WGSL validator rejects aurora-mesh-shader, the mesh pipeline never builds and the seeded scene renders black (user-reported 2026-08-19). Make the sun_shadow call unconditional and keep the ndotl guard as bias/select inside the function -- the WGSL uniform-control-flow rule. Rebuild and confirm the two-storey house draws

Filed by nordlund on 2026-08-19 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** TOOL-412 (landed 2026-08-18, commit 743c1c7) gates the sun
shadow PCF sample behind a non-uniform branch in `mesh.wgsl`:

```wgsl
let n = normalize(in.world_normal);          // :254 -- per-fragment varying
let diffuse = max(dot(n, l), 0.0);           // :267 -- non-uniform
var shadow = 1.0;
if (diffuse > 0.0) {                         // :277 -- NON-UNIFORM control flow
    shadow = sun_shadow(in.world_position, diffuse);   // :278 -> :123 textureSampleCompare
}
```

The WGSL spec requires `textureSampleCompare` to be called from **uniform
control flow**; the browser's validator (wgpu-native / Dawn / Tint) enforces
it and rejects the module at runtime:

```
error: 'textureSampleCompare' must only be called from uniform control flow
  :123:25  lit = lit + textureSampleCompare(shadow_map, shadow_sampler, uv + offset, depth);
  :278:18  called by 'sun_shadow' from 'fs_main'
  :277:5   control flow depends on possibly non-uniform value
  :254:23  parameter 'in' of 'fs_main' may be non-uniform
[Invalid RenderPipeline "aurora-mesh-pipeline"] is invalid
```

The mesh pipeline never builds, so the model never draws and the seeded scene
is black behind TOOL-409's (working) sky gradient. User-reported 2026-08-19 on
a freshly-rebuilt `pkg/aurora_bg.wasm`. NOTE: this invalid shader PASSED
`crate-wasm/tests/shaders.rs` (naga `ValidationFlags::all()`) and landed — the
gate's failure to catch the class is the sibling row **TOOL-515**, which owns
the gate; this row owns the *shader*.

**What done looks like.** `mesh.wgsl` validates in the browser (no
uniform-control-flow error in the console), the mesh pipeline builds, and the
seeded two-storey house renders lit with its sun shadows. The fix: make the
`sun_shadow` call UNCONDITIONAL in `fs_main` (drop the `if (diffuse > 0.0)`
branch) and carry the orientation inside `sun_shadow` — the slope-scaled bias
already scales by `(1.0 - ndotl)`, so a back-facing fragment is pushed deep
and reads shadowed by its own bias; its `diffuse` is 0 so the term multiplies
out anyway (the standard shadow-map idiom: sample unconditionally, let the
lighting term gate). `done`'s tests leg (`shaders.rs`) must stay green, and
the browser must render.

**What it must not do.** Own the gate-hardening — that is TOOL-515's
`Cargo.toml`/`shaders.rs` validator work; this row touches `mesh.wgsl` and
`shaders.rs` only to the extent of keeping its own acceptance green. Do NOT
relax the WGSL or weaken the lighting to dodge the rule (no removing the
shadow, no `ValidationFlags` change). Preserve TOOL-412's visual intent: real
sun shadows, no self-shadow acne, no visible bias artefacts — the bias
constants (`SHADOW_BIAS_CONST_TEXELS`/`SHADOW_BIAS_SLOPE_TEXELS`) stay unless
re-tuning is demonstrably required.

**The extension it leaves room for (D12).** Not applicable — this restores
TOOL-412's landed behaviour under a rule the shader must satisfy; it is a
correctness fix, not a new design. TOOL-415 (solar study) drives `light_dir`
later and needs no room left here beyond the call staying a pure function of
`world_position`/`ndotl`, which it already is.
