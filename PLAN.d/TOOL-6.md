### TOOL-6 — nothing in the repo validates WGSL (done 2026-08-06)

Shipped as `crate-wasm/tests/shaders.rs`, four tests. The brief below is kept because
it is the rationale; **the decision it asked for, and what the gate grew beyond
it, are recorded at the end of this section.**

**Evidence.** `0.8` added `crate-wasm/src/shaders/overlay.wgsl`. It is pulled in with
`include_str!` at `crate-wasm/src/renderer.rs#include_str!("shaders/overlay.wgsl")` and handed to
`device.create_shader_module`, which compiles it **in the browser at runtime**.
So a syntax error, a `@location` that does not match the vertex layout, or a
struct field out of order passes `cargo test`, `clippy -D warnings`,
`cargo fmt --check` *and* the wasm32 check — all four legs of `done` — and first
appears as a blank canvas with a console message no gate reads. The same hole
covers `mesh.wgsl` and `grid.wgsl`, which have simply been lucky.

`0.8` validated all three out-of-tree with `naga::front::wgsl::parse_str`
followed by `naga::valid::Validator`, from a throwaway crate outside the
repository, and all three passed. That is not repeatable by the next agent, which
is the point of this row.

**What done looks like.** A gate fails when a shader is broken. Verify it is not
vacuous the way `TOOL-2` did: introduce a deliberate error in a copy of a shader
(a misspelled builtin, a missing semicolon, a `vec3` bound to a `Float32x4`
attribute) and confirm red, then confirm green when reverted.

**The dependency decision is the real content of this task.** `naga` 30.0.0 is
already in `Cargo.lock` — `wgpu` depends on it — so no new *transitive* code
enters the tree either way, but adding it under `[dev-dependencies]` is still a
new declared dependency and `AGENTS.md` requires that decision to be recorded
here by whoever takes the row. The two shapes considered while filing:

- **`crate-wasm/tests/shaders.rs` + `naga` as a dev-dependency.** Runs inside
  `pnpm test:core`, so it is covered by `done` *and* CI, and it is the only
  option that catches a broken shader before the offending agent marks the task
  done. Costs a dev-dependency and a little host build time. Note the host build
  currently does not compile `wgpu` at all (invariant 1 keeps `cargo test` at
  ~1s) — `naga` alone is far cheaper than `wgpu`, but measure it rather than
  assuming, because that ~1s is a stated property of this repo.
- **`scripts/check_shaders.sh` called only from CI.** Keeps `crate/Cargo.toml`
  untouched, but catches nothing until after a push, and a script that builds a
  helper crate on the fly is slower and more fragile than a `#[test]`.

Prefer the first if the timing measurement allows it; record the number either
way. The row owns `crate/Cargo.toml` so that choice is available — that is the
*only* reason it appears in `files`, and it is not licence to touch anything else
in the manifest, least of all the target-gating that invariant 1 depends on.

**What it must not do.** Do not edit any `.wgsl` file, `renderer.rs` or
`scene.rs` — `GATE` and `2.1` are queued on `renderer.rs` and a shader change is
a rendering change, not a tooling one. If validation reveals a real defect in a
shader, report it and file a row; do not fix it here.

#### The dependency decision, decided (2026-08-06, as `keogram`)

**`naga` 30 is now a `[dev-dependencies]` entry of `crate/aurora`, with
`default-features = false, features = ["wgsl-in"]`.** The first shape was taken —
`crate-wasm/tests/shaders.rs` — because the measurement allowed it:

| | clean `cargo test` | warm `cargo test` | `Cargo.lock` |
| --- | --- | --- | --- |
| before | 5.7 s | 0.55 s | — |
| after | 9.5 s | **0.55 s** | **+1 line** |

The warm number is the one the ~1s claim is about, and it did not move; the
`+3.8 s` is one-time per clean target dir. The lock changes by a single line —
one dependency edge — because `naga` and even `codespan-reporting` were already
resolved through `wgpu`, so **no new package enters the tree**. `wgsl-in` alone
is enough: naga's `stderr` and `termcolor` features only change *where* a
diagnostic is written, not its quality, so `emit_to_string` returns the same
span-annotated text without them (naga 30.0.0's `emit_to_string`). Both were
measured and dropped.

**This does not weaken invariant 1.** naga is a WGSL front end, not the GPU
stack: no `wgpu-core`, no `wgpu-hal`, no `wasm-bindgen`. It is reachable only
from `crate/tests/`, nothing in `src/` may import it, and `cargo check --target
wasm32` does not build dev-dependencies, so the wasm leg is untouched (verified,
17.8 s, green). `crate/Cargo.toml` gained exactly one section; the target-gating
was not touched.

**Rejected: `scripts/check_shaders.sh`.** It was never created — do not look for
it. The deciding argument was not fragility but *when* it fires: only `done` can
stop a broken shader before the agent who broke it marks the task complete, and
`done` runs `pnpm test:core`. A CI-only script catches the same defect one push
later, by which time the row says `done`. There is a comment to that effect at
the head of `jobs:` in `ci.yml`, which is the only change that file needed — the
`core` job already runs `pnpm test:core`.

#### What the gate actually checks, and why it is more than `parse_str`

Validation alone covers one of the three failure classes the brief names. The
other two are legal WGSL *and* legal Rust independently, so only a cross-check
finds them. Shaders are discovered by reading `src/shaders/`, not from a list, so
a new `.wgsl` is covered the moment it lands.

1. `every_shader_is_valid_wgsl` — `parse_str` then `Validator` with
   `ValidationFlags::all()` and `Capabilities::default()`. **`default()`, not
   `all()`**: `all()` accepts features the browser will reject, which would make
   the gate laxer than the real compiler.
2. `wgsl_uniform_blocks_match_the_rust_upload_structs` — WGSL member offsets and
   struct `span` against `uniforms::Globals` / `ObjectData` via `offset_of!` and
   `size_of`. These are `Pod` and memcpy'd, so a reordered field silently
   reinterprets every field after it.
3. `wgsl_vertex_inputs_match_the_rust_vertex_structs` — `@location` component
   counts against `geometry::Vertex` / `LineVertex`, with the expectation
   *derived* from `offset_of!` rather than transcribed, so it cannot drift from
   the type it describes.
4. `every_shader_declares_the_entry_points_the_renderer_asks_for` — `vs_main` /
   `fs_main` at the right stage. `renderer.rs` passes those names as strings, so a
   rename validates cleanly and fails at pipeline creation in the browser.

**The known gap, stated so the next agent does not assume otherwise.**
`renderer.rs` and `scene.rs` are `#[cfg(target_arch = "wasm32")]`, so a host test
cannot read the `wgpu::VertexBufferLayout` or the bind group layouts. The Rust
vertex struct stands in for the layout — sound, because both layouts take their
`array_stride` from `size_of` of those same structs — but the
`vertex_attr_array!` *formats* and the `@group`/`@binding` indices are still
unchecked, and one line in `shaders.rs` maps each shader to its vertex struct by
file name. That mapping is the only thing in the file that mirrors `renderer.rs`
instead of being derived from it. Filed as `IDEA-27`.

**Mutation-checked, six ways** (the brief demanded this after `TOOL-2` shipped a
vacuous gate; the standard is the one `0.2` set). Each was applied to a real
shader, confirmed red, then reverted and confirmed green:

| mutation | caught by | still valid WGSL? |
| --- | --- | --- |
| `normalize` -> `normalise` in `mesh.wgsl` | 1 | no |
| `Globals.camera_pos` <-> `light_dir` in `mesh.wgsl` | **2 only** | **yes** |
| `overlay.wgsl` `@location(1) color` `vec4`->`vec3` | 1 and 3 | no |
| `grid.wgsl` `@location(2) color` `vec3`->`vec4` | **3 only** | **yes** |
| `fs_main` -> `fragment_main` in `grid.wgsl` | **4 only** | yes |
| all three `.wgsl` renamed away | anti-vacuity assert | n/a |

The two bold "yes" rows are the whole argument for checks 2 and 3: a reordered
uniform and a widened vertex attribute both **pass `parse_str` and `Validator`**
and would have reached the browser. The last row is the `TOOL-2` lesson made
permanent — `shader_sources` asserts the discovered set is non-empty, because
every test iterates it and a wrong path would turn the gate into a silent no-op.

**No shader defect was found.** All three files pass unmodified, as `0.8`'s
out-of-tree check predicted, so nothing needed reporting under "what it must not
do" — and now that result is reproducible by anyone running `pnpm test:core`.

