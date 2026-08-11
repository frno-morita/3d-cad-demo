//! Command framework: registry, parser, modal session state machine, undo.
//!
//! Per decision **D1** this all lives in Rust and is pure, so `pnpm test:core`
//! covers it. The Svelte layer renders the prompt widget and nothing more; it
//! **pulls** state after each input, as Rust has no push channel into JS.
//!
//! | Module | Task | Contents |
//! | --- | --- | --- |
//! | [`registry`] | 1.0 | Names, aliases, prefix matching |
//! | [`parser`] | 1.0 | Coordinates, options, angles, distances |
//! | [`session`] | 1.1 | Modal state machine emitting `PromptState` |
//! | [`history`] | Phase 1 | Undo/redo, one record per completed command |
//! | [`constraint`] | 3.1 | Ortho + Planar, applied to an acquired point |
//! | [`tools`] | 3.2 | The `Tool` contract, its runner, and `Line` |
//! | [`acquire`] | 3.4 | Pointer ray -> snap, else CPlane + constraints |
//!
//! [`constraint`] is the odd one out: it holds no state machine and knows
//! nothing about a `Session`. It is the pure step between the point a Phase 3
//! tool acquired and the point it stores, so it lives beside the tools that will
//! call it rather than in `geometry/`.
//!
//! [`acquire`] is what decides *when* to call it, and it is here rather than in
//! `wasm_api/pointer.rs` — the module that owns the pointer events — because
//! **D40** forbids a `#[cfg(test)]` module inside a wasm32-gated one. Rhino's
//! snap-beats-Ortho precedence is a decision no compiler can check, so it lives
//! where `cargo test` reaches it.
//!
//! [`tools`] is where the rest of them meet: the session asks and resolves, a
//! tool decides what to ask and what to build, and the runner between them takes
//! the one undo record per completed command that [`history`] defines. It reads
//! the four modules above and modifies none of them.

pub mod acquire;
pub mod constraint;
pub mod history;
pub mod parser;
pub mod registry;
pub mod session;
pub mod tools;
