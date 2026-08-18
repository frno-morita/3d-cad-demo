### TOOL-433 -- Native headless rendering (creates crate-render): factor pass composition from renderer.rs, share WGSL, wgpu offscreen->PNG -- the 'native viewer' second consumer; service endpoint named extension

Filed by prism.20260818-052040-9e4 on 2026-08-18 via `task.sh file` (TOOL-98).
User-ordered (D101 / TOOL-429's programme): hone the headless direction
this repo already committed to, and give the future SLAM repo (D91
direction, TOOL-435) a way to get images back without a browser.

**The evidence.** Rendering exists only behind the wasm gate: the whole
pass structure lives in `crate-wasm/src/renderer.rs`, compiled for
wasm32 alone, while the kernel manifest has named the missing consumer
since SETUP-3 -- `crate/Cargo.toml#a native viewer` -- and the headless
package repeats it (`crate-service/src/lib.rs#a native viewer`) yet
renders nothing: validate and convert are its whole surface. None of
the hard parts are actually browser-bound: wgpu runs native on
Vulkan/Metal/GL, WGSL is the same language on both targets, the
camera/uniform math is already pure and host-tested
(`crate/src/uniforms.rs`), and the render-space discipline
(`crate-wasm/src/renderer.rs#RenderPlacement::from_model`) is
target-independent. The only genuinely wasm things in renderer.rs are
the surface/canvas plumbing and the frame loop.

**What done looks like.** A new workspace member `crate-render` (the
root `Cargo.toml` gains it -- which is why that file is in the `files:`
column) that renders a document offscreen: wgpu native, no surface, no
event loop -- render-to-texture at a requested resolution through the
same pass chain the viewport draws (background, mesh with tone map,
SSAO, shadows, contours as they exist at claim time), RGBA readback,
PNG bytes out. The pass composition is FACTORED, not forked: one
description of the passes that `crate-wasm` and `crate-render` both
consume, and the WGSL moved or include!-shared so a shader edit cannot
split the two targets (the factoring shape -- shared module in a new
crate vs a non-gated module -- is the claimer's, argued in the brief
they leave behind). Kernel purity is untouched and is the reason this
crate can exist at all: `crate-render` depends on `aurora` and `wgpu`;
the kernel still names neither (invariant 1). Acceptance: the seeded
scene rendered to a PNG on a machine with any wgpu adapter, byte-stable
enough to eyeball against the viewport; on a machine with no adapter
the binary refuses with a named error rather than panicking (CI has no
GPU -- the smoke test compiles everywhere and runs where an adapter
exists).

**What it must not do.** No browser and no npm anywhere near it -- the
whole point over D91's capture repo is that this is cargo-only, so D22
never comes into question. `crate/`'s manifest does not change.
`crate-wasm` keeps the interactive loop and the canvas; this row moves
composition knowledge, not ownership of the live frame. No f64 at the
GPU (invariant 2 -- same narrowing at upload as today). Do not build
the service endpoint here (request/response shapes are crate-service's
files, owned by other rows).

**The extension it leaves room for (D12).** The crate-service endpoint
-- a render request over the existing request/report shapes returning
PNG -- lands as its own row against crate-service files once this crate
exists; and TOOL-435's contract names this crate as the image-return
half of the SLAM story. Size the offscreen entry the way TOOL-430 sized
its capture (camera-parameterised, document-in, pixels-out) and all
three consumers share one function.
