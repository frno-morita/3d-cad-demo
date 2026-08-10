# Aurora — roadmap and progress

Living document. Update the checklists and the decision log as work lands.
Durable rules live in `AGENTS.md`.

Last updated: 2026-08-10
Baseline commit: `d283600 [WIP]: Initial commit.`

## You are here

**No counts and no done-lists here (D41, resolving `IDEA-98`):** this section
was hand-patched stale three times in two days. State lives in the commands —
`./scripts/task.sh status` for the board, `./scripts/task.sh next` for what is
claimable, `pnpm test:core` for the test total. What follows is orientation that
does not churn: what the app is, and what to read before consuming each
subsystem.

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

Coordination tooling is settled. Before starting two or three agents in
parallel, read the **collision-risk table** under "Parallel development" — it
says which tasks are safe to run concurrently in one working tree, and which
will make each other's `done` fail. What to work on next is the board's call,
not this section's: `next`'s topmost row is the pick.

The repo is a working v0 drawing tool, typed-first like Rhino: six drawing
commands (`Line`, `Polyline`, `Rectangle`, `Circle`, `Box`, `ExtrudeCrv`) with
osnaps, Ortho/Planar constraints and rubber-band preview; click selection with
a gumball whose drag moves, saves and undoes (`4.3`); undo/redo,
typed and chorded, plus per-object `Delete`/`Hide`/`Show` since `2.5`;
save/load/autosave with recovery; and glTF/OBJ/STL export. Since `F4c` every
solid — the starter scene included — is a typed document element, so what is
on screen is what exports and what a save round-trips. Since `3.10` those six
commands are also a **Draw** row of buttons under the toolbar, so the tools are
findable without knowing their names first. What it is *not* yet: any Phase 5-7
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
and reserved. **`1.2` is done, so undo/redo exists and its hook is *not* the one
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
and `crate/src/wasm_api.rs#fn end_gumball_drag` its one caller; read the `4.3` section
before either, and note it **replaces** the solid, so the `SolidId` changes and
everything holding one is re-seated. One seam is open and filed:
`src/lib/aurora/state.svelte.ts#gumballDragEnd` still skips `#afterModelChange`
on the strength of a comment `4.3` made false, so the object panel and the dirty
flag do not refresh after a drag. Read the `4.0` entry before touching the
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
| D30 | **Invariant 2 has no exemption at the JS boundary: `addExtrusion`'s footprint widens to f64, and the module-header paragraph documenting the exception is deleted with it** | Resolves `IDEA-43`. User-directed, 2026-08-07, choosing **(a)** over (b) and (c); promoted as `0.7c` because the answer needs code. **The cost that had kept it f32 was measured at promotion and is not real.** The recorded objection was the module header's "one exception" paragraph — "widening it would change the generated TypeScript" — quoted rather than cited as a `file#anchor` because this decision is what deleted it; the header now reads `crate/src/wasm_api.rs#**There is no exception**`. The generated file does change (`pkg/aurora.d.ts#addExtrusion`), but it is build output. The hand-written API is already f64: `src/lib/aurora/state.svelte.ts#addExtrusion(footprint: number[]` takes `number[]` and `src/lib/components/ObjectPanel.svelte#aurora.addExtrusion(footprint` passes a plain array, so the narrowing lived on exactly one internal line, now `src/lib/aurora/state.svelte.ts#new Float64Array(footprint)`. Total blast radius: two hand-written files, ~5 lines, and **no change to the caller-facing TypeScript contract**. The repo had already made this exact call once — `0.7` widened every other coordinate parameter and recorded why (`crate/src/wasm_api.rs#bought nothing`) — and the footprint survived only because a typed array makes the type visible in a `.d.ts` where a scalar `number` does not. Cosmetic visibility, not an architectural cost. **The defect being removed is not stylistic:** f32's ulp at the 1e4 m model bound is ~1.2 mm and the narrowing happens on the way **in**, before the model-origin offset (invariant 3) that is the entire reason f32 is safe at the GPU; the kernel then applies `Tolerance::linear` of 1e-7 m to input already quantised four orders of magnitude coarser. **(b) — record the exemption as a decision — was refused as self-refuting:** its own stated justification is that TypeScript sees `number` either way, which is an argument for widening, and it would permanently legitimise the repo's one live breach of a non-negotiable invariant to save five lines. **(c) — keep f32 on the wire but refuse inputs outside the lossless band — was refused for adding machinery to preserve a step that buys nothing:** a band constant, a refusal path and a new error, which measures the loss instead of removing it and turns currently-legal input into refused input. **D12 decided between them:** `MapConversion` is already in `model/`, so georeferenced input is on the roadmap, and both (b) and (c) leave a boundary that must widen on that day — (a) is the only option needing no later breaking change. **Two costs accepted knowingly:** `0.7c` is the **first row in the graph to declare a `src/` file** (nothing else declares the Svelte chrome, so the overlap surface is zero and the precedent is one row, one file, one line — it does not settle `IDEA-79`), and `done` does not run `pnpm typecheck` until `TOOL-11` scopes the non-Rust legs (D23), so the TS half is gated by CI's "Svelte chrome — typecheck" job after a push rather than at `done`; the row's notes say to run it by hand. |
| D31 | **A row's `files` entry declares an intent to edit, not an exclusive reservation. A nearer row may co-declare a file that a far, unreachable row also names — added at task-proposal time, and gated by `./scripts/task.sh lint`, which already requires a dependency path between every pair of co-declarers** | Resolves `IDEA-79`. User-directed, 2026-08-07, choosing **(b) narrowed** over (a), (b) full and (c). **The premise was measured at settlement and had largely dissolved.** Of the six files the row put behind `SETUP-3` (wave 8, five unmet deps), **four already had a nearer declarer**: `.github/workflows/ci.yml` is co-declared by `TOOL-2`, `TOOL-6` and `TOOL-14`, `crate/Cargo.toml` by `TOOL-6`, `crate/src/camera.rs` by `0.7` and `0.7b`, and `crate/src/lib.rs` by `SETUP-1`. Only `package.json` and `crate/tests` were genuinely sole. **(c) — accept the freeze as deliberate — is therefore falsified by the file itself**: `ci.yml` was edited three separate times *during* the freeze it was supposed to be under. **(a) — case-by-case carve-outs — is not a proposal but a description of what has already happened five times**, and only one of the five (D29, `0.7b`) cost a user decision; the other four were co-declared silently and correctly by rows that then shipped. Its failure mode is not unsafety, it is **inference**: an agent reads one name on a file and concludes the file is reserved, so the idea is parked rather than shaped. `IDEA-52` needs `ci.yml` and nothing else, has three precedent co-declarers and an ordering chain `TOOL-2 -> TOOL-6 -> TOOL-14`, and was still re-read and re-parked across multiple `RECUR-IDEAS` passes for a reason that was already untrue — it is promoted here as `TOOL-17`. **(b) full — also trimming `SETUP-3`'s `files` list — was refused** because it edits a row nobody owns, on a judgement about the scope of work nobody has done yet, and the rule makes the trim unnecessary: a trimmed list and a non-exclusive list permit exactly the same next actions. **Three things this explicitly does not change.** `lint`'s ordering requirement is the safety property and is untouched — a co-declaration without a dependency path is still a finding, and that is the check that stops two agents editing one file concurrently. Within a session an agent still edits only the files its own `claim` printed; this is about what a *row* may declare, not about widening a live claim. And `crate/src/lib.rs` stays closed by `SETUP-1`'s separate and much stronger prohibition, which is a rule about one merge-conflict-prone file rather than an ownership claim, so nothing here reopens it. **What it leaves (D12).** `package.json` and `crate/tests` are still solely `SETUP-3`'s, so `IDEA-18`, `IDEA-28` and `IDEA-44` still need a co-declaring row to be written — but that is now a row-level judgement made with `lint` as the gate, not a user decision repeated once per file. |
| D32 | **The historical baseline moves out of `PLAN.md` into its own dated file, `BASELINE.md`, which a task row *can* own. `PLAN.md` itself stays undeclarable — no row may name it in `files` — and that is now a stated rule rather than an accident** | Resolves `IDEA-13`. User-directed, 2026-08-07, choosing **(b)** over (a) and (c), and promoted as `TOOL-20` because the move needs doing. **The defect is measured and is worse than a stale list.** `PLAN.md`'s `## Baseline: what exists today` claims currency in its own heading, and 3 of its 7 bullets are **false**, not merely aged: "No unprojection" (`0.7` shipped `ray_from_ndc`), "Only a `TriangleList` pipeline — no lines" (`0.8` shipped two `LineList` pipelines), and "No linter, formatter, or CI" (`TOOL-2` shipped all three). A reader who trusts the heading is misinformed about the three largest things Phase 0 delivered. **(a) — declare `PLAN.md` ownable by section — was refused because it invents a second granularity for the ownership model**, and the model's whole safety property is that `lint` can test file overlap mechanically; a section is not a filesystem object, so `lint` could not see two rows claiming adjacent headings, and the one check that makes co-declaration safe would not apply to the one file every agent edits. **(c) — delete the gaps list and leave a pointer — was refused as an agent's call to make**, not as a bad idea: it is the cheapest option and it cannot rot again, but deleting part of the design record on the way past is exactly the kind of decision this log exists to stop being taken silently. **(b) is the option that changes the ownership question instead of answering it.** The list's problem is that it is *history presented as present tense*; a file named for what it is, carrying its own freeze date, cannot make that claim in the first place, and once the content lives there a row can own it, `lint` can test it, and it is maintained by the same mechanism as everything else. **What this does not change, stated because two rows have already tripped on it:** `PLAN.md` remains the file every agent must write — the session-log duty and the per-task design notes are unchanged — and it is still nameable by **no** row's `files`. `TOOL-20`'s one-time excision of the section is an ordinary `PLAN.md` edit of exactly the kind every session already makes, which is why the row declares only `BASELINE.md`. **It also does not settle `IDEA-70`**, which is the same ownership hole one file over, in `AGENTS.md`: that is a live question and the answer here does not transfer, because `AGENTS.md` is read by every agent rather than written by them and has no equivalent of a datable historical half to split off. |
| D33 | **A `raised-by` name identifies a SESSION, not an agent: `AURORA_AGENT` keeps the six-name vocabulary and gains a per-session suffix, while `claim` keeps keying ownership on the stem** | Resolves `IDEA-73`. User-directed, 2026-08-07, choosing **(a)** over (b) widen the vocabulary and (c) accept it, and promoted the same session as `TOOL-21` at the user's explicit override of the one-promotion cap (D13) and of one-task-per-session. **The premise was re-measured at settlement and it is worse than the row states in the one place that decides the design.** The row says `claim` "only warns on a LIVE duplicate, which is correct for ownership" — but `scripts/task.sh#owner_other_claims` compares the full owner string with `==`, so the moment a suffix exists `airglow.<tagA>` and `airglow.<tagB>` become two different agents to the only guard the repo has. **(a) implemented naively therefore deletes the duplicate-name warning rather than preserving it**, which is why "keys ownership on the stem" is the load-bearing half of this decision and not a parenthetical: the split must happen before the comparison, not only in what is displayed. **A bare date is insufficient, measured not assumed.** The failure this fixes is same-day reuse: two `corona` sessions and two `borealis` sessions on 2026-08-07 alone, 18 `ideas.tsv` rows filed under `corona` and 14 under `borealis` across sessions nothing distinguishes, and `IDEA-70` says "used this session" with no way left to tell which. So the tag must separate two sessions on one day. **The tag must be mintable with no claim.** The `idea-capture` duty runs claimless by design — that is why `claim`'s warning was blind to the appending agent in the very pass that re-reported this row — so a session id available only through `claim` would miss the duty that most needs it. **(b) refused** because it makes collision rarer and still unbounded, and does nothing for the ninety-odd rows already filed. **(c) refused** because it is only honest if `AGENTS.md` stops implying a name identifies anyone, and the same edit that would say so is larger than the fix. **Ordering is part of the decision (D29's shape).** `TOOL-21` is placed ahead of `TOOL-9` and `TOOL-16` — the rows that rewrite `claim`'s output and `idea-capture`'s `raised-by` line — so each writes against the final form once rather than twice; both were available and unclaimed when the edge was added, and the cost is that both are blocked until `TOOL-21` lands. **What it does not change (D12).** `AURORA_AGENT` stays the ownership key and the six names stay the vocabulary, so `mine`, `release` and stale-claim takeover keep working on the stem and no existing claim or done marker is reinterpreted. |
| D34 | **An `open` idea may carry a CORRECTION without leaving the queue, and `done` is what finds the rows needing one: corrections are trailing ` || `-separated segments of the form `corrected <YYYY-MM-DD> by <agent>: <what changed>`, and `task.sh done` reports the open rows naming the finished id or its files** | Resolves `IDEA-94`. User-directed, 2026-08-07, choosing **(b)** over (a), (c) and (d), and implemented the same session as `TOOL-25` at the user's explicit override of one-task-per-session (D33's precedent). **The question was posed as "how does a pass record a correction" and the measurement reframed it.** Of the 45 rows open when this was decided, **5** carry a `file:line` citation — the location rot `IDEA-80` would catch — while **41** key a premise to a task id. So the dominant rot is not "the thing I pointed at moved", it is "the condition I asserted has changed", and the moment each of those conditions dies is a *named, recorded event*: that task reaching `done`. **52 tasks had reached `done` and `cmd_done` never mentioned `ideas.tsv`.** That is the whole finding: the repo already owned the instant of every premise death and said nothing, so rot surfaced weeks later in a triage pass with neither the context nor the budget to re-derive the session that caused it. **The two halves are one decision and neither works alone.** A detector with no correction mechanism forces the finishing agent to eject a live row to record a fact; a correction mechanism with no detector waits for a pass that is already too expensive. **The cost asymmetry is the argument**: the finishing agent has the file open, knows what changed, and is being told about at most a handful of rows; the triage pass has 45 rows and no context for any of them. **(a) — append the correction to the `idea` column — was refused as actively harmful.** That column is the one line `lint` prints as `next up` and the one every pass reads first; growing it degrades the scannable surface in order to fix the unscanned one, and it collides head-on with `IDEA-53`. **(c) — file a new row superseding the stale one — was refused for the same reason.** File order among `open` rows *is* the priority signal (D13), so a corrected row would fall from wherever it was ranked to the bottom of the queue, and the id sequence `lint` requires gapless is not a free resource. **(d) — accept the re-measurement cost — was refused because the cost is not static:** it is `passes x open rows`, and open rows were at three times the level `AGENTS.md` asks agents to flag. **What (b) had to preserve, and does.** The rule it replaces — an open row's outcome must be `-` — existed because *a half-filled verdict reads as triaged*, which would silently drop a row from the queue. So the check is **narrowed, not deleted**: a bare verdict on an open row is still a finding, and `scripts/task_selftest.sh` keeps that case green in the failing direction. The structure is what makes the two distinguishable, and the date and agent are not decoration — D33 established that a bare stem cannot say which run wrote something, and an unattributable correction is the unverifiable claim this form exists to replace. **Corrections trail, never lead.** The `promoted` and `settled` checks read the outcome's FIRST token to find the task id or the `D<n>`, so a leading correction would hide the verdict from the two checks that validate it; a row that leaves the queue keeps the corrections it collected, after its verdict. **What this does not change.** It is **not triage** and `done` says so in its own output: the finishing agent records a fact, sets no status, and `RECUR-IDEAS` still decides — the promotion cap and the reject/decide/settled/merge vocabulary are untouched. Filers still write `-` (the `idea-capture` skill needs no edit, and its rule 6 — never edit another row's status or outcome — is unchanged for everyone except the finishing agent recording a correction and the pass itself). And `PLAN.md` is still where a design rule lives (D15): the outcome column carries *what changed*, never the rule that changed. **What it leaves room for (D12).** The detector reads only `tasks.tsv` and `ideas.tsv`, so pointing it at a third queue costs an input, not a rewrite; and the correction form is a prefix grammar, so a later `superseded`/`verified` marker slots in beside `corrected` without reinterpreting a single existing row. |
| D35 | **The detached-worktree escape hatch becomes a `scripts/task.sh` subcommand, not a paragraph in `AGENTS.md`: a blocked agent verifies its own files against a throwaway tree at `HEAD` by running a command, and the boundary rules are executed rather than remembered** | Resolves `IDEA-70`. User-directed 2026-08-07, choosing **(c)** over (a) and (b). **The technique is already in the record twice, which is what disqualified (b) — leave it undocumented.** `0.4d`'s session developed against a detached `git worktree` at `HEAD` with only its own `extrude.rs` copied in, because `0.3b`'s in-flight `id.rs` stopped `cargo test` compiling at all, and re-verified in the shared tree afterwards; it is being rediscovered per session rather than learned once. **(a) — a third bullet in `AGENTS.md` beside wait/release — was refused because prose cannot enforce the part that matters.** The technique has three boundaries, and every one of them fails in the direction that damages a neighbour: copy in only the files the claim owns, copy *nothing* back, and never run crate-wide `cargo fmt` (`0.4d` recorded that one specifically — it would have reformatted two other agents' dirty files). A subcommand executes those rules, gives them a file a row can own, and puts them behind the same `lint` and `task_selftest.sh` as the rest of the mechanism; `AGENTS.md` gets at most a pointer, and `TOOL-22` owns that file. **This does not reopen D28.** D28 keeps the repo single-tree for concurrent *work* and sets the fourth concurrent agent as the trigger for revisiting isolation; this is a transient tree that exists for the duration of one verification and claims nothing, so the precondition D28 records — moving claims out of the gitignored `.aurora/claims/` before per-agent worktrees are possible — does not apply and must not be built here. **The counter-evidence is recorded too, because it sets the scope:** in `0.8a`'s session `done` refused on `2.1`'s in-flight `wasm_api.rs` and waiting cleared it in about twenty seconds. Waiting remains the first answer; this is an escape hatch for a neighbour who is red for a long time, and the row is explicitly told not to make it the reflex. **What it leaves room for (D12):** if D28's fourth-agent trigger ever fires, the file-copy rule this subcommand implements is the piece per-agent isolation would need anyway, so building it now is not work thrown away. Implemented by `TOOL-26`. |
| D36 | **The `outcome` column is an unbounded RECORD and the `idea` column is a capped SCANNABLE LINE. `tasks.tsv`'s `title` is a record too and is deliberately NOT capped — its problem is presentation, not length** | Resolves `IDEA-53`. User-directed, 2026-08-07, choosing **(b)** over (a) cap everything and (c) cap nothing, and promoted as `TOOL-26` because enforcement needs a `lint` check (D15). **The user delegated the choice rather than making it** — the instruction was “decide” — so this entry records an agent's call taken under explicit delegation, not a user's answer. That distinction is the reason it is written down here: `decide` exists precisely so an agent does not make this kind of call unasked, and a delegation that is not recorded as one is indistinguishable later from a rule nobody authorised. **The row's numbers are exact and its framing was wrong in both directions**, which is what the measurement changed. `IDEA-35` is 2544 characters and `IDEA-26` is 2366, as filed. But **the `idea` column is already as bloated as the `outcome` column it complains about** — mean 551 against 487, max 1941 — and the `idea` column is the one `lint` prints as `next up` and every triage pass reads first. Meanwhile **`outcome` length is concentrated in rows that have LEFT the queue**: promoted 909, rejected 790, settled 777, against open rows at **16**. So the long outcomes are history nobody scans, and the short ones are the live queue. **That inverts the row's premise and gives the rule.** A column read only when someone deliberately opens a row cannot be too long; a column printed on every pass can. `outcome` is therefore unbounded **by decision, not by neglect** — it holds the verdict, the reasoning, and D34's corrections, and it is where prose belongs precisely so the scannable line does not have to carry it. **(a) — cap everything — was refused because it would break a load-bearing mechanism.** Task titles grew because this repo folds an instruction for an unclaimed row INTO that row's title (`IDEA-90`, `-95`, `-86`, `-47`, `-103`, `-104` all did exactly that, and it is the only channel that reaches a claimer, via `cmd_claim` printing `cmd_show`). Capping the title column would fight the mechanism that makes those folds work. Measured: `tasks.tsv` titles are bimodal — median 283 but p90 1351 — because the old rows predate the practice and the new ones embody it. **So the title column's problem is that `show` and `next` print a record in full where they should print a scannable form**, which is a presentation change and a separate row; it is filed as `IDEA-117`, not folded here. **(c) — cap nothing and fix the header — was refused as the option that keeps the complaint true.** The header says ideas stay one line and 90 rows have not been, so (c) legitimises the drift without giving the queue a scannable surface back. **The cap binds only rows still being READ.** `open` and `decide`, never the 62 rows of history, because history's `idea` column is as unscanned as its outcome. At the chosen 900 that is **6 rows** of one-time cleanup, which `TOOL-26` does in the same row as the check so the file is green the day it lands — `IDEA-110` raised exactly this green-first-or-KNOWN-list question for `TOOL-11`, and this is the answer taken here. **What it does not claim.** 900 is p90 of the current distribution, so it constrains the tail and not the median (526). It stops rows like `IDEA-100` at 1941 and changes nothing about a typical row, and that is the honest extent of it — it is a ratchet against growth, not a reformation of how agents write. |
| D37 | **`claim` CHECKS the owner string it is handed rather than only echoing it, and the session id must be obtainable without surviving an environment variable: an owner matching neither the aurora vocabulary nor the session-id shape is refused or flagged, and/or `task.sh` reads the id from a FILE instead of `AURORA_AGENT`** | Resolves `IDEA-100` (which had merged `IDEA-104`). User-directed, 2026-08-07, choosing **(c)** over (a) documentation alone and (b) a one-shot nudge in `claim`'s output. **The decision rests on a measurement, not on a preference**: the failure is not that agents forget the convention but that in some harnesses they *cannot comply*, because an exported variable does not survive between tool invocations — reproduced twice on 2026-08-07, once recording `owner deck-397636` and once with `export AURORA_AGENT=…` in one call reading empty in the next. That defeats both refused options: (a) prescribes the export idiom that is itself what fails, and (b) is a message read by an agent with no way to act on it. It also answers the objection recorded against (a) on its own terms — the six-name vocabulary has been documented since `TOOL-7` and three of the six were still reused inside one day, so documentation has already been tried and measured. **`TOOL-22` is the row this most immediately constrains**: it owns `AGENTS.md`, is available now, and its brief says in terms "Do NOT try to fix `task.sh` here: whether `claim` should REFUSE an owner … is `IDEA-100`, still open" — that clause is now answered, so whoever writes `AGENTS.md` documents the checked form rather than the bare export. **What this does not decide**: whether the check refuses or merely flags, and whether the id lives in a file, an argument, or both, are implementation choices for the row that carries it — D33's constraint still binds, in that the suffix must not become mandatory, so a bare vocabulary stem stays legal and only a string matching *neither* shape is the target. **No task row exists for this yet**: it was answered after this pass had spent its one promotion (`1.3`), and D13's cap plus `AGENTS.md`'s one-task-per-session rule both apply to the promotion an answer needing work requires (D15). `IDEA-100` therefore stays `decide` with this entry cited in its outcome, and the next `RECUR-IDEAS` pass promotes it with clean context. That is the deliberate choice; see this session's log entry for why it was not overridden. |
| D38 | **Session state — `cplane` and `last_point` — stays OUTSIDE the undo ring: undo restores the drawing, not the drawing context** | Resolves `IDEA-81`. User-directed, 2026-08-07, choosing **(a) OUT** over (b) IN and (c) SPLIT. It matches Rhino, which does not undo view or plane changes, and it is the option that needs **no work** — which is why `IDEA-81` is `settled` rather than promoted (D15), and why this entry is the whole of the change. **The accepted cost is written down here so it is not later rediscovered as a bug and "fixed":** Phase 5's `CPlane` command is not undoable, and after undoing a line the next relative coordinate `r5,0` still measures from the end of the deleted one. Both follow directly from the choice; neither is a defect, and a future row proposing to "fix" either is proposing to reverse this entry and must say so. **`1.2a` is the row this constrains, and it is available now** — that urgency is why the question was recommended. Its snapshot unit widens **once**, to carry the `Topology`, and must not gain a `Session` member nor be shaped around the prospect of one. **This narrows a D12 note rather than merely leaving it alone:** `1.2a`'s section names "a `CPlane` stack or a selection set" as the next candidates for the snapshot unit, and the first of those is exactly what this entry rules out — D12 requires an extension **named and already on the roadmap**, so `Session.cplane` no longer qualifies as one and building room for it would be future-proofing that D12 does not cover. A **selection set** is untouched and remains a candidate, so the instruction to name the type such that a third field is a field and not a reshape still stands on that basis alone. **What this does not decide:** whether a CPlane that is *document* state rather than session state — a stored named CPlane, as opposed to `Session`'s current one — is snapshotted. That is a different question about a type that does not exist yet, and D8's model/render split is what will answer it. |
| D39 | **A `#[cfg(test)]` module inside a `wasm32`-gated module is compiled by NOTHING, so pure logic may not be tested from one. `cargo check` does not build `#[cfg(test)]` at all — it is not "checked but not run", it is absent** | Arose from `IDEA-114`, which this **narrows rather than answers** — that row stays `decide`. User-directed 2026-08-07, at an explicit override of one-task-per-session; implemented the same session as `2.1b`. **Measured, and the repo asserted the opposite in two places.** `IDEA-114` said the wasm leg "type-checks a test without executing it" and `crate/src/scene.rs`'s test module said `done`'s wasm leg "does type-check them". Injecting `fn deliberate_type_error() -> u32 { "not a u32" }` into that module left `cargo check --target wasm32-unknown-unknown` **and** `pnpm test:core` both green. So `2.1`'s seven tests were not unexecuted-but-checked; they were invisible, and could already have named items that no longer existed. **The fix is addressing, not tooling.** Those tests needed no GPU and `2.1` had said so itself — its fixtures build no `GpuMesh` because that needs a `wgpu::Device` — so what gated them was `lib.rs` gating `mod scene`, not anything they touched. `2.1b` moved the object id space and the draw walk to `crate/src/geometry/objects.rs`, whose parent module header already declared itself free of `wgpu`/`wasm-bindgen` "so it compiles and unit-tests on the host". **This is deliberately NOT `IDEA-114` option (b).** No `wasm-bindgen-test`, no headless runner, no dev-dependency under D22 — buying a browser runner to execute tests that need no browser is the wrong trade while **zero** tests in the repo require a GPU (`renderer.rs` and `wasm_api.rs` have none between them). What the move does is *shrink* the open question: after it, the gated modules are exactly the code that genuinely names `wgpu`, so whatever `IDEA-114` eventually decides has less to cover. **It is also not `SETUP-3`.** The crate split still makes invariant 1 a compile error rather than a convention, and this changes none of its scope. **`crate/src/lib.rs` stays closed.** A new *top-level* module would have needed it, and `SETUP-1`'s prohibition is untouched by the override, which is the whole reason the home is `geometry/` — the alternative, `model/`, was refused because `RenderPlacement` is render state and **D8** keeps render state out of the model. **The rule this states, for the rows that come next.** `2.2`, `2.3` and `4.1` all own `scene.rs`, and `2.2`'s brief already routes its raycast into `pick.rs` *because* of this defect. From here: if a thing does not name `wgpu`, it does not belong in a gated module, and a test written in one is a test that does not exist. **What it leaves room for (D12):** `2.3`'s visibility filter belongs inside `draw_order`, which is now in a pure module — so `2.3` can test the filter, which it could not have done before. |
| D40 | **Pure logic does not live in a `wasm32`-gated module. A gated module holds only code that genuinely names the GPU or DOM stack; anything else moves to a pure module so it can be tested, rather than the repo buying a runner to reach it where it sits** | **Answers `IDEA-114`**, which D39 deliberately narrowed without answering ("this **narrows rather than answers** — that row stays `decide`"). User-directed 2026-08-07, choosing option **(d)** — the fourth option, which nobody listed when the row was filed: it was surfaced by `airglow.20260807-174337-197`'s measurement and demonstrated by `2.1b` before it was ever offered as a choice. **What it decides beyond D39.** D39 recorded one instance and its measurement; this makes it the rule, in the direction that matters for code not yet written. It is the **converse of invariant 1**: invariant 1 says a pure module may not name the GPU stack, and D40 says a gated module may not hold anything that does not. The two together mean the gate boundary is exactly the GPU boundary, in both directions. **What it rejects, and on what evidence rather than taste.** Option (b), `wasm-bindgen-test` plus a headless runner, stays refused for D39's reason and it is a measurement, not a preference: **zero** tests in this repo require a GPU, `renderer.rs` and `wasm_api.rs` have none between them, and `2.1`'s trapped tests built no `GpuMesh` by their own admission because that needs a `wgpu::Device`. Buying a browser to run tests that need no browser is the wrong trade, and under D22 it is also a new dependency. Option (c), bringing `SETUP-3`'s crate split forward, is refused as premature for the same reason D39 gives — the split is a *packaging* answer to an *addressing* problem, and (d) shrinks what it would have to cover. Option (a) was refused as **unwritable in its own words**: it proposed recording that gated modules are "covered by `cargo check` plus `GATE`", and `cargo check` does not compile `#[cfg(test)]` at all, so (a) would have written the false belief down as policy — the precise failure `IDEA-114`'s own correction found in two places. **This needs work and therefore a row, which is why `IDEA-114` stays `decide` for now.** Two things are outstanding and neither is done here: the rule needs a home an agent actually obeys, which is `AGENTS.md`'s invariant list rather than this table — note that file is `TOOL-22`'s and is now ordered behind `TOOL-28` — and it wants a guard, since this repo's own record (`TOOL-12`, `TOOL-23`, `TOOL-2` shipping green-but-broken) is that an unguarded rule is violated silently, and `crate/tests/purity.rs` already reads source text for exactly this class. A `#[cfg(test)]` module inside a gated file is mechanically detectable. D13 caps promotion at one per pass and `corona.20260807-214742-9c9` had spent it on `TOOL-28`, so the answer is recorded here and in the row's outcome column, and the next `RECUR-IDEAS` pass promotes it first — the same deferral D37 used, which worked: that instruction is what this session executed. |
| D41 | **Process overhead is capped (user-directed 2026-08-08): the idea bar rises to defect/blocker/requirement with a named file and consequence; triage verdicts and corrections are bounded at ~300 chars and rejection needs no premise re-measurement; new idea columns cap at ~500 chars; six process rows (`TOOL-13/16/17/22/26/27`) leave the board; `tasks.tsv` file order IS the priority list with done rows sunk to the bottom; the D18 queue report becomes a verbatim paste of `lint`'s `idea queue` block; session-log entries state the absolute test total from the writer's own `done` run, never a delta; and "You are here" carries no counts or id lists** | The user's instruction — runs take longer every day and too much time goes to ideas, not progress — checked out on every axis measured. Completions ran 19 → 13 → 25 → 5 across the four days while day 4 ran multiple triage/correction sessions; `ideas.tsv` reached 140 rows / 193 KB with **62 open** (4x the flag threshold) and mean triaged-outcome prose near 800 chars; `tasks.tsv` titles averaged 699 chars with 25 rows over 1000; `PLAN.md` reached 892 KB of which ~11.7k of 12.7k lines are session log plus process notes; and 8 of the 23 remaining rows were coordination plumbing. The loop was self-feeding: D34's correction channel plus the "everything you noticed" bar meant every `done` invited more idea-file writes, whose weight made every later pass slower — filing was uncapped while promotion is capped at one, so the queue could only grow. The cuts: `TOOL-16`, `TOOL-17` and `TOOL-22` were **implemented directly** in this session (idea-capture points at `lint`; CI runs `task.sh lint` as its own step; `AGENTS.md` quickstart mints a session id and invariant 1 carries D40's converse). `TOOL-13` is replaced by the one-time reorder plus the standing rule that the file is the priority list — a lint check on ordering gated nothing an agent could not see in `next`. `TOOL-26` is dropped, **reversing D35's mechanism half**: the worktree technique stays recorded (D35, `0.4d`) and may be done by hand, but a subcommand with two-direction selftests was more coordination bash for a case whose own record says waiting cleared it in ~20 s. `TOOL-27` is dropped: the caps land as header conventions — a lint check enforcing prose budgets is more process to police process. D13/D34 are narrowed, not reversed: promotion stays capped at one, corrections stay in the outcome column, but a correction is written only when a premise **flips** — "re-verified, unchanged" stamps are noise (settles `IDEA-121`) — and a rejection may rest on the row's own text (re-measure only what you promote). Settles `IDEA-98` as (a) and `IDEA-122` as absolute-total-at-own-done. `IDEA-46/52/53/70` become `settled` here: their mechanisms were cut or absorbed. Presentation fixes from `IDEA-117`/`IDEA-107` applied in `task.sh` (`next`/`status` clip titles to a first-sentence form, full text still in `show`; `claim` prints its warnings after `show` so they land last on a merged terminal). **What this deliberately does not change**: one-task-per-session stands (its context argument is sound — the fix is cutting fixed overhead, not lengthening sessions); the one-promotion cap stands; `PLAN.md` stays nameable by no row (D32); the sign-off stands; product `decide` rows (`IDEA-44`, `IDEA-77`) stay open for the user. |
| D42 | **The idea queue is archived and no standing triage task remains. `.aurora/ideas.tsv` restarts at the D41 bar holding only the live `decide` rows; the 140-row history is frozen in `.aurora/ideas-archive.tsv` — greppable, never linted, never triaged — and a triage pass runs only when the user asks for one. The session log moves to `SESSIONS.md` with entries capped at ~10 lines. `show` (and therefore `claim`) prints a task's own PLAN.md section, so a NEW row's title stays one line (~200 chars) with the brief in PLAN.md** | User-directed 2026-08-08 ("do ALL necessary changes"), extending D41's tap-narrowing to the structural half. Triage was the sink D41 only narrowed: 59 open rows at ~1 promotion per pass is standing work with no end condition, so the queue is closed rather than drained — accepting that a real defect gets rediscovered at the code site, which costs less than the queue's carrying cost. One row was promoted at freeze (`IDEA-129` → `0.8c`, the gate-oracle f32 defect, re-verified in `geometry/mod.rs` first); everything else is history unless re-hit, and `lint`'s gapless-id check reads the archive's ids as its floor so the `IDEA-24` race stays detectable across the freeze. The session-log move is D32's baseline precedent applied to the other 5,945-line history block: `PLAN.md` drops from 12.7k to ~6.7k lines, and what a fresh session re-reads is now the durable record. The `show` change is what makes the title cap workable — D36 kept titles unbounded because the title was the only channel reaching a claimer; printing the id's own section at claim time IS that channel, so the brief moves to PLAN.md where prose belongs. Existing long titles stand until their rows die; only NEW rows carry the cap. `RECUR-IDEAS` is deleted from the board. D13's one-promotion cap, D34's correction grammar and D41's caps all still bind any pass the user requests. |
| D43 | **An element's `placement` is RELATIVE to its level's frame: world pose = the level's frame (a translation by `(0, 0, elevation)` today) composed with `placement`; an element with no level reads its placement as model-absolute; moving a level moves the elements on it** | Settles `IDEA-77` as **(b)**. User-directed 2026-08-08. It is Revit's behaviour and IFC's `IfcLocalPlacement` chain, and it is what D25's parametric hosting would otherwise re-invent. The D12 asymmetry decided the direction: every placement in the tree is the identity today, so (b) costs nothing now, and (b)→(a) is a non-breaking reinterpretation later while (a)→(b) migrates every stored placement. Constrains Phase 3's tools — the first code that mints elements assigns the level and stores the level-relative pose (`3.3` carries the rule) — and Phase 5's Level/CPlane unification: a level is a datum elements hang from, not a filter derived from a z band. No code changes here; nothing conflicts until the first minting tool, which now has its rule. |
| D44 | **The seed scene lives in Rust: pure data in `crate/src/geometry/seed.rs`, one exported `seed()` in `wasm_api.rs`, and both the chrome and the gate read that single source** | Settles `IDEA-44` as **(a)**, promoted as `GATE-1`. User-directed 2026-08-08. Invariant 6 argues example content does not belong in the chrome, and the measured trap — `crate/tests/gate.rs` `mod seed` duplicating `seedExampleScene`'s constants with nothing pairing them, so a TS edit silently invalidates every "no visible difference" number the gate asserts — dies only when one copy is the source. The gate is a HOST test and `wasm_api.rs` is wasm-gated, which is why the data must live in a pure module both sides can read rather than in the export itself. Ordered BEFORE the surface-rewrite chain (`0.8b` → `2.1a` → `1.3`) for D29's reason: the export surface is rewritten once, against the final form. Option (d) — delete the seed once Phase 3 tools can draw a scene — remains the eventual end state; until then the single source stands and (d) shrinks to deleting one module. |
| D45 | **Every session commits its own work when its task completes: after `done` and the PLAN.md/SESSIONS.md updates, `git add` ONLY the files the session touched (claimed files plus the coordination files) and `git commit` with the task id leading the message. Never push, never amend, never rebase — the user owns the remote** | User-directed 2026-08-08. Four days of work produced ten `[WIP]` mega-commits (~35k lines): no bisect, no per-task revert, and the D41 session had to flag "66 files / ~15k insertions uncommitted" as a hazard in prose because nothing bounded it. Disjoint file ownership is exactly what makes per-task commits safe in a shared tree — two live claims stage different paths. The known seam is the shared docs (`PLAN.md`, `SESSIONS.md`, the `.aurora` TSVs): staging them whole can sweep a concurrent session's uncommitted hunks into your commit. Accepted: commits stay local, content is preserved, and the rule is to check `git status` first and name the sweep in the message when it happens. Agent-side git-write permission is granted repo-locally in `opencode.json` because the user's global opencode config denies git writes; the same file denies push/amend/rebase so the boundary is enforced, not remembered. The full step lives in `AGENTS.md` under "Ending a session". |
| D46 | **No browser/pixel-level test exists and none is added until `1.3` lands. Accepted and recorded so it stops being re-filed; the agent that finishes `1.3` must put the question back to the user** | User accepted the recommendation 2026-08-08. Every guard is host-side — the wasm legs are `cargo check` only — so a blank canvas is the one failure every gate misses; that is a known, bounded risk rather than an oversight, and the archived queue already carries its shape (`IDEA-99`, pipeline reachability). Deferred rather than closed because the chrome worth driving does not exist until `1.3` puts the command line in the app, and a headless-browser harness is a new dev-dependency: under D22 that is a user decision with a supply-chain cost, and spending it now would guard UI that `1.3`/`3.4` are about to rewrite. REVISIT AT `1.3` DONE: that session's final report must offer the choice — one Playwright-or-equivalent smoke test (canvas non-blank, one command round-trip) versus continued manual checks. Until then, re-filing this gap is a restatement of a recorded decision and does not clear the D41 bar. |
| D47 | **The render chord budget is `ChordBudget` in `kernel/tess.rs` — a metric newtype, 1 mm by default, ceilinged at 16 384 chords per edge — never a field of `Tolerance`; and the segment count is the linear-interpolation error bound `n = ceil(span * sqrt(max|r''| / (8 * b)))` read through `ParametricCurve`, not a formula per carrier** | Taken by `0.5c` 2026-08-08, the decision that row existed to take (`0.5b` left it open rather than freeze it by accident). `Tolerance` answers "are these two things the same" and every kernel algorithm takes it (invariant 4), so a quality knob living there would mean changing what "the same point" means to draw a smoother arc — and at `linear` = 1e-7 m a 1 m quarter-arc wants 1756 chords against 18 at 1 mm. 1 mm is the domain's own drawing tolerance and is sub-pixel wherever a storey is on screen. **Metric, not screen-space, and an argument** (`tessellate_solid_with`): the screen-adaptive budget on the roadmap is then a different *value*, needing no signature change and no dependency on `renderer.rs` from a pure module (**D12**). The bound is a theorem for any C² curve rather than a circle formula, which is what makes `Line` (zero `der2`, one chord) and the NURBS/ellipse variants `carrier.rs` names fall out of the same three lines; its one soft edge is that `max|r''|` is *sampled* at nine parameters, exact for every carrier that exists and an obligation on whoever adds one whose curvature can hide between probes. The ceiling is a bound on the vertex buffer, not a quality knob, and an edge past it is **refused** (`TessError::CurvedEdge`, which survives with that meaning) rather than drawn coarser than promised — silently missing the budget being the same class of lie as silently chording an arc. It is set where the refusal cannot reach real geometry: 16 384 chords is the circumference of a 54 km circle at the default. |
| D48 | **A drawn curve is session-scoped drawing context, not a document object: it lives in a `CurveStore` owned by the tool runner (`command/tools/curve.rs`), and is therefore NOT undoable — a tool that only writes there reports `Effect::Context` and the runner takes no undo record** | Taken by `3.2` 2026-08-08, the decision that row existed to take. The measurement stands: `model/` has no curve representation — `Element`'s geometry is a `SolidId` and nothing in the semantic model describes a wire — so a document-resident curve is `model/` surgery, which `3.2` does not own and which nothing yet needs: `3.3`'s `ExtrudeCrv` is the only consumer on the roadmap and a session-scoped store feeds it. Rejected for the same reason a third option was: storing drawn curves as loose vertices and edges in `Snapshot::topology` would buy undo for free without touching a file this row does not own, but it mints entities that `0.4`'s validator has no rule for and that `0.3`'s derivation-based naming cannot name, quietly extending kernel semantics from a caller — worse than either option the row named. **The cost is stated rather than hidden**: `Line` completes with no undo record, because the ring holds `Snapshot`s and a record for a change outside one would push a snapshot identical to the last, costing the user a Ctrl+Z that appears to do nothing. That is the line D38 already draws around `Session`'s `cplane` and `last_point` — Rhino does not undo the drawing *context* — and it is honest here only because a drawn curve is currently invisible, unselectable and unsaved: nothing renders one. **D12 — the extension**: document-resident curves (Rhino's semantics), reached by promoting the store's entries to `Document` elements, at which point `Line` returns `Effect::Model` and undo starts working with **no change to the runner**, because the record is keyed on the reported effect and not on which tool ran. Filed as `3.5`. Entries are point lists rather than exact arcs for a second reason of the same kind: `extrude` refuses a curved profile edge outright and a swept arc needs a cylindrical `Surface`, which D17 records as unbuilt — so every profile the kernel can consume between now and Phase 6 is a polygon. |
| D49 | **A drawing tool authors its solid in MODEL coordinates, and `Element::placement` states where that authoring frame sits relative to the element's level — the identity with no level, and a world-aligned frame at `(0, 0, -elevation)` with one** | Taken by `3.3` 2026-08-08, the pairing D43 left to the first minting tool. D43 fixed the chain (`world = level ∘ placement`) but not which half holds the geometry, and the two readings are not interchangeable. **(a) author level-relative, placement = identity** and **(b) author in model space, placement = the level's translation inverted** compose to the same world pose, so D12 is decided by what each costs *before* the consumer exists — and nothing applies the chain yet: `Element::set_placement` says so in writing, and Phase 7's regeneration is what will. Under (a) a wall drawn on a 3 m storey renders 3 m low from the moment levels are used, because tessellation reads the solid and not the chain; under (b) the composed transform is the identity, so nothing renders differently today and nothing has to move when Phase 7 lands. (b) is also the honest statement rather than a cancelling trick: the element's local frame *is* model space, and `(0, 0, -e)` is where model space sits measured from the level. D43's stated behaviour falls out — re-elevating from `e` to `e'` shifts the element by exactly `e' - e` — and it is asserted as arithmetic in `crate/src/command/tools/mint.rs`, not as prose. **`model/` is untouched**, which is the other half of why (b) is available: declaring a frame is not moving geometry, which is what `set_placement` already documents. **D12 — the extension is instancing**, the one `Placement`'s own docs name: an element whose geometry is authored in its own frame (200 doors, one solid) differs only in what its placement holds and needs no change here, because this is the rule for tools that author in model space and not a rule about placements in general. **The cost is stated**: an element's placement is not where the element *is*, so a reader wanting that must compose the chain — `crate/src/command/tools/mint.rs#pub fn placement_on` is the one place it is written. |
| D50 | **A swept footprint's `ElementClass` is read from its plan THICKNESS and LENGTH — `2A/P` and `P/2 - 2A/P` — against the sweep: `Slab` when thickness ≥ 2×height, `Wall` when height ≥ 2×thickness AND length ≥ 4×thickness, `Generic` otherwise; `Class=` overrides it** | Taken by `3.3` 2026-08-08, the context rule the Phase 3 checklist has demanded since it was written ("a typed `Wall`/`Slab` element by context"). Measured from area and perimeter rather than from a bounding box because a box is **not invariant under rotation**: a 5 m × 200 mm wall drawn at 45° has a nearly square box and would class as a block, while `2A/P` gives 192 mm whichever way it was drawn. Both are exact for a rectangle (`l × w` gives `lw/(l+w) ≈ w` and `≈ l`), and `length` is positive for every ring by the isoperimetric inequality, so the wall ratio never divides by a negative. **The two rules cannot both hold** — `t ≥ 2h` and `h ≥ 2t` give `t ≥ 4t` — so the order they are tested in decides nothing, which is what stops the rule's meaning from living in an `if`/`else` chain. **`Generic` is a real answer, not a fallback**: a 5 × 4 m block 3 m tall is neither a wall nor a slab, a square-plan prism is a column this rule declines to guess at, and `ElementClass::Generic` is documented as the class for the unclassified precisely so nothing has to invent one. **D12 — this is the seam Phase 7's element types replace**: it is one named function (`crate/src/command/tools/mint.rs#pub fn classify`) taking measurements and returning a class, so swapping a guess for a chosen wall type is one edit, and `Column`/`Beam` — which want a square plan and a horizontal sweep — are additions to that body and to nothing else. The `Class=` override is the user-facing half of the same seam and outranks the heuristic unconditionally; it is not second-guessed, because a user who names a class knows something the shape does not say. |
| D51 | **A stored element colour is `Element::color_override`: non-premultiplied 8-bit RGBA whose components are sRGB-encoded with a LINEAR alpha, and `None` is the absence of an override rather than a stored default** | Taken by `F0a` 2026-08-08. **P5** settled the storage — model-side, per element, bytes not floats, an override channel — and left two things unstated that no consumer can avoid deciding. **(1) What the bytes mean.** Unstated, each consumer guesses: the render mirror (`2.3`) hands the GPU floats through an sRGB *surface*, so a shader value is linear light and a naive `/255.0` would darken every colour, while every source these bytes arrive from — a picker, a hex triple, a DXF true colour — is sRGB. The same file would then round-trip through two different colours depending on who read it. Eight bits is also *why* the encoding is perceptual rather than linear: 8 bits of linear light bands visibly in the shadows, which is what byte colour is sRGB-encoded for everywhere it appears. Alpha is linear because coverage is not a perceptual quantity. **(2) The name.** D20 requires that a stored per-element display value is not *named*, documented or serialized as the final authority, so the accessor is `color_override`, not `color`: Phase 7's resolution over material, layer and override is a **different function with a different name**, so adding it changes no existing call site. `None` stays distinguishable from a stored default for the same reason — only a colour the user actually chose should survive a change of the default the consumer resolves. Invariant 2 does not apply: colour is not geometry, so no f64 kernel value is being narrowed. **The type stays exactly P5's `Option<[u8; 4]>`** and is deliberately not a newtype: the argument for one is real (a bare array cannot carry the encoding this row had to write into a doc comment instead), but `Option<[u8;4]>` is cited by name in `PERSISTENCE.md` §2 and §11, which `F0a` does not own — and invariant 8 says in terms that future-proofing which widens file ownership is a violation with a nicer excuse. **D12 — the extension is Phase 7's layered appearance**; this is one channel of it and its doc says so. |
| D52 | **A right click in the viewport is Enter, and only when the pointer did not travel past a click slop; a right DRAG still orbits** | Taken by `3.7` 2026-08-08, which the brief required to decide this deliberately because accepting a gesture is backwards-compatible and withdrawing one is not (D12). Rhino's convention, and it is *two* rules that are usually quoted as one: the secondary button repeats/ends by click and orbits by drag, and a tool that adopts only the first half takes the button away from the camera. The alternative considered was a dedicated key or a chrome button, and both fail the same way — a CAD user finishing a `Polyline` has one hand on the mouse and reaches for the button under it. **What makes it safe to adopt now** is that it is additive: nothing read button 2 before, `contextmenu` was already suppressed, and the gesture routes to `commandInput("")`, which *is* Enter, so there is one behaviour and not a second copy of it that could drift. **The slop is load-bearing and is the part that is easy to get wrong.** An exact press-equals-release test fails on a mouse that moves a pixel under the force of its own click and on every trackpad, and it fails silently — as an orbit by a hair where the user expected a point. Four CSS pixels, named at `src/lib/components/Viewport.svelte#CLICK_SLOP_PX`; the same test is what lets the LEFT button pick without taking orbit away from it. **D12 — the extension is `2.3`'s selection click and `4.1`'s gumball drag**, which arrive on the same two buttons and must reuse this slop rather than re-deriving one: two disagreeing click thresholds in one canvas is a viewport where picking and dragging mean different things depending on which handler saw the event. |
| D53 | **`claim` REFUSES an owner naming nobody — it does not warn — and `session` RECORDS what it mints in `.aurora/session/<stem>`, so the id survives without an environment variable** | Taken by `TOOL-28` 2026-08-08, which D37 required to settle refuse-vs-flag deliberately and record it. **Refuse, because flag is option (b) re-run.** D37 already rejected "a nudge in `claim`'s output" as a message an agent cannot act on; a warning that still writes `deck-397636` into the owner column leaves the exact defect the row exists to remove, because the damage is not a missing nudge but the *recorded* owner — `mine` cannot find that claim, the duplicate-stem warning cannot fire on it, and stale-claim takeover has nobody to ask. Refusal is affordable only because half two exists: the escape hatch is one command (`session <stem>`), it works for any stem, so nothing is ever unclaimable. Exit 2, checked before the `mkdir`, so a refused claim leaves the board untouched. **Two accepted shapes, deliberately independent.** A vocabulary name, bare or suffixed — D33 keeps the suffix optional, and the migration case (every existing claim, marker and ideas row carries a bare stem) is the common one — *or* anything carrying a minted tag, whatever its stem, because `session` mints for any stem and a `claim` refusing what `session` had just printed would be one tool arguing with another. The vocabulary is therefore a convenience, not a closed set: a seventh name costs one `session seventh` (D12 — the extension named is a vocabulary the user grows, not a rewrite). What is left over is the target: `deck-397636`, `me`, `agent`, `opencode`, `tester`. **The durable half, and what it deliberately does NOT do.** `session` writes the minted id to `.aurora/session/<stem>` — one file per stem, overwritten, so the count is bounded by the vocabulary and no two agents write one path. `claim` with no owner uses it only when exactly ONE session was recorded today; with two or more it refuses and lists them, because five agents share this tree and guessing would attribute one agent's claim to another. Recency is a string compare against the date the id already carries — no `date -d` / `date -j -f`, neither of which is portable to the bash 3.2 floor — so crossing UTC midnight degrades to passing the id explicitly, never to a wrong owner. `$PPID` was measured stable across tool calls (unlike `$$`) and is deliberately NOT keyed on: it is harness-specific, and a shared supervisor would misattribute in silence. The directory carries its own `.gitignore` holding `*`, because the repo `.gitignore` belongs to no row's `files:` column and five agents do not need a permanent untracked path. **Evidence:** the export failure is now measured three times, the third in this row's own session — a variable exported in one tool call read empty in the next, with `env` showing no `AURORA` variable at all. |
| D54 | **Commits go by pathspec — `git commit -m "<id>: …" -- <own files>` — and `git add` leaves the recipe entirely: the commit takes the working-tree content of exactly the named paths and disregards the index** | Settles `IDEA-142`, user choice **(a)** 2026-08-08, over (b) a mkdir commit-lock and (c) status quo. D45's stage-then-commit form breaks on the one index every agent shares, in BOTH directions: between one agent's `git add` and its `git commit` a neighbour's `git add` lands and is swept (measured: 321491f, GATE-1's commit, carried keogram's staged `TOOL-29` files), and an index snapshot staged before a neighbour's commit silently reverts that neighbour at the tip when committed after it (nearly measured the same day: `2.3`'s close-out sat fully staged across another session's commit while this decision was being written). Pathspec commits remove both races by construction — nothing is ever in the index — where (b) merely serialises the window and needs `task.sh` support plus a stale-lock recovery story, which D53's own history prices as days of repair. Two residues, named rather than hidden: two simultaneous `git commit` calls can collide on `index.lock` — benign, retry — and a SHARED file (`PLAN.md`, `SESSIONS.md`, the TSVs) is still committed whole, so a foreign hunk still rides along and D45's "name the sweep or leave it out, silence is not acceptable" still binds for those files. `opencode.json`'s allowlist is unchanged (`git add` stays permitted by config, unused by the recipe). |
| D55 | **Ideas-queue triage passes run ONLY on a Fable-family model, and a pass may promote up to THREE rows, not one** | User-directed 2026-08-08, revising D13's cap; implemented in the ordering session itself (`drapery.20260808-165511-a9c`) at the user's explicit override of one-task-per-session — D33/D34's same-session precedent. The model restriction is enforced the only place it can be, by refusal at the agent: the running model names itself in its own context while `task.sh` cannot see it, so a non-Fable session ordered to run a pass DECLINES and reports, and the order falls to a Fable session. What does not change at three: D14's ordering still binds — cheap outcomes over the whole list first, promotions last, taken in file order among surviving rows that warrant one — each promotion still carries full task-proposal rigor (claimable row, real deps and files, a PLAN.md brief, `lint` clean), a pass still never judges rows its own session raised, and one pass is still one session, ended after the report. The context-residue risk D13 recorded does not vanish at three; the user accepts it for throughput — the queue was measured outliving one-promotion passes (9 open this morning, 6 of them promotable-shaped, drained by 1). If triple-promotion passes start shipping half-checked rows, that evidence belongs here and the cap comes back down. |
| D56 | **D54 gains its one exception: a finishing session runs `git add` on exactly its own new `.aurora/done/<id>` marker, immediately followed by the pathspec commit that names it. Everything else D54 says stands — no other `git add`, never `-A`/`.`/`-u`, never a bare `git commit`** | User-directed 2026-08-08, answering `IDEA-156` as (a) over (b) drop-the-marker. `git commit -- <path>` refuses an untracked pathspec, so D54's recipe as written exited 1 for every finishing agent; the measured responses were rule-breaks with apologies (`9aa7ecd`, `648f71c`) and silently dropping the marker from the pathspec — eight markers sat `??` in one evening, including tasks whose sessions had ended. (b) was refused because the marker is the board's ground truth: claimed/done state deliberately lives in the filesystem, so an uncommitted marker means every clone shows finished work as claimable, and one `git clean -fd` erases completion history. The index races D54 killed cannot reach this path: it is new, content-final, unique to the finishing task, and named by no other agent's pathspec — sweep-into-a-neighbour's-commit requires a bare `git commit`, which stays banned. The one-time sweep of the eight stranded markers rides the commit recording this decision, named there. **Widened once, on 2026-08-09 by `TOOL-58`** (see its section below): the same `git add`, taken over untracked paths at or under the finishing claim's own `files:` column as well, because a row whose whole output is a new file was otherwise told correctly and uselessly that its work is absent from HEAD. The four properties in the sentence above were re-checked for that case one at a time rather than assumed; the argument, and the containment scope, are recorded there. |
| D57 | **The selection set lives in session/app state, not in the `Document`** | User-directed 2026-08-08, answering `IDEA-141` as (a) over (b) document-state. Clicks are not commands: a Document-side set either dirties the one-record-per-command undo ring (`1.2`) or resurrects a stale selection when a snapshot restores, and the CAD convention (Rhino) is that undo never replays selection. `2.3`'s visibility argument does not transfer — Hide/Show ARE commands mutating document state; selecting is the gesture that precedes one. The set keys generational `ObjectId`s and is pruned against the document on every model change, so a restored snapshot cannot leave it pointing at dead or reissued ids (`1.5a` is the reuse evidence). The four Phase-2 selection features (click-replaces/Shift-adds, Delete/SelAll/Hide-selected, outlines, two-way ObjectPanel) remain unfiled by choice; whoever files them reads this row first. |
| D58 | **`PERSISTENCE.md` and `opencode.json` are tracked. What AGENTS.md cites as enforced must be in the repository, and a design record no row owns is still the repo's to keep** | User-directed 2026-08-08, answering `IDEA-153` and `IDEA-155` as commit-both. Both files were untracked since creation: one `git clean -fd` would have destroyed the F-track's only design record (~40 doc-comment citations from `crate/src/persist` point at it), and the push/amend/rebase denial AGENTS.md presents as config-enforced existed only in this working copy. Committed by the triage session the user ordered it of; `opencode.json` was read before committing — permission patterns only, no secrets. Neither file gains an owning row: PERSISTENCE.md stays editable the way PLAN.md is (D32's rule), and opencode.json changes are the user's. |
| D59 | **Finishing commits go through a `task.sh commit` helper that refuses (or drops and reports — `TOOL-55` decides and records which) any SOURCE path a live foreign claim holds; the D56 marker `git add` and `IDEA-157`'s `finished-by:` line move inside it** | Settles `IDEA-163`, user choice **(c)** 2026-08-09, over (a) prose-only and (b) commit-at-done. The evidence that reshaped the options: `.aurora/done/F2` says `finished: 2026-08-08T20:31:44Z` and fe095c8 landed 20:39:37Z — the sweep of `1.4`'s half-written `state.svelte.ts` happened **8 minutes** after `done`, inside a fully compliant ending ritual, and `1.4`'s session (minted 20:37:02Z) had claimed and begun editing the moment F2's marker unblocked the row. So (b) cannot close the window by construction — dependents unblock at the marker, which `done` writes minutes before any commit can land, and no rule was broken so no rule change fixes it. (a) names the correct *behaviour* through the mechanism that measurably fails: prose duties under load are how D35 was violated twice after being written down and how D45's recipe was broken by every finishing agent until D56. (c) is (a) mechanized at the only moment it binds — the helper builds the pathspec from the claim's `files:` plus the coordination files that actually changed, refuses a source path another live claim holds, runs the D56 marker `git add` itself, and writes `finished-by:` when the resolved caller's stem differs from the lock's. The shared docs stay committed whole under D45's name-the-sweep duty — the refusal is for source files only. Caveat named at decision time: a refused path means your finished edits to it ride the neighbour's later commit, an attribution smear in the harmless direction (no half-written HEAD, no wrongly blamed CI), documented by the report line D54 already requires. |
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
        `crate/src/wasm_api.rs#Mirrors of pure types that cross to JS`, converting
        with `From` in both directions. **`crate/tests/purity.rs#const KNOWN:
        [KnownViolation; 0]` is now empty**, which is the acceptance signal: the
        repo has no recorded exception to a non-negotiable invariant. The
        JS-visible surface is unchanged and was *measured*, not assumed — `pkg/`
        was regenerated and the `.d.ts` diff is JSDoc text only, with
         `Perspective = 0` / `Orthographic = 1` and `Top = 0` … `Iso = 6`
         preserved, and `pnpm typecheck` clean. See the Session log.
  - [x] **0.7c `addExtrusion`'s footprint widens to f64** — `wasm_api.rs`,
        `src/lib/aurora/state.svelte.ts`. Done 2026-08-07 (**D30**).
        `crate/src/wasm_api.rs#pub fn add_extrusion` takes `&[f64]`, the
        `f64::from` widening in its `chunks_exact(2)` map is gone, and the
        chrome builds a `Float64Array`. **The module-header exception paragraph
        is deleted in the same edit**, which is half the decision: a header
        documenting an exemption that no longer exists is the next agent's false
        premise. The caller-facing TS signature is unchanged (`number[]`), so
        `src/lib/components/ObjectPanel.svelte` and the seed scene were
        untouched; `pkg/` regenerated to `footprint: Float64Array` and
        `pnpm typecheck` is clean. The last f32 on the way *in* is gone, so
        invariant 2 now holds at the boundary as well as in the kernel.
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
        `crate/src/renderer.rs#primitives::ground_quad` is its live caller —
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
- [x] `src/lib/components/CommandLine.svelte` — docked top (Rhino convention).
      Done 2026-08-08 (`1.3`): the boundary plus a line the user can type into.
      The autocomplete dropdown, ArrowUp history, clickable option chips and
      global keydown focus-on-type were explicitly **out** of that row. Focus-
      on-type shipped with `2.7` (2026-08-10); the other three still have no
      row of their own — they are affordances over `PromptState` and need no
      further Rust.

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
      and `Scene::raycast` is three lines over `pick::raycast`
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
- [ ] Rhino semantics: click replaces, Shift adds, Ctrl removes, empty-click
      deselects; drag L->R = window (enclosed), R->L = crossing — the gesture
      map for that drag is decided (D60): left-drag-on-empty becomes the
      marquee, orbit keeps its existing right-drag home (task `2.12`)
- [ ] Selection outlines via the 0.8 overlay pipeline (task `2.10`)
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

### Phase 3 — Snaps + drawing tools

- [x] `crate/src/snap.rs` — `SnapKind` + `SnapKindSet` bitset; candidates from
      topology (vertices -> End, edge midpoints -> Mid, arc centres -> Cen,
      quadrants -> Quad, tangents -> Tan, plus Perp and Near — **exact**, from
      `Arc`, not sampled off a mesh); rank by Rhino kind-priority then pixel
      distance (End beats Near at equal distance); 10 px tolerance (`3.0`,
      2026-08-07). 45 tests. The pixel scale is taken **per candidate**, not
      once per query — see the Session log for why that is the decision this
      module was most likely to get wrong. `Int` is not built; the room left for
      it is named in the module docs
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
      `wasm_api.rs` is not this directory's to edit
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

### Phase 4 — Gumball

- [x] `crate/src/gumball.rs` — procedural handles (3 arrows, 3 arcs, 3 scale, 3
      planar-move quads), `hit_test`, `drag -> transform` (`4.0`, 2026-08-06)
- [x] Constant screen size via `pixels_per_metre_at` (perspective depends on
      distance to gumball origin; ortho is constant) — the detail most
      implementations get wrong
- [ ] Numeric entry mid-drag, Alt-drag copy (task `4.5`), relocate, align to
      Object/CPlane/World — `relocate` and `align_to` landed with `4.0`, and
      numeric entry has its seam (`Drag::transform` takes a `DragDelta` the
      pointer and the command line both build); what is left is the *UI*, which
      needs the widget drawn first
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

Two curve operations sit *below* this phase and are named here so D12 can cite
them rather than guess (second 2026-08-10 usability evaluation): **Offset** —
a 200 mm wall from a centreline is an offset polyline, today picked point by
point — and **Trim/Extend** for curves. Both are pure 2D curve work over the
segment-intersection predicate (`0.2b`'s home), need no boolean machinery, and
become rows when wall tooling first wants them.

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
duplicate that table here — it drifts. Design notes live in this file, keyed
by the same IDs.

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
`src/lib/aurora/state.svelte.ts#setProjection(projection: Projection)` and
`src/lib/aurora/state.svelte.ts#setStandardView(view: StandardView)`, and
`pnpm typecheck` is **not** in `done`'s gate either, so a JS-facing break is
equally invisible.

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

### 1.2 — undo/redo, and the seam it leaves open (done 2026-08-07)

Ring buffer of coarse `Document` snapshots, one record per *completed* command
(Rhino semantics), so it depends on `0.6` for `Document` and nothing else.

**What landed, and the one place it departs from the brief.** `History` is the
capped ring the row describes, with `crate/src/command/history.rs#pub fn record`
as the hook — but the record is **not** taken inside `Session::finish`, and the
paragraph below that says it should be is wrong. See the session-log entry for
the evidence; the short form is that `finish` runs *before* the caller can act on
`Reply::Completed` on the Enter path, so a snapshot taken there is the document as
it stood before the command did anything. Everything else in this section held:
snapshots not inverses, cancel records nothing, cap drops the oldest, and the
`Document` stayed out of `Session`.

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

> **Corrected 2026-08-07 by `1.2`.** "The single place a command ends" conflates
> the only *producer* of `Reply::Completed` with the only *path* to it.
> `crate/src/command/session.rs#fn input_active` calls `finish` itself when Enter
> arrives at a prompt with no default keyword — how every open-ended tool ends —
> so the caller learns of the completion from `handle`'s return, after `finish`
> has already run. The `session.rs` edit is therefore the doc comment, and the
> call lives at the caller.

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
  be handed in at the `finish` call, not read off session state. *Held, and it is
  why `History` is not a `Session` field either: a `History` owns `Document`s, so
  `Session::new` would have needed one to seed it.*
- **Do not widen the seam into `Reply`.** Adding a history variant would make
  every existing `match` on `Reply` in future tools carry a case that is not
  theirs. `Reply::Completed(id)` already tells the caller everything.
- **`Mode`, `PromptState` and the resolution rules are not `1.2`'s to change**,
  even though it owns the file. Its 42 tests are the contract; if one has to
  change, that is a decision for this log, not a quiet edit.

### 1.2a — the undo ring does not cover the geometry (filed by `1.2`, 2026-08-07)

**The evidence, and it is structural rather than a bug to reproduce.**
`crate/src/model/element.rs#pub const fn solid` returns an `Option<SolidId>` — a
handle into a `Topology`, which `crate/src/wasm_api.rs` owned in a bare `topo:
Topology` field *beside* the `Document` rather than inside it. (That field is
`crate/src/wasm_api.rs#state: Snapshot` since `1.3` wired the app to the ring on
2026-08-08, which is this row's fix arriving at the caller. The old spelling is
quoted rather than re-pointed because this paragraph is `1.2a`'s evidence and
describes the tree as it then stood — the `0.8a` convention for a cited item that
moves.) `1.2`'s ring snapshots the
`Document`, so a restore returns which elements exist and what they reference,
and returns nothing about the B-rep those references point into. Two cases, and
they are not equally bad:

- **Undo of a create leaks.** The solid stays in the `Topology`, unreferenced.
  Garbage, not corruption, and `IDEA-42`'s rootless-orphan sweep is the general
  form of the cleanup.
- **Undo of a delete restores a dead handle.** Once a tool calls
  `crate/src/kernel/topo/topology.rs#pub fn remove_solid` — which `0.4e` shipped —
  the `SolidId` on the restored `Element` resolves to nothing. `0.6`'s own note
  records that a `Topology` lookup returning `None` is the *symptom* of exactly
  this class of confusion, so it will not announce itself as an undo bug.

Neither is reachable today, because nothing wires `Session` and `History` into
`wasm_api` yet — the Phase 1 chrome bullet is still unticked. That is why this is
a row rather than a hotfix: it must land **before** the first drawing tool creates
or deletes a solid through a command, not after.

*Superseded 2026-08-08 and kept as the evidence this row was filed on: `1.3`
wired both, so `App` holds one `Snapshot` and one `History` and the ring is
reachable. The ordering argument above is what makes that safe — this row landed
first, so the caller had one field to hold rather than two to keep in step.*

**What done looks like.** The ring's snapshot unit carries the `Document` *and*
the `Topology`, and `n` create-or-delete commands followed by `n` undos returns
both to their start state and is `PartialEq` to it — the same invariant `1.2`
already pins for the `Document` alone, extended to the pair. A restored
`Element`'s `SolidId` resolves. The type work is entirely inside
`crate/src/command/history.rs`: `crate/src/kernel/topo/topology.rs` already
derives `Clone` and `PartialEq`, and it derives them *for this* — the `0.4`
session-log entry says "Topology is a snapshot unit and `1.2`'s undo ring needs
`Clone` + `PartialEq`". So the row owns one file and needs no foreign one.

**What it must not do:**

- **Do not put the `Topology` in the `Document`.** That is `0.6`'s files, and D8
  deliberately keeps kernel and render state out of the stored model — the `0.5b`
  rejection note in this log turns down a *smaller* version of the same move.
- **Do not reopen `session.rs`.** `1.2` established that the record is taken by
  the caller after it applies its change; widening the snapshot changes what is
  cloned, not who clones it.
- **Do not build a diff.** Coarse snapshots are the decision (`0.6`'s deletion
  cascade); if `Topology` clones prove too heavy, that is a measurement and a new
  row, not a quiet redesign here. `crate/src/kernel/topo/topology.rs#what lets a
  whole document's topology clone in six allocations` is the reason to expect they
  are not.

**The extension it leaves room for (D12):** the snapshot unit is the place every
later undoable-state addition lands — `2.3`'s visibility flag is already argued
into `Document` *because* `1.2` snapshots it, and a selection
set would be the next candidate. Name the type so that adding a third field is a
field, not a reshape.

**Corrected 2026-08-07 (D38, user-directed), and it narrows this row:** this
paragraph named "a `CPlane` stack" as the other candidate, and D38 answers
`IDEA-81` by keeping `Session` state — `cplane` and `last_point` — **outside** the
undo ring altogether. So the snapshot unit widens **once**, here, to carry the
`Topology`; do **not** add a `Session` member and do not shape the type around the
prospect of one. D12 needs an extension named and already on the roadmap, and that
one has just been taken off it — the selection set above is untouched and is
reason enough for the "third field is a field" instruction to stand.

**How it landed (2026-08-08, as `corona.20260807-221628-9e0`).** The unit is
`crate/src/command/history.rs#pub struct Snapshot`, a plain struct of two public
fields — `document` and `topology` — with `Clone`, `Debug`, `Default` and
`PartialEq` derived. It is a **type rather than two parameters** for the reason
D12 asks for: every method on `History` takes or returns exactly one, so the
selection set lands as a third field and no signature moves. It is **owned rather
than a pair of borrows** for a reason D12 does not cover — a caller holding one
`Snapshot` cannot be holding a document and a topology that have drifted apart,
which is the same class of failure as the dead handle, one level up. `Default` is
derived and the fields are public so that
`Snapshot { document, ..Default::default() }` is the documented construction: a
third field must not break the call sites either, and a `new(a, b)` constructor
would have moved the arity problem rather than removed it.

**The row's own test is the failure injection, and it was run.** Reverting `undo`
and `redo` to assign `state.document` alone reddens 5 of the module's 20 tests —
the four added here plus `undo_restores_every_field_not_just_the_elements`, which
was strengthened to assert the topology arenas come back empty. Without that
measurement the four new tests are indistinguishable from four that pass for
reasons unrelated to the fix.

**What the delete test asserts, and why it measures a volume.** After
`remove_element` + `remove_solid` + record + undo, the restored element's handle
must resolve *and* `solid_volume` must answer 8 m³. Resolution alone is too weak:
the arenas recycle slots, so a live slot at the same index proves nothing about
which solid is in it. The create test asserts the mirror image — the solid is
absent afterwards and the whole `Snapshot` is `PartialEq` to the start — which is
what turns "garbage, not corruption" into "no garbage".

**Two obligations handed on, in files this row does not own.** `App` must hold a
`Snapshot` rather than a `document` and a `topo` side by side, and a restore
must be followed by a re-sync of the GPU-side mirror. Both are stated in the
`history.rs` module docs, which is where the wiring agent will be reading.

**`History::DEFAULT_CAPACITY`'s justification was falsified by this row and
rewritten in place.** `1.2` defended 64 with "two arenas of ids and five settings,
not geometry"; the ring now holds 65 copies of the model. The number is unchanged
— it was unmeasured before and is unmeasured now — but the doc states the real
cost and points at `IDEA-83`, which is the row that asks for the measurement.

### 3.0 — object snaps

Depends on `0.4` for topology (candidates must come from real `Vertex`/`Edge`
/`Arc` geometry, not sampled off a mesh) and on `0.7` for
`pixels_per_metre_at`, since ranking is in *pixel* distance. The ranking rule is
Rhino's: snap-kind priority first, then pixel distance, so `End` beats `Near` at
equal distance. The stub at `crate/src/snap.rs` was created by `SETUP-1` and had
no owner until now.

**Landed 2026-08-07 (as `substorm`)**, with seven kinds — `End`, `Mid`, `Center`,
`Quadrant`, `Perpendicular`, `Tangent`, `Near`. The full argument is in the Session
log; the three things to read before touching this file are that candidate
generation is camera-free and ranking is not, that the pixel scale is taken **per
candidate** (deliberately unlike `4.0`), and that strict kind priority is what
makes six of the seven kinds reachable at all rather than a preference.

### 3.0a — one ray-to-segment routine, not two (filed by `3.0`, 2026-08-07)

**The evidence.** `snap.rs`'s `ray_segment_nearest` was a near-copy of
`gumball.rs`'s private `ray_segment_distance`: the same convex-quadratic solve,
the same `denominator = edge_squared - along * along` parallel guard, and the same
three-case boundary fallback. `snap.rs`'s `ray_point_distance` and
`point_segment_nearest` were duplicated the same way, the first
character for character. It was written that way because `3.0` owned one file and
`gumball.rs` belongs to `4.0`; reaching into it would have been an ownership
violation, so the duplication was made and reported instead.

*(Those five anchors were live when this row was filed and are dead now — the row
landed. Per D30 the text is quoted here rather than re-pointed at `pick.rs`,
because these sentences record where the code **was**; the live anchors are in
"How it landed" below.)*

This is the shape `0.1a` already established — `tol.rs` and `cplane.rs` holding the
same "no usable direction" band twice — and the reason it matters here is drift, not
tidiness: both copies feed a *distance* that a pick radius is compared against, so a
correction applied to one and not the other makes the gumball and the snapper
disagree about how far the pointer is from the same segment.

**What done looks like.** The three functions live once, in `crate/src/pick.rs`,
whose own header already calls itself ray/primitive math and which both callers
already depend on. `gumball.rs` and `snap.rs` call them and keep no private copy.
No behaviour changes: `pnpm test:core` passes with every existing assertion in both
modules untouched.

**What it must not do.**

- **Do not collapse the two callers' return types into one.** `Gumball::hit_test`
  wants the closest point *on the segment*, because that is the drawn handle;
  `Snapper`'s `Near` wants the point *on the curve*, and for an `Arc` that is not a
  segment at all. The shared form returns distance **and** point; each caller keeps
  its own use of them. A shared function that returned only a distance would force
  `snap.rs` to re-derive the point and reintroduce the duplication one level down.
- **Do not widen `pick.rs` into a geometry grab-bag.** Three named functions.
  `Aabb` stays where `2.0` put it, and `2.0`'s note on why it lives there rather
  than being shared with `MeshData::bounds` still applies.
- Do not touch `crate/src/kernel/`. These are viewing constructs over a `Ray`, and
  `Ray` is `camera.rs`'s; the kernel's own curve/curve distances are a different
  question with a different owner.

**Ordering.** `2.2` also owns `pick.rs` and gained a dependency on this row when it
was filed, so the consolidation lands before `ray_mesh` is added rather than after.

**How it landed (2026-08-07, as `airglow.20260807-174337-197`).** The three
routines are `crate/src/pick.rs#pub fn ray_point_distance`,
`crate/src/pick.rs#pub fn point_segment_nearest` and
`crate/src/pick.rs#pub fn ray_segment_nearest`. `snap.rs`'s names won, because
`_nearest` is accurate for a pair that returns a point and `_distance` is not.
Bodies moved verbatim: `gumball.rs`'s `ray_segment_distance` was the one that
already returned both quantities, so it is the one that moved, and `snap.rs`'s
call site drops the distance it was never computing.

**`pick.rs` is now proximity as well as intersection, and the module header says
why the new half returns no `Option`.** The four pre-existing entry points are
partial — a ray can miss a triangle. A nearest-point query cannot fail: a
collapsed segment still has a nearest point, it is the point. So `Option` here
would have no case to report and would push an `.expect()` into both callers.
That is a distinction, not an inconsistency, and it is written on the module
rather than left for the next reader to re-derive.

**The return type is `(f64, DVec3)` and not a `SegmentHit` struct.** `pick.rs`'s
own precedent runs the other way — `TriangleHit` and `AabbHit` are structs with
private fields, and `TriangleHit`'s doc gives the reason (a later task adds the
surface normal without breaking every construction site). It was not followed
here, deliberately, on D12's own escape clause: *name the extension you are
leaving room for, and if you cannot, the simpler design wins.* No roadmap row
wants a third quantity from a ray/segment query — `2.2`, the next row on this
file, adds `ray_mesh`, which is triangles — so naming one would have been
speculation. The two quantities are also already a tuple at both call sites and
in `point_segment_nearest`, so a struct on one of the pair and a tuple on the
other would have been the worse asymmetry. If a `t` along the ray is ever wanted,
that is the moment to introduce the struct, and it is a two-call-site change.

**`Aabb` stays in `pick.rs`. Settled deliberately, which is what the row asked
for, and here is the argument rather than the verdict.** `IDEA-49`/`IDEA-95` are
right that the trigger `2.0` named has fired: `Gumball::at_bounds_centre` is a
second consumer. Three reasons it is not enough:

- **`2.0`'s operative clause is about duplication, not location.** It reads
  "moving it is a mechanical change; duplicating it is not" — a statement that
  deferring stays *cheap*, guarding against a second copy. `gumball.rs` imports,
  so the guard held and the move is still mechanical whenever it is wanted.
- **There is no destination.** Every candidate home is another row's file or the
  kernel, and this row is forbidden both. `Aabb` is a world-space f64 viewing box
  with no `Tolerance` and no frame; kernel geometry is tolerance-parameterised
  throughout (invariant 4), so it does not belong there on merit either, not just
  by ownership.
- **The second consumer is evidence the other way.** `at_bounds_centre` places a
  widget at the centre of a *selection's* bounds — picking geometry, used by a
  picking-adjacent module. This row moved three more ray/primitive routines in,
  which makes `pick.rs` more the shared home for viewing-space ray math, not
  less. The reason `Aabb` is recorded on the type itself, in `pick.rs`.

The trigger fires once, so this closes it: reopen on a *third* consumer that is
not picking-adjacent, or on `SETUP-3` splitting the crate, and not before.

**A mutation found a hole both copies had.** Deleting the
`point_segment_nearest(origin, a, b)` candidate from the boundary fallback — the
third of the three feasible-region edges, the one that fires when the segment
lies behind the pointer and the nearest point is interior to it — left the entire
suite green, in `gumball.rs`'s inherited test and everywhere else. It reports the
nearer *endpoint* instead, ~11% too far in the fixture now pinning it, which is
the difference between a handle inside a pick radius and one outside it.
`the_boundary_includes_the_rays_own_origin_against_the_segment` is that fixture,
and it was measured, not guessed: the other two branches were mutation-checked
the same way and already fired. This is the drift argument above arriving early —
the routine was wrong in both places at once, so consolidating first is what made
one fix reach both callers.

**Test bookkeeping.** `ray_segment_distance_is_exact_for_skew_segments` moved
from `gumball.rs` to `pick.rs` with the routine it tests, renamed to match, with
its assertions unchanged; it never belonged to the widget. Four tests were added
around it, all in `pick.rs`, so the net is +4 (666 -> 670 when `done` ran).
`snap.rs` and `gumball.rs` keep no private copy and every assertion in both is
untouched.

### 2.1b — `2.1`'s scene tests are invisible, not merely unexecuted (D39, user-directed 2026-08-07)

**The evidence, and it is worse than `IDEA-114` states.** `IDEA-114` says the
`done` wasm leg "type-checks a test without executing it", and
`crate/src/scene.rs`'s own test module repeats it: "`done`'s wasm32 leg is a
`cargo check`, which does type-check them." **Both are false.** Plain
`cargo check` builds the lib target only; `#[cfg(test)]` is not compiled at all.
Measured 2026-08-07 by injecting `fn deliberate_type_error() -> u32 { "not a
u32" }` into that test module: `cargo check --target wasm32-unknown-unknown`
**and** `pnpm test:core` both passed. The mutation was reverted and the file
verified byte-identical.

So the seven tests are not unexecuted-but-checked. They are invisible, and may
already name items that no longer exist. That false sentence in `scene.rs` is
part of this row: delete it, do not soften it.

**Why the fix is to un-trap them rather than to add a runner.** The tests need no
GPU and the module says so itself — "Nothing here can build a `GpuMesh`: that
needs a `wgpu::Device`." They are pure tests about the *object id space* —
handle stability across removal, dead-handle resolution, dense draw slots, the
53-bit packed handle, the render-origin offset — trapped by `lib.rs` gating
`mod scene` to `wasm32`, not by anything they touch. Buying a headless browser
runner (`IDEA-114` option (b), a dev-dependency and a CI job under D22) to run
tests that need no browser is the wrong trade while **zero** tests in the repo
genuinely require a GPU: `renderer.rs` and `wasm_api.rs` have none.

**What done looks like.**

1. `crate/src/geometry/objects.rs` holds `ObjectStore<M: DrawableMesh>` plus
   `MeshId`, `ObjectId`, `RenderPlacement`, `Object` and `ObjectDesc`, and the
   seven tests, which now run under `pnpm test:core`.
2. `scene.rs` keeps `GpuMesh`, `vertex_layout`, `add_mesh` and
   `impl DrawableMesh for GpuMesh`, and **re-exports every moved name**, so
   `renderer.rs` and `wasm_api.rs` — which this row does not own — change by zero
   lines. `Scene` becomes `type Scene = ObjectStore<GpuMesh>`.
3. A mutation per moved test proves each can still fail.

**Why `geometry/` and not a new top-level module.** `crate/src/geometry/mod.rs`
opens "Platform-independent geometry. Deliberately free of `wgpu`/`wasm-bindgen`
dependencies so it compiles and unit-tests on the host via `cargo test`" — the
exact charter, already written. A new top-level module would need
`crate/src/lib.rs`, which is closed after `SETUP-1` and which `SETUP-3` alone
re-opens; that rule is untouched by this row's override. `model/` was rejected
for the opposite reason: `RenderPlacement` is render state, and **D8** keeps
render state out of the model.

**What it must not do.**

- **Do not edit `crate/src/lib.rs`.** No new top-level module. That is the whole
  reason the home is `geometry/`.
- **Do not touch `renderer.rs` or `wasm_api.rs`.** If the re-exports are right,
  neither needs an edit; if one seems to, the re-export is wrong.
- **Do not add a dependency** and do not build a wasm test runner. That question
  is `IDEA-114`, still `decide`, and this row deliberately does not answer it —
  it *shrinks* it, by leaving `renderer.rs` and `wasm_api.rs` as the only gated
  code and those have no tests to lose.
- Do not widen the tests' subject. Same seven properties; a stub mesh may make
  them **stronger** where they currently admit to being weak (see below), but a
  new property is a new row.

**The extension it leaves room for (D12).** `2.3`'s visibility filter belongs in
`draw_order`, which `scene.rs` already records; putting the walk in a pure module
is what lets `2.3` test that filter at all. `2.2`'s CPU pick geometry is the
same shape and is why this row is ordered ahead of it — `2.2`'s brief puts its
raycast in `pick.rs` *because* of the defect this row removes.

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

**Landed 2026-08-07 (as `australis`), taking the second of the two options
above:** the violation is frozen in `crate/tests/purity.rs#const KNOWN` and
asserted exactly, so the test runs on every `done` rather than being `#[ignore]`d
off. The full argument, the three mutations that prove the gate fires, and the
two deliberate asymmetries in the scanner are in the Session log — read that
before changing the allow-list or adding a second `KNOWN` entry.

### TOOL-11 — scope `done`'s gate to the task's own files (D23, 2026-08-06, done 2026-08-08)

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
6. **`scripts/check_citations.sh` runs on every `done`, unconditionally** — added
   to this row by `0.6a`, 2026-08-07, with the evidence below. It is the one leg
   here that is *not* scoped by `files`, and deliberately: the file it protects is
   `PLAN.md`, which **every** row edits (the session-log duty) and **no** row owns,
   so ownership cannot select it. It is also free by D23's own test — pure
   `awk`/`grep`, no Node, ~0.1 s — so it does not cost a pure-Rust task the
   property item 3 protects.
7. **The `pnpm typecheck` leg of item 2 must run `pnpm build:wasm:dev` first** —
   added to this row by `0.7c`, 2026-08-07, with the evidence below. `svelte-check`
   does not build anything; it reads the *generated* `pkg/*.d.ts` that
   `tsconfig.app.json` includes, so `pnpm typecheck` alone compares the chrome
   against whatever WASM surface happens to be on disk. Item 3 is unaffected: this
   is inside the leg that only fires when the row owns a `.svelte`/`.ts` file.

**Evidence for item 7, measured this session rather than argued.** `0.7c` changed
`crate/src/wasm_api.rs#pub fn add_extrusion` to take `&[f64]` and
`src/lib/aurora/state.svelte.ts` to build a `Float64Array`. Against a stale `pkg/`
those two edits are a **type error** — the old `.d.ts` declares
`addExtrusion(footprint: Float32Array, …)` — so a `done` that ran `pnpm typecheck`
bare would have refused a correct change. The converse is worse and is the reason
this is item 7 rather than a note: a row that changes only the Rust signature
type-checks the *unchanged* chrome against the *old* `.d.ts` and passes, which is
a green leg that compared nothing. Both directions are the same missing step. CI's
`web` job already does it in the right order
(`.github/workflows/ci.yml#Build the WASM package (typecheck needs pkg/*.d.ts)`)
and its comment explains why; `done` needs the same two steps, not one.

**Evidence for item 6, measured rather than argued.** During `0.6a`'s session
`./scripts/task.sh done` printed `tests OK / clippy OK / fmt OK / wasm OK` while
`./scripts/check_citations.sh` was reporting a finding in the same tree:
`0.3b` was mid-flight and its rewrite of `crate/src/kernel/topo/id.rs` had already
removed the line that this file's `IDEA-54` session-log entry cites by anchor — the
finding is reproduced here in prose rather than in citation form, because writing
it as a citation would make this paragraph a second finding. So the gap is not
hypothetical — the first row to exercise D24 against a *rename* found that `done`
cannot see it, and `.github/workflows/ci.yml#run: ./scripts/check_citations.sh` is
the only thing that can, which means the discovery lands on CI after the push
rather than on the agent who caused it. That is precisely the shape of failure
`TOOL-4`'s wasm leg was added to prevent.

**What item 6 must not do:** it must not become a *scoped* leg keyed on whether
the finishing row's `files` are cited by `PLAN.md`. The citing prose and the cited
symbol are in different files by construction, so ownership is the wrong selector
and computing it would reintroduce exactly the blind spot. Run it always or not at
all.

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

**As built (2026-08-08).** Seven legs, in cost order: `tests`, `clippy`, `fmt`,
`wasm`, `citations`, then `shellcheck` + `selftest`, then `pkg` + `typecheck`.
Selection reads `files:` through `scripts/task.sh#owned_shell_scripts` and
`scripts/task.sh#row_owns_web_input`, both of which resolve a declared
**directory** as well as a file — the same containment rule `overlaps()` applies,
so a future row owning `scripts` is gated rather than exempt.

Four decisions the brief left open:

- **`pnpm install` is refused, not run.** Item 2 needs `node_modules`, but a gate
  that fetches packages on an agent's behalf is the shape D22 exists to prevent,
  three-day quarantine or not. An absent `node_modules` is a missing prerequisite
  and takes the item-4 path like any other.
- **A declared script that is not on disk refuses too.** Checking only the
  scripts that happen to exist is item 4's silent skip one level down: a row
  whose `files:` column has drifted would gate on its neighbours and report OK.
- **The install command is chosen from the package manager actually present** —
  `brew`, `apt-get`, `pacman`, `dnf` — because the brief's two examples name
  neither of the two systems this repo has run on. Never npm, and the refusal
  cites D22 so the reader can check why.
- **The closing message reports, and does not rule.** It prints the *unticked
  checkbox* line and/or the row's own `###` heading line, whichever PLAN.md
  actually has, with line numbers. Most rows have only a heading; `2.2` has both;
  a row with neither is told so rather than sent looking.

**A missing tool is provable in only one direction per machine**, so
`task_selftest.sh` asserts both and skips the one it cannot run: with shellcheck
present the legs are exercised for real (clean script passes, unclean refuses,
red suite refuses), without it the refusal-not-skip path is. CI has shellcheck;
agent machines mostly do not. Neither direction is ever silently untested.

**One trap, met while writing this row:** a comment line that *opens* with
`# shellcheck` is parsed as a directive, so an ordinary wrapped sentence became
SC1073/SC1072 — an error, in the file that implements the check. Keep the word
mid-line.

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

1. It closes the `cfg`-gated hole **structurally**, which is the half `0.7b` could
   not do. The hole was never hypothetical — `crate/src/camera.rs#pub enum
   Projection` reached `wasm_bindgen` under `cfg_attr(target_arch)`, invisible to
   every leg of `done` — but that instance is gone (D29) and
   `crate/tests/purity.rs` now watches for the next one by reading source text.
   A manifest that cannot name `wasm-bindgen` makes the class *unwritable* rather
   than *detected*, which is a different and stronger claim; see `TOOL-12`.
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

**One correction to the paragraph above, from `TOOL-12` itself, 2026-08-07.**
`TOOL-12` catches the violation *class*; it was explicitly forbidden from fixing
the *instance*, and it did not. `camera.rs`'s two `cfg_attr` lines are now frozen
in `crate/tests/purity.rs#const KNOWN`, and **this is the only row that owns
`crate/src/camera.rs`** — `0.7` is done. So releasing this row on the reasoning
above leaves the instance with no owner at all: the invariant and the code still
disagree, permanently, with a green suite and a standing exception explaining
why. That is a *quieter* version of the state this row was filed to end, not an
exit from it. Releasing is therefore legitimate only once **the `camera.rs`
decision above — (a) the `session.rs`-style mirror, or (b) an `AGENTS.md`
amendment — has been made and executed by some row**, whether that is this one or
a smaller one carved out of it. If you release, say in the session log which row
you are leaving `KNOWN`'s entry to. Nothing else in the repo will ask.

### 4.1 — draw the gumball and wire it up (filed by `4.0`, 2026-08-06, done 2026-08-08)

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

#### What shipped (2026-08-08), and the three things it could not have

The plumbing is as the brief asked: `crate/src/wasm_api.rs#fn draw_gumball` takes
one screen scale from `Gumball::world_per_pixel`, passes it whole to `shapes`,
converts every point with `RenderOrigin::to_render` on the way to the overlay,
and draws nothing at all when the scale is `None`. `HandleShape::region` is not
filled — the overlay is a `LineList` pipeline, and the region's outline is
already in `strokes` for exactly that reason — so the region is what the *hit
test* uses and the square the user sees is its outline. The pointer path is four
exports: `gumballHitTest`, `gumballDragBegin`, `gumballDragTo`, `gumballDragEnd`,
with the hit test's radius still `4.0`'s `DEFAULT_PICK_RADIUS_PX`, converted by
`hit_test` and not reinterpreted here.

Three things the brief assumed existed did not, and each is recorded because the
next Phase 4 row inherits it:

1. **There was no selection anywhere in the crate.** `2.3` gave the *document*
   visibility and stopped there. So this row minted the smallest thing a widget
   can hang on: `App::selection` is one `ObjectId`, set by a click while the
   session is `Idle` (`crate/src/wasm_api.rs#fn click`) and cleared by a click on
   nothing. That click is `2.2`'s **first** caller — `Scene::raycast` had none —
   and it exposed a wrong doc there: the method claimed its ray was "the space
   `OrbitCamera::ray_from_ndc` produces", but the camera is model-space and the
   store is render-space, so the ray needs `to_render` first
   (`crate/src/scene.rs#pub fn raycast`, corrected). A set — `SelAll`, shift-click,
   window select — arrives as a new export rather than a changed one (D12).
2. **An object's placement had no setter**, so nothing in the three files the row
   claimed could move an object at all. `geometry/objects.rs` was co-declared for
   it (D31, user-directed 2026-08-08): `ObjectStore::set_object_placement` and
   `RenderPlacement::for_render_mesh`, both host-tested. The second is the one
   with a trap in it — `from_model` is for a mesh authored about the *model*
   origin (the ground quad), while a tessellated solid has already had the offset
   subtracted, so a model transform on one is `T(-o)·M·T(+o)`. Use the wrong
   constructor and it draws perfectly at a zero render origin and one whole
   offset out at any other.
3. **A drag moves what is drawn, picked and framed — and nothing else.**
   `DocumentSolid::transform` is a model-space `DAffine3` the app holds, narrowed
   to the object's `RenderPlacement` by
   `crate/src/wasm_api.rs#fn solid_placement` (one derivation, read by both the
   shaded draw and the wireframe). It is **not** in the document: a save does not
   carry it, an object snap still snaps where the solid was authored, and undo
   does not step it. That is not an oversight — there is nowhere to write a model
   move yet. `Topology` has no transform operation, and `Element::set_placement`
   documents itself as *declaring a frame* rather than moving geometry, with no
   consumer before Phase 7; it is also a rigid motion, so a scale drag could not
   go there either. Closing it is a kernel row (`4.3` below), with this file as
   its caller. **Superseded 2026-08-09**: `4.3` landed
   `crate/src/kernel/ops/transform.rs#pub fn transform_solid`, and the paragraph
   above now describes only what happens *within* one gesture — the placement is
   the preview, and pointer-up moves the solid's own coordinates.

**What is still not reachable with a mouse.** The drag entry points have no
caller: `src/lib/components/Viewport.svelte` decides on `pointerdown` whether a
press orbits, and it is not this row's file — the same seam `3.4` and `F4b`
crossed for their own phases. `4.2` below is that row, and it is small: ask
`gumballDragBegin` first, and orbit only when it says no. Until it lands the
widget draws, highlights under the cursor and hit-tests, and the drag is
API-only.

### 4.2 — the gumball reaches the viewport (filed by `4.1`, 2026-08-08) — done 2026-08-09

**Re-chained 2026-08-09, user-ordered (usability evaluation, `1.6`'s
session).** Deps were `4.1,3.9,F5b`; now `4.1,3.9`, with `F5b` taking a dep
on this row instead — same ordering over the shared `state.svelte.ts`, opposite
direction. The old position queued the app's most misleading behaviour (a
handle drag orbits the camera) behind DXF-menu wiring and zoom-extents; the
evaluation ranked that its #2 risk, and nothing in this row's code depends on
either of those. Chain is now `3.9 -> {2.4, 4.2} -> F5b -> 4.3 -> 2.6`.

**The evidence.** `4.1` exported `gumballDragBegin` / `gumballDragTo` /
`gumballDragEnd` and **nothing calls them**.
`src/lib/components/Viewport.svelte#function onPointerDown` opens a camera
gesture on every press — `dragMode = modeFor(event)` — so a press on an arrow
orbits the model, and there is no way for the core to be asked first. The widget
is therefore drawn, highlighted and grabbable-in-principle, with no mouse able to
grab it: `4.0`'s "complete and invisible" one layer up.

**What done looks like.** Pressing on a handle and dragging moves the object;
releasing leaves it there; pressing anywhere else orbits or pans exactly as it
does now; a right drag still orbits (D52).

**What it must not do.**

- **Ask once, on the press.** `gumballDragBegin` reports whether it took the
  press, and that answer decides the gesture. Hit testing on every move to
  decide "am I still over the handle" is the bug this shape prevents — a fast
  drag leaves the pointer off the handle it grabbed.
- **No geometry, no hit testing and no drag math in TypeScript** (invariant 6,
  D1). The four exports are the whole surface; the handle's identity comes back
  from `gumballHitTest` if a cursor or a status readout wants it.
- **Reuse `CLICK_SLOP_PX`, do not re-derive one.** D52 settled that the slop is
  what tells a click from a drag, and named this row as the extension that must
  share it. Two thresholds in one canvas is a viewport where picking and
  dragging disagree.
- **`pointercancel` ends the drag** through `gumballDragEnd`, like the camera
  path's `endDrag(event, false)`: a gesture the OS takes away must not leave a
  drag live, and the export is idempotent so calling it twice is safe.
- Selection already works through `pointerClick` and needs nothing here.

**A stale comment to fix while in the file.**
`src/lib/components/Viewport.svelte#function onPointerMove` says the core "skips
the whole query unless a command is asking for a point". Since `4.1` a hover
also hit-tests the gumball, which is cheap and bounded but no longer nothing.

### 4.3 — a rigid transform of a `Solid`, and the drag becomes a model edit (filed by `4.1`, 2026-08-08) — done 2026-08-09

**The evidence.** `4.1`'s drag moves `crate/src/wasm_api.rs#fn solid_placement`'s
input — a model-space `DAffine3` the app holds per solid — so what moves is what
is **drawn, picked and framed**, and nothing else. A save writes the `Document`
and the `Topology`, where the solid still has its authored coordinates; an object
snap reads those same vertices, so a wall dragged 5 m still snaps where it was
drawn; and undo holds `Snapshot`s, which this is not in. The reason is that there
is nowhere to write a model move: `crate/src/kernel/topo/topology.rs` has no
transform operation at all, and `crate/src/model/element.rs#pub fn set_placement`
says in its own doc that it does not move geometry and has no consumer before
Phase 7 — and it is a rigid motion, so a scale drag could not go there either.

**What done looks like.** Dragging an object and saving reopens with the object
where it was left; an object snap snaps to where it now is; Ctrl+Z puts it back.
The kernel gains one operation — a `Solid` transformed by a `DAffine3`, with
every vertex, every `Curve` and every `Surface` carrier transformed together —
and `validate_solid` reports the same (empty) defect list afterwards, with
`solid_volume` scaled by exactly `det`.

**What it must not do.**

- **Do not transform vertices and leave carriers behind.** A `Face` carries a
  `Surface::Plane` and an `Edge` a `Curve`; moving the points alone leaves a
  solid whose faces validate against the planes they no longer lie in, which
  `validate.rs` will report and which is worse than not moving at all.
- **Names survive.** A moved solid is the same solid: `PersistentName` is
  derivation-based (`0.3`) and a rigid motion derives nothing, so no name may be
  reminted.
- **Refuse a singular transform** rather than collapsing a solid into a plane —
  `4.0` already clamps a scale drag to `MIN_SCALE_FACTOR` for this reason, so the
  kernel's refusal is a second line of defence and not the only one.
- **Take the undo record through the one caller that exists** (D48): `1.3`
  recorded that `ToolRunner` is the sole caller of `History::record`, so this row
  either commits the drag through the runner (a `Move` the gumball answers, which
  also gives numeric entry a home) or states in writing why a drag is not a
  command. It must not add a second `record` call site.
- The app-side `DocumentSolid::transform` is what this **replaces**: once the
  model holds the move, the drag applies the transform to the solid and the
  per-solid placement goes back to the identity. Leaving both is two records of
  one fact.

**The extension it leaves room for (D12).** Alt-drag copy is the same transform
applied to a *duplicated* solid, and numeric entry mid-drag is `Drag::transform`
fed a `DragDelta` the command line built — both are callers of this operation, so
it takes a `DAffine3` and a `SolidId` and returns a new solid or transforms in
place, never a "move by dx" convenience that the two would then diverge over.

#### What shipped (2026-08-09)

`crate/src/kernel/ops/transform.rs#pub fn transform_solid` takes a `SolidId` and a
`DAffine3` and **replaces** the solid with its image, returning the new handle;
`crate/src/wasm_api.rs#fn end_gumball_drag` is its one caller today. A drag now
saves, snaps and undoes: `pnpm test:core` is 1257 tests, 12 of them this row's.

**It rebuilds and removes rather than mutating in place, and the handle changes.**
Two reasons, the second the one that decides it. `Topology` publishes no mutable
access to its arenas — the builders are the only way in and they issue new
handles — and, more importantly, **entities are shared**: `0.4e`'s mark-and-sweep
deletion exists precisely because two solids may reference one face, and moving a
shared vertex in place would drag a neighbour's geometry across the model with
it. Building the image fresh and letting
`crate/src/kernel/topo/topology.rs#pub fn remove_solid` keep whatever another root
still reaches gives the only correct answer: the moved solid takes its own
copies, the neighbour keeps the originals. A test pins that.

**Nothing is built until everything is checked**, which is `0.4b`'s rule for
`0.4b`'s reason — a generational arena has no rollback, so the only way to keep a
failed operation invisible is to fail before starting. Every tolerant comparison
happens while building a `Plan` that borrows the topology immutably; the build
that follows only calls builders. `a_refused_transform_changes_nothing` asserts
the whole `Topology` is unchanged with `PartialEq` for five separate refusals.

**Refused: singular, mirrored, and an arc under anything but a similarity.** The
singularity test is **dimensionless** — `|det|` over the product of the column
lengths, `1` for an orthogonal frame and `0` for a collapsed one — because a
determinant is in cubic metres and comparing one against a tolerance in metres
would make the check's strictness depend on the model's unit choice; the same
reasoning is already written out in `crate/src/kernel/geom/arc.rs#fn
similarity_scale`. It is computed on the matrix divided by its largest element,
because the literal quotient overflows where the answer does not (three columns
of length `1e308` are perfectly invertible, and `DVec3::length` alone overflows
there). **Mirrors are reserved, not unsupported**: a mirror maps a solid to a
solid but reverses orientation, so every face sense and loop traversal would have
to flip or the shell encloses negative volume — accepting an input later is
backwards-compatible, changing what an accepted input means is not (invariant 8).

**Pcurves are copied verbatim, and that is a property of `Plane` rather than an
assumption.** `transform_by` maps the origin as a point and both axes as vectors,
so `T(P.subs(u, v)) == P'.subs(u, v)` for every affine: the transformed plane
assigns the same `(u, v)` to the image of the point the original assigned it to.
`a_plane_transform_preserves_its_parameterisation` pins that identity, so the
first surface whose parameterisation is *not* affine-natural fails a test rather
than silently mis-tracing a pcurve.

**Why a drag is not a command** — the alternative D48 asked this row to answer in
writing. A `pointermove` is not an edit: the event fires tens of times a second,
and a `Move` tool answered per step would re-tessellate the solid, mint a fresh
`SolidId` and take an undo record *per frame*, so one gesture would cost a
hundred Ctrl+Zs. A command is also a dialogue — it can be asked questions,
refused, and finished — and a gesture is none of those; there is nothing to ask
between pointer-down and pointer-up. So the gesture is **previewed** through the
object's `RenderPlacement` exactly as `App::preview` shows a half-drawn shape,
and the whole of it becomes one model edit and one `History::push` when the
pointer is released. That is `History::push`'s own documented case ("a change
that is not a command completing — a gumball drag"), and `History::record` still
has exactly one call site, in `crate/src/command/tools/runner.rs`. Numeric entry
mid-drag arrives as a `DragDelta` fed to the same commit, not as a second path.

**`DocumentSolid::transform` survives as the preview and only as the preview** —
identity at rest, before a drag, between drags and immediately after one. That is
one record of one fact at every instant: while the gesture runs it is the only
place the move exists, and the moment it stops the topology is. The corollary is
that **every path that abandons a gesture must reset it**, or the object stands
where no part of the document agrees; they all go through
`crate/src/wasm_api.rs#fn cancel_drag`, which `App::select` and `App::rewind` both
call. An undo taken mid-drag discards the gesture rather than refusing the undo:
a drag is a gesture, not a dialogue, so letting go of the button is not an answer
the user owes anyone.

**A rollback `Snapshot` guards the one window that could lose geometry.** The
kernel op removes the source, so a failure between it and `Element::set_solid`
would leave an element pointing at a dead handle — geometry that silently
vanishes. `end_gumball_drag` clones the state first and restores it on any
refusal, which costs the clone `History::push` was about to make anyway.

**Two seams left, both filed.** The chrome half went into `2.6`'s brief, which
already owns `src/lib/aurora/state.svelte.ts` and depends on this row:
`gumballDragEnd` still says in its own comment that a drag is not a model change
and deliberately skips `#afterModelChange`, so the object panel's extents and the
dirty flag do not refresh after a drag — the export now answers `true` when it
took a record, which is the hook that fix needs, and a drag also re-seats the
selection to a new `ObjectId`. The kernel half is `0.4n` below.

### 0.4n — `Curve` and `Surface` gain `try_transform` (filed by `4.3`, 2026-08-09)

**The evidence.** `crate/src/kernel/ops/transform.rs#fn transform_curve` and
`#fn transform_surface` match on `Curve`'s and `Surface`'s variants from outside
`crate/src/kernel/topo/carrier.rs`, whose own header says matching there "is
possible but should be rare … code that matches will need a new arm every time
the roadmap above lands". `4.3` had no choice — it did not own `carrier.rs` —
but the roadmap that header names is concrete: NURBS curves and surfaces, a
cylindrical `Surface` for Phase 6 openings, a 2D arc `PCurve`, and ellipses. Each
of those is a variant this match will not have an arm for.

**What done looks like.** `Curve::try_transform(&self, DAffine3, &Tolerance) ->
Option<Self>` and the same on `Surface`, beside the variants they dispatch over,
with `transform.rs`'s two private helpers deleted in favour of calls to them. A
new variant then fails to compile in one place instead of silently taking a
wrong arm, and the second caller (`4.3`'s D12 room: alt-drag copy, and a mirror
once orientation reversal exists) writes no third match.

**What it must not do.**

- **Keep the fallibility where it is.** `Line3` and `Plane` are total under any
  invertible affine and `Arc` is not — a circle under a shear is an ellipse — so
  the *enum's* method is fallible even though one arm never fails. Do not make
  `Surface::try_transform` infallible to match today's single variant: a
  cylinder under a non-uniform scale is exactly the case that changes it, and
  widening a return type later breaks every caller.
- **Do not implement `Transformed<DAffine3>` for the enums.** That trait has no
  failure channel, which is precisely why `Arc` does not implement it and says
  so in its own doc.
- **Do not touch `4.3`'s refusal policy** — singular, mirrored, degenerate — or
  its `TransformError` variants beyond re-pointing `UnrepresentableCurve` at the
  new call. This row moves a `match`; it decides nothing.

**The extension it leaves room for (D12).** A `PCurve` arm. `4.3` copies pcurves
verbatim and pins the reason with a test (a plane's parameterisation commutes
with any affine); the first surface for which that fails needs a
`PCurve::try_transform` beside these two, and it belongs in the same module for
the same reason.

### 2.1 — stable object handles (promoted from `IDEA-1`, 2026-08-05)

`Scene::add_object` returns `self.objects.len() - 1` (`crate/src/geometry/objects.rs#fn add_object`) and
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
a five-line change.** `renderer.rs` wrote per-object uniforms at
`(i + FIRST_OBJECT_SLOT) * object_stride` from a `scene.objects.iter().enumerate()`,
and walked the same dense index a second time to draw. (Both lines were deleted
by `2.1` on 2026-08-07 and are quoted, not cited, for that reason — see the
resolution below for what replaced them.) An arena's `iter()` is *sparse* — after
one removal the slot indices have holes — so the dense GPU offset can no longer
be the arena index. Whoever takes this must decide explicitly between compacting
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

#### Resolved 2026-08-07 — the four decisions this row was told to make

**1. The uniform slot is a position in one walk, not a handle — compaction, not
holes.** `crate/src/geometry/objects.rs#pub fn draw_order` is the single sparse-to-dense
walk, and the slot an object gets is its ordinal in it plus `FIRST_OBJECT_SLOT`.
Holes were rejected on the ground the row itself names: the buffer would size to
the largest id ever issued rather than to the live object count, and a scene that
churned would grow without bound while drawing three boxes. Compaction costs a
uniform rewrite per object per frame, which is what already happened.

The part worth reading twice is *why it is one iterator and not two loops that
agree*. `Arena::iter` is deterministic, so two independent walks would in fact
produce the same order today — and that is exactly the trap, because the failure
only appears when somebody adds a filter to one of them, which is `2.3`'s next
move. `draw_order` also yields the `&GpuMesh`, so neither loop can re-resolve a
handle and neither can `continue` on a lookup the other did not. `Scene::bounds`
reads it too, which is the third consumer `2.3`'s section lists.

**2. `Object::transform` was render space, and is now `RenderPlacement` — said
in the type, as `GATE` asked.** `crate/src/geometry/objects.rs#pub struct RenderPlacement`
wraps the `DMat4` and has exactly two constructors: `IDENTITY`, for a mesh whose
vertices already carry the offset (everything `tess.rs` emits, which is every
object today), and `from_model`, which is the only place the *sign* of the offset
is written. `renderer.rs`'s ground quad — the one non-identity placement in a
frame — now goes through `from_model` rather than spelling `translate(-offset)`
inline, so the worked example and the rule are the same code.

This does not pre-empt `0.7a`. `0.7a` moves the *camera* half of the fold into
`Globals::new`; placements are the other half and stay here. If `0.7a` ends up
wanting the offset out of placements too, `RenderPlacement` is where that change
is visible instead of being a silent change of meaning in a `DMat4`.

**3. `Scene` got the replace/remove API, and the rebuild stopped destroying
objects.** `clear_meshes` drops every `GpuMesh` and touches no object;
`set_object_mesh` re-points a survivor at its new upload; `remove_object` deletes
one; `clear` drops both arenas. `App::sync_scene` now loops over *solids lacking
a drawable object*, which is one loop for the two jobs it had — appending a new
solid and rebuilding after the origin moves. **That is what makes an `ObjectId`
survive a rebuild by construction**: the row's amendment asked for stability
across the rebuild, not merely across a `remove`, and rebuilding meshes while
leaving objects alone is the form of it that does not depend on `sync_scene`
walking a list in order. `DocumentSolid` stores the `ObjectId`, so the
correspondence is recorded rather than positional.

Between `clear_meshes` and the re-upload an object's `MeshId` is dead. That state
is legitimate and reachable by a frame, so `draw_order` skips such objects and
`object_is_drawable` reports them: a frame landing mid-rebuild draws fewer
objects rather than dereferencing a dead handle. It is also the loop's own
termination condition, which is why it is a predicate and not an assertion.

**4. The JavaScript boundary: an `EntityId` does not fit in a `number`, so the
handle is packed and the residue fails closed.** **Superseded by `2.1a`
(2026-08-08), which deleted the packing entirely — this records what `2.1`
shipped and why, because the reasoning is what `2.1a` acted on.** `addBox` /
`addExtrusion` / `addPrism` used to return `scene.objects.len() - 1`. `2.1` made
them return the `ObjectId`, packed by a `to_bits` (since deleted) into the 53
bits an f64 carries exactly: the full 32-bit slot index, and 21 bits of
generation. `Option<f64>` rather than `Option<usize>` — the same
`number | undefined` in TypeScript, and it is what this module's own header
already demanded of every other scalar (`D30`).

**There is no total lossless encoding**, and pretending otherwise is the trap
here: `EntityId` is 64 bits and a JS integer is 53, so *something* has to give.
The choice is between silently rounding — which reissues one object's id for
another, the exact aliasing generations exist to prevent — and refusing. It
refused: `to_bits` returned `None` above the cap, and `add_solid` logged and
reported a failed creation. Reaching it needed one slot freed 2^21 times, i.e.
two million delete/recreate cycles landing on the same slot in a session.

The alternative, an opaque handle, is strictly better and was **not** available
to this row: it changes the TypeScript return type of all three functions, so it
needs `src/lib/aurora/state.svelte.ts`, which `2.1` does not own. Filed rather
than smuggled, as `2.1a` — which took the third option neither row had named,
carrying the two fields instead of any encoding of them, and so deleted the cap
rather than moving it.

**What is not tested, and it is not a small caveat.** `lib.rs` gates `scene.rs`
to `wasm32`, so `pnpm test:core` never compiles it and the repo has no wasm test
runner — `done`'s wasm32 leg is a `cargo check`. The six tests in
`crate/src/scene.rs` state the definition of done above and are **type-checked
and never executed**. The invariants they rest on are `Arena`'s and *are*
host-tested in `model/store.rs`; what is unverified is that `Scene` uses the
arena the way these tests say. `TOOL-2` and `TOOL-18` are both this repo's
precedent for a guard that has never failed being no guard, so it is on the idea
queue rather than written off in a session log. It is an *idea* and not a row
because every fix needs a decision no agent may take alone: a `wasm-bindgen-test`
dev-dependency and a headless runner in CI, or `SETUP-3`'s crate split arriving
early enough to give the pure id types a pure home. Naming which is the user's,
and `TOOL-6` is the precedent for how such a dependency gets recorded.

### 2.1a — the object id crosses as a handle, not a packed number (filed by `2.1`, 2026-08-07) done 2026-08-08

**The evidence is arithmetic, and it is why this is a row rather than a
preference.** `EntityId` is two `u32`s. A JavaScript `number` is an f64, which
represents integers exactly to 2^53 and *silently rounds* above it. 64 into 53
does not go, so **no total lossless encoding of an `ObjectId` as a `number`
exists** — this is not a shortcut `2.1` took, it is a proof that the shortcut was
forced. `2.1`'s `to_bits` therefore spent all 53 bits (the full 32-bit slot
index, 21 bits of generation) and returned `None` above that; a `js_object_id`
in `wasm_api.rs` logged, and `add_solid` reported the creation as failed. A user
would see "degenerate input" for a shape that is perfectly good. **Both items
are gone as of this row** — see "What shipped" below — so neither is cited by
anchor here any more.

That path needs one arena slot freed 2^21 times — two million delete/recreate
cycles landing on the same slot in one session — so it is not urgent. It is also
not honest to leave, because the failure it *replaces* is worse: rounding two
handles onto one number reissues one object's id for another, which is precisely
the aliasing that generations exist to prevent.

**Why `2.1` did not do it.** An annotated `#[wasm_bindgen]` type changes the
TypeScript return type of `addBox`, `addExtrusion` and `addPrism`. That reaches
`src/lib/aurora/state.svelte.ts`, whose `#record` takes `number | undefined`, and
`src/lib/components/ObjectPanel.svelte`, which keys its `{#each}` on `object.id`.
`2.1` owns neither. This is the same shape as `0.7` leaving `addExtrusion`'s
`&[f32]` footprint for `GATE` (and `D30`, eventually) rather than reaching into a
file it did not declare.

**What done looks like.** The three functions return a handle whose identity is
complete — two distinct `ObjectId`s are two distinct JS values, at every
generation an arena can issue — and `to_bits`'s cap and its `None` arm are
**deleted**, not raised. `wasm_api.rs` already documents the mirror pattern for
exactly this (`D29`, `Projection` / `StandardView`), so the boundary type is a
mirror and `scene::ObjectId` stays plain Rust.

**Decide and record: a `#[wasm_bindgen]` class, or a plain `{index, generation}`
object.** They are not equivalent and the difference is a leak. A wasm-bindgen
class instance is a pointer into linear memory with a `free()`; an id parked in a
reactive Svelte list lives as long as the list does, and `ObjectPanel` keys an
`{#each}` on it. A plain object needs no `free`, keys fine, and compares by
identity rather than by value — which is its own trap for a `Set` of selected
ids. Whichever is chosen, say why here.

**What it must not do.** Not widen into selection: `2.2` returns hits and `2.3`
owns visibility, and a row that starts exporting a selection API has left its
brief. Not weaken `crate/tests/purity.rs`'s f32 scan — that is `TOOL-23`'s
invariant and this row inherits the file only to move a *join-detection* marker
(`add_box`'s joined signature currently has to end `-> Option<f64>`), and
`TOOL-12`'s invariant-1 half of that file is untouched. Not add a dependency.

**Room left (D12):** whatever crosses here is what a `Delete` command, a
selection set and `2.3`'s `Hide`/`Show` all send *back* across the boundary, and
none of those exist yet. So the boundary type must be usable as an **argument**,
not only as a return value — a shape that can only be produced by Rust and never
parsed from JS would need a second type the first time the chrome asks to hide
something.

**There is a fourth caller now, not three** (added by `GATE-1`, 2026-08-08).
`wasm_api.rs` exports `seed()`, which builds the starter scene and returns
`Vec<f64>` — the same `to_bits` packing, once per object, because the three
`add_*` methods it drives are where the ids come from. It is the *plural* case
this row has not had to think about: the handle type must survive being returned
as a **list**, which a `#[wasm_bindgen]` class makes noticeably worse (three
pointer wrappers with three `free()`s, handed straight into a reactive Svelte
list at first load) and a plain `{index, generation}` object does not. On the
chrome side the call site is `seedExampleScene`, which pairs the returned ids
positionally with `SEED_OBJECTS` and passes each to `#record` — so it changes
with `#record`'s signature and needs nothing else. Both files are already in
this row's `files` list.

**What shipped (2026-08-08). The decision is the plain `{index, generation}`
object, and it is not a `#[wasm_bindgen]` class.** `crate/src/wasm_api.rs#pub type ObjectHandle`
is an *imported* type carrying a hand-written `typescript_custom_section`
interface, built by `crate/src/wasm_api.rs#fn set_u32` over `js_sys::Object` —
already a dependency, so nothing was added. Three reasons, in ascending weight:

1. **Lifetime.** Every handle this boundary produces goes straight into
   `state.svelte.ts`'s reactive `objects` list and lives as long as the list.
   A class instance is a pointer into wasm linear memory with a `free()` owed;
   `seed()` would hand over three of them before the user has done anything.
2. **A class is *moved* when passed back by value**, which neuters the JS
   wrapper — so the obvious next call, `hide(handle)`, would consume the
   caller's copy. That is the `D12` room this row was told to leave, and the
   class spends it.
3. **A plain object parses.** The chrome can author `{index: 3, generation: 1}`
   itself, so the type is usable as an argument the moment something wants one.
   No `ObjectId::from_parts` was written, because nothing calls it yet
   (`EntityId::new` is public, so it is one additive `pub const fn` for `2.3` or
   `Delete`).

**The cap is gone rather than raised**, which is the row: `to_bits` and its
`GENERATION_BITS` are deleted, and `crate/src/geometry/objects.rs#pub const fn index` /
`crate/src/geometry/objects.rs#pub const fn generation` replace them. Both are total, so
`Option::None` out of `add_solid` now means one thing only — the solid was not
built. `2.1`'s packing test became
`crate/src/geometry/objects.rs#fn the_handle_parts_are_total_and_injective`, which pins the
opposite property: the pairs are total and injective, with the first
generation the packing used to refuse (2^21) as a fixture.

**The identity trap is real and is answered in the chrome.** A plain object
compares by reference in JavaScript, so two handles naming one object are `!==`
and a `Set` of them de-duplicates nothing — a class has exactly the same
problem, so this is not a difference between the options. The canonical form is
`src/lib/aurora/state.svelte.ts#export function objectKey`, and
`ObjectPanel.svelte` keys its `{#each}` on that string rather than on the
handle.

**File ownership was widened, on the user's instruction (2026-08-08).** The row
declared four files but its own definition of done required deleting `to_bits`,
which lives in `crate/src/geometry/objects.rs` — `ObjectId`'s inner `EntityId`
is private to that module, so no accessor existed for `wasm_api.rs` to read a
handle's parts at all. That file belongs to `2.1b`, which is `done` and is a
transitive dependency of this row via `TOOL-29`, so adding it to the row's
`files` left `task.sh lint` at `0 finding(s)` and raced nobody. The alternative
was releasing the claim so a later row could correct the file list.

**Not verified in a browser, and nothing here can be.** The `{index, generation}`
object is assembled with `js_sys`, so its construction is wasm-only by
construction and `D40` forbids a `#[cfg(test)]` in a gated module. What *is*
checked: the parts are host-tested in `objects.rs`, `pnpm typecheck` reads the
regenerated `pkg/aurora.d.ts` (`ObjectHandle | undefined`, `ObjectHandle[]`),
and the generated glue returns the value directly with no `__wrap` and no
`free`, which is the observable difference from the class.

### 2.2 — CPU pick geometry and `Scene::raycast` (promoted from `IDEA-2`, 2026-08-05) done 2026-08-08

`GpuMesh::upload` (`crate/src/scene.rs#fn upload`) keeps three buffers, an index count and an
f32 local bounds box; the `&MeshData` it was handed is dropped at the end of
`Scene::add_mesh` (`crate/src/scene.rs#fn add_mesh`), and `crate/src/wasm_api.rs#fn start` is the only caller,
which owns its `MeshData` for exactly that statement. Reading it back is not an
option: both buffers are created with `VERTEX` / `INDEX` usage only
(`crate/src/scene.rs#BufferUsages::VERTEX` and
`crate/src/scene.rs#BufferUsages::INDEX`), so a readback needs `COPY_SRC`, a
staging buffer and an async map — per frame, across the JS boundary, against invariant 6. `2.0` landed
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

**As built (2026-08-08).** Three things came out differently from the brief
above, and each is a correction to it rather than a compromise:

- **The whole walk is in `pick.rs`, `ObjectId` included.** The brief forbade
  naming `Object`/`ObjectId` here because they lived in wasm-gated `scene.rs`;
  `2.1b` has since moved that id space to pure `geometry/objects.rs`, so the
  prohibition expired with its reason. `crate/src/pick.rs#pub fn raycast` is a
  free function over `impl IntoIterator<Item = (ObjectId, RenderPlacement,
  &PickMesh)>` and `crate/src/scene.rs#pub fn raycast` is one expression mapping
  `draw_order` into it — which is what let the definition-of-done be asserted on
  the host, over a real `ObjectStore` and a stub mesh, instead of nowhere.
- **Retained geometry is mesh-local/render-space, not model-space.** The brief
  preferred model space to avoid holding an offset that can move. Unreachable
  without widening the claim: the offset is only known to `wasm_api.rs`, and
  `add_mesh` was to keep its signature. It is *safe* for a reason the brief did
  not have — `crate/src/pick.rs#pub struct PickMesh` is built from the same
  `&MeshData` in the same statement as the upload, so the retained copy and the
  vertex buffer are replaced together by `clear_meshes` + re-upload and cannot
  disagree about which origin they were built under. A `PickMesh` names no
  space; the contract is only that ray and placement share one.
- **`IDEA-8` is answered, not needed.** No per-object world AABB was built. The
  ray goes into mesh-local space anyway for the narrow phase, so the broad phase
  runs against the mesh's own local `Aabb` there — exact, needing no 8-corner
  widening and no invalidation when a placement moves. Cross-object pruning is a
  scalar: `t` converts between the two spaces by one factor, so the current best
  is passed down as a bound (`crate/src/pick.rs#fn ray_mesh_within`). Note the
  8-corner widening `IDEA-8` refers to is now `ObjectStore::bounds` in
  `geometry/objects.rs`, not `scene.rs`.

**For the next reader, two properties worth not re-deriving.** A mesh-local `t`
is not a distance — `Ray` renormalises, so under a scaled placement the local
parameter counts local metres, and ranking candidates by it prefers whatever is
scaled up. It is corrected by exactly one factor, `|M d_local|`. And the
reported *side* flips with `det(M) < 0`, because `(B-A) x (C-A)` carries the
determinant, so a mirrored instance's front faces are back faces in the
caller's terms. Both are pinned by tests that fail when the correction is
removed. The one thing knowingly left approximate is the **angular** tolerance,
which `ray_triangle` evaluates in mesh-local space: only a similarity preserves
angles, so under a non-uniform scale the edge-on test fires slightly early or
late. Correcting it costs a per-vertex transform, which is the cost this design
exists to avoid, and every placement the roadmap produces is a similarity.

### 2.3 — object visibility as document state (promoted from `IDEA-3`, 2026-08-05)

`IDEA-3` reads "`Object` (`crate/src/geometry/objects.rs#struct Object`) has no id, name, layer or visibility".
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

- the per-object uniform write and the draw loop. **`2.1` closed this one on
  2026-08-07** and the closure is the thing to build on rather than repeat: both
  loops used to run their own `scene.objects.iter().enumerate()`, so a filter
  applied to one and not the other misaligned every dynamic offset after the
  first hidden object. They now consume one iterator,
  `crate/src/geometry/objects.rs#pub fn draw_order`, and the dynamic offset is the *position*
  in it. So the visibility filter goes **inside `draw_order`**, where both see it
  at once; adding it to either loop is the defect this bullet was written about;
- `2.2`'s raycast loop over objects in `scene.rs`;
- `Scene::bounds` (`crate/src/scene.rs#fn bounds`), whose only consumer is
  `OrbitCamera::fit_bounds` via `crate/src/wasm_api.rs#fn sync_scene`. Already
  routed through `draw_order` by `2.1`, so it inherits the filter rather than
  needing its own — check that is still true before relying on it.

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

**Note from `F0a` (2026-08-08): `visible` is no longer the only display channel
on `Element`, and this row is the only one holding the mirror.**
`crate/src/model/element.rs#pub const fn color_override` shipped as document
state under P5 and **nothing reads it** — `F0a` was forbidden from wiring a
consumer, `F2`'s brief covers only the object list, and the `F0a` dep on this
row was added for exactly this reason. So decide it here rather than leave it:
either the same descriptor refresh carries the colour, or say in writing that it
does not and name who does. The reason it is one decision and not two is this
section's own argument — a refresh that learns one display channel and not the
other is a second filter over one document fact, which is the divergence the
three-consumer rule above exists to stop. The D12 note applies unchanged: a
second attribute lands additively on both sides, and there are now two of them,
so do not thread a bare `visible: bool`. `D51` states what the colour bytes mean
(non-premultiplied sRGB, linear alpha) — the GPU wants **linear** floats, so the
mirror converts rather than dividing by 255.

**What shipped, 2026-08-08 (`keogram`), and the four things the next agent must
know.**

1. **The row's `files:` column was stale and was widened (user-directed).** It
   named `element.rs`, `scene.rs`, `renderer.rs` — written before `2.1b` moved
   `Object`, `ObjectDesc` and `draw_order` out of `scene.rs`, which is where this
   row's own notes above say the filter belongs. `Scene` is a *type alias* for
   `ObjectStore<GpuMesh>`, so the field cannot be added nor `draw_order` shadowed
   from `scene.rs`, and anything stored there is `wasm32`-gated and therefore
   untestable. `crate/src/geometry/objects.rs` was added to the column with one
   `# lint-waive: overlap 2.1a 2.3` line — `2.1b` is already ordered via
   `2.3 -> 2.2 -> 2.1b`; `2.1a` is done, so the waiver follows the
   `overlap 0.3b 0.4c` precedent rather than adding a retroactive dep edge.
2. **The colour rides the same mirror** — that is this row's answer to the `F0a`
   note above, and it is one type, not two channels. `DisplayState`
   (`crate/src/model/element.rs#pub struct DisplayState`) is what an element
   publishes; `DisplayMirror`
   (`crate/src/geometry/objects.rs#pub struct DisplayMirror`) is what the frame
   reads, built by `DisplayMirror::from_element` in **one** call so a refresh
   cannot learn visibility and forget colour. The mirror is also where the
   sRGB→linear conversion lives (D51): the model stores bytes and does not own
   the default, the consumer passes one in. `Lock` (D12) is a field on
   `DisplayState` and a line in `from_element`, and every call site inherits it.
3. **`ObjectDesc` gained no field, deliberately, and the descriptor's own
   rationale is now qualified in its doc.** A new field on it *is* a break at
   every call site — Rust struct literals are exhaustive, and both callers
   (`wasm_api.rs`, `pick.rs`'s tests, neither owned here) write one. Visibility
   is not a creation parameter anyway: it arrives from the document and changes
   without the object being recreated. So an object is seeded shown and refreshed
   through `crate/src/geometry/objects.rs#pub fn set_object_display`, the split
   `set_object_mesh` already uses.
4. **`object_is_drawable` still ignores visibility, and inverting that would be a
   defect.** Its caller is `sync_scene`, which reads it as *is this already set
   up*; a hidden object reporting `false` would be re-tessellated and re-uploaded
   every sync. Hiding keeps the mesh, which is what makes `Show` free. The
   question "will a frame draw this" is the new
   `crate/src/geometry/objects.rs#pub fn object_is_drawn`.

**The three consumers are four.** `wasm_api.rs`'s `draw_wireframe` arrived with
`0.8b` after this section was written, and it filters on `object_is_drawable`
under a comment claiming that is "the same test `draw_order` applies" — true
until this row, false now: the wireframe would outline a hidden solid. That file
is not this row's, so it is filed as `2.3a` together with the `sync_scene`
refresh that has to spend `set_object_display`. The `Hide` / `Show` commands are
**not** in that row: they need `IDEA-141`'s question — where the selection set
lives — settled first. **Until something sets the flag nothing changes today**,
which is also why the wireframe divergence is a latent defect rather than a live
one.

### 2.3a — the visibility mirror gets its one writer (filed by `2.3`, 2026-08-08) — done 2026-08-08

**Evidence.** Two facts, both in `crate/src/wasm_api.rs`, which `2.3` does not
own.

1. **Nothing calls `set_object_display`.** `crate/src/wasm_api.rs#fn sync_scene`
   builds each `ObjectDesc` from a `DocumentSolid`, which carries a `label` and a
   `color` and **no `ElementId`** — `F0a` already recorded that this pair is a
   cache with no element behind it. So the mirror `2.3` built is never refreshed
   from the document, and `Element::visible` reaches no frame.
2. **`draw_wireframe` will disagree with the frame.**
   `crate/src/wasm_api.rs#fn draw_wireframe` skips a solid unless
   `object_is_drawable`, under a comment stating that this is "the same test
   `draw_order` applies". That was true when `0.8b` wrote it and is **false since
   `2.3`**: `draw_order` now also tests visibility, `object_is_drawable`
   deliberately does not (it is `sync_scene`'s "already set up" test, and making
   it visibility-aware would re-upload a hidden object's mesh every sync). The
   overlay would therefore outline a solid the frame does not draw — the exact
   divergence `2.3`'s single-walk rule exists to stop, in the one consumer that
   arrived after `2.3`'s brief was written.

**What done looks like.** `sync_scene` resolves each solid's element and calls
`crate/src/geometry/objects.rs#pub fn set_object_display` with
`DisplayMirror::from_element(element.display(), DEFAULT_COLOR)`, so both display
channels are refreshed in one call; and `draw_wireframe` tests
`crate/src/geometry/objects.rs#pub fn object_is_drawn` instead, with its comment
corrected rather than left to mislead the next reader. A hidden element is then
neither shaded nor outlined, and the two cannot drift because both read one
predicate.

Resolving the element is the substantive part, not the call: `DocumentSolid`
needs an `ElementId` beside its `SolidId`, which is also what lets `F0a`'s
`label` and `color` stop being a parallel cache. `Held::ByDocument` already
distinguishes a solid an element references from one the `add_*` boundary built,
and the latter has no element and keeps `DisplayMirror::shown` — that is why the
seed scene does not need one invented for it.

**What it must not do.** No `Hide` / `Show` command, and no selection: those need
`IDEA-141`'s question settled first, and a command with no target is not a
smaller version of one. Do not make `object_is_drawable` visibility-aware;
`2.3`'s notes above give the measurement. Do not widen past `wasm_api.rs` —
`geometry/objects.rs` and `element.rs` already expose everything this needs.

**D12 — the extension is `Lock`** and Phase 7's layered appearance, both of which
land as fields on `DisplayState` and lines in `DisplayMirror::from_element`. A
call site written as one `set_object_display` per solid inherits them; one
written per channel does not.

**Shipped 2026-08-08 as `arcus`, with three choices the brief left open.** The
element handle went **into** `Held::ByDocument(ElementId)` rather than beside it
as a fourth field: the two facts are the same fact — a solid the document holds
is a solid some element describes — and a separate `Option<ElementId>` would have
admitted `ByCaller` *with* an element and `ByDocument` *without* one, neither of
which means anything. It is **re-seated on every `adopt_document_solids` scan**,
not only when the entry is pushed: an undo restores the element arena's
generations too, so the element referencing a surviving solid afterwards may be a
different `ElementId`, and a stale one resolves to `None` — the mirror would then
freeze on its last value with nothing reporting why. And the refresh is a
**second pass over every entry**, not a line inside `sync_scene`'s loop, because
that loop skips solids that already have a drawable object: hiding an element
changes no mesh, so folding the two together would deliver a hide only when
something unrelated re-tessellated the solid. `DocumentSolid::display` is the one
reader of the document on the render side; a `ByCaller` solid resolves to
`DisplayMirror::shown` and logs nothing, a `ByDocument` one whose handle is dead
logs and draws.

**Untested by construction, and it is worth knowing which half.** `wasm_api.rs`
is `wasm32`-gated, so D40 bars a `#[cfg(test)]` module in it and `cargo check`
would not compile one anyway: what `2.3a` adds is call-site wiring over
`DisplayMirror`, which `geometry/objects.rs` already tests, plus the re-seat rule,
which nothing tests. The *premise* of the re-seat rule is pure and testable
without this file, and it is the same premise `1.5a` already exists to pin — so
it was added to that row's notes rather than filed as a row of its own.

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

### 0.6a — `Element::solid` follows `SolidId` (done 2026-08-07)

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
`kernel::ops::extrude` now. The module was still compiled because
`primitives.rs` carried `use super::extrude::{extrude_polygon, extrude_rect}` for
`box_solid`, `prism` and `plane`, and `primitives.rs` is not a `GATE` file. So the
f32 mesh builders for *model* geometry were alive with no caller outside their own
tests and `crate/tests/gate.rs`. (That import is **quoted, not anchored**: this
row deleted the line it cited, and an anchor repointed at something that still
exists would falsify the evidence — `IDEA-103`'s question, answered here the way
`0.7c` answered it.)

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

### 0.8b — the overlay gets its first producer, and a space (promoted from `IDEA-20` with `IDEA-40` folded in, 2026-08-07) done 2026-08-08

**The evidence, in two halves that are one edit.**

*Half one: a shipped subsystem with no caller.* `0.8` built two `LineList`
pipelines, `MeshData::edges()` and `OverlayLines`, all host-tested — and nothing
in the application writes to it. `crate/src/renderer.rs#pub overlay: OverlayLines`
is a `pub` field precisely so a caller can refill it per frame, and
`crate/src/wasm_api.rs` does not contain the string `overlay` **at all**. The
symptom is not a missing feature, it is a *misleading* one: the pipelines are
created, the buffer is allocated and two draws are issued every frame over zero
vertices, which reads from outside exactly like a broken pipeline. `IDEA-20` was
filed against `0.8` and sat for two days behind an ownership claim that has since
expired — `GATE` is done, and `0.7b` then `0.7c` have owned and released
`wasm_api.rs` since, `0.7c` during the pass that promoted this.

*Half two: the space the caller would push into is not the space the API
documents.* `crate/src/geometry/mod.rs#pub struct OverlayLines` carries the
narrowing note "Positions are world-space […] the document-origin offset of
invariant 3 belongs here too when it lands, subtracted on the way in, with no
signature change". But `crate/src/wasm_api.rs#fn sync_scene` places every object
with `DMat4::IDENTITY`, and says why: "the mesh already carries absolute
coordinates with the render origin subtracted". So the meshes a producer would
reach for — `crate/src/kernel/tess.rs#pub fn mesh`, held live in `App.meshes` —
are **render-space**, and the natural call
`crate/src/geometry/mod.rs#pub fn wireframe` with that identity transform would
push render-space points into an API that has reserved the right to subtract the
offset itself. That is a **double subtraction**, and it is not hypothetical:
`crate/src/wasm_api.rs#fn retarget_origin` derives the origin from document
bounds, so `RenderOrigin` is not pinned at `ZERO`. The failure mode is the one
that function's own doc comment describes — geometry displaced by a constant,
with no error anywhere.

They are one row because each is the other's trigger. The space bug is
unobservable until a producer exists, and the producer is unsafe to add until the
space is settled; splitting them puts the fix strictly after the ship.

**What done looks like.**

1. `OverlayLines` states which space its inputs are in, in one place, and the
   offset is subtracted **exactly once** on the path from a `Solid` to a line
   vertex. Either answer is acceptable — take render-space inputs and document
   that the caller has already subtracted, or take world-space and subtract here
   — but the choice is written down and the note quoted above is replaced, not
   left standing beside it.
2. A host test pins it. The invariant is that a wireframe and the solid it
   outlines **coincide under a non-zero `RenderOrigin`** — assert the overlay's
   bounds against the mesh's, with the origin moved, which is a `geometry/mod.rs`
   test needing no GPU. A test with the origin at zero would pass today and
   proves nothing; that is the same vacuity trap `TOOL-2` and `TOOL-18` both hit.
3. `renderer.overlay` is non-empty in a real frame: a wireframe toggle, off by
   default, `clear()`ed and refilled per frame by the caller as the `0.8` notes
   specify. The producer reads meshes already held by `App.meshes` and retains
   no second copy of the geometry.

**What it must not do.**

- **Not the other two producers.** Selection outline is Feature 2 and rubber-band
  is Feature 3; `2.1`, `2.2` and `2.3` are object handles, raycast and visibility
  respectively, so neither has a row and inventing one here exceeds this task.
- **Not thicker lines.** `IDEA-19` was rejected on measurement — `Gumball::hit_test`
  picks by a screen-space radius against the handle's own geometry and has never
  depended on drawn width — and `crate/src/shaders/overlay.wgsl` is declared by no
  live row.
- **Not a second geometry cache.** `IDEA-38` (no revision stamp on `Topology`) is
  open and untouched here: this producer reads the mesh `sync_scene` already
  obtained, in the same frame, so it cannot go stale independently. Do not add an
  invalidation path to work around a problem this row does not have.
- **Not `renderer.rs` or `scene.rs`.** Both are `2.1`'s, and this row is ordered
  after `2.1` for that reason. The overlay field is already `pub`; if you find
  yourself needing to change `render`'s signature, stop — `0.8` recorded that
  decision deliberately and reversing it is a different row.

**Room left (D12):** the space decision is the extension point, and the roadmap
names the consumers rather than speculating about them — `0.8`'s own notes list
wireframe, selection, gumball and snap markers sharing the two draws through
per-vertex RGBA. Whatever this row writes down becomes the contract those three
are written against, which is why it is worth settling before the first caller
rather than after the fourth.

**As built (2026-08-08).** *The answer is **render space**, and it is stated in a
type rather than in a comment.* `crate/src/geometry/mod.rs#pub fn wireframe`
takes a `crate/src/geometry/objects.rs#pub struct RenderPlacement` instead of a
bare `DMat4`, so the mismatch `IDEA-40` found — a render-space `MeshData` through
a model-space matrix — no longer type-checks. The reserved note quoted above was
**replaced**, not annotated: `crate/src/geometry/mod.rs#pub struct OverlayLines`
now says the offset is subtracted exactly once *before* a point reaches it, by
`kernel::tess` for mesh-derived geometry and by `RenderOrigin::to_render` for a
caller holding model coordinates — the conversion `renderer.rs` already performs
on the camera eye.

Three things forced that direction over "world-space in, subtract here", and the
first is decisive on its own: the renderer draws the overlay through a uniform
slot whose object transform is the identity, and that slot is in `renderer.rs`,
which this row may not touch. Subtracting inside `OverlayLines` would also mean
holding a `RenderOrigin` — as state that can fall out of step with the
`TessCache` that built the frame's meshes, or as a parameter on every method,
which is the signature change the old note promised to avoid. And the meshes a
producer reaches for are already render-space, so the alternative widens them
back only to narrow them again.

*The producer.* `crate/src/wasm_api.rs#fn rebuild_overlay` runs once per frame
from the `requestAnimationFrame` closure, before the draw: it `clear()`s
unconditionally — before reading the toggle, or switching the mode off would
leave the previous frame's lines on screen — then outlines every solid whose
object `object_is_drawable`, reading the `&MeshData` the `TessCache` already
holds. `crate/src/wasm_api.rs#pub fn set_wireframe` is the toggle, **off by
default**, with `isWireframe` beside it so the app owns the view mode rather than
the chrome keeping a second copy. Both the object's placement and the
wireframe's come from one `crate/src/wasm_api.rs#fn solid_placement`, so the
outline cannot drift from the solid by one of the two being updated alone. It
was `const SOLID_PLACEMENT` until `4.1`, which predicted its own successor: a
gumball drag gives a solid a model-space transform, so the identity became a
derivation, and — as promised — that was one edit with both readers in view.

*The test that is not vacuous.* `a_wireframe_coincides_with_its_mesh_under_a_moved_render_origin`
puts the footprint ~15 km out, derives the origin the application would derive,
and asserts the wireframe's bounds equal the mesh's **exactly** — identity
placement carries an f32 position out to f64 and back unchanged, so any drift is
a real second operation — then widens both back through the origin onto the model
box, which is what rules out "never subtracted" as well as "subtracted twice".
Mutation-checked: placing the same mesh with `RenderPlacement::from_model(origin,
IDENTITY)` — the double subtraction exactly — moves it 17 km and fails the
assertion. At `RenderOrigin::ZERO` all three behaviours coincide, which is why
every other fixture in that module stays at zero and this one does not.

**Not done here, and deliberately:** nothing in `src/` calls `setWireframe`, so
the mode is reachable from the console and not yet from the UI — filed as `1.4`,
which owns the chrome. The other two producers (selection outline, rubber band)
remain unclaimed by any row, as this row's brief requires.

### 0.8c — `signed_volume` fans about a mesh-local origin (promoted from archived `IDEA-129` under D42, 2026-08-08) — done 2026-08-08

**Evidence, re-verified at promotion:** `crate/src/geometry/mod.rs#pub fn
signed_volume` sums `a.dot(b.cross(c))` over **absolute f32** vertex positions
— the world-origin form `0.4h` measured losing ~4 significant digits *in f64*
at the 1e4 m model bound, here in f32 where the ulp at the 1024 m snap-grid
bound is ~6e-5 m. A millimetre feature far from the render origin has no
digits left, and `crate/tests/gate.rs` consumes both the **sign** (the
orientation assertion) and the **magnitude** (the L-plan mass oracles), so the
check can flip silently — exactly what `0.4h` observed in the kernel, where a
1 cm cube at 9999.9 m read `-1.10e-4` and was rejected for the wrong sign.

**Done looks like:** the fan subtracts one mesh-local origin (the first vertex
is fine) before the cross products, as `kernel/topo/topology.rs` now does; a
far-from-origin fixture asserts sign and volume where the absolute form fails
— mind `0.4h`'s two measured traps, an exactly-representable base and a
feature not small against its distance, both recorded in the `0.4i` brief.
The gate's oracle numbers must not change: the fix makes them exact, not
different.

**Must not:** touch `edges()`, the GPU vertex structs, or `crate/tests/gate.rs`
(not owned); no f64 widening — this stays the render-side mesh in f32 per
invariant 2, and locality, not precision, is the fix. Ordered behind `0.8b`,
which owns this file and is available now.

**Outcome, 2026-08-08 (`australis.20260808-154435-2e5`) — measured true, and the
file set had to be widened for the same reason `0.4h`'s was.** Two corrections to
the section above are worth leaving rather than editing away, since both are
things the next measure-first row will meet:

1. **The premise held, but not at the distance this section predicted.** The
   brief reasoned from "the 1024 m snap-grid bound" as if render coordinates were
   bounded by it. They are not: `RenderOrigin::for_bounds` snaps the centre of
   the *whole site*, so a detail at a corner of a 1.5 × 2.5 km site sits ~950 m
   out with the offset working perfectly. That is where the fixture was built,
   and the failure is worse than a lost magnitude — a 5 cm cube read
   **-7.19e-4 m³** against a truth of 1.25e-4, wrong sign included. The
   millimetre feature the section asked for was not needed to break it.
2. **`kernel/tess.rs` had to be opened, and for a `#[cfg(test)]` premise, exactly
   as `0.4h` found in `validate.rs`.**
   `crate/src/kernel/tess.rs#fn a_refined_arc_face_measures_the_analytic_area_from_inside`
   recovers a *single planar face's* area as `3 * signed_volume / height` — the
   volume of the cone from the **world** origin over it. A mesh-local origin puts
   the apex in the face's plane, so that cone is flat and the area reads exactly
   0; the test failed by its whole analytic area. It now measures the triangles
   directly via `crate/src/kernel/tess.rs#fn mesh_double_area_xy`, which needs no
   origin at all — the same shoelace the file already used at `z = 0`, where the
   cone trick degenerates for the identical reason. The file set was widened by
   the user, scoped to that one test, and the row gained a dep on `0.5c` so the
   graph orders it behind the second row declaring `tess.rs`.

The D12 choice was taken as written — the **first vertex**, not a bounds centre —
and `crate/src/geometry/mod.rs#pub fn signed_volume` records the reasoning at the
point of use. The new fixture,
`crate/src/geometry/mod.rs#fn signed_volume_keeps_the_sign_and_size_of_a_small_feature_far_from_the_render_origin`,
keeps the old world-origin fan beside it as a **premise guard**: it asserts that
the form this row replaced still fails, so a fixture that later drifts toward the
origin fails loudly instead of passing vacuously.

### 0.7b — clear the invariant 1 violation in `camera.rs` (D29, promoted from `IDEA-74`, 2026-08-07)

**Evidence: this is the repo's only live violation of a non-negotiable
invariant, and it is measured, not argued.**
`crate/tests/purity.rs` fails the moment a module outside `renderer.rs` /
`scene.rs` / `wasm_api.rs` names `wgpu`, `wasm_bindgen` or `web_sys` in any form —
and it passes today only because `crate/src/camera.rs`'s two
`#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen)]` lines
are frozen in `crate/tests/purity.rs#const KNOWN`. `TOOL-12` was explicitly
forbidden from fixing them. D29 is the decision that unfreezes them.

**Why the attribute is there.** `crate/src/wasm_api.rs#pub fn set_projection` and
its `StandardView` twin take those enums **by value** in an exported signature, and
`wasm-bindgen` requires an annotated type to appear there. So this is not a stray
attribute; deleting it alone breaks the wasm build, which is why the row owns
`wasm_api.rs` too.

**Done looks like**, in this order:

1. `crate/src/wasm_api.rs` gains `wasm_bindgen` mirrors of
   `crate/src/camera.rs#pub enum Projection` and
   `crate/src/camera.rs#pub enum StandardView`, with `From` in **both**
   directions — the mirror is the boundary type, the kernel enum stays the truth.
2. Both `cfg_attr` lines leave `camera.rs`. It then names nothing from the GPU
   stack at all.
3. The `KNOWN` entry in `crate/tests/purity.rs` is **deleted**. This is the
   acceptance signal and it is self-announcing: the test already fails if the
   `cfg_attr` disappears while the entry remains, with a message saying to delete
   it. Do not weaken the assertion to suit — an empty `KNOWN` is the point.

**The JS-visible surface must not change.** The mirrors keep the same exported
names and the same variants in the same order, and `set_projection` /
`set_standard_view` keep their `js_name`, so `state.svelte.ts` is untouched and no
`pnpm typecheck` finding is expected. If you find yourself changing a name JS
reads, stop — that is a different row and it was not what D29 authorised.

**The precedent is in-repo, not invented.** `crate/src/command/session.rs` already
solved this the same way and documents it: a plain Rust enum in the pure module and
a field-by-field `wasm_bindgen` mirror in `wasm_api.rs`, because `wasm-bindgen` is
target-gated and the pure struct cannot carry `getter_with_clone`. Follow that
shape rather than a new one.

**The known cost, stated so it is not rediscovered.** Nothing checks that a pure
type and its mirror have not drifted — add a variant to `Projection` and the mirror
silently lags. D29 records this as accepted for now: `PromptState` will be the
second instance (`IDEA-32`), and a drift check is worth building once there are two.
**Do not build it here.** Adding a third thing to a row whose value is that it is
small is how this one stops landing.

**It must not** widen past its three files — in particular not into `renderer.rs`
or `scene.rs`, and not into `crate/tests/gate.rs` (`0.8a`'s) — add a dependency, or
touch `Ray`, `OrbitCamera` or any camera math. The f64 camera is `0.7`'s and is
done; this row changes two enum declarations and one export boundary.

**Ordering, and why `2.1` gained a dependency on this.** `2.1` rewrites
`wasm_api.rs`'s export surface for `ObjectId`. If it lands first, its agent
rebuilds that surface without knowing two mirrors are coming and the file is opened
twice for one change. This row is deliberately small so that block is short.
`4.1` and `SETUP-3` are ordered after it transitively through `2.1`.

**D12 — the extension is `SETUP-3`'s crate split.** Once `aurora-kernel` is its own
package whose manifest cannot name `wasm-bindgen`, this fix becomes the *only*
expressible shape rather than the chosen one, and `crate/tests/purity.rs` narrows
from a source scan to a manifest guarantee plus the `cfg_attr` check no manifest can
make. Nothing here needs redoing then — which is the argument that beat option (b).

### 0.7c — `addExtrusion`'s footprint widens to f64 (D30, promoted from `IDEA-43`, 2026-08-07)

**Evidence, re-measured at promotion.** `crate/src/wasm_api.rs#pub fn add_extrusion`
takes `footprint: &[f32]` beside `base_z: f64` and `height: f64`, so one call both
narrows and does not. f32's ulp at the 1e4 m model bound is ~1.2 mm, and the
narrowing happens on the way **in** — before the model-origin offset (invariant 3)
that is the whole reason f32 is safe at the GPU. The kernel then applies
`Tolerance::linear` of 1e-7 m to coordinates already quantised four orders of
magnitude coarser, so every tolerance claim about such a solid is fiction. This is
invariant 2, breached at the only place nothing had widened.

**The objection on record was measured and is nearly false.** The module header's
"one exception" paragraph said widening "would change the generated TypeScript".
It is quoted rather than cited as a `file#anchor` because this row deleted it;
the header now reads `crate/src/wasm_api.rs#**There is no exception**`. The
generated file does change
(`pkg/aurora.d.ts#addExtrusion`) — but it is **build output**, and the
hand-written API is *already* f64: `src/lib/aurora/state.svelte.ts#addExtrusion(footprint: number[]`
takes `number[]`, and `src/lib/components/ObjectPanel.svelte#aurora.addExtrusion(footprint`
passes a plain array. The f32 existed for exactly one line, now
`src/lib/aurora/state.svelte.ts#new Float64Array(footprint)`. `0.7` had already
widened every other coordinate parameter for this reason and wrote it down
(`crate/src/wasm_api.rs#bought nothing`); the footprint survived only because a
typed array makes the type visible where a scalar `number` does not.

**What done looks like.** `add_extrusion` takes `&[f64]`; the `f64::from` widening
in its `chunks_exact(2)` map disappears; `state.svelte.ts` constructs a
`Float64Array`; and the module-header exception paragraph is **deleted** in the
same edit, because a header documenting an exemption that no longer exists is the
next agent's false premise. The public TS signature (`number[]`) does not change,
so `ObjectPanel.svelte` and the seed scene are untouched.

**What it must not do.**

- **Do not widen the TS wrapper's own signature or touch `ObjectPanel.svelte`.**
  They are already f64 and already correct; this row's `files` covers
  `state.svelte.ts` for one line.
- **Do not "fix" `pkg/`.** It is build output and is regenerated by `pnpm build`.
- **Do not add a validity band or a refusal** — that was option (c) and it was
  refused (see D30); measuring the loss is not removing it.
- **Run `pnpm typecheck` by hand.** `done`'s gate does not include it until
  `TOOL-11` scopes the non-Rust legs (D23), and `TOOL-11` is blocked. CI's
  "Svelte chrome — typecheck" job builds the WASM package before `svelte-check`,
  so a forgotten `Float64Array` is caught there — after a push, not at `done`.

**This is the first row in the graph to declare a `src/` file**, which was a
deliberate call and not an oversight: nothing else declares the Svelte chrome at
all, so the overlap surface is zero and the precedent is narrow — one row, one
file, one line. It is adjacent to `IDEA-79` (files whose sole declarer is
unreachable) and does not settle it.

**Ordering.** `2.1` gained a dep on this row, for the reason `0.7b` already gives:
the agent rewriting `wasm_api.rs`'s export surface should see the final signature
and do it once. `4.1` and `SETUP-3` are ordered after it transitively through `2.1`.

**D12 — the extension is georeferenced input.** `MapConversion` already exists in
`model/`, and survey-derived coordinates are the case where millimetre
quantisation at the boundary stops being academic. (b) and (c) both leave a
boundary that has to widen anyway on that day; (a) is the option with no later
breaking change.

### TOOL-23 — invariant 2's boundary half is not a test (filed by `0.7c`, 2026-08-07)

**Evidence, and it is a duration rather than an opinion.**
`crate/src/wasm_api.rs#pub fn add_extrusion` took `&[f32]` from `0.7` (2026-08-05)
until `0.7c` widened it (2026-08-07). For those two days every automated gate was
green — all four legs of `scripts/task.sh#cmd_done`, and every CI job — while
`PLAN.md`'s own D30 row called it "the repo's one live breach of a
non-negotiable invariant". It was found by a human reading the file, and it was
fixed only because a D18 queue report put `IDEA-43` in front of the user. Nothing
in the repo reads an exported signature, so the same breach can be reintroduced
tomorrow with the identical green board.

This is `TOOL-12`'s shape exactly, and `TOOL-12`'s own row states the pattern:
"violates it today and all four done legs pass". Invariant 1 got a detector.
Invariant 2 has one for its *kernel* half — f64 types simply do not compile
against f32 ones — and **none** for its boundary half, which is the half where a
narrowing is silent, legal Rust, and invisible in TypeScript because a JS
`number` prints as `number` either way.

**What done looks like.** A test fails when any `#[wasm_bindgen]`-exported
signature in `crate/src/wasm_api.rs` names `f32`, in a parameter, a return type,
or a slice of one. It passes today: measured 2026-08-07 after `0.7c`, the
generated surface is `number` for every scalar plus one `Float64Array`, so —
unlike `TOOL-12`, which landed a detector over a red tree — this needs **no**
`crate/tests/purity.rs#const KNOWN` entry, and its `KNOWN` should stay at length
zero.

**What it must not do.**

- **Do not scan the file for `f32` wholesale.** `crate/src/wasm_api.rs#const DEFAULT_COLOR`
  is `[f32; 4]` and the per-object `color` field is f32 because that is what
  `ObjectData` uploads. Both are the **GPU** side of invariant 2 and are
  correct; a blanket scan fires on both and would be deleted by the first agent
  it annoyed. The unit is the exported signature.
- **Decide and record where it lives, do not do either silently.**
  `crate/tests/purity.rs` is the established home for "an invariant nothing else
  can see, checked against the source text", and it already owns the
  comment-stripping (`crate/tests/purity.rs#fn strip_comments`) and the
  `KNOWN`-with-an-owner mechanism. But its header scopes it to invariant 1 in its
  first line, so a second checker inside it needs that header rewritten rather
  than quietly contradicted.
- **Do not create a new file under `crate/tests/`.** That directory is declared
  by `SETUP-3`, and this row deliberately co-declares one existing file instead
  (D31). Widening it is a task-graph change, not a judgement call mid-session.
- **A failing fixture per direction is required.** A bare `f32` parameter and a
  `&[f32]` parameter, both synthetic. `TOOL-2` shipped a gate that could not
  fail and `TOOL-18` found a second one; a check written against a tree that is
  already green is the exact case where that happens again.

**Ordering, and what it is not.** It depends on `0.7c` (before which it would
land red) and on `TOOL-12` (whose file it extends), and `SETUP-3` gained it as a
dep so the co-declaration is ordered, which is what `./scripts/task.sh lint`
requires. **`2.1` was deliberately *not* made to depend on it.** `2.1` rewrites
this exact export surface and is the reason the row is worth doing soon, but it
is also the critical path, and a dep edge added "to be safe" would serialise the
board for a guard that works equally well landing after. If both are available,
prefer this one first — that is a recommendation, not a constraint.

**D12 — the extension is the second boundary file.** `SETUP-3` splits the crate
into `aurora-kernel` and `aurora-wasm`, so `renderer.rs` and `scene.rs` move and
a second module may gain exported signatures. The check should therefore take the
boundary file list from one named constant, the way
`crate/tests/purity.rs#const BOUNDARY_MODULES` already does, rather than hardcode
`wasm_api.rs` at each use.

**Settled 2026-08-07: it extends `crate/tests/purity.rs`.** The reason is not
convenience — invariant 1 is what makes invariant 2's scan *complete*, because
reading `BOUNDARY_MODULES` alone is sound only while no other module may name
`wasm_bindgen` at all. The argument, the D12 answer for `SETUP-3` and what the
scanner deliberately cannot see are in that file's module header and in this
file's Session log; they are not restated here.

### TOOL-29 — a test inside a gated module runs nowhere, so D40 forbids it living there (D40, promoted from `IDEA-114`, 2026-08-08) — done 2026-08-08

**Where this row came from, because the route is the unusual part.** `IDEA-114`
was marked `decide` on 2026-08-07 — every remedy it could see was above an
agent's authority — the user answered it, and the answer is **D40**. The pass
that transcribed that answer had already spent its one promotion on `TOOL-28`, so
under D13's cap it left the row `decide` with a written instruction to promote it
on the next pass, first and with clean context. This is that promotion. **Read
D39 and D40 before the code**: D39 is the measurement, D40 is the rule, and this
row is neither — it is the *guard* for D40.

**Evidence.** D39 records what plain `cargo check` does with a `#[cfg(test)]`
module: nothing. It does not compile it at all, so a test inside a
`wasm32`-gated module is not "type-checked but unexecuted", it is **absent** —
measured by injecting a deliberate type error into `scene.rs`'s test module and
watching both `done` legs and `pnpm test:core` stay green. Seven tests were in
that state; `2.1b` moved them out by hand into
`crate/src/geometry/objects.rs`. Nothing prevents the eighth. The tree is
**clean as of 2026-08-08** — `crate/src/renderer.rs`, `crate/src/scene.rs` and
`crate/src/wasm_api.rs` carry no `#[cfg(test)]` — so this is a regression guard
and not a repair, which is exactly the state `TOOL-23` shipped in and the reason
the synthetic fixtures below are not optional.

**What done looks like** — two legs in `crate/tests/purity.rs`, plus fixtures:

1. **No file named in `crate/tests/purity.rs#BOUNDARY_MODULES` contains a
   `#[cfg(test)]` module.** Strip comments first, with the
   `crate/tests/purity.rs#fn strip_comments` that is already there: the module
   header of `crate/src/scene.rs#cargo check` discusses the attribute in prose,
   so a naive scan fires on a doc comment on day one.
2. **`BOUNDARY_MODULES` is the set of modules `crate/src/lib.rs` actually
   gates**, read from that file as text. This is what makes leg 1 complete
   rather than merely true today: the gate is written on the `mod` line in
   `lib.rs` — `crate/src/lib.rs#mod scene` — and *not* inside the gated file, so
   a fourth gated module added later is invisible to leg 1 on its own. It is the
   same shape as the completeness argument the file's header already makes for
   invariant 2, where one constant is read by two checks in opposite directions.
3. **A synthetic failing fixture per leg**, in the shape of
   `crate/tests/purity.rs#fn emptying_the_allow_list_finds_the_gpu_modules`: a
   gated module carrying a test module, and a gated `mod` line missing from the
   constant. A guard that has never once failed is how `TOOL-2` first shipped
   broken.

**What it must not do.**

- **No new file under `crate/tests`** — that is `SETUP-3`'s directory and a
  task-graph change under D31. `TOOL-23`'s section records why the second checker
  went into this file; a third does not re-litigate it.
- **No wasm test runner and no crate split.** D40 refused both, options (b) and
  (c), on D39's measured grounds: zero tests in this repo need a GPU, and the
  split is a packaging answer to an addressing problem. D22 would make the
  dev-dependency a decision in its own right.
- **Read `crate/src/lib.rs`, never edit it** (coordination rule 1).
- **Do not touch `TOOL-12`'s invariant-1 half or `TOOL-23`'s export scan**, and
  do not add a `KNOWN` entry — the tree is clean, so an exception list here would
  be recording a violation nobody has committed.
- **`AGENTS.md` is not this row's file.** D40's other obligation — putting the
  rule in the invariant list where an agent actually reads it, rather than in the
  decision table — is folded into `TOOL-22`'s brief, which owns that file and is
  ordered behind `TOOL-28`.

**Ordering.** `2.1a` and `SETUP-3` both declare this file, so both gained a
dependency on this row rather than this row waiting on them: `2.1a` is blocked on
`0.8b` and moves `TOOL-23`'s join-detection marker when it lands, and neither
should be editing `purity.rs` at the same moment as this.

**Room left (D12).** `SETUP-3` replaces `BOUNDARY_MODULES` with "the wasm crate"
once the kernel is its own package — the constant's own doc says so. Leg 2 must
therefore read `lib.rs` *through* that same constant rather than building a
second list beside it, so the replacement stays one edit and the two checks can
never disagree about where the boundary is.

**Shipped 2026-08-08 (`keogram.20260808-140134-b51`), with two choices the brief
left open.** Both legs landed as written — `crate/tests/purity.rs#fn no_gated_module_holds_a_test`
and `crate/tests/purity.rs#fn boundary_modules_are_exactly_the_modules_lib_rs_gates`,
the second reading `lib.rs` through `BOUNDARY_MODULES` as the D12 note requires.
(1) **`#[test]` is a finding beside `#[cfg(test)]`**: a bare `#[test] fn` in a
gated module is the same defect with the wrapper removed, so checking only the
`#[cfg(test)]` spelling would have left the shorter way of writing it undetected,
and neither attribute has a legitimate use there. (2) **`not(...)` is read by
scope, not by adjacency** (`crate/tests/purity.rs#fn negated_at`): the first
attempt tested the bytes before the token, which is right for `not(test)` and
wrong for `#[cfg(not(target_arch = "wasm32"))] mod host_only;`, where the `not(`
is four tokens away and the module is host code. Both gates were then **measured
red** by mutation before shipping — leg 1 named all three real boundary modules,
leg 2 named the module dropped from the constant. Known gap, stated in the file's
header: an attribute is recognised where it *begins a line*, so a hand-formatted
mid-line `#[test]` evades it; `cargo fmt --check` is a `done` leg and the module
case is caught by its `#[cfg(test)]` regardless.

**Correction to the bullet above: D40 has no outstanding half.** This row's
"`AGENTS.md` is not this row's file" bullet routes the rule's other obligation to
`TOOL-22` — but D41 **dropped** `TOOL-22` from the board and implemented it
directly, so `AGENTS.md`'s invariant 1 already carries the converse ("a
wasm-gated module holds only code that genuinely names the GPU/DOM stack, and
never a `#[cfg(test)]` module"). With this row done, both of D40's obligations —
a home an agent reads, and a guard — are discharged. `TOOL-28`'s title still
names `TOOL-22` as `AGENTS.md`'s owner; the instruction it carries ("not yours")
is still right, the row behind it is gone.

### 0.7a — `Globals` should carry the render origin (filed by `GATE`, 2026-08-06) — done 2026-08-08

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

**Shipped 2026-08-08 as specified, with one thing this brief got wrong.** "It
must not change what `mesh.wgsl` or `overlay.wgsl` receive" is not satisfiable
alongside the `Globals` field, and the brief's own next sentence is why:
`crate/tests/shaders.rs#wgsl_uniform_blocks_match_the_rust_upload_structs`
compares **every** shader's declaration of `Globals` against `offset_of!`,
struct size included, and all three declare it. The clause was written about
*semantics* and reads as being about *text*; the two shaders receive nothing new
(neither reads the field) but had to declare it, which is the gate working, not
a violation of it. The row was widened by the user to `mesh.wgsl`,
`overlay.wgsl` and `crate/tests/shaders.rs`, plus a `TOOL-18` dep so the
`shaders.rs` co-declaration is ordered by a path rather than a waiver — `lint`
stays at 0 findings and 4 waivers.

Two implementation notes for whoever touches this next. The field is **last** in
the block, so every existing member keeps its offset. And it narrows *exactly*:
`RenderOrigin::for_bounds` snaps to 1024 m, and a multiple of 1024 is exact in
f32 to 2^24 x 1024, six orders past the model bound — so `render + render_origin`
in `grid.wgsl` reintroduces no error the f32 vertex did not already carry.
`crate/src/uniforms.rs#the_uploaded_origin_is_the_offset_the_shader_must_add_back`
asserts that with `assert_eq!` rather than a tolerance, and is the test that
fails if the snapping is ever loosened.

### 0.5c — refine curved edges, once the render chord budget has an owner — done 2026-08-08

**Shipped, and the decision it existed to take (D47).** The budget is
`crate/src/kernel/tess.rs#pub struct ChordBudget`, a newtype in `tess.rs` with
`DEFAULT` = **1 mm** and a per-edge ceiling of 16 384 chords; `tessellate_solid`
keeps its signature and passes the default, and `tessellate_solid_with` takes the
budget as an argument, which is what leaves the screen-adaptive version a value
rather than a signature change. The count is not a circle formula but the
**linear-interpolation error bound**, `n = ceil(span * sqrt(max|r''| / (8 * b)))`
(`crate/src/kernel/tess.rs#fn segment_count`), read through `ParametricCurve`, so
a line takes one chord because its `der2` is zero and the next carrier gets a
count from the same three lines. Exact for an arc — 18 chords on a 1 m
quarter-arc, worst sagitta 0.95 mm — and conservative against the true
`r * (1 - cos(theta / 2))` at every angle. `ring_points` now walks the edge uses
itself instead of `loop_polygon`, taking **corners from the vertices and
interiors from the curve**, and reverses the samples for a reversed use rather
than sampling backwards, so the two faces either side of an arc hold bit-identical
points (`crate/src/kernel/tess.rs#fn the_two_uses_of_one_arc_edge_hold_the_same_points`).
`CurvedEdge` survives with a new meaning — an edge whose curve cannot be
polylined within the budget at all — and is reachable, tested through both the
ceiling and a nanometre budget. 8 tests added, 7 deliberate mutations caught
(including `der2` swapped for `der`, which an arc alone cannot tell apart).

**What a later session must not re-derive.** The budget is metric and belongs to
the *render* side of the boundary; `TessCache` deliberately does not carry one,
and the day a caller wants a second budget the cache must drop its meshes on a
change exactly as `set_origin` does. Two comments in `crate/src/pick.rs` still
justify the scale-free edge-on test with "tessellating an arc at
`Tolerance::linear`", which is no longer what happens — the argument holds, its
cited evidence does not.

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
header reading "Synthetic graph for scripts/task_selftest.sh" (quoted here
because D69's fragment rewrite, 2026-08-10, retired the whole-file fixture
headers that carried it) — so no `done` leg, no CI job and no lint has ever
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

### TOOL-9 — a task cannot see what other sections say about it (promoted from `IDEA-30`, done 2026-08-07)

**What landed**, so the design below reads as the record it now is:
`show` prints three blocks, each silent when empty — `PLAN.md` sections grouped by
heading, `ideas.tsv` rows naming the id, and `ideas.tsv` rows naming one of the
task's files and no id at all — and `lint --waivers` names every waiver in force.
The session-log entry for 2026-08-07 carries the measurements, the six mutation
runs and the two decisions the brief below left open (how a prose row actually
names a file, and what to do about a basename several rows share).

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
- **`ideas.tsv` rows naming one of the task's `files`, not just its id** (folded
  in from `IDEA-55`, `RECUR-IDEAS` 2026-08-07). A row that names a *file* and no
  id is invisible to an id-keyed scan, and that is the majority case, because an
  agent who cannot find an owner writes down the file it could not place. Measured
  this pass, each with an **available** row on the other side: `crate/src/wasm_api.rs`
  is named by six `open` rows (`IDEA-20`, `-32`, `-40`, `-42`, `-43`, `-84`) while
  `0.7b` owns it and is claimable now; `crate/src/kernel/topo/validate.rs` by four
  (`IDEA-57`, `-58`, `-67`, `-69`) while `0.4f` is claimable and its brief covers
  exactly one of them; `crate/src/kernel/tess.rs` by two (`IDEA-38`, `-39`) while
  `0.5c` is claimable. The row's own founding case is already **spent** — it named
  `topology.rs` and `0.4e`, and `0.4e` is done, so the agent it was written to warn
  came and went unwarned. Match a declared path as a **substring of the row text**,
  and match a declared *directory* against paths beneath it (`0.4g` declares
  `crate/src/kernel/ops`), which is the containment case `lint` already handles.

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

**You inherit a red suite; fix it here, and not by bumping the number** (folded
in from `IDEA-47`, `RECUR-IDEAS` 2026-08-07). `scripts/task_selftest.sh#3 finding(s) waived`
asserts the real board's waiver **total**, and `0.3b` added a fourth
(`.aurora/waivers#lint-waive: overlap 0.3b 0.4c`), so the selftest exits 1 at
1 of 212 checks and `.github/workflows/ci.yml#./scripts/task_selftest.sh` runs it.
That waiver is uncommitted as of 2026-08-07, so CI goes red on the next push
rather than now. `IDEA-47` predicted this exact failure before it fired and named
the robust form: **give `lint` a flag that prints the waiver LIST**, so the test
asserts *which* pairs are waived — the property it wants, that a lint cannot
silently waive everything — instead of pinning a count that any future waiver
reddens. Changing `3` to `4` re-arms the same trap and is the staleness `TOOL-8`'s
own brief refuses to repeat ("deliberately no expected row tally here"). The cost
lands here because this row already owns both files; it is `IDEA-68` one step
upstream, since the waiver exists only because `0.3b` asserted a blast radius that
was false. The 2026-08-07 `airglow` pass reached the same disposition and wrote it
into a session-log paragraph — which is instance 1 of this row's own defect, and
why it is restated here instead.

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
parentheses (`` `crate/src/wasm_api.rs#[wasm_bindgen(js_name = setProjection)]` ``
is a valid citation, and is checked). This example used to be `camera.rs`'s
`cfg_attr` line, which `0.7b` deleted — and the gate reported it as an `anchor`
finding the moment it did, which is the convention working: an anchor that names a
deleted item fails loudly instead of rotting.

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
   prose — `.aurora/tasks.d/README.md#A leaf task unblocks nothing`.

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

### TOOL-15 — the frozen check misses the form an agent actually writes (promoted from `IDEA-75`, done 2026-08-07)

`TOOL-14` migrated 125 citations to `file#anchor` and left a gate behind so the
migration would stick: **no live section may cite a line number.** The gate has a
hole, and it is not in an exotic corner — it is in the form an agent reaches for
the moment a citation covers **two** lines.

**Measured this pass, not inferred.** `scripts/check_citations.sh` prints
`305 anchored citation(s), 0 findings` and `no live section cites a line number`,
exits 0, and is green in CI. Meanwhile the live `SETUP-3` notes inside
`## Parallel development (multi-agent)` cite `crate/src/camera.rs` at its two
`cfg_attr` lines as a single comma-separated pair. That section is **not** one of
the four entries in `scripts/check_citations.sh#FROZEN_SECTIONS=`, so it is live,
and the citation is a D24 violation the gate scores as clean. `TOOL-12` measured
the same thing from the other side on 2026-08-07 and filed `IDEA-75`.

*(This section deliberately writes every example form with letter placeholders.
Spelling one out with real digits would plant a finding inside the section that
exists to describe it — which is the trap `TOOL-14`'s own section avoids by
writing `file:line`.)*

**Why it escapes.** The frozen matcher is
`scripts/check_citations.sh#cites a LINE NUMBER`, whose pattern requires the
closing backtick **immediately** after `NNN` or `NNN-NNN`. A comma-separated pair
puts a `,` there instead, so the match fails and no finding is emitted. The
adjacent bare-continuation matcher has the same shape and the same gap. Nothing
is wrong with the anchor half: it checks 305 citations and still does.

**What done looks like.**

- A **comma-separated** line list in a live section is a finding: the
  `file.rs:A,B` form, the `file.rs:A,B,C` form, and the mixed `file.rs:A-B,C`
  form. That is the minimum, and the first is the measured case.
- Each new accepted form gets a **failing** `case_` in
  `scripts/check_citations.sh#--selftest`. The harness already exists and already
  runs ten cases, so this is one line per form. Per `TOOL-2`'s lesson, a
  pass-only addition would accept a matcher that was never wired up.
- The ten existing cases still pass unchanged. In particular
  `an anchor may contain # and spaces` and
  `an opaque id anchor already validates (reserved GUID form)` are D12
  reservations asserted as tests — a widened pattern that swallows an anchor
  containing digits after a colon would break them, which is exactly what that
  case is there to catch.
- `PLAN.md`'s live sections come out clean afterwards. The `camera.rs` pair in the
  `SETUP-3` notes is the one known instance; **re-run and fix whatever else the
  widened pattern finds**, and fix each by writing an anchor, not by deleting the
  citation.

**What it must not do.** Do not weaken the anchor check to make the frozen check
easier — they are independent and the anchor half is not implicated. Do not touch
`.github/workflows/ci.yml`: `TOOL-14` already wired the script in, and `SETUP-3`
declares that file. Do not migrate `ideas.tsv` citations here; that is `IDEA-80`,
which is a second input to this script and a separate scope.

**Ownership is why this beat the rows above it.** `scripts/check_citations.sh` is
declared only by `TOOL-14`, which is **done**, so `deps: TOOL-14` satisfies the
overlap rule on arrival and the row is claimable immediately. Nearly every row
above `IDEA-75` in the queue is parked on a file whose only declarer is
unreachable (`SETUP-3`, wave 8 — that is `IDEA-79`, now `decide`) or is contested
by an available row.

**Ordered before `TOOL-11` (D12), and the graph now says so.** `TOOL-11` adds an
always-on citations leg to `done`'s gate, which makes this script the check every
task passes through. Closing a blind spot before it becomes universal is cheaper
than after, and it is the same ordering argument D29 used to put `0.7b` ahead of
`2.1`, so `TOOL-11` gained `TOOL-15` as a dep rather than the ordering living in
prose. **Room left:** the widened matcher is where `IDEA-80`'s second input
(`ideas.tsv` rows cite code and nothing checks them) will attach, so keep the
citation-form matching in one function rather than inline in the `PLAN.md` pass.

### TOOL-19 — a wrapped citation is invisible to the whole gate (filed by `TOOL-15` 2026-08-07, done 2026-08-08)

`TOOL-15` widened the line-citation *form* and left the *unit* alone. The unit is
a line, and prose wraps at 80 columns, so a citation whose closing backtick lands
on the next line is matched by nothing.

**Measured, with the script as it stands after `TOOL-15`.** A two-line fixture
carrying a wrapped comma-pair citation and a wrapped **broken** anchor prints
`0 anchored citation(s), 0 findings` and exits 0. Both halves are blind, not one:
the anchor is never resolved *and* never counted, and the frozen check never sees
the digits. Three live citations are in this state in `PLAN.md` today — in the
`crate/tests/purity.rs`, `crate/src/kernel/topo/topology.rs` and
`crate/src/camera.rs` references inside `## Phase 0 — Substrate` and
`## Parallel development (multi-agent)` — and **two of them were written by
`0.7b` on the same day**, which is the point: an author cannot see a line break as
significant, and reflowing a paragraph moves it.

*(Placeholders again, for the reason `TOOL-15`'s section gives: a real example
written out here would be a finding inside the section describing it.)*

**Why this is the second dimension of `TOOL-15`, not a new idea.** `TOOL-15`'s
hole was "the pattern ends too early on one line". This one is "the pattern
cannot reach the next line at all". A widened alternation does nothing for it,
and the failure is quieter — a comma citation at least still *counted* as prose,
whereas a wrapped one silently reduces the anchor total, so the headline number
the checker prints is itself understated.

**What done looks like.**

- A citation split across a newline is matched, in both halves: a wrapped
  `path#anchor` resolves or reports, and a wrapped `file.rs:A` or `file.rs:A,B`
  in a live section is a finding.
- The finding names the `FNR` of the **opening** line. A reader given the closing
  line cannot find the citation.
- A **failing** `case_` per wrapped form — wrapped anchor, wrapped line
  citation — because all of them exit 0 today, which is the same standard
  `TOOL-15` and `TOOL-2` were held to.
- The three live instances above resolve or are fixed by writing an anchor.

**What it must not do.** Do not let the anchor's `[^`]+` cross a backtick — that
is the rule which keeps a colon inside an anchor from reading as a line number,
and `crate/src/model/georef.rs#EPSG:25832` is the case asserting it. Do not
reflow `PLAN.md` to dodge the matcher; the citation is what is wrong, not the
paragraph. A joined continuation must **not** span a blank line or a `## `
heading, or the frozen/live boundary stops being decidable — that boundary is the
whole of D24's historical exemption. And do not touch `.github/workflows/ci.yml`:
the script is already wired in.

**Ordered before `TOOL-11` (D12), recorded in the graph rather than here** —
`TOOL-11` gained `TOOL-19` as a dep, exactly as it gained `TOOL-15`, because
`TOOL-11` makes this script the gate every task passes through and a blind spot
is cheaper to close before it becomes universal than after. **Room left:** the
join happens before matching, so `IDEA-80`'s second input (`ideas.tsv` rows cite
code and nothing checks them) still reaches the same two `scan_` functions and
still needs no new regex — a TSV row is one physical line, so it simply skips the
join.

**Widened 2026-08-07 by D32: also drop `"## Baseline: what exists today"` from
`FROZEN_SECTIONS`.** `TOOL-20` moves that section out of `PLAN.md` into
`BASELINE.md`, after which the entry in
`scripts/check_citations.sh#FROZEN_SECTIONS` names a heading that no longer
exists. This is folded in here rather than given to `TOOL-20` because
**`TOOL-15` and this row already share the file and `TOOL-20` should not become
a third declarer** of a script another agent is editing right now — the same
judgement D31 asks for, made in the direction that keeps the co-declarer count
down. The `TOOL-20` dep this row gained is an **ordering** constraint, not a
shared file: removing the entry *before* the section moves makes the baseline
section live and fires all five of its frozen line citations at once — two into
`crate/src/scene.rs`, one into `crate/src/renderer.rs` and two into
`crate/src/geometry/primitives.rs`. The reverse gap is harmless — an entry
matching no heading is inert, not a
finding — so there is no hurry between the two, only a direction. **Check the
selftest**: `scripts/check_citations.sh#frozen exemption ends at the next section`
uses a section heading in its fixture, so confirm it does not depend on the
removed entry specifically.

### TOOL-30 — `check_citations.sh` is clean only on CI's shellcheck (filed by `TOOL-11`, 2026-08-08) — done 2026-08-08

**The evidence, measured 2026-08-08 on the machine this repo is developed on.**
`shellcheck 0.11.0` reports **19 SC2016 findings** in `scripts/check_citations.sh`,
all of them in the `--selftest` fixtures, all the same shape: a single-quoted
fixture line containing a backticked citation, e.g. the argument on
`scripts/check_citations.sh#The band is in`. CI apt-installs whatever
`ubuntu-latest` ships and emits none of them, so
`.github/workflows/ci.yml#shellcheck scripts/*.sh` is green while a local run is
not — the gate and the machine disagree about the same file.

**Why it is a blocker and not a nit.** `TOOL-11` made `done` shellcheck the
finishing row's own scripts, so **no future row that owns
`scripts/check_citations.sh` can be completed** until these are cleared: it would
refuse on 19 findings the claimer did not write. `TOOL-11` itself was unaffected
only because it owns `task.sh` and `task_selftest.sh`, which are clean at 0.11.
The second cost is dated rather than hypothetical: the finding set grows with the
runner image, so CI turns red one day for a change nobody made.

**What done looks like.** `shellcheck scripts/check_citations.sh` exits 0 on
0.11, `--selftest` still passes unchanged, and the fixtures still assert exactly
what they assert now. The mechanical fix is the one `TOOL-11` already applied to
`scripts/task_selftest.sh#write_fixture_script`: build a fixture body from a
**quoted heredoc** rather than from single-quoted `printf` arguments, so a
fixture that must contain `$` or a backtick is not read as a defect in the file
that writes it.

**What it must not do.**

- **Do not silence this with a blanket `# shellcheck disable=SC2016`.** The
  finding is real for ordinary code and the file has ~19 places where an author
  could genuinely mean an expansion; a file-level disable buys the clean run by
  giving up the check everywhere in it.
- **Do not pin CI's shellcheck to an old version.** That reverses which of the
  two readers is authoritative and leaves every agent machine red instead.
- Do not touch `.github/workflows/ci.yml`: nothing there is wrong, and the row's
  `files` column is deliberately one file.

**One trap to carry over**, also from `TOOL-11`: a comment line that *opens* with
`# shellcheck` parses as a directive, not prose (SC1073/SC1072). Keep the word
mid-line when writing about the tool.

**What shipped, 2026-08-08.** The recommended fix, applied to all 26 cases:
`scripts/check_citations.sh#body on stdin` now takes the fixture PLAN.md on
**stdin** from a `<<'PLAN'` heredoc instead of as trailing single-quoted
arguments, so the quoting happens once at the delimiter and a backtick in a
fixture is data rather than a candidate expansion. `shellcheck 0.11.0` exits 0 on
the file (19 → 0), CI's older build is unaffected because the findings it never
emitted are simply gone, and the selftest still reports **26 passed, 0 failed**
with every case name and body byte-identical to before. Two notes for whoever
edits these fixtures next, both written into the file: the heredoc bodies and
their delimiters are **unindented on purpose** — the scanner anchors headings at
`/^## /`, and `<<-` strips tabs only, never spaces — and `case_` now refuses with
a named failure when stdin is a terminal, because the one hazard the argument
form did not have is a case written without its heredoc, which otherwise blocks
on stdin with no message. `.github/workflows/ci.yml` was not touched.

### TOOL-31 — clippy has never seen the JS boundary (filed by `2.1a`, 2026-08-08) — done 2026-08-08

**The evidence, measured 2026-08-08.** `pnpm lint:core` runs
`cargo clippy --manifest-path crate/Cargo.toml --all-targets` on the **host**,
where `renderer.rs`, `scene.rs` and `wasm_api.rs` are not compiled at all —
`lib.rs` gates all three to `wasm32`, which is the same fact `crate/tests/purity.rs`
exists because of. The wasm leg that *does* compile them, in
`.github/workflows/ci.yml#cargo clippy (wasm32)` and in `scripts/task.sh`, was
`cargo check`, which runs no lints. So **no lint had ever run over those three
files**, including every `#[wasm_bindgen]` signature the chrome talks to.
(The CI step is cited under its post-`done` name; before this row it was
`cargo check (wasm32)`.)

Not inferred: `2.1a` wrote `const OBJECT_HANDLE_TS: &'static str` — a plain
`clippy::redundant_static_lifetimes` — and `pnpm lint:core` passed clean. It was
found by running clippy against the wasm target by hand, which nothing in the
repo does.

**What done looks like.** The wasm leg of `scripts/task.sh done` and of CI's
`rust` job is `cargo clippy --manifest-path crate/Cargo.toml --target
wasm32-unknown-unknown -- -D warnings` instead of `cargo check`. Clippy implies
a check, so this is a strict widening and the leg keeps its current meaning.

**What shipped, 2026-08-08.** Exactly that, in both places: `scripts/task.sh#wasm32 build or lint`
and `.github/workflows/ci.yml#cargo clippy (wasm32)`. Re-measured immediately
before the change on this tree — **zero** warnings, 2.4 s warm — so the third
confirmation cost nothing either.

**The widening was shown to bite, not assumed to.** "Clippy implies a check" says
the new leg is no weaker; it does not show it is stronger, and a leg that gained
nothing measurable is not worth a row. So `2.1a`'s exact defect —
`pub const HANDLE_TS: &'static str` behind `#[cfg(target_arch = "wasm32")]` — was
put in a throwaway crate outside this repo and both commands run against it:
`cargo check --target wasm32-unknown-unknown` **exit 0**, `cargo clippy --target
wasm32-unknown-unknown -- -D warnings` **exit 101**, naming
`clippy::redundant_static_lifetimes`. That is the whole row in two numbers. It
was done in `/tmp`, not by editing a crate file, because this row owns no Rust
file and a gate test must not need one.

Two strings in the leg are load-bearing and
were kept deliberately: `scripts/task_selftest.sh` asserts the green line
`wasm       OK` and asserts that the refusal contains `wasm32 build`, so the
label and that prefix are a contract with a file this row does not own. The
refusal now reads `wasm32 build or lint`, which keeps the prefix and names what
actually widened. The selftest's `wasm_fail` fixture is a type error, which
clippy reports as readily as `check` did, so both directions of that case still
prove what they claim.

**Adoption is free today, and that is why the row is worth taking now.**
`cargo clippy --target wasm32-unknown-unknown` was run on 2026-08-08 and emitted
**zero** warnings, so the change goes in without a cleanup pass attached. The
cost grows with every line written into those three files unlinted.
Re-measured the same day by `TOOL-24`, which rewrote the descriptor construction
in `renderer.rs` and `scene.rs` and added a `const fn` to the latter: still zero,
still free — but that is the second confirmation, not a standing property.

**What it must not do.** Do not add `--all-targets` to the wasm leg: `crate/tests`
are host tests and `cargo check` does not build `#[cfg(test)]` on that target
anyway (D39), so it would buy nothing and slow the leg. Do not drop the host
clippy run — it covers the ~40 pure modules and this covers three. Do not touch
`crate/Cargo.toml` or `package.json`: the wasm leg has deliberately never had a
`pnpm` script (`ci.yml` says so at that step), and `package.json` is `SETUP-3`'s.

**Room left (D12):** `SETUP-3` splits the crate so that `aurora-wasm` is its own
package, at which point this leg becomes `-p aurora-wasm` rather than
`--target`. That is a one-argument change either way, which is why this row does
not wait for it — and `SETUP-3` gained a dependency on this row so the two land
in that order.

**The "second hole" `3.7` recorded here was already closed when it was written —
checked before acting on it, 2026-08-08.** The note said `done` runs no
`pnpm typecheck`, so a row owning a `src/lib/**` file can complete with the
TypeScript broken, and asked this row to decide whether a `typecheck` leg is
worth the wasm build it needs to be honest. It is not this row's to decide:
`TOOL-11` had already shipped exactly that leg — `scripts/task.sh#row_owns_web_input`
gates it, and it runs `pnpm build:wasm:dev` **before** `pnpm typecheck` for
precisely the stale-`pkg/aurora.d.ts` reason the note gives. The dates settle
it rather than the reading: `TOOL-11`'s marker is 14:22:21Z and `3.7`'s is
16:33:05Z, two hours later, and `3.7` owns `src/lib/aurora/state.svelte.ts`, so
the predicate was true and the leg ran on its own `done`. So the trade named
here is decided and paid: the leg exists, is scoped, and costs minutes only to
rows that own a web input. Nothing was changed for it, and the three rows queued
on `state.svelte.ts` (`1.5`, `F2`, `1.4`) are already covered.

What the episode does show is a coordination failure worth naming, because it is
cheap to repeat: a finished row wrote a defect into an **unclaimed** row's design
notes from a premise it never re-read against the tree, and the next agent to
claim that row inherits it as an instruction. `show`/`claim` print the section,
so the cost lands on the claimer. Re-measure a note before implementing it.

### TOOL-32 — `pick.rs` justifies a live design decision with evidence `0.5c` retired (filed by `0.5c`, 2026-08-08) — done 2026-08-08

**The evidence.** Two comments in `crate/src/pick.rs` argue for the scale-free
edge-on test by naming a case that no longer occurs.
`crate/src/pick.rs#fn front_facing` says an absolute determinant epsilon makes any
triangle under ~1e-4 m on a side permanently unpickable, "a real case here, since
tessellating an arc at `Tolerance::linear` produces exactly such slivers", and
`crate/src/pick.rs#fn a_millimetre_sliver_is_still_pickable_head_on` repeats it —
"Arc tessellation at `Tolerance::linear` produces triangles this thin routinely".
Since `0.5c` (**D47**) an arc is refined at `ChordBudget`, 1 mm by default, which
puts ~0.087 m chords on a 1 m quarter-arc and 0.038 m on the quadrant of a 50 mm
fillet. Nothing in the crate tessellates at `Tolerance::linear` any more.

**What done looks like.** The *design* is untouched — `|d . n_hat| <= angular` is
right, and this row exists precisely so that a later reader does not "simplify" it
after finding its stated reason false. The two comments state a case that is
actually reachable (a millimetre-wide mullion face at metre scale is one; a
tessellated arc is not), or say plainly that the guard is defensive, and the test
keeps its 1e-6 scaling with its own justification. Grepping `Tolerance::linear`
in `pick.rs` returns nothing that claims tessellation produces it.

**What it must not do.** Do not change `front_facing`, its tolerance, or any
assertion — this is a false premise under a correct conclusion, and rewriting the
conclusion is a behaviour change nobody has asked for. Do not touch
`kernel/tess.rs` (`0.5c`'s, and done) or `crate/src/gumball.rs` / `crate/src/snap.rs`
(`3.0a`'s): the claim is only in `pick.rs`.

**Shipped (2026-08-08).** Comments only — no code, no tolerance, no assertion
moved. The argument is now stated as arithmetic over sizes the model already
carries: `|det| = 2 * area * |sin|`, so a constant `eps` tests `eps / (2 * area)`,
which at `1e-8` is ~3e-10 rad on a 10 m x 3 m wall panel's triangle and 1e-2 rad
(0.57°) on a millimetre-square detail face — seven orders apart and straddling
`Tolerance::DEFAULT_ANGULAR` in both directions, so the constant is *stricter*
than asked on large triangles and loose on small ones. The ~1e-4 m
total-invisibility endpoint is kept but labelled defensive, since nothing here
was shown to produce such triangles. The retired example is named as retired and
the reader told not to restore it: refinement chords at `ChordBudget`
(~87 mm on a 1 m quarter-arc, ~20 mm on a 50 mm fillet quadrant), and under
`0.5b` a curved edge did not tessellate at all — so the example was never true,
not merely stale. One thing deliberately NOT done: the test's name says
*millimetre* where its triangle is 1e-6 m. It is cited twice as a D24 anchor
(here and in `0.5c`'s section), so renaming it is a PLAN.md edit in another
task's section for a cosmetic gain; instead the comment states the true size,
says the name records the reachable *case*, and warns that raising the scale to
1e-3 makes the regression vacuous (`|det|` becomes 1e-6 and the textbook epsilon
passes).

### TOOL-45 — D47's chord bound is written twice (filed by `3.6`, 2026-08-08) — done 2026-08-08

**The evidence.** A private `chord_count` in `crate/src/command/tools/circle.rs`
computed `n = ceil(TAU * sqrt(radius / (8 * b)))`, which is D47's own bound
`n = ceil(span * sqrt(max|r''| / (8 * b)))` specialised to a circle. The
tessellator computes the same thing at `crate/src/kernel/tess.rs#fn segment_count`,
and `3.6` could not call it: it is private, and it takes a `Curve` — a *carrier*,
which a drawing tool does not have, because the drawn circle is a chorded polygon
precisely because no `Surface::Cylinder` exists yet (D17). So the formula that
D47 froze now lives in two files, and the two must agree: the whole point of
chording a drawn circle at `ChordBudget::DEFAULT` is that it matches the arc the
tessellator would draw in its place. A change to one is silent in the other.

**What done looks like.** One public entry point on the budget itself — the
shape suggested by D47's wording is `ChordBudget::segments_for(span, max_der2)`,
returning `Option<usize>` with the same `MAX_SEGMENTS` refusal
`segment_count` already applies — with `segment_count` calling it and
`chord_count` deleted in favour of it. `circle.rs`'s tests that pin the count
(`the_polygon_stays_within_the_chord_budget`, `the_chord_count_is_not_generous`)
must still pass unchanged: they assert the *property*, not the formula, which is
what makes this a safe refactor rather than a rewrite.

**What it must not do.** Do not change the bound, the default, or
`MAX_SEGMENTS` — D47 is settled, and this row is about where the arithmetic
lives. Do not make `Circle` build a kernel `Curve` to reach the existing
signature: that is a carrier the drawing layer has no business constructing, and
it would put `Arc` in a tool that D17 says cannot yet extrude one. Do not widen
this into "the screen-adaptive budget" — that is a different *value*, and
`ChordBudget`'s notes already say it needs no signature change.

**D12 room.** A public `segments_for` is exactly the entry point the
screen-adaptive budget on the roadmap will want, since it takes the budget as an
argument rather than reading a default.

**Shipped 2026-08-08 (`isochasm.20260808-204151-e85`).** The brief's shape,
unchanged: `crate/src/kernel/tess.rs#pub fn segments_for` takes `(span,
max_der2)` on the budget and carries D47's derivation, the `MAX_SEGMENTS`
refusal and a doctest. `segment_count` kept only the part that needs a carrier —
sampling `der2` at `CURVATURE_PROBES` for `max|r''|` — and hands two scalars
over; `chord_count` is gone, and `commit` calls
`ChordBudget::DEFAULT.segments_for(TAU, radius)` directly. The bound, the
default and the ceiling are byte-for-byte D47's: 1062 core tests pass with no
count anywhere changed.

**Two things the brief did not settle.** The `.max(MIN_CORNERS)` clamp stayed in
`circle.rs` rather than moving into `segments_for`: "a chord span needs at least
one chord" is the bound's rule and "a ring needs at least three corners" is the
polygon's, and a tessellator asking for one chord on a straight edge must keep
getting `Some(1)`. And a **behaviour** difference between the two copies had to
be reconciled — `chord_count` compared against the ceiling *before* the cast to
`usize` while `segment_count` casts first and relies on saturation. The
survivor is `segment_count`'s: both refuse the same inputs (a float-to-int cast
saturates rather than wrapping, so any count too large for `usize` lands above
the ceiling), but only the cast-first form also refuses the intermediate that
overflows to `inf`, which no comparison made afterwards can catch.
`a_circle_past_the_chord_budget_is_refused`'s `1e300` case still passes and its
comment now says why.

**On "the tests pass unchanged".** Both count-pinning tests still assert exactly
what they asserted, at the same radii, but `the_chord_count_is_not_generous`
could not keep *calling* a function the row deletes: it now counts corners off
the drawn curve, which tests the call site's specialisation rather than a
helper, and `a_circle_past_the_chord_budget_is_refused` asks the budget directly
at radii too large to draw cheaply. Two new tests in `tess.rs` pin the property
this row exists for — `the_scalar_bound_and_the_carrier_bound_are_one` (the
`(TAU, r)` count equals `segment_count` of the same full circle, for four radii)
and `the_scalar_bound_refuses_what_it_cannot_measure`.

### TOOL-46 — D35's fmt boundary is invisible until after the damage (promoted from `IDEA-143`, triage pass 2026-08-08) — done 2026-08-08

**The evidence.** D35 records the rule — in the shared tree, crate-wide
`cargo fmt` reformats other agents' dirty in-flight files — but only in the
decision table and the worktree notes, which nothing makes an agent read before
formatting. What an agent does read first, `AGENTS.md#Commands`, lists only
`pnpm lint:core` (check-only, safe), and `scripts/task.sh` prints its per-file
rustfmt advice (`TOOL-5`'s fix) only *after* a fmt leg has failed. The cost is
measured twice: `0.4d`'s session recorded that a crate-wide fmt would have
reformatted two other agents' dirty files (that record became D35), and on
2026-08-08 a session ran one with 8 dirty files belonging to three live claims
(`IDEA-143`). The correction on `IDEA-143` confirms the gap is unowned:
`TOOL-22`, which owned `AGENTS.md`, was cut under D41, and `TOOL-28`/`TOOL-29`
shipped without touching the file.

**What done looks like.** The rule sits where an agent reads before acting:
`AGENTS.md#Commands` carries a table row or a short paragraph beside the table
stating that formatting in the shared tree is per-file only — `cargo fmt --`
on files your claim owns, never crate-wide — and citing D35. A reader who has
loaded only `AGENTS.md` knows the rule before the session's first format.

**What it must not do.** `AGENTS.md` is the entire file set. Do not touch
`scripts/task.sh` — `TOOL-31`, `TOOL-40` and `SETUP-3` queue on it, and its
post-failure advice already names offending files. Do not add a checker or a
lint leg: D41 cut process tooling, and the failure here is pre-action
ignorance, not missed detection. Do not restate D35's worktree escape hatch —
cite it, the way D41 left it recorded (the technique is by-hand now).

**Shipped 2026-08-08 (`ribbon.20260808-201602-0a3`).** `AGENTS.md#Commands` gained
both halves: a table row for `rustfmt --edition 2021 <your files>` and a
`### Format per file, never crate-wide (D35)` subsection above the `npx` one.
**Two corrections to the brief, both measured, not argued.** The brief's
`cargo fmt -- <files>` **does not scope**: `cargo fmt` takes no path argument at
all, so the documented command is `rustfmt` directly — which is also what
`task.sh done` advises (`TOOL-5`), so the two agree rather than offering two
recipes. And a *new* sharp edge the rule did not cover: `rustfmt` descends into
the modules a file declares, so `rustfmt` on a `mod.rs` you own rewrites every
child module too — verified in a throwaway copy under `/tmp` (a deliberately
mangled `geometry/seed.rs` was reformatted by a run naming only
`geometry/mod.rs`), and `--skip-children` is nightly-only, rejected by stable
rustfmt 1.9 with or without `--unstable-features`. Hence "name the leaf files,
and read `git status` afterwards". Nothing in `scripts/task.sh` was touched.

### TOOL-48 — the wrong-owner warning cannot fire, because nothing tells an agent to pass its id (filed by `TOOL-40`, 2026-08-08) — done 2026-08-08

**The evidence, measured while shipping `TOOL-40` the same day.** `done` and
`release` now warn when the claim they are finishing belongs to another agent
(`scripts/task.sh#warn_foreign_claim`), and they resolve the caller from the
three sources `claim` uses: the argument, `AURORA_AGENT`, then the one session
recorded today. In this repo, on a normal day, **all three fail**. `AGENTS.md`
and the `task-coordination` skill both spell the commands `./scripts/task.sh
done <id>` and `./scripts/task.sh release <id>` — no caller — so there is no
argument. `AURORA_AGENT` is empty (`env` showed no `AURORA` variable at all
during `TOOL-40`, the fourth such measurement after D37's three). And
`.aurora/session/` held eight stems recorded that day, so the last resort
refuses to choose by design. Resolution therefore yields nothing, and
`TOOL-40`'s rule for nothing is to stay silent. The guard is real, tested and
unreachable by the recipe every agent actually types.

**What done looks like.** The two recipes in `AGENTS.md` name the caller —
`./scripts/task.sh done <id> <your session id>`, likewise `release` — with one
clause saying why: it is what lets the tool tell "my claim" from "the id I
mistyped", and it warns rather than refuses, so a deliberate stale-claim
takeover still works. The `claim` recipe already passes the id explicitly and is
the pattern to match, including D37's reason for passing it rather than
exporting it.

**What it must not do.**

- **`AGENTS.md` is the whole file set.** `scripts/task.sh` is not yours:
  `SETUP-3` queues on it, and the warning, its help text and `session`'s hint
  already shipped under `TOOL-40`.
- **Do not make the argument sound mandatory.** It is not, and it must not
  become so (`TOOL-40`: resolution failing is a reason to say nothing, never to
  block a completion). An agent that omits it gets today's behaviour.
- **Do not restate the warning's wording** — it belongs to `scripts/task.sh` and
  rewording it must not turn a document red.
- The `task-coordination` skill's command table has the same gap and is **not**
  in this row's files: it is owned by `TOOL-10`, `TOOL-21` and `TOOL-28`, all
  done, so a row taking it would need three overlap waivers for one line. Fold
  it into the next row that legitimately owns that file instead. `AGENTS.md` is
  the half that matters: it is the one file every session reads unconditionally.

**Shipped 2026-08-08 as `AGENTS.md#Finish the claim, and name yourself`**, a
subsection at the head of "Ending a session" (before the commit recipe, which
already begins "After `done`"), plus one forward clause on the claim paragraph
so the id is kept rather than re-minted at the end.

**The brief's premise was half wrong, in the direction that made it worse.**
`AGENTS.md` did not spell `./scripts/task.sh done <id>` with no caller — it did
not spell the command *at all*, naming `done` only in prose ("`done` it", "After
`done`"). So every agent's typed recipe came from the `task-coordination` skill,
which this row may not edit, and `AGENTS.md` had no line for a caller to be
absent from. The new subsection is therefore the file's first `done`/`release`
invocation, not an amendment to one.

**Written against the parser, not the prose.** `scripts/task.sh#cmd_done` takes
the caller as a bare word anywhere among its flags (a word starting with `-` is
still a usage error, so a mistyped flag cannot become an owner), and `release`
takes it second; `scripts/task.sh#warn_foreign_claim` returns silently on an
unresolved caller and on a matching stem. Hence the two claims the text makes —
"same position `claim` takes it" and "warns and never refuses" — and hence the
paragraph saying omission is allowed, which keeps the argument optional as the
brief requires. The recipe was then run as written: this row's own completion
was `done TOOL-48 pulsation.20260808-202905-ee4`, which warned about nothing
because the stems matched. `scripts/task.sh` and the skill's command table were
not touched.

### TOOL-13 — row order is the priority signal and nothing checks it (promoted from `IDEA-46`, 2026-08-06)

*Cut from the board 2026-08-08 under D41 — replaced by a one-time reorder plus
the standing rule that `tasks.tsv` file order IS the priority list. Not
claimable; the brief below is kept in case it is ever re-filed.*

`.aurora/tasks.d/README.md#There is no priority column` states the scheduling rule: there is no priority column,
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

- It is the case `.aurora/tasks.d/README.md#A leaf task unblocks nothing` **already** states in prose — "a leaf task unblocks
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

#### What landed (2026-08-07, as `keogram`)

Done as specified, with **one deliberate departure**: the literal
`3 finding(s) waived, 0 finding(s)` this brief asks both skills to state was not
written into either. The argument and its measurement are in the Session log entry
for this row; in short, the count is already 4 and
`scripts/task_selftest.sh#3 finding(s) waived` is **red today** for pinning it, so
the skills describe *which* number means clean (the last one, the unwaived count)
rather than quoting a figure that decays. The D12 note above was honoured: both
skills say `lint` reads "the coordination files", not `tasks.tsv`. `TOOL-16` is
the successor this note predicted.

### TOOL-17 — CI runs `task.sh lint` as its own step (D31, promoted from `IDEA-52`, 2026-08-07)

*Cut from the board 2026-08-08 under D41 — implemented directly in that
session: CI runs `./scripts/task.sh lint` as its own step. Not claimable; the
brief below is kept as the record.*

**The evidence.** `.github/workflows/ci.yml#run: ./scripts/task_selftest.sh` is the
only thing in CI that reaches `.aurora/tasks.tsv` or `.aurora/ideas.tsv`, and it
reaches them **transitively**: `scripts/task_selftest.sh` copies the real files
into its lintbox and asserts they lint clean, as one case among 212. So a genuine
graph defect — an overlap with no dependency path, a duplicate idea id, a promoted
row naming a task that does not exist — surfaces in CI as a failure of the *test
harness*, with the `FINDING` lines buried in an indented output dump under a check
named after the selftest rather than after the thing that broke. The failure is
caught; it is just described as the wrong problem.

*(Both real-file assertions were deleted by `TOOL-60` on 2026-08-09: the step
this row added is now the only reach, which is the arrangement the brief argues
for. The transitive reach described above no longer exists, and the anchor that
used to name the assertion went with it.)*

That is not hypothetical, and this session is the instance: a concurrent
`idea-capture` append produced duplicate `IDEA-86` and `IDEA-87` ids, which
`./scripts/task.sh lint` named in two lines. Had it reached CI instead, it would
have read as one selftest case failing.

**Why it is claimable now.** `ci.yml` is co-declared by `TOOL-2`, `TOOL-6` and
`TOOL-14`, all done, and by `SETUP-3` in wave 8. Under **D31** that is legal rather
than a freeze, and the ordering `TOOL-2 -> TOOL-6 -> TOOL-14 -> TOOL-17 ->
SETUP-3` is a real dependency chain, so `lint`'s own overlap rule passes. `SETUP-3`
gained the dependency when this row was filed.

**What done looks like.**

1. A step in the `scripts` job that runs `./scripts/task.sh lint`, named for what
   it checks, failing on the command's own exit code. `lint` already exits nonzero
   on an unwaived finding, so this is a **step, not a new checker** — no new script
   and nothing added to `scripts/`, which `TOOL-9` owns.
2. The step's failure output is the `FINDING` lines themselves, at the top level of
   the log rather than nested inside another check's dump.
3. `task_selftest.sh`'s existing real-board case **stays**. It is not redundant:
   it pins that `lint` *can* pass on the real files as part of the harness's own
   contract, and deleting it would make the selftest's board fixtures the only
   thing it ever runs against. Two checks for one property is usually the smell
   `TOOL-10` was filed about; here they check different things — that the linter
   works, and that the board is clean.

**What it must not do.**

- **Do not touch `scripts/task.sh` or `scripts/task_selftest.sh`.** Both are
  `TOOL-9`'s and it is a live row. If `lint`'s output needs reshaping to satisfy
  item 2, report that rather than editing it — the step can pass through whatever
  `lint` prints today.
- **Do not add a Node step or a `pnpm` dependency to reach it.** `lint` is `awk`
  and `grep`, the same property D23 protects for `done`, and the `scripts` job is
  deliberately the one that does not build the crate.
- Do not fold it into the existing `check_citations.sh` step. They gate different
  files and a combined step reintroduces exactly the attribution problem above.

**Room left (D12).** `TOOL-13` will make row order a finding and `TOOL-9` will make
`show` surface cross-references; both extend `lint` rather than adding a checker,
so a step that runs `lint` needs no change when they land. Naming the step after
the *files* it gates rather than after today's rule list is what keeps that true.

### TOOL-40 — `done` and `release` compare no owner (filed by `TOOL-28`, 2026-08-08) — done 2026-08-08

*Numbered 40 rather than 34–37: four attempts at `max+1` collided with a
concurrent session allocating by the same rule, inside seconds each time. Task
ids need only be unique — gaplessness is an `IDEA-*` rule (`lint`'s ideas
section), because a hole there is a row a whole-file write dropped.*

**The evidence, and it is now an asymmetry rather than a gap.** Since D53
`claim` refuses an owner naming nobody, while `cmd_done` and `cmd_release` in
`scripts/task.sh` read **no owner at all** — neither takes a `who`, neither
compares one. `task_selftest.sh` says so in a comment beside the D33 cases:
*"`release` and `done` compare no owner at all and so accept it already."* That
was deliberate for the case it names (an agent that died and came back under a
fresh session id must still finish its own claim), but the consequence is
unguarded in the other direction: a mistyped id finishes **another agent's**
task, releasing their lock and writing a completion marker under your name, and
nothing says a word. `TOOL-28` could not fix it — its brief reads "No new
checker. `claim` gains a check; nothing else does."

**What done looks like.** `done` and `release` resolve the caller the way `claim`
now does (argument, `AURORA_AGENT`, then the one session recorded today) and
print a warning to stderr when the resolved stem differs from the lock's owner,
naming both. Both still succeed. A selftest case per direction: a different stem
warns, the same stem under a *different session* stays silent (D33's
died-and-came-back case, already asserted — keep it green).

**What it must not do.**

- **Never refuse on a mismatch.** Stale-claim takeover is the documented recovery
  path in `AGENTS.md` and the `task-coordination` skill — "confirm with the user,
  then `release` and re-claim" — and it is by definition performed by an agent
  that does not own the lock. A refusal here breaks the repo's only recovery.
- **No new checker, and do not touch `next`/`status` output** (`IDEA-105`,
  `IDEA-117` pull that in opposite directions).
- **Do not make the owner argument mandatory** on either command. Resolution
  failing is not a reason to block a completion; it is a reason to say nothing.
- `AGENTS.md` is nobody's file; if the warning needs documenting, say so in the
  report rather than editing it.

**Save this file by replacing it, not by rewriting it in place** (measured by
`arcus` while finishing `2.3a`, 2026-08-08). Bash reads a running script
incrementally, by byte offset into the *open file*, so an in-place save while
another agent is mid-`done` re-points that offset into the new text: my `done`
printed `DONE 2.3a`, its PLAN/SESSIONS instructions and the newly-unblocked list,
then died with ``syntax error near unexpected token `)' `` blamed on this file's
very last line — the `esac` closing `scripts/task.sh#case "${1:-status}" in` —
which is nowhere near anything that could have failed. The completion was real and complete; only the
exit was noise, and the next agent to see it will not know that. `mv`ing a
finished temp file over this one swaps the inode instead, and every already-open
reader keeps the version it started with. Applies to `task_selftest.sh` equally.

**Shipped** (`picket.20260808-194704-057`, 2026-08-08). Two functions, both in
`scripts/task.sh`: `scripts/task.sh#resolve_caller` reads the same three sources
`claim` reads and returns **empty** instead of refusing, and
`scripts/task.sh#warn_foreign_claim` prints the mismatch. `done` takes the caller
as an optional bare word after the id (`done <id> [who]`, mirroring
`claim <id> [who]`) and checks **before** the verification legs, not after: that
is the last point at which the completion can still be interrupted, and it is the
only placement that also fires on the *refusal* path, which is precisely when an
agent is about to go and edit files belonging to a task that is not theirs. That
placement is knowingly against D41's "warnings print last" finding, which was
measured on `claim`, where nothing is destroyed and ~45 lines of `show` follow.

Three things a later reader will otherwise re-litigate:

- **The anchor string is `not by you`**, and both directions are asserted against
  it — a different stem prints it, another *session of the owning stem* must not
  (D33). Verified non-vacuous by running the suite against three broken copies:
  warning removed → 8 red; stem compare replaced by full-id compare → exactly the
  2 silence checks red; refuse-instead-of-warn → the 5 "still succeeds" checks red.
- **A mistyped flag must not become an owner.** `-*` is still an unexpected-option
  usage error, and a *second* bare word is one too, so the positional caller
  cannot swallow a typo.
- **It fires less often than it looks.** With `AURORA_AGENT` dropped by the
  harness (measured empty here again) and two or more sessions recorded today —
  this repo's normal state — the caller resolves to nothing and the check is
  silent by design. So it bites only when an agent *passes* its id. `session`'s
  hint now says so; `AGENTS.md` and the `task-coordination` skill still write
  `done <id>` and `release <id>` with no owner, and neither is this row's file.

### TOOL-47 — `done` cannot say whose breakage it is refusing (filed by `TOOL-31`, 2026-08-08) — done 2026-08-08

**Shipped: `--wait`, with exit 4 as the thing it reports.** The brief asked for
one of two shapes and the answer is both halves of one mechanism, because the
smaller one is a strict part of the larger. `--wait` cannot poll without first
knowing whose break it is — polling blind would spin on your own red code — so
the attribution the brief calls "no new logic" had to be written either way; and
having written it, a wait that expires still has to *say* it expired without the
reader parsing prose. That is the exit code. Picking the exit code alone would
have left the measured cost — twenty tool calls, forty-five minutes, a context
window full of somebody else's build errors — entirely unpaid, since re-running
`done` by hand on a distinct exit code is exactly what those twenty calls already
were.

**The attribution, in `scripts/task.sh#foreign_breakage`.** It answers yes only
when *every* file `offending_files` named is outside the finishing row's `files:`
column **and** inside some other **live** claim's. Three refusals to answer, each
of which is a case where a confident wrong answer is worse than none:

- **no file named** — a failing assertion prints a panic line, not a `-->` span,
  so most `cargo test` failures land here;
- **one named file is yours** — one is enough, whoever else also owns it;
- **one named file is in no live claim** — a stale edit by an agent that has
  since released, or `0.4l`'s deleted path, is not evidence of anything.

Ownership goes through `shared_files`, so a row owning a directory owns the files
under it, exactly as `lint` and `claim` already read the column.

**The `citations` warning above is honoured by leg, not by hope**
(`scripts/task.sh#leg_is_attributable`). Attribution is computed for `tests`,
`clippy`, `fmt` and `wasm` and for nothing else, because those four are the only
legs whose output is in a form `offending_files` parses. On the others the
refusal now *says* it cannot attribute, rather than staying silent in a way that
reads as guilt.

**`--wait [secs]`** re-runs the **whole** gate, not the leg that went red:
`TOOL-31` watched a neighbour break `tests` → `clippy` → `rustfmt` → `tests` →
`clippy` in sequence, and a completion has to be backed by one full green pass
whichever attempt produced it. It costs no more than the manual retry it
replaces. Default 300 s, ceiling 3600 s, 15 s between attempts; the loop stops
the moment a failure names a file the row owns, which is what makes the flag safe
to pass by habit. `--wait` with `--force` is a **usage error** — accepting the
pair would let it mean "wait, then spend the overrode-a-red-gate marker on bad
timing anyway", which is the outcome this row exists to prevent.

**Non-vacuity, both directions** (`scripts/task_selftest.sh`, 439 checks): the
suite was run against two mutants. Making `leg_is_attributable` always refuse
fails 11 checks (the feature goes inert); dropping the own-files guard fails 5,
led by *"a breakage in a file the row OWNS still refuses exactly as before"* —
the check the brief demanded. The `--wait` success case is real, not simulated:
a background writer greens the fixture crate five seconds in and `done` completes
on attempt 2.

**Left for whoever wants it, not done here.** `blame_context`'s output is still
printed in full on a foreign refusal — the verdict moved to the first line, the
detail did not move anywhere. Trimming it is a readability change with no
measurement behind it yet.

**The evidence, measured while finishing `TOOL-31`, 2026-08-08.** That row owns
`scripts/task.sh` and `.github/workflows/ci.yml` and **not one line of Rust**.
Its `done` was refused about twenty times across roughly forty-five minutes. Not
once did a refusal name a file it owned: every one named `crate/src/persist/*`,
`crate/src/kernel/topo/*`, `crate/src/model/*` or `crate/src/geometry/objects.rs`
— the live claims of `F1`, `2.3` and `1.5`, mid-edit in the shared tree. The
refusals walked the gate as those agents worked: `tests` → `clippy` → `rustfmt`
→ `tests` → `clippy`. The row completed only when its three neighbours happened
to finish. Nothing about the change under test ever failed.

**The sharp part is that `done` already knows.** `scripts/task.sh#Files named in the output:`
prints `offending_files`, `blame_context` then prints the live claims and their
`files:` lists, and the text under them reads *"If the failure above is in a file
you do NOT own, it is not your break."* The tool computes the attribution,
prints it — and then refuses in exactly the same words, with exactly the same
exit code, as it would for your own broken code. The diagnosis is there and the
behaviour ignores it.

**What done looks like.** `done` distinguishes the two cases it already
separates in its output. When **every** file named in the failing leg is outside
the finishing row's `files:` and inside some other **live** claim's, the refusal
says so in its first line rather than its fifth, and there is a supported way
through that is not `--force`. `--wait`/`--retry`, polling the failing leg until
it clears or a timeout expires, is the cheapest shape and needs no new
attribution logic; a plain "this is not your break" exit code that a wrapper can
loop on is a smaller alternative. Pick one, record which and why. A selftest case
per direction: a breakage in a file the row **owns** must keep refusing exactly
as it does today.

**What it must not do.**

- **Do not weaken the gate, and specifically do not skip the Rust legs for a row
  that owns no Rust.** That was the first idea and it is wrong: it would let a
  row complete against a tree it never compiled, and `TOOL-11`'s scoping
  precedent does not extend here — it scoped the shell and web legs, which are
  *inputs* the row owns, not the tree the row lands in.
- **`--force` is not the answer already present.** It writes `forced: yes` into
  the marker and is visible in review forever (see `2.0`'s), which is correct for
  overriding a real failure and wrong for waiting out a neighbour. Using it here
  would make the one signal that means "someone overrode a red gate" mean
  "someone was unlucky with timing".
- Do not touch `next`/`status` output (`IDEA-105`, `IDEA-117`), and do not add a
  checker.

**Why it is worth a row rather than patience.** The cost is not one session's
bad luck: it falls on exactly the rows that cannot cause it. Every non-Rust row
pays it whenever any Rust agent is mid-flight, which with four to six parallel
agents is most of the time — `TOOL-46` (`AGENTS.md`), `TOOL-40` and `TOOL-30`
(`scripts/`) are all queued into it right now.

**The prediction above came true within the hour** (`TOOL-40`, 2026-08-08, a
shell-only row). Three refusals over ~17 minutes, every one attributable to
`3.5` alone and none to a file `TOOL-40` owned: first the `command/tools` build
(`boxes.rs`, `extrude_crv.rs`, `mint.rs`, `runner.rs`), then — once that
compiled — `rustfmt` on three more of the same directory's files, then the
citations leg, on four `PLAN.md` anchors orphaned by that row moving
`command/tools/curve.rs` to `model/curve.rs`. That third one widens the row's
evidence rather than repeating it: **the failing leg was not a Rust leg at all**,
so a design that keys on "the finishing row owns no Rust" would still have
refused. Attribution has to be per-failure, against the live claim that owns the
named file, which is what the brief above already asks for. Polling `cargo
check`, then `cargo fmt --check`, then `check_citations.sh` by hand between
attempts is the `--wait` loop this row proposes, run manually.

**The `citations` leg breaks the attribution you are about to write (added by
`0.4l`, 2026-08-08).** Its findings name **`PLAN.md` lines**, not source files, so
comparing "files named in the output" against the row's `files:` list decides
nothing there: `0.4l`'s `done` passed tests, clippy, fmt and wasm and was refused
on four anchors pointing at `crate/src/command/tools/curve.rs`, a file `3.5` had
just moved — `done` duly printed the deleted path under "Files named in the
output", which belongs to nobody's claim because it no longer exists. Whatever
shape you pick, the leg that must answer "is this mine" from a `PLAN.md`
line number is this one; the source-path comparison is only sound for the four
Rust legs.

### TOOL-50 — every `impl Tool` must be reachable from the registry (promoted from `IDEA-150`, 2026-08-08) — done 2026-08-08

**Evidence.** `crate/src/wasm_api.rs#fn command_registry` is the only place a
tool becomes typeable, and it is wasm32-gated: no runner executes it (`cargo
check` type-checks it at best), and D40 bars a `#[cfg(test)]` beside it. So a
tool left out of the list fails **silently, with a fully green board** —
measured, not hypothesized: `3.3`'s Box and ExtrudeCrv sat unreachable for a
day until `TOOL-33`, found by chance. Today the function registers all six
tools (`Line`, `Polyline`, `Rectangle`, `Circle`, `BoxTool`, `ExtrudeCrv`);
this row is the regression guard for the seventh, in `TOOL-29`'s shape.

**What done looks like.** A host-side source-scan test,
`crate/tests/registry_reachability.rs`, pairing the two locations the way
`crate/tests/shaders.rs` pairs each `.wgsl` with a pipeline (`TOOL-18`):

- Discover implementors by scanning `crate/src/command/tools/*.rs` for
  `impl Tool for <X>` (directory read, so a new tool file is covered the
  moment it exists — `TOOL-18`'s property).
- Require a matching `register::<X>` token in `crate/src/wasm_api.rs`.
- Watch both failing directions against synthetic fixtures (`TOOL-2`'s rule —
  a guard that has never failed is not a guard): an implemented-but-unregistered
  tool must go red, and a registered-but-nonexistent type must go red.

**What it must not do.** No proper Rust parsing — a token/regex scan over
source text is the established, sufficient pattern (`crate/tests/purity.rs`,
`crate/tests/shaders.rs`). Do not compile, link or execute `wasm_api.rs`. Do
not assert registration *order* — the registry issues ids on insertion and
matches names on lookup, so order is the reader's concern, not correctness.
The test file is this row's only writable path: `wasm_api.rs` and
`command/tools/` are read-only scans here, so the row stays clear of the
queue on `wasm_api.rs` (`IDEA-159`/`IDEA-162`'s congestion).

**Shipped 2026-08-08 (`cusp.20260808-210455-9af`) as briefed, plus the one thing
the brief did not name: `command/tools/runner.rs` declares three tools inside
its own `#[cfg(test)] mod tests` (`Instant`, `Marker`, `EndlessMint`), so a
literal directory-and-token scan demands six impossible registrations on
arrival.** A `#[cfg(test)]` region is therefore skipped, and the region is found
by a *formatter-shaped* rule — from the attribute to the first lone `}` in the
attribute's own column — rather than by counting braces, because a brace count
needs a string-literal lexer to survive a `'{'` and that lexer is
`crate/tests/purity.rs#fn strip`, which this file would then own a second copy
of. `cargo fmt --check` is a `done` leg, so the column rule holds by
construction, and every way it can be wrong is red rather than green: an
unrecognised region counts fixtures as tools.

The exclusion is the only place this gate can lose a real tool, so it is
**measured, not trusted**, by `no_tool_is_implemented_outside_the_scan`: it
counts what the exclusion removed per file (3 in `runner.rs`, 0 everywhere
else) and separately walks all of `crate/src` for an `impl Tool` outside the
scanned directory. Two other choices worth knowing: the anti-vacuity floor is a
**subset** of known tool names, not an equality, so a seventh tool does not fail
this file while it is correctly registered; and the last test deletes
`register::<Circle>` from the real `wasm_api.rs` text in memory and requires
`Circle` to be reported, which is what proves the gate is pointed at the tree
rather than only at its own fixtures.

### TOOL-49 — `done` demands a test total it does not print (filed by `TOOL-47`, 2026-08-08) — done 2026-08-08

**The evidence, and it is now two measurements apart.** D41/D42 require every
`SESSIONS.md` entry to carry the **absolute** test total from *that* `done` run,
never a delta. `cmd_done` prints `tests      OK` and nothing else: it names its
log path only on **failure**, and deletes the log on success. `IDEA-149`
(`borealis.20260808-162553-4c9`) recorded the first cost — a session either
re-runs the whole suite for the figure or copies one from a different tree state,
and three archived rows (`IDEA-62`/`119`/`122`) had already burned on the same
convention.

`TOOL-47`'s session, hours later, is the case that makes it a row rather than an
annoyance: its gate ran **fully green**, and `F1b` widened
`Document::from_parts` and left `persist/doc.rs` uncompiled within seconds. The
number existed, was correct, was thrown away, and could not be re-measured at any
price — the tree was red and stayed red. The entry says so instead of quoting a
figure, which is the honest outcome and also a useless one for the next reader.

**What done looks like.** A successful `done` prints the totals its own `cargo
test` run produced, per target and summed, on the success path — near the
`tests      OK` line or in the closing block, either is fine. Read them out of
the log the leg already wrote (`test result: ok. N passed`, one line per binary)
before it is deleted; do not run the suite twice. A selftest case asserts the
number against the fixture crate, which has exactly one test, so the check
cannot pass vacuously.

**What it must not do.**

- **Do not re-run `cargo test` to get the figure.** That doubles the slowest leg
  and can report a *different* number than the one that gated the completion,
  which is the exact defect.
- **Do not print it on the refusal path as if it were a completion's figure**, and
  do not resurrect `/tmp/aurora-verify.*` as a public artefact: `IDEA-149`'s own
  warning is that the newest one may be another agent's failing run.
- **Do not touch the leg sequence.** `TOOL-47` moved it into
  `scripts/task.sh#run_verification`; adding a sixth output global is cheaper
  than restructuring it again.

**Shipped 2026-08-08 (`electrojet.20260808-204007-c08`).**
`scripts/task.sh#test_totals` reads the tests leg's own log — the one it has
already written and is about to delete — and composes SESSIONS.md's house
sentence, `1132 tests pass (1062 lib, 7 gate, …)`, so the figure is copied
rather than re-measured. It reaches the reader twice: on the `tests` leg line,
and again in the closing block immediately under the instruction that demands
it. Carried in a `V_TESTS` global beside `V_FAILED`/`V_ADVICE`/`V_LEG`; the leg
sequence is untouched and the suite is never run twice.

**Three decisions worth the next reader's time.** (1) **Zero-count targets stay
in the breakdown** — `0 shaders` is one word of noise against the failure
`TOOL-18` exists for, a test binary that silently stops containing tests, which
shows up nowhere else. (2) **It never invents a number.** No `test result:` line
parsed prints "no total to report", and a completion forced past a red tests leg
says so in place of the figure rather than leaving the SESSIONS.md instruction
dangling — a number from another run is worse than none. (3) **A reporting line
must not be able to refuse a completion**, so the parse cannot abort a green
gate (`set -e` and an assignment from a command substitution). The selftest
pins the number against a one-test fixture crate *and* a three-test variant, so
a constant that merely looks plausible fails; both regressions were watched
failing against broken copies, as were the two riders' four.

**Two riders, folded by the 2026-08-08 triage pass — and shipped, despite
losing a race the fold rule assumes cannot happen.** They were written into
this brief at ~20:44; `electrojet.20260808-204007-c08` had claimed the row at
20:40:07, so the brief read at claim carried neither — folding into an
*unclaimed* row is sanctioned precisely because the claimer reads it at claim.
Electrojet still found them (plausibly via `done`'s cross-reference report
naming the ideas rows on its files) and shipped both: `record_session` now
refuses to overwrite a load-bearing stem record and its callers read the
verdict (`IDEA-151`), and the fmt advice names leaf files and the `mod.rs`
descent (`IDEA-158`). The triage session briefly re-filed the riders as a
`TOOL-51` while reading a mid-edit tree — withdrawn within minutes when the
diff showed both shipped; the id is spent, unused.

### TOOL-28 — `claim` checks the owner it is handed (D37, promoted from `IDEA-100`, 2026-08-07) — done 2026-08-08

**Shipped, and the call D37 left open is recorded as D53: `claim` REFUSES.** The
reasoning, the two accepted shapes and the durable-id design are in that row of
the decision log rather than repeated here. What the reader of this section needs
beyond it:

- **`$(whoami)-$$` is gone from `cmd_claim`, not quietened.** Owner resolution is
  now: explicit argument, then `AURORA_AGENT`, then the one session recorded
  today, then refusal. Nothing manufactures a name.
- **The suite renamed its fixture owners** (`tester` → `corona`, `neighbour` →
  `substorm`, `tester2` → `australis`, `someone-else` → `keogram`, `a1..a4` → four
  distinct stems). That is not cosmetic: the bulk of the 343 pre-existing checks
  now run through a **bare vocabulary stem**, so D33's "the suffix stays optional"
  is asserted continuously by the whole suite rather than by one case.
- **37 new checks, and all three directions were watched failing** against
  deliberately broken copies of `task.sh`: guard disabled → 10 red (the refusals);
  vocabulary half removed → the bare-stem acceptance red; `record_session`
  neutered → 8 red (the durable half). 380 checks pass, 1 skipped.
- **`IDEA-101` was not folded in.** The new cases all drive `run_as -`, which
  unsets `AURORA_AGENT`, so none of them reads the invoking agent's environment.
- **A follow-up this row could not take:** `done` and `release` still compare no
  owner at all, so a *valid-shaped* agent can still finish another agent's task.
  That is a wider change than "claim gains a check" and is left to the board.

**This row exists because the user answered a question, not because an agent
found a defect.** `IDEA-100` reached `decide`, was re-reported under D18, and the
user chose option **(c)**, recorded as D37. The pass that received the answer had
already spent its one promotion and said so in the row's own outcome column,
directing the next pass to promote it *first*. That is what this is.

**The measurement that decided it, and why it rules out documentation.** The
failure is not that agents forget the naming convention — it is that in some
harnesses they **cannot comply**. `export AURORA_AGENT="$(./scripts/task.sh
session <stem>)"` in one tool invocation reads *empty* in the next, reproduced
twice on 2026-08-07: `australis.20260807-125932-fbb` duly recorded owner
`deck-397636`, and `borealis.20260807-165522-0a6` reproduced it with `env`
showing no `AURORA` variable at all. `deck-397636` is `cmd_claim`'s
`$(whoami)-$$` fallback doing exactly what it was written to do. So option (a),
documentation alone, prescribes the idiom that is itself what fails — and it has
already been tried: the six-name vocabulary has been written down since `TOOL-7`
and three of the six were still reused inside one day. Option (b), a nudge in
`claim`'s output, is a message read by an agent with no way to act on it.

**Two halves, and D37 leaves both implementations open on purpose.**

1. **`claim` checks.** An owner string matching *neither* the aurora vocabulary
   *nor* the session-id shape is refused or flagged. Whether it refuses or merely
   flags is this row's call — **decide it and record it here**, the way `3.0a`
   was made to settle `Aabb` deliberately rather than by accident.
2. **The id does not depend on the environment.** A file, an argument, or both.
   Note before building anything: `cmd_session` already *prints* the id and
   `cmd_claim` already accepts it as an explicit third argument, so the cheapest
   honest form may be making that printed id durable rather than adding a
   mechanism.

**D33 still binds, and it is the trap.** The suffix must not become mandatory:
a bare vocabulary stem stays legal, and only a string matching *neither* shape is
the target. Ownership keeps keying on the **stem**, which is what lets a claim an
earlier session made still be yours — `owner_other_claims` splits at the first
dot for exactly that reason and must keep doing so. Every existing
claim / `mine` / `release` / stale-takeover case stays green.

**Why the skill is in the file set and `AGENTS.md` is not.** The
`task-coordination` skill is where claiming is *taught*, and its
`Your agent id` section prescribes the export idiom this row invalidates —
changing `claim`'s contract without changing the page that teaches it leaves an
agent refused with no guidance. `AGENTS.md` is `TOOL-22`'s and stays so. That row
is ordered **behind** this one, for the reason D37 states itself: it owns the one
file every session loads unconditionally, and it should document the checked form
once rather than write the bare export and be corrected afterwards. The edge is
an *ordering* constraint over no shared file — `TOOL-19`/`TOOL-20`'s shape — and
it moved `TOOL-22` from wave 4 to 5. `TOOL-11` also gained a dep so the
`task.sh` spine stays ordered; it costs `TOOL-11` nothing, being blocked on
`TOOL-19` already, and equal waves are legal, so nothing cascades through
`TOOL-13`/`TOOL-26`/`TOOL-27`/`SETUP-3`.

**Editing a `SKILL.md` has a trap no file in this repo can fix.** The Skill tool
serves a copy cached at *session start*, so re-loading the skill after you edit
it returns the **pre-edit** text and your change will look as though it failed.
Verify with `Read`, never by re-loading.

**What it must not do.**

- **No new checker.** `claim` gains a check; nothing else does.
- **Do not touch `next`/`status` output.** That is `IDEA-105` and `IDEA-117`, and
  they pull it in opposite directions — see their cross-linked corrections.
- **`IDEA-101` is adjacent and is not folded in.** `task_selftest.sh`'s
  no-argument `mine` check reads the *invoker's* `AURORA_AGENT`. Do not fix it
  here — but do not let your new cases depend on the invoker's environment
  either.
- **A failing case per direction.** An owner outside both shapes *and* a bare
  vocabulary stem that must still be **accepted**. A guard that has never failed
  is how `TOOL-2` first shipped broken.

### TOOL-22 — the front door still hands out a name that identifies nobody (filed by `TOOL-21`, 2026-08-07)

*Cut from the board 2026-08-08 under D41 — implemented directly in that
session: the `AGENTS.md` quickstart now mints a session id and passes it to
`claim` explicitly, and invariant 1 carries D40's converse. Not claimable; the
brief below is kept as the record. The `claim`-side validation half lives on as
`TOOL-28`.*

**The evidence is one line, and it is in the file every session begins with.**
`AGENTS.md`'s claim quickstart reads `./scripts/task.sh claim <id> me`. `me` is
not a neutral placeholder here: the `task-coordination` skill's naming section
names it explicitly among the four to avoid — *"Avoid `opencode`, `agent`, `me`,
and anything suffixed `-1` / `-a`: those are exactly the names two agents pick
independently."* So the two documents an agent starts from contradict each other
on the one field that makes ownership work.

**Which of the two wins is not a coin toss, and that is the whole point.**
`AGENTS.md` is loaded unconditionally; the skill is loaded only when an agent
decides its description matches. The contradiction therefore resolves in favour
of the wrong file by default.

**`TOOL-21` widened the gap rather than causing it.** `AGENTS.md` does not
mention `AURORA_AGENT` anywhere, and now does not mention `task.sh session`
either, so the command that mints a session id is invisible from the front door.
An agent that reads `AGENTS.md` and skips the skill claims as `me` and files
`raised-by` rows as `me` — which is exactly the failure D33 was raised for, with
the six-name vocabulary discarded on top. `TOOL-21` could not fix it: `AGENTS.md`
was not in its `files` column.

**What done looks like.**

1. The quickstart mints instead of inventing:
   `export AURORA_AGENT="$(./scripts/task.sh session corona)"`, before `next`.
2. One line saying ownership keys on the **stem**, so a claim made by a previous
   session is still reachable — that is the property that makes the suffix safe
   to adopt, and an agent who does not know it will not adopt it.
3. No occurrence of `me` as an agent name survives.

**What it must not do.**

- **Do not restate the skill's naming section.** `AGENTS.md` pointing at the
  skill is deliberate. The counter-example is D18's reporting duty, which had to
  be moved *out* of a skill precisely because stating a rule in two places let
  both copies rot independently — copying the vocabulary back in would recreate
  that shape in the other direction.
- **Do not touch "Report the queue, every session".** It is about `ideas.tsv`
  and not about names, and it is load-bearing for D18.
- **Do not widen into a general `AGENTS.md` edit.** This row is the first to
  declare that file; it settles that `AGENTS.md` is nameable at all, which
  `PLAN.md` under D32 deliberately is not. Keeping the first claim narrow is what
  makes the second one safe.

### TOOL-21 — `raised-by` identifies a session, not an agent (D33, promoted from `IDEA-73`, 2026-08-07)

**The evidence, and it is the file rather than an anecdote.** Six names serve
dozens of sessions, so reuse is the norm. `.aurora/ideas.tsv` carries **18 rows
under `corona` and 14 under `borealis`**, spanning sessions nothing
distinguishes; `IDEA-70`'s text says "used this session" and no reader can now
tell which one. Two `corona` sessions and two `borealis` sessions ran on
2026-08-07 alone — *that* is why a bare date is not a sufficient tag, and it is a
measurement rather than a worry.

**The load-bearing half is the stem, and `IDEA-73` got it wrong.** The row says
`claim` "only warns on a LIVE duplicate, which is correct for ownership", implying
ownership is safe and only attribution is broken. It is not:
`scripts/task.sh#owner_other_claims` compares the full owner string with `==`, and
`scripts/task.sh#owner_of` returns whatever was written to the lock. So the moment
a suffix exists, `airglow.<tagA>` and `airglow.<tagB>` are two different agents to
the **only** duplicate guard the repo has — a naive (a) therefore *deletes* the
warning that D33 exists to preserve. Split the stem before comparing, not merely
in what is printed.

**The tag must be mintable with no claim.** The `idea-capture` duty runs
claimless by design, which is exactly why `claim`'s warning stayed silent when a
second `corona` appended rows during the pass that re-reported this row. A
session id reachable only through `claim` would miss the duty that most needs it.

**What done looks like.**

1. `AURORA_AGENT` may carry a per-session suffix (`airglow.<tag>`), and `<tag>`
   distinguishes two sessions on **one day**. The six-name vocabulary is
   unchanged; the stem is still one of them.
2. Ownership keys on the **stem** everywhere it is compared:
   `scripts/task.sh#owner_other_claims`, `scripts/task.sh#cmd_mine`'s filter, and
   the stale-claim/neighbour paths. `release` and `done` must accept a claim made
   by a different session of the same stem — an agent that dies and returns is the
   case that motivates this, not an edge case.
3. Display keeps the **full** string. `status`, `mine` and `show` print the
   session, since printing only the stem would discard exactly what the row is
   for.
4. A subcommand mints or echoes the session id **without a claim**, so the
   `idea-capture` duty can reach it. It must be usable before any task is claimed
   and must not create claim state as a side effect.
5. `scripts/task_selftest.sh` gains cases for each direction: two suffixed
   sessions of one stem **do** warn, two different stems do not, and `mine` /
   `release` still find a claim made under a different suffix. The existing claim,
   duplicate-warning and neighbour cases stay green — they are the regression
   surface, and rewording `task.sh`'s output must not turn the suite red, as the
   selftest's own header already says.
6. `.opencode/skill/task-coordination/SKILL.md`'s naming section and
   `.opencode/skill/idea-capture/SKILL.md`'s `raised-by` field line both describe
   the suffix and where to get one.

**What it must not do.**

- **Do not touch the `3 finding(s) waived` pin** in `scripts/task_selftest.sh`.
  It is red today and it is `TOOL-9`'s, whose brief prescribes the fix — a `lint`
  flag printing the waiver **list** — and forbids bumping `3` to `4`. This row
  owns the file only for its own cases; leave that one failing as it found it and
  say so in the report.
- **Do not rewrite historical `raised-by` values.** Ninety-odd rows were filed
  before sessions were distinguishable and inventing tags for them would fabricate
  a record. They stay bare stems; that is what makes the change visible.
- **Do not make the suffix mandatory.** A bare `AURORA_AGENT=airglow` must keep
  working exactly as it does now, or every existing claim, done marker and
  `PLAN.md` entry becomes a special case.
- **Do not add a dependency or a Node step.** `task.sh` is `awk`, `grep` and
  `date` (D23).

**Room left (D12).** The extension already on the roadmap is **`IDEA-70`'s
detached-worktree option and D28's four-agent trigger**, both of which want to
say *which run* did something. A session id that is a first-class field rather
than a formatting convention is what lets either be recorded later without
re-opening `claim`. `IDEA-62` (session-log test counts attributed to the wrong
session) is the same want one file over, and is deliberately **not** in scope
here.

### TOOL-18 — pair every shader with the pipeline that uses it (promoted from `IDEA-28`, done 2026-08-07)

**The evidence, and it is stated in the file itself.**
`crate/tests/shaders.rs` ends its module docs with the property that makes this
possible: *"Shaders are discovered by reading the directory, not from a list, so
a new `.wgsl` file is covered the moment it is added."* That is the right design
for `TOOL-6`'s three failure classes and it is exactly what makes the fourth one
invisible — the directory says which shaders **exist**, and nothing in the repo
says which shaders are **used**. `renderer.rs` names three by hand
(`crate/src/renderer.rs#include_str!("shaders/mesh.wgsl")`, `grid.wgsl`,
`overlay.wgsl`), and the two lists are never compared. A shader renamed on one
side, or left behind by a deleted pipeline, is parsed, validated and
layout-checked on every `done` for the rest of the project's life while no
pipeline can reach it.

**One thing worse than `IDEA-28` claimed, found while re-checking it.** The
orphan does not merely go unnoticed — it is actively **mis-verified**.
`crate/tests/shaders.rs#fn bound_vertex_layout` (then an inline `match`, moved
to its own function by `TOOL-24`) selects the expected vertex buffer by file
name, and carried a `_` fallback arm to `geometry::Vertex`, so any shader that
was not literally `overlay.wgsl` was asserted to match the mesh vertex struct. A new orphan therefore reports
**green** against a buffer nothing binds, rather than being skipped. The gate
says more than it knows.

**Why it is claimable now, and why here.** `crate/tests/shaders.rs` is declared
by `TOOL-6`, which is **done**, and by `SETUP-3`'s `crate/tests` directory in
wave 8. Under **D31** a nearer row may co-declare it provided a dependency path
orders the pair, so `TOOL-18` depends on `TOOL-6` and `SETUP-3` gained a
dependency on `TOOL-18` when this row was filed — the same arrangement `TOOL-17`
used for `ci.yml`. This is the promotion `IDEA-79`'s settlement predicted would
become possible: it named `IDEA-28` as one of three rows that "still need a
co-declaring row", and this is that row.

**The scan must be textual, and that is not a shortcut.** `crate/src/lib.rs`
declares `mod renderer;` under `#[cfg(target_arch = "wasm32")]` and **without**
`pub`, so an integration test cannot link it, reflect over it, or read a
constant out of it on any target. Reading the source as a string and matching
`include_str!("shaders/…")` is the only route from a host test, and
`shaders.rs` already reads files from disk through
`crate/tests/shaders.rs#CARGO_MANIFEST_DIR`, so this adds no new capability and
no dependency.

**What done looks like.**

1. The set of `*.wgsl` under `src/shaders` and the set of paths `renderer.rs`
   passes to `include_str!` are compared and must be **equal in both
   directions**. An orphan shader and a missing shader are different failures
   and must report differently — the second is a compile error today, so the
   test exists for the first, but asserting only one direction re-creates this
   row one level up.
2. The pairing is a **pure function of `(directory listing, source text)`**,
   tested with synthetic inputs that make each direction fail. All three
   shaders are paired today, so a test written only against the real files
   passes on arrival and would pass just as well if it compared nothing — which
   is precisely how `TOOL-2` first shipped, and why `shader_sources` carries its
   own anti-vacuity assert.
3. The `_` fallback arm above is either narrowed to the file names the pairing
   now knows are real, or left alone with a comment saying why the pairing makes
   it safe. Do not leave it undiscussed: it is the reason the defect reports
   green rather than silent.

**What it must not do.**

- **Not the `@group` / `@binding` gap.** That is `IDEA-27`, it is a different
  defect, and closing it needs the bind-group layout tables moved into a pure
  module — `renderer.rs` and `scene.rs` surgery this row does not own.
- **No new script and no new dependency.** `crate/tests/shaders.rs` already
  reads the directory; `naga` is already the only dev-dependency and this check
  does not need it.
- **Do not edit `renderer.rs`.** It is read as text, never modified. If the
  `include_str!` calls turn out to be unmatchable by a simple scan, say so and
  report — do not reshape a file owned by `SETUP-3` to suit a test.

**Room left (D12).** The extension already on the roadmap is a **fourth
pipeline**: `4.1` draws the gumball and `IDEA-19` argues overlay lines need quad
expansion, either of which adds a `.wgsl`. Keying the pairing on the
`include_str!` set rather than on a hardcoded list of three means such a shader
is picked up with no edit here, which is the same property `TOOL-6` chose when
it read the directory instead of a list.

### TOOL-20 — the baseline moves to `BASELINE.md` (D32, promoted from `IDEA-13`, done 2026-08-07)

**The evidence, re-measured at promotion and not taken from the row.** `PLAN.md`'s
last section is headed `## Baseline: what exists today` and carries a seven-bullet
list, "Known gaps as of baseline". **Three of the seven are false, not stale**:

1. "No unprojection — `camera.rs` has `view_projection()` but no screen->world
   ray" — `0.7` shipped `ray_from_ndc`, `world_to_ndc` and `pixels_per_metre_at`,
   and `3.0` and `4.0` both consume them.
2. "Only a `TriangleList` pipeline — no lines" — `0.8` shipped two `LineList`
   pipelines and `MeshData::edges()`.
3. "No linter, formatter, or CI" — `TOOL-2` shipped `pnpm lint:core` and
   `.github/workflows/ci.yml`, which now runs six jobs.

A fourth ("`Object` has no id, name, layer or visibility") has already been
patched in place with a "now split across tasks" clause, which is the failure
mode rather than a counter-example: the list is being *maintained* as if it were
current, one bullet at a time, under a heading that promises currency. Four more
bullets carry five raw line citations between them — into `crate/src/scene.rs`,
`crate/src/renderer.rs` and `crate/src/geometry/primitives.rs` — which `TOOL-14`
deliberately **froze** rather than migrate to anchors under D24. That is the
tell: the section is already treated as history by the one tool that had to
classify it, while its heading still says "today".

**What done looks like.**

1. `BASELINE.md` exists at the repo root, carrying the moved content under a
   heading that **states the date the snapshot was true and does not claim
   currency** — the whole point of D32, so a heading like "as of 2026-08-05" and
   not "what exists today". Its line-number citations move with it unchanged;
   they are a description of a tree at a date and re-anchoring them would be
   fiction.
2. The `## Baseline: what exists today` section is **gone** from `PLAN.md`,
   replaced by nothing. `PLAN.md`'s "You are here" section is the current-state
   record and `.aurora/tasks.tsv` is the work record; a pointer would be a third
   claim on the same ground.
3. Each of the three false bullets is marked in `BASELINE.md` with what closed it
   and when — `0.7`, `0.8`, `TOOL-2`. A frozen snapshot that is *known* wrong in
   three places and does not say so is a trap with a date on it.

**What it must not do.**

- **Do not edit `scripts/check_citations.sh`.** `FROZEN_SECTIONS` names
  `"## Baseline: what exists today"` and that entry goes stale the moment this
  lands — but the file belongs to `TOOL-15` (in flight) and `TOOL-19`, and
  `TOOL-19` has been widened to remove the entry and given a dep on this row so
  the order is right. An entry matching no heading is inert, not red, so the gap
  between the two rows is safe. Removing it here would be a co-declaration of a
  file another agent is editing right now.
- **Do not re-anchor the moved line citations** (see 1). `check_citations.sh`
  reads `PLAN.md` alone, so `BASELINE.md` is unchecked — that is `IDEA-80`'s
  territory, not this row's, and it is the reason the citations may move verbatim.
- **Do not delete the content.** That was option (c) and D32 refused it.
- **Do not add `PLAN.md` to this row's `files`.** D32 makes that prohibition a
  stated rule. The one-time excision is an ordinary `PLAN.md` edit of the kind
  every session already makes under the session-log duty.

**Why `files` is `BASELINE.md` alone, which is the substance of D32 rather than a
formality.** The row is claimable *because* the thing it owns from here on is a
real file. The excision is a single edit in a file with no owner; the
maintenance — which is where `IDEA-13` says the rot happened, one silent patch at
a time — lands somewhere `lint` can see it and a future row can claim it.

**D12 — the extension is `IDEA-80`.** Once citation checking widens past
`PLAN.md`, `BASELINE.md` is already a separate file with its own heading and its
own date, so it can be added to the checked set or explicitly exempted as history
without moving a line of prose. Leaving the baseline inside `PLAN.md` would have
forced that choice to be made per-section instead, in the file where sections are
exactly what cannot be owned.

### TOOL-16 — `idea-capture` still teaches by-hand checks `lint` subsumes (filed by `TOOL-10`, 2026-08-07)

*Cut from the board 2026-08-08 under D41 — implemented directly in that
session: the `idea-capture` skill now points at `task.sh lint` and forbids
hand-rolled counts. Not claimable; the brief below is kept as the record.*

**Evidence.** `TOOL-10` cleaned the two skills it owned and named this one as the
next instance, and it is worse than a duplicate check. The skill's "Verify before
you finish" block runs three shell lines against `.aurora/ideas.tsv`: a
field-count `awk`, and `grep -c` for the `open` and `decide` counts. `TOOL-8`
already ships all of that inside `./scripts/task.sh lint` — five fields, plus
gapless ids, the status vocabulary, outcome-versus-status, and the promotion and
decision citations — and `lint` prints the queue report itself: the `open` count,
the 15-row flag `AGENTS.md` asks for, the topmost `open` row, and every `decide`
row with its question.

**The `grep -c` pair is not merely redundant, it is blind to its own failure
mode.** A row whose `status` is typo'd is invisible to a literal `open` count and
is silently missing from the queue depth reported to the user — while `lint`
reports that same row as a vocabulary finding. So the skill's own check
under-reports exactly the number D18 exists to surface, and the checker that would
catch it is the one the skill does not mention.

**What done looks like.** The three-line block is **deleted**, not left beside a
`lint` mention (`TOOL-10`'s rule: two checks for one property is how the weaker one
keeps getting run), and the skill tells the filing agent to run
`./scripts/task.sh lint` after appending, saying that a clean run ends each section
with `0 finding(s)`.

**What it must not do.**

- **Do not restate the D18 reporting duty.** The skill already defers to
  `AGENTS.md` for it, deliberately and with the reason written down; that pointer
  is correct and stays a pointer.
- **Do not quote an expected finding or waiver count.** That is the trap this
  row's parent refused and `scripts/task_selftest.sh#3 finding(s) waived` is red
  for; say which number means clean instead.
- **Do not touch `AGENTS.md`, `scripts/`, or the other two skills.** `IDEA-13` is
  unresolved, `TOOL-9`/`TOOL-11`/`TOOL-13` queue on the scripts, and `TOOL-10`
  already did the other two.
- Rule 7 of the append discipline (append, never rewrite the whole file) is
  `IDEA-24`'s mitigation and is unrelated to this change — leave it.

### TOOL-27 — which columns are scannable and which are records (D36, promoted from `IDEA-53`, 2026-08-07)

*Cut from the board 2026-08-08 under D41 — dropped: the caps landed as header
conventions in `.aurora/ideas.tsv` rather than a lint check (a lint enforcing
prose budgets is more process to police process). Not claimable; the brief
below is kept as the record.*

**The row asked whether the `outcome` column gets a length cap. Measuring the
file answered a different question and inverted the premise.**

| Column | Mean | Max | Read when? |
| --- | --- | --- | --- |
| `ideas.tsv` `idea` | 551 | 1941 | **every pass**, and `lint` prints it as `next up` |
| `ideas.tsv` `outcome` | 487 | 2544 | only when someone deliberately opens a row |
| `outcome`, rows still open | **16** | — | — |
| `outcome`, rows that left the queue | 777–909 | — | — |

`IDEA-53` is exactly right that `IDEA-35` is 2544 characters and `IDEA-26` is
2366. It is wrong about what that means. **The long outcomes belong to rows that
have already left the queue** — promoted 909, rejected 790, settled 777 — while
the 51 open rows average **16**, which is `-`. So the column it wants capped is
history nobody scans, and the column nobody mentioned is the one every pass
reads first and is just as long.

**Hence the rule, and note it is a decision rather than a concession.** `outcome`
is unbounded *on purpose*: it holds the verdict, the reasoning and D34's
corrections, and it is where prose belongs **precisely so the scannable line does
not have to carry it**. The `idea` column is capped because it is the only
scannable surface the queue has.

**The cap binds only `open` and `decide` rows.** History's `idea` column is as
unscanned as its outcome, so 62 of the 116 rows are out of scope by construction.

**Land it green — that is part of the row, not a follow-up.** Six rows exceed 900
today (`IDEA-94`, `-100`, `-108`, `-109`, `-111`, `-114`) and tightening them is
inside this row's scope, so `lint` never goes red on arrival and `TOOL-17`'s CI
step never sees a failure it did not cause. `IDEA-110` poses exactly this
green-first-or-`KNOWN`-list question for `TOOL-11`; this row takes green-first
and is the precedent either way.

**What 900 is, and what it is not.** It is p90 of the current distribution. It
stops `IDEA-100` at 1941 and changes nothing for a typical row at the 526 median.
It is a ratchet against growth, **not** a reformation of how agents write, and
claiming more for it would be dishonest.

**Why `tasks.tsv`'s `title` is deliberately NOT capped.** Titles are bimodal —
median 283, p90 1351 — because the old rows predate a practice and the new ones
embody it: this repo folds an instruction for an *unclaimed* row into that row's
title, since `cmd_claim` prints `cmd_show` and that is the only channel reaching
its claimer. `IDEA-90`, `-95`, `-86`, `-47`, `-103` and `-104` were all disposed
of that way. A title cap would fight the mechanism that makes those folds work.
The title column's real problem is that `show` and `next` print a **record** in
full where they should print a scannable form — a presentation change, filed
separately as `IDEA-117`. Do not fold it in here.

**What it must not do.** No waiver mechanism: six rows is a cleanup, not a debt
register, and a waiver list would make the cap permanent debt instead of a
one-time tightening. No check on `outcome` at all — its absence is D36's content.
Report the cap the way `TOOL-8` reports queue depth, so the number stays measured
rather than remembered.

### TOOL-25 — the ideas queue gains a correction mechanism and the detector that feeds it (D34, resolves `IDEA-94`, done 2026-08-07)

**The evidence, measured rather than felt.** `IDEA-94` asked how a pass records a
correction to a row that stays `open`. Counting the queue answered a different
and better question:

| | Count | Rot class |
| --- | --- | --- |
| Open rows carrying a `file:line` citation | **5 of 45** | location — "what I pointed at moved" |
| Open rows naming a task id | **41 of 45** | premise — "what I asserted has changed" |
| Tasks `done` | **52** | — |
| Times `cmd_done` mentioned `ideas.tsv` | **0** | — |

So the dominant rot is not the class `IDEA-80`'s citation checker would catch. It
is premise rot, and every premise in that 41 is keyed to an event the script
already owns: a task reaching `done`. The instant of death was observable, and
nothing observed it.

**Why the two halves ship together.** They are useless apart. A detector with no
correction mechanism tells the finishing agent about a row it can only fix by
*ejecting it from the queue* — which is exactly the behaviour `IDEA-94` was filed
about, and the reason three deliberate corrections are parked inside `rejected`
rows today where nothing reads them (`scripts/task_selftest.sh` already says so
in a `TOOL-9` fixture comment, written before this row existed). A correction
mechanism with no detector waits for a triage pass that is already the most
expensive thing on the board.

**The cost asymmetry is the whole argument.** The finishing agent has the file
open, knows what it just changed, and is handed at most a handful of rows. The
triage pass has 45 rows, no context for any of them, and must re-derive the
session that spent each premise. Moving the judgement to the cheaper reader is
the entire mechanism; the correction form is just how the answer is written down.

**What was preserved, and why that is the delicate part.** The rule this replaces
— an open row's outcome must be `-` — was not arbitrary. It existed because a
half-filled *verdict* reads as triaged, and a row that reads as triaged is a row
silently lost from the queue. So `bad_correction` **narrows** the check rather
than removing it:

- an open row's outcome is `-`, **or** every ` || `-separated segment is a
  correction;
- a non-open row's segment 1 is its verdict and segments 2..n are corrections,
  because `idea-promoted` and `idea-settled` read the outcome's first token and
  a leading correction would hide the task id or the `D<n>` from them;
- a correction is `corrected <YYYY-MM-DD> by <agent>: <text>`, with the text
  non-empty for the same reason a rejection may not be blank.

`scripts/task_selftest.sh` keeps a bare verdict on an open row **failing**. If
that case ever goes green this row has made things worse, not better.

**One implementation note worth keeping, because it cost a red run.** The
separator is split with `index()`, never `split()`: awk's third argument is a
**regex**, so `split(s, seg, " || ")` reads as "space, or empty, or space" and
cuts the outcome at every word — it reported 32 segments for `IDEA-3` on the
first run. `scripts/task.sh#function count_token` already records this same
reasoning for `.`, a few hundred lines further down.

**`done`'s report is the same scan as `claim`'s, not a copy.** `xref_of` already
resolves ids and file paths with rules that took `TOOL-9` a session to get right
(delimited tokens, path-suffix forms, directory containment, ambiguous
basenames). `stale_ideas` passes `ONLYOPEN=1` to the same awk body rather than
restating any of it — `0.1a`'s discipline, one rule in one place. The two differ
only in the question they ask: `claim` asks *what has been written about this
row*, `done` asks *whose premise did I just spend*, where a triaged row is noise
at the worst possible moment.

**Silence when there is nothing to say.** `done` already prints four verification
legs, the completion marker and the unblocked list; a fifth always-on block is
how agents learn to stop reading the ones that matter. The suite asserts the
absence, not just the presence.

**What it must not do, and does not.** It is not triage: the report says so in
its own output, sets no status, and leaves the promotion cap and the
reject/decide/settled/merge vocabulary entirely to `RECUR-IDEAS`. Filers still
write `-`, so `.opencode/skill/idea-capture/SKILL.md` needed no edit and
`TOOL-16` keeps that file uncontested. `PLAN.md` remains where a design rule
lives (D15) — the outcome column carries what changed, never the rule.

### TOOL-26 — the detached-worktree escape hatch becomes a subcommand (D35, resolves `IDEA-70`, 2026-08-07)

*Cut from the board 2026-08-08 under D41 — dropped, reversing D35's mechanism
half: the worktree technique stays recorded (D35, `0.4d`) and is done by hand.
Not claimable; the brief below is kept as the record.*

**The evidence is two sessions, and the second one is why the scope is narrow.**

*It works, and it is being rediscovered rather than learned.* `0.4d`'s session
(Session log, 2026-08-07) could not run `cargo test` **at all** in the shared
tree: `0.3b`'s in-flight `id.rs` did not compile against `validate.rs`. Rather
than wait idle or "fix" a neighbour's file, that agent developed against a
detached `git worktree` at `HEAD` with only its own `extrude.rs` copied in, then
re-verified in the shared tree once `0.3b` landed — a blocked session turned into
a finished one. `AGENTS.md` still offers only "wait, or release and report".

*And it is usually the wrong reflex.* In `0.8a`'s session `done` refused because
`crate/tests/purity.rs` was red on `2.1`'s in-flight `wasm_api.rs`; waiting
cleared it in **about twenty seconds**. Both facts are the row: the hatch has to
exist and has to stay a hatch.

**Why a subcommand and not a paragraph** — the user's choice, (c) over (a),
recorded as D35. The technique has three boundaries and prose enforces none of
them: copy in only the files the claim owns, copy **nothing** back, and never run
crate-wide `cargo fmt` (that third one is `0.4d`'s own note — it would have
reformatted two other agents' dirty files). Each fails in the direction that
damages a neighbour, which is exactly the class an agent under context pressure
gets wrong. A subcommand executes the rules instead of asking an agent to
remember them, and it lands in a file rows already own.

**Done looks like:**

1. A `scripts/task.sh` subcommand that runs `done`'s verification against a
   throwaway detached worktree at `HEAD` carrying **only** the claiming task's
   own files, copied in from the working tree, and reports leg by leg. It reads
   the claim's `files` column — the same source `done` and `lint` use, not a
   second list.
2. It creates and removes that tree itself, including on failure. A crashed run
   must not leave a `git worktree` entry that `git worktree list` later presents
   as real, and must never write back into the shared tree.
3. Formatting is per-file, for `0.4d`'s recorded reason.
4. `scripts/task_selftest.sh` covers **both** directions: a red *neighbour* file
   that the isolated run passes, and a genuinely broken *owned* file that it
   still fails. A harness that can only pass is how `TOOL-2` first shipped, and
   this one is worth more than most — it is the check an agent reaches for
   precisely when it cannot trust the shared tree.

**The question this row must settle deliberately, not by accident (D12):** does a
green isolated run let `done` proceed, or is it advisory output the agent reports
and nothing more? Both are defensible — the first is the whole appeal of the
technique, the second preserves `done`'s promise that the *shared* tree is green,
which is what `GATE`'s `[FORCED past a failing verify]` marker exists to make
visible. **Record the answer in this section either way.** If it does gate,
the marker for it must be as loud as `--force`'s, because "green somewhere else"
is a materially weaker claim than "green here".

**What it must not do.**

- **Not a per-agent persistent worktree, and D28 is not reopened.** D28 keeps the
  repo single-tree for concurrent *work*, with the **fourth concurrent agent** as
  the trigger to revisit. This tree lives for one command.
- **Therefore not the claims move**, and this is worth stating because the two
  designs look alike: `PLAN.md` records that per-agent worktrees must first move
  claims out of the gitignored `.aurora/claims/` to
  `$(git rev-parse --git-common-dir)/aurora-claims/`, or the mechanism that stops
  two agents taking one task becomes the mechanism that guarantees they do. A
  verify-only tree claims nothing and reads nothing from `.aurora/claims/` — the
  claim is already held in the shared tree — so that precondition does not apply
  here. Do not build it.
- **Not a second `--force`.** `done`'s refusal and `TOOL-3`'s attribution of a
  failure to another live claim stay exactly as they are. This adds a way to
  *check*, not a way to bypass.
- **Not `AGENTS.md`.** `TOOL-22` owns that file, and (c) was chosen over (a)
  specifically so this stops being prose. A pointer there is the most this row
  may want, and it belongs in `TOOL-22`'s edit, not this one.

**Why it queues behind `TOOL-13` rather than jumping the `task.sh` chain.** It
shares `scripts/task.sh` with `TOOL-8` → `TOOL-9` → `TOOL-25` → `TOOL-11` →
`TOOL-13`, so *some* edge is required; the direction was chosen rather than
defaulted. `TOOL-11` restructures which legs `done` runs (D23), and this
subcommand *wraps* those legs — landing it first means writing the wrapper twice.
`TOOL-25` took the opposite placement (ahead of `TOOL-11`) because it changes the
data `lint` reads rather than the thing `done` runs, which is why the two rows
sit on opposite sides of the same chain.

**Room left (D12):** if D28's fourth-agent trigger ever fires, the file-copy rule
this subcommand implements is the piece per-agent isolation needs anyway — so the
extension is named and already on the roadmap rather than speculative.

### TOOL-24 — the shader gate's last blind half: `@group`/`@binding` and vertex formats (D31, promoted from `IDEA-27`, 2026-08-07) — done 2026-08-08

**The evidence is a sentence in the gate's own header.**
`crate/tests/shaders.rs` lists four failure classes it covers and then names the
one it does not: *"`renderer.rs` and `scene.rs` are `#[cfg(target_arch =
"wasm32")]`, so the `wgpu::VertexBufferLayout` and the bind group layouts cannot
be read from here. […] The `@group` / `@binding` indices and the
`vertex_attr_array!` formats remain unchecked."* So a `@group(1)` written where
the pipeline binds group 0, or a `Float32x4` declared for a `vec3<f32>` input,
passes `cargo test`, `clippy -D warnings`, `cargo fmt --check`, the wasm32 check,
both CI jobs, and every one of `TOOL-6` / `TOOL-12` / `TOOL-18` / `TOOL-23` — and
first appears as a blank canvas with a console message no gate reads. That is
precisely the failure `TOOL-6` exists to prevent, surviving in the half `TOOL-6`
could not reach.

**It is not hypothetical drift, because the table is already written down twice
and compared never.** The doc line above `crate/src/uniforms.rs#pub struct Globals`
stated the group index as **prose** in the pure module — *"Bound at group 0."*,
until point 1 below replaced it with the value. The same index is spelled
again as a `wgpu` value in `crate/src/renderer.rs#label: Some("aurora-globals-layout")`
and a third time in each of the three shaders, all of which declare
`@group(0) @binding(0)` for `globals` and `@group(1) @binding(0)` for `object`.
Three copies, one of them a comment, and nothing in the repo puts any two of them
side by side.

**Ground truth as of 2026-08-07**, so the first pass has something to assert
against rather than derive:

| Table | Where it is now | Value |
| --- | --- | --- |
| Globals bind group | `uniforms.rs` prose + `renderer.rs` descriptor + 3 shaders | group 0, binding 0 |
| ObjectData bind group | `renderer.rs` descriptor + 3 shaders | group 1, binding 0 |
| Mesh vertex buffer | `crate/src/scene.rs#pub fn vertex_layout` | `Float32x3, Float32x3, Float32x3` over `geometry::Vertex` |
| Overlay vertex buffer | `crate/src/renderer.rs#fn overlay_vertex_layout` | `Float32x3, Float32x4` over `geometry::LineVertex` |

`mesh.wgsl` and `grid.wgsl` take the three-attribute form; `overlay.wgsl` takes
the two-attribute one. The mesh and overlay layouts live in **different files** —
`renderer.rs` says why at `crate/src/renderer.rs#/// It lives here rather than beside` — which is
what makes `scene.rs` part of this row's file set rather than an intrusion.

**Move data, not `wgpu`.** Non-negotiable invariant 1 forbids `uniforms.rs`
naming `wgpu` in any form, `cfg_attr` included (`TOOL-12` made that a test).
So the table moves as **plain data** — a group index, a binding index, and a
per-location vertex format drawn from an enum this crate declares — and
`renderer.rs` / `scene.rs` *build* the `wgpu::BindGroupLayoutDescriptor` and
`wgpu::VertexBufferLayout` from it. `uniforms.rs` is the right home and needs no
new module: it is already the pure description of what the GPU sees, already
`Pod`, and `shaders.rs` already compares WGSL member offsets against
`uniforms::Globals` and `uniforms::ObjectData`, so the second half of every
assertion is imported there today.

**The consumer half is not optional.** A table that `renderer.rs` does not read
is exactly the defect `TOOL-18` closed, one level in: the gate would then compare
the WGSL against a declaration nothing binds and report green. `renderer.rs` and
`scene.rs` must construct their descriptors *from* the table, or this row has
made the problem worse.

**Why it is a row at all, and why now.** `IDEA-27` said closing this "means the
layout tables moving to a pure module, which only `GATE`/`2.1`/`2.3` may do", and
that premise is **spent**: `D31` (settling `IDEA-79`) established that
declaration is not exclusive — a nearer row may co-declare a file a farther row
also names, gated by `task.sh lint`'s existing requirement of a dependency path
between co-declarers. This is the second promotion `D31` unblocked, after
`IDEA-52` → `TOOL-17`. Ordering, all of it forced by file overlap and all of it
also the right sequence on the merits:

- **behind `0.7a`** (`uniforms.rs`, and it folds the render origin *into*
  `Globals::new` — the same "move it where the host can test it" move),
- **behind `2.1`** (its brief is "must resolve the dense uniform-slot mapping in
  `renderer.rs`", which is the object bind group this row tables),
- **behind `2.2`** (`scene.rs`),
- **behind `TOOL-18`** (`crate/tests/shaders.rs`; it also carved this row out by
  name — *"NOT the `@group`/`@binding` gap (`IDEA-27`)"* — so the residue was
  deliberate),
- **ahead of `2.3`, `4.1` and `SETUP-3`**, which gained a dependency on this row
  when it was filed, so that every later pipeline is written against the table
  rather than beside it.

**What done looks like.**

1. `uniforms.rs` declares the bind-group indices and both vertex-attribute
   tables as pure data, with the "Bound at group 0" prose replaced by the value
   it was describing.
2. `renderer.rs` and `scene.rs` construct every `BindGroupLayoutDescriptor` and
   `VertexBufferLayout` from that data — no literal `0`/`1` group index and no
   `vertex_attr_array!` format left written out at a call site.
3. `shaders.rs` asserts, for each shader a pipeline uses, that every
   `@group`/`@binding` pair and every `@location` format in the WGSL matches the
   table. The `naga` module is already parsed there; this reads its global
   variables and entry-point inputs rather than adding a dependency.
4. A synthetic **failing** fixture per direction — a wrong group index and a
   wrong vertex format — because a guard that has never once failed is how
   `TOOL-2` first shipped broken, and `TOOL-18` and `TOOL-23` both wrote theirs
   for this reason.

**Out of scope.** The pipeline-reachability gap (`IDEA-99`, open — a shader that
is `include_str!`'d and turned into a module but handed to no `create_pipeline`
still pairs clean) is one level further in and stays open. So does a new file
under `crate/tests`, which is `SETUP-3`'s. Do not widen `uniforms.rs` into a
general GPU-constants module: two bind groups and two vertex tables, named.

**Shipped 2026-08-08 (`corona.20260808-161013-a5f`), all four points, with three
decisions worth the next reader's time.**

*The table.* `crate/src/uniforms.rs#pub const UNIFORM_BLOCKS` pairs a WGSL struct
**name** with a `BindSlot`, and `crate/src/uniforms.rs#pub const MESH_VERTEX_LAYOUT` /
`OVERLAY_VERTEX_LAYOUT` pair a `location` and a `VertexFormat` with an `offset`
taken from `offset_of!`. Only the **formats** are hand-written — offsets and
strides derive from the Rust structs — so only the formats can drift, and
`crate/src/uniforms.rs#fn packing_findings` is what checks them: it requires
*exact* packing against the stride, which is legitimate only because both vertex
structs are `#[repr(C)]` all-f32 and so cannot acquire padding while invariant 2
holds. `BIND_GROUP_COUNT` is **derived** from the block list in a `const` block;
a literal would have been the third copy this row exists to delete.

*`VertexFormat` has two variants, not the f32 family.* Invariant 2 puts f32 at
this boundary and the gate already refuses a non-f32 vertex input, so `Float32`
and `Float32x2` would be code for nobody. D12 does not ask for them: adding an
enum variant is backwards-compatible, so there is nothing to reserve. The
`match` in `crate/src/scene.rs#pub const fn vertex_attributes` is exhaustive by
hand precisely so that adding one is a build failure rather than a fallback.

*The consumer half is the part to keep honest.* `scene.rs` gained a
`const fn` that translates a table into the `'static` attribute array a
`VertexBufferLayout` borrows, and `renderer.rs` uses the same one for the
overlay buffer; the pipeline layout's list is now **filled by index** from
`slot.group` rather than written in order, because that list is positional and a
swapped pair of literals compiled fine. Every `set_bind_group` takes its group
from the table.

*What the gate can and cannot see.* `crate/tests/shaders.rs` now has six failure
classes; classes 5 and 6 are new. The bind check runs **one direction** — every
binding a shader declares must be in the table with the same struct type; a
shader need not use every group — so an overlay-only shader added later stays
clean without being told to bind a uniform it does not read. Anti-vacuity is a
count, not a boolean: 6 bound resources and 8 vertex attributes across the three
shaders. Beside the two synthetic fixtures the row asked for there is a third
test that mutates the **real** `mesh.wgsl` text in memory and requires the
finding, since a fixture proves the comparison works and not that the gate is
pointed at the tree. The one link no assertion covers is that `renderer.rs` and
`scene.rs` genuinely build from the table; that is held by construction and by
`crate/tests/purity.rs`, and it is stated in the test file's header rather than
left implied.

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

### 0.4g — profile validation at the segment level (filed by `0.4d`, 2026-08-07)

**Evidence, measured not inferred.** `0.4d` closed the corner-level hole and
named three cases its corner-wise predicate cannot see. The third was then run
rather than left as a claim: a triangular hole with corners `(0.2, 0.5)`,
`(2.5, 0.5)` and `(0.5, 2.5)` punched into the L-plan has **all three corners
inside the boundary** but spans the reflex notch, so part of it lies outside the
material. `extrude` builds it, `solid_volume` reports **2.7 m³ against a truth of
3.2 m³** (the hole's area is 2.3 m², of which 0.5 m² is outside the L), and
`validate_solid` returns **`[]` — no defects at all**.

That last number is the point of the row, and it corrects an assumption `0.4d`
started with. `0.4c`'s
`crate/src/kernel/topo/validate.rs#fn check_loop_containment` tests a hole loop's
**corners** against its boundary, exactly as
`crate/src/kernel/ops/extrude.rs#fn check_hole_containment` does, so the producer
and the validator share this blind spot rather than covering for each other. The
usual "extrude promises never to build one, `validate_solid` catches whoever does
anyway" division does **not** hold here, and no other check stands behind it.

**Done looks like** `extrude` refusing, before the first `add_vertex`, each of:

- a ring that crosses **itself**;
- two rings that interpenetrate with **no corner of either inside the other** —
  two crossed rectangles, the case a corner test cannot reach by construction;
- a hole whose corners are all inside a **concave** boundary but whose edges
  leave it, the measured case above.

All three reduce to one primitive: segment-segment intersection between every
pair of profile segments not sharing a corner. The profiles Phase 0 extrudes have
tens of corners, so the quadratic form is fine and matches the reasoning already
recorded for `check_coincident_corners`.

**What it must not do.** It must not widen beyond `crate/src/kernel/ops`; in
particular `validate.rs` belongs to `0.4f`. It must not weaken or delete
`check_hole_containment` — the corner test is cheaper, it produces the more
specific `HoleOutsideBoundary` and `OverlappingHoles` diagnoses, and a segment
test alone would not distinguish a hole that escaped from one that never
overlapped. Add to it; do not replace it. Nor should it add a dependency: this is
2D line-segment intersection, and `kernel/geom` already carries the f64 primitives.

**The decision this row must record, not make silently.** The validator has the
same gap, in a file this row does not own. Whoever takes `0.4g` must decide and
write down in `PLAN.md` whether the segment-intersection primitive is (a) shared
— which means it belongs in `kernel/geom`, not in `ops`, and wants its own row —
or (b) deliberately duplicated, as `store.rs` and `test_shapes.rs` already
duplicate rather than take an upward dependency (**D21**). Either is defensible.
Choosing by accident is what `IDEA-15` exists to catch.

**Weigh a THIRD consumer, not two** (folded in from `IDEA-90`, rejected by the
`RECUR-IDEAS` pass of 2026-08-07 so that the instruction sits where `cmd_claim`
prints it rather than in a queue the decision-maker has no reason to read).
`3.0` shipped six exact snap kinds and left **`Intersection` (Rhino's `Int`)
unbuilt for want of exactly this predicate**, saying so three times in
`crate/src/snap.rs`: the module docs state `Intersection` "needs pairwise
edge/edge intersection", the `SnapKind` docs state `Int`, `Knot` and `Point` are
absent "because the first needs curve/curve intersection", and
`crate/src/snap.rs#will name two` reserves the naming for it ("a future
`Intersection` will name two"). So the choice is three-way: `0.4g` here, `0.4c`'s corner-based
`check_loop_containment`, and a future snap kind.

The third consumer is a **superset**, and that is what makes it worth weighing
rather than counting. `snap.rs` traverses topology carrying `Line` **and** `Arc`
geometry, so its need is curve/curve where `0.4g`'s and `0.4c`'s is
segment/segment — which is the same generalisation the `D12` paragraph below
already asks for, arriving from a second direction. A home that cannot grow an
arc arm without moving again fails all three; picking `(b) duplicate` is still
defensible, but it is now duplication three ways, not two.

**D12 — the extension is the same arc profile `0.4b` reserved.** Segment-segment
intersection generalises to segment-arc and arc-arc; write the predicate over a
pair of `Curve`s dispatched by variant, so that lifting
`ExtrudeError::CurvedProfileEdge` later adds arms rather than rewriting the
traversal. `0.4d`'s
`crate/src/kernel/ops/extrude.rs#fn an_arc_reaches_the_curved_edge_guard_before_containment`
is the test that ties the guard to the predicate; it must keep passing, or move
deliberately.

#### What landed (done 2026-08-07 by `borealis.20260807-214753-cea`)

**Three baselines were re-measured before a line was written, and all three are
worse than "undetected": each builds, each reports a plausible volume, and for
each `validate_solid` returns `[]`.**

| Profile | Built | Truth |
| --- | --- | --- |
| L-plan, triangular hole spanning the reflex notch | 2.7 m³ | 3.2 m³ |
| 10x10 slab, two hole rings crossing in a plus sign | 88 m³ | 89 m³ |
| the self-crossing quadrilateral `(0,0) (4,0) (0,3) (5,3)` | 1.5 m³ | no solid exists |

The second and third are new numbers — the row carried only the first — and the
third is the one worth keeping, because there is nothing to compare it against.
A self-crossing outline bounds no solid at all, and `extrude` was returning the
**difference of its two lobes** as if it were a volume.

`crate/src/kernel/ops/extrude.rs#fn check_crossing_segments` runs every pair of
profile edges that does not share a corner, and adds three `ExtrudeError`
variants: `crate/src/kernel/ops/extrude.rs#SelfIntersectingRing`,
`crate/src/kernel/ops/extrude.rs#CrossingRings` and
`crate/src/kernel/ops/extrude.rs#IndeterminateCrossing`. The third is the
segment-level twin of `0.4d`'s `IndeterminateContainment` and exists for its
reason: two edges within `join` of each other have no crossing answer, and the
permissive reply — "not crossing" — is the one that lets a bad profile through.

**Ordering is load-bearing and is now a test.** Coincident corners, then
containment, then crossing. A hole straddling its boundary trips the last two,
and the corner-level diagnosis is kept because it names the corner that left and
the ring it left, which is what a Phase 3 tool can highlight;
`crate/src/kernel/ops/extrude.rs#fn a_fault_both_checks_can_see_is_reported_by_the_corner_check`
pins that, and reordering the two calls fails it. `check_hole_containment` is
**not** made redundant by the segment check and must not be folded into it: a
hole wholly outside its boundary crosses nothing at all, so only a corner test
can see it.

**The straddle margin is a distance, not a cross product.** An endpoint must
clear the other edge's carrier by more than `join` before its side counts, so
`Crosses` is only returned for a crossing that survives being nudged by the
distance at which two points are one point. Comparing the bare cross product
against `join` would be the m²-against-m category error `0.2a` fixed in
`Plane::is_degenerate`, and it would make the margin depend on how long the
other edge happens to be — a 1 km edge would have a margin 1000x wider than a
1 m one. `crate/src/kernel/geom/intersect.rs#fn the_straddle_margin_is_a_distance_not_an_area`
is that as a test (moved with its subject by `0.2b`, unedited).

11 tests. **6 mutations, 6 caught, no survivors**: the check not called (4 fail);
the straddle margin at zero instead of `join` (the band test); the non-finite
guard removed, where `inf > join` is *true* and answers `Clear` (the non-finite
test); adjacency not wrapping round the ring, so every ring self-intersects at
its closing corner (26 fail); crossing run before containment (4, including the
ordering test); and the reported ordinal taken from the traversal index instead
of the input wire, which only shows on a reoriented ring.

#### The decision the row required: **(a) shared — and the move is a filed row, not this one's edit**

`0.4g` was told to decide and write down whether the primitive is shared or
deliberately duplicated, and not to choose by accident. It is **(a)**, with the
move deferred, and the deferral is the part that needs the reasoning.

**Why not (b), duplicate.** `D21` is the precedent for duplicating rather than
sharing, and it turns entirely on refusing an **upward** dependency:
`kernel/topo/store.rs` duplicates rather than depend on `kernel/ops`. That reason
is absent here. `kernel/geom` sits *below* all three consumers — `kernel/ops`,
`kernel/topo` and `snap.rs` each already import from it — so a shared home costs
no layering violation, no new module and no dependency. Duplication here would be
three private copies of one tolerance band with nothing keeping them in step,
which is `IDEA-15`'s shape (`0.1a` merged two copies of the "no usable direction"
rule for exactly this) rather than `D21`'s.

**Why the move is not made here.** This row owns `crate/src/kernel/ops` and
nothing else. `kernel/geom` is `0.2`/`0.2a` territory, and the
`task-coordination` rule on a foreign file is to stop and report, not to edit.

**So the code is written *movable*, and that is a checkable property, not an
intention.** `crate/src/kernel/geom/intersect.rs#pub fn segments_cross`,
`crate/src/kernel/geom/intersect.rs#fn straddles`,
`crate/src/kernel/geom/intersect.rs#pub fn side_distance` and
`crate/src/kernel/geom/intersect.rs#pub fn segment_distance` take `Line2` /
`DVec2` plus `&Tolerance` and return a verdict. Not one of them names `Ring`,
`Profile`, `ExtrudeError`, a ring index or a `profile_edge` ordinal. The move is
a cut-and-paste plus a `use` — and the paths above are where `0.2b` put them on
2026-08-08; they read `crate/src/kernel/ops/extrude.rs` while this row was
written, which is the claim the property was making.

**What the mover must not take with it.** `check_crossing_segments` itself stays:
it is the traversal, and it is `ops`-shaped — rings, ordinals, and which of three
`ExtrudeError` variants to raise. Only the four leaves above are shared. The
seam between the two is `crate/src/kernel/geom/intersect.rs#pub enum FlatEdge`.

**The arc arm is what makes this worth deciding rather than counting** (`IDEA-90`,
folded into this row's brief). The third consumer is a superset: `snap.rs`'s
unbuilt `Intersection` traverses topology carrying `Line` **and** `Arc`, so it
needs curve/curve where these two need segment/segment. `FlatEdge` is an enum
over a single variant today for exactly that: the pairwise dispatch in
`crate/src/kernel/geom/intersect.rs#pub fn edges_cross` grows a `(Segment, Arc)` and an
`(Arc, Arc)` arm, and the traversal, the pair enumeration, the adjacency rule and
the diagnoses are untouched by it. A bare `Line2` there would have put the arc
case in the traversal. One home can grow that arm; three private copies cannot,
without three edits and three chances to disagree.

**The second consumer is already on the queue and was not duplicated here.**
`IDEA-69` reports that `check_loop_containment` in `validate.rs` shares this
blind spot, and was re-confirmed today by another session; `validate.rs` is
declared by no live row now that `0.4f` is done. It stays where it is rather
than becoming a second task row from this session — promoting it is
`RECUR-IDEAS`'s call, and it is the *consumer*, where `0.2b` is about the *home*.

### 0.2c — `ray_plane` gets the same shared home (filed by `3.4`, 2026-08-08) — done 2026-08-08

**Evidence.** Ray/plane intersection was written twice, with the same tolerance
band and the same refusals, in two files that cannot see each other: a private
`ray_plane` in `crate/src/gumball.rs` (`4.0`) and
`crate/src/command/acquire.rs#fn ray_cplane` (`3.4`) — the first of those two
anchors is gone because this row is what removed it, and the one home is now
`crate/src/kernel/geom/ray.rs#pub fn ray_plane`. Both refused an edge-on ray at
`tol.angular()` on `direction . normal` — sound only because the normal is
unit, which both relied on and each stated separately — and both refused
`t < 0` so that a plane behind the eye cannot be picked under perspective.

`3.4` wrote the second copy knowingly and could not avoid it: `gumball.rs`
belongs to another row, and the alternative was a `pub` reach into it or an
untestable copy in `wasm_api.rs`. This is the same shape `0.2b` resolved for
`segments_cross` and `3.0a` for ray/segment — the third occurrence of one
predicate is the one nobody notices is inconsistent.

**What done looks like.** One `ray_plane` in `crate/src/kernel/geom`, taking a
point and a unit normal (not a `CPlane` — `gumball` intersects planes it builds
from an `Axis`, and a signature that demanded a `CPlane` would force it to
construct one per drag). Both call sites import it and neither keeps a copy.
Behaviour is unchanged in both, which their existing tests already pin: `4.0`'s
drag tests and `3.4`'s `an_edge_on_ray_acquires_nothing` /
`a_plane_behind_the_pointer_acquires_nothing` must pass untouched.

**Must not.** Do not fold `axis_param` in with it — it is a different solve
(ray to *line*) that merely shares the sine test, and merging them would produce
one function with two meanings. Do not change either band while moving it: a
tolerance change hidden inside a move is unreviewable.

**D12 room.** `Surface`-carrying faces (`0.5c` left cylinders unbuilt) will want
ray/surface intersection; a free function over a point and a normal is what that
generalises from, a method on `CPlane` is not.

**What shipped, and the one thing the brief left open.** The brief fixed the
*plane* half of the signature and said nothing about the *ray* half, and the two
obvious spellings are not equivalent. `crate::camera::Ray` is the type both
callers hold, so taking one would have been a two-argument function and a
one-line move — but it would also have been the **first import from `kernel/`
into a module above it**: measured, `kernel/` reaches outside itself in exactly
one place today, `crate/src/kernel/tess.rs` into `crate::geometry`, at the GPU
boundary that module exists to cross. **D21** is the standing precedent and it
refused an upward dependency at the cost of duplicating ~100 lines of prism
builder; the cost of refusing one here is one extra argument. So the shared
routine takes `ray_origin` and `ray_direction` as bare `DVec3`, and
`crate/src/kernel/geom/ray.rs` carries the unit-length precondition in its module
header — the one thing this loses, since `Ray`'s constructor enforces it in the
type and a doc comment does not. `camera.rs` calling `Ray` "a viewing construct"
in its own docs is the same judgement from the other side.

That is also what makes the D12 room above real rather than nominal: ray/surface
lands in the same module, and `SETUP-3`'s stated goal of a kernel that is
"independently consumable — a CLI, a headless geometry service" is not served by
a geometry routine that must name a camera to be called.

**Two consequences worth stating.** `ray.rs` is a **new module beside**
`intersect.rs`, not an addition to it: `intersect` is 2D, three-valued and about
two bounded curves in one plane, and folding a 3D two-valued query in would have
meant rewriting `0.2b`'s carefully argued header to accommodate a different
question. And `ray_cplane` **stays** in `acquire.rs` as a three-line adapter
rather than being deleted — it is not a second copy of the arithmetic, it is the
`CPlane` unpacking the shared signature deliberately refuses to do, and keeping
it is what leaves `Acquire::point` reading as one line. `gumball.rs`'s `plane_uv`
is the same adapter on the other side.

Behaviour is unchanged, as required: no test in either caller was edited, and
neither band moved. The four refusals `ray.rs` now pins with tests of its own —
edge-on scale-freedom across three orders of magnitude of distance, `t == 0` as a
hit while `t < 0` is not, normal-sign invariance, and non-finite input in any of
the four vectors — were previously asserted only indirectly, through two callers'
drag and acquisition tests.

### 0.2b — the segment-intersection primitive gets its shared home (filed by `0.4g`, 2026-08-07) — done 2026-08-08

**The evidence is a decision, not a defect.** `0.4g` was required to decide and
record whether this primitive is shared or duplicated, decided **(a) shared**,
and could not act on it: `0.4g` owns `crate/src/kernel/ops` and `kernel/geom` is
`0.2`/`0.2a` territory. So the code shipped in `extrude.rs` written *movable*,
and this row is the move. The reasoning behind (a) is in the `0.4g` section
above and is not repeated here; what matters for claiming this row is that (a)
was chosen deliberately and that a deferred (a) becomes (b) by default if nobody
carries it out. That is `IDEA-15`'s shape — two copies of one fail-closed band
that drift the first time either is touched — and `0.1a` is the precedent for
merging them after the fact rather than before.

**Done looks like** `crate/src/kernel/geom/intersect.rs#pub fn segments_cross`,
`crate/src/kernel/geom/intersect.rs#fn straddles`,
`crate/src/kernel/geom/intersect.rs#pub fn side_distance` and
`crate/src/kernel/geom/intersect.rs#pub fn segment_distance` living in
`kernel/geom` with `crate/src/kernel/geom/intersect.rs#pub enum Crossing`,
`extrude.rs` importing them, and **every one of `0.4g`'s eleven tests still
passing with no assertion edited**. This is a move, not a rewrite: if a test has
to change, something other than the move happened.

**Done, 2026-08-08.** The home is `crate/src/kernel/geom/intersect.rs`, and the
paths above are the post-move ones — they read `crate/src/kernel/ops/extrude.rs`
while this brief was open. Six of `0.4g`'s eleven tests moved with their subject,
character for character; the other five test the traversal or the profile and
stayed. What moved beyond the four leaves is exactly what the D12 paragraph below
directs: `Crossing`, `FlatEdge` and `edges_cross`. What changed in transit: the
five items a consumer needs are `pub`, `straddles` is not (it is half an answer —
`false` means both "clear" and "too close to tell", the collapse `Crossing` exists
to prevent); the `NaN`-guard comment in `segments_cross` no longer cites
`DegenerateProfileEdge` as the reason it is unreachable, because that guard is
`extrude`'s and a second consumer will arrive without it; and one test was
**added**, `crate/src/kernel/geom/intersect.rs#fn the_edge_dispatch_agrees_with_the_segment_predicate`,
which pins the dispatch as a pass-through — that is the seam the arc arm lands
on, so a divergence there is the failure this row's shape is buying against.
`kernel/geom/mod.rs` declares the module and re-exports **nothing** from it: a
caller writes `geom::intersect::segments_cross`, which names the one copy of the
band, and the `pub use` list stays the geometry types it has always been.

The precondition is checkable before you start, which is the point of having
written it that way — none of the four names `Ring`, `Profile`, `ExtrudeError`,
a ring index or a `profile_edge` ordinal. They take `Line2` / `DVec2` and
`&Tolerance` and return a verdict.

**What it must not do.**

- **Do not take `crate/src/kernel/ops/extrude.rs#fn check_crossing_segments`.**
  It is the traversal, and it is `ops`-shaped: rings, ordinals, adjacency, and
  which of three `ExtrudeError` variants to raise. The four leaves are the
  shared part; the traversal is not.
- **Do not touch `validate.rs`.** Its `check_loop_containment` is the second
  consumer and has the same corner-level blind spot, but that is `IDEA-69`,
  still open, and promoting it is `RECUR-IDEAS`'s call. If `IDEA-69` is promoted
  first, **fold this row into it** rather than running two rows over
  `extrude.rs`.
- **Do not build the arc arm.** See below.
- No new dependency, and no new top-level module — `kernel/geom` already exists
  and `crate/src/lib.rs` is closed.

**The extension it leaves room for (D12): the arc arm.** The third consumer is
`snap.rs`'s unbuilt `Intersection` (Rhino's `Int`), which traverses topology
carrying `Line` **and** `Arc`, so its need is curve/curve where the other two
need segment/segment. `crate/src/kernel/geom/intersect.rs#pub enum FlatEdge` is
an enum over one variant for exactly this, and
`crate/src/kernel/geom/intersect.rs#pub fn edges_cross` is where the
`(Segment, Arc)` and `(Arc, Arc)` arms go. Carry both across unchanged. Building the arms *here*
is the thing D12 explicitly is not licence for: leave the room, write today's
code.

### 0.3b — `NameRole` carries a bounded `FaceSet` (D27, promoted from `IDEA-54`, 2026-08-06)

**Read D27 first.** It records why (c) beat (a), (b) and (d), and the two premise
corrections that changed the question. This section is the shape.

**Evidence.** `crate/src/kernel/topo/id.rs#pub enum NameRole` fixes an edge at
`Edge([FaceRole; 2])` and a vertex at `Vertex([FaceRole; 3])`, and the file already
refers the consequence out: *"when a boolean in Phase 6 first creates one, that
needs a decision recorded in `PLAN.md`, not a guess made here"*. D27 is that
decision. The arity is not merely a type detail —
`crate/src/kernel/topo/validate.rs#UnnameableVertex` (then named
`NonGenericVertex`; `0.4f` renamed it 2026-08-07, and this citation was
re-anchored then) enforces it as a defect, so a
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

### 0.4j — containment refuses on the unbounded plane, and the refusal reads as innocence (promoted from `IDEA-57`, 2026-08-08) — done 2026-08-08

**Evidence, re-measured in the tree on 2026-08-08 before the row was written.**
`crate/src/kernel/topo/validate.rs#pub fn shell_contains_point` walks the shell's
faces and abandons the query the moment *any* face's **surface** comes within
`tol.join()` of the point:

> The *surface*, not the trimmed face: the cheap band. It calls some far-away
> points ambiguous that a projection-inside-the-loop test would resolve, and that
> costs nothing but a `None` where a `Some(false)` was available.

The comment is right about the mechanism and wrong about the cost, because of
what sits one function up. `crate/src/kernel/topo/validate.rs#fn probe_vertices`
returns the first vertex answering `Some(inside)` and `None` otherwise, so
*undetermined* and *no such vertex* arrive at every caller as one value — and
`crate/src/kernel/topo/validate.rs#fn check_shell_containment` asks it for a void
vertex that is **outside** the outer shell. A void none of whose vertices can be
decided is therefore a void with no evidence against it, and
`Defect::ShellNotContained` is never raised.

**The case that makes this a building defect rather than a boxes-are-fine one.**
A full-height shaft: a void spanning its host's own base and top planes, placed
entirely outside the material. Every one of its vertices lies on the host's
z-base or z-top plane, so every probe is refused, and a solid whose cavity is not
in it validates **clean**. Nothing downstream catches it either —
`solid_volume` will report the plausible difference, which is the same shape
`0.4c` and `0.4d` were filed for one level down.

**Done looks like** that solid reporting `Defect::ShellNotContained`, and a void
that legitimately *touches* its host's wall still reporting nothing. Both
directions are the test: the second is what the refusal exists for.

**The fix is the one `0.4c`'s brief named and deliberately did not take** —
project onto the trimmed face and test inside the loop before refusing, so a
point far outside a face's boundary is *decided* rather than abstained on.

**It must not** get there by tightening the band. A void may legitimately touch
its solid's wall, and `loop_polygon` returns a **chord** polygon, so a shell
bounded by arcs is an approximation — refusing near the *trimmed* face is correct
and stays. What changes is refusing near that face's unbounded extension. It must
also not widen into `0.4f`'s arity ceiling, the `InvertedShell` rule, or
`check_loop_containment`'s corner-level blind spot: that last is `0.4k` (filed
2026-08-08, and it was `IDEA-69` until the queue was archived under D42), and is
a 2D question about one face where this is a 3D one about a shell.

**The fixture is shared, which is why this row declares two files and depends on
`0.4i`.** `validate.rs` has already hand-built two local fixtures for want of
one — `0.4f`'s `pyramid` and `0.4h`'s `prism_at` — and `0.4i` is the row deleting
that habit, so the shaft goes into
`crate/src/kernel/topo/test_shapes.rs#pub fn box_with_void_shifted`'s
neighbourhood as a builder, under `0.4i`'s two exactly-representable-base traps,
and the existing builders' signatures do not change.

**D12 — the extension this leaves room for** is the curved face, which is already
on the roadmap twice: `0.5c` refines arc-sided faces for tessellation and D17
puts a cylinder in Phase 6. So the projection must go through the face's
`surface()` and its loop polygons rather than assuming a plane and a polygon in
it; write the inside-the-loop test against what a face *offers*, and a
cylindrical face costs a surface method rather than a rewrite of the containment
walk.

**As shipped (2026-08-08).** The band still runs first and the projection only
resolves it: `crate/src/kernel/topo/validate.rs#fn face_covers_point` projects
through `search_nearest_parameter`, flattens the face's loops about the foot in
the surface's own tangent frame, and reuses
`crate/src/kernel/topo/validate.rs#fn polygon_contains_point` — so `0.4k`'s
corner-level blind spot is now shared by both, and closing it there closes it
here. A face decided *off* contributes **exactly zero** rather than being fanned:
a coplanar exterior point makes `triangle_solid_angle`'s triple product zero to
rounding, and `atan2` at that branch cut swings between `+pi` and `-pi` on the
sign of the noise, so the fan is skipped rather than trusted. The fixture is
`crate/src/kernel/topo/test_shapes.rs#pub fn block_with_shaft`, whose own test
pins the property the row rests on — every corner on a cap plane.

### 0.4k — the validator's loop containment is still corner-level (filed by `0.2b`, 2026-08-08) — done 2026-08-08

**Evidence, read today rather than inherited.**
`crate/src/kernel/topo/validate.rs#fn check_loop_containment` flattens a face's
outer loop and then asks `polygon_contains_point` about the inner loop's
**points** — `polygon.iter().any(...)`. So an inner loop whose every corner sits
inside the boundary and whose *edges* leave it through a reflex notch is reported
as contained. That is the blind spot `0.4g` measured on the *producer* side and
closed there on 2026-08-07 (its table: 2.7 m³ against a truth of 3.2, with
`validate_solid` returning `[]`), and it is the reason the usual division of
labour did not hold — `extrude` promising never to build one is not a backstop
when the validator was written from the same corners.

**Why it is a row now.** It was `IDEA-69`, which the idea queue was archived
under D42 without promoting, and `0.2b`'s brief deferred the call to
`RECUR-IDEAS`, a standing task that no longer exists. Left alone it is recorded
only in this document's prose. It is also cheaper than it was: the predicate has
a home as of `0.2b`.

**One thing changed under it on 2026-08-08 (`0.4j`, read this before starting).**
`crate/src/kernel/topo/validate.rs#fn polygon_contains_point` now has a second
caller: `crate/src/kernel/topo/validate.rs#fn face_covers_point` projects a point
onto a face and asks it whether the point is on the *trimmed* face, which is what
3D shell containment refuses on. So the corner-level reading is the same defect
in two places, and widening the predicate closes both — but it also means a
change to its **contract** (its `None` band in particular) moves
`shell_contains_point`'s answers, and `a_full_height_shaft_is_reported_outside_
and_stays_silent_against_a_wall` is the test that will say so.

**Done looks like** a face whose inner loop crosses its outer loop reporting a
defect, with a fixture that builds one, and
`crate/src/kernel/geom/intersect.rs#pub fn segments_cross` **imported**. Whether
the crossing is a new `Defect` variant or a widening of
`crate/src/kernel/topo/validate.rs#LoopNotContained` is the claimer's call, but
record it: a new variant is a public enum change, and the existing variant names
a `boundary` loop, which a crossing has two of.

**What it must not do.** Do not grow a private copy of the straddle test or its
`join` band — importing it is the whole point of `0.2b`, and a third copy is the
`IDEA-15` shape both rows were filed against. Do not touch `kernel/ops`:
`extrude` already refuses these profiles, and this row is about the solids that
arrive from anywhere else. Do not fold in `0.4j` — that row is 3D shell
containment refusing on a coplanar point, a different function and a different
failure, and this row depends on it only because both own `validate.rs`.

**D12 — the extension it leaves room for** is the same one `0.4j` names, and for
the same reason: a curved face is on the roadmap twice (`0.5c`, D17's cylinder).
Ask the face's loops for their polygons rather than assuming straight edges, so
that an arc-sided inner loop costs a `FlatEdge` variant in `geom::intersect` —
where `0.2b` left room for exactly that — rather than a rewrite here.

**As shipped (2026-08-08).** Corners first, then edges:
`crate/src/kernel/topo/validate.rs#fn check_loop_containment` keeps the corner
test unchanged and, **only where it found nothing**, asks the new
`crate/src/kernel/topo/validate.rs#fn rings_cross` whether the hole's edges cross
the boundary's. The order is `extrude`'s and for its reason — the corner answer
is cheaper and the more specific diagnosis — so "at most one defect per hole"
still holds, and the existing `LoopNotContained` counts are untouched. The
crossing test also runs when every corner was *refused*, which is strictly more
than before.

**The call the row asked to be recorded: a new variant, not a widening.**
`Defect::LoopsCross { face, boundary, other }` names both loops, because a
corner-level escape and an edge-level one send a reader to different places, and
because `extrude` already splits its own diagnosis along that exact line
(`HoleOutsideBoundary` against `CrossingRings`) — a producer and a validator
disagreeing about what to call one fault is how the two stop being readable
together. The `other` field is what makes it non-breaking under **D12**: it is
`face.outer()` in everything this can raise today, and the remaining 2D blind
spot named in that module's header — a hole overlapping *another hole* — is the
same defect over a pair the variant can already express, so closing it costs a
traversal and no enum change. That gap is now `0.4l`.

**`Crossing::Indeterminate` is not a defect here, and that is the opposite of
`extrude`'s call on the same verdict.** A hole drawn flush against its boundary
lands in the `join` band; refusing *input* costs a redraw, refusing *stored*
geometry costs the model, so the validator fails open and its header says so. The
test pins both directions — a hole half a `join` inside its boundary stays
silent.

**The fixture is `0.4g`'s, corner for corner** (`crate/src/kernel/ops/extrude.rs#fn a_hole_spanning_a_reflex_notch_is_rejected`'s
L-plan and notch triangle), so the two sides of the repo can be read against each
other: before this row that solid built, measured **2.7 m³** against a truth of
3.2, and `validate_solid` returned `[]` — re-measured on 2026-08-08 by disabling
the new branch, not inherited. It is checked at the origin and at
`Placement::far_corner`, since the flattening is about a corner of the outer loop
and a placement must move no answer.

**One duplicate died on the way.** `validate.rs` carried its own private
`segment_distance`, character for character the one
`crate/src/kernel/geom/intersect.rs#pub fn segment_distance` exports; importing
the module for `edges_cross` made keeping it indefensible. The traversal routes
through `crate/src/kernel/geom/intersect.rs#pub fn edges_cross` rather than
calling `segments_cross` directly — same predicate one dispatch up, and it is
where that module's own D12 note puts a caller so the arc arm lands in
`geom::intersect` and not here.

### 0.4l — two holes of one face may overlap unchecked (filed by `0.4k`, 2026-08-08) — done 2026-08-08

**Evidence, and it is the module's own writing.**
`crate/src/kernel/topo/validate.rs` lists in its header exactly what it does not
check, and after `0.4k` one 2D entry is left: "a face's hole overlapping *another
hole* on the same face (only hole-against-boundary is asked, at either level of
detail)". Both halves of `crate/src/kernel/topo/validate.rs#fn check_loop_containment`
compare each inner loop against the **outer** one and nothing else, so two holes
that overlap subtract the shared area twice and the face — and the solid swept
from it — measures less material than it bounds. That is
`Defect::ShellsOverlap`'s failure exactly, one level down, and that variant
exists because the shell-level version was worth catching.

**Why it is a row now rather than Phase 6's.** The header used to defer it on
cost: it "needs face-face and edge-edge intersection". Edge-edge is imported into
this file as of `0.4k` and the corner test is a `for` loop over a pair, so what
is left is a traversal over `face.inners()` pairs — the reason the entry is still
open is scope, and `0.4k`'s brief said not to widen.

**Done looks like** a face carrying two overlapping holes reporting a defect —
both the *crossing* pair (their edges cross) and the *nested* pair (one hole
wholly inside another, whose edges cross nothing, so only a corner test sees it,
which is the same split `0.4c` and `0.4k` have against the boundary) — with a
fixture that builds one and the module header's blind-spot list shortened to
match. `crate/src/kernel/topo/validate.rs#fn rings_cross` already answers the
first question and takes two rings, not a hole and a boundary, for this reason.

**What it must not do.** No new `Defect` variant is needed and one should not be
added: `Defect::LoopsCross` names `boundary` and `other` precisely so a
hole-against-hole pair lands in it (`0.4k`, **D12**), and the nested case is
`Defect::LoopNotContained`'s shape — decide which reads better for a pair and
record the call. Do not change `polygon_contains_point`'s `None` band: it is
`shell_contains_point`'s too, and
`a_full_height_shaft_is_reported_outside_and_stays_silent_against_a_wall` is what
will say so. Keep the fail-open convention on
`Crossing::Indeterminate` — the header states it and states why it differs from
`kernel/ops`. Do not fold in the other entry on that list, a loop that crosses
**itself**: it needs a different traversal (one ring against itself, with the
adjacent-edge skip `check_crossing_segments` has and this file does not) and it
deserves its own row.

**D12 — the extension it leaves room for** is `0.5c`'s arc-sided loop, the same
one `0.4j` and `0.4k` name: ask the loops for their polygons and route the
verdict through `crate/src/kernel/geom/intersect.rs#pub fn edges_cross`, so an
arc costs a `FlatEdge` variant there rather than a rewrite here.

**The call the brief asked for, recorded: both hole-against-hole shapes raise
`Defect::LoopsCross`, the nested one included.** The alternative — nesting as
`Defect::LoopNotContained`, matching the corner-test/edge-test split — was
rejected on `0.4c`'s own precedent one level up, which is the closest thing in
the repo to this question: at the shell level the *corner*-detected sibling
overlap raises `ShellsOverlap`, a **pair**, and `ShellNotContained` is kept for
"outside the outer" alone. The axis that picks the variant is therefore which
loops are compared, not which test saw it, and the parallel now reads
`ShellNotContained`/`LoopNotContained` against the outer, `ShellsOverlap`/
`LoopsCross` against a sibling. Naming one loop of a pair would also send the
reader hunting for the other, which is the complaint `LoopsCross` was split out
over in the first place.

**What that cost, since it is not free.** A nested pair crosses nowhere, so the
variant's `Display` no longer says "cross": it reads "loops A and B of face F
overlap: a hole lies inside the boundary and clear of every other hole", true of
all three shapes it can now raise. `0.4k`'s sharper wording for the boundary case
— "its hole leaves the face between two corners" — moves into the variant's own
doc comment, where the crossing/nesting split is spelled out for a programmer.
The trade is deliberate: a message that lies for one of its shapes is worse than
one that states the rule for all of them, and the variant *name* is read where
the doc that qualifies it is. Renaming it to `LoopsOverlap` would have been the
tidier third option and was refused as churn a day after `0.4k` minted it, with
`PLAN.md`'s completed sections citing it.

**Shipped:** `crate/src/kernel/topo/validate.rs#fn check_loop_containment` grew a
second traversal over `face.inners()` pairs, mirroring
`crate/src/kernel/topo/validate.rs#fn check_shell_containment` down to the defect
order (boundary defects first in hole order, then pairs in pair order) and the
no-skip rule for a hole already reported. The corner half is
`crate/src/kernel/topo/validate.rs#fn any_corner`, the 2D twin of `probe_vertices`
with the same `inside: bool` and the same fail-open reading of a refusal, and the
existing hole-against-boundary check now goes through it too. Two tests, each
verified to fail with the new traversal disabled: a **plus** of two bars whose
every corner is outside the other bar (only the edge test can see it; 28 m³
against a truth of 29) and a hole **swallowed** by a larger hole whose rings cross
nowhere (only the corner test can see it; 19 m³ against 20), both run at the
origin and at `Placement::far_corner`, with two *disjoint* holes asserted valid
first — nothing in `test_shapes` had built a two-holed face before this row, so
the false-positive case had never been asked either.

### 0.4m — a loop that crosses itself validates clean (filed by `0.4l`, 2026-08-08) — done 2026-08-08

**Evidence, measured while finishing `0.4l` rather than inferred.** With `0.4l`
in, `crate/src/kernel/topo/validate.rs`'s blind-spot list has one 2D entry left,
and it is the one the module has carried since `0.4c`: a loop that crosses
**itself**. A 6x6x1 prism whose single hole is a bow tie —
`[(1,1), (1,4), (4,1), (4,4)]` — reports `solid_volume` **36.0 m³** and
`validate_solid` **`[]`**: the hole's two lobes have equal and opposite signed
area, so a hole the modeller drew removes *nothing at all* and nothing says so.
Lopsided is worse because the number looks plausible:
`[(5,5), (5,1), (1,4), (1,1)]` reports **34.0 m³** with zero defects, where the
hole's actual footprint (the union of its lobes, 50/7 m²) leaves **28.86**.

**It is only half-caught today, and by accident.** The same bow tie as an *outer*
profile does get reported — a symmetric one as `Defect::InvertedShell` (volume
0.0) and a lopsided one as `Defect::LoopWindingReversed` on both caps — because
the lobes cancel in the signed area those two checks read. Both diagnoses send
the reader after a winding or a normal, which are correct. `kernel/ops/extrude.rs`
refuses the profile on the producer side as `SelfIntersectingRing`, so this is
the same producer/validator asymmetry `0.4g`/`0.4k` closed for the boundary case,
one entry further down.

**Done looks like** a face whose outer loop or whose hole is a bow tie reporting
a defect that names the *loop* and says it crosses itself, with the two measured
fixtures above pinned (the silent 36.0 and the plausible 34.0), and the module
header's blind-spot list carrying no 2D entry at all.

**What it must not do.** Do not point
`crate/src/kernel/topo/validate.rs#fn rings_cross` at one ring twice: it
deliberately skips **no** pair, and its doc says why — two *distinct* loops of one
face are not entitled to a shared corner, whereas every ring shares one between
each adjacent pair of its own edges. The self test is a second traversal with the
adjacent-edge skip `crate/src/kernel/ops/extrude.rs#fn check_crossing_segments`
already
has; read that one before writing this one. **The `Defect` question is yours and
must be recorded:** this fault is *one* loop, and every pair variant here names
two — `Defect::LoopsCross` with `boundary == other` would be a lie of a different
kind than the one `0.4l` weighed, so a new variant is the likely answer and, on
`0.4l`'s reasoning, the diagnosis a reader can act on decides it. Keep the
fail-open reading of `Crossing::Indeterminate` (the header states why it differs
from `kernel/ops`) and do not touch `polygon_contains_point`'s `None` band, which
is `shell_contains_point`'s too.

**D12 — the extension it leaves room for** is `0.5c`'s arc-sided loop, the same
one `0.4j`, `0.4k` and `0.4l` name: build the edges through
`crate/src/kernel/geom/intersect.rs#pub fn edges_cross` so an arc costs a
`FlatEdge` variant there and not a rewrite here.

**The `Defect` call the brief asked for, recorded: a new variant,
`crate/src/kernel/topo/validate.rs#LoopSelfCrosses`, carrying `face` and
`boundary` and nothing else.** `LoopsCross` with `boundary == other` was refused
on the axis `0.4l` set: the variant that names a **pair** exists *because* naming
one of two loops sends the reader hunting for the other, so repeating one loop in
both fields tells them to go looking for a second loop that does not exist. Two
fields rather than four: the crossing pair of *edges* was considered — it is what
`ExtrudeError::SelfIntersectingRing` reports — and left out, because the loop is
the whole of the fix (the modeller redraws that ring) and because the chord
polygon this is measured on would name the wrong two edges the day a loop has
arcs, where "this ring crosses itself" survives that change. `outer: bool`, which
`LoopWindingReversed` carries, is also absent: that variant needs it because the
*rule* differs between a boundary and a hole, and here it does not.

**Two corrections to the brief above, both measured 2026-08-08 rather than
argued.**

1. **The outer bow tie was not "half caught" after this row — the symptom is
   *replaced* by the cause, and correctly.** A symmetric outer tie did report
   `Defect::InvertedShell` (volume 0.0) and does not any more, because
   `crate/src/kernel/topo/validate.rs#fn validate_solid` has always refused to
   read the volume of a shell carrying any defect ("an inverted-shell defect on
   top of a non-manifold-edge one sends the reader after the wrong problem"), and
   the caps now carry one. The lopsided tie's `Defect::LoopWindingReversed` is a
   *face* defect, is not suppressed, and is not wrong — the ring really does wind
   clockwise on balance — so that one arrives beside the cause, two per prism.
   The brief's reading of which check fires was right; what it could not know is
   which of the two survives.
2. **Pointing `rings_cross` at one ring twice would have worked today, by
   accident, and the row is still right to refuse it.** Measured: it answers
   `false` for a square and for the L-plan and `true` for a bow tie. It does so
   because every edge coincides with itself and every adjacent pair meets at
   distance zero, both of which are `Crossing::Indeterminate`, which this module
   drops — so the answer rests on the fail-open convention, not on the traversal.
   The same accident runs the other way in the new code:
   `crate/src/kernel/topo/validate.rs#fn adjacent_in_ring` is **inert** under the
   current predicate (deleting the skip changes no answer in the repo, since two
   edges sharing an endpoint can never straddle each other's carrier by `join`),
   and is kept because `kernel/ops/extrude.rs` reads that same band as a refusal,
   where the identical skip is what keeps every profile ever drawn from being
   rejected. A rule that is stated survives a convention moving under it.

**Shipped.** `crate/src/kernel/topo/validate.rs#fn ring_self_crosses` is the
second traversal — every pair of a ring's own edges, skipping the adjacent pair
each corner joins, the verdict from `edges_cross` as before — raised per loop by
`crate/src/kernel/topo/validate.rs#fn check_loop_self_crossing`, over the
**outer loop and every hole**, since a boundary can be a bow tie too. The
flattening both planar passes need is hoisted into
`crate/src/kernel/topo/validate.rs#fn flatten_face_loops`, which projects a
face's loops into one orthonormal frame once and hands the result to the self
test and to `crate/src/kernel/topo/validate.rs#fn check_loop_containment` (whose
own behaviour and defect order are unchanged; it now takes the flattened loops
instead of a `Topology`). The one line that turns corners into edges is
`crate/src/kernel/topo/validate.rs#fn flat_edges`, shared by both traversals, so
D12's arc arm reaches them together. The self test runs **first** per face: a
ring that crosses itself makes the containment answers about it the nonzero-
winding reading of a shape with no inside, and the reader who sees both knows
which to fix. Three tests, each verified to fail with the check disabled:
`crate/src/kernel/topo/validate.rs#fn a_hole_that_crosses_itself_is_reported`
(the brief's two fixtures, 36.0 and 34.0, one defect per cap and nothing else,
the lopsided one at `Placement::far_corner` too — the symmetric one is asserted
at the origin only, since its exactly-zero signed area is float noise once
placed and the winding verdict on it is then not a stable thing to assert),
`crate/src/kernel/topo/validate.rs#fn an_outer_loop_that_crosses_itself_is_reported`
(the exact defect lists in correction 1), and
`crate/src/kernel/topo/validate.rs#fn a_ring_that_only_touches_itself_is_not_condemned`
(the false-positive half: a triangle, a square, the L-plan, and a comb tooth
stopping half a `join` short of the edge below it, which is undecidable and so
not a defect — the same tooth ten bands through it is).

### 0.4i — shared fixtures gain a placement (from `0.4h`, 2026-08-07) — done 2026-08-08

**Evidence.** Every shared B-rep fixture builds at the world origin and cannot be
told otherwise: `crate/src/kernel/topo/test_shapes.rs#pub fn prism` takes a
profile, holes and a height, and `box_solid`, `holed_prism` and `box_with_void`
all go through it. `0.4h` needed the same solids *somewhere else* — its entire
defect only appears far from the origin — so it hand-assembled a local `prism_at`
from `add_prism` inside `topology.rs`'s own test module. That is the second local
copy of the idea; `crate/src/kernel/topo/test_shapes.rs#pub fn box_with_void_shifted`
is the first, for a narrower shift. `validate.rs` needs a third the moment anyone
checks a containment or winding rule far out.

The cost of not having it is measured, not hypothetical: a 1 mm cube at 9999.9 m
measured **-8.85e-5 m³** against a truth of 1e-9 and was rejected as
`InvertedShell` for the wrong sign — and no fixture in this repo could build that
solid.

**Done looks like** a placement on the shared builders, `topology.rs`'s local
`prism_at` deleted, and its three far-from-origin tests passing through the
shared one. Both files are declared for exactly that reason.

**Two traps that must be written into the builder's doc**, both measured by
`0.4h` on 2026-08-07 and both of which make a far-from-origin fixture *silently
vacuous* rather than merely weak:

1. **An exactly representable base defeats the test.** Placed at 9000.0 m the
   corners are integers, every cross product lands well inside f64's 53 bits, the
   whole sum is exact, and the fixture passes against the *broken*
   implementation. 9999.9 has no exact binary form; that is the ordinary case.
2. **The feature must be small next to the distance, not merely far away.** A
   2 m box with a 1 m void at such a base is also exact, by luck of the bit
   patterns. `0.4h`'s cavity fixture is 1 mm in a 2 m block for this reason.

**It must not** change the existing builders' signatures — `box_solid`, `prism`
and `holed_prism` have callers in `validate.rs`, `name_index.rs` and
`topology.rs`, and this row owns only two of those files — and must not fold in
`IDEA-124`, which complains that every fixture is a *prism*. That is shape
variety, needs a non-prism solid, and is a different row.

### 0.4h — volume about a local origin (promoted from `IDEA-36`, corrected by `IDEA-59`, 2026-08-07)

**Evidence: two modules in this kernel disagree in writing about one rule.**
`crate/src/kernel/topo/topology.rs#fn fan_volume` sums `apex.dot(w[0].cross(w[1]))`
over the **absolute** points `loop_polygon` returns, and
`crate/src/kernel/topo/topology.rs#pub fn signed_volume` consumes that as a
magnitude, not a sign — so `crate/src/kernel/topo/topology.rs#pub fn solid_volume`
inherits whatever the cross products lost. One directory over,
`crate/src/kernel/ops/extrude.rs#fn vector_area_stays_accurate_for_a_footprint_far_from_the_origin`
records `0.4b` measuring exactly this form and rejecting it: for a 1 mm ring at the
far edge of the ±1e4 m model range, twice the area is 2e-6 m² while the cross
products of absolute coordinates are ~1e8, so the world-origin form "keeps about
four digits where taking the ring's own first corner keeps every one". Same
arithmetic, same coordinate range, opposite conclusions.

**The property that makes the fix legal is already stated and already tested next
door: translation invariance.** For a closed ring the offset terms telescope to
zero, which `0.4b` asserts directly. A closed shell is the same argument one
dimension up, so subtracting a shell-local origin from every point before fanning
cannot change the answer — it only changes how much of it survives.

**What the row must measure before it changes anything.** `IDEA-36` is promoted on
a *mechanism*, not on a measured volume, and this section says so rather than
inheriting a number nobody took. The existing far-from-origin case is not evidence
either way: `0.4b`'s test extrudes a **1 m** prism at 1e4 m and gets `Some(2.0)`
exactly, because metre-scale coordinates out there are still comfortably
representable. So: **first** add a failing test for a *small* feature far out — a
1 mm × 1 mm × 1 mm box at 9999.9 m, volume against the closed form — and record
the observed error in the session log. **If the loss is not there, release this row
and say so**; a promoted row that measures its own premise false is a good outcome,
and the honest one.

**Then**, given a real loss: fan each shell about a shell-local origin (its first
vertex is enough, and needs no bounds walk), and turn
`crate/src/kernel/topo/topology.rs#fn signed_volume_matches_the_closed_form_and_ignores_the_origin`
into a test that earns its name. It asserts origin-independence today with **every
fixture sitting at the origin** — boxes at 0 and the L-plan over 0..6 — so the
property in the title is claimed and never exercised. That is the second half of
the row and is worth as much as the first.

**Scope: `crate/src/kernel/topo/topology.rs` only, and that is `IDEA-59`'s
correction rather than caution.** `IDEA-36` named two other consumers and both are
already safe. `crate/src/kernel/topo/validate.rs#fn fan_solid_angle` subtracts the
query point from every corner *before* the cross products, so `0.4c`'s containment
sum is local by construction and carries none of the loss. And
`crate/src/kernel/topo/validate.rs#fn check_loop_winding` sums absolute cross
products too but takes only `sense`'s **sign**, where cancellation has to be total
before it flips. Both live in `validate.rs`, which is `0.4f`'s — so a row that
followed `IDEA-36` as filed would have taken a file it does not need for a change
neither function wants.

**It must not** touch `validate.rs`, add a dependency, change any public
signature, or move the render-origin offset into the kernel. That offset is a
render concern by D8 and this is a *numerical* fix inside one function's arithmetic:
the local origin here is private to `signed_volume` and never leaves it.

**D12 — the extension is the curved shell.** `signed_volume` is already documented
as a **chord** volume for curved edges, so the day a `Surface` variant besides
`Plane` exists the fan gains a refinement step per face. Choosing the shell's first
vertex over, say, the bounds centre keeps that additive: a refinement adds points to
a ring, and a first-vertex origin is still a point on the refined ring, whereas a
bounds centre would move as the chords do and make the two paths disagree by
construction.

**Ownership.** `topology.rs` is `0.4e`'s file and `0.4e` is done, so this row's dep
is `0.4e` — which also orders it against `0.4`, whose `crate/src/kernel/topo`
directory contains it. `IDEA-36`'s stated blocker was that the file belonged to
nobody; that is what has changed.

**Outcome, 2026-08-07 (`keogram.20260807-215637-b35`) — measured true, and the
"it must not touch `validate.rs`" clause did not survive contact.** The
measurement the row demanded came back at **-8.85e-5 m³** for a 1 mm cube at
9999.9 m against a truth of 1e-9, so the row was implemented rather than
released. Two things this section got wrong are worth leaving in place rather
than editing away, since both are the kind of thing the next measure-first row
will repeat:

1. **The severity was understated by the number it inherited.** "About four
   digits" describes a **1 m** body at 1e4 m. A 1 mm one loses the sign, and the
   sign is read outside this module — `validate` turns it into `InvertedShell` —
   so this was a correctness bug wearing a precision bug's clothes.
2. **`validate.rs` had to be opened after all, and not for either function this
   section cleared.** `IDEA-59` was right that `fan_solid_angle` and
   `check_loop_winding` want nothing; what it could not see is that a
   `#[cfg(test)]` fixture in the same file *guards a premise* that only held
   under world-origin arithmetic. See the Session log. The file set was widened
   by the user, scoped to that one fixture, and the row now carries deps on
   `0.3b`/`0.4c`/`0.4f` so the graph orders it behind the three rows that already
   declare `validate.rs`.

The D12 choice above was taken as written — the shell's **first corner**, not a
bounds centre — and `crate/src/kernel/topo/topology.rs#pub fn signed_volume`
records the reasoning at the point of use.

### 0.4f — `NonGenericVertex` becomes an arity ceiling (D27)

**Evidence.** `crate/src/kernel/topo/validate.rs#UnnameableVertex` — named
`NonGenericVertex` when this row was written, and renamed by it — rejects any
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
Separately, `extrude_polygon`'s unguarded `normalize` was inside the module `D9`
deletes; do not touch it. (**The anchor that stood here pointed at
`fn extrude_polygon` in the deleted `geometry/extrude.rs`, and is named rather
than repointed: `0.8a` deleted that file on 2026-08-07, so there is nothing to
point at, and an anchor is a live claim about a file — writing one for a file
that is gone is a finding waiting to happen, and repointing it at surviving code
would falsify the record. The observation is kept
because it is *why* the row left the third copy alone, not because the code is
still there.**)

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

### 1.3 — Phase 1's chrome: the command line reaches the app (promoted from `IDEA-32`, 2026-08-07) — done 2026-08-08

**The evidence, re-measured this pass.** `registry.rs`, `parser.rs`,
`session.rs` and `history.rs` are all done and all pure. Nothing outside them
uses any of it: `Registry` appears in `crate/src/command/session.rs`,
`crate/src/command/history.rs` and their own tests, and **nowhere else in the
crate**; `crate/src/wasm_api.rs` contains neither `commandInput`, `commandKey`
nor `commandState`, and the only occurrence of the string `PromptState` in that
file is a comment. So the phase with the highest test value in the plan is
invisible to the user, and PLAN.md's own Phase 1 checklist has carried both
unticked boxes — the `wasm_api` line and the `CommandLine.svelte` line — since
`1.0` landed on 2026-08-05, with no row in `.aurora/tasks.tsv` for either.

This is the same defect `0.8b` exists to fix one subsystem over, and it is
promoted for the same reason: a shipped, tested module that no caller reaches is
indistinguishable, from the app, from a module that was never written.

**One thing `2.1a` left you, if a command ever names an object** (2026-08-08).
The boundary type for an object id is now `ObjectHandle`, a plain
`{index, generation}` object, chosen partly *because* it parses — the chrome can
author one, so it works as an **argument** and not only as a return value. The
Rust half of that direction is deliberately unwritten: `ObjectId` has
`index`/`generation` accessors but no `from_parts`, because nothing calls one
yet. Adding it is one `pub const fn` over the public `EntityId::new` — but it
lives in `crate/src/geometry/objects.rs`, which **neither this row nor `4.1`
declares**, and `2.1a` had to have its own `files` widened for exactly that
reason. Budget for the same widening rather than discovering it mid-session.

**Definition of done.**

1. `App` holds one `Session`, built once from a `Registry` of the real command
   specs — not a test fixture, and not a second registry beside an existing one.
2. `crate/src/wasm_api.rs` exports `commandInput(text)`, `commandKey(key)` and
   `commandState()`. The UI **pulls** after each call; Rust has no push channel.
3. `src/lib/components/CommandLine.svelte` exists, is mounted in
   `src/lib/components/AppShell.svelte`, is docked **top** (Rhino convention),
   and a typed command reaches the session and its prompt comes back.
4. `src/lib/aurora/state.svelte.ts` gains the three calls, matching the
   hand-written-facade shape `0.7c` established.
5. A **host** test pins the mirror against the pure struct (below).

**The prompt state crosses by mirror, not by attribute — and the checklist is
stale on exactly that point.** Its line still reads "Expose `PromptState` via
`#[wasm_bindgen(getter_with_clone)]`", which was written before `0.7b` landed
**D29**. `crate/src/command/session.rs#pub struct PromptState` is a pure module,
so invariant 1 forbids it naming `wasm-bindgen` **in any form, `cfg_attr`
included** — `crate/tests/purity.rs` fails if you reach for the attribute, which
is `TOOL-12`'s whole point. `wasm_api.rs` therefore carries a mirror struct with
`From` in both directions, exactly as `Projection` and `StandardView` already
do. **Correct that one checklist line in the same edit**, rather than leaving
PLAN.md instructing the next reader to do what a test refuses.

**The one new guard this row owes.** `IDEA-32`'s closing clause is the real
risk and it is not covered by anything today: a hand-written mirror and its pure
original drift silently, and the compiler is happy either way because `From` is
written by hand too. Pin it the way `TOOL-12` and `TOOL-23` pinned their
invariants — a **host** test comparing the two declarations as *text*, since
`wasm_api.rs` is `#[cfg(target_arch = "wasm32")]` and no host test can link it
(`IDEA-114`) — and include a synthetic failing direction. A guard that has never
failed is how `TOOL-2` first shipped broken.

**Do not touch `Session::finish`.** Read the `1.1` entry: the session is a
coroutine the caller advances, `finish` also runs from inside `handle`, and
`1.2` proved the undo record is the **caller's**. Pipe every completed reply
through `crate/src/command/history.rs#pub fn record`.

**`1.2a` (done 2026-08-08) constrains what `App` holds, so read it before
adding a field.** The ring's unit is
`crate/src/command/history.rs#pub struct Snapshot` — the `Document` **and** the
`Topology` — and `record`/`undo`/`redo` all take one, so the state a command
mutates is a `Snapshot` rather than a `document` and a `topo` sitting side by
side. That is deliberate: a caller that cannot hold the two apart cannot let
them drift, which is the failure `1.2a` fixed inside the ring. The second half
is the caller's and nothing enforces it — **a restore changes which solids
exist, so the GPU-side mirror must be re-synced after an undo or redo** exactly
as after any other change (`IDEA-38` is the general form: nothing stamps a
`Topology`, so no cache can notice by itself).

**Ownership and ordering.** `crate/src/wasm_api.rs` is contended by `0.8b`,
`2.1a`, `4.1` and `SETUP-3`; this row depends on `0.8b` and `2.1a` because both
rewrite that export surface first, and **`4.1` gained a dependency on `1.3`
purely to order the two rows over that file** — `4.1` needs nothing from here,
and Phase 1 chrome before Phase 4 chrome is the roadmap's own order.
`SETUP-3` is ordered transitively through `4.1`. `CommandLine.svelte` is a new
file no row declared; `AppShell.svelte` is declared here for the first time,
because mounting the component is an edit to it.

**Out of scope.** The autocomplete dropdown, `ArrowUp` history, clickable option
chips and global keydown-focus are on the checklist and are **not** this row:
this is the boundary plus a line the user can type into. Widening it is how a
chrome row becomes unfinishable.

**Verify by hand.** `done` does not run `pnpm typecheck` until `TOOL-11`, and a
bare `pnpm typecheck` reads whatever generated `pkg/*.d.ts` is on disk — `0.7c`
measured both directions of that being wrong. Run `pnpm build:wasm:dev` **then**
`pnpm typecheck`, in that order. (`TOOL-11` has since landed, so `done` runs
`typecheck` itself for a row owning a `.svelte`/`.ts` file — the build-first
ordering still has to be done by hand, and was.)

**How it landed (2026-08-08, as `substorm.20260808-151430-4b2`).**

`crate/src/wasm_api.rs#fn dispatch` is the caller the coroutine needed, and it
is the only one: `handle` the event, act on the reply, then pipe **every** reply
through `crate/src/command/history.rs#pub fn record`, which takes a record for a
completion and none for anything else. `Session::finish` was not touched.

`App` holds a `crate/src/wasm_api.rs#state: Snapshot`, not a `Document` beside a
`Topology` — `1.2a`'s reason applies to the caller exactly as it applied inside
the ring, and the field it replaced (`topo: Topology`) is the one that entry
cites as the defect.

**The registry is one command, and that is a `D12` decision rather than an
unfinished one.** A registered name is an accepted input, and withdrawing one is
not backwards-compatible, so `crate/src/wasm_api.rs#fn command_registry` holds
only what this build can carry out: `ZoomExtents` (alias `ze`), which is Rhino's
own name and belongs to no later row. Every other command on the roadmap is
already owned — `Delete`/`SelAll`/`SelNone`/`Hide`/`Show`/`Lock` are `2.3`'s,
and `3.4`'s brief says in as many words that it is the row which adds the Phase 3
tool specs to *this* registry. Registering those names now would hand the user
six commands that start, ask nothing and end.

**What `3.4` inherits, and what it must change.** `dispatch`'s `Started` arm
runs the command and finishes it in the same turn, which is the path
`command/session.rs` documents for a command that asks nothing (`SelAll`). That
is the whole of what a build with no tool contract can do — `CommandSpec` carries
no execution closure — so the arm is where a tool's first `Prompt` gets asked
instead once `3.2` lands. Dispatch is on the **canonical name**, because a
`CommandId` is opaque and there is nothing else to match on yet.

**Two conditions gate a record, not one, and `3.2` settled that the same day.**
`History::record` decides whether the *reply* is a completion; `dispatch` decides
whether there is anything to record at all, because the ring holds `Snapshot`s
and `ZoomExtents` moves the camera, which is not in one. Recording it anyway
would push a snapshot identical to the last and cost a `Ctrl+Z` that appears to
do nothing — the cost **D48** names in writing. `perform` therefore returns a
`bool`. That is the same rule
`crate/src/command/tools/runner.rs#pub struct ToolRunner` states with a type
(`Effect::Model`), and the typed one is what survives: **`3.4` should delete
`perform` and its `bool` when it routes commands through the runner**, rather
than keeping two callers of `History::record`.

**The mirror drift check is in `crate/tests/purity.rs`, not a new file.** The
row's `files:` column was widened for it (user-directed): `wasm_api.rs` is
`wasm32`-gated so D40 forbids a test module in it, the other three files are
TypeScript, and a new file under `crate/tests/` is `SETUP-3`'s under **D31**.
`crate/tests/purity.rs#fn every_mirror_matches_the_pure_type_it_mirrors` compares
all four mirrors' member lists — names, order, and field types with the mirror's
declared renames undone — and the header section "D29's bill" records which of
the four drifts the compiler already catches and which three it cannot.

### GATE-1 — the seed scene becomes one source (D44, promoted from `IDEA-44`, 2026-08-08) — done 2026-08-08

**Evidence.** `crate/tests/gate.rs` `mod seed` repeats the footprint, box and
prism arguments that `src/lib/aurora/state.svelte.ts` then passed from its own
`seedExampleScene` (retired by `F2`) as Rust
constants — re-verified exact at promotion: `[0,0,12,0,12,5,5,5,5,11,0,11]`,
height `3.2`, box `(-7,3,0,5,6,6.5)`, prism `(-7,-5,0,0.4,16,3.2)` — because a
host test cannot reach TypeScript. Nothing pairs the two copies, so editing
`seedExampleScene` silently invalidates every "no visible difference" number
the gate asserts, including the `RenderOrigin::ZERO` claim that makes the
comparison exact.

**What done looks like.**

1. `crate/src/geometry/seed.rs` holds the scene as plain `f64` data with a doc
   header naming itself the ONE source. `geometry/` is the home because its
   module header already declares itself free of `wgpu`/`wasm-bindgen` (D40),
   so the wasm export and the host gate can both read it. Register the module
   in `geometry/mod.rs`.
2. `wasm_api.rs` exports `seed()`, building the three objects through the SAME
   `add_extrusion`/`add_box`/`add_prism` paths the chrome drives today — same
   order, because object ids and slots feed the gate. Numbers in, existing
   results out: no new exported types, so D29's mirror question does not arise.
3. `seedExampleScene` in `state.svelte.ts` becomes one call to `seed()`.
4. `gate.rs` deletes its `mod seed` and reads `crate::geometry::seed`. The
   oracle numbers DO NOT CHANGE: this row moves data, it does not touch the
   scene. A shifted gate number means you changed the scene — stop and find
   out why.

**Must not.** No `renderer.rs`/`scene.rs` edits; do not reorder or "clean up"
the three creations. Deleting `mod seed` may kill PLAN.md anchors into
`gate.rs` — run `./scripts/check_citations.sh` before and after, and follow
`0.8a`'s convention (quote the deleted text, name this row and the date) if
one breaks.

**D12 room.** `IDEA-44`'s option (d) — delete the seed once Phase 3 tools can
draw a scene — shrinks to deleting one module and one export. Do not build
scene variants or parameters; one scene, verbatim.

**As built** (2026-08-08). All four numbers moved verbatim and every gate
literal held — confirmed the hard way as well as the easy one: setting
`L_PLAN_HEIGHT` to 3.3 fails two gate tests with "measured 297 m3, not 288" and
"max corner sits 0.0999 m from the frozen", which is the pairing this row
exists to create. `L_PLAN_BASE_Z` is new: the base plane was a bare `0` in the
chrome and a bare `0.0` in `gate.rs`, so it was the one seed number with *no*
copy anywhere and is now data like the rest.

**The brief did not say who names the objects, and the answer is a boundary,
not a detail.** `seedExampleScene` fed the chrome's `ObjectPanel` list through
`#record`, whose `detail` strings — "5 x 6 x 6.5 m", "6 pts, 3.2 m high" — are
*derived from the seed numbers*, so leaving them would have kept a second copy
in exactly the form this row removes: one that goes on reading plausibly after
the scene beneath it changes. The split taken is **numbers in Rust, names in
the chrome**: `seed()` returns only the ids (a `Float64Array`, no new exported
type, so D29's mirror question stays shut), and `SEED_OBJECTS` in
`state.svelte.ts` carries three kind/detail pairs that state no dimension —
"Concave floor plan, extruded", not a measurement. Positional pairing is safe
because `seed()` **stops at the first shape it cannot build**, so the ids are
always a prefix of the seed's order; a short return sets `errorMessage`, which
is the user-visible signal `#record(undefined, …)` used to give. Seed shapes
are fixed data the gate proves valid, so that path is a kernel disagreement,
not user input, and the `add_*` method logs the reason.

**For (d), the deletion list is now exactly:** `geometry/seed.rs`, `seed()` and
its header section in `wasm_api.rs`, `SEED_OBJECTS` + `seedExampleScene`, and
the `use` plus the four `seed::` reads in `gate.rs`.

### 3.1 — Ortho + Planar constraints (Phase 3 groundwork, filed 2026-08-08) — done 2026-08-08

**Evidence.** The Phase 3 checklist requires "Ortho + Planar in v1". Every
tool acquires points; `3.0` deliberately scoped constraints out of `snap.rs`,
and no module owns them.

**What done looks like.** `crate/src/command/constraint.rs`, pure: a
`Constraints` state (Ortho on/off, Planar on/off) and one application function
taking the raw world point, the reference point (last picked), the active
`CPlane` and `&Tolerance`, returning the constrained point. Ortho projects
onto the nearest CPlane axis THROUGH THE REFERENCE — Rhino semantics: relative
to the last point, in the CPlane, not world axes — and the 45° boundary is
decided by the angular band, not `==`. Planar holds the point at the
reference's CPlane elevation. Define and TEST the composition order (Planar
then Ortho, both in the CPlane frame, so the pair cannot disagree). Host tests
per the repo standard: axis-selection boundaries, far-from-origin placement
(`0.4h`'s lesson), mutation-checked.

**Must not.** No `session.rs`, `snap.rs` or tool edits — the policy question
"does a snap hit override Ortho?" (Rhino: yes) is ACQUISITION policy and
belongs to `3.4`'s loop, not this module. This row builds the pure function
and registers the module in `command/mod.rs`, nothing else.

**D12 room.** SmartTrack inference lines (the checklist's named stretch): the
reference-point parameter is the seam — an inference engine supplies candidate
references and the constraint math is unchanged. Named, not built.

**As built** (2026-08-08). `Constraints::apply(raw, reference, cplane, tol)`,
with three decisions worth knowing before `3.4` wires the acquisition loop.

1. **The two constraints act on disjoint coordinates.** Written in the CPlane
   frame relative to the reference, a point is `(du, dv, dw)`: Ortho rewrites
   `(du, dv)`, Planar zeroes `dw`, neither touches the other's. The brief's
   composition order (Planar then Ortho) is therefore tested and cannot matter.
   The rejected reading is "project the 3-D point onto the axis *line*", which
   zeroes `dw` as a side effect and so makes Ortho subsume Planar — one of the
   two status-bar toggles would be dead whenever the other was on.
2. **The CPlane's origin is never read** — only its axes. Both constraints are
   defined against the reference ("a plane parallel to the CPlane *through the
   last point*"), so the whole computation is `reference + axes * (delta from
   the reference)`. That is also why it holds at the ±1e4 m model bound: no
   site-scale coordinates are ever subtracted from each other.
3. **The 45° tie is an angular band** through `Tolerance::parallel`, resolved to
   the X axis. Two measured reasons, not one: a *linear* band on `|du| - |dv|`
   has an angular width that varies with distance from the reference (1e-4 rad
   at a millimetre, 1e-11 rad at the model bound), and a bare `|du| >= |dv|` is
   decided by the last bit of a dot product — mutating the band away reddens
   `the_two_constraints_commute`, because the two orders recompute `du`/`dv`
   from points an ulp apart, pick different axes and land `|d| * sqrt(2)` apart.

`reference` is `Option<DVec3>` — the shape of `Session::last_point` — and
`None` (the first point of a command) means every constraint is inapplicable,
as in Rhino. A supplied-but-non-finite reference is rejected *even on the
no-constraint path*, so a corrupt command state cannot surface later as a bug
that only appears once the user switches Ortho on. All six defects above were
mutation-checked red, then reverted.

### 3.2 — the tool contract, proven by `Line` (Phase 3, filed 2026-08-08, done 2026-08-08)

**What landed (done 2026-08-08 by `keogram.20260808-151511-cce`).**
`crate/src/command/tools/` holds the contract
(`crate/src/command/tools/mod.rs#pub trait Tool`: `spec` / `begin` / `advance` /
`commit`), the loop that drives it
(`crate/src/command/tools/runner.rs#pub struct ToolRunner`) and `Line`. **The
undo rule is structural, not per-tool**: the runner is the only caller of
`History::record` for a tool, so no tool can forget to take a record or take
two, the same way `record` reading the reply means no caller has to know which
replies count. It ends a run in `1.2`'s order — apply, finish, record — and on
the Enter-at-a-prompt path it passes the session's own `Reply::Completed`
through instead of calling `finish` a second time, which would return `Noop` and
silently cost that command its record; that is the trap `history.rs` documents,
and it is now a test rather than a warning
(`a_command_the_session_ends_is_committed_and_recorded`).

**The decision this row owned: where a drawn curve lives — `D48`,
session-scoped.** A `CurveStore` in `crate/src/command/tools/curve.rs`, owned by
the runner, holding generational `DrawnCurveId` handles (invariant 7 — the crate's
ninth id space). The consequence is stated rather than buried: **a drawn curve
is not undoable**, because the ring holds `Snapshot`s and the store is not in
one. `Line` therefore reports `Effect::Context` and the runner records nothing —
the honest report, against the alternative of pushing a snapshot identical to
the last and costing the user an undo press that appears to do nothing. The
third option nobody offered, and the one worth refusing in writing: loose
vertices and edges in `Snapshot::topology` would buy undo without touching an
unowned file, and mints entities `0.4`'s validator has no rule for and `0.3`
cannot name. Full reasoning in the decision log.

**What a tool cannot see, deliberately.** A tool asks with a `Prompt` and
receives an `Answer`; nothing in `tools/` can tell whether a point was typed,
clicked, snapped or pulled onto an Ortho axis, and nothing there imports `snap`
or `constraint`. That is `3.4`'s loop on one side of the seam and a scripted
`CommandEvent` on the other, which is what makes the whole of Phase 3's
behaviour testable with no viewport. **The trap left for `3.3`**:
`Session::finish` takes the active command, so `session.options()` is empty by
the time a command completes — including on the Enter path, where the session
finishes itself before the runner sees anything. A tool needing `Height=3.2`
must capture it when `Reply::OptionSet` arrives; the runner ignores that reply
today because no tool here has an option, and adding the `Tool` method for it is
`3.3`'s, in `3.3`'s own directory.

**Tests.** 29 in-module plus 2 doctests, 12 mutations caught and reverted —
including a record taken before the change instead of after, a record taken for
every completion rather than only a model change, a cancelled command keeping
its half-built tool, a tool outliving its run, and the coincidence band moved
from `join` to `linear`. `Line` refuses a zero-length line at the *document's*
tolerance (D8), not a default this module chose, and the refusal band is
`Tolerance::points_join` — the exact test `extrude` applies before it refuses
`CoincidentCorners`, so a curve the store accepts is not one the kernel then
rejects as degenerate.

**Evidence.** Phase 3 lists six tools sharing one contract, and the
parallelism note orders ONE first: "Parallelise only *after* one tool is
complete and the pattern is proven." `1.1`'s session is a coroutine the caller
advances; `1.2` proved the undo record is taken by the caller after it applies
its change, via `crate/src/command/history.rs#pub fn record` — a tool is that
caller.

**What done looks like.**

1. `crate/src/command/tools/` with a `Tool` contract: a tool declares its
   `CommandSpec`, consumes the session's answers (points arrive snap-resolved
   and constraint-filtered by the acquisition loop — the loop itself is
   `3.4`'s wiring; here tests drive it with scripted `CommandEvent`s), mutates
   a `Snapshot`, and completes with exactly one history record per finished
   command.
2. `Line` implemented against it, host-tested end to end: two points in,
   geometry landed, one undo record, Esc cancels cleanly at every prompt.
   Mutation-checked.
3. **The decision this row owns — record it here when taken: where a drawn
   curve lives.** `model/` has NO curve representation (measured 2026-08-08:
   no Wire/Curve type in `model/*.rs`; `Element` geometry is a `SolidId`). The
   cheap answer is a SESSION-SCOPED profile store — drawn curves are drawing
   context that `ExtrudeCrv` (`3.3`) consumes, not document objects — which
   needs no `model/` edit and matches this row's ownership. Document-resident
   curves (Rhino semantics) are the alternative; choosing them requires
   `model/` surgery this row DOES NOT OWN — if the claimer concludes they are
   necessary now, STOP and report rather than edit. If session-scoped is
   chosen, document-resident curves are the named D12 extension, reachable
   later by promoting the store's entries.

**Must not.** No `session.rs`/`history.rs`/`parser.rs`/`registry.rs` edits
(all done and owned elsewhere — extend by consumption, not modification;
`Session::finish` in particular stays untouched, per `1.2`). No second tool,
however small it looks — fan-out is a separate filing after this row proves
the shape.

**D12 room.** The contract must let a tool ask for a point, a number or a
keyword without knowing how the answer is produced — that is the seam `3.4`
wires to the real pointer and `SnapBar`, and the same seam a scripted test
drives. Name it in the contract's docs.

### 3.3 — `ExtrudeCrv` and `Box` mint typed elements (Phase 3, filed 2026-08-08, done 2026-08-08)

**Evidence.** The Phase 3 bullet this row implements is why wave 2.5 exists
(D25): "it is the first code that mints an `Element`, so it freezes
`Element`'s shape for every tool after it." Its stated precondition —
`0.6b`, `0.6c`, `0.6d` done — is now met, and D43 has since added the
vertical rule.

**What done looks like.** Two commands against `3.2`'s contract. `Box` from
the existing prompts; `ExtrudeCrv` consumes a profile per `3.2`'s curve
decision. Each mints an `Element` with: a real `SolidId` (via
`kernel::ops::extrude`, refused on defects exactly as `wasm_api` refuses them
today); a class chosen BY CONTEXT with an explicit `Class=` option to
override — decide and RECORD the context rule here (the obvious one: a closed
profile swept vertically with height dominating footprint reads `Wall`, a
footprint swept a storey or less reads `Slab`;
`crate/src/model/element.rs#pub enum ElementClass` holds the vocabulary);
`Provenance::Authored` (D25 — the parametric layer that mints `Derived` is
Phase 7); a level and a LEVEL-RELATIVE placement per D43 — decide and RECORD
where the active level comes from (a `Level=` option against the document's
levels is the minimum; a session-held active level is `3.4`-adjacent UI). One
history record per completed command.

**Must not.** No `model/` file edits — `0.6b`/`0.6c`/`0.6d` built the fields
this row reads, and if the API genuinely does not suffice, stop and report
(that finding is board work, not scope creep). No `kernel/ops` edits
(`0.4b`/`0.4g` own that behaviour). No element type system, no layers, no
regeneration — Phase 7.

**D12 room.** The `Class=` override is the seam Phase 7's type system
replaces; the context heuristic must be a named function so replacing it is
one edit.

**What `3.2` left you** (2026-08-08). The contract is
`crate/src/command/tools/mod.rs#pub trait Tool` — `spec` / `begin` / `advance` /
`commit` — and `Line` is the worked example beside it. Three things this row
will hit that are not obvious from reading the trait:

- **Options do not survive the command.** `Session::finish` takes the active
  command, so `session.options()` is empty by the time a completion is
  observable — including on the Enter-at-a-prompt path, where the session
  finishes *itself* before the runner sees the reply. `Height=`/`Class=` must
  therefore be captured when `Reply::OptionSet` arrives. The runner ignores that
  reply today because no tool has an option; adding the `Tool` method for it is
  this row's, in this row's own directory, and is additive.
- **Report `Effect::Model`.** A tool that mints an `Element` writes the
  `Snapshot`, and the runner takes exactly one undo record for that and none for
  anything else (**D48**). A `Box` that reported `Context` would build geometry
  the user cannot undo.
- **The profile comes from the drawn curves** — `Workspace::curves`, a
  session store, when this row shipped; `3.5` moved them into the document and
  the reader is now `crate/src/model/document.rs#pub fn curves`. Either way a
  polyline is a point list: `Profile::polygon(curve.points(), &[])` closes the
  ring itself, so an open two-point `Line` correctly fails
  `ExtrudeError::RingTooShort` rather than silently extruding a sliver.

**One addition this row should make, because it owns the directory and `3.4`
does not** (filed by `3.2`, 2026-08-08). `ToolRunner::handle` takes a
`CommandEvent`, so the only way to answer a prompt today is a typed line. `3.4`'s
acquisition loop produces an already-snapped, already-constrained **point**, and
its only route in is `format!` plus a re-parse — exact for f64 in Rust, and
still absurd. The missing entry point is `answer(&Answer, &mut ToolContext)`,
sharing the existing advance/commit path and calling
`Session::set_last_point` on the way through, which is what keeps `r5,0` and
Ortho's reference correct after a click; `session.rs` documents that setter as
existing for exactly "a click, a snap, a gumball drag". `3.2` did not build it
because it would have shipped with no caller, which is the defect this repo
keeps filing (`IDEA-141`, `1.4`, `0.8b`). Build it here, with `3.4` as the
caller, or hand it to whoever claims `3.4` by widening that row's `files`.

**What landed** (2026-08-08). `crate/src/command/tools/mint.rs` is the shared
minting path — every rule below is one named function in it, so replacing a
guess is one edit — with `crate/src/command/tools/boxes.rs#pub struct BoxTool` and
`crate/src/command/tools/extrude_crv.rs#pub struct ExtrudeCrv` as its two callers. Both report
`Effect::Model`, so the runner's one-record rule applies unchanged. The three
decisions the row was told to take:

- **D49 — placement.** Recorded in the decision log. The pairing question the
  row did not state, and the one that decided it: a tool authors its solid in
  **model** coordinates (which is what `wasm_api.rs` has always done and what
  the renderer assumes), so D43's `level ∘ placement` chain must compose to the
  identity, and the placement is the level's translation *inverted*. Authoring
  level-relative with an identity placement composes to the same truth but draws
  every element on a 3 m storey 3 m low until Phase 7 applies the chain, which
  is a visible regression this row would have shipped.
- **D50 — class by context.** Recorded in the decision log.
  `crate/src/command/tools/mint.rs#pub fn classify` measures the footprint's plan **thickness** and
  **length** from its area and perimeter — `2A/P` and `P/2 - 2A/P`, exact for a
  rectangle and invariant under rotation, which a bounding box is not: a 5 m
  wall drawn at 45° has a nearly square box and would class as a block.
- **The level** comes from the drawing — the highest level at or below the
  solid's lowest point — with `Level=` naming one and a bare `Level=` detaching.
  Every `Document` the crate creates has **no levels**, so today's answer is
  `None` and every placement is the identity: the rule is observationally inert
  until levels exist, which is what makes it safe to freeze now.

Two things this row added that were not in its own brief, both because it owns
the directory and the row that needs them does not:

- **`Tool::set_option`**, the capture hook `3.2` left as a note above. Defaulted
  to doing nothing, so `Line` is untouched; the runner's `Reply::OptionSet` arm
  now forwards instead of ignoring.
- **`ToolRunner::answer`**, the entry point in the paragraph above. It shipped
  with **no caller** — the one deliberate exception to this repo's own rule
  against an uncalled seam, taken because the row that needs it does not own
  this directory and could not add it. It is covered by five tests, including
  the one that would fail if `Session::set_last_point` were dropped: a typed
  `r5,0,0` after a pick. `3.4` closed the `FeatureSeq` half the same afternoon
  and filed `3.7` for this one.

**`FeatureSeq` is the one seam left open, and it is `3.4`'s to close.**
`Workspace`/`ToolContext` carry `features: &mut FeatureSeq`, borrowed rather
than owned, because a `FeatureId` must be unique per `Topology` and must **not**
roll back with undo — a reissued id gives two derivations the same
`PersistentName`s. `wasm_api.rs` already keeps exactly such a counter
(`next_feature`) for its own `addExtrusion` path, and that is the one to hand
over via `FeatureSeq::resuming_at`; a runner with its own would collide with it.
**Closed by `3.4` the same afternoon**: `App` holds one `FeatureSeq`, and
`add_solid` issues from it, so `addExtrusion` and the tools share an issuer.

### 3.6 — Phase 3's last three tools (filed by `3.3`, 2026-08-08, done 2026-08-08)

**What shipped** (2026-08-08). `Polyline`, `Rectangle` and `Circle` in
`crate/src/command/tools/`, all three registered through the one
`ToolRunner::register` call and all three writing a `DrawnCurve` for
`Effect::Context`, so the undo rule is untouched. Phase 3's six tools are
complete. Four decisions worth reading before the next row touches this
directory:

- **A closed curve is a flag, never a repeated corner.** `DrawnCurve` gained
  `crate/src/model/curve.rs#pub fn closed_polyline` and `is_closed` (in
  `command/tools/curve.rs` until `3.5` moved the type to `model/`), the
  extension that type named when `3.2` built it open-only. A ring stores each
  corner once and `segment_count` counts the closing side; storing the first
  corner twice instead would reach `extrude` as `CoincidentCorners`, and the
  open *reading* of a four-corner rectangle draws three of its sides — which is
  exactly what `3.7` (drawing curves) and `3.5` (promoting them to document
  objects) must not have to guess. Two refusals came with it,
  `CurveError::RingTooShort` (two corners closed is one segment drawn twice) and
  `CurveError::RingEndsWhereItStarts` (the closing segment is implied, so
  repeating the corner asks for one of zero length); the second is refused
  rather than dropped, per D12, because accepting it later is
  backwards-compatible and withdrawing acceptance is not.
- **`ThreePoint`, not Rhino's `3Point`.** A bare word may not begin with a digit
  (`crate/src/command/parser.rs#pub fn is_command_word`), so `3Point` would be a
  keyword the chip row shows and nobody can type. Same D12 direction: accepting
  `3Point` too, the day the parser reads it back, is additive.
- **`Circle`'s chord count is D47's bound, evaluated now rather than deferred.**
  `n = ceil(span * sqrt(max|r''| / (8 * b)))` with a circle's own `span = 2 * PI`
  and `|r''| = radius`, at `ChordBudget::DEFAULT` — so a drawn circle is chorded
  exactly as `tess.rs` would chord the arc it stands in for, and the polygon is
  true to a millimetre. A circle past `ChordBudget::MAX_SEGMENTS` (radius ~54 km,
  five times the model bound) is **refused** — `ToolError::RadiusTooLarge` —
  rather than drawn coarser than promised, which is D47's own rule and also the
  guard that stops a typed `1e9` radius allocating a hundred megabytes of
  corners. `3.6` had to restate the formula, `tess.rs`'s `segment_count` being
  private and wanting a `Curve`; that seam was the one this row left, and
  `TOOL-45` closed it on 2026-08-08 — the tool now calls
  `crate/src/kernel/tess.rs#pub fn segments_for` and no arithmetic remains here.
- **`Rectangle` and `Box` share one ring builder.**
  `crate/src/command/tools/rectangle.rs#pub(super) fn axis_aligned` is where "go
  round, not across" is written down, and `BoxTool::footprint` now calls it — a
  box's base *is* an axis-aligned rectangle, and one copy is what stops one tool
  getting the winding right while another gets it wrong (`0.2b`'s rule).
  `ThreePoint` reads its third pick through
  `crate/src/kernel/geom/intersect.rs#pub fn side_distance` for the same reason.

The `Endless` fixture in `runner.rs` was not deleted outright but narrowed to
`EndlessMint`, and the reason is worth knowing: `Polyline` is the real
Enter-ended tool now, but it writes drawing *context*, and every model-writing
tool asks to commit — so no real tool reaches "the session ended it **and** a
record is owed", which is the runner behaviour that assertion guards. The
fixture's doc comment says exactly that.

**Evidence.** The Phase 3 checklist lists six tools; `3.2` built `Line` and
`3.3` built `Box` and `ExtrudeCrv`, both saying in writing that the rest are "the
fan-out row after it". That row did not exist on the board. `Polyline`,
`Rectangle` and `Circle` are named in the checklist with their Rhino options and
have no home.

**What done looks like.** Three tools in `crate/src/command/tools/`, each
implementing `crate/src/command/tools/mod.rs#pub trait Tool` and registered by
the same `ToolRunner::register` call the others use:

- **`Polyline`** with `Close` and `Undo` keywords. It is the tool that exercises
  the two paths the contract has never had a real user for: a prompt with
  *keywords* beside its point, and a tool that never asks to commit, so only
  Enter ends it — the `Endless` fixture in `runner.rs`'s tests stands in for it
  today, and should be deleted when the real thing lands.
- **`Rectangle`** (2pt / 3pt / Center) and **`Circle`** (Center-Radius /
  Diameter / 3pt). Both need option *keywords at a prompt*, which
  `Prompt::keyword`/`default_to` already carry, and neither needs a new
  `Session` behaviour.

Each writes a `DrawnCurve` and reports `Effect::Context`, exactly as `Line`
does, so nothing about the undo rule changes.

**Must not.** No `session.rs`, `parser.rs`, `registry.rs` or `history.rs` edits —
this directory extends them by consumption, and if a tool genuinely needs a new
`Expect` or a new `Reply`, stop and report rather than widen them. No element
minting: `Rectangle` draws a curve, and turning one into a `Wall` is
`ExtrudeCrv`'s job through `mint.rs`, which is already written. No arcs in the
kernel: `Circle` stores a chorded polyline because `extrude` refuses a curved
profile edge (D17, and `curve.rs`'s module docs give the whole argument) — do
not add a `Surface` variant to make it exact.

**Ordering.** `3.5` now depends on this row rather than on `3.3`: `3.5` promotes
drawn curves to document objects and owns this directory while it does, so
writing three more tools against the *session* store first and letting one row
move all five is cheaper than blocking three drawing tools behind persistence
(`3.5` depends on `F1`). That is the same "rewrite the surface once, against its
final form" argument D29 used, applied in the direction that does not stall
user-visible work.

**D12 room.** `Circle`'s chord count is `ChordBudget`'s (D47) the moment a
`Surface::Cylinder` exists; storing points now forecloses nothing, because
`DrawnCurve` is constructed only through its own constructors and gaining a
segment representation beside `points` is additive.

### 3.7 — close the tool path at the boundary (filed by `3.4`, 2026-08-08, done 2026-08-08)

**What shipped** (2026-08-08). A left click answers a point prompt through
`crate/src/wasm_api.rs#pub fn pointer_click`, which resolves the pointer exactly
as the preview does and hands the result to
`crate/src/command/tools/runner.rs#pub fn answer` — so no tool can tell a click
from a typed coordinate, the one-undo-record rule and every refusal apply
unchanged, and `r5,0` after a click is relative to the click. A right click is
Enter (**D52**). And every solid an `Element` references is drawn:
`crate/src/wasm_api.rs#fn adopt_document_solids` runs after any commit reporting
`Effect::Model`, so `3.3`'s `Box` reaches the GPU.

**A third half the brief did not name, and the row is meaningless without it:
nothing registered `3.3`'s tools.** `command_registry` held `Line` and
`ZoomExtents` only, so `Box` and `ExtrudeCrv` — complete, tested and merged since
`3.3` — were untypeable, and "a solid a tool mints gets drawn" had no tool that
could mint one. Same ownership fact as `3.4`'s unlanded pick, one level up:
`3.3` owned `command/tools` and this file is not in it. Both are registered now.
**The seam is open again for `3.6`**, whose three tools land in the same
directory and whose line here is `TOOL-33`.

**Decisions this row took.**

- **A right click is Enter, and only when the pointer did not travel** (**D52**,
  in the decision log). Rhino's convention, both halves of it: right *drag*
  still orbits.
- **A click and a drag are told apart by a slop radius**, four CSS pixels, in
  `src/lib/components/Viewport.svelte#CLICK_SLOP_PX`. An exact test fails on a
  mouse that moves under its own click and on every trackpad. The press
  therefore decides nothing and `clearPointer` moved off it onto the first move
  *past* the slop — on the press it blinked the rubber band off under every
  click, including the ones that then placed a point on it. The brief's "the
  drag path must keep clearing the preview" holds: a drag still clears, one
  event later.
- **Adoption is a scan, as the brief preferred**, and idempotent — it recomputes
  the drawn set from the document rather than applying a difference. That is
  what makes undo work here with no second call site: `History::undo` assigns a
  whole `Snapshot`, and the scan re-derives from whatever it left.
- **`DocumentSolid` gained `held: Held`**, and this is a correctness marker, not
  bookkeeping. `addBox`/`addExtrusion`/`addPrism` mint **no** `Element`, so
  "drop what the document no longer references" would have deleted the entire
  starter scene the first time a tool committed. The flag is what lets the scan
  tell *nothing references this any more* from *nothing ever did*.
- **`clearObjects` now clears the `Document` too**, which this file's own note
  deferred to "the row that mints elements". Once elements reach the screen the
  old behaviour is not conservative but wrong: the scan draws what the document
  references, so a clear that left the elements standing would put every shape
  back at the next completed command. A button the next command silently
  reverses is worse than either honest answer.
- **A click outside `AwaitingPoint` does nothing.** `AwaitingNumber` would need
  a rule for turning a screen position into a distance and an idle click is
  `2.3`'s selection; accepting either later is additive, so neither is guessed
  at now (D12).

**Three things the next row here must know.**

- **An adopted solid is drawn at `SOLID_PLACEMENT`, the identity, and that is
  correct only because of D49.** A tool authors its solid in *model*
  coordinates, so there is nothing to place; the day Phase 7 applies
  `world = level ∘ placement`, this scan is one of the readers that has to
  start composing the chain, and `SOLID_PLACEMENT`'s own doc names the other.
- **Every class is drawn, `Opening` and `Space` included.** No tool mints either
  today — `Box` and `ExtrudeCrv` produce `Wall`, `Slab` and `Column` by D50 — so
  a filter here would be code no test could falsify. The row that first mints a
  void owns deciding whether a void is drawn, and how.
- **Undo interacts with the seed scene and nobody has hit it yet**, because undo
  is still unreachable from the UI (`IDEA-144`). `History::new` takes its first
  snapshot in `create`, *before* `seed()` runs, so unwinding all the way to it
  restores a `Topology` with no seed solids in it while `App::solids` still
  holds them as `Held::ByCaller`. They degrade to "cannot tessellate, dropped,
  logged" rather than to anything unsafe — but the row that wires Ctrl+Z should
  seed the ring after the scene, not before.

**What this row did NOT do, deliberately, and where each is now written down.**
A drawn curve is still invisible: `Line` and `ExtrudeCrv` commit
`Effect::Context`, nothing renders a `DrawnCurve`, and `3.5` says in terms that
drawing curves is separate and unfiled — so the note went into `3.5`'s section
rather than becoming a row, because that row changes what a curve *is* and a
renderer written against `CurveStore` first would be written twice. The chrome's
object list is still seeded-objects-only, so a `Box` drawn by command is on
screen and not in the panel and the Clear button stays disabled beside a
viewport with a wall in it — that went into `F2`, whose brief already carries
`listObjects` re-sync and which owns both files. Neither is a new row on
`wasm_api.rs`: two are queued for it already.

**Evidence, measured this session.** Two halves of the tool path stop one call
short of the user, and both are in `wasm_api.rs`:

1. **A click does not pick.** `3.4` resolves the pointer to a world point —
   snapped, or on the CPlane with Ortho/Planar applied — and draws it as a
   rubber band, but `Aurora::pointer_move` only *stores* it. Every Phase 3 tool
   is therefore keyboard-only: the user watches the preview follow the cursor
   and has to type the coordinates anyway. `3.4` could not close this because
   the entry point lived in `crate/src/command/tools`, which `3.3` held under a
   live claim for that whole session.
2. **A solid a tool mints is never drawn.** `App::sync_scene` walks
   `crate/src/wasm_api.rs#struct DocumentSolid` — the `App::solids` list — and a tool
   writes `state.topology` through `Workspace`. Nothing joins the two, so
   `3.3`'s `Box` builds a correct, validated B-rep that never reaches the GPU.

**What done looks like.** A click at a prompt answers it, through
`crate/src/command/tools/runner.rs#pub fn answer` — **which now exists**, so
this is wiring and not design. `3.3` built it after `3.4` had shipped, and it
already calls `Session::set_last_point` and shares the advance/commit path, so
the undo rule and every refusal apply unchanged; do not reimplement either.
And: after any commit reporting `Effect::Model`, every solid an `Element` in the
`Snapshot` references is drawn — adopted into `App::solids` if it is not already
there, and dropped when it stops being referenced.

**Two things to decide and record here**, because both are one-way:

- **What ends a command by mouse.** Enter ends one today. Rhino uses a right
  click; `Viewport.svelte` currently `preventDefault`s `contextmenu` and nothing
  reads button 2. Accepting a gesture is backwards-compatible, withdrawing one
  is not (D12) — so decide deliberately rather than by whichever is easier.
- **Whether adoption is a scan or a signal.** A scan of the document after every
  `Effect::Model` is O(elements) per command and needs no new API; a signal
  needs `Workspace` to report what it created, which is `3.3`'s file. Prefer the
  scan unless it measures badly — it keeps the seam inside the row.

**Must not.** Do not reopen `crate/src/command/tools` — `answer` is there and is
sufficient; if it genuinely is not, that is a finding about `3.3`, not a licence.
Do not give `App` a second `Topology` or a second undo caller: `History::record`
has exactly one call site since `3.4` and that is the property to preserve. The
drag path in `Viewport.svelte` is a camera gesture and must keep clearing the
preview, or the band swings with the orbit.

**D12 room.** The same `answer` path is what a gumball drag and a `2.3` selection
click will use; nothing here may assume the answer came from a *pointer*, only
that it did not come from the command line.

### TOOL-33 — register `3.6`'s three tools at the boundary (filed by `3.7`, 2026-08-08) — done 2026-08-08

**Evidence, measured by `3.7`.** `command_registry` in
`crate/src/wasm_api.rs#fn command_registry` is the only place a tool becomes a
name the user can type, and it is not in `crate/src/command/tools`. So `3.3`
shipped `Box` and `ExtrudeCrv` complete, tested and merged, and **neither was
typeable**: `3.7` found the registry still holding `Line` and `ZoomExtents`
only, a day later, and registering them was work its own brief had not
anticipated needing. `3.6` builds `Polyline`, `Rectangle` and `Circle` into the
same directory and hits the same wall.

**What done looks like.** Each of the three is registered through
`crate/src/command/tools/runner.rs#pub fn register`, beside the three already
there, and typing its name at the command line starts it. That is the whole
row — it is three lines and a doc-comment update, and it is filed as a row only
because no other row may edit this file.

**Must not.** Do not register a name whose tool is not merged: a spec in the
registry with nothing behind it is a command that starts, asks nothing and never
ends, which is the failure `register` takes both halves in one call to prevent.
If `3.6` shipped only two of the three, register two. Do not touch anything else
in `wasm_api.rs`; `1.5` is queued behind this row for the same file.

**D12 room.** None needed — a registered name is an accepted input, and
accepting one is the backwards-compatible direction.

**Shipped as written.** All three of `3.6`'s tools were merged, so all three are
registered, and the list is now grouped curve-tools-then-element-tools rather
than by ship date — `Line`, `Polyline`, `Rectangle`, `Circle`, `BoxTool`,
`ExtrudeCrv`. That reorder is safe and stays safe: a `CommandId` is issued on
insertion, is opaque, lives only for the run, and nothing dispatches on one —
`crate/src/wasm_api.rs#fn perform` matches the canonical *name*. Abbreviation
was checked against the whole set: `l`, `p`, `r`, `c`, `b`, `e` and `z`/`ze` each
resolve to exactly one command, so no existing input became ambiguous.

**The one thing the next agent on this file must know: none of the above is
covered by a host test, and cannot be.** `wasm_api.rs` is `wasm32`-gated, so
`cargo test` never links it and D40 forbids a `#[cfg(test)]` module inside it —
`cargo check --target wasm32-unknown-unknown` is the whole gate a change here
passes. What *is* tested is the same six-tool registration performed against a
real `Registry` from a pure module: `crate/src/command/tools/runner.rs#fn new`
registers this exact name set and `expect`s every insert, so a name this function
could not insert would be red there. That is evidence about the names, not about
this call site, and the distinction is the reason `3.3`'s two tools sat
unreachable for a day with a green board.

### 1.5 — undo/redo reaches the user (promotes `IDEA-144`, filed by `3.7`, 2026-08-08) — done 2026-08-08

**Evidence.** `1.2` built the ring, `1.2a` put the `Topology` in it so an undone
mint leaks nothing, and `3.4` made `ToolRunner` its only caller — so a record is
taken for every completed command and **has been since 2026-08-07**. Nothing
spends one: `crate/src/wasm_api.rs` exports no undo and no redo, and
`History::undo` has no call site outside `command/`'s own tests. `IDEA-144`
filed this while it was still theoretical, on the grounds that it would bite
"the moment `3.3`'s `Box` mints geometry and `3.7` draws it". Both have now
happened: a user draws a wall, presses Ctrl+Z, and nothing at all occurs.

**What done looks like.** `undo`/`redo` cross the boundary, assign over
`App::state`, and then put the scene back in step — which is one call, not new
logic: `crate/src/wasm_api.rs#fn adopt_document_solids` is idempotent and
recomputes the drawn set from whatever the restored `Snapshot` holds, which is
exactly what an undo leaves behind. A key binding reaches them (Ctrl+Z /
Ctrl+Shift+Z or Ctrl+Y), and `HistoryError` reaches the user as a message rather
than as silence, since "nothing to undo" and "the ring dropped it" mean
different things to someone who has just lost work.

**Must not.** Do not take a record here — `History::record` has exactly one
caller in the crate and that property is `3.4`'s, restated by D48. Do not give
`App` a second `Snapshot`. Do not make `clearObjects` undoable as part of this:
it is not a command, `3.7` says why in `Aurora::clear_objects`, and turning it
into one is `2.3`'s `Delete`.

**The trap, and it is in this row's own files.** `History::new` takes its first
snapshot inside `create`, *before* `seed()` runs, so unwinding to the bottom of
the ring restores a `Topology` with no seed solids while `App::solids` still
holds them as `Held::ByCaller`. They degrade to "cannot tessellate, dropped,
logged" — safe, but wrong-looking. Seed the ring **after** the starter scene.

**D12 room.** The undo stack as a *list* the UI can show — Rhino names each
record with the command that took it — is the extension. `History` stores no
name today, so do not export an index or a count that a later named-list API
would have to contradict.

**What landed (done 2026-08-08 by `airglow.20260808-164833-84c`).** Two exports,
`Aurora::undo` and `Aurora::redo`, both returning a `PromptState` — a pull like
every other export (D1), and the field a refusal lands in is `error`, which
`CommandLine.svelte` has rendered since `1.3`. A success says nothing: the model
visibly changes, and the only other channel is `message`, which the widget
renders as the prompt *label*, so writing "Undo" into it would replace `Command`
until the next input. `AppShell.svelte` binds the chords at the window, not at a
component that can lose focus.

Three things the brief did not name, each of which is a decision:

- **A restore drops both mesh caches, and this is correctness, not hygiene.** A
  `SolidId` is an arena slot plus a generation, and a restored `Snapshot`
  restores the free list and the generation counters with it — so a solid minted
  after an undo takes the `SolidId` the undone one had. `TessCache` is keyed by
  `SolidId` and scoped to one topology (`0.5b` says so on the type), so keeping
  it serves the undone solid's mesh for the new one: draw a box, undo, draw a
  cylinder, get a box, with nothing logged anywhere. The GPU meshes go too and
  must go in the same place, because `sync_scene` rebuilds only solids *missing
  a drawable object* and a survivor keeps its old vertex buffer. `Scene::
  clear_meshes` keeps the objects, so every `ObjectId` already handed to
  JavaScript outlives the restore.
- **The `add_*` and `clearObjects` paths rebase the ring** (`App::
  rebase_history`). This is the brief's trap, generalised: it is not that
  `History::new` runs before `seed()`, it is that *every* caller-driven write
  changes `state.topology` without taking a record, so the ring's floor comes to
  predate `Held::ByCaller` solids `App::solids` still holds. Seeding the ring
  after the starter scene would fix the three seed shapes and leave a later
  `addBox` broken in the same way. Rebasing discards what the ring held, which
  is the only move the `History` API allows — there is no way to rewrite a
  ring's floor in place — so it is logged when anything was actually discarded.
  Nothing in the chrome calls `add_*` outside `seed()` today, so the discard is
  currently unreachable in practice.
- **Undo is refused while a command is running**, naming the command. A
  mid-flight tool holds no borrow into the snapshot — `commit` is the only method
  handed a `Workspace` — so this is not a soundness fix; it is D12. `3.6`'s
  `Polyline` already spells `Undo` as a prompt keyword meaning "drop the last
  point", and one chord meaning that during `Polyline` and "drop the last
  command" everywhere else is a chord whose effect nobody can predict. Accepting
  Ctrl+Z mid-command later is additive; withdrawing it would not be.

**And `clearObjects` is now unundoable *past*, which the brief's "must not" does
not forbid — it requires it.** The note on that method used to accept that "an
undo returns to a state this button discarded", a statement that cost nothing
while nothing could undo. The moment Ctrl+Z worked it became half a
resurrection: the document's elements come back and are re-adopted, while the
`Held::ByCaller` solids the clear dropped from `App::solids` do not. So the clear
rebases too. That is the opposite of making it undoable, which is what `2.3`'s
`Delete` is for.

**No test covers any of this, and that is not a choice.** `wasm_api.rs` is
wasm32-gated, D40 forbids a `#[cfg(test)]` module inside one, and this row owns
no pure module to put logic in. `pnpm test:core` is unchanged at 1024 passing.
Filed as `1.5a`: the refusal predicate and the "what a restore invalidates" rule
are the host-testable halves, and both want a pure module that this row could
not create.

### 3.8 — draw the document's curves (filed by `3.5`, 2026-08-08) — done 2026-08-08

**Evidence.** `3.7` made a click place a point, so a user can draw a `Line`,
`Polyline`, `Rectangle` or `Circle` end to end with the mouse and be shown
**nothing**: the rubber band is the preview and it vanishes at commit, because
nothing renders a curve. `3.5`'s brief named this and deliberately left it —
"a renderer written against `CurveStore` first would be written twice" — and
`3.5` has now removed that objection by making a curve a document object. What
is left is the gap itself, and it is now worse in one specific way: before
`3.5` the invisible curve also died with the session, so there was little to
see; now it is saved, undoable state the user cannot see.

**What done looks like.** `crate/src/model/document.rs#pub fn curves` is a
third producer in `App::rebuild_overlay`, which clears once and calls one
function per producer — its own doc says a third is added by adding a call, so
this is the seam, already open. Every curve is drawn as its segments, and a
**closed** curve draws the closing side: `crate/src/model/curve.rs#pub const fn
is_closed` is a flag, not a repeated corner, so a producer that ignores it
draws three sides of every rectangle. Undo removes a curve from the overlay,
because the overlay is rebuilt from the document and the document is what undo
restores.

**The enum is deliberate — match it, do not flatten it.** `DrawnCurve` has one
variant today and holds room for `Curve::Arc` (D17). Write
`let DrawnCurve::Polyline(polyline) = curve;` and let the day an arc is minted
be a compile error here: an arc drawn as its defining polygon is exactly the
silent wrongness the enum exists to prevent.

**What it must not do.** No selection, no highlight, no hit-testing — picking a
curve is a later row and needs `3.0`'s snap candidates extended to curves. No
change to `model/` or `command/tools`: this row reads the document and draws.
And it owns `wasm_api.rs`, which is contended — `TOOL-33`, `1.5` and `F2` are
ahead of it in that queue, which is why the deps run through `F2`.

**What shipped (2026-08-08).** `crate/src/wasm_api.rs#fn draw_curves`, the third
producer, called between the wireframe and the preview. It walks
`Document::curves` every frame, `windows(2)` over the corners, plus the
wrap-around pair when `Polyline::is_closed` — so a rectangle draws four sides and
a circle closes. Corners are model coordinates, so each goes through
`RenderOrigin::to_render` here; a mesh does not, because `kernel::tess` already
subtracted the offset. `OverlayDepth::Tested` in a new opaque `CURVE_COLOR`: a
curve is model geometry, not UI, so a wall in front of it hides it, and it is
opaque where the translucent wireframe is an annotation *over* a surface. Undo,
`clearObjects`, `newDocument` and a load all work with no code: each replaces the
`Snapshot`, and the producer re-reads it.

**Order inside `rebuild_overlay` is now blend order, and that is recorded because
it is invisible in the code.** The wireframe and the curves share the
depth-tested bucket, `WIREFRAME_COLOR` is `0.85` alpha and `CURVE_COLOR` is
opaque, so curves go second and paint over an outline crossing them rather than
being tinted by it. The preview stays last and is `OnTop` regardless.

**The one thing this row could not do is test itself, and D40 is why.** The
closing-side rule is the whole of the logic, and it lives in a wasm32-gated file
where no `#[cfg(test)]` module is ever compiled. It was verified by running the
producer body verbatim against the pure `OverlayLines`, `Document` and
`DrawnCurve` in a scratch crate outside the repo — 3 open + 4 closed + 1 line =
8 segments, 16 vertices, all depth-tested, the ring's closing pair present
exactly once, and the origin subtracted exactly once at a far render origin. That
is a measurement, not a regression test: nothing in `pnpm test:core` would catch
a future edit that dropped the `is_closed` arm. The answer is a pure
`Polyline::segments()` in `model/curve.rs`, host-tested, leaving this producer a
`for` loop over it — filed on the **idea** queue rather than as a task row, and
for the same reason IDEA-162 was: the call-site swap needs `wasm_api.rs`, and
ordering a new row against everything already queued on that file is the
scheduling call IDEA-159 parks with the user. The brief also forbids changing
`model/` from here.

### 1.5a — host-test the id reuse that forces undo to drop its caches (filed by `1.5`, 2026-08-08) — done 2026-08-08

**Evidence.** `1.5` had to establish, from reading alone, that a restore
invalidates every mesh keyed by `SolidId`: a `Snapshot` carries the `Topology`,
a `Topology` clone carries its arenas' free lists and generation counters, so
the first solid minted after an undo takes the `SolidId` the undone one held.
`crate/src/kernel/tess.rs#pub struct TessCache` is a `BTreeMap<SolidId,
MeshData>` and says on the type that one cache belongs to one topology — so
holding it across a restore serves the undone solid's mesh for the new one, with
no error on any path. That reasoning is now load-bearing in
`crate/src/wasm_api.rs#fn resync` and **nothing tests it**: the file is
wasm32-gated, D40 forbids a `#[cfg(test)]` module inside one, and `1.5` owned no
pure module to move logic into. A future edit that "optimises away" the cache
drop passes every gate the repo has.

**What done looks like.** A host test, in a new `crate/tests/undo.rs`, that
demonstrates the hazard rather than the workaround, in the style the repo uses
for invariants:

1. Build a `Snapshot`, extrude a solid into `snapshot.topology`, record it in a
   `History`.
2. Undo. Extrude a *differently shaped* solid into the restored topology.
3. Assert the two `SolidId`s are **equal** — that is the reuse, and it is the
   whole premise.
4. Feed both through one `TessCache` across the restore and assert the second
   lookup returns the first's mesh — the wrong answer, pinned — then assert that
   a cache cleared at the restore returns the right one.

Step 3 is the durable half: if a future arena stops reusing generations the test
fails loudly and `resync` can be relaxed on evidence instead of by guess.

**What it must not do.** It owns `crate/tests/undo.rs` and nothing else — not
`wasm_api.rs`, which `2.3a` and `F2` are already queued on, and not `tess.rs`.
Do not add a `Topology` revision stamp or an id-generation counter to fix the
hazard: `1.5` chose to drop the caches precisely because that is the change
`0.5b` and D26 keep deferring, and it needs its own row and its own evidence.
Do not test `Aurora::undo` — it cannot be reached from the host, which is the
reason this row exists.

**A second id space reuses too, and `2.3a` now leans on it** (added by `arcus`,
2026-08-08). A `Snapshot` carries the `Document` as well as the `Topology`, so
the restore reissues **`ElementId`s** on exactly the same terms: undo an element,
mint another, and the new one takes the undone one's slot *and* generation.
`2.3a` made that load-bearing — `crate/src/wasm_api.rs#fn adopt_document_solids`
stores the `ElementId` that describes each drawn solid and re-seats it on every
scan, because a handle kept across a restore either resolves to nothing (the
mirror freezes on its last value) or resolves to a *different* element (the solid
is drawn with someone else's colour). Add it as a fifth step, in the same style
as step 3 and for the same reason — it is one `add_element` and one equality
assertion on the restored `Document`, it needs nothing from `wasm_api.rs`, and it
is what makes the re-seat rule falsifiable rather than folklore. The row's file
list does not change.

**D12 room.** None claimed. The named extension the row leaves alone is the
revision stamp above, which `App::rebuild_overlay` and `adopt_document_solids`
both already name as the answer if either ever measures badly.

### 3.5 — drawn curves become document objects (filed by `3.2`, 2026-08-08) — done 2026-08-08

**Evidence.** `D48` put drawn curves in a session-scoped `CurveStore` and stated
the cost in the same breath: the undo ring holds `Snapshot`s, the store is not in
one, so **a drawn `Line` cannot be undone and does not survive the session**.
That is defensible only while a drawn curve is invisible and unselectable, which
it is today — nothing renders one. `3.4` changes that: the moment a rubber band
and a tool palette reach the app, a user draws a line, presses Ctrl+Z and
nothing happens. This is the D12 extension `D48` named, filed rather than left
as a comment because its trigger is a row already on the board.

**What done looks like.** A curve representation in `model/` — the shape
question this row owns: an `Element` whose geometry is a curve rather than a
`SolidId`, or a second arena on `Document` beside the elements. Decide and record
it here. Then: `Line` writes there and returns `Effect::Model`, so the existing
runner takes the record with **no change to the runner** — that is the property
`3.2` built for, and if it does not hold, the runner is what is wrong, not this
row's design. `CurveStore` retires or becomes a cache; `ExtrudeCrv` reads
document curves. One undo record per completed command, and an undone `Line`
leaves no orphan behind.

**Must not.** Do not widen `Snapshot` to carry a third field as a shortcut —
`history.rs` is `1.2`'s and the pair is a type precisely so that document and
topology cannot drift; a curve that belongs to the model belongs *in* the model.
No renderer work: drawing curves is separate and unfiled.

**D12 room.** Exact arcs. Entries are point lists today because `extrude`
refuses a curved profile edge and a swept arc needs a cylindrical `Surface`,
which D17 records as unbuilt; a document curve should not foreclose one, so give
it a representation that can carry `Curve::Arc` even if nothing mints one yet.

**Added by `3.7`, 2026-08-08 — "drawing curves is separate and unfiled" is still
true, and now it is also visible.** `3.7` made a click place points, so a user
can draw a `Line` end to end with the mouse and be shown **nothing**: the rubber
band is the preview and it vanishes at commit, because nothing renders a
`DrawnCurve`. The producer seam is ready and cheap — `App::rebuild_overlay` in
`crate/src/wasm_api.rs` clears once and calls one function per producer, and its
own doc says a third is added by adding a call. It is deliberately **not** filed
as a row, because this row changes what a curve *is*: once curves are document
objects, the thing to draw is the document's curves, and a renderer written
against `CurveStore` first would be written twice. Whoever claims this should
either extend it to cover the drawing (say so here) or file the render row
depending on it — and either way that row owns `wasm_api.rs`, which is a
contended file with a queue: see `TOOL-33` and `1.5`.

**Added by `3.6`, 2026-08-08 — a curve is now open OR closed, and the document
representation must carry that.** `3.6` gave `DrawnCurve` a `closed` flag
(`crate/src/model/curve.rs#pub fn closed_polyline`, in `command/tools/` when
`3.6` wrote this): `Rectangle` and
`Circle` produce rings, `Polyline`'s `Close` produces one, and the corners of a
ring are stored **once** — the closing segment is the flag, not a repeated
point. Two consequences for this row, both cheap if known in advance and
expensive if not:

- **The model curve type needs the same distinction.** Dropping it on the way
  into the document turns every rectangle back into three sides plus a gap, and
  `segment_count` would start lying. It also composes with the D12 note above: a
  representation that can carry `Curve::Arc` should carry closedness too, since
  a closed arc is the circle this row will eventually want.
- **`ExtrudeCrv` does not care, and must keep not caring.**
  `Profile::polygon` closes every ring it is given, so an open and a closed curve
  extrude identically today. That is why `3.6` did not need to touch it — but it
  means nothing will fail loudly if the flag is dropped here, so the check is
  yours to make rather than the test suite's.

**What shipped, and the shape question this row owed an answer to**
(2026-08-08). A drawn curve is **a second arena on `Document`**, not an
`Element` with curve geometry — `crate/src/model/curve.rs#pub enum DrawnCurve`,
held by `crate/src/model/document.rs#pub fn add_curve` and read by
`Document::curves`, with `DrawnCurveId` beside `ElementId`/`LevelId`. The
reason is meaning, not cost: an `Element` is a class, a level, a provenance, a
placement, property sets and a place in the relation store, and a construction
line answers to none of them (IFC calls free-standing geometry an
`IfcGeometricCurveSet`, not an `IfcElement`). Made an element, a curve would
enter `element_count`, `elements_on_level` and every cardinality walk, each of
which would then need "unless it is a curve" — the shape of a type asked to be
two things. `ExtrudeCrv` is the bridge instead: a curve is authored input, and
running it through the kernel is what mints the building element. The file list
this row was given had already decided it — `element.rs` is not in it.

Four consequences the next agent should have:

- **`CurveStore` is retired, not cached**, and `ToolRunner` now owns *no* state
  a tool writes: `Workspace` lost its `curves` field, so there is one place to
  write and one undo rule rather than one of each per store. `Line`,
  `Polyline`, `Rectangle` and `Circle` report `Effect::Model`; **the runner did
  not change**, which is the property `3.2` built for and D48 predicted.
  `Effect::Context` now has no producer and stays for D38's CPlane command,
  which is the category it always described.
- **`DrawnCurve` is an enum with one variant**, `Polyline(Polyline)` — the
  shape `Surface` has, holding the `Curve::Arc` room D17 gates. The enum is the
  point: a reader must name the variant, so an arc lands as a *compile error*
  in `ExtrudeCrv` rather than a renderer quietly drawing a polygon. Closedness
  sits on the polyline, not beside the enum, because a full circle is not "an
  arc with a flag" — its sweep says so. Constructors stay on `DrawnCurve`
  (`polyline`, `closed_polyline`), which is also why no tool ever has to name
  `model::Polyline` beside the `Polyline` *tool*; only `runner.rs`'s tests do,
  and they alias it.
- **`persist` drops every drawn curve, silently, and that is a filed defect.**
  `Document::from_parts` documents itself as the one place listing every field
  so a new one is a compile error at the decoder — `3.5` could not honour that,
  because the error lands in `crate/src/persist/doc.rs`, which `F4` holds and
  this row does not own. The arena is defaulted empty there with the defect
  named in the doc comment. Latent today (nothing outside `persist`'s own tests
  encodes), and the follow-up row must write a **kind tag** per curve: the file
  format, not the in-memory type, is where the arc extension becomes
  irreversible.
- **Drawing them is still unrendered and still unfiled.** The note above about
  `3.7` stands unchanged except for its target: the thing to draw is now
  `Document::curves`, the producer seam is `App::rebuild_overlay`, and that row
  owns `wasm_api.rs` — contended, see `TOOL-33` and `1.5`. `wasm_api.rs`'s
  field doc for `runner` still says "and the session-scoped curves they write",
  which is now false; `3.5` does not own that file either.

### 3.4 — Phase 3 reaches the app (filed 2026-08-08, done 2026-08-08)

**What shipped, and the one half that did not** (2026-08-08). `Line` is
registered through `crate/src/command/tools/runner.rs#pub fn register`, every
command event routes through `ToolRunner::handle`, and `App::perform` lost its
`bool` — so **`History::record` now has exactly one caller in the crate**, which
is D48 settled rather than restated. The acquisition loop is
`crate/src/command/acquire.rs#pub fn point`, pure and host-tested, and the
preview it feeds draws through `0.8b`'s overlay.

**The pick does not land yet, and that is an ownership fact rather than an
oversight.** `ToolRunner::handle` takes a `CommandEvent`, so a clicked point has
no route into a running tool that is not a `format!` and a re-parse; the entry
point this needs — `answer(&Answer, &mut ToolContext)` — is named in `3.3`'s
section and lives in `crate/src/command/tools`, which `3.3` held under a live
claim for the whole of this session. The brief said to widen this row's `files`
into that directory "if `3.3` has not landed"; that instruction assumed the row
was *unclaimed*, and widening into a live claim is the one thing the task graph
exists to prevent. So `pointerMove` previews and `3.6` picks.

**Three files were added to this row's `files`, each because the work had
nowhere legal to go** (user-approved 2026-08-08 for the first, forced by D40 for
the second):

- `src/lib/components/Viewport.svelte` — the canvas pointer handlers live there
  and **no row in the graph owned it**, so `pointerMove` would have shipped with
  no caller, which is the defect `IDEA-141`, `1.4` and `0.8b` all record.
- `crate/src/command/acquire.rs` + `crate/src/command/mod.rs` — `wasm_api.rs` is
  wasm32-gated and **D40** forbids a `#[cfg(test)]` inside one, so the
  precedence rule could not be tested where the pointer events are.
- `crate/tests/purity.rs` — a new D29 mirror is a `MIRRORS` row by that file's
  own rule, in the same edit as the `From` impls.

**Decisions this row took.**

- **An object snap is final: it is not then constrained** (`acquire.rs` module
  docs). Rhino's rule, and the only self-consistent one — the value of snapping
  to an endpoint is landing *exactly* on it, so an Ortho that moved the result
  afterwards would produce a point on neither the geometry nor the axis. The
  snap still runs *first* when Ortho is armed, which is what keeps an off-axis
  endpoint reachable.
- **One pixel space at the boundary: device pixels.** `resize` already defines
  it and `snap.rs` already documents its radius in it, so `pointerMove` is in
  the same unit and `Viewport.svelte` does the one `devicePixelRatio` multiply.
- **`pointerMove` returns nothing.** "Did it snap" is the obvious `boolean` and
  is exactly what D12 says to reserve: the useful answer later is *which kind*,
  which a `bool` would have to be widened to carry. Adding a return value breaks
  no caller; changing one does.
- **`SnapKind` crosses as a mirror enum, not the bitset.** `SnapKindSet` is a
  `u32` whose bit positions are the enum's discriminants; crossing the number
  would put that encoding in TypeScript, where a variant reordered in Rust would
  silently re-point every checkbox.


**Evidence.** `1.3` builds the command line and the app's `Registry`; without
this row the tools of `3.2`/`3.3` join the pure, unreachable subsystems the
board keeps having to wire afterwards (`0.8b`'s overlay, `1.3`'s Phase 1,
`4.1`'s gumball). `0.8b` settles the overlay's coordinate space and its
producer seam — this row is a CONSUMER of that seam.

**What done looks like.** The app `Registry` includes the Phase 3 tool specs;
the acquisition loop runs pointer input through snap (`3.0`) then constraints
(`3.1`), per Rhino's precedence (a snap hit wins over Ortho — record it where
the loop lives); a rubber-band line from the reference to the live point and a
snap-marker glyph draw through the overlay path `0.8b` established (**RENDER
space** — corrected by `0.8b`, 2026-08-08: this line was written against the
answer that row was expected to take and it took the other one. `OverlayLines`
does *not* subtract the offset; a producer holding model-space points — which
the acquisition loop's are — converts with `RenderOrigin::to_render` on the way
in, or the rubber band and the marker draw one offset away from the cursor with
no error anywhere); `SnapBar.svelte` (new
file) mounted in `AppShell.svelte`, with per-kind osnap toggles and
Ortho/Planar toggles whose state crosses by the D29 mirror pattern — the UI
pulls after input, and no per-frame work crosses the boundary (invariant 6:
the preview rides the pointer events that already cross).

**Must not.** `renderer.rs`/`scene.rs`/`overlay.wgsl` are NOT owned: if
`0.8b`'s producer API cannot express the rubber-band or the marker, that is a
finding about `0.8b`'s API — stop and file it, do not widen this row.
`CommandLine.svelte` is `1.3`'s; do not restyle it.

**What `1.3` left you in `wasm_api.rs`** (2026-08-08). The `App` holds one
`Session` over `crate/src/wasm_api.rs#fn command_registry`, and adding the Phase
3 tool specs to *that* function is this row — the registry deliberately holds one
command (`ZoomExtents`) because a registered name is an accepted input and
withdrawing one is not backwards-compatible (**D12**). Two things to change
rather than extend:

- **`crate/src/wasm_api.rs#fn dispatch` runs a command and finishes it in the
  same turn**, which is the path `session.rs` documents for a command that asks
  nothing. Its `Reply::Started` arm is where a tool's first `Prompt` is asked
  instead, through `crate/src/command/tools/runner.rs#pub struct ToolRunner`.
- **Delete `App::perform` and its `bool` when you do.** It gates the undo record
  on "did this change the `Snapshot`" (**D48**) because `ZoomExtents` moves the
  camera and a record for that costs a `Ctrl+Z` that appears to do nothing. The
  runner already states that rule with a type (`Effect::Model`), so keeping both
  would be two callers of `History::record` — the thing `1.2` put in one place.

**Where the toggle state lives** (from `3.1`, 2026-08-08). `Session` holds the
active CPlane and the last point but **no** constraint state, and `session.rs`
is not in this row's `files` — so the `Constraints` the toggles drive belong in
the `App` in `wasm_api.rs`, which this row does own. `Constraints` is `Copy`,
`Default` (both off, as Rhino ships) and holds no borrow, so that costs a field
and nothing else. Its `apply` takes `reference: Option<DVec3>` — exactly
`Session::last_point`, `None` meaning "first point of the command, no
constraint applies" — so the loop passes it straight through.

**D12 room.** SmartTrack: the overlay channel and the reference-point seam
(named in `3.1`/`3.2`) are where inference lines arrive; nothing here may
hardcode "exactly one rubber-band segment" into the producer calls it makes.

**How the tools attach** (from `3.2`, 2026-08-08). The `App` holds one
`crate/src/command/tools/runner.rs#pub struct ToolRunner` beside its `Session`,
registers each tool with `ToolRunner::register::<Line>(&mut registry)` — which
puts the spec in the `Registry` and the factory in the runner in one call, so a
command cannot be registered without its behaviour — and routes every command
event through `ToolRunner::handle`, borrowing session, snapshot and history as a
`ToolContext` per event. **`1.3` already takes the undo record for the app's own
`dispatch`; the runner takes it for a tool, so a tool event must not be recorded
twice** — decide which one owns the call and say so where the wiring lives. A
command with no tool registered is left running deliberately, for exactly that
split. **The pointer path needs an entry point that does not exist yet**:
`handle` takes a `CommandEvent`, so a clicked-and-snapped point can only get in
as text. The shape and the reason are recorded under `3.3`, which owns
`crate/src/command/tools`; if `3.3` has not landed when this row is claimed,
widen this row's `files` to include that directory rather than round-tripping a
`DVec3` through a string.

### 1.4 — the wireframe view mode reaches the UI (filed by `0.8b`, 2026-08-08, done 2026-08-08)

**Evidence.** `0.8b` exported `crate/src/wasm_api.rs#pub fn set_wireframe` and
`crate/src/wasm_api.rs#pub fn is_wireframe`, and nothing under `src/` calls
either — `Toolbar.svelte` reaches the app through
`src/lib/aurora/state.svelte.ts#setProjection(projection: Projection)` and its
neighbours, and there is no such wrapper for this one. So the mode works and is
reachable only from the browser console. That is a *smaller* version of the
defect `0.8b` was promoted to fix (a shipped subsystem with no caller), and it
is left rather than fixed because `0.8b` owns no chrome file.

**What done looks like.** A toggle in `src/lib/components/Toolbar.svelte`,
beside the projection and standard-view controls, driving a `setWireframe`
wrapper on the `aurora` object in `state.svelte.ts` — the same one-line
pass-through shape `setProjection` and `zoomToFit` already use. It reads its
initial state from `isWireframe` rather than assuming `false`, which is why
that getter exists: the app owns the view mode and the chrome must not keep a
second copy of it (the bug pattern `2.1` fixed for object ids).

**What it must not do.** Not a render-settings panel, not a per-object
wireframe, and **not a second producer** — selection outline and rubber band are
Feature 2/3 and belong to no row. Nothing in `crate/` is this row's: if the wasm
surface turns out to be wrong, stop and report rather than widening into
`wasm_api.rs`, which `1.3`, `3.4`, `4.1` and `SETUP-3` all queue for.

**Ordering.** Deliberately behind `3.4`, the last row that rewrites this chrome.
Both `1.3` and `3.4` restructure `state.svelte.ts` and `AppShell.svelte`, so
wiring a toolbar button before them is rework — and it is a leaf either way, so
nothing waits on it.

**Shipped 2026-08-08** as written: `AuroraState.wireframe` mirrors the core,
`setWireframe` writes then re-reads `isWireframe`, and `refreshViewMode` takes
the initial value in `attach` beside `refreshPointerSettings`. The toolbar's
`Wire` toggle is a standalone `Toggle`, not a third projection
`ToggleGroup.Item`: the two are independent, and the group is single-select.

Two facts the next reader needs. The mode is **additive** — `App::draw_wireframe`
puts face-boundary edges *over* the shaded solids rather than replacing them, so
this is not Rhino's Wireframe display mode and the tooltip says so; a row that
adds real display modes should rename the control rather than overload it. And
the flag is **app state, not document state**: neither `adopt_file` nor `reset`
touches `App::wireframe`, so a load cannot change it and `refreshViewMode` is
called once. The day the view mode joins the saved VIEW chunk, that call belongs
in `#afterDocumentChange` beside the projection's read — which is there for
exactly that reason, and the comment on `refreshViewMode` names it.

### The F-track — files: save/load and exchange formats (filed 2026-08-08, user-directed)

Nine rows — `F0`, `F0a`, `F1`–`F7` — filed at the user's direction from
`PERSISTENCE.md`, the persistence track's reference, which holds the full
design and the user's resolved decisions **P1–P10** (its §11). The sections
below are claim-time briefs; where a brief and `PERSISTENCE.md` disagree,
`PERSISTENCE.md` wins and the disagreement is a defect to report. The far
work (F8+: IFC import, merge/insert, the cloud `DocumentStore` backend, the
P10 translation service) is deliberately NOT filed — each is a design round
of its own, and the first two are the first server work this repo will ever
schedule.

### F0 — native container skeleton (filed 2026-08-08, done 2026-08-08)

**Evidence.** PERSISTENCE.md §4: the native format is a chunked binary
container (P2), extension `.aurora`, magic `AURORA\0` (P3). No serialization
code exists anywhere in the repo today.

**What done looks like.** A new top-level pure module `crate/src/persist/`:
chunk framing (`id | length | payload | checksum`), the PNG-style
critical/ancillary case bit, the HEAD chunk (schema version, writer version,
document UUID, revision, parent-revision hash, feature counter, timestamps),
the END whole-file checksum, and a version gate that refuses
newer-than-known critical content. Hostile-input tests per §9: truncation,
oversized declared lengths, wrong checksums — a typed `LoadError` every
time, never a panic. No model content yet: DOC/TOPO codecs are `F1`'s.

**The lib.rs exception.** "Rules for every agent" rule 3 and the tasks.tsv
header both say never edit `crate/src/lib.rs`. **P1 is the recorded,
user-sanctioned exception, and it covers exactly one line:**
`pub mod persist;`. Nothing else in that file changes, and the closure
stands for everyone after.

**Must not.** No dependencies (P2 — rule 4 stands; the whole export roster
needs none). No `crate/tests/` file — that directory is `SETUP-3`'s;
persist's tests live inline in the pure module (D40 concerns wasm-gated
files, which persist is not). No wasm_api surface — that is `F2`.

**D12 room.** The chunk table is the named seam for VIEW/THMB (ancillary)
and for partial sync (PERSISTENCE.md §7.7). Keep the case bit honest; do
not build THMB.

**Shipped 2026-08-08** (`substorm.20260808-154121-aa2`), with four judgement
calls `F1` inherits rather than re-decides:

1. **Ancillary chunks are spelled in lower case on disk.** PERSISTENCE.md §4.2
   names them `VIEW`/`THMB` in prose, but the case bit *is* the criticality
   (`crate/src/persist/chunk.rs#pub const fn is_critical`), so an ancillary
   chunk written in capitals would be critical and every old build would refuse
   a file that merely gained a camera pose. On disk they are `view` and `thmb`,
   exactly as PNG spells `tEXt` beside `IHDR`. `F1` writes `view`.
2. **The first schema version is 1, and 0 is reserved as "no version written"**
   (`crate/src/persist/head.rs#pub struct SchemaVersion`). P6's "fixtures from
   v0" is about the fixture régime, not the integer; a zeroed buffer is the
   commonest shape of a corrupt file, and reserving 0 makes it fail the version
   gate instead of passing for the oldest schema.
3. **Two version numbers, deliberately.** The container version (the envelope)
   is beside the magic; the schema version (what payloads mean) is the first
   field of `HEAD`, so the gate runs before anything is interpreted. `F1`..`F6`
   move the second freely without implying the first is wrong.
4. **Chunk lengths are `u64`, not PNG's `u32`.** On wasm32 `usize` is 32 bits,
   so `u32` is the width that silently truncates a hostile declaration into a
   plausible one; the declared length is checked against the bytes that remain
   before anything is taken on it (`crate/src/persist/chunk.rs#pub(super) fn
   read_frame`).

`F1` pushes `DOC `/`TOPO`/`view` through
`crate/src/persist/container.rs#pub fn push` and lists its critical ids in the
`known_critical` argument of `crate/src/persist/container.rs#pub fn read` —
that argument is a parameter rather than a method precisely so the
unknown-critical refusal cannot be forgotten. Not built, and deliberately:
nothing mints a `DocumentId` or reads a clock (no entropy and no working
`SystemTime` on `wasm32-unknown-unknown` — both arrive from `F2`'s boundary),
and nothing computes a `RevisionHash`; it is 32 opaque bytes so `F1` can pick
SHA-256 or BLAKE3 without a schema bump.

### F0a — colour and label move model-side (filed 2026-08-08, done 2026-08-08)

**Evidence.** P5, PERSISTENCE.md §2: object colour and label live only in
the render mirror (`DocumentSolid` in `wasm_api.rs`), so the first save
would silently drop them. `crate/src/model/element.rs#pub struct Element`
already carries an optional name.

**What done looks like.** `Element`'s name documented as the label's single
source of truth (the JS-side duplicate dies at `F2`, not here). `Element`
gains a colour override: `Option<[u8; 4]>` — bytes, not floats: exact
equality, deterministic encoding, and colour is not geometry, so invariant 2
does not apply — with accessors in the file's existing style, documented as
an **override channel, never final authority**, exactly the rule D20 wrote
for `visible`, so Phase 7 materials layer on additively.

**Must not.** Do not wire the renderer or `wasm_api.rs` to read it — the
mirror sync is `2.3`-shaped work, and `2.3` now depends on this row. No
visibility (that is `2.3`'s), no materials, no per-face colour.

**D12 room.** Phase 7 resolves appearance from layered channels; this field
is one channel and its doc says so.

**What shipped, and the one thing P5 did not say (D51).** The field is
`crate/src/model/element.rs#pub const fn color_override`, exactly P5's
`Option<[u8; 4]>`, with `set_color_override` beside it and `name` /
`set_name` re-documented as the label's single source of truth — stored
verbatim, with `None` and `Some("")` distinct, because an encoder that
conflated them would round-trip a different document. **P5 fixed the storage
and not the meaning**, so `D51` pins the bytes as non-premultiplied sRGB with
a linear alpha and the accessor's name as the D20 override-channel form. Six
tests: nothing is coloured unless coloured, every byte of every channel
survives positionally, one unit of any channel makes the element `!=` (which
is what a snapshot-based undo reads), colouring touches nothing else and
clearing restores exactly, and a derived element recolours without exploding.

**Still nothing reads it, by design.** No consumer was wired and none is
scheduled by name: `2.3` mirrors `visible` and `F2` re-syncs the object list,
and neither row's brief mentions colour. Whoever claims either decides
whether the second display channel rides the same descriptor — it is one
mirror refresh, and a refresh that learns one channel and not the other is
the duplicate-record bug `2.3` exists to avoid.

### F1a — a CPlane survives a save (filed 2026-08-08, done 2026-08-08)

**Evidence.** `F1` has to write an element's frame and read it back
unchanged: `crate/src/model/element.rs#pub const fn from_frame` stores a
whole `CPlane`, and PERSISTENCE.md §4.3.4 requires `decode(encode(s)) == s`.
The only public way to rebuild one is `crate/src/cplane.rs#pub fn new`,
which re-normalises its inputs (`let x_axis = unit(x_dir)?;`), and
normalisation is not idempotent in f64. Measured 2026-08-08 by the session
that released `F1`, 200 000 random frames each: rebuilding a frame from its
own stored axes through `CPlane::new` came back **changed 188 476 times**,
and through `crate/src/cplane.rs#pub fn from_normal` from its own `z_axis`
163 203 times. The world-aligned case is exact — 0 of 200 000 — which is why
nothing has noticed yet: every placement production code builds today is
`identity()` or a pure translation, from
`crate/src/command/tools/mint.rs#pub fn placement_on`. A rotated frame is one
`Placement::from_frame` call away, and Phase 5's CPlanes are on the roadmap.

**What done looks like.** One `pub(crate)` constructor on `CPlane` taking the
four stored vectors and returning the frame **bit for bit**, or `None`. The
order matters and is the whole point: **validate, then store verbatim.** A
constructor that re-derives `y` from `z × x` to "clean up" its input has
reproduced the defect. Checked, because a decoder is hostile-input parsing
(§4.3.3) and a file claiming a skewed or mirrored frame must be refused, not
loaded into a `CPlane` whose orthonormality the rest of the kernel assumes:
finite origin, three axes of unit length, mutually perpendicular, and
right-handed. Those three comparisons need a band, so the signature takes
`&Tolerance` like every other constructor in the file (invariant 4) — never a
literal. No read-back accessor is needed: `origin()`, `x_axis()`, `y_axis()`
and `z_axis()` are already public. Pin it with a test that pushes the frames
`new` and `from_normal` produce — the sample that measured the drift — through
the new constructor and compares with `==`.

**Must not.** Do not change `CPlane::new`, `from_normal` or
`from_three_points`: normalising is correct for callers handing in user input,
and the arbitrary-axis rule is pinned by tests. Do not make the constructor
`pub` — serialisation is not a licence to publish representation. Do not
touch `crate/src/kernel/tol.rs#pub(crate) fn unit`, which `0.1a` made the one
copy of that rule.

**D12 room.** `F1`'s DOC codec is the first caller; the named others are the
exporters (`F4`–`F6`), which rebuild frames from stored numbers too, and any
later clipboard or xref. This row does **not** cover the same defect in
`crate/src/kernel/geom/arc.rs#pub struct Arc` — see `F1`'s notes below for why
that one is reserved rather than fixed.

### F1 — the Snapshot round-trips through bytes (filed 2026-08-08, done 2026-08-08)

**Evidence.** PERSISTENCE.md §4. The save unit is
`crate/src/command/history.rs#pub struct Snapshot`, and both arena types
(`crate/src/model/store.rs#pub struct Arena`,
`crate/src/kernel/topo/store.rs#pub struct Arena`) already state in their
doc comments that they will be serialised. A faithful encoding preserves
slot index, generation and free list exactly, or every stored id breaks
(invariant 7).

**What done looks like.** `encode(&Snapshot) -> Vec<u8>` and
`decode(&[u8]) -> Result<Snapshot, LoadError>` in `persist/`, covering DOC
(elements, levels, relations, tolerance, display unit, georef), TOPO (six
arenas, carriers, persistent names) and VIEW (camera pose — ancillary,
outside identity, P4; `OrbitCamera`'s fields are already public). Raw-parts
access stays in the owning files — this row's `files` list — as
`pub(crate)` accessors with checked rebuild constructors: serialization is
not a licence to make representation public, and `Tolerance` re-enters
through its checked constructor (it currently exposes no read-back, which
is why `crate/src/kernel/tol.rs` is in the list). Tests are §9's:
round-trip `==` across representative documents (voids, through-holes,
worked free lists, retired slots, georef on and off),
equal-snapshots-encode-identically, id stability (stale generations still
miss after load), feature-counter continuation minting no duplicate
`PersistentName`, and decoded-invalid refused by the existing validators.
Commit the first frozen fixture (P6).

**Must not.** Never persist `crate/src/kernel/tess.rs#pub struct
RenderOrigin` (derived, D8) or any cache. No remap-on-load. No wasm_api
exports (`F2`). No new deps (P2).

**D12 room.** Selection joins the snapshot one day — `history.rs` names it
as the next field — so build the DOC codec so a new field is a version
bump, not a redesign.

**Measured 2026-08-08, by a session that claimed this row and released it.**
Four findings, all of which change what the next claimer builds.

1. **A leaf type is only round-trippable if its constructor stores raw.**
   `Plane`, `Line3`, `Line2`, `MapConversion`, `ProjectedCrs`, `Level` and
   `PersistentName` all validate and then store what they were given, so they
   rebuild exactly through their public constructors. `CPlane` and `Arc` do
   not — they normalise — and neither file is in this row's `files` list.
   Check this property before writing a codec arm; do not assume it.
2. **`CPlane` is now `F1a`**, a dependency of this row. See its section above
   for the measurement.
3. **`Curve::Arc` is reserved, not supported.** `Arc::new` drifts the same way
   (184 869 of 200 000), but **no production path can put an arc in a
   `Topology`**: the only two production `Topology::add_edge` calls take their
   curve from `crate/src/kernel/ops/extrude.rs#fn chord`, which returns
   `Curve::Line` unconditionally for cap *and* lateral edges, and a drawn curve
   lives as a point list in `crate/src/model/curve.rs#pub struct Polyline`
   (a session `CurveStore` when this was written; `3.5` moved it into the
   document), never in topology.
   So the TOPO codec routes every curve through **one** function that writes
   the variant tag and refuses `Curve::Arc` with a typed error, on both the
   encode and the decode side. That reserves the tag without accepting a form
   that cannot come back (D12: adding an accepted form later is
   backwards-compatible, removing one is not). The exact `Arc` rebuild belongs
   in `crate/src/kernel/geom/arc.rs#pub struct Arc`, which `0.2c` owned at the
   time; whichever row first makes an arc reachable — a curved profile edge, a
   Circle tool that mints topology — lands it together with this codec arm.
4. **`crate/src/kernel/tol.rs` needs no change.** This section says `Tolerance`
   "currently exposes no read-back"; it has `linear()`, `angular()` and
   `join()`, and with `crate/src/kernel/tol.rs#pub fn new` it round-trips
   exactly today. The file can stay in `files` as a no-op or be dropped by
   whoever claims the row.

**Shipped 2026-08-08** (`substorm.20260808-164746-5d5`). All four measurements
above held; `tol.rs` was indeed untouched. Six judgement calls the rows after
this one inherit rather than re-decide:

1. **The signature is `encode(&DocumentFile)`, not `encode(&Snapshot)`** —
   `crate/src/persist/file.rs#pub struct DocumentFile` bundles the `Head`, the
   `Snapshot` and the camera. It could not be the brief's shape: `HEAD` carries
   a `DocumentId` and two timestamps and `persist` can mint neither (`F0`), so a
   `Snapshot`-only signature would have had to *invent* the identity §4.3.6
   exists to preserve. `F2` supplies both — `crypto.randomUUID()` once per
   document and kept, `Date.now()` per save.
2. **`view` shipped here, so `F3` inherits it built.** The brief put the camera
   in this row and `F3`'s brief lists "VIEW chunk"; the chunk, its codec and its
   tests are done, and what is left for `F3` is deciding *when* to write one.
3. **An unreadable `view` costs the viewpoint, never the document**
   (`crate/src/persist/view.rs`). Any payload this build cannot interpret — an
   unknown projection tag, a non-finite pose, a length from another version —
   yields `view: None` and the document opens. Refusing instead would make an
   ancillary chunk critical for the one person the case bit exists to protect.
4. **A chunk with bytes past its own values is refused**
   (`LoadError::TrailingBytes`), for the reason the container refuses bytes after
   `END`: what a decoder did not read, it did not check.
5. **A `Provenance::Derived` element carrying a solid is refused on load**
   (`LoadError::DerivedGeometry`) and cannot be written at all — no `Document`
   can hold a derived element today, since `Document::add_element` builds an
   authored one and there is no other door. The provenance *tag* is written
   anyway, because the field is part of `Element`'s equality. Phase 7's
   regeneration setter lands the codec arm together with the write path.
6. **`crate/src/cplane.rs` lost four lines that were `F1a`'s to give.** That
   row shipped `from_parts` with `#[cfg_attr(not(test), expect(dead_code, …))]`
   and documented the expectation as self-retiring the moment `F1` called it.
   `crate/src/persist/doc.rs#fn take_element` is that caller, so the attribute
   and its paragraph are gone. The file was outside this row's `files:` list;
   the deletion is the one `F1a` asked for by name, and nothing else in it moved.

**What `F4`–`F6` should read first.** `crate/src/persist/wire.rs` is the shared
codec vocabulary — counted lists that refuse a length `u32` cannot name, arena
framing that carries slots *and* free lists, and `take_count`, which is the
allocation guard below `OversizedChunk`. The exporters need the first and the
third; they do not need the second, because an export is not identity-preserving.

**The frozen fixture is `crate/src/persist/fixtures/v1.aurora`** (P6), pinned by
two tests with different lifetimes: `the_frozen_v1_fixture_still_decodes` must
pass **forever**, and `this_build_still_writes_the_frozen_fixture` is the one to
delete at the first schema bump — together with committing `v2.aurora` beside it.

### F2 — first user-visible save/load (filed 2026-08-08, done 2026-08-08)

**Evidence.** PERSISTENCE.md §5. Blocked on `1.3` (the app must hold the
command line and `Snapshot`-shaped state) and on `3.4` — the latter purely
because `crate/src/wasm_api.rs` and this chrome are single-owner files that
`3.4`, `4.1` and `SETUP-3` already queue for; the dep orders the rows and
takes nothing from them, and `4.1`/`1.4` gained a dep on this row for the
same reason in the other direction.

**Added by `3.7`, 2026-08-08 — `listObjects` has a second caller, and it is not
a load.** This row's brief already carries "listObjects re-sync"; what `3.7`
measured is that the re-sync is needed *without any file being opened*. The
chrome's `objects` list in `src/lib/aurora/state.svelte.ts` is appended to only
by the three `add_*` calls, and since `3.7` a solid can also arrive from a
**command** — `crate/src/wasm_api.rs#fn adopt_document_solids` draws every solid
an `Element` references. So a `Box` typed or clicked into existence is on screen
and not in the panel, `objectCount()` disagrees with `aurora.objects.length`,
and the Clear button in `Toolbar.svelte` — disabled on
`aurora.objects.length === 0` — stays greyed out beside a viewport with a wall
in it. Whatever shape `listObjects` takes, make the document the source for the
panel rather than the `add_*` return values, and the load case falls out of it.
`3.7` did not fix this: naming and reconciling the list is a design this row
owns, and it owns both files.

**What done looks like.** `saveDocument() -> Uint8Array` /
`loadDocument(bytes)` with typed refusals crossing by the D29 mirror
pattern; a File group in the toolbar (New/Open/Save/Save As), File System
Access API with Blob-download fallback, drag-drop of `.aurora` onto the
viewport; a dirty flag exposed from Rust ("modified since last save") wired
to `beforeunload`; open-on-boot bypasses the seed
(`crate/src/wasm_api.rs#pub fn seed` stops being unconditional); a
`listObjects()` export repopulates the JS object list so the model stays
the one source. Loading replaces the snapshot and resets history — a load
is a new baseline; importing *into* a document is
`crate/src/command/history.rs#pub fn push` and belongs to later rows.

**Must not.** No format knowledge in TypeScript — JS moves bytes. No OPFS
(`F3`). No export formats (`F4`–`F6`). Do not restyle `CommandLine.svelte`
(`1.3`'s) or `SnapBar.svelte` (`3.4`'s).

**D12 room.** Keep the chrome's file handling behind one small module so
`F3`'s `DocumentStore` slots under it without touching the menu.

**Two values only this row can supply** (from `F0`, 2026-08-08). `persist` is
pure, so it cannot mint a document id or read a clock: `crypto.randomUUID()`
into `DocumentId::from_bytes` and `Date.now()` into `Timestamp::from_millis`
are this row's three lines, and the id must be minted **once per document and
kept** — re-minting per save forks the lineage §4.3.6 exists to track. A nil id
encodes without complaint and is refused on *load*, so getting this wrong
surfaces as a file that saved fine and will not open.

**The signature `F1` actually shipped** (2026-08-08). Not `encode(&Snapshot)`:
`crate/src/persist/file.rs#pub fn encode` takes a
`crate/src/persist/file.rs#pub struct DocumentFile` — a `Head`, a `Snapshot` and
an optional `OrbitCamera` — precisely *because* of the paragraph above, and
`decode` returns one. So this row's boundary carries three things across, not
one: the head it minted, the snapshot the app holds, and the camera. Two typed
refusals cross with them, `LoadError` and `SaveError`; the second is new and has
exactly one reachable variant today (a document containing an arc, which nothing
can build). Both `impl Display`, and that string is what the chrome shows.

**Shipped 2026-08-08** (`steve.20260808-200313-d06`). `newDocument(id, nowMs)`,
`saveDocument(nowMs) -> Uint8Array`, `loadDocument(bytes)`, `isModified()` and
`listObjects()` on the boundary; `FileMenu.svelte` in the toolbar, window-level
drag-drop and `beforeunload` in `AppShell.svelte`, and all file handling behind
one class (`DocumentFiles`) in `state.svelte.ts`, which is the seam `F3` slots
under. Five judgement calls the next rows inherit rather than re-decide:

1. **A refusal crosses as a thrown JavaScript `Error` carrying the pure error's
   `Display` text — not as a D29 mirror**, and this is the one place the brief
   above was not followed. `LoadError` has 28 variants *with payloads*, which a
   `wasm_bindgen` C-like enum cannot express, so a crossing type would have to
   be a coarser classification — and the function collapsing 28 variants onto it
   is logic, which **D40** forbids putting in a wasm-gated file where no
   `#[cfg(test)]` is ever compiled. Throwing an `Error` object rather than a
   string is what leaves room (D12): the row that first needs the chrome to
   *branch* adds the classifier in `persist`, host-tested, and a field beside
   the message. Nothing today branches; the chrome shows the sentence.
2. **The starter scene belongs to `newDocument`, which is what makes it
   conditional.** §5 asked that opening on boot suppress the seed;
   `crate/src/wasm_api.rs#pub fn new_document` calls
   `crate/src/wasm_api.rs#pub fn seed` and `attach(canvas, restore?)` in
   `src/lib/aurora/state.svelte.ts#attach` calls `newDocument` only when nothing
   was restored. `F3` implements `RestoreDocument` and never touches the menu.
   A new document is therefore *not* modified: a template nobody asked for must
   not make an untouched tab prompt on close.
3. **The dirty flag is a comparison, not a bit.** `App::saved` holds the
   `Snapshot` as last saved/loaded/created and `isModified()` is
   `state != saved`. A `bool` has to be *set* by every path that mutates the
   model, so the next mutation anyone adds silently reports "no unsaved
   changes"; a comparison cannot be forgotten, and undoing back to the saved
   state correctly reports clean. Cost is one clone per save and a deep compare
   per call — both bounded by user actions, and `History` already clones a whole
   snapshot per command. If it ever measures badly the answer is a revision
   counter on `Document`, not a bit.
4. **The save order is destination-then-encode.** `saveDocument` marks the
   document unmodified as it produces the bytes, so the chrome resolves the
   picker *first*; encoding before the picker would report unsaved work as saved
   when the user cancels. With no File System Access API the save is a download
   and the outcome is genuinely unknowable — stated in
   `DocumentFiles.destination` rather than worked around.
5. **`listObjects()` returns `{id, label, extent}`, and the panel reads nothing
   else.** The label is the live `Element::name`, else its IFC class, else the
   primitive's label — which retires the last read of `DocumentSolid`'s cached
   label for a document-held solid (`Held::ByDocument` said `F2` would). The
   extent is three f64s and not a formatted string, because the display unit is
   the chrome's business. This closes what `3.7` measured above and answers
   `IDEA-154`.

Two things this row added that its brief did not ask for, both one-liners with a
reason: `projection()` on the boundary, because a load restores the saved camera
and a chrome holding its own copy of the toggle would show `Persp` over an
orthographic viewport; and a sixth check in `crate/tests/purity.rs`
(`crate/tests/purity.rs#fn every_hand_written_interface_matches_the_object_the_boundary_builds`)
pairing every hand-written `typescript_custom_section` interface with the keys
`Reflect::set` actually writes — `2.1a` recorded that a plain object has no
generated type and no compiler between the two copies, and `ObjectSummary` made
it two pairs.

**Left undone, deliberately.** The head composed for a save — revision bump,
`modified`, `next_feature` — is four lines in `wasm_api.rs` that **no test
runner compiles** (D40), and a wrong `next_feature` writes a file that saves
clean and is refused on load. It wants to be a host-tested `Head::for_save` in
`crate/src/persist/head.rs`, and it is filed as `IDEA-162` rather than as a row
because the call-site swap needs `crate/src/wasm_api.rs`, which `3.8`, `4.1` and
`SETUP-3` already queue for: ordering a new row against those three is the
scheduling call `IDEA-159` parks with the user, and this row should not make it
by filing over it.

### F3 — local-first complete: autosave, recovery, DocumentStore (filed 2026-08-08, done 2026-08-08)

**Evidence.** PERSISTENCE.md §5 (the P8 policy) and §7.4 (the storage
interface is the cloud seam).

**What done looks like.** A `DocumentStore { list, read, write, remove }`
interface over `(id, revision, bytes)` with an OPFS implementation;
event-driven autosave — 30 s idle after a change, a 2 min ceiling while
continuously dirty, tab blur — skipping the write when the critical-chunk
hash is unchanged (P4); the last 10 autosave revisions plus the last
explicit save retained, oldest evicted first under quota pressure; a
recovery prompt on boot when OPFS holds a revision newer than the last
explicit save; Web Locks so two tabs cannot autosave one document.

**The VIEW chunk is already built** (`F1`, 2026-08-08). The brief above lists it
because the F-track table did; the chunk, its codec and its tests shipped with
`F1` — `crate/src/persist/view.rs`, written whenever `DocumentFile::view` is
`Some`. What is left here is *policy*: deciding when the app fills that field,
and knowing that an unreadable `view` yields `None` and opens the document
anyway, so a recovery path must not treat a missing viewpoint as a failure.
`F2` fills it on every save, so a recovery revision already carries a viewpoint.

**Where `F2` left the two seams this row plugs into** (2026-08-08). Both are in
`src/lib/aurora/state.svelte.ts`, which this row owns:

- **Restore on boot is a branch that already runs.**
  `src/lib/aurora/state.svelte.ts#openOnBoot` restores or starts a new document,
  never both, and starting a new one is what brings up the starter scene — so
  suppressing the seed costs nothing here beyond returning bytes.
  `attach(canvas, restore?)` takes the hook as an argument **and you will not be
  able to pass it**: the `attach` call is in `Viewport.svelte`, which is not in
  this row's `files`. Consult the `DocumentStore` inside `#openOnBoot` instead —
  this row owns that method.
- **All file handling is behind one class**, `DocumentFiles`, over two
  interfaces: `Destination` (a `name` and `write(bytes)`) and `PickedFile` (a
  `name` and `bytes`). An OPFS revision is another of each, so autosave is a
  second `Destination` and recovery a second source of `PickedFile` — neither
  needs the File menu to change, which is the D12 room `F2` was asked to leave.

**Dirty tracking is already answered from Rust** — `isModified()` compares the
document with the last saved state (see `F2`'s notes), so the autosave trigger
reads `aurora.modified` and does not need a second bit. What P8 still needs and
`F2` did not build is the *critical-chunk hash* for the skip-write.

**Must not.** No server, no sync, no cloud backend — the interface exists
precisely so that backend is additive later (F8+). No Rust changes:
encoding is `F1`'s and the boundary is `F2`'s — if either is insufficient,
stop and file it.

**D12 room.** The interface IS the named extension point (PERSISTENCE.md
§7.4): a cloud backend later implements the same five methods.

**Shipped 2026-08-08** (`noctilucent.20260808-211946-126`). `DocumentStore`
(five methods — `list/read/write/remove` per §3D plus `estimate`, which §7.4's
"same five methods" was one short of naming, so quota stays behind the seam)
with the OPFS backend, scheduler, retention, eviction, recovery scan and Web
Locks in `src/lib/aurora/persistence.ts`; wiring and policy in
`state.svelte.ts`; `RecoveryPrompt.svelte` over the shell; blur +
`visibilitychange` triggers and a widened `beforeunload` in `AppShell.svelte`.
Six judgement calls the next rows inherit:

1. **An autosave is a save.** The boundary's only encoder marks the document
   unmodified and bumps its revision, and this row could not change Rust — so
   the P8 skip-write is not a hash but the exact comparison: `isModified()`
   compares the `Snapshot` (DOC+TOPO content, no camera), so `modified ===
   false` *is* "critical chunks unchanged" (P4), and the brief's "critical-chunk
   hash `F2` did not build" turned out to be already built under another name.
   The stated cost: the dirty dot and `beforeunload` now mean "not yet in any
   durable copy", not "differs from your file" — `IDEA-168` is the boundary row
   (a read-only encoder) that would restore the distinction if wanted.
2. **The store's revision is the store's own sequence**, monotone per lineage,
   minted chrome-side — never the `HEAD` revision inside the bytes, which
   layer C forbids reading. A document born here keys by its true minted UUID;
   an *opened* file autosaves under a surrogate lineage minted at open time,
   because the boundary has no `documentId()` accessor (`IDEA-167`) — two opens
   of one file are two lineages until that lands.
3. **OPFS is feature-detected and its absence is a supported state**: no
   `getDirectory`, no directory iteration, or no main-thread `createWritable`
   (today's Safari) → `openDocumentStore()` returns `null`, autosave and
   recovery are off, everything `F2` shipped behaves exactly as before. The
   Safari path wants a worker + sync access handles — a new file, so a future
   row, not a quiet workaround here.
4. **Recovery is offered once per candidate.** Declining discards that
   document's autosaves (its last explicit save stays); accepting continues the
   lineage under its existing id and lock. A candidate whose bytes fail to load
   is kept and re-offered — a transient failure must not delete the only copy
   in existence. A document abandoned mid-session (New/Open over a clean,
   autosaved document) is offered on a later boot too: its autosaves are work
   that exists nowhere else, and one prompt is the conservative answer.
5. **Locks are per-lineage, held for the tab's life** (`ifAvailable`, callback
   parked on a promise): `busy` disables both the recovery offer and every
   store write for that document; a missing Locks API writes unguarded rather
   than disabling autosave. File operations refuse while the recovery prompt
   is open — the overlay blocks the pointer but not keyboard focus.
6. **The encode-to-write gap is held, not hidden**: `saveDocument` marks clean
   before the OPFS write lands, so the encoded bytes are kept
   (`#pendingAutosave`), retried on every later trigger, dropped on lineage
   change, and `beforeunload` warns while they exist — otherwise a crash in
   that window would lose work the UI had just called safe.

### F1b — the `DOC ` chunk must carry the curve arena (filed by `3.5`, 2026-08-08) done 2026-08-08

**Evidence, and it is a defect rather than a gap.** `3.5` gave `Document` a
third arena (`crate/src/model/document.rs#pub fn add_curve`) and could **not**
extend the decoder to match: `crate/src/model/document.rs#pub(crate) const fn
from_parts` says in its own doc comment that it is "the one place that lists
every field, so a field added later is a compile error here rather than a value
silently dropped on load" — and honouring that guard produces a compile error
in `crate/src/persist/doc.rs`, which `F4` holds and `3.5` did not own. So the
arena is defaulted empty there, the exception is written into that doc comment,
and **a save/load cycle drops every drawn curve, silently**. That is the exact
state the guard exists to prevent.

**Why it is not yet urgent, and when it becomes so.** Nothing outside
`persist`'s own tests calls `encode` today, so the loss is latent. `F2` is the
row that puts save and load behind a file menu; the day it lands, a user draws
a plan, saves, reopens and finds their setting-out lines gone. `F2` is neither
a dependency nor a dependent of this row — they share no file — so the
ordering is the user's call, not the graph's.

**What done looks like.** `from_parts` takes the curve arena, so the guard
above is true again with no exception written into it. The `DOC ` chunk carries
the arena in raw-parts form beside the element and level arenas — slot index,
generation and free list preserved (PERSISTENCE.md §4.3.5) — a document with
curves round-trips to an equal document, and equal documents still encode to
identical bytes (§4.3.1). Each curve goes back through
`crate/src/model/curve.rs#pub fn polyline` or `closed_polyline` rather than
being assembled: the document's tolerance is decoded first (that is why it is
first), so the checked constructors are available and §4.3.3 applies unchanged.

**The one thing this row must get right: write a KIND TAG per curve.** A
`DrawnCurve` is an enum with one variant precisely because
`crate::kernel::topo::Curve::Arc` is the extension D17 gates, and the *file
format* is where that choice stops being reversible — a bare point list per
curve cannot later say "this one is an arc" without a version bump. Reserve
tag `1` and refuse it on both sides with a typed error, exactly as
`crate/src/persist/topo.rs#fn put_curve` already does for `Curve::Arc`. D12:
adding an accepted form later is backwards-compatible, removing one is not.

**What it must not do.** Do not widen `DrawnCurve` or `Polyline` to make
encoding convenient — `Polyline`'s fields are private so that every value has
been checked, and a `pub(crate)` verbatim rebuild is only justified if a
constructor genuinely cannot reproduce the stored value (the `CPlane`/`Arc`
case `F1a` records; a polyline is not one, because it stores what it is given).
Do not put curves in the `TOPO` chunk: a drawn curve is model state and carries
no topology.

**Shipped as written, and it cost three files the row did not list**
(`substorm.20260808-202757-351`, user-approved mid-session). Adding an arena to
`DOC ` moves every byte after the element arena, which no amount of care keeps
inside `doc.rs`:

- `crate/src/persist/tests.rs` asserts an empty payload's exact length — six
  arena counts now, not four — and is where the round-trip sweep's fixtures
  live, so `wall_with_opening` gained an open polyline and a closed ring. It has
  four new tests: the reserved kind tag, the three refusals a constructor makes
  through a file, the closed flag as *data*, and a curve handle resolving after
  a load.
- `crate/src/persist/error.rs` gained `Part::Curves` and `Part::DrawnCurve`.
  Reusing `Part::Curve` would have printed "an edge's curve" for a document
  curve — two types, two tag tables, and a refusal that names the wrong one
  sends a reader to the wrong half of the file. `LoadError::ReservedCurve` is
  **shared** with `TOPO`'s arc, deliberately: one refusal, because neither arc
  is constructible and the part is not what a reader needs.
- `crate/src/persist/fixtures/v1.aurora` was **re-minted**, keeping schema 1.
  PERSISTENCE.md §4.3.2 batches schema churn until the first release users store
  work in, and there has been none — so a v2 with a migration path would have
  been ceremony over a file nobody has. The licence expires with the first
  shipped build, not with `F2`; the constant's doc comment in `tests.rs` says so
  at the place the next agent will look.

**What the next agent should know.** The curve arena's free list is written and
checked but is always empty: `Document` has no `remove_curve` yet
(`crate/src/model/document.rs#pub fn curves` says removal "exists to be added").
The framing already carries it, so that row is a mutator and nothing here.

### F4 — mesh exporters: glTF, OBJ, STL (filed 2026-08-08, done 2026-08-08)

**Evidence.** PERSISTENCE.md §6.1. Tessellation's exporter-relevant
properties are already pinned by tests: CCW winding from outside, per-face
vertices, voids with inward normals, deterministic output.

**What done looks like.** Pure writers in `persist/`: `.glb` (one node per
element, name and class in `extras`, a root rotation for glTF's Y-up —
never rewrite vertices, invariant 5 holds inside the model), OBJ
(full-precision text, one `o` per element), binary STL. Tessellate at an
export origin — model space; `RenderOrigin` never leaks into an export.
Curved-edge refusals surface per object, never as silent omission. Tests:
divergence-theorem volume of the exported geometry matches the kernel's.

**Must not.** No boundary/menu hooks — those follow on `F2`'s surface once
both exist, as a separate filing. No chord-budget changes (`0.5c` owned
that policy). No new deps: all three formats are hand-writable, and that
is why they are the roster (P2).

**D12 room.** glTF `extras` is the named carrier for BIM metadata readable
by viewers that will never open IFC.

**What shipped** (2026-08-08). `crate/src/persist/export/` — `mod.rs` (the
shared walk and `ExportError`), `json.rs` (a writer, and a strict test-only
reader), `gltf.rs`, `obj.rs`, `stl.rs`. Five public names off `persist`:
`export_glb`, `export_obj`, `export_stl`, `export_stl_element`, `ExportError`.
`crate/src/persist/bytes.rs` gained `put_f32`, which nothing in the `.aurora`
format may use — it exists because glTF and STL mandate f32 and the "bytes do
not inherit the host's endianness" rule lives in that one file. No new
dependency, and nothing crosses to JS.

**Four decisions the brief left open, all made in the module header.**

1. **Hidden elements are not exported.** `Element::visible` is a document fact
   that the draw walk, the raycast and the camera framing already filter on
   (`crate/src/geometry/objects.rs#pub fn draw_order`); an exporter is a fourth
   consumer of the same predicate. The omission is the user's and is reversible
   by unhiding, which is what distinguishes it from the silent omission §6.1
   forbids. `export_stl_element` *refuses* a hidden element by name instead,
   because that caller asked for one thing.
2. **Each object is tessellated about its own bounds centre**, and the f64
   centre travels beside the mesh. `MeshData` is f32 (invariant 2), so a vertex
   8 km out quantises to ~0.5 mm before any writer sees it; a local mesh plus an
   f64 origin puts the loss at a fraction of the *object* instead. OBJ and STL
   add the centre back as they print, glTF carries it as a node `translation` —
   §6.1's "per-node translations keep vertex magnitudes small", generalised to
   all three. `RenderOrigin` is the parameter type, never the render side's
   value.
3. **A refusal fails the whole export and names the element.** Per object, as
   §6.1 requires, but not per object *and continue*: a partial file opens, looks
   complete, and is discovered by somebody downstream.
4. **No materials.** `Element::color_override` is not written; every object gets
   the viewer's default. A `materials` array plus one index per primitive is
   purely additive later, and the sRGB-to-linear conversion it needs is a colour
   decision rather than a file-format one. Filed as `F4a`.

**§6.1 is stale in one line and the next reader should not act on it.** "Curved
edges are currently refused by tessellation, not chorded" was true of `0.5b` and
was lifted by `0.5c`: `TessError::CurvedEdge` now fires only past
`ChordBudget::MAX_SEGMENTS`, which at the default budget is a 54 km circle. The
mesh tier still inherits `TessError` **whole** as its per-object refusal, which
is what that paragraph was for; only the named cause changed.

**Placement is deliberately not applied.** Every `Element::placement` is
`Placement::identity()` and solids already hold model coordinates
(`crate/src/model/element.rs#pub const fn placement` says so). Applying it here
would double-transform the day the first caller sets one. This walk is one of
the call sites that has to learn it when placements start being applied, and
`ExportObject::origin` is where the composed frame lands.

**For `F2`'s menu, when it hooks these up.** All three entry points take
`&Snapshot` and return owned bytes (`String` for OBJ), so the boundary is one
`Uint8Array` each way and no format knowledge crosses. Binary STL has no object
structure, which is why it has two entry points: `export_stl` merges the
document and `export_stl_element` is §6.1's per-solid default, one file per
object. `ExportError` implements `Display`, and every variant names the element
it is about — that string is what the chrome shows.

### F1c — the `dump` dev command PERSISTENCE.md promises (promoted from `IDEA-152`, 2026-08-09)

**Evidence.** PERSISTENCE.md §4.1 justifies the binary container with
"debuggability is recovered instead by a `dump` dev command that prints a
decoded snapshot" — and `crate/src/persist/` contains no such command, module
or helper (checked 2026-08-09). With `F1`–`F6` shipped, the only way to
inspect an `.aurora` that will not open is a hex editor, and every future
refusal report (`FeatureCounterBehind`, a solid failing validation) names an
entity nobody can look at. `IDEA-152` parked this on the F4–F7 chain's
wholesale ownership of `crate/src/persist`; that chain is done through `F6`,
so a dep on `F4a` orders the row cleanly (transitively vs `F7` and every done
persist row).

**What done looks like.** A pure `dump` module in `crate/src/persist` taking
bytes and returning a human-readable `String` — head fields, per-chunk
id/length/checksum status, and a decoded document summary (levels, elements,
curves, feature counter) — plus a thin `crate/examples/dump.rs` wrapper
(`cargo run --example dump <file>`) so it runs outside tests. A refusal
prints the typed error AND everything decodable before the refusal point,
never a panic: the whole value is output on files that do NOT load. Host
tests cover a round-tripped document and the fixture refusals; `cargo test`
stays the runner.

**Must not.** No new deps, no serde (P2 stands), no wasm export — dev tool,
not app surface (the app's refusal path stays F2's typed errors). Do not
touch `crate/src/persist/export/` (F4a's area) beyond `mod.rs` registration.
`crate/examples/` is a NEW path: `task.sh commit` drops untracked files and
reports them (`TOOL-58`'s subject), so expect to name it in your report.

**D12 room.** §7's future chunks (op-log, thumbnails) arrive as new arms in
the per-chunk walk printing unknown-chunk lines; nothing else is reserved.

### F4a — glTF carries the element's colour (filed by `F4`, 2026-08-08) — done 2026-08-09

**Evidence.** `F4` shipped `crate/src/persist/export/gltf.rs` with no
`materials` array, so every exported object renders in the viewer's default
material. `crate/src/model/element.rs#pub const fn color_override` has existed
since `F0a` (P5) and the document stores it; glTF is the one format on the mesh
roster that can show it, and it is the format whose whole purpose is
visualisation. A user who colours a scene, exports it, and opens it in a viewer
sees uniform grey and has no way to tell that from an export bug.

**What done looks like.** A `materials` array in the JSON, one entry per
*distinct* colour in the document (not per object — a hundred walls of one
colour are one material), and a `material` index on each primitive. Objects with
no override reference no material and keep the default. The conversion is the
substance of the row and is not a file-format question: `color_override` is
non-premultiplied **sRGB** bytes with linear alpha (`element.rs` says so), and
glTF's `pbrMetallicRoughness.baseColorFactor` is **linear** RGBA in 0..1 — so the
sRGB electro-optical transfer function has to be applied per channel, and getting
it wrong is a visible shift nobody attributes to the exporter. Pin the transfer
function with a test at the three points that catch a `powf(2.2)` approximation:
0, the 0.04045 knee, and 1.

**Must not.** Not OBJ and not STL. OBJ's colour lives in a sidecar `.mtl` file,
which makes the export two files and the boundary's problem, and binary STL's
"colour in the attribute byte count" is a convention with at least three
incompatible readings — writing one is writing noise. Do not add a dependency
for the conversion; it is four lines of arithmetic.

**Ordering.** The dependency on `F7` is a file lock, not a design one:
`F5`, `F6` and `F7` all own `crate/src/persist`, which contains this row's file,
and the lint rule that every overlapping pair be ordered by a dependency path is
what keeps two agents out of one directory. Colour in a viewer is worth less
than DXF and IFC, so the tail of that chain is where it belongs.

**Done note (2026-08-09, `poleward`).** One file, as scoped:
`crate/src/persist/export/gltf.rs#fn palette` folds the export walk's colours
into a `Vec` of distinct values — a linear scan, not a map, so the byte-identical
determinism `export/mod.rs` promises survives — and hands each object an
`Option<usize>` that becomes a `material` key on its primitive, or no key at all
when the element pinned nothing (D51's absence, not a stored grey). The colour is
read from the document inside this file rather than added to `ExportObject`,
because neither OBJ nor STL wants the field and `export/mod.rs` is not this row's
to widen. `crate/src/persist/export/gltf.rs#fn srgb_to_linear` is the IEC
61966-2-1 curve in f64, pinned at 0, the 0.04045 knee and 1 — the knee test also
asserts the two segments meet and that an `x^2.2` shortcut would be 3.6× too
dark. Alpha is scaled and never decoded. Two things the brief did not name and
the format forces: `metallicFactor` is written as `0` because glTF's default is
`1` and a metal with no environment renders near-black — the colour would be in
the file and invisible, which is the symptom the row exists to remove — and
`alphaMode: "BLEND"` appears only below `a = 255`, because the default `OPAQUE`
requires a viewer to *ignore* the alpha it can see written down. An uncoloured
document writes no `materials` key at all, since a defined-but-empty glTF array
is invalid. 1245 tests pass. **Left standing:** the sRGB transfer function is now
in the tree twice — `crate/src/geometry/objects.rs#fn srgb_bytes_to_linear` is
the f32 copy the render mirror uses, private to a module this row may not
edit — filed as `F4d`.

### F4d — one home for the sRGB decode (filed by `F4a`, 2026-08-09)

**Evidence.** The IEC 61966-2-1 transfer function is in the tree twice, as of
`F4a`: `crate/src/geometry/objects.rs#fn srgb_bytes_to_linear` decodes an
element's colour to the f32 the GPU multiplies, and
`crate/src/persist/export/gltf.rs#fn srgb_to_linear` decodes the same bytes to
the f64 a `baseColorFactor` carries. Same constants, same knee, same
alpha-is-not-decoded rule, written out twice — the first is private to a module
`F4a` did not own, which is *why* the second exists rather than an oversight.
The consequence is drift with a user-visible shape: correct one copy (or add a
colour space, or fix the knee) and the viewport and the export disagree about
the colour the user picked, which is the one comparison this conversion exists
to survive. `0.2c` and `TOOL-45` are the precedents for treating a
twice-written formula as a row rather than a comment.

**What done looks like.** One decode, called by both — and by the IFC
counterpart `IDEA-179` will need, which is the third consumer already on the
list. `crate/src/model/element.rs` is the suggested home, beside
`crate/src/model/element.rs#pub const fn color_override`, whose doc comment is
where the encoding is *defined* (D51: sRGB colour bytes, linear alpha); the
claimer may choose otherwise, with one hard constraint — **no new top-level
module**, because that means `crate/src/lib.rs`, which is closed until
`SETUP-3`. Keep both call sites' current types: the render mirror wants f32 and
the exporter f64, so the shared function is f64 and the mirror narrows at its
own boundary (invariant 2's habit, though colour is not geometry). The three
pinned points survive as tests wherever the function lands — 0, the 0.04045
knee where an `x^2.2` shortcut is 3.6× too dark, and 1 — and `gltf.rs`'s
material tests keep asserting the exported numbers, so the pin exists at both
ends.

**Must not.** Do not widen this into a `Color` type, a palette, or a resolution
order — that is Phase 7's layered appearance, and `element.rs` already records
that the resolved answer is a *different* function with a different name. Do not
change what any exporter writes: this row moves a function and deletes a copy,
and every colour in every output file is byte-identical afterwards. Do not touch
OBJ or STL (`F4a`'s "must not" stands: `.mtl` is a second file, and STL's colour
byte is a convention with several readings).

**Ordering.** Both dependencies are **file locks, not design ones**: `F1c` owns
`crate/src/persist` wholesale and `PERF-1` owns `crate/src/geometry`, so the dep
edges are what keep two agents out of one directory (`F4a`'s own dep on `F7` was
the same). Nothing about this row needs either piece of work, so if the user
wants the duplication closed sooner, reverse an edge rather than working around
it.

### F4b — F4's exporters reach the File menu (promoted from `IDEA-159` by user order, 2026-08-08) — done 2026-08-08

**Evidence.** `F4` shipped `export_glb`, `export_obj` and `export_stl` in
`crate/src/persist/export` — pure, tested, and with **no caller**: nothing in
`crate/src/wasm_api.rs` exports them, so no user can produce a file. `F4`'s own
brief deferred the hook to "a separate filing once `F2` exists"; `F2` exists.
The user placed this row **ahead of `4.1`** (small row before big row,
`IDEA-159` answered 2026-08-08); `4.1` and `F3` carry the dep edge, and the
`3.8`/`1.4` deps are the lint ordering for the files this row shares with
those two finished rows.

**What done looks like.** Three `wasm_bindgen` exports returning `Uint8Array`
(names in the JS convention, e.g. `exportGlb`), each one call per export —
invariant 6, no per-frame traffic. Refusals cross exactly as `F2`'s save does:
a thrown JS `Error` carrying the pure error's `Display` text (see
`wasm_api.rs`'s header for why not a D29 mirror), and a curved-edge refusal
surfaces per object, never as silent omission. Chrome: entries in
`FileMenu.svelte`; the bytes go through a `Destination` from `F2`'s
`DocumentFiles` — that interface exists precisely so a new producer needs no
new file plumbing (`F3`'s brief calls it the D12 room `F2` left; consuming it
is this row proving that room real). Suggested filenames derive from the
document name plus the format extension.

**Must not.** No new formats, no export options UI, no `RenderOrigin` in any
byte (`F4` already pins that; do not disturb it). Do not touch
`crate/src/persist` — the writers are done and owned by the `F5`–`F7` chain.
`IDEA-162`'s `Head::for_save` extraction is deliberately NOT folded in: it
wants a new file inside `crate/src/persist`, which drags this row into the
`F5` chain's ordering; it stays parked for a later `wasm_api.rs` row.

**D12 room.** Export-selected later passes ids into the same three entry
points; leave the internal gather step (document → element list) separable so
that arrives as a parameter, not a rewrite.

**What shipped (2026-08-08).** `crate/src/wasm_api.rs#exportGlb`, `#exportObj`
and `#exportStl`, each one call returning a `Uint8Array` — OBJ narrowed from
`String` to bytes on the way out, which is what lets the chrome hold **one**
destination path for all three instead of one per encoding. All three go
through `crate/src/wasm_api.rs#fn export`, a `&self` method taking the writer as a `fn`
pointer (`impl FnOnce` since `F5b`, 2026-08-09, so that a writer's *options*
ride the closure and this seam keeps deciding one thing): that is the D12 room
made real, since export-selected changes *what is
gathered* and so arrives beside `write` rather than as three rewrites. `&self`
is load-bearing — an export touches neither `Head`, nor the revision, nor
`App::saved`, because producing a `.stl` has not saved the drawing.

Chrome: `src/lib/aurora/state.svelte.ts#MODEL_EXPORTS` is one table carrying each format's
label, tooltip, picker filter and core call, and `FileMenu.svelte` is an
`{#each}` over it, so a button cannot offer a format nothing writes. (It read
`MESH_EXPORTS`, and its entry type `MeshExport`, until `F5b` renamed both on
2026-08-09: DXF is linework, so the table stopped being about meshes. Anchor
updated here rather than left to rot — the citation would otherwise resolve
against nothing.)
`DocumentFiles` gained `#exportDestination` beside `destination`, both over one
private `#choose`: the picking, the cancellation rule and the download fallback
stay in one place, and the **one** difference is that an export never becomes
`#handle`. That is not tidiness — remembering it would point the next silent
Save at the `.glb`, overwriting the exported mesh with document bytes under an
extension that then lies. The suggested name is `withExtension(fileName, …)`.
The fallback download does not `prompt` for a name where Save As does: there
the question is which existing file to become, here the answer is derived.

**Left standing, and it is user-visible.** The starter scene exports as
*nothing*. `crate/src/wasm_api.rs#fn add_solid` mints no `Element` (`Held::ByCaller`) and
`persist::export`'s walk is over `document.elements()`, so a freshly booted
Aurora lists three objects in the panel and writes an 84-byte STL. Not fixed
here: minting elements for the seed changes `clearObjects`, the undo rebase and
what a save contains, which is several times this row's size. Filed as `F4c`.

### F4c — the starter scene is in no document (filed by `F4b`, 2026-08-08) … done 2026-08-09

**Evidence.** `crate/src/wasm_api.rs#fn add_solid` — the shared body of
`addBox`, `addExtrusion` and `addPrism`, and therefore of
`crate/src/wasm_api.rs#pub fn seed` — pushes a `DocumentSolid` with
`held: Held::ByCaller` and mints **no** `Element`. Everything that reads the
*document* therefore cannot see the starter scene, and three consequences are
already measurable on a freshly booted tab:

1. **Every export is empty.** `persist::export`'s walk is over
   `document.elements()`, so `F4b`'s three buttons write an 84-byte STL and a
   node-less `.glb` while the panel lists three objects.
2. **A save does not round-trip it.** The three solids are in the topology and
   in the `TOPO` chunk, but nothing references them, so reopening the file runs
   `crate/src/wasm_api.rs#fn adopt_document_solids` over an empty element arena
   and draws nothing.
3. **The undo ring is rebased away** at every `add_*` call
   (`crate/src/wasm_api.rs#fn rebase_history`), which exists *because* these
   solids are held outside the document.

Deliberate when it was written — `crate/src/wasm_api.rs#fn clear_objects` says
the element-minting row had not landed yet — and stale now that it has: `3.7`
and `crate/src/command/tools/mint.rs#fn mint_extrusion` make a drawn object an
Authored `Element`, and the `add_*` boundary is the one path that still does
not.

**What done looks like.** The `add_*` boundary mints an `Element` the way a tool
does, so `Held::ByCaller` has no producers left and can go with it. Observable:
a booted tab exports three objects, and a save then load puts the starter scene
back. `rebase_history`'s two callers should be re-examined in the same breath —
if `add_*` becomes an ordinary document mutation, the ring's floor no longer
predates anything it holds, and the whole method may be deletable (check
`clearObjects` separately; that one is `2.3`'s `Delete`).

**Must not.** Do not change `persist::export`'s predicate to chase the drawn
list instead — "what is exported" is answered once, in
`crate/src/persist/export/mod.rs`, and pointing it at a render-side `Vec` would
put a second definition of "what is in this document" in the tree, which is the
defect and not the fix. Do not touch `crate/src/persist`. Do not fold in
`clearObjects`' undo semantics.

**Ordering.** The dep on `4.1` is a **file lock, not a design one** — both own
`crate/src/wasm_api.rs` and the lint rule wants every sharing pair ordered.
Nothing about this row needs the gumball, so if the user wants it first, reverse
that edge rather than working around it. `SETUP-3` gained the matching edge for
the same reason.

**D12 room.** The class the boundary mints is the open question, not this row's
to settle beyond a default: `mint.rs` picks by tool and the `add_*` names carry
no class at all. Take `ElementClass::Wall`/`Slab` as `runner.rs` already does
for the equivalent shapes, and leave the class as a parameter so a caller that
knows better can say so — adding an argument is backwards-compatible, changing
what an unqualified `addBox` means is not.

**Done note (2026-08-09, `substorm`).** Shipped by routing `add_solid` through
`crate/src/command/tools/mint.rs#fn mint_extrusion` — the tools' own minting
path, so class (D50), level and D49 placement are answered once. `Held` is
deleted; `DocumentSolid` carries an `ElementId` and the adoption scan is the
one producer of entries. The boundary takes a `History::push` (the primitive
that API documents for panel-committed changes) instead of rebasing, so the
measured undo-destruction is gone; `newDocument` re-founds the ring after
seeding so a fresh document still opens with nothing to undo. `ElementOptions`
is `add_solid`'s parameter — the D12 room the brief asked for. `rebase_history`
survives with one caller, `clearObjects`, whose undo semantics stay `2.5`/
`Delete`'s to decide.

### 2.5 — Delete/Hide/Show/SelAll/SelNone and typed Undo/Redo (filed by `F4c`'s session from the usability evaluation, 2026-08-09)

**Evidence.** `crate/src/model/element.rs#pub fn set_visible` and the `2.3a`
display mirror are built and tested, and `set_visible`'s only callers outside
`element.rs` tests are export tests. `crate/src/wasm_api.rs#fn command_registry`
registers six tools plus `ZoomExtents`, and the docstring above it still lists
`Delete`/`Hide`/`Show`/`SelAll` as future. The only removal the UI offers is
Toolbar Clear — every object, explicitly not undoable — so a user who drew
eleven walls and got one wrong has no path. Rhino users also *type* `Undo`;
only the chords work today.

**What done looks like.** The five selection/visibility commands and
`Undo`/`Redo` are registered names: typing `Delete` with a selection removes
that element (`crate/src/model/document.rs#pub fn remove_element` exists) and
its solid, undoably; `Hide`/`Show` flip `Element::set_visible`; `SelAll`/
`SelNone` drive the selection the gumball reads. Registry entries live in
`command_registry`, dispatch in `App::perform` or as tools — the claimer
decides, but note `App::perform`'s "no undo record" rule predates `F4c`, which
made `History::push` from the boundary the documented pattern for exactly this
(see `add_solid`): a `Delete` that changes the model must push.

**Must not.** Do not make Clear undoable in passing — that is this row's
decision to take *deliberately* (the old `2.3` note called it `Delete`'s), not
a side effect. Do not add a selection *model* (sets, shift-click): `App::selection`
is one object by design and `4.1` documents the additive path (`selectMore`).

**D12 room.** `SelAll` over a filter (class, level) arrives as arguments to an
existing command, not new commands — reserve nothing else.

### 2.5a — Toolbar Clear asks first (promoted from `IDEA-170`, 2026-08-09) done 2026-08-09

**Evidence.** `src/lib/components/Toolbar.svelte`'s Clear button is
`onclick={() => aurora.clear()}` — one un-confirmable click. `2.5` decided
Clear keeps its label's promise (`clear_objects` rebases the undo ring, so
Ctrl+Z cannot recover), and `F3`'s blur autosave then writes the emptied
model over the OPFS recovery copy (`src/lib/aurora/state.svelte.ts#autosaveNow`).
`IDEA-170`'s measured chain: a mis-click plus a tab switch permanently
destroys unsaved work with no path back — the autosave interaction is what
`2.5` did not weigh.

**What done looks like.** A confirmation between the click and
`aurora.clear()`: `window.confirm` is acceptable, a two-step armed button
equally so — claimer's call. Cancel leaves the model, the ring and the
autosave state exactly as they were; confirm behaves exactly as today's
Clear. Observable: no single pointer event reaches `clear()`.

**Must not.** Do not make Clear undoable — `2.5`'s brief records that as a
decision deliberately not taken in passing, and a confirm does not reopen
it. Do not touch `state.svelte.ts`, the autosave scheduler, or the recovery
semantics (`F3a`'s account stands). `Toolbar.svelte` only — and mind its own
comment that the row already fills a 1440 px window: add no button.

**D12 room.** A future in-app modal system replaces `window.confirm` at this
one call site; nothing else is reserved.

**Shipped (2026-08-09).** `globalThis.confirm`, in one named
`src/lib/components/Toolbar.svelte#function clearAll` the future modal
replaces whole — the
spelling `state.svelte.ts`'s own discard-unsaved-work prompt already uses, so
the chrome has one convention for "ask first" rather than two. The armed-button
option was declined in the file's comment: arming is a hidden mode on a row
with no width to relabel, and an accidental double-click lands its second click
in the armed state. The sentence names the count (`Delete all 14 objects? This
cannot be undone.`), which is what tells a mis-click from an intended wipe; the
tooltip now says it cannot be undone. Clear stays non-undoable.

### 2.6 — the ObjectPanel shows and sets the selection (filed by `F4c`'s session from the usability evaluation, 2026-08-09) — done 2026-08-09

**Evidence.** `crate/src/wasm_api.rs#pub fn selection` and `clearSelection`
were built "for a chrome that wants to show which row of the object panel is
current" — `src/lib/aurora/state.svelte.ts` calls neither, and
`src/lib/components/ObjectPanel.svelte` renders inert `<li>`s. The gumball is
the only selection feedback in the app.

**What done looks like.** The panel highlights the selected object's row and a
row click selects it. Highlight needs only the existing `selection()` read,
pulled after the pointer/command events that can change it (D1: pull, never
per-frame). Click-to-select needs a select-by-handle entry point on the wasm
surface (today only `App::select` exists, private, keyed by `ObjectId`) — add
the export beside `clearSelection`, taking the `ObjectHandle` the panel rows
already hold.

**Must not.** No per-frame polling; no second source of selection truth in the
chrome (the core's answer is the answer); no multi-select — that is `2.5`'s
D12 note's territory.

**Two things `4.3` left for this row** (2026-08-09), both in
`src/lib/aurora/state.svelte.ts`, which this row owns and `4.3` did not:

1. **`gumballDragEnd` must re-read the document now.** Its comment says
   "Deliberately no `#afterModelChange`: a drag moves what is drawn, not the
   document" — `4.3` made that false. A completed drag is a model edit, so the
   panel's extents and the dirty flag are both stale after one. The export
   answers `true` when it took an undo record and `false` when nothing changed
   (pointer never moved, nothing dragged, or the move was refused and logged),
   which is the gate: refresh on `true`, and fix the comment.
2. **A drag re-seats the selection to a new `ObjectId`.** `4.3` *replaces* the
   solid — the moved geometry is a new `SolidId`, so the adoption scan drops the
   old drawable and pushes a new one — and `App::end_gumball_drag` re-points
   `App::selection` at it. Any handle the panel is holding from before a drag is
   therefore dead, which is harmless (generational) but means the highlight must
   come from `selection()` *after* the drag ends, not from a value cached when
   the row was clicked.

**Shipped 2026-08-09.** The panel highlights and toggles the selection, and
both `4.3` seams above are closed. The pieces, for whoever builds on them:

- **The chrome's one copy is `state.svelte.ts`'s `selection` mirror**, written
  only by `refreshSelection()`, which `#afterModelChange` calls — so every
  path that can change the selection (click, typed command, undo, load, drag
  end) re-reads it, and the panel derives its highlight from the mirror's
  string key. `gumballDragEnd` now spends the boolean `4.3` shipped: `true`
  runs `#afterModelChange` (extents, dirty flag, re-seated selection),
  `false` re-reads nothing.
- **`selectObject` resolves by search, not construction.** The handle's pair
  is read back by `crate/src/wasm_api.rs#fn get_u32` (the reading mirror of
  `set_u32` — exact-`u32`-or-`None`, so a mangled handle selects nothing) and
  matched against live entries; `geometry/objects.rs`'s deliberate "no
  parts-to-id constructor" stance is untouched, because finding the entry *is*
  the liveness check a constructor would still owe.
- **What is selectable is what is drawn** — `App::select_all`'s rule, applied
  by `crate/src/wasm_api.rs#fn select_by_handle`: a hidden row's click clears,
  exactly like a viewport click on nothing. The panel does not yet *say* a row
  is hidden — that presentation seam is noted in `2.8`'s brief below.

### 3.10 — Toolbar buttons for the six drawing tools (filed by `F4c`'s session from the usability evaluation, 2026-08-09) — done 2026-08-09

**Evidence.** `src/lib/components/Toolbar.svelte` holds File/projection/
wireframe/views/Fit/Clear and not one drawing tool; the viewport hint line
names no command; autocomplete and Help are deferred Phase 1 items. A Rhino
user types `Line` and succeeds; a Revit or AutoCAD user staring at "Type a
command" has no way to learn `ExtrudeCrv` exists. The commands are already
typeable, so discovery is chrome-only work.

**What done looks like.** Six buttons (Line, Polyline, Rectangle, Circle, Box,
ExtrudeCrv) that submit their command names through the same path
`CommandLine.svelte` uses (`AuroraState`'s existing command input), disabled
while a command is running for the same reason the command line reports
mid-command state. No new wasm surface, no new command semantics — a button IS
typing the name.

**Must not.** Do not reimplement prompt logic in the toolbar; the session owns
modality. Do not add tool options to the buttons (`Class=`/`Level=` stay
typed) — that is a later inspector's job, not a toolbar's.

**Shipped as a second row, not a group in the header.** Six command names are
~400px of labels, and the existing header — File's seven buttons plus a file
name, projection, wireframe, four view presets, Fit, Clear — already fills a
1440px window; the buttons are `whitespace-nowrap` and `AppShell` clips its
overflow, so the crowded version loses `Clear` off the end silently on a
laptop. The tools therefore render as their own `data-slot="draw-toolbar"` row
inside `Toolbar.svelte`, which is also where the commands Phase 4+ registers
have room to land. The buttons are a `{command, title}` table, monospace like
the command line they feed, and disabled while `prompt.mode !== Idle`: mid-
command the core reads "Circle" as an *answer* to the pending prompt, and
cancelling first would be the toolbar deciding modality.

**Focus is deliberately not touched here.** After a click the command has
started but keyboard focus is still on the button, so a typed coordinate lands
nowhere and Escape does not cancel — both are `2.7`'s (global keys, focus
handle on the input), and a `getElementById` reach-in from this file would be
the second focus path that row exists to prevent.

### 1.6 — units reach the user (filed by `F4c`'s session from the usability evaluation, 2026-08-09) — done 2026-08-09

**Evidence.** `crate/src/model/unit.rs`'s `Document::set_display_unit` is
D8-correct and has no producer outside tests;
`src/lib/components/ObjectPanel.svelte` hardcodes the string "Metres"; and the
parser accepts only bare numbers read as metres. Invariant 5 holds and is not
in question — but a Revit user thinking in millimetres types `3500` and gets a
3.5 km wall, with no way to say otherwise and no way to change what the panel
reports.

**What done looks like.** Three reachable halves of one document fact:
suffixed distance input (`3500mm`, `3.5m`, `120cm`) converting to metres at
the parse boundary, pure and host-tested in `crate/src/command/parser.rs`; a
typed `Units` command that sets `Document::set_display_unit` (a document
property change — take the undo question seriously: the F4c precedent is
`History::push` for a non-tool change); and the panel formatting extents in
the document's unit instead of the hardcoded label. Verify the unit
round-trips a save (F1 encodes the `Document`; if it does not, that is a
defect to file, not to fix in this row).

**Must not.** Model space stays metres end to end — invariant 5 is not up for
negotiation, and the display unit is presentation plus input default, never
storage. No per-element or per-field units. Do not touch `crate/src/persist`.

**D12 room.** Imperial (feet-inches display, `'`/`"` suffixes) arrives as new
unit variants and parse-table entries, not as new architecture — name the
variant, add the format arm, done.

**Re-chained 2026-08-09, user-ordered (general evaluation pass).** This row's
old position — last, behind `2.6 <- 4.2/4.3 <- 2.4/F5b <- 3.9` — was
wasm_api.rs file-overlap accounting, not logic, and it parked the worst
first-contact defect at the end of the wave. Deps are now `2.5,1.0`, so it is
the chain's head; `3.9` follows it (via `F3a`). The `F3 + 1.6` waiver in
`tasks.tsv` records the state.svelte.ts ordering this re-chain retired.

**Shipped 2026-08-09.** The three halves, and one repair the registration
forced:

- **Suffixes are per-number, lengths only, additive only.**
  `crate/src/command/parser.rs#fn length_number` tries the plain read first,
  so every previously-accepted spelling (`inf` refusals included) means what
  it meant; the suffix path runs only on text that was an error. Serves
  coordinate components, polar distances and bare numbers; an angle refuses a
  suffix (`5<45mm` is a typo, not an input). Vocabulary is
  `crate/src/model/unit.rs#pub fn parse` exactly — `yd` stays refused, so
  accepting it later is additive (D12).
- **`Units` is a performed command that prompts.** `App::perform` recognises
  it *before* the finish every other performed command leads with
  (`crate/src/wasm_api.rs#fn ask_display_unit`), leaves the session in
  `AwaitingKeyword` on the session's own tested machinery, and
  `crate/src/wasm_api.rs#fn apply_display_unit` lands the keyword from
  `App::settle`'s new `Answered` arm — the runner passes an answer through
  untouched when no tool is active, which `runner.rs` documents as the
  contract for "whoever else is driving this session". Keywords are the six
  abbreviations (exact-match beats prefix, so `m` is `Metre` beside `mm`);
  Enter keeps the current unit; the `History::push` is gated on *changed*
  (`Hide`'s rule) so re-affirming costs no dead Ctrl+Z. Escape is the
  ordinary cancel.
- **The chrome mirrors, never caches.** `displayUnit()` / `displayUnitScale()`
  cross once per model change
  (`src/lib/aurora/state.svelte.ts#refreshDisplayUnit`, run before
  `refreshObjects` so extent strings format in the unit that is current, not
  the one before it); the scale is the dimension-1 factor and
  the chrome does no other unit arithmetic — the dev cards multiply typed
  lengths in, `extentText` divides stored lengths out.
- **`Undo` gained the exact alias `u`** — owed, not optional: `u` resolved
  `Undo` by unique prefix until `Units` was registered, and D12 forbids
  withdrawing an accepted input. `un` is honestly ambiguous now and the
  refusal lists both.

Round-trip and undo were verified against existing machinery, not rebuilt:
`crate/src/persist/tests.rs#fn wall_with_opening`'s fixture already carries
`Unit::Millimetre` through `decode(encode(s)) == s`, and
`crate/src/command/history.rs#fn undo_restores_every_field_not_just_the_elements`
already asserts the unit rides the snapshot.

**Left on the table, deliberately:** a bare `3500` still means metres whatever
the display unit, because reading it in the document's unit needs the session
(the resolving layer) to see a document fact — `session.rs` and the tools are
not this row's files. The parser header states the boundary; the follow-up row
filed by this session (`1.7`) owns the seam.

### 2.7 — global keys reach the app: Delete, Escape, focus-on-type (filed by `1.6`'s session from the usability evaluation, user-ordered 2026-08-09) — done 2026-08-10

**Evidence.** `src/lib/components/AppShell.svelte`'s global keydown handles
exactly Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z — so the Delete key does nothing in a
tool whose `Delete` command is registered, typed, undoable and tested (`2.5`),
and Escape is handled only inside
`src/lib/components/CommandLine.svelte#function onkeydown`, so with focus
anywhere else it neither cancels a running command nor deselects.
`crate/src/wasm_api.rs#pub fn clear_selection` calls itself "Escape's other
job" and has zero chrome callers. And nothing anywhere calls `focus()`: a
first launch swallows typing into `<body>` — the focus-on-type affordance
`CommandLine.svelte`'s header defers has had no row since `1.3` shipped
around it. Every CAD seat binds all three behaviours.

**What done looks like.** One global dispatch in AppShell: Delete routes
through the registered command (`aurora.commandInput("Delete")` — same path
as typing it, same refusal in `prompt.error`, no second delete path); Escape
through `cancelCommand` plus a new `state.svelte.ts` wrapper for the
caller-less `clearSelection()` — cancel when a command runs, deselect when
idle, Rhino's order; and a printable key at idle focuses the command input
with the keystroke landing in it (Rhino's type-to-command), which needs a
focus handle on the input, not new state. Keys must not fire while a text
input has focus (the command line owns its own Escape; Delete in a future
rename field must edit text, not objects).

**Must not.** No Rust: everything needed is on the wasm surface already. No
new chrome state — selection display stays `2.6`'s. `CommandLine.svelte` may
gain only the focus handle this needs; its in-field Escape stands.

**D12 room.** A future keymap table (Rhino aliases file) arrives as data over
this same dispatch point; binding more chords today is not the row.

**Folded 2026-08-09 (`IDEA-176`, triage pass).** While in `AppShell.svelte`:
the `onbeforeunload` comment's premise — "Since `F3` an autosave is a save,
so `modified` alone would go quiet the moment one is *encoded*" — flipped at
`F3a`, which made autosave encode read-only and leave `modified` up. The
guard (`modified || autosavePending`) is correct and stays; rewrite that one
paragraph to the F3a account (`modified` = differs from the user's file;
`autosavePending` = an encode/write to the recovery copy still in flight),
so the file stops telling its next editor the opposite of what the code
does.

**Widened 2026-08-10 (usability evaluation, user-ordered): Ctrl+S saves,
Ctrl+Shift+S saves-as.** The same AppShell handler explicitly returns for
every chord it does not bind "so an unrelated Ctrl+key still reaches the
browser" — and the browser's Ctrl+S is the *Save Page* dialog, over a CAD
app with a dirty document: it looks like a save and the `.aurora` file stays
stale. Bind Ctrl+S to `state.svelte.ts`'s existing save path and
Ctrl+Shift+S to its save-as path (the F2/F3 pickers; no new wasm surface),
`preventDefault()` on both, in the same dispatch as the rest of this row.
Unlike Delete/focus-on-type, the save chords fire even while a text input
has focus — every CAD seat saves from anywhere, and the browser dialog is
the alternative — while Ctrl+Z/Y keep their current focus behaviour (a
text field's own undo belongs to the field).

**Shipped 2026-08-10.** One dispatch in
`src/lib/components/AppShell.svelte#function onkeydown`,
two families split by one test — `isTextField` (inputs whose keys edit text,
the textarea, contenteditable; NOT checkboxes/buttons, so Delete after
clicking a toggle still deletes). Chords ignore it: Ctrl+S/Ctrl+Shift+S →
`saveDocument`/`saveDocumentAs` with an *unconditional* `preventDefault` (the
Save Page dialog is never right here, loading and recovery included — those
states swallow the chord), Ctrl+Z/Y unchanged. Bare keys respect it: Escape
cancels the running command, else clears selection — per press, which is
Rhino's order across two presses; `2.6` had already shipped the
`clearSelection` wrapper this brief asked for, so Escape spends it. Delete
fires only when no command runs (mid-command it would be a parse error in a
point prompt, not a delete) and routes through `commandInput("Delete")` —
same path as typing it, same refusal in `prompt.error`. Focus-on-type:
printable key (`key.length === 1`, not space — it would activate a focused
button — no modifiers, not `isComposing`) calls `CommandLine`'s exported
`focusInput()` (an `HTMLInputElement` ref via the ui `Input`'s `bind:ref`)
with **no `preventDefault`**: the browser inserting the character into the
now-focused input is the delivery. Deliberately not idle-gated, so typing a
coordinate mid-command with focus on the canvas also lands — Rhino's
type-to-command, which is the behaviour the brief names as the spec. The
`IDEA-176` fold landed: the `onbeforeunload` comment now states the F3a
account (`modified` = differs from the user's file; `autosavePending` = an
encoded autosave whose OPFS write is in flight). No Rust changed. Left for
a future keymap row (D12 room above): Backspace-as-Delete (the Mac laptop
key), Space-as-Enter, F8/held-key Ortho — the last is bounded by D61.

### 1.7 — bare numbers read in the display unit (seam left by `1.6`, 2026-08-09)

**Evidence.** `1.6` shipped suffix conversion in the lexer and stated the
boundary in `crate/src/command/parser.rs`'s header: a bare `3500` still means
metres whatever the document says, because reading it in the *display unit*
needs a document fact and the parser is stateless by contract. The panel now
reports millimetres while typed bare input stays metres — better than before
(the unit is at least visible), still a 1000x trap for the mm-thinking user
the row family exists for.

**What done looks like.** The session — the layer that already resolves the
three things the parser refuses to (`session.rs`'s module header) — resolves
the fourth: unsuffixed lengths scale by a display unit `wasm_api.rs` tells it
(`Session::set_display_unit`, called where the document changes: load, undo,
the `Units` arm). The parser must first learn to TAG suffixed input
(`ParsedInput::Number(3.5)` from `3500mm` is indistinguishable from a typed
`3.5` today, and scaling both double-converts the suffixed one) — a carried
`converted`/unit field, exhaustive-match fallout intended. Points, polar
distances and bare numbers scale; counts are the known casualty — decide and
record whether `Expect::Number` distinguishes lengths from counts.

**Must not.** Model space stays metres (invariant 5); the scale applies at
input resolution, never storage. `Session` gains a *told* unit, never a
`Document` reference — the split that keeps `session.rs` testable without a
model is load-bearing (its module header, "The session does not run
commands").

**D12 room.** Feet-inches composite input (`5'6"`) lands in the same tag —
the parser marks what it converted, the session scales only what it did not.

### 2.8 — element names reach the user (filed by `1.6`'s session from the usability evaluation, user-ordered 2026-08-09)

**Evidence.** `F0a` made `Element.name` the label's one source of truth;
`crate/src/wasm_api.rs#fn label_of` reads it and the glTF button's tooltip
promises "element names and IFC types"
(`src/lib/aurora/state.svelte.ts#element names`) — and no wasm export, panel
affordance or command can set a name, so only auto-labels ("Wall", "Slab")
can ever export, and `F6`'s IFC flagship ships with unnamed everything.

**What done looks like.** A rename affordance on the ObjectPanel row (2.6's
row UI is the natural host — double-click or a field, its call) backed by a
`setName`-shaped export: `ElementId` addressed via the existing object-handle
mapping, `Element::set_name`, `History::push` gated on *changed* (`1.6`'s
`apply_display_unit` is the third precedent), empty string clearing to
`None` so the class label returns. The panel and exports re-read
automatically — `label_of` is already live-sourced.

**Must not.** No second label store: `Element.name` stays the only truth
(F0a). No name-based identity anywhere — ids stay the reference (invariant
7). Level naming is *not* this row: storeys are `F6`'s gap and a rename UI
for levels needs level UI that does not exist.

**D12 room.** The same export shape serves the future properties panel
(`PropertySet` editing) — one set-by-element-id pattern, not a per-field API.

**Dep widened 2026-08-09 (usability evaluation, user-directed):** `4.5`
added, ordering this row behind the `F6b -> 2.9 -> 2.10 -> 4.5` tranche on
`wasm_api.rs` — the evaluation ranked IFC reachability, curve deletion,
selection feedback and copy above rename. Contention order only; nothing
here reads their work.

**A seam `2.6` leaves this row** (2026-08-09): the panel lists hidden
objects with no visual distinction, and since `2.6` a hidden row's click
*clears* the selection (drawn-only selectability, `App::select_all`'s rule)
— correct, but unexplained on screen. This row rebuilds the panel rows for
rename; give a hidden row a muted/"hidden" treatment in the same pass so
the clear reads as "not selectable" rather than as a broken click.

### F3a — autosave stops clearing the dirty flag (promotes `IDEA-168`, user-ordered 2026-08-09) — done 2026-08-09

**Evidence.** `crate/src/wasm_api.rs#fn save` is the boundary's only encoder
and unconditionally calls `crate/src/wasm_api.rs#fn mark_saved`; `F3`'s
autosave (`src/lib/aurora/state.svelte.ts`, `autosaveNow`) uses it, and its
own comment records the trade — "an autosave is a save … this row may not
change Rust". So the FileMenu dot and the `beforeunload` guard now mean "not
yet in any durable copy" rather than "differs from your file": a user who
opened `tower.aurora`, edited, and sees no dirty dot can close believing the
on-disk file is current when only OPFS is. Data-loss-shaped, on exactly the
file-based seat architects live in.

**What done looks like.** The boundary gains a read-only encode — same bytes,
no `mark_saved`, no head mutation (the revision bump is `save`'s; an autosave
that bumped `revision` would fork lineage semantics) — and `autosaveNow` calls
it. `isModified` then answers "differs from the last *explicit* save/load",
the dot reappears after an autosave-only session, and `beforeunload` warns
again. The `AutosaveScheduler`'s stand-down rules in
`src/lib/aurora/persistence.ts` are re-read against the new meaning of clean
(a document continuously dirty across autosaves must not re-arm the ceiling
forever — that is why the scheduler file is in this row's list).

**Must not.** Do not make autosave a second header-writing save path; do not
touch `crate/src/persist` (encode is already pure — the change is which
boundary caller marks saved); do not change recovery's "autosave newer than
explicit save" rule, which this row makes *more* often true, not differently
true.

**D12 room.** None claimed beyond `IDEA-168`'s own: a later "snapshot to
service" caller wants exactly this read-only encode, and it arrives as a new
caller of the same export.

**Shipped as `snapshotDocument(now_ms)`**, beside `saveDocument` and named for
what it produces rather than for autosave, which is the D12 room above taken
literally: the service snapshot arrives as a second caller. `App::save` and
`App::snapshot_bytes` now share `crate/src/wasm_api.rs#fn encode_as`, which
holds the nil-identity refusal and the one `encode` call, so the two cannot
drift into writing different files. The snapshot's bytes still carry a fresh
`modified` stamp and `next_feature` (`decode` refuses a counter that is not
past every feature id in the file), and deliberately **not** a bumped
`revision`: two byte strings under one revision number is the lineage fork the
brief rules out.

**The chrome needed a second flag, and that is the cost worth recording.**
`modified` was doing two jobs under `F3`: the dirty dot *and* P8's skip-write
("do not encode what is already in the store"). Once an autosave stops marking
saved it can only do the first, so `src/lib/aurora/state.svelte.ts` tracks
`#dirtySinceAutosave` beside it — raised in `#afterModelChange` and nowhere
else, so no mutation path has to remember it, and lowered only by an encode.
Not a second dirty bit (§5's ban): it answers a different question, and it is
derived from the core's `isModified()` rather than from a guess about which
calls mutate. Its one imprecision is stated in the file — an edit undone back
to the autosaved state costs one duplicate revision, never a wrong answer.

**`AutosaveScheduler.noteClean` became `noteSettled`** (`src/lib/aurora/
persistence.ts`), because "clean" and "nothing left to encode" stopped being
the same question the moment an autosave left the document dirty. The
re-arm-forever hazard the brief names is closed by construction rather than by
a rule: the timers are armed by *changes* only — `#afterModelChange`, and
`#whileBusy`'s re-arm, which now asks `#dirtySinceAutosave` rather than
`modified` — so a document nobody is editing encodes once and stops, and a
failed store write is retried by the next trigger rather than by a timer that
schedules itself.

**Left for another row.** `src/lib/components/AppShell.svelte#onbeforeunload`
is correct (it warns on `modified || autosavePending`) but its comment still
explains itself with "Since `F3` an autosave is a save" — a file this row does
not own; filed as `IDEA-176`. Recovering an autosave still opens *clean*,
because `loadDocument` marks saved for every adopt: the user's file is behind
the restored work with no dot to say so. That is the same family as this row
and needs a boundary call this row's brief does not authorise — filed as
`IDEA-177`.

### F3b — a recovered autosave adopts as MODIFIED (promoted from `IDEA-177`, 2026-08-09) — done 2026-08-09

**Evidence.** Every byte source funnels through `#adopt` in
`src/lib/aurora/state.svelte.ts`, which calls `loadDocument`;
`crate/src/wasm_api.rs#fn adopt_file` then calls `mark_saved`. Right for the
File-open picker — the on-disk file IS the just-loaded bytes. Wrong for
`#recoverFromStore`: the recovery offer exists precisely because the autosave
is NEWER than the last explicit save (`findRecovery`'s rule), yet the restored
document boots with no dirty dot and a quiet `beforeunload` — the exact
failure `F3a` closed for the live session, reproduced one boot later. The
function already records the half of it it could see: "Restored bytes carry
no writable handle; the next Save asks where to put them" — Save-as works,
but nothing tells the user a Save is owed. Drag-drop (the `#adopt({ name,
bytes })` call in the drop handler) is the secondary case: bytes with no
writable handle either.

**What done looks like.** A recovery-accepted document reports
`isModified() == true` from boot — dot up, `beforeunload` armed — until the
next explicit save. The boundary gains adopt-as-modified: an argument on
`loadDocument`, or a separate `markModified` export; decide and record which
(a new export needs a `src/` caller or `TOOL-53`'s reachability test fails —
the recovery branch IS that caller). `#adopt` takes a per-source flag;
`#recoverFromStore` passes modified; the picker path keeps adopting clean.
Decide the drag-drop source deliberately and record it: no-handle argues
modified, bytes-match-the-dropped-file argues clean — `F2`'s brief holds the
drop semantics.

**Must not.** Do not just skip `mark_saved`: `saved` would then baseline
against the PREVIOUS document's state, and `isModified` must read true for
the honest reason — there is no known-saved state to compare against — not by
diffing garbage; a flag beside the baseline is the likely shape. Do not touch
`#storageId`, the lock, or recovery's newest-wins rule (`IDEA-167`'s
territory, still open). Do not touch `crate/src/persist` or autosave
semantics — both stay `F3a`'s. Ordered ahead of `3.9` (dep edge there), so
the data-integrity fix does not queue behind a HiDPI radius.

**D12 room.** `IDEA-167`'s `documentId()` accessor lands beside this seam
later; keep the adopt path's signature change minimal so a second boundary
fact can cross without a rewrite. Nothing else claimed.

**Shipped as an argument, not a second export.** `loadDocument(bytes, adopt)`
takes a `crate/src/wasm_api.rs#pub enum Adopt` — `Saved` or `Modified` — and
hands it to `crate/src/wasm_api.rs#fn adopt_file`. The brief left the choice
open; the argument won because **adoption and the baseline it leaves are one
fact**, and a `markModified` export beside the load is two calls that can be
half made — a future byte source that loads and forgets the second call
reproduces this exact defect silently. It is an enum rather than a `bool` for
`SnapKind`'s reason: the call site reads `Adopt.Modified` rather than a
positional `true`, and a third arrival with its own answer (a template, an
import that opens untitled) is a variant rather than a second flag every
existing caller must pass. Not a D29 mirror — there is no pure declaration
behind it, because *which* of the two a byte source is is a fact about the
chrome's door, not about the document.

**The baseline became `Option<Snapshot>`, which is stronger than the flag the
brief expected.** `crate/src/wasm_api.rs#fn is_modified` is now
`self.saved.as_ref() != Some(&self.state)`: one comparison, no special case,
and `None` — "no saved state exists" — is unequal to every document, so a
recovered autosave reports modified from boot and keeps reporting it if the
user undoes back to the recovered state, which is correct because no file
holds it either way. A flag beside a retained baseline would have left the
*previous* document's snapshot in the field for any later reader that forgot
the flag; an absent baseline cannot be diffed against garbage at all. The next
explicit save puts a baseline back through `mark_saved`.

**The four byte sources, decided one by one** in
`src/lib/aurora/state.svelte.ts#adopt(picked: PickedFile, adopt: Adopt)`, which
now takes the answer as a required parameter so a new source cannot inherit a
claim nobody made for it:
the File-open picker and the boot `restore` hook adopt `Saved`;
`#recoverFromStore` adopts `Modified`. **Drag-drop adopts `Saved`**, which the
brief asked to be decided and recorded: the no-handle reading is a question
about where the next Save *goes*, and `#files.forget()` already answers it,
while `isModified` answers whether the document differs from the file it came
from — and for an untouched drop it does not. A dirty dot there would prompt
on close for a user who has lost nothing, which is how a close prompt stops
being read.

**No Rust test covers this, and cannot.** `App` lives in the
`#[cfg(target_arch = "wasm32")]` boundary module, where D40 bars a
`#[cfg(test)]` module — the same constraint `TOOL-50`/`TOOL-53` were built
around. What the host does check is that the export still has a chrome caller
(`crate/tests/registry_reachability.rs`), and the arity change is caught by
`svelte-check` against a freshly built `pkg/` — run in this session, 0 errors,
beside 1209 tests, clippy, fmt and the wasm32 check. **Nothing exercised the
browser**: that a recovered document shows the dot and arms `beforeunload` is
argued from `isModified`, not observed, and this repo has no runner that could
observe it.

### TOOL-62 — `MIRRORS` does not name every mirror (filed by `F5b`, 2026-08-09)

**Evidence.** `crate/tests/purity.rs#const MIRRORS` is documented as the
executable list of D29 mirrors — "**Adding one is adding a row here**" — and it
holds five. `crate/src/wasm_api.rs` has eight annotated types that mirror a pure
declaration one-for-one. Three are absent:

- `crate/src/wasm_api.rs#pub enum PromptKey`, mirroring
  `crate/src/command/session.rs#pub enum Key`, unlisted since `1.3` shipped the
  check — the module header of `purity.rs` even names `Key` as one of the three
  `1.3` mirrored, so the prose and the constant already disagree;
- `crate/src/wasm_api.rs#pub enum LayerPolicy` and
  `crate/src/wasm_api.rs#pub enum PlanCoordinates`, mirroring
  `crate/src/persist/export/dxf.rs#pub enum LayerPolicy` and
  `crate/src/persist/export/dxf.rs#pub enum PlanCoordinates`, added by `F5b`,
  which does not own `purity.rs`.

`crate/src/wasm_api.rs#pub enum GumballHandle` and
`crate/src/wasm_api.rs#pub enum Adopt` are **correctly** absent and say so in
their own doc comments — a composition over two pure enums, and a boundary-only
type with no pure declaration. Do not add them.

**What this costs.** Exactly what D29's bill describes: a **renamed** or
**reordered** variant is invisible. `PlanCoordinates` is the sharp case, because
its discriminants are the JS ABI and its two values are not interchangeable —
swapping `Local` and `Site` in Rust turns every DXF the menu writes into a
refusal on an ungeoreferenced document, or worse, silently exports site
coordinates where the user asked for local. The compiler sees none of it; the
exhaustive `From` matches catch only an *added* variant.

**What done looks like.** Three rows in `MIRRORS`, the count updated, and
`every_mirror_matches_the_pure_type_it_mirrors` green — it compares members
after `MIRROR_TYPE_RENAMES`, and all three keep their pure spellings, so no
rename line is owed. Check the header's prose list while you are there: it is
what made this gap findable.

**Must not.** No new `crate/tests` file (`SETUP-3`'s under D31), and do not
touch the file's other three checkers (`TOOL-12`'s invariant 1, `TOOL-23`'s f32
scan, `TOOL-29`'s D40 legs). Do not "fix" the drift check by deriving the list
from the source: the constant is deliberately literal text (D24's reason), and
the anti-vacuity assertion is what turns a stale entry into a failure.

**D12 room.** None claimed. If a *fourth* mirror lands before this row does, it
is a fourth line in the same list, not a redesign.

### TOOL-61 — agents retitle the opencode session at claim time (user-ordered 2026-08-09) — done 2026-08-09

**Evidence.** User order, given through the run-mode menu's custom answer on
2026-08-09: the session title opencode shows in the TUI's upper-right corner
should be set by the agent to the claimed task id plus a very short summary,
so a user running several agent windows can tell which agent holds which task
at a glance. Today the title is whatever opencode's hidden `title` agent
derives from the first message — for auto-triggered sessions that is always a
paraphrase of `.opencode/plugins/run-mode-menu.ts`'s one fixed trigger line,
so every window reads the same.

**What done looks like.** A `session_title` tool exists in TUI sessions (an
auto-discovered plugin, `.opencode/plugins/session-title.ts`, in
`session-exit.ts`'s exact shape): args `task` (optional board id) and
`summary` (a few words), composed as `<task>: <summary>`, truncated
defensively, written over the SDK — `client.session.update` with the session
id from `ToolContext.sessionID` and the `directory` query the way
`session-exit.ts` passes it for workspace resolution. A failed update returns
a plain failure string and logs via `client.app.log` (service
`session-title`); it never throws mid-claim. The task-coordination skill's
claim step names the tool right after a successful claim, guarded with "when
the tool is in your toolset" — headless runs, subagents and non-opencode
harnesses do not have it and skip the line. Config loads once at startup, so
the tool is live from the next opencode session, not the one that builds it.

**Must not.** No automatic rename from a bash hook parsing `task.sh claim`
output — the summary half is the agent's own words, and a false match on
`show`/`status` output would retitle sessions that claimed nothing. No menu
or run-mode text moves into the plugin (TOOL-59's boundary). No new npm
dependency: `@opencode-ai/plugin` pinned in `.opencode/package.json` is the
whole surface, per D22. The skill edit is one short instruction in the claim
step — the one-task rule, the id discipline and every other step stay
byte-identical.

### TOOL-59 — the evaluation pass gains an Innovation area (user-ordered 2026-08-09) — done 2026-08-09

**Evidence.** User order, given through the run-mode menu's custom answer on
2026-08-09: add an evaluation sub-routine for **Innovation**, where the agent
sits as an industry-leading architect of kernels for architectural 3D
modelling/rendering software (and the software around them) and returns
actionable ideas for making Aurora genuinely ground-breaking — each one
**substantial enough to warrant a task row or a roadmap entry**, never small
polish. The evaluation pass today has four fixed areas
(`.opencode/agent/evaluate.md#Area choice`, mirrored in
`.opencode/run-mode.md` and `.opencode/command/evaluate.md`), none of which is
forward-looking: all four judge what exists.

**What done looks like.** Both area menus (agent step 2, run-mode evaluation
flow) list `Innovation` as row 5; the `/evaluate` command's "four fixed rows"
wording follows; the agent gains an Innovation playbook in step 3 (what to
read, the chair to sit in, the size floor: task-row-or-roadmap material only,
three to six proposals argued beat a dozen sketches, D-numbers are prior art
that must be named when a closed decision is re-opened) and an
Innovation-specific report shape in step 4 (Findings become Proposals, each
carrying idea / competitor behaviour beaten / architectural fit incl. the
invariants and D12's named extension point / first shippable slice as a
ready-to-file row / cost incl. the dep rules); the agent frontmatter
description and run-mode's option-3 blurb name the new area; the
end-of-evaluation "Do now" rule says what Do-now means after an Innovation
pass (file accepted proposals as rows/roadmap entries — never build one in
that session). Config loads once at startup, so the area is live from the next
opencode session.

**Must not.** The evaluate agent stays read-only: proposals are text in the
report; filing them is a normal session's work under `task-proposal`, never
the evaluate agent's. No menu text moves into
`.opencode/plugins/run-mode-menu.ts` — the plugin injects only the trigger
message and stays menu-free by design. The Fable pin and the D22/no-new-deps
discipline are unchanged; an Innovation proposal that needs a dependency says
so and leaves the decision to the user. The area list stays open-ended (the
question tool's custom row), so a sixth area later is the same three-file
touch, not a schema change.

### TOOL-64 — the wasm surface splits into per-domain modules (user-ordered from the 2026-08-10 orchestration evaluation)

**Evidence.** 20 of the 26 not-done rows name `crate/src/wasm_api.rs` in their
`files:` column (measured 2026-08-10), so under D66's overlap rule the board's
whole frontier serializes into one ~15-deep chain: ~5 claimable rows today,
then 2. D62's migration targets 5–20 parallel agents; the contention defeating
that target is the *file*, not the logic — the export surface already falls
into distinct domains (document/file IO, command+tool plumbing,
selection/gumball, exporters, view/camera) that different rows edit for
different reasons.

**What done looks like.** `crate/src/wasm_api.rs` becomes per-domain modules
under `crate/src/wasm_api/` (the claimer names the exact partition —
document/commands/selection/export is the shape the evidence suggests), every
module still wasm-gated behind the unchanged `mod wasm_api` declaration; no
exported signature changes — this is code motion, and the chrome must not
notice. Downstream rows' `files:` columns are re-pointed at the module each
actually edits (the 18 chain rows from `1.8` through `3.12` — `TOOL-56` and
`PERF-1` included — while `SETUP-3`'s entry becomes the directory), with
`task.sh lint` green after the
re-point — finer ownership is the row's entire product. The two path-anchored
tests follow the layout and keep their teeth:
`crate/tests/registry_reachability.rs#const WASM_API_SRC` hardcodes the source
path, and `crate/tests/purity.rs#const BOUNDARY_MODULES` lists boundary
filenames — widen each to the new layout, never into a no-op.

**Must not.** `lib.rs` stays closed (`SETUP-3`'s alone): the split registers
through `wasm_api/mod.rs`, and the `#[cfg(target_arch = "wasm32")]` gate moves
nowhere. Do not move logic across the purity boundary — the pure-half
extraction is `TOOL-56`'s row, deliberately sequenced after the usability
tranche so the move carries finished producers, and the manifest split is
`SETUP-3`'s; this row must leave both exactly as findable as before. D29
mirrors stay in the wasm surface with `MIRRORS` intact (`TOOL-62` lands first
— hence the dep).

**Sequencing (why the deps point where they do).** `1.7` owns `wasm_api.rs`
and is claimable now — the split lands immediately behind it, and `1.8`
gained this row as a dep (edge added 2026-08-10) so the rest of the chain
orders behind the partition it will be re-pointed onto. `TOOL-62` edits
`purity.rs`'s mirror list and is claimable now — it lands before the file it
edits is restructured. `TOOL-53` (done) built the export-caller scan this row
must carry across the layout change.

**D12 room.** The named extensions are the ones already on the board:
`TOOL-56`'s shims-only end state and `SETUP-3`'s `aurora-wasm` crate both land
into per-domain files without a second re-partition, and D62's agent headcount
is only reachable over ownership this fine.

### TOOL-56 — split `wasm_api.rs`: the pure half moves out (filed from the 2026-08-09 general evaluation pass)

**Evidence.** `crate/src/wasm_api.rs` is ~3,700 lines and named by seven of
the eight rows in the current blocked chain — the chain *is* file contention,
not logic (measured in the 2026-08-09 evaluation). It is also the one module
no host runner compiles (D40), so its logic accumulates untested: `IDEA-162`
(save-head composition) and `IDEA-164` (`draw_curves`' closing side) both name
specific stranded lines. `2.1b` set the precedent and the destination pattern:
pure bookkeeping moved to `crate/src/geometry/objects.rs`, `scene.rs` kept the
GPU half, callers changed by zero lines.

**What done looks like.** `App`'s geometry-shaped pure logic — the overlay
producers (`crate/src/wasm_api.rs#fn rebuild_overlay` and the three `draw_*`
functions' math), the `DocumentSolid` sync/adoption bookkeeping, selection
resolution — lives in a host-compiled module under `crate/src/geometry`
(claimer names the file; `lib.rs` stays closed, so the module registers
through `geometry/mod.rs`), with `#[cfg(test)]` beside it and `IDEA-164`'s
closing-side rule pinned by a test. `wasm_api.rs` keeps `#[wasm_bindgen]`
shims, the `RefCell` plumbing, and everything that genuinely names the
DOM/GPU. Future wasm_api rows shrink their footprint accordingly.

**Must not.** Do not move persistence-shaped logic (`IDEA-162`'s head
composition) into `geometry/` — wrong layer; it stays put and its idea row
stays open until `crate/src/persist` is uncontended. Do not re-open `lib.rs`
(that is `SETUP-3`'s alone). Do not change any exported signature — this is a
move, and the chrome must not notice it. `SETUP-3`'s crate split is
complementary, not this row: it moves the *manifest* boundary; this row moves
*logic* across the existing one, and doing it first shrinks what SETUP-3 must
carry.

**D12 room.** The named extension is `PERF-1`: the skip-on-revision-stamp
logic lands in the moved producers, host-testable, instead of in the monolith.

**Dep widened 2026-08-09 (usability evaluation, user-directed):** `2.11`
added — the usability tranche (`F6b`, `2.9`, `2.10`, `4.5`, `2.8`, `2.11`)
lands on `wasm_api.rs` before this split so the move carries the finished
producers, and `F6b` no longer waits on `PERF-1`. Contention order only.

### PERF-1 — a revision stamp, so an idle frame stops paying O(model) (filed from the 2026-08-09 general evaluation pass)

**Evidence.** Three per-frame costs run whether or not anything changed, and
two of them name their own mitigation in writing:
`crate/src/wasm_api.rs#fn rebuild_overlay` rebuilds every overlay line each
frame and says "if that ever shows up in a profile, the answer is a revision
stamp on `Topology`"; the `TessCache` header in `crate/src/kernel/tess.rs`
records the same missing stamp; and `crate/src/renderer.rs` rewrites every
object's uniform block and issues one draw call per object per frame. At
today's tens of objects this is unmeasurable; at the roadmap's thousands of
objects the wireframe toggle alone is an O(triangles) CPU pass at 60 Hz. The
consequence of leaving it: the first big imported model is the profiler
session, under user-contact pressure.

**What done looks like.** `Topology` (in
`crate/src/kernel/topo/topology.rs`) carries a monotonically bumped revision;
`crate/src/kernel/tess.rs#pub fn invalidate`'s callers can then be driven by
it, the overlay rebuild skips when no producer's input changed (stamp, camera,
selection, hover, preview all unchanged), and the per-object uniform writes
skip for placements that did not move. **Measured before and after with a
~2k-object scene**, numbers in the session entry — a skip that saves nothing
measurable is complexity with no buyer, and the row's own evidence names the
scale at which it must pay.

**Must not.** No caching of overlay *lines* (the rebuild-from-scratch
composition rule in `rebuild_overlay`'s doc stands — the stamp decides
*whether* to rebuild, never *what*); no second copy of geometry; no stamp
consulted from JS (invariant 6 — the frame loop stays in Rust); the stamp is
not persisted (a save carries geometry, not cache state).

**D12 room.** A `Document` revision stamp for `adopt_document_solids` is the
same shape one level up; leave the field name room (`topology_revision`, not
`revision`) so the pair can coexist.

### TOOL-54 — `lint`'s mint landed-filter inverts at repo scale (filed from the 2026-08-09 orchestration evaluation) … done 2026-08-09

**Evidence.** The mint scan in `scripts/task.sh` decides "this reservation
landed" with `printf '%s\n' "$srcs" | grep -qE …` — directly under the comment
promising "doubt must stay silent rather than accuse a landed id". `grep -q`
exits at its first match and closes the pipe; `$srcs` measures ~1.1 MB (PLAN.md
alone is 11k+ lines), so `printf`'s subshell dies of SIGPIPE (rc 141), and
under `set -o pipefail` the `if` reads FALSE — a *filed* id is kept as an
unlanded reservation. Measured 2026-08-09: `TOOL-53`, filed two minutes after
its mint (commit 0279057), still printed under "unfiled reservation(s) from
today, mid-flight or about to burn". From the next UTC midnight the same
record trips the mint-stale branch and `lint` exits 1 in **every** session,
pasting a false accusation into every D18 queue block forever — mint records
are never deleted, so each future filed row adds one more. The selftest missed
it because its fixtures fit inside the 64 KB pipe buffer, where `printf`
completes before `grep` exits. Same latent shape in `row_owns_web_input`:
`( cd … && find … ) | grep -q .` silently skips the typecheck leg the moment
`find`'s output exceeds the buffer.

**What done looks like.** The landed check reads `$srcs` without a pipe — a
herestring (`grep -qE … <<< "$srcs"`) or equivalent — and `row_owns_web_input`
loses its `find | grep -q` the same way. A selftest case whose scanned sources
exceed 64 KB pins the failure: red against the piped form, green after. On
this tree, `lint` then lists no unfiled reservation for a filed id — TOOL-54
and TOOL-55 themselves are the live fixtures.

**Must not.** Do not weaken the asymmetry: an id genuinely absent from every
source (a truly burned number) must still be reported, today's behaviour. Do
not delete or hand-edit `.aurora/ids/` records to make the finding go away. Do
not touch the graph half of `lint` or the waiver machinery.

### TOOL-55 — `task.sh commit`: the finishing commit stops sweeping live claims (D59, promoted from `IDEA-163`; absorbs `IDEA-157`) — done 2026-08-09

**Evidence.** D59's: fe095c8 (F2) swept `1.4`'s half-written
`state.svelte.ts` to HEAD **8 minutes** after F2's `done`, both sessions fully
compliant — the window between marker and commit is built into the ending
ritual, because dependents unblock the instant the marker hits disk. Prose
cannot close it (D35 and D56 are the precedents for prose failing under load);
a helper can, at the only moment the pathspec exists.

**What done looks like.** `./scripts/task.sh commit <id> [<caller>] -m "<msg>"`
(exact surface decided in-row, recorded here): builds the pathspec from the
claim's `files:` list plus whichever of PLAN.md / SESSIONS.md / the TSVs
actually changed; checks every **source** path against other live claims'
`files` and refuses — or drops and reports; decide and record which, D53's
refuse precedent applies — any path a live foreign claim holds; runs the D56
`git add` of exactly `.aurora/done/<id>`; writes a `finished-by:` line into
the marker when the resolved caller's stem differs from the lock owner's
(`IDEA-157`); then `git commit -m … -- <paths>`. Selftest: the refusal fires
on a live foreign claim's source file, does not fire on your own files or the
shared docs, the marker gets staged, `finished-by:` appears on a takeover and
only then. AGENTS.md's "Commit your work" section is rewritten to name the
helper as the recipe — this row owns AGENTS.md for exactly that edit.

**Must not.** The shared docs stay committed whole under D45's name-the-sweep
duty — the refusal is for source files only. No `git add` beyond the marker
(D54/D56 stand); the helper runs nothing `opencode.json` does not already
allow (`git add`, `git commit`). No push/amend/rebase. No commit lock — D54
already rejected serialising the window (its option (b)).

**Decided in-row (2026-08-09): DROP AND REPORT, not refuse.** D59 left the
choice here and named D53's refuse precedent; the invariant D56 protects
settles it the other way. A whole-commit refusal would leave `.aurora/done/<id>`
uncommitted — the board's ground truth, so finished work reads as claimable in
every clone — and would send the agent back to hand-rolling the command this
row replaces, which is the mechanism D59 rejected as option (a). D53's
precedent is about a *durable record naming nobody*; here the durable damage is
publishing a neighbour's half-written file, and dropping the path prevents that
just as completely while the marker, the session log and the rest of the claim
still land. The cost is the one D59 named at decision time and is now printed
at the moment it applies: a `HELD BACK` block naming the path, the live claim
and its owner, and telling the agent to name it in the session report.

Two seams the implementation found and did not widen. **Untracked paths are
dropped too**: `git commit -- <path>` fails outright on a path git has never
seen (measured), so a row that CREATES a file — `TOOL-53`'s new test file is
the next one — would otherwise strand the marker and the session log with it.
They are reported in a `NOT COMMITTED` block, because staging them is exactly
the `git add` the Must-not above forbids; `TOOL-58` proposes the extension.
**The shared docs are exempt from the drop by id, not by convention**: a row
may own one (`RECUR-*` owns `.aurora/ideas.tsv`), and dropping it would hold
every session's idea-capture hostage to a live claim.

**D12 room.** The session log's parallel-agent ceiling (one shared working
tree; worktrees break `.aurora/claims/`) is recorded under "Parallel
development" — if worktrees or a commit-at-done reordering ever land, they
land inside this one command without retraining any agent.

**Fixed first, in the same row — the id lookup matched the wrong row**
(measured by `3.10`'s session, 2026-08-09; folded into this brief before the
work started). `scripts/task.sh#field()` and `scripts/task.sh#exists()`
selected with awk `$1 == id`, where **both** sides are *strnum*, so awk
compared them NUMERICALLY: `"3.1" == "3.10"` is true, and every purely numeric
id whose neighbour differs by a trailing zero collides (`1.1`/`1.10`,
`2.1`/`2.10` arrive as the phases fill). Measured effect: `claim 3.10` printed
`3.1`'s title, wave, deps and **files** interleaved with `3.10`'s, i.e. it told
an agent it owned `crate/src/command/constraint.rs`. This row could not ship
without it — `commit <id>` derives its pathspec from exactly this lookup, so
`commit 3.10` would have named a *different* task's source files and committed
whatever a neighbour had dirty in them, which is the sweep D59 exists to stop.
Both comparisons are now `$1 "" == id ""`, and so is the cycle check's
`dep == id`, which read `3.10 depends on 3.1` as a self-dependency. Covered by
an id-lookup fixture box in `scripts/task_selftest.sh` carrying `2.1`, `3.1`
and `3.10`: `show`/`claim` must print only the asked-for row's file, `2.10`
must be an unknown task although `2.1` exists, and the dep must not read as a
cycle.

### TOOL-60 — `done` stops gating on the live queue, and the landed filter reads rows (promoted from `IDEA-178` and `IDEA-180`, 2026-08-09) — done 2026-08-09

**Evidence.** Two couplings, one consequence, both measured finishing
`TOOL-55` (2026-08-09: its `done` was refused twice for queue state it did
not own). (1) `scripts/task_selftest.sh` asserts the LIVE coordination files
pass: its "the real board must pass" section copies `.aurora/tasks.tsv` into
the lintbox, and "the real .aurora/ideas.tsv must pass" copies the queue, the
archive, `.aurora/ids` and `PLAN.md` — and `done` runs the selftest for every
row owning a `scripts/*.sh` (`TOOL-11`), so a neighbour's same-day mint or a
freshly burned id refuses an UNRELATED completion. The section has already
been patched once for exactly this shape (`TOOL-55` brought `.aurora/ids`
across after a same-day reservation went false-red; the selftest's own
comment names the id at the copy site); the coupling is the defect, not the
missing directory. CI lints the real board and queue as its own named step
(D41), so the selftest's copy is the redundant half. (2)
`scripts/task.sh#scan_filed_sources` feeds `lint`'s landed filter, which
counts ANY token mention as a filing: a reserved-but-unfiled id flips from
the pending listing to a false `idea-gap` FINDING the moment `PLAN.md` prose
names it (measured 2026-08-09 on `IDEA-178`'s own filing), and a genuinely
burned id is silently forgiven by one passing reference. It fired AGAIN
while this brief was being written: the first draft named today's live
reservation, and that one prose token flipped it to a false `idea-gap`
finding until the token was removed — the filter cannot be prose-proofed,
which is the point. The comment above `scan_filed_sources` already states
the asymmetry: over-counting is CORRECT for `mint`'s floor and wrong for the
landed check.

**What done looks like.** (1) The two real-file sections leave
`task_selftest.sh`; fixture coverage stays, and CI's own step keeps the
real-file gate — after this row, a queue defect raised by another session
cannot red a finishing `done`, because the selftest asserts `task.sh`'s
BEHAVIOUR, never the repo's current data. (2) `lint`'s landed filter — only
it; `next_free_number` and `scan_id_sources` keep over-counting on purpose —
anchors on rows: the first field of a TSV line in tasks/ideas/archive, or a
`.aurora/done/<id>` marker name. Prose neither lands an id nor forgives a
burn. One selftest box per direction: a reserved id named only in fixture
prose stays a pending reservation, and a fixture burn with no waiver is
reported. Expect previously-forgiven real burns to surface at the first live
run — waiving them with the recorded syntax is the filter working, not a
regression.

**Must not.** Do not weaken the waiver-accounting property (listed ==
declared == counted) — re-home those assertions onto fixtures rather than
delete them. Do not touch `mint`'s floor: reissuing a number is the defect
`TOOL-52` ended, and burning one is free. Do not edit the live `.aurora` data
files from this row. `TOOL-58` is ordered behind this row so its claimer
never meets the refusal its brief warns about; if the refusal still fires
after this row, that is a regression here, not queue state to wait out.

### TOOL-63 — a directory pathspec is dropped whole (filed by `F4a`, 2026-08-09) … done 2026-08-09

**Evidence.** Measured in this tree, with a commit to point at. `F7`'s claim
owned exactly one path, the directory `crate/src/persist`. Its finishing
`task.sh commit` ran at 18:46:45Z while `F4a`'s claim — live since 18:46:09Z —
held `crate/src/persist/export/gltf.rs`, one file *inside* it.
`scripts/task.sh#claim_owning_path` tests ownership with
`scripts/task.sh#shared_files`, which is containment in both directions, so the
whole entry was withheld and commit `ba2439c` carries four paths: the marker,
both TSV/doc files, and nothing of the crate. `crate/src/persist/mod.rs` and the
entire new `crate/src/persist/import/` — the row's whole deliverable, an
importer and its tests — were still uncommitted hours later, while
`.aurora/done/F7` says the row shipped and `F7a`/`F1c` read as unblocked against
code that is not at HEAD. D59 anticipated "an attribution smear, not a lost
change" for a *file*; at directory granularity the same rule loses a feature,
and the session that lost it had no way to know (the report names the held path,
which was a file it had never edited).

**What done looks like.** The drop is per **path**, not per `files:` **entry**: a
directory entry expands to the paths under it that the commit would name anyway,
and only those a live foreign claim holds are withheld. Run against this
session, `F7` commits `mod.rs` and `import/` and reports `export/gltf.rs` as
held. D59's protection is unchanged in both directions — nothing a live claim
holds is ever staged, named directly or contained — and the report still names
what was withheld, since that is what makes the smear traceable.
`scripts/task_selftest.sh` gains the case that measured this: a row owning a
directory, a live foreign claim owning one file inside it, and a third file under
the directory that MUST land.

**Must not.** Do not stage anything outside the finishing claim's own column, do
not reach for `-A` / `.` / `-u` or a bare `git commit`, and do not reopen D54's
index races. Do not answer it by *refusing* the commit when every path under a
directory is held: that strands the done marker, which is the failure the helper
exists to prevent (`TOOL-58`'s citations rider makes the same argument). And do
not answer it by narrowing rows' `files:` columns to individual files — a
directory column is how the `crate/src/persist` chain, `crate/src/geometry` and
`crate/src/model` rows are all written, and `lint`'s overlap rule depends on
that containment.

**Urgency.** `F1c` is available now and owns `crate/src/persist` wholesale, with
`F4d` holding one file inside it; `TOOL-56` and `PERF-1` own `crate/src/geometry`
beside several file-level rows. The next directory-owning row that finishes
beside any live claim inside its tree loses its source the same way. Separately
and by hand: `F7`'s uncommitted source needs committing by someone who can still
tell it apart from their own work.

**While you are in the file** (measured by this same session, minutes earlier):
`done`'s neighbour-attribution reads the blamed files, and a *test* file is in
nobody's live claim even when the failure is entirely a neighbour's.
`F4a`'s first `done` failed `crate/tests/registry_reachability.rs` because `F5b`,
live in `crate/src/wasm_api.rs`, had just added the `exportDxf` export and had
not yet written its chrome caller — the gate working exactly as designed. But
the file the panic names is owned by `TOOL-50` (done), so
`scripts/task.sh#foreign_breakage` returns nothing, `done` exits **1** rather
than 4, and the documented recovery — `done --wait`, which loops only while
`foreign` is non-empty — returns immediately. What is left in front of the agent
is `--force`, whose marker means an overridden red gate forever. The fix is not
to trust test paths: it is that a leg failing only in a file NO live claim holds
should say so distinctly from "your own work is red", and should offer the wait
rather than the override. `scripts/task_selftest.sh` can build the case from the
existing fixtures — a red leg naming a file outside every live claim's column.

### TOOL-58 — `task.sh commit` and the file your task CREATED (filed by `TOOL-55`'s session, 2026-08-09) — done 2026-08-09

**Evidence.** Measured while building `TOOL-55`: `git commit -- <path>` fails
outright — `error: pathspec ... did not match any file(s) known to git`, exit 1,
nothing committed — when any named path is untracked. The helper therefore
filters untracked paths out of the pathspec and prints a `NOT COMMITTED` block,
because staging them is the one thing D56 scoped to the marker alone. The
consequence is not hypothetical: `TOOL-53`, available on the board right now,
creates `crate/tests/registry_reachability.rs`, and its finishing session will
be told its whole task is absent from HEAD. The same gap exists in the prose
recipe D54/D56 left behind — this row makes it visible rather than new.

**What done looks like.** A decision, recorded here, between: (a) widen D56's
exception to a path the finishing claim's own `files:` column names, which is
new, content-final, unique to the task, and already refused when a live foreign
claim holds it — the four properties D56 gave for the marker; (b) leave the
staging rule alone and make the report actionable instead (name the exact
two-command remedy, and say who is allowed to run it); (c) something else the
claimer argues for. Whichever wins, `scripts/task_selftest.sh` gains a case for
a row that owns a path git has never seen — the `N` row in the commit box is
already that fixture — and `AGENTS.md`'s "Commit your work" bullet on untracked
files says the same thing as the code.

**Must not.** Do not reach for `git add -A`, `.`, `-u` or a bare `git commit`;
D54's index races are not reopened by this row. Do not stage a path outside the
finishing claim's own `files:` list, and do not stage one a live foreign claim
holds — that is D59's whole point, and `TOOL-55` already computes the answer.
Anything wider than (a) needs a decision-log row, not a helper flag.

**While you are in the file** (found by `TOOL-55`'s own session, which then hit
it committing): the `SHARED DOCS committed WHOLE` caution keys on LIVE claims,
so the neighbour it most needs to name is invisible to it — an agent who has
just run `done` holds no lock, and their doc edits sit uncommitted for minutes
(fe095c8: eight of them). Measured 2026-08-09: `TOOL-55` committed `PLAN.md`,
`SESSIONS.md` and both TSVs carrying `F6`'s entries with no warning printed,
because `F6`'s claim had ended. An untracked `.aurora/done/<id>` for another
row is the available signal, and `git status --porcelain -- .aurora/done` is
the whole query.

**Third rider, from the 2026-08-09 triage pass (`IDEA-181`, rejected as
too-small; this paragraph is its fix):** `done`'s citations leg runs BEFORE
the finishing session writes its `PLAN.md` section — the ritual is
done-then-write-up — so a citation added in the write-up is first checked by
the NEXT session's gate, which goes red for a line it did not write and
cannot attribute (measured 2026-08-09 TWICE: `F6`'s post-done anchor into
`crate/src/persist/export/ifc.rs` failed `TOOL-59`'s verify — one token, one
wasted cycle — and the triage pass that wrote this rider then found a dead
`2.5a` anchor from the previous day's claimless pass, which runs no gate at
all, so the token sat unchecked until the next by-hand run). Since `commit`
already commits `PLAN.md`
whole, re-run the cheap citations leg inside `commit` when `PLAN.md` is in
the pathspec, and WARN rather than refuse on a finding — a refused commit
strands the done marker, which is the exact failure D59's helper exists to
avoid; the point is that the author sees the broken anchor while the section
is still theirs, not that the commit becomes a second gate. A selftest box:
a commit whose `PLAN.md` carries a dead anchor still lands and says so.

**Second while-you-are-in-there, from the 2026-08-09 triage pass
(`IDEA-178` — promoted since into `TOOL-60`, which this row now follows):**
your own `done` runs `scripts/task_selftest.sh`, which asserted the LIVE
`.aurora/ideas.tsv` lints clean — so a neighbour's same-day mint reservation
or a freshly burned id refused an unrelated completion (measured twice
finishing `TOOL-55`, 2026-08-09). `TOOL-60` owns that defect and is a dep of
this row, so by the time this row is claimable the refusal should be
impossible; if you still see it, that is a `TOOL-60` regression to report,
not queue state to wait out. Either way: do not edit `ideas.tsv` to get
through, and do not widen this row to fix the selftest.

**DECIDED (a), and the scope is CONTAINMENT** (`nightglow.20260809-173401-6c7`,
2026-08-09; an agent's call under the delegation this row's "(c) something else
the claimer argues for" grants, which is D36's precedent for recording one).
`commit` now runs a second `git add`, over untracked paths at or under the
finishing claim's own `files:` column and nothing else — implemented in
`scripts/task.sh#D56's exception as TOOL-58 widened it`, reported by name in a
`NEW FILES` block. (b) — keep the rule and make the report actionable — was
refused because the remedy it would have to print is a bare `git add` of a path
outside any pathspec discipline, typed by hand by the one agent in the ritual
who has already been told twice not to hand-roll git; the report would be
teaching the exception rather than taking it, and D59's own argument against
prose-that-names-the-correct-behaviour applies unchanged.

**Why the four properties transfer, checked one at a time rather than asserted.**
*New* — untracked by definition. *Content-final* — the row is `done` before
`commit` runs, and the pathspec commit reads the working tree anyway, so a
staged-new path is no less final than a tracked one in the same commit.
*Unique to the task* — `lint` orders every pair of co-declaring rows by a
dependency path, so two live claims cannot own one path. *Already refused under
a live foreign claim* — the D59 filter runs FIRST, before the untracked scan, so
a new file under a held path is dropped with that path; the selftest pins that
ordering. And D54's index races cannot reach it for D56's own reason: a pathspec
commit reads the working tree for exactly the paths it names and ignores every
other index entry, so nothing staged here can be swept into a neighbour's commit
— sweeping still requires the bare `git commit` that stays banned.

**Containment rather than exact-name matching, decided on live evidence, not
symmetry.** A `files:` column names directories as readily as files, and every
other ownership question in the script already resolves by containment
(`scripts/task.sh#owned_shell_scripts`, `shared_files`, `lint`'s overlap check).
An exact-name rule would have been the narrower reading, and it fails on the
case in the tree while this was being written: `F7` owns `crate/src/persist` and
has created `crate/src/persist/import/mod.rs`, untracked right now — a row
cannot pre-declare files it has not written yet, so an exact-name rule leaves
the whole new module out of HEAD and reports it as though the agent had erred.
The cost is accepted and named: a scratch file left under an owned directory
reaches HEAD too. That is why the staged set is printed by name, and why
`AGENTS.md` says to read it — `untracked_under` gained
`--untracked-files=all` so the report lists files rather than collapsing to
`dir/`, which is the difference between "read this list" and "a directory
appeared".

**A failure to stage is a warning, never a refusal.** The marker's `git add`
refuses the whole commit because a marker that never lands leaves finished work
reading as claimable in every clone; a source file is not that, so an add that
fails (permissions, a filesystem error) drops those paths, keeps the `NOT
COMMITTED` block — now meaning "the add failed, read its output" rather than
"the rule is narrow" — and lets the commit land. Pinned by a selftest case that
chmods a new file unreadable, and skipped rather than inverted when the runner
can read it anyway (root, or a filesystem ignoring the mode bits).

**Both riders shipped with it.** `scripts/task.sh#recent_finishers` reads the
untracked `.aurora/done/<id>` markers, so the `SHARED DOCS committed WHOLE`
caution now names the neighbour whose lock is already gone — the window
`TOOL-55` swept `F6`'s four files in, silently — labelled `done, NOT yet
committed` beside the live claims. And `commit` re-runs the citations leg
whenever `PLAN.md` is in the pathspec, warning AFTER the commit has landed:
`done` runs that leg before the section exists, so the anchor an agent writes in
its own write-up is otherwise first seen by the next session's gate. It never
refuses, because a refusal here strands the marker.

**What the next agent should know.** The selftest's commit box carries a
fixture `scripts/check_citations.sh` (a switch on `.citations-fail`, not the
real checker), three new rows — `DIR`, `U`, `P` — and a case with no live claim
at all for the finisher warning. All four behaviours were re-verified against
deliberately broken copies of `task.sh`: dropping the widened add, the
finishers list, the citations re-run and `--untracked-files=all` each turns the
suite red, and only the cases that name that behaviour.

### TOOL-53 — the wasm surface gains TOOL-50's reachability guard (filed by `F4c`'s session from the usability evaluation, 2026-08-09) — done 2026-08-09

**Evidence.** `TOOL-50` guards exactly one seam — every `impl Tool` is
registered in `command_registry` — and the repo's measured recurring failure
now lives one seam further out: a shipped wasm export with zero chrome
callers. Counted dark at the 2026-08-09 evaluation: `selection()` /
`clearSelection` (built for the panel, never called), the four gumball drag
entry points (`4.2`), `export_dxf` (no binding at all, `F5b`), `set_visible`
(no command, `2.5`) — after `1.4` (wireframe, console-only for a day) and
`IDEA-150` (Box/ExtrudeCrv unreachable on a green board) already made the
pattern a named one.

**What done looks like.** A source-scan test in
`crate/tests/registry_reachability.rs`, in `TOOL-50`/`TOOL-18`'s host-test
shape: extract every exported name from `crate/src/wasm_api.rs` (`js_name =`
plus exported `pub fn` idents), assert each appears somewhere under `src/`,
and carry an explicit allowlist with a one-line reason per entry (`seed` is
exported for callers beyond the chrome by `D44`, e.g.). The failure message
names the dark export and points at the allowlist, so landing core-first stays
legal — the allowlist entry is the declaration that it is deliberate.

**Must not.** No bindgen or build-step introspection — a text scan is the
pattern and it keeps the test on the host. Do not edit `wasm_api.rs` or
`src/` from this row; it owns the test file alone. It is not a style gate:
one caller anywhere in `src/` satisfies it.

### 3.9 — snap capture is device px on a screen-px convention (promoted from `IDEA-145`, 2026-08-08) — done 2026-08-09

**Evidence.** `crate/src/snap.rs#DEFAULT_RADIUS_PX` is `10.0`, documented "in
device pixels", and the pointer genuinely arrives in that space:
`src/lib/components/Viewport.svelte` multiplies `clientX/Y` by
`window.devicePixelRatio` before `pointerMove`, and sizes the canvas by the same
factor before `crate/src/wasm_api.rs#fn resize`. So on a 2x display the capture
area is 5 CSS px — half the ~10-screen-px feel Rhino tunes this against — and on
a 1x display nothing is wrong, which is why it survived. The constant was
decided when nothing called it; since `3.4`/`3.7` every drawn point snaps, so
this is a drawing-accuracy defect on every HiDPI screen. Same family:
`crate/src/wasm_api.rs#SNAP_MARKER_HALF_PX` (6.0 device px), so the marker
*glyph* shrinks identically.

**What done looks like.** The device-pixel ratio crosses the boundary once —
extend `fn resize` with a `dpr` argument or add a sibling setter; decide and
record which — and the snap radius and marker half-width become screen-px
constants scaled by it. `crate/src/command/acquire.rs` holds the `Snapper`, and
`Snapper::with_radius_px` already exists, so the scaling itself is pure and
host-testable: pin radius-at-dpr-2 with a test, and pin that dpr 1.0 changes
nothing (the regression guard). One trap:
`crate/src/command/acquire.rs#fn set_snap_kinds` rebuilds the `Snapper` from
scratch, so a stored ratio must survive a kinds toggle — that trap is why this
is not a one-liner.

**Must not.** Do not convert the pointer or viewport to CSS px:
`crate/src/camera.rs#pixels_per_metre_at`, NDC math and the renderer are all
sized in device px and agree today — the defect is the radius's *unit*, not the
coordinate space. Do not touch `src/lib/aurora/state.svelte.ts` (not owned).
Snap *ranking* thresholds that are fractions of the radius scale with it for
free; do not introduce a second scaled constant.

**D12 room.** Rhino exposes a user-configurable snap radius; keep the screen-px
radius one stored value with a default so a settings row later changes a source,
not call sites.

**Deps re-chained 2026-08-09 (user-ordered, general evaluation pass):** `2.5`
became `F3a` — this row now follows `2.5 -> 1.6 -> F3a`, because the chain
order was wasm_api.rs overlap accounting and the user moved units (`1.6`) and
the dirty-flag fix (`F3a`) ahead of it. Nothing about this row's content
changed.

**Resolution (done 2026-08-09).** The ratio crosses as **neither** of the two
offered forms: `Aurora::resize` (and `App` construction, because the chrome's
boot-time `resize` calls are dropped while its handle is still null) reads
`window.devicePixelRatio` itself via `web_sys` — the one file allowed to name
the DOM. Both offered forms fail file ownership, which this row's own "must
not" imposed: a third `resize` argument breaks the two-argument wrapper in
`state.svelte.ts` (not owned; `undefined` crosses as NaN), and a sibling
setter would ship with no `src/` caller, which `TOOL-53`'s dark-export test
refuses. Scaling lives in `Acquire` (host-tested): one stored screen-px radius
(`snap_radius_screen_px`, the D12 room) times a validated ratio, one
`scaled_snapper` rebuild site shared by `set_snap_kinds` and
`set_device_pixel_ratio`, so the ratio survives the kinds-toggle trap — pinned
by five tests including radius-at-dpr-2, the dpr-1 identity, and the
15-device-px miss-then-hit behavioural case. `SNAP_MARKER_HALF_PX` is now
screen px scaled at the draw site by `acquire.device_pixel_ratio()`.
`Viewport.svelte` re-arms its `matchMedia` dpr listener after each change (the
old pinned query fired once and went stale) and lets a pure-dpr change through
its size early-return so `resize` re-reads the ratio. The gumball's
`GUMBALL_MARKER_HALF_PX` / `DEFAULT_PICK_RADIUS_PX` stay device px — same
family, out of this row's scope — filed as `4.4`.

### 4.4 — the gumball's pixel constants are still device px (filed by `3.9`'s session, 2026-08-09) — done 2026-08-09

**Evidence.** `3.9` scaled the *snap* radius and marker by the device pixel
ratio and named this family in its brief. The gumball's two constants did not
move: `crate/src/wasm_api.rs#fn gumball_hit_test` passes
`crate/src/gumball.rs#DEFAULT_PICK_RADIUS_PX` (10.0) into `Gumball::hit_test`
unscaled, and the widget draw converts
`crate/src/wasm_api.rs#GUMBALL_MARKER_HALF_PX` (4.0) through the widget's
world-per-pixel unscaled — so on a 2x display the
handles capture at 5 screen px and the scale-handle squares draw at half
size, while the snap marker beside them is now full size. Hover highlighting
already runs on every pointer move, and the mis-feel turns grab-critical the
moment `4.2` gives the drag exports a caller.

**What done looks like.** Both `wasm_api.rs` call sites multiply by
`acquire.device_pixel_ratio()` — `3.9`'s stored, validated ratio, already
refreshed at construction and every resize; read it, do not store a second
copy. `gumball.rs` redocuments `DEFAULT_PICK_RADIUS_PX` as screen px the way
`crate/src/snap.rs#DEFAULT_RADIUS_PX` now is (the radius stays an argument of
`crate/src/gumball.rs#fn hit_test`, whose own doc justifies argument-not-derived
— exactly what makes this a caller-side fix). The pure scaling arithmetic is `3.9`'s
and already pinned in `acquire.rs`; what is testable here is only docs and
two call sites, so expect no new host test (D40 gates `wasm_api.rs`).

**Must not.** Do not change `Gumball::hit_test`'s signature or convert the
widget's internals: `4.0`'s single-scale rule (one px-to-metre conversion at
the widget origin) is untouched — the input radius scales, the geometry does
not. Do not add a ratio field anywhere; `Acquire` owns it. Ordered into the
`wasm_api.rs` chain as `2.4 -> 4.4 -> F5b` (dep edge added on `F5b`), so it
follows the user-ordered chain head rather than jumping it.

**Resolution (done 2026-08-09).** Exactly the two caller-side multiplications
the brief asked for, both reading `acquire.device_pixel_ratio()` and storing
nothing: `crate/src/wasm_api.rs#fn gumball_pick` scales
`crate/src/gumball.rs#DEFAULT_PICK_RADIUS_PX` into the device-pixel space
`crate/src/gumball.rs#fn world_per_pixel` names before `hit_test` compares it,
and `crate/src/wasm_api.rs#fn draw_gumball` scales `GUMBALL_MARKER_HALF_PX`
before the widget's world-per-pixel converts it — the same screen px -> device
px -> metres order `draw_preview` uses for the snap marker, so the two glyphs
now agree at every ratio. Both constants are redocumented as screen (CSS) px
and say who scales them, the way `3.9` left
`crate/src/snap.rs#DEFAULT_RADIUS_PX`. No signature, no widget geometry and no
test changed, as the brief required; the scaling arithmetic stays pinned in
`crate/src/command/acquire.rs`.

**One thing this row deliberately did not fix**, and it is the third member of
the family: `crate/src/gumball.rs#DEFAULT_SIZE_PX` (88.0) is still documented
and consumed as *device* px, so the whole widget draws at half physical size on
a 2x display — and after this row the scale-handle square, now correctly 4
screen px, is twice its intended fraction of that half-size arrow. The fix is
caller-side again (`with_size_px` at the one construction site in
`crate/src/wasm_api.rs#fn gumball`), but the brief's "the geometry does not
[scale]" forbids it here, and unlike the two constants above it changes how
large the widget *looks* — a design answer `4.0` should give, not a unit slip
to correct in passing. Filed to the idea queue rather than as a board row: the
`wasm_api.rs` chain is user-ordered and inserting a cosmetic row at its head
would block `F5b` behind it.

### 2.4 — Zoom Extents unions the document's curves (promoted from `IDEA-165`, 2026-08-08) — done 2026-08-09

**Evidence.** `crate/src/wasm_api.rs#fn zoom_to_fit` matches on
`self.scene.bounds()` alone, and `crate/src/geometry/objects.rs#fn bounds`
measures uploaded meshes only — while `crate/src/wasm_api.rs#fn draw_curves`
(`3.8`) renders the curve arena straight from the document every frame. A
document holding only drawn curves therefore takes the empty-scene arm (target
`DVec3::ZERO`, distance 25.0), and a curve outside the solids' box stays off
screen with no command that can navigate to it.

**What done looks like.** A pure, host-tested AABB over the curve arena — on
`DrawnCurve`/`Polyline` in `crate/src/model/curve.rs`, or a `Document` helper
beside `crate/src/model/document.rs#fn curves` — in model space.
`zoom_to_fit` unions it with the mesh bounds **after** the render-origin
widening (mesh bounds are render space, curve bounds are model space; unioning
before the widen re-creates the offset bug the function's own comment warns
about), hands the union to `crate/src/camera.rs#fn fit_bounds`, and falls back
to the 25 m default only when *both* are empty. Observable: ZoomExtents on a
curves-only document frames the curves.

**Must not.** Do not thread curves into `Scene` or widen `Scene::bounds` — the
scene is the GPU mirror of meshes and `2.3` settled its visibility mirroring;
the union belongs at the caller. Do not add a second copy of the origin
widening. Do not touch `crate/src/persist` or the tools.

**D12 room.** Curves have no hide/show yet; when curve visibility lands (`2.3`'s
shape), a bounds helper that takes the arena (not the whole `Document`) grows a
filter argument instead of moving.

**Folded 2026-08-09 (`IDEA-164`, triage pass).** While in `curve.rs` and this
row's `wasm_api.rs`: `crate/src/wasm_api.rs#fn draw_curves` is the only code
that knows a closed `Polyline` draws its closing side, and no runner compiles
it (D40) — an edit dropping the `is_closed()` arm draws three sides of every
rectangle and a gap in every circle, silently, on a green board. Add a pure,
host-tested `Polyline::segments()` in `crate/src/model/curve.rs` (every
straight segment, including the closing one when `is_closed()`;
`segment_count` already states the arithmetic) and make `draw_curves` a plain
loop over it. The curve-bounds helper this row adds may share the same walk.
Same files, no scope beyond the hoist.

### TOOL-52 — `task.sh` mints ids, so filings stop colliding (promoted from `IDEA-148`, 2026-08-08) … done 2026-08-09

**Evidence.** Ids in both TSVs are chosen by *reading the file*, so concurrent
filings collide: two sessions filed `TOOL-33` on 2026-08-08 — `show` printed
both rows interleaved, `claim` reached only the first, and the second was
unclaimable and invisible on the board until a later session repaired it by
hand. The same day `3.6` and `TOOL-28` raced over `TOOL-36/-37/-40` within
minutes before one side jumped to `TOOL-45`, and `TOOL-51` was minted mid-triage
and burned unused. `scripts/task.sh#cmd_session` already mints session tags
atomically (`mkdir`), so the substrate exists in the same file.

**What done looks like.** A subcommand reserves the next id in a numeric family
atomically (`TOOL-<n>`, `IDEA-<n>`): two concurrent mints never print the same
id, and the selftest pins that in the failing direction the way
`scripts/task_selftest.sh` pins exit codes. `lint`'s guarantees survive: a
minted-but-not-yet-filed `IDEA` id must not read as a GAP to the gapless check,
so reservations live where `lint` can see them and count as filling their slot
(and a reservation abandoned without a row is reported, not silently forgiven —
`TOOL-51`'s case, made visible). The two filing skills' sequences name the
command where they currently say "next free"; that is why this row owns both
SKILL.md files.

**Must not.** Phase ids (`3.9`, `F4c`) stay hand-chosen — they are semantic, not
sequential. Do not renumber anything existing, do not touch
`.aurora/ideas-archive.tsv` (read-only; its ids are lint's floor), and do not
gate `done`, `claim` or `lint` on the mint having been used — advisory tooling,
`TOOL-7`'s precedent. Minting is not claiming: the subcommand needs no claim,
exactly like `session`.

**D12 room.** Key the reservation store by family so a third id family is an
argument, not a rewrite.

**Shipped** as `mint <task|idea> [who]` (`scripts/task.sh#cmd_mint`): mkdir on
`.aurora/ids/<id>` is the allocation, so a lost race advances to the next
number instead of sharing one; the floor (`scripts/task.sh#next_free_number`)
scans both TSVs, the frozen archive, the whole of PLAN.md (a withdrawn id's
only trace — `TOOL-51` re-measured), completion markers and prior records,
over-counting on purpose because a burned number is free and a reissued one is
the defect. The records are gitignored scratch like claims: a fresh clone
forgets only numbers no committed file names, which collide with nothing.
The gapless guarantee landed as the brief demanded, in two halves: a
**same-day** record fills its slot and is listed in `lint`'s queue block
("unfiled reservation(s) from today"), so the mint-to-append window is never
red; an **older** unfiled record is reported — `idea-gap`, attributed to its
minter, under the filed ceiling, and a new waivable **`mint-stale`** where
that check cannot see (any `TOOL-<n>`, an `IDEA-<n>` beyond the ceiling).
One trap found and pinned in the selftest: the landed-scan
(`scripts/task.sh#scan_filed_sources`) must exclude `# lint-waive:` lines, or
waiving a burned id writes the id into ideas.tsv, the record reads as landed,
and the waiver that cleared the finding is reported stale. The family map is
one `case` arm (kind → prefix), the D12 seam the brief named.

### F5 — DXF plan export (filed 2026-08-08) … done 2026-08-08

**Evidence.** PERSISTENCE.md §6.2.

**What done looks like.** A pure ASCII DXF writer (R2000 generation):
LWPOLYLINE/LINE/ARC/CIRCLE; element footprints and level outlines; one DXF
layer per level or per element class, documented as an **export artefact**
— D20 stands, the model has no Layer entity. Deterministic output; the
georef offset choice (site vs local coordinates) per §6's shared rules.

**Must not.** No DWG (P10 — the translation service's). No section cuts:
sections are solid∩plane, Phase 6's machinery — do not build a second
slicer for export.

**D12 room.** Keep entity emission separate from geometry gathering, so
Phase 6's sections arrive as a new source rather than a rewrite.

**PERSISTENCE.md §6.1 is stale beside your section** (`IDEA-160`, noted by the
2026-08-08 triage pass): it still says curved edges are *refused* by
tessellation — false since `0.5c`, which chords curves at the D47 budget and
keeps `TessError::CurvedEdge` only as a 16384-chord ceiling. Where §6.2
inherits that refusal language, design against chorded output instead.

**Shipped** as `crate/src/persist/export/plan.rs` (the source) and
`export/dxf.rs` (the format), split exactly along the D12 seam above:
`plan.rs` yields `PlanShape`s in plan coordinates and `dxf.rs` names them in
group codes, so a Phase 6 section appends to the first and adds a match arm to
the second. Four decisions worth reading before extending it:

- **The plan is flat.** Every entity is at `z = 0`, because §6.2's target is
  the 2D ecosystem. Storeys therefore stack, and the layer is what separates
  them — which is why `LayerPolicy::PerLevel` is the default. Adding a
  `PlanElevation::True` option later is additive.
- **A footprint is the downward-facing faces of the outer shell, projected**
  — outward normal below horizontal by more than `Tolerance::angular`, one
  entity per loop, holes wound the other way so the shoelace areas subtract.
  Not the silhouette: a silhouette is a 2D union, and a union is Phase 6's
  boolean. For every solid the kernel can build today the two agree.
- **`ARC` is the one name on §6.2's roster that is not emitted**, and the
  module header says so: every arc that reaches a plan today closes inside a
  loop, where DXF's *bulge* carries it exactly and keeps the boundary one
  hatchable entity. An open arc needs a source that produces one (a section
  cutting a cylinder), and it lands as one variant plus one match arm. A
  tilted arc projects to an ellipse, which no entity here names, so that one
  is chorded at `ChordBudget::DEFAULT` — the D47 budget, not a second drawing
  tolerance — and the bound survives the projection, since dropping `z` cannot
  lengthen a distance.
- **"Level outlines" (§6.2) shipped as layers, not as geometry.** A `Level` is
  a name and an elevation (`crate/src/model/level.rs`) and has no boundary to
  draw; the outline a plan wants is a `Space` or a site boundary, neither of
  which the model mints yet. See `IDEA-166`.

`ExportError` gained two variants for this tier: `NotGeoreferenced` (site
coordinates asked for, no `MapConversion` — refused rather than handing local
metres over as survey coordinates) and `NonFiniteCurve`, which is
`NonFiniteGeometry` for the one source that is not an element.

### F5b — the DXF export reaches the File menu (filed by `F5`, 2026-08-08) done 2026-08-09

**Evidence.** `F5` shipped `crate/src/persist/export/dxf.rs#pub fn export_dxf`
— pure, tested, and with **no caller**, exactly as `F4` left the mesh writers
before `F4b`. Nothing in `crate/src/wasm_api.rs` exports it, so no user can
produce a DXF. This row is `F4b` again for one more format, and `F4b` has
already built everything it needs: `crate/src/wasm_api.rs#fn export` takes the
writer, `src/lib/aurora/state.svelte.ts#MODEL_EXPORTS` is a
table the menu iterates, and its `#exportDestination` is the download path.
(Both anchors are as this row left them: the table was `MESH_EXPORTS` when the
brief was written, and `export` took a `fn` pointer — see **Shipped** below.)

**What done looks like.** One `wasm_bindgen` export — `exportDxf`, returning
the text as a `Uint8Array` so it travels the destination path `F4b` built for
three formats rather than a fourth of its own — a row in the chrome's export
table with a `.dxf` filter, and refusals crossing as `F2`'s save does: a thrown
`Error` carrying the pure error's `Display` text. Two of those refusals are new
and both are *user* conditions rather than bugs, so the message has to arrive
intact: `NotGeoreferenced` (site coordinates asked for on a document with no
`MapConversion`) and a `Tessellation` refusal naming the element.

**The options are the interesting part.** `DxfOptions` carries a
`LayerPolicy` (per level, per class) and a `PlanCoordinates` (local, site), and
`F4b`'s brief explicitly excluded an export-options UI. Shipping
`DxfOptions::default()` and nothing else is a legitimate first cut — but it
makes site coordinates unreachable from the app, which is half of what §6's
"offset choice at export" asks for. Decide and record: either the entry point
takes the two options as arguments from a small dialog, or it takes them and
the menu passes defaults until a dialog exists. Do not bake the defaults into
`wasm_api.rs` in a way a dialog would have to unpick.

**Must not.** No new formats, and do not touch `crate/src/persist` — `F5`'s
writers are done and the directory belongs to the `F6`/`F7` chain. No section
cuts and no plan-elevation option (both are `F5`'s notes above, and one of them
is Phase 6's).

**D12 room.** Keep the option surface separable from the byte path, so that a
third option — a plan elevation, a per-level file split — is an argument rather
than a second entry point.

**Shipped (2026-08-09, `ionosphere.20260809-184650-649`).**
`crate/src/wasm_api.rs#pub fn export_dxf` takes **both options as arguments** —
the first of the two answers the brief offered, minus the dialog, which nobody
has written. `crate/src/persist#DxfOptions` is composed inside that call from the
arguments, so nothing is defaulted at the boundary and a dialog replaces two
literals in `src/lib/aurora/state.svelte.ts#aurora.exportDxf(LayerPolicy.PerLevel`
without touching Rust. Site coordinates are therefore *reachable* — one call
away, refused as `NotGeoreferenced` on a document with no `MapConversion` — where
`DxfOptions::default()` at the boundary would have made them unreachable and
then had to be unpicked.

Three consequences worth knowing before editing this seam:

- **`App::export` widened from a `fn` pointer to `impl FnOnce`**
  (`crate/src/wasm_api.rs#write: impl FnOnce`). An options-bearing writer cannot
  be a `fn` pointer, and the alternative — an options parameter on the shared
  seam — would have made "which model is this an export of" and "how is this one
  format written" the same question. The three mesh exports pass the same
  function items as before.
- **Two new D29 mirrors**, `crate/src/wasm_api.rs#pub enum LayerPolicy` and
  `crate/src/wasm_api.rs#pub enum PlanCoordinates`, keeping the pure spellings so
  no `MIRROR_TYPE_RENAMES` line is owed. Neither is registered in
  `crate/tests/purity.rs#const MIRRORS`, which is not this row's file — and
  `PromptKey` has been unregistered there since `1.3`, so the gap predates this.
  Filed as `TOOL-62`.
- **The chrome's table is `MODEL_EXPORTS`/`ModelExport`**, renamed from
  `MESH_EXPORTS`/`MeshExport` in the same edit: DXF is a 2D plan in linework, and
  a mesh-named table holding it is a name every later reader has to read past.
  Two `PLAN.md` citations were repointed with it, per the D30/`0.8a` rule that a
  rename fixes its own anchors.

**One recorded premise turned out to be false, and it is corrected in the two
files this row owns.** `src/lib/components/FileMenu.svelte` and
`src/lib/aurora/state.svelte.ts` both said a dropdown or a dialog "means
fetching a package, which D22 does not allow". Measured 2026-08-09: `bits-ui` is
already a pinned devDependency (`package.json#"bits-ui"`) and its installed tree
carries `dropdown-menu`, `dialog`, `select` and `popover`. What is missing is a
styled wrapper under `src/lib/components/ui`, which holds eight components and
none of those — ordinary chrome work, no install, no D22 question. The sentence
had already decided UI shape three times (`F4b`'s three export buttons, this
row's defaults-only DXF, and `src/lib/components/Toolbar.svelte#globalThis.confirm`,
which is `2.5a`'s file and is left for its claimer). Filed as `IDEA-184`.

### F6 — IFC4 export, the flagship (filed 2026-08-08) … done 2026-08-09

**Evidence.** PERSISTENCE.md §6.3. The mappings are pinned in code —
`crate/src/model/element.rs#pub const fn ifc_type`,
`crate/src/model/document.rs#pub const fn ifc_type`,
`crate/src/model/georef.rs#pub struct MapConversion` — which is what makes
this a transcription, not a design.

**What done looks like.** A pure SPF (STEP Part 21) writer producing IFC4:
IfcProject, one synthesized IfcSite and IfcBuilding, an IfcBuildingStorey
per Level with the aggregation/containment relations; elements as their
pinned classes with IfcLocalPlacement relative to their storey (level-less
elements attach to the building); geometry as IfcPolygonalFaceSet in f64
model coordinates, voids included; property sets; SI metres;
IfcMapConversion/IfcProjectedCRS written back exactly as stored. GlobalIds
derive deterministically from document UUID + entity identity and are
STABLE across two exports of one document — that stability is a test (§9),
because consumers diff successive IFC drops by GlobalId. Structural schema
checks run host-side; element volumes in the IFC match the kernel's.

**Must not.** No IFC2x3 (P7 — only when a real consumer is named). No
parametric IfcExtrudedAreaSolid — that is the D25 dividend for Derived
elements, later and additive. No `.ifczip`.

**D12 room.** The SPF serializer is deliberately schema-agnostic under the
IFC mapping: STEP AP242 later is the same Part 21 encoding with a
different schema (PERSISTENCE.md §6.4).

**PERSISTENCE.md §6.1 is stale beside your section** (`IDEA-160`, noted by the
2026-08-08 triage pass): curved edges have been chorded, not refused, since
`0.5c` — read §6.3's tessellation references against that, per the F5 note
above.

**Shipped** as `crate/src/persist/export/spf.rs` (the encoding) and
`export/ifc.rs` (the schema), split exactly along the §6.4 seam: `spf.rs` is a
STEP Part 21 writer that knows no schema at all — instance numbering, string
escaping by code point (`\X2\`/`\X4\`), reals that round-trip the exact f64 —
so AP242 later is a second consumer, not a fork. Five decisions worth reading
before extending it:

- **GlobalIds** are splitmix64-mixed from `DocumentId` + a namespace tag + the
  entity's arena identity (`crate/src/persist/export/ifc.rs#struct GuidSpace`).
  Stability is load-bearing
  and tested three ways: two exports byte-identical, a save/load round-trip
  byte-identical (arena slots survive, §4.3.5), a different `DocumentId`
  different ids. **Changing the mixer orphans every consumer diff** — treat it
  as frozen as the wire format. A nil id is refused (`NoDocumentIdentity`).
- **The composed placement is the identity**, spelled storey-relative: the
  storey sits at `(0, 0, elevation)` under the building and the element's
  relative frame subtracts it, so the `IfcPolygonalFaceSet` carries exact
  model-space f64 and still reads storey-relative to a consumer.
- **One face set per solid, voids included**: a void shell's faces keep their
  material-away winding, so the file's divergence volume is outer − voids =
  `Topology::solid_volume`, asserted to 1e-9 relative from the *text*.
- **A curved solid edge is refused** (`ExportError::CurvedEdge`), not chorded —
  no producer can mint one today, and a chord would quietly break the volume
  promise. When curved carriers land, that refusal becomes chording under the
  shared `ChordBudget` (D47), and `IfcExtrudedAreaSolid` for Derived elements
  is additive beside it (D25).
- **IfcSpace aggregates** (into its storey, or the *site* when level-less — the
  schema's own parent list; the building is not on it); hosted openings live
  through `IfcRelVoidsElement` alone; everything else is contained in its
  storey, or the building when level-less. Elements without solids still export
  — name, class, psets are BIM data — with `$` representation; hidden elements
  are omitted like every other consumer walk.

Schema arity for all 33 emitted entities was transcribed from IFC4 Add2 TC1
(buildingSMART's published EXPRESS, checked 2026-08-09, `IfcProject.HasName`
and `IfcCartesianPointList3D`'s single attribute included) and is pinned by
`every_instance_matches_the_schema_arity`, which also fails on any entity
*outside* the table. §6.3's "periodic manual verification in reference
viewers" remains a user-side duty — no validator binary exists in this repo,
and D22 forbids fetching one.

### F6b — the IFC export reaches the File menu (filed by `F6`, 2026-08-09)

**Evidence.** `F6` shipped `crate/src/persist/export/ifc.rs#pub fn export_ifc`
and nothing calls it: the flagship export is unreachable from the app, exactly
the seam `F4b` closed for the mesh tier and `F5b` for DXF. `F6`'s claim did not
own `wasm_api.rs` or the chrome, so the wiring is this row.

**What done looks like.** An `exportIfc` binding in `wasm_api.rs` returning the
`.ifc` text (or its typed refusal, D29-mirrored like `exportDxf`'s), a File-menu
entry and a `Destination` download in `F4b`'s shape, extension `.ifc`.

**The one real decision: where the `DocumentId` comes from.** `export_ifc`
refuses `DocumentId::NIL` (`NoDocumentIdentity`) because GlobalIds derive from
that id and must differ across documents. The boundary already holds a `Head`
for save/load (`F2`) and autosave (`F3`) — pass **that** document's id, and
decide what a never-saved document does: mint-and-keep the id at first export
(so a later save shares it), or refuse with the error's own sentence ("save it
to mint one"). Do not invent a per-export random id — two exports of one
unsaved document would then diff as two different buildings, which is the exact
workflow GlobalId stability exists to protect.

**Must not.** No changes under `crate/src/persist` — `F7` owns that directory
for the DXF importer, and the export surface is complete. No `.ifczip`.

**Resequenced 2026-08-09 (usability evaluation, user-directed).** The
`PERF-1` dep was contention ordering, not semantics — nothing here reads the
revision stamp — and it queued the flagship export behind a refactor
(`TOOL-56`) and a perf row. Deps are now `F6, 2.7, 1.7`: IFC reaches the menu
straight after the first-hour keyboard/units fixes, and the rest of the
`wasm_api.rs` chain (`2.9 -> 2.10 -> 4.5 -> 2.8 -> 2.11 -> TOOL-56 ->
PERF-1`) orders itself behind this row instead. **Rider from the same
evaluation (finding 11):** if this row grows an export-options dialog, surface
`exportDxf`'s two hardcoded options in it too —
`src/lib/aurora/state.svelte.ts#LayerPolicy.PerLevel` passes constants and
`FileMenu.svelte`'s comment documents the missing dialog — but a plain menu
entry in `F4b`'s shape owes no dialog and stays the cheaper right answer
until a second option-taking format exists.

### F7 — DXF import, the parser half (filed 2026-08-08) … done 2026-08-09

**Evidence.** PERSISTENCE.md §6.5: DXF in is the first importer —
footprint polylines as drawing input for the trace-the-survey workflow.

**What done looks like.** A pure, host-tested DXF reader in `persist/`:
LWPOLYLINE/POLYLINE/LINE/ARC/CIRCLE from model space into f64 polyline
profiles — the shape the drawing tools and `kernel::ops::extrude` consume —
with the hostile-input posture of §9: refusals typed, never a panic, and
entities beyond the curve set the kernel can hold (splines) refused with a
named error rather than approximated.

**Must not.** The app hook — opening/drag-dropping a `.dxf`, minting
anything into the document, `crate/src/command/history.rs#pub fn push`
wiring — follows `F2`'s surface as a separate filing and is NOT this row:
no `wasm_api.rs`, no chrome files.

**D12 room.** Underlay display (a DXF drawn as reference linework) is the
named later consumer: return a neutral parsed model, not extrude-ready
profiles only.

### F7a — the DXF importer reaches the app (filed by `F7`, 2026-08-09)

**Evidence.** `F7` shipped the parser half and stopped at its own brief's
boundary: `crate/src/persist/import/dxf.rs#pub fn import_dxf` and
`DxfDrawing::footprints` are pure, host-tested, and have no caller outside
tests. PERSISTENCE.md §6.5 names the hook's shape — "`History::push` already
anticipates imports as non-command undo records; importers use it and get
undo for free" — and `F4b`/`F5b` establish how a format reaches the File
menu through `F2`'s `DocumentFiles` seam.

**What done looks like.** File ▸ Import DXF… (picker) and `.dxf` drag-drop
(`AppShell.svelte`'s existing drop path routes by extension) hand bytes to an
`importDxf` boundary call; imported linework lands as document curves — the
existing `DrawnCurve` kinds, chords at `ChordBudget::DEFAULT` where a bulge
or arc has no kind to land in (D17's own posture) — under **one**
`History::push` record so Ctrl+Z removes the whole import atomically. A
refusal (`DxfImportError`) surfaces as command-line error text verbatim; a
non-empty `DxfDrawing::skipped` is reported, not swallowed ("imported 12,
skipped 3 TEXT…"); `declared_unit() == None` is said out loud ("no unit
declared; imported at 1:1").

**Must not.** No changes under `crate/src/persist` — the parser is `F7`'s,
complete, and a defect found in it files its own row. No block expansion, no
loose-segment stitching, no underlay renderer, no solid minting: curves are
the trace layer, and the tools draw on them.

**D12 room.** A caller-supplied unit override (import this file as mm) is
the named extension — `import_dxf` records the declared unit rather than
consuming it, so the override is an additive parameter when the chrome asks
for it. Underlay display later replaces curve-minting for reference-only
imports; the neutral `DxfDrawing` is built for exactly that consumer.

**Dep widened 2026-08-09 (usability evaluation, user-directed):** `PERF-1`
added explicitly. It was transitive through `F6b` until F6b resequenced ahead
of the `wasm_api.rs` chain, and without it this row would race `TOOL-56` and
`PERF-1` on that file. Import stays at the tail deliberately — the same
evaluation ranked IFC reachability (F6b) above import, and nothing here is
blocked on semantics.

**Resequenced 2026-08-10 (second usability evaluation, user-directed),
reversing the tail placement above.** The 2026-08-09 rider itself concedes
nothing here is blocked on semantics, and with `F6b` re-chained the exchange
path was dark in both directions while a whole refactor chain queued ahead of
the read half. Deps are now `F7, F2, F6b`, and the contention ordering runs
the other way: `4.7` — the head of the tail chain — gains the `F7a` dep, so
`4.7 -> 0.7d -> 1.9 -> 2.9 -> …` and everything behind it orders itself after
this row, the exact shape of `F6b`'s own resequencing. The DXF round-trip is
claimable straight after `F6b` lands.

### 2.9 — drawn curves join the pick (filed from the 2026-08-09 usability evaluation, user-ordered)

**The evidence.** `crate/src/scene.rs#pub fn raycast` intersects meshes only,
and `crate/src/wasm_api.rs#fn delete_selection` deletes through the
solid-backed selection — while `crate/src/wasm_api.rs#fn draw_curves` draws
every document curve each frame. So a drawn curve is visible, saved (`F1b`),
zoomed-to (`2.4`), and neither selectable nor deletable: a mis-drawn polyline
exits only via Undo past the good work that followed it, or the
Clear-everything wipe. The sharpest data-loss edge the evaluation found. The
primitive already exists: `crate/src/pick.rs#pub fn ray_segment_nearest`,
consolidated by `3.0a` for exactly this kind of caller.

**What done looks like.** A click's ray tests document curves beside meshes —
nearest hit wins across both kinds, pixel-ranked against the pick radius the
way snaps rank — and a selected curve reaches typed `Delete` (and `2.7`'s
Delete key, which lands earlier in the chain) as one `History::push`, so
Ctrl+Z restores exactly the curve. Curve hit-testing lives in `pick.rs` where
the host tests it (D40). **The one design decision, made in the open:** where
a selected curve lives — the one-slot selection widening to an enum over
solid/curve, or a parallel slot — decides how `2.10`'s outline and the
gumball read "selected"; record the choice in this section when taken.

**What it must not do.** No gumball on curves: a curve transform is not
`4.3`'s `transform_solid`, so selecting a curve shows no gumball rather than
a broken one. No multi-select (one-slot until `selectMore`). No edits to
`2.7`'s chrome files — the key binding arrives there; this row makes the
typed path and the click path work.

**D12 room.** The hit result should name curve id + segment index, not just a
point — per-segment osnaps and a future curve-edit tool read the same answer.

### 2.10 — selection outline: the overlay's promised fourth producer (filed from the 2026-08-09 usability evaluation, user-ordered)

**The evidence.** `crate/src/wasm_api.rs#fn rebuild_overlay`'s header names
four intended producers — the line reads "wireframe, selection outline,
gumball, snap markers" (`crate/src/wasm_api.rs#selection outline`) — and
three exist. PLAN.md's Phase 2 checklist carries the unticked "Selection
outlines via the 0.8 overlay pipeline". Click an object today and the only
feedback is a gumball at its pivot: in a dense scene nothing says *which*
object answered. Rhino's highlight is reflex-level feedback.

**What done looks like.** The selected solid's edges draw in a highlight
colour through the existing overlay path — `crate/src/wasm_api.rs#fn
draw_wireframe` filtered to the selection is the pattern — depth-tested like
the wireframe, distinct from `CURVE_COLOR`, gone on deselect, and still
legible with wireframe mode on.

**What it must not do.** No new pipeline (the 0.8b overlay path takes it), no
change to selection semantics, and no pre-building `PERF-1`'s skip logic —
the stamp is that row's, later in the chain (D12's bound: leave room, do not
build it).

**D12 room.** One highlight-colour constant beside the existing overlay
colours, so a later theme and `2.11`'s colour work find one home; Phase 2
sub-object selection wants face/edge subsets of the same walk — filter the
producer, do not fork it.

### 4.5 — Copy exists: Alt-drag lands the gumball drag on a clone (filed from the 2026-08-09 usability evaluation, user-ordered)

**The evidence.** The registry holds no Move, Copy, Rotate, Scale, Mirror or
Array — the gumball is the only transform in the product — and the Phase 4
checklist has carried "Alt-drag copy" unticked with no row. A house has
repeated elements (columns, identical walls); each is redrawn from prompts
today, which is the workflow gap that most separates demo from tool. The
kernel half shipped with `4.3`: `crate/src/kernel/ops/transform.rs#pub fn
transform_solid` builds a transformed image fresh, and
`crate/src/wasm_api.rs#fn end_gumball_drag` is the working template for "a
gesture lands as one undoable edit".

**What done looks like.** Alt held at the press — only the chrome knows
buttons and modifiers (`src/lib/components/Viewport.svelte#function modeFor`'s
side), so `gumballDragBegin` grows a clone flag the chrome passes — duplicates
the selected element with its solid, and the drag lands on the *clone* as one
`History::push`; the source never moves. The clone's metadata follows `4.3`'s
re-seat discipline (mesh cache, selection move to the clone); a refusal
(singular, mirror, arc under non-similarity) leaves no half-clone. Decide and
record here: whether the clone keeps the source's name verbatim or clears it
(`2.8` gives names a producer earlier in the chain; a silently duplicated
name is a labelling defect in exports).

**What it must not do.** No typed `Copy`/`Move` command — the command tranche
is its own future row against `3.2`'s tool contract; this row is the gesture
only. No multi-select. No edits under `crate/src/kernel` — `0.4n` owns
`transform.rs`, and the kernel surface `4.3` shipped is sufficient.

**D12 room.** Factor "duplicate an element with its solid" so the typed
command tranche calls the same step — the gesture and the command must not
grow two clone paths.

### 2.11 — colour gets a producer (filed from the 2026-08-09 usability evaluation, user-ordered)

**The evidence.** `crate/src/model/element.rs#pub fn set_color_override` has
zero callers outside tests, while the whole read side shipped: `F4a` carries
the override to glTF (`crate/src/persist/export/gltf.rs#color_override`), DXF
and IFC read it, `F1` round-trips it, and the viewport resolves it into
`ObjectData` already (`crate/src/geometry/objects.rs#pub fn from_element`).
This is the repo's recurring failure shape — shipped-but-unreachable — one
level up: reachable by no *write* path. `F4a`'s work is invisible to every
user until something can set a colour.

**What done looks like.** The ObjectPanel row sets and clears the override
(`2.8`'s rename pattern: panel edit -> boundary call -> `History::push` gated
on *changed* -> mirror refresh), undoably, visible in the viewport
immediately through the existing sync path. Clearing is a first-class action
returning the element to the class default, not a set-to-white.

**What it must not do.** Override channel only — never final authority (F0a's
posture; D20's later layer/type inheritance resolves *under* it, additively).
No colour-picker dependency (D22: no new packages — a small fixed palette or
a hex field). No per-frame colour uploads: a change rides the same dirty path
the rename does.

**D12 room.** F0a already names the extension — the override is one channel
in a future layer/type appearance chain — so the panel verb reads as
"override", and the boundary call takes `Option<[u8;4]>` rather than a bare
colour, exactly `crate/src/model/element.rs#pub fn set_color_override`'s
existing shape.

### 1.8 — levels get a producer (filed from the 2026-08-09 usability evaluation, "Do now", user-accepted)

**The evidence.** `crate/src/model/document.rs#pub fn add_level` and
`crate/src/model/document.rs#pub fn levels` have zero callers outside
document.rs's own tests — no wasm export, no command, no seed. The
consequences compound: the `crate/src/command/tools/mint.rs#Level=` option
that `Box`/`ExtrudeCrv` advertise resolves against the document's level list,
so in the shipping app every typed `Level=Name` refuses against an empty
candidate set; D43's level-relative placement machinery runs against a
permanent empty list; and `F6`'s IFC storey structure is built "from Levels",
so `F6b` would put the flagship export's button on a document that can only
ever produce a level-less building — which is why `F6b` now deps this row.
Shipped-but-unreachable, at the semantic layer that is the product's stated
differentiator.

**What done looks like.** A typed `Level` command in `1.6`'s Units shape (a
performed command that prompts — `crate/src/wasm_api.rs#fn ask_display_unit`
is the precedent): it lists the document's levels and creates one from a name
and an elevation (typed after `1.7`, so the elevation reads in the display
unit), as one `History::push` (the 1.6/F4c precedent for a non-tool document
change). The ObjectPanel shows the document's levels with elevations in the
display unit. End to end: create `Ground` at 0, draw a `Box` with
`Level=Ground`, and the minted element carries the level (mint.rs already
does, given candidates) and an IFC export carries the storey.

**What it must not do.** No rename, re-elevation or deletion — each needs an
occupancy answer (what happens to hosted elements) that should be decided on
evidence, and D43 already states the re-elevation semantics a later row
implements. No plan-view filtering, no Level/CPlane unification (Phase 5's,
named by D43). Do not touch `crate/src/persist`: `F1` encodes the `Document`
whole, so verify the level list round-trips a save and file a defect if it
does not — the 1.6 posture.

**D12 room.** Rename/re-elevate/delete arrive as additional keywords on the
same command (additive, D12); `F5`'s one-layer-per-level DXF export and any
future storey filter read the same `levels()` list; nothing here decides
storey *assignment* rules beyond what `Level=` already does.

### 0.7d — wheel zoom dollies toward the cursor (filed from the 2026-08-09 usability evaluation, "Do now", user-accepted)

**The evidence.** `crate/src/camera.rs#pub fn zoom` scales only `distance` to
the orbit target, and the chrome passes nothing but the notch
(`src/lib/components/Viewport.svelte#onwheel`, "Zoom units per wheel notch") —
so wheel zoom is pivot-centred. Every seat this product courts (Rhino,
AutoCAD, Revit) zooms at the cursor; on a site-scale model, inspecting a
corner is zoom-then-pan-then-zoom. Felt in the first minute of the first
session.

**What done looks like.** The world point under the cursor stays under the
cursor through a wheel step: build the cursor ray
(`crate/src/camera.rs#pub fn ray_from_ndc`), anchor it on the model (nearest
raycast hit, else a stated fallback — ground plane or current pivot depth;
decide and record here), and shift `target` toward the anchor as `distance`
scales, keeping the existing clamps. The math is pure camera.rs, host-tested
on the invariant that the anchor's NDC is preserved by a zoom step (within
tolerance) and that the clamp still holds. The chrome's only change is
passing the cursor position, crossed once at the boundary with `3.9`'s dpr
discipline. Decide and record whether `zoom(amount)` widens or a second
export lands beside it.

**What it must not do.** No orbit/pan changes — the D52/D60 gesture map is
untouched. No per-frame work and no camera state in the chrome (invariant 6:
the event crosses, Rust owns the camera). No behaviour change when no cursor
is available (programmatic zoom keeps today's meaning).

**D12 room.** The anchored dolly is one pure function; Zoom Selected and any
future walk-through mode reuse the same anchor solve rather than growing a
second one.

### 4.6 — Move and Copy as typed commands (filed from the 2026-08-09 usability evaluation, "Do now", user-accepted)

**The evidence.** `crate/src/wasm_api.rs#fn command_registry` holds the six
drawing tools, `2.5`'s tranche (`Delete`/`Hide`/`Show`/`SelAll`/`SelNone`,
typed `Undo`/`Redo`) and `Units` — no transform verb at all. `4.5`'s brief
above says in writing that "the command tranche is its own future row"; this
is that row's first slice. The kernel half shipped with `4.3`
(`crate/src/kernel/ops/transform.rs#pub fn transform_solid`), the gesture
half is `4.5`'s; what is missing is precision: an architect does not drag a
wall roughly into place, they type `Move`, pick a base point, and place by
snap or typed coordinate.

**What done looks like.** `Move` against `3.2`'s tool contract: base point,
second point — both through the existing acquisition path, so osnaps, Ortho,
typed absolute/relative/polar coordinates and (after `1.7`) unit-scaled
numbers all work unchanged — displacing the current selection as one
`History::push`, through `4.3`'s re-seat discipline (mesh cache, selection
follow). `Copy` is the same acquisition sharing `4.5`'s factored clone step,
source untouched. Both verbs walk *the selection* generically — one-slot
solid-or-curve when this row lands — so `2.12`'s set arrives without editing
these tools; a selected curve moves too (translating its points is pure model
math), because refusing curves would reintroduce the asymmetry `2.9` closes.

**What it must not do.** No Rotate/Scale/Mirror/Array — each is its own row
when evidence demands, on this row's pattern. No gumball changes, no
selection-storage changes (`2.12`'s), no edits under `crate/src/kernel` —
`0.4n` owns `transform.rs`, and `4.3`'s surface is sufficient.

**D12 room.** Base-point-plus-displacement is the acquisition shape
Rotate/Scale/Mirror reuse — keep it a named, reusable step in the tool
contract rather than Move-private code. Distance-locked-to-cursor-direction
entry (Rhino's mid-drag numeric distance) is the named extension left open.

### 2.13 — retire the ObjectPanel dev cards (filed from the 2026-08-09 usability evaluation, "Do now", user-accepted)

**The evidence.** `src/lib/components/ObjectPanel.svelte#function addBox` and
the footprint textarea submit through `src/lib/aurora/state.svelte.ts#addBox`
/ `addExtrusion` straight to `crate/src/wasm_api.rs#pub fn add_box` and
friends: no prompts, no snaps, no `Class=`/`Level=`, minting `ByCaller`
generics — while the typed `Box`/`ExtrudeCrv` tools mint typed, provenanced
elements through the whole semantic pipeline. Two competing ways to make a
box, one of which bypasses the machinery the other honours; the panel's own
header says `2.6` "inherits" the simplicity, but `2.6`'s brief above is
selection-only. First-session confusion, and a standing invitation to build
on the wrong path.

**What done looks like.** The cards and the textarea are gone; the
`add_box`/`add_extrusion`/`add_prism` exports and their state.svelte.ts
wrappers are deleted — deleted, not allowlisted, because `TOOL-53`'s
export-caller test reddens the moment the cards stop calling them and the
typed tools cover the need. The purity.rs join-detection marker that pins the
`crate/tests/purity.rs#Aurora::add_box` signature is repointed at another
multi-line export *without weakening the f32 scan* (2.1a's own instruction),
and any registry_reachability allowlist entries for the three go with them.
The seed scene is unaffected (`GATE-1`'s path is the internal `add_solid`).

**What it must not do.** Do not remove `add_solid`. Do not touch `gate.rs`
oracles. Do not weaken the purity or reachability scans. Do not build
replacement UI — a future inspector goes through the tool pipeline, and is
not this row.

**D12 room.** Deleting the bypass is what keeps a future inspector /
parametric editor single-path: it will drive the same command pipeline the
toolbar does, not a second boundary API.

### 2.12 — marquee and modified click: selection grows to many (filed from the 2026-08-09 usability evaluation, "Do now", user-accepted)

**The evidence.** `crate/src/wasm_api.rs#SelAll` selects only a *sole* drawn
object and refuses two-plus naming the count — its own doc calls additive
selection the D12 extension. D60 reserved the gesture (left-drag-on-empty:
L->R window, R->L crossing; orbit's home is the right-drag that already
performs it) and states "the marquee row cites this entry instead of
re-deciding it" — this is that row. The Phase 2 checklist has carried
Shift-add / Ctrl-remove / marquee unticked with no task id. "Select these six
columns and delete them" is a first-day request that is unbuildable today.

**What done looks like.** Selection storage becomes a set in one core-side
home (widening the enum decision `2.9` records — the panel, outline and verbs
all read it). Shift-click adds, Ctrl-click removes (record the exact modifier
scheme here; D60 left it to this row). Unmodified left-drag on empty space
stops orbiting and becomes window/crossing select per D60. The rect test is
pure and host-tested in `pick.rs` — screen-projected object extents against
the rect, window = fully enclosed, crossing = any intersection. `SelAll`
selects all. `2.10`'s outline draws every member; `Delete`/`Hide`/`Show`
walk the set as one `History::push` each; the gumball's multi-selection
behaviour (one pivot at the set's centre, or hidden) is decided and recorded
here.

**What it must not do.** No lasso/fence. No sub-object marquee and no
drag-ON-object meaning — D60 explicitly leaves those undecided; only
left-drag-on-*empty* is spoken for. No touch gestures, no selection-set /
filter UI.

**D12 room.** A set-valued selection is what group selection, layer
selection and multi-edit panel operations (`2.8`/`2.11`'s patterns applied to
many) read later; keep membership queries on the core so those arrive as
readers, not as second stores.

### 4.7 — the gumball draws full-size on 2x displays (promotes `IDEA-182`; filed from the 2026-08-10 usability evaluation, user-ordered "Do now")

**Evidence.** `crate/src/gumball.rs#DEFAULT_SIZE_PX` (88.0) is documented and
consumed as DEVICE px, so the whole widget draws at half physical size on a
2x display — most architects' hardware. It is the third member of the family
`3.9` (pick radius) and `4.4` (marker half-px) already scaled, and after
`4.4` the scale-handle square — now correctly 4 *screen* px — is twice its
intended fraction of the half-size arrow, so the widget's proportions are
wrong as well as its size. `4.4`'s brief forbade fixing it there because how
large the widget LOOKS is `4.0`'s design call, not a unit slip; this row IS
that call, made by promotion: **the intended look is the 1x look** — 88 CSS
px — on every display.

**What done looks like.** The one call site, `crate/src/wasm_api.rs#fn
gumball`, passes `with_size_px(DEFAULT_SIZE_PX * acquire.device_pixel_ratio())`
— `4.4`'s written caller-side pattern, third application. The constant's doc
comment stops saying device px and says CSS px scaled at the caller. On a 2x
display the widget then occupies the same physical size as at 1x, and the
`4.4` scale-handle fraction is restored.

**Must not.** No change to `gumball.rs` geometry, proportions or tests — the
pure module keeps taking a size in device px and does not learn about DPR
(that boundary is `3.9`'s: DPR lives at the acquire/caller layer). No new
wasm surface, no chrome edit.

**D12 room.** A user-facing widget-size preference later multiplies the same
one call site; nothing else moves.

**Dep added 2026-08-10 (F7a resequencing, user-directed):** `F7a`. Pure
contention ordering on `wasm_api.rs` — nothing here reads import state — this
row is simply the head of the chain that now queues behind the DXF import
instead of ahead of it. See the `F7a` section's 2026-08-10 rider.

### 1.9 — a numeric readout for the pick in flight (filed from the 2026-08-10 usability evaluation, user-ordered "Do now")

**Evidence.** The status bar reports only the constraint mode
(`src/lib/components/SnapBar.svelte`, the `free`/`constrained` badge), and
the viewport legend is static text — nothing anywhere prints the snapped
point, the current distance or the angle while a command waits for a pick.
Rhino/AutoCAD users watch exactly that line to confirm a pick before
clicking; here a precise pick is confirmed by nothing, and until `1.7` lands
a readout is also the only way a user would *notice* the bare-number unit
trap. `4.1` already noted the hover data is available "if a cursor or a
status readout wants it".

**What done looks like.** While a command is awaiting a point, the status
bar shows the resolved (snapped/constrained) cursor position, and — once the
rubber band has a base point — the live distance from it, in the **display
unit** with its suffix. Idle shows nothing new. The values ride the existing
per-event crossings (invariant 6): `pointerMove` returns nothing today, so
either widen what it returns or add one accessor the chrome reads *after
each* pointer event — never a per-frame poll, never a second rAF reader.
Sequenced after `1.7` so the number shown matches the number typed.

**Must not.** No unit arithmetic in the chrome — the core hands
display-unit values (the `1.6`/`1.7` session owns conversion); the chrome
formats spacing, not quantities. No change to `pointerMove`'s
once-per-event contract, and no reading mid-drag camera state into it.

**D12 room.** The same channel is where an idle coordinate readout and
`4.5`'s numeric-entry-mid-drag would read; widening a per-event return is
the backwards-compatible direction.

### 3.11 — ExtrudeCrv reaches every curve, not the newest (filed from the 2026-08-10 usability evaluation, user-ordered "Do now")

**Evidence.** `crate/src/command/tools/extrude_crv.rs` resolves its target
as `document.curves().last()`, and its prompt says so honestly ("Extrusion
distance for the last curve drawn"). Draw two footprints and the first is
unreachable — the only route is redrawing it. `2.9` gives curves a pick and
typed `Delete`, but its brief scopes deliberately to selection and does not
retarget this tool; nothing else does either.

**What done looks like.** When exactly one curve is selected (`2.9`'s
slot), ExtrudeCrv extrudes it; with no curve selected it falls back to the
last drawn, unchanged. The prompt names which target it has ("selected
curve" / "last curve drawn"), so the behaviour is legible before the
distance is typed. Target resolution lives in one named helper the tool
calls, host-tested in the tools' own test module against both paths, plus
the refusal below.

**Must not.** No multi-curve extrude: a selection holding several curves is
refused with the count named (D29's honesty pattern — silently taking one
of N is the lie this tool just stopped telling about `last()`). No edits to
`2.9`'s files (`wasm_api.rs`, `pick.rs`): this row consumes the selection
the core already exposes to tools. No change to the curve store or
`Document`.

**D12 room.** Selected-else-last is the resolution a future Loft/Sweep
reads; keeping it in the named helper makes those tools readers of one
rule, not owners of a third copy.

### 1.10 — aim-and-type: a bare number becomes a distance (filed from the second 2026-08-10 usability evaluation, user-ordered "Do now")

**Evidence.** `crate/src/command/session.rs` rejects `ParsedInput::Number` at
a point prompt ("a number at a point prompt is a length along a locked
direction. There is no direction yet — see the module docs"), and the module
docs reserve the input under D12 for "Phase 3's direction lock". Phase 3 has
shipped — the acquisition loop, the rubber band and Ortho all exist since
`3.4` — so the direction exists on every pick after the first; the
reservation was honoured and never redeemed, and no row redeemed it. This is
Rhino muscle memory row one: aim with the mouse, type `3.5`, Enter. Today
every wall of known length is typed as `r3.5<0` or picked by snap.

**What done looks like.** At a point prompt with a base point
(`Session::last_point`) and a live acquired preview, a typed bare number
resolves to base + length along the rubber-band direction — the *constrained*
direction, so Ortho/Planar are already applied — and, after `1.7`, the number
reads in the display unit like every other unsuffixed length. With no
direction yet (first pick of a command, pointer never over the canvas) the
refusal stays, its sentence updated to say what supplies a direction. The
resolution is host-tested in the session's own test module; the direction
reaches the pure session by an explicit seam (an argument or a stored
last-preview fed per event — decide and record which), never by the session
seeing the pointer.

**Must not.** No unit arithmetic of its own — the `1.7` dep is semantic:
typed lengths must already read in the display unit, or this row ships the
1000× trap a second way. No constraint re-derivation: the direction is the
rubber band's, constraints applied by `Acquire` as today. Do NOT redeem the
sibling reservation (`<45`, `AngleWithoutDistance`) here — its length comes
from the cursor, not from typing, and it stays reserved. No per-frame
boundary crossings (invariant 6): whatever carries the direction rides the
existing per-event returns. The `PERF-1` dep is contention ordering on
`wasm_api.rs`, not semantics.

**D12 room.** Rhino's compound locks (type a distance, then `<45`, both
held) extend the same `Answer` plumbing without moving this path; the seam
that hands the session a direction is the seam a distance lock would reuse.

### 3.12 — drawn curves become snap sources (filed from the second 2026-08-10 usability evaluation, user-ordered "Do now")

**Evidence.** `crate/src/command/acquire.rs#pub fn point` documents that
"`solids` is what the pointer may snap to", and the `Snapper` beneath it
walks `Topology` shells only. Since `3.5` a drawn Polyline or Rectangle is a
first-class document object that renders (`3.8`) and saves (`F1b`) — and it
offers no End/Mid/Near candidate, so the oldest workflow in CAD, draw the
setting-out grid first and build to it snapping as you go, does not exist.
`2.9` (curve pick) and `1.9` (readout) circle the gap; neither files it.

**What done looks like.** `Acquire::point` and the snap walk beneath it take
the document's curves beside the topology; End/Mid/Near candidates come from
curve segments under the same kind-priority-then-pixel ranking (`3.0`'s),
sources merged, so a curve End beats any Near exactly as a solid End does.
The snap marker path is unchanged — a hit is a hit whatever its source.
Host-tested: candidates from a known polyline at known screen positions, and
a solids-only regression showing the ranking unmoved.

**Must not.** No `Intersection` snap kind — `3.0`'s docs defer Int pending
the curve/curve predicate (`0.4g`/`0.2b` territory), and curves do not change
that. No change to "a snapped point is never then constrained" (the acquire
module's documented rule). No second copy of curve geometry retained — read
the document's store. Curve *pick* is `2.9`'s (the shared hit-test lands
there first; that dep is semantic, `1.10`'s is the `acquire.rs`/`wasm_api.rs`
ordering).

**D12 room.** `F7a` lands imported DXF linework as document curves, so
import inherits snapping with zero further work — this row is half of what
makes trace-the-survey real. Near on arc segments follows whenever a curved
kind lands (D17), as a new segment source under the same ranking.

### 1.11 — command-line history, completion and chips (filed from the second 2026-08-10 usability evaluation, user-ordered "Do now")

**Evidence.** The Phase 1 checklist records that the autocomplete dropdown,
ArrowUp history and clickable option chips were "explicitly out" of `1.3`
and "still have no row of their own — they are affordances over
`PromptState` and need no further Rust". They are also half of the
discoverability finding from the same evaluation: mid-command keywords
(`Close`, `Undo`, `Diameter`, `3pt`…) render as static hint text the user
must retype, and after `1.6` the `Units` verb — the one that defuses the
bare-number trap — is discoverable from nothing on screen.

**What done looks like.** ArrowUp/ArrowDown at an idle prompt walk this
session's submitted inputs (Rhino's recall); while a prompt offers keywords,
they render as clickable chips that submit the keyword's full text, and
typing offers completion over the same list. All of it reads the
`PromptState` mirror the component already receives; nothing new crosses the
boundary and `state.svelte.ts` is untouched.

**Must not.** No Rust and no `state.svelte.ts` edit — if an affordance turns
out to need either, stop and report: the Phase 1 claim this row is built on
is then false and the row re-scopes rather than silently widening. No
resolution in the chrome: a chip or a completion *submits text* and the
session keeps sole ownership of prefix matching and ambiguity (`registry`'s
`Match` stays the one resolver). No keyboard-map changes — chords are
`2.7`'s, and ArrowUp must yield to an open completion list before history.

**D12 room.** Idle command-*name* autocomplete needs the registry list to
cross the boundary (one future listing export, `wasm_api.rs`-owned, tail
territory) — write the dropdown to take its candidate list as an input so
that source slots in without a rewrite.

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
   frozen) and tick your checkbox — or date your `###` heading, for a `TOOL-*`
   row — in this file when done. That is how the next session knows where
   things stand.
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
open question now lives as a `decide` row in `.aurora/ideas.tsv`, which
`./scripts/task.sh lint` prints in full and every session's final message
re-reports (D18).
