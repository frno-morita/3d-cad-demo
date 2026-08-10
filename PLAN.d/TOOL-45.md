### TOOL-45 — D47's chord bound is written twice (filed by `3.6`, 2026-08-08) — done 2026-08-08

**The evidence.** A private `chord_count` in `crate/src/command/tools/circle.rs`
computed `n = ceil(TAU * sqrt(radius / (8 * b)))`, which is D47's own bound
`n = ceil(span * sqrt(max|r''| / (8 * b)))` specialised to a circle. The
tessellator computes the same thing at `crate/src/kernel/tess.rs#fn segment_count`,
and `3.6` could not call it: it is private, and it takes a `Curve` — a *carrier*,
which a drawing tool does not have, because the drawn circle is a chorded polygon
precisely because no `Surface::Cylinder` exists yet (D17). So the formula that
D47 froze now lives in two files, and the two must agree: the whole point of
chording a drawn circle at `ChordBudget::DEFAULT` is that it matches the arc the
tessellator would draw in its place. A change to one is silent in the other.

**What done looks like.** One public entry point on the budget itself — the
shape suggested by D47's wording is `ChordBudget::segments_for(span, max_der2)`,
returning `Option<usize>` with the same `MAX_SEGMENTS` refusal
`segment_count` already applies — with `segment_count` calling it and
`chord_count` deleted in favour of it. `circle.rs`'s tests that pin the count
(`the_polygon_stays_within_the_chord_budget`, `the_chord_count_is_not_generous`)
must still pass unchanged: they assert the *property*, not the formula, which is
what makes this a safe refactor rather than a rewrite.

**What it must not do.** Do not change the bound, the default, or
`MAX_SEGMENTS` — D47 is settled, and this row is about where the arithmetic
lives. Do not make `Circle` build a kernel `Curve` to reach the existing
signature: that is a carrier the drawing layer has no business constructing, and
it would put `Arc` in a tool that D17 says cannot yet extrude one. Do not widen
this into "the screen-adaptive budget" — that is a different *value*, and
`ChordBudget`'s notes already say it needs no signature change.

**D12 room.** A public `segments_for` is exactly the entry point the
screen-adaptive budget on the roadmap will want, since it takes the budget as an
argument rather than reading a default.

**Shipped 2026-08-08 (`isochasm.20260808-204151-e85`).** The brief's shape,
unchanged: `crate/src/kernel/tess.rs#pub fn segments_for` takes `(span,
max_der2)` on the budget and carries D47's derivation, the `MAX_SEGMENTS`
refusal and a doctest. `segment_count` kept only the part that needs a carrier —
sampling `der2` at `CURVATURE_PROBES` for `max|r''|` — and hands two scalars
over; `chord_count` is gone, and `commit` calls
`ChordBudget::DEFAULT.segments_for(TAU, radius)` directly. The bound, the
default and the ceiling are byte-for-byte D47's: 1062 core tests pass with no
count anywhere changed.

**Two things the brief did not settle.** The `.max(MIN_CORNERS)` clamp stayed in
`circle.rs` rather than moving into `segments_for`: "a chord span needs at least
one chord" is the bound's rule and "a ring needs at least three corners" is the
polygon's, and a tessellator asking for one chord on a straight edge must keep
getting `Some(1)`. And a **behaviour** difference between the two copies had to
be reconciled — `chord_count` compared against the ceiling *before* the cast to
`usize` while `segment_count` casts first and relies on saturation. The
survivor is `segment_count`'s: both refuse the same inputs (a float-to-int cast
saturates rather than wrapping, so any count too large for `usize` lands above
the ceiling), but only the cast-first form also refuses the intermediate that
overflows to `inf`, which no comparison made afterwards can catch.
`a_circle_past_the_chord_budget_is_refused`'s `1e300` case still passes and its
comment now says why.

**On "the tests pass unchanged".** Both count-pinning tests still assert exactly
what they asserted, at the same radii, but `the_chord_count_is_not_generous`
could not keep *calling* a function the row deletes: it now counts corners off
the drawn curve, which tests the call site's specialisation rather than a
helper, and `a_circle_past_the_chord_budget_is_refused` asks the budget directly
at radii too large to draw cheaply. Two new tests in `tess.rs` pin the property
this row exists for — `the_scalar_bound_and_the_carrier_bound_are_one` (the
`(TAU, r)` count equals `segment_count` of the same full circle, for four radii)
and `the_scalar_bound_refuses_what_it_cannot_measure`.

