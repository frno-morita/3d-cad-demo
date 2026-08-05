//! Gumball transform widget: procedural handle geometry, `hit_test`, and
//! drag -> transform math. Owned by task `4.0`.
//!
//! Handles hold a constant screen size via `camera::pixels_per_metre_at`, which
//! under perspective depends on the distance to the gumball origin and is
//! constant under orthographic projection. This is the detail most
//! implementations get wrong.
