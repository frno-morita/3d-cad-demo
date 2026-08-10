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

