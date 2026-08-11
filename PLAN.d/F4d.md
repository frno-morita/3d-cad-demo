### F4d — one home for the sRGB decode (filed by `F4a`, 2026-08-09) — done 2026-08-11

**Evidence (the state this row was filed against; closed 2026-08-11).** The IEC
61966-2-1 transfer function was in the tree twice, as of `F4a`: a private
`srgb_bytes_to_linear` in `crate/src/geometry/objects.rs` decoded an
element's colour to the f32 the GPU multiplies, and a private `srgb_to_linear`
in `crate/src/persist/export/gltf.rs` decoded the same bytes to
the f64 a `baseColorFactor` carries. Same constants, same knee, same
alpha-is-not-decoded rule, written out twice — the first is private to a module
`F4a` did not own, which is *why* the second exists rather than an oversight.
The consequence is drift with a user-visible shape: correct one copy (or add a
colour space, or fix the knee) and the viewport and the export disagree about
the colour the user picked, which is the one comparison this conversion exists
to survive. `0.2c` and `TOOL-45` are the precedents for treating a
twice-written formula as a row rather than a comment.

**What done looks like.** One decode, called by both — and by the IFC
counterpart `IDEA-179` will need, which is the third consumer already on the
list. `crate/src/model/element.rs` is the suggested home, beside
`crate/src/model/element.rs#pub const fn color_override`, whose doc comment is
where the encoding is *defined* (D51: sRGB colour bytes, linear alpha); the
claimer may choose otherwise, with one hard constraint — **no new top-level
module**, because that means `crate/src/lib.rs`, which is closed until
`SETUP-3`. Keep both call sites' current types: the render mirror wants f32 and
the exporter f64, so the shared function is f64 and the mirror narrows at its
own boundary (invariant 2's habit, though colour is not geometry). The three
pinned points survive as tests wherever the function lands — 0, the 0.04045
knee where an `x^2.2` shortcut is 3.6× too dark, and 1 — and `gltf.rs`'s
material tests keep asserting the exported numbers, so the pin exists at both
ends.

**Must not.** Do not widen this into a `Color` type, a palette, or a resolution
order — that is Phase 7's layered appearance, and `element.rs` already records
that the resolved answer is a *different* function with a different name. Do not
change what any exporter writes: this row moves a function and deletes a copy,
and every colour in every output file is byte-identical afterwards. Do not touch
OBJ or STL (`F4a`'s "must not" stands: `.mtl` is a second file, and STL's colour
byte is a convention with several readings).

**Ordering.** Both dependencies are **file locks, not design ones**: `F1c` owns
`crate/src/persist` wholesale and `PERF-1` owns `crate/src/geometry`, so the dep
edges are what keep two agents out of one directory (`F4a`'s own dep on `F7` was
the same). Nothing about this row needs either piece of work, so if the user
wants the duplication closed sooner, reverse an edge rather than working around
it.

**Dep audit 2026-08-11 (`TOOL-68`).** `PERF-1` **kept** — the paragraph above
is still exactly right: `crate/src/geometry` is shared, so the edge is a file
lock, and no `wasm_api.rs` contention was ever in it. `F1c` and `F4a` (done)
kept for `crate/src/persist`.

**Folded in from `IDEA-185` (triage 2026-08-11).** While holding
`crate/src/model/element.rs`: give `GeometryError`
(`crate/src/model/element.rs#pub enum GeometryError`) an `impl fmt::Display`
beside the enum.
Only `Debug` exists today, so `wasm_api`'s `apply_move` (`4.3`) hardcodes the
user-facing wording of `GeometryError::Derived` instead of forwarding it, and
every future `set_solid`/`explode` caller invents its own sentence — they
will disagree. `ExtrudeError` (`crate/src/kernel/ops/extrude.rs#impl fmt::Display for ExtrudeError`)
and `HistoryError` (`crate/src/command/history.rs#impl fmt::Display for HistoryError`)
are the house pattern.
This fold adds only the impl, plus its host test beside the enum's existing
ones; call sites adopt it as they are next opened. It rides the row's
existing `element.rs` lock — not scope growth beyond that file.

**Shipped 2026-08-11 (`moonbow.20260811-175200-a94`).** The one decode is
`crate/src/model/element.rs#pub fn srgb_bytes_to_linear` — the whole rule, not
just the curve: bytes over 255, the three colour channels through
`crate/src/model/element.rs#fn srgb_to_linear` (private; every consumer holds
bytes), and the alpha scaled and never decoded. The alpha rule was the second
thing written twice, and sharing only the scalar would have left it that way.
`crate/src/geometry/objects.rs#fn linear_color` is now the mirror's narrowing
and nothing else; `crate/src/persist/export/gltf.rs` calls the shared function
directly, since `baseColorFactor` *is* that answer with nothing format-specific
left to wrap. Both copies are gone, and every exported byte is unchanged: the
f32 mirror now narrows an f64 decode, which differs in the last bit of a value
about to be multiplied by a light, and the glTF path was already f64.

The three pinned points moved with the function (`element.rs`, plus a quad test
for the byte scaling, the channel order and the alpha); `gltf.rs` keeps an
end-to-end test, now asserting that what reaches a **file** is exactly the shared
function's answer rather than re-deriving the curve — a copy of the formula in
the test is the same duplication the row closed.

**The third consumer is not IFC.** `IDEA-179` was promoted to `F6c`, which has
landed: `crate/src/persist/export/ifc.rs` writes the stored byte over 255 and
linearises nothing, because `IfcColourRgb` mandates no transfer function — its
own test pins that a copied sRGB decode would be nearly seven times too dark. So
the shared function has two callers, not three, and "does this format carry
linear light?" stays each writer's question to answer. `IDEA-185` shipped as
`impl fmt::Display for GeometryError`, wording the cause and the way out
(`explode`); `wasm_api`'s gumball drag still hardcodes its own sentence and
adopts this when next opened, exactly as the fold says.

