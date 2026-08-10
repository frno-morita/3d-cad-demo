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

