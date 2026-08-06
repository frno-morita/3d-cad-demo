# Aurora — roadmap and progress

Living document. Update the checklists and the decision log as work lands.
Durable rules live in `AGENTS.md`.

Last updated: 2026-08-06
Baseline commit: `d283600 [WIP]: Initial commit.`

## You are here

**Phase 0 is complete, `GATE` included.** Done: **0.9 (tooling)**, **`SETUP-1`
(module skeleton)**, **`SETUP-2` (contracts)**, **0.1 (tolerance)**, **0.2
(geometry)**, **0.3 (naming)**, **0.4 (topology)**, **0.5a (triangulation)**,
**0.5b (tessellation)**, **0.6 (model)**, **0.7 (f64 camera)**, **0.8 (overlay
lines)**, **1.0 (command parser)**, **1.1 (modal session)**, **2.0 (ray math)**,
**0.4b (extrusion)**, **5.0 (CPlane)**, **4.0 (gumball)**, **`GATE`** and every
`TOOL-*` row through **`TOOL-8`** plus **`TOOL-14`**; `TOOL-9` … `TOOL-13` are
open tooling rows, so
read `./scripts/task.sh status` rather than this sentence, which has now been stale
twice (`IDEA-13`). The remaining `0.x` rows on the board are defect and dedupe follow-ups
filed after their parent landed, so read `./scripts/task.sh next` for that list
rather than a restatement here (`IDEA-13`). **568 host tests as of `4.0`
landing** — 552 unit, plus the four WGSL tests in `crate/tests/shaders.rs`
(`TOOL-6`) and the seven gate tests in `crate/tests/gate.rs`, plus five doc
tests.

**The app now draws what the kernel builds.** `wasm_api.rs` builds no triangles:
every shape is a `Profile` handed to `kernel::ops::extrude`, refused if
`validate_solid` reports a defect, and meshed by `TessCache`. The whole path from
a JavaScript footprint to a vertex buffer runs through the substrate, and the
render offset is applied on both sides of the f32 boundary — vertices in
`tess.rs`, camera and placements in `renderer.rs`.

The kernel now has real algorithms, not just types: `Tolerance`'s comparison
helpers, `PersistentName`, `Line`/`Arc`/`Plane` implementing the five geometry
traits with exact closed-form projection, and a **B-rep with a validator** —
`Vertex`…`Solid` in typed generational arenas, checked against sixteen
invariants including outward normals by the divergence theorem and a derived
Euler-Poincare genus — and, since `0.4b`, an **extrusion that builds one outside a
test module**, so a real solid can be handed to tessellation and to the
verification gate — which, since `0.5b`, **exists**: a solid becomes a
flat-shaded `MeshData` in render space, and the whole path from a footprint to a
vertex buffer is host-testable. Since `GATE`, that path is also the one the
running app uses.

Coordination tooling is settled, so the next sessions should be pure substrate
work. Before starting two or three agents in parallel, read the **collision-risk
table** under "Parallel development" — it says which tasks are safe to run
concurrently in one working tree, and which will make each other's `done` fail.

The repo renders correctly but is not yet a drawing tool. It can display
geometry created programmatically (`seedExampleScene` in
`src/lib/aurora/state.svelte.ts#seedExampleScene`) and orbit a camera. There is no
interaction with geometry yet.

### Next action

**D27 (2026-08-06, user-directed) put `0.3b` beside it:** `NameRole` gains a
bounded `FaceSet` so a four-face vertex and a non-manifold edge become nameable,
with identity defined over the generators present so the bound stays revisable. It
is wave 3, available now, one file (`crate/src/kernel/topo/id.rs`), and it moves no
call site. Its validator half is `0.4f`, which waits on `0.4c`'s file lock.

**D26's row `0.4e` landed 2026-08-06**, so
`crate/src/kernel/topo/topology.rs#pub fn remove_solid` exists and `IDEA-42`'s
orphan leak is now the one-call fix it was promised to become — a call in
`wasm_api.rs`, which is `2.1`'s file, not a new mechanism. Phase 2's `Delete` and
Phase 6's booleans have their deletion primitive; neither is a row yet.

**D25 (2026-08-06, user-directed) added four rows that land before Phase 3:**
`0.3a` (a `PersistentName` resolver), then `0.6b` -> `0.6c` -> `0.6d` on
`model/`. Read D25 and the "Wave 2.5" section before claiming any of them.
`0.3a` is the one to take first — it is independent of the other three, and D25
shows it is needed twice over (parametric regeneration *and* annotation that
survives a rebuild). None of the four blocks `2.1`, `3.0` or any tooling row, so
they parallelise with everything already on the board; what they block is the
Phase 3 *drawing tools*, which mint `Element`s and would freeze `Element`'s shape.

**`GATE` is done, so Phase 0 is closed and `2.1` (stable object handles) is
unblocked** — it is the head of Phase 2 and the widest row on the board, owning
`renderer.rs` after `GATE`. Read the `GATE` session-log entry before it: object
ids handed to JavaScript are `scene.objects` indices that survive an
origin-triggered rebuild only because `App::sync_scene` walks `App::solids` in
order, `Scene` still has no replace/remove API (`2.1` should give it one), and
`renderer.rs` now reserves **two** leading uniform slots — `GROUND_SLOT` and
`OVERLAY_SLOT` — so scene objects start at index 2. That last one is exactly the
"dense uniform-slot mapping" `2.1`'s row says it must resolve.

Everything the renderer receives is now in **render space**: vertices from
`tess.rs`, `view_proj` and `camera_pos` folded in `renderer.rs`, and
`Scene::bounds` therefore render-space too — `zoomToFit` widens back through
`origin.to_model` before touching the camera, and anything else that reads bounds
must do the same.

Before consuming topology, read the `0.4`
session-log entry: the pcurve slot is on the `EdgeUse` rather than the `Edge`,
face normals point **away from material** (so a void's signed volume is
negative), a face's loops wind about its *surface's* normal rather than the
face's, and `Topology::loop_polygon` returns a **chord** polygon — which is why
`0.5b` refuses a curved edge outright rather than drawing its chord.

**`0.4b` is done, so `0.5b` and `GATE` have a `Solid` that is not a test
fixture.** Call `kernel::ops::extrude::extrude` rather than hand-building a shell,
and read the `0.4b` entry first: input winding is normalised but `profile_edge`
stays an input-wire ordinal, the sweep is a *vector* so the caps are named by
sweep parameter and not by height, a profile hole is a **through** hole (genus 1,
one shell, no void), and arcs in a profile are *rejected* — reserved for the
cylindrical `Surface` variant, not chorded.

Before writing tests anywhere in the kernel, read the `0.1` session-log entry on
**power-of-two tolerances** and the `0.2` entry on **second differences**:
exact-boundary assertions on distances test `sqrt` rounding rather than the
implementation, and a finite-difference check of a second derivative at `h = 1e-6`
is accurate to only ~1e-4. Both entries also record that the tests were
mutation-checked; that is the standard here, and in `0.2` it found a real bug and
a dead branch that reading the code had not.

`1.1` is done, so the Phase 1 chrome (`wasm_api` + `CommandLine.svelte`) and the
Phase 3 tools have a machine to drive. Read the `1.1` entry before either: the
session **does not run commands** — it is a coroutine the caller advances with
`ask`/`finish` — `Mode` has a fifth state (`Running`) for a command that has not
asked anything yet, answers are already world-space f64, and three inputs (`<45`,
a bare number at a point prompt, a nested command name) are deliberately refused
and reserved. **`1.2` (undo/redo) is still unwired**: `Session::finish` is the
documented hook, but `history.rs` is an empty stub, so whoever integrates Phase 1
needs both files.

Run **`./scripts/task.sh next`** for what is claimable; it is the only non-stale
source. A hardcoded list here was wrong within minutes of being written, which is
why there is no longer one. It lists in **wave order, then file order** — which is
*supposed* to mean most-unblocking first, and currently does not: wave 3 is headed
by `3.0`, which unblocks nothing, above `0.6a` and `TOOL-8`, which unblock three
each. Eight rows are misplaced that way today. `TOOL-13` makes it a `lint` finding
and reorders the board; until then, read the wave as the priority and not the
position within it.

Run **`./scripts/task.sh lint`** after adding or editing a row in
`.aurora/tasks.tsv` (`TOOL-7`) **or in `.aurora/ideas.tsv` (`TOOL-8`)**. The graph
half checks fields, ids, deps, waves, cycles, and that every pair of rows sharing a
file — including a directory containing one — is ordered by a transitive dependency
path. The ideas half checks five fields, ids that are unique **and gapless** (a hole
is a row a concurrent whole-file write dropped, `IDEA-24`), the five-word status
vocabulary, outcome-versus-status, and that every `promoted` row names a real task
and every `settled` row cites a real `D<n>`. It is expected to print **zero**
findings on both, and three waived ones on the graph; anything else is yours. The
`awk` one-liners the `task-proposal` skill still documents saw 18 of the 64 real
overlaps, so do not substitute them.

`lint` also **prints the idea queue**: the `open` count, the topmost `open` row, and
every `decide` row with its question in full. That is a backstop for the reporting
duty in `AGENTS.md`, not the duty itself — it prints to your terminal, and D18 is
about what reaches the user.

`0.6` is done, so **`1.2`** (undo/redo) is claimable — it needs only `Document`,
which is now a real, `Clone`-able, `PartialEq` snapshot unit — and **`GATE` waits
on nothing**. Read the `0.6` entry on the deletion cascade before touching the
model: a snapshot restore is a whole-document assignment, which is what makes `1.2`
a ring of clones rather than a command-inverse scheme.

**`4.0` is done, so the gumball exists and is invisible.** Nothing consumes
`HandleShape`, so drawing it is `4.1`, which must follow `2.1` — both own
`renderer.rs`. Read the `4.0` entry before either: the widget's scale is taken
**once, at its origin**, and passing a per-point scale would shear it; hit testing
ranks by kind before distance, with `Rotate` deliberately last so edge-on arcs
cannot steal an axis arrow in a plan view; `Drag` is not `Copy` because rotation
accumulates; and `Drag::transform` returns a `DAffine3`, so a caller holding a
`DMat4` placement converts with `DMat4::from`.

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

**2026-08-06** — **D28 recorded and `IDEA-6` settled (as `australis`, a second
claim in one session, user-directed).** The user answered the worktree question
**(b)** — stay single-tree — and stated the ceiling that makes it safe: three
concurrent agents is the expected maximum. `RECUR-IDEAS` was claimed and released
for this one row; **no other triage was done**, so the queue is untouched at 26
open and still wants a real pass. No code changed; both lints clean, 202
citations resolving.

**It is `settled`, not `promoted`, and the distinction is not pedantry.** The
instruction said "promote", but `promoted` means *became a task* and the linter
enforces that its outcome names a real row in `tasks.tsv`
(`scripts/task.sh#idea-promoted`). Answer (b) declines the work, so promoting it
would have meant inventing a task row for something nobody is going to build —
the exact inflation D15 created `settled` to avoid. The rule therefore lives in
the decision log as **D28** and the row cites it, which is D15's shape unchanged.

**What actually changed is the trigger, not the posture.** D11 already said
scheduling over isolation at 2–3 agents; the standing plan added "both need
completed work to be **committed**, and nothing is committed yet — so that is the
trigger to revisit". That trigger has *fired*: three commits exist and `main`
tracks `origin/main`. A fired trigger left in place fires forever and decides
nothing, which is why this row survived four re-reports as a `decide` — it was
not waiting on a fact, it was waiting on a rule. The condition is now the
**fourth concurrent agent**, which is what D11 reasons about in the first place.
The collision-risk section's bullet was rewritten to match, so the plan and the
decision log no longer disagree about when isolation gets revisited.

**(a)'s precondition is recorded rather than left to be re-derived.**
`.aurora/claims/` is gitignored, hence per-worktree, so per-agent worktrees
require moving claims to `$(git rev-parse --git-common-dir)/aurora-claims/`
*first* — otherwise the one mechanism that stops two agents taking one task
becomes the mechanism that guarantees they do. That is an edit to
`scripts/task.sh`, which `TOOL-9` -> `TOOL-11` -> `TOOL-13` already queue on.

**2026-08-06** — **`0.4e` done (as `borealis`): topology can delete, and what
survives a deletion is decided by reachability rather than by stored state.**
`crate/src/kernel/topo/topology.rs#pub fn remove_solid` marks everything the
target reaches, marks everything every *other* live root reaches, and sweeps the
difference — D26 as written: no back-references, no reference counts, and no
live entity left holding a dead handle. 574 host tests (565 + 9), all four
`done` legs clean.

**The mark walk is total, and that is the one place this departs from the
traversals already in the file.**
`crate/src/kernel/topo/topology.rs#pub fn edge_adjacency` — and through it
`shell_edges` and `shell_vertices` — returns `None` at the first dead handle, so
it refuses to walk precisely the damaged topology a deletion has to cope with.
`crate/src/kernel/topo/topology.rs#fn reachable_from` therefore walks
solid -> shells -> faces -> loops -> edge uses -> edges -> vertices itself, where
a handle that does not resolve contributes nothing and is not an error. Measured
rather than asserted:
`crate/src/kernel/topo/topology.rs#fn the_walk_finishes_where_the_adjacency_query_refuses_to_start`
kills one edge of a box, checks that `edge_adjacency` now answers `None`, and
requires the deletion to still empty all six arenas.

**D12's room is a one-variant `Root` enum, not a `SolidId` threaded through the
walk.** `crate/src/kernel/topo/topology.rs#enum Root` and
`crate/src/kernel/topo/topology.rs#fn roots` keep "which entities are roots" in
one place, because `Shell` already names `Shell::open` as its additive extension
and an open shell outside any solid is a root with no `SolidId`. The public
signature stays `remove_solid(SolidId)` — the room is left, the extension is not
built.

**One case the row asked for is not representable, and the tests say so instead
of faking it.** Two *closed* shells cannot share a face and both keep outward
normals: a shell stores bare `FaceId`s with no per-shell sense, so the shared
face's normal would have to point two ways at once. The sharing case that is also
a pair of valid solids is therefore two solids over one shell —
`crate/src/kernel/topo/topology.rs#fn two_solids_over_one_shell_share_all_of_it`,
which is where `validate_solid` is asserted clean after the first deletion.
Sharing at face and at single-vertex granularity is pinned by exact survivor
counts instead
(`crate/src/kernel/topo/topology.rs#fn a_face_in_two_shells_outlives_the_first_solid`,
`crate/src/kernel/topo/topology.rs#fn a_single_shared_vertex_is_kept_for_the_edge_that_reaches_it`),
each backed by a local `assert_no_dangling` that walks every live entity's
handles — stronger than `validate_solid` here, since the validator only sees what
one solid reaches and cannot see an entity the sweep stranded outside every root.

**Counts, not shapes, because every wrong cascade still validates.** A sweep that
stops one level early dangles nothing; it leaks. So the test written first is
that removing the only solid leaves all six arenas at zero, over a box, a box
with a void and a holed prism — the void and the inner loop being the two
branches a walk down the outer shell alone would miss. Order independence is
compared over live handles rather than over two `Topology` values
(`crate/src/kernel/topo/topology.rs#fn deletion_order_does_not_change_the_live_set`),
and asserts both halves: the live sets are equal *and* the arenas are not, since
the two orders push freed slots in different orders. Two deliberate mutations
were caught — dropping the `kept` set failed the three sharing tests and nothing
else; dropping the vertex sweep failed eight.

**Three boundaries held, all of them the row's.** Rootless entities are untouched
by construction and
`crate/src/kernel/topo/topology.rs#fn an_entity_no_root_reaches_is_left_alone`
pins it, so `IDEA-42` stays open and is still one call in `wasm_api.rs` (`2.1`'s
file). No revision stamp: deletion is a mutation
`crate/src/kernel/tess.rs#pub fn invalidate` cannot observe, and the caller's
obligation is now stated in `remove_solid`'s doc comment where `IDEA-38` can
find it. And `crate/src/kernel/topo/topology.rs#pub(crate) fn remove_for_test`
stays `#[cfg(test)]`: a *correct* cascade can no longer produce a dangling
handle, so deleting the hook would delete the only route to `Defect::Dangling`
and the only way to build the damaged topology the walk is required to survive.
Its doc comment now points at `remove_solid` and D26 rather than saying the
cascade is undecided. No file outside `topology.rs` was touched.

**2026-08-06** — **`0.2a` done (as `australis`): `Plane::new` and
`Plane::is_degenerate` are one rule now, and that rule is dimensionless.**
`crate/src/kernel/geom/plane.rs#pub fn new` is "the origin is finite and the
result is not `is_degenerate`". The two predicates were written separately and
disagreed on `(X * 1e200, Y * 1e200)` — rejected by
`crate/src/cplane.rs#fn new_rejects_hints_that_do_not_span_a_plane`, accepted
here, with `Plane::normal` returning `(0, 0, NaN)`. Deriving one from the other
is what stops them drifting apart a second time. Five new tests; 565 in the
suite alongside `0.4c`'s, both lints clean.

**Two cases the row's notes did not know about, measured rather than reasoned.**
The notes prescribed reusing `is_degenerate`'s first disjunct, `!cross
.is_finite()`. That is not sufficient, and both counterexamples are now pinned:

- Axes of **1e154** — each length is finite, and the cross product is
  `(0, 0, 1e308)`, whose *components* are finite. Its own `length()` overflows,
  so `normalize` divides by `inf` and `normal` returns `(0, 0, 0)`: finite, and
  not unit length.
- Axes of **1e-100** — the cross underflows to zero instead, and `normalize`
  returns `NaN`.

So the guard is the band test applied to the value whose length is actually
taken, the cross product, and not `is_finite` on it. The row states its
definition of done as an invariant — `new(..).is_some()` implies `normal` is
finite and unit length — and only that form satisfies it;
`crate/src/kernel/geom/plane.rs#fn a_constructible_plane_always_has_a_finite_unit_normal`
asserts it over fourteen axis pairs and asserts the constructor and the
predicate agree on every one, which is the equivalence the row is really about.

**`tol::unit` was not needed and was used anyway.** `0.1a` landed
`crate/src/kernel/tol.rs#pub(crate) fn unit` mid-session, so
`crate/src/kernel/geom/plane.rs#fn has_direction` is one line of delegation to
it. The row says explicitly that it does not depend on `0.1a` — true, the
missing check was a finiteness test, not a normalisation — but writing the band
out again here would have created the repo's fourth copy of it on the same
afternoon `0.1a` finished deleting the second.

**One definition-of-done bullet cannot be satisfied, and the row's own third
bullet decides which one goes.** The notes ask for (1) a 0.3 mm square that is
*not* degenerate, (2) a 1 m × 1e-7 m sliver that *is*, and (3) invariance under
uniform scaling of both axes. (1) and (2) are the same measurement: the square
encloses 9e-8 m² and the sliver 1e-7 m², so any predicate reading the enclosed
area alone must answer identically for both — the old one did, calling both
degenerate. (3) then rules area out altogether: scale that perpendicular sliver
up by 1e7 and it is 1e7 m × 1 m, which nothing would call degenerate, so no
scale-free test can reject the original. **Degeneracy is therefore an angle
question** — no usable direction on either axis or on their cross product, or
`tol.parallel` —
and `crate/src/kernel/geom/plane.rs#fn degeneracy_is_an_angle_question_not_an_area_one`
pins the contrast by holding the enclosed area at 1e-7 m² and varying only the
angle: 1e-7 rad spans a plane, 1e-10 rad does not.
`crate/src/kernel/geom/plane.rs#fn degeneracy_is_invariant_under_uniform_scaling_of_both_axes`
is the property that stops the dimensional error returning, and
`crate/src/kernel/geom/plane.rs#fn a_face_far_smaller_than_the_linear_tolerance_still_spans_a_plane`
is `IDEA-41`'s bug as a test.

**Deliberately visible outside this file:** `validate_solid` and
`tessellate_solid` no longer report small-but-legal faces as degenerate
carriers, which was the whole complaint. They still reject genuinely collapsed
ones — both files reach that state through a singular transform, and both tests
passed **unedited**. No file outside `plane.rs` was touched, and the three doc
comments in it that asserted what these defects falsified are now true rather
than deleted.

**The `done` gate refused first, correctly, and named someone else's file.**
`validate.rs` was mid-edit under `0.4c` and failed clippy; `blame_context`
attributed it to `corona`'s live claim and printed the file. Waited, retried,
passed — which is `TOOL-3` and `TOOL-5` working exactly as designed, and is
cheaper than the `--force` the message also offers.

**2026-08-06** — **`0.4c` done (as `corona`): a solid's shells are now checked
against one another, and a face's loops against one another.** Three additive
`Defect` variants — `ShellNotContained`, `ShellsOverlap`, `LoopNotContained` —
over one new public predicate,
`crate/src/kernel/topo/validate.rs#pub fn shell_contains_point`. 565 host tests
(553 + 12), all four `done` legs clean. Both symptoms the row was filed for are
now reported: the void a metre outside its box, whose `solid_volume` still
answers `7.0`, and `0.4b`'s measured 30 m³ against a boundary enclosing 32.

**The cheap band was taken, and it buys exactness rather than merely time.** The
row offered `|signed_distance|` against each face's *unbounded* surface versus a
projection-inside-the-loop test, and said to say which was taken. It is the cheap
one: `Surface::distance_to_point` per face, `None` at or inside `tol.join()`.
That over-refuses — a point 100 m away but level with the base of a box is
`None`, and the test says so — but it is what makes the **fan decomposition
exact**, which the projection form would not. The fan triangles over a loop form
a chain whose boundary is that loop and which lies entirely in the face's plane;
a chain confined to a plane cannot enclose a point off that plane, so the
arbitrary fan apex costs nothing. The band is precisely the guarantee that `p` is
off every face's plane. Concavity is therefore free, and
`crate/src/kernel/topo/validate.rs#fn point_in_shell_is_exact_in_a_concave_notch`
sweeps the L-plan's notch — inside the bounding box, outside the mass — to pin
it.

**The AABB accelerator was taken in one of the two places the row names, and
deliberately not the other.** For a *pair* of voids it is a pure skip: disjoint
boxes prove no vertex of either is inside the other, so the sums are not run and
the answer cannot change. For the flagrant "void wholly outside the solid" case
it would have been a second answer to the same question — a defect reported by
box arithmetic on a vertex whose own containment the winding form calls
undetermined — and the row's own budget (`O(voids * faces * vertices)`, "not a
per-frame path") does not need it. One truth beats one microsecond. The box is
over the shell's *vertices*, so it under-bounds a shell carrying arcs; that can
only skip a pair it should have summed, which loses a defect rather than
inventing one, and that direction is stated at the call site.

**The 2D half is orthonormal, not `(u, v)`.** A face's hole is checked against
its boundary by a signed-angle sum in a frame built from the surface normal
(`crate/src/kernel/topo/validate.rs#fn tangent_frame`), *not* in the surface's own
parameter space. A `Plane`'s axes may be skewed and are not unit length, so a
distance measured in `(u, v)` is not a distance in metres and the `join` band
would mean something different on every face. Winding by angle sum rather than by
crossings along a ray for the same reason the 3D half uses solid angle, and one
more: it needs no tie-breaking rule for a vertex exactly level with the query
point.

**Both checks are gated on their subject being sound**, extending the rule
already written for volume at
`crate/src/kernel/topo/validate.rs#pub fn validate_solid`: containment runs only
when *every* shell of the solid validates clean. A shell with a hole in it does
not divide space, so "inside" over one would be arbitrary, and reporting it on
top of `NonManifoldEdge` sends the reader after the second symptom. `0.4d`'s
fixtures will hit this — a rejected profile is not a broken shell, so nothing
there changes.

**What is still undetected is now written down, in the module header rather than
in this log**: a void poking through a non-convex wall with every vertex still
inside, two shells interpenetrating with no vertex of either inside the other,
and one face hole overlapping another face hole (only hole-against-boundary is
checked). All three need face-face intersection, which is Phase 6's. The first
two were required by the row; the third is the same gap one level down and is
reported here because the row's `LoopNotContained` is deliberately
boundary-only.

**`topology.rs` was not touched**, as the row requires: `loop_polygon`,
`shell_vertices`, `signed_volume` and `solid_volume` were all already public and
were all this needed. `test_shapes.rs` gained two fixtures and lost none —
`box_with_void` is now a call to `box_with_void_shifted(DVec2::ZERO)`, so the
defect fixture and the regression guard cannot drift apart.

**2026-08-06** — **`0.1a` done (as `borealis`): the "vector has no usable
direction" rule has one definition.** `pub(crate) fn unit(v: DVec3) ->
Option<DVec3>` now lives in `crate/src/kernel/tol.rs#pub(crate) fn unit`;
`sin_angle_between` is `Some(unit(a)?.cross(unit(b)?).length())` and `cplane.rs`
imports the helper instead of keeping its own. 553 host tests (552 + 1), both
lints clean, 172 citations resolving.

**Behaviour is unchanged, and that was checked rather than asserted.** The two
guards were already the same predicate written in two orders — `len > 0.0 &&
is_finite` versus `!is_finite || len <= 0.0` — and both reduce to "finite and
positive", since `> 0.0` is false for `NaN` and `is_finite` is false for `inf`.
The two pinned tests named in the row's definition of done passed **unedited**.

**One line of the old code was provably dead and is gone**, which is the only
observable difference: `sin_angle_between` re-checked `sine.is_finite()` after
normalising. Both operands are bounded by 1 once `unit` accepts them, so each
cross component is bounded by 2 and the length by `sqrt(12)` — the check could
never fire. `unit`'s own `u.is_finite()` re-check is kept because it guards the
*division*, which is where a subnormal length could in principle bite.

**The new test is the one that would have caught a divergence**, and it is
mutation-checked both ways.
`crate/src/cplane.rs#fn the_direction_rule_agrees_across_both_entry_points` sweeps
four directions across eleven magnitudes from 1e-200 to 1e200 and asserts
`Tolerance::same_dir(v, v)` is `true` exactly when `CPlane::from_normal(o, v)` is
`Some` — the equality holds because `u x u` is exactly zero and `v . v` is never
negative, so each side reduces to "does `v` have a usable direction". Reverting
`sin_angle_between` to a bare `normalize()` fails it at 1e200; making `unit`
reject everything fails the counter assertion instead of passing vacuously. That
counter is deliberate: a sweep that never crosses the band edge would satisfy the
equality while measuring nothing.

**The citation gate earned its keep on this row.** Deleting `cplane.rs`'s private
`unit` broke four `PLAN.md` anchors — three naming the deleted function, one
naming the import line the fix widened — and `scripts/check_citations.sh` named
all four before `done` ran. Under the old `file:line` form all four would still
have "resolved", to whatever now sits at those lines. That is D24's argument
reproduced by accident, one session after it was recorded.

**Not fixed, because the file is not this row's:**
`crate/src/kernel/tess.rs#Frame::new` is a fourth copy of the band, and its doc
comment now says something false — it points at "`cplane.rs`'s `unit`", which no
longer exists. Filed as `IDEA-56`; the helper is `pub(crate)` so whoever claims
`tess.rs` next pays one line for it. `Plane::normal`'s unguarded `normalize`
stays with `0.2a`, which does not depend on this row: `0.2a`'s fix is in
`Plane::new`, and `unit` is available to it but not required.

**2026-08-06** — **D27 recorded and `IDEA-54` promoted (as `keogram`, second
`RECUR-IDEAS` claim in one session, user-directed).** The user answered the arity
question **(c)** and explicitly overrode D13's one-promotion-per-pass cap to have
it recorded immediately. Filed `0.3b` (the type, available now) and `0.4f` (the
validator half, behind `0.4c`'s file lock). No code changed; both lints clean, 171
citations resolving. `decide` queue 3 -> 2.

**The recommendation survived contact with the code, but the question did not.**
Two corrections, and each makes the change cheaper or more urgent than the row
claimed:

1. **Option (a) was never a proposal — it is the shipped rule.**
   `crate/src/kernel/topo/validate.rs#NonGenericVertex` already rejects any vertex
   whose adjacent-face count is not exactly 3, naming `0.3`'s scheme as the reason.
   Arity is enforced *twice*, in the type and in the validator, so a four-face
   vertex is invalid geometry today — and D25 says that configuration is ordinary
   in grid-aligned architecture, not degenerate.
2. **`NameRole` is not frozen by D10, and I said it was.** `id.rs`'s own header
   freezes `EntityId` and `FeatureId`; `PersistentName` is `0.3`'s, and `0.3` is
   done. The claim appeared in `IDEA-54` and I repeated it to the user before
   checking. It is an ordinary edit to a done row's file, which is why `0.3b` needs
   no reversal and no waiver — only a dep on `0.4`, which owns the directory.

**(b) was refused on a property the repo states in code.**
`crate/src/kernel/topo/topology.rs#what lets a whole document's topology clone in six allocations`
is the arenas' stated design property, and a `Vec` inside `PersistentName` turns
every `1.2` undo snapshot into one allocation *per entity*. It is not even smaller:
a `Vec` is 24 bytes inline, so both forms land within a few bytes of each other.
Same expressiveness, strictly worse cost — there is no axis on which (b) wins.

**What was actually decided is not the array size.** No fixed bound is total: a
pyramid apex has as many faces as its base has edges, so any `MAX` is a guess. The
design makes the guess *cheap to revise* instead — `PartialEq`, `Ord` and `Hash`
are hand-written over the generators present and **never derived over the padded
array**, so a name built under `MAX = 4` has the same identity, ordering and hash
under `MAX = 8`. Padding is representation, not identity. That single property is
what turns the arity number from a commitment into an implementation detail, and
`0.3b`'s definition of done makes it a test rather than a comment.

**Deliberately not done: the implementation.** The override was on the promotion
cap, not on file ownership or one-task-per-session. `0.3b` is claimable now and
`0.4f` is behind `0.4c`.

**2026-08-06** — **`RECUR-IDEAS` pass (as `keogram`), user-directed: answer
`IDEA-22` and turn it into work.** Queue 20 -> 19 open: one promotion (`0.4e`),
one rejection, one row moved to `decide`, and one new row filed (`IDEA-55`), which
is why the net is 1 and not 2. Graph lint 0 findings, ideas lint 0 findings, 160
citations resolving.

**D26 recorded, and `IDEA-22` promoted to `0.4e`.** The user chose **(c)
mark-and-sweep**, the option `drapery` added and recommended one pass earlier.
Deletion removes what is reachable from the target solid minus what is reachable
from every other live solid: no back-references, no refcounts, no dangling ids.
The reasoning is in D26; what this pass added was measurement.

**The row's own evidence had one error, and it changes the implementation.**
`IDEA-22` says `shell_faces` and its siblings "already ARE the mark phase". They
are the right shape and the wrong totality — `shell_edges` and `shell_vertices`
both route through `crate/src/kernel/topo/topology.rs#pub fn edge_adjacency`, which
returns `None` as soon as any handle in the shell is dead, so the query refuses to
walk exactly the damaged topology deletion exists to clean up. `0.4e` therefore
specifies its own total traversal rather than reusing them. Everything else in the
row checked out verbatim: `crate/src/kernel/topo/store.rs#pub fn remove` is still
the crate's only removal and still calls a dangling neighbour "a modelling error,
not an arena error", and `crate/src/kernel/topo/topology.rs#pub(crate) fn remove_for_test`
is still `#[cfg(test)]` for the reason D26 has now retired.

**`0.4e` is deliberately one file and three refusals.** It owns
`crate/src/kernel/topo/topology.rs` alone — the arenas are private fields, so the
sweep cannot live anywhere else, which is also why it needs no new module and so
does not collide with `0.3a`'s `mod.rs`. It must not sweep rootless orphans (that
is `IDEA-42`, whose remaining half is one call in `2.1`'s `wasm_api.rs`), must not
add a `Topology` revision stamp (`IDEA-38`, which deletion makes *worse* and which
this row must only document), and must not add a back-reference of any kind, since
that is the refused option (a) arriving through the back door.

**Where it sits on the board, and why not at the top.** `0.4e` is wave 3 and
available now — the earliest it can be, since `0.4` is wave 2 — but nothing on the
board depends on it, so by `tasks.tsv`'s own ordering rule ("leaves last") it goes
below the wave-3 rows that unblock others rather than above them. Putting a leaf at
the top of the wave is exactly the misdirection `IDEA-46`/`TOOL-13` measured, and
it would have added a ninth instance. The user-directed priority is recorded in
**"Next action"** instead, which is the mechanism D25 already used for the same
purpose, and `next` will still list it.

**Rejected `IDEA-19` (thick overlay lines) on a falsified premise.** "The gumball
is drawable but not grabbable" is not how the widget picks:
`crate/src/gumball.rs#pub fn hit_test` takes a pointer ray plus a pixel radius
(`crate/src/gumball.rs#pub const DEFAULT_PICK_RADIUS_PX`) and drops any handle
whose screen distance exceeds it, so a grab is measured against the handle's own
geometry and has never depended on the drawn line width — `4.1`'s section says the
same thing from the other side ("convert the click radius, do not change the hit
test"). What survives is appearance, which is `4.1`'s call as the row that draws
the widget; a genuine quad expansion also needs `overlay.wgsl`, which no live row
declares, so the row as written was about a shader nobody may edit.

**`IDEA-54` (`NameRole` arity) moved to `decide`, with a fourth option and a
second reason.** `crate/src/kernel/topo/id.rs#needs a decision recorded in` already
refers the call out, and D25 item 5 repeats it — but the harder constraint is
ownership: `id.rs` is `SETUP-2`'s file and its public API is **frozen** by D10, so
any answer that changes the type is a recorded reversal, not a task an agent may
claim. Added (c), a bounded inline array with an overflow variant, which is the
D12-shaped answer and was missing from the row's two.

**Left open deliberately, and one prediction came true.** `drapery` wrote that
`IDEA-42` "becomes promotable the moment `IDEA-22` is answered". It is answered, so
`IDEA-42` is now the strongest candidate for the next pass's single promotion — its
mechanism exists as `0.4e` and what remains is a caller in `wasm_api.rs`. The
queue's dominant shape is unchanged otherwise: `IDEA-20`, `-27`, `-32`, `-40`,
`-43`, `-44`, `-52` all name a file no available row declares, and `TOOL-9` is the
row that will surface them at the moment the owning task is claimed.

**Filed `IDEA-55`, which is a hole in that last sentence.** `TOOL-9` matches
cross-references by **id**, and `0.4e` is the first row to make the gap concrete:
`IDEA-36` and `IDEA-38` both live in `topology.rs` and name no task id, so the
agent who claims `0.4e` — the first ever to hold that file — is shown neither.
`TOOL-9` is available and already parses both files, so matching the `files`
column costs one comparison now and a second row later.

**2026-08-06** — **`RECUR-IDEAS` pass (as `drapery`), user-directed, focused on
`IDEA-22`.** Queue 21 -> 20 open. One promotion, one `decide` row's options
rewritten, and `IDEA-54` deliberately untouched because this same agent raised it
one session earlier.

**Promoted `IDEA-41` into `0.2a` rather than into a new row.** Verified this pass:
`crate/src/kernel/geom/plane.rs#pub fn is_degenerate` passes `|u x v|` — an
**area**, m² — to `crate/src/kernel/tol.rs#pub fn near_zero`, which compares
against `linear` = **1e-7 m**, a length. The threshold therefore lands at axes of
~3.16e-4 m, so a legal 0.3 mm square face reports degenerate and `validate_solid`
rejects it. A dimensional error has no correct tolerance value, which is why this
is a fix and not a tuning. The scale-free replacement already exists and is public
— `crate/src/kernel/tol.rs#pub fn parallel` — so the row gained a definition of
done, three tests and one trap (`parallel` fails *closed* on non-finite input,
which would swap one fail-open for another if `is_degenerate` delegates before
checking the axes). Folded into `0.2a` because it is the same small file and that
row already reasons about the same function; two rows on one file queue two agents
on one lock (`task-proposal`, "prefer editing an existing row"). Its own "must not
hide in a constructor row" worry is answered with a dedicated heading rather than
a dedicated owner.

**`IDEA-22`'s options were wrong as written, and the row now says so.** The
question — how far does topological deletion cascade — stands, but both options
it offered fail on inspection:

- **(a) refuse while any use remains** needs backrefs or refcounts, which
  contradicts `entity.rs`'s stated downward-only reference rule, and it cannot
  delete a solid at all: that solid's own faces reference its own shells, so a
  refcount never reaches zero from the top.
- **(b) delete the sub-tree, stopping at shared edges/vertices** cannot be
  implemented as stated. "Shared" is undecidable without exactly the information
  (a) maintains, so (b) either leaves dangling ids or is secretly (a).

**And (b)'s appeal to precedent is a misreading of `0.6`.** Checked against the
code: `crate/src/model/document.rs#pub fn remove_element` *does* cascade to
openings, but clears every back-edge as it goes — its own doc says the cascades
"keep the relation consistent rather than leaving dangling ids behind" — and
`crate/src/model/document.rs#pub fn remove_level` does not cascade at all, keeping
the elements and clearing their reference. `0.6`'s invariant is **never leave a
dangling id**, which is exactly what (b) proposes to give up. The model affords
this without backrefs because its one relation is stored bidirectionally and its
level references are found by a full scan.

**A third option was added and is recommended: (c) mark-and-sweep.** Delete what
is reachable from the root being removed, minus what is reachable from every other
root. No backrefs, no refcounts, no dangling ids, and it degrades correctly to a
face shared by two shells — which matters because D25 keeps the non-manifold door
open. The mark phase already exists as
`crate/src/kernel/topo/topology.rs#pub fn shell_faces` and its edge and vertex
siblings, all three already returning `BTreeSet`. **The answer is the user's; the
row stays `decide`.**

**Left open deliberately.** The dominant shape of this queue is now *live defects
blocked on file ownership* — `IDEA-19`, `-20`, `-27`, `-32`, `-38`, `-40`, `-42`,
`-43`, `-44`, `-52` all name a file no live row declares. Rejecting them would be
false; `IDEA-33` already tried to summarise the class and was rejected for being a
summary. Two premises have quietly gone stale in the queue's favour and are worth
a look next pass: `0.8a` now declares `crate/src/geometry/mod.rs`, so `IDEA-40`'s
"outside every row's file set" is **false**, and `0.8a` also declares
`crate/tests/gate.rs`, which is half of `IDEA-44`. `IDEA-42` is not independent —
it is `IDEA-22`'s concrete instance, and `wasm_api.rs` states the leak outright
("The rejected solid does stay in the `Topology`… an orphan nothing references"),
so it becomes promotable the moment `IDEA-22` is answered.

**2026-08-06** — **D25 recorded (as `drapery`, no claim held).** User-directed
scope decision, prompted by a question raised against `IDEA-22`: *is the kernel
general enough for architectural work — walls, shared geometry, BIM?* No code
changed. Precedent for recording a user decision without a claim is D22, D23 and
D24, none of which has a task row; `PLAN.md` also cannot be declared in a row's
`files` without nominally forbidding the session-log duty every agent owes
(`IDEA-13`).

**The audit's answer was narrower than the question, and the narrowing is the
result.** Three findings, all measured against the code rather than assumed:

1. **The kernel is not the constraint.** Non-manifold topology is *already
   representable* — `Loop` holds `uses: Vec<EdgeUse>` with no arity bound, the
   `Topology` builders check that handles resolve and nothing else,
   `edge_adjacency` returns a `Vec<FaceUse>` per edge rather than a pair, and
   `Shell::open` is already named as the additive extension. Manifoldness lives
   only in the validator, as `Defect::NonManifoldEdge`. Sharing geometry is a
   validation policy here, not a data-model rewrite.
2. **The premise needed challenging.** Shared geometry is fundamental to
   architecture *semantically*, but no shipping BIM authoring tool shares it
   *topologically*: Revit, ArchiCAD and IFC all keep each element a separate
   closed solid and carry the sharing as a relation. `model/` had already chosen
   that path and implemented one instance of it correctly (the voiding relation,
   bidirectional, `pub(super)` setters). There is only one such relation.
3. **What is thin is `model/`, not `kernel/`.** `Element` is seven fields with no
   type, no material layer set, no thickness and no placement — an IFC *export*
   schema rather than a BIM *authoring* model, which D6 says is the
   un-retrofittable half.

**One genuinely new finding, and it is the reason `0.3a` exists:**
`PersistentName` has **no resolver**. Nothing in `crate/src` maps a name back to a
live handle; `id.rs`'s own regeneration test builds a `HashMap` by hand. The repo
has a persistent-naming *type* and not a persistent-naming *mechanism*, which is
the difference that matters to every consumer named for it.

**Filed:** `0.3a`, `0.6b`, `0.6c`, `0.6d` in `tasks.tsv` with design notes under
"Wave 2.5"; `2.3` gained a `0.6d` dep because all four rows that own
`model/element.rs` must be ordered. `IDEA-54` (the `NameRole` arity lock-in) went
to the top of the idea queue as `open` — filing and judging in one session is
what `RECUR-IDEAS` exists to prevent, so its status is not mine to set. Graph
lint 0 findings, ideas lint 0 findings, 131 citations resolving.

**2026-08-06** — **`TOOL-8` complete (as `riometer`, alone on the board).**
`./scripts/task.sh lint` now reads `.aurora/ideas.tsv` as well as the graph.
**Acceptance measured, not asserted: zero findings against the real file, and zero
waived** — unlike the graph, this file needed no historical waiver. 51 idea rows,
48 task rows, whole run still ~60 ms. `task_selftest.sh` grew from 130 to **212
checks**; `cargo test` 573 passing, clippy and fmt clean.

**Seven checks, and only one of them is load-bearing.** `idea-fields`, `idea-id`
(duplicate, or an id outside `IDEA-<n>`), `idea-status`, `idea-outcome`
(`open` ⇒ outcome exactly `-`, every other status ⇒ not `-`), `idea-promoted` (the
outcome's first token is a row in `tasks.tsv`), `idea-settled` (the first token is a
`D<n>` in `PLAN.md`'s decision log) — and **`idea-gap`**, which is the only one that
catches the failure `IDEA-24` is actually about. The other six are typo-catchers and
every one of them passes today whether or not it was implemented, which is exactly
why the suite had to be shown failing rather than passing.

**Shown failing, twice, because a pass-only suite proves nothing here** (`TOOL-2`'s
lesson). A copy with the gap loop short-circuited to `if (1) continue` reddens **8**
checks; a copy that never opens the file at all reddens **48**. Both mutations were
run, not reasoned about.

**Two things came out differently from the brief, both worth recording.**

1. **`PLAN.md` had to become a third input**, because the `settled` check needs the
   decision log and nothing else holds it. That is a read, never a write — the same
   move `TOOL-9` makes for cross-references. It also forced the one non-obvious
   structural decision: `PLAN.md` is dispatched **first and always `next`s**, before
   the waiver rule, because it documents the waiver syntax inside a fenced code
   block and would otherwise report its own example as a waiver naming the unknown
   check `<check>`. A lint that fails on the documentation of itself is a good
   reminder that "read one more file" is not free.
2. **The ideas check names are prefixed `idea-*` rather than reusing `fields`/`id`.**
   A waiver keys on the check name plus its args, and `fields` keys on a line
   number — line 40 exists in both files, so the unprefixed form would let one
   waiver silence a finding in a file it was never written about. Cheap to get right
   once; invisible if got wrong.

**`TOOL-7`'s waiver syntax was reused unchanged and it fit** — the D12 note naming
"any later `ideas.tsv` field check" as its intended second consumer was correct.
Adding seven names to `known[]` bought the mandatory reason, the unknown-check
guard and the stale-waiver report for free, and all three are asserted against
`idea-gap` in the selftest so the reuse is measured rather than claimed. One thing
did need widening: a stale-waiver finding now names **which file** the waiver is in,
which was unambiguous while only one file could carry one.

**Two instructions parked in rejected `ideas.tsv` rows were discharged in passing**,
which is the `IDEA-30`/`TOOL-9` shape working by luck rather than by mechanism.
`IDEA-31` asked for the topmost `open` row to be printed — it is, on the `next up`
line, for one `printf` inside a pass that was happening anyway. `IDEA-7` asked for
`%-9s` to be widened to `%-11s`; `TOOL-7` had already done it, so there was nothing
to do, which is only knowable by looking. Neither was surfaced by any tool. That is
the argument for `TOOL-9`, restated with two more data points.

**What the queue report deliberately does NOT do** (D18, amended into this row's
section mid-flight): it does not discharge the reporting duty. It prints the `open`
count, the 15-row nudge, the top `open` row and every `decide` row *with its
question word-wrapped in full* — but to an agent's terminal, and D18 is about what
reaches the user. The `decide` half is **not** gated on the 15-row threshold; the
two are independent and the selftest pins that both ways.

**Boundaries held:** `.aurora/ideas.tsv` is read-only here (`RECUR-IDEAS` owns it,
and a lint that repairs its own input destroys the evidence `idea-gap` exists to
surface), no lock and no `idea add` subcommand, no CI leg (`ci.yml` is `TOOL-6`'s
file), and `ideas.tsv` was neither reordered nor reformatted — file order is the
priority signal (D13).

**Not verified locally: `shellcheck`.** It is not installed on this machine and D22
forbids fetching it from npm, so CI's `scripts` job is the gate for this change.
The `awk` was written for portability rather than for the awk in front of it —
`match`/`substr` instead of `split()` on a single-character `"|"`, whose literal-vs-
regex treatment differs between awks — because CI runs mawk and this machine runs
BSD awk, and a portability difference in a lint is a check that quietly stops
checking. Bash 3.2 was verified directly (`/bin/bash`, 3.2.57), not assumed.

**2026-08-06** — **`TOOL-14`: `PLAN.md` citations migrated to symbols (D24), as
`keogram`, and this is a SECOND task in one session at the user's explicit
instruction** ("Do (ii) … Depth is fine because the longer we wait the worse the
outcome"). Recorded as a deliberate exception, as the earlier `keogram` and
`airglow` double sessions were, rather than left looking like a violation of
one-task-per-session. The board was **idle** — zero live claims — which is the
condition a whole-file `PLAN.md` sweep needs, and it was checked before the first
edit rather than assumed. **125 line-number citations in live sections became 0**
— 111 of them anchored, 14 reduced to a bare file path — for **115 anchored
citations now gated in CI** (the extra four are D24's and this row's own). The 119
refs in the four historical sections were left alone. `cargo test` 573 passing and
`task.sh lint` unchanged.

**The user's premise was right and the row's own number proved it.** `IDEA-26`
claimed 82 `file:line` citations; there were **224**. A row about citation rot had
itself rotted by 2.7x, which is the strongest possible argument for its own fix,
and it is why the answer was measured rather than argued: 219 of 224 resolved
uniquely, **all 219 were in bounds**, so option (b) would have produced five
findings and none of the observed drift.

**GUID anchors were the user's counter-proposal and were priced, not dismissed.**
The decisive number is ownership: **87 of the 113 live-zone citations sit in files
owned by 18 rows that are not done**, so a marker-in-the-file scheme would have
had `TOOL-14` declaring 23 files belonging to `0.1a`, `0.2a`, `0.4c`, `0.5c`,
`0.6a`, `0.7a`, `0.8a`, `1.2`, `2.1`, `2.2`, `2.3`, `4.1`, `SETUP-3` and
`TOOL-8/9/11/13` — against **zero** foreign files for the symbol form. Two further
objections survive even if ownership were free: a GUID *survives* the refactor that
invalidates the claim it supports (in-bounds rot with a nicer key), and it orphans
silently when the citing prose is deleted. **But the question changed the design
for the better**: it exposed quote-a-phrase anchors as the weak part, and the fix
was to stop anchoring module headers at all and cite the file alone — 14 citations
that would otherwise have been fragile. The GUID form is reserved rather than
blocked, and the reservation is *asserted in the selftest* rather than promised in
a comment.

**What the migration found, which is the case for having done it rather than
scheduled it. Nine live citations pointed at the wrong code entirely:**

| citation | claimed | what was actually there |
| --- | --- | --- |
| `renderer.rs:308-324` | `render(…, camera)` | pipeline construction inside `new` |
| `renderer.rs:340-347` | the per-object uniform write | overlay pipeline creation |
| `renderer.rs:416-417` | the draw loop | a blank line |
| `renderer.rs:311` | `ground_quad`'s live caller | a closing paren |
| `renderer.rs:200` | `include_str!` of `overlay.wgsl` | `mapped_at_creation: false` |
| `task.sh:235` | `cmd_mine`'s terminal conditional | a comment inside `cmd_next()` |
| `task.sh:182` | where the done-marker is written | a comment inside `cmd_status()` |
| `ci.yml:170-176` | why `typecheck` needs `pnpm install` | the shellcheck job |
| `PLAN.md:3579-3583` | `2.2`'s instruction to `RECUR-IDEAS` | the `settled` bullet |

Two of those — the uniform write and the draw loop — are the pair `2.1`'s section
is *about*, the "dense uniform-slot mapping" that is its stated reason for
existing; an agent claiming `2.1` would have been sent to pipeline setup. The last
row sits inside **`TOOL-9`'s** section, whose subject is exactly this failure. Four
more were ambiguous rather than stale (`mod.rs` matches seven files; three meant
`kernel/topo/mod.rs` and resolved to `model/mod.rs`), and the migration
**reproduced that error on its first pass** — caught by reading the diff, which is
why every citation now carries a full repo-relative path. A prose claim fell out
too: `2.1`'s `(i + 1) * object_stride` is `(i + FIRST_OBJECT_SLOT)` since `GATE`,
as the same section says four paragraphs later.

**The checker earned its selftest twice in one session.** The fixtures found a
`pipefail` bug on the first run — `grep` exits 1 on a document with no anchors, so
the script aborted *before* printing findings and every line-number finding
surfaced as a silent `exit 1`, i.e. the gate was reporting failure without saying
why. Then the checker caught **two of my own edits**: D24's
illustration of the reserved id form, which named a plausible `.rs` file that does
not exist (prose illustrating the syntax is indistinguishable from a citation —
examples must use an extension-less placeholder, now written down in the script,
and this sentence is deliberately phrased to avoid the same trap a third time) and
the evidence table above, when it was first drafted inside the
`TOOL-14` design section. That second one is worth keeping: the gate mechanically
enforces a separation this repo already believed in — **durable conventions in
design sections, dated findings in the log** — and it moved the table to where it
belonged. The selftest also lives inside `check_citations.sh` rather than
`task_selftest.sh`, because that file is declared by four other rows and `TOOL-14`
owns only its own script and `ci.yml`.

**2026-08-06** — `RECUR-IDEAS` pass (as `keogram`), at the user's instruction.
**Promoted `IDEA-46` -> `TOOL-13`, rejected two (`IDEA-45` fixed in passing,
`IDEA-51` merged into `IDEA-50`).** `open` 21 -> 18, `decide` unchanged at 4. No
Rust touched; `task.sh lint` clean (47 rows, 3 waived, 0 findings).

**The top row was the pass's own instruction sheet, and it was wrong.** `IDEA-45`
observed that `RECUR-IDEAS`'s **title** in `tasks.tsv` still stated the pre-D13
rule — "promote the top open idea … or reject it with a reason. One idea per
session" — which contradicts D13 (uncapped reject/decide), D14 (cheap outcomes over
the whole list first, promotion last, a row may stay `open`) and D15 (`settled`).
`cmd_claim` calls `cmd_show` (`task.sh:222`), so that sentence is the **first**
thing a pass holder reads, ahead of `PLAN.md`, and a pass that followed it would
revert the mechanism to the one-row drain D13 measured as growing the queue by
construction. Verified live at claim time this session, then fixed in the same
pass: it is one field in the file every promotion already writes, which is
`IDEA-7`/`IDEA-29`'s precedent — the right cost for a stale line is the next edit
of that file, not a row.

**The row's own reason for having no owner is a reason not to give it one.**
`IDEA-45` says "no row declares `tasks.tsv`, so it has no owner". True, and it must
stay that way: every finishing agent appends rows there under the `task-proposal`
duty, so a `files` column naming `.aurora/tasks.tsv` would nominally forbid that
duty — precisely the objection `IDEA-13` raises about `PLAN.md` and the session-log
duty. That is now the **third** row to run into the same unanswered question
(`IDEA-13`, `IDEA-26`, this one), and `TOOL-13`'s own step 4 edits `tasks.tsv`
without declaring it for the same reason. Recorded here because it is starting to
look like the answer matters more than any single row that trips over it.

**`IDEA-46` promoted, and its own example was spent while the defect got worse.**
The row cited `4.0` sitting above `TOOL-7`; both are `done`. So the pass measured
the whole board instead, by reverse transitive closure: within **wave 3**, `3.0`
unblocks 0 and heads `next`, above `0.6a` and `TOOL-8` at 3 each and `TOOL-12` at
1; within **wave 4**, `0.5c` unblocks 0 and sits above `0.8a` at 4. **Eight rows
are misplaced, and all eight are `available`** — which is what makes the check a
pure function of the file, needing no claim state. Full numbers are in the
`TOOL-13` section.

**The open question was answered narrowly rather than turned into a `decide`.**
`IDEA-46` asked whether a mis-ordered row is a finding or advisory output, "since
order is partly human judgement". Both halves resolve from evidence already in the
repo. It is a **finding**, because "advisory" is already false: `cmd_lint` says so
(`task.sh:429`) but `task_selftest.sh:564-568` pins the real board to exit 0 and CI
runs the selftest, so a note nothing can redden would be the only check in that
file which cannot fail — `TOOL-2`'s lesson. And the judgement half is preserved by
checking **only a leaf above a non-leaf in the same wave**: that is the case
`tasks.tsv:16` already states in prose, and it cannot collide with "critical path
first" because a critical-path row is never a leaf. Strict non-increasing counts
were rejected as the alternative after measuring them: wave 1 alone would report
six pairs, all on `done` rows, all of them the deliberate phase-family grouping.

**`IDEA-51` merged into `IDEA-50`: one cause, two symptoms.** The gumball
arrowhead collapsing to a point down-axis and `hit_test` having no depth ordering
both end at "hand the widget a camera", which `4.0` kept out deliberately — one in
`shape()`, one in `hit_test`. Neither is decidable alone, and answering it once
decides both, so keeping two rows would have split one design question across two
places for a later pass to rediscover.

**Two open rows were re-verified and left `open` with corrections that belong
here, not in a column** (an `open` row's outcome must stay `-`, which `TOOL-8` will
check):

- **`IDEA-18`** (the wasm32 command written twice) is live — `task.sh:702-717`,
  `ci.yml:112-113`, no `check:wasm` in `package.json` — but its framing is wrong in
  a way that would mislead whoever promotes it. "Every other CI leg calls a pnpm
  script so it cannot drift from `done`'s gate" is false in the direction that
  matters: `done` calls **no** pnpm script, it runs `cargo test`/`clippy`/`fmt`
  directly (`task.sh:675-700`), so all four legs are hand-copies of
  `package.json:14-15`, not just wasm32. And the remedy the row names — both call
  `pnpm check:wasm` — is refused by **D23**, which scopes `done` to Rust legs
  precisely so a pure-Rust task does not require Node. The workable form is a
  `scripts/check_wasm.sh` both call, in **`TOOL-11`**'s neighbourhood, since
  `TOOL-11` rewrites that same leg (`SKIPPED` -> refuses). Named so `TOOL-9`'s
  cross-reference scan surfaces this paragraph when `TOOL-11` is claimed.
- **`IDEA-40`** (`OverlayLines::wireframe` mixes render space and model space) is
  confirmed at `geometry/mod.rs:272-289` — it transforms render-space `MeshData`
  positions by a model-space `DMat4` — but its stated blocker, "the one file that
  has to change is outside every row's file set", is **no longer true**: `0.8a`
  declares `geometry/mod.rs`. Two things a promoter needs that the row does not
  say: the defect is **latent**, because `RenderOrigin` is `ZERO` today and
  `wireframe` has no production caller at all (`IDEA-20`), and it turns live the
  moment **`0.7a`** lands the origin inside `Globals`. Left `open` rather than
  promoted because fixing it is not `0.8a`'s brief (delete `geometry/extrude.rs`)
  and this pass had spent its one promotion.

**Two more stale claims repaired in passing, both `IDEA-13`'s class.**
`PLAN.md:105` told every agent that `next` "lists in priority order", which is the
property `TOOL-13` exists to make true; and "You are here" claimed every `TOOL-*`
row except `TOOL-7`, `TOOL-8` and `TOOL-9` was done — wrong in both directions,
since `TOOL-7` is done and `TOOL-10`…`TOOL-13` are not. Both now point at
`task.sh`. Third and fourth instances of prose restating board state, on top of the
list `IDEA-13` names.

**2026-08-06** — **`D23` recorded and three rows filed, as `corona`, user-directed
in the same session as `4.0`.** No claim: writing a decision the user has just
made, and filing rows, are both explicitly not task work (`AGENTS.md`, and the
`task-proposal` skill's "adding a row is not starting work"). Recorded as a
deliberate continuation rather than left to look like a second task, the way the
`keogram` and `airglow` entries below record theirs. Nothing was ticked.

**The user asked two questions and the second one reframed the first.** They are
worth keeping together because the answers are linked and both corrected something
I had said.

**`IDEA-17` is now `settled` → `D23`, and the answer is neither option the row
offered.** The row asked "should `done` run CI's extra legs, yes or no". Both
answers are wrong, for reasons already written down in this repo: `ci.yml:24-27`
had already decided against "yes" one layer up — the jobs are split so the Rust
core stays runnable without Node — while "no" leaves the tool that implements
`done` gated by cargo alone, which is the exact class of `TOOL-1` and `TOOL-5`.
The rule is **scope**: Rust legs always, a non-Rust leg only when the finishing
task owns its inputs, and a missing tool **refuses** rather than skipping. For a
pure-Rust task that is bit-identical to today. `TOOL-11` implements it.

**The proposal to add `shellcheck` as a devDependency was measured, not argued —
and it fails.** npm `shellcheck@4.1.0` ships `bin/shellcheck.js` with an
**unpackedSize of 41 159 bytes across 69 files** and depends on `decompress`,
`@felipecrs/decompress-tarxz`, `@xhmikosr/decompress-unzip` and `global-agent`:
the checker is **not in the package**, and the wrapper fetches it at run time from
outside the registry. Pinning it in `pnpm-lock.yaml` pins the 41 KB wrapper and
leaves the executed payload unpinned and outside `minimumReleaseAge` — vacuous in
precisely the way D22's third finding was vacuous, on precisely the package whose
`npx` invocation caused D22. Recorded in `D23` so the idea is not re-proposed on
plausibility; it is a reasonable-looking suggestion and the registry metadata is
the only thing that settles it.

**A separate repository for the Rust core was refused, and the measurements are
the argument.** Rust is **25 441 LOC**, of which only **1 450 (5.7%)** are
wasm-gated; JS/Svelte is **1 266 LOC — 4.7% of the codebase**; and **exactly one
file** imports the WASM package (`src/lib/aurora/bridge.ts`, re-exporting all 16
entry points). The boundary is already enforced three independent ways: target-
gated deps in `crate/Cargo.toml`, `#[cfg(target_arch)]` on the three files, and
that single import site. A split adds no enforcement, and it would cost the thing
this repo is actually good at — `tasks.tsv` file ownership, `task.sh lint`'s
all-pairs overlap check over **64 real overlapping pairs**, `PLAN.md` keyed by id
— while turning today's cross-boundary work (`2.1`, `4.1`, `IDEA-43`, and `0.7`
leaving `addExtrusion` as `&[f32]` because `state.svelte.ts` was not its file)
into two-repo, publish-and-bump changes. The ratio also gets worse, not better:
Phases 1-6 are almost entirely Rust behind thin chrome.

**But the instinct inside the question was right, and it found a live violation I
had claimed did not exist.** I told the user no purity breach had landed. Wrong:
`camera.rs:21` and `:30` carry
`#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]`, in the
one module invariant 1 names by hand, under a doc comment that says "no `wgpu` or
DOM dependency". Nothing detects it — the host build compiles the attribute out
(the GPU stack is not even in the host dependency graph: `cargo tree --edges
normal` matches it zero times), and the wasm32 leg compiles it and accepts it, so
all four legs of `done` pass. `command/session.rs:40` shows the same problem
solved correctly one module over, with the `wasm_bindgen` mirror in `wasm_api.rs`.

So the split was filed at the right granularity, in two rows rather than one:

- **`TOOL-12`** (wave 3, **available now**, one new unowned file) makes invariant 1
  a test. It is the whole detector for the class, needs no dependencies and no
  build rewiring, and does not fix `camera.rs` — that would decide a contested API
  change by stealth.
- **`SETUP-3`** (wave 8, single agent, idle board) is the structural fix: a
  workspace whose kernel manifest cannot name the GPU stack. It is the third
  `SETUP-*` row for the same reason as the first two, and the only row allowed to
  re-open `lib.rs`. Its deps are wide because the cost is file locks, not the
  move: it rewires `package.json`, `ci.yml` and `scripts/task.sh:671`
  (`manifest="$ROOT/crate/Cargo.toml"`, which all four legs use) and takes the
  three gated files four other rows own. Its notes carry the instruction to
  **release it rather than do it** if the only motivation left is enforcing
  invariant 1, since `TOOL-12` will already have done that.

**On "fix architecture early".** Broadly true, and it is why `TOOL-12` is wave 3
rather than parked. But this particular change's cost is dominated by whether five
other rows are mid-flight in `renderer.rs`, not by the refactor, so *earlier* is
not automatically *cheaper* here — which is the honest reason `SETUP-3` sits at
the back of the queue instead of the front.

**2026-08-06** — **`4.0` (gumball) complete, as `corona`.** 552 host unit tests
(up from 521), all four `done` checks green. One file, `crate/src/gumball.rs`, no
new dependencies, nothing outside the claim touched. The widget is **complete and
invisible**: it produces geometry, resolves clicks and returns transforms, but
nothing draws it yet — see `4.1`.

**One screen scale, taken once, at the origin.** Every dimension is a fraction of
one `size_px` knob, converted to metres by `world_per_pixel` at the *gumball
origin*. Converting per handle point instead is the classic bug: the near end of
an axis would take a different scale from the far end and the widget would shear
as it turned toward the viewer. The payoff is that the invariant is **exact
rather than approximate** — because the geometry is proportional to the origin's
depth, changing camera distance scales the whole configuration about the eye,
which is a symmetry of the perspective projection, so the widget's *image* is
identical at 2 m and at 5000 m to float error. That is what
`the_widget_image_is_identical_at_every_camera_distance` asserts (< 1e-6 px), and
it is a stronger statement than "looks the same size". A second test measures the
projected arrow against `size_px` in a square-on view, which is what catches the
scale being used upside down (pixels-per-metre where metres-per-pixel is meant):
that mistake keeps the widget self-consistent and constant, and wrong by four
orders of magnitude.

**The frame is a `CPlane`, not three axis vectors.** `CPlane::new` already
guarantees orthonormal and right-handed, so "align to Object / CPlane / World" is
three ways of producing one type rather than three code paths — `align_to` takes
a frame and keeps the origin, `relocate` takes an origin and keeps the axes. This
is the extension **D16** was decided to protect, and it is now load bearing
rather than hypothetical.

**Hit testing measures the drawn geometry in world units and divides by the pixel
scale.** Following `pick.rs`: the caller converts its click radius, and this
module never sees a camera. Arcs are tested against the same chords they are
drawn as, so what is visible is what is grabbable, and the arc's chord count is
justified by sag in pixels rather than by `Tolerance::linear`.

**Kind priority is `PlanarTranslate > Scale > Translate > Rotate`, and `Rotate`
being last is the load-bearing part.** Two overlaps are unavoidable and both are
tested:

- The arrow shaft runs *through* its own scale marker, so `Scale` must outrank
  `Translate` or the scale handle can never be grabbed.
- An arc seen edge-on projects onto an axis line — in a top view the arcs about X
  and Y collapse onto the drawn Y and X arrows. Ranking rotation above
  translation would make the arrows unusable in exactly the plan and elevation
  views this application exists for. Flipping those two priorities was
  mutation-checked and fails `an_edge_on_arc_does_not_steal_its_axis_arrow`.

**The proportions are a design, and their separation is a test.** Eleven pixel
figures behind one knob, with a test that samples every handle's geometry and
asserts no two are within the pick radius — two documented exceptions, the three
shafts meeting at the origin and the scale marker on its own shaft. Mutation
checked: widening the planar quad from `0.28` to `0.34` of the size puts its
corner 7 px from the arc and fails three tests. Retuning any constant there is
therefore checked rather than eyeballed, which is the only reason the numbers can
be trusted at all — they were picked by hand.

**Delta and transform are separate values, and that is where numeric entry
plugs in.** `Drag::delta_from_ray` measures, `Drag::transform` converts, and
typing `3.5` mid-drag builds the same `DragDelta` the pointer produces, so there
will be no second code path to keep in agreement. The rotation delta is a
**`command::parser::Angle`**, not a bare `f64` — the units argument under D12,
and the numeric-entry path is literally the parser's, so a second angle newtype
would be two types that must agree about radians. That does mean `gumball`
depends on `command::parser` for a *unit*, which is the wrong home for one; filed
as an idea rather than moved, since `parser.rs` is not my file.

**Rotation accumulates, and `Drag` is deliberately not `Copy`.** The pointer only
ever reports an angle modulo a full turn, so a drag that returns `atan2`
directly snaps back at the half turn — the second most common gumball bug. The
total is accumulated from wrapped steps, which makes `delta_from_ray` take
`&mut self`; a `Copy` `Drag` would then let `let mut d = drag;` fork that
accumulator silently. A test winds three full turns and asserts monotonicity.

**Scale clamps at `1e-4` instead of refusing.** Dragging a scale handle back
through the origin asks for a zero or negative factor: zero collapses the object
into a plane, negative mirrors it, and neither is undone by continuing the drag,
because both have destroyed the length the factor is measured from. Clamping
keeps `transform` total and every returned transform invertible, which is
asserted for all twelve handles across a sweep of deltas. Rhino refuses to flip a
scale handle for the same reason.

**Everything else degenerate is refused, not substituted** — a ray along the axis
it is meant to slide, a ray edge-on to the plane it is meant to turn in, a plane
met behind the pointer (which under perspective would mirror the drag), a grab on
the frame origin where there is no length or angle to measure against. This is
the convention `0.7` established for `Option`, and every refusal has a test. A
caller should hold the last good delta rather than read `None` as zero, which
would snap the object back to its start; that is on the doc comment.

**`ray_segment_distance` is exact, not sampled.** The closest pair between a ray
and a skew segment is interior to both, so the endpoint-only shortcut is wrong —
and wrong in the direction that makes a handle silently unpickable. It solves the
convex quadratic and falls back to the three boundary edges, checked against a
20 000-sample sweep including the parallel, collapsed and entirely-behind cases.

**Not built, deliberately:** no drawing (`4.1`), no Alt-drag copy (a caller
policy — apply the transform to a copy), no numeric-entry UI, no free-move centre
handle (not on the roadmap, so D12 does not license it, and it would collide with
the three shafts at the origin), and no depth ordering in `hit_test` — in a view
where two frame axes project onto one screen line a near miss on a
high-priority handle can beat a dead hit on a low-priority one. Both known
limitations are on the `hit_test` doc comment rather than left for a reader to
discover.

**`pick::Aabb`'s second consumer has appeared**, which `2.0`'s entry predicted
would be the trigger to move it out of `pick.rs`. `at_bounds_centre` takes one.
Filed as an idea, not acted on: `pick.rs` is not my file.

**2026-08-06** — **Supply-chain hardening repaired and made verifiable (D22), as
`airglow`, user-directed at highest priority after `TOOL-7`.** No claim: `AGENTS.md`
and the `task-coordination` skill both classify CI and docs as non-graph work, and
the board had no live claim. Non-graph work, so nothing was ticked.

**The repo had a security setting that was doing nothing.** `.npmrc` carried
`enable-pre-post-scripts=false`. pnpm 11 does not read that key from `.npmrc` —
`pnpm config get` returned `undefined` and a probe package's `prefoo`/`postfoo`
both ran — while npm *did* see it and warned "Unknown project config … will stop
working in the next major version of npm". So it protected nothing **and** was on
course to break `npm` and `npx` outright. It now lives in `pnpm-workspace.yaml` as
`enablePrePostScripts: false`, verified behaviourally inside this repo: the probe
runs `foo` only.

**Everything was re-verified under the pinned pnpm 11.9.0, not the system 11.20.0**
— and that distinction was not academic. The first round of sandbox tests ran
outside the repo, where corepack does not activate the `packageManager` pin, so
they measured a different program. The bug reproduces identically under 11.9.0;
recording the trap because every conclusion here is version-specific, and
`check_supply_chain.sh` now asserts the running pnpm matches the pin for that
reason.

**Two silent-failure modes make reading the config worthless as evidence.** npm
calls a pnpm key in `.npmrc` "unknown" and carries on; pnpm ignores an unrecognised
*or* kebab-case key in `pnpm-workspace.yaml` with **no warning at all**. Both fail
OPEN. Hence `scripts/check_supply_chain.sh` (`pnpm verify:supply-chain`), 8 checks,
which asks pnpm rather than grepping — `pnpm config get` being the right oracle
precisely because it is what said `undefined` for the broken arrangement. Every
check is mutation-tested against a sandbox on the pinned pnpm: 8 mutations, 8 red,
control clean.

**One of my own checks was vacuous and the mutation test caught it.** Deleting
`minimumReleaseAge` from `pnpm-workspace.yaml` left the check passing, because
**4320 is pnpm 11's built-in default** — it resolves in an empty directory with no
config. Asking the tool answers "is it in force" but not "is it ours", and relying
on a default means a pnpm upgrade could shorten the quarantine with no diff in this
repo. It is now asserted twice: resolved value ≥ floor, **and** declared explicitly
in the file. The floor is 3 days (4320 minutes) per the user; the comment that used
to offer "use 1440 for 1 day" is gone, since that is the opposite of a floor.

**The `npx` hole, which I created.** I ran `npx --yes shellcheck@latest` to lint my
own work earlier in this session. `minimumReleaseAge`, `onlyBuiltDependencies` and
`pnpm-lock.yaml` are all **pnpm** guards; `npx` and `npm` read none of them. That
one command installed `shellcheck@4.1.0` with zero quarantine plus five transitive
dependencies, and the binary is not in the package — a script fetches and
decompresses a 70 MB tarball at runtime. Its manifest also carries a `prepare`
script (`npx ts-patch install`, `npx husky install`), and `prepare` is a standard
lifecycle hook that `enablePrePostScripts` does **not** govern. The 70 MB cache
entry has been deleted; the user's two pre-existing `_npx` entries were left alone.
Rule and evidence are in `AGENTS.md` under D22. Consequence for future sessions:
**shellcheck is not available locally and that is the correct state** — CI's
`scripts` job is the gate, so `scripts/check_supply_chain.sh` has been syntax- and
mutation-checked but never shellchecked, and CI is what will say.

**An experiment that proved nothing, recorded so nobody repeats it.** `ignore-scripts=true`
in `.npmrc` was considered to harden npm without touching pnpm. It was tested with a
local `file:` dependency carrying a `postinstall`, and the **control invalidated the
result**: pnpm refused to build that fixture even when explicitly allowlisted, so
the apparent "ignore-scripts suppresses an allowlisted build" finding was an
artifact. Settling it properly needs a real registry package with a build script,
i.e. the exact thing under quarantine. The setting was therefore **not** added —
absence of evidence, not evidence it is safe. Two npm-side probes are confounded the
same way (npm links `file:` deps rather than building them) and should not be cited.

**Also verified in passing:** pnpm blocks unapproved dependency build scripts by
default and fails loudly (`ERR_PNPM_IGNORED_BUILDS`), so `onlyBuiltDependencies:
[esbuild]` is a narrowing of an already-closed default rather than the thing
holding the door shut. CI gains a `supply-chain` job that runs **before** anything
installs, and `web` — the only job that runs `pnpm install` — now declares
`needs: supply-chain`. The workflow YAML was validated with the system Ruby, since
per D22 there is no fetching a YAML parser to check it.

**2026-08-06** — `TOOL-7` complete (as `airglow`, alone on the board).
`./scripts/task.sh lint` checks the task graph, and `claim` now warns when a
**live** claim owns a file you are about to edit. Selftest 118 -> 152 checks. No
Rust touched, no CI leg (deliberately — `ci.yml` is `TOOL-6`'s file, and the
enforcement point is the command agents already type).

**The acceptance measurement came out at three findings, not the one the brief
predicted — and the two extra ones are the bug the task exists to fix.** The
brief said "reports exactly one finding, `TOOL-1 + TOOL-3`, and nothing else …
any second finding is either a bug in the lint or a genuine defect that must be
reported". It is the latter, twice: `TOOL-1` carries `deps` of `-` and is
unordered against **`TOOL-4` and `TOOL-5` as well**, both of which own
`scripts/task.sh` through the `TOOL-3 -> TOOL-4 -> TOOL-5` chain that `TOOL-1`
predates. The hand-audit that wrote the prediction found one of the three pairs —
which is precisely the adjacent-pairs blindness the lint was promoted to end,
reproduced inside its own acceptance criterion. All three are waived explicitly in
`.aurora/tasks.tsv`, one line each with a reason, because a retroactive dep edge to
a done task would falsify the history the graph records.

**What the all-pairs measurement actually is: 64 overlapping pairs, 61 ordered
transitively, 3 not.** Seven of the 64 are directory containment, invisible to the
exact-string snippet in the `task-proposal` skill. That snippet reported 18 pairs
(it walked adjacent lines of a sort, so for a file owned by *n* rows it saw *n-1*
of the *n(n-1)/2*), and left the dep path to a reader. Both numbers are worth
keeping: 18-of-64 is how much the hand check could see, and 61 is how many
"they are ordered, I checked" claims are now machine-established.

**The selftest found a real bug in the waiver key, which is the reason for the
non-vacuity rule.** `# lint-waive: overlap B A` did not match the finding for the
pair `A + B`: `split()` on a string with leading whitespace yields an empty first
token, so the arg list was three tokens long, the "sort the two ids" branch never
fired, and the waiver silently matched nothing — it would only have worked in the
order the lint happened to print. A waiver whose effect depends on argument order
is worse than no waiver. Fixed by compacting before sorting (`fkey_of`), and the
fixture writes the pair reversed on purpose so it stays fixed.

**Four mutants, each confirmed red, since a lint that cannot fail is the failure
mode here:** closure loop disabled -> 7 red (transitive ordering, cycles, and the
real board); containment clauses deleted -> 3 red; `claim`'s conflict lookup
stubbed to empty -> 3 red; waiver application disabled -> 7 red. The claim-warning
checks capture **stderr separately** because `claim` ends by calling `show`, whose
stdout already prints `files: crate/src/lib.rs` — a merged capture passed the
"names the shared file" assertion with the warning removed entirely, so that
check was vacuous until it was scoped. `shellcheck` 0.11.0 clean on `scripts/*.sh`.

**One seam left, filed as `TOOL-10`:** the `task-proposal` skill still documents
the two by-hand `awk` one-liners, including the adjacent-pairs one now measured as
18-of-64. `.opencode/skill/` is nobody's file in `tasks.tsv` and was not mine to
edit.

**`IDEA-7` discharged in passing, as its rejection instructed.** Ids now pad to
`%-11s` in all six printf sites, so `RECUR-IDEAS` stops breaking every column to
its right. The rejection reads "TOOL-7 and TOOL-8 both edit this file and can
widen `%-9s` to `%-11s` in passing, which is the right cost for a column width" —
an instruction addressed to this task, parked in a `rejected` ideas row that
nothing surfaces, which is `IDEA-30`'s shape and the case for `TOOL-9`. It also
cost a selftest assertion: one check hard-coded the exact column padding of a
`status` line, so it went red for a reason unrelated to what it tested. It is a
regex now, via a new `expect_out_re` helper — the suite's own header says not to
assert on wording, and padding is wording.

**2026-08-06** — `RECUR-IDEAS` pass (as `australis`), the first under D18, and it
drained the `decide` list rather than the `open` one: **three answered, none
promoted, none rejected.** `decide` 8 -> 5, `settled` 2 -> 5, `open` unchanged at
14. `D19` (`IDEA-11`), `D20` (`IDEA-25`), `D21` (`IDEA-35`). No Rust touched.

**The user's answer was a criterion, not seven answers, and the honest scope was
three rows.** Given the D18 re-report, the user answered "whatever is most
future-proof and gives good performance" for every `decide` row except `IDEA-6`.
Read literally that settles nothing new — "most future-proof" **is** D12, which is
already invariant 8 — so the pass reported back which rows the criterion actually
reaches, and the user took the narrow scope. Four rows stay `decide` because they
are not design forks and D12 is silent on them: `IDEA-13` (ownership of a file
every agent must write), `IDEA-17` (a process cost trade where "performance"
argues the *other* way, since it pulls node and a built `pkg/` into every
pure-Rust `done`), `IDEA-22` (a genuine fork where future-proofing and performance
point in opposite directions — D12 cannot break that tie until the extension is
named), and `IDEA-26` (tooling scope). Recording a blanket answer against all
seven would have left the interpretation to be invented silently by whoever
touched the code first, which is the outcome `decide` exists to prevent.

**All three answers came out different from the shape their question implied** —
three passes running now, after `D16` and `D17`, which is the case for step 3's
"verify the premises against the code" being mandatory rather than diligent:

- `IDEA-11`'s condition had already resolved itself. It turns on "whether anything
  needs openings BEFORE `0.4b` lands", and `0.4b` is **done**, so there was no
  trade left to weigh — only an f32 signature in a file `0.8a` is available to
  delete.
- `IDEA-25`'s future-proof answer is **(b), not (a)**. D12 explicitly bounds
  against building the extension early, so the *more* future-proof reading is the
  one that adds no `Layer` — the opposite of how the question reads. What it costs
  is an obligation on `2.3`'s implementer, recorded in D20.
- `IDEA-35`'s option (b) is not a trade-off at all. `extrude` cannot hand back an
  unassembled shell, cannot build a void (`ops/extrude.rs:494`), and refuses
  invalid topology — and four of the six fixture call sites need exactly those
  things. The two "duplicate" prism builders are not duplicates.

**The `open` queue was deliberately not walked, and the next pass loses nothing.**
This session's scope was the three transcriptions, so all 14 `open` rows carry
over untriaged in unchanged file order; the next pass starts where this one would
have, at `IDEA-18`. Stated explicitly because a pass that reports no rejections
otherwise reads as a pass that found nothing to reject.

**One stale citation repaired in passing.** D18's own example list (`:216`) named
`IDEA-25` before `2.3` and `IDEA-35` before `0.4c` as the live urgent
recommendations — and this pass answered both, on the same day D18 was written.
That is `IDEA-13`/`IDEA-26`'s rot pattern reaching the newest entry in the file,
and it is left as evidence for whichever of those two is eventually answered.

**2026-08-06** — **second task of the `airglow` session, at the user's explicit
instruction to override the one-task-per-session limit** ("We need to get this
fixed now since it's been surfacing many times"). Recorded as a deliberate
exception, as the `keogram` double pass was, rather than left to look like a
violation. No Rust touched; the nine edits are `AGENTS.md` (three), `PLAN.md`
(four), and both session skills. **`D18` records the rule.**

**The ninth edit fixed a contradiction the other eight created, and it is the
same failure shape as the one being repaired.** `AGENTS.md`'s sign-off list said
do not sign off when "you are asking a question or offering options" — and D18 now
puts questions in *every* report, so read literally the new rule retired the
sign-off entirely. Caught while writing this session's own closing message, which
is the only reason it was caught at all: a rule about final messages is only
exercised by writing one. "The sign-off" now states that a standing D18 re-report
is not "asking a question" for that purpose, and gives the test — whether *your*
work is waiting on an answer, not whether the message contains one.

**The question was "why don't I get the `decide` questions often?" and the answer
was three separate failures, not one.** Worth writing down because each is a
different shape and only one of them looks like a bug.

1. **The duty was reachable only through a skill that the agent who needed it
   most would skip.** It lived at `idea-capture/SKILL.md:118`, and that skill's
   *description* — the text an agent uses to decide whether to load it — scopes it
   to appending rows to `ideas.tsv`. So an agent with nothing to file had no reason
   to open the page carrying "if any row is `decide`, name those too", and that is
   precisely the agent whose report is shortest. `AGENTS.md:31`, the only
   unconditionally-read statement, named the `open` count at 15+ and never
   mentioned `decide` at all; `task-coordination`, loaded unconditionally at
   session *start*, mentioned neither `ideas.tsv` nor `decide` nor `RECUR-IDEAS`.
2. **The pass procedure contradicted itself in the same document.** Step 5 said
   report "what *became* `decide`"; the bullet thirty lines above said "re-reports
   **all** `decide` rows". A pass that created no new row owed nothing under the
   step it was actually following.
3. **When rows were reported, they were reported as bare ids.** `PLAN.md:779`
   lists five of six that way. An id is not answerable without opening a TSV,
   which inverts D13's own stated purpose ("with the questions, so the user can
   answer them in the reply").

**The measurement that made it a rule change rather than a reminder.** Ten rows
have entered `decide`; **two** have left, both in the single session where the
user had the questions in front of them (`D16`, `D17`). The count went
7 -> 5 -> 6 -> **8** while `open` was drained four times over the same period. So
the triage machinery works and the *reporting* channel is what leaks.

**Fixed by consolidation, not by adding a reminder.** The duty now lives in one
place — `AGENTS.md`, "Report the queue, every session, whatever the task was" —
inside "Ending a session", the section every agent reads on the way out regardless
of what it did. Every other statement became a **pointer**: `AGENTS.md:31`, the
`idea-capture` page, and `RECUR-IDEAS` step 5 all now cite it rather than restate
it. That is deliberate and it is the `0.1a` lesson applied to prose: three copies
of one rule is three chances to diverge, and this rule had already diverged twice
(failure 2 above) before anyone noticed. `task-coordination` gained the one thing
it was missing — that a second queue exists and the closing message owes it a
report — stated at the start, where an agent can plan for it.

**Two decisions inside D18 the user made explicitly, both of which I would have
got wrong alone.**

- **The recommendation is advisory, not mandatory.** A pass names one question
  only when an *available* row will make the answer expensive if it lands first
  (the two examples current when D18 was written, `IDEA-25` before `2.3` and
  `IDEA-35` before `0.4c`, were both answered in the 2026-08-06 pass — D20 and
  D21 — which is the mechanism working, not the examples going stale). Forcing a
  ranking of eight every session manufactures urgency and trains the reader to
  skip the list.
- **All `decide` rows get their question in the report, as a one-line table.** The
  outcome column is not one line — `IDEA-26`'s is a paragraph with three lettered
  options — so verbatim rendering runs to ~60 lines and defeats itself. One line
  each, options named but not spelled out; the recommended one gets its options in
  full underneath.

**What was deliberately not done.** `TOOL-7 -> TOOL-8` is the mechanical backstop
and stays on the board. `TOOL-8` already commits to printing the `open` count and
every `decide` row, but it prints to an *agent's terminal*, and the defect is about
what reaches the user — so it cannot be the home for this duty, only a measurement
of it. `TOOL-8`'s section was amended in place to say so, with two constraints for
its implementer: print each question rather than its id, and do not gate the
`decide` output on the 15-row `open` threshold, since D18 makes that half
unconditional.

**One thing this does not fix, and it is the honest limit of a prose rule.**
Nothing mechanically verifies that a final message contained the table. `TOOL-8`
makes it checkable by an agent that runs `lint`; it does not make it enforced. The
failure mode remains an agent that forgets, and the only defence is that the rule
now sits in the section that agent is already reading in order to write its
sign-off.

**2026-08-06** — `RECUR-IDEAS` pass (as `airglow`), at the user's instruction.
Promoted `IDEA-30` to **`TOOL-9`** (notes in its section), rejected `IDEA-8`,
`IDEA-34` and `IDEA-33` — the last as a **merge** into the row being promoted.
Queue: **14 `open`, 8 `decide`, 2 `settled`, 9 `promoted`, 11 `rejected`** — 44
rows, ids contiguous 1…44, so `IDEA-24`'s race has still never fired in 44
filings. The `open` count went **18 -> 14**, the first pass to leave it below
`AGENTS.md`'s report-at-15 threshold, and it did so **without filing a row of its
own** — the first pass in three not to, which breaks the run `keogram` (`IDEA-37`)
and `streamer` (`IDEA-41`) started. Not a virtue: the difference is that this
pass's promotion was a *process* row, so verifying it meant reading `task.sh` and
`PLAN.md` rather than unfamiliar Rust, and the intake those two passes recorded is
a property of reading kernel code closely.

**The same defect as last pass, caught the same way, which settles the argument
for `TOOL-8`.** Two rows had their outcome column filled while their **status
stayed `open`** (`IDEA-33`, `IDEA-34`), so both rejections were recorded and both
rows were left in the queue for the next pass to re-judge. Found only by tallying
statuses against the previous entry's numbers and seeing `rejected` sit at 9 when
two more had just been written. `streamer` recorded the identical failure on
`IDEA-37` yesterday and called it "the first observed instance of the failure that
check was specified for". It is now the **second in two passes**, in a different
direction (there a promotion, here two rejections), which is the pattern that
distinguishes a slip from a missing check: the edit that changes the outcome and
the edit that changes the status are physically separate, so doing one and not the
other is the default outcome of hand-editing a TSV. `TOOL-8`'s outcome-vs-status
check is the fix and it is `blocked` on `TOOL-7`, which is `available` now.

**Why `IDEA-30` and not the two rows above it.** `IDEA-8` sat at the top of the
queue for four passes under an instruction in the `2.2` section to judge it
"against what `2.2` actually lands". This pass rejected it instead, on the ground
that **no branch of that instruction produces a row**: `scene.rs` belongs to `2.1`
and then `2.2`, so no separate row can declare the file, and whether a per-object
world AABB gets built is `2.2`'s implementation call inside `2.2`'s own files. If
`2.2` lands without a broad phase, its finishing agent files a row with a measured
cost — better evidence than the row. The content is not lost: `PLAN.md:3579-3583`
already names it "this task's broad phase" and cites the 8-corner widening at
`scene.rs:106-120`, which was **re-verified exact this pass** (the loop is
precisely those lines, and `Aabb::from_points` already exists at `pick.rs:194`).
That is one citation checked and found *not* rotted, which is worth recording
against `IDEA-26`: the observed rot rate is not 100%.

`IDEA-34` was rejected because the board overtook it — `0.8a`, filed by `GATE`,
declares exactly the three `geometry/` files plus `crate/tests/gate.rs` the row
says nobody owns, and the `wasm_api.rs:213` caller it names is gone. Filed before
`0.8a` existed, and `0.8a`'s evidence paragraph reached the same conclusion
independently, which is the queue working rather than a duplicate.

**The promotion got wider than the row, and the reason is one line of `task.sh`.**
`cmd_claim` already calls `cmd_show` (`task.sh:222`), so anything `show` prints
lands at the moment an agent takes a task and has read nothing else. That turns
`IDEA-30` from "`PLAN.md` is hard to search" into a one-function change at the
only moment it matters, and it is what made a **merge** the right outcome for
`IDEA-33`: that row's complaint is literally "nothing sums that backlog", and five
`open` rows name `2.1` (`IDEA-19`, `-20`, `-27`, `-32`, `-33` itself), so an
`ideas.tsv` scan in `show` *is* the sum. Half of `IDEA-33`'s premise was spent by
events and the other half got worse — `GATE` is done and absorbed none of the
four, `wasm_api.rs` still contains no `overlay` mention at all, so the whole
integration queue fell to `2.1`, which is `available` right now with no signal
attached to it.

**Scoped by measurement, not by taste.** The cross-mention volume was counted
before the output shape was chosen: `2.1` is named **32** times in `PLAN.md`,
`1.2` 19, `TOOL-7` 16, `0.4c` 11. Thirty-two lines is a wall nobody reads, so the
row specifies grouping by section heading. And the one way it can fail quietly is
named in the section: ids are **not prefix-free** (`0.4` prefixes `0.4b/c/d`,
`TOOL-1` prefixes `TOOL-12`) and `.` is a regex metacharacter, so the match must
be a delimited literal with a selftest proving `0.4` does not report `0.4c`'s
mentions.

**`TOOL-9` clears the ownership objection that blocks `IDEA-13` and `IDEA-26`, and
does not resolve them.** Both of those want `PLAN.md` *edited*, and no row can put
`PLAN.md` in `files` without nominally forbidding the session-log duty every agent
has — the reason both are `decide`. `TOOL-9` edits `scripts/` and only reads
`PLAN.md`, which is the move `TOOL-8` made for `ideas.tsv`. Its section explicitly
refuses to check whether citations point at the right lines: that is `IDEA-26`, and
it still needs the user's answer.

**One correction to this document, made in place.** "You are here" said Phase 0
was done including "every `TOOL-*` row except `TOOL-7`", which `TOOL-8` already
falsified before this pass and `TOOL-9` falsifies again. Now names all three.
Third consecutive pass to repair a stale claim in that section — the pattern
`IDEA-13` is about, and the strongest live argument for whatever answers it.

**2026-08-06** — **`GATE` complete (as `steve`): Phase 0 is finished.** The
`seedExampleScene` shapes are B-rep solids now — `Profile` -> `extrude` ->
`validate_solid` -> `TessCache` -> vertex buffer — and the render offset is
applied on both sides of the f32 boundary. 7 new tests in `crate/tests/gate.rs`
(535 in the suite), 7 deliberate mutations, **six caught and one survived**, which
is the most useful thing in this entry. Nine things the next agent should not
re-derive.

**All three seed shapes went through, not only the L-plan.** The brief names the
L-plan mass; `addBox` and `addPrism` were converted too, because leaving them on
`geometry::extrude` would have left *two* mesh conventions in one frame — a
tessellated mesh carries absolute coordinates minus the offset, an f32 primitive
mesh carries local coordinates and needs the offset in its placement — and the
whole defect class this gate exists to catch is two conventions disagreeing by a
constant. The box's footprint is built centred on `(x, y)` where the f32 builder
centred it on the local origin and translated, and the prism is still an N-gon of
straight edges, so both occupy exactly the space they did. `crate/tests/gate.rs`
measures that against the old builders on volume, bounds and triangle count
(12 / 20 / 60 triangles, unchanged).

**The material colour moved from the vertices to the object, and that is required,
not tidy.** `tess.rs` emits white vertices because `mesh.wgsl` computes
`in.color * object.color.rgb`. So `DEFAULT_COLOR` is now an `ObjectData` colour
with alpha 1.0. Had it stayed a vertex colour the seed scene would have rendered
white — the one *visible* change this task could have shipped, and it is invisible
in a diff.

**Render space is the only space the renderer sees, and the placement half is
vacuous today.** `Renderer::render(scene, camera, origin)` folds the offset three
ways: `view_proj = camera.view_projection(aspect) * translate(+offset)` (render ->
model, post-multiplied, composed in f64 and narrowed once), `camera_pos =
origin.to_render(camera.eye())` because both shaders subtract it from an
interpolated position, and the ground quad's placement becomes
`translate(-offset)` since it is the one *model-local* mesh in the frame. Every
scene object is a solid whose mesh already carries the offset, so its placement is
the identity and there is nothing to subtract — the brief's "every `ObjectData`
placement" has no live case yet. The ground quad is the worked example for
whoever adds the first placed instance (`Element::placement`, `2.1`).

**A disagreement between the two halves does not shift the picture slightly — it
empties the viewport.** Measured: render-space vertices under a model-space camera
put the test corner at NDC ~(30.6, 5.7), thirty screens right. The `0.5b` notes
say "the whole model shifts by a constant... every screenshot looks perfect",
which is true only when the two origins are *close*; when one of them is zero the
model is simply gone. Both statements now have a test.

**The camera half of the offset is a consistency requirement, not a precision fix
— at the documented model bound.** This was the session's surprise. Folding the
offset into `view_proj` improves f32 accuracy at 1.2e4 m by only ~8x (1.5e-6 vs
1.2e-5 NDC, both under a hundredth of a pixel at 2000 px). The first draft
asserted a 100x improvement on the strength of "the shader cancels two ~1e4 terms"
and **failed**. The cancellation is real but the terms are ~2.4e4, not ~1e8, and
`view_proj` is composed in f64 before narrowing. The precision argument belongs to
the *vertex* half, where f32 storage quantises 1e4 m to ~1 mm — `0.5b` measures
that one. The test now asserts what is true and records the numbers.

**The seed scene derives `RenderOrigin::ZERO`, which is what makes "no visible
difference" exact rather than approximate.** Its bounds are
`(-9.5, -5.4, 0)..(12, 11, 6.5)`, centre `(1.25, 2.8, 3.25)`, snapped to a 1024 m
grid -> zero. So on first load render space *is* model space and every f32 value
reaching the GPU is the value it was before this task. **The mutation that
survived measured the headroom:** moving the seed box from x = -7 to x = -700 did
*not* move the origin (the centre only reaches -345 m), and -7000 did. The scene
can travel ~509 m in any direction before the origin leaves zero — the coarse snap
`0.5b` chose for cache stability buys that, and it is why no ordinary drawing
session will exercise the rebuild path below.

**`Scene::bounds` is in render space, and the camera is not.** `zoomToFit` widens
through `origin.to_model` before `fit_bounds`. Skipping that line aims the camera
one offset away from the model, which from inside the viewport is
indistinguishable from an empty scene. This is the second trap of the same shape
as the first, and neither is visible at the call site — both are why the gate is
the row that owns this.

**When the origin moves, the GPU is stale, not just the cache.**
`TessCache::set_origin` returns whether it dropped meshes; `App::sync_scene` acts
on that by clearing `scene.objects` **and `scene.meshes`** and rebuilding from
`App::solids` in order, which is what keeps the object ids handed to JavaScript
stable across a rebuild. `scene.meshes.clear()` matters: appending instead would
leak a vertex and an index buffer per rebuild. Both fields are `pub`, so no
`scene.rs` edit was needed — `2.1` should give `Scene` a real replace/remove API
when it takes the file.

**`clearObjects` replaces the `Topology` *and* the `TessCache` together.** A fresh
`Topology` reissues `SolidId(0, 0)`, and a cache fed from two topologies serves
the first one's mesh for the second one's solid — the defect `0.5b` found with a
test rather than by reading. Keeping the two in one statement is the only reason
that cannot happen here.

**What `GATE` could not do, in its own files:** `geometry/extrude.rs` is still
alive. D9's deletion gate is fully ticked and `wasm_api.rs` no longer calls it,
but `geometry/primitives.rs` does (`box_solid`, `prism`, `plane`), and neither
`primitives.rs` nor `geometry/mod.rs` is a `GATE` file. Filed as a row rather than
reached into. Likewise the grid: `grid.wgsl` derives its lines and its red/green
axis highlight from the position it is handed, which is now render-space, so a
non-zero origin slips the 10 m major lines by 0.4 m and draws the "world axes" at
the render origin. Fixing it needs the offset in `Globals` (`uniforms.rs`) and an
add-back in the shader. Two Globals slots via a dynamic offset — one model-space
for the grid, one render-space for the meshes — was considered and rejected here:
two matrices for coplanar geometry is the depth-fighting class `0.8` already paid
for once.

**2026-08-06** — `RECUR-IDEAS` pass (as `streamer`), at the user's instruction.
Promoted `IDEA-37` to **`0.2a`** (notes in its section), rejected `IDEA-29` and
`IDEA-31`, moved `IDEA-35` to `decide`, and filed one of its own (`IDEA-41`).
Queue: **15 `open`, 8 `decide`, 2 `settled`, 8 `promoted`, 8 `rejected`** — 41
rows, ids contiguous, so `IDEA-24`'s race has still never fired in 41 filings.
The `open` count went 18 -> 14 on triage and back to **15**, so `AGENTS.md`'s
report-at-15 threshold is met exactly — and met by a triage pass that filed its
own row, which is now the second consecutive pass to do that (`keogram` filed
`IDEA-37`, this one filed `IDEA-41`). Both rows came out of *verifying* the row
being promoted, which is the one activity in this process that reads unfamiliar
code closely; the intake is a property of the promotion path, not of neglect.

**A defect in this pass, worth recording because a check would catch it.**
`IDEA-37`'s outcome column was filled in with `0.2a` while its **status stayed
`open`** — the promotion was recorded and the row was left in the queue, so the
next pass would have re-promoted work already on the board. It was caught only by
tallying the statuses against the previous pass's numbers and finding `promoted`
had not moved from 7. This is exactly `TOOL-8`'s "outcome-vs-status" check
(`tasks.tsv`: *"status vocabulary, outcome-vs-status, promoted ids exist in
tasks.tsv"*), and it is the first observed instance of the failure that check was
specified for — until now the argument for it was hypothetical. `TOOL-8` is
`blocked` on `TOOL-7`.

**The promotion is a defect, not a risk, and the code says so three times over.**
`Plane::new` accepts axes of `1e200` and `Plane::normal` then returns
`(0, 0, NaN)`, while `CPlane::new` rejects that exact vector pair and
`cplane.rs:493` asserts it must. Every step was checked against the crates rather
than reasoned: `Capabilities`-style assumptions are what this queue keeps
falsifying, so `glam` 0.30's `normalize` was read (`mul(length_recip())`, and
`recip(inf) == 0.0` gives the `NaN`), and `debug-glam-assert` was confirmed off so
nothing panics on the way. **The row was wrong in one detail and pessimistic about
the thing that had kept it off the board.** Wrong: `plane.rs:49-51` *does* check
`is_finite()` per component — the missing guard is `length().is_finite()`.
Pessimistic: `IDEA-37` and `0.1a`'s section both say closing this needs a failure
channel on `ParametricSurface::normal`, a `0.2` trait-contract change. It does
not. With `new` closed, the input that produces a `NaN` normal is
**unconstructible**, so the trait can stay as it is — the same resolution shape as
`D17`, where `carrier.rs` already contained the answer. That is the third time a
row has been re-scoped by reading the code it cites (`IDEA-9`, `IDEA-21`,
`IDEA-37`), and the second time the re-scoping *removed* the blocker rather than
the work.

**What made it promotable was not the `NaN`.** It is that three doc comments in
`plane.rs` assert invariants the defect falsifies: `:106` says `is_degenerate` is
"reachable only through `Transformed`, since `Plane::new` rejects such input"
(false — the `1e200` plane is degenerate and `new` accepted it), `:143` says the
cross-product route "is exact here", and `:207` says the Gram determinant is
positive "exactly when the axes are independent — the condition `Plane::new`
enforces". A constructor whose own file documents a contract it does not hold is
how this survived `0.2`'s review, so `0.2a`'s definition of done includes making
those three sentences true.

**`IDEA-41` is a second bug in the same function family, and it is deliberately
*not* in `0.2a`.** `Plane::is_degenerate` compares `|u x v|` — an **area**, m² —
against `Tolerance::linear`, 1e-7 **m**. The threshold therefore lands at axes of
about 3.2e-4 m, so the plane of a legal 0.3 mm face reports degenerate, and
`validate.rs:525` treats a degenerate face surface as a **defect**. It reads as
intentional because it behaves correctly on the case anyone would test — a
1 m x 1e-7 m sliver — and only misfires on small *square* faces, where the error
is quadratic. It spans `plane.rs` (`0.2a`) and `validate.rs` (`0.4c`), and the fix
is a `Tolerance`-model question (`|u x v| / (|u||v|)`, which is `sin(angle)` and
scale-free, versus a fourth `Tolerance` field), so folding it into a constructor
row would have buried a model decision inside a finiteness guard. `0.2a`'s section
names it as out of scope and forbids `new` from rejecting it, because refusing
legal small faces is a behaviour change no test in the repo would catch as wrong.

**Both rejections were measurements, and one of them found a wrong comment.**
`IDEA-29`'s premise is **true** — naga 30.0.0's `Capabilities::default()` really is
`MULTISAMPLED_SHADING | CUBE_ARRAY_TEXTURES` (`valid/mod.rs:259-262`) — but "if a
browser-legal shader ever goes red, the fix is a named capability set" is a
contingency, not a definition of done, and all three shaders validate today. The
live half is that `shaders.rs:108-109` asserts *"`Capabilities::default()` is the
WebGPU baseline"*, which the row disproves: a comment in a gate claiming a
guarantee the gate does not give. That belongs at the call site, corrected in
passing, which is where the rejection now points. `IDEA-31` is one more `printf`
inside a file scan `TOOL-8` already specifies twice over.

**Where the two rejections land is itself `IDEA-30`'s evidence.** Both now say
"the owning row does it in passing" — and that instruction lives in a *rejected*
`ideas.tsv` row that nothing surfaces to the agent who takes `TOOL-8`. With
`IDEA-7` that is two instances, and `IDEA-30` was filed about the same shape one
level up (`RECUR-IDEAS`'s instruction for judging `IDEA-8` lives inside the `2.2`
section). This pass hit that one directly: finding it required grepping `PLAN.md`
for `IDEA-8`, which a pass that did not think to look would have skipped, judging
the top row blind. So `IDEA-30` now has three instances across two files and is
the strongest of the process rows.

**`IDEA-8` stays `open` for the second pass running, and that is now a cost.**
The `2.2` section says to judge it against what `2.2` actually lands; `2.2` is
wave 5 behind `GATE`, so this will recur for many passes, each paying a re-read of
the same two sections to reach the same verdict. Deferring is still right — the
previous pass's finding (that `2.2` transforms the ray into mesh-local space and
may never need a world AABB) is a prediction, not a result. But a row that is
correctly deferred and permanently top-of-queue is a third thing the two statuses
do not express, distinct from `open` and from `decide`. Not filed as an idea,
because the fix is either reordering (which the pass procedure does not authorise)
or a status the queue does not have (which is a `decide` about the process, and
this pass already routed one process question to the user).

**One correction to this document, made in place.** "You are here" said
"**`GATE` is the only Phase 0 row left**", which five available `0.x` rows already
falsified (`0.1a`, `0.4c`, `0.4d`, `0.5c`, `0.6a`) — six with `0.2a`. It now says
*milestone* and points at `task.sh next` instead of listing them: another instance
of `IDEA-13`'s pattern, repaired in the form `IDEA-13` argues for (cite the live
source, do not restate it) rather than by writing one more list that rots on the
next promotion.

**2026-08-06** — **`0.5b` complete (as `substorm`)**: `kernel/tess.rs`, the
f64 -> f32 and origin-offset boundary. **Phase 0's substrate is finished**, so
`GATE` is unblocked and is now the only thing between here and Phase 1. 21 tests
(521 in the suite) plus a doc test, and 13 deliberate mutations, all caught —
two of them only after the tests were strengthened, see below.

What landed: `tessellate_solid(&topo, solid, RenderOrigin, &tol) -> Result<MeshData,
TessError>`, `RenderOrigin`, `TessCache`, and `solid_bounds`. Six decisions the
next agent should not re-derive.

**The 2D frame is orthonormal and face-local, not the surface's `(u, v)`.** A
`Plane` may be skew *and* unequally scaled *and* its parameters are unbounded
(`0.2` deliberately), so projecting through them would hand `0.5a`'s f32
triangulator distorted coordinates whose magnitude is a site coordinate. Instead
each face builds `(e1, e2)` from its own tangent and **outward** normal, oriented
so `e1 x e2 == n`, and measures from the outer loop's first corner — so the
numbers reaching f32 are the face's own extent however far out the model sits.
The `e1 x e2 == n` choice is what makes `0.5a`'s "always counter-clockwise"
output counter-clockwise *seen from outside*; nothing here reasons about winding
beyond that, and hole rings need no special case because `0.5a` normalises both.

**Vertex colour is white, and that is a decision about ownership.** `mesh.wgsl`
computes `in.color * object.color.rgb`, so white is the identity and the material
stays on the object (`ObjectData`, from `0.6`'s model). A colour argument here
would also have to enter the `TessCache` key, for a value the shader multiplies
out anyway.

**A curved edge is *refused*, not chorded — and the reason refinement is not here
is a decision, not an omission.** `Topology::loop_polygon` returns a chord
polygon, so tessellating an arc through it would draw a straight line where the
model has a curve, silently. `0.4b` refuses an arc profile for the same reason
(**D12**): accepting an input form later is backwards-compatible, changing what an
accepted form means is not. Refinement needs one thing this task deliberately does
not invent — **the chord budget for rendering is not `Tolerance::linear`**. At
1e-7 m a 1 m quarter-arc wants ~1700 segments, so the render tolerance is a
separate quantity with a separate owner. `&Tolerance` is already a parameter and
`0.2` already exposes curvature, so lifting the restriction is additive. Filed as
`0.5c`.

**The cache's dirty flag is absence, and the offset rule lives in one method.**
`TessCache::set_origin` drops every mesh when the origin changes and returns
whether it did — that return is the signal `renderer.rs` needs, because the camera
and placement offsets have to move in the same frame. There is no revision stamp
on `Topology`, so a mesh cannot notice its solid was edited: `invalidate(solid)` is
the caller's duty, which is a real seam and is filed as `IDEA-38` rather than
guessed at here.

**The cache is keyed by `SolidId`, so one cache belongs to one document.** Found
by a test, not by reading: two `Topology`s both call their first solid
`SolidId(0, 0)`, so a cache fed from two of them silently held one entry. The test
now builds both solids in one topology and asserts the handles differ.

**The narrowing checks its own result even though `0.5a` checks finiteness.** Not
redundant: the projection *discards* the out-of-plane component, so a vertex 1e39 m
off its face's plane gives `0.5a` an ordinary little triangle and reaches the
vertex buffer as an `inf`. An in-plane offset of the same size is caught one level
earlier as `DegenerateOuter`, because at 1e39 m an f64 difference of two metres is
exactly zero. Both cases are pinned.

**Testing note, in the spirit of `0.1`'s power-of-two entry: a fixture on integer
metres cannot measure narrowing at all.** The precision test first "passed" with
0 m of error both with and without the offset, because `1e4 + 3.0` is an exact
f32 — the assertion proved nothing. It now sits at `12345.6789, -9876.54321,
1234.5678` and asserts *both* directions: under 1e-4 m with the derived offset,
and over 1e-4 m without it. Any test of this boundary needs the second half or it
is measuring nothing.

**Two mutations survived until the tests grew**, both in `Frame::new` and both
unreachable through `Surface::Plane`, whose axes are in-plane and independent by
construction: dropping the tangent's out-of-plane projection, and dropping the
"no in-plane direction" guard. The answer was a direct unit test of the private
frame rather than deleting the guards — the first surface whose tangent is not
perpendicular to its normal is a cylinder, and Phase 6 brings one.

**`Frame::new` is a third copy of the "vector has no usable direction" band**
(`tol.rs:111`, `cplane.rs:94`, now `tess.rs`). `0.1a` owns the first two and
cannot edit `tess.rs`; when it lands, this site should follow. Recorded as
`IDEA-39` rather than widened into `0.1a`'s row.

**There is a *third* consumer, and it is in a file no row owns.** `OverlayLines`
(`geometry/mod.rs:204-209`) says in its own doc that the offset "belongs here too
when it lands", and `OverlayLines::wireframe(mesh, transform)` now takes a
**render-space** `MeshData` from `tess` and multiplies it by a **model-space**
`DMat4` — so the wireframe and the solid it outlines part company the moment the
origin is non-zero. `GATE` declares `renderer.rs,wasm_api.rs`, not
`geometry/mod.rs`, so whoever takes it will need that file too. Filed as
`IDEA-40`; it is the same ownership funnel `IDEA-33` describes.

**What `GATE` inherits.** `RenderOrigin::offset()` is the vector to subtract from
the camera position and every `ObjectData` placement, and `solid_bounds` +
`RenderOrigin::for_bounds` are here — rather than in `renderer.rs` — precisely so
that deriving it is host-testable. `GRID` is 1024 m and snapping is `round`, so
ordinary drawing never moves the origin; a nudge test pins that. If the two halves
disagree the whole model shifts by a constant, every screenshot looks perfect and
picking is silently wrong everywhere, which is the defect `GATE` exists to catch.

**2026-08-06** — `RECUR-IDEAS` pass (as `keogram`), at the user's instruction.
Promoted `IDEA-15` to **`0.1a`** (notes in its section) and moved `IDEA-13` to
`decide`. Queue: **15 `open`, 7 `decide`, 2 `settled`, 7 `promoted`, 6
`rejected`** — 37 rows, ids still contiguous, so `IDEA-24`'s race has still never
fired in 37 filings. The queue went 16 -> 14 on triage and back to **15** because
this pass filed one of its own (`IDEA-37`, below), which is `AGENTS.md`'s
report-at-15 threshold hit exactly — and hit by a triage pass, which is the one
session type that is supposed to drain it.

**A thin pass, and the reason is that the queue's cheap outcomes are used up.**
Fourteen of the sixteen open rows survived triage with no verdict, and that is a
finding rather than a shortfall: they are not vague, they are **blocked on
ownership**. `IDEA-19`, `-20`, `-27`, `-32` need `renderer.rs` or `wasm_api.rs`,
declared only by `GATE` and `2.1`; `IDEA-34` needs `geometry/primitives.rs`, which
*no* row declares; `IDEA-35` and `IDEA-36` collide with `0.4c`; `IDEA-18`,
`IDEA-31` collide with `TOOL-7`/`TOOL-8`. `IDEA-33` already says this about four of
them and is now true of eight. So the queue's depth is no longer evidence of
under-draining — it is `GATE` and `2.1` being the funnel, which is exactly the
estimate `IDEA-33` warns a single-agent `GATE` gets wrong.

**`IDEA-15` was promoted on evidence the row itself understated, in both
directions.** `cplane.rs:88-93` already contains the sentence *"that is the same
band `tol.rs` documents and fails closed on"*, so the duplication is
acknowledged in the source rather than latent — a rule known to be written twice
and linked by nothing but prose. And the fix costs nothing to reach:
`cplane.rs:54` already imports `crate::kernel::tol::Tolerance`, so the dependency
direction is established and the shared helper needs no new module, no `mod.rs`
edit and no dep. The row also predicted "every future frame-building module will
write a third" — the third is **already there** and is deliberately *out* of
`0.1a`'s scope: `Plane::normal` (`kernel/geom/plane.rs:148`) normalises unguarded
and returns `DVec3` with no failure channel, so guarding it is a `0.2`
trait-contract change, not a dedupe. Filed separately as `IDEA-37`, and reading it
properly turned it into something sharper than "a third copy": `Plane::new`
(`plane.rs:49-54`) guards `u_axis.length() <= 0.0` where the other two guard
`is_finite`, so it is the one copy that fails **open**. Axes of `1e200` pass
construction — `length()` squares to `inf`, `inf <= 0.0` is false, and
`tol.parallel` fails closed to `false` on the same input — and `normal()` then
returns `(0, 0, NaN)`, because `normalize` multiplies by `recip(inf) = 0`. That is
the *exact* vector pair `cplane.rs:493` already asserts `CPlane::new` must reject,
so two constructors in this kernel return opposite verdicts on one input today.
`IDEA-37` is inserted second in the queue on ownership grounds, which the row
states: `geom/` belongs to `0.2` and `0.2` is `done`, so it is claimable now,
unlike the eight rows below it.

**`IDEA-13` became a question because the repair has no owner, not because it has
no value.** `PLAN.md` is the one file every agent **must** write — the session-log
duty in `AGENTS.md` — so no row can declare it in `files` without nominally
forbidding that duty, and `IDEA-13` is the second row to stall on that fact
(`IDEA-26` is the first). It is also worse than filed: the list is at `:3929-3941`,
not `~1939`, and **3 of its 7 bullets are false rather than stale** — "No
unprojection" (`0.7` done, `ray_from_ndc`), "Only a `TriangleList` pipeline
(`renderer.rs:491`) — no lines" (`0.8` done), "No linter, formatter, or CI"
(`TOOL-2` done) — under a heading that claims currency. Not repaired here: step 4
forbids it, and the "fix it in passing" answer has had an opportunity at the end
of every task for two days and has not been taken, which is evidence against
option (c) as much as for it.

**One fact worth recording for whoever eventually deletes `geometry/extrude.rs`.**
`IDEA-34` lists the callers `GATE` does not own; re-reading found one more that
nobody has, and it is not a caller in the ordinary sense —
`kernel/ops/extrude.rs:934` calls `geometry::extrude::extrude_polygon` inside a
test, as `0.4b`'s independent volume cross-check. So `D9`'s deletion also deletes
`0.4b`'s only comparison against the implementation it replaced. Left in the row's
future owner's hands, not folded into `IDEA-34`'s line: rewriting another agent's
open row is how the detail gets lost.

**2026-08-06** — **`0.4b` complete (as `substorm`)**: `kernel/ops/extrude.rs`, the
first `Solid` builder outside `#[cfg(test)]`. 29 tests, 16 deliberate mutations,
all caught. **Phase 0 now has `0.5b` and nothing else**, so tessellation is
unblocked and no longer has to hand-build a shell. Five things that change what the
next agent should assume.

**Input winding is normalised, and `profile_edge` is still an input-wire ordinal.**
These look like they conflict and do not. D9 requires the legacy "outward winding
regardless of input winding" behaviour be carried over — and a Phase 3 footprint
tool cannot control winding, because the user's click order decides it — so each
ring is reoriented internally: the outer ring anticlockwise about the sweep, holes
clockwise. What is *not* reversed is the ordinal: reorienting reverses the
traversal while each ordinal stays attached to the input curve it came from, so the
wall generated by input curve `k` is `Sweep { profile_edge: k }` whichever way the
ring was drawn. The two facts are compatible because a name describes *adjacency*,
not traversal order: at a corner the pair of walls meeting there is the same pair
either way. `a_wall_is_named_by_the_input_curve_that_generated_it` runs both
windings against the L-plan and is the only thing standing between this and an
output index, which — as `0.3`'s brief warns — nothing in `topo/` can detect.

**Nothing is built until everything is checked.** There is no rollback in a
generational arena: freeing a slot bumps its generation, so a half-built shell
cannot be undone, only abandoned in the caller's `Topology`. `Plan::new` therefore
does every tolerant comparison and `Plan::build` only calls builders, and
`a_rejected_profile_leaves_the_topology_untouched` asserts `topo == before` after
four different rejections. Anything added to this module belongs on the planning
side unless it provably cannot fail.

**Two tolerance decisions that are not stylistic.** (1) A ring's degeneracy test
divides its vector area by the ring's extent, because area is m² and `linear` is m
— comparing them is the category error `validate.rs` warns about, and it would
reject a 1 mm footprint while passing a 1 km sliver 1 nm wide.
`ring_degeneracy_is_scale_free` pins both directions. (2) The sweep must clear the
profile plane by more than **`join`**, not `linear`: a prism thinner than the
distance at which two points are one point has its two caps on one surface, which
is a topological statement and so takes the topological tolerance.

**Newell's formula is taken about the ring's own first corner.** At the far edge of
the model's ±1e4 m range, cross products of absolute coordinates are ~1e8 while a
1 mm square's answer is 2e-6, so the world-origin form keeps about four digits.
Worth knowing because `check_loop_winding` (`validate.rs:599-602`) uses the
world-origin form on the same quantity — it only needs the *sign*, so it is not
wrong today, but it is one requirement away from being. The first draft's test for
this **survived** the mutation that switches the two forms (a unit square at
`splat(1e4)` is exact either way); the case that separates them is a small
footprint at a non-power-of-two offset, which is now what the test uses. That is
the `0.1` power-of-two lesson arriving from the opposite direction: a well-chosen
input can hide an error as easily as it can manufacture one.

**Arcs are rejected, not chorded, and that is the D12 call.** `Profile` takes rings
of `Curve` so the first arc-sided slab needs no signature change, but sweeping an
arc wants a cylindrical `Surface` variant that does not exist. Accepting an input
form later is backwards-compatible; changing what an already-accepted form *means*
is not — so `ExtrudeError::CurvedProfileEdge` reserves it. The `match` on `Curve`
has no catch-all arm, so a new variant lands here as a compile error.

**2026-08-06** — **`1.1` complete (as `airglow`)**: the modal session state
machine, 42 tests, all 14 mutations caught. Full notes in the `1.1` section; four
things that change what the next agent should assume.

**The session does not run commands, and no place to put command behaviour was
added.** `CommandSpec` is still data only. `Session` is a coroutine the caller
advances (`Started` -> `ask` -> `Answered` -> `ask`/`finish`), which is why the
whole module is testable with no `Document`, no renderer and no browser. A Phase 3
tool is a function that consumes `Reply`; it is not a variant of anything in
`session.rs`.

**`Mode` has five states, not the four the task title named.** `Running` is a
command that has not asked anything yet — transient between `Started` and the
first `ask`, durable for a command like `SelAll` that asks nothing. Reporting
`Idle` while a command is live would have been a lie, so the state is named.
`Mode` is derived from the active command and its prompt on every call, never
stored.

**The wasm boundary needs a mirror struct, and that is not a defect.**
`PromptState` is pure, so it cannot carry `#[wasm_bindgen(getter_with_clone)]`
(invariant 1, `wasm-bindgen` is target-gated). Every field is a `String`,
`Vec<String>`, `Option<String>` or a C-like enum precisely so the mirror in
`wasm_api.rs` is a field-by-field copy — **do not reach for `serde` to avoid
writing it**, which the Phase 1 checklist already says.

**`1.2`'s seam is documented but still open.** `Session::finish` is the undo hook
and says so in its doc comment; `history.rs` is an empty stub, so there was no
call to write, and `1.1` may not create one. Landing `1.1` first did not close the
seam — it narrowed it to one line inside one function, which is the best a
single-file claim could do.

**2026-08-06** — third `RECUR-IDEAS` pass of the day (as `keogram`), at the user's
instruction. Promoted `IDEA-21` to **`0.4c`** (notes in its section), rejected
`IDEA-5` and `IDEA-10`, moved `IDEA-26` to `decide`. Queue: **9 `open`, 6
`decide`, 2 `settled`, 6 `promoted`, 6 `rejected`** — 29 rows, ids still
contiguous, so `IDEA-24`'s race has still never fired.

**The promotion is a validator that blesses solids that do not exist.**
`validate_solid` (`validate.rs:400-418`) checks each shell in isolation — closure,
manifoldness, then the *sign* of `signed_volume` — and nothing relates the shells
to each other, so a void a metre outside its outer shell satisfies all sixteen
invariants while `solid_volume` reports `8 - 1 = 7`. `IDEA-21` said the check "has
no natural owner yet" because containment needs ray casting and therefore `2.0`'s
math; re-reading the code says it needs **neither**. Winding number over the same
`fan_volume`/`loop_polygon` decomposition `signed_volume` already trusts
(`topology.rs:379-389`) answers point-in-shell with no ray direction to choose and
no vertex tie-break — which matters because a validator whose answer depends on a
seed cannot return defects in a deterministic order, as this module's docs promise.
So `0.4c` deps on `0.4` alone, owns `validate.rs` + `test_shapes.rs`, and does not
touch `pick.rs`. It is deliberately **not** a `GATE` dep: Phase 0 remaining is
still `0.5b` + `0.4b`.

**Three of the four verdicts came from re-reading rather than from judgement.**

- **`IDEA-5` restates `D9`.** The decision log already says `prism` becomes an
  exact `Arc`-based cylinder and that this retires the 1% tolerance at
  `primitives.rs:103`, tied to the `GATE` deletion gate. It also could not have
  been claimed: `Surface` has one variant, `Plane` (`carrier.rs:67-71`, `D17`), so
  a cylinder is not yet expressible. Rejected as a duplicate of a recorded
  decision — the first row rejected for restating `PLAN.md` rather than for being
  wrong.
- **`IDEA-21`'s premise was pessimistic, not false** — see above. Worth naming as
  its own pattern: `IDEA-9`, `-12`, `-16` and `-6` were rejected or reopened
  because their premises had gone *false*, whereas this row understated what the
  repo could already do. Both failure directions come from filing against a
  search instead of a read.
- **`IDEA-10` is a convention, not a task.** "Likely pays off" is not a definition
  of done, and both named targets (`0.4` `validate.rs`, `2.0` `pick.rs`) are done.
  Rejected, but the value is not dropped: `0.4c`'s definition of done requires a
  seeded xorshift sweep of random query points against a closed-form box, which is
  the pattern applied where it is live rather than asserted in the abstract.
- **`IDEA-8` was left `open` on purpose, and this is the one verdict I declined to
  give.** The `2.2` section says "`RECUR-IDEAS` should judge `IDEA-8` against what
  `2.2` actually lands rather than promoting it blind", and `2.2` is blocked behind
  `GATE`. Recording the finding so the next pass need not redo it: `2.2`'s design
  transforms the **ray into mesh-local space**, so its broad phase runs against the
  f32 local bounds `GpuMesh::upload` already keeps (`scene.rs:32-49`) and a
  per-object *world* AABB may be something `2.2` never needs. The 8-corner widening
  at `scene.rs:106-120` serves camera framing, a different consumer. Likely a
  rejection once `2.2` lands — but not before.

**`IDEA-26` became a question because the cheap version of the check would not
have caught the bug that raised it.** There are now **82** `file:line` citations in
`PLAN.md`. The observed rot — `renderer.rs:340-347` (three times) and `:416-417`,
against true positions `:427-433` and `:523-534` — is *in bounds*, so an
existence-plus-bounds lint passes it. Catching in-bounds drift needs an anchor
token inside the cited range, which means a citation rule every agent must follow
and a grandfather waiver for all 82; dropping line numbers for symbols means
rewriting 82 citations in the one file every agent appends to. Three options with
materially different costs, all of which legislate how every agent writes
`PLAN.md` — a scope call on the process, which is what `decide` is for (D13). The
evidence is not confined to code citations either: `PLAN.md:445` sends a reader to
"line 2605" and `IDEA-13` to "~1939" for a list that now starts at `:3391`.

**`IDEA-13` is live and worse than filed**, and stays `open` rather than being
rejected as small. The "Known gaps as of baseline" list now has two bullets that
are flatly **false**, not merely stale: "Only a `TriangleList` pipeline
(`renderer.rs:491`) — no lines" (`0.8` is done) and "No linter, formatter, or CI"
(`TOOL-2` is done). Its real defect is the *heading*: the list is historical by its
own title, but it sits under "## Baseline: what exists today", which claims
currency. Not repaired here — step 4 forbids implementing the idea, and repairing
it would remove the evidence for whoever promotes it.

**One correction to this document, made in place.** The `RECUR-IDEAS` section said
"Only the first kind can ever be promoted" of the three kinds of open row. That is
false in both directions and the file proves it: `TOOL-8` was promoted from
`IDEA-24`, which is not shapeable-work-in-the-kernel but a process defect whose
durable form is a *checker*; and `IDEA-10`, first-kind by that taxonomy, was
rejected this pass for having no definition of done. The paragraph now says the
test is whether someone could finish the row and know they had. Noting also that
this paragraph is a **third** instance of `IDEA-13`'s pattern — a prose list of
idea numbers inside `PLAN.md` that rots every time the queue moves — so its
examples are now dated rather than presented as current.

Still on the user, re-reported per D13, now **six**: `IDEA-6` (worktrees — the
trigger has fired), `IDEA-11`, `IDEA-17`, `IDEA-22`, `IDEA-25`, `IDEA-26`.

**2026-08-06** — second `RECUR-IDEAS` pass of the day (as `keogram`), **at the
user's explicit instruction to suspend the one-task-per-session rule**. Recorded
here as a deliberate exception rather than left to look like a violation: the same
agent re-claimed `RECUR-IDEAS` minutes after releasing it. What it bought was
`decide`'s missing exit (`D15`) plus the first two answers (`D16`, `D17`), landing
before `TOOL-8` could be built against the wrong vocabulary.

**`decide` had an entrance and no exit.** D13 created the status and the
re-reporting duty but never said what an *answered* question becomes; the four
statuses forced `rejected`, which files a design decision as a dismissed idea.
`settled` closes that, and the budget follows D13's existing asymmetry — the user
did the design, so transcribing is a read and two column edits, while a task row is
still a capped promotion.

**Both answers were "whatever is future-proof" (D12), and both resolved to no code
at all.** That is the headline, because it is the opposite of what the questions
implied:

- **`D17` (`IDEA-23`, pcurves).** The row's premise was already false: `Surface`
  has exactly **one** variant, `Plane` (`carrier.rs:67-71`), so a non-planar face is
  not expressible and `check_loop_winding` is exact for every face the types
  permit. Mandating pcurves would delete `EdgeUse::new` and store what the plane's
  projection already recovers — a breaking change today to avoid an additive one
  later, which is D12 inverted. I had drafted a "fail closed on a non-planar
  surface with no pcurve" guard before reading the code; with one variant it is
  unreachable, and D12 explicitly forbids building the extension early. `0.4` had
  already recorded the whole answer at `entity.rs:184-187` and
  `validate.rs:580-584`.
- **`D16` (`IDEA-14`, Face `Plane` → CPlane).** Keep the face's `u`, because
  `CPlane::new(origin, x_dir, y_hint, tol)` (`cplane.rs:141`) already orthonormalises
  and already returns `None` on degeneracy, so `(a)` is one existing call with
  `from_normal` as a total fallback — a strict superset of `(b)`, not a costlier
  option. The D12 extension it protects is the Phase 4 gumball's "align to
  Object/CPlane/World": discard `u` and "align to Object" would silently disagree
  with a CPlane derived from that object's face, and fixing that later means
  changing shipped behaviour.

**Two corrections to my own claims from the previous pass, both found by re-reading
rather than by being challenged.** I told the user `4.0` had no `PLAN.md` section —
false: `PLAN.md:1716-1725` is a Phase 4 checklist including "oriented to the
CPlane", which is `IDEA-14` itself. The real pattern is that id-prefixed sections
belong to tasks that are *done* or *promoted from an idea*, while original
phase-plan tasks live under their Phase heading; `1.1` and `4.0` are the only
claimable rows without one and neither is a defect. Neither wrong claim reached a
file. Separately, a malformed `rg` made me briefly believe `Plane` had no public
accessors; it exposes `origin()`, `u_axis()`, `v_axis()` at `plane.rs:73-84`, which
is what makes `D16` free.

**`TOOL-8`'s spec was amended in the same pass**, deliberately: five statuses, a
`settled` ⇒ `D<n>`-exists check mirroring the `promoted` ⇒ task-id one, and the
expected row tally **deleted** from its acceptance criterion. I had pinned
`13 open / 7 decide / 5 promoted / 4 rejected` into it an hour earlier and `D16`
and `D17` made it stale immediately — a frozen count inside the section that
promotes a checker against documentation rot, which is `IDEA-13`/`IDEA-26` in
miniature. "Zero findings" is the part that does not rot.

Queue: **13 `open`, 5 `decide`, 2 `settled`, 5 `promoted`, 4 `rejected`.** The five
questions still on the user are `IDEA-6` (worktrees — the trigger has fired),
`IDEA-11`, `IDEA-17`, `IDEA-22`, `IDEA-25`.

**2026-08-06** — `RECUR-IDEAS` pass (as `keogram`), the first under D13. Promoted
`IDEA-24` to **`TOOL-8`** (notes in its section) and drained the queue in batch:
**24 `open` -> 13**, with 3 rejections and 7 rows moved to `decide`. Full outcomes
are in the file's outcome column; four things belong here.

**D13's procedure defeated D13's purpose, and D14 fixes it.** Step 2 said walk from
the top; step 3 said a promotion "ends the triage". The top row is where a
promotion is most likely, so promoting it first ends the pass at row one — a
one-row drain, which is exactly what D13 was written to end. Measured both ways on
this pass: promote-first would have gone 24 -> 23; cheap-outcomes-first went
24 -> 13. Step 3's "give each row one of four outcomes" was also unsafe read
literally — with one promotion available it forces rejecting live ideas to comply,
so "stays `open`" is now written down as a legitimate result.

**Four rows had premises that had gone false, and only one was a judgement call.**
This is the argument for re-verifying rather than reading:

- **`IDEA-16` — CI has run.** Run `31039599194`, push to `main` @`4506a68`,
  2026-08-05T19:28Z, 3m0s, **success**. All three steps the row said needed
  watching (`corepack enable`, `cargo install wasm-pack`, shellcheck) survived a
  real runner, and the shellcheck leg was never runner-dependent: `ci.yml:142-144`
  apt-installs it when absent. Caveat kept in the outcome column: the run predates
  `crate/tests/`, still untracked, so `TOOL-6`'s shader gate has not itself been
  through CI.
- **`IDEA-6` — the repo is committed and pushed.** 3 commits, 130 tracked files,
  `main` tracks `origin/main`. So the row is not merely stale: the trigger D11
  names for revisiting worktree isolation has **fired**, which is why this became
  `decide` rather than a rejection. `TOOL-7`'s section still argues "of which there
  have been none (`IDEA-6`)" — that sentence is now wrong, and `TOOL-8`'s section
  says so.
- **`IDEA-12` — `GATE` declares its files** (`tasks.tsv:44`), so the undeclared
  ownership it reported is gone and dep-ordered.
- **`IDEA-7` — cosmetic, and undercounted.** It is 5 `printf` format strings
  (`task.sh:136,137,152,297,521`), not 1. Rejected as too small for a row, not as
  wrong.

**Seven `decide` rows, six of them D13's own founding examples.** `IDEA-6`, `-11`,
`-14`, `-17`, `-22`, `-23`, `-25`. Each outcome column now carries the question and
the two options, so answering happens in a reply rather than in a design session.
They are re-reported every pass from here.

**Two things deliberately not done.** `IDEA-13` and `IDEA-26` were **not merged**
despite both being "`PLAN.md` goes stale": one is a prose list that rots when an
idea is promoted, the other is `file:line` citations that rot when code moves —
different inputs, different checks, and fixing one fixes neither half of the other.
`IDEA-26` was also confirmed live and got worse: the `2.1` section still sends the
next agent to `renderer.rs:340-347` and `:416-417` (PLAN.md:2493-2494, and again at
:648) while the true positions are `:427-433` and `:523-534` — which this very
document records correctly 200 lines further down. The three citations were left
unfixed on purpose: repairing them is implementing the idea, which step 4 forbids,
and it would remove the evidence for whoever promotes it.

**Next pass's strongest candidates, with their blockers now cleared.** `IDEA-21`
(shell containment in `validate_solid`) said it had no owner because it needs point-
in-solid ray casting — `2.0` is `done` and `pick.rs` has `ray_triangle`, `ray_aabb`
and `Aabb::from_points`. `IDEA-8` is partly mitigated by that same
`Aabb::from_points` (`pick.rs:208`), so its "copied wrong the first time" concern is
smaller than filed. `IDEA-10`'s two named targets (`0.4` `validate.rs`, `2.0`
`pick.rs`) are both `done`, so that row needs reframing as a convention before it
can be promoted at all. `IDEA-26` is the highest-value one.

**One process caveat about this pass.** `raised-by` records an agent *name*, and
this session reused `keogram`, which raised `IDEA-16`, `-12`, `-17`, `-18`, `-27`,
`-28`, `-29` in earlier sessions. "Do not judge your own rows in the session that
raised them" is therefore unverifiable from the file. The two `keogram` rows
rejected here (`IDEA-16`, `-12`) were both settled by measurement — a CI run id and
a line in `tasks.tsv` — not by opinion, and `IDEA-17` was routed to the user, which
is what the row itself asked for. Overrule any of the three if that is too close
for comfort.

**2026-08-06** — `TOOL-6` complete (as `keogram`). WGSL is now gated on the host:
`crate/tests/shaders.rs`, four tests, `naga` 30 as a `[dev-dependencies]` entry
with `features = ["wgsl-in"]`. Full reasoning is in the `TOOL-6` section; three
things are worth carrying forward from here.

**The dependency was affordable and the measurement says so.** `cargo test` warm
**0.55s -> 0.55s**, clean 5.7s -> 9.5s, `Cargo.lock` **+1 line**. The warm number
is the one the ~1s claim is about, and it did not move. No new package enters the
tree — `naga` and `codespan-reporting` were
already resolved through `wgpu` — and `cargo check --target wasm32` does not build
dev-dependencies, so the wasm leg is untouched. The stated ~1s host loop survives
intact. `scripts/check_shaders.sh` was rejected and **never created**; the
deciding argument is *when* a gate fires, not how fragile it is, and only `done`
can stop a broken shader before the row says `done`.

**Validation alone would have covered one failure class of three.** A reordered
uniform field and a widened `@location` are both legal WGSL *and* legal Rust in
isolation; each was mutation-tested and each is caught by exactly one of the
cross-checks against `offset_of!`/`size_of` on `uniforms::Globals`,
`ObjectData`, `geometry::Vertex` and `LineVertex`. So if you are adding a shader
gate anywhere else, `parse_str` + `Validator` is the floor, not the job.

**Six mutations, each confirmed red then green** — the table is in the `TOOL-6`
section. Including one that removes all three `.wgsl` files, because every test
iterates a directory read and a wrong path would have made the whole gate a
silent no-op. That is the `TOOL-2` failure mode, and `shader_sources` now asserts
against it by name.

The known gap is deliberate and recorded: `renderer.rs`/`scene.rs` are wasm-gated,
so the `vertex_attr_array!` formats and the `@group`/`@binding` indices cannot be
read from a host test and remain unchecked (`IDEA-27`). All three shaders pass
unmodified — no shader defect to report.

**2026-08-06** — `RECUR-IDEAS` pass (as `streamer`). Promoted the top open row,
`IDEA-4` (`task.sh lint` for the checks the `task-proposal` skill documents), to
task **`TOOL-7`**; design notes in the `TOOL-7` section.

The idea held up, and running its own check widened it twice. **The documented
`awk` overlap snippet is adjacent-pairs-only**: it sorts `file<TAB>id` and
compares each line to the previous, so a file owned by *n* rows yields *n-1* of
the *n(n-1)/2* pairs. `renderer.rs` has five owners (`0.7`, `0.8`, `2.1`, `2.3`,
`GATE`); the snippet prints four pairs and is silent about six, including
`0.7+GATE`. Those six are transitively ordered — but a reader established that,
not the check. It also compares exact strings, so `0.6`'s `crate/src/model`
versus `2.3`'s `crate/src/model/element.rs` is invisible. Against today's file it
prints 18 lines and leaves a dep-path trace to the human for each, which is
precisely the step that gets skipped.

**And a hole the idea did not name:** `claim` warns on a duplicate owner *name*
(`TOOL-4`) but never on a shared *file*. A dep edge orders two rows, not two
sessions, so two live claims can legitimately share `renderer.rs` — and per D11
that window is when the damage happens, since the first to reach `done` compiles
the neighbour's half-written code. Static coherence and live-claim collision are
therefore two checks, and `TOOL-7` carries both.

`TOOL-7` is wave 2, `deps: TOOL-1,TOOL-5,TOOL-2` — `TOOL-1` because the overlap
rule this row enforces demands an edge to every other owner of `scripts/task.sh`
and `TOOL-5`'s chain does not cover it, `TOOL-2` because it owns
`task_selftest.sh`. Deliberately **no** `ci.yml` leg: that is `TOOL-6`'s file, and
a graph defect is dangerous the moment two agents can claim into it, not after a
push (`IDEA-6`: there have been none). Acceptance is a measurement — `lint` must
report exactly one finding on today's graph, `TOOL-1 + TOOL-3`, which is then
waived in-file by a syntax reusable by later checks (D12), because a lint that
prints one expected line every run is a lint people skim.

**Then, at the user's request, an evaluation of whether the idea queue is working
at all — recorded as D13, with the process changes made in the same session.**
The queue is sound in *design* and broken in *throughput*, and the numbers are
not close:

| | measured 2026-08-06 |
| --- | --- |
| ideas raised | 26 over 19 implementation sessions ≈ **1.4 per session** |
| `RECUR-IDEAS` passes | 5 of 24 sessions (21%), draining **exactly 1 each** |
| open now | **21** (4 promoted, 1 rejected) |
| triage share needed to hold flat | **58% of all agent sessions** |

The last row is the finding. Under one-decision-per-pass, keeping the list level
requires nearly three of every five agent sessions to be idea triage — so the
backlog grew by construction, not because anyone neglected it. No amount of
discipline fixes a rule with that shape.

Two things were nonetheless working and were kept. The **two-list split** does
what it was built for: the bar for capturing stayed low, the board stayed free of
speculative rows, and no promoted row has turned out to be junk. And **one idea
per pass produced real analysis** rather than rubber-stamping — the `IDEA-3` pass
found the idea's four fields had four different homes, the `IDEA-9` pass found all
three of its premises false, and this one found the documented overlap check
reports 4 of 10 pairs. That quality is a property of the *promotion* path, which
is why D13 leaves the promotion cap at one.

What was wrong was treating all four outcomes as equally expensive. A rejection is
a read and a column edit; a `decide` is a read and a question. Capping those at one
per session bought nothing and cost the whole drain rate — hence **uncapped cheap
outcomes, one promotion**.

The sharper problem was that **6 of the 21 open rows are questions no agent may
answer** — `IDEA-11` (holes variant or retire `extrude_polygon`), `-14` (how a
Face's `Plane` becomes a CPlane), `-17` (`done`'s gate versus CI's), `-22`
(topology deletion cascade), `-23` (mandatory pcurves), `-25` (whether a Layer
concept exists at all). Each self-describes as "a decision with no owner". An
agent cannot promote one without inventing the answer, and the old rules allowed
deferring a row only *once* — so the second pass to reach it was pushed toward
rejecting a live design question to stay compliant. That is a latent failure the
queue would have walked into within a few passes, and it is why `decide` is a
status rather than advice: the row leaves the queue, stops blocking, and is
re-reported to the user every pass until answered.

Worth naming as a cost of the mechanism rather than a defect in it: **each pass
grows `PLAN.md`, which is the subject of two of the open rows** (`IDEA-13`,
`IDEA-26` — prose and `file:line` citations going stale). This session added ~140
lines to a 2,900-line file. Triage makes the thing triage is about slightly worse,
which is an argument for draining in bulk rather than in dribs.

**Deliberately not done.** No triage of the 21 rows in this session: the rules
changed here, and applying them in the same window would be exactly the residue
problem `AGENTS.md` forbids — the next pass gets them with clean context and can
now clear several. Intake was **not** capped (the observations are real; a full
queue is the symptom). No priority column was added, for the same inflation reason
`tasks.tsv` has none. And `task.sh` was not touched to print the queue depth even
though that is the obvious enforcement point — `TOOL-7` now owns that file, and
widening a row filed forty minutes earlier is how scope creep enters a graph; the
reporting duty went into `AGENTS.md` and the `idea-capture` skill instead, where
it costs no ownership. `IDEA-24`'s race is likewise only *mitigated* in process
(append, never whole-file rewrite, now stated in the skill and the file header) —
nothing enforces it, so the row stays open.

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
| D13 | **A `RECUR-IDEAS` pass triages the open queue in batch — unlimited `reject` and `decide` outcomes — but promotes at most one idea, and gains a third outcome `decide` for questions only the user can answer** | Measured 2026-08-06: 26 ideas raised across 19 implementation sessions (≈1.4/session) against 5 passes draining exactly one each. Holding the queue flat under one-decision-per-pass needs ≈58% of *all* agent sessions to be triage, so the backlog grows by construction, not through neglect. The asymmetry is the fix: a promotion is expensive (evidence re-check, a row, a `PLAN.md` section) and must stay one-per-session for the context reason in `AGENTS.md`; a rejection or a deferral is a read and a column edit, so capping those at one bought nothing and cost throughput. `decide` exists because 6 of the 21 open rows self-describe as "a decision with no owner" (`IDEA-11`, `-14`, `-17`, `-22`, `-23`, `-25`) — an agent cannot promote those without inventing the answer, and under the old rules the once-per-pass "leave it open" escape hatch expires on the second encounter, which drove the mechanism toward *rejecting live design questions*. Deliberately not adopted: capping intake (the observations are real, and the queue is a symptom), or a priority column (D-rejected for `tasks.tsv` for the same inflation reason). |
| D14 | **A `RECUR-IDEAS` pass does the cheap outcomes over the whole list first and its one promotion last, and a row may be left `open`** | D13 fixed the drain rate and then defeated it in the procedure: step 2 said walk from the top, step 3 said a promotion "ends the triage", and the top row is where a promotion is most likely — so promoting it makes a pass exactly the pre-D13 one-row drain D13 was written to end. Measured on the first pass under the new rules: promoting `IDEA-24` (the top row) first would have taken the queue 24 -> 23; doing the cheap outcomes first took it to 13. The cap's reason is context residue in *design* work, which reads and column edits do not create, so ordering costs nothing and recovers the whole gain. Also fixed: "give each row one of four outcomes" read literally forces a verdict on every row, which with one promotion available means rejecting live ideas to comply — a row surviving triage stays `open`, and that is a result, not an omission. |
| D15 | **`decide` rows exit via a fifth status, `settled`, and transcribing the user's answer is a cheap uncapped outcome — only an answer that needs a task row costs the promotion** | D13 gave `decide` an entrance and re-reporting but no exit, so an answered question had nowhere to go: the four statuses forced `rejected`, which records a design decision as a dismissed idea. `settled` means answered-and-closed, is not re-reported, and its outcome column cites the `D<n>` that holds the actual rule — the rule never lives in the TSV, because a one-line column cannot hold a design decision and recording it only there is `IDEA-26`'s failure mode. The budget follows D13's asymmetry unchanged: transcribing a decision the user made is a read and two column edits, whereas writing a task row with a `PLAN.md` section is design, so the one-per-pass cap still applies to that and only that. |
| D16 | **A CPlane derived from a planar face keeps the face's own `u` as its X axis, orthonormalised, and falls back to the arbitrary-axis algorithm only when that degenerates** | Resolves `IDEA-14`, delegated to D12. `CPlane::new(origin, x_dir, y_hint, tol)` (`cplane.rs:141`) already orthonormalises and already returns `None` on degenerate input, so this is `CPlane::new(plane.origin(), plane.u_axis(), plane.v_axis(), tol).or_else(\|\| CPlane::from_normal(origin, surface.normal(u, v)))` — two existing tested calls, no new code, and total. It wins on D12 rather than on taste: keeping `u` is a strict **superset** of discarding it, and the named roadmap extension it protects is the gumball's "align to Object/CPlane/World" (Phase 4 checklist) — if a face-derived CPlane threw `u` away, "align to Object" and "align to the CPlane derived from that object's face" would silently disagree, and closing that gap later means changing shipped behaviour. `from_normal` stays load-bearing as the fallback and for normals with no surface behind them. |
| D17 | **`EdgeUse.pcurve` stays `Option`, and the winding check's `(u, v)` form lands in the same change that adds a second `Surface` variant — not before** | Resolves `IDEA-23`, delegated to D12, and the row's premise was already false in code: `Surface` has exactly one variant, `Plane` (`carrier.rs:67-71`), so a non-planar face is **not expressible** and `check_loop_winding` (`validate.rs:585`) is exact for every face the type system permits — not an approximation with a live hole. D12 then answers itself: the room is already left in two places (`pcurve: Option<PCurve>` at `entity.rs:178`, and `Surface` being an enum), and adding a variant is additive. Mandating pcurves now would delete `EdgeUse::new`, break every existing call site, and store data the plane's own projection recovers exactly — a breaking change made today to avoid an additive one later, which is D12 inverted. A fail-closed "non-planar surface without a pcurve" guard was considered and rejected for the same reason: with one variant it is unreachable code, and D12 forbids building the extension before it is needed. The obligation this creates is on whoever adds that variant, and it is already recorded at both code sites (`entity.rs:184-187`, `validate.rs:580-584`). |
| D18 | **Open questions are re-reported in every session's final message, unconditionally, with each question written out — and one is recommended only when an available task makes the answer expensive** | D13 created `decide` and a re-reporting duty, and three independent failures made it ineffective. **(1) The duty was reachable only through a skill.** It lived at `idea-capture/SKILL.md:118`, and that skill's own description scopes it to *appending* rows to `ideas.tsv` — so the agent with nothing to file, whose report is shortest, had no reason to load the page carrying it. `AGENTS.md`, the only file every agent reads unconditionally, named just the `open` count at 15+ and never mentioned `decide` at all; `task-coordination`, loaded unconditionally at session *start*, mentioned neither `ideas.tsv` nor `decide`. **(2) The pass procedure contradicted itself.** Step 5 said report "what *became* `decide`" while the bullet thirty lines above said "re-reports **all** `decide` rows", so a pass that created no new row owed nothing. **(3) When rows were reported they were reported as bare ids** — `PLAN.md:779` lists five of six that way, and an id cannot be answered without opening a TSV, which is the opposite of D13's stated purpose ("with the questions, so the user can answer them in the reply"). Measured 2026-08-06: **ten rows have entered `decide` and two have left**, both in the single session where the user had the questions in front of them; the count went 7 -> 5 -> 6 -> 8 while `open` was drained four times. The duty therefore moves to `AGENTS.md`'s "Ending a session", where it is unconditional and skill-independent, and every other statement of it becomes a pointer — a second copy is the divergence `0.1a` exists to remove. **The recommendation is advisory, not mandatory**, and that is deliberate: an obligation to rank eight questions every session manufactures urgency where none exists and trains the reader to skip the list, so one is named only when an *available* row will make the answer expensive if it lands first (2026-08-06: `IDEA-25` before `2.3`, `IDEA-35` before `0.4c`). The table format is also load-bearing — one line per row, options named but not spelled out, because rendering eight outcome columns verbatim runs to sixty lines and defeats itself. `TOOL-8`'s `lint` remains the mechanical backstop, not the home: it prints to an agent's terminal, and the duty is about what reaches the user. |
| D19 | **`geometry::extrude_polygon` never gains a `holes` parameter: openings are the kernel `Profile`'s job, and the module stays scheduled for deletion by `0.8a`** | Resolves `IDEA-11`, delegated to D12, and the row's own trigger has already fired: it says the call "turns on whether anything needs openings BEFORE `0.4b` lands", and `0.4b` is **done**. Nothing is left to weigh — `Profile::new(outer, holes)` (`ops/extrude.rs:92`), `Profile::polygon` (`:103`) and `extrude` (`:300`) carry openings in f64 today, with `0.4d` already on the board to reject a hole that escapes its boundary. Option (a) would also have widened an **f32** signature — `extrude_polygon(footprint: &[Vec2], base_z: f32, height: f32, ..)` at `geometry/extrude.rs:19` — putting a second hole-capable path on the wrong side of invariant 2, in a file D9 has scheduled for deletion since Phase 0 and `0.8a` is available now to remove. D12 resolves as it usually does, to *leave the room already left*: no code change, no new obligation, and `0.8a`'s checklist is unaffected. |
| D20 | **The model gets no `Layer` entity: `Element` stays the sole owner of visibility, and a Rhino-style layer arrives later as a model-side inheritance channel that visibility resolution consults** | Resolves `IDEA-25`, delegated to D12. Premises verified: nothing in `crate/src` declares a `Layer` — the only matches are wgpu's `depth_or_array_layers` and prose about *layering* — and `Element` has no `visible` field yet, because `2.3` is wave 6 and blocked on `0.6a`, `2.1`, `2.2` and `0.7a`. The answer therefore lands before the code, which is exactly what the row asked for. Option (a) is what D12 explicitly bounds against: building the extension before it is needed, and inventing a concept the repo does not have, while the roadmap still routes grouping through `model::Level` until Phase 5 unifies it with CPlanes. The room is already left by `2.3`'s own design (`:3792-3797`) — `Element` owns the truth and `scene::Object` carries a refreshed mirror behind a descriptor struct — so a later layer changes how the resolved value is *computed* on the model side without touching the mirror's shape or any call site that reads it. **The obligation this puts on `2.3`'s implementer**: `Element::visible` is a stored per-element flag and must not be documented, named or serialized as the *final authority* on visibility, so that a later `layer.visible && element.visible` resolution is additive rather than a behaviour change. The named roadmap extension is the Phase 2 object panel's colour / visibility / lock inheritance. |
| D21 | **A `topo/` test may not depend on `kernel/ops`, and the two prism builders are not duplicates: `add_prism` expresses shapes `extrude` cannot** | Resolves `IDEA-35`, delegated to D12, and as with D17 the code already held the answer. `add_prism` (`test_shapes.rs:60`) builds the faces of a prism "without assembling them into a shell", so a test can assemble one itself "including a deliberately broken one" (`:38-39`), and its `invert` flag flips every face's sense to build a **void** — whereas `extrude` states outright that a swept result is one shell of genus `holes` and that "voids come from Phase 6 booleans, never from a sweep" (`ops/extrude.rs:494`), and the `prism` helper wrapping it asserts `validate_solid == vec![]` (`:817-826`). Four of the six fixture call sites need one of those two things: `invert: true` at `test_shapes.rs:304` and `validate.rs:1069`, and hand-assembly of a deliberately wrong void at `validate.rs:1088-1106` ("not inverted: the bug"). Option (b) is therefore not a layering violation to be weighed against convenience — for the fixtures that matter it is **not expressible**, because an operation that refuses to build invalid topology cannot supply a test whose subject is a defect. Option (c) would move `test_shapes.rs`, declared by `0.4c`, into the directory declared by `0.4d`, with no dep edge between two rows that are both available right now: exactly the undeclared containment overlap `TOOL-7` exists to catch. The repo has also already refused an upward dependency rather than de-duplicate ~100 lines, and recorded it in code at `kernel/topo/store.rs:12-14`. The duplication stands, bounded to the winding and naming conventions the two share, with `0.4b`'s volume cross-check as the divergence detector `IDEA-15` asks for. |
| D22 | **Every pnpm setting lives in `pnpm-workspace.yaml` in camelCase, the `minimumReleaseAge` floor is 3 days, and no agent may run `npx` / `pnpm dlx` / `npm install <pkg>` — not even to check its own work** | User-directed, 2026-08-06, at highest priority. Three measured findings, each verified under the **pinned** pnpm 11.9.0 rather than the system 11.20.0, because defaults and config precedence differ across versions. **(1) The repo's own hardening was partly inert.** `.npmrc` carried `enable-pre-post-scripts=false`; pnpm 11 does not read that key from `.npmrc` (`pnpm config get` → `undefined`, and a probe package's `prefoo`/`postfoo` both ran), while npm *did* see it and warned it "will stop working in the next major version of npm" — so it protected nothing and was on course to break `npm` and `npx` outright. Moved to `enablePrePostScripts: false`, where the same probe shows only `foo` running. **(2) The failure mode is silent and fails OPEN in both directions**: npm calls a pnpm key "unknown" and continues; pnpm ignores a misspelled *or* kebab-case key in `pnpm-workspace.yaml` with no warning at all. Reading the files therefore cannot establish whether you are protected, which is why `scripts/check_supply_chain.sh` asks the tool — `pnpm config get` is the right oracle precisely because it is what returned `undefined` for the broken arrangement. All 8 of its checks are mutation-tested against a sandbox running the pinned pnpm. **(3) `minimumReleaseAge` alone is not evidence:** 4320 is pnpm 11's built-in *default*, so the check passed with the line deleted — vacuous in the same way the original bug was. It is now asserted twice, resolved-value ≥ floor **and** declared explicitly in `pnpm-workspace.yaml`, so a future pnpm that lowers its default cannot silently shorten the quarantine. The `npx` half is the same lesson from the other side: `minimumReleaseAge`, `onlyBuiltDependencies` and the lockfile are all **pnpm** guards that `npx` and `npm` do not read, so one `npx --yes shellcheck@latest` — which this agent ran — installed a package plus five transitive deps with zero quarantine, whose binary is not in the tarball but fetched and decompressed at runtime, and whose manifest carries a `prepare` lifecycle script that `enablePrePostScripts` does not govern. Rule and evidence in `AGENTS.md`; CI gains a `supply-chain` job that runs **before** any install, with `web` (the only job that installs) declaring `needs: supply-chain`. Deliberately **not** adopted: `ignore-scripts=true` in `.npmrc`, because whether it would suppress the `esbuild` build the Vite toolchain needs could not be established — the `file:`-dependency fixture used to test it could not build even in the control, so that experiment proved nothing and the setting was left out rather than added on a guess. |
| D23 | **`done`'s gate is scoped to the finishing task's own `files`: the Rust legs always, plus a non-Rust leg only when the task owns that leg's inputs — and a missing tool REFUSES rather than skips. shellcheck comes from `brew`/`apt`, never from the npm package, whose binary is not in the package** | Resolves `IDEA-17`. User-directed, 2026-08-06. **Option (b) — `done` shells out to everything CI runs — was refused because the repo had already decided against it one layer up:** `ci.yml:24-27` splits the jobs precisely so "the Rust core must stay runnable without Node, which is the same purity boundary `AGENTS.md` invariant 1 protects in the crate", and the `core` job omits `pnpm install` for that reason (`ci.yml:104-106`). Pulling `pnpm typecheck` into the completion of a pure-Rust task would contradict that on the machine where it matters most. **Option (a) — leave the gate Rust-only — was refused because of what it leaves ungated: the tool that implements `done`.** Two bugs of exactly that class are already in this repo's history — `TOOL-1` (exit codes reported failure on success) and `TOOL-5` (a `mktemp` template that aborted every `done` on GNU *before any check ran*) — and `ci.yml:196-198` records that shellcheck "is the only automated gate on the coordination mechanism" and is installed on none of the agent machines. For `TOOL-8`/`TOOL-9`/`TOOL-11`, `done` today runs 552 Rust tests that cannot execute a line of the change and skips the two checks that can. **Scope, not volume, is therefore the rule:** the boundary invariant 1 protects is "a Rust task must not require Node", not "the gate must never look at a shell script", and for a pure-Rust task (c) is bit-identical to (a) — same four legs, no Node, ~1 s. **The missing-tool half is not a detail:** `PLAN.md` records that `TOOL-4`'s wasm32 leg printed `SKIPPED` when the target was absent and that "every task marked done before this session was verified with that gate silently disabled", so a leg a task *owns* must refuse, naming the install command, rather than pass quietly. **The npm `shellcheck` package was measured rather than assumed, because it was proposed as the way to make the tool always present:** version 4.1.0 ships `bin/shellcheck.js`, an **unpackedSize of 41 159 bytes across 69 files**, and dependencies `decompress`, `@felipecrs/decompress-tarxz`, `@xhmikosr/decompress-unzip` and `global-agent` — i.e. the checker itself is **not in the package**; the wrapper downloads it at run time from outside the registry. Pinning it in `pnpm-lock.yaml` would pin the 41 KB wrapper and leave the executed payload unpinned, unquarantined and outside `minimumReleaseAge` — vacuous in exactly the way D22's third finding was vacuous, and the same package whose `npx` invocation prompted D22. D22 therefore stands unchanged, with this measurement recorded so the suggestion is not re-proposed on plausibility. Implemented by `TOOL-11`. |
| D24 | **`PLAN.md` cites code by `file#anchor`, never by line number, in every live section — and the four historical sections keep the line numbers they were written with** | Resolves `IDEA-26`. User-directed, 2026-08-06, choosing option (c) over (a) and rejecting (b) outright. **The premise figure in the row was itself stale, which is the defect arguing for its own fix:** `IDEA-26` says 82 citations; there were **224**. **(b) — existence, bounds and ambiguity — was refused on measurement, not taste:** all **219** resolvable citations were *in bounds*, so bounds-checking would have produced 5 findings (4 ambiguous `mod.rs`, 1 unresolvable) and **none** of them the observed failure. In-bounds drift is invisible to it by construction. **(a) — keep line numbers, add an anchor the lint must find inside the range — was refused for two reasons:** it keeps the rot and only detects it, and its grandfather list would have been 224 waived citations in a repo whose `lint` calls a stale waiver a finding and carries exactly three. Its soundness is also weaker than it looks: identifiers here are not unique (`new`, `unit`, `normal`, `remove` all recur), so an in-range anchor can be satisfied coincidentally. **What (c) buys that neither offers: the check gets cheaper AND sounder.** "Does this literal appear in this file" has no in-bounds blind spot, so the gate is `grep`, not range arithmetic. **GUID/stable-id anchors were considered and refused on ownership, which is the decisive constraint in this repo:** a marker has to be written *into* the cited file, and **87 of the 113 live-zone citations (77%) sit in files owned by 18 rows that are not done** (`0.1a`, `0.2a`, `0.4c`, `0.5c`, `0.6a`, `0.7a`, `0.8a`, `1.2`, `2.1`, `2.2`, `2.3`, `4.1`, `SETUP-3`, `TOOL-8/9/11/13`) — `TOOL-14` would have had to declare 23 files it does not own, against zero foreign files for the symbol form. A GUID also *survives* a refactor that invalidates the claim it supports, which is in-bounds rot with a nicer key, and it orphans silently when the citing prose is deleted. **The form is nevertheless reserved, not blocked (D12):** the anchor is an opaque literal, so a `path#AUR-7f3a` form validates unchanged the day someone wants one in a file they own — asserted in the checker's own selftest rather than in a comment. **The historical exemption is not laziness:** a dated entry states what was true on that date, and rewriting it would falsify the record for the same reason `.aurora/tasks.tsv#lint-waive: overlap TOOL-1 TOOL-3` waives three overlaps instead of adding retroactive dependency edges to done tasks. Implemented by `TOOL-14`; enforced by `scripts/check_citations.sh#--selftest` in CI. |
| D25 | **Aurora is one product with two object kinds: a direct modeller (Rhino-like) whose objects are explicit geometry, and parametric BIM elements (Revit-like) layered on top, with a one-way `Explode` from element to explicit and none back. Drawing/sheet output stays in the long-term vision rather than being excluded. Five option-preserving changes to `model/` and `kernel/topo/` land BEFORE Phase 3** | User-directed, 2026-08-06, answering the scope question raised against `IDEA-22`. See the `### D25` section below for the measurement: the two halves share the whole substrate and diverge in exactly one place — whether an element's geometry is *authored* or *derived* — and that one place is what Phase 3's drawing tools would silently lock in, because the Phase 3 checklist already says they must create "a typed `Wall`/`Slab` element by context". Option (iii), today's model (`Element` as metadata on an authored solid, `crate/src/model/element.rs#pub fn set_solid`), is a coherent product but is not in Revit's category and is the default Phase 3 would freeze. Option (ii), everything parametric, would make the direct modeller a special case of the thing that does not exist yet. Option (i) is the only one that lets Phases 1–4 ship unimpeded while leaving the parametric half fully reachable, and `Explode` being one-way is what keeps it honest: a derived solid may be replaced wholesale by regeneration, so once a user edits it directly the element cannot own it any more. **Drawing output turned out to constrain almost nothing new** — sections are solid ∩ plane, which is Phase 6's planar-boolean machinery; hidden-line removal wants exact curves, which is D9's "`MeshData` is a derived cache, not source of truth" already; and annotation attached to a face needs the *same* name resolver the parametric half needs. Its one genuinely new frame is **paper space**, a fourth coordinate system alongside D8's three, reserved here and built by nobody yet. |
| D27 | **`NameRole` names an entity by a canonical *bounded* `FaceSet`, and a name's identity is defined over the generators it actually has — so raising the bound later changes no existing name's identity, ordering or hash** | Resolves `IDEA-54`. User-directed, 2026-08-06, choosing **(c)**, with two corrections that change what was being chosen between. **(1) Option (a) was not a proposal — it is the shipped rule.** `crate/src/kernel/topo/validate.rs#NonGenericVertex` fires whenever a vertex's adjacent-face count is not exactly 3, and its own doc gives the reason: *"Not representable by `0.3`'s naming scheme … and non-generic geometry besides."* Arity is enforced twice, in the type **and** in the validator, so this decision reverses a live rule rather than picking among open ones. **(2) `NameRole` is not frozen by D10, and an earlier statement in this session that it was is wrong.** `crate/src/kernel/topo/id.rs#are landed **real and frozen**` freezes `EntityId` and `FeatureId`; `PersistentName` is `0.3`'s, and `0.3` is done — so this is an ordinary change to a done row's file, not a reversal of D10. **(b) `Vec<FaceRole>` is refused on a property the repo already states in code, not on taste:** `crate/src/kernel/topo/topology.rs#what lets a whole document's topology clone in six allocations` is the arenas' stated design property, and a heap-allocating name turns every `1.2` undo snapshot into one allocation *per entity*. It is also no smaller — a `Vec` is 24 bytes inline, so `PersistentName` lands within a few bytes of the inline form either way. Same expressive power, strictly worse cost. **The decisive constraint is that no fixed bound is total:** a pyramid apex has as many faces as its base has edges, so any `MAX` is a guess. The design therefore makes the guess *cheap to revise* instead of trying to get it right: `PartialEq`, `Ord` and `Hash` are implemented over the used prefix and **never derived over the padded array**, so a name built when `MAX = 4` is bit-for-bit the same *identity* when `MAX = 8`. Padding is representation, not identity — that is the whole of the future-proofing, and it is what turns the arity number from a commitment into an implementation detail. **Two consequences worth stating.** Once arity varies, the `Edge` / `Vertex` tags carry the dimension that arity used to imply, so a three-face non-manifold edge and a three-face vertex cannot collide. And **nameable is not valid**: this changes only what can be *named*. `Defect::NonManifoldEdge` stands as validator policy exactly as D25 describes, and `NonGenericVertex` is the single exception — it exists *because of* the naming limit, so it becomes an arity *ceiling* in `0.4f` rather than a naming rule. **D12 — the named extension is a disambiguating ordinal**, needed because a canonical generator set is not unique in a non-convex configuration where the same faces meet twice; the variants are struct-form from the start so that arrives as a field rather than a reshape. |
| D26 | **Topological deletion is mark-and-sweep over roots: removing a solid deletes what is reachable from it *minus* what is reachable from every other live solid. No back-references, no reference counts, and no dangling id ever** | Resolves `IDEA-22`. User-directed, 2026-08-06, choosing **(c)** over (a) and (b), both of which fail on inspection rather than on taste. **(a) refuse while any use remains** needs backrefs or refcounts, which contradicts the downward-only reference rule `entity.rs` states outright (`crate/src/kernel/topo/entity.rs#Every downward reference is a typed handle into a`), and it cannot delete a solid *at all*: that solid's own faces reference its own shells, so a use count never reaches zero from the top. **(b) delete the sub-tree, stopping at shared edges and vertices** cannot be implemented as written — "shared" is undecidable without exactly the information (a) maintains, so (b) either leaves dangling ids or *is* (a) — and its appeal to `0.6`'s precedent was a misreading of the code: `crate/src/model/document.rs#pub fn remove_element` does cascade to openings but clears every back-edge as it goes, and `crate/src/model/document.rs#pub fn remove_level` does not cascade at all. `0.6`'s actual invariant is **never leave a dangling id**, which is the one thing (b) gives up. **(c) needs no new state to answer the question the other two need state for**, because reachability from the *other* roots is the same information a refcount approximates, computed on demand instead of maintained; it degrades correctly to a face shared by two shells, which matters because D25 deliberately keeps the non-manifold door open; and the same traversal is what `IDEA-42`'s rootless-orphan sweep needs later, so the mechanism is paid for once. **Two things measured before recording it.** The mark phase named in the row is the right *shape* and the wrong *totality*: `crate/src/kernel/topo/topology.rs#pub fn edge_adjacency` — reached by `shell_edges` and `shell_vertices` — returns `None` on the first dead handle, i.e. it refuses to walk exactly the damaged topology deletion exists to clean up, so `0.4e` specifies its own total traversal. And the cost is real and accepted: recomputing "reachable from every other root" makes one deletion O(live topology) rather than O(deleted). That is the price of holding no state, it is invisible at document scale, and if it ever stops being invisible the fix — a cached root partition or an epoch mark — is additive, whereas the refcount is not. **Single-root now, batch later, and that is not a reserved guess:** deleting `a` then `b` and deleting `{a, b}` together reach the same final arenas, because sharing is decided against whichever roots are live at the time of each call, so a batch API is additive by construction. |
| D28 | **Stay single-tree. At 1–3 agents, shared-tree interference is managed by scheduling (D11), and the trigger for revisiting worktree isolation is the *fourth concurrent agent* — not the existence of committed work** | Resolves `IDEA-6`. User-directed, 2026-08-06, choosing **(b)** over (a), with the ceiling stated explicitly: three agents is the expected maximum, so the trigger is not expected to fire. **The old trigger was spent and had to be replaced, not merely re-checked.** `IDEA-6` was filed against this file's claim that isolation "needs completed work to be **committed**, and nothing is committed yet — so that is the trigger to revisit". Three commits now exist and `main` tracks `origin/main`, so that trigger has *fired*, and a fired trigger left in place fires forever while deciding nothing — which is exactly why the row sat in `decide` across four re-reports. Agent count is the condition D11 actually reasons about, so it is now the written trigger. **(a) is deferred, not rejected, and its precondition is recorded here so nobody re-derives it:** claims live in `.aurora/claims/`, which is gitignored and therefore *per-worktree*, so isolation requires first moving them to a path every worktree shares (`$(git rev-parse --git-common-dir)/aurora-claims/`); without that, two agents in two worktrees each "claim" the same task and neither can see the other, turning the one mechanism that prevents duplicated work into the one that guarantees it. That is an edit to `scripts/task.sh`, which `TOOL-9` -> `TOOL-11` -> `TOOL-13` already queue on. **The cost of (b) is real and was paid the same session this was recorded**, which is what makes it a choice rather than an omission: `0.2a`'s `done` was refused by `validate.rs` failing clippy under `0.4c`'s live claim, and the agent waited and retried rather than forcing. At three agents that is a wait measured in minutes; the case for isolation is a refusal an agent cannot outwait, and its likelihood is a function of how many agents are editing at once — hence the count, not the commit, as the condition. Deliberately **not** adopted alongside this, all three refused on their own terms in the `TOOL-3` notes: a mutex around `cargo test`, `git stash`ing foreign files, and per-file test filtering. |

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

- [x] closed-solid topology for a simple footprint —
      `a_square_extrusion_is_a_closed_genus_zero_solid`, and `validate_solid`
      clean is asserted for every prism the module builds
- [x] positive, correct volume (divergence theorem) —
      `square_extrusion_volume_is_positive_and_correct`
- [x] outward winding regardless of input winding —
      `input_winding_does_not_change_the_solid`, plus
      `a_hole_wound_like_a_boundary_is_reoriented_too` for the case the legacy
      module could not express
- [x] concave footprint volume (the L-plan case) —
      `concave_footprint_volume_is_correct`
- [x] unit-length normals —
      `every_face_normal_is_unit_length_and_points_away_from_material`, against
      `Face::normal` rather than per-vertex normals, which a B-rep does not have
- [x] `base_z` offset honoured —
      `the_profile_may_sit_anywhere_and_volume_is_translation_invariant`
- [x] degenerate input rejected (< 3 points, zero area) — four tests, one per
      rejection, and the ring-degeneracy test pins that the test is *scale-free*
      (an area compared against a tolerance in metres would be a category error)
- [x] rectangle centring — `extrusion_reproduces_the_profile_coordinates_exactly`.
      The B-rep counterpart of "centred on the origin" is that extrusion moves
      nothing: there is no `extrude_rect` in the kernel, because centring is the
      caller's arithmetic on its own profile
- [x] **the oracle itself** — `volume_agrees_with_the_legacy_oracle_it_replaces`
      compares `solid_volume` against `extrude_polygon(...).signed_volume()` for
      the L-plan, which is the cross-check this whole clause was keeping the
      module alive for. **`geometry/extrude.rs` is now free to be deleted at
      `GATE`**; `geometry/primitives.rs` and `wasm_api.rs` are its remaining
      callers.

**Amended 2026-08-06 by `GATE`: the gate came and the module is still here.**
`wasm_api.rs` no longer calls it — all three seed shapes go through
`kernel::ops::extrude` — but `geometry/primitives.rs` still does, for `box_solid`,
`prism` and `plane`, and neither `primitives.rs` nor `geometry/mod.rs` is a `GATE`
file. So the deletion is now a one-row job with nothing left to decide: retire
`extrude.rs`, keep `ground_quad`, and move the model primitives to `kernel/` as
this section already specifies. Filed rather than reached into; `crate/tests/gate.rs`
depends on the oracle until then, which is the right dependency to break last.

Also settled, since it comes up in the same breath:

- `geometry/triangulate.rs` **stays** — extended with holes in `0.5a` and used
  by `kernel/tess.rs`. It is a render-side algorithm, not model geometry.
- `geometry/primitives.rs` **splits**. `ground_quad` is a *render* primitive and
  stays. `box_solid` / `prism` / `plane` are *model* primitives and become B-rep
  builders in `kernel/`; `prism` becomes an exact `Arc`-based cylinder, which
  retires the 1% volume tolerance at `primitives.rs:103`.
- `MeshData` / `Vertex` **stay** as the render format, demoted from source of
  truth to derived cache.

### D25 — one product, two object kinds (user-directed, 2026-08-06)

The question that prompted this: *is the kernel general enough for architectural
work — walls, shared geometry, BIM — or is a reprioritisation needed before it
gets expensive?* The audit that answered it is below, because the conclusion is
narrower than the question and the narrowing is the useful part.

#### What the audit found

**The kernel is not the constraint.** Non-manifold topology — an edge used by
three faces, a face in two shells — is *already representable*, and that was not
luck. `Loop` holds `uses: Vec<EdgeUse>` with no arity bound; `Topology`'s
builders check that handles resolve and nothing else
(`crate/src/kernel/topo/topology.rs#The builders check references and nothing else`);
`edge_adjacency` returns a `Vec<FaceUse>` per edge rather than a pair; and
`Shell` already names `Shell::open` as its additive extension. Manifoldness lives
**only** in the validator, as `Defect::NonManifoldEdge`. So sharing geometry
topologically is a validation policy here, not a data-model rewrite.

**The premise that shared geometry must be shared *topologically* is also not how
the industry does it.** Revit keeps every wall a separate closed solid and expresses
junctions as a *join relationship* re-cut at display time; ArchiCAD uses building-
material intersection priorities; IFC gives every `IfcWall` its own
`IfcProductDefinitionShape` and carries sharing as `IfcRelConnectsPathElements`,
`IfcRelSpaceBoundary` and `IfcRelVoidsElement`. Cellular non-manifold bodies
(Parasolid general bodies, Topologic) are real and are used for analysis, not for
authoring — because in a shared-face model, moving one wall perturbs its
neighbours' topology. `model/` has **already** chosen the relationship path and
implemented one instance of it correctly: the voiding relation is a maintained
bidirectional pair whose setters are `pub(super)` because *"an edge cannot be
maintained from one end"*. There is simply only one such relation.

**What is thin is `model/`, not `kernel/`.** `Element` is seven fields — class,
name, level, solid, host, openings, property_sets
(`crate/src/model/element.rs#pub struct Element`). There is no type/family, no
material layer set, no thickness, no placement, and `Element::solid` is set by a
plain public setter whose test is named
`crate/src/model/element.rs#fn attaching_geometry_leaves_the_semantics_untouched`.
That is an IFC *export* schema, not a BIM *authoring* model — and D6 already says
the semantic model is as un-retrofittable as the tolerance model.

#### The decision

Aurora is **one product with two object kinds**:

1. **Explicit geometry** — a solid the user authored and may edit directly. This
   is what Phases 1–4 build, and it is unaffected by everything below.
2. **Elements** — an instance of a type, whose solid is *derived* by regeneration
   from parameters. `Explode` converts an element to explicit geometry. **There
   is no path back**, and that is the load-bearing half of the rule: a derived
   solid may be replaced wholesale by a regeneration, so the moment a user edits
   it by hand the element cannot own it any more.

Rejected: **(ii) everything parametric**, which makes the direct modeller a
special case of a layer that does not exist yet; and **(iii) `Element` as pure
metadata**, which is today's code and is what Phase 3 would freeze by default.

**Out of scope, explicitly**: multi-discipline (MEP, structural analysis, rebar),
phasing, design options, worksharing. **In the long-term vision, not excluded**:
drawing and sheet output.

#### What drawing output does and does not constrain

It was expected to be the expensive half. It mostly is not, because it re-uses
bets already made:

| Documentation feature | What it needs | Status |
| --- | --- | --- |
| Sections, elevations | solid ∩ plane producing *curves* | Phase 6's planar-boolean machinery. No new bet. |
| Hidden-line removal | exact curves, not tessellation | D9 already demotes `MeshData` to a derived cache. Keep it that way. |
| Dimensions, tags on geometry | a reference that survives regeneration | **The same name resolver the parametric half needs.** |
| Views as saved state | camera + clip + style on `Document` | Additive; `Document` holds none today. |
| Sheets | **paper space** | Genuinely new — see below. |

**Paper space is a fourth coordinate frame** alongside D8's three (model,
geographic, render). It is reserved here and built by nobody. The obligation this
creates is on D8's readers: *"storage is always metres, model space"* remains
true of the **model**, and a paper coordinate must never be stored as if it were
one. Nothing today violates this because nothing today has a paper coordinate.

The row that matters: **annotation and parametric hosting want the same
mechanism**, so the name resolver below is now justified twice over and should
land first.

#### Sequencing, and why *before* Phase 3

Phase 3's own checklist already says its tools must create *"a typed `Wall`/`Slab`
element by context … needs `model/`, not `kernel/`"*. Six drawing tools will each
encode whatever shape `Element` has when they are written. That is the deadline,
and it is the next phase — not Phase 6, and not "later".

Five option-preserving changes land first. None of them builds the parametric
layer (D12 forbids that); all of them leave room for it, and four of the five
serve the direct modeller too:

1. **A `PersistentName` resolver.** Nothing in `crate/src` maps a name back to a
   live handle — `crate/src/kernel/topo/id.rs#pub struct PersistentName` exists
   and its own tests build a `HashMap` by hand. The type is there and the
   mechanism is not, which is the difference between having persistent naming and
   having a persistent-naming *type*. Needed by regeneration, by annotation, and
   by Phase 6.
2. **`Element` gains a placement.** A parametric element is defined in its own
   frame and *placed*; there is no transform on `Element` today. Added after six
   tools mint elements, all six get revisited. Also what unblocks instancing —
   200 identical doors are 200 solids today.
3. **`Element::solid` gains stated provenance** — authored vs derived. The field
   is already `Option` and settable, which is the right *shape*; what is missing
   is the rule that a derived solid is regeneration's to replace and must not be
   hand-edited. Free to state now, a behaviour change later.
4. **A general relation store.** `Document` hardcodes exactly one relation as two
   `Element` fields. Hosting, joins, space boundaries and type-assignment are four
   more. The pattern is right and the storage is single-purpose.
5. **`NameRole`'s arity is decided, not discovered.**
   `crate/src/kernel/topo/id.rs#pub enum NameRole` fixes an edge at
   `Edge([FaceRole; 2])` and a vertex at `Vertex([FaceRole; 3])`. `id.rs` already
   says a boolean creating a four-face vertex *"needs a decision recorded in
   `PLAN.md`, not a guess made here"* — and architecture makes that case ordinary
   rather than degenerate, because grid-aligned dimensions produce exact
   coincidences as the norm. Filed as `IDEA-54` rather than as a task, because it
   is a question and not yet a unit of work — it is the only type-level lock-in in
   the kernel, and it gets more expensive per operation added, so it wants an
   answer before Phase 6 rather than an agent's guess during it.

#### What this decision does NOT authorise

It is a scope and sequencing decision, not a licence. No new dependency, no
element type system built ahead of need, no `Layer` (D20 stands), no widening of
any claimed task's files, and no change to invariants 1–7. Items 1–4 are
individually small; if one of them starts growing a parametric engine inside it,
that is the signal it exceeded this decision.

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
      pinned for both the linear and the angular comparison. **`0.1a` (done
      2026-08-06)** added `pub(crate) fn unit`: the "vector has no usable
      direction" rule now has one definition, and `cplane.rs` calls it instead of
      keeping a second copy.
- [x] **0.2 Geometry traits** — `kernel/geotrait.rs` (traits, landed by `SETUP-2`)
      and `kernel/geom/` (impls). `ParametricCurve`, `ParametricSurface`,
      `Invertible`, `Transformed`, `SearchNearestParameter`; shapes mirror
      `truck-geotrait`. `Line<P>` generic over `DVec2`/`DVec3` (so pcurves are
      expressible) via the local `Coord` trait; `Arc` angle-parameterised with an
      orthonormalised frame, `from_three_points`, and a *fallible*
       `try_transform` instead of `Transformed`; `Plane` unbounded, skew axes
       allowed, Gram-solve projection. Deferred: NURBS, revolved, swept, 2D arcs.
       **`0.2a` (done 2026-08-06)** closed `Plane::new`, which accepted axes
       whose `length()` overflows and handed back a `NaN` normal, and made
       `is_degenerate` dimensionless — it had compared an area against a length
       tolerance and so called the plane of a legal 0.3 mm face degenerate.
       `new` is now *defined* as "finite origin and not `is_degenerate`", so the
       two cannot disagree again.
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
  - [x] **0.4b Extrusion** — `kernel/ops/extrude.rs`. Done 2026-08-06.
        `extrude(&mut Topology, &Profile, sweep: DVec3, FeatureId, &Tolerance)
        -> Result<SolidId, ExtrudeError>`: the first `Solid` builder outside
        `#[cfg(test)]`, so `0.5b` and `GATE` no longer have to hand-build a
        shell. Rings of `Curve` and a sweep **vector** (D12 room for arc
        profiles and leaning walls); input winding normalised per ring while
        `profile_edge` stays an *input-wire* ordinal; every profile check runs
        before the first `add_vertex`, so a rejected profile leaves the caller's
        `Topology` byte-identical. All eight D9 invariants ported plus a direct
        volume cross-check against the oracle, so `geometry/extrude.rs` may now
        be deleted at `GATE`. 29 tests, 16 deliberate mutations caught.
  - [x] **0.4c Containment** — `kernel/topo/validate.rs`. Done 2026-08-06.
        `shell_contains_point(&topo, shell, p, &tol) -> Option<bool>` by solid
        angle over the decomposition `signed_volume` already uses, and three
        additive defects on top of it: `ShellNotContained`, `ShellsOverlap` and
        `LoopNotContained`. A void outside its solid and a face hole outside its
        boundary both validated clean before this, reporting 7 m³ and 30 m³ for
        bodies that do not exist. `None` means *undetermined*, not "no". 7 new
        tests, and the three blind spots that need face-face intersection are
        named in the module docs rather than left to be assumed away.
  - [x] **0.4e Deletion** — `kernel/topo/topology.rs`. Done 2026-08-06.
        `remove_solid(SolidId) -> bool`: mark and sweep over roots (D26). What
        the target reaches, *less* what every other live root reaches, is
        removed — so a face, or a single vertex, that another solid still
        reaches outlives the first solid that used it, and no live entity is
        left holding a dead handle. No back-references, no reference counts, no
        new state. The mark walk is the module's own and is **total**: a handle
        that does not resolve contributes nothing, where `edge_adjacency`
        refuses the entire query. Roots are asked for rather than read out of
        `self.solids`, so `Shell::open` is one variant later (D12). Rootless
        orphans (`IDEA-42`), a revision stamp (`IDEA-38`) and batch deletion
        stay out, by the row. 9 tests, two deliberate mutations caught.
- [x] **0.5 Tessellation** — `kernel/tess.rs`. `Solid -> MeshData`; the f64->f32
      and origin-offset boundary. Per-solid cache with dirty flag.
  - [x] **0.5a Triangulation with holes** — `geometry/triangulate.rs`. Done
        2026-08-05, no new deps. `triangulate_with_holes(outer, holes)` returns
        index triples into `flatten_rings(outer, holes)`, so the caller keeps
        its own vertex data. Bridging picks the nearest **mutually visible**
        vertex pair rather than earcut's ray cast — see the Session log for why
        the ray cast cannot work here — and prefers a target no other bridge
        has used. Failure is a `TriangulationError`, not an empty vec. 24 tests.
  - [x] **0.5b Solid -> MeshData** — `kernel/tess.rs`. Done 2026-08-06.
        `tessellate_solid(&topo, solid, RenderOrigin, &tol)`: walks the outer
        shell then each void, projects every face into an orthonormal frame of
        its own plane oriented so `e1 x e2` is the **outward** normal, and emits
        flat-shaded triangles wound counter-clockwise seen from outside. The
        offset is `RenderOrigin` — **derived at run time, stored nowhere**, an
        explicit argument, snapped to a 1024 m grid so drawing never moves it —
        and `TessCache::set_origin` drops every mesh when it changes. A curved
        edge is **refused** rather than chorded (`0.5c` lifts that). Vertex
        colour is white so `ObjectData` keeps the material. 21 tests, 13
        deliberate mutations caught. The camera-and-placement half of applying
        the offset belongs to `GATE`.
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
      `typecheck` + `shellcheck` + `scripts/task_selftest.sh`. `TOOL-14` added
      `scripts/check_citations.sh` (D24) on 2026-08-06: every `file#anchor`
      citation in `PLAN.md` resolves, no live section cites a line number, and its
      own `--selftest` runs first so the gate cannot pass vacuously.

### Verification gate (must pass before Phase 1)

- [x] **`GATE`** — done 2026-08-06. Rebuild the `seedExampleScene` L-plan mass as
      a B-rep `Solid` -> `validate.rs` -> `tess.rs` -> rendered, with **no visible
      difference and no UI change**. The concave L-plan exercises hole-free ear
      clipping; if it renders identically and validation passes, the substrate is
      real.

      All three seed shapes went through, not just the L-plan: `addBox`,
      `addExtrusion` and `addPrism` build a `Profile`, call
      `kernel::ops::extrude`, refuse to draw anything `validate_solid` reports a
      defect on, and get their `MeshData` from `TessCache`. `wasm_api.rs` no
      longer builds a triangle. The render offset's second half landed with it:
      `Renderer::render` takes a `RenderOrigin` and folds it into `view_proj`,
      `camera_pos` and the ground quad's placement. Verified on the host by
      `crate/tests/gate.rs` — 7 tests, 7 deliberate mutations, one of which
      *survived* and taught the headroom figure below. See the Session log.

## Features

| # | Feature | Status |
| --- | --- | --- |
| 1 | Command line + command framework | [ ] |
| 2 | Selection (pick, window/crossing, highlight, delete) | [ ] |
| 3 | Object snaps + constraints + drawing tools | [ ] |
| 4 | Gumball transform widget | [ ] |
| 5 | Named CPlanes (unified with Levels) | [ ] |
| 6 | Planar booleans -> openings | [ ] |

**Wave 2.5 sits between Phase 2 and Phase 3 (D25).** Five option-preserving rows
— `0.3a`, `0.6b`, `0.6c`, `0.6d` and the `NameRole` arity decision — land before
the drawing tools, because Phase 3 tools mint `Element`s and freeze whatever shape
`Element` has when they are written. They do not build the parametric layer; they
leave room for it. Read D25 before claiming any of them, and note that four of
the five serve the direct modeller regardless of whether the parametric half is
ever built.

**Phase 7 — parametric BIM elements** is the layer D25 reserves: element types,
material layer sets, regeneration, hosting, wall joins by layer priority. It
follows Phase 6, because junction cleanup is a boolean problem. Nothing in Phases
1–6 may assume it exists.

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
- [x] `session.rs` — modal state machine `Idle | Running | AwaitingPoint |
      AwaitingNumber | AwaitingKeyword`, driven by `CommandEvent`, emitting
      `PromptState`. Done 2026-08-06 (`1.1`), 42 tests. Resolves all three things
      the parser deliberately left: relative points, CPlane points and
      abbreviated option keys. See the `1.1` section for the coroutine shape the
      Phase 3 tools have to drive, and for the undo seam left at
      `Session::finish`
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
- [ ] `kernel/ops/extrude.rs` — creating a typed `Wall`/`Slab` element by
      context. The kernel half landed as `0.4b` (wire -> real `Solid`); what is
      left here is the *element* decision, which is a tool's job and needs
      `model/`, not `kernel/`. **This bullet is why wave 2.5 exists (D25):** it is
      the first code that mints an `Element`, so it freezes `Element`'s shape for
      every tool after it. Do not start it until `0.6b`, `0.6c` and `0.6d` are
      done — and when you do, every element a tool creates is
      `Provenance::Authored`, because the parametric layer that would create a
      derived one is Phase 7
- [ ] Rubber-band preview + snap marker as overlay
- [ ] `SnapBar.svelte` + status bar Ortho/Planar/Grid toggles

### Phase 4 — Gumball

- [x] `crate/src/gumball.rs` — procedural handles (3 arrows, 3 arcs, 3 scale, 3
      planar-move quads), `hit_test`, `drag -> transform` (`4.0`, 2026-08-06)
- [x] Constant screen size via `pixels_per_metre_at` (perspective depends on
      distance to gumball origin; ortho is constant) — the detail most
      implementations get wrong
- [ ] Numeric entry mid-drag, Alt-drag copy, relocate, align to
      Object/CPlane/World — `relocate` and `align_to` landed with `4.0`, and
      numeric entry has its seam (`Drag::transform` takes a `DragDelta` the
      pointer and the command line both build); what is left is the *UI*, which
      needs the widget drawn first
- [x] Placed at selection bbox centre, oriented to the CPlane
      (`Gumball::at_bounds_centre`, taking `pick::Aabb`)
- [ ] Draw it and wire it up: nothing consumes `HandleShape` yet, so the widget
      is complete and invisible. That is `4.1`, which must follow `2.1` because
      both own `renderer.rs`

### Phase 5 — Named CPlanes

- [x] `crate/src/cplane.rs` — `CPlane { origin, x_axis, y_axis }`,
      `from_three_points`, `from_normal` using Rhino's arbitrary-axis algorithm
      (stable X when normal ~= +/-Z), `to_world`/`from_world`, `elevate`
- [ ] Commands: `CPlane World/3Point/Object/Elevation/Named`
- [ ] Unify with `model::Level` — the architectural payoff
- [ ] Grid follows the CPlane: transform the ground quad, which already occupies
      object slot 0 (`crate/src/renderer.rs#fn new`)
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
   loop and probably fine". It does not end in a loop; `scripts/task.sh#cmd_mine()` was the same
   terminal conditional. It was latent only because `mine` had only ever been run
   with zero claims, where `any=0` makes the test *true*. Reproduced live: with
   `TOOL-1` claimed, `mine` exited 1.
2. **`set -e` aborts at the call site, not the conditional.** The `[[ ]]` inside
   an `&&` list is exempt from `set -e`, so the function body completes; the
   `cmd_done "$@"` call in the `case` is a plain simple command, so *that* is
   what trips `-e`. Harmless here only because the conditional was last and the
   done-marker is written earlier, in `scripts/task.sh#cmd_done()` — no state was lost. Had any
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
- `crate/src/renderer.rs#pub fn render` — `render(&mut self, …, camera: &OrbitCamera)`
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

`scripts/task.sh#awk_lint_body()` was `log="$(mktemp -t aurora-verify)"`. GNU `mktemp`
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

**One queue, three kinds of thing.** The `open` rows are not a homogeneous
backlog, and this is what the drain has to account for (D13): some are
*shapeable work* (`IDEA-8`, `-15`, `-18`), some are *documentation rot* that gets
worse while it waits (`IDEA-13`, `-26`), and some are *design questions no agent
may answer* (`IDEA-6`, `-11`, `-17`, `-22`, `-25`, with `-14` and `-23` since
answered). Examples as of 2026-08-06 — the kinds are stable, the row numbers are
not.

**The kind does not decide promotability; a definition of done does.** An earlier
draft of this paragraph said only the first kind could ever be promoted, and the
file falsifies it in both directions. Documentation rot *is* promotable when the
durable form is a **check** rather than a repair — that is exactly `TOOL-8`,
promoted from `IDEA-24` because the queue's depth was "remembered, not measured",
and it is what both live options under `IDEA-26` would be for `PLAN.md`'s
citations. And a first-kind row is *not* automatically promotable: `IDEA-10`
(seeded random sweeps) was rejected precisely because "likely pays off" is not a
definition of done and its two named targets were already done. So ask of a row
whether someone could finish it and know they had — not which of the three boxes
it falls in.

The `decide` status exists so the third kind leaves the
queue without being falsely rejected, and so it is put in front of the user
repeatedly rather than sinking. When the user answers, the row becomes `settled`
with a decision-log citation (D15) — or `promoted`, if the answer needs work.
`IDEA-14` and `IDEA-23` are the first two through that exit (`D16`, `D17`), and
both closed with **no code change at all**, which is the outcome to expect when
the answer is "whatever is future-proof": D12 usually resolves to *leave the room
you already left*.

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

The pass, once per session. **Triage is batch; promotion is not** (D13):

1. `./scripts/task.sh claim RECUR-IDEAS <you>`.
2. Walk the `open` rows **from the top**, in file order. Not your favourite one;
   the order is the decision that was already made. Walk the **whole** list doing
   only the cheap outcomes, and do the single promotion **last**, after the walk
   (D14) — a promotion taken on the way down ends the pass at whatever row it
   reached, and since the top row is the likeliest candidate that turns a batch
   triage back into the one-row drain D13 exists to fix.
3. Each row gets one of four outcomes **or stays `open`** — surviving triage is a
   result, and with one promotion available a forced verdict on every row means
   rejecting live ideas to comply (D14). Three outcomes are cheap and
   **uncapped** — do as many as the pass warrants:
   - **Reject** (cheap). Set `rejected` with a one-line reason in the outcome
     column. A rejection is a real result: it stops the idea being re-raised every
     quarter. No `PLAN.md` section, unless the reasoning is worth keeping — then
     one paragraph in the session log, as `IDEA-9`'s rejection did.
   - **Decide** (cheap). Set `decide` when the row is a **question only the user
     can answer** — a design call with no owner, a scope call on the process. It
     leaves the `open` queue, so it stops blocking rows behind it, and every later
     pass **re-reports all `decide` rows to the user** so it cannot go quiet.
     Write the question, and the options you can see, into the outcome column.
     This is not a polite rejection: the row is live, it is just not an agent's
     call. `IDEA-11`, `-14`, `-17`, `-22`, `-23`, `-25` are the founding examples.
   - **Settled** (cheap, D15). How a `decide` row **leaves** once the user has
     answered. Record the answer as a decision-log entry, set the row `settled`,
     and cite that `D<n>` in the outcome column. The rule lives in the decision
     log, never in the column — a one-liner cannot hold a design decision. Not
     re-reported afterwards, and not `rejected`: the idea was answered, not
     dismissed. If the answer needs work, the row is a **promotion** instead and
     the cap applies. Transcribing is uncapped because it is a read and two column
     edits; the user did the design, not you. Verify the answer's premises against
     the code before writing it down — `D16` and `D17` both came out different
     from the shape the question implied, because `cplane.rs` and `carrier.rs`
     already contained the answer.
   - **Merge** (cheap). Two rows describing one thing: `rejected` on the later,
     outcome `duplicate of IDEA-<n>`. Fold any detail the survivor lacks into it.
   - **Promote** (expensive) — **at most one per pass, and it ends the pass.**
      Do it after the walk, on the topmost row that survived triage and warrants
      it. Write a real row per the `task-proposal` skill: id, wave, deps,
      non-overlapping `files`, and a `PLAN.md` section with evidence, definition of
      done, and ownership boundaries. Set the idea's status to `promoted` and its
      outcome to the new task id. Then stop — the cap exists for the same context
      reason as one-task-per-session, since a second promotion is designed from the
      residue of the first.
4. **Do not implement the idea.** The output of this task is a row, not code.
   That boundary is what stops a standing task becoming an unbounded work
   generator. The uncapped outcomes are cheap *because* they are reads and column
   edits; if one starts wanting a design section, it is a promotion, and the cap
   applies.
5. Report: what you rejected, the one thing you promoted, and the queue report
   `AGENTS.md` requires of **every** session ("Report the queue, every session",
   D18) — which for a pass means **all** `decide` rows with their questions, not
   only the ones this pass created. Until 2026-08-06 this step said "what *became*
   `decide`", contradicting the "re-reports all" bullet thirty lines above, and the
   narrower reading is how the list reached eight with two ever answered. Do not
   restate `AGENTS.md`'s rule here; cite it.
6. `./scripts/task.sh release RECUR-IDEAS`, report, end the session.

**Do not promote an idea in the session that raised it.** The point of the queue
is that a second reader, with clean context, decides whether it deserves a row.
The cheap outcomes are subject to the same rule — do not reject your own row
either; being unable to defend it later is not evidence it was wrong.

**Why the cheap outcomes are uncapped.** Before D13 every outcome cost one pass,
so the drain was one idea per session against an intake of ~1.4 per implementation
session. Keeping the queue flat would have required 58% of all agent sessions to
be triage. Uncapping the outcomes that need no design work makes a pass's cost
proportional to what it actually decides, and leaves the expensive path — the one
that puts a claimable row in front of the next agent — deliberately narrow.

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
  worktree per agent). The right answer at 4+ agents, and **deferred by D28**:
  the trigger is now a *fourth concurrent agent*, not the first commit. Both
  forms need completed work to be committed, which it now is — that condition
  fired without settling anything, which is why D28 replaced it. For per-agent
  worktrees, claims must move out of the gitignored `.aurora/claims/` to a path
  shared by all worktrees, e.g.
  `$(git rev-parse --git-common-dir)/aurora-claims/`, or two worktrees will
  claim the same task without seeing each other.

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

**1. The `fmt` remedy text is actively harmful.** `scripts/task.sh#awk_lint_body()` prints:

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
`crate/src/command/parser.rs` defers CPlane resolution to `cplane.rs`, and the call is
`cplane.to_world(DVec3::new(x, y, z))` — a 2-D input is `z = 0`, which is a point
*on* the plane, not on world XY. Two things `1.1` should not re-derive: the
active CPlane is a plain `CPlane` value with `Default` = `CPlane::world()`, which
is exactly what `Frame::Cplane` means before any plane is set, so the "no CPlane
yet" case needs no `Option`; and `1.1` owns only `session.rs`, so the active
plane lives in session state — nothing on the board puts a CPlane on `Document`,
and adding one would reach into `0.6`'s files. `Frame::World` bypasses the frame
entirely rather than resolving against `CPlane::world()`, so the two paths stay
distinguishable once a plane *is* set.

### 1.1 — modal session state machine (done 2026-08-06)

The rules are in the `session.rs` module docs; what belongs here is the shape of
the seam every later phase has to drive, and what was refused.

**The session does not run commands, and that is the whole design.**
`CommandSpec` is data only, so a command's behaviour is not reachable from
`session.rs` and no place to put one was invented. Instead the session is a
coroutine driven from outside:

```text
handle(Input("Line"))  -> Started(id)      caller: ask(Prompt::point("Start"))
handle(Input("0,0"))   -> Answered(Point)  caller: ask(Prompt::point("End"))
handle(Input("r5,0"))  -> Answered(Point)  caller: finish()
```

`Session` owns modality, input resolution and the prompt text; the caller — the
Phase 3 tools, and `wasm_api` above them — owns the geometry and the `Document`.
That is what makes 42 tests possible with no `Document`, no renderer and no
browser, and it is why `Session::new` takes only a `Registry`. **A Phase 3 tool
is a function that consumes `Reply` and calls `ask`/`finish`; it is not a variant
of anything in here.**

**`Mode` gained a fifth state, `Running`, that the task title did not name.** A
command between `Started` and its first `ask` has no pending prompt, and so does
a command that asks nothing at all (`SelAll`). Both are the same state and it is
real, not transient — so it is named rather than papered over by reporting `Idle`
while a command is live. `Mode` is *derived* from the active command and its
prompt on every call, never stored, so it cannot fall out of step; a mutation
that made `mode()` ignore the pending prompt was caught by the tests.

**Answers are world-space f64 and frame-free.** `Answer::Point(DVec3)` is already
resolved, so no consumer downstream ever sees `Frame` or `Origin` again — the
four-case table is in the `resolve_point` doc comment. Two of the four cases are
worth knowing here:

- **`Frame::World` bypasses the plane** rather than resolving against
  `CPlane::world()`, exactly as `1.0` asked, so `w1,2` and `1,2` stay
  distinguishable once a plane is set.
- **A relative CPlane delta goes through `to_world_transform().transform_vector3`**
  — the rotation without the translation. `to_world(v) - origin()` is the same
  vector in exact arithmetic but loses precision at site scale, where the origin
  is large and the delta is not. A test pins the property directly: moving the
  plane's origin by 1e4 m must not move a relative point.

**Polar input is not a separate code path.** A distance and an angle are a point
in the frame's own XY plane, so `resolve_polar` computes the components and calls
`resolve_point`; `z = 0` means "on the frame's plane" for both, and there is one
place where frames are applied rather than two that can drift.

**Three inputs are refused and reserved (D12), each because the state it needs
does not exist yet:**

- **`<45`, an angle with no distance.** `1.0` correctly calls this a valid
  partial input — angle locked, length dragged — but the length comes off a
  cursor this layer cannot see. Phase 3's direction lock is where it starts
  meaning something.
- **A bare number at a point prompt.** Same reason: a length along a locked
  direction, and there is no direction yet.
- **A command name typed while another command runs.** Rhino nests commands; that
  needs a session stack, and a stack that has to unwind correctly is not
  something to bolt onto an untested machine. `SessionError::Unexpected` says so
  today, and turning that into a nested run is backwards-compatible.

**Option values stay `String`s.** Reading `Height=3.2` as a number needs the
option's *type*, and `CommandSpec` is a list of names — widening it is `1.0`'s
file, not this task's. Typed accessors later take nothing away. Abbreviations
resolve through `Registry::resolve_option` and are stored **canonically**, so a
command never has to recognise `he` and `Height` as the same thing, and last
write wins so `Height=3 Height=4` is one record.

**Rejection never changes the mode.** A refused input leaves the user answering
the same question, with the reason in `PromptState::error` — that is a property
test over 19 inputs × 3 prompt kinds, not three examples, and it also asserts no
refusal is silent. `last_command` is set when a command *starts*, not when it
finishes, so Enter repeats a command that was cancelled with Escape; that is
Rhino's behaviour and it fell out of one line.

**The `1.2` seam is still open, and `1.1` landing first did not close it.**
`Session::finish` is documented as the undo hook — one completed command is one
undo record — but `history.rs` is still an empty stub, so there is no call to
write. The integration is one line inside `finish`, and it needs an owner who
holds both files.

**Tests were mutation-checked**, per the standard `0.1` and `0.2` set: 14
deliberate mutations (sin/cos swapped, radians read as degrees, canonical option
key replaced by the typed one, prompt not consumed on answer, `NoLastPoint`
silently defaulting to the origin, rejection made silent, and eight more) — all
14 caught. One real defect surfaced while writing them: a one-sided
`length() - 5.0 < 1e-12` assertion that no mutation could fail.

### 1.2 — undo/redo, and the seam it leaves open

Ring buffer of coarse `Document` snapshots, one record per *completed* command
(Rhino semantics), so it depends on `0.6` for `Document` and nothing else.

**The seam is resolved by the first of the two options the previous note offered:
one agent gets both files.** Amended 2026-08-06 by `1.1`, which landed first and
so could not wire anything. `1.2`'s row now reads `deps 0.6,1.1` and
`files crate/src/command/history.rs,crate/src/command/session.rs`, and moved to
wave 3 because a wave-3 dep outranks its old band. No third row: an integration
task owning both files would be a second row against `session.rs`, which is two
agents queueing for one lock, and the wiring is one call.

**The evidence, and what "wire it" means.** `Session::finish` (`session.rs`) is
the single place a command ends normally — `Reply::Completed` is returned from
nowhere else — and its doc comment says so and says why the call is missing. It is
the only edit `1.2` needs in `session.rs`; `Session::cancel` is **not** a second
hook, because a cancelled command produced no change to record.

**What done looks like:** a completed command pushes exactly one record, a
cancelled one pushes none, undo restores the previous `Document` by whole-document
assignment (the `0.6` deletion-cascade entry is why this is a ring of clones and
not a command-inverse scheme), and the ring is capped with the oldest record
dropped. Test the invariants, not the container: *n* commands then *n* undos
returns the document to its start state and is `PartialEq` to it; undo past the
cap is refused rather than wrong.

**What it must not do:**

- **Do not put the `Document` in `Session`.** `1.1` deliberately kept it out —
  that is what makes the session testable with no model — so the snapshot has to
  be handed in at the `finish` call, not read off session state.
- **Do not widen the seam into `Reply`.** Adding a history variant would make
  every existing `match` on `Reply` in future tools carry a case that is not
  theirs. `Reply::Completed(id)` already tells the caller everything.
- **`Mode`, `PromptState` and the resolution rules are not `1.2`'s to change**,
  even though it owns the file. Its 42 tests are the contract; if one has to
  change, that is a decision for this log, not a quiet edit.

### 3.0 — object snaps

Depends on `0.4` for topology (candidates must come from real `Vertex`/`Edge`
/`Arc` geometry, not sampled off a mesh) and on `0.7` for
`pixels_per_metre_at`, since ranking is in *pixel* distance. The ranking rule is
Rhino's: snap-kind priority first, then pixel distance, so `End` beats `Near` at
equal distance. The stub at `crate/src/snap.rs` was created by `SETUP-1` and had
no owner until now.

### TOOL-12 — make invariant 1 a test (filed 2026-08-06, user-directed)

**The evidence, and it is a live violation.** `crate/src/camera.rs#enum Projection` and `crate/src/camera.rs#enum StandardView`
carry `#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]`
on `Projection` and `StandardView`. Invariant 1 names `camera.rs` explicitly as a
module that "carr[ies] NO `wgpu` / `wasm-bindgen` / `web-sys` dependency", and
`crate/src/camera.rs` says of itself "Pure math: no `wgpu` or DOM dependency". Both are
false on the wasm32 target.

**Why no existing check sees it.** Measured this session:

- On the host the GPU stack is **not in the dependency graph at all** —
  `cargo tree --edges normal` matches `wgpu`/`wasm-bindgen` zero times — so
  `cargo test` compiles the attribute out and cannot notice.
- `cargo check --target wasm32-unknown-unknown` *does* compile it, and it is
  legal there, so the wasm leg passes too.
- All four legs of `task.sh done` therefore pass on a file that contradicts the
  invariant. This is the same shape as the `TOOL-6` shader typo: green gate,
  broken rule.

**What done looks like.** `crate/tests/purity.rs` fails when any file under
`crate/src` other than `renderer.rs`, `scene.rs` and `wasm_api.rs` names `wgpu`,
`wasm_bindgen`/`wasm-bindgen` or `web_sys`/`web-sys` **in any form** — `use`,
path-qualified call, `cfg_attr` attribute, or derive — with prose in doc comments
excluded, since four modules legitimately *discuss* the boundary
(`crate/src/geometry/mod.rs`, `crate/src/kernel/mod.rs`, `crate/src/camera.rs`, `crate/src/command/session.rs`).
It must name the offending file and line, and its own test must fail if the
allow-list is emptied.

**What it must not do.**

- **Do not fix `camera.rs`.** This row owns one new file. The violation is
  `SETUP-3`'s to resolve, and the fix is contested (see below), so a test row
  that silently changed the API would be making that decision by stealth. Land
  the test `#[ignore]`d with the violation named in the ignore reason, or assert
  the *known* violation explicitly so the count can only go down — the row's
  claimer picks, and says which in `PLAN.md`.
- **No new dependencies.** Reading `src/**/*.rs` with `std::fs` and matching
  strings is the whole job. `syn` would be a parser for a grep.
- Do not add a `[[test]]` section: files in `crate/tests/` are auto-discovered,
  which is why this row does not own `crate/Cargo.toml` and therefore does not
  queue behind `TOOL-6`.

**Its relationship to `SETUP-3`.** This is the *detector*, available now;
`SETUP-3` is the structural fix, in wave 8. `SETUP-3` must **update** this test,
not delete it: once the kernel is its own crate the manifest enforces the
dependency half, but nothing stops a `cfg_attr` on a re-exported type, and the
allow-list becomes "the wasm crate" instead of three filenames.

### TOOL-11 — scope `done`'s gate to the task's own files (D23, 2026-08-06)

**The rule is D23**; this row implements it. Read that entry first — it records
why both simpler answers were refused, and the npm `shellcheck` measurement, so
that neither is re-proposed here.

**What done looks like.**

1. `done` runs the four Rust legs for every task, unchanged.
2. It additionally runs `shellcheck` on the task's own `scripts/*.sh` **and**
   `scripts/task_selftest.sh` when the finishing row's `files` contain a `.sh`,
   and `pnpm typecheck` when they contain a `.svelte`, `.ts` or `tsconfig*`.
3. A pure-Rust task's output is byte-identical to today's: no Node, no
   `node_modules`, no `pkg/`, ~1 s.
4. When a required tool is absent, `done` **refuses** and prints the sanctioned
   install command (`brew install shellcheck` on macOS, `apt-get install
   shellcheck` on Linux) — never `SKIPPED`, and never an npm package (D22, D23).
5. `task_selftest.sh` gains cases for both directions: a synthetic Rust-only row
   must not invoke the shell leg, and a synthetic row owning a `.sh` must fail
   when that script is broken. The selftest already builds a synthetic graph and
   crate in a sandbox, so this is a new case, not new machinery.

**What it must not do.**

- **Do not make the Rust legs depend on Node.** That is the boundary D23 turns
  on, and `.github/workflows/ci.yml#is deliberately absent` is the precedent.
- Do not read the task's *diff* to decide which legs to run. The `files` column
  is the declared ownership and is what `claim` printed; a diff-driven gate would
  silently change behaviour when an agent edited less than it claimed.
- Do not fetch a tool. D22 is absolute, and D23 records the measurement for the
  one package that looks like an exception.

**Note on `typecheck`'s cost, so it is not a surprise:** it needs
`pnpm install` **and** `pnpm build:wasm:dev`, because `bridge.ts` imports
`../../../pkg` and `tsconfig.app.json` includes `pkg/*.d.ts` — `.github/workflows/ci.yml#Build the WASM package`
explains exactly this. That is ~1-2 minutes, paid only by a task that owns a
front-end file.

### SETUP-3 — split the crate: a kernel whose manifest cannot reach the GPU (2026-08-06, user-directed)

**Filed at the user's direction after a `4.0` follow-up discussion**, not promoted
from an idea, so nothing in `ideas.tsv` corresponds to it. It is the third
`SETUP-*` row for the reason the first two exist: a whole-tree structural change
that every other row must not be mid-flight during, and the only row permitted to
re-open `crate/src/lib.rs`, which `SETUP-1` closed. **Single agent, idle board,
like `GATE`.**

**The goal.** A Cargo workspace with two members: a pure `aurora-kernel` whose
`Cargo.toml` does not name `wgpu`, `wasm-bindgen`, `web-sys` or `js-sys` **at
all**, and a thin `aurora-wasm` holding `renderer.rs`, `scene.rs`, `wasm_api.rs`
and the WGSL, depending on the kernel. That makes invariant 1 a **compile error**
rather than a convention, and it makes "the API" a named artifact instead of a
habit.

**The honest scope of the win, because it was overstated once already in
discussion.** Invariant 1 is *already* compiler-enforced in the direction that
matters most: the GPU stack is target-gated in `crate/Cargo.toml`, so on the host
it is not in the dependency graph at all (`cargo tree --edges normal` → zero
matches) and a pure module cannot `use wgpu` and still compile. What the split
adds is narrower and specific:

1. It closes the `cfg`-gated hole, which is **not hypothetical**:
   `camera.rs:21,30` reaches `wasm_bindgen` under `cfg_attr(target_arch)` today,
   invisible to every leg of `done` (see `TOOL-12`).
2. It makes the kernel independently consumable — a CLI, a headless geometry
   service, a native viewer — without dragging the bindings.
3. It gives the JS surface one crate to own, which is what makes
   `src/lib/aurora/bridge.ts` being the sole import site (measured: exactly one
   file imports `pkg/`) a *structural* fact rather than a coincidence.

**The `camera.rs` decision this row must make and record.** The repo already has
the right pattern and uses it once: `crate/src/command/session.rs` and `crate/src/command/session.rs#struct CommandOption` state that
`PromptState`'s `wasm_bindgen` mirror lives in `wasm_api.rs` as a field-by-field
copy, precisely so the pure module stays pure. `camera.rs` does the opposite.
Either (a) move the two enums' JS-visible mirrors into the wasm crate, following
`session.rs`, and keep the kernel enums plain — note `bridge.ts` re-exports
`Projection` and `StandardView`, so the mirror must land in the same commit or
the front end breaks; or (b) amend invariant 1 in `AGENTS.md` to permit
`cfg_attr`-gated `wasm_bindgen` on plain data enums, and say so. **(a) is the
default**, because it is the pattern already in the tree; (b) requires a decision
entry. What is not acceptable is leaving the invariant and the code disagreeing
with nothing detecting it, which is the state this row inherits.

**Why the file list is this wide, and why the row sits in wave 8.** Splitting the
crate rewires every path that names the manifest: `package.json`'s
`wasm-pack build crate`, `ci.yml`'s `--manifest-path crate/Cargo.toml` in two
jobs, and `scripts/task.sh#cmd_done()`, where `manifest="$ROOT/crate/Cargo.toml"` is the
value all four verification legs use. It also moves the three gated files that
`2.1`, `2.3`, `4.1` and `0.7a` own, and the tests `0.7a`, `0.8a` and `TOOL-6`
own. Every one of those is a real file lock, which is why the deps are
`4.1,0.7a,0.8a,TOOL-11,TOOL-13,TOOL-6,TOOL-12` and `task.sh lint` reports the
graph clean with them (`TOOL-13` added 2026-08-06 when it was promoted — it owns
`scripts/task.sh` too, and the two are otherwise unordered). **Do not reduce the deps to make it claimable sooner** — the cost of
this row is dominated by whether those files are quiet, not by the move itself.

**The cheaper alternative the claimer must consciously reject.** `TOOL-12` alone
catches the entire violation class today, in one new file, with no dependencies
and no build rewiring. If the only motivation left when this row comes up is
"invariant 1 should be enforced", `TOOL-12` has already done that and this row
should be released rather than done. Claim it for reasons 2 and 3 above — a
second consumer of the kernel, or a genuinely versioned API surface — and say
which in the session log.

### 4.1 — draw the gumball and wire it up (filed by `4.0`, 2026-08-06)

**The evidence.** `4.0` landed the whole widget and **nothing consumes it**.
`gumball.rs` hands out `HandleShape` (per-handle stroke polylines, one filled quad
for the planar handles, one marker point for the scale handles), `Gumball::hit_test`
resolves a pointer ray to a handle, and `Drag::delta_from_ray` / `Drag::transform`
turn pointer motion into a `DAffine3`. There is no caller for any of it: no draw,
no pointer plumbing, no selection to attach it to. Drawing needs `renderer.rs` and
the overlay line pipeline `0.8` built; `4.0` owned neither.

**What done looks like.** Selecting an object shows a gumball at its bounds
centre, oriented to the current CPlane, at a constant size on screen while
orbiting and zooming in both projections; dragging an arrow moves the object,
an arc turns it, a marker stretches it, a quad slides it in plane; releasing
leaves the object where it was dragged and the widget re-centred on it.

**What it must not do.**

- **No geometry, hit testing or drag math in `renderer.rs` or JS.** All four exist
  in `gumball.rs` and are tested there (invariant 6, D1). This row is plumbing:
  build a `Gumball`, ask it for shapes, feed them to the overlay, forward pointer
  rays, apply the transform.
- **Take the screen scale from `Gumball::world_per_pixel` and pass it whole.**
  Handing per-point scales, or recomputing a scale per handle, breaks the one
  invariant `4.0` exists to hold — see its session-log entry.
- **`None` from `world_per_pixel` means draw no widget**, not draw it at some
  fallback size: the origin is at or behind the eye.
- **Convert the click radius, do not change the hit test.**
  `DEFAULT_PICK_RADIUS_PX` is the input-device budget and is a `hit_test`
  argument for that reason.
- Everything the renderer receives is in **render space** (`GATE`), so the
  gumball's world-space output needs the origin offset applied on the way in,
  exactly as placements do.

**Why it waits on `2.3`.** Not a semantic dependency — a file lock. `GATE`, `2.1`,
`2.3`, `0.7a` and this row all own `renderer.rs`, and `task.sh lint` requires
overlapping rows to be ordered by a dependency path. `2.3` is the last of them, so
this row sits behind it. If the board reshuffles, the edge to keep is "after
whichever row owns `renderer.rs` last", not "after object visibility".

**The extension it leaves room for (D12).** The remaining Phase 4 checklist items
are all callers of what `4.0` already exposes and should stay that way: numeric
entry mid-drag builds a `DragDelta` and calls `Drag::transform` (the pointer path
and the typed path must not diverge), Alt-drag copy applies the same transform to
a duplicate, and "align to Object / CPlane / World" is `Gumball::align_to` with a
different `CPlane`. If this row finds itself adding a second way to compute any of
those, that is the signal it has drifted out of plumbing.

### 2.1 — stable object handles (promoted from `IDEA-1`, 2026-08-05)

`Scene::add_object` returns `self.objects.len() - 1` (`crate/src/scene.rs#fn add_object`) and
`add_mesh` does the same (`crate/src/scene.rs#fn add_mesh`). Both are raw `Vec` indices, so the
first `remove` silently re-points every handle after it. That is a direct
contradiction of **invariant 7**, and Phase 2 is the point at which it stops
being theoretical: `Delete` is on the Phase 2 command list, and selection sets
and undo records both have to survive it.

**The arena already exists — do not write a second one.** `0.6` landed a generic
generational `Arena<T>` in `model/store.rs`, exported as `model::Arena`
(`crate/src/model/mod.rs#pub use store::Arena`), with `insert` / `get` / `remove` / `contains` / `iter` /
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
a five-line change.** `crate/src/renderer.rs#let slot = (i as u64 + FIRST_OBJECT_SLOT)` writes per-object uniforms at
`(i + FIRST_OBJECT_SLOT) * object_stride` from `enumerate()`, and `crate/src/renderer.rs#scene.objects.iter().enumerate()` walks the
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

**Amended 2026-08-06 by `GATE`, which has now rewritten both of the files this row
inherits.** Four things changed under it:

- **The dense slot mapping moved, so re-read `renderer.rs` rather than the line
  numbers above.** Two leading uniform slots are reserved — `GROUND_SLOT = 0` and
  `OVERLAY_SLOT = 1` — and scene objects start at `FIRST_OBJECT_SLOT = 2`. The
  overlay slot exists because the ground's placement is no longer the identity
  (it carries `-offset`), so sharing it would have translated every overlay line.
  Whatever this row decides about sparse arena ids has to keep those two.
- **Object ids handed to JavaScript now survive a full scene rebuild, but only by
  convention.** When the render origin moves, `App::sync_scene` clears
  `scene.objects` *and* `scene.meshes` and rebuilds from `App::solids` in order, so
  index `i` lands back on index `i`. That is precisely the fragile arrangement this
  row exists to delete — and the rebuild is also why `ObjectId` has to be stable
  across it, not merely across a `remove`.
- **`Scene` needs a real replace/remove API and does not have one.** `GATE` cleared
  the two `pub` fields directly (`scene.objects.clear()`, `scene.meshes.clear()`)
  because `clear_objects` leaves the meshes behind and appending instead would leak
  a vertex and an index buffer per rebuild. Giving `Scene` that operation belongs
  here, with the id space.
- **A `Scene` object's `transform` is a render-space placement now.** The doc
  comment on `Object` still says "where an object sits is a model coordinate",
  which was true when every mesh was model-local. Today every object is a
  tessellated solid whose vertices already carry the offset, so its placement is
  the identity and the contradiction is dormant; the first *placed instance*
  (`Element::placement`) wakes it. Decide which space `Object::transform` is in and
  say so in the type, not only in the comment — `0.7a` moves the folding into
  `Globals::new`, which is the other half of that decision.

**Not in scope:** `IDEA-2` (`add_mesh` drops `MeshData`, so nothing can be
raycast) and `IDEA-3` (object attributes) are the other two `scene.rs` rows on
the idea list. They are deliberately *not* folded in — but they touch this file,
so when they are promoted they must be sequenced behind `2.1` by a dep edge, not
given overlapping `files` columns. `IDEA-4` exists because `TOOL-1` and `TOOL-3`
both claimed `scripts/task.sh` with no edge between them and nobody noticed for
days; do not repeat it here.

### 2.2 — CPU pick geometry and `Scene::raycast` (promoted from `IDEA-2`, 2026-08-05)

`GpuMesh::upload` (`crate/src/scene.rs#fn upload`) keeps three buffers, an index count and an
f32 local bounds box; the `&MeshData` it was handed is dropped at the end of
`Scene::add_mesh` (`crate/src/scene.rs#fn add_mesh`), and `crate/src/wasm_api.rs#fn start` is the only caller,
which owns its `MeshData` for exactly that statement. Reading it back is not an
option: both buffers are created with `VERTEX` / `INDEX` usage only
(`scene.rs:36,41`), so a readback needs `COPY_SRC`, a staging buffer and an async
map — per frame, across the JS boundary, against invariant 6. `2.0` landed
`ray_triangle` / `ray_aabb` / `Aabb` and they have no geometry to run against.

**Put the raycast in `pick.rs`, not in `scene.rs`.** `scene.rs` is
`#[cfg(target_arch = "wasm32")]` (`crate/src/lib.rs#mod renderer`), so anything written there is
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

**The render offset is not constant, so do not build on it.** `crate/src/pick.rs` says
the caller adds the model-origin offset back when widening triangles, which
presumes retained geometry is render-space. `0.5b`'s offset is *derived* and can
change (see that section), so retaining render-space geometry means retaining the
offset it was built under and invalidating on change. Retaining **model-space**
positions instead removes the problem outright — picking then never sees the
offset — and is the option to take unless something forces otherwise.

**Related, still open on the idea list:** `IDEA-8` (per-object world AABB) is
this task's broad phase — the 8-corner widening it describes already exists
inline at `crate/src/scene.rs#fn bounds` for camera framing. Whoever takes `2.2` will need it
per object; `RECUR-IDEAS` should judge `IDEA-8` against what `2.2` actually
lands rather than promoting it blind.

### 2.3 — object visibility as document state (promoted from `IDEA-3`, 2026-08-05)

`IDEA-3` reads "`Object` (`crate/src/scene.rs#struct Object`) has no id, name, layer or visibility".
Four fields, and reading the code they turn out to have **four different homes** —
which is the whole content of this row, because the obvious action (add four
fields to `scene::Object`) is wrong for three of them.

- **`id`** is already task `2.1`. Not in scope here.
- **`name` is not missing.** `model::Element` has carried one since `0.6`
  (`crate/src/model/element.rs#struct Element`, with `name()` / `set_name()` at `crate/src/model/element.rs#pub fn name` and a test pinning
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
   (`crate/src/lib.rs#mod uniforms`). State stored there is invisible to `cargo test` — the host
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

- the per-object uniform write and the draw loop (`crate/src/renderer.rs#fn ensure_object_capacity` and
  `crate/src/renderer.rs#scene.objects.iter().enumerate()` — note both walk `scene.objects` twice, so a filter applied to one
  and not the other misaligns every dynamic offset after the first hidden
  object);
- `2.2`'s raycast loop over objects in `scene.rs`;
- `Scene::bounds` (`crate/src/scene.rs#fn bounds`), whose only consumer is
  `OrbitCamera::fit_bounds` via `crate/src/wasm_api.rs#fn sync_scene`.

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
  (`crate/src/camera.rs#fn fit_bounds_handles_degenerate_box`). Framing a degenerate box at the origin is the wrong answer,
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

**Landed 2026-08-06 as `substorm`.** The brief below is kept as written; what
actually shipped, and the five things a caller has to know, are in the Session log
entry of the same date. The entry point is
`kernel::ops::extrude::extrude(&mut Topology, &Profile, sweep, FeatureId, &Tolerance)`.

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

**Evidence.** `crate/src/model/element.rs#pub const fn solid` stores the solid as a raw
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

### Wave 2.5 — the four rows D25 puts before Phase 3

`0.3a`, `0.6b`, `0.6c`, `0.6d`. **Read D25 first**; these are its implementation
and none of them makes sense without it. Two things are true of all four:

- **They leave room, they do not build the layer.** The parametric engine —
  element types, material layer sets, regeneration, wall joins — is Phase 7. A
  row here that starts growing one has exceeded D25, and that is the signal to
  stop and report, not to keep going.
- **They are ordered `0.6b -> 0.6c -> 0.6d` because all three own
  `element.rs`**, not because the work is genuinely sequential. `0.3a` is
  independent of the three and is the one to do first if only one gets done.

#### 0.3a — `PersistentName` gains a resolver

**Evidence.** `crate/src/kernel/topo/id.rs#pub struct PersistentName` is a
complete, canonical, `Copy` naming scheme, and **nothing in `crate/src` maps a
name back to a live handle.** The proof is in its own test suite:
`crate/src/kernel/topo/id.rs#fn a_name_survives_a_regeneration_that_moves_the_arena_slot`
builds a `HashMap` by hand to demonstrate the property. So the repo has a
persistent-naming *type* and not a persistent-naming *mechanism*, and every
consumer named for it — Phase 6 booleans, D25's regeneration, D25's annotation —
needs the mechanism.

**Done looks like:** a `NameIndex` built from a `&Topology` that answers
`PersistentName -> Option<EntityId>` for every named entity kind (`Body`, `Face`,
`Edge`, `Vertex` — `Loop` and `Shell` carry no name, deliberately), plus a test
that a rebuild which moves every arena slot leaves every lookup answering the
same entity. Build it from the arenas, not incrementally: a stale incremental
index is the failure mode the whole scheme exists to avoid.

**It must not** touch `crate/src/kernel/topo/id.rs` — that file is `SETUP-2`'s and
its public API is frozen (D10). A new module plus its `mod.rs` registration is the
whole footprint. It must not add a back-reference to any entity: `entity.rs` states
that every reference points downward and this row does not reopen that.

**D12 — the extension is a non-generic name.** Today an edge name is
`Edge([FaceRole; 2])`, so the index's key type is `Copy` and the map can be a
`BTreeMap`. If the arity decision (`IDEA-54`) widens `NameRole`, the *key* changes
and the index does not, so keep the container generic over the key rather than
assuming 32 bytes.

#### 0.6b — `Element` gains `Provenance`

**Evidence.** `crate/src/model/element.rs#pub fn set_solid` is a plain public
setter and `crate/src/model/element.rs#fn attaching_geometry_leaves_the_semantics_untouched`
pins that attaching geometry is free. That is exactly right for authored geometry
and exactly wrong for derived: a regenerated solid is replaced wholesale, so
nothing may hand-edit it and expect the edit to survive. Today the model cannot
tell the two apart, and D25 makes the distinction the product's central one.

**Done looks like:** `Provenance { Authored, Derived }` on `Element`, defaulting
to `Authored`; a documented rule that `Derived` geometry belongs to regeneration;
and an `explode`-shaped transition `Derived -> Authored` **with no inverse**,
tested. Every element anything creates today is `Authored`, so no behaviour
changes.

**It must not** add an element *type*, a parameter, a material or a regeneration
hook. `Provenance` is a two-variant enum and a rule; if it needs a third variant
to express something, that is Phase 7 arriving early and it should be reported
instead.

**D12 — the extension is Phase 7's element types.** `Provenance::Derived` carries
no payload today on purpose; the type/parameters it will eventually need to name
are additive to the variant, whereas a `bool is_derived` would have to be
replaced.

#### 0.6c — `Element` gains a placement

**Evidence.** `crate/src/model/element.rs#pub struct Element` is seven fields and
none of them is a transform. A parametric element is defined in its own frame and
*placed*, and IFC says the same thing with `IfcLocalPlacement`. The scheduling
argument is D25's: Phase 3's tool list mints elements, so the field added
afterwards is a revisit of all six tools rather than a new field.

**Done looks like:** a placement on `Element` in **model space, f64**
(`DAffine3` or an explicit origin+basis — the choice is the implementer's, but it
must be invertible and must reject a non-finite or mirrored basis the way
`georef.rs` already does for `MapConversion`). Identity by default, so every
existing element is unaffected. Solid coordinates stay where they are: this row
adds a frame, it does not move geometry into it.

**It must not** apply the placement anywhere — no tessellation change, no renderer
change, no `Document` change. Storing the frame is the whole row. Applying it is
Phase 7's, and doing it here would silently move every seeded solid.

**D12 — the extension is instancing.** Two elements sharing one `SolidId` with
different placements is the representation this unlocks; that is why the frame
goes on `Element` and not into the solid's coordinates.

#### 0.6d — `Document` gains a general relation store

**Evidence.** `crate/src/model/document.rs#pub fn void` /
`crate/src/model/document.rs#pub fn unvoid` /
`crate/src/model/document.rs#pub fn openings_of` implement exactly one relation,
stored as two dedicated `Element` fields and maintained through
`crate/src/model/element.rs#pub(super) fn set_host_unchecked` because *"an edge
cannot be maintained from one end"*. The discipline is right and the storage is
single-purpose: D25 names four more relations (hosting, joins, space boundaries,
type-assignment) and IFC names them `IfcRelFillsElement`,
`IfcRelConnectsPathElements`, `IfcRelSpaceBoundary`, `IfcRelDefinesByType`.

**Done looks like:** a typed relation store on `crate/src/model/document.rs#pub struct Document`
that holds `(kind, from, to)` edges with the same both-ends-maintained guarantee;
the voiding relation migrated onto it with **no behaviour change** — `void`,
`unvoid`, `host_of`, `openings_of` and every `VoidError` and `ModelIssue` variant
keep their signatures and their tests; and `Document::validate` reporting a
dangling edge for any relation, not just this one.

**It must not** add the four future relation kinds. One kind, `Voids`, and a store
that can hold more. It must not make relations cyclic-safe by adding a cycle
check: the current design is acyclic *by construction* (an opening cannot host),
and a general store that permits cycles needs that stated, which is a design
question for whoever adds the second kind.

**D12 — the extension is `IfcRelConnectsPathElements`**, the wall-join relation
Phase 7 needs and the one the audit behind D25 identified as how every shipping
BIM tool actually expresses "walls share geometry".

### 0.5b — the render offset: derived, not stored, and applied in two places (done 2026-08-06)

**Shipped as `RenderOrigin` in `crate/src/kernel/tess.rs`, exactly as decided
below.** All three definition-of-done invariants are pinned by tests, the offset is
an argument, and `TessCache::set_origin` is the single place the "a change
invalidates every cached mesh" rule lives. The **camera-and-placement half is
still open and belongs to `GATE`**, whose `files` column already declares
`renderer.rs,wasm_api.rs`. See the `0.5b` session-log entry for what the
implementation decided on top of this section.

D8 already resolved the coordinate architecture and assigned this: "Task `0.6`
owns `MapConversion` / `ProjectedCrs` / `display_unit`; task `0.5b` owns the
render offset." What D8 does **not** settle is where the offset value lives at
run time, and the seam comments left across the crate disagree about who applies
it — `crate/src/kernel/tess.rs` calls itself "the only place the model-origin offset is
applied", while `crate/src/uniforms.rs` describes the camera side folding it into
`view_proj`. Both are right about their half; neither is the whole mechanism.
Settled here so `0.5b` does not have to settle it mid-tessellation.

**The offset is derived at run time and stored nowhere.** No `Document` field:
D8 puts render space outside the stored model, so `model/` stays closed, `0.6`'s
files are not reopened, and `1.2`'s undo snapshots carry nothing new. Survey
coordinates are already handled a level up by `MapConversion` (`crate/src/model/georef.rs#struct MapConversion`),
so this offset exists only to keep f32 near zero — it is a render concern, and
persisting it would make it a model concern.

**It is an explicit parameter to the tessellation entry point, never a global.**
Same shape invariant 4 mandates for `Tolerance`, and here it is forced rather
than stylistic: `kernel/tess.rs` is pure while `renderer.rs` and `scene.rs` are
`#[cfg(target_arch = "wasm32")]` (`crate/src/lib.rs#mod uniforms`), so tess *cannot* read a value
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
looks perfect, while picking is silently wrong everywhere. `crate/src/uniforms.rs`
deliberately takes no offset parameter, stating that the **caller** subtracts it
— so the render half lands in `renderer.rs`, which `0.5b` does not own. See the
ownership split below.

**Consequence for `2.2`, recorded so it is not inherited as a bug:**
`crate/src/pick.rs` assumes the caller adds the offset back when widening triangles to
f64, which presumes retained geometry is render-space. With a *derived* offset
that can change, retained pick geometry must either be stored in model space —
the simpler answer, and then the offset never enters picking at all — or carry
the offset it was built under. `2.2` decides; it must not assume the offset is
constant.

Definition of done, as invariants, all host-testable because `tess.rs` is pure:

- A solid placed at the ±1e4 m model bound tessellates, with the derived offset
  applied, to f32 vertices whose round-trip error is sub-millimetre. Contrast
  `crate/src/uniforms.rs#fn a_degenerate_light_direction_does_not_become_nan`, which today tolerates 1e-2 m precisely because no offset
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
`crate/src/kernel/tess.rs`, `crate/src/uniforms.rs`, `crate/src/geometry/mod.rs#struct OverlayLines`, `crate/src/pick.rs` and
`crate/src/geometry/triangulate.rs` all reference it. If invariant 3 is ever questioned again,
the answer is here and in D8, not a new idea row.

### 0.8a — finish D9: retire `geometry/extrude.rs` (filed by `GATE`, 2026-08-06)

**Evidence.** D9's deletion gate is fully ticked and `GATE` removed the last
*application* caller — `wasm_api.rs` builds every shape through
`kernel::ops::extrude` now. The module is still compiled because
`crate/src/geometry/primitives.rs#use super::extrude::` imports `extrude_polygon` and `extrude_rect` for
`box_solid`, `prism` and `plane`, and `primitives.rs` is not a `GATE` file. So the
f32 mesh builders for *model* geometry are alive with no caller outside their own
tests and `crate/tests/gate.rs`.

**Done looks like:** `geometry/extrude.rs` is gone, along with `box_solid`, `prism`
and `plane`. `ground_quad` **stays** — D9 says so explicitly: it is a render
primitive, and `crate/src/renderer.rs#primitives::ground_quad` is its live caller. `geometry/mod.rs` drops the
`extrude` module declaration. `triangulate.rs` stays untouched (`kernel/tess.rs`
depends on it).

**The part that needs a decision, not just a delete.** `crate/tests/gate.rs`
currently proves "no visible difference" by comparing each B-rep solid against the
f32 builder it replaced — that comparison is the oracle, and this row removes the
other side of it. Replace it with the *numbers* the oracle produces today, as
literals with the derivation written out: volume (analytic, already asserted that
way), triangle count (12 / 20 / 60) and the bounds corners. That keeps the
regression value and loses only the ability to re-derive it, which is what a
retired oracle means. Do not delete the tests.

**It must not** move `box_solid` / `prism` into `kernel/` as part of this row.
D9 wants an *exact* `Arc`-based cylinder there, and `extrude` reserves curved
profile edges rather than chording them (`0.4b`, `0.5c`) — so the replacement needs
a cylindrical `Surface` variant that does not exist. `wasm_api.rs` already builds
its N-gon prism from a polygon profile, so nothing is waiting on it. If a kernel
builder turns out to be needed anyway, that is evidence for a second row, not a
licence to edit `crate/src/kernel/ops`.

**Room left (D12):** nothing here reserves anything — this row removes a
deliberately temporary module whose replacement already exists.

### 0.7a — `Globals` should carry the render origin (filed by `GATE`, 2026-08-06)

**Evidence, in two halves that turn out to be one fix.**

1. `crate/src/shaders/grid.wgsl#fn fs_main` derives its grid lines *and* its red/green world-axis highlight
   from `world_position`, which since `GATE` is a **render**-space position. With a
   non-zero origin the 1 m minor lines still land on model metres (the origin is
   snapped to 1024 m, an integer number of them) but the 10 m major lines slip by
   0.4 m and the axes are drawn at the render origin instead of at model x = 0,
   y = 0. The grid stops meaning what it says.
2. `renderer.rs` composes `camera.view_projection(aspect) *
   translate(+offset)` and `origin.to_render(camera.eye())` inside a
   `#[cfg(target_arch = "wasm32")]` file, so `crate/tests/gate.rs` can only write
   the same formula a second time and check *that*. The gate's central invariant —
   vertices, camera and placements share one origin — is therefore pinned as a rule
   and unobserved as an implementation.

Both are solved by moving the offset one level down, into the module whose entire
job is the f64 -> f32 boundary. `crate/src/uniforms.rs` already predicts this and says
it "needs no signature change here — which is why the offset is not anticipated
with a parameter now"; `GATE` is the evidence that it does need one.

**Done looks like:** `Globals::new` takes a `RenderOrigin` (or the offset) and does
the folding, so `renderer.rs` passes a model-space camera and a value rather than a
composed matrix. `Globals` gains the offset as a `vec4` field — `crate/tests/shaders.rs`
already checks WGSL member offsets against `offset_of!`, so a field added on one
side and not the other fails on the host. `grid.wgsl` adds it back before computing
lines, so a 10 m line and the world axes land on model coordinates at any origin.
`crate/tests/gate.rs` drops its copy of the composition and calls the real one, and
a mutation of the sign or the direction inside `Globals::new` fails a host test.

**It must not** put the offset in a global or read it from anywhere: it stays an
argument (invariant 4's shape, and `0.5b`'s reasoning about why `tess.rs` cannot
read the render side). It must not give the grid its own `Globals` slot via a
dynamic offset — `GATE` weighed that and rejected it: two view-projection matrices
for coplanar geometry is the depth-fighting class `0.8` already paid for with the
`LessEqual` comparison, and it doubles the per-frame upload to fix a 0.4 m line
phase. And it must not change what `mesh.wgsl` or `overlay.wgsl` receive; only the
grid needs the model-space position back.

**Room left (D12):** an offset in `Globals` is what a *shader-side* model-space
query needs in general — the CPlane grid of Phase 5 draws on a plane that is not
z = 0 and will want exactly this, and so will any snap marker drawn procedurally
rather than as overlay geometry.

### 0.5c — refine curved edges, once the render chord budget has an owner

**Evidence.** `kernel/tess.rs` returns `TessError::CurvedEdge` for any edge whose
carrier is not a `Curve::Line`, so an arc-sided face does not render at all. That
is `0.5b`'s deliberate choice — chording it silently would draw a straight line
where the model has a curve, and `Topology::loop_polygon` documents itself as a
*chord* polygon for exactly that reason — but four places in the crate already
assume the refinement exists: `crate/src/kernel/geotrait.rs#trait ParametricCurve` ("curvature is needed for
tessellation refinement (`0.5b`)"), `crate/src/kernel/geom/arc.rs#fn the_tangent_is_perpendicular_to_the_radius`, `crate/src/kernel/geom/line.rs#fn the_midpoint_is_the_average_of_the_endpoints`, and `crate/src/pick.rs#fn front_facing`
and `crate/src/pick.rs#fn a_millimetre_sliver_is_still_pickable_head_on`, which reason about the slivers "tessellating an arc at
`Tolerance::linear`" produces. Nothing can build such a solid outside a test today
— `extrude` rejects arc profiles (`0.4b`) — so this blocks no visible feature until
the first arc tool, and it is a leaf.

**The decision this row exists to take, and why `0.5b` did not take it.** The
chord budget for *rendering* is not `Tolerance::linear`. At 1e-7 m a 1 m
quarter-arc wants ~1700 segments, so using the kernel's comparison tolerance as a
quality knob makes every arc pathological. It is a separate quantity, and naming it
inside a tessellation session would have frozen it by accident.

**What done looks like.** An arc edge tessellates to a polyline whose sagitta is
within the chosen budget — testable analytically, since `Arc`'s curvature is
`1/radius` and `arc.rs` already pins that — the face still triangulates, the
mesh's signed volume approaches the analytic volume from **inside** (an inscribed
chord polygon under-measures, so the error's sign is an invariant, not a
tolerance), and `MeshData::edges` still yields a usable wireframe. `CurvedEdge`
stops being reachable for `Curve::Arc` and stays reachable for whatever variant
`carrier.rs` gains next.

**What it must not do.** Do not add a field to `Tolerance` — `tol.rs` belongs to
`0.1`/`0.1a`, and `Tolerance` is "when are two things the same", not "how good
should this look". A newtype in `tess.rs` (or a parameter on the entry point) keeps
the ownership clean and is additive. Do not touch `loop_polygon`: the chord polygon
is correct for the volume check it exists for, and walking the curve is the
*caller's* job by that method's own contract. Do not widen to `renderer.rs` to pick
a screen-space budget; a metric budget refines to a screen-adaptive one later
without a signature change if the value is an argument.

**Room left (D12).** A curvature-driven segment count generalises to the NURBS and
cylindrical carriers `carrier.rs` names as its next variants, because it reads
`der`/`der2` through the trait rather than matching on the enum.

### TOOL-6 — nothing in the repo validates WGSL (done 2026-08-06)

Shipped as `crate/tests/shaders.rs`, four tests. The brief below is kept because
it is the rationale; **the decision it asked for, and what the gate grew beyond
it, are recorded at the end of this section.**

**Evidence.** `0.8` added `crate/src/shaders/overlay.wgsl`. It is pulled in with
`include_str!` at `crate/src/renderer.rs#include_str!("shaders/overlay.wgsl")` and handed to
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

#### The dependency decision, decided (2026-08-06, as `keogram`)

**`naga` 30 is now a `[dev-dependencies]` entry of `crate/aurora`, with
`default-features = false, features = ["wgsl-in"]`.** The first shape was taken —
`crate/tests/shaders.rs` — because the measurement allowed it:

| | clean `cargo test` | warm `cargo test` | `Cargo.lock` |
| --- | --- | --- | --- |
| before | 5.7 s | 0.55 s | — |
| after | 9.5 s | **0.55 s** | **+1 line** |

The warm number is the one the ~1s claim is about, and it did not move; the
`+3.8 s` is one-time per clean target dir. The lock changes by a single line —
one dependency edge — because `naga` and even `codespan-reporting` were already
resolved through `wgpu`, so **no new package enters the tree**. `wgsl-in` alone
is enough: naga's `stderr` and `termcolor` features only change *where* a
diagnostic is written, not its quality, so `emit_to_string` returns the same
span-annotated text without them (naga 30.0.0's `emit_to_string`). Both were
measured and dropped.

**This does not weaken invariant 1.** naga is a WGSL front end, not the GPU
stack: no `wgpu-core`, no `wgpu-hal`, no `wasm-bindgen`. It is reachable only
from `crate/tests/`, nothing in `src/` may import it, and `cargo check --target
wasm32` does not build dev-dependencies, so the wasm leg is untouched (verified,
17.8 s, green). `crate/Cargo.toml` gained exactly one section; the target-gating
was not touched.

**Rejected: `scripts/check_shaders.sh`.** It was never created — do not look for
it. The deciding argument was not fragility but *when* it fires: only `done` can
stop a broken shader before the agent who broke it marks the task complete, and
`done` runs `pnpm test:core`. A CI-only script catches the same defect one push
later, by which time the row says `done`. There is a comment to that effect at
the head of `jobs:` in `ci.yml`, which is the only change that file needed — the
`core` job already runs `pnpm test:core`.

#### What the gate actually checks, and why it is more than `parse_str`

Validation alone covers one of the three failure classes the brief names. The
other two are legal WGSL *and* legal Rust independently, so only a cross-check
finds them. Shaders are discovered by reading `src/shaders/`, not from a list, so
a new `.wgsl` is covered the moment it lands.

1. `every_shader_is_valid_wgsl` — `parse_str` then `Validator` with
   `ValidationFlags::all()` and `Capabilities::default()`. **`default()`, not
   `all()`**: `all()` accepts features the browser will reject, which would make
   the gate laxer than the real compiler.
2. `wgsl_uniform_blocks_match_the_rust_upload_structs` — WGSL member offsets and
   struct `span` against `uniforms::Globals` / `ObjectData` via `offset_of!` and
   `size_of`. These are `Pod` and memcpy'd, so a reordered field silently
   reinterprets every field after it.
3. `wgsl_vertex_inputs_match_the_rust_vertex_structs` — `@location` component
   counts against `geometry::Vertex` / `LineVertex`, with the expectation
   *derived* from `offset_of!` rather than transcribed, so it cannot drift from
   the type it describes.
4. `every_shader_declares_the_entry_points_the_renderer_asks_for` — `vs_main` /
   `fs_main` at the right stage. `renderer.rs` passes those names as strings, so a
   rename validates cleanly and fails at pipeline creation in the browser.

**The known gap, stated so the next agent does not assume otherwise.**
`renderer.rs` and `scene.rs` are `#[cfg(target_arch = "wasm32")]`, so a host test
cannot read the `wgpu::VertexBufferLayout` or the bind group layouts. The Rust
vertex struct stands in for the layout — sound, because both layouts take their
`array_stride` from `size_of` of those same structs — but the
`vertex_attr_array!` *formats* and the `@group`/`@binding` indices are still
unchecked, and one line in `shaders.rs` maps each shader to its vertex struct by
file name. That mapping is the only thing in the file that mirrors `renderer.rs`
instead of being derived from it. Filed as `IDEA-27`.

**Mutation-checked, six ways** (the brief demanded this after `TOOL-2` shipped a
vacuous gate; the standard is the one `0.2` set). Each was applied to a real
shader, confirmed red, then reverted and confirmed green:

| mutation | caught by | still valid WGSL? |
| --- | --- | --- |
| `normalize` -> `normalise` in `mesh.wgsl` | 1 | no |
| `Globals.camera_pos` <-> `light_dir` in `mesh.wgsl` | **2 only** | **yes** |
| `overlay.wgsl` `@location(1) color` `vec4`->`vec3` | 1 and 3 | no |
| `grid.wgsl` `@location(2) color` `vec3`->`vec4` | **3 only** | **yes** |
| `fs_main` -> `fragment_main` in `grid.wgsl` | **4 only** | yes |
| all three `.wgsl` renamed away | anti-vacuity assert | n/a |

The two bold "yes" rows are the whole argument for checks 2 and 3: a reordered
uniform and a widened vertex attribute both **pass `parse_str` and `Validator`**
and would have reached the browser. The last row is the `TOOL-2` lesson made
permanent — `shader_sources` asserts the discovered set is non-empty, because
every test iterates it and a wrong path would turn the gate into a silent no-op.

**No shader defect was found.** All three files pass unmodified, as `0.8`'s
out-of-tree check predicted, so nothing needed reporting under "what it must not
do" — and now that result is reproducible by anyone running `pnpm test:core`.

### TOOL-7 — nothing checks the task graph itself (promoted from `IDEA-4`, done 2026-08-06)

**Shipped as `./scripts/task.sh lint` plus a `claim` warning; the brief below is
kept as written, because the prediction in it turned out to be wrong in an
informative way. What landed, and where it departs from the brief, is recorded at
the end of this section.**

**Evidence.** The `task-proposal` skill documents two `awk` one-liners — a
five-field check and an ownership-overlap check — and asks every filing agent to
run them by hand. Three things are wrong with that, all verified against the live
file while promoting the idea:

1. **`IDEA-4`'s original case.** `TOOL-1` and `TOOL-3` both own
   `scripts/task.sh` with `deps` of `-`, so nothing ordered them. It stayed safe
   only because `TOOL-1` was wave 0 and happened to land first, and nobody
   noticed until the graph was audited by hand. A wave difference is **not**
   enforcement: `next` merely prefers lower waves.
2. **The documented overlap check is adjacent-pairs-only.** It sorts
   `file<TAB>id` and compares each line to the previous one, so for a file owned
   by *n* rows it reports *n-1* of the *n(n-1)/2* pairs. `crate/src/renderer.rs`
   is owned by `0.7`, `0.8`, `2.1`, `2.3`, `GATE`; the snippet prints four pairs
   and stays silent about `0.7+2.1`, `0.7+GATE`, `0.8+GATE` and three more. Those
   six happen to be transitively ordered today — but the check did not establish
   that, a reader did.
3. **It proves nothing on its own.** It reports 18 overlaps against today's file
   and leaves the human to trace a dep path for each, which is the step that gets
   skipped. It also compares exact strings, so directory containment is invisible:
   `0.6` owns `crate/src/model` while `0.6a` and `2.3` own
   `crate/src/model/element.rs`, and `0.4` owns `crate/src/kernel/topo` while
   `0.3`/`SETUP-2` own `crate/src/kernel/topo/id.rs`. Both are correctly ordered;
   neither is checked.

**A second, larger hole found while promoting.** `claim` warns about a duplicate
*owner name* (`TOOL-4`) but never about a duplicate *file*. Two agents can hold
live claims on rows that share `renderer.rs` with a legitimate dep edge between
them — the edge orders the rows, not the sessions — and D11 says that window is
exactly when the damage happens: the neighbour is mid-edit, the tree is red, and
the first to reach `done` compiles the other's half-written code. The static
graph can be perfectly coherent while this occurs, so it is a distinct check.

**What done looks like.**

- `./scripts/task.sh lint` exits 0 on a coherent graph, non-zero with one line
  per problem naming the rows involved. It checks, at minimum: field count;
  duplicate ids; `deps` that name a row that does not exist; `wave` lower than
  the highest wave among its deps; and **every** overlapping pair — including
  directory containment in either direction — having a dep path in one direction,
  computed transitively rather than eyeballed.
- Running it against the file as it stands today reports **exactly one** finding,
  `TOOL-1 + TOOL-3`, and nothing else. That is the acceptance test: it is a real
  measurement of both the checker and the graph, and any second finding is either
  a bug in the lint or a genuine defect that must be reported, not silenced.
- `TOOL-1 + TOOL-3` is then waived **explicitly and in the file** — a comment
  line the lint parses, naming the pair and the reason ("historical; both done").
  A permanent warning nobody can clear is the broken-window failure this repo
  already has instances of; a lint that is expected to print one line every run
  is a lint everybody learns to skim. Do not "fix" it by adding a retroactive dep
  edge to a done task, and do not blanket-exempt done rows: `2.3`+`GATE` overlap
  on `renderer.rs` and both are live.
- `claim` prints a warning, not a refusal, when another **live claim** owns any
  file the claimed row owns — naming the id, the owner, and the shared file(s).
  A warning because the dep edge may make it legitimate and the agent may be
  taking over a stale claim; the point is that the collision is visible at the
  moment it starts rather than at the `done` refusal an hour later. Follow the
  duplicate-owner warning's shape (`cmd_claim`, `scripts/task.sh#cmd_status()`): after
  `CLAIMED`, on stderr, saying what to do about it.
- `scripts/task_selftest.sh` covers both, and covers them **non-vacuously**:
  build a temp graph with a real unordered overlap and assert `lint` fails on it,
  as well as asserting it passes on the real file. `TOOL-2`'s lesson applies
  directly — a refusal-only test would have missed the `TOOL-1` bug, and a
  pass-only test here would miss a lint that can never fail.

**What it must not do.**

- **No CI leg, deliberately.** That needs `.github/workflows/ci.yml`, which
  `TOOL-6` owns and has not landed. More importantly the enforcement point is
  wrong: a graph defect is dangerous the moment two agents can claim into it, and
  CI runs after a push — of which there have been none (`IDEA-6`). `lint` running
  from the commands agents already type is the whole design. Whoever next owns
  `ci.yml` may add the leg; note it there, do not reach for the file here.
- **Do not add it to `done`'s gate.** `done` refuses on the finishing agent's
  behalf, and graph incoherence is usually not the finishing agent's doing.
  `IDEA-17` is the open question about `done` versus CI coverage; leave it there.
- **Do not restructure `tasks.tsv` to make linting easier** (no priority column,
  no state column, no JSON). Row order is the priority signal and mutable state
  lives in `.aurora/claims/`; both are recorded decisions. The lint reads the
  format that exists.
- Do not touch `.github/`, `crate/`, or `.aurora/ideas.tsv`. Editing `task.sh`
  in place while another agent is mid-`done` can corrupt its running parse — the
  existing caution for this file — so prefer a quiet board.

**Extension it leaves room for (D12).** The waiver syntax is the thing that will
need to survive: name it generically enough that a future check can be waived the
same way (a `# lint-waive: <check> <args...>  -- reason` line the lint reads and
reports as a waiver count), not a one-off `TOOL-1/TOOL-3` special case buried in
the overlap code. `TOOL-6`'s shader gate and any later `ideas.tsv` field check
are the named candidates for reusing it.

#### What landed (2026-08-06, as `airglow`)

`./scripts/task.sh lint`, exit 0 or 1, one `FINDING <check> <message>` line per
problem, then a summary line carrying the row count, the waiver-line count, how
many findings were waived and how many were printed. Seven checks: `fields`,
`id` (duplicates), `dep` (names a row that does not exist), `wave` (non-numeric,
or below a dependency's wave), `cycle`, `overlap`, and `waiver` (a malformed or
**stale** waiver). The dep path behind `overlap` is a Floyd-Warshall transitive
closure over the ~40 rows; the whole run is 60 ms, so there was never a reason to
approximate it.

**The waiver syntax, as the generic thing `TOOL-8` should reuse:**

```
# lint-waive: <check> <args...>  -- reason
```

Parsed anywhere in `.aurora/tasks.tsv` (findings are buffered and matched in
`END`, so a waiver may sit above or below the row it concerns). Four properties
worth not re-deciding: the reason is **mandatory** — a waiver without one is
itself a finding; an unknown check name is a finding rather than a silent no-op,
because a typo would otherwise waive nothing while looking like it waived
something; `overlap`'s two ids sort, so a waiver cannot depend on the order the
lint walked the rows; and a waiver matching nothing is reported as **stale**, so
the mechanism cannot accumulate licences nobody remembers granting. `TOOL-8` adds
its check names to the `known[]` table in `awk_lint_body` and gets all four free.

**Three findings, not one — see the Session log entry for the full argument.**
`TOOL-1` is unordered against `TOOL-3`, `TOOL-4` **and** `TOOL-5`; all three are
waived in the file with a reason. Whoever adds the next `scripts/task.sh` row
should expect the waiver count to be 3, and should give the new row a dep on the
most recent `TOOL-*` that owns the file rather than adding a fourth waiver.

**The overlap rule is defined once**, as `awk_overlap_fns` in `task.sh`, and used
by both `lint` (every pair of rows) and `claim` (the pair of live sessions). Two
copies would let the two commands disagree about what "shares a file" means,
which is the defect `0.1a` and `0.2a` are open to fix on the Rust side. It treats
`a` and `a/b` as overlapping in either direction but **not** `model` and
`model_test.rs` — the separator matters, and there is a fixture for that.

**What `claim` prints**, after `CLAIMED`, on stderr, following the duplicate-owner
warning's shape: every live claim whose files overlap, with id, owner and the
shared paths, then why it matters (a dep edge orders the rows, not the sessions —
D11) and what to do. A warning, not a refusal, exactly as the brief asked.

**Boundaries held:** no CI leg, `done` is not gated on `lint`, `tasks.tsv` was not
restructured (only comment lines added), and `.github/`, `crate/` and
`.aurora/ideas.tsv` were untouched.

**Not done, and deliberately not attempted:** `lint` does not check **row order**,
which `tasks.tsv`'s own header declares to be the priority signal ("critical path
first -> most tasks unblocked -> leaves last"). That convention is violated today —
`4.0` is a leaf and sits above `TOOL-7`, which unblocks two rows — and checking it
would have added a finding to the acceptance measurement for something no dep edge
can express — though the number *is* computable from the closure `lint` already
builds. Filed as `IDEA-46`, so it is a deferral rather than a silent omission.

### TOOL-8 — the idea queue is unchecked and its depth is remembered, not measured (promoted from `IDEA-24`, 2026-08-06)

`.aurora/ideas.tsv` is 29 rows and is now load-bearing: it is where task rows come
from, and `AGENTS.md` asks every agent to report its depth. Nothing reads it.
`rg ideas.tsv scripts/ .github/` returns exactly one hit — a synthetic fixture
string in `scripts/task_selftest.sh#Synthetic graph for` — so no `done` leg, no CI job and no lint has ever
looked at the real file. The only check that exists is an `awk` line in the
`idea-capture` skill that agents are asked to run by hand, which is precisely the
arrangement `TOOL-7` was promoted to end for `tasks.tsv`.

**Scope it to detection, not prevention.** `IDEA-24` names a write race: finishing
agents append while holding no claim, `RECUR-IDEAS` edits the status and outcome
columns while holding one, and a whole-file read-modify-write from either side
silently drops whatever landed since its read. Two measurements bound how much
that is worth:

- **The race has fired zero times in 29 filings.** Ids are never reused
  (`idea-capture` rule, format section), so a dropped row leaves a hole in the
  sequence — and `IDEA-1` … `IDEA-29` are contiguous with no duplicates. That is
  the only evidence available either way, and it says the process mitigation
  (skill rule 7 plus the file header) has held.
- **Prevention cannot be enforced from a shell script.** The hazard is an agent
  writing the whole file from a stale buffer; a lock or a mediated
  `task.sh idea add` writer only helps if the writer chooses to use it, which is
  the same cooperation rule 7 already asks for. Detection needs no cooperation:
  the gap is still there tomorrow.

So `TOOL-8` buys the audit, not the mutex, and the id-gap check is the load-bearing
one — it is the only check here that catches the failure `IDEA-24` is actually
about.

**What done looks like.** `lint` gains an `ideas.tsv` section, reported the same
way as the graph findings (one line per problem, non-zero exit):

- Five tab-separated fields on every non-comment, non-blank row.
- Ids unique **and gapless** — `IDEA-1` … `IDEA-N` with none missing. A gap is
  reported as a possibly-lost row, naming the missing id and `IDEA-24`, not as a
  numbering nit.
- `status` in `open | promoted | rejected | decide | settled` (five since D15) —
  anything else is a typo that makes a row invisible to `grep '\topen\t'`,
  including the queue-depth count the skill asks for.
- Outcome versus status: `open` ⇒ outcome is exactly `-`; every other status ⇒
  outcome is not `-`. A `rejected` row with no reason is the one shape that makes
  the idea come back next quarter.
- `promoted` ⇒ the first whitespace-delimited token of the outcome is an id
  present in `tasks.tsv`. Not the converse: task rows exist that no idea raised.
- `settled` ⇒ the first token of the outcome is a `D<n>` that exists in the
  decision log — the mirror of the `promoted` check, and the thing that stops an
  answered question being recorded as a one-line opinion in a TSV column.
- `lint` prints the `open` count and every `decide` row in full. **This is the
  half that changes behaviour rather than catching typos.** `AGENTS.md` and the
  `idea-capture` skill currently ask each agent to report the depth when it is 15
  or more, and to repeat the `decide` questions — a duty landed in prose in the
  2026-08-06 pass only because `TOOL-7` had just taken the file. It has a
  mechanical home now.

  **Amended 2026-08-06 (D18): `lint` is the backstop, not the home.** The duty is
  now stated unconditionally in `AGENTS.md` under "Report the queue, every
  session", because what matters is what reaches *the user* and `lint` prints to
  an agent's terminal. So this check does not discharge the reporting rule and
  must not be written as though it does — it makes the rule *measurable* by an
  agent who chose to run `lint`. Two consequences for whoever builds it: print
  each `decide` row's question, not just its id (`PLAN.md#one-function change at the` is the failure
  mode), and do not gate the `decide` output on the 15-row `open` threshold — the
  two are independent, and D18 makes the `decide` half unconditional.
- Acceptance is a measurement, as `TOOL-7`'s is: **zero findings against the file
  as it stands**. Zero, not one: unlike the graph, this file has no historical
  waiver. Deliberately **no expected row tally here** — the first draft of this
  section pinned one, and it was stale within the hour when `D16`/`D17` settled two
  rows. A count in a spec is the `IDEA-13`/`IDEA-26` failure mode reproduced inside
  the very section that promotes a checker for it; "zero findings" is the part that
  does not rot.
- `task_selftest.sh` covers the gap check **non-vacuously** — a fixture with
  `IDEA-2` removed must fail, and the real file must pass. `TOOL-2`'s lesson again:
  every other check here would pass today whether or not it was implemented, so a
  pass-only test proves nothing.

**What it must not do.**

- **Do not write `.aurora/ideas.tsv`.** `RECUR-IDEAS` owns that file, and a lint
  that repairs its own input destroys the evidence the gap check exists to
  surface. Read-only, and `TOOL-7`'s section already states the same boundary.
- **No lock, no `idea add` subcommand, no advisory claim on the file** — see the
  two measurements above. If a gap ever appears, that is the moment to revisit,
  and the finding will say so.
- **No CI leg here.** `.github/workflows/ci.yml` belongs to `TOOL-6`. Worth
  recording that `TOOL-7`'s stated reason for skipping CI ("of which there have
  been none (`IDEA-6`)") is now stale — CI has run and passed on a runner (run
  `31039599194`) — but the enforcement point is still `lint` from the commands
  agents already type, and the file is not this row's.
- **Do not reformat or reorder `ideas.tsv` to make linting easier.** Row order is
  the priority signal (D13), exactly as it is in `tasks.tsv`.

**Reuse `TOOL-7`'s waiver syntax rather than inventing one (D12).** `TOOL-7`'s own
D12 note names "any later `ideas.tsv` field check" as the intended second consumer
of its `# lint-waive: <check> <args...>  -- reason` line, so this row is the case
that syntax was generalised for. If it does not fit, say so in the session log —
that is a finding about `TOOL-7`, not a licence for a second waiver dialect.

**Ownership.** `deps: TOOL-7` alone, and that is deliberate: it is the minimum
that gives a dep path to every other owner of both files —
`TOOL-7 -> TOOL-1`, `-> TOOL-5 -> TOOL-4 -> TOOL-3` for `scripts/task.sh`, and
`TOOL-7 -> TOOL-2` for `scripts/task_selftest.sh`. So adding this row does **not**
add a finding to `TOOL-7`'s acceptance measurement: that count stays at exactly one
(`TOOL-1 + TOOL-3`). Check it, rather than trusting this paragraph, if the number
comes out at two.

**Corrected 2026-08-06, having built the checker:** the count was never one. It is
**three** — `TOOL-1` is unordered against `TOOL-4` and `TOOL-5` as well as
`TOOL-3` — and all three are now waived in `.aurora/tasks.tsv`. The reasoning
above still holds where it matters: this row adds **no** finding, and
`./scripts/task.sh lint` will say so. Expect `3 finding(s) waived, 0 finding(s)`.

#### What landed (2026-08-06, as `riometer`)

Done, exactly as specified: seven `idea-*` checks, the queue report, zero findings
against the live file and zero waived. The prediction in the paragraph above held —
the graph half still reports `3 finding(s) waived, 0 finding(s)`. Full reasoning is
in the Session log entry; three things belong here because the *next* owner of
`scripts/task.sh` needs them:

- **`lint` now reads three files in one `awk` pass**, dispatched on `FILENAME`:
  `.aurora/tasks.tsv`, `.aurora/ideas.tsv`, and `PLAN.md` for its decision log
  alone. `PLAN.md` is matched **first** and always `next`s, because it documents the
  waiver syntax in a fenced block and would otherwise report its own example as a
  malformed waiver. Do not move that rule below the waiver rule.
- **Every existing pattern is now guarded by `FILENAME`.** The old bare `{ ... }`
  row block would have consumed `ideas.tsv` rows as task rows. A new check must say
  which file it reads.
- **Check names for a new file must be prefixed.** `fields` and `id` are the graph's;
  `idea-fields` and `idea-id` are the queue's. A waiver keys on the check name plus
  its args, and `fields` keys on a *line number*, which is not unique across files.

`TOOL-7`'s waiver syntax was reused unchanged and needed no extension beyond seven
entries in `known[]`, which settles the D12 note above: it did fit, and there is no
second dialect. One widening, for the same reason as the prefixes — a stale-waiver
finding now names the file the waiver lives in.

**Still open after this row, and deliberately:** no CI leg (`ci.yml` is `TOOL-6`'s),
no gate on `done` (`TOOL-11` scopes that), and no write path of any kind to
`ideas.tsv`. `IDEA-47` — pinning the waiver *count* in the selftest rather than the
waiver *list* — is untouched and still open; this row added no waiver, so the pinned
`3` is still correct, but the row's argument is unaffected.

### TOOL-9 — a task cannot see what other sections say about it (promoted from `IDEA-30`, 2026-08-06)

`task.sh show <id>` prints the row and then one sentence: "Design notes for `<id>`
are in `PLAN.md`." That is true and incomplete. Design notes *addressed to* an id
are scattered across other ids' sections, and nothing points at them.

**Four instances, in both files and both directions.**

1. `PLAN.md#2.2 — CPU pick geometry` — the `2.2` section is where `RECUR-IDEAS` is told how to
   judge `IDEA-8` ("`RECUR-IDEAS` should judge `IDEA-8` against what `2.2`
   actually lands"). Two passes found it only by grepping for an unrelated reason;
   a pass that did not think to look would have judged the top row blind. It cost
   three passes and was closed only when this pass rejected the row.
2. `PLAN.md#no depth ordering in` — "`geometry/mod.rs`, so whoever takes it will need that file
   too", which is a **file-ownership** fact living outside the `files` column of
   the row it constrains.
3. `IDEA-7`, `IDEA-29` and `IDEA-31` each end with a correction addressed to
   whoever next edits a file — widen `%-9s` to `%-11s`, fix the
   `Capabilities::default()` comment at `crate/tests/shaders.rs#fn parse_and_validate`, print the top open
   row — parked inside a **`rejected`** `ideas.tsv` row. `IDEA-31`'s own outcome
   says so: it is "`IDEA-30`'s shape one level down". Three deliberate decisions
   are currently stored where nothing will read them.
4. The volume is not marginal: `2.1` is named **32** times in `PLAN.md`, `1.2` 19,
   `TOOL-7` 16, `0.4c` 11. Counted this pass, and it is what decides the output
   shape below.

**Why this is worth a row when the repair of a single stale citation is not**
(`IDEA-13`, `IDEA-26`). Those two ask for `PLAN.md` to be *edited*, and no row can
declare `PLAN.md` in `files` without nominally forbidding the session-log duty
every agent has. This row edits `scripts/`, reads `PLAN.md`, and changes nothing
in it — so the ownership objection that blocks both of those does not apply here.
It is the same move `TOOL-8` made for `ideas.tsv`: buy the read, not the write.

**What makes it cheap is that `cmd_claim` already calls `cmd_show`**
(`scripts/task.sh#cmd_next()`), so anything added to `show` prints at the exact moment an agent
takes the task and has not yet read anything. One function, two consumers.

**What done looks like.** `show <id>` gains two sections after the row and before
the "Design notes" line, both silent when empty:

- **`PLAN.md` cross-references.** Every `PLAN.md` section, identified by its
  heading, that mentions `<id>` and is not `<id>`'s own section. One line per
  section: the heading text, the count, and the first line number. **Group by
  section; do not list every line** — 32 lines for `2.1` is a wall nobody reads,
  8 headings is a map. A section "is `<id>`'s own" when its heading begins with
  `<id>` after the `###` marker; ids with more than one section (`0.5b` has one,
  `2.1` has one, but do not assume) must all be suppressed, so match every
  heading, not the first. **Some tasks have no id-prefixed section at all and that
  is not a defect** — id-prefixed sections belong to tasks that are done or were
  promoted from an idea, while original phase-plan tasks keep their notes under
  their Phase heading (`1.1` and `4.0` are the two, established in the 2026-08-06
  `keogram` entry). For those, every match is a cross-reference and the list *is*
  the pointer to their real notes, which is the behaviour to want: do not special-
  case them, and do not report a missing section as a finding.
- **`ideas.tsv` rows.** Every row whose idea text or outcome names `<id>`, with
  its status, `open` rows first. This is the half that discharges `IDEA-33`: five
  `open` rows name `2.1` (`IDEA-19`, `-20`, `-27`, `-32`, `-33`), which is the
  integration backlog that row says nothing sums. Print `rejected` and `promoted`
  matches too — instance 3 above is entirely inside rejected rows.

**The token match is the one place this can go quietly wrong.** Ids are not
prefix-free: `0.4` is a prefix of `0.4b`, `0.4c`, `0.4d`; `0.8` of `0.8a`; `2.1`
of `2.10` if one ever exists; `TOOL-1` of `TOOL-12`. A naive `grep 0.4` reports
every mention of four other tasks, and — worse — `.` is a regex metacharacter, so
`grep 0.4` also matches `0x4` and `0-4`. Match the id as a **delimited literal**
(escape `.`, require a non-`[0-9A-Za-z._-]` boundary either side) and cover it in
`task_selftest.sh`: a fixture where `0.4b`'s section mentions `0.4c` must not
report a cross-reference for `0.4`. That test is the reason to write this row
carefully rather than in one `grep -c`.

**Non-vacuous selftest, per `TOOL-2`.** `task_selftest.sh` copies `task.sh` into a
sandbox `ROOT` (`scripts/task_selftest.sh#SCRIPT_UNDER_TEST=`), so a synthetic `PLAN.md` and
`ideas.tsv` fixture belong there — not assertions against the real files, which
would encode today's line numbers and rot exactly as `IDEA-26` describes. Two
cases at minimum: a fixture where a cross-reference exists must report it, and
the prefix case above must not.

**What it must not do.**

- **Do not write `PLAN.md` or `ideas.tsv`.** Read-only, for `TOOL-8`'s reason:
  `RECUR-IDEAS` owns one and every agent writes the other, and a tool that
  repairs its own input destroys the evidence.
- **Do not add this to `lint`.** `lint` is a pass/fail gate and a cross-reference
  is not a defect — an id mentioned in nine sections is normal. Non-zero exit
  here would make `lint` fail permanently on a healthy repo, which is how a gate
  gets ignored. `show` is advisory output; keep it advisory.
- **Do not verify that citations point at the right lines.** That is `IDEA-26`,
  still `decide`, and it needs an answer from the user about what a citation
  checker may assume. This row surfaces *which sections* talk about you; it makes
  no claim about whether their `file:line` refs are current.
- **Do not reformat or reorder either file** to make scanning easier. Row order in
  `ideas.tsv` is the priority signal (D13); heading order in `PLAN.md` is history.

**Ownership.** `deps: TOOL-8` alone, mirroring `TOOL-8`'s own reasoning: it is the
minimum that gives a dep path to every other owner of both files, since
`TOOL-8 -> TOOL-7` and `TOOL-7` already chains to `TOOL-1`, `TOOL-5 -> TOOL-4 ->
TOOL-3` for `scripts/task.sh` and to `TOOL-2` for `scripts/task_selftest.sh`. So
this row must **not** raise `TOOL-7`'s overlap-finding count, which its section
pins at exactly one (`TOOL-1 + TOOL-3`) — check that, do not trust it. Wave 4,
behind `TOOL-8` at 3. (**The pinned number was wrong: it is three, all waived.**
Verified 2026-08-06 — this row still adds none. Run `lint`.)

**Room left (D12):** the section-scanning helper this needs — "which `PLAN.md`
section does line *N* belong to" — is the same primitive a citation checker needs
if `IDEA-26` is ever answered in favour of option (a) or (b), and the same one a
`show` that printed a task's own section inline would need. Write it as a helper
that maps line to heading, not as a single-purpose `grep` pipeline.

### TOOL-14 — citations name symbols, not line numbers (D24, promoted from `IDEA-26`, done 2026-08-06)

**What landed.** All **125** line-number citations in `PLAN.md`'s live sections
became `file#anchor` — 111 anchored, 14 reduced to a bare file path — the four
historical sections kept their 119, and `scripts/check_citations.sh` gates both
halves in CI. The migration is described here rather than only in the session log
because the *convention* is the durable part: anyone adding a citation needs this
section, not the story of the sweep.

**The form.** `` `crate/src/kernel/tol.rs#pub fn near_zero` `` — a repo-relative
path, `#`, then a literal that must appear in that file. Split on the **first**
`#`, so an anchor may contain anything but a backtick, including `#`, spaces and
parentheses (`` `crate/src/camera.rs#[cfg_attr(target_arch = "wasm32"` `` is a
valid citation, and is checked).

Choosing an anchor, in the order to try:

1. **The enclosing declaration** — `pub fn near_zero`, `struct Element`,
   `enum Projection`, `pub mod validate`, `fn fs_main`. Include `pub` when the
   source does; it usually makes the anchor unique.
2. **A doc comment's item, not the comment.** A `///` block documents the thing
   *below* it, so cite that. Anchoring the comment's wording means a reword breaks
   the citation for no semantic reason.
3. **A module header (`//!`) has nothing to name: cite the file alone**, with no
   `#`. A file-only citation cannot rot except by rename or deletion, which is
   caught. This replaced 14 citations that would otherwise have needed
   quote-a-phrase anchors, and it is the rule that kept the fragile class out.
4. **A shell function** (`scripts/task.sh#cmd_lint()`), a **CI step name**
   (`.github/workflows/ci.yml#Build the WASM package`), a **`PLAN.md` heading**, or
   a **distinctive line of a config or comment block** when the target is genuinely
   prose — `.aurora/tasks.tsv#A leaf task unblocks nothing`.

**Do not cite a line number in a live section, and do not write a bare `` `:<line>` ``
continuation.** Both are findings. The bare form was 9 of the old citations and is
worse than it looks: it inherits a file from surrounding prose, so nothing —
machine or human — can resolve it after an edit moves the two apart.

**Why the historical sections are exempt.** `## Session log`, `## Decision log`,
`## Goal` and `## Baseline: what exists today` keep their line numbers. A dated
entry is a claim about what was true on that date; rewriting it would falsify the
record, which is the same reason `.aurora/tasks.tsv` waives three overlap findings
instead of adding retroactive dependency edges to done tasks. **The anchor check
still runs there** — an anchor claims something exists *now*, wherever it is
written — but the line-number rule does not.

**What the checker does not check, deliberately.** A bare filename in prose
(`` `renderer.rs` `` with no anchor) carries no location claim, so it is ignored;
verifying every backticked filename would flag `pkg/*.d.ts`, an external crate's
path, and every hypothetical file a design section discusses. If you want a
citation checked, give it an anchor. One consequence, found while writing D24 and
recorded in the script: prose that *illustrates* the syntax must use a
placeholder without a file extension, because a plausible example is
indistinguishable from a citation and fails.

**Evidence the exercise was worth more than a tidy-up: 9 live citations pointed at
the wrong code entirely, and 4 more resolved to the wrong file.** None of it was
visible to a bounds check — every one of them was in bounds — and it was found only
by resolving all 125 by hand. The table of what each one claimed versus what was
actually at that line is in the **2026-08-06 session-log entry for `TOOL-14`**,
because it necessarily quotes the old `file:line` form and this section may not
(the checker flags it, correctly: a durable convention section and a dated finding
are different things, and the gate now enforces that separation).

Two consequences worth keeping here. **The sharpest instance sits inside `TOOL-9`'s
own section** — whose subject is instructions hiding in other sections — and it
pointed at the wrong place. And **two of the stale ones are the pair `2.1`'s design
section is about**: the "dense uniform-slot mapping" that is the task's stated
reason for existing. **Every citation now carries a full repo-relative path**,
because the ambiguous ones (`mod.rs` matches seven files) had silently resolved to
`model/mod.rs` when three of them meant `kernel/topo/mod.rs`; the migration
reproduced that error on its first pass and it was caught by reading the diff. That
is the one defect class the migration itself can introduce.

**A prose correction fell out of it.** The `2.1` section said per-object uniforms
are written at `(i + 1) * object_stride`; `GATE` added two leading slots, so it is
`(i + FIRST_OBJECT_SLOT) * object_stride` — as the same section says four
paragraphs later. Fixed, because the anchor now points at the line that
contradicted it.

**Non-vacuity, and where the selftest lives.** Ten fixture cases run the real code
path via `scripts/check_citations.sh#--selftest`: a resolving anchor passes; a
renamed item, a missing file, a live line number, and a bare continuation each
fail; the same line number in the session log passes; the exemption ends at the
next `## `; a broken anchor in a frozen section still fails; an anchor containing
`#` and spaces passes; and an opaque id anchor validates, which is D24's reserved
GUID form asserted rather than promised. **The fixtures found a real bug
immediately** — `grep` exits 1 on a document with no anchors, and under
`set -o pipefail` that aborted the script *before* findings printed, so every
line-number finding was reported as a silent `exit 1`. It lives inside the checker
rather than in `scripts/task_selftest.sh` because that file is declared by
`TOOL-8`, `TOOL-9`, `TOOL-11` and `TOOL-13`, and `TOOL-14` owns only this script
and `ci.yml`; a check whose fixtures cannot be added is a check nobody can prove.

**Why GUID anchors were refused, since it will be proposed again.** Recorded in
full in D24. The short version is ownership: **87 of the 113 live-zone citations
sit in files owned by 18 rows that are not done**, and a stable-id scheme has to
write a marker *into* the cited file — 23 foreign files, against zero for the
symbol form. It also survives refactors that invalidate the claim it supports
(in-bounds rot with a nicer key) and orphans silently when the citing prose is
deleted. Reserved, not blocked: the anchor is opaque, so the form works unchanged
in a file you own.

**Room left (D12).** Two extensions this deliberately does not build: existence
checking for bare filenames (would need an ignore list for globs and external
crates — the reason it is out of scope, not an oversight), and reporting an
anchor's occurrence count so a citation can be *required* to be unique. Both are
additive to a checker whose contract is "the anchor is a literal that appears in
the file", so neither needs the form to change.

### TOOL-13 — row order is the priority signal and nothing checks it (promoted from `IDEA-46`, 2026-08-06)

`.aurora/tasks.tsv#There is no priority column` states the scheduling rule: there is no priority column,
**wave** is the priority band, and `status`/`next` print rows in **file order**
(`rows()` is a plain `grep` — it does not sort), so within a wave rows are ordered
"critical path first -> most tasks unblocked -> leaves last". `PLAN.md#the only non-stale` tells
every agent that `next` "lists in priority order". Nothing verifies either claim,
and both are wrong on today's board.

**Measured this pass, by reverse transitive closure over the graph** (how many
rows can only run after this one):

| wave | file order, with unblock counts |
| --- | --- |
| 3 | `0.5b` 9, `0.4b` 9, `GATE` 7, **`3.0` 0**, `0.6a` 3, **`0.4c` 0**, **`0.4d` 0**, **`1.2` 0**, **`0.1a` 0**, **`0.2a` 0**, `TOOL-8` 3, **`TOOL-10` 0**, `TOOL-12` 1, `RECUR-IDEAS` 0 |
| 4 | `2.1` 5, **`0.5c` 0**, `0.8a` 4, `TOOL-9` 2 |

So `next` currently heads wave 3 with `3.0`, which unblocks **nothing**, above
`0.6a` and `TOOL-8`, which unblock **three each** — and an agent that follows the
documented convention ("prefer the lowest wave; within a wave prefer the critical
path") takes the leaf. **Eight rows are misplaced under the rule below, and every
one of them is `available`** — none is `done`. That is the measurement that decides
the design: the check needs no claim state and stays a pure function of the file.

**The rule, deliberately narrow — a leaf above a non-leaf, same wave.** A row is a
**leaf** when nothing transitively depends on it. Finding: a leaf that appears
before a non-leaf of the same wave in file order. One finding per misplaced leaf,
naming the rows it should sit below — **not one per pair**, which is 14 lines for
today's 8 defects.

This is how `IDEA-46`'s open question ("is a mis-ordered row a finding or advisory
output?") is answered, and the narrowness is the whole answer:

- It is the case `.aurora/tasks.tsv#A leaf task unblocks nothing` **already** states in prose — "a leaf task unblocks
  nothing, so it is the right pick only for a surplus agent".
- It **cannot collide with "critical path first"**, because a critical-path row is
  never a leaf. Ordering between two *non-leaves* stays unchecked, exactly as
  `TOOL-7` left it (`scripts/task.sh#cmd_next()`: "it does not look at row ORDER, which is the
  priority signal and a human judgement"). That comment is now half wrong and this
  row must correct it, not delete it: the human-judgement half survives.
- A **finding**, not advisory output, because "advisory" is already false in
  practice: `cmd_lint` says so at `scripts/task.sh#cmd_lint()`, but `scripts/task_selftest.sh#lint_graph()`
  pins the **real board** to exit 0, and CI runs the selftest. A note nothing can
  redden would be the only check in this file that cannot fail — `TOOL-2`'s lesson.

**What done looks like.**

1. `lint` computes the unblock count from the transitive closure it **already
   builds** (`reach[i,j]`, `awk_lint_body`) — `unblocks(x)` is the number of `i`
   with `reach[i,x]`. No new pass over the file, no new data structure.
2. A new waivable check name `order`, keyed per row (`order <id>`), reusing the
   existing `# lint-waive:` dialect rather than inventing a second one (D12 — the
   waiver syntax was written generic for this).
3. **`RECUR-*` ids are exempt on both sides.** `RECUR-IDEAS` is a standing row that
   never completes and never unblocks anything; it is not competing for scheduling
   priority, and it sits last in wave 3 today only by luck — the next appended
   wave-3 row would make it a finding forever.
4. **Reorder the real board so `lint` is green**, in the same session: move the
   six wave-3 leaves below `0.6a`/`TOOL-8`/`TOOL-12`, and `0.5c` below
   `0.8a`/`TOOL-9`. Findings say "fix the ROW, not the lint" and this row is no
   exception — a check that ships red teaches agents to ignore output.
5. Selftest cases in the sandbox, per `TOOL-2`: a leaf above a non-leaf in one wave
   **fails**; the same two rows in different waves **passes**; a waiver for
   `order <id>` suppresses it and goes **stale** when the row is moved; and the
   real board passes. Also assert the `RECUR-*` exemption, which is the one clause
   a future reader will be tempted to delete as arbitrary.
6. Fix `PLAN.md#the only non-stale` and `scripts/task.sh#cmd_next()` in passing, both of which currently
   assert the unchecked property as fact.

**What it must not do.**

- **Do not read claim/done state.** Measured above: all eight of today's findings
  are on `available` rows, so state buys nothing and would make `lint` output
  depend on `.aurora/done/`, which the selftest sandbox does not copy.
- **Do not check strict non-increasing unblock counts.** It looks like the same
  rule and is not: wave 1 alone would report `1.0` (2) above `0.5a`/`0.6` (10 each)
  and five more pairs, all on `done` rows, all of them the deliberate grouping of
  the phase families. That is the false-positive wall that would get `order`
  waived en masse in a week.
- **Do not reorder rows for readability**, only to clear findings. File order is a
  decision each author made about what a row beats.

**Ownership.** `deps: TOOL-11`, which is the minimum that orders this row against
every other owner of both files: `TOOL-11 -> TOOL-9 -> TOOL-8 -> TOOL-7 ->
TOOL-1,TOOL-5,TOOL-2`, and `TOOL-5 -> TOOL-4 -> TOOL-3`. Wave 6, behind `TOOL-11`
at 5. `SETUP-3` gained a dep on it in the same edit (it owns `scripts/task.sh`).
`lint` reports zero findings and three waived with the row added — verified, not
assumed. **`.aurora/tasks.tsv` is deliberately *not* in the `files` column** even
though step 4 edits it: every finishing agent appends rows to that file under the
`task-proposal` duty, so declaring it would nominally forbid that duty — the same
objection `IDEA-13` raises for `PLAN.md`, one file over, and still unanswered.

**Room left (D12).** The unblock count is a number the graph did not previously
expose. Print it in `show` (and therefore `claim`, `scripts/task.sh#cmd_next()`) only if it is
free — it answers "why is this row here rather than lower down" for the agent
being handed the task — but that is a `TOOL-9`-shaped addition and not this row's
definition of done.

### TOOL-10 — the skills still teach the check `lint` replaced (filed by `TOOL-7`, 2026-08-06)

**Evidence, measured while building `lint`.** The `task-proposal` skill documents
two `awk` one-liners and asks every filing agent to run them by hand. Both are now
strictly worse than `./scripts/task.sh lint`, and one of them is actively
misleading:

1. The overlap snippet sorts `file<TAB>id` and compares each line with the
   previous one, so for a file owned by *n* rows it reports *n-1* of the
   *n(n-1)/2* pairs. Against today's graph that is **18 of 64** real overlapping
   pairs. `lint` checks all 64 and establishes the dep path transitively.
2. The skill says so itself — "The check compares exact strings, so it will not
   catch a directory containing another row's file … Read the `files` column
   yourself for containment" — and **7 of the 64** pairs are exactly that shape.
   `lint` reports them as `a <> b`.
3. Its "One historical exception is still in the file: `TOOL-1` and `TOOL-3`" is
   wrong in a way that matters, because it is the sentence an agent copies its
   mental model from: the exception is **three** pairs (`TOOL-1` against `TOOL-3`,
   `TOOL-4` and `TOOL-5`), and all three are now `# lint-waive:` lines in
   `.aurora/tasks.tsv` rather than folklore in a skill.

The `task-coordination` skill's command table and its "Rules that cause real
damage" list also predate `lint` and never mention it, so the agent most likely to
add a row is the one least likely to hear about the checker.

**What done looks like.**

- `task-proposal`'s "The rule that causes real damage" section tells the agent to
  run `./scripts/task.sh lint`, and the two `awk` blocks are **deleted**, not left
  beside it. Two checks for one property is how the weaker one keeps getting run.
- The `TOOL-1 + TOOL-3` folklore paragraph goes too. The waiver lines in
  `.aurora/tasks.tsv` carry that history now, with reasons, where the checker can
  see them; the replacement text should say how to waive, not what was waived.
- `task-coordination`'s command table gains `lint`, and its rule list says a row
  you add must pass it.
- Both skills state the expected output so a reader can tell a clean run from a
  broken one: `3 finding(s) waived, 0 finding(s)`.

**What it must not do.**

- **Do not touch `AGENTS.md`.** It is the file every agent must write and none
  owns, which is the open question `IDEA-13` — do not settle it by taking the file
  for a docs edit. `PLAN.md`'s "Run `./scripts/task.sh lint`" paragraph near the
  top already covers the agent who reads the plan.
- **Do not touch `scripts/`.** `TOOL-8` and `TOOL-9` own both scripts and are
  live rows; this is a documentation row only.
- Do not add a *second* description of the waiver syntax. Point at `TOOL-7`'s
  `PLAN.md` section, which is where the four properties of a waiver are recorded.

**Room left (D12).** `TOOL-8` extends `lint` to `.aurora/ideas.tsv`, so write the
skill text as "run `lint`, it checks the coordination files" rather than
"run `lint`, it checks `tasks.tsv`" — otherwise the sentence needs rewriting the
week `TOOL-8` lands, and the `idea-capture` skill's own by-hand `awk` line is the
next instance of exactly this row.

### 0.4c — shell containment in `validate_solid` (promoted from `IDEA-21`, 2026-08-06)

`validate_solid` (`crate/src/kernel/topo/validate.rs#fn validate_solid`) walks `entity.shells()` and checks every
shell **in isolation**: `validate_shell` for closure and manifoldness, then the
*sign* of `signed_volume` — positive for the outer shell, negative for a void
(`crate/src/kernel/topo/validate.rs#fn validate_solid`). Nothing relates the shells to one another. A solid whose
void sits a metre outside its outer shell therefore satisfies all sixteen
invariants, and `solid_volume` (`crate/src/kernel/topo/topology.rs#fn solid_volume`) reports `outer + void` — a
plausible number for a body that does not exist, which is worse than a refusal
because a rebuild loop believes it.

This is constructible today, not a Phase 6 hypothetical: `Topology::add_solid`
(`crate/src/kernel/topo/topology.rs#fn add_solid`) is public and rejects exactly one bad case, the same shell
used as both outer and void (`crate/src/kernel/topo/topology.rs#fn a_boundary_cannot_also_be_one_of_its_own_holes`). `test_shapes::box_with_void`
(`crate/src/kernel/topo/test_shapes.rs#fn box_with_void`) is one translation away from the defect.

**Point-in-shell by winding number, not by ray casting.** Sum the signed solid
angles of the shell's triangles (Van Oosterom–Strackee); `|Omega| > 2pi` is
inside, near-zero is outside. A ray cast needs a direction that misses every
vertex and edge, and "pick another direction and retry" is a *nondeterministic*
validator — this module returns all defects in a deterministic order by design
(`validate.rs` module docs), so a check whose answer depends on a random seed does
not belong in it. The decisive argument is reuse: solid angle takes **the same
surface decomposition `signed_volume` already trusts** — `fan_volume` over
`loop_polygon`, with the face's `orientation().sign()`, per loop
(`crate/src/kernel/topo/topology.rs#pub fn signed_volume`, `fan_volume` at `crate/src/kernel/topo/topology.rs#fn fan_volume`) — including the
cancellation that makes an inner loop subtract. If one is right the other is, and
there is no second notion of "the surface of this shell" to keep in step.

**Fail open, never invent a defect.** `loop_polygon` returns a **chord** polygon,
so a shell bounded by an `Arc` edge is approximated, and a void may legitimately
touch its outer shell. Give the predicate the signature

```rust
pub fn shell_contains_point(topo: &Topology, shell: ShellId, p: DVec3, tol: &Tolerance) -> Option<bool>
```

and return `None` — *undetermined* — whenever `p` is within `tol.join()` of the
shell's surface, matching this module's one tolerance rule (join, never linear;
see the module docs). A defect fires only on `Some(false)`. Over-returning `None`
is the safe direction: the cheap band is `|Plane::signed_distance|`
(`crate/src/kernel/geom/plane.rs#pub fn signed_distance`) against each face's surface, which calls some far-away points
ambiguous that a projection-inside-the-loop test would resolve. Take the cheap
form unless a test forces otherwise, and say which you took in the session log.

**What is checked, and what is provably out of scope.** Two new `Defect`
variants, reported in `Solid::voids()` order and then in index order for pairs
(`crate/src/kernel/topo/entity.rs#pub fn voids` — use `outer()` / `voids()` rather than re-deriving the
outer shell from `shells()` position):

- **`ShellNotContained`** — some vertex of a void is `Some(false)` against the
  outer shell. Query points come from `Topology::shell_vertices`
  (`crate/src/kernel/topo/topology.rs#fn shell_vertices`); an AABB of the void wholly outside the outer shell's AABB
  is the cheap accelerator for the flagrant case, and AABB *overlap* proves
  nothing.
- **`ShellsOverlap`** — a vertex of one void is inside another. Disjoint AABBs
  prove the pair is fine and skip the sum.

Two conditions stay **undetected**, and the doc comment must say so rather than
let the next reader assume the check is complete: a void that pokes through a
non-convex outer wall while every one of its vertices remains inside, and two
shells that interpenetrate with no vertex of either inside the other. Both need
face-face intersection, which is Phase 6's, and a validator that is honest about
its blind spots is worth more than one that implies it has none.

**No `crate::pick`.** `ray_triangle` is not needed by the winding-number form, and
`pick.rs` is `2.2`'s file — calling into it would add a dep edge to buy nothing.
This is a layering choice, not an invariant: `pick.rs` is pure and host-built.

Definition of done, as invariants:

- `box_with_void()` still validates clean. This is the regression guard, and it
  must be written first: the check's most likely failure is a false positive on a
  legitimate void, which is the outcome that makes the validator unusable.
- A void translated wholly outside its outer shell reports exactly one
  `ShellNotContained` and no other new defect — and `solid_volume` still returns
  `7.0` for it, which is the symptom the row is about.
- Two voids at the same place report `ShellsOverlap`; two disjoint voids in one
  solid validate clean.
- `shell_contains_point` agrees with the closed form on a box under a **seeded
  xorshift sweep** of random query points, and points placed deliberately within
  `tol.join()` of a face return `None` rather than either bool. (The sweep is
  `IDEA-10`'s pattern, applied where it is live rather than asserted in general.)
- Determinism: the same defects in the same order across runs, as everything else
  in this module.
- `O(voids * faces * vertices)` is acceptable. Validation is not a per-frame path
  — do not build a BVH, and do not cache anything on `Topology`.

**D12 — the extension is Phase 6 booleans**, which produce multi-shell solids in
bulk and need this same predicate, as does sub-object selection later. That is why
`shell_contains_point` is a free `pub fn` over `(&Topology, ShellId, DVec3,
&Tolerance)` rather than a loop inlined into the containment check: `validate` is
already `pub mod` (`crate/src/kernel/topo/mod.rs#pub mod validate`), so it is reachable as
`kernel::topo::validate::shell_contains_point` **without touching `mod.rs`**, and
a second copy of point-in-shell is exactly `IDEA-15`'s failure shape. Leave the
room; do not build the boolean. New `Defect` variants are additive — the enum is
matched nowhere outside `topo` (`crate/src/kernel/topo/mod.rs#pub use validate::` re-exports it) — and do **not** add
`#[non_exhaustive]`: within a single crate it changes nothing, and this crate
publishes nothing.

**Ownership.** `validate.rs` and `test_shapes.rs` only, both inside
`crate/src/kernel/topo`, which `0.4` owns as a directory — hence `deps: 0.4` and
nothing else. `topology.rs` is **read-only** here: `loop_polygon`,
`shell_vertices`, `shell_faces`, `signed_volume` and `solid_volume` are all
already public and are all this row needs. If a helper there looks necessary,
stop and report it — do not edit it. `test_shapes.rs` is `#[cfg(test)]`
(`crate/src/kernel/topo/mod.rs#pub mod test_shapes`), so new fixtures there cost the wasm build nothing.

**Widened 2026-08-06 by `0.4b`: the same hole exists one level down.** A face's
inner loop is never checked against its outer loop either, and `0.4b` measured it
rather than inferring it — extruding a 4x4 profile with a 1x1 hole placed 6 m
*outside* it builds, `validate_solid` returns `[]`, and `solid_volume` reports
**30 m³ against a truth of 32**. Same failure shape as the void case, same fix
shape: `check_loop_winding` (`crate/src/kernel/topo/validate.rs#fn check_loop_winding`) already computes each loop's vector
area against the surface normal, so a containment test between loops on one planar
face is 2D and needs no solid angle at all.

Take it in this row rather than filing a third: it is the same file, the same
`Defect`-ordering contract, and the same "fail open near the tolerance band" rule,
so splitting it would put two agents in `validate.rs`. A third `Defect` variant —
`LoopNotContained { face, boundary }` — is additive on the same argument as the
two above. `0.4d` is the *prevention* half in `kernel/ops` and is deliberately
**not** a dep of this row: neither should wait on the other, and one being fixed
does not make the other unnecessary — the validator has to catch a bad producer,
and `extrude` has to keep its promise never to be one.

### 0.4d — `extrude` must refuse a hole that is not inside the boundary

**Evidence, measured not inferred.** `0.4b`'s acceptance criterion is that
`validate_solid` reports no defects for anything `extrude` builds, and it holds for
every shape in the test module. It does not hold for a profile whose hole ring
lies outside its outer ring: with `outer = rectangle(0,0 .. 4,4)` and
`hole = rectangle(10,10 .. 11,11)` in the same plane, `extrude` builds a solid,
`validate_solid` returns `[]`, and `solid_volume` returns `Some(30.0)` where the
truthful answer is `32.0`. Every check in `Plan::new`
(`kernel/ops/extrude.rs`) passes: the rings are planar, coplanar, non-degenerate,
correctly wound about the sweep and share no corner. Containment was left out
deliberately — it is the one profile question that is not local to a single ring —
and this row is the note saying so.

**Done looks like:** a new `ExtrudeError` variant, reported before anything is
added to the caller's `Topology` (that invariant is already tested by
`a_rejected_profile_leaves_the_topology_untouched`, which must keep passing), for
each of:

- a hole ring not inside the outer ring;
- a hole ring inside another hole ring.

Plus the regression guard first, for the same reason `0.4c`'s brief demands one:
the likely failure is a false positive on the legitimate case, which would make
`extrude` unusable. `a_hole_wound_like_a_boundary_is_reoriented_too` and
`hole_walls_continue_the_outer_rings_numbering` are the fixtures that must stay
green.

**How.** The work is 2D and needs no new maths from elsewhere. Every ring is
already known coplanar with a unit `normal` by the time containment could be
asked, so project the corners into that plane and use a winding number over the
2D polygon — the same reason `0.4c` gives for preferring winding over ray casting
applies verbatim here, and more strongly, because in 2D there is no direction to
choose at all. Fail **open** within `tol.join()` of the boundary: a hole touching
the boundary is already refused by `check_coincident_corners`, so the ambiguous
band should be reported as its own error rather than silently accepted.

**It must not** widen beyond `crate/src/kernel/ops` — in particular not into
`validate.rs`, which is `0.4c`'s — add a dependency, or attempt general
self-intersection. A ring that crosses *itself*, and two rings that interpenetrate
with no corner of either inside the other, both need segment-segment intersection
over the whole profile; that is a bigger row and wants its own evidence. Say in the
doc comment which cases are still undetected, as `0.4c` is required to.

**D12 — the extension is `0.4b`'s own reserved arc profile.** Once a ring may
contain an `Arc`, the corners alone no longer bound the ring, so a containment
predicate written over *corner points* would silently become wrong rather than
merely approximate. Write it over the ring's segments (a hole corner inside the
outer ring **and** no segment crossing), or state at the call site that it assumes
straight edges and is guarded by `ExtrudeError::CurvedProfileEdge` — either is
defensible, guessing is not.

**Premise correction, 2026-08-06, by `0.4c`.** One sentence of the evidence above
is now false and is left in place because it was true when written: *"`validate_solid`
returns `[]`"*. It no longer does. `0.4c` added
`crate/src/kernel/topo/validate.rs#fn check_loop_containment`, and that same profile
now reports **two** `Defect::LoopNotContained`, one per cap. Everything else in
this row stands unchanged — the volume is still `30.0` against a truth of `32.0`,
`extrude` still builds it, and the row is still needed, because a validator
catching a bad producer does not excuse the producer (`0.4c`'s section says the
same from the other side, and the two were deliberately not made deps of each
other).

Two consequences for whoever claims this:

- **The acceptance test changes shape.** "`validate_solid` reports no defects for
  anything `extrude` builds" is still the criterion, but it can no longer be
  reached by building the bad profile and checking the result is clean — that
  fixture must now assert `extrude` **refuses**, before any `add_vertex`. If it
  instead asserts the built solid validates, it will fail against `0.4c`'s check
  and look like a regression in `validate.rs`.
- **Do not delete or weaken the validator's check to make yours the only one.**
  `validate.rs` is `0.4f`'s file now, not this row's, and the duplication is
  intentional: `extrude` promises never to build one, `validate_solid` catches
  whoever does anyway.

### 0.3b — `NameRole` carries a bounded `FaceSet` (D27, promoted from `IDEA-54`, 2026-08-06)

**Read D27 first.** It records why (c) beat (a), (b) and (d), and the two premise
corrections that changed the question. This section is the shape.

**Evidence.** `crate/src/kernel/topo/id.rs#pub enum NameRole` fixes an edge at
`Edge([FaceRole; 2])` and a vertex at `Vertex([FaceRole; 3])`, and the file already
refers the consequence out: *"when a boolean in Phase 6 first creates one, that
needs a decision recorded in `PLAN.md`, not a guess made here"*. D27 is that
decision. The arity is not merely a type detail —
`crate/src/kernel/topo/validate.rs#NonGenericVertex` enforces it as a defect, so a
four-face vertex is *invalid geometry* today, which under D25's grid-aligned
architecture is an ordinary boolean result rather than a degeneracy.

**Done looks like** one new type and no moved call sites:

1. **`FaceSet`** — a canonical set of generating faces: sorted, distinct,
   non-empty, bounded by an associated `FaceSet::MAX`, `Copy`, allocation-free.
   Its constructor sorts, rejects duplicates, and returns `None` above `MAX`,
   exactly as `NameRole::edge(a, a)` returns `None` today.
2. **`NameRole::Edge` and `NameRole::Vertex` carry a `FaceSet`**, in **struct
   form** (`Edge { faces }`), for the D12 reason below.
3. **`PartialEq`, `Eq`, `PartialOrd`, `Ord` and `Hash` are hand-written over
   `generators()`** — the used prefix — and **not derived**. This is the row's
   whole point and the one thing that must not be simplified away: it is what
   makes raising `MAX` later a non-event for every name already stored.
4. **The existing constructors keep their signatures.** `NameRole::edge(a, b)` and
   `NameRole::vertex(a, b, c)` stay, so `kernel/ops/extrude.rs`,
   `kernel/topo/test_shapes.rs` and every test that builds a name compile
   unchanged. Add the general form beside them (`NameRole::edge_of(&[FaceRole])`,
   `vertex_of(&[FaceRole])`), returning `Option`.
5. `NameRole::generators()` keeps returning `&[FaceRole]`, so
   `crate/src/kernel/topo/validate.rs#fn check_edge_name` and its vertex sibling
   are untouched by this row.

**The tests that pin the decision**, not the data shape:

- **Padding is not identity.** Build two `FaceSet`s with the same generators and
  *different* trailing bytes — the test module can construct the fields directly —
  and assert they are equal, order equal, and hash equal. This is the property
  that makes `MAX` revisable; without this test the design is just a bigger array.
- **Order independence survives widening.** Every permutation of *four* faces
  yields one name, as `a_vertex_name_is_the_unordered_triple_of_its_faces` already
  asserts for three.
- **The ceiling refuses rather than truncates.** `MAX + 1` distinct faces returns
  `None`. A silently truncated name would alias two entities, which is the failure
  the scheme exists to prevent.
- **The size budget is re-stated, not deleted.**
  `crate/src/kernel/topo/id.rs#fn persistent_name_is_copy_and_stays_small` asserts
  `<= 32` today. With `MAX = 4` the expected size is 44 bytes
  (`FeatureId` 4 + tag 4 + `[FaceRole; 4]` 32 + `len` 4); assert `<= 48` and leave
  the packing to the implementer. `Copy` stays asserted, unchanged.

**Start `MAX` at 4, and say why in the code.** It is the smallest value covering
what is demonstrably reachable — a four-face vertex from a grid-aligned boolean,
and a three-face non-manifold edge, both already representable in `Topology` — and
because raising it is free by construction, the number is deliberately *not* a
prediction. The first legitimate refusal is the evidence for raising it, which is
why `0.4f` must report the arity and the ceiling rather than a bare defect.

**It must not:**

- **Make anything valid that was not valid before.** This row changes what can be
  *named*. `Defect::NonManifoldEdge` stands as validator policy (D25), and a
  non-manifold edge still short-circuits before its name is ever checked
  (`crate/src/kernel/topo/validate.rs#fn check_edge_name` is reached only when an
  edge has exactly two uses). Lifting `NonGenericVertex` is `0.4f`'s, in `0.4c`'s
  file, and doing it here would edit a file this row does not own.
- **Touch `EntityId` or `FeatureId`.** Those are frozen by D10 and this row has no
  business near them; only `PersistentName` and `NameRole` are `0.3`'s.
- **Derive `Hash`, `Ord` or `PartialEq` on `FaceSet`.** A derive over the padded
  array is silently correct today and silently wrong the day `MAX` changes, which
  is the exact class of bug this row exists to close.
- **Add a `Vec`, a `SmallVec` or a dependency.** See D27.

**D12 — the extension is a disambiguating ordinal.** A canonical set of generating
faces is not a unique identifier in general: in a non-convex configuration the same
faces can meet twice, which is why commercial naming schemes carry a disambiguator.
That is not built here and must not be — but `Edge { faces }` as a struct variant
means it later arrives as `Edge { faces, ordinal }`, a field addition, rather than
as a change to the variant's shape and therefore to every stored name.

### 0.4f — `NonGenericVertex` becomes an arity ceiling (D27)

**Evidence.** `crate/src/kernel/topo/validate.rs#NonGenericVertex` rejects any
vertex whose adjacent-face count is not exactly 3, and its doc gives the naming
scheme as the first reason. `0.3b` removes that reason. What is left is the second
clause — *"non-generic geometry besides"* — and D25 answers it: grid-aligned
architecture makes an exact four-face coincidence ordinary, so continuing to reject
it means the validator refuses legal buildings and Phase 6's booleans would have to
perturb geometry to satisfy a naming scheme. That is the FreeCAD failure mode
`id.rs`'s own header cites, one level up.

**Done looks like:** the defect fires only when a vertex's face count **exceeds
`FaceSet::MAX`**, and reports both numbers — the arity found and the ceiling — so
the first legitimate refusal is usable evidence for raising `MAX` rather than a
bare rejection. A four-face vertex validates clean and carries a correct name that
`check_vertex_name` verifies against the topology exactly as it does for three.
Rename the defect to say what it now means; `NonGenericVertex` would be a lie.

**It must not** relax `Defect::NonManifoldEdge`, which is manifoldness policy and
untouched by D27, and must not widen past `crate/src/kernel/topo/validate.rs`.

**Why it waits on `0.4c`.** A file lock, not a semantic dependency: `0.4c` owns
`validate.rs` and is available now, so this row sits behind it rather than queueing
two agents on one file. The dependency on `0.3b` *is* semantic — the ceiling does
not exist until `FaceSet` does.

### 0.4e — topological deletion by mark-and-sweep (D26, promoted from `IDEA-22`, 2026-08-06)

**Read D26 first.** This row is its implementation and the reasoning for the shape
is there, not here.

**Evidence.** The crate has exactly one removal —
`crate/src/kernel/topo/store.rs#pub fn remove`, which frees one arena slot and says
so: a dangling neighbour is *"a modelling error, not an arena error"*. Nothing
above it deletes anything. The only caller is
`crate/src/kernel/topo/topology.rs#pub(crate) fn remove_for_test`, which is
`#[cfg(test)]` **on purpose** and states the reason in its own doc comment — the cascade *"is a design question `0.6`
had to settle for the semantic model and this module has not"*. D26 has now settled
it, so the guess that comment refuses to make is no longer a guess.

The consequence is live, not hypothetical:
`crate/src/wasm_api.rs#an orphan nothing references` records that a solid failing
`validate_solid` is abandoned in the `Topology` for the life of the session. That is `IDEA-42`, and this row is the
mechanism it names — but **not** its fix; see "It must not" below.

**Done looks like** one method, `Topology::remove_solid`, and a test suite that
pins these invariants. They are invariants rather than a data shape on purpose
(`AGENTS.md`, testing conventions), and the middle two are the pair that
distinguishes D26's answer from the option it beat:

1. **Nothing dangles.** With two solids in one `Topology`, removing one leaves
   `validate_solid` reporting **zero** defects for the other — in the disjoint
   case, and in the shared case below.
2. **Nothing leaks.** Removing the only solid leaves all six arenas at
   `len() == 0`. This is the test that catches a cascade stopping one level too
   early, and it is worth writing first: every wrong answer passes invariant 1.
3. **Sharing is respected.** Two solids sharing a face — and, separately, sharing
   only a vertex — removing one deletes only what the other cannot reach; removing
   the second then empties the arenas. Option (b) is what invariant 3 fails.
4. **A dead handle is a no-op**, not a panic and not a partial sweep: removing an
   already-removed `SolidId` changes nothing. Generational handles already make
   this decidable (`crate/src/kernel/topo/store.rs#pub fn remove` returns `None`).
5. **Order does not matter.** For two shared solids, `a` then `b` leaves the same
   live set as `b` then `a`. Compare the live handles from
   `crate/src/kernel/topo/store.rs#pub fn ids` per arena, **not** two `Topology`
   values: removal advances slot generations and pushes free slots, so the two
   orders leave equal live sets in unequal arenas, and `PartialEq` would report a
   difference that means nothing.

**How, and the one place the row's own evidence was wrong.** `IDEA-22` says
`shell_faces` and its siblings "already ARE the mark phase". They are the right
shape and the wrong totality: `shell_edges` and `shell_vertices` both go through
`crate/src/kernel/topo/topology.rs#pub fn edge_adjacency`, which returns `None` the
moment any handle in the shell is dead — so the query refuses to walk precisely the
damaged topology this API exists to clean up. Write the reachability walk **total**:
solid -> outer shell and voids -> faces -> outer loop and inners -> edge uses ->
edges -> vertices, where a dead handle contributes nothing and is not an error.
Six `BTreeSet`s, one per kind. Then sweep `reachable(target) \ reachable(every
other live solid)`, via `crate/src/kernel/topo/store.rs#pub fn remove`.

Carriers need no thought and that is worth stating, because it looks like an
omission: `Curve` and `Surface` are stored **by value** on `Edge` and `Face`, not in
an arena, so they leave with their owner. Six arenas is the whole reachable set.

**Fixtures without touching another row's file.** `crate/src/kernel/topo/test_shapes.rs`
is `0.4c`'s. Read it, do not edit it: `crate/src/kernel/topo/test_shapes.rs#pub fn add_prism`
adds a prism's faces to a `&mut Topology` without assembling a shell, so this row's
own test module can build two solids in one `Topology`, and can build the shared
cases by handing one face — or one vertex — to both. `topology.rs` already reaches
into `test_shapes` this way. Do **not** reach for `kernel::ops::extrude` instead:
D21 refuses a `topo/` test an upward dependency on `kernel/ops`.

**It must not:**

- **Delete `remove_for_test`, or un-`cfg` it.** Its own doc says a real API
  "replaces these" — but `validate.rs`'s `Defect::Dangling` cases are `0.4c`'s
  file and a *correct* cascade can no longer produce their fixture, so removing
  the test hook would delete the only way to reach that branch. It stays,
  test-only, and its doc comment gains a pointer to `remove_solid` and to D26.
- **Sweep rootless orphans.** An entity reachable from no solid is untouched by
  `remove_solid` by construction, which means this row does **not** close
  `IDEA-42`: that leak is an abandoned *root*, and closing it is one call in
  `crate/src/wasm_api.rs`, a file `2.1` owns. Say so in the doc comment and leave
  the row on the queue. The `collect_garbage` form — every entity minus everything
  reachable from every root — is the same mark phase with a different subtrahend,
  and it is additive.
- **Add a revision stamp.** Deletion is a new mutation `TessCache` cannot observe
  (`crate/src/kernel/tess.rs#pub fn invalidate` is the caller's duty and nothing
  checks it, which is `IDEA-38`). This row makes that gap wider and must not close
  it: a counter on `Topology` is a change every builder participates in. Note the
  obligation in the doc comment — a caller that deletes a solid must invalidate
  its mesh — and leave `IDEA-38` where it is.
- **Add a back-reference, a refcount or a use count** to any entity, for any
  reason, including "just for the sweep". That is option (a) arriving through the
  back door, and `entity.rs`'s downward-only rule is what D26 preserves.
- **Widen past `crate/src/kernel/topo/topology.rs`.** `validate.rs` and
  `test_shapes.rs` are `0.4c`'s, `mod.rs` and `name_index.rs` are `0.3a`'s, and
  `id.rs` is frozen (D10). The arenas are private fields of `Topology`, so the
  sweep has to live in this file anyway — that is why the row owns one file and
  needs no new module.

**D12 — the extension is `Shell::open`.** Today "root" and "solid" are the same
set, and they will not stay that way: `Shell` already names `Shell::open` as its
additive extension, and an open shell that is not inside a solid is a root with no
`SolidId`. So write the sweep against a *root set* the method computes, and keep
the "which entities are roots" question in one place, rather than threading
`self.solids` through the traversal. The public signature stays
`remove_solid(SolidId)` — D12 leaves room, it does not build the extension — but a
second root kind must not become a rewrite of the walk.

### 0.1a — one "vector has no usable direction" rule (promoted from `IDEA-15`, done 2026-08-06)

**The duplication was acknowledged in the source, which is why this was a row and
not a suspicion.** Two private helpers decided the same predicate — a vector is
directionless if it is zero, has a non-finite component, or has a magnitude
outside roughly `[1e-154, 1e154]` where the squaring inside `length()` underflows
or overflows:

- `sin_angle_between` (`crate/src/kernel/tol.rs#fn sin_angle_between`) — guarded `len > 0.0` plus `is_finite` on
  both lengths, normalised, then re-checked `sine.is_finite()`. Behind
  `Tolerance::same_dir` and `::parallel` (`crate/src/kernel/tol.rs#pub fn same_dir`).
- a private `unit` in `cplane.rs` — guarded `!len.is_finite() || len <= 0.0`,
  divided, then re-checked `u.is_finite()`. Behind `CPlane::new` and
  `::from_normal`. **Deleted by this row**, which is why it is named here without
  a citation.

That second copy already said in prose *"that is the same band `tol.rs`
documents and fails closed on"*. The rule was therefore duplicated **and known to
be duplicated**, which is the state where the next edit to either copy diverges
silently: both were private, so nothing linked them and no test compared them.

**The fix was free, because the dependency edge already existed.** `crate/src/cplane.rs#use crate::kernel::tol::{unit, Tolerance}`
already imported `crate::kernel::tol::Tolerance`, so `cplane` -> `kernel::tol` is
an established direction and the shared home is `tol.rs` — **no new module, no new
`mod.rs` edit, no new dependency**. `sin_angle_between` became
`unit(a)?.cross(unit(b)?).length()`, which preserves the whole argument of its own
doc comment: normalising *before* the cross product is what bounds every
intermediate by 1, and that is exactly what `unit` does.

Definition of done, as invariants — all met:

- One `pub(crate) fn unit(v: DVec3) -> Option<DVec3>` in `tol.rs`
  (`crate/src/kernel/tol.rs#pub(crate) fn unit`). `pub(crate)` rather than `pub` on
  **D12**: widening later is additive, narrowing is not, and nothing outside the
  crate can call it today.
- The band documentation exists **once**, on `unit`. Both call sites reference it;
  neither restates it. `cplane.rs`'s "same band as `tol.rs`" sentence disappeared
  because the sentence stopped being needed.
- `cplane.rs`'s private `unit` is **deleted**, not left as a wrapper. A wrapper is
  the divergence this row existed to remove.
- **Behaviour is unchanged**, and the existing tests are the proof rather than new
  ones: `crate/src/kernel/tol.rs#fn magnitudes_outside_the_representable_band_are_directionless`
  and `crate/src/cplane.rs#fn new_rejects_hints_that_do_not_span_a_plane`'s `("overflowing magnitude", DVec3::X * 1e200, ...)` case
  passed **unedited**. If either had needed a change, the dedupe would have
  altered a fail-closed boundary, which was not in scope.
- One new test asserting the two *entry points* agree
  (`crate/src/cplane.rs#fn the_direction_rule_agrees_across_both_entry_points`):
  over a magnitude sweep spanning the band edges, `Tolerance::same_dir(v, v)` is
  true exactly when `CPlane::from_normal(origin, v)` is `Some`. That is the
  divergence the row predicted, and nothing detected it before.

**Out of scope, named so the next agent does not widen into it.** The third copy
the row predicts already exists, and it is *not* a dedupe: `Plane::normal`
(`crate/src/kernel/geom/plane.rs#fn normal`) is `self.u_axis.cross(self.v_axis).normalize()` with
no guard at all, so a degenerate plane yields `NaN` silently. It cannot be fixed
here because `ParametricSurface::normal` returns `DVec3` with no failure channel —
adding one is a `0.2` trait-contract change, and `geom/` is `0.2`'s directory.
Separately, `crate/src/geometry/extrude.rs#fn extrude_polygon`'s unguarded `normalize` is inside the module
`D9` deletes at `GATE`; do not touch it.

**Left behind, deliberately, for the row that owns the file.**
`crate/src/kernel/tess.rs#Frame::new` is a *fourth* site of the same band
(`IDEA-39`), and its doc comment says the two copies this row unified are "`tol.rs`'s
`sin_angle_between` and `cplane.rs`'s `unit`" — the second half of that sentence is
now false, and `tess.rs` is not this row's file. Whoever claims `tess.rs` next
should call `tol::unit` and delete the sentence; the helper is `pub(crate)`
precisely so that costs one line. Filed as `IDEA-56`.

**D12 — the extension is Phase 3 and Phase 5 frame building.** Every drawing tool
that builds a `CPlane` from picked points, and the Phase 5 `CPlane Object`
command, needs this predicate; so does `0.4c`, whose section already cites
`IDEA-15` as the failure shape it is avoiding for point-in-shell. A `pub(crate)`
helper is what makes the fourth caller free. This row does **not** add those
callers.

**Ownership.** `crate/src/kernel/tol.rs` and `crate/src/cplane.rs`, nothing else —
`deps: 0.1,5.0`, both `done`, so no live claim shares either file. `tol.rs` is
also declared by `SETUP-2` (done). Do not touch `kernel/mod.rs`: `tol` is already
`pub mod` and `pub(crate)` needs no re-export.

### 0.2a — `Plane::new` fails open (promoted from `IDEA-37`, 2026-08-06)

**Two constructors return opposite verdicts on one input, today.** This is not a
latent duplication risk like `0.1a`'s — it is a live disagreement, and both halves
are already written down:

- `CPlane::new(o, DVec3::X * 1e200, DVec3::Y * 1e200, tol)` is **`None`**, and
  `crate/src/cplane.rs#fn new_rejects_hints_that_do_not_span_a_plane` asserts it must be, under the case name `"overflowing
  magnitude"` with the comment *"`tol.parallel` already fails closed here, but so
  must construction"*.
- `Plane::new(o, DVec3::X * 1e200, DVec3::Y * 1e200, tol)` is **`Some`**.

The arithmetic, verified rather than reasoned (`glam` 0.30, `debug-glam-assert`
off so nothing panics):

1. `crate/src/kernel/geom/plane.rs#fn new` checks `is_finite()` **per component**, and `1e200` is finite.
   So the row's phrasing "guards `length() <= 0.0` where the others guard
   `is_finite`" is imprecise — the guard that is missing is `length().is_finite()`,
   not `is_finite()`.
2. `crate/src/kernel/geom/plane.rs#fn new` tests `u_axis.length() <= 0.0`. `length()` squares first, so
   `1e200` gives `inf`, and `inf <= 0.0` is **false**.
3. `tol.parallel` is **false** on the same pair, because `sin_angle_between`
   (`crate/src/kernel/tol.rs#fn sin_angle_between`) requires `len_a.is_finite()` and returns `None`, which
   `is_some_and` turns into `false` (`crate/src/kernel/tol.rs#fn parallel`). Failing closed *there*
   is what lets construction through *here*.
4. `Plane::normal` (`crate/src/kernel/geom/plane.rs#fn normal`) is `u_axis.cross(v_axis).normalize()`.
   The cross is `(0, 0, inf)`; `glam`'s `normalize` is `self.mul(self.length_recip())`
   and `recip(inf)` is `0.0`, so the result is **`(0.0, 0.0, NaN)`** — a value the
   trait contract says is unit length.

**Three doc comments in this file assert what this defect falsifies**, which is
the strongest argument that the fix belongs in `new` and not at the use sites:

- `crate/src/kernel/geom/plane.rs#pub fn contains_point` — `is_degenerate` is "reachable only through `Transformed`,
  since `Plane::new` rejects such input". It is reachable through `new`: the
  `1e200` plane's cross product is non-finite, so `is_degenerate` returns `true`
  on a plane `new` accepted.
- `crate/src/kernel/geom/plane.rs#fn normal` — `normal`'s "the cross-product route the trait warns about
  is exact here".
- `crate/src/kernel/geom/plane.rs#fn search_nearest_parameter` — `search_nearest_parameter`'s Gram determinant "is positive
  exactly when the axes are independent — the condition `Plane::new` enforces".

Definition of done, as invariants:

- `Plane::new` returns `None` whenever either axis has a non-finite `length()`,
  i.e. whenever the axes fall outside the band `length()` can square. Stated as
  the invariant to test: **`Plane::new(..).is_some()` implies `normal(u, v)` is
  finite and unit-length**, for every `(u, v)`.
- The `crate/src/cplane.rs#fn new_rejects_hints_that_do_not_span_a_plane` case is mirrored here by value — `DVec3::X * 1e200,
  DVec3::Y * 1e200` — and added to
  `the_constructor_rejects_axes_that_do_not_span_a_plane` (`crate/src/kernel/geom/plane.rs#fn the_constructor_rejects_axes_that_do_not_span_a_plane`), which
  is the test that currently enumerates every rejection reason and omits this one.
  Also cover the underflow edge (`1e-200`), which the band documentation in
  `crate/src/kernel/tol.rs#fn sin_angle_between` names alongside the overflow edge and no test in this file
  reaches.
- `from_three_points` needs no separate guard (it delegates, `crate/src/kernel/geom/plane.rs#fn from_three_points`) but
  does need a case: points `1e200` apart is the reachable form.
- **The three doc comments above become true**, or say what is actually enforced.
  A comment that claims an invariant the constructor does not hold is how this
  defect survived `0.2`'s review.
- **Nothing else changes.** In particular the *angular* rejection
  (`tol.parallel`) and the acceptance of small-but-independent axes stay exactly
  as they are; the existing tests at `crate/src/kernel/geom/plane.rs#fn the_constructor_rejects_axes_that_do_not_span_a_plane` and `crate/src/kernel/geom/plane.rs#fn the_residual_of_a_projection_is_perpendicular_to_the_plane` must pass
  unedited apart from the added cases.

**Do not implement this as a fourth copy of the band.** The predicate already
exists in this file in the right form — `is_degenerate` (`crate/src/kernel/geom/plane.rs#fn is_degenerate`) is
`!normal.is_finite() || tol.near_zero(normal.length())`. Reuse its **first
disjunct**; do not call `is_degenerate` whole, because its second disjunct is a
different question and pulling it into `new` would narrow acceptance (see below).
`0.1a`'s `tol::unit` is *not* needed and this row does **not** depend on it: the
missing check is a finiteness test on a value `new` already has, not a
normalisation.

**Explicitly out of scope, and why — `is_degenerate`'s `near_zero` half compares
an area to a length tolerance.** `normal.length()` has units of m² while
`Tolerance::linear` is 1e-7 **m** (`crate/src/kernel/tol.rs#DEFAULT_LINEAR`, `near_zero` at `crate/src/kernel/tol.rs#pub fn near_zero`), so the
threshold sits at axes of about 3.2e-4 m: the plane of a legal 0.3 mm face is
reported degenerate, and `crate/src/kernel/topo/validate.rs#fn check_face` treats a degenerate face surface as a
**defect**. That is a separate, reachable bug in a second file and is filed as its
own idea row — `0.2a` must not fix it, and must not make `new` reject it either,
because refusing legal small faces at construction is a behaviour change no test
in the repo would catch as wrong.

**D12 — the extension is Phase 6.** `Surface` has exactly one variant, `Plane`
(`crate/src/kernel/topo/carrier.rs#enum Surface`, `D17`), and the second one will be a cylinder whose
constructor faces the identical question about its axis. Fixing this in `new`
rather than at `normal`'s call sites is what makes that constructor's contract a
copy of a rule that holds, instead of a copy of one that does not. Deliberately
**not** done here: adding a failure channel to `ParametricSurface::normal`.
`0.1a`'s section names that as a `0.2` trait-contract change and it is what kept
`IDEA-37` off the board — but it is **not required**, because with `new` closed
the input that produces a `NaN` normal is unconstructible, which is exactly `D17`'s
shape: the room is already left, and widening the trait later is additive.

**Ownership.** `crate/src/kernel/geom/plane.rs` only — `deps: 0.2`, which is
`done` and declares the whole `crate/src/kernel/geom` directory, so this row is a
containment overlap with a dep edge and no live claim shares the file. Do not
touch `geom/mod.rs`, `geotrait.rs`, `carrier.rs` or `validate.rs`. If closing
`new` reddens a test outside this file, **stop and report** — that would mean
something in the kernel constructs a plane from directionless axes, which is a
finding, not a fix.

#### Second defect in the same function: `is_degenerate` compares an area to a length (`IDEA-41`, promoted here 2026-08-06)

`RECUR-IDEAS` folded `IDEA-41` into this row rather than creating a second one,
because it is a **different bug in the same file, and the row already reasons
about the same function** — the third bullet above cites
`crate/src/kernel/geom/plane.rs#pub fn contains_point` for `is_degenerate`'s
reachability claim. Two rows against one small file would queue two agents on one
lock for no benefit (`task-proposal`, "prefer editing an existing row"). The
`IDEA-41` row's own worry — *"a fix must not hide in a constructor row"* — is
answered by giving it its own heading, its own arithmetic and its own definition
of done, which is visibility rather than a separate owner.

**The arithmetic, verified this pass.**
`crate/src/kernel/geom/plane.rs#pub fn is_degenerate` computes
`self.u_axis.cross(self.v_axis)` and passes its `length()` to
`crate/src/kernel/tol.rs#pub fn near_zero`. But `|u x v|` is an **area** in m²,
while `near_zero` compares against `linear`, which is **1e-7 m** — a length. The
threshold therefore lands at `s² <= 1e-7`, i.e. **axes of about 3.16e-4 m**:

- A legal square face 0.3 mm on a side reports `is_degenerate == true`.
- `validate.rs` treats a degenerate face surface as a `Defect`, so
  **`validate_solid` rejects small but perfectly valid faces** — and rejects them
  with a defect that names the surface rather than the size, so the message sends
  the reader nowhere near the cause.
- The same test on a 1 m x 1e-7 m sliver behaves *correctly*, which is why it has
  read as intentional for two passes.

A dimensional error is not a tolerance that is merely too loose or too tight:
there is no value of `linear` that makes an m² threshold correct, because the
comparison changes meaning with the model's unit scale.

**Done looks like:** `is_degenerate` is **scale-free**. The axes fail to span a
plane exactly when either has no usable direction, or when they are parallel —
and the second is already written, dimensionally correct, and public:
`crate/src/kernel/tol.rs#pub fn parallel` tests
`sin_angle_between(a, b) <= angular`, a ratio against an angle. Expect the body to
become "no usable direction on either axis, or `tol.parallel(u, v)`", with:

- a test that a 0.3 mm square plane is **not** degenerate, which fails today;
- a test that a 1 m x 1e-7 m sliver **is**, which must keep passing;
- a test that degeneracy is invariant under uniform scaling of both axes — the
  property the current form lacks, and the one that stops this regressing.

**It must not** touch `validate.rs` (that is `0.4c`'s) or change
`Tolerance`'s three fields. `IDEA-41` names "an explicit area tolerance" as the
alternative; it is rejected here because it would add a fourth field to a type
`0.1` deliberately closed at three, to express something the existing `angular`
already expresses exactly. It must also not silently fix the `new` half by
accident: the two defects are independent and each wants its own test.

**Note for whoever claims this**: `tol.parallel` fails **closed** on non-finite
input (returns `false` via `is_some_and`), which is the exact behaviour that lets
`new` through today. So `is_degenerate` must test the axes' usable direction
*before* delegating, or the `1e200` plane will report non-degenerate — swapping
one fail-open for another.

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
