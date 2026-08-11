### F6c — colour overrides survive into the IFC (promoted from `IDEA-179`, triage 2026-08-11) — done 2026-08-11

**Evidence.** `Element::color_override`
(`crate/src/model/element.rs#pub const fn color_override`, an
`Option<[u8; 4]>`; D51: sRGB bytes, linear alpha) is the override channel
`F0a` promised the first save would not silently drop.
`crate/src/persist/export/ifc.rs` — the IFC4 Reference View writer (`F6`) —
contains zero style entities (grep `style|colour|color`, 2026-08-11: no
hits), so a colour-coded model opens uniform grey in every IFC viewer. `F4a`
closed exactly this gap for glTF (`crate/src/persist/export/gltf.rs`, whose
module doc records the shape: `baseColorFactor`, one material shared per
distinct colour), and IFC is the flagship BIM interchange, where colour coding carries
discipline and status meaning.

**What done looks like.** Every element with an override styles its shape
representation through the minimal IFC4 chain — `IfcStyledItem` on the
representation item → `IfcSurfaceStyle` → `IfcSurfaceStyleRendering` (or
`IfcSurfaceStyleShading` if Rendering adds nothing over it; both are RV-valid,
the claimer picks) — with one shared style per distinct colour, `F4a`'s dedup
shape. Alpha maps to `Transparency`, and IFC transparency is `1 − alpha`: do
not ship it inverted. Elements without an override get **no** style entity —
viewer-default appearance is today's behaviour and the output stays
byte-identical for unstyled documents. The in-file tests
(`crate/src/persist/export/ifc.rs#mod tests`) grow assertions on the chain
and on the emitted component values over the existing fixtures.

**Colour space — decided here, overridable by evidence.** `IfcColourRgb`
carries 0..1 reals with **no transfer-function mandate** — unlike glTF, whose
spec makes `baseColorFactor` linear, which is why `gltf.rs` converts. Write
`byte / 255` **direct**, no linearisation: it round-trips the value the user
picked in the convention IFC viewers read. Do **not** copy the sRGB→linear
decode a third time — that duplication is `F4d`'s whole row, and `F4d`'s
brief lists "the IFC counterpart" as a possible third consumer; this brief
records why it is not one. If the claimer finds real viewers linearising,
the answer is waiting on `F4d`'s shared home, never a third copy.

**Must not.** No new dependencies; no restructuring of `F6`'s writer beyond
the style additions; no other exporter touched; no palette, layer or
appearance system — Phase 7's layered appearance later resolves *through*
this same styled-item attach point (D12: that is the named extension).

**Ordering.** `deps: F6` (done) — the writer this extends, and the row that
owned `crate/src/persist` when it was built. `ifc.rs` is owned by no open
row, so this is claimable immediately, and it is disjoint from `F4d`
(`element.rs` / `geometry/objects.rs` / `gltf.rs`) by construction.

#### What landed (done 2026-08-11 by `kiruna.20260811-131032-274`)

One file, `crate/src/persist/export/ifc.rs`, no new dependency and no new
option: `Styles` (a `Vec<([u8; 4], SpfId)>`, `F4a`'s palette in the shape this
writer needs) mints one `IfcSurfaceStyle` per **distinct** colour on first use,
and `body` hangs an `IfcStyledItem` on the `IfcPolygonalFaceSet` — the
representation *item*, since `IfcShapeRepresentation` is not one. Four
decisions worth carrying forward:

- **`IfcSurfaceStyleRendering`, not `IfcSurfaceStyleShading`.** In IFC4 the
  supertype carries the same two facts (`SurfaceColour`, `Transparency`), so a
  consumer keyed on the supertype accepts either and one keyed on the subtype
  accepts only the subtype — the strictly wider read for seven `$`s and
  `ReflectanceMethod = .NOTDEFINED.`. `IfcPresentationStyleAssignment` is
  deprecated in IFC4 and is not written; the style sits in
  `IfcStyledItem.Styles` directly.
- **Transparency is `1 − alpha`, and an opaque colour writes `$`** rather than
  `0.0`: the attribute is optional, and `$` is the one spelling no reader can
  invert.
- **No linearisation**, exactly as this brief decided: `byte / 255` straight
  into `IfcColourRgb`. The test that pins it compares the written red against
  its own sRGB decode and asserts the ratio exceeds 6, so a later paste of
  `gltf.rs`'s `srgb_to_linear` fails loudly instead of darkening every export.
- **A colour on a bodiless element mints nothing** — the style is created
  inside the `element.solid()` arm — because `IfcStyledItem` is a style's only
  user and an unattached `IfcSurfaceStyle` is appearance no consumer applies.

Five tests were added (chain wiring, component values, transparency, dedup
across four elements, and the silence of an unpainted document), the arity
table grew its four new entities, and `everything_snapshot` now paints two
elements — one opaque, one at half coverage — so the structural sweeps and the
save/load GlobalId round-trip carry styles too. 1296 tests pass.

**Seam left:** `crate/src/persist/export/mod.rs`'s "Which format to reach for"
table lists what each format carries, and neither the IFC row nor glTF's names
colour — not this row's file to fix (`IDEA-199`).
