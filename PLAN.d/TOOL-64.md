### TOOL-64 — the wasm surface splits into per-domain modules (user-ordered from the 2026-08-10 orchestration evaluation) — done 2026-08-11

**Evidence.** 20 of the 26 not-done rows name `crate/src/wasm_api.rs` in their
`files:` column (measured 2026-08-10), so under D66's overlap rule the board's
whole frontier serializes into one ~15-deep chain: ~5 claimable rows today,
then 2. D62's migration targets 5–20 parallel agents; the contention defeating
that target is the *file*, not the logic — the export surface already falls
into distinct domains (document/file IO, command+tool plumbing,
selection/gumball, exporters, view/camera) that different rows edit for
different reasons.

**What done looks like.** `crate/src/wasm_api.rs` becomes per-domain modules
under `crate-wasm/src/wasm_api/` (the claimer names the exact partition —
document/commands/selection/export is the shape the evidence suggests), every
module still wasm-gated behind the unchanged `mod wasm_api` declaration; no
exported signature changes — this is code motion, and the chrome must not
notice. Downstream rows' `files:` columns are re-pointed at the module each
actually edits (the 18 chain rows from `1.8` through `3.12` — `TOOL-56` and
`PERF-1` included — while `SETUP-3`'s entry becomes the directory), with
`task.sh lint` green after the
re-point — finer ownership is the row's entire product. The two path-anchored
tests follow the layout and keep their teeth:
`crate/tests/registry_reachability.rs#fn wasm_api_dir` hardcodes the source
path (a runtime-resolved function since D75, and a *directory* since this row), and
`crate/tests/purity.rs#const BOUNDARY_MODULES` lists boundary
filenames — widen each to the new layout, never into a no-op.

**Must not.** `lib.rs` stays closed (`SETUP-3`'s alone): the split registers
through `wasm_api/mod.rs`, and the `#[cfg(target_arch = "wasm32")]` gate moves
nowhere. Do not move logic across the purity boundary — the pure-half
extraction is `TOOL-56`'s row, deliberately sequenced after the usability
tranche so the move carries finished producers, and the manifest split is
`SETUP-3`'s; this row must leave both exactly as findable as before. D29
mirrors stay in the wasm surface with `MIRRORS` intact (`TOOL-62` lands first
— hence the dep).

**One stale line to fix while the mirrors move** (found by `TOOL-62`,
2026-08-11). The mirror section's header in `wasm_api.rs` still told its reader
that nothing checks a mirror against its kernel type, and that a rename or a
reorder "is still silent". Both were true when D29 wrote them and false since
`1.3` shipped
`crate/tests/purity.rs#fn every_mirror_matches_the_pure_type_it_mirrors`. That
is not a cosmetic staleness: this paragraph is what a session *adding* a mirror
reads, and it said no registration is owed — which is exactly how `F5b`'s two
DXF enums stayed out of `MIRRORS` until `TOOL-62` put them there. Whichever
module the section lands in, it should say instead that a new mirror owes a
`MIRRORS` row in the same edit. **Done**: the section is
`crate-wasm/src/wasm_api/mirrors.rs`'s module header, and the bullet now states the
duty and names the row that measured the cost of its absence
(`crate-wasm/src/wasm_api/mirrors.rs#no registration was owed`).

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

