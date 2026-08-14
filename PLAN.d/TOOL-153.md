### TOOL-153 -- Drape: project a DrawnCurve vertically onto the Site's heightfield via subs/search_nearest_parameter, densifying to Tolerance::join, and mint the ground-following curve parented to the Site -- the recorded extension of TOOL-141's projection seam; reads the surface only, never measures it … done 2026-08-14

Filed by polaris.20260813-234030-0aa on 2026-08-13 via `task.sh file` (TOOL-98),
from a user-ordered Innovation evaluation whose full report sits in this
session's transcript. The user accepted this proposal verbatim.

**The evidence.** TOOL-141's own brief records this row as its extension: "the
same projection seam is where a future drape curve onto terrain lands. Leave
the point-resolution function nameable on its own; do not build the drape."
This row builds it. The substrate is measured, not hoped for: `heightfield/subs`
runs at 3–4 M point-eval/s native (`crate/examples/perf/baseline.tsv`), and the
surface it reads is a validated B-rep face — a drape here is an exact vertical
query, where in Rhino `InterpCrvOnSrf` is the closest analogue and in Revit
nothing like it exists for a toposurface. The chord-deviation rule the result
must satisfy already has its production implementation: `ops/terrain.rs`
refuses a chord straying more than `Tolerance::join` off the bilinear surface,
and the ring-densification logic there is the pattern to follow. Without this
row the terrain chain ends at "ground you can look at and snap to" — a drawn
footprint still cannot follow the ground it sits on.

**What done looks like.** A performed command (name it `Drape`) taking a
selected `DrawnCurve` and a Site in the document: (a) projects each polyline
vertex vertically onto the Site's heightfield through the projection seam
TOOL-141 leaves nameable (`subs`/`search_nearest_parameter` — read-only
surface queries); (b) densifies along segments until every chord deviates from
the draped surface by no more than `Tolerance::join`, the rule `terrain.rs`
already applies to its ring; (c) mints a new ground-following curve parented
to the Site, in one undo record, through the tool path. Typed refusals, in
the house style: no Site in the document, the curve's XY extent strays off
the grid (terrain.rs' off-grid refusal is the precedent), a projection that
fails to converge. Tests in the repo's style: a flat curve draped on a tilted
bilinear patch matches the exact bilinear image; densification terminates and
respects `join`; every refusal builds nothing. Host-tested throughout — the
whole path is pure kernel/model code.

**What it must not do.** It reads the surface, it never measures it: no
volumes, no areas, no cut/fill — anything that *measures* terrain crosses the
split z-convention of IDEA-234 and waits for TOOL-154 (`Surface::subs` treats
samples as absolute z; `tess::grid_point`, the volume fan and `shell_origin`
treat them as relative to `origin.z`). `subs` defines the read contract
unambiguously, so the drape is safe; a volume would not be. It must not build
the pad or the grading boolean — pad/cut/fill is a phase-sized algorithmic
commitment (the first non-planar-face boolean — `ops/subtract.rs`'s recorded
`NonPlanarFace` boundary) that the user has NOT ordered; the roadmap conversation for it is a
Phase 6b insertion, and this row leaves it entirely alone. And it must not
reach past its deps: a Site must exist (F9d) and the projection seam must
exist (TOOL-141), so this row claims neither.

**The extension it leaves room for (D12).** Named: the building pad and
cut/fill quantities — the two callers of the same wall construction
`ops/terrain.rs`'s header already reserves ("pad down to a datum and pad down
to a stratum are two callers of the same wall construction"). The drape's
densified ground-following curve is exactly the boundary ring a pad builder
consumes, so keep the densification function nameable on its own rather than
inlining it into the command — additive then, inlined would be a re-derive.
Do not build the pad here; leave the room, write the code for today.

**A second, smaller room, recorded 2026-08-14 at landing:** the tool reads the
document's *one* terrain element via `Drape::site_surface`, which is
unambiguous while `F9d` mints one Site per import. A document holding two
Sites makes that read ambiguous, and the answer is a `Site=<name>` option
resolved through the same `site_surface` rule — additive like every option
(D12), not a second walk. Left unbuilt: five blocked rows own
`crate/src/command/tools` whole, so a row naming the file would overlap them
all, and a dep chain would serialise for nothing.
