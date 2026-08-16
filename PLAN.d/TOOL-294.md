### TOOL-294 -- Wall recipe, single-feature slice: Parametric=Yes mints a derived wall; openings stay authored, manually re-cut

Filed by the 2026-08-16 Innovation evaluation pass (P1 RE-SCOPED after the
kernel referee refuted the original framing; option (a) per the sequencing
referee). Deps: 7.3, TOOL-114, TOOL-280 (the original chair deps) +
TOOL-291/292/293 (shared `persist/doc.rs` / `model/document.rs`).

**The evidence — why the re-scope.** The chair's P1 claimed re-seating hosted
openings and re-running the host cut "inside replace_recipe's all-or-nothing
discipline". REFUTED on two grounds (kernel referee): (1) the discipline spans
exactly ONE element — `crate/src/model/document.rs#fn replace_recipe`'s docs say the multi-feature dependency
graph stays ruled out until the single-feature loop is proven, and
`crate/src/model/regen.rs#fn regenerate` rules out the dependency walk deliberately; (2) re-running the
host cut writes the HOST's solid via `Element::set_solid`, which refuses a
DERIVED element outright (`crate/src/model/element.rs#fn set_solid`, D25's guard doing exactly what
it was built to do). So the honest slice: a wall minted with `Parametric=Yes`
carries a recipe (axis polyline source + Width/Height/Justify as recipe fields —
the second `Operation` variant the codec guard at `crate/src/model/element.rs#fn operation` holds open),
and `replace_recipe` regenerates THE WALL ALONE. Hosted openings stay authored;
re-seating them is the multi-feature row (not filed — see below). Also bounded:
`Parametric=` is WALL-ONLY, parsed in wall.rs — `crate/src/command/tools/mint.rs#fn mint_extrusion` has five tool
callers (wall.rs, opening.rs x2, boxes.rs, extrude_crv.rs) and a
mint-wide option would blow the files column to all of them; `Parametric=Yes`
on a Door makes no sense today anyway. The codec window is OPEN (no recorded
deadline; closes only at a schema bump), so the second variant is additive
bytes — and TOOL-293's stale-comment retirement is this row's dep so the
signposts are true. Opening re-measurement is geometrically honest for straight
walls without a recipe: `crate/src/command/tools/opening.rs` module docs recover the host frame from the
solid's bounding box, `crate/src/command/tools/wall.rs` module docs make the same claim for axis/width.

**What done looks like.** `Wall Parametric=Yes` mints a derived wall carrying
the new recipe; editing axis/Width/Height/Justify through `replace_recipe`
regenerates the wall with `FeatureId` preserved (PersistentNames survive);
openings in the wall are untouched (hosted cuts already executed stay executed);
the three TOOL-158 match sites + the persist arm land together (the compile
guard forces exactly this); wall/mint/opening/boxes tests green with the
wall-only parse.

**What it must not do.** Do NOT re-seat openings or re-run host cuts in this
row — that needs a multi-element atomic transaction the model does not have
(`Document::regenerate_hosted`, deliberately UNFILED until this slice proves
the single-feature wall loop). Do not widen `Parametric=` beyond wall.rs. Do
not weaken D25's derived-geometry guard — the openings question is answered by
a future design, not by punching through `set_solid`.

**The extension it leaves room for (D12).** This row IS the D12 door the
`Recipe` type was held open for; the multi-feature graph (opening recipes
consuming wall faces, atomic host+openings regen) is the named extension that
this slice's proof enables.
