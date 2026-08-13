### TOOL-117 — `Globals::render_origin` has no shader consumer any more — done 2026-08-13

Filed 2026-08-12 by `moonbow.20260812-192903-fbd` while finishing `5.3`, from a
file that row does not own.

**The evidence.** `5.3` made the ground quad carry the active CPlane's frame, so
`crate-wasm/src/shaders/grid.wgsl` now derives its lines and its axis highlight
from a plane-local varying (`plane_position`, the quad's own untransformed
`in.position.xy`) instead of from `render_position + globals.render_origin.xy`.
That was not a preference: world XY of a point on a tilted plane is a
*projection*, so the old expression gives spacing that is not metres on the
plane and collapses to a line on a vertical one.

`grid.wgsl` was the only reader. Three places in `crate/src/uniforms.rs` still
say otherwise, and each is load-bearing prose rather than a passing remark:

* the module header, line ~38: "`render_origin` carries the offset itself, for
  the one consumer that has to undo all of this: `grid.wgsl` draws lines and
  world axes at *model* coordinates, and adds it back";
* the field doc on `Globals::render_origin`, line ~90: "so a shader recovers a
  **model** coordinate as `render_position + render_origin.xyz`";
* the test `the_uploaded_origin_is_the_offset_the_shader_must_add_back`
  (line ~637) — its name, and its comment "`grid.wgsl` computes
  `render_position + render_origin.xyz` and draws its lines and world axes
  there".

**The consequence, which is why this is a row and not a note.** The three
sentences read as a live contract, so the next agent in `uniforms.rs` will
believe `grid.wgsl` adds the offset back — and the natural "fix" on finding that
it does not is to put the add back into the shader, which silently breaks the
grid on every non-world CPlane. `grid.wgsl`'s own header states the change from
its side, but nobody reading `uniforms.rs` is looking at it.

**What done looks like.**

1. The three sites say what is true: the field is uploaded and currently read by
   no shader; `grid.wgsl` derived model coordinates from it until `5.3`.
2. **The field stays.** Removing it would move every offset in `Globals`, and
   `crate-wasm/tests/shaders.rs` compares WGSL member offsets and struct size
   against `offset_of!` for all three shaders, which all declare the block — so
   a removal is a four-file change for a 16-byte saving, and it forecloses the
   next consumer that wants model coordinates (a world-axis overlay, a
   model-space texture). Say *that* at the field, so the next reader does not
   file the removal as an obvious win.
3. The test keeps asserting what it asserts — the uploaded value is exactly
   `RenderOrigin::offset`, and `render + origin` recovers the model point. That
   is a fact about `Globals::new`, and it is still the thing that would break if
   the sign were flipped. Only the name and the comment need to stop naming a
   consumer.
4. `pnpm test:core` and `pnpm lint:core` stay green. Nothing about the upload
   changes, so a red here means a doc edit went into code.

**What it must not do.**

- Do not touch `crate-wasm/src/shaders/*.wgsl` or `crate-wasm/src/renderer.rs`
  — `5.3` owns the shader side and has landed; this row is `uniforms.rs` alone.
- Do not delete the field, and do not reorder `Globals` (see 2 above).
- Do not weaken the test into a tautology while renaming it: the exact-equality
  assertion is deliberate (`for_bounds` snaps to 1024 m, exact in f32), and its
  comment says why.

**The extension it leaves room for (D12).** The next shader that genuinely needs
model coordinates — the roadmap's world-axis overlay, or any texture in model
space — reads the field as it stands. That is the case the field is being kept
for, and naming it in the doc is what stops the following session removing it.
