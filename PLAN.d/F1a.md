### F1a — a CPlane survives a save (filed 2026-08-08, done 2026-08-08)

**Evidence.** `F1` has to write an element's frame and read it back
unchanged: `crate/src/model/element.rs#pub const fn from_frame` stores a
whole `CPlane`, and PERSISTENCE.md §4.3.4 requires `decode(encode(s)) == s`.
The only public way to rebuild one is `crate/src/cplane.rs#pub fn new`,
which re-normalises its inputs (`let x_axis = unit(x_dir)?;`), and
normalisation is not idempotent in f64. Measured 2026-08-08 by the session
that released `F1`, 200 000 random frames each: rebuilding a frame from its
own stored axes through `CPlane::new` came back **changed 188 476 times**,
and through `crate/src/cplane.rs#pub fn from_normal` from its own `z_axis`
163 203 times. The world-aligned case is exact — 0 of 200 000 — which is why
nothing has noticed yet: every placement production code builds today is
`identity()` or a pure translation, from
`crate/src/command/tools/mint.rs#pub fn placement_on`. A rotated frame is one
`Placement::from_frame` call away, and Phase 5's CPlanes are on the roadmap.

**What done looks like.** One `pub(crate)` constructor on `CPlane` taking the
four stored vectors and returning the frame **bit for bit**, or `None`. The
order matters and is the whole point: **validate, then store verbatim.** A
constructor that re-derives `y` from `z × x` to "clean up" its input has
reproduced the defect. Checked, because a decoder is hostile-input parsing
(§4.3.3) and a file claiming a skewed or mirrored frame must be refused, not
loaded into a `CPlane` whose orthonormality the rest of the kernel assumes:
finite origin, three axes of unit length, mutually perpendicular, and
right-handed. Those three comparisons need a band, so the signature takes
`&Tolerance` like every other constructor in the file (invariant 4) — never a
literal. No read-back accessor is needed: `origin()`, `x_axis()`, `y_axis()`
and `z_axis()` are already public. Pin it with a test that pushes the frames
`new` and `from_normal` produce — the sample that measured the drift — through
the new constructor and compares with `==`.

**Must not.** Do not change `CPlane::new`, `from_normal` or
`from_three_points`: normalising is correct for callers handing in user input,
and the arbitrary-axis rule is pinned by tests. Do not make the constructor
`pub` — serialisation is not a licence to publish representation. Do not
touch `crate/src/kernel/tol.rs#pub(crate) fn unit`, which `0.1a` made the one
copy of that rule.

**D12 room.** `F1`'s DOC codec is the first caller; the named others are the
exporters (`F4`–`F6`), which rebuild frames from stored numbers too, and any
later clipboard or xref. This row does **not** cover the same defect in
`crate/src/kernel/geom/arc.rs#pub struct Arc` — see `F1`'s notes below for why
that one is reserved rather than fixed.

