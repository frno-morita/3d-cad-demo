//! Aurora's GPU/DOM boundary: the WebGPU renderer and the JavaScript API.
//!
//! Everything here may name `wgpu`, `wasm-bindgen`, `web-sys` and `js-sys`;
//! nothing here may hold geometry, topology, tolerance or camera math. That is
//! AGENTS.md invariant 1, and since `SETUP-3` it is the manifest that says so:
//! the pure half is a separate package (`aurora-kernel`, the `aurora` crate)
//! which this one depends on, so the edge only runs in this direction.
//!
//! **The three modules are still gated to `wasm32`**, exactly as they were in
//! the single crate's `lib.rs`, and for the same measured reason: a host
//! `cargo test` must not build the GPU stack. What changed is what a gate can
//! no longer be asked to do — before the split, a `cfg_attr(target_arch =
//! "wasm32", ...)` in a pure module reached `wasm_bindgen` through the same
//! manifest and only `crate/tests/purity.rs` could see it. Now the pure modules
//! are in a package that does not have the dependency to reach.
//!
//! Two consequences of the gate that the tests here depend on:
//!
//! * On the host this crate is an **empty library**. `cargo clippy
//!   --all-targets` on the host therefore reads none of it; the wasm32 clippy
//!   leg of `task.sh done` is what lints these files, and it is not optional
//!   (`TOOL-31`).
//! * **No `#[cfg(test)]` module belongs in any file here** (`D40`): nothing
//!   compiles it on this target, so such a test silently does not exist. Logic
//!   that wants a test goes in the kernel, where `cargo test` runs it.
//!   `crate/tests/purity.rs` checks both halves of this by reading the files.
//!
//! Like the kernel's `lib.rs`, this file is a registration point and nothing
//! else: add a submodule to `wasm_api/mod.rs`, not a module here.

#[cfg(target_arch = "wasm32")]
mod renderer;
#[cfg(target_arch = "wasm32")]
mod scene;

#[cfg(target_arch = "wasm32")]
mod wasm_api;

#[cfg(target_arch = "wasm32")]
pub use wasm_api::*;
