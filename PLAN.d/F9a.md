### F9a — Heightfield `Surface` variant in the B-rep kernel — done 2026-08-13

**Evidence.** `crate/src/kernel/topo/carrier.rs#pub enum Surface` had exactly
one variant, `Plane(Plane)`, so a non-planar face was *not expressible* in the
topology. That was the single hard wall between the application and terrain in
the model. D17 anticipated this row directly: it left the room in two places —
`EdgeUse.pcurve: Option<PCurve>` (`crate/src/kernel/topo/entity.rs#pub struct EdgeUse`, documented on
`crate/src/kernel/topo/entity.rs#EdgeUse::new` as filled by non-planar faces) and `Surface` being an
enum — and recorded the obligation on whoever adds the variant at
`crate/src/kernel/topo/validate.rs#fn check_loop_winding` (the check was exact for every face the
type system permitted *because* only planes existed; a second variant ended
that).

**User direction (2026-08-13).** The user chose the real `Surface` variant
*first*, over a display-only TIN-as-Derived-element shortcut: terrain should
be genuine B-rep geometry, boolean-able and exact, not a rendering
approximation. Take the long view; performance and future-proofing over speed.

**What to build.** A gridded heightfield surface: a regular XY grid of f64
elevations with bilinear (or smoother) interpolation between samples — the
natural carrier for DEM data and the shape a survey/terrain import produces.
Concretely:

- `Surface::Heightfield { ... }` in `carrier.rs`, with the grid, its spacing,
  origin and interpolation defined so `eval`/`normal`/`project` are exact and
  deterministic.
- Tessellation: `kernel/tess.rs` refines the grid adaptively (or at a defined
  chord tolerance) into triangles, respecting the render-origin offset like
  every other face. Large Stockholm grids must not explode the mesh — state
  the refinement policy in the row and test it.
- `EdgeUse::with_pcurve` (`crate/src/kernel/topo/entity.rs#EdgeUse::with_pcurve`) is how boundary
  loops attach: fill pcurves for heightfield faces so loop winding stays
  checkable.
- `validate.rs`: extend `check_loop_winding` for the new carrier, using the
  pcurve form D17 reserved. The check must remain *exact* for planes and
  become exact (or conservatively exact within `&Tolerance`) for heightfields.
- Codec: `persist/topo.rs` serialises the new variant. TOOL-108 owns that file
  too but touches `FaceRole`/id mappings, not the `Surface` codec — if a real
  collision emerges, add a dep in the direction work happens.
- `kernel/ops/*` (extrude/subtract/transform) name `Surface::Plane`; each must
  either handle or *deliberately refuse* a heightfield face. Refusal is
  acceptable per-op where the geometry genuinely cannot sweep/cut yet — but it
  must be a typed refusal, never a panic or a silent drop.

**Done looks like.** A solid with a heightfield top face validates
(`validate_solid == vec![]`), tessellates to a finite mesh whose signed volume
matches the analytic volume within tolerance, round-trips through the topo
codec byte-identically, and `pnpm test:core` + `pnpm lint:core` are green.
Mathematical-invariant tests in the repo's style (volume via divergence,
winding exactness, codec round-trip), not data-shape assertions.

**Must not.** No new Cargo dependency (invariant: kernel is glam + bytemuck +
log) — bilinear interpolation is trivially hand-written. f64 throughout
(invariant 2); the narrowing to f32 happens only in `tess.rs`. Stay within the
five owned files; if `kernel/ops/*` edits become necessary beyond typed
refusals, that is a follow-up row. Do not weaken the plane path: existing
tests must pass unchanged.

**Extension left room for (D12).** A smooth (B-spline/NURBS) terrain surface
as a *third* variant, and pcurve forms beyond `Line` — the enum and the
`Option<PCurve>` slot absorb both additively. Name this in the variant's docs.

**Landed.** `Heightfield` in `crate/src/kernel/topo/carrier.rs#pub struct Heightfield` — a regular
XY grid, bilinear, `(u, v)` *is* model `(x, y)` in metres, exact vertical
projection, lateral-outside refused; `Surface::Heightfield` beside
`Surface::Plane`. Validation: pcurves are the heightfield face's contract
(`Defect::MissingPCurve` joins the table), `check_loop_winding` reads the
pcurve ring's shoelace sign (exact), and `flatten_face_loops` flattens
containment through the recorded pcurves. Tessellation: the grid is the
refinement — every covered cell is two triangles of the surface's own samples,
kept whole when its centre is covered (conservative at boundaries; resampling
to the grid is F9b's import rule). Codec: surface tag 1, `Heightfield::new`
refuses a malformed grid on read, and the round trip is byte-identical.
`kernel/ops`: `subtract` refuses a non-planar face with
`SubtractError::NonPlanarFace`; `extrude` and `transform` needed no arm
(they never read a face's surface). Two files outside the row's set moved by
one line each: `topo/mod.rs` (the re-export) and the `ops` refusals — the
compiler-mandated shape the brief anticipated. Test totals: 1527 lib tests
(7 up), including the done-condition fixture — a heightfield-topped solid that
validates `vec![]`, tessellates to 18 triangles whose signed volume matches
the analytic bilinear volume (1.25 m³), and round-trips the codec.
