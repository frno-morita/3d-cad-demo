### TOOL-18 — pair every shader with the pipeline that uses it (promoted from `IDEA-28`, done 2026-08-07)

**The evidence, and it is stated in the file itself.**
`crate-wasm/tests/shaders.rs` ends its module docs with the property that makes this
possible: *"Shaders are discovered by reading the directory, not from a list, so
a new `.wgsl` file is covered the moment it is added."* That is the right design
for `TOOL-6`'s three failure classes and it is exactly what makes the fourth one
invisible — the directory says which shaders **exist**, and nothing in the repo
says which shaders are **used**. `renderer.rs` names three by hand
(`crate-wasm/src/renderer.rs#include_str!("shaders/mesh.wgsl")`, `grid.wgsl`,
`overlay.wgsl`), and the two lists are never compared. A shader renamed on one
side, or left behind by a deleted pipeline, is parsed, validated and
layout-checked on every `done` for the rest of the project's life while no
pipeline can reach it.

**One thing worse than `IDEA-28` claimed, found while re-checking it.** The
orphan does not merely go unnoticed — it is actively **mis-verified**.
`crate-wasm/tests/shaders.rs#fn bound_vertex_layout` (then an inline `match`, moved
to its own function by `TOOL-24`) selects the expected vertex buffer by file
name, and carried a `_` fallback arm to `geometry::Vertex`, so any shader that
was not literally `overlay.wgsl` was asserted to match the mesh vertex struct. A new orphan therefore reports
**green** against a buffer nothing binds, rather than being skipped. The gate
says more than it knows.

**Why it is claimable now, and why here.** `crate-wasm/tests/shaders.rs` is declared
by `TOOL-6`, which is **done**, and by `SETUP-3`'s `crate/tests` directory in
wave 8. Under **D31** a nearer row may co-declare it provided a dependency path
orders the pair, so `TOOL-18` depends on `TOOL-6` and `SETUP-3` gained a
dependency on `TOOL-18` when this row was filed — the same arrangement `TOOL-17`
used for `ci.yml`. This is the promotion `IDEA-79`'s settlement predicted would
become possible: it named `IDEA-28` as one of three rows that "still need a
co-declaring row", and this is that row.

**The scan must be textual, and that is not a shortcut.** `crate/src/lib.rs`
declares `mod renderer;` under `#[cfg(target_arch = "wasm32")]` and **without**
`pub`, so an integration test cannot link it, reflect over it, or read a
constant out of it on any target. Reading the source as a string and matching
`include_str!("shaders/…")` is the only route from a host test, and
`shaders.rs` already reads files from disk through
`crate-wasm/tests/shaders.rs#CARGO_MANIFEST_DIR`, so this adds no new capability and
no dependency.

**What done looks like.**

1. The set of `*.wgsl` under `src/shaders` and the set of paths `renderer.rs`
   passes to `include_str!` are compared and must be **equal in both
   directions**. An orphan shader and a missing shader are different failures
   and must report differently — the second is a compile error today, so the
   test exists for the first, but asserting only one direction re-creates this
   row one level up.
2. The pairing is a **pure function of `(directory listing, source text)`**,
   tested with synthetic inputs that make each direction fail. All three
   shaders are paired today, so a test written only against the real files
   passes on arrival and would pass just as well if it compared nothing — which
   is precisely how `TOOL-2` first shipped, and why `shader_sources` carries its
   own anti-vacuity assert.
3. The `_` fallback arm above is either narrowed to the file names the pairing
   now knows are real, or left alone with a comment saying why the pairing makes
   it safe. Do not leave it undiscussed: it is the reason the defect reports
   green rather than silent.

**What it must not do.**

- **Not the `@group` / `@binding` gap.** That is `IDEA-27`, it is a different
  defect, and closing it needs the bind-group layout tables moved into a pure
  module — `renderer.rs` and `scene.rs` surgery this row does not own.
- **No new script and no new dependency.** `crate-wasm/tests/shaders.rs` already
  reads the directory; `naga` is already the only dev-dependency and this check
  does not need it.
- **Do not edit `renderer.rs`.** It is read as text, never modified. If the
  `include_str!` calls turn out to be unmatchable by a simple scan, say so and
  report — do not reshape a file owned by `SETUP-3` to suit a test.

**Room left (D12).** The extension already on the roadmap is a **fourth
pipeline**: `4.1` draws the gumball and `IDEA-19` argues overlay lines need quad
expansion, either of which adds a `.wgsl`. Keying the pairing on the
`include_str!` set rather than on a hardcoded list of three means such a shader
is picked up with no edit here, which is the same property `TOOL-6` chose when
it read the directory instead of a list.

