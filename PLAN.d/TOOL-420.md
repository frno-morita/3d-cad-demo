### TOOL-420 -- Explode over curves (extends explode.rs): a free polyline explodes to its segment polylines (Polyline::segments, one undo record); Site-parented contours and recipe-held footprints refuse by name -- trim.rs's add_curve-parenthood seam stated as policy

Filed by zenith.20260817-192517-ffe on 2026-08-17 (user-ordered: the Explode
roadmap arc). Second of four; deps TOOL-419 (the command this extends and the
shared `tools/mod.rs`).

**The evidence.** A polyline is the one genuinely explodable aggregate in the
model today: `crate/src/model/curve.rs#pub fn segments` yields the
`(DVec3, DVec3)` corner pairs including the closing side, and
`crate/src/model/curve.rs#pub fn segment_count` counts them — the module calls
this "the one definition of what the curve covers". The known seam is
parenthood, named in `crate/src/command/tools/trim.rs`: a T-clean deliberately
refuses to split the crossed wall because `Document::add_curve` parents
nothing, so pieces come back as free curves — "`a second verb` (a `Split` this
engine's pieces serve)". Exploding a FREE polyline loses nothing (it has no
parent); exploding a parented one would: Site-parented contour chains carry
cascade-delete semantics through `crate/src/model/document.rs#pub fn
set_curve_site`, and a recipe-held footprint is not user linework until its
element explodes (TOOL-266, TOOL-419's door).

**What done looks like.** The Explode command (TOOL-419's `explode.rs`) gains
a curve arm: for each selected FREE polyline with more than one segment, mint
one two-point polyline per segment (`n-1` open, `n` closed) via
`crate/src/model/document.rs#pub fn add_curve`, remove the original via
`crate/src/model/document.rs#pub fn remove_curve`, all in ONE undo record
(one `Effect::Model`; the snapshot ring makes multi-mint rollback free). A
single-segment polyline is skipped (exploding it is the identity). A
Site-parented contour chain and a recipe-held footprint REFUSE BY NAME —
each names its parent (the Site element / the holding element) in the refusal
text, so the user learns what to explode or delete first rather than getting
a silent no-op. Mixed selections follow TOOL-419's rule: act on what is
actable, refuse only when nothing is.

**What it must not do.** Do not build curve-to-curve parenthood — that is the
future `Split` verb's model seam (trim.rs names it), and inventing it here
for pieces that need no parent would be speculation. Do not explode arcs —
`DrawnCurve` is a one-variant enum today (`Arc` is reserved, unbuilt). Do not
edit `trim.rs`, `curve.rs` or `document.rs` (reads only; the doors this row
needs are already `pub`) — `tools/mod.rs` is owned for the refusal variant
(ToolError) and the module doc, nothing else.

**The extension it leaves room for (D12).** When `DrawnCurve::Arc` lands, the
per-segment mint gains an arc arm (a polyline-with-arc-segments explodes into
arcs and lines); the dispatch this row writes is per-curve-kind so that is an
addition. When the `Split` verb builds curve parenthood, the refusal for
parented chains can soften into a parent-preserving explode — the refusal
text is the reservation, and it names the verb.
