# Aurora — roadmap and progress

Living document. Update the checklists and the decision log as work lands.
Durable rules live in `AGENTS.md`.

Last updated: 2026-08-05
Baseline commit: `d283600 [WIP]: Initial commit.`

## You are here

Phase 0 (substrate) **started**. Only **0.9 (tooling)** is complete. Nothing in
`kernel/` or `model/` exists yet — **0.1 is the next action**.

The repo renders correctly but is not yet a drawing tool. It can display
geometry created programmatically (`seedExampleScene` in
`src/lib/aurora/state.svelte.ts:117`) and orbit a camera. There is no
interaction with geometry yet.

### Next action

**`SETUP-1`** — the module skeleton commit — is the only claimable task. Run
`./scripts/task.sh next`. It must be done serially, by one agent, before the
eight wave-1 tasks can fan out.

After `SETUP-1` and `SETUP-2`, task **0.1** is the critical path. Its design is
already settled:

- `Tolerance { linear, angular, join }`, all f64, **private fields** with a
  checked constructor so the `join >= linear` invariant cannot be violated.
- Defaults: `linear = 1e-7` m (computational), `join = 1e-5` m (topological
  identity), `angular = 1e-9` rad.
- Helpers: `near_zero`, `near_eq`, `same_point`, `points_join`, `same_dir`,
  `parallel`.
- **`same_dir` must use the cross-product formulation**, not `1 - dot`. For unit
  vectors and small angles, `1 - cos(theta) ~= theta^2 / 2`, which underflows
  below f64 epsilon (2.2e-16) at around `theta = 1e-8` — so a dot-product test
  physically cannot resolve the default angular tolerance. `|a x b| ~= theta` is
  well-conditioned. Guard sign with `a.dot(b) >= 0` so antiparallel vectors are
  rejected by `same_dir` but accepted by `parallel`.
- Required test: **`near_eq` is not transitive.** `a = 0`, `b = 0.6 * linear`,
  `c = 1.2 * linear` gives `near_eq(a,b) && near_eq(b,c) && !near_eq(a,c)`.
  Also assert `1.0 - (1e-8f64).cos() == 0.0` to pin the hazard above in a test.

## Session log

**2026-08-05** — Planning session. Established the top-5 Rhino feature set,
rejected SubD and NURBS-now, chose to build our own B-rep kernel mirroring
`truck-geotrait` shapes, and committed to f64-in-kernel + IFC-aligned semantic
model from the start. Wrote `AGENTS.md`, `PLAN.md`, README pointer.
Completed 0.9: added `pnpm lint:core`, fixed 3 pre-existing clippy lints in
`camera.rs` tests (redundant post-`default()` field assignments), and applied
`cargo fmt` across the crate as the formatting baseline. 32 tests green,
clippy `-D warnings` clean.

Resolved **Q1 as D8** (georeferencing is a first-class `Document` concern,
IFC-`MapConversion`-aligned; three explicitly separate coordinate frames) and
**Q2 as D9** (port the 8 extrude invariants into the B-rep extrude, then delete
the old module; `triangulate.rs` stays, `primitives.rs` splits render vs model).

Built multi-agent task coordination: `.aurora/tasks.tsv` (task graph, single
source of truth for IDs/deps/file ownership), `scripts/task.sh` (atomic
`mkdir`-based claiming, dependency gating, and a `done` that refuses unless
tests and lint pass), and the `task-coordination` skill. Removed the duplicated
wave tables from this file so the graph has one home. Claims are gitignored
(ephemeral working-tree locks); completion markers are committed.

## Goal

Implement the five highest-leverage Rhino features on top of an exact,
future-proof B-rep substrate with an IFC-aligned semantic model.

## Decision log

Locked decisions. Do not re-litigate without recording a reversal here.

| # | Decision | Rationale |
| --- | --- | --- |
| D1 | Command framework and tool state machines in **Rust**, pure and host-testable | Covered by `pnpm test:core`; preserves the thin-chrome architecture. TS renders the widget only. |
| D2 | Phase 0 foundations **fully** before features 1–5 | The geometry abstraction, tolerance model and persistent naming are expensive to retrofit. |
| D3 | Top-5 features as listed below, unchanged | See feature table. |
| D4 | **SubD rejected** as a substrate | Optimised for freeform; no exact dimensions, no topology, zero AEC interop. A complement to NURBS in Rhino, not a foundation. |
| D5 | **Build our own B-rep kernel**, mirroring `truck-geotrait` trait shapes | Own the abstraction, defer the implementation bet. truck's impls stay pluggable later. |
| D6 | Semantic/BIM element model designed in **from Phase 0** | As un-retrofittable as the tolerance model; it's what separates a modeller from a BIM tool. |
| D7 | **Kernel f64, renderer f32** | f32 gives ~0.1 mm at 1 km and degrades; survey coordinates (1e6 m) would be unusable. |
| D8 | **Georeferencing is a first-class `Document` concern, not a render detail** (resolves Q1) | Mirrors IFC's own split. Treating the offset as a renderer trick breaks IFC/DWG round-trips, multi-building sites and survey setout later, and cannot be retrofitted once coordinates are stored. |
| D9 | **Port `geometry/extrude.rs`'s test invariants into the B-rep extrude, then delete the module** (resolves Q2) | The value in that file is its 8 invariants, not its code. Migrate the knowledge, delete the implementation — with an explicit checklist so neither is lost. |

### D8 — coordinate systems and tolerance (resolves Q1)

Three distinct frames, kept explicitly separate. This is IFC's model and it is
the one that survives contact with real projects.

1. **Model space** — what the kernel and every stored coordinate use. Always
   **SI metres, f64**, origin at the *project base point*. Bounded to roughly
   ±1e4 m by construction, which is what keeps a 1e-7 m tolerance meaningful:
   f64 gives ~2e-12 m absolute precision at 1e4 m, five orders of margin.
2. **Geographic / projected space** — the real-world CRS. Stored on the
   `Document` as an optional `MapConversion`, deliberately field-for-field
   equivalent to IFC4's `IfcMapConversion`: `eastings`, `northings`,
   `orthogonal_height`, `x_axis_abscissa`, `x_axis_ordinate`, `scale`, plus a
   `ProjectedCrs { name, epsg }`. Applied **only** at import, export, and
   coordinate annotation — never in the kernel, never per-frame.
3. **Render space** — f32, origin at the render offset. Produced in
   `kernel/tess.rs` and at uniform upload. Never stored.

Consequences to respect:

- Survey coordinates are represented by a **non-zero `MapConversion`**, not by
  large model coordinates. A 1e6 m easting never reaches the kernel.
- `Tolerance` is stored on the `Document` (as Rhino stores absolute tolerance)
  and is therefore versioned with the model, not a compile-time constant.
- Units: storage is **always metres**. A separate `display_unit` drives the UI
  and command parsing. Changing display units must never rewrite coordinates.
- Defaults confirmed: `linear = 1e-7` m, `join = 1e-5` m, `angular = 1e-9` rad.

Task `0.6` owns `MapConversion` / `ProjectedCrs` / `display_unit`; task `0.5b`
owns the render offset.

### D9 — retiring `geometry/extrude.rs` (resolves Q2)

Keep the module until the Phase 0 gate as a **cross-check oracle**: the B-rep
extrude must agree with it on volume for the same footprint. Delete it at the
gate, but only once every invariant below has a counterpart test in
`kernel/ops/extrude.rs`. Tick these off as they are ported — this list *is* the
deletion gate:

- [ ] closed-solid topology for a simple footprint
- [ ] positive, correct volume (divergence theorem)
- [ ] outward winding regardless of input winding
- [ ] concave footprint volume (the L-plan case)
- [ ] unit-length normals
- [ ] `base_z` offset honoured
- [ ] degenerate input rejected (< 3 points, zero area)
- [ ] rectangle centring

Also settled, since it comes up in the same breath:

- `geometry/triangulate.rs` **stays** — extended with holes in `0.5a` and used
  by `kernel/tess.rs`. It is a render-side algorithm, not model geometry.
- `geometry/primitives.rs` **splits**. `ground_quad` is a *render* primitive and
  stays. `box_solid` / `prism` / `plane` are *model* primitives and become B-rep
  builders in `kernel/`; `prism` becomes an exact `Arc`-based cylinder, which
  retires the 1% volume tolerance at `primitives.rs:103`.
- `MeshData` / `Vertex` **stay** as the render format, demoted from source of
  truth to derived cache.

### Rejected alternatives, with reasons

- **NURBS surfaces now** — Layer 1 (evaluation/tessellation) is weeks and
  tractable. Layer 2 (trimmed surfaces, pcurves, B-rep topology) is months.
  Layer 3 (surface/surface intersection) is the real wall: no closed form,
  seed-point discovery is not exhaustive, tangential cases are ill-conditioned.
  Commercial kernels are 1M+ lines; OpenCASCADE ~1.5M.
- **Adopt `truck`** (github.com/ricosjp/truck) — strong fit on paper: pure Rust,
  Apache-2.0, NURBS B-rep, wgpu-based, WASM wrapper, generic topology over
  geometry traits. But `truck-modeling` last published **0.6.0 on 2024-09-20**,
  tutorials still target v0.6.x, `truck-modeling` is only ~1,690 LOC, and
  effectively one maintainer publishes. Too much risk at the foundation layer.
  Revisit for its `ParametricSurface` impls once our traits are stable.
- **OpenCASCADE via WASM** — battle-tested, but 8–40 MB payload, C++ FFI, a
  second geometry representation to sync, and it undercuts the pure-Rust
  host-testable design.
- **SubD** — see D4.

## Phase 0 — Substrate

No visible output until the verification gate. Three sub-tasks (0.1, 0.3, 0.5)
will absorb more time than they appear to.

- [ ] **0.1 Tolerance** — `kernel/tol.rs`. `Tolerance { linear, angular }` f64,
      passed explicitly. Tight computational (~1e-7 m) + coarser topology join
      (~1e-5 m). Helpers `near_eq`/`same_point`/`same_dir`. Tests must cover
      non-transitivity.
- [ ] **0.2 Geometry traits** — `kernel/geotrait.rs`. `ParametricCurve`,
      `ParametricSurface`, `Invertible`, `Transformed`,
      `SearchNearestParameter`. Shapes mirror `truck-geotrait`.
      Impls now: `Line`, `Arc`, `Plane`. Deferred: NURBS, revolved, swept.
- [ ] **0.3 Stable topological naming** — `kernel/topo/id.rs`. Two layers:
      `EntityId` (generational arena handle) and `PersistentName`
      (derivation-based, e.g. `Face { from: FeatureId, role: SideWall(..) }`).
      Implement both now even though feature history consumes it later —
      building only the arena is building the bug that hobbled FreeCAD.
- [ ] **0.4 Topology** — `kernel/topo/`. `Vertex/Edge/Loop/Face/Shell/Solid` in
      generational arenas referencing by id. `Edge` carries a pcurve slot even
      though planar faces don't need it. `validate.rs` invariants: each edge in
      exactly 2 faces of a closed shell; loops form connected cycles; normals
      consistently outward; coincident vertices within tolerance; loops lie on
      their surface within tolerance.
- [ ] **0.5 Tessellation** — `kernel/tess.rs`. `Solid -> MeshData`; the f64->f32
      and origin-offset boundary. Needs triangulation **with holes** — extend
      `geometry/triangulate.rs` with hole-bridging (earcut approach, ~150 LOC,
      no new deps). Per-solid cache with dirty flag.
- [ ] **0.6 Semantic model** — `model/`. `ElementClass { Wall, Slab, Column,
      Beam, Roof, Opening, Space, Generic }` (IFC-aligned); `Level { name,
      elevation }`; typed `PropertySet`; `Document` root as the undo snapshot
      unit. Model the `Opening -> host` relation now (IFC `IfcRelVoidsElement`);
      the boolean that realises it is Phase 6.
- [ ] **0.7 f64 migration** — kernel + `camera.rs` (incl. unprojection, which
      must match kernel precision) to f64. Add `Ray`, `ray_from_ndc`,
      `world_to_ndc`, `pixels_per_metre_at`.
- [ ] **0.8 Overlay line pipeline** — `renderer.rs` + `shaders/overlay.wgsl`.
      `LineList` pipeline plus a depth-test-off variant. One persistent
      growable vertex buffer rewritten per frame via `queue.write_buffer`
      (mirror `ensure_object_capacity` at `renderer.rs:291`); never create
      buffers per frame. Add `MeshData::edges()`. Note: WebGPU has no
      `lineWidth` — 1 px for wireframe/markers, vertex-shader quad expansion
      for gumball handles.
- [x] **0.9 Tooling** — `pnpm lint:core` = `cargo clippy --all-targets -D
      warnings` + `cargo fmt --check`. Done 2026-08-05. Fixed 3 pre-existing
      clippy lints in `camera.rs` tests and applied `cargo fmt` crate-wide as
      the baseline. Still no CI — a GitHub Actions workflow running
      `test:core` + `lint:core` + `typecheck` is an easy follow-up.

### Verification gate (must pass before Phase 1)

Rebuild the `seedExampleScene` L-plan mass as a B-rep `Solid` -> `validate.rs`
-> `tess.rs` -> rendered, with **no visible difference and no UI change**. The
concave L-plan exercises hole-free ear clipping; if it renders identically and
validation passes, the substrate is real.

## Features

| # | Feature | Status |
| --- | --- | --- |
| 1 | Command line + command framework | [ ] |
| 2 | Selection (pick, window/crossing, highlight, delete) | [ ] |
| 3 | Object snaps + constraints + drawing tools | [ ] |
| 4 | Gumball transform widget | [ ] |
| 5 | Named CPlanes (unified with Levels) | [ ] |
| 6 | Planar booleans -> openings | [ ] |

### Phase 1 — Command line

`crate/src/command/{registry,parser,session,history}.rs`, all pure.

- [ ] `registry.rs` — names, aliases, prefix match (`l` -> ambiguous list)
- [ ] `parser.rs` — command names, options (`Height=3.2`, abbreviated `h=3`),
      absolute `12,4,0`, relative `r5,0`, angle `<45`, bare distance.
      **Highest test value in the phase.**
- [ ] `session.rs` — modal state machine `Idle | AwaitingPoint | AwaitingNumber
      | ...`, driven by `CommandEvent`, emitting `PromptState`
- [ ] `history.rs` — undo/redo, **one record per completed command** (Rhino
      semantics). Coarse `Document` snapshots in a capped ring buffer.
- [ ] `wasm_api`: `commandInput(text)`, `commandKey(key)`, `commandState()`.
      Expose `PromptState` via `#[wasm_bindgen(getter_with_clone)]` — do not add
      `serde`. UI **pulls** after each input; Rust has no push channel.
- [ ] `src/lib/components/CommandLine.svelte` — docked top (Rhino
      convention), autocomplete dropdown, ArrowUp history, clickable option
      chips, global keydown focus-on-type

### Phase 2 — Selection

- [ ] `crate/src/pick.rs` — Möller–Trumbore `ray_triangle`, `ray_aabb` broad
      phase; raycast tessellation then refine to exact surface via
      `ParametricSurface`
- [ ] Sub-object selection (face/edge/vertex) — now natural because topology
      exists
- [ ] Rhino semantics: click replaces, Shift adds, Ctrl removes, empty-click
      deselects; drag L->R = window (enclosed), R->L = crossing
- [ ] Selection outlines via the 0.8 overlay pipeline
- [ ] Commands: `Delete`, `SelAll`, `SelNone`, `Hide`, `Show`, `Lock`
- [ ] `ObjectPanel.svelte` -> two-way selectable list

### Phase 3 — Snaps + drawing tools

- [ ] `crate/src/snap.rs` — bitflag `SnapKind`; candidates from topology
      (vertices -> End, edge midpoints -> Mid, arc centres -> Cen, quadrants ->
      Quad, tangents -> Tan — **exact**, from `Arc`, not sampled off a mesh);
      rank by Rhino kind-priority then pixel distance (End beats Near at equal
      distance); ~10 px tolerance
- [ ] Constraints: Ortho + Planar in v1; SmartTrack inference lines as a stretch
- [ ] `crate/src/command/tools/` — `Line`, `Polyline` (Close/Undo options),
      `Rectangle` (2pt/3pt/Center), `Circle` (Center-Radius/Diameter/3pt),
      `Box`, `ExtrudeCrv`
- [ ] `kernel/ops/extrude.rs` — wire -> real `Solid`, creating a typed
      `Wall`/`Slab` element by context
- [ ] Rubber-band preview + snap marker as overlay
- [ ] `SnapBar.svelte` + status bar Ortho/Planar/Grid toggles

### Phase 4 — Gumball

- [ ] `crate/src/gumball.rs` — procedural handles (3 arrows, 3 arcs, 3 scale, 3
      planar-move quads), `hit_test`, `drag -> transform`
- [ ] Constant screen size via `pixels_per_metre_at` (perspective depends on
      distance to gumball origin; ortho is constant) — the detail most
      implementations get wrong
- [ ] Numeric entry mid-drag, Alt-drag copy, relocate, align to
      Object/CPlane/World
- [ ] Placed at selection bbox centre, oriented to the CPlane

### Phase 5 — Named CPlanes

- [ ] `crate/src/cplane.rs` — `CPlane { origin, x_axis, y_axis }`,
      `from_three_points`, `from_normal` using Rhino's arbitrary-axis algorithm
      (stable X when normal ~= +/-Z), `to_world`/`from_world`, `elevate`
- [ ] Commands: `CPlane World/3Point/Object/Elevation/Named`
- [ ] Unify with `model::Level` — the architectural payoff
- [ ] Grid follows the CPlane: transform the ground quad, which already occupies
      object slot 0 (`renderer.rs:330`)
- [ ] Toolbar CPlane indicator + named-CPlane dropdown

> Sequencing note: `CPlane` is defined in Phase 0 (0.2/0.6) and threaded through
> Phase 3 tools. Hardcoding `z = 0` means rewriting all six tools.

### Phase 6 — Planar booleans -> openings

Unlocked by the substrate and far more tractable than general SSI: plane/plane
intersection is exact and closed-form. Delivers window/door openings (realising
the 0.6 `Opening -> host` relation) and push/pull.

## Parallel development (multi-agent)

Most of this roadmap is pure, self-contained math in separate files, so it
parallelises unusually well. The critical path is short:

    0.1 tol -> 0.2 geotrait -> 0.4 topo -> 0.5b tess -> verification gate

Everything else can run beside it.

### Before forking agents: two setup commits

Do these **serially, by one agent**, or every parallel agent will collide.

1. **Module skeleton commit.** Create every `mod.rs` and empty module file the
   roadmap calls for, and register them all in `crate/src/lib.rs` in one go.
   After this, **no agent may edit `lib.rs`** — that file is the single worst
   merge-conflict magnet in the repo.
2. **Contracts commit.** Land the *signatures only* (no impls, `todo!()` bodies)
   for the shared types: `Tolerance`, `EntityId` / `PersistentName`, and the
   `ParametricCurve` / `ParametricSurface` traits. Dependent agents can then
   code against a stable contract instead of blocking on 0.1 and 0.2 finishing.

This turns a mostly-serial Phase 0 into ~8 concurrent workstreams.

### The task graph and claiming

**`.aurora/tasks.tsv` is the single source of truth** for task IDs,
dependencies, and file ownership. Do not duplicate that table here — it drifts.
Design notes live in this file, keyed by the same IDs.

State is tracked on the filesystem and claimed atomically:

```sh
./scripts/task.sh status          # the whole board
./scripts/task.sh next            # what you may claim right now
./scripts/task.sh claim 0.1 me    # atomic; fails if another agent won
./scripts/task.sh done 0.1        # refuses unless tests + lint pass
```

Agents should load the **`task-coordination` skill**, which encodes this
workflow — including asking the user rather than inventing work when nothing is
claimable.

Notes on the non-obvious tasks:

- **`0.5a` is independent of the whole kernel.** Hole-bridging is a pure 2D
  polygon algorithm extending the existing ear-clipper. It does not need
  topology.
- **`5.0` and `2.0` are Phase 5 and Phase 2 work that needs no substrate at
  all.** `CPlane` is self-contained frame math; ray/primitive intersection is
  self-contained analytic geometry. Pulling them into wave 1 shortens the tail
  of the project considerably.
- **`1.0` is pure string handling** — the highest-test-value work in Phase 1 and
  completely decoupled from geometry.
- **`0.1` -> `0.2` -> `0.4` is the critical path.** Give it the strongest agent
  and do not let that agent also pick up side work.
- **`0.8` depends on `0.7` only to avoid a file conflict.** Moving the camera to
  f64 changes the `Globals` upload call site in `renderer.rs`, which `0.8` also
  edits. Sequencing them is cheaper than two agents in one file.
- **`0.4` and `GATE` are single-agent by design.** Splitting topology across
  agents produces inconsistent invariants — exactly the class of bug
  `validate.rs` exists to catch.

### Rules for every agent

1. **Read `AGENTS.md` first.** It is auto-loaded, but the f64-kernel rule and the
   purity split are the two invariants an agent unfamiliar with the history is
   most likely to break silently.
2. **Own only your listed files.** If you need a change in someone else's file,
   stop and report it rather than editing.
3. **Never edit `crate/src/lib.rs`** after the skeleton commit.
4. **No new Cargo dependencies.** The pure crate is `glam` + `bytemuck` + `log`
   and should stay that way. A new dep needs an explicit `PLAN.md` decision —
   pulling in a CDT crate for 0.5a would violate this.
5. **Leave `pnpm test:core` and `pnpm lint:core` green.** Both must pass before
   handing back.
6. **Tests assert mathematical invariants**, per `AGENTS.md`. No shape-of-data
   assertions.
7. **Append to the Session log** and tick your checkbox in this file when done.
   That is how the next session knows where things stand.

### Poor candidates for parallelism

- **0.4 topology** — one agent, as above.
- **The verification gate** — needs the whole stack; inherently serial.
- **Phase 3 drawing tools** — six tools sharing one state-machine contract.
  Parallelise only *after* one tool is complete and the pattern is proven, then
  fan the remaining five out.

## Open questions

- [x] **Q1 Units / tolerance / georeferencing** — resolved 2026-08-05 as **D8**.
- [x] **Q2 Fate of `geometry/extrude.rs`** — resolved 2026-08-05 as **D9**.

None currently open.

## Baseline: what exists today

Working: wgpu/WebGPU renderer with Depth32Float, 4x MSAA + 1x fallback,
procedural `fwidth` grid with distance fade, per-object dynamic-offset uniforms,
Z-up orbit camera with perspective/ortho + standard views + `fit_bounds`,
ear-clipping triangulation (concave-safe), polygon extrude, box/prism/plane
primitives, 32 host tests.

Known gaps as of baseline:
- No unprojection — `camera.rs` has `view_projection()` but no screen->world ray
- `Scene::add_mesh` (`scene.rs:71`) uploads and **drops** `MeshData`, so nothing
  can be raycast
- Object ids are `Vec` indices (`scene.rs:83`) — deletion invalidates handles
- Only a `TriangleList` pipeline (`renderer.rs:491`) — no lines
- `Object` (`scene.rs:53`) has no id, name, layer or visibility
- `prism()` (`primitives.rs:33`) is a faceted N-gon; its test tolerates 1% error
  (`primitives.rs:103`) — will become an exact `Arc`-based cylinder
- No linter, formatter, or CI
