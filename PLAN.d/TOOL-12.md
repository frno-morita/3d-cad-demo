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

