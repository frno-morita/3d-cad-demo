# Aurora — roadmap and progress

Living document. Update the checklists and the decision log as work lands.
Durable rules live in `AGENTS.md`.

Last updated: 2026-08-05
Baseline commit: `d283600 [WIP]: Initial commit.`

## You are here

Phase 0 (substrate) **nearly complete**. Done: **0.9 (tooling)**, **`SETUP-1`
(module skeleton)**, **`SETUP-2` (contracts)**, **0.1 (tolerance)**, **0.2
(geometry)**, **0.3 (naming)**, **0.4 (topology)**, **0.5a (triangulation)**,
**0.6 (model)**, **0.7 (f64 camera)**, **0.8 (overlay lines)**, **1.0 (command
parser)**, **2.0 (ray math)**, **5.0 (CPlane)** and the `TOOL-*` rows. Remaining:
**0.5b**, plus the extrusion (`0.4b`) that gives it something to tessellate.
429 host tests.

The kernel now has real algorithms, not just types: `Tolerance`'s comparison
helpers, `PersistentName`, `Line`/`Arc`/`Plane` implementing the five geometry
traits with exact closed-form projection, and a **B-rep with a validator** —
`Vertex`…`Solid` in typed generational arenas, checked against sixteen
invariants including outward normals by the divergence theorem and a derived
Euler-Poincare genus. Still ahead in Phase 0: **tessellation (`0.5b`)**, which is
now the critical path, and the extrusion that feeds it (`0.4b`).

Coordination tooling is settled, so the next sessions should be pure substrate
work. Before starting two or three agents in parallel, read the **collision-risk
table** under "Parallel development" — it says which tasks are safe to run
concurrently in one working tree, and which will make each other's `done` fail.

The repo renders correctly but is not yet a drawing tool. It can display
geometry created programmatically (`seedExampleScene` in
`src/lib/aurora/state.svelte.ts:117`) and orbit a camera. There is no
interaction with geometry yet.

### Next action

**`0.4` is done, so `0.5b` (tessellation) is the critical path** (`0.5b -> GATE`)
and `3.0` (snaps) is unblocked. Before consuming topology, read the `0.4`
session-log entry: the pcurve slot is on the `EdgeUse` rather than the `Edge`,
face normals point **away from material** (so a void's signed volume is
negative), a face's loops wind about its *surface's* normal rather than the
face's, and `Topology::loop_polygon` returns a **chord** polygon — a curved edge
needs the caller to walk the curve.

**`0.5b` and `GATE` both need a `Solid` that is not a test fixture**, and nothing
builds one outside `#[cfg(test)]`: that is task **`0.4b`** (`kernel/ops/
extrude.rs`), filed by `0.4` and claimable now. Taking `0.5b` without it means
hand-building a shell in its tests.

Before writing tests anywhere in the kernel, read the `0.1` session-log entry on
**power-of-two tolerances** and the `0.2` entry on **second differences**:
exact-boundary assertions on distances test `sqrt` rounding rather than the
implementation, and a finite-difference check of a second derivative at `h = 1e-6`
is accurate to only ~1e-4. Both entries also record that the tests were
mutation-checked; that is the standard here, and in `0.2` it found a real bug and
a dead branch that reading the code had not.

`1.0` is done, so **`1.1`** (modal session state machine) is claimable and is the
natural next Phase 1 slot — but read the `1.2` seam note first: `1.1` owns
`session.rs` while `1.2` owns `history.rs`, and whichever lands second cannot wire
them together.

Run **`./scripts/task.sh next`** for what is claimable; it lists in priority order
and is the only non-stale source. A hardcoded list here was wrong within minutes of
being written, which is why there is no longer one.

`0.6` is done, so **`1.2`** (undo/redo) is claimable — it needs only `Document`,
which is now a real, `Clone`-able, `PartialEq` snapshot unit — and **`GATE` waits
only on `0.5b`**. Read the `0.6` entry on the deletion cascade before touching the
model: a snapshot restore is a whole-document assignment, which is what makes `1.2`
a ring of clones rather than a command-inverse scheme.

`0.7` is done, so **`0.8`** (overlay lines), **`4.0`** (gumball) and **`3.0`**
(snaps, which also needs `0.4`) are unblocked. `0.8` and `0.7` both own
`renderer.rs`, which is why they had to serialise; `renderer.rs`, `scene.rs` and
`wasm_api.rs` are unowned again now, so a task touching them must take ownership
in `tasks.tsv` first.

Read the `0.7` entry before consuming the camera: `ray_from_ndc`, `world_to_ndc`
and `pixels_per_metre_at` all return `Option`, `Ray` normalises its direction so
`t` is metres, and screen scale uses view-axis depth rather than euclidean
distance to the eye.

The advice that used to sit here — that `0.7` must run **alone**, because it owns
five files including two wasm-gated ones and is the largest blast radius in wave 1
— held up in practice: it ran on an idle board, and `TOOL-4`'s wasm32 gate is what
proves the app still compiles. **`next` cannot enforce solitude and will keep
offering such a task while other agents are live.** Check
`./scripts/task.sh mine` before starting anything with a wide blast radius.

Set a distinct **`AURORA_AGENT`** before claiming anything; see the
`task-coordination` skill. Two agents sharing a name has already caused one
confused collision.

Note leaves last: `2.0` and `5.0` unblock nothing, so they are the right pick only
for a surplus agent.

**`TOOL-5` is done** (2026-08-05). It was ranked last as a leaf that unblocks
nothing; that stopped being true the moment `done` was found to refuse every
task, so it was moved to the head of wave 1 and taken immediately. Worth
remembering as a scheduling lesson: a "leaf" that everything else must pass
through on its way to being *marked* complete is not a leaf.

The `0.1` design spec that used to sit here is now **implemented**, so `tol.rs`
is the live source rather than this section: `Tolerance { linear, angular, join }`
with private fields and a checked constructor, defaults `1e-7` m / `1e-9` rad /
`1e-5` m, and the six helpers. The two hazards it exists to prevent — the
dot-product formulation of `same_dir` being unable to resolve the angular
tolerance at all, and tolerant comparison not being transitive — are documented
on the impl block and pinned by tests, so they cannot silently regress.

## Session log

**2026-08-05** — `RECUR-IDEAS` pass (as `airglow`). Promoted the top open row,
`IDEA-3` (`Object` has no id, name, layer or visibility), to task **`2.3`**;
design notes in the `2.3` section. The idea names four fields on one struct; the
pass found they have four different homes, and that the obvious action — add four
fields to `scene::Object` — is wrong for three of them:

- **`name` is not missing.** `model::Element` has had one since `0.6`
  (`element.rs:125,166-174`), with a test pinning that it is a label, not
  identity. Restating it on `scene::Object` would give the object panel two
  records of one fact.
- **`layer` is a concept the repo does not have**, not a field. Nothing in
  `crate/src` mentions layers, and `model::Level` is an IFC storey, not a Rhino
  layer. Carved out to the idea list rather than invented inside a wgpu-gated
  struct.
- **`visible` belongs on `Element`, not on `Object`.** Two existing files decide
  it: `scene.rs`/`renderer.rs` are `#[cfg(target_arch = "wasm32")]`
  (`lib.rs:29-32`), so a flag stored there has no host test at all; and `1.2`
  records undo as one `Document` snapshot per command, so a hide kept in `Scene`
  would silently not undo. This does **not** contradict the `2.1` section's
  descriptor argument — the descriptor is how the render side learns the flag;
  the correction is only about where the truth lives.

The deliverable is framed around the divergence bug rather than the field:
`renderer.rs:427-433` and `:523-534` walk `scene.objects` twice, so a filter
applied to one loop and not the other misaligns every dynamic uniform offset past
the first hidden object — and a hidden object that is still pickable is
unexplainable to a user. Draw, `2.2`'s raycast and `Scene::bounds` must read one
predicate. `Lock` is deliberately excluded (its consumer, a selection set, has no
row) and named as the D12 extension instead.

`2.3` is wave 6, blocked on `0.6a` (owns `element.rs`), `2.1` and `2.2` (own
`scene.rs`/`renderer.rs`, and supply the descriptor and the raycast). The
"Known gaps as of baseline" bullet for `IDEA-3` was updated in place — `IDEA-13`
stays open, since the other five bullets still drift.

**2026-08-05** — `RECUR-IDEAS` pass (as `substorm`). **Rejected `IDEA-9`**
(invariant 3 has no implementation) rather than promoting it; no new task row.

At the user's direction this pass took `IDEA-9`, second in the open queue,
ahead of the top row `IDEA-3` — the stated reason being that `IDEA-9` names a
non-negotiable invariant while `0.5b` is claimable right now. The intended
reorder turned out to be unnecessary: **a rejected row leaves the open queue, so
`IDEA-3` is top again with no edit**, and file order stays truthful on its own.
Worth knowing for future out-of-order passes — reorder only when promoting.

The `0.5b` section already carried a note from `airglow` recommending rejection.
That was **not** taken on trust, and re-checking was worth it: all three of the
idea's premises fail, but not all for the reason the note gives.

- **"Nothing in `crate/src` mentions an origin offset" is simply false.** Five
  sites do: `kernel/tess.rs:4`, `uniforms.rs:15-19`, `geometry/mod.rs:208`,
  `pick.rs:9` and `triangulate.rs:20`. The idea was raised against a search that
  missed them, which is the actual defect in it.
- **"`Document` carries no such field" is true and is the design, not the gap.**
  D8 puts render space outside the stored model; a field there would reopen
  `0.6`'s files and add payload to every one of `1.2`'s undo snapshots for a
  value that is a render concern. `MapConversion` (`georef.rs:110`) already
  holds the survey offset a level up — the two are distinct, and conflating them
  is the mistake this row would have led someone into.
- **"`0.5b` has nothing to read it from" was the one substantive claim, and it
  is answered.** The `0.5b` section makes the offset an explicit argument to the
  tessellation entry point, derived at run time and stored nowhere.

**The graph was checked against the prose rather than assumed to match it**, since
that is the failure `IDEA-12` is about: `0.5b` owns `kernel/tess.rs`, and `GATE`
declares `renderer.rs,wasm_api.rs` with deps `0.5b,0.6,0.8,0.4b`. Both halves of
invariant 3 have a named owner and a specified mechanism, so the note in the
`0.5b` section is discharged and is marked as such there.

Also checked, because rejecting a row is exactly when the two records can drift:
`IDEA-13` warns that "Known gaps as of baseline" restates ideas in prose. It does
**not** restate `IDEA-9` (list at line 2605), so there is no second copy to
update and `IDEA-13` is unaffected by this pass.

**One incident, and it is a live hazard rather than a near-miss to shrug at.**
`borealis` appended `IDEA-21/22/23` to `.aurora/ideas.tsv` *during* this session,
while `RECUR-IDEAS` held the claim on that file — legitimately, since the
`idea-capture` skill directs every finishing agent to append there and issues no
claim. Nothing was lost: my read happened to fall after their append, and all 23
rows are present. Had the order been reversed, the whole-file read-modify-write
that is the natural way to edit a TSV would have **silently dropped three rows**.
No gate would have caught it — `done` compiles and tests code, and none of its
four legs reads this file. Filed as an idea rather than fixed here, because the
fix is in `scripts/task.sh` or the skill, neither of which this task owns.

**2026-08-05** — **`0.4` complete (as `borealis`)**, so the critical path
advances to `0.5b` and `3.0` unblocks. `kernel/topo/` gains `handle.rs`,
`store.rs`, `carrier.rs`, `entity.rs`, `topology.rs`, a test-only
`test_shapes.rs`, and a real `validate.rs`; 50 new tests, 429 in the suite at the
time of writing.

**Six decisions the brief did not settle.** The first two contradict the
checklist wording, deliberately.

- **The pcurve slot hangs on the `EdgeUse`, not the `Edge`.** The checklist said
  "`Edge` carries a pcurve slot"; that cannot be right as written, because an
  edge is shared by *two* faces with two different surfaces and one 2D curve
  cannot parameterise both. `EdgeUse { edge, orientation, pcurve }` is also where
  the traversal direction has to live, so the two-uses-per-edge structure was
  needed regardless. A test pins that two uses of one edge carry independent
  pcurves.
- **`Loop` and `Shell` carry no `PersistentName`; everything else does.** Not an
  omission: `0.3`'s `NameRole` is `Body | Face | Edge | Vertex`, so a loop is
  simply not nameable in the scheme, and inventing a role for one would have to
  mean something forever. The naming scheme therefore *decides* which entities
  are nameable — a property worth discovering rather than imposing.
- **Six typed id newtypes, and a second arena.** `VertexId` … `SolidId` are the
  extension `SETUP-2` named (D10) and `0.6` already took for `ElementId` /
  `LevelId`. With the model's two arenas there are now **eight id spaces in the
  crate whose handles are all `(u32, u32)`** — only the type system keeps them
  apart, and a test asserts a `VertexId` and a `FaceId` wrap byte-identical ids.
  `topo/store.rs` is a *typed* arena and duplicates ~100 lines of
  `model/store.rs` on purpose: `kernel/` must not depend on `model/` (the
  dependency runs the other way), and `0.6`'s notes explicitly refused to
  constrain this arena's policy.
- **`Curve`/`PCurve`/`Surface` are enums, not `Box<dyn ParametricCurve>`.**
  Topology is a snapshot unit and `1.2`'s undo ring needs `Clone` + `PartialEq`,
  which a trait object gives neither of. Adding a variant is additive (**D12**);
  the extensions named in `carrier.rs` are NURBS, cylindrical surfaces for Phase
  6, ellipses, and a **2D arc** for `PCurve` once a face is curved.
- **`Solid` carries voids from the start.** Phase 6's boolean subtraction
  produces them directly, and adding the field later would break every
  construction site. The convention that makes it cost nothing: **every face
  normal points away from material**, so a void encloses *negative* signed
  volume and a solid's volume is the plain sum over its shells — no
  special-casing anywhere.
- **Validation compares every distance against `join`, never `linear`.** Stated
  once at the top of `validate.rs`, because mixing them is worse than either
  choice: a vertex accepted as an edge's endpoint at `join` but rejected as lying
  on the adjacent surface at `linear` makes a legitimately built solid
  unrepresentable, and *which* check fires would depend on traversal order. The
  honest consequence, recorded rather than hidden: this is a **topological**
  validator, and a face 1e-6 m off its surface is sound by it.

**Two invariants that are not in the brief, and both earned their place.**

- **Loop winding** — an outer loop must wind anticlockwise about its *surface's*
  normal and holes clockwise, checked by the sign of the loop's vector area. A
  hole ring wound like a boundary passes every other check in the file: each edge
  still has exactly two faces walking it in opposite directions, and the counts
  still give genus 1. What it breaks is *area* — the solid **gains** 8 m3 when a
  hole is punched through it. Found because a test asserting the reversed ring
  must fail came back clean. Sign only, no tolerance: an area compared against a
  tolerance in metres is a category error. When curved faces arrive, the exact
  form of this check is the sign of the **pcurve** loop's area in `(u, v)`, which
  wants a decision recorded rather than a silent change of meaning here.
- **Euler-Poincare** — `V - E + F - R = 2 - 2G`, with the genus *derived*, not
  assumed. It is the one global check: it catches a shell that is locally perfect
  everywhere and still not a closed orientable surface, and it costs four counts.
  The genus-1 fixture (a square prism with a square hole through it) reports
  genus 1 without being told, and a box missing one face reports characteristic
  1, which is no surface at all.

**Deliberately *not* reporting a defect is also a decision.** A shell that fails
a structural check is skipped by the volume/orientation check, because the volume
of an open shell is arbitrary — a box below `z = 0` with its bottom missing
measures negative — and "normals point the wrong way" stacked on "this shell has
a hole in it" sends the reader after a problem that does not exist. That
suppression has its own test, which is what a survived mutation demanded.

**Mutation testing: 16 wrong implementations, all 16 caught — but two only after
the tests were strengthened.** The two survivors are the instructive ones:

- `LOOP_SAMPLES = 5` reduced to 2 (endpoints only) survived, because every edge
  in the suite was straight and every face planar, so no test could tell. The fix
  is a fixture that could not have existed before this task: a triangular face
  with one **arc** edge whose ends sit exactly on the plane and whose middle
  bulges 0.3 m out of it. That test is now the only reason the constant is not 2.
- Removing the "don't judge a broken shell's volume" guard survived, because the
  open-box fixture happened to measure positive. Killing it needed the prism
  built at `z0 = -5`, where the same open shell measures negative — a reminder
  that a suppression is a behaviour, and needs a fixture chosen to exercise it
  rather than whichever one is nearest.

**Ownership notes for the next tasks.** `0.5b` gets `Topology::loop_polygon`
(corner points in traversal order, ready to hand to `0.5a`'s triangulator),
`Face::normal` and `edge_adjacency`; read `loop_polygon`'s doc first, since it
returns a **chord** polygon and a curved edge needs the caller to walk the curve
itself. `3.0` gets `shell_vertices` / `shell_edges` and the carriers'
`distance_to_point`. Neither needs to touch `topo/`. Both can also *use* the
fixtures directly — `topo::test_shapes` is `#[cfg(test)] pub`, so a unit test
anywhere in the crate can build a validated box, L-plan mass, genus-1 prism or
solid-with-a-void in one call rather than rebuilding one by hand.

**The real extrusion operation is still missing, and is filed as `0.4b`.**
`test_shapes.rs` builds prisms — box, concave L-plan, genus-1, void — but it is
`#[cfg(test)]` and belongs to nobody: `kernel/ops/extrude.rs` was not in `0.4`'s
files, and `0.5b` and `GATE` both need a `Solid` they can build outside a test.
The winding, naming and orientation conventions in that file are the reference
for whoever takes it; the code is not.

**2026-08-05** — `0.8` complete (as `australis`, beside `borealis` on `0.4`).
Overlay line pipeline, `shaders/overlay.wgsl`, and `MeshData::edges()`. 15 new
tests, 379 in the suite at the time of writing. Four decisions worth carrying
forward:

- **`edges()` returns edges used by exactly one triangle, not all unique edges.**
  This is the difference between a wireframe and a triangulation dump. A
  `push_quad`'s shared diagonal, and every diagonal `triangulate` puts inside a
  polygon cap, is used twice and drops out; a real corner survives because
  flat-shaded faces do not share vertices, so each of the two faces meeting there
  contributes its own coincident copy. A box is therefore 24 segments over 12
  distinct positions, and the L-shape prism is 36 over 18 — both pinned as tests
  counting *positional* edges, which is the invariant that actually matters and
  is independent of what the triangulator chose. The corollary is recorded on the
  method: a welded mesh returns nothing, so smooth shading would need a
  normal-angle threshold — a body change, not a signature change.
- **A degenerate triangle is skipped whole, not just its zero-length side.** The
  first draft skipped `a == b` per side; a sliver `(0, 1, 1)` then walked `0-1`
  twice and pushed a *neighbouring* good edge's count out of 1, deleting it from
  the wireframe. A gap in a valid face, caused by a triangle that draws nothing.
  Found by a test whose stated expectation was wrong, which is the useful kind.
- **`LessEqual`, not a depth bias, for the depth-tested overlay.** Wireframe
  edges are coplanar with the faces that produced them, so `Less` z-fights. The
  reflex fix is `DepthBiasState`, and **WebGPU rejects a non-zero depth bias on
  line and point topologies at pipeline creation** — it would have been a
  device-lost at startup, invisible to all four `done` gates. Both line pipelines
  are commented so nobody re-adds it.
- **The overlay is a `pub` field, not a `render()` parameter.** `render`'s
  signature is reachable from `wasm_api.rs`, which `0.8` does not own and which
  no task owns at all. Callers `clear()` and refill `renderer.overlay` per frame;
  `render` uploads whatever it finds into one persistent growable buffer
  (`ensure_overlay_capacity`, mirroring `ensure_object_capacity`) and issues two
  draws, depth-tested then on-top. Per-vertex RGBA is what lets wireframe,
  selection, gumball and snap markers share those two draws instead of one per
  colour. `OverlayLines` lives in `geometry/mod.rs` and takes `DVec3`, so it is
  host-tested and is an explicit f64 -> f32 narrowing point alongside
  `ObjectData::new` — the invariant-3 origin offset subtracts on the way in, with
  no signature change.

One gap this surfaced: **nothing in the repo validates WGSL.** Shaders are
`include_str!`'d and compiled by the browser at runtime, so a syntax error in
`overlay.wgsl` survives `cargo test`, `clippy`, `fmt` *and* the wasm32 check, and
first appears as a blank canvas. All three shaders were validated for this task
with `naga::front::wgsl` + `Validator` from a throwaway crate outside the repo
(naga 30.0.0 is already in `Cargo.lock` via `wgpu`, so no dependency was added
here). Filed as a task row rather than left as folklore.

**2026-08-05** — `TOOL-2` complete (as `keogram`, beside `borealis` on `0.4`).
`.github/workflows/ci.yml` and `scripts/task_selftest.sh`, the repo's first
automated gate outside `done`. Three jobs, split so a failure names the layer:
`core` (`pnpm test:core`, `pnpm lint:core`, `cargo check --target wasm32`),
`web` (`pnpm build:wasm:dev` then `pnpm typecheck`), `scripts` (`shellcheck
scripts/*.sh` then the selftest). Four things worth knowing:

- **CI covers two legs `done` structurally cannot.** `done` runs on one agent's
  working tree, so it verifies whatever that tree happens to contain, never the
  merged result — and it has no Svelte leg at all. `pnpm typecheck` is now
  gated, which matters because `Projection` and `StandardView` cross into
  `state.svelte.ts`. The `web` job must build the WASM package first: `pkg/` is
  generated and gitignored, but `tsconfig.app.json` includes `pkg/*.d.ts` and
  `bridge.ts` imports from it, so `svelte-check` cannot resolve the core's
  surface until `wasm-pack` has run. That step doubles as the only check that
  `wasm-pack build` itself still works — `cargo check --target wasm32` does not
  cover wasm-bindgen's own codegen.
- **CI calls the pnpm scripts, not hand-copied cargo lines**, so it cannot drift
  from `done`'s gate. The one exception is the wasm32 check, which has no pnpm
  script; it is commented as mirroring `task.sh`.
- **The selftest is 100 checks and is proven non-vacuous.** It was run against
  six deliberately broken copies of `task.sh` before being trusted: the `TOOL-5`
  `mktemp` template (25 checks red), `TOOL-1`'s trailing-conditional `mine` (1),
  `next` flattened from 3 to 0 (1), the `sed -n '2,25p'` usage regression (4),
  the wasm leg deleted (4), and `offending_files` deleted (2). A suite nobody
  has watched fail is not evidence, so `scripts/task_selftest.sh [path]` takes
  the script under test as an optional argument — that is how those six runs
  were done, and how the next one should be.
- **`shellcheck` found a real defect in the selftest on its first run**: `run
  done A` parses `done` as the loop keyword (SC1010). It is still not installed
  on the machines agents work from, which is precisely why the `scripts` job
  exists. `scripts/task.sh` was already clean, so no edit to a file this task
  does not own was needed.

Assertions are on exit codes, marker contents and stable anchor strings only —
never on full message wording, so the next agent to reword a `done` refusal does
not turn the suite red. The fixture crate has no dependencies and each mode
fails exactly one leg, so "clippy refused" cannot be satisfied by an accidental
test break.

Board: `0.4` is claimed by `borealis`; `0.8`, `1.1`, `4.0`, `1.2` are available.
`TOOL-2` unblocked nothing — it was the last wave-1 leaf.

**2026-08-05** — `5.0` complete (as `corona`). `cplane.rs` holds the frame math:
`world`/`new`/`from_three_points`/`from_normal`, `to_world`/`from_world`,
`signed_distance`/`project`/`contains_point`, `elevate`, and the two `DAffine3`
forms. 27 tests. Four decisions the rest of Phase 5 — and Phase 3, which resolves
`Frame::Cplane` points — should know:

- **`CPlane` is orthonormal; `Plane` (`0.2`) is not, and that is the whole
  difference between them.** A user typing `5,3` means five metres along X and
  three along Y, so the frame map must be an *isometry*; `Plane` deliberately
  allows skew axes so a wall `Face` can carry its own parameterisation. Both
  properties are right, which is why there are two types and not one. The payoff
  is concrete: `from_world` is three dot products, where
  `Plane::search_nearest_parameter` has to invert a 2x2 Gram matrix. `new` takes
  `y_hint` as a *hint* that only picks the half-plane — `CPlane 3Point` picks are
  never perpendicular and a user cannot be asked to make them so.
- **No `CPlane -> Plane` method, on purpose.** `Plane::new(cp.origin(),
  cp.x_axis(), cp.y_axis(), tol)` always succeeds (orthonormal implies
  independent) and a test pins both that and the fact that the two modules agree
  on which way the plane faces. A conversion method would be a second place where
  "which axes does this plane have" is decided — exactly the duplication
  `plane.rs` avoided by refusing to own `from_normal`.
- **The 1/64 pole cone is the point of the arbitrary-axis algorithm, not a
  detail.** No continuous choice of X exists for every normal (hairy ball), so
  every implementation has a seam; the question is where. Branching on a *cone*
  rather than on degeneracy — "cross with Z, else with X" — is what stops a plane
  a hair off horizontal getting a different X axis every frame of a drag. Two
  tests fail under that naive fallback and pass here. Off the poles `world_Z x N`
  is exactly horizontal, which is what keeps text and grid lines level on a
  sloped roof, and matching the DXF constant is what makes an imported frame
  agree with the one AutoCAD or Rhino computed.
- **`elevate` moves along the plane's own normal, not world Z** (they coincide
  only for horizontal frames) and it does **not** re-derive the axes, so it
  composes additively and the arbitrary-axis rule cannot resolve differently at
  the new origin. This is the seam to `model::Level`: a level's frame is
  `CPlane::world().elevate(level.elevation())`, pinned by a test so the Phase 5
  unification needs no second definition. Per **D12**, `CPlane` carries no name
  and no id — naming is a map from name to frame, which is additive, where a
  `name` field would have made every anonymous drag-time frame carry an empty
  string.

**`from_normal` takes no `&Tolerance`, and that is not a breach of invariant 4.**
`new`, `from_three_points` and `contains_point` all take one, because each makes
a tolerant comparison. `from_normal` makes none: its only rejection is "this
vector has no direction at all" — exact zero, non-finite, or a magnitude outside
the band `length()` can square — which is the same fail-closed rule `tol.rs`
applies, and none of it is tolerance-parameterised. The 1/64 branch must *not* be
either: it is an interop constant, and making it tunable would mean a document
whose tolerance was edited silently re-derived every imported frame. A `&tol`
parameter the body never reads would misdescribe the function, so it is omitted
deliberately and recorded here.

`5.0` unblocked nothing (it never did — it was pulled into wave 1 to shorten the
tail), so the board is unchanged: `0.4` remains the critical path.

**2026-08-05** — Design decision + graph correction for `0.5b` / `GATE` (as
`airglow`, at the user's direction; no claim, since this session writes no Rust).
New `### 0.5b` section. **The render offset is derived at run time and stored
nowhere** — no `Document` field, so `model/` stays closed and `1.2`'s snapshots
are unaffected — and it is an explicit argument to the tessellation entry point,
which is forced rather than stylistic: `tess.rs` is pure and `renderer.rs` is
wasm-gated, so tess cannot read a value the render side owns. Three findings that
made the decision worth taking before `0.5b` is claimable:

- **The existing seam comments disagreed.** `kernel/tess.rs:4` calls itself "the
  only place the model-origin offset is applied"; `uniforms.rs:15-19` describes
  the camera half folding it into `view_proj` and says the *caller* subtracts it.
  Each is right about its half, and an agent reading either alone would have
  built half a mechanism.
- **`GATE` could not have been ordered against it.** The caller half lands in
  `renderer.rs`, which `0.5b` does not own. `GATE` now declares
  `files: renderer.rs,wasm_api.rs` instead of `-` and gains a `0.8` dep, leaving
  `renderer.rs` totally ordered `0.8 -> GATE -> 2.1`. Putting the half there
  rather than widening `0.5b` keeps a new edge off the `0.4 -> 0.5b` critical
  path, and closes the part of `IDEA-12` that says `GATE` owned undeclared files.
- **Derived means the cache must treat an offset change as dirty.** That is the
  one defect this choice introduces that a stored field would not, and it
  presents as geometry displaced by a constant with no error raised — so it is
  named in the section rather than left to be discovered.

Also recorded: `2.2` must not assume the offset is constant (retaining
model-space positions sidesteps it entirely), and **`IDEA-9` should be rejected
or rewritten, not promoted** — its premise that invariant 3 is unimplemented and
wants a `Document` field is contradicted by D8, which deliberately puts render
space outside the stored model. Its `outcome` column was left untouched: that
belongs to whoever runs the pass.

**2026-08-05** — `RECUR-IDEAS` pass (as `airglow`). Promoted the top open row,
`IDEA-2` (`add_mesh` drops its `MeshData`), to task **`2.2`**; design notes in the
`2.2` section. Three things the idea text did not carry, all from reading the
code:

- **A readback is not merely awkward, it is closed off.** Both buffers are
  created `VERTEX` / `INDEX` with no `COPY_SRC` (`scene.rs:36,41`), so the
  alternative the idea dismisses in passing would need a usage change, a staging
  buffer and an async map — per frame, across the boundary invariant 6 protects.
- **The raycast belongs in `pick.rs`, not `scene.rs`.** `scene.rs` is
  `#[cfg(target_arch = "wasm32")]` (`lib.rs:31-32`), so an intersection loop
  written there is untestable by the host suite that carries this repo's
  guarantees. That single fact fixes the file split, and with it the ownership.
- **The scale trap is the design content.** `Ray` requires a unit direction, so
  a ray pushed into mesh-local space must be renormalised, after which local `t`
  is not a world distance and nearest-object sorting is wrong under any scaled
  instance — and right on every scene the current seeding path builds. Named as
  the deliverable and as the test that must fail under the mutation.

`2.2` is wave 5, blocked on `2.1` (owns `scene.rs` first; also supplies the
`ObjectId` a hit must report instead of a `Vec` index) and on `2.0` (the
intersectors, and the edge that orders the shared `pick.rs`). `IDEA-8`
(per-object world AABB) is `2.2`'s broad phase and stays open by the
one-idea-per-session rule; the `2.2` section says to judge it against what `2.2`
actually lands rather than promoting it blind. `IDEA-3` also stays open.

**2026-08-05** — `RECUR-IDEAS` pass (as `keogram`). Promoted the top open row,
`IDEA-1` (object ids are `Vec` indices), to task **`2.1`**; design notes in the
`2.1` section. Two findings the idea itself did not carry, both from reading the
code rather than the idea text:

- **The generational arena already exists.** `0.6` landed `model::Arena<T>`
  (`model/mod.rs:64`), fully tested. `2.1` is "adopt it", not "build one" —
  written into the section because the obvious reading of `IDEA-1` is to hand-roll
  a second slot vector in `scene.rs`, producing a third id space.
- **The task is bigger than the idea implies, in one specific place.**
  `renderer.rs:340-347` derives the dynamic uniform offset from a *dense*
  `enumerate()` index; an arena iterates sparsely. That mapping is a real decision
  and is now the named deliverable, so it cannot be skipped by accident.

Consequently `2.1` owns `renderer.rs` and `wasm_api.rs` as well as `scene.rs`
(call sites; the `done` gate builds wasm32 since `TOOL-4`), and depends on `0.8`
and `GATE` for file ordering — wave 4, currently blocked. `IDEA-2` and `IDEA-3`
touch the same file and stay open by the one-idea-per-session rule; the `2.1`
section records that they must be sequenced behind it by a dep edge rather than
given overlapping `files`, which is the `IDEA-4` defect.

**2026-08-05** — `0.5a` complete (as `corona`). `triangulate.rs` now does holes:
`triangulate_with_holes(outer, holes)` plus `flatten_rings` for the index space,
`TriangulationError` for failure, and the existing `triangulate` kept intact as a
wrapper since `extrude.rs` calls it and belongs to nobody. 24 tests, no new deps.

Three decisions the next agent should not re-litigate:

- **The bridge is chosen by visibility search, not by earcut's ray cast.** This
  is a deliberate departure from the sketch in this file, and it is not a
  preference. Eberly's construction — ray `+x` from the hole's rightmost vertex,
  bridge to the first edge it hits — assumes it is aiming at a *simple* polygon.
  After the first hole is bridged the ring is no longer simple: it contains
  slits, and the ray happily hits one. The second hole then bridges to a vertex
  the first bridge already used, and three traversals of the ring meet at that
  point. **Ear clipping cannot cross such a pinch: no ear exists anywhere on the
  ring**, so a perfectly ordinary plan — a 10×10 slab with three rectangular
  openings — fails outright. Not a tolerance issue and not fixable by nudging
  the tie-breaks; I built the ray-cast version first and it dead-ends here.
  Searching for the nearest mutually visible pair costs a quadratic scan per
  hole (tens of vertices on a face outline, so: nothing) and lets the choice
  *prefer a vertex no other bridge has taken*, which is what actually removes
  the failure. Holes still queued are obstacles for the search, which is also
  what retires the need to order holes right-to-left.
- **A vertex sitting exactly on an ear's corner is judged by direction, not by
  position.** Bridging duplicates positions by construction, so the usual
  "does any reflex vertex lie inside this ear" test keeps hitting points that
  are on the boundary — where it cannot decide, and answers *blocked*. Asking
  instead whether either polygon edge leaving that vertex turns into the ear is
  the correct local test. This is load-bearing, not defensive: with it, 4000
  random layouts all triangulate; without it, 369 of them fail. Both the
  deterministic sweep and a minimal two-hole regression pin it.
- **Ear clipping is checked against its own area before returning `Ok`.** Given
  a self-intersecting outline it does not stall — it clips two plausible ears,
  runs out, and returns a wrong mesh. Comparing the emitted area with the area
  the rings enclose turns that into `NotSimple`. That check is the reason this
  function returns a `Result` at all: a silently wrong cap is far worse than a
  reported failure, and `tess.rs` will be the only thing standing between it and
  the screen.

Testing note for `0.5b`: assertions here compare the triangulation against an
independent crossing-number containment test over a sample grid, not against
hand-picked probe points. Probes are actively misleading for this algorithm — a
probe can land exactly on a bridge, where "strictly inside" is false on both
sides and a correct triangulation looks broken. An area sum alone is no better,
since it cannot see a gap paired with an equal overlap.

**2026-08-05** — `2.0` complete (as `borealis`). `pick.rs` holds `ray_triangle`,
`ray_aabb`, and the `Aabb` / `TriangleHit` / `AabbHit` types; 24 tests. All four
`done` gates were clean for `pick.rs`, and `done` was `--force`d: the only red in
the tree was `geometry/triangulate.rs`, held live by `corona` on `0.5a`. That is
D11 working as designed — the shared tree compiled their in-flight edits with
mine — and the forced reason is recorded in `.aurora/done/2.0`.

Decisions Phase 2, `3.0` and `4.0` need to know about:

- **The edge-on test is `|d . n_hat| <= angular`, not `|det| < EPSILON`.** The
  Möller–Trumbore determinant is `-d . n` with `n = (b-a) x (c-a)`, so it carries
  the triangle's *area*: it is in m², and an absolute epsilon therefore tests an
  angle that drifts with triangle size. At the textbook `1e-8`, every triangle
  under ~1e-4 m on a side is declared edge-on from every direction and becomes
  permanently unpickable — not hypothetical, since tessellating an arc at
  `Tolerance::linear` emits exactly such slivers. Dividing by `|n|` leaves the
  sine of the angle between ray and plane: dimensionless, scale-free, and the
  thing `Tolerance::angular` is for. Two tests pin it, and both fail under the
  absolute-epsilon mutation. Same shape of argument as `sin_angle_between`.
- **Back faces are hits**, with `TriangleHit::front_facing()` reporting the side.
  An architectural model is routinely viewed from inside a room, where every
  surface presents its back face; culling in the intersector would make building
  interiors unpickable. Whether to *ignore* back faces is a selection-policy
  question for Phase 2, and the flag is what lets it be answered there.
- **`ray_aabb` handles a zero direction component explicitly** rather than by the
  branchless `1/0 -> inf` slab trick, which computes `0 * inf = NaN` for a ray
  lying in a slab's boundary plane and drops it. Top/front/side views generate
  axis-aligned rays like that all day, so this is a common case, not an exotic
  one. The test fails under the branchless mutation.
- **`ray_aabb` takes no `Tolerance` and returns a `t_enter` clamped to 0.** The
  slab arithmetic has no comparison a tolerance would soften; what a caller wants
  is a box widened by the *click radius*, which is a screen-space quantity
  needing `pixels_per_metre_at` — so callers expand the `Aabb` and `pick.rs`
  stays camera-free. The interval is against the half-line, not its carrier, so
  an origin inside the box enters at 0 and sorts first.
- **`Aabb` lives in `pick.rs` for now.** It is f64, checked, and allows zero
  extent on an axis (a flat slab, a footprint, a vertex). `MeshData::bounds`
  remains f32 and mesh-local — a different thing, on the GPU side of invariant 2.
  If a second consumer appears (a BVH, `0.8`'s overlay culling), moving it is a
  mechanical change; duplicating it is not.
- **Möller–Trumbore is not watertight**, and is not being made so. Barycentric
  bounds are inclusive, so a ray through a shared edge hits both triangles and
  nearest-`t` breaks the tie; float error can still open a crack, but a crack is
  orders of magnitude narrower than the pixel radius a click carries, and the
  exact-surface refine decides the final answer anyway. A watertight formulation
  (Woop et al.) is a different algorithm and is not needed to resolve a click.

**2026-08-05** — `0.7` **and** `TOOL-5` complete (both as `borealis`, alone on the
board; the second was an explicit user override of the one-task-per-session rule,
taken because `0.7` could not be *marked* done until the tooling was fixed).
**`0.8`, `4.0` and `3.0` are unblocked.**

`0.7` was finished and verified first, then sat blocked: `./scripts/task.sh done`
was refusing **every** task on GNU coreutils via a `mktemp` bug, so the marker
could not be written. `scripts/task.sh` belongs to `TOOL-5`, so `0.7` did not
touch it — the claim was held and the blocker reported instead of edging into
someone else's file. `TOOL-5` then fixed it and both markers were written by a
gate that genuinely ran. Details in the `TOOL-5` section.

All four gate checks pass: 298 host tests (up from 280),
`clippy --all-targets -D warnings`, `cargo fmt --check`, and
`cargo check --target wasm32-unknown-unknown`. `pnpm build:wasm:dev` and
`pnpm typecheck` were also run, since this task changes the JS-facing signatures.

**Environment note for the next agent:** the toolchain was installed from nothing
at the start of this session (Arch distrobox on a SteamOS host). `rustup`,
`wasm-pack` and `pnpm` are present; the wasm32 target is installed, so `done`'s
`TOOL-4` gate now actually runs instead of printing `SKIPPED`. Every task marked
done before this session was verified with that gate silently disabled.

**The camera, `uniforms`, `scene`, `renderer` and `wasm_api` are now f64 to the
GPU boundary**, and `camera.rs` gained `Ray`, `ray_from_ndc`, `world_to_ndc` and
`pixels_per_metre_at` (25 camera tests, 5 uniform tests). Decisions worth keeping:

**The three new query entry points all return `Option`.** `ray_from_ndc` is
`None` on a non-invertible projection, `world_to_ndc` on a point at or behind the
perspective eye (`w <= 0`), `pixels_per_metre_at` on a degenerate viewport or a
point at/behind the eye. The behind-the-eye case is the one that matters: the
perspective divide mirrors such a point through the origin, so a bare `DVec3`
return would place a snap marker or gumball handle on the *opposite* side of the
screen with no error anywhere. Per D12 the stricter form is the one to pick now —
`3.0`, `4.0` and `2.0` all have a "no hit" path already, so `None` folds into it.

**`Ray` has private fields and a checked constructor**, matching `Tolerance` and
`Arc`/`Plane` rather than `Line`. The invariant is that `direction` is unit
length, which is what makes the ray parameter `t` a distance in metres — picking
compares `t` across candidates and snapping converts it to pixels, and both are
wrong by an arbitrary factor if a caller can pass an unnormalised direction.
Deliberately **not** unified with `kernel::geom::Line3`: that is a *bounded*
segment on `[0, 1]` with an unnormalised parameter and no direction invariant.

**`pixels_per_metre_at` uses depth along the view axis, not euclidean distance to
the eye, and takes no `aspect`.** The perspective divide uses view-space z, so an
off-axis point has a larger euclidean distance than depth and would be scaled too
small — the classic constant-screen-size bug this repo already warned about under
Phase 4. `aspect` is unnecessary because pixels are square, so the scale is
isotropic and the vertical measure fixes it. Both are pinned by tests.

**One unprojection path serves both projections.** The ray is built by
unprojecting the near and far plane points at the given NDC, so perspective
yields rays diverging from the eye and orthographic yields parallel rays with
differing origins, with no branch. Note ortho near sits at `-z_far`, so ortho ray
origins are far behind the model; `t` stays monotonic in depth, which is all
picking needs.

**`Object::transform` is now `DMat4` and `Scene::bounds` returns `DVec3`.** Where
an object sits is a model coordinate (invariant 2); the mesh it instances stays
f32, because that is vertex data already resident on the GPU. Mesh-local bounds
are widened rather than the placement narrowed.

**`uniforms.rs` is the single f64 -> f32 narrowing point**, which is why its
constructors now take `DMat4`/`DVec3` while the `Pod` struct fields stay `f32` —
WGSL has no f64 at all, so the narrowing is forced and only its *location* was
ever in question. The invariant-3 origin offset is **not** anticipated with a
parameter: subtracting it upstream and folding it into `view_proj` needs no
signature change here, so `0.5b`/`GATE` can add it without a breaking change.

**The JS boundary widened to f64 and nothing in the chrome moved.** A JS `number`
*is* an f64, so the old `f32` parameters narrowed coordinates for nothing;
`pkg/aurora.d.ts` still reads `number` for every one of them. The exception is
`addExtrusion`'s footprint, which stays `&[f32]`/`Float32Array` — widening it
would change the generated TS type and break `state.svelte.ts:95`, a file this
task does not own, and the values feed `geometry::extrude`, which is f32 and is
deleted at `GATE` (D9). Flagged rather than papered over.

**A test that was green for the wrong reason, found by mutation.** The first
version of the precision test round-tripped NDC -> ray -> world -> NDC and
asserted sub-micron drift at the 1e4 m model bound. It passes with an **f32**
view-projection, because a round trip through one matrix and its inverse cancels
that matrix's own error — it was measuring mutual inversion, which another test
already covers. Rewritten to measure absolutely, against a known world point: the
centre ray must pass through the pivot. That version fails with an f32 matrix by
**0.32 mm at 1e4 m**, which is 32x `Tolerance::DEFAULT_JOIN` — snapping would be
deciding vertex identity on numbers noisier than the identity test itself. That
number is the concrete answer to "why is this task worth doing".

Three other mutations were checked and each is caught: euclidean-instead-of-depth
screen scale (2 tests), dropping the `w <= 0` rejection (1), and skipping the ray
normalisation (3). One assertion was also found vacuous while writing it —
`Ray::new` on a `1e-300` direction — because `length()` squares components and
`1e-600` underflows to zero, so the constructor refuses it. Both sides of that
boundary are now pinned.

**Two pre-existing clippy errors fixed in `wasm_api.rs`** (`type_complexity` on
the rAF closure slot, `manual_is_multiple_of` on the footprint check). Neither was
mine and neither is visible to `pnpm lint:core`, which does not pass `--target
wasm32`; they only appear under wasm32 clippy. Fixed because they sit in a file
this task owns and would otherwise ambush `TOOL-2`'s CI.

**`renderer.rs`, `scene.rs` and `wasm_api.rs` are unowned again** now the f64 work
is through them, exactly as the ownership resolution said. Any later task touching
them must take ownership explicitly in `tasks.tsv` first — `0.8` already owns
`renderer.rs` and may now proceed.

**Coordination infrastructure added after the two tasks, at the user's direction
and outside any claim** — the `task-proposal` and `idea-capture` skills,
`.aurora/ideas.tsv`, the standing `RECUR-IDEAS` row, and the `RECUR-*` guard in
`task.sh`. Recorded here because that last one **edited `scripts/task.sh` with no
claim held**: `TOOL-5` was already done, so the file was unowned, and the change
is process tooling rather than roadmap work. It is the same category as the
skills themselves (`task-coordination` calls review, docs and CI "non-graph work
[that] needs no claim"), but the file has an ownership history, so it is called
out rather than left for someone to find in a diff. If another agent was mid-flight
in `task.sh` at that moment the edit would have collided — the board was idle,
which is the only reason it was safe.

**On `TOOL-5`, briefly** (its own section has the detail): the `mktemp` template
was one bug, but the useful finding is that three consecutive tooling tasks each
extended `done` without leaving a test that runs it *green*, so a fault on the
success path survived all three. `done` now names the offending **files** on a
failure, normalised to repo-relative form so they can be compared directly with
the `files:` column in `tasks.tsv`, and it no longer advises crate-wide
`cargo fmt` over other agents' in-flight work.

**2026-08-05** — `0.6` complete (as `australis`, alongside `borealis` on `0.2` and
`corona` on `1.0`), so **`1.2` is unblocked and `GATE` now waits only on `0.5b`**.
`model/` holds `store.rs`, `unit.rs`, `property.rs`, `georef.rs`, `level.rs`,
`element.rs`, `document.rs`; 86 new tests, 280 in the suite.

**Scheduling note first, because it changed what got built.** `next` listed `0.7`
top and I claimed it, then released it unstarted: `PLAN.md` says `0.7` must run
**alone** (41% of host tests at risk across five files, two wasm-gated) and two
agents were live. `0.6` was the highest-value task compatible with a 3-agent board.
The board and the design notes disagreed, and the notes were right — see the
tooling finding at the end.

Six decisions that were not in the brief and are now load-bearing:

**Typed ids, and the model has its own arena.** `ElementId` / `LevelId` are
newtypes over `EntityId`, the extension `SETUP-2` left room for (D10). This is not
tidiness: the model's element arena, the model's level arena and `0.4`'s topology
arenas are **three id spaces whose handles are all `(u32, u32)`**, and a test pins
that the first element and the first level have *byte-identical* `EntityId`s. Without
the newtypes, passing one where the other belongs compiles, resolves to something,
and is undetectable at run time. `store.rs` is the model's own arena and is
deliberately **not** `0.4`'s — nothing here constrains their allocation policy.

**`Element::solid` stays a raw `EntityId`.** It indexes `0.4`'s solid arena, whose
id space this layer must not pretend to validate. If `0.4` adds a `SolidId`
newtype, this field follows it; inventing one here would pre-empt their decision.

**Quantities convert by the power of their dimension.** One square metre is 10.76
square feet, not 3.28. `PropertyValue` therefore carries its dimension in its
*type*, `Unit::convert_from_metres` takes an explicit exponent, and there is no
public bare factor to multiply by. A linear conversion of an area is the classic
takeoff bug and it is silent, because the number looks plausible.

**`ProjectedCrs` nests inside `MapConversion`** rather than sitting beside it on
`Document`. Matches IFC (`IfcMapConversion.TargetCRS`) and makes "coordinates with
no CRS" unrepresentable. Name and EPSG code cannot disagree, because each
constructor derives one from the other.

**The axis pair is stored as read and normalised on use.** IFC's
`XAxisAbscissa`/`XAxisOrdinate` are direction *components*, so a file may carry
`(3, 4)`. Normalising at construction exports different numbers than were imported;
not normalising at all lets the vector's length multiply into the transform and
scales the site by 5. Both are real, so the numbers are preserved and `basis()`
divides the length out — with **`hypot`, not `sqrt(a*a + b*b)`**. That is the one
place this module deliberately does *not* inherit `tol.rs`'s documented ~1e154
fail-closed band: squaring creates that band, and `hypot` does not square. A
`(3e200, 4e200)` pair normalises correctly and is tested.

**`scale` applies to all three axes.** IFC4's single `Scale` is documented as a
length-*unit* conversion, which is isotropic, so the transform is a similarity —
tests assert it multiplies every distance by exactly `scale` and preserves angles.
IFC4.3's `ScaleY`/`ScaleZ` are additive (**D12**); redefining `scale` as
"horizontal grid factor" later would silently reinterpret every stored document.

**Deletion cascades in one direction only, and the asymmetry is the point.**
Removing a host removes its openings — an opening is a hole *in something* and has
no meaning alone (IFC's `IfcRelVoidsElement` is an ownership relation). Removing a
*level* keeps its elements and clears their reference: an element's coordinates are
its own, and deleting a storey from a browser must not delete the building. The
voiding relation is stored in both directions for O(1) traversal either way, so
`Element`'s relation setters are crate-private and `Document::validate` exists to
prove the two halves agree — the model-layer counterpart to `topo/validate.rs`.
`ElementClass::Opening` is the only class that cannot host, which is what keeps
the relation **acyclic by construction** rather than by a cycle check.

Three things worth carrying forward, all found by mutation-checking 20 wrong
implementations rather than by reading the code:

1. **A coercion test that only uses `Text` proves nothing.** Reimplementing
   `PropertySet::length` as "return the magnitude" passed the whole suite: `Text`
   has no magnitude, so it was still refused, but an `Area` read as a `Length`
   would have come back wrong by an entire dimension. The dangerous variants are
   the ones that *share* a representation. Now every non-matching accessor is
   asserted against every variant.
2. **Iterating an arena must yield the slot's live generation.** Returning
   `generation: 0` from `iter()` also passed everything, because no test walked an
   arena with a *recycled* slot — every generation in the fixtures was still 0.
   Any caller that collects ids by walking (`remove_level`, the validator, an
   exporter) would silently skip the recycled entity. The test now reuses a slot
   first and asserts the yielded id resolves to the value it was yielded with.
   **Fixtures whose state is all-default cannot detect a state-dependent bug** —
   the same trap as `0.1`'s power-of-two tolerances, one layer up.
3. **`u32::from_str` accepts a leading `+`.** Dropping the digit check in the EPSG
   parser passed, because `"EPSG:+25832"` parses. Rejected now and pinned, per D12:
   accepting a spelling later is backwards compatible, withdrawing one is not.

**Tooling hazard, and it is not hypothetical: `cargo fmt` takes no path and
rewrites the whole crate.** I ran it and it reformatted `kernel/geom/arc.rs` and
`line.rs` — `borealis`'s files, mid-flight. No damage this time (their next write
was 7 seconds later and won), but the next agent may not be so lucky. Use
`rustfmt src/<your files>` while the board is live. The related consequence is
worse and belongs in the collision-risk table: **`lint:core` runs
`cargo fmt --check` crate-wide, so your `done` gate depends on every other agent's
files being formatted** — a refusal there is very likely not yours. `blame_context`
already lists the other live claims on *every* failing leg, fmt included, so
attribution is not the gap; **naming the offending file** is. Worse, the remedy the
fmt leg prints is the crate-wide `cargo fmt` that caused this in the first place.
`TOOL-5` fixes both.

**Second incident, same root cause, and this one destroyed work.** The `Edit` that
inserted this very entry used `## Session log` *plus `0.2`'s opening line* as its
anchor and did not restore the latter — so `borealis`'s entry lost its date, its id
and its attribution, and stood truncated mid-sentence until it was noticed and
restored verbatim. Two incidents in one session, both from reaching past the
boundary I owned: `cargo fmt` with no path, then an `oldString` spanning another
agent's prose.

The lesson is narrow and worth obeying literally: **when appending to this log,
anchor only on `## Session log` and the blank line after it.** Never include the
next entry's first line in an `oldString`. Nothing in the repo will catch you —
`done`'s four gates compile and test code, and none of them reads prose, so a
deleted paragraph is invisible to tooling and survives until a human reads it. The
session log is the one artefact where the *only* safeguard is the edit anchor,
because `PLAN.md` is shared by convention and no task owns it.

**2026-08-05** — `0.2` complete (as `borealis`), so **`0.4` (topology) is now
unblocked and is the critical path**. `kernel/geom/` holds `coord.rs`, `line.rs`,
`arc.rs`, `plane.rs`; `geotrait.rs` was not touched — `SETUP-2`'s contract held
without amendment, which is the strongest evidence yet that the contracts commit
was worth doing. 65 new tests.

Decisions `0.4` and `3.0` need to know about:

- **`search_nearest_parameter` clamps to the parameter range.** Truck searches the
  unbounded carrier; we do not. Every caller — picking, snapping, and `0.4`'s
  "loops lie on their surface" check — asks how far a point is from geometry that
  *exists*, and an unclamped parameter reports a nearest point off the end of the
  edge, so a vertex a metre past an edge would validate as lying on it. `Plane` is
  the exception because it is genuinely unbounded: trimming is the `Face`'s job,
  not the surface's.
- **`Arc` is deliberately not `Transformed`.** An affine with non-uniform scale or
  shear maps a circle to an *ellipse*, which the type cannot represent, and
  `transform_by` has no failure channel — an infallible impl would have to return
  a plausible wrong circle. `Arc::try_transform(trans, tol)` returns `None` unless
  the linear part is a similarity (mirrors accepted; they map circles to circles).
  `Plane` *does* implement `Transformed`, because any invertible affine still
  yields a plane. If a later task wants one trait bound over all geometry, this is
  the asymmetry to design around, not to paper over.
- **No `Plane::from_normal`.** Picking a reference `u` from a normal alone *is* the
  arbitrary-axis algorithm, which `5.0` owns in `cplane.rs`. A second copy here
  would be a second definition of "which way is up on a horizontal plane" and the
  two would diverge the first time either was touched.
- **`Invertible for Plane` swaps `u`/`v`** (truck's convention) rather than
  negating an axis. Both flip the normal, but the swap is an involution that maps
  `subs(u, v) -> subs(v, u)`, so an existing pcurve is corrected by swapping its
  components — no arithmetic, no mirrored parameterisation.
- **`Line<P>` is generic over a local `Coord` trait** (`geom/coord.rs`, ~40 lines,
  no new dep). glam ships no trait shared by `DVec2` and `DVec3`, and pinning
  `DVec3` would have made `Edge`'s pcurve inexpressible — exactly what
  `geotrait.rs`'s associated types exist to avoid. It is not a general
  linear-algebra abstraction and must not become one.
- **Degenerate queries return `None`, they do not guess.** A zero-length segment,
  a point on an arc's axis, a `NaN` coordinate: the *nearest point* may be obvious
  while the *parameter* is undetermined, and inventing one would let a degenerate
  edge match anything. Follows `tol.rs`, where a zero vector has no direction.

Two things found by mutation-checking 16 wrong implementations rather than by
reading the code, both worth carrying forward:

**The axis test in `Arc` cannot be an equality test.** `wrapped_angle_of` first
rejected the axis with `u == 0.0 && v == 0.0`, which never fires: the frame comes
out of a normalisation, so a point genuinely on the axis projects to ~1e-17, and
`atan2(1e-17, -1e-17)` is a confident answer assembled from rounding noise.
Threading `&Tolerance` in and refusing below `linear` is the fix — and it is why
`search_nearest_parameter` needs a tolerance argument at all for an otherwise
closed-form curve.

**`from_three_points` had an unreachable orientation branch.** It tested
`angle_b > angle_c` and flipped the frame; a mutation disabling the flip changed
nothing, because three points on a circle appear in the same cyclic order as the
winding of their triangle — so in the `ab x ac` frame a positive sweep from `a`
*always* reaches `b` before `c`. The branch is gone, the theorem is documented,
the condition survives as a fail-closed guard (the sweep is written straight into
the field, bypassing `Arc::new`'s range check), and it is now pinned by a test
sweeping 80 three-point configurations which asserts that both senses actually
occur — without that last assertion the loop only exercised the anticlockwise
half and the test was weaker than it looked.

Of the 16 mutations, 14 were caught and 1 exposed the real bug above. The
surviving one is `Arc::new`'s zero-length axis check, which turns out to be
redundant: both zero cases are also rejected downstream, but only via `0/0 = NaN`
propagating through the normalisation. Kept as defence-in-depth with a comment
saying so, because that is too subtle a thing for the rejection of zero input to
rest on.

Also worth knowing before writing kernel tests: the `0.1` power-of-two warning has
a sibling. A central *second* difference divides by `h^2`, so f64 cancellation
error grows as `eps / h^2` — a finite-difference check of `der2` at `h = 1e-6` is
accurate to only ~1e-4. The derivative tests use `h = 1e-6` for `der` and
`h = 1e-4` for `der2`, where truncation and cancellation balance at ~1e-8.

Left for `0.4` rather than guessed at: the `Curve` / `Surface` **enum** an `Edge`
and a `Face` will store. It belongs in `topo/`, which `0.4` owns outright, and
guessing its variants here would freeze a taxonomy for zero parallelism gain —
the same reasoning `SETUP-2` applied to `PersistentName`. Also deferred, and named
per D12 so the room is on record: **2D arcs** (`Arc` is `DVec3`-only, which is
enough while every face is planar — a cylindrical face's pcurve will need one) and
**ellipses** (the shape `try_transform` currently refuses).

**2026-08-05** — `1.0` complete (as `corona`, alongside `borealis` and
`australis`), so `1.1` unblocks. 54 tests over `parser.rs` and `registry.rs`, plus
one doctest; 129 host tests in the tree with the neighbours' work. Also recorded
**D12** and added it to `AGENTS.md` as invariant 8 at the user's instruction:
prefer the design that will not need a breaking change later, and *name* the
extension you are leaving room for.

Design notes are in the `1.0` section; three things worth surfacing here.

**A `next`-order override, deliberate.** `next` listed `0.7` first and it unblocks
three tasks, but the collision-risk table says run it alone and two agents were
mid-flight, one on the critical path. Taking it would have kept the shared tree
red through their `done` gates. Took `1.0` instead, per the documented 2–3 agent
recipe. The lesson for the next reader: `next` ranks by unblocking leverage and
knows nothing about who else is live — the table is the second half of the input.

**Two functions disagreed about `r5`, and the tests found it.** Character rules
said "valid command name"; the lexer said "relative distance" and errored. Either
answer alone is defensible, but the registry validates names *through* the parser,
so the disagreement meant a name could be registered that no user could type.
`is_command_word` now shares `take_prefixes`/`looks_numeric` with `parse` instead
of restating the rules, and a test asserts the equivalence over a corpus. This is
the shape of bug that only appears when one rule is written twice.

**Two of my own test assertions were wrong, not the code**, and both were worth
keeping as documentation once corrected. `parse("NaN")` returns `Word("NaN")` —
an alphabetic token is a word, and the finiteness invariant is about numbers in
the *output*, so the test now states that property rather than demanding an error
from a specific spelling. And `resolve("L")` is `Line`, not ambiguous, because an
exact alias shadows a prefix; that interaction now has its own named test instead
of being a surprise in a fixture.

**2026-08-05** — `0.1` complete (as `borealis`), so the critical path advances to
`0.2`. Two contract questions had to be settled rather than guessed, both recorded
in `tol.rs`:

**`same_dir`/`parallel` normalise their inputs.** The stub said "cross-product
magnitude <= angular", which is only an angle for unit vectors —
`|a x b| = |a| |b| sin(theta)` otherwise, so the effective tolerance would drift
with vector length. `geotrait.rs:30` documents `derivative` as *unnormalised* and
possibly zero, so non-unit input is the norm, not the exception. Magnitudes are
now divided out, and a zero-length vector is directionless (false against
everything, including itself) rather than matching every direction in the model.
Normalising happens *before* the cross product: `length()` squares, so two
vectors of magnitude 1e150 a hair apart have cross components near 1e290 whose
squares are `inf`, and a divide-afterwards implementation calls genuinely
parallel vectors non-parallel. Outside roughly `[1e-154, 1e154]` the length
itself over/underflows and the pair is treated as directionless — ~150 orders
outside the ±1e4 m domain, so documented and tested rather than pre-scaled
against.

**Exact-boundary assertions on distances are rounding tests unless the tolerance
is a power of two.** `(DVec3::Z * 1e-5).length()` is `1.0000000000000000818e-5`,
i.e. *over* the tolerance, because `length()` is `sqrt(dot)`. A first draft
asserting `points_join` at exactly 1e-5 failed for this reason, and a sibling
test only passed by luck. Inclusivity of `<=` is now pinned with power-of-two
tolerances measured from the origin (`2^-17` for points, `2^-30` for directions,
the latter with the vector built directly instead of via `cos`/`sin`); every
other distance assertion uses a margin. Worth knowing before writing tests in
`0.2`/`0.4`.

Tests were mutation-checked rather than assumed: nine wrong implementations
(dot-product formulation, no normalisation, dropped sign guard, `<` for `<=` on
each of the three scales, `join`/`linear` swapped, component-wise `same_point`,
relative `near_eq`) each fail at least one test. The first pass caught eight; the
angular boundary was the gap, which is what prompted the `2^-30` test.

**2026-08-05** — `0.3` complete (as `australis`, alongside `borealis` on `0.1` and
`corona` on `1.0`). `PersistentName { from: FeatureId, role: NameRole }`, 11 new
tests. The design decision worth carrying forward: **faces are the only entities
with a derivation of their own, and every other entity is named by the set of
faces that generates it** — `Edge([FaceRole; 2])`, `Vertex([FaceRole; 3])`,
canonically sorted by their constructors. Two consequences that are the whole
point:

- An entity found by two different traversal orders gets **one** name, not two.
  `edge(a, b) == edge(b, a)` and all six vertex permutations collapse. An
  unnormalised pair would have handed the same edge two names depending on which
  adjacent face the traversal reached first — a naming scheme that silently
  aliases is worse than none.
- `FaceRole::Sweep { profile_edge }` indexes the **input wire**, never the output
  shell or an arena slot. Input ordinals are what the user's sketch determines and
  therefore what survives regeneration; output indices shuffle on every rebuild.
  Naming by position in the result is exactly the FreeCAD mistake.

`edge`/`vertex` return `Option` and reject repeated faces: a face bounds no edge
against itself, so that input is a caller bug, and accepting it would collapse two
real entities onto one name. `generators()` reads the faces back out as a slice
(hence arrays rather than tuple variants) because `0.4`'s `validate.rs` has to
check a name against the adjacency the topology actually recorded. `Copy`, 32
bytes, no `String` — a name is structural data; rendering it for a human must not
become the identity.

Deliberately **out of scope**, so it reads as a decision: vertices where four or
more faces meet (non-generic; no extrusion produces one) and boolean-derived
faces. Both are additive — a new `FaceRole` variant does not invalidate stored
names provided existing variants keep their meaning — but the first Phase 6
boolean that creates a 4-face vertex needs a decision here, not a guess.

Process note: `done` refused twice, both times correctly and both times for
`tol.rs`, which `borealis` held mid-flight — first red tests, then a stale
`rustfmt`. Polled and retried rather than reaching for `--force`, and did not run
`cargo fmt` across the tree, since that would have rewritten a file owned by
another live claim. `TOOL-3`'s attribution block made the diagnosis immediate: it
named the owner and the file without a single manual cargo run. That is the
scheduling half of D11 working as designed — cost about six minutes of waiting,
and the escape hatch is still unused.

Also wrote the **one-task-per-session** rule into `AGENTS.md`, the
`task-coordination` skill and the agent rules below. It was already the practice;
it was nowhere in writing, and the pressure to break it is real — `next` listed
five claimable tasks the moment `0.3` completed, several of them small. The cost
of breaking it is not tidiness but context: a second task inherits the first
task's files and test output rather than a fresh read of `PLAN.md`, and that is
when an agent starts working from a half-remembered tolerance or ownership
boundary instead of the file in front of it.

**2026-08-05** — `TOOL-4`, plus the `0.7` ownership resolution. Widened `0.7` to
own all five files it actually has to edit (`camera.rs`, `uniforms.rs`,
`wasm_api.rs`, `scene.rs`, `renderer.rs`) rather than adding an integration task,
because the alternative required knowingly leaving the wasm build red for a window
and using `--force` on its very first outing — normalising the escape hatch
immediately. `0.8` keeps its dependency on `0.7` and the rationale in `tasks.tsv`
was corrected: it is no longer "avoid a file conflict" but hard serialisation,
since both own `renderer.rs`.

Then closed the silent-breakage half with tooling instead of documentation:
`done` now runs `cargo check --target wasm32-unknown-unknown` as a fourth check,
skipping with a notice when the target or `rustup` is unavailable so a
differently-provisioned machine is not blocked. The verification chain was
flattened from nested conditionals into independent sequential blocks first, so
the fourth check did not add a fourth indentation level. The assertion that
matters: the harness compiles a crate broken *only* inside
`#[cfg(target_arch = "wasm32")]` and confirms host `cargo test` passes while
`done` refuses — without that, the check could have been inert and nobody would
have known.

Also had `claim` warn when an owner already holds another live claim, and wrote a
naming convention into the `task-coordination` skill (distinct aurora-vocabulary
names; explicitly not `opencode` / `agent` / `-1` / `-a`, which is what two agents
pick independently). This session's own collision is the motivating case. Now
running as `borealis`. Harness up to 54 checks, preserved outside the repo for
`TOOL-2`.

**2026-08-05** — `SETUP-2` complete, so both setup commits are in and the fan-out
is open: eight tasks claimable, 45 host tests (was 32). Landed `Tolerance` (real
checked constructor, accessors and defaults; the six comparison helpers left as
`todo!()` for `0.1`), `EntityId` + `FeatureId` real and frozen per D10, and the
five geometry traits — `ParametricCurve`, `ParametricSurface`, `Invertible`,
`Transformed`, `SearchNearestParameter`. Curves are generic over point type via
associated types rather than pinned to `DVec3`, because `Edge`'s pcurve slot needs
2D curves in surface parameter space; pinning `DVec3` would have made pcurves
inexpressible. `SearchNearestParameter` takes `&Tolerance` explicitly, since
convergence is a tolerance question (invariant 4).

Deliberately did **not** stub `PersistentName`: its only consumer is `0.4`, which
depends on `0.3` and so gets the real type, so freezing a guessed role taxonomy
would constrain `0.3` for zero parallelism gain. Deliberately *did* make
`Tolerance`'s constructor real, because `0.6` runs parallel to `0.1` and needs to
construct one. Reasoning for both is under the `SETUP-2` notes.

Tooling detail worth remembering: `todo!()` does **not** silence
`unused_variables`, and never-read private fields trip `dead_code` — both fatal
under `-D warnings`. Signature stubs therefore need either `_`-prefixed params
(which ruins them as documentation) or a scoped allow; `tol.rs` isolates the
unimplemented helpers in their own `impl` block so the allow covers exactly them.

**Found a blocker for `0.7` and flagged it rather than walking into it.** The f64
camera migration needs `wasm_api.rs` (unowned, 10+ call sites), `renderer.rs`
(owned by `0.8`, which is blocked *on `0.7`* — a real ownership deadlock) and
`scene.rs` (unowned). Worse, all three are `#[cfg(target_arch = "wasm32")]` while
`done` verifies with host `cargo test`, so `0.7` could pass its gate with 45 green
tests while leaving the wasm build — the actual app — broken. `pnpm typecheck` is
outside the gate too, and `Projection`/`StandardView` cross into TS. Three options
written up under the blocker section; someone must choose before `0.7` is claimed.
Meanwhile `TOOL-2`'s CI scope grew a mandatory
`cargo check --target wasm32-unknown-unknown`.

Also: the parallel agent that was started and interrupted had left a claim on
`SETUP-2` with no file changes; released and re-claimed. Both agents defaulted to
the owner name `opencode`, which made the collision indistinguishable from my own
claim — set a distinct `AURORA_AGENT` per agent instance.

**2026-08-05** — `TOOL-3` complete: `done` now explains its refusals. Split
verification into tests/clippy/fmt, captured output to a temp log printed
head-and-tail on failure, added an attribution block naming other live claims and
their files, and added `--force <reason>` with the reason recorded in the
committed done marker and surfaced as `[FORCED …]` in `status`. Before this, a
refusal was a single line with **no diagnostic whatsoever** — the agent had to
re-run the suite by hand to find out why, and in a shared tree could not tell
whether the break was even its own.

Also fixed a regression I had introduced in `TOOL-1`: the usage branch printed the
file header via a hardcoded `sed -n '2,25p'`, and the new comment block pushed the
file past line 25, so `task.sh bogus` bled four lines of unrelated text and
truncated mid-sentence. Usage now lives in a heredoc, removing the coupling to
source line numbers. Worth recording *why* it escaped: `TOOL-1`'s matrix asserted
the exit *code* of an unknown subcommand but never its *output*, and `done`'s gate
only runs cargo, so `task.sh` has no self-coverage at all. Verified with a
41-check harness in an isolated temp `ROOT` (with a synthetic crate, so `done`
can be driven to fail on demand); checked against the pre-`TOOL-1` script, where
it catches 19 regressions, so it is not vacuous. Three of its checks failed on
first run and both times the *test* was wrong, not the code — completing a task
releases its claim, so asserting on a live foreign claim needs a second,
still-claimed task.

Recorded **D11** and a measured **collision-risk table**: at 2–3 agents, manage
shared-tree interference by scheduling rather than isolating trees. `0.7` alone
puts 13 of the 32 host tests at risk (41%) and is a deliberate signature break,
so it should run alone or only beside `TOOL-2`; `SETUP-2` + two of
`1.0`/`2.0`/`5.0`/`TOOL-2` is nearly collision-free. The rejected alternatives are
written down with reasons — notably that a mutex cannot work, being uncontended
precisely when a neighbour's half-written code is sitting in the tree. `TOOL-2`
now depends on `TOOL-3` so the selftest is written once, against the final
interface.

Still no commits, by choice — work continues to accumulate in the working tree.
That is the one thing blocking the worktree-isolation option if we ever want it,
since it verifies against `HEAD`.

**2026-08-05** — `TOOL-1` complete, plus a graph re-prioritisation for
parallelism. Fixed the `task.sh` exit-code inversion in `cmd_done` **and**
`cmd_mine`; the second instance was one I had wrongly dismissed as "probably
fine" in the first draft of the notes, and it reproduced live the moment a claim
existed. Testing beat reading. Belt-and-braces per instruction: `if ... fi` form
*and* `return 0` on all seven `cmd_*`, `cmd_show` hardened though it was only
accidentally correct, header comment recording the hazard and the 0/2/3 exit
contract, and `unmet_deps:87` annotated as *not* an instance so nobody "fixes" a
working line. Verified with an isolated temp-`ROOT` harness covering the full
exit-code matrix, checked against the pre-fix script to prove it was not vacuous;
`next` still returns 3 when nothing is available. `done TOOL-1` exits 0.

Graph changes for parallelism, all recorded above: **D10** relaxes `0.6` from
`0.3` to `SETUP-2` by making `EntityId` real and frozen in `SETUP-2` (+1 slot,
one task earlier, and the semantic model leaves the naming critical path);
`tasks.tsv` rows reordered within waves by unblocking leverage, since `next`
prints file order and was recommending leaf `0.5a` over `0.7`; three rows added —
`TOOL-2` (CI + permanent selftest for the `TOOL-1` bug class, which `shellcheck`
would have caught had it been installed), `1.2` (undo/redo), `3.0` (snaps). The
last two close a hole `SETUP-1` opened: `command/history.rs` and `snap.rs` were
stubs no task owned, which invites two agents into one file.

Explicitly **not** done: `0.2` still depends on `0.1`, because its tests need
working tolerance helpers and `done` refuses on red tests — relaxing it would
just strand an agent on an uncompletable claim. And no attempt to widen the tail:
`0.4 -> 0.5b -> GATE` is serial by design.

Two things the next session should weigh. First, the board now sustains **seven
parallel slots and zero are in use**, so more rows would be premature — the
constraint is agents, not available work. Second, and more serious: `done` runs
`cargo test` over the **whole shared working tree**, so with several agents in
one tree an agent's completion can be refused because of *another* agent's
in-flight breakage. Git worktrees would isolate it but break claiming, since
`.aurora/claims/` is gitignored and filesystem-local (see the note in
`.gitignore`). Unresolved; it is the real ceiling on parallel agents.

**2026-08-05** — `SETUP-1` complete. Created the whole module skeleton and
registered it in `crate/src/lib.rs` in one commit; **`lib.rs` is now closed to
further edits.** New pure modules: `kernel/` (`tol`, `geotrait`, `geom/`,
`topo/{id,validate}`, `ops/extrude`, `tess`), `model/`, `command/`
(`registry`, `parser`, `session`, `history`), plus top-level `pick`, `snap`,
`cplane`, `gumball`. Every stub carries a one-line doc header naming its owning
task, so an agent landing in a file knows whose it is; each dir's `mod.rs`
carries the module map. No `wgpu`/`wasm-bindgen` reached any of it — the purity
split holds. Deliberately did **not** invent file names inside `model/` or for
the `topo` entities: `0.6` and `0.4` own those directories outright and will
declare their own submodules. 32 tests still green, clippy `-D warnings` clean,
and `cargo check --target wasm32-unknown-unknown` verified since `lib.rs` can no
longer be corrected. Unblocked six tasks: `SETUP-2` (critical path) plus `0.5a`,
`0.7`, `1.0`, `2.0`, `5.0` in parallel.

Also found a coordination bug: `scripts/task.sh done` exits **1** even on
success, because the last statement of `cmd_done` is a `[[ ]]` test that is false
whenever tasks were unblocked. The task *is* marked done correctly; only the exit
code lies. Filed as **`TOOL-1`**, wave 0 — trivial to fix but it makes agents
distrust a successful completion, so it outranks the substrate work. Notes under
`### TOOL-1`.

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
| D10 | **`SETUP-2` lands `EntityId` as a working type with a frozen public API, not a `todo!()` stub; `0.6` therefore depends on `SETUP-2` rather than `0.3`** | `EntityId` is ~20 lines of generational handle. Stubbing it forces `0.6` to queue behind all of `0.3` for no benefit, since the semantic model only *stores and compares* ids — its tests are about property typing, level elevation and `MapConversion` math, none of which call `EntityId` methods. Freezing the API is the price: `0.3`'s scope narrows to `PersistentName` plus arena generation logic. |
| D12 | **When two designs both satisfy the invariants, take the one that will not need a breaking change later — and name the extension it leaves room for** | Now `AGENTS.md` invariant 8. The roadmap is already the evidence: this file warns that hardcoding `z = 0` costs a rewrite of all six Phase 3 tools, and CPlanes are Phase 5, so a frameless point type is a *scheduled* rewrite rather than a hypothetical one. Applies to units (an `Angle` newtype, not an f64 whose unit lives in a field name), identity (opaque ids, not indices) and accepted syntax (adding a form is backwards-compatible, removing one is not — so reserve rather than accept when unsure). Bounded deliberately: leave *room*, do not build the extension early, and never let it justify a new dependency, wider file ownership or work beyond the claimed task. Where no extension can be named, the rule is silent and the simpler design wins. |
| D11 | **At 2–3 agents, manage shared-tree interference by *scheduling* (see the collision-risk table), not by isolating working trees** | `done` runs `cargo test` over the whole shared tree, so any agent's uncommitted breakage can refuse another's completion. Real, but the cheap fixes dominate at this scale: pick concurrent tasks that don't touch each other's tested code, and make refusals self-explanatory (`TOOL-3`). Worktree isolation is the right answer at 4+ agents and is deliberately deferred. |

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

- [x] **0.1 Tolerance** — `kernel/tol.rs`. `Tolerance { linear, angular, join }`
      f64, passed explicitly. Tight computational (~1e-7 m) + coarser topology
      join (~1e-5 m). All six helpers landed: `near_zero`, `near_eq`,
      `same_point`, `points_join`, `same_dir`, `parallel`. `same_dir`/`parallel`
      normalise before the cross product, so they compare directions only and
      survive magnitudes where the cross product overflows. Non-transitivity
      pinned for both the linear and the angular comparison.
- [x] **0.2 Geometry traits** — `kernel/geotrait.rs` (traits, landed by `SETUP-2`)
      and `kernel/geom/` (impls). `ParametricCurve`, `ParametricSurface`,
      `Invertible`, `Transformed`, `SearchNearestParameter`; shapes mirror
      `truck-geotrait`. `Line<P>` generic over `DVec2`/`DVec3` (so pcurves are
      expressible) via the local `Coord` trait; `Arc` angle-parameterised with an
      orthonormalised frame, `from_three_points`, and a *fallible*
      `try_transform` instead of `Transformed`; `Plane` unbounded, skew axes
      allowed, Gram-solve projection. Deferred: NURBS, revolved, swept, 2D arcs.
- [x] **0.3 Stable topological naming** — `kernel/topo/id.rs`. Two layers:
      `EntityId` (generational arena handle, landed by `SETUP-2` per D10) and
      `PersistentName { from: FeatureId, role: NameRole }` — derivation-based, so
      it survives a rebuild that reassigns arena slots. `NameRole` is
      `Body | Face(FaceRole) | Edge([FaceRole; 2]) | Vertex([FaceRole; 3])`:
      faces carry the derivation, everything else is named by the *set of faces
      that generates it*, canonically sorted. See the `0.3` notes for why.
- [x] **0.4 Topology** — `kernel/topo/`. Done 2026-08-05. `Vertex/Edge/Loop/
      Face/Shell/Solid` in six typed generational arenas owned by `Topology`,
      reached by `VertexId` … `SolidId` newtypes. The pcurve slot lives on the
      **`EdgeUse`**, not the `Edge` — an edge has two adjacent faces with two
      parameter spaces — and the `Curve`/`PCurve`/`Surface` enums `0.2` left to
      this task are in `carrier.rs`. `validate.rs` reports *all* defects, in a
      deterministic order, over sixteen invariants: the five in this brief plus
      loop winding, Euler-Poincare genus, name-versus-adjacency and referential
      integrity. 50 new tests (68 in `kernel/topo/` with `0.3`'s), and all
      sixteen deliberate mutations caught. See the Session log.
- [ ] **0.5 Tessellation** — `kernel/tess.rs`. `Solid -> MeshData`; the f64->f32
      and origin-offset boundary. Per-solid cache with dirty flag.
  - [x] **0.5a Triangulation with holes** — `geometry/triangulate.rs`. Done
        2026-08-05, no new deps. `triangulate_with_holes(outer, holes)` returns
        index triples into `flatten_rings(outer, holes)`, so the caller keeps
        its own vertex data. Bridging picks the nearest **mutually visible**
        vertex pair rather than earcut's ray cast — see the Session log for why
        the ray cast cannot work here — and prefers a target no other bridge
        has used. Failure is a `TriangulationError`, not an empty vec. 24 tests.
  - [ ] **0.5b Solid -> MeshData** — the remaining half: walk faces, narrow to
        f32, apply the origin offset, cache per solid. The offset is **derived
        at run time and stored nowhere**, passed in as an explicit argument, and
        the per-solid cache must treat a change to it as dirty — see the `0.5b`
        section. The camera-and-placement half of applying it belongs to `GATE`.
- [x] **0.6 Semantic model** — `model/`. Done 2026-08-05. `ElementClass` (IFC
      -aligned, with the `ifc_type` mapping and the hosting rules on it), `Level`,
      typed `PropertySet`, `Document` as the undo snapshot unit, `MapConversion` /
      `ProjectedCrs`, `Unit`, and the model's own generational `store.rs`. The
      `Opening -> host` relation is modelled and validated in both directions; the
      Phase 6 boolean has only to read it. 86 tests. See the Session log for the
      six decisions taken and the three tests that mutation-checking exposed as
      vacuous.
- [x] **0.7 f64 migration** — `camera.rs`, `uniforms.rs`, `scene.rs`,
      `renderer.rs`, `wasm_api.rs` to f64. Done 2026-08-05. Adds `Ray` (private
      fields, unit-length invariant), `ray_from_ndc`, `world_to_ndc`,
      `pixels_per_metre_at` — all three queries return `Option`. `uniforms.rs` is
      now the single f64 -> f32 narrowing point; `Object::transform` is `DMat4`.
      The JS API widened to f64 with no change to the generated TypeScript. 25
      camera + 5 uniform tests, 298 in the suite. See the Session log for the
      mutation-testing result that rewrote the precision test.
- [x] **0.8 Overlay line pipeline** — `renderer.rs` + `shaders/overlay.wgsl`.
      Done 2026-08-05. Two `LineList` pipelines (depth `LessEqual`, and `Always`
      for the on-top class) over one persistent growable vertex buffer, two draws
      per frame. `MeshData::edges()` returns face-boundary edges — count == 1, so
      triangulation diagonals never reach the wireframe. `OverlayLines`
      (`geometry/mod.rs`, `DVec3` in, host-tested) is the CPU accumulator, reached
      as the `pub overlay` field rather than a `render()` argument. 15 tests, 379
      in the suite. Note: WebGPU has no `lineWidth` — 1 px for wireframe/markers,
      vertex-shader quad expansion still to come for gumball handles, and a depth
      bias is **not** available on line topology (see the Session log).
- [x] **0.9 Tooling** — `pnpm lint:core` = `cargo clippy --all-targets -D
      warnings` + `cargo fmt --check`. Done 2026-08-05. Fixed 3 pre-existing
      clippy lints in `camera.rs` tests and applied `cargo fmt` crate-wide as
      the baseline. CI landed 2026-08-05 as `TOOL-2`:
      `.github/workflows/ci.yml` runs `test:core` + `lint:core` + wasm32 +
      `typecheck` + `shellcheck` + `scripts/task_selftest.sh`.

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

- [x] `registry.rs` — names, aliases, prefix match (`l` -> ambiguous list).
      Done 2026-08-05 (`1.0`). Also the **only** prefix matcher: `match_prefix`
      serves command names, option keys and future runtime candidate lists.
- [x] `parser.rs` — command names, options (`Height=3.2`, abbreviated `h=3`),
      absolute `12,4,0`, relative `r5,0`, angle `<45`, bare distance.
      **Highest test value in the phase.** Done 2026-08-05 (`1.0`), 54 tests.
      Points carry `Frame` + `Origin` and angles are an `Angle` newtype (D12);
      see the `1.0` section below for the grammar and what it deliberately
      refuses to resolve.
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

- [x] `crate/src/pick.rs` — Möller–Trumbore `ray_triangle`, `ray_aabb` broad
      phase (task `2.0`). The tessellation raycast and the refine to exact
      surface via `ParametricSurface` are Phase 2 proper and still open
- [ ] CPU pick geometry + `Scene::raycast` (task `2.2`) — `add_mesh` drops its
      `MeshData` today, so `pick.rs` has nothing to intersect. The loop lives in
      `pick.rs` because `scene.rs` is wasm-gated and no host test can reach it
- [ ] Stable object handles (task `2.1`) — `ObjectId` over `model::Arena`,
      replacing the `Vec` indices. **Prerequisite for `Delete` below:** a
      selection set of raw indices is silently wrong the first time anything is
      removed
- [ ] Object visibility (task `2.3`) — `Element::visible` behind `Hide` / `Show`,
      because `1.2` snapshots the `Document` and a flag kept in `Scene` would not
      undo; draw, raycast and `bounds` must read one predicate or hidden geometry
      stays clickable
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

- [x] `crate/src/cplane.rs` — `CPlane { origin, x_axis, y_axis }`,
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

1. [x] **Module skeleton commit** (`SETUP-1`, done 2026-08-05). Every `mod.rs`
   and empty module file the roadmap calls for now exists and is registered in
   `crate/src/lib.rs`. **`lib.rs` is closed — no agent may edit it.** Add
   submodules to the relevant `mod.rs`, which your task already owns.
2. [x] **Contracts commit** (`SETUP-2`, done 2026-08-05). `Tolerance`,
   `EntityId` / `FeatureId`, and the five geometry traits. Dependent agents now
   code against a stable contract instead of blocking on 0.1 and 0.2. See the
   `SETUP-2` notes below for what was landed real versus stubbed, and why.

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

Row order in `tasks.tsv` is meaningful: `status` and `next` print rows in **file
order** (`rows()` is a plain `grep`, it does not sort), so within a wave rows run
critical-path first, then by how many tasks they unblock, with leaves last. Keep
that ordering when adding rows or `next` will misdirect the next agent — it did
exactly that before `TOOL-1`, listing leaf task `0.5a` ahead of `0.7`, which
unblocks two.

Notes on the non-obvious tasks:

- **`SETUP-2` is the parallelism keystone**, not just a convenience. It is the
  only wave-0 task left and it gates seven others. Every hour it sits unclaimed
  is an hour six agents cannot start kernel work.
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
- **`0.6` depends on `SETUP-2`, not `0.3`** — see **D10**. It only stores and
  compares `EntityId`, so freezing that type in `SETUP-2` takes the semantic
  model off the naming critical path entirely.
- **`0.2` deliberately still depends on `0.1`**, even though `SETUP-2` lands the
  `Tolerance` signature. `0.2`'s tests need working `same_point`/`same_dir`, and
  `done` refuses on red tests — so an agent starting `0.2` early would write
  code, fail to complete, and sit on a claim. The contract stub buys nothing here.
- **The tail cannot be parallelised.** `0.4` -> `0.5b` -> `GATE` is three serial
  single-agent tasks, `0.4` is the largest task in the project, and D-decisions
  forbid splitting it. That is the schedule limit, not the width of wave 1.
- **`0.8` depends on `0.7` only to avoid a file conflict.** Moving the camera to
  f64 changes the `Globals` upload call site in `renderer.rs`, which `0.8` also
  edits. Sequencing them is cheaper than two agents in one file.
- **`0.4` and `GATE` are single-agent by design.** Splitting topology across
  agents produces inconsistent invariants — exactly the class of bug
  `validate.rs` exists to catch.

### TOOL-1 — `task.sh` reported failure on success (done 2026-08-05)

Found while completing `SETUP-1`. `done` printed `DONE`, marked the task
correctly, then **exited 1**. The terminal statement of `cmd_done` was

```sh
[[ "$any" -eq 0 ]] && echo "  (nothing -- ask the user what to do next)"
```

A bash function returns the status of its last command, so the exit code
inverted the meaning of the run: 1 on the good path, 0 only when nothing was
unblocked.

Two corrections to the first draft of these notes, both found by actually
testing rather than reading:

1. **`cmd_mine` had the identical bug**, which the draft dismissed as "ends in a
   loop and probably fine". It does not end in a loop; `:235` was the same
   terminal conditional. It was latent only because `mine` had only ever been run
   with zero claims, where `any=0` makes the test *true*. Reproduced live: with
   `TOOL-1` claimed, `mine` exited 1.
2. **`set -e` aborts at the call site, not the conditional.** The `[[ ]]` inside
   an `&&` list is exempt from `set -e`, so the function body completes; the
   `cmd_done "$@"` call in the `case` is a plain simple command, so *that* is
   what trips `-e`. Harmless here only because the conditional was last and the
   done-marker is written earlier, at `:182` — no state was lost. Had any
   statement followed it, it would have been silently skipped.

Fixed with two deliberately redundant defences: terminal conditionals rewritten
as `if ... fi` (yields 0 when false), **and** an explicit `return 0` on all seven
`cmd_*` functions so appending a trailing conditional later cannot reintroduce
it. `cmd_show:219-220` was hardened too — it was correct only by accident, saved
by the two `echo`s after it. A header comment records the hazard and the exit-code
contract. `unmet_deps:87` uses the same shape but is **correct** and now carries a
comment saying so, since it deliberately falls through when false.

Do **not** "fix" this class of bug by removing `set -e`; it is load-bearing for
the claim/verify logic. Target is bash **3.2** (the macOS system bash the shebang
resolves to) — no bash-4 idioms.

Why wave 0 despite being trivial: an agent that trusts exit codes concludes its
completed task failed, and may redo work, release a valid claim, or report a
false failure. It corrupts coordination.

Acceptance was behavioural — shell, no bats suite, and `shellcheck` is not
installed locally (checked). Verified two ways: `done TOOL-1; echo $?` → `0`,
pleasingly self-verifying since the fix's own completion is the test case; and a
throwaway harness that copies `task.sh` into a temp `ROOT` (the script derives
`ROOT` from `BASH_SOURCE`, so a temp tree needs **no** changes to the script) and
asserts the full exit-code matrix: `next` available → 0, **`next` with nothing
available → 3**, `mine` with and without claims → 0, `claim` on
held/blocked/unknown → 1/1/2, unknown subcommand → 2, `release` twice → 0. The
harness was checked against the pre-fix script and did catch the bug, so it is
not vacuous. `TOOL-2` should make it permanent.

### SETUP-2 — what was landed real, and what was not (done 2026-08-05)

The brief said "signatures only, `todo!()` bodies". Held to that for anything with
subtle semantics, and deviated where a stub would have cost parallelism for no
benefit. Three judgement calls, all recorded so they read as decisions:

1. **`Tolerance`'s constructor, accessors and defaults are real; only the six
   comparison helpers are `todo!()`.** `0.6` stores a `Tolerance` on `Document`
   and runs *in parallel* with `0.1`, so it needs to construct one. The checked
   constructor is also where the `join >= linear` invariant lives, and that is
   cheap and not `0.1`'s to re-litigate. The helpers keep their `todo!()` because
   they carry the cross-product and non-transitivity requirements that are the
   actual substance of `0.1`.
2. **`EntityId` and `FeatureId` are real and frozen** (D10), with the API kept
   deliberately tiny — `new` / `index` / `generation`. A smaller frozen surface
   constrains `0.4` less. It is a dumb `(u32, u32)` pair with no allocation or
   recycling policy, so the arena owns those decisions. Typed ids, if wanted, go
   in as newtypes (`struct VertexId(EntityId)`) — purely additive, no change here.
3. **`PersistentName` was deliberately *not* stubbed.** A contract stub exists to
   unblock parallel work, and nothing runs in parallel against it: its only
   consumer is `0.4`, which already depends on `0.3` and so gets the real type.
   Freezing a guessed role taxonomy would constrain `0.3`'s design and buy zero
   parallelism. `0.3` owns the file and adds it. This absence is intentional.

**Note for `0.1`:** `0.6` compiles against the `tol.rs` signatures *concurrently*
with you. Extend freely, but changing the shape of `Tolerance::new` (currently
`-> Option<Self>`) or the accessors will break `0.6` mid-flight. If you want a
richer error type, coordinate rather than just changing it.

**Tooling finding worth keeping:** `todo!()` does **not** suppress
`unused_variables`, and private fields that are never read trip `dead_code` —
both are hard errors under `clippy -D warnings`. So a signatures-only stub either
prefixes parameters with `_` (which destroys them as documentation) or scopes an
`#[allow(unused_variables)]`. `tol.rs` puts the unimplemented helpers in their own
`impl` block with the allow attached to just that block, so the names survive as
contract and the attribute disappears with the last `todo!()`.

### 0.3 — the naming contract `0.4` consumes (done 2026-08-05)

The surface `0.4` builds against. Rationale is in the Session log; this is the
part that constrains topology.

```rust
PersistentName::new(from: FeatureId, role: NameRole) -> Self   // .from(), .role()
NameRole::Body | Face(FaceRole) | Edge([FaceRole; 2]) | Vertex([FaceRole; 3])
NameRole::edge(a, b)       -> Option<NameRole>   // None if a == b
NameRole::vertex(a, b, c)  -> Option<NameRole>   // None unless all distinct
NameRole::generators()     -> &[FaceRole]        // canonical order; [] for Body
FaceRole::Cap(CapEnd) | Sweep { profile_edge: u32 }
CapEnd::Start | End       // sweep parameter, NOT bottom/top
```

Four things to hold to when wiring this into the arenas:

1. **Never construct `Edge`/`Vertex` variants directly** even though the variants
   are public — the constructors are what canonicalise the face order, and a name
   built around them can alias a second name for one entity.
2. **`profile_edge` is an input-wire ordinal.** If `0.4` or `ops/extrude.rs` ever
   passes an output-shell index there, the persistence is gone and the tests will
   not catch it — nothing in this module can tell the two apart.
3. **`CapEnd` is sweep-parametric.** Do not re-derive it from `+Z`/`-Z`; a wall
   extruded downwards would then swap its cap names on rebuild.
4. **`validate.rs` should check names against adjacency** via `generators()`: an
   edge's two generating faces must be the two faces the topology records as
   adjacent to it, and a vertex's three must be faces meeting at it. That
   cross-check is the reason `generators()` exists.

Vertices with 4+ generating faces are unrepresentable by design (non-generic, and
no extrusion makes one). Widening that, or adding boolean-derived `FaceRole`s in
Phase 6, is additive — but needs a line here, because changing the meaning of an
existing variant invalidates every name already stored in a document.

### 0.7 owns the whole f32 blast radius — resolved 2026-08-05

**Resolution:** `0.7` was widened to own all five files —
`camera.rs`, `uniforms.rs`, `wasm_api.rs`, `scene.rs`, `renderer.rs` — and
`TOOL-4` added a wasm32 build to `done`'s gate so the silent-breakage half of the
problem is closed by tooling rather than by diligence. `0.8` keeps its dependency
on `0.7`, and the reason is now stronger than the original "avoid a file
conflict": both own `renderer.rs`, so they *must* serialise.

Consequences to keep in mind:

- `0.7` is now the largest-blast-radius task in wave 1. It should run **alone**,
  or at most beside `TOOL-2`. See the collision-risk table.
- `wasm_api.rs` and `scene.rs` return to being **unowned** once `0.7` completes.
  Any later task touching them must take ownership explicitly in `tasks.tsv`
  first; that they were unowned is how this went unnoticed.
- Widening ownership beats an integration task here because the alternative meant
  knowingly leaving the wasm build red for a window and using `--force` to get
  `0.7` past its own gate — normalising `--force` on the first real use.

The original analysis follows, since it explains *why* the gate could not see it.

`0.7` owns `camera.rs` and `uniforms.rs`, but the f64 migration changes
signatures that three files it did *not* own depend on:

- `crate/src/wasm_api.rs` — 10+ call sites (`camera.orbit/pan/zoom/fit_bounds`,
  and direct field writes `camera.target = Vec3::ZERO`, `camera.distance = 25.0`).
  **No task owns this file at all.**
- `crate/src/renderer.rs:308-324` — `render(&mut self, …, camera: &OrbitCamera)`
  plus `view_projection`, `eye`, `distance`. Owned by **`0.8`**, which is blocked
  *on `0.7`*. So `0.7` must edit `0.8`'s file to compile, and `0.8` cannot start
  first. That is a genuine ownership deadlock, not a stylistic one.
- `crate/src/scene.rs` — bounds feeding `fit_bounds`. Also unowned.

**Why the gate will not catch it:** `renderer.rs`, `scene.rs` and `wasm_api.rs` are
all `#[cfg(target_arch = "wasm32")]`, and `done` verifies with host `cargo test`
only. So `0.7` can migrate the camera, watch 45 host tests pass, mark itself done
— and leave the **wasm build broken**, i.e. the actual application. `SETUP-1` and
`SETUP-2` were both checked manually with
`cargo check --target wasm32-unknown-unknown`; that needs to stop being a matter
of individual diligence.

Also note `Projection` and `StandardView` are `#[wasm_bindgen]` enums consumed by
`src/lib/aurora/state.svelte.ts:26,74-76`, and `pnpm typecheck` is **not** in
`done`'s gate either, so a JS-facing break is equally invisible.

### TOOL-4 — gate the wasm build; warn on duplicate owners (done 2026-08-05)

Two small guardrails, both prompted by real incidents this session rather than
by speculation.

**`done` now runs a fourth check: `cargo check --target wasm32-unknown-unknown`.**
`PLAN.md` warnings are advisory and `0.7` was about to walk into a gate that could
not see the damage. Skipped with a printed notice — not failed — when `rustup` is
absent or the target is not installed, so a differently-provisioned machine is
not blocked from completing work. The verification chain was also flattened from
nested `if/else` into a sequence of independent `[[ -z "$failed" ]]` blocks, so a
fifth check does not add a fifth level of indentation.

Proven non-vacuous, which matters more than the code: the harness builds a crate
whose only error is inside `#[cfg(target_arch = "wasm32")]` — the exact shape of
`renderer.rs` / `scene.rs` / `wasm_api.rs` — then asserts that **host `cargo test`
passes** while `done` refuses. Without that assertion the check could have been
silently inert.

**`claim` warns when the requested owner already holds another live claim.** Two
agents both defaulted to the name `opencode`, so a genuine collision was
indistinguishable from the reader's own earlier claim, and `mine` and stale-claim
takeover were both useless. The warning covers the legitimate case too (one agent
holding two tasks, which the critical path does not want). Naming convention now
lives in the `task-coordination` skill: distinct aurora-vocabulary names,
explicitly not `opencode` / `agent` / `-1` / `-a` suffixes, since those are what
two agents pick independently.

Harness is at 54 checks and is preserved outside the repo for `TOOL-2` to port.

### TOOL-5 — `done` refused every task on GNU coreutils (fixed 2026-08-05)

**Fixed**, along with the two messaging items in `TOOL-5`'s original brief. The
diagnosis is kept in full because the *shape* of the bug is the lesson, not the
typo.

`./scripts/task.sh done <id>` failed for **all** tasks, on any machine with GNU
`mktemp`, from the moment `TOOL-3` introduced the verification log:

```
$ ./scripts/task.sh done 0.7
Verifying before marking '0.7' done...
mktemp: too few X's in template 'aurora-verify'
$ echo $?
1
```

`scripts/task.sh:326` was `log="$(mktemp -t aurora-verify)"`. GNU `mktemp`
requires at least three trailing `X`s in the template; BSD/macOS `mktemp -t`
takes a bare prefix and appends them itself. With `set -euo pipefail` (line 30)
the failure aborted the whole function **before any check ran**, so no task could
be marked done and the state stayed `claimed`. Now
`mktemp "${TMPDIR:-/tmp}/aurora-verify.XXXXXX"`: an explicit template works on
both platforms and drops `-t`, which GNU documents as deprecated.

Three things this exposes beyond the typo:

- **It is not a verification failure but looks adjacent to one**, and the message
  says nothing about which stage failed. An agent that trusts the tool concludes
  its own work is red.
- **The done markers cannot date the regression.** Every file in `.aurora/done/`
  shares the checkout mtime, so there is no evidence about which tasks were
  completed before `TOOL-3` landed and which used another route. Worth knowing
  whether `TOOL-4` marked itself done through a path that never hit this line.
- **`TOOL-2`'s selftest is the real remedy.** `TOOL-1` fixed exit codes, `TOOL-3`
  and `TOOL-4` each extended `done`, and none of them left a test that runs
  `done` end-to-end on a passing task. That is exactly the permanent exit-code
  selftest `TOOL-2` is specified to add, and it would have caught this.

`scripts/task.sh` belongs to `TOOL-5`, so `0.7` did not edit it: the work is
verified and the claim is held until the marker can be written.

**Resolved 2026-08-05: folded into `TOOL-5`**, which owns `scripts/task.sh`
already, rather than given its own row — a second row against the same file would
just be two agents queueing for one lock. `TOOL-5` moved to the head of wave 1 and
its title now leads with the fix.

#### What `TOOL-5` shipped

1. **The `mktemp` fix**, above. `done`'s success path was then exercised end to
   end against a synthetic green task in a throwaway repo — `task.sh` derives
   `ROOT` from `BASH_SOURCE`, so copying it beside a synthetic `.aurora/` is
   enough. It prints `tests / clippy / fmt / wasm OK` and writes the marker.
2. **`offending_files()`, and the failure block now names files.** rustfmt says
   `Diff in <abs path>:<line>:`; cargo and clippy say
   `--> <manifest-relative path>:<line>:<col>`. Both are normalised to
   **repo-relative** form, so the list reads straight against the `files:` column
   in `tasks.tsv` and against `blame_context`'s output. Verified with a
   neighbour-breaks-the-build scenario: the named file matched the other agent's
   claim exactly, which is the case the feature exists for.
3. **The `fmt` advice no longer says `cargo fmt`.** It now reads
   `rustfmt --edition 2021 <your files>  (NOT crate-wide cargo fmt)`, because
   `cargo fmt` takes no path argument and rewrites every file in the crate,
   including whatever a neighbour is holding — which had already caused damage
   once.

Ordering note: the file list prints *between* the log and `blame_context`.
"Which file broke" is what makes "is this mine?" answerable, so it must arrive
before the list of other claimants, not after.

**Left for `TOOL-2`, deliberately** — `scripts/task_selftest.sh` is its file. The
selftest must run `done` **end to end on a task whose checks pass**, not merely
assert exit codes around it. Note that a test exercising only the *refusal* path
would still have missed this bug, because refusal is exactly what the bug looked
like.

### The idea list and RECUR-IDEAS (added 2026-08-05)

`.aurora/ideas.tsv` holds work that is **not yet a task**: something an agent
noticed but could not turn into a row on the spot. `RECUR-IDEAS` is the standing
task that converts the top one into a real row, or rejects it.

**Why a second file rather than more rows in `tasks.tsv`.** A row implies
claimable: owned files, real deps, a definition of done. Most observations do not
have those yet, and putting them on the board anyway means an agent claims
something it cannot finish. Keeping them separate lets the bar for *capturing* a
thought stay very low while the bar for *claiming* one stays high. The two skills
mirror that split — `task-proposal` files rows for evidenced, ownable work,
`idea-capture` files one-liners for everything else.

**Priority is file order among `open` rows**, as in `tasks.tsv`. Deliberately no
priority column: a self-assigned number inflates to P1 within a week, whereas
inserting a row forces the author to say what it beats.

**Ideas stay one line and get no `PLAN.md` section.** They earn one when promoted.
That is what keeps the design record free of things that never happen.

#### How `RECUR-IDEAS` works, and why it is never `done`

It is claimed, worked, and then **released** — never marked done. Done markers are
permanent and committed, so a single `done` would retire the row and the
mechanism would die silently, which is the failure shape this repo keeps meeting
(the skipped wasm gate, the `mktemp` abort). `task.sh done` therefore refuses any
`RECUR-*` id outright and points at `release`, and the refusal is checked *before*
`--force` is parsed: "forcing" is not a meaningful answer to "this task does not
end". A `RECUR-*` task consequently never runs `done`'s verification gate, which
is correct — it edits no Rust — but it means the holder must leave the board
coherent by hand.

The pass, once per session:

1. `./scripts/task.sh claim RECUR-IDEAS <you>`.
2. Take the **topmost `open` row**. Not your favourite one; the order is the
   decision that was already made.
3. Decide one of three outcomes:
   - **Promote.** Write a real row per the `task-proposal` skill — id, wave, deps,
     non-overlapping `files`, and a `PLAN.md` section with evidence, definition of
     done, and ownership boundaries. Set the idea's status to `promoted` and its
     outcome to the new task id.
   - **Reject.** Set `rejected` with a one-line reason in the outcome column. A
     rejection is a real result: it stops the idea being re-raised every quarter.
   - **Leave it open and say why.** If it is too vague to promote or reject,
     record the question for the user in your report and move to the next open
     row. Do this at most once per pass — an idea nobody can act on twice running
     should be rejected, not carried forever.
4. **Do not implement the idea.** The output of this task is a row, not code.
   That boundary is what stops a standing task becoming an unbounded work
   generator.
5. `./scripts/task.sh release RECUR-IDEAS`, report, end the session.

**Do not promote an idea in the session that raised it.** The point of the queue
is that a second reader, with clean context, decides whether it deserves a row.

### Collision risk — how to pick tasks that can run concurrently (D11)

`done` verifies with `cargo test` over the **whole shared working tree**, so it
compiles every agent's uncommitted edits, not just yours. A refusal is therefore
not proof that you broke anything.

The rule that predicts interference: **writing into an empty stub cannot
invalidate anyone's tests; refactoring existing tested code breaks the shared
build repeatedly while it is in flight.** Measured against the 32 host tests:

| Task | Owned files (lines) | Host tests at risk | Share of 32 | Risk |
| --- | --- | --- | --- | --- |
| `0.7` | `camera.rs` (342), `uniforms.rs` (85), plus `wasm_api.rs`, `scene.rs`, `renderer.rs` | 11 + 2 = **13** | **41%** | **HIGHEST** — f64 is a deliberate signature break across five files, two of them wasm-gated. Run it **alone**, or only beside `TOOL-2` |
| `0.5a` | `triangulate.rs` (228) | 6 | 19% | MED-HIGH |
| `0.8` | `renderer.rs`, `geometry/mod.rs` | 0 (wasm-gated) | 0% | MED — shares the `Globals` seam with `0.7` |
| `SETUP-2`, `0.1`–`0.3`, `0.6`, `1.0`, `2.0`, `5.0` | 1–5 line stubs | 0 | 0% | LOW |
| `TOOL-2` | `.github/`, new script | 0 — no Rust | 0% | ZERO |
| `TOOL-1`, `TOOL-3` | `scripts/task.sh` | 0 — no Rust | 0% | LOW for cargo, but **run only while the board is idle**: editing the script in place while another agent is mid-`done` can corrupt its running parse, and `done` now stays live for seconds while cargo runs |

**Recipe at 2–3 agents:** `SETUP-2` plus any two of `1.0` / `2.0` / `5.0` /
`TOOL-2` is very nearly collision-free. Run `0.7` alone, or paired only with
`TOOL-2`. The same caution applies to `0.8` later.

**Two formatting hazards, both hit for real during `0.6`.** `cargo fmt` takes no
path argument: running it rewrites **the whole crate**, including files another
agent is editing. Use `rustfmt --edition 2021 src/<your files>` while the board is
live. And because `lint:core` runs `cargo fmt --check` crate-wide, **your `done`
gate depends on every other agent's files being formatted** — so an `fmt` refusal is
very likely not about your code.

`blame_context` does already run on the `fmt` and `clippy` legs, not just on tests —
`cmd_done` calls it on any failure — so the gap is not attribution but *precision*:
it names every live claim and leaves you to work out which file broke, while the
`fmt` leg simultaneously advises the crate-wide `cargo fmt` that damages other
agents' work. `TOOL-5` closes both. Until it lands, read a bare `fmt FAILED` as
"check whose file" and reach for `rustfmt <your paths>`, never bare `cargo fmt`.

Also worth knowing: `geometry::extrude` (8 tests) and `geometry::primitives` (5)
belong to files **no task owns** — 13 of the 32 tests are unowned territory, and
`extrude.rs` is deleted at `GATE` per D9. Nobody should be editing them.

Rejected, so this is not re-litigated:

- **A mutex or wait-gate around `cargo test`.** It is uncontended exactly when the
  damage is done: the neighbour is *editing*, not running cargo, and its tree
  stays broken for its whole editing window. Cargo already takes a `target/`
  lock, so build-level concurrency is safe already. Making an agent wait for a
  neighbour's *claim to be released* would fix it — by serialising agents, which
  is what we are trying to avoid.
- **`git stash`ing foreign files** to clean the tree — can destroy another agent's
  in-flight work. Never.
- **Per-file test filtering** — the crate must compile as a whole before any test
  runs, so a neighbour's broken code blocks you regardless of `cargo test <filter>`.
- **Worktree isolation** (verify against `HEAD` + only your owned files, or a
  worktree per agent). The right answer at 4+ agents. Note both need completed
  work to be **committed**, and nothing is committed yet — so that is the trigger
  to revisit. For per-agent worktrees, claims must move out of the gitignored
  `.aurora/claims/` to a path shared by all worktrees, e.g.
  `$(git rev-parse --git-common-dir)/aurora-claims/`.

### TOOL-3 — make a refusal explain itself (done 2026-08-05)

`done` discarded all verification output to `>/dev/null 2>&1`, so a refusal was
one line — `REFUSING: pnpm test:core fails` — with no diagnostic at all, and the
agent had to re-run the suite manually to learn anything. Combined with the
shared-tree problem above, an agent could not even tell whether the failure was
its own. What landed:

- Verification split into **tests / clippy / fmt** with distinct messages, since
  "lint fails" conflated "run `cargo fmt`" with "think about a clippy lint".
- Output captured to a `mktemp` log, printed on failure with **head *and* tail**
  when long — compile errors come out at the top, test-failure summaries at the
  bottom, so a plain `tail` would hide the former. Deliberately outside the repo:
  no `.gitignore` entry needed, no `git status` noise.
- **Attribution.** On failure, list the *other* live claims with owner, age and
  owned files, and say plainly that a failure in a file you do not own is not
  your break. When no other claim is live it says so too — "this one is yours" is
  equally useful.
- **`done <id> --force <reason>`.** Verification still runs and still logs;
  refusal becomes a loud warning. The reason is mandatory (missing → exit 2) and
  is recorded in `.aurora/done/<id>` as `forced` / `forced_failure` / `reason`,
  which is committed and so visible in review. `status` renders such a task as
  `[FORCED past a failing verify]` so it cannot pass for a clean completion.
  Without this an agent that genuinely finished is stuck behind a neighbour.
- Fixed a regression `TOOL-1` introduced: the `*)` usage branch printed the file
  header with a hardcoded `sed -n '2,25p'`, and `TOOL-1`'s comment pushed the file
  past line 25, so help output bled four lines of unrelated text and truncated
  mid-sentence. Root cause was coupling output to source line numbers, so usage
  now lives in a heredoc `usage()` function. **It escaped because `TOOL-1`
  asserted the exit code of an unknown subcommand but never its output** — and
  `done`'s gate only runs cargo, giving `task.sh` zero self-coverage. That is the
  hole `TOOL-2` closes.

Note `was_forced` is a **predicate**: its trailing status is its return value, so
it must not get the `return 0` that every `cmd_*` carries — that would make every
completed task report as forced. Commented in place; same for `is_done` /
`is_claimed`.

### TOOL-5 — name the file, and stop advising the destructive fix

Prompted by two real incidents in the `0.6` session, not by speculation. The script
is currently a *cause* of cross-agent damage rather than merely a passive witness to
it.

**1. The `fmt` remedy text is actively harmful.** `task.sh:348` prints:

```
failed="rustfmt -- run 'cargo fmt --manifest-path crate/Cargo.toml' to fix"
```

`cargo fmt` takes no path and rewrites **the whole crate**, including files other
agents are editing. An agent followed that instruction and reformatted `arc.rs` and
`line.rs` while `borealis` held them. It also flatly contradicts `blame_context`,
which prints "Do NOT revert or 'fix' their work" about twenty lines later. Replace it
with the path-scoped form — `rustfmt --edition 2021 crate/src/<your files>` — and say
why the crate-wide one is wrong, since the whole point is that the agent reading it
is mid-refusal and looking for the shortest way out.

**2. Attribution exists but is imprecise.** `blame_context` already runs on every
failing leg (`cmd_done` calls it unconditionally), so the gap is not *whether* other
claims are named but *which file* failed. Both remaining legs hand it over for free:
`cargo fmt --check` emits `Diff in <path>:<line>:` per file, and clippy emits
`--> <path>:<line>`. Extract those, print the distinct list **above** `show_log`, and
cross-reference against the `files` column of live claims so a foreign file is called
out as foreign rather than left for the reader to correlate.

The ordering matters: `show_log` truncates to `head -30` / `tail -20` past 60 lines,
and a multi-file rustfmt diff clears that easily — so the one file that matters can
be inside the omitted middle. Printing the file list before the log is what makes the
truncation harmless.

**Scope discipline.** Do not touch the four verification legs themselves; this task
changes only what is *reported*. And `task.sh` edits must run while the board is idle
(see the collision table): editing the script in place while another agent is
mid-`done` can corrupt its running parse.

**Sequencing against `TOOL-2`.** `TOOL-2` owns `scripts/task_selftest.sh` and is
meant to make the exit-code suite permanent. `TOOL-5` changes `done`'s *output*, not
its exit codes, so the two do not strictly conflict — but if `TOOL-2` lands first, it
should assert on exit codes and not on message wording, or `TOOL-5` will have to edit
a file it does not own. If `TOOL-5` lands first, `TOOL-2` gets the finished messages
to test against, which is the better order.

**That ordering is now forced, not merely preferred:** `TOOL-5` also carries the
`mktemp` fix that unblocks `done` for the whole repo, so it goes first regardless
of what else is on the board.

### TOOL-2 — CI, and a permanent selftest for the TOOL-1 bug class (done 2026-08-05)

Shipped as specified; the brief below is kept because it is the rationale, and
what changed against it is recorded at the end of this section.

Called for at 0.9 and now overdue: multi-agent work is exactly the situation
where nobody notices a break until three agents have built on it. Zero
dependencies, brand-new files, no conflict surface — ideal surplus-agent work.

Depends on `TOOL-3`, which changed `done`'s interface — otherwise the selftest
would be written against behaviour that is about to move, and `TOOL-3` would have
to edit a file `TOOL-2` owns.

- `.github/workflows/ci.yml` — run `pnpm test:core`, `pnpm lint:core`,
  `pnpm typecheck`, and **`cargo check --target wasm32-unknown-unknown`**. That
  last one is not optional: `renderer.rs`, `scene.rs` and `wasm_api.rs` are all
  wasm-gated, so `done`'s host-only `cargo test` cannot see them, and a task can
  leave the application broken with a green gate — exactly the trap waiting for
  `0.7`. `pnpm typecheck` matters for the same reason: `Projection` and
  `StandardView` cross into TS. Add `shellcheck scripts/*.sh` too: it is **not
  installed locally** (checked), so `TOOL-1`'s bug class has no automated gate at
  all. `SC2015` and friends would have caught it.
- **The selftest must execute `done`'s success path end to end**, on a synthetic
  task whose checks all pass — not merely assert exit codes around it. Added
  2026-08-05 after `done` was found broken for *every* task by a `mktemp`
  template with no `X`s (see the blocker section): `set -euo pipefail` aborted the
  function before the first check ran. `TOOL-1` fixed exit codes, `TOOL-3` and
  `TOOL-4` each extended `done`, and none of the three left a test that runs it
  green, which is how a one-character bug survived all of them. A test that only
  exercises the *refusal* path would still miss it, because refusal is what the
  bug looks like.
- `scripts/task_selftest.sh` — make `TOOL-1`'s throwaway harness permanent. The
  trick that makes this easy: `task.sh` derives `ROOT` from `BASH_SOURCE`, so
  copying it into a temp directory alongside a synthetic `.aurora/tasks.tsv`
  gives a fully isolated graph **without touching the script or the real
  `.aurora/` state**. Do not add env-var overrides for `TASKS`/`CLAIMS`/`DONE`;
  they are not needed and would widen the interface.
  `TOOL-3` built exactly this as a throwaway and it reached **41 checks**, so
  port it rather than starting over. It also needs a synthetic *crate* in the temp
  root (a two-line `Cargo.toml` plus a `lib.rs`) so `done` can be driven to both
  pass and fail on demand — that is what makes the failure paths testable at all.
  Cover: the exit-code matrix (`next` available → 0, **`next` with nothing
  available → 3**, `mine` with *and* without claims → 0, `claim` on held → 1,
  blocked → 1, unknown id → 2, unknown subcommand → 2, `release` twice → 0);
  usage **output**, not just its code — that omission is how `TOOL-1` shipped a
  regression; `done` on a red tree refusing while retaining the claim; the
  attribution block with and without a live foreign claim; and `--force` with a
  reason → 0, without → 2, plus the `forced` / `reason` / `forced_failure` fields
  in the marker and the `FORCED` flag in `status`.
  Verify the suite against a deliberately broken copy before trusting it — the
  `TOOL-3` harness was checked against the pre-`TOOL-1` script and caught 19
  regressions, so it is not vacuous.
  One trap worth repeating: when a task completes, its claim is released, so a
  test that expects a live foreign claim must hold a *different, still-claimed*
  task. Getting this wrong produced three false failures in `TOOL-3`.
- Do not run `cargo test` from the selftest — `done` shells out to it, so the
  selftest must exercise only the read-only subcommands plus `claim`/`release`.

#### What TOOL-2 shipped, and where it departed from the brief

The one deliberate departure is the last bullet above. It reads as "never run
cargo from the selftest", which is incompatible with the 2026-08-05 addition
requiring `done`'s **success path end to end** — and the success path is four
cargo invocations. Resolved by reading the bullet as what it was defending: the
selftest must never run cargo against the **real** crate, whose state belongs to
other agents and whose failures would be theirs. So the sandbox contains a
synthetic dependency-free fixture crate, and every cargo invocation is against
that. `ROOT` comes from `BASH_SOURCE`, so `.aurora/` and `crate/` in the repo are
never read or written. Runtime is a few seconds; the fixture pulls no
dependencies and therefore needs no network.

- **100 checks**, up from the `TOOL-3` harness's 54, and verified against six
  broken copies (listed in the session log). `scripts/task_selftest.sh [path]`
  takes the script under test as an argument, which is how that verification is
  reproduced — re-run it after any change to `task.sh`.
- **Assertions are on exit codes, marker-file contents and stable anchors only.**
  Never on full message wording: `done`'s prose belongs to `task.sh`'s owner, and
  `TOOL-5`'s brief already anticipated this conflict. Rewording a refusal must
  not turn the suite red.
- **The fixture crate has five modes, each failing exactly one leg** — so a check
  asserting "clippy refused" cannot be satisfied by an accidental test break. The
  `wasm_fail` mode reproduces `TOOL-4`'s non-vacuity proof in permanent form:
  host `cargo test` is asserted to **pass** on the same tree that the wasm32 leg
  refuses.
- **The wasm-dependent checks skip rather than fail** when the target is not
  installed, matching `done`'s own behaviour, and the skip is counted and printed
  so a silently degraded run cannot pass for a full one.
- **CI runs the pnpm scripts**, so CI and `done` cannot drift; the wasm32 check is
  the sole hand-written line because no pnpm script exists for it. The `web` job
  must run `pnpm build:wasm:dev` before `pnpm typecheck`, since `pkg/` is
  generated and gitignored but `tsconfig.app.json` includes `pkg/*.d.ts`.
- **`shellcheck` earned its place immediately**, flagging SC1010 in the new
  selftest (`run done A` parses `done` as the loop keyword). `scripts/task.sh`
  was already clean, so nothing outside this task's two files was touched.

### 1.0 — command parser and registry (done 2026-08-05)

The grammar is in the `parser.rs` module docs; what belongs here is why the
boundaries fall where they do, and what `1.1` inherits.

**The parser is purely lexical, and that is load-bearing.** It answers "what
shape did the user type?" and refuses three resolutions it could plausibly have
done, because each needs state it must not see: relative points need the last
point, CPlane points need the active plane (`5.0`), and abbreviations like `h=3`
need the command's option list. So it records `Origin::Relative`, `Frame::Cplane`
and the key as typed, and hands them on. `1.1` does the resolving.

**Points carry `Frame` and `Origin`; angles are an `Angle` newtype** — the first
application of D12. A bare `DVec3` would have hardcoded "world, absolute" exactly
as this file warns hardcoding `z = 0` does, and CPlanes are a scheduled phase,
not a maybe. Both enums `Default` to what a user with no CPlane and no prior
point means, so today's caller can ignore them entirely.

**One submission is one input.** No splitting on whitespace, which is Rhino's
prompt model, and is what lets `Name=North Wall` work unquoted. Surrounding
quotes are stripped from a value anyway, so a future multi-token line parser can
*require* quoting without changing what any input means today.

**The registry delegates typability to the parser.** A name or alias is accepted
only if `parse` reads it back as a bare `Word`, so the registry cannot hold `5`,
`r5`, `H=1` or `a b` — tokens no user could ever route to it. This closed a real
hole found while writing the tests: `is_command_word` and `parse` disagreed about
`r5` (character rules said "word", the lexer said "relative distance"), so
`is_command_word` now shares `take_prefixes`/`looks_numeric` with `parse` rather
than restating the rules. A test pins the equivalence.

Resolution rules, both deliberate and both tested:

- **Exact beats prefix**, so registering `Linetype` cannot break `Line`.
- **Aliases match exactly only.** Prefix-matching them would make every
  one-letter alias ambiguous with every other. A consequence worth knowing: an
  exact alias *shadows* an otherwise-ambiguous prefix, so `l` resolves to `Line`
  even though three commands start with L. That is Rhino's behaviour.
- Ambiguous **command** lists sort by name — registration order is an
  implementation detail and must not leak into the autocomplete dropdown. Option
  lists keep declaration order, because there it is the command's own choice and
  is what the prompt renders.

Two hazards the tests pin, since neither is visible from reading the code:

- **Rust's `f64` parser accepts `NaN`, `inf` and `1e400`.** Nothing is caught for
  us by `str::parse` failing, and `kernel::tol` compares false for `NaN` — so a
  non-finite coordinate would not fail loudly, it would quietly fail every
  same-ness test downstream. Every numeric field is finiteness-checked. Bare
  `NaN` is simply a word (an unknown command), which is fine and is asserted.
- **`Rotate3D` must not be read as a relative point.** A prefix is only a prefix
  when something numeric follows it, so `r` and `w` stay usable as aliases.

**Reserved, not accepted:** `@5,0` (AutoCAD relative) errors with
`ReservedPrefix` and `@` may not start a command name. Accepting it later turns
an error into a success, which breaks nothing; allowing `@` as a name today would
make adding it a breaking change. Same reasoning reserves `"`/`'` inside words.

**What `1.1` inherits:** `ParsedInput` is not `#[non_exhaustive]` on purpose —
everything downstream is in this crate, so an exhaustive `match` is the feature.
Adding a variant should make the compiler point at every site that must handle
it. `CommandSpec` is data only, with no execution closure, so dispatch is `1.1`'s
to design; it is built by chaining (`new().alias().option()`) so adding a field
later cannot break existing registrations.

**Resolving `Frame::Cplane` now has an implementation to call** (`5.0`, landed).
`parser.rs:10-11` defers CPlane resolution to `cplane.rs`, and the call is
`cplane.to_world(DVec3::new(x, y, z))` — a 2-D input is `z = 0`, which is a point
*on* the plane, not on world XY. Two things `1.1` should not re-derive: the
active CPlane is a plain `CPlane` value with `Default` = `CPlane::world()`, which
is exactly what `Frame::Cplane` means before any plane is set, so the "no CPlane
yet" case needs no `Option`; and `1.1` owns only `session.rs`, so the active
plane lives in session state — nothing on the board puts a CPlane on `Document`,
and adding one would reach into `0.6`'s files. `Frame::World` bypasses the frame
entirely rather than resolving against `CPlane::world()`, so the two paths stay
distinguishable once a plane *is* set.

### 1.2 — undo/redo, and the seam it leaves open

Ring buffer of coarse `Document` snapshots, one record per *completed* command
(Rhino semantics), so it depends on `0.6` for `Document` and nothing else.

**Known unowned seam, flagged deliberately rather than papered over with a fake
dependency:** `session.rs` (`1.1`) is what knows a command completed, so it is
what must call into `history`. But `1.1` owns `session.rs` and `1.2` owns
`history.rs`, and neither may edit the other. Whichever lands second cannot wire
the two together. Options when Phase 1 integrates: give one agent both files, or
add an explicit integration task that owns both. Decide before claiming `1.1`.

### 3.0 — object snaps

Depends on `0.4` for topology (candidates must come from real `Vertex`/`Edge`
/`Arc` geometry, not sampled off a mesh) and on `0.7` for
`pixels_per_metre_at`, since ranking is in *pixel* distance. The ranking rule is
Rhino's: snap-kind priority first, then pixel distance, so `End` beats `Near` at
equal distance. The stub at `crate/src/snap.rs` was created by `SETUP-1` and had
no owner until now.

### 2.1 — stable object handles (promoted from `IDEA-1`, 2026-08-05)

`Scene::add_object` returns `self.objects.len() - 1` (`scene.rs:82-88`) and
`add_mesh` does the same (`scene.rs:76-79`). Both are raw `Vec` indices, so the
first `remove` silently re-points every handle after it. That is a direct
contradiction of **invariant 7**, and Phase 2 is the point at which it stops
being theoretical: `Delete` is on the Phase 2 command list, and selection sets
and undo records both have to survive it.

**The arena already exists — do not write a second one.** `0.6` landed a generic
generational `Arena<T>` in `model/store.rs`, exported as `model::Arena`
(`model/mod.rs:64`), with `insert` / `get` / `remove` / `contains` / `iter` /
`ids` and 20-odd tests including stale-handle and generation-exhaustion cases.
`scene.rs` is wgpu-side and `model/` is pure, so the dependency runs the
permitted direction (invariant 1 forbids pure -> wgpu, not wgpu -> pure);
`scene.rs` already imports from `geometry/` on the same basis. A fresh `Vec` of
slots in `scene.rs` would be a second id space with its own bugs.

Give `Object` an `ObjectId(EntityId)` newtype, not a bare `EntityId`. `0.6`'s
test pinning that the first `ElementId` and the first `LevelId` are
*byte-identical* is the evidence: with three id spaces in the crate, passing one
where another belongs compiles and resolves to the wrong entity at run time.

**The real design content is the uniform-slot mapping, and it is why this is not
a five-line change.** `renderer.rs:340-347` writes per-object uniforms at
`(i + 1) * object_stride` from `enumerate()`, and `renderer.rs:416-417` walks the
same dense index again to draw. An arena's `iter()` is *sparse* — after one
removal the slot indices have holes — so the dense GPU offset can no longer be
the arena index. Whoever takes this must decide explicitly between compacting
into a per-frame draw list and letting the buffer carry holes, and say which in
this section. Reusing the arena index as the dynamic offset without addressing
this is the failure mode: it reads correct, and it silently reserves capacity for
every id ever allocated.

**Leave room for `IDEA-3` without building it (D12).** `add_object(mesh_id,
transform, color)` is positional, so adding `name` / `layer` / `visible` later —
which the Phase 2 object panel and `Hide` / `Show` / `Lock` all need — is a
signature break at every call site. Take a descriptor struct now so those fields
land additively. Add the *fields* only when a consumer exists; a test that
asserts a field is present is a data-shape test, which this repo does not write.

Definition of done: a handle taken before a removal still resolves to the same
object after it; a handle to a removed object resolves to `None` rather than to
its recycled successor; `ObjectId` and `ElementId` are not interchangeable
without a cast. Those are invariants, not shapes.

Ownership: `scene.rs`, plus `renderer.rs` and `wasm_api.rs` because they are the
call sites and the `done` gate builds wasm32 (`TOOL-4`) — a signature change that
compiles on the host but breaks `renderer.rs` fails the gate. Deps are `0.6` for
the arena, `0.8` because it owns `renderer.rs` first (the same reason `0.8`
follows `0.7`), and `GATE` because it rewrites the `wasm_api.rs` seeding path
this task also touches. That edge was written down here rather than inferred
because `GATE` used to declare `files: -`; it now declares
`renderer.rs,wasm_api.rs` (see the `0.5b` section), so the overlap is visible to
the check and `renderer.rs` is totally ordered `0.8 -> GATE -> 2.1`.

**Not in scope:** `IDEA-2` (`add_mesh` drops `MeshData`, so nothing can be
raycast) and `IDEA-3` (object attributes) are the other two `scene.rs` rows on
the idea list. They are deliberately *not* folded in — but they touch this file,
so when they are promoted they must be sequenced behind `2.1` by a dep edge, not
given overlapping `files` columns. `IDEA-4` exists because `TOOL-1` and `TOOL-3`
both claimed `scripts/task.sh` with no edge between them and nobody noticed for
days; do not repeat it here.

### 2.2 — CPU pick geometry and `Scene::raycast` (promoted from `IDEA-2`, 2026-08-05)

`GpuMesh::upload` (`scene.rs:32-49`) keeps three buffers, an index count and an
f32 local bounds box; the `&MeshData` it was handed is dropped at the end of
`Scene::add_mesh` (`scene.rs:76-79`), and `wasm_api.rs:257` is the only caller,
which owns its `MeshData` for exactly that statement. Reading it back is not an
option: both buffers are created with `VERTEX` / `INDEX` usage only
(`scene.rs:36,41`), so a readback needs `COPY_SRC`, a staging buffer and an async
map — per frame, across the JS boundary, against invariant 6. `2.0` landed
`ray_triangle` / `ray_aabb` / `Aabb` and they have no geometry to run against.

**Put the raycast in `pick.rs`, not in `scene.rs`.** `scene.rs` is
`#[cfg(target_arch = "wasm32")]` (`lib.rs:31-32`), so anything written there is
invisible to `cargo test` — the whole 300-test host suite would say nothing about
the intersection loop. `pick.rs` is pure and host-built. `scene.rs`'s share is
therefore only: retain the triangles, and loop objects calling into `pick.rs`.
`pick.rs` must **not** reach the other way and name `Object` or `Scene`; that
would not compile on the host at all.

**Transform the ray into mesh-local space; do not transform triangles into the
world.** One inverse per object per pick versus one matrix multiply per vertex,
and it leaves the retained geometry in the single mesh-local form that already
feeds the GPU (invariant 2). Two traps come with it, and they are the reason this
is not a fifteen-line task:

- `Ray` has a checked unit-direction invariant (`camera.rs`, `0.7`), so the
  local direction must be renormalised — and then the local `t` is **not** a
  world distance. Under any scaled transform, sorting candidates by local `t`
  picks the wrong object, and the error is invisible on a scene of unscaled
  instances, which is every scene the seeding path currently builds. Map the hit
  back through the object transform and measure along the world ray.
- A non-invertible transform must drop the object, not panic or return a
  garbage hit.

**Retain positions and indices, not a `MeshData` clone.** Normals and vertex
colours are GPU-only; picking never reads them. The type takes `&MeshData` or a
positions+indices pair — either is fine, but it is constructed in `pick.rs`,
because `geometry/mod.rs` belongs to `0.8` and `2.2` may not edit it.

**D12 — the extension is sub-object selection**, already on the Phase 2 list
above ("face/edge/vertex, now natural because topology exists"). So the hit must
carry the **triangle index**, not just point and `t`: that index is what a later
triangle -> face map keys on, and adding it afterwards changes the return type at
every call site. Add the index now; do not build the map.

**Selection policy stays out.** `2.0` decided back faces are hits
(`TriangleHit::front_facing()` reports the side) precisely because architectural
interiors are viewed from inside. `2.2` returns the nearest hit either way and
does not filter — whether a click ignores back faces is a Phase 2 selection
command's decision, not the intersector's.

Definition of done, as invariants rather than shapes:

- A ray fired at a rotated **and scaled** instance returns the same world-space
  point and the same `t` in metres as intersecting the world-space triangle
  directly. This is the test that fails under the local-`t` mutation.
- With two instances of one mesh on the ray, the nearer object wins, whichever
  order they were added in.
- A ray from inside a closed solid still hits (back faces are hits); a ray that
  misses everything is `None`, as is any object whose transform is singular.
- A hit identifies its object by `2.1`'s `ObjectId`, and still identifies the
  same object after an unrelated object is removed.

Ownership and deps: `pick.rs` and `scene.rs` only. `2.1` because it owns
`scene.rs` first and because a hit that reported a `Vec` index would re-create
the invariant-7 defect `2.1` exists to remove; `2.0` for the intersectors, which
is also the edge that orders the shared `pick.rs`. `Scene::add_mesh` keeps its
`(&Device, &str, &MeshData)` signature so `wasm_api.rs` — owned by `2.1` and
`GATE` — needs no edit; if that proves impossible, stop and report rather than
widening the claim. Note the `done` gate builds wasm32 (`TOOL-4`), so a break in
`scene.rs` is caught even though no host test covers it.

**The render offset is not constant, so do not build on it.** `pick.rs:9` says
the caller adds the model-origin offset back when widening triangles, which
presumes retained geometry is render-space. `0.5b`'s offset is *derived* and can
change (see that section), so retaining render-space geometry means retaining the
offset it was built under and invalidating on change. Retaining **model-space**
positions instead removes the problem outright — picking then never sees the
offset — and is the option to take unless something forces otherwise.

**Related, still open on the idea list:** `IDEA-8` (per-object world AABB) is
this task's broad phase — the 8-corner widening it describes already exists
inline at `scene.rs:106-120` for camera framing. Whoever takes `2.2` will need it
per object; `RECUR-IDEAS` should judge `IDEA-8` against what `2.2` actually
lands rather than promoting it blind.

### 2.3 — object visibility as document state (promoted from `IDEA-3`, 2026-08-05)

`IDEA-3` reads "`Object` (`scene.rs:53`) has no id, name, layer or visibility".
Four fields, and reading the code they turn out to have **four different homes** —
which is the whole content of this row, because the obvious action (add four
fields to `scene::Object`) is wrong for three of them.

- **`id`** is already task `2.1`. Not in scope here.
- **`name` is not missing.** `model::Element` has carried one since `0.6`
  (`element.rs:125`, with `name()` / `set_name()` at `:166-174` and a test pinning
  that it is a label and never identity). A second name string on `scene::Object`
  would be two records of one fact, and the Phase 2 object panel would have to
  pick one. The scene must *reference* the element, never restate it.
- **`layer` is not a field, it is a concept the repo does not have.** Nothing in
  `crate/src` mentions layers; the nearest existing thing is `model::Level`, which
  Phase 5 unifies with CPlanes, and a Rhino layer is not an IFC storey. Inventing
  a parallel classification inside a wgpu-gated struct is not a small addition.
  Carved out and re-filed on the idea list rather than smuggled in here.
- **`visibility` is genuinely missing, and it belongs on `Element`.** That is the
  part this row delivers.

**Why the flag goes in `model/` and not in `scene.rs`, against the reading the
idea invites.** Two independent reasons, both from files that already exist:

1. `scene.rs` and `renderer.rs` are `#[cfg(target_arch = "wasm32")]`
   (`lib.rs:29-32`). State stored there is invisible to `cargo test` — the host
   suite is where this repo's guarantees live, and a `visible` flag put in
   `Scene` would have no test at all, only the wasm32 compile leg of `done`.
2. `Hide` / `Show` are on the Phase 2 command list, and `1.2` records undo as
   **one `Document` snapshot per completed command**. A hide that lived only in
   `Scene` is outside that snapshot, so undo would silently skip it — the failure
   is invisible until a user hides something and then presses Ctrl-Z. Rhino
   restores hidden state on undo; matching it means the flag is in the document.

The `2.1` section says "adding `name` / `layer` / `visible` later … is a signature
break at every call site. Take a descriptor struct now." That still holds and is
not contradicted: the descriptor is how the render side learns the flag. The
correction is only about **where the truth is** — `Element` owns it, the scene
carries a mirror of it, and the mirror is refreshed when the scene is rebuilt
from the document. A cache of a document fact is not a duplicate record of it.

**The bug this row exists to prevent is divergence between draw and pick.** There
are three consumers and they must not each grow their own filter:

- the per-object uniform write and the draw loop (`renderer.rs:427-433` and
  `:523-534` — note both walk `scene.objects` twice, so a filter applied to one
  and not the other misaligns every dynamic offset after the first hidden
  object);
- `2.2`'s raycast loop over objects in `scene.rs`;
- `Scene::bounds` (`scene.rs:101-127`), whose only consumer is
  `OrbitCamera::fit_bounds` via `wasm_api.rs:164-165`.

Picking hidden geometry is the classic form of this: the object is invisible, the
click selects it anyway, and the user has no way to see what they hit. Expose one
predicate on the scene and have all three read it.

Definition of done, as invariants rather than shapes:

- A hidden object is not drawn **and** is not returned by `raycast`, and the
  object drawn at every dynamic uniform offset is the one that offset was written
  for after an object in the middle of the list is hidden.
- Hiding is not deleting: the `ObjectId` and the `ElementId` still resolve while
  hidden, and showing again restores the object without re-adding it.
- With every object hidden, `Scene::bounds()` is `None` — zoom-extents frames
  what can be seen, and `fit_bounds` already handles the empty case
  (`camera.rs:511`). Framing a degenerate box at the origin is the wrong answer,
  not a harmless one.
- Visibility survives a `Document` clone, which is what makes it undoable. That is
  host-testable today via `Element`'s existing `Clone` + `PartialEq`.

**Not in scope.** `Lock` — its consumer is a selection set, and Phase 2 selection
has no row yet; adding a flag nothing reads is exactly what the `2.1` section
rules out ("add the *fields* only when a consumer exists"). `layer`, per above.
Any `wasm_api.rs` entry point for the `Hide` / `Show` commands themselves: that
file belongs to `GATE` and `2.1`, and the commands belong to Phase 1's session
machinery. This row delivers the state and the three consumers, not the command.

**D12 — the extension is `Lock`**, named on the same Phase 2 command list. So do
not thread a bare `visible: bool` through three signatures; a second per-object
attribute must land additively, on both the `Element` side and `2.1`'s
descriptor. Leave the room, do not build it.

Ownership and deps: `element.rs`, `scene.rs`, `renderer.rs`. `0.6a` because it
owns `element.rs` first, `2.1` because it owns `scene.rs` and `renderer.rs` first
and supplies the descriptor and the `ObjectId`, `2.2` because the "hidden objects
are not picked" invariant needs a raycast to exist and because it is the other
row on `scene.rs`. All three edges are real ordering, not caution.

### 0.4b — extrusion: the operation `test_shapes.rs` is a stand-in for

**Evidence.** `0.4` needed prisms to test topology against, so
`crate/src/kernel/topo/test_shapes.rs` builds them — box, concave L-plan,
genus-1 with a through hole, and a solid with a void — but it is `#[cfg(test)]`
and owns no task. `GATE` must rebuild the `seedExampleScene` L-plan mass as a
real `Solid` through `wasm_api.rs`, which cannot see a test module, and
`kernel/ops/extrude.rs` (created by `SETUP-1`, six lines of doc comment) belongs
to nobody. Without this row `GATE` would have to write an extruder into
`wasm_api.rs`, a file it owns for entirely different reasons.

**Done looks like:** a pure function in `kernel/ops/` taking a profile (outer
ring plus hole rings), a sweep vector and a `FeatureId`, returning a `SolidId`
in a caller-supplied `Topology`, such that `validate_solid` reports **no
defects** for every shape `test_shapes.rs` covers. That is the acceptance test,
and it is a strong one: it exercises manifoldness, winding, outward normals,
genus and the name-versus-adjacency cross-check at once.

**Read `test_shapes.rs` first.** Its header states the four conventions the
validator will hold you to — ring 0 anticlockwise and holes clockwise, ordinals
numbered across the input rings, `CapEnd::Start` meaning "the profile as drawn"
and never "the bottom", face normals away from material. The fixture code itself
is not the implementation: it only sweeps along `+Z`, only accepts straight
edges, and takes a raw `u32` where the real operation takes a `FeatureId` from
the feature history.

**It must not** touch `crate/src/kernel/topo` (that is `0.4`'s, and the builders
it needs are already public), add a dependency, or fold tessellation in —
`Solid -> MeshData` is `0.5b`'s.

**Room left, per D12:** the sweep is a *vector*, not a height, so a wall leaning
off vertical needs no signature change; and profiles are rings of `Curve`, not of
points, so the first arc-sided slab does not break the interface. Neither costs
anything to allow now and both are on the Phase 3 tool list.

### 0.6a — `Element::solid` follows `SolidId`

**Evidence.** `crate/src/model/element.rs:183` stores the solid as a raw
`EntityId` with a comment saying exactly why: "If `0.4` introduces its own
`SolidId` newtype, this field's type follows it — inventing one here would
pre-empt their decision." `0.4` has now introduced it
(`kernel/topo/handle.rs`), so the deferral has expired. Until it lands, an
element's solid handle cannot be passed to `Topology::solid` without a manual
wrap at every call site, and nothing stops a `LevelId` being stored there.

**Done looks like:** the field, its accessor and its setter take
`kernel::topo::SolidId`; `Document`'s tests still pass; no `EntityId` is
constructed by hand anywhere in `model/`. The dependency direction is unchanged —
`model/` already imports from `kernel::topo::id`.

**It must not** widen beyond `element.rs`. If `document.rs` turns out to need a
matching change, that is evidence for a second row, not a licence to edit it.

### 0.5b — the render offset: derived, not stored, and applied in two places

D8 already resolved the coordinate architecture and assigned this: "Task `0.6`
owns `MapConversion` / `ProjectedCrs` / `display_unit`; task `0.5b` owns the
render offset." What D8 does **not** settle is where the offset value lives at
run time, and the seam comments left across the crate disagree about who applies
it — `kernel/tess.rs:4` calls itself "the only place the model-origin offset is
applied", while `uniforms.rs:15-19` describes the camera side folding it into
`view_proj`. Both are right about their half; neither is the whole mechanism.
Settled here so `0.5b` does not have to settle it mid-tessellation.

**The offset is derived at run time and stored nowhere.** No `Document` field:
D8 puts render space outside the stored model, so `model/` stays closed, `0.6`'s
files are not reopened, and `1.2`'s undo snapshots carry nothing new. Survey
coordinates are already handled a level up by `MapConversion` (`georef.rs:110`),
so this offset exists only to keep f32 near zero — it is a render concern, and
persisting it would make it a model concern.

**It is an explicit parameter to the tessellation entry point, never a global.**
Same shape invariant 4 mandates for `Tolerance`, and here it is forced rather
than stylistic: `kernel/tess.rs` is pure while `renderer.rs` and `scene.rs` are
`#[cfg(target_arch = "wasm32")]` (`lib.rs:29-32`), so tess *cannot* read a value
the render side owns. Passing it in is the only design that compiles on the host,
and it is what keeps `0.5b`'s tests in the host suite.

**Derived means it can change, and a change invalidates every cached mesh.**
`0.5b`'s brief already carries a per-solid cache with a dirty flag
(`PLAN.md` Phase 0 checklist); the dirty condition **must** include *the offset
changed*. Otherwise the first recompute after a shift mixes meshes built against
two different origins in one frame — a defect that looks like geometry randomly
displaced by a constant, with no error anywhere. This is the one bug this
decision introduces that a stored field would not have, which is exactly why it
is written down rather than discovered.

**Therefore stability beats accuracy when choosing it.** Deriving it from the
scene-bounds centre **snapped to a coarse grid** (order 1024 m) makes it change
rarely, so ordinary orbiting and panning never invalidate the cache; tracking the
camera continuously would recompute constantly and defeat the cache entirely. The
exact constant is the implementer's call — the reasoning is not, so it does not
get re-derived from scratch.

**Two consumers must use one value, and the failure is invisible.** The
tessellated vertices, the camera position folded into `view_proj`, and each
object's placement at `ObjectData::new` all have to be offset by the *same*
vector. If they disagree, the entire model shifts by a constant: every screenshot
looks perfect, while picking is silently wrong everywhere. `uniforms.rs:15-19`
deliberately takes no offset parameter, stating that the **caller** subtracts it
— so the render half lands in `renderer.rs`, which `0.5b` does not own. See the
ownership split below.

**Consequence for `2.2`, recorded so it is not inherited as a bug:**
`pick.rs:9` assumes the caller adds the offset back when widening triangles to
f64, which presumes retained geometry is render-space. With a *derived* offset
that can change, retained pick geometry must either be stored in model space —
the simpler answer, and then the offset never enters picking at all — or carry
the offset it was built under. `2.2` decides; it must not assume the offset is
constant.

Definition of done, as invariants, all host-testable because `tess.rs` is pure:

- A solid placed at the ±1e4 m model bound tessellates, with the derived offset
  applied, to f32 vertices whose round-trip error is sub-millimetre. Contrast
  `uniforms.rs:160-176`, which today tolerates 1e-2 m precisely because no offset
  exists — that tolerance is the gap this closes.
- Re-tessellating after the offset changes yields geometry consistent with the
  new origin, and no cached mesh built against the old one survives.
- The offset is an argument, so a test can pass a deliberately absurd one and see
  every vertex move by exactly that vector. A global could not be tested this way.

**Ownership split, and why the render half is `GATE`'s.** `0.5b` keeps
`crate/src/kernel/tess.rs` alone. The camera-and-placement subtraction goes to
`GATE`, whose `files` column changes from `-` to `renderer.rs,wasm_api.rs`:

- `GATE` is already the single-agent task that rebuilds the seeding path and
  verifies the whole stack still renders unchanged. Checking that geometry,
  camera and placements share one origin *is* that verification — and a
  whole-model constant shift is exactly the class of defect a "no visible change"
  gate is built to catch.
- It keeps a new edge off the critical path. Widening `0.5b` to `renderer.rs`
  would force `0.5b -> 0.8`, putting a wave-2 task in front of `0.4 -> 0.5b`
  for no benefit.
- It closes part of `IDEA-12`: `GATE` declared `files: -` while demonstrably
  editing the `wasm_api.rs` seeding path, so it owned files no overlap check
  could see. Declaring them adds the required `GATE -> 0.8` edge and leaves
  `renderer.rs` totally ordered as `0.8 -> GATE -> 2.1`.

**`IDEA-9` was rejected against this section (`RECUR-IDEAS`, 2026-08-05, as
`substorm`) — settled, do not re-raise.** The row read "invariant 3 has no
implementation... `Document` carries no such field". Its premise is contradicted
above: D8 puts the offset outside the stored model deliberately, and this section
assigns both halves. The rejection also established that the "nothing in
`crate/src` mentions an origin offset" half of the row was factually wrong —
`kernel/tess.rs:4`, `uniforms.rs:15-19`, `geometry/mod.rs:208`, `pick.rs:9` and
`triangulate.rs:20` all reference it. If invariant 3 is ever questioned again,
the answer is here and in D8, not a new idea row.

### TOOL-6 — nothing in the repo validates WGSL (filed by `0.8`, 2026-08-05)

**Evidence.** `0.8` added `crate/src/shaders/overlay.wgsl`. It is pulled in with
`include_str!` at `renderer.rs:200` and handed to
`device.create_shader_module`, which compiles it **in the browser at runtime**.
So a syntax error, a `@location` that does not match the vertex layout, or a
struct field out of order passes `cargo test`, `clippy -D warnings`,
`cargo fmt --check` *and* the wasm32 check — all four legs of `done` — and first
appears as a blank canvas with a console message no gate reads. The same hole
covers `mesh.wgsl` and `grid.wgsl`, which have simply been lucky.

`0.8` validated all three out-of-tree with `naga::front::wgsl::parse_str`
followed by `naga::valid::Validator`, from a throwaway crate outside the
repository, and all three passed. That is not repeatable by the next agent, which
is the point of this row.

**What done looks like.** A gate fails when a shader is broken. Verify it is not
vacuous the way `TOOL-2` did: introduce a deliberate error in a copy of a shader
(a misspelled builtin, a missing semicolon, a `vec3` bound to a `Float32x4`
attribute) and confirm red, then confirm green when reverted.

**The dependency decision is the real content of this task.** `naga` 30.0.0 is
already in `Cargo.lock` — `wgpu` depends on it — so no new *transitive* code
enters the tree either way, but adding it under `[dev-dependencies]` is still a
new declared dependency and `AGENTS.md` requires that decision to be recorded
here by whoever takes the row. The two shapes considered while filing:

- **`crate/tests/shaders.rs` + `naga` as a dev-dependency.** Runs inside
  `pnpm test:core`, so it is covered by `done` *and* CI, and it is the only
  option that catches a broken shader before the offending agent marks the task
  done. Costs a dev-dependency and a little host build time. Note the host build
  currently does not compile `wgpu` at all (invariant 1 keeps `cargo test` at
  ~1s) — `naga` alone is far cheaper than `wgpu`, but measure it rather than
  assuming, because that ~1s is a stated property of this repo.
- **`scripts/check_shaders.sh` called only from CI.** Keeps `crate/Cargo.toml`
  untouched, but catches nothing until after a push, and a script that builds a
  helper crate on the fly is slower and more fragile than a `#[test]`.

Prefer the first if the timing measurement allows it; record the number either
way. The row owns `crate/Cargo.toml` so that choice is available — that is the
*only* reason it appears in `files`, and it is not licence to touch anything else
in the manifest, least of all the target-gating that invariant 1 depends on.

**What it must not do.** Do not edit any `.wgsl` file, `renderer.rs` or
`scene.rs` — `GATE` and `2.1` are queued on `renderer.rs` and a shader change is
a rendering change, not a tooling one. If validation reveals a real defect in a
shader, report it and file a row; do not fix it here.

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
8. **One task per session, then stop.** Hold one claim, finish it, report the
   board, end. A second task in the same session works from the residue of the
   first instead of a clean read of the code, which is where half-remembered
   tolerances and ownership boundaries come from. Full reasoning in `AGENTS.md`.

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
- `Object` (`scene.rs:53`) has no id, name, layer or visibility — now split
  across tasks `2.1` (id) and `2.3` (visibility, which lands on `Element`); the
  name already exists on `model::Element` and layers are not a concept the repo
  has yet
- `prism()` (`primitives.rs:33`) is a faceted N-gon; its test tolerates 1% error
  (`primitives.rs:103`) — will become an exact `Arc`-based cylinder
- No linter, formatter, or CI
