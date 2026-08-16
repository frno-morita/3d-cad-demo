### TOOL-320 -- Pin the two smooth-normal fields together: one cross-module test asserting kernel heightfield_boundary_mesh appendix normals (tess.rs:1995-2010, f64) equal geometry/mod.rs grid_smooth_normal (1083-1111, f32) at shared samples on one steep grid, band ~1e-6 -- the duplication comment says the two must not drift into two shadings of one surface but no test enforces it; compare within the 3.5-ulp f32 quantisation band, NOT bitwise (shared corners reuse the GridMesh production normal, tess.rs:2130-2135)

Filed by evaluator on 2026-08-16 via `task.sh file` (TOOL-98) — the
math-soundness panel's P3 (Tolerance & numerics seat), chair-verified.

**The evidence.** TOOL-231's boundary appendix
(`crate/src/kernel/tess.rs:1871-2178`, landed `2a28a2e`) duplicates the
smooth-normal field in f64 at tess.rs:1995-2010 against the production f32
field `grid_smooth_normal` at `crate/src/geometry/mod.rs:1083-1111`. The two
are formula-identical (central differences, one-sided at the boundary,
`(-dzdx, -dzdy, 1)` normalised), and the duplication comment itself names the
hazard: "the two must not drift into two shadings of one surface"
(tess.rs:1992-1994). But the TOOL-231 tests recompute the expectation
IN-FIXTURE (tess.rs:4716-4755) — pinning the appendix to the fixture's own
recomputation, NOT to geometry/mod.rs's production value. An edit to one
field ships silently in the other. The Tolerance seat's hand computation:
at a 45° plane the two paths are bit-identical (central differences exact,
`dzdx = dzdy = 1` f32-exact, grid step `h` divides out); the worst case
anywhere is the production path's double rounding at 1.19e-7 = 3.47 ulp of a
component (found at dzdx ≈ 1.80), and under stacked half-ulp input drift the
same 3.47-ulp ceiling holds — the z=1 form protects it (components live in
[0.5, 1], ulp pinned near 6e-8 for any slope ≥ 45°, normalisation reuses the
exact divisor). Hygiene, not defect: the divergence is invisible to shading,
but the FORMULA duplication (two stencil tables to edit in sync) is real.

**What done looks like.** One `#[cfg(test)]` in tess.rs (test-only visibility
shim or a `pub(crate)` re-export of `grid_smooth_normal` — claimer's pick)
asserts the appendix's normals equal `geometry/mod.rs`'s production values at
shared samples on one steep grid (slope ≳ 45°), within a band of ~1e-6 — NOT
bitwise, because shared corners reuse the GridMesh's production normal
(tess.rs:2130-2135) while interior vertices take the f64 path, so the pin
must respect the quantisation asymmetry, not deny it.

**What it must not do.** Do not unify the two fields into one shared
implementation: the appendix's f64 evaluation ahead of f32 quantisation at
emission is deliberate (the flat path's own pattern), and a refactor is a
bigger row than the hazard merits. Do not assert bitwise equality — the 3.47
ulp double-rounding ceiling above is legitimate divergence, and a bitwise pin
falsifies it. Do not touch the production field's formula: this row pins, it
does not redesign.

**The extension it leaves room for (D12).** None named — the simpler design
(one cross-module test) wins; a shared helper would be the extension, and
nothing on the roadmap needs it.
