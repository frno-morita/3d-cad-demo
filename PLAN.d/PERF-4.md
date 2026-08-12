### PERF-4 — split the overlay key, so orbiting does not rebuild what did not move

Filed 2026-08-12 by `zenith.20260812-091845-d74` from the user-ordered
**performance** evaluation, alongside `PERF-3` (which shipped in that session)
and `PERF-5`. Measured before filing, native, with the repo's shipped profile.

**Evidence.**

`crate-wasm/src/wasm_api/draw.rs#fn overlay_key` digests six [`OrbitCamera`]
fields — `target`, `yaw`, `pitch`, `distance`, `fov_y`, `projection`. One key
covers all five producers, so any camera motion makes
`crate-wasm/src/wasm_api/draw.rs#pub(super) fn rebuild_overlay` re-run every one
of them and `crate-wasm/src/renderer.rs` re-upload the whole overlay buffer.

But only two of the five read a camera:

| producer | reads the camera? |
| --- | --- |
| `draw_wireframe`, `draw_selection` → `crate/src/geometry/draw.rs#fn outline` | **no** — cached meshes, placements, render origin |
| `draw_curves` → `aurora::geometry::draw::draw_curves` | **no** — document, origin, selection |
| `draw_preview` | **yes** — the snap marker is a fixed number of screen pixels |
| `draw_gumball` | **yes** — `world_per_pixel`, `screen_axes` |

Overlay vertices are in **render space, not screen space** — stated at
`crate-wasm/src/wasm_api/draw.rs`'s `draw_preview` doc comment ("`0.8b` settled
that `OverlayLines` does *not* subtract the render origin"), which is exactly why
orbiting does not move them. The three camera-free producers are rebuilt and
re-uploaded 60 times a second for an unchanged picture.

**Measured** — `OverlayLines::wireframe` over cached `MeshData`, N unit boxes,
which is what `outline` costs per rebuild:

| boxes | per rebuild | line vertices |
| --- | --- | --- |
| 50 | 89.0 µs | 2 400 |
| 200 | 358.1 µs | 9 600 |
| 1000 | 1819.2 µs | 48 000 |

At 1000 boxes that is ~11 % of a 16 ms budget in native CPU time, every orbit
frame, plus a `write_buffer` of ~1.5 MB alongside it
(`crate-wasm/src/renderer.rs`'s overlay upload block). wasm32 is typically
1.5–3× slower on this code, so treat it as a lower bound.

Wireframe view is off by default, which bounds today's exposure — but
`draw_selection` runs the *same* `outline` walk for the selection, `draw_curves`
runs unconditionally, and `F7a`'s imported DXF site plan is document curves.

**What done looks like.**

1. Two keys and two records, not one: a **camera-independent** block
   (`draw_wireframe`, `draw_selection`, `draw_curves`) and a **camera-dependent**
   one (`draw_preview`, `draw_gumball`). A camera change re-runs only the second.
2. The overlay buffer is uploaded in two ranges so the unchanged half is not
   re-copied — the depth-tested/on-top split in
   `aurora::geometry::OverlayLines` is a *different* axis and must survive
   unchanged, so this is a second partition, not a repurposing of that one.
3. **The key's completeness property is preserved and still stated.**
   `overlay_key`'s doc comment is explicit that an input left out of it is "an
   overlay frozen on screen while the state behind it moves". Splitting doubles
   the number of places that can be incomplete: each key's doc comment must name
   which producers it covers, and the producer→key assignment must be stated
   where a sixth producer's author will read it.
4. Measure the orbit frame before and after at 200 and 1000 objects with
   wireframe on, and record both numbers in this brief.
5. `pnpm test:core`, `pnpm lint:core`, and `pnpm build:wasm:dev` before
   `pnpm typecheck` (`IDEA-203`) all green.

**What it must not do.**

- **Do not make the producers themselves camera-aware** to "fix" the split. The
  reason three of them are camera-free is `TOOL-56`'s line, which put the frame's
  document-facing logic on the pure side; reaching a camera into
  `crate/src/geometry/draw.rs` would undo that and is not this row's file anyway.
- **Do not cache the overlay lines across a document change.** The stamps
  (`Topology::topology_revision`, `ObjectStore::object_revision`,
  `Document::document_revision`) stay exactly as `PERF-1`/`PERF-2` left them;
  this row partitions the *session* half of the key, not the model half.
- Do not touch `crate-wasm/src/shaders/`. The pipelines are unchanged.

**Ordering note — this row was inserted ahead of `5.3`.** `5.3` (grid follows the
CPlane) owns `crate-wasm/src/renderer.rs` and
`crate-wasm/src/wasm_api/draw.rs` too, and the two changes are independent in
substance, so the dependency edge is pure serialisation and its direction was a
free choice. It went `5.3 → PERF-4` rather than the reverse because `PERF-4` is
available now while `5.3` is blocked behind `5.2 → 5.1`; the opposite edge would
have parked a measured, ready fix behind three unrelated rows. `5.3`'s `deps`
column carries the edge; nothing else of `5.3` was touched.

**Room left (D12).** The camera-dependent block is small and bounded (one marker,
one widget), so it is the natural home for the *next* screen-space overlay the
roadmap names — SmartTrack's inference lines, which `draw_preview`'s doc comment
already reserves room for. Keep that block's rebuild independent of object count
so adding one costs a constant, not a walk.
