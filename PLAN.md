# Aurora — roadmap and progress

Living document. Update the checklists and the decision log as work lands.
Durable rules live in `AGENTS.md`.

Last updated: 2026-08-12
Baseline commit: `d283600 [WIP]: Initial commit.`

## You are here

**No counts and no done-lists here (D41, resolving `IDEA-98`):** this section
was hand-patched stale three times in two days. State lives in the commands —
`./scripts/task.sh status` for the board, `./scripts/task.sh next` for what is
claimable, `pnpm test:core` for the test total. What follows is orientation that
does not churn: what the app is, and what to read before consuming each
subsystem.

**The app now draws what the kernel builds.** The JS boundary builds no
triangles: every shape is a `Profile` handed to `kernel::ops::extrude`, refused
if `validate_solid` reports a defect, and meshed by `TessCache`. The whole path
from a JavaScript footprint to a vertex buffer runs through the substrate, and
the render offset is applied on both sides of the f32 boundary — vertices in
`tess.rs`, camera and placements in `renderer.rs`.

**That boundary is a directory, not a file, since `TOOL-64`:**
`crate-wasm/src/wasm_api/` holds eleven per-domain modules — `app` (the shared state,
`Aurora`, the frame loop), `mirrors`, `view`, `draw`, `commands`, `pointer`,
`gumball`, `objects`, `document`, `export`, `cplane` (the construction-plane
reads, `TOOL-121`) — behind the one unchanged
`#[cfg(target_arch = "wasm32")] mod wasm_api` in `lib.rs`. A row owns the module
it edits rather than the whole surface; `crate-wasm/src/wasm_api/mod.rs` carries the
map and the two rules for adding to it. Everything invariant 1 says about the
boundary applies to every file under it, and `crate/tests/purity.rs` reads them
all (`BOUNDARY_MODULES`, expanded from what `lib.rs` gates).

**And since `TOOL-56` the frame's own logic is on the pure side of it.**
`crate/src/geometry/draw.rs` holds `DocumentSolid`, the adoption scan that makes
the drawn list agree with the document, `sync_objects`, `solid_placement`, the
wireframe/selection/curve producers and the selection resolution over the entry
list — host-compiled, and host-tested for the first time (D40: a `#[cfg(test)]`
module inside a gated file compiles nowhere). It is generic over
`ObjectStore<M>` rather than `Scene`, so a stub mesh exercises every store
predicate the boundary uses; the one line a host cannot run, the mesh upload, is
a closure `wasm_api/draw.rs` supplies. What stayed at the boundary is the frame
*composition* and the two producers that draw pointer state — the rubber band
and the gumball — plus one `App` destructure per producer. Read
`crate/src/geometry/draw.rs` before adding a producer, and `PLAN.d/TOOL-56.md`
for where the line falls and why.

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

Coordination tooling is settled. Sessions work in **isolated worktrees** since
D75 — claim, then `task.sh workspace <id>`, work there, and `land` when done —
so concurrent agents meet only at the landing rebase; "Collision risk" under
"Parallel development" says what that costs and when to expect a conflict.
What to work on next is the board's call, not this section's: `next`'s topmost
row is the pick.

The repo is a working v0 drawing tool, typed-first like Rhino: six drawing
commands (`Line`, `Polyline`, `Rectangle`, `Circle`, `Box`, `ExtrudeCrv`) with
osnaps, Ortho/Planar constraints and rubber-band preview; click selection with
a gumball whose drag moves, saves and undoes (`4.3`); undo/redo,
typed and chorded, plus per-object `Delete`/`Hide`/`Show` since `2.5`;
save/load/autosave with recovery; and glTF/OBJ/STL export. Since `F4c` every
solid — the starter scene included — is a typed document element, so what is
on screen is what exports and what a save round-trips. Since `3.10` those six
commands are also a **Draw** row of buttons under the toolbar, so the tools are
findable without knowing their names first — and since `4.12` a **Transform**
group beside them carries `Move` and `Copy`, which is where `Rotate`, `Scale`,
`Mirror` and `Array` join as they land. What it is *not* yet: any Phase 5-7
modelling beyond extrusion.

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

**`TOOL-303` aligned the producer bands on the offset → extrude seam:** extrude
refuses a profile edge at the **`linear`** band (`Line::is_degenerate`), so
`offset`'s collapse check now refuses any result segment at `max(join, linear)`
— a segment in `(linear, join]` used to pass offset and bounce off extrude as
`DegenerateProfileEdge`, a diagnostic about a segment the user never drew. A
curve `offset` returns is now accepted by extrude as far as degenerate edges go,
pinned by a test that walks the dead zone.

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
a *negative* distance at a point prompt, a nested command name) are deliberately
refused and reserved — the bare **positive** number that headed that list until
`1.10` is now a distance along the rubber band, which is what redeeming a
reservation looks like. **`1.2` is done, so undo/redo exists and its hook is *not* the one
`1.1` documented**: `Session::finish` also runs from inside `handle` (Enter at a
prompt with no default), so the record is taken by the caller after it applies its
change, via `crate/src/command/history.rs#pub fn record`. Whoever integrates Phase
1 pipes every reply through it and does not touch `finish`.

Run **`./scripts/task.sh next`** for what is claimable; it is the only non-stale
source. Since D70 the order is DERIVED, not maintained: the user's pins
(`.aurora/pins`) lead, then not-done rows by how many not-done rows each
transitively unblocks (ties by wave, then id), done rows sink to the bottom —
so `next`'s **topmost row is the pick**.

Run **`./scripts/task.sh lint`** after adding or editing a row under
`.aurora/tasks.d/` (`TOOL-7`) **or `.aurora/ideas.d/` (`TOOL-8`)** — one row
per file since D69, filename equal to the row's id, waivers in
`.aurora/waivers`. The graph half checks the fragment/row pairing, fields,
ids, deps, waves, cycles, stale pins (D70), and that every pair of rows
sharing a file — including a directory containing one — is ordered by a
transitive dependency path. The ideas half checks the same pairing, five
fields, ids that are unique **and gapless** (a hole is a row whose fragment
was dropped, `IDEA-24`'s race made per-file), the five-word status
vocabulary, outcome-versus-status, and that every `promoted` row names a real
task and every `settled` row cites a real `D<n>`. It is expected to print **zero**
findings on both; the *waived* count beside them grows legitimately as
historical overlaps are recorded, so read the final number, not that one. The
`awk` one-liners the `task-proposal` skill still documents saw 18 of the 64 real
overlaps, so do not substitute them.

`lint` also **prints the idea queue**: the `open` count, the topmost `open` row, and
every `decide` row with its question in full. That is a backstop for the reporting
duty in `AGENTS.md`, not the duty itself — it prints to your terminal, and D18 is
about what reaches the user.

`0.6` gave `1.2` a real, `Clone`-able, `PartialEq` snapshot unit, and the `0.6`
entry on the deletion cascade is why undo is a ring of clones rather than a
command-inverse scheme. **`1.2a` closed the gap `1.2` left**: the ring's unit is
`crate/src/command/history.rs#pub struct Snapshot`, the `Document` **and** the
`Topology` its `SolidId`s resolve into, so undo covers a drawing tool's geometry
as well as its elements. Two things follow for whoever wires Phase 1 into the
app: the state a command mutates is a `Snapshot`, not a document and a topology
in separate fields, and a restore needs the GPU-side mirror re-synced afterwards.
Read the `1.2a` session-log entry before either.

**`4.3` is done, so a gumball drag is a model edit.** Clicking an object while no
command is running selects it, the widget appears at its bounds centre, and
dragging a handle moves the object — the gesture is previewed through the
object's placement and applied to the solid's own coordinates on pointer-up, as
one undo record, so a save carries it, an object snap snaps where the object now
is and Ctrl+Z puts it back. `crate/src/kernel/ops/transform.rs` is the operation
and `crate-wasm/src/wasm_api/gumball.rs#fn end_gumball_drag` its one caller; read the `4.3` section
before either, and note it **replaces** the solid, so the `SolidId` changes and
everything holding one is re-seated. Read the `4.0` entry before touching the
widget itself: its scale is taken **once, at its origin**, and passing a
per-point scale would shear it; hit testing ranks by kind before distance, with
`Rotate` deliberately last so edge-on arcs cannot steal an axis arrow in a plan
view; `Drag` is not `Copy` because rotation accumulates; and `Drag::transform`
returns a `DAffine3`, so a caller holding a `DMat4` placement converts with
`DMat4::from`.

**`3.0` is done, so object snaps exist and nothing calls them.** `Snapper` takes a
`&Topology`, a pointer `Ray` and a camera, and returns a `SnapHit`; wiring it to
the pointer and drawing the marker is Phase 3's tool work. Read the `3.0` entry
before consuming it: candidate generation is camera-free and ranking is not, the
pixel scale is taken **per candidate** (the opposite of `4.0`'s single scale, and
the two are right for different reasons), kind priority is compared before distance
because `Near` would otherwise win every query, and `reference` is the last picked
point — without it `Perpendicular` and `Tangent` produce nothing rather than
falling back to an origin.

Read the `0.7` entry before consuming the camera: `ray_from_ndc`, `world_to_ndc`
and `pixels_per_metre_at` all return `Option`, `Ray` normalises its direction so
`t` is metres, and screen scale uses view-axis depth rather than euclidean
distance to the eye.

Check `./scripts/task.sh mine` before starting anything with a wide blast
radius — `next` cannot enforce solitude and will keep offering a wide task while
other agents are live. Mint a session id first; see `AGENTS.md`'s quickstart and
the `task-coordination` skill.

The `0.1` design spec that used to sit here is now **implemented**, so `tol.rs`
is the live source rather than this section: `Tolerance { linear, angular, join }`
with private fields and a checked constructor, defaults `1e-7` m / `1e-9` rad /
`1e-5` m, and the six helpers. The two hazards it exists to prevent — the
dot-product formulation of `same_dir` being unable to resolve the angular
tolerance at all, and tolerant comparison not being transitive — are documented
on the impl block and pinned by tests, so they cannot silently regress.

## Session log

Lives in `SESSIONS.d/` since D68 (2026-08-10) — ONE file per session, minted by
`./scripts/task.sh log path <your session id>`, rendered newest-first by
`./scripts/task.sh log [n]`. Entry rules unchanged since D42: ~10 lines with
what shipped, what the next agent must know, and the test total from your own
`done` run (absolute, never a delta — D41). The heading here stays so `done`'s
closing instruction has a stable target; the entries themselves are history,
and history lives outside the file every session re-reads. The 2026-08-05 ..
2026-08-10 log is `SESSIONS.md`, frozen; the pre-D42 log is at its bottom,
unchanged.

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
| D24 | **`PLAN.md` cites code by `file#anchor`, never by line number, in every live section — and the four historical sections keep the line numbers they were written with** | Resolves `IDEA-26`. User-directed, 2026-08-06, choosing option (c) over (a) and rejecting (b) outright. **The premise figure in the row was itself stale, which is the defect arguing for its own fix:** `IDEA-26` says 82 citations; there were **224**. **(b) — existence, bounds and ambiguity — was refused on measurement, not taste:** all **219** resolvable citations were *in bounds*, so bounds-checking would have produced 5 findings (4 ambiguous `mod.rs`, 1 unresolvable) and **none** of them the observed failure. In-bounds drift is invisible to it by construction. **(a) — keep line numbers, add an anchor the lint must find inside the range — was refused for two reasons:** it keeps the rot and only detects it, and its grandfather list would have been 224 waived citations in a repo whose `lint` calls a stale waiver a finding and carries exactly three. Its soundness is also weaker than it looks: identifiers here are not unique (`new`, `unit`, `normal`, `remove` all recur), so an in-range anchor can be satisfied coincidentally. **What (c) buys that neither offers: the check gets cheaper AND sounder.** "Does this literal appear in this file" has no in-bounds blind spot, so the gate is `grep`, not range arithmetic. **GUID/stable-id anchors were considered and refused on ownership, which is the decisive constraint in this repo:** a marker has to be written *into* the cited file, and **87 of the 113 live-zone citations (77%) sit in files owned by 18 rows that are not done** (`0.1a`, `0.2a`, `0.4c`, `0.5c`, `0.6a`, `0.7a`, `0.8a`, `1.2`, `2.1`, `2.2`, `2.3`, `4.1`, `SETUP-3`, `TOOL-8/9/11/13`) — `TOOL-14` would have had to declare 23 files it does not own, against zero foreign files for the symbol form. A GUID also *survives* a refactor that invalidates the claim it supports, which is in-bounds rot with a nicer key, and it orphans silently when the citing prose is deleted. **The form is nevertheless reserved, not blocked (D12):** the anchor is an opaque literal, so a `path#AUR-7f3a` form validates unchanged the day someone wants one in a file they own — asserted in the checker's own selftest rather than in a comment. **The historical exemption is not laziness:** a dated entry states what was true on that date, and rewriting it would falsify the record for the same reason `.aurora/waivers#lint-waive: overlap TOOL-1 TOOL-3` waives three overlaps instead of adding retroactive dependency edges to done tasks. Implemented by `TOOL-14`; enforced by `scripts/check_citations.sh#--selftest` in CI. |
| D25 | **Aurora is one product with two object kinds: a direct modeller (Rhino-like) whose objects are explicit geometry, and parametric BIM elements (Revit-like) layered on top, with a one-way `Explode` from element to explicit and none back. Drawing/sheet output stays in the long-term vision rather than being excluded. Five option-preserving changes to `model/` and `kernel/topo/` land BEFORE Phase 3** | User-directed, 2026-08-06, answering the scope question raised against `IDEA-22`. See the `### D25` section below for the measurement: the two halves share the whole substrate and diverge in exactly one place — whether an element's geometry is *authored* or *derived* — and that one place is what Phase 3's drawing tools would silently lock in, because the Phase 3 checklist already says they must create "a typed `Wall`/`Slab` element by context". Option (iii), today's model (`Element` as metadata on an authored solid, `crate/src/model/element.rs#pub fn set_solid`), is a coherent product but is not in Revit's category and is the default Phase 3 would freeze. Option (ii), everything parametric, would make the direct modeller a special case of the thing that does not exist yet. Option (i) is the only one that lets Phases 1–4 ship unimpeded while leaving the parametric half fully reachable, and `Explode` being one-way is what keeps it honest: a derived solid may be replaced wholesale by regeneration, so once a user edits it directly the element cannot own it any more. **Drawing output turned out to constrain almost nothing new** — sections are solid ∩ plane, which is Phase 6's planar-boolean machinery; hidden-line removal wants exact curves, which is D9's "`MeshData` is a derived cache, not source of truth" already; and annotation attached to a face needs the *same* name resolver the parametric half needs. Its one genuinely new frame is **paper space**, a fourth coordinate system alongside D8's three, reserved here and built by nobody yet. |
| D27 | **`NameRole` names an entity by a canonical *bounded* `FaceSet`, and a name's identity is defined over the generators it actually has — so raising the bound later changes no existing name's identity, ordering or hash** | Resolves `IDEA-54`. User-directed, 2026-08-06, choosing **(c)**, with two corrections that change what was being chosen between. **(1) Option (a) was not a proposal — it is the shipped rule.** `crate/src/kernel/topo/validate.rs#UnnameableVertex` — named `NonGenericVertex` on the day this entry was written, and renamed by `0.4f` on 2026-08-07, when this citation was re-anchored — fires whenever a vertex's adjacent-face count is not exactly 3, and its own doc gives the reason: *"Not representable by `0.3`'s naming scheme … and non-generic geometry besides."* Arity is enforced twice, in the type **and** in the validator, so this decision reverses a live rule rather than picking among open ones. **(2) `NameRole` is not frozen by D10, and an earlier statement in this session that it was is wrong.** `crate/src/kernel/topo/id.rs#are landed **real and frozen**` freezes `EntityId` and `FeatureId`; `PersistentName` is `0.3`'s, and `0.3` is done — so this is an ordinary change to a done row's file, not a reversal of D10. **(b) `Vec<FaceRole>` is refused on a property the repo already states in code, not on taste:** `crate/src/kernel/topo/topology.rs#what lets a whole document's topology clone in six allocations` is the arenas' stated design property, and a heap-allocating name turns every `1.2` undo snapshot into one allocation *per entity*. It is also no smaller — a `Vec` is 24 bytes inline, so `PersistentName` lands within a few bytes of the inline form either way. Same expressive power, strictly worse cost. **The decisive constraint is that no fixed bound is total:** a pyramid apex has as many faces as its base has edges, so any `MAX` is a guess. The design therefore makes the guess *cheap to revise* instead of trying to get it right: `PartialEq`, `Ord` and `Hash` are implemented over the used prefix and **never derived over the padded array**, so a name built when `MAX = 4` is bit-for-bit the same *identity* when `MAX = 8`. Padding is representation, not identity — that is the whole of the future-proofing, and it is what turns the arity number from a commitment into an implementation detail. **Two consequences worth stating.** Once arity varies, the `Edge` / `Vertex` tags carry the dimension that arity used to imply, so a three-face non-manifold edge and a three-face vertex cannot collide. And **nameable is not valid**: this changes only what can be *named*. `Defect::NonManifoldEdge` stands as validator policy exactly as D25 describes, and `NonGenericVertex` is the single exception — it exists *because of* the naming limit, so it becomes an arity *ceiling* in `0.4f` rather than a naming rule. **D12 — the named extension is a disambiguating ordinal**, needed because a canonical generator set is not unique in a non-convex configuration where the same faces meet twice; the variants are struct-form from the start so that arrives as a field rather than a reshape. |
| D26 | **Topological deletion is mark-and-sweep over roots: removing a solid deletes what is reachable from it *minus* what is reachable from every other live solid. No back-references, no reference counts, and no dangling id ever** | Resolves `IDEA-22`. User-directed, 2026-08-06, choosing **(c)** over (a) and (b), both of which fail on inspection rather than on taste. **(a) refuse while any use remains** needs backrefs or refcounts, which contradicts the downward-only reference rule `entity.rs` states outright (`crate/src/kernel/topo/entity.rs#Every downward reference is a typed handle into a`), and it cannot delete a solid *at all*: that solid's own faces reference its own shells, so a use count never reaches zero from the top. **(b) delete the sub-tree, stopping at shared edges and vertices** cannot be implemented as written — "shared" is undecidable without exactly the information (a) maintains, so (b) either leaves dangling ids or *is* (a) — and its appeal to `0.6`'s precedent was a misreading of the code: `crate/src/model/document.rs#pub fn remove_element` does cascade to openings but clears every back-edge as it goes, and `crate/src/model/document.rs#pub fn remove_level` does not cascade at all. `0.6`'s actual invariant is **never leave a dangling id**, which is the one thing (b) gives up. **(c) needs no new state to answer the question the other two need state for**, because reachability from the *other* roots is the same information a refcount approximates, computed on demand instead of maintained; it degrades correctly to a face shared by two shells, which matters because D25 deliberately keeps the non-manifold door open; and the same traversal is what `IDEA-42`'s rootless-orphan sweep needs later, so the mechanism is paid for once. **Two things measured before recording it.** The mark phase named in the row is the right *shape* and the wrong *totality*: `crate/src/kernel/topo/topology.rs#pub fn edge_adjacency` — reached by `shell_edges` and `shell_vertices` — returns `None` on the first dead handle, i.e. it refuses to walk exactly the damaged topology deletion exists to clean up, so `0.4e` specifies its own total traversal. And the cost is real and accepted: recomputing "reachable from every other root" makes one deletion O(live topology) rather than O(deleted). That is the price of holding no state, it is invisible at document scale, and if it ever stops being invisible the fix — a cached root partition or an epoch mark — is additive, whereas the refcount is not. **Single-root now, batch later, and that is not a reserved guess:** deleting `a` then `b` and deleting `{a, b}` together reach the same final arenas, because sharing is decided against whichever roots are live at the time of each call, so a batch API is additive by construction. |
| D28 | **Stay single-tree. At 1–3 agents, shared-tree interference is managed by scheduling (D11), and the trigger for revisiting worktree isolation is the *fourth concurrent agent* — not the existence of committed work** | Resolves `IDEA-6`. User-directed, 2026-08-06, choosing **(b)** over (a), with the ceiling stated explicitly: three agents is the expected maximum, so the trigger is not expected to fire. **The old trigger was spent and had to be replaced, not merely re-checked.** `IDEA-6` was filed against this file's claim that isolation "needs completed work to be **committed**, and nothing is committed yet — so that is the trigger to revisit". Three commits now exist and `main` tracks `origin/main`, so that trigger has *fired*, and a fired trigger left in place fires forever while deciding nothing — which is exactly why the row sat in `decide` across four re-reports. Agent count is the condition D11 actually reasons about, so it is now the written trigger. **(a) is deferred, not rejected, and its precondition is recorded here so nobody re-derives it:** claims live in `.aurora/claims/`, which is gitignored and therefore *per-worktree*, so isolation requires first moving them to a path every worktree shares (`$(git rev-parse --git-common-dir)/aurora-claims/`); without that, two agents in two worktrees each "claim" the same task and neither can see the other, turning the one mechanism that prevents duplicated work into the one that guarantees it. That is an edit to `scripts/task.sh`, which `TOOL-9` -> `TOOL-11` -> `TOOL-13` already queue on. **The cost of (b) is real and was paid the same session this was recorded**, which is what makes it a choice rather than an omission: `0.2a`'s `done` was refused by `validate.rs` failing clippy under `0.4c`'s live claim, and the agent waited and retried rather than forcing. At three agents that is a wait measured in minutes; the case for isolation is a refusal an agent cannot outwait, and its likelihood is a function of how many agents are editing at once — hence the count, not the commit, as the condition. Deliberately **not** adopted alongside this, all three refused on their own terms in the `TOOL-3` notes: a mutex around `cargo test`, `git stash`ing foreign files, and per-file test filtering. |
| D29 | **A pure module never carries `wasm_bindgen`, not even behind `cfg_attr`. A type that must cross to JS keeps a plain Rust definition in the kernel and gains a `wasm_bindgen` mirror in `wasm_api.rs`, with the conversion written as `From`** | Resolves `IDEA-74`. User-directed, 2026-08-07, choosing **(a)** over (b) and (c); promoted as `0.7b` because the answer needs code. **This is invariant 1 restated at the only place it was ambiguous** — the invariant forbids the *dependency*, and `cfg_attr` was read as a way to have the annotation without the dependency on the host build. It is not: `crate/tests/purity.rs` matches the attribute in any form, and `TOOL-12` froze the two `crate/src/camera.rs` instances in `crate/tests/purity.rs#const KNOWN` rather than settle this by stealth. **(b) — amend `AGENTS.md` so a `cfg_attr`-only export is not a violation — was refused because the roadmap overrules it.** `SETUP-3` splits the crate so `aurora-kernel`'s *manifest* cannot name `wasm-bindgen`; the day that lands, `crate/src/camera.rs#pub enum Projection` fails to compile whatever the prose says. Amending a non-negotiable invariant to authorise something the next structural task makes unbuildable is a rule change with a scheduled expiry, and rules are harder to walk back than code. **(c) — leave it frozen for `SETUP-3` — was refused on `SETUP-3`'s own note**, which calls releasing that row without this decision "a quieter version of the state this row was filed to end": wave 8 behind five unmet deps, and the one live violation of a non-negotiable invariant owned in practice by nobody. **(a) costs one thing and it is named here so nobody rediscovers it: nothing checks that a pure type and its mirror have not drifted.** `crate/src/command/session.rs` already chose this shape and says so, and `PromptState` will be the second instance (`IDEA-32`), so the drift check is worth building once there are two — it is additive, so choosing (a) now does not foreclose it. **What (a) explicitly does not change: the JS-visible surface.** The mirror keeps the same exported names and variants, so `state.svelte.ts` is untouched; the "real API change" `TOOL-12` warned of is Rust-side only, that `camera::Projection` stops being the type in the exported signature. |
| D30 | **Invariant 2 has no exemption at the JS boundary: `addExtrusion`'s footprint widens to f64, and the module-header paragraph documenting the exception is deleted with it** | Resolves `IDEA-43`. User-directed, 2026-08-07, choosing **(a)** over (b) and (c); promoted as `0.7c` because the answer needs code. **The cost that had kept it f32 was measured at promotion and is not real.** The recorded objection was the module header's "one exception" paragraph — "widening it would change the generated TypeScript" — quoted rather than cited as a `file#anchor` because this decision is what deleted it; the header now reads `crate-wasm/src/wasm_api/mod.rs#**There is no exception**`. The generated file (pkg/aurora.d.ts) does change — its export was minted by the `js_name = addExtrusion` attribute in `crate-wasm/src/wasm_api/objects.rs` — but it is build output, absent from a fresh tree, which is why the anchor pointed at the source (re-anchored off pkg/ by TOOL-66: a pkg/ citation fails every fresh-worktree gate until a wasm build runs). The hand-written API was already f64: `addExtrusion(footprint: number[]` in `src/lib/aurora/state.svelte.ts` took `number[]` and `aurora.addExtrusion(footprint` in `src/lib/components/ObjectPanel.svelte` passed a plain array, so the narrowing lived on exactly one internal line, later `new Float64Array(footprint)` in that same wrapper. (**All four of those names are quoted rather than cited since `2.13`** deleted `addBox`/`addExtrusion`/`addPrism` with the panel dev cards that called them: the decision stands, its call sites do not.) Total blast radius: two hand-written files, ~5 lines, and **no change to the caller-facing TypeScript contract**. The repo had already made this exact call once — `0.7` widened every other coordinate parameter and recorded why (`crate-wasm/src/wasm_api/mod.rs#bought nothing`) — and the footprint survived only because a typed array makes the type visible in a `.d.ts` where a scalar `number` does not. Cosmetic visibility, not an architectural cost. **The defect being removed is not stylistic:** f32's ulp at the 1e4 m model bound is ~1.2 mm and the narrowing happens on the way **in**, before the model-origin offset (invariant 3) that is the entire reason f32 is safe at the GPU; the kernel then applies `Tolerance::linear` of 1e-7 m to input already quantised four orders of magnitude coarser. **(b) — record the exemption as a decision — was refused as self-refuting:** its own stated justification is that TypeScript sees `number` either way, which is an argument for widening, and it would permanently legitimise the repo's one live breach of a non-negotiable invariant to save five lines. **(c) — keep f32 on the wire but refuse inputs outside the lossless band — was refused for adding machinery to preserve a step that buys nothing:** a band constant, a refusal path and a new error, which measures the loss instead of removing it and turns currently-legal input into refused input. **D12 decided between them:** `MapConversion` is already in `model/`, so georeferenced input is on the roadmap, and both (b) and (c) leave a boundary that must widen on that day — (a) is the only option needing no later breaking change. **Two costs accepted knowingly:** `0.7c` is the **first row in the graph to declare a `src/` file** (nothing else declares the Svelte chrome, so the overlap surface is zero and the precedent is one row, one file, one line — it does not settle `IDEA-79`), and `done` does not run `pnpm typecheck` until `TOOL-11` scopes the non-Rust legs (D23), so the TS half is gated by CI's "Svelte chrome — typecheck" job after a push rather than at `done`; the row's notes say to run it by hand. |
| D31 | **A row's `files` entry declares an intent to edit, not an exclusive reservation. A nearer row may co-declare a file that a far, unreachable row also names — added at task-proposal time, and gated by `./scripts/task.sh lint`, which already requires a dependency path between every pair of co-declarers** | Resolves `IDEA-79`. User-directed, 2026-08-07, choosing **(b) narrowed** over (a), (b) full and (c). **The premise was measured at settlement and had largely dissolved.** Of the six files the row put behind `SETUP-3` (wave 8, five unmet deps), **four already had a nearer declarer**: `.github/workflows/ci.yml` is co-declared by `TOOL-2`, `TOOL-6` and `TOOL-14`, `crate/Cargo.toml` by `TOOL-6`, `crate/src/camera.rs` by `0.7` and `0.7b`, and `crate/src/lib.rs` by `SETUP-1`. Only `package.json` and `crate/tests` were genuinely sole. **(c) — accept the freeze as deliberate — is therefore falsified by the file itself**: `ci.yml` was edited three separate times *during* the freeze it was supposed to be under. **(a) — case-by-case carve-outs — is not a proposal but a description of what has already happened five times**, and only one of the five (D29, `0.7b`) cost a user decision; the other four were co-declared silently and correctly by rows that then shipped. Its failure mode is not unsafety, it is **inference**: an agent reads one name on a file and concludes the file is reserved, so the idea is parked rather than shaped. `IDEA-52` needs `ci.yml` and nothing else, has three precedent co-declarers and an ordering chain `TOOL-2 -> TOOL-6 -> TOOL-14`, and was still re-read and re-parked across multiple `RECUR-IDEAS` passes for a reason that was already untrue — it is promoted here as `TOOL-17`. **(b) full — also trimming `SETUP-3`'s `files` list — was refused** because it edits a row nobody owns, on a judgement about the scope of work nobody has done yet, and the rule makes the trim unnecessary: a trimmed list and a non-exclusive list permit exactly the same next actions. **Three things this explicitly does not change.** `lint`'s ordering requirement is the safety property and is untouched — a co-declaration without a dependency path is still a finding, and that is the check that stops two agents editing one file concurrently. Within a session an agent still edits only the files its own `claim` printed; this is about what a *row* may declare, not about widening a live claim. And `crate/src/lib.rs` stays closed by `SETUP-1`'s separate and much stronger prohibition, which is a rule about one merge-conflict-prone file rather than an ownership claim, so nothing here reopens it. **What it leaves (D12).** `package.json` and `crate/tests` are still solely `SETUP-3`'s, so `IDEA-18`, `IDEA-28` and `IDEA-44` still need a co-declaring row to be written — but that is now a row-level judgement made with `lint` as the gate, not a user decision repeated once per file. |
| D32 | **The historical baseline moves out of `PLAN.md` into its own dated file, `BASELINE.md`, which a task row *can* own. `PLAN.md` itself stays undeclarable — no row may name it in `files` — and that is now a stated rule rather than an accident** | Resolves `IDEA-13`. User-directed, 2026-08-07, choosing **(b)** over (a) and (c), and promoted as `TOOL-20` because the move needs doing. **The defect is measured and is worse than a stale list.** `PLAN.md`'s `## Baseline: what exists today` claims currency in its own heading, and 3 of its 7 bullets are **false**, not merely aged: "No unprojection" (`0.7` shipped `ray_from_ndc`), "Only a `TriangleList` pipeline — no lines" (`0.8` shipped two `LineList` pipelines), and "No linter, formatter, or CI" (`TOOL-2` shipped all three). A reader who trusts the heading is misinformed about the three largest things Phase 0 delivered. **(a) — declare `PLAN.md` ownable by section — was refused because it invents a second granularity for the ownership model**, and the model's whole safety property is that `lint` can test file overlap mechanically; a section is not a filesystem object, so `lint` could not see two rows claiming adjacent headings, and the one check that makes co-declaration safe would not apply to the one file every agent edits. **(c) — delete the gaps list and leave a pointer — was refused as an agent's call to make**, not as a bad idea: it is the cheapest option and it cannot rot again, but deleting part of the design record on the way past is exactly the kind of decision this log exists to stop being taken silently. **(b) is the option that changes the ownership question instead of answering it.** The list's problem is that it is *history presented as present tense*; a file named for what it is, carrying its own freeze date, cannot make that claim in the first place, and once the content lives there a row can own it, `lint` can test it, and it is maintained by the same mechanism as everything else. **What this does not change, stated because two rows have already tripped on it:** `PLAN.md` remains the file every agent must write — the session-log duty and the per-task design notes are unchanged — and it is still nameable by **no** row's `files`. `TOOL-20`'s one-time excision of the section is an ordinary `PLAN.md` edit of exactly the kind every session already makes, which is why the row declares only `BASELINE.md`. **It also does not settle `IDEA-70`**, which is the same ownership hole one file over, in `AGENTS.md`: that is a live question and the answer here does not transfer, because `AGENTS.md` is read by every agent rather than written by them and has no equivalent of a datable historical half to split off. |
| D33 | **A `raised-by` name identifies a SESSION, not an agent: `AURORA_AGENT` keeps the six-name vocabulary and gains a per-session suffix, while `claim` keeps keying ownership on the stem** | Resolves `IDEA-73`. User-directed, 2026-08-07, choosing **(a)** over (b) widen the vocabulary and (c) accept it, and promoted the same session as `TOOL-21` at the user's explicit override of the one-promotion cap (D13) and of one-task-per-session. **The premise was re-measured at settlement and it is worse than the row states in the one place that decides the design.** The row says `claim` "only warns on a LIVE duplicate, which is correct for ownership" — but `scripts/task.sh#owner_other_claims` compares the full owner string with `==`, so the moment a suffix exists `airglow.<tagA>` and `airglow.<tagB>` become two different agents to the only guard the repo has. **(a) implemented naively therefore deletes the duplicate-name warning rather than preserving it**, which is why "keys ownership on the stem" is the load-bearing half of this decision and not a parenthetical: the split must happen before the comparison, not only in what is displayed. **A bare date is insufficient, measured not assumed.** The failure this fixes is same-day reuse: two `corona` sessions and two `borealis` sessions on 2026-08-07 alone, 18 `ideas.tsv` rows filed under `corona` and 14 under `borealis` across sessions nothing distinguishes, and `IDEA-70` says "used this session" with no way left to tell which. So the tag must separate two sessions on one day. **The tag must be mintable with no claim.** The `idea-capture` duty runs claimless by design — that is why `claim`'s warning was blind to the appending agent in the very pass that re-reported this row — so a session id available only through `claim` would miss the duty that most needs it. **(b) refused** because it makes collision rarer and still unbounded, and does nothing for the ninety-odd rows already filed. **(c) refused** because it is only honest if `AGENTS.md` stops implying a name identifies anyone, and the same edit that would say so is larger than the fix. **Ordering is part of the decision (D29's shape).** `TOOL-21` is placed ahead of `TOOL-9` and `TOOL-16` — the rows that rewrite `claim`'s output and `idea-capture`'s `raised-by` line — so each writes against the final form once rather than twice; both were available and unclaimed when the edge was added, and the cost is that both are blocked until `TOOL-21` lands. **What it does not change (D12).** `AURORA_AGENT` stays the ownership key and the six names stay the vocabulary, so `mine`, `release` and stale-claim takeover keep working on the stem and no existing claim or done marker is reinterpreted. |
| D34 | **An `open` idea may carry a CORRECTION without leaving the queue, and `done` is what finds the rows needing one: corrections are trailing ` || `-separated segments of the form `corrected <YYYY-MM-DD> by <agent>: <what changed>`, and `task.sh done` reports the open rows naming the finished id or its files** | Resolves `IDEA-94`. User-directed, 2026-08-07, choosing **(b)** over (a), (c) and (d), and implemented the same session as `TOOL-25` at the user's explicit override of one-task-per-session (D33's precedent). **The question was posed as "how does a pass record a correction" and the measurement reframed it.** Of the 45 rows open when this was decided, **5** carry a `file:line` citation — the location rot `IDEA-80` would catch — while **41** key a premise to a task id. So the dominant rot is not "the thing I pointed at moved", it is "the condition I asserted has changed", and the moment each of those conditions dies is a *named, recorded event*: that task reaching `done`. **52 tasks had reached `done` and `cmd_done` never mentioned `ideas.tsv`.** That is the whole finding: the repo already owned the instant of every premise death and said nothing, so rot surfaced weeks later in a triage pass with neither the context nor the budget to re-derive the session that caused it. **The two halves are one decision and neither works alone.** A detector with no correction mechanism forces the finishing agent to eject a live row to record a fact; a correction mechanism with no detector waits for a pass that is already too expensive. **The cost asymmetry is the argument**: the finishing agent has the file open, knows what changed, and is being told about at most a handful of rows; the triage pass has 45 rows and no context for any of them. **(a) — append the correction to the `idea` column — was refused as actively harmful.** That column is the one line `lint` prints as `next up` and the one every pass reads first; growing it degrades the scannable surface in order to fix the unscanned one, and it collides head-on with `IDEA-53`. **(c) — file a new row superseding the stale one — was refused for the same reason.** File order among `open` rows *is* the priority signal (D13), so a corrected row would fall from wherever it was ranked to the bottom of the queue, and the id sequence `lint` requires gapless is not a free resource. **(d) — accept the re-measurement cost — was refused because the cost is not static:** it is `passes x open rows`, and open rows were at three times the level `AGENTS.md` asks agents to flag. **What (b) had to preserve, and does.** The rule it replaces — an open row's outcome must be `-` — existed because *a half-filled verdict reads as triaged*, which would silently drop a row from the queue. So the check is **narrowed, not deleted**: a bare verdict on an open row is still a finding, and `scripts/task_selftest.sh` keeps that case green in the failing direction. The structure is what makes the two distinguishable, and the date and agent are not decoration — D33 established that a bare stem cannot say which run wrote something, and an unattributable correction is the unverifiable claim this form exists to replace. **Corrections trail, never lead.** The `promoted` and `settled` checks read the outcome's FIRST token to find the task id or the `D<n>`, so a leading correction would hide the verdict from the two checks that validate it; a row that leaves the queue keeps the corrections it collected, after its verdict. **What this does not change.** It is **not triage** and `done` says so in its own output: the finishing agent records a fact, sets no status, and `RECUR-IDEAS` still decides — the promotion cap and the reject/decide/settled/merge vocabulary are untouched. Filers still write `-` (the `idea-capture` skill needs no edit, and its rule 6 — never edit another row's status or outcome — is unchanged for everyone except the finishing agent recording a correction and the pass itself). And `PLAN.md` is still where a design rule lives (D15): the outcome column carries *what changed*, never the rule that changed. **What it leaves room for (D12).** The detector reads only `tasks.tsv` and `ideas.tsv`, so pointing it at a third queue costs an input, not a rewrite; and the correction form is a prefix grammar, so a later `superseded`/`verified` marker slots in beside `corrected` without reinterpreting a single existing row. |
| D35 | **The detached-worktree escape hatch becomes a `scripts/task.sh` subcommand, not a paragraph in `AGENTS.md`: a blocked agent verifies its own files against a throwaway tree at `HEAD` by running a command, and the boundary rules are executed rather than remembered** | Resolves `IDEA-70`. User-directed 2026-08-07, choosing **(c)** over (a) and (b). **The technique is already in the record twice, which is what disqualified (b) — leave it undocumented.** `0.4d`'s session developed against a detached `git worktree` at `HEAD` with only its own `extrude.rs` copied in, because `0.3b`'s in-flight `id.rs` stopped `cargo test` compiling at all, and re-verified in the shared tree afterwards; it is being rediscovered per session rather than learned once. **(a) — a third bullet in `AGENTS.md` beside wait/release — was refused because prose cannot enforce the part that matters.** The technique has three boundaries, and every one of them fails in the direction that damages a neighbour: copy in only the files the claim owns, copy *nothing* back, and never run crate-wide `cargo fmt` (`0.4d` recorded that one specifically — it would have reformatted two other agents' dirty files). A subcommand executes those rules, gives them a file a row can own, and puts them behind the same `lint` and `task_selftest.sh` as the rest of the mechanism; `AGENTS.md` gets at most a pointer, and `TOOL-22` owns that file. **This does not reopen D28.** D28 keeps the repo single-tree for concurrent *work* and sets the fourth concurrent agent as the trigger for revisiting isolation; this is a transient tree that exists for the duration of one verification and claims nothing, so the precondition D28 records — moving claims out of the gitignored `.aurora/claims/` before per-agent worktrees are possible — does not apply and must not be built here. **The counter-evidence is recorded too, because it sets the scope:** in `0.8a`'s session `done` refused on `2.1`'s in-flight `wasm_api.rs` and waiting cleared it in about twenty seconds. Waiting remains the first answer; this is an escape hatch for a neighbour who is red for a long time, and the row is explicitly told not to make it the reflex. **What it leaves room for (D12):** if D28's fourth-agent trigger ever fires, the file-copy rule this subcommand implements is the piece per-agent isolation would need anyway, so building it now is not work thrown away. Implemented by `TOOL-26`. **Superseded by D75** (Stage B of MIGRATION.md, 2026-08-11): the workspace IS the session now, not an escape hatch: every agent works in its own worktree, so the copy-in/copy-nothing-back boundary rules and the crate-wide-fmt ban have no shared tree left to guard, and the fmt leg itself advises crate-wide `cargo fmt`. |
| D36 | **The `outcome` column is an unbounded RECORD and the `idea` column is a capped SCANNABLE LINE. `tasks.tsv`'s `title` is a record too and is deliberately NOT capped — its problem is presentation, not length** | Resolves `IDEA-53`. User-directed, 2026-08-07, choosing **(b)** over (a) cap everything and (c) cap nothing, and promoted as `TOOL-26` because enforcement needs a `lint` check (D15). **The user delegated the choice rather than making it** — the instruction was “decide” — so this entry records an agent's call taken under explicit delegation, not a user's answer. That distinction is the reason it is written down here: `decide` exists precisely so an agent does not make this kind of call unasked, and a delegation that is not recorded as one is indistinguishable later from a rule nobody authorised. **The row's numbers are exact and its framing was wrong in both directions**, which is what the measurement changed. `IDEA-35` is 2544 characters and `IDEA-26` is 2366, as filed. But **the `idea` column is already as bloated as the `outcome` column it complains about** — mean 551 against 487, max 1941 — and the `idea` column is the one `lint` prints as `next up` and every triage pass reads first. Meanwhile **`outcome` length is concentrated in rows that have LEFT the queue**: promoted 909, rejected 790, settled 777, against open rows at **16**. So the long outcomes are history nobody scans, and the short ones are the live queue. **That inverts the row's premise and gives the rule.** A column read only when someone deliberately opens a row cannot be too long; a column printed on every pass can. `outcome` is therefore unbounded **by decision, not by neglect** — it holds the verdict, the reasoning, and D34's corrections, and it is where prose belongs precisely so the scannable line does not have to carry it. **(a) — cap everything — was refused because it would break a load-bearing mechanism.** Task titles grew because this repo folds an instruction for an unclaimed row INTO that row's title (`IDEA-90`, `-95`, `-86`, `-47`, `-103`, `-104` all did exactly that, and it is the only channel that reaches a claimer, via `cmd_claim` printing `cmd_show`). Capping the title column would fight the mechanism that makes those folds work. Measured: `tasks.tsv` titles are bimodal — median 283 but p90 1351 — because the old rows predate the practice and the new ones embody it. **So the title column's problem is that `show` and `next` print a record in full where they should print a scannable form**, which is a presentation change and a separate row; it is filed as `IDEA-117`, not folded here. **(c) — cap nothing and fix the header — was refused as the option that keeps the complaint true.** The header says ideas stay one line and 90 rows have not been, so (c) legitimises the drift without giving the queue a scannable surface back. **The cap binds only rows still being READ.** `open` and `decide`, never the 62 rows of history, because history's `idea` column is as unscanned as its outcome. At the chosen 900 that is **6 rows** of one-time cleanup, which `TOOL-26` does in the same row as the check so the file is green the day it lands — `IDEA-110` raised exactly this green-first-or-KNOWN-list question for `TOOL-11`, and this is the answer taken here. **What it does not claim.** 900 is p90 of the current distribution, so it constrains the tail and not the median (526). It stops rows like `IDEA-100` at 1941 and changes nothing about a typical row, and that is the honest extent of it — it is a ratchet against growth, not a reformation of how agents write. |
| D37 | **`claim` CHECKS the owner string it is handed rather than only echoing it, and the session id must be obtainable without surviving an environment variable: an owner matching neither the aurora vocabulary nor the session-id shape is refused or flagged, and/or `task.sh` reads the id from a FILE instead of `AURORA_AGENT`** | Resolves `IDEA-100` (which had merged `IDEA-104`). User-directed, 2026-08-07, choosing **(c)** over (a) documentation alone and (b) a one-shot nudge in `claim`'s output. **The decision rests on a measurement, not on a preference**: the failure is not that agents forget the convention but that in some harnesses they *cannot comply*, because an exported variable does not survive between tool invocations — reproduced twice on 2026-08-07, once recording `owner deck-397636` and once with `export AURORA_AGENT=…` in one call reading empty in the next. That defeats both refused options: (a) prescribes the export idiom that is itself what fails, and (b) is a message read by an agent with no way to act on it. It also answers the objection recorded against (a) on its own terms — the six-name vocabulary has been documented since `TOOL-7` and three of the six were still reused inside one day, so documentation has already been tried and measured. **`TOOL-22` is the row this most immediately constrains**: it owns `AGENTS.md`, is available now, and its brief says in terms "Do NOT try to fix `task.sh` here: whether `claim` should REFUSE an owner … is `IDEA-100`, still open" — that clause is now answered, so whoever writes `AGENTS.md` documents the checked form rather than the bare export. **What this does not decide**: whether the check refuses or merely flags, and whether the id lives in a file, an argument, or both, are implementation choices for the row that carries it — D33's constraint still binds, in that the suffix must not become mandatory, so a bare vocabulary stem stays legal and only a string matching *neither* shape is the target. **No task row exists for this yet**: it was answered after this pass had spent its one promotion (`1.3`), and D13's cap plus `AGENTS.md`'s one-task-per-session rule both apply to the promotion an answer needing work requires (D15). `IDEA-100` therefore stays `decide` with this entry cited in its outcome, and the next `RECUR-IDEAS` pass promotes it with clean context. That is the deliberate choice; see this session's log entry for why it was not overridden. |
| D38 | **Session state — `cplane` and `last_point` — stays OUTSIDE the undo ring: undo restores the drawing, not the drawing context** | Resolves `IDEA-81`. User-directed, 2026-08-07, choosing **(a) OUT** over (b) IN and (c) SPLIT. It matches Rhino, which does not undo view or plane changes, and it is the option that needs **no work** — which is why `IDEA-81` is `settled` rather than promoted (D15), and why this entry is the whole of the change. **The accepted cost is written down here so it is not later rediscovered as a bug and "fixed":** Phase 5's `CPlane` command is not undoable, and after undoing a line the next relative coordinate `r5,0` still measures from the end of the deleted one. Both follow directly from the choice; neither is a defect, and a future row proposing to "fix" either is proposing to reverse this entry and must say so. **`1.2a` is the row this constrains, and it is available now** — that urgency is why the question was recommended. Its snapshot unit widens **once**, to carry the `Topology`, and must not gain a `Session` member nor be shaped around the prospect of one. **This narrows a D12 note rather than merely leaving it alone:** `1.2a`'s section names "a `CPlane` stack or a selection set" as the next candidates for the snapshot unit, and the first of those is exactly what this entry rules out — D12 requires an extension **named and already on the roadmap**, so `Session.cplane` no longer qualifies as one and building room for it would be future-proofing that D12 does not cover. A **selection set** is untouched and remains a candidate, so the instruction to name the type such that a third field is a field and not a reshape still stands on that basis alone. **What this does not decide:** whether a CPlane that is *document* state rather than session state — a stored named CPlane, as opposed to `Session`'s current one — is snapshotted. That is a different question about a type that does not exist yet, and D8's model/render split is what will answer it. |
| D39 | **A `#[cfg(test)]` module inside a `wasm32`-gated module is compiled by NOTHING, so pure logic may not be tested from one. `cargo check` does not build `#[cfg(test)]` at all — it is not "checked but not run", it is absent** | Arose from `IDEA-114`, which this **narrows rather than answers** — that row stays `decide`. User-directed 2026-08-07, at an explicit override of one-task-per-session; implemented the same session as `2.1b`. **Measured, and the repo asserted the opposite in two places.** `IDEA-114` said the wasm leg "type-checks a test without executing it" and `crate-wasm/src/scene.rs`'s test module said `done`'s wasm leg "does type-check them". Injecting `fn deliberate_type_error() -> u32 { "not a u32" }` into that module left `cargo check --target wasm32-unknown-unknown` **and** `pnpm test:core` both green. So `2.1`'s seven tests were not unexecuted-but-checked; they were invisible, and could already have named items that no longer existed. **The fix is addressing, not tooling.** Those tests needed no GPU and `2.1` had said so itself — its fixtures build no `GpuMesh` because that needs a `wgpu::Device` — so what gated them was `lib.rs` gating `mod scene`, not anything they touched. `2.1b` moved the object id space and the draw walk to `crate/src/geometry/objects.rs`, whose parent module header already declared itself free of `wgpu`/`wasm-bindgen` "so it compiles and unit-tests on the host". **This is deliberately NOT `IDEA-114` option (b).** No `wasm-bindgen-test`, no headless runner, no dev-dependency under D22 — buying a browser runner to execute tests that need no browser is the wrong trade while **zero** tests in the repo require a GPU (`renderer.rs` and `wasm_api.rs` have none between them). What the move does is *shrink* the open question: after it, the gated modules are exactly the code that genuinely names `wgpu`, so whatever `IDEA-114` eventually decides has less to cover. **It is also not `SETUP-3`.** The crate split still makes invariant 1 a compile error rather than a convention, and this changes none of its scope. **`crate/src/lib.rs` stays closed.** A new *top-level* module would have needed it, and `SETUP-1`'s prohibition is untouched by the override, which is the whole reason the home is `geometry/` — the alternative, `model/`, was refused because `RenderPlacement` is render state and **D8** keeps render state out of the model. **The rule this states, for the rows that come next.** `2.2`, `2.3` and `4.1` all own `scene.rs`, and `2.2`'s brief already routes its raycast into `pick.rs` *because* of this defect. From here: if a thing does not name `wgpu`, it does not belong in a gated module, and a test written in one is a test that does not exist. **What it leaves room for (D12):** `2.3`'s visibility filter belongs inside `draw_order`, which is now in a pure module — so `2.3` can test the filter, which it could not have done before. |
| D40 | **Pure logic does not live in a `wasm32`-gated module. A gated module holds only code that genuinely names the GPU or DOM stack; anything else moves to a pure module so it can be tested, rather than the repo buying a runner to reach it where it sits** | **Answers `IDEA-114`**, which D39 deliberately narrowed without answering ("this **narrows rather than answers** — that row stays `decide`"). User-directed 2026-08-07, choosing option **(d)** — the fourth option, which nobody listed when the row was filed: it was surfaced by `airglow.20260807-174337-197`'s measurement and demonstrated by `2.1b` before it was ever offered as a choice. **What it decides beyond D39.** D39 recorded one instance and its measurement; this makes it the rule, in the direction that matters for code not yet written. It is the **converse of invariant 1**: invariant 1 says a pure module may not name the GPU stack, and D40 says a gated module may not hold anything that does not. The two together mean the gate boundary is exactly the GPU boundary, in both directions. **What it rejects, and on what evidence rather than taste.** Option (b), `wasm-bindgen-test` plus a headless runner, stays refused for D39's reason and it is a measurement, not a preference: **zero** tests in this repo require a GPU, `renderer.rs` and `wasm_api.rs` have none between them, and `2.1`'s trapped tests built no `GpuMesh` by their own admission because that needs a `wgpu::Device`. Buying a browser to run tests that need no browser is the wrong trade, and under D22 it is also a new dependency. Option (c), bringing `SETUP-3`'s crate split forward, is refused as premature for the same reason D39 gives — the split is a *packaging* answer to an *addressing* problem, and (d) shrinks what it would have to cover. Option (a) was refused as **unwritable in its own words**: it proposed recording that gated modules are "covered by `cargo check` plus `GATE`", and `cargo check` does not compile `#[cfg(test)]` at all, so (a) would have written the false belief down as policy — the precise failure `IDEA-114`'s own correction found in two places. **This needs work and therefore a row, which is why `IDEA-114` stays `decide` for now.** Two things are outstanding and neither is done here: the rule needs a home an agent actually obeys, which is `AGENTS.md`'s invariant list rather than this table — note that file is `TOOL-22`'s and is now ordered behind `TOOL-28` — and it wants a guard, since this repo's own record (`TOOL-12`, `TOOL-23`, `TOOL-2` shipping green-but-broken) is that an unguarded rule is violated silently, and `crate/tests/purity.rs` already reads source text for exactly this class. A `#[cfg(test)]` module inside a gated file is mechanically detectable. D13 caps promotion at one per pass and `corona.20260807-214742-9c9` had spent it on `TOOL-28`, so the answer is recorded here and in the row's outcome column, and the next `RECUR-IDEAS` pass promotes it first — the same deferral D37 used, which worked: that instruction is what this session executed. |
| D41 | **Process overhead is capped (user-directed 2026-08-08): the idea bar rises to defect/blocker/requirement with a named file and consequence; triage verdicts and corrections are bounded at ~300 chars and rejection needs no premise re-measurement; new idea columns cap at ~500 chars; six process rows (`TOOL-13/16/17/22/26/27`) leave the board; `tasks.tsv` file order IS the priority list with done rows sunk to the bottom; the D18 queue report becomes a verbatim paste of `lint`'s `idea queue` block; session-log entries state the absolute test total from the writer's own `done` run, never a delta; and "You are here" carries no counts or id lists** | The user's instruction — runs take longer every day and too much time goes to ideas, not progress — checked out on every axis measured. Completions ran 19 → 13 → 25 → 5 across the four days while day 4 ran multiple triage/correction sessions; `ideas.tsv` reached 140 rows / 193 KB with **62 open** (4x the flag threshold) and mean triaged-outcome prose near 800 chars; `tasks.tsv` titles averaged 699 chars with 25 rows over 1000; `PLAN.md` reached 892 KB of which ~11.7k of 12.7k lines are session log plus process notes; and 8 of the 23 remaining rows were coordination plumbing. The loop was self-feeding: D34's correction channel plus the "everything you noticed" bar meant every `done` invited more idea-file writes, whose weight made every later pass slower — filing was uncapped while promotion is capped at one, so the queue could only grow. The cuts: `TOOL-16`, `TOOL-17` and `TOOL-22` were **implemented directly** in this session (idea-capture points at `lint`; CI runs `task.sh lint` as its own step; `AGENTS.md` quickstart mints a session id and invariant 1 carries D40's converse). `TOOL-13` is replaced by the one-time reorder plus the standing rule that the file is the priority list — a lint check on ordering gated nothing an agent could not see in `next`. `TOOL-26` is dropped, **reversing D35's mechanism half**: the worktree technique stays recorded (D35, `0.4d`) and may be done by hand, but a subcommand with two-direction selftests was more coordination bash for a case whose own record says waiting cleared it in ~20 s. `TOOL-27` is dropped: the caps land as header conventions — a lint check enforcing prose budgets is more process to police process. D13/D34 are narrowed, not reversed: promotion stays capped at one, corrections stay in the outcome column, but a correction is written only when a premise **flips** — "re-verified, unchanged" stamps are noise (settles `IDEA-121`) — and a rejection may rest on the row's own text (re-measure only what you promote). Settles `IDEA-98` as (a) and `IDEA-122` as absolute-total-at-own-done. `IDEA-46/52/53/70` become `settled` here: their mechanisms were cut or absorbed. Presentation fixes from `IDEA-117`/`IDEA-107` applied in `task.sh` (`next`/`status` clip titles to a first-sentence form, full text still in `show`; `claim` prints its warnings after `show` so they land last on a merged terminal). **What this deliberately does not change**: one-task-per-session stands (its context argument is sound — the fix is cutting fixed overhead, not lengthening sessions); the one-promotion cap stands; `PLAN.md` stays nameable by no row (D32); the sign-off stands; product `decide` rows (`IDEA-44`, `IDEA-77`) stay open for the user. |
| D42 | **The idea queue is archived and no standing triage task remains. `.aurora/ideas.tsv` restarts at the D41 bar holding only the live `decide` rows; the 140-row history is frozen in `.aurora/ideas-archive.tsv` — greppable, never linted, never triaged — and a triage pass runs only when the user asks for one. The session log moves to `SESSIONS.md` with entries capped at ~10 lines. `show` (and therefore `claim`) prints a task's own PLAN.md section, so a NEW row's title stays one line (~200 chars) with the brief in PLAN.md** | User-directed 2026-08-08 ("do ALL necessary changes"), extending D41's tap-narrowing to the structural half. Triage was the sink D41 only narrowed: 59 open rows at ~1 promotion per pass is standing work with no end condition, so the queue is closed rather than drained — accepting that a real defect gets rediscovered at the code site, which costs less than the queue's carrying cost. One row was promoted at freeze (`IDEA-129` → `0.8c`, the gate-oracle f32 defect, re-verified in `geometry/mod.rs` first); everything else is history unless re-hit, and `lint`'s gapless-id check reads the archive's ids as its floor so the `IDEA-24` race stays detectable across the freeze. The session-log move is D32's baseline precedent applied to the other 5,945-line history block: `PLAN.md` drops from 12.7k to ~6.7k lines, and what a fresh session re-reads is now the durable record. The `show` change is what makes the title cap workable — D36 kept titles unbounded because the title was the only channel reaching a claimer; printing the id's own section at claim time IS that channel, so the brief moves to PLAN.md where prose belongs. Existing long titles stand until their rows die; only NEW rows carry the cap. `RECUR-IDEAS` is deleted from the board. D13's one-promotion cap, D34's correction grammar and D41's caps all still bind any pass the user requests. |
| D43 | **An element's `placement` is RELATIVE to its level's frame: world pose = the level's frame (a translation by `(0, 0, elevation)` today) composed with `placement`; an element with no level reads its placement as model-absolute; moving a level moves the elements on it** | Settles `IDEA-77` as **(b)**. User-directed 2026-08-08. It is Revit's behaviour and IFC's `IfcLocalPlacement` chain, and it is what D25's parametric hosting would otherwise re-invent. The D12 asymmetry decided the direction: every placement in the tree is the identity today, so (b) costs nothing now, and (b)→(a) is a non-breaking reinterpretation later while (a)→(b) migrates every stored placement. Constrains Phase 3's tools — the first code that mints elements assigns the level and stores the level-relative pose (`3.3` carries the rule) — and Phase 5's Level/CPlane unification: a level is a datum elements hang from, not a filter derived from a z band. No code changes here; nothing conflicts until the first minting tool, which now has its rule. |
| D44 | **The seed scene lives in Rust: pure data in `crate/src/geometry/seed.rs`, one exported `seed()` in `wasm_api.rs`, and both the chrome and the gate read that single source** | Settles `IDEA-44` as **(a)**, promoted as `GATE-1`. User-directed 2026-08-08. Invariant 6 argues example content does not belong in the chrome, and the measured trap — `crate/tests/gate.rs` `mod seed` duplicating `seedExampleScene`'s constants with nothing pairing them, so a TS edit silently invalidates every "no visible difference" number the gate asserts — dies only when one copy is the source. The gate is a HOST test and `wasm_api.rs` is wasm-gated, which is why the data must live in a pure module both sides can read rather than in the export itself. Ordered BEFORE the surface-rewrite chain (`0.8b` → `2.1a` → `1.3`) for D29's reason: the export surface is rewritten once, against the final form. Option (d) — delete the seed once Phase 3 tools can draw a scene — remains the eventual end state; until then the single source stands and (d) shrinks to deleting one module. |
| D45 | **Every session commits its own work when its task completes: after `done` and the PLAN.md/SESSIONS.md updates, `git add` ONLY the files the session touched (claimed files plus the coordination files) and `git commit` with the task id leading the message. Never push, never amend, never rebase — the user owns the remote** | User-directed 2026-08-08. Four days of work produced ten `[WIP]` mega-commits (~35k lines): no bisect, no per-task revert, and the D41 session had to flag "66 files / ~15k insertions uncommitted" as a hazard in prose because nothing bounded it. Disjoint file ownership is exactly what makes per-task commits safe in a shared tree — two live claims stage different paths. The known seam is the shared docs (`PLAN.md`, `SESSIONS.md`, the `.aurora` TSVs): staging them whole can sweep a concurrent session's uncommitted hunks into your commit. Accepted: commits stay local, content is preserved, and the rule is to check `git status` first and name the sweep in the message when it happens. Agent-side git-write permission is granted repo-locally in `opencode.json` because the user's global opencode config denies git writes; the same file denies push/amend/rebase so the boundary is enforced, not remembered. The full step lives in `AGENTS.md` under "Ending a session". **Superseded by D75** (Stage B of MIGRATION.md, 2026-08-11): the finishing commit is the WHOLE TREE of an isolated workspace, so there is no shared dirty tree to sweep and no sweep to name; the commit ritual it defined lives on only as `task.sh commit`’s simplified form. |
| D46 | **No browser/pixel-level test exists and none is added until `1.3` lands. Accepted and recorded so it stops being re-filed; the agent that finishes `1.3` must put the question back to the user** | User accepted the recommendation 2026-08-08. Every guard is host-side — the wasm legs are `cargo check` only — so a blank canvas is the one failure every gate misses; that is a known, bounded risk rather than an oversight, and the archived queue already carries its shape (`IDEA-99`, pipeline reachability). Deferred rather than closed because the chrome worth driving does not exist until `1.3` puts the command line in the app, and a headless-browser harness is a new dev-dependency: under D22 that is a user decision with a supply-chain cost, and spending it now would guard UI that `1.3`/`3.4` are about to rewrite. REVISIT AT `1.3` DONE: that session's final report must offer the choice — one Playwright-or-equivalent smoke test (canvas non-blank, one command round-trip) versus continued manual checks. Until then, re-filing this gap is a restatement of a recorded decision and does not clear the D41 bar. |
| D47 | **The render chord budget is `ChordBudget` in `kernel/tess.rs` — a metric newtype, 1 mm by default, ceilinged at 16 384 chords per edge — never a field of `Tolerance`; and the segment count is the linear-interpolation error bound `n = ceil(span * sqrt(max|r''| / (8 * b)))` read through `ParametricCurve`, not a formula per carrier** | Taken by `0.5c` 2026-08-08, the decision that row existed to take (`0.5b` left it open rather than freeze it by accident). `Tolerance` answers "are these two things the same" and every kernel algorithm takes it (invariant 4), so a quality knob living there would mean changing what "the same point" means to draw a smoother arc — and at `linear` = 1e-7 m a 1 m quarter-arc wants 1756 chords against 18 at 1 mm. 1 mm is the domain's own drawing tolerance and is sub-pixel wherever a storey is on screen. **Metric, not screen-space, and an argument** (`tessellate_solid_with`): the screen-adaptive budget on the roadmap is then a different *value*, needing no signature change and no dependency on `renderer.rs` from a pure module (**D12**). The bound is a theorem for any C² curve rather than a circle formula, which is what makes `Line` (zero `der2`, one chord) and the NURBS/ellipse variants `carrier.rs` names fall out of the same three lines; its one soft edge is that `max|r''|` is *sampled* at nine parameters, exact for every carrier that exists and an obligation on whoever adds one whose curvature can hide between probes. The ceiling is a bound on the vertex buffer, not a quality knob, and an edge past it is **refused** (`TessError::CurvedEdge`, which survives with that meaning) rather than drawn coarser than promised — silently missing the budget being the same class of lie as silently chording an arc. It is set where the refusal cannot reach real geometry: 16 384 chords is the circumference of a 54 km circle at the default. |
| D48 | **A drawn curve is session-scoped drawing context, not a document object: it lives in a `CurveStore` owned by the tool runner (`command/tools/curve.rs`), and is therefore NOT undoable — a tool that only writes there reports `Effect::Context` and the runner takes no undo record** | Taken by `3.2` 2026-08-08, the decision that row existed to take. The measurement stands: `model/` has no curve representation — `Element`'s geometry is a `SolidId` and nothing in the semantic model describes a wire — so a document-resident curve is `model/` surgery, which `3.2` does not own and which nothing yet needs: `3.3`'s `ExtrudeCrv` is the only consumer on the roadmap and a session-scoped store feeds it. Rejected for the same reason a third option was: storing drawn curves as loose vertices and edges in `Snapshot::topology` would buy undo for free without touching a file this row does not own, but it mints entities that `0.4`'s validator has no rule for and that `0.3`'s derivation-based naming cannot name, quietly extending kernel semantics from a caller — worse than either option the row named. **The cost is stated rather than hidden**: `Line` completes with no undo record, because the ring holds `Snapshot`s and a record for a change outside one would push a snapshot identical to the last, costing the user a Ctrl+Z that appears to do nothing. That is the line D38 already draws around `Session`'s `cplane` and `last_point` — Rhino does not undo the drawing *context* — and it is honest here only because a drawn curve is currently invisible, unselectable and unsaved: nothing renders one. **D12 — the extension**: document-resident curves (Rhino's semantics), reached by promoting the store's entries to `Document` elements, at which point `Line` returns `Effect::Model` and undo starts working with **no change to the runner**, because the record is keyed on the reported effect and not on which tool ran. Filed as `3.5`. Entries are point lists rather than exact arcs for a second reason of the same kind: `extrude` refuses a curved profile edge outright and a swept arc needs a cylindrical `Surface`, which D17 records as unbuilt — so every profile the kernel can consume between now and Phase 6 is a polygon. |
| D49 | **A drawing tool authors its solid in MODEL coordinates, and `Element::placement` states where that authoring frame sits relative to the element's level — the identity with no level, and a world-aligned frame at `(0, 0, -elevation)` with one** | Taken by `3.3` 2026-08-08, the pairing D43 left to the first minting tool. D43 fixed the chain (`world = level ∘ placement`) but not which half holds the geometry, and the two readings are not interchangeable. **(a) author level-relative, placement = identity** and **(b) author in model space, placement = the level's translation inverted** compose to the same world pose, so D12 is decided by what each costs *before* the consumer exists — and nothing applies the chain yet: `Element::set_placement` says so in writing, and Phase 7's regeneration is what will. Under (a) a wall drawn on a 3 m storey renders 3 m low from the moment levels are used, because tessellation reads the solid and not the chain; under (b) the composed transform is the identity, so nothing renders differently today and nothing has to move when Phase 7 lands. (b) is also the honest statement rather than a cancelling trick: the element's local frame *is* model space, and `(0, 0, -e)` is where model space sits measured from the level. D43's stated behaviour falls out — re-elevating from `e` to `e'` shifts the element by exactly `e' - e` — and it is asserted as arithmetic in `crate/src/command/tools/mint.rs`, not as prose. **`model/` is untouched**, which is the other half of why (b) is available: declaring a frame is not moving geometry, which is what `set_placement` already documents. **D12 — the extension is instancing**, the one `Placement`'s own docs name: an element whose geometry is authored in its own frame (200 doors, one solid) differs only in what its placement holds and needs no change here, because this is the rule for tools that author in model space and not a rule about placements in general. **The cost is stated**: an element's placement is not where the element *is*, so a reader wanting that must compose the chain — `crate/src/command/tools/mint.rs#pub fn placement_on` is the one place it is written. |
| D50 | **A swept footprint's `ElementClass` is read from its plan THICKNESS and LENGTH — `2A/P` and `P/2 - 2A/P` — against the sweep: `Slab` when thickness ≥ 2×height, `Wall` when height ≥ 2×thickness AND length ≥ 4×thickness, `Generic` otherwise; `Class=` overrides it** | Taken by `3.3` 2026-08-08, the context rule the Phase 3 checklist has demanded since it was written ("a typed `Wall`/`Slab` element by context"). Measured from area and perimeter rather than from a bounding box because a box is **not invariant under rotation**: a 5 m × 200 mm wall drawn at 45° has a nearly square box and would class as a block, while `2A/P` gives 192 mm whichever way it was drawn. Both are exact for a rectangle (`l × w` gives `lw/(l+w) ≈ w` and `≈ l`), and `length` is positive for every ring by the isoperimetric inequality, so the wall ratio never divides by a negative. **The two rules cannot both hold** — `t ≥ 2h` and `h ≥ 2t` give `t ≥ 4t` — so the order they are tested in decides nothing, which is what stops the rule's meaning from living in an `if`/`else` chain. **`Generic` is a real answer, not a fallback**: a 5 × 4 m block 3 m tall is neither a wall nor a slab, a square-plan prism is a column this rule declines to guess at, and `ElementClass::Generic` is documented as the class for the unclassified precisely so nothing has to invent one. **D12 — this is the seam Phase 7's element types replace**: it is one named function (`crate/src/command/tools/mint.rs#pub fn classify`) taking measurements and returning a class, so swapping a guess for a chosen wall type is one edit, and `Column`/`Beam` — which want a square plan and a horizontal sweep — are additions to that body and to nothing else. The `Class=` override is the user-facing half of the same seam and outranks the heuristic unconditionally; it is not second-guessed, because a user who names a class knows something the shape does not say. |
| D51 | **A stored element colour is `Element::color_override`: non-premultiplied 8-bit RGBA whose components are sRGB-encoded with a LINEAR alpha, and `None` is the absence of an override rather than a stored default** | Taken by `F0a` 2026-08-08. **P5** settled the storage — model-side, per element, bytes not floats, an override channel — and left two things unstated that no consumer can avoid deciding. **(1) What the bytes mean.** Unstated, each consumer guesses: the render mirror (`2.3`) hands the GPU floats through an sRGB *surface*, so a shader value is linear light and a naive `/255.0` would darken every colour, while every source these bytes arrive from — a picker, a hex triple, a DXF true colour — is sRGB. The same file would then round-trip through two different colours depending on who read it. Eight bits is also *why* the encoding is perceptual rather than linear: 8 bits of linear light bands visibly in the shadows, which is what byte colour is sRGB-encoded for everywhere it appears. Alpha is linear because coverage is not a perceptual quantity. **(2) The name.** D20 requires that a stored per-element display value is not *named*, documented or serialized as the final authority, so the accessor is `color_override`, not `color`: Phase 7's resolution over material, layer and override is a **different function with a different name**, so adding it changes no existing call site. `None` stays distinguishable from a stored default for the same reason — only a colour the user actually chose should survive a change of the default the consumer resolves. Invariant 2 does not apply: colour is not geometry, so no f64 kernel value is being narrowed. **The type stays exactly P5's `Option<[u8; 4]>`** and is deliberately not a newtype: the argument for one is real (a bare array cannot carry the encoding this row had to write into a doc comment instead), but `Option<[u8;4]>` is cited by name in `PERSISTENCE.md` §2 and §11, which `F0a` does not own — and invariant 8 says in terms that future-proofing which widens file ownership is a violation with a nicer excuse. **D12 — the extension is Phase 7's layered appearance**; this is one channel of it and its doc says so. |
| D52 | **A right click in the viewport is Enter, and only when the pointer did not travel past a click slop; a right DRAG still orbits** | Taken by `3.7` 2026-08-08, which the brief required to decide this deliberately because accepting a gesture is backwards-compatible and withdrawing one is not (D12). Rhino's convention, and it is *two* rules that are usually quoted as one: the secondary button repeats/ends by click and orbits by drag, and a tool that adopts only the first half takes the button away from the camera. The alternative considered was a dedicated key or a chrome button, and both fail the same way — a CAD user finishing a `Polyline` has one hand on the mouse and reaches for the button under it. **What makes it safe to adopt now** is that it is additive: nothing read button 2 before, `contextmenu` was already suppressed, and the gesture routes to `commandInput("")`, which *is* Enter, so there is one behaviour and not a second copy of it that could drift. **The slop is load-bearing and is the part that is easy to get wrong.** An exact press-equals-release test fails on a mouse that moves a pixel under the force of its own click and on every trackpad, and it fails silently — as an orbit by a hair where the user expected a point. Four CSS pixels, named at `src/lib/components/Viewport.svelte#CLICK_SLOP_PX`; the same test is what lets the LEFT button pick without taking orbit away from it. **D12 — the extension is `2.3`'s selection click and `4.1`'s gumball drag**, which arrive on the same two buttons and must reuse this slop rather than re-deriving one: two disagreeing click thresholds in one canvas is a viewport where picking and dragging mean different things depending on which handler saw the event. |
| D53 | **`claim` REFUSES an owner naming nobody — it does not warn — and `session` RECORDS what it mints in `.aurora/session/<stem>`, so the id survives without an environment variable** | Taken by `TOOL-28` 2026-08-08, which D37 required to settle refuse-vs-flag deliberately and record it. **Refuse, because flag is option (b) re-run.** D37 already rejected "a nudge in `claim`'s output" as a message an agent cannot act on; a warning that still writes `deck-397636` into the owner column leaves the exact defect the row exists to remove, because the damage is not a missing nudge but the *recorded* owner — `mine` cannot find that claim, the duplicate-stem warning cannot fire on it, and stale-claim takeover has nobody to ask. Refusal is affordable only because half two exists: the escape hatch is one command (`session <stem>`), it works for any stem, so nothing is ever unclaimable. Exit 2, checked before the `mkdir`, so a refused claim leaves the board untouched. **Two accepted shapes, deliberately independent.** A vocabulary name, bare or suffixed — D33 keeps the suffix optional, and the migration case (every existing claim, marker and ideas row carries a bare stem) is the common one — *or* anything carrying a minted tag, whatever its stem, because `session` mints for any stem and a `claim` refusing what `session` had just printed would be one tool arguing with another. The vocabulary is therefore a convenience, not a closed set: a seventh name costs one `session seventh` (D12 — the extension named is a vocabulary the user grows, not a rewrite). What is left over is the target: `deck-397636`, `me`, `agent`, `opencode`, `tester`. **The durable half, and what it deliberately does NOT do.** `session` writes the minted id to `.aurora/session/<stem>` — one file per stem, overwritten, so the count is bounded by the vocabulary and no two agents write one path. `claim` with no owner uses it only when exactly ONE session was recorded today; with two or more it refuses and lists them, because five agents share this tree and guessing would attribute one agent's claim to another. Recency is a string compare against the date the id already carries — no `date -d` / `date -j -f`, neither of which is portable to the bash 3.2 floor — so crossing UTC midnight degrades to passing the id explicitly, never to a wrong owner. `$PPID` was measured stable across tool calls (unlike `$$`) and is deliberately NOT keyed on: it is harness-specific, and a shared supervisor would misattribute in silence. The directory carries its own `.gitignore` holding `*`, because the repo `.gitignore` belongs to no row's `files:` column and five agents do not need a permanent untracked path. **Evidence:** the export failure is now measured three times, the third in this row's own session — a variable exported in one tool call read empty in the next, with `env` showing no `AURORA` variable at all. |
| D54 | **Commits go by pathspec — `git commit -m "<id>: …" -- <own files>` — and `git add` leaves the recipe entirely: the commit takes the working-tree content of exactly the named paths and disregards the index** | Settles `IDEA-142`, user choice **(a)** 2026-08-08, over (b) a mkdir commit-lock and (c) status quo. D45's stage-then-commit form breaks on the one index every agent shares, in BOTH directions: between one agent's `git add` and its `git commit` a neighbour's `git add` lands and is swept (measured: 321491f, GATE-1's commit, carried keogram's staged `TOOL-29` files), and an index snapshot staged before a neighbour's commit silently reverts that neighbour at the tip when committed after it (nearly measured the same day: `2.3`'s close-out sat fully staged across another session's commit while this decision was being written). Pathspec commits remove both races by construction — nothing is ever in the index — where (b) merely serialises the window and needs `task.sh` support plus a stale-lock recovery story, which D53's own history prices as days of repair. Two residues, named rather than hidden: two simultaneous `git commit` calls can collide on `index.lock` — benign, retry — and a SHARED file (`PLAN.md`, `SESSIONS.md`, the TSVs) is still committed whole, so a foreign hunk still rides along and D45's "name the sweep or leave it out, silence is not acceptable" still binds for those files. `opencode.json`'s allowlist is unchanged (`git add` stays permitted by config, unused by the recipe). **Superseded by D75** (Stage B of MIGRATION.md, 2026-08-11): a workspace has a private index, so both index races died with the sharing; commits are `git add -A` plus a plain commit, and the pathspec recipe is gone. |
| D55 | **Ideas-queue triage passes run ONLY on a Fable-family model, and a pass may promote up to THREE rows, not one** | User-directed 2026-08-08, revising D13's cap; implemented in the ordering session itself (`drapery.20260808-165511-a9c`) at the user's explicit override of one-task-per-session — D33/D34's same-session precedent. The model restriction is enforced the only place it can be, by refusal at the agent: the running model names itself in its own context while `task.sh` cannot see it, so a non-Fable session ordered to run a pass DECLINES and reports, and the order falls to a Fable session. What does not change at three: D14's ordering still binds — cheap outcomes over the whole list first, promotions last, taken in file order among surviving rows that warrant one — each promotion still carries full task-proposal rigor (claimable row, real deps and files, a PLAN.md brief, `lint` clean), a pass still never judges rows its own session raised, and one pass is still one session, ended after the report. The context-residue risk D13 recorded does not vanish at three; the user accepts it for throughput — the queue was measured outliving one-promotion passes (9 open this morning, 6 of them promotable-shaped, drained by 1). If triple-promotion passes start shipping half-checked rows, that evidence belongs here and the cap comes back down. |
| D56 | **D54 gains its one exception: a finishing session runs `git add` on exactly its own new `.aurora/done/<id>` marker, immediately followed by the pathspec commit that names it. Everything else D54 says stands — no other `git add`, never `-A`/`.`/`-u`, never a bare `git commit`** | User-directed 2026-08-08, answering `IDEA-156` as (a) over (b) drop-the-marker. `git commit -- <path>` refuses an untracked pathspec, so D54's recipe as written exited 1 for every finishing agent; the measured responses were rule-breaks with apologies (`9aa7ecd`, `648f71c`) and silently dropping the marker from the pathspec — eight markers sat `??` in one evening, including tasks whose sessions had ended. (b) was refused because the marker is the board's ground truth: claimed/done state deliberately lives in the filesystem, so an uncommitted marker means every clone shows finished work as claimable, and one `git clean -fd` erases completion history. The index races D54 killed cannot reach this path: it is new, content-final, unique to the finishing task, and named by no other agent's pathspec — sweep-into-a-neighbour's-commit requires a bare `git commit`, which stays banned. The one-time sweep of the eight stranded markers rides the commit recording this decision, named there. **Widened once, on 2026-08-09 by `TOOL-58`** (see its section below): the same `git add`, taken over untracked paths at or under the finishing claim's own `files:` column as well, because a row whose whole output is a new file was otherwise told correctly and uselessly that its work is absent from HEAD. The four properties in the sentence above were re-checked for that case one at a time rather than assumed; the argument, and the containment scope, are recorded there. **Superseded by D75** (Stage B of MIGRATION.md, 2026-08-11): `git add -A` stages the marker with everything else; the five staging classes this exception grew into are collapsed into it. |
| D57 | **The selection set lives in session/app state, not in the `Document`** | User-directed 2026-08-08, answering `IDEA-141` as (a) over (b) document-state. Clicks are not commands: a Document-side set either dirties the one-record-per-command undo ring (`1.2`) or resurrects a stale selection when a snapshot restores, and the CAD convention (Rhino) is that undo never replays selection. `2.3`'s visibility argument does not transfer — Hide/Show ARE commands mutating document state; selecting is the gesture that precedes one. The set keys generational `ObjectId`s and is pruned against the document on every model change, so a restored snapshot cannot leave it pointing at dead or reissued ids (`1.5a` is the reuse evidence). The four Phase-2 selection features (click-replaces/Shift-adds, Delete/SelAll/Hide-selected, outlines, two-way ObjectPanel) remain unfiled by choice; whoever files them reads this row first. |
| D58 | **`PERSISTENCE.md` and `opencode.json` are tracked. What AGENTS.md cites as enforced must be in the repository, and a design record no row owns is still the repo's to keep** | User-directed 2026-08-08, answering `IDEA-153` and `IDEA-155` as commit-both. Both files were untracked since creation: one `git clean -fd` would have destroyed the F-track's only design record (~40 doc-comment citations from `crate/src/persist` point at it), and the push/amend/rebase denial AGENTS.md presents as config-enforced existed only in this working copy. Committed by the triage session the user ordered it of; `opencode.json` was read before committing — permission patterns only, no secrets. Neither file gains an owning row: PERSISTENCE.md stays editable the way PLAN.md is (D32's rule), and opencode.json changes are the user's. |
| D59 | **Finishing commits go through a `task.sh commit` helper that refuses (or drops and reports — `TOOL-55` decides and records which) any SOURCE path a live foreign claim holds; the D56 marker `git add` and `IDEA-157`'s `finished-by:` line move inside it** | Settles `IDEA-163`, user choice **(c)** 2026-08-09, over (a) prose-only and (b) commit-at-done. The evidence that reshaped the options: `.aurora/done/F2` says `finished: 2026-08-08T20:31:44Z` and fe095c8 landed 20:39:37Z — the sweep of `1.4`'s half-written `state.svelte.ts` happened **8 minutes** after `done`, inside a fully compliant ending ritual, and `1.4`'s session (minted 20:37:02Z) had claimed and begun editing the moment F2's marker unblocked the row. So (b) cannot close the window by construction — dependents unblock at the marker, which `done` writes minutes before any commit can land, and no rule was broken so no rule change fixes it. (a) names the correct *behaviour* through the mechanism that measurably fails: prose duties under load are how D35 was violated twice after being written down and how D45's recipe was broken by every finishing agent until D56. (c) is (a) mechanized at the only moment it binds — the helper builds the pathspec from the claim's `files:` plus the coordination files that actually changed, refuses a source path another live claim holds, runs the D56 marker `git add` itself, and writes `finished-by:` when the resolved caller's stem differs from the lock's. The shared docs stay committed whole under D45's name-the-sweep duty — the refusal is for source files only. Caveat named at decision time: a refused path means your finished edits to it ride the neighbour's later commit, an attribution smear in the harmless direction (no half-written HEAD, no wrongly blamed CI), documented by the report line D54 already requires. **Superseded by D75** (Stage B of MIGRATION.md, 2026-08-11): the held-path drop is deleted with the shared tree; what survives is a primary-checkout-only REFUSAL when a dirty path sits inside a live foreign claim (the fe095c8 mixed-configuration), and the claim now outlives `done` until `land`, so a refusal strands no marker. |
| D60 | **The viewport gesture map is Rhino's: when Phase 2's marquee lands, an unmodified left-drag on empty space becomes window/crossing select (L->R window, R->L crossing), and orbit's home is the right-drag that already performs it — until then left-drag keeps orbiting as a placeholder** | Recorded from the 2026-08-09 usability evaluation, user-directed, because gestures are the one accepted-input surface with no registry to reserve forms in: D12's "reserve rather than accept" is enforced mechanically for typed syntax (`parser.rs` reserves `@`), while a drag mapping is only whatever `src/lib/components/Viewport.svelte#function modeFor` returns that day, so every 2.x row that ships builds muscle memory on the current mapping with nothing recording that it is provisional. Today an unmodified left-drag orbits, and the Phase 2 checklist promises "drag L->R = window (enclosed), R->L = crossing" — two statements that collide the day marquee lands, and the collision was on course to be resolved silently by whoever built it. Resolving it toward Rhino now costs nothing: v0 has no installed base, and the orbit's destination already exists — `src/lib/components/Viewport.svelte#Right *drag* still orbits`, recorded at D52 as Rhino's own convention — so the change is a deletion of one placeholder meaning, not a relocation. Resolving it later is a primary-gesture behaviour change after habits and docs accrete. What this does NOT decide: drag starting ON an object (sub-object marquee vs a future direct-drag-move), touch gestures, and the modifier scheme for add/remove during a marquee — those belong to the marquee row's design, bounded by this entry only in that left-drag-on-empty is spoken for. Constrains no live row: `2.9`/`2.10`/`4.5`/`2.11` leave `modeFor` alone, and the marquee row cites this entry instead of re-deciding it. |
| D61 | **Shift is the pan-and-extend modifier, never Rhino's held-Shift temporary Ortho: Shift+drag pans (`modeFor`, shipped), Shift+click will add to the selection (`2.12`), and a temporary-ortho affordance, if ever adopted, arrives on a different binding through the future keymap row — F8 as the Ortho toggle being the conventional companion** | Recorded from the 2026-08-10 usability evaluation, user-ordered, for D60's own reason: gestures have no registry to reserve forms in, so a collision between two seat conventions gets resolved silently by whoever touches the file next. Shift is genuinely double-booked across the seats this repo mirrors — Rhino holds Shift for temporary Ortho while AutoCAD-style seats (and this app, at `src/lib/components/Viewport.svelte#function modeFor`, line 111) spend it on pan, and `2.12` books Shift+click for add-to-selection per Rhino's own selection scheme. Resolving toward the shipped meaning costs nothing now (v0 installed base, and pan must live somewhere on a two-button mouse); resolving later is a primary-gesture behaviour change after muscle memory accretes, and resolving *silently* — a future tool-row reading Rhino's docs and grabbing Shift mid-drag for ortho — would break panning while a command runs. What this does NOT decide: which key the future keymap row gives temporary ortho (F8-as-toggle is named as the reserved convention, not bound — binding more chords was explicitly not `2.7`'s row), and nothing about Ctrl/Alt, which D52/`4.5` already speak for. Constrains no live row: the SnapBar toggle stays the one Ortho control until the keymap row exists. |
| D62 | **The repo migrates to per-agent workspaces, remote-ref claims and branch landing, per `MIGRATION.md` — executed on the `migration` branch under per-session user-override, stage order amended to A → C → B → D (E rolling per stage), progress tracked in `MIGRATION.md`'s status ledger** | User-ordered 2026-08-10 (`fjord.20260810-153122-d59`). Supersedes D11's deferral by D11's own terms: it chose scheduling over isolation "at 2–3 agents" and named worktree isolation "the right answer at 4+", and the user now targets 5–20 terminal-tab agents. The C-before-B amendment is measured, not stylistic: `.aurora/claims/`, `.aurora/ids/` and `.aurora/session/` are per-working-tree scratch (gitignored; two of them self-ignoring), so worktrees WITHOUT ref-claims hand every agent a private claims directory and mutual exclusion silently vanishes — the repo's own `.gitignore` comment has warned exactly this since the claims directory was created. Stage B also absorbs the minimal landing step Stage D was holding (ref-CAS fast-forward of the integration branch, rebase-and-regate on a lost race), because `main` cannot be checked out in two worktrees, so worktree commits happen on detached HEADs and must still reach one integration line. Rollback at every point: `main` is untouched until the user merges the branch, and the board remote is a disposable directory. |
| D63 | **The board remote on a single machine is a bare repository at `../aurora.git`, registered as the remote `board`; `origin` stays the user's, and agents never push to it** (MIGRATION.md Q1, option a) | "The remote" and "my workspace" must be visibly different objects, so no agent reasons about the board by reading its own working tree — the failure mode a `file://` self-reference invites. A sibling path survives adding and deleting workspaces, and `git push`/`fetch`/`ls-remote` against a directory are byte-identical to the multi-machine case, which is what keeps one protocol serving both topologies. The `opencode.json` deny on agent-typed `git push` STANDS: every push to `board` happens inside `task.sh` (the same containment `commit` already uses for `git add`/`git commit`), so the guard keeps protecting `origin` while the board protocol works. |
| D64 | **A landed task is rebased onto the integration branch and fast-forwarded — linear history, no per-task merge commits** (Q2, option b) | The session log and `git log` should tell one story, and a linear log stays bisectable. Safe only after Stage A: rebasing whole-file `tasks.tsv` row-moves and `SESSIONS.md` top-prepends is the pathological three-way-merge input Stage A exists to remove, which makes the stage order a dependency, not a preference. |
| D65 | **The landing agent itself re-runs the `done` gate on the POST-rebase result and lands with a compare-and-swap ref update; a lost CAS is a benign retry, not an error** (Q3, option a) | Today every gate runs at HEAD against everyone's landed work, so the repo has never actually performed a merge; on branches, two green gates over disjoint `files:` can still be red combined (a signature change and a new caller land independently). Gating the merge result is the only placement that tests what will actually be at HEAD, and CAS needs no queue process to babysit. Retries are bounded, and a non-converging loop is itself the signal that too many agents are landing at once. |
| D66 | **The `files:` overlap lint survives the migration unchanged** (Q4) | Git detects textual conflicts at merge time; the lint detects SEMANTIC co-ownership before work starts, is the reason the board has never had a collision, and — under D64 — is what makes rebases conflict-free by construction. It is cheap, and it encodes intent git cannot see. |
| D67 | **Id allocation moves to ref-CAS creation on the board remote (`refs/aurora/ids/<id>`), and ids stay sequential and gapless** (Q5) | Four days of `PLAN.md` and `ideas.tsv` prose cite short sequential ids, and a non-sequential scheme would make every one of those cross-references read worse forever. `mint`'s mkdir loop is already the CAS shape — the ref database is where the same contract becomes multi-machine-atomic (`TOOL-52` unchanged in meaning, relocated in mechanism). |
| D68 | **`SESSIONS.md` is frozen as history; a session's write-up is ONE file under `SESSIONS.d/`, named `<UTC stamp>-<session id>.md`, minted by `task.sh log path`, rendered newest-first by `task.sh log`, and staged at commit by stem match — a neighbour's dirty fragment is left for its own session's commit and named in the report** (Stage A1 of MIGRATION.md) | Every entry prepends at the same top-of-file lines, so under parallel landing `SESSIONS.md` would conflict on EVERY land, forever — the worst case among the four shared docs and the cheapest to fix (append-only log, no ordering semantics, no anchors to break). Freezing rather than migrating follows the repo's own precedent twice over (`BASELINE.md`/D32, `ideas-archive.tsv`/D42) and avoids a 7.4k-line mechanical rewrite nothing needs. Entry rules are unchanged (D41/D42: ~10 lines, what shipped, what the next agent must know, the absolute test total from your own run); fragment citations stay historical and unchecked exactly as the frozen file's were (D32's rule, restated in `SESSIONS.d/README.md`). The stem-matched staging adds the ritual's third and last `git add`, widening D56/`TOOL-58` by exactly one attributable path class — attributable because the session id is IN the filename, which is what the whole-file log could never offer. |
| D69 | **The two row queues are directories of one-row files: `.aurora/tasks.d/<id>.tsv` and `.aurora/ideas.d/IDEA-<n>.tsv`, filename equal to the row's first field (lint-checked both ways), lint waivers in one shared `.aurora/waivers` file, the whole-file TSVs deleted, and the idea queue keeps NO ordering semantics — open rows print oldest-id-first** (Stage A2/A3 of MIGRATION.md, mechanics scripted in `scripts/migrate_tsv_fragments.sh`) | Every session appended to or flipped a status inside two shared files, which is Stage A's named worst case: row MOVES in a priority-ordered file are the pathological three-way-merge input (D64 depends on removing them), and a stale whole-file write already dropped rows on one machine (`IDEA-24`). One row per file makes filings path-disjoint — creating a fragment cannot drop a neighbour's row by construction — makes a neighbour's in-flight filing a NAMED whole file in the finishing commit instead of an interleaved hunk (D45's sweep duty per file), and turns id lookup into a filename read, structurally immune to the awk strnum collision that served `3.1`'s files to `claim 3.10` (measured 2026-08-09). Waivers get one file because neither queue can hold them: `overlap` waivers name TWO rows and `idea-gap` waivers name a row that never existed; rare-append, same conflict class as the decision log. The idea queue drops D13's file-order priority outright rather than porting it: D42 keeps the queue near empty, and a queue that small needs no rank — `lint`'s `next up` is simply the oldest open id. The frozen `ideas-archive.tsv` is untouched (D42), and `mint`/gap accounting span the freeze exactly as before. Fragment integrity is linted (`fragment`/`idea-fragment`: filename/row mismatch, multi-row, empty), because a fragment whose name and row disagree makes `show`/`claim` and the board tell two different stories. |
| D70 | **Board order is DERIVED, never hand-maintained: `status`/`next` sort not-done rows by transitive not-done dependents (most first), ties by wave then natural id, done rows sink; `.aurora/pins` — the user's file, one id per line — overrides the head of the board in its own order, and a pin naming a done or unknown row is a lint finding** (Stage A3's substantive design; supersedes D41's "the file IS the priority list") | Fragmentation forces the question MIGRATION.md names: file order cannot survive one-row-per-file. Three options were considered. A rank FIELD was refused for D13's recorded reason — a self-assigned number inflates to P1 within a week, and every filing would re-litigate it. A standalone ORDER file listing every row was refused because it reintroduces the single shared write-target Stage A exists to remove AND goes stale at every completion. Deriving from the DAG restates the rule the old header already asked filers to apply by hand ("ordered by how much they unblock ... leaves last") — and the hand-kept order had measurably rotted on its own terms the day this landed: done rows headed the file since `GATE-1`, and leaf `1.11` sat above `TOOL-62`, which unblocks eight (`2.13→2.12→TOOL-56→PERF-1→F4d/1.10/3.12/SETUP-3`). Derived order costs no writes, self-updates as dependents land, and reproduced the load-bearing half of the old board exactly: `next`'s top pick was `1.7` before and after the cutover. The pins file covers the genuinely user-ordered cases (the `F4b`-ahead-of-`4.1` shape, `IDEA-159`) without giving agents a rank to inflate: agents never write it unasked. Counting only NOT-done dependents keeps the closure over ~two dozen rows (free in awk) and matches intent — a done row needs no unblocking. Natural id order in ties (`1.7` before `1.11`) matches how the phases are numbered and read. |

| D71 | **PLAN.md's per-task briefs split into `PLAN.d/<id>.md`, one file per id (Stage A4 of `MIGRATION.md`): a brief is created by the session that files its row, printed whole by `show`/`claim`, staged per changed file by `task.sh commit` as a pathspec class of its own (the ritual's fourth `git add`), and scanned by `check_citations.sh` beside PLAN.md; the decision log, phase narrative and coordination prose stay whole in PLAN.md** | The three other every-session files were already fragmented — D68 froze the session log, D69 split the two row queues — and PLAN.md's brief sections were the last shared-write surface: sections inserted mid-file by every filing session, the pathological three-way-merge input Stage A exists to remove. `scripts/migrate_plan_briefs.sh` moved 160 id-headed level-3 sections across 159 ids (TOOL-5 has two; both concatenate in document order), selected by id grammar so `D8`/`Phase`/`Wave 2.5` narrative is structurally out of scope, and proved the split byte-identical by rebuilding the original from a line-run manifest before replacing anything. Measured across the cutover: `status`/`next`/`lint` byte-identical, 681 anchors unchanged. Three anchors INTO PLAN.md had to re-point at the fragments now holding their literals — two were self-satisfying (their referents deleted from PLAN.md long ago, invisible while citer and literal shared one file), which the split surfaced exactly as D24 promises. The five `task.sh` PLAN readers named in the A4 pre-flight inventory each follow: `own_section_of`/`plan_done_convention` read the fragment first and still scan PLAN.md (the five `####` briefs under Wave 2.5 — all done rows — stay in the narrative they sit in, so both homes are live), `xref_of` reports other ids' briefs naming the shown id, `scan_filed_sources` cats PLAN.d into the mint ceiling so D41-era prose-only ids stay burned, and the ideas lint's settled-decision check is untouched because the log stays. The commit rider that re-runs citations now fires on any `PLAN.d/` path, not the literal `PLAN.md` alone. |
| D72 | **Decision numbers are minted, never read off the log: `task.sh mint decision` allocates the next `D<n>` with the same mkdir primitive as the queue ids (TOOL-52), the ceiling scan matches `D<n>` as a whole word, and only a `\| D<n> \|` decision-log table row lands the reservation — prose lands nothing (TOOL-60's rule, applied to a third family)** | A4's ledger row put atomic D-minting in scope: the next number was read off the table exactly as TOOL/IDEA numbers were read off the files before TOOL-52, and the same two-filers-one-number collision follows the moment two sessions record decisions concurrently — which branch-per-task landing (Stage D) makes routine. Word-boundary matching because a substring scan reads `ID37` as `D37`; the boundary is a non-alphanumeric split, which the dashed prefixes cannot use (the dash is inside their ids) and the bare prefix requires. The landed check reads the table row because that row IS the filing, structurally, per TOOL-60: a brief that names a D-number neither lands it nor forgives its burn, so a minted number is listed pending today, is a `mint-stale` finding from tomorrow, and goes quiet the moment the row lands — the selftest holds all three states. |
| D73 | **Stage C of `MIGRATION.md`: live coordination state moves to the ref database of the `board` remote. A claim is a create-only push of `refs/aurora/claims/<id>` (metadata blob: task, owner, started, epoch, nonce), release/done delete the ref, a mint reservation is `refs/aurora/ids/<id>` allocated by the same CAS walk (D67), and every reader does one `fetch --prune` into a `refs/aurora-board/*` tracking buffer per invocation — an unreachable board is a refusal, never a fall-back to local state. `task.sh board init` bootstraps the bare `../aurora.git` sibling (D63), adopts pre-D73 `.aurora/ids/` and `.aurora/claims/` scratch onto the board, and deletes both directories; `status`/`claims` flag claims older than 24h `STALE?`, with takeover unchanged (release, re-claim)** | The mkdir lock was atomic only on one filesystem; in worktrees (Stage B) or clones it silently stops being shared at all — the split-brain D62 reordered the stages to prevent. A ref create has mkdir's exact contract (measured: eight concurrent creates, one winner) and keeps it across machines. Two measured edges are load-bearing: byte-identical blobs share a sha so a re-push of the same content "succeeds" for both racers — the nonce makes identical claims inexpressible — and a lost race has two rejection spellings (`[rejected]` client-side, `[remote rejected] (reference already exists)` under true simultaneity), both of which must read as "lost", not "board broken". Concurrent invocations against one `.git` contend on tracking-ref locks, so the sync fetch retries five times (measured: four concurrent mints left three dead at the first fetch without it). `lint`'s mint block soft-degrades where no board is configured (CI, fresh clones) and SAYS so — reservations are local-board state, and a silent green would hide TOOL-51's case — while a configured-but-unreachable board still dies loudly. Cutover measured: `status`/`next`/`lint` byte-identical, 25 reservations migrated, 755 selftest checks including a two-clone race (one winner, loser told who won), fresh-clone `status`, and the unreachable-board refusals. |
| D74 | **`session` records every mint on the board too: `refs/aurora/sessions/<session-id>` (blob: session, stem, at), created beside the local `.aurora/session/<stem>` identity file, which stays; failure to advertise is a warning, never a refusal. The namespace is the substrate `IDEA-147`'s running-session guards need, accepted by the user 2026-08-10 in Stage C's design question (MIGRATION.md §5)** | The local record answers "whose session am I" — a per-working-tree question that D53 built and B keeps per-worktree — while the board ref answers "what sessions exist", which no per-tree file can answer once trees multiply: IDEA-147 measured a whole session duplicated because a RUNNING claimless session was invisible to `mine`/`claim` guards. Building the namespace now costs one push inside a command C already converts; retrofitting it after B/D is a third migration. The overwrite-guard on the local file keeps its claim check and gains a fail-safe: with no board it preserves the record rather than guess (destroying a holder's recovery record is the F1 incident it exists for). The guards themselves — surfacing running sessions in `claim`/`mine`, warning before a dep lands on a held row — are IDEA-147's own follow-up, not built here. |
| D75 | **Stage B of `MIGRATION.md`: every agent session works in its OWN git worktree. `task.sh workspace <id>` creates `../aurora-work/<id>` detached at the integration line’s BOARD tip, with a PER-WORKTREE build cache (cargo’s default, kept deliberately — see rationale); the finishing commit is the whole tree (`git add -A`, no pathspec); work reaches the integration line by `task.sh land` — a fast-forward-only push of the workspace HEAD to the board’s copy of the branch the primary has checked out, rebasing and RE-RUNNING the done gate on the result when the line moved (D64/D65), bounded retries — and the claim is released AT LAND, when the marker is actually visible on the line; `is_done` is a union over this tree’s markers and the board tip’s; `sync` fast-forwards the primary. Supersedes D35, D45, D54, D56, D59** | Measured before designed (MIGRATION.md §4’s own order), and the cache measurement REVERSED the first design: `git worktree add` 0.065s and 7.9MB; a private target dir costs 19.9s cold and 857MB per tree, a shared one 11.2s first run and 2.1s steady with negligible lock contention (2.6s/2.8s concurrent warm, 4.3s/3.8s rebuild-beside-warm) — and the shared dir was WIRED, shipped, and then caught serving the primary a STALE test binary compiled from a removed workspace’s sources: cargo’s artifact slot is last-writer-wins and its freshness is mtime-based, so a tree whose files are older than another tree’s build runs that other tree’s code, and 16 invariant-gate tests failed reading a deleted path (the benign-looking earlier runs had reused binaries too — identical content masked it). A gate that can test another tree’s sources is unacceptable at any speed, so the target dir is per-worktree: ~20s and ~857MB once per workspace buys gates that only ever test the tree they run in; sccache is the recorded upgrade path. The same incident put RUNTIME manifest-dir resolution into the three scanner tests (purity/shaders/registry_reachability): `env!("CARGO_MANIFEST_DIR")` bakes the building tree’s path into the binary, and any artifact reuse then scans a foreign or dead tree — `std::env::var` at run time names the invoking tree under every caching scheme. node_modules is per-workspace on demand: `pnpm install --offline --frozen-lockfile` took 0.3s for 139MB of store hardlinks, and `verify:supply-chain` passes from a worktree with no node_modules at all. Landing pushes to the BOARD’s branch and never moves the local ref: moving a branch checked out elsewhere leaves that checkout comparing its tree against a commit it never loaded — phantom diffs, and a user commit on top silently reverts landed work — so the primary follows only by its own explicit `sync`. The claim outliving `done` closes the window where a released claim plus an unlanded marker reads as claimable from every other checkout (the duplicated-session shape, IDEA-147’s cousin); landing WIP is allowed and keeps the claim. The retired apparatus guarded ONE configuration — many sessions, one tree, one index — and left with it: exit codes 4/5 and `--wait` remain for the primary flow and are refused in workspaces, where “their claim owns the file, so their edit broke it” would blame an innocent claim for this session’s own cross-file break. The board branch gains `receive.denyNonFastForwards` on local bare boards (belt to the CAS’s suspender; deletes stay allowed — releasing a claim is a ref delete). Selftest 780: create/attach idempotence, status isolation, the full finish in a worktree (real gate), the landing race with rebase-and-regate, the conflict abort leaving HEAD and board untouched, removal guards both ways, sync with residue-claim clearing, twenty workspaces created and removed. |

| D76 | **Session telemetry: every agent session cuts ONE row under `.aurora/stats.d/<opencode-session-id>.tsv` — key-value TSV derived READ-ONLY from the opencode harness's own SQLite database by `scripts/agent_stats.sh`, wrapped by `task.sh stats <ses_id> <who>` which adds what only the board knows (the caller's live claim as task attribution). The step runs between `done` and `commit` so the row lands in the session's own finishing commit; the `session_info` plugin tool hands a session its own `ses_` id (parallel agents make "newest session" misattribution, D73's shape); `stats --backfill [--update]` regenerates every top-level historical row and `stats --report` aggregates. Rows hold tokens (input/output/reasoning/cache read+write, PEAK per-turn context), the harness's cost estimate, a measured time split (`llm_active`/`tool`/`stall`/`idle`, with `question`-tool time broken out as the user's thinking), activity counters (messages, tool calls by kind, failures, patches, compactions), and descendant-subagent burn folded into `sub_*` fields — subagent sessions get NO row of their own, so nothing counts twice. Numbers, ids and titles only — message content never leaves the database** | User-ordered 2026-08-11: plan quota was exhausting fast with nothing recording where, and the orchestration mechanism cannot be tuned on anecdotes. The harness's database already held everything for all 183 sessions to date — backfill was a query, not retro-instrumentation (166 top-level rows landed with this decision; the other 17 are subagents folded into their parents). The time split is MEASURED, not assumed: tool-call windows nest INSIDE assistant-message spans (a 49.5s span carrying 31.7s of tool time), so `llm_active = span − tool − stall`; a `stall` is a ≥30s in-span gap no part window covers, and the database cannot distinguish its causes — permission dialog, provider queue, rate-limit backoff, cache-miss prefill — so the two derived numbers are documented as BOUNDS (llm_active a lower bound on generation, stall an upper bound on waiting). The bound is already load-bearing: the overnight S5 run reads wall 463m = llm 55m + stall 402m — hours of rate-limit backoff no number in the repo could previously see — and peak context (S5: 421k tokens re-billed every turn) is the quota number itself. **Corrected 2026-08-11 by TOOL-84:** that S5 split was wrong in both derived terms, and so was every row's. `state.time`'s start stamp is written at COMPLETION, so a tool part's window collapsed to a median of 4 ms on every day of the corpus — tool execution reached the row as ~0 and was billed to `llm_active_s`, while any call over 30 s ALSO showed as a stall, because its collapsed window left an uncovered gap the length of the call. The call window is the part row's own `time_created`→`time_updated` (measured against deliberate sleeps: 5 s → 5,024 ms; parallel 3 s/9 s → 3,582/9,029 ms), unioned so parallel calls bill once. S5 now reads wall 463m = llm 42m + tool 419m + stall 0m + idle 1m — 6.2 h of it ONE bash call waiting on a human, not backoff — and over 209 rows llm 112.7h→99.8h, tool 48.2h→80.0h, stall 17.4h→0.0h: all 406 "stalls" were tool calls, and no row now shows an in-message gap no part covers. The five figures that read call windows degrade together to `-` when ≥10 calls have a median window under 50 ms, so the next shape change is visible rather than silent. Cut-before-commit undercounts the session's own closing turns by design; `--backfill --update` trues rows up later, which is also why the row is a cached derivation, never the truth. sqlite3 is read-only with a timeout (the live server writes WAL beside every cut); no sqlite3 and no database are the same legible exit 3 — CI's expected degrade, where the selftest box skips as a group (831 checks, 50 of them this mechanism). The board is garnish, not gate, in `task.sh stats`: unreachable omits claim metadata and says so — omission is not D73's sin, because nothing local is presented as board state. **Extended 2026-08-11 by TOOL-86:** `--backfill` no longer CREATES a row for a session that is still running, and says how many it skipped on the same line as what it wrote. The failure it removes is a conflict, not a wrong number — every agent cuts its own row as a new file in its own workspace, so a backfilled row at that path turns their rebase into an add/add conflict on a file they never wrote (TOOL-84's corpus rewrite hit exactly five, all running at that moment, and deleted them by hand). The harness records no session-end event, so liveness is a stated PRESUMPTION from quiet — `session_is_live()`, one named predicate, reading `session.time_updated` against `LIVE_QUIET_S` (30 min, against a measured median longest-quiet-stretch of 171 s over 221 project sessions; the tail is unbounded, so a session mid-human-wait is still written and the header says so). Only creation is skipped: an existing row is refreshed by `--update` as before, because a path already on the integration line cannot be add/added. |
| D77 | **Orchestration telemetry as board refs: every `done`-gate outcome and every `land` outcome pushes one small key-value blob to `refs/aurora/stats/<done\|land>/<task>-<epoch>-<pid>-<rand>` on the board (create-only; uniqueness lives in the ref NAME where claim blobs carry a body nonce). Done events record result (green/red/forced), the failing leg and verdict (own/foreign/unheld), attempts, wait mode and gate seconds; land events record result (landed/conflict/regate-red/max-attempts), races lost, rebases, summed regate seconds, total seconds and whether the completion marker was aboard. `task.sh events [done\|land]` prints rows plus a summary; `events clear --yes` wipes the namespace. Telemetry is NEVER load-bearing: a failed event push is one note line and the ritual continues, and nothing anywhere reads the refs to decide anything. This is the orchestration slice of `IDEA-187`, built instrumentation-first so the Stage-D-or-stop call reads measurements (MIGRATION.md §10); the harness-database metrics in that row stay an analysis-pass call** | The user chose instrumentation-first over building Stage D outright (2026-08-11): two of D's three ledger items were already live in B/C (`LAND_MAX_ATTEMPTS` bounds land retries; `claim` board-syncs before `unmet_deps` over the local∪board-tip done union), so what remained was the soak and the honest accounting — and gate retries, races and regate costs were matters of memory, exactly what MIGRATION.md §10 says must become rows. Board refs rather than committed files because a land-time event cannot ride the finishing commit (it happens after it), and a committed event file would need a land of its own, which recurses; refs cost zero working-tree writes, survive workspace removal, and are visible from every checkout and machine. The 10-agent soak (permanent selftest box, real gates in ten worktrees, disjoint non-crate files) measured through its own events: 10/10 landed in 7 s wall, linear history, zero lost work, zero lost claims — but 40 races and 40 rebase+regate rounds for 10 landings, with 4 agents exhausting the 5-attempt bound at least once and re-running (the documented recovery; regates were warm at ~0.2 s, so real-crate mass landing would pay ~N²/2 full gates). The accounting this buys: CAS landing converges correctly but quadratically under SYNCHRONIZED landing; at realistic rates (sessions land minutes-to-hours apart) contention is 0–1 rebases per land, and branch-per-task as §6 sketches it would not reduce the contention anyway — it lands into the same single integration ref. What would is a landing queue (serialize the rebase+regate behind a lock ref), which is worth building only if real `events` rows ever show soak-like pile-ups outside a soak. |
| D78 | **Stage D of `MIGRATION.md` is not built: the migration concludes at A+B+C (plus the T/U telemetry addenda), per §9.5's stop-here accounting. Of D's original scope, bounded land retries and fetch-before-claim dep revalidation already ship (B/C) and the 10-agent soak ran green under U; the two unbuilt remainders are deferred behind evidence, not rejected — a landing QUEUE waits for real `task.sh events` rows showing soak-like pile-ups outside a soak, and per-task branch refs (in-flight visibility) wait for a need the D74 sessions namespace and live claims cannot already meet. The `migration` branch is ready for the user's UAT fast-forward into `main`; agent boot stays `opencode .` per terminal, unchanged** | The user delegated the §11 call to this session's recommendation (2026-08-11). The numbers say stop: D77's soak measured CAS landing CORRECT under maximum contention (10/10 landed, linear history, zero lost work) and quadratic only when landings SYNCHRONIZE — 40 rebase+regate rounds for 10 simultaneous landings — while realistic rates see 0–1 rebases per land; branch-per-task would not cut that contention (every branch still lands through the same integration-ref CAS), so building it now would add a namespace nothing reads for a bottleneck nothing measures, against the repo's measure-don't-assume standard. Deferring behind `events` evidence keeps the accounting honest: the instrumentation exists precisely so a future pile-up is a row, not an anecdote. The §1 goals are met without D — per-agent isolation (B), machine-independent claims (C), landing gated on the merge RESULT (B's micro-land, D64/D65), one-command-per-tab boot (the workspace is the agent ritual's own first step: 0.065 s create, one-time ~20 s cold build) — and §9.5 pre-authorised exactly this outcome. |
| D79 | **sccache adopted machine-locally (v0.17.0 via `cargo install --locked`), wired as `rustc-wrapper` in `~/.cargo/config.toml` — user-level on purpose: the repo and CI never name it, and deleting that `[build]` block is the whole uninstall; separately, fleet launches are staggered ~2 min apart as operator practice, no mechanism built** | User-accepted 2026-08-11 from the stats evaluation's operator notes (the session that filed TOOL-73..78). D75 reversed the shared target dir for serving a STALE binary (last-writer mtime) and named sccache the recorded upgrade path: it keys on content hashes, so that staleness class is structurally absent, and its failure mode is a loud missing-wrapper error, never a wrong artifact. Measured at adoption: identical host rebuild 22.1 s → 14.1 s with 32/32 cacheable units hit, and `pnpm lint:core` green under the wrapper (clippy is the risky pairing); the deep win is the wasm leg's wgpu tree, which every done gate and every cold workspace compiles. Config is user-level because a repo-committed wrapper breaks CI and every clone lacking the binary. Staggering: the 08-11 burst (7 sessions in 19 min) produced 3/14 land conflicts plus the stall peak; ~2 min spacing removes most of the input while D78 keeps the landing queue correctly deferred behind `events` evidence. |
| D80 | **A tool learns what is selected through `ToolContext::selected_curves: &[DrawnCurveId]`, handed over by `ToolRunner::start` via a `Tool::set_selection` hook called BEFORE `Tool::begin` — not through a `Workspace` field, and not through `Snapshot`. The selection is a SLICE at every layer even though the app's slot holds at most one, and a tool that cannot use several refuses naming the count rather than taking one** | Taken by `3.11` 2026-08-11, whose brief assumed "the selection the core already exposes to tools" and measured that nothing did: `Workspace` and `ToolContext` carried no selection and `App::selected_curve` is `pub(super)` behind the wasm gate, so the row could not be built inside the one file it owned (user ordered the three-file widening). `Workspace` is the better home on the merits — a tool would read the selection at COMMIT rather than at start, which is when it acts — and it is not available: `wasm_api/objects.rs` builds a `Workspace` literal for the app's direct `mint_extrusion` path and belongs to `2.13`, which was claimed by another agent while this row was being read. `ToolContext` is built in exactly two places, both in files this row holds. `2.13` deletes that second minting path outright, so the move to `Workspace` becomes free the day it lands, and the hook is the thing to retire then. NOT `Snapshot`, which D57 already settled: the ring holds it, so a selection there would make Ctrl+Z re-select. Before `begin` because `begin` composes the first prompt and `3.11`'s prompt names the target it resolved — legibility before the distance is typed. The slice is D12 room with a named extension already on the board: `2.12` turns the one-slot selection into a set, and a tool reading an `Option` would be rewritten rather than re-read; it also makes the several-selected refusal writable and TESTABLE today, which an `Option` cannot express. The default `set_selection` is a no-op, which is the hook's one hazard — a dropped call reads as "nothing selected" and silently restores the old wrong answer — so the wiring is pinned by two runner tests, both verified to fail with the call removed. |
| D81 | **The crate is a Cargo WORKSPACE: `aurora-kernel` (`crate/`, whose lib is still the `aurora` crate — pure) and `aurora-wasm` (`crate-wasm/` — `renderer.rs`, `scene.rs`, `wasm_api/`, the WGSL), joined by a one-way path dependency. Invariant 1 is a RESOLUTION ERROR rather than a convention from here: the kernel's manifest names glam, bytemuck and log, and cannot name `wgpu`, `wasm-bindgen`, `web-sys` or `js-sys`. Package name and crate name differ on both sides deliberately — `[lib] name = "aurora"` in the kernel keeps every `use aurora::…`, every test and `crate/examples/dump.rs` valid, and `wasm-pack --out-name aurora` keeps `pkg/aurora.js` unchanged, so `src/lib/aurora/bridge.ts` did not move a line** | `SETUP-3`, executed 2026-08-11 against an idle board, the last row on it. **What the split adds over the target-gated block it replaces, stated narrowly because the row's own brief warned the win had been overstated once:** the `cfg`-gated hole closes STRUCTURALLY — a manifest that cannot name `wasm-bindgen` makes `camera.rs`'s D29 violation class *unwritable* rather than *detected* — the kernel becomes independently consumable (a CLI, a headless geometry service), and the JS surface has one package to own. **The direction of the move was chosen by citation cost, not aesthetics.** Anchored `PLAN.md`/`PLAN.d` citations must resolve in every section, historical ones included, so a moved file rewrites its citations: 262 named the boundary files, against thousands naming the pure ones. So `crate/` keeps the kernel and its paths, and the boundary moved to `crate-wasm/`. **It cost exactly one code change beyond the move, and it is the one an inherent impl on a foreign type always costs (E0116):** `Scene` is a type alias of the kernel's `ObjectStore<GpuMesh>`, so `impl Scene { add_mesh, raycast }` stopped being legal and is now the `SceneExt` extension trait — a newtype was refused because it would have to delegate by hand every method `2.1b` moved out of `scene.rs`, which is the wrapper that move deleted. `wasm-bindgen-futures` stays in the manifest though no line of source names it: `#[wasm_bindgen]` on an `async fn` expands to a path into it. **The camera.rs decision the row was filed to force was already executed** — `0.7b` mirrored `Projection`/`StandardView` under D29 in 2026-08-07 and `crate/tests/purity.rs#const KNOWN` has been empty since, so this row changed `camera.rs` not at all; recorded here so nobody re-opens it. **The host loop is untouched, which is why the gating INSIDE `aurora-wasm` stays:** its GPU dependencies are still `[target.'cfg(target_arch = "wasm32")'.dependencies]` and its three modules still `#[cfg(target_arch = "wasm32")]`, so a host `cargo test --workspace` builds no GPU stack and both packages stay in the default set — 1,426 tests, ~2 s warm. **The gate, CI and `package.json` now name the workspace root** with `--workspace` on every cargo leg, and `cargo fmt` takes `--all`: at a VIRTUAL manifest root a bare `cargo fmt` exits with `Failed to find targets` (measured), which would have read as a rustfmt failure on a clean tree. `crate/tests/purity.rs` kept every check and gained the one the split makes possible: the kernel scan runs with an EMPTY allow-list, `BOUNDARY_MODULES` keeps its other three jobs (export scan, D40 test scan, the `lib.rs` comparison, now against `crate-wasm/src/lib.rs`), and a new test reads both manifests — the kernel's must name nothing forbidden, the boundary's must name wgpu, wasm-bindgen and web-sys, which is the anti-vacuity half. |
| D83 | **The named-CPlane store is DERIVED from the levels, not stored: `Document::named_frames()` yields `(&str, CPlane)` for every level in elevation-then-name order, `Document::frame_named(name)` takes the first EXACT match, and a level's frame is `Level::frame()` = `CPlane::world().elevate(elevation)` computed on demand. No map is stored, `Document` gains no field, `CPlane` still carries no name — and because the store is document state, a named frame IS inside the undo `Snapshot`, which settles what D38 left open** | Taken by `5.2` 2026-08-12, the row's own "decide it deliberately" question. **The store's two consumers do not need storage**: `5.1`'s five verbs are World/3Point/Object/Elevation/Named and `5.4` lists what `named_frames` yields, so every frame either source could offer today *is* a level's. `PLAN.d/5.2.md` says both "a non-horizontal named frame is storable" and, in its D12 paragraph, "do not build that source now"; the second is the specific instruction and D12 itself agrees — leave room, write the code for today. **What storing it now would have cost is measured, not guessed**: a `named_frames` field on `Document` cannot reach `Document::from_parts` without editing `crate/src/persist/doc.rs`, which `5.2` does not own, so it would have defaulted empty there — the exact shape of the defect `F1b` closed, where `3.5`'s curves defaulted empty in `from_parts` and a save/load cycle dropped every drawn curve without a word. A store nothing can persist, nothing can create and nothing reads is worse than no store. **D12 — the extension is the second source**, a saved wall face or section plane (Phase 6): it appends entries to the same sequence, and because an item is `(&str, CPlane)` rather than a `LevelId` or an elevation, every caller compiles unchanged. Filed as `TOOL-106`, which owns the schema question with it. **The costs are stated rather than discovered later**: level names are not unique, so a duplicate resolves to the *first* entry in elevation-then-name order — deterministic under clone, undo and reload, which arena order would not be — and until that second source lands, `CPlane Named` can only ever yield a horizontal frame. `"World"` is deliberately **not** reserved: `CPlane World` is `5.1`'s own verb, and reserving the string would shadow a level a user called that. The lookup is exact, byte for byte, because a case-insensitive form can be added later and cannot be withdrawn (invariant 8). **One correction rode along**: `Level::set_elevation`'s doc comment claimed moving a level does not move its elements, which is the pre-D43 reading; D43 settled it the other way, so the comment now states the chain and records that nothing composes it until Phase 7 (D49), which is why re-elevating still rewrites no coordinate. |
| D84 | **`kernel::ops::subtract` accepts the family where the tool meets the host ONLY through the interiors of the host's faces — no host edge enters the tool, so no host face is ever split, only holed — and every other configuration is a TYPED REFUSAL naming the entities. The result's host faces keep their `PersistentName` unchanged; a face born on the cut is named `(this boolean's FeatureId, FaceRole::Sweep { profile_edge })` with the ordinal taken from a block ABOVE every ordinal the host uses, assigned in the tool's canonical role order** | Taken by `6.1` 2026-08-12, the phase's head. **The family is where the closed form ends.** Plane/plane intersection is exact, and so is everything this row does: a pierce is a segment against a plane, a chord joins two pierces, a section loop is a walk with no choices in it. Splitting a host face is not — it needs a 2D polygon boolean per face plane, with its own degenerate cases — so a tool clipping a host EDGE is `HostCut` rather than a guess. That boundary is the shape openings have: a window is a box driven through the interior of a wall's two large faces, which is why the phase's delivery is inside the family and not outside it. Everything undecidable is refused with the distance measured: `CoplanarFaces`, `Grazing`, `Indeterminate`, `Disjoint`, `HostConsumed`, `AmbiguousSection`, `TangledSection` (a tube, whose section is a loop inside a loop, would leave a free-floating post — refused there), `PiercedVoid`, `ToolFaceHasHole`. **The naming block is a compromise with a named exit, and it is forced by the validator, not by taste.** `crate/src/kernel/topo/validate.rs#fn face_roles` checks an edge's name against the `FaceRole`s of the two faces meeting along it and DROPS the `FeatureId`, so two faces of one shell sharing a role make every edge between them unnameable — and a wall's `Sweep { profile_edge: 0 }` pierced by a window tool's `Sweep { profile_edge: 0 }` is exactly that collision, i.e. the flagship case. `crate/src/kernel/topo/id.rs` reserves "boolean-derived faces in Phase 6" as the `FaceRole` variant that fixes it properly, and that file is `0.3`'s, not this row's. So cut faces borrow the boolean feature's own (empty) `Sweep` ordinal space, offset past the host's: the name is still derived from the INPUTS alone — this feature, the host's role set, the tool's role order — never from an arena slot, which is `0.3`'s actual requirement. `TOOL-108` carries the variant and the one function that changes with it (`subtract::Cut::cut_roles`) — corrected 2026-08-12 from `TOOL-107`, which is the selftest-parallelism row and never held this work. **Neither operand is consumed**, and the result shares no entity with either: `extrude` leaves its inputs alone for the same reason, and `7.0`'s history decides what happens to them. **Nothing is built until everything is checked** — every geometric AND naming question is answered in `Cut::plan`, so a refusal leaves the caller's topology byte-identical, which a generational arena cannot otherwise offer. **The naming block is spent: D86 (`TOOL-108`, 2026-08-13) took the named exit, and cut faces now carry `FaceRole::Boolean { operand_face }`.** The rest of this row stands. |
| D85 | **A named frame that is not a level is a `BTreeMap<String, CPlane>` field on `Document` (`store_frame` / `remove_stored_frame` / `stored_frames`), chained AFTER the levels by `named_frames` so a level WINS a name both sources hold; it rides at the END of the `DOC ` payload as `count | { name | origin | x | y | z } ...` in ascending name order, an empty map writes ZERO bytes, and `SchemaVersion::CURRENT` stays 1** | Taken by `TOOL-106` 2026-08-12, completing what **D83** deferred. **Precedence follows the sentence `5.2` wrote before either source could collide** — the second source is "appended to this sequence" — and appending is the additive reading: adding it changes the answer for no name that resolved before it (invariant 8). A shadowed stored frame is still LISTED, so the dropdown shows it and the shadow lifts when the level goes; refusing a shadowing name belongs to the verb that creates one (`5.1`'s successor), where the refusal is a sentence a user can act on. A `BTreeMap` and not a list of pairs because its order is a function of the NAMES: equal documents encode to identical bytes (§4.3.1) and one name holds one stored frame, so the "which did you mean" question exists only on the levels' side, where names have never been unique. **The schema answer is `7.2`'s, applied to a block instead of a field**: the bytes sit at a position no existing file reaches — nothing could put a stored frame into a `Document` before this row — so no v1 byte changed meaning, `fixtures/v1.aurora` is untouched and both fixture tests still pass. Absence, not a `0` count, spells the empty map, and a `0` count, a repeated or unsorted name and an axis triple `CPlane::from_parts` refuses are all `LoadError::Refused { part: Part::NamedFrame }` — two encodings of one document would break §7.2's content addressing, and a repeat has no defined reading. In `DOC ` rather than a chunk of its own because a stored frame is document content P4's critical-chunk hash must cover, and because a chunk id is `crate/src/persist/file.rs`'s to add — a file `F1d` claimed ninety seconds after this row was. **The one done-condition that landed differently**: the map is defaulted at `Document::from_parts` and filled by the decoder through `store_frame`, the way the relation halves and an element's level already arrive there, because the other two callers of that constructor are in `crate/src/persist/tests.rs` — `F1d`'s file. `3.5`'s data loss was a default NOTHING filled; the round-trip test is the guard here, and `TOOL-119` folds the map into the signature when both files are free. |
| D86 | **`FaceRole` gains `Boolean { operand_face: u32 }` — a face born on the cut of a boolean is a THIRD derivation, neither a cap nor a sweep. `subtract::Cut::cut_roles` mints it in the tool's canonical role order, offset above only the host's own `Boolean` ordinals; the wire spends face-role tag `2` at schema version 1, unbumped** | Taken by `TOOL-108` 2026-08-13, revising D84's compromise through the exit D84 itself named. **The variant alone settles the flagship case.** `crate/src/kernel/topo/validate.rs#fn face_roles` compares an edge's two faces by role with the `FeatureId` dropped, so a wall's `Sweep { profile_edge: 0 }` pierced by a window tool's `Sweep { profile_edge: 0 }` made that edge unnameable — and distinct variants compare distinct, so a cut face and a swept face can now share an ordinal harmlessly. **An offset still remains, in the variant's own number space rather than borrowed from `Sweep`'s**, because a wall that already has an opening is an ordinary host for the second one: both openings' cut faces live in one shell, so the second boolean starts above the `Boolean` ordinals the host already carries. The price is the dependence `6.1` already had — a cut face's name reads the host's boolean roles as well as the tool's — and dropping it would trade a guaranteed-distinct name for a refusal in exactly the nested case Phase 6 exists to serve. **The payload is a flat ordinal, not `Boolean(Box<FaceRole>)`**: one `PersistentName` is stored per topological entity and is `Copy`, allocation-free and asserted ≤ 48 bytes (`padding_is_not_identity`'s neighbours in `id.rs`), so a recursive payload would cost the property D27 bought — and the tool face's own role is not needed to tell one operation's cut faces apart, which is all the payload owes. A **struct** variant for D12's reason, the one `NameRole::Edge` records: union and intersection produce cut faces from the same pair of operands, and if either ever needs to say WHICH operand a face came from, that is a field beside this one rather than a change to the variant's shape. Nothing in it encodes "subtract". **Persistence is additive at schema 1** (`7.2`'s precedent, `persist/doc.rs`): nothing outside `subtract`'s own tests has ever called it, so no boolean face has ever reached a `Document` let alone a file, no byte position in a v1 file changes meaning, and `fixtures/v1.aurora` is untouched. **`TOOL-108` owned one file more than it was filed with** — `crate/src/persist/topo.rs`, added to the row under explicit user sanction — because `put_face_role`'s exhaustive `match` lives in the same crate: a tree with the variant and without the codec arm does not compile, so the two could never have been separate rows. |

| D88 | **An imported terrain `Site` is minted AUTHORED: `F9d` attaches the `TOOL-137` heightfield solid through the existing public setter, with no `Recipe` variant and no third provenance door — the import record the user is shown carries the provenance story in its place** | Resolves `TOOL-136`, user-ordered evaluation decision taken by `kimik3.20260813-173456-bf4`, choosing **(a)** over (b) `Recipe::heightfield` + regen arm and (c) a third provenance door. **The premise was re-verified in code at decision time:** a Derived import is inexpressible — `Recipe` is extrusion-only (`crate/src/model/element.rs#pub const fn extrusion`), `regen::rebuild` replays exactly that and `Element::set_solid` refuses a Derived element while `set_derived_solid` is crate-private (`crate/src/model/element.rs#pub(crate) fn set_derived_solid`), so F9d as briefed could not compile; (a) is the only option that lands F9d with no model change. **(b) was refused on its memory and wire costs, not on taste:** the DEM grid would ride the recipe into every undo `Snapshot` (`crate/src/command/history.rs#pub struct Snapshot` clones `Document` + `Topology` whole) and into the v2 codec — permanent wire format for a provenance story no consumer has yet asked to read; a 2048² grid is ~32 MB per record. **(c) was refused as building the extension before it is needed (D12):** D25's derived-half already has exactly one door, `add_derived_element`, and one caller, `regen`; a second door exists to serve a provenance distinction with no current reader. **What pays for the dropped provenance:** the import *record* — what came in, what datum was assumed, what was refused — is shown to the user at import time, so the D25 audit trail survives in the one place it is read. **The door that stays open, stated explicitly per D12:** nothing here forecloses a later `Recipe::heightfield` migration — an Authored element can be re-minted Derived by a later row, whereas a (b) recipe baked into the codec could not be withdrawn; if provenance proves worth its memory cost, that migration is TOOL-137's follow-up, not this decision. **The accepted cost:** gumball/Move can edit the imported terrain like any authored solid. |
| D89 | **The GeoTIFF DEM backend defers its codec choice; the door stays reserved behind `import_dem`. No dependency lands now: the pure-Rust `geotiff-reader` crate (0.8.1) exists and fits the window+stride scan, but was published 2026-08-13 and is inside D22's 3-day quarantine — and the `.prj` sidecar reader (TOOL-143) closes the same CRS gap on the `.asc` path with zero new dependency** | Taken by `TOOL-139` 2026-08-14, the row's phase one. **The three options the brief names were weighed:** (a) a Rust crate — `geotiff-reader` 0.8.1 (MIT/Apache, pure Rust, exposes `epsg()` and `geo_bounds()` and windowed band reads, the exact shape `DemGrid` fills from; its `tiff-reader` dependency handles the LERC/DEFLATE compression Lantmäteriet's TIFF grid ships). Refused *today* on two grounds, not on merit: published the day before this decision, so `minimumReleaseAge` (D22, 3-day floor, asserted in CI) forbids it outright; and it pulls `ndarray`, `thiserror`, `lru`, `parking_lot` transitively — a real supply-chain cost for a format whose one job the `.asc` backend already does. (b) an in-house minimal reader for the uncompressed/DEFLATE cases — refused as re-implementing TIFF tag-walking and LERC decompression, the hostile-input surface `dem.rs`'s own module header (`crate/src/persist/import/dem.rs`) calls "no allocation on a declared count": a hand-rolled TIFF parser is exactly where that posture breaks, and the repo has no second use for a TIFF reader to amortise it. (c) defer — taken. **The deciding fact is that the gap GeoTIFF was filed to close is already closed cheaper.** `TOOL-139`'s brief says `.asc` "carries no CRS"; but `TOOL-143` (filed the same day, on the board) reads the `.prj` sidecar Lantmäteriet *does* ship beside ASCII exports into `DemHeader::crs_hint` (`crate/src/persist/import/dem.rs#pub struct DemHeader`), which is the horizontal-CRS signal the datum guard needs — with no codec, no quarantine wait, and no dependency. Format coverage (a user holding a TIFF with no `.asc`) is the only thing GeoTIFF alone buys, and Lantmäteriet's elevation service hands out `.asc` as a supported export, so that user has a zero-cost path today. **What this decision obligates, stated so it is not re-litigated:** the day a user arrives with a TIFF-only delivery and no GIS tool to re-export, or the `geotiff-reader` quarantine lapses and its cost is re-weighed against a second real use, this decision is re-opened by a new row — the door `import_dem` reserves (`crate/src/persist/import/dem.rs#pub fn import_dem`, one backend today, "the door is what grows arms") is unchanged and unblocked by this; nothing here widens `DemQuery`/`DemGrid`, per the row's own boundary. **D12 — the room left:** `crs_hint` is typed `Option<&'static str>` today; a GeoTIFF backend filling it from parsed GeoKeys (owned `String`) is the named extension, and TOOL-143's brief already flags the widening. |

| D90 | **The agent seat is flat-rate: dollars are not a scarce resource in this repo's orchestration — user attention, wall-clock, board throughput, context safety and gate-passed quality are. `cost_est` is provenance, never a threshold; every evaluation, routing choice and ritual change prices itself in the five scarce currencies, and question PLACEMENT (pre-claim or post-land, never mid-claim through a long pause) is the pipeline's primary attention rule** | User-stated premise 2026-08-14, decided by `TOOL-168` on the four-seat panel's re-synthesis of all 316 stats rows (`SESSIONS.d/20260814-065643Z-skyglow.20260814-065636-af9.md`). The measurements that make it a decision and not a vibe: 61.7 h of question-tool time is 24.5% of all recorded wall, 46.3 h of it claim-held, 86.5% concentrated in 10 sessions, and it is user ABSENCE, not deliberation (Pearson(msgs_user, question_min) = -0.04; TOOL-108 held a claim 10 h through one overnight question). The user's steering budget — median 1 message/session, ~60-90 messages/day — is the binding constraint on parallelism, so flat-rate buys zero-question autonomous completion, never more mandatory questions. Consequences recorded so nothing re-litigates them: every dollar-denominated flag is dead (the corpus's worst $/line session filed TOOL-73..78 — line metrics misprice coordination work by construction); model routing by task shape stays a RECOMMENDATION argued on wall/attention/gate-pass-first-try (TOOL-165 measures the discriminant; TOOL-163 reports it), never a pin (D55 remains a special case); a premium claimless session is a claim on the user's next decision, so it names the user's order in its first report block; the suspended-claim state (TOOL-167) is the recorded upgrade path whose build trigger is measured claim-held parking, not incident count. What this decision does NOT change: the one-task rule (its rationale is context residue, zero-compaction evidence is currency-independent), D22, the done gate, and the D18/D75/D76 rituals. |
| D91 | **The headless perf-capture harness is its OWN repository that depends on this one — playwright/puppeteer and the flaky headless-WebGPU driver (Chromium `--enable-unsafe-webgpu`) live there, never in this repo's `devDependencies`. The dependency direction (capture repo → this repo) is the decision: this repo exposes the `/perf` counters (TOOL-134, TOOL-240), the harness consumes them from outside, advisory only and never CI-gated** | User decision 2026-08-15, answering IDEA-235's `decide` during the performance evaluation's Do-now. Resolves the D22 tension TOOL-134 deferred: every supply-chain guard this repo has is a pnpm guard (`minimumReleaseAge`, `onlyBuiltDependencies`, the lockfile), and a browser-driver tree would have to be admitted by them — moving the harness out keeps D22 the only npm posture here, and keeps headless WebGPU's recorded flakiness (PLAN.md:2664) off this repo's CI. Tracked as TOOL-245; a counter the harness needs that this repo does not yet expose is a separate crate-wasm row (TOOL-240's shape), not part of the scaffold. What this does NOT change: TOOL-176's browser perf baseline still lands in this repo's probe format so TOOL-239's CI job can later consume the capture repo's *artifact* (a recorded number) rather than drive a browser itself. |
| D92 | **`cp` aliases to Copy; CPlane takes `cpl`** — the AutoCAD/Rhino muscle-memory reflex wins because it is the architect-standard one | User decision 2026-08-15, answering IDEA-251's `decide` during the solstice ideas pass; asked as "which does TOOL-212 register" and answered "whichever is best understood by architects" — Copy is the command an architect's hands type as `cp` from two decades of AutoCAD/Rhino, CPlane is a Phase-5 tool with no taught reflex yet, so `cp`->Copy and CPlane moves to `cpl`. D12: irreversible once taught — the loser's users would have summoned the wrong tool forever, which is exactly why it was a `decide` row and not a silent pick. TOOL-212's brief records it; the alias table registers it. |
| D93 | **`e` aliases to Delete** — the Rhino/ACAD erase reflex is registered; the Delete command's name and the Delete-key route (`AppShell.svelte:112`) are untouched | User decision 2026-08-15, answering IDEA-252's `decide` during the solstice ideas pass. Exact-match-wins keeps both doors (`registry.rs`'s resolution order: exact name -> exact alias -> prefix), so `delete` still resolves by name and `erase` by prefix; nothing is renamed. D12: irreversible once taught — TOOL-212's table ships with the most-typed erase reflex in CAD rather than reserving `e` for a command no roadmap row names. TOOL-212's brief records it; the alias table registers it. |
| D94 | **The chrome's terrain-import report crosses as the completed command's prompt message (`state.svelte.ts`'s `#settleTerrainNotice` reads `PromptState` when the armed `ImportTerrain` ends `Idle`), not as a `TerrainSummary` returned through the command flow — `TerrainSummary` stays `importDem`'s record, for a caller that never asks a question** | Taken by `TOOL-161` 2026-08-15, against its brief's literal reading ("the `TerrainSummary` the command path cannot show is surfaced in the file notice"). **The summary is `importDem`'s whole shape**: it crosses as the return value of the one-call door that takes no window, no datum and no base — every question the command asks is already answered with a default. The menu route the brief exists to wire submits the *command* so the user answers those prompts; piping a summary back through the command flow would either interleave the record with the prompt stream (a new seam in `commands.rs`, which the row does not own) or submit `importDem` instead and delete the very prompting the brief says to keep ("the user answers the window prompt exactly as if they had typed the command"). The sentence the command ends with (`terrain_report`) already carries every fact the notice owes — the datum decision said out loud, the fill, the base, the CRS declaration — and it crosses in `PromptState.message`, the channel the command line already renders; the file notice mirrors it from there. **The trigger is narrow on purpose**: a command ending `Idle` *with a message* is `ImportTerrain`'s shape alone today (`Command::perform`'s contract is that `Some(sentence)` lands in the prompt; every other command ends `Idle` with none), and the armed flag is spent on any ending, so an Escape — no message, nothing imported — shows nothing, which is the truth. **D12 — the room left**: a caller that wants the record without prompts calls `importDem`, whose `TerrainSummary` is untouched and un-mirrored; a typed `ImportTerrain` arms no notice and reports in the command line only. |
| D95 | **Aurora's named IFC4 Reference View consumer is BIMvision** — the free, RV-focused Windows viewer; this is the "real consumer" the `ifc.rs` header's no-IFC2x3-until-named precedent (`crate/src/persist/export/ifc.rs` module docs, "no IFC2x3 … built only when a real consumer is named") was waiting for | User decision 2026-08-16, answering TOOL-228's brief ("the first run names which downstream viewer the user reads with", from the 2026-08-14 eval panel's usability seat). Chosen over Solibri (the model-checking class — stronger QA story, but commercial, and not what the user reads with) and BlenderBIM/web-ifc (closest to Aurora's own browser-hosted direction, but not the traditional consultant viewer). What it obligates, stated so it is not re-litigated: the consumer smoke fixture (TOOL-228's pinned census over the committed document) is the *structural* half of "a consultant's viewer accepts it" — the *visual* half, an actual open-and-read of the emitted `.ifc` in BIMvision, is user-side verification and not CI-gateable (D22 admits no viewer dependency). If an IFC2x3 fallback is ever requested, this row's named consumer is the evidence the request is measured against. |
| D96 | **Paper space is a typed fourth frame, decided ahead of the first sheet row: `PaperPoint` (metres, f64) living in `crate/src/model/paper.rs`, a viewport association by REFERENCE (a viewport NAMES a stored section/CPlane and positions it in paper coordinates — never a baked transform), and a DXF-R2000 pre-transform rule (section viewports emit pre-transformed to the sheet, because AC1015 viewports cannot carry a per-viewport UCS)** | TOOL-288, 2026-08-16, taking the decision the paper-space sequencing rule (the section below) made a precondition of the first sheet row. Paper unit = model unit = **metres**: the DXF writer already pins `$INSUNITS=6` (`crate/src/persist/export/dxf.rs` header), and mm-paper against m-model is the classic 1:1-reads-as-1:1000 import bug, refused on that hazard rather than on taste. The reference shape is what keeps D25's two frames distinct: a baked transform would store model coordinates in a sheet and blur the frame boundary D25 obligates (*"a paper coordinate must never be stored as if it were a model metre"*). The R2000 alignment is named, not lucky: `crate/src/persist/export/plan.rs` already emits section loops flat in the section frame at z=0 — exactly what a pre-transformed sheet consumes. The type SKETCH (`PaperPoint`, its unit named in its doc, and the viewport-by-reference shape) is minted in `crate/src/model/mod.rs`'s map; the frame TYPE and the first consumer land with the first sheet row, per the sequencing rule. D12's named extension: a PDF exporter renders the same sheet model later — the decision is about the FRAME, not the DXF writer. |
| D97 | **Heightfield samples are absolute z, stated once at the type: `elevation(i, j)` IS the model-space z of its sample — never an offset to add `origin.z` to — and every consumer (`Surface::subs`, tessellation, the volume fan, `shell_origin`, the terrain op) reads the grid that way; `origin.z` follows from `subs(0,0)` under a rigid motion rather than contributing to it** | Settled by `TOOL-154` 2026-08-14 (IDEA-234), recorded as a D-entry by `TOOL-300` 2026-08-16 so the rule has a citeable home: the convention had settled a real three-way split (validator vs tess vs volume fan) but lived only in an ideas-row outcome column — one TSV column cannot hold a design rule (IDEA-26's failure mode), and the ideas lint's settled leg found it there. The statement of record is the `Heightfield` type doc ("Samples are absolute z (TOOL-154)", `crate/src/kernel/topo/carrier.rs#struct Heightfield`); the regression pin is an `origin.z != 0` test in `ops/terrain.rs`. D12's named extension: none — a convention, true for every grid the type can hold. |
| D98 | **The display-unit readout lives in the Viewport corner legend, beside `grid 1 m / 10 m` — not in the Toolbar** | User decision 2026-08-16, answering IDEA-278's `decide` before TOOL-331's work began (asked mid-claim, per D90 the pause cost one question before the workspace started). TOOL-331's brief had anchored the readout "beside the CPlane control", but no CPlane control exists in the tree — the panel that filed the row split between Toolbar (send-time gaze, Rhino's status-bar precedent) and the Viewport legend (draw-time gaze, beside the one persistent scale cue the chrome already has). The user picked the Viewport legend: the readout is wanted *while modelling*, not only at export, and the placement dissolves the TOOL-330/331/332 Toolbar file overlap. TOOL-331's row and brief were rewritten in-place before work started (files column `Viewport.svelte` in place of `Toolbar.svelte`); the readout complements the grid legend rather than duplicating it — one says how big a square is, the other what unit the file presents. D12: placement is chrome, reversible — no API or vocabulary is taught. |
| D99 | **The wasm address-space contract is recorded in three columns and the answer today is the first: wasm32-only ships; dual-build (wasm32+memory64 preferred over wasm64) is the correctly-shaped destination, gated on BOTH wgpu v31 adopted AND a Safari-fallback policy (the wasm32 artifact the permanent floor); the reopening trigger is a landed streaming/tiled terrain renderer AND a measured workload still over budget — never "Safari ships memory64"; the capacity constants' owner is `PlatformBudget` (`crate/src/kernel/budget.rs`), whose constructor set is where a landed dual-build lands** | `TOOL-315`, 2026-08-16, taking the decision the 2026-08-16 Innovation panel's evidence made ripe (`PLAN.d/TOOL-315.md` — cited whole so the next pass does not re-verify). **Column one, wasm32-only — the choice.** The wall is terrain import only: an 8192² tile retains ~5.7 GB at stride 8, ~16 GB at stride 1 (formula numbers — the TOOL-176 probe machine OOM'd, exit 143, measuring one), ~9.0 GB whole against the 3 GiB ceiling (`crate/src/persist/import/dem.rs#const RETAINED_IMPORT_CEILING_BYTES`, "one tab-wall (~4 GB) minus the document"). No other code path nears it, and county-scale full resolution crosses the u32 mesh-index format (`crate/src/kernel/tess.rs#fn vertex_headroom`, a recorded decision) *before* any byte budget — full resolution × full extent is a tiling problem (TOOL-149), not an address-space problem, so the address space is not today's binding constraint. **Column two, dual-build — the destination, correctly shaped.** When the trigger fires, two artifacts ship behind a runtime pick (`pkg/` + `pkg64/` + `pickArtifact()` in `bridge.ts`, the shape `PLAN.d/TOOL-316.md`'s re-probe table is built to confirm): the memory64 build buys capacity, the wasm32 artifact stays the permanent floor. **wasm32+memory64 is preferred over wasm64-unknown-unknown**, on the kernel seat's measurement: under wasm64 every `usize`/pointer field doubles (`Vec` 24→48 B) while the three budgets' byte models price 32-bit layouts (`crate/src/persist/import/dem.rs#fn retained_import_bytes`, `crate/src/kernel/tess.rs#fn entry_charge`), so wasm64 reprices every constant at once; the memory64 flag on the existing target buys the same capacity with zero layout change, keeps `panic=unwind`, and needs no build-std — it strictly dominates a Tier-3 target for this codebase. **The preconditions are BOTH named, and today's stack meets neither**: wgpu's wasm64 web backend (PR #9836) merged 2026-07-15, *after* the pinned wgpu 30.0.0 (2026-07-01) — it ships in v31, and TOOL-316's 2026-08-16 checkpoint measured v31 NOT released — so a dual-build is not available on the current pin, full stop; and the Safari policy must be stated before any dual-build ships because Safari has NO memory64 row at all (WebKit bug 300538 NEW/unassigned, no standards position filed — an open-ended holdout, not a version-bounded one), which is exactly why the wasm32 artifact is the permanent floor rather than a migration step. The wasm-feature-detect npm dep stays un-added: D22 makes it a user decision, and it is recorded here as this column's open sub-question. **Column three, wasm64-required — empty, with the reason named**: no workload on the roadmap requires 64-bit *pointers* (as distinct from capacity); if one ever appears it arrives as a new brief with its evidence, and this column is where it lands. **The trigger is fixed as stated, and the refused form is recorded so nobody re-offers it**: "Safari ships memory64" would make this question return every January, because the holdout is open-ended; "import gets big" is already answered by `RetainedVerdict`'s stride advice and TOOL-149 tiling. Filing discipline follows the sequencing seat's conditional-branch rule: deps are unconditional, so the conditional P3 (dual-build runtime pick, `cfg(target_family = "wasm")` gate-widening, per `PLAN.d/TOOL-316.md`) is filed only by this row's claimer IF the trigger ever fires, and must not pre-exist a decision that may void it. **What this does NOT touch**: no code (TOOL-317's `from_address_space` constructor is the recorded extension and stays unbuilt until a column flips — adding it before this record existed would have been building the dual-build through the basement); the f64/f32 split (invariants 2-3 — precision is not the wall); the frame loop (invariant 6). D12's named extension IS the dual-build column: this entry's three-column shape, its two preconditions and its trigger are built so a future v31-era session flips one column instead of re-taking the decision; if the trigger never fires, the record stands as the answer and the room cost one paragraph. |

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

**Amended 2026-08-07 by `0.8a`: done, and the last item above went with it.**
`geometry/extrude.rs`, `box_solid`, `prism` and `plane` are deleted. The ninth
bullet — the oracle cross-check itself — is the one item that could not be kept:
a test asserting "the B-rep agrees with the module we just deleted" has no
subject once the module is gone, and freezing its number would have frozen an
f32 mesh's answer rather than a fact about extrusion. It is deleted too, with the
reason written where it stood; its footprint's volume is still asserted against
arithmetic in `crate/src/kernel/ops/extrude.rs#fn concave_footprint_volume_is_correct`
and in `crate/tests/gate.rs`, which never depended on the oracle being right.
**The B-rep half of D9's list is complete; the `kernel/` re-homing in the third
bullet below is not, and deliberately so** — an exact `Arc` cylinder still needs
a `Surface` variant that does not exist, and nothing is waiting on it.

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

### Roadmap entries from the 2026-08-12 innovation evaluation

Two directions the user accepted from a read-only innovation pass. Neither is a
task row: both are larger than one session, and both have a stated precondition
that is not met yet. They are recorded here so the next agent to reach that
precondition knows what it unblocks — and so neither is re-derived from scratch
a third time.

The same pass produced two board changes, which are *not* here because they are
rows: `TOOL-114` (promote `NameIndex::collisions` to a gate in regeneration) and
a new `TOOL-108 -> 6.2` dependency edge, argued in `PLAN.d/6.2.md`.

#### The paper-space frame is minted before the first sheet feature, not with it

D25 reserves paper space as *"a fourth coordinate frame"* alongside D8's three
and records that nobody has built it. Its obligation is stated there and is
easy to violate silently: *"a paper coordinate must never be stored as if it
were"* a model metre. **Nothing violates it today because nothing has a paper
coordinate** — which is exactly the D12 window, and the window is the point of
this entry.

The substrate is further along than the absence of the frame suggests. The
drafting tier already exists and is deliberately format-free:
`crate/src/persist/export/plan.rs#The plan is flat, and that is the whole design`
turns a snapshot into layer-tagged shapes that `dxf.rs` writes without knowing
what an element is, and its own header names Phase 6 sections as a third source
that *appends to the same list rather than becoming a second writer* (D12). D25's
audit of documentation output found that sections, hidden-line removal and
annotation each re-use a bet already made, and that paper space is the one
genuinely new frame.

So the entry is a sequencing rule, not a design: **whoever claims the first
sheet or viewport row mints the frame type first, in the same change**, and
does not represent a paper coordinate as a `DVec2`/`DVec3` in model space that a
comment promises is really paper. Retrofitting the distinction after sheets
exist means touching every consumer that learned to assume otherwise — the shape
of the `Placement` debt recorded against `IDEA-216`, which was rejected as a
design observation precisely because it has not yet cost anything, and which
gets more expensive per consumer added.

**The decision the rule made a precondition is now taken (D96, TOOL-288).**
Paper space's frame is `PaperPoint`: metres, f64, a type distinct from any
model coordinate so the compiler — not a comment — refuses to store one as the
other. Three findings bound it. (1) **Unit: paper = model = metres.** The DXF
writer already pins `$INSUNITS=6` (metres) and `$ACADVER=AC1015`
(`crate/src/persist/export/dxf.rs` header); mm-paper against m-model is the
classic 1:1-reads-as-1:1000 import bug, and v1 has no consumer that needs it.
(2) **The viewport association is the REFERENCE shape:** a viewport NAMES a
stored section/CPlane and positions it in paper coordinates — never a baked
transform, which would store model coordinates in a sheet and blur exactly the
frame boundary D25 obligates. (3) **The R2000 rule is pre-transform:**
`AC1015` viewports cannot carry a per-viewport UCS, so section viewports are
emitted pre-transformed to the sheet — and `plan.rs` already emits section
loops flat in the section frame at z=0, an alignment worth naming as designed,
not lucky. The type SKETCH lives in `crate/src/model/mod.rs`'s map (a stated
anchor); the frame type and its first consumer land with the first sheet row,
which now has its rule and its answer.

This does not authorise building sheets. D12 leaves room; it does not build the
extension early. The named extension the decision must not foreclose: a PDF
exporter renders the same sheet model later — D96 is about the FRAME, not the
DXF writer.

#### Exact-B-rep IFC import is the high-ceiling direction, and `F2`'s hook is its precondition

`persist/import/` holds one importer, the ASCII DXF parser from `F7`, and
`crate/src/persist/import/mod.rs#names the second importer already` records that
§6.5 names IFC-in as the second — *"and it will arrive beside this one, not
inside it"* (D12). What is shared between two importers is decided when there
are two, not guessed now.

Why this is the direction with the highest ceiling: every browser-hosted IFC tool
on the market is a **mesh** viewer. Aurora is one of very few codebases in a
position to receive an IFC and land it in an exact, validated, f64 B-rep,
because the kernel that would receive it already refuses invalid topology
(sixteen invariants, outward normals by the divergence theorem, a derived
Euler–Poincaré genus) and because the import posture is already written for
hostile input: *"the bytes are hostile, every refusal is typed, nothing panics,
and nothing allocates on a count it read out of the file."* That is a category
difference, not an increment — an imported model you can snap to, cut, and
export exactly, rather than one you can only look at.

**The precondition is the app hook, and it is why this is not a row yet.** The
DXF importer's own header records that
`crate/src/persist/import/mod.rs#Nothing here is wired to anything` — no
boundary, no drag-drop, no `History::push` — and that the app hook follows `F2`'s
surface as a separate filing. A second importer landing before the first one is
reachable from the running app would double the unwired surface rather than
deliver anything. Wire DXF-in first; IFC-in is then an importer beside it, on a
seam that has been exercised.

Out of scope, unchanged from D25: multi-discipline (MEP, structural analysis,
rebar), phasing, design options, worksharing. An IFC that carries those lands
their geometry and drops their semantics, and says so.

### Roadmap entries from the 2026-08-12 cloud-service evaluation

Two more directions the user accepted from a second innovation pass, this one
run under the lens "Aurora as a cloud service for architects." Both are larger
than one session and each has a stated precondition that is not met yet, so
neither is a task row. The board row from the same pass — `TOOL-115`, a
headless validation/conversion service that is `aurora-kernel`'s second
consumer — is not here precisely because it *is* a row.

**`TOOL-115` shipped 2026-08-12**, so both entries below now have a host to
land in: `crate-service/` (`aurora-service`) is the workspace's third member,
depends on `aurora-kernel` and nothing else, and validates or converts an
uploaded document without a GPU. Its brief records what it deliberately does
not do — no transport, no auth, no storage, no IFC import, and no DXF *to*
document, because the importer yields neutral linework rather than a
`Document`.

#### Compare-and-swap sync rides the lineage fields every file already carries

`crate/src/persist/head.rs` reserves 56 bytes per file — `DocumentId`,
`revision`, and `RevisionHash` — and documents the extension by name: *"a sync
service does compare-and-swap on the parent revision and detects forks with
zero migration, because every file ever saved already carries the fields."*
Locally today they are only a lineage stamp. The direction is multi-device and
collaborative document sync where the server accepts a blob only if its
declared `parent` matches the stored HEAD.

**The precondition is a second live writer, and it is a product decision
before it is a task.** The app is single-writer in one tab; there is no
concurrency profile to build the protocol against yet. Building CAS sync now
would guess at the merge semantics. The 56-byte investment is exactly what
makes waiting free — every file already carries the fields, so adopting the
extension later costs no migration. When the product gains a second writer
(a share link, a second tab against one document), the fields are waiting.

One substrate gap is worth naming now so it is not discovered mid-build: undo
history is a per-session ring of **full snapshots** (`command/history.rs`,
`Snapshot { document, topology }`), not operation deltas. That is correct for
single-user undo and wrong for merging concurrent edits, which needs deltas.
It is this entry's child, not today's work.

#### Server-side derived-element regeneration is a hosted parametric engine, gated on TOOL-114

`crate/src/model/regen.rs` is pure and host-tested: it rebuilds a derived
element's solid from its recipe with the element's identity and every
`PersistentName` intact, so *"a downstream reference re-resolves through
`NameIndex` rather than the stale `FaceId`"* — the FreeCAD topological-naming
failure, avoided. A service that re-runs recipes server-side ("recompute this
wall's openings against an updated site model") is a genuine differentiator.

**The precondition was `TOOL-114`** — promoting `NameIndex::collisions` from a
query to a gate in `regen::rebuild`, shipped 2026-08-13. A hosted regeneration
that silently produces colliding names is worse than none, and the gate is
what makes the refusal typed (`RegenError::Ambiguous`) rather than silent.
This entry is still gated on Phase 7 being broad enough to be worth hosting.
Real ceiling; wrong quarter.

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
  - [x] **0.2b The segment-intersection primitive's shared home** —
        `kernel/geom/intersect.rs`. Done 2026-08-08. `0.4g` decided this
        predicate is **shared, not duplicated**, and could not act on it: it
        owned `kernel/ops` alone. This row is that move, and nothing else — the
        four leaves `segments_cross`, `straddles`, `side_distance` and
        `segment_distance`, plus `Crossing`, `FlatEdge` and `edges_cross`, now
        live in `crate/src/kernel/geom/intersect.rs` and `extrude.rs` imports
        them. Six of `0.4g`'s eleven tests moved with their subject unedited;
        the other five test the traversal or a whole profile and stayed. The
        traversal `crate/src/kernel/ops/extrude.rs#fn check_crossing_segments`
        stayed too, by the row: rings, ordinals, adjacency and three
        `ExtrudeError` variants are `ops`-shaped, and the two consumers still to
        come — `check_loop_containment` in `validate.rs` (`IDEA-69`) and
        `snap.rs`'s unbuilt `Intersection` — want the verdict and none of that.
        `FlatEdge` stays an enum over one variant and `edges_cross` a dispatch
        on a pair of them, unbuilt arc arm and all (**D12**), with one added
        test pinning the dispatch as a pass-through so the seam cannot drift
        before the second variant exists. No behaviour change, 749 passing.
- [x] **0.3 Stable topological naming** — `kernel/topo/id.rs`. Two layers:
      `EntityId` (generational arena handle, landed by `SETUP-2` per D10) and
      `PersistentName { from: FeatureId, role: NameRole }` — derivation-based, so
       it survives a rebuild that reassigns arena slots. `NameRole` is
       `Body | Face(FaceRole) | Edge { faces } | Vertex { faces }`: faces carry
       the derivation, everything else is named by the *set of faces that
       generates it*, canonically sorted. See the `0.3` notes for why. (The two
       fixed arities `[FaceRole; 2]` / `[FaceRole; 3]` became a `FaceSet` in
       `0.3b`.)
  - [x] **0.3b Bounded `FaceSet`** — `kernel/topo/id.rs`. Done 2026-08-07.
        D27's type: a canonical, sorted, distinct, non-empty, `Copy`,
        allocation-free set bounded by `FaceSet::MAX = 4`, so a four-face vertex
        and a three-face non-manifold edge are now *nameable*. **`PartialEq`,
        `Eq`, `PartialOrd`, `Ord`, `Hash` and `Debug` are hand-written over
        `generators()` and none is derived** — that, not the bigger array, is the
        row: `padding_is_not_identity` pins that two sets with the same
        generators and different trailing bytes are one value at all three levels
        (`FaceSet`, `NameRole`, `PersistentName`), which is what makes raising
        `MAX` a non-event for every stored name. `MAX + 1` refuses rather than
        truncates. `NameRole::edge`/`vertex` keep their signatures; `edge_of`/
        `vertex_of` are the general forms, with minimum arities 2 and 3 so the
        variant still carries the dimension. `PersistentName` measures **44
         bytes**, exactly as the design notes predicted; the budget assertion was
         restated at `<= 48`, not deleted. 6 new tests, 596 passing.
  - [x] **0.3a `NameIndex`** — `kernel/topo/name_index.rs`. Done 2026-08-07.
        The naming *mechanism*, where `0.3`/`0.3b` were the naming *type*:
        `NameIndex::build(&Topology)` walks the four named arenas and answers
        `PersistentName -> Option<EntityRef>` (`resolve`), plus a typed lookup
        per kind. **Built from the arenas, never maintained incrementally** —
        the index is a snapshot and a mutation invalidates it whole, because a
        stale index answers with a moved-on handle and the lookup *succeeds*.
        The **arena** decides an entity's kind and the **role** only decides
        which arena `resolve` searches, so a mislabelled entity is honestly
        unreachable rather than silently reclassified. A name carried twice in
        one arena resolves to **neither** and is reported by `collisions()`. 10
        new tests, 612 passing; 4 deliberate mutations, 4 caught.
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
  - [x] **0.4d Profile containment** — `kernel/ops/extrude.rs`. Done 2026-08-07.
        The prevention half of `0.4c`: `extrude` now refuses a hole that is not
        inside the boundary, and two holes that overlap, before the first
        `add_vertex`. Three additive `ExtrudeError` variants —
        `crate/src/kernel/ops/extrude.rs#HoleOutsideBoundary`,
        `crate/src/kernel/ops/extrude.rs#OverlappingHoles` and
        `crate/src/kernel/ops/extrude.rs#IndeterminateContainment` — the third
        because a corner within `join` of a ring is *undecidable*, not outside.
        `crate/src/kernel/ops/extrude.rs#fn check_hole_containment` projects onto
        a frame taken from the outer ring's own first segment and takes a winding
        number; it runs **after** `check_coincident_corners`, which is the more
        precise diagnosis of the same band. 14 tests, all 7 rejection-side ones
        confirmed to fail with the check removed.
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
  - [x] **0.4f Arity ceiling** — `kernel/topo/validate.rs`. Done 2026-08-07.
        `Defect::NonGenericVertex` is now
        `crate/src/kernel/topo/validate.rs#UnnameableVertex` and fires only
        **above** `FaceSet::MAX`, carrying `faces` *and* `ceiling` so the first
        refusal is evidence for raising the constant (D27). A four-face vertex
        validates clean and still has its name cross-checked. Below three is no
        longer an arity defect and is not thereby accepted: it means an open
        shell, already reported per edge, and the vertex's name still fails the
        adjacency comparison. New fixture
        `crate/src/kernel/topo/validate.rs#fn pyramid` — D27's own example, since
        every `test_shapes` solid is a prism whose every vertex meets exactly
        three faces. 3 tests, both sides of the ceiling mutation-checked.
  - [x] **0.4g Segment-level profile validation** — `kernel/ops/extrude.rs`.
        Done 2026-08-07. `extrude` now refuses a profile whose *edges* cross,
        which no corner test can see: a ring crossing itself, two rings
        interpenetrating with no corner of either inside the other, and a hole
        leaving a concave boundary through its reflex notch. All three built
        clean before this, reporting 1.5 m³ where no solid exists, 88 m³ against
        89, and 2.7 m³ against 3.2 — with `validate_solid` reporting **nothing**
        for any of them, since `0.4c`'s `check_loop_containment` reads corners
        too and shares the gap rather than backstopping it.
        `crate/src/kernel/ops/extrude.rs#fn check_crossing_segments` runs the
        straddle test over every pair of edges not sharing a corner, with the
        margin taken as a **distance** so it cannot scale with edge length, and
        adds `crate/src/kernel/ops/extrude.rs#SelfIntersectingRing`,
        `crate/src/kernel/ops/extrude.rs#CrossingRings` and
        `crate/src/kernel/ops/extrude.rs#IndeterminateCrossing`. It runs
        **after** containment, which keeps the more specific diagnosis. The home
         of the primitive is decided and recorded in this row's section — shared,
         with the move to `kernel/geom` a filed row, since this row owns
         `kernel/ops` alone. 11 tests, 6 mutations, no survivors.
  - [x] **0.4h Volume about a local origin** — `kernel/topo/topology.rs`. Done
        2026-08-07. `crate/src/kernel/topo/topology.rs#pub fn signed_volume` fans
        each shell about a **shell-local** origin, supplied by the new
        `crate/src/kernel/topo/topology.rs#fn shell_origin` and subtracted inside
        `crate/src/kernel/topo/topology.rs#fn fan_volume` before the cross
        products. The row was measure-first and the premise held far harder than
        it was filed: a 1 mm cube at 9999.9 m measured **-8.85e-5 m³** against a
        truth of 1e-9, and a 1 cm cube **-1.10e-4** — wrong magnitude *and*
        wrong sign, so `validate` reported both correctly wound solids as
        `InvertedShell`. Now 6e-10 relative, which is the input quantisation and
        not the sum. The origin is per **shell**, never finer: translation
        invariance is a property of the closed sum, so a per-loop origin would
        return a wrong answer rather than an imprecise one. Public signatures,
        `validate.rs`'s two absolute-coordinate readers and the render offset
        (D8) are all untouched. 3 tests, each verified red against the previous
        implementation.
  - [x] **0.4i Shared fixtures gain a placement** —
        `kernel/topo/test_shapes.rs`, `kernel/topo/topology.rs`. Done
        2026-08-08. `crate/src/kernel/topo/test_shapes.rs#pub struct Placement`
        is where a fixture is built — `ORIGIN`, `at`, and `far_corner(extent)`
        carrying `0.4h`'s **9999.9-not-9000** warning — and
        `crate/src/kernel/topo/test_shapes.rs#pub fn prism_placed` and
        `crate/src/kernel/topo/test_shapes.rs#pub fn box_with_cavity` take one.
        `topology.rs`'s local `prism_at` and `far_corner` are **deleted** and
        its three far-from-origin tests run on the shared builders; all three
        were re-verified red against a world-origin fan. `box_with_void`,
        `box_with_void_shifted`, `prism`, `box_solid` and `holed_prism` keep
        their signatures and their entity-for-entity output, which a test
        asserts. An opaque `Placement` rather than a `DVec3` (**D12**) so the
        non-`+Z` sweep the module header already names arrives as a constructor,
        not as a signature change across files no one task owns. 3 fixture
        tests, 784 in the suite.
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
  - [x] **0.5c Curved edges refined** — `kernel/tess.rs`. Done 2026-08-08.
        `ChordBudget` (**D47**) is the render quality knob, not `Tolerance`:
        1 mm by default, ceiling 16 384 chords per edge, and an argument to
        `tessellate_solid_with` so a screen-adaptive budget later is a value and
        not a signature. The segment count is the linear-interpolation error
        bound read through `ParametricCurve`, so a line still takes one chord and
        the next carrier needs no new formula. Rings now walk the edge uses —
        corners from the vertices, interiors from the curve, samples reversed for
        a reversed use so shared arcs stay watertight. `CurvedEdge` remains as
        the fail-closed channel for an edge that cannot meet its budget. 8 tests,
        7 deliberate mutations caught.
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
  - [x] **0.7b Invariant 1 cleared in `camera.rs`** — `camera.rs`,
        `wasm_api.rs`, `crate/tests/purity.rs`. Done 2026-08-07 (**D29**).
        `Projection` and `StandardView` drop their `cfg_attr`-gated
        `wasm_bindgen` and gain annotated mirrors in
        `crate-wasm/src/wasm_api/mirrors.rs#Mirrors of pure types that cross to JS`, converting
        with `From` in both directions. **`crate/tests/purity.rs#const KNOWN:
        [KnownViolation; 0]` is now empty**, which is the acceptance signal: the
        repo has no recorded exception to a non-negotiable invariant. The
        JS-visible surface is unchanged and was *measured*, not assumed — `pkg/`
        was regenerated and the `.d.ts` diff is JSDoc text only, with
         `Perspective = 0` / `Orthographic = 1` and `Top = 0` … `Iso = 6`
         preserved, and `pnpm typecheck` clean. See the Session log.
  - [x] **0.7c `addExtrusion`'s footprint widens to f64** — `wasm_api.rs`,
        `src/lib/aurora/state.svelte.ts`. Done 2026-08-07 (**D30**).
        `add_extrusion` took `&[f64]`, the
        `f64::from` widening in its `chunks_exact(2)` map went, and the
        chrome built a `Float64Array` (quoted, not cited: `2.13` deleted the
        export itself with the panel cards that called it). **The module-header exception paragraph
        is deleted in the same edit**, which is half the decision: a header
        documenting an exemption that no longer exists is the next agent's false
        premise. The caller-facing TS signature is unchanged (`number[]`), so
        `src/lib/components/ObjectPanel.svelte` and the seed scene were
        untouched; `pkg/` regenerated to `footprint: Float64Array` and
         `pnpm typecheck` is clean. The last f32 on the way *in* is gone, so
         invariant 2 now holds at the boundary as well as in the kernel.
  - [x] **0.7d Wheel zoom dollies toward the cursor — core half** —
        `camera.rs`, `crate-wasm/src/wasm_api/view.rs`. Done 2026-08-11.
        `crate/src/camera.rs#pub fn zoom_toward` holds a world anchor's screen
        position through a dolly by moving the pivot to
        `anchor + k * (target - anchor)`; the eye then slides *along* the cursor
        ray, which preserves the anchor's NDC under **both** projections with no
        branch, and `k` comes from `crate/src/camera.rs#fn scaled_distance` — the
        single copy of the zoom factor — so a step into the distance clamp holds
        the anchor exactly instead of over-shooting. The anchor is the surface
        under the cursor, else the plane through the pivot facing the camera
        (`crate-wasm/src/wasm_api/view.rs#pub(super) fn zoom_anchor`): the ground
        plane was rejected because an elevation view's rays run parallel to it.
        `crate-wasm/src/wasm_api/view.rs#pub fn zoom` widened with `Option<f64>`
        pixels rather than gaining a `zoomAt` sibling — `TOOL-53` refuses an
        export with no caller, and `Option` renders as an optional TS parameter
        so the existing one-argument call still compiles. **The chrome half is
         `0.7e`**, not an omission: `Viewport.svelte` reaches the core only
         through
         `src/lib/aurora/state.svelte.ts#zoom(amount: number, xDevicePx?: number, yDevicePx?: number)`
         — one argument wide on the day this row shipped, widened by `0.7e`
         below — which this
         row does not own, and adding it here measured 8 `lint` overlap findings
         against the `state.svelte.ts` chain (user-directed 2026-08-11). Until
         `0.7e` lands the wheel keeps today's pivot-centred meaning. 1286 tests.
   - [x] **0.7e Cursor-anchored zoom reaches the viewport — chrome half** —
         `src/lib/aurora/state.svelte.ts`, `src/lib/components/Viewport.svelte`.
         Done 2026-08-11. Two edits, no new export and no camera math in the
         chrome: the wrapper's `zoom` takes the cursor as two optional device-px
         numbers and forwards them to the core's `Option<f64>` pair, and
         `src/lib/components/Viewport.svelte#function onWheel` passes the wheel
         event through the file's own
         `src/lib/components/Viewport.svelte#function devicePixels` — whose
         parameter widened from `PointerEvent` to `MouseEvent`, the ancestor
         `WheelEvent` shares, so the dpr crossing has exactly one copy (`3.9` and
         `4.4` each shipped a constant in the wrong unit by copying it). The
         absent cursor still means the pivot dolly: `undefined` reaches the core
         as `None`, and no canvas-centre fallback was invented for it. So
         `0.7d`'s anchor solve is now reachable from the app — a wheel step over
         a corner keeps that corner under the cursor — and the behaviour rests on
         `crate/src/camera.rs#fn zooming_toward_an_anchor_holds_it_on_screen`
         rather than on anything host-untestable here. `pnpm build:wasm:dev` then
         `pnpm typecheck`: 0 errors, 0 warnings; 1361 tests.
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
  - [x] **0.8a D9 finished: `geometry/extrude.rs` is deleted** —
        `geometry/`, `crate/tests/gate.rs`, `kernel/ops/extrude.rs`. Done
        2026-08-07. The f32 model-geometry path is **gone**: the module, plus
        `box_solid` / `prism` / `plane`, plus the last two callers keeping them
        compiled. `ground_quad` stays — a render primitive, and
        `crate-wasm/src/renderer.rs#primitives::ground_quad` is its live caller —
        and `triangulate.rs` stays because `kernel/tess.rs` uses it. 13 tests
        left with the code; `geometry/` no longer builds a `MeshData` that
        anything models with. See the Session log for the two judgement calls:
        the retired oracle's numbers, and the one foreign file this needed.
  - [x] **0.8b the overlay has a producer, and a space** — `geometry/mod.rs`,
        `wasm_api.rs`. Done 2026-08-08. Overlay positions are **render space**,
        said in the type: `wireframe` takes a `RenderPlacement`, so `IDEA-40`'s
        render-space-mesh-through-a-model-space-matrix no longer compiles, and
        the offset is subtracted exactly once, before a point reaches
        `OverlayLines`. `wasm_api.rs` gained the wireframe producer — `clear()`
        and refill per frame from the meshes `TessCache` already holds, no second
        copy — behind `setWireframe`, off by default. The pinning test moves the
        render origin ~15 km, because at `RenderOrigin::ZERO` a double
        subtraction, a single one and none at all are the same picture.
  - [x] **0.8c `signed_volume` fans about a mesh-local origin** —
        `geometry/mod.rs`, `kernel/tess.rs`. Done 2026-08-08. `0.4h`'s fix one
        level down and in f32, and measure-first like it: a 5 cm detail 952 m
        from a render origin *derived the way the application derives it* read
        **-7.19e-4 m³** against a truth of 1.25e-4 — five times the size and the
        wrong **sign**, which `crate/tests/gate.rs` reads as a mesh wound inward
        and `mesh.wgsl` culls into a hole in the world. Invariant 3 does not
        cover this: `RenderOrigin` snaps to a 1024 m grid and centres the *whole*
        site, so a small feature at a site's far corner is still hundreds of
        metres out. The origin is the first vertex and is per **mesh**, never
        finer. The gate's oracles are unchanged — the fix made them exact, not
        different. Residual is now 7e-4 relative and it is the f32 *input*, not
        the sum. File set widened by `kernel/tess.rs` (user-directed, below).
- [x] **0.9 Tooling** — `pnpm lint:core` = `cargo clippy --all-targets -D
      warnings` + `cargo fmt --check`. Done 2026-08-05. Fixed 3 pre-existing
      clippy lints in `camera.rs` tests and applied `cargo fmt` crate-wide as
      the baseline. CI landed 2026-08-05 as `TOOL-2`:
      `.github/workflows/ci.yml` runs `test:core` + `lint:core` + wasm32 +
      `typecheck` + `shellcheck` + `scripts/task_selftest.sh`. `TOOL-14` added
       `scripts/check_citations.sh` (D24) on 2026-08-06: every `file#anchor`
       citation in `PLAN.md` resolves, no live section cites a line number, and its
       own `--selftest` runs first so the gate cannot pass vacuously.
       `TOOL-92` widened it to **source comments** on 2026-08-11, which is where
       the rot actually was: `TOOL-64` deleted a file and 38 doc comments went
       on citing it for days, because a comment cannot fail a build (`TOOL-89`
       swept them; archived `IDEA-113` was the same class). It now reads every
       `///`, `//!`, `//` and line-opening `#` comment under `crate/src`,
       `crate-wasm/src`, `crate/tests` and `scripts/` — 665 citations, +0.2 s —
       under two rules the plan half does not have: a **bare** path is checked
       (all 38 sites were bare, so an anchor-only scan would have caught none),
       and it resolves **by name** rather than by path, because only 158 of
       those 665 are root-relative and the rest name a file the way their author
       holds it in mind. Prose ABOUT a file that is gone says so with a
       `cite:unchecked` marker in its paragraph. Every one of those choices, and
       the seven transitional waivers for sites in files that row could not
       edit, are argued in
       `scripts/check_citations.sh#Source comments are scanned too`.
       `TOOL-12` added `crate/tests/purity.rs` on 2026-08-07: **invariant 1 is a
       test**, failing when any module outside `renderer.rs`/`scene.rs`/
       `wasm_api.rs` names the GPU or DOM stack in any form, `cfg_attr` included.
       It reads source text because no compiler-based check can see this class —
       the host compiles a target-gated attribute out and the wasm32 leg accepts
       it, so all four legs of `done` used to pass on a violation. It shipped
       over a red tree with the one violation frozen in `KNOWN` rather than
       `#[ignore]`d — see the Session log for why — and `0.7b` cleared that entry
       on 2026-08-07, so `crate/tests/purity.rs#const KNOWN: [KnownViolation; 0]`
       is empty and the invariant holds with no recorded exception.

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
  - [x] **`1.7` a bare number is read in the display unit** — `parser.rs`,
        `session.rs`, `wasm_api.rs`. Done 2026-08-11. `1.6` made the unit
        visible and left typed bare input in metres, so a millimetre document
        still turned `3500` into a 3.5 km wall. The parser now **tags** every
        length it lexes — `crate/src/command/parser.rs#pub enum Length`, one
        case per component, polar distance and bare number — and the session
        resolves the untagged ones against a unit it is *told*
        (`crate/src/command/session.rs#pub fn set_display_unit`), which is the
        fourth resolution its module header owed the parser. Storage stays
        metres; `Session` still holds no `Document`. See `PLAN.d/1.7.md` for
        the three sub-decisions: the tag as a type, the per-event telling, and
        `Expect::Number` settled as a length prompt.
  - [x] **`1.10` aim with the pointer, type the length** — `session.rs`,
        `acquire.rs`, `wasm_api/pointer.rs`. Done 2026-08-11. `1.1` reserved a
        bare number at a point prompt for "a length along a locked direction,
        and there is no direction yet"; Phase 3 built the direction in `3.4`
        and no row had spent it, so every wall of known length was still typed
        as `r3.5<0`. Now `3.5` at a point prompt is the point 3.5 along the
        rubber band (`crate/src/command/session.rs#fn answer_distance`), in the
        display unit like every other typed length (`1.7`).
        **The direction is told, not looked up** — `Session::set_aim`, the same
        seam as `set_display_unit`, fed once per pointer move from the preview
        the move had already resolved
        (`crate-wasm/src/wasm_api/pointer.rs#fn sync_aim`), so the session still
        holds no pointer and nothing new crosses per frame (invariant 6). It is
        stored **against the base point it was measured from**, so a band from
        an older `last_point` — the previous command's aim — is not spent on a
        newer one, and the band is re-seated on each typed distance so a second
        `3.5` walks a second span. A negative number is refused and reserved
        (D12: Rhino's reading of `-3` is not certain, and accepting a form
        later breaks nobody); `<45` stays reserved for the reason it always
        was, since its length comes from the cursor and not from typing.
        `1.9`'s untested arithmetic came with the row and is untested no
        longer: the frame change, the unit conversion and the angle convention
        moved into pure `acquire.rs`
        (`crate/src/command/acquire.rs#pub struct Readout`), where D40 lets
        `cargo test` reach them — the angle is now pinned *against
        `resolve_polar` itself*, which is the equality no compiler checks. See
        `PLAN.d/1.10.md`.
- [x] `history.rs` — undo/redo, **one record per completed command** (Rhino
      semantics). Coarse snapshots in a capped ring buffer. Done
      2026-08-07 (`1.2`), 16 tests, 19 mutations caught.
      `crate/src/command/history.rs#pub fn record` takes the record, **not**
      `Session::finish` — see the `1.2` section for the Enter path that makes the
      documented hook the wrong place.
  - [x] **`1.2a` the snapshot carries the geometry** — `history.rs`. Done
        2026-08-08. `crate/src/command/history.rs#pub struct Snapshot` is the
        unit: the `Document` **and** the `Topology` its `SolidId`s point into,
        so undoing a delete no longer restores an `Element` whose handle is
        dead. Every `History` method takes one, so the app state a command
        mutates is a `Snapshot` too. See the `1.2a` section.
- [x] `wasm_api`: `commandInput(text)`, `commandKey(key)`, `commandState()`.
      Done 2026-08-08 (`1.3`). **`PromptState` crosses as a `wasm_bindgen`
      *mirror*, not as the pure struct annotated in place** — this line used to
      read "expose `PromptState` via `#[wasm_bindgen(getter_with_clone)]`",
      which **D29** and `crate/tests/purity.rs` made impossible the moment
      `0.7b` landed: `command/session.rs` is pure and invariant 1 forbids it
      naming `wasm-bindgen` in any form. Still no `serde`. UI **pulls** after
      each input; Rust has no push channel.
  - [x] **`1.5` the ring can be spent** — `wasm_api.rs`, `state.svelte.ts`,
        `AppShell.svelte`. Done 2026-08-08. `undo()`/`redo()` cross, Ctrl+Z /
        Ctrl+Shift+Z / Ctrl+Y reach them from anywhere in the app, and a
        refusal arrives in `PromptState::error` where `CommandLine` already
        renders one. Two rules the row had to settle rather than inherit: a
        restore drops **both** mesh caches, because a restored `Snapshot`
        restores the arena generations and the next mint reuses the undone
        `SolidId`; and the `add_*`/`clearObjects` paths rebase the ring, because
        they change `state.topology` without taking a record. See the `1.5`
        section.
  - [x] **`1.8` levels get a producer** — `wasm_api/commands.rs`,
        `state.svelte.ts`, `ObjectPanel.svelte`. Done 2026-08-11.
        `Document::add_level` had no caller outside its own tests since `0.6`,
        so every `Level=Ground` a minting tool advertised resolved against an
        empty list. A typed `Level` command in `1.6`'s `Units` shape now lists
        the document's levels in its prompt and creates one from a name and an
        elevation — `crate-wasm/src/wasm_api/commands.rs#fn ask_level` and
        `crate-wasm/src/wasm_api/commands.rs#fn create_level`, one `History::push`
        each, so a level undoes and a save round-trips it with nothing new in
        `persist`. The name arrives as `Name=` because a `Prompt` cannot ask
        for free text, and an unnamed one is minted `Level 1`, `Level 2`, …;
        the elevation is an `Expect::Number` prompt, so it reads in the display
        unit (`1.7`) and a basement is a negative answer. The panel lists them
        lowest first from `listLevels`
        (`src/lib/components/ObjectPanel.svelte#Levels`), read-only: rename,
        re-elevation and deletion each need an occupancy answer and arrive as
        further keywords (`D12`). See `PLAN.d/1.8.md`.
- [x] `src/lib/components/CommandLine.svelte` — docked top (Rhino convention).
      Done 2026-08-08 (`1.3`): the boundary plus a line the user can type into.
      The autocomplete dropdown, ArrowUp history, clickable option chips and
      global keydown focus-on-type were explicitly **out** of that row. Focus-
      on-type shipped with `2.7` (2026-08-10) and the other three with `1.11`
      (2026-08-11); the list is closed.
  - [x] **`1.11` history, completion and chips** — `CommandLine.svelte`, and
        nothing else. Done 2026-08-11. ArrowUp/ArrowDown walk this session's
        idle submissions, the keyword row is buttons that submit their own
        text, and typing offers a prefix-filtered dropdown over the same list
        (Tab or Enter takes the selected row). **No Rust, no
        `state.svelte.ts`, no `AppShell.svelte`**: all of it reads the
        `PromptState` mirror the component already had, and the D12 seam for
        idle command-*name* completion is a prop with an empty default
        (`src/lib/components/CommandLine.svelte#commandNames`), so the future
        registry-listing export slots in without a rewrite. The filter chooses
        what to **show**; `registry`'s `Match` stays the only thing that
        decides what an input **means**, which is why a chosen completion
        submits the candidate's full text. Also folded in, from `1.7`'s note
        in this row's brief: the label names the display unit at the two
        prompts that read one
        (`src/lib/components/CommandLine.svelte#promptUnit`), so the line a
        bare `3500` is typed into finally says what that number means. See
        `PLAN.d/1.11.md`.

### Phase 2 — Selection

- [x] `crate/src/pick.rs` — Möller–Trumbore `ray_triangle`, `ray_aabb` broad
      phase (task `2.0`). The tessellation raycast and the refine to exact
      surface via `ParametricSurface` are Phase 2 proper and still open
  - [x] **`3.0a` one ray-to-segment routine** — `pick.rs`, `gumball.rs`,
        `snap.rs`. Done 2026-08-07. `ray_point_distance`,
        `point_segment_nearest` and `ray_segment_nearest` lived twice, once in
        each caller, because `3.0` could not edit `4.0`'s file; they now live
        once, in `pick.rs`, which is proximity as well as intersection and says
        on the module why the new half returns no `Option`. A mutation while
        consolidating found a hole **both** copies had — the boundary case where
        the segment is behind the pointer and the nearest point is interior to
        it — which is the drift argument arriving early. `Aabb` stays here, and
        the reasons are in the Session log and on the type, not inherited by
        accident
 - [x] CPU pick geometry + `Scene::raycast` (task `2.2`) — `add_mesh` drops its
       `MeshData` today, so `pick.rs` has nothing to intersect. The loop lives in
       `pick.rs` because `scene.rs` is wasm-gated and no host test can reach it.
       Done 2026-08-08: `PickMesh` is retained beside the vertex buffer it copies,
       and `Scene::raycast` is three lines over `pick::raycast`.
       **`TOOL-123` (2026-08-13) adds the per-triangle broad phase** the same
       file's `PERF-7` pattern proved one level up: `PickBoundsCache` is a flat
       `Vec` of per-triangle boxes for one mesh, synced on triangle count (a
       `PickMesh` is immutable once built, so a count match is a same mesh),
       and `raycast_cached` — `raycast`'s cache-taking twin, the way
       `Snapper::snap_cached` twins `snap` — culls each box through the
       existing `ray_aabb` before `ray_triangle`. Bit-identical answers by
       construction (the cull's boxes come from the same three points the
       narrow phase tests) and pinned by `triangle_tests_taken`, a thread-local
       hook whose tests assert the *count* of narrow phases: a ray missing
       every shell costs zero, one through a box face costs ≤ 4 of 12. The
       scene adapter (a cache per `MeshId`, wired into `Scene`/`pointer.rs`)
       is filed as a follow-up row — those files are not this row's
  - [x] **`2.1b` the scene tests actually run** — `geometry/objects.rs`,
        `geometry/mod.rs`, `scene.rs`. Done 2026-08-07 (D39, user-directed).
        `2.1`'s seven tests were written in a `wasm32`-gated module and compiled
        by **nothing** — `cargo check` skips `#[cfg(test)]` entirely, so a
        deliberate type error in them passed every gate. The object id space and
        the draw walk moved to `geometry/objects.rs`, which is pure; `scene.rs`
        keeps `GpuMesh`, `vertex_layout` and `add_mesh` and re-exports the rest,
        so `renderer.rs` and `wasm_api.rs` changed by zero lines. 8 tests now
        run, each mutation-verified. Narrows `IDEA-114` without answering it
- [x] Stable object handles (task `2.1`, done 2026-08-07) — `ObjectId` over
      `model::Arena`, replacing the `Vec` indices. **Prerequisite for `Delete`
      below:** a selection set of raw indices is silently wrong the first time
      anything is removed. The GPU slot is now a position in
      `crate/src/geometry/objects.rs#pub fn draw_order`, so `Delete` costs the buffer
      nothing; the id JavaScript holds is the handle itself
  - [x] **`2.1a` the id crosses as a handle, not a packed number** —
        `wasm_api.rs`, `geometry/objects.rs`, `purity.rs`, `state.svelte.ts`,
        `ObjectPanel.svelte`. Done 2026-08-08. `2.1` had to pack the handle into
        the 53 bits a JavaScript `number` carries exactly and **refuse** above
        them, which reached the user as "degenerate input" for a valid shape.
        It now crosses as a plain `{index, generation}` object — decided against
        a `#[wasm_bindgen]` class, which is a pointer wrapper with a `free()`
        and is *moved* when passed back — so the cap and its `None` arm are
        deleted rather than raised
- [x] Object visibility (task `2.3`, done 2026-08-08) — `Element::visible` is
      document state, because `1.2` snapshots the `Document` and a flag kept in
      `Scene` would not undo; draw, raycast and `bounds` all read
      `crate/src/geometry/objects.rs#pub fn draw_order`, and the filter is inside
      it, so hidden geometry is not clickable. **The commands are not wired**:
      `Hide` / `Show` and the `sync_scene` refresh that spends
      `crate/src/geometry/objects.rs#pub fn set_object_display` are `2.3a`
- [ ] Sub-object selection (face/edge/vertex) — now natural because topology
      exists
- [x] Rhino semantics: click replaces, Shift adds, Ctrl removes, empty-click
      deselects; drag L->R = window (enclosed), R->L = crossing (task `2.12`,
      done 2026-08-11). D60's gesture map is spent: an unmodified left-drag on
      **empty** space is the marquee and orbit keeps its right-drag home, while
      a drag starting *on* an object still orbits — D60 left that undecided, so
      `crate-wasm/src/wasm_api/pointer.rs#fn begin_marquee` refuses that press rather
      than deciding it. The rules are pure and host-tested in
      `crate/src/pick.rs` (`ScreenRect`, `MarqueeMode`, `marquee_points` over
      objects' screen extents, `marquee_segments` over linework, exact by
      Liang–Barsky where extents would over-select); the app supplies the
      camera, the viewport and the walk (D40). Selection storage is a set —
      `crate/src/pick.rs#SelectionRest`, an anchor plus the rest, whose three
      invariants are host-tested because `wasm_api/` compiles no test — with the
      anchor left as the `App::selection` field `wasm_api/gumball.rs` writes.
      `Delete` and `Hide` walk the whole set in **one** `History::push` each,
      `SelAll` selects everything drawn plus every curve (spending `2.5`'s
      refusal), and **the gumball is hidden while more than one thing is
      selected** — `HandleDrag` holds one `ObjectId`, so a widget over a set
      would silently drag one member; the typed `Move`/`Copy` are the set's
      transform today. Shift+drag stays pan (D61), so a modified *marquee* is
      reserved rather than bound (`marqueeEnd` takes the flags already).
      Follow-ups: the object panel highlighted the anchor only — closed by
      `2.14`, below — and a set-aware pivot belongs to `4.x` — see
      `PLAN.d/2.12.md`
- [x] Selection outlines via the 0.8 overlay pipeline (task `2.10`, done
      2026-08-11). `crate-wasm/src/wasm_api/draw.rs#fn draw_selection` is the
      overlay's fourth producer: the selected solid's edges, through the same
      `OverlayLines::wireframe` call and the same `solid_placement` the
      wireframe uses, in `SELECTION_COLOR` (magenta — every other overlay
      colour can be on screen with a selection, and the gumball's are drawn
      *on* it), depth-**tested** like the wireframe and with no view-mode
      toggle. `draw_wireframe` **skips** the selected entry so exactly one
      producer owns those edges: the overlay pipelines do not write depth, so
      two producers drawing them would blend and the visible colour would be an
      artefact of call order. The selected *curve* (`2.9`'s second slot) is one
      comparison inside `draw_curves` instead — replacing a segment's colour is
      the only form that cannot double-draw coincident lines — and it is the
      half that mattered most: a selected curve had no on-screen mark at all,
      where a selected solid at least carried a gumball. `2.12`'s set widens
      the two tests; nothing here pre-builds `PERF-1`'s skip logic.
      **`TOOL-125` (2026-08-13) adds the instance stamp the revision never
      was**: `Topology::instance_stamp` is a process-unique `u64` issued at
      construction — `new`, `from_arenas`, and a hand-written `Clone` that
      draws a fresh one for the copy — so a restored undo snapshot is a *new
      instance at an old revision*, and a key on `(stamp, revision)` is sound
      where the revision alone was not (the draw/undo/draw-else blind spot
      `snap.rs`'s `ShellBoundsCache` documents in
      `a_topology_swapped_at_one_revision_is_what_a_stamp_cannot_see`).
      Provenance, not content: `PartialEq` still ignores it, nothing persists
      it, and `topology_revision`'s semantics are untouched. Rewiring the two
      named consumers — `PERF-7`'s cache and `pick.rs`'s count key — is each
      consumer's own row
      **The overlay is two halves since `PERF-4`** (2026-08-12): this producer,
      `draw_wireframe` and `draw_curves` read no camera field — overlay
      vertices are in render space — so they sit behind a key of their own and
      an *orbit* now rebuilds only the snap marker and the gumball. Measured
      native at 1 000 boxes with the wireframe on: 2.5 ms of overlay CPU per
      orbit frame to 1.9 µs, and 1 369 200 B re-uploaded to 4 480 B. A sixth
      producer picks its half by one question — does it read the camera? — and
      `PLAN.d/PERF-4.md` carries the table
- [x] Commands: `Delete`, `SelAll`, `SelNone`, `Hide`, `Show` — plus typed
      `Undo`/`Redo` (task `2.5`, done 2026-08-09). Performed in `App::perform`
      behind a finish-first reorder, each model-changing arm taking its own
      `History::push` (F4c's pattern); refusals ride `PromptState.error`
      through `commandInput`. Clear stays non-undoable — the decision that row
      was assigned, taken deliberately. `Lock` stays unregistered: `Element`
      has no lock field yet, and a registered name with nothing behind it is a
      mode the user cannot use. `SelAll` selects a *sole* drawn object and
      refuses several, naming the count — the one-slot selection (`4.1`) is
      the boundary, and the refusal becomes a selection when `selectMore`
      lands
- [x] `ObjectPanel.svelte` -> two-way selectable list (task `2.6`, done
      2026-08-09) — rows highlight from `selection()` and click through the new
      `selectObject`; the highlighted row's click deselects. One slot, one
      truth: the core referees, so a hidden or stale row **clears** (the
      click-on-nothing rule) rather than selecting what the pick could not
- [x] Element names reach the user (task `2.8`, done 2026-08-11) —
      `setObjectName(handle, name)` addresses the element through the same
      object-handle mapping `selectObject` uses, sets `Element::name` and takes
      one `History::push` **gated on changed** (`apply_display_unit`'s rule), so
      re-affirming a name costs no Ctrl+Z. Empty clears back to the class label;
      the trim is the boundary's, since `Element::set_name` stores verbatim and
      would keep a name of three spaces that renders as a blank row. The pencil
      on each panel row edits in place — a button, not a double-click, because
      the row's own click toggles the selection. `ObjectSummary` gained
      `elementName` (what a rename field starts from — pre-filling from `label`
      would rename an unnamed element to its class on a bare Enter) and
      `visible`, which closes `2.6`'s seam: a hidden row is muted and tagged, so
      its click *clearing* the selection reads as "not selectable" rather than
      as a broken click. Renaming a hidden object is deliberately allowed where
      selecting one is not — the panel row is the only handle it has left.
      `elementName` rather than `name` because `crate/tests/purity.rs` proves
      its own drift check by renaming a real field to `name`
- [x] Drawn curves join the pick (task `2.9`, done 2026-08-11) — a click
      resolves `crate/src/pick.rs#pub fn raycast_curves` over the document's
      curves before the mesh raycast, ranked in **screen** space the way snaps
      are, and `Delete` removes the selected curve through the new
      `crate/src/model/document.rs#pub fn remove_curve` as one `History::push`.
      Closes the data-loss edge the 2026-08-09 usability evaluation called its
      sharpest: a mis-drawn polyline previously exited only via Undo past the
      good work after it, or Clear. Selection is **two slots** with one writer
      each, not an enum — `gumball.rs` belongs to `4.x` and reads the object
      slot, so a curve shows no widget by construction; the reasoning, and the
      f32-tessellation measurement behind giving curves pick priority over
      surfaces, are in `PLAN.d/2.9.md`. No highlight yet: that is `2.10`
- [x] Colour gets a producer (task `2.11`, done 2026-08-11) —
      `setObjectColor(handle, bytes | null)` sets `Element::color_override`
      through the same object-handle mapping `setObjectName` uses, with the same
      changed-gated `History::push`. **Four bytes or nothing**: RGBA as D51
      stores them, crossing unparsed in both directions, and a length that is
      not 4 is refused rather than padded — a three-byte RGB triple is the
      obvious next accepted form and D12 says reserve it, not guess an alpha
      for it. `null` **clears**, which is a first-class action and not a
      set-to-white: only a pinned colour survives a change of the default, so
      the panel shows "no override" as a state of its own (a dashed swatch, and
      a `Default` chip). Unlike the rename, this one runs the adoption scan —
      colour *is* a display channel, reaching the GPU through
      `DocumentSolid::display` in `sync_scene`'s second pass, so leaving it out
      would land the change in the document and on screen at the next unrelated
      command. Nothing re-tessellates. `ObjectSummary` gained `color` so the
      swatch can show what is set. The palette is eight fixed colours in the
      chrome: D22 forbids installing a picker, and the native `<input
      type="color">` takes an undo record per drag frame and cannot express "no
      colour" at all. This is the **write** path every reader shipped without —
      `F4a` (glTF), `F6c` (IFC), DXF and `F1` all carried an override no user
      could set
- [x] The ObjectPanel dev cards are retired (task `2.13`, done 2026-08-11) —
      the W/D/H card, the footprint textarea, their `state.svelte.ts` wrappers
      and the three boundary exports behind them (`addBox`, `addExtrusion`,
      `addPrism`) are **deleted**, not allowlisted: they built a solid from raw
      numbers with no prompt, no snap and no `Class=`/`Level=`, minting
      `ByCaller` generics beside the typed tools' provenanced elements. One way
      to make a shape now, and it is the command pipeline. The panel keeps what
      it is for — listing the document, renaming, colouring, selecting — and
      its empty state names the way in ("Pick a tool, or type `Box`") rather
      than leaving a first-time user a blank list. **The seed scene is
      unaffected**: `crate-wasm/src/wasm_api/objects.rs#fn box_ring` and its two
      siblings are what is left of the deleted calls — private ring builders
      feeding the private `add_solid`, which is the same `mint_extrusion` path
      a tool takes. Deleting caller and export together is what keeps
      `TOOL-53`'s reachability gate quiet: the three needed no `KNOWN_DARK`
      entry, and the export surface took its first ever shrink (56 -> 53). Two
      pins in `crate/tests/purity.rs` moved with them —
      `crate/tests/purity.rs#Aurora::export_dxf` is the join-detection marker
      now (five lines, the boundary's longest signature), and the real-tree
      breach fixture narrows `crate-wasm/src/wasm_api/view.rs#pub fn zoom`'s
      `amount` where it used to narrow the deleted footprint slice, so the f32
      scan is repointed rather than weakened. Ten `file#anchor` citations in
      `PLAN.md` and four briefs named the deleted items and became quotes;
      D24's checker is what found every one
- [x] The object panel highlights the whole selection (task `2.14`, done
      2026-08-11) — `2.12` made the selection a set and the panel could ask the
      core only for its **anchor**, so a marquee over six columns lit one row
      and the list could not say what `Delete` was about to take. The core
      gains `crate-wasm/src/wasm_api/pointer.rs#pub fn selected_objects` — every
      selected object, anchor first, live members only — **beside**
      `selection()` rather than replacing it: the anchor is a different
      question (the gumball hangs on it, the panel calls it the current row),
      and an added export breaks no caller where a changed signature breaks
      every one (D12). Handles, not summaries, because the panel already
      resolves a handle to its row and a future multi-edit of name/colour
      wants the same list. The chrome mirrors it in the same
      `src/lib/aurora/state.svelte.ts#refreshSelection` pull that writes
      `selection` and `selectionCount`, so the three cannot disagree, and
      `ObjectPanel.svelte` derives a `Set` of `objectKey`s from it — a handle
      compares by identity, so a `Set` of handles would match nothing.
      **A row click now takes the viewport's modifiers**: Shift adds, Ctrl
      removes (`selectObject` gained the two optional flags `pointerClick`
      already had, so `selectObject(id)` still means "this and nothing else"),
      and a modified click that resolves to no live row does **nothing** —
      clearing there would lose the five rows a user had while Shift-clicking
      a sixth. A plain click on a row that is the *whole* selection still
      deselects (the panel's "start again"); with several selected it narrows
      to the row clicked. `selectionCount` stays the only read that counts
      drawn curves. No test could pin this in the crate — `wasm_api/` compiles
      none (D40) — and the set rules it walks are `pick.rs`'s, already
      host-tested
- [x] A tool's commit refusal reaches the user (task `2.15`, done 2026-08-12,
      promoting `IDEA-202`) — every `ToolError` the kernel writes for a reader
      was going to `log::warn!` and nowhere else, so a `Circle ThreePoint`
      through three near-collinear picks, an `ExtrudeCrv` whose sweep produced
      an invalid solid, and `3.11`'s "this command takes one curve and 2 are
      selected" all ended with nothing drawn and nothing said —
      indistinguishable from a broken app, and the shape archived `IDEA-126`
      recorded at an older boundary. The sentence now rides
      `crate-wasm/src/wasm_api/commands.rs#pub(super) fn settle`'s **return**,
      which already carried `perform`'s refusal for exactly this reason, and
      the two cannot collide: `perform` is reached only while `outcome.commit`
      is `None`. The click route stops discarding it —
      `crate-wasm/src/wasm_api/commands.rs#pub(super) fn answer` and
      `crate-wasm/src/wasm_api/pointer.rs#pub(super) fn click` both hand it on,
      the latter *after* re-seating the preview and the aim, so a refused pick
      still leaves a usable rubber band — and
      `crate-wasm/src/wasm_api/pointer.rs#pub fn pointer_click` writes it into
      the `PromptState` it already returned, only on refusal, by
      `command_input`'s rule that a command must not dismiss a message it had
      nothing to do with. **No chrome change and no new export**: both carriers
      already return `PromptState`, `readPrompt` in
      `src/lib/aurora/state.svelte.ts` already copies `error`, and
      `src/lib/components/CommandLine.svelte` already renders it — the channel
      existed end to end and only the boundary dropped the value.
      **Ships no new test, and D40 is the reason**: both files are
      `#[cfg(target_arch = "wasm32")]`, where no `#[cfg(test)]` module
      compiles, and the sentences themselves are already pinned in
      `crate/src/command/tools/mod.rs`. The `log::warn!` stays beside the
      return for whoever is reading the console. One doc defect fixed in
      passing: `settle`'s whole doc comment had come to sit on
      `before_command` (its own one-liner merged into the tail), so the
      function this row documents had none

### Phase 3 — Snaps + drawing tools

- [x] `crate/src/snap.rs` — `SnapKind` + `SnapKindSet` bitset; candidates from
      topology (vertices -> End, edge midpoints -> Mid, arc centres -> Cen,
      quadrants -> Quad, tangents -> Tan, plus Perp and Near — **exact**, from
      `Arc`, not sampled off a mesh); rank by Rhino kind-priority then pixel
      distance (End beats Near at equal distance); 10 px tolerance (`3.0`,
      2026-08-07). 45 tests. The pixel scale is taken **per candidate**, not
      once per query — see the Session log for why that is the decision this
      module was most likely to get wrong. `Int` is not built; the room left for
      it is named in the module docs.
      **What a pointer move actually costs, measured** (`PERF-3`, 2026-08-12):
      the query is Θ(the whole document), and the per-candidate loop the
      sentence above is about was never where the time went — at 1 000 solids it
      is ~13 %, and the other ~87 % is the topology walk that `TOOL-91`'s broad
      phase cannot skip, because the cull needs a bounding box and the box needs
      the walk. `PERF-3` removed the *duplicated* half of that walk —
      `push_shell` asked `Topology` for the vertex set that
      `Topology::shell_vertices` derives from the very edge set it had just been
      given — for **37 % off the whole path** at both 200 and 1 000 solids
      (288.8 → 182.4 µs and 1469.1 → 946.1 µs per move, native, shipped
      profile). Removing the walk that remains means not walking: a per-shell
      bounds cache on `Topology::topology_revision`, named as the extension in
      `PLAN.d/PERF-3.md` and deliberately not built there. `TOOL-94` addresses
      the 13 %, and its brief now carries the same measurement so it is not
      claimed expecting the other 87 % — **done 2026-08-12**: `eye` and
      `forward` come off one `ViewBasis` (one `sin_cos` pair, no normalise), so
      the per-candidate screen scale costs **41.1 ns against 69.4** out of line,
      shipped profile. The floor is 3.6 ns with the frame *and* `tan(fov/2)`
      hoisted out of the candidate loop, and nothing hoists them by itself —
      measured, not assumed — so that step is `PERF-6`, which owns the caller
      files `TOOL-94` could not touch — **done 2026-08-12**: `ViewBasis` is
      public and carries the projection's scale factor as well as the frame, so
      `Snapper::best` and the broad phase take one per query and evaluate it per
      point. **49.5 → 8.4 ns per candidate** (of which ~4.7 ns is
      `ray_point_distance`, untouched), and the whole query −8 % at 200 solids
      and −11 % at 1 000 — the share the loop was, so the walk is still where
      the time is. **And then the walk stopped happening** — `PERF-7`
      (2026-08-12) remembers each shell's broad-phase box against
      `Topology::topology_revision`, in `snap::ShellBoundsCache`, owned by
      `Acquire` (the one value on the snap path that lives as long as the
      session) and read *before* `shell_edges`, so a shell the pointer is
      nowhere near costs a map lookup and a ray/box test: **177.4 → 7.3 µs per
      move at 200 solids and 967.4 → 38.0 µs at 1 000**, with the first move
      after an edit paying +5 %/+9 % to refill. A stamp cannot tell two
      topologies carrying one number apart (an undo restores a clone with the
      number it was taken at), and the module docs say so — the cache decides
      only *whether to walk*, so the residue is a snap that can be missed, never
      a point in the wrong place. **How often that cost is paid is the
      chrome's answer, and `PERF-5` (2026-08-12) changed it**: the hover branch
      of `Viewport.svelte` now schedules one `pointerMove` per animation frame
      carrying the newest position, where it used to call one per pointer
      event — so a 1 000 Hz mouse no longer runs eight snap queries whose
      answers are overwritten before the single per-frame `draw_preview` reads
      one. Clicks and drags are untouched, and the scheduled call is cancelled
      when the pointer leaves, the preview is cleared, or a gesture takes the
      pointer
- [x] Constraints: Ortho + Planar in v1 — `crate/src/command/constraint.rs`,
      pure, 19 tests (`3.1`, 2026-08-08). Both are measured **from the
      reference** in the CPlane frame, so the plane's origin is never read;
      Ortho rewrites the two in-plane coordinates and Planar the height, which
      is why the pair commutes and why neither toggle can make the other
      redundant. The 45° tie is an angular band, not `==` — see the `3.1`
      section for the two measurements behind that. SmartTrack (the stretch) is
      unbuilt; its seam is the `reference` parameter. Nothing calls this yet:
      the acquisition loop, and Rhino's snap-beats-Ortho precedence, are `3.4`'s
- [x] `crate/src/command/tools/` — `Line`, `Polyline` (Close/Undo options),
      `Rectangle` (2pt/3pt/Center), `Circle` (Center-Radius/Diameter/3pt),
      `Box`, `ExtrudeCrv` (task `3.2` proves the contract with `Line`; fan the
      other five out only after it, per the parallelism note). **The contract and
      `Line` landed with `3.2`, 2026-08-08**: `Tool` + `ToolRunner`, one undo
      record per completed command taken by the runner rather than by each tool,
      and D48 settling where a drawn curve lives. **`Box` and `ExtrudeCrv`
      landed with `3.3`, 2026-08-08**, together with `Tool::set_option` (the
      option-capture hook `3.2` left as a note) and
      `ToolRunner::answer` (the entry point `3.4` acquires points through).
      **`Polyline`, `Rectangle` and `Circle` landed with `3.6`, 2026-08-08**,
      with them the first prompts to carry *keywords* and the first closed
      `DrawnCurve`s. The six tools are complete, and **all six are typeable as
      of `TOOL-33`, 2026-08-08** — registration is a separate row because
      `wasm_api.rs` is not this directory's to edit. **`ExtrudeCrv` reaches
      every curve as of `3.11`, 2026-08-11**: it read `curves().last()`
      unconditionally, so any footprint but the newest could only be extruded by
      redrawing it. `extrude_crv::target_curve` now resolves the selected curve
      when exactly one is selected and the last drawn when none is, the prompt
      names which branch it took, and several selected is a refusal naming the
      count rather than a silent pick of one. The selection reaches the tool
      through `ToolContext::selected_curves` and a `Tool::set_selection` hook
      called before `begin` — see **D80** for why it is not a `Workspace` field
- [x] `kernel/ops/extrude.rs` — creating a typed `Wall`/`Slab` element by
      context. The kernel half landed as `0.4b` (wire -> real `Solid`); the
      *element* decision landed as `3.3`, 2026-08-08, in
      `crate/src/command/tools/mint.rs`. **This bullet is why wave 2.5 exists
      (D25):** it is the first code that mints an `Element`, so it freezes
      `Element`'s shape for every tool after it. Every element a tool creates is
      `Provenance::Authored`, because the parametric layer that would create a
      derived one is Phase 7. The two rules it froze are **D49** (a tool authors
      in model coordinates and states the level-relative pose of that authoring
      frame, which is D43's chain composed to the identity) and **D50** (the
      class heuristic, one named function, with `Class=` overriding it)
- [x] Rubber-band preview + snap marker as overlay (`3.4`, 2026-08-08). Both
      ride the pointer-move path and draw through `0.8b`'s `OverlayLines` in
      **render space**, `OnTop` so the model cannot occlude them; the marker is
      a screen-facing square sized through `pixels_per_metre_at`, so it is a
      constant size on screen. **A click does not yet pick**: the acquisition
      loop resolves the point and previews it, and `ToolRunner` has no
      point-shaped entry (`3.6`)
- [x] `SnapBar.svelte` + status bar Ortho/Planar toggles (`3.4`, 2026-08-08).
      Per-kind osnaps over the `SnapKind` D29 mirror, so the bitset encoding
      never leaves the crate. **Grid is deliberately absent, not disabled**:
      there is no grid snap in the core, and a button that does nothing is a
      shape someone comes to rely on (D12)
  - [x] **`1.9` the pick in flight is stated in numbers** — `wasm_api/pointer.rs`,
        `state.svelte.ts`, `SnapBar.svelte`. Done 2026-08-11. The bar said only
        `free`/`constrained`, so a snapped pick was confirmed by nothing.
        `pointerMove` now **returns** what it just resolved
        (`crate-wasm/src/wasm_api/pointer.rs#pub(super) fn pointer_readout`): the
        point in the CPlane's frame, the straight-line distance to the rubber
        band's base point, and the direction from it in degrees — rendered while
        a command is asking for a point, blank otherwise. It rides the move
        rather than an accessor of its own, so this is still one crossing per
        pointer event and none per frame (invariant 6); the `void` return the
        file reserved for a "did it snap" `boolean` is what paid for it (D12).
        **Every length crosses already converted** — the opposite of
        `ObjectSummary.extent`, and the point of the row: the number on screen
        has to be the number `1.7` reads back off the keyboard, so the
        conversion happens once, in the core, and
        `src/lib/aurora/state.svelte.ts#function readoutText` formats without
        dividing. A plain object rather than a class, so a value parked in
        reactive state on every mouse move owes no `free()` (`2.1a`). What the
        row could not do is test it: the math sits in a `#[cfg(target_arch =
        "wasm32")]` module, where **D40** says no `#[cfg(test)]` compiles, and
        the fix is a few lines in pure `acquire.rs` — left in `PLAN.d/1.10.md`,
        whose row owns both files. See `PLAN.d/1.9.md`

### Phase 4 — Gumball

- [x] `crate/src/gumball.rs` — procedural handles (3 arrows, 3 arcs, 3 scale, 3
      planar-move quads), `hit_test`, `drag -> transform` (`4.0`, 2026-08-06)
- [x] Constant screen size via `pixels_per_metre_at` (perspective depends on
      distance to gumball origin; ortho is constant) — the detail most
      implementations get wrong
- [x] …and constant *physical* size across display densities (`4.7`,
      2026-08-11): `crate/src/gumball.rs#DEFAULT_SIZE_PX` is screen (CSS) px now
      and the one derivation point, `crate-wasm/src/wasm_api/gumball.rs#fn gumball`,
      scales it by the stored device pixel ratio before `with_size_px`. The
      widget was drawing at half physical size on a 2x display, which also made
      `4.4`'s scale-handle marker — correct in screen px since that row — twice
      its intended fraction of the arrow. Third and last of the family `3.9`
      (pick radius) and `4.4` (marker) opened; the pure widget still takes a size
      in device px and never learns the ratio
- [ ] Numeric entry mid-drag, Alt-drag copy (task `4.5`), relocate, align to
      Object/CPlane/World — `relocate` and `align_to` landed with `4.0`, and
      numeric entry has its seam (`Drag::transform` takes a `DragDelta` the
      pointer and the command line both build); what is left is the *UI*, which
      needs the widget drawn first. **Alt-drag copy's core half landed with
      `4.5` (2026-08-11)**: `gumballDragBegin(x, y, clone?)` takes the press's
      Alt and `App::apply_copy` lands the gesture on a duplicate as one undo
      record. **It reaches the running app with `4.9` (2026-08-11)**: the export
      was dark because `state.svelte.ts` was not `4.5`'s file, and now
      `src/lib/aurora/state.svelte.ts#gumballDragBegin(xDevicePx: number, yDevicePx: number, clone = false)`
      forwards the flag and
      `src/lib/components/Viewport.svelte#function onPointerDown` passes
      `event.altKey` — on the one path already gated on a plain left press, so
      Alt+middle and Alt+Shift stay the pans they were, and the flag is captured
      at the press rather than re-read mid-gesture. What is still open under this
      box is the numeric-entry UI. 1361 tests
- [x] Placed at selection bbox centre, oriented to the CPlane
      (`Gumball::at_bounds_centre`, taking `pick::Aabb`)
- [x] Draw it and wire it up (`4.1`, 2026-08-08): the widget draws into the `0.8`
      overlay for the selected object, highlights the handle under the pointer,
      and `gumballHitTest` / `gumballDragBegin` / `gumballDragTo` /
      `gumballDragEnd` carry the pointer. Two things it left, both now closed:
      the press routing, by `4.2` (2026-08-09, `Viewport.svelte` asks
      `gumballDragBegin` before opening a camera gesture), and the drag reaching
      the model, by `4.3` (2026-08-09, `kernel/ops/transform.rs` moves the
      solid's own coordinates when the pointer is released)
- [x] The drag is a model edit (`4.3`, 2026-08-09): releasing the pointer applies
      the gesture to the `Solid` through `transform_solid` and takes one undo
      record, so a save carries it, an object snap snaps where the object now is,
      and Ctrl+Z puts it back
- [x] **Typed `Move` and `Copy`** (`4.6`, 2026-08-11) — the precise half of the
      same family, and the first transform verbs the registry has ever held:
      `crate/src/command/tools/transform.rs` asks for a base point and a second
      point through `3.2`'s contract, so osnaps, Ortho and typed
      absolute/relative coordinates all reach them unchanged (`r5,0,0` at the
      second prompt *is* the typed distance). Both walk the selection
      generically — elements and drawn curves, slices of each — so `2.12`'s set
      arrives without editing them. A tool, not a performed command, because
      only a running tool can be answered by a click. Rotate/Scale/Mirror/Array
      reuse the acquisition (`Displace`) and are each their own row.
      **A moved curve keeps its handle since `4.11` (2026-08-11)**: the model
      had no in-place curve edit, so `4.6`'s move was add-then-remove and spent
      the `DrawnCurveId` — which invariant 7 makes the curve's identity, so the
      user's own `Move` deselected the curve they had just moved and any later
      reference to one (a dimension, a `Loft` between two named curves) would
      have been broken by it. `Document::curve_mut` plus
      `DrawnCurve::transform` — a general `DAffine3`, re-validated, refusing
      with the curve unchanged — are that path, and `Rotate`/`Scale`/`Mirror`
      are the same call with a different matrix. `Copy` still mints a second
      curve, which is what a copy is
- [x] **…and both are on the toolbar** (`4.12`, 2026-08-11), in a **Transform**
      group of their own beside the six drawing buttons — a group rather than
      two more buttons in the `Draw` row, because these act on what is selected
      instead of making geometry, and because that is where the rest of the
      family lands. One gate short of the brief: the buttons are *not* disabled
      when nothing is selected, since the boundary publishes only the solid half
      of the selection (`Aurora::selection()`), so gating on it would grey `Move`
      out whenever a **curve** was the thing selected. `4.13` adds the accessor,
      the mirror and the gate; `Toolbar.svelte` carries the whole argument
- [x] **…and that group closes on an empty selection** (`4.13`, 2026-08-11):
      `Move` and `Copy` are disabled while `selectionCount() === 0`, so the
      click that used to be silent — `ToolError::NothingSelected` is raised at
      commit and `App::settle` logs it rather than prompting — cannot be made.
      Two thirds of the row were already standing: `2.12` published
      `Aurora::selectionCount` and its `state.svelte.ts` mirror, which is the
      count of **both** kinds, so the gate is the count and not
      `aurora.selection` (the anchor solid, `undefined` while a curve is
      selected) nor `aurora.objects.length` (solids in the document, so a
      curves-only drawing would grey out with a movable curve on screen). The
      gate is one `needsSelection` field on the toolbar's group table, so
      `Rotate`/`Scale`/`Mirror`/`Array` inherit it as one line each

### Phase 5 — Named CPlanes

- [x] `crate/src/cplane.rs` — `CPlane { origin, x_axis, y_axis }`,
      `from_three_points`, `from_normal` using Rhino's arbitrary-axis algorithm
      (stable X when normal ~= +/-Z), `to_world`/`from_world`, `elevate`
- [x] `5.1` Commands: `CPlane World/3Point/Object/Elevation/Named` (2026-08-12)
- [x] `5.2` Unify with `model::Level` — the architectural payoff
- [x] `5.3` Grid follows the CPlane: transform the ground quad, which already
      occupies object slot 0 (`crate-wasm/src/renderer.rs#fn new`) (2026-08-12)
- [x] `5.4` Toolbar CPlane indicator + named-CPlane dropdown (2026-08-12)
- [x] `5.5` The verb that **stores** a named CPlane: `TOOL-106` built the map,
      the codec and the lookup, and nothing in the app can put a frame into it
      (2026-08-13)

> Sequencing note: `CPlane` is defined in Phase 0 (0.2/0.6) and threaded through
> Phase 3 tools. Hardcoding `z = 0` means rewriting all six tools.

The four boxes became rows on 2026-08-11, filed from the user-ordered
innovation evaluation — they had been designed here and unfiled since Phase 5
opened, which is how the board came to offer nothing but janitorial work while
the product frontier stood still. Briefs are `PLAN.d/5.1.md` … `PLAN.d/5.4.md`.
They run **`5.2` first**: `crate/src/cplane.rs#Room left for Phase 5` records
that the unification "adds a map from name to `CPlane` rather than changing
`CPlane`", so the named-frame store is what `CPlane Named`, and the dropdown,
read.

`5.2` landed 2026-08-12 and the store is **derived, not stored** (**D83**):
`crate/src/model/document.rs#pub fn named_frames` yields `(name, CPlane)` for
every level in the storey-selector order and
`crate/src/model/document.rs#pub fn frame_named` takes the first exact match,
over `crate/src/model/level.rs#pub fn frame` —
`CPlane::world().elevate(elevation)`, computed on demand. `5.1` and `5.4` read
those two methods and nothing else; a named frame that is *not* a level is a
second source appended to the same sequence, which `TOOL-106` carries together
with the file-format question it raises.

`TOOL-106` landed that second source the same day, so a named frame no longer
has to be horizontal (**D85**): `crate/src/model/document.rs#pub fn store_frame`
puts a `CPlane` into a stored name-to-frame map — a section plane, a wall face —
`crate/src/model/document.rs#pub fn stored_frames` reads that half alone, and
`named_frames` chains it after the levels, so `5.1`'s `Named` verb and `5.4`'s
dropdown gained the entries without a line changing in either. A level still
**wins** a name both sources hold, because appending is the reading that changes
no answer that resolved before it. The frames survive a save as a trailing block
in the `DOC ` chunk (`crate/src/persist/doc.rs#fn put_stored_frames`) that an
empty map writes **no bytes** for, so `SchemaVersion::CURRENT` stays 1 and the
frozen v1 fixture is untouched — `7.2`'s reserved-field argument applied to a
whole block, and available for the same reason: no file written before this row
can contain a stored frame.

`5.1` landed 2026-08-12: `crate/src/command/tools/cplane.rs#pub struct CPlaneTool`
is the first tool to report `Effect::Context`, so
`crate/src/command/session.rs#pub fn set_cplane` finally has a caller —
`crate/src/command/tools/runner.rs#fn commit` applies it, and nothing else in
the crate may. **The seam it added is a symmetric pair of defaulted `Tool`
methods** (`crate/src/command/tools/mod.rs#pub trait Tool`): `set_context` hands
the run the plane it starts on, beside `set_selection` and before `begin`,
because `CPlane Elevation` shifts along *that* plane's normal; `context` hands
the runner back what the commit built. The plane could not ride on `Workspace` —
that struct is also built by `crate-wasm/src/wasm_api/objects.rs`, which `5.1`
does not own — and it must not, because `Workspace` is the undoable model and
D38 keeps the CPlane out of the ring. Verbs are `World`, `ThreePoint`,
`Object`, `Elevation` and `Named`; `ThreePoint` is spelt as a word for
`Circle`'s reason (a bare word may not begin with a digit), `Object` takes the
**anchor** of the selection —
`crate-wasm/src/wasm_api/pointer.rs#pub(super) fn selected_elements` yields
anchor first, so it is the object picked last rather than one of N — and
`Named` reads `Name=` because a prompt cannot ask for free text (`1.8`'s
`Level` set that precedent). Nothing is drawn: the grid is `5.3` and the
indicator `5.4`, so a plane you can set and not see is this row's correct
output.

### Phase 6 — Planar booleans -> openings

Unlocked by the substrate and far more tractable than general SSI: plane/plane
intersection is exact and closed-form. Delivers window/door openings (realising
the 0.6 `Opening -> host` relation) and push/pull.

Two curve operations sit *below* this phase and are named here so D12 can cite
them rather than guess (second 2026-08-10 usability evaluation): **Offset** —
a 200 mm wall from a centreline is an offset polyline, today picked point by
point — and **Trim/Extend** for curves. Both are pure 2D curve work over the
segment-intersection predicate (`0.2b`'s home), need no boolean machinery, and
become rows when wall tooling first wants them.

- [x] `6.0` `kernel::ops::offset` — a planar polyline offset by a signed
      distance, over `crate/src/kernel/geom/intersect.rs`'s predicates
- [x] `6.0a` the `Offset` command — a drawn curve, a signed distance, and the
      `DrawnCurve`/`PlanarCurve` bridge in the command layer — done 2026-08-13
- [x] `6.1` `kernel::ops::subtract` — one planar-faced solid removed from
      another, the phase's head
- [x] `6.2` Phase 6's delivery — an `ElementClass::Opening` is hosted and its
      host is cut, in the same `mint_extrusion` call — done 2026-08-13

`6.1` landed 2026-08-12 and the phase now has a producer of voids:
`crate/src/kernel/ops/subtract.rs#pub fn subtract` removes one planar-faced
solid from another and returns a **new** `SolidId`, leaving both operands
untouched. It distinguishes the three configurations by geometry, not by a flag
— tool inside the host is a **void** shell (the first non-fixture one this
kernel has ever built), tool through it is a **through hole**, tool overlapping
its boundary is a **pocket** — and the through-hole case is pinned against
`extrude`'s own hole profile as an oracle: same volume, same Euler counts.
Everything outside the accepted family is a typed refusal that names the
entities and the measured distance. **D84** states the family and the refusals;
its cut-face naming block was retired by `TOOL-108` on 2026-08-13 (**D86**), so
a face born on the cut now carries `FaceRole::Boolean { operand_face }` and no
longer claims to have been swept from a curve that never existed. The follow-on
it still leaves is `6.2`, which turns a subtraction into a hosted
`ElementClass::Opening`.

`6.2` landed 2026-08-13 and **an opening is now hosted and its host is cut in
the same command** (`crate/src/command/tools/mint.rs#pub fn mint_extrusion`,
rule 4): `Box Class=Opening` finds the unique element its solid overlaps,
subtracts the opening from it, re-seats the host element on the result and
records the `Voids` relation — `Document::void`'s first non-test caller, and
the first `FaceRole::Boolean` names a real document has ever held (the
fixture question `TOOL-108` deferred to this row: tag 2 now reaches saved
files, at schema version 1, additive under P6 exactly as its own wire
spending was). The two decisions the brief owned: the host is **found** by a
witness-point overlap probe (vertices poke, edge midpoints witness the
through-window case — the exact gate stays `subtract`), refusing with
`ToolError::NoHost` or `ToolError::ManyHosts` rather than guessing, and the
host's old solid is **removed** (`0.4e`'s mark-and-sweep). Every refusal
restores the document exactly — no half-hosted opening, no replaced solid.
`ToolError` gained `NoHost`/`ManyHosts`/`Subtract(Box<SubtractError>)` in
`tools/mod.rs` (row widened on the `TOOL-108` precedent; a `6.2 -> 6.0a`
edge orders the shared file).

The first two boxes became rows on 2026-08-12, filed from a user-ordered
general evaluation which measured that `crate/src/kernel/ops/` holds exactly
two operations (`extrude`, `transform`) and that the ten rows then open would
all land without adding a third — the board could be drained without the
product gaining a modelling capability. Briefs are `PLAN.d/6.0.md` and
`PLAN.d/6.1.md`.

**Both are kernel-only on purpose.** Neither owns a tool, a command or
`crate-wasm/src/wasm_api/commands.rs`, so neither inherits the `5.1 -> 5.4 ->
F7b` chain that file creates — they are claimable in parallel with everything
else on the board. That also follows how extrusion actually shipped: `0.4b`
built the operation, `3.3` built the tools, `3.7` registered them. The
`Offset` command, and the row that turns a subtraction into a hosted
`ElementClass::Opening`, are the follow-ons; they are named in the two briefs
and deliberately unfiled. `7.1`/`7.2` had the same treatment until `7.0` landed
on 2026-08-12 and filed both — see the Phase 7 section for why shipping the head
is what turned two named follow-ons into two rows.

`6.1` is where the substrate's longest-standing reservation is finally spent:
voids have been in the topology since `0.4` because "Phase 6's boolean
subtraction produces them directly", and the only thing that has ever built one
is the test fixture `crate/src/kernel/topo/test_shapes.rs#pub fn box_with_void`.
`crate/src/model/document.rs#pub fn void` had no non-test caller until `6.2`,
above.

### Phase 7 — parametric BIM elements: the first slice has shipped

The phase D25 reserves (element types, material layer sets, regeneration,
hosting, wall joins) is still what the Features table's
`Phase 7 — parametric BIM elements` paragraph says it is, and it still follows
Phase 6 for the reason given there: junction cleanup is a boolean problem. What
changed on 2026-08-11 is that its **head** is now a row, `7.0`, filed from the
user-ordered innovation evaluation with its brief in `PLAN.d/7.0.md`.

`7.0` is one derived element and nothing else: a recipe payload on
`Provenance::Derived` — the variant that "carries no payload **on purpose**,"
because "the type and parameters it will eventually name are additive"
(`crate/src/model/element.rs#pub enum Provenance`) — and a regeneration that
replays `kernel::ops::extrude` under the same `ElementId`. Everything it needed
has shipped since D25 was written: extrusion, the validator, `PersistentName`
and `NameIndex` (consumed by nothing but validation today —
`crate/src/kernel/topo/name_index.rs#pub fn resolve`), undo snapshots, and the
save format.

It is filed ahead of being wanted for one reason, and the reason is the file
format. A recipe is a type every future `.aurora` must carry, so the codec arm
belongs inside `PERSISTENCE.md`'s **P6** migration window — "pre-release users
are us" — which closes at the first real-user release. After that, Phase 7 is a
migration rather than an addition. The codec is deliberately **not** part of
`7.0`; it is the next row, and `crate/src/persist/doc.rs#fn put_element`
already shows the shape a reserved field takes here.

- [x] `7.0` a recipe on a derived element, and a regeneration that replays it
      under the same `ElementId` — done 2026-08-12

`crate/src/model/regen.rs` is that loop — `recipe -> profile -> extrude ->
validate -> swap` — and `crate/src/model/element.rs#pub struct Recipe` is the
payload. Three things it settled, all argued at length in `PLAN.d/7.0.md`:

- The recipe is a **field of `Element`**, not a payload inside
  `Provenance::Derived`. That variant is destructured as a *unit* variant in
  three files `7.0` did not own — the codec's tag both ways, and `dump.rs`'s
  `{:?}` column — so a payload there is a compile error plus a silently changed
  dump format. D25 is unweakened: only `Element::derived_from` sets a recipe and
  `Element::explode` drops it, so `Some(recipe)` still implies `Derived`.
- It carries the **`FeatureId`**, which nothing else stores and which is the
  whole of "identity survives regeneration" on the geometry side: the replay
  reuses it, so every `PersistentName` resolves after a rebuild while every
  `FaceId` cached under it is dead. That is `0.3`'s scheme earning something for
  the first time, and it is the test the row exists for.
- `Placement` is **still applied by nothing**, regeneration included. A rebuild
  produces model coordinates exactly as `mint_extrusion` does, because applying
  the frame in one producer while every consumer ignores it would put derived
  geometry in a different space from every authored solid. That change is one
  coherent pass across tessellation, picking, the render mirror and the
  exporters — `IDEA-216`.

Both follow-ons were filed as rows by the session that landed the head, because
shipping it is what made them real: `7.1` is the `Document` door (nothing could
put a derived element *into* a document, so `regen` had no caller outside its
tests), and `7.2` is the codec arm, which `PERSISTENCE.md`'s **P6** window wants
landed before the first release turns it into a migration. A multi-feature
dependency graph — feature B consuming feature A's face — is **not** among
them: it is where topological naming actually bleeds, and it waits for the
single-feature loop to be proven.

- [x] `7.1` `Document::add_derived_element` and `Document::regenerate_element` —
      the door, and the composition `regen` could not make — done 2026-08-12

The door is **two methods and no third way in**, which is D25's one-way rule
restated as an API: `add_derived_element` mints `Provenance::Derived` with the
recipe at birth, `add_element` mints `Authored`, `Element::explode` is the exit,
and no `set_provenance` exists. `regenerate_element` is the composition that
`regen::regenerate` cannot be for an element the document owns — that function
wants `&mut Element` *and* `&Document` at once, which is impossible when the
element lives inside the document, and it is exactly why `7.0` split its loop
into `profile_of` (reads the document) and `rebuild` (writes the element). The
document-level entry runs them in that order, and the order buys more than
compiling: every refusal settled before the element is borrowed — authored
geometry, a missing recipe, a curve that is gone or was never closed — costs no
`document_revision` bump, so nothing downstream rebuilds for a regeneration that
never happened.

Two shapes it deliberately keeps small. The return is
`Option<Result<SolidId, RegenError>>`: a dead `ElementId` is `None` — the answer
`element_mut` already gives for the same input — and is *not* a regeneration
that failed, while every real failure stays in `regen`'s own vocabulary rather
than a second set of words for "the curve this was derived from is gone". And it
regenerates **one element, by id**: a walk of the whole document needs the
multi-feature dependency graph ruled out above, so a walk built now would be
replaced rather than extended.

The recipe arrives at birth for the D12 reason: the parameter edit a user
performs all day lands later as a `replace_recipe` that rebuilds in the same
call, not as a widening of a setter written now without one — a document holding
a recipe its solid does not match is the state this whole design makes
unrepresentable. Its **model half** is now `7.3` — `Document::replace_recipe`,
swapping and rebuilding in one call, blocked behind `TOOL-106` only because that
is the other not-done row owning `document.rs`. The keystroke half is **TOOL-155**
— `Box Parametric=Yes` minting through `Document::add_derived_element`, and a
derived element selected in the ObjectPanel showing its recipe's sweep as an
editable number whose commit runs `replace_recipe` as one undo record. It was
filed once `5.1`, `6.0a` and `F7b` were done, because the earlier account of it
owning `command/tools/mod.rs` and `wasm_api/commands.rs` belonged to a shape that
turned out not to be the one built: the tool owns `boxes.rs` and the boundary pair
lives in `wasm_api/objects.rs`, so no dependency edges were needed after all.

- [x] `7.3` `Document::replace_recipe` — the parameter edit, swapping the
      recipe and rebuilding in the same call — done 2026-08-13

One call, and the refusal is **total**: the profile of the *new* recipe is
resolved before the element is borrowed (the same order `regenerate_element`
runs `profile_of` then `rebuild`, and for the same borrow reason), the swap
happens through `Element::replace_recipe` — `pub(super)`, handing the old recipe
back — and a failed rebuild restores it in place, so after any `Err` the element
is `==` to what it was, **both** fields. A half-applied edit is unreachable, and
an undo snapshot taken before the edit restores the old parameters, because the
edit is one landed mutation and `1.2` snapshots the whole document. D25 is
unweakened: an authored element is refused as `NotDerived` exactly as
`regenerate_element` refuses it, and an edit attempted on one stores nothing.
The command surface that drives this from a keystroke remains the further row
the paragraph above describes.

- [x] `7.2` a derived element's `Recipe` survives a save, inside the **P6**
      window — done 2026-08-12

The recipe is written **inside the provenance tag's derived arm**: operation
tag, `FeatureId`, profile-source tag, the `DrawnCurveId` whole, sweep vector —
and an authored element's record still ends at the tag, byte for byte as `F1`
wrote it. That is the version question the brief demanded be answered before any
bytes were written, and the answer is the **reserved-field** one:
`SchemaVersion::CURRENT` stays 1, `crate/src/persist/fixtures/v1.aurora` is
untouched, and `this_build_still_writes_the_frozen_fixture` still passes — which
is the evidence, not the claim, that no existing file's bytes moved. It is
available only because no file written before this row can hold a derived
element at all (nothing could put one into a `Document` until `7.1`), so the new
bytes sit at a position no v1 file reaches. A bump was the other honest option
and costs a new frozen fixture, a widened window and a migration arm; P6 spends
those when a *released* file changes meaning, which this is not.

Three things it settled, beyond the bytes:

- **A recipe is adopted, never resolved.** The `DrawnCurveId` comes back as the
  handle the file carried (§4.3.5). Resolving it against the decoded arena
  instead would refuse a document the app can legitimately write: a recipe may
  outlive the curve it traces — `Document::remove_curve` cascades nothing — and
  that state is `RegenError::MissingCurve`, a diagnosis with the id in it, not a
  damaged file. Pinned by
  `a_recipe_outliving_its_curve_loads_and_is_diagnosed_rather_than_refused`.
- **`Some(recipe)` implies `Derived` is now a property of the format**, not a
  rule anyone has to keep: an authored element has nowhere in the byte stream to
  put one, so no hand-edited file can produce the state `Element::derived_from`
  exists to make unrepresentable in memory.
- **The operation tag is the one tag table in `doc.rs` with no compile-time
  guard.** `Recipe` names its operation by constructor and exposes no
  discriminant, so `Recipe::revolution` would save as an extrusion with no
  compile error; the row that adds it must add an accessor and the arm together
  — `IDEA-219`. **Guard landed (task `TOOL-158`, done 2026-08-15)**: `Recipe`
  now exposes `operation()` over a one-variant `Operation` enum, and the model
  side matches on it — `Document::regenerate_element`/`replace_recipe`
  dispatch the replay on the discriminant, and
  `the_recipe_benches_agree_byte_for_byte` pins the wire's tag byte to the
  accessor's answer for both recipe benches. The encoder's own arm in
  `doc.rs` still rides on that: a second variant no longer compiles anywhere
  until its writer picks the tag it saves as.

`DrawnCurveId::from_entity` is the door this needed, and the third of its kind:
`ElementId` and `LevelId` have had one since `F1`, and the curve arena is
written positionally, so nothing had to *name* a curve until a recipe did. It
sits in `crate/src/model/document.rs`, which `7.2`'s brief scoped to `7.1`;
taken here on the user's decision once `7.1` had landed and released, with the
row's `deps` and `files` columns updated to record the ordering (`lint` clean).
The counter check that `7.2` leaves open — `HEAD`'s `next_feature` is
cross-checked against the topology's names only, never against a recipe's
`FeatureId` — was filed as `F1d` and **closed** on 2026-08-12: `decode` now
composes the topology's walk with a walk of every recipe in the document
(`Option::max`, `crate/src/persist/file.rs#pub(super) fn highest_recipe_feature`), so one
`LoadError::FeatureCounterBehind` — the same variant, the same two numbers —
covers both halves of the file. The refusal fires on the half that was silent:
a recipe's feature is *adopted* on load and never reissued (§4.3.5), so a
counter behind it minted duplicate `PersistentName`s at the very first
regeneration. The test fixtures now stamp the header the way a real save does
(`saved()` advances `next_feature` past every feature the snapshot names,
through the production walks), which is why `parametric()` — whose
`RECIPE_FEATURE` is deliberately huge — is a document that opens rather than
one the loader must refuse.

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

**`.aurora/tasks.d/` is the single source of truth** for task IDs,
dependencies, and file ownership — one row per file since D69. Do not
duplicate that table here — it drifts. Design notes live in `PLAN.d/<id>.md`,
one file per id since D71 — `task.sh show` prints the brief in full at claim
time, and filing a row means writing its brief in the same session. (A few
pre-D71 done rows keep `####` notes under the Wave 2.5 heading below; both
homes are scanned.)

Claims live on the `board` remote (D73) and are claimed atomically; since D75
each session then works in its own worktree and lands onto the integration
line:

```sh
./scripts/task.sh status          # the board; done rows are a count (--full lists them, TOOL-73)
./scripts/task.sh next            # what you may claim right now
./scripts/task.sh claim 0.1 me    # atomic; fails if another agent won
./scripts/task.sh workspace 0.1 me # your isolated worktree; cd there and work
./scripts/task.sh done 0.1        # refuses unless tests + lint pass
./scripts/task.sh commit 0.1 me -m "..."   # whole-tree commit (the tree is yours)
./scripts/task.sh land 0.1 me     # fast-forward the integration line; releases the claim
```

Agents should load the **`task-coordination` skill**, which encodes this
workflow — including asking the user rather than inventing work when nothing is
claimable.

Board order is **derived** since D70: `status` and `next` sort by the user's
pins, then by how many not-done rows each row transitively unblocks (ties by
wave, then natural id), done rows last — the same critical-path-first rule
this paragraph used to ask every filer to maintain by hand, now computed so it
cannot rot. (It did rot: before `TOOL-1` the hand-kept file listed leaf task
`0.5a` ahead of `0.7`, which unblocks two, and the day D70 landed a leaf sat
above a row unblocking eight.)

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

### The idea list and RECUR-IDEAS (added 2026-08-05; mechanism retired 2026-08-08)

**Retired under D41/D42.** The queue this section describes reached 62 open
rows in four days and was frozen into `.aurora/ideas-archive.tsv`; the
`RECUR-IDEAS` row is deleted from the board, the filing bar is now
defect/blocker/requirement only, and a triage pass runs **only when the user
orders one** — following the procedure below, minus the claim (the row no
longer exists to claim; state your session id in the report instead). Two
amendments under **D55** (2026-08-08): a pass runs **only on a Fable-family
model** — the running model names itself in its own context, and a non-Fable
session ordered to run one declines and reports — and step 3's promotion cap
is **three**, not one, taken after the walk in file order among surviving rows
that warrant it, with D14's cheap-outcomes-first ordering and the full
task-proposal rigor per promotion unchanged. The rest of this section stands
as the record of how the mechanism worked and why each rule exists; read it
before running a user-ordered pass.

The idea queue (since D69 one row per file under `.aurora/ideas.d/`; the
whole-file `.aurora/ideas.tsv` this section reads as, before that) holds work
that is **not yet a task**: something an agent noticed but could not turn
into a row on the spot. `RECUR-IDEAS` was the standing task that converted
the top one into a real row, or rejected it.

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
   rejecting live ideas to comply (D14). A row that stays `open` may also be
   **corrected in place** (D34): append
   `corrected <YYYY-MM-DD> by <your AURORA_AGENT>: <what changed>` to its outcome
   column, several joined by ` || `, and leave the status alone. Until `TOOL-25`
   that was impossible — an open row's outcome had to be `-`, so a pass that
   found a premise spent could only say so by *ejecting the row*, and every later
   pass re-measured the same rot. Correcting is not an outcome and is not capped;
   it is the cheapest thing in this list, and `done` now names the rows that most
   likely need it. Three outcomes are cheap and **uncapped** — do as many as the
   pass warrants:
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

### Collision risk — what concurrency costs since D75

Sessions are **isolated** since D75: each works in its own worktree, `done`
gates that tree alone, and work meets other work only at `land`, where the
loser of the landing race rebases across the winner and re-runs the gate on
the combination. A red gate in your workspace is therefore **yours** — the
shared-tree era's "a refusal is not proof you broke anything" is over.

What collision means now, in declining order of cost:

- **Same lines, two claims** — the land-time rebase CONFLICTS, and the second
  lander resolves it **in place**: since TOOL-67 the replay stops in that
  workspace with both sides in the file, and `land --continue` stages the
  resolution, finishes the replay, re-gates and pushes (`--abort` undoes it).
  No `git rebase` is typed by an agent, which is what D58 denies. The `files:`
  overlap lint (D66) exists to make this structurally rare: overlapping rows
  must be ordered by a dependency path, and `claim` warns when a live claim
  shares your files. Heed that warning; the conflict it predicts arrives at
  your land. The append-only prose files are exempt by `.gitattributes`
  (`PLAN.d/*.md`, `SESSIONS.d/*.md` are `merge=union`), because two sessions
  adding distinct blocks to one brief is the normal case there, not a
  collision.
- **Same files, different lines** — the rebase merges cleanly, but D65's
  regate is what catches the semantic version of this: two individually green
  changes red in combination (a signature change and a new caller). The
  second lander pays the regate and, if red, fixes the combination in its
  workspace.
- **Disjoint files** — free. The landing race costs the loser one fetch,
  rebase and regate; measured in the selftest, nothing is lost either way.

Build caches are per-worktree (D75): a shared target dir was measured fast
(2.6 s/2.8 s concurrent warm gates) and then measured WRONG — cargo's
last-writer artifact slot plus mtime freshness served the primary a stale
binary from a removed workspace's tree — so every workspace pays one ~20 s
cold build and gates only ever test their own tree.

The **pre-D75 history** — the 41 %-of-tests risk table for `0.7`, the
crate-wide-fmt hazards, the "whose file broke my done" attribution machinery
(TOOL-47/TOOL-63, still live in the primary flow) — described one
configuration: every agent editing one tree. It shaped D35/D45/D54/D56/D59,
all superseded by D75; the incidents stand in the decision log, and the
old table is in this file's history at `d283600^..` for anyone excavating.

Rejected in the shared-tree era, so this is not re-litigated (each for a
reason the workspace model makes moot rather than wrong):

- **A mutex or wait-gate around `cargo test`.** It was uncontended exactly when
  the damage was done: the neighbour was *editing*, not running cargo.
- **`git stash`ing foreign files** to clean the tree — could destroy another
  agent's in-flight work. Never.
- **Per-file test filtering** — the crate must compile as a whole before any
  test runs.
- **Worktree isolation** — deferred by D28 at 2–3 agents, its precondition
  (claims off the per-worktree filesystem) satisfied by D73, and **built by
  D75**. The deferral record stands as the reason the stages ran in the order
  they did.

### The orchestration tax — measured 2026-08-12

A user-ordered task-orchestration evaluation (`diffuse.20260812-130308-3b6`,
run-mode menu; user override, Opus family rather than the Fable-pinned
`evaluate` agent) measured what the pipeline costs the sessions that use it.
Sources: `.aurora/stats.d/` at 243 rows and the harness's own database at
21,330 recorded tool calls.

- **`task.sh` is 20.5 % of every assistant turn this repo has ever taken** —
  3,726 of 18,187, about $527 at the measured $0.142/turn average. In the 18
  product sessions since `TOOL-76`, it is 18.6 %, from 11.8 % on a large row
  (`1.10`) to **47.2 %** on a small one (`4.10`, $1.68). The tax is regressive:
  it is heaviest on exactly the small rows one-task-per-session produces.
- **`TOOL-76`'s fusion did not reduce it.** 14.7 `task.sh` calls per product
  session before, **15.6** after, at 18/18 adoption of `start` and `finish`.
  It fused the two *fixed* ends (~4 turns); the distribution is dominated by
  variable calls it did not touch — `lint` 3.28/session, `done` 1.78, `next`
  1.33, `log` 1.33, `status` 1.22, `claims` 1.11. **The lesson is directional:
  fuse along the write path, not along the ritual.** Another ritual-end fusion
  is measured to be worth approximately nothing, and that is the reason
  `TOOL-98` is shaped as a filing command rather than a bigger `finish`.
- **98 % of the dependency graph carries no scheduling information**: of 538
  edges, 529 point at rows that are already done and only nine gate anything;
  67 % name a row they share a file with. That is `TOOL-96`'s subject, and
  filing the three rows below demonstrated it live — the first `lint` returned
  nine findings, every one against a done row, cleared by re-pointing one edge
  at the most recent owner of the same file.

What is **not** wrong, and should not be re-litigated: claims as board refs
(D73) recorded zero double-claims in 243 sessions; workspaces (D75) left no
stranded trees; the `done` gate caught ~24 compile/test failures before they
reached the integration line; the tool error rate is 0.3 % (73 of 21,330);
`lint` is 1.9 s and a warm `cargo test` 6.5 s, so latency is nowhere the
problem. The pipeline's correctness is in good shape; its cost per session is
what these rows address.

Filed from that pass, all three over `scripts/task.sh` and therefore a chain:

- [x] `TOOL-96` — `lint`'s overlap check skips pairs where either row is done
      (promotes `IDEA-209`; deletes the waiver treadmill, 18 → 33 lines in 28
      hours). Blocked only by `TOOL-95`, a two-comment fix, because both edit
      `scripts/task.sh`. **Done 2026-08-12**: the pair loop skips any pair with
      a done side, and all 32 `overlap` waiver lines went with it —
      `.aurora/waivers` is five `idea-gap` lines and its header now. The graph
      section reports **0 waived, 0 waiver lines**, against 33 waived before.
- [x] `TOOL-97` — a row filed during a session reaches that session's workspace
      (promotes `IDEA-192`; the defect hit `TOOL-69` and again `PERF-3`, whose
      session did the unwritten recovery by hand). **Done 2026-08-12**: the
      rule is stated once — **rows are written in the tree that holds the
      claim** — and the three places that used to leave an agent guessing now
      enforce it. `workspace`/`start` carry the CLAIMED id's own row and brief
      into the workspace (moved when untracked, so exactly one copy survives,
      and nothing else travels); every `unknown task` refusal names the tree it
      looked in and, when the row is in the other tree, prints the `mv`; and
      `commit` warns from a workspace when the primary still holds untracked
      coordination files. Both skills say where the file goes and how to
      recover a stranded one; 25 new selftest checks cover the round trip
      (file in the primary → carry → file inside the workspace → `done` →
      commit → land).
 - [x] `TOOL-98` — `task.sh file <task|idea>`: mint, row, brief and lint in one
       call; filing costs four turns today. **Done 2026-08-13**
       (`veidis.20260813-093246-e95`): `task.sh file <task|idea> <who> --deps
       <csv|-> --files <csv|-> -- <title>` mints the id, writes the row (and a
       task's `PLAN.d/<id>.md` stub with the D71 heading and the four
       task-proposal sections), derives the wave, and runs lint — one call
       where filing used to cost four turns. `--deps`/`--files` are required
       for a task and refused rather than guessed; a refusal before the write
       burns the mint in the same call (no reservation is ever left unfilled),
       and a lint finding is reported with the row still written. The D18 queue
       block is deliberately not printed (it stays `finish`'s). Both filing
       skills and AGENTS.md name it the normal route; the hand-written route
       stays documented. New `file` box in the suite (chunk 6): clean task +
       idea filings, an overlap finding reported with the row on disk, and the
       pre-write refusals burning their mints — 32 checks.
- [x] `TOOL-107` — the coordination suite runs in parallel, and stops sleeping
      (ordered ahead of `TOOL-97`: both edit `scripts/task_selftest.sh`).
      **Done 2026-08-12**: **119.9 s → 35.5 s**, same 1200 checks, and the
      transcripts of a sequential and a parallel run are identical line for
      line bar the soak's contention-dependent rebase count. Two changes.
      *Idle time*: 22.9 s of the old run was `sleep` — the `--wait` fixers now
      fire on the transcript evidence that attempt 1 failed instead of on a
      five-second clock (which also retires a race the margin could only
      argue away), and `board_sync`'s 0.4 s retry backoff joins
      `WAIT_POLL_SECS` in the one-line rewrite the sandbox copy already did,
      asserted in both directions. *Parallelism*: the file is cut at `# @chunk`
      markers into eight chunks that run as separate processes, each with its
      own mktemp sandbox, board and cargo cache; `--jobs 1` still runs the file
      inline, unchanged, and is the reference. The critical path is now the one
      chunk that could not be cut — commit box through the ten-agent land soak,
      33 s of the 35 — and the seam where a future row cuts it is commented in
      place.
- [x] `TOOL-109` — cut that last chunk (the seam `TOOL-107` commented in place).
      **Done 2026-08-12**: **35.6 s → 24.1 s**, same 1200 checks, same two-mode
      acceptance — a sequential and a parallel transcript identical line for
      line bar the soak's two contention-dependent numbers. The commit box's
      construction is a prelude function (`install_commitbox`) with its
      `cbox`/`cgit`/`wbox`/`wsp`/`btip` helpers beside it, so `chunk_prologue`
      can rebuild it; the 35 s chapter is now five chunks — commit, workspaces
      + landing, twenty-workspace + soak, and the fused ritual — at 3/24/18/5 s
      under load. Two things the row learned rather than assumed. *The
      dispatcher was batching*: it launched `$JOBS` workers then waited for
      **all** of them before launching any of the next, so one slow chunk idled
      every other worker; it is a pool now, worth 33.1 s → 28.0 s at
      `--jobs 6`. *A shared cargo target dir for the fixture crate was measured
      and REJECTED* — it looked like 16.3 s → 9.9 s until the run was read: that
      run had 110 red checks and was fast because it skipped the work. Honestly
      re-measured it is 16.1 s against 16.3 s, noise, and the complexity was
      reverted. The floor is now the workspaces + landing chapter: 16.1 s alone,
      ~24 s beside ten neighbours, and ONE chunk because its telemetry section
      reads back events every case above it produced — a boundary inside it
       would have to seed those events instead of earning them, which is the
        assertion, not the fixture. `chunk_prologue`'s rule is written down that
        way now: fixture, never assertion.
- [x] `TOOL-110` — the workspaces+landing chapter, the last one-chapter wall,
      is three chunks. **Done 2026-08-14**: the stretch that was one 16.1 s
      chunk (22 s beside ten neighbours here) is now workspaces, landing and
      reclamation at 7/15/9 s, same 1306 checks, `--lint-chunks` clean over 13
      chunks, and the two-mode transcripts identical bar the soak's two
      contention-dependent numbers and one PRE-EXISTING flake (below). The cut
      was the one TOOL-109's rule 2 named and refused to fake: no prologue
      seeds an event a case asserts. Instead each chapter reads back, at its
      own end, exactly the events it produced — the workspace chapter asserts
      `done N green` and `land N marker=yes`, the landing chapter its four
      (`done F red` + leg/verdict, `land DH rebases=1` + measured regate,
      `land U marker=no`, `land F conflict`), in the old section's order, and
      the `gate runs`/`rebases` summary lines went to the soak, the only floor
      where ten agents make them meaningful; the clear-guard refusal moved
      with the workspace chapter since only the soak clears successfully. Two
      things the shape made load-bearing. *`ev_n` is prelude now*: defined
      inside the old chunk-9 text, it was invisible to the landing chapter's
      worker — first run, 6 red — so it sits beside `board_ls`. *The
      reclamation chapter's fixtures are prologue-built* (`install_commitbox_reclaim`):
      remove/sweep behaviour is what that chapter proves, so the five
      keep-state trees are its box (rule 2); and chapter boundaries now force
      the hand-off to be written down — the landing chapter's cleanup keeps
      U/F/DL/DH's trees but releases U's CLAIM, which the reclamation chapter
      re-takes idempotently, because a live claim left across the boundary is
      a leak into the soak's floor. **The wall is chunks 3/4 now**, exactly as
      the brief predicted: 18 s and 34-35 s under today's two-claim load —
      the selftest chapter no longer bounds the gate. Pre-existing, not from
      this row: `--jobs 1` (only) fails `next keeps the derived order over
      the available subset` on this machine, reproduced on the UNMODIFIED
      tree both ways — the chunk-2+ citations fixture's PLAN.md mentions "A",
      and that case's `run` helper re-seeds rather than resets; parallel mode
      never sees it because chunk 1 runs alone. `IDEA-230`'s family; a fix is
      `run`-local, not this row's.


- [x] `TOOL-129` — heightfield tessellation clips boundary cells to the loop
      instead of keeping them whole. **Done 2026-08-13**
      (`noctilucent.20260813-160055-39a`): the covered region is the pcurve
      rings *triangulated* (`0.5a`, in the grid's own frame — a non-convex
      boundary cannot be composed of half-planes directly, an infinite cut
      past a notch edge removes cells the segment never reaches), each cell
      clips against the triangles overlapping it, cells covered whole keep
      F9a's exact mesh (the SW–NE diagonal is pinned: a bilinear patch's
      triangulation is not diagonal-invariant), and partial cells fan their
      clipped pieces with cut corners evaluated on the bilinear patch in the
      cell's own frame. The boundary renders its own edge — the L-shaped
      fixture contributes exactly the loop's area — and `clip_half_plane`'s
      certified-side band rules keep a hairline the worst case and a skirt
      structurally impossible. See `PLAN.d/TOOL-129.md`.

- [x] `TOOL-131` — the benchmark harness: zero-dependency perf probes as
      `crate/examples/perf/*.rs` behind one `pnpm perf:core` entry point.
      **Done 2026-08-13** (`twilight.20260813-140805-b60`): four files —
      `bench.rs` (a `#[path]` shared module, *not* a cargo target: example
      auto-discovery does not descend into subdirectories, so each probe has an
      explicit `[[example]]` stanza in `crate/Cargo.toml`, and the manifest
      stays at glam+bytemuck+log with no criterion, per D22) and the
      `perf-heightfield` / `perf-solid` / `perf-codec` probes. The timed loop
      calibrates to a 500 ms span and clamps at 50 M iterations; probes assert
      their fixtures in `main` before timing (no `#[cfg(test)]` module — D40's
      failure mode through cargo's `test = false` example default, so one
      would run on no runner). First numbers on this machine: heightfield
      queries 23–84 ns/point flat with grid size, tessellation ~35 Mtri/s up
      to the 8192² grid's 134 M-triangle mesh, codec ~220 MB/s encode /
      ~135 MB/s decode at 64–1024 elements, extrude 2.3–46 µs and subtract
      30–102 µs by operand complexity. Renderer/frame perf is `TOOL-134`,
      deliberately out of scope here.

- [x] `TOOL-133` — benchmark baseline + regression comparison (the reserved
      additive v2). **Done 2026-08-13** (`revontulet.20260813-155823-a17`):
      `crate/examples/perf/baseline.rs` (a `#[path]` module in `bench.rs`'s
      exact pattern: TSV record render/parse/diff, no serde, no new dep — the
      manifest stays glam+bytemuck+log per D22), the `perf-baseline` driver
      example, and the checked-in `crate/examples/perf/baseline.tsv`. One
      record per probe row, storing *measured* values (iters, span_ns,
      rate_count, heap_mb) and deriving `ns/op`/throughput at comparison time
      — a stored derived number would let two runs disagree about what was
      measured. The `threshold` column (per-row `ns/op` ratio, default 1.30)
      exists from day one so a later hard gate is additive, not a format
      migration (D12, the brief's named extension). `--check` re-runs all 30
      rows, prints base/fresh/ratio/limit per row, exits 1 past a row's
      threshold; `--write-baseline` refreshes the file and stamps the hardware
      in the header (the brief: the file is the reference every later run is
      judged against). Wired as `pnpm perf:core:check` / `perf:core:baseline`;
      `perf:core` keeps v1's three-table behaviour byte-for-byte. Advisory by
      posture — nothing gates on it (a hard gate on a noisy machine is a liar;
      measured run-to-run drift on identical code is ~5%, a genuine
      algorithmic regression sits far outside the 30% band). The driver
      `#[path]`-includes each probe's source so it measures byte-identical
      work; the `crate::bench::` absolute path (never a sibling `bench::`) is
      load-bearing — a relative path names a second, distinct `Row` type under
      the driver that its `Vec<bench::Row>` cannot hold.
- [x] `TOOL-135` — `classify` never answers `Site`, pinned as a tested
      invariant. **Done 2026-08-13** (`substorm.20260813-230056-b1a`): the
      decision is **never** — a plan footprint swept along `+Z` cannot be
      terrain, and imported ground arrives as a `Site` element minted
      directly by `F9d`'s DEM import, so no third measurement is added.
      A terrain-shaped sweep (the 1 km grid case) honestly classifies
      `Slab`; `Site` stays reachable for authored geometry only through
      `Class=Site`. Pinned in
      `crate/src/command/tools/mint.rs#no_footprint_ever_classifies_as_site`
      — the sweep covers the shapes the heuristic could be accused of
      misreading — with the reasoning in `classify`'s doc so the absence of
      `Site` in its body reads as a decision, not a gap.

- [x] `TOOL-140` — the model-origin policy for DEM import. **Done
      2026-08-13** (`keogram.20260813-225945-e08`):
      `DemGrid::resolve_model_origin` in
      `crate/src/persist/import/dem.rs#pub fn resolve_model_origin` is the one
      door every importer walks through before `into_heightfield`: a
      georeferenced document passes its georef's eastings/northings (the
      terrain lands where the survey says it is); an ungeoreferenced one
      re-anchors to the window's own SW corner (the terrain lands at the
      model origin); and either way the placed window is checked against the
      D8 ±1e4 m band (`MODEL_DOMAIN_HALF_EXTENT`), refusing typed —
      `DemImportError::OutsideModelDomain` with the placed extent and the
      re-anchor fix named — rather than clamping or recentering, because a
      moved terrain is a wrong terrain and the failure this policy exists
      against is the silent one. Tiled/LOD terrain is the named D12
      extension: per-window resolution against one document origin, so the
      policy scales without re-anchoring. F9d's caller reads the policy from
      the dem.rs module header and `PLAN.d/F9d.md`.

- [x] `TOOL-134` — renderer/frame perf harness: the browser-side probe
      measuring what the kernel probes cannot see. **Done 2026-08-14**
      (`alpenglow.20260813-230036-d55`): counters where the cost is spent —
      `Renderer` carries per-frame `frame_draw_calls` / `frame_upload_bytes`
      (every `draw_indexed`/`draw` and `write_buffer` in `render`, reset per
      frame), the rAF loop records wall-clock frame spans into a 240-frame
      ring, and `App::sync_scene`'s upload closure accumulates mesh-upload
      bytes/ms since the last reset (`sync_objects`'s callback widened `Fn` →
      `FnMut` for exactly this — additive, every caller still compiles). Read
      on demand through the new `wasm_api/perf.rs` (`perfReset` /
      `perfSnapshot`, plain object with its pinned `PerfSnapshot` TS
      interface — `2.1a`'s gate), never per frame across the boundary
      (invariant 6). The `/perf` page (`perf.html` + `src/perf.ts` +
      `src/lib/components/PerfPage.svelte` + `src/lib/aurora/perf.ts`, all new
      files — the row owned `package.json` only) builds its own renderer on
      its own canvas, boots none of the app shell's autosave/recovery, and
      prints rows in TOOL-133's shape (probe, scale, ms, rate, MB): a build
      probe driving N×N `Box` grids (10/32/100) through `commandInput`, and an
      orbit probe spinning the camera 600 frames at each scale. Wired as
      `pnpm perf:web`; `vite.config.ts` gained a second rollup input so
      `pnpm build` emits `dist/perf.html`. **Headless is deliberately not
      shipped**: no browser binary exists on this machine, WebGPU under
      headless Chromium wants `--enable-unsafe-webgpu` and is flaky
      everywhere, and a driver (playwright/puppeteer) is a D22 dev-dependency
      decision the brief defers to the user — the manual page is the
      deliverable, and D46's deferred browser smoke test can ride these same
      counters later (D12, the brief's named extension). Nothing gates on the
      output: advisory, like TOOL-133.

- [x] `TOOL-245` — the headless perf-capture harness scaffolded as its OWN
      repository (`aurora-perf-capture`, a sibling checkout), per D91.
      **Done 2026-08-15** (`zenith.20260815-103146-ffa`). The dependency
      direction is the decision: the capture repo runs `puppeteer-core`
      against a SYSTEM Chromium (`AURORA_CHROME`, else PATH — it downloads no
      browser ever, the same posture D22 keeps here) driving this repo's
      built `dist/perf.html?autorun=1`, so the browser-driver tree never
      enters this repo's `devDependencies` and nothing in this repo depends
      on the harness. This repo's side of the seam is exactly two touchpoints,
      both additive: `PerfPage.svelte` gained an `?autorun=1` mode that runs
      the full probe set unattended and publishes
      `{state: booting|ready|running|done|error, rows, error}` on
      `window.__auroraPerf` (the interactive page is unchanged without the
      flag), and `check_web_perf_baseline.sh`'s printed procedure now names
      the headless route beside the manual one. The harness writes
      `captures/<stamp>.tsv` in `baseline_web.tsv`'s row shape (probe, scale,
      field, value, `-`) — the recorded-number artifact TOOL-239's CI
      advisory job can later diff without running a browser (D12, the
      brief's named extension; the contract — page, counters, artifact shape —
      lives in the capture repo's `src/contract.mjs` and its README). D46's
      deferred browser smoke test rides the same harness as `pnpm smoke`
      (canvas non-blank via composited screenshot, one command round-trip via
      the autorun seam). Verified end-to-end on this browser-less machine:
      `pnpm build` builds this repo's `dist`, and `pnpm capture` / `pnpm
      smoke` report "no usable Chromium" and exit 2 — the correct, intended
      result where no browser exists, matching TOOL-134's record. Advisory
      only, never CI-gated; headless WebGPU flakiness stands as recorded.

- [x] `TOOL-144` — terrain size policy at import + the undo-ring measurement
      D88 priced around. **Done 2026-08-14**
      (`kimik3.20260814-085948-fb8`). Two halves. **Measure:** the new
      `perf-history` probe (`crate/examples/perf/history.rs`,
      `pnpm perf:core:history`) imports a 2048 × 2048 terrain, pushes it
      through a `History`, and prints `/proc/self/status` `VmRSS`/`VmHWM`
      (plus cgroup v2 `memory.current`/`memory.peak` when present) before and
      after each record — a memory series, not a `bench::Row` throughput
      table, so it is deliberately not in `perf-baseline`'s row set (absolute
      RSS is machine-relative; only the per-record slope is portable, and it
      is asserted in `main`, never gated — the repo's perf probes are
      opt-in). Measured on this machine: **32.0 MB resident per record**,
      exactly the grid's own `Vec<f64>` clone, a six-record ring of one tile
      holding ~256 MB — the number `History::DEFAULT_CAPACITY`'s comment and
      the threshold below now cite where both said "unmeasured" before.
      **Policy:** `DemGrid::estimate_grid_bytes` in
      `crate/src/persist/import/dem.rs` computes `cols × rows × 8` from the
      grid just read, and past the named
      `SIZE_WARNING_THRESHOLD_BYTES` (64 MiB — the grid size at which a few
      undo records of a few tiles decide the WASM tab's memory budget) the
      import record warns: `TerrainOutcome.size_warning` crosses as the
      record's own `TerrainSummary.sizeWarning` sentence (estimate,
      threshold, and the smallest `Stride=n` landing back under it — the
      user-facing advice), appended to the `ImportTerrain` command's
      `terrain_report` too. **The import succeeds either way** — the policy
      informs, never refuses (D88 accepted the cost; the gap was that the
      user could not see it coming). D12 room left: the estimator's window
      form (`estimate_windows_bytes`) takes a *list* and sums, so TOOL-149's
      tiled import applies the same threshold to the whole rather than
      re-litigating it per tile.

- [x] `TOOL-242` — budget the undo ring at terrain scale: the heightfield
      grid behind an `Arc`, so a ring of clones shares an unchanged grid
      instead of paying one 512 MB copy per record. **Done 2026-08-15**
      (`nightsky.20260815-102919-679`). The perf panel's Scale seat named the
      gap TOOL-144's import warn and TOOL-178's display budget both miss: the
      undo ring itself, `History::push` deep-cloning the whole `Snapshot` —
      and with it the terrain grid's `Vec<f64>` — per record, so ring depth
      × 512 MB per 8192² Site was 1.5-2.5 GB the tab could not afford.
      **The choice is the brief's option (b), copy-on-write, taken on a
      measured number** (TOOL-145's rule: printed, not asserted).
      `crate/src/kernel/topo/carrier.rs#struct Heightfield` keeps its
      elevations behind an `Arc<Vec<f64>>`: a `Clone` shares the buffer, and
      the one producer of a changed grid (`try_transform_grid`) builds a
      fresh `Vec`, so an unchanged terrain costs one allocation however deep
      the ring runs. The bound the ring now states is over **distinct**
      grids, measured by the new `History::heightfield_bytes`
      (`crate/src/command/history.rs`), which dedups grids by their shared
      buffer's identity across the retained snapshots; a new
      `Topology::heightfield_grids` iterator is the read-only walk it uses.
      The `perf-history` probe now prints both numbers on one run — the
      ring's `heightfield_bytes` (one distinct grid) beside resident memory —
      and the measured gain over a 2048² tile is that 8 ring copies hold
      **32.1 MB (one grid)** where the old deep-clone ring held ~224 MB: the
      per-record slope collapsed from one grid per record to the arenas minus
      the elevations. Four tests pin the bound: an unchanged terrain across
      many records costs one grid, a distinct edit adds exactly one (two for
      pre/post, never depth-many), a grid the cap drops stops counting, and a
      model without terrain measures zero. Undo/redo semantics are untouched
      — the sharing is an optimisation under an unchanged grid, and
      `PartialEq` still compares samples. `App::saved`'s clone note is
      updated to match. D12 room (the brief's named extension): TOOL-243's
      shared-memory terrain worker is the direct consumer — with the carrier
      already behind an `Arc`, the worker's
      elevations-behind-shared-memory half has its seam, and this row's
      representation is the one TOOL-243 cites. `done` was `--force`d past 4
      D24 citation findings in `PLAN.d/TOOL-254/256/257.md` (pre-existing at
      the base, another session's ideas-pass briefs); this row's files cite
      nothing stale. Host tests 1750 passed (kernel).

- [x] `TOOL-254` — georef: the evidence bar for a
      `KNOWN_DATUM_OFFSETS` pair, stated once in the table's doc comment —
      a declared identity (recorded `0.0`, asserted by the owning
      registry/agency) or a measured constant (number, accuracy class and
      source recorded beside the entry); a pair failing the bar is absent,
      never approximate-and-unmarked. A kernel test pins the two
      construction-enforceable invariants: one row per pair (a duplicate
      would be silently unread under `find_map`), and symmetric
      `known_offset` reads in both directions. No conversion machinery; the
      second pair itself is not added — the bar is what its reviewer
      applies. **Done 2026-08-15**

- [x] `TOOL-223` — typed one-shot osnap overrides at point prompts:
      `end`/`mid`/`cen`/`quad`/`perp`/`tan`/`near` arm that `SnapKind` for the
      **next pick only**. **Done 2026-08-14**
      (`keogram.20260814-212939-428`). Three parts, one per owned file.
      **Vocabulary** (`crate/src/snap.rs#fn oneshot_kind`): each `SnapKind`
      advertises its Rhino-spelled words via
      `crate/src/snap.rs#fn oneshot_words`, resolved exact-and-case-insensitive
      (never prefix-matched — the abbreviation space belongs to the prompt's
      own keywords); `Surface` has none (it is `TOOL-141`'s placement toggle,
      and a one-shot of it would have to outlive its pick — the sticky
      semantics refused). `Snapper::with_kinds` is the per-query re-kind the
      override rides. **Capture** (`crate/src/command/acquire.rs`): the
      override is a `Cell<SnapKindSet>` on `Acquire`, armed by
      `arm_oneshot`, spent by `Acquire::snap` on **every** query — hit or
      miss, because a miss is still the pick the user aimed. It rides a
      per-query *copy* of the persistent snapper (`with_kinds`), so the
      persistent set and its `3.9`-scaled radius are never rebuilt and cannot
      be leaked into. **Resolution** (`crate/src/command/session.rs`):
      `answer_keyword` tries a word the prompt's keywords reject as a
      one-shot, at a **point prompt only** — a number or keyword prompt
      resolves through no snapper, so a shot armed there would wait to fire
      on a later command's first pick. Armed words answer `Noop` (the prompt
      is not consumed — the override shapes the pick it still waits for) and
      the message reads `Start of line [end]`; the record clears on the
      answered point, a re-ask, or Escape/Enter. The boundary wire is in
      `crate-wasm/src/wasm_api/pointer.rs#fn acquire_at` (done-row-owned, no live claim):
      the session's record is re-armed into `Acquire` on **every** pointer
      event, so the preview shows the override on every move and the click
      still finds it armed. Tests pin armed/consumed/restored at both layers;
      `pnpm test:core` 1868 passed. `done` was `--force`d past 21 citation
      findings that are all in `PLAN.d/TOOL-205..211.md` (other sessions'
      briefs carrying line-number citations); this row's files cite nothing
      stale. D12 room: the per-pick arming is the seam for typed point
      filters (Rhino's `.x`/`.xy` family).

- [x] `TOOL-178` — TessCache byte accounting + eviction. **Done 2026-08-15**
      (`parhelion.20260815-102838-aea`). The `(SolidId, DisplayStride)` cache
      (`crate/src/kernel/tess.rs`) now exposes `content_bytes()` (Σ 36·V +
      12·T per held `MeshData`) and enforces a stated LRU policy against
      `TessCache::DISPLAY_BYTE_BUDGET` (**384 MiB**, document-wide — the
      2026-08-15 panel's correction that per-solid budgets do not sum across
      hysteresis × N tiles). The per-entry charge is `60·V + 24·T` — MeshData
      plus the retained `PickMesh` (24·V + 12·T) charged once where it
      derives, ~168 MB against TOOL-176's probe-pinned 544 MB stride-8 live
      set; the `GridMesh` mint is churn (GC'd per re-mesh), priced at zero,
      and the GPU-side buffer wall is named out of scope. `CacheEntry` gains
      a `last_used` stamp (a monotonic counter, not a clock the pure crate
      cannot name); an insert that overflows evicts the **coldest display
      stride** until the charged total fits, and the per-solid
      `DisplayStride::EXACT` entry is **pinned** — volumes, exports and the
      validator must not pay a full re-tessellation because the camera
      orbited (the Kernel seat's condition). The key contract TOOL-145/146
      rely on is untouched: eviction removes cold entries wholesale, never
      merges strides or shares meshes across keys, and an evicted stride
      re-tessellates under its own key on next request — so the `crate-wasm`
      upload path cannot dangle (its `MeshId`s point at GPU buffers, never
      into the cache), a contract `Scene::upload_mesh`'s doc now states.
      Host tests drive an orbit across band revisits asserting the charged
      total stays under a scaled budget, the evicted entry is the coldest,
      and the exact entry survives pressure it entered first into. The
      budget number may move when TOOL-176's probes do; the policy is the
      deliverable. D12 room: `content_bytes`/`entry_charge` are the seam
      TOOL-149's per-tile budgets and the named GPU-side accounting
      follow-up hang from.

- [x] `TOOL-180` — the heightfield wireframe no longer walks triangles.
      **Done 2026-08-15** (`kimik3.20260815-111521-23c`). `Frame::outline`
      ran `MeshData::edges()` per rebuild — an O(3T) `HashMap` over every
      index of the mesh, ~10 GB transient at the 8192² exact terrain — to
      draw an outline that is, for a heightfield top, the kept-sample
      walk's own perimeter plus the boundary cut. The new
      `heightfield_wireframe_edges` (`crate/src/geometry/mod.rs`) emits
      that set structurally: the top face is recovered as the connected
      component of triangle 0 under shared-index adjacency (flat shading
      shares no index across faces, so the walls never join it), a
      relative lattice decode anchored by dominant 1/64 fraction bucket
      and z-validated shift names each kept sample's slot, and the outline
      is the perimeter runs (O(perimeter)), the whole-cell sides facing a
      non-whole neighbour, and `edges()`'s own count==1 confined to the
      piece fans' **index** pairs — O(clipped cells), never O(T). The one
      subtlety the tests pin: across a whole/clipped seam the slot table's
      band shares a corner, so a fan pair that is a whole cell's side is
      internal (the surface continues) while a region-triangulation piece
      split draws doubled in both producers — index-keyed counting matches
      `edges()` on both. `OverlayLines::wireframe` takes an optional
      `(&Heightfield, DisplayStride)`; walls and base keep `edges()`.
      Tests: positional parity with `edges()` on a 9×7 grid at EXACT and
      stride 2, parity on the boundary-cut L fixture (piece-split doubling
      included), and a 65² count assertion (exactly 256 edges against
      8 k triangles). TOOL-181 (the outline must fetch the display-stride
      mesh, not the EXACT key) is the remaining half of the selection-cost
      story and is unblocked.

- [x] `TOOL-181` — selection/wireframe no longer builds the exact terrain
      mesh. **Done 2026-08-15** (`corona.20260815-120049-c14`).
      `Frame::outline` fetched the mesh it outlines by the exact
      `(SolidId, EXACT)` cache key, so clicking the ground — the single
      most frequent architect interaction — built the full 4.03 GB exact
      mesh of a strided terrain solid even while the display path drew
      the camera-chosen stride. The fetch is now
      `mesh_with_stride(..., entry.stride, ...)` — the same display key
      `sync_objects` uploaded the mesh under — which for a solid whose
      display never left `EXACT` is the exact fetch it always was (the
      two keys are one) and for a strided terrain is a cache hit on the
      mesh on screen. The outline draws over the displayed geometry,
      which is what the user sees; colours, weights and the
      `TOOL-180` producer pair are untouched. Tests: a strided terrain
      entry outlined by both producers (stub store, the `TOOL-56`
      pattern) asserts the exact key is absent from the cache
      afterwards — pinned by a new `TessCache::drop_exact` test hook
      that makes an exact-key fetch observable as a re-insertion — and
      an exact-displayed solid still fetches the exact key. Verified
      against the defect: the keep-test fails on the old fetch.
      `TOOL-182` (stride-aware pick and display) is unblocked.

- [x] `TOOL-173` — suppress the run-mode auto-trigger when opencode resumes
      an existing session (`-s`/`--continue`). **Done 2026-08-14**
      (`parhelion.20260814-212849-89c`; finishing landed by
      `vesta.20260814-212632-ea8` after the holding session dropped
      mid-finish). The plugin's only stand-down was bus `activity`, and a
      resume is silent on the bus — the TUI loads stored history over plain
      HTTP — so the trigger landed in the resumed conversation (measured:
      injected ~2.2 s, processed as a turn ~3.4 s into the resume). The fix
      is the brief's preferred route, a positive-confirmation gate
      (`safeToDeliver` in `.opencode/plugins/run-mode-menu.ts`) before any
      TUI write: the newest session *in this project directory* must be
      either stale or empty. A resume bumps its session's `time.updated`,
      so a just-updated populated session is a live resume and the trigger
      stands down; a just-updated EMPTY session is a genuinely fresh start
      (the TUI creates its session lazily on first submit) and the menu
      fires exactly as before. Scoping `session.list` by `directory` keeps
      another project's resume from suppressing this one's menu — the hole
      IDEA-248's heuristic warning named. Failure of the query fails closed
      (no auto-trigger; the typed path in run-mode.md is untouched), and
      the effect-verified delivery phases for the fresh case are unchanged.
      `done` was `--force`d past the 21 citation findings in
      `PLAN.d/TOOL-205..211.md` (pre-existing on this tree's base, fixed on
      `main` by `TOOL-230`); the row's one file is TypeScript, which the
      citations leg does not read, and the rest of the gate passed.

- [x] `TOOL-260` — the run-mode autostart fired only in the crash-recovery
      window and never in a clean follow-up start. **Done 2026-08-15**
      (`corona.20260815-autostart`). TOOL-173's `safeToDeliver` gate read a
      populated, recently-updated newest session as a live resume — but
      every agent session stamps `time.updated` on its closing turns, so a
      start within 30 s of the previous process exiting (the dominant case
      in the fleet's day, measured in the opencode log: nine of ten starts
      on 2026-08-15 suppressed, the tenth was the only one whose predecessor
      had been dead >30 s) stood the trigger down with no toast. The fix
      adds the third leg the brief named: `client.session.status()` reports
      `busy`/`retry` only while a processor is attached and working a
      session, so a populated+recent newest session that is `idle` (its
      process exited) is a fresh start and the menu fires, while a resume
      being actively processed still suppresses. Verified by `tsc --strict`
      against the SDK's `SessionStatus` type; the effect-verified delivery
      loop and the typed-trigger path are untouched.

- [x] `TOOL-263` — the contour view settings (`index_every`, `interval`)
      persist to DOC under schema v4; a saved document reloads its contour
      weight. **Done 2026-08-15** (`nightsky.20260815-120234-4be`).
      `SchemaVersion::CURRENT` 3 → 4: twelve bytes
      (`u32` cadence | `f64` interval) always written after the curve-owner
      block, before the stored-frames tail — the always-written answer
      v3's owner count took, for the same two-optional-tail reason.
      `from_parts` stops resetting the field (nine parameters now, the
      compile-guard kept); a file below v4 decodes as the `(5, 1.0)`
      default, the same honest arm as the v1 georef datum. The interval is
      refused when not finite and positive (`LoadError::Refused` naming a
      new `Part::ContourIndex`); the kernel's run-time floor (`1e3 ·
      linear()`) stays the `Contour` run's own check, mirroring how a
      stored tolerance is stored as given. The dump's wire walk skips the
      twelve bytes at v4 (the in-place shape a schema bump legitimately
      needs there). `fixtures/v4.aurora` frozen beside v1..v3; the v3
      writer test retired as v1's was by v2. Suite: 1950 tests pass, 2
      ignored.

- [x] `TOOL-262` — the `ContourLabel` command: pick a contour polyline, mint
      its elevation as stroke text beside it in plan. **Done 2026-08-15**
      (`kimik3.20260815-120159-2c1`). `TOOL-175` shipped the label producer
      (`draw_contour_label`) but nothing called it; this wires the pick. The
      new `ContourLabelTool` (`crate/src/command/tools/contour_label.rs`)
      asks one point, and the pick hands it the contour: `pointer.rs`'s click
      records the curve under the click and the on-curve point into a
      thread-local, which `App::answer` hands the tool through a new
      `Tool::set_pick` hook + `ToolRunner::answer_with_pick` — the same
      told-not-asked seam as `set_selection`. The level is read off the
      chain's corners (`contour.rs`'s one-chain-one-level seam), never
      re-marched; a contour is gated as level-constant AND Site-parented
      (`draw_curves`'s own parentage read), so a free-standing level line or
      a ramp refuses with a sentence, as does a typed point (which names no
      curve). The label is a `ContourLabel` struct (draw.rs), formatted by
      `contour_label_format` in the display unit minus the unit suffix the
      stroke face cannot draw, carried out of the committing tool via an
      `AsAny` downcast into `Outcome::contour_label` — the same hand-off
      `Tool::context` makes for `Effect::Context`. It reports
      `Effect::Nothing` (annotation, not model state, D48), and `settle`
      draws it into the model overlay. Tests: a picked contour labels at the
      anchor with the level off the chain; the level is read off the seam,
      not recomputed; non-contour and typed-point refusals name their cause;
      a contour gone by commit reads as `SelectedCurveGone`. Named seam left:
      the label persists until the next model-half overlay rebuild (a
      selection change), because the persistent producer belongs in
      `wasm_api/draw.rs`, which this row does not own.

- [x] `TOOL-264` — contour label style settings: `Height=` (glyph-box
      height) and `Decimals=` (elevation decimal places) as additive
      `Document` settings beside `contour_index`. **Done 2026-08-15**
      (`parhelion.20260815-123526-7f1`). The `D12` extension `TOOL-175`'s
      brief named: `Document::contour_label_style: (f64, u8)` +
      `set_contour_label_style`, the setter refusing a non-finite or
      non-positive height (`false`, no bump) — the model's refusal shape, and
      the floor `set_contour_index` documents. Not persisted: it defaults in
      `from_parts` exactly as `sections` does, the schema arm being
      `TOOL-263`'s to widen, and rides the `Snapshot` like `contour_index`.
      `contour_label_format` takes the decimals count (3 is what it printed
      before the setting existed, `format_length`'s trailing-zero trim at any
      count). The `ContourLabel` tool declares `Height=`/`Decimals=` on its
      own `spec`, captures them in `set_option` — a non-number dropped with a
      `log::warn`, since `ToolError` lives in `command/tools/mod.rs` which
      this row does not own — and applies them at `commit`: `Height=` converts
      against the display unit there (the document that declares it readable
      only now), both halves write through the checked door, and the label
      mints at the new style. A run that sets an option reports
      `Effect::Model` so the settings write takes the run's one undo record
      (`contour_index`'s own ride; `CPlane Save`'s `store_frame` reports
      `Model` for a settings-only write too); a no-option run stays
      `Effect::Nothing`, the annotation `TOOL-262` shipped. The `settle`
      hand-off is gated on the label, not the effect, so the label lands
      either way. Tests: a changed height changes the stroke extent in plan
      (extent scales 4× for a 4× height), a changed decimals changes the
      formatted text, the style reads back off the document and is compared
      by `eq`, a refused height changes nothing, `Height=500` under a
      millimetre document is the half-metre box, and a no-option run mints at
      the document's standing style. Suite: 1824 lib tests pass.

- [x] `TOOL-266` — a parametric box's recipe-held footprint curve no longer
      draws a ghost outline under its own solid, and no pick, marquee or
      `Delete` can reach it. **Done 2026-08-15**
      (`noctilucent.20260815-142152-8dc`). The rule landed as
      `geometry::draw::scene_curves(document)` — the one filtered list the
      draw, pick and marquee walks now share, exactly as `curve_is_drawn` is
      the one predicate they share: the recipe-held set is collected from
      `element.recipe().profile()` once per call, and each walk applies its
      own `curve_is_drawn` on top, so Site-hidden (`TOOL-142`) and
      recipe-held stay independently true. The curve stays in the document
      by design — `regen`'s profile resolves it, `7.2`'s codec round-trips
      it, and `Element::explode` remains the designed way to make it user
      linework again — so `Delete` needs no new guard: the selection can no
      longer name a held curve, which is agreement by construction.
      `curve_bounds` deliberately keeps reading every curve, so Zoom Extents
      still frames the footprint the solid stands on. The row's files column
      was widened to `crate-wasm/src/wasm_api/pointer.rs` at implementation:
      the pick and marquee walks live at the boundary, and all-four-agree
      cannot land from the kernel alone. Tests: the filtered list skips a
      recipe-held curve and keeps the rest, and a hand-selected held curve
      (a state no pick can now produce) still draws nothing and highlights
      nothing. Suite: 2000 tests pass.

- [x] `TOOL-272` — a stale contour (a Site's terrain re-imported out from
      under it, `TOOL-196`'s stamp) no longer draws, picks or marquees as if
      current. **Done 2026-08-15** (`solstice.20260815-144238-f13`). The
      treatment the brief left to the row is recorded as **hide outright** —
      the same shape `TOOL-142` gave a hidden Site's contours: the draw walk
      (`draw_curves`), the pick walk (`App::curve_at`) and the marquee walk
      (`App::marquee_catch`) each apply `Document::curve_is_stale` beside the
      `curve_is_drawn` they already shared, so a contour the user cannot see
      is one no click can mean. Hide-over-dimmed-badge was chosen on the
      brief's own consistency rule — a contour visible *as stale* must not
      silently frame, and a frame-excluded badge over the Site being looked
      at reads as linework that lost its bounds; `validate`'s `StaleContour`
      report (`TOOL-196`) is where the information a plain hide would lose
      lives, and the explicit regenerate command remains the named follower.
      Nothing is swept on read — a re-minting `set_curve_site` restores full
      treatment, asserted. The fourth walk the brief names, the frame half
      (`Document::curve_bounds`), is `document.rs`'s and was under a live
      claim; its one-line filter plus the agreement test is filed as
      `TOOL-274`. Tests: a parented contour drawn before a
      `bump_heightfield_generation` is absent after (and highlights nothing,
      hand-selected — the state no pick can now produce), a free-standing
      curve beside it keeps drawing, and a re-minted contour draws again;
      the re-mint freshness is pinned at the predicate every walk's filter
      reads. Suite: 2012 tests pass, 2 ignored.

- [x] `TOOL-274` — the frame walk joins the agreement: `Document::curve_bounds`
      reads `curve_is_stale` beside the `curve_is_drawn` it already shared,
      so a stale contour — invisible on the draw, pick and marquee walks
      since `TOOL-272` — no longer silently widens Zoom Extents. **Done
      2026-08-15** (`moonbeam.20260815-203227-67a`). `TOOL-272`'s recorded
      leftover: the brief named four walks and that row's files column owned
      three; the fourth is the document's own and was under a live claim at
      the time. One filter line, the treatment the seam already set — one
      predicate, every consumer (`TOOL-142`/`TOOL-196`), no sweep-on-read, no
      new field. The host test is the full assertion `draw.rs`'s
      `a_re_minted_contour_is_fresh_on_every_walks_predicate` pins as the
      walks' agreement contract, moved to the walk this file owns: a parented
      contour translated to where it decides the box frames before
      `bump_heightfield_generation`, is absent after (only the free-standing
      curve frames), and frames again after a re-minting `set_curve_site`.
      Suite: 2100 tests pass, 2 ignored.

- [x] `TOOL-203` — the document's stored section cuts persist to `.aurora`
      under schema v5; a save/reload no longer silently loses every stored
      cut. **Done 2026-08-15** (`borealis.20260815-144200-d26`).
      `SchemaVersion::CURRENT` 4 → 5: a count and that many
      `name | origin | x | y | z` entries, **always written** after the v4
      contour settings and before the stored-frames tail — the
      always-written answer v3's owner count and v4's settings took, for the
      same two-optional-tail reason (`head.rs`'s CURRENT note carries the
      sentence a third time). The block keeps the `Vec`'s semantics the
      model stores — insertion order kept verbatim, a repeated name encoded
      as content (`remove_sections_named` exists because two cuts may share
      a name) — rather than lifting the stored frames' `BTreeMap`
      ascending-name and duplicate-refusal rules, which is exactly the
      divergence `TOOL-211` was filed to pin. The one refusal is the frame
      check every `CPlane` on the wire owes §4.3.3 (`CPlane::from_parts`
      inside the document's own tolerance band, refused as a new
      `Part::Section`); the four vectors go out verbatim, `F1a`'s rule, so
      an oblique cut comes back bit-for-bit. `from_parts` takes the list as
      a tenth parameter (the compile-guard kept) and hands it over as read —
      the value is what is checked, where the stored-frames handover exists
      for the per-entry bump. A file below v5 decodes the list as empty (the
      honest "the format predates a persistable section" arm), and a section
      saved *as* v4 is dropped, matching the datum's honest lossiness. The
      dump's layout walk re-emits the block at v5 and reports the cuts even
      off a refused `DOC `, beside the stored frames. The TOOL-196 note on
      the brief is pinned as `a_fresh_contour_decodes_fresh`: a saved
      document whose parented contour was fresh decodes with
      `curve_is_stale == false` and `validate()` empty. `fixtures/v5.aurora`
      minted beside v1..v4; the v4 writer test retired as v3's was by v4.
      Two rows filed against the same defect were retired with it:
      `TOOL-206` (the persist row, duplicate) and `TOOL-211` (the round-trip
      test), both satisfied by this one's own gate. Suite: 1858 lib tests
      pass, 2 ignored; the full workspace suite and all four `check:core`
      legs green.

- [x] `TOOL-205` — the registry's command names cross to the chrome, so the
      idle prompt's completion dropdown offers every registered command.
      **Done 2026-08-15** (`flicker.20260815-151000-0c8`). One getter
      (`Aurora::commandNames` in `wasm_api/commands.rs`) maps `spec.name()`
      over `session.registry().iter()` — derived from the registry, never a
      list that could forget a name — canonical names only: aliases stay
      typed-only (their job is to be short), and options belong to the
      running command's own prompt, which already ships them. The chrome
      reads it **once on `attach`** into a new `commandNames` state field —
      registrations are startup-only, so there is nothing to mirror and no
      re-pull — and `AppShell` passes it to `<CommandLine>`'s prop, which has
      waited for it since `1.11` shipped the dropdown empty. Section, Offset,
      SiteLocation, Level, Units, Contour, ImportTerrain, CPlane, Drape,
      ContourLabel and the performed set are all completable at the idle
      prompt today. The TOOL-50/53 gate gains its third leg in
      `crate/tests/registry_reachability.rs`: the registered-name scan
      (const-literal `CommandSpec::new` calls plus each tool's own spec,
      floor-asserted by name against all 14 performed commands) paired with a
      check that the export exists *and derives* — a getter that stops
      mapping `spec.name()` over the registry turns the test red (verified by
      mutation), so a future performed command cannot ship dark to
      completion. The D12 extension named in the brief — argument/option
      completion — is left room for by the list crossing as names rather than
      a flat string. `CommandLine.svelte`'s prop comment still says "empty
      today"; the file is not this row's, so the stale sentence is reported,
      not edited. Suite: 2031 tests pass across all four `check:core` legs;
      `svelte-check` clean.

- [x] `TOOL-231` — a heightfield face's boundary-clipped cells shade smooth
      with the interior. **Done 2026-08-15**
      (`nightglow.20260815-150058-d0c`). TOOL-147's `GridMesh` drew the kept
      interior smooth but the cells the loop clips still shaded flat — the
      object no longer draws the flat `MeshData`, so the terrain's edge read
      flat against its smooth interior. The fix is the brief's first option:
      `GridMesh` grows a `boundary` appendix — the clipped cells' cut
      corners appended after the kept samples in the same vertex buffer,
      with their own explicit index run — and a new public producer
      `kernel::tess::heightfield_boundary_mesh` re-runs
      `append_heightfield_face`'s exact clip walk (same ring read, same f32
      triangulation round trip, same per-cell clip and fan) emitting each
      piece fan with the grid's central-difference field at every corner:
      the sample value at a kept-sample corner (whose index names the
      interior's own slot, so the seam between a whole cell and a clipped
      one shares a vertex), the bilinear blend of the cell's four samples'
      smooth normals at a cut corner. The normals helper itself
      (`grid_smooth_normal`) is *duplicated* in `tess.rs` rather than
      imported: `geometry/` reads the kernel but `kernel/` cannot read a
      `geometry/` private, and the one public normal type the kernel
      exports is the *flat* bilinear normal this row exists to replace —
      the four-line duplication is documented at both sites as the drift
      the comments name. `GpuMesh::upload_grid` (crate-wasm, the GPU half
      the brief's pure files cannot touch) appends the boundary vertices
      after the kept samples in one buffer and concatenates the appendix's
      indices after the shared shape's, so an unclipped face keeps the
      shared index buffer exactly and a clipped one pays one per-mesh index
      buffer only. TOOL-129's contract is kept verbatim: cut corners are
      never welded across cells (a shared cut point emits one copy per
      cell), the pick and the exact volume still read the flat `MeshData`,
      and `MeshData`'s flat contract is untouched. Tests: cut-corner
      normals recompute as central differences blended at the corner's
      `(tx, ty)`; no appendix vertex carries the flat bilinear normal; the
      appendix winds anticlockwise for a Forward face and the reversed
      build measures the same clip opposite-signed; a shared cut point
      emits two copies; a kept-sample corner names an interior slot; an
       unclipped face's appendix is empty. Suite: 2025 tests pass,
       2 ignored; all four `check:core` legs green.

- [x] `TOOL-212` — the command alias table is owned once, and a future
      command stealing a taught short form or prefix fails red naming the
      promise it breaks. **Done 2026-08-15**
      (`noctilucent.20260815-153216-bfa`). Until this row every short form a
      user relied on was an *implicit* promise: `l` resolved `Line` by unique
      prefix alone, so the day `List`/`Layer`/`Loft` landed it would break
      with no error, and nothing pinned any of it. The promises are now
      explicit in one reviewed table, `Registry::alias_plan()` in
      `crate/src/command/registry.rs` — the single place the whole set is
      reviewed, rather than scattered across tool files their own rows own.
      `Exact` rows attach real aliases at the one registration seam
      (`command_registry` applies them through a new `Registry::add_alias`):
      the Rhino-standard `l`→Line, `pl`→Polyline, `rec`→Rectangle, `m`→Move,
      `co`→Copy, `o`→Offset, `sa`→SelAll, `h`→Hide, plus the settled
      decisions — **D92** `cp`→Copy with CPlane moved to `cpl`, and **D93**
      `e`→Delete (exact-match-wins keeping the full name and the keyboard
      Delete key untouched). `Prefix` rows attach nothing and pin a relied-on
      unique prefix (`red`→Redo, `sh`→Show, `seln`→SelNone, `uni`→Units,
      `dr`→Drape, `contourl`→ContourLabel, `extr`→ExtrudeCrv). The announced
      break: **`ex` is withdrawn from `ExtrudeCrv` now**, before Extend lands
      and takes the prefix silently — `extr` is the taught form, and a new
      `Registry::reserve` holds `ex` (for Extend) and `x` (for Explode, D25)
      out of resolution so they resolve to nothing and block any future
      claim. `ExtrudeCrv` gains no alias until it has a selection prompt (its
      last-curve behaviour is a foot-gun under a familiar name). The gate is
      a fourth leg in `crate/tests/registry_reachability.rs`: it rebuilds the
      same registry on the host (tool `spec()`s linked from `command::tools`,
      performed specs parsed from the boundary's source, the plan applied)
      and asserts every promised token resolves to its command — so a new
      command or alias that collides with a taught form fails red naming the
      promise, instead of compiling green. The D12 room the brief names is
      the table itself: when Mirror/Rotate/Scale/Array/Trim/Extend land,
      `mi`/`ro`/`sc`/`ar`/`tr`/`ex` become one-line plan rows the gate
      verifies. Suite: 2029 tests pass, 2 ignored; all four `check:core`
      legs green.

- [x] `TOOL-224` — the first-run orientation hint: one dismissible line over
      the viewport naming the three starter shapes and pointing at the
      command line. **Done 2026-08-15** (`parhelion2.20260815-161342-fcb`).
      The starter scene stays load-bearing (D44), so on first launch the
      object list is NOT empty and the ObjectPanel empty-state onboarding
      copy is never seen — this is the orientation that copy would have
      given. The hint (`AuroraState.firstRunHint`, the banner in
      `Viewport.svelte`) names the L-plan mass, the box and the column,
      suggests `Line`, and dismisses on the first command submitted —
      `commandInput` is the door every command comes through, so the toolbar
      and right-click Enter dismiss it too — or on an explicit ✕. Dismissal
      persists in **localStorage** (`aurora.firstRunHintDismissed`), not the
      document store: the hint is about the *app*, not the drawing, so the
      answer follows the user across documents — a per-document answer would
      re-show the hint on the first restore of every drawing ever opened,
      the exact boot the brief says must not show it. Unavailable storage
      reads as "not dismissed", which is the failure direction a first-launch
      hint prefers. The D12 seam the brief names is the one localStorage
      read/one write pair a future what's-new surface reuses. Suite: 2036
      tests pass, 2 ignored; all four `check:core` legs green;
      `svelte-check` clean.

- [x] `TOOL-213` — the terrain import memory guard: a retained-set ceiling
      the typed `Stride=` answer is gated through, **amending D88's
      warn-never-refuse policy for the typed-answer path**. **Done
      2026-08-15** (`sundog.20260815-154352-809`). TOOL-144's estimator
      warned at 64 MiB of *grid* and proceeded — and the typed `Stride=`
      answer then applied whatever parsed, unbounded, against a retained set
      TOOL-176 measured at 5.7 GB (8192² stride 8) and ~16 GB (stride 1)
      past the browser's ~4 GB WASM space. The guard
      (`persist::estimate_retained_import`, `RETAINED_IMPORT_CEILING_BYTES`
      = 3 GiB) prices what an import *keeps* before any mesh exists: grid ×3
      (the grid + ~2 undo records at D88's measured 32 MB/push), the
      stride-1 display set (flat shell + `GridMesh` + f64 `PickMesh`,
      96·V + 36·T) and the `PickBoundsCache` (48 B/tri under TOOL-208's cap,
      zero past it). **The D88 amendment, recorded:** D88 priced an import
      *that fits*; past the ceiling the import cannot succeed — it can only
      be killed by the tab after the bytes are gone — so the whole-grid
      `All` answer now refuses pre-tessellation with the measured numbers
      and the `Stride=` that fits (8192² → `Stride=2`), the prompt states
      the file's cell size and what full resolution costs so the refusal is
      advice seen coming, and `import_terrain_core` backstops the route that
      can never name a stride (full-res `importDem`, corner/`Window=`
       windows) by refusing when no decimation fits. Warn-and-proceed stands
       unchanged under the ceiling. Suite: 2036 tests pass, 2 ignored; all
       four `check:core` legs green.

- [x] `TOOL-214` — the `Wall` command: a polyline-run wall tool with
      `Width=`/`Height=`/`Justify=`, minting one `ElementClass::Wall` per
      segment through `mint_extrusion`. **Done 2026-08-15**
      (`corona.20260815-160042-3be`). Until this row the only route to a
      typed Wall was `Box` with `classify` (D50) guessing from the shape —
      so the element was a heuristic's side effect, and a run of four walls
      was four commands. The new tool (`crate/src/command/tools/wall.rs`)
      runs `Polyline`'s acquisition (corners, `Undo` pick-undo, Enter ends
      the run) with `Left`/`Center`/`Right` as prompt keywords beside the
      picks — resolved by the session's own keyword path (typed words
      prefix-match the prompt's keywords) and recorded into the `Justify=`
      option, so `Justify=Left`, a bare `Left` and the prefix `l` are one
      instruction — plus `Width=` (0.2 m default) and `Height=` (3 m
      default), refused at commit as `ToolError::BadOption` with the option
      and expectation quoted. `Class=` is forced to `Wall` when untyped (a
      stubby segment must never read `Generic`), and the user's own
      `Class=`/`Level=` still outrank through the shared `ElementOptions`
      capture; the level resolves once per run. Every segment mints through
      the one mint: no side door, and the D49 placement frame is the mint's
      own. The geometry is two readings of one wall over a shared frame
      helper (`segment_frame`: rise = the CPlane's +Z, left = rise × dir) —
      an upright plane takes the **plan** reading (ring = axis × width, the
      sweep is the height, the `Box` shape exactly), a tilted one the
      **section** reading (ring = axis × height standing on the picks, the
      sweep is the width through it) — so the wall is always minted in the
      frame the user drew on, never world-XY-only. Butt joints at corners;
      mitring is Phase 7's. One undo record per run, refused options mint
      nothing, a repeated corner is `DrawnCurve`'s own coincident-points
      refusal. Registered in `command_registry`; the Toolbar gains the
      button in the Draw group. `runner.rs`'s no-tool fixture command is
      renamed `Wall` → `Stair` (the real `Wall` now exists). Trim/Extend
      does **not** ride along: filed as its own row (a T-junction cleaner
      is curve work with its own acquisition, not a wall option). Suite:
      2054 tests pass, 2 ignored; all four `check:core` legs green;
      `svelte-check` clean.

- [x] `TOOL-215` — the `Door`/`Window` opening command: click a host wall,
      an along-distance along its axis, then `Width=` and `Height=` (width
      along the wall first, the door-schedule reading order), minting
      `Class=Opening` through `mint_extrusion` with 6.2's hosting path and
      its refusals intact. **Done 2026-08-15** (`fable.20260815-164442-c48`).
      Until this row the only route was `Box Class=Opening` drawn inside a
      wall hoping the witness-point probe found one host. The tool
      (`crate/src/command/tools/opening.rs`) is one `OpeningTool` under two
      thin `Tool` wrappers — `Door` (0.915 × 2.04 m defaults) and `Window`
      (1.2 × 1.2 m) — because the pair differ only in their schedule
      defaults, and two registrations keep the reachability gate's
      one-type-per-command shape. The host pick arrives through
      `Tool::set_pick`, widened from TOOL-262's curves to a `Pick` enum with
      an `Element` half (runner, `App::answer`, and `pointer.rs` all carry
      it; `pointer.rs` resolves the clicked `ObjectId` to its element).
      The along answer projects a clicked point onto the host's axis or
      reads a typed distance (negative from the far end), gated strictly
      inside the axis with the measurements quoted. The host frame is
      recovered from the solid's bounding box, oriented from the min corner
      so an inverted wall reads correctly. **The 6.1 subtract family is the
      binding constraint**: it refuses host edges entering the tool and
      coplanar pairs, so a door's void is recessed 1 mm inside the host
      above the base (dropping it under the floor breaks the wall's four
      vertical edges — measured), leaving an invisible step at the foot; the
      top is gated strictly inside the host's top, both with `BadOption`
      sentences quoting the measurements rather than the kernel's entity
      ids. A door filling the wall floor-to-head is honestly out of the
      family. What this row mints is **openings** — the IFC export already
      emits `IfcOpeningElement` + `IFCRELVOIDSELEMENT`; the `IfcDoor`/
      `IfcWindow` filling via `IfcRelFillsElement` is TOOL-216's, not this
      row's. Suite: 2071 tests pass, 2 ignored; all four `check:core` legs
      green; `svelte-check` clean.

- [x] `TOOL-216` — IfcDoor/IfcWindow filling: `ElementClass::Door`/`Window`
      plus `RelationKind::Fills`, exported as `IFCRELFILLSELEMENT` against the
      hosted opening. **Done 2026-08-15** (`firn.20260815-171651-4e4`). The
      2026-08-14 panel's BIM seat measured the gap: a consultant Revit import
      of a TOOL-215 opening showed the hole but no door object, no schedule
      row — acceptable for massing exchange, not for a door schedule. The two
      new classes are physical, non-void and non-host, with
      `ElementClass::can_fill_opening` the one predicate the relation asks
      through `RelationKind::permits`. `Fills` runs Opening-from → filling-to
      (IFC's own direction), the opening's end bounded `AtMostOne` on
      `tos_per_from` — the mirror of `Voids`, which keeps `Finding::Excess`
      single-reading. `Document::fill`/`unfill`/`filling_of`/`filled_by` and
      `FillsError` mirror the voiding section. The mint seats a
      `Class=Door`/`Window` extrusion into the opening it covers:
      `choose_opening` is a **vertex/bounds read, not `Probe::overlaps`** —
      identical prisms have no strictly-inside witnesses, so the void's
      corners inside the filling's bounds are what names the pair — then the
      filling swaps its block for the void's solid (an authored placeholder,
      D12-named: Phase 7's parametric door replaces it), takes the opening's
      level, and links. **`ModelIssue` gained two variants, not one**: reusing
      `ExcessHost` for `Fills` was tried and is wrong — its Display says
      *voids*, and the mirror-image bound landed the excess filling element in
      its `opening` field — so `ExcessFilling` stands beside `IllegalFill`,
      and the four shared findings (`DanglingHost`/`DanglingOpening`/
      `AsymmetricVoid`/`DuplicateOpening`) carry because the opening is an end
      of both kinds. IFC export gained the `REL_FILLS` tag, the
      `IFCRELFILLSELEMENT` arm, per-class `IFCDOOR`(13)/`IFCWINDOW`(12)
      arities, and the hosted filling element joins the opening's containment
      exemption. Persist: class tags 9/10 and relation tag 1 ride inside the
      v5 layout — **no schema bump** (7.2's reserved-field answer: no existing
      file can carry a filling element), `SchemaVersion::CURRENT` stays 5.
      `opening.rs`'s Door/Window tool still mints only the void; wiring its
      second mint through this row's filling path is the follow-on the model
      now supports. Suite: 2089 tests pass, 2 ignored; all four `check:core`
      legs green.

- [x] `TOOL-280` — Opening tool mints the filling element: a `Door`/`Window`
      run mints the void **and** the door/window filling it, so a drawn door
      exports `IfcDoor`+`IFCRELFILLSELEMENT`, not only the hole. **Done
      2026-08-16** (`ionosphere.20260816-070428-3c0`). The wiring TOOL-216's
      entry names above: after the opening's own mint commits, the tool
      drives the *same* footprint/sweep through `mint_extrusion` a second
      time with the class forced to the kind's keyword
      (`OpeningKind::class_keyword` — `Door` → `ElementClass::Door`,
      `Window` → `ElementClass::Window`), so `fill_opening` seats the filling
      onto the void's solid, puts it on the opening's level and links the
      `Fills` edge — the host is cut exactly once, by the first mint alone,
      and one run stays one undo record. The filling's level is carried from
      the opening's one resolution through a new `ElementOptions::get`
      (mint.rs; the inverse of `set`, so the pair cannot land on two
      storeys). The sizing question the brief left at claim is settled: a
      typed `Class=` governs the *opening's* override alone — the filling's
      class is the kind's, never the user's — and the second mint's
      `NoHost`/`ManyHosts` refusal is logged with `log::warn` while the run
      still reports the opening standing (the hole is real whether or not
      what closes it could be named; `fill_opening`'s own `undo_mint` is the
      mechanism, the tool's catch the reporting). The done-condition pins
      through an ifc.rs test driving the real `Wall`+`Door` *tools* — not a
      hand-built document — showing `IFCDOOR` + `IFCRELFILLSELEMENT` beside
      the opening's `IFCRELVOIDSELEMENT`. Suite: 2148 tests pass, 2 ignored;
      all four `check:core` legs green.

- [x] `TOOL-261` — BigTIFF (43-magic) support in `read_geotiff`, so
      county-scale Lantmäteriet exports past 4 GB read. **Done 2026-08-15**
      (`solstice2.20260815-160326-de7`). The row's premise — that the pinned
      codec refuses the 8-byte-offset variant — did not survive testing: the
      `geotiff-reader` 0.8.x line (0.8.0 already) decodes the BigTIFF
      IFD/offset layout, so `read_geotiff` reads a BigTIFF DEM through the
      same `plan_scan` window+stride path with **no version change** and no
      change to `DemGrid`/`DemQuery`. Added a `geotiff_fixture_bigtiff`
      builder (the classic fixture extended to the 43-magic header and
      8-byte offsets, dereferencing-and-inlining the values the wider slot
      holds — the nodata string is the case) and two tests: a full read
      asserting the same ground as the classic fixture, and the
      window+stride discipline. The `=0.8.0` pin is KEPT — 0.8.1 stays
      inside its 3-day D22 floor and buys nothing the task needs; the
      `crate/Cargo.toml` comment records the re-weigh, and notes the lock
      file's transitive `tiff-reader` 0.8.1 is 0.8.0's own resolved
      backend, not an adoption of the refused bump.       Suite: 2038 tests pass,
      2 ignored.

- [x] `TOOL-217` — Level rename/re-elevation/delete with occupancy
      re-seating, never a bare `set_elevation`. **Done 2026-08-15**
      (`nightfall.20260815-174356-8fe`). The 2026-08-14 usability panel's
      deferral (ObjectPanel.svelte:211-214) answered: identity is `LevelId`,
      names are labels, IFC `GlobalId`s derive from arena identity — so
      **rename warns on a duplicate, never refuses** (`Level=` resolution
      already errors on ambiguity at use time); **re-elevation re-seats** —
      `Document::reseat_level` rewrites each assigned element's placement
      `-e → -e'`, keeping every world pose exactly unchanged (a bare
      `set_elevation` exports elements floating off their storey: IFC-valid,
      semantically wrong); **delete refuses only an occupied level, naming
      the count**. The placement carries the elevation *inverted* (mint.rs
      rule 2: `(0, 0, -e)`), so the re-seat's shift is `-Δe`, composed onto
      the existing frame via a new `Placement::translated` (axes never
      re-derived — a placed instance's frame is shifted, not flattened) over
      a new `pub(crate)` `CPlane::from_frame_axes`. The verbs ship as
      **`Levels`** (plural — `Level` is `1.8`'s performed command and the
      registry refuses duplicates), a tool in `command/tools/level.rs`, not
      a performed command: one-shot, options-driven (`Levels Rename From=
      To=`, `Levels Elevate Level= To=`, `Levels Delete Level=`) because a
      prompt cannot ask for free text — `1.8`'s own `Name=` reason. Level
      names resolve by the same prefix match `Level=` uses; the elevation is
      a display-unit length through the parser's own `Length::metres_in`
      (no second unit table). `Document::level_occupancy` is the delete's
      count. ObjectPanel's deferral comment replaced by the wired verbs.
      Suite: 1940 lib tests pass (7 new tool tests, 3 new document tests);
      all four `check:core` legs green; `svelte-check` 0 errors.

- [x] `TOOL-221` — F8 toggles persistent Ortho, on the binding D61 reserved.
      **Done 2026-08-15** (`pulsar2.20260815-161252-109`). One branch in
      `src/lib/components/AppShell.svelte#function onkeydown` beside Delete,
      wired to the existing `setOrtho`/`isOrtho` round-trip, plus the SnapBar
      Ortho tooltip naming the key so the binding is discoverable where a
      user looks for it. Rhino's own semantics: F8 TOGGLES — off when on —
      mid-command included, because Ortho redefines the *next* pick and a
      running point prompt is exactly who consumes that; unlike Delete it
      deliberately has no idle guard. It routes through `setOrtho`, not
      `commandInput`: a modeless toggle never flashes a command on the line,
      and the SnapBar's core read-back means the key and the bar cannot
      disagree. A focused text field still surrenders the key
      (`isTextField` above the branch). **The Shift-hold rejection is
      recorded here so the next evaluation does not re-propose it:** D61
      (above, line ~290) settled Shift as the pan-and-extend modifier —
      pan ships in `src/lib/components/Viewport.svelte#function modeFor`,
      and `2.12` books Shift+click for add-to-selection — and the press-once
      pointer contract (`src/lib/components/Viewport.svelte`: pointer mode
      is decided once, on the press, never re-decided mid-gesture) cannot
      host a held-temporary Ortho regardless. Two seats of the 2026-08-14
      usability panel rejected it independently before this row was scoped.
      `acquire.rs`'s snap-outranks-Ortho precedence is untouched. D12 room:
      the future keymap row D61 names is the extension; F8 is its first
      occupant in spirit, hardcoded the way Ctrl+Z/Ctrl+S already are.
      Suite: 2036 tests pass, 2 ignored; all four `check:core` legs green;
      `svelte-check` 0 errors.

- [x] `TOOL-226` — the grid-indexed heightfield pick: a DDA cell walk over
      the kept-sample grid with a bilinear patch test per crossed cell, in
      place of the retained triangle soup. **Done 2026-08-15**
      (`zephyr.20260815-160225-ae1`). At terrain scale the soup was the
      heap: the f64 `PickMesh` copy (~8.1 GB at 8192² stride 1) and its
      48 B/triangle `PickBoundsCache` (~6.4 GB) are **never built for a
      heightfield now** — `GpuMesh::pick` is `None` for one, and its pick
      geometry is a `GridPick` (the `Heightfield` itself, Arc-shared with
      the topology, plus the upload's stride and winding) recorded in the
      store beside the mesh. The walk
      (`crate/src/pick.rs#pub fn ray_heightfield_grid`) resolves the ray's
      plan position and walks crossed cells in model space — Amanatides–
      Woo over the kept walk, `ray_triangle` on each crossed cell's two
      triangles, built from the same four corners in `from_grid`'s own
      order — so its answer is **bit-identical to the soup walk**, triangle
      index included (asserted over a pinned grid at strides 1/2/3/8/64 ×
      both windings, seam and corner cases included: the tie rule is the
      flat walk's "first in source order", restated as "smallest flat
      index" so the DDA's ray-order testing resolves the same ties). Cost
      is O(cells crossed): a perpendicular ray tests its one cell (two
      narrow phases, pinned by `triangle_tests_taken`) whatever the grid's
      size. `Scene::raycast` gained the model-space fast path beside
      `TOOL-124`'s flat walk; the boundary (`object_at`, `zoom_anchor`)
      feeds it each heightfield object's `GridPick` + model placement, and
      the two ranks merge on `t` (a translation-invariant quantity).
      TOOL-185's contract is honoured: the walk tests the same strided
      patches the display draws, and model-space acquisition still refines
      through `search_nearest_parameter`. The TOOL-213 guard's stride-1
      price line now *overstates* the retained set by the soup it includes
      (fail-closed, the safe direction; a re-price is follow-up). Files
      beyond the row's original three were load-bearing and are recorded
      here: `geometry/objects.rs` (the grid-pick arena), `geometry/draw.rs`
      (the upload hands `GridPick`, no soup), `wasm_api/pointer.rs` +
      `wasm_api/view.rs` (the boundary pairing). Suite: 2039 tests pass, 2
      ignored; all four `check:core` legs green.

- [x] `TOOL-276` — the terrain import retained-set estimate re-priced for
      `TOOL-226`: the guard no longer charges a `PickMesh` soup or a
      `PickBoundsCache` a heightfield never builds. **Done 2026-08-15**
      (`crepuscule.20260815-164548-481`). `retained_import_bytes` now prices
      what an import actually retains: grid ×3 (grid + ~2 undo records,
      unchanged), the stride-1 display set at **72·V + 24·T** — the flat
      shell `MeshData` (36·V + 12·T) plus the `GridMesh`'s kept-sample
      vertices (36·V) and one shared `GridShape` index buffer (12·T),
      counted once — and **no pick term at all**: the `GridPick` walk
      retains the `Arc`-shared grid itself, already counted in the grid
      term, so the f64 soup (24·V + 12·T) and the 48 B/triangle cache are
      exactly zero, not re-created "for estimation". The ceiling
      (`RETAINED_IMPORT_CEILING_BYTES`, 3 GiB) and D88's warn-never-refuse
      stance below it are unchanged — a price correction, not a policy
      change; the ceiling constant's doc comment now records the re-price
      beside TOOL-176's measured trap. The guard's behaviour change,
      pinned in its tests: whole-grid imports to 4729² (2.9987 GiB) are
      admitted where the soup price refused from 4730² up (3.998 GiB at
      4700²'s neighbour), and past 8194² the typed `Stride=` advice is
      stride 2 where the soup price demanded stride 3 — the 8192²
      Stockholm refusal still stands (9.0 GiB), with stride 2 the advice
      at 2.25 GiB kept. Tests: the term-by-term pin re-derived (72·V +
      24·T, no pick term), a no-pick-structure-at-any-size assertion past
      TOOL-208's old cap, the calibration pair re-anchored, and a
      two-boundary re-price test reproducing the old arithmetic inline.
      Suite: 1899 lib tests pass, 2 ignored; all four `check:core` legs
      green.

- [x] `TOOL-317` — `PlatformBudget`: the 4 GiB assumption owned once, in
      the pure kernel. **Done 2026-08-16** (`moonlit.20260816-184719-3a0`).
      The address-space premise behind the terrain budget was scattered
      across four independent constants, each carrying a prose citation of
      the same tab wall — `RETAINED_IMPORT_CEILING_BYTES` ("one tab-wall
      (~4 GB) minus the document"), `SIZE_WARNING_THRESHOLD_BYTES`,
      `TessCache::DISPLAY_BYTE_BUDGET` and `History::DEFAULT_CAPACITY` — so
      any one edited alone drifted from the others, and the wasm refusal
      sentence cites numbers *derived* from them (a dishonest refusal is
      worse than none, the architect seat). New
      `crate/src/kernel/budget.rs` holds `PlatformBudget`, a fieldless
      pure-kernel type whose sole inhabitant is `wasm32_default()` and
      whose derived reads — `retained_import_ceiling_bytes`,
      `size_warning_threshold_bytes`, `tess_display_byte_budget`,
      `undo_ring_capacity` — are what the four associated constants now
      read (a `const fn` chain: `TessCache::new`/`History::new` are const
      constructors, so the constants stay the value surface and the type
      stays the derivation). The undo-ring policy read
      `undo_ring_heightfield_bytes(&History)` **consumes**
      `History::heightfield_bytes()` — TOOL-242's measured distinct-grids
      model stays the single source; the budget never re-prices the ring.
      Zero behaviour change, pinned by the type's own tests: each derived
      read asserted equal to the constant it replaced, and the ring read
      asserted identical to the measure over a real terrain `History`.
      Constants only — no runtime detection, no `cfg`, no
      `from_address_space` yet: that constructor is the recorded extension
      TOOL-315's dual-build column lands, and when it does the diff touches
      this file's constructor set only. Suite: 2003 lib tests pass, 2
      ignored; all four `check:core` legs green. `done` needed one
      pre-existing anchor repair: `PLAN.d/TOOL-359.md`'s bare-basename
      citation of draw.rs's `outline` resolved nowhere (a path-form repair
      under TOOL-306 had shortened it past the checker) — re-pointed at
      `crate/src/geometry/draw.rs#fn outline`.

- [x] `TOOL-318` — the summed multi-Site retained budget enforced at
      terrain import: the warn-only seam becomes refusal-with-advice past
      the ceiling. **Done 2026-08-16** (`thunder.20260816-122346-178`).
      TOOL-149 (multi-tile) landed the day before with a guard that was
      honest per tile and silent on the sum: N sub-ceiling tiles could
      accumulate past `RETAINED_IMPORT_CEILING_BYTES` with no refusal
      anywhere. The kernel gains `RetainedVerdict`
      (`crate/src/persist/import/dem.rs#pub enum RetainedVerdict`) and
      `DemGrid::retained_verdict(&shapes)`, which sums the import's kept
      shapes through the existing `estimate_windows_bytes` and judges the
      sum against the ceiling: `Within`, `ExceedsWithStride` (the least
      uniform decimation, honest for the single window where it IS
      `estimate_retained_import`'s own answer), and `ExceedsNoFit`. The
      type deliberately emits no whole-import stride for a multi-window
      list — the axis-summed shape a stride walk would decimate is not the
      import's own when tiles abut — so tiles past the ceiling take the
      no-fit arm and its alternative-shapes advice, which is always true.
      `import_terrain_core`'s old backstop (which refused only when NO
      stride admitted the import, and whose sentence still charged a
      "pick meshes, bounds cache" term TOOL-226 deleted) is replaced by a
      three-arm match on the verdict that refuses before the heightfields
      exist: under the ceiling the D88 warn-and-proceed policy stands;
      past it with a stride to name the refusal is the `Stride=` advice
      seen coming; past it with none the refusal names the sum, the
      ceiling, and the shapes the import CAN take (a window, fewer tiles).
      The per-tile `Stride=` guard (TOOL-213) stays the first line,
      untouched; this is the sum across tiles/Sites it is silent on. The
      D88 distinction is preserved: the 64 MiB size-WARNING stays
      warn-only — this row changes the ceiling path, not the warning path.
      Tests pin the three arms at their boundary values and the
      per-tile-guard gap (three 2720² tiles each pass per-tile, sum to
      ~8.7 GiB, refused). Suite: 1990 lib tests pass, 2 ignored; all four
      `check:core` legs green. `done` needed a board-wide unblock: the
      citations leg was red on 42 pre-existing D24 frozen findings across
      11 other tasks' `PLAN.d` briefs (TOOL-299's exact premise, then
      available) — converted to working anchors in a separate commit under
      this session before this row's gate could run.

 - [x] `TOOL-228` — the IFC consumer smoke fixture, gated: the committed
      document (two levels, a holed slab, a wall with a property set, a
      hosted opening filled by a door, two spaces, a level-less proxy, and
      a georeference) exports to `.ifc` and the test pins its whole
      instance census, so a consultant-viewer-accepts-it is a gate rather
      than anecdote. **Done 2026-08-16**
      (`electrojet.20260816-060925-d56`). The `everything_snapshot()`
      fixture behind the two structural sweeps IS the committed document
      the brief names — its header now says so, and any change to it
      re-pins the census in the same commit. The new test
      (`the_consumer_smoke_fixture_exports_its_pinned_census`) asserts
      the per-entity instance counts the arity sweep alone cannot: the
      sweeps prove every instance is schema-legal and every reference
      resolves, but nothing caught a regression that silently drops a
      storey, the property set, the map conversion or a layer assignment
      — each now moves a pinned count, derived from the fixture's
      construction and commented family by family (aggregation groups,
      per-storey containment, placement-per-element, one shape per
      body, one style per distinct colour, one layer per level). A
      positive `IFCINDEXEDPOLYGONALFACEWITHVOIDS` assertion guards the
      holed-slab family the fixture exists to exercise, since the census
      takes that count as read. The named consumer the brief owed —
      the no-IFC2x3-until-named precedent's "first run" (the module
      header of `crate/src/persist/export/ifc.rs`) — is recorded as
      **D95**: BIMvision, user-chosen 2026-08-16; the
      visual open-and-read half of acceptance is user-side verification,
      not a CI gate (D22 admits no viewer dependency). Suite: 1959 lib
      tests pass, 2 ignored; all four `check:core` legs green.

- [x] `TOOL-268` — the IFC `IfcElementQuantity` export arm: every
      solid-backed physical element now exports its class's
      `Qto_<Class>BaseQuantities` set — `NetVolume` and `NetFootprintArea`
      for every armed class, the `GrossSideArea`/`NetSideArea` pair
      additionally for a wall — populated from
      `crate::model::element_quantities` (TOOL-156's engine), never
      re-derived in `ifc.rs`, so the exported file and the schedule panel
      read the same measured-on-read numbers by construction. **Done
      2026-08-16** (`solstice.20260816-064049-dd5`). The mapping is a
      `match` in `qto_set_name` next to the exporter's other small
      writers; `Space` and `Site` have no IFC base set and export none
      rather than a wrong one. GUID stability across pset edits is
      deliberate: the quantity set shares the psets' ordinal counter
      under its own derivation tags (`QUANTITY_SET`/`REL_DEFINES_QTO`),
      so an edited pset list renumbers no quantity-set GlobalId and the
      two families cannot collide (pinned head-to-head in
      `a_quantity_set_globalid_cannot_collide_with_a_psets`). The
      consumer smoke census (TOOL-228's fixture) gained the four
      quantity sets and their ten quantities across the slab, wall,
      opening and door; the arity table took `IFCELEMENTQUANTITY`(6),
      `IFCQUANTITYAREA`(5), `IFCQUANTITYVOLUME`(5) from IFC4 Add2 TC1.
      The brief's pinned case —
      `a_cut_wall_exports_the_engines_net_and_gross_side_areas` — cuts
      a 1×0.3×2 door void out of a 6×0.3×3 wall and asserts the
      exported `NetSideArea` IS `element_quantities`' own 18.7 m², on
      the wall's entity, in `Qto_WallBaseQuantities`. Suite: 1963 lib
      tests pass, 2 ignored; all four `check:core` legs green.

 - [x] `TOOL-282` — the alias gate's `tool_specs()` is **derived, not
      copied**: the hand-maintained vec of `X::spec()` calls (the one that
      sat five tools stale behind the boundary until `di`→`Distance`
      failed red on their absence, TOOL-281) is gone. **Done 2026-08-16**
      (`parhelion.20260816-065152-e87`). `tool_specs()` now builds each
      spec from the two scans the file already owns — `registered_tools`
      over the `wasm_api` text, looked up in `implemented_tools`, with the
      `CommandSpec::new("...")` literal read out of that tool's own
      `impl Tool for X` block (anchored there because `transform.rs` /
      `opening.rs` implement two tools each; a file-wide search handed
      every tool the first literal and failed on a self-inflicted
      duplicate). Aliases ride the literal's own `.alias("..")` run;
      options stay dropped (they are not tokens — `CommandSpec::tokens` is
      name + aliases — so nothing that resolves can tell the difference,
      same as the vec). Drift fails **red and named**, never silent: a
      boundary registration with no readable literal panics naming the
      tool and its file, and a count cross-check against
      `implemented_tools` catches the scans disagreeing about which tools
      exist. Both directions proven red by mutation (a `register::<Distance>`
      removed from the boundary; a spec literal made unreadable). A new
      tool's row now edits **nothing** in the test file — that is the
      point, and the extension TOOL-218's read-only query family lands
      under. Registration *order* is resolution state (`Registry::resolve`
      breaks prefix ties by it), so `built_registry` pins the boundary's
      leading order via `BOUNDARY_ORDER` rather than let the sorted scan
      absorb a reorder. Suite: 2125 tests pass, 2 ignored; all four
      `check:core` legs green.

 - [x] `TOOL-283` — parametric `Box` `Name=` adoption plus the IFC layer
      policy plumbed to every surface. **Done 2026-08-16**
      (`skyglow.20260816-070459-bff`). (a) A typed `Name= Parametric=Yes`
      no longer mints a nameless box: `commit_parametric` adopts the
      twin's name beside its placement and solid (the recipe stays
      geometry — the name is document data, written once, on the derived
      element), pinned by a test that finds `W1` after the twin's removal
      AND after a `replace_recipe` rebuild. (b) The chrome's IFC constant
      is gone the way TOOL-210 removed DXF's: an `IfcOptions` dialog
      (one radio group — per level / per class) reusing the dialog
      choreography, `writeIfc` the twin of `writeDxf`, and `ifcDialog`
      beside `dxfDialog`; `FileMenu.svelte` joined the row's files because
      the dialog's content lives there (TOOL-210's seam, done and
      lint-ordered). (c) `--layers <per-level|per-class>` on
      `aurora-service convert` (via `convert_with` + `ConvertOptions`,
      defaults byte-identical to before) and on the `check` example; an
      unknown policy refuses with the roster. (d) TOOL-228's consumer
      smoke fixture now asserts the IFC layer NAMES (`Ground`, `First`
      per level; the four body classes per class) and their subset-parity
      with the DXF plan's group-8 layers under both policies — the count
      was pinned, the names were not. (e) The registry-wide
      `ElementOptions::declare` sweep is **TOOL-285**: mint.rs's
      five-spec hand list stays because the exhaustive tool list lives in
      the wasm-gated `command_registry` no host test can enumerate — the
      sweep belongs beside TOOL-50's source-text half of
      `registry_reachability.rs`, a file this row does not own. Suite:
      2145 tests pass, 2 ignored; all four `check:core` legs green;
      `svelte-check` clean.

 - [x] `TOOL-285` — registry-wide `ElementOptions::declare` sweep. **Done
      2026-08-16** (`pulsar.20260816-072010-937`). `mint.rs`'s
      `every_minting_command_declares_all_three_options` hand-listed five
      `spec()`s — the list TOOL-227 already had to update by hand once —
      and is deleted; the property now lives in a `TOOL-285` section of
      `registry_reachability.rs` beside `TOOL-50`'s half, in the file's
      established shape: `declare_consumer_files` discovers every
      `ElementOptions::declare(` call site under `command/tools/` by
      source scan (comments and `test_region_lines`'s measured
      `#[cfg(test)]` exclusion reused, not re-invented), requires each to
      sit in a file whose spec literals `spec_in_impl` (TOOL-282) already
      proves readable, and pins the four known consumers
      (`boxes/extrude_crv/opening/wall`) as a subset floor so a scanner
      that stops matching fails red, not vacuous. `declare` puts the
      shared three on a spec once, so a discovered call site *is* the
      declaration — no option list is parsed anywhere, and a sixth
      consumer lands with no edit to the gate. The `done` citations leg
      caught the brief's own anchor naming the deleted mint.rs test; the
      citation now names the test's new home. Suite: 1987 lib tests
      pass, 2 ignored; all four `check:core` legs green.

 - [x] `TOOL-277` — the `Trim`/`Extend` pair for drawn curves: click a
      curve near the end to keep, click the boundary — or Enter for the
      implied nearest-crossing one. **Done 2026-08-16**
      (`daybreak.20260816-061020-c4c`). The pair PLAN.md's Phase 6
      preamble deferred "until wall tooling first wants them" and
      TOOL-214 named: a new wall's axis ending on an old one's axis is
      the T-junction the eval panel called P1, and this is the cleaner.
      Two thin `Tool` wrappers over one engine in
      `command/tools/trim.rs`: the cut is measured in the session's
      CPlane **at the curve's own level** (a wall axis at z = 3 m keeps
      it; a ramp is `NonPlanarCurve` with the corner named), computed
      over `0.2b`'s `segments_cross` three-valued discipline — a touch
      or collinear overlap is `BoundaryUnclear` with the snap remedy
      named, never a guessed cut — and written back **in place** through
      the model's own constructors, so the subject keeps its
      `DrawnCurveId` (4.11's rule: an edit changes where the curve is,
      not which curve it is) and the cutter is never touched (a split
      half would lose its Site parenthood — model work a future `Split`
      owns). Trimming a ring opens it at the cut; extending one is
      `RingHasNoEnd`. `tr` and `ex` are **exact aliases on the specs**:
      TOOL-212's `ex` reservation lifted by its own plan, and a *prefix*
      read would be ambiguous with `ExtrudeCrv` — the exact collision
      the reservation was filed against — with the gate's arm updated to
      pin `ex`→`Extend` and `tr`→`Trim`. Registered in
      `command_registry`; the Toolbar gains a **Modify** group
      (`needsSelection: false` — the subject is clicked, never gated on
      the selection). The pointer arm that feeds the click path lives in
      `pointer.rs`, which the row does not own: filed as **TOOL-284**,
      without which a clicked trim reads as a typed point and refuses
      `NoCurvePicked` (the typed path works today; the click path lands
      with that row). Suite: 1975 lib tests pass, 2 ignored; all four
      `check:core` legs green; `svelte-check` clean.

- [x] `TOOL-307` — the sagitta bound tested universally, not at one
      number. **Done 2026-08-16** (`cirrus.20260816-190745-92f`). The C²
      chord bound (`ChordBudget::segments_for`, tess.rs) was pinned only
      at constant-curvature carriers — the closed form again, not the
      bound, so a factor-of-8 slip in the formula was catchable for no
      carrier but an arc. Two dense deviation scans now quantify it:
      (1) `no_refined_arc_chord_falls_further_than_the_budget` — five
      arc family members (radius 0.05–12 m, sweep 0.1–TAU) cut by
      `segment_count`, every chord scanned at 65 points against the true
      circle; (2) `the_bound_holds_at_every_curvature_of_a_varying_family`
      — a curvature-bump sextic test carrier (`y'' = 6a·16·x²(1−x)²`,
      `max|r''| = 6a` at `t = 1/2` only, zero at the ends; five
      amplitudes spanning 0.3–150) whose parameter-matched deviation is
      asserted ≤ budget on every chord AND > 0.5× budget at the family
      worst — the two-sided pin that catches an 8→2 slip (~4× miss at
      every member) instead of waving it through under a margin. A
      single-arch Bézier was measured and rejected as apparatus (worst
      chord pays 0.048 of the budget — the slip survives it). The
      `CURVATURE_PROBES = 9` sampling gap is now a **written
      precondition** on both `segments_for` ("max_der2 is the true
      maximum over the whole span") and `segment_count` ("the probe grid
      must see the carrier's true max|r''|"), each naming the module
      header's obligation on the next `Curve` variant as still standing —
      the new tests pin carriers that satisfy the precondition and retire
      nothing. Suite: 2004 lib tests pass, 2 ignored; all four
      `check:core` legs green.

 - [x] `TOOL-309` — the strided heightfield's vertex-is-a-measured-sample
      invariant, asserted beside the triangle-count pin. **Done 2026-08-17**
      (`lumen.20260817-061050-25e`). The count pin
      (`a_strided_mesh_has_the_walks_vertex_and_triangle_counts`) asserts
      the *shape* of a strided mesh; a stride bug that interpolates
      vertices passes it — the available invariant is content: every
      displayed vertex is a measured sample. The new test
      (`a_strided_meshs_vertices_are_all_measured_samples`, beside the
      count pin in `crate/src/kernel/tess.rs`) builds a fully-covered
      65×65 analytic terrain (a gentle sin surface, no two samples sharing
      a z, so an interpolated vertex cannot pass for a measured one by
      coincidence) and asserts for k = 1, 8, 64 — the exact path, a working
      LOD, and a silhouette's stride, the last with interior cells to drop
      at that grid size — that every emitted vertex snaps onto a grid
      sample's `(x, y)` (the snap itself guarded, so an off-sample vertex
      fails with its own message rather than silently rounding), is a
      column and row the walk KEEPS, and carries that sample's z to the
      f32 band the upload narrows to. A one-face shell keeps the fixture
      free of clip corners — the one vertex class the invariant excepts
      (a boundary clip corner is on the strided bilinear patch by
      construction, and TOOL-129's clip tests own it) — and of backdrop
      vertices, so the whole mesh is the assertion's subject. The count
      pin stays: it guards the index arithmetic, the new assertion guards
      the content. Suite: 2026 lib tests pass, 2 ignored; all four
      `check:core` legs green.

- [x] `TOOL-370` — the `Rotate` command: the transform family's third verb,
      typed at last. **Done 2026-08-17** (`skypilot.20260817-061003-8e3`).
      The gumball could rotate all along; the command line could not — a
      Rhino/AutoCAD user typing `ro` got Unknown. `RotateTool` in
      `command/tools/transform.rs` is a sibling of `Displace`, not a third
      `Verb`: it collects a centre, then the angle as typed **degrees**
      (`45` at the `Expect::Number` prompt — a bare `<45` polar at a point
      prompt arrives pre-resolved as a *point*, the half-answer the module
      docs name) or as **two picks** (base→reference swung to base→second,
      measured by `atan2` of the out-of-plane cross against the in-plane
      dot). The axis is the active CPlane's normal via `Tool::set_context`,
      world Z by default — Rhino's `Rotate` in the plan viewport, and the
      axis the gumball's rotate handles already use. The commit is the
      gumball's own path: `transform_solid` with a translation sandwich
      about the centre, behind the family's cloned-snapshot rollback, one
      undo record; curves rotate in place and keep their handles (`4.11`'s
      rule). A repeated pick (reference = centre) refuses `NoAngleThrough`
      rather than measuring `atan2(0, 0)`. Registered beside Move/Copy; one
      button in the Toolbar Transform group. No alias (`Ro` resolves by
      unique prefix, D12). `Scale`/`Mirror`/`Array` land as siblings through
      the same commit path. Suite: 2037 lib tests pass, 2 ignored; all four
      `check:core` legs green; `svelte-check` clean.
 - [x] `TOOL-310` — terrain's survey-boundary crossing check routed
      through `geom::intersect::edges_cross`. **Done 2026-08-17**
      (`twilight.20260817-061141-cec`). The private two-valued straddle
      at terrain.rs's old line 505 — `s1*s2 < 0 && s3*s4 < 0`, no `join`
      band, no `Indeterminate` arm — resolved a near-touching boundary on
      float sign noise in a *producer* emitting `SelfIntersectingRing`,
      the exact failure `intersect.rs`'s three-valued discipline exists
      to stop one module over. `Plan::new`'s pair loop now builds
      `FlatEdge::Segment` pairs and asks `edges_cross`; the traversal
      wrapper `edges_cross_strict` takes only `Crossing::Crosses`, so a
      near-touch inside the band is `Indeterminate` and answers false —
      fail-closed, `validate.rs`'s stated convention, in the producer
      that used to coin-flip it. New pins: a T-junction segment ending
      0.1–0.9×`join` short is `Indeterminate` at every gap and never a
      strict crossing; a ring self-touching inside the band through the
      op is decided the same way every time (the op emits no
      Indeterminate variant — only the decision became deterministic).
      `intersect.rs`'s header now names terrain as the second caller the
      "why one home" section once warned stood unmentioned. `done`
      needed the TOOL-306-precedent anchor repair: `PLAN.d/TOOL-304.md`'s
      two citations of the deleted `fn segments_cross` re-pointed at
      `edges_cross_strict` with the rerouting noted as history. Suite:
      2027 lib tests pass, 2 ignored; all four `check:core` legs green.

- [x] `TOOL-321` — the heightfield-face known-gap test: a cross-fold
      `shell_contains_point` probe is answered against the *seeded* cell's
      local foot, never refused, pinned so a future global-nearest
      `distance_to_point` flips it loudly. **Done 2026-08-17**
      (`lumen.20260817-061255-94a`). TOOL-312's measured counterexample is
      rebuilt as a two-face shell (a flat heightfield cell beside a 10:1
      ramp cell, the fold a real topological edge) and the pin is on the
      walk's own per-face inputs: the flat face answers its own
      perpendicular foot (8 joins, `Some`, decided), the ramp — seeded out
      of its grid by the same lateral position — refuses *laterally*
      (`None`, `carrier.rs`'s out-of-grid contract, not the band's), and
      the ramp's true surface is exhibited 0.8 joins from the probe, inside
      the band both answers escaped. The fixture lesson for the next
      heightfield pin: a single face over a fold fails edge-on-face for its
      own boundary chords — the fold must be a topological edge, and the
      shell need only be the faces the probe's band can reach. The pin
      flips the day `carrier.rs`'s reserved global-nearest variant lands,
      which is its purpose. Suite: 2026 lib tests pass, 2 ignored; all four
      `check:core` legs green.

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

#### 0.3a — `PersistentName` gains a resolver (done 2026-08-07)

**Shipped as `crate/src/kernel/topo/name_index.rs#pub struct NameIndex`, with two
readings the brief left open settled by the implementation: the return type is a
typed `EntityRef` rather than a bare `EntityId`, and an aliased name resolves to
*neither* entity rather than to one of them.** See the `0.3a` session-log entry
for both arguments. Everything below stands as written.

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

#### 0.6b — `Element` gains `Provenance` (done 2026-08-07)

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

#### 0.6c — `Element` gains a placement (done 2026-08-07)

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

#### 0.6d — `Document` gains a general relation store (done 2026-08-07)

**Shipped as `crate/src/model/document.rs#struct Relations`, and the storage moved
rather than being generalised in place: `Element` no longer holds `host` or
`openings` at all.** See the `0.6d` session-log entry for that argument and for
the one property the row's tests did not originally reach. Everything below stands
as written.

**Evidence.** `crate/src/model/document.rs#pub fn void` /
`crate/src/model/document.rs#pub fn unvoid` /
`crate/src/model/document.rs#pub fn openings_of` implement exactly one relation,
stored as two dedicated `Element` fields and maintained through a
`pub(super) fn set_host_unchecked` on `crate/src/model/element.rs` — deleted by
this row along with both fields — because *"an edge cannot be maintained from one
end"*. The discipline is right and the storage is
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

**It also owns `crate/src/model/mod.rs`, added by `0.6b` on 2026-08-07, and the
obligation is one line of `pub use`.** `crate/src/model/mod.rs#pub use element`
re-exported two of `element.rs`'s public types and, since `0.6b`, not all of them.
**Both predecessors have now landed, so the list is no longer a prediction:**
`Provenance` and `GeometryError` (`0.6b`) and
`crate/src/model/element.rs#pub struct Placement` (`0.6c`) are reachable only as
`crate::model::element::Placement` and friends — three of `element.rs`'s five
public types. Neither row could fix it — `element.rs` is the whole of their
ownership — and the file belongs to no live row otherwise, so it went to the **last**
of the three, where every new type already exists and one edit catches all of them.
Nothing is blocked by the omission; the cost is that a Phase 3 tool author writing
`use crate::model::{Element, Provenance}` gets an error for half of a vocabulary
that looks uniform. Re-export what `0.6b` and `0.6c` actually added — read
`element.rs` rather than this paragraph, which was wrong about the count once
already.

**This is the only ownership `0.6d` gained**, and `mod.rs` is not an invitation to
touch module registration: `crate/src/lib.rs` remains `SETUP-1`'s and is untouched
by this row.

#### 0.6e — cardinality is a per-kind declaration, not a rule only the mutator knows (done 2026-08-08)

**Shipped as `RelationKind::cardinality` returning a `Cardinality` of two
`Limit`s, exactly as decided below.** The measurement in the next paragraph was
re-run before the change and reproduced verbatim. See the `0.6e` session-log entry
for what the implementation decided on top of this section — in particular why one
`Finding::Excess` covers both ends, and the precondition test that keeps that safe
for the kind which bounds both.

**Evidence, measured on 2026-08-07 with a throwaway test in `document.rs` and not
inferred.** Give one opening two hosts by pushing both halves of a second edge —
`forward[(Voids, slab)] += opening` and `backward[(Voids, opening)] += slab` — and
the document reports:

| | |
| --- | --- |
| `relations().count()` | **2**, both edges well-formed in both directions |
| `validate()` | **`[]`** — zero issues |
| `host_of(opening)` | `Some(wall)`, the first source, the second silently dropped |
| `void(slab, opening)` | still `Err(VoidError::AlreadyVoids)` |

So the mutator refuses a state the validator calls clean. That is a *regression in
checkability* introduced by `0.6d` and it should be recorded as one:
`Element::host` was an `Option<ElementId>`, so "an opening voids at most one host"
could not be **represented**, let alone violated. `crate/src/model/document.rs#type RelationHalf`
is a `Vec` per endpoint — it has to be, because `openings_of` returns a slice and a
duplicate must be representable for `DuplicateOpening` to be reportable — so the
rule survives only as the `AlreadyVoids` branch inside
`crate/src/model/document.rs#pub fn void`.

This is precisely the drift `0.6d` moved the *class* rule into
`RelationKind::permits` to prevent, applied to the one rule it left behind: the
row's own
`crate/src/model/document.rs#fn void_accepts_exactly_the_class_pairs_the_kind_permits`
proves the mutator and the validator agree about classes, and nothing proves it
about counts.

**Done looks like:** `RelationKind` declares, per kind, how many counterparts each
end may have — `Voids` is many `to`s per `from` and **one** `from` per `to`;
`void` reads that declaration instead of spelling `AlreadyVoids` inline, so its
error is unchanged and its cause is data; `validate` reports an endpoint that
exceeds it as a **new** `ModelIssue` variant, named through the existing
`RelationKind::issue` table so the new `Finding` is forced into every kind's arm;
and `host_of` keeps its `Option` return, which is then honest rather than
lossy. Every existing test still passes untouched — this row adds a report, it
does not change what `void` accepts.

**It must not** add the four future relation kinds, add a cycle check, or change
the storage: `0.6d` ruled all three out and its reasoning is unaffected. It must
not make cardinality a property of `Relations` — the store stays many-to-many in
both directions, because `IfcRelConnectsPathElements` is many-to-many by nature
and a store that could not express it would be the rewrite `0.6d` avoided. It must
not touch `element.rs` or `mod.rs`; `document.rs` is the whole footprint, and
`2.3` owns `element.rs`.

**D12 — the extension is `IfcRelDefinesByType`.** Type assignment is many
instances to **one** type, so it needs exactly this declaration pointing the other
way, and `IfcRelConnectsPathElements` needs it saying "unbounded at both ends".
Naming the cardinality per kind is therefore not future-proofing for its own sake:
it is the field the second kind cannot be added without, and adding it as data on
an existing enum is additive where a second hardcoded branch in `void` would not
be.

### The F-track — files: save/load and exchange formats (filed 2026-08-08, user-directed)

Nine rows — `F0`, `F0a`, `F1`–`F7` — filed at the user's direction from
`PERSISTENCE.md`, the persistence track's reference, which holds the full
design and the user's resolved decisions **P1–P10** (its §11). The sections
below are claim-time briefs; where a brief and `PERSISTENCE.md` disagree,
`PERSISTENCE.md` wins and the disagreement is a defect to report.

Three more were filed on 2026-08-11 from the user-ordered innovation
evaluation, each collecting a dividend the track had already paid for and left
unread — briefs in `PLAN.d/`, not here:

- **`F8a`** — `aurora-check`, one example binary beside `crate/examples/dump.rs`
  that loads a document, runs `Document::validate` and `validate_solid` over
  it, exports any format and exits with the finding count. One new file, no
  dependency, and the seed of `PERSISTENCE.md`'s **P10** service.
  **Done 2026-08-12** as `crate/examples/check.rs` — with the count *printed*
  rather than used as the exit status (eight bits wrap at 256, and 1/2 already
  mean "unreadable"/"wrong arguments"), which is what its brief asked for over
  the row title. See `PLAN.d/F8a.md`.
- **`F7b`** — site coordinates at the seat. `MapConversion` has been complete
  and bidirectional since D8 and `Document::set_georef` still has **no
  non-test caller**; this is the command that writes it and the readout that
  shows it. **Done 2026-08-13**: `SiteLocation` (registered in
  `wasm_api/commands.rs`, on the `Level`/`Units` precedent — a performed
  command, not a `Tool`) asks five numbers, writes the conversion through
  `MapConversion::with_rotation`, and is `set_georef`'s first non-test
  caller; `PointerReadout` carries a `site`/`siteCrs` pair the SnapBar shows
  as E/N/H beside the model-space point. Typed map-space *input* was
  **reserved**, not accepted — the syntax belongs to the parser, which this
  row did not own — and is filed as `TOOL-127`. See `PLAN.d/F7b.md`.
- **`F8`** — the lineage browser. **Done 2026-08-13**: the File menu's
  History popover lists the store's saves and autosaves as a lineage chain
  (`lineageChain` in `persistence.ts` — parent = nearest surviving ancestor
  by store number, eviction gaps marked `brokenBelow`, the walk fork-general
  for the D12 design-options extension). Open enters a read-only viewing
  copy (`viewingRevision`; Save/Import/autosave all shut) and Restore
  promotes one **modified**, as a new revision on top — history is never
  overwritten. The question the brief owed is answered for **route two**:
  lineage is derived from the store's own sequence, `HEAD.parent` stays
  `NONE` until §7.2's service work picks a hasher — recorded at the top of
  `persistence.ts`'s lineage section. The boundary gained `documentHead()`
  (`saveCount`/`parent`/`created`/`modified` as a plain object) so the chrome
  never parses the file. See `PLAN.d/F8.md`.

The remaining far work — IFC import, merge/insert, the cloud `DocumentStore`
backend, the P10 translation service — is still deliberately NOT filed: each is
a design round of its own, and the first two are the first server work this
repo will ever schedule.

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
7. **Write your ~10-line session-log fragment** (`./scripts/task.sh log path
   <your id>` mints the one path that is yours — D42/D68; `SESSIONS.md` is
   frozen) and tick your checkbox in this file — or date the heading of your
   `PLAN.d/<id>.md` brief, for a row with no checkbox (D71) — when done;
   `task.sh done` prints the exact line either way. That is how the next
   session knows where things stand.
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

Those two founding questions are closed, and no new ones are added here: an
open question now lives as a `decide` row in `.aurora/ideas.d/`, which
`./scripts/task.sh lint` prints in full and every session's final message
re-reports (D18).
