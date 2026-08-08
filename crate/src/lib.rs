//! Aurora core.
//!
//! Coordinate system: **Z-up**, right-handed, one unit = one metre (CAD
//! convention, as in Revit/AutoCAD/Rhino). Footprints are drawn in the XY plane
//! and extruded along +Z.
//!
//! Every module below except `renderer`, `scene` and `wasm_api` is
//! platform-independent and unit-tested with plain `cargo test`. Everything
//! touching WebGPU or the DOM is gated to `wasm32`, so host test runs never
//! build the GPU stack — that is what keeps `cargo test` at ~1s.
//!
//! **This file is closed.** Module registration happened once, in `SETUP-1`;
//! every module the roadmap calls for is already declared here, with an empty
//! stub file behind it. No further agent may edit `lib.rs` — it is the worst
//! merge-conflict magnet in the repo. Add submodules to the relevant `mod.rs`
//! instead.

pub mod camera;
pub mod command;
pub mod cplane;
pub mod geometry;
pub mod gumball;
pub mod kernel;
pub mod model;
pub mod persist;
pub mod pick;
pub mod snap;
pub mod uniforms;

#[cfg(target_arch = "wasm32")]
mod renderer;
#[cfg(target_arch = "wasm32")]
mod scene;

#[cfg(target_arch = "wasm32")]
mod wasm_api;

#[cfg(target_arch = "wasm32")]
pub use wasm_api::*;
