# History — the parallel-development era and the D8/D9/D25 long-form decisions

Moved here verbatim from `PLAN.md` by **TOOL-382 on 2026-08-17** — frozen, not
deleted, under the D32 (`BASELINE.md`) / D68 (`SESSIONS.md`) precedent: the
text says why it left, and nothing below teaches a live rule. What was cut and
why:

- The `## Parallel development (multi-agent)` block's done-era prose: the
  `SETUP-1`/`SETUP-2` checklist (both done 2026-08-05), the "Notes on the
  non-obvious tasks" bullets (written against the pre-D70 hand-kept board
  order they criticise; the rows they name are long done), and the entire
  `RECUR-IDEAS` mechanism section (retired 2026-08-08 under D41/D42; the live
  procedure for a user-ordered ideas pass is `.opencode/command/ideas-pass.md`
  and `.aurora/ideas.d/README.md`). `PLAN.md` keeps the section's live rules
  in place: the task-graph/claiming paragraph, "Collision risk — what
  concurrency costs since D75", the orchestration-tax measurement, the
  Wave 2.5 briefs, the F-track, and the agent rules.
- The `### D8`, `### D9` and `### D25` long-form decision narratives. The live
  rule of each is its one-line `| D<n> |` row in `## Decision log`; what
  follows is the founding rationale, moved so a fresh reader of the decision
  log can tell which prose still binds without reading every tail.

Citation discipline follows the mover rule (`scripts/check_citations.sh` scans
`PLAN.d/*.md`): every code citation below is re-checked by the gate, so an
anchor that rots here fails the same as one in a live brief. One line-number
citation in the D9 narrative (primitives.rs:103, whose file is gone) is kept
as written but un-cited — plain prose, not a backticked citation — since
re-pointing it would falsify the record and the line-number leg reads every
live `PLAN.d/` file.

---

## The D8/D9/D25 long-form decision narratives (from `## Decision log`)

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
  retires the 1% volume tolerance at primitives.rs:103 (a line number kept as written in 2026-08, un-cited: the file it numbered is gone).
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


---

## The done-era prose of `## Parallel development (multi-agent)`

The three cut blocks below sat inside that section, between the live
task-graph/claiming paragraph and the live "Collision risk" subsection.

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

