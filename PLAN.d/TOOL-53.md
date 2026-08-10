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

