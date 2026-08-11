//! Aurora's kernel: the pure half.
//!
//! Coordinate system: **Z-up**, right-handed, one unit = one metre (CAD
//! convention, as in Revit/AutoCAD/Rhino). Footprints are drawn in the XY plane
//! and extruded along +Z.
//!
//! **Every module below is platform-independent**, and since `SETUP-3` that is
//! a property of the *package* rather than of this file: `crate/Cargo.toml`
//! names glam, bytemuck and log and cannot name wgpu, wasm-bindgen, web-sys or
//! js-sys, so a module that reaches for one fails to resolve on every target.
//! The GPU/DOM boundary — `renderer.rs`, `scene.rs`, `wasm_api/` and the WGSL —
//! is the `aurora-wasm` package in `crate-wasm/`, which depends on this one.
//! There is no edge back, which is why `cargo test` here never builds the GPU
//! stack (~1 s, and that is what pays for it).
//!
//! **This file is closed.** Module registration happened once, in `SETUP-1`;
//! every module the roadmap calls for is already declared here, with an empty
//! stub file behind it. No further agent may edit `lib.rs` — it is the worst
//! merge-conflict magnet in the repo. Add submodules to the relevant `mod.rs`
//! instead. `SETUP-3` re-opened it exactly once, to delete the three gated
//! declarations the split moved out; it is closed again on the same terms.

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
