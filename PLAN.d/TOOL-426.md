### TOOL-426 -- refine_cell seeds u,v in model coords but evaluates height() in parameters, so projection on a nonzero-origin heightfield lands |origin| off (measured 111.8 m at origin (100,50)) -- unify the frame … done 2026-08-18

Filed by tromso.20260817-203731-24a on 2026-08-17 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `crate/src/kernel/topo/carrier.rs#fn refine_cell` seeds its
iterate in MODEL coordinates — `u = origin.x + (i + tx)·dx` (and the
`umin`/`umax` clamps likewise) — then evaluates the surface as
`DVec3::new(u, v, self.height(u, v))`, where `height`/`cell` read `(u, v)` as
PARAMETERS (the `Surface::subs` convention: point = `origin.xy + (u, v)`).
The two frames cancel only when `origin.x/y == (0, 0)`. Measured 2026-08-17
(TOOL-369's probe): a valid terrain solid built at origin zero, translated by
`(100, 50, 0)` through `transform_solid` — grid, curves and vertices all
correctly at their new places — reports `LoopOffSurface` with distance
111.58-111.80 m ≈ `|(100, 50)|` on every top edge, because
`distance_to_point` gets a converged `(u, v)` in model coords and `subs` then
adds origin AGAIN. `search_nearest_parameter`'s own seed
(`point.x - grid.origin.x`) and box check are in parameter space, correctly —
only the refinement is frame-mixed. TOOL-369 recorded the origin-anchored
convention (D100) and gated every import on it because of exactly this.

**What done looks like.** `refine_cell` runs entirely in parameter space
(seed, clamps, residual `r = subs(u,v) − point` conceptually, return value),
with a test in carrier.rs's own test module projecting onto a heightfield at
a nonzero origin — e.g. origin `(100, 50, z)` — and asserting the foot lands
within `tol.linear()` of the true perpendicular foot. The existing
origin-zero tests stay green (the frames coincide there, so behaviour is
unchanged at zero by construction).

**What it must not do.** Do not change the seeded-cell contract
(`distance_to_point`'s "local to the seeded cell" doc, D12-reserved
global-nearest variant) and do not touch `try_transform_grid` — the grid
re-anchor is correct (verified in the same probe: origin, spacing, samples
all right after translation). This row alone does NOT make off-origin terrain
work: `ops/terrain.rs` builds vertices at ring coordinates raw and mints
pcurves from vertex `(x, y)` (both under the origin-zero convention), and
`ops/transform.rs` copies pcurves verbatim (TOOL-427). Lifting the TOOL-369
import refusal is TOOL-428, ordered behind both.

**The extension it leaves room for (D12).** Nonzero-origin heightfields
becoming first-class topology residents (D100's named extension): this fix is
the enabling half — after it, a translated grid projects true, which is what
TOOL-427's transform repair and TOOL-428's placement build on.
