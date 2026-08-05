# Aurora

An architecture 3D drawing tool. The UI is **Svelte 5 + shadcn-svelte**, while all
3D rendering and heavy geometry runs in a **Rust core compiled to WebAssembly**
that owns a **WebGPU** canvas via [`wgpu`](https://wgpu.rs).

The TypeScript/Svelte layer is deliberately thin "chrome" (toolbar, panels,
layout). It creates a `<canvas>`, hands it to the Rust core, and forwards
high-level commands. Rust drives its own `requestAnimationFrame` loop, so no
per-frame work crosses the JS boundary.

> **Status:** early prototype under active design. See [`PLAN.md`](./PLAN.md)
> for the roadmap, decision log, and current progress.

## Conventions

- **Z-up**, right-handed — matching Revit/AutoCAD/Rhino rather than the Y-up
  graphics convention.
- **1 unit = 1 metre.** The ground grid is 1 m minor / 10 m major.
- Footprints are drawn in the **XY plane** and extruded along **+Z**.

## Architecture

```
northern-lights/
├── crate/                       # Rust core (crate name: aurora)
│   └── src/
│       ├── lib.rs               # module wiring
│       ├── geometry/            # PURE: host-testable, no wgpu/wasm deps
│       │   ├── mod.rs           # Vertex {position, normal, color}, MeshData
│       │   ├── triangulate.rs   # ear clipping (concave-safe)
│       │   ├── extrude.rs       # XY footprint -> +Z solid
│       │   └── primitives.rs    # plane, box, prism, ground quad
│       ├── camera.rs            # PURE: Z-up orbit camera, persp + ortho
│       ├── uniforms.rs          # PURE: GPU uniform layouts
│       ├── renderer.rs          # [wasm32] surface, depth, MSAA, pipelines
│       ├── scene.rs             # [wasm32] meshes + placed objects
│       ├── wasm_api.rs          # [wasm32] the `Aurora` handle exposed to JS
│       └── shaders/{mesh,grid}.wgsl
├── src/
│   ├── main.ts                  # mounts the Svelte app
│   ├── app.css                  # Tailwind v4 + shadcn zinc tokens
│   └── lib/
│       ├── aurora/
│       │   ├── bridge.ts        # typed WASM loader
│       │   └── state.svelte.ts  # reactive app state
│       └── components/
│           ├── AppShell.svelte
│           ├── Toolbar.svelte   # projection toggle, view presets, fit
│           ├── Viewport.svelte  # canvas, resize, camera input
│           ├── ObjectPanel.svelte
│           └── ui/              # shadcn-svelte components
├── pkg/                         # wasm-pack output (generated, gitignored)
└── components.json              # shadcn-svelte config
```

`geometry`, `camera` and `uniforms` carry no `wgpu`/`wasm-bindgen`
dependencies — those are target-gated in `Cargo.toml` — so `cargo test` runs on
the host in about a second without building the GPU stack.

## Rendering

- **Depth buffer** (`Depth32Float`) so overlapping and concave solids resolve
  correctly.
- **4x MSAA** with resolve, auto-falling back to 1x if the adapter lacks it.
- Directional key light plus hemispheric ambient, flat-shaded faces.
- **Procedural grid** computed in the fragment shader with `fwidth`
  anti-aliasing and distance fade, so lines stay 1 px at any zoom. X axis is
  red, Y axis green.
- Per-object transforms via a dynamic-offset uniform buffer that grows on demand.
- Full WebGPU `Limits::default()` — *not* the WebGL2 downlevel set, which zeroes
  every compute and storage-buffer limit.

## Requirements

- **Node.js** 18+ and **pnpm**
- **Rust** (stable) + **wasm-pack**
  ```sh
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
  rustup target add wasm32-unknown-unknown
  brew install wasm-pack     # or: cargo install wasm-pack
  ```
- A **WebGPU-capable browser**: recent Chrome/Edge, Safari 26+, or Firefox with
  WebGPU enabled.

`~/.cargo/bin` must be on your `PATH` for the build scripts (`source
"$HOME/.cargo/env"` or open a fresh shell).

## Getting started

```sh
pnpm install
pnpm dev        # builds the WASM (dev profile) then starts Vite
```

## Scripts

| Script              | Description                                              |
| ------------------- | -------------------------------------------------------- |
| `pnpm dev`          | Build WASM (dev) + start the Vite dev server             |
| `pnpm build`        | Build WASM (release) + production build into `dist/`     |
| `pnpm preview`      | Serve the production build                               |
| `pnpm build:wasm`   | Build only the Rust core (release) into `pkg/`           |
| `pnpm test:core`    | `cargo test` — geometry, camera and uniform-layout tests |
| `pnpm typecheck`    | `svelte-check`                                           |

> `enable-pre-post-scripts=false` is set in `.npmrc`, so `dev`/`build` chain the
> WASM step explicitly instead of relying on `pre*` lifecycle hooks.

## Viewport controls

| Input                | Action     |
| -------------------- | ---------- |
| Drag                 | Orbit      |
| Middle-drag / Shift+drag | Pan    |
| Wheel                | Zoom       |

The toolbar toggles perspective/orthographic and offers Top / Front / Right /
Iso presets — orthographic plan and elevation views are the main reason both
projections exist.

## Adding UI components

```sh
pnpm dlx shadcn-svelte@latest add <component>
```

Base color is `zinc`; the tokens in `src/app.css` were generated from the
official registry (`registry/colors/zinc.json`) so the palette matches upstream
exactly.

## License

Private / unlicensed.
