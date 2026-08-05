//! Ray/primitive intersection: Möller–Trumbore `ray_triangle` and a `ray_aabb`
//! broad phase. Owned by task `2.0`.
//!
//! Picking raycasts the tessellation first, then refines to the exact surface
//! via `ParametricSurface`.
