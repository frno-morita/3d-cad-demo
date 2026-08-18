### TOOL-505 -- Persist arc carrier codec arm: put_curve refuses Curve::Arc (SaveError::ReservedCurve, tag 1 reserved) and take_curve refuses it back, so a document carrying an arc-edged solid CANNOT SAVE -- measured by TOOL-447's replay fixture, whose .aurora half is line-only for exactly this. The arc-unreserving chain (TOOL-478's ladder) needs the codec arm or arc geometry is session-only: encode center/radius/frame/angles under tag 1, cross-check decode against Arc::new's own refusals, and extend replay_determinism.rs's encode to cover it under the pinned-trig guarantee

Filed by zenith.20260818-080507-e15 on 2026-08-18 via `task.sh file` (TOOL-98),
from the refusal TOOL-447's fixture hit live.

**The evidence.** `crate/src/persist/topo.rs#fn put_curve` writes tag 0 +
two `DVec3`s for `Curve::Line` and answers `Curve::Arc` with
`Err(SaveError::ReservedCurve)`; `crate/src/persist/topo.rs#fn take_curve`
refuses tag 1 back (`LoadError::ReservedCurve`). Hit live on 2026-08-18:
TOOL-447's replay fixture built the transform.rs quarter-arc segment and
`persist::encode` refused the whole document — the fixture now encodes
BEFORE the arc is added and says why in its comments. Consequence: the
moment any producer un-reserves curved edges (TOOL-478's chain), every
document that uses them silently loses save/load — the canonical-diff
machinery (`canonical_bodies`, whose `Refused(SaveError)` arm already
names this) refuses with it.

**What done looks like.** Tag 1 carries an arc: center (`DVec3`), radius,
the orthonormalised frame (`x_axis`, `y_axis` — the normal is derived, per
`Arc`'s own representation), and `angles: (f64, f64)` — raw IEEE doubles
like every coordinate in the codec, hostile-input discipline like every
`take_*` (finite checks, `Arc::new`'s own refusals as the arbiter so a
file cannot smuggle in a frame `Arc::new` would reject). Round-trip
property test beside the existing curve ones; `crate/tests/
replay_determinism.rs`'s encode half extends to carry the arc segment
(delete its "encode before the arc" split and the scope note in its module
doc — both name this row's gap). Schema versioning per the codec's own
rules (a new tag under the existing chunk needs no version bump if old
readers refuse unknown tags loudly — read `Part::Curve`'s contract before
deciding).

**What it must not do.** Not before TOOL-421/TOOL-425 land (dep-ordered:
both own this file today) and pointless before TOOL-478 mints producers —
the deps say so. Do not store the derived normal (two representations of
one frame — georef.rs's "one representation too many" rule). Do not accept
on decode anything `Arc::new` refuses (sweep ≤ 0, > TAU, non-finite,
degenerate radius): the constructor is the single arbiter, exactly as
`take_curve` for lines trusts `Line3`'s shape. No pcurve arm here — the 2D
arc pcurve is carrier.rs's own reserved extension with its own row when it
comes.

**The extension it leaves room for (D12).** With the codec arm in, the
replay-determinism contract (TOOL-447) covers arc documents end to end —
`arc::pinned` guarantees the bits, this row lets them reach the file; the
named consumer is TOOL-478's acceptance matrix, which needs saved fixtures
to round-trip.
