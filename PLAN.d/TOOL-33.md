### TOOL-33 — register `3.6`'s three tools at the boundary (filed by `3.7`, 2026-08-08) — done 2026-08-08

**Evidence, measured by `3.7`.** `command_registry` in
`crate-wasm/src/wasm_api/commands.rs#fn command_registry` is the only place a tool becomes a
name the user can type, and it is not in `crate/src/command/tools`. So `3.3`
shipped `Box` and `ExtrudeCrv` complete, tested and merged, and **neither was
typeable**: `3.7` found the registry still holding `Line` and `ZoomExtents`
only, a day later, and registering them was work its own brief had not
anticipated needing. `3.6` builds `Polyline`, `Rectangle` and `Circle` into the
same directory and hits the same wall.

**What done looks like.** Each of the three is registered through
`crate/src/command/tools/runner.rs#pub fn register`, beside the three already
there, and typing its name at the command line starts it. That is the whole
row — it is three lines and a doc-comment update, and it is filed as a row only
because no other row may edit this file.

**Must not.** Do not register a name whose tool is not merged: a spec in the
registry with nothing behind it is a command that starts, asks nothing and never
ends, which is the failure `register` takes both halves in one call to prevent.
If `3.6` shipped only two of the three, register two. Do not touch anything else
in `wasm_api.rs`; `1.5` is queued behind this row for the same file.

**D12 room.** None needed — a registered name is an accepted input, and
accepting one is the backwards-compatible direction.

**Shipped as written.** All three of `3.6`'s tools were merged, so all three are
registered, and the list is now grouped curve-tools-then-element-tools rather
than by ship date — `Line`, `Polyline`, `Rectangle`, `Circle`, `BoxTool`,
`ExtrudeCrv`. That reorder is safe and stays safe: a `CommandId` is issued on
insertion, is opaque, lives only for the run, and nothing dispatches on one —
`crate-wasm/src/wasm_api/commands.rs#fn perform` matches the canonical *name*. Abbreviation
was checked against the whole set: `l`, `p`, `r`, `c`, `b`, `e` and `z`/`ze` each
resolve to exactly one command, so no existing input became ambiguous.

**The one thing the next agent on this file must know: none of the above is
covered by a host test, and cannot be.** `wasm_api.rs` is `wasm32`-gated, so
`cargo test` never links it and D40 forbids a `#[cfg(test)]` module inside it —
`cargo check --target wasm32-unknown-unknown` is the whole gate a change here
passes. What *is* tested is the same six-tool registration performed against a
real `Registry` from a pure module: `crate/src/command/tools/runner.rs#fn new`
registers this exact name set and `expect`s every insert, so a name this function
could not insert would be red there. That is evidence about the names, not about
this call site, and the distinction is the reason `3.3`'s two tools sat
unreachable for a day with a green board.

