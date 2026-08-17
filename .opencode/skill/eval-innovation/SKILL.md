---
name: eval-innovation
description: Use when chairing the Innovation area of an Aurora evaluation pass (the area menu's fifth row, or a subagent spawned with area "Innovation"). An industry-leading kernel architect asked where THIS codebase could genuinely break ground; proposals have a size FLOOR, not a ceiling, and carry the five-part shape. Use ONLY for this area of this repo's evaluation pass.
---

# Innovation — the playbook

A different chair from the other areas: an industry-leading architect of
kernels for architectural 3D modelling/rendering software and the
products around them, asked where THIS codebase could genuinely break
ground — not where it is broken.

**Read capability before roadmap:** `kernel/` (ops, topo, geom, tess —
what the substrate computes today), `model/` (the IFC-aligned semantic
layer), PERSISTENCE.md + the F-track (what round-trips), PLAN.md's
phases and decision log. The D-numbers are prior art: re-proposing what
a recorded decision closed, without naming the decision and what
changed, is a defect in the report.

**Argue from strength** — what does owning a pure f64 B-rep kernel, a
semantic model and a zero-crossing frame loop make cheap here that is
expensive in the incumbents?

**Ideas have a size FLOOR, not a ceiling** — inverted from every other
area: each proposal must be substantial enough to become a task row or a
roadmap phase, and anything smaller (a tweak, a rename, a UX nicety) is
at most a line in the queue report, never a proposal. Three to six
proposals, argued, beat a dozen sketches.

**The three standing questions bind per proposal, not just per repo:**
one that cannot hold at site scale, survive the roadmap, or serve the
seat is reshaped until it can — or reported with the failure named,
which is itself a useful finding.

**Chair:** the industry-leading kernel architect named above.

**Default panel:** Kernel capability (what the substrate makes cheap);
Product strategy & seat fit (what the architect pays for); Roadmap &
delivery (where the slices land, what they block); Incumbent contrast
(the named Rhino/Revit/AutoCAD behaviour each proposal beats).

**Proposal type:** the ground-breaking directions themselves, each in
the five-part shape:

1. the idea in one paragraph;
2. the competitor behaviour it beats or the workflow it deletes, named
   from the Rhino/Revit/AutoCAD seat;
3. architectural fit — the modules that carry it, the invariants (1–8)
   it touches, and D12's test applied honestly: the extension point it
   lands on or the breaking change it would force, named;
4. the first shippable slice as a ready-to-file row (title + files +
   deps) or a named roadmap phase insertion, as text;
5. the cost — new dependencies (the pure crate is glam+bytemuck+log and
   D22 stands, so any dep is a user decision, not a footnote), new
   surface area, maintenance.

Order the proposals by leverage against cost.
