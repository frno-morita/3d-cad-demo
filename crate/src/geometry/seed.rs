//! The starter scene, and the **one source** for it (`D44`).
//!
//! A small scene is built on first load so the viewport is not empty. It used
//! to be written twice — as arguments to `addExtrusion`/`addBox`/`addPrism` in
//! `src/lib/aurora/state.svelte.ts`, and again as Rust constants in
//! `crate/tests/gate.rs`, because a host test cannot reach TypeScript. Nothing
//! paired the two copies, so editing the chrome's numbers silently invalidated
//! every "no visible difference" number the Phase 0 gate asserts, including the
//! `RenderOrigin::ZERO` claim that makes its comparison exact. This module is
//! the copy that survived; **the other two now read it.**
//!
//! * `wasm_api/objects.rs` builds the scene from here, behind one exported
//!   `seed()`: each constant becomes a footprint ring there, swept by
//!   `add_solid` — the same minting path a drawing tool takes.
//! * `crate/tests/gate.rs` measures the same numbers on the host.
//!
//! **`geometry/` is the home because both sides can read it.** Every module
//! under `wasm_api/` is `#[cfg(target_arch = "wasm32")]` and the gate is a host
//! test, so data shared between them cannot live in the export; this module
//! carries no `wgpu`/`wasm-bindgen`/`web-sys` name (invariant 1, `D40`) and so
//! compiles for both.
//!
//! **Changing a number here changes the gate's frozen literals**, which are
//! derived by hand rather than recorded from a run — see the header of
//! `crate/tests/gate.rs`. A failing gate after an edit here is that pairing
//! working, not a test to repair.
//!
//! Numbers only. The names the object list shows — "L-plan mass", "Box",
//! "Column" — are presentation and stay in the chrome; what is *drawn* is here.
//!
//! Each item's field order is the argument order of the call that consumes it,
//! so the two read together.

/// The concave L-shaped floor plan, flat `[x0, y0, x1, y1, ...]` in metres.
///
/// Concave on purpose: the notch at `(5, 5)` is what exercises the ear-clipping
/// triangulator, and it is interior, so the footprint's extremes are still
/// `0..12` by `0..11`.
pub const L_PLAN: [f64; 12] = [
    0.0, 0.0, 12.0, 0.0, 12.0, 5.0, 5.0, 5.0, 5.0, 11.0, 0.0, 11.0,
];

/// The plane the L-plan footprint is drawn on, and the base of its sweep.
pub const L_PLAN_BASE_Z: f64 = 0.0;

/// How far the L-plan footprint sweeps along +Z, in metres.
pub const L_PLAN_HEIGHT: f64 = 3.2;

/// The block set back from the mass: `(x, y, z, width, depth, height)`.
///
/// `(x, y)` is the centre of the footprint and `z` its base, as
/// `wasm_api/objects.rs#box_ring` reads it; `height` is the sweep handed to
/// `add_solid` beside that ring.
pub const BOX: (f64, f64, f64, f64, f64, f64) = (-7.0, 3.0, 0.0, 5.0, 6.0, 6.5);

/// The column: `(x, y, z, radius, sides, height)`, as
/// `wasm_api/objects.rs#prism_ring` reads it.
///
/// A regular N-gon of straight edges, not a cylinder — `radius` is the
/// circumradius, and the ring starts on +X.
pub const PRISM: (f64, f64, f64, f64, u32, f64) = (-7.0, -5.0, 0.0, 0.4, 16, 3.2);
