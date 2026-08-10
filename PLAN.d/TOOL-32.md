### TOOL-32 — `pick.rs` justifies a live design decision with evidence `0.5c` retired (filed by `0.5c`, 2026-08-08) — done 2026-08-08

**The evidence.** Two comments in `crate/src/pick.rs` argue for the scale-free
edge-on test by naming a case that no longer occurs.
`crate/src/pick.rs#fn front_facing` says an absolute determinant epsilon makes any
triangle under ~1e-4 m on a side permanently unpickable, "a real case here, since
tessellating an arc at `Tolerance::linear` produces exactly such slivers", and
`crate/src/pick.rs#fn a_millimetre_sliver_is_still_pickable_head_on` repeats it —
"Arc tessellation at `Tolerance::linear` produces triangles this thin routinely".
Since `0.5c` (**D47**) an arc is refined at `ChordBudget`, 1 mm by default, which
puts ~0.087 m chords on a 1 m quarter-arc and 0.038 m on the quadrant of a 50 mm
fillet. Nothing in the crate tessellates at `Tolerance::linear` any more.

**What done looks like.** The *design* is untouched — `|d . n_hat| <= angular` is
right, and this row exists precisely so that a later reader does not "simplify" it
after finding its stated reason false. The two comments state a case that is
actually reachable (a millimetre-wide mullion face at metre scale is one; a
tessellated arc is not), or say plainly that the guard is defensive, and the test
keeps its 1e-6 scaling with its own justification. Grepping `Tolerance::linear`
in `pick.rs` returns nothing that claims tessellation produces it.

**What it must not do.** Do not change `front_facing`, its tolerance, or any
assertion — this is a false premise under a correct conclusion, and rewriting the
conclusion is a behaviour change nobody has asked for. Do not touch
`kernel/tess.rs` (`0.5c`'s, and done) or `crate/src/gumball.rs` / `crate/src/snap.rs`
(`3.0a`'s): the claim is only in `pick.rs`.

**Shipped (2026-08-08).** Comments only — no code, no tolerance, no assertion
moved. The argument is now stated as arithmetic over sizes the model already
carries: `|det| = 2 * area * |sin|`, so a constant `eps` tests `eps / (2 * area)`,
which at `1e-8` is ~3e-10 rad on a 10 m x 3 m wall panel's triangle and 1e-2 rad
(0.57°) on a millimetre-square detail face — seven orders apart and straddling
`Tolerance::DEFAULT_ANGULAR` in both directions, so the constant is *stricter*
than asked on large triangles and loose on small ones. The ~1e-4 m
total-invisibility endpoint is kept but labelled defensive, since nothing here
was shown to produce such triangles. The retired example is named as retired and
the reader told not to restore it: refinement chords at `ChordBudget`
(~87 mm on a 1 m quarter-arc, ~20 mm on a 50 mm fillet quadrant), and under
`0.5b` a curved edge did not tessellate at all — so the example was never true,
not merely stale. One thing deliberately NOT done: the test's name says
*millimetre* where its triangle is 1e-6 m. It is cited twice as a D24 anchor
(here and in `0.5c`'s section), so renaming it is a PLAN.md edit in another
task's section for a cosmetic gain; instead the comment states the true size,
says the name records the reachable *case*, and warns that raising the scale to
1e-3 makes the regression vacuous (`|det|` becomes 1e-6 and the textbook epsilon
passes).

