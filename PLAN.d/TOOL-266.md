### TOOL-266 -- A parametric box's recipe-held footprint curve draws a ghost outline under its own solid and offers a Delete that strands the recipe: the draw/pick/marquee walks draw every live curve, so the curve the recipe's profile resolves against (kept in the document by design, 7.2's codec round-trips it) appears as linework the user never drew. Decide and implement the rule that hides a recipe-held curve from the scene walks -- a predicate beside curve_is_drawn naming 'held by a recipe', so the draw, pick, marquee and Delete walks all agree, exactly as curve_is_drawn is the one predicate those walks share today

Filed by parhelion.20260815-110623-be9 on 2026-08-15 via `task.sh file` (TOOL-98).
Implemented by noctilucent.20260815-142152-8dc on 2026-08-15.

**The evidence.** `Box Parametric=Yes` (`crate/src/command/tools/boxes.rs#fn
commit_parametric`) mints the footprint with `Document::add_curve` and the
element with a `Recipe` whose `ProfileSource::Curve { outer }` names that
curve — the curve stays in the document by design (the boxes.rs module
header: `7.2`'s codec round-trips it, and the recipe's profile resolves
against that arena).
But the three scene walks read the whole arena: `draw_curves`
(`geometry/draw.rs`) walked `document.curves()` filtered only by
`curve_is_drawn`, and the pick (`wasm_api/pointer.rs`, `curve_at`) and
marquee (`marquee_catch`) applied the same lone predicate. So the footprint
drew as dark linework coincident with the base of its own extruded solid —
a ghost the user never drew — and was pickable and marquee-catchable, which
put it in the selection, which is the list `Delete`
(`wasm_api/commands.rs::delete_selection`) removes through
`Document::remove_curve`. Removing it leaves the recipe's profile dangling:
the next `replace_recipe` edit refuses with `RegenError::MissingCurve`, and
`7.2`'s codec loads a recipe whose curve is gone. `Element::explode`
(documented on `element.rs`) is the designed way to make a recipe-held curve
user-drawn linework again, and it clears the recipe — so the hidden curve
was never unreachable *geometry*, it was unreachable *as linework*.

**What done looks like.** A parametric box shows its solid and no outline of
the footprint rectangle beneath it; a click on the footprint's position
selects the solid (or nothing), never the curve; a marquee over it catches
no curve; `Delete` therefore cannot strand the recipe. Landed as
`geometry::draw::scene_curves(document)` — the one filtered list the draw,
pick and marquee walks now share, exactly as `curve_is_drawn` is the one
predicate they share: the held set is collected from
`element.recipe().profile()` once per call, and each walk applies its own
`curve_is_drawn` on top, so the two halves (Site-hidden, recipe-held) stay
independently true. The curve remains in the document: `regen::profile_of`
resolves it, `7.2`'s codec round-trips it, and
`Document::remove_curve`'s contract is untouched. Tests:
`scene_curves_skips_a_recipe_held_curve_and_keeps_the_rest` and
`a_recipe_held_curve_draws_no_ghost_outline_and_offers_no_selection`
(the second selects the held curve by hand — a state no pick can now
produce — and asserts it still draws nothing and highlights nothing, so the
filter is what keeps it off screen rather than the pick walk being the only
door). The files column was widened to
`crate/src/geometry/draw.rs,crate-wasm/src/wasm_api/pointer.rs` at
implementation: the pick and marquee walks live at the boundary, and the
row's own rule — all four walks agree — cannot land from the kernel alone
(invariant 1 forbids the filter reaching back).

**What it must not do.** Not `Document::remove_curve` at mint time, and not
a flag on `DrawnCurve`: the curve must stay a first-class document object
because the recipe resolves against the curve arena and the codec
round-trips it. Not a wider `curve_is_drawn`: that predicate's contract is
"the user can see this linework, per the Site it hangs off" (`TOOL-142`),
and overloading it with recipe-holding would hide the curve from
`curve_bounds` (Zoom Extents), which still must frame the solid's
footprint — `curve_bounds` keeps reading `document.curves()`, deliberately.
Not a change to `Delete` itself: the verb walks the selection, and the
selection can no longer name a held curve — that agreement-by-construction
is the row's design, not a missing guard. `ProfileSource` is single-variant
today; the `map(|ProfileSource::Curve { outer }| outer)` irrefutable-pattern
trick stops compiling the day a second variant lands, which is the intended
reminder to decide whether the new source also hides its carrier.

**The extension it leaves room for (D12).** A *shown* recipe-held curve: the
day the ObjectPanel edits the profile itself (the parametric roadmap `7.x`
is already built around `replace_recipe`), "show the footprint" lands as a
second walk over the same held set with a style of its own (dashed, or the
preview's amber) — not as a change to this filter. The set is the fact "a
recipe holds this curve"; which walks hide behind it is the caller's choice,
so the extension is additive. This is recorded on `scene_curves`' own docs,
which is where the next agent reads it.
