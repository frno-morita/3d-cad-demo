### TOOL-128 -- Topology::signed_volume refines a non-planar face's fan: the chord polygon of a heightfield face is its four corners, so the topological volume of a heightfield-topped solid reads the FLAT-top value while tess.rs's mesh measures the bilinear truth -- two volume answers disagree where validate and tess each pass their own (measured in F9a's fixture: 1.0 vs 1.25 m3). The D12 note at Topology::signed_volume already reserves a per-face refinement step 'the day a curved Surface variant exists'; this is that day. Walk each heightfield face's cells as the fan polygons (the samples are the surface), keeping one shell-local origin ... done 2026-08-13

Filed by ragnarok.20260813-120812-cda on 2026-08-13 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `Topology::signed_volume` (crate/src/kernel/topo/topology.rs)
fans each loop's *corner polygon* (`Topology::loop_polygon`), which for a
heightfield face is its four flat boundary corners — the interior relief the
grid carries is invisible to it. F9a's fixture (a 2×2-cell pyramid grid over
the unit square, centre sample raised to 1.0, base at z = −1) therefore read
**1.0 m³** topologically while `tess.rs`'s mesh — which triangulates the
bilinear grid — measures **1.25 m³** (the box's 1.0 plus the bilinear
`Σ (z₁+z₂+z₃+z₄)/4 · dx·dy = 0.25`). `validate` and `tess` each passed their
own volume path, so the two answers disagreed on a solid both reported healthy.
The D12 note at `signed_volume` already reserved "a refinement step per face
… the day a curved [`Surface`] variant exists"; the heightfield (F9a) is that
variant.

**What done looks like.** A heightfield-carried shell's `solid_volume` agrees
with the mesh's bilinear integral, not with the flat top its corner polygon
describes. Observably: the F9a-shaped fixture in topology.rs's tests reads
**1.25 m³** (was 1.0) to < 1e-12, and a loop shrunk to one grid cell reads the
covered cells alone — the full and shrunk readings differ by exactly the
uncovered cells' 0.25 m³. Both asserted in
`a_heightfield_topped_solid_measures_the_bilinear_volume_not_the_flat_top` and
`a_heightfield_fan_covers_only_the_cells_its_loop_bounds`. Planar faces,
`validate`, and every other volume caller are untouched and stay green.

**What it must not do.** Own only `crate/src/kernel/topo/topology.rs` — no
`carrier.rs` accessor is added (the existing `origin()`/`spacing()`/
`dimensions()`/`elevations()` suffice), and `tess.rs`'s `ring_contains` is
*not* imported (it is tess's private helper; a local signed-angle-sum copy is
kept, per both modules' standing note that a shared predicate moves to `geom`
the day a second consumer needs it). The refinement applies to
`Surface::Heightfield` only; planar faces keep the exact corner fan. One
shell-local origin is kept for the whole shell — per-loop origins would not
telescope and would return a wrong answer (the `0.4h` invariant). f64
throughout (invariant 2); the grid is fanned at its own resolution, never
subdivided further (bilinear interpolation is exact at the samples, so
refining subdivides an interpolant, not terrain).

**The extension it leaves room for (D12).** The refinement is dispatched on
the `Surface` variant, so the *next* non-planar carrier (a smooth B-spline/NURBS
terrain surface, named in `carrier.rs`'s own D12 note) arrives as a second
`if let Surface::…` arm beside the heightfield's, with its own sampling —
the enum absorbs it additively and the per-loop fan below is unchanged. The
shell-local origin is deliberately taken *on the surface* (the grid's first
sample) rather than the boundary's first corner: a boundary fan triangle is
degenerate exactly when the origin lies on the face, and the samples are the
one point set every heightfield face guarantees — the property a future
curved variant must also provide.
