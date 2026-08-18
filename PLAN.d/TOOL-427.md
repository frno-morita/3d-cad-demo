### TOOL-427 -- transform_solid on heightfield solids: verbatim pcurve copy is wrong under quarter turns and move_element never re-validates -- a horizontal Move of terrain corrupts the document silently (measured) … done 2026-08-18

Filed by tromso.20260817-203731-24a on 2026-08-17 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** Measured 2026-08-17 (TOOL-369's probe), two failures with
different roots:

1. **Quarter turn: pcurves.** `crate/src/kernel/ops/transform.rs`'s module
   header argues "Pcurves need no arithmetic, and that is a property of
   `Plane`" and claims the first non-affine-natural surface "will also need a
   `Surface` variant that does not exist yet". `Heightfield` falsifies the
   premise: its parameterisation is origin-anchored, so it is preserved under
   pure translation but NOT under the quarter/half turns
   `try_transform_grid` accepts (the grid transposes/re-anchors; the correct
   pcurve is the OLD parameter remapped, e.g. `(u, v) → (W − u, D − v)` under
   a half turn). A quarter-turned terrain solid reports `PCurveOffEdge`
   1.0-2.3 m on every top edge. (The probe also saw `LoopOffSurface` ~3.0 m
   there, which is TOOL-426's projection defect at the rotated origin, not a
   second transform bug.)
2. **No re-validate at the tool.** `crate/src/command/tools/transform.rs#fn
   move_element` re-points the element straight after `transform_solid` with
   no `validate_solid` on the image. Combined with TOOL-426 (projection
   breaks off-origin), a plain horizontal **Move of an imported or seeded
   terrain `Site` corrupts the document silently today** — D88 explicitly
   accepted "gumball/Move can edit the imported terrain like any authored
   solid", so the path is user-reachable from the gumball and the Move tool.

**What done looks like.** After TOOL-426 lands: a heightfield-faced solid
moved by `transform_solid` under every motion `try_transform_grid` accepts
(translation, quarter turns, half turn, vertical scale) passes
`validate_solid` clean, with pcurves remapped (a `PCurve::try_transform`
beside `Surface::try_transform` in carrier.rs is the module header's own
named shape — coordinate with TOOL-426's owner if it lands there) or the
non-translation motions refused for heightfield faces, typed. A test at the
op level pins whichever is chosen. The module header's falsified premise is
rewritten. Whether `move_element` gains a re-validate (or the op's own
guarantee is argued sufficient once repaired) is this row's decision to
record.

**What it must not do.** Do not edit `crate/src/kernel/topo/carrier.rs`
under this row (TOOL-426 owns the projection fix; if the pcurve remap lands
as `PCurve::try_transform` there, order the edit through that row or extend
it). Do not widen into the import boundary (TOOL-428). `Mirrored` stays
refused (recorded reservation).

**The extension it leaves room for (D12).** Arbitrary-angle terrain rotation
(beyond the axis-snapped turns `try_transform_grid` accepts) would need grid
resampling — a different operation with a stated tolerance cost; refusing it
today, typed, keeps that door open unchanged.
