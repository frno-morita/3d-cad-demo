# Aurora — roadmap and progress

Living document. Update the checklists and the decision log as work lands.
Durable rules live in `AGENTS.md`.

Last updated: 2026-08-05
Baseline commit: `d283600 [WIP]: Initial commit.`

## You are here

Phase 0 (substrate) **started**. Complete: **0.9 (tooling)**, **`SETUP-1`
(module skeleton)**, **`SETUP-2` (contracts)**, **0.1 (tolerance)**, **0.2
(geometry)**, **0.3 (naming)**, **1.0 (command parser)** and the `TOOL-*` rows.
278 host tests.

The kernel now has real algorithms, not just types: `Tolerance`'s comparison
helpers, `PersistentName`, and `Line`/`Arc`/`Plane` implementing the five geometry
traits with exact closed-form projection. Still ahead in Phase 0: **topology
(`0.4`)**, tessellation (`0.5a`/`0.5b`), the semantic model (`0.6`) and the f64
camera (`0.7`).

Coordination tooling is settled, so the next sessions should be pure substrate
work. Before starting two or three agents in parallel, read the **collision-risk
table** under "Parallel development" — it says which tasks are safe to run
concurrently in one working tree, and which will make each other's `done` fail.

The repo renders correctly but is not yet a drawing tool. It can display
geometry created programmatically (`seedExampleScene` in
`src/lib/aurora/state.svelte.ts:117`) and orbit a camera. There is no
interaction with geometry yet.

### Next action

**`0.1`, `0.2` and `0.3` are done, so `0.4` (topology) is claimable and is now the
critical path** (`0.4 -> 0.5b -> GATE`). It is the largest task in the project,
**single-agent by design**, and it consumes `geom`'s `Line`/`Arc`/`Plane` plus
`PersistentName` — read the `0.2` and `0.3` session-log entries before starting,
in particular that `search_nearest_parameter` clamps to the parameter range (so it
is the right primitive for "does this loop lie on its surface") and that `0.4`
owns the `Curve`/`Surface` enum, which `0.2` deliberately did not invent.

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

`0.7` is claimable but must run **alone** — it owns five files including two
wasm-gated ones and is the largest blast radius in wave 1. `done` gates the wasm
build since `TOOL-4`, so it can no longer break the app silently. **`next` cannot
enforce this and will keep offering `0.7` while other agents are live** — it did
exactly that at the start of the `0.6` session, and the right move was to release it
unstarted and take `0.6` instead. Check `./scripts/task.sh mine` for live claims
before starting `0.7`, or wait for an idle board.

Set a distinct **`AURORA_AGENT`** before claiming anything; see the
`task-coordination` skill. Two agents sharing a name has already caused one
confused collision.

Note leaves last: `2.0` and `5.0` unblock nothing, so they are the right pick only
for a surplus agent.

**`TOOL-5` is a leaf that is worth more than its position suggests.** `next` ranks it
last because it unblocks nothing, but it stops `done` from *telling* agents to run
crate-wide `cargo fmt` over other agents' in-flight files — which has already
happened once. It is small, and it must run while the board is idle, so it is the
right pick for whoever finds themselves alone on the board.

The `0.1` design spec that used to sit here is now **implemented**, so `tol.rs`
is the live source rather than this section: `Tolerance { linear, angular, join }`
with private fields and a checked constructor, defaults `1e-7` m / `1e-9` rad /
`1e-5` m, and the six helpers. The two hazards it exists to prevent — the
dot-product formulation of `same_dir` being unable to resolve the angular
tolerance at all, and tolerant comparison not being transitive — are documented
on the impl block and pinned by tests, so they cannot silently regress.

## Session log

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
- [x] **0.6 Semantic model** — `model/`. Done 2026-08-05. `ElementClass` (IFC
      -aligned, with the `ifc_type` mapping and the hosting rules on it), `Level`,
      typed `PropertySet`, `Document` as the undo snapshot unit, `MapConversion` /
      `ProjectedCrs`, `Unit`, and the model's own generational `store.rs`. The
      `Opening -> host` relation is modelled and validated in both directions; the
      Phase 6 boolean has only to read it. 86 tests. See the Session log for the
      six decisions taken and the three tests that mutation-checking exposed as
      vacuous.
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

### TOOL-2 — CI, and a permanent selftest for the TOOL-1 bug class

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
- `Object` (`scene.rs:53`) has no id, name, layer or visibility
- `prism()` (`primitives.rs:33`) is a faceted N-gon; its test tolerates 1% error
  (`primitives.rs:103`) — will become an exact `Arc`-based cylinder
- No linter, formatter, or CI
