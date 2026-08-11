# Aurora

An architecture 3D drawing tool. The UI is **Svelte 5 + shadcn-svelte**, while all
3D rendering and heavy geometry runs in a **Rust core compiled to WebAssembly**
that owns a **WebGPU** canvas via [`wgpu`](https://wgpu.rs).

The TypeScript/Svelte layer is deliberately thin "chrome" (toolbar, panels,
layout). It creates a `<canvas>`, hands it to the Rust core, and forwards
high-level commands. Rust drives its own `requestAnimationFrame` loop, so no
per-frame work crosses the JS boundary.

> **Status:** a working v0. You can draw, select, transform, undo, save, reopen
> and export a model. It is not stable — formats and APIs still change without
> migration. See [`PLAN.md`](./PLAN.md) for the roadmap and decision log, and
> `./scripts/task.sh status` for what is actually in flight.

## Conventions

- **Z-up**, right-handed — matching Revit/AutoCAD/Rhino rather than the Y-up
  graphics convention.
- **1 unit = 1 metre.** The ground grid is 1 m minor / 10 m major.
- Footprints are drawn in the **XY plane** and extruded along **+Z**.
- **f64 everywhere in the kernel**, f32 only at the GPU boundary, with all
  coordinates offset from a document origin so f32 precision holds at site
  scale.

These are not stylistic preferences — they are enforced invariants. See
[`AGENTS.md`](./AGENTS.md) before changing anything they touch.

## What it does today

Typed-first, like Rhino: the command line is the primary interface and the
toolbar is a convenience.

- **Drawing** — `Line`, `Polyline`, `Rectangle`, `Circle`, `Box` and
  `ExtrudeCrv`, with rubber-band preview. Commands accept abbreviations
  (`L`, `rec`) and keyword options.
- **Precision** — object snaps, plus Ortho and Planar drafting constraints and
  typed distance/angle entry.
- **Editing** — click selection (Shift adds, Ctrl/Cmd removes) and marquee
  selection; a gumball widget whose drag moves objects; `Move`/`Copy`;
  per-object delete, hide and show.
- **History** — undo/redo across the whole document.
- **Documents** — save, load, autosave with crash recovery, and drag-and-drop
  to open.
- **Export** — glTF/GLB, OBJ, STL, DXF and IFC.
- **Viewing** — perspective/orthographic toggle, standard views, zoom to fit,
  and a wireframe overlay.

Every solid is a typed document element built by the kernel: a footprint
becomes a `Profile`, `kernel::ops::extrude` builds a B-rep solid, a validator
refuses it if the topology is defective, and only then is it tessellated. The
JavaScript layer never builds a triangle.

## Architecture

```
northern-lights/
├── Cargo.toml                   # the workspace: two members, one edge
├── crate/                       # aurora-kernel — PURE (crate name: aurora)
│   ├── src/
│   │   ├── lib.rs               # module wiring (closed — do not edit)
│   │   ├── kernel/              # PURE: the geometric substrate
│   │   │   ├── tol.rs           # explicit Tolerance, threaded through everything
│   │   │   ├── geotrait.rs      # the five geometry traits
│   │   │   ├── geom/            # line, arc, plane, ray, coords, intersection
│   │   │   ├── topo/            # B-rep arenas, topology, validator, naming
│   │   │   ├── ops/             # extrude, transform
│   │   │   └── tess.rs          # B-rep -> MeshData (the f64 -> f32 boundary)
│   │   ├── model/               # PURE: document, elements, levels, units, georef
│   │   ├── command/             # PURE: parser, registry, session, undo history,
│   │   │   └── tools/           #       constraints, and the drawing tools
│   │   ├── geometry/            # PURE: Vertex/MeshData, triangulation, primitives
│   │   ├── persist/             # PURE: chunked container, wire format, CRC
│   │   │   ├── export/          #       glTF, OBJ, STL, DXF, IFC, JSON
│   │   │   └── import/          #       DXF
│   │   ├── camera.rs            # PURE: Z-up orbit camera, persp + ortho
│   │   ├── cplane.rs  snap.rs   # PURE: construction planes, object snaps,
│   │   ├── pick.rs    gumball.rs#       picking, transform widget
│   │   └── uniforms.rs          # PURE: GPU uniform layouts
│   └── tests/                   # gate, purity, undo, registry reachability
├── crate-wasm/                  # aurora-wasm — the GPU/DOM boundary
│   ├── src/
│   │   ├── lib.rs               # the three gated modules, and nothing else
│   │   ├── renderer.rs          # [wasm32] surface, depth, MSAA, pipelines
│   │   ├── scene.rs             # [wasm32] meshes + placed objects
│   │   ├── wasm_api/            # [wasm32] the JS boundary — one file per domain
│   │   │   ├── mod.rs           #   the map; read this before adding an export
│   │   │   ├── app.rs           #   shared state, `Aurora`, the frame loop
│   │   │   ├── view.rs  draw.rs #   camera/projection; scene + overlay writes
│   │   │   ├── commands.rs      #   registry, command line, undo/redo
│   │   │   ├── pointer.rs       #   pointer events, snapping, selection
│   │   │   ├── gumball.rs       #   transform widget
│   │   │   ├── objects.rs       #   object handles, primitives, seed scene
│   │   │   ├── document.rs      #   save, load, dirty flag, display unit
│   │   │   ├── export.rs        #   the export formats
│   │   │   └── mirrors.rs       #   JS-facing twins of pure types
│   │   └── shaders/{mesh,grid,overlay}.wgsl
│   └── tests/                   # the WGSL gate
├── src/
│   ├── main.ts                  # mounts the Svelte app
│   ├── app.css                  # Tailwind v4 + shadcn zinc tokens
│   └── lib/
│       ├── aurora/
│       │   ├── bridge.ts        # typed WASM loader
│       │   ├── state.svelte.ts  # reactive app state
│       │   └── persistence.ts   # save/load/autosave plumbing
│       └── components/
│           ├── AppShell.svelte      # layout + global keyboard
│           ├── Viewport.svelte      # canvas, resize, camera input
│           ├── CommandLine.svelte   # the primary interface
│           ├── Toolbar.svelte  SnapBar.svelte
│           ├── ObjectPanel.svelte   FileMenu.svelte
│           ├── RecoveryPrompt.svelte
│           └── ui/                  # shadcn-svelte components
├── scripts/task.sh              # the task board (see "Parallel development")
├── PLAN.d/  SESSIONS.d/         # per-task briefs, per-session logs
└── pkg/                         # wasm-pack output (generated, gitignored)
```

Everything marked **PURE** carries no `wgpu`/`wasm-bindgen`/`web-sys`
dependency, and since `SETUP-3` that is the *manifest's* doing: `aurora-kernel`
does not depend on them at all, so a pure module reaching for one does not
compile. `aurora-wasm` is the only package that may, and it keeps those
dependencies target-gated to `wasm32` — so `cargo test` runs the whole kernel
on the host in about a second without building the GPU stack.
`crate/tests/purity.rs` reads both packages and enforces the rest: no
`cfg_attr`-smuggled annotation, no `f32` in an exported signature, no test in a
module nothing compiles.

## Rendering

- **Depth buffer** (`Depth32Float`) so overlapping and concave solids resolve
  correctly.
- **4x MSAA** with resolve, auto-falling back to 1x if the adapter lacks it.
- Directional key light plus hemispheric ambient, flat-shaded faces.
- **Procedural grid** computed in the fragment shader with `fwidth`
  anti-aliasing and distance fade, so lines stay 1 px at any zoom. X axis is
  red, Y axis green.
- A separate **overlay** pipeline draws wireframe edges and drawing previews.
- Per-object transforms via a dynamic-offset uniform buffer that grows on demand.
- Full WebGPU `Limits::default()` — *not* the WebGL2 downlevel set, which zeroes
  every compute and storage-buffer limit.

## Requirements

- **Node.js 22** (what CI uses) and **pnpm** — the version is pinned by the
  `packageManager` field; `corepack enable` gets you the right one.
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

| Script                    | Description                                            |
| ------------------------- | ------------------------------------------------------ |
| `pnpm dev`                | Build WASM (dev) + start the Vite dev server           |
| `pnpm build`              | Build WASM (release) + production build into `dist/`   |
| `pnpm preview`            | Serve the production build                             |
| `pnpm build:wasm`         | Build only the Rust core (release) into `pkg/`         |
| `pnpm build:wasm:dev`     | The same, dev profile                                  |
| `pnpm test:core`          | `cargo test` — the primary test suite                  |
| `pnpm test:core:quiet`    | The same suite, per-binary totals only                 |
| `pnpm lint:core`          | `cargo clippy -D warnings` + `cargo fmt --check`       |
| `pnpm typecheck`          | `svelte-check`                                         |
| `pnpm verify:supply-chain`| Assert the install-time hardening is in force          |

Tests assert **mathematical invariants** — volumes via the divergence theorem,
NDC depth ranges, struct sizes matching WGSL, topology validity — not data
shapes. There is deliberately no JS test runner: logic lives in Rust so
`pnpm test:core` covers it.

## Supply-chain hardening

Installs are guarded, and the guards are **pnpm** guards: a 3-day publication
quarantine (`minimumReleaseAge`), an allowlist for dependency build scripts
(`onlyBuiltDependencies`), and lockfile pinning. They live in
`pnpm-workspace.yaml`, in camelCase — **not** in `.npmrc`, which pnpm does not
read them from; both files carry a note explaining why, because a misplaced key
there fails silently and open.

`npx` and `pnpm dlx` read **none** of the three. Do not use them; see
`AGENTS.md` ("Never `npx`, `pnpm dlx`, or `npm install <pkg>`") for the incident
that made this a hard rule. Run `pnpm verify:supply-chain` after touching either
config file — verify by running it, never by reading it.

## Viewport controls

| Input                      | Action                                  |
| -------------------------- | --------------------------------------- |
| Drag                       | Orbit                                   |
| Middle-drag / Shift+drag   | Pan                                     |
| Wheel                      | Zoom                                    |
| Click                      | Select (Shift adds, Ctrl/Cmd removes)   |
| Drag on empty space        | Marquee select                          |
| Right-click                | Repeat the last command                 |

| Key                        | Action                                  |
| -------------------------- | --------------------------------------- |
| Type a command name        | Run it — `Tab` completes, `↑`/`↓` recall |
| `Enter`                    | Repeat the last command when idle       |
| `Esc`                      | Cancel the running command, then clear  |
| `Delete`                   | Delete the selection                    |
| `Ctrl`/`Cmd`+`Z`           | Undo                                    |
| `Ctrl`/`Cmd`+`Shift`+`Z`, `Ctrl`+`Y` | Redo                          |
| `Ctrl`/`Cmd`+`S`           | Save                                    |

The toolbar toggles perspective/orthographic and offers standard view presets —
orthographic plan and elevation views are the main reason both projections
exist.

## Parallel development

Multiple agents work this repo concurrently, so work is claimed before it is
started:

```sh
./scripts/task.sh status     # the board
./scripts/task.sh next       # what is claimable right now
```

[`AGENTS.md`](./AGENTS.md) is the authoritative process document and
[`PLAN.md`](./PLAN.md) holds the roadmap and decision log. Read `AGENTS.md`
before contributing — the invariants above are non-negotiable, and violating
one requires a recorded decision.

## Adding UI components

The existing components under `src/lib/components/ui/` came from
[shadcn-svelte](https://shadcn-svelte.com); `components.json` holds the
registry and alias config. The CLI itself is **not** a dependency of this repo,
and the usual `pnpm dlx shadcn-svelte@latest add …` invocation is forbidden here
(see "Supply-chain hardening" above) — `dlx` bypasses every install guard.

So adding a component is a deliberate decision, not a routine command: either
add the CLI to `devDependencies` so the lockfile and quarantine cover it, or
vendor the component source by hand. Ask first; do not reach for `dlx`.

Base color is `zinc`; the tokens in `src/app.css` were generated from the
official registry (`registry/colors/zinc.json`) so the palette matches upstream
exactly.

## License

Private / unlicensed.
