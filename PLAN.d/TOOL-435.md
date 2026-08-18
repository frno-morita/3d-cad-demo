### TOOL-435 -- Design the SLAM-repo live-ingestion contract (D91 direction): batched 30Hz updates outside the undo ring (History budgets), mesh-as-element question -- decision to PLAN.md, build rows follow acceptance

Filed by prism.20260818-052040-9e4 on 2026-08-18 via `task.sh file` (TOOL-98).
User-ordered (D101 / TOOL-429's programme): the real-time
area-reconstruction product is a SEPARATE repository that consumes
Aurora as substrate + renderer, in exactly D91's dependency direction
(external repo -> this repo, never the reverse). This row is the
design-only contract for what Aurora offers it. A DESIGN row: its
deliverable is a recorded decision, not code -- files: PLAN.md.

**The evidence.** Every mutation Aurora supports today is editor-paced
through the undo ring: `crate/src/command/history.rs#pub fn push`
snapshots per command, with retained-byte accounting
(`crate/src/command/history.rs#History::heightfield_bytes`) that
TOOL-326 is about to turn into a hard budget -- a 30Hz update stream
through that path is 1,800 snapshots a minute of exactly the class the
budget exists to bound. Terrain ingestion exists but is import-shaped:
`crate/src/persist/import/dem.rs#fn import_dem_tiled` is one-shot,
budget-gated and interactive-latency-indifferent. And a reconstruction
pipeline's native output is triangle soup, for which the kernel has no
element kind at all (B-rep solids + heightfields are the model;
invariant 7's arenas assume long-lived identities, not per-frame
geometry). So the external repo cannot be built against today's surface
-- not because the surface is wrong, but because its three seams are
undecided.

**What done looks like.** A decision recorded (decision-log entry +
Phase 8 pointer in PLAN.md) answering, with named alternatives and a
pick each: (1) **the live-layer shape** -- how a batched update stream
enters without the undo ring: a transient layer outside identity
(D8's split extended), an explicit begin/commit batch door, or
undo-ring participation at checkpoint granularity; (2) **the
mesh-as-element question** -- new Mesh geometry kind beside
Solid|Sheet, conversion-to-heightfield for the terrain case, or
refusal (the external repo keeps soup on its side and hands Aurora
only structured products); (3) **the API seam** -- aurora-kernel as a
cargo dependency (rich but version-coupled) vs crate-service
request/response (narrow but stable), and which one the image-return
path (TOOL-433's crate) rides; (4) **the budget interplay** -- what a
live layer owes `PlatformBudget` and the TOOL-326 ring budget so a
stream cannot OOM the editor it shares a document with. Acceptance:
the four answers are citeable (a D-number), each names what it rules
out, and the build rows implied by the picks are LISTED in the entry
but not filed until the user accepts them (D12: rows against real
need, once the external repo exists).

**What it must not do.** No code, no new element kind, no API surface
sketched in .rs files -- a design row that starts building has taken
the wrong claim. It does not weaken invariant 7 (generational ids stay
the reference model) or the undo ring's editor guarantees, and it does
not design the external repo itself (its SLAM/reconstruction internals
are out of scope by D91's direction -- only Aurora's offered surface is
on this table). It does not promise real-time frame delivery from the
wasm viewport; the 30Hz path is kernel/native-side.

**The extension it leaves room for (D12).** The build rows the accepted
contract implies -- the live-layer implementation, the chosen element
answer, the service verbs, and the external repo's own first consumer
-- each filed with this row's D-entry as its evidence line.
