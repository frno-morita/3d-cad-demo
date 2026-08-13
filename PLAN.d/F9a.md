### F9a — Heightfield `Surface` variant in the B-rep kernel

**Evidence.** `crate/src/kernel/topo/carrier.rs:78` — `pub enum Surface` has
exactly one variant, `Plane(Plane)`, so a non-planar face is *not expressible*
in the topology today. That is the single hard wall between the current
application and terrain in the model. D17 anticipated this row directly: it
left the room in two places — `EdgeUse.pcurve: Option<PCurve>`
(`entity.rs:178`, documented at `entity.rs:184-187` as filled by non-planar
faces) and `Surface` being an enum — and recorded the obligation on whoever
adds the variant at `validate.rs:580-584` (`check_loop_winding` is exact for
every face the type system permits *because* only planes exist; a second
variant ends that).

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
- `EdgeUse::with_pcurve` (`entity.rs:197`) is how boundary loops attach: fill
  pcurves for heightfield faces so loop winding stays checkable.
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
