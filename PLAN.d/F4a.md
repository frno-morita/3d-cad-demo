### F4a — glTF carries the element's colour (filed by `F4`, 2026-08-08) — done 2026-08-09

**Evidence.** `F4` shipped `crate/src/persist/export/gltf.rs` with no
`materials` array, so every exported object renders in the viewer's default
material. `crate/src/model/element.rs#pub const fn color_override` has existed
since `F0a` (P5) and the document stores it; glTF is the one format on the mesh
roster that can show it, and it is the format whose whole purpose is
visualisation. A user who colours a scene, exports it, and opens it in a viewer
sees uniform grey and has no way to tell that from an export bug.

**What done looks like.** A `materials` array in the JSON, one entry per
*distinct* colour in the document (not per object — a hundred walls of one
colour are one material), and a `material` index on each primitive. Objects with
no override reference no material and keep the default. The conversion is the
substance of the row and is not a file-format question: `color_override` is
non-premultiplied **sRGB** bytes with linear alpha (`element.rs` says so), and
glTF's `pbrMetallicRoughness.baseColorFactor` is **linear** RGBA in 0..1 — so the
sRGB electro-optical transfer function has to be applied per channel, and getting
it wrong is a visible shift nobody attributes to the exporter. Pin the transfer
function with a test at the three points that catch a `powf(2.2)` approximation:
0, the 0.04045 knee, and 1.

**Must not.** Not OBJ and not STL. OBJ's colour lives in a sidecar `.mtl` file,
which makes the export two files and the boundary's problem, and binary STL's
"colour in the attribute byte count" is a convention with at least three
incompatible readings — writing one is writing noise. Do not add a dependency
for the conversion; it is four lines of arithmetic.

**Ordering.** The dependency on `F7` is a file lock, not a design one:
`F5`, `F6` and `F7` all own `crate/src/persist`, which contains this row's file,
and the lint rule that every overlapping pair be ordered by a dependency path is
what keeps two agents out of one directory. Colour in a viewer is worth less
than DXF and IFC, so the tail of that chain is where it belongs.

**Done note (2026-08-09, `poleward`).** One file, as scoped:
`crate/src/persist/export/gltf.rs#fn palette` folds the export walk's colours
into a `Vec` of distinct values — a linear scan, not a map, so the byte-identical
determinism `export/mod.rs` promises survives — and hands each object an
`Option<usize>` that becomes a `material` key on its primitive, or no key at all
when the element pinned nothing (D51's absence, not a stored grey). The colour is
read from the document inside this file rather than added to `ExportObject`,
because neither OBJ nor STL wants the field and `export/mod.rs` is not this row's
to widen. A private `srgb_to_linear` in `crate/src/persist/export/gltf.rs` was
the IEC 61966-2-1 curve in f64 (moved by `F4d` to
`crate/src/model/element.rs#fn srgb_to_linear`, which is where its tests are
now), pinned at 0, the 0.04045 knee and 1 — the knee test also
asserts the two segments meet and that an `x^2.2` shortcut would be 3.6× too
dark. Alpha is scaled and never decoded. Two things the brief did not name and
the format forces: `metallicFactor` is written as `0` because glTF's default is
`1` and a metal with no environment renders near-black — the colour would be in
the file and invisible, which is the symptom the row exists to remove — and
`alphaMode: "BLEND"` appears only below `a = 255`, because the default `OPAQUE`
requires a viewer to *ignore* the alpha it can see written down. An uncoloured
document writes no `materials` key at all, since a defined-but-empty glTF array
is invalid. 1245 tests pass. **Left standing:** the sRGB transfer function was
left in the tree twice — a private `srgb_bytes_to_linear` in
`crate/src/geometry/objects.rs` was the f32 copy the render mirror used, in a
module this row may not edit — filed as `F4d`, and **closed by it on
2026-08-11**: the one decode is now
`crate/src/model/element.rs#pub fn srgb_bytes_to_linear` and this writer calls
it.

