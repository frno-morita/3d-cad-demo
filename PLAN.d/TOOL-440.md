### TOOL-440 -- Periodic-face seam convention decision BEFORE Surface::Cylinder lands: seam edge with per-EdgeUse pcurve pair vs split half-patches -- pcurve-on-EdgeUse (0.4) is already the right shape; pin closed-cylinder Euler fixtures V=2 E=3 F=3 genus 0 (kernel seat, 2026-08-18 committee)

Decided 2026-08-19 (zodiacal.20260819-200338-f96), ahead of `Surface::Cylinder`
(TOOL-478's head). The convention now lives in two places: the `Surface` enum's
doc comment in `carrier.rs` (the type the first periodic variant will join), and
three pinned fixtures in `validate.rs`'s test module.

**The evidence.** What you hit, in which file, at which line. This is what
stops the row being re-litigated as speculation later.

- `crate/src/kernel/topo/entity.rs#struct EdgeUse` (its module docs' decision
  1): the pcurve slot hangs on the **EdgeUse**, not the Edge, because an edge
  is shared by two faces with two different surfaces. That is already the
  seam-edge shape: a periodic face's seam edge needs two images a full period
  apart in `u` — one per *side* of the same loop — which a slot on the Edge
  could never hold.
- `crate/src/kernel/topo/carrier.rs#enum PCurve`: `PCurve` is a separate enum
  from `Curve` precisely because "a cylinder's silhouette is a `Line2` whose
  3D image is not a `Line3` at all" — the parameter-space machinery the seam
  convention needs was reserved in prose and is unbuilt.
- `validate.rs`'s Euler arithmetic
  (`crate/src/kernel/topo/validate.rs#struct EulerCounts`) is
  combinatorial and surface-blind, so the convention's counts can be pinned
  **today**, before any carrier exists: a full-period cylinder tube closed by
  two caps is V 2 (seam base, seam top), E 3 (two closed rims + the seam),
  F 3, R 0 — `chi = 2`, genus 0, a sphere, which a closed cylinder is. The
  half-patch alternative reads V 4 E 6 F 4 (also genus 0), so the Euler check
  alone cannot condemn it — the convention is what condemns it, and the mutant
  fixture records that the *counts* of any sloppier split (second wrap face,
  same period) land at chi 3 and are refused.
- Building the fixture exposed two facts the next rows must not rediscover:
  1. `NameRole::vertex(_of)` refuses below three generators ("two faces meet
     in an edge"), and a seam vertex meets exactly two faces — the canonical
     name for a two-face vertex does not exist (the fixture names its seam
     vertices `Body` and says so). Filed as follow-up TOOL-442 material.
  2. `NonManifoldEdge`'s count is FaceUses, not faces, so a rim edge walked
     there-and-back by one face contributes 2 — exactly the count a closed
     shell wants. The degenerate 2-gon loop walk (rim forward, rim back,
     seam across, other rim forward, other rim back, seam back) closes
     use-by-use under today's validator with no special case.

**What done looks like.** The observable condition, not a vibe.

- The decision is recorded at the type: `carrier.rs`'s `Surface` doc comment
  states the seam-edge convention (one wrap face, one seam edge, per-use
  pcurve pair a period apart), names the refused alternative (split
  half-patches), and names what the paragraph does NOT license (the variant
  itself, `PCurve::Arc`, seam vertices shared by more than two faces).
- `validate.rs` pins the counts: `closed_cylinder_seam_counts_are_a_sphere`
  asserts V 2 E 3 F 3 R 0 → chi 2, genus `Some(0)` against the arena walk;
  `closed_cylinder_seam_shell_validates_clean` proves the convention is
  **adoptable today** — the whole closed-shell validator passes except the
  two named stand-in `DegenerateCurve`s (point-curve rims standing in for
  circles), asserted exhaustively; `closed_cylinder_seam_counts_refuse_the_
  mutants` proves a dropped seam use is caught where it lives (manifoldness)
  and the half-patch shape is refused on the counts alone (chi 3).

**What it must not do.** Ownership boundaries, invariants in play, and any
design already ruled out, so the next agent does not re-derive it.

- No `Surface::Cylinder` variant, no `PCurve::Arc`, no geometry — TOOL-478
  owns those. The fixtures' carrier is a stand-in plane containing every
  edge, which is exactly what makes them a pin of the *combinatorics* with
  the geometric checks exercised but trivially green; the real carrier's
  geometry is re-exercised when the variant lands.
- No split half-patches: refused because they flood every consumer
  (tessellation, naming, picking, persistence) with synthetic faces, edges
  and vertices that exist in no user's model — the seam edge is the
  convention every mature B-rep kernel (OCCT, Parasolid, ACIS, Rhino's ON)
  shares, and `EdgeUse::pcurve` was built for it.
- No change to the validator's checks: the fixture passes under the rules as
  they stand (the two `DegenerateCurve`s are the stand-in's, not the
  convention's). Do not "fix" the rim stand-in by widening what a degenerate
  curve is — the point curve's single deviation is the honest one.
- `NonManifoldEdge`'s FaceUse-counting and `vertex_of`'s three-generator
  floor are both left as they are; changing either is a semantics decision
  with its own row, not a side effect of this one.

**The extension it leaves room for (D12).** If D12 applies, named explicitly;
if you cannot name one, the simpler design wins and this section says so.

The named extension is `Surface::Cylinder` itself (TOOL-478's head, riding
this ordering) and, behind it, the whole periodic ladder the roadmap records
(cone, revolve, torus — Phase 6 and the K2 row at PLAN.md:298). The
convention is stated so each arrives as: one new variant, its `PCurve`
partner, and a swap of the fixture's stand-in carrier for the real one — no
re-decision. The two-face vertex/seam-edge naming limit the fixture measured
is the seam's known cost, filed forward rather than solved here.
