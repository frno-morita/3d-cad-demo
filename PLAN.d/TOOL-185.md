### TOOL-185 -- State the pick-accuracy contract for a strided pick mesh: a click lands on the bilinear patch between kept samples (error bounded by the stride error bound); consumers that snap/anchor need that bound declared -- TOOL-141 already refines exactly via subs() and never trusts the display mesh ... done 2026-08-15

Filed by lightpillar.20260814-132105-7ee on 2026-08-14 via `task.sh file` (TOOL-98),
from the 2026-08-14 Performance evaluation panel (Kernel seat's challenge
answer, made a row so the contract is recorded beside the code it governs).

**The evidence.** Under TOOL-182 the retained pick mesh is the STRIDED display
mesh, so a ray hits the bilinear patch between kept samples — a point the
exact surface does not contain, off by up to the stride error bound (metres
at stride 64 on real terrain). The Kernel seat traced every consumer of a
surface hit: `object_at` (pointer.rs:459) discards the point (identity only);
`zoom_anchor` (view.rs:110-134) consumes it as a camera-feel value (a
metres-off anchor degrades the zoom, lies about no model geometry); and
`SnapKind::Surface` (TOOL-141) never reads the pick hit at all — it raycasts
the face AABB (snap.rs:1224), parameters by (x,y), and evaluates the EXACT
bilinear surface via `surface.subs(uv)` (snap.rs:1242). The exact refinement
machinery already exists: `Heightfield::refine_cell` (carrier.rs:769-833,
Newton per cell, tolerance-explicit, pure f64) behind
`Surface::search_nearest_parameter`, which pick.rs:4-5 and pick.rs:585-588
already name as the pick module's documented contract. So the accuracy story
is sound TODAY — but only by an arm nobody has armed: nothing records the
rule that a raw strided hit point must never flow into a model-space
acquisition path unrefined.

**What done looks like.** The contract is STATED where the next agent reads
it: pick module docs (and the tess stride-error bound's docs) record that
(1) a strided pick hit is accurate to the display surface within the stride
error bound, (2) identity and camera consumers may use it raw, (3) any
model-space acquisition (snap, anchor, command input) MUST refine through
the exact surface path (`search_nearest_parameter`/`refine_cell` or the
TOOL-141 `subs` pattern), and (4) the bound itself is exposed/readable so a
consumer can decide whether refinement is needed. A test asserts the exposed
bound matches the tess stride error computation.

**What it must not do.**

- No behaviour change — this row records and exposes; it does not re-route
  any consumer (TOOL-141 is already exact; the zoom anchor's feel is not this
  row's problem).
- Do not freeze the strided pick as "correct, full stop" — the contract's
  point is to name the condition under which it is NOT (model-space
  acquisition) and the existing mechanism that answers it.
- Docs + exposure of the bound only: `crate/src/pick.rs`,
  `crate/src/kernel/tess.rs`. Pure layer, invariants 1/2/4 untouched.

**The extension it leaves room for (D12).** The named seam is the one
pick.rs:585-588 already advertises: a producer filling `PickMesh` from the
kernel rather than from `MeshData` (exact pick without an exact display).
This contract is what tells that future producer which accuracy it must
deliver — and it is the guard the panel asked for so no later change wires a
raw strided hit into acquisition.
