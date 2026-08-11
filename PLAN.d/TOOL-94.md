### TOOL-94 — the screen scale costs four `sin_cos` per candidate

Found while building `TOOL-91`'s snap broad phase, which needs the same
quantity and had to be designed around this cost.

**Evidence** (measured 2026-08-11 in release, in this repo, 2 000 000 calls
with a default-ish `OrbitCamera` and a fixed viewport height):

| what | total | per call |
| --- | --- | --- |
| `OrbitCamera::pixels_per_metre_at` | 74.6 ms | ~37 ns |
| the same arithmetic with `eye`/`forward` hoisted out | 1.9 ms | ~1 ns |
| `pick::ray_point_distance`, for scale | 6.6 ms | ~3.3 ns |

The cause is in the two accessors, not in the formula:

- `crate/src/camera.rs#pub fn eye` computes `pitch.sin_cos()` and
  `yaw.sin_cos()` on every call.
- `crate/src/camera.rs#pub fn forward` is `(self.target - self.eye())
  .normalize_or_zero()` — so it calls `eye()` again *and* normalises.
- `crate/src/camera.rs#pub fn pixels_per_metre_at` calls both under
  `Projection::Perspective`. Four `sin_cos` and a normalise, per call.

Who pays, per pointer move: `crate/src/snap.rs#pub fn best` calls it **once per
candidate**, and a document of any size produces hundreds — it is the dominant
per-candidate cost there, eleven times `ray_point_distance` beside it.
`crate/src/gumball.rs` and `crate/src/command/acquire.rs` call it too, less
often.

**What done looks like.**

1. `pixels_per_metre_at` no longer costs four `sin_cos` and a normalise. One
   `sin_cos` pair is enough for both quantities and the identity is exact:
   with `d = (cp*cy, cp*sy, sp)`, `eye = target + distance * d` and
   `forward = -d` (already unit, so no normalise), whence
   `depth = (p - eye) . forward = distance - (p - target) . d`.
2. **`forward()`'s zero case is preserved or its change is recorded.**
   `normalize_or_zero` returns `DVec3::ZERO` when `target == eye` — i.e. when
   `distance` is `0.0` or non-finite, which the public fields allow even though
   `zoom` clamps to `MIN_DISTANCE`. Returning a unit vector there instead is a
   behaviour change in a function `snap.rs`, `gumball.rs` and `TOOL-91`'s
   broad phase all read; either keep it or state it in the doc comment and
   check the callers.
3. The existing camera tests stay green unchanged — they pin the *values*
   (`perspective_screen_scale_halves_when_depth_doubles`,
   `..._uses_depth_not_euclidean_distance`), which is exactly the invariant a
   rewrite of this arithmetic must not move. Add one that pins the identity
   directly: `forward()` is a unit vector antiparallel to `eye() - target` for
   a spread of yaw/pitch, and `pixels_per_metre_at` agrees with the naive
   `eye`/`forward` expression to a tight margin.
4. `pnpm test:core` and `pnpm lint:core` green.

**What it must not do.** No API change is needed and none is wanted here: a
batch or handle-shaped API (`ScreenScale` held across a candidate loop) would
reach `snap.rs`, `gumball.rs` and `acquire.rs`, none of which this row owns —
if the measurement after the internal fix still justifies one, that is a
second row with those files in it. Do not cache anything on `OrbitCamera`: the
struct is `Clone` with public fields, so a cache has no invalidation point
(`set_projection`, `orbit`, `pan`, `zoom` and a bare field write are all
mutations), which is the same reason `TOOL-91` refused to cache a snap index.
Stay f64 (invariant 2).

**Room left (D12).** The identity above is what a future
`pixels_per_metre_batch`, or a `ViewBasis { eye, forward }` value threaded
through a candidate loop, would be built on: 1 ns against 37 ns says the
remaining 10x is in *hoisting*, not in the trig. Write the internal fix so the
basis is computed in one place, so lifting it into a value later is a move and
not a re-derivation.
