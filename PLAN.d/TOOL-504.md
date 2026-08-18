### TOOL-504 -- Route the command layer's byte-bearing trig through arc::pinned (TOOL-447's inventory): circle.rs#fn ring mints vertex coordinates via libm atan2/sin/cos, the rotate tool's transform.rs#fn apply builds its matrix via DAffine3::from_axis_angle (libm inside glam -- build from pinned::sin_cos components, the replay_determinism.rs fixture shows the shape), georef.rs#fn with_rotation stores libm sin/cos as the abscissa/ordinate pair -- last-ULP cross-target divergence in every coordinate they mint

Filed by zenith.20260818-080507-e15 on 2026-08-18 via `task.sh file` (TOOL-98),
from TOOL-447's transcendental inventory (its brief holds the full table).

**The evidence.** TOOL-447 pinned the arc carrier's trig
(`crate/src/kernel/geom/arc.rs`'s `pinned` module) but three command/model
sites still mint DOCUMENT BYTES through libm:
`crate/src/command/tools/circle.rs#fn ring` (polygon corners of the Circle
command via `atan2` + per-corner `sin`/`cos`), the rotate tool's
`crate/src/command/tools/transform.rs#fn apply`
(`DAffine3::from_axis_angle` — glam calls libm internally, invisible to a
grep of our sources), and `crate/src/model/georef.rs#fn with_rotation` (the
typed rotation's `cos`/`sin` become the STORED abscissa/ordinate pair).
libm carries no IEEE exact-rounding requirement, so glibc and wasm's
compiled libm legitimately differ in the last ULP — a replayed stream
diverges by bits in every coordinate these mint, which is exactly the class
TOOL-447's contract exists to remove.

**What done looks like.** The three sites evaluate through
`aurora::kernel::geom::arc::pinned` (`pub` for exactly this): `fn ring`
takes its start angle from `pinned::atan2` and its corners from
`pinned::sin_cos`; the rotate tool builds its rotation from
`pinned::sin_cos` components with glam's raw-column constructors — the
shape `crate/tests/replay_determinism.rs` already demonstrates — never
`from_axis_angle`/`from_rotation_z`; `with_rotation` feeds
`pinned::sin_cos` into the stored pair. Each site keeps its exact current
semantics (last-ULP shifts are inside every consumer's tolerance — TOOL-447
measured ≤2 ulp agreement with libm); the replay fixture grows one
assertion per routed site or extends its stream to exercise them
(a Circle-command scene, a Rotate). Existing tests stay green untouched.

**What it must not do.** Do not add trig implementations anywhere — the
kernels live in arc.rs and are consumed, not copied (four private copies is
the TOOL-322 lesson). Do not touch `arc::pinned` itself (TOOL-447 pinned
its evaluation order as a bit contract). Do not re-route DISPLAY-only trig
(camera, gumball, snap previews, export formatting) — no bytes, no
divergence that matters; the inventory in TOOL-447's brief classifies them.
Interactive `atan2` in the rotate tool's angle MEASUREMENT (its other call
site) is replay INPUT, not replayed computation — leave it unless the
replay design says otherwise.

**The extension it leaves room for (D12).** With every byte-bearing site
routed, a wasm CI runner asserting the golden bits certifies whole-document
cross-target replay, not just the arc carrier — the named consumer is the
record/replay harness TOOL-447's brief reserves for CI.
