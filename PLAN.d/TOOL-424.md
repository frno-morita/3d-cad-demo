### TOOL-424 -- terrain.rs: export the grid-perimeter ring rule as a host-tested kernel function -- TOOL-368's fix sits in a wasm-gated caller (D40: no host test can reach it) and seed.rs#terrain_boundary mirrors it

Filed by kirkenes.20260817-200405-fef on 2026-08-17 via `task.sh file` (TOOL-98).
The heading shape is D71's; the four sections are the task-proposal skill's,
and filling them is still the session's work -- the command mints, writes and
lints, it does not invent design notes.

**The evidence.** `build_terrain_solid` refuses `ChordOffSurface` past
`Tolerance::join()` (`crate/src/kernel/ops/terrain.rs`, the loop at 308-314),
and the ring that satisfies that gate by construction — the grid's perimeter
walked one sample at a time, deviation exactly 0 — is now written out **twice,
in two crates**, with no host test on either copy of the *rule*:

- `crate/src/geometry/seed.rs#fn terrain_boundary` — pure, but hardcoded to the
  showcase profile's own extent, so it is a fixture rather than the rule;
- `crate-wasm/src/wasm_api/objects.rs#fn tile_boundary` — TOOL-368's fix
  (2026-08-17), the general form, and **unreachable from `cargo test`**: the
  whole module is target-gated at `crate-wasm/src/lib.rs#mod wasm_api`, which
  per D40 also forbids a `#[cfg(test)]` module inside it.

That gap is not hypothetical: it is exactly why the four-corner ring shipped
broken and TOOL-368 was needed. `ImportTerrain` refused every rough-edged tile
— measured `ChordOffSurface { corner: 0, deviation: 2.25 }` on a 5×4 tile with
a rough south edge — and no test in the repo could see it. TOOL-368 had to
verify its own fix with a **throwaway** host probe replicating the ring beside
the builder, deleted before its commit, because it owned no file that could
keep it. The proof of the fix therefore does not exist in the tree.

**What done looks like.** `crate/src/kernel/ops/terrain.rs` exports the rule —
say `pub fn grid_perimeter_ring(grid: &Heightfield) -> Vec<DVec2>` — returning
the kept grid's perimeter anticlockwise about `+Z`, one corner per sample, in
the grid's parameter space, open for the builder to close. It lives beside
`build_terrain_solid` because it is that function's own precondition, stated
constructively. Host tests in terrain.rs's existing `mod tests` pin the rule as
a mathematical invariant, this repo's style — not a shape:

1. every returned corner is a sample coordinate, `k as f64 * dx` / `k as f64 * dy`
   **bit-identically** (assert equality against the index form, not a tolerance:
   the exactness is what makes the deviation zero, and the north/west runs must
   use `(last − i)` rather than `width − i·dx`, which differs in the last bit
   for a non-power-of-two cell size such as a 30 m DEM);
2. `chord_deviation` over every chord of the returned ring is exactly `0.0`, on
   a grid with relief on all four edges — the claim the gate is checked against;
3. `build_terrain_solid` on that ring builds, and `validate_solid` reports no
   defects, where the four-corner parameter box refuses — the TOOL-368 fixture
   as a permanent regression pin;
4. the corner count is `2·(cols−1) + 2·(rows−1)` with no repeat, so
   `DegenerateEdge` cannot fire on the ring's own shape.

**What it must not do.** Do **not** re-route the two existing callers in this
row: `crate/src/geometry/seed.rs` is TOOL-414's file and
`crate-wasm/src/wasm_api/objects.rs` is owned by TOOL-343, TOOL-369 and
TOOL-414 — three live rows, so widening this row's `files:` column to reach
them buys three dep edges and a serialisation for a two-line call change.
Collapsing each mirror onto the exported function is the natural work of
whoever next claims those files, and both copies already say in-comment that
they are mirrors that must stay in step. Do not change the gate itself: the
chord check and its `join` band are correct and are what this function is
written to satisfy. Do not "optimise" the ring by emitting fewer corners —
sub-sampling reintroduces exactly the deviation TOOL-368 removed.

**The extension it leaves room for (D12).** F9b's non-box **survey** boundary
import ring: it arrives through the same resample-to-the-grid rule, so the
exported function is the general mechanism and a survey ring becomes
"resample this polyline to the grid" against the same precondition rather than
a second rule. Naming it in the kernel is also what lets `crate-service`
(TOOL-295/296's headless driver) build a terrain solid without duplicating the
walk a third time.

**A cost this row should record while it is in the file.** Measured 2026-08-17
(release, whole `build_terrain_solid` call, ring from this walk): 508 corners /
128² grid 4.4 ms, 2044 / 512² 84 ms, 4092 / 1024² 295 ms, 8188 / 2048² 1.16 s.
Quadratic in the ring, dominated by the builder's pairwise self-intersection
check — the loop raising
`crate/src/kernel/ops/terrain.rs#SelfIntersectingRing` — which is acceptable as
a one-time import cost and out of scope here, but the numbers belong beside the
rule so the next reader of that loop has them.
