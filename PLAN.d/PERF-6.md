### PERF-6 — hoist the view basis out of the candidate loop

Filed by `kelvin.20260812-162551-164` on 2026-08-12, from `TOOL-94`'s own
measurements. `TOOL-94` did the half that fits in `crate/src/camera.rs`; this is
the half that needs a caller, and it is the larger half.

**Evidence** (release profile — `opt-level = "s"`, `lto = true` — idle machine,
2 000 000 calls, `#[inline(never)]` on both sides so the figure is the
out-of-line call a caller in another module actually makes):

| variant | per call |
| --- | --- |
| before `TOOL-94` (two `eye()`, one normalise) | 69.4 ns |
| after `TOOL-94` (one `ViewBasis` inside the call) | 41.1 ns |
| basis inline, `tan(fov/2)` hoisted out of the loop | 29.1 ns |
| **basis and `tan` both hoisted** | **3.6 ns** |

Two measurements that decide the design, and neither is a guess:

- **Nothing hoists the frame by itself.** A loop holding one camera fixed and
  calling the *inlined* `pixels_per_metre_at` still measured **39.5 ns** against
  that 3.6 ns floor. LLVM does not lift the loop-invariant `sin_cos` pair out,
  so an `#[inline]` hint is not the fix and neither is waiting for a better
  optimiser.
- **`tan(fov/2)` is ~12 ns of what is left** (41.1 against 29.1), so a hoist
  that lifts only the basis leaves most of the remainder on the table. Whatever
  value crosses the loop boundary must carry the projection's scale factor too.

Who pays: `crate/src/snap.rs#pub fn best` calls `pixels_per_metre_at` **once per
candidate**, and `Snapper::snap` produces hundreds per pointer move.
`PLAN.d/TOOL-94.md`'s re-measurement puts that loop at ~13 % of the query at
1 000 solids (the topology walk is the rest, and is `PERF-3`'s brief, not this
one) — so the honest claim is ~10x off this loop, not off the pointer move.

**What done looks like.**

1. `crate/src/camera.rs` exposes the frame as a value — the private `ViewBasis`
   (`eye`, `forward`, `depth(point)`) that `TOOL-94` left in place, made public
   and given whatever the caller needs to finish the sum, including the
   projection scale so `tan(fov/2)` is computed once. `pixels_per_metre_at`
   keeps its signature and its meaning, and is implemented over the same value —
   two code paths for one quantity is exactly what `TOOL-94` removed.
2. `Snapper::best` takes the frame once per query and uses it per candidate. The
   ortho branch must stay correct: `pixels_per_metre_at` ignores `point`
   entirely under `Projection::Orthographic`, and the batch value must not
   silently make it depend on depth.
3. The `None` cases survive unchanged and are still checked per candidate: at or
   behind the eye, and the degenerate frame (`forward == DVec3::ZERO`, which
   `crate/src/camera.rs#fn forward_along` keeps for zero/non-finite `distance`,
   non-finite `target`/`yaw`/`pitch`). `snap.rs` currently relies on
   `pixels_per_metre_at` refusing there — see the `a_candidate_behind_the_eye_is_never_a_hit`
   test — and a hoisted frame must not turn a refusal into a wrong number.
4. A measurement in the row's write-up, same shape as the table above: the
   per-candidate cost before and after, and `Snapper::snap` per pointer move at
   200 and 1 000 solids so the claim stays honest about the whole query.
5. `pnpm test:core` and `pnpm lint:core` green.

**What it must not do.** Do not cache the frame on `OrbitCamera`: the struct is
`Clone` with public fields, so a cache has no invalidation point — this is
recorded twice already (`TOOL-91` refused a snap index for the same reason,
`TOOL-94` refused a camera cache). Do not widen to `crate/src/gumball.rs` or
`crate/src/command/acquire.rs`: they call `pixels_per_metre_at` **once** per
frame or per interaction, so the hoist buys them nothing measurable and those
files belong to `0.2c`, `4.4`, `4.7` and `1.10`. Do not chase the topology walk
(`PERF-3`'s named extension, a per-shell bounds cache on
`Topology::topology_revision`). Stay f64 (invariant 2), and keep the camera in
`crate/` pure — no `wgpu`/DOM (invariant 1).

**Room left (D12).** The same public frame is what a future `ViewBasis` in
`crate/src/pick.rs`'s screen-space ranking would take, and what a CPlane-relative
screen scale (Phase 5) would extend with a frame field rather than replace — so
name the type for the view frame it is, not for the one call site that first
needs it.

---

**Landed 2026-08-12 by `kiruna.20260812-164923-e2a`.**

`crate/src/camera.rs#ViewBasis` is public and now carries a third field, `ViewScale` —
`Orthographic { world_height }` or `Perspective { half_fov_tan }` — so
`tan(fov_y / 2)` is taken once per frame and the projection's *dependency
structure* rides along with it, which is what stops a hoisted value from making
the orthographic scale depend on depth. `ViewBasis::pixels_per_metre_at` is the
implementation; `OrbitCamera::pixels_per_metre_at` is one line over it
(`self.view_basis().pixels_per_metre_at(..)`), so there is still exactly one
code path for the quantity and the one-shot callers (`gumball.rs`,
`command/acquire.rs`) are untouched in cost as well as in signature.

`snap.rs` takes one frame per query and reads it per point: `Snapper::best`
derives it and delegates to a private `best_in`, `Snapper::snap` builds the
`CaptureWindow` from the frame and hands the *same* frame to `best_in`, and
`CaptureWindow` now holds a `ViewBasis` instead of a `&OrbitCamera` plus a
separately-taken `forward` — so it lost its lifetime parameter and its second
derivation of the same trig.

**Measured** in a scratch harness outside the repo that path-depends on
`aurora-kernel`, built with the shipped profile (`opt-level = "s"`,
`lto = true`), native, this machine. Seven interleaved runs of the two binaries
(HEAD before / after, alternating order); **medians**, because the machine
drifted ~25 % across the session:

| what | before | after |
| --- | --- | --- |
| `Snapper::best`, **per candidate** (1 200 real candidates from 60 boxes) | 49.5 ns | **8.4 ns** |
| `OrbitCamera::pixels_per_metre_at`, per call (the one-shot callers' path) | 40.9 ns | 39.9 ns |
| `Snapper::snap` per pointer move, 200 solids | 218.4 µs | 200.4 µs |
| `Snapper::snap` per pointer move, 1 000 solids | 1 284.7 µs | 1 141.8 µs |
| `pick::ray_point_distance`, per call — **the control, untouched by this row** | 6.5 ns | 4.7 ns |

Read the table honestly, in three parts:

1. **The candidate loop is 5.9x.** Of the 8.4 ns that remain, ~4.7 ns is the
   `ray_point_distance` in the same loop, which this row does not touch — so the
   screen scale itself went from ~45 ns to ~3.7 ns, which is the 3.6 ns floor
   this brief predicted, reached.
2. **The query is −8 % / −11 %,** and that is the arithmetic working, not a
   disappointment: `TOOL-94`'s re-measurement put the whole candidate loop at
   ~13 % of the query, and 13 % of the query is what was available to remove.
   The other ~87 % is `PERF-3`'s topology walk and its named extension.
3. **The control moved 1.8 ns between binaries** on code neither row touched, so
   treat the two µs rows as carrying ~10 % of build/machine noise. The
   per-candidate row is 6x, far outside it.

Two tests pin the change where it could break rather than where it is fast:
`crate/src/camera.rs#fn a_frame_taken_once_answers_what_the_camera_answers_per_point` asserts
the frame's answer equals the camera's for both projections over degenerate
cameras (zero, infinite and `NaN` orbit parameters), points at and behind the
eye, and degenerate viewports — bitwise, including the eye/forward accessors;
and `crate/src/snap.rs#fn a_hoisted_frame_ranks_exactly_as_a_per_candidate_camera_call_did`
re-ranks a mixed-depth list with the *pre-hoist* loop (a `pixels_per_metre_at`
per candidate) and demands the same hit and the same `distance_px`, bit for bit.
`crate/src/camera.rs#fn a_hoisted_orthographic_scale_still_ignores_the_point` covers the one hazard the
brief names.

**Left for someone else**, deliberately: `gumball.rs` and
`command/acquire.rs` still call the camera method — correct, since they ask once
per frame or per interaction, and the new type is there the day one of them
grows a loop. The public frame is now the seam `pick.rs`'s screen-space ranking
would take, and a Phase 5 CPlane-relative scale extends `ViewScale` rather than
replacing `ViewBasis`.
