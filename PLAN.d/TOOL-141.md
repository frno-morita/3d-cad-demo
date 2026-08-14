### TOOL-141 -- Place on terrain: an osnap/placement mode resolving drawing points onto the Site surface (project CPlane points vertically onto the heightfield pick), so a Box can be drawn on the ground -- today free clicks land on the CPlane at z=0 and a building under a +20m hill starts inside it … done 2026-08-14

Filed by kimik3 on 2026-08-13 via `task.sh file` (TOOL-98), from a
user-ordered evaluation pass whose full findings are the session's report.

**The evidence.** Free clicks resolve through the active CPlane (default
world XY, z=0; the `Session` input-resolution machinery of
`crate/src/command/session.rs` and its callers in
`crate-wasm/src/wasm_api/pointer.rs` reading `self.session.cplane()`); osnap
candidates come from
topology vertices/edges and drawn curves
(`crate/src/snap.rs#pub enum SnapSource`), and a
heightfield face contributes its boundary edges, not its interior. A mesh hit
IS refined onto the exact surface by the pick refinement (that is what
TOOL-130 was for), so clicking terrain gives its z -- but a `Box` drawn by
two CPlane clicks under a +20 m hill starts inside the hill. Rhino's
equivalent is Project-osnap / `InterpCrvOnSrf`; Revit's is the building pad.

**What done looks like.** A placement mode (name it in the brief at claim
time -- "project to terrain", off by default) in which a drawing point whose
ray hits the Site element's surface resolves to the surface point rather
than the CPlane point, for the drawing commands that take footprint points
(Line/Polyline/Rectangle/Circle/Box at minimum). Observable: with the mode
on, drawing a Box on sloped terrain puts its base corners on the ground; with
it off, today's CPlane behaviour is bit-identical. Tests host-side: the
resolution from pick+CPlane to final point is pure logic and belongs in
`crate/` (D40 -- no tests in the gated boundary).

**What it must not do.** Not a drape, not a pad, not automatic level
assignment from terrain z -- those are separate workflows (Revit-building-pad
territory) and belong to their own rows if wanted. It must not change
behaviour when the mode is off, and it must not special-case `Site` by class
name in the snap machinery -- the question is "did the pick hit a surface we
can project onto", which keeps it honest when CPlanes and other solids are
involved. Depends on F9d (a Site must exist to project onto), not on
TOOL-135.

**The extension it leaves room for (D12).** The same projection seam is where
a future "drape curve onto terrain" (Rhino `InterpCrvOnSrf`) lands. Leave the
point-resolution function nameable on its own; do not build the drape.
