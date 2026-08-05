//! Aurora core.
//!
//! Coordinate system: **Z-up**, right-handed, one unit = one metre (CAD
//! convention, as in Revit/AutoCAD/Rhino). Footprints are drawn in the XY plane
//! and extruded along +Z.
//!
//! `geometry`, `camera` and `uniforms` are platform-independent and unit-tested
//! with plain `cargo test`. Everything touching WebGPU or the DOM is gated to
//! `wasm32`, so host test runs never build the GPU stack.

pub mod camera;
pub mod geometry;
pub mod uniforms;

#[cfg(target_arch = "wasm32")]
mod renderer;
#[cfg(target_arch = "wasm32")]
mod scene;

#[cfg(target_arch = "wasm32")]
mod wasm_api;

#[cfg(target_arch = "wasm32")]
pub use wasm_api::*;
