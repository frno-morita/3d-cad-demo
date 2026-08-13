### TOOL-132 -- Surface::try_transform gains a heightfield rigid-motion arm: refuse general affines as today, but accept translation, Z-rotation and vertical scale, which preserve the grid exactly -- terrain cannot be moved at all today (promotes IDEA-226); brief in PLAN.d ... done 2026-08-13

Filed by brisingamen.20260813-135545-28b on 2026-08-13 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `crate/src/kernel/topo/carrier.rs` — `Surface::try_transform`
(the `Self::Heightfield(_) => None` arm, ~line 493 since F9a landed): every
transform is refused for a heightfield, including a pure translation. The first
user who nudges imported terrain hits a typed refusal with no path around it.
The comment above the arm already reserves the direction: "the day a move of
terrain is wanted, that row lands the rigid-motion arm and the measurement that
says the grid survived." A rigid motion (translation, rotation about Z, or
vertical scale) preserves the regular grid exactly — origin moves, spacing and
elevations transform trivially — so accepting it is additive, not a rewrite of
the refusal.

**What done looks like.** `Surface::try_transform` on a `Heightfield` returns
`Some` for any transform that decomposes to translation + rotation-about-Z +
uniform XY scale + independent Z scale, with the grid transformed exactly
(origin shifted/rotated, `dx`/`dy` rescaled, heights rescaled in Z) and a test
asserting grid survival (sample-before == sample-after at the transformed
parameters, per the testing conventions: mathematical invariant, not data
shape). General affines — shear, non-uniform XY scale, rotation with a non-Z
axis — still return `None`. Takes `&Tolerance` as the signature already does;
no new variant, no new dependency.

**What it must not do.** Do not accept general affines and resample the grid —
that changes the geometry and is a different row (and a lossy one). Do not
touch the `Plane` arm or `Curve::try_transform`. Do not widen `files:` — the
arm lives in `carrier.rs`; a caller-side convenience (a Move command accepting
terrain) is out of scope here and belongs to the tool rows. TOOL-130 is a dep
(ordering only — same file, F9a's heightfield refinement), not a design input.

**The extension it leaves room for (D12).** Accepting a transform class is
additive where refusing would be breaking (the enum's docs and IDEA-226 both
reserve this): the general-affine survivor — resampling onto a rotated grid —
slots in beside this arm later without reinterpreting it. Rotation about a
non-Z axis is deliberately excluded today: it tilts elevations off the grid's
own vertical, which no `Heightfield` field can hold.
