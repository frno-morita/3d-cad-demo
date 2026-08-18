# Aurora — roadmap summary

A human-readable summary of what has shipped and what the long-term
programme is, kept as tables so successive snapshots can be compared over
time.

**This file is a generated snapshot, not a live source.** The live truth is
the board — `.aurora/tasks.d/`, read via `./scripts/task.sh status` /
`next` / `roadmap` — and [`PLAN.md`](./PLAN.md) (phase checklists, the D102
long-horizon map, the decision log). Agents do not update this file as part
of ordinary task work: dedicated, user-ordered runs regenerate or amend it
(see "How to regenerate" below), and every such run appends one row to the
snapshot history at the bottom, so staleness is dated and visible rather
than silent.

Generated 2026-08-18 at commit `9cd0a82` (TOOL-499, first generation).

## Where the project stands

Aurora is a working v0 browser CAD: a pure-Rust B-rep kernel (f64, explicit
tolerances, validated topology) behind a WebGPU renderer, driven Rhino-style
from a typed command line with thin Svelte chrome. You can model massing
solids and walls with hosted openings on levels and construction planes,
import DEM terrain and DXF curves, cut live sections, and export to
glTF/OBJ/STL/DXF/IFC. 2,274 kernel tests pass on the host; the board has
delivered 489 rows since 2026-08-04.

## Shipped

Status legend used throughout: **shipped** (landed and gated), **in flight**
(on the live board), **horizon** (mapped, not yet opened).

| Milestone | Status | What it delivered |
| --- | --- | --- |
| Phase 0 — substrate | shipped (2026-08-06, `GATE`) | Tolerance model, geometry traits (`Line`/`Arc`/`Plane`), stable topological naming, B-rep arenas + 16-invariant validator, extrude, tessellation to render space, semantic model (IFC-aligned classes), f64 migration, overlay pipeline |
| Phase 1 — command line | shipped (2026-08-07) | Parser (options, abbreviations), registry, modal tool session, undo history, `CommandLine.svelte` — typed-first like Rhino |
| Phase 2 — selection | shipped (2026-08-12) | Ray picking, click/marquee semantics, stable object handles, visibility, outlines, object panel, names, colours |
| Phase 3 — snaps + drawing tools | shipped (2026-08-08..11) | Osnaps with one-shot overrides, Ortho/Planar constraints, `Line`/`Polyline`/`Rectangle`/`Circle`/`Box`/`ExtrudeCrv`, rubber-band preview, Draw toolbar row |
| Phase 4 — gumball | shipped (2026-08-11) | Screen-constant transform widget; drag is a model edit; typed `Move`/`Copy` (`Rotate` since; `Scale`/`Mirror`/`Array` on the board) |
| Phase 5 — named CPlanes | shipped (2026-08-12) | `CPlane World/3Point/Object/Elevation/Named`, unified with `model::Level`, grid follows, toolbar indicator + dropdown |
| Phase 6 — planar booleans → openings | shipped | `kernel::ops::offset` + `subtract`; `Wall` + hosted `Door`/`Window` openings cut by the boolean; `Trim`/`Extend`/`Offset` commands |
| Phase 7 — parametric BIM, first slice | shipped | Recipes on derived elements, regeneration, `replace_recipe` parameter edit, recipe survives save (`Box Parametric=Yes`); full parametric save round-trip still on the board (TOOL-437/438) |
| Persistence F-track | shipped | Chunked container save/load/autosave + recovery, glTF/OBJ/STL/DXF/IFC4 (deterministic Part 21, stable GlobalIds)/JSON export, 2D plan export, DXF import — `PERSISTENCE.md` is the reference |
| Terrain / site track | shipped | ASCII-grid DEM import as heightfield terrain, model-origin policy at site scale, `Drape`, `Contour`/`ContourLabel`, `SiteLocation` georeference (EPSG + datum), undo-ring byte budgets |
| Quantities + service seed | shipped | Quantity takeoff (`model/quantities.rs`) + `SchedulePanel`; `aurora-service` headless replay of typed command scripts (TOOL-295) |
| Phase 8 — presentation, first slices | shipped (2026-08-17..18) | Tone map + procedural sky + edge overlay (TOOL-409), terrain contour rings (TOOL-410), SSAO chain (TOOL-411); `/perf` counters + perf baselines |
| Multi-agent orchestration | shipped (continuous) | `task.sh` board with atomic claims, isolated workspaces, landing rebase + re-gate, stats telemetry — how this repo is actually built |

## In flight — the live board

Coarse themes, not a row list (the board is the row list: 40 available, 75
blocked, 1 claimed today). Pinned by the user: **TOOL-426/TOOL-427** — two
terrain trust-killers (off-origin projection error; silent corruption under
terrain Move) that gate a wide slice of the graph.

| Theme | Status | Representative rows |
| --- | --- | --- |
| Trust: nothing silent | in flight | Save-path validation quarantine (TOOL-439), mutation revalidation (TOOL-464), the two pins above |
| Presentation look chain | in flight | SSAO budget verification (TOOL-436, claimed), sun shadow map (TOOL-412), Display toolbox (TOOL-413), house-on-terrain seed (TOOL-414), solar study (TOOL-415), high-res snapshot (TOOL-430), materials v1 (TOOL-432) |
| BIM data floor | in flight | Space quantities (TOOL-453), property pen `SetProperty` (TOOL-455), standard psets (TOOL-456), classification (TOOL-458), deterministic IFC re-export (TOOL-454) |
| Parametric language | in flight | Document params (TOOL-449), expressions (TOOL-450), batch regen (TOOL-451), `RecipeEdit` grammar verbs (TOOL-448), option sets (TOOL-483) |
| Kernel correctness debt | in flight | Arc-ring containment sweep correction (TOOL-323), chord-blindness contracts (TOOL-352), curvature-derived validator sampling (TOOL-441) |
| Engine performance ladder | in flight | Culled-slot fix (TOOL-466), damage-gated present (TOOL-467), render bundles (TOOL-473), instancing/storage buffers (TOOL-474), buffer arenas (TOOL-475), scene BVH (TOOL-476) |
| Reach | in flight | Versioned deploy + release cadence (TOOL-468), read-only share link (TOOL-471), DXF import partial-accept (TOOL-463), Explode (TOOL-419/420/421/422) |

The current critical path (longest dependency chain on the board) runs
through the agent-facing service: params → expressions → option sets →
quantities verb → diff → command-grammar schema → **agent harness**
(TOOL-448 → 449 → 483 → 484 → 296 → 297 → 487).

## The long-term horizon (D102, decided 2026-08-18)

Aurora aims at excellence with **performance** and **agentic** as
first-class pillars beside correctness: beat the incumbents where they are
weak, rival them where they are strong. No revenue deadline; the forcing
functions are released artifacts (every phase ships something a user can
touch), the parity scorecard, and CI budget gates. Eight product arcs, each
a programme head on the board — deps order them, so this is a map, not a
schedule:

| Arc | Aim | Status |
| --- | --- | --- |
| Proof | The site-first wedge end-to-end, released: link → DEM → massing → planning set | in flight |
| Truth | Nothing silent, data you can submit: validation on every path, deterministic IFC, the data floor | in flight |
| Reach | Releases, share links, open format/grammar spec | in flight |
| Language | The Grasshopper-asymmetric programme: params/expressions/options, replayable tapes, agent harness, generative search — solver loops never enter the tape | starting |
| Presence | The Enscape-asymmetric programme: browser-first render engine ladder, vegetation, tiled terrain; performance-first, not photoreal-chase | starting |
| Depth | The Rhino programme: the kernel carrier ladder below | horizon |
| Scale | District-level performance and collaboration on the deterministic-format substrate (server = sibling repo) | horizon |
| Empire | The Revit programme, entered last and from strength: types, CI-for-buildings audit, sheets/schedules/revisions | horizon |

Kernel carrier ladder — proven-before-open; every unbuilt cell keeps a typed
refusal:

| Rung | Scope | Status |
| --- | --- | --- |
| K0 — gate integrity | Mutation revalidation, replay determinism, planar perf baselines | in flight |
| K1 — arc-complete planar | Arc profiles through extrude/tess/validate (TOOL-478); planar face-split boolean — hip roofs, junctions (TOOL-480) | horizon |
| K2 — single curvature | Cylinder, cone; opens on K1's acceptance matrix | horizon |
| K3 — double curvature | Sphere, torus, ellipse; certified iterative distances (TOOL-488) | horizon |
| K4 — swept/revolved | Rotational carriers; the dome certifies here (TOOL-489) | horizon |
| K5 — tangency | Fillet/blend as recorded tangency, never queried (TOOL-490) | horizon |
| K6 — boxed geometry | NURBS/SSI by doctrine decision, not drift (TOOL-491) | horizon |

Parity scorecard (each criterion is an acceptance test, measured per release
once the release cadence lands — the full version is in `PLAN.md`):

| Versus | Mode | "We rival them" means |
| --- | --- | --- |
| AutoCAD | full | Documented osnap/precision parity; dimensionally exact DXF; survey-accurate plan unaided |
| Enscape | asymmetric | Named site-scale scene at 60 fps in a browser tab on mid hardware |
| Grasshopper | asymmetric | Canonical GH definitions as readable, replayable tapes; an LLM authors one through the schema harness |
| Revit | thin, then full | A planning set accepted by a real authority; IFC drops pass external validation |
| Rhino | full, last | Reference envelope canon re-modelled and round-tripped; daily-Rhino-user sign-off |

## How to regenerate

A dedicated, user-ordered run (never a side effect of another task). The
run-mode start menu's **"Refresh ROADMAP.md"** row starts one — it loads the
`roadmap-refresh` skill, which wraps the procedure below in the board's
claim discipline (a refresh run files and claims a one-off row owning this
file) — and a typed order naming this file does the same:

1. `./scripts/task.sh roadmap` — counts, pins, critical path (never re-derive
   these by hand).
2. `pnpm test:core:quiet` — the `TOTAL:` line.
3. Re-read `PLAN.md`: the phase checklists, "The long horizon", new decisions.
4. Amend the tables above — flip statuses, add landed milestones, retire
   themes the board has closed — and update the "Generated" line.
5. Append one row to the snapshot history below. Do not rewrite old rows.

## Snapshot history

One row per regeneration, appended at the bottom — the over-time record.

| Date | Commit | Tests | Board done/available/blocked/claimed | Note |
| --- | --- | --- | --- | --- |
| 2026-08-18 | `9cd0a82` | 2274 | 489 / 40 / 75 / 1 | First generation (TOOL-499) |
