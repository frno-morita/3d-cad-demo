# Aurora — agent instructions

Architecture 3D drawing tool. Svelte 5 chrome over a Rust/WebGPU core compiled
to WASM. See `PLAN.md` for current progress and the decision log.

## Before writing any code

Multiple agents work this repo in parallel. **Claim a task first** so two agents
never take the same work:

```sh
./scripts/task.sh next            # what is claimable right now
./scripts/task.sh claim <id> me   # atomic; fails if another agent won the race
```

Load the **`task-coordination`** skill for the full workflow. The task graph is
`.aurora/tasks.tsv`; per-task design notes are in `PLAN.md` under the same ID.
If nothing is claimable, ask the user — do not invent work and do not take a
task another agent holds.

## Non-negotiable invariants

Violating any of these requires an explicit decision recorded in `PLAN.md`.

1. **Purity split.** `geometry/`, `camera.rs`, `kernel/`, `model/`, `command/`,
   and all other pure modules carry NO `wgpu` / `wasm-bindgen` / `web-sys`
   dependency. Those deps are target-gated in `crate/Cargo.toml`, and
   `renderer.rs` / `scene.rs` / `wasm_api.rs` are `#[cfg(target_arch = "wasm32")]`.
   This is what keeps `cargo test` running on the host in ~1s without building
   the GPU stack. Protect it.

2. **f64 in the kernel, f32 at the GPU.** All geometry, topology, tolerance and
   camera math is f64 (`glam::DVec3` / `DMat4`). Conversion to f32 happens only
   in `kernel/tess.rs` and at `Globals`/`ObjectData` upload. Never store model
   coordinates as f32.

3. **Model-origin offset.** Coordinates handed to the GPU are relative to a
   document origin offset, so f32 precision holds at site scale.

4. **Tolerance is explicit.** Every kernel algorithm takes `&Tolerance`. No
   global, no default parameter. Tolerant comparison is NOT transitive — do not
   write code that assumes it is.

5. **Z-up, right-handed, 1 unit = 1 metre.** Matching Revit/AutoCAD/Rhino, not
   the Y-up graphics convention. Footprints in XY, extruded along +Z.

6. **The JS layer is thin chrome.** Rust owns the canvas and its own
   `requestAnimationFrame` loop. No per-frame work crosses the JS/WASM boundary.
   Command parsing, tool state machines, and all geometry live in Rust.

7. **Entities are referenced by generational id, not index or `Rc<RefCell<>>`.**
   Arenas snapshot cleanly for undo and serialize without cycles.

## Commands

| Command | Purpose |
| --- | --- |
| `pnpm dev` | Build WASM (dev) + Vite dev server |
| `pnpm build` | Build WASM (release) + production build |
| `pnpm test:core` | `cargo test` — the primary test suite |
| `pnpm typecheck` | `svelte-check` |
| `pnpm lint:core` | `cargo clippy -D warnings` + `cargo fmt --check` |

`~/.cargo/bin` must be on `PATH`.

## Testing conventions

Tests assert **mathematical invariants**, not data shapes — volumes via the
divergence theorem, matrix finiteness, NDC depth ranges, struct sizes matching
WGSL, topology validity. Follow that style. There is deliberately no JS test
runner; keep logic in Rust so `pnpm test:core` covers it.
