//! Construction planes: `CPlane { origin, x_axis, y_axis }`. Owned by task
//! `5.0`, and self-contained frame math.
//!
//! `from_normal` uses Rhino's arbitrary-axis algorithm so the X axis stays
//! stable as the normal approaches +/-Z. Unified with `model::Level` in Phase 5.
