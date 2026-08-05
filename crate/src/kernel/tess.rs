//! Tessellation driver: `Solid -> MeshData`. Owned by task `0.5b`.
//!
//! This is the **only** place f64 model coordinates become f32 render
//! coordinates, and the only place the model-origin offset is applied.
