### TOOL-50 — every `impl Tool` must be reachable from the registry (promoted from `IDEA-150`, 2026-08-08) — done 2026-08-08

**Evidence.** `crate-wasm/src/wasm_api/commands.rs#fn command_registry` is the only place a
tool becomes typeable, and it is wasm32-gated: no runner executes it (`cargo
check` type-checks it at best), and D40 bars a `#[cfg(test)]` beside it. So a
tool left out of the list fails **silently, with a fully green board** —
measured, not hypothesized: `3.3`'s Box and ExtrudeCrv sat unreachable for a
day until `TOOL-33`, found by chance. Today the function registers all six
tools (`Line`, `Polyline`, `Rectangle`, `Circle`, `BoxTool`, `ExtrudeCrv`);
this row is the regression guard for the seventh, in `TOOL-29`'s shape.

**What done looks like.** A host-side source-scan test,
`crate/tests/registry_reachability.rs`, pairing the two locations the way
`crate-wasm/tests/shaders.rs` pairs each `.wgsl` with a pipeline (`TOOL-18`):

- Discover implementors by scanning `crate/src/command/tools/*.rs` for
  `impl Tool for <X>` (directory read, so a new tool file is covered the
  moment it exists — `TOOL-18`'s property).
- Require a matching `register::<X>` token in `crate/src/wasm_api.rs`.
- Watch both failing directions against synthetic fixtures (`TOOL-2`'s rule —
  a guard that has never failed is not a guard): an implemented-but-unregistered
  tool must go red, and a registered-but-nonexistent type must go red.

**What it must not do.** No proper Rust parsing — a token/regex scan over
source text is the established, sufficient pattern (`crate/tests/purity.rs`,
`crate-wasm/tests/shaders.rs`). Do not compile, link or execute `wasm_api.rs`. Do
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

