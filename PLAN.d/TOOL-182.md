### TOOL-182 -- Display path uses the strided mesh: sync_objects selects per-solid stride (draw.rs:445 calls the exact key today), GpuMesh retains the pick copy from the uploaded mesh, exact mesh reserved for volumes/exports; per-layer byte ceilings named and enforced ... done 2026-08-15

Filed by lightpillar.20260814-132105-7ee on 2026-08-14 via `task.sh file` (TOOL-98),
from the 2026-08-14 Performance evaluation panel (the chair's Proposal 1,
re-scoped by all three seats; the memory-wall fix).

**The evidence.** Three copies per drawn object today (Scale seat, corrected
for heightfield vertex sharing — V = kept_i × kept_j via the tess.rs:1365-1383
slot table): TessCache `MeshData` f32 (36·V + 12·T), GPU buffers (same), and
the retained `PickMesh` f64 (24·V + 12·T, pick.rs:600-609). At the 8192²
Stockholm fixture exact stride: ~4.03 + ~4.03 + ~3.22 ≈ **11.3 GB for one
tile** — the TessCache copy alone trips the wasm32 4 GB address space before
anything else (the chair's unshared-ratio estimate of "~10 GB" was wrong in
detail, right in conclusion). `sync_objects` (crate/src/geometry/draw.rs:445)
requests the mesh through the EXACT cache key today, so even TOOL-146's
strided display leaves the exact mesh alive everywhere it matters. The tab
dies before frame time fails — this is the first thing that breaks at scale.

**What done looks like.**

- The display path selects per-solid stride: `sync_objects` requests the
  strided display key for solids that have one (default EXACT, preserving
  today's behaviour for everything else), so the mesh uploaded is the mesh
  drawn.
- `GpuMesh::upload` retains its pick copy from the UPLOADED (strided) mesh —
  it already reads the same `&MeshData` it uploads (scene.rs:129-131), so
  this follows automatically once the display mesh is what uploads; assert it
  with a test.
- Per-layer byte ceilings are NAMED and enforced: a WASM-side budget over
  TessCache content bytes (rides TOOL-178's accounting) and a stated
  vertex/index guard (rides TOOL-179), with the refusal pointing at TOOL-149
  tiling. Exact meshes remain available for volumes/exports (the consumers
  that genuinely need exact geometry).
- Host tests: pick answers stay bit-identical at stride 1 (no behaviour
  change for exact display); a strided display build retains a strided pick
  copy; a heap-ceiling refusal names the remediation.
- Preconditions already on the board: TOOL-177 (pick-bounds key), TOOL-181
  (outline must not leak the exact key), TOOL-176 (the numbers the ceiling
  cites), TOOL-146 (the stride selector).

**What it must not do.**

- **Pick fidelity contract is TOOL-185's to state, not this row's to invent**:
  this row makes pick follow the display mesh; the documented accuracy bound
  lands there. What this row MUST NOT do is wire a raw strided hit point into
  a snap/anchor acquisition path — TOOL-141's surface snap already refines
  exactly via `subs()` (snap.rs:1224-1242) and never trusts the display mesh;
  keep that invariant (Kernel seat: the strided point today feeds only object
  identity, discarded, and the zoom anchor, a camera-feel consumer).
- Do not narrow `PickMesh` to f32 — the f64 producer is required by the
  refine-to-exact-surface seam (pick.rs:585-588); memory is saved by
  striding the retained mesh, not by narrowing the scalar (panel consensus,
  recorded as D-candidate in this filing session's report).
- Ceiling enforcement is a REFUSAL with a named route (pre-stride / TOOL-149
  tiling), never a silent degradation.
- Invariants 1–2: stride selection logic pure in `crate/`; f64 kernel, f32
  only at the existing tess/upload narrowing points.

**The extension it leaves room for (D12).** TOOL-149 (tiled import) is the
named route past the ceiling — per-tile budgets hang off TOOL-178's
accounting. The strided-hit → exact-surface refinement seam already exists
(`Heightfield::refine_cell`, carrier.rs:769-833; `Surface::search_nearest_parameter`);
TOOL-185's contract names when it must be consulted. GPU-side byte accounting
is the named follow-up once TOOL-176's browser probes can see it.

## Amendment from the 2026-08-14 general-evaluation panel (P2/N1)

The panel found this row already owns the heightfield memory budget the
diagnosis proposed as a new row — and that its title *understates* the gap.
Record the amendment here so the claimer scopes it right:

- **The ceiling must bind the TRANSIENT, not only the steady state.** TOOL-146's
  LOD closes the steady state to ~0.5 GB at policy-cap stride 32, but cold
  adoption goes through the exact TessCache key (draw.rs:445) and
  `choose_stride` (draw.rs:605-617) starts at EXACT and walks coarse-ward —
  an imported 8192² site genuinely requests the ~21.5 GiB retained set on a
  4 GB tab BEFORE any LOD steady state exists. The remaining risk lives
  between "document loaded" and "first hysteresis-settled frame", plus any
  camera close enough to fail every stride. Aim the budget there.
- **The pick layer is in scope**: `GpuMesh::upload` (scene.rs:153)
  unconditionally builds the f64 PickMesh from the uploaded mesh; the ceiling
  must cover mesh + PickMesh + (with TOOL-208) PickBoundsCache. Pinned
  numbers at 8192² stride 1: 21.5 GiB total today, 11.0 GiB post-TOOL-147 —
  still ~2.75× past the WASM heap.
- **Fidelity, never coverage (kernel seat's rule, N1):** any cap degrades
  tessellation fidelity and keeps the pick walk complete over whatever mesh
  is retained — never thin the pick set independently of what render shows.
  A dropped broad-phase box costs a narrow phase; an independently-thinned
  pick triangle is an UNPICKABLE wrong answer. Pin it with a regression test:
  under the cap, every triangle in the retained render mesh stays pickable,
  and a capped scene raycasts bit-identically to the same scene tessellated
  natively at the capped stride.
- Related rows now on the board: TOOL-207 (memory-keyed scale gate so
  perf:core:check runs on agent-class machines), TOOL-208 (PickBoundsCache
  triangle budget). The P6 placement-integration pass was NOT filed: the
  rejected IDEA-216's re-file trigger (a consumer that applies placement) is
  unmet; if it ever is, placement must apply to all four consumers in one row.

## Done 2026-08-15 (sundog.20260815-120633-41c)

Shipped exactly the three bullets, against one correction the title's
draw.rs:445 citation was already stale on: TOOL-146 had landed the per-solid
stride *selector* (`sync_stride_meshes`, `entry.stride`), and `sync_objects`
already fetched by the recorded stride — so the first bullet was a no-op
verification, not a change. What was genuinely open, and is now closed:

- **The pick copy is the uploaded mesh's own geometry.** `GpuMesh::upload_grid`
  retained `PickMesh::default()` — an empirical host test on the pre-change
  code showed the terrain object drawn (24 606 indices) with an **empty**
  pick, so the ground answered no ray at all. `PickMesh::from_grid` (pick.rs)
  now builds the strided walk — one position per kept sample, the flat
  strided mesh's interior triangulation (SW–NE diagonal, `flipped` for a
  reversed face), f64 through the render origin, no f32 round-trip — and the
  pure sync (`stride_pick_mesh`, draw.rs) hands it through the upload closure
  in the same statement as the `GridMesh`, so the retained pick and the
  uploaded buffer are one walk's two halves. The pick set IS the retained
  render set, triangle for triangle (the panel's kernel-seat rule), at
  24·V + 12·T over the kept walk rather than the flat mesh's — where the
  stride's memory saving becomes real. The f64 producer is kept deliberately
  (the refine-to-exact-surface seam, `subs()`); memory is saved by striding,
  never by narrowing the scalar.
- **The ceilings are named and enforced.** `TessCache::DISPLAY_BYTE_BUDGET`
  (384 MiB, TOOL-178's citation) is the heap ceiling; `StridePolicy`'s
  `max_stride` cap of 32 is the named display ceiling that keeps every
  per-entry charge ~2.7× inside it. `fit_stride` is the admission guard
  below the LOD: the *finest* stride whose charged live set (priced from the
  kept walk, before the bytes exist) fits the budget beside the grid's own
  elevations — a floor, because the charge is monotone in the stride.
  `choose_stride` never selects below it (`chosen.max(floor)`), so the
  cold-adoption transient the amendment priced cannot be *chosen into*; the
  `None` refusal (nothing up to the cap fits) logs the named remediation —
  pre-stride, or TOOL-149's tiled import — and keeps the mesh on screen
  rather than degrade silently. TOOL-179's index-width guard was already
  landed; the two refusals are distinct and both stand (a byte ceiling would
  mask an index wrap, which is why the index refusal stays at the width
  limit).
- **Tests (host).** `a_box_upload_retains_the_flat_mesh_as_its_pick_copy`
  (stride-1 flat path bit-identical, the first bullet's no-behaviour-change
  case); `a_strided_display_upload_retains_a_strided_pick_copy` (the
  retained pick is the strided walk, not the flat mesh);
  `the_admission_guard_refuses_only_a_grid_that_is_the_heap` (the refusal
  names its route; `choose_stride` honours the floor);
  `a_strided_grid_pick_mesh_covers_every_kept_cell` (every rendered cell
  pickable, the kernel-seat rule pinned);
  `a_strided_grid_pick_mesh_keeps_the_f64_producer` (no f32 quantisation
  under a site-scale render origin). 1800 kernel tests pass; clippy host +
  wasm32 and fmt clean.

Follow-ups this makes load-bearing, already on the board: TOOL-185 states
the pick-accuracy *contract* for the strided mesh this row now retains;
TOOL-186 probes the pick after mesh replacement at heightfield scale.
