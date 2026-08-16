//! Exact geometry kernel: B-rep topology, parametric geometry, tolerance.
//!
//! **All kernel math is f64** (`glam::DVec3` / `DMat4`). Conversion to f32
//! happens only in [`tess`], at the GPU boundary. Never store model coordinates
//! as f32. See `AGENTS.md` invariants 1, 2 and 4.
//!
//! Nothing here may depend on `wgpu`, `wasm-bindgen` or `web-sys`; the whole
//! module tree unit-tests on the host with plain `cargo test`.
//!
//! Module map, with the owning task from `.aurora/tasks.d/` (one row per file
//! since D69):
//!
//! | Module | Task | Contents |
//! | --- | --- | --- |
//! | [`tol`] | 0.1 | `Tolerance`, passed explicitly to every algorithm |
//! | [`geotrait`] | 0.2 | `ParametricCurve` / `ParametricSurface` traits |
//! | [`geom`] | 0.2 | Concrete `Line` / `Arc` / `Plane` |
//! | [`topo`] | 0.3, 0.4 | `Vertex`/`Edge`/`Loop`/`Face`/`Shell`/`Solid`, naming, validation |
//! | [`ops`] | Phase 3 | Modelling operations that build solids |
//! | [`tess`] | 0.5b | `Solid -> MeshData`; the f64->f32 and origin-offset boundary |
//! | [`budget`] | TOOL-317 | `PlatformBudget`: the 4 GiB assumption, owned once |

pub mod budget;
pub mod geom;
pub mod geotrait;
pub mod ops;
pub mod tess;
pub mod tol;
pub mod topo;
