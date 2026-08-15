### TOOL-175 -- Contour labels and index contours: elevation text on contour polylines and every-Nth heavier weight, as additive producers over TOOL-142's extraction -- the D12 extension its brief names; the seam (one ContourChain per level, its level readable off any corner) is not yet named in the shipped code ... done 2026-08-15

Filed by sundog.20260814-103212-390 on 2026-08-14 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `PLAN.d/TOOL-142.md` names this row as its D12 extension
("Labelling (elevation text on contours) and index contours (every 5th
heavier) are additive producers over the same extraction — name the seam
where a weight/label would hang off a contour polyline, build neither").
The seam is real and shipped: `contour_heightfield`
(`crate/src/kernel/ops/contour.rs#pub fn contour_heightfield`) returns one
`ContourChain` per walked chain, each chain carrying exactly one level by
construction (asserted in `assert_on_surface`: every corner of a chain sits
within `2·linear()` of the level read off its first corner). But the seam
is **not named in the code as such**: nothing in `contour.rs`'s header or
on `ContourChain` says "a label producer reads the level off the chain",
so a future agent re-derives it. Filed by the session that ran TOOL-142's
gates (the claiming session hit its context limit before the finishing
ritual could name the seam in code).

**What done looks like.** Two additive producers, both reading the contour
run's output and editing nothing it built. (1) **Index contours**: a
`Contour` option (e.g. `Index=5`) that marks every Nth level's chains as
index, drawn heavier — a weight carried on the `DrawnCurve` (or on the
owner map's value) and honoured by the curve producer in
`crate/src/geometry/draw.rs`, so a 5-interval contour set reads like a
Rhino/AutoCAD topo: light intermediates, heavy index. (2) **Labels**:
elevation text minted beside a picked contour polyline, reading the level
off the chain (the seam), placed in plan. Both producers are additive over
one extraction run — no re-marching. Before either lands, the seam is
named where a claimer reads it: a line in `contour.rs`'s header or on
`ContourChain` stating that one chain == one level and the level is
readable off any corner.

**What it must not do.** Not a re-extraction: both producers consume the
chains `contour_heightfield` already emits; a label or weight that
re-marches the grid is two answers to one question. Not a new curve type:
the weight hangs off the existing `DrawnCurve` or the parentage map
(`curve_owners`), and the label is the app's existing text/path producer —
no `DrawnCurve::Text` variant (that enum's irrefutable-match guard exists
to stop exactly such a silent addition). No smoothing and no NURBS — that
is TOOL-142's own boundary, unchanged. Deps are ordering, not reuse: the
row edits `draw.rs` (TOOL-146's camera LOD, TOOL-149's tiled terrain) and
`commands.rs` (TOOL-153's `Drape`), so it lands after all three; nothing
it does reads their code.

**The extension it leaves room for (D12).** A label style setting (font,
height, decimal places) and an "index contour every N" default are both
additive options on the same producers — name where the style record
would live, build neither. If the label producer ever wants the *nearest*
contour rather than a picked one, that is a pick producer over the same
chains, not a change to the seam.
