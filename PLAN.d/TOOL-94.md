### TOOL-94 — the screen scale costs four `sin_cos` per candidate — done 2026-08-12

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

---

**Re-measured 2026-08-12 by `zenith.20260812-091845-d74`** (user-ordered
performance evaluation), and one sentence above is now known to be wrong about
*size* while remaining right about everything else. **Read this before claiming;
nothing about the fix changes.**

The per-call figure reproduces: **57.3 ns** here against the 37 ns above (a
different machine, same shipped profile, same order of magnitude), and
`ray_point_distance` beside it is still the cheap one. The identity, the
`normalize_or_zero` caveat and the four numbered done-conditions all stand
exactly as written.

What does not stand is *"it is the dominant per-candidate cost there"* as a claim
about `Snapper::snap`'s budget. It is dominant **per candidate** and a small
share **per query**, because the candidate loop is not where the time goes:

| boxes | `Snapper::snap` per pointer move | the topology walk before the loop |
| --- | --- | --- |
| 200 | 311.0 µs | 241.7 µs (78 %) |
| 1000 | 1416.2 µs | 1229.8 µs (87 %) |

`Snapper::best`'s whole candidate loop — every `pixels_per_metre_at` in it
included — is the remaining 13 % at 1000 objects. `PERF-3` has since removed the
duplicated half of that walk (measured **37 %** off the whole path at 200 and
1000 objects), which raises this row's share of what is left without changing
its absolute value.

**So: still worth doing, still correctly specified, and still parallel-safe** —
it owns `crate/src/camera.rs` and `PERF-3` owned `crate/src/snap.rs`. Just do not
claim it expecting the snap query to get dramatically faster, and do not widen it
to chase the walk when it does not: the walk is `PERF-3`'s brief and the named
extension there (a per-shell bounds cache on `Topology::topology_revision`).
The "Room left (D12)" paragraph above is the part this measurement most
supports — 1 ns against 37 ns says the remaining win is in *hoisting* the basis,
and a `ViewBasis` threaded through a candidate loop is worth more to
`crate/src/gumball.rs` and `crate/src/command/acquire.rs`, which call it outside
any walk at all.

---

**Landed 2026-08-12 by `kelvin.20260812-162551-164`.** A private `ViewBasis`
value (`eye` + `forward`, one `sin_cos` pair, no normalise) now serves
`pixels_per_metre_at`; `eye()`, `forward()` and the basis all derive from one
`orbit_dir()`, and `forward()`'s `normalize_or_zero` cases — zero/non-finite
`distance`, non-finite `target`/`yaw`/`pitch`, and the sign flip a negative
`distance` produced — are kept as an explicit guard (`forward_along`) and pinned
by `a_collapsed_or_non_finite_frame_still_has_no_direction`. No API change.

**Measured here, release profile (`opt-level = "s"`, `lto = true`), idle
machine, 2 000 000 calls** — with `#[inline(never)]` on both sides, which is
what a caller in another module makes:

| variant | per call |
| --- | --- |
| before (two `eye()`, one normalise) | 69.4 ns |
| after (one `ViewBasis`) | **41.1 ns** |
| basis inline, `tan(fov/2)` hoisted | 29.1 ns |
| basis **and** `tan` hoisted out of the loop | 3.6 ns |

Two findings the next agent should not have to re-derive:

1. **The win is only real out of line.** Fully *inlined* into the measuring
   loop, LLVM already CSE'd the duplicated `eye()`, so before and after
   measured identically (42 ns both). The 1.7x above is the out-of-line call.
2. **Nothing hoists the invariant frame by itself.** A loop holding one camera
   fixed and calling the inlined `pixels_per_metre_at` still measured 39.5 ns
   against the 3.6 ns floor — LLVM does not lift the `sin_cos` pair out, so the
   remaining ~10x needs the explicit caller-side hoist the D12 note describes,
   and `tan(fov/2)` (~12 ns of what is left) must ride along with it. Filed as
   `PERF-6`, which owns the caller files this row does not.
