### TOOL-24 — the shader gate's last blind half: `@group`/`@binding` and vertex formats (D31, promoted from `IDEA-27`, 2026-08-07) — done 2026-08-08

**The evidence is a sentence in the gate's own header.**
`crate-wasm/tests/shaders.rs` lists four failure classes it covers and then names the
one it does not: *"`renderer.rs` and `scene.rs` are `#[cfg(target_arch =
"wasm32")]`, so the `wgpu::VertexBufferLayout` and the bind group layouts cannot
be read from here. […] The `@group` / `@binding` indices and the
`vertex_attr_array!` formats remain unchecked."* So a `@group(1)` written where
the pipeline binds group 0, or a `Float32x4` declared for a `vec3<f32>` input,
passes `cargo test`, `clippy -D warnings`, `cargo fmt --check`, the wasm32 check,
both CI jobs, and every one of `TOOL-6` / `TOOL-12` / `TOOL-18` / `TOOL-23` — and
first appears as a blank canvas with a console message no gate reads. That is
precisely the failure `TOOL-6` exists to prevent, surviving in the half `TOOL-6`
could not reach.

**It is not hypothetical drift, because the table is already written down twice
and compared never.** The doc line above `crate/src/uniforms.rs#pub struct Globals`
stated the group index as **prose** in the pure module — *"Bound at group 0."*,
until point 1 below replaced it with the value. The same index is spelled
again as a `wgpu` value in `crate-wasm/src/renderer.rs#label: Some("aurora-globals-layout")`
and a third time in each of the three shaders, all of which declare
`@group(0) @binding(0)` for `globals` and `@group(1) @binding(0)` for `object`.
Three copies, one of them a comment, and nothing in the repo puts any two of them
side by side.

**Ground truth as of 2026-08-07**, so the first pass has something to assert
against rather than derive:

| Table | Where it is now | Value |
| --- | --- | --- |
| Globals bind group | `uniforms.rs` prose + `renderer.rs` descriptor + 3 shaders | group 0, binding 0 |
| ObjectData bind group | `renderer.rs` descriptor + 3 shaders | group 1, binding 0 |
| Mesh vertex buffer | `crate-wasm/src/scene.rs#pub fn vertex_layout` | `Float32x3, Float32x3, Float32x3` over `geometry::Vertex` |
| Overlay vertex buffer | `crate-wasm/src/renderer.rs#fn overlay_vertex_layout` | `Float32x3, Float32x4` over `geometry::LineVertex` |

`mesh.wgsl` and `grid.wgsl` take the three-attribute form; `overlay.wgsl` takes
the two-attribute one. The mesh and overlay layouts live in **different files** —
`renderer.rs` says why at `crate-wasm/src/renderer.rs#/// It lives here rather than beside` — which is
what makes `scene.rs` part of this row's file set rather than an intrusion.

**Move data, not `wgpu`.** Non-negotiable invariant 1 forbids `uniforms.rs`
naming `wgpu` in any form, `cfg_attr` included (`TOOL-12` made that a test).
So the table moves as **plain data** — a group index, a binding index, and a
per-location vertex format drawn from an enum this crate declares — and
`renderer.rs` / `scene.rs` *build* the `wgpu::BindGroupLayoutDescriptor` and
`wgpu::VertexBufferLayout` from it. `uniforms.rs` is the right home and needs no
new module: it is already the pure description of what the GPU sees, already
`Pod`, and `shaders.rs` already compares WGSL member offsets against
`uniforms::Globals` and `uniforms::ObjectData`, so the second half of every
assertion is imported there today.

**The consumer half is not optional.** A table that `renderer.rs` does not read
is exactly the defect `TOOL-18` closed, one level in: the gate would then compare
the WGSL against a declaration nothing binds and report green. `renderer.rs` and
`scene.rs` must construct their descriptors *from* the table, or this row has
made the problem worse.

**Why it is a row at all, and why now.** `IDEA-27` said closing this "means the
layout tables moving to a pure module, which only `GATE`/`2.1`/`2.3` may do", and
that premise is **spent**: `D31` (settling `IDEA-79`) established that
declaration is not exclusive — a nearer row may co-declare a file a farther row
also names, gated by `task.sh lint`'s existing requirement of a dependency path
between co-declarers. This is the second promotion `D31` unblocked, after
`IDEA-52` → `TOOL-17`. Ordering, all of it forced by file overlap and all of it
also the right sequence on the merits:

- **behind `0.7a`** (`uniforms.rs`, and it folds the render origin *into*
  `Globals::new` — the same "move it where the host can test it" move),
- **behind `2.1`** (its brief is "must resolve the dense uniform-slot mapping in
  `renderer.rs`", which is the object bind group this row tables),
- **behind `2.2`** (`scene.rs`),
- **behind `TOOL-18`** (`crate-wasm/tests/shaders.rs`; it also carved this row out by
  name — *"NOT the `@group`/`@binding` gap (`IDEA-27`)"* — so the residue was
  deliberate),
- **ahead of `2.3`, `4.1` and `SETUP-3`**, which gained a dependency on this row
  when it was filed, so that every later pipeline is written against the table
  rather than beside it.

**What done looks like.**

1. `uniforms.rs` declares the bind-group indices and both vertex-attribute
   tables as pure data, with the "Bound at group 0" prose replaced by the value
   it was describing.
2. `renderer.rs` and `scene.rs` construct every `BindGroupLayoutDescriptor` and
   `VertexBufferLayout` from that data — no literal `0`/`1` group index and no
   `vertex_attr_array!` format left written out at a call site.
3. `shaders.rs` asserts, for each shader a pipeline uses, that every
   `@group`/`@binding` pair and every `@location` format in the WGSL matches the
   table. The `naga` module is already parsed there; this reads its global
   variables and entry-point inputs rather than adding a dependency.
4. A synthetic **failing** fixture per direction — a wrong group index and a
   wrong vertex format — because a guard that has never once failed is how
   `TOOL-2` first shipped broken, and `TOOL-18` and `TOOL-23` both wrote theirs
   for this reason.

**Out of scope.** The pipeline-reachability gap (`IDEA-99`, open — a shader that
is `include_str!`'d and turned into a module but handed to no `create_pipeline`
still pairs clean) is one level further in and stays open. So does a new file
under `crate/tests`, which is `SETUP-3`'s. Do not widen `uniforms.rs` into a
general GPU-constants module: two bind groups and two vertex tables, named.

**Shipped 2026-08-08 (`corona.20260808-161013-a5f`), all four points, with three
decisions worth the next reader's time.**

*The table.* `crate/src/uniforms.rs#pub const UNIFORM_BLOCKS` pairs a WGSL struct
**name** with a `BindSlot`, and `crate/src/uniforms.rs#pub const MESH_VERTEX_LAYOUT` /
`OVERLAY_VERTEX_LAYOUT` pair a `location` and a `VertexFormat` with an `offset`
taken from `offset_of!`. Only the **formats** are hand-written — offsets and
strides derive from the Rust structs — so only the formats can drift, and
`crate/src/uniforms.rs#fn packing_findings` is what checks them: it requires
*exact* packing against the stride, which is legitimate only because both vertex
structs are `#[repr(C)]` all-f32 and so cannot acquire padding while invariant 2
holds. `BIND_GROUP_COUNT` is **derived** from the block list in a `const` block;
a literal would have been the third copy this row exists to delete.

*`VertexFormat` has two variants, not the f32 family.* Invariant 2 puts f32 at
this boundary and the gate already refuses a non-f32 vertex input, so `Float32`
and `Float32x2` would be code for nobody. D12 does not ask for them: adding an
enum variant is backwards-compatible, so there is nothing to reserve. The
`match` in `crate-wasm/src/scene.rs#pub const fn vertex_attributes` is exhaustive by
hand precisely so that adding one is a build failure rather than a fallback.

*The consumer half is the part to keep honest.* `scene.rs` gained a
`const fn` that translates a table into the `'static` attribute array a
`VertexBufferLayout` borrows, and `renderer.rs` uses the same one for the
overlay buffer; the pipeline layout's list is now **filled by index** from
`slot.group` rather than written in order, because that list is positional and a
swapped pair of literals compiled fine. Every `set_bind_group` takes its group
from the table.

*What the gate can and cannot see.* `crate-wasm/tests/shaders.rs` now has six failure
classes; classes 5 and 6 are new. The bind check runs **one direction** — every
binding a shader declares must be in the table with the same struct type; a
shader need not use every group — so an overlay-only shader added later stays
clean without being told to bind a uniform it does not read. Anti-vacuity is a
count, not a boolean: 6 bound resources and 8 vertex attributes across the three
shaders. Beside the two synthetic fixtures the row asked for there is a third
test that mutates the **real** `mesh.wgsl` text in memory and requires the
finding, since a fixture proves the comparison works and not that the gate is
pointed at the tree. The one link no assertion covers is that `renderer.rs` and
`scene.rs` genuinely build from the table; that is held by construction and by
`crate/tests/purity.rs`, and it is stated in the test file's header rather than
left implied.

