# Aurora — baseline snapshot as of 2026-08-05

**This file is history, not current state.** It records what the repo contained at
commit `d283600 [WIP]: Initial commit.` (2026-08-05 14:04:44 +0200), before any
task on the board had landed. Nothing below is a claim about the tree you are
reading now.

It lives here because it used to sit in `PLAN.md` under the heading `## Baseline:
what exists today`, where the heading promised currency the content could not
keep: by 2026-08-07, three of its seven gaps had been closed and the list still
described them as open, and a fourth had been quietly rewritten in place. **D32**
(see `PLAN.md`'s decision log) moved it here rather than delete it, so that a
dated snapshot could stop pretending to be a status page and become an ownable
file like any other.

**Where current state actually lives:**

- `./scripts/task.sh status` — what is done, claimed, blocked and available.
- `PLAN.md`, `## You are here` — the prose current-state record.

**The line-number citations below are frozen and deliberately unmigrated.** They
describe the tree at `d283600` and were verified against it on 2026-08-07 — all
six resolve exactly. Re-anchoring them to today's symbols under D24 would be
fiction, because the code they point at has moved or gone. This file is outside
the citation gate (`IDEA-80`): `scripts/check_citations.sh` scans `PLAN.md`,
the `PLAN.d/` briefs (D71) and source comments (`TOOL-92`) — never this file.
(It read `PLAN.md` alone when that sentence was written; the *conclusion* has
held through both widenings, the stated reason had not.)

## The snapshot

Verbatim as written on 2026-08-05. Annotations added later are marked as such and
never edit the original text.

Working: wgpu/WebGPU renderer with Depth32Float, 4x MSAA + 1x fallback,
procedural `fwidth` grid with distance fade, per-object dynamic-offset uniforms,
Z-up orbit camera with perspective/ortho + standard views + `fit_bounds`,
ear-clipping triangulation (concave-safe), polygon extrude, box/prism/plane
primitives, 32 host tests.

Known gaps as of baseline:

- No unprojection — `camera.rs` has `view_projection()` but no screen->world ray

  > **Closed by `0.7` (done 2026-08-05).** `camera.rs` gained `ray_from_ndc`,
  > `world_to_ndc` and `pixels_per_metre_at`, all f64; `3.0` (snaps) and `4.0`
  > (gumball) both consume them.

- `Scene::add_mesh` (`scene.rs:71`) uploads and **drops** `MeshData`, so nothing
  can be raycast
- Object ids are `Vec` indices (`scene.rs:83`) — deletion invalidates handles
- Only a `TriangleList` pipeline (`renderer.rs:491`) — no lines

  > **Closed by `0.8` (done 2026-08-06).** Two `LineList` pipelines shipped,
  > together with `MeshData::edges()`.

- `Object` (`scene.rs:53`) has no id, name, layer or visibility

  > **Amended in place before this file existed, preserved here as the record of
  > that edit:** the gap was later annotated "now split across tasks `2.1` (id)
  > and `2.3` (visibility, which lands on `Element`); the name already exists on
  > `model::Element` and layers are not a concept the repo has yet". That edit —
  > maintaining a dated snapshot as if it were current — is the rot D32 moved the
  > section out to stop, so it is recorded as an annotation rather than folded
  > into the bullet.

- `prism()` (`primitives.rs:33`) is a faceted N-gon; its test tolerates 1% error
  (`primitives.rs:103`) — will become an exact `Arc`-based cylinder
- No linter, formatter, or CI

  > **Closed by `TOOL-2` (done 2026-08-05).** `pnpm lint:core` runs
  > `clippy -D warnings` plus `cargo fmt --check`, and `.github/workflows/ci.yml`
  > gates every push.

**Bullets carrying no annotation had no closing event recorded when this file was
written (2026-08-07).** That is the only thing their silence means — it is not an
assertion that they are still open. Absence of an annotation is a gap in this
file's history, not a statement about the current tree; check the live records
named above. Annotations are append-only statements about events that already
happened, which is what lets them be added without this file starting to claim
currency again.
