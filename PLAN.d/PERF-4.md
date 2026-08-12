### PERF-4 — split the overlay key, so orbiting does not rebuild what did not move … done 2026-08-12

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

---

## Measured, after — `lyngen.20260812-162305-2b9`, 2026-08-12

**What shipped.** Two keys (`App::overlay_model_key`, `App::overlay_session_key`
over a shared `overlay_shared_digest`), two `OverlayLines` and two `FrameCache`
records on the `Renderer` (`overlay_model` / `overlay_session`), and one buffer
holding both halves — the camera-free one from vertex 0, the camera-dependent one
straight after it. Four draw spans, grouped by pipeline so the frame still
switches pipelines exactly twice and still blends camera-free before
camera-dependent *within* each depth class, which is the order the single
appended buffer produced.

The upload record is keyed on `(key, base)`, not on the key
(`crate-wasm/src/renderer.rs#struct OverlaySpan`): the two halves share a buffer, so a document edit
that changes the wireframe's vertex count moves the camera-dependent half
without changing one of its lines, and unchanged lines at a new offset are still
a copy that is owed. Keying on the key alone would have drawn the gumball from
whatever previously occupied those vertices — the one new failure the shared
buffer introduces, and the reason the offset is in the key rather than in a
comment.

**The measurement.** `renderer.rs` and `wasm_api/draw.rs` are
`#[cfg(target_arch = "wasm32")]`, so an orbit frame cannot run on the host. The
harness re-runs the same producers in the same order, native, release, on this
machine — `Frame::wireframe` + `draw_curves` + `Frame::selection` for the
camera-free half, and the rubber band, `marker_ring` snap marker and
`Gumball::shapes` walk for the camera-dependent one — with both keys computed
every frame, the camera's yaw moving every frame, wireframe on, one solid
selected, 50 ten-point curves. It lives outside the repo
(`/tmp/opencode/perf4`); it is the `what_an_idle_frame_costs` recipe from
`crate/src/geometry/draw.rs` with the camera moving instead of standing still,
so it can be rebuilt from that test in a few minutes.

| boxes | orbit frame CPU before | after | overlay bytes uploaded per orbit frame |
| --- | --- | --- | --- |
| 200 | 516 µs (443–676 over 3 runs) | 2.1 µs | 294 000 B → 4 480 B |
| 1000 | 2.5 ms (2.3–3.0 over 3 runs) | 1.9 µs | 1 369 200 B → 4 480 B |

The "before" column is larger than this brief's filing table (1819 µs at 1000)
because that table timed `OverlayLines::wireframe` alone, while this one times
the whole frame's overlay work — the curves and the selection outline too, and
the camera-dependent half, which runs in both columns. The "after" column *is*
the camera-dependent half plus both keys: it does not grow with the model, which
is the property the D12 note above asks the next screen-space overlay to keep.

At 1000 boxes that is ~15 % of a 16 ms budget returned to every orbit frame in
native CPU time, before wasm32's 1.5–3× factor.

**What did not change.** The depth-tested/on-top split inside `OverlayLines` is
untouched and is still a different axis from this one — each half carries both
depth classes, which is why the buffer holds four spans rather than two. No
stamp moved (`PERF-1`/`PERF-2` unchanged), no producer learned to read a camera,
and the pure crate was not edited: both keys are assembled from the existing
`OverlayKey::new` and `Digest`, and the second `FrameCache` is the same generic
instantiated over a boundary-local type.
